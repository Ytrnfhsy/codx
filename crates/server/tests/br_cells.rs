//! The battle royale's backpack as cells: a cell holds a stack of one kind, a backpack (and
//! a vest) gives the cells. Rounds come partly, whole items only, stacks are topped up
//! first, a broken vest leaves a player with more than fits (nothing dropped for them),
//! the backpack stays on while what is carried would not fit without it, and bots carry
//! by the same rules.

use glam::{vec3, Vec3};
use toon_server::config::ServerConfig;
use toon_server::game::Game;
use toon_shared::consts::TICK_DT;
use toon_shared::inventory::{armor_durability, AmmoType, Throwables};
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

/// Cells taken, and cells there are.
fn cells(g: &Game, me: u8) -> (u16, u16) {
    let p = g.p(me).unwrap();
    let w = &g.tuning.br;
    let t = Throwables {
        frags: p.grenades,
        smokes: p.smokes,
    };
    (p.inv.used(w, t), p.inv.cells(w))
}

fn item(g: &mut Game, me: u8, a: ItemAction) {
    g.pm(me).unwrap().item_budget = 10.0;
    g.br_item(me, a);
}

#[test]
fn stacks_are_topped_up_then_cells_taken() {
    let (mut g, me) = round(5601);
    // no backpack: 6 cells; 200 rifle rounds take 4 (60, 60, 60, 20)
    assert_eq!(pick(&mut g, me, LootKind::Ammo(AmmoType::Rifle), 200), 0);
    assert_eq!(cells(&g, me), (4, 6));
    // 50 more: 40 top the last stack up, 10 begin a fifth
    assert_eq!(pick(&mut g, me, LootKind::Ammo(AmmoType::Rifle), 50), 0);
    assert_eq!(cells(&g, me), (5, 6));
    // rockets: two a cell, one cell left — two of five come, three stay, and we are told
    g.outbox.clear();
    assert_eq!(pick(&mut g, me, LootKind::Ammo(AmmoType::Rocket), 5), 3);
    let told = g.outbox.iter().any(|(_, m, _)| {
        matches!(m, toon_shared::protocol::S2C::Center { text, .. } if text.contains("узято 2 з 5 — немає місця"))
    });
    assert!(told, "no «took 2 of 5»");
    assert_eq!(cells(&g, me), (6, 6));
    // full: a medkit does not come, but rifle rounds still top their last stack up
    assert_eq!(pick(&mut g, me, LootKind::Medkit, 1), 1);
    assert_eq!(pick(&mut g, me, LootKind::Ammo(AmmoType::Rifle), 60), 10);
    assert_eq!(g.p(me).unwrap().inv.ammo(AmmoType::Rifle), 300);
    // a backpack: cells again
    assert_eq!(pick(&mut g, me, LootKind::Backpack(1), 1), 0);
    assert_eq!(cells(&g, me), (6, 8));
    assert_eq!(pick(&mut g, me, LootKind::Medkit, 3), 0);
    assert_eq!(cells(&g, me), (8, 8), "three medkits: two cells");
}

