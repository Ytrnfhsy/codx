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

impl Inventory {
    /// What may be carried: the backpack's room, and more while a vest is worn.
    pub fn capacity(&self, w: &BrTuning) -> f32 {
        w.capacity[self.backpack.min(MAX_LEVEL) as usize]
            + if self.armor > 0 { w.vest_bonus } else { 0.0 }
    }
    /// What is carried: rounds, supplies, throwables and the spare sights and attachments
    /// (`frags` and `smokes`: the grenades, kept with the player). Guns, what is on them
    /// and what is worn weigh nothing.
    pub fn load(&self, w: &BrTuning, frags: u8, smokes: u8) -> f32 {
        let ammo: f32 = AmmoType::ALL
            .iter()
            .map(|t| self.ammo(*t) as f32 * w.ammo[t.index()])
            .sum();
        let spares: f32 = (0..4)
            .map(|k| {
                self.spare_sights[k] as f32 * w.sights[k] + self.spare_mods[k] as f32 * w.mods[k]
            })
            .sum();
        ammo + spares
            + self.medkits as f32 * w.medkit
            + self.bandages as f32 * w.bandage
            + self.drinks as f32 * w.drink
            + self.molotovs as f32 * w.molotov
            + self.flashes as f32 * w.flash
            + frags as f32 * w.frag
            + smokes as f32 * w.smoke
    }
    /// Room left (none when over: a vest that broke may leave a player carrying more).
    pub fn room(&self, w: &BrTuning, frags: u8, smokes: u8) -> f32 {
        (self.capacity(w) - self.load(w, frags, smokes)).max(0.0)
    }
    /// Spare sights and attachments.
    pub fn spare_count(&self) -> u8 {
        self.spare_sights.iter().sum::<u8>() + self.spare_mods.iter().sum::<u8>()
    }
    /// Puts an attachment in the backpack (its weight checked by the caller: `fits`).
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
    /// Puts a sight in the backpack (its weight checked by the caller: `fits`).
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

/// How many of a thing weighing `each` fit in `room`.
pub fn fits(room: f32, each: f32) -> u16 {
    if each <= 0.0 {
        return u16::MAX;
    }
    // (a hair over for the sums' rounding)
    ((room + 1e-3) / each).floor().clamp(0.0, u16::MAX as f32) as u16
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
    fn the_load_is_what_is_carried_and_the_backpack_and_vest_its_room() {
        let w = BrTuning::default();
        let mut inv = Inventory::default();
        assert_eq!(inv.capacity(&w), 50.0);
        inv.backpack = 2;
        assert_eq!(inv.capacity(&w), 200.0);
        inv.armor = 1;
        assert_eq!(inv.capacity(&w), 250.0, "a vest worn: 50 more");
        // 60 rifle rounds, two medkits, a spare 4× sight, a grip, 2 frags and a smoke
        inv.ammo[AmmoType::Rifle.index()] = 60;
        inv.medkits = 2;
        inv.spare_sights[2] = 1;
        inv.spare_mods[MOD_GRIP as usize - 1] = 1;
        let load = 60.0 * 0.5 + 2.0 * 10.0 + 4.0 + 2.0 + 2.0 * 10.0 + 8.0;
        assert!((inv.load(&w, 2, 1) - load).abs() < 1e-3);
        assert!((inv.room(&w, 2, 1) - (250.0 - load)).abs() < 1e-3);
        // a vest gone: over, and the room is none
        inv.armor = 0;
        inv.ammo[AmmoType::Rocket.index()] = 10;
        assert!(inv.load(&w, 2, 1) > inv.capacity(&w) && inv.room(&w, 2, 1) == 0.0);
        // what fits: whole ones only
        assert_eq!(fits(25.0, 10.0), 2);
        assert_eq!(fits(30.0, 10.0), 3, "exactly full fits");
        assert_eq!(fits(4.9, 0.5), 9);
        assert_eq!(fits(0.0, 15.0), 0);
        assert_eq!(AmmoType::of(WeaponId::Awm), AmmoType::Sniper);
        assert!(AmmoType::Rifle.guns().contains(&"UAR-15"));
    }

    #[test]
    fn the_agreed_weights() {
        let w = BrTuning::default();
        assert_eq!(w.capacity, [50.0, 150.0, 200.0, 250.0]);
        assert_eq!(w.vest_bonus, 50.0);
        let ammo = |t: AmmoType| w.ammo[t.index()];
        assert_eq!(
            [
                ammo(AmmoType::Pistol),
                ammo(AmmoType::Smg),
                ammo(AmmoType::Rifle),
                ammo(AmmoType::Lmg),
                ammo(AmmoType::Sniper),
                ammo(AmmoType::Shotgun),
                ammo(AmmoType::Bolt),
                ammo(AmmoType::Rocket)
            ],
            [0.35, 0.4, 0.5, 0.5, 1.0, 1.2, 1.5, 15.0]
        );
        assert_eq!((w.medkit, w.bandage, w.drink), (10.0, 2.0, 4.0));
        assert_eq!(
            (w.frag, w.molotov, w.smoke, w.flash),
            (10.0, 10.0, 8.0, 6.0)
        );
        assert_eq!(w.sights, [2.0, 3.0, 4.0, 5.0]);
        assert_eq!(w.mods, [3.0, 2.0, 3.0, 2.0]);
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
