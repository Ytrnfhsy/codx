//! Network messages. Encoded with bincode and carried by [`crate::net::Channel`].

use crate::map::MapId;
use crate::vehicles::VehicleKind;
use crate::weapons::{Cause, Killstreak, Loadout, WeaponId};
use crate::{Mode, Team};
use serde::{Deserialize, Serialize};

pub type V3 = [f32; 3];

/// Extra bits packed into `PlayerSnap::stance` (low 2 bits are the stance).
pub mod stance_bits {
    /// Skydiving from the battle royale plane (free fall / under the parachute).
    pub const FREEFALL: u8 = 0x04;
    pub const CHUTE: u8 = 0x08;
    /// Battle royale: knocked down, crawling.
    pub const DOWNED: u8 = 0x10;
    /// The weapon put away: empty hands.
    pub const HOLSTERED: u8 = 0x20;
    pub const PROTECTED: u8 = 0x40;
    pub const SILENT: u8 = 0x80;
}

pub mod flags {
    pub const SPRINT: u8 = 1;
    pub const ADS: u8 = 2;
    pub const ON_GROUND: u8 = 4;
    pub const USE: u8 = 8;
    pub const RELOADING: u8 = 16;
    pub const HAS_BOMB: u8 = 32;
    /// Visible on the receiving player's radar (UAV or recently fired).
    pub const ON_RADAR: u8 = 64;
    pub const FIRING: u8 = 128;
    /// (In the input) just kicked off a wall: a fall counts from here on. Sent for a
    /// moment after the kick (inputs can get lost).
    pub const KICKED: u8 = 16;
    /// (In the input) the weapon is put away: no shooting or aiming, a quicker sprint.
    pub const HOLSTERED: u8 = 32;
}

/// Why the server put a player back (`S2C::Correction::why`).
pub mod fix {
    /// Not a disagreement: the server placed the player (out of a car).
    pub const PLACED: u8 = 0;
    /// Further than the player could have run since the last input.
    pub const BUDGET: u8 = 1;
    /// Inside a wall (or anything solid).
    pub const WALL: u8 = 2;
    /// Higher above where they last stood than a jump (and its kicks off walls).
    pub const HEIGHT: u8 = 3;
    /// Up or down more than a step allows in one input, under a parachute.
    pub const CHUTE: u8 = 4;
    /// Up or down more than a step allows in one input, otherwise.
    pub const STEP: u8 = 5;
    /// Moving while the round holds everybody in place.
    pub const FROZEN: u8 = 6;
    pub const COUNT: usize = 7;

    /// The reason in a word or two (in the game's language).
    pub fn name(why: u8) -> &'static str {
        let uk = crate::lang::get() == crate::lang::Lang::Uk;
        let (u, e) = match why {
            PLACED => ("розміщення", "placed"),
            BUDGET => ("швидкість", "speed"),
            WALL => ("стіна", "wall"),
            HEIGHT => ("висота", "height"),
            CHUTE => ("парашут", "parachute"),
            STEP => ("перепад", "drop"),
            FROZEN => ("стоп раунду", "round hold"),
            _ => ("інше", "other"),
        };
        if uk {
            u
        } else {
            e
        }
    }
}

