//! The server's checks on where clients say they are: honest running and jumping passes,
//! flying does not, and long falls hurt.

use glam::{vec3, Vec3};
use toon_server::config::ServerConfig;
use toon_server::game::Game;
use toon_shared::consts::{MAX_HEALTH, TICK_DT};
use toon_shared::map::MapId;
use toon_shared::physics::{Body, MoveInput, Stance};
use toon_shared::protocol::{flags, InputState, C2S, S2C};
use toon_shared::Mode;

fn game() -> (Game, u8) {
    let cfg = ServerConfig {
        ready_check: false,
        bots: 0,
        data_dir: std::env::temp_dir()
            .join("tw-move")
            .to_string_lossy()
            .into(),
        ..Default::default()
    };
    let mut g = Game::new(cfg);
    g.change_map(MapId::Island, Mode::Tdm);
    let v = toon_shared::consts::PROTOCOL_VERSION;
    let me = g
        .connect("127.0.0.1:5501".parse().unwrap(), "Гравець", "", v)
        .unwrap();
    g.handle(me, C2S::JoinTeam(None));
    for _ in 0..10 {
        g.tick(TICK_DT);
    }
    let at = g.map.spawns[0][0].pos;
    let p = g.pm(me).unwrap();
    p.alive = true;
    p.hp = MAX_HEALTH;
    p.protected_until = 0.0;
    p.body.pos = at;
    g.state = toon_shared::protocol::MatchState::Playing;
    g.outbox.clear();
    (g, me)
}

fn send(g: &mut Game, me: u8, seq: &mut u32, pos: Vec3, on_ground: bool) {
    *seq += 1;
    // (whatever the match is doing, nobody is frozen in place here)
    g.state = toon_shared::protocol::MatchState::Playing;
    let life = g.p(me).unwrap().life;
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
            flags: if on_ground { flags::ON_GROUND } else { 0 },
            slot: 0,
            interp_ms: 100,
            snap_ack: 0,
            fixed: g.p(me).unwrap().fix_n,
            at: f64::NAN,
        }),
    );
}

fn corrections(g: &Game) -> usize {
    g.outbox
        .iter()
        .filter(|m| matches!(m.1, S2C::Correction { .. }))
        .count()
}

#[test]
fn honest_running_and_jumping_passes() {
    let (mut g, me) = game();
    let mut b = Body {
        pos: g.p(me).unwrap().body.pos,
        ..Default::default()
    };
    let mut seq = 0;
    let dt = 1.0 / 60.0;
    for k in 0..60 * 12 {
        let inp = MoveInput {
            forward: 1.0,
            sprint: true,
            yaw: k as f32 * 0.004,
            jump: k % 50 == 0,
            want_stance: Stance::Stand,
            ..Default::default()
        };
        b.step(&g.world, &inp, &g.tuning.movement, dt);
        send(&mut g, me, &mut seq, b.pos, b.on_ground);
        if k % 2 == 0 {
            g.tick(TICK_DT);
        }
    }
    assert_eq!(
        corrections(&g),
        0,
        "the server pulled an honest player back"
    );
    let p = g.p(me).unwrap();
    assert!(p.body.pos.distance(b.pos) < 0.01);
    assert_eq!(p.hp, MAX_HEALTH, "running and jumping hurt");
}

/// Sprinting and lunging with the knife as often as it strikes (the client's lunge,
/// `LUNGE_SPEED` 7 m/s for up to 0.14 s, under the 1.2 × sprint the server allows) is
/// honest running too.
#[test]
fn knife_lunges_while_sprinting_pass() {
    let (mut g, me) = game();
    let mut b = Body {
        pos: g.p(me).unwrap().body.pos,
        ..Default::default()
    };
    let mut seq = 0;
    let dt = 1.0 / 60.0;
    for k in 0..60 * 12 {
        let inp = MoveInput {
            forward: 1.0,
            sprint: true,
            yaw: k as f32 * 0.004,
            want_stance: Stance::Stand,
            ..Default::default()
        };
        // (the knife's cooldown is 0.9 s: a lunge of 0.14 s every 54 frames)
        if k % 54 < 9 {
            let dir = toon_shared::look_dir(inp.yaw, 0.0);
            b.vel.x = dir.x * 7.0;
            b.vel.z = dir.z * 7.0;
        }
        b.step(&g.world, &inp, &g.tuning.movement, dt);
        send(&mut g, me, &mut seq, b.pos, b.on_ground);
        if k % 2 == 0 {
            g.tick(TICK_DT);
        }
    }
    assert_eq!(
        corrections(&g),
        0,
        "the server pulled a lunging player back"
    );
}

#[test]
fn flying_is_refused() {
    let (mut g, me) = game();
    let start = g.p(me).unwrap().body.pos;
    let mut seq = 0;
    send(&mut g, me, &mut seq, start, true);
    for k in 1..60 {
        send(
            &mut g,
            me,
            &mut seq,
            start + vec3(0.0, k as f32 * 0.4, 0.0),
            false,
        );
        g.tick(TICK_DT);
    }
    let y = g.p(me).unwrap().body.pos.y;
    // (a jump's height and a little; the first 0.4 m still counts as standing)
    let most = start.y + 0.6 + g.tuning.jump_height() + 1.1;
    assert!(y < most, "flew up to {} from {}", y, start.y);
    assert!(corrections(&g) > 10);
}

