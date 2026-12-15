//! Headless match simulations: bots must actually fight, plant and win.

use toon_server::config::ServerConfig;
use toon_server::game::Game;
use toon_shared::consts::TICK_DT;
use toon_shared::map::MapId;
use toon_shared::protocol::{MatchState, C2S, S2C};
use toon_shared::weapons::DEFAULT_CLASSES;
use toon_shared::{Mode, Team};

fn setup(map: MapId, mode: Mode) -> (Game, u8) {
    let cfg = ServerConfig {
        // (tests start straight away: nobody presses «Ready»)
        ready_check: false,
        bots: 8,
        data_dir: std::env::temp_dir()
            .join("tw-test")
            .to_string_lossy()
            .into(),
        ..Default::default()
    };
    let mut g = Game::new(cfg);
    // deterministic bots (names, skill, decisions) so the simulation is reproducible
    g.rng = toon_shared::rng::Rng::new(1234);
    g.change_map(map, mode);
    // a passive human spectator-ish player on a team so the match starts
    let id = g
        .connect(
            "127.0.0.1:5000".parse().unwrap(),
            "Тестер",
            "",
            toon_shared::consts::PROTOCOL_VERSION,
        )
        .unwrap();
    g.handle(id, C2S::JoinTeam(Some(Team::Allies)));
    g.handle(id, C2S::SetLoadout(DEFAULT_CLASSES[0].1));
    (g, id)
}

struct Stats {
    kills: usize,
    plants: usize,
    round_ends: usize,
    match_end: bool,
}

fn run(g: &mut Game, secs: f32) -> Stats {
    let mut st = Stats {
        kills: 0,
        plants: 0,
        round_ends: 0,
        match_end: false,
    };
    let ticks = (secs / TICK_DT) as usize;
    for _ in 0..ticks {
        g.tick(TICK_DT);
        // the network layer would do this
        let _ = g.snapshot_for(0);
        g.shots.clear();
        for (_, m, _) in g.outbox.drain(..) {
            match m {
                S2C::Kill { .. } => st.kills += 1,
                S2C::BombEvent { text } if text.contains("заклав") => st.plants += 1,
                S2C::RoundEnd { .. } => st.round_ends += 1,
                S2C::MatchEnd { .. } => st.match_end = true,
                _ => {}
            }
        }
    }
    st
}

#[test]
fn tdm_bots_fight() {
    let (mut g, _) = setup(MapId::Depot, Mode::Tdm);
    let st = run(&mut g, 150.0);
    assert!(
        g.players.iter().flatten().filter(|p| p.is_bot()).count() >= 7,
        "bots should fill the server"
    );
    assert_ne!(g.state, MatchState::Warmup, "match should have started");
    assert!(st.kills >= 8, "only {} kills in 150s", st.kills);
    // bots that joined mid-match must spawn too
    for p in g.players.iter().flatten().filter(|p| p.is_bot()) {
        assert!(p.alive || p.deaths > 0, "{} never spawned", p.name);
    }
    assert!(g.scores[0] + g.scores[1] > 0);
}

#[test]
fn sab_bots_play_objective() {
    let (mut g, _) = setup(MapId::Depot, Mode::Sab);
    let st = run(&mut g, 900.0);
    println!(
        "kills={} plants={} rounds={} end={} scores={:?}",
        st.kills, st.plants, st.round_ends, st.match_end, g.scores
    );
    assert!(st.plants >= 1, "bots never planted the bomb");
    assert!(st.round_ends + st.match_end as usize >= 1);
}

#[test]
fn market_map_runs() {
    let (mut g, _) = setup(MapId::Market, Mode::Tdm);
    let st = run(&mut g, 120.0);
    assert!(st.kills >= 4, "only {} kills", st.kills);
}

