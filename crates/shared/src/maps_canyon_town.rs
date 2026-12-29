//! Copper Gulch (docs/maps/canyon.md §3), built with the style kit (`kit`): the main street
//! west to east between two rows of buildings in their own looks (clapboard, adobe, tin,
//! concrete). The key buildings have rooms to walk through (the general store, the hotel,
//! the saloon, the sheriff's with its cells, the mining company's office); the houses have
//! one furnished room each. Behind the northern row: the headframe over the shaft, the ore
//! bin, the rails to the adits in the mesa (`adits`: their x), the tailings, a corral.

use crate::kit::{
    build, fence, hitch, shed, trough, well, Interior, Kind, Porch, Role, Roof, Spec, Style,
};
use crate::map::{door, pal, window, MapBuilder, Side};
use crate::maps_island_sites::Lot;
use crate::rng::Rng;
use glam::vec3;

const PLANK: [u8; 3] = [168, 122, 80];
const PLANK_DARK: [u8; 3] = [112, 80, 54];

/// A building of a row: its size along the street and deep, its look and what it is.
struct Plot {
    w: f32,
    d: f32,
    kind: Kind,
    look: usize,
    floors: u32,
    interior: Interior,
    /// A porch with its roof (and a rail), a board over the door, a false front.
    porch: Option<(f32, bool)>,
    sign: bool,
    false_front: bool,
    roof: Roof,
}

const fn plot(w: f32, d: f32, kind: Kind, look: usize) -> Plot {
    Plot {
        w,
        d,
        kind,
        look,
        floors: 1,
        interior: Interior::Room(Role::Living),
        porch: Some((1.9, false)),
        sign: false,
        false_front: false,
        roof: Roof::Flat { parapet: 0.5 },
    }
}

/// The northern row, west to east (its front is the south face, to the street).
fn north_row() -> Vec<Plot> {
    vec![
        Plot {
            interior: Interior::Rooms(&[Role::Shop, Role::Storage]),
            porch: Some((2.4, true)),
            sign: true,
            false_front: true,
            ..plot(14.0, 12.0, Kind::Frame, 0)
        },
        plot(11.0, 10.0, Kind::Adobe, 0),
        Plot {
            floors: 2,
            interior: Interior::Rooms(&[Role::Hall, Role::Living]),
            porch: Some((2.4, true)),
            sign: true,
            false_front: true,
            ..plot(17.0, 12.0, Kind::Frame, 1)
        },
        plot(11.0, 10.0, Kind::Adobe, 2),
        Plot {
            interior: Interior::Rooms(&[Role::Office, Role::Storage]),
            porch: Some((2.0, true)),
            sign: true,
            ..plot(14.0, 11.0, Kind::Concrete, 0)
        },
        Plot {
            interior: Interior::Room(Role::Storage),
            porch: None,
            roof: Roof::Vault {
                ridge_x: true,
                rise: 1.8,
            },
            ..plot(13.0, 11.0, Kind::Metal, 0)
        },
        plot(11.0, 10.0, Kind::Frame, 3),
    ]
}

/// The southern row, west to east (its front is the north face).
fn south_row() -> Vec<Plot> {
    vec![
        Plot {
            floors: 2,
            interior: Interior::Rooms(&[Role::Bar, Role::Storage]),
            porch: Some((2.6, true)),
            sign: true,
            false_front: true,
            ..plot(18.0, 13.0, Kind::Frame, 4)
        },
        plot(11.0, 10.0, Kind::Adobe, 1),
        Plot {
            interior: Interior::Rooms(&[Role::Office, Role::Cell]),
            porch: Some((2.2, true)),
            sign: true,
            ..plot(14.0, 12.0, Kind::Adobe, 3)
        },
        plot(11.0, 10.0, Kind::Frame, 5),
        plot(12.0, 10.0, Kind::Adobe, 4),
        Plot {
            interior: Interior::Room(Role::Storage),
            porch: None,
            roof: Roof::Vault {
                ridge_x: true,
                rise: 1.8,
            },
            ..plot(16.0, 12.0, Kind::Metal, 1)
        },
        plot(11.0, 10.0, Kind::Adobe, 0),
    ]
}

/// The gap between neighbours in a row.
const GAP: f32 = 6.0;

