//! Interacting with things in the world: what there is to use (`Kind`, `Interactable`),
//! how near each kind must be, and which one the use key works on (`choose`).
//!
//! One table for the client (what the use key may aim at, what the hints offer), the
//! server (what it lets happen) and the bots. A reach is what the client offers; the
//! server measures where the player is on its side, a little behind where the client saw
//! itself, so it allows a margin on top (`LAG_SLACK`).
//!
//! Unless said otherwise a reach is measured flat (over the ground) from the player's
//! feet to the thing, with a separate limit on the height between them.
//!
//! A new kind of thing to use: a variant of `Kind` and its line in each `match` below
//! (reach, how it is measured, tap or hold, its hint); whoever has such things lists
//! them as `Interactable`s, and `choose` does the rest.

use crate::lang::{prompt, Text};
use crate::physics::World;
use glam::{vec2, Vec3};
use serde::{Deserialize, Serialize};

/// Weapons and loot on the ground (the use key takes them).
pub const PICKUP_REACH: f32 = 2.3;
/// …and how far above or below the feet they may be (the server allows `LAG_SLACK` more).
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
/// A landed supply crate opens after the key is held on it this long (s).
pub const SUPPLY_DROP_HOLD: f32 = 1.5;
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

/// What kind of thing the use key works on.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Kind {
    /// A weapon lying on the ground (taken; with a full hand, swapped).
    Weapon,
    /// Battle royale supplies lying on the ground.
    Loot,
    /// Everything a knocked-out player carried: opened to take from.
    DeathBox,
    /// A landed supply crate.
    SupplyDrop,
    /// A door (`open`: it stands open, the key shuts it).
    Door { open: bool },
    /// A free seat in a jeep or a boat: the thing is the car, and the free seat nearest
    /// to us is taken (`CarState::seat_for`). `change`: we sit in it already and move to
    /// another free seat, the thing is that seat's number.
    Seat { change: bool },
    /// A knocked-down squadmate (held).
    Revive,
    /// The sabotage bomb lying on the ground.
    Bomb,
    /// A bomb site: planting there (held), or defusing the bomb planted there (held).
    BombSite { defuse: bool },
}

/// What the player does with the use key on a thing (`C2S::Interact`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Action {
    /// A press (things that are not `Kind::held`).
    Tap,
    /// The key goes down on a held thing: the server counts the time from here.
    HoldStart,
    /// The key came up (or the player turned away) before the time was up.
    HoldCancel,
}

/// Why the server turned an interaction down (`S2C::InteractResult`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Refusal {
    /// It is not there any more (somebody else took it first, it burned out…).
    Gone,
    /// Further than the reach and the lag margin.
    TooFar,
    /// A wall or the like between the hand and it.
    Blocked,
    /// Not in this state (knocked down, dead, in the plane, in a seat…).
    NotNow,
    /// Wanted held, was tapped (or the other way round).
    WrongAction,
    /// Taken already, no room, no free seat, too soon after the last time.
    Unavailable,
}

impl Refusal {
    /// What the player is told.
    pub fn text(self) -> Text {
        use crate::lang::refusal as r;
        match self {
            Refusal::Gone => r::GONE,
            Refusal::TooFar => r::TOO_FAR,
            Refusal::Blocked => r::BLOCKED,
            Refusal::NotNow => r::NOT_NOW,
            Refusal::WrongAction => r::WRONG_ACTION,
            Refusal::Unavailable => r::UNAVAILABLE,
        }
    }
}

/// How a reach is measured.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Measure {
    /// Flat from the feet, with a separate limit on the height.
    Feet,
    /// Straight from the eyes (doors: their middle is at head height).
    Eye,
}

impl Kind {
    /// How near (see `Measure`).
    pub fn reach(self) -> f32 {
        match self {
            Kind::Weapon | Kind::Loot => PICKUP_REACH,
            Kind::DeathBox | Kind::SupplyDrop => BOX_REACH,
            Kind::Door { .. } => DOOR_REACH,
            Kind::Seat { .. } => CAR_REACH,
            Kind::Revive => REVIVE_REACH,
            Kind::Bomb => BOMB_NEAR,
            Kind::BombSite { defuse: false } => SITE_REACH,
            Kind::BombSite { defuse: true } => DEFUSE_REACH,
        }
    }

    /// How far above or below the feet (for `Measure::Feet`).
    pub fn height(self) -> f32 {
        match self {
            Kind::Seat { .. } => CAR_HEIGHT,
            _ => PICKUP_HEIGHT,
        }
    }

    pub fn measure(self) -> Measure {
        match self {
            Kind::Door { .. } => Measure::Eye,
            _ => Measure::Feet,
        }
    }

