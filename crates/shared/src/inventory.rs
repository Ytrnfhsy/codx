//! Battle royale inventory: everything a player carries besides the two guns in their
//! hands — ammunition by calibre, medkits, grenades, the vest, the helmet and the
//! backpack that decides how much of it all fits.

use crate::lang::t;
use crate::tuning::BrTuning;
use crate::weapons::{WeaponClass, WeaponId};
use serde::{Deserialize, Serialize};

/// Ammunition kinds; every gun takes one of them (by its class).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum AmmoType {
    Pistol,
    Smg,
    Rifle,
    Shotgun,
    Sniper,
    Lmg,
    Rocket,
    Bolt,
}

impl AmmoType {
    pub const ALL: [AmmoType; 8] = [
        AmmoType::Pistol,
        AmmoType::Smg,
        AmmoType::Rifle,
        AmmoType::Shotgun,
        AmmoType::Sniper,
        AmmoType::Lmg,
        AmmoType::Rocket,
        AmmoType::Bolt,
    ];

    pub fn of(w: WeaponId) -> AmmoType {
        match w.def().class {
            WeaponClass::Pistol => AmmoType::Pistol,
            WeaponClass::Smg => AmmoType::Smg,
            WeaponClass::Rifle | WeaponClass::Marksman => AmmoType::Rifle,
            WeaponClass::Shotgun => AmmoType::Shotgun,
            WeaponClass::Sniper => AmmoType::Sniper,
            WeaponClass::Lmg => AmmoType::Lmg,
            WeaponClass::Launcher if w == WeaponId::Rpg7 => AmmoType::Rocket,
            WeaponClass::Launcher => AmmoType::Bolt,
        }
    }

    pub fn index(self) -> usize {
        self as usize
    }

    pub fn name(self) -> &'static str {
        match self {
            AmmoType::Pistol => t("Пістолетні набої", "Pistol ammo"),
            AmmoType::Smg => t("Набої для ПП", "SMG ammo"),
            AmmoType::Rifle => t("Гвинтівкові набої", "Rifle ammo"),
            AmmoType::Shotgun => t("Дріб", "Shotgun shells"),
            AmmoType::Sniper => t("Снайперські набої", "Sniper ammo"),
            AmmoType::Lmg => t("Кулеметна стрічка", "Machine gun belt"),
            AmmoType::Rocket => t("Ракети до РПГ", "RPG rockets"),
            AmmoType::Bolt => t("Стріли й болти", "Arrows and bolts"),
        }
    }

    /// A few letters for the HUD.
    pub fn short(self) -> &'static str {
        match self {
            AmmoType::Pistol => t("ПІСТ", "PST"),
            AmmoType::Smg => t("ПП", "SMG"),
            AmmoType::Rifle => t("ГВИНТ", "RFL"),
            AmmoType::Shotgun => t("ДРІБ", "SHT"),
            AmmoType::Sniper => t("СНАЙП", "SNP"),
            AmmoType::Lmg => t("КУЛ", "LMG"),
            AmmoType::Rocket => t("РАК", "RKT"),
            AmmoType::Bolt => t("БОЛТ", "BLT"),
        }
    }

    /// The guns that take it (for the pick-up prompt).
    pub fn guns(self) -> Vec<&'static str> {
        WeaponId::all()
            .filter(|w| AmmoType::of(*w) == self)
            .map(|w| w.def().name())
            .collect()
    }

    /// What fits with no backpack.
    pub fn base_cap(self) -> u16 {
        match self {
            AmmoType::Pistol => 45,
            AmmoType::Smg => 120,
            AmmoType::Rifle => 120,
            AmmoType::Shotgun => 24,
            AmmoType::Sniper => 25,
            AmmoType::Lmg => 200,
            AmmoType::Rocket => 3,
            AmmoType::Bolt => 20,
        }
    }

    /// How much one box on the ground holds.
    pub fn box_size(self) -> u16 {
        match self {
            AmmoType::Pistol => 15,
            AmmoType::Smg => 30,
            AmmoType::Rifle => 30,
            AmmoType::Shotgun => 8,
            AmmoType::Sniper => 5,
            AmmoType::Lmg => 50,
            AmmoType::Rocket => 1,
            AmmoType::Bolt => 4,
        }
    }
}

/// Highest level of vests, helmets and backpacks.
pub const MAX_LEVEL: u8 = 3;