#[test]
fn admin_commands() {
    let (mut g, _) = setup(MapId::Depot, Mode::Tdm);
    run(&mut g, 2.0);
    let out = toon_server::admin::exec(&mut g, "status");
    assert!(out.contains("Тестер"));
    let out = toon_server::admin::exec(&mut g, "map cargo sab");
    assert!(out.contains("Вантаж"), "{out}");
    assert_eq!(g.mode, Mode::Sab);
    let out = toon_server::admin::exec(&mut g, "set scorelimit 10");
    assert_eq!(out, "scorelimit = 10");
    assert_eq!(g.cfg.tdm.score_limit, 10);
    toon_server::admin::exec(&mut g, "kick Тестер погано");
    assert_eq!(g.kicked.len(), 1);
    assert!(toon_server::admin::exec(&mut g, "foo").contains("Невідома"));
}

#[test]
fn admin_tuning_applies_live_and_reaches_clients() {
    let (mut g, _) = setup(MapId::Depot, Mode::Tdm);
    g.outbox.clear();
    let out = toon_server::admin::exec(&mut g, "tune negev.rpm 900");
    assert_eq!(out, "weapons.negev.rpm = 900", "{out}");
    assert_eq!(
        g.tuning.weapon(toon_shared::weapons::WeaponId::Negev).rpm,
        900.0
    );
    assert!(g
        .outbox
        .iter()
        .any(|(_, m, _)| matches!(m, S2C::Tuning(t) if t.weapons["negev"].rpm == 900.0)));
    let out = toon_server::admin::exec(&mut g, "tune movement.sprint_speed 999");
    assert!(out.contains("обмежено"), "{out}");
    assert_eq!(g.tuning.movement.sprint_speed, 25.0);
    let out = toon_server::admin::exec(&mut g, "tune sprint_speed 8.5");
    assert_eq!(out, "movement.sprint_speed = 8.5");
    let out = toon_server::admin::exec(&mut g, "tune ksg.auto true");
    assert!(out.ends_with("true"), "{out}");
    assert!(toon_server::admin::exec(&mut g, "tune negev").contains("Вага"));
    assert!(toon_server::admin::exec(&mut g, "tune negev.nope 1").contains("Невідомий"));
    toon_server::admin::exec(&mut g, "tune reset all");
    assert_eq!(
        g.tuning.weapon(toon_shared::weapons::WeaponId::Negev).rpm,
        950.0
    );
    // persisted into the config section that `save` writes
    assert_eq!(g.cfg.tuning["weapons"]["negev"]["rpm"], 950.0);
    // bots by difficulty, and each bot's own spread
    let out = toon_server::admin::exec(&mut g, "tune bots.normal.reaction 0.55");
    assert_eq!(out, "bots.normal.reaction = 0.55", "{out}");
    assert_eq!(g.tuning.bots.normal.reaction, 0.55);
    let out = toon_server::admin::exec(&mut g, "tune bots.spread 0.1");
    assert_eq!(out, "bots.spread = 0.1", "{out}");
    assert!(toon_server::admin::exec(&mut g, "tune bots").contains("veteran:"));
    assert!(toon_server::admin::exec(&mut g, "tune bots.expert.reaction 1").contains("Невірний"));
    toon_server::admin::exec(&mut g, "tune reset bots");
    assert_eq!(g.tuning.bots, toon_shared::tuning::BotTuning::default());
}

/// Throws one grenade straight ahead (with the client's arc) and returns where it came to rest.
fn grenade_landing(g: &mut Game, id: u8) -> f32 {
    let start = g.p(id).unwrap().body.pos;
    let eye = g.p(id).unwrap().eye();
    let arc = g.tuning.grenade.throw_arc.to_radians();
    let dir = glam::vec3(arc.cos(), arc.sin(), 0.0);
    g.grenades.clear();
    if let Some(p) = g.pm(id) {
        p.grenades = 1;
        p.protected_until = 0.0;
    }
    g.throw_grenade(id, eye, dir, 0.0, false);
    assert_eq!(g.grenades.len(), 1, "grenade was not thrown");
    let mut last = start;
    while let Some(gr) = g.grenades.first() {
        last = gr.pos;
        g.tick(TICK_DT);
        g.outbox.clear();
    }
    (last - start).length()
}

