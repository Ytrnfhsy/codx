//! Height-map terrain for big outdoor maps: hills, mountains, river valleys. The ground is
//! a regular grid of heights; between grid points it is two triangles per cell, so the
//! physics, the bullets and the renderer all see exactly the same surface.
//!
//! Maps without terrain stay flat (their ground is a box, as before).

use glam::{vec2, vec3, Vec2, Vec3};

#[derive(Clone, Debug)]
pub struct Heightmap {
    /// World position of grid point (0, 0) (x, z).
    pub origin: Vec2,
    /// Distance between grid points (m).
    pub cell: f32,
    /// Grid points along x and z.
    pub w: usize,
    pub h: usize,
    pub heights: Vec<f32>,
    /// Water surface: ground below it is under water (rivers, lakes).
    pub water: f32,
    /// What covers each grid point (see [`paint`]); 0 lets the renderer choose by height
    /// and slope (grass, sand, rock, snow).
    pub paint: Vec<u8>,
    /// What the land is like, for the colours the renderer picks.
    pub biome: Biome,
    /// Each cell split along its shorter diagonal (the one with less rise): steep walls
    /// running across the grid come out straight instead of a saw of triangles. Off, every
    /// cell is split from (i, j) to (i+1, j+1).
    pub short_split: bool,
}

/// What the land is like: green meadows with rock and snow up high, or a desert of sand
/// and red rock.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Biome {
    #[default]
    Meadow,
    Desert,
}

/// Ground cover painted onto grid points.
pub mod paint {
    pub const AUTO: u8 = 0;
    pub const ROAD: u8 = 1;
    pub const DIRT: u8 = 2;
    pub const FIELD_A: u8 = 3;
    pub const FIELD_B: u8 = 4;
    pub const PAVED: u8 = 5;
    pub const SAND: u8 = 6;
    pub const FOREST: u8 = 7;
    pub const MEADOW: u8 = 8;
    /// Cracked clay (the canyon's flats).
    pub const CLAY: u8 = 9;
    /// Gravel and scree (the canyon's rock, its feet and its dry beds).
    pub const GRAVEL: u8 = 10;
}

/// Steepest ground you can walk up (rise over run): about 45°.
pub const MAX_WALK_SLOPE: f32 = 1.0;

impl Heightmap {
    /// A flat height map covering `min..max` at `cell` spacing.
    pub fn flat(min: Vec2, max: Vec2, cell: f32, y: f32) -> Heightmap {
        let w = ((max.x - min.x) / cell).ceil() as usize + 1;
        let h = ((max.y - min.y) / cell).ceil() as usize + 1;
        Heightmap {
            origin: min,
            cell,
            w,
            h,
            heights: vec![y; w * h],
            water: f32::NEG_INFINITY,
            paint: vec![paint::AUTO; w * h],
            biome: Biome::Meadow,
            short_split: false,
        }
    }

    /// Height of grid point (i, j), clamped to the grid.
    pub fn at(&self, i: i64, j: i64) -> f32 {
        let i = i.clamp(0, self.w as i64 - 1) as usize;
        let j = j.clamp(0, self.h as i64 - 1) as usize;
        self.heights[j * self.w + i]
    }

    /// Ground cover of grid point (i, j), clamped to the grid.
    pub fn paint_at(&self, i: i64, j: i64) -> u8 {
        let i = i.clamp(0, self.w as i64 - 1) as usize;
        let j = j.clamp(0, self.h as i64 - 1) as usize;
        self.paint[j * self.w + i]
    }

    /// Grid point nearest to world (x, z), if inside the grid.
    pub fn index_of(&self, x: f32, z: f32) -> Option<(usize, usize)> {
        let i = ((x - self.origin.x) / self.cell).round();
        let j = ((z - self.origin.y) / self.cell).round();
        (i >= 0.0 && j >= 0.0 && (i as usize) < self.w && (j as usize) < self.h)
            .then_some((i as usize, j as usize))
    }

