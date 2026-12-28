//! The canyon's relief in the north valley between Copper Gulch and the station: low hills,
//! buttes, rock ridges with sheer flanks, gullies, and the ground that goes with them
//! (gravel at their feet and in their beds, patches of cracked clay). Planned once from a
//! seed, clear of the roads, the highway, the railway and the places (`plan`), then read
//! per point (`height`, `ground`) while the heightmap is built.

use crate::rng::Rng;
use crate::terrain::{fbm, paint};
use glam::{vec2, Vec2};

const SEED: u32 = 4417;

/// One thing in the ground.
#[derive(Clone, Debug)]
enum Feat {
    /// A low mound.
    Hill { c: Vec2, r: f32, h: f32 },
    /// A flat-topped butte with sheer sides (a superellipse, turned by `rot`).
    Butte {
        c: Vec2,
        rx: f32,
        rz: f32,
        rot: f32,
        h: f32,
    },
    /// A ridge of rock along a line, sheer on both flanks, tapering at its ends.
    Ridge { a: Vec2, b: Vec2, w: f32, h: f32 },
    /// A dry gully along a line of knots.
    Gully { pts: Vec<Vec2>, w: f32, depth: f32 },
}

/// The planned relief.
pub struct Relief {
    feats: Vec<Feat>,
    /// Each feature's centre and its extent (for the plan, and for the tests).
    pub spots: Vec<(Vec2, f32)>,
}

