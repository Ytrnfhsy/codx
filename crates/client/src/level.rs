//! The static level, ready to draw: small maps are a single mesh; big terrain maps are cut
//! into 64 m tiles, each with its share of the boxes and the ground at several levels of
//! detail, so a frame only draws what is in view and close enough to see through the fog.

use crate::mesh::{MeshBuilder, ToonMesh, OUTLINE};
use macroquad::models::Vertex;
use macroquad::prelude::*;
use toon_shared::map::{Map, MapBox};
use toon_shared::rng::Rng;
use toon_shared::terrain::{fbm, paint, Heightmap};

/// Tile size in grid cells (on terrain maps).
const TILE_CELLS: usize = 32;
/// Grid steps of the ground's levels of detail.
const LODS: [usize; 4] = [1, 2, 4, 8];
/// Fog on terrain maps: (starts, opaque).
pub const TERRAIN_FOG: (f32, f32) = (90.0, 330.0);
/// The level's outlines fade out between these distances (m): only where the fog
/// swallows everything anyway.
const OUTLINE_FADE: (f32, f32) = (170.0, 260.0);
/// Fog on the small maps.
pub const ARENA_FOG: (f32, f32) = (55.0, 230.0);

/// The largest piece (m) paint on the ground is drawn in (`boxes_mesh`).
const DECAL_CELL: f32 = 4.0;

/// Mesh of a set of map boxes (with outlines if `outlines`).
pub fn boxes_mesh<'a>(
    boxes: impl Iterator<Item = &'a MapBox>,
    seed: u64,
    outlines: bool,
) -> ToonMesh {
    let mut m = ToonMesh::new();
    let _ = seed;
    let mut decal_layer = 0;
    for b in boxes {
        if !b.visible {
            continue;
        }
        // tiny colour variation per box for a hand-painted feel
        let j = b.shade as f32;
        let c = [
            (b.color[0] as f32 + j).clamp(0.0, 255.0) as u8,
            (b.color[1] as f32 + j).clamp(0.0, 255.0) as u8,
            (b.color[2] as f32 + j * 0.8).clamp(0.0, 255.0) as u8,
        ];
        let size = b.max - b.min;
        if !b.solid && size.y <= 0.035 && b.min.y < 0.3 {
            // flat paint on the ground: just the top face, drawn as a decal. Paint
            // laid over paint is told apart by its own height; the few millimetres on top
            // (cycling, never adding up over a whole map's worth of decals: that once put
            // a road half a metre up in the air) only keep same-height decals apart
            decal_layer = (decal_layer + 1) % 4;
            let y = b.max.y + 0.002 + decal_layer as f32 * 0.001;
            let col = crate::mesh::shade(c, Vec3::Y);
            // its layer for the shader (paint higher up lies over paint lower down)
            let layer = 1.0
                + (b.max.y.max(0.0) * 100.0).round().min(12.0) * 0.5
                + decal_layer as f32 * 0.12;
            // in pieces of `DECAL_CELL` at most: the shader draws paint nearer by the
            // square of the distance at each corner, and in between a big sheet takes the
            // far corners' (metres) where it should take a near point's (centimetres),
            // and lies over the sleepers, pads and outlines on it
            let (nx, nz) = (
                (size.x / DECAL_CELL).ceil().max(1.0) as usize,
                (size.z / DECAL_CELL).ceil().max(1.0) as usize,
            );
            for i in 0..nx {
                let x0 = b.min.x + size.x * i as f32 / nx as f32;
                let x1 = b.min.x + size.x * (i + 1) as f32 / nx as f32;
                for k in 0..nz {
                    let z0 = b.min.z + size.z * k as f32 / nz as f32;
                    let z1 = b.min.z + size.z * (k + 1) as f32 / nz as f32;
                    m.decals.add_quad_ex(
                        [
                            vec3(x0, y, z0),
                            vec3(x0, y, z1),
                            vec3(x1, y, z1),
                            vec3(x1, y, z0),
                        ],
                        col,
                        Vec3::Y,
                        crate::textures::material_for(b.color),
                    );
                    if let Some(ch) = m.decals.chunks.last_mut() {
                        let n = ch.verts.len();
                        for v in &mut ch.verts[n - 4..] {
                            v.normal.w = -layer;
                        }
                    }
                }
            }
            continue;
        }
        m.fill
            .add_aabb(b.min, b.max, c, crate::textures::material_for(b.color));
        // tree crowns and bushes (green things you can walk through, off the ground)
        // sway in the wind: the shader moves vertices marked in the normal's w
        let [r, g, bl] = b.color.map(|v| v as f32);
        let leafy = !b.solid && b.min.y > 0.3 && size.y > 0.5 && g > r * 1.2 && g > bl * 1.2;
        if leafy {
            if let Some(ch) = m.fill.chunks.last_mut() {
                let n = ch.verts.len();
                for v in &mut ch.verts[n - 24..] {
                    v.normal.w = 1.0;
                }
            }
        }
        let is_ground = b.min.y < -0.5 && size.x > 20.0;
        if outlines && b.solid && !is_ground && size.min_element() > 0.15 {
            let w = Vec3::splat(0.045);
            m.outline
                .add_outline_box((b.min + b.max) * 0.5, size * 0.5 + w, OUTLINE);
        }
    }
    m
}

