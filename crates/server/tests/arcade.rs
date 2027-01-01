//! The arcade modes played on the server: a siege from its first card to its end, the gun
//! ladder climbed, the points of Domination taken and scored.

use toon_server::config::ServerConfig;
use toon_server::game::{Dest, Game};
use toon_shared::arcade::{Card, Foe, ModeInfo, Twist, CLAW_STRIKE, LADDER, LADDER_STEPS};
use toon_shared::consts::{PROTOCOL_VERSION, TICK_DT};
use toon_shared::map::MapId;
use toon_shared::protocol::{MatchState, C2S, S2C};
use toon_shared::rng::Rng;
use toon_shared::weapons::{Cause, WeaponId, DEFAULT_CLASSES};
use toon_shared::{vec3, Mode, Team, Vec3};

fn game(map: MapId, mode: Mode, bots: usize) -> (Game, u8) {
    let mut cfg = ServerConfig {
        ready_check: false,
        bots,
        data_dir: std::env::temp_dir()
            .join(format!("tw-arcade-{}-{}", std::process::id(), mode.short()))
            .to_string_lossy()
            .into(),
        ..Default::default()
    };
    cfg.geoip = false;
    let mut g = Game::new(cfg);
    g.rng = Rng::new(77);
    g.change_map(map, mode);
    let me = g
        .connect(
            "127.0.0.1:7200".parse().unwrap(),
            "Гравець",
            "",
            PROTOCOL_VERSION,
        )
        .unwrap();
    g.handle(me, C2S::JoinTeam(None));
    g.handle(me, C2S::SetLoadout(DEFAULT_CLASSES[0].1));
    (g, me)
}

fn run(g: &mut Game, secs: f32) {
    for _ in 0..(secs / TICK_DT) as usize {
        g.tick(TICK_DT);
        g.outbox.clear();
    }
}

fn until(g: &mut Game, secs: f32, what: impl Fn(&Game) -> bool) -> bool {
    for _ in 0..(secs / TICK_DT) as usize {
        g.tick(TICK_DT);
        g.outbox.clear();
        if what(g) {
            return true;
        }
    }
    false
}

fn foes(g: &Game) -> Vec<u8> {
    g.players
        .iter()
        .flatten()
        .filter(|p| p.alive && p.team == Team::Axis)
        .map(|p| p.id)
        .collect()
}

/// `wave` asked for before the siege begins: it begins from that wave, and the next one from
/// the first again.
#[test]
fn a_siege_can_be_told_where_to_begin() {
    let (mut g, _) = game(MapId::Depot, Mode::Siege, 0);
    assert_ne!(g.state, MatchState::Playing);
    toon_server::admin::exec(&mut g, "set siegelives 9");
    toon_server::admin::exec(&mut g, "wave 12");
    assert!(until(&mut g, 40.0, |g| g.siege.fighting), "never began");
    assert_eq!((g.siege.wave, g.siege.lives, g.siege.from), (12, 9, 0));
}

/// Beats the wave by hand: every attacker is killed by `me` as it comes in.
fn beat_wave(g: &mut Game, me: u8) {
    assert!(until(g, 40.0, |g| g.siege.fighting), "no wave came");
    let wave = g.siege.wave;
    for _ in 0..3000 {
        if !g.siege.fighting {
            break;
        }
        if let Some(p) = g.pm(me) {
            p.hp = p.arcade.boost.max_hp;
        }
        for f in foes(g) {
            g.kill(f, Some(me), Cause::Weapon(WeaponId::Uar15), false);
        }
        g.tick(TICK_DT);
        g.outbox.clear();
    }
    assert!(!g.siege.fighting, "wave {wave} never ended");
    assert_eq!(g.siege.wave, wave + 1);
}