#[test]
fn long_falls_hurt_and_short_ones_do_not() {
    for (height, hurt) in [(4.0f32, false), (12.0, true), (40.0, true)] {
        let (mut g, me) = game();
        let ground = g.p(me).unwrap().body.pos;
        let mut seq = 0;
        send(&mut g, me, &mut seq, ground, true);
        // (as if walked off something this high)
        g.pm(me).unwrap().body.pos = ground + vec3(0.0, height, 0.0);
        g.pm(me).unwrap().support_y = ground.y + height;
        let mut y = height;
        while y > 0.0 {
            y = (y - 0.5).max(0.0);
            send(&mut g, me, &mut seq, ground + vec3(0.0, y, 0.0), y == 0.0);
            g.tick(TICK_DT);
        }
        let p = g.p(me).unwrap();
        if hurt {
            assert!(
                p.hp < MAX_HEALTH - 20.0 || !p.alive,
                "{height} m: hp {}",
                p.hp
            );
        } else {
            assert_eq!(p.hp, MAX_HEALTH, "{height} m hurt");
        }
        if height > 30.0 {
            assert!(!p.alive, "survived {height} m");
        }
    }
}

/// A kick off a wall stops a fall: the damage counts from the kick, not from the top;
/// a kick with no wall by does not count, nor do more kicks than the tuning allows.
#[test]
fn a_kick_off_a_wall_breaks_the_fall() {
    // (by a wall?, kicks on the way down) → hurt?
    for (wall, kicks, hurt) in [(true, 1, false), (false, 1, true), (true, 4, true)] {
        let (mut g, me) = game();
        let ground = g.p(me).unwrap().body.pos;
        let mut seq = 0;
        send(&mut g, me, &mut seq, ground, true);
        g.pm(me).unwrap().body.pos = ground + vec3(0.0, 14.0, 0.0);
        g.pm(me).unwrap().support_y = ground.y + 14.0;
        let life = g.p(me).unwrap().life;
        let mut go = |g: &mut Game, y: f32, kicked: bool| {
            seq += 1;
            g.state = toon_shared::protocol::MatchState::Playing;
            if wall {
                g.pm(me).unwrap().by_wall = true;
            }
            let mut f = if y == 0.0 { flags::ON_GROUND } else { 0 };
            if kicked {
                f |= flags::KICKED;
            }
            g.handle(
                me,
                C2S::Input(InputState {
                    seq,
                    life,
                    pos: (ground + vec3(0.0, y, 0.0)).to_array(),
                    vel: [0.0; 3],
                    yaw: 0.0,
                    pitch: 0.0,
                    stance: Stance::Stand.to_u8(),
                    flags: f,
                    slot: 0,
                    interp_ms: 100,
                    snap_ack: 0,
                    fixed: g.p(me).unwrap().fix_n,
                    at: f64::NAN,
                }),
            );
            g.tick(TICK_DT);
        };
        // down, kicking off the wall on the way (only the first two count with the
        // usual tuning)
        let at: &[f32] = if kicks == 1 {
            &[3.0]
        } else {
            &[12.0, 9.0, 6.0, 3.0]
        };
        let mut y = 14.0f32;
        while y > 0.0 {
            y = (y - 0.5).max(0.0);
            let kick = at.contains(&y);
            go(&mut g, y, kick);
            if kick {
                go(&mut g, y, true);
            }
        }
        let p = g.p(me).unwrap();
        if hurt {
            assert!(
                p.hp < MAX_HEALTH - 20.0 || !p.alive,
                "wall {wall}, {kicks} kicks: hp {}",
                p.hp
            );
        } else {
            assert_eq!(p.hp, MAX_HEALTH, "wall {wall}, {kicks} kicks: hurt");
        }
    }
}

