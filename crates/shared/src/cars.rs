//! Jeeps and boats in the battle royale: anybody can get in, the driver steers, the
//! passengers may shoot. The server drives them; the driver's client runs the same step to
//! see its own car answer at once.

use crate::physics::{Aabb, World};
use crate::{look_dir, wrap_angle};
use glam::{vec3, Quat, Vec3};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum CarKind {
    Jeep,
    Boat,
}

/// Seats: the driver first.
pub const SEATS: usize = 4;

impl CarKind {
    pub fn name(self) -> &'static str {
        match self {
            CarKind::Jeep => crate::lang::t("Джип", "Jeep"),
            CarKind::Boat => crate::lang::t("Човен", "Boat"),
        }
    }
    pub fn max_speed(self) -> f32 {
        match self {
            CarKind::Jeep => 24.0,
            CarKind::Boat => 16.0,
        }
    }
    pub fn health(self) -> f32 {
        match self {
            CarKind::Jeep => 450.0,
            CarKind::Boat => 300.0,
        }
    }
    /// Half the footprint: across, along.
    pub fn half(self) -> (f32, f32) {
        match self {
            CarKind::Jeep => (1.05, 2.1),
            CarKind::Boat => (1.0, 2.4),
        }
    }
    /// Where a seat is, relative to the car (x to the right, z forward), and how high the
    /// sitter's feet are.
    pub fn seat(self, k: usize) -> Vec3 {
        let (x, z) = [(-0.45, 0.35), (0.45, 0.35), (-0.45, -0.85), (0.45, -0.85)][k % SEATS];
        let y = match self {
            CarKind::Jeep => 0.45,
            CarKind::Boat => 0.15,
        };
        vec3(x, y, z)
    }
}

/// Where a car waits at the start of a round.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CarSpot {
    pub pos: Vec3,
    pub yaw: f32,
    pub kind: CarKind,
}

/// Where a car is and how it moves.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct CarState {
    pub pos: Vec3,
    pub yaw: f32,
    /// Along the heading (negative: reversing).
    pub speed: f32,
    /// Falling (off a ledge).
    pub vy: f32,
    /// Which way it last ran into something: 1 forward, -1 backing, 0 nothing yet.
    pub hit: f32,
    /// How the body leans with the ground under its wheels (radians, smoothed): nose up,
    /// and its right side up.
    pub pitch: f32,
    pub roll: f32,
}

/// What the driver does: throttle and steering (-1..1), handbrake.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct CarInput {
    pub throttle: f32,
    pub steer: f32,
    pub brake: bool,
}

impl CarState {
    pub fn forward(&self) -> Vec3 {
        look_dir(self.yaw, 0.0)
    }
    /// Unit vector to the car's right.
    pub fn right(&self) -> Vec3 {
        let f = self.forward();
        vec3(-f.z, 0.0, f.x)
    }
    /// A point given relative to the car (x right, y up, z forward) in the world.
    pub fn to_world(&self, local: Vec3) -> Vec3 {
        self.pos + self.right() * local.x + Vec3::Y * local.y + self.forward() * local.z
    }
    /// The body's turn: heading, then its lean with the ground.
    pub fn rot(&self) -> Quat {
        Quat::from_rotation_y(self.yaw)
            * Quat::from_rotation_x(self.pitch)
            * Quat::from_rotation_z(self.roll)
    }
    /// The lean alone, as a turn in the world (about the car's feet): what tilts its
    /// sitters along with it, whichever way they look.
    pub fn tilt(&self) -> Quat {
        self.rot() * Quat::from_rotation_y(-self.yaw)
    }
    /// A point of the body (x right, y up, z forward) in the world, leaning with it: seats,
    /// the model's parts. (`to_world` keeps level: where the wheels and bumpers reach.)
    pub fn to_body(&self, local: Vec3) -> Vec3 {
        self.pos + self.rot() * vec3(local.x, local.y, -local.z)
    }
    pub fn velocity(&self) -> Vec3 {
        self.forward() * self.speed + Vec3::Y * self.vy
    }
    /// The seat someone standing at `from` gets into: the free one nearest to them — by
    /// the driver's door the wheel, by a back door that back seat; taken, the nearest free
    /// one. None when the car is full. (The server seats them by it, the client's hint
    /// names it.)
    pub fn seat_for(&self, kind: CarKind, free: [bool; SEATS], from: Vec3) -> Option<usize> {
        (0..SEATS).filter(|&k| free[k]).min_by(|&a, &b| {
            let d = |k: usize| {
                let s = self.to_world(kind.seat(k));
                (s.x - from.x).powi(2) + (s.z - from.z).powi(2)
            };
            d(a).total_cmp(&d(b))
        })
    }
}

