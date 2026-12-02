//! How good the network is lately: ping, the share of datagrams lost each way, how
//! unevenly the snapshots come, the interpolation delay. The scoreboard shows it in full;
//! the HUD shows a sign when it is bad.

use std::collections::VecDeque;

/// Over how long the figures are taken (s).
pub const WINDOW: f64 = 5.0;
/// Worse than any of these over `WINDOW` and the HUD shows the sign.
pub const BAD_PING: f32 = 0.150;
pub const BAD_LOSS: f32 = 0.02;
pub const BAD_JITTER: f32 = 0.030;

/// The figures over the last `WINDOW` seconds (s; shares 0..1).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct NetFigures {
    pub ping: f32,
    pub down: f32,
    pub up: f32,
    pub jitter: f32,
    pub interp: f32,
}

impl NetFigures {
    pub fn bad(&self) -> bool {
        self.ping > BAD_PING
            || self.down > BAD_LOSS
            || self.up > BAD_LOSS
            || self.jitter > BAD_JITTER
    }
}

#[derive(Default)]
pub struct NetQuality {
    /// (when, the share lost on the way down / up) as each was taken.
    down: VecDeque<(f64, f32)>,
    up: VecDeque<(f64, f32)>,
    /// (when, seconds since the snapshot before).
    gaps: VecDeque<(f64, f32)>,
    /// When to take the next share lost on the way down.
    pub next_take: f64,
}

fn trim<T>(q: &mut VecDeque<(f64, T)>, now: f64) {
    while q.front().is_some_and(|(t, _)| *t < now - WINDOW) {
        q.pop_front();
    }
}

fn mean(q: &VecDeque<(f64, f32)>) -> f32 {
    if q.is_empty() {
        0.0
    } else {
        q.iter().map(|(_, v)| v).sum::<f32>() / q.len() as f32
    }
}

impl NetQuality {
    pub fn down_loss(&mut self, now: f64, share: f32) {
        self.down.push_back((now, share));
        trim(&mut self.down, now);
    }

    /// What the server told with its ping (per mille).
    pub fn up_loss(&mut self, now: f64, per_mille: u16) {
        self.up.push_back((now, per_mille as f32 / 1000.0));
        trim(&mut self.up, now);
    }

    pub fn snapshot_gap(&mut self, now: f64, gap: f32) {
        self.gaps.push_back((now, gap));
        trim(&mut self.gaps, now);
    }

    /// The figures now, with the ping and interpolation delay as they are.
    pub fn figures(&mut self, now: f64, ping: f32, interp: f32) -> NetFigures {
        trim(&mut self.down, now);
        trim(&mut self.up, now);
        trim(&mut self.gaps, now);
        // how unevenly the snapshots come: the mean distance of the gaps from their mean
        let g = mean(&self.gaps);
        let jitter = if self.gaps.len() < 2 {
            0.0
        } else {
            self.gaps.iter().map(|(_, v)| (v - g).abs()).sum::<f32>() / self.gaps.len() as f32
        };
        NetFigures {
            ping,
            down: mean(&self.down),
            up: mean(&self.up),
            jitter,
            interp,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Snapshots every 33 ms, no loss, a 40 ms ping: good. Any one figure past its mark
    /// over the window: bad; and good again once it has passed out of the window.
    #[test]
    fn the_sign_shows_while_the_network_is_bad() {
        let mut q = NetQuality::default();
        let mut now = 0.0;
        let mut run = |q: &mut NetQuality, secs: f64, gap: f32, down: f32, up: u16| {
            let mut k = 0;
            while k as f64 * 0.033 < secs {
                now += 0.033;
                q.snapshot_gap(now, gap * if k % 2 == 0 { 1.0 } else { -1.0 } + 0.033);
                if k % 30 == 0 {
                    q.down_loss(now, down);
                    q.up_loss(now, up);
                }
                k += 1;
            }
            now
        };
        let t = run(&mut q, 6.0, 0.002, 0.0, 0);
        let f = q.figures(t, 0.04, 0.08);
        assert!(!f.bad(), "{f:?}");
        assert!(f.jitter < 0.005);
        // snapshots 33 ± 40 ms apart
        let t = run(&mut q, 6.0, 0.040, 0.0, 0);
        assert!(q.figures(t, 0.04, 0.08).bad());
        let t = run(&mut q, 6.0, 0.002, 0.0, 0);
        assert!(
            !q.figures(t, 0.04, 0.08).bad(),
            "over once out of the window"
        );
        // 5% lost on the way down; then 3% up
        let t = run(&mut q, 6.0, 0.002, 0.05, 0);
        assert!(q.figures(t, 0.04, 0.08).bad());
        let t = run(&mut q, 6.0, 0.002, 0.0, 30);
        let f = q.figures(t, 0.04, 0.08);
        assert!(f.bad() && (f.up - 0.03).abs() < 1e-4, "{f:?}");
        // a high ping alone
        let t = run(&mut q, 6.0, 0.002, 0.0, 0);
        assert!(q.figures(t, 0.2, 0.08).bad());
        assert!(!q.figures(t, 0.12, 0.08).bad());
    }
}
