//! Grenades in the hand: the fuse runs from the pin (`C2S::PullPin`) on the server's own
//! clock. A throw's cook counts only as long as the server saw the pin out; held past the
//! fuse it goes off in the hand; the pin put back, nothing happens. A molotov or a smoke
//! has no fuse to cook.

use glam::Vec3;
use toon_server::config::ServerConfig;
use toon_server::game::Game;
use toon_shared::consts::TICK_DT;
use toon_shared::protocol::{MatchState, C2S};
use toon_shared::weapons::{Nade, Tactical};
use toon_shared::{Mode, Team};

fn game() -> (Game, u8) {
    let cfg = ServerConfig {
        ready_check: false,
        bots: 0,
        spawn_protection: 0.0,
        data_dir: std::env::temp_dir()
            .join("tw-cook")
            .to_string_lossy()
            .into(),
        ..Default::default()
    };
    let mut g = Game::new(cfg);
    g.play_on(toon_shared::maps::test_yard(), Mode::Tdm);
    let me = g
        .connect(
            "127.0.0.1:5951".parse().unwrap(),
            "Гранатометник",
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
    ready(&mut g, me);
    (g, me)
}

/// Alive, on the ground, two frags and two flashbangs, the match on.
fn ready(g: &mut Game, me: u8) {
    g.state = MatchState::Playing;
    let at = g.map.spawns[0][0].pos;
    let p = g.pm(me).unwrap();
    p.alive = true;
    p.hp = toon_shared::consts::MAX_HEALTH;
    p.body.pos = at;
    p.protected_until = 0.0;
    p.grenades = 2;
    p.loadout.tactical = Tactical::Flash;
    p.smokes = 2;
    p.cook = None;
    g.grenades.clear();
}

fn wait(g: &mut Game, me: u8, secs: f32) {
    for _ in 0..(secs / TICK_DT).round() as usize {
        // (a lone player's match keeps ending: it stays on)
        g.state = MatchState::Playing;
        if let Some(p) = g.pm(me) {
            p.body.vel = Vec3::ZERO;
        }
        g.tick(TICK_DT);
        g.outbox.clear();
    }
}

fn throw(g: &mut Game, me: u8, nade: Nade, cook: f32) {
    g.state = MatchState::Playing;
    let eye = g.p(me).unwrap().eye();
    g.handle(
        me,
        C2S::Grenade {
            origin: eye.to_array(),
            dir: [0.0, 0.5, -1.0],
            cook,
            nade,
        },
    );
}

/// Seconds left on the newest grenade's fuse.
fn left(g: &Game) -> f32 {
    (g.grenades.last().expect("nothing thrown").explode_at - g.time) as f32
}

#[test]
fn a_cook_counts_only_as_long_as_the_server_saw_the_pin_out() {
    let (mut g, me) = game();
    let fuse = g.tuning.grenade.fuse;
    // held a second, said a second: a second off the fuse
    g.handle(me, C2S::PullPin(Nade::Frag));
    wait(&mut g, me, 1.0);
    throw(&mut g, me, Nade::Frag, 1.0);
    assert!((left(&g) - (fuse - 1.0)).abs() < 0.05, "{}", left(&g));
    // held a second, said three: no more than the second (and the network's slack)
    ready(&mut g, me);
    g.handle(me, C2S::PullPin(Nade::Frag));
    wait(&mut g, me, 1.0);
    throw(&mut g, me, Nade::Frag, 3.0);
    let l = left(&g);
    assert!(
        l > fuse - 1.2 && l < fuse - 1.0,
        "claimed a cook it never held: {l}"
    );
    // no pin seen: no cook at all
    ready(&mut g, me);
    throw(&mut g, me, Nade::Frag, 2.0);
    assert!((left(&g) - fuse).abs() < 0.01, "{}", left(&g));
    // never the whole fuse, however long it was held (a throw that just made it)
    ready(&mut g, me);
    g.handle(me, C2S::PullPin(Nade::Frag));
    wait(&mut g, me, fuse - 0.02);
    throw(&mut g, me, Nade::Frag, fuse + 5.0);
    assert!(left(&g) > 0.0 && left(&g) <= 0.06, "{}", left(&g));
    // a molotov or a smoke: no fuse to cook, the pin means nothing
    ready(&mut g, me);
    g.pm(me).unwrap().loadout.tactical = Tactical::Smoke;
    g.handle(me, C2S::PullPin(Nade::Smoke));
    assert!(g.p(me).unwrap().cook.is_none());
    wait(&mut g, me, 1.0);
    throw(&mut g, me, Nade::Smoke, 1.0);
    assert!((left(&g) - toon_shared::consts::SMOKE_FUSE).abs() < 0.01);
}

#[test]
fn held_past_its_fuse_a_grenade_goes_off_in_the_hand() {
    let (mut g, me) = game();
    let fuse = g.tuning.grenade.fuse;
    g.handle(me, C2S::PullPin(Nade::Frag));
    wait(&mut g, me, fuse - 0.2);
    assert!(g.grenades.is_empty(), "went off early");
    assert_eq!(g.p(me).unwrap().grenades, 2);
    wait(&mut g, me, 0.6);
    let p = g.p(me).unwrap();
    assert_eq!(p.grenades, 1, "the frag that blew up is gone");
    assert!(!p.alive || p.hp < 50.0, "a frag in the hand: hp {}", p.hp);
    assert!(p.cook.is_none());
    // a throw after that is not of the one that blew up (it would be the next frag)
    assert!(g.grenades.is_empty());

    // a flashbang too, sooner
    ready(&mut g, me);
    g.handle(me, C2S::PullPin(Nade::Flash));
    wait(&mut g, me, toon_shared::consts::FLASH_FUSE + 0.3);
    assert_eq!(
        g.p(me).unwrap().smokes,
        1,
        "the flashbang went off in the hand"
    );
}

#[test]
fn the_pin_put_back_nothing_goes_off() {
    let (mut g, me) = game();
    let fuse = g.tuning.grenade.fuse;
    g.handle(me, C2S::PullPin(Nade::Frag));
    wait(&mut g, me, 1.0);
    g.handle(me, C2S::PinBack);
    wait(&mut g, me, fuse + 1.0);
    let p = g.p(me).unwrap();
    assert!(p.alive && p.hp == toon_shared::consts::MAX_HEALTH);
    assert_eq!(p.grenades, 2);
    assert!(g.grenades.is_empty());
    // nor a pin for a kind it does not carry
    g.handle(me, C2S::PullPin(Nade::Molotov));
    assert!(g.p(me).unwrap().cook.is_none());
}
