//! Picking things up and using the inventory: medkits, bandages, sights, attachments.

use super::*;
use crate::game::Player;
use toon_shared::interact::Kind;
use toon_shared::inventory::{bag_fits, port_of, Bag, Throwables};
use toon_shared::lang::{pick, Text};
use toon_shared::protocol::{ONTO_ANY, ONTO_BACKPACK};
use toon_shared::tuning::BrTuning;

/// What a move between a gun and the backpack is refused for.
const NO_ROOM: Text = ("Немає місця в рюкзаку", "No room in the backpack");

/// A sight or attachment as it lies on the ground.
fn loot_of(b: Bag) -> Option<LootKind> {
    match b {
        Bag::Sight(l) => Some(LootKind::Sight(l)),
        Bag::Mod(k) => Some(LootKind::Mod(k)),
        _ => None,
    }
}

/// A sight or attachment taken off a gun: into the backpack while it has room, otherwise
/// onto the ground (`out`). True if it went onto the ground.
fn stash_or_drop(p: &mut Player, wt: &BrTuning, b: Bag, out: &mut Vec<(LootKind, u16)>) -> bool {
    let g = Throwables {
        frags: p.grenades,
        smokes: p.smokes,
    };
    if p.inv.room(wt, g, b) > 0 && p.inv.stash(b) {
        return false;
    }
    if let Some(k) = loot_of(b) {
        out.push((k, 1));
    }
    true
}

