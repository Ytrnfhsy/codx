//! The battle royale's moments replayed from what the server recorded: a clip holds the
//! seconds around a moment with only what was near it (vehicles too), streaks grow into
//! one moment, and at the match's end the clips go to the people watching the results,
//! the main one first and a little at a time.

use glam::{vec3, Vec3};
use toon_server::br::clips::{PART, RATE, REACH};
use toon_server::config::ServerConfig;
use toon_server::game::{Dest, Game};
use toon_shared::consts::TICK_DT;
use toon_shared::map::MapId;
use toon_shared::physics::Chute;
use toon_shared::protocol::{Clip, MatchSummary, MomentKind, C2S, S2C};
use toon_shared::weapons::{Cause, WeaponId};
use toon_shared::Mode;

const GUN: Cause = Cause::Weapon(WeaponId::Uar15);

/// A round on the island, the two of us in a squad of two and bots in theirs, everybody
/// out of the plane and hanging in the sky.
fn round(bot_stats: &str, port: u16) -> (Game, u8, u8) {
    let mut cfg = ServerConfig {
        ready_check: false,
        data_dir: std::env::temp_dir()
            .join(format!("tw-brc{port}"))
            .to_string_lossy()
            .into(),
        ..Default::default()
    };
    cfg.br.bots = 8;
    cfg.br.max_players = 8;
    cfg.br.squad = 2;
    cfg.bot_stats = bot_stats.into();
    let mut g = Game::new(cfg);
    g.rng = toon_shared::rng::Rng::new(5);
    g.change_map(MapId::Island, Mode::Br);
    let v = toon_shared::consts::PROTOCOL_VERSION;
    let me = g
        .connect(format!("127.0.0.1:{port}").parse().unwrap(), "Я", "", v)
        .unwrap();
    let mate = g
        .connect(
            format!("127.0.0.1:{}", port + 1).parse().unwrap(),
            "Напарник",
            "",
            v,
        )
        .unwrap();
    g.handle(me, C2S::JoinTeam(None));
    g.handle(mate, C2S::JoinTeam(None));
    for _ in 0..(60.0 / TICK_DT) as usize {
        tick(&mut g);
        if g.br.running {
            break;
        }
    }
    assert!(g.br.running);
    for _ in 0..(3.0 / TICK_DT) as usize {
        let in_plane: Vec<u8> = g
            .players
            .iter()
            .flatten()
            .filter(|p| p.in_plane)
            .map(|p| p.id)
            .collect();
        for id in in_plane {
            g.handle(id, C2S::BrJump);
        }
        hang(&mut g, &[]);
        tick(&mut g);
    }
    (g, me, mate)
}

fn tick(g: &mut Game) {
    g.tick(TICK_DT);
    g.outbox.clear();
    g.shots.clear();
}

/// Everybody alive hanging still in the sky, 40 m apart along x, those in `keep` where
/// they are.
fn hang(g: &mut Game, keep: &[u8]) {
    g.bots_passive = true;
    for p in g.players.iter_mut().flatten() {
        if p.alive && !keep.contains(&p.id) {
            p.body.pos = vec3(p.id as f32 * 40.0, 400.0, 0.0);
            p.body.vel = Vec3::ZERO;
            p.body.chute = Chute::None;
            p.protected_until = 0.0;
        }
    }
}

fn run(g: &mut Game, secs: f32, keep: &[u8]) {
    for _ in 0..(secs / TICK_DT).max(1.0) as usize {
        hang(g, keep);
        tick(g);
    }
}

fn bots(g: &Game) -> Vec<u8> {
    g.players
        .iter()
        .flatten()
        .filter(|p| p.is_bot() && p.alive)
        .map(|p| p.id)
        .collect()
}

/// A cut clip, put back together.
fn clip_of(g: &Game, moment: usize) -> Clip {
    let c = g.br.clips.cut.get(&moment).expect("not cut");
    Clip::unpack(&c.parts.concat()).expect("a broken clip")
}