/// Builds a row; returns the x of each building's door (for the yard things).
fn row(b: &mut MapBuilder, rng: &mut Rng, plots: &[Plot], x_start: f32, face: f32, front: Side) {
    let dir = if front == Side::MaxZ { 1.0 } else { -1.0 };
    let mut x = x_start;
    for p in plots {
        let (z0, z1) = if dir > 0.0 {
            (face - p.d, face)
        } else {
            (face, face + p.d)
        };
        let rect = [x, z0, x + p.w, z1];
        let mut s = Spec::plain(rect, front, Style::pick(p.kind, p.look));
        s.floors = p.floors;
        s.interior = p.interior;
        s.roof = p.roof;
        s.sign = p.sign;
        s.false_front = p.false_front;
        s.back_door = true;
        s.roof_access = p.floors > 1;
        s.door_at = if p.w > 13.0 { -p.w * 0.12 } else { 0.0 };
        if p.kind == Kind::Metal {
            s.back_door = false;
        }
        s.porch = p.porch.map(|(depth, rail)| Porch {
            depth,
            roofed: true,
            rail,
        });
        build(b, &s, rng);
        for k in 1..p.floors {
            b.loot.push(vec3(
                x + p.w / 2.0 + 0.8,
                k as f32 * s.storey + 0.3,
                (z0 + z1) / 2.0 + 0.6,
            ));
        }
        // a yard behind: a fence along the back with a gate, a shed beside the houses
        let back = if dir > 0.0 { z0 - 3.0 } else { z1 + 3.0 };
        if p.kind != Kind::Metal && p.w < 13.0 {
            fence(b, x, back, x + p.w, back, &[p.w / 2.0]);
            if rng.chance(0.5) {
                let sx = x + p.w + GAP / 2.0;
                shed(
                    b,
                    sx,
                    back + dir * -0.5,
                    if dir > 0.0 { Side::MaxZ } else { Side::MinZ },
                    Style::pick(Kind::Frame, p.look + 2),
                );
            }
        }
        x += p.w + GAP;
    }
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
    // the shaft's collar, boarded over
    b.block(x - 1.6, 0.0, z - 1.6, x + 1.6, 0.3, z + 1.6, PLANK_DARK);
    b.ladder(vec3(x + 1.4, 0.0, z + 2.6), vec3(0.0, 0.0, 1.0), h + 0.3);
    b.loot.push(vec3(x - 1.4, h + 0.6, z - 1.4));
    b.loot.push(vec3(x + 1.0, 10.6, z - 1.0));
    // the winding house beside it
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
    b.cbox(x + 11.5, z - 2.4, 1.6, 1.6, 0.0, 1.2, pal::DARK);
    b.loot.push(vec3(x + 9.0, 0.3, z - 0.5));
}

/// A wagon: a bed on four wheels.
fn wagon(b: &mut MapBuilder, x: f32, z: f32) {
    b.cbox(x, z, 3.6, 1.8, 0.6, 0.9, PLANK);
    for (dx, dz) in [(-1.2, -1.0), (1.2, -1.0), (-1.2, 1.0), (1.2, 1.0)] {
        b.cbox(x + dx, z + dz, 0.9, 0.15, 0.0, 0.9, PLANK_DARK);
    }
}

/// Copper Gulch: the main street west to east, two rows of buildings in their own looks,
/// the headframe and the ore bin behind the northern row, rails to the adits in the mesa.
pub fn mining_town(b: &mut MapBuilder, l: Lot, rng: &mut Rng, adits: &[f32]) {
    let street = l.cz();
    let half = 6.0;
    let north_face = street - half - 2.6;
    let south_face = street + half + 2.6;
    row(b, rng, &north_row(), l.x0 + 8.0, north_face, Side::MaxZ);
    row(b, rng, &south_row(), l.x0 + 8.0, south_face, Side::MinZ);
    // the street: a well in the middle, troughs and hitching rails at the porches, wagons
    well(b, l.cx() - 4.0, street);
    for (k, x) in [l.x0 + 30.0, l.x0 + 86.0, l.x0 + 128.0]
        .into_iter()
        .enumerate()
    {
        let (z, along) = if k % 2 == 0 {
            (street - half + 0.8, true)
        } else {
            (street + half - 0.8, true)
        };
        hitch(b, x, z, along, 3.4);
        trough(b, x + 3.6, z + if k % 2 == 0 { 0.2 } else { -0.2 }, true);
    }
    for k in 0..4 {
        let x = l.x0 + 22.0 + k as f32 * 38.0 + rng.range(-4.0, 4.0);
        let z = street + rng.range(-2.5, 2.5);
        if k % 2 == 0 {
            wagon(b, x, z);
        } else {
            b.barrel(x, z, pal::RUST);
            b.barrel(x + 0.8, z + 0.4, pal::RUST);
        }
    }
    // the dirt street itself
    b.decal(
        l.x0,
        street - half,
        l.x1,
        street + half,
        0.01,
        [170, 134, 98],
    );
    // behind the northern row: the headframe over the shaft, the ore bin, rails to the adits
    let back = north_face - 13.0;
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
        // a mine cart on its rails, tailings (a low heap) beside the mouth
        let cz = l.z0 + rng.range(6.0, 14.0);
        b.cbox(x, cz, 1.3, 2.0, 0.2, 1.0, pal::RUST);
        b.loot.push(vec3(x + 1.3, 0.3, cz));
        b.cbox(x + 5.0, l.z0 + 5.0, 6.0, 4.0, 0.0, 1.3, [128, 100, 84]);
        b.cbox(x + 6.5, l.z0 + 8.0, 3.5, 3.0, 0.0, 0.8, [120, 94, 78]);
    }
    // a corral on the east end, behind the southern row
    let (cx0, cz0) = (l.x1 - 40.0, south_face + 20.0);
    fence(b, cx0, cz0, cx0 + 24.0, cz0, &[]);
    fence(b, cx0, cz0 + 16.0, cx0 + 24.0, cz0 + 16.0, &[10.0]);
    fence(b, cx0, cz0, cx0, cz0 + 16.0, &[]);
    fence(b, cx0 + 24.0, cz0, cx0 + 24.0, cz0 + 16.0, &[]);
    trough(b, cx0 + 12.0, cz0 + 4.0, true);
    // a few things lying about the street
    for k in 0..4 {
        b.loot
            .push(vec3(l.x0 + 12.0 + k as f32 * 42.0, 0.3, street + 1.5));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Both rows fit the town's pad with room to spare.
    #[test]
    fn the_rows_fit_the_pad() {
        for row in [north_row(), south_row()] {
            let len: f32 = row.iter().map(|p| p.w + GAP).sum::<f32>() + 8.0;
            assert!(len < 170.0 - 10.0, "a row of {len} m");
        }
    }
}
