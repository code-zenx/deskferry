//! The bitrate the network can carry right now, found by watching it.
//!
//! A fixed bitrate on a link that cannot carry it overflows the slot over and
//! over: every overflow costs a keyframe, every keyframe is the biggest frame
//! there is, and the picture stutters. Turning the encoder down instead keeps
//! frames coming, only softer, until the link has room again.
//!
//! Two signals say the link is full: the round trip growing past the
//! quietest one seen (a queue is building somewhere on the path), and the
//! slot dropping frames (the queue is already in deskferry's own send buffer).
//! Either cuts the bitrate; a calm spell grows it back towards the ceiling.
//!
//! Changes are few and coarse on purpose: VideoToolbox takes a new rate for
//! free, but `vah264enc` restarts its GOP for one, so every change there
//! costs a keyframe.
//!
//! The idea, and its shape (delay first, loss as backup, cut fast, grow
//! slowly), come from TailRemote's congestion control:
//! <https://github.com/LewisOrton/tailremote> (`tailrtc/src/bwe.c`).

use std::time::{Duration, Instant};

/// How often the bitrate is reconsidered, and the least time between cuts.
const TICK: Duration = Duration::from_millis(500);
/// A round trip this much over the quietest one means a queue is building.
/// LAN round trips are a few milliseconds, and QUIC's smoothed round trip
/// rides out most Wi-Fi jitter below this.
const QUEUE: Duration = Duration::from_millis(15);
/// How long the link must be calm, and the last change past, before growing.
const CALM: Duration = Duration::from_secs(2);
const CUT: f64 = 0.7;
const GROW: f64 = 1.15;
/// How far the bitrate may fall, as a share of the ceiling: below this the
/// picture is not worth sending.
const FLOOR: u32 = 10;
/// How fast the quietest round trip follows a lasting rise (a new Wi-Fi
/// access point, say), as a share of the gap per tick.
const FOLLOW: u32 = 16;

pub struct Rate {
    ceiling: u32,
    bps: u32,
    quietest: Option<Duration>,
    last_tick: Instant,
    last_full: Option<Instant>,
    last_change: Option<Instant>,
}

impl Rate {
    pub fn new(ceiling: u32, now: Instant) -> Self {
        Self { ceiling, bps: ceiling, quietest: None, last_tick: now, last_full: None, last_change: None }
    }

    /// After a frame went out: `rtt` is the connection's smoothed round trip,
    /// `dropped` whether the slot dropped frames since the last call. The new
    /// bitrate, when it changed.
    pub fn update(&mut self, now: Instant, rtt: Duration, dropped: bool) -> Option<u32> {
        let quietest = *self.quietest.get_or_insert(rtt);
        if now.duration_since(self.last_tick) < TICK && !dropped {
            return None;
        }
        self.last_tick = now;
        self.quietest = Some(if rtt < quietest { rtt } else { quietest + (rtt - quietest) / FOLLOW });

        let since = |at: Option<Instant>| at.map_or(Duration::MAX, |at| now.duration_since(at));
        let full = dropped || rtt > quietest + QUEUE;
        if full {
            self.last_full = Some(now);
        }
        let factor = if full && since(self.last_change) >= TICK {
            CUT
        } else if !full && since(self.last_full) >= CALM && since(self.last_change) >= CALM {
            GROW
        } else {
            return None;
        };
        let bps = ((self.bps as f64 * factor).round() as u32).clamp(self.ceiling / FLOOR, self.ceiling);
        (bps != self.bps).then(|| {
            self.bps = bps;
            self.last_change = Some(now);
            bps
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const MBPS: u32 = 1_000_000;
    const LAN: Duration = Duration::from_millis(2);

    fn ms(n: u64) -> Duration {
        Duration::from_millis(n)
    }

    #[test]
    fn a_calm_link_keeps_the_ceiling() {
        let start = Instant::now();
        let mut rate = Rate::new(30 * MBPS, start);
        for i in 0..100 {
            assert_eq!(rate.update(start + ms(i * 100), LAN, false), None);
        }
    }

    #[test]
    fn a_dropped_frame_cuts_at_once_and_only_once_a_tick() {
        let start = Instant::now();
        let mut rate = Rate::new(30 * MBPS, start);
        assert_eq!(rate.update(start + ms(10), LAN, true), Some(21 * MBPS));
        assert_eq!(rate.update(start + ms(20), LAN, true), None, "one cut per tick, not per frame");
        assert_eq!(rate.update(start + ms(600), LAN, true), Some(14_700_000));
    }

    #[test]
    fn a_growing_round_trip_cuts_before_any_frame_is_lost() {
        let start = Instant::now();
        let mut rate = Rate::new(30 * MBPS, start);
        rate.update(start, LAN, false);
        assert_eq!(rate.update(start + ms(500), ms(10), false), None, "jitter is not a queue");
        assert_eq!(rate.update(start + ms(1000), ms(40), false), Some(21 * MBPS));
    }

    #[test]
    fn it_grows_back_only_after_a_calm_spell_and_never_past_the_ceiling() {
        let start = Instant::now();
        let mut rate = Rate::new(30 * MBPS, start);
        rate.update(start, LAN, true);
        assert_eq!(rate.update(start + ms(1500), LAN, false), None, "too soon after the cut");
        assert_eq!(rate.update(start + ms(2000), LAN, false), Some(24_150_000));
        assert_eq!(rate.update(start + ms(2500), LAN, false), None, "one step per calm spell");
        let mut bps = 0;
        for i in 5..100 {
            bps = rate.update(start + ms(i * 500), LAN, false).unwrap_or(bps);
        }
        assert_eq!(bps, 30 * MBPS);
    }

    #[test]
    fn it_never_falls_below_the_floor() {
        let start = Instant::now();
        let mut rate = Rate::new(30 * MBPS, start);
        let mut bps = 0;
        for i in 0..50 {
            bps = rate.update(start + ms(i * 500), LAN, true).unwrap_or(bps);
        }
        assert_eq!(bps, 3 * MBPS);
    }

    /// A path that got slower for good (a farther access point) must not
    /// hold the bitrate down forever once the queue is gone.
    #[test]
    fn a_lasting_rise_in_round_trip_becomes_the_new_normal() {
        let start = Instant::now();
        let mut rate = Rate::new(30 * MBPS, start);
        rate.update(start, LAN, false);
        let mut bps = 0;
        for i in 1..400 {
            bps = rate.update(start + ms(i * 500), ms(30), false).unwrap_or(bps);
        }
        assert_eq!(bps, 30 * MBPS);
    }
}
