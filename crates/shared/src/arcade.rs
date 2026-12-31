//! The arcade modes' shared side: Siege (waves of bots, a card to pick between them), Gun
//! Game (a ladder of guns) and Domination (three points to hold). What each player's
//! screen shows of them comes in `S2C::Mode`, only when it changes.

use crate::lang::t;
use crate::protocol::V3;
use crate::weapons::WeaponId;
use crate::Team;
use serde::{Deserialize, Serialize};

// ------------------------------------------------------------------------ Siege

/// An upgrade for the rest of the siege. Most can be taken more than once.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Card {
    Vitality,
    Firepower,
    Plating,
    QuickHands,
    Medic,
    Grenadier,
    Headhunter,
    Marauder,
    Vampire,
    Adrenaline,
    Detonator,
    Arsenal,
    Reinforcement,
}

/// How often a card comes up, and its frame's colour.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Rarity {
    Common,
    Rare,
    Epic,
}

impl Card {
    pub const ALL: [Card; 13] = [
        Card::Vitality,
        Card::Firepower,
        Card::Plating,
        Card::QuickHands,
        Card::Medic,
        Card::Grenadier,
        Card::Headhunter,
        Card::Marauder,
        Card::Vampire,
        Card::Adrenaline,
        Card::Detonator,
        Card::Arsenal,
        Card::Reinforcement,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Card::Vitality => t("Богатир", "Iron health"),
            Card::Firepower => t("Важкий калібр", "Heavy calibre"),
            Card::Plating => t("Бронепластини", "Plating"),
            Card::QuickHands => t("Швидкі руки", "Quick hands"),
            Card::Medic => t("Польовий медик", "Field medic"),
            Card::Grenadier => t("Гранатометник", "Grenadier"),
            Card::Headhunter => t("Мисливець за головами", "Headhunter"),
            Card::Marauder => t("Мародер", "Marauder"),
            Card::Vampire => t("Вампір", "Vampire"),
            Card::Adrenaline => t("Адреналін", "Adrenaline"),
            Card::Detonator => t("Детонатор", "Detonator"),
            Card::Arsenal => t("Арсенал", "Arsenal"),
            Card::Reinforcement => t("Підкріплення", "Reinforcement"),
        }
    }

    /// What one of it does.
    pub fn text(self) -> &'static str {
        match self {
            Card::Vitality => t("+25 до здоров'я", "+25 health"),
            Card::Firepower => t("+15% шкоди", "+15% damage"),
            Card::Plating => t("-12% отриманої шкоди", "-12% damage taken"),
            Card::QuickHands => t("перезарядка на 20% швидша", "reloads 20% faster"),
            Card::Medic => t(
                "здоров'я відновлюється на 1.5 с раніше",
                "health comes back 1.5 s sooner",
            ),
            Card::Grenadier => t("+1 граната на кожну хвилю", "+1 grenade every wave"),
            Card::Headhunter => t("+30% шкоди в голову", "+30% headshot damage"),
            Card::Marauder => t(
                "вбивство додає патронів у запас",
                "a kill adds spare rounds",
            ),
            Card::Vampire => t("+8 здоров'я за вбивство", "+8 health for a kill"),
            Card::Adrenaline => t(
                "+40% шкоди, коли здоров'я менше 40%",
                "+40% damage below 40% health",
            ),
            Card::Detonator => t(
                "вбитий ворог вибухає поруч зі своїми",
                "a killed enemy blows up among its own",
            ),
            Card::Arsenal => t("одразу випадковий кілстрік", "a random killstreak now"),
            Card::Reinforcement => t(
                "+1 відродження для загону",
                "+1 respawn for the whole squad",
            ),
        }
    }

    pub fn rarity(self) -> Rarity {
        match self {
            Card::Vitality
            | Card::Firepower
            | Card::Plating
            | Card::QuickHands
            | Card::Medic
            | Card::Grenadier
            | Card::Marauder => Rarity::Common,
            Card::Headhunter | Card::Vampire | Card::Adrenaline | Card::Arsenal => Rarity::Rare,
            Card::Detonator | Card::Reinforcement => Rarity::Epic,
        }
    }

    /// How many of it one player may have (those used at once have no limit).
    pub fn most(self) -> u8 {
        match self {
            Card::Vitality | Card::Firepower => 6,
            Card::Plating | Card::Headhunter | Card::Marauder | Card::Vampire => 4,
            Card::QuickHands | Card::Grenadier => 3,
            Card::Medic | Card::Detonator | Card::Adrenaline => 2,
            Card::Arsenal | Card::Reinforcement => u8::MAX,
        }
    }

    /// Used at once, not kept.
    pub fn instant(self) -> bool {
        matches!(self, Card::Arsenal | Card::Reinforcement)
    }
}

