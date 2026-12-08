//! A dropped connection keeps the player's place (`reconnect` in the config): in a team
//! mode off the field with their team and score, in a battle royale round standing where
//! they were (and they can be shot); the same secret within the time takes it back, as it
//! was; past the time they are gone (in a battle royale: out); another secret does not
//! get it.

use toon_server::config::ServerConfig;
use toon_server::game::{identity, Game};
use toon_shared::consts::TICK_DT;
use toon_shared::map::MapId;
use toon_shared::physics::Chute;
use toon_shared::protocol::{MatchState, C2S, S2C};
use toon_shared::weapons::{Cause, WeaponId, DEFAULT_CLASSES};
use toon_shared::{Mode, Team};

const SECRET: [u8; 16] = [7; 16];

fn addr(port: u16) -> std::net::SocketAddr {
    format!("127.0.0.1:{port}").parse().unwrap()
}

fn join(g: &mut Game, port: u16, secret: [u8; 16]) -> u8 {
    let id = g
        .connect_as(
            addr(port),
            "Гравець",
            "",
            toon_shared::consts::PROTOCOL_VERSION,
            toon_shared::consts::GAME_VERSION,
            Default::default(),
        )
        .unwrap();
    g.set_identity(id, 0, secret);
    id
}

/// Whether the player with `SECRET` is still in the game (their slot may go to a bot).
fn present(g: &Game) -> bool {
    let id = identity(SECRET).unwrap();
    g.players.iter().flatten().any(|p| p.ident == id)
}

fn run(g: &mut Game, secs: f32) {
    for _ in 0..(secs / TICK_DT).max(1.0) as usize {
        g.tick(TICK_DT);
        g.outbox.clear();
    }
}

fn back(g: &mut Game, id: u8, port: u16) -> Result<(), String> {
    g.reattach(
        id,
        addr(port),
        "",
        toon_shared::consts::PROTOCOL_VERSION,
        toon_shared::consts::GAME_VERSION,
        Default::default(),
    )
}

fn tdm() -> Game {
    let cfg = ServerConfig {
        ready_check: false,
        bots: 2,
        data_dir: std::env::temp_dir()
            .join("tw-reconnect")
            .to_string_lossy()
            .into(),
        ..Default::default()
    };
    let mut g = Game::new(cfg);
    g.change_map(MapId::Depot, Mode::Tdm);
    g
}

#[test]
fn a_team_player_who_drops_is_off_the_field_and_comes_back_with_the_score() {
    let mut g = tdm();
    let me = join(&mut g, 5701, SECRET);
    g.handle(me, C2S::JoinTeam(Some(Team::Allies)));
    g.handle(me, C2S::SetLoadout(DEFAULT_CLASSES[0].1));
    run(&mut g, 2.0);
    {
        let p = g.pm(me).unwrap();
        p.kills = 5;
        p.score = 500;
    }
    g.drop_player(me);
    let p = g.p(me).expect("still here");
    assert!(p.away_until.is_some() && !p.alive, "off the field");
    assert_eq!(g.held_for(&identity(SECRET).unwrap()), Some(me));
    // nobody spawns them meanwhile, whatever they or the clock do
    g.handle(me, C2S::Spawn);
    run(&mut g, 10.0);
    assert!(!g.p(me).unwrap().alive, "spawned while away");
    // another secret is somebody else
    let mut other = SECRET;
    other[0] ^= 1;
    assert_eq!(g.held_for(&identity(other).unwrap()), None);
    // back, as they were
    back(&mut g, me, 5702).unwrap();
    let welcomed = g
        .outbox
        .iter()
        .any(|(_, m, _)| matches!(m, S2C::Welcome { id, .. } if *id == me));
    assert!(welcomed);
    let p = g.p(me).unwrap();
    assert!(p.away_until.is_none());
    assert_eq!((p.team, p.kills, p.score), (Team::Allies, 5, 500));
    // (alive at some point: a bot may well shoot them again within the 5 s)
    let mut spawned = false;
    for _ in 0..(5.0 / TICK_DT) as usize {
        g.tick(TICK_DT);
        g.outbox.clear();
        spawned |= g.p(me).unwrap().alive;
    }
    assert!(spawned, "spawns again as usual");
}

#[test]
fn a_team_player_who_does_not_come_back_in_time_is_gone() {
    let mut g = tdm();
    let me = join(&mut g, 5711, SECRET);
    g.handle(me, C2S::JoinTeam(Some(Team::Allies)));
    run(&mut g, 1.0);
    g.drop_player(me);
    run(&mut g, 119.0);
    assert!(present(&g), "the place is kept two minutes");
    run(&mut g, 2.0);
    assert!(!present(&g), "gone after the time");
    assert_eq!(g.held_for(&identity(SECRET).unwrap()), None);
}

/// A battle royale round with a squad of two real players hanging in the sky by the
/// test's hand; (game, the one who drops, their squadmate).
fn br_round() -> (Game, u8, u8) {
    let mut cfg = ServerConfig {
        ready_check: false,
        data_dir: std::env::temp_dir()
            .join("tw-reconnect-br")
            .to_string_lossy()
            .into(),
        ..Default::default()
    };
    cfg.br.bots = 6;
    cfg.br.max_players = 6;
    cfg.br.squad = 2;
    let mut g = Game::new(cfg);
    g.rng = toon_shared::rng::Rng::new(3);
    g.change_map(MapId::Island, Mode::Br);
    let me = join(&mut g, 5721, SECRET);
    let mate = join(&mut g, 5722, [9; 16]);
    for id in [me, mate] {
        g.handle(id, C2S::JoinTeam(None));
    }
    for _ in 0..(60.0 / TICK_DT) as usize {
        g.tick(TICK_DT);
        g.outbox.clear();
        if g.br.running {
            break;
        }
    }
    assert!(g.br.running && g.state == MatchState::Playing);
    for id in [me, mate] {
        g.handle(id, C2S::BrJump);
    }
    run(&mut g, 0.3);
    (g, me, mate)
}

