//! A kit of buildings in a few styles, for any map: a shell with a rhythm of windows and
//! doors, an entrance (porch, awning, sign), a roof that is not just a slab, and an
//! inside to walk into (a room with a few things in it, or several rooms with a use each).
//! Everything is built from `MapBuilder`'s own parts (walls with openings, towers with
//! stairs, real doors), so the doors swing, the windows shoot through, the roofs can be
//! climbed and the destruction works as everywhere else. A map picks a [`Style`] (the look)
//! and fills a [`Spec`] (the plan) per building; the copper town of the canyon is built
//! this way, and the same calls would dress an island's village or a new map's.
//!
//! The openings are measured along the wall in world coordinates, as in `MapBuilder`:
//! on a wall facing north or south by x, on one facing east or west by z.
//!
//! A storeyed building's stairs rise along its west wall (`MapBuilder::tower`): do not
//! front it west, and its back door is left out when that would be the west wall.

use crate::map::{door, shade, MapBuilder, Opening, Side};
use crate::props::Tower;
use crate::rng::Rng;
use glam::vec3;

/// What a building is made of, which decides its windows, roof and trim.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// Thick earthen walls, small deep windows with shutters, timber beams sticking out
    /// under a flat roof with a low parapet.
    Adobe,
    /// Clapboard: tall windows with shutters, a porch on posts, a false front.
    Frame,
    /// Corrugated metal: big sliding doors, high windows, a ribbed barrel roof.
    Metal,
    /// Painted concrete: plain, wide windows, a flat roof with a parapet.
    Concrete,
}

/// The look of a building.
#[derive(Clone, Copy, Debug)]
pub struct Style {
    pub kind: Kind,
    pub wall: [u8; 3],
    /// Trim, beams, posts.
    pub trim: [u8; 3],
    pub roof: [u8; 3],
    /// Shutters, doors, awnings, signs.
    pub accent: [u8; 3],
}

const ADOBE: [[u8; 3]; 5] = [
    [214, 172, 120],
    [226, 190, 146],
    [200, 150, 108],
    [232, 210, 170],
    [190, 140, 100],
];
const FRAME: [[u8; 3]; 6] = [
    [196, 150, 104],
    [170, 110, 82],
    [208, 196, 168],
    [150, 160, 150],
    [200, 132, 96],
    [182, 168, 134],
];
const METAL: [[u8; 3]; 3] = [[176, 180, 178], [150, 158, 166], [190, 170, 150]];
const CONCRETE: [[u8; 3]; 3] = [[222, 218, 206], [196, 196, 190], [214, 200, 176]];
const ACCENTS: [[u8; 3]; 5] = [
    [70, 110, 120],
    [150, 70, 54],
    [60, 96, 70],
    [188, 150, 60],
    [90, 80, 120],
];
const WOOD: [u8; 3] = [112, 80, 54];
const PLANK: [u8; 3] = [168, 122, 80];

impl Style {
    /// The `k`-th of a kind's looks (k wraps round).
    pub fn pick(kind: Kind, k: usize) -> Style {
        let (wall, roof, trim) = match kind {
            Kind::Adobe => (ADOBE[k % ADOBE.len()], [150, 110, 84], WOOD),
            Kind::Frame => (
                FRAME[k % FRAME.len()],
                [[120, 92, 70], [140, 140, 136], [150, 84, 60]][k % 3],
                shade(FRAME[k % FRAME.len()], 0.75),
            ),
            Kind::Metal => (
                METAL[k % METAL.len()],
                shade(METAL[k % METAL.len()], 0.8),
                [96, 100, 104],
            ),
            Kind::Concrete => (
                CONCRETE[k % CONCRETE.len()],
                [128, 126, 120],
                shade(CONCRETE[k % CONCRETE.len()], 0.8),
            ),
        };
        Style {
            kind,
            wall,
            trim,
            roof,
            accent: ACCENTS[(k * 3 + 1) % ACCENTS.len()],
        }
    }
}

/// The roof over the top storey.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Roof {
    /// Flat, with a parapet this high round it (0: none).
    Flat { parapet: f32 },
    /// Stepped like a pitched roof, its ridge along x (or z), `rise` m above the eaves.
    Gable { ridge_x: bool, rise: f32 },
    /// A barrel roof in steps (hangars, sheds), the ridge along x (or z).
    Vault { ridge_x: bool, rise: f32 },
}

/// A porch along the front: boards on the ground, posts, a roof over it, a rail.
#[derive(Clone, Copy, Debug)]
pub struct Porch {
    pub depth: f32,
    /// A roof over it (planks); otherwise open.
    pub roofed: bool,
    /// A rail along its front, with a gap at the door.
    pub rail: bool,
}

/// What a room is for (what is in it).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Role {
    /// A counter along a wall, tables, barrels.
    Bar,
    /// A counter and shelves along the walls, crates.
    Shop,
    /// A bed, a table, a chest, a stove.
    Living,
    /// Crates and barrels, shelves.
    Storage,
    /// A desk, a cabinet, a safe.
    Office,
    /// A bench and a bucket behind slatted walls.
    Cell,
    /// Benches, a stove, a few crates: a hall or a waiting room.
    Hall,
}