    pub fn set(&mut self, i: usize, j: usize, y: f32) {
        if i < self.w && j < self.h {
            self.heights[j * self.w + i] = y;
        }
    }

    /// World position of grid point (i, j).
    pub fn point(&self, i: usize, j: usize) -> Vec3 {
        vec3(
            self.origin.x + i as f32 * self.cell,
            self.at(i as i64, j as i64),
            self.origin.y + j as f32 * self.cell,
        )
    }

    /// Whether the cell from grid point (i, j) to (i + s, j + s) is split along its other
    /// diagonal, from (i + s, j) to (i, j + s) (`short_split`, where that one rises less).
    /// The renderer splits its cells (`s` grid steps a side) the same way.
    pub fn flipped(&self, i: i64, j: i64, s: i64) -> bool {
        self.short_split
            && (self.at(i + s, j) - self.at(i, j + s)).abs()
                < (self.at(i, j) - self.at(i + s, j + s)).abs()
    }

    /// Ground height at (x, z): on the cell's two triangles (split along the diagonal from
    /// (i, j) to (i+1, j+1)), the same surface the renderer draws.
    pub fn height(&self, x: f32, z: f32) -> f32 {
        // (clamped: far outside the grid it is as at its edge, and absurd coordinates
        // must not overflow)
        let fx = ((x - self.origin.x) / self.cell).clamp(-1.0, self.w as f32 + 1.0);
        let fz = ((z - self.origin.y) / self.cell).clamp(-1.0, self.h as f32 + 1.0);
        let i = fx.floor();
        let j = fz.floor();
        let (u, v) = (fx - i, fz - j);
        let (i, j) = (i as i64, j as i64);
        let h00 = self.at(i, j);
        let h11 = self.at(i + 1, j + 1);
        if self.flipped(i, j, 1) {
            // split from (i+1, j) to (i, j+1)
            let (h10, h01) = (self.at(i + 1, j), self.at(i, j + 1));
            return if u + v <= 1.0 {
                h00 + (h10 - h00) * u + (h01 - h00) * v
            } else {
                h11 + (h01 - h11) * (1.0 - u) + (h10 - h11) * (1.0 - v)
            };
        }
        if u >= v {
            let h10 = self.at(i + 1, j);
            h00 + (h10 - h00) * u + (h11 - h10) * v
        } else {
            let h01 = self.at(i, j + 1);
            h00 + (h11 - h01) * u + (h01 - h00) * v
        }
    }

    /// Surface normal at (x, z).
    pub fn normal(&self, x: f32, z: f32) -> Vec3 {
        let e = self.cell * 0.5;
        let dx = self.height(x + e, z) - self.height(x - e, z);
        let dz = self.height(x, z + e) - self.height(x, z - e);
        vec3(-dx, 2.0 * e, -dz).normalize()
    }

    /// The ground's normal at (x, z) taken over `r` m either way: smoother than `normal`
    /// (for colours and light that should not follow every cell).
    pub fn normal_over(&self, x: f32, z: f32, r: f32) -> Vec3 {
        let dx = self.height(x + r, z) - self.height(x - r, z);
        let dz = self.height(x, z + r) - self.height(x, z - r);
        vec3(-dx, 2.0 * r, -dz).normalize()
    }

    /// The normal the renderer lights the ground with: `normal`, or on a map split along
    /// the shorter diagonals (steep walls) taken over two cells, so that a wall's edges
    /// shade evenly instead of in teeth.
    pub fn shade_normal(&self, x: f32, z: f32) -> Vec3 {
        if self.short_split {
            self.normal_over(x, z, self.cell * 2.0)
        } else {
            self.normal(x, z)
        }
    }

    /// Steepness at (x, z): rise over run.
    pub fn slope(&self, x: f32, z: f32) -> f32 {
        let n = self.normal(x, z);
        (1.0 - n.y * n.y).max(0.0).sqrt() / n.y.max(1e-3)
    }

