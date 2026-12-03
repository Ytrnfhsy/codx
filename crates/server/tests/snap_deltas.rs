//! Snapshot deltas (`toon_shared::delta`): what the client puts together is exactly the
//! snapshot the server made, whatever the network does to the packets and to the acks
//! coming back (lost, late, out of order, twice); acks that make no sense (from the
//! future, long gone, rubbish, jumping about) get everything told, and nothing kept grows;
//! and how much smaller the deltas are.

use std::collections::{BTreeMap, VecDeque};
use toon_server::config::ServerConfig;
use toon_server::game::Game;
use toon_shared::consts::{PROTOCOL_VERSION, TICK_DT};
use toon_shared::delta::{Receiver, Sender, SnapDelta, KEEP};
use toon_shared::map::MapId;
use toon_shared::net::{decode, encode};
use toon_shared::protocol::{Snapshot, C2S, S2C};
use toon_shared::rng::Rng;
use toon_shared::Mode;

/// A battle royale of 64 (one connected, the rest bots) or a team deathmatch of 6 on 6,
/// everybody's snapshot worked out as if they all played.
fn game(mode: Mode, seed: u64) -> Game {
    let dir = std::env::temp_dir().join(format!("tw-deltas-{}", std::process::id()));
    let mut cfg = ServerConfig {
        ready_check: false,
        data_dir: dir.to_string_lossy().into(),
        ..Default::default()
    };
    let map = if mode == Mode::Br {
        cfg.br.bots = 63;
        cfg.br.max_players = 64;
        MapId::Island
    } else {
        cfg.bots = 11;
        cfg.max_players = 12;
        MapId::Depot
    };
    let mut g = Game::new(cfg);
    g.rng = Rng::new(seed);
    g.everyone_watches = true;
    g.change_map(map, mode);
    let me = g
        .connect(
            "127.0.0.1:7300".parse().unwrap(),
            "Дельта",
            "",
            PROTOCOL_VERSION,
        )
        .unwrap();
    g.handle(me, C2S::JoinTeam(None));
    g
}

/// A way across a bad network: each packet lost (`loss`), late by up to `late` ticks
/// (so out of order), now and then twice.
struct Link {
    rng: Rng,
    loss: f32,
    late: usize,
    queue: VecDeque<(usize, Vec<u8>)>,
}

impl Link {
    fn send(&mut self, now: usize, data: Vec<u8>) {
        let copies = if self.rng.chance(0.05) { 2 } else { 1 };
        for _ in 0..copies {
            if !self.rng.chance(self.loss) {
                let at = now + self.rng.below(self.late + 1);
                self.queue.push_back((at, data.clone()));
            }
        }
    }
    fn due(&mut self, now: usize) -> Vec<Vec<u8>> {
        let (due, wait) = std::mem::take(&mut self.queue)
            .into_iter()
            .partition(|(at, _)| *at <= now);
        self.queue = wait;
        due.into_iter().map(|(_, d)| d).collect()
    }
}

/// One client: the server's side of it, the way there and back, its own side.
struct Client {
    id: u8,
    sender: Sender,
    ack: (u32, u32),
    down: Link,
    up: Link,
    receiver: Receiver,
    seq: u32,
    made: BTreeMap<u32, Snapshot>,
    built: usize,
    unbuilt: usize,
    told_against: usize,
    bytes: (usize, usize),
}

fn link(rng: &mut Rng, loss: f32, late: usize) -> Link {
    Link {
        rng: Rng::new(rng.below(1 << 30) as u64),
        loss,
        late,
        queue: VecDeque::new(),
    }
}

