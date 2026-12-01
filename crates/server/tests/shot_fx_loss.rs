//! What becomes of shot effects on a bad network, over thousands of shots: bots fight a
//! team deathmatch, every tick's snapshot for one player goes through the real channel
//! and a bad network (`netsim::Link`), and that player's side shows each numbered shot
//! once, from a late snapshot too (as the game does). Counts each shot the server sent
//! to it that was never shown, by why: both copies lost, or one copy only went.
//!
//! `cargo test --release --test shot_fx_loss -- --ignored --nocapture` prints it.

use std::collections::{HashMap, HashSet};
use toon_server::config::ServerConfig;
use toon_server::game::Game;
use toon_shared::consts::TICK_DT;
use toon_shared::map::MapId;
use toon_shared::net::Channel;
use toon_shared::netsim::{Impair, Link};
use toon_shared::protocol::{MatchState, C2S, S2C};
use toon_shared::{Mode, Team};

pub struct Count {
    /// Shots the server sent this player (numbered), shown, never shown.
    pub sent: usize,
    pub shown: usize,
    /// Of those never shown: sent twice and both lost; sent once (and lost).
    pub both_lost: usize,
    pub once_lost: usize,
    /// Shown only from a snapshot that came after a newer one.
    pub from_late: usize,
    /// Snapshots lost (any of their datagrams), of how many; datagrams per snapshot.
    pub snaps: (u64, u64),
    pub per_snap: f64,
}

pub fn run(imp: Impair, secs: f32) -> Count {
    let cfg = ServerConfig {
        ready_check: false,
        bots: 12,
        bot_skill: 0.7,
        data_dir: std::env::temp_dir()
            .join("tw-shot-fx")
            .to_string_lossy()
            .into(),
        ..Default::default()
    };
    let mut g = Game::new(cfg);
    g.change_map(MapId::Depot, Mode::Tdm);
    let me = g
        .connect(
            "127.0.0.1:5400".parse().unwrap(),
            "Глядач",
            "",
            toon_shared::consts::PROTOCOL_VERSION,
        )
        .unwrap();
    // (watching: everything within reach of the snapshot is sent)
    g.handle(me, C2S::JoinTeam(Some(Team::Spectator)));
    let (mut server, mut client) = (Channel::new(), Channel::new());
    let mut link = Link::new(imp, true, 7);
    // number → copies sent
    let mut copies: HashMap<u32, u8> = HashMap::new();
    let mut shown: HashSet<u32> = HashSet::new();
    let mut from_late = 0;
    let mut latest = 0u32;
    let mut t = 0.0;
    let mut datagrams = 0u64;
    for _ in 0..(secs / TICK_DT) as usize {
        g.tick(TICK_DT);
        g.outbox.clear();
        t += TICK_DT as f64;
        if g.state != MatchState::Playing {
            g.shots_sent();
            continue;
        }
        g.number_shots();
        let snap = g.snapshot_for(me);
        for s in &snap.shots {
            *copies.entry(s.seq).or_default() += 1;
        }
        server.send_unreliable(&S2C::Snapshot(Box::new(snap)));
        g.shots_sent();
        // the server's datagrams come to the client over the bad network
        let d = server.build_packet(t);
        let spill = std::mem::take(&mut server.spill);
        for d in std::iter::once(d).chain(spill) {
            datagrams += 1;
            link.receive(t, d);
        }
        for d in link.received_due(t) {
            for m in client.receive::<S2C>(&d).unwrap_or_default() {
                if let S2C::Snapshot(s) = m {
                    let late = s.tick <= latest;
                    latest = latest.max(s.tick);
                    for sh in &s.shots {
                        if shown.insert(sh.seq) && late {
                            from_late += 1;
                        }
                    }
                }
            }
        }
        // (the client's acknowledgements back, untouched)
        let _ = server.receive::<C2S>(&client.build_packet(t));
    }
    let sent = copies.len();
    let missed: Vec<u8> = copies
        .iter()
        .filter(|(k, _)| !shown.contains(k))
        .map(|(_, n)| *n)
        .collect();
    let snaps = link.got.kinds.get("snapshots").copied().unwrap_or((0, 0));
    Count {
        snaps: (snaps.1, snaps.0),
        per_snap: datagrams as f64 / snaps.0.max(1) as f64,
        sent,
        shown: sent - missed.len(),
        both_lost: missed.iter().filter(|n| **n >= 2).count(),
        once_lost: missed.iter().filter(|n| **n == 1).count(),
        from_late,
    }
}

#[test]
#[ignore]
fn print_shot_effects_lost() {
    for (name, imp) in [
        (
            "Wi-Fi",
            Impair {
                lag: 0.03,
                jitter: 0.01,
                loss: 0.01,
                seed: 1,
            },
        ),
        (
            "bad",
            Impair {
                lag: 0.075,
                jitter: 0.025,
                loss: 0.05,
                seed: 1,
            },
        ),
    ] {
        let c = run(imp, 900.0);
        let p = c.snaps.0 as f64 / c.snaps.1.max(1) as f64;
        println!(
            "{name}: snapshots lost {:.2}% ({:.2} datagrams each): both copies of a shot then \
             {:.2}% to expect",
            p * 100.0,
            c.per_snap,
            p * p * 100.0
        );
        println!(
            "{name}: {} shots sent, {} not shown ({:.2}%): both copies lost {}, only one copy \
             went {}; shown out of late snapshots {}",
            c.sent,
            c.sent - c.shown,
            (c.sent - c.shown) as f64 * 100.0 / c.sent.max(1) as f64,
            c.both_lost,
            c.once_lost,
            c.from_late
        );
    }
}

#[test]
#[ignore]
fn print_bad_over_seeds() {
    let (mut sent, mut lost, mut snaps, mut snaps_lost) = (0, 0, 0, 0);
    for seed in 1..=5 {
        let c = run(
            Impair {
                lag: 0.075,
                jitter: 0.025,
                loss: 0.05,
                seed,
            },
            900.0,
        );
        sent += c.sent;
        lost += c.sent - c.shown;
        snaps += c.snaps.1;
        snaps_lost += c.snaps.0;
    }
    let p = snaps_lost as f64 / snaps as f64;
    println!(
        "bad, 5 runs: {sent} shots, {lost} not shown ({:.2}%); snapshots lost {:.2}% (p² = {:.2}%)",
        lost as f64 * 100.0 / sent as f64,
        p * 100.0,
        p * p * 100.0
    );
}
