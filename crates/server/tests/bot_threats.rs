//! A bot answers a threat whatever it is busy with: an enemy close by moving or shooting
//! is seen whichever way the bot looks (a sabotage bot racing for the bomb included), so is
//! the one who just hit it from anywhere it can see; one standing still and silent behind
//! it can still sneak up (`bot_skill::bots_do_not_see_behind_them`). In the water nobody
//! shoots: a bot that sees an enemy swims for the nearest land.

use glam::{vec3, Vec3};
use toon_server::config::ServerConfig;
use toon_server::game::Game;
use toon_shared::consts::TICK_DT;
use toon_shared::map::MapId;
use toon_shared::protocol::{MatchState, C2S};
use toon_shared::weapons::{Cause, WeaponId, DEFAULT_CLASSES};
use toon_shared::{look_dir, Mode, Team};

fn game(mode: Mode, map: Option<MapId>, bots: usize) -> (Game, u8) {
    let cfg = ServerConfig {
        ready_check: false,
        bots,
        bot_skill: 0.4,
        spawn_protection: 0.0,
        data_dir: std::env::temp_dir()
            .join("tw-threats")
            .to_string_lossy()
            .into(),
        ..Default::default()
    };
    let mut g = Game::new(cfg);
    g.rng = toon_shared::rng::Rng::new(9);
    match map {
        Some(m) => g.change_map(m, mode),
        None => g.play_on(toon_shared::maps::test_yard(), mode),
    }
    let me = g
        .connect(
            "127.0.0.1:5900".parse().unwrap(),
            "Загроза",
            "",
            toon_shared::consts::PROTOCOL_VERSION,
        )
        .unwrap();
    g.handle(me, C2S::JoinTeam(Some(Team::Allies)));
    g.handle(me, C2S::SetLoadout(DEFAULT_CLASSES[0].1));
    for _ in 0..(40.0 / TICK_DT) as usize {
        g.tick(TICK_DT);
        g.outbox.clear();
        g.shots.clear();
        if g.state == MatchState::Playing && g.p(me).is_some_and(|p| p.alive) {
            break;
        }
    }
    assert_eq!(g.state, MatchState::Playing);
    (g, me)
}

fn an_enemy_bot(g: &Game, me: u8) -> u8 {
    g.players
        .iter()
        .flatten()
        .find(|p| p.is_bot() && p.alive && !g.allied_ids(me, p.id))
        .map(|p| p.id)
        .expect("an enemy bot")
}

fn target_of(g: &Game, bot: u8) -> Option<u8> {
    g.p(bot)?.bot.as_ref()?.target()
}

/// Ticks for `secs` with `each` run before every tick; whether the bot took us on.
fn until_taken_on(
    g: &mut Game,
    bot: u8,
    me: u8,
    secs: f32,
    mut each: impl FnMut(&mut Game),
) -> bool {
    for _ in 0..(secs / TICK_DT) as usize {
        each(g);
        g.tick(TICK_DT);
        g.outbox.clear();
        g.shots.clear();
        if target_of(g, bot) == Some(me) {
            return true;
        }
    }
    false
}

/// A sabotage bot racing for the bomb notices an enemy walking 6 m behind it.
#[test]
fn a_bot_racing_for_the_bomb_notices_an_enemy_close_behind() {
    let (mut g, me) = game(Mode::Sab, None, 4);
    let bot = an_enemy_bot(&g, me);
    let taken = until_taken_on(&mut g, bot, me, 3.0, |g| {
        let (bpos, fwd) = {
            let b = g.p(bot).unwrap();
            (b.body.pos, look_dir(b.yaw, 0.0))
        };
        let back = bpos - fwd * 6.0;
        let p = g.pm(me).unwrap();
        p.body.pos = vec3(back.x, bpos.y, back.z);
        p.body.vel = vec3(fwd.x, 0.0, fwd.z) * 3.0;
        p.hp = 100.0;
        p.alive = true;
    });
    assert!(taken, "a bot after the bomb ignored an enemy 6 m behind it");
}

