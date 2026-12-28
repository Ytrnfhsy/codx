//! The canyon's cover layer: something to hide behind every so often, laid in the gaps the
//! relief (`maps_canyon_relief`) and the places leave. Not random scatter: a planner walks
//! the area's candidate spots in a shuffled order and keeps a spot only where nothing to
//! hide behind (a steep face, a box that is cover by the rules of `toon_shared::cover`) is
//! nearer than `GAP`, then picks what to put there by what the ground allows (a flat spot
//! takes a ruin, a shack or a wreck; any takes an outcrop or boulders). Power poles along
//! the tracks are landmarks, and cracks in the clay are decals.

use crate::kit::{self, Interior, Kind, Role, Spec, Style};
use crate::map::{pal, shade, window, MapBuilder, Side};
use crate::maps_canyon_sites::{self as sites, ROCK};
use crate::rng::Rng;
use crate::terrain::{paint, Heightmap};
use glam::{vec2, vec3, Vec2};

/// The farthest apart two pieces of cover are laid (m).
const GAP: f32 = 22.0;
const ADOBE: [u8; 3] = [206, 168, 120];
const RUST: [u8; 3] = [140, 84, 56];

/// What the layer needs to know about the map.
pub struct Site<'a> {
    pub m: &'a Heightmap,
    /// The area to fill (x0, z0, x1, z1).
    pub area: [f32; 4],
    /// How far a point is from what must stay clear (negative inside): roads, rails,
    /// pads, mesas.
    pub infra: &'a dyn Fn(Vec2) -> f32,
    /// The paint the relief gives a point (clay for the cracks).
    pub ground: &'a dyn Fn(Vec2) -> u8,
    /// Lines the power poles follow.
    pub poles: &'a [&'a [(f32, f32)]],
}

/// A cluster of two or three blocks of rock, L-shaped, sunk in the ground.
fn outcrop(b: &mut MapBuilder, p: Vec2, rng: &mut Rng) {
    let along_x = rng.chance(0.5);
    let (w, d) = (rng.range(2.8, 4.4), rng.range(1.5, 2.3));
    let h = rng.range(1.8, 2.6);
    let c = shade(ROCK, rng.range(0.9, 1.12));
    let (w, d) = if along_x { (w, d) } else { (d, w) };
    b.block(
        p.x - w / 2.0,
        -1.4,
        p.y - d / 2.0,
        p.x + w / 2.0,
        h,
        p.y + d / 2.0,
        c,
    );
    // a second block across one end (an L), a third low one on the other side
    let s = if rng.chance(0.5) { 1.0 } else { -1.0 };
    let (w2, d2) = (rng.range(1.6, 2.4), rng.range(2.4, 3.6));
    let (w2, d2) = if along_x { (w2, d2) } else { (d2, w2) };
    let (ox, oz) = if along_x {
        (s * (w / 2.0 - w2 / 2.0), s * (d / 2.0 + d2 / 2.0 - 0.3))
    } else {
        (s * (w / 2.0 + w2 / 2.0 - 0.3), s * (d / 2.0 - d2 / 2.0))
    };
    b.block(
        p.x + ox - w2 / 2.0,
        -1.4,
        p.y + oz - d2 / 2.0,
        p.x + ox + w2 / 2.0,
        h * rng.range(0.6, 0.9),
        p.y + oz + d2 / 2.0,
        shade(c, 0.94),
    );
    if rng.chance(0.55) {
        let (w3, d3) = (rng.range(1.2, 1.8), rng.range(1.2, 1.8));
        let (qx, qz) = if along_x {
            (-s * (w / 2.0 + 0.4), -s * 0.3)
        } else {
            (-s * 0.3, -s * (d / 2.0 + 0.4))
        };
        b.block(
            p.x + qx - w3 / 2.0,
            -1.0,
            p.y + qz - d3 / 2.0,
            p.x + qx + w3 / 2.0,
            rng.range(1.0, 1.4),
            p.y + qz + d3 / 2.0,
            shade(c, 1.06),
        );
    }
}

