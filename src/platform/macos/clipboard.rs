//! The pasteboard keeps the original bytes under a UTI, so a screenshot
//! crosses without ever becoming pixels.

use tracing::debug;

use crate::clipboard::{too_big, Clip, IMAGE_TYPES};

/// macOS counts every change to the pasteboard.
pub fn changes() -> impl FnMut() -> bool + Send {
    let mut count = objc2_app_kit::NSPasteboard::generalPasteboard().changeCount();
    move || {
        let now = objc2_app_kit::NSPasteboard::generalPasteboard().changeCount();
        std::mem::replace(&mut count, now) != now
    }
}

/// macOS keeps the original bytes on the pasteboard under a UTI, so a
/// screenshot can be moved across without ever becoming pixels.
pub fn read_image() -> Option<Clip> {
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

pub fn write_image(mime: &str, bytes: Vec<u8>) {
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
fn uti_for(mime: &str) -> &'static str {
    match mime {
        "image/jpeg" => "public.jpeg",
        "image/gif" => "com.compuserve.gif",
        _ => "public.png",
    }
}
