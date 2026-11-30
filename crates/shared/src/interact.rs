//! Interacting with things in the world: how near each kind must be.
//!
//! One table for the client (what the use key may aim at, what the hints offer), the
//! server (what it lets happen) and the bots. A reach is what the client offers; the
//! server measures where the player is on its side, a little behind where the client saw
//! itself, so it allows a margin on top (`server_slack`).
//!
//! Unless said otherwise a reach is measured flat (over the ground) from the player's
//! feet to the thing, with a separate limit on the height between them.

/// Weapons and loot on the ground (the use key takes them).
pub const PICKUP_REACH: f32 = 2.3;
/// …and how far above or below the feet they may be (client: 1.8; the server allows 2.0).
pub const PICKUP_HEIGHT: f32 = 1.8;
/// Walking this near a gun of a type one carries takes its ammunition.
pub const AMMO_WALK_OVER: f32 = 1.1;
/// …and how far above or below the feet that gun may be (the server's own judgement of
/// where the player is: no lag margin).
pub const AMMO_WALK_OVER_HEIGHT: f32 = 2.0;
/// Walking this near battle royale supplies takes them.
pub const SUPPLIES_WALK_OVER: f32 = 1.3;
/// A death box or a supply drop: near enough to look inside.
pub const BOX_REACH: f32 = 2.6;
/// A door: from the eyes to the middle of the doorway (not flat), and looked at.
pub const DOOR_REACH: f32 = 2.6;
/// Bots open a shut door when they come this near it (flat, without looking).
pub const BOT_DOOR_REACH: f32 = 1.6;
/// A car with a free seat (it is big: measured to its middle).
pub const CAR_REACH: f32 = 3.6;
/// …and how far above or below the feet its middle may be.
pub const CAR_HEIGHT: f32 = 2.5;
/// A knocked-down squadmate: the reviver must stay this near (not flat).
pub const REVIVE_REACH: f32 = 2.0;
/// The sabotage bomb lying on the ground: walking this near picks it up (not flat).
pub const BOMB_WALK_OVER: f32 = 1.6;
/// The planted bomb: the defuser must stay this near (not flat).
pub const DEFUSE_REACH: f32 = 2.2;
/// A bomb site: the carrier plants within this (not flat).
pub const SITE_REACH: f32 = 2.6;
/// Near the bomb or a site the use key does the bomb's work, not a pickup: the bomb
/// within this, a site within `SITE_REACH` and this margin (the client's own judgement).
pub const BOMB_NEAR: f32 = 2.4;
pub const SITE_NEAR_MARGIN: f32 = 0.4;

/// What the server allows on top of every reach the client offers (distances and
/// heights alike). The server checks where the player is on its side, which is where the
/// client was about a round trip and a tick ago: at a sprint (~5 m/s) and ~100 ms that is
/// half a metre. Too small, and a player who walked past while pressing the key is turned
/// down; too big, and a cheating client reaches through more than it should.
pub const LAG_SLACK: f32 = 0.5;

/// The server's check for a reach the client offers: `thing` within `reach` of the
/// player's feet over the ground and `height` above or below them, each with `LAG_SLACK`.
pub fn server_within(feet: glam::Vec3, thing: glam::Vec3, reach: f32, height: f32) -> bool {
    let d = thing - feet;
    glam::vec2(d.x, d.z).length() < reach + LAG_SLACK && d.y.abs() < height + LAG_SLACK
}
