//! The battle royale's report of a round: a player's numbers (kills, knock-downs,
//! assists, squadmates picked up and how many under fire, metres walked), the round's
//! moments (a kill from 300 m, the last of a squad, a pick-up under fire, the last shot),
//! and at the match's end its best player and awards, bots left out when the server hides
//! them (`bot_stats`).

use glam::{vec3, Vec3};
use toon_server::config::ServerConfig;
use toon_server::game::Game;
use toon_shared::consts::TICK_DT;
use toon_shared::interact::{Action, Kind};
use toon_shared::map::MapId;
use toon_shared::physics::Chute;
use toon_shared::protocol::{AwardKind, BrSummary, MatchSummary, MomentKind, C2S, S2C};
use toon_shared::weapons::{Cause, WeaponId};
use toon_shared::Mode;

const GUN: Cause = Cause::Weapon(WeaponId::Uar15);

/// A round on the island: the two of us in a squad of two, bots in theirs, everybody out
/// of the plane and hanging in the sky (nobody shoots there); `bot_stats` as given.
fn round(bot_stats: &str, port: u16) -> (Game, u8, u8) {
    let mut cfg = ServerConfig {
        ready_check: false,
        data_dir: std::env::temp_dir()
            .join(format!("tw-brr{port}"))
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

/// Everybody alive hanging still in the sky, 40 m apart (those in `keep` stay where they
/// are), unprotected, no bot doing anything.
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

/// The kinds of `who`'s moments this round.
fn moments_of(g: &Game, who: u8) -> Vec<MomentKind> {
    g.br.moments
        .iter()
        .filter(|m| m.who == who)
        .map(|m| m.kind)
        .collect()
}

fn report(g: &Game, id: u8) -> BrSummary {
    g.snapshot_for(id)
        .br
        .and_then(|b| b.summary)
        .expect("a report")
}

/// A bot of squad `squad`'s, alive.
fn bots_of(g: &Game, squad: u8) -> Vec<u8> {
    g.players
        .iter()
        .flatten()
        .filter(|p| p.is_bot() && p.squad == squad && p.alive)
        .map(|p| p.id)
        .collect()
}

#[test]
fn the_round_is_told_in_numbers_and_moments() {
    let (mut g, me, mate) = round("show", 5401);
    let ours = g.p(me).unwrap().squad;
    assert_eq!(g.p(mate).unwrap().squad, ours, "the two of us together");
    let squads: Vec<u8> = {
        let mut s: Vec<u8> = g
            .players
            .iter()
            .flatten()
            .filter(|p| p.is_bot())
            .map(|p| p.squad)
            .collect();
        s.sort();
        s.dedup();
        s
    };
    let (a, b) = (bots_of(&g, squads[0]), bots_of(&g, squads[1]));
    assert_eq!((a.len(), b.len()), (2, 2));

    // the squadmate hurts A0, we knock it down and finish it: a knock-down and a kill
    // for us, an assist for the squadmate
    g.damage(a[0], Some(mate), 30.0, GUN, false, Vec3::ZERO);
    g.damage(a[0], Some(me), 500.0, GUN, false, Vec3::ZERO);
    assert!(g.p(a[0]).unwrap().downed);
    // (a shield in a knocked-down player's hands takes most from the front)
    g.damage(a[0], Some(me), 2000.0, GUN, false, Vec3::ZERO);
    assert!(!g.p(a[0]).unwrap().alive);
    // A1, the last of its squad standing, knocked down: out at once, the squad wiped out
    g.damage(a[1], Some(me), 500.0, GUN, false, Vec3::ZERO);
    run(&mut g, 0.2, &[]);
    assert!(!g.p(a[1]).unwrap().alive);
    // B0 from 350 m: a long kill
    hang(&mut g, &[]);
    let at = g.p(me).unwrap().body.pos + vec3(350.0, 0.0, 0.0);
    g.pm(b[0]).unwrap().body.pos = at;
    g.damage(b[0], Some(me), 500.0, GUN, false, Vec3::ZERO);
    g.pm(b[0]).unwrap().body.pos = at;
    g.damage(b[0], Some(me), 2000.0, GUN, false, Vec3::ZERO);
    assert!(!g.p(b[0]).unwrap().alive);

    // the squadmate knocked down; we pick them up while B1 shoots at them: under fire
    let revive = |g: &mut Game| {
        g.handle(
            me,
            C2S::Interact {
                kind: Kind::Revive,
                id: mate as u16,
                action: Action::HoldStart,
            },
        );
    };
    // (the two of us side by side for it)
    let here = g.p(me).unwrap().body.pos;
    g.pm(mate).unwrap().body.pos = here + vec3(1.0, 0.0, 0.0);
    let us = [me, mate];
    // (and a moment so: a pick-up is checked against where the squadmate was a moment
    // ago, as the reviver's game showed them)
    run(&mut g, 0.5, &us);
    g.damage(mate, Some(b[1]), 500.0, GUN, false, Vec3::ZERO);
    assert!(g.p(mate).unwrap().downed);
    revive(&mut g);
    run(&mut g, 1.0, &us);
    g.damage(mate, Some(b[1]), 1.0, GUN, false, Vec3::ZERO);
    run(&mut g, 5.0, &us);
    assert!(!g.p(mate).unwrap().downed, "not picked up");
    // and again with nobody shooting
    g.damage(mate, Some(b[1]), 500.0, GUN, false, Vec3::ZERO);
    revive(&mut g);
    run(&mut g, 6.0, &us);
    assert!(!g.p(mate).unwrap().downed, "not picked up again");

    // we walk 30 m
    let start = g.p(me).unwrap().body.pos;
    for k in 1..=30 {
        hang(&mut g, &[me]);
        let p = g.pm(me).unwrap();
        p.body.pos = start + vec3(k as f32, 0.0, 0.0);
        tick(&mut g);
    }

    // we are out (the zone): our report
    g.kill(me, None, Cause::Zone, false);
    run(&mut g, 0.2, &[]);
    let r = report(&g, me);
    assert!(
        r.place == 0 && !r.over,
        "out, the squad still in: {}",
        r.place
    );
    let s = r.me;
    // (A1, the last of its squad standing, went out at once: a kill, no knock-down)
    assert_eq!((s.kills, s.knocks), (3, 2), "{s:?}");
    assert_eq!((s.revives, s.revives_under_fire), (2, 1), "{s:?}");
    assert!((s.longest - 350.0).abs() < 2.0, "{s:?}");
    assert!((25.0..=35.0).contains(&s.walked), "{s:?}");
    assert!(s.damage > 100.0 && s.survived > 1.0, "{s:?}");
    // the squadmate's assist
    assert_eq!(g.p(mate).unwrap().assists, 1);
    // our moments: the long kill, the squad wiped out, the pick-up under fire
    let mine = moments_of(&g, me);
    for k in [
        MomentKind::LongKill,
        MomentKind::SquadWipe,
        MomentKind::ReviveUnderFire,
    ] {
        assert!(mine.contains(&k), "no {k:?} in {mine:?}");
    }
    assert!(
        g.br.moments.iter().all(|m| m.kind != MomentKind::LastShot),
        "the round is not over"
    );

    // B1 finishes the squadmate: the round is over, its last shot told to everybody
    g.damage(mate, Some(b[1]), 500.0, GUN, false, Vec3::ZERO);
    run(&mut g, 0.5, &[]);
    assert!(!g.br.running, "not over");
    let r = report(&g, me);
    assert!(r.over && r.place > 1, "{}", r.place);
    let last =
        g.br.moments
            .iter()
            .find(|m| m.kind == MomentKind::LastShot)
            .expect("the last shot");
    assert_eq!((last.who, last.whom.as_str()), (b[1], "Напарник"));
}

/// Runs on until the match's summary comes (the round is over).
fn summary(g: &mut Game) -> MatchSummary {
    for _ in 0..(20.0 / TICK_DT) as usize {
        hang(g, &[]);
        g.tick(TICK_DT);
        g.shots.clear();
        for (_, m, _) in g.outbox.drain(..) {
            if let S2C::MatchSummary(s) = m {
                return s;
            }
        }
    }
    panic!("no summary");
}

/// The squads of bots, by squad, in order.
fn bot_squads(g: &Game) -> Vec<Vec<u8>> {
    let mut s: Vec<u8> = g
        .players
        .iter()
        .flatten()
        .filter(|p| p.is_bot())
        .map(|p| p.squad)
        .collect();
    s.sort();
    s.dedup();
    s.iter().map(|q| bots_of(g, *q)).collect()
}

/// The best player: kills, knocks, assists, damage, pick-ups and the squad's place (at
/// most two kills' worth) — the winners' medic is not the best when somebody out second
/// killed eight.
#[test]
fn the_best_player_is_not_always_the_winner() {
    let (mut g, me, mate) = round("show", 5441);
    let sq = bot_squads(&g);
    assert_eq!(sq.len(), 3);
    let (a, b, c) = (sq[0].clone(), sq[1].clone(), sq[2].clone());
    {
        let p = g.pm(a[0]).unwrap();
        p.kills = 8;
        p.br_dmg = 1400.0;
    }
    {
        let p = g.pm(b[0]).unwrap();
        p.kills = 2;
        p.br_dmg = 400.0;
        p.ms.revives = 3;
        p.ms.revives_under_fire = 1;
    }
    // (a minute in: lasting longest is worth an award from then)
    run(&mut g, 61.0, &[]);
    // out in turn: C, then A, then us (the round ends with nobody left to watch it): B,
    // still in, is first
    for id in c.iter().chain(a.iter()).chain([me].iter()) {
        g.kill(*id, None, Cause::Zone, false);
        run(&mut g, 0.1, &[]);
    }
    g.kill(mate, None, Cause::Zone, false);
    let s = summary(&mut g);
    let places = g.br_squad_places();
    assert_eq!(places.squads, 4);
    assert_eq!(
        [b[0], me, a[0], c[0]].map(|id| places.rank[&id]),
        [1, 2, 3, 4]
    );
    assert_eq!(places.bonus(b[0]), 200.0);
    assert_eq!(places.bonus(c[0]), 0.0);
    let sa = toon_server::br::mvp_score(g.p(a[0]).unwrap(), &places);
    let sb = toon_server::br::mvp_score(g.p(b[0]).unwrap(), &places);
    // 800 + 0.3·1400 + 200·1/3, and 200 + 0.3·400 + 3·60 + 40 + 200
    assert!(
        (sa - 1286.7).abs() < 0.5 && (sb - 740.0).abs() < 0.5,
        "{sa} {sb}"
    );
    let mvp = s.mvp.expect("a best player");
    assert_eq!(mvp.id, a[0]);
    assert_eq!((mvp.kills, mvp.damage, mvp.place), (8, 1400.0, 3));
    let award = |k: AwardKind| s.awards.iter().find(|w| w.kind == k).map(|w| w.id);
    assert_eq!(award(AwardKind::Kills), Some(a[0]));
    assert_eq!(award(AwardKind::Damage), Some(a[0]));
    assert_eq!(award(AwardKind::Revives), Some(b[0]));
    assert!(
        [Some(b[0]), Some(b[1])].contains(&award(AwardKind::Survived)),
        "the winners lasted longest: {:?}",
        s.awards
    );
    // (the table at the end: damage too)
    let row = g.scoreboard().into_iter().find(|r| r.id == a[0]).unwrap();
    assert_eq!(row.damage, 1400);
}

/// Bots hidden (`hide`, or `auto` with enough people): the best player and the awards go
/// to people only.
#[test]
fn hidden_bots_win_nothing() {
    for (mode, hidden) in [("show", false), ("hide", true)] {
        let (mut g, me, mate) = round(mode, if hidden { 5411 } else { 5421 });
        let sq = bot_squads(&g);
        g.pm(sq[0][0]).unwrap().kills = 5;
        g.pm(me).unwrap().kills = 1;
        g.pm(me).unwrap().br_dmg = 150.0;
        for id in sq[1].iter().chain(sq[2].iter()).chain([me].iter()) {
            g.kill(*id, None, Cause::Zone, false);
            run(&mut g, 0.1, &[]);
        }
        g.kill(mate, None, Cause::Zone, false);
        let s = summary(&mut g);
        assert_eq!(s.hide_bots, hidden);
        let mvp = s.mvp.expect("a best player").id;
        if hidden {
            assert_eq!(mvp, me);
            assert!(
                s.awards.iter().all(|w| [me, mate].contains(&w.id)),
                "{mode}"
            );
        } else {
            assert_eq!(mvp, sq[0][0]);
        }
    }
    // auto: hidden from `bot_stats_humans` people on
    let (mut g, _, _) = round("auto", 5431);
    assert!(!g.hide_bots(), "two people of eight");
    g.cfg.bot_stats_humans = 2;
    assert!(g.hide_bots());
}
