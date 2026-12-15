//! Gameplay tuning shared by client and server.

/// Server simulation rate.
pub const TICK_RATE: u32 = 30;
pub const TICK_DT: f32 = 1.0 / TICK_RATE as f32;
/// Remote players are rendered this far in the past (seconds) to begin with: the client
/// then follows how its snapshots come (`MIN_INTERP`..`MAX_INTERP`) and tells the server
/// (`InputState::interp_ms`), whose lag compensation rewinds by it.
pub const INTERP_DELAY: f32 = 0.1;
pub const MIN_INTERP: f32 = 0.05;
/// …and no more than this, whatever a client says.
pub const MAX_INTERP: f32 = 0.25;
/// How far back lag compensation may ever be set to rewind (s): the history kept
/// (`HISTORY_TICKS`) covers a little more. A server's own limit is `max_rewind` in its
/// config.
pub const REWIND_LIMIT: f32 = 1.0;

pub const DEFAULT_PORT: u16 = 27015;
/// The public server list (`toon-server --master` serves it on this TCP port).
pub const MASTER_PORT: u16 = 27900;
/// Where game servers announce themselves and the game finds them (a URL, or "host:port"
/// for plain HTTP).
pub const MASTER_DEFAULT: &str = "https://master.pagani.com.ua";
pub const PROTOCOL_VERSION: u16 = 64;
/// Version of the game build: the release tag (`TW_VERSION`, set by CI for `v*` tags,
/// without the `v`); for builds made by hand the nearest `v*` git tag (see build.rs), or
/// the crate version without git.
pub const GAME_VERSION: &str = match option_env!("TW_VERSION") {
    Some(v) => v,
    None => match option_env!("TW_GIT_VERSION") {
        Some(v) => v,
        None => env!("CARGO_PKG_VERSION"),
    },
};
/// Start of the server's reject message for a client of another version (the client
/// then offers to update).
/// (The Ukrainian one is what 0.2.x clients look for.)
pub const OUTDATED: crate::lang::Text = ("Версія гри не збігається.", "Game version mismatch.");
/// Start of the reject message when the server is the older one (nothing to update on
/// the client).
pub const SERVER_OUTDATED: crate::lang::Text = (
    "Сервер старіший за твою гру.",
    "The server is older than your game.",
);
/// True for builds published as a release (they look for and install updates).
pub const RELEASE_BUILD: bool = option_env!("TW_VERSION").is_some();
/// Prefix of a connectionless server info query.
pub const QUERY_MAGIC: &[u8; 4] = b"TWQ?";
pub const QUERY_REPLY_MAGIC: &[u8; 4] = b"TWQ!";
pub const MAX_PLAYERS: usize = 64;
/// Most players on the ordinary maps (only the island has room for `MAX_PLAYERS`).
pub const MAX_PLAYERS_ARENA: usize = 32;
/// On big maps a player is told only about what is this close (m); the fog ends sooner.
pub const INTEREST_RANGE: f32 = 400.0;
/// Guns and supplies on the ground are sent this far (big maps).
pub const LOOT_RANGE: f32 = 150.0;

pub const PLAYER_RADIUS: f32 = 0.35;
pub const STAND_HEIGHT: f32 = 1.9;
pub const CROUCH_HEIGHT: f32 = 1.3;
pub const PRONE_HEIGHT: f32 = 0.6;
pub const STAND_EYE: f32 = 1.62;
pub const CROUCH_EYE: f32 = 1.06;
pub const PRONE_EYE: f32 = 0.38;

// Movement speeds, acceleration, gravity, sprint and weapon handling live in
// `tuning.rs` so server admins can change them.
pub const STEP_HEIGHT: f32 = 0.5;

pub const MAX_HEALTH: f32 = 100.0;
pub const REGEN_DELAY: f32 = 5.0;
pub const REGEN_RATE: f32 = 30.0;

/// How far the knife reaches, body to body along the ground (the two bodies' centres),
/// where the attacker saw the target (lag compensation, like a shot).
pub const MELEE_RANGE: f32 = 2.0;
/// How far above or below the attacker's feet the target's feet may be for the knife.
pub const MELEE_HEIGHT: f32 = 1.2;
pub const MELEE_DAMAGE: f32 = 135.0;
pub const MELEE_COOLDOWN: f32 = 0.9;

