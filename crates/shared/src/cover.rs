//! How much there is to hide behind on a map, as numbers (a tool for level design and the
//! tests of the maps that are built to be fought over in the open, like the canyon).
//!
//! *Cover* is what stops a bullet and hides a crouching person: a solid box at least
//! `min_width` across and `min_height` above the ground, or ground steep enough
//! (`steep`, rise over run) to be a wall, a bank or a ridge. Thin things (a cactus, a
//! post) and low ones (a bush) are not cover. A [`CoverGrid`] holds, for every dry point
//! of a grid, the distance to the nearest cover.

use crate::map::Map;
use glam::{vec2, Vec2};

/// What counts as cover.
#[derive(Clone, Copy, Debug)]
pub struct CoverRules {
    /// At least this wide in one direction (m).
    pub min_width: f32,
    /// At least this tall above the ground it stands on (m).
    pub min_height: f32,
    /// Ground at least this steep (rise over run) is a wall.
    pub steep: f32,
}

impl Default for CoverRules {
    fn default() -> Self {
        CoverRules {
            min_width: 1.2,
            min_height: 1.0,
            steep: 0.9,
        }
    }
}

/// Distance to the nearest cover at every dry, walkable point of a grid over the map.
pub struct CoverGrid {
    pub origin: Vec2,
    pub step: f32,
    pub w: usize,
    pub h: usize,
    /// `dist[j * w + i]`: metres to the nearest cover (capped at `CAP`), or `NONE` where
    /// nobody walks (water, walls).
    pub dist: Vec<f32>,
}

/// Distances are not told apart beyond this.
pub const CAP: f32 = 200.0;
/// A point nobody walks on.
pub const NONE: f32 = -1.0;

impl CoverGrid {
    pub fn centre(&self, i: usize, j: usize) -> Vec2 {
        self.origin + vec2((i as f32 + 0.5) * self.step, (j as f32 + 0.5) * self.step)
    }

    /// The distance at a point (None: nobody walks there).
    pub fn at(&self, p: Vec2) -> Option<f32> {
        let q = (p - self.origin) / self.step;
        if q.x < 0.0 || q.y < 0.0 {
            return None;
        }
        let (i, j) = (q.x as usize, q.y as usize);
        (i < self.w && j < self.h)
            .then(|| self.dist[j * self.w + i])
            .filter(|d| *d >= 0.0)
    }

    /// Walkable points in `region`, and how many of them are farther than `d` from cover.
    pub fn count(&self, d: f32, region: impl Fn(Vec2) -> bool) -> (usize, usize) {
        let (mut all, mut far) = (0, 0);
        for j in 0..self.h {
            for i in 0..self.w {
                let v = self.dist[j * self.w + i];
                if v < 0.0 || !region(self.centre(i, j)) {
                    continue;
                }
                all += 1;
                far += (v > d) as usize;
            }
        }
        (all, far)
    }

    /// The share (0..1) of the walkable points in `region` farther than `d` from cover.
    pub fn share_beyond(&self, d: f32, region: impl Fn(Vec2) -> bool) -> f32 {
        let (all, far) = self.count(d, region);
        far as f32 / all.max(1) as f32
    }

    /// The farthest from cover any walkable point of `region` is.
    pub fn worst(&self, region: impl Fn(Vec2) -> bool) -> f32 {
        let mut worst = 0.0f32;
        for j in 0..self.h {
            for i in 0..self.w {
                let v = self.dist[j * self.w + i];
                if v >= 0.0 && region(self.centre(i, j)) {
                    worst = worst.max(v);
                }
            }
        }
        worst
    }

    /// Walking from `a` to `b` in a straight line (a sample every 5 m): the median
    /// distance to cover, and the longest stretch (m) farther than `d` from it. Points
    /// where nobody walks (a wall of rock is cover enough) count as covered.
    pub fn route(&self, a: Vec2, b: Vec2, d: f32) -> Route {
        let len = a.distance(b);
        let n = (len / 5.0).ceil().max(1.0) as usize;
        let (mut run, mut longest) = (0.0f32, 0.0f32);
        let mut seen = Vec::with_capacity(n + 1);
        for k in 0..=n {
            let p = a + (b - a) * (k as f32 / n as f32);
            let v = self.at(p).unwrap_or(0.0);
            seen.push(v);
            if v > d {
                run += 5.0;
                longest = longest.max(run);
            } else {
                run = 0.0;
            }
        }
        seen.sort_by(|x, y| x.total_cmp(y));
        Route {
            length: len,
            median: seen[seen.len() / 2],
            longest_open: longest,
        }
    }
}

/// A route's cover: see [`CoverGrid::route`].
#[derive(Clone, Copy, Debug)]
pub struct Route {
    pub length: f32,
    pub median: f32,
    pub longest_open: f32,
}

