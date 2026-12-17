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
use crate::proto::Msg;

/// Text past this is a file dump, not something worth syncing on every copy.
const MAX_TEXT: usize = 1 << 20;
/// Images get more room: a retina screenshot is a couple of megabytes.
pub const MAX_IMAGE: usize = 16 << 20;
/// The image types worth carrying, in the order they are asked for.
const IMAGE_TYPES: [&str; 3] = ["image/png", "image/jpeg", "image/gif"];
/// The watcher looks once a second, but reads only when the clipboard may
/// have changed (`Changes`): a screenshot left on the clipboard is not copied
/// and hashed again every second.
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
    tokio::task::spawn_blocking(|| read_image().or_else(read_text)).await.ok()?
}

/// Put a peer's clipboard on this machine's.
pub async fn write(clip: Clip) {
    debug!("writing {} to the clipboard", clip.describe());
    // Remember it before it lands, so the watcher does not mistake it for a
    // local copy and bounce it back to the peer it came from.
    *LAST_SEEN.lock().unwrap() = Some(clip.fingerprint());
    let _ = tokio::task::spawn_blocking(move || match clip {
        Clip::Text(text) => write_text(text),
        Clip::Image { mime, bytes } => write_image(&mime, bytes),
    })
    .await;
}

/// Send every local copy to the peers, for as long as the daemon runs.
pub async fn watch(links: Arc<Links>) {
    let mut changes = Changes::new();
    // Whatever is on the clipboard at startup was not copied just now.
    *LAST_SEEN.lock().unwrap() = read().await.map(|clip| clip.fingerprint());
    loop {
        tokio::time::sleep(POLL).await;
        if !changes.take() {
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

/// Whether the clipboard may have changed since last asked. macOS counts every
/// change; Wayland announces each new copy. X11, or a compositor without
/// data-control, has no signal, so there it is always yes.
struct Changes {
    #[cfg(target_os = "macos")]
    count: isize,
    #[cfg(all(unix, not(target_os = "macos")))]
    flag: Option<Arc<std::sync::atomic::AtomicBool>>,
    /// Windows bumps a sequence number on every change, like macOS's count.
    #[cfg(windows)]
    seq: Option<u32>,
}

impl Changes {
    #[cfg(target_os = "macos")]
    fn new() -> Self {
        Self { count: objc2_app_kit::NSPasteboard::generalPasteboard().changeCount() }
    }

    #[cfg(target_os = "macos")]
    fn take(&mut self) -> bool {
        let count = objc2_app_kit::NSPasteboard::generalPasteboard().changeCount();
        std::mem::replace(&mut self.count, count) != count
    }

    #[cfg(all(unix, not(target_os = "macos")))]
    fn new() -> Self {
        let flag = Arc::new(std::sync::atomic::AtomicBool::new(false));
        let watching = !x11() && crate::clipboard_wayland::watch(flag.clone())
            .inspect_err(|e| debug!("no clipboard change events, reading every second: {e:#}"))
            .is_ok();
        Self { flag: watching.then_some(flag) }
    }

    #[cfg(all(unix, not(target_os = "macos")))]
    fn take(&mut self) -> bool {
        self.flag.as_ref().is_none_or(|flag| flag.swap(false, std::sync::atomic::Ordering::Relaxed))
    }

    #[cfg(windows)]
    fn new() -> Self {
        Self { seq: clipboard_win::seq_num().map(|n| n.get()) }
    }

    /// No number (the call can fail without access to the window station)
    /// means no signal, so then it is always yes.
    #[cfg(windows)]
    fn take(&mut self) -> bool {
        let seq = clipboard_win::seq_num().map(|n| n.get());
        seq.is_none() || std::mem::replace(&mut self.seq, seq) != seq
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

fn write_text(text: String) {
    // arboard's X11 clipboard dies with the process' last handle unless a
    // clipboard manager takes it over; xclip keeps serving on its own.
    #[cfg(all(unix, not(target_os = "macos")))]
    if x11() {
        return serve("xclip", &["-selection", "clipboard", "-i"], text.as_bytes());
    }
    if let Err(e) = arboard::Clipboard::new().and_then(|mut c| c.set_text(text)) {
        debug!("cannot set clipboard text: {e}");
    }
}

fn too_big(mime: &str, len: usize) -> bool {
    if len > MAX_IMAGE {
        debug!("clipboard holds {len} bytes of {mime}, too big to send");
        return true;
    }
    false
}

/// macOS keeps the original bytes on the pasteboard under a UTI, so a
/// screenshot can be moved across without ever becoming pixels.
#[cfg(target_os = "macos")]
fn read_image() -> Option<Clip> {
    use objc2_app_kit::NSPasteboard;
    use objc2_foundation::NSString;

    let pasteboard = NSPasteboard::generalPasteboard();
    for mime in IMAGE_TYPES {
        let uti = NSString::from_str(uti_for(mime));
        let Some(data) = pasteboard.dataForType(&uti) else { continue };
        let bytes = data.to_vec();
        if bytes.is_empty() || too_big(mime, bytes.len()) {
            return None;
        }
        return Some(Clip::Image { mime: mime.to_string(), bytes });
    }
    None
}

#[cfg(target_os = "macos")]
fn write_image(mime: &str, bytes: Vec<u8>) {
    use objc2_app_kit::NSPasteboard;
    use objc2_foundation::{NSData, NSString};

    let pasteboard = NSPasteboard::generalPasteboard();
    pasteboard.clearContents();
    let uti = NSString::from_str(uti_for(mime));
    let data = NSData::with_bytes(&bytes);
    if !pasteboard.setData_forType(Some(&data), &uti) {
        debug!("cannot put {mime} on the pasteboard");
    }
}

/// macOS names types by UTI, not by MIME type.
#[cfg(target_os = "macos")]
fn uti_for(mime: &str) -> &'static str {
    match mime {
        "image/jpeg" => "public.jpeg",
        "image/gif" => "com.compuserve.gif",
        _ => "public.png",
    }
}

/// No Wayland means X11 (nullbyte's Xfce), where xclip does the clipboard.
#[cfg(all(unix, not(target_os = "macos")))]
fn x11() -> bool {
    std::env::var_os("WAYLAND_DISPLAY").is_none()
}

/// Wayland offers the clipboard by MIME type directly, so the bytes come
/// across as they are.
#[cfg(all(unix, not(target_os = "macos")))]
fn read_image() -> Option<Clip> {
    use std::io::Read;
    use wl_clipboard_rs::paste::{get_contents, ClipboardType, MimeType, Seat};

    if x11() {
        return read_image_x11();
    }
    for mime in IMAGE_TYPES {
        let Ok((mut pipe, _)) =
            get_contents(ClipboardType::Regular, Seat::Unspecified, MimeType::Specific(mime))
        else {
            continue;
        };
        let mut bytes = Vec::new();
        // Read one byte past the cap so an oversized image is refused rather
        // than silently truncated.
        if pipe.by_ref().take(MAX_IMAGE as u64 + 1).read_to_end(&mut bytes).is_err() {
            continue;
        }
        if bytes.is_empty() || too_big(mime, bytes.len()) {
            return None;
        }
        return Some(Clip::Image { mime: mime.to_string(), bytes });
    }
    None
}

/// Hand the bytes to `wl-copy` rather than serving them with wl-clipboard-rs:
/// that crate destroys the whole offer the first time any reader hangs up
/// early, and one always does — Walker's elephant runs `wl-paste --watch echo`,
/// and `echo` never reads. An image under the 64 KiB pipe buffer survived that,
/// so tiny screenshots crossed and real ones arrived as an empty clipboard.
/// `wl-copy` serves each paste on its own and shrugs off a failed one. It forks
/// into the background and stays until something else is copied.
#[cfg(all(unix, not(target_os = "macos")))]
fn write_image(mime: &str, bytes: Vec<u8>) {
    if x11() {
        serve("xclip", &["-selection", "clipboard", "-t", mime, "-i"], &bytes);
    } else {
        serve("wl-copy", &["--type", mime], &bytes);
    }
}

/// X11 lists what the clipboard holds under the TARGETS target.
#[cfg(all(unix, not(target_os = "macos")))]
fn read_image_x11() -> Option<Clip> {
    let xclip = |target: &str| {
        std::process::Command::new("xclip").args(["-selection", "clipboard", "-t", target, "-o"]).output().ok()
    };
    let targets = String::from_utf8(xclip("TARGETS")?.stdout).ok()?;
    let mime = IMAGE_TYPES.into_iter().find(|m| targets.lines().any(|t| t.trim() == *m))?;
    let bytes = xclip(mime)?.stdout;
    if bytes.is_empty() || too_big(mime, bytes.len()) {
        return None;
    }
    Some(Clip::Image { mime: mime.to_string(), bytes })
}

/// Pipe the bytes to a clipboard tool that forks and keeps serving them.
#[cfg(all(unix, not(target_os = "macos")))]
fn serve(program: &str, args: &[&str], bytes: &[u8]) {
    use std::io::Write;
    use std::process::{Command, Stdio};

    let child = Command::new(program)
        .args(args)
        .stdin(Stdio::piped())
        // The forked server inherits these; a pipe here would stay open for
        // as long as the image sits on the clipboard.
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn();
    let mut child = match child {
        Ok(child) => child,
        Err(e) => {
            tracing::warn!("cannot run {program}, is it installed? {e}");
            return;
        }
    };
    let written = child.stdin.take().expect("stdin is piped").write_all(bytes);
    match (written, child.wait()) {
        (Ok(()), Ok(status)) if status.success() => {}
        (written, status) => tracing::warn!("{program} did not take the clipboard: {written:?} {status:?}"),
    }
}

/// Windows names clipboard formats rather than typing them. These are the
/// names browsers, Office and the Snipping Tool keep the original bytes under.
#[cfg(windows)]
fn format_for(mime: &str) -> &'static str {
    match mime {
        "image/jpeg" => "JFIF",
        "image/gif" => "GIF",
        _ => "PNG",
    }
}

/// The original bytes when a program left them, so a screenshot crosses as
/// the PNG it already is. Otherwise the bitmap every Windows image has.
#[cfg(windows)]
fn read_image() -> Option<Clip> {
    use clipboard_win::{formats, get_clipboard, register_format};

    for mime in IMAGE_TYPES {
        let Some(id) = register_format(format_for(mime)) else { continue };
        let Ok(bytes) = get_clipboard::<Vec<u8>, _>(formats::RawData(id.get())) else { continue };
        if bytes.is_empty() {
            continue;
        }
        if too_big(mime, bytes.len()) {
            return None;
        }
        return Some(Clip::Image { mime: mime.to_string(), bytes });
    }
    read_bitmap()
}

/// Print Screen and older programs leave only a bitmap, which has to become a
/// PNG to travel. The watcher only reads after a change, so this runs once
/// per copy rather than every second.
#[cfg(windows)]
fn read_bitmap() -> Option<Clip> {
    use image::ImageEncoder;

    let image = arboard::Clipboard::new().and_then(|mut c| c.get_image()).ok()?;
    let mut bytes = Vec::new();
    image::codecs::png::PngEncoder::new(&mut bytes)
        .write_image(&image.bytes, image.width as u32, image.height as u32, image::ExtendedColorType::Rgba8)
        .inspect_err(|e| debug!("cannot encode the clipboard bitmap: {e}"))
        .ok()?;
    if too_big("image/png", bytes.len()) {
        return None;
    }
    Some(Clip::Image { mime: "image/png".into(), bytes })
}

/// The bytes go on under their own name, untouched, so reading them back finds
/// exactly what arrived and the watcher does not send it straight back. A
/// bitmap goes on beside them for programs that know nothing else, like Paint.
#[cfg(windows)]
fn write_image(mime: &str, bytes: Vec<u8>) {
    use clipboard_win::{formats, raw, register_format, Clipboard};

    // Decode before opening: the clipboard is shared by every program and
    // should be held for as short a time as possible.
    let dib = dib_of(&bytes);
    let Ok(_open) = Clipboard::new_attempts(10) else {
        debug!("cannot open the clipboard for {mime}");
        return;
    };
    if let Err(e) = raw::empty() {
        debug!("cannot clear the clipboard: {e}");
        return;
    }
    if let Some(id) = register_format(format_for(mime)) {
        if let Err(e) = raw::set_without_clear(id.get(), &bytes) {
            debug!("cannot put {mime} on the clipboard: {e}");
        }
    }
    match dib {
        Some(dib) => {
            if let Err(e) = raw::set_without_clear(formats::CF_DIB, &dib) {
                debug!("cannot put a bitmap of {mime} on the clipboard: {e}");
            }
        }
        None => debug!("cannot decode {mime}, only programs that read it directly can paste it"),
    }
}

/// An image as a `CF_DIB`: a `BITMAPINFOHEADER` then 32-bit BGRA rows, bottom
/// row first. Bottom-up is the layout every reader of the format handles.
#[cfg(windows)]
fn dib_of(bytes: &[u8]) -> Option<Vec<u8>> {
    let rgba = image::load_from_memory(bytes).ok()?.into_rgba8();
    let (w, h) = rgba.dimensions();
    let pixels = (w as usize) * (h as usize) * 4;
    let mut out = Vec::with_capacity(40 + pixels);
    out.extend_from_slice(&40u32.to_le_bytes()); // header size
    out.extend_from_slice(&(w as i32).to_le_bytes());
    out.extend_from_slice(&(h as i32).to_le_bytes()); // positive: bottom-up
    out.extend_from_slice(&1u16.to_le_bytes()); // planes
    out.extend_from_slice(&32u16.to_le_bytes()); // bits per pixel
    out.extend_from_slice(&0u32.to_le_bytes()); // BI_RGB, uncompressed
    out.extend_from_slice(&(pixels as u32).to_le_bytes());
    out.extend_from_slice(&[0; 16]); // resolution and palette: unused
    for row in rgba.rows().rev() {
        for p in row {
            out.extend_from_slice(&[p[2], p[1], p[0], p[3]]);
        }
    }
    Some(out)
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

    /// A 2×1 PNG, red then blue, must become a bitmap Windows can read: the
    /// right header, BGRA order, and one row of two pixels.
    #[cfg(windows)]
    #[test]
    fn an_image_becomes_a_bitmap_windows_can_read() {
        use image::ImageEncoder;

        let mut png = Vec::new();
        image::codecs::png::PngEncoder::new(&mut png)
            .write_image(&[255, 0, 0, 255, 0, 0, 255, 255], 2, 1, image::ExtendedColorType::Rgba8)
            .unwrap();
        let dib = dib_of(&png).unwrap();
        assert_eq!(dib.len(), 40 + 2 * 4);
        assert_eq!(&dib[0..4], &40u32.to_le_bytes(), "header size");
        assert_eq!(&dib[4..8], &2i32.to_le_bytes(), "width");
        assert_eq!(&dib[8..12], &1i32.to_le_bytes(), "height, bottom-up");
        assert_eq!(&dib[14..16], &32u16.to_le_bytes(), "bits per pixel");
        assert_eq!(&dib[40..], &[0, 0, 255, 255, 255, 0, 0, 255], "BGRA, red then blue");
        assert!(dib_of(b"not an image").is_none());
    }
}
