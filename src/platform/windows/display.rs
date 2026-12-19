//! The receiving end of an extended display on Windows: hardware HEVC decode
//! through Direct3D 11, shown in a fullscreen window on the primary monitor.
//!
//! Windows has no workspaces to switch to, so the server's workspace number is
//! ignored: the window simply goes fullscreen, and closes when the display
//! goes away.
//!
//! GStreamer is optional on Windows. deskferry.exe delay-loads its DLLs (see
//! `build.rs`), and nothing here touches GStreamer until `gstreamer()` has
//! found and loaded it, so a machine without it still shares the keyboard,
//! mouse and clipboard; it only cannot show or send video.

use std::sync::OnceLock;

use anyhow::{bail, Context, Result};
use gstreamer as gst;
use gstreamer::prelude::*;
use gstreamer_app as gst_app;

use crate::platform::{DisplayPlayer, DisplayScreen};
use crate::proto::ScreenMode;

/// Hardware HEVC decoding into Direct3D 11 textures. Without it the display is
/// off: decoding on the CPU would blow the latency this exists for.
const DECODER: &str = "d3d11h265dec";
const SINK: &str = "d3d11videosink";
/// The GStreamer DLL that proves it is installed; the rest load beside it.
const CORE_DLL: &str = "gstreamer-1.0-0.dll";

/// Whether GStreamer is installed and initialised. Asked once.
///
/// The installer neither always sets its environment variable nor always adds
/// itself to `PATH`, so its `bin` is found here and added to the DLL search
/// path before the first GStreamer call loads anything.
pub fn gstreamer() -> bool {
    static READY: OnceLock<bool> = OnceLock::new();
    *READY.get_or_init(|| {
        use windows::core::HSTRING;
        use windows::Win32::System::LibraryLoader::{LoadLibraryW, SetDllDirectoryW};

        if let Some(bin) = install_bin() {
            // SAFETY: a plain call with a valid, NUL-terminated wide string.
            let _ = unsafe { SetDllDirectoryW(&HSTRING::from(bin.as_os_str())) };
        }
        // SAFETY: as above. The handle is kept: GStreamer stays loaded.
        if unsafe { LoadLibraryW(&HSTRING::from(CORE_DLL)) }.is_err() {
            tracing::info!("GStreamer is not installed: no extended display or View Screen on this machine");
            return false;
        }
        match gst::init() {
            Ok(()) => true,
            Err(e) => {
                tracing::warn!("GStreamer is installed but will not start: {e}");
                false
            }
        }
    })
}

/// GStreamer's `bin` folder: where its environment variable says, or where
/// the installer puts it for one user or for everyone. `None` leaves it to
/// `PATH`.
fn install_bin() -> Option<std::path::PathBuf> {
    use std::path::PathBuf;

    let named = ["GSTREAMER_1_0_ROOT_MSVC_X86_64", "GSTREAMER_1_0_ROOT_X86_64"]
        .iter()
        .filter_map(std::env::var_os)
        .map(PathBuf::from);
    let usual = [("LOCALAPPDATA", r"Programs\gstreamer\1.0\msvc_x86_64"), ("ProgramFiles", r"gstreamer\1.0\msvc_x86_64")]
        .into_iter()
        .filter_map(|(var, rest)| std::env::var_os(var).map(|base| PathBuf::from(base).join(rest)));
    named
        .chain(usual)
        .map(|root| root.join("bin"))
        .find(|bin| bin.join(CORE_DLL).is_file())
}

/// Whether this machine can show a server's extended display.
pub fn can_show() -> bool {
    gstreamer() && gst::ElementFactory::find(DECODER).is_some() && gst::ElementFactory::find(SINK).is_some()
}

/// The primary monitor's size and refresh rate, in real pixels (the process
/// is DPI aware, see `Windows::prepare`).
pub fn primary_mode() -> Result<ScreenMode> {
    use windows::Win32::Graphics::Gdi::{EnumDisplaySettingsW, DEVMODEW, ENUM_CURRENT_SETTINGS};

    let mut mode = DEVMODEW { dmSize: std::mem::size_of::<DEVMODEW>() as u16, ..Default::default() };
    // SAFETY: `mode` is a DEVMODEW with its size set, as the call requires.
    let ok = unsafe { EnumDisplaySettingsW(None, ENUM_CURRENT_SETTINGS, &mut mode) }.as_bool();
    if !ok || mode.dmPelsWidth == 0 || mode.dmPelsHeight == 0 {
        bail!("cannot read the primary monitor's mode");
    }
    Ok(ScreenMode {
        w: mode.dmPelsWidth,
        h: mode.dmPelsHeight,
        // 0 and 1 mean "the hardware default".
        hz: if mode.dmDisplayFrequency > 1 { mode.dmDisplayFrequency } else { 60 },
    })
}

/// The monitor the display will show on.
/// Always the primary monitor.
pub struct Screen {
    mode: ScreenMode,
}

impl DisplayScreen for Screen {
    type Player = Player;

    /// Check this machine can show the display. The workspace is Hyprland's
    /// idea and means nothing here.
    fn prepare(_workspace: u8) -> Result<Self> {
        if !gstreamer() {
            bail!("install GStreamer from gstreamer.freedesktop.org");
        }
        if gst::ElementFactory::find(DECODER).is_none() {
            bail!("this GPU has no hardware HEVC decoder ({DECODER})");
        }
        Ok(Self { mode: primary_mode()? })
    }

    fn mode(&self) -> ScreenMode {
        self.mode
    }