#[test]
fn grenade_throw_range_is_tunable() {
    let (mut g, id) = setup(MapId::Depot, Mode::Tdm);
    toon_server::admin::exec(&mut g, "bots 0");
    // (the small fixed yard: its road is open ground)
    g.play_on(toon_shared::maps::test_yard(), Mode::Tdm);
    run(&mut g, 1.0);
    // stand at the west end of the road (z = 0) and throw east along it: ~38 m of open ground
    let place = |g: &mut Game| {
        if let Some(p) = g.pm(id) {
            p.body.pos = glam::vec3(-18.0, 0.0, 0.0);
            p.alive = true;
        }
    };
    place(&mut g);
    let normal = grenade_landing(&mut g, id);
    toon_server::admin::exec(&mut g, "tune grenade.throw_speed 26");
    place(&mut g);
    let far = grenade_landing(&mut g, id);
    toon_server::admin::exec(&mut g, "tune grenade.throw_speed 9");
    place(&mut g);
    let near = grenade_landing(&mut g, id);
    println!("grenade lands at: speed 9 → {near:.1} m, 17 → {normal:.1} m, 26 → {far:.1} m");
    assert!(near < normal && normal < far, "{near} {normal} {far}");
    assert!(toon_server::admin::exec(&mut g, "tune grenade").contains("дальність"));
}

#[test]
fn dropped_weapons_can_be_picked_up_and_scavenged() {
    use toon_shared::weapons::{Cause, WeaponId};
    let (mut g, me) = setup(MapId::Depot, Mode::Tdm);
    toon_server::admin::exec(&mut g, "bots 0");
    let other = g
        .connect(
            "127.0.0.1:5001".parse().unwrap(),
            "Другий",
            "",
            toon_shared::consts::PROTOCOL_VERSION,
        )
        .unwrap();
    g.handle(other, C2S::JoinTeam(Some(Team::Axis)));
    g.handle(other, C2S::SetLoadout(DEFAULT_CLASSES[0].1));
    run(&mut g, 1.0);
    // open floor for both, out of every box (5 m apart along x)
    let free = |g: &Game, p: glam::Vec3| {
        !g.world.boxes.iter().any(|b| {
            p.x > b.min.x - 0.6
                && p.x < b.max.x + 0.6
                && p.z > b.min.z - 0.6
                && p.z < b.max.z + 0.6
                && b.max.y > p.y + 0.2
                && b.min.y < p.y + 2.0
        })
    };
    let floor = |g: &Game, x: f32, z: f32| {
        let y = g
            .world
            .floor_below(glam::vec3(x, 2.0, z), 5.0)
            .unwrap_or(0.0);
        glam::vec3(x, y, z)
    };
    let spot = (-40..40)
        .flat_map(|i| (-40..40).map(move |k| (i as f32, k as f32)))
        .map(|(x, z)| floor(&g, x, z))
        .find(|p| {
            let q = floor(&g, p.x + 5.0, p.z);
            (q.y - p.y).abs() < 0.01 && free(&g, *p) && free(&g, q)
        })
        .expect("open floor on the Depot");
    for (id, x) in [(me, 0.0), (other, 5.0)] {
        let p = g.pm(id).unwrap();
        p.alive = true;
        p.body.pos = spot + glam::vec3(x, 0.0, 0.0);
    }
    // the other player carries an LMG and dies: it lands on the floor
    g.pm(other).unwrap().weapons[0].id = WeaponId::Negev;
    g.pm(other).unwrap().slot = 0;
    g.kill(other, Some(me), Cause::Weapon(WeaponId::Uar15), false);
    assert_eq!(g.pickups.len(), 1);
    let pk = g.pickups[0];
    assert_eq!(pk.w.id, WeaponId::Negev);
    assert!(g.lying_near(me).iter().any(|e| matches!(
        e,
        toon_shared::protocol::EntSnap::Weapon {
            weapon: WeaponId::Negev,
            ..
        }
    )));

    // too far away: nothing happens
    let mine = g.p(me).unwrap().weapon().id;
    g.handle(me, C2S::tap(toon_shared::interact::Kind::Weapon, pk.id));
    assert_eq!(g.p(me).unwrap().weapon().id, mine);

    // next to it: swap, and our old gun is dropped in its place
    g.pm(me).unwrap().body.pos = pk.pos + glam::vec3(0.8, 0.0, 0.0);
    g.handle(me, C2S::tap(toon_shared::interact::Kind::Weapon, pk.id));
    assert_eq!(g.p(me).unwrap().weapon().id, WeaponId::Negev);
    assert_eq!(g.snapshot_for(me).me.weapons[0], WeaponId::Negev);
    assert_eq!(g.pickups.len(), 1);
    assert_eq!(g.pickups[0].w.id, mine);

    // walking over a gun we already carry takes its ammo
    g.pm(me).unwrap().weapons[0].reserve = 0;
    let ammo = g.pickups[0].w.mag + g.pickups[0].w.reserve;
    g.pickups[0].w.id = WeaponId::Negev;
    g.pm(me).unwrap().body.pos = g.pickups[0].pos;
    g.tick(TICK_DT);
    assert_eq!(g.p(me).unwrap().weapons[0].reserve, ammo);
    assert!(g.pickups.is_empty(), "an emptied gun disappears");
}