impl Rarity {
    pub fn weight(self) -> usize {
        match self {
            Rarity::Common => 10,
            Rarity::Rare => 5,
            Rarity::Epic => 2,
        }
    }
    pub fn name(self) -> &'static str {
        match self {
            Rarity::Common => t("звичайна", "common"),
            Rarity::Rare => t("рідкісна", "rare"),
            Rarity::Epic => t("епічна", "epic"),
        }
    }
}

/// The cards a player holds, and how many of each.
pub type Deck = Vec<(Card, u8)>;

pub fn count(deck: &[(Card, u8)], card: Card) -> u8 {
    deck.iter().find(|c| c.0 == card).map_or(0, |c| c.1)
}

/// How long a reload takes with these cards, as a share of the gun's own (the client's
/// reload runs by it too).
pub fn reload_mult(deck: &[(Card, u8)]) -> f32 {
    0.8f32.powi(count(deck, Card::QuickHands) as i32)
}

/// The most health with these cards.
pub fn max_health(deck: &[(Card, u8)]) -> f32 {
    crate::consts::MAX_HEALTH + 25.0 * count(deck, Card::Vitality) as f32
}

/// A kind of attacker.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Foe {
    Grunt,
    /// Quick and frail, comes close.
    Runner,
    /// Slow, a lot of health, a machine gun.
    Heavy,
    Sniper,
    /// Blows up when killed.
    Bomber,
    /// Every fifth wave.
    Boss,
    /// Unarmed: walks up to the nearest of the squad and claws at them.
    Zombie,
    /// A zombie that found a gun: slow, a poor shot, short bursts.
    Gunner,
}

/// What a zombie's claws do, before the wave's strength.
pub const CLAW_DAMAGE: f32 = 45.0;
/// From the swing (which everybody sees) to the blow, and from one swing to the next (s).
pub const CLAW_STRIKE: f32 = 0.4;
pub const CLAW_EVERY: f32 = 1.4;
/// A zombie swings at somebody this close (m), and its blow reaches this far.
pub const CLAW_START: f32 = 2.0;
pub const CLAW_REACH: f32 = 2.3;
/// It comes no closer than this (m): its big head must not fill its victim's whole view.
pub const CLAW_STOP: f32 = 1.8;
/// Big heads (`ray::Build::Big`) are easy to hit: this instead of the gun's own multiplier.
pub const BIG_HEAD: f32 = 1.5;

impl Foe {
    pub fn name(self) -> &'static str {
        match self {
            Foe::Grunt => t("Бандит", "Bandit"),
            Foe::Runner => t("Бігун", "Runner"),
            Foe::Heavy => t("Лицар", "Knight"),
            Foe::Sniper => t("Ельф-снайпер", "Elf sniper"),
            Foe::Bomber => t("Гоблін-підривник", "Goblin bomber"),
            Foe::Boss => t("ЗОЛОТИЙ ЛИЦАР", "THE GOLDEN KNIGHT"),
            Foe::Zombie => crate::skins::name(crate::skins::ZOMBIE),
            Foe::Gunner => crate::skins::name(crate::skins::ZOMBIE_GUNNER),
        }
    }

    /// The character it looks like (`skins::SKINS`).
    pub fn skin(self) -> u8 {
        match self {
            Foe::Grunt => 3,
            Foe::Runner => 2,
            Foe::Heavy => 4,
            Foe::Sniper => 7,
            Foe::Bomber => 6,
            Foe::Boss => 5,
            Foe::Zombie => crate::skins::ZOMBIE,
            Foe::Gunner => crate::skins::ZOMBIE_GUNNER,
        }
    }

    pub fn health(self) -> f32 {
        match self {
            Foe::Grunt | Foe::Bomber => 100.0,
            Foe::Runner => 65.0,
            Foe::Heavy => 320.0,
            Foe::Sniper => 80.0,
            Foe::Boss => 1400.0,
            Foe::Zombie | Foe::Gunner => 130.0,
        }
    }

    /// How fast it moves, to a player's pace.
    pub fn pace(self) -> f32 {
        match self {
            Foe::Runner => 1.2,
            Foe::Heavy => 0.72,
            Foe::Boss => 0.82,
            Foe::Zombie => 0.86,
            Foe::Gunner => 0.75,
            _ => 1.0,
        }
    }

    /// Score for killing it.
    pub fn points(self) -> i32 {
        match self {
            Foe::Grunt | Foe::Zombie => 0,
            Foe::Runner | Foe::Sniper | Foe::Bomber | Foe::Gunner => 5,
            Foe::Heavy => 15,
            Foe::Boss => 100,
        }
    }
}