#[test]
fn a_siege_goes_wave_by_wave_with_cards_between() {
    let (mut g, me) = game(MapId::Depot, Mode::Siege, 0);
    assert!(until(&mut g, 20.0, |g| g.siege.wave == 1), "never began");
    assert_eq!(g.p(me).unwrap().team, Team::Allies);
    assert_eq!(g.p(me).unwrap().arcade.offer.len(), 3);
    assert!(foes(&g).is_empty(), "attackers in the break");
    // a card out of the offer's range does nothing; one of it is taken once
    g.handle(me, C2S::PickCard(9));
    assert_eq!(g.p(me).unwrap().arcade.offer.len(), 3);
    g.pm(me).unwrap().arcade.offer = vec![Card::Vitality, Card::Firepower, Card::Plating];
    g.handle(me, C2S::PickCard(0));
    g.handle(me, C2S::PickCard(1));
    let p = g.p(me).unwrap();
    assert_eq!(p.arcade.deck, vec![(Card::Vitality, 1)]);
    assert_eq!((p.arcade.boost.max_hp, p.hp), (125.0, 125.0));

    for w in 1..=5u16 {
        beat_wave(&mut g, me);
        // everybody of the squad is back on their feet, with a new offer
        run(&mut g, 1.0);
        assert!(g.p(me).unwrap().alive);
        assert_eq!(g.p(me).unwrap().arcade.offer.len(), 3, "after wave {w}");
    }
    // the fifth had a boss: a respawn more and a killstreak
    assert_eq!(g.siege.lives, g.cfg.siege.lives + 1);
    assert!(!g.p(me).unwrap().rewards.is_empty());
    assert!(g.siege.score > 0 && g.siege.killed > 30);
    // nobody is left over from the waves
    assert!(foes(&g).is_empty());
}

#[test]
fn the_field_never_holds_more_attackers_than_allowed() {
    let (mut g, me) = game(MapId::Market, Mode::Siege, 0);
    assert!(until(&mut g, 60.0, |g| g.siege.fighting));
    g.siege.wave = 12;
    g.siege.queue = vec![Foe::Runner; 40];
    let mut most = 0;
    for _ in 0..(20.0 / TICK_DT) as usize {
        if let Some(p) = g.pm(me) {
            p.hp = 1.0e6;
        }
        g.tick(TICK_DT);
        g.outbox.clear();
        most = most.max(foes(&g).len());
    }
    assert!((8..=g.cfg.siege.foes).contains(&most), "{most} at once");
}

#[test]
fn deaths_cost_respawns_and_the_last_one_ends_it() {
    let (mut g, me) = game(MapId::Depot, Mode::Siege, 0);
    assert!(until(&mut g, 60.0, |g| g.siege.fighting));
    let lives = g.siege.lives;
    for k in 0..lives {
        assert!(
            until(&mut g, 30.0, |g| g.p(me).unwrap().alive),
            "no return {k}"
        );
        assert_eq!(g.siege.lives, lives - k);
        g.kill(me, None, Cause::World, false);
    }
    assert!(until(&mut g, 30.0, |g| g.p(me).unwrap().alive));
    assert_eq!(g.siege.lives, 0);
    g.kill(me, None, Cause::World, false);
    g.tick(TICK_DT);
    assert_eq!(g.state, MatchState::PostMatch, "the siege goes on");
    // and a new one begins from the first wave
    g.outbox.clear();
    g.cfg.rotation = vec![toon_server::config::RotationEntry {
        map: "depot".into(),
        mode: "siege".into(),
    }];
    assert!(until(&mut g, 90.0, |g| g.siege.fighting));
    assert_eq!(g.siege.wave, 1);
    assert!(g.p(me).unwrap().arcade.deck.iter().map(|c| c.1).sum::<u8>() <= 1);
}

/// Left alone, bots play a siege to its end (the squad's one person stands still).
#[test]
fn a_siege_left_to_itself_ends() {
    let (mut g, _) = game(MapId::Cargo, Mode::Siege, 0);
    g.cfg.bot_skill = 0.7;
    assert!(
        until(&mut g, 1500.0, |g| g.state == MatchState::PostMatch),
        "wave {} after 25 minutes",
        g.siege.wave
    );
    assert!(g.siege.wave >= 1);
}

#[test]
fn people_always_defend_and_are_told_the_siege() {
    let (mut g, me) = game(MapId::Depot, Mode::Siege, 0);
    g.handle(me, C2S::JoinTeam(Some(Team::Axis)));
    assert_eq!(g.p(me).unwrap().team, Team::Allies);
    let mut told = None;
    let mut times = 0;
    for _ in 0..(10.0 / TICK_DT) as usize {
        g.tick(TICK_DT);
        for (to, m, _) in g.outbox.drain(..) {
            if let (Dest::One(to), S2C::Mode(i)) = (to, m) {
                assert_eq!(to, me);
                told = Some(i);
                times += 1;
            }
        }
    }
    let Some(ModeInfo::Siege(i)) = told else {
        panic!("told nothing")
    };
    assert_eq!((i.wave, i.offer.len()), (1, 3));
    assert!(times < 5, "told {times} times with nothing new");
}

