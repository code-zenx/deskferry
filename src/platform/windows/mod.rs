//! Windows 10 and 11, as a client (or a server without the menu bar app).

mod clipboard;
mod control;
mod display;
mod net;
mod screens;
mod view;

use std::io;
use std::net::Ipv4Addr;
use std::path::{Path, PathBuf};

use futures::Stream;

use super::{VideoClient, ControlConn, Platform};
use crate::clipboard::Clip;
use crate::screens::Screen;

pub struct Windows;

impl VideoClient for Windows {
    type Display = display::Screen;
    type Share = view::Screen;
    type Sound = view::Sound;
}

impl Platform for Windows {
    /// Windows keeps per-user settings under %APPDATA%; there is no $HOME to
    /// speak of.
    fn config_dir() -> PathBuf {
        let appdata = std::env::var_os("APPDATA").expect("APPDATA is not set");
        PathBuf::from(appdata).join("deskferry")
    }

    fn status_path() -> PathBuf {
        let local = std::env::var_os("LOCALAPPDATA").unwrap_or_default();
        PathBuf::from(local).join("deskferry").join("status")
    }

    /// %APPDATA% is already readable by this user (and administrators) only.
    fn write_private(path: &Path, bytes: &[u8]) -> io::Result<()> {
        std::fs::write(path, bytes)
    }

    fn screens() -> Vec<Screen> {
        screens::local()
    }

    fn local_ipv4s() -> Vec<Ipv4Addr> {
        net::local_ipv4s()
    }

    /// When GStreamer and a hardware HEVC decoder are installed.
    fn can_extend() -> bool {
        display::can_show()
    }

    fn can_share() -> bool {
        view::can_capture()
    }

    /// Windows scales a DPI-unaware process's view of the screen but hands its
    /// input hook real pixels. On a display at 150% the two disagree, and the
    /// edge the cursor is checked against is not the edge it crosses. Seeing
    /// real pixels everywhere keeps them the same.
    fn prepare() {
        use ::windows::Win32::UI::HiDpi::{SetProcessDpiAwarenessContext, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2};
        if let Err(e) = unsafe { SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) } {
            tracing::debug!("cannot make the process DPI aware: {e}");
        }
    }

    fn clipboard_changes() -> impl FnMut() -> bool + Send {
        clipboard::changes()
    }

    fn read_image() -> Option<Clip> {
        clipboard::read_image()
    }

    fn write_image(mime: &str, bytes: Vec<u8>) {
        clipboard::write_image(mime, bytes)
    }

    fn control_path() -> PathBuf {
        control::path()
    }

    fn control_listen(path: PathBuf) -> anyhow::Result<impl Stream<Item = io::Result<impl ControlConn>> + Send> {
        control::listen(path)
    }

    fn control_connect(path: &Path) -> io::Result<impl io::Read + io::Write> {
        control::connect(path)
    }
}
