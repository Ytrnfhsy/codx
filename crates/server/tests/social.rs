//! The squad lobby (who lands with whom) and pings (pointing things out to our side).

use glam::vec3;
use toon_server::config::ServerConfig;
use toon_server::game::Game;
use toon_shared::consts::TICK_DT;
use toon_shared::map::MapId;
use toon_shared::protocol::{MarkAt, PingWhat, C2S};
use toon_shared::{Mode, Team};

fn join(g: &mut Game, port: u16, name: &str, team: Option<Team>) -> u8 {
    let id = g
        .connect(
            format!("127.0.0.1:{port}").parse().unwrap(),
            name,
            "",
            toon_shared::consts::PROTOCOL_VERSION,
        )
        .unwrap();
    g.handle(id, C2S::JoinTeam(team));
    id
}

#[test]
fn friends_from_the_main_lobby_land_in_one_squad() {
    let mut cfg = ServerConfig {
        ready_check: false,
        data_dir: std::env::temp_dir()
            .join("tw-lobby")
            .to_string_lossy()
            .into(),
        ..Default::default()
    };
    cfg.br.squad = 2;
    cfg.br.bots = 3;
    cfg.br.warmup = 2.0;
    let mut g = Game::new(cfg);
    g.change_map(MapId::Island, Mode::Br);
    // they came in this order: by the order alone 0+1 and 2+3 would be together
    let ids: Vec<u8> = (0..4)
        .map(|k| join(&mut g, 5700 + k, &format!("Гравець{k}"), None))
        .collect();
    // 0 and 3 came as a squad from the main lobby
    for k in [0, 3] {
        g.handle(
            ids[k],
            C2S::Squad {
                tag: 7,
                size: 2,
                fill: true,
            },
        );
    }
    let party = |g: &Game, k: usize| g.players[ids[k] as usize].as_ref().unwrap().party;
    assert!(party(&g, 0) != 0 && party(&g, 0) == party(&g, 3));
    // the round
    for _ in 0..(12.0 / TICK_DT) as usize {
        g.tick(TICK_DT);
        if g.br.running {
            break;
        }
    }
    assert!(g.br.running, "the round did not start");
    let squad = |k: usize| g.players[ids[k] as usize].as_ref().unwrap().squad;
    assert!(
        squad(0) != 0 && squad(0) == squad(3),
        "the friends were split"
    );
    assert_ne!(squad(0), squad(1));
    // the two left over play together (the gaps are filled by players first)
    assert!(
        squad(1) != 0 && squad(1) == squad(2),
        "{} {}",
        squad(1),
        squad(2)
    );
    // the squad is kept for the next match
    assert_ne!(party(&g, 0), 0);
}