/// Points of damage a vest of each level can take before it is worn out.
pub fn armor_durability(level: u8) -> f32 {
    [0.0, 60.0, 100.0, 150.0][level.min(MAX_LEVEL) as usize]
}
/// Share of a body hit a vest takes on.
pub fn armor_absorb(level: u8) -> f32 {
    [0.0, 0.3, 0.4, 0.55][level.min(MAX_LEVEL) as usize]
}
pub fn helmet_durability(level: u8) -> f32 {
    [0.0, 40.0, 70.0, 100.0][level.min(MAX_LEVEL) as usize]
}
/// Share of a head hit a helmet takes on.
pub fn helmet_absorb(level: u8) -> f32 {
    [0.0, 0.3, 0.45, 0.6][level.min(MAX_LEVEL) as usize]
}

/// Roman numerals for the levels.
pub fn level_name(level: u8) -> &'static str {
    ["", "I", "II", "III"][level.min(MAX_LEVEL) as usize]
}

/// Sights found as loot: 0 iron sights, 1 red dot, 2 a 2× scope, 3 a 4× scope, 4 an 8× scope.
pub const MAX_SIGHT: u8 = 4;

/// How much a sight magnifies at most.
pub fn sight_zoom(level: u8) -> f32 {
    sight_zoom_range(level).1
}

/// The magnification a sight can be set to: the two strongest scopes are variable (the
/// mouse wheel turns them while aiming), the others fixed.
pub fn sight_zoom_range(level: u8) -> (f32, f32) {
    match level.min(MAX_SIGHT) {
        0 => (1.0, 1.0),
        1 => (1.5, 1.5),
        2 => (2.0, 2.0),
        3 => (2.0, 4.0),
        _ => (3.0, 8.0),
    }
}

/// How much aiming down the sights magnifies: a scope (2× and up) on the gun decides it
/// (a variable one at `sight_zoom`, what it is turned to), but never less than the gun's
/// own `gun_zoom`; with iron sights or a red dot the gun's own counts, or the red dot's if
/// that is stronger.
pub fn aimed_zoom(gun_zoom: f32, sight: u8, sight_zoom: f32) -> f32 {
    if sight == 0 {
        gun_zoom
    } else {
        gun_zoom.max(sight_zoom)
    }
}

/// The magnification can be turned.
pub fn sight_variable(level: u8) -> bool {
    let (a, b) = sight_zoom_range(level);
    b > a
}

/// A scope you look through (a black ring round it), not just a dot over the iron sights.
pub fn sight_magnifies(level: u8) -> bool {
    level >= 2
}

pub fn sight_name(level: u8) -> &'static str {
    match level.min(MAX_SIGHT) {
        0 => t("Мушка", "Iron sights"),
        1 => t("Коліматор", "Red dot"),
        2 => t("Приціл 2×", "2× scope"),
        3 => t("Приціл 2–4×", "2–4× scope"),
        _ => t("Приціл 3–8×", "3–8× scope"),
    }
}

/// Short label for the HUD.
pub fn sight_short(level: u8) -> &'static str {
    match level.min(MAX_SIGHT) {
        0 => "—",
        1 => t("КОЛ", "DOT"),
        2 => "2×",
        3 => "2-4×",
        _ => "3-8×",
    }
}

/// The gun comes with its own optic (the sniper rifles, the SVD and Mk14, the crossbow):
/// there is no rail for another one, nor any need of it.
pub fn has_own_optic(w: WeaponId) -> bool {
    w.def().scoped || matches!(w, WeaponId::Mk14 | WeaponId::Crossbow)
}

/// Which sights go on which gun (0, iron sights, always does):
/// pistols take only a red dot; shotguns and the RPG a red dot or a 2× scope; SMGs and
/// machine guns up to the 2–4×; assault rifles anything. Guns with their own optic and
/// the bow take none.
pub fn sight_fits(level: u8, w: WeaponId) -> bool {
    if level == 0 {
        return true;
    }
    if has_own_optic(w) || w == WeaponId::Bow {
        return false;
    }
    match w.def().class {
        WeaponClass::Pistol => level <= 1,
        WeaponClass::Shotgun | WeaponClass::Launcher => level <= 2,
        WeaponClass::Smg | WeaponClass::Lmg => level <= 3,
        WeaponClass::Rifle | WeaponClass::Marksman | WeaponClass::Sniper => true,
    }
}