/// The water over one tile: only where the ground is under it, lighter and clearer in the
/// shallows, and each vertex knows how close the shore is (for the foam).
fn water_mesh(m: &Heightmap, i0: usize, j0: usize) -> MeshBuilder {
    const STEP: usize = 2;
    let mut w = MeshBuilder::new();
    let vert = |i: usize, j: usize| {
        let p = m.point(i.min(m.w - 1), j.min(m.h - 1));
        let depth = m.water - p.y;
        let k = (depth / 2.4).clamp(0.0, 1.0);
        let mix = |a: f32, b: f32| (a + (b - a) * k) as u8;
        Vertex {
            position: vec3(p.x, m.water, p.z),
            // how close the shore is: 1 at the water's edge, 0 from half a metre deep
            uv: vec2((1.0 - depth / 0.5).clamp(0.0, 1.0), 0.0),
            color: [
                mix(124.0, 54.0),
                mix(198.0, 118.0),
                mix(212.0, 172.0),
                mix(150.0, 222.0),
            ],
            normal: Vec4::ZERO,
        }
    };
    let mut j = j0;
    while j < (j0 + TILE_CELLS).min(m.h - 1) {
        let mut i = i0;
        while i < (i0 + TILE_CELLS).min(m.w - 1) {
            let (i1, j1) = (i + STEP, j + STEP);
            let v = [vert(i, j), vert(i, j1), vert(i1, j1), vert(i1, j)];
            // (dry land: no water to draw; a little margin so the edge is under the sand)
            let wet = [(i, j), (i, j1), (i1, j1), (i1, j)]
                .iter()
                .any(|&(a, b)| m.at(a as i64, b as i64) < m.water + 0.15);
            if wet {
                w.add_indexed(&v, &[0, 1, 2, 0, 2, 3]);
            }
            i += STEP;
        }
        j += STEP;
    }
    w
}

/// Tufts of grass over one chunk of natural ground: two crossed blades each, rooted in
/// the ground's own colour and lighter at the tips. The tips are marked (normal.w = 2,
/// their height in texcoord.y) so that the shader sways them and sinks them far away.
fn grass_chunk(
    m: &Heightmap,
    world: &toon_shared::physics::World,
    ci: usize,
    cj: usize,
    density: u8,
) -> MeshBuilder {
    let mut out = MeshBuilder::new();
    let mut rng = Rng::new((cj * 4099 + ci) as u64 + 17);
    let per_cell = if density >= 2 { 8 } else { 4 };
    for j in cj * GRASS_CHUNK..((cj + 1) * GRASS_CHUNK).min(m.h - 1) {
        for i in ci * GRASS_CHUNK..((ci + 1) * GRASS_CHUNK).min(m.w - 1) {
            let cover = m.paint_at(i as i64, j as i64);
            if !matches!(cover, paint::AUTO | paint::FOREST | paint::MEADOW) {
                // (keep the dice rolling the same whatever is skipped)
                continue;
            }
            let base = ground_color(m, i, j);
            // rock and snow grow nothing
            if (base[1] as f32) < base[0] as f32 * 1.12 {
                continue;
            }
            let corner = m.point(i, j);
            for _ in 0..per_cell {
                let x = corner.x + rng.f32() * m.cell;
                let z = corner.z + rng.f32() * m.cell;
                let a = rng.range(0.0, std::f32::consts::PI);
                let h = rng.range(0.3, 0.62) * if cover == paint::MEADOW { 1.25 } else { 1.0 };
                let y = m.height(x, z);
                if y < m.water + 0.25 || m.slope(x, z) > 0.7 {
                    continue;
                }
                // not through a floor or a porch standing here
                if world
                    .floor_below(vec3(x, y + 2.5, z), 2.42)
                    .is_some_and(|f| f > y + 0.05)
                {
                    continue;
                }
                let shade = rng.range(0.9, 1.06);
                let tip = [
                    (base[0] as f32 * 1.02 * shade).min(255.0) as u8,
                    (base[1] as f32 * 1.1 * shade).min(255.0) as u8,
                    (base[2] as f32 * 0.98 * shade).min(255.0) as u8,
                    255,
                ];
                let root = [
                    (base[0] as f32 * 0.86) as u8,
                    (base[1] as f32 * 0.9) as u8,
                    (base[2] as f32 * 0.86) as u8,
                    255,
                ];
                let lean = vec3(rng.range(-0.1, 0.1), 0.0, rng.range(-0.1, 0.1));
                for d in [vec3(a.cos(), 0.0, a.sin()), vec3(-a.sin(), 0.0, a.cos())] {
                    let w = d * 0.13;
                    let p = vec3(x, y - 0.03, z);
                    let top = p + vec3(0.0, h, 0.0) + lean;
                    let v = |position: Vec3, color: [u8; 4], tipness: f32| Vertex {
                        position,
                        uv: vec2(0.0, h * tipness.min(1.0)),
                        color,
                        normal: Vec3::Y.extend(tipness),
                    };
                    out.add_indexed(
                        &[
                            v(p - w, root, 0.0),
                            v(p + w, root, 0.0),
                            v(top + w * 0.12 + d * 0.1, tip, 2.0),
                            v(top - w * 0.12 + d * 0.1, tip, 2.0),
                        ],
                        &[0, 1, 2, 0, 2, 3],
                    );
                }
            }
        }
    }
    out
}

