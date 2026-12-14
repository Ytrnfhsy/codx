//! The battle royale's load: what is carried weighs, a backpack (and a vest) gives the
//! room. Rounds come partly, whole items only, a broken vest leaves a player overloaded
//! (nothing dropped for them), the backpack stays on while what is carried would not fit
//! without it, and bots carry by the same rules.

use glam::{vec3, Vec3};
use toon_server::config::ServerConfig;
use toon_server::game::Game;
use toon_shared::consts::TICK_DT;
use toon_shared::inventory::{armor_durability, AmmoType};
use toon_shared::map::MapId;
use toon_shared::physics::Chute;
use toon_shared::protocol::{Item, ItemAction, LootKind, C2S};
use toon_shared::Mode;

/// A round on the island with us and bots, everybody out of the plane, standing still on
/// the ground far apart; our inventory empty.
fn round(port: u16) -> (Game, u8) {
    let cfg = ServerConfig {
        ready_check: false,
        data_dir: std::env::temp_dir()
            .join(format!("tw-brw{port}"))
            .to_string_lossy()
            .into(),
        ..Default::default()
    };
    let mut g = Game::new(cfg);
    g.cfg.br.bots = 4;
    g.cfg.br.max_players = 4;
    g.rng = toon_shared::rng::Rng::new(9);
    g.change_map(MapId::Island, Mode::Br);
    let v = toon_shared::consts::PROTOCOL_VERSION;
    let me = g
        .connect(format!("127.0.0.1:{port}").parse().unwrap(), "Я", "", v)
        .unwrap();
    g.handle(me, C2S::JoinTeam(None));
    for _ in 0..(60.0 / TICK_DT) as usize {
        tick(&mut g);
        if g.br.running {
            break;
        }
    }
    assert!(g.br.running);
    let ids: Vec<u8> = g.players.iter().flatten().map(|p| p.id).collect();
    for id in ids {
        g.handle(id, C2S::BrJump);
    }
    g.bots_passive = true;
    for _ in 0..(1.0 / TICK_DT) as usize {
        hold(&mut g);
        tick(&mut g);
    }
    let p = g.pm(me).unwrap();
    p.inv = Default::default();
    p.grenades = 0;
    p.smokes = 0;
    (g, me)
}

fn tick(g: &mut Game) {
    g.tick(TICK_DT);
    g.outbox.clear();
    g.shots.clear();
}

/// Everybody on the ground, 30 m apart.
fn hold(g: &mut Game) {
    let ground = |x: f32, z: f32| {
        g.world
            .terrain
            .as_ref()
            .map_or(0.0, |t| t.height(x, z).max(t.water))
    };
    let spots: Vec<(u8, Vec3)> = g
        .players
        .iter()
        .flatten()
        .map(|p| {
            let (x, z) = (p.id as f32 * 30.0 - 100.0, 100.0);
            (p.id, vec3(x, ground(x, z), z))
        })
        .collect();
    for (id, at) in spots {
        let Some(p) = g.pm(id) else { continue };
        if p.alive {
            p.body.pos = at;
            p.body.vel = Vec3::ZERO;
            p.body.chute = Chute::None;
            p.in_plane = false;
        }
    }
}

/// `amount` of `kind` at our feet, picked up: what is left on the ground.
fn pick(g: &mut Game, me: u8, kind: LootKind, amount: u16) -> u16 {
    let id = g.new_ent_id();
    let pos = g.p(me).unwrap().body.pos;
    g.br.loot.push(toon_server::br::Loot {
        id,
        kind,
        amount,
        pos,
    });
    assert!(g.br_pick(me, id));
    g.br.loot
        .iter()
        .find(|l| l.id == id)
        .map_or(0, |l| l.amount)
}

fn load(g: &Game, me: u8) -> (f32, f32) {
    let p = g.p(me).unwrap();
    let w = &g.tuning.br;
    (p.inv.load(w, p.grenades, p.smokes), p.inv.capacity(w))
}

fn item(g: &mut Game, me: u8, a: ItemAction) {
    g.pm(me).unwrap().item_budget = 10.0;
    g.br_item(me, a);
}