    /// Held for a while (the server counts the time), not a tap.
    pub fn held(self) -> bool {
        matches!(
            self,
            Kind::Revive | Kind::BombSite { .. } | Kind::SupplyDrop
        )
    }

    /// Added to the score in `choose` (lower wins): what lies on the ground comes before a
    /// door or a car next to it.
    pub fn bias(self) -> f32 {
        match self {
            Kind::Door { .. } => 0.8,
            Kind::Seat { .. } => 1.5,
            _ => 0.0,
        }
    }

    /// How far from the line of sight it may be (radians) and still be what the key
    /// works on; right at one's feet, anything goes (`NEAR_CONE`).
    pub fn cone(self) -> f32 {
        match self {
            Kind::Door { .. } => 0.9,
            // (a squadmate on the ground, a site, a crate one stands by: in any direction
            // one looks)
            Kind::Revive | Kind::BombSite { .. } | Kind::SupplyDrop => std::f32::consts::PI,
            Kind::Seat { .. } | Kind::Bomb => NEAR_CONE,
            _ => 0.55,
        }
    }

    /// How far above where it lies the eye aims at it (the middle of a gun, a box).
    pub fn lift(self) -> f32 {
        match self {
            Kind::Weapon => 0.1,
            Kind::Loot => 0.2,
            Kind::DeathBox | Kind::SupplyDrop => 0.3,
            _ => 0.0,
        }
    }

    /// What the hint says the key does (the verb; the thing's name is the caller's).
    pub fn prompt(self) -> Text {
        match self {
            Kind::Weapon | Kind::Loot => prompt::PICK_UP,
            Kind::DeathBox => prompt::SEARCH_BOX,
            Kind::SupplyDrop => prompt::OPEN_CRATE,
            Kind::Door { open: false } => prompt::OPEN_DOOR,
            Kind::Door { open: true } => prompt::SHUT_DOOR,
            Kind::Seat { change: false } => prompt::GET_IN,
            Kind::Seat { change: true } => prompt::CHANGE_SEAT,
            Kind::Revive => prompt::REVIVE,
            Kind::Bomb => prompt::TAKE_BOMB,
            Kind::BombSite { defuse: false } => prompt::PLANT,
            Kind::BombSite { defuse: true } => prompt::DEFUSE,
        }
    }
}

/// Within this (flat) a thing at one's feet counts in any direction one looks.
pub const NEAR_FLAT: f32 = 0.9;
/// …that is, within this angle.
pub const NEAR_CONE: f32 = 1.4;
/// The thing the key worked on last stays chosen unless another scores this much better:
/// two guns side by side do not flicker in the hint.
pub const STICKY: f32 = 0.35;

/// What the use key may work on: which thing, where (the point looked at), what kind.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Interactable {
    pub kind: Kind,
    /// The thing's id among its kind (an entity, a door's number, a player…).
    pub id: u16,
    /// Where it is: the point looked at and reached to.
    pub pos: Vec3,
}

/// Which thing: its kind and id.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Target {
    pub kind: Kind,
    pub id: u16,
}

impl Interactable {
    pub fn target(&self) -> Target {
        Target {
            kind: self.kind,
            id: self.id,
        }
    }
}

/// Who reaches: where the feet and eyes are and where they look.
#[derive(Clone, Copy, Debug)]
pub struct Reacher {
    pub feet: Vec3,
    pub eye: Vec3,
    /// Unit vector.
    pub look: Vec3,
}

impl Reacher {
    /// Near enough, measured as the kind wants (the client's judgement: no lag margin).
    pub fn in_reach(&self, it: &Interactable) -> bool {
        self.within(it, 0.0)
    }

    /// The server's check of what a client asks to use: near enough with `LAG_SLACK` on
    /// every limit, and reachable by hand (not through a wall).
    pub fn server_allows(&self, world: &World, it: &Interactable) -> bool {
        self.server_check(world, it).is_ok()
    }

    /// `server_allows`, saying why not.
    pub fn server_check(&self, world: &World, it: &Interactable) -> Result<(), Refusal> {
        if !self.within(it, LAG_SLACK) {
            Err(Refusal::TooFar)
        } else if !self.sees(world, it) {
            Err(Refusal::Blocked)
        } else {
            Ok(())
        }
    }

    fn within(&self, it: &Interactable, slack: f32) -> bool {
        match it.kind.measure() {
            Measure::Feet => {
                let d = it.pos - self.feet;
                vec2(d.x, d.z).length() <= it.kind.reach() + slack
                    && d.y.abs() <= it.kind.height() + slack
            }
            Measure::Eye => self.eye.distance(it.pos) <= it.kind.reach() + slack,
        }
    }

