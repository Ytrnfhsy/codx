//! Hit registration with nothing left to chance: a dummy (a player who does nothing) held
//! still high above the yard, nothing in between, a shooter with no lag aiming at its
//! chest from 2 to 50 m, the dummy standing, crouching or lying and turned every way.
//! Each shot goes the real way (`C2S::Fire`, a bullet flown tick by tick): every one hits.

use glam::{vec3, Vec3};
use toon_server::config::ServerConfig;
use toon_server::game::{Game, WState};
use toon_shared::consts::TICK_DT;
use toon_shared::physics::Stance;
use toon_shared::protocol::{MatchState, C2S};
use toon_shared::weapons::WeaponId;
use toon_shared::{look_dir, yaw_of, Mode, Team};

const HIGH: f32 = 300.0;

fn game() -> (Game, u8, u8) {
    let cfg = ServerConfig {
        ready_check: false,
        bots: 0,
        spawn_protection: 0.0,
        data_dir: std::env::temp_dir()
            .join("tw-hitreg")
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
                "Манекен",
                "",
                toon_shared::consts::PROTOCOL_VERSION,
            )
            .unwrap();
        g.handle(id, C2S::JoinTeam(Some(team)));
        id
    };
    let a = join(&mut g, 5801, Team::Allies);
    let b = join(&mut g, 5802, Team::Axis);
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

/// Both where they are meant to be, the shooter looking at `aim`, ready to fire.
fn place(g: &mut Game, a: u8, b: u8, from: Vec3, to: Vec3, stance: Stance, yaw: f32, aim: Vec3) {
    let now = g.time;
    for (id, pos) in [(a, from), (b, to)] {
        let p = g.pm(id).unwrap();
        p.body.pos = pos;
        p.body.vel = Vec3::ZERO;
        p.body.stance = Stance::Stand;
        p.hp = 100.0;
        p.alive = true;
        p.protected_until = 0.0;
        p.ping = 0.0;
        p.interp = 0.0;
    }
    let t = g.pm(b).unwrap();
    t.body.stance = stance;
    t.yaw = yaw;
    let p = g.pm(a).unwrap();
    let d = (aim - p.eye()).normalize();
    p.yaw = yaw_of(d);
    p.pitch = d.y.asin();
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
}

#[test]
fn every_shot_at_a_still_dummy_hits() {
    let (mut g, a, b) = game();
    let tick_zero = g.time - g.tick as f64 * TICK_DT as f64;
    let stances = [Stance::Stand, Stance::Crouch, Stance::Prone];
    let mut shots = 0;
    let mut misses: Vec<String> = Vec::new();
    let hit0 = g.p(a).unwrap().shots_hit;
    let mut k = 0u32;
    while shots < 1000 {
        // 2..50 m, every stance, turned every way, from a little to the side or above
        let dist = 2.0 + (k % 25) as f32 * 2.0;
        let stance = stances[(k / 25 % 3) as usize];
        let yaw = (k / 75 % 8) as f32 * std::f32::consts::FRAC_PI_4;
        let side = ((k * 7) % 5) as f32 - 2.0;
        k += 1;
        let from = vec3(-25.0, HIGH, side);
        let to = vec3(-25.0 + dist, HIGH, 0.0);
        // the chest of the dummy as it stands, crouches or lies
        let aim = to + vec3(0.0, stance.height() * 0.62 * 0.8, 0.0);
        place(&mut g, a, b, from, to, stance, yaw, aim);
        // the world as it was a tick ago settles (the history has them where they are)
        for _ in 0..3 {
            place(&mut g, a, b, from, to, stance, yaw, aim);
            g.tick(TICK_DT);
            g.outbox.clear();
        }
        place(&mut g, a, b, from, to, stance, yaw, aim);
        let (eye, before) = {
            let p = g.p(a).unwrap();
            (p.eye(), p.shots_hit)
        };
        let d = (aim - eye).normalize();
        assert!(d.dot(look_dir(g.p(a).unwrap().yaw, g.p(a).unwrap().pitch)) > 0.999);
        g.handle(
            a,
            C2S::Fire {
                weapon: WeaponId::Uar15,
                origin: eye.to_array(),
                dirs: vec![d.to_array()],
                draw: 1.0,
                seen: (g.time - tick_zero) / TICK_DT as f64,
                at: f64::NAN,
                pull: next_pull(),
            },
        );
        for _ in 0..4 {
            place(&mut g, a, b, from, to, stance, yaw, aim);
            g.tick(TICK_DT);
            g.outbox.clear();
        }
        shots += 1;
        if g.p(a).unwrap().shots_hit == before {
            misses.push(format!(
                "{dist} m {stance:?} turned {yaw:.2} from {side} m aside"
            ));
        }
    }
    let hits = g.p(a).unwrap().shots_hit - hit0;
    println!("{hits} of {shots}; missed: {misses:#?}");
    assert!(misses.is_empty(), "{} missed: {misses:#?}", misses.len());
}

