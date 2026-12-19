//! A Linux client's screens: Hyprland's monitors, or X11's from xrandr.

use crate::screens::Screen;

/// Hyprland already knows the layout; asking it beats talking Wayland again.
/// Anything else (nullbyte's Xfce) is X11, where xrandr knows.
pub fn local() -> Vec<Screen> {
    let hyprland = hyprland();
    if hyprland.is_empty() { xrandr() } else { hyprland }
}

fn hyprland() -> Vec<Screen> {
    let output = std::process::Command::new("hyprctl").args(["-j", "monitors"]).output();
    let Ok(output) = output else { return Vec::new() };
    let Ok(monitors) = serde_json::from_slice::<Vec<serde_json::Value>>(&output.stdout) else {
        return Vec::new();
    };
    monitors
        .iter()
        .map(|m| Screen {
            name: m["name"].as_str().unwrap_or("display").to_string(),
            x: m["x"].as_i64().unwrap_or(0) as i32,
            y: m["y"].as_i64().unwrap_or(0) as i32,
            w: m["width"].as_u64().unwrap_or(0) as u32,
            h: m["height"].as_u64().unwrap_or(0) as u32,
        })
        .collect()
}

fn xrandr() -> Vec<Screen> {
    let Ok(output) = std::process::Command::new("xrandr").arg("--listmonitors").output() else { return Vec::new() };
    xrandr_monitors(&String::from_utf8_lossy(&output.stdout))
}

/// Mirrored outputs (a laptop panel cloned to HDMI) are one screen to the
/// cursor, so each spot on the desktop is listed once.
fn xrandr_monitors(text: &str) -> Vec<Screen> {
    let mut screens: Vec<Screen> = Vec::new();
    for s in text.lines().skip(1).filter_map(xrandr_monitor) {
        if !screens.iter().any(|o| (o.x, o.y, o.w, o.h) == (s.x, s.y, s.w, s.h)) {
            screens.push(s);
        }
    }
    screens
}

/// One line of `xrandr --listmonitors`: ` 0: +*HDMI-1 1920/528x1080/297+0+0  HDMI-1`.
fn xrandr_monitor(line: &str) -> Option<Screen> {
    let mut parts = line.split_whitespace();
    let geometry = parts.nth(2)?;
    let name = parts.last()?.to_string();
    let (size, at) = geometry.split_once('+')?;
    let (w, h) = size.split_once('x')?;
    let (x, y) = at.split_once('+')?;
    let pixels = |s: &str| s.split('/').next()?.parse().ok();
    Some(Screen { name, x: x.parse().ok()?, y: y.parse().ok()?, w: pixels(w)?, h: pixels(h)? })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn xrandr_lines_parse() {
        let screen = xrandr_monitor(" 1: +eDP-1 1920/309x1080/173+-1920+0  eDP-1").unwrap();
        assert_eq!(screen, Screen { name: "eDP-1".into(), x: -1920, y: 0, w: 1920, h: 1080 });
        assert!(xrandr_monitor("Monitors: 2").is_none());
        let mirrored = "Monitors: 2\n 0: +*HDMI-1 1920/528x1080/297+0+0  HDMI-1\n 1: +eDP-1 1920/309x1080/173+0+0  eDP-1\n";
        assert_eq!(xrandr_monitors(mirrored).len(), 1, "a mirror is one screen");
    }
}
