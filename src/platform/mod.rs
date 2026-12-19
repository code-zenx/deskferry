//! Everything deskferry needs from the operating system, behind one port.
//!
//! The rest of the crate is the same on every system: the protocol, the link,
//! the input session, the clipboard watcher, and the rules of the extended
//! display and View Screen. It reaches the system only through [`Platform`],
//! which each system implements once in its own folder (ports and adapters):
//!
//! - `macos/`: the Mac, the server: menu bar app, Arrange window, virtual
//!   display, View Screen's window.
//! - `linux/`: Hyprland and X11 clients.
//! - `windows/`: Windows clients.
//! - `unix.rs`: what macOS and Linux do the same way.
//!
//! Video is a role, not a system; `build.rs` says which system plays which.
//!
//! - `video_client` (Linux, Windows): shows a server's extended display and
//!   sends its screen to View Screen. Two systems, one contract:
//!   [`VideoClient`] and its parts, in `video.rs`.
//! - `video_host` (macOS only): `os::display::{Capture, Place}` make and
//!   stream the virtual display; `os::view::follow` shows a device's screen.
//!   One system, so no trait: it gets one when a second host does.
//! - `app` (macOS only): `os::app` runs the menu bar app.

use std::future::Future;
use std::io;
use std::net::Ipv4Addr;
use std::path::{Path, PathBuf};

use futures::Stream;
use tokio::io::{AsyncRead, AsyncWrite};

use crate::clipboard::Clip;
use crate::screens::Screen;

#[cfg(all(unix, not(target_os = "macos")))]
mod linux;
#[cfg(target_os = "macos")]
pub mod macos;
#[cfg(unix)]
mod unix;
#[cfg(video_client)]
mod video;
#[cfg(windows)]
mod windows;

// This system's adapter. `self::` because the `windows` crate has the same
// name as the `windows` module. Only the Mac's modules are open as `os`: the
// roles only it plays have no trait yet.
#[cfg(all(unix, not(target_os = "macos")))]
pub use self::linux::Linux as Os;
#[cfg(target_os = "macos")]
pub use self::macos::{self as os, MacOs as Os};
#[cfg(windows)]
pub use self::windows::Windows as Os;
#[cfg(video_client)]
pub use video::{DisplayPlayer, DisplayScreen, ShareScreen, ShareSound, VideoClient};

/// The port: what the core asks of the system it runs on. `Os` is this
/// system's adapter; call it as `Os::screens()`.
pub trait Platform {
    /// The keys that take input back, spelled the way this keyboard labels
    /// them. Logged the moment the cursor leaves.
    const RELEASE_HINT: &'static str = "Ctrl+Shift+Alt+Super";

    /// Where `config.toml` and this machine's certificate live.
    fn config_dir() -> PathBuf;

    /// Where the daemon writes what it is doing, for status bars and
    /// `deskferry status`.
    fn status_path() -> PathBuf;

    /// Write a file only this user may read: the private key.
    fn write_private(path: &Path, bytes: &[u8]) -> io::Result<()>;

    /// The screens attached, left to right, in the coordinates input uses.
    fn screens() -> Vec<Screen>;

    /// Every IPv4 address an invite can list, LAN ones first.
    fn local_ipv4s() -> Vec<Ipv4Addr>;

    /// Whether this machine can show a server's extended display.
    fn can_extend() -> bool {
        false
    }

    /// Whether this machine can send its screen to View Screen.
    fn can_share() -> bool {
        false
    }

    /// Run once, first thing in `main`.
    fn prepare() {}

    /// Resolves when the system asks deskferry to stop.
    fn stopped() -> impl Future<Output = ()> + Send {
        async {
            let _ = tokio::signal::ctrl_c().await;
        }
    }

    /// After `deskferry join` wrote a new config: a running daemon reads it only
    /// at start.
    fn restart_service() {
        println!("Start deskferry to connect: `deskferry run` (restart it if it is already running).");
    }

    /// A notification in the corner of the screen, where the system has one.
    fn notify(_title: &str, _text: &str) {}

    /// A check that says whether the clipboard may have changed since it was
    /// last called. Without a signal from the system, always yes.
    fn clipboard_changes() -> impl FnMut() -> bool + Send;

    /// The clipboard's image, as the bytes it already holds.
    fn read_image() -> Option<Clip>;

    fn write_image(mime: &str, bytes: Vec<u8>);

    /// Text goes through arboard everywhere arboard can keep serving it.
    fn write_text(text: String) {
        crate::clipboard::set_text(text);
    }

    /// The local channel `deskferry ctl` reaches the daemon through.
    fn control_path() -> PathBuf;

    /// Listen on the control channel: each item is one client.
    fn control_listen(path: PathBuf) -> anyhow::Result<impl Stream<Item = io::Result<impl ControlConn>> + Send>;

    /// `deskferry ctl`'s end of the control channel.
    fn control_connect(path: &Path) -> io::Result<impl io::Read + io::Write>;

    /// An arriving key or pointer event, just before this machine types it.
    fn stamp(event: input_event::Event) -> input_event::Event {
        event
    }
}

/// One `deskferry ctl` client's connection, as the daemon sees it.
pub trait ControlConn: AsyncRead + AsyncWrite + Send + 'static {}

impl<T: AsyncRead + AsyncWrite + Send + 'static> ControlConn for T {}
