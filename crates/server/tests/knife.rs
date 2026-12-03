//! The knife reaches about 2 m (between the two bodies), where the attacker saw the target:
//! as far back as their lag, like a shot (`Game::melee`). A still enemy 1.8 m off is hit, one
//! 3 m off is not; one sprinting across, seen 1.8 m off through a 200 ms ping and 100 ms of
//! interpolation (2.3 m on by now), is hit too.

use glam::{vec3, Vec3};
use toon_server::config::ServerConfig;
use toon_server::game::Game;
use toon_shared::consts::TICK_DT;
use toon_shared::protocol::{MatchState, C2S};
use toon_shared::{yaw_of, Mode, Team};

const HIGH: f32 = 300.0;

fn game() -> (Game, u8, u8) {
    let cfg = ServerConfig {
        ready_check: false,
        bots: 0,
        spawn_protection: 0.0,
        data_dir: std::env::temp_dir()
            .join("tw-knife")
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
                "Ніж",
                "",
                toon_shared::consts::PROTOCOL_VERSION,
            )
            .unwrap();
        g.handle(id, C2S::JoinTeam(Some(team)));
        id
    };
    let a = join(&mut g, 5821, Team::Allies);
    let b = join(&mut g, 5822, Team::Axis);
    for _ in 0..(30.0 / TICK_DT) as usize {
        g.tick(TICK_DT);
        g.outbox.clear();
        if g.state == MatchState::Playing && g.p(a).is_some_and(|p| p.alive) {
            break;
        }
    }
    assert_eq!(g.state, MatchState::Playing);
    (g, a, b)
}

/// Whether a stab hits: the target `dist` m off (body to body) where the attacker sees it,
/// standing or running across at `speed`, the attacker's view `ping + interp` old.
fn stab(dist: f32, speed: f32, ping: f32, interp: f32) -> bool {
    let (mut g, a, b) = game();
    let me = vec3(0.0, HIGH, 0.0);
    // the stab goes a second from now; the attacker sees the target as it was `lag` before
    let fire = g.time + 1.0;
    let seen = fire - (ping + interp) as f64;
    let target_at = |t: f64| vec3(dist, HIGH, speed * (t - seen) as f32);
    while g.time < fire - 1e-6 {
        let next = g.time + TICK_DT as f64;
        for (id, pos, vel) in [
            (a, me, Vec3::ZERO),
            (b, target_at(next), vec3(0.0, 0.0, speed)),
        ] {
            let p = g.pm(id).unwrap();
            p.body.pos = pos;
            p.body.vel = vel;
            p.hp = 100.0;
            p.alive = true;
            p.protected_until = 0.0;
        }
        let p = g.pm(a).unwrap();
        p.ping = ping;
        p.interp = interp;
        p.yaw = yaw_of(vec3(1.0, 0.0, 0.0));
        p.pitch = -0.3;
        p.melee_ready = 0.0;
        g.tick(TICK_DT);
        g.outbox.clear();
    }
    g.handle(a, C2S::Melee);
    g.p(b).unwrap().hp < 100.0
}

#[test]
fn the_knife_reaches_about_two_metres() {
    let far = |still: bool| {
        // the farthest a stab reaches, 0.1 m steps
        (10..40)
            .map(|k| k as f32 * 0.1)
            .take_while(|&d| stab(d, if still { 0.0 } else { 7.6 }, 0.2, 0.1))
            .last()
            .unwrap_or(0.0)
    };
    println!(
        "reach: still {:.1} m, sprinting seen through 300 ms {:.1} m",
        far(true),
        far(false)
    );
    assert!(stab(1.8, 0.0, 0.05, 0.1), "1.8 m, standing");
    assert!(!stab(3.0, 0.0, 0.05, 0.1), "3 m, standing");
    assert!(
        stab(1.8, 7.6, 0.2, 0.1),
        "1.8 m, sprinting across, seen through its lag"
    );
    assert!(!stab(3.0, 7.6, 0.2, 0.1), "3 m, sprinting across");
}

/// A bot with nothing to shoot knifes an enemy within the same reach: 1.8 m off it does,
/// 3 m off it does not.
#[test]
fn a_bot_with_an_empty_gun_knifes_within_the_same_reach() {
    let stabbed = |dist: f32| {
        let cfg = ServerConfig {
            ready_check: false,
            bots: 2,
            bot_skill: 0.6,
            spawn_protection: 0.0,
            data_dir: std::env::temp_dir()
                .join("tw-knife-bot")
                .to_string_lossy()
                .into(),
            ..Default::default()
        };
        let mut g = Game::new(cfg);
        g.rng = toon_shared::rng::Rng::new(5);
        g.play_on(toon_shared::maps::test_yard(), Mode::Tdm);
        let me = g
            .connect(
                "127.0.0.1:5823".parse().unwrap(),
                "Ніж",
                "",
                toon_shared::consts::PROTOCOL_VERSION,
            )
            .unwrap();
        g.handle(me, C2S::JoinTeam(Some(Team::Allies)));
        for _ in 0..(40.0 / TICK_DT) as usize {
            g.tick(TICK_DT);
            g.outbox.clear();
            if g.state == MatchState::Playing && g.p(me).is_some_and(|p| p.alive) {
                break;
            }
        }
        let bot = g
            .players
            .iter()
            .flatten()
            .find(|p| p.is_bot() && p.team != g.p(me).unwrap().team)
            .map(|p| p.id)
            .expect("an enemy bot");
        let mut hit = false;
        for _ in 0..(4.0 / TICK_DT) as usize {
            {
                let b = g.pm(bot).unwrap();
                b.body.pos = vec3(0.0, HIGH, 0.0);
                b.body.vel = Vec3::ZERO;
                b.alive = true;
                b.hp = 100.0;
                b.protected_until = 0.0;
                for w in b.weapons.iter_mut() {
                    w.mag = 0;
                    w.reserve = 0;
                }
            }
            let p = g.pm(me).unwrap();
            // (stepping on the spot: a threat it turns to)
            p.body.pos = vec3(dist, HIGH, 0.0);
            p.body.vel = vec3(0.0, 0.0, 3.0);
            p.alive = true;
            p.protected_until = 0.0;
            p.hp = 100.0;
            g.tick(TICK_DT);
            g.outbox.clear();
            if g.p(me).is_some_and(|p| p.hp < 100.0 || !p.alive) {
                hit = true;
                break;
            }
        }
        hit
    };
    assert!(stabbed(1.8), "a bot did not knife an enemy 1.8 m off");
    assert!(!stabbed(3.0), "a bot knifed an enemy 3 m off");
}
