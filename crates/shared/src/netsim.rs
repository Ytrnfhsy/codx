//! A bad network on purpose, for testing: datagrams held back (lag, jitter: they can
//! overtake each other) and lost, one way at a time (`Wire`), and a count of what the
//! lost ones carried (`Tally`), so that a run tells *what* a loss costs, not just how
//! many datagrams.
//!
//! Only reliable messages come through every loss (they are sent again until
//! acknowledged: they arrive late, `net::RelStats`); an unreliable message in a lost
//! datagram is gone, and a big one cut into pieces is gone when any piece is.

use crate::net;
use crate::protocol::{C2S, S2C};
use crate::rng::Rng;
use std::collections::{BTreeMap, HashMap};

/// How bad the network is made.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Impair {
    /// One way, in seconds.
    pub lag: f64,
    /// Each datagram's lag is off by up to this much either way (s).
    pub jitter: f64,
    /// Share of datagrams lost (0..1).
    pub loss: f32,
    pub seed: u64,
}

impl Impair {
    pub fn active(&self) -> bool {
        self.lag > 0.0 || self.jitter > 0.0 || self.loss > 0.0
    }

    /// "60 ms ± 20, 1% lost".
    pub fn describe(&self) -> String {
        format!(
            "{:.0} ms ± {:.0}, {:.1}% lost",
            self.lag * 1000.0,
            self.jitter * 1000.0,
            self.loss * 100.0
        )
    }
}

/// One direction of a bad network: what goes in comes out later, maybe out of order, or
/// never.
pub struct Wire {
    imp: Impair,
    rng: Rng,
    /// Datagrams on their way, by when they arrive (and a number: equal times keep order).
    queue: BTreeMap<(u64, u64), Vec<u8>>,
    n: u64,
    pub sent: u64,
    pub lost: u64,
}

impl Wire {
    pub fn new(imp: Impair, salt: u64) -> Wire {
        Wire {
            imp,
            rng: Rng::new(imp.seed ^ salt.wrapping_mul(0x9E37_79B9)),
            queue: BTreeMap::new(),
            n: 0,
            sent: 0,
            lost: 0,
        }
    }

    /// A datagram goes in at `now`: true if it is on its way, false if lost.
    pub fn push(&mut self, now: f64, data: Vec<u8>) -> bool {
        self.sent += 1;
        if self.rng.chance(self.imp.loss) {
            self.lost += 1;
            return false;
        }
        let off = if self.imp.jitter > 0.0 {
            self.rng.range(-1.0, 1.0) as f64 * self.imp.jitter
        } else {
            0.0
        };
        let at = now + (self.imp.lag + off).max(0.0);
        self.n += 1;
        self.queue.insert(((at * 1e6) as u64, self.n), data);
        true
    }

    /// The datagrams that have arrived by `now`, in the order they arrive.
    pub fn due(&mut self, now: f64) -> Vec<Vec<u8>> {
        self.due_at(now).into_iter().map(|(_, d)| d).collect()
    }

    /// The same, each with when it arrived (s).
    pub fn due_at(&mut self, now: f64) -> Vec<(f64, Vec<u8>)> {
        let mut out = Vec::new();
        let t = (now * 1e6) as u64;
        while let Some(e) = self.queue.first_entry() {
            if e.key().0 > t {
                break;
            }
            let at = e.key().0 as f64 / 1e6;
            out.push((at, e.remove()));
        }
        out
    }
}

/// Counts, for each kind of message, how many went and how many of them were lost.
#[derive(Clone, Debug, Default)]
pub struct Tally {
    /// kind → (went, lost)
    pub kinds: HashMap<&'static str, (u64, u64)>,
    pub datagrams: (u64, u64),
    /// Reliable pieces in lost datagrams (they go again).
    pub rel_resent: u64,
    /// The pieces of big unreliable messages: number → (pieces, lost any).
    pieces: HashMap<u16, (Vec<Option<Vec<u8>>>, bool)>,
}

impl Tally {
    pub fn count(&mut self, kind: &'static str, n: u64, lost: bool) {
        let e = self.kinds.entry(kind).or_default();
        e.0 += n;
        if lost {
            e.1 += n;
        }
    }

