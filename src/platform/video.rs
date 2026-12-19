//! The video contract of a `video_client` (Linux, Windows): show a server's
//! extended display, and send this machine's screen and sound to View Screen.
//! The core drives both (`display/client.rs`, `view.rs`); each system's
//! adapter supplies the parts.
//!
//! Every part stops what it started when it is dropped, so the core ends a
//! session by letting go of it.

use std::sync::Arc;

use anyhow::Result;
use tokio::sync::mpsc::Sender;

use crate::display::Slot;
use crate::proto::ScreenMode;

/// The parts one system provides, named once so the core can ask for them.
pub trait VideoClient {
    type Display: DisplayScreen;
    type Share: ShareScreen;
    type Sound: ShareSound;
}

/// The monitor a server's extended display shows on, made ready for it.
pub trait DisplayScreen: Sized + Send + 'static {
    type Player: DisplayPlayer;

    /// Check this machine can show the display and pick the monitor. The
    /// server names the workspace, where workspaces exist.
    fn prepare(workspace: u8) -> Result<Self>;

    /// The monitor's size and refresh rate; the server's display matches it.
    fn mode(&self) -> ScreenMode;

    /// Start decoding the stream and drawing it on this monitor.
    fn play(&self) -> Result<Self::Player>;

    /// Bring the display into view, once its picture is coming.
    fn enter(&self);

    /// Leave the monitor as it was before the display took it.
    fn restore(self);
}

/// Draws the extended display's frames the moment they arrive.
pub trait DisplayPlayer: Send + Sync + 'static {
    fn push(&self, frame: Vec<u8>);
}

/// This machine's screen, made ready to send to View Screen.
pub trait ShareScreen: Sized + Send + 'static {
    /// Encodes the screen for as long as it lives.
    type Encoder: Send + 'static;

    /// Check everything needed is installed and pick the screen. May block.
    fn prepare() -> Result<Self>;

    fn mode(&self) -> ScreenMode;

    /// Start encoding, each frame dropped into `slot` for the sender.
    fn encode(&self, slot: Arc<Slot>) -> Result<Self::Encoder>;
}

/// This machine's sound, sent beside its screen.
pub trait ShareSound: Sized + Send + 'static {
    /// `chunks` gets about 10 ms of sound at a time; when it is full, the
    /// chunk is dropped rather than waited for.
    fn start(chunks: Sender<Vec<u8>>) -> Result<Self>;

    /// Opus packets rather than raw PCM.
    fn is_opus(&self) -> bool;
}