struct Tile {
    min: Vec3,
    max: Vec3,
    /// The ground's own height range here (terrain maps).
    ground_y: (f32, f32),
    /// Boxes up close (with outlines and small details).
    near: ToonMesh,
    /// The same boxes far away: big shapes only, no outlines.
    far: ToonMesh,
    /// The ground, one mesh per level of detail.
    ground: Vec<MeshBuilder>,
    /// Water surface over this tile.
    water: Option<MeshBuilder>,
}

impl Tile {
    fn empty() -> Tile {
        Tile {
            min: Vec3::ZERO,
            max: Vec3::ZERO,
            ground_y: (0.0, 0.0),
            near: ToonMesh::new(),
            far: ToonMesh::new(),
            ground: Vec::new(),
            water: None,
        }
    }
}

/// A painted top-down map of a big terrain map (for the minimap).
pub struct MapImage {
    pub tex: Texture2D,
    /// World (x, z) of the image's top-left corner and its size in metres.
    pub origin: Vec2,
    pub size: f32,
}

/// Grass is built in chunks of this many grid cells, only near the camera.
const GRASS_CHUNK: usize = 16;
/// Chunks whose middle is this near are drawn (the blades shrink into the ground a
/// little before that, so they do not pop).
const GRASS_RANGE: f32 = 58.0;

pub struct Level {
    /// The ground under a big map (for the grass).
    hm: Option<std::sync::Arc<Heightmap>>,
    /// Grass chunks built so far, and the density they were built for.
    grass: std::cell::RefCell<(u8, std::collections::HashMap<(usize, usize), MeshBuilder>)>,
    tiles: Vec<Tile>,
    pub terrain: bool,
    pub image: Option<MapImage>,
    /// Bounds of everything drawn.
    pub min: Vec3,
    pub max: Vec3,
    /// The tiles' grid: corner (x, z), size (m), columns and rows.
    origin: Vec2,
    size: f32,
    tw: usize,
    th: usize,
    /// The ground's colour at each grid point (terrain maps).
    colors: Vec<[u8; 3]>,
    /// The tiles built again since the level was built (something broke there): the
    /// map made whole again rebuilds only these (`mend`).
    changed: std::collections::BTreeSet<usize>,
}

/// Small maps are cut into tiles this big (m): something breaking rebuilds only its own.
const ARENA_TILE: f32 = 24.0;

/// Colour of the ground at grid point (i, j).
fn ground_color(m: &Heightmap, i: usize, j: usize) -> [u8; 3] {
    if m.biome == toon_shared::terrain::Biome::Desert {
        return desert_color(m, i, j);
    }
    let p = m.point(i, j);
    let n = m.normal(p.x, p.z);
    let slope = (1.0 - n.y * n.y).max(0.0).sqrt() / n.y.max(1e-3);
    let grass = [118.0, 172.0, 82.0];
    let base: [f32; 3] = match m.paint_at(i as i64, j as i64) {
        paint::ROAD => [178.0, 150.0, 106.0],
        paint::DIRT => [170.0, 158.0, 116.0],
        paint::PAVED => [170.0, 166.0, 158.0],
        paint::SAND => [228.0, 208.0, 152.0],
        paint::FIELD_A => [212.0, 184.0, 92.0],
        paint::FIELD_B => [160.0, 172.0, 78.0],
        paint::FOREST => [88.0, 140.0, 72.0],
        paint::MEADOW => [146.0, 190.0, 92.0],
        _ => grass,
    };
    let natural = matches!(
        m.paint_at(i as i64, j as i64),
        paint::AUTO | paint::FOREST | paint::MEADOW
    );
    let mut c = base;
    let mix = |c: &mut [f32; 3], to: [f32; 3], k: f32| {
        for q in 0..3 {
            c[q] += (to[q] - c[q]) * k.clamp(0.0, 1.0);
        }
    };
    if natural {
        // bare rock on steep slopes, snow on the peaks
        mix(&mut c, [134.0, 128.0, 120.0], (slope - 0.55) / 0.35);
        if slope < 0.8 {
            mix(&mut c, [236.0, 240.0, 244.0], (p.y - 52.0) / 6.0);
        }
        // greener in the valleys, drier up high
        mix(&mut c, [150.0, 160.0, 96.0], (p.y - 18.0) / 40.0 * 0.6);
    }
    if p.y < m.water + 0.2 {
        // wet sand and mud under the water
        mix(&mut c, [150.0, 140.0, 104.0], 0.8);
    }
    let v = 0.92 + 0.16 * fbm(91, p.x / 9.0, p.z / 9.0, 2);
    [
        (c[0] * v).min(255.0) as u8,
        (c[1] * v).min(255.0) as u8,
        (c[2] * v).min(255.0) as u8,
    ]
}

