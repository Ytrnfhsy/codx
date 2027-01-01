//! Battle royale characters. Skin 0 is the soldier in team uniform; the others are
//! models from the character pack (`assets/characters`), by name.

/// (model name in the pack, Ukrainian name, English name)
pub const SKINS: [(&str, &str, &str); 12] = [
    ("", "Солдат", "Soldier"),
    ("", "Кібер", "Cyber"),
    ("Ninja_Male", "Ніндзя", "Ninja"),
    ("Ninja_Sand", "Бандит", "Bandit"),
    ("Knight_Male", "Лицар", "Knight"),
    ("Knight_Golden_Male", "Золотий лицар", "Golden knight"),
    ("Goblin_Male", "Гоблін", "Goblin"),
    ("Elf", "Ельф", "Elf"),
    ("", "Плут", "Rogue"),
    ("", "Вцілілий", "Survivor"),
    ("", "Електрик", "Electrician"),
    ("", "Зомбі", "Zombie"),
];

/// A player dressed up as a zombie.
pub const ZOMBIE_PLAYER: u8 = 11;
/// A survivor in goggles, with a backpack.
pub const SURVIVOR: u8 = 9;
/// A hacker in headphones, with a drone.
pub const CYBER: u8 = 1;
/// An electrician in a hard hat, now and then hit by what they repair.
pub const ELECTRO: u8 = 10;
/// A rogue in a hood and a cloak.
pub const ROGUE: u8 = 8;
/// Looks nobody can pick: a siege's zombies, with claws and with a gun.
pub const ZOMBIE: u8 = 100;
pub const ZOMBIE_GUNNER: u8 = 101;

/// Whether this character has a model, a skeleton and hitboxes of its own (the others
/// share the pack's).
pub fn own_body(skin: u8) -> bool {
    matches!(
        skin,
        ZOMBIE_PLAYER | SURVIVOR | ROGUE | CYBER | ELECTRO | ZOMBIE | ZOMBIE_GUNNER
    )
}

pub fn count() -> u8 {
    SKINS.len() as u8
}

/// Name of a skin in the current language.
pub fn name(skin: u8) -> &'static str {
    match skin {
        ZOMBIE => return crate::lang::t("Зомбі", "Zombie"),
        ZOMBIE_GUNNER => return crate::lang::t("Озброєний зомбі", "Armed zombie"),
        _ => {}
    }
    let s = SKINS[(skin as usize).min(SKINS.len() - 1)];
    crate::lang::t(s.1, s.2)
}

/// The pack model a skin uses (None: the team uniform, or a body of its own).
pub fn model(skin: u8) -> Option<&'static str> {
    SKINS
        .get(skin as usize)
        .map(|s| s.0)
        .filter(|m| !m.is_empty())
}