fn water(world: &World) -> Option<f32> {
    world.terrain.as_ref().map(|t| t.water)
}

/// Can the car stand at `p` (its feet at `p.y`)? Returns the height it rests at.
fn rest_at(world: &World, kind: CarKind, s: &CarState, p: Vec3) -> Option<f32> {
    let ground = world.ground(p.x, p.z);
    let (hx, hz) = kind.half();
    let probe = CarState { pos: p, ..*s };
    match kind {
        CarKind::Boat => {
            // only on water deep enough, at its surface
            let w = water(world)?;
            for (x, z) in [(0.0, hz), (-hx, hz * 0.5), (hx, hz * 0.5), (0.0, -hz)] {
                let q = probe.to_world(vec3(x, 0.0, z));
                if world.ground(q.x, q.z).is_some_and(|g| g > w - 0.5) {
                    return None;
                }
            }
            Some(w - 0.15)
        }
        CarKind::Jeep => {
            let floor = world.floor_below(p + vec3(0.0, 1.0, 0.0), 6.0)?;
            // not into deep water (a bridge over it is fine: what counts is what the wheels
            // stand on, not the river bed under the deck)
            if let (Some(g), Some(w)) = (ground, water(world)) {
                if g < w - 0.45 && floor < w + 0.2 {
                    return None;
                }
            }
            // a kerb is fine, a wall is not
            if floor > s.pos.y + 0.8 {
                return None;
            }
            // nothing solid in the way at body height
            for (x, z) in [
                (-hx, hz),
                (hx, hz),
                (0.0, hz),
                (-hx, -hz),
                (hx, -hz),
                (-hx, 0.0),
                (hx, 0.0),
            ] {
                let q = probe.to_world(vec3(x, 0.0, z));
                let bb = Aabb {
                    min: vec3(q.x - 0.15, floor + 0.55, q.z - 0.15),
                    max: vec3(q.x + 0.15, floor + 1.5, q.z + 0.15),
                };
                if world.overlaps(&bb) {
                    return None;
                }
            }
            Some(floor)
        }
    }
}

/// Turns tried, smallest first, to slide along what a car ran into (degrees).
const SLIDE: [u8; 7] = [5, 10, 15, 25, 35, 50, 65];

/// Moves the car to `to` resting at `y`: on the ground (or the water), or falling off a
/// ledge.
fn settle(s: &mut CarState, kind: CarKind, to: Vec3, y: f32, dt: f32) {
    s.pos.x = to.x;
    s.pos.z = to.z;
    if y >= s.pos.y - 0.4 || kind == CarKind::Boat {
        s.pos.y = y;
        s.vy = 0.0;
    } else {
        s.vy -= 20.0 * dt;
        s.pos.y = (s.pos.y + s.vy * dt).max(y);
        if s.pos.y <= y {
            s.vy = 0.0;
        }
    }
}

/// Steepest lean the body takes (radians, about 29°).
const MAX_TILT: f32 = 0.5;

/// The lean in a network message: hundredths of a radian, pitch then roll.
pub fn pack_tilt(s: &CarState) -> [i8; 2] {
    let q = |a: f32| (a * 100.0).round().clamp(-127.0, 127.0) as i8;
    [q(s.pitch), q(s.roll)]
}

/// Back from `pack_tilt`: pitch, roll.
pub fn unpack_tilt(t: [i8; 2]) -> (f32, f32) {
    (t[0] as f32 / 100.0, t[1] as f32 / 100.0)
}