/// Two or three boulders lying together.
fn boulders(b: &mut MapBuilder, p: Vec2, rng: &mut Rng) {
    for _ in 0..rng.range(2.0, 3.99) as usize {
        let (dx, dz) = (rng.range(-3.0, 3.0), rng.range(-3.0, 3.0));
        sites::boulder(b, p.x + dx, p.y + dz, rng.range(1.8, 3.4), rng);
    }
}

/// The walls of a house that lost its roof: one long wall with a window, a short broken
/// one, and rubble.
fn ruin(b: &mut MapBuilder, p: Vec2, rng: &mut Rng) {
    let len = rng.range(5.0, 7.0);
    let s = if rng.chance(0.5) { 1.0 } else { -1.0 };
    let t = 0.45;
    let (x0, x1) = (p.x - len / 2.0, p.x + len / 2.0);
    let col = shade(ADOBE, rng.range(0.88, 1.05));
    b.block(
        x0 - 0.1,
        -1.0,
        p.y - 0.4,
        x1 + 0.1,
        0.1,
        p.y + 0.4,
        shade(col, 0.7),
    );
    b.wall_x(x0, x1, p.y, 0.0, 2.4, t, &[window(p.x + s * 1.2)], col);
    // the short wall at one end, broken lower
    let z1 = p.y + s * rng.range(3.4, 4.6);
    let wx = if s > 0.0 { x0 } else { x1 };
    b.block(
        wx - 0.1,
        -1.0,
        p.y.min(z1),
        wx + 0.1,
        0.1,
        p.y.max(z1),
        shade(col, 0.7),
    );
    b.wall_z(
        p.y.min(z1),
        p.y.max(z1),
        wx,
        0.0,
        1.7,
        t,
        &[],
        shade(col, 0.96),
    );
    // rubble inside, a beam fallen across
    b.cbox(p.x, p.y + s * 1.8, 1.4, 1.1, 0.0, 0.6, shade(col, 0.8));
    b.wood(
        p.x - 1.4,
        0.55,
        p.y + s * 2.6,
        p.x + 1.6,
        0.7,
        p.y + s * 2.8,
        [112, 80, 54],
    );
    b.loot.push(vec3(p.x - 1.8, 0.3, p.y + s * 1.2));
}

/// A rusted car, a ruined truck: a body on its axles and a cab.
fn wreck(b: &mut MapBuilder, p: Vec2, rng: &mut Rng) {
    let along_x = rng.chance(0.5);
    let (l, wd) = (rng.range(4.2, 5.4), 1.9);
    let (w, d) = if along_x { (l, wd) } else { (wd, l) };
    let c = shade(RUST, rng.range(0.8, 1.15));
    b.cbox(p.x, p.y, w, d, 0.35, 1.0, c);
    let (cw, cd) = if along_x {
        (l * 0.45, 1.7)
    } else {
        (1.7, l * 0.45)
    };
    let (ox, oz) = if along_x {
        (-l * 0.1, 0.0)
    } else {
        (0.0, -l * 0.1)
    };
    b.cbox(p.x + ox, p.y + oz, cw, cd, 1.35, 0.8, shade(c, 0.9));
    for (sx, sz) in [(-0.34f32, -1.0f32), (0.34, -1.0), (-0.34, 1.0), (0.34, 1.0)] {
        let (wx, wz) = if along_x {
            (sx * l, sz * (wd / 2.0 - 0.05))
        } else {
            (sz * (wd / 2.0 - 0.05), sx * l)
        };
        b.cbox(p.x + wx, p.y + wz, 0.9, 0.9, 0.0, 0.7, pal::DARK);
    }
    // (on the body, past the cab)
    let (lx, lz) = if along_x {
        (l * 0.32, 0.0)
    } else {
        (0.0, l * 0.32)
    };
    b.loot.push(vec3(p.x + lx, 1.4, p.y + lz));
}

