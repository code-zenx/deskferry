//! The clipboard is kept the same on both machines, in both directions: copy
//! here, paste there, and the other way round.
//!
//! Images travel as whatever bytes the clipboard already holds — a screenshot
//! is PNG on both platforms, and passing it through untouched is smaller,
//! faster and lossless compared with decoding it to pixels and re-encoding.

use std::sync::{Arc, Mutex};
use std::time::Duration;

use tracing::debug;

use crate::link::Links;
use crate::platform::{Os, Platform};
use crate::proto::Msg;

/// Text past this is a file dump, not something worth syncing on every copy.
const MAX_TEXT: usize = 1 << 20;
/// Images get more room: a retina screenshot is a couple of megabytes.
pub(crate) const MAX_IMAGE: usize = 16 << 20;
/// The image types worth carrying, in the order they are asked for.
pub(crate) const IMAGE_TYPES: [&str; 3] = ["image/png", "image/jpeg", "image/gif"];
/// The watcher looks once a second, but reads only when the clipboard may
/// have changed (`Platform::clipboard_changes`): a screenshot left on the
/// clipboard is not copied and hashed again every second.
const POLL: Duration = Duration::from_secs(1);

/// What sat on the clipboard last, whether we read it locally or wrote it from
/// a peer. Without this, writing a peer's clipboard looks like a local copy and
/// gets sent straight back.
static LAST_SEEN: Mutex<Option<u64>> = Mutex::new(None);

#[derive(Debug, Clone, PartialEq)]
pub enum Clip {
    Text(String),
    Image { mime: String, bytes: Vec<u8> },
}

impl Clip {
    /// A cheap identity for change detection. Image bytes are already
    /// compressed, so hashing them costs little.
    fn fingerprint(&self) -> u64 {
        use std::hash::{Hash, Hasher};
        let mut hasher = std::collections::hash_map::DefaultHasher::new();
        match self {
            Clip::Text(text) => text.hash(&mut hasher),
            Clip::Image { mime, bytes } => {
                mime.hash(&mut hasher);
                bytes.hash(&mut hasher);
            }
        }
        hasher.finish()
    }

    fn describe(&self) -> String {
        match self {
            Clip::Text(text) => format!("{} bytes of text", text.len()),
            Clip::Image { mime, bytes } => format!("{} of {mime}", bytes.len()),
        }
    }
}

/// Read the clipboard: an image if one is there, otherwise text. `None` when it
/// holds neither, is too big, or the platform refuses — none of which are worth
/// interrupting input sharing for.
pub async fn read() -> Option<Clip> {
    tokio::task::spawn_blocking(|| Os::read_image().or_else(read_text)).await.ok()?
}

/// Put a peer's clipboard on this machine's.
pub async fn write(clip: Clip) {
    debug!("writing {} to the clipboard", clip.describe());
    // Remember it before it lands, so the watcher does not mistake it for a
    // local copy and bounce it back to the peer it came from.
    *LAST_SEEN.lock().unwrap() = Some(clip.fingerprint());
    let _ = tokio::task::spawn_blocking(move || match clip {
        Clip::Text(text) => Os::write_text(text),
        Clip::Image { mime, bytes } => Os::write_image(&mime, bytes),
    })
    .await;
}

/// Send every local copy to the peers, for as long as the daemon runs.
pub async fn watch(links: Arc<Links>) {
    let mut changed = Os::clipboard_changes();
    // Whatever is on the clipboard at startup was not copied just now.
    *LAST_SEEN.lock().unwrap() = read().await.map(|clip| clip.fingerprint());
    loop {
        tokio::time::sleep(POLL).await;
        if !changed() {
            continue;
        }
        let Some(clip) = read().await else { continue };
        let now = clip.fingerprint();
        let changed = {
            let mut last = LAST_SEEN.lock().unwrap();
            let changed = *last != Some(now);
            if changed {
                *last = Some(now);
            }
            changed
        };
        if changed {
            debug!("clipboard changed: {}", clip.describe());
            for peer in links.peers().iter().filter(|p| !links.is_off(&p.name)) {
                links.send(&peer.name, Msg::Clipboard(clip.clone()));
            }
        }
    }
}

fn read_text() -> Option<Clip> {
    let text = arboard::Clipboard::new().and_then(|mut c| c.get_text());
    match text {
        Ok(text) if text.is_empty() => None,
        Ok(text) if text.len() > MAX_TEXT => {
            debug!("clipboard holds {} bytes of text, not sending", text.len());
            None
        }
        Ok(text) => Some(Clip::Text(text)),
        Err(e) => {
            debug!("cannot read clipboard text: {e}");
            None
        }
    }
}

/// Text onto the clipboard through arboard, which every system but X11 can
/// keep serving after the call returns.
pub(crate) fn set_text(text: String) {
    if let Err(e) = arboard::Clipboard::new().and_then(|mut c| c.set_text(text)) {
        debug!("cannot set clipboard text: {e}");
    }
}

pub(crate) fn too_big(mime: &str, len: usize) -> bool {
    if len > MAX_IMAGE {
        debug!("clipboard holds {len} bytes of {mime}, too big to send");
        return true;
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_change_of_any_kind_is_noticed() {
        let text = Clip::Text("hello".into());
        let same = Clip::Text("hello".into());
        let other = Clip::Text("hello!".into());
        assert_eq!(text.fingerprint(), same.fingerprint());
        assert_ne!(text.fingerprint(), other.fingerprint());

        let png = Clip::Image { mime: "image/png".into(), bytes: vec![1, 2, 3] };
        let jpeg = Clip::Image { mime: "image/jpeg".into(), bytes: vec![1, 2, 3] };
        assert_ne!(png.fingerprint(), jpeg.fingerprint(), "the type is part of the identity");
        assert_ne!(png.fingerprint(), text.fingerprint());
    }

    #[test]
    fn oversized_images_are_refused() {
        assert!(too_big("image/png", MAX_IMAGE + 1));
        assert!(!too_big("image/png", MAX_IMAGE));
    }
}
