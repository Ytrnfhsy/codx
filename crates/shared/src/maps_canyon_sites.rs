//! The canyon's places built for real (docs/maps/canyon.md §3), step 2a: the north and the
//! middle. Each builds in its levelled pad's own frame (`MapBuilder::lift` raises it onto
//! the pad, y = 0 is the pad) and leaves its loot on its floors. The parts that cut into
//! the rock (the mine's adits, the ways up the great mesa) are `maps_canyon`'s.

use crate::map::{door, pal, shade, wide_door, window, MapBuilder, Opening, Side};
use crate::maps_island_sites::Lot;
use crate::props::Tower;
use crate::rng::Rng;
use glam::vec3;

const PLANK: [u8; 3] = [168, 122, 80];
const PLANK_DARK: [u8; 3] = [112, 80, 54];
const CACTUS: [u8; 3] = [86, 140, 82];
const SAGE: [u8; 3] = [150, 150, 104];
/// The red sandstone of the canyon's walls.
pub const ROCK: [u8; 3] = [178, 112, 80];
const TIN: [u8; 3] = [176, 180, 178];
const WESTERN: [[u8; 3]; 6] = [
    [196, 150, 104],
    [214, 186, 140],
    [170, 110, 82],
    [208, 196, 168],
    [150, 160, 150],
    [200, 132, 96],
];
const ROOFS: [[u8; 3]; 3] = [[120, 92, 70], [140, 140, 136], [150, 84, 60]];

/// A big opening: a hangar's or a depot's gate.
fn gate(at: f32, w: f32, top: f32) -> Opening {
    Opening {
        at,
        w,
        bottom: 0.0,
        top,
    }
}

// ------------------------------------------------------------------ desert props

/// A saguaro `s` tall-ish: a trunk and an arm or two.
pub fn cactus(b: &mut MapBuilder, x: f32, z: f32, s: f32, rng: &mut Rng) {
    let t = 0.45 * s;
    b.cbox(x, z, t, t, -0.2, 3.4 * s + 0.2, CACTUS);
    for side in [-1.0f32, 1.0] {
        if rng.chance(0.7) {
            let y = rng.range(1.2, 2.0) * s;
            let (ax, az) = if rng.chance(0.5) {
                (side, 0.0)
            } else {
                (0.0, side)
            };
            let (cx, cz) = (x + ax * 0.6 * s, z + az * 0.6 * s);
            b.cbox(
                x + ax * 0.35 * s,
                z + az * 0.35 * s,
                t * 0.8,
                t * 0.8,
                y,
                t * 0.8,
                CACTUS,
            );
            b.cbox(cx, cz, t * 0.75, t * 0.75, y, 1.1 * s, shade(CACTUS, 1.06));
        }
    }
}

/// A dry bush: eyes stop on it, bullets and feet pass.
pub fn bush(b: &mut MapBuilder, x: f32, z: f32, s: f32) {
    b.cloth(
        x - 0.7 * s,
        0.0,
        z - 0.6 * s,
        x + 0.7 * s,
        0.8 * s,
        z + 0.6 * s,
        SAGE,
    );
}

/// A boulder of the canyon's rock, `s` across, half buried.
pub fn boulder(b: &mut MapBuilder, x: f32, z: f32, s: f32, rng: &mut Rng) {
    b.cbox(x, z, s, s * rng.range(0.7, 1.0), -0.4, 0.55 * s + 0.4, ROCK);
    b.cbox(
        x + rng.range(-0.2, 0.2) * s,
        z + rng.range(-0.2, 0.2) * s,
        s * 0.6,
        s * 0.55,
        0.55 * s,
        0.3 * s,
        shade(ROCK, 1.08),
    );
}

/// A wind pump: four legs, the wheel turned to the west, a tank beside it.
pub fn windmill(b: &mut MapBuilder, x: f32, z: f32) {
    let top = 9.0;
    for (dx, dz) in [(-1.1, -1.1), (1.1, -1.1), (-1.1, 1.1), (1.1, 1.1)] {
        b.cbox(x + dx, z + dz, 0.22, 0.22, 0.0, top, PLANK_DARK);
    }
    for y in [3.0f32, 6.0] {
        b.push_detail(x - 1.2, y, z - 1.2, x + 1.2, y + 0.15, z + 1.2, PLANK_DARK);
    }
    b.block(x - 0.6, top, z - 0.6, x + 0.6, top + 0.5, z + 0.6, TIN);
    // the wheel: vanes in a cross, and the tail
    b.push_detail(
        x - 0.9,
        top - 1.6,
        z - 0.1,
        x - 0.7,
        top + 2.1,
        z + 0.1,
        TIN,
    );
    b.push_detail(
        x - 0.9,
        top + 0.15,
        z - 1.85,
        x - 0.7,
        top + 0.35,
        z + 1.85,
        TIN,
    );
    b.push_detail(
        x - 0.95,
        top - 1.0,
        z - 1.2,
        x - 0.75,
        top + 1.5,
        z + 1.2,
        shade(TIN, 0.9),
    );
    b.push_detail(
        x + 0.6,
        top + 0.1,
        z - 0.05,
        x + 2.8,
        top + 0.3,
        z + 0.05,
        PLANK_DARK,
    );
    b.push_detail(
        x + 2.2,
        top - 0.4,
        z - 0.05,
        x + 3.0,
        top + 0.9,
        z + 0.05,
        TIN,
    );
    b.cbox(x + 3.2, z + 1.5, 2.6, 2.6, 0.0, 1.1, shade(TIN, 0.85));
}