/// Crates and barrels dumped together (the crates stacked).
fn dump(b: &mut MapBuilder, p: Vec2, rng: &mut Rng) {
    let c = pal::CRATE;
    b.cbox(p.x, p.y, 1.3, 1.3, -0.3, 1.5, c);
    b.cbox(p.x + 1.4, p.y + 0.2, 1.3, 1.3, -0.3, 1.5, shade(c, 0.9));
    b.cbox(p.x + 0.6, p.y + 0.1, 1.2, 1.2, 1.2, 1.1, shade(c, 1.05));
    b.barrel(p.x - 1.2, p.y + 0.9, pal::RUST);
    if rng.chance(0.6) {
        b.barrel(p.x - 1.6, p.y - 0.2, pal::RUST);
    }
    b.loot.push(vec3(p.x + 0.6, 2.35, p.y + 0.1));
}

/// A shack with a door and a room to walk into.
fn shack(b: &mut MapBuilder, p: Vec2, rng: &mut Rng) {
    let front = [Side::MaxZ, Side::MinZ, Side::MaxX, Side::MinX][rng.below(4)];
    let (w, d) = (rng.range(5.0, 6.5), rng.range(4.2, 5.2));
    let (w, d) = if matches!(front, Side::MaxX | Side::MinX) {
        (d, w)
    } else {
        (w, d)
    };
    let mut s = Spec::plain(
        [p.x - w / 2.0, p.y - d / 2.0, p.x + w / 2.0, p.y + d / 2.0],
        front,
        Style::pick(
            if rng.chance(0.5) {
                Kind::Adobe
            } else {
                Kind::Frame
            },
            rng.below(6),
        ),
    );
    s.interior = Interior::Room(Role::Storage);
    kit::build(b, &s, rng);
}

/// A pole of the line: a timber, a crossarm.
fn pole(b: &mut MapBuilder, p: Vec2) {
    b.cbox(p.x, p.y, 0.34, 0.34, -0.6, 9.2, [96, 74, 56]);
    b.push_detail(
        p.x - 1.2,
        8.2,
        p.y - 0.08,
        p.x + 1.2,
        8.4,
        p.y + 0.08,
        [96, 74, 56],
    );
}