/// Colour of desert ground at grid point (i, j): sand on the flat, red rock on the
/// steep (its slope taken over two cells: walls shade evenly), ochre up on the mesas,
/// damp sand by the water. Nothing grows
/// on it (grass needs green ground).
fn desert_color(m: &Heightmap, i: usize, j: usize) -> [u8; 3] {
    let p = m.point(i, j);
    let n = m.shade_normal(p.x, p.z);
    let slope = (1.0 - n.y * n.y).max(0.0).sqrt() / n.y.max(1e-3);
    let cover = m.paint_at(i as i64, j as i64);
    let mut c: [f32; 3] = match cover {
        paint::ROAD => [186.0, 150.0, 110.0],
        paint::DIRT => [198.0, 166.0, 120.0],
        paint::PAVED => [128.0, 124.0, 120.0],
        paint::SAND => [236.0, 212.0, 162.0],
        // cracked clay: paler, with the darker mottling of its plates
        paint::CLAY => {
            let plate = fbm(93, p.x / 3.2, p.z / 3.2, 2);
            let k = 0.9 + 0.22 * plate;
            [226.0 * k, 184.0 * k, 142.0 * k]
        }
        paint::GRAVEL => {
            // warm stony ground, speckled
            let k = 0.9 + 0.2 * fbm(95, p.x / 2.4, p.z / 2.4, 2);
            [182.0 * k, 152.0 * k, 118.0 * k]
        }
        _ => [224.0, 192.0, 140.0],
    };
    let mix = |c: &mut [f32; 3], to: [f32; 3], k: f32| {
        for q in 0..3 {
            c[q] += (to[q] - c[q]) * k.clamp(0.0, 1.0);
        }
    };
    if cover == paint::AUTO || cover == paint::SAND {
        // ochre up on the mesas
        mix(&mut c, [204.0, 146.0, 92.0], (p.y - 58.0) / 24.0);
        // red rock where it is steep, darker lower down the walls (no bands of strata in
        // the vertices' colours: on the 2 m grid they would come out as a zigzag)
        let low = ((p.y - m.water) / 40.0).clamp(0.0, 1.0);
        let rock = [158.0 + 22.0 * low, 80.0 + 14.0 * low, 56.0 + 8.0 * low];
        mix(&mut c, rock, (slope - 0.4) / 0.5);
    }
    if p.y < m.water + 0.6 {
        mix(&mut c, [176.0, 154.0, 116.0], 0.8);
    }
    let v = 0.93 + 0.14 * fbm(91, p.x / 9.0, p.z / 9.0, 2);
    [
        (c[0] * v).min(255.0) as u8,
        (c[1] * v).min(255.0) as u8,
        (c[2] * v).min(255.0) as u8,
    ]
}

/// Ground of one tile at grid step `s`: the same triangle split as `Heightmap::height`,
/// with a skirt round the edge that hides cracks against coarser neighbours.
fn ground_mesh(m: &Heightmap, colors: &[[u8; 3]], i0: usize, j0: usize, s: usize) -> MeshBuilder {
    let n = TILE_CELLS / s;
    let mut verts = Vec::with_capacity((n + 1) * (n + 1) + 8 * n);
    let mut idx: Vec<u16> = Vec::with_capacity(n * n * 6 + 24 * n);
    // no detail texture: on long slopes it turns into contour-line moiré
    let detail = (0u8, 1.0f32);
    let vert = |i: usize, j: usize, drop: f32| -> Vertex {
        let (i, j) = (i.min(m.w - 1), j.min(m.h - 1));
        let p = m.point(i, j);
        let nrm = m.shade_normal(p.x, p.z);
        let mut col = crate::mesh::shade(colors[j * m.w + i], nrm);
        col[3] = 255;
        Vertex {
            position: p - Vec3::Y * drop,
            uv: vec2(detail.0 as f32, detail.1),
            color: col,
            normal: nrm.extend(0.0),
        }
    };
    for b in 0..=n {
        for a in 0..=n {
            verts.push(vert(i0 + a * s, j0 + b * s, 0.0));
        }
    }
    let at = |a: usize, b: usize| (b * (n + 1) + a) as u16;
    for b in 0..n {
        for a in 0..n {
            let (v00, v10, v01, v11) = (at(a, b), at(a + 1, b), at(a, b + 1), at(a + 1, b + 1));
            // (the same split as the ground's height: `Heightmap::flipped`)
            let (gi, gj) = ((i0 + a * s) as i64, (j0 + b * s) as i64);
            if m.flipped(gi, gj, s as i64) {
                idx.extend_from_slice(&[v00, v10, v01, v10, v11, v01]);
            } else {
                idx.extend_from_slice(&[v00, v10, v11, v00, v11, v01]);
            }
        }
    }
    // skirts
    let drop = 1.5 * s as f32;
    let edges: [Box<dyn Fn(usize) -> (usize, usize)>; 4] = [
        Box::new(|k| (k, 0)),
        Box::new(|k| (k, n)),
        Box::new(|k| (0, k)),
        Box::new(|k| (n, k)),
    ];
    for e in edges.iter() {
        let start = verts.len() as u16;
        for k in 0..=n {
            let (a, b) = e(k);
            let mut v = vert(i0 + a * s, j0 + b * s, drop);
            v.color = verts[at(a, b) as usize].color;
            verts.push(v);
        }
        for k in 0..n {
            let (a0, b0) = e(k);
            let (a1, b1) = e(k + 1);
            let (t0, t1) = (at(a0, b0), at(a1, b1));
            let (d0, d1) = (start + k as u16, start + k as u16 + 1);
            idx.extend_from_slice(&[t0, t1, d1, t0, d1, d0]);
        }
    }
    let mut mb = MeshBuilder::new();
    mb.add_indexed(&verts, &idx);
    mb
}

