//! Linux clients: Hyprland (Wayland) and X11 desktops such as nullbyte's Xfce.

mod clipboard;
mod display;
mod screens;
mod view;

use std::io;
use std::net::Ipv4Addr;
use std::path::{Path, PathBuf};

use futures::Stream;
use input_event::Event;

use super::{VideoClient, unix, ControlConn, Platform};
use crate::clipboard::Clip;
use crate::screens::Screen;

pub struct Linux;

impl VideoClient for Linux {
    type Display = display::Screen;
    type Share = view::Screen;
    type Sound = view::Sound;
}

impl Platform for Linux {
    fn config_dir() -> PathBuf {
        unix::config_dir()
    }

    fn status_path() -> PathBuf {
        unix::status_path()
    }

    fn write_private(path: &Path, bytes: &[u8]) -> io::Result<()> {
        unix::write_private(path, bytes)
    }

    fn screens() -> Vec<Screen> {
        screens::local()
    }

    fn local_ipv4s() -> Vec<Ipv4Addr> {
        unix::local_ipv4s()
    }

    /// The receiving end drives Hyprland, so an X11 desktop cannot.
    fn can_extend() -> bool {
        std::env::var_os("HYPRLAND_INSTANCE_SIGNATURE").is_some()
    }

    fn can_share() -> bool {
        view::can_capture()
    }

    /// SIGTERM too: systemd stopping or restarting deskferry.
    async fn stopped() {
        use tokio::signal::unix::{signal, SignalKind};
        match signal(SignalKind::terminate()) {
            Ok(mut term) => tokio::select! {
                _ = tokio::signal::ctrl_c() => {}
                _ = term.recv() => {}
            },
            Err(_) => {
                let _ = tokio::signal::ctrl_c().await;
            }
        }
    }

    fn restart_service() {
        use std::process::Command;
        let active = Command::new("systemctl").args(["--user", "is-active", "--quiet", "deskferry.service"]).status();
        if active.is_ok_and(|s| s.success()) {
            let restarted = Command::new("systemctl").args(["--user", "restart", "deskferry.service"]).status();
            if restarted.is_ok_and(|s| s.success()) {
                println!("Restarted deskferry.service.");
                return;
            }
        }
        println!("Start deskferry to connect: `deskferry run` (or `systemctl --user restart deskferry.service`).");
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

    fn write_text(text: String) {
        clipboard::write_text(text)
    }

    fn control_path() -> PathBuf {
        unix::control_path()
    }

    fn control_listen(path: PathBuf) -> anyhow::Result<impl Stream<Item = io::Result<impl ControlConn>> + Send> {
        unix::control_listen(path)
    }

    fn control_connect(path: &Path) -> io::Result<impl io::Read + io::Write> {
        unix::control_connect(path)
    }

    /// The Mac capture sends every event with `time: 0`, and the wlroots
    /// backend hands that straight to the compositor. Chromium ignores a
    /// dialog click that looks older than the dialog (its guard against
    /// accidental clicks), so Edge's "Add extension" button never worked
    /// through deskferry. Wayland times are `CLOCK_MONOTONIC` in milliseconds,
    /// wrapping at `u32`.
    fn stamp(mut event: Event) -> Event {
        use input_event::{KeyboardEvent, PointerEvent};
        let mut ts = libc::timespec { tv_sec: 0, tv_nsec: 0 };
        // SAFETY: `ts` is a valid, writable timespec.
        unsafe { libc::clock_gettime(libc::CLOCK_MONOTONIC, &mut ts) };
        let now = (ts.tv_sec as u64 * 1000 + ts.tv_nsec as u64 / 1_000_000) as u32;
        match &mut event {
            Event::Pointer(
                PointerEvent::Motion { time, .. }
                | PointerEvent::Button { time, .. }
                | PointerEvent::Axis { time, .. },
            )
            | Event::Keyboard(KeyboardEvent::Key { time, .. }) => *time = now,
            _ => {}
        }
        event
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn arriving_events_get_a_real_time() {
        use input_event::PointerEvent;
        let click = Event::Pointer(PointerEvent::Button { time: 0, button: 0x110, state: 1 });
        let Event::Pointer(PointerEvent::Button { time, .. }) = Linux::stamp(click) else { unreachable!() };
        assert_ne!(time, 0);
    }
}