#[test]
fn either_team_can_pick_up_a_dropped_bomb() {
    let (mut g, me) = setup(MapId::Depot, Mode::Sab);
    toon_server::admin::exec(&mut g, "bots 0");
    let other = g
        .connect(
            "127.0.0.1:5001".parse().unwrap(),
            "Другий",
            "",
            toon_shared::consts::PROTOCOL_VERSION,
        )
        .unwrap();
    g.handle(other, C2S::JoinTeam(Some(Team::Axis)));
    g.handle(other, C2S::SetLoadout(DEFAULT_CLASSES[0].1));
    // wait for the round to start
    for _ in 0..600 {
        run(&mut g, 0.5);
        if g.state == MatchState::Playing {
            break;
        }
    }
    assert_eq!(g.state, MatchState::Playing);
    // the bomb was carried by the other team and dropped
    g.sab.carrier = None;
    g.sab.owner = Some(Team::Axis);
    g.sab.dropped_since = g.time;
    let p = g.pm(me).unwrap();
    p.alive = true;
    let at = p.body.pos;
    g.sab.pos = at;
    run(&mut g, 0.2);
    assert_eq!(
        g.sab.carrier,
        Some(me),
        "an allied player picks up the axis bomb"
    );
    assert_eq!(g.sab.owner, Some(Team::Allies));
}

#[test]
fn smoke_grenade_makes_a_cloud_that_fades() {
    use toon_shared::consts::{SMOKE_FUSE, SMOKE_TIME};
    let (mut g, me) = setup(MapId::Depot, Mode::Tdm);
    toon_server::admin::exec(&mut g, "bots 0");
    run(&mut g, 1.0);
    let p = g.pm(me).unwrap();
    p.alive = true;
    p.protected_until = 0.0;
    assert_eq!(p.smokes, 1, "one smoke per life");
    let frags = p.grenades;
    let eye = p.eye();
    let throw = C2S::Grenade {
        origin: eye.to_array(),
        dir: [0.0, 0.3, -1.0],
        cook: 0.0,
        nade: toon_shared::weapons::Nade::Smoke,
    };
    g.handle(me, throw.clone());
    g.handle(me, throw);
    assert_eq!(g.grenades.len(), 1, "only one smoke to throw");
    assert_eq!(g.pm(me).unwrap().grenades, frags, "frags are untouched");
    run(&mut g, SMOKE_FUSE + 0.5);
    assert!(g.grenades.is_empty());
    assert_eq!(g.smokes.len(), 1, "the cloud popped");
    run(&mut g, 2.5);
    let clouds = g.smoke_clouds();
    assert!(clouds[0].1 > 4.0, "the cloud has grown: {}", clouds[0].1);
    // it hides what is behind it
    let c = clouds[0].0;
    let a = c + glam::vec3(-12.0, 0.2, 0.0);
    let b = c + glam::vec3(12.0, 0.2, 0.0);
    assert!(toon_shared::ray::smoke_blocks(a, b, &clouds));
    run(&mut g, SMOKE_TIME);
    assert!(g.smokes.is_empty(), "the cloud is gone");
}

