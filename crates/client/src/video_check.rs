//! The first launch's video check: the game starts on the High preset, and in the first
//! match it watches how smooth play is; if the slowest frames fall under the target, it
//! steps down a preset (High → Medium → Low) and watches again, until play is smooth or
//! the preset is Low. Then it is done for good (`Settings::video_checked`). After a step
//! down the player can take it back with a key for a while (`revert`).
//!
//! Only live play counts: the player in the match, on foot or in a vehicle (not the plane
//! before the jump, the lobby, a killcam, the results, a menu or the chat, a minimised
//! window); the first seconds of it are left out (the match loads and settles), and a
//! break starts the count again.
//!
//! The target is the 1% low (the frame rate of the slowest 1% of frames): a hitch is felt
//! more than the average. On a laptop's own graphics (docs/PERF.md) High keeps it since
//! the render pass fix; before, its 1% low was ~31 FPS and the check settled on Medium.

use crate::settings::{Preset, Settings};

/// Live play left out at the start (and after every break).
const WARM_UP: f32 = 10.0;
/// Play measured for one verdict.
const SPAN: f32 = 15.0;
/// The slowest 1% of frames must keep at least this many frames a second.
pub const MIN_1PCT_LOW_FPS: f32 = 45.0;
/// A frame this long is no frame of play (the window was hidden or the game stalled on
/// something else): the attempt starts again.
const STALL: f32 = 0.25;
/// How long after a step down the key takes it back (s).
pub const REVERT_SECS: f64 = 12.0;

pub struct VideoCheck {
    /// The 1% low below which it steps down (`MIN_1PCT_LOW_FPS`, or a test's own).
    threshold: f32,
    /// Seconds of live play so far in this attempt.
    played: f32,
    /// Frame times measured (s).
    frames: Vec<f32>,
    /// After a step down: the preset before it, and until when the key brings it back.
    revert: Option<(Preset, f64)>,
}

impl Default for VideoCheck {
    fn default() -> Self {
        VideoCheck::new(MIN_1PCT_LOW_FPS)
    }
}

/// What a frame of the check came to.
#[derive(Debug, PartialEq)]
pub enum Verdict {
    /// The preset was stepped down from the first to the second.
    Lowered(Preset, Preset),
}

impl VideoCheck {
    /// A check that steps down below `threshold` FPS of 1% low.
    pub fn new(threshold: f32) -> VideoCheck {
        VideoCheck {
            threshold,
            played: 0.0,
            frames: Vec::new(),
            revert: None,
        }
    }

    /// Once a frame. `dt`: the frame's real time (s); `live`: the player is in live play
    /// (see the module's note); `now`: the clock (s).
    pub fn frame(&mut self, dt: f32, live: bool, now: f64, s: &mut Settings) -> Option<Verdict> {
        if self.revert.is_some_and(|(_, until)| now > until) {
            self.revert = None;
        }
        if s.video_checked || s.read_only {
            return None;
        }
        // a player who picked their own options has chosen: leave them be
        let Some(current) = s.preset() else {
            self.finish(s);
            return None;
        };
        if !live || dt > STALL {
            // (only unbroken play counts)
            self.played = 0.0;
            self.frames.clear();
            return None;
        }
        self.played += dt;
        if self.played < WARM_UP {
            return None;
        }
        self.frames.push(dt);
        if self.played < WARM_UP + SPAN {
            return None;
        }
        let low = one_percent_low(&self.frames);
        self.played = 0.0;
        self.frames.clear();
        match lower(current) {
            Some(next) if low < self.threshold => {
                s.apply_preset(next);
                s.auto_preset = true;
                s.save();
                // (back to what the player had before the first step, not just one up)
                let first = self.revert.map_or(current, |(p, _)| p);
                self.revert = Some((first, now + REVERT_SECS));
                Some(Verdict::Lowered(current, next))
            }
            _ => {
                self.finish(s);
                None
            }
        }
    }

    /// The key after a step down: the preset before it comes back, and the check is over
    /// (the player chose). Returns that preset, or nothing if it is too late.
    pub fn revert(&mut self, now: f64, s: &mut Settings) -> Option<Preset> {
        let (p, until) = self.revert.take()?;
        if now > until {
            return None;
        }
        s.apply_preset(p);
        s.auto_preset = false;
        self.finish(s);
        Some(p)
    }

    fn finish(&mut self, s: &mut Settings) {
        s.video_checked = true;
        s.save();
        self.played = 0.0;
        self.frames.clear();
    }
}

/// The preset a step below.
fn lower(p: Preset) -> Option<Preset> {
    match p {
        Preset::Ultra => Some(Preset::High),
        Preset::High => Some(Preset::Medium),
        Preset::Medium => Some(Preset::Low),
        Preset::Low => None,
    }
}

