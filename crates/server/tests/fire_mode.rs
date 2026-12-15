//! Fire modes on the server: a rifle or an SMG fires as long as its trigger is held unless
//! its player switched it to single shots (one per pull, `C2S::Fire::pull`) or a burst
//! (the burst's shots per pull); a semi-automatic gun fires one per pull whatever is chosen.

use toon_server::config::ServerConfig;
use toon_server::game::{Game, WState};
use toon_shared::consts::TICK_DT;
use toon_shared::protocol::{MatchState, C2S};
use toon_shared::weapons::{FireMode, WeaponId};
use toon_shared::{Mode, Team};

fn game() -> (Game, u8) {
    let cfg = ServerConfig {
        ready_check: false,
        bots: 0,
        spawn_protection: 0.0,
        data_dir: std::env::temp_dir()
            .join("tw-firemode")
            .to_string_lossy()
            .into(),
        ..Default::default()
    };
    let mut g = Game::new(cfg);
    g.play_on(toon_shared::maps::test_yard(), Mode::Tdm);
    let me = g
        .connect(
            "127.0.0.1:5961".parse().unwrap(),
            "Стрілець",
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
    g.state = MatchState::Playing;
    let at = g.map.spawns[0][0].pos;
    let p = g.pm(me).unwrap();
    p.alive = true;
    p.body.pos = at;
    p.protected_until = 0.0;
    (g, me)
}

/// `w` in hand, full; then shots from one pull after another (`pulls`, a little apart):
/// how many the server took.
fn shots(g: &mut Game, me: u8, w: WeaponId, pulls: &[u16]) -> usize {
    let now = g.time;
    let p = g.pm(me).unwrap();
    p.slot = 0;
    p.weapons[0] = WState {
        id: w,
        mag: 100,
        reserve: 0,
    };
    p.reload_end = None;
    p.switch_end = now - 1.0;
    p.last_sprint = -100.0;
    for &pull in pulls {
        // (a shot each tick or so, under any gun's rate)
        g.state = MatchState::Playing;
        g.pm(me).unwrap().shot_budget = 3.0;
        let eye = g.p(me).unwrap().eye();
        g.handle(
            me,
            C2S::Fire {
                weapon: w,
                origin: eye.to_array(),
                dirs: vec![[0.0, 1.0, 0.0]],
                draw: 1.0,
                seen: 0.0,
                at: f64::NAN,
                pull,
            },
        );
        g.tick(TICK_DT);
        g.outbox.clear();
    }
    100 - g.p(me).unwrap().weapons[0].mag as usize
}

fn choose(g: &mut Game, me: u8, w: WeaponId, mode: FireMode) {
    g.handle(me, C2S::FireMode { weapon: w, mode });
}

#[test]
fn a_rifle_fires_held_single_shots_one_per_pull_and_a_burst_its_shots() {
    let (mut g, me) = game();
    // automatic: the whole pull
    assert_eq!(shots(&mut g, me, WeaponId::Uar15, &[1, 1, 1, 1]), 4);
    // single: one per pull
    choose(&mut g, me, WeaponId::Uar15, FireMode::Single);
    assert_eq!(shots(&mut g, me, WeaponId::Uar15, &[2, 2, 2, 3, 3, 4]), 3);
    // (another gun keeps its own mode)
    assert_eq!(shots(&mut g, me, WeaponId::Vector, &[5, 5, 5]), 3);
    // a burst of three, where the gun has one
    let out = toon_server::admin::exec(&mut g, &format!("tune {}.burst 3", WeaponId::Uar15.key()));
    assert!(out.ends_with('3'), "{out}");
    choose(&mut g, me, WeaponId::Uar15, FireMode::Burst);
    assert_eq!(
        shots(&mut g, me, WeaponId::Uar15, &[6, 6, 6, 6, 6, 7, 7]),
        5
    );
    // back to automatic
    choose(&mut g, me, WeaponId::Uar15, FireMode::Auto);
    assert_eq!(shots(&mut g, me, WeaponId::Uar15, &[8, 8, 8]), 3);
}

#[test]
fn a_semi_automatic_gun_fires_once_a_pull_whatever_is_chosen() {
    let (mut g, me) = game();
    choose(&mut g, me, WeaponId::Fort17, FireMode::Auto);
    assert_eq!(shots(&mut g, me, WeaponId::Fort17, &[1, 1, 1, 2, 3, 3]), 3);
    // a machine gun has nothing but automatic: a chosen single counts for nothing
    choose(&mut g, me, WeaponId::Negev, FireMode::Single);
    assert_eq!(shots(&mut g, me, WeaponId::Negev, &[4, 4, 4]), 3);
}