/// A water tower: legs, a tank, a ladder up to its lid.
pub fn water_tower(b: &mut MapBuilder, x: f32, z: f32) {
    let legs = 8.0;
    for (dx, dz) in [(-1.8, -1.8), (1.8, -1.8), (-1.8, 1.8), (1.8, 1.8)] {
        b.cbox(x + dx, z + dz, 0.35, 0.35, 0.0, legs, PLANK_DARK);
    }
    b.block(x - 2.4, legs, z - 2.4, x + 2.4, legs + 3.6, z + 2.4, PLANK);
    for k in 0..3 {
        let y = legs + 0.6 + k as f32 * 1.2;
        b.push_detail(
            x - 2.45,
            y,
            z - 2.45,
            x + 2.45,
            y + 0.12,
            z + 2.45,
            pal::DARK,
        );
    }
    b.block(
        x - 2.6,
        legs + 3.6,
        z - 2.6,
        x + 2.6,
        legs + 3.8,
        z + 2.6,
        shade(PLANK, 0.8),
    );
    b.ladder(vec3(x, 0.0, z + 2.4), vec3(0.0, 0.0, 1.0), legs + 3.8);
    b.loot.push(vec3(x + 1.0, legs + 4.0, z - 1.0));
}

/// A goods wagon along x, `len` long: walls, a roof, a sliding door open in either side
/// (cover in its middle, a way through), loot inside.
pub fn boxcar(b: &mut MapBuilder, x: f32, z: f32, len: f32, c: [u8; 3]) {
    let (x0, x1, z0, z1) = (x - len / 2.0, x + len / 2.0, z - 1.45, z + 1.45);
    let (y0, y1) = (1.0, 4.0);
    // the bogies and the floor
    for bx in [x0 + 1.8, x1 - 1.8] {
        b.cbox(bx, z, 2.4, 2.2, 0.0, y0, pal::DARK);
    }
    b.block(x0, y0, z0, x1, y0 + 0.25, z1, shade(c, 0.7));
    let t = 0.15;
    let dw = 2.4;
    for (za, zb) in [(z0, z0 + t), (z1 - t, z1)] {
        b.block(x0, y0, za, x - dw / 2.0, y1, zb, c);
        b.block(x + dw / 2.0, y0, za, x1, y1, zb, c);
        b.block(x - dw / 2.0, y0 + 2.5, za, x + dw / 2.0, y1, zb, c);
    }
    b.block(x0, y0, z0 + t, x0 + t, y1, z1 - t, c);
    b.block(x1 - t, y0, z0 + t, x1, y1, z1 - t, c);
    b.block(
        x0 - 0.1,
        y1,
        z0 - 0.1,
        x1 + 0.1,
        y1 + 0.2,
        z1 + 0.1,
        shade(c, 0.85),
    );
    b.loot.push(vec3(x + 2.5, y0 + 0.3, z));
}

/// A tank wagon along x: a long drum on two bogies, a ladder-less dome on top.
pub fn tank_wagon(b: &mut MapBuilder, x: f32, z: f32, len: f32, c: [u8; 3]) {
    for bx in [x - len / 2.0 + 1.8, x + len / 2.0 - 1.8] {
        b.cbox(bx, z, 2.4, 2.2, 0.0, 1.0, pal::DARK);
    }
    b.block(x - len / 2.0, 1.0, z - 1.1, x + len / 2.0, 3.6, z + 1.1, c);
    b.block(
        x - len / 2.0 + 0.2,
        1.3,
        z - 1.35,
        x + len / 2.0 - 0.2,
        3.3,
        z + 1.35,
        c,
    );
    b.cbox(x, z, 1.4, 1.4, 3.6, 0.5, shade(c, 0.85));
}

/// Rails along x from `x0` to `x1` at `z` (paint on the ground, with sleepers).
pub fn rails(b: &mut MapBuilder, x0: f32, x1: f32, z: f32) {
    for s in [-0.72f32, 0.72] {
        b.decal(x0, z + s - 0.07, x1, z + s + 0.07, 0.07, [112, 104, 98]);
    }
    let mut x = x0;
    while x < x1 {
        b.decal(x, z - 1.2, x + 0.3, z + 1.2, 0.03, PLANK_DARK);
        x += 1.1;
    }
}

/// A radio dish `s` big on its pedestal, its bowl tipped up to the south.
pub fn dish(b: &mut MapBuilder, x: f32, z: f32, s: f32) {
    let w = pal::WALL_WHITE;
    b.cbox(x, z, 2.2 * s, 2.2 * s, 0.0, 3.0 * s, pal::CONCRETE);
    b.cbox(x, z, 1.0 * s, 1.0 * s, 3.0 * s, 1.4 * s, pal::CONCRETE_DARK);
    // the bowl: plates widening upwards, the receiver on a mast in its middle
    for (k, (wid, dep)) in [(2.0f32, 1.4f32), (4.2, 3.0), (6.0, 4.4)]
        .iter()
        .enumerate()
    {
        let y = (4.4 + k as f32 * 0.45) * s;
        let zc = z + (k as f32 * 0.35) * s;
        b.block(
            x - wid * s / 2.0,
            y,
            zc - dep * s / 2.0,
            x + wid * s / 2.0,
            y + 0.45 * s,
            zc + dep * s / 2.0,
            shade(w, 1.0 - k as f32 * 0.03),
        );
    }
    b.push_detail(
        x - 0.1 * s,
        5.8 * s,
        z + 0.6 * s,
        x + 0.1 * s,
        8.2 * s,
        z + 0.8 * s,
        pal::METAL,
    );
    b.push_detail(
        x - 0.3 * s,
        8.2 * s,
        z + 0.5 * s,
        x + 0.3 * s,
        8.6 * s,
        z + 0.9 * s,
        pal::DARK,
    );
}

