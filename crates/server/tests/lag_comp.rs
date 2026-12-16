//! Lag compensation over a bad network: a client that shows a running target through its
//! interpolation (on the clock it keeps from the snapshots, as the game's does) and fires
//! at what it sees has its hits counted the same on a ping of 60 ± 20 ms and 150 ± 50 ms
//! (with losses) as on none. The server rewinds by the ping it measures (`Ping`/`Pong`)
//! and the interpolation delay the client reports in its inputs.

use glam::{vec3, Vec3};
use std::collections::VecDeque;
use toon_server::config::ServerConfig;
use toon_server::game::{Game, WState};
use toon_shared::consts::TICK_DT;
use toon_shared::map::MapId;
use toon_shared::protocol::{InputState, MatchState, C2S, S2C};
use toon_shared::rng::Rng;
use toon_shared::weapons::WeaponId;
use toon_shared::{yaw_of, Mode, Team};

/// A network: round trip (s), its ± spread, and each way's share lost.
#[derive(Clone, Copy)]
struct Net {
    ping: f64,
    jitter: f64,
    loss: f32,
}

impl Net {
    fn one_way(&self, rng: &mut Rng) -> Option<f64> {
        if rng.chance(self.loss) {
            return None;
        }
        Some((self.ping / 2.0 + rng.range(-1.0, 1.0) as f64 * self.jitter / 2.0).max(0.0))
    }
}

const SHOTS: usize = 40;

/// How a duel went: shots fired, hits counted, shots whose datagram was lost and that
/// went again later, shots that came when what they saw lay further back than the
/// server's `max_rewind`.
#[derive(Debug, PartialEq)]
struct Duel {
    fired: usize,
    hits: u32,
    resent: usize,
    beyond: usize,
}

/// Plays it out on a server that rewinds `cap` seconds at most. `back`: a cheat aims this
/// much further in the past than it shows, and says so in the shot.
fn duel(net: Net, interp: f64, back: f64, seed: u64, cap: f32) -> Duel {
    duel_after(net, interp, back, seed, cap, 0.0)
}

