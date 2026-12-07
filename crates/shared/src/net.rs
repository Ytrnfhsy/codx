//! Minimal reliable-ordered + unreliable messaging over UDP datagrams.
//!
//! Every datagram carries:
//! * `ack` — the next reliable id the sender expects (everything below was received);
//! * a batch of reliable messages that are resent until acknowledged (a big one in pieces
//!   of its own, each with its own id, put back together in order);
//! * a batch of unreliable messages (snapshots, inputs).
//!
//! A datagram may come squeezed with LZ4 (`Channel::compress`): then it starts with
//! `SQUEEZED`, a byte no plain one can start with, and the plain datagram's length.
// Datagrams come from anyone: nothing here may panic on what they hold.
#![warn(clippy::unwrap_used)]

use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, VecDeque};

/// Keep datagrams comfortably below a typical MTU.
pub const RELIABLE_BUDGET: usize = 900;
/// A reliable message bigger than this goes as several reliable pieces: a datagram over
/// the MTU is cut up by IP, and many home routers, mobile networks and firewalls drop such
/// fragments, so one big message (the server's tuning on joining) would be resent for
/// ever and hold up every reliable message after it.
pub const RELIABLE_PIECE: usize = 800;
/// The first byte of a reliable piece: more pieces of this message follow, or it ends.
const PIECE_MORE: u8 = 1;
const PIECE_LAST: u8 = 0;
const RESEND_AFTER: f64 = 0.12;
/// Unreliable payload per datagram: more than this spills into further datagrams, and a
/// single message bigger than it is cut into fragments (so that the network never has
/// to: a datagram over the MTU is dropped whole by many routers when one piece is lost).
pub const UNRELIABLE_BUDGET: usize = 1100;
/// Messages decoded from the wire may not claim to be bigger than this.
const DECODE_LIMIT: u64 = 1 << 20;
/// The first byte of a datagram squeezed with LZ4: a plain one starts with its number,
/// a variable-length integer, and none starts with 255 (that would be no integer at all).
const SQUEEZED: u8 = 0xff;
/// A squeezed datagram may not claim to open up to more than this.
const SQUEEZED_LIMIT: usize = 16 * 1024;

/// A datagram as it goes: squeezed when that makes it smaller.
fn squeeze(plain: Vec<u8>) -> Vec<u8> {
    if plain.len() < 64 || plain.len() > SQUEEZED_LIMIT {
        return plain;
    }
    let packed = lz4_flex::block::compress(&plain);
    if packed.len() + 3 >= plain.len() {
        return plain;
    }
    let mut out = Vec::with_capacity(packed.len() + 3);
    out.push(SQUEEZED);
    out.extend((plain.len() as u16).to_le_bytes());
    out.extend(packed);
    out
}

/// A datagram as it came, opened up if squeezed (None: broken).
fn unsqueeze(data: &[u8]) -> Option<std::borrow::Cow<'_, [u8]>> {
    match data {
        [SQUEEZED, rest @ ..] => {
            let [a, b, packed @ ..] = rest else {
                return None;
            };
            let len = u16::from_le_bytes([*a, *b]) as usize;
            if len > SQUEEZED_LIMIT {
                return None;
            }
            let plain = lz4_flex::block::decompress(packed, len).ok()?;
            (plain.len() == len).then_some(std::borrow::Cow::Owned(plain))
        }
        _ => Some(std::borrow::Cow::Borrowed(data)),
    }
}

fn codec() -> impl bincode::Options {
    use bincode::Options;
    // variable-length integers: lengths, enum tags and small numbers take a byte
    bincode::options().with_limit(DECODE_LIMIT)
}

/// A message as it goes on the wire.
pub fn encode<T: Serialize>(msg: &T) -> Vec<u8> {
    use bincode::Options;
    codec().serialize(msg).expect("serialize")
}

