//! The battle royale inventory screen's state, and the order its cells are shown in.
//! Stacks of one kind merge by themselves (the server keeps counts), so dragging a cell
//! onto another only changes the order the kinds are shown in; the player's order is kept
//! in the settings. Sights and attachments have cells of their own under each gun, a cell
//! for each place the gun has: what a drag or a double click between those, the backpack
//! and the ground asks the server for is decided here.

use toon_shared::inventory::{bag_fits, port_of, Bag, Inventory};
use toon_shared::protocol::{Item, ItemAction, ONTO_ANY, ONTO_BACKPACK};
use toon_shared::weapons::WeaponId;

/// What the right button's menu is for.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Target {
    /// A cell: its kind and how many are in it.
    Cell(Bag, u16),
    /// The gun in a hand slot.
    Gun(u8),
    /// A place on the gun in a hand slot (`inventory::PORT_*`), with what is there.
    Port(u8, u8),
    /// The vest, the helmet or the backpack.
    Wear(Item),
}

#[derive(Clone, Copy, Debug)]
pub struct Menu {
    pub target: Target,
    pub x: f32,
    pub y: f32,
}

/// Where a drag (or a click) starts: a backpack cell (its place in the grid), a place on
/// a gun, or something on the ground near by.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Src {
    Cell(u16),
    Port { slot: u8, port: u8 },
    Ground { ent: u16 },
}

/// Where a drag is let go.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Dst {
    Port { slot: u8, port: u8 },
    Backpack,
    Ground,
}

/// A place on a gun while something is dragged: it goes there, it does not (the right
/// place, not this gun), or it is not that kind of place (or the drag came from it).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fit {
    Yes,
    No,
    Other,
}

/// What the guns in the hand slots are (None: no gun there).
pub type Guns = [Option<WeaponId>; 2];

/// Whether `bag`, dragged from `src`, may be let go at `port` on the gun in `slot`.
pub fn port_fit(bag: Bag, src: Src, slot: u8, port: u8, guns: Guns) -> Fit {
    if port_of(bag) != Some(port) || src == (Src::Port { slot, port }) {
        return Fit::Other;
    }
    match guns[slot as usize & 1] {
        Some(w) if bag_fits(bag, w) => Fit::Yes,
        _ => Fit::No,
    }
}

/// What letting a drag go at `dst` asks the server for (None: nothing, or only the order
/// of the cells changes).
pub fn drop_action(d: &Drag, dst: Dst, guns: Guns) -> Option<ItemAction> {
    match (d.src, dst) {
        (src, Dst::Port { slot, port }) => {
            if port_fit(d.bag, src, slot, port, guns) != Fit::Yes {
                return None;
            }
            Some(match src {
                Src::Cell(_) => match d.bag {
                    Bag::Sight(level) => ItemAction::AttachSight { level, slot },
                    Bag::Mod(kind) => ItemAction::AttachMod { kind, slot },
                    _ => return None,
                },
                Src::Port { slot: from, .. } if from != slot => {
                    ItemAction::MoveAttached { from, port }
                }
                Src::Port { .. } => return None,
                Src::Ground { ent } => ItemAction::TakeLoot { ent, onto: slot },
            })
        }
        (Src::Port { slot, port }, Dst::Backpack) => Some(ItemAction::Detach { slot, port }),
        (Src::Ground { ent }, Dst::Backpack) => Some(ItemAction::TakeLoot {
            ent,
            onto: ONTO_BACKPACK,
        }),
        (Src::Cell(_), Dst::Ground) => Some(ItemAction::Drop(item_of(d.bag), dropped(d.n, d.half))),
        (Src::Port { slot, port }, Dst::Ground) => Some(ItemAction::DropAttached { slot, port }),
        _ => None,
    }
}

/// A double click: a backpack cell (`cell`: what is in it) is thrown away, its whole
/// stack; a sight or attachment on a gun taken off into the backpack; something on the
/// ground picked up.
pub fn double_click(src: Src, cell: Option<(Bag, u16)>) -> Option<ItemAction> {
    match src {
        Src::Cell(_) => cell.map(|(b, n)| ItemAction::Drop(item_of(b), n)),
        Src::Port { slot, port } => Some(ItemAction::Detach { slot, port }),
        Src::Ground { ent } => Some(ItemAction::TakeLoot {
            ent,
            onto: ONTO_ANY,
        }),
    }
}

/// Two presses this close (seconds) on the same thing are a double click.
pub const DOUBLE_CLICK: f64 = 0.35;