#[test]
fn pings_go_to_our_side_only() {
    let cfg = ServerConfig {
        ready_check: false,
        bots: 0,
        data_dir: std::env::temp_dir()
            .join("tw-pings")
            .to_string_lossy()
            .into(),
        ..Default::default()
    };
    let mut g = Game::new(cfg);
    g.play_on(toon_shared::maps::test_yard(), Mode::Tdm);
    let me = join(&mut g, 5711, "Я", Some(Team::Allies));
    let mate = join(&mut g, 5712, "Друг", Some(Team::Allies));
    let foe = join(&mut g, 5713, "Ворог", Some(Team::Axis));
    for _ in 0..10 {
        g.tick(TICK_DT);
    }
    for (id, x, z, team) in [
        (me, 6.0, -12.0, Team::Allies),
        (mate, 8.0, -12.0, Team::Allies),
        (foe, 6.0, 0.0, Team::Axis),
    ] {
        let p = g.pm(id).unwrap();
        p.team = team;
        p.alive = true;
        p.body.pos = vec3(x, 0.0, z);
        p.last_shot = -100.0;
    }
    for _ in 0..8 {
        g.tick(TICK_DT);
    }
    g.handle(
        me,
        C2S::Mark(MarkAt::Spot {
            pos: [0.0, 0.0, -5.0],
            danger: false,
        }),
    );
    g.tick(TICK_DT);
    let has = |g: &Game, id: u8, w: PingWhat| g.snapshot_for(id).pings.iter().any(|p| p.what == w);
    assert!(has(&g, me, PingWhat::Spot) && has(&g, mate, PingWhat::Spot));
    assert!(!has(&g, foe, PingWhat::Spot), "the enemy saw our ping");
    // the enemy in plain sight
    for _ in 0..8 {
        g.tick(TICK_DT);
    }
    g.handle(me, C2S::Mark(MarkAt::Enemy(foe)));
    g.tick(TICK_DT);
    assert!(
        has(&g, mate, PingWhat::Enemy),
        "the spotted enemy was not shown"
    );
    // a place far off the map, or nonsense, is not a ping
    for _ in 0..8 {
        g.tick(TICK_DT);
    }
    g.handle(
        me,
        C2S::Mark(MarkAt::Spot {
            pos: [f32::NAN, 0.0, 0.0],
            danger: false,
        }),
    );
    g.handle(me, C2S::Mark(MarkAt::Thing(60000)));
    assert!(g.pings.len() <= 2, "{:?}", g.pings);
    // one thing in a death box: shown to the side, gone once it is taken
    g.br.boxes.push(toon_server::boxes::DeathBox {
        id: 9000,
        owner: foe,
        name: "Ворог".into(),
        pos: vec3(7.0, 0.0, -11.0),
        items: vec![
            (toon_shared::protocol::LootKind::Bandages, 2),
            (toon_shared::protocol::LootKind::Medkit, 1),
        ],
        guns: Vec::new(),
        born: 0.0,
    });
    for _ in 0..8 {
        g.tick(TICK_DT);
    }
    g.handle(me, C2S::Mark(MarkAt::BoxItem(9000, 1)));
    g.tick(TICK_DT);
    let medkit = PingWhat::Loot(toon_shared::protocol::LootKind::Medkit, 1);
    assert!(
        has(&g, mate, medkit),
        "the medkit in the box was not pinged"
    );
    // «I need that» from the squadmate (and the pinger cannot claim their own)
    let pid = g.pings.iter().find(|p| p.what == medkit).unwrap().id;
    g.handle(me, C2S::Mark(MarkAt::Claim(pid)));
    for _ in 0..8 {
        g.tick(TICK_DT);
    }
    g.handle(mate, C2S::Mark(MarkAt::Claim(pid)));
    g.tick(TICK_DT);
    let claimed = |g: &Game| {
        g.snapshot_for(me)
            .pings
            .iter()
            .find(|p| p.id == pid)
            .and_then(|p| p.claimed)
    };
    assert_eq!(
        claimed(&g),
        Some(mate),
        "the claim did not reach the pinger"
    );
    for _ in 0..8 {
        g.tick(TICK_DT);
    }
    g.handle(foe, C2S::Mark(MarkAt::Claim(pid)));
    g.tick(TICK_DT);
    assert_eq!(claimed(&g), Some(mate), "an enemy claimed our ping");
    g.br.boxes[0].items.remove(1);
    g.tick(TICK_DT);
    assert!(
        !has(&g, mate, medkit),
        "the ping stayed after the medkit was taken"
    );
    // a ping runs out
    for _ in 0..(30.0 / TICK_DT) as usize {
        g.tick(TICK_DT);
    }
    assert!(!has(&g, mate, PingWhat::Spot), "the ping stayed for good");
}

#[test]
fn the_battle_royale_warms_up_on_the_island() {
    let mut cfg = ServerConfig {
        ready_check: true,
        data_dir: std::env::temp_dir()
            .join("tw-lobby2")
            .to_string_lossy()
            .into(),
        ..Default::default()
    };
    cfg.br.bots = 3;
    cfg.br.warmup = 6.0;
    let mut g = Game::new(cfg);
    g.change_map(MapId::Island, Mode::Br);
    let a = join(&mut g, 5721, "А", None);
    let b = join(&mut g, 5722, "Б", None);
    for _ in 0..(1.0 / TICK_DT) as usize {
        g.tick(TICK_DT);
    }
    // on the island with a pistol, the plane counted down (nobody presses «Ready»)
    let p = g.p(a).unwrap();
    assert!(p.alive, "not on the island in the warm-up");
    assert_eq!(p.weapons[0].id, toon_shared::weapons::WeaponId::Fort17);
    assert!(p.is_empty(1) && !p.is_empty(0));
    let left = g.time_left();
    assert!((4.0..=5.5).contains(&left), "{left}");
    assert!(g.snapshot_for(a).ready.is_none());
    // a death in the warm-up: back at once, and it counts for nothing
    g.kill(
        a,
        Some(b),
        toon_shared::weapons::Cause::Weapon(toon_shared::weapons::WeaponId::Fort17),
        false,
    );
    let wall = g.map.center();
    g.explode(
        vec3(wall.x, 1.0, wall.y),
        6.0,
        0.0,
        Some(b),
        toon_shared::weapons::Cause::World,
        true,
    );
    for _ in 0..(0.7 / TICK_DT) as usize {
        g.tick(TICK_DT);
    }
    assert!(
        g.p(a).unwrap().alive,
        "not back after a death in the warm-up"
    );
    assert!(g.pickups.is_empty(), "the warm-up left guns about");
    let key = g.p(b).unwrap().stats_key();
    assert_eq!(
        g.registry.fight(&key).kills,
        0,
        "a warm-up kill went in the records"
    );
    // the plane: the island as new, everybody's numbers from nought
    for _ in 0..(15.0 / TICK_DT) as usize {
        g.tick(TICK_DT);
        if g.br.running {
            break;
        }
    }
    assert!(g.br.running, "the match did not start");
    assert!(g.wreck.log.is_empty(), "the warm-up's damage stayed");
    for id in [a, b] {
        let p = g.p(id).unwrap();
        assert!(p.in_plane && !p.alive);
        assert_eq!((p.kills, p.deaths), (0, 0));
    }
    // one goes back to the lobby: out of the round, waiting for the next match
    g.handle(a, C2S::ToLobby);
    let p = g.p(a).unwrap();
    assert!(!p.alive && !p.in_plane && p.lobby_wait);
}