/// Admin commands carry a proof made from the password, never the password: the right
/// proof runs the command once, and neither a repeat of it nor a changed command passes.
#[test]
fn rcon_needs_a_fresh_proof() {
    use toon_shared::protocol::rcon_proof;
    let (mut g, me) = game();
    g.cfg.rcon_password = "таємниця".into();
    let nonce = g.p(me).unwrap().nonce;
    let replies = |g: &mut Game| -> Vec<String> {
        g.outbox
            .drain(..)
            .filter_map(|m| match m.1 {
                S2C::RconReply(t) => Some(t),
                _ => None,
            })
            .collect()
    };
    let wrong = |r: &[String]| r.iter().any(|t| t.contains("RCON:"));
    let cmd = "help".to_string();
    let proof = rcon_proof("таємниця", nonce, 1, &cmd);
    g.handle(
        me,
        C2S::Rcon {
            seq: 1,
            proof: proof.clone(),
            cmd: cmd.clone(),
        },
    );
    let r = replies(&mut g);
    assert!(
        !r.is_empty() && !wrong(&r),
        "the right proof was refused: {r:?}"
    );
    // the same datagram again
    g.handle(
        me,
        C2S::Rcon {
            seq: 1,
            proof: proof.clone(),
            cmd: cmd.clone(),
        },
    );
    assert!(wrong(&replies(&mut g)), "a repeat passed");
    // the proof of one command on another, and a proof for another connection
    g.handle(
        me,
        C2S::Rcon {
            seq: 2,
            proof,
            cmd: "status".into(),
        },
    );
    assert!(wrong(&replies(&mut g)));
    let other = rcon_proof("таємниця", nonce ^ 1, 3, &cmd);
    g.handle(
        me,
        C2S::Rcon {
            seq: 3,
            proof: other,
            cmd: cmd.clone(),
        },
    );
    assert!(wrong(&replies(&mut g)));
    // the password itself is no proof
    g.handle(
        me,
        C2S::Rcon {
            seq: 4,
            proof: "таємниця".into(),
            cmd,
        },
    );
    assert!(wrong(&replies(&mut g)));
}

/// A server tuned to jump high (here 20 m/s against 40 m/s² of gravity: 5 m up) lets
/// honest jumps through on open ground, does not hurt the landing, and still stops
/// anybody who rises further than such a jump.
#[test]
fn high_jumps_of_a_tuned_server_pass() {
    let (mut g, me) = game();
    toon_server::admin::exec(&mut g, "tune movement.jump_speed 20");
    toon_server::admin::exec(&mut g, "tune movement.gravity 40");
    assert!((g.tuning.jump_height() - 5.0).abs() < 0.01);
    let mut b = Body {
        pos: g.p(me).unwrap().body.pos,
        ..Default::default()
    };
    let mut seq = 0;
    let dt = 1.0 / 60.0;
    let start = b.pos.y;
    let mut top = start;
    g.outbox.clear();
    for k in 0..60 * 8 {
        let inp = MoveInput {
            forward: 1.0,
            yaw: 0.6,
            jump: k % 70 == 0,
            want_stance: Stance::Stand,
            ..Default::default()
        };
        b.step(&g.world, &inp, &g.tuning.movement, dt);
        top = top.max(b.pos.y - start);
        send(&mut g, me, &mut seq, b.pos, b.on_ground);
        if k % 2 == 0 {
            g.tick(TICK_DT);
        }
    }
    assert!(top > 3.0, "the jumps went only {top} m up");
    assert_eq!(corrections(&g), 0, "a tuned jump was pulled back");
    assert_eq!(g.p(me).unwrap().hp, MAX_HEALTH, "a tuned jump hurt");

    // flying: still refused, a little above such a jump
    let ground = g.p(me).unwrap().body.pos;
    send(&mut g, me, &mut seq, ground, true);
    for k in 1..80 {
        send(
            &mut g,
            me,
            &mut seq,
            ground + vec3(0.0, k as f32 * 0.4, 0.0),
            false,
        );
        g.tick(TICK_DT);
    }
    let y = g.p(me).unwrap().body.pos.y;
    assert!(y < ground.y + 6.6, "flew up to {} from {}", y, ground.y);
}

/// Kicking off a wall lifts a player higher than a jump: the server lets it through by a
/// wall (and still refuses the same rise in the open, see `flying_is_refused`).
#[test]
fn kicks_off_walls_pass() {
    let (mut g, me) = game();
    g.play_on(toon_shared::maps::test_yard(), Mode::Tdm);
    let start = vec3(-17.0, 0.0, -9.0);
    {
        let p = g.pm(me).unwrap();
        p.alive = true;
        p.body.pos = start;
        p.protected_until = 0.0;
    }
    let mut b = Body {
        pos: start,
        ..Default::default()
    };
    let mut seq = 0;
    let dt = 1.0 / 60.0;
    send(&mut g, me, &mut seq, b.pos, true);
    g.tick(TICK_DT);
    g.outbox.clear();
    let mut jumped = false;
    let mut kicks = 0;
    for k in 0..240 {
        let near = b.pos.x < -18.9;
        let jump = (!jumped && b.pos.x < -18.0 && b.on_ground) || (jumped && near && k % 2 == 0);
        jumped |= jump;
        let before = b.wall_jumps;
        let inp = MoveInput {
            forward: if kicks > 0 { -1.0 } else { 1.0 },
            yaw: std::f32::consts::FRAC_PI_2,
            jump,
            want_stance: Stance::Stand,
            ..Default::default()
        };
        b.step(&g.world, &inp, &g.tuning.movement, dt);
        if b.wall_jumps > before {
            kicks += 1;
        }
        send(&mut g, me, &mut seq, b.pos, b.on_ground);
        if k % 2 == 0 {
            g.tick(TICK_DT);
        }
    }
    assert!(kicks > 0, "never kicked off the wall");
    assert_eq!(corrections(&g), 0, "a kick off a wall was pulled back");
}
