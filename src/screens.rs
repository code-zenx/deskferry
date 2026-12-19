//! What screens each machine has, so the arrange window can draw the real
//! layout instead of four abstract compass points. Each system lists its own
//! (`Platform::screens`); this is the shape they travel in.

#[derive(Clone, Debug, PartialEq)]
pub struct Screen {
    pub name: String,
    pub x: i32,
    pub y: i32,
    pub w: u32,
    pub h: u32,
}

impl Screen {
    pub fn encode(&self, out: &mut Vec<u8>) {
        out.extend_from_slice(&self.x.to_le_bytes());
        out.extend_from_slice(&self.y.to_le_bytes());
        out.extend_from_slice(&self.w.to_le_bytes());
        out.extend_from_slice(&self.h.to_le_bytes());
        let name = self.name.as_bytes();
        out.push(name.len().min(u8::MAX as usize) as u8);
        out.extend_from_slice(&name[..name.len().min(u8::MAX as usize)]);
    }

    /// Returns the screen and how many bytes it used.
    pub fn decode(b: &[u8]) -> Option<(Screen, usize)> {
        let x = i32::from_le_bytes(b.get(0..4)?.try_into().ok()?);
        let y = i32::from_le_bytes(b.get(4..8)?.try_into().ok()?);
        let w = u32::from_le_bytes(b.get(8..12)?.try_into().ok()?);
        let h = u32::from_le_bytes(b.get(12..16)?.try_into().ok()?);
        let len = *b.get(16)? as usize;
        let name = String::from_utf8_lossy(b.get(17..17 + len)?).into_owned();
        Some((Screen { name, x, y, w, h }, 17 + len))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn screens_survive_the_wire() {
        let screen = Screen { name: "DP-1".into(), x: -1920, y: 0, w: 2560, h: 1440 };
        let mut bytes = Vec::new();
        screen.encode(&mut bytes);
        let (decoded, used) = Screen::decode(&bytes).unwrap();
        assert_eq!(decoded, screen);
        assert_eq!(used, bytes.len());
    }

    #[test]
    fn a_truncated_screen_is_refused() {
        let mut bytes = Vec::new();
        Screen { name: "x".into(), x: 0, y: 0, w: 1, h: 1 }.encode(&mut bytes);
        for len in 0..bytes.len() {
            assert!(Screen::decode(&bytes[..len]).is_none(), "accepted {len} bytes");
        }
    }

    #[test]
    fn every_screen_reported_is_one_that_could_be_drawn() {
        use crate::platform::{Os, Platform};
        let screens = Os::screens();
        assert!(screens.iter().all(|s| s.w > 0 && s.h > 0), "{screens:?}");
        // Asking for the screens needs a session to ask. Over SSH or in CI
        // there is no compositor and reporting nothing is the right answer;
        // where there is one, a machine with no screen would make the arrange
        // window lie.
        let session = cfg!(any(target_os = "macos", windows))
            || std::env::var_os("WAYLAND_DISPLAY").is_some()
            || std::env::var_os("DISPLAY").is_some();
        assert!(!session || !screens.is_empty(), "a machine with a display must report one");
    }
}