#[test]
fn the_ladder_is_climbed_and_the_knife_wins() {
    let (mut g, me) = game(MapId::Depot, Mode::Gun, 6);
    assert!(until(&mut g, 30.0, |g| g.state == MatchState::Playing));
    let victim = |g: &Game| {
        g.players
            .iter()
            .flatten()
            .find(|p| p.alive && p.team == g.p(me).unwrap().team.enemy())
            .map(|p| p.id)
    };
    for (k, gun) in LADDER.iter().enumerate() {
        assert!(until(&mut g, 20.0, |g| g.p(me).unwrap().alive
            && victim(g).is_some()));
        let p = g.p(me).unwrap();
        assert_eq!((p.arcade.level as usize, p.weapons[0].id), (k, *gun));
        let v = victim(&g).unwrap();
        g.kill(v, Some(me), Cause::Weapon(*gun), false);
        assert_eq!(g.p(me).unwrap().arcade.level as usize, k + 1);
    }
    assert!(until(&mut g, 20.0, |g| victim(g).is_some()));
    // on the last step a shot does nothing, the knife ends it
    let v = victim(&g).unwrap();
    g.kill(v, Some(me), Cause::Weapon(WeaponId::Fort17), false);
    assert_eq!(g.state, MatchState::Playing);
    assert!(until(&mut g, 20.0, |g| victim(g).is_some()));
    let v = victim(&g).unwrap();
    let before = g.p(v).unwrap().arcade.level;
    g.kill(v, Some(me), Cause::Knife, false);
    assert_eq!(g.p(v).unwrap().arcade.level, before.saturating_sub(1));
    assert_eq!(g.state, MatchState::PostMatch);
    let mine = g.p(me).unwrap().team.index();
    assert_eq!(g.scores[mine], LADDER_STEPS as i32);
}

#[test]
fn a_point_is_taken_held_and_scores() {
    let (mut g, me) = game(MapId::Depot, Mode::Dom, 0);
    g.cfg.min_players = 1;
    g.cfg.bots = 2;
    g.bots_passive = true;
    assert!(until(&mut g, 30.0, |g| g.state == MatchState::Playing));
    let team = g.p(me).unwrap().team;
    // (the bots away: only we play for the points)
    let stand = |g: &mut Game, at: Vec3, secs: f32| {
        for _ in 0..(secs / TICK_DT) as usize {
            for p in g.players.iter_mut().flatten() {
                p.body.pos = if p.id == me {
                    at
                } else {
                    at + Vec3::new(0.0, 60.0, 0.0)
                };
                p.move_grace = 100.0;
            }
            g.tick(TICK_DT);
            g.outbox.clear();
        }
    };
    let b = g.dom.points[1].pos;
    if !g.p(me).unwrap().alive {
        assert!(until(&mut g, 10.0, |g| g.p(me).unwrap().alive));
    }
    stand(&mut g, b, 3.0);
    assert_eq!(g.dom.points[1].owner, None);
    assert_eq!(g.dom.points[1].taker, Some(team));
    stand(&mut g, b, 6.0);
    assert_eq!(g.dom.points[1].owner, Some(team));
    let was = g.scores[team.index()];
    stand(&mut g, b, 16.0);
    let got = g.scores[team.index()] - was;
    assert!((3..=4).contains(&got), "{got} in 16 s");
    // the limit ends it
    g.scores[team.index()] = g.cfg.dom.score_limit - 1;
    stand(&mut g, b, 6.0);
    assert_eq!(g.state, MatchState::PostMatch);
}

/// Every arena has three points apart from each other that bots do take.
#[test]
fn bots_fight_over_the_points_of_every_arena() {
    for map in MapId::ALL.into_iter().filter(|m| !m.is_br()) {
        let (mut g, _) = game(map, Mode::Dom, 10);
        for a in 0..3 {
            for b in a + 1..3 {
                let d = g.dom.points[a].pos.distance(g.dom.points[b].pos);
                assert!(d > 14.0, "{map:?}: points {a} and {b} are {d:.0} m apart");
            }
        }
        assert!(
            until(&mut g, 150.0, |g| g
                .dom
                .points
                .iter()
                .all(|p| p.owner.is_some())),
            "{map:?}: owners {:?}",
            g.dom.points.each_ref().map(|p| p.owner)
        );
    }
}

/// Bots climb the ladder on their own (no step where they cannot kill).
#[test]
fn bots_finish_a_gun_game() {
    let (mut g, _) = game(MapId::Wreck, Mode::Gun, 12);
    g.cfg.bot_skill = 0.8;
    until(&mut g, 700.0, |g| g.state == MatchState::PostMatch);
    let best = g.scores[0].max(g.scores[1]);
    assert!(best >= 8, "the best got to step {best}");
}