/// Client → server.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub enum C2S {
    Hello {
        name: String,
        password: String,
        version: u16,
        /// `GAME_VERSION` of the client build.
        game: String,
        /// The old 64-bit number of an installation from before `secret` (0 = none): only
        /// for the server to move the records it kept under it to the secret's.
        key: u64,
        /// This installation's own secret, 128 random bits made once: the server keeps
        /// the player's records (and a dropped player's place) under its SHA-256 and
        /// nowhere keeps or shows the secret itself. All zero: none.
        secret: [u8; 16],
    },
    JoinTeam(Option<Team>),
    /// Selects a class; spawns immediately if allowed.
    SetLoadout(Loadout),
    /// Request to respawn now (when the respawn timer allows).
    Spawn,
    Input(InputState),
    Fire {
        weapon: WeaponId,
        origin: V3,
        dirs: Vec<V3>,
        /// How far a bow was drawn (0..1; 1 for every other gun).
        draw: f32,
        /// The moment the client showed the world at when it fired, in server ticks
        /// (fractional): the server's lag compensation rewinds to it (no further back
        /// than the ping and the client's interpolation, and a little, allow).
        seen: f64,
        /// The client's own clock when it fired (as `InputState::at`): a shot that came
        /// late because its datagram was lost is rewound as far as when it was fired.
        at: f64,
        /// Which pull of the trigger fired it (counting up): single shots and bursts allow
        /// one shot, or the burst's, per pull.
        pull: u16,
    },
    /// The fire mode chosen for a gun (remembered for that gun).
    FireMode {
        weapon: WeaponId,
        mode: crate::weapons::FireMode,
    },
    Reload,
    Switch(u8),
    /// Thrown from the hand: how long it was held since the pin came out (`PullPin`; 0
    /// for those with no fuse to cook).
    Grenade {
        origin: V3,
        dir: V3,
        cook: f32,
        nade: crate::weapons::Nade,
    },
    /// A grenade's pin is out (its fuse runs from here: held past it, it goes off in the
    /// hand).
    PullPin(crate::weapons::Nade),
    /// Put back without a throw (the pin back in).
    PinBack,
    Melee,
    UseKillstreak {
        target: Option<[f32; 2]>,
        /// The ground robot: drive it yourself (true) or let it fight on its own.
        pilot: bool,
    },
    /// Steering a killstreak vehicle (sent like `Input`, unreliable): where the pilot's
    /// client moved it and which `vehicles::keys` are held.
    Drive {
        pos: V3,
        yaw: f32,
        pitch: f32,
        keys: u8,
    },
    Chat {
        text: String,
        team_only: bool,
    },
    /// An admin command. `proof` is `rcon_proof` of the password, the connection's
    /// nonce, `seq` (higher each time) and the command: the password itself is not sent,
    /// and an overheard command cannot be sent again or changed.
    Rcon {
        seq: u32,
        proof: String,
        cmd: String,
    },
    Pong(u32),
    /// Give up spawn protection early (so you can fight).
    DropProtection,
    Disconnect,
    /// The player's language, sent before `Hello` and again when it changes: the server
    /// writes its messages to them in it. (Last in the list, and separate from `Hello`, so
    /// servers that do not know it simply skip it.)
    Lang(crate::lang::Lang),
    /// Jump out of the battle royale plane.
    BrJump,
    /// The character the player wants to be in the battle royale (`skins::SKINS`).
    SetSkin(u8),
    /// Battle royale: use a medkit.
    UseMedkit,
    /// Battle royale: a bandage, an energy drink.
    UseBandage,
    UseDrink,
    /// Battle royale: something done with an item in the inventory screen.
    Item(ItemAction),
    /// Ready (or not yet) for the match to start.
    Ready(bool),
    /// The map marker shown to the squad (None removes it).
    Marker(Option<[f32; 2]>),
    /// Jeeps and boats.
    Car(CarCmd),
    /// Death boxes.
    Box(BoxCmd),
    /// Out of the battle royale: 0 = watch the next player, 1 = the previous one,
    /// 2 = a free camera, 3 = back to watching. The server picks whom (squadmates only
    /// while the squad is still in).
    Spectate(u8),
    /// Ask for the server's leaderboards.
    Leaderboards,
    /// Battle royale: what the variable scope on gun `slot` magnifies now, tenths (for
    /// the killcam of whoever we shoot).
    ScopeZoom {
        slot: u8,
        zoom: u8,
    },
    /// Point something out to our side (the ping key): what the crosshair rests on.
    Mark(MarkAt),
    /// The use key on a thing (`interact`): its kind and id (an entity, a door's number,
    /// a squadmate, a site) and whether it is a tap or a hold starting or ending. The
    /// server checks it and answers with `S2C::InteractResult`.
    Interact {
        kind: crate::interact::Kind,
        id: u16,
        action: crate::interact::Action,
    },
    /// Came with a squad from the main lobby, sent before `Hello` (and again after it):
    /// its number (the same for all of it), how many are in it, and whether strangers may
    /// fill its empty places. The server keeps it together (one squad, or one team) and
    /// holds places for the rest of it a while.
    Squad {
        tag: u64,
        size: u8,
        fill: bool,
    },
    /// (Siege) the card taken, by its place in the offer.
    PickCard(u8),
}

impl C2S {
    /// The use key tapped on a thing.
    pub fn tap(kind: crate::interact::Kind, id: u16) -> C2S {
        C2S::Interact {
            kind,
            id,
            action: crate::interact::Action::Tap,
        }
    }
}

/// What a ping points at.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub enum MarkAt {
    /// A place (`danger`: "enemy seen here", a second press right after the first).
    Spot { pos: V3, danger: bool },
    /// Something lying on the ground, a crate or a car (entity id).
    Thing(u16),
    /// An enemy in sight (player id).
    Enemy(u8),
    /// Take down our latest ping.
    Clear,
    /// Take down this ping of ours (pinged again).
    Remove(u16),
    /// One thing inside a death box (box id, its place in the box's list: supplies first,
    /// then guns).
    BoxItem(u16, u8),
    /// «I need that»: on a squadmate's ping of a thing (again: no longer).
    Claim(u16),
}

/// A ping, as our side sees it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PingSnap {
    pub id: u16,
    /// Who put it.
    pub from: u8,
    pub what: PingWhat,
    pub pos: V3,
    /// Seconds since it was put.
    pub age: f32,
    /// Who said «I need that» (a thing pinged by somebody else).
    pub claimed: Option<u8>,
}

/// What a ping shows.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub enum PingWhat {
    /// "Going here" / "look here".
    Spot,
    /// "Enemy seen here".
    Danger,
    /// An enemy (where they were when pointed out).
    Enemy,
    Loot(LootKind, u16),
    Weapon(WeaponId),
    DeathBox,
    AirDrop,
    Car(crate::cars::CarKind),
}