    /// World rectangle covered (x, z).
    pub fn bounds(&self) -> (Vec2, Vec2) {
        (
            self.origin,
            self.origin + vec2((self.w - 1) as f32, (self.h - 1) as f32) * self.cell,
        )
    }

    /// Where a ray from `o` along `d` (unit) first meets the ground, within `max`:
    /// distance and normal. It goes from cell to cell of the grid along the ray, passes over
    /// every cell it is above all four corners of, and meets the others' two triangles
    /// exactly (split as `height` splits them). A ray that leaves the grid is stepped
    /// along instead (`raycast_stepped`).
    pub fn raycast(&self, o: Vec3, d: Vec3, max: f32) -> Option<(f32, Vec3)> {
        if o.y < self.height(o.x, o.z) {
            return Some((0.0, self.normal(o.x, o.z)));
        }
        let e = o + d * max;
        let (lo, hi) = self.bounds();
        let inside = |p: Vec3| p.x >= lo.x && p.x <= hi.x && p.z >= lo.y && p.z <= hi.y;
        if !inside(o) || !inside(e) || !max.is_finite() {
            return self.raycast_stepped(o, d, max);
        }
        // the grid's cells along the ray (a 2D walk over x and z)
        let gx = (o.x - self.origin.x) / self.cell;
        let gz = (o.z - self.origin.y) / self.cell;
        let last_i = self.w as i64 - 2;
        let last_j = self.h as i64 - 2;
        let mut i = (gx.floor() as i64).clamp(0, last_i);
        let mut j = (gz.floor() as i64).clamp(0, last_j);
        let (dx, dz) = (d.x / self.cell, d.z / self.cell);
        let (step_i, step_j) = (if dx > 0.0 { 1 } else { -1 }, if dz > 0.0 { 1 } else { -1 });
        let next = |g: f32, c: i64, dg: f32| -> (f32, f32) {
            if dg.abs() < 1e-12 {
                (f32::INFINITY, f32::INFINITY)
            } else {
                let edge = if dg > 0.0 { (c + 1) as f32 } else { c as f32 };
                ((edge - g) / dg, 1.0 / dg.abs())
            }
        };
        let (mut t_i, dt_i) = next(gx, i, dx);
        let (mut t_j, dt_j) = next(gz, j, dz);
        let mut t0 = 0.0f32;
        loop {
            let t1 = t_i.min(t_j).min(max);
            let (h00, h10) = (self.at(i, j), self.at(i + 1, j));
            let (h01, h11) = (self.at(i, j + 1), self.at(i + 1, j + 1));
            let top = h00.max(h10).max(h01).max(h11);
            let low = (o.y + d.y * t0).min(o.y + d.y * t1);
            if low <= top {
                if let Some(t) = self.cell_hit(o, d, i, j, [h00, h10, h01, h11], t0, t1) {
                    let p = o + d * t;
                    return Some((t, self.normal(p.x, p.z)));
                }
            }
            if t1 >= max {
                return None;
            }
            if t_i < t_j {
                i += step_i;
                t_i += dt_i;
            } else {
                j += step_j;
                t_j += dt_j;
            }
            if i < 0 || j < 0 || i > last_i || j > last_j {
                return None;
            }
            t0 = t1;
        }
    }