/// A round fuel tank `r` across, `h` tall (stacked slabs), a catwalk ladder to its top.
pub fn fuel_tank(b: &mut MapBuilder, x: f32, z: f32, r: f32, h: f32) {
    let c = pal::TANK;
    b.cbox(x, z, r * 1.6, r * 1.6, 0.0, h, c);
    b.cbox(x, z, r * 2.0, r * 1.2, 0.0, h, c);
    b.cbox(x, z, r * 1.2, r * 2.0, 0.0, h, c);
    b.cbox(x, z, r * 1.2, r * 1.2, h, 0.4, shade(c, 0.9));
    for y in [h * 0.33, h * 0.66] {
        b.push_detail(
            x - r * 1.01,
            y,
            z - r * 0.61,
            x + r * 1.01,
            y + 0.15,
            z + r * 0.61,
            pal::RUST,
        );
    }
    b.ladder(vec3(x, 0.0, z + r), vec3(0.0, 0.0, 1.0), h);
}

// ------------------------------------------------------------------ buildings

/// A town house of `floors` storeys with stairs inside, its door to the street side
/// (`front`: MinZ or MaxZ) and a back door; a false front over the roof on the street
/// side; something to find on every floor.
#[allow(clippy::too_many_arguments)]
fn western_house(
    b: &mut MapBuilder,
    (x0, z0, x1, z1): (f32, f32, f32, f32),
    floors: u32,
    front: Side,
    wall: [u8; 3],
    roof: [u8; 3],
    roof_access: bool,
) {
    let cx = (x0 + x1) / 2.0;
    let cz = (z0 + z1) / 2.0;
    let back = if front == Side::MaxZ {
        Side::MinZ
    } else {
        Side::MaxZ
    };
    let ground = [
        (front, door(cx + 0.6)),
        (front, window(x1 - 1.8)),
        (back, door(cx + 0.6)),
        (Side::MinX, window(cz)),
        (Side::MaxX, window(cz)),
    ];
    let upper = [
        (front, window(cx - 1.2)),
        (front, window(cx + 2.0)),
        (back, window(cx)),
        (Side::MinX, window(cz)),
        (Side::MaxX, window(cz)),
    ];
    let storey = 3.4;
    b.tower(&Tower {
        x0,
        z0,
        x1,
        z1,
        floors,
        storey,
        color: wall,
        roof,
        ground: &ground,
        upper: &upper,
        roof_access,
    });
    let top = floors as f32 * storey;
    // the false front: the street face carried up past the roof
    let fz = if front == Side::MaxZ { z1 - 0.3 } else { z0 };
    b.block(x0, top, fz, x1, top + 1.8, fz + 0.3, shade(wall, 0.95));
    b.push_detail(
        x0 - 0.1,
        top + 1.8,
        fz - 0.1,
        x1 + 0.1,
        top + 2.0,
        fz + 0.4,
        shade(wall, 0.8),
    );
    for k in 0..floors + roof_access as u32 {
        b.loot
            .push(vec3(cx + 0.8, k as f32 * storey + 0.3, cz + 0.6));
    }
}

/// A boardwalk along the street in front of a row, with an awning on posts (`face`: the
/// z of the houses' street face, `dir`: which way the street is).
fn boardwalk(b: &mut MapBuilder, x0: f32, x1: f32, face: f32, dir: f32) {
    let z_out = face + dir * 2.6;
    let (za, zb) = (face.min(z_out), face.max(z_out));
    b.block(x0, 0.0, za, x1, 0.25, zb, PLANK);
    let mut x = x0 + 0.3;
    while x < x1 {
        b.cbox(x, z_out - dir * 0.2, 0.18, 0.18, 0.25, 2.75, PLANK_DARK);
        x += 4.0;
    }
    b.wood(x0, 3.0, za, x1, 3.15, zb, PLANK_DARK);
}