pub fn decode<T: DeserializeOwned>(data: &[u8]) -> Option<T> {
    use bincode::Options;
    codec().deserialize(data).ok()
}
/// Reliable messages further ahead than this of the next expected one are dropped.
const MAX_AHEAD: u32 = 1024;

#[derive(Serialize, Deserialize, Default)]
struct Packet {
    /// The datagram's number (the other side counts what went missing: `Loss`).
    seq: u32,
    ack: u32,
    rel: Vec<(u32, Vec<u8>)>,
    unrel: Vec<Vec<u8>>,
    /// A piece of a big unreliable message: (message number, piece, pieces, bytes).
    frag: Option<(u16, u8, u8, Vec<u8>)>,
}

struct Pending {
    id: u32,
    data: Vec<u8>,
    last_sent: f64,
    /// When it first went out (how long it took to get through: `RelStats`).
    first_sent: f64,
}

/// How long reliable messages took from their first sending to the other side's
/// acknowledgement (a round trip, plus every resend a loss cost).
#[derive(Clone, Copy, Debug, Default)]
pub struct RelStats {
    pub acked: u64,
    pub total: f64,
    pub max: f64,
}

impl RelStats {
    pub fn mean(&self) -> f64 {
        if self.acked == 0 {
            0.0
        } else {
            self.total / self.acked as f64
        }
    }
}

/// What a datagram carries, read without taking it in (`netsim` counts what a lost one
/// held): the unreliable messages, a piece of a big one, how many reliable pieces.
pub struct Peeked {
    pub unrel: Vec<Vec<u8>>,
    /// (message number, piece, pieces, bytes)
    pub frag: Option<(u16, u8, u8, Vec<u8>)>,
    pub rel: usize,
}

/// Reads a datagram's contents (None: not one of ours).
pub fn peek(data: &[u8]) -> Option<Peeked> {
    let p: Packet = decode(&unsqueeze(data)?)?;
    Some(Peeked {
        unrel: p.unrel,
        frag: p.frag,
        rel: p.rel.len(),
    })
}

#[derive(Default)]
pub struct Channel {
    next_id: u32,
    out: VecDeque<Pending>,
    unrel_out: Vec<Vec<u8>>,
    expected: u32,
    held: BTreeMap<u32, Vec<u8>>,
    /// The pieces of a big reliable message received so far.
    rel_in: Vec<u8>,
    pub bytes_sent: u64,
    pub bytes_recv: u64,
    /// Datagrams after the first one of the last `build_packet` (send them too).
    pub spill: Vec<Vec<u8>>,
    next_frag: u16,
    /// The big message being put together: its number and the pieces so far.
    frag_in: Option<(u16, Vec<Option<Vec<u8>>>)>,
    frag_done: Option<u16>,
    /// The time of the last `build_packet` (what acknowledgements are measured against).
    last_now: f64,
    pub rel_stats: RelStats,
    /// Numbers for the datagrams we send.
    next_seq: u32,
    /// The datagrams that got here, and those that went missing on the way.
    pub loss: Loss,
    /// Squeeze the datagrams we send with LZ4 (only for a peer known to open them: the
    /// server, once the client's `Hello` with this protocol is taken). Squeezed ones are
    /// opened whatever this says.
    pub compress: bool,
}

/// What share of the other side's datagrams went missing on the way here, over a while:
/// counted from their numbers (one that comes late counts as got).
#[derive(Clone, Copy, Debug, Default)]
pub struct Loss {
    /// The highest number heard, and how many got here, all along.
    hi: Option<u32>,
    got: u64,
    /// The same when the last share was taken.
    from: Option<(u32, u64)>,
    /// Datagrams found missing (a later one came first) since `take_missed`.
    missed: u32,
}

impl Loss {
    fn heard(&mut self, seq: u32) {
        self.got += 1;
        match self.hi {
            Some(h) if !seq_lt(h, seq) => {}
            Some(h) => {
                self.missed += (seq.wrapping_sub(h) - 1).min(1000);
                self.hi = Some(seq);
            }
            None => self.hi = Some(seq),
        }
    }