/// Paints the minimap: ground colours with hill shading, water, buildings and woods.
fn map_image(map: &Map, m: &Heightmap, colors: &[[u8; 3]]) -> MapImage {
    let (lo, hi) = m.bounds();
    let size = (hi - lo).max_element();
    // about 2 m a pixel, up to 1024 pixels
    let n = ((size / 2.0) as usize).next_power_of_two().clamp(512, 1024);
    let px = size / n as f32;
    let mut img = vec![0u8; n * n * 4];
    let light = vec3(-0.5, 0.75, -0.45).normalize();
    for y in 0..n {
        for x in 0..n {
            let wx = lo.x + (x as f32 + 0.5) * px;
            let wz = lo.y + (y as f32 + 0.5) * px;
            let (i, j) = m.index_of(wx, wz).unwrap_or((0, 0));
            let h = m.height(wx, wz);
            let mut c = colors[j * m.w + i].map(|v| v as f32);
            if h < m.water {
                let deep = ((m.water - h) / 1.2).clamp(0.3, 1.0);
                c = [
                    c[0] + (70.0 - c[0]) * deep,
                    c[1] + (130.0 - c[1]) * deep,
                    c[2] + (180.0 - c[2]) * deep,
                ];
            } else {
                let k = 0.8 + 0.35 * m.normal(wx, wz).dot(light);
                c = c.map(|v| v * k);
            }
            let o = (y * n + x) * 4;
            img[o] = c[0].min(255.0) as u8;
            img[o + 1] = c[1].min(255.0) as u8;
            img[o + 2] = c[2].min(255.0) as u8;
            img[o + 3] = 255;
        }
    }
    let mut fill = |b: &MapBox, col: [u8; 3]| {
        let x0 = ((b.min.x - lo.x) / px).floor().max(0.0) as usize;
        let x1 = ((b.max.x - lo.x) / px).ceil().min(n as f32) as usize;
        let y0 = ((b.min.z - lo.y) / px).floor().max(0.0) as usize;
        let y1 = ((b.max.z - lo.y) / px).ceil().min(n as f32) as usize;
        for y in y0..y1 {
            for x in x0..x1 {
                let o = (y * n + x) * 4;
                img[o..o + 3].copy_from_slice(&col);
            }
        }
    };
    // tree crowns first, then the buildings over them
    for b in map.boxes.iter().filter(|b| b.visible && !b.solid) {
        let s = b.max - b.min;
        if s.x > 1.5 && s.y > 0.5 {
            fill(b, toon_shared::map::shade(b.color, 0.7));
        }
    }
    for b in map.boxes.iter().filter(|b| b.visible && b.solid) {
        let s = b.max - b.min;
        if s.x.min(s.z) > 0.25 && s.y > 0.3 && s.x.max(s.z) > 2.0 {
            let k = 0.75 + ((b.max.y - m.height(b.min.x, b.min.z)) / 12.0).clamp(0.0, 0.35);
            fill(b, toon_shared::map::shade([180, 178, 172], k));
        }
    }
    let tex = Texture2D::from_rgba8(n as u16, n as u16, &img);
    tex.set_filter(FilterMode::Linear);
    MapImage {
        tex,
        origin: lo,
        size,
    }
}

impl Level {
    pub fn build(map: &Map) -> Level {
        Self::build_hiding(map, &|_| false)
    }

    fn tile_of(&self, p: Vec3) -> usize {
        let ti = (((p.x - self.origin.x) / self.size).floor() as i64).clamp(0, self.tw as i64 - 1)
            as usize;
        let tj = (((p.z - self.origin.y) / self.size).floor() as i64).clamp(0, self.th as i64 - 1)
            as usize;
        tj * self.tw + ti
    }

    /// The meshes of one tile's boxes (minus the hidden ones) and their bounds.
    fn tile_meshes(
        &self,
        map: &Map,
        t: usize,
        hidden: &dyn Fn(usize) -> bool,
    ) -> (ToonMesh, ToonMesh, Vec3, Vec3) {
        let group: Vec<&MapBox> = map
            .boxes
            .iter()
            .enumerate()
            .filter(|(i, b)| b.visible && !hidden(*i) && self.tile_of((b.min + b.max) * 0.5) == t)
            .map(|(_, b)| b)
            .collect();
        let (mut lo, mut hi) = (Vec3::splat(f32::MAX), Vec3::splat(f32::MIN));
        for b in &group {
            lo = lo.min(b.min);
            hi = hi.max(b.max);
        }
        let seed = t as u64 + 3;
        let near = boxes_mesh(group.iter().copied(), seed, true);
        let far = if self.terrain {
            boxes_mesh(
                group.iter().copied().filter(|b| {
                    let s = b.max - b.min;
                    s.x * s.y * s.z > 1.0 && s.min_element() > 0.2
                }),
                seed,
                false,
            )
        } else {
            ToonMesh::new()
        };
        let (mut near, mut far) = (near, far);
        near.freeze();
        far.freeze();
        (near, far, lo, hi)
    }

