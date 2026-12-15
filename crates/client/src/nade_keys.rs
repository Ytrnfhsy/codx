//! The grenade key and the trigger with a grenade in hand, as plain logic (`game::input`
//! feeds it the keys and the clock):
//! - a tap of the grenade key takes the usual grenade into the hand (again: back to the
//!   gun); held, it opens a ring of the grenades carried, picked by moving the mouse, and
//!   let go, the one picked goes into the hand and becomes the usual one;
//! - with a grenade in hand the trigger pulls the pin and holds it (a frag's or a
//!   flashbang's fuse runs: held past it, it goes off in the hand), let go it throws.

use macroquad::prelude::Vec2;
use toon_shared::weapons::Nade;

/// Held this long, the grenade key opens the ring instead of a tap (s).
pub const HOLD: f64 = 0.25;
/// The mouse moved less than this from the ring's middle picks nothing (px of movement).
pub const DEAD_ZONE: f32 = 24.0;

/// What the grenade key did this frame.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GEvent {
    None,
    /// Let go soon after it went down.
    Tap,
    /// Held long enough: the ring opens.
    OpenRing,
    /// Let go with the ring open: pick what the mouse points at.
    CloseRing,
}

/// The grenade key over time.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct GKey {
    down_at: Option<f64>,
    ring: bool,
}

impl GKey {
    pub fn ring_open(&self) -> bool {
        self.ring
    }

    /// The key is `down` now (false while the player may not act: that lets go of it);
    /// `pressed`: it went down since the last frame (a tap quicker than a frame is down and
    /// up again before the frame sees it held).
    pub fn update(&mut self, down: bool, pressed: bool, now: f64) -> GEvent {
        if pressed && !down && self.down_at.is_none() {
            return GEvent::Tap;
        }
        match (down, self.down_at) {
            (true, None) => {
                self.down_at = Some(now);
                GEvent::None
            }
            (true, Some(at)) if !self.ring && now - at >= HOLD => {
                self.ring = true;
                GEvent::OpenRing
            }
            (false, Some(_)) => {
                let ring = self.ring;
                *self = GKey::default();
                if ring {
                    GEvent::CloseRing
                } else {
                    GEvent::Tap
                }
            }
            _ => GEvent::None,
        }
    }
}

/// A tap: with a grenade in hand, back to the gun (None); otherwise the usual one if any
/// is left, else the first kind carried, else nothing.
pub fn tap(hand: Option<Nade>, usual: Nade, carried: &[(Nade, u8)]) -> Option<Nade> {
    if hand.is_some() {
        return None;
    }
    let has = |n: Nade| carried.iter().any(|&(k, c)| k == n && c > 0);
    if has(usual) {
        return Some(usual);
    }
    carried.iter().find(|(_, c)| *c > 0).map(|(n, _)| *n)
}

/// Where each of the ring's grenades sits: the angle of its middle (radians, 0 up,
/// clockwise, as the screen goes).
pub fn ring_angle(k: usize, n: usize) -> f32 {
    k as f32 / n.max(1) as f32 * std::f32::consts::TAU
}

/// What the mouse, moved `v` (screen pixels, y down) since the ring opened, points at:
/// the nearest slot by angle, if far enough out and any of it is carried.
pub fn ring_pick(v: Vec2, carried: &[(Nade, u8)]) -> Option<Nade> {
    if v.length() < DEAD_ZONE || carried.is_empty() {
        return None;
    }
    let n = carried.len();
    // (0 up, clockwise)
    let a = v.x.atan2(-v.y).rem_euclid(std::f32::consts::TAU);
    let slot = (a / std::f32::consts::TAU * n as f32 + 0.5).floor() as usize % n;
    let (nade, count) = carried[slot];
    (count > 0).then_some(nade)
}

/// A grenade held with its pin out since `since`: how long its fuse has left (None for one
/// with no fuse to cook). At 0 or less it goes off in the hand.
pub fn fuse_left(nade: Nade, since: f64, now: f64, frag_fuse: f32) -> Option<f32> {
    nade.fuse(frag_fuse).map(|f| f - (now - since) as f32)
}