/// What is inside.
#[derive(Clone, Copy, Debug)]
pub enum Interior {
    /// Nothing (a shell: a shed, a ruin).
    Empty,
    /// One room with a few things in it.
    Room(Role),
    /// Rooms front to back, each with its role; a wall with a doorway between them (the
    /// ground floor of a storeyed building keeps its stair strip open).
    Rooms(&'static [Role]),
}

/// The plan of a building.
#[derive(Clone, Copy, Debug)]
pub struct Spec {
    /// x0, z0, x1, z1.
    pub rect: [f32; 4],
    pub floors: u32,
    pub storey: f32,
    /// The side with the entrance.
    pub front: Side,
    pub style: Style,
    pub roof: Roof,
    pub porch: Option<Porch>,
    /// The front door's place along the front, from its middle (m).
    pub door_at: f32,
    pub back_door: bool,
    /// A board over the door.
    pub sign: bool,
    pub interior: Interior,
    /// A walkable roof with a stairwell (a storeyed flat roof only).
    pub roof_access: bool,
    /// The front wall carried up past a flat roof (a western town's false front).
    pub false_front: bool,
}

impl Spec {
    /// A one-storey building with a door and windows and nothing else (the rest is set by
    /// field).
    pub fn plain(rect: [f32; 4], front: Side, style: Style) -> Spec {
        Spec {
            rect,
            floors: 1,
            storey: 3.2,
            front,
            style,
            roof: Roof::Flat { parapet: 0.5 },
            porch: None,
            door_at: 0.0,
            back_door: false,
            sign: false,
            interior: Interior::Empty,
            roof_access: false,
            false_front: false,
        }
    }