fn smoothstep(e0: f32, e1: f32, x: f32) -> f32 {
    let t = ((x - e0) / (e1 - e0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

fn seg(p: Vec2, a: Vec2, b: Vec2) -> (f32, f32) {
    let ab = b - a;
    let t = ((p - a).dot(ab) / ab.length_squared().max(1e-6)).clamp(0.0, 1.0);
    ((a + ab * t - p).length(), t)
}

impl Feat {
    /// How high the feature raises (or, below zero, cuts) the ground at `p`.
    fn at(&self, p: Vec2) -> f32 {
        match self {
            Feat::Hill { c, r, h } => {
                let d = p.distance(*c) / r;
                h * smoothstep(1.0, 0.0, d)
            }
            Feat::Butte { c, rx, rz, rot, h } => {
                let q = p - *c;
                let (s, co) = rot.sin_cos();
                let (u, v) = (q.x * co + q.y * s, -q.x * s + q.y * co);
                let wob = 0.1 * (fbm(SEED + 3, p.x / 9.0, p.y / 9.0, 2) - 0.5);
                let d = ((u / rx).abs().powi(3) + (v / rz).abs().powi(3)).powf(1.0 / 3.0) + wob;
                let edge = 2.6 / rx.min(*rz);
                // (tops not flat: a slight dome)
                h * smoothstep(1.0 + edge, 1.0, d) * (1.0 - 0.06 * d * d)
            }
            Feat::Ridge { a, b, w, h } => {
                let (d, t) = seg(p, *a, *b);
                let taper = (std::f32::consts::PI * t).sin().sqrt();
                let half = w * (0.35 + 0.65 * taper);
                let bump = 0.8 + 0.4 * fbm(SEED + 5, p.x / 14.0, p.y / 14.0, 2);
                h * bump * smoothstep(half + 3.0, half, d) * (0.5 + 0.5 * taper)
            }
            Feat::Gully { pts, w, depth } => {
                let d = pts
                    .windows(2)
                    .map(|s| seg(p, s[0], s[1]).0)
                    .fold(f32::MAX, f32::min);
                -depth * smoothstep(w + 4.5, *w, d)
            }
        }
    }

    /// The ground that goes with it: gravel in the bed and at the foot.
    fn gravel(&self, p: Vec2) -> bool {
        match self {
            Feat::Hill { .. } => false,
            Feat::Butte { c, rx, rz, .. } => p.distance(*c) < rx.max(*rz) + 6.0 && self.at(p) < 3.0,
            Feat::Ridge { a, b, w, .. } => seg(p, *a, *b).0 < w + 6.0,
            Feat::Gully { pts, w, .. } => pts.windows(2).any(|s| seg(p, s[0], s[1]).0 < w + 1.5),
        }
    }
}

impl Relief {
    /// How much the relief changes the ground's height at `p`.
    pub fn height(&self, p: Vec2) -> f32 {
        let (mut up, mut down) = (0.0f32, 0.0f32);
        let mut hills = 0.0;
        for f in &self.feats {
            let h = f.at(p);
            match f {
                Feat::Hill { .. } => hills += h,
                _ if h < 0.0 => down += h,
                _ => up = up.max(h),
            }
        }
        hills + up + down
    }

    /// The paint of a point of the valley: gravel at the feet of the rock and in the beds,
    /// rocky patches, cracked clay in the flats; `AUTO` where nothing of this applies.
    pub fn ground(&self, p: Vec2) -> u8 {
        if self.feats.iter().any(|f| f.gravel(p)) {
            return paint::GRAVEL;
        }
        let rocky = fbm(SEED + 7, p.x / 40.0, p.y / 40.0, 3);
        if rocky > 0.64 {
            return paint::GRAVEL;
        }
        let clay = fbm(SEED + 9, p.x / 70.0, p.y / 70.0, 2);
        if clay > 0.62 {
            return paint::CLAY;
        }
        paint::AUTO
    }
}

/// Plans the relief of `area` (x0, z0, x1, z1). `clear(p)` is how far a point is from
/// anything that must stay as it is (roads, rails, places, the mesas): a feature is kept
/// only if all of its extent plus a margin is clear.
pub fn plan(area: [f32; 4], clear: &dyn Fn(Vec2) -> f32) -> Relief {
    let mut rng = Rng::new(0x5eed_7a11);
    let mut feats = Vec::new();
    let mut spots: Vec<(Vec2, f32)> = Vec::new();
    let inside = |p: Vec2, r: f32| {
        p.x - r > area[0] && p.x + r < area[2] && p.y - r > area[1] && p.y + r < area[3]
    };
    // what to place: (kind, how many, tries)
    let wanted = [
        (0u8, 10), // gullies first: they are long
        (1, 18),   // ridges
        (2, 10),   // buttes
        (3, 30),   // hills
    ];
    for (kind, n) in wanted {
        let mut placed = 0;
        let mut tries = 0;
        while placed < n && tries < 4000 {
            tries += 1;
            let c = vec2(rng.range(area[0], area[2]), rng.range(area[1], area[3]));
            let ang = rng.range(0.0, std::f32::consts::TAU);
            let dir = vec2(ang.cos(), ang.sin());
            let (feat, r, pts): (Feat, f32, Vec<Vec2>) = match kind {
                0 => {
                    let len = rng.range(90.0, 170.0);
                    let w = rng.range(3.2, 4.8);
                    let mut pts = Vec::new();
                    let nrm = vec2(-dir.y, dir.x);
                    for k in 0..5 {
                        let t = k as f32 / 4.0 - 0.5;
                        let wiggle = if k == 0 || k == 4 {
                            0.0
                        } else {
                            rng.range(-14.0, 14.0)
                        };
                        pts.push(c + dir * t * len + nrm * wiggle);
                    }
                    let depth = rng.range(2.2, 3.4);
                    (
                        Feat::Gully {
                            pts: pts.clone(),
                            w,
                            depth,
                        },
                        len / 2.0 + w + 6.0,
                        pts,
                    )
                }
                1 => {
                    let len = rng.range(30.0, 70.0);
                    let (a, b) = (c - dir * len / 2.0, c + dir * len / 2.0);
                    let w = rng.range(3.0, 5.0);
                    (
                        Feat::Ridge {
                            a,
                            b,
                            w,
                            h: rng.range(3.2, 5.2),
                        },
                        len / 2.0 + w + 4.0,
                        vec![a, c, b],
                    )
                }
                2 => {
                    let (rx, rz) = (rng.range(6.0, 12.0), rng.range(6.0, 12.0));
                    (
                        Feat::Butte {
                            c,
                            rx,
                            rz,
                            rot: ang,
                            h: rng.range(6.0, 10.0),
                        },
                        rx.max(rz) + 4.0,
                        vec![c],
                    )
                }
                _ => {
                    let r = rng.range(24.0, 42.0);
                    (
                        Feat::Hill {
                            c,
                            r,
                            h: rng.range(2.0, 3.6),
                        },
                        r,
                        vec![c],
                    )
                }
            };
            // (clear of the roads by the feature's own half-width and a margin; hills are
            // gentle and roll over each other and the gullies)
            let local = match kind {
                0 => 4.8 + 5.0,
                1 => 5.0 + 4.0,
                2 => r,
                _ => r * 0.8,
            };
            if !inside(c, r.min(40.0)) || pts.iter().any(|p| clear(*p) < local + 14.0) {
                continue;
            }
            let crowded = spots.iter().any(|(sc, sr)| {
                let hill_like = kind == 3;
                if hill_like {
                    sc.distance(c) < (*sr + r) * 0.45
                } else {
                    sc.distance(c) < (*sr + r) * 0.8 + 8.0
                }
            });
            if crowded {
                continue;
            }
            spots.push((c, r));
            feats.push(feat);
            placed += 1;
        }
    }
    Relief { feats, spots }
}