/// The same on a server whose clock reads `uptime` seconds when the map comes up.
fn duel_after(net: Net, interp: f64, back: f64, seed: u64, cap: f32, uptime: f64) -> Duel {
    let cfg = ServerConfig {
        ready_check: false,
        max_rewind: cap,
        bots: 0,
        data_dir: std::env::temp_dir()
            .join("tw-lag-comp")
            .to_string_lossy()
            .into(),
        ..Default::default()
    };
    let mut g = Game::new(cfg);
    g.time += uptime;
    g.change_map(MapId::Island, Mode::Tdm);
    let join = |g: &mut Game, port: u16, team: Team| {
        let id = g
            .connect(
                format!("127.0.0.1:{port}").parse().unwrap(),
                "Стрілець",
                "",
                toon_shared::consts::PROTOCOL_VERSION,
            )
            .unwrap();
        g.handle(id, C2S::JoinTeam(Some(team)));
        id
    };
    let a = join(&mut g, 5201, Team::Allies);
    let b = join(&mut g, 5202, Team::Axis);
    for _ in 0..(30.0 / TICK_DT) as usize {
        g.tick(TICK_DT);
        g.outbox.clear();
        if g.state == MatchState::Playing && g.p(a).is_some_and(|p| p.alive) {
            break;
        }
    }
    assert_eq!(g.state, MatchState::Playing);
    // high in the sky, nothing in the way: the shooter still, the target 30 m off running
    // from side to side at 5 m/s
    let shooter = vec3(0.0, 300.0, 0.0);
    let target_at = |t: f64| {
        let k = (t * 5.0).rem_euclid(12.0) as f32;
        let z = if k < 6.0 { k - 3.0 } else { 9.0 - k };
        vec3(30.0, 300.0, z)
    };
    let mut rng = Rng::new(seed);
    // messages on their way: (arrives, what)
    let mut up: Vec<(f64, C2S)> = Vec::new();
    let mut down_pings: Vec<(f64, u32)> = Vec::new();
    let mut down_snaps: Vec<(f64, f64, Vec3)> = Vec::new();
    // the client: its clock (as `clock_offset`), the target's snapshots, what it sends next
    let mut offset: Option<f64> = None;
    let mut seen: VecDeque<(f64, Vec3)> = VecDeque::new();
    let mut outgoing: Vec<C2S> = Vec::new();
    // shots whose datagram was lost: they go again in the first datagram after this
    let mut resend: Vec<(f64, C2S)> = Vec::new();
    // a datagram went missing: the server finds out when the next one comes
    let mut gap = false;
    let mut notices: Vec<f64> = Vec::new();
    // the client's own clock starts from somewhere else
    let clock = |c: f64| c + 1000.0;
    let mut seq = 0u32;
    let mut fired = 0;
    let mut resent = 0;
    let mut beyond = 0;
    let t0 = g.time;
    // when tick 0 was (the snapshots' ticks and the time go together)
    let tick_zero = g.time - g.tick as f64 * TICK_DT as f64;
    let hit0 = g.p(a).unwrap().shots_hit;
    let mut next_shot = t0 + 6.0;
    // the client's frames at 60 Hz, two per server tick
    let mut tick = 0u64;
    while fired < SHOTS {
        for half in 0..2 {
            let c = g.time + half as f64 * TICK_DT as f64 / 2.0;
            // what has come
            down_pings.retain(|(at, ms)| {
                if *at <= c {
                    outgoing.push(C2S::Pong(*ms));
                    false
                } else {
                    true
                }
            });
            down_snaps.sort_by(|x, y| x.0.total_cmp(&y.0));
            while down_snaps.first().is_some_and(|s| s.0 <= c) {
                let (_, st, pos) = down_snaps.remove(0);
                // (as the client: an older one than the newest is dropped)
                if seen.back().is_some_and(|l| l.0 >= st) {
                    continue;
                }
                let target = st - c;
                offset = Some(match offset {
                    Some(o) if (target - o).abs() <= 0.25 => o + (target - o) * 0.05,
                    _ => target,
                });
                seen.push_back((st, pos));
                if seen.len() > 60 {
                    seen.pop_front();
                }
            }
            // fire at what it shows
            if let (Some(o), true) = (offset, c >= next_shot) {
                let rt = c + o - interp - back;
                let i = seen.iter().rposition(|s| s.0 <= rt);
                if let Some(i) = i.filter(|i| i + 1 < seen.len()) {
                    let (ta, pa) = seen[i];
                    let (tb, pb) = seen[i + 1];
                    let k = ((rt - ta) / (tb - ta)) as f32;
                    let at = pa.lerp(pb, k);
                    let eye = g.p(a).unwrap().eye();
                    let chest = at + (g.p(b).unwrap().chest() - g.p(b).unwrap().body.pos);
                    let d = (chest - eye).normalize();
                    outgoing.push(C2S::Fire {
                        weapon: WeaponId::Uar15,
                        origin: eye.to_array(),
                        dirs: vec![d.to_array()],
                        draw: 1.0,
                        // (in ticks, as the game numbers its snapshots)
                        seen: (rt - tick_zero) / TICK_DT as f64,
                        at: clock(c),
                        pull: next_pull(),
                    });
                    fired += 1;
                    next_shot = c + 0.6;
                }
            }
            // what goes, 30 times a second (with the input, as the game sends)
            if half == 0 {
                seq += 1;
                outgoing.push(C2S::Input(InputState {
                    seq,
                    life: g.p(a).unwrap().life,
                    pos: shooter.to_array(),
                    vel: [0.0; 3],
                    // (looking at the target's way: the server checks a shot against it)
                    yaw: yaw_of(vec3(1.0, 0.0, 0.0)),
                    pitch: 0.0,
                    stance: 0,
                    flags: 0,
                    slot: 0,
                    interp_ms: (interp * 1000.0) as u16,
                    snap_ack: 0,
                    fixed: 0,
                    at: clock(c),
                }));
                // one datagram: what is due again, what is new; lost or not as a whole
                let mut datagram: Vec<(bool, C2S)> = Vec::new();
                resend.retain(|(due, m)| {
                    if *due <= c {
                        datagram.push((true, m.clone()));
                        false
                    } else {
                        true
                    }
                });
                datagram.extend(outgoing.drain(..).map(|m| (false, m)));
                match net.one_way(&mut rng) {
                    Some(l) => {
                        if std::mem::take(&mut gap) {
                            notices.push(c + l);
                        }
                        for (again, m) in datagram {
                            resent += (again && matches!(m, C2S::Fire { .. })) as usize;
                            up.push((c + l, m));
                        }
                    }
                    None => {
                        gap = true;
                        // (shots go reliably: a lost one goes again a resend later)
                        for (_, m) in datagram {
                            if matches!(m, C2S::Fire { .. }) {
                                resend.push((c + 0.12, m));
                            }
                        }
                    }
                }
            }
        }
        // the server's tick: what has arrived, then the world moves on
        let now = g.time;
        notices.retain(|t| {
            if *t <= now {
                g.datagram_missed(a);
                false
            } else {
                true
            }
        });
        up.sort_by(|x, y| x.0.total_cmp(&y.0));
        while up.first().is_some_and(|m| m.0 <= now) {
            let (_, m) = up.remove(0);
            if let C2S::Fire { seen, .. } = &m {
                beyond += (now - (seen * TICK_DT as f64 + tick_zero) > cap as f64) as usize;
            }
            g.handle(a, m);
        }
        for (id, pos) in [(a, shooter), (b, target_at(now + TICK_DT as f64))] {
            let p = g.pm(id).unwrap();
            p.body.pos = pos;
            p.body.vel = Vec3::ZERO;
            p.hp = 100.0;
            p.alive = true;
            p.protected_until = 0.0;
        }
        let p = g.pm(a).unwrap();
        p.yaw = yaw_of(vec3(1.0, 0.0, 0.0));
        p.slot = 0;
        p.weapons[0] = WState {
            id: WeaponId::Uar15,
            mag: 30,
            reserve: 90,
        };
        p.reload_end = None;
        p.switch_end = now - 1.0;
        p.shot_budget = 3.0;
        g.tick(TICK_DT);
        tick += 1;
        for (dest, msg, _) in g.outbox.drain(..) {
            if let (toon_server::game::Dest::One(to), S2C::Ping { ms, .. }) = (dest, msg) {
                if to != a {
                    continue;
                }
                if let Some(l) = net.one_way(&mut rng) {
                    down_pings.push((g.time + l, ms));
                }
            }
        }
        // this tick's snapshot of the target
        if let Some(l) = net.one_way(&mut rng) {
            down_snaps.push((g.time + l, g.time, g.p(b).unwrap().body.pos));
        }
        assert!(tick < 20_000, "the client never got to shoot");
    }
    // what still waits to go again goes in one more datagram (it gets through); then
    // the last shots land
    let last = g.time + 0.12 + net.ping / 2.0;
    if std::mem::take(&mut gap) {
        notices.push(last);
    }
    for (_, m) in resend.drain(..) {
        resent += 1;
        up.push((last, m));
    }
    for _ in 0..40 {
        let now = g.time;
        notices.retain(|t| {
            if *t <= now {
                g.datagram_missed(a);
                false
            } else {
                true
            }
        });
        up.sort_by(|x, y| x.0.total_cmp(&y.0));
        while up.first().is_some_and(|m| m.0 <= now) {
            let (_, m) = up.remove(0);
            if let C2S::Fire { seen, .. } = &m {
                beyond += (now - (seen * TICK_DT as f64 + tick_zero) > cap as f64) as usize;
            }
            g.handle(a, m);
        }
        let p = g.pm(b).unwrap();
        p.body.pos = target_at(now + TICK_DT as f64);
        p.hp = 100.0;
        g.tick(TICK_DT);
        g.outbox.clear();
    }
    let hits = g.p(a).unwrap().shots_hit - hit0;
    Duel {
        fired,
        hits,
        resent,
        beyond,
    }
}

