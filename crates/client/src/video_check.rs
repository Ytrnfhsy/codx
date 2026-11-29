//! The first launch's video check: the game starts on the High preset, and in the first
//! match it watches how smooth play is; if the slowest frames fall under the target, it
//! steps down a preset (High → Medium → Low) and watches again, until play is smooth or
//! the preset is Low. Then it is done for good (`Settings::video_checked`).
//!
//! The target is the 1% low (the frame rate of the slowest 1% of frames): a hitch is felt
//! more than the average. On a laptop's own graphics (docs/PERF.md) High's 1% low was
//! ~31 FPS and Medium's ~65: the check settles on Medium there.

use crate::settings::{Preset, Settings};

/// Play before measuring (the match's first moments load and settle).
const WARM_UP: f32 = 5.0;
/// Play measured for one verdict.
const SPAN: f32 = 15.0;
/// The slowest 1% of frames must keep at least this many frames a second.
pub const MIN_1PCT_LOW_FPS: f32 = 45.0;

#[derive(Default)]
pub struct VideoCheck {
    /// Seconds of play so far in this attempt.
    played: f32,
    /// Frame times measured (s).
    frames: Vec<f32>,
}

impl VideoCheck {
    /// Once a frame. `playing`: the player is in the match (not the lobby, a killcam, the
    /// results). Returns the preset it stepped down to, if it did.
    pub fn frame(&mut self, dt: f32, playing: bool, s: &mut Settings) -> Option<Preset> {
        if s.video_checked || s.read_only {
            return None;
        }
        // a player who picked their own options has chosen: leave them be
        let Some(now) = s.preset() else {
            return self.finish(s);
        };
        if !playing {
            // (only unbroken play counts: a pause starts the attempt again)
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
        match lower(now) {
            Some(next) if low < MIN_1PCT_LOW_FPS => {
                s.apply_preset(next);
                s.save();
                Some(next)
            }
            _ => self.finish(s),
        }
    }

    fn finish(&mut self, s: &mut Settings) -> Option<Preset> {
        s.video_checked = true;
        s.save();
        None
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

    /// Plays `secs` at frames of `ms`, with every 50th frame `slow_ms`.
    fn play(c: &mut VideoCheck, s: &mut Settings, secs: f32, ms: f32, slow_ms: f32) -> Vec<Preset> {
        let mut steps = Vec::new();
        let (mut t, mut i) = (0.0, 0);
        while t < secs {
            let dt = if i % 50 == 49 { slow_ms } else { ms } / 1000.0;
            steps.extend(c.frame(dt, true, s));
            t += dt;
            i += 1;
        }
        steps
    }

    fn fresh() -> Settings {
        let mut s = Settings::default();
        s.apply_preset(Preset::High);
        s
    }

    #[test]
    fn hitches_step_down_until_smooth() {
        let mut s = fresh();
        let mut c = VideoCheck::default();
        // High: a 33 ms hitch every 50 frames, 2% of them: the 1% low is ~30 FPS
        let steps = play(&mut c, &mut s, 20.5, 10.0, 33.3);
        assert_eq!(steps, vec![Preset::Medium]);
        assert!(!s.video_checked);
        // Medium keeps within the frame: done there
        let steps = play(&mut c, &mut s, 20.5, 7.0, 15.0);
        assert!(steps.is_empty());
        assert!(s.video_checked && s.preset() == Some(Preset::Medium));
    }

    #[test]
    fn a_smooth_computer_keeps_high_and_a_chosen_setup_is_left_alone() {
        let mut s = fresh();
        let mut c = VideoCheck::default();
        assert!(play(&mut c, &mut s, 20.5, 8.0, 12.0).is_empty());
        assert!(s.video_checked && s.preset() == Some(Preset::High));

        let mut s = fresh();
        s.render_scale = 0.7;
        let mut c = VideoCheck::default();
        assert!(play(&mut c, &mut s, 20.5, 40.0, 60.0).is_empty());
        assert!(s.video_checked && (s.render_scale - 0.7).abs() < 1e-6);
    }

    #[test]
    fn the_one_percent_low() {
        let mut f = vec![0.01; 99];
        f.push(0.05);
        assert!((one_percent_low(&f) - 20.0).abs() < 1e-3);
    }
}