    /// Builds the level leaving out some boxes (pieces still falling).
    pub fn build_hiding(map: &Map, hidden: &dyn Fn(usize) -> bool) -> Level {
        let mut level = Level {
            hm: map.terrain.clone(),
            grass: Default::default(),
            tiles: Vec::new(),
            terrain: map.terrain.is_some(),
            image: None,
            min: Vec3::splat(f32::MAX),
            max: Vec3::splat(f32::MIN),
            origin: map.min - Vec2::splat(4.0),
            size: ARENA_TILE,
            tw: 1,
            th: 1,
            colors: Vec::new(),
            changed: Default::default(),
        };
        let Some(m) = map.terrain.as_deref() else {
            let span = map.max - map.min + Vec2::splat(8.0);
            level.tw = (span.x / ARENA_TILE).ceil().max(1.0) as usize;
            level.th = (span.y / ARENA_TILE).ceil().max(1.0) as usize;
            for t in 0..level.tw * level.th {
                let (near, far, lo, hi) = level.tile_meshes(map, t, hidden);
                level.tiles.push(Tile {
                    min: lo,
                    max: hi,
                    ground_y: (0.0, 0.0),
                    near,
                    far,
                    ground: Vec::new(),
                    water: None,
                });
                if lo.x <= hi.x {
                    level.min = level.min.min(lo);
                    level.max = level.max.max(hi);
                }
            }
            level.min.y = level.min.y.max(-1.0);
            return level;
        };
        level.colors = (0..m.h)
            .flat_map(|j| (0..m.w).map(move |i| (i, j)))
            .map(|(i, j)| ground_color(m, i, j))
            .collect();
        level.tw = (m.w - 1).div_ceil(TILE_CELLS);
        level.th = (m.h - 1).div_ceil(TILE_CELLS);
        level.size = TILE_CELLS as f32 * m.cell;
        level.origin = m.origin;
        for tj in 0..level.th {
            for ti in 0..level.tw {
                let t = tj * level.tw + ti;
                let (near, far, blo, bhi) = level.tile_meshes(map, t, hidden);
                let mut tile = Tile {
                    min: Vec3::ZERO,
                    max: Vec3::ZERO,
                    ground_y: (0.0, 0.0),
                    near,
                    far,
                    ground: Vec::new(),
                    water: None,
                };
                level.ground_of(m, ti, tj, &mut tile);
                tile.min = tile.min.min(blo);
                tile.max = tile.max.max(bhi);
                level.min = level.min.min(tile.min);
                level.max = level.max.max(tile.max);
                level.tiles.push(tile);
            }
        }
        level.image = Some(map_image(map, m, &level.colors));
        level
    }

    /// (Re)builds a tile's ground meshes and water, and its bounds from the ground.
    fn ground_of(&self, m: &Heightmap, ti: usize, tj: usize, tile: &mut Tile) {
        let (i0, j0) = (ti * TILE_CELLS, tj * TILE_CELLS);
        tile.ground = LODS
            .iter()
            .map(|&s| {
                let mut g = ground_mesh(m, &self.colors, i0, j0, s);
                g.freeze();
                g
            })
            .collect();
        let mut lo = vec3(
            m.origin.x + i0 as f32 * m.cell,
            f32::MAX,
            m.origin.y + j0 as f32 * m.cell,
        );
        let mut hi = vec3(lo.x + self.size, f32::MIN, lo.z + self.size);
        let mut wet = false;
        for j in j0..=(j0 + TILE_CELLS).min(m.h - 1) {
            for i in i0..=(i0 + TILE_CELLS).min(m.w - 1) {
                let y = m.at(i as i64, j as i64);
                lo.y = lo.y.min(y);
                hi.y = hi.y.max(y);
                wet |= y < m.water;
            }
        }
        tile.water = wet.then(|| {
            hi.y = hi.y.max(m.water);
            let mut w = water_mesh(m, i0, j0);
            w.freeze();
            w
        });
        tile.ground_y = (lo.y, hi.y);
        tile.min = lo;
        tile.max = hi;
    }

    /// Something broke: the tiles holding these points (the middles of the boxes that
    /// went or came) are built again, without the hidden boxes (pieces still on their way
    /// down).
    pub fn rebuild(&mut self, map: &Map, points: &[Vec3], hidden: &dyn Fn(usize) -> bool) {
        let mut tiles: Vec<usize> = points.iter().map(|p| self.tile_of(*p)).collect();
        tiles.sort_unstable();
        tiles.dedup();
        self.changed.extend(tiles.iter().copied());
        for t in tiles {
            let (ti, tj) = (t % self.tw, t / self.tw);
            let (near, far, lo, hi) = self.tile_meshes(map, t, hidden);
            let tile = &mut self.tiles[t];
            tile.near = near;
            tile.far = far;
            if self.terrain {
                let base_lo = vec3(
                    self.origin.x + ti as f32 * self.size,
                    tile.ground_y.0,
                    self.origin.y + tj as f32 * self.size,
                );
                let base_hi = vec3(
                    base_lo.x + self.size,
                    tile.ground_y.1,
                    base_lo.z + self.size,
                );
                tile.min = base_lo.min(lo);
                tile.max = base_hi.max(hi);
            } else {
                tile.min = lo;
                tile.max = hi;
            }
            if lo.x <= hi.x {
                self.min = self.min.min(lo);
                self.max = self.max.max(hi);
            }
        }
    }

    /// The ground was dented around `c` (radius `r`): its colours and the tiles there are
    /// built again.
    pub fn rebuild_ground(&mut self, map: &Map, c: Vec3, r: f32) {
        let Some(m) = map.terrain.as_deref() else {
            return;
        };
        self.hm = map.terrain.clone();
        let n = (r / m.cell).ceil() as i64 + 2;
        if let Some((ci, cj)) = m.index_of(c.x, c.z) {
            for j in (cj as i64 - n).max(0)..=(cj as i64 + n).min(m.h as i64 - 1) {
                for i in (ci as i64 - n).max(0)..=(ci as i64 + n).min(m.w as i64 - 1) {
                    let (i, j) = (i as usize, j as usize);
                    self.colors[j * m.w + i] = ground_color(m, i, j);
                }
            }
        }
        let (a, b) = (
            self.tile_of(c - Vec3::splat(r + m.cell)),
            self.tile_of(c + Vec3::splat(r + m.cell)),
        );
        for tj in a / self.tw..=b / self.tw {
            for ti in a % self.tw..=b % self.tw {
                let t = tj * self.tw + ti;
                self.changed.insert(t);
                let mut tile = std::mem::replace(&mut self.tiles[t], Tile::empty());
                let (bmin, bmax) = (tile.min, tile.max);
                self.ground_of(m, ti, tj, &mut tile);
                tile.min = tile.min.min(bmin);
                tile.max = tile.max.max(bmax);
                self.tiles[t] = tile;
            }
        }
        // the grass there grows again on the new ground
        self.grass.borrow_mut().1.clear();
    }

