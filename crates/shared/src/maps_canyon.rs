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

use crate::map::{door, pal, Map, MapBuilder, MapId, NamedPlace, Opening, Side, Spawn};
use crate::maps_island_sites::Lot;
use crate::props::Tower;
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

/// Dirt tracks between the places of the north valley (painted, on the ground as it is).
const TRACKS: [&[(f32, f32)]; 3] = [
    // Copper Gulch's east end to the station's north edge
    &[
        (-30.0, -630.0),
        (50.0, -560.0),
        (130.0, -450.0),
        (200.0, -330.0),
        (255.0, -240.0),
    ],
    // from the west end of the town down the wash to the old road
    &[(-200.0, -650.0), (-300.0, -560.0), (-390.0, -470.0)],
    // across the valley between the two tracks, past the buttes
    &[(50.0, -520.0), (-60.0, -420.0), (-170.0, -330.0)],
];

/// How far a point is from everything in the north valley that the relief must leave as
/// it is: the highway, the railway, the roads and tracks, the places' pads and their
/// blend, the mesas (m, negative inside).
fn infra(p: Vec2) -> f32 {
    infra_with(p, 28.0)
}

/// `infra` with the margin round the places' pads set (the cover layer comes closer to
/// them than the relief does).
fn infra_with(p: Vec2, pad_margin: f32) -> f32 {
    let mut d = (line(p, &HIGHWAY).0 - 16.0).min(line(p, &RAIL).0 - 14.0);
    for r in ROADS {
        d = d.min(line(p, r).0 - 8.0);
    }
    for t in TRACKS {
        d = d.min(line(p, t).0 - 6.0);
    }
    // (the shelf road up the great mesa)
    d = d.min(
        line(
            p,
            &[
                (372.0, -420.0),
                (372.0, -500.0),
                (382.0, -640.0),
                (420.0, -700.0),
            ],
        )
        .0 - 14.0,
    );
    for pl in &PLACES {
        let (lo, hi) = (pl.min(), pl.max());
        let out = vec2(
            (lo.x - p.x).max(p.x - hi.x).max(0.0),
            (lo.y - p.y).max(p.y - hi.y).max(0.0),
        );
        d = d.min(out.length() - pad_margin);
    }
    for &((cx, cz), (rx, rz), _, pw) in &MESAS {
        let e = ((((p.x - cx) / rx).abs()).powf(pw) + (((p.y - cz) / rz).abs()).powf(pw))
            .powf(1.0 / pw);
        d = d.min((e - 1.5) * rx.min(rz));
    }
    d
}

/// The north valley's relief, planned once.
fn relief() -> &'static crate::maps_canyon_relief::Relief {
    static R: std::sync::OnceLock<crate::maps_canyon_relief::Relief> = std::sync::OnceLock::new();
    R.get_or_init(|| {
        let v = NORTH_VALLEY;
        crate::maps_canyon_relief::plan([v[0] + 10.0, v[1], v[2] - 10.0, v[3] - 10.0], &infra)
    })
}

/// Whether a point is in the north valley.
fn in_valley(x: f32, z: f32) -> bool {
    let v = NORTH_VALLEY;
    x > v[0] - 60.0 && x < v[2] + 60.0 && z > v[1] - 60.0 && z < v[3] + 60.0
}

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
    // the north valley's hills, buttes, ridges and gullies
    if in_valley(x, z) {
        h += relief().height(p);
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
    // (its southern face has the stair tower, its eastern the ladder in a cleft:
    // `mesa_climbs`)
    v
}

/// The adits of Copper Gulch (x): from the town's pad north into the mesa's wall, up to
/// its top (covered while they are under the rock).
pub const ADITS: [f32; 2] = [-170.0, -80.0];
const ADIT_HALF: f32 = 2.0;
/// How steeply an adit climbs.
const ADIT_GRADE: f32 = 0.5;

