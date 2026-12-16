//! Sights and attachments between the guns, the backpack and the ground, as the
//! inventory's cells under each gun move them: off into the backpack (only while it has
//! room), onto a gun (only one it fits), swapped (the old one into the backpack, or onto
//! the ground when there is no room), from one gun to the other, dropped, and taken from
//! the ground straight onto a gun.

use glam::{vec3, Vec3};
use toon_server::config::ServerConfig;
use toon_server::game::{Game, WState};
use toon_shared::consts::TICK_DT;
use toon_shared::inventory::{
    AmmoType, MOD_COMPENSATOR, MOD_EXTMAG, MOD_GRIP, MOD_SUPPRESSOR, PORT_GRIP, PORT_MAG,
    PORT_MUZZLE, PORT_SIGHT,
};
use toon_shared::map::MapId;
use toon_shared::physics::Chute;
use toon_shared::protocol::{ItemAction, LootKind, C2S, ONTO_ANY, ONTO_BACKPACK, S2C};
use toon_shared::weapons::WeaponId;
use toon_shared::Mode;

/// A round on the island, everybody on the ground; we hold a UAR-15 (slot 1) and a
/// Glock (slot 2), the backpack empty, no backpack worn (6 cells).
fn round(port: u16) -> (Game, u8) {
    let cfg = ServerConfig {
        ready_check: false,
        data_dir: std::env::temp_dir()
            .join(format!("tw-bra{port}"))
            .to_string_lossy()
            .into(),
        ..Default::default()
    };
    let mut g = Game::new(cfg);
    g.cfg.br.bots = 2;
    g.cfg.br.max_players = 3;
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
    p.weapons[0] = WState {
        id: WeaponId::Uar15,
        mag: 30,
        reserve: 0,
    };
    p.weapons[1] = WState {
        id: WeaponId::Glock18,
        mag: 17,
        reserve: 0,
    };
    p.empty = 0;
    p.slot = 0;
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

/// An inventory action as the client sends it; what we are told in the middle of the
/// screen (None: nothing).
fn item(g: &mut Game, me: u8, a: ItemAction) -> Option<String> {
    g.outbox.clear();
    g.pm(me).unwrap().item_budget = 10.0;
    g.handle(me, C2S::Item(a));
    g.outbox.iter().find_map(|(_, m, _)| match m {
        S2C::Center { text, .. } => Some(text.clone()),
        _ => None,
    })
}

/// Every cell of the backpack taken (6 stacks of rifle rounds, no backpack).
fn fill(g: &mut Game, me: u8) {
    let p = g.pm(me).unwrap();
    p.inv.ammo[AmmoType::Rifle.index()] = 360;
}

/// Something lying `off` metres from our feet: its id.
fn lay(g: &mut Game, me: u8, kind: LootKind, off: f32) -> u16 {
    let id = g.new_ent_id();
    let pos = g.p(me).unwrap().body.pos + vec3(off, 0.0, 0.0);
    g.br.loot.push(toon_server::br::Loot {
        id,
        kind,
        amount: 1,
        pos,
    });
    id
}

/// How many of `kind` lie within 3 m of us (the map's own loot farther off left out).
fn on_ground(g: &Game, kind: LootKind) -> usize {
    let me = g
        .players
        .iter()
        .flatten()
        .find(|p| !p.is_bot())
        .unwrap()
        .body
        .pos;
    g.br.loot
        .iter()
        .filter(|l| l.kind == kind && l.pos.distance(me) < 3.0)
        .count()
}

/// The bug: "Attachments off, into the backpack" (the right button on a gun) takes them
/// off while there is room, and says why not when there is none (they stay on the gun).
#[test]
fn attachments_come_off_into_the_backpack_or_we_are_told_why_not() {
    let (mut g, me) = round(5701);
    {
        let p = g.pm(me).unwrap();
        p.inv.mods[0] = [MOD_SUPPRESSOR, 0, MOD_GRIP];
        p.inv.sights[0] = 3;
    }
    assert_eq!(item(&mut g, me, ItemAction::DetachMods(0)), None);
    let p = g.p(me).unwrap();
    assert_eq!(p.inv.mods[0], [0, 0, 0], "off the gun");
    assert_eq!(
        (
            p.inv.spare_mods[MOD_SUPPRESSOR as usize - 1],
            p.inv.spare_mods[MOD_GRIP as usize - 1]
        ),
        (1, 1),
        "in the backpack"
    );
    assert_eq!(item(&mut g, me, ItemAction::DetachSight(0)), None);
    let p = g.p(me).unwrap();
    assert_eq!((p.inv.sights[0], p.inv.spare_sights[2]), (0, 1));

    // no room: they stay on the gun, and we hear "no room"
    let (mut g, me) = round(5702);
    {
        let p = g.pm(me).unwrap();
        p.inv.mods[0] = [MOD_COMPENSATOR, MOD_EXTMAG, 0];
        p.inv.sights[0] = 2;
    }
    fill(&mut g, me);
    let said = item(&mut g, me, ItemAction::DetachMods(0)).unwrap_or_default();
    assert!(said.contains("Немає місця"), "{said:?}");
    let p = g.p(me).unwrap();
    assert_eq!(p.inv.mods[0], [MOD_COMPENSATOR, MOD_EXTMAG, 0]);
    assert_eq!(p.inv.spare_mods, [0; 4]);
    let said = item(&mut g, me, ItemAction::DetachSight(0)).unwrap_or_default();
    assert!(said.contains("Немає місця"), "{said:?}");
    assert_eq!(g.p(me).unwrap().inv.sights[0], 2);
}

/// One cell at a time: off into the backpack, or onto the ground.
#[test]
fn one_cell_off_into_the_backpack_or_onto_the_ground() {
    let (mut g, me) = round(5711);
    g.pm(me).unwrap().inv.mods[0] = [MOD_SUPPRESSOR, MOD_EXTMAG, MOD_GRIP];
    g.pm(me).unwrap().weapons[0].mag = 45;
    let detach = |port| ItemAction::Detach { slot: 0, port };
    assert_eq!(item(&mut g, me, detach(PORT_GRIP)), None);
    let p = g.p(me).unwrap();
    assert_eq!(
        p.inv.mods[0],
        [MOD_SUPPRESSOR, MOD_EXTMAG, 0],
        "only the grip"
    );
    assert_eq!(p.inv.spare_mods[MOD_GRIP as usize - 1], 1);
    // the extended magazine off: the extra rounds back in the bag
    item(&mut g, me, detach(PORT_MAG));
    let p = g.p(me).unwrap();
    assert_eq!(p.weapons[0].mag, 30);
    assert_eq!(p.inv.ammo(AmmoType::Rifle), 15);
    // nothing there: nothing happens
    assert_eq!(item(&mut g, me, detach(PORT_SIGHT)), None);
    // onto the ground
    item(
        &mut g,
        me,
        ItemAction::DropAttached {
            slot: 0,
            port: PORT_MUZZLE,
        },
    );
    assert_eq!(g.p(me).unwrap().inv.mods[0], [0, 0, 0]);
    assert_eq!(on_ground(&g, LootKind::Mod(MOD_SUPPRESSOR)), 1);
    // no room: the cell stays
    let (mut g, me) = round(5712);
    g.pm(me).unwrap().inv.mods[1] = [MOD_SUPPRESSOR, 0, 0];
    fill(&mut g, me);
    let said = item(
        &mut g,
        me,
        ItemAction::Detach {
            slot: 1,
            port: PORT_MUZZLE,
        },
    )
    .unwrap_or_default();
    assert!(said.contains("Немає місця"), "{said:?}");
    assert_eq!(g.p(me).unwrap().inv.mods[1][0], MOD_SUPPRESSOR);
}

/// From the backpack onto a gun: only one it fits; a cell taken is swapped (the old one
/// into the cell the new one left).
#[test]
fn from_the_backpack_onto_a_gun_it_fits() {
    let (mut g, me) = round(5721);
    {
        let p = g.pm(me).unwrap();
        p.inv.spare_mods[MOD_GRIP as usize - 1] = 1;
        p.inv.spare_mods[MOD_COMPENSATOR as usize - 1] = 1;
        p.inv.spare_sights[3] = 1;
        p.inv.mods[0][0] = MOD_SUPPRESSOR;
    }
    // a grip does not go on a pistol, an 8× scope neither
    let said = item(
        &mut g,
        me,
        ItemAction::AttachMod {
            kind: MOD_GRIP,
            slot: 1,
        },
    )
    .unwrap_or_default();
    assert!(said.contains("Не підходить"), "{said:?}");
    item(&mut g, me, ItemAction::AttachSight { level: 4, slot: 1 });
    let p = g.p(me).unwrap();
    assert_eq!((p.inv.mods[1], p.inv.sights[1]), ([0; 3], 0));
    assert_eq!(
        p.inv.spare_mods[MOD_GRIP as usize - 1],
        1,
        "still in the bag"
    );
    // onto the rifle
    item(
        &mut g,
        me,
        ItemAction::AttachMod {
            kind: MOD_GRIP,
            slot: 0,
        },
    );
    item(&mut g, me, ItemAction::AttachSight { level: 4, slot: 0 });
    // the muzzle taken: the compensator swaps the suppressor out, even with every cell
    // taken (the compensator's own cell is free for it)
    g.pm(me).unwrap().inv.ammo[AmmoType::Rifle.index()] = 60 * 3;
    assert_eq!(
        item(
            &mut g,
            me,
            ItemAction::AttachMod {
                kind: MOD_COMPENSATOR,
                slot: 0
            }
        ),
        None
    );
    let p = g.p(me).unwrap();
    assert_eq!(p.inv.mods[0], [MOD_COMPENSATOR, 0, MOD_GRIP]);
    assert_eq!(p.inv.sights[0], 4);
    assert_eq!(p.inv.spare_mods[MOD_SUPPRESSOR as usize - 1], 1);
    assert_eq!(p.inv.spare_mods[MOD_COMPENSATOR as usize - 1], 0);
    assert_eq!(on_ground(&g, LootKind::Mod(MOD_SUPPRESSOR)), 0);
}

/// From one gun onto the other: only if it fits there; what was there goes in the
/// backpack, or onto the ground (and we are told) when it has no room.
#[test]
fn from_one_gun_onto_the_other() {
    let (mut g, me) = round(5731);
    {
        let p = g.pm(me).unwrap();
        p.inv.mods[0] = [MOD_SUPPRESSOR, 0, MOD_GRIP];
        p.inv.sights[0] = 1;
        p.inv.sights[1] = 0;
    }
    let mv = |port| ItemAction::MoveAttached { from: 0, port };
    // the grip: the pistol takes none
    let said = item(&mut g, me, mv(PORT_GRIP)).unwrap_or_default();
    assert!(said.contains("Не підходить"), "{said:?}");
    assert_eq!(g.p(me).unwrap().inv.mods[0][2], MOD_GRIP);
    // the red dot and the suppressor do
    item(&mut g, me, mv(PORT_SIGHT));
    item(&mut g, me, mv(PORT_MUZZLE));
    let p = g.p(me).unwrap();
    assert_eq!((p.inv.sights, p.inv.mods[1][0]), ([0, 1], MOD_SUPPRESSOR));
    assert_eq!(p.inv.mods[0], [0, 0, MOD_GRIP]);
    // the pistol's muzzle taken, no room in the bag: the old one onto the ground
    g.pm(me).unwrap().inv.mods[0][0] = MOD_SUPPRESSOR;
    g.pm(me).unwrap().inv.mods[1][0] = MOD_SUPPRESSOR;
    fill(&mut g, me);
    let said = item(&mut g, me, mv(PORT_MUZZLE)).unwrap_or_default();
    assert!(said.contains("на землі"), "{said:?}");
    let p = g.p(me).unwrap();
    assert_eq!((p.inv.mods[0][0], p.inv.mods[1][0]), (0, MOD_SUPPRESSOR));
    assert_eq!(on_ground(&g, LootKind::Mod(MOD_SUPPRESSOR)), 1);
    // with no gun in the other hand: nothing
    let (mut g, me) = round(5732);
    g.pm(me).unwrap().empty = 0b10;
    g.pm(me).unwrap().inv.sights[0] = 1;
    item(&mut g, me, mv(PORT_SIGHT));
    assert_eq!(g.p(me).unwrap().inv.sights, [1, 0]);
}

/// From the ground: onto a gun it fits (the old one into the backpack, or onto the
/// ground when there is no room), into the backpack, or by the usual rules; not from
/// out of reach.
#[test]
fn from_the_ground_onto_a_gun_or_into_the_backpack() {
    let (mut g, me) = round(5741);
    let scope = lay(&mut g, me, LootKind::Sight(3), 0.5);
    // onto the pistol: a 2–4× does not fit it, it stays on the ground
    let said = item(
        &mut g,
        me,
        ItemAction::TakeLoot {
            ent: scope,
            onto: 1,
        },
    )
    .unwrap_or_default();
    assert!(said.contains("Не підходить"), "{said:?}");
    assert_eq!(on_ground(&g, LootKind::Sight(3)), 1);
    // onto the rifle
    assert_eq!(
        item(
            &mut g,
            me,
            ItemAction::TakeLoot {
                ent: scope,
                onto: 0
            }
        ),
        None
    );
    assert_eq!(g.p(me).unwrap().inv.sights[0], 3);
    assert_eq!(on_ground(&g, LootKind::Sight(3)), 0);
    // a better one over it, the bag full: the old one onto the ground, and we are told
    fill(&mut g, me);
    let better = lay(&mut g, me, LootKind::Sight(4), 0.5);
    let said = item(
        &mut g,
        me,
        ItemAction::TakeLoot {
            ent: better,
            onto: 0,
        },
    )
    .unwrap_or_default();
    assert!(said.contains("на землі"), "{said:?}");
    assert_eq!(g.p(me).unwrap().inv.sights[0], 4);
    assert_eq!(on_ground(&g, LootKind::Sight(3)), 1);
    assert_eq!(on_ground(&g, LootKind::Sight(4)), 0);
    // into the full backpack: no
    let grip = lay(&mut g, me, LootKind::Mod(MOD_GRIP), 0.5);
    let into = ItemAction::TakeLoot {
        ent: grip,
        onto: ONTO_BACKPACK,
    };
    let said = item(&mut g, me, into).unwrap_or_default();
    assert!(said.contains("Немає місця"), "{said:?}");
    assert_eq!(on_ground(&g, LootKind::Mod(MOD_GRIP)), 1);
    // with room: into the backpack, not onto the gun (whose grip place is free)
    g.pm(me).unwrap().inv.ammo[AmmoType::Rifle.index()] = 0;
    item(&mut g, me, into);
    let p = g.p(me).unwrap();
    assert_eq!(
        (p.inv.spare_mods[MOD_GRIP as usize - 1], p.inv.mods[0][2]),
        (1, 0)
    );
    assert_eq!(on_ground(&g, LootKind::Mod(MOD_GRIP)), 0);
    // by the usual rules (a double click): medkits into the backpack
    let kit = lay(&mut g, me, LootKind::Medkit, 0.5);
    item(
        &mut g,
        me,
        ItemAction::TakeLoot {
            ent: kit,
            onto: ONTO_ANY,
        },
    );
    assert_eq!(g.p(me).unwrap().inv.medkits, 1);
    // out of reach: not
    let far = lay(&mut g, me, LootKind::Mod(MOD_SUPPRESSOR), 2.95);
    let said = item(&mut g, me, ItemAction::TakeLoot { ent: far, onto: 0 }).unwrap_or_default();
    assert!(said.contains("Задалеко"), "{said:?}");
    assert_eq!(g.p(me).unwrap().inv.mods[0][0], 0);
    assert_eq!(on_ground(&g, LootKind::Mod(MOD_SUPPRESSOR)), 1);
}