/// How sieges go for somebody who stands in cover's way of nobody and takes down whoever
/// they see, one each `pace` seconds, with cards picked blindly: the waves reached and how
/// long they take (a look at the balance, not a check).
#[test]
#[ignore]
fn siege_balance() {
    for map in [MapId::Depot, MapId::Market, MapId::Cargo, MapId::Wreck] {
        for pace in [4.0, 2.5, 1.5f32] {
            let (mut g, me) = game(map, Mode::Siege, 0);
            let (mut was, mut since, mut ready) = (0, 0.0, 0.0);
            let mut times = Vec::new();
            for k in 0..(2400.0 / TICK_DT) as usize {
                g.tick(TICK_DT);
                g.outbox.clear();
                let now = k as f32 * TICK_DT;
                if g.state == MatchState::PostMatch {
                    break;
                }
                g.handle(me, C2S::PickCard(0));
                let p = g.p(me).unwrap();
                if !p.alive {
                    ready = now + pace;
                } else if now > ready {
                    let eye = p.eye();
                    let hits = 1.0 / p.arcade.boost.dealt;
                    let seen = foes(&g)
                        .into_iter()
                        .find(|f| g.world.line_of_sight(eye, g.p(*f).unwrap().chest()));
                    if let Some(f) = seen {
                        // (as long as its health asks for)
                        ready = now + pace * hits * g.p(f).unwrap().hp / 100.0;
                        g.kill(f, Some(me), Cause::Weapon(WeaponId::Uar15), false);
                    }
                }
                if g.siege.fighting && was != g.siege.wave {
                    was = g.siege.wave;
                    since = now;
                } else if !g.siege.fighting && was != 0 && since > 0.0 {
                    times.push((now - since) as u32);
                    since = 0.0;
                }
            }
            println!("{map:?} {pace} s a kill: wave {} {times:?}", g.siege.wave);
        }
    }
}

/// A siege with one zombie, `gap` metres in front of the player.
fn with_zombie(gap: f32) -> (Game, u8, u8) {
    with_foe(Foe::Zombie, gap)
}

/// One attacker of this kind in front of us, `gap` metres off.
fn with_foe(kind: Foe, gap: f32) -> (Game, u8, u8) {
    let (mut g, me) = game(MapId::Depot, Mode::Siege, 0);
    assert!(until(&mut g, 60.0, |g| g.siege.fighting));
    g.siege.queue = vec![kind];
    for f in foes(&g) {
        g.kill(f, Some(me), Cause::Weapon(WeaponId::Uar15), false);
    }
    let zombie = |g: &Game| {
        foes(g)
            .into_iter()
            .find(|f| g.p(*f).unwrap().arcade.foe == Some(kind))
    };
    assert!(until(&mut g, 30.0, |g| zombie(g).is_some()), "no {kind:?}");
    let z = zombie(&g).unwrap();
    let at = g.p(me).unwrap().body.pos;
    let p = g.pm(z).unwrap();
    p.body.pos = at + vec3(0.0, 0.0, -gap);
    p.yaw = std::f32::consts::PI;
    p.history.clear();
    let p = g.pm(me).unwrap();
    p.hp = 500.0;
    p.protected_until = 0.0;
    (g, me, z)
}

/// For measuring: as many attackers at once as asked for, even for one person, for as long
/// as a measurement takes; and then as always.
#[test]
fn an_admin_may_ask_for_thirty_at_once() {
    let (mut g, me) = game(MapId::Depot, Mode::Siege, 0);
    toon_server::admin::exec(&mut g, "set siegefoes 31");
    assert_eq!(g.siege_foes, None);
    toon_server::admin::exec(&mut g, "set siegelives 9");
    toon_server::admin::exec(&mut g, "set siegefoes 30");
    toon_server::admin::exec(&mut g, "wave 12 zombies");
    assert!(until(&mut g, 60.0, |g| g.siege.fighting));
    let (mut sum, mut ticks, mut most) = (0, 0, 0);
    for k in 0..(35.0 / TICK_DT) as usize {
        g.tick(TICK_DT);
        g.outbox.clear();
        let n = foes(&g).len();
        most = most.max(n);
        // (the client warms up for 5 s before it measures)
        if k as f32 * TICK_DT > 5.0 {
            (sum, ticks) = (sum + n, ticks + 1);
        }
    }
    let mean = sum as f32 / ticks as f32;
    println!("{mean} at once on average");
    assert_eq!(most, 30);
    assert!(mean > 24.0, "{mean} at once on average");
    assert!(g.siege.fighting && g.p(me).is_some());
    toon_server::admin::exec(&mut g, "set siegefoes 0");
    for f in foes(&g) {
        g.kill(f, Some(me), Cause::Weapon(WeaponId::Uar15), false);
    }
    for _ in 0..(5.0 / TICK_DT) as usize {
        g.tick(TICK_DT);
        g.outbox.clear();
        assert!(foes(&g).len() <= g.cfg.siege.foes);
    }
}