/// The frame rate of the slowest 1% of `frames` (seconds each), on average.
pub fn one_percent_low(frames: &[f32]) -> f32 {
    let mut v = frames.to_vec();
    v.sort_by(|a, b| b.total_cmp(a));
    let worst = &v[..(v.len() / 100).max(1).min(v.len())];
    let mean = worst.iter().sum::<f32>() / worst.len().max(1) as f32;
    if mean > 0.0 {
        1.0 / mean
    } else {
        0.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Plays `secs` from `*t` at frames of `ms`, with every 50th frame `slow_ms`.
    fn play(
        c: &mut VideoCheck,
        s: &mut Settings,
        t: &mut f64,
        secs: f64,
        ms: f32,
        slow_ms: f32,
        live: bool,
    ) -> Vec<Verdict> {
        let mut out = Vec::new();
        let (end, mut i) = (*t + secs, 0);
        while *t < end {
            let dt = if i % 50 == 49 { slow_ms } else { ms } / 1000.0;
            out.extend(c.frame(dt, live, *t, s));
            *t += dt as f64;
            i += 1;
        }
        out
    }

    fn fresh() -> Settings {
        let mut s = Settings::default();
        s.apply_preset(Preset::High);
        s
    }

    #[test]
    fn hitches_step_down_until_smooth() {
        let (mut s, mut c, mut t) = (fresh(), VideoCheck::default(), 0.0);
        // High: a 33 ms hitch every 50 frames, 2% of them: the 1% low is ~30 FPS
        let v = play(&mut c, &mut s, &mut t, 25.5, 10.0, 33.3, true);
        assert_eq!(v, vec![Verdict::Lowered(Preset::High, Preset::Medium)]);
        assert!(!s.video_checked && s.auto_preset);
        // Medium keeps within the frame: done there
        assert!(play(&mut c, &mut s, &mut t, 25.5, 7.0, 15.0, true).is_empty());
        assert!(s.video_checked && s.preset() == Some(Preset::Medium) && s.auto_preset);
    }

    #[test]
    fn only_unbroken_live_play_counts() {
        let (mut s, mut c, mut t) = (fresh(), VideoCheck::default(), 0.0);
        // slow, but never live (the plane, a menu…): nothing happens
        assert!(play(&mut c, &mut s, &mut t, 60.0, 10.0, 33.3, false).is_empty());
        // live, but broken every 20 s (shorter than warm-up and measuring together)
        for _ in 0..3 {
            assert!(play(&mut c, &mut s, &mut t, 20.0, 10.0, 33.3, true).is_empty());
            assert!(play(&mut c, &mut s, &mut t, 1.0, 10.0, 10.0, false).is_empty());
        }
        // a stalled frame (the window hidden) breaks it too
        assert!(play(&mut c, &mut s, &mut t, 20.0, 10.0, 33.3, true).is_empty());
        assert!(play(&mut c, &mut s, &mut t, 0.5, 400.0, 400.0, true).is_empty());
        assert!(!s.video_checked && s.preset() == Some(Preset::High));
    }

    #[test]
    fn the_key_takes_a_step_down_back_for_a_while() {
        let (mut s, mut c, mut t) = (fresh(), VideoCheck::default(), 0.0);
        play(&mut c, &mut s, &mut t, 25.5, 10.0, 33.3, true);
        assert_eq!(s.preset(), Some(Preset::Medium));
        assert_eq!(c.revert(t + 1.0, &mut s), Some(Preset::High));
        assert!(s.video_checked && !s.auto_preset && s.preset() == Some(Preset::High));
        // once only, and not after the time is up
        assert_eq!(c.revert(t + 2.0, &mut s), None);
        let (mut s, mut c, mut t) = (fresh(), VideoCheck::default(), 0.0);
        play(&mut c, &mut s, &mut t, 25.5, 10.0, 33.3, true);
        assert_eq!(c.revert(t + REVERT_SECS + 1.0, &mut s), None);
        assert_eq!(s.preset(), Some(Preset::Medium));
    }

    #[test]
    fn a_smooth_computer_keeps_high_and_a_chosen_setup_is_left_alone() {
        let (mut s, mut c, mut t) = (fresh(), VideoCheck::default(), 0.0);
        assert!(play(&mut c, &mut s, &mut t, 25.5, 8.0, 12.0, true).is_empty());
        assert!(s.video_checked && s.preset() == Some(Preset::High) && !s.auto_preset);

        let (mut s, mut c, mut t) = (fresh(), VideoCheck::default(), 0.0);
        s.render_scale = 0.7;
        assert!(play(&mut c, &mut s, &mut t, 25.5, 40.0, 60.0, true).is_empty());
        assert!(s.video_checked && (s.render_scale - 0.7).abs() < 1e-6);
    }

    #[test]
    fn a_test_threshold_steps_down_even_smooth_play() {
        let (mut s, mut c, mut t) = (fresh(), VideoCheck::new(500.0), 0.0);
        let v = play(&mut c, &mut s, &mut t, 25.5, 4.0, 5.0, true);
        assert_eq!(v, vec![Verdict::Lowered(Preset::High, Preset::Medium)]);
        let v = play(&mut c, &mut s, &mut t, 25.5, 4.0, 5.0, true);
        assert_eq!(v, vec![Verdict::Lowered(Preset::Medium, Preset::Low)]);
        // Low is the bottom: done
        assert!(play(&mut c, &mut s, &mut t, 25.5, 4.0, 5.0, true).is_empty());
        assert!(s.video_checked && s.preset() == Some(Preset::Low));
    }

    #[test]
    fn the_one_percent_low() {
        let mut f = vec![0.01; 99];
        f.push(0.05);
        assert!((one_percent_low(&f) - 20.0).abs() < 1e-3);
    }
}
