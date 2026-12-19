//! The Mac: the server. It owns the keyboard and mouse, runs the menu bar app,
//! makes the extended display and shows the screens of the devices it views.

pub mod app;
mod arrange;
mod audio;
mod clipboard;
pub mod display;
mod h264;
mod menubar;
mod screens;
pub mod view;

use std::io;
use std::net::Ipv4Addr;
use std::path::{Path, PathBuf};

use futures::Stream;

use super::{unix, ControlConn, Platform};
use crate::clipboard::Clip;
use crate::screens::Screen;

pub struct MacOs;

/// `stopped` keeps the default, Ctrl+C only: the Mac app keeps SIGTERM's
/// default, because caught, it would leave the menu bar running with no
/// daemon behind it.
impl Platform for MacOs {
    /// The everyday toggle, which the macOS capture backend watches for.
    const RELEASE_HINT: &'static str = "Ctrl+Option+Cmd";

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

    /// ponytail: osascript, because UserNotifications wants an entitlement an
    /// ad-hoc app does not have.
    fn notify(title: &str, text: &str) {
        let quote = |s: &str| s.replace('\\', "\\\\").replace('"', "\\\"");
        let script = format!("display notification \"{}\" with title \"{}\"", quote(text), quote(title));
        let _ = std::process::Command::new("osascript").args(["-e", &script]).spawn();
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
        unix::control_path()
    }

    fn control_listen(path: PathBuf) -> anyhow::Result<impl Stream<Item = io::Result<impl ControlConn>> + Send> {
        unix::control_listen(path)
    }

    fn control_connect(path: &Path) -> io::Result<impl io::Read + io::Write> {
        unix::control_connect(path)
    }
}