/// The scene for measuring: all of them before the player from soon after the wave's start,
/// nobody is hurt, and the place is the same every time.
#[test]
fn a_parade_stands_before_the_player() {
    let mut places = Vec::new();
    for wait in [0.0, 3.0, 12.0] {
        let (mut g, me) = game(MapId::Depot, Mode::Siege, 0);
        // (in the game before the command, as the client is that sends it)
        run(&mut g, wait);
        toon_server::admin::exec(&mut g, "bots parade on");
        toon_server::admin::exec(&mut g, "set siegefoes 30");
        toon_server::admin::exec(&mut g, "wave 12 zombies");
        assert!(until(&mut g, 60.0, |g| g.siege.fighting));
        assert!(until(&mut g, 5.0, |g| foes(g).len() == 30));
        for _ in 0..(30.0 / TICK_DT) as usize {
            g.tick(TICK_DT);
            g.outbox.clear();
            assert_eq!(foes(&g).len(), 30);
        }
        let p = g.p(me).unwrap();
        assert!(p.alive && p.hp >= p.arcade.boost.max_hp);
        let ahead = toon_shared::look_dir(p.yaw, 0.0);
        for f in foes(&g) {
            let d = g.p(f).unwrap().body.pos - p.body.pos;
            assert!((5.0..20.0).contains(&d.dot(ahead)), "{d}");
        }
        places.push(p.body.pos);
    }
    for p in &places {
        assert!(p.distance(places[0]) < 0.1, "{places:?}");
    }
}

#[test]
fn an_admin_may_ask_for_a_horde() {
    let (mut g, _) = game(MapId::Depot, Mode::Siege, 0);
    toon_server::admin::exec(&mut g, "wave 6 zombies");
    assert!(until(&mut g, 60.0, |g| g.siege.fighting));
    assert_eq!((g.siege.wave, g.siege.twist), (6, Twist::Zombies));
    assert!(g.siege.queue.iter().all(|f| *f == Foe::Zombie));
    assert!(!g.siege.horde, "every wave after it too");
}

/// An armed zombie shoots (badly) and never claws.
#[test]
fn an_armed_zombie_shoots() {
    let (mut g, me, z) = with_foe(Foe::Gunner, 9.0);
    let p = g.p(z).unwrap();
    assert!(!p.holstered);
    assert_eq!(
        p.look(Mode::Siege, g.sides),
        toon_shared::skins::ZOMBIE_GUNNER
    );
    assert_eq!(p.build(Mode::Siege, g.sides), toon_shared::ray::Build::Big);
    let full = p.weapon().mag;
    let mut least = full;
    for _ in 0..(12.0 / TICK_DT) as usize {
        g.tick(TICK_DT);
        g.pm(me).unwrap().hp = 500.0;
        assert!(!g
            .outbox
            .iter()
            .any(|o| matches!(o.1, S2C::Melee { id } if id == z)));
        g.outbox.clear();
        if let Some(p) = g.p(z).filter(|p| p.alive) {
            least = least.min(p.weapon().mag);
        }
    }
    assert!(least < full, "not a shot");
}

/// Bots are the pack's characters only, whatever has been replaced in between.
#[test]
fn bots_have_no_bodies_of_their_own() {
    use toon_shared::skins;
    let (mut g, _) = game(MapId::Depot, Mode::Tdm, 0);
    for _ in 0..200 {
        let id = g.add_bot().expect("no room");
        let skin = g.p(id).unwrap().skin;
        assert!((1..skins::ZOMBIE_PLAYER).contains(&skin) && !skins::own_body(skin));
        g.players[id as usize] = None;
    }
}