/// What was on the killer's gun (battle royale): the killcam shows it as it was.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Gear {
    /// Sight (0 = iron sights).
    pub sight: u8,
    pub mods: [u8; 3],
    /// What the sight magnified (0 = the gun's own).
    pub zoom: f32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum BoxCmd {
    /// Take thing `idx` (supplies first, then guns).
    Take(u16, u8),
    /// Take all the supplies.
    TakeAll(u16),
    Close,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum CarCmd {
    Exit,
    /// The driver's controls: throttle and steering in -100..100, handbrake.
    Drive {
        throttle: i8,
        steer: i8,
        brake: bool,
    },
}

/// What can be thrown out of the battle royale inventory.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Item {
    Ammo(crate::inventory::AmmoType),
    Medkit,
    Armor,
    Helmet,
    Backpack,
    /// A spare sight of this level, from the backpack.
    Sight(u8),
    /// A spare attachment of this kind, from the backpack.
    Mod(u8),
    Bandages,
    Drinks,
    Molotovs,
    Flashes,
    Frags,
    Smokes,
    /// The gun in this hand slot.
    Weapon(u8),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum ItemAction {
    /// Throw this many of it on the ground in front of you.
    Drop(Item, u16),
    /// Put a spare sight of `level` on the gun in `slot` (the old one goes in the backpack).
    AttachSight { level: u8, slot: u8 },
    /// Take the sight off the gun in `slot` into the backpack.
    DetachSight(u8),
    /// Put a spare attachment on the gun in `slot` (one already in its place goes in the
    /// backpack).
    AttachMod { kind: u8, slot: u8 },
    /// Take every attachment off the gun in `slot` into the backpack.
    DetachMods(u8),
    /// What is at `port` (`inventory::PORT_*`) on the gun in `slot`: into the backpack
    /// (refused when it has no room).
    Detach { slot: u8, port: u8 },
    /// … onto the ground.
    DropAttached { slot: u8, port: u8 },
    /// … onto the other gun at the same place, if it fits there (what was there goes in
    /// the backpack, or onto the ground when it has no room).
    MoveAttached { from: u8, port: u8 },
    /// Something lying near by (`EntSnap::Loot`): `onto` a gun's hand slot (0, 1: a sight
    /// or attachment onto it), `ONTO_BACKPACK`, or `ONTO_ANY` (picked up by the usual
    /// rules, as with the use key).
    TakeLoot { ent: u16, onto: u8 },
}

/// `ItemAction::TakeLoot::onto`: into the backpack.
pub const ONTO_BACKPACK: u8 = 2;
/// `ItemAction::TakeLoot::onto`: by the usual rules.
pub const ONTO_ANY: u8 = 3;

#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize)]
pub struct InputState {
    pub seq: u32,
    /// Matches `S2C::Spawned::life` — inputs from a previous life are ignored.
    pub life: u16,
    pub pos: V3,
    pub vel: V3,
    pub yaw: f32,
    pub pitch: f32,
    pub stance: u8,
    pub flags: u8,
    pub slot: u8,
    /// How far in the past the client shows other players now (ms): the server rewinds
    /// its hit checks by this (up to `MAX_INTERP`) on top of half the ping.
    pub interp_ms: u16,
    /// The client's own clock when it sent this (s, from whenever it likes): the server
    /// learns from the quickest how the two clocks go together.
    pub at: f64,
    /// The newest snapshot the client has put together (its tick; 0: none): the next
    /// ones are told against it (`delta`).
    pub snap_ack: u32,
    /// The last correction taken (`S2C::Correction::n`): positions sent before it are
    /// from where the client no longer is, and are not judged.
    pub fixed: u16,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum MatchState {
    /// Waiting for enough players — free play, no score.
    Warmup,
    /// Countdown before the match/round begins (movement frozen).
    PreRound,
    Playing,
    /// Sabotage round finished, short pause.
    RoundEnd,
    /// Match finished, scoreboard shown before the next map.
    PostMatch,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct PlayerSnap {
    pub id: u8,
    pub team: Team,
    pub alive: bool,
    pub pos: V3,
    pub yaw: f32,
    pub pitch: f32,
    pub stance: u8,
    pub weapon: WeaponId,
    pub flags: u8,
    /// Battle royale character (`skins::SKINS`; 0 = team uniform).
    pub skin: u8,
    /// Battle royale squad (0 = on their own).
    pub squad: u8,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
pub struct MeSnap {
    pub alive: bool,
    pub hp: f32,
    pub slot: u8,
    pub ammo: [(u16, u16); 2],
    /// Weapons in both slots (they change when you pick one up).
    pub weapons: [WeaponId; 2],
    pub grenades: u8,
    pub smokes: u8,
    pub streak: u16,
    pub rewards: Vec<Killstreak>,
    pub respawn_in: f32,
    /// Our team has an active UAV.
    pub uav: bool,
    /// Last processed input sequence.
    pub ack_seq: u32,
    /// Plant/defuse progress 0..1 when we are doing it.
    pub progress: f32,
    /// Seconds of spawn protection left.
    pub protected: f32,
    /// The vehicle we are steering, if any.
    pub vehicle: Option<VehicleHud>,
    /// Battle royale: knocked down (crawling; `hp` is what is left before bleeding out).
    pub downed: bool,
    /// The car and seat we sit in (seat 0 drives).
    pub seat: Option<(u16, u8)>,
}

/// The vehicle a player steers, as the server sees it.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct VehicleHud {
    pub id: u16,
    pub kind: VehicleKind,
    pub pos: V3,
    pub yaw: f32,
    pub hp: f32,
    pub time_left: f32,
    /// Bombs left (bomber).
    pub ammo: u8,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum EntSnap {
    Grenade {
        id: u16,
        pos: V3,
        smoke: bool,
        /// 0 frag or smoke, `inventory::THROW_*` otherwise.
        kind: u8,
    },
    /// A patch of fire from a molotov.
    Fire {
        id: u16,
        pos: V3,
        radius: f32,
    },
    /// A smoke cloud; `age` in seconds (its size follows `consts::smoke_radius`).
    Smoke {
        id: u16,
        pos: V3,
        age: f32,
    },
    Heli {
        id: u16,
        pos: V3,
        yaw: f32,
        team: Team,
    },
    Plane {
        id: u16,
        pos: V3,
        yaw: f32,
    },
    /// A killstreak vehicle (`auto`: a robot fighting on its own).
    Vehicle {
        id: u16,
        kind: VehicleKind,
        team: Team,
        owner: u8,
        pos: V3,
        yaw: f32,
        pitch: f32,
        auto: bool,
    },
    /// A bomb falling from a drone.
    Drop {
        id: u16,
        pos: V3,
    },
    /// A dropped weapon lying on the ground.
    Weapon {
        id: u16,
        weapon: WeaponId,
        pos: V3,
        yaw: f32,
    },
    /// Battle royale supplies lying on the ground (taken by walking over them).
    Loot {
        id: u16,
        kind: LootKind,
        /// Rounds, medkits, or per cent left of a vest or helmet.
        amount: u16,
        pos: V3,
    },
    /// Everything a knocked-out player carried.
    DeathBox {
        id: u16,
        pos: V3,
    },
    /// A supply crate, coming down under its parachute or landed.
    AirDrop {
        id: u16,
        pos: V3,
        landed: bool,
    },
    /// A jeep or a boat.
    Car {
        id: u16,
        kind: crate::cars::CarKind,
        pos: V3,
        yaw: f32,
        speed: f32,
        /// How it leans with the ground (`cars::pack_tilt`).
        tilt: [i8; 2],
        /// Per cent of its health left.
        hp: u8,
        /// Who sits in each seat (255 = nobody; the driver first).
        seats: [u8; crate::cars::SEATS],
    },
}

impl EntSnap {
    pub fn id(&self) -> u16 {
        match self {
            EntSnap::Grenade { id, .. }
            | EntSnap::Fire { id, .. }
            | EntSnap::Smoke { id, .. }
            | EntSnap::Heli { id, .. }
            | EntSnap::Plane { id, .. }
            | EntSnap::Vehicle { id, .. }
            | EntSnap::Drop { id, .. }
            | EntSnap::Weapon { id, .. }
            | EntSnap::Loot { id, .. }
            | EntSnap::DeathBox { id, .. }
            | EntSnap::AirDrop { id, .. }
            | EntSnap::Car { id, .. } => *id,
        }
    }

    /// Lies where it is until somebody takes it: sent once (`S2C::Ents`), not in every
    /// snapshot.
    pub fn lies_still(&self) -> bool {
        matches!(
            self,
            EntSnap::Weapon { .. } | EntSnap::Loot { .. } | EntSnap::DeathBox { .. }
        )
    }
}

/// Battle royale supplies.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum LootKind {
    /// A box of rounds of one calibre (`amount` rounds).
    Ammo(crate::inventory::AmmoType),
    /// `amount` medkits.
    Medkit,
    /// A vest of a level 1..3 (`amount`: what is left of it, per cent).
    Armor(u8),
    /// A helmet of a level 1..3 (`amount`: per cent left).
    Helmet(u8),
    /// A backpack of a level 1..3.
    Backpack(u8),
    /// `amount` frag grenades.
    Frag,
    /// `amount` smoke grenades.
    Smoke,
    /// A sight for a gun (level 1..4: red dot, 2×, 4×, 8×).
    Sight(u8),
    /// Another attachment (`inventory::MOD_*`).
    Mod(u8),
    /// `amount` bandages.
    Bandages,
    Drink,
    Molotov,
    Flash,
}

impl LootKind {
    pub fn name(self) -> String {
        use crate::inventory::level_name;
        use crate::lang::t;
        match self {
            LootKind::Ammo(a) => a.name().into(),
            LootKind::Medkit => t("Аптечка", "Medkit").into(),
            LootKind::Armor(l) => format!("{} {}", t("Бронежилет", "Vest"), level_name(l)),
            LootKind::Helmet(l) => format!("{} {}", t("Шолом", "Helmet"), level_name(l)),
            LootKind::Backpack(l) => format!("{} {}", t("Рюкзак", "Backpack"), level_name(l)),
            LootKind::Frag => t("Осколкова граната", "Frag grenade").into(),
            LootKind::Smoke => t("Димова граната", "Smoke grenade").into(),
            LootKind::Sight(l) => crate::inventory::sight_name(l).into(),
            LootKind::Mod(k) => crate::inventory::mod_name(k).into(),
            LootKind::Bandages => t("Бинти", "Bandages").into(),
            LootKind::Drink => t("Енергетик", "Energy drink").into(),
            LootKind::Molotov => t("Коктейль Молотова", "Molotov").into(),
            LootKind::Flash => t("Світлошумова граната", "Flashbang").into(),
        }
    }
}

/// The battle royale state a player sees.
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
pub struct BrSnap {
    /// The round's weather and time of day.
    pub weather: crate::weather::Weather,
    /// Players still in the game (in the plane or on the ground).
    pub alive: u16,
    /// Safe zone now: centre x, z and radius.
    pub zone: [f32; 3],
    /// Where it shrinks to next.
    pub next: [f32; 3],
    /// Seconds until the zone starts shrinking (or, while it shrinks, until it stops).
    pub timer: f32,
    pub shrinking: bool,
    /// Damage per second outside the zone.
    pub dps: f32,
    /// The plane: position and heading, while it flies.
    pub plane: Option<(V3, f32)>,
    /// We are still in the plane (jump to leave it).
    pub in_plane: bool,
    /// How many are still in the plane (sent while we are in it too).
    pub aboard: u8,
    /// What we carry.
    pub inv: crate::inventory::Inventory,
    /// The hand slots without a gun yet (or after throwing one away), one bit each.
    pub empty: u8,
    /// The squad (us included), in a fixed order.
    pub squad: Vec<SquadMate>,
    /// Supply crates (for the map, wherever they are).
    pub drops: Vec<V3>,
    /// The red zone: centre x, z, radius, seconds before the shelling starts.
    pub red: Option<[f32; 4]>,
    /// Our round once we are out (or it is over).
    pub summary: Option<BrSummary>,
    /// Out of the round: whose eyes we watch through.
    pub watching: Option<u8>,
    /// The death box we are looking into.
    pub open_box: Option<BoxView>,
}

/// A leaderboard of the server's records.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum BoardKind {
    Kills,
    Wins,
    Longest,
    KillDeath,
    Damage,
    Matches,
}

impl BoardKind {
    pub const ALL: [BoardKind; 6] = [
        BoardKind::Kills,
        BoardKind::Wins,
        BoardKind::Longest,
        BoardKind::KillDeath,
        BoardKind::Damage,
        BoardKind::Matches,
    ];

    pub fn name(self) -> &'static str {
        use crate::lang::t;
        match self {
            BoardKind::Kills => t("Найбільше вбивств", "Most kills"),
            BoardKind::Wins => t("Найбільше перемог", "Most wins"),
            BoardKind::Longest => t("Найдальше вбивство", "Longest kill"),
            BoardKind::KillDeath => t("Вбивства / смерті", "Kills / deaths"),
            BoardKind::Damage => t("Найбільше урону (BR)", "Most damage (BR)"),
            BoardKind::Matches => t("Найбільше матчів", "Most matches"),
        }
    }

    /// A value on this board as it is shown.
    pub fn format(self, v: f32) -> String {
        match self {
            BoardKind::Longest => crate::tr!("{:.0} м", "{:.0} m", v),
            BoardKind::KillDeath => format!("{v:.2}"),
            _ => format!("{v:.0}"),
        }
    }
}

/// One leaderboard: the best ten (name, value), and where the asking player stands.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Board {
    pub kind: BoardKind,
    pub rows: Vec<(String, f32)>,
    /// (place, value) of the one who asked, if they are on it at all.
    pub mine: Option<(u16, f32)>,
}