/// What sights a gun takes, for the inventory screen ("red dot", "up to 2–4×"…).
pub fn sight_rule(w: WeaponId) -> &'static str {
    if has_own_optic(w) {
        return t("власна оптика", "its own optic");
    }
    if w == WeaponId::Bow {
        return t("не ставляться", "none");
    }
    match w.def().class {
        WeaponClass::Pistol => t("лише коліматор", "red dot only"),
        WeaponClass::Shotgun | WeaponClass::Launcher => t("коліматор або 2×", "red dot or 2×"),
        WeaponClass::Smg | WeaponClass::Lmg => t("до 2–4×", "up to 2–4×"),
        _ => t("будь-який", "any"),
    }
}

/// Gun attachments found as loot (besides sights): kinds 1..4.
pub const MOD_SUPPRESSOR: u8 = 1;
pub const MOD_COMPENSATOR: u8 = 2;
pub const MOD_EXTMAG: u8 = 3;
pub const MOD_GRIP: u8 = 4;
pub const MODS: [u8; 4] = [MOD_SUPPRESSOR, MOD_COMPENSATOR, MOD_EXTMAG, MOD_GRIP];

pub fn mod_name(kind: u8) -> &'static str {
    match kind {
        MOD_SUPPRESSOR => t("Глушник", "Suppressor"),
        MOD_COMPENSATOR => t("Компенсатор", "Compensator"),
        MOD_EXTMAG => t("Збільшений магазин", "Extended magazine"),
        _ => t("Руків'я", "Vertical grip"),
    }
}

/// Where on a gun it goes: 0 the muzzle (suppressor or compensator), 1 the magazine,
/// 2 under the barrel.
pub fn mod_place(kind: u8) -> usize {
    match kind {
        MOD_SUPPRESSOR | MOD_COMPENSATOR => 0,
        MOD_EXTMAG => 1,
        _ => 2,
    }
}

/// Which attachments go on which gun.
pub fn mod_fits(kind: u8, w: WeaponId) -> bool {
    let c = w.def().class;
    match kind {
        MOD_SUPPRESSOR => !matches!(c, WeaponClass::Shotgun | WeaponClass::Launcher),
        MOD_COMPENSATOR => !matches!(
            c,
            WeaponClass::Shotgun | WeaponClass::Pistol | WeaponClass::Launcher
        ),
        MOD_EXTMAG => !matches!(c, WeaponClass::Shotgun | WeaponClass::Launcher),
        MOD_GRIP => matches!(
            c,
            WeaponClass::Rifle | WeaponClass::Smg | WeaponClass::Lmg | WeaponClass::Marksman
        ),
        _ => false,
    }
}

/// The places for attachments on a gun as the inventory shows them, a cell each: the
/// sight, then the three of `mod_place` (`PORT_MUZZLE` is `1 + mod_place(...)`).
pub const PORT_SIGHT: u8 = 0;
pub const PORT_MUZZLE: u8 = 1;
pub const PORT_MAG: u8 = 2;
pub const PORT_GRIP: u8 = 3;
pub const PORTS: [u8; 4] = [PORT_SIGHT, PORT_MUZZLE, PORT_MAG, PORT_GRIP];

pub fn port_name(port: u8) -> &'static str {
    match port {
        PORT_SIGHT => t("Приціл", "Sight"),
        PORT_MUZZLE => t("Дуло", "Muzzle"),
        PORT_MAG => t("Магазин", "Magazine"),
        _ => t("Руків'я", "Grip"),
    }
}

/// The place a spare sight or attachment goes to (None for anything else).
pub fn port_of(b: Bag) -> Option<u8> {
    match b {
        Bag::Sight(_) => Some(PORT_SIGHT),
        Bag::Mod(k) if MODS.contains(&k) => Some(1 + mod_place(k) as u8),
        _ => None,
    }
}

/// A sight or attachment goes on this gun.
pub fn bag_fits(b: Bag, w: WeaponId) -> bool {
    match b {
        Bag::Sight(l) => l > 0 && sight_fits(l, w),
        Bag::Mod(k) => mod_fits(k, w),
        _ => false,
    }
}

/// The places this gun has (a cell each under it); the ones it has not are not shown.
pub fn ports(w: WeaponId) -> Vec<u8> {
    PORTS
        .into_iter()
        .filter(|p| match *p {
            PORT_SIGHT => (1..=MAX_SIGHT).any(|l| sight_fits(l, w)),
            PORT_MUZZLE => mod_fits(MOD_SUPPRESSOR, w) || mod_fits(MOD_COMPENSATOR, w),
            PORT_MAG => mod_fits(MOD_EXTMAG, w),
            _ => mod_fits(MOD_GRIP, w),
        })
        .collect()
}

