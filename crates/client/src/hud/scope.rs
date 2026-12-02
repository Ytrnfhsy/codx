//! Looking through a scope: the mask, the reticle and the holdover mark.

use super::*;

impl GameClient {
    pub(super) fn draw_scope(&self) {
        let (w, h) = (screen_width(), screen_height());
        let r = h * 0.46;
        let (cx, cy) = (w / 2.0, h / 2.0);
        let black = Color::new(0.02, 0.02, 0.03, 1.0);
        let s = (h / 720.0).max(0.8);
        draw_rectangle(0.0, 0.0, cx - r, h, black);
        draw_rectangle(cx + r, 0.0, w - cx - r, h, black);
        // everything outside the round view is black (a ring of quads out past the
        // square's corners)
        let n = 72;
        let far = r * 1.5;
        for i in 0..n {
            let a0 = i as f32 / n as f32 * std::f32::consts::TAU;
            let a1 = (i + 1) as f32 / n as f32 * std::f32::consts::TAU;
            let (p0, p1) = (
                vec2(cx + a0.cos() * r, cy + a0.sin() * r),
                vec2(cx + a1.cos() * r, cy + a1.sin() * r),
            );
            let (q0, q1) = (
                vec2(cx + a0.cos() * far, cy + a0.sin() * far),
                vec2(cx + a1.cos() * far, cy + a1.sin() * far),
            );
            draw_triangle(p0, q0, q1, black);
            draw_triangle(p0, q1, p1, black);
        }
        draw_circle_lines(cx, cy, r, 4.0 * s, black);
        draw_rectangle(cx - r, 0.0, 2.0 * r, cy - r + 2.0, black);
        draw_rectangle(cx - r, cy + r - 2.0, 2.0 * r, h - cy - r + 2.0, black);
        draw_line(cx - r, cy, cx + r, cy, 2.0 * s, black);
        draw_line(cx, cy - r, cx, cy + r, 2.0 * s, black);
        draw_line(cx - r, cy, cx - 30.0 * s, cy, 5.0 * s, black);
        draw_line(cx + 30.0 * s, cy, cx + r, cy, 5.0 * s, black);
        // (the thick post starts low: the holdover mark moves along the thin line above it)
        draw_line(cx, cy + r * 0.62, cx, cy + r, 5.0 * s, black);
        draw_circle(cx, cy, 2.0 * s, BAD);
    }

    /// The scope's holdover: one yellow mark on the cross's upright at the hold for the
    /// distance the rangefinder found (the gun's real ballistics at this zoom), moving
    /// there smoothly (`hold_shown`), and that distance by it in small yellow figures; a
    /// held distance (an enemy's, kept 2 s) makes the mark thicker, with a lock by it.
    /// Nothing found: no mark, "— m".
    pub(super) fn draw_holdover(&self, ui: &Ui, fovy: f32) {
        let (w, h) = (screen_width(), screen_height());
        let (cx, cy) = (w / 2.0, h / 2.0);
        let r = h * 0.46;
        let v = toon_shared::ballistics::Ballistics::of(self.weapon());
        // pixels per radian at the centre of this view
        let px = (h * 0.5) / (fovy * 0.5).tan();
        // every size from the screen's height (720 p as the base), never below readable
        let s = (h / 720.0).max(0.8);
        let size = (14.0 * s).max(12.0) as u16;
        let gold = Color::new(1.0, 0.79, 0.29, 1.0);
        let Some(d) = self.hold_shown else {
            let t = format!("— {}", t("м", "m"));
            ui.shadowed(&t, cx + 14.0 * s, cy - 8.0 * s, size, gold);
            return;
        };
        let dy = hold_dy(&|m| (v.drop_at(m) / m).atan() * px, d, r * 0.9, s);
        let y = cy + dy;
        let locked = self.hold_locked();
        let hw = (h * 0.026).max(12.0);
        let th = (h / 720.0 * if locked { 2.6 } else { 1.6 }).max(1.2);
        let edge = (h / 720.0).max(1.0);
        // a dark outline first: seen on the sky and on snow and sand alike
        draw_rectangle(
            cx - hw - edge,
            y - th / 2.0 - edge,
            2.0 * (hw + edge),
            th + 2.0 * edge,
            Color::new(0.02, 0.02, 0.03, 0.9),
        );
        draw_rectangle(cx - hw, y - th / 2.0, 2.0 * hw, th, gold);
        let label = format!("{d:.0} {}", t("м", "m"));
        let mut x = cx + hw + 7.0 * s;
        if locked {
            draw_lock(x + 4.0 * s, y, s, gold);
            x += 13.0 * s;
        }
        ui.shadowed(&label, x, y + size as f32 * 0.36, size, gold);
    }
}