#[cfg(test)]
mod tests {
    use super::*;
    use macroquad::prelude::vec2;

    #[test]
    fn a_short_press_is_a_tap_a_long_one_opens_the_ring() {
        let mut g = GKey::default();
        assert_eq!(g.update(true, false, 10.0), GEvent::None);
        assert_eq!(g.update(true, false, 10.1), GEvent::None);
        assert_eq!(g.update(false, false, 10.15), GEvent::Tap);
        // held: the ring, once, then the pick when it is let go
        assert_eq!(g.update(true, false, 11.0), GEvent::None);
        assert_eq!(g.update(true, false, 11.0 + HOLD), GEvent::OpenRing);
        assert!(g.ring_open());
        assert_eq!(g.update(true, false, 11.6), GEvent::None);
        assert_eq!(g.update(false, false, 11.7), GEvent::CloseRing);
        assert!(!g.ring_open());
        // nothing while it stays up
        assert_eq!(g.update(false, false, 12.0), GEvent::None);
        // down and up again between two frames: still a tap
        assert_eq!(g.update(false, true, 12.5), GEvent::Tap);
        assert_eq!(g.update(false, false, 12.6), GEvent::None);
    }

    #[test]
    fn a_tap_takes_the_usual_grenade_or_puts_it_back() {
        let carried = [
            (Nade::Frag, 2),
            (Nade::Molotov, 0),
            (Nade::Smoke, 1),
            (Nade::Flash, 3),
        ];
        assert_eq!(tap(None, Nade::Frag, &carried), Some(Nade::Frag));
        assert_eq!(tap(None, Nade::Flash, &carried), Some(Nade::Flash));
        // none of the usual left: the first carried
        assert_eq!(tap(None, Nade::Molotov, &carried), Some(Nade::Frag));
        // in hand: back to the gun
        assert_eq!(tap(Some(Nade::Frag), Nade::Frag, &carried), None);
        // nothing carried: nothing
        assert_eq!(tap(None, Nade::Frag, &[(Nade::Frag, 0)]), None);
    }

    #[test]
    fn the_ring_picks_by_the_way_the_mouse_moved() {
        let carried = [
            (Nade::Frag, 2),
            (Nade::Molotov, 0),
            (Nade::Smoke, 1),
            (Nade::Flash, 3),
        ];
        // four slots: up, right, down, left
        assert_eq!(ring_pick(vec2(0.0, -80.0), &carried), Some(Nade::Frag));
        assert_eq!(
            ring_pick(vec2(70.0, 10.0), &carried),
            None,
            "no molotov left"
        );
        assert_eq!(ring_pick(vec2(-5.0, 90.0), &carried), Some(Nade::Smoke));
        assert_eq!(ring_pick(vec2(-60.0, -20.0), &carried), Some(Nade::Flash));
        // hardly moved: nothing
        assert_eq!(ring_pick(vec2(5.0, -10.0), &carried), None);
        // two slots: up and down
        let two = [(Nade::Frag, 1), (Nade::Smoke, 1)];
        assert_eq!(ring_pick(vec2(30.0, -40.0), &two), Some(Nade::Frag));
        assert_eq!(ring_pick(vec2(30.0, 40.0), &two), Some(Nade::Smoke));
        assert!((ring_angle(1, 4) - std::f32::consts::FRAC_PI_2).abs() < 1e-6);
    }

    #[test]
    fn the_fuse_runs_for_a_frag_and_a_flashbang_only() {
        let left = fuse_left(Nade::Frag, 5.0, 6.0, 3.5).unwrap();
        assert!((left - 2.5).abs() < 1e-6);
        assert!(
            fuse_left(Nade::Frag, 5.0, 8.6, 3.5).unwrap() < 0.0,
            "goes off in the hand"
        );
        let fl = fuse_left(Nade::Flash, 5.0, 6.0, 3.5).unwrap();
        assert!((fl - (toon_shared::consts::FLASH_FUSE - 1.0)).abs() < 1e-6);
        assert_eq!(fuse_left(Nade::Molotov, 5.0, 60.0, 3.5), None);
        assert_eq!(fuse_left(Nade::Smoke, 5.0, 60.0, 3.5), None);
    }
}