    fn play(&self) -> Result<Player> {
        Player::start()
    }

    /// Nothing to switch to: the window takes the screen when it opens.
    fn enter(&self) {}

    /// Nothing to go back to: closing the window gives the screen back.
    fn restore(self) {}
}

/// Decodes and shows frames as fast as they come: a live source, no queues,
/// and a sink that draws each frame the moment it is decoded instead of
/// waiting for a clock.
pub struct Player {
    pipeline: gst::Pipeline,
    src: gst_app::AppSrc,
}

impl Player {
    fn start() -> Result<Self> {
        let description = format!(
            "appsrc name=src is-live=true format=time do-timestamp=true \
               caps=video/x-h265,stream-format=byte-stream,alignment=au \
             ! h265parse ! {DECODER} ! {SINK} sync=false fullscreen-toggle-mode=property fullscreen=true"
        );
        let pipeline = gst::parse::launch(&description)?
            .downcast::<gst::Pipeline>()
            .map_err(|_| anyhow::anyhow!("not a pipeline"))?;
        let src = pipeline
            .by_name("src")
            .context("no appsrc")?
            .downcast::<gst_app::AppSrc>()
            .map_err(|_| anyhow::anyhow!("not an appsrc"))?;
        watch(&pipeline);
        pipeline.set_state(gst::State::Playing)?;
        bring_forward();
        Ok(Self { pipeline, src })
    }
}

impl DisplayPlayer for Player {
    fn push(&self, frame: Vec<u8>) {
        if let Err(e) = self.src.push_buffer(gst::Buffer::from_mut_slice(frame)) {
            tracing::debug!("decoder refused a frame: {e}");
        }
    }
}

/// The sink's window title, how its window is found in this process.
const SINK_WINDOW: &str = "Direct3D11 renderer";

/// Make the sink's window seen, and above everything else.
///
/// The sink opens its own window, and Windows applies the way deskferry itself
/// was started to the first window a process shows: started hidden (as a
/// background daemon usually is), the display's window would stay hidden
/// too. So for its first few seconds the window is shown again whenever it is
/// found hidden, and kept on top so another program cannot cover the display.
fn bring_forward() {
    std::thread::spawn(|| {
        for _ in 0..50 {
            std::thread::sleep(std::time::Duration::from_millis(100));
            for window in sink_windows() {
                show(window);
            }
        }
    });
}

/// This process's sink windows, as raw handles (an `HWND` cannot cross threads).
fn sink_windows() -> Vec<isize> {
    use windows::core::BOOL;
    use windows::Win32::Foundation::{HWND, LPARAM};
    use windows::Win32::System::Threading::GetCurrentProcessId;
    use windows::Win32::UI::WindowsAndMessaging::{EnumWindows, GetWindowTextW, GetWindowThreadProcessId};

    unsafe extern "system" fn each(window: HWND, found: LPARAM) -> BOOL {
        // SAFETY: `found` is the Vec passed to EnumWindows below, alive for
        // the whole call; the window calls only read.
        unsafe {
            let mut pid = 0;
            GetWindowThreadProcessId(window, Some(&mut pid));
            if pid == GetCurrentProcessId() {
                let mut title = [0u16; 64];
                let n = GetWindowTextW(window, &mut title).max(0) as usize;
                if String::from_utf16_lossy(&title[..n]) == SINK_WINDOW {
                    (*(found.0 as *mut Vec<isize>)).push(window.0 as isize);
                }
            }
        }
        true.into()
    }

    let mut found: Vec<isize> = Vec::new();
    // SAFETY: the callback only uses `found` while EnumWindows runs.
    let _ = unsafe { EnumWindows(Some(each), LPARAM(&mut found as *mut Vec<isize> as isize)) };
    found
}

fn show(window: isize) {
    use windows::Win32::Foundation::HWND;
    use windows::Win32::UI::WindowsAndMessaging::{
        IsWindowVisible, SetForegroundWindow, SetWindowPos, ShowWindow, HWND_TOPMOST, SWP_NOMOVE, SWP_NOSIZE,
        SWP_SHOWWINDOW, SW_SHOW,
    };

    let window = HWND(window as *mut _);
    // SAFETY: plain window calls; a handle that has closed since is refused.
    unsafe {
        if !IsWindowVisible(window).as_bool() {
            let _ = ShowWindow(window, SW_SHOW);
            let _ = SetForegroundWindow(window);
        }
        let _ = SetWindowPos(window, Some(HWND_TOPMOST), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_SHOWWINDOW);
    }
}

impl Drop for Player {
    fn drop(&mut self) {
        let _ = self.src.end_of_stream();
        let _ = self.pipeline.set_state(gst::State::Null);
    }
}

/// GStreamer reports trouble on its bus, not through return values; without
/// this a decoder that refuses the stream fails in silence. View Screen's
/// encoders report the same way.
pub fn watch(pipeline: &gst::Pipeline) {
    let Some(bus) = pipeline.bus() else { return };
    std::thread::spawn(move || {
        for msg in bus.iter_timed(gst::ClockTime::NONE) {
            match msg.view() {
                gst::MessageView::Error(e) => {
                    tracing::warn!("video pipeline error from {:?}: {} ({:?})", e.src().map(|s| s.path_string()), e.error(), e.debug());
                }
                gst::MessageView::Warning(w) => {
                    tracing::warn!("video pipeline warning from {:?}: {} ({:?})", w.src().map(|s| s.path_string()), w.error(), w.debug());
                }
                gst::MessageView::Eos(_) => break,
                _ => {}
            }
        }
    });
}
