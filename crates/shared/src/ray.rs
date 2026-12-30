//! Ray tests: ray vs AABB and player hitboxes (oriented by yaw).

use crate::physics::Stance;
use glam::{vec3, Quat, Vec3};
use serde::{Deserialize, Serialize};

/// Slab test. `inv` is 1/dir. Returns entry distance (0 if starting inside) and the hit normal.
pub fn ray_aabb(o: Vec3, inv: Vec3, min: Vec3, max: Vec3) -> Option<(f32, Vec3)> {
    let t1 = (min - o) * inv;
    let t2 = (max - o) * inv;
    let tmin_v = t1.min(t2);
    let tmax_v = t1.max(t2);
    // NaN-safe (0 * inf) handling: treat NaN as "inside the slab"
    let fix = |v: f32, d: f32| if v.is_nan() { d } else { v };
    let tx0 = fix(tmin_v.x, f32::NEG_INFINITY);
    let ty0 = fix(tmin_v.y, f32::NEG_INFINITY);
    let tz0 = fix(tmin_v.z, f32::NEG_INFINITY);
    let tx1 = fix(tmax_v.x, f32::INFINITY);
    let ty1 = fix(tmax_v.y, f32::INFINITY);
    let tz1 = fix(tmax_v.z, f32::INFINITY);
    let tmin = tx0.max(ty0).max(tz0);
    let tmax = tx1.min(ty1).min(tz1);
    if tmax < 0.0 || tmin > tmax {
        return None;
    }
    let n = if tmin == tx0 {
        vec3(-inv.x.signum(), 0.0, 0.0)
    } else if tmin == ty0 {
        vec3(0.0, -inv.y.signum(), 0.0)
    } else {
        vec3(0.0, 0.0, -inv.z.signum())
    };
    Some((tmin.max(0.0), n))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum HitZone {
    Head,
    Torso,
    Legs,
}

impl HitZone {
    pub fn mult(self, head_mult: f32) -> f32 {
        match self {
            HitZone::Head => head_mult,
            HitZone::Torso => 1.0,
            HitZone::Legs => 0.85,
        }
    }
}

/// What a body is like: which hitboxes it has.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Build {
    #[default]
    Soldier,
    /// Characters with a body of their own (`skins::own_body`): the head nearly twice a
    /// soldier's from the front.
    Big,
}

impl Build {
    /// By the look a player is shown with (`skins`).
    pub fn of(skin: u8) -> Build {
        if crate::skins::own_body(skin) {
            Build::Big
        } else {
            Build::Soldier
        }
    }
}

