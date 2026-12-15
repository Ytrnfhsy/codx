//! «Каньйон» — the battle royale's second map, a 2 × 2 km desert (docs/maps/canyon.md):
//! mesas in the north and the north-east, the Red Canyon from the west to the reservoir in
//! the south-east with three narrow slots off it, dry washes, dunes in the south-west, a
//! quarry, the highway north to south over a bridge, the railway east to west.
//!
//! The ground is a height map like the island's: walls steeper than one can walk up
//! (`MAX_WALK_SLOPE`) stop players and bullets as they are. Places are greybox for now:
//! levelled pads with grey blocks the size of the buildings to come.
//!
//! Everything comes from fixed seeds: the client and the server build the same desert.

use crate::map::{pal, Map, MapBuilder, MapId, NamedPlace, Spawn};
use crate::rng::Rng;
use crate::terrain::{fbm, paint, Biome, Heightmap};
use glam::{vec2, vec3, Vec2, Vec3};
use std::f32::consts::PI;
use std::sync::Arc;

/// Half the playable size (m).
pub const HALF: f32 = 1000.0;
const SEED: u32 = 2207;
/// Height map spacing (m).
const CELL: f32 = 2.0;
/// The reservoir's surface: the one water level of the map.
pub const WATER: f32 = 8.0;

/// Mesas: centre, half sizes, height over the plain, how square (superellipse power).
const MESAS: [((f32, f32), (f32, f32), f32, f32); 9] = [
    // the great mesa: the observatory on top
    ((620.0, -620.0), (260.0, 190.0), 62.0, 4.0),
    // the northern wall behind the mining town, and its neighbour
    ((-260.0, -840.0), (330.0, 110.0), 52.0, 5.0),
    ((170.0, -800.0), (160.0, 110.0), 48.0, 4.0),
    // the western butte and the southern mesa
    ((-900.0, 60.0), (110.0, 150.0), 40.0, 4.0),
    ((-60.0, 640.0), (130.0, 85.0), 38.0, 4.0),
    // buttes in the open valleys: cover and high ground
    ((-170.0, -260.0), (34.0, 46.0), 26.0, 3.0),
    ((60.0, -330.0), (40.0, 30.0), 30.0, 3.0),
    ((420.0, -20.0), (50.0, 38.0), 32.0, 3.0),
    ((-520.0, -120.0), (36.0, 30.0), 24.0, 3.0),
];

/// The Red Canyon's line, west to east, into the reservoir's basin.
const CANYON: [(f32, f32); 10] = [
    (-1060.0, -60.0),
    (-760.0, -20.0),
    (-560.0, 60.0),
    (-400.0, 95.0),
    (-200.0, 150.0),
    (0.0, 190.0),
    (200.0, 230.0),
    (400.0, 300.0),
    (560.0, 390.0),
    (650.0, 480.0),
];
/// The slots: narrow side canyons from the main one up to the plain.
const SLOTS: [&[(f32, f32)]; 3] = [
    &[(-200.0, 150.0), (-170.0, -20.0), (-130.0, -230.0)],
    &[(400.0, 300.0), (360.0, 120.0), (320.0, -60.0)],
    &[(200.0, 230.0), (215.0, 400.0), (170.0, 520.0)],
];
/// Dry beds: shallow and wide.
const WASHES: [&[(f32, f32)]; 3] = [
    &[
        (-420.0, -700.0),
        (-380.0, -450.0),
        (-420.0, -200.0),
        (-400.0, 95.0),
    ],
    &[
        (560.0, -380.0),
        (470.0, -200.0),
        (400.0, 0.0),
        (400.0, 300.0),
    ],
    &[(-860.0, -420.0), (-700.0, -200.0), (-560.0, 60.0)],
];
/// The reservoir's basin: centre and radius.
const BASIN: (f32, f32, f32) = (700.0, 560.0, 250.0);
/// The dry spillway below the dam, down to the southern edge.
const OUTLET: [(f32, f32); 3] = [(760.0, 760.0), (800.0, 860.0), (840.0, 1060.0)];
/// The dam across the spillway (z of its wall).
const DAM_Z: f32 = 772.0;
/// The dunes: centre and half sizes.
const DUNES: (f32, f32, f32, f32) = (-600.0, 700.0, 480.0, 300.0);
/// The quarry: centre and radius.
const QUARRY: (f32, f32, f32) = (-660.0, 330.0, 120.0);

/// The highway, north to south (paved, its own grade: cuttings and embankments).
const HIGHWAY: [(f32, f32); 6] = [
    (-30.0, -1060.0),
    (-60.0, -620.0),
    (-20.0, -200.0),
    (0.0, 190.0),
    (40.0, 430.0),
    (20.0, 1060.0),
];
/// The railway, west to east.
const RAIL: [(f32, f32); 6] = [
    (-1060.0, -200.0),
    (-500.0, -210.0),
    (0.0, -200.0),
    (260.0, -197.0),
    (700.0, -190.0),
    (1060.0, -180.0),
];
/// Dirt roads (painted, on the ground as it is).
const ROADS: [&[(f32, f32)]; 6] = [
    &[
        (-60.0, -620.0),
        (-300.0, -560.0),
        (-560.0, -470.0),
        (-660.0, -440.0),
    ],
    &[(-20.0, -200.0), (260.0, -200.0), (380.0, -330.0)],
    &[
        (40.0, 430.0),
        (300.0, 560.0),
        (470.0, 600.0),
        (700.0, 740.0),
        (770.0, 760.0),
    ],
    &[
        (-20.0, -200.0),
        (-300.0, -120.0),
        (-520.0, 60.0),
        (-640.0, 210.0),
    ],
    &[(40.0, 430.0), (-200.0, 560.0), (-400.0, 720.0)],
    // (round the eastern slot's head: it ends at (320, -60))
    &[
        (260.0, -200.0),
        (300.0, -95.0),
        (520.0, 40.0),
        (660.0, 110.0),
    ],
];

/// How much loot a place holds (its rank on the map).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Tier {
    High,
    Mid,
    Low,
}

/// What a place is, for its greybox.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Kind {
    MiningTown,
    Airfield,
    Observatory,
    Dam,
    Station,
    Quarry,
    Motel,
    Dwellings,
    Fort,
    Oasis,
    Camp,
    Wreck,
    Solar,
    Hamlet,
}

/// A place: its names, centre, pad size, loot and what stands there.
#[derive(Clone, Copy)]
pub struct Place {
    pub uk: &'static str,
    pub en: &'static str,
    pub x: f32,
    pub z: f32,
    pub w: f32,
    pub d: f32,
    pub tier: Tier,
    kind: Kind,
}