/// One player's battle royale round in numbers.
#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize, PartialEq)]
pub struct BrStats {
    pub kills: u16,
    /// Enemies knocked down.
    pub knocks: u16,
    /// Enemies hurt within 10 s of somebody else killing them.
    pub assists: u16,
    pub damage: f32,
    /// Longest kill, metres.
    pub longest: f32,
    /// Squadmates picked up, and how many of them under fire.
    pub revives: u16,
    pub revives_under_fire: u16,
    /// Seconds from the plane taking off to being out (or to now, still in).
    pub survived: f32,
    /// Metres on foot and in a car.
    pub walked: f32,
    pub driven: f32,
}

/// What a battle royale round remembers.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum MomentKind {
    /// The kill that ended the round.
    LastShot,
    /// A kill from 300 m or further.
    LongKill,
    /// A squadmate picked up while somebody was shooting at them.
    ReviveUnderFire,
    /// The last of a whole squad.
    SquadWipe,
    /// Three kills or more in a row, each within seconds of the one before.
    Streak,
}

impl MomentKind {
    pub fn title(self) -> &'static str {
        use crate::lang::t;
        match self {
            MomentKind::LastShot => t("Останній постріл матчу", "The match's last shot"),
            MomentKind::LongKill => t("Вбивство з 300+ м", "A kill from 300+ m"),
            MomentKind::ReviveUnderFire => t(
                "Підняв напарника під вогнем",
                "Picked up a squadmate under fire",
            ),
            MomentKind::SquadWipe => t("Знищив загін", "Wiped out a squad"),
            MomentKind::Streak => t("Серія вбивств", "A killing streak"),
        }
    }
}