impl Game {
    /// Picks up battle royale supplies with the use key (returns false if `ent` is not
    /// supplies). What does not fit stays on the ground; a better vest, helmet or
    /// backpack is put on and the old one is left in its place.
    pub fn br_pick(&mut self, id: u8, ent: u16) -> bool {
        let Some(i) = self.br.loot.iter().position(|l| l.id == ent) else {
            return false;
        };
        let l = self.br.loot[i];
        if !self.reaches(id, Kind::Loot, ent, l.pos) {
            return true;
        }
        let wt = self.tuning.br.clone();
        let Some(p) = self.players[id as usize].as_mut() else {
            return true;
        };
        // (as much as fits: the stacks topped up, then free cells)
        let room = |p: &Player, b: Bag| {
            let g = Throwables {
                frags: p.grenades,
                smokes: p.smokes,
            };
            p.inv.room(&wt, g, b)
        };
        let mut left = l.amount;
        // what it swaps out (dropped where the new one lay)
        let mut swapped: Option<(LootKind, u16)> = None;
        match l.kind {
            LootKind::Ammo(t) => {
                let take = l.amount.min(room(p, Bag::Ammo(t)));
                p.inv.ammo[t.index()] += take;
                left -= take;
                p.br_refresh_reserve();
            }
            LootKind::Armor(lv) => {
                let hp = armor_durability(lv) * l.amount as f32 / 100.0;
                if lv > p.inv.armor || lv == p.inv.armor && hp > p.inv.armor_hp + 1.0 {
                    if p.inv.armor > 0 {
                        let pct = (p.inv.armor_hp / armor_durability(p.inv.armor) * 100.0) as u16;
                        swapped = Some((LootKind::Armor(p.inv.armor), pct.max(1)));
                    }
                    p.inv.armor = lv;
                    p.inv.armor_hp = hp;
                    left = 0;
                }
            }
            LootKind::Helmet(lv) => {
                let hp = helmet_durability(lv) * l.amount as f32 / 100.0;
                if lv > p.inv.helmet || lv == p.inv.helmet && hp > p.inv.helmet_hp + 1.0 {
                    if p.inv.helmet > 0 {
                        let pct =
                            (p.inv.helmet_hp / helmet_durability(p.inv.helmet) * 100.0) as u16;
                        swapped = Some((LootKind::Helmet(p.inv.helmet), pct.max(1)));
                    }
                    p.inv.helmet = lv;
                    p.inv.helmet_hp = hp;
                    left = 0;
                }
            }
            LootKind::Backpack(lv) => {
                if lv > p.inv.backpack {
                    if p.inv.backpack > 0 {
                        swapped = Some((LootKind::Backpack(p.inv.backpack), 1));
                    }
                    p.inv.backpack = lv;
                    left = 0;
                }
            }
            LootKind::Sight(lv) => {
                // on the gun in hand if it fits and is better, otherwise on the other one
                let slot = p.slot as usize;
                let takes = |k: usize| {
                    let w = p.weapons[k];
                    !p.is_empty(k) && sight_fits(lv, w.id) && lv > p.inv.sights[k]
                };
                if let Some(k) = [slot, 1 - slot].into_iter().find(|k| takes(*k)) {
                    // the old one goes in the backpack, or on the ground if it is too heavy
                    let old = p.inv.sights[k];
                    p.inv.sights[k] = lv;
                    if old > 0 {
                        if room(p, Bag::Sight(old)) > 0 {
                            p.inv.stash_sight(old);
                        } else {
                            swapped = Some((LootKind::Sight(old), 1));
                        }
                    }
                    left = 0;
                } else if room(p, Bag::Sight(lv)) > 0 && p.inv.stash_sight(lv) {
                    // for a gun found later
                    left = 0;
                }
            }
            LootKind::Mod(kind) => {
                // on a gun in hand that takes it and has its place free, otherwise in the
                // backpack
                let slot = p.slot as usize;
                let place = mod_place(kind);
                let takes = |k: usize| {
                    !p.is_empty(k) && mod_fits(kind, p.weapons[k].id) && p.inv.mods[k][place] == 0
                };
                if let Some(k) = [slot, 1 - slot].into_iter().find(|k| takes(*k)) {
                    p.inv.mods[k][place] = kind;
                    left = 0;
                } else if room(p, Bag::Mod(kind)) > 0 && p.inv.stash_mod(kind) {
                    left = 0;
                }
            }
            LootKind::Medkit
            | LootKind::Bandages
            | LootKind::Drink
            | LootKind::Molotov
            | LootKind::Flash
            | LootKind::Frag
            | LootKind::Smoke => {
                // whole ones, as many as fit
                let bag = match l.kind {
                    LootKind::Medkit => Bag::Medkit,
                    LootKind::Bandages => Bag::Bandage,
                    LootKind::Drink => Bag::Drink,
                    LootKind::Molotov => Bag::Molotov,
                    LootKind::Flash => Bag::Flash,
                    LootKind::Frag => Bag::Frag,
                    _ => Bag::Smoke,
                };
                let fit = room(p, bag);
                let have = match l.kind {
                    LootKind::Medkit => &mut p.inv.medkits,
                    LootKind::Bandages => &mut p.inv.bandages,
                    LootKind::Drink => &mut p.inv.drinks,
                    LootKind::Molotov => &mut p.inv.molotovs,
                    LootKind::Flash => &mut p.inv.flashes,
                    LootKind::Frag => &mut p.grenades,
                    _ => &mut p.smokes,
                };
                let take = l.amount.min(fit).min(u8::MAX.saturating_sub(*have) as u16);
                *have += take as u8;
                left -= take;
            }
        }
        let human = !p.is_bot();
        let gear = matches!(
            l.kind,
            LootKind::Armor(_)
                | LootKind::Helmet(_)
                | LootKind::Backpack(_)
                | LootKind::Sight(_)
                | LootKind::Mod(_)
        );
        let taken = left < l.amount || swapped.is_some() || left == 0;
        if left == 0 {
            self.br.loot.remove(i);
        } else {
            self.br.loot[i].amount = left;
        }
        if let Some((kind, amount)) = swapped {
            let id2 = self.new_ent_id();
            self.br.loot.push(Loot {
                id: id2,
                kind,
                amount,
                pos: l.pos,
            });
        }
        if human {
            let name = l.kind.name();
            self.say(Dest::One(id), || S2C::Center {
                text: if taken && left > 0 && !gear {
                    // (part of it: the rest stays on the ground)
                    let got = l.amount - left;
                    tr!(
                        "{name}: узято {got} з {} — немає місця",
                        "{name}: took {got} of {} — no room",
                        l.amount
                    )
                } else if taken {
                    tr!("Підібрано: {name}", "Picked up: {name}")
                } else if gear {
                    if matches!(l.kind, LootKind::Sight(_)) {
                        t(
                            "Не підходить або вже є не гірший",
                            "Does not fit, or yours is no worse",
                        )
                    } else {
                        t("На тобі вже не гірше", "What you wear is no worse")
                    }
                    .into()
                } else {
                    t(
                        "Немає місця — потрібен більший рюкзак або викинь щось (I)",
                        "No room — get a bigger backpack or drop something (I)",
                    )
                    .into()
                },
                secs: 1.2,
            });
        }
        true
    }

    /// Starts using a medkit (it takes a few seconds; shooting puts it away).
    pub fn br_use_medkit(&mut self, id: u8) {
        self.br_use(id, USE_MEDKIT);
    }