impl Place {
    fn min(&self) -> Vec2 {
        vec2(self.x - self.w / 2.0, self.z - self.d / 2.0)
    }
    fn max(&self) -> Vec2 {
        vec2(self.x + self.w / 2.0, self.z + self.d / 2.0)
    }
}

const fn pl(
    uk: &'static str,
    en: &'static str,
    (x, z): (f32, f32),
    (w, d): (f32, f32),
    tier: Tier,
    kind: Kind,
) -> Place {
    Place {
        uk,
        en,
        x,
        z,
        w,
        d,
        tier,
        kind,
    }
}

/// The places (docs/maps/canyon.md §3), the hamlets last.
pub const PLACES: [Place; 18] = [
    pl(
        "Мідний Яр",
        "Copper Gulch",
        (-120.0, -640.0),
        (170.0, 110.0),
        Tier::High,
        Kind::MiningTown,
    ),
    pl(
        "Аеродром",
        "Airfield",
        (-660.0, -430.0),
        (520.0, 90.0),
        Tier::High,
        Kind::Airfield,
    ),
    pl(
        "Обсерваторія",
        "Observatory",
        (640.0, -640.0),
        (150.0, 110.0),
        Tier::High,
        Kind::Observatory,
    ),
    pl(
        "Дамба",
        "Dam",
        (720.0, 735.0),
        (60.0, 30.0),
        Tier::High,
        Kind::Dam,
    ),
    pl(
        "Станція «Сухий Ключ»",
        "Dry Spring Station",
        (270.0, -200.0),
        (200.0, 70.0),
        Tier::High,
        Kind::Station,
    ),
    pl(
        "Кар'єр",
        "Quarry",
        (-660.0, 185.0),
        (90.0, 40.0),
        Tier::Mid,
        Kind::Quarry,
    ),
    pl(
        "Мотель «Сім кактусів»",
        "Seven Cacti Motel",
        (85.0, 430.0),
        (90.0, 70.0),
        Tier::Mid,
        Kind::Motel,
    ),
    pl(
        "Скельні житла",
        "Cliff Dwellings",
        (-380.0, 62.0),
        (70.0, 22.0),
        Tier::Mid,
        Kind::Dwellings,
    ),
    pl(
        "Старий форт",
        "Old Fort",
        (-400.0, 720.0),
        (80.0, 80.0),
        Tier::Mid,
        Kind::Fort,
    ),
    pl(
        "Уламки літака",
        "Plane Wreck",
        (130.0, 20.0),
        (90.0, 50.0),
        Tier::Mid,
        Kind::Wreck,
    ),
    pl(
        "Сонячна станція",
        "Solar Plant",
        (660.0, 110.0),
        (150.0, 90.0),
        Tier::Mid,
        Kind::Solar,
    ),
    pl(
        "Оазис",
        "Oasis",
        (440.0, 600.0),
        (60.0, 50.0),
        Tier::Low,
        Kind::Oasis,
    ),
    pl(
        "Табір археологів",
        "Dig Camp",
        (-360.0, -15.0),
        (50.0, 36.0),
        Tier::Low,
        Kind::Camp,
    ),
    pl(
        "Хутір",
        "Homestead",
        (-470.0, -130.0),
        (34.0, 30.0),
        Tier::Low,
        Kind::Hamlet,
    ),
    pl(
        "Хутір",
        "Homestead",
        (560.0, -110.0),
        (34.0, 30.0),
        Tier::Low,
        Kind::Hamlet,
    ),
    pl(
        "Хутір",
        "Homestead",
        (300.0, 760.0),
        (34.0, 30.0),
        Tier::Low,
        Kind::Hamlet,
    ),
    pl(
        "Хутір",
        "Homestead",
        (-860.0, 560.0),
        (34.0, 30.0),
        Tier::Low,
        Kind::Hamlet,
    ),
    pl(
        "Хутір",
        "Homestead",
        (840.0, 60.0),
        (34.0, 30.0),
        Tier::Low,
        Kind::Hamlet,
    ),
];