/// Plays `secs` with `n` of the players followed across links with `loss` and up to
/// `late` ticks of lateness; checks every snapshot put together against the one made.
fn play(mode: Mode, seed: u64, secs: f32, n: usize, loss: f32, late: usize) -> Vec<Client> {
    let mut g = game(mode, seed);
    let mut rng = Rng::new(seed ^ 0x5eed);
    let mut clients: Vec<Client> = Vec::new();
    for t in 0..(secs / TICK_DT) as usize {
        g.tick(TICK_DT);
        g.outbox.clear();
        if clients.is_empty() {
            let ids: Vec<u8> = g.players.iter().flatten().map(|p| p.id).collect();
            if ids.len() >= 2 * n {
                for id in ids.into_iter().step_by(2).take(n) {
                    clients.push(Client {
                        id,
                        sender: Sender::default(),
                        ack: (0, 0),
                        down: link(&mut rng, loss, late),
                        up: link(&mut rng, loss, late),
                        receiver: Receiver::default(),
                        seq: 0,
                        made: BTreeMap::new(),
                        built: 0,
                        unbuilt: 0,
                        told_against: 0,
                        bytes: (0, 0),
                    });
                }
            }
        }
        for c in clients.iter_mut() {
            // the server: this tick's snapshot, told against what the client last said
            let snap = g.snapshot_for(c.id);
            let full = encode(&S2C::Snapshot(Box::new(snap.clone()))).len();
            c.made.insert(snap.tick, snap.clone());
            while c.made.len() > 4 * KEEP {
                c.made.pop_first();
            }
            let d = c.sender.delta(c.ack.1, snap);
            assert!(c.sender.kept() <= KEEP);
            let data = encode(&S2C::SnapDelta(Box::new(d)));
            c.bytes.0 += full;
            c.bytes.1 += data.len();
            c.down.send(t, data);
            // the client: whatever came, put together
            for data in c.down.due(t) {
                let Some(S2C::SnapDelta(d)) = decode::<S2C>(&data) else {
                    panic!("not a delta");
                };
                let d: SnapDelta = *d;
                c.told_against += (d.base != 0) as usize;
                match c.receiver.receive(&d) {
                    Some(s) => {
                        c.built += 1;
                        let want = c.made.get(&s.tick).expect("made not long ago");
                        assert!(
                            &s == want,
                            "client {}: tick {} put together differs from the one made",
                            c.id,
                            s.tick
                        );
                    }
                    None => c.unbuilt += 1,
                }
                assert!(c.receiver.kept() <= KEEP);
            }
            // and says what it has, numbered like inputs (the server takes the newest)
            c.seq += 1;
            let mut ack = c.seq.to_le_bytes().to_vec();
            ack.extend(c.receiver.ack().to_le_bytes());
            c.up.send(t, ack);
            for a in c.up.due(t) {
                let seq = u32::from_le_bytes(a[0..4].try_into().unwrap());
                let tick = u32::from_le_bytes(a[4..8].try_into().unwrap());
                if seq > c.ack.0 {
                    c.ack = (seq, tick);
                }
            }
        }
    }
    clients
}

/// A bad network both ways (20% lost, up to 5 ticks late, now and then twice), in a
/// battle royale of 64 and a team deathmatch: every snapshot put together is exactly
/// the one made, and most are told against an earlier one.
#[test]
fn deltas_survive_a_bad_network() {
    for (mode, secs) in [(Mode::Br, 20.0), (Mode::Tdm, 20.0)] {
        for seed in [1u64, 2, 3] {
            let clients = play(mode, seed, secs, 4, 0.2, 5);
            check(&clients, mode, seed, 300);
        }
    }
}

/// A dreadful one (a third lost, up to 100 ticks late — longer than the snapshots kept): some
/// deltas come told against one long gone and are dropped; all that are put together are
/// exactly the ones made all the same.
#[test]
fn deltas_survive_a_dreadful_network() {
    for mode in [Mode::Br, Mode::Tdm] {
        let clients = play(mode, 4, 20.0, 4, 0.3, 100);
        check(&clients, mode, 4, 100);
        assert!(
            clients.iter().any(|c| c.unbuilt > 0),
            "{mode:?}: no delta ever came told against one long gone"
        );
    }
}