/// Lays the layer: returns how many pieces of cover it placed.
pub fn lay(b: &mut MapBuilder, site: &Site, rng: &mut Rng) -> usize {
    let m = site.m;
    let a = site.area;
    // the cover that is there already: steep ground, and boxes that the rules of
    // `toon_shared::cover` count (here, the ones at least 1.2 m across and 1 m tall)
    let mut seeds: Vec<Vec2> = Vec::new();
    let mut z = a[1];
    while z < a[3] {
        let mut x = a[0];
        while x < a[2] {
            if m.slope(x, z) > 0.9 {
                seeds.push(vec2(x, z));
            }
            x += 4.0;
        }
        z += 4.0;
    }
    for bx in b.boxes.iter().filter(|bx| bx.solid) {
        let (cx, cz) = ((bx.min.x + bx.max.x) / 2.0, (bx.min.z + bx.max.z) / 2.0);
        if cx > a[0] - GAP
            && cx < a[2] + GAP
            && cz > a[1] - GAP
            && cz < a[3] + GAP
            && (bx.max.x - bx.min.x).max(bx.max.z - bx.min.z) >= 1.2
            && bx.max.y - m.height(cx, cz).max(bx.min.y) >= 1.0
            && bx.max.y - bx.min.y < 40.0
        {
            seeds.push(vec2(cx, cz));
        }
    }
    // power poles along the tracks (landmarks, thin: not cover)
    for line in site.poles {
        let mut carry = 0.0;
        for w in line.windows(2) {
            let (p0, p1) = (vec2(w[0].0, w[0].1), vec2(w[1].0, w[1].1));
            let len = p0.distance(p1);
            let dir = (p1 - p0) / len;
            let side = vec2(-dir.y, dir.x) * 6.5;
            let mut at = carry;
            while at < len {
                let q = p0 + dir * at + side;
                if (site.infra)(q) > 0.0 && m.slope(q.x, q.y) < 0.4 {
                    b.lift(m.height(q.x, q.y), |b| pole(b, q));
                }
                at += 48.0;
            }
            carry = at - len;
        }
    }
    // cracks in the clay: thin dark decals in short L and T shapes
    let crack = [150, 118, 92];
    let mut z = a[1];
    while z < a[3] {
        let mut x = a[0];
        while x < a[2] {
            let q = vec2(x + rng.range(-6.0, 6.0), z + rng.range(-6.0, 6.0));
            if (site.ground)(q) == paint::CLAY && m.slope(q.x, q.y) < 0.05 && rng.chance(0.5) {
                let y = m.height(q.x, q.y);
                b.lift(y, |b| {
                    let (l1, l2) = (rng.range(2.0, 4.0), rng.range(1.5, 3.0));
                    b.decal(
                        q.x - l1 / 2.0,
                        q.y - 0.05,
                        q.x + l1 / 2.0,
                        q.y + 0.05,
                        0.015,
                        crack,
                    );
                    b.decal(q.x + 0.3, q.y, q.x + 0.4, q.y + l2, 0.015, crack);
                    b.decal(
                        q.x - l1 / 2.0,
                        q.y - l2 * 0.6,
                        q.x - l1 / 2.0 + 0.1,
                        q.y,
                        0.015,
                        crack,
                    );
                });
            }
            x += 17.0;
        }
        z += 17.0;
    }
    // the planner: candidate spots on a jittered grid, in a shuffled order
    let mut spots: Vec<Vec2> = Vec::new();
    let mut z = a[1];
    while z < a[3] {
        let mut x = a[0];
        while x < a[2] {
            spots.push(vec2(x + rng.range(-6.0, 6.0), z + rng.range(-6.0, 6.0)));
            x += 12.0;
        }
        z += 12.0;
    }
    for k in (1..spots.len()).rev() {
        spots.swap(k, rng.below(k + 1));
    }
    // (a bucket grid of the seeds, to ask "is cover near?" quickly)
    let near = |seeds: &[Vec2], p: Vec2| seeds.iter().any(|s| s.distance_squared(p) < GAP * GAP);
    let mut placed = 0;
    for p in spots {
        if !(p.x > a[0] && p.x < a[2] && p.y > a[1] && p.y < a[3])
            || (site.infra)(p) < 2.0
            || m.height(p.x, p.y) < m.water + 1.5
            || m.slope(p.x, p.y) > 0.22
            || near(&seeds, p)
        {
            continue;
        }
        let flat = m.slope(p.x, p.y) < 0.1
            && [(-4.0, 0.0), (4.0, 0.0), (0.0, -4.0), (0.0, 4.0)]
                .iter()
                .all(|(dx, dz)| (m.height(p.x + dx, p.y + dz) - m.height(p.x, p.y)).abs() < 0.5);
        let roll = rng.f32();
        let y = m.height(p.x, p.y);
        let loot_from = b.loot.len();
        b.lift(y, |b| {
            if flat && roll < 0.07 {
                shack(b, p, rng);
            } else if flat && roll < 0.2 {
                ruin(b, p, rng);
            } else if flat && roll < 0.3 {
                wreck(b, p, rng);
            } else if roll < 0.38 {
                dump(b, p, rng);
            } else if roll < 0.55 {
                boulders(b, p, rng);
            } else {
                outcrop(b, p, rng);
            }
        });
        // (what lies on the ground lies on the ground there, not where the spot's centre is)
        for l in &mut b.loot[loot_from..] {
            if l.y - y < 0.6 {
                l.y = m.height(l.x, l.z) + 0.3;
            }
        }
        seeds.push(p);
        placed += 1;
    }
    placed
}