/// One moment of the round, for the screen at the match's end: who, whom, how far
/// (metres; kills in a streak) and with what, and when (seconds into the match). Its
/// replay comes in `S2C::ClipPart`s numbered by its place in `MatchSummary::moments`.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct BrMoment {
    pub kind: MomentKind,
    pub who: u8,
    pub who_name: String,
    pub whom: String,
    pub value: f32,
    pub weapon: Option<WeaponId>,
    pub clock: f32,
    /// `who` is a bot (the player may hide bots' moments for themselves).
    pub bot: bool,
    /// A replay of it is coming.
    pub clip: bool,
}

/// A kill in a moment's replay.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct ClipKill {
    pub t: f64,
    pub killer: Option<u8>,
    pub victim: u8,
    pub cause: Cause,
    pub headshot: bool,
    pub gear: Gear,
}

/// One tick of a moment's replay: the players, the vehicles and things around, and the
/// shots fired.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct ClipFrame {
    pub t: f64,
    pub players: Vec<PlayerSnap>,
    pub ents: Vec<EntSnap>,
    pub shots: Vec<ShotFx>,
}

/// A moment's replay, recorded by the server (a player's game sees only what is near
/// them): a few seconds around it, the players and vehicles within reach of it.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Clip {
    /// The moment itself, and whose eyes see it.
    pub t: f64,
    pub who: u8,
    pub whom: Option<u8>,
    pub frames: Vec<ClipFrame>,
    pub kills: Vec<ClipKill>,
    /// Names and sides of the players in it.
    pub names: Vec<(u8, String, Team)>,
}

impl Clip {
    /// Encoded and squeezed (LZ4), to be cut in pieces; and how big it was before.
    pub fn pack(&self) -> (Vec<u8>, usize) {
        let raw = crate::net::encode(self);
        (lz4_flex::compress_prepend_size(&raw), raw.len())
    }

    /// From the pieces put back together (None: broken).
    pub fn unpack(data: &[u8]) -> Option<Clip> {
        let raw = lz4_flex::decompress_size_prepended(data).ok()?;
        crate::net::decode(&raw)
    }
}

