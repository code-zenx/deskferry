//! Windows' monitors, in physical pixels.

use crate::screens::Screen;

/// Every monitor in the virtual desktop, in physical pixels. The process is
/// per-monitor DPI aware (see `Windows::prepare`), so these are the same coordinates the
/// input hook reports and a scaled display is not drawn shrunk.
pub fn local() -> Vec<Screen> {
    use windows::core::BOOL;
    use windows::Win32::Foundation::{LPARAM, RECT};
    use windows::Win32::Graphics::Gdi::{EnumDisplayMonitors, GetMonitorInfoW, HDC, HMONITOR, MONITORINFOEXW};

    unsafe extern "system" fn found(monitor: HMONITOR, _: HDC, _: *mut RECT, out: LPARAM) -> BOOL {
        // SAFETY: `out` is the `Vec` passed below, alive for the whole call.
        let screens = unsafe { &mut *(out.0 as *mut Vec<Screen>) };
        let mut info = MONITORINFOEXW::default();
        info.monitorInfo.cbSize = std::mem::size_of::<MONITORINFOEXW>() as u32;
        if unsafe { GetMonitorInfoW(monitor, &mut info.monitorInfo) }.as_bool() {
            let r = info.monitorInfo.rcMonitor;
            let name = String::from_utf16_lossy(&info.szDevice);
            // `\\.\DISPLAY1`, NUL-padded: keep the part a person recognises.
            let name = name.trim_end_matches('\0').trim_start_matches(r"\\.\").to_string();
            screens.push(Screen {
                name,
                x: r.left,
                y: r.top,
                w: (r.right - r.left).max(0) as u32,
                h: (r.bottom - r.top).max(0) as u32,
            });
        }
        true.into()
    }

    let mut screens: Vec<Screen> = Vec::new();
    let out = LPARAM(&mut screens as *mut Vec<Screen> as isize);
    let _ = unsafe { EnumDisplayMonitors(None, None, Some(found), out) };
    screens.retain(|s| s.w > 0 && s.h > 0);
    // Left to right, as the other platforms list them.
    screens.sort_by_key(|s| (s.x, s.y));
    screens
}