#[test]
fn rounds_come_in_part_items_only_whole() {
    let (mut g, me) = round(5601);
    // no backpack: 50; rockets weigh 15 — three of ten come, seven stay
    assert_eq!(pick(&mut g, me, LootKind::Ammo(AmmoType::Rocket), 10), 7);
    assert_eq!(g.p(me).unwrap().inv.ammo(AmmoType::Rocket), 3);
    // 5 left: a 10 medkit does not fit, a 2 bandage twice
    assert_eq!(pick(&mut g, me, LootKind::Medkit, 1), 1);
    assert_eq!(pick(&mut g, me, LootKind::Bandages, 5), 3);
    assert_eq!(g.p(me).unwrap().inv.bandages, 2);
    // rounds by the round: 1 left, pistol rounds 0.35 — two of them
    assert_eq!(pick(&mut g, me, LootKind::Ammo(AmmoType::Pistol), 15), 13);
    let (l, c) = load(&g, me);
    assert!(l <= c && c - l < 0.35, "{l} of {c}");
    // a backpack: room again
    assert_eq!(pick(&mut g, me, LootKind::Backpack(1), 1), 0);
    assert_eq!(pick(&mut g, me, LootKind::Medkit, 2), 0);
    assert_eq!(g.p(me).unwrap().inv.medkits, 2);
}

#[test]
fn grenades_are_things_of_their_own() {
    let (mut g, me) = round(5611);
    assert_eq!(pick(&mut g, me, LootKind::Frag, 2), 0);
    assert_eq!(pick(&mut g, me, LootKind::Smoke, 1), 0);
    let p = g.p(me).unwrap();
    assert_eq!((p.grenades, p.smokes), (2, 1));
    assert!((load(&g, me).0 - 28.0).abs() < 1e-3, "10 + 10 + 8");
    // a third frag: 22 left, it fits; a fourth does not (12)… it does: 12 ≥ 10
    assert_eq!(pick(&mut g, me, LootKind::Frag, 3), 1);
    assert_eq!(g.p(me).unwrap().grenades, 4);
    // thrown away: on the ground as frags
    item(&mut g, me, ItemAction::Drop(Item::Frags, 2));
    assert_eq!(g.p(me).unwrap().grenades, 2);
    assert!(g
        .br
        .loot
        .iter()
        .any(|l| l.kind == LootKind::Frag && l.amount == 2));
    // and a knocked out player's grenades go in their box as frags and smokes
    g.kill(me, None, toon_shared::weapons::Cause::Zone, false);
    let b = g.br.boxes.iter().find(|b| b.owner == me).expect("no box");
    assert!(b.items.contains(&(LootKind::Frag, 2)), "{:?}", b.items);
    assert!(b.items.contains(&(LootKind::Smoke, 1)), "{:?}", b.items);
}

#[test]
fn a_broken_vest_leaves_one_overloaded_with_nothing_dropped() {
    let (mut g, me) = round(5621);
    {
        let p = g.pm(me).unwrap();
        p.inv.backpack = 1;
        p.inv.armor = 1;
        p.inv.armor_hp = armor_durability(1);
    }
    // 150 + 50: 190 of rifle rounds
    assert_eq!(pick(&mut g, me, LootKind::Ammo(AmmoType::Rifle), 380), 0);
    let (l, c) = load(&g, me);
    assert_eq!((l, c), (190.0, 200.0));
    // the vest shot to pieces: 150 room for 190, and nothing falls out
    for _ in 0..20 {
        g.pm(me).unwrap().inv.soak(100.0, false);
    }
    let (l, c) = load(&g, me);
    assert_eq!((l, c), (190.0, 150.0), "overloaded, the rounds kept");
    // nothing more comes, not even a bandage
    assert_eq!(pick(&mut g, me, LootKind::Bandages, 1), 1);
    assert_eq!(pick(&mut g, me, LootKind::Ammo(AmmoType::Rifle), 30), 30);
    // gear that weighs nothing is still put on
    assert_eq!(pick(&mut g, me, LootKind::Helmet(1), 100), 0);
    // throwing some away: under again, things come again
    item(
        &mut g,
        me,
        ItemAction::Drop(Item::Ammo(AmmoType::Rifle), 100),
    );
    assert_eq!(pick(&mut g, me, LootKind::Bandages, 1), 0);
}