    /// Where the ray meets cell (i, j)'s ground between `t0` and `t1`, if it does: its two
    /// triangles (corner heights 00, 10, 01, 11), the nearer hit.
    #[allow(clippy::too_many_arguments)]
    fn cell_hit(
        &self,
        o: Vec3,
        d: Vec3,
        i: i64,
        j: i64,
        h: [f32; 4],
        t0: f32,
        t1: f32,
    ) -> Option<f32> {
        let [h00, h10, h01, h11] = h;
        let x0 = self.origin.x + i as f32 * self.cell;
        let z0 = self.origin.y + j as f32 * self.cell;
        let c = self.cell;
        let p00 = vec3(x0, h00, z0);
        let p10 = vec3(x0 + c, h10, z0);
        let p01 = vec3(x0, h01, z0 + c);
        let p11 = vec3(x0 + c, h11, z0 + c);
        // (a little slack at the cell's and the triangles' edges: a ray along one is not lost)
        let eps_t = 1e-4 * (1.0 + t1);
        let eps_uv = 1e-4;
        let tri = |a: Vec3, b: Vec3, cc: Vec3, inside: &dyn Fn(f32, f32) -> bool| -> Option<f32> {
            let n = (b - a).cross(cc - a);
            let den = n.dot(d);
            if den.abs() < 1e-12 {
                return None;
            }
            let t = n.dot(a - o) / den;
            if t < t0 - eps_t || t > t1 + eps_t {
                return None;
            }
            let p = o + d * t;
            let (u, v) = ((p.x - x0) / c, (p.z - z0) / c);
            inside(u, v).then_some(t.max(0.0))
        };
        let in_cell =
            |u: f32, v: f32| u >= -eps_uv && v >= -eps_uv && u <= 1.0 + eps_uv && v <= 1.0 + eps_uv;
        let (a, b) = if self.flipped(i, j, 1) {
            (
                tri(p00, p10, p01, &|u, v| {
                    in_cell(u, v) && u + v <= 1.0 + eps_uv
                }),
                tri(p10, p11, p01, &|u, v| {
                    in_cell(u, v) && u + v >= 1.0 - eps_uv
                }),
            )
        } else {
            (
                tri(p00, p10, p11, &|u, v| in_cell(u, v) && u >= v - eps_uv),
                tri(p00, p11, p01, &|u, v| in_cell(u, v) && u <= v + eps_uv),
            )
        };
        match (a, b) {
            (Some(a), Some(b)) => Some(a.min(b)),
            (a, b) => a.or(b),
        }
    }

    /// `raycast` by stepping along the ray, in proportion to its height above the ground
    /// (big steps high up, small ones near the surface), and bisecting to the crossing:
    /// for rays that leave the grid (where the ground is as at its edge).
    pub fn raycast_stepped(&self, o: Vec3, d: Vec3, max: f32) -> Option<(f32, Vec3)> {
        let above = |t: f32| {
            let p = o + d * t;
            p.y - self.height(p.x, p.z)
        };
        let mut t = 0.0f32;
        let mut a = above(0.0);
        if a < 0.0 {
            return Some((0.0, self.normal(o.x, o.z)));
        }
        // the ground is never steeper than ~3:1 here, so this step cannot jump through it
        let min_step = self.cell * 0.25;
        while t < max {
            let step = (a * 0.3).max(min_step).min(max - t + 1e-3);
            let nt = t + step;
            let na = above(nt);
            if na < 0.0 {
                let (mut lo, mut hi) = (t, nt);
                for _ in 0..12 {
                    let mid = (lo + hi) * 0.5;
                    if above(mid) < 0.0 {
                        hi = mid;
                    } else {
                        lo = mid;
                    }
                }
                if hi > max {
                    return None;
                }
                let p = o + d * hi;
                return Some((hi, self.normal(p.x, p.z)));
            }
            t = nt;
            a = na;
        }
        None
    }

    /// Makes the ground inside the rectangle `min..max` level at `y`, blending into the
    /// surrounding terrain over `blend` metres (for towns and fields).
    pub fn flatten(&mut self, min: Vec2, max: Vec2, y: f32, blend: f32) {
        for j in 0..self.h {
            for i in 0..self.w {
                let p = self.point(i, j);
                let dx = (min.x - p.x).max(p.x - max.x).max(0.0);
                let dz = (min.y - p.z).max(p.z - max.y).max(0.0);
                let d = (dx * dx + dz * dz).sqrt();
                if d >= blend {
                    continue;
                }
                let k = if d <= 0.0 {
                    1.0
                } else {
                    let s = 1.0 - d / blend;
                    s * s * (3.0 - 2.0 * s)
                };
                self.heights[j * self.w + i] = p.y + (y - p.y) * k;
            }
        }
    }
}