pub const HELI_HEIGHT: f32 = 22.0;
/// Firing an unsuppressed weapon shows you on enemy radar this long.
pub const RADAR_PING_TIME: f32 = 1.2;

pub const SAB_EXPLOSION_RADIUS: f32 = 12.0;

/// What a client may do over time, each a budget that refills (the server's checks on
/// what clients say and ask for):
/// how far a player may move: as far as their fastest goes in the time between their
/// inputs, by the client's own clock (`InputState::at`). Its stamps may run ahead of our
/// clock by this much (s) at most: the spread of the way here, not time to bank…
pub const MOVE_AHEAD_MAX: f32 = 0.25;
/// …and what we heard nothing over may be made up for afterwards up to this (s): a link
/// held up, the server's own hiccups (time standing still with the inputs coming in is
/// not saved up)…
pub const MOVE_BEHIND_MAX: f32 = 1.0;
/// …further than that, this much (m) at most, paid back by going slower (the rounding of
/// clocks and positions)…
pub const MOVE_OVER_MAX: f32 = 0.25;
/// …one input's share of time at most (s)…
pub const MOVE_GAP_MAX: f32 = 1.0;
/// …and where the server put them (a spawn, out of a car or a plane) this many seconds
/// at their fastest besides, going in a second.
pub const MOVE_GRACE_SECS: f32 = 1.0;
/// …chat lines (at most this many at once, refilling this many a second)…
pub const CHAT_BUDGET_MAX: f32 = 5.0;
pub const CHAT_PER_SEC: f32 = 0.5;
/// …and inventory actions (battle royale).
pub const ITEM_BUDGET_MAX: f32 = 12.0;
pub const ITEM_PER_SEC: f32 = 6.0;
/// …and the use key (each press casts a few rays).
pub const USE_BUDGET_MAX: f32 = 10.0;
pub const USE_PER_SEC: f32 = 8.0;

/// Ticks of position history kept for rewinding hits (40 at 30 Hz: 1.3 s).
pub const HISTORY_TICKS: usize = 40;

/// Below this height a body has fallen out of the world.
pub const FALL_OUT_Y: f32 = -15.0;

/// Footsteps give a standing player away to enemies this close (m), running faster than
/// `FOOTSTEPS_RUN_SPEED` or walking faster than `FOOTSTEPS_WALK_SPEED` (m/s).
pub const FOOTSTEPS_RUN_HEARD: f32 = 34.0;
pub const FOOTSTEPS_WALK_HEARD: f32 = 22.0;
pub const FOOTSTEPS_RUN_SPEED: f32 = 6.0;
pub const FOOTSTEPS_WALK_SPEED: f32 = 1.5;

/// Points for score events.
pub const SCORE_KILL: i32 = 10;
pub const SCORE_HEADSHOT_BONUS: i32 = 5;
pub const SCORE_ASSIST: i32 = 2;
pub const SCORE_PLANT: i32 = 25;
pub const SCORE_DEFUSE: i32 = 25;

/// Smoke grenades: fuse, how long the cloud lasts, its full radius and how fast it swells.
pub const SMOKE_FUSE: f32 = 1.6;
/// A flashbang's fuse once its pin is out (s).
pub const FLASH_FUSE: f32 = 1.5;
pub const SMOKE_TIME: f32 = 18.0;
pub const SMOKE_RADIUS: f32 = 5.0;
pub const SMOKE_GROW: f32 = 2.5;
/// The cloud's centre sits this high above where the grenade came to rest.
pub const SMOKE_LIFT: f32 = 1.4;

/// Radius of a smoke cloud `age` seconds after it popped: swells, holds, then thins out.
pub fn smoke_radius(age: f32) -> f32 {
    if !(0.0..SMOKE_TIME).contains(&age) {
        return 0.0;
    }
    let grow = (age / SMOKE_GROW).min(1.0);
    let grow = 1.0 - (1.0 - grow) * (1.0 - grow);
    let fade = ((SMOKE_TIME - age) / 3.0).min(1.0);
    SMOKE_RADIUS * grow * fade.sqrt()
}