const CAP: f32 = 0.4;

#[test]
fn hits_count_the_same_on_a_bad_network() {
    let net = |ping: f64, jitter: f64, loss: f32| Net { ping, jitter, loss };
    let none = duel(net(0.0, 0.0, 0.0), 0.05, 0.0, 1, CAP);
    let wifi = duel(net(0.06, 0.02, 0.01), 0.08, 0.0, 2, CAP);
    let bad = duel(net(0.15, 0.05, 0.0), 0.16, 0.0, 3, CAP);
    println!("hits: none {none:?}, wifi {wifi:?}, bad {bad:?}");
    for (name, d) in [("none", &none), ("wifi", &wifi), ("bad", &bad)] {
        assert_eq!((d.fired, d.hits), (SHOTS, SHOTS as u32), "{name}");
    }
    assert_eq!(none.resent, 0);
    // with losses: a shot whose datagram was lost goes again 120 ms later, past the
    // window a stamp is trusted in (`SEEN_WINDOW`); the server saw a datagram go missing
    // then, and the client's clock says when it was fired: it hits all the same...
    let mut resent = 0;
    for seed in 3..9 {
        let d = duel(net(0.15, 0.05, 0.05), 0.16, 0.0, seed, 0.5);
        println!("150 ± 50 ms, 5% lost, max_rewind 0.5 (seed {seed}): {d:?}");
        assert_eq!((d.fired, d.hits), (SHOTS, SHOTS as u32), "seed {seed}");
        resent += d.resent;
    }
    assert!(resent >= 3, "too few shots went again to tell: {resent}");
    // ...as far as the server rewinds: 150 ms of ping, 160 of interpolation and 120 of
    // the resend come to more than the 0.4 s it rewinds by default; only those miss
    for seed in 3..9 {
        let d = duel(net(0.15, 0.05, 0.05), 0.16, 0.0, seed, CAP);
        println!("150 ± 50 ms, 5% lost, max_rewind 0.4 (seed {seed}): {d:?}");
        assert!(d.hits as usize + d.beyond >= SHOTS, "seed {seed}: {d:?}");
    }
}