fn hang(g: &mut Game, id: u8, x: f32) {
    let p = g.pm(id).unwrap();
    p.body.pos = glam::vec3(x, 400.0, 0.0);
    p.body.vel = glam::Vec3::ZERO;
    p.body.chute = Chute::None;
    p.protected_until = 0.0;
}

#[test]
fn a_battle_royale_player_who_drops_stands_there_and_can_be_shot_then_comes_back() {
    let (mut g, me, mate) = br_round();
    hang(&mut g, me, 0.0);
    hang(&mut g, mate, 3.0);
    g.pm(me).unwrap().inv.medkits = 3;
    let (life, pos) = {
        let p = g.p(me).unwrap();
        (p.life, p.body.pos)
    };
    g.drop_player(me);
    for _ in 0..(10.0 / TICK_DT) as usize {
        hang(&mut g, mate, 3.0);
        g.pm(me).unwrap().body.vel = glam::Vec3::ZERO;
        g.tick(TICK_DT);
        g.outbox.clear();
    }
    let p = g.p(me).unwrap();
    assert!(p.alive && p.away_until.is_some(), "stands there");
    assert!(p.body.pos.distance(pos) < 0.5);
    // and can be shot
    let enemy = g
        .players
        .iter()
        .flatten()
        .find(|o| o.is_bot() && o.squad != g.p(me).unwrap().squad)
        .map(|o| o.id)
        .unwrap();
    g.damage(
        me,
        Some(enemy),
        30.0,
        Cause::Weapon(WeaponId::Uar15),
        false,
        pos,
    );
    assert!(g.p(me).unwrap().hp < 100.0);
    // back: where they stand, the same life, what they carried
    back(&mut g, me, 5723).unwrap();
    let spawned = g.outbox.iter().find_map(|(d, m, _)| match (d, m) {
        (toon_server::game::Dest::One(id), S2C::Spawned { pos, life, .. }) if *id == me => {
            Some((*pos, *life))
        }
        _ => None,
    });
    let (at, l) = spawned.expect("told where they are");
    assert_eq!(l, life);
    assert!(glam::Vec3::from_array(at).distance(pos) < 0.5);
    let p = g.p(me).unwrap();
    assert!(p.away_until.is_none() && p.alive);
    assert_eq!(p.inv.medkits, 3);
}

#[test]
fn a_battle_royale_player_who_does_not_come_back_is_out() {
    let (mut g, me, mate) = br_round();
    hang(&mut g, me, 0.0);
    let before = g.br_alive();
    g.drop_player(me);
    for _ in 0..(61.0 / TICK_DT) as usize {
        hang(&mut g, mate, 3.0);
        if let Some(p) = g.pm(me).filter(|p| !p.is_bot()) {
            p.body.vel = glam::Vec3::ZERO;
        }
        g.tick(TICK_DT);
        g.outbox.clear();
    }
    assert!(!present(&g), "gone after a minute");
    assert!(g.br_alive() < before, "and out of the round");
}

/// A game come back is a new process: its inputs count from 1 again, its clock is another
/// and its ping is not the old one's. What belongs to the connection starts again (the
/// player's own things stay): its first input moves the player.
#[test]
fn coming_back_starts_the_connection_again() {
    let mut g = tdm();
    let me = join(&mut g, 5731, SECRET);
    g.handle(me, C2S::JoinTeam(Some(Team::Allies)));
    g.handle(me, C2S::SetLoadout(DEFAULT_CLASSES[0].1));
    run(&mut g, 2.0);
    let input = |seq: u32, life: u16, pos: glam::Vec3, yaw: f32, at: f64| {
        C2S::Input(toon_shared::protocol::InputState {
            seq,
            life,
            pos: pos.to_array(),
            vel: [0.0; 3],
            yaw,
            pitch: 0.0,
            stance: 0,
            flags: toon_shared::protocol::flags::ON_GROUND,
            slot: 0,
            interp_ms: 100,
            snap_ack: 0,
            fixed: 0,
            at,
        })
    };
    // the old game, long at it
    {
        let p = g.pm(me).unwrap();
        p.last_seq = 90_000;
        p.ping = 0.3;
        p.up_loss = 0.2;
        p.clock_off = Some(-5.0);
        p.kills = 3;
    }
    g.drop_player(me);
    back(&mut g, me, 5732).unwrap();
    run(&mut g, 5.0);
    let p = g.p(me).unwrap();
    assert!(p.alive);
    assert_eq!((p.last_seq, p.up_loss, p.clock_off), (0, 0.0, None));
    assert!(p.ping < 0.1, "the old ping: {}", p.ping);
    assert_eq!(p.kills, 3, "the game's own things stay");
    // its first input counts (where it looks; the walking: tests/return_play.rs)
    let (life, at) = (p.life, p.body.pos);
    g.handle(me, input(1, life, at, 1.25, 7.0));
    let p = g.p(me).unwrap();
    assert_eq!(p.last_seq, 1, "input 1 was not taken");
    assert!((p.yaw - 1.25).abs() < 1e-4, "input 1 was not taken");
    assert!(p.clock_off.is_some(), "its clock not learnt");
}