    /// A datagram went (`lost`: or did not): returns the whole unreliable messages in it
    /// and whether each was lost, for the caller to tell their kind (`count`). A big
    /// message comes out with its last piece, lost if any piece was.
    pub fn datagram(&mut self, data: &[u8], lost: bool) -> Vec<(Vec<u8>, bool)> {
        self.datagrams.0 += 1;
        if lost {
            self.datagrams.1 += 1;
        }
        let Some(p) = net::peek(data) else {
            return Vec::new();
        };
        if lost {
            self.rel_resent += p.rel as u64;
        }
        let mut out: Vec<(Vec<u8>, bool)> = p.unrel.into_iter().map(|m| (m, lost)).collect();
        if let Some((id, k, n, bytes)) = p.frag {
            let (k, n) = (k as usize, n as usize);
            if n > 0 && k < n {
                let e = self
                    .pieces
                    .entry(id)
                    .or_insert_with(|| (vec![None; n], false));
                if e.0.len() == n {
                    e.0[k] = Some(bytes);
                    e.1 |= lost;
                    if e.0.iter().all(Option::is_some) {
                        if let Some((parts, lost_any)) = self.pieces.remove(&id) {
                            out.push((parts.into_iter().flatten().flatten().collect(), lost_any));
                        }
                    }
                }
            }
            // (pieces of messages long done with: a sender never comes back to them)
            if self.pieces.len() > 64 {
                let newest = id;
                self.pieces
                    .retain(|k, _| newest.wrapping_sub(*k) < 32 || k.wrapping_sub(newest) < 32);
            }
        }
        out
    }

    /// Lines for a report: each kind, went, lost and the share.
    pub fn lines(&self) -> Vec<String> {
        let mut kinds: Vec<_> = self.kinds.iter().collect();
        kinds.sort_by_key(|(k, _)| *k);
        let mut out = vec![format!(
            "datagrams: {} went, {} lost ({:.1}%); reliable pieces sent again: {}",
            self.datagrams.0,
            self.datagrams.1,
            pct(self.datagrams.1, self.datagrams.0),
            self.rel_resent
        )];
        for (k, (went, lost)) in kinds {
            out.push(format!(
                "{k}: {went} went, {lost} lost ({:.1}%)",
                pct(*lost, *went)
            ));
        }
        out
    }
}

pub fn pct(a: u64, b: u64) -> f64 {
    if b == 0 {
        0.0
    } else {
        a as f64 * 100.0 / b as f64
    }
}

/// Held keys and switches (bits of a state sent again and again, like `InputState::flags`)
/// as the other side sees them through losses: a press that only the lost copies carried
/// never reached it.
#[derive(Clone, Debug, Default)]
pub struct Pulses {
    /// What the other side saw last.
    seen: u8,
    /// Bits set in copies lost since.
    unseen: u8,
    /// bit → (presses, presses the other side never saw)
    pub per_bit: [(u64, u64); 8],
    /// The bits as sent last (to count presses).
    last: u8,
}

impl Pulses {
    /// The next copy of the state went (`lost`: or did not).
    pub fn push(&mut self, bits: u8, lost: bool) {
        let pressed = bits & !self.last;
        for b in 0..8 {
            if pressed & (1 << b) != 0 {
                self.per_bit[b].0 += 1;
            }
        }
        self.last = bits;
        if lost {
            self.unseen |= bits;
            return;
        }
        // set only in lost copies, between two the other side saw without it: missed
        let missed = self.unseen & !self.seen & !bits;
        for b in 0..8 {
            if missed & (1 << b) != 0 {
                self.per_bit[b].1 += 1;
            }
        }
        self.unseen = 0;
        self.seen = bits;
    }
}

/// Both ways of one connection made bad, from one end (the client, or the server for
/// each of its players), with the count of what each way lost.
pub struct Link {
    out: Wire,
    inn: Wire,
    /// What we sent, and what came to us.
    pub sent: Tally,
    pub got: Tally,
    /// The held keys of our inputs (client) or of the inputs that came (server).
    pub input_keys: Pulses,
    pub drive_keys: Pulses,
    client: bool,
    /// Numbered shots (`ShotFx::seq`, two copies each): copies counted so far, and
    /// whether any got through.
    shot_copies: HashMap<u32, (u8, bool)>,
}

impl Link {
    /// `client`: this end sends `C2S` (else `S2C`).
    pub fn new(imp: Impair, client: bool, salt: u64) -> Link {
        Link {
            out: Wire::new(imp, salt.wrapping_mul(2)),
            inn: Wire::new(imp, salt.wrapping_mul(2) + 1),
            sent: Tally::default(),
            got: Tally::default(),
            input_keys: Pulses::default(),
            drive_keys: Pulses::default(),
            client,
            shot_copies: HashMap::new(),
        }
    }