#[test]
fn a_clip_holds_what_was_near_the_moment() {
    let (mut g, me, _) = round("show", 5501);
    let b = bots(&g);
    let (victim, far) = (b[0], b[1]);
    // the victim 350 m off, somebody else a kilometre away, a car by us and one far off
    let mine = vec3(0.0, 400.0, 2000.0);
    let spots = [
        (me, mine),
        (victim, mine + vec3(350.0, 0.0, 0.0)),
        (far, mine + vec3(-1000.0, 0.0, 0.0)),
    ];
    assert!(g.cars.len() >= 2, "no cars on the island");
    g.cars[0].state.pos = mine + vec3(5.0, -398.0, 5.0);
    g.cars[1].state.pos = mine + vec3(-900.0, -398.0, 0.0);
    let (near_car, far_car) = (g.cars[0].id, g.cars[1].id);
    let keep: Vec<u8> = spots.iter().map(|s| s.0).collect();
    let place = |g: &mut Game| {
        for (id, at) in spots {
            let p = g.pm(id).unwrap();
            p.body.pos = at;
            p.body.vel = Vec3::ZERO;
            p.body.chute = Chute::None;
        }
    };
    for _ in 0..(5.0 / TICK_DT) as usize {
        place(&mut g);
        hang(&mut g, &keep);
        tick(&mut g);
    }
    let t = g.time;
    g.kill(victim, Some(me), GUN, false);
    let i =
        g.br.moments
            .iter()
            .position(|m| m.kind == MomentKind::LongKill)
            .expect("a long kill");
    // cut once its tail is in
    for _ in 0..(1.0 / TICK_DT) as usize {
        place(&mut g);
        hang(&mut g, &keep);
        tick(&mut g);
    }
    assert!(!g.br.clips.cut.contains_key(&i), "cut before its tail");
    for _ in 0..(1.0 / TICK_DT) as usize {
        place(&mut g);
        hang(&mut g, &keep);
        tick(&mut g);
    }
    let c = clip_of(&g, i);
    assert_eq!((c.who, c.whom), (me, Some(victim)));
    let (first, last) = (c.frames[0].t, c.frames.last().unwrap().t);
    assert!(
        (first - (t - 4.0)).abs() < 0.1 && (last - (t + 1.6)).abs() < 0.1,
        "{first} {last} around {t}"
    );
    let ids = |f: &toon_shared::protocol::ClipFrame| -> Vec<u8> {
        f.players.iter().map(|p| p.id).collect()
    };
    let before = &c.frames[(c.frames.len() / 2).min(30)];
    assert!(ids(before).contains(&me) && ids(before).contains(&victim));
    assert!(
        c.frames.iter().all(|f| !ids(f).contains(&far)),
        "somebody {REACH} m away and more is in it"
    );
    let cars: Vec<u16> = before
        .ents
        .iter()
        .filter_map(|e| match e {
            toon_shared::protocol::EntSnap::Car { id, .. } => Some(*id),
            _ => None,
        })
        .collect();
    assert!(
        cars.contains(&near_car) && !cars.contains(&far_car),
        "{cars:?}"
    );
    assert!(c
        .kills
        .iter()
        .any(|k| k.victim == victim && k.killer == Some(me)));
    assert!(c.names.iter().any(|n| n.0 == me && n.1 == "Я"));
}

#[test]
fn kills_in_a_row_are_one_streak() {
    let (mut g, me, _) = round("show", 5511);
    let b = bots(&g);
    for &v in &b[..4] {
        g.kill(v, Some(me), GUN, false);
        run(&mut g, 2.0, &[]);
    }
    let streaks: Vec<_> =
        g.br.moments
            .iter()
            .filter(|m| m.kind == MomentKind::Streak)
            .collect();
    assert_eq!(streaks.len(), 1);
    assert_eq!(streaks[0].value, 4.0);
    assert!(streaks[0].t - streaks[0].t0 > 5.5, "from the first kill");
    // a pause, and another three: a second streak
    run(&mut g, 7.0, &[]);
    for &v in &b[4..6] {
        g.kill(v, Some(me), GUN, false);
        run(&mut g, 1.0, &[]);
    }
    assert_eq!(
        g.br.moments
            .iter()
            .filter(|m| m.kind == MomentKind::Streak)
            .count(),
        1,
        "two kills are no streak"
    );
}

/// The end of a round: the summary, then each tick's clip pieces by who gets them.
fn finish(g: &mut Game, last: impl FnOnce(&mut Game)) -> (MatchSummary, Vec<Vec<(u8, S2C)>>) {
    last(g);
    let mut summary = None;
    let mut ticks = Vec::new();
    for _ in 0..(15.0 / TICK_DT) as usize {
        hang(g, &[]);
        g.tick(TICK_DT);
        g.shots.clear();
        let mut parts = Vec::new();
        for (to, m, _) in g.outbox.drain(..) {
            match (to, m) {
                (_, S2C::MatchSummary(s)) => summary = Some(s),
                (Dest::One(id), m @ S2C::ClipPart { .. }) => parts.push((id, m)),
                _ => {}
            }
        }
        if summary.is_some() {
            ticks.push(parts);
        }
    }
    (summary.expect("no summary"), ticks)
}