/// How our battle royale round went: our place, our numbers and our squad's, the round's
/// moments, and our records on this server.
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
pub struct BrSummary {
    /// Our place (0: we are out, but our squad is still in the round).
    pub place: u16,
    pub of: u16,
    pub me: BrStats,
    /// The round is over (not only for us).
    pub over: bool,
    pub matches: u32,
    pub wins: u32,
    pub total_kills: u32,
    pub best: u32,
}

/// What is in a death box: supplies, then guns (with the rounds in their magazines).
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct BoxView {
    pub id: u16,
    pub name: String,
    pub items: Vec<(LootKind, u16)>,
    pub guns: Vec<(WeaponId, u16)>,
}

/// A member of our battle royale squad.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct SquadMate {
    pub id: u8,
    pub name: String,
    /// Health (or what is left before bleeding out when downed).
    pub hp: f32,
    pub alive: bool,
    pub downed: bool,
    pub pos: V3,
    /// The marker they put on the map.
    pub marker: Option<[f32; 2]>,
    /// Knocked down: seconds left before they bleed out (0 otherwise).
    pub bleed_left: f32,
    /// Knocked down and being picked up right now.
    pub reviving: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct BombSnap {
    pub pos: V3,
    pub carrier: Option<u8>,
    /// Site (by defending team) where the bomb is planted.
    pub planted_at: Option<Team>,
    pub timer: f32,
    /// Team that may use the bomb (None = neutral at round start).
    pub owner: Option<Team>,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct ShotFx {
    pub id: u8,
    pub weapon: WeaponId,
    pub from: V3,
    pub to: V3,
    /// Hit a player (spawn a toon "pow" instead of dust).
    pub flesh: bool,
    /// Fired through a suppressor: hardly heard, no flash.
    pub quiet: bool,
    /// The server's number for this shot: each goes in two snapshots in a row (one of
    /// them may get lost, or come after a newer one), the client shows it once.
    pub seq: u32,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Snapshot {
    pub tick: u32,
    pub state: MatchState,
    pub time_left: f32,
    pub scores: [i32; 2],
    pub overtime: bool,
    pub players: Vec<PlayerSnap>,
    pub me: MeSnap,
    pub ents: Vec<EntSnap>,
    pub bomb: Option<BombSnap>,
    pub shots: Vec<ShotFx>,
    /// Battle royale only.
    pub br: Option<BrSnap>,
    /// Before the match starts: (players ready, players in total, am I ready, seconds
    /// until it starts anyway — 0: no countdown).
    pub ready: Option<(u8, u8, bool, u16)>,
    /// Pings of our side (and our own).
    pub pings: Vec<PingSnap>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ScoreRow {
    pub id: u8,
    pub name: String,
    pub team: Team,
    pub score: i32,
    pub kills: u16,
    pub deaths: u16,
    pub assists: u16,
    pub ping: u16,
    pub bot: bool,
    pub alive: bool,
    /// Battle royale: place once out (0 still in), squad (0 none), and damage dealt.
    pub place: u16,
    pub squad: u8,
    pub damage: u16,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct GameSettings {
    pub score_limit: i32,
    pub time_limit: f32,
    pub rounds_to_win: u8,
    pub friendly_fire: bool,
    pub plant_time: f32,
    pub defuse_time: f32,
    pub bomb_timer: f32,
    /// The bots' difficulty, 0..1 (the scoreboard names it).
    pub bot_skill: f32,
    /// How long (s) the server keeps the place of a player whose connection dropped, in
    /// this mode (in a battle royale only for one alive in a running round; 0: not at all),
    /// on top of the half minute it waits for a silent connection.
    pub reconnect: f32,
    /// The characters the two teams are made of this match (`skins::SIDES`).
    pub sides: crate::skins::Sides,
}

/// Server → client.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub enum S2C {
    Welcome {
        id: u8,
        server_name: String,
        motd: String,
        map: MapId,
        mode: Mode,
        settings: GameSettings,
        /// A number for this connection that goes into the proof of every admin
        /// command (`rcon_proof`), so that the password never travels.
        nonce: u64,
    },
    Reject(String),
    /// Map/mode change: the client rebuilds the level.
    MapChange {
        map: MapId,
        mode: Mode,
        settings: GameSettings,
    },
    Snapshot(Box<Snapshot>),
    Scoreboard(Vec<ScoreRow>),
    Spawned {
        pos: V3,
        yaw: f32,
        life: u16,
        loadout: Loadout,
    },
    TeamSet(Team),
    Correction {
        pos: V3,
        life: u16,
        /// Why (`fix::*`).
        why: u8,
        /// Its number (the client says it back in `InputState::fixed`).
        n: u16,
    },
    Kill {
        killer: Option<u8>,
        victim: u8,
        cause: Cause,
        headshot: bool,
        killer_name: String,
        victim_name: String,
        killer_team: Team,
        victim_team: Team,
        /// How far the killer was, metres (0: no killer, or their own doing).
        dist: u16,
        /// What was on the killer's gun.
        gear: Gear,
    },
    HitConfirm {
        kill: bool,
        headshot: bool,
    },
    Damaged {
        from: V3,
        amount: f32,
    },
    /// A flashbang went off in front of us: how hard (0..1).
    Flashed(f32),
    /// The doors that stand open and which way (1 into the room, 2 out of it); all the
    /// others are shut.
    Doors(Vec<(u16, u8)>),
    /// One door opened (1 in, 2 out) or shut (0).
    Door(u16, u8),
    /// The server's leaderboards (the answer to `C2S::Leaderboards`).
    Leaderboards(Vec<Board>),
    /// Things lying on the ground near us: new or changed ones, and the ids of those
    /// gone (taken, or left behind).
    Ents {
        add: Vec<EntSnap>,
        remove: Vec<u16>,
    },
    Explosion {
        pos: V3,
        radius: f32,
        big: bool,
    },
    /// Something broke (see `destruct`): every client applies the same blast to its map.
    Blast(crate::destruct::Blast),
    /// Every blast since the round began, in order (to someone who just joined); empty:
    /// the map is whole again.
    Blasts(Vec<crate::destruct::Blast>),
    Melee {
        id: u8,
    },
    ScorePopup {
        points: i32,
        text: String,
    },
    Chat {
        from: String,
        team: Team,
        text: String,
        team_only: bool,
    },
    Center {
        text: String,
        secs: f32,
    },
    StreakReady(Killstreak),
    StreakUsed {
        by: String,
        team: Team,
        streak: Killstreak,
    },
    Airstrike {
        from: V3,
        to: V3,
    },
    /// Artillery shells are on their way to this point (they land over a few seconds).
    Artillery {
        target: V3,
        radius: f32,
    },
    MatchEnd {
        winner: Option<Team>,
        text: String,
    },
    /// The match's best players, for the screen between matches.
    MatchSummary(MatchSummary),
    /// A piece of a moment's replay (`MatchSummary::moments[clip]`): a `Clip`, encoded
    /// and squeezed with LZ4, cut in `parts`, sent a little at a time between matches.
    ClipPart {
        clip: u8,
        part: u16,
        parts: u16,
        data: Vec<u8>,
    },
    RoundEnd {
        winner: Option<Team>,
        text: String,
    },
    BombEvent {
        text: String,
    },
    RconReply(String),
    /// Server gameplay tuning (sent after `Welcome` and whenever an admin changes it).
    Tuning(Box<crate::tuning::Tuning>),
    /// Latency probe; the client answers with `C2S::Pong(ms)`. With it, the share of
    /// this client's datagrams the server missed lately (per mille: the loss on the way up,
    /// which only the server sees).
    Ping {
        ms: u32,
        up_loss: u16,
    },
    /// The answer to `C2S::Interact`: done (`refused` None) or why not.
    InteractResult {
        kind: crate::interact::Kind,
        id: u16,
        refused: Option<crate::interact::Refusal>,
    },
    /// The match's settings changed mid-match (an admin's `set`).
    Settings(GameSettings),
    /// The server lets us go in the middle of a game, and why (a refusal to come in is
    /// `Reject`, which older games read too).
    Bye(Farewell),
    /// A snapshot told against one the client has (`delta::SnapDelta`).
    SnapDelta(Box<crate::delta::SnapDelta>),
    /// What our screen shows of an arcade mode, whenever it changes (`arcade`).
    Mode(crate::arcade::ModeInfo),
}

impl S2C {
    /// The kind of message, by name (for reports: what took a frame long).
    pub fn kind(&self) -> &'static str {
        match self {
            S2C::Welcome { .. } => "Welcome",
            S2C::Reject(..) => "Reject",
            S2C::MapChange { .. } => "MapChange",
            S2C::Snapshot(..) => "Snapshot",
            S2C::Scoreboard(..) => "Scoreboard",
            S2C::Spawned { .. } => "Spawned",
            S2C::TeamSet(..) => "TeamSet",
            S2C::Correction { .. } => "Correction",
            S2C::Kill { .. } => "Kill",
            S2C::HitConfirm { .. } => "HitConfirm",
            S2C::Damaged { .. } => "Damaged",
            S2C::Flashed(..) => "Flashed",
            S2C::Doors(..) => "Doors",
            S2C::Door(..) => "Door",
            S2C::Leaderboards(..) => "Leaderboards",
            S2C::Ents { .. } => "Ents",
            S2C::Explosion { .. } => "Explosion",
            S2C::Blast(..) => "Blast",
            S2C::Blasts(..) => "Blasts",
            S2C::Melee { .. } => "Melee",
            S2C::ScorePopup { .. } => "ScorePopup",
            S2C::Chat { .. } => "Chat",
            S2C::Center { .. } => "Center",
            S2C::StreakReady(..) => "StreakReady",
            S2C::StreakUsed { .. } => "StreakUsed",
            S2C::Airstrike { .. } => "Airstrike",
            S2C::Artillery { .. } => "Artillery",
            S2C::MatchEnd { .. } => "MatchEnd",
            S2C::MatchSummary(..) => "MatchSummary",
            S2C::ClipPart { .. } => "ClipPart",
            S2C::RoundEnd { .. } => "RoundEnd",
            S2C::BombEvent { .. } => "BombEvent",
            S2C::RconReply(..) => "RconReply",
            S2C::Tuning(..) => "Tuning",
            S2C::Ping { .. } => "Ping",
            S2C::InteractResult { .. } => "InteractResult",
            S2C::Settings(..) => "Settings",
            S2C::Bye(..) => "Bye",
            S2C::SnapDelta(..) => "SnapDelta",
            S2C::Mode(..) => "Mode",
        }
    }
}

/// Why a game ended for a player who was in it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum Farewell {
    /// The connection was lost: the server no longer has us.
    Lost,
    /// An admin sent us away, saying why.
    Kicked(String),
    /// An admin barred us from the server, saying why.
    Banned(String),
    /// The server was shut down.
    Shutdown,
}

/// The HMAC-SHA256 of an admin command under the password: over the connection's one-time
/// number, the command's own number (both of a fixed length) and its text.
fn rcon_mac(password: &str, nonce: u64, seq: u32, cmd: &str) -> hmac::Hmac<sha2::Sha256> {
    use hmac::Mac;
    let mut m = hmac::Hmac::<sha2::Sha256>::new_from_slice(password.as_bytes())
        .expect("a key of any length");
    m.update(&nonce.to_le_bytes());
    m.update(&seq.to_le_bytes());
    m.update(cmd.as_bytes());
    m
}

/// What proves an admin command comes from somebody who knows the password.
pub fn rcon_proof(password: &str, nonce: u64, seq: u32, cmd: &str) -> String {
    use hmac::Mac;
    let mac = rcon_mac(password, nonce, seq, cmd).finalize().into_bytes();
    mac.iter().map(|b| format!("{b:02x}")).collect()
}

/// Whether `proof` is the command's `rcon_proof` (takes as long whatever is wrong with it).
pub fn rcon_proved(password: &str, nonce: u64, seq: u32, cmd: &str, proof: &str) -> bool {
    use hmac::Mac;
    let digits: Option<Vec<u8>> = proof
        .chars()
        .map(|c| c.to_digit(16).map(|d| d as u8))
        .collect();
    let Some(digits) = digits.filter(|d| d.len() == 64) else {
        return false;
    };
    let mac: Vec<u8> = digits.chunks(2).map(|d| d[0] << 4 | d[1]).collect();
    rcon_mac(password, nonce, seq, cmd)
        .verify_slice(&mac)
        .is_ok()
}

/// What a player is best at in a match.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum AwardKind {
    Kills,
    Longest,
    Streak,
    Accuracy,
    Headshots,
    Blasts,
    Assists,
    Arrows,
    Knife,
    Plants,
    Defuses,
    /// Battle royale: the most damage, squadmates picked up, seconds lasted, knocks.
    Damage,
    Revives,
    Survived,
    Knocks,
}