    /// How many datagrams were found missing since the last call (a later one came).
    pub fn take_missed(&mut self) -> u32 {
        std::mem::take(&mut self.missed)
    }

    /// The share missing since the last call (0..1), once at least `min` datagrams were
    /// due (else None, and the count goes on).
    pub fn take(&mut self, min: u32) -> Option<f32> {
        let hi = self.hi?;
        let Some((h0, g0)) = self.from else {
            self.from = Some((hi, self.got));
            return None;
        };
        let due = hi.wrapping_sub(h0);
        if due < min.max(1) {
            return None;
        }
        let got = (self.got - g0) as f32;
        self.from = Some((hi, self.got));
        Some((1.0 - got / due as f32).clamp(0.0, 1.0))
    }
}

impl Channel {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn send_reliable<T: Serialize>(&mut self, msg: &T) {
        let data = encode(msg);
        let n = data.len().div_ceil(RELIABLE_PIECE).max(1);
        for k in 0..n {
            let part = &data
                [(k * RELIABLE_PIECE).min(data.len())..((k + 1) * RELIABLE_PIECE).min(data.len())];
            let mut piece = Vec::with_capacity(part.len() + 1);
            piece.push(if k + 1 < n { PIECE_MORE } else { PIECE_LAST });
            piece.extend_from_slice(part);
            self.out.push_back(Pending {
                id: self.next_id,
                data: piece,
                last_sent: f64::NEG_INFINITY,
                first_sent: f64::NAN,
            });
            self.next_id = self.next_id.wrapping_add(1);
        }
    }

    pub fn send_unreliable<T: Serialize>(&mut self, msg: &T) {
        self.unrel_out.push(encode(msg));
    }

    /// Reliable messages received out of order, waiting for the ones before them.
    pub fn held_len(&self) -> usize {
        self.held.len()
    }

    /// Number of reliable messages waiting for an ack (backlog indicator).
    pub fn backlog(&self) -> usize {
        self.out.len()
    }

    /// Builds the next datagram. Always returns a packet (acks must flow even when idle).
    pub fn build_packet(&mut self, now: f64) -> Vec<u8> {
        let mut p = Packet {
            seq: self.next_seq,
            ack: self.expected,
            ..Default::default()
        };
        self.next_seq = self.next_seq.wrapping_add(1);
        self.last_now = now;
        let mut budget = RELIABLE_BUDGET;
        for m in self.out.iter_mut() {
            if now - m.last_sent < RESEND_AFTER {
                continue;
            }
            if m.data.len() + 8 > budget && !p.rel.is_empty() {
                break;
            }
            budget = budget.saturating_sub(m.data.len() + 8);
            m.last_sent = now;
            if m.first_sent.is_nan() {
                m.first_sent = now;
            }
            p.rel.push((m.id, m.data.clone()));
        }
        // unreliable messages: what fits goes along, the rest in datagrams of its own
        // (`spill`), big ones in pieces
        let mut more: Vec<Packet> = Vec::new();
        let mut room = UNRELIABLE_BUDGET.saturating_sub(RELIABLE_BUDGET - budget);
        let ack = self.expected;
        for m in std::mem::take(&mut self.unrel_out) {
            if m.len() > UNRELIABLE_BUDGET {
                let pieces = m.chunks(UNRELIABLE_BUDGET).collect::<Vec<_>>();
                if pieces.len() > 255 {
                    continue;
                }
                let id = self.next_frag;
                self.next_frag = self.next_frag.wrapping_add(1);
                for (k, piece) in pieces.iter().enumerate() {
                    more.push(Packet {
                        ack,
                        frag: Some((id, k as u8, pieces.len() as u8, piece.to_vec())),
                        ..Default::default()
                    });
                }
            } else if m.len() + 2 <= room || p.unrel.is_empty() && p.rel.is_empty() {
                room = room.saturating_sub(m.len() + 2);
                p.unrel.push(m);
            } else {
                match more.last_mut().filter(|q| {
                    q.frag.is_none()
                        && q.unrel.iter().map(|u| u.len() + 2).sum::<usize>() + m.len()
                            < UNRELIABLE_BUDGET
                }) {
                    Some(q) => q.unrel.push(m),
                    None => more.push(Packet {
                        ack,
                        unrel: vec![m],
                        ..Default::default()
                    }),
                }
            }
        }
        let compress = self.compress;
        let squeeze = |b: Vec<u8>| if compress { squeeze(b) } else { b };
        self.spill.clear();
        for q in &mut more {
            q.seq = self.next_seq;
            self.next_seq = self.next_seq.wrapping_add(1);
            let b = squeeze(encode(q));
            self.bytes_sent += b.len() as u64;
            self.spill.push(b);
        }
        let bytes = squeeze(encode(&p));
        self.bytes_sent += bytes.len() as u64;
        bytes
    }