    /// Starts using a medkit, a bandage or an energy drink.
    pub fn br_use(&mut self, id: u8, what: u8) {
        if self.mode != Mode::Br || self.seat_of(id).is_some_and(|s| s.1 == 0) {
            return;
        }
        let Some(p) = self.pm(id) else { return };
        if !p.alive || p.downed || p.inv.healing > 0.0 {
            return;
        }
        let (ok, time) = match what {
            USE_MEDKIT => (p.inv.medkits > 0 && p.hp < MAX_HEALTH, MEDKIT_TIME),
            USE_BANDAGE => (p.inv.bandages > 0 && p.hp < BANDAGE_MAX, BANDAGE_TIME),
            USE_DRINK => (p.inv.drinks > 0 && p.inv.boost < 100.0, DRINK_TIME),
            _ => (false, 0.0),
        };
        if ok {
            p.inv.healing = time;
            p.inv.using = what;
        }
    }

    /// The inventory screen: throwing things away and moving sights between the guns
    /// and the backpack.
    pub fn br_item(&mut self, id: u8, action: ItemAction) {
        // (the warm-up too: what can be picked up there can be thrown away)
        if self.mode != Mode::Br {
            return;
        }
        {
            let Some(p) = self.players[id as usize].as_mut() else {
                return;
            };
            if !p.alive || p.in_plane || p.item_budget < 1.0 {
                return;
            }
            p.item_budget -= 1.0;
        }
        // something lying near by: in reach (as for the use key), by the usual rules or
        // onto a gun or into the backpack
        let mut lying: Option<Loot> = None;
        if let ItemAction::TakeLoot { ent, onto } = action {
            if onto == ONTO_ANY {
                self.br_pick(id, ent);
                return;
            }
            let Some(l) = self.br.loot.iter().find(|l| l.id == ent).copied() else {
                return;
            };
            if !self.reaches(id, Kind::Loot, ent, l.pos) {
                if self.p(id).is_some_and(|p| !p.is_bot()) {
                    self.say(Dest::One(id), || S2C::Center {
                        text: t("Задалеко — підійди ближче", "Too far — come closer").into(),
                        secs: 1.4,
                    });
                }
                return;
            }
            if !matches!(l.kind, LootKind::Sight(_) | LootKind::Mod(_)) {
                // (anything else goes where the use key would put it)
                self.br_pick(id, ent);
                return;
            }
            lying = Some(l);
        }
        let Some(p) = self.players[id as usize].as_mut() else {
            return;
        };
        let wt = self.tuning.br.clone();
        let room = |p: &Player, b: Bag| {
            let g = Throwables {
                frags: p.grenades,
                smokes: p.smokes,
            };
            p.inv.room(&wt, g, b)
        };
        let mut refused: Option<Text> = None;
        p.br_sync_ammo();
        // things land a step in front
        let at = p.body.pos + look_dir(p.yaw, 0.0) * 0.9;
        let mut out: Vec<(LootKind, u16)> = Vec::new();
        let mut gun: Option<WState> = None;
        // a sight or attachment that went onto the ground for want of room, to be told
        let mut fell: Option<Bag> = None;
        // the thing taken from the ground (removed from it once done)
        let mut taken: Option<u16> = None;
        // what does not fit the gun it was put on
        let mut misfit = false;
        match action {
            ItemAction::Drop(item, n) => match item {
                Item::Ammo(t) => {
                    let n = n.min(p.inv.ammo(t));
                    if n > 0 {
                        p.inv.ammo[t.index()] -= n;
                        out.push((LootKind::Ammo(t), n));
                    }
                }
                Item::Medkit => {
                    let n = (n as u8).min(p.inv.medkits);
                    if n > 0 {
                        p.inv.medkits -= n;
                        p.inv.healing = 0.0;
                        out.push((LootKind::Medkit, n as u16));
                    }
                }
                Item::Armor if p.inv.armor > 0 => {
                    let pct = (p.inv.armor_hp / armor_durability(p.inv.armor) * 100.0) as u16;
                    out.push((LootKind::Armor(p.inv.armor), pct.max(1)));
                    p.inv.armor = 0;
                    p.inv.armor_hp = 0.0;
                }
                Item::Helmet if p.inv.helmet > 0 => {
                    let pct = (p.inv.helmet_hp / helmet_durability(p.inv.helmet) * 100.0) as u16;
                    out.push((LootKind::Helmet(p.inv.helmet), pct.max(1)));
                    p.inv.helmet = 0;
                    p.inv.helmet_hp = 0.0;
                }
                Item::Backpack if p.inv.backpack > 0 => {
                    // only if what is carried fits without it (what to leave is the
                    // player's choice, not ours)
                    let mut bare = p.inv;
                    bare.backpack = 0;
                    let g = Throwables {
                        frags: p.grenades,
                        smokes: p.smokes,
                    };
                    if bare.used(&wt, g) <= bare.cells(&wt) {
                        out.push((LootKind::Backpack(p.inv.backpack), 1));
                        p.inv.backpack = 0;
                    } else {
                        refused = Some((
                            "Без рюкзака все не вміститься в клітинки — спершу викинь зайве",
                            "It will not all fit in the cells without the backpack — drop something first",
                        ));
                    }
                }
                Item::Sight(l) if (1..=MAX_SIGHT).contains(&l) => {
                    let k = l as usize - 1;
                    if p.inv.spare_sights[k] > 0 {
                        p.inv.spare_sights[k] -= 1;
                        out.push((LootKind::Sight(l), 1));
                    }
                }
                Item::Bandages
                | Item::Drinks
                | Item::Molotovs
                | Item::Flashes
                | Item::Frags
                | Item::Smokes => {
                    let (have, kind) = match item {
                        Item::Bandages => (&mut p.inv.bandages, LootKind::Bandages),
                        Item::Drinks => (&mut p.inv.drinks, LootKind::Drink),
                        Item::Molotovs => (&mut p.inv.molotovs, LootKind::Molotov),
                        Item::Flashes => (&mut p.inv.flashes, LootKind::Flash),
                        Item::Frags => (&mut p.grenades, LootKind::Frag),
                        _ => (&mut p.smokes, LootKind::Smoke),
                    };
                    let n = (n as u8).min(*have);
                    if n > 0 {
                        *have -= n;
                        p.inv.healing = 0.0;
                        out.push((kind, n as u16));
                    }
                }
                Item::Mod(m) if MODS.contains(&m) => {
                    let k = m as usize - 1;
                    if p.inv.spare_mods[k] > 0 {
                        p.inv.spare_mods[k] -= 1;
                        out.push((LootKind::Mod(m), 1));
                    }
                }
                Item::Weapon(k) if k < 2 => {
                    let (k, other) = (k as usize, 1 - k as usize);
                    if !p.is_empty(k) {
                        let w = p.weapons[k];
                        gun = Some(WState { reserve: 0, ..w });
                        p.weapons[k] = WState {
                            id: WeaponId::Glock18,
                            mag: 0,
                            reserve: 0,
                        };
                        p.empty |= 1 << k;
                        // (what was on it goes in the bag while it fits, else down with it)
                        let l = std::mem::take(&mut p.inv.sights[k]);
                        if l > 0 && !(room(p, Bag::Sight(l)) > 0 && p.inv.stash_sight(l)) {
                            out.push((LootKind::Sight(l), 1));
                        }
                        for m in std::mem::take(&mut p.inv.mods[k]) {
                            if m != 0 && !(room(p, Bag::Mod(m)) > 0 && p.inv.stash_mod(m)) {
                                out.push((LootKind::Mod(m), 1));
                            }
                        }
                        if p.slot as usize == k {
                            p.slot = other as u8;
                            p.reload_end = None;
                            p.switch_end = self.time + 0.4;
                        }
                    }
                }
                _ => {}
            },
            ItemAction::AttachSight { level, slot } => {
                attach(
                    p,
                    &wt,
                    slot as usize,
                    Bag::Sight(level),
                    true,
                    &mut out,
                    &mut fell,
                    &mut misfit,
                );
            }
            ItemAction::AttachMod { kind, slot } => {
                attach(
                    p,
                    &wt,
                    slot as usize,
                    Bag::Mod(kind),
                    true,
                    &mut out,
                    &mut fell,
                    &mut misfit,
                );
            }
            ItemAction::Detach { slot, port } => {
                let k = slot as usize;
                if let Some(b) = p.inv.on_port(k, port).filter(|_| k < 2) {
                    if room(p, b) > 0 {
                        p.inv.take_port(k, port);
                        p.inv.stash(b);
                    } else {
                        refused = Some(NO_ROOM);
                    }
                }
            }
            ItemAction::DropAttached { slot, port } => {
                if slot < 2 {
                    if let Some(l) = p.inv.take_port(slot as usize, port).and_then(loot_of) {
                        out.push((l, 1));
                    }
                }
            }
            ItemAction::MoveAttached { from, port } => {
                let (a, z) = (from as usize, 1 - (from as usize & 1));
                if let Some(b) = p.inv.on_port(a, port).filter(|_| a < 2) {
                    if !p.is_empty(z) && bag_fits(b, p.weapons[z].id) {
                        p.inv.take_port(a, port);
                        attach(p, &wt, z, b, false, &mut out, &mut fell, &mut misfit);
                    } else {
                        misfit = true;
                    }
                }
            }
            ItemAction::TakeLoot { onto, .. } => {
                if let Some(l) = lying {
                    let b = match l.kind {
                        LootKind::Sight(lv) => Bag::Sight(lv),
                        LootKind::Mod(k) => Bag::Mod(k),
                        _ => unreachable!("taken by br_pick above"),
                    };
                    if onto == ONTO_BACKPACK {
                        if room(p, b) > 0 && p.inv.stash(b) {
                            taken = Some(l.id);
                        } else {
                            refused = Some(NO_ROOM);
                        }
                    } else if onto < 2
                        && attach(
                            p,
                            &wt,
                            onto as usize,
                            b,
                            false,
                            &mut out,
                            &mut fell,
                            &mut misfit,
                        )
                    {
                        taken = Some(l.id);
                    }
                }
            }
            ItemAction::DetachMods(slot) => {
                let k = slot as usize;
                if k < 2 {
                    for place in 0..3 {
                        let m = p.inv.mods[k][place];
                        if m == 0 {
                            continue;
                        }
                        if room(p, Bag::Mod(m)) > 0 && p.inv.stash_mod(m) {
                            p.inv.mods[k][place] = 0;
                        } else {
                            refused = Some(NO_ROOM);
                        }
                    }
                }
            }
            ItemAction::DetachSight(slot) => {
                let k = slot as usize;
                let l = if k < 2 { p.inv.sights[k] } else { 0 };
                if l > 0 {
                    if room(p, Bag::Sight(l)) > 0 && p.inv.stash_sight(l) {
                        p.inv.sights[k] = 0;
                    } else {
                        refused = Some(NO_ROOM);
                    }
                }
            }
        }
        // a magazine holding more than it may now: the extra rounds go back in the bag
        for k in 0..2 {
            let w = p.weapons[k];
            let cap = mag_size(self.tuning.weapon(w.id).mag, p.inv.has_mod(k, MOD_EXTMAG));
            if w.mag > cap {
                // (back in the bag whatever it weighs: they were carried already)
                p.weapons[k].mag = cap;
                p.inv.ammo[AmmoType::of(w.id).index()] += w.mag - cap;
            }
        }
        p.br_refresh_reserve();
        let human = !p.is_bot();
        if misfit && refused.is_none() {
            refused = Some(("Не підходить до цієї зброї", "Does not fit this gun"));
        }
        if let Some(why) = refused.filter(|_| human) {
            self.say(Dest::One(id), || S2C::Center {
                text: pick(why).to_string(),
                secs: 1.6,
            });
        } else if let Some(b) = fell.filter(|_| human) {
            let name = b.name();
            self.say(Dest::One(id), || S2C::Center {
                text: tr!(
                    "Немає місця в рюкзаку — {name} на землі",
                    "No room in the backpack — {name} is on the ground"
                ),
                secs: 2.0,
            });
        }
        if let Some(e) = taken {
            self.br.loot.retain(|l| l.id != e);
        }
        for (kind, n) in out {
            self.br_drop_loot(kind, n, at);
        }
        if let Some(w) = gun {
            self.drop_weapon(w, at);
        }
    }
}

/// Puts `b` on the gun in `slot` at its place, if it fits there: out of the backpack first
/// when `spare` (its cell is then free for the one coming off). What was there goes in the
/// backpack, or onto the ground when there is no room (`fell`). False if it does not fit.
#[allow(clippy::too_many_arguments)]
fn attach(
    p: &mut Player,
    wt: &BrTuning,
    slot: usize,
    b: Bag,
    spare: bool,
    out: &mut Vec<(LootKind, u16)>,
    fell: &mut Option<Bag>,
    misfit: &mut bool,
) -> bool {
    let Some(port) = port_of(b) else { return false };
    if slot > 1 || p.is_empty(slot) || !bag_fits(b, p.weapons[slot].id) {
        *misfit = true;
        return false;
    }
    if spare && !p.inv.take_spare(b) {
        return false;
    }
    if !spare && matches!(b, Bag::Sight(l) if l == 0 || l > MAX_SIGHT) {
        return false;
    }
    let old = p.inv.take_port(slot, port);
    p.inv.set_port(slot, b);
    if let Some(o) = old {
        if stash_or_drop(p, wt, o, out) {
            *fell = Some(o);
        }
    }
    true
}