/// Copper Gulch: the main street west to east, two rows of wooden houses of two or three
/// storeys with boardwalks, the saloon, the office; the headframe and the ore bins behind
/// the northern row, rails to the adits in the mesa (`adits`: their x).
pub fn mining_town(b: &mut MapBuilder, l: Lot, rng: &mut Rng, adits: &[f32]) {
    let street = l.cz();
    let half = 6.0;
    // (each row: houses with yards between them)
    let rows = [
        (Side::MaxZ, street - half - 2.6, -1.0),
        (Side::MinZ, street + half + 2.6, 1.0),
    ];
    for (r, &(front, face, dir)) in rows.iter().enumerate() {
        let mut x = l.x0 + 6.0;
        let mut k = 0;
        while x < l.x1 - 14.0 {
            let w = rng.range(11.0, 14.0);
            let d = rng.range(11.0, 13.0);
            let (z0, z1) = if dir < 0.0 {
                (face - d, face)
            } else {
                (face, face + d)
            };
            let wall = WESTERN[rng.below(WESTERN.len())];
            let roof = ROOFS[rng.below(ROOFS.len())];
            // the saloon in the southern row's middle, the office across the street
            let middle = k == 3;
            if middle && r == 1 {
                saloon(b, (x, z0, x + 18.0, z1.max(z0 + 13.0)));
                boardwalk(b, x, x + 18.0, face, -dir);
                x += 18.0 + 4.0;
            } else if middle {
                office(b, (x, z0, x + w, z1));
                boardwalk(b, x, x + w, face, -dir);
                x += w + 4.0;
            } else {
                let floors = if rng.chance(0.35) { 3 } else { 2 };
                western_house(
                    b,
                    (x, z0, x + w, z1),
                    floors,
                    front,
                    wall,
                    roof,
                    rng.chance(0.5),
                );
                boardwalk(b, x, x + w, face, -dir);
                x += w + rng.range(3.5, 5.5);
            }
            k += 1;
        }
    }
    // a wagon or two and barrels in the street
    for k in 0..4 {
        let x = l.x0 + 20.0 + k as f32 * 38.0 + rng.range(-4.0, 4.0);
        let z = street + rng.range(-3.0, 3.0);
        if k % 2 == 0 {
            b.cbox(x, z, 3.6, 1.8, 0.6, 0.9, PLANK);
            for (dx, dz) in [(-1.2, -1.0), (1.2, -1.0), (-1.2, 1.0), (1.2, 1.0)] {
                b.cbox(x + dx, z + dz, 0.9, 0.15, 0.0, 0.9, PLANK_DARK);
            }
        } else {
            b.barrel(x, z, pal::RUST);
            b.barrel(x + 0.8, z + 0.4, pal::RUST);
        }
    }
    // behind the northern row: the headframe over the shaft, the ore bins, rails to the
    // adits
    let back = street - half - 2.6 - 13.0;
    let (hx, hz) = (l.cx() + 10.0, (l.z0 + back) / 2.0);
    headframe(b, hx, hz);
    b.cbox(hx - 12.0, hz + 2.0, 8.0, 5.0, 0.0, 4.0, PLANK_DARK);
    b.cbox(hx - 12.0, hz + 2.0, 7.0, 4.0, 4.0, 1.0, [96, 84, 74]);
    b.loot.push(vec3(hx - 12.0, 5.3, hz + 2.0));
    for &x in adits {
        for s in [-0.55f32, 0.55] {
            b.decal(
                x + s - 0.06,
                l.z0,
                x + s + 0.06,
                back - 1.0,
                0.07,
                [112, 104, 98],
            );
        }
        let mut z = l.z0;
        while z < back - 1.0 {
            b.decal(x - 0.8, z, x + 0.8, z + 0.25, 0.03, PLANK_DARK);
            z += 1.1;
        }
        // a mine cart on its rails
        let cz = l.z0 + rng.range(6.0, 14.0);
        b.cbox(x, cz, 1.3, 2.0, 0.2, 1.0, pal::RUST);
        b.loot.push(vec3(x + 1.3, 0.3, cz));
    }
    // a few things lying about the street
    for k in 0..4 {
        b.loot
            .push(vec3(l.x0 + 12.0 + k as f32 * 42.0, 0.3, street + 1.5));
    }
}

/// The saloon: two storeys, swinging doors to the street, a balcony over the boardwalk,
/// the bar inside.
fn saloon(b: &mut MapBuilder, (x0, z0, x1, z1): (f32, f32, f32, f32)) {
    let wall = [176, 104, 72];
    western_house(b, (x0, z0, x1, z1), 2, Side::MinZ, wall, [96, 70, 54], true);
    // the bar along the back wall
    b.block(x0 + 6.0, 0.0, z1 - 3.0, x1 - 3.0, 1.1, z1 - 2.2, PLANK_DARK);
    b.loot.push(vec3(x0 + 9.0, 0.3, z0 + 3.0));
    b.loot.push(vec3(x1 - 5.0, 0.3, z0 + 3.0));
}

/// The mining company's office: one storey, a heavy door, a safe in the corner.
fn office(b: &mut MapBuilder, (x0, z0, x1, z1): (f32, f32, f32, f32)) {
    let cx = (x0 + x1) / 2.0;
    let ops = [
        (Side::MaxZ, door(cx)),
        (Side::MaxZ, window(x0 + 2.0)),
        (Side::MaxZ, window(x1 - 2.0)),
        (Side::MinZ, door(cx)),
        (Side::MinX, window((z0 + z1) / 2.0)),
    ];
    b.building(
        x0,
        z0,
        x1,
        z1,
        0.0,
        4.2,
        &ops,
        [214, 196, 160],
        Some([90, 74, 60]),
    );
    b.cbox(x0 + 1.2, z0 + 1.2, 1.2, 1.0, 0.0, 1.3, pal::DARK);
    b.loot.push(vec3(x0 + 2.8, 0.3, z0 + 1.4));
    b.loot.push(vec3(cx + 1.5, 0.3, (z0 + z1) / 2.0));
}

/// A headframe over a shaft: a timber tower with a wheel on top, a ladder up the side, the
/// winding house beside it.
fn headframe(b: &mut MapBuilder, x: f32, z: f32) {
    let h = 16.0;
    for (dx, dz) in [(-2.4, -2.4), (2.4, -2.4), (-2.4, 2.4), (2.4, 2.4)] {
        b.cbox(x + dx, z + dz, 0.5, 0.5, 0.0, h, PLANK_DARK);
    }
    for y in [5.0f32, 10.0] {
        b.wood(x - 2.6, y, z - 2.6, x + 2.6, y + 0.25, z + 2.6, PLANK);
    }
    b.block(x - 2.8, h, z - 2.8, x + 2.8, h + 0.3, z + 2.8, PLANK);
    b.cbox(x, z, 0.5, 5.0, h + 0.3, 5.0, pal::RUST);
    // the shaft's collar: a fence round a hole nobody falls down (it is boarded over)
    b.block(x - 1.6, 0.0, z - 1.6, x + 1.6, 0.3, z + 1.6, PLANK_DARK);
    b.ladder(vec3(x + 1.4, 0.0, z + 2.6), vec3(0.0, 0.0, 1.0), h + 0.3);
    b.loot.push(vec3(x - 1.4, h + 0.6, z - 1.4));
    b.loot.push(vec3(x + 1.0, 10.6, z - 1.0));
    let ops = [(Side::MinX, door(z)), (Side::MaxZ, window(x + 9.0))];
    b.building(
        x + 5.0,
        z - 4.0,
        x + 13.0,
        z + 3.0,
        0.0,
        3.6,
        &ops,
        [150, 140, 120],
        Some(pal::RUST),
    );
    b.loot.push(vec3(x + 9.0, 0.3, z - 0.5));
}