#[test]
fn a_squad_from_the_main_lobby_stays_together() {
    // the battle royale: one squad
    let mut cfg = ServerConfig {
        ready_check: true,
        data_dir: std::env::temp_dir().join("tw-tag").to_string_lossy().into(),
        ..Default::default()
    };
    cfg.br.squad = 2;
    let mut g = Game::new(cfg.clone());
    g.change_map(MapId::Island, Mode::Br);
    let a = g
        .connect(
            "127.0.0.1:5731".parse().unwrap(),
            "А",
            "",
            toon_shared::consts::PROTOCOL_VERSION,
        )
        .unwrap();
    let x = join(&mut g, 5732, "Чужий", None);
    let b = g
        .connect(
            "127.0.0.1:5733".parse().unwrap(),
            "Б",
            "",
            toon_shared::consts::PROTOCOL_VERSION,
        )
        .unwrap();
    for id in [a, b] {
        g.handle(id, C2S::PartyTag(77));
        g.handle(id, C2S::JoinTeam(None));
    }
    let party = |g: &Game, id: u8| g.p(id).unwrap().party;
    assert!(party(&g, a) != 0 && party(&g, a) == party(&g, b));
    assert_ne!(party(&g, x), party(&g, a));
    // a team mode: the same team, whatever the balance says
    let mut g = Game::new(cfg);
    g.play_on(toon_shared::maps::test_yard(), Mode::Tdm);
    let ids: Vec<u8> = (0..4)
        .map(|k| {
            let id = g
                .connect(
                    format!("127.0.0.1:{}", 5740 + k).parse().unwrap(),
                    &format!("П{k}"),
                    "",
                    toon_shared::consts::PROTOCOL_VERSION,
                )
                .unwrap();
            if k % 2 == 1 {
                g.handle(id, C2S::PartyTag(5));
            }
            g.handle(id, C2S::JoinTeam(None));
            id
        })
        .collect();
    let team = |id: u8| g.p(id).unwrap().team;
    assert_eq!(
        team(ids[1]),
        team(ids[3]),
        "the squad was split between the teams"
    );
}

#[test]
fn places_are_kept_for_a_squad_on_its_way() {
    let mut cfg = ServerConfig {
        ready_check: false,
        min_players: 1,
        data_dir: std::env::temp_dir()
            .join("tw-seat-hold")
            .to_string_lossy()
            .into(),
        ..Default::default()
    };
    cfg.br.squad = 3;
    cfg.br.bots = 0;
    cfg.br.max_players = 3;
    let mut g = Game::new(cfg);
    g.change_map(MapId::Island, Mode::Br);
    let v = toon_shared::consts::PROTOCOL_VERSION;
    let game = toon_shared::consts::GAME_VERSION;
    let uk = toon_shared::lang::Lang::Uk;
    let come = |g: &mut Game, port: u16, tag: u64| {
        let addr = format!("127.0.0.1:{port}").parse().unwrap();
        let id = g.connect_squad(addr, "П", "", v, game, uk, tag)?;
        if tag != 0 {
            // (as the network does: the squad was told before `Hello`)
            g.on_squad(id, tag, 3, false);
        }
        g.handle(id, C2S::JoinTeam(None));
        Ok::<u8, String>(id)
    };
    // the first of a squad of three: two places kept
    let a = come(&mut g, 5801, 9).unwrap();
    assert_eq!(g.held_seats(0), 2);
    assert!(
        come(&mut g, 5802, 0).is_err(),
        "a stranger took a kept place"
    );
    // the second takes one of them
    let b = come(&mut g, 5803, 9).unwrap();
    assert_eq!(g.held_seats(0), 1);
    // the battle royale waits for the third...
    for _ in 0..(20.0 / TICK_DT) as usize {
        g.tick(TICK_DT);
    }
    assert_eq!(g.state, toon_shared::protocol::MatchState::Warmup);
    // ...but not for ever: the place goes to whoever comes
    for _ in 0..(11.0 / TICK_DT) as usize {
        g.tick(TICK_DT);
    }
    assert_eq!(g.held_seats(0), 0);
    let x = come(&mut g, 5804, 0).unwrap();
    // in the round the squad keeps its empty place (no strangers, they said)
    for _ in 0..(20.0 / TICK_DT) as usize {
        g.tick(TICK_DT);
        if g.br.running {
            break;
        }
    }
    assert!(g.br.running);
    let squad = |id: u8| g.p(id).unwrap().squad;
    assert_eq!(squad(a), squad(b));
    assert_ne!(squad(x), squad(a));
}