    /// Whether a hand reaches it: a few rays from the eyes (to the point, a little above
    /// and to either side), cloth and nets no obstacle, any ray clear enough.
    pub fn sees(&self, world: &World, it: &Interactable) -> bool {
        let side = self.look.cross(Vec3::Y).normalize_or_zero() * 0.2;
        let up = Vec3::Y * 0.25;
        // (the last bit of each ray is the thing itself, a door panel, the crate's lid)
        [Vec3::ZERO, up, side, -side]
            .iter()
            .any(|o| world.reach_clear(self.eye, it.pos + Vec3::Y * it.kind.lift() + *o, REACH_END))
    }

    /// The score `choose` ranks by, lower first: how far off the line of sight (most),
    /// how far away (a little), the kind's bias. None: not in reach or not looked at.
    pub fn score(&self, it: &Interactable) -> Option<f32> {
        if !self.in_reach(it) {
            return None;
        }
        let to = it.pos + Vec3::Y * it.kind.lift() - self.eye;
        let angle = to
            .normalize_or_zero()
            .dot(self.look)
            .clamp(-1.0, 1.0)
            .acos();
        let d = it.pos - self.feet;
        let flat = vec2(d.x, d.z).length();
        let cone = if flat < NEAR_FLAT && it.kind.measure() == Measure::Feet {
            NEAR_CONE
        } else {
            it.kind.cone()
        };
        let dist = match it.kind.measure() {
            Measure::Feet => flat,
            Measure::Eye => to.length(),
        };
        (angle < cone).then_some(angle * 4.0 + dist * 0.25 + it.kind.bias())
    }
}

/// The last this much of a reach ray may be blocked (by the thing itself).
const REACH_END: f32 = 0.35;