/// The airfield: a runway along the pad, two hangars open to it (a crop duster in one),
/// the control tower, fuel tanks, a wind sock.
pub fn airfield(b: &mut MapBuilder, l: Lot, rng: &mut Rng) {
    let rz = l.cz() + 12.0;
    // the runway's markings
    let mut x = l.x0 + 20.0;
    while x < l.x1 - 30.0 {
        b.decal(x, rz - 0.4, x + 12.0, rz + 0.4, 0.04, pal::WALL_WHITE);
        x += 24.0;
    }
    b.decal(
        l.x0 + 6.0,
        rz - 14.0,
        l.x0 + 8.0,
        rz + 14.0,
        0.04,
        pal::WALL_WHITE,
    );
    // the hangars along the northern edge, gates to the runway
    let hz0 = l.z0 + 4.0;
    for (k, hx) in [l.cx() - 70.0, l.cx() - 25.0].iter().enumerate() {
        let (x0, x1, z0, z1) = (hx - 18.0, hx + 18.0, hz0, hz0 + 26.0);
        let ops = [
            (Side::MaxZ, gate(*hx, 26.0, 8.0)),
            (Side::MinZ, door(*hx + 10.0)),
            (Side::MinX, window(z0 + 8.0)),
            (Side::MaxX, window(z0 + 8.0)),
        ];
        b.building(x0, z0, x1, z1, 0.0, 10.0, &ops, TIN, Some(shade(TIN, 0.8)));
        // the arched roof in steps
        b.block(x0 + 3.0, 10.35, z0, x1 - 3.0, 11.3, z1, shade(TIN, 0.85));
        b.block(x0 + 8.0, 11.3, z0, x1 - 8.0, 12.0, z1, shade(TIN, 0.9));
        if k == 0 {
            crop_duster(b, *hx, z0 + 12.0);
        } else {
            for j in 0..4 {
                b.crate_(x0 + 4.0 + j as f32 * 2.2, z0 + 3.0, 1.4, 0.0);
            }
            b.container(x1 - 4.0, z0 + 20.0, false, 0.0, pal::CONT_BLUE);
        }
        for (dx, dz) in [(-12.0, 6.0), (0.0, 18.0), (12.0, 6.0), (6.0, 12.0)] {
            b.loot.push(vec3(hx + dx, 0.3, z0 + dz));
        }
    }
    // the control tower: three storeys and a lookout on the roof, a ladder outside too
    let (tx, tz) = (l.cx() + 20.0, l.z0 + 6.0);
    let ground = [(Side::MaxZ, door(tx + 0.6)), (Side::MinX, window(tz + 5.0))];
    let upper = [
        (Side::MaxZ, window(tx - 1.5)),
        (Side::MaxZ, window(tx + 1.5)),
        (Side::MinX, window(tz + 5.0)),
        (Side::MaxX, window(tz + 5.0)),
        (Side::MinZ, window(tx)),
    ];
    b.tower(&Tower {
        x0: tx - 4.5,
        z0: tz,
        x1: tx + 4.5,
        z1: tz + 10.0,
        floors: 3,
        storey: 3.4,
        color: pal::WALL_WHITE,
        roof: pal::CONCRETE_DARK,
        ground: &ground,
        upper: &upper,
        roof_access: true,
    });
    b.ladder(vec3(tx + 4.5, 0.0, tz + 2.0), vec3(1.0, 0.0, 0.0), 10.2);
    for k in 0..4 {
        b.loot.push(vec3(tx + 1.0, k as f32 * 3.4 + 0.3, tz + 5.5));
    }
    // fuel tanks and drums east of the tower
    for (k, fx) in [l.cx() + 50.0, l.cx() + 62.0].iter().enumerate() {
        fuel_tank(b, *fx, l.z0 + 12.0, 3.0, 5.0 + k as f32);
        b.loot.push(vec3(*fx, 5.7 + k as f32, l.z0 + 12.0));
    }
    for k in 0..5 {
        b.barrel(l.cx() + 46.0 + k as f32 * 1.2, l.z0 + 22.0, pal::BARREL_RED);
    }
    // the wind sock, a shed and a few crates by the runway
    b.cbox(l.x0 + 30.0, l.z0 + 30.0, 0.2, 0.2, 0.0, 7.0, pal::METAL);
    b.push_detail(
        l.x0 + 30.1,
        6.0,
        l.z0 + 29.6,
        l.x0 + 33.0,
        6.8,
        l.z0 + 30.4,
        [236, 120, 60],
    );
    let (sx, sz) = (l.x0 + 40.0, l.z0 + 8.0);
    let ops = [(Side::MaxZ, door(sx + 4.0)), (Side::MinX, window(sz + 3.0))];
    b.building(
        sx,
        sz,
        sx + 9.0,
        sz + 7.0,
        0.0,
        3.2,
        &ops,
        [196, 186, 160],
        Some(pal::RUST),
    );
    b.loot.push(vec3(sx + 4.5, 0.3, sz + 3.5));
    for _ in 0..6 {
        let x = rng.range(l.x0 + 60.0, l.x1 - 60.0);
        let z = l.z1 - rng.range(3.0, 8.0);
        b.crate_(x, z, 1.2, 0.0);
    }
}