/// In a siege the squad's people are seen as the characters they picked, with those
/// characters' hitboxes; bots of the squad are soldiers, and in the modes with two teams
/// everybody is what their team is.
#[test]
fn a_picked_character_is_seen_in_a_siege() {
    use toon_shared::{ray::Build, skins};
    let (mut g, me) = game(MapId::Depot, Mode::Siege, 0);
    g.handle(me, C2S::SetSkin(skins::ZOMBIE_PLAYER));
    run(&mut g, 1.0);
    let p = g.p(me).unwrap();
    assert_eq!(p.look(Mode::Siege, g.sides), skins::ZOMBIE_PLAYER);
    assert_eq!(p.build(Mode::Siege, g.sides), Build::Big);
    assert_eq!(p.look(Mode::Br, g.sides), skins::ZOMBIE_PLAYER);
    let teams = [skins::CYBER, skins::ROGUE];
    assert_eq!(p.look(Mode::Tdm, teams), skins::CYBER);
    for b in g.players.iter().flatten().filter(|p| p.is_bot()) {
        if b.team == Team::Allies {
            assert_eq!(b.look(Mode::Siege, g.sides), 0);
        }
    }
    // the looks of attackers cannot be asked for
    g.handle(me, C2S::SetSkin(skins::ZOMBIE));
    run(&mut g, 0.1);
    assert!(g.p(me).unwrap().skin < skins::count());
}

#[test]
fn a_zombie_walks_up_and_claws_but_never_shoots() {
    let (mut g, me, z) = with_zombie(1.2);
    let p = g.p(z).unwrap();
    assert!(p.holstered);
    assert_eq!(p.build(Mode::Siege, g.sides), toon_shared::ray::Build::Big);
    let (mut swung, mut hurt) = (None, None);
    for k in 0..(8.0 / TICK_DT) as usize {
        g.tick(TICK_DT);
        let now = k as f32 * TICK_DT;
        if g.outbox
            .iter()
            .any(|o| matches!(o.1, S2C::Melee { id } if id == z))
        {
            swung = swung.or(Some(now));
        }
        g.outbox.clear();
        if g.p(me).unwrap().hp < 500.0 {
            hurt = Some(now);
            break;
        }
    }
    let (swung, hurt) = (swung.expect("no swing"), hurt.expect("no blow"));
    assert_eq!(g.p(z).unwrap().shots_fired, 0);
    let late = hurt - swung;
    assert!((late - CLAW_STRIKE).abs() < 0.1, "{late} s after the swing");
}

/// The swing is a warning: whoever is out of reach by the blow is not hurt.
#[test]
fn a_step_back_saves_from_the_claws() {
    let (mut g, me, z) = with_zombie(1.2);
    assert!(until(&mut g, 8.0, |g| g
        .p(z)
        .unwrap()
        .arcade
        .claw
        .is_some()));
    assert_eq!(g.p(me).unwrap().hp, 500.0);
    let away = g.p(z).unwrap().body.pos + vec3(0.0, 0.0, 4.0);
    for _ in 0..(CLAW_STRIKE / TICK_DT) as usize + 2 {
        g.pm(me).unwrap().body.pos = away;
        g.tick(TICK_DT);
        g.outbox.clear();
    }
    assert!(g.p(z).unwrap().arcade.claw.is_none());
    assert_eq!(g.p(me).unwrap().hp, 500.0);
}

/// Two teams: all of one the same character, all of the other another one, with that
/// character's hitboxes; the clients are told, and the next match has other characters.
#[test]
fn a_team_is_made_of_one_character() {
    use toon_shared::{ray::Build, skins};
    for mode in [Mode::Tdm, Mode::Sab, Mode::Gun, Mode::Dom] {
        let (mut g, me) = game(MapId::Depot, mode, 7);
        let sides = g.sides;
        assert!(sides[0] != sides[1] && g.settings().sides == sides);
        // (whatever they picked for themselves)
        g.handle(me, C2S::SetSkin(skins::ROGUE));
        run(&mut g, 1.0);
        for p in g.players.iter().flatten().filter(|p| p.team.is_playing()) {
            assert_eq!(p.look(mode, sides), sides[p.team.index()]);
            assert_eq!(p.build(mode, sides), Build::Big);
        }
        g.outbox.clear();
        g.change_map(MapId::Depot, mode);
        assert!(g.sides != sides && g.sides != [sides[1], sides[0]]);
        let told = g.outbox.iter().find_map(|o| match &o.1 {
            S2C::MapChange { settings, .. } => Some(settings.sides),
            _ => None,
        });
        assert_eq!(told, Some(g.sides));
    }
    let (g, _) = game(MapId::Depot, Mode::Siege, 0);
    assert_eq!(g.sides, [0; 2]);
}