/// Each of four followed had more than `least` snapshots put together (each checked
/// against the one made as it came), most told against an earlier one.
fn check(clients: &[Client], mode: Mode, seed: u64, least: usize) {
    {
        {
            assert_eq!(clients.len(), 4);
            for c in clients {
                println!(
                    "{mode:?} seed {seed}, player {}: {} put together, {} dropped (base gone), \
                     {} told against an earlier one",
                    c.id, c.built, c.unbuilt, c.told_against
                );
                assert!(c.built > least, "only {} put together", c.built);
                assert!(
                    c.told_against * 2 > c.built,
                    "only {} of {} told against an earlier one",
                    c.told_against,
                    c.built
                );
            }
        }
    }
}

/// Acks that make no sense — from the future, long gone, rubbish, jumping back and
/// forth — are answered with everything (or with a delta against a snapshot really
/// kept), the client puts each together, and nothing kept grows.
#[test]
fn nonsense_acks_get_everything_told() {
    let mut g = game(Mode::Tdm, 7);
    for _ in 0..(10.0 / TICK_DT) as usize {
        g.tick(TICK_DT);
        g.outbox.clear();
    }
    let id = g.players.iter().flatten().next().unwrap().id;
    let mut sender = Sender::default();
    let mut receiver = Receiver::default();
    let mut rng = Rng::new(11);
    let mut sent: Vec<u32> = Vec::new();
    for k in 0..3000u32 {
        g.tick(TICK_DT);
        g.outbox.clear();
        let snap = g.snapshot_for(id);
        let tick = snap.tick;
        let good = receiver.ack();
        let ack = match k % 6 {
            0 => tick + 1 + rng.below(1 << 20) as u32, // from the future
            1 => tick.saturating_sub(KEEP as u32 + 1 + rng.below(5000) as u32), // long gone
            2 => rng.below(u32::MAX as usize) as u32,  // rubbish
            3 => u32::MAX,
            // jumping about: a snapshot sent a moment ago, or the good one
            4 => sent[sent.len().saturating_sub(1 + rng.below(40))..]
                .first()
                .copied()
                .unwrap_or(0),
            _ => good,
        };
        let d = sender.delta(ack, snap.clone());
        let kept_ack = sent.iter().rev().take(KEEP).any(|t| *t == ack) && ack != 0;
        if !kept_ack {
            assert_eq!(
                d.base, 0,
                "ack {ack} (tick {tick}) not kept, yet told against"
            );
        }
        sent.push(tick);
        assert!(sender.kept() <= KEEP);
        // whatever it is told against, put together it is the snapshot made; told
        // against nothing or what it has, it always is put together
        match receiver.receive(&d) {
            Some(s) => assert!(s == snap, "tick {tick}: put together differs"),
            None => assert!(
                d.base != 0 && d.base != good,
                "tick {tick}: not put together"
            ),
        }
        assert!(receiver.kept() <= KEEP);
    }
}

/// How much smaller the deltas are, on a good network (the ack back by the next tick):
/// a battle royale of 64 and a team deathmatch of 6 on 6.
#[test]
fn deltas_are_smaller() {
    for (mode, secs, most) in [(Mode::Br, 40.0, 0.6), (Mode::Tdm, 20.0, 0.75)] {
        let clients = play(mode, 5, secs, 5, 0.0, 0);
        let (full, delta) = clients
            .iter()
            .fold((0, 0), |a, c| (a.0 + c.bytes.0, a.1 + c.bytes.1));
        let ticks = (secs / TICK_DT) as usize * clients.len();
        println!(
            "{mode:?}: snapshot {:.0} B, delta {:.0} B a tick ({:.0}%)",
            full as f64 / ticks as f64,
            delta as f64 / ticks as f64,
            100.0 * delta as f64 / full as f64
        );
        assert!(
            (delta as f64) < full as f64 * most,
            "{mode:?}: deltas {delta} B against {full} B"
        );
    }
}