#[test]
fn the_backpack_stays_on_while_what_is_carried_would_not_fit() {
    let (mut g, me) = round(5631);
    g.pm(me).unwrap().inv.backpack = 2;
    assert_eq!(pick(&mut g, me, LootKind::Ammo(AmmoType::Rifle), 160), 0);
    // 80 carried, 50 without the backpack: it stays on, nothing falls out
    item(&mut g, me, ItemAction::Drop(Item::Backpack, 1));
    let p = g.p(me).unwrap();
    assert_eq!((p.inv.backpack, p.inv.ammo(AmmoType::Rifle)), (2, 160));
    let pos = g.p(me).unwrap().body.pos;
    let backpacks_here = |g: &Game| {
        g.br.loot
            .iter()
            .filter(|l| matches!(l.kind, LootKind::Backpack(_)) && l.pos.distance(pos) < 2.0)
            .count()
    };
    assert_eq!(backpacks_here(&g), 0);
    // down to 50: now it comes off
    item(
        &mut g,
        me,
        ItemAction::Drop(Item::Ammo(AmmoType::Rifle), 60),
    );
    item(&mut g, me, ItemAction::Drop(Item::Backpack, 1));
    assert_eq!(g.p(me).unwrap().inv.backpack, 0);
    assert_eq!(backpacks_here(&g), 1);
}

#[test]
fn a_spare_sight_off_a_gun_needs_room() {
    let (mut g, me) = round(5641);
    {
        let p = g.pm(me).unwrap();
        p.weapons[0] = toon_server::game::WState {
            id: toon_shared::weapons::WeaponId::Uar15,
            mag: 30,
            reserve: 0,
        };
        p.empty = 0b10;
        p.inv.sights[0] = 4;
    }
    // full to the brim: the 8× cannot go in the bag
    assert_eq!(pick(&mut g, me, LootKind::Ammo(AmmoType::Rifle), 100), 0);
    item(&mut g, me, ItemAction::DetachSight(0));
    assert_eq!(g.p(me).unwrap().inv.sights[0], 4, "no room for it");
    item(
        &mut g,
        me,
        ItemAction::Drop(Item::Ammo(AmmoType::Rifle), 10),
    );
    item(&mut g, me, ItemAction::DetachSight(0));
    let p = g.p(me).unwrap();
    assert_eq!((p.inv.sights[0], p.inv.spare_sights[3]), (0, 1));
}

#[test]
fn bots_carry_by_the_same_rules_and_shed_rounds_they_cannot_use() {
    let (mut g, _) = round(5651);
    let bot = g
        .players
        .iter()
        .flatten()
        .find(|p| p.is_bot() && p.alive)
        .map(|p| p.id)
        .unwrap();
    // a bot with no backpack and 45 of its 50 in rockets it has no launcher for
    {
        let p = g.pm(bot).unwrap();
        p.inv = Default::default();
        p.inv.ammo[AmmoType::Rocket.index()] = 3;
        p.grenades = 0;
        p.smokes = 0;
    }
    g.bots_passive = false;
    for _ in 0..(3.0 / TICK_DT) as usize {
        tick(&mut g);
    }
    let p = g.p(bot).unwrap();
    assert_eq!(p.inv.ammo(AmmoType::Rocket), 0, "the rockets kept");
    assert!(g
        .br
        .loot
        .iter()
        .any(|l| l.kind == LootKind::Ammo(AmmoType::Rocket) && l.amount == 3));
    // and it picks up no more than fits
    let (l, c) = load(&g, bot);
    assert!(l <= c + 1e-3, "{l} of {c}");
}

#[test]
fn the_weights_are_tuned_by_an_admin() {
    let (mut g, me) = round(5661);
    let out = toon_server::admin::exec(&mut g, "tune br");
    assert!(
        out.contains("capacity") && out.contains("50 / 150 / 200 / 250"),
        "{out}"
    );
    toon_server::admin::exec(&mut g, "tune br.capacity.0 100");
    toon_server::admin::exec(&mut g, "tune br.medkit 20");
    assert_eq!(g.tuning.br.capacity[0], 100.0);
    assert_eq!(g.tuning.br.medkit, 20.0);
    // 100 room, 20 a medkit: five of six
    assert_eq!(pick(&mut g, me, LootKind::Medkit, 6), 1);
    let out = toon_server::admin::exec(&mut g, "tune br.nonsense 3");
    assert!(out.contains("Невірний шлях"), "{out}");
    toon_server::admin::exec(&mut g, "tune reset br");
    assert_eq!(g.tuning.br, toon_shared::tuning::BrTuning::default());
}
