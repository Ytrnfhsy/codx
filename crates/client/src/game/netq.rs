//! How good the network is lately: ping, the share of datagrams lost each way, how
//! unevenly the snapshots take to come (jitter), the interpolation delay. The scoreboard shows it in full;
//! the HUD shows a sign when it is bad.

use std::collections::VecDeque;

/// Over how long the figures are taken (s).
pub const WINDOW: f64 = 5.0;
/// Worse than any of these over `WINDOW` and the HUD shows the sign.
pub const BAD_PING: f32 = 0.150;
pub const BAD_LOSS: f32 = 0.03;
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
    /// The figure furthest past its mark: 0 ping, 1 loss down, 2 loss up, 3 jitter.
    pub fn worst(&self) -> usize {
        [
            self.ping / BAD_PING,
            self.down / BAD_LOSS,
            self.up / BAD_LOSS,
            self.jitter / BAD_JITTER,
        ]
        .into_iter()
        .enumerate()
        .max_by(|a, b| a.1.total_cmp(&b.1))
        .map_or(0, |o| o.0)
    }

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
    /// (when, how long a snapshot took to come: from its tick to when it came, give or
    /// take a constant: the clocks differ).
    transit: VecDeque<(f64, f32)>,
    /// When to take the next share lost on the way down.
    pub next_take: f64,
}

fn trim<T>(q: &mut VecDeque<(f64, T)>, now: f64) {
    while q.front().is_some_and(|(t, _)| *t < now - WINDOW) {
        q.pop_front();
    }
}

/// The middle value.
fn median(mut v: Vec<f32>) -> f32 {
    if v.is_empty() {
        return 0.0;
    }
    v.sort_by(f32::total_cmp);
    v[v.len() / 2]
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

    /// A snapshot of the server's time `sent` came at `at` (our clock, when it came, not
    /// the frame that took it in; only the differences between snapshots count).
    pub fn snapshot(&mut self, at: f64, sent: f64) {
        self.transit.push_back((at, (at - sent) as f32));
        trim(&mut self.transit, at);
    }

    /// The figures now, with the ping and interpolation delay as they are.
    pub fn figures(&mut self, now: f64, ping: f32, interp: f32) -> NetFigures {
        trim(&mut self.down, now);
        trim(&mut self.up, now);
        trim(&mut self.transit, now);
        // jitter: how far the snapshots' times on the way typically are from the usual one
        // (the median of the distances from the median): a network uneven all along, not
        // one pause — a lost burst, a hiccup — which would otherwise count for seconds
        let mid = median(self.transit.iter().map(|(_, v)| *v).collect());
        let jitter = if self.transit.len() < 2 {
            0.0
        } else {
            median(self.transit.iter().map(|(_, v)| (v - mid).abs()).collect())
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

    /// Snapshots every 33 ms, each noted when it came, taken in at the next frame. A steady
    /// network: good whatever the frame rate, and with the game pausing now and then; a very
    /// uneven one (0..200 ms on the way): bad, 20 fps or 144; one long pause of the network
    /// itself (a lost burst): not; loss or ping past its mark: bad.
    #[test]
    fn the_sign_shows_while_the_network_is_bad() {
        // (seconds of play, frame time, the network's jitter, loss down, loss up ‰, a
        // pause of the network: everything from `.0` held until `.1`, and whether the game
        // stops for 0.3 s every second)
        let run_with = |secs: f64,
                        frame: f64,
                        jitter: f64,
                        down: f32,
                        up: u16,
                        pause: Option<(f64, f64)>,
                        hitches: bool| {
            let mut q = NetQuality::default();
            let mut rng = toon_shared::rng::Rng::new(5);
            let mut arrivals: Vec<(f64, f64)> = (0..(secs / 0.033) as usize)
                .map(|k| {
                    let sent = k as f64 * 0.033;
                    let mut at = sent + 0.05 + rng.range(0.0, 2.0 * jitter as f32) as f64;
                    if let Some((from, to)) = pause {
                        if at > from && at < to {
                            at = to;
                        }
                    }
                    (at, sent)
                })
                .collect();
            arrivals.sort_by(|a, b| a.0.total_cmp(&b.0));
            let (mut now, mut next) = (0.0, 0);
            while now < secs {
                now += frame;
                if hitches && (now % 1.0) < frame {
                    now += 0.3;
                }
                // (each noted when it came, taken in at this frame)
                while next < arrivals.len() && arrivals[next].0 <= now {
                    q.snapshot(arrivals[next].0, arrivals[next].1);
                    next += 1;
                }
                if (now / 1.0).fract() < frame {
                    q.down_loss(now, down);
                    q.up_loss(now, up);
                }
            }
            q.figures(now, 0.04, 0.08)
        };
        let run = |secs: f64, frame: f64, jitter: f64, down: f32, up: u16| {
            run_with(secs, frame, jitter, down, up, None, false)
        };
        for frame in [1.0 / 144.0, 1.0 / 60.0, 1.0 / 20.0] {
            let f = run(6.0, frame, 0.0, 0.0, 0);
            assert!(!f.bad() && f.jitter < 0.005, "{frame}: {f:?}");
            assert!(run(6.0, frame, 0.002, 0.0, 0).jitter < 0.005);
            let f = run(6.0, frame, 0.1, 0.0, 0);
            assert!(f.bad(), "{frame}: {f:?}");
            // the game's own pauses are not the network's
            let f = run_with(6.0, frame, 0.002, 0.0, 0, None, true);
            assert!(!f.bad() && f.jitter < 0.005, "{frame}, hitches: {f:?}");
        }
        // one pause of the network itself (half a second held back): not a bad network
        let f = run_with(6.0, 1.0 / 60.0, 0.002, 0.0, 0, Some((3.0, 3.5)), false);
        assert!(!f.bad(), "one pause: {f:?}");
        assert!(run(6.0, 1.0 / 60.0, 0.0, 0.05, 0).bad());
        let f = run(6.0, 1.0 / 60.0, 0.0, 0.0, 40);
        assert!(f.bad() && (f.up - 0.04).abs() < 1e-4, "{f:?}");
        // (1-2% lost, as on a Wi-Fi: not bad yet)
        assert!(!run(6.0, 1.0 / 60.0, 0.0, 0.02, 20).bad());
        let f = NetFigures {
            ping: 0.2,
            ..run(6.0, 1.0 / 60.0, 0.0, 0.0, 0)
        };
        assert!(f.bad());
        let f = NetFigures { ping: 0.12, ..f };
        assert!(!f.bad());
    }
}