    /// Whether the back door is there: a storeyed building's stairs rise along its west
    /// wall, which has no room for a door.
    fn has_back_door(&self) -> bool {
        self.back_door && !(self.floors > 1 && opposite(self.front) == Side::MinX)
    }
}

/// A rectangle on the floor plan.
#[derive(Clone, Copy, Debug)]
struct Rect {
    x0: f32,
    z0: f32,
    x1: f32,
    z1: f32,
}

impl Rect {
    fn grow(self, d: f32) -> Rect {
        Rect {
            x0: self.x0 - d,
            z0: self.z0 - d,
            x1: self.x1 + d,
            z1: self.z1 + d,
        }
    }
    fn hits(&self, o: &Rect) -> bool {
        self.x0 < o.x1 && self.x1 > o.x0 && self.z0 < o.z1 && self.z1 > o.z0
    }
    fn holds(&self, o: &Rect) -> bool {
        o.x0 >= self.x0 && o.x1 <= self.x1 && o.z0 >= self.z0 && o.z1 <= self.z1
    }
}

/// The wall of a side: along x (true) or z, where its outer face is, which way is out
/// (+1 or -1), and the span along it.
fn wall(r: [f32; 4], side: Side) -> (bool, f32, f32, f32, f32) {
    match side {
        Side::MaxZ => (true, r[3], 1.0, r[0], r[2]),
        Side::MinZ => (true, r[1], -1.0, r[0], r[2]),
        Side::MaxX => (false, r[2], 1.0, r[1], r[3]),
        Side::MinX => (false, r[0], -1.0, r[1], r[3]),
    }
}

fn opposite(s: Side) -> Side {
    match s {
        Side::MaxZ => Side::MinZ,
        Side::MinZ => Side::MaxZ,
        Side::MaxX => Side::MinX,
        Side::MinX => Side::MaxX,
    }
}

/// A window of the style at `at`.
fn window_of(kind: Kind, at: f32, upper: bool) -> Opening {
    match kind {
        Kind::Adobe => Opening {
            at,
            w: 1.0,
            bottom: 1.1,
            top: 2.1,
        },
        Kind::Frame => Opening {
            at,
            w: 1.2,
            bottom: 0.9,
            top: 2.3,
        },
        Kind::Metal => Opening {
            at,
            w: 2.0,
            bottom: 2.0,
            top: 2.9,
        },
        Kind::Concrete => Opening {
            at,
            w: 1.6,
            bottom: if upper { 1.0 } else { 1.1 },
            top: 2.2,
        },
    }
}

/// Windows along a wall every `gap` m, evenly, leaving out those too close to the `keep`
/// positions (doors).
fn windows(kind: Kind, a: f32, b: f32, gap: f32, keep: &[f32], upper: bool) -> Vec<Opening> {
    let usable = b - a - 2.4;
    if usable <= 0.0 {
        return Vec::new();
    }
    let n = (usable / gap).floor() as usize + 1;
    let step = if n > 1 { usable / (n - 1) as f32 } else { 0.0 };
    (0..n)
        .map(|k| {
            if n > 1 {
                a + 1.2 + k as f32 * step
            } else {
                (a + b) / 2.0
            }
        })
        .filter(|at| keep.iter().all(|d| (at - d).abs() > 1.7))
        .map(|at| window_of(kind, at, upper))
        .collect()
}

/// The two walls running across the front (its sides).
fn sides_of(front: Side) -> [Side; 2] {
    match front {
        Side::MinZ | Side::MaxZ => [Side::MinX, Side::MaxX],
        Side::MinX | Side::MaxX => [Side::MinZ, Side::MaxZ],
    }
}

/// A thin visual box on a wall's outer face: along the wall `a..b`, from `y0` to `y1`,
/// standing out `depth`.
#[allow(clippy::too_many_arguments)]
fn on_face(
    bld: &mut MapBuilder,
    r: [f32; 4],
    side: Side,
    a: f32,
    b: f32,
    y0: f32,
    y1: f32,
    depth: f32,
    c: [u8; 3],
) {
    let (along_x, face, out, ..) = wall(r, side);
    let (p0, p1) = (face.min(face + out * depth), face.max(face + out * depth));
    if along_x {
        bld.push_detail(a, y0, p0, b, y1, p1, c);
    } else {
        bld.push_detail(p0, y0, a, p1, y1, b, c);
    }
}

/// Builds a building to its plan; what there is to find goes into the builder's loot.
pub fn build(b: &mut MapBuilder, s: &Spec, rng: &mut Rng) {
    let [x0, z0, x1, z1] = s.rect;
    let st = s.style;
    let kind = st.kind;
    let (along_x, face, out, fa, fb) = wall(s.rect, s.front);
    let mid = (fa + fb) / 2.0;
    let door_at = mid + s.door_at;
    let back = opposite(s.front);
    let (_, _, _, ba, bb) = wall(s.rect, back);
    let back_door = (ba + bb) / 2.0 - s.door_at * 0.6;
    // the openings of the ground floor and of the upper ones
    let gap = match kind {
        Kind::Metal => 6.0,
        Kind::Adobe => 3.4,
        _ => 3.0,
    };
    let front_gate = if kind == Kind::Metal && s.floors == 1 {
        // (a hangar's or a shed's big doors)
        Opening {
            at: door_at,
            w: 4.4,
            bottom: 0.0,
            top: 3.6,
        }
    } else {
        door(door_at)
    };
    let mut ground: Vec<(Side, Opening)> = vec![(s.front, front_gate)];
    ground.extend(
        windows(kind, fa, fb, gap, &[door_at], false)
            .into_iter()
            .map(|o| (s.front, o)),
    );
    if s.has_back_door() {
        ground.push((back, door(back_door)));
    }
    let back_keep: &[f32] = if s.has_back_door() { &[back_door] } else { &[] };
    ground.extend(
        windows(kind, ba, bb, gap + 0.6, back_keep, false)
            .into_iter()
            .map(|o| (back, o)),
    );
    for side in sides_of(s.front) {
        let (_, _, _, a, c) = wall(s.rect, side);
        ground.extend(
            windows(kind, a, c, gap + 0.8, &[], false)
                .into_iter()
                .map(|o| (side, o)),
        );
    }
    let mut upper: Vec<(Side, Opening)> = Vec::new();
    if s.floors > 1 {
        for side in [s.front, back] {
            let (_, _, _, a, c) = wall(s.rect, side);
            upper.extend(
                windows(kind, a, c, gap, &[], true)
                    .into_iter()
                    .map(|o| (side, o)),
            );
        }
        for side in sides_of(s.front) {
            let (_, _, _, a, c) = wall(s.rect, side);
            upper.extend(
                windows(kind, a, c, gap + 0.8, &[], true)
                    .into_iter()
                    .map(|o| (side, o)),
            );
        }
    }
    let h = s.storey;
    let top = s.floors as f32 * h;
    let gable = !matches!(s.roof, Roof::Flat { .. });
    if s.floors > 1 {
        b.tower(&Tower {
            x0,
            z0,
            x1,
            z1,
            floors: s.floors,
            storey: h,
            color: st.wall,
            roof: st.roof,
            ground: &ground,
            upper: &upper,
            roof_access: s.roof_access && !gable,
        });
    } else {
        b.building(x0, z0, x1, z1, 0.0, h, &ground, st.wall, Some(st.roof));
    }
    // a plinth round the foot, corner posts
    let plinth = shade(st.wall, 0.78);
    for side in [Side::MinX, Side::MaxX, Side::MinZ, Side::MaxZ] {
        let (_, _, _, a, c) = wall(s.rect, side);
        on_face(b, s.rect, side, a - 0.1, c + 0.1, 0.0, 0.45, 0.1, plinth);
    }
    if matches!(kind, Kind::Frame | Kind::Concrete) {
        for (cx, cz) in [(x0, z0), (x1, z0), (x0, z1), (x1, z1)] {
            b.push_detail(
                cx - 0.12,
                0.0,
                cz - 0.12,
                cx + 0.12,
                top,
                cz + 0.12,
                st.trim,
            );
        }
    }
    if kind == Kind::Adobe {
        // vigas: round beams poking out under the roof along the front and the back
        for side in [s.front, back] {
            let (_, fc, o, a, c) = wall(s.rect, side);
            let (lo, hi) = (fc.min(fc + o * 0.45), fc.max(fc + o * 0.45));
            let mut p = a + 0.8;
            while p < c - 0.6 {
                for f in 0..s.floors {
                    let y = (f + 1) as f32 * h - 0.55;
                    if along_x {
                        b.push_detail(p, y, lo, p + 0.14, y + 0.14, hi, WOOD);
                    } else {
                        b.push_detail(lo, y, p, hi, y + 0.14, p + 0.14, WOOD);
                    }
                }
                p += 1.1;
            }
        }
    }
    // shutters beside the windows of the front
    if matches!(kind, Kind::Adobe | Kind::Frame) {
        for (_, o) in ground
            .iter()
            .chain(upper.iter())
            .filter(|(sd, o)| *sd == s.front && o.bottom > 0.0)
        {
            let (y0, y1) = (o.bottom - 0.05, o.top + 0.05);
            for k in [-1.0f32, 1.0] {
                let cx = o.at + k * (o.w / 2.0 + 0.24);
                on_face(
                    b,
                    s.rect,
                    s.front,
                    cx - 0.22,
                    cx + 0.22,
                    y0,
                    y1,
                    0.07,
                    st.accent,
                );
            }
        }
    }
    // the entrance: a board over the door, a porch
    if s.sign {
        on_face(
            b,
            s.rect,
            s.front,
            door_at - 1.3,
            door_at + 1.3,
            2.75,
            3.2,
            0.12,
            st.accent,
        );
    }
    if let Some(p) = s.porch {
        let (a, c) = (fa - 0.4, fb + 0.4);
        // (the boards lie flush with the ground: a step at the door is one more thing for
        // the doorway to catch on)
        let (p0, p1) = (
            face.min(face + out * p.depth),
            face.max(face + out * p.depth),
        );
        if along_x {
            b.decal(a, p0, c, p1, 0.02, PLANK);
        } else {
            b.decal(p0, a, p1, c, 0.02, PLANK);
        }
        let far = face + out * (p.depth - 0.25);
        let mut x = a + 0.3;
        while x <= c - 0.2 {
            // (not in the way of the door)
            if (x - door_at).abs() > 1.3 {
                if along_x {
                    b.cbox(x, far, 0.2, 0.2, 0.0, 3.0, st.trim);
                } else {
                    b.cbox(far, x, 0.2, 0.2, 0.0, 3.0, st.trim);
                }
            }
            x += 3.6;
        }
        if p.roofed {
            if along_x {
                b.wood(a - 0.1, 3.0, p0, c + 0.1, 3.18, p1, shade(st.roof, 1.05));
            } else {
                b.wood(p0, 3.0, a - 0.1, p1, 3.18, c + 0.1, shade(st.roof, 1.05));
            }
        }
        if p.rail {
            // a rail along the front with a gap at the door
            for (lo, hi) in [(a, door_at - 1.4), (door_at + 1.4, c)] {
                if hi - lo < 0.5 {
                    continue;
                }
                if along_x {
                    b.wood(lo, 0.0, far - 0.05, hi, 0.95, far + 0.05, PLANK);
                } else {
                    b.wood(far - 0.05, 0.0, lo, far + 0.05, 0.95, hi, PLANK);
                }
            }
        }
        // a bench on the porch, at the end farther from the door
        let spot = if door_at - a > c - door_at {
            a + 1.0
        } else {
            c - 1.0
        };
        let near = face + out * 0.8;
        if along_x {
            b.cbox(spot, near, 1.4, 0.5, 0.0, 0.45, PLANK);
        } else {
            b.cbox(near, spot, 0.5, 1.4, 0.0, 0.45, PLANK);
        }
    }
    roof(b, s, top);
    furnish(b, s, rng);
}

/// The roof's shape on top of the slab the building already has at `top`.
fn roof(b: &mut MapBuilder, s: &Spec, top: f32) {
    let [x0, z0, x1, z1] = s.rect;
    let st = s.style;
    let y = top + 0.35;
    if s.false_front && matches!(s.roof, Roof::Flat { .. }) {
        let (along_x, face, out, a, c) = wall(s.rect, s.front);
        let (p0, p1) = if out > 0.0 {
            (face - 0.3, face)
        } else {
            (face, face + 0.3)
        };
        let col = shade(st.wall, 1.04);
        if along_x {
            b.block(a, y, p0, c, y + 1.7, p1, col);
            b.push_detail(
                a - 0.1,
                y + 1.7,
                p0 - 0.1,
                c + 0.1,
                y + 1.9,
                p1 + 0.1,
                st.trim,
            );
        } else {
            b.block(p0, y, a, p1, y + 1.7, c, col);
            b.push_detail(
                p0 - 0.1,
                y + 1.7,
                a - 0.1,
                p1 + 0.1,
                y + 1.9,
                c + 0.1,
                st.trim,
            );
        }
    }
    match s.roof {
        Roof::Flat { parapet } => {
            if s.floors == 1 && parapet > 0.0 {
                let t = 0.3;
                let c = shade(st.wall, 0.95);
                b.block(x0, y, z0, x1, y + parapet, z0 + t, c);
                b.block(x0, y, z1 - t, x1, y + parapet, z1, c);
                b.block(x0, y, z0 + t, x0 + t, y + parapet, z1 - t, c);
                b.block(x1 - t, y, z0 + t, x1, y + parapet, z1 - t, c);
                // a vent so the roof is not a sheet
                b.cbox(
                    (x0 + x1) / 2.0 + (x1 - x0) * 0.22,
                    (z0 + z1) / 2.0,
                    1.2,
                    1.0,
                    y,
                    0.8,
                    shade(c, 0.85),
                );
            }
        }
        Roof::Gable { ridge_x, rise } => {
            let layers = 3;
            let wid = if ridge_x { z1 - z0 } else { x1 - x0 };
            let (cx, cz) = ((x0 + x1) / 2.0, (z0 + z1) / 2.0);
            for k in 1..=layers {
                let f = k as f32 / (layers + 1) as f32;
                let half = wid / 2.0 * (1.0 - f) + 0.2;
                let yy = y + rise * (k as f32 - 1.0) / layers as f32;
                let col = shade(st.roof, 1.0 - 0.05 * k as f32);
                if ridge_x {
                    b.block(
                        x0 - 0.3,
                        yy,
                        cz - half,
                        x1 + 0.3,
                        yy + rise / layers as f32,
                        cz + half,
                        col,
                    );
                } else {
                    b.block(
                        cx - half,
                        yy,
                        z0 - 0.3,
                        cx + half,
                        yy + rise / layers as f32,
                        z1 + 0.3,
                        col,
                    );
                }
            }
        }
        Roof::Vault { ridge_x, rise } => {
            let layers = 5;
            let wid = if ridge_x { z1 - z0 } else { x1 - x0 };
            let (cx, cz) = ((x0 + x1) / 2.0, (z0 + z1) / 2.0);
            for k in 0..layers {
                // an arch in steps: the sides low, the middle high
                let f = k as f32 / layers as f32;
                let half = wid / 2.0 * (1.0 - f * f);
                let yy = y + rise * f;
                let col = shade(st.roof, 1.0 + 0.03 * k as f32);
                let hh = rise / layers as f32 + 0.05;
                if ridge_x {
                    b.block(x0, yy, cz - half, x1, yy + hh, cz + half, col);
                } else {
                    b.block(cx - half, yy, z0, cx + half, yy + hh, z1, col);
                }
            }
            // ribs along the arch
            let len = if ridge_x { x1 - x0 } else { z1 - z0 };
            let n = (len / 2.5) as i32;
            for k in 0..=n {
                let t = k as f32 / n.max(1) as f32;
                if ridge_x {
                    let x = x0 + (x1 - x0) * t;
                    b.push_detail(
                        x - 0.06,
                        y,
                        z0 - 0.1,
                        x + 0.06,
                        y + 0.3,
                        z1 + 0.1,
                        shade(st.trim, 0.9),
                    );
                } else {
                    let z = z0 + (z1 - z0) * t;
                    b.push_detail(
                        x0 - 0.1,
                        y,
                        z - 0.06,
                        x1 + 0.1,
                        y + 0.3,
                        z + 0.06,
                        shade(st.trim, 0.9),
                    );
                }
            }
        }
    }
}

// ------------------------------------------------------------------ the inside

/// The ground floor's interior bounds (inside the walls).
fn inside(s: &Spec) -> Rect {
    let [x0, z0, x1, z1] = s.rect;
    Rect {
        x0: x0 + 0.35,
        z0: z0 + 0.35,
        x1: x1 - 0.35,
        z1: z1 - 0.35,
    }
}

/// Where the stairs and the doorways of the ground floor leave the floor free.
fn keep_out(s: &Spec) -> Vec<Rect> {
    let [x0, z0, x1, z1] = s.rect;
    let mut keep = Vec::new();
    if s.floors > 1 {
        // (the same figures as `MapBuilder::tower`: a flight up the west wall, ending 1 m
        // short of the south wall)
        let steps = (s.storey / 0.34).round().max(1.0);
        let len = steps * 0.62;
        keep.push(Rect {
            x0,
            z0: z1 - 0.3 - 1.0 - len - 0.6,
            x1: x0 + 0.3 + 2.4 + 0.5,
            z1,
        });
    }
    // the entrances (front, and the back door if any), a doorway's width and 2 m deep
    let (along_x, _, _, fa, fb) = wall(s.rect, s.front);
    let door_at = (fa + fb) / 2.0 + s.door_at;
    let w = if s.style.kind == Kind::Metal {
        3.2
    } else {
        1.4
    };
    for (at, front_door) in [(door_at, true), ((fa + fb) / 2.0 - s.door_at * 0.6, false)] {
        if !front_door && !s.has_back_door() {
            continue;
        }
        let toward_max = matches!(s.front, Side::MinZ | Side::MinX) == front_door;
        let r = match (along_x, toward_max) {
            (true, true) => Rect {
                x0: at - w,
                z0,
                x1: at + w,
                z1: z0 + 2.0,
            },
            (true, false) => Rect {
                x0: at - w,
                z0: z1 - 2.0,
                x1: at + w,
                z1,
            },
            (false, true) => Rect {
                x0,
                z0: at - w,
                x1: x0 + 2.0,
                z1: at + w,
            },
            (false, false) => Rect {
                x0: x1 - 2.0,
                z0: at - w,
                x1,
                z1: at + w,
            },
        };
        keep.push(r);
    }
    keep
}

/// A piece of furniture: size (w along x, d along z), height, colour.
#[derive(Clone, Copy)]
struct Piece {
    w: f32,
    d: f32,
    h: f32,
    c: [u8; 3],
    /// Loot on top.
    loot: bool,
}

fn piece(w: f32, d: f32, h: f32, c: [u8; 3], loot: bool) -> Piece {
    Piece { w, d, h, c, loot }
}

fn crate_colour() -> [u8; 3] {
    crate::map::pal::CRATE
}

/// The things in a room of the role.
fn things(role: Role, rng: &mut Rng) -> Vec<Piece> {
    let bar = [96, 70, 50];
    let cloth = [150, 70, 54];
    let barrel = [150, 90, 56];
    let iron = [70, 70, 76];
    match role {
        Role::Bar => {
            let mut v = vec![piece(5.0, 0.8, 1.1, bar, true)];
            for _ in 0..3 {
                v.push(piece(1.1, 1.1, 0.8, PLANK, true));
            }
            v.push(piece(0.65, 0.65, 1.0, barrel, false));
            v.push(piece(0.65, 0.65, 1.0, barrel, false));
            v
        }
        Role::Shop => vec![
            piece(3.0, 0.8, 1.1, bar, true),
            piece(2.2, 0.5, 1.9, PLANK, true),
            piece(2.2, 0.5, 1.9, PLANK, true),
            piece(1.2, 1.2, 1.2, crate_colour(), false),
            piece(1.2, 1.2, 1.2, crate_colour(), true),
        ],
        Role::Living => vec![
            piece(2.0, 0.9, 0.55, cloth, false),
            piece(1.2, 0.8, 0.75, PLANK, true),
            piece(0.9, 0.5, 0.6, bar, true),
            piece(0.7, 0.7, 1.1, iron, false),
        ],
        Role::Storage => {
            let mut v = vec![
                piece(1.2, 1.2, 1.2, crate_colour(), true),
                piece(1.2, 1.2, 2.4, crate_colour(), false),
                piece(0.65, 0.65, 1.0, barrel, false),
                piece(2.0, 0.5, 1.9, PLANK, true),
            ];
            if rng.chance(0.6) {
                v.push(piece(1.2, 1.2, 1.2, crate_colour(), true));
            }
            v
        }
        Role::Office => vec![
            piece(1.7, 0.8, 0.8, bar, true),
            piece(0.9, 0.5, 1.9, PLANK, true),
            piece(0.8, 0.8, 1.2, iron, true),
        ],
        Role::Cell => vec![
            piece(1.8, 0.5, 0.45, PLANK, false),
            piece(0.4, 0.4, 0.4, [90, 90, 96], false),
        ],
        Role::Hall => vec![
            piece(2.2, 0.5, 0.45, PLANK, false),
            piece(2.2, 0.5, 0.45, PLANK, false),
            piece(0.7, 0.7, 1.1, iron, false),
            piece(1.2, 1.2, 1.2, crate_colour(), true),
        ],
    }
}

/// Puts the role's things into `room` along its walls, clear of `keep` and of one another
/// (a walkway of half a metre between them); loot on the ones that carry it.
fn fill(b: &mut MapBuilder, room: Rect, role: Role, keep: &[Rect], rng: &mut Rng) {
    let mut put: Vec<Rect> = Vec::new();
    for p in things(role, rng) {
        // a few tries along the walls, from a random start
        let tries = 40;
        let start = rng.below(tries);
        for k in 0..tries {
            let t = (start + k) % tries;
            let f = t as f32 / tries as f32;
            let (w, d) = if f < 0.25 || (0.5..0.75).contains(&f) {
                (p.w, p.d)
            } else {
                (p.d, p.w)
            };
            let (rw, rd) = (room.x1 - room.x0, room.z1 - room.z0);
            let g = (f * 4.0).fract();
            // a point round the room's edge
            let (cx, cz) = match (f * 4.0) as i32 {
                0 => (room.x0 + w / 2.0 + g * (rw - w), room.z0 + d / 2.0),
                1 => (room.x1 - w / 2.0, room.z0 + d / 2.0 + g * (rd - d)),
                2 => (room.x1 - w / 2.0 - g * (rw - w), room.z1 - d / 2.0),
                _ => (room.x0 + w / 2.0, room.z1 - d / 2.0 - g * (rd - d)),
            };
            let r = Rect {
                x0: cx - w / 2.0,
                z0: cz - d / 2.0,
                x1: cx + w / 2.0,
                z1: cz + d / 2.0,
            };
            if !room.holds(&r)
                || keep.iter().any(|k| r.hits(k))
                || put.iter().any(|o| r.grow(0.5).hits(o))
            {
                continue;
            }
            b.cbox(cx, cz, w, d, 0.0, p.h, p.c);
            if p.loot {
                b.loot.push(vec3(cx, p.h + 0.05, cz));
            }
            put.push(r);
            break;
        }
    }
    // something on the floor too
    let (cx, cz) = ((room.x0 + room.x1) / 2.0, (room.z0 + room.z1) / 2.0);
    let spot = Rect {
        x0: cx - 0.8,
        z0: cz - 0.8,
        x1: cx + 0.8,
        z1: cz + 0.8,
    };
    if !keep.iter().any(|k| k.hits(&spot)) && !put.iter().any(|o| o.hits(&spot)) {
        b.loot.push(vec3(cx, 0.3, cz));
    }
}

/// The ground floor's inside: one room with things, or rooms front to back.
fn furnish(b: &mut MapBuilder, s: &Spec, rng: &mut Rng) {
    let room = inside(s);
    let mut keep = keep_out(s);
    match s.interior {
        Interior::Empty => {}
        Interior::Room(role) => fill(b, room, role, &keep, rng),
        Interior::Rooms(roles) => {
            // the rooms are cut across the depth (front to back), partitions with a doorway
            // where the stairs do not run (the stair strip stays one open hall)
            let (along_x, _, out, ..) = wall(s.rect, s.front);
            let n = roles.len();
            let (a, c) = if along_x {
                (room.z0, room.z1)
            } else {
                (room.x0, room.x1)
            };
            let front_at_max = out > 0.0;
            let t = 0.2;
            let mut bounds: Vec<f32> = (0..=n)
                .map(|k| {
                    if front_at_max {
                        c - (c - a) * k as f32 / n as f32
                    } else {
                        a + (c - a) * k as f32 / n as f32
                    }
                })
                .collect();
            bounds[0] = if front_at_max { c } else { a };
            let strip = if s.floors > 1 { 2.9 } else { 0.0 };
            let door_pos = if along_x {
                (room.x0 + strip + room.x1) / 2.0
            } else {
                (room.z0 + strip + room.z1) / 2.0
            };
            // the doorways between the rooms stay clear on both sides
            for &at in &bounds[1..n] {
                keep.push(if along_x {
                    Rect {
                        x0: door_pos - 1.4,
                        z0: at - 1.6,
                        x1: door_pos + 1.4,
                        z1: at + 1.6,
                    }
                } else {
                    Rect {
                        x0: at - 1.6,
                        z0: door_pos - 1.4,
                        x1: at + 1.6,
                        z1: door_pos + 1.4,
                    }
                });
            }
            for k in 0..n {
                let (lo, hi) = (bounds[k].min(bounds[k + 1]), bounds[k].max(bounds[k + 1]));
                // (a wall's half thickness is left free on the sides that have one)
                let low_wall = if front_at_max { k + 1 < n } else { k > 0 };
                let high_wall = if front_at_max { k > 0 } else { k + 1 < n };
                let (lo, hi) = (
                    lo + if low_wall { t } else { 0.0 },
                    hi - if high_wall { t } else { 0.0 },
                );
                let mut r = room;
                if along_x {
                    r.z0 = lo;
                    r.z1 = hi;
                } else {
                    r.x0 = lo;
                    r.x1 = hi;
                }
                fill(b, r, roles[k], &keep, rng);
            }
            // the walls between them, with a doorway each (the stair strip on the west
            // stays open)
            for k in 1..n {
                let at = bounds[k];
                let (a0, a1) = if along_x {
                    (room.x0 + strip, room.x1)
                } else {
                    (room.z0 + strip, room.z1)
                };
                let ops = if roles[k] == Role::Cell || roles[k - 1] == Role::Cell {
                    // slatted bars: gaps of 0.5 m every metre, over a 0.35 m foot
                    let mut v = Vec::new();
                    let mut p = a0 + 0.6;
                    while p < a1 - 0.6 {
                        v.push(Opening {
                            at: p,
                            w: 0.5,
                            bottom: 0.35,
                            top: 2.4,
                        });
                        p += 1.0;
                    }
                    v.push(door(door_pos));
                    v
                } else {
                    vec![door(door_pos)]
                };
                let ops: Vec<Opening> = ops
                    .into_iter()
                    .filter(|o| o.at > a0 + 0.3 && o.at < a1 - 0.3)
                    .collect();
                let wall_c = shade(s.style.wall, 0.95);
                if along_x {
                    b.wall_x(a0, a1, at, 0.0, s.storey, t, &ops, wall_c);
                } else {
                    b.wall_z(a0, a1, at, 0.0, s.storey, t, &ops, wall_c);
                }
            }
        }
    }
}

// ------------------------------------------------------------------ the yard

/// A fence of planks along the longer side of `x0,z0..x1,z1` (a line): posts every 2.5 m
/// and two rails, bullets and sight go through, feet do not; with gaps (gates) of 2.4 m
/// at the given distances along it.
pub fn fence(b: &mut MapBuilder, x0: f32, z0: f32, x1: f32, z1: f32, gates: &[f32]) {
    let along_x = (x1 - x0).abs() >= (z1 - z0).abs();
    let (a, c) = if along_x { (x0, x1) } else { (z0, z1) };
    let line = if along_x {
        (z0 + z1) / 2.0
    } else {
        (x0 + x1) / 2.0
    };
    let mut pos = a;
    let gate = |p: f32| gates.iter().any(|g| (p - (a + g)).abs() < 1.2);
    while pos < c {
        let end = (pos + 2.5).min(c);
        if !gate((pos + end) / 2.0) {
            for (y0, y1) in [(0.3, 0.42), (0.75, 0.87)] {
                if along_x {
                    b.wood(pos, y0, line - 0.04, end, y1, line + 0.04, PLANK);
                } else {
                    b.wood(line - 0.04, y0, pos, line + 0.04, y1, end, PLANK);
                }
            }
        }
        if !gate(pos) {
            if along_x {
                b.cbox(pos, line, 0.14, 0.14, 0.0, 1.05, WOOD);
            } else {
                b.cbox(line, pos, 0.14, 0.14, 0.0, 1.05, WOOD);
            }
        }
        pos = end;
    }
}

/// A water trough (low cover) along x or z.
pub fn trough(b: &mut MapBuilder, x: f32, z: f32, along_x: bool) {
    let (w, d) = if along_x { (2.6, 0.7) } else { (0.7, 2.6) };
    b.cbox(x, z, w, d, 0.0, 0.7, WOOD);
    b.push_detail(
        x - w / 2.0 + 0.08,
        0.62,
        z - d / 2.0 + 0.08,
        x + w / 2.0 - 0.08,
        0.72,
        z + d / 2.0 - 0.08,
        [90, 130, 150],
    );
}

/// A hitching rail: two posts and a bar, `len` long.
pub fn hitch(b: &mut MapBuilder, x: f32, z: f32, along_x: bool, len: f32) {
    for k in [-0.5f32, 0.5] {
        let (px, pz) = if along_x {
            (x + k * len, z)
        } else {
            (x, z + k * len)
        };
        b.cbox(px, pz, 0.14, 0.14, 0.0, 1.3, WOOD);
    }
    if along_x {
        b.wood(
            x - len / 2.0,
            1.05,
            z - 0.05,
            x + len / 2.0,
            1.17,
            z + 0.05,
            WOOD,
        );
    } else {
        b.wood(
            x - 0.05,
            1.05,
            z - len / 2.0,
            x + 0.05,
            1.17,
            z + len / 2.0,
            WOOD,
        );
    }
}

/// A stone well with a roof on two posts.
pub fn well(b: &mut MapBuilder, x: f32, z: f32) {
    let stone = [168, 156, 140];
    b.cbox(x, z, 2.2, 2.2, 0.0, 0.95, stone);
    b.push_detail(x - 0.7, 0.9, z - 0.7, x + 0.7, 1.0, z + 0.7, [40, 60, 70]);
    for k in [-1.0f32, 1.0] {
        b.cbox(x + k * 0.95, z, 0.16, 0.16, 0.95, 2.0, WOOD);
    }
    b.block(x - 1.3, 2.95, z - 0.9, x + 1.3, 3.1, z + 0.9, [120, 92, 70]);
}

/// A one-man shed (an outhouse, a tool shed): a door and no windows.
pub fn shed(b: &mut MapBuilder, x: f32, z: f32, front: Side, style: Style) {
    let r = [x - 0.9, z - 0.9, x + 0.9, z + 0.9];
    let (_, _, _, fa, fb) = wall(r, front);
    let ops = [(front, door((fa + fb) / 2.0))];
    b.building(
        r[0],
        r[1],
        r[2],
        r[3],
        0.0,
        2.3,
        &ops,
        style.wall,
        Some(style.roof),
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::map::{Map, MapBuilder};
    use crate::physics::{fits, Stance, World};
    use glam::{vec2, Vec3};

    fn world_of(b: MapBuilder) -> (Map, World) {
        let mut map = crate::maps::test_yard();
        map.boxes = b.boxes;
        map.doors = b.doors;
        map.ladders = b.ladders;
        map.loot = b.loot;
        map.min = vec2(-100.0, -100.0);
        map.max = vec2(100.0, 100.0);
        let mut w = World::from_map(&map);
        // (the doors open, as somebody going through has them)
        for k in 0..map.doors.len() {
            w.set_door(k, true);
        }
        (map, w)
    }

    fn lot(style: Style, front: Side, floors: u32, interior: Interior) -> (MapBuilder, Spec) {
        let mut b = MapBuilder::new();
        b.make_doors = true;
        b.ground_and_bounds(
            vec2(-100.0, -100.0),
            vec2(100.0, 100.0),
            [200, 190, 150],
            [90, 90, 90],
            4.0,
        );
        let mut s = Spec::plain([-8.0, -6.0, 6.0, 6.0], front, style);
        s.floors = floors;
        s.interior = interior;
        s.back_door = true;
        s.porch = Some(Porch {
            depth: 2.2,
            roofed: true,
            rail: true,
        });
        s.sign = true;
        (b, s)
    }

    /// A body walks in at the front door and out at the back, whatever the style and the
    /// furniture: nothing stands in the way of a doorway.
    #[test]
    fn every_style_can_be_walked_into_and_through() {
        let mut rng = Rng::new(7);
        for kind in [Kind::Adobe, Kind::Frame, Kind::Metal, Kind::Concrete] {
            for (floors, interior) in [
                (1, Interior::Room(Role::Living)),
                (1, Interior::Rooms(&[Role::Shop, Role::Storage])),
                (2, Interior::Rooms(&[Role::Bar, Role::Storage])),
            ] {
                for front in [Side::MaxZ, Side::MinZ, Side::MaxX, Side::MinX] {
                    // (a storeyed building's stairs take its west wall)
                    if floors > 1 && front == Side::MinX {
                        continue;
                    }
                    let (mut b, mut s) = lot(Style::pick(kind, 1), front, floors, interior);
                    if matches!(front, Side::MaxX | Side::MinX) {
                        s.rect = [-6.0, -6.0, 6.0, 8.0];
                    }
                    build(&mut b, &s, &mut rng);
                    let boxes = b.boxes.len();
                    assert!(boxes < 330, "{kind:?} {floors} {front:?}: {boxes} boxes");
                    let (_, w) = world_of(b);
                    let (along_x, face, out, fa, fb) = wall(s.rect, front);
                    let at = (fa + fb) / 2.0 + s.door_at;
                    let at_back = (fa + fb) / 2.0 - s.door_at * 0.6;
                    let (_, bface, bout, ..) = wall(s.rect, opposite(front));
                    let pt = |across: f32, along: f32| -> Vec3 {
                        let (x, z) = if along_x {
                            (along, across)
                        } else {
                            (across, along)
                        };
                        let y = w.floor_below(vec3(x, 1.5, z), 3.0).unwrap_or(0.0);
                        vec3(x, y + 0.02, z)
                    };
                    for d in [1.0f32, 0.3, -0.15, -0.5, -1.5, -2.5] {
                        assert!(
                            fits(&w, pt(face + out * d, at), Stance::Stand),
                            "{kind:?} {floors} {front:?}: blocked {d} m from the front door"
                        );
                    }
                    if s.has_back_door() {
                        for d in [-2.5f32, -1.5, -0.5, 0.3, 1.0] {
                            assert!(
                                fits(&w, pt(bface + bout * d, at_back), Stance::Stand),
                                "{kind:?} {floors} {front:?}: blocked {d} m from the back door"
                            );
                        }
                    }
                }
            }
        }
    }

    /// Nothing the kit puts down overlaps the stairs of a storeyed building.
    #[test]
    fn furniture_keeps_off_the_stairs() {
        let mut rng = Rng::new(11);
        let (mut b, mut s) = lot(
            Style::pick(Kind::Frame, 0),
            Side::MaxZ,
            2,
            Interior::Rooms(&[Role::Bar, Role::Storage]),
        );
        s.porch = None;
        let before = b.boxes.len();
        build(&mut b, &s, &mut rng);
        let stairs = keep_out(&s)[0];
        for bx in &b.boxes[before..] {
            let inside_walls = bx.min.x > s.rect[0] + 0.3
                && bx.max.x < s.rect[2] - 0.3
                && bx.min.z > s.rect[1] + 0.3
                && bx.max.z < s.rect[3] - 0.3;
            let wide = bx.max.x - bx.min.x;
            // (furniture: solid, low, standing on the floor; the steps are 2.2 m wide)
            if bx.solid
                && inside_walls
                && bx.max.y < 2.5
                && bx.min.y < 0.1
                && bx.max.y - bx.min.y > 0.3
                && wide < 5.5
                && !(2.1..2.3).contains(&wide)
            {
                let r = Rect {
                    x0: bx.min.x,
                    z0: bx.min.z,
                    x1: bx.max.x,
                    z1: bx.max.z,
                };
                assert!(!r.hits(&stairs), "a box in the stairs at {:?}", bx.min);
            }
        }
    }

    /// The kit's building costs a few hundred boxes, not thousands.
    #[test]
    fn a_building_is_cheap() {
        let mut rng = Rng::new(3);
        let (mut b, s) = lot(
            Style::pick(Kind::Frame, 2),
            Side::MaxZ,
            2,
            Interior::Rooms(&[Role::Bar, Role::Storage]),
        );
        build(&mut b, &s, &mut rng);
        assert!(b.boxes.len() < 330, "{}", b.boxes.len());
        assert!(!b.loot.is_empty());
    }
}