    /// Processes a datagram; returns decoded messages (reliable ones in order, then unreliable).
    pub fn receive<T: DeserializeOwned>(&mut self, data: &[u8]) -> Option<Vec<T>> {
        let p: Packet = decode(&unsqueeze(data)?)?;
        self.bytes_recv += data.len() as u64;
        self.loss.heard(p.seq);
        // drop acknowledged messages
        while let Some(front) = self.out.front() {
            if seq_lt(front.id, p.ack) {
                if !front.first_sent.is_nan() {
                    let took = (self.last_now - front.first_sent).max(0.0);
                    let st = &mut self.rel_stats;
                    st.acked += 1;
                    st.total += took;
                    st.max = st.max.max(took);
                }
                self.out.pop_front();
            } else {
                break;
            }
        }
        for (id, d) in p.rel {
            // ids far ahead are bogus: a broken or hostile peer could make us hold on to
            // ever more messages waiting for the gap before them
            let ahead = id.wrapping_sub(self.expected);
            if !seq_lt(id, self.expected) && ahead < MAX_AHEAD {
                self.held.entry(id).or_insert(d);
            }
        }
        let mut msgs = Vec::new();
        while let Some(d) = self.held.remove(&self.expected) {
            self.expected = self.expected.wrapping_add(1);
            let Some((&head, body)) = d.split_first() else {
                continue;
            };
            if self.rel_in.len() + body.len() > DECODE_LIMIT as usize {
                // (bigger than any message may be: a broken peer)
                self.rel_in.clear();
                continue;
            }
            self.rel_in.extend_from_slice(body);
            if head == PIECE_MORE {
                continue;
            }
            let whole = std::mem::take(&mut self.rel_in);
            if let Some(m) = decode::<T>(&whole) {
                msgs.push(m);
            }
        }
        for d in p.unrel {
            if let Some(m) = decode::<T>(&d) {
                msgs.push(m);
            }
        }
        // a piece of a big message: whole once every piece of the newest one is in
        if let Some((id, k, n, bytes)) = p.frag {
            let (k, n) = (k as usize, n as usize);
            if n > 0 && k < n && bytes.len() <= UNRELIABLE_BUDGET {
                let after = |a: u16, b: u16| (a.wrapping_sub(b) as i16) > 0;
                let newer = self.frag_in.as_ref().is_none_or(|(cur, _)| after(id, *cur))
                    && self.frag_done.is_none_or(|done| after(id, done))
                    && self.frag_in.as_ref().is_none_or(|(cur, _)| *cur != id);
                if newer {
                    self.frag_in = Some((id, vec![None; n]));
                }
                if let Some((cur, parts)) = self.frag_in.as_mut() {
                    if *cur == id && parts.len() == n {
                        parts[k] = Some(bytes);
                        if parts.iter().all(|p| p.is_some()) {
                            let whole: Vec<u8> = parts
                                .iter_mut()
                                .filter_map(Option::take)
                                .flatten()
                                .collect();
                            self.frag_in = None;
                            // (keep the number: late pieces of it are not a new message)
                            self.frag_done = Some(id);
                            if let Some(m) = decode::<T>(&whole) {
                                msgs.push(m);
                            }
                        }
                    }
                }
            }
        }
        Some(msgs)
    }
}