/// Local-space hitboxes (model faces -Z) for a stance. They follow the character models:
/// a big round head on a small body.
pub fn hitboxes(build: Build, stance: Stance) -> [(HitZone, Vec3, Vec3); 3] {
    if build == Build::Big {
        // (measured on the model, client `soldier.rs`)
        let (head, torso, legs) = match stance {
            // (the head from where it is thrown back to where it hangs in a run)
            Stance::Stand => (
                [vec3(-0.44, 0.9, -0.58), vec3(0.44, 1.86, 0.34)],
                [vec3(-0.28, 0.35, -0.22), vec3(0.28, 0.9, 0.22)],
                [vec3(-0.28, 0.0, -0.2), vec3(0.28, 0.35, 0.2)],
            ),
            Stance::Crouch => (
                [vec3(-0.46, 0.73, -0.69), vec3(0.46, 1.67, 0.24)],
                [vec3(-0.28, 0.22, -0.28), vec3(0.28, 0.76, 0.22)],
                [vec3(-0.28, 0.0, -0.22), vec3(0.28, 0.22, 0.2)],
            ),
            Stance::Prone => (
                [vec3(-0.44, 0.1, -0.95), vec3(0.44, 1.12, -0.02)],
                [vec3(-0.28, 0.0, -0.1), vec3(0.28, 0.48, 0.4)],
                [vec3(-0.27, 0.0, 0.4), vec3(0.27, 0.32, 0.76)],
            ),
        };
        return [
            (HitZone::Head, head[0], head[1]),
            (HitZone::Torso, torso[0], torso[1]),
            (HitZone::Legs, legs[0], legs[1]),
        ];
    }
    match stance {
        Stance::Stand => [
            (
                HitZone::Head,
                vec3(-0.34, 1.17, -0.35),
                vec3(0.34, 1.84, 0.32),
            ),
            (
                HitZone::Torso,
                vec3(-0.27, 0.5, -0.2),
                vec3(0.27, 1.17, 0.2),
            ),
            (
                HitZone::Legs,
                vec3(-0.24, 0.0, -0.16),
                vec3(0.24, 0.5, 0.16),
            ),
        ],
        Stance::Crouch => [
            (
                HitZone::Head,
                vec3(-0.34, 0.94, -0.55),
                vec3(0.34, 1.6, 0.14),
            ),
            (
                HitZone::Torso,
                vec3(-0.28, 0.3, -0.3),
                vec3(0.28, 0.94, 0.18),
            ),
            (
                HitZone::Legs,
                vec3(-0.28, 0.0, -0.28),
                vec3(0.28, 0.3, 0.16),
            ),
        ],
        Stance::Prone => [
            (
                HitZone::Head,
                vec3(-0.34, 0.15, -1.08),
                vec3(0.34, 0.86, -0.4),
            ),
            (HitZone::Torso, vec3(-0.3, 0.0, -0.4), vec3(0.3, 0.45, 0.2)),
            (HitZone::Legs, vec3(-0.26, 0.0, 0.2), vec3(0.26, 0.3, 0.8)),
        ],
    }
}

/// Ray vs a player's hitboxes. Returns the closest (distance, zone).
pub fn ray_player(
    o: Vec3,
    d: Vec3,
    pos: Vec3,
    yaw: f32,
    (build, stance): (Build, Stance),
    max_dist: f32,
) -> Option<(f32, HitZone)> {
    let inv_rot = Quat::from_rotation_y(-yaw);
    let lo = inv_rot * (o - pos);
    let ld = inv_rot * d;
    // quick reject using a bounding sphere
    let c = vec3(0.0, 0.8, 0.0);
    let oc = lo - c;
    let b = oc.dot(ld);
    let cc = oc.length_squared() - 1.6 * 1.6;
    if cc > 0.0 && b > 0.0 {
        return None;
    }
    if b * b - cc < 0.0 {
        return None;
    }
    let inv = vec3(1.0 / ld.x, 1.0 / ld.y, 1.0 / ld.z);
    let mut best: Option<(f32, HitZone)> = None;
    for (zone, mn, mx) in hitboxes(build, stance) {
        if let Some((t, _)) = ray_aabb(lo, inv, mn, mx) {
            if t <= max_dist && best.is_none_or(|(bt, _)| t < bt) {
                best = Some((t, zone));
            }
        }
    }
    best
}