/// A magazine's size with or without the extended one.
pub fn mag_size(base: u16, extended: bool) -> u16 {
    if extended {
        base + base / 2
    } else {
        base
    }
}

/// Seconds a medkit takes to use, and what it heals.
pub const MEDKIT_TIME: f32 = 3.0;
pub const MEDKIT_HEAL: f32 = 60.0;
/// Bandages: quick, a little, and only up to `BANDAGE_MAX`.
pub const BANDAGE_TIME: f32 = 4.0;
pub const BANDAGE_HEAL: f32 = 15.0;
pub const BANDAGE_MAX: f32 = 75.0;
/// An energy drink: a few seconds to drink, then the boost heals one point a second.
pub const DRINK_TIME: f32 = 3.0;
pub const DRINK_BOOST: f32 = 40.0;

/// What is being used (`Inventory::using`).
pub const USE_MEDKIT: u8 = 1;
pub const USE_BANDAGE: u8 = 2;
pub const USE_DRINK: u8 = 3;

/// Thrown things besides frag and smoke grenades (`kind` of a thrown grenade).
pub const THROW_MOLOTOV: u8 = 1;
pub const THROW_FLASH: u8 = 2;

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Inventory {
    pub medkits: u8,
    /// Vest level (0 = none) and what is left of it.
    pub armor: u8,
    pub armor_hp: f32,
    pub helmet: u8,
    pub helmet_hp: f32,
    pub backpack: u8,
    /// Rounds of each `AmmoType`.
    pub ammo: [u16; 8],
    /// Seconds left of using a medkit, bandage or drink (0 = not healing), and which.
    pub healing: f32,
    pub using: u8,
    pub bandages: u8,
    pub drinks: u8,
    /// Boost from energy drinks still to heal.
    pub boost: f32,
    pub molotovs: u8,
    pub flashes: u8,
    /// Sight on the gun in each hand slot (see `sight_zoom`).
    pub sights: [u8; 2],
    /// Spare sights in the backpack, by level (index 0 = red dot … 3 = 8×).
    pub spare_sights: [u8; 4],
    /// Attachments on the gun in each hand slot, by place (`mod_place`): the kind there
    /// (0 = none).
    pub mods: [[u8; 3]; 2],
    /// Spare attachments in the backpack, by kind (index kind - 1).
    pub spare_mods: [u8; 4],
}

/// A kind of thing in the backpack: each fills cells of its own, one stack a cell.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Bag {
    Ammo(AmmoType),
    Medkit,
    Bandage,
    Drink,
    Frag,
    Molotov,
    Smoke,
    Flash,
    /// A spare sight of a level 1..4, a spare attachment of a kind (`MOD_*`): one a cell.
    Sight(u8),
    Mod(u8),
}

impl Bag {
    /// Every kind, in the backpack's own order.
    pub fn all() -> Vec<Bag> {
        let mut v: Vec<Bag> = AmmoType::ALL.iter().map(|t| Bag::Ammo(*t)).collect();
        v.extend([
            Bag::Medkit,
            Bag::Bandage,
            Bag::Drink,
            Bag::Frag,
            Bag::Molotov,
            Bag::Smoke,
            Bag::Flash,
        ]);
        v.extend((1..=MAX_SIGHT).map(Bag::Sight));
        v.extend(MODS.iter().map(|m| Bag::Mod(*m)));
        v
    }

    /// How many make one cell's stack.
    pub fn stack(self, w: &BrTuning) -> u16 {
        match self {
            Bag::Ammo(t) => w.ammo[t.index()],
            Bag::Medkit => w.medkit,
            Bag::Bandage => w.bandage,
            Bag::Drink => w.drink,
            Bag::Frag => w.frag,
            Bag::Molotov => w.molotov,
            Bag::Smoke => w.smoke,
            Bag::Flash => w.flash,
            Bag::Sight(_) | Bag::Mod(_) => 1,
        }
        .max(1)
    }