/// How far below the centre (px) the hold for `d` metres is (`drop_px`: that for any
/// distance), never above the centre and no further down than `limit` (the view's edge);
/// within 100 m, or a hold of under 3 px (× `s`), is the centre itself (close by, the
/// little there is is the sight standing over the barrel).
pub(super) fn hold_dy(drop_px: &dyn Fn(f32) -> f32, d: f32, limit: f32, s: f32) -> f32 {
    if !d.is_finite() || d <= 100.0 {
        return 0.0;
    }
    let dy = drop_px(d).clamp(0.0, limit);
    if dy < 3.0 * s {
        0.0
    } else {
        dy
    }
}

/// The distance the mark shows a frame later: towards what the rangefinder says over
/// about 0.1 s, at once where nothing was shown, none where nothing is found.
pub fn smooth_hold(shown: Option<f32>, found: Option<f32>, dt: f32) -> Option<f32> {
    let found = found?;
    Some(match shown {
        Some(s) if s.is_finite() => s + (found - s) * (1.0 - (-dt / 0.1).exp()),
        _ => found,
    })
}

/// A small padlock centred at (x, y).
fn draw_lock(x: f32, y: f32, s: f32, c: Color) {
    let ink = Color::new(0.02, 0.02, 0.03, 0.9);
    draw_circle_lines(x, y - 2.5 * s, 3.0 * s, 2.6 * s, ink);
    draw_circle_lines(x, y - 2.5 * s, 3.0 * s, 1.4 * s, c);
    draw_rectangle(x - 4.6 * s, y - 1.6 * s, 9.2 * s, 7.2 * s, ink);
    draw_rectangle(x - 3.8 * s, y - 0.8 * s, 7.6 * s, 5.6 * s, c);
}

#[cfg(test)]
mod tests {
    use super::*;
    use toon_shared::ballistics::Ballistics;
    use toon_shared::weapons::WeaponId;

    /// Every gun, through every magnification it can have (each sight's least and most,
    /// its own scope), on a 720 p and a 1080 p screen: the mark goes down as the distance
    /// grows, never above the centre nor out of the view, and sits on the centre close by
    /// (up to 100 m).
    #[test]
    fn the_mark_goes_down_with_the_distance_on_every_scope() {
        let mut zooms = vec![];
        for l in 0..=4u8 {
            let (a, b) = toon_shared::inventory::sight_zoom_range(l);
            zooms.extend([a, b]);
        }
        for h in [720.0f32, 1080.0] {
            let s = (h / 720.0).max(0.8);
            for w in WeaponId::all() {
                let v = Ballistics::of(w);
                let (lo, hi) = w.zoom_range();
                for zoom in zooms.iter().copied().chain([lo, hi, w.def().ads_zoom]) {
                    let hf = 80f32.to_radians();
                    let fy = 2.0 * ((hf * 0.5).tan() / (16.0 / 9.0)).atan();
                    let fy = 2.0 * ((fy * 0.5).tan() / zoom.max(1.0)).atan();
                    let px = (h * 0.5) / (fy * 0.5).tan();
                    let drop = |m: f32| (v.drop_at(m) / m).atan() * px;
                    let limit = h * 0.46 * 0.9;
                    let mut last = 0.0;
                    for m in (50..=1500).step_by(50) {
                        let dy = hold_dy(&drop, m as f32, limit, s);
                        assert!((0.0..=limit).contains(&dy), "{w:?} ×{zoom}: {dy}");
                        assert!(dy >= last - 0.01, "{w:?} ×{zoom}: up again at {m} m");
                        last = dy;
                    }
                    for m in [10.0, 50.0, 100.0] {
                        let near = hold_dy(&drop, m, limit, s);
                        assert!(near == 0.0, "{w:?} ×{zoom}: {near} px off centre at {m} m");
                    }
                }
            }
        }
    }

    /// The mark moves smoothly: no jump when the range changes, there within about
    /// 0.3 s, and gone the moment nothing is found.
    #[test]
    fn the_mark_moves_smoothly() {
        let dt = 1.0 / 60.0;
        let mut shown = smooth_hold(None, Some(300.0), dt);
        assert_eq!(shown, Some(300.0), "the first range: at once");
        shown = smooth_hold(shown, Some(500.0), dt);
        let first = shown.unwrap();
        assert!(first > 300.0 && first < 340.0, "a jump: {first}");
        for _ in 0..18 {
            shown = smooth_hold(shown, Some(500.0), dt);
        }
        assert!((shown.unwrap() - 500.0).abs() < 10.0, "{shown:?}");
        assert_eq!(smooth_hold(shown, None, dt), None);
    }
}