#[test]
fn respawns_are_spread_out_and_away_from_enemies() {
    use toon_shared::weapons::Cause;
    for map in [MapId::Wreck, MapId::Site, MapId::Depot] {
        let (mut g, me) = setup(map, Mode::Tdm);
        toon_server::admin::exec(&mut g, "bots 0");
        let other = g
            .connect(
                "127.0.0.1:5001".parse().unwrap(),
                "Другий",
                "",
                toon_shared::consts::PROTOCOL_VERSION,
            )
            .unwrap();
        g.handle(other, C2S::JoinTeam(Some(Team::Axis)));
        g.handle(other, C2S::SetLoadout(DEFAULT_CLASSES[0].1));
        for _ in 0..600 {
            run(&mut g, 0.5);
            if g.state == MatchState::Playing {
                break;
            }
        }
        assert_eq!(g.state, MatchState::Playing);
        // the enemy stands in the middle of the map
        let c = g.map.center();
        let enemy = glam::vec3(c.x, 0.0, c.y);
        let mut spots: Vec<glam::Vec3> = Vec::new();
        for _ in 0..8 {
            g.pm(other).unwrap().body.pos = enemy;
            g.kill(me, Some(other), Cause::World, false);
            for _ in 0..200 {
                run(&mut g, 0.1);
                g.pm(other).unwrap().body.pos = enemy;
                if g.p(me).unwrap().alive {
                    break;
                }
            }
            let p = g.p(me).unwrap();
            assert!(p.alive, "{map:?}: respawned");
            let at = p.body.pos;
            assert!(
                at.distance(enemy) > 12.0,
                "{map:?}: spawned next to the enemy at {at}"
            );
            assert!(at.y < 0.7, "{map:?}: spawned up high at {at}");
            spots.push(at);
        }
        let mut distinct: Vec<glam::Vec3> = Vec::new();
        for s in &spots {
            if distinct.iter().all(|d| d.distance(*s) > 3.0) {
                distinct.push(*s);
            }
        }
        println!(
            "{map:?}: {} distinct spawns of 8: {spots:?}",
            distinct.len()
        );
        assert!(
            distinct.len() >= 4,
            "{map:?}: spawns should vary, got {}",
            distinct.len()
        );
    }
}

/// A full team deathmatch on a small map starts again and again: nobody ever appears
/// inside somebody else (teams outnumber their base spawn points).
#[test]
fn nobody_spawns_inside_another_player() {
    let cfg = ServerConfig {
        ready_check: false,
        bots: 18,
        max_players: 18,
        data_dir: std::env::temp_dir()
            .join("tw-spawn")
            .to_string_lossy()
            .into(),
        ..Default::default()
    };
    let mut g = Game::new(cfg);
    g.rng = toon_shared::rng::Rng::new(77);
    for map in [MapId::Depot, MapId::Wreck, MapId::Cargo] {
        g.change_map(map, Mode::Tdm);
        // (the bots come in over the first ticks)
        for _ in 0..120 {
            g.tick(TICK_DT);
        }
        for _ in 0..3 {
            g.start_match();
            let alive: Vec<_> = g
                .players
                .iter()
                .flatten()
                .filter(|p| p.alive)
                .map(|p| (p.name.clone(), p.body.pos))
                .collect();
            assert!(alive.len() >= 16, "{} alive", alive.len());
            for (i, a) in alive.iter().enumerate() {
                for b in &alive[i + 1..] {
                    let flat = glam::vec2(a.1.x - b.1.x, a.1.z - b.1.z).length();
                    assert!(
                        flat > 0.9 || (a.1.y - b.1.y).abs() > 2.0,
                        "{map:?}: {} and {} spawned {flat:.2} m apart",
                        a.0,
                        b.0
                    );
                }
            }
            for _ in 0..30 {
                g.tick(TICK_DT);
                g.outbox.clear();
                g.shots.clear();
            }
        }
    }
}