    pub fn name(self) -> String {
        match self {
            Bag::Ammo(t) => t.name().into(),
            Bag::Medkit => t("Аптечка", "Medkit").into(),
            Bag::Bandage => t("Бинти", "Bandages").into(),
            Bag::Drink => t("Енергетик", "Energy drink").into(),
            Bag::Frag => t("Осколкова", "Frag").into(),
            Bag::Molotov => t("Молотов", "Molotov").into(),
            Bag::Smoke => t("Димова", "Smoke").into(),
            Bag::Flash => t("Світлошумова", "Flashbang").into(),
            Bag::Sight(l) => sight_name(l).into(),
            Bag::Mod(k) => mod_name(k).into(),
        }
    }
}

/// What a player carries besides the inventory itself: the grenades are kept with them.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Throwables {
    pub frags: u8,
    pub smokes: u8,
}

impl Inventory {
    /// The backpack's cells: its own, and more while a vest is worn.
    pub fn cells(&self, w: &BrTuning) -> u16 {
        w.cells[self.backpack.min(MAX_LEVEL) as usize] as u16
            + if self.armor > 0 {
                w.vest_cells as u16
            } else {
                0
            }
    }
    /// How many of a kind are carried.
    pub fn count(&self, b: Bag, g: Throwables) -> u16 {
        match b {
            Bag::Ammo(t) => self.ammo(t),
            Bag::Medkit => self.medkits as u16,
            Bag::Bandage => self.bandages as u16,
            Bag::Drink => self.drinks as u16,
            Bag::Frag => g.frags as u16,
            Bag::Molotov => self.molotovs as u16,
            Bag::Smoke => g.smokes as u16,
            Bag::Flash => self.flashes as u16,
            Bag::Sight(l) => self.spare_sights[(l.clamp(1, MAX_SIGHT) - 1) as usize] as u16,
            Bag::Mod(k) => self.spare_mods[(k.clamp(1, 4) - 1) as usize] as u16,
        }
    }
    /// The stacks, a cell each, in the backpack's order: full ones first, then the rest.
    pub fn stacks(&self, w: &BrTuning, g: Throwables) -> Vec<(Bag, u16)> {
        let mut out = Vec::new();
        for b in Bag::all() {
            let (mut n, s) = (self.count(b, g), b.stack(w));
            while n > 0 {
                out.push((b, n.min(s)));
                n -= n.min(s);
            }
        }
        out
    }
    /// Cells taken.
    pub fn used(&self, w: &BrTuning, g: Throwables) -> u16 {
        Bag::all()
            .into_iter()
            .map(|b| self.count(b, g).div_ceil(b.stack(w)))
            .sum()
    }
    /// How many more of a kind fit: what its last stack lacks, and the free cells (none
    /// when over: a vest that broke may leave a player with more than fits).
    pub fn room(&self, w: &BrTuning, g: Throwables, b: Bag) -> u16 {
        let s = b.stack(w);
        let n = self.count(b, g);
        let topping = (s - n % s) % s;
        let free = self.cells(w).saturating_sub(self.used(w, g));
        if self.used(w, g) > self.cells(w) {
            return 0;
        }
        topping.saturating_add(free.saturating_mul(s))
    }
    /// Spare sights and attachments.
    pub fn spare_count(&self) -> u8 {
        self.spare_sights.iter().sum::<u8>() + self.spare_mods.iter().sum::<u8>()
    }
    /// Puts an attachment in the backpack (its room checked by the caller: `room`).
    pub fn stash_mod(&mut self, kind: u8) -> bool {
        if !MODS.contains(&kind) {
            return false;
        }
        self.spare_mods[kind as usize - 1] += 1;
        true
    }
    /// The gun in `slot` has this kind of attachment on.
    pub fn has_mod(&self, slot: usize, kind: u8) -> bool {
        self.mods[slot & 1][mod_place(kind)] == kind
    }
    /// What is on the gun in `slot` at `port` (None: nothing).
    pub fn on_port(&self, slot: usize, port: u8) -> Option<Bag> {
        let slot = slot & 1;
        match port {
            PORT_SIGHT => (self.sights[slot] > 0).then(|| Bag::Sight(self.sights[slot])),
            1..=3 => {
                let m = self.mods[slot][port as usize - 1];
                (m != 0).then_some(Bag::Mod(m))
            }
            _ => None,
        }
    }
    /// Takes what is at `port` off the gun in `slot` (and returns it).
    pub fn take_port(&mut self, slot: usize, port: u8) -> Option<Bag> {
        let b = self.on_port(slot, port)?;
        match port {
            PORT_SIGHT => self.sights[slot & 1] = 0,
            _ => self.mods[slot & 1][port as usize - 1] = 0,
        }
        Some(b)
    }
    /// Puts a sight or attachment on the gun in `slot` at its place (what was there is
    /// overwritten: take it first).
    pub fn set_port(&mut self, slot: usize, b: Bag) {
        match b {
            Bag::Sight(l) => self.sights[slot & 1] = l,
            Bag::Mod(k) if MODS.contains(&k) => self.mods[slot & 1][mod_place(k)] = k,
            _ => {}
        }
    }
    /// One spare of this sight or attachment out of the backpack (false: there is none).
    pub fn take_spare(&mut self, b: Bag) -> bool {
        let n = match b {
            Bag::Sight(l) if (1..=MAX_SIGHT).contains(&l) => &mut self.spare_sights[l as usize - 1],
            Bag::Mod(k) if MODS.contains(&k) => &mut self.spare_mods[k as usize - 1],
            _ => return false,
        };
        if *n == 0 {
            return false;
        }
        *n -= 1;
        true
    }
    /// A sight or attachment into the backpack (its room checked by the caller: `room`).
    pub fn stash(&mut self, b: Bag) -> bool {
        match b {
            Bag::Sight(l) => self.stash_sight(l),
            Bag::Mod(k) => self.stash_mod(k),
            _ => false,
        }
    }
    /// Puts a sight in the backpack (its room checked by the caller: `room`).
    pub fn stash_sight(&mut self, level: u8) -> bool {
        if level == 0 || level > MAX_SIGHT {
            return false;
        }
        self.spare_sights[level as usize - 1] += 1;
        true
    }
    /// Takes the best spare sight that fits `w` out of the backpack (0 if none does).
    pub fn take_best_sight(&mut self, w: WeaponId) -> u8 {
        for level in (1..=MAX_SIGHT).rev() {
            let k = level as usize - 1;
            if self.spare_sights[k] > 0 && sight_fits(level, w) {
                self.spare_sights[k] -= 1;
                return level;
            }
        }
        0
    }
    pub fn ammo(&self, t: AmmoType) -> u16 {
        self.ammo[t.index()]
    }
}