/// A dedicated server stays up for months: past 49.7 days its clock in milliseconds no
/// longer fits in the ping's 32 bits. The ping it measures (and the rewind built on it)
/// must stay right across that, and after.
#[test]
fn hits_count_the_same_on_a_server_up_for_months() {
    let bad = Net {
        ping: 0.15,
        jitter: 0.05,
        loss: 0.0,
    };
    let wrap = (1u64 << 32) as f64 / 1000.0;
    for (name, uptime) in [
        ("40 days", 40.0 * 86400.0),
        // (the duel itself runs across the wrap)
        ("49.7 days", wrap - 10.0),
        ("60 days", 60.0 * 86400.0),
        ("a year", 365.0 * 86400.0),
    ] {
        let d = duel_after(bad, 0.16, 0.0, 3, CAP, uptime);
        println!("150 ± 50 ms, up {name}: {d:?}");
        assert_eq!((d.fired, d.hits), (SHOTS, SHOTS as u32), "up {name}");
    }
}

/// A cheat that shoots where a target was a second ago (and stamps the shot so) gets no
/// further back than its ping and interpolation explain: it misses a running target.
#[test]
fn a_shot_stamped_far_back_is_not_rewound_that_far() {
    let Duel { fired, hits, .. } = duel(
        Net {
            ping: 0.06,
            jitter: 0.0,
            loss: 0.0,
        },
        0.08,
        1.0,
        4,
        CAP,
    );
    println!("hits aimed a second back: {hits} of {fired}");
    assert!((hits as usize) < fired / 3, "{hits} of {fired}");
}

/// Whether a squadmate holding the use key reaches a knocked-down one who crawls away
/// (3 m/s, from 1 m to 3.2 m off): measured to where the reviver's client shows them, as
/// far back as its `ping` and `interp` say.
fn revive_reaches(ping: f32, interp: f32) -> bool {
    use toon_shared::interact::{Action, Kind};
    let mut cfg = ServerConfig {
        ready_check: false,
        data_dir: std::env::temp_dir()
            .join("tw-lag-revive")
            .to_string_lossy()
            .into(),
        ..Default::default()
    };
    cfg.br.bots = 4;
    cfg.br.max_players = 4;
    cfg.br.squad = 2;
    let mut g = Game::new(cfg);
    g.rng = Rng::new(3);
    g.change_map(MapId::Island, Mode::Br);
    let join = |g: &mut Game, port: u16| {
        let id = g
            .connect(
                format!("127.0.0.1:{port}").parse().unwrap(),
                "Гравець",
                "",
                toon_shared::consts::PROTOCOL_VERSION,
            )
            .unwrap();
        g.handle(id, C2S::JoinTeam(None));
        id
    };
    let down = join(&mut g, 5301);
    let mate = join(&mut g, 5302);
    let hang = |g: &mut Game, x: f32| {
        for (id, at) in [(mate, 0.0), (down, x)] {
            let p = g.pm(id).unwrap();
            p.body.pos = vec3(at, 400.0, 0.0);
            p.body.vel = Vec3::ZERO;
            p.body.chute = toon_shared::physics::Chute::None;
            p.protected_until = 0.0;
        }
        g.tick(TICK_DT);
        g.outbox.clear();
    };
    for _ in 0..(60.0 / TICK_DT) as usize {
        hang(&mut g, 1.0);
        if g.br.running {
            break;
        }
    }
    assert!(g.br.running);
    assert_eq!(g.p(down).unwrap().squad, g.p(mate).unwrap().squad);
    g.handle(down, C2S::BrJump);
    g.handle(mate, C2S::BrJump);
    hang(&mut g, 1.0);
    let enemy = g
        .players
        .iter()
        .flatten()
        .find(|p| p.is_bot() && p.squad != g.p(down).unwrap().squad)
        .map(|p| p.id)
        .unwrap();
    g.damage(
        down,
        Some(enemy),
        500.0,
        toon_shared::weapons::Cause::Weapon(WeaponId::Uar15),
        false,
        Vec3::ZERO,
    );
    assert!(g.p(down).unwrap().downed);
    let p = g.pm(mate).unwrap();
    p.ping = ping;
    p.interp = interp;
    // crawling off
    let mut x = 1.0;
    while x < 3.2 {
        x += 3.0 * TICK_DT;
        hang(&mut g, x);
    }
    g.handle(
        mate,
        C2S::Interact {
            kind: Kind::Revive,
            id: down as u16,
            action: Action::HoldStart,
        },
    );
    g.p(mate).unwrap().hold.is_some()
}

