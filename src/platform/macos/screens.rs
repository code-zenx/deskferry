//! The Mac's screens, as CoreGraphics lists them.

use crate::screens::Screen;

/// The vendor number DeskFerry's own virtual display reports ("df"), so it can
/// be told apart from a real monitor.
pub(super) const OWN_VENDOR: u32 = 0x6466;

/// The screens attached to this machine, left to right as the system sees them.
/// Leaves out deskferry's own virtual display: it stands in for the peer's screen,
/// and counting it would renumber the real displays the config refers to.
pub fn local() -> Vec<Screen> {
    use objc2_core_foundation::CGRect;

    #[link(name = "CoreGraphics", kind = "framework")]
    unsafe extern "C" {
        fn CGGetActiveDisplayList(max: u32, displays: *mut u32, count: *mut u32) -> i32;
        fn CGDisplayBounds(display: u32) -> CGRect;
        fn CGDisplayVendorNumber(display: u32) -> u32;
    }

    let mut ids = [0u32; 8];
    let mut found = 0u32;
    if unsafe { CGGetActiveDisplayList(ids.len() as u32, ids.as_mut_ptr(), &mut found) } != 0 {
        return Vec::new();
    }
    ids.iter()
        .take(found as usize)
        .filter(|&&id| unsafe { CGDisplayVendorNumber(id) } != OWN_VENDOR)
        .enumerate()
        .map(|(i, &id)| {
            let bounds = unsafe { CGDisplayBounds(id) };
            Screen {
                name: format!("Display {}", i + 1),
                x: bounds.origin.x as i32,
                y: bounds.origin.y as i32,
                w: bounds.size.width as u32,
                h: bounds.size.height as u32,
            }
        })
        .collect()
}
