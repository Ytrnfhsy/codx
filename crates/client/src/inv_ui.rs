//! The battle royale inventory screen's state, and the order its cells are shown in.
//! Stacks of one kind merge by themselves (the server keeps counts), so dragging a cell
//! onto another only changes the order the kinds are shown in; the player's order is kept
//! in the settings.

use toon_shared::inventory::Bag;
use toon_shared::protocol::Item;

/// What the right button's menu is for.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Target {
    /// A cell: its kind and how many are in it.
    Cell(Bag, u16),
    /// The gun in a hand slot.
    Gun(u8),
    /// The vest, the helmet or the backpack.
    Wear(Item),
}

#[derive(Clone, Copy, Debug)]
pub struct Menu {
    pub target: Target,
    pub x: f32,
    pub y: f32,
}

/// A cell being dragged: what, how many, from where, and whether it has moved yet.
#[derive(Clone, Copy, Debug)]
pub struct Drag {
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

    #[test]
    fn a_drag_onto_the_ground_drops_the_cell_or_half() {
        assert_eq!(dropped(60, false), 60);
        assert_eq!(dropped(60, true), 30);
        assert_eq!(dropped(1, true), 1);
        assert_eq!(item_of(Bag::Frag), Item::Frags);
        assert_eq!(item_of(RIFLE), Item::Ammo(AmmoType::Rifle));
    }
}
