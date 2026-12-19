//! Wayland offers the clipboard by MIME type and says when it changes; X11
//! (nullbyte's Xfce) goes through xclip.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use tracing::debug;

use crate::clipboard::{too_big, Clip, IMAGE_TYPES, MAX_IMAGE};

mod wayland;

/// Wayland announces each new copy. X11, or a compositor without
/// data-control, has no signal, so there it is always yes.
pub fn changes() -> impl FnMut() -> bool + Send {
    let flag = Arc::new(AtomicBool::new(false));
    let watching = !x11()
        && wayland::watch(flag.clone())
            .inspect_err(|e| debug!("no clipboard change events, reading every second: {e:#}"))
            .is_ok();
    let flag = watching.then_some(flag);
    move || flag.as_ref().is_none_or(|flag| flag.swap(false, Ordering::Relaxed))
}

/// arboard's X11 clipboard dies with the process' last handle unless a
/// clipboard manager takes it over; xclip keeps serving on its own.
pub fn write_text(text: String) {
    if x11() {
        serve("xclip", &["-selection", "clipboard", "-i"], text.as_bytes());
    } else {
        crate::clipboard::set_text(text);
    }
}

/// No Wayland means X11 (nullbyte's Xfce), where xclip does the clipboard.
fn x11() -> bool {
    std::env::var_os("WAYLAND_DISPLAY").is_none()
}

/// Wayland offers the clipboard by MIME type directly, so the bytes come
/// across as they are.
pub fn read_image() -> Option<Clip> {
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
pub fn write_image(mime: &str, bytes: Vec<u8>) {
    if x11() {
        serve("xclip", &["-selection", "clipboard", "-t", mime, "-i"], &bytes);
    } else {
        serve("wl-copy", &["--type", mime], &bytes);
    }
}

/// X11 lists what the clipboard holds under the TARGETS target.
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