fn smoothstep(e0: f32, e1: f32, x: f32) -> f32 {
    let t = ((x - e0) / (e1 - e0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Distance from `p` to the segment a–b and how far along it (0..1) the closest point is.
fn seg_dist(p: Vec2, a: Vec2, b: Vec2) -> (f32, f32) {
    let ab = b - a;
    let t = ((p - a).dot(ab) / ab.length_squared().max(1e-6)).clamp(0.0, 1.0);
    ((a + ab * t - p).length(), t)
}

/// Distance to a polyline and how far along all of it (0..1) the closest point is.
fn line(p: Vec2, pts: &[(f32, f32)]) -> (f32, f32) {
    let lens: Vec<f32> = pts
        .windows(2)
        .map(|w| vec2(w[1].0 - w[0].0, w[1].1 - w[0].1).length())
        .collect();
    let total: f32 = lens.iter().sum();
    let (mut best, mut along, mut acc) = (f32::MAX, 0.0, 0.0);
    for (w, len) in pts.windows(2).zip(&lens) {
        let (d, t) = seg_dist(p, vec2(w[0].0, w[0].1), vec2(w[1].0, w[1].1));
        if d < best {
            best = d;
            along = (acc + t * len) / total;
        }
        acc += len;
    }
    (best, along)
}

/// The point `along` (0..1) a polyline, and the unit vector across it (to the right of
/// the way it runs: south of an eastward line).
fn on_line(pts: &[(f32, f32)], along: f32) -> (Vec2, Vec2) {
    let lens: Vec<f32> = pts
        .windows(2)
        .map(|w| vec2(w[1].0 - w[0].0, w[1].1 - w[0].1).length())
        .collect();
    let mut left = along.clamp(0.0, 1.0) * lens.iter().sum::<f32>();
    for (w, len) in pts.windows(2).zip(&lens) {
        let (a, b) = (vec2(w[0].0, w[0].1), vec2(w[1].0, w[1].1));
        if left <= *len {
            let dir = (b - a) / *len;
            return (a + dir * left, vec2(-dir.y, dir.x));
        }
        left -= len;
    }
    let w = &pts[pts.len() - 2..];
    let dir = vec2(w[1].0 - w[0].0, w[1].1 - w[0].1).normalize();
    (vec2(w[1].0, w[1].1), vec2(-dir.y, dir.x))
}

/// Where along the canyon (0..1) is closest to a point.
fn canyon_at(x: f32, z: f32) -> f32 {
    line(vec2(x, z), &CANYON).1
}

/// Half the canyon's floor width along it (m).
fn canyon_half(along: f32) -> f32 {
    34.0 + 18.0 * (along * 9.0).sin().powi(2)
}

/// The canyon's floor along it: from high in the west down to the reservoir, the last
/// stretch under water.
fn canyon_floor(along: f32) -> f32 {
    WATER + 2.0 + 16.0 * (1.0 - along) - 12.0 * smoothstep(0.88, 1.0, along)
}

/// The bare plain: low rolling ground, higher to the north-west.
fn base(x: f32, z: f32) -> f32 {
    34.0 + 10.0 * (fbm(SEED, x / 420.0, z / 420.0, 4) - 0.5) + 0.012 * (-x - z)
}

/// The plain with the mesas, dunes and quarry on it: everything but what water cut.
fn plain(x: f32, z: f32) -> f32 {
    let mut h = base(x, z);
    for &((cx, cz), (rx, rz), hh, p) in &MESAS {
        let e = (fbm(SEED + 1 + cx as u32 % 97, x / 60.0, z / 60.0, 3) - 0.5) * 0.16;
        let d =
            ((((x - cx) / rx).abs()).powf(p) + (((z - cz) / rz).abs()).powf(p)).powf(1.0 / p) + e;
        // a sheer edge, and a skirt of scree at the foot
        let top = smoothstep(1.04, 0.96, d);
        let talus = smoothstep(1.45, 1.0, d) * 0.22;
        // tops not quite flat: low knolls and ledges
        let roll = 1.0 + 0.06 * (fbm(SEED + 2, x / 80.0, z / 80.0, 2) - 0.5);
        h += hh * roll * top.max(talus * (1.0 - top));
    }
    // dunes: ridges across the south-western wind
    let (dx, dz, rx, rz) = DUNES;
    let fade = smoothstep(1.0, 0.6, ((x - dx) / rx).abs().max(((z - dz) / rz).abs()));
    if fade > 0.0 {
        let ridge = ((x * 0.8 + z * 0.6) / 28.0 + fbm(SEED + 5, x / 150.0, z / 150.0, 2) * 5.0)
            .sin()
            .abs();
        h += fade
            * (7.0 * (1.0 - ridge).powf(1.5) + 6.0 * (fbm(SEED + 6, x / 90.0, z / 90.0, 3) - 0.5));
    }
    // the quarry: terraces down into a pit
    let (qx, qz, qr) = QUARRY;
    let qd = vec2(x - qx, z - qz).length() / qr;
    if qd < 1.0 {
        h -= 28.0 * ((1.0 - qd) * 5.0).ceil() / 5.0;
    }
    h
}

/// The ground before any road: the plain, cut by the washes, the basin, the spillway, the
/// canyon and its slots.
fn natural(x: f32, z: f32, slot_ends: &[(f32, f32); 3]) -> f32 {
    let p = vec2(x, z);
    let mut h = plain(x, z);
    for w in WASHES {
        let (d, _) = line(p, w);
        h -= 2.5 * smoothstep(16.0, 6.0, d);
    }
    // the basin: down to the reservoir's floor
    let (bx, bz, br) = BASIN;
    let bd =
        vec2(x - bx, z - bz).length() + 25.0 * (fbm(SEED + 9, x / 120.0, z / 120.0, 3) - 0.5) * 2.0;
    let floor_basin = WATER - 9.0;
    h = h.min(floor_basin + (h - floor_basin) * smoothstep(br * 0.55, br * 1.05, bd));
    // the spillway below the dam: dry, its floor just over the water
    let (d, _) = line(p, &OUTLET);
    if d < 60.0 {
        h = h.min(WATER + 1.2 + 18.0 * smoothstep(14.0, 40.0, d));
    }
    // the canyon: a flat floor between sheer walls
    let (d, a) = line(p, &CANYON);
    let d = d + 8.0 * (fbm(SEED + 11, x / 50.0, z / 50.0, 3) - 0.5) * 2.0;
    let half = canyon_half(a);
    let floor = canyon_floor(a);
    h = h.min(floor + (h - floor) * smoothstep(half, half + 14.0, d));
    // the slots: from the canyon floor up to the plain at their far end
    for (pts, &(y0, y1)) in SLOTS.iter().zip(slot_ends) {
        let (d, a2) = line(p, pts);
        let d = d + 2.5 * (fbm(SEED + 13, x / 30.0, z / 30.0, 2) - 0.5) * 2.0;
        let fl = y0 + (y1 - y0) * a2;
        h = h.min(fl + (h - fl) * smoothstep(5.0, 10.0, d));
    }
    h
}

/// A way cut into (or built up on) the ground: points with heights, half width, and how
/// far its sides blend into the ground around.
struct Way {
    pts: Vec<(Vec2, f32)>,
    half: f32,
    blend: f32,
}

impl Way {
    /// Its height and distance at a point (the nearest stretch).
    fn at(&self, p: Vec2) -> (f32, f32) {
        let (mut best, mut y) = (f32::MAX, 0.0);
        for w in self.pts.windows(2) {
            let (d, t) = seg_dist(p, w[0].0, w[1].0);
            if d < best {
                best = d;
                y = w[0].1 + (w[1].1 - w[0].1) * t;
            }
        }
        (best, y)
    }

    fn carve(&self, m: &mut Heightmap, skip: impl Fn(Vec2) -> bool) {
        let reach = self.half + self.blend;
        let (mut lo, mut hi) = (Vec2::splat(f32::MAX), Vec2::splat(f32::MIN));
        for (p, _) in &self.pts {
            lo = lo.min(*p);
            hi = hi.max(*p);
        }
        let (lo, hi) = (lo - reach, hi + reach);
        let i0 = (((lo.x - m.origin.x) / m.cell).floor().max(0.0)) as usize;
        let j0 = (((lo.y - m.origin.y) / m.cell).floor().max(0.0)) as usize;
        let i1 = (((hi.x - m.origin.x) / m.cell).ceil() as usize).min(m.w - 1);
        let j1 = (((hi.y - m.origin.y) / m.cell).ceil() as usize).min(m.h - 1);
        for j in j0..=j1 {
            for i in i0..=i1 {
                let p = m.point(i, j);
                let q = vec2(p.x, p.z);
                if skip(q) {
                    continue;
                }
                let (d, y) = self.at(q);
                if d < reach {
                    let k = smoothstep(reach, self.half, d);
                    m.heights[j * m.w + i] = p.y + (y - p.y) * k;
                }
            }
        }
    }
}

/// A way along a polyline every `step` m, its heights the bare plain's under it smoothed
/// over `smooth` m: a grade with cuttings and embankments, through the mesas in a pass.
fn graded(pts: &[(f32, f32)], step: f32, smooth: f32, lift: f32) -> Vec<(Vec2, f32)> {
    let mut out: Vec<Vec2> = Vec::new();
    for w in pts.windows(2) {
        let (a, b) = (vec2(w[0].0, w[0].1), vec2(w[1].0, w[1].1));
        let n = ((b - a).length() / step).ceil().max(1.0) as usize;
        for k in 0..n {
            out.push(a + (b - a) * (k as f32 / n as f32));
        }
    }
    let last = pts[pts.len() - 1];
    out.push(vec2(last.0, last.1));
    let raw: Vec<f32> = out.iter().map(|p| base(p.x, p.y)).collect();
    let r = (smooth / step / 2.0).round() as isize;
    (0..out.len())
        .map(|k| {
            let (a, b) = (
                (k as isize - r).max(0) as usize,
                ((k as isize + r) as usize).min(out.len() - 1),
            );
            let y = raw[a..=b].iter().sum::<f32>() / (b - a + 1) as f32;
            (out[k], y + lift)
        })
        .collect()
}

/// A shelf down the canyon's wall, from the rim at `from` (along, how far across) to the
/// floor at `to`: heights from the ground there, straight between.
fn shelf(m: &Heightmap, from: (f32, f32), to: (f32, f32)) -> Vec<(Vec2, f32)> {
    let (a, na) = on_line(&CANYON, from.0);
    let (b, nb) = on_line(&CANYON, to.0);
    let (pa, pb) = (a + na * from.1, b + nb * to.1);
    let (ya, yb) = (m.height(pa.x, pa.y), canyon_floor(to.0) + 0.2);
    let n = 12;
    (0..=n)
        .map(|k| {
            let t = k as f32 / n as f32;
            (pa + (pb - pa) * t, ya + (yb - ya) * t)
        })
        .collect()
}

/// A footpath straight up a slope from one point to another (heights from the ground at
/// either end): steep, but walkable.
fn path(m: &Heightmap, a: Vec2, b: Vec2) -> Vec<(Vec2, f32)> {
    let (ya, yb) = (m.height(a.x, a.y), m.height(b.x, b.y));
    (0..=10)
        .map(|k| {
            let t = k as f32 / 10.0;
            (a + (b - a) * t, ya + (yb - ya) * t)
        })
        .collect()
}

/// Crossings of the canyon besides the highway's bridge (docs §4): along it, and which
/// wall the way down starts from (-1 north, 1 south).
const FORDS: [f32; 2] = [0.36, 0.78];
/// The footbridge (x).
const FOOTBRIDGE_X: f32 = 232.0;

/// The fords' ends: for each, where its way down starts on the northern rim and where it
/// comes up on the southern, and the middle of its crossing on the canyon's floor.
pub fn fords() -> Vec<[Vec2; 3]> {
    FORDS
        .iter()
        .map(|&a| {
            let half = canyon_half(a);
            let (n, nn) = on_line(&CANYON, a - 0.055);
            let (s, ns) = on_line(&CANYON, a + 0.055);
            let (mid, _) = on_line(&CANYON, a);
            [n - nn * (half + 30.0), s + ns * (half + 30.0), mid]
        })
        .collect()
}

/// The ways cut into the ground: the highway and railway grades, the fords' shelves, the
/// shelf road up the great mesa and the footpaths up its other faces.
fn ways(m: &Heightmap) -> Vec<Way> {
    let mut v = Vec::new();
    v.push(Way {
        pts: graded(&HIGHWAY, 6.0, 140.0, 0.2),
        half: 5.0,
        blend: 10.0,
    });
    v.push(Way {
        pts: graded(&RAIL, 6.0, 260.0, 1.0),
        half: 3.5,
        blend: 7.0,
    });
    for a in FORDS {
        let half = canyon_half(a);
        // down the north wall to the floor, across, up the south wall (a shelf each)
        let mut pts = shelf(m, (a - 0.055, -(half + 30.0)), (a - 0.01, -(half - 7.0)));
        pts.extend(
            shelf(m, (a + 0.055, half + 30.0), (a + 0.01, half - 7.0))
                .into_iter()
                .rev(),
        );
        v.push(Way {
            pts,
            half: 3.5,
            blend: 4.0,
        });
    }
    // the great mesa: a shelf road up its western face (jeeps)...
    let top = m.height(560.0, -560.0);
    let foot = vec2(372.0, -420.0);
    let mut pts = vec![(foot, m.height(foot.x, foot.y))];
    pts.push((vec2(372.0, -500.0), m.height(foot.x, foot.y) + 12.0));
    pts.push((vec2(382.0, -640.0), top - 12.0));
    pts.push((vec2(420.0, -700.0), top));
    v.push(Way {
        pts,
        half: 3.5,
        blend: 5.0,
    });
    // ...and footpaths up its southern face (where the freight lift will be) and its
    // eastern (the ladders)
    for (a, b) in [
        (vec2(640.0, -392.0), vec2(700.0, -452.0)),
        (vec2(904.0, -540.0), vec2(860.0, -600.0)),
    ] {
        v.push(Way {
            pts: path(m, a, b),
            half: 1.6,
            blend: 2.5,
        });
    }
    v
}

fn heightmap() -> Heightmap {
    let ext = HALF + 40.0;
    let mut m = Heightmap::flat(vec2(-ext, -ext), vec2(ext, ext), CELL, 0.0);
    m.water = WATER;
    m.biome = Biome::Desert;
    m.short_split = true;
    // where each slot meets the canyon floor and where it comes out on the plain
    let slot_ends: [(f32, f32); 3] = std::array::from_fn(|k| {
        let s = SLOTS[k];
        let (x0, z0) = s[0];
        let (x1, z1) = s[s.len() - 1];
        (canyon_floor(canyon_at(x0, z0)), plain(x1, z1) - 1.0)
    });
    for j in 0..m.h {
        for i in 0..m.w {
            let p = m.point(i, j);
            m.set(i, j, natural(p.x, p.z, &slot_ends));
        }
    }
    // the highway and the railway on their grades (not in the canyon: the bridge spans it),
    // the fords' shelves, the ways up the great mesa
    let in_canyon = |q: Vec2| {
        let (d, a) = line(q, &CANYON);
        d < canyon_half(a) + 16.0
    };
    for (k, w) in ways(&m).iter().enumerate() {
        if k == 0 {
            w.carve(&mut m, in_canyon);
        } else {
            w.carve(&mut m, |_| false);
        }
    }
    // level the places (the dwellings stand on the canyon floor: no pad)
    for pl in PLACES.iter().filter(|p| p.kind != Kind::Dwellings) {
        let (a, b) = (pl.min(), pl.max());
        let (mut sum, mut n) = (0.0, 0.0);
        let mut x = a.x;
        while x <= b.x {
            let mut z = a.y;
            while z <= b.y {
                sum += m.height(x, z);
                n += 1.0;
                z += 4.0;
            }
            x += 4.0;
        }
        let y = (sum / n).max(WATER + 1.5);
        m.flatten(a, b, y, 24.0);
    }
    // ground cover
    let ways = ways(&m);
    for j in 0..m.h {
        for i in 0..m.w {
            let p = m.point(i, j);
            let q = vec2(p.x, p.z);
            let mut c = paint::AUTO;
            let (dx, dz, rx, rz) = DUNES;
            if ((p.x - dx) / rx).abs().max(((p.z - dz) / rz).abs()) < 0.8 {
                c = paint::SAND;
            }
            for w in WASHES {
                if line(q, w).0 < 9.0 {
                    c = paint::SAND;
                }
            }
            if p.y < WATER + 1.0 {
                c = paint::SAND;
            }
            for pl in PLACES {
                let (a, b) = (pl.min(), pl.max());
                if p.x >= a.x && p.x <= b.x && p.z >= a.y && p.z <= b.y {
                    c = match pl.kind {
                        Kind::Airfield | Kind::Station | Kind::Motel | Kind::Solar => paint::PAVED,
                        Kind::Dwellings => c,
                        _ => paint::DIRT,
                    };
                }
            }
            if ROADS.iter().any(|r| line(q, r).0 < 3.2) && !in_canyon(q) {
                c = paint::ROAD;
            }
            if ways[2..4].iter().any(|w| w.at(q).0 < 3.0) || ways[4].at(q).0 < 3.0 {
                c = paint::ROAD;
            }
            if ways[1].at(q).0 < 2.6 {
                c = paint::DIRT;
            }
            if ways[0].at(q).0 < 4.2 && !in_canyon(q) {
                c = paint::PAVED;
            }
            m.paint[j * m.w + i] = c;
        }
    }
    m
}

/// The greybox's grey.
const GREY: [u8; 3] = [168, 166, 160];
const GREY_DARK: [u8; 3] = [126, 124, 120];

/// A grey block on the ground at (x, z): w × d, h tall (its foot at the lowest ground
/// under it, so it never floats).
fn block(b: &mut MapBuilder, m: &Heightmap, x: f32, z: f32, w: f32, d: f32, h: f32, c: [u8; 3]) {
    let y = [
        (-0.5, -0.5),
        (0.5, -0.5),
        (-0.5, 0.5),
        (0.5, 0.5),
        (0.0, 0.0),
    ]
    .iter()
    .map(|(u, v)| m.height(x + u * w, z + v * d))
    .fold(f32::MAX, f32::min);
    b.cbox(x, z, w, d, y - 0.3, h + 0.3, c);
}

/// A place in grey: blocks the size of what will stand there.
fn greybox(b: &mut MapBuilder, m: &Heightmap, p: &Place, rng: &mut Rng) {
    let (x, z) = (p.x, p.z);
    let mut bl =
        |dx: f32, dz: f32, w: f32, d: f32, h: f32| block(b, m, x + dx, z + dz, w, d, h, GREY);
    match p.kind {
        Kind::MiningTown => {
            // the main street east to west, houses either side, the headframe behind
            for k in 0..6 {
                let ox = -66.0 + k as f32 * 26.0;
                bl(ox, -20.0, 16.0, 12.0, 6.0 + (k % 3) as f32 * 2.0);
                bl(ox + 6.0, 20.0, 14.0, 12.0, 6.0 + (k % 2) as f32 * 3.0);
            }
            bl(-30.0, -46.0, 8.0, 8.0, 24.0);
            bl(10.0, -46.0, 20.0, 10.0, 8.0);
        }
        Kind::Airfield => {
            bl(-90.0, 30.0, 40.0, 30.0, 12.0);
            bl(-30.0, 30.0, 40.0, 30.0, 12.0);
            bl(20.0, 34.0, 8.0, 8.0, 16.0);
            bl(60.0, 34.0, 8.0, 8.0, 6.0);
            bl(74.0, 34.0, 8.0, 8.0, 6.0);
            bl(-200.0, 30.0, 12.0, 10.0, 5.0);
        }
        Kind::Observatory => {
            for k in 0..3 {
                bl(-50.0 + k as f32 * 36.0, -30.0, 14.0, 14.0, 16.0);
            }
            bl(20.0, 20.0, 30.0, 16.0, 6.0);
            bl(-30.0, 26.0, 20.0, 12.0, 6.0);
            bl(56.0, -36.0, 3.0, 3.0, 14.0);
        }
        Kind::Dam => {
            bl(0.0, 0.0, 22.0, 12.0, 7.0);
            bl(22.0, -6.0, 8.0, 6.0, 4.0);
        }
        Kind::Station => {
            bl(-20.0, -20.0, 40.0, 14.0, 8.0);
            bl(-20.0, -9.0, 120.0, 6.0, 1.0);
            bl(60.0, 24.0, 60.0, 24.0, 10.0);
            bl(-70.0, 22.0, 6.0, 6.0, 14.0);
            for k in 0..3 {
                bl(-50.0 + k as f32 * 18.0, 12.0, 14.0, 3.0, 4.0);
            }
        }
        Kind::Quarry => {
            bl(-20.0, 0.0, 16.0, 10.0, 5.0);
            bl(10.0, 4.0, 10.0, 10.0, 12.0);
            bl(30.0, -6.0, 8.0, 4.0, 4.0);
        }
        Kind::Motel => {
            bl(0.0, -24.0, 60.0, 10.0, 5.0);
            bl(-26.0, 4.0, 10.0, 40.0, 5.0);
            bl(26.0, 4.0, 10.0, 40.0, 5.0);
            bl(-30.0, 30.0, 12.0, 10.0, 5.0);
        }
        Kind::Dwellings => {
            // rooms along the north wall on the floor, and on a stone shelf above them
            let fl = canyon_floor(canyon_at(x, z));
            for k in 0..5 {
                let ox = -28.0 + k as f32 * 14.0;
                b.cbox(x + ox, z - 4.0, 8.0, 6.0, fl - 0.3, 5.3, GREY);
            }
            b.cbox(x, z - 14.0, 60.0, 8.0, fl - 0.3, 9.3, GREY_DARK);
            for k in 0..4 {
                let ox = -21.0 + k as f32 * 14.0;
                b.cbox(x + ox, z - 15.0, 8.0, 5.0, fl + 9.0, 4.0, GREY);
            }
        }
        Kind::Fort => {
            let (s, t) = (30.0, 1.5);
            bl(0.0, -s, 2.0 * s, t, 6.0);
            bl(-s, 0.0, t, 2.0 * s, 6.0);
            bl(s, 0.0, t, 2.0 * s, 6.0);
            // the gate in the south wall
            bl(-17.0, s, s - 6.0, t, 6.0);
            bl(17.0, s, s - 6.0, t, 6.0);
            for (cx, cz) in [(-s, -s), (s, -s), (-s, s), (s, s)] {
                bl(cx, cz, 6.0, 6.0, 10.0);
            }
            bl(0.0, 0.0, 3.0, 3.0, 1.0);
        }
        Kind::Oasis => {
            bl(-10.0, -8.0, 8.0, 6.0, 4.0);
            bl(12.0, 6.0, 5.0, 4.0, 3.0);
            bl(-14.0, 12.0, 5.0, 4.0, 3.0);
        }
        Kind::Camp => {
            for k in 0..4 {
                bl(-15.0 + k as f32 * 10.0, -8.0, 5.0, 4.0, 3.0);
            }
            bl(6.0, 10.0, 8.0, 3.0, 3.5);
        }
        Kind::Wreck => {
            bl(0.0, 0.0, 40.0, 6.0, 6.0);
            bl(6.0, 12.0, 10.0, 30.0, 1.2);
            bl(-22.0, 0.0, 6.0, 3.0, 8.0);
            for _ in 0..4 {
                let (ox, oz) = (rng.range(-36.0, 36.0), rng.range(-20.0, -8.0));
                bl(ox, oz, 2.0, 2.0, 1.5);
            }
        }
        Kind::Solar => {
            for k in 0..8 {
                bl(-20.0, -36.0 + k as f32 * 9.0, 70.0, 3.0, 1.6);
            }
            bl(46.0, -20.0, 14.0, 10.0, 6.0);
            bl(46.0, 20.0, 16.0, 10.0, 6.0);
        }
        Kind::Hamlet => {
            bl(-6.0, -4.0, 10.0, 8.0, 5.0);
            bl(8.0, 6.0, 12.0, 10.0, 7.0);
        }
    }
}

/// A bridge deck from `a` to `b` (along z), `half` wide each side, its ends at the
/// heights given: segments 10 m long, piers down to the ground; railings either side
/// when `rails` (the footbridge), none on the highway's (cars graze nothing there).
/// The highway bridge's stone.
const STONE: [u8; 3] = [184, 150, 112];

fn deck(
    b: &mut MapBuilder,
    m: &Heightmap,
    x: f32,
    (za, ya): (f32, f32),
    (zb, yb): (f32, f32),
    half: f32,
    rails: bool,
) {
    let n = ((zb - za).abs() / 10.0).ceil() as usize;
    for k in 0..n {
        let (z0, z1) = (
            za + (zb - za) * k as f32 / n as f32,
            za + (zb - za) * (k + 1) as f32 / n as f32,
        );
        let y = ya + (yb - ya) * (k as f32 + 0.5) / n as f32;
        let (lo, hi) = (z0.min(z1), z0.max(z1));
        // sandstone blocks, like the canyon's own rock
        b.block(x - half, y - 0.6, lo, x + half, y, hi, STONE);
        if rails {
            for side in [x - half, x + half - 0.3] {
                b.block(side, y, lo, side + 0.3, y + 1.1, hi, pal::CONCRETE_DARK);
            }
        }
        if k % 3 == 1 {
            let g = m.height(x, (lo + hi) / 2.0);
            if g < y - 3.0 {
                b.cbox(
                    x,
                    (lo + hi) / 2.0,
                    1.6,
                    1.6,
                    g - 0.5,
                    y - 0.6 - g + 0.5,
                    pal::CONCRETE_DARK,
                );
            }
        }
    }
}

/// The ends of a crossing of the canyon along x = `x`: just outside its rims, and the
/// ground there.
fn rims(m: &Heightmap, x: f32) -> ((f32, f32), (f32, f32)) {
    // where the canyon's line crosses x
    let mut z = 0.0;
    for w in CANYON.windows(2) {
        if (w[0].0 - x) * (w[1].0 - x) <= 0.0 {
            let t = (x - w[0].0) / (w[1].0 - w[0].0);
            z = w[0].1 + (w[1].1 - w[0].1) * t;
        }
    }
    let half = canyon_half(canyon_at(x, z)) + 24.0;
    let (za, zb) = (z - half, z + half);
    ((za, m.height(x, za)), (zb, m.height(x, zb)))
}

fn spawn_at(m: &Heightmap, x: f32, z: f32, yaw: f32) -> Spawn {
    Spawn {
        pos: vec3(x, m.height(x, z) + 0.05, z),
        yaw,
    }
}

/// Places for loot round a place's blocks: on the ground beside them, clear of every box.
fn loot_round(b: &MapBuilder, m: &Heightmap, p: &Place, rng: &mut Rng, n: usize) -> Vec<Vec3> {
    let mut out = Vec::new();
    let (a, c) = (p.min(), p.max());
    let mut tries = 0;
    while out.len() < n && tries < n * 40 {
        tries += 1;
        let (x, z) = (rng.range(a.x, c.x), rng.range(a.y, c.y));
        let y = m.height(x, z);
        if y < WATER + 0.5 {
            continue;
        }
        let clear = b.boxes.iter().all(|bx| {
            !bx.solid
                || bx.max.x < x - 0.8
                || bx.min.x > x + 0.8
                || bx.max.z < z - 0.8
                || bx.min.z > z + 0.8
                || bx.max.y < y + 0.2
                || bx.min.y > y + 2.0
        });
        if clear {
            out.push(vec3(x, y + 0.05, z));
        }
    }
    out
}

pub fn canyon() -> Map {
    let m = heightmap();
    let mut b = MapBuilder::new();
    let mut rng = Rng::new(SEED as u64);
    for p in &PLACES {
        greybox(&mut b, &m, p, &mut rng);
    }
    // the highway's bridge and the footbridge
    let (n, s) = rims(&m, 0.0);
    deck(&mut b, &m, 0.0, n, s, 5.0, false);
    let (n, s) = rims(&m, FOOTBRIDGE_X);
    deck(&mut b, &m, FOOTBRIDGE_X, n, s, 1.2, true);
    // the dam across the spillway, from rim to rim
    let dam_top = m.height(700.0, DAM_Z) + 1.0;
    b.block(
        706.0,
        WATER - 10.0,
        DAM_Z - 7.0,
        860.0,
        dam_top,
        DAM_Z + 7.0,
        pal::CONCRETE,
    );

    // nobody leaves the desert
    let (lo, hi, t) = (-HALF, HALF, 1.0);
    b.clip(lo - t, -20.0, lo - t, hi + t, 300.0, lo);
    b.clip(lo - t, -20.0, hi, hi + t, 300.0, hi + t);
    b.clip(lo - t, -20.0, lo, lo, 300.0, hi);
    b.clip(hi, -20.0, lo, hi + t, 300.0, hi);

    // loot round the places, more where it is richer
    let mut loot = Vec::new();
    for p in &PLACES {
        let n = match p.tier {
            Tier::High => 40,
            Tier::Mid => 22,
            Tier::Low => 10,
        };
        loot.extend(loot_round(&b, &m, p, &mut rng, n));
    }

    // jeeps beside the places a road reaches
    let free = |b: &MapBuilder, x: f32, z: f32, y: f32| {
        b.boxes.iter().all(|bx| {
            !bx.solid
                || bx.max.x < x - 2.6
                || bx.min.x > x + 2.6
                || bx.max.z < z - 2.6
                || bx.min.z > z + 2.6
                || bx.max.y < y + 0.3
                || bx.min.y > y + 2.0
        })
    };
    let mut car_spots = Vec::new();
    for p in PLACES
        .iter()
        .filter(|p| !matches!(p.kind, Kind::Dwellings | Kind::Dam))
    {
        let (mut x, z) = (p.max().x + 7.0, p.z + 1.5);
        for _ in 0..6 {
            if free(&b, x, z, m.height(x, z)) && m.slope(x, z) < 0.3 {
                break;
            }
            x += 3.0;
        }
        if free(&b, x, z, m.height(x, z)) && m.height(x, z) > WATER + 0.5 && m.slope(x, z) < 0.3 {
            car_spots.push(crate::cars::CarSpot {
                pos: vec3(x, m.height(x, z), z),
                yaw: crate::yaw_of(vec3(1.0, 0.0, 0.0)),
                kind: crate::cars::CarKind::Jeep,
            });
        }
    }
    // and two on the canyon floor, by the fords
    for a in FORDS {
        let (q, _) = on_line(&CANYON, a);
        if m.height(q.x, q.y) > WATER + 0.5 {
            car_spots.push(crate::cars::CarSpot {
                pos: vec3(q.x, m.height(q.x, q.y), q.y),
                yaw: crate::yaw_of(vec3(1.0, 0.0, 0.0)),
                kind: crate::cars::CarKind::Jeep,
            });
        }
    }

    // (the team modes never come here; the spawns are only there to be had)
    let st = &PLACES[4];
    let mo = &PLACES[6];
    let spawns = |p: &Place, yaw: f32| -> Vec<Spawn> {
        (0..9)
            .map(|k| {
                spawn_at(
                    &m,
                    p.x + (k % 3) as f32 * 6.0 - 6.0,
                    p.max().y + 6.0 + (k / 3) as f32 * 6.0,
                    yaw,
                )
            })
            .collect()
    };
    let at = |x: f32, z: f32| vec3(x, m.height(x, z), z);
    let mut nav_detail: Vec<[f32; 4]> = PLACES
        .iter()
        .map(|p| {
            let (a, c) = (p.min(), p.max());
            [a.x - 4.0, a.y - 4.0, c.x + 4.0, c.y + 4.0]
        })
        .collect();
    // the dwellings' shelf against the wall, the bridges, the dam
    let dw = &PLACES[7];
    nav_detail.push([dw.x - 36.0, dw.z - 24.0, dw.x + 36.0, dw.z + 4.0]);
    for x in [0.0, FOOTBRIDGE_X] {
        let ((za, _), (zb, _)) = rims(&m, x);
        nav_detail.push([x - 8.0, za - 6.0, x + 8.0, zb + 6.0]);
    }
    Map {
        id: MapId::Canyon,
        name: "Каньйон",
        min: vec2(-HALF, -HALF),
        max: vec2(HALF, HALF),
        boxes: b.boxes,
        ladders: b.ladders,
        spawns: [spawns(st, PI), spawns(mo, 0.0)],
        bomb: at(st.x, st.max().y + 20.0),
        sites: [
            at(st.x - 60.0, st.max().y + 30.0),
            at(mo.x, mo.min().y - 30.0),
        ],
        sky: [196, 206, 214],
        fog: [222, 204, 172],
        tint: [1.04, 1.0, 0.94],
        terrain: Some(Arc::new(m)),
        loot,
        nav_detail,
        car_spots,
        doors: b.doors,
        places: PLACES
            .iter()
            .map(|p| NamedPlace {
                uk: p.uk,
                en: p.en,
                pos: vec2(p.x, p.z),
                tier: p.tier as u8,
                small: p.kind == Kind::Hamlet,
            })
            .collect(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::terrain::MAX_WALK_SLOPE;

    fn map() -> Map {
        crate::maps::build(MapId::Canyon)
    }

    /// A jeep drives over the highway's bridge, turns round in the middle of the deck (no
    /// railings now: it must not go over the edge) and drives back off it.
    #[test]
    fn a_jeep_crosses_and_turns_round_on_the_highway_bridge() {
        use crate::cars::{car_step, CarInput, CarKind, CarState};
        use crate::physics::World;
        let map = map();
        let world = World::from_map(&map);
        let m = map.terrain.as_ref().unwrap();
        let ((za, _), (zb, _)) = rims(m, 0.0);
        let (n, s0) = (za.min(zb), za.max(zb));
        let dt = 1.0 / 30.0;
        // north of it, heading south (+z: yaw pi)
        let start = n - 15.0;
        let mut s = CarState {
            pos: vec3(0.0, m.height(0.0, start), start),
            yaw: PI,
            ..Default::default()
        };
        let go = CarInput {
            throttle: 1.0,
            ..Default::default()
        };
        let deck_y = |z: f32| {
            m.height(0.0, n) + (m.height(0.0, s0) - m.height(0.0, n)) * ((z - n) / (s0 - n))
        };
        for _ in 0..(20.0 / dt) as usize {
            car_step(&world, CarKind::Jeep, &mut s, go, dt);
            if s.pos.z > n + 5.0 && s.pos.z < s0 - 5.0 {
                assert!(
                    s.pos.y > deck_y(s.pos.z) - 2.0,
                    "off the deck at {:?}",
                    s.pos
                );
            }
            if s.pos.z > s0 + 8.0 {
                break;
            }
        }
        assert!(s.pos.z > s0 + 8.0, "did not get over: {:?}", s.pos);
        // round in the middle
        let mid = (n + s0) / 2.0;
        let mut s = CarState {
            pos: vec3(0.0, deck_y(mid) + 1.0, mid),
            yaw: PI,
            ..Default::default()
        };
        // (the deck: the highest floor over the middle)
        let y0 = world.floor_below(vec3(0.0, 400.0, mid), 800.0).unwrap();
        s.pos.y = y0;
        let mut turned = 0.0f32;
        for _ in 0..(12.0 / dt) as usize {
            let yaw0 = s.yaw;
            let inp = CarInput {
                throttle: if s.speed < 3.5 { 0.6 } else { 0.0 },
                steer: 1.0,
                brake: false,
            };
            car_step(&world, CarKind::Jeep, &mut s, inp, dt);
            turned += crate::wrap_angle(s.yaw - yaw0).abs();
            assert!(s.pos.y > y0 - 1.5, "fell off turning at {:?}", s.pos);
            assert!(s.pos.x.abs() < 5.0, "over the edge {:?}", s.pos);
            if turned > PI {
                break;
            }
        }
        assert!(turned > PI, "could not turn round");
        for _ in 0..(20.0 / dt) as usize {
            car_step(&world, CarKind::Jeep, &mut s, go, dt);
            if s.pos.z < n - 8.0 {
                break;
            }
        }
        assert!(s.pos.z < n - 8.0, "did not get back off: {:?}", s.pos);
    }

    /// The steepest rise along a way, between points `step` m apart on the ground (over
    /// the canyon the bridge carries it: not there).
    fn steepest(m: &Heightmap, w: &Way, step: f32) -> f32 {
        let mut worst: f32 = 0.0;
        for seg in w.pts.windows(2) {
            let (a, b) = (seg[0].0, seg[1].0);
            let n = ((b - a).length() / step).ceil().max(1.0) as usize;
            for k in 0..n {
                let (p, q) = (
                    a + (b - a) * (k as f32 / n as f32),
                    a + (b - a) * ((k + 1) as f32 / n as f32),
                );
                let (d, a) = line(p, &CANYON);
                if w.half > 4.0 && d < canyon_half(a) + 20.0 {
                    continue;
                }
                let rise = (m.height(q.x, q.y) - m.height(p.x, p.y)).abs();
                let r = rise / (q - p).length().max(1e-3);
                worst = worst.max(r);
            }
        }
        worst
    }

    /// The desert's shape is as the concept has it: places dry and level, the canyon deep
    /// with walls nobody walks up, water in the basin, the mesas high.
    #[test]
    fn canyon_is_shaped_as_planned() {
        let map = map();
        let m = map.terrain.as_ref().unwrap();
        for p in PLACES.iter().filter(|p| p.kind != Kind::Dwellings) {
            let y = m.height(p.x, p.z);
            assert!(y > WATER + 1.0, "{} under water ({y})", p.uk);
            assert!(m.slope(p.x, p.z) < 0.15, "{} not level", p.uk);
        }
        // the canyon: deep below the plain on either side (less so where it opens out to
        // the reservoir), walls steeper than one walks
        for (a, deep) in [(0.1, 15.0), (0.3, 15.0), (0.5, 15.0), (0.7, 10.0)] {
            let (q, n) = on_line(&CANYON, a);
            let half = canyon_half(a);
            let floor = m.height(q.x, q.y);
            let rim = m.height(q.x + n.x * (half + 30.0), q.y + n.y * (half + 30.0));
            assert!(rim - floor > deep, "shallow at {a}: {floor} under {rim}");
            let steep = (0..30)
                .map(|k| {
                    let w = q + n * (half + k as f32);
                    m.slope(w.x, w.y)
                })
                .fold(0.0, f32::max);
            assert!(
                steep > MAX_WALK_SLOPE * 1.2,
                "a wall one walks up at {a}: {steep}"
            );
        }
        // water: the reservoir, and the canyon's last stretch
        assert!(m.height(BASIN.0, BASIN.1) < WATER - 3.0);
        let (q, _) = on_line(&CANYON, 0.99);
        assert!(m.height(q.x, q.y) < WATER);
        // the great mesa stands high over the plain
        assert!(m.height(620.0, -620.0) - m.height(300.0, -300.0) > 45.0);
    }

    /// Jeeps get down into the canyon and up again at the fords and onto the great mesa by
    /// its shelf road; the footpaths up its other faces are steep but walkable; the
    /// highway and railway grades are gentle.
    #[test]
    fn ways_are_driveable_or_walkable() {
        let map = map();
        let m = map.terrain.as_ref().unwrap();
        let w = ways(m);
        let name = [
            "highway",
            "railway",
            "west ford",
            "east ford",
            "mesa road",
            "south path",
            "east path",
        ];
        for (k, way) in w.iter().enumerate() {
            let worst = steepest(m, way, 4.0);
            let most = match k {
                0 | 1 => 0.2,
                2..=4 => 0.4,
                _ => MAX_WALK_SLOPE * 0.95,
            };
            assert!(worst <= most, "{}: {worst} (at most {most})", name[k]);
        }
        // the fords reach the canyon floor
        for (k, a) in FORDS.into_iter().enumerate() {
            let (q, _) = on_line(&CANYON, a);
            let floor = m.height(q.x, q.y);
            let low = w[2 + k].pts.iter().map(|p| p.1).fold(f32::MAX, f32::min);
            assert!(
                (low - floor).abs() < 2.0,
                "ford {k}: {low} vs the floor {floor}"
            );
        }
    }

    /// Every place has loot and nothing of it lies inside a block or under water.
    #[test]
    fn loot_lies_free() {
        let map = map();
        let m = map.terrain.as_ref().unwrap();
        for p in &PLACES {
            let n = map
                .loot
                .iter()
                .filter(|l| (l.x - p.x).abs() <= p.w / 2.0 && (l.z - p.z).abs() <= p.d / 2.0)
                .count();
            assert!(n >= 5, "{}: {n}", p.uk);
        }
        for l in &map.loot {
            assert!(l.y > WATER && (l.y - m.height(l.x, l.z)).abs() < 0.2, "{l}");
            let inside = map.boxes.iter().any(|b| {
                b.solid
                    && l.x > b.min.x
                    && l.x < b.max.x
                    && l.z > b.min.z
                    && l.z < b.max.z
                    && l.y + 0.5 > b.min.y
                    && l.y < b.max.y
            });
            assert!(!inside, "{l} in a block");
        }
        assert!(map.car_spots.len() >= 10, "{}", map.car_spots.len());
    }

    /// (By hand: the heights as a picture, to look at.)
    #[test]
    #[ignore]
    fn dump_heights() {
        let t = std::time::Instant::now();
        let map = canyon();
        eprintln!("built in {:?}", t.elapsed());
        let m = map.terrain.as_ref().unwrap();
        let mut out = format!("{} {}\n", m.w, m.h);
        for j in 0..m.h {
            let row: Vec<String> = (0..m.w)
                .map(|i| format!("{:.1}", m.at(i as i64, j as i64)))
                .collect();
            out += &row.join(" ");
            out.push('\n');
        }
        std::fs::write(std::env::var("DUMP").unwrap_or("heights.txt".into()), out).unwrap();
    }
}
