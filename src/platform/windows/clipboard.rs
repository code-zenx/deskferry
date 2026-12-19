//! The Windows clipboard: images under their registered formats, with a
//! bitmap beside them for older programs.

use tracing::debug;

use crate::clipboard::{too_big, Clip, IMAGE_TYPES};

/// Windows bumps a sequence number on every change. No number (the call can
/// fail without access to the window station) means no signal, so then it is
/// always yes.
pub fn changes() -> impl FnMut() -> bool + Send {
    let mut seq = clipboard_win::seq_num().map(|n| n.get());
    move || {
        let now = clipboard_win::seq_num().map(|n| n.get());
        now.is_none() || std::mem::replace(&mut seq, now) != now
    }
}

/// Windows names clipboard formats rather than typing them. These are the
/// names browsers, Office and the Snipping Tool keep the original bytes under.
fn format_for(mime: &str) -> &'static str {
    match mime {
        "image/jpeg" => "JFIF",
        "image/gif" => "GIF",
        _ => "PNG",
    }
}

/// The original bytes when a program left them, so a screenshot crosses as
/// the PNG it already is. Otherwise the bitmap every Windows image has.
pub fn read_image() -> Option<Clip> {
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
pub fn write_image(mime: &str, bytes: Vec<u8>) {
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

    /// A 2×1 PNG, red then blue, must become a bitmap Windows can read: the
    /// right header, BGRA order, and one row of two pixels.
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