/// Picking up a crawling squadmate is judged where the reviver's client shows them: on
/// 150 ms and its interpolation it reaches one already too far for a reviver with no lag.
#[test]
fn a_revive_is_measured_where_the_client_shows_the_crawler() {
    assert!(revive_reaches(0.15, 0.16), "refused on a bad network");
    assert!(
        !revive_reaches(0.0, 0.0),
        "reached with no lag: the test is too easy"
    );
}

/// Whether a shot stamped `shift` further back than its shooter's lag (`lag`: ping and
/// interpolation) hits a target that sprints (7.6 m/s) into cover: a container between
/// them. The shot is aimed at where the target was at the stamped moment, just clear of
/// the container's edge; by the moment the lag explains it is behind it.
fn backtrack_hits(shift: f64, lag: f32) -> bool {
    let cfg = ServerConfig {
        ready_check: false,
        bots: 0,
        spawn_protection: 0.0,
        data_dir: std::env::temp_dir()
            .join("tw-backtrack")
            .to_string_lossy()
            .into(),
        ..Default::default()
    };
    let mut g = Game::new(cfg);
    g.play_on(toon_shared::maps::test_yard(), Mode::Tdm);
    let join = |g: &mut Game, port: u16, team: Team| {
        let id = g
            .connect(
                format!("127.0.0.1:{port}").parse().unwrap(),
                "Стрілець",
                "",
                toon_shared::consts::PROTOCOL_VERSION,
            )
            .unwrap();
        g.handle(id, C2S::JoinTeam(Some(team)));
        id
    };
    let a = join(&mut g, 5501, Team::Allies);
    let b = join(&mut g, 5502, Team::Axis);
    // north of the container at (-10, 5) (2.45 m wide, 6 m deep, 2.6 m tall); the target
    // runs east along z = 0, south of it
    let shooter = vec3(-10.0, 0.0, 25.0);
    let mut x = -18.0f32;
    let place = |g: &mut Game, x: f32| {
        for (id, pos) in [(a, shooter), (b, vec3(x, 0.0, 0.0))] {
            let p = g.pm(id).unwrap();
            p.body.pos = pos;
            p.body.vel = Vec3::ZERO;
            p.hp = 100.0;
            p.alive = true;
            p.protected_until = 0.0;
        }
        let now = g.time;
        let p = g.pm(a).unwrap();
        p.ping = lag - 0.1;
        p.interp = 0.1;
        p.yaw = yaw_of(vec3(0.0, 0.0, -1.0));
        p.slot = 0;
        p.weapons[0] = WState {
            id: WeaponId::Uar15,
            mag: 30,
            reserve: 90,
        };
        p.reload_end = None;
        p.switch_end = now - 1.0;
        p.shot_budget = 3.0;
    };
    for _ in 0..(30.0 / TICK_DT) as usize {
        place(&mut g, x);
        g.tick(TICK_DT);
        g.outbox.clear();
        if g.state == MatchState::Playing {
            break;
        }
    }
    assert_eq!(g.state, MatchState::Playing);
    let tick_zero = g.time - g.tick as f64 * TICK_DT as f64;
    let hit0 = g.p(a).unwrap().shots_hit;
    for _ in 0..(5.0 / TICK_DT) as usize {
        // the stamped moment: where was the target then?
        let at = g.time - lag as f64 - shift;
        let (then, _, _) = g.p(b).unwrap().rewound(at);
        // just clear of the container's edge (seen from here: x < -11.8), so fire
        if then.x > -12.25 && then.x < -11.95 {
            let p = g.p(a).unwrap();
            let eye = p.eye();
            let chest = then + (g.p(b).unwrap().chest() - g.p(b).unwrap().body.pos);
            let d = (chest - eye).normalize();
            g.handle(
                a,
                C2S::Fire {
                    weapon: WeaponId::Uar15,
                    origin: eye.to_array(),
                    dirs: vec![d.to_array()],
                    draw: 1.0,
                    seen: (at - tick_zero) / TICK_DT as f64,
                    at: f64::NAN,
                    pull: next_pull(),
                },
            );
            for _ in 0..5 {
                place(&mut g, x);
                g.tick(TICK_DT);
                g.outbox.clear();
            }
            return g.p(a).unwrap().shots_hit > hit0;
        }
        x += 7.6 * TICK_DT;
        place(&mut g, x);
        g.tick(TICK_DT);
        g.outbox.clear();
    }
    panic!("never came to the edge");
}