/// The right button's choices on a gun: what to take off it (the sight, the attachments,
/// each into the backpack), then throwing it away.
pub fn gun_menu(inv: &Inventory, slot: u8) -> Vec<(&'static str, ItemAction)> {
    use toon_shared::lang::t;
    let k = slot as usize & 1;
    let mut v = Vec::new();
    if inv.sights[k] > 0 {
        v.push((
            t("Зняти приціл у рюкзак", "Sight off, into the backpack"),
            ItemAction::DetachSight(slot),
        ));
    }
    if inv.mods[k].iter().any(|m| *m != 0) {
        v.push((
            t(
                "Зняти обвіси в рюкзак",
                "Attachments off, into the backpack",
            ),
            ItemAction::DetachMods(slot),
        ));
    }
    v.push((
        t("Викинути зброю", "Drop the gun"),
        ItemAction::Drop(Item::Weapon(slot), 1),
    ));
    v
}

/// The right button's choices on a place on a gun with something on it.
pub fn port_menu(inv: &Inventory, slot: u8, port: u8, guns: Guns) -> Vec<(String, ItemAction)> {
    use toon_shared::lang::t;
    let Some(b) = inv.on_port(slot as usize, port) else {
        return Vec::new();
    };
    let mut v = vec![(
        t("Зняти в рюкзак", "Off, into the backpack").to_string(),
        ItemAction::Detach { slot, port },
    )];
    let other = 1 - (slot & 1);
    if let Some(w) = guns[other as usize].filter(|w| bag_fits(b, *w)) {
        v.push((
            toon_shared::tr!(
                "На зброю {} ({})",
                "Onto gun {} ({})",
                other + 1,
                w.def().name()
            ),
            ItemAction::MoveAttached { from: slot, port },
        ));
    }
    v.push((
        t("Викинути", "Drop").to_string(),
        ItemAction::DropAttached { slot, port },
    ));
    v
}

/// A cell being dragged: what, how many, from where, and whether it has moved yet.
#[derive(Clone, Copy, Debug)]
pub struct Drag {
    /// What was taken: a backpack cell, a place on a gun, something on the ground.
    pub src: Src,
    pub bag: Bag,
    pub n: u16,
    pub from: (f32, f32),
    pub moved: bool,
    /// Shift was held while it was dragged: half of it.
    pub half: bool,
}

/// "Drop N…": how many of a kind, at most how many.
#[derive(Clone, Copy, Debug)]
pub struct Picker {
    pub bag: Bag,
    pub n: u16,
    pub max: u16,
}

#[derive(Default)]
pub struct InvUi {
    /// The last press of the left button: on what and when (for a double click).
    pub last_click: Option<(Src, f64)>,
    pub menu: Option<Menu>,
    pub drag: Option<Drag>,
    pub pick: Option<Picker>,
    /// The kinds in the order the player put them in (the rest after, in the backpack's
    /// own order).
    pub order: Vec<Bag>,
    /// The order changed: to be saved in the settings.
    pub order_changed: bool,
}

/// The order of the kinds: the player's, then the rest by type (ammunition, medicine,
/// grenades, sights and attachments).
fn full_order(order: &[Bag]) -> Vec<Bag> {
    let mut out: Vec<Bag> = Vec::new();
    for b in order.iter().copied().chain(Bag::all()) {
        if !out.contains(&b) {
            out.push(b);
        }
    }
    out
}

/// The cells as shown: each kind's stacks together, the kinds in the player's order.
pub fn arrange(stacks: &[(Bag, u16)], order: &[Bag]) -> Vec<(Bag, u16)> {
    full_order(order)
        .into_iter()
        .flat_map(|b| stacks.iter().filter(move |s| s.0 == b).copied())
        .collect()
}

/// `what` is shown before `before` from now on.
pub fn move_before(order: &mut Vec<Bag>, what: Bag, before: Bag) -> bool {
    if what == before {
        return false;
    }
    let mut o = full_order(order);
    o.retain(|b| *b != what);
    let at = o.iter().position(|b| *b == before).unwrap_or(o.len());
    o.insert(at, what);
    *order = o;
    true
}

/// What the server calls a kind in the backpack, to drop some of it.
pub fn item_of(b: Bag) -> Item {
    match b {
        Bag::Ammo(t) => Item::Ammo(t),
        Bag::Medkit => Item::Medkit,
        Bag::Bandage => Item::Bandages,
        Bag::Drink => Item::Drinks,
        Bag::Frag => Item::Frags,
        Bag::Molotov => Item::Molotovs,
        Bag::Smoke => Item::Smokes,
        Bag::Flash => Item::Flashes,
        Bag::Sight(l) => Item::Sight(l),
        Bag::Mod(k) => Item::Mod(k),
    }
}