impl AwardKind {
    pub fn title(self) -> &'static str {
        use crate::lang::t;
        match self {
            AwardKind::Kills => t("Найбільше вбивств", "Most kills"),
            AwardKind::Longest => t("Найдовший постріл", "Longest shot"),
            AwardKind::Streak => t("Найдовша серія", "Longest streak"),
            AwardKind::Accuracy => t("Найточніший", "Most accurate"),
            AwardKind::Headshots => t("Хедшоти", "Headshots"),
            AwardKind::Blasts => t("Вбивств вибухами", "Blast kills"),
            AwardKind::Assists => t("Допоміг команді", "Team player"),
            AwardKind::Arrows => t("Лучник матчу", "Archer of the match"),
            AwardKind::Knife => t("Ніж", "Knife kills"),
            AwardKind::Plants => t("Підривник", "Bomb planter"),
            AwardKind::Defuses => t("Сапер", "Bomb defuser"),
            AwardKind::Damage => t("Найбільше шкоди", "Most damage"),
            AwardKind::Revives => t("Найкращий медик", "Best medic"),
            AwardKind::Survived => t("Вижив найдовше", "Lasted longest"),
            AwardKind::Knocks => t("Найбільше збиттів", "Most knocks"),
        }
    }
}

/// One award: who, and how much (metres, kills, per cent…).
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Award {
    pub kind: AwardKind,
    pub id: u8,
    pub name: String,
    pub team: Team,
    pub value: f32,
    /// The gun it was done with (the longest shot).
    pub weapon: Option<WeaponId>,
}