/// Bots run out of breath like players: none sprints longer at a stretch than a player's
/// sprint lasts, and each gets it back slowly.
#[test]
fn bots_get_tired_sprinting() {
    let (mut g, _) = setup(MapId::Island, Mode::Tdm);
    let most = g.tuning.movement.sprint_time;
    let mut run_for: std::collections::HashMap<u8, f32> = Default::default();
    let mut longest = 0.0f32;
    let mut sprinted = 0.0f32;
    for _ in 0..(60.0 / TICK_DT) as usize {
        g.tick(TICK_DT);
        g.outbox.clear();
        g.shots.clear();
        for p in g.players.iter().flatten().filter(|p| p.is_bot() && p.alive) {
            let r = run_for.entry(p.id).or_default();
            if p.flags & toon_shared::protocol::flags::SPRINT != 0 {
                *r += TICK_DT;
                sprinted += TICK_DT;
                longest = longest.max(*r);
            } else {
                *r = 0.0;
            }
        }
    }
    println!("longest sprint {longest:.1} s, {sprinted:.0} s of sprint in all");
    assert!(sprinted > 5.0, "the bots never sprinted");
    assert!(
        longest <= most * 2.0 + 0.2,
        "a bot sprinted {longest} s without a break"
    );
}

#[test]
fn the_loadout_picks_what_g_and_q_throw() {
    use toon_shared::weapons::{Lethal, Tactical};
    let (mut g, a) = setup(MapId::Depot, Mode::Tdm);
    g.handle(
        a,
        C2S::SetLoadout(toon_shared::weapons::Loadout {
            lethal: Lethal::Molotov,
            tactical: Tactical::Flash,
            ..DEFAULT_CLASSES[0].1
        }),
    );
    for _ in 0..(20.0 / TICK_DT) as usize {
        g.tick(TICK_DT);
        g.outbox.clear();
        if g.state == MatchState::Playing && g.p(a).is_some_and(|p| p.alive) {
            break;
        }
    }
    g.grenades.clear();
    assert_eq!(g.p(a).unwrap().grenades, 1, "one molotov");
    assert_eq!(g.p(a).unwrap().smokes, 2, "two flashbangs");
    {
        let p = g.pm(a).unwrap();
        p.protected_until = 0.0;
    }
    let eye = g.p(a).unwrap().eye();
    // (a frag or a smoke is not this life's to throw)
    use toon_shared::weapons::Nade;
    for nade in [Nade::Frag, Nade::Smoke, Nade::Molotov, Nade::Flash] {
        g.handle(
            a,
            C2S::Grenade {
                origin: eye.to_array(),
                dir: [0.3, -1.0, 0.0],
                cook: 0.0,
                nade,
            },
        );
    }
    let kinds: Vec<u8> = g.grenades.iter().map(|n| n.kind).collect();
    assert_eq!(
        kinds,
        vec![
            toon_shared::inventory::THROW_MOLOTOV,
            toon_shared::inventory::THROW_FLASH
        ]
    );
    assert!(g.grenades.iter().all(|n| !n.smoke));
}

