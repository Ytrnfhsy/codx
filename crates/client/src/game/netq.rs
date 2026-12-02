//! How good the network is lately: ping, the share of datagrams lost each way, how
//! unevenly the snapshots take to come (jitter), the interpolation delay. The scoreboard shows it in full;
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
    /// (when, how long a snapshot took to come: from its tick to our frame, give or take
    /// a constant: the clocks differ).
    transit: VecDeque<(f64, f32)>,
    /// (when, how long a frame took).
    frames: VecDeque<(f64, f32)>,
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

    /// A snapshot of the server's time `sent` came in the frame at `now` (our clock;
    /// only the differences between snapshots count).
    pub fn snapshot(&mut self, now: f64, sent: f64) {
        self.transit.push_back((now, (now - sent) as f32));
        trim(&mut self.transit, now);
    }

    pub fn frame(&mut self, now: f64, dt: f32) {
        self.frames.push_back((now, dt));
        trim(&mut self.frames, now);
    }

    /// The figures now, with the ping and interpolation delay as they are.
    pub fn figures(&mut self, now: f64, ping: f32, interp: f32) -> NetFigures {
        trim(&mut self.down, now);
        trim(&mut self.up, now);
        trim(&mut self.transit, now);
        trim(&mut self.frames, now);
        // jitter: how far the snapshots' times on the way are from their mean, on average;
        // less what our frames add on their own (one is seen at the next frame: over a
        // frame of F that is F/4 on average), which is not the network's
        let m = mean(&self.transit);
        let spread = if self.transit.len() < 2 {
            0.0
        } else {
            self.transit.iter().map(|(_, v)| (v - m).abs()).sum::<f32>() / self.transit.len() as f32
        };
        NetFigures {
            ping,
            down: mean(&self.down),
            up: mean(&self.up),
            jitter: (spread - mean(&self.frames) / 4.0).max(0.0),
            interp,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Snapshots every 33 ms seen at the next frame. A steady network: good whatever the
    /// frame rate; a very uneven one (0..200 ms on the way: 50 ms from the mean on
    /// average): bad, 20 fps or 144; loss or ping past its mark: bad.
    #[test]
    fn the_sign_shows_while_the_network_is_bad() {
        // (seconds of play, frame time, the network's jitter, loss down, loss up ‰)
        let run = |secs: f64, frame: f64, jitter: f64, down: f32, up: u16| {
            let mut q = NetQuality::default();
            let mut rng = toon_shared::rng::Rng::new(5);
            let mut arrivals: Vec<(f64, f64)> = (0..(secs / 0.033) as usize)
                .map(|k| {
                    let sent = k as f64 * 0.033;
                    (
                        sent + 0.05 + rng.range(0.0, 2.0 * jitter as f32) as f64,
                        sent,
                    )
                })
                .collect();
            arrivals.sort_by(|a, b| a.0.total_cmp(&b.0));
            let mut now = 0.0;
            let mut next = 0;
            while now < secs {
                now += frame;
                q.frame(now, frame as f32);
                while next < arrivals.len() && arrivals[next].0 <= now {
                    q.snapshot(now, arrivals[next].1);
                    next += 1;
                }
                if (now / 1.0).fract() < frame {
                    q.down_loss(now, down);
                    q.up_loss(now, up);
                }
            }
            q.figures(now, 0.04, 0.08)
        };
        for frame in [1.0 / 144.0, 1.0 / 60.0, 1.0 / 20.0] {
            let f = run(6.0, frame, 0.0, 0.0, 0);
            assert!(!f.bad() && f.jitter < 0.005, "{frame}: {f:?}");
            assert!(run(6.0, frame, 0.002, 0.0, 0).jitter < 0.005);
            let f = run(6.0, frame, 0.1, 0.0, 0);
            assert!(f.bad(), "{frame}: {f:?}");
        }
        assert!(run(6.0, 1.0 / 60.0, 0.0, 0.05, 0).bad());
        let f = run(6.0, 1.0 / 60.0, 0.0, 0.0, 30);
        assert!(f.bad() && (f.up - 0.03).abs() < 1e-4, "{f:?}");
        let f = NetFigures {
            ping: 0.2,
            ..run(6.0, 1.0 / 60.0, 0.0, 0.0, 0)
        };
        assert!(f.bad());
        let f = NetFigures { ping: 0.12, ..f };
        assert!(!f.bad());
    }
}