/// Where each adit can be walked from and to: just in front of its mouth on the town's
/// pad, and out on the mesa's top past its end.
pub fn adit_ends(m: &Heightmap) -> Vec<(Vec3, Vec3)> {
    ADITS
        .iter()
        .map(|&x| {
            let ((a, _), (c, _)) = adit_line(m, x);
            let (p, q) = (a + vec2(0.0, 3.0), c - vec2(0.0, 6.0));
            (
                vec3(p.x, m.height(p.x, p.y), p.y),
                vec3(q.x, m.height(q.x, q.y), q.y),
            )
        })
        .collect()
}

/// An adit's line: its mouth on the town's pad and where it comes out on the mesa, with
/// their heights (the pad's, the mesa top's).
fn adit_line(m: &Heightmap, x: f32) -> ((Vec2, f32), (Vec2, f32)) {
    let town = &PLACES[0];
    let mouth = vec2(x, town.min().y);
    let y0 = m.height(mouth.x, mouth.y);
    let top = plain(x, -800.0);
    let len = (top - y0) / ADIT_GRADE;
    ((mouth, y0), (vec2(x, mouth.y - len), top))
}

/// The ways up the great mesa's sheer faces: the stair tower by the southern one (in a
/// lift shaft's frame) and the ladder up a cleft cut into the eastern.
pub struct MesaClimbs {
    /// The tower's footprint (x0, z0, x1, z1) and the ground it stands on.
    pub tower: (f32, f32, f32, f32, f32),
    /// The top of the face above it: the tower's roof is this high, a bridge leads on to
    /// the edge at `edge_z`.
    pub tower_top: f32,
    pub edge_z: f32,
    /// The cleft: its back wall (x), its mouth (x), its middle (z), its floor and the top.
    pub cleft: (f32, f32, f32, f32, f32),
}

/// Walking out from (x, z) along (dx, dz) from the mesa's top: where its edge drops away
/// (the plain lower than `top` by a metre), and where the sheer face ends (the ground
/// falling slower than one in three).
fn face(x: f32, z: f32, dx: f32, dz: f32) -> (f32, f32, f32) {
    let top = plain(x, z);
    let mut t = 0.0;
    while plain(x + dx * t, z + dz * t) > top - 1.0 {
        t += 0.5;
    }
    let edge = t;
    let drop =
        |t: f32| plain(x + dx * t, z + dz * t) - plain(x + dx * (t + 1.0), z + dz * (t + 1.0));
    // (into the sheer part first: at its very top the edge still falls gently)
    while drop(t) < 1.0 && t < edge + 40.0 {
        t += 0.5;
    }
    while drop(t) > 0.33 {
        t += 0.5;
    }
    (edge, t, top)
}