/// "Backtracking": a stamp moved 100-150 ms further back than the shooter's lag explains
/// does not reach a target that has run into cover since; the same shot from a player
/// whose lag does explain that moment hits (the scene is fair).
#[test]
fn a_stamp_moved_back_does_not_reach_behind_cover() {
    for shift in [0.10, 0.15] {
        assert!(
            backtrack_hits(0.0, 0.2 + shift as f32),
            "the shot of a player that laggy should hit ({shift} s)"
        );
        assert!(
            !backtrack_hits(shift, 0.2),
            "a stamp {shift} s further back hit a target behind cover"
        );
    }
}

/// A shot that says it was fired earlier than it came (its clock stamp moved back) counts
/// as late only when a datagram of the shooter's went missing about then; else it came
/// as quickly as it could, and the claim would only reach further back.
#[test]
fn a_shot_is_late_only_when_a_datagram_was_lost_then() {
    let cfg = ServerConfig {
        ready_check: false,
        bots: 0,
        data_dir: std::env::temp_dir()
            .join("tw-late")
            .to_string_lossy()
            .into(),
        ..Default::default()
    };
    let mut g = Game::new(cfg);
    g.change_map(MapId::Depot, Mode::Tdm);
    let a = g
        .connect(
            "127.0.0.1:5601".parse().unwrap(),
            "Стрілець",
            "",
            toon_shared::consts::PROTOCOL_VERSION,
        )
        .unwrap();
    // the client's clock: 1000 s ahead of ours; its inputs take 50 ms
    let clock = |t: f64| t + 1000.0 - 0.05;
    for _ in 0..120 {
        let now = g.time;
        g.clock_sample(a, clock(now));
        g.tick(TICK_DT);
        g.outbox.clear();
    }
    // no datagram lost: a shot stamped 200 ms back is not late
    assert_eq!(g.shot_late(a, clock(g.time - 0.2)), 0.0);
    // one lost now; 150 ms on, a shot fired just before it comes
    let lost = g.time;
    g.datagram_missed(a);
    for _ in 0..(0.15 / TICK_DT).round() as usize {
        g.clock_sample(a, clock(g.time));
        g.tick(TICK_DT);
        g.outbox.clear();
    }
    let late = g.shot_late(a, clock(lost - 0.02));
    assert!((late - (g.time - lost + 0.02)).abs() < 0.01, "{late}");
    // but not one said to be from long before that loss, nor later than the cap
    assert_eq!(g.shot_late(a, clock(lost - 0.5)), 0.0);
    assert!(g.shot_late(a, clock(lost)) <= toon_server::combat::LATE_MAX);
}

/// A new pull of the trigger for every shot (single shots take one each).
fn next_pull() -> u16 {
    use std::sync::atomic::{AtomicU16, Ordering};
    static PULL: AtomicU16 = AtomicU16::new(0);
    PULL.fetch_add(1, Ordering::Relaxed).wrapping_add(1)
}