/// How many a drag onto the ground drops: the cell, or half of it with Shift.
pub fn dropped(n: u16, half: bool) -> u16 {
    if half {
        (n / 2).max(1)
    } else {
        n
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use toon_shared::inventory::AmmoType;

    const RIFLE: Bag = Bag::Ammo(AmmoType::Rifle);

    #[test]
    fn a_kind_moved_shows_before_the_other_its_stacks_together() {
        let stacks = [(RIFLE, 60), (RIFLE, 20), (Bag::Medkit, 2), (Bag::Frag, 1)];
        // the backpack's own order: rounds, medicine, grenades
        assert_eq!(arrange(&stacks, &[]), stacks.to_vec());
        let mut order = Vec::new();
        assert!(move_before(&mut order, Bag::Frag, RIFLE));
        assert_eq!(
            arrange(&stacks, &order),
            vec![(Bag::Frag, 1), (RIFLE, 60), (RIFLE, 20), (Bag::Medkit, 2)]
        );
        // onto itself: nothing
        assert!(!move_before(&mut order, RIFLE, RIFLE));
        // "Tidy": back to the type order
        order.clear();
        assert_eq!(arrange(&stacks, &order), stacks.to_vec());
    }

    use toon_shared::inventory::{MOD_GRIP, MOD_SUPPRESSOR, PORT_GRIP, PORT_MUZZLE, PORT_SIGHT};

    const GUNS: Guns = [Some(WeaponId::Uar15), Some(WeaponId::Glock18)];

    fn drag(src: Src, bag: Bag) -> Drag {
        Drag {
            src,
            bag,
            n: 1,
            from: (0.0, 0.0),
            moved: true,
            half: false,
        }
    }

    /// The bug: the right button's "Attachments off, into the backpack" on a gun asks the
    /// server for exactly that (what then happens there is `br_attach.rs`'s test).
    #[test]
    fn the_gun_menu_takes_attachments_off_into_the_backpack() {
        let mut inv = Inventory::default();
        let acts = |inv: &Inventory| -> Vec<ItemAction> {
            gun_menu(inv, 1).into_iter().map(|a| a.1).collect()
        };
        assert_eq!(acts(&inv), vec![ItemAction::Drop(Item::Weapon(1), 1)]);
        inv.mods[1][2] = MOD_GRIP;
        inv.sights[1] = 1;
        assert_eq!(
            acts(&inv),
            vec![
                ItemAction::DetachSight(1),
                ItemAction::DetachMods(1),
                ItemAction::Drop(Item::Weapon(1), 1)
            ]
        );
        // one place: off, onto the other gun if it fits there, away
        let acts: Vec<ItemAction> = port_menu(&inv, 1, PORT_SIGHT, GUNS)
            .into_iter()
            .map(|a| a.1)
            .collect();
        assert_eq!(
            acts,
            vec![
                ItemAction::Detach {
                    slot: 1,
                    port: PORT_SIGHT
                },
                ItemAction::MoveAttached {
                    from: 1,
                    port: PORT_SIGHT
                },
                ItemAction::DropAttached {
                    slot: 1,
                    port: PORT_SIGHT
                },
            ]
        );
        assert!(
            port_menu(&inv, 0, PORT_SIGHT, GUNS).is_empty(),
            "nothing there"
        );
    }

    #[test]
    fn a_drag_lights_up_the_places_it_fits() {
        let grip = Bag::Mod(MOD_GRIP);
        let cell = Src::Cell(3);
        assert_eq!(port_fit(grip, cell, 0, PORT_GRIP, GUNS), Fit::Yes);
        assert_eq!(
            port_fit(grip, cell, 1, PORT_GRIP, GUNS),
            Fit::No,
            "a pistol"
        );
        assert_eq!(port_fit(grip, cell, 0, PORT_MUZZLE, GUNS), Fit::Other);
        assert_eq!(port_fit(Bag::Medkit, cell, 0, PORT_GRIP, GUNS), Fit::Other);
        assert_eq!(
            port_fit(grip, cell, 1, PORT_GRIP, [GUNS[0], None]),
            Fit::No,
            "no gun"
        );
        // a red dot fits both, a 4× only the rifle
        assert_eq!(port_fit(Bag::Sight(1), cell, 1, PORT_SIGHT, GUNS), Fit::Yes);
        assert_eq!(port_fit(Bag::Sight(3), cell, 1, PORT_SIGHT, GUNS), Fit::No);
        // the place it came from is not one to drop on
        let from = Src::Port {
            slot: 0,
            port: PORT_GRIP,
        };
        assert_eq!(port_fit(grip, from, 0, PORT_GRIP, GUNS), Fit::Other);
    }

    #[test]
    fn what_a_drag_asks_for() {
        let at = |slot, port| Dst::Port { slot, port };
        let sup = Bag::Mod(MOD_SUPPRESSOR);
        // from the backpack onto a gun it fits; not onto one it does not
        assert_eq!(
            drop_action(&drag(Src::Cell(0), sup), at(1, PORT_MUZZLE), GUNS),
            Some(ItemAction::AttachMod {
                kind: MOD_SUPPRESSOR,
                slot: 1
            })
        );
        assert_eq!(
            drop_action(&drag(Src::Cell(0), Bag::Sight(4)), at(1, PORT_SIGHT), GUNS),
            None
        );
        assert_eq!(
            drop_action(&drag(Src::Cell(0), Bag::Sight(4)), at(0, PORT_SIGHT), GUNS),
            Some(ItemAction::AttachSight { level: 4, slot: 0 })
        );
        // from a gun: into the backpack, onto the ground, onto the other gun
        let on = Src::Port {
            slot: 0,
            port: PORT_MUZZLE,
        };
        assert_eq!(
            drop_action(&drag(on, sup), Dst::Backpack, GUNS),
            Some(ItemAction::Detach {
                slot: 0,
                port: PORT_MUZZLE
            })
        );
        assert_eq!(
            drop_action(&drag(on, sup), Dst::Ground, GUNS),
            Some(ItemAction::DropAttached {
                slot: 0,
                port: PORT_MUZZLE
            })
        );
        assert_eq!(
            drop_action(&drag(on, sup), at(1, PORT_MUZZLE), GUNS),
            Some(ItemAction::MoveAttached {
                from: 0,
                port: PORT_MUZZLE
            })
        );
        assert_eq!(drop_action(&drag(on, sup), at(0, PORT_MUZZLE), GUNS), None);
        // from the ground: onto a gun, into the backpack; not onto the ground again
        let lying = Src::Ground { ent: 77 };
        assert_eq!(
            drop_action(&drag(lying, sup), at(0, PORT_MUZZLE), GUNS),
            Some(ItemAction::TakeLoot { ent: 77, onto: 0 })
        );
        assert_eq!(
            drop_action(&drag(lying, Bag::Medkit), Dst::Backpack, GUNS),
            Some(ItemAction::TakeLoot {
                ent: 77,
                onto: ONTO_BACKPACK
            })
        );
        assert_eq!(drop_action(&drag(lying, sup), Dst::Ground, GUNS), None);
        // a backpack cell onto the ground: the cell (half with Shift)
        let mut d = drag(Src::Cell(2), Bag::Medkit);
        d.n = 2;
        d.half = true;
        assert_eq!(
            drop_action(&d, Dst::Ground, GUNS),
            Some(ItemAction::Drop(Item::Medkit, 1))
        );
        // a cell onto the backpack: only the order changes, nothing is sent
        assert_eq!(drop_action(&d, Dst::Backpack, GUNS), None);
    }

    #[test]
    fn a_double_click_drops_takes_off_or_picks_up() {
        assert_eq!(
            double_click(Src::Cell(4), Some((RIFLE, 60))),
            Some(ItemAction::Drop(Item::Ammo(AmmoType::Rifle), 60))
        );
        assert_eq!(
            double_click(
                Src::Port {
                    slot: 1,
                    port: PORT_SIGHT
                },
                None
            ),
            Some(ItemAction::Detach {
                slot: 1,
                port: PORT_SIGHT
            })
        );
        assert_eq!(
            double_click(Src::Ground { ent: 9 }, None),
            Some(ItemAction::TakeLoot {
                ent: 9,
                onto: ONTO_ANY
            })
        );
    }

    #[test]
    fn a_drag_onto_the_ground_drops_the_cell_or_half() {
        assert_eq!(dropped(60, false), 60);
        assert_eq!(dropped(60, true), 30);
        assert_eq!(dropped(1, true), 1);
        assert_eq!(item_of(Bag::Frag), Item::Frags);
        assert_eq!(item_of(RIFLE), Item::Ammo(AmmoType::Rifle));
    }
}