fn seq_lt(a: u32, b: u32) -> bool {
    (a.wrapping_sub(b) as i32) < 0
}

#[cfg(test)]
mod tests {
    use super::*;

    /// One datagram in ten lost (big messages' pieces too) reads as 10%, one coming late
    /// as got; under `min` due nothing is told yet.
    #[test]
    fn the_share_of_lost_datagrams_is_counted() {
        let (mut a, mut b) = (Channel::new(), Channel::new());
        let mut t = 0.0;
        let mut late = None;
        for k in 0..1001 {
            t += 0.02;
            if k % 50 == 7 {
                a.send_unreliable(&vec![7u8; 3000]);
            }
            let first = a.build_packet(t);
            for (n, d) in std::iter::once(first).chain(a.spill.clone()).enumerate() {
                if k % 10 == 3 && n == 0 {
                    continue;
                }
                if k == 500 && n == 0 {
                    late = Some(d);
                    continue;
                }
                b.receive::<Vec<u8>>(&d).unwrap();
            }
            if k == 505 {
                b.receive::<Vec<u8>>(&late.take().unwrap()).unwrap();
            }
            if k == 0 {
                assert_eq!(b.loss.take(50), None, "the start");
            }
        }
        let share = b.loss.take(50).unwrap();
        assert!((share - 0.1).abs() < 0.01, "{share}");
        assert_eq!(b.loss.take(50), None, "nothing new due");
    }

    #[test]
    fn reliable_survives_loss_and_reorder() {
        let mut a = Channel::new();
        let mut b = Channel::new();
        for i in 0..50u32 {
            a.send_reliable(&i);
        }
        let mut got: Vec<u32> = Vec::new();
        let mut t = 0.0;
        for round in 0..200 {
            t += 0.05;
            let pkt = a.build_packet(t);
            // drop every third packet
            if round % 5 != 0 {
                got.extend(b.receive::<u32>(&pkt).unwrap());
            }
            let back = b.build_packet(t);
            if round % 4 != 1 {
                a.receive::<u32>(&back).unwrap();
            }
        }
        assert_eq!(got, (0..50).collect::<Vec<_>>());
        assert_eq!(a.backlog(), 0);
    }

    /// Big unreliable messages go in pieces under the MTU and come out whole; a lost
    /// piece loses that message only.
    #[test]
    fn big_messages_are_cut_up_and_put_together() {
        let mut a = Channel::new();
        let mut b = Channel::new();
        let big: Vec<u8> = (0..5000u32).map(|i| (i * 7) as u8).collect();
        a.send_unreliable(&big);
        a.send_unreliable(&vec![1u8, 2, 3]);
        let first = a.build_packet(0.0);
        let rest = a.spill.clone();
        assert!(rest.len() >= 5);
        assert!(first.len() < 1300 && rest.iter().all(|p| p.len() < 1300));
        let mut got: Vec<Vec<u8>> = b.receive(&first).unwrap();
        // (out of order)
        for p in rest.iter().rev() {
            got.extend(b.receive::<Vec<u8>>(p).unwrap());
        }
        assert_eq!(got, vec![vec![1u8, 2, 3], big.clone()]);
        // one piece lost: nothing comes out, and the next message still does
        a.send_unreliable(&big);
        let _ = a.build_packet(0.1);
        let rest = a.spill.clone();
        for p in rest.iter().skip(1) {
            assert!(b.receive::<Vec<u8>>(p).unwrap().is_empty());
        }
        a.send_unreliable(&big);
        let _ = a.build_packet(0.2);
        let mut got = Vec::new();
        for p in a.spill.clone() {
            got.extend(b.receive::<Vec<u8>>(&p).unwrap());
        }
        assert_eq!(got, vec![big]);
    }