/// Ray vs sphere (helicopter etc.).
pub fn ray_sphere(o: Vec3, d: Vec3, c: Vec3, r: f32) -> Option<f32> {
    let oc = o - c;
    let b = oc.dot(d);
    let cc = oc.length_squared() - r * r;
    let disc = b * b - cc;
    if disc < 0.0 {
        return None;
    }
    let t = -b - disc.sqrt();
    if t >= 0.0 {
        Some(t)
    } else if cc < 0.0 {
        Some(0.0)
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn aabb_hit() {
        let d = vec3(1.0, 0.0, 0.0);
        let inv = vec3(1.0 / d.x, 1.0 / d.y, 1.0 / d.z);
        let (t, n) = ray_aabb(
            vec3(0.0, 0.5, 0.5),
            inv,
            vec3(2.0, 0.0, 0.0),
            vec3(3.0, 1.0, 1.0),
        )
        .unwrap();
        assert!((t - 2.0).abs() < 1e-5);
        assert_eq!(n, vec3(-1.0, 0.0, 0.0));
        assert!(ray_aabb(
            vec3(0.0, 2.0, 0.5),
            inv,
            vec3(2.0, 0.0, 0.0),
            vec3(3.0, 1.0, 1.0)
        )
        .is_none());
    }

    #[test]
    fn headshot_and_body() {
        let pos = vec3(0.0, 0.0, -10.0);
        let (_, z) = ray_player(
            vec3(0.0, 1.62, 0.0),
            vec3(0.0, 0.0, -1.0),
            pos,
            0.0,
            (Build::Soldier, Stance::Stand),
            100.0,
        )
        .unwrap();
        assert_eq!(z, HitZone::Head);
        let (t, z) = ray_player(
            vec3(0.0, 1.0, 0.0),
            vec3(0.0, 0.0, -1.0),
            pos,
            1.3,
            (Build::Soldier, Stance::Stand),
            100.0,
        )
        .unwrap();
        assert_eq!(z, HitZone::Torso);
        assert!(t > 9.0 && t < 10.0);
        assert!(ray_player(
            vec3(2.0, 1.0, 0.0),
            vec3(0.0, 0.0, -1.0),
            pos,
            0.0,
            (Build::Soldier, Stance::Stand),
            100.0
        )
        .is_none());
        // prone target: head is in front of the body along its facing direction
        let (_, z) = ray_player(
            vec3(0.0, 5.0, -10.8),
            vec3(0.0, -1.0, 0.0),
            pos,
            0.0,
            (Build::Soldier, Stance::Prone),
            100.0,
        )
        .unwrap();
        assert_eq!(z, HitZone::Head);
    }
}

/// Does any smoke cloud (centre, radius) cut the segment from `a` to `b`?
pub fn smoke_blocks(a: Vec3, b: Vec3, clouds: &[(Vec3, f32)]) -> bool {
    let d = b - a;
    let len = d.length();
    if len < 1e-4 {
        return false;
    }
    let d = d / len;
    clouds.iter().any(|&(c, r)| {
        // a thin edge of the cloud does not hide anyone: only count a real crossing
        let r = r * 0.85;
        r > 0.3 && ray_sphere(a, d, c, r).is_some_and(|t| t < len)
    })
}

#[cfg(test)]
mod smoke_tests {
    use super::*;
    use crate::consts::*;
    use glam::vec3;

    #[test]
    fn smoke_hides_what_is_behind_it() {
        let cloud = [(vec3(0.0, 1.4, 0.0), smoke_radius(5.0))];
        let a = vec3(-10.0, 1.6, 0.0);
        assert!(smoke_blocks(a, vec3(10.0, 1.6, 0.0), &cloud));
        assert!(!smoke_blocks(a, vec3(-10.0, 1.6, 12.0), &cloud));
        assert!(
            smoke_blocks(vec3(0.5, 1.5, 0.0), vec3(9.0, 1.5, 0.0), &cloud),
            "inside"
        );
        assert_eq!(smoke_radius(-1.0), 0.0);
        assert_eq!(smoke_radius(SMOKE_TIME + 1.0), 0.0);
        assert!(smoke_radius(0.3) < smoke_radius(SMOKE_GROW));
    }

    /// A zombie's cheek, which a soldier has not, is its head; its chest is where a
    /// soldier's belly is.
    #[test]
    fn a_zombie_is_mostly_head() {
        let shot = |build, x, y| {
            ray_player(
                vec3(x, y, 0.0),
                vec3(0.0, 0.0, -1.0),
                vec3(0.0, 0.0, -10.0),
                0.0,
                (build, Stance::Stand),
                100.0,
            )
            .map(|h| h.1)
        };
        assert_eq!(shot(Build::Soldier, 0.4, 1.3), None);
        assert_eq!(shot(Build::Big, 0.4, 1.3), Some(HitZone::Head));
        assert_eq!(shot(Build::Soldier, 0.0, 1.0), Some(HitZone::Torso));
        assert_eq!(shot(Build::Big, 0.0, 1.0), Some(HitZone::Head));
        assert_eq!(shot(Build::Big, 0.0, 0.6), Some(HitZone::Torso));
        assert_eq!(shot(Build::Big, 0.0, 0.2), Some(HitZone::Legs));
    }
}