/// The one who hits a bot from behind, 25 m off, is turned on (team deathmatch and a
/// battle royale round). Both are held high above the map: nothing in the way.
#[test]
fn a_bot_hit_from_behind_turns_on_the_shooter() {
    for mode in [Mode::Tdm, Mode::Br] {
        let (mut g, me) = if mode == Mode::Br {
            br_game()
        } else {
            game(mode, None, 4)
        };
        let bot = an_enemy_bot(&g, me);
        let at = vec3(0.0, 300.0, 0.0);
        let behind = at - look_dir(0.0, 0.0) * 25.0;
        let mut k = 0;
        let taken = until_taken_on(&mut g, bot, me, 4.0, |g| {
            let b = g.pm(bot).unwrap();
            b.body.pos = at;
            b.body.vel = Vec3::ZERO;
            if k == 0 {
                b.yaw = 0.0;
            }
            let p = g.pm(me).unwrap();
            p.body.pos = behind;
            p.body.vel = Vec3::ZERO;
            p.hp = 100.0;
            p.alive = true;
            if k == 0 {
                g.damage(
                    bot,
                    Some(me),
                    5.0,
                    Cause::Weapon(WeaponId::Uar15),
                    false,
                    behind,
                );
            }
            k += 1;
        });
        assert!(
            taken,
            "{mode:?}: a bot hit from behind did not turn on the shooter"
        );
    }
}

/// A battle royale round, the bots and us down on the ground (high above it: nothing in
/// the way), the bots armed.
fn br_game() -> (Game, u8) {
    let mut cfg = ServerConfig {
        ready_check: false,
        spawn_protection: 0.0,
        data_dir: std::env::temp_dir()
            .join("tw-threats-br")
            .to_string_lossy()
            .into(),
        ..Default::default()
    };
    cfg.br.bots = 4;
    cfg.br.squad = 1;
    let mut g = Game::new(cfg);
    g.rng = toon_shared::rng::Rng::new(9);
    g.change_map(MapId::Island, Mode::Br);
    let me = g
        .connect(
            "127.0.0.1:5901".parse().unwrap(),
            "Загроза",
            "",
            toon_shared::consts::PROTOCOL_VERSION,
        )
        .unwrap();
    g.handle(me, C2S::JoinTeam(None));
    for _ in 0..(90.0 / TICK_DT) as usize {
        g.tick(TICK_DT);
        g.outbox.clear();
        if g.br.running {
            break;
        }
    }
    assert!(g.br.running);
    // everybody out of the plane and on the ground, in a row on the open field, armed
    let ids = g.ids();
    for (k, id) in ids.into_iter().enumerate() {
        g.br_jump(id);
        let p = g.pm(id).unwrap();
        p.in_plane = false;
        p.body.chute = toon_shared::physics::Chute::None;
        p.body.pos = vec3(k as f32 * 60.0, 400.0, 0.0);
        p.body.vel = Vec3::ZERO;
        p.protected_until = 0.0;
        p.weapons[0] = toon_server::game::WState {
            id: WeaponId::Uar15,
            mag: 30,
            reserve: 90,
        };
        p.slot = 0;
    }
    (g, me)
}

/// A bot in the sea that sees an enemy on the shore swims for the land (in the water
/// nobody shoots), and is out of it within seconds.
#[test]
fn a_bot_in_the_water_that_sees_an_enemy_makes_for_the_land() {
    let (mut g, me) = game(Mode::Tdm, Some(MapId::Island), 4);
    let bot = an_enemy_bot(&g, me);
    // from the middle of the island east to the sea: the last land, and 8 m out into it
    let mut shore = None;
    let mut x = 0.0;
    while x < 2000.0 {
        let q = vec3(x, 0.0, 0.0);
        let y = g.world.ground(q.x, q.z).unwrap_or(-10.0);
        let water = g.world.terrain.as_ref().unwrap().water;
        if y < water - toon_shared::physics::SWIM_DEPTH - 0.5 {
            shore = Some(x);
            break;
        }
        x += 1.0;
    }
    let sx = shore.expect("the sea east of the middle");
    let land = vec3(sx - 6.0, 0.0, 0.0);
    let land = vec3(
        land.x,
        g.world.ground(land.x, land.z).unwrap_or(0.0),
        land.z,
    );
    let water = g.world.terrain.as_ref().unwrap().water;
    let sea = vec3(sx + 8.0, water - toon_shared::physics::SWIM_SINK, 0.0);
    {
        let b = g.pm(bot).unwrap();
        b.body.pos = sea;
        b.body.vel = Vec3::ZERO;
        b.yaw = toon_shared::yaw_of(land - sea);
    }
    assert!(
        g.p(bot).unwrap().body.swimming(&g.world),
        "not in the water"
    );
    let mut out = false;
    for _ in 0..(10.0 / TICK_DT) as usize {
        let p = g.pm(me).unwrap();
        p.body.pos = land;
        p.body.vel = Vec3::ZERO;
        p.hp = 100.0;
        p.alive = true;
        g.tick(TICK_DT);
        g.outbox.clear();
        g.shots.clear();
        if !g.p(bot).unwrap().body.swimming(&g.world) {
            out = true;
            break;
        }
    }
    assert!(out, "a bot that saw an enemy stayed in the water");
}