/// The same with the dummy running across (walking 4 m/s or sprinting 7.6 m/s sideways), as a client sees it: it aims
/// where the newest snapshot shows the dummy (its tick stamped in the shot), led by the
/// bullet's time of flight as a player leads, and the shot gets there 0 to 3 ticks later,
/// its ping telling as much. Every one hits.
#[test]
fn every_shot_at_a_running_dummy_where_a_snapshot_shows_it_hits() {
    for speed in [4.0, 7.6] {
        running(speed);
    }
}

fn running(speed: f32) {
    let (mut g, a, b) = game();
    let stances = [Stance::Stand, Stance::Crouch, Stance::Prone];
    let mut misses: Vec<String> = Vec::new();
    let hit0 = g.p(a).unwrap().shots_hit;
    let mut z = 0.0f32;
    let mut dir = 1.0f32;
    let run = |g: &mut Game, z: &mut f32, dir: &mut f32, x: f32, stance: Stance, late: u32| {
        // the dummy runs; the shooter stays
        *z += *dir * speed * TICK_DT;
        let p = g.pm(b).unwrap();
        p.body.pos = vec3(x, HIGH, *z);
        p.body.vel = vec3(0.0, 0.0, *dir * speed);
        p.body.stance = stance;
        p.yaw = 0.0;
        p.hp = 100.0;
        p.alive = true;
        let now = g.time;
        let s = g.pm(a).unwrap();
        s.body.pos = vec3(-25.0, HIGH, 0.0);
        s.body.vel = Vec3::ZERO;
        s.hp = 100.0;
        s.alive = true;
        s.ping = late as f32 * TICK_DT;
        s.interp = 0.0;
        s.shot_budget = 3.0;
        s.switch_end = now - 1.0;
        s.last_sprint = -100.0;
        s.weapons[0] = WState {
            id: WeaponId::Uar15,
            mag: 30,
            reserve: 90,
        };
        s.slot = 0;
        g.tick(TICK_DT);
        g.outbox.clear();
    };
    for k in 0..1000u32 {
        let dist = 2.0 + (k % 25) as f32 * 2.0;
        let stance = stances[(k / 25 % 3) as usize];
        let late = k / 75 % 4;
        let x = -25.0 + dist;
        // (it turns back between shots, not while one is on its way: a turn the shooter
        // cannot know of misses for anybody)
        if z.abs() > 6.0 {
            dir = -z.signum();
        }
        for _ in 0..3 {
            run(&mut g, &mut z, &mut dir, x, stance, late);
        }
        // what the client has: the newest snapshot
        let snap = g.snapshot_for(a);
        let seen = snap.tick;
        let shown = snap
            .players
            .iter()
            .find(|p| p.id == b)
            .map(|p| Vec3::from_array(p.pos))
            .expect("the dummy in the snapshot");
        // led by the time the bullet takes to get there, as a player leads
        let flight = dist / toon_shared::ballistics::Ballistics::of(WeaponId::Uar15).velocity;
        let lead = vec3(0.0, 0.0, dir * speed * flight);
        let aim = shown + lead + vec3(0.0, stance.height() * 0.62 * 0.8, 0.0);
        // the shot is on its way `late` ticks
        for _ in 0..late {
            run(&mut g, &mut z, &mut dir, x, stance, late);
        }
        let s = g.pm(a).unwrap();
        let eye = s.eye();
        let d = (aim - eye).normalize();
        s.yaw = yaw_of(d);
        s.pitch = d.y.asin();
        let before = s.shots_hit;
        g.handle(
            a,
            C2S::Fire {
                weapon: WeaponId::Uar15,
                origin: eye.to_array(),
                dirs: vec![d.to_array()],
                draw: 1.0,
                seen: seen as f64,
                at: f64::NAN,
                pull: next_pull(),
            },
        );
        for _ in 0..4 {
            run(&mut g, &mut z, &mut dir, x, stance, late);
        }
        if g.p(a).unwrap().shots_hit == before {
            misses.push(format!("{speed} m/s {dist} m {stance:?} {late} ticks late"));
        }
    }
    let hits = g.p(a).unwrap().shots_hit - hit0;
    println!("{speed} m/s: {hits} of 1000; missed: {misses:#?}");
    assert!(misses.is_empty(), "{} missed: {misses:#?}", misses.len());
}

/// A new pull of the trigger for every shot (single shots take one each).
fn next_pull() -> u16 {
    use std::sync::atomic::{AtomicU16, Ordering};
    static PULL: AtomicU16 = AtomicU16::new(0);
    PULL.fetch_add(1, Ordering::Relaxed).wrapping_add(1)
}
