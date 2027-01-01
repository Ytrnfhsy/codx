//! Code shared by the dedicated server and the game client:
//! gameplay constants, weapons, maps, movement physics, raycasts and the network protocol.

pub mod arcade;
pub mod ballistics;
pub mod cars;
pub mod consts;
pub mod cover;
pub mod delta;
pub mod destruct;
pub mod interact;
pub mod inventory;
pub mod kit;
pub mod lang;
pub mod map;
pub mod maps;
pub mod maps_canyon;
pub mod maps_canyon_cover;
pub mod maps_canyon_relief;
pub mod maps_canyon_sites;
pub mod maps_canyon_town;
pub mod maps_cargo;
pub mod maps_depot;
pub mod maps_dress;
pub mod maps_island;
pub mod maps_island_sites;
pub mod maps_market;
pub mod maps_site;
pub mod maps_wreck;
pub mod net;
pub mod netsim;
pub mod physics;
pub mod prof;
pub mod props;
pub mod protocol;
pub mod ray;
pub mod rng;
pub mod skins;
pub mod terrain;
pub mod tuning;
pub mod vehicles;
pub mod weapons;
pub mod weather;

pub use glam::{vec2, vec3, Vec2, Vec3};
use lang::t;

/// Team of a player. `Spectator` never spawns.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub enum Team {
    Spectator,
    Allies,
    Axis,
}

impl Team {
    pub fn index(self) -> usize {
        match self {
            Team::Allies => 0,
            Team::Axis => 1,
            Team::Spectator => 2,
        }
    }
    pub fn enemy(self) -> Team {
        match self {
            Team::Allies => Team::Axis,
            Team::Axis => Team::Allies,
            Team::Spectator => Team::Spectator,
        }
    }
    pub fn is_playing(self) -> bool {
        self != Team::Spectator
    }
    pub fn name(self) -> &'static str {
        match self {
            Team::Allies => t("Морпіхи", "Marines"),
            Team::Axis => t("Опфор", "OpFor"),
            Team::Spectator => t("Глядачі", "Spectators"),
        }
    }
    pub fn from_index(i: usize) -> Team {
        match i {
            0 => Team::Allies,
            1 => Team::Axis,
            _ => Team::Spectator,
        }
    }
}

/// Game mode.
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum Mode {
    /// Team Deathmatch — «Командний бій».
    Tdm,
    /// Sabotage — «Саботаж».
    Sab,
    /// Battle royale — «Королівська битва»: everyone for themselves, one life, a
    /// shrinking zone; the last one standing wins.
    Br,
    /// Siege — «Облога»: the squad against waves of bots.
    Siege,
    /// Gun Game — «Гонка озброєнь»: a new gun for every kill.
    Gun,
    /// Domination — «Захоплення точок»: three points to hold.
    Dom,
}

impl Mode {
    pub const ALL: [Mode; 6] = [
        Mode::Tdm,
        Mode::Sab,
        Mode::Br,
        Mode::Siege,
        Mode::Gun,
        Mode::Dom,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Mode::Tdm => t("Командний бій", "Team Deathmatch"),
            Mode::Sab => t("Саботаж", "Sabotage"),
            Mode::Br => t("Королівська битва", "Battle Royale"),
            Mode::Siege => t("Облога", "Siege"),
            Mode::Gun => t("Гонка озброєнь", "Gun Game"),
            Mode::Dom => t("Захоплення точок", "Domination"),
        }
    }
    pub fn short(self) -> &'static str {
        match self {
            Mode::Tdm => "tdm",
            Mode::Sab => "sab",
            Mode::Br => "br",
            Mode::Siege => "siege",
            Mode::Gun => "gun",
            Mode::Dom => "dom",
        }
    }
    /// Two teams told apart by their characters (`skins::SIDES`). In a siege everybody
    /// keeps their own, and the attackers' tell what they are.
    pub fn sided(self) -> bool {
        !matches!(self, Mode::Br | Mode::Siege)
    }
    /// Everyone fights everyone (no teams).
    pub fn solo(self) -> bool {
        self == Mode::Br
    }
    /// The map and mode that go together: the battle royale is played on its own maps
    /// (the island, the canyon) and they hold nothing else. A battle royale map asked for
    /// gives the battle royale; the battle royale asked for on another map, the island.
    pub fn pair(map: map::MapId, mode: Mode) -> (map::MapId, Mode) {
        if map.is_br() {
            (map, Mode::Br)
        } else if mode == Mode::Br {
            (map::MapId::Island, Mode::Br)
        } else {
            (map, mode)
        }
    }
    pub fn parse(s: &str) -> Option<Mode> {
        match s.to_ascii_lowercase().as_str() {
            "tdm" | "war" | "teamdeathmatch" => Some(Mode::Tdm),
            "sab" | "sabotage" => Some(Mode::Sab),
            "br" | "royale" | "battleroyale" => Some(Mode::Br),
            "siege" | "waves" | "coop" => Some(Mode::Siege),
            "gun" | "gungame" => Some(Mode::Gun),
            "dom" | "domination" => Some(Mode::Dom),
            _ => None,
        }
    }
}

/// Forward look vector for a yaw/pitch pair (yaw = 0 looks towards -Z, Y is up).
pub fn look_dir(yaw: f32, pitch: f32) -> Vec3 {
    let cp = pitch.cos();
    vec3(-yaw.sin() * cp, pitch.sin(), -yaw.cos() * cp)
}

/// Horizontal forward/right vectors for a yaw.
pub fn yaw_basis(yaw: f32) -> (Vec3, Vec3) {
    let fwd = vec3(-yaw.sin(), 0.0, -yaw.cos());
    let right = vec3(yaw.cos(), 0.0, -yaw.sin());
    (fwd, right)
}

/// Yaw that looks along the horizontal component of `dir`.
pub fn yaw_of(dir: Vec3) -> f32 {
    (-dir.x).atan2(-dir.z)
}

/// Wraps an angle into [-PI, PI].
pub fn wrap_angle(a: f32) -> f32 {
    let mut a = a % std::f32::consts::TAU;
    if a > std::f32::consts::PI {
        a -= std::f32::consts::TAU;
    } else if a < -std::f32::consts::PI {
        a += std::f32::consts::TAU;
    }
    a
}
