//! The weapon put away (`flags::HOLSTERED` in the input): the server takes no shots from
//! it, nor for a moment after it is drawn again (`movement.draw_time`), and lets it sprint
//! that much quicker (`movement.holster_sprint`) without pulling it back.

use glam::Vec3;
use toon_server::config::ServerConfig;
use toon_server::game::{Game, WState};
use toon_shared::consts::TICK_DT;
use toon_shared::physics::{Body, MoveInput, Stance};
use toon_shared::protocol::{flags, InputState, MatchState, C2S, S2C};
use toon_shared::weapons::WeaponId;
use toon_shared::{Mode, Team};

fn game() -> (Game, u8) {
    game_on(None)
}

/// On the test yard, or a map of its own.
fn game_on(map: Option<toon_shared::map::MapId>) -> (Game, u8) {
    let cfg = ServerConfig {
        ready_check: false,
        bots: 0,
        spawn_protection: 0.0,
        data_dir: std::env::temp_dir()
            .join("tw-holster")
            .to_string_lossy()
            .into(),
        ..Default::default()
    };
    let mut g = Game::new(cfg);
    match map {
        Some(m) => g.change_map(m, Mode::Tdm),
        None => g.play_on(toon_shared::maps::test_yard(), Mode::Tdm),
    }
    let me = g
        .connect(
            "127.0.0.1:5901".parse().unwrap(),
            "Кобура",
            "",
            toon_shared::consts::PROTOCOL_VERSION,
        )
        .unwrap();
    g.handle(me, C2S::JoinTeam(Some(Team::Allies)));
    for _ in 0..(30.0 / TICK_DT) as usize {
        g.tick(TICK_DT);
        g.outbox.clear();
        if g.p(me).is_some_and(|p| p.alive) {
            break;
        }
    }
    // (alone on the server: the match waits in its warm-up; here it is on)
    g.state = MatchState::Playing;
    let at = g.map.spawns[0][0].pos;
    let p = g.pm(me).unwrap();
    p.alive = true;
    p.hp = toon_shared::consts::MAX_HEALTH;
    p.body.pos = at;
    p.protected_until = 0.0;
    (g, me)
}

fn input(g: &mut Game, me: u8, seq: &mut u32, pos: Vec3, f: u8) {
    *seq += 1;
    g.state = MatchState::Playing;
    let p = g.p(me).unwrap();
    let (life, fixed) = (p.life, p.fix_n);
    g.handle(
        me,
        C2S::Input(InputState {
            seq: *seq,
            life,
            pos: pos.to_array(),
            vel: [0.0; 3],
            yaw: 0.0,
            pitch: 0.0,
            stance: Stance::Stand.to_u8(),
            flags: f | flags::ON_GROUND,
            slot: 0,
            interp_ms: 100,
            snap_ack: 0,
            fixed,
            at: g.time,
        }),
    );
}

/// Fires once at the sky; whether the server took the shot (the magazine went down).
fn shot_taken(g: &mut Game, me: u8) -> bool {
    // (a lone player's match keeps ending: it is on for the shot)
    g.state = MatchState::Playing;
    let now = g.time;
    let p = g.pm(me).unwrap();
    p.slot = 0;
    p.weapons[0] = WState {
        id: WeaponId::Uar15,
        mag: 30,
        reserve: 90,
    };
    p.reload_end = None;
    p.switch_end = now - 1.0;
    p.last_sprint = -100.0;
    p.shot_budget = 3.0;
    let eye = p.eye();
    g.handle(
        me,
        C2S::Fire {
            weapon: WeaponId::Uar15,
            origin: eye.to_array(),
            dirs: vec![[0.0, 1.0, 0.0]],
            draw: 1.0,
            seen: 0.0,
            at: f64::NAN,
            pull: next_pull(),
        },
    );
    g.p(me).unwrap().weapons[0].mag < 30
}

