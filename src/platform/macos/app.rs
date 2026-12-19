//! The Mac app: the daemon on a thread of its own and the menu bar on the
//! main thread. Plus `deskferry snapshot`, which draws the Arrange window to a PNG.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use anyhow::{Context, Result};

use super::{arrange, menubar};
use crate::platform::{Os, Platform};
use crate::{link, load, pair, screens, status, Side};

/// The app has no terminal to print to, so it keeps a log where a person can
/// actually find it.
pub fn log_file() -> Option<PathBuf> {
    std::env::var_os("HOME").map(|home| Path::new(&home).join("Library/Logs/DeskFerry.log"))
}

/// `deskferry app`: what a bare `deskferry` and the app bundle run.
pub fn run(path: PathBuf) -> Result<()> {
    let config = load(&path)?;
    let identity = link::Identity::load_or_create(&Os::config_dir())?;
    let me = pair::Me { name: config.name.clone(), port: config.listen.port(), fingerprint: identity.fingerprint() };
    let status = Arc::new(status::Status::default());
    crate::mark_all(&status, &config);
    let (control_tx, control_rx) = tokio::sync::mpsc::unbounded_channel();
    let background = (config, path.clone(), identity, status.clone(), control_tx.clone());
    std::thread::spawn(move || {
        let (config, config_path, identity, status, control_tx) = background;
        if let Err(e) = crate::daemon(config, config_path, identity, status, control_rx, control_tx) {
            tracing::error!("daemon stopped: {e}");
        }
    });
    // AppKit owns the main thread from here.
    menubar::run(status, control_tx, path, me)?;
    Ok(())
}

/// `deskferry snapshot`: draw the arrange window to a PNG.
pub fn snapshot(path: PathBuf, out: &Path, side: &str) -> Result<()> {
    let config = load(&path)?;
    anyhow::ensure!(!config.peers.is_empty(), "no peers in the config");
    let side = match side {
        "left" => Side::Left,
        "top" => Side::Top,
        "bottom" => Side::Bottom,
        _ => Side::Right,
    };
    let mtm = objc2_foundation::MainThreadMarker::new().context("not the main thread")?;
    // Stand-ins for the peers' screens when the daemon is not running;
    // `side` moves the first peer, the rest sit where the config says.
    let peers = config
        .peers
        .iter()
        .filter(|p| p.enabled)
        .enumerate()
        .map(|(i, p)| {
            let theirs = vec![screens::Screen { name: "HDMI-A-1".into(), x: 0, y: 0, w: 1920, h: 1080 }];
            arrange::PeerView::new(p.name.clone(), theirs, if i == 0 { side } else { p.position }, p.display)
        })
        .collect();
    arrange::snapshot(mtm, Os::screens(), peers, out)?;
    println!("wrote {}", out.display());
    Ok(())
}