/// A crop duster parked nose out: a fuselage, the upper and lower wings, the tail.
fn crop_duster(b: &mut MapBuilder, x: f32, z: f32) {
    let c = [236, 196, 60];
    b.cbox(x, z, 1.4, 8.0, 0.8, 1.6, c);
    b.cbox(x, z + 4.2, 1.2, 0.6, 1.0, 1.2, pal::DARK);
    b.push_detail(x - 5.0, 1.0, z + 1.6, x + 5.0, 1.15, z + 3.2, shade(c, 0.9));
    b.push_detail(x - 5.0, 2.6, z + 1.6, x + 5.0, 2.75, z + 3.2, shade(c, 0.9));
    b.push_detail(x - 1.8, 1.6, z - 4.0, x + 1.8, 1.7, z - 3.0, shade(c, 0.9));
    b.push_detail(
        x - 0.06,
        1.6,
        z - 4.0,
        x + 0.06,
        3.0,
        z - 3.2,
        shade(c, 0.9),
    );
    for s in [-1.0f32, 1.0] {
        b.cbox(x + s * 1.0, z + 2.6, 0.25, 0.5, 0.0, 0.8, pal::TYRE);
    }
}

/// Dry Spring station: the station house and its platform north of the main line, the
/// water tower, the depot over three tracks at the east end, rows of wagons on the
/// sidings south of the main line (corridors and cover). `line`: the main line's z.
pub fn station(b: &mut MapBuilder, l: Lot, rng: &mut Rng, line: f32) {
    let sidings = [line, line + 7.0, line + 14.0];
    for &z in &sidings {
        rails(b, l.x0 + 2.0, l.x1 - 2.0, z);
    }
    // the platform: a step up from the ground, ramps at its ends
    let (px0, px1) = (l.x0 + 20.0, l.x0 + 120.0);
    let (pz0, pz1) = (line - 7.5, line - 2.4);
    b.block(px0, 0.0, pz0, px1, 0.9, pz1, pal::CONCRETE);
    // (two steps up to either end, from outside towards the platform)
    let pc = (pz0 + pz1) / 2.0;
    b.stairs(
        px0 - 1.6,
        pc,
        (1.0, 0.0),
        pz1 - pz0,
        2,
        0.45,
        0.8,
        0.0,
        pal::CONCRETE,
    );
    b.stairs(
        px1 + 1.6,
        pc,
        (-1.0, 0.0),
        pz1 - pz0,
        2,
        0.45,
        0.8,
        0.0,
        pal::CONCRETE,
    );
    // a canopy on posts over the platform
    let mut x = px0 + 10.0;
    while x < px0 + 70.0 {
        // (on the track's side: clear of the station house's doors)
        b.cbox(x, pz1 - 0.8, 0.25, 0.25, 0.9, 3.0, PLANK_DARK);
        x += 6.0;
    }
    b.wood(
        px0 + 8.0,
        3.9,
        pz0,
        px0 + 72.0,
        4.05,
        pz1 - 0.6,
        [150, 84, 60],
    );
    // the station house behind the platform
    let (sx0, sx1, sz0, sz1) = (px0 + 22.0, px0 + 46.0, pz0 - 12.0, pz0);
    let ground = [
        (Side::MaxZ, door(sx0 + 6.0)),
        (Side::MaxZ, door(sx1 - 6.0)),
        (Side::MaxZ, window((sx0 + sx1) / 2.0)),
        (Side::MinZ, door((sx0 + sx1) / 2.0)),
        (Side::MinX, window(sz0 + 5.0)),
        (Side::MaxX, window(sz0 + 5.0)),
    ];
    let upper = [
        (Side::MaxZ, window(sx0 + 5.0)),
        (Side::MaxZ, window(sx1 - 5.0)),
        (Side::MinZ, window((sx0 + sx1) / 2.0)),
        (Side::MinX, window(sz0 + 5.0)),
        (Side::MaxX, window(sz0 + 5.0)),
    ];
    b.lift(0.9, |b| {
        b.tower(&Tower {
            x0: sx0,
            z0: sz0,
            x1: sx1,
            z1: sz1,
            floors: 2,
            storey: 3.6,
            color: [222, 196, 150],
            roof: [150, 84, 60],
            ground: &ground,
            upper: &upper,
            roof_access: true,
        });
        for k in 0..3 {
            for dx in [-6.0f32, 6.0] {
                b.loot.push(vec3(
                    (sx0 + sx1) / 2.0 + dx,
                    k as f32 * 3.6 + 0.3,
                    sz0 + 6.0,
                ));
            }
        }
    });
    // (the station house stands on a plinth as high as the platform)
    b.block(
        sx0 - 0.4,
        0.0,
        sz0 - 0.4,
        sx1 + 0.4,
        0.9,
        sz1,
        pal::CONCRETE_DARK,
    );
    b.stairs(
        (sx0 + sx1) / 2.0,
        sz0 - 1.6,
        (0.0, 1.0),
        2.4,
        2,
        0.45,
        0.6,
        0.0,
        pal::CONCRETE,
    );
    water_tower(b, px0 - 8.0, line - 10.0);
    // the depot over the three tracks, gates at both ends
    let (dx0, dx1) = (l.x1 - 52.0, l.x1 - 6.0);
    let (dz0, dz1) = (line - 5.0, line + 19.0);
    let gates: Vec<(Side, Opening)> = sidings
        .iter()
        .flat_map(|&z| {
            [
                (Side::MinX, gate(z, 4.6, 5.6)),
                (Side::MaxX, gate(z, 4.6, 5.6)),
            ]
        })
        .chain([
            (Side::MinZ, door(dx0 + 10.0)),
            (Side::MaxZ, door(dx1 - 10.0)),
        ])
        .collect();
    b.building(
        dx0,
        dz0,
        dx1,
        dz1,
        0.0,
        8.0,
        &gates,
        [176, 92, 70],
        Some(pal::ROOF_GREY),
    );
    b.block(
        dx0 + 2.0,
        8.35,
        dz0,
        dx1 - 2.0,
        9.2,
        dz1,
        shade(pal::ROOF_GREY, 0.9),
    );
    // an engine in the depot, workbenches, loot on its floor
    b.cbox(
        (dx0 + dx1) / 2.0,
        line + 7.0,
        14.0,
        2.8,
        0.0,
        3.8,
        [60, 62, 70],
    );
    b.cbox(
        (dx0 + dx1) / 2.0 + 5.0,
        line + 7.0,
        3.0,
        2.6,
        3.8,
        1.4,
        [60, 62, 70],
    );
    for k in 0..4 {
        b.loot
            .push(vec3(dx0 + 6.0 + k as f32 * 10.0, 0.3, line + 3.5));
        b.loot
            .push(vec3(dx0 + 6.0 + k as f32 * 10.0, 0.3, line + 10.5));
    }
    // wagons on the sidings west of the depot: rows to run between
    let colours = [[150, 70, 54], [120, 96, 70], [90, 100, 110], pal::RUST];
    for (k, &z) in sidings[1..].iter().enumerate() {
        let mut x = l.x0 + 14.0 + k as f32 * 6.0;
        while x < dx0 - 16.0 {
            let len = 12.0;
            if rng.chance(0.3) {
                tank_wagon(b, x + len / 2.0, z, len, [70, 70, 76]);
            } else {
                boxcar(b, x + len / 2.0, z, len, colours[rng.below(colours.len())]);
            }
            x += len + rng.range(2.0, 6.0);
        }
    }
    // one goods train standing at the far end of the main line
    boxcar(b, dx0 - 24.0, line, 12.0, colours[0]);
    b.loot.push(vec3(px0 + 30.0, 1.2, pz0 + 2.0));
    b.loot.push(vec3(px0 + 60.0, 1.2, pz0 + 2.0));
}