impl Inventory {
    /// Damage after the vest or the helmet took its share (and wore down).
    pub fn soak(&mut self, amount: f32, head: bool) -> f32 {
        let absorb = if head {
            helmet_absorb(self.helmet)
        } else {
            armor_absorb(self.armor)
        };
        let (level, hp) = if head {
            (&mut self.helmet, &mut self.helmet_hp)
        } else {
            (&mut self.armor, &mut self.armor_hp)
        };
        if *level == 0 || *hp <= 0.0 {
            return amount;
        }
        let taken = (amount * absorb).min(*hp);
        *hp -= taken;
        if *hp <= 0.01 {
            *level = 0;
            *hp = 0.0;
        }
        amount - taken
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A variable scope zooms as it is turned; no sight ever zooms less than the gun's own.
    #[test]
    fn scopes_set_the_zoom() {
        let rifle = 1.35;
        for level in [3u8, 4] {
            let (lo, hi) = sight_zoom_range(level);
            assert_eq!(
                aimed_zoom(rifle, level, lo),
                lo,
                "level {level} at its weakest"
            );
            assert_eq!(
                aimed_zoom(rifle, level, hi),
                hi,
                "level {level} at its strongest"
            );
            assert!(aimed_zoom(rifle, level, lo) < aimed_zoom(rifle, level, hi));
        }
        assert_eq!(
            aimed_zoom(8.0, 3, 2.0),
            8.0,
            "never below the gun's own optic"
        );
        assert_eq!(aimed_zoom(1.35, 0, 1.0), 1.35, "iron sights: the gun's own");
        assert_eq!(aimed_zoom(1.2, 1, 1.5), 1.5, "a red dot");
        assert_eq!(aimed_zoom(1.6, 1, 1.5), 1.6);
    }

    #[test]
    fn vests_and_helmets_soak_and_wear_out() {
        let mut inv = Inventory {
            armor: 2,
            armor_hp: armor_durability(2),
            helmet: 1,
            helmet_hp: helmet_durability(1),
            ..Default::default()
        };
        assert!((inv.soak(50.0, false) - 30.0).abs() < 1e-3);
        assert!((inv.soak(100.0, true) - 70.0).abs() < 1e-3);
        // a worn vest gives up
        for _ in 0..10 {
            inv.soak(100.0, false);
        }
        assert_eq!(inv.armor, 0);
        assert_eq!(inv.soak(40.0, false), 40.0);
    }

    #[test]
    fn cells_hold_stacks_of_one_kind() {
        let w = BrTuning::default();
        let none = Throwables::default();
        let mut inv = Inventory::default();
        assert_eq!(inv.cells(&w), 6);
        inv.backpack = 2;
        assert_eq!(inv.cells(&w), 10);
        inv.armor = 1;
        assert_eq!(inv.cells(&w), 12, "a vest worn: two more");
        // 215 rifle rounds: three full stacks and one of 35
        inv.ammo[AmmoType::Rifle.index()] = 215;
        inv.medkits = 3;
        inv.spare_sights[2] = 1;
        let g = Throwables {
            frags: 2,
            smokes: 0,
        };
        let stacks = inv.stacks(&w, g);
        assert_eq!(
            stacks,
            vec![
                (Bag::Ammo(AmmoType::Rifle), 60),
                (Bag::Ammo(AmmoType::Rifle), 60),
                (Bag::Ammo(AmmoType::Rifle), 60),
                (Bag::Ammo(AmmoType::Rifle), 35),
                (Bag::Medkit, 2),
                (Bag::Medkit, 1),
                (Bag::Frag, 2),
                (Bag::Sight(3), 1),
            ]
        );
        assert_eq!(inv.used(&w, g), 8);
        // room: the last stack topped up, then the free cells (4 of them)
        assert_eq!(inv.room(&w, g, Bag::Ammo(AmmoType::Rifle)), 25 + 4 * 60);
        assert_eq!(inv.room(&w, g, Bag::Medkit), 1 + 4 * 2);
        assert_eq!(inv.room(&w, g, Bag::Frag), 1 + 4 * 3);
        assert_eq!(inv.room(&w, g, Bag::Sight(4)), 4);
        // the vest gone: 10 cells for 8 — and when over, no room at all
        inv.armor = 0;
        inv.ammo[AmmoType::Rocket.index()] = 6;
        assert_eq!((inv.used(&w, g), inv.cells(&w)), (11, 10));
        assert_eq!(inv.room(&w, g, Bag::Ammo(AmmoType::Rifle)), 0);
        assert_eq!(inv.room(&w, none, Bag::Bandage), 0);
        assert_eq!(AmmoType::of(WeaponId::Awm), AmmoType::Sniper);
        assert!(AmmoType::Rifle.guns().contains(&"UAR-15"));
    }

    #[test]
    fn the_agreed_cells_and_stacks() {
        let w = BrTuning::default();
        assert_eq!(w.cells, [6, 8, 10, 12]);
        assert_eq!(w.vest_cells, 2);
        let s = |b: Bag| b.stack(&w);
        assert_eq!(
            [
                s(Bag::Ammo(AmmoType::Rifle)),
                s(Bag::Ammo(AmmoType::Smg)),
                s(Bag::Ammo(AmmoType::Pistol)),
                s(Bag::Ammo(AmmoType::Sniper)),
                s(Bag::Ammo(AmmoType::Shotgun)),
                s(Bag::Ammo(AmmoType::Bolt)),
                s(Bag::Ammo(AmmoType::Rocket)),
            ],
            [60, 60, 60, 20, 16, 12, 2]
        );
        assert_eq!([s(Bag::Medkit), s(Bag::Bandage), s(Bag::Drink)], [2, 5, 3]);
        assert_eq!(
            [s(Bag::Frag), s(Bag::Molotov), s(Bag::Smoke), s(Bag::Flash)],
            [3, 3, 3, 3]
        );
        assert_eq!([s(Bag::Sight(4)), s(Bag::Mod(MOD_GRIP))], [1, 1]);
    }

    #[test]
    fn attachments_fit_and_share_the_backpack() {
        assert!(
            mod_fits(MOD_SUPPRESSOR, WeaponId::Fort17) && !mod_fits(MOD_GRIP, WeaponId::Fort17)
        );
        assert!(!mod_fits(MOD_SUPPRESSOR, WeaponId::Ksg));
        assert!(mod_fits(MOD_GRIP, WeaponId::Uar15) && !mod_fits(MOD_GRIP, WeaponId::Awm));
        assert_eq!(mag_size(30, true), 45);
        let mut inv = Inventory::default();
        assert!(inv.stash_sight(2) && inv.stash_mod(MOD_GRIP) && !inv.stash_mod(9));
        assert_eq!(mod_place(MOD_COMPENSATOR), mod_place(MOD_SUPPRESSOR));
    }

    #[test]
    fn a_gun_shows_the_places_it_has() {
        assert_eq!(
            ports(WeaponId::Uar15),
            vec![PORT_SIGHT, PORT_MUZZLE, PORT_MAG, PORT_GRIP]
        );
        // a pistol: a red dot, a suppressor, a bigger magazine, no grip
        assert_eq!(
            ports(WeaponId::Glock18),
            vec![PORT_SIGHT, PORT_MUZZLE, PORT_MAG]
        );
        // a sniper rifle has its own optic; a shotgun takes no muzzle, magazine or grip
        assert!(!ports(WeaponId::Awm).contains(&PORT_SIGHT));
        assert_eq!(ports(WeaponId::Ksg), vec![PORT_SIGHT]);
        assert!(ports(WeaponId::Bow).is_empty());
        assert_eq!(port_of(Bag::Mod(MOD_COMPENSATOR)), Some(PORT_MUZZLE));
        assert_eq!(port_of(Bag::Mod(MOD_EXTMAG)), Some(PORT_MAG));
        assert_eq!(port_of(Bag::Sight(2)), Some(PORT_SIGHT));
        assert_eq!(port_of(Bag::Medkit), None);
        // on, off, into the backpack
        let mut inv = Inventory::default();
        inv.set_port(1, Bag::Mod(MOD_GRIP));
        inv.set_port(1, Bag::Sight(3));
        assert_eq!(inv.on_port(1, PORT_GRIP), Some(Bag::Mod(MOD_GRIP)));
        assert_eq!(inv.on_port(0, PORT_GRIP), None);
        assert_eq!(inv.take_port(1, PORT_SIGHT), Some(Bag::Sight(3)));
        assert_eq!(inv.sights[1], 0);
        assert!(inv.stash(Bag::Sight(3)) && inv.take_spare(Bag::Sight(3)));
        assert!(!inv.take_spare(Bag::Sight(3)));
        assert!(bag_fits(Bag::Sight(1), WeaponId::Glock18));
        assert!(!bag_fits(Bag::Mod(MOD_GRIP), WeaponId::Glock18));
    }

    #[test]
    fn sights_fit_their_guns() {
        assert!(sight_fits(3, WeaponId::Uar15) && sight_fits(4, WeaponId::Ak12));
        assert!(sight_fits(1, WeaponId::Fort17) && !sight_fits(2, WeaponId::Fort17));
        assert!(sight_fits(2, WeaponId::Ksg) && !sight_fits(3, WeaponId::Ksg));
        assert!(sight_fits(3, WeaponId::Mp7) && !sight_fits(4, WeaponId::Mp7));
        assert!(sight_fits(3, WeaponId::Negev) && !sight_fits(4, WeaponId::Pkm));
        assert!(sight_fits(1, WeaponId::Uar15) && sight_fits(2, WeaponId::Rpg7));
        assert!(!sight_fits(2, WeaponId::Revolver) && !sight_fits(4, WeaponId::Glock18));
        // a gun with its own optic, and the bow, take no sight at all
        for w in WeaponId::all() {
            if has_own_optic(w) || w == WeaponId::Bow {
                assert!((1..=MAX_SIGHT).all(|l| !sight_fits(l, w)), "{w:?}");
            }
        }
        for w in [
            WeaponId::Awm,
            WeaponId::Barrett,
            WeaponId::Alligator,
            WeaponId::Svd,
        ] {
            assert!(has_own_optic(w), "{w:?}");
        }
        assert!((0..=MAX_SIGHT).all(|l| sight_fits(0, WeaponId::all().nth(l as usize).unwrap())));
        assert!(sight_zoom(4) > sight_zoom(3) && !sight_magnifies(1));
        assert!(sight_variable(4) && sight_variable(3) && !sight_variable(2));
        assert_eq!(sight_zoom_range(4), (3.0, 8.0));
        // spares: as many as the backpack holds, the best fitting one comes out first
        let mut inv = Inventory::default();
        assert!(inv.stash_sight(4) && inv.stash_sight(1) && !inv.stash_sight(5));
        assert_eq!(inv.take_best_sight(WeaponId::Fort17), 1);
        assert_eq!(inv.take_best_sight(WeaponId::Fort17), 0);
        assert_eq!(inv.take_best_sight(WeaponId::Uar15), 4);
    }
}
