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

/// Characters that whole teams are made of, in the modes with two teams: everybody of a
/// team looks the same, and the other team is another character. Those with bodies of
/// their own only, so that both teams have the same hitboxes.
/// (character, Ukrainian plural and its genitive, English plural)
pub const SIDES: [(u8, &str, &str, &str); 5] = [
    (ZOMBIE_PLAYER, "Зомбі", "Зомбі", "Zombies"),
    (SURVIVOR, "Вцілілі", "Вцілілих", "Survivors"),
    (ROGUE, "Плути", "Плутів", "Rogues"),
    (CYBER, "Кібери", "Кіберів", "Cybers"),
    (ELECTRO, "Електрики", "Електриків", "Electricians"),
];

/// Who plays against whom: the characters of the two teams (0: soldiers in uniform).
pub type Sides = [u8; 2];

fn side(
    team: crate::Team,
    sides: Sides,
) -> Option<&'static (u8, &'static str, &'static str, &'static str)> {
    let skin = sides.get(team.index())?;
    SIDES.iter().find(|s| s.0 == *skin)
}

/// The character `team` is made of (0: soldiers in uniform).
pub fn side_skin(team: crate::Team, sides: Sides) -> u8 {
    sides.get(team.index()).copied().unwrap_or(0)
}

/// What `team` is called: by its character, or as soldiers.
pub fn side_name(team: crate::Team, sides: Sides) -> &'static str {
    side(team, sides).map_or_else(|| team.name(), |s| crate::lang::t(s.1, s.3))
}

/// The same after "for" and "against" (Ukrainian has another form of it there).
pub fn side_name_of(team: crate::Team, sides: Sides) -> &'static str {
    side(team, sides).map_or_else(|| team.name(), |s| crate::lang::t(s.2, s.3))
}

/// Two different characters for a match, and not the two of the one before.
pub fn draw_sides(rng: &mut crate::rng::Rng, last: Sides) -> Sides {
    loop {
        let a = rng.below(SIDES.len());
        let b = (a + 1 + rng.below(SIDES.len() - 1)) % SIDES.len();
        let new = [SIDES[a].0, SIDES[b].0];
        if new != last && new != [last[1], last[0]] {
            return new;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn teams_are_never_the_same_character() {
        let mut rng = crate::rng::Rng::new(3);
        let (mut last, mut seen) = ([0; 2], std::collections::BTreeSet::new());
        for _ in 0..2000 {
            let new = draw_sides(&mut rng, last);
            assert!(new[0] != new[1] && new.iter().all(|s| own_body(*s)));
            let pair = |s: Sides| (s[0].min(s[1]), s[0].max(s[1]));
            assert_ne!(pair(new), pair(last), "twice in a row");
            seen.insert(new);
            last = new;
        }
        // every pair comes, on either side
        assert_eq!(seen.len(), SIDES.len() * (SIDES.len() - 1));
    }
}