    /// The same map made whole again (`map` as it is now: as built, or with blasts the
    /// server tells): only the tiles something broke in since the level was built are built
    /// again, not the whole map (the island takes seconds).
    pub fn mend(&mut self, map: &Map) {
        let changed = std::mem::take(&mut self.changed);
        if changed.is_empty() {
            return;
        }
        let ground = map.terrain.as_deref().filter(|_| self.terrain);
        if let Some(m) = ground {
            self.hm = map.terrain.clone();
            for &t in &changed {
                let (i0, j0) = ((t % self.tw) * TILE_CELLS, (t / self.tw) * TILE_CELLS);
                for j in j0..=(j0 + TILE_CELLS).min(m.h - 1) {
                    for i in i0..=(i0 + TILE_CELLS).min(m.w - 1) {
                        self.colors[j * m.w + i] = ground_color(m, i, j);
                    }
                }
            }
            self.grass.borrow_mut().1.clear();
        }
        for t in changed {
            let (near, far, lo, hi) = self.tile_meshes(map, t, &|_| false);
            let mut tile = std::mem::replace(&mut self.tiles[t], Tile::empty());
            tile.near = near;
            tile.far = far;
            if let Some(m) = ground {
                // (as `build_hiding` does it: the ground's bounds, then the boxes')
                self.ground_of(m, t % self.tw, t / self.tw, &mut tile);
                tile.min = tile.min.min(lo);
                tile.max = tile.max.max(hi);
            } else {
                tile.min = lo;
                tile.max = hi;
            }
            if tile.min.x <= tile.max.x {
                self.min = self.min.min(tile.min);
                self.max = self.max.max(tile.max);
            }
            self.tiles[t] = tile;
        }
    }

    #[allow(clippy::map_entry)]
    /// Draws the grass near the camera, building a chunk or two per frame as they come
    /// into range. `density`: 0 none, 1 some, 2 thick.
    pub fn draw_grass(
        &self,
        mats: &crate::mesh::Materials,
        world: &toon_shared::physics::World,
        cam: Vec3,
        density: u8,
    ) {
        let Some(m) = self.hm.as_ref().filter(|_| density > 0) else {
            return;
        };
        let size = GRASS_CHUNK as f32 * m.cell;
        let mut cache = self.grass.borrow_mut();
        if cache.0 != density {
            *cache = (density, Default::default());
        }
        let centre = |ci: usize, cj: usize| {
            vec2(
                m.origin.x + (ci as f32 + 0.5) * size,
                m.origin.y + (cj as f32 + 0.5) * size,
            )
        };
        let here = vec2(cam.x, cam.z);
        let idx = |v: f32, o: f32| ((v - o) / size).floor().max(0.0) as usize;
        let (i0, i1) = (
            idx(cam.x - GRASS_RANGE, m.origin.x),
            idx(cam.x + GRASS_RANGE, m.origin.x),
        );
        let (j0, j1) = (
            idx(cam.z - GRASS_RANGE, m.origin.y),
            idx(cam.z + GRASS_RANGE, m.origin.y),
        );
        let mut built = 0;
        gl_use_material(&mats.world);
        for cj in j0..=j1.min(m.h / GRASS_CHUNK) {
            for ci in i0..=i1.min(m.w / GRASS_CHUNK) {
                if centre(ci, cj).distance(here) > GRASS_RANGE + size * 0.5 {
                    continue;
                }
                if !cache.1.contains_key(&(ci, cj)) {
                    // (building takes a moment: a couple per frame, nearest rows first)
                    if built >= 2 {
                        continue;
                    }
                    built += 1;
                    let _p = toon_shared::prof::scope("  world: grass (building)");
                    cache.1.insert((ci, cj), {
                        let mut g = grass_chunk(m, world, ci, cj, density);
                        g.freeze();
                        g
                    });
                }
                cache.1[&(ci, cj)].draw();
            }
        }
        gl_use_default_material();
        cache
            .1
            .retain(|k, _| centre(k.0, k.1).distance(here) < GRASS_RANGE * 2.5);
    }

    /// Horizontal distance from `p` to a tile.
    fn dist(t: &Tile, p: Vec3) -> f32 {
        let dx = (t.min.x - p.x).max(p.x - t.max.x).max(0.0);
        let dz = (t.min.z - p.z).max(p.z - t.max.z).max(0.0);
        (dx * dx + dz * dz).sqrt()
    }

    /// Whether a box is (partly) inside the view frustum.
    fn visible(matrix: &Mat4, min: Vec3, max: Vec3) -> bool {
        let mut out = [0u8; 6];
        for k in 0..8 {
            let c = vec3(
                if k & 1 == 0 { min.x } else { max.x },
                if k & 2 == 0 { min.y } else { max.y },
                if k & 4 == 0 { min.z } else { max.z },
            );
            let v = *matrix * c.extend(1.0);
            let tests = [
                v.x < -v.w,
                v.x > v.w,
                v.y < -v.w,
                v.y > v.w,
                v.z < -v.w,
                v.z > v.w,
            ];
            for (o, t) in out.iter_mut().zip(tests) {
                *o += t as u8;
            }
        }
        out.iter().all(|&o| o < 8)
    }