#[test]
fn no_shots_with_the_weapon_put_away_nor_while_drawing_it() {
    let (mut g, me) = game();
    let at = g.p(me).unwrap().body.pos;
    let mut seq = 0;
    input(&mut g, me, &mut seq, at, 0);
    assert!(shot_taken(&mut g, me), "a plain shot was refused");
    // put away
    input(&mut g, me, &mut seq, at, flags::HOLSTERED);
    g.tick(TICK_DT);
    assert!(g.p(me).unwrap().holstered);
    assert!(!shot_taken(&mut g, me), "shot with the weapon put away");
    // and the others see it: empty hands
    let other = g
        .connect(
            "127.0.0.1:5902".parse().unwrap(),
            "Глядач",
            "",
            toon_shared::consts::PROTOCOL_VERSION,
        )
        .unwrap();
    let seen = |g: &Game| {
        g.snapshot_for(other)
            .players
            .iter()
            .find(|p| p.id == me)
            .map(|p| p.stance & toon_shared::protocol::stance_bits::HOLSTERED != 0)
    };
    assert_eq!(seen(&g), Some(true), "others see the gun in its hands");
    // aiming does not count either
    input(&mut g, me, &mut seq, at, flags::HOLSTERED | flags::ADS);
    assert_eq!(g.p(me).unwrap().flags & flags::ADS, 0);
    // drawn: not yet...
    input(&mut g, me, &mut seq, at, 0);
    g.tick(TICK_DT);
    assert!(!shot_taken(&mut g, me), "shot the moment it was drawn");
    assert_eq!(seen(&g), Some(false), "drawn, the gun shows again");
    // ...but once it is out (0.4 s)
    let wait = g.tuning.movement.draw_time + 0.02;
    for _ in 0..(wait / TICK_DT).ceil() as usize {
        input(&mut g, me, &mut seq, at, 0);
        g.tick(TICK_DT);
        g.outbox.clear();
    }
    assert!(shot_taken(&mut g, me), "the drawn weapon would not shoot");
}

/// Sprinting with the weapon put away, as fast as the holster lets the client, is honest
/// running; as fast with the weapon out is not.
#[test]
fn a_holstered_sprint_is_quicker_and_still_honest() {
    let run = |holstered: bool, mult: f32| {
        // (the island's open ground, as the other running checks)
        let (mut g, me) = game_on(Some(toon_shared::map::MapId::Island));
        let start = g.p(me).unwrap().body.pos;
        let mut b = Body {
            pos: start,
            on_ground: true,
            ..Default::default()
        };
        let mut t = g.tuning.movement.clone();
        // the client's own speed (the server knows nothing of what it ran with)
        t.sprint_speed *= mult;
        t.strafe_jump = 1.0;
        let mut seq = 0;
        let dt = 1.0 / 60.0;
        let f = if holstered { flags::HOLSTERED } else { 0 };
        let mut fixes = 0;
        for k in 0..60 * 6 {
            let inp = MoveInput {
                forward: 1.0,
                sprint: true,
                yaw: k as f32 * 0.004,
                want_stance: Stance::Stand,
                ..Default::default()
            };
            b.step(&g.world, &inp, &t, dt);
            input(&mut g, me, &mut seq, b.pos, f | flags::SPRINT);
            if k % 2 == 0 {
                g.tick(TICK_DT);
                fixes += g
                    .outbox
                    .iter()
                    .filter(|m| matches!(m.1, S2C::Correction { .. }))
                    .count();
                g.outbox.clear();
            }
            if fixes > 0 {
                b.pos = g.p(me).unwrap().body.pos;
                b.vel = Vec3::ZERO;
            }
        }
        fixes
    };
    // (the quickest gun's sprint, put away)
    let t = toon_shared::tuning::Tuning::default();
    let quick = t.max_sprint_speed() / t.movement.sprint_speed * t.movement.holster_sprint;
    assert_eq!(
        run(true, quick),
        0,
        "pulled back an honest holstered sprint"
    );
    // over the server's 1.2 margin
    assert!(
        run(true, quick * 1.3) > 0,
        "a holstered sprint far over its speed passed"
    );
    assert!(
        run(false, quick * 1.15) > 0,
        "the holster's speed passed with the gun out"
    );
}

/// A new pull of the trigger for every shot (single shots take one each).
fn next_pull() -> u16 {
    use std::sync::atomic::{AtomicU16, Ordering};
    static PULL: AtomicU16 = AtomicU16::new(0);
    PULL.fetch_add(1, Ordering::Relaxed).wrapping_add(1)
}