pub fn mesa_climbs() -> MesaClimbs {
    // the south face, east of the observatory's pad
    let x = 690.0;
    let (edge, foot, _) = face(x, -560.0, 0.0, 1.0);
    // (the bridge lands a little back from the edge, level with the ground there: the
    // tower is that high)
    let landing = -560.0 + edge - 3.0;
    let top = plain(x, landing);
    let z0 = -560.0 + foot + 1.0;
    let (x0, z1, x1) = (x - 5.0, z0 + 12.0, x + 5.0);
    let ground = [(x0, z0), (x1, z0), (x0, z1), (x1, z1)]
        .iter()
        .map(|&(a, b)| plain(a, b))
        .fold(f32::MAX, f32::min);
    // the east face
    let zc = -580.0;
    let (cedge, cfoot, ctop) = face(820.0, zc, 1.0, 0.0);
    let back = ((820.0 + cedge) / CELL).ceil() * CELL;
    let mouth = 820.0 + cfoot + 6.0;
    MesaClimbs {
        tower: (x0, z0, x1, z1, ground),
        tower_top: top,
        edge_z: landing,
        cleft: (back, mouth, zc, plain(mouth, zc), ctop),
    }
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
    // the adits up into the mesa behind the town: trenches with sheer sides (roofed over
    // where the rock is high: `canyon`)
    for x in ADITS {
        let (a, b) = adit_line(&m, x);
        Way {
            pts: vec![a, b],
            half: ADIT_HALF,
            blend: 1.0,
        }
        .carve(&mut m, |_| false);
    }
    // the stair tower's footing and the cleft up the eastern face
    let c = mesa_climbs();
    let (x0, z0, x1, z1, y) = c.tower;
    m.flatten(vec2(x0 - 2.0, z0 - 1.0), vec2(x1 + 2.0, z1 + 3.0), y, 4.0);
    let (back, mouth, zc, floor, _) = c.cleft;
    for j in 0..m.h {
        for i in 0..m.w {
            let p = m.point(i, j);
            if p.x >= back && p.x <= mouth && (p.z - zc).abs() <= 2.6 {
                m.heights[j * m.w + i] = p.y.min(floor);
            }
        }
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
            // the north valley: dirt tracks, gravel at the rock's feet, clay in the flats
            if in_valley(p.x, p.z) {
                if TRACKS.iter().any(|t| line(q, t).0 < 2.4)
                    && c != paint::PAVED
                    && c != paint::ROAD
                {
                    c = paint::DIRT;
                } else if c == paint::AUTO {
                    c = relief().ground(q);
                }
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
fn greybox(b: &mut MapBuilder, m: &Heightmap, p: &Place) {
    let (x, z) = (p.x, p.z);
    let mut bl =
        |dx: f32, dz: f32, w: f32, d: f32, h: f32| block(b, m, x + dx, z + dz, w, d, h, GREY);
    match p.kind {
        // (built for real: `maps_canyon_sites`)
        Kind::MiningTown
        | Kind::Airfield
        | Kind::Observatory
        | Kind::Station
        | Kind::Wreck
        | Kind::Hamlet => {}
        Kind::Dam => {
            bl(0.0, 0.0, 22.0, 12.0, 7.0);
            bl(22.0, -6.0, 8.0, 6.0, 4.0);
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
        Kind::Solar => {
            for k in 0..8 {
                bl(-20.0, -36.0 + k as f32 * 9.0, 70.0, 3.0, 1.6);
            }
            bl(46.0, -20.0, 14.0, 10.0, 6.0);
            bl(46.0, 20.0, 16.0, 10.0, 6.0);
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

/// The valley between Copper Gulch and Dry Spring station (x0, z0, x1, z1): the first part
/// of the map given real cover (the rest of step 2a follows it).
pub const NORTH_VALLEY: [f32; 4] = [-420.0, -590.0, 420.0, -240.0];

/// Parts of the map that stay open on purpose (x0, z0, x1, z1): the airfield's runway and
/// the heart of the dunes. The cover metric (`toon_shared::cover`) and its tests leave
/// them out: a runway is a place to run a gauntlet, and the dunes hide by their shape.
pub const OPEN_ZONES: [(&str, [f32; 4]); 2] = [
    ("runway", [-932.0, -487.0, -388.0, -373.0]),
    ("dunes", [-936.0, 490.0, -264.0, 910.0]),
];

/// Whether a point lies in one of the open zones.
pub fn in_open_zone(p: Vec2) -> bool {
    OPEN_ZONES
        .iter()
        .any(|(_, r)| p.x > r[0] && p.x < r[2] && p.y > r[1] && p.y < r[3])
}

/// The cover along the straight routes from every place to its two nearest neighbours.
pub fn route_stats(grid: &crate::cover::CoverGrid) -> Vec<(String, crate::cover::Route)> {
    let mut seen = std::collections::HashSet::new();
    let mut out = Vec::new();
    for (a, pa) in PLACES.iter().enumerate() {
        let from = vec2(pa.x, pa.z);
        let mut by_distance: Vec<(f32, usize)> = PLACES
            .iter()
            .enumerate()
            .filter(|(b, _)| *b != a)
            .map(|(b, pb)| (from.distance(vec2(pb.x, pb.z)), b))
            .collect();
        by_distance.sort_by(|x, y| x.0.total_cmp(&y.0));
        for &(_, b) in by_distance.iter().take(2) {
            if !seen.insert((a.min(b), a.max(b))) {
                continue;
            }
            let pb = &PLACES[b];
            out.push((
                format!("{} - {}", pa.en, pb.en),
                grid.route(from, vec2(pb.x, pb.z), 20.0),
            ));
        }
    }
    out
}

/// The main line's z at `x` (the railway is a straight run through the station).
fn rail_z(x: f32) -> f32 {
    for w in RAIL.windows(2) {
        if (w[0].0 - x) * (w[1].0 - x) <= 0.0 {
            return w[0].1 + (w[1].1 - w[0].1) * (x - w[0].0) / (w[1].0 - w[0].0);
        }
    }
    RAIL[0].1
}

/// The places built for real (step 2a), each on its pad; their loot on their floors.
fn build_places(b: &mut MapBuilder, m: &Heightmap, rng: &mut Rng) {
    use crate::maps_canyon_sites as s;
    for p in &PLACES {
        let l = Lot::centered(p.x, p.z, p.w, p.d);
        let y = m.height(p.x, p.z);
        b.lift(y, |b| match p.kind {
            Kind::MiningTown => crate::maps_canyon_town::mining_town(b, l, rng, &ADITS),
            Kind::Airfield => s::airfield(b, l, rng),
            Kind::Station => s::station(b, l, rng, rail_z(p.x)),
            Kind::Wreck => s::plane_wreck(b, l, rng),
            Kind::Observatory => s::observatory(b, l),
            Kind::Hamlet => s::homestead(b, l, rng),
            _ => {}
        });
    }
    // the adits: timber frames every few metres, a roof of planks and rock over them while
    // the mesa stands higher than a man to either side, a thing or two left in each
    for x in ADITS {
        let ((a, ya), (c, yc)) = adit_line(m, x);
        let len = (c - a).length();
        let mut t = 1.0;
        while t < len - 1.0 {
            let k = t / len;
            let (z, y) = (a.y + (c.y - a.y) * k, ya + (yc - ya) * k);
            // (the rock either side, the lower of the frame's two ends: the face falls
            // away to the south, and the cover must not stand out of it)
            let side = [z - 1.6, z + 1.6]
                .iter()
                .flat_map(|&zz| {
                    [
                        m.height(x - ADIT_HALF - 2.0, zz),
                        m.height(x + ADIT_HALF + 2.0, zz),
                    ]
                })
                .fold(f32::MAX, f32::min);
            if side > y + 4.0 {
                for s in [-1.0f32, 1.0] {
                    b.cbox(
                        x + s * (ADIT_HALF - 0.2),
                        z,
                        0.3,
                        0.3,
                        y - 0.2,
                        3.3,
                        [104, 76, 52],
                    );
                }
                b.block(
                    x - ADIT_HALF - 1.6,
                    y + 3.1,
                    z - 1.6,
                    x + ADIT_HALF + 1.6,
                    side.max(y + 3.6),
                    z + 1.6,
                    crate::maps_canyon_sites::ROCK,
                );
            }
            if (t as i32) % 24 == 12 {
                b.loot.push(vec3(x + 0.8, y + 0.05, z));
            }
            t += 3.0;
        }
    }
    // the stair tower by the mesa's southern face, a bridge from its roof to the top
    let c = mesa_climbs();
    let (x0, z0, x1, z1, y) = c.tower;
    let floors = ((c.tower_top - y) / 3.4).round().max(2.0) as u32;
    let storey = (c.tower_top - y) / floors as f32;
    let open = |at: f32| Opening {
        at,
        w: 3.0,
        bottom: 0.6,
        top: storey - 0.4,
    };
    let ground = [
        (Side::MaxZ, door((x0 + x1) / 2.0)),
        (Side::MinX, open((z0 + z1) / 2.0)),
    ];
    let upper = [
        (Side::MaxZ, open((x0 + x1) / 2.0)),
        (Side::MinX, open((z0 + z1) / 2.0)),
        (Side::MaxX, open((z0 + z1) / 2.0)),
    ];
    let steel = [118, 112, 104];
    b.lift(y, |b| {
        b.tower(&Tower {
            x0,
            z0,
            x1,
            z1,
            floors,
            storey,
            color: steel,
            roof: pal::CONCRETE_DARK,
            ground: &ground,
            upper: &upper,
            roof_access: true,
        });
        // a gap in the roof's parapet towards the mesa
        let n = b.boxes.len();
        let north = b.boxes.remove(n - 4);
        assert!(north.min.z == z0 && north.max.x == x1, "the parapet moved");
        let (cx, h) = ((x0 + x1) / 2.0, floors as f32 * storey);
        b.block(x0, h, z0, cx - 1.3, h + 1.0, z0 + 0.3, steel);
        b.block(cx + 1.3, h, z0, x1, h + 1.0, z0 + 0.3, steel);
        b.loot.push(vec3(cx, h + 0.3, (z0 + z1) / 2.0));
        b.loot.push(vec3(cx + 2.0, 0.3, (z0 + z1) / 2.0));
    });
    // the bridge over the edge: planks on steel, posts down to the rock
    let cx = (x0 + x1) / 2.0;
    let top = c.tower_top;
    let mut z = z0;
    while z > c.edge_z {
        let za = (z - 4.0).max(c.edge_z);
        b.block(cx - 1.3, top - 0.3, za, cx + 1.3, top, z, [150, 110, 72]);
        let g = m.height(cx, (za + z) / 2.0);
        if g < top - 1.0 {
            b.cbox(
                cx,
                (za + z) / 2.0,
                0.4,
                0.4,
                g - 0.5,
                top - 0.3 - g + 0.5,
                steel,
            );
        }
        z = za;
    }
    for s in [-1.0f32, 1.0] {
        b.wood(
            cx + s * 1.3 - 0.1,
            top,
            c.edge_z,
            cx + s * 1.3 + 0.1,
            top + 1.0,
            z0,
            steel,
        );
    }
    // the ladder up the cleft in the eastern face
    let (back, _, zc, floor, ctop) = c.cleft;
    b.ladder(vec3(back, floor, zc), vec3(1.0, 0.0, 0.0), ctop);
    b.loot.push(vec3(back + 3.0, floor + 0.05, zc));
}

/// Cover out in the valleys: boulders, cacti and dry bushes, away from the places, the
/// roads and the canyon; and blocks of rock along the canyon's rims (they hide the steps
/// in its walls).
fn scatter(b: &mut MapBuilder, m: &Heightmap, rng: &mut Rng) {
    use crate::maps_canyon_sites as s;
    // (nor on the ways up the mesas)
    let c = mesa_climbs();
    let (x0, _, x1, z1, _) = c.tower;
    let (back, mouth, zc, _, _) = c.cleft;
    let kept: Vec<[f32; 4]> = [
        [x0 - 10.0, c.edge_z - 10.0, x1 + 10.0, z1 + 10.0],
        [back - 12.0, zc - 10.0, mouth + 12.0, zc + 10.0],
    ]
    .into_iter()
    .chain(
        adit_ends(m)
            .into_iter()
            .map(|(a, c)| [a.x - 8.0, c.z - 8.0, a.x + 8.0, a.z + 8.0]),
    )
    .collect();
    let open = |q: Vec2| {
        let (d, a) = line(q, &CANYON);
        if kept
            .iter()
            .any(|r| q.x > r[0] && q.x < r[2] && q.y > r[1] && q.y < r[3])
        {
            return false;
        }
        d > canyon_half(a) + 34.0
            && PLACES.iter().all(|p| {
                let (lo, hi) = (p.min() - Vec2::splat(18.0), p.max() + Vec2::splat(18.0));
                q.x < lo.x || q.x > hi.x || q.y < lo.y || q.y > hi.y
            })
            && line(q, &HIGHWAY).0 > 10.0
            && line(q, &RAIL).0 > 8.0
            && ROADS.iter().all(|r| line(q, r).0 > 6.0)
            && m.height(q.x, q.y) > WATER + 1.0
            && m.slope(q.x, q.y) < 0.3
    };
    let lim = HALF - 20.0;
    for (n, kind) in [(260, 0), (420, 1), (460, 2)] {
        let mut placed = 0;
        let mut tries = 0;
        while placed < n && tries < n * 8 {
            tries += 1;
            let q = vec2(rng.range(-lim, lim), rng.range(-lim, lim));
            if !open(q) {
                continue;
            }
            let y = m.height(q.x, q.y);
            b.lift(y, |b| match kind {
                // (boulders lie in twos and threes: cover to move between)
                0 => {
                    for _ in 0..rng.range(1.0, 3.99) as usize {
                        let (dx, dz) = (rng.range(-4.0, 4.0), rng.range(-4.0, 4.0));
                        s::boulder(b, q.x + dx, q.y + dz, rng.range(1.6, 3.4), rng);
                    }
                }
                1 => s::cactus(b, q.x, q.y, rng.range(0.8, 1.4), rng),
                _ => s::bush(b, q.x, q.y, rng.range(0.8, 1.5)),
            });
            placed += 1;
        }
    }
    // the rims: a block every so often just back from either edge
    let crossings: Vec<f32> = [0.0, FOOTBRIDGE_X].to_vec();
    let fords: Vec<Vec2> = fords().iter().flat_map(|f| [f[0], f[1]]).collect();
    let mut a = 0.02;
    while a < 0.97 {
        let (p, n) = on_line(&CANYON, a);
        for side in [-1.0f32, 1.0] {
            let q = p + n * side * (canyon_half(a) + rng.range(20.0, 28.0));
            let clear = crossings.iter().all(|x| (q.x - x).abs() > 14.0)
                && fords.iter().all(|f| f.distance(q) > 30.0)
                && line(q, &RAIL).0 > 8.0
                && ROADS.iter().all(|r| line(q, r).0 > 6.0);
            let y = m.height(q.x, q.y);
            if clear && y > WATER + 1.0 {
                let (w, d) = (rng.range(2.5, 5.0), rng.range(2.0, 4.0));
                b.block(
                    q.x - w / 2.0,
                    y - 0.6,
                    q.y - d / 2.0,
                    q.x + w / 2.0,
                    y + rng.range(0.9, 1.5),
                    q.y + d / 2.0,
                    crate::maps_canyon_sites::ROCK,
                );
            }
        }
        a += rng.range(0.006, 0.012);
    }
}

pub fn canyon() -> Map {
    let m = heightmap();
    let mut b = MapBuilder::new();
    b.make_doors = true;
    let mut rng = Rng::new(SEED as u64);
    for p in &PLACES {
        greybox(&mut b, &m, p);
    }
    build_places(&mut b, &m, &mut rng);
    scatter(&mut b, &m, &mut rng);
    // something to hide behind in the north valley
    let v = NORTH_VALLEY;
    let relief_ground = |p: Vec2| relief().ground(p);
    let near_pads = |p: Vec2| infra_with(p, 10.0);
    crate::maps_canyon_cover::lay(
        &mut b,
        &crate::maps_canyon_cover::Site {
            m: &m,
            area: [v[0], v[1], v[2], v[3]],
            infra: &near_pads,
            ground: &relief_ground,
            poles: &TRACKS[..1],
        },
        &mut rng,
    );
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

    // loot on the floors of what is built, round the blocks of what is still grey (more
    // where it is richer)
    let mut loot = std::mem::take(&mut b.loot);
    for p in PLACES.iter().filter(|p| {
        !matches!(
            p.kind,
            Kind::MiningTown
                | Kind::Airfield
                | Kind::Observatory
                | Kind::Station
                | Kind::Wreck
                | Kind::Hamlet
        )
    }) {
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
    // the ways up the mesas: the adits, the stair tower and its bridge, the cleft
    for (a, c) in adit_ends(&m) {
        nav_detail.push([a.x - 5.0, c.z - 4.0, a.x + 5.0, a.z + 4.0]);
    }
    let climbs = mesa_climbs();
    let (x0, z0, x1, z1, _) = climbs.tower;
    nav_detail.push([x0 - 4.0, climbs.edge_z - 8.0, x1 + 4.0, z1 + 6.0]);
    let _ = z0;
    let (back, mouth, zc, _, _) = climbs.cleft;
    nav_detail.push([back - 10.0, zc - 6.0, mouth + 6.0, zc + 6.0]);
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
            // on the ground, or on a floor (the top of something solid just under it)
            let lift = l.y - m.height(l.x, l.z);
            let on_ground = (-0.2..0.45).contains(&lift);
            let on_floor = map.boxes.iter().any(|b| {
                b.solid
                    && l.x > b.min.x
                    && l.x < b.max.x
                    && l.z > b.min.z
                    && l.z < b.max.z
                    && l.y >= b.max.y - 0.05
                    && l.y - b.max.y < 0.5
            });
            assert!(l.y > WATER && (on_ground || on_floor), "{l}: on nothing");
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

    /// The north valley has something to hide behind everywhere but the open zones, and the
    /// way from Copper Gulch to the station has no long open stretch; the map stays within
    /// its budget of boxes.
    #[test]
    fn the_north_valley_has_cover_and_the_map_its_budget() {
        use crate::cover::{cover_grid, CoverRules};
        let map = map();
        eprintln!("{} boxes", map.boxes.len());
        assert!(map.boxes.len() <= 20_000, "{} boxes", map.boxes.len());
        let grid = cover_grid(&map, &CoverRules::default(), 20.0);
        let v = NORTH_VALLEY;
        let region =
            |p: Vec2| p.x > v[0] && p.x < v[2] && p.y > v[1] && p.y < v[3] && !in_open_zone(p);
        let (n, _) = grid.count(0.0, region);
        assert!(n > 500, "{n} cells");
        let (far20, far40) = (
            grid.share_beyond(20.0, region),
            grid.share_beyond(40.0, region),
        );
        eprintln!(
            "valley: {far20:.3} beyond 20 m, {far40:.3} beyond 40 m, worst {}",
            grid.worst(region)
        );
        assert!(
            far20 < 0.25,
            "{far20} of the valley is farther than 20 m from cover"
        );
        assert!(
            far40 < 0.05,
            "{far40} of the valley is farther than 40 m from cover"
        );
        assert!(grid.worst(region) < 70.0);
        let routes = route_stats(&grid);
        let (_, r) = routes
            .iter()
            .find(|(n, _)| n == "Copper Gulch - Dry Spring Station")
            .expect("the route");
        eprintln!("gulch-station: {r:?}");
        assert!(r.median < 18.0 && r.longest_open <= 45.0, "{r:?}");
    }

    /// The cover metric works on the map, and what it leaves out is the open zones.
    #[test]
    fn the_cover_metric_knows_the_open_zones() {
        use crate::cover::{cover_grid, CoverRules};
        let map = map();
        let grid = cover_grid(&map, &CoverRules::default(), 20.0);
        let (land, _) = grid.count(0.0, |_| true);
        assert!(land > 8000, "{land} cells of land");
        // the runway and the dunes are open on purpose: the test regions skip them
        assert!(in_open_zone(vec2(-660.0, -418.0)) && in_open_zone(vec2(-600.0, 700.0)));
        assert!(!in_open_zone(vec2(-120.0, -640.0)));
        let (with, _) = grid.count(0.0, in_open_zone);
        assert!(with > 300, "the open zones hold {with} cells");
        assert!(route_stats(&grid).len() >= 20);
    }

    /// Every ladder leads somewhere: something to stand on at its top, just behind it (a
    /// roof, a platform, the ground of the mesa), and nothing solid in the way up.
    #[test]
    fn ladders_lead_somewhere() {
        let map = map();
        let m = map.terrain.as_ref().unwrap();
        assert!(map.ladders.len() >= 6, "{}", map.ladders.len());
        for l in &map.ladders {
            let behind = l.base - l.out * 0.9;
            let ground = m.height(behind.x, behind.z);
            let ground2 = m.height(behind.x - l.out.x * 2.5, behind.z - l.out.z * 2.5);
            let floor = map.boxes.iter().any(|b| {
                b.solid
                    && behind.x > b.min.x - 0.3
                    && behind.x < b.max.x + 0.3
                    && behind.z > b.min.z - 0.3
                    && behind.z < b.max.z + 0.3
                    && (b.max.y - l.top).abs() < 0.6
            });
            let rock = (ground - l.top).abs() < 0.6 || (ground2 - l.top).abs() < 0.6;
            assert!(
                floor || rock,
                "the ladder at {} up to {} leads nowhere",
                l.base,
                l.top
            );
            // the climb itself is clear
            let mut y = l.base.y + 0.6;
            while y < l.top - 0.2 {
                let p = l.base + vec3(0.0, y - l.base.y, 0.0);
                let blocked = map.boxes.iter().any(|b| {
                    b.solid
                        && p.x > b.min.x + 0.05
                        && p.x < b.max.x - 0.05
                        && p.z > b.min.z + 0.05
                        && p.z < b.max.z - 0.05
                        && p.y > b.min.y
                        && p.y < b.max.y
                });
                assert!(!blocked, "the ladder at {} is blocked at {y}", l.base);
                y += 0.5;
            }
        }
    }

    /// The houses of the built places stand apart: no two buildings' walls touch, and a
    /// doorway never opens onto another building's wall within 2 m.
    #[test]
    fn houses_are_not_squeezed() {
        let (map, ways) = crate::map::with_doorways(canyon);
        // (whole buildings: the tall solid boxes of each place, grouped by footprint)
        let walls: Vec<&crate::map::MapBox> = map
            .boxes
            .iter()
            .filter(|b| {
                b.solid
                    && b.max.y - b.min.y > 2.4
                    && (b.max.x - b.min.x).min(b.max.z - b.min.z) < 0.5
            })
            .collect();
        assert!(ways.len() > 60, "{} doorways", ways.len());
        for w in &ways {
            let out = w.at + w.across * 1.2;
            let back = w.at - w.across * 1.2;
            for p in [out, back] {
                let p = p + vec3(0.0, 1.0, 0.0);
                let hit = walls.iter().any(|b| {
                    p.x > b.min.x
                        && p.x < b.max.x
                        && p.z > b.min.z
                        && p.z < b.max.z
                        && p.y > b.min.y
                        && p.y < b.max.y
                });
                assert!(!hit, "the doorway at {} opens onto a wall", w.at);
            }
        }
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

#[cfg(test)]
mod relief_tests {
    use super::*;

    /// The north valley got its relief: some of each kind, none on a road or a pad.
    #[test]
    fn the_valley_has_relief_clear_of_the_roads() {
        let r = relief();
        assert!(r.spots.len() >= 55, "{} features", r.spots.len());
        for (c, _) in &r.spots {
            assert!(infra(*c) > 0.0, "a feature on the infrastructure at {c:?}");
        }
        eprintln!("relief features: {}", r.spots.len());
    }
}