    /// Draws the opaque level as seen from `cam` (with the view-projection `matrix`).
    /// The black outlines come last and fade out with distance: far away they would be
    /// thinner than a pixel and break up into flickering dashes.
    /// `outline_grow`: metres per metre of distance that keep an outline about one pixel
    /// wide (0 = no outlines).
    pub fn draw(
        &self,
        mats: &crate::mesh::Materials,
        cam: Vec3,
        matrix: &Mat4,
        outline_grow: f32,
        fog_far: f32,
    ) {
        let outlines = outline_grow > 0.0;
        let fade = (OUTLINE_FADE.0, OUTLINE_FADE.1, outline_grow);
        if !self.terrain {
            let shown: Vec<&Tile> = self
                .tiles
                .iter()
                .filter(|t| t.min.x <= t.max.x && Self::visible(matrix, t.min, t.max))
                .collect();
            gl_use_material(&mats.world);
            for t in &shown {
                t.near.fill.draw_tex(Some(&mats.atlas));
                t.near.decals.draw_tex(Some(&mats.atlas));
            }
            if outlines {
                mats.set_outline_fade(Some(fade));
                gl_use_material(&mats.outline);
                for t in &shown {
                    t.near.outline.draw();
                }
                mats.set_outline_fade(None);
            }
            gl_use_default_material();
            return;
        }
        let far = fog_far + 10.0;
        let shown: Vec<(&Tile, f32)> = self
            .tiles
            .iter()
            .map(|t| (t, Self::dist(t, cam)))
            .filter(|(t, d)| *d < far && (*d < 1.0 || Self::visible(matrix, t.min, t.max)))
            .collect();
        gl_use_material(&mats.world);
        for (t, d) in &shown {
            let lod = match *d {
                d if d < 80.0 => 0,
                d if d < 160.0 => 1,
                d if d < 250.0 => 2,
                _ => 3,
            };
            t.ground[lod].draw_tex(Some(&mats.atlas));
            if *d < 150.0 {
                t.near.fill.draw_tex(Some(&mats.atlas));
                t.near.decals.draw_tex(Some(&mats.atlas));
            } else {
                t.far.fill.draw_tex(Some(&mats.atlas));
            }
        }
        if outlines {
            mats.set_outline_fade(Some(fade));
            gl_use_material(&mats.outline);
            for (t, d) in &shown {
                if *d < OUTLINE_FADE.1 {
                    t.near.outline.draw();
                }
            }
            mats.set_outline_fade(None);
        }
        gl_use_default_material();
    }

    /// Draws the water surfaces (after everything opaque).
    pub fn draw_water(&self, mats: &crate::mesh::Materials, cam: Vec3, fog_far: f32) {
        if !self.terrain {
            return;
        }
        gl_use_material(&mats.water);
        for t in &self.tiles {
            if let Some(w) = &t.water {
                if Self::dist(t, cam) < fog_far + 10.0 {
                    w.draw();
                }
            }
        }
        gl_use_default_material();
    }

    /// Everything that casts sun shadows inside `min..max` (x/z).
    pub fn casters(&self, min: Vec3, max: Vec3) -> Vec<&MeshBuilder> {
        let mut out = Vec::new();
        for t in &self.tiles {
            if t.min.x > t.max.x
                || t.max.x < min.x
                || t.min.x > max.x
                || t.max.z < min.z
                || t.min.z > max.z
            {
                continue;
            }
            // the ground only receives shadows: on long gentle slopes it would shadow
            // itself in stripes
            out.push(&t.near.fill);
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use toon_shared::map::Mat;

    /// A sheet of paint over half the yard is drawn in pieces no bigger than
    /// `DECAL_CELL`, still covering all of it: drawn whole, the shader's pull towards
    /// the camera (by the distance squared, at each corner) laid it metres over what
    /// stands on it.
    #[test]
    fn big_paint_is_drawn_in_small_pieces() {
        let b = MapBox {
            min: vec3(-50.0, 0.0, -40.0),
            max: vec3(50.0, 0.03, 40.0),
            color: [196, 168, 116],
            solid: false,
            visible: true,
            mat: Mat::default(),
            shade: 0,
        };
        let m = boxes_mesh([b].iter(), 1, true);
        let verts: Vec<_> = m
            .decals
            .chunks
            .iter()
            .flat_map(|c| c.verts.iter())
            .collect();
        assert!(!verts.is_empty());
        let mut area = 0.0;
        for q in verts.chunks(4) {
            let (lo, hi) = q.iter().fold(
                (Vec3::splat(f32::MAX), Vec3::splat(f32::MIN)),
                |(lo, hi), v| (lo.min(v.position), hi.max(v.position)),
            );
            let s = hi - lo;
            assert!(
                s.x <= DECAL_CELL + 1e-3 && s.z <= DECAL_CELL + 1e-3,
                "a piece {s}"
            );
            area += s.x * s.z;
            // (each piece keeps the paint's layer for the shader)
            assert!(q.iter().all(|v| v.normal.w < -0.5));
        }
        assert!((area - 100.0 * 80.0).abs() < 1.0, "covers {area} m²");
    }
}