    /// A datagram of ours goes onto the network.
    pub fn send(&mut self, now: f64, data: Vec<u8>) {
        let mut tally = std::mem::take(&mut self.sent);
        let gone = !self.out.push(now, data.clone());
        self.count(&mut tally, &data, gone, self.client);
        self.sent = tally;
    }

    /// Ours that reach the other end by `now`.
    pub fn sent_due(&mut self, now: f64) -> Vec<Vec<u8>> {
        self.out.due(now)
    }

    /// A datagram comes to us off the network (it reaches us later, or never).
    pub fn receive(&mut self, now: f64, data: Vec<u8>) {
        let mut tally = std::mem::take(&mut self.got);
        let gone = !self.inn.push(now, data.clone());
        self.count(&mut tally, &data, gone, !self.client);
        self.got = tally;
    }

    /// What has reached us by `now`.
    pub fn received_due(&mut self, now: f64) -> Vec<Vec<u8>> {
        self.inn.due(now)
    }

    /// The same, each with when it reached us (s).
    pub fn received_due_at(&mut self, now: f64) -> Vec<(f64, Vec<u8>)> {
        self.inn.due_at(now)
    }

    /// `c2s`: the datagram holds client messages.
    fn count(&mut self, tally: &mut Tally, data: &[u8], lost: bool, c2s: bool) {
        for (m, lost) in tally.datagram(data, lost) {
            if c2s {
                match net::decode::<C2S>(&m) {
                    Some(C2S::Input(i)) => {
                        tally.count("inputs", 1, lost);
                        self.input_keys.push(i.flags, lost);
                    }
                    Some(C2S::Drive { keys, .. }) => {
                        tally.count("vehicle steering", 1, lost);
                        self.drive_keys.push(keys, lost);
                    }
                    Some(C2S::Pong(_)) => tally.count("ping answers", 1, lost),
                    _ => tally.count("other", 1, lost),
                }
            } else {
                let msg = net::decode::<S2C>(&m);
                let shots = match &msg {
                    Some(S2C::Snapshot(s)) => Some(&s.shots),
                    Some(S2C::SnapDelta(d)) => Some(&d.shots),
                    _ => None,
                };
                match shots {
                    Some(shots) => {
                        tally.count("snapshots", 1, lost);
                        for sh in shots {
                            if sh.seq == 0 {
                                tally.count("shot effects (in snapshots)", 1, lost);
                                continue;
                            }
                            // (each goes twice: lost when both copies are)
                            let e = self.shot_copies.entry(sh.seq).or_insert((0, false));
                            e.0 += 1;
                            e.1 |= !lost;
                            if e.0 >= 2 {
                                let through = e.1;
                                self.shot_copies.remove(&sh.seq);
                                tally.count("shot effects (in snapshots)", 1, !through);
                            }
                        }
                        if self.shot_copies.len() > 4096 {
                            let newest = shots.iter().map(|x| x.seq).max().unwrap_or(0);
                            self.shot_copies
                                .retain(|k, _| newest.wrapping_sub(*k) < 2048);
                        }
                    }
                    None => match msg {
                        Some(S2C::Melee { .. }) => tally.count("melee swings", 1, lost),
                        Some(S2C::Scoreboard(_)) => tally.count("scoreboards", 1, lost),
                        Some(S2C::Ping { .. }) => tally.count("pings", 1, lost),
                        _ => tally.count("other", 1, lost),
                    },
                }
            }
        }
    }

