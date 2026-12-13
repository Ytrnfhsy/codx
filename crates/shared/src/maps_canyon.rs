//! «Каньйон» — the battle royale's second map, a 2 × 2 km desert (see docs/maps/canyon.md).
//!
//! For now a flat stretch of sand: the map is known by both ends of the game and can be
//! asked for; its ground comes next.

use crate::map::{Map, MapBuilder, MapId, Spawn};
use crate::terrain::Heightmap;
use glam::{vec2, vec3};
use std::f32::consts::PI;
use std::sync::Arc;

/// Half the playable size (m).
pub const HALF: f32 = 1000.0;
/// Height map spacing (m).
const CELL: f32 = 2.0;

pub fn canyon() -> Map {
    let m = Heightmap::flat(vec2(-HALF, -HALF), vec2(HALF, HALF), CELL, 30.0);
    let mut b = MapBuilder::new();
    let (lo, hi, t) = (-HALF, HALF, 1.0);
    b.clip(lo - t, -20.0, lo - t, hi + t, 300.0, lo);
    b.clip(lo - t, -20.0, hi, hi + t, 300.0, hi + t);
    b.clip(lo - t, -20.0, lo, lo, 300.0, hi);
    b.clip(hi, -20.0, lo, hi + t, 300.0, hi);
    let spawns = |x: f32, yaw: f32| -> Vec<Spawn> {
        (0..9)
            .map(|k| Spawn {
                pos: vec3(x + (k % 3) as f32 * 6.0, 30.05, (k / 3) as f32 * 6.0),
                yaw,
            })
            .collect()
    };
    let loot = (0..64)
        .map(|k| {
            vec3(
                (k % 8) as f32 * 40.0 - 140.0,
                30.05,
                (k / 8) as f32 * 40.0 - 140.0,
            )
        })
        .collect();
    Map {
        id: MapId::Canyon,
        name: "Каньйон",
        min: vec2(-HALF, -HALF),
        max: vec2(HALF, HALF),
        boxes: b.boxes,
        ladders: b.ladders,
        spawns: [spawns(-60.0, -PI / 2.0), spawns(60.0, PI / 2.0)],
        bomb: vec3(0.0, 30.0, 0.0),
        sites: [vec3(-200.0, 30.0, 0.0), vec3(200.0, 30.0, 0.0)],
        sky: [196, 206, 214],
        fog: [222, 204, 172],
        tint: [1.04, 1.0, 0.94],
        terrain: Some(Arc::new(m)),
        loot,
        nav_detail: Vec::new(),
        car_spots: Vec::new(),
        doors: b.doors,
    }
}