/// The plane wreck: the fuselage broken open (walk in at the break or the door), a wing,
/// the tail further off, crates thrown about.
pub fn plane_wreck(b: &mut MapBuilder, l: Lot, rng: &mut Rng) {
    let (x, z) = (l.cx(), l.cz());
    let c = [208, 210, 206];
    // the fuselage: a long box open at its west end, a door in its south side
    let (x0, x1, z0, z1) = (x - 16.0, x + 12.0, z - 2.4, z + 2.4);
    let ops = [
        (Side::MinX, gate(z, 4.2, 3.6)),
        (Side::MaxZ, door(x + 6.0)),
        (Side::MinZ, window(x - 6.0)),
        (Side::MinZ, window(x)),
        (Side::MaxZ, window(x - 6.0)),
    ];
    b.building(x0, z0, x1, z1, 0.0, 4.0, &ops, c, Some(shade(c, 0.9)));
    // the airline's stripe and the broken edge of the break
    for (za, zb) in [(z0 - 0.05, z0), (z1, z1 + 0.05)] {
        b.push_detail(x0 + 1.0, 2.2, za, x1, 2.6, zb, [60, 110, 180]);
    }
    for (k, dz) in [-1.8f32, -0.6, 0.6, 1.8].iter().enumerate() {
        let h = [3.4, 2.6, 3.8, 3.0][k];
        b.push_detail(
            x0 - 0.6,
            0.0,
            z + dz - 0.5,
            x0,
            h,
            z + dz + 0.5,
            shade(c, 0.8),
        );
    }
    // the nose, crumpled
    b.block(x1, 0.0, z0 + 0.6, x1 + 4.0, 3.2, z1 - 0.6, c);
    b.block(x1 + 4.0, 0.0, z0 + 1.2, x1 + 6.0, 2.2, z1 - 1.2, pal::GLASS);
    // a wing on the ground to the north, the other torn off further away
    b.block(x - 6.0, 0.0, z0 - 16.0, x + 2.0, 0.8, z0, shade(c, 0.95));
    b.block(
        x - 30.0,
        0.0,
        z + 8.0,
        x - 22.0,
        0.8,
        z + 20.0,
        shade(c, 0.9),
    );
    b.cbox(x - 2.0, z0 - 9.0, 2.2, 2.6, 0.8, 1.6, pal::DARK);
    // the tail: a fin standing up out of the sand
    let (tx, tz) = (x - 34.0, z - 10.0);
    b.block(tx - 4.0, 0.0, tz - 1.6, tx + 4.0, 3.0, tz + 1.6, c);
    b.block(
        tx - 2.0,
        3.0,
        tz - 0.25,
        tx + 2.5,
        8.0,
        tz + 0.25,
        shade(c, 0.95),
    );
    b.push_detail(
        tx - 1.6,
        6.0,
        tz - 0.3,
        tx + 1.8,
        7.4,
        tz + 0.3,
        [200, 60, 50],
    );
    // the burnt ground and the cargo thrown about
    b.decal(x - 20.0, z - 6.0, x + 18.0, z + 6.0, 0.02, [150, 120, 96]);
    for _ in 0..8 {
        let (cx, cz) = (
            rng.range(l.x0 + 4.0, l.x1 - 4.0),
            rng.range(l.z0 + 4.0, l.z1 - 4.0),
        );
        if (cz - z).abs() < 4.0 && cx > x0 - 2.0 && cx < x1 + 8.0 {
            continue;
        }
        b.crate_(cx, cz, rng.range(0.9, 1.5), 0.0);
    }
    for dx in [-12.0f32, -4.0, 4.0] {
        b.loot.push(vec3(x + dx, 0.3, z));
    }
    b.loot.push(vec3(x - 2.0, 1.1, z0 - 5.0));
    b.loot.push(vec3(tx + 1.0, 0.3, tz + 3.0));
    b.loot.push(vec3(x - 26.0, 1.1, z + 14.0));
}