/// The match's best player.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct MvpLine {
    pub id: u8,
    pub name: String,
    pub team: Team,
    pub kills: u16,
    pub deaths: u16,
    pub score: i32,
    pub weapon: WeaponId,
    /// Battle royale: their character, damage, squadmates picked up and their squad's
    /// place among the squads (0 in the team modes).
    pub skin: u8,
    pub damage: f32,
    pub revives: u16,
    pub place: u16,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct MatchSummary {
    pub mvp: Option<MvpLine>,
    pub awards: Vec<Award>,
    /// Bots are left out of the match's statistics (`bot_stats`): the tables at the end
    /// show people only.
    pub hide_bots: bool,
    /// Battle royale: the match's moments, the main one first.
    pub moments: Vec<BrMoment>,
    pub next_map: MapId,
    pub next_mode: Mode,
    /// Seconds until the next match.
    pub secs: f32,
}

#[cfg(test)]
mod rcon_tests {
    use super::*;

    /// The crate computes the standard's HMAC-SHA256 (RFC 4231, test case 2).
    #[test]
    fn hmac_is_the_standard_one() {
        use hmac::Mac;
        let mut m = hmac::Hmac::<sha2::Sha256>::new_from_slice(b"Jefe").unwrap();
        m.update(b"what do ya want for nothing?");
        let hex: String = m
            .finalize()
            .into_bytes()
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect();
        assert_eq!(
            hex,
            "5bdcc146bf60754e6a042426089575c75a003f089d2739839dec58b964ec3843"
        );
    }

    #[test]
    fn a_proof_is_for_one_command_only() {
        let p = rcon_proof("таємниця", 7, 1, "status");
        assert!(rcon_proved("таємниця", 7, 1, "status", &p));
        assert!(!rcon_proved("таємницю", 7, 1, "status", &p));
        assert!(!rcon_proved("таємниця", 8, 1, "status", &p));
        assert!(!rcon_proved("таємниця", 7, 2, "status", &p));
        assert!(!rcon_proved("таємниця", 7, 1, "statu", &p));
        for bad in ["", "таємниця", &p[1..], &p.replace(&p[..1], "x")] {
            assert!(!rcon_proved("таємниця", 7, 1, "status", bad));
        }
    }
}