/// Where the map's cover is: the middles of the solid boxes that are cover, and samples of
/// the ground steep enough to be.
pub fn cover_points(map: &Map, rules: &CoverRules) -> Vec<Vec2> {
    let mut out = Vec::new();
    let t = map.terrain.as_ref();
    for b in map.boxes.iter().filter(|b| b.solid) {
        let (cx, cz) = ((b.min.x + b.max.x) / 2.0, (b.min.z + b.max.z) / 2.0);
        let ground = t.map_or(0.0, |t| t.height(cx, cz));
        let (w, d, h) = (b.max.x - b.min.x, b.max.z - b.min.z, b.max.y - b.min.y);
        // (a clip wall up to the sky is not cover, a box sunk in the ground is)
        if b.max.y - ground.max(b.min.y) >= rules.min_height
            && w.max(d) >= rules.min_width
            && h > rules.min_height * 0.9
            && b.max.y - ground < 40.0
        {
            // (long boxes count along their length, not only in the middle)
            let n = (w.max(d) / 8.0).ceil() as i32;
            for k in 0..n.max(1) {
                let f = (k as f32 + 0.5) / n.max(1) as f32 - 0.5;
                out.push(if w >= d {
                    vec2(cx + f * w, cz)
                } else {
                    vec2(cx, cz + f * d)
                });
            }
        }
    }
    if let Some(t) = t {
        let (lo, hi) = (map.min, map.max);
        let mut z = lo.y;
        while z < hi.y {
            let mut x = lo.x;
            while x < hi.x {
                if t.slope(x, z) > rules.steep {
                    out.push(vec2(x, z));
                }
                x += 4.0;
            }
            z += 4.0;
        }
    }
    out
}

/// The distance-to-cover grid of a terrain map, `step` m between its points.
pub fn cover_grid(map: &Map, rules: &CoverRules, step: f32) -> CoverGrid {
    let t = map.terrain.as_ref().expect("a map with terrain");
    let pts = cover_points(map, rules);
    // the cover in 40 m buckets: the nearest is looked for round the point
    let bs = 40.0;
    let size = map.max - map.min;
    let (bw, bh) = ((size.x / bs) as usize + 2, (size.y / bs) as usize + 2);
    let mut buckets = vec![Vec::<Vec2>::new(); bw * bh];
    for p in &pts {
        let q = (*p - map.min) / bs;
        if q.x >= 0.0 && q.y >= 0.0 && (q.x as usize) < bw && (q.y as usize) < bh {
            buckets[q.y as usize * bw + q.x as usize].push(*p);
        }
    }
    let near = |p: Vec2| -> f32 {
        let r = (CAP / bs).ceil() as i32;
        let (ci, cj) = (
            ((p.x - map.min.x) / bs) as i32,
            ((p.y - map.min.y) / bs) as i32,
        );
        let mut best = CAP;
        for dj in -r..=r {
            for di in -r..=r {
                let (i, j) = (ci + di, cj + dj);
                if i < 0 || j < 0 || i >= bw as i32 || j >= bh as i32 {
                    continue;
                }
                for c in &buckets[j as usize * bw + i as usize] {
                    best = best.min(c.distance(p));
                }
            }
        }
        best
    };
    let (w, h) = ((size.x / step) as usize, (size.y / step) as usize);
    let mut dist = vec![NONE; w * h];
    for j in 0..h {
        for i in 0..w {
            let p = map.min + vec2((i as f32 + 0.5) * step, (j as f32 + 0.5) * step);
            if t.height(p.x, p.y) < t.water + 0.5 || t.slope(p.x, p.y) > 0.8 {
                continue;
            }
            dist[j * w + i] = near(p);
        }
    }
    CoverGrid {
        origin: map.min,
        step,
        w,
        h,
        dist,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::map::MapBuilder;

    /// A flat map with one wall and one cactus: the wall is cover, the cactus is not.
    #[test]
    fn a_wall_is_cover_a_cactus_is_not() {
        let mut b = MapBuilder::new();
        b.ground_and_bounds(
            vec2(-100.0, -100.0),
            vec2(100.0, 100.0),
            [200, 190, 150],
            [90, 90, 90],
            4.0,
        );
        b.block(-1.0, 0.0, -1.0, 1.0, 2.0, 1.0, [1, 1, 1]);
        b.cbox(60.0, 0.0, 0.4, 0.4, 0.0, 3.0, [0, 90, 0]);
        let mut map = crate::maps::test_yard();
        map.boxes = b.boxes;
        map.min = vec2(-100.0, -100.0);
        map.max = vec2(100.0, 100.0);
        let pts = cover_points(&map, &CoverRules::default());
        assert!(pts.iter().any(|p| p.length() < 2.0), "the wall");
        assert!(
            pts.iter().all(|p| p.distance(vec2(60.0, 0.0)) > 5.0),
            "the cactus"
        );
    }
}