#[test]
fn a_match_ends_with_its_best_players() {
    let (mut g, _) = setup(MapId::Depot, Mode::Tdm);
    g.cfg.tdm.score_limit = 4;
    g.cfg.postmatch_time = 25.0;
    let mut summary = None;
    for _ in 0..(240.0 / TICK_DT) as usize {
        g.tick(TICK_DT);
        let _ = g.snapshot_for(0);
        g.shots.clear();
        for (_, m, _) in g.outbox.drain(..) {
            if let S2C::MatchSummary(s) = m {
                summary = Some(s);
            }
        }
        if summary.is_some() {
            break;
        }
    }
    let s = summary.expect("the match ended with a summary");
    assert_eq!(g.state, MatchState::PostMatch);
    assert!((g.time_left() - 25.0).abs() < 0.2, "{}", g.time_left());
    assert_eq!(s.secs, 25.0);
    let mvp = s.mvp.expect("somebody played best");
    assert!(mvp.kills > 0 || mvp.score > 0);
    assert!(!s.awards.is_empty() && s.awards.len() <= 9);
    let kills = s
        .awards
        .iter()
        .find(|a| a.kind == toon_shared::protocol::AwardKind::Kills)
        .expect("most kills");
    assert!(kills.value >= 1.0);
    // nobody holds more than two while others earned something
    let mut per: std::collections::HashMap<u8, usize> = Default::default();
    for a in &s.awards {
        *per.entry(a.id).or_default() += 1;
    }
    assert!(per.len() > 1 || s.awards.len() <= 2, "{:?}", per);
    assert_eq!((s.next_map, s.next_mode), g.peek_next());
}

/// `bot_stats`: "auto" shows bots while fewer than `bot_stats_humans` people play;
/// "hide" leaves them out of the best player and the awards (the scoreboard keeps them).
#[test]
fn hidden_bots_win_no_awards() {
    let end = |bot_stats: &str| {
        let (mut g, me) = setup(MapId::Depot, Mode::Tdm);
        g.cfg.tdm.score_limit = 4;
        g.cfg.bot_stats = bot_stats.into();
        for _ in 0..(240.0 / TICK_DT) as usize {
            g.tick(TICK_DT);
            let _ = g.snapshot_for(0);
            g.shots.clear();
            for (_, m, _) in g.outbox.drain(..) {
                if let S2C::MatchSummary(s) = m {
                    return (s, me);
                }
            }
        }
        panic!("the match did not end");
    };
    let (shown, _) = end("auto");
    assert!(!shown.hide_bots, "one person of the 8 needed");
    assert!(shown.mvp.is_some() && !shown.awards.is_empty());
    let (hidden, me) = end("hide");
    assert!(hidden.hide_bots);
    // (the one person here only watches: nobody is left to name)
    assert!(hidden.mvp.as_ref().is_none_or(|m| m.id == me));
    assert!(
        hidden.awards.iter().all(|a| a.id == me),
        "{:?}",
        hidden.awards
    );
}

#[test]
fn joining_between_matches_plays_the_next_one() {
    let (mut g, _) = setup(MapId::Depot, Mode::Tdm);
    g.cfg.tdm.score_limit = 3;
    for _ in 0..(240.0 / TICK_DT) as usize {
        g.tick(TICK_DT);
        g.outbox.clear();
        g.shots.clear();
        if g.state == MatchState::PostMatch {
            break;
        }
    }
    assert_eq!(g.state, MatchState::PostMatch);
    // somebody comes in now, picks a side and a loadout
    let id = g
        .connect(
            "127.0.0.1:5077".parse().unwrap(),
            "Пізній",
            "",
            toon_shared::consts::PROTOCOL_VERSION,
        )
        .unwrap();
    g.handle(id, C2S::JoinTeam(Some(Team::Axis)));
    g.handle(id, C2S::SetLoadout(DEFAULT_CLASSES[0].1));
    let mut alive_at = None;
    for _ in 0..(60.0 / TICK_DT) as usize {
        g.tick(TICK_DT);
        g.outbox.clear();
        g.shots.clear();
        if g.p(id).is_some_and(|p| p.alive) {
            alive_at = Some(g.state);
            break;
        }
    }
    assert!(
        alive_at.is_some(),
        "still watching, state {:?}, team {:?}",
        g.state,
        g.p(id).map(|p| p.team)
    );
}