    /// A big reliable message goes in datagrams under the MTU, survives losses and comes
    /// out whole, in order with the small ones around it.
    #[test]
    fn big_reliable_messages_go_in_pieces() {
        let mut a = Channel::new();
        let mut b = Channel::new();
        let big: Vec<u8> = (0..7000u32).map(|i| (i * 13) as u8).collect();
        a.send_reliable(&vec![1u8]);
        a.send_reliable(&big);
        a.send_reliable(&vec![2u8]);
        let mut got: Vec<Vec<u8>> = Vec::new();
        let mut t = 0.0;
        for round in 0..400 {
            t += 0.05;
            let pkt = a.build_packet(t);
            assert!(pkt.len() < 1200, "a datagram of {} bytes", pkt.len());
            if round % 5 != 0 && round % 7 != 3 {
                got.extend(b.receive::<Vec<u8>>(&pkt).unwrap());
            }
            let back = b.build_packet(t);
            if round % 4 != 1 {
                a.receive::<Vec<u8>>(&back).unwrap();
            }
        }
        assert_eq!(got, vec![vec![1u8], big, vec![2u8]]);
        assert_eq!(a.backlog(), 0);
    }

    #[test]
    fn unreliable_passes_through() {
        let mut a = Channel::new();
        let mut b = Channel::new();
        a.send_unreliable(&7u8);
        a.send_reliable(&1u8);
        let msgs: Vec<u8> = b.receive(&a.build_packet(0.0)).unwrap();
        assert_eq!(msgs, vec![1, 7]);
    }

    /// Squeezed datagrams carry the same messages in fewer bytes, a big unreliable one
    /// and a big reliable one included; small ones and ones that do not shrink go plain;
    /// a squeezed datagram that lies about its length or holds rubbish is dropped.
    #[test]
    fn squeezed_datagrams_carry_the_same() {
        let (mut a, mut b) = (Channel::new(), Channel::new());
        a.compress = true;
        let words: Vec<u32> = (0..3000).map(|k| k % 40).collect();
        a.send_reliable(&words);
        a.send_unreliable(&vec![5u32; 1500]);
        let (mut got, mut bytes, mut plain) = (Vec::new(), 0, 0);
        for round in 0..100 {
            let first = a.build_packet(round as f64);
            for d in std::iter::once(first).chain(a.spill.clone()) {
                bytes += d.len();
                plain += unsqueeze(&d).unwrap().len();
                got.extend(b.receive::<Vec<u32>>(&d).unwrap_or_default());
                if round == 0 {
                    // (the small ones too: each is either)
                    let _ = peek(&d).unwrap();
                }
            }
            a.receive::<Vec<u32>>(&b.build_packet(round as f64))
                .unwrap();
        }
        assert_eq!(got.len(), 2);
        assert!(got.contains(&words) && got.contains(&vec![5u32; 1500]));
        assert!(bytes * 2 < plain, "{bytes} B squeezed, {plain} B plain");
        // a lone ack goes plain (too small to be worth it)
        assert_ne!(a.build_packet(200.0)[0], SQUEEZED);
        // lies and rubbish
        let good = squeeze(encode(&vec![3u8; 500]));
        assert_eq!(good[0], SQUEEZED);
        let mut long = good.clone();
        long[1..3].copy_from_slice(&u16::MAX.to_le_bytes());
        let mut short = good.clone();
        short[1..3].copy_from_slice(&10u16.to_le_bytes());
        for d in [
            long,
            short,
            vec![SQUEEZED],
            vec![SQUEEZED, 1, 0, 0xf0, 0xff, 0xff],
        ] {
            assert!(unsqueeze(&d).is_none(), "{d:?}");
            assert!(b.receive::<Vec<u8>>(&d).is_none());
        }
    }
}