/// The observatory on the great mesa: three dishes in a row, the laboratory and the
/// dormitory (two storeys, roofs to stand on), the generator shed, a wind pump.
pub fn observatory(b: &mut MapBuilder, l: Lot) {
    for k in 0..3 {
        let x = l.x0 + 30.0 + k as f32 * 40.0;
        dish(b, x, l.z0 + 18.0, 1.4 + 0.2 * (k % 2) as f32);
        b.loot.push(vec3(x + 2.5, 0.3, l.z0 + 12.0));
    }
    let lab = |b: &mut MapBuilder, x0: f32, z0: f32, w: f32, d: f32, c: [u8; 3]| {
        let (cx, cz) = (x0 + w / 2.0, z0 + d / 2.0);
        let ground = [
            (Side::MaxZ, door(cx + 0.6)),
            (Side::MinZ, door(cx + 0.6)),
            (Side::MinX, window(cz)),
            (Side::MaxX, window(cz)),
            (Side::MaxZ, window(x0 + w - 2.0)),
        ];
        let upper = [
            (Side::MaxZ, window(cx - 2.0)),
            (Side::MaxZ, window(cx + 2.0)),
            (Side::MinZ, window(cx)),
            (Side::MinX, window(cz)),
            (Side::MaxX, window(cz)),
        ];
        b.tower(&Tower {
            x0,
            z0,
            x1: x0 + w,
            z1: z0 + d,
            floors: 2,
            storey: 3.4,
            color: c,
            roof: pal::CONCRETE_DARK,
            ground: &ground,
            upper: &upper,
            roof_access: true,
        });
        for k in 0..3 {
            b.loot.push(vec3(cx + 1.0, k as f32 * 3.4 + 0.3, cz));
            b.loot.push(vec3(cx - 3.0, k as f32 * 3.4 + 0.3, cz + 2.0));
        }
    };
    lab(b, l.x0 + 20.0, l.z0 + 50.0, 22.0, 14.0, pal::WALL_WHITE);
    lab(b, l.x0 + 70.0, l.z0 + 56.0, 24.0, 12.0, [214, 200, 176]);
    // the generator shed and a wind pump
    let (gx, gz) = (l.x1 - 30.0, l.z0 + 52.0);
    let ops = [
        (Side::MinX, wide_door(gz + 4.0)),
        (Side::MaxZ, window(gx + 5.0)),
    ];
    b.building(
        gx,
        gz,
        gx + 10.0,
        gz + 8.0,
        0.0,
        3.4,
        &ops,
        [176, 176, 170],
        Some(pal::RUST),
    );
    b.cbox(gx + 6.0, gz + 4.0, 3.0, 2.0, 0.0, 1.6, pal::DARK);
    b.loot.push(vec3(gx + 2.5, 0.3, gz + 2.0));
    windmill(b, l.x1 - 14.0, l.z1 - 14.0);
    // crates of instruments by the dishes
    for k in 0..3 {
        b.crate_(l.x0 + 46.0 + k as f32 * 40.0, l.z0 + 28.0, 1.2, 0.0);
    }
}

/// A homestead: the house, the barn, a wind pump, a fence along the yard, cacti round it.
pub fn homestead(b: &mut MapBuilder, l: Lot, rng: &mut Rng) {
    let (x, z) = (l.cx(), l.cz());
    // the house: one storey, a porch
    let (hx0, hz0) = (l.x0 + 2.0, l.z0 + 2.0);
    let ops = [
        (Side::MaxZ, door(hx0 + 4.0)),
        (Side::MaxZ, window(hx0 + 8.0)),
        (Side::MinZ, window(hx0 + 5.0)),
        (Side::MaxX, door(hz0 + 4.0)),
        (Side::MinX, window(hz0 + 4.0)),
    ];
    b.building(
        hx0,
        hz0,
        hx0 + 11.0,
        hz0 + 8.0,
        0.0,
        3.1,
        &ops,
        WESTERN[rng.below(3)],
        Some([120, 92, 70]),
    );
    b.loot.push(vec3(hx0 + 5.0, 0.3, hz0 + 4.0));
    b.loot.push(vec3(hx0 + 2.0, 0.3, hz0 + 6.0));
    // the barn: wide doors at both ends, hay inside
    let (bx0, bz0) = (l.x1 - 14.0, l.z1 - 13.0);
    let ops = [
        (Side::MinZ, wide_door(bx0 + 6.0)),
        (Side::MaxZ, wide_door(bx0 + 6.0)),
    ];
    b.building(
        bx0,
        bz0,
        bx0 + 12.0,
        bz0 + 11.0,
        0.0,
        5.0,
        &ops,
        [168, 70, 56],
        Some(pal::ROOF_GREY),
    );
    b.cbox(bx0 + 3.0, bz0 + 4.0, 1.4, 1.4, 0.0, 1.3, [222, 196, 104]);
    b.loot.push(vec3(bx0 + 8.0, 0.3, bz0 + 6.0));
    b.loot.push(vec3(bx0 + 3.0, 0.3, bz0 + 8.0));
    b.loot.push(vec3(bx0 + 3.0, 1.6, bz0 + 4.0));
    windmill(b, l.x0 + 6.0, l.z1 - 6.0);
    // a fence along the yard's open side
    b.wood(x - 2.0, 0.0, l.z1 - 0.2, l.x1 - 15.0, 1.1, l.z1, PLANK_DARK);
    for _ in 0..3 {
        let (cx, cz) = (
            rng.range(l.x0 - 8.0, l.x1 + 8.0),
            l.z0 - rng.range(3.0, 8.0),
        );
        cactus(b, cx, cz, rng.range(0.9, 1.3), rng);
    }
    let _ = z;
}