/// What is odd about a wave.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Twist {
    #[default]
    None,
    /// Runners only.
    Rush,
    /// Many snipers.
    Snipers,
    /// Bombers.
    Fireworks,
    /// Knights: fewer, but each takes a lot.
    Iron,
    /// More of them, weaker.
    Swarm,
    /// Double score.
    Golden,
    Boss,
    /// Zombies only, and more of them.
    Zombies,
}

impl Twist {
    pub fn name(self) -> &'static str {
        match self {
            Twist::None => "",
            Twist::Rush => t("НАТИСК БІГУНІВ", "RUNNER RUSH"),
            Twist::Snipers => t("СНАЙПЕРСЬКА ХВИЛЯ", "SNIPER WAVE"),
            Twist::Fireworks => t("ФЕЄРВЕРК", "FIREWORKS"),
            Twist::Iron => t("ЗАЛІЗНА ГВАРДІЯ", "IRON GUARD"),
            Twist::Swarm => t("РІЙ", "SWARM"),
            Twist::Golden => t("ЗОЛОТА ХВИЛЯ: очки ×2", "GOLDEN WAVE: score ×2"),
            Twist::Boss => t("БОС", "BOSS"),
            Twist::Zombies => t("НАВАЛА ЗОМБІ", "ZOMBIE HORDE"),
        }
    }
}

/// How many attackers wave `wave` (from 1) brings against `people` players.
pub fn wave_size(wave: u16, people: usize) -> usize {
    let base = 6 + 2 * wave as usize;
    let more = people.saturating_sub(1) * (2 + wave as usize / 2);
    (base + more).min(60)
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct SiegeInfo {
    /// The wave being fought, or (in a break) the next one.
    pub wave: u16,
    pub fighting: bool,
    /// Attackers left in the wave.
    pub left: u16,
    pub twist: Twist,
    /// Respawns the squad has left.
    pub lives: u8,
    /// The boss's health, 0..100 (None: no boss).
    pub boss: Option<u8>,
    /// The cards to pick one of (empty: picked, or none now).
    pub offer: Vec<Card>,
    pub deck: Deck,
    pub score: u32,
}

// --------------------------------------------------------------------- Gun Game

/// The guns in order; after the last, the knife.
pub const LADDER: [WeaponId; 16] = [
    WeaponId::Vector,
    WeaponId::Mp7,
    WeaponId::Bizon,
    WeaponId::Uar15,
    WeaponId::Ak12,
    WeaponId::Fort221,
    WeaponId::ScarH,
    WeaponId::Pkm,
    WeaponId::Aa12,
    WeaponId::Ksg,
    WeaponId::Mk14,
    WeaponId::Svd,
    WeaponId::Awm,
    WeaponId::Revolver,
    WeaponId::Glock18,
    WeaponId::Crossbow,
];

/// The gun of a level (None: the knife, the last step).
pub fn ladder_gun(level: u8) -> Option<WeaponId> {
    LADDER.get(level as usize).copied()
}

/// Levels to climb to win.
pub const LADDER_STEPS: u8 = LADDER.len() as u8 + 1;

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct GunInfo {
    pub level: u8,
    /// Who is the furthest, and how far.
    pub leader: String,
    pub best: u8,
}

// ------------------------------------------------------------------- Domination

/// How near a point one stands to take it (m), and how much higher or lower.
pub const POINT_RADIUS: f32 = 5.5;
pub const POINT_HEIGHT: f32 = 2.6;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PointInfo {
    pub pos: V3,
    pub owner: Option<Team>,
    /// Who is taking it, and how far they are (0..100).
    pub taker: Option<Team>,
    pub progress: u8,
    /// Both sides stand on it: nobody takes it.
    pub contested: bool,
}

/// What one player's screen shows of the mode.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum ModeInfo {
    Siege(SiegeInfo),
    Gun(GunInfo),
    Dom(Vec<PointInfo>),
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn waves_grow_and_stay_bounded() {
        for people in 1..=8 {
            for w in 1..200u16 {
                let (a, b) = (wave_size(w, people), wave_size(w + 1, people));
                assert!(a >= 8 && a <= b && b <= 60);
            }
        }
    }

    #[test]
    fn the_ladder_has_no_gun_twice() {
        for (i, a) in LADDER.iter().enumerate() {
            assert!(!LADDER[i + 1..].contains(a));
        }
        assert_eq!(ladder_gun(LADDER_STEPS - 1), None);
    }

    #[test]
    fn cards_add_up() {
        assert_eq!(reload_mult(&[]), 1.0);
        assert!(reload_mult(&[(Card::QuickHands, 3)]) > 0.5);
        assert_eq!(max_health(&[(Card::Vitality, 2)]), 150.0);
    }
}