/// How the body would lean standing where it is: from the heights under its four wheels
/// (a wheel over nothing, or against a wall, counts as level with the car). A boat sits
/// level: the water has no waves.
fn lean_at(world: &World, kind: CarKind, s: &CarState) -> (f32, f32) {
    if kind == CarKind::Boat {
        return (0.0, 0.0);
    }
    let (hx, hz) = kind.half();
    let (wx, wz) = (hx, hz - 0.8);
    let h = |x: f32, z: f32| {
        let q = s.to_world(vec3(x, 0.0, z));
        world
            .floor_below(vec3(q.x, s.pos.y + 0.9, q.z), 2.4)
            .unwrap_or(s.pos.y)
    };
    let (fl, fr, bl, br) = (h(-wx, wz), h(wx, wz), h(-wx, -wz), h(wx, -wz));
    let pitch = ((fl + fr) * 0.5 - (bl + br) * 0.5).atan2(2.0 * wz);
    let roll = ((fr + br) * 0.5 - (fl + bl) * 0.5).atan2(2.0 * wx);
    (
        pitch.clamp(-MAX_TILT, MAX_TILT),
        roll.clamp(-MAX_TILT, MAX_TILT),
    )
}

/// One step of driving. Returns the speed of a crash: what of the car's speed went into
/// what it ran into (0 when nothing was hit, little when it only grazed it). The body then
/// leans towards the ground under its wheels, smoothly (in the air it keeps its lean).
pub fn car_step(world: &World, kind: CarKind, s: &mut CarState, inp: CarInput, dt: f32) -> f32 {
    let crash = drive(world, kind, s, inp, dt);
    if s.vy == 0.0 {
        let (p, r) = lean_at(world, kind, s);
        let k = 1.0 - (-10.0 * dt).exp();
        s.pitch += (p - s.pitch) * k;
        s.roll += (r - s.roll) * k;
    }
    crash
}