/// What the use key works on, among `things`: in reach, looked at, reachable by hand
/// (not through a wall), the best `score`; `last` (what it worked on the frame before)
/// stays unless another is `STICKY` better. The same for the client's hint, the server's
/// check and the bots.
pub fn choose(
    who: &Reacher,
    things: &[Interactable],
    last: Option<Target>,
    world: &World,
) -> Option<Interactable> {
    let mut scored: Vec<(f32, &Interactable)> = things
        .iter()
        .filter_map(|it| {
            let s = who.score(it)?;
            Some((
                if Some(it.target()) == last {
                    s - STICKY
                } else {
                    s
                },
                it,
            ))
        })
        .collect();
    scored.sort_by(|a, b| a.0.total_cmp(&b.0));
    // (the rays are the dear part: only for the best, until one is reachable)
    scored
        .into_iter()
        .find(|(_, it)| who.sees(world, it))
        .map(|(_, it)| *it)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::map::{Map, MapBuilder, MapId};
    use glam::vec3;

    /// Flat ground, a brick wall across x = 2, an awning across x = -2.
    fn world() -> World {
        let mut b = MapBuilder::new();
        b.ground_and_bounds(vec2(-20.0, -20.0), vec2(20.0, 20.0), [0; 3], [0; 3], 5.0);
        b.block(2.0, 0.0, -5.0, 2.3, 3.0, 5.0, [200; 3]);
        b.cloth(-2.05, 0.0, -5.0, -2.0, 3.0, 5.0, [255; 3]);
        World::from_map(&Map {
            id: MapId::Depot,
            name: "test",
            min: vec2(-20.0, -20.0),
            max: vec2(20.0, 20.0),
            boxes: b.boxes,
            ladders: b.ladders,
            spawns: [Vec::new(), Vec::new()],
            bomb: Vec3::ZERO,
            sites: [Vec3::ZERO; 2],
            sky: [0; 3],
            fog: [0; 3],
            tint: [1.0; 3],
            terrain: None,
            loot: Vec::new(),
            nav_detail: Vec::new(),
            car_spots: Vec::new(),
            doors: Vec::new(),
            places: Vec::new(),
        })
    }

    /// Standing at the origin looking along `look` (level unless said).
    fn at(look: Vec3) -> Reacher {
        Reacher {
            feet: Vec3::ZERO,
            eye: vec3(0.0, 1.6, 0.0),
            look: look.normalize(),
        }
    }

    fn gun(id: u16, x: f32, z: f32) -> Interactable {
        Interactable {
            kind: Kind::Weapon,
            id,
            pos: vec3(x, 0.0, z),
        }
    }

    #[test]
    fn the_one_looked_at_in_reach_wins() {
        let w = world();
        let down = vec3(1.0, -0.6, 0.0);
        // in reach, ahead: chosen; out of reach or behind: not
        assert_eq!(
            choose(&at(down), &[gun(1, 1.5, 0.0)], None, &w).map(|t| t.id),
            Some(1)
        );
        assert_eq!(choose(&at(down), &[gun(1, 2.6, 0.0)], None, &w), None);
        assert_eq!(choose(&at(down), &[gun(1, -1.5, 0.0)], None, &w), None);
        // right at one's feet, anywhere goes
        assert_eq!(
            choose(&at(down), &[gun(1, -0.5, 0.3)], None, &w).map(|t| t.id),
            Some(1)
        );
        // of two, the one nearer the line of sight
        let two = [gun(1, 1.5, 0.8), gun(2, 1.5, -0.1)];
        assert_eq!(choose(&at(down), &two, None, &w).map(|t| t.id), Some(2));
    }

    #[test]
    fn not_through_a_wall_but_through_cloth() {
        let w = world();
        // a gun behind the brick wall, in reach and looked at: no
        let behind = Interactable {
            kind: Kind::Weapon,
            id: 1,
            pos: vec3(2.4, 0.0, 0.0),
        };
        let me = Reacher {
            feet: vec3(0.6, 0.0, 0.0),
            eye: vec3(0.6, 1.6, 0.0),
            look: vec3(1.0, -0.6, 0.0).normalize(),
        };
        assert!(me.score(&behind).is_some(), "in reach and looked at");
        assert_eq!(choose(&me, &[behind], None, &w), None);
        // the same behind the awning: the hand goes through
        let under = Interactable {
            pos: vec3(-2.4, 0.0, 0.0),
            ..behind
        };
        let me = Reacher {
            feet: vec3(-0.6, 0.0, 0.0),
            eye: vec3(-0.6, 1.6, 0.0),
            look: vec3(-1.0, -0.6, 0.0).normalize(),
        };
        assert_eq!(choose(&me, &[under], None, &w).map(|t| t.id), Some(1));
    }

    #[test]
    fn a_thing_inside_a_box_is_reached_but_not_from_inside_one() {
        let w = world();
        // a gun sunk into the wall's top, reached from in front of it: yes
        let me = Reacher {
            feet: vec3(1.2, 0.0, 0.0),
            eye: vec3(1.2, 1.6, 0.0),
            look: vec3(1.0, -0.6, 0.0).normalize(),
        };
        assert!(me.sees(&w, &gun(1, 2.15, 0.0)));
        // eyes inside the wall (pressed into it), the gun beyond it: no
        let pressed = Reacher {
            feet: vec3(2.1, 0.0, 0.0),
            eye: vec3(2.1, 1.6, 0.0),
            look: vec3(1.0, -0.6, 0.0).normalize(),
        };
        assert!(!pressed.sees(&w, &gun(1, 3.0, 0.0)));
    }

    #[test]
    fn the_last_one_stays_unless_another_is_clearly_better() {
        let w = world();
        let me = at(vec3(1.0, -0.6, 0.0));
        // two guns almost equally near the line of sight: whichever was chosen stays
        let two = [gun(1, 1.5, 0.12), gun(2, 1.5, -0.1)];
        let first = choose(&me, &two, None, &w).unwrap();
        assert_eq!(first.id, 2);
        let held = Some(Target {
            kind: Kind::Weapon,
            id: 1,
        });
        assert_eq!(choose(&me, &two, held, &w).map(|t| t.id), Some(1));
        // …but not when the other is right in the crosshair and the last far to the side
        let apart = [gun(1, 1.5, 0.9), gun(2, 1.5, 0.0)];
        assert_eq!(choose(&me, &apart, held, &w).map(|t| t.id), Some(2));
    }

    #[test]
    fn kinds_measure_their_own_way() {
        let w = world();
        let me = at(vec3(1.0, 0.0, 0.0));
        // a door: from the eyes to the middle of the doorway
        let door = |x: f32| Interactable {
            kind: Kind::Door { open: false },
            id: 0,
            pos: vec3(x, 1.2, 0.0),
        };
        assert!(me.in_reach(&door(1.9)) && !me.in_reach(&door(2.7)));
        // a car: further than a gun
        let car = Interactable {
            kind: Kind::Seat { change: false },
            id: 9,
            pos: vec3(-3.4, 0.8, 0.0),
        };
        assert!(me.in_reach(&car) && !me.in_reach(&gun(1, -3.4, 0.0)));
        // a gun on the ground in front of the door, looking a little down: the gun first
        let things = [door(1.9), gun(3, 1.4, 0.0)];
        let down = at(vec3(1.0, -0.5, 0.0));
        assert_eq!(choose(&down, &things, None, &w).map(|t| t.id), Some(3));
        // looking at the door itself: the door
        assert_eq!(choose(&me, &things, None, &w).map(|t| t.id), Some(0));
        assert!(Kind::Revive.held() && !Kind::Weapon.held());
    }
}