#[test]
fn the_bomb_is_planted_by_holding_the_key() {
    use toon_shared::interact::{Action, Kind};
    let (mut g, me) = setup(MapId::Depot, Mode::Sab);
    toon_server::admin::exec(&mut g, "bots 0");
    let other = g
        .connect(
            "127.0.0.1:5001".parse().unwrap(),
            "Другий",
            "",
            toon_shared::consts::PROTOCOL_VERSION,
        )
        .unwrap();
    g.handle(other, C2S::JoinTeam(Some(Team::Axis)));
    g.handle(other, C2S::SetLoadout(DEFAULT_CLASSES[0].1));
    for _ in 0..600 {
        run(&mut g, 0.5);
        if g.state == MatchState::Playing {
            break;
        }
    }
    assert_eq!(g.state, MatchState::Playing);
    // we carry the bomb and stand on the enemy's site
    let site = Team::Axis;
    let at = g.map.sites[site.index()];
    let stand = |g: &mut Game| {
        let p = g.pm(me).unwrap();
        p.alive = true;
        p.body.pos = at;
        p.body.vel = glam::Vec3::ZERO;
        g.sab.carrier = Some(me);
        g.sab.owner = Some(Team::Allies);
    };
    stand(&mut g);
    // the bare use key (the old way) plants nothing
    g.pm(me).unwrap().flags = toon_shared::protocol::flags::USE;
    for _ in 0..30 {
        stand(&mut g);
        run(&mut g, 0.1);
    }
    assert_eq!(g.sab.planted_at, None, "planted by the bare use key");
    g.pm(me).unwrap().flags = 0;
    // held: planted after the plant time
    g.handle(
        me,
        C2S::Interact {
            kind: Kind::BombSite { defuse: false },
            id: site.index() as u16,
            action: Action::HoldStart,
        },
    );
    let secs = g.cfg.sab.plant_time + 0.5;
    for _ in 0..(secs / 0.1) as usize {
        if g.sab.planted_at.is_some() {
            break;
        }
        stand(&mut g);
        run(&mut g, 0.1);
    }
    assert_eq!(g.sab.planted_at, Some(site));
    assert_eq!(g.p(me).unwrap().hold, None);
}

#[test]
fn give_bomb_here_gives_it_to_the_caller() {
    let (mut g, me) = setup(MapId::Depot, Mode::Sab);
    g.pm(me).unwrap().alive = true;
    let reply = toon_server::admin::exec_as(&mut g, Some(me), "give bomb");
    assert_eq!(g.sab.carrier, Some(me), "{reply}");
    assert!(toon_server::admin::exec_as(&mut g, None, "give bomb here").contains("лише з гри"));
}

#[test]
fn testing_commands_plant_bring_and_passive_bots() {
    use toon_server::admin::exec_as;
    let (mut g, me) = setup(MapId::Depot, Mode::Sab);
    for _ in 0..600 {
        run(&mut g, 0.5);
        if g.state == MatchState::Playing {
            break;
        }
    }
    g.pm(me).unwrap().alive = true;
    // planted on the nearest site
    let reply = exec_as(&mut g, Some(me), "plant here");
    let site = g.sab.planted_at.expect(&reply);
    assert_eq!(g.sab.pos, g.map.sites[site.index()]);
    // a bot brought 3 m in front of us
    let bot = g.players.iter().flatten().find(|p| p.is_bot()).unwrap().id;
    exec_as(&mut g, Some(me), &format!("bring {bot} 3"));
    let (a, b) = (g.p(me).unwrap().body.pos, g.p(bot).unwrap().body.pos);
    assert!((glam::vec2(a.x, a.z) - glam::vec2(b.x, b.z)).length() < 3.2);
    // passive bots: a minute of a match and not one shot
    assert!(exec_as(&mut g, None, "bots passive on").contains("не стріляють"));
    let mut shots = 0;
    for _ in 0..(60.0 / TICK_DT) as usize {
        g.tick(TICK_DT);
        shots += g.shots.len();
        g.shots.clear();
        g.outbox.clear();
    }
    assert_eq!(shots, 0, "passive bots shot");
    exec_as(&mut g, None, "bots passive off");
    assert!(!g.bots_passive);
}