#[test]
fn grenades_are_things_of_their_own() {
    let (mut g, me) = round(5611);
    assert_eq!(pick(&mut g, me, LootKind::Frag, 2), 0);
    assert_eq!(pick(&mut g, me, LootKind::Smoke, 1), 0);
    let p = g.p(me).unwrap();
    assert_eq!((p.grenades, p.smokes), (2, 1));
    assert_eq!(cells(&g, me), (2, 6));
    // three frags a cell: two more make a second
    assert_eq!(pick(&mut g, me, LootKind::Frag, 2), 0);
    assert_eq!(cells(&g, me), (3, 6));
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
fn a_broken_vest_leaves_one_over_with_nothing_dropped() {
    let (mut g, me) = round(5621);
    {
        let p = g.pm(me).unwrap();
        p.inv.backpack = 1;
        p.inv.armor = 1;
        p.inv.armor_hp = armor_durability(1);
    }
    // 8 + 2 cells: ten stacks of rifle rounds
    assert_eq!(pick(&mut g, me, LootKind::Ammo(AmmoType::Rifle), 600), 0);
    assert_eq!(cells(&g, me), (10, 10));
    // the vest shot to pieces: 8 cells for 10, and nothing falls out
    for _ in 0..20 {
        g.pm(me).unwrap().inv.soak(100.0, false);
    }
    assert_eq!(cells(&g, me), (10, 8), "over, the rounds kept");
    // nothing more comes, not even a bandage or a round
    assert_eq!(pick(&mut g, me, LootKind::Bandages, 1), 1);
    assert_eq!(pick(&mut g, me, LootKind::Ammo(AmmoType::Rifle), 30), 30);
    // gear that takes no cell is still put on
    assert_eq!(pick(&mut g, me, LootKind::Helmet(1), 100), 0);
    // throwing three stacks away: a cell free, things come again
    item(
        &mut g,
        me,
        ItemAction::Drop(Item::Ammo(AmmoType::Rifle), 180),
    );
    assert_eq!(pick(&mut g, me, LootKind::Bandages, 1), 0);
}

#[test]
fn the_backpack_stays_on_while_what_is_carried_would_not_fit() {
    let (mut g, me) = round(5631);
    g.pm(me).unwrap().inv.backpack = 2;
    // 8 cells of 10 taken; without the backpack there are 6
    assert_eq!(pick(&mut g, me, LootKind::Ammo(AmmoType::Rifle), 480), 0);
    item(&mut g, me, ItemAction::Drop(Item::Backpack, 1));
    let p = g.p(me).unwrap();
    assert_eq!((p.inv.backpack, p.inv.ammo(AmmoType::Rifle)), (2, 480));
    let pos = g.p(me).unwrap().body.pos;
    let backpacks_here = |g: &Game| {
        g.br.loot
            .iter()
            .filter(|l| matches!(l.kind, LootKind::Backpack(_)) && l.pos.distance(pos) < 2.0)
            .count()
    };
    assert_eq!(backpacks_here(&g), 0);
    // down to 6 stacks: now it comes off
    item(
        &mut g,
        me,
        ItemAction::Drop(Item::Ammo(AmmoType::Rifle), 120),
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
    // every cell taken: the 8× cannot go in the bag
    assert_eq!(pick(&mut g, me, LootKind::Ammo(AmmoType::Rifle), 360), 0);
    item(&mut g, me, ItemAction::DetachSight(0));
    assert_eq!(g.p(me).unwrap().inv.sights[0], 4, "no room for it");
    item(
        &mut g,
        me,
        ItemAction::Drop(Item::Ammo(AmmoType::Rifle), 60),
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
    // a bot with no backpack, all six cells full of rockets it has no launcher for
    {
        let p = g.pm(bot).unwrap();
        p.inv = Default::default();
        p.inv.ammo[AmmoType::Rocket.index()] = 12;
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
        .any(|l| l.kind == LootKind::Ammo(AmmoType::Rocket) && l.amount == 12));
    // and it picks up no more than fits
    let (used, n) = cells(&g, bot);
    assert!(used <= n, "{used} of {n}");
}

#[test]
fn the_cells_are_tuned_by_an_admin() {
    let (mut g, me) = round(5661);
    let out = toon_server::admin::exec(&mut g, "tune br");
    assert!(
        out.contains("cells") && out.contains("6 / 8 / 10 / 12"),
        "{out}"
    );
    toon_server::admin::exec(&mut g, "tune br.cells.0 2");
    toon_server::admin::exec(&mut g, "tune br.medkit 4");
    assert_eq!(g.tuning.br.cells[0], 2);
    assert_eq!(g.tuning.br.medkit, 4);
    // 2 cells of 4 medkits: eight of ten
    assert_eq!(pick(&mut g, me, LootKind::Medkit, 10), 2);
    let out = toon_server::admin::exec(&mut g, "tune br.nonsense 3");
    assert!(out.contains("Невірний шлях"), "{out}");
    toon_server::admin::exec(&mut g, "tune reset br");
    assert_eq!(g.tuning.br, toon_shared::tuning::BrTuning::default());
}

#[test]
fn an_admin_puts_loot_down_or_hands_it_over() {
    let (mut g, me) = round(5671);
    let out = toon_server::admin::exec_as(&mut g, Some(me), "give take rifle 400");
    assert!(out.contains("узято 360 з 400"), "{out}");
    let out = toon_server::admin::exec_as(&mut g, Some(me), "give loot backpack2");
    assert!(out.contains("на землі"), "{out}");
    assert!(g.br.loot.iter().any(|l| l.kind == LootKind::Backpack(2)));
}