fn drive(world: &World, kind: CarKind, s: &mut CarState, inp: CarInput, dt: f32) -> f32 {
    let max = kind.max_speed();
    let throttle = inp.throttle.clamp(-1.0, 1.0);
    let steer = inp.steer.clamp(-1.0, 1.0);
    // engine, brakes and rolling resistance
    let mut a = if throttle > 0.05 {
        if s.speed < -0.5 {
            16.0 * throttle
        } else {
            9.0 * throttle
        }
    } else if throttle < -0.05 {
        if s.speed > 0.5 {
            16.0 * throttle
        } else {
            6.0 * throttle
        }
    } else {
        -s.speed.signum() * 3.0
    };
    if inp.brake {
        a = -s.speed.signum() * 18.0;
    }
    let before = s.speed;
    s.speed += a * dt;
    if throttle.abs() <= 0.05 && before.signum() != s.speed.signum() {
        s.speed = 0.0;
    }
    s.speed = s.speed.clamp(-max * 0.3, max);
    // steering bites harder the faster you go (up to a point, soon enough to manoeuvre
    // out of a tight spot), and reverses backwards
    let grip = (s.speed / 3.5).clamp(-1.0, 1.0);
    let rate = match kind {
        CarKind::Jeep => 1.5,
        CarKind::Boat => 1.0,
    };
    // where it stands now is clear (or it is wedged against something already)
    let free_now = rest_at(world, kind, s, s.pos).is_some();
    let old_yaw = s.yaw;
    s.yaw = wrap_angle(s.yaw + steer * rate * grip * dt);
    // turning does not swing the body into a tree or a wall
    if free_now && s.yaw != old_yaw && rest_at(world, kind, s, s.pos).is_none() {
        s.yaw = old_yaw;
    }

    let next = s.pos + s.forward() * s.speed * dt;
    // wedged against what it ran into: it may always back away from it (the way it was
    // not going when it hit)
    let backing_off = !free_now && s.hit != 0.0 && s.speed * s.hit < -0.01;
    match rest_at(world, kind, s, next) {
        None if backing_off => {
            s.pos.x = next.x;
            s.pos.z = next.z;
            0.0
        }
        Some(y) => {
            if s.speed.abs() > 0.3 {
                s.hit = 0.0;
            }
            settle(s, kind, next, y, dt);
            0.0
        }
        None => {
            // a glancing touch: it slides along what is in the way, turning with it, and
            // only the part of its speed that went into it (across its face) counts as a
            // blow; the smallest turn that is free tells the face's direction
            let v = s.speed;
            if v.abs() > 0.3 && free_now {
                for deg in SLIDE {
                    for side in [1.0f32, -1.0] {
                        let phi = (deg as f32).to_radians();
                        let along = CarState {
                            yaw: wrap_angle(s.yaw + side * phi),
                            ..*s
                        };
                        let to = s.pos + along.forward() * v * phi.cos() * dt;
                        if let Some(y) = rest_at(world, kind, &along, to) {
                            s.yaw = along.yaw;
                            s.speed = v * phi.cos();
                            settle(s, kind, to, y, dt);
                            return (v * phi.sin()).abs();
                        }
                    }
                }
            }
            // head on: bounce back a little
            let crash = s.speed.abs();
            if s.speed != 0.0 {
                s.hit = s.speed.signum();
            }
            s.speed = -s.speed * 0.25;
            crash
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::map::MapId;
    use glam::vec2;
    use std::f32::consts::PI;

    /// Rammed into a wall with the wheel turned towards it, a jeep still backs out and
    /// drives away; one wedged in already backs out too.
    #[test]
    fn a_jeep_backs_out_of_a_crash() {
        let map = crate::maps::test_yard();
        let world = World::from_map(&map);
        let dt = 1.0 / 30.0;
        // east of the warehouse (its east wall's face is at x = -20), heading west at it
        let mut s = CarState {
            pos: vec3(-6.0, 0.0, -8.0),
            yaw: std::f32::consts::FRAC_PI_2,
            ..Default::default()
        };
        let ram = CarInput {
            throttle: 1.0,
            steer: 1.0,
            brake: false,
        };
        let mut crashes = 0;
        for _ in 0..(4.0 / dt) as usize {
            if car_step(&world, CarKind::Jeep, &mut s, ram, dt) > 0.0 {
                crashes += 1;
            }
        }
        assert!(crashes > 0, "never reached the wall: {:?}", s.pos);
        let at_wall = s.pos;
        let back = CarInput {
            throttle: -1.0,
            steer: -1.0,
            brake: false,
        };
        for _ in 0..(3.0 / dt) as usize {
            car_step(&world, CarKind::Jeep, &mut s, back, dt);
        }
        assert!(
            s.pos.distance(at_wall) > 4.0,
            "stuck by the wall: {:?} from {:?}",
            s.pos,
            at_wall
        );
        // and drives off forwards again
        let go = CarInput {
            throttle: 1.0,
            steer: 0.0,
            brake: false,
        };
        let from = s.pos;
        for _ in 0..(2.0 / dt) as usize {
            car_step(&world, CarKind::Jeep, &mut s, go, dt);
        }
        assert!(s.pos.distance(from) > 3.0, "cannot drive off: {:?}", s.pos);

        // wedged: its nose in the wall already (as after a hard crash)
        let (_, hz) = CarKind::Jeep.half();
        let mut w = CarState {
            // (the nose half way into the wall)
            pos: vec3(-20.15 + hz, 0.0, -8.0),
            yaw: std::f32::consts::FRAC_PI_2,
            hit: 1.0,
            ..Default::default()
        };
        assert!(
            rest_at(&world, CarKind::Jeep, &w, w.pos).is_none(),
            "not wedged"
        );
        let start = w.pos;
        for _ in 0..(2.0 / dt) as usize {
            car_step(&world, CarKind::Jeep, &mut w, back, dt);
        }
        assert!(
            w.pos.distance(start) > 2.0,
            "a wedged jeep stays put: {:?}",
            w.pos
        );
        assert!(
            rest_at(&world, CarKind::Jeep, &w, w.pos).is_some(),
            "still in the wall"
        );
    }

    /// Along a wall at a slant, at full speed, a jeep slides by it with no blow worth
    /// the name; driven into it head on, the blow is its whole speed.
    #[test]
    fn a_glancing_touch_slides_a_head_on_one_crashes() {
        // an open yard and one long wall along z, its face at x = 20
        let mut map = crate::maps::test_yard();
        let mut b = crate::map::MapBuilder::new();
        let (min, max) = (vec2(-100.0, -100.0), vec2(100.0, 100.0));
        b.ground_and_bounds(min, max, [90, 140, 70], [120, 120, 120], 4.0);
        b.block(20.0, 0.0, -80.0, 21.0, 3.0, 80.0, [120, 120, 120]);
        map.boxes = b.boxes;
        map.ladders = b.ladders;
        map.min = min;
        map.max = max;
        let world = World::from_map(&map);
        let dt = 1.0 / 30.0;
        let go = CarInput {
            throttle: 1.0,
            ..Default::default()
        };
        let wall = 20.0;
        for deg in [10.0f32, 12.0, 15.0] {
            // up to speed going south (yaw 0 is towards -z), well clear of the wall
            let mut s = CarState {
                pos: vec3(wall - 6.0, 0.0, 60.0),
                yaw: 0.0,
                speed: CarKind::Jeep.max_speed(),
                ..Default::default()
            };
            // then a slant towards it (+x)
            s.yaw = -deg.to_radians();
            let mut worst: f32 = 0.0;
            let mut touched = false;
            let start = s.pos;
            for _ in 0..(3.0 / dt) as usize {
                let c = car_step(&world, CarKind::Jeep, &mut s, go, dt);
                touched |= c > 0.0;
                worst = worst.max(c);
                if s.pos.z < -60.0 {
                    break;
                }
            }
            assert!(touched, "{deg}°: never reached the wall {:?}", s.pos);
            assert!(
                worst <= 9.0,
                "{deg}°: a blow of {worst} m/s grazing the wall"
            );
            assert!(start.z - s.pos.z > 40.0, "{deg}°: stuck at {:?}", s.pos);
            assert!(s.pos.x < wall, "{deg}°: through the wall {:?}", s.pos);
        }
        // head on, at full speed: the blow is the speed
        let mut s = CarState {
            pos: vec3(wall - 8.0, 0.0, 10.0),
            yaw: -std::f32::consts::FRAC_PI_2,
            speed: CarKind::Jeep.max_speed(),
            ..Default::default()
        };
        let mut blow = 0.0;
        for _ in 0..(2.0 / dt) as usize {
            let c = car_step(&world, CarKind::Jeep, &mut s, go, dt);
            if c > 0.0 {
                blow = c;
                break;
            }
        }
        assert!(blow > CarKind::Jeep.max_speed() * 0.9, "head on: {blow}");
    }

    #[test]
    fn a_jeep_drives_and_stops_at_walls_a_boat_stays_afloat() {
        let map = crate::maps::build(MapId::Island);
        let world = World::from_map(&map);
        let spot = map
            .car_spots
            .iter()
            .find(|c| c.kind == CarKind::Jeep)
            .unwrap();
        let mut s = CarState {
            pos: spot.pos,
            yaw: spot.yaw,
            ..Default::default()
        };
        let start = s.pos;
        let go = CarInput {
            throttle: 1.0,
            ..Default::default()
        };
        for _ in 0..60 {
            car_step(&world, CarKind::Jeep, &mut s, go, 1.0 / 30.0);
        }
        assert!(s.speed > 10.0, "speed {}", s.speed);
        assert!(s.pos.distance(start) > 10.0);
        // the wheels stay on the ground
        let g = world.floor_below(s.pos + Vec3::Y, 3.0).unwrap();
        assert!((s.pos.y - g).abs() < 0.5, "{} vs ground {g}", s.pos.y);

        // a boat on the lake floats at the surface and never climbs the shore
        let spot = map
            .car_spots
            .iter()
            .find(|c| c.kind == CarKind::Boat)
            .unwrap();
        let mut b = CarState {
            pos: spot.pos,
            yaw: spot.yaw,
            ..Default::default()
        };
        let w = world.terrain.as_ref().unwrap().water;
        for _ in 0..30 * 40 {
            car_step(&world, CarKind::Boat, &mut b, go, 1.0 / 30.0);
            assert!(
                world.ground(b.pos.x, b.pos.z).unwrap() < w,
                "the boat ran ashore at {}",
                b.pos
            );
        }
        assert!((b.pos.y - (w - 0.15)).abs() < 0.01);
    }

    /// Bare ground rising to the east (x 0..30) at 0.3 (about 17°), level elsewhere.
    fn hill() -> World {
        use crate::map::Map;
        let (lo, hi) = (vec2(-40.0, -40.0), vec2(60.0, 40.0));
        let mut hm = crate::terrain::Heightmap::flat(lo, hi, 1.0, 0.0);
        for j in 0..hm.h {
            for i in 0..hm.w {
                let x = hm.point(i, j).x;
                hm.set(i, j, x.clamp(0.0, 30.0) * 0.3);
            }
        }
        World::from_map(&Map {
            id: MapId::Depot,
            name: "hill",
            min: lo,
            max: hi,
            boxes: Vec::new(),
            ladders: Vec::new(),
            spawns: [Vec::new(), Vec::new()],
            bomb: Vec3::ZERO,
            sites: [Vec3::ZERO; 2],
            sky: [0; 3],
            fog: [0; 3],
            tint: [1.0; 3],
            terrain: Some(std::sync::Arc::new(hm)),
            loot: Vec::new(),
            nav_detail: Vec::new(),
            car_spots: Vec::new(),
            doors: Vec::new(),
            places: Vec::new(),
        })
    }

    /// Up a slope the jeep's nose rises, across it its uphill side does, on the level it
    /// sits level; the lean comes on smoothly, the seats lean with it, and it survives the
    /// trip over the network.
    #[test]
    fn a_jeep_leans_with_the_ground_under_its_wheels() {
        let world = hill();
        let slope = 0.3f32.atan();
        let dt = 1.0 / 60.0;
        let east = -PI / 2.0;
        let go = CarInput {
            throttle: 0.5,
            steer: 0.0,
            brake: false,
        };
        // from the level up the slope, eastwards
        let mut s = CarState {
            pos: vec3(-15.0, 0.0, 0.0),
            yaw: east,
            ..Default::default()
        };
        let (mut climbed, mut last) = (false, (0.0f32, 0.0f32));
        for _ in 0..(6.0 / dt) as usize {
            car_step(&world, CarKind::Jeep, &mut s, go, dt);
            // never snaps from one lean to another
            assert!(
                (s.pitch - last.0).abs() < 0.06 && (s.roll - last.1).abs() < 0.06,
                "jumped from {last:?} to {:?}",
                (s.pitch, s.roll)
            );
            last = (s.pitch, s.roll);
            if s.pos.x < -4.0 {
                assert!(s.pitch.abs() < 0.01, "level ground: {}", s.pitch);
            }
            if (8.0..25.0).contains(&s.pos.x) {
                climbed = true;
                assert!(
                    (s.pitch - slope).abs() < 0.03,
                    "uphill: {} at {}",
                    s.pitch,
                    s.pos
                );
                assert!(s.roll.abs() < 0.01, "uphill roll: {}", s.roll);
                // the front seats sit higher than the back ones
                let (f, b) = (
                    s.to_body(CarKind::Jeep.seat(0)),
                    s.to_body(CarKind::Jeep.seat(2)),
                );
                assert!(f.y > b.y + 0.25, "seats {f} {b}");
            }
        }
        assert!(climbed, "never got up the slope: {}", s.pos);
        // halfway up, heading north: the right (east) side is the uphill one
        let mut s = CarState {
            pos: vec3(15.0, 4.5, 20.0),
            yaw: 0.0,
            ..Default::default()
        };
        for _ in 0..(1.5 / dt) as usize {
            car_step(&world, CarKind::Jeep, &mut s, go, dt);
        }
        assert!((s.roll - slope).abs() < 0.03, "across: {}", s.roll);
        assert!(s.pitch.abs() < 0.02, "across pitch: {}", s.pitch);
        let (r, l) = (
            s.to_body(CarKind::Jeep.seat(1)),
            s.to_body(CarKind::Jeep.seat(0)),
        );
        assert!(r.y > l.y + 0.2, "right seat {r} left {l}");
        // over the network, to a hundredth of a radian
        let (p, r) = unpack_tilt(pack_tilt(&s));
        assert!((p - s.pitch).abs() <= 0.005 && (r - s.roll).abs() <= 0.005);
    }
}