/// Smooth value noise in 0..1 (for generating terrain), repeatable for a seed.
pub fn noise(seed: u32, x: f32, z: f32) -> f32 {
    let hash = |i: i32, j: i32| -> f32 {
        let mut h = (i as u32).wrapping_mul(374_761_393)
            ^ (j as u32).wrapping_mul(668_265_263)
            ^ seed.wrapping_mul(2_246_822_519);
        h = (h ^ (h >> 13)).wrapping_mul(1_274_126_177);
        h ^= h >> 16;
        (h & 0xffff) as f32 / 65535.0
    };
    let (i, j) = (x.floor() as i32, z.floor() as i32);
    let (u, v) = (x - x.floor(), z - z.floor());
    let s = |t: f32| t * t * (3.0 - 2.0 * t);
    let (su, sv) = (s(u), s(v));
    let a = hash(i, j) + (hash(i + 1, j) - hash(i, j)) * su;
    let b = hash(i, j + 1) + (hash(i + 1, j + 1) - hash(i, j + 1)) * su;
    a + (b - a) * sv
}

/// Several octaves of noise (fractal), 0..1.
pub fn fbm(seed: u32, x: f32, z: f32, octaves: u32) -> f32 {
    let (mut sum, mut amp, mut freq, mut norm) = (0.0, 1.0, 1.0, 0.0);
    for k in 0..octaves {
        sum += noise(seed.wrapping_add(k * 101), x * freq, z * freq) * amp;
        norm += amp;
        amp *= 0.5;
        freq *= 2.0;
    }
    sum / norm
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Split along the shorter diagonal, the ground still passes through every grid point
    /// and has no step anywhere (across the diagonal, between cells); and it does take the
    /// shorter one.
    #[test]
    fn the_shorter_split_is_seamless() {
        let mut m = hills();
        m.short_split = true;
        for j in 0..m.h {
            for i in 0..m.w {
                let p = m.point(i, j);
                m.set(i, j, p.y + 6.0 * noise(3, p.x / 3.0, p.z / 3.0));
            }
        }
        for j in 0..m.h - 1 {
            for i in 0..m.w - 1 {
                let p = m.point(i, j);
                assert!((m.height(p.x, p.z) - p.y).abs() < 1e-4);
            }
        }
        let mut flips = 0;
        let e = 1e-3;
        for k in 0..4000 {
            let x = -40.0 + (k % 63) as f32 * 1.27 + 0.13;
            let z = -40.0 + (k / 63) as f32 * 1.27 + 0.29;
            for (dx, dz) in [(e, 0.0), (0.0, e)] {
                let jump = (m.height(x + dx, z + dz) - m.height(x, z)).abs();
                assert!(jump < 0.05, "a step at ({x}, {z}): {jump}");
            }
            let (i, j) = (
                ((x + 50.0) / 2.0).floor() as i64,
                ((z + 50.0) / 2.0).floor() as i64,
            );
            flips += m.flipped(i, j, 1) as usize;
        }
        assert!(flips > 400 && flips < 3600, "{flips}");
    }

    /// The ray from cell to cell meets the ground where a fine walk along it does (5 mm
    /// steps), on bumpy ground split either way; it agrees with the stepped ray wherever
    /// that one is sure (a crossing deeper than a few centimetres).
    #[test]
    fn the_ray_meets_the_ground_where_it_is() {
        for short in [false, true] {
            let mut m = hills();
            m.short_split = short;
            for j in 0..m.h {
                for i in 0..m.w {
                    let p = m.point(i, j);
                    m.set(i, j, p.y + 5.0 * noise(9, p.x / 4.0, p.z / 4.0));
                }
            }
            let mut rng = crate::rng::Rng::new(3);
            let (mut wrong, mut n) = (0, 0);
            while n < 600 {
                let a = vec3(rng.range(-45.0, 45.0), 0.0, rng.range(-45.0, 45.0));
                let b = vec3(rng.range(-45.0, 45.0), 0.0, rng.range(-45.0, 45.0));
                let a = a + Vec3::Y * (m.height(a.x, a.z) + rng.range(0.2, 6.0));
                let b = b + Vec3::Y * (m.height(b.x, b.z) + rng.range(-1.0, 6.0));
                let len = (b - a).length();
                if len < 1.0 {
                    continue;
                }
                n += 1;
                let d = (b - a) / len;
                let fine = {
                    let mut s = 0.0;
                    loop {
                        if s >= len {
                            break None;
                        }
                        let p = a + d * s;
                        if p.y < m.height(p.x, p.z) {
                            break Some(s);
                        }
                        s += 0.005;
                    }
                };
                let got = m.raycast(a, d, len).map(|h| h.0);
                match (fine, got) {
                    (Some(f), Some(g)) => assert!((f - g).abs() < 0.02, "{f} vs {g}"),
                    (None, None) => {}
                    _ => wrong += 1,
                }
                // (and the stepped ray, where the crossing is no graze)
                if let (Some(f), Some(_)) = (fine, got) {
                    let p = a + d * (f + 0.5).min(len);
                    if m.height(p.x, p.z) - p.y > 0.05 {
                        assert!(m.raycast_stepped(a, d, len).is_some());
                    }
                }
            }
            // (a graze within a few millimetres either way may go either way)
            assert!(wrong <= 3, "{wrong} of {n} wrong (short split {short})");
        }
    }

    fn hills() -> Heightmap {
        let mut m = Heightmap::flat(vec2(-50.0, -50.0), vec2(50.0, 50.0), 2.0, 0.0);
        for j in 0..m.h {
            for i in 0..m.w {
                let p = m.point(i, j);
                m.set(i, j, 6.0 * fbm(3, p.x * 0.03, p.z * 0.03, 4) + 0.05 * p.x);
            }
        }
        m
    }

    #[test]
    fn height_matches_grid_points_and_is_continuous() {
        let m = hills();
        for (i, j) in [(0, 0), (10, 7), (49, 50)] {
            let p = m.point(i, j);
            assert!((m.height(p.x, p.z) - p.y).abs() < 1e-4);
        }
        // no jumps between neighbouring samples
        let mut last = m.height(-40.0, 3.3);
        let mut x = -40.0;
        while x < 40.0 {
            x += 0.05;
            let h = m.height(x, 3.3);
            assert!((h - last).abs() < 0.1, "jump at {x}");
            last = h;
        }
    }

    #[test]
    fn rays_land_on_the_surface() {
        let m = hills();
        let mut rng = crate::rng::Rng::new(5);
        for _ in 0..500 {
            let o = vec3(
                rng.range(-40.0, 40.0),
                rng.range(8.0, 20.0),
                rng.range(-40.0, 40.0),
            );
            let d = vec3(
                rng.range(-1.0, 1.0),
                rng.range(-1.0, -0.05),
                rng.range(-1.0, 1.0),
            )
            .normalize();
            if let Some((t, n)) = m.raycast(o, d, 200.0) {
                let p = o + d * t;
                assert!((p.y - m.height(p.x, p.z)).abs() < 0.02, "{p}");
                assert!(n.y > 0.0);
            }
        }
        // straight down always hits, straight up never
        assert!(m
            .raycast(vec3(1.0, 30.0, 1.0), vec3(0.0, -1.0, 0.0), 100.0)
            .is_some());
        assert!(m
            .raycast(vec3(1.0, 30.0, 1.0), vec3(0.0, 1.0, 0.0), 100.0)
            .is_none());
    }

    #[test]
    fn flatten_levels_a_town() {
        let mut m = hills();
        m.flatten(vec2(-10.0, -10.0), vec2(10.0, 10.0), 3.0, 8.0);
        assert!((m.height(0.0, 0.0) - 3.0).abs() < 1e-4);
        assert!((m.height(9.0, -9.0) - 3.0).abs() < 1e-4);
    }
}