#[test]
fn the_clips_go_to_people_the_main_one_first_a_little_at_a_time() {
    let (mut g, me, mate) = round("show", 5521);
    let b = bots(&g);
    // a long kill of ours, then bots finish everybody: the last shot is the main moment
    let at = g.p(me).unwrap().body.pos + vec3(320.0, 0.0, 0.0);
    g.pm(b[0]).unwrap().body.pos = at;
    g.kill(b[0], Some(me), GUN, false);
    run(&mut g, 2.0, &[]);
    for &v in &b[2..] {
        g.kill(v, Some(b[1]), GUN, false);
    }
    g.kill(me, Some(b[1]), GUN, false);
    run(&mut g, 0.5, &[]);
    let (s, ticks) = finish(&mut g, |g| g.kill(mate, Some(b[1]), GUN, false));
    assert!(!s.moments.is_empty());
    assert_eq!(s.moments[0].kind, MomentKind::LastShot, "{:?}", s.moments);
    assert_eq!(s.moments[0].whom, "Напарник");
    assert!(s
        .moments
        .iter()
        .any(|m| m.kind == MomentKind::LongKill && m.who == me));
    // to the two people only; in order; no more than the rate allows
    let mut got: std::collections::HashMap<u8, Vec<Vec<Option<Vec<u8>>>>> = Default::default();
    let mut per_sec: std::collections::HashMap<u8, Vec<usize>> = Default::default();
    for (k, parts) in ticks.iter().enumerate() {
        for (id, m) in parts {
            assert!([me, mate].contains(id), "a bot is sent clips");
            let S2C::ClipPart {
                clip,
                part,
                parts,
                data,
            } = m
            else {
                unreachable!()
            };
            let mine = got.entry(*id).or_default();
            // (the main one first: no piece of a later one before it is whole)
            for c in 0..*clip as usize {
                assert!(
                    mine.get(c).is_some_and(|c| c.iter().all(Option::is_some)),
                    "clip {clip} before {c} is whole"
                );
            }
            while mine.len() <= *clip as usize {
                mine.push(Vec::new());
            }
            let slots = &mut mine[*clip as usize];
            slots.resize(*parts as usize, None);
            slots[*part as usize] = Some(data.clone());
            let sec = (k as f32 * TICK_DT) as usize;
            let v = per_sec.entry(*id).or_default();
            v.resize(sec + 1, 0);
            v[sec] += data.len();
        }
    }
    for id in [me, mate] {
        let mine = got.get(&id).expect("nothing sent");
        assert!(!mine.is_empty());
        // the main one is whole and plays
        let main: Vec<u8> = mine[0].iter().flatten().flatten().copied().collect();
        assert!(mine[0].iter().all(Option::is_some));
        let c = Clip::unpack(&main).expect("broken");
        assert_eq!(c.who, b[1]);
        for (sec, bytes) in per_sec[&id].iter().enumerate() {
            assert!(
                *bytes as f32 <= RATE + PART as f32,
                "{bytes} bytes in second {sec}"
            );
        }
    }
    let st = &g.br.clips.stats;
    eprintln!(
        "clips: {} cut, {} B raw → {} B packed; sent {} B, {} B to one at most; history {} KB",
        st.cut,
        st.raw,
        st.packed,
        st.sent,
        st.sent_most,
        g.br.clips.ring_bytes() / 1024
    );
    assert!(st.packed < st.raw);
}

#[test]
fn hidden_bots_have_no_moments_shown() {
    let (mut g, me, mate) = round("hide", 5531);
    let b = bots(&g);
    let at = g.p(me).unwrap().body.pos + vec3(320.0, 0.0, 0.0);
    g.pm(b[0]).unwrap().body.pos = at;
    g.kill(b[0], Some(me), GUN, false);
    run(&mut g, 2.0, &[]);
    for &v in &b[2..] {
        g.kill(v, Some(b[1]), GUN, false);
    }
    g.kill(me, Some(b[1]), GUN, false);
    run(&mut g, 0.5, &[]);
    let (s, _) = finish(&mut g, |g| g.kill(mate, Some(b[1]), GUN, false));
    assert!(s.hide_bots);
    assert!(s.moments.iter().all(|m| !m.bot), "{:?}", s.moments);
    assert!(s
        .moments
        .iter()
        .any(|m| m.kind == MomentKind::LongKill && m.who == me));
}