    /// The report: both ways, and the held keys the other side missed.
    pub fn report(&self, bit_names: &[(u8, &str)]) -> Vec<String> {
        let (up, down) = if self.client {
            (&self.sent, &self.got)
        } else {
            (&self.got, &self.sent)
        };
        let mut out = vec!["client → server:".to_string()];
        out.extend(up.lines().into_iter().map(|l| format!("  {l}")));
        for (bit, name) in bit_names {
            let (pressed, missed) = self.input_keys.per_bit[*bit as usize];
            if pressed > 0 {
                out.push(format!(
                    "  held \"{name}\": {pressed} presses, {missed} never reached the server ({:.1}%)",
                    pct(missed, pressed)
                ));
            }
        }
        let (dp, dm) = self
            .drive_keys
            .per_bit
            .iter()
            .fold((0, 0), |a, b| (a.0 + b.0, a.1 + b.1));
        if dp > 0 {
            out.push(format!(
                "  vehicle keys: {dp} presses, {dm} never reached the server ({:.1}%)",
                pct(dm, dp)
            ));
        }
        out.push("server → client:".to_string());
        out.extend(down.lines().into_iter().map(|l| format!("  {l}")));
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::net::Channel;

    #[test]
    fn a_wire_delays_reorders_and_loses() {
        let imp = Impair {
            lag: 0.1,
            jitter: 0.05,
            loss: 0.2,
            seed: 3,
        };
        let mut w = Wire::new(imp, 1);
        let mut through = 0;
        for i in 0..1000u32 {
            if w.push(i as f64 * 0.01, i.to_le_bytes().to_vec()) {
                through += 1;
            }
        }
        assert!((150..250).contains(&w.lost), "lost {}", w.lost);
        // nothing before the least lag, everything after the most
        assert!(w.due(0.049).is_empty());
        let got: Vec<u32> = w
            .due(100.0)
            .into_iter()
            .map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
            .collect();
        assert_eq!(got.len(), through);
        assert!(got.windows(2).any(|p| p[0] > p[1]), "jitter reorders");
    }

    #[test]
    fn the_tally_tells_what_was_lost_and_a_big_message_goes_with_a_piece() {
        let mut ch = Channel::new();
        let mut t = Tally::default();
        ch.send_unreliable(&7u8);
        ch.send_unreliable(&vec![9u8; 4000]);
        ch.send_reliable(&1u8);
        let first = ch.build_packet(0.0);
        let rest = ch.spill.clone();
        let small = t.datagram(&first, false);
        assert_eq!(small.len(), 1);
        assert!(!small[0].1);
        // the big one: one piece lost
        let mut big = Vec::new();
        for (i, d) in rest.iter().enumerate() {
            big.extend(t.datagram(d, i == 1));
        }
        assert_eq!(big.len(), 1);
        assert!(big[0].1, "lost with its piece");
        assert_eq!(net::decode::<Vec<u8>>(&big[0].0), Some(vec![9u8; 4000]));
        assert_eq!(t.datagrams, (1 + rest.len() as u64, 1));
    }

    /// Through a bad link both ways: every reliable message arrives, in order, and the
    /// count of inputs adds up.
    #[test]
    fn reliable_messages_cross_a_bad_link_and_inputs_are_counted() {
        let imp = Impair {
            lag: 0.04,
            jitter: 0.02,
            loss: 0.1,
            seed: 9,
        };
        let mut link = Link::new(imp, true, 1);
        let (mut client, mut server) = (Channel::new(), Channel::new());
        for i in 0..40u8 {
            client.send_reliable(&C2S::Switch(i));
        }
        let mut got = Vec::new();
        let mut t = 0.0;
        for seq in 0..600u32 {
            t += 1.0 / 30.0;
            client.send_unreliable(&C2S::Input(crate::protocol::InputState {
                seq,
                life: 0,
                pos: [0.0; 3],
                vel: [0.0; 3],
                yaw: 0.0,
                pitch: 0.0,
                stance: 0,
                flags: 0,
                slot: 0,
                interp_ms: 100,
                snap_ack: 0,
                fixed: 0,
                at: f64::NAN,
            }));
            let d = client.build_packet(t);
            link.send(t, d);
            for d in link.sent_due(t) {
                for m in server.receive::<C2S>(&d).unwrap_or_default() {
                    if let C2S::Switch(i) = m {
                        got.push(i);
                    }
                }
            }
            let back = server.build_packet(t);
            link.receive(t, back);
            for d in link.received_due(t) {
                let _ = client.receive::<S2C>(&d);
            }
        }
        assert_eq!(got, (0..40).collect::<Vec<_>>());
        let (went, lost) = link.sent.kinds["inputs"];
        assert_eq!(went, 600);
        assert!((30..100).contains(&lost), "lost {lost}");
        assert!(client.rel_stats.acked >= 40 && client.rel_stats.mean() >= 0.08);
    }

    #[test]
    fn a_press_only_lost_copies_carried_is_missed() {
        let mut p = Pulses::default();
        // pressed for one copy, lost
        p.push(0, false);
        p.push(1, true);
        p.push(0, false);
        // pressed for two copies, one lost: seen
        p.push(1, true);
        p.push(1, false);
        p.push(0, false);
        // held through a loss: one press, seen
        p.push(2, false);
        p.push(2, true);
        p.push(2, false);
        assert_eq!(p.per_bit[0], (2, 1));
        assert_eq!(p.per_bit[1], (1, 0));
    }
}
