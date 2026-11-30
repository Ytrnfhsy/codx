//! Looking through a scope: the mask, the reticle and the holdover ladder.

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
        // (the thick post starts low: the holdover ladder sits on the thin line above it)
        draw_line(cx, cy + r * 0.62, cx, cy + r, 5.0 * s, black);
        draw_circle(cx, cy, 2.0 * s, BAD);
    }

    /// The scope's holdover: a ladder under the centre, one mark per hundred metres (where
    /// to put the target for the bullet to drop onto it, worked out from the gun's real
    /// ballistics and this zoom), hundreds written by every other one; a yellow mark at
    /// the hold for the range found, and the same in words.
    pub(super) fn draw_holdover(&self, ui: &Ui, fovy: f32) {
        let (w, h) = (screen_width(), screen_height());
        let (cx, cy) = (w / 2.0, h / 2.0);
        let r = h * 0.46;
        let v = toon_shared::ballistics::Ballistics::of(self.weapon());
        // pixels per radian at the centre of this view
        let px = (h * 0.5) / (fovy * 0.5).tan();
        let drop_px = |m: f32| -> f32 { (v.drop_at(m) / m).atan() * px };
        let ink = Color::new(0.04, 0.04, 0.06, 0.95);
        // every size from the screen's height (720 p as the base), never below readable
        let s = (h / 720.0).max(0.8);
        let size = (14.0 * s).max(12.0) as u16;
        let most = v.max_range.min(1500.0);
        let rungs = ladder(&drop_px, most, r * 0.8, s, size as f32);
        if rungs.is_empty() {
            // the bullet hardly drops at this magnification: say so instead of a ladder
            // squeezed into a line
            let note = tr!("до {:.0} м — у центр", "to {:.0} m — dead centre", most);
            let tw = ui.width(&note, size, true);
            ui.shadowed(&note, cx - tw / 2.0, cy + r * 0.3, size, TEXT);
        }
        for g in &rungs {
            let y = cy + g.dy;
            let hw = if g.label { 16.0 * s } else { 8.0 * s };
            draw_line(
                cx - hw,
                y,
                cx + hw,
                y,
                if g.label { 2.2 * s } else { 1.6 * s },
                ink,
            );
            if g.label {
                // the numbers left and right by turns: they do not crowd one another
                let hundreds = (g.metres / 100.0).round() as i32;
                let t = format!("{hundreds}");
                let tw = ui.width(&t, size, true);
                let x = if g.left {
                    cx - hw - 7.0 * s - tw
                } else {
                    cx + hw + 7.0 * s
                };
                ui.bold(&t, x, y + size as f32 * 0.38, size, ink);
            }
        }
        // the hold for the range found
        let Some(d) = self.hold_range() else { return };
        let y = cy + if d > 100.0 { drop_px(d) } else { 0.0 };
        let flat = drop_px(d) < 2.0 * s;
        let gold = Color::new(1.0, 0.79, 0.29, 1.0);
        draw_triangle(
            vec2(cx + 20.0 * s, y),
            vec2(cx + 31.0 * s, y - 6.0 * s),
            vec2(cx + 31.0 * s, y + 6.0 * s),
            gold,
        );
        let n = d / 100.0;
        let hold = if d <= 120.0 || flat {
            t("у центр", "dead centre").to_string()
        } else if (n - n.round()).abs() < 0.2 {
            tr!("на риску {:.0}", "on mark {:.0}", n.round())
        } else {
            tr!(
                "між {:.0} і {:.0}",
                "between {:.0} and {:.0}",
                n.floor(),
                n.floor() + 1.0
            )
        };
        let (text, sz) = (format!("{d:.0} {} · {}", t("м", "m"), hold), s);
        ui.centered(
            &text,
            cx,
            cy + r - 40.0 * sz,
            (20.0 * sz).max(16.0) as u16,
            gold,
        );
    }
}

/// One mark of the holdover ladder: how far, how far below the centre (px), whether it is
/// numbered and on which side.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Rung {
    pub metres: f32,
    pub dy: f32,
    pub label: bool,
    pub left: bool,
}

/// The holdover ladder for a gun and magnification (`drop_px`: how far below the centre
/// the hold for a distance is, px) down to `limit` px: a mark every 100 m while marks
/// stand at least 7 px (× `s`) apart, else every 200, 400 or 800 m; numbers on every other
/// mark, or fewer while numbers `size` px tall would touch. Nothing when the whole ladder
/// would fit in 12 px (× `s`): the bullet hardly drops, aim at the centre.
pub(super) fn ladder(
    drop_px: &dyn Fn(f32) -> f32,
    most: f32,
    limit: f32,
    s: f32,
    size: f32,
) -> Vec<Rung> {
    if drop_px(most) < 12.0 * s {
        return Vec::new();
    }
    let gap = |n: f32| drop_px(100.0 + 100.0 * n) - drop_px(100.0);
    let mut step = 1.0;
    while step < 8.0 && gap(step) < 7.0 * s {
        step *= 2.0;
    }
    let mut label = 2.0 * step;
    while label < 16.0 && gap(label) < size * 1.25 {
        label *= 2.0;
    }
    let mut out = Vec::new();
    let mut m = 100.0 * step;
    while m <= most {
        let dy = drop_px(m);
        if dy > limit {
            break;
        }
        let k = (m / 100.0).round();
        let numbered = (k % label).abs() < 0.5;
        out.push(Rung {
            metres: m,
            dy,
            label: numbered,
            left: numbered && ((k / label).round() as i32) % 2 == 1,
        });
        m += 100.0 * step;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use toon_shared::ballistics::Ballistics;
    use toon_shared::weapons::WeaponId;

    /// Every gun, through every magnification it can have (each sight's least and most,
    /// its own scope), on a 720 p and a 1080 p screen: marks never closer than 7 px × s,
    /// numbers never touching, all within the limit.
    #[test]
    fn the_ladder_stays_readable_on_every_scope() {
        let mut zooms = vec![];
        for l in 0..=4u8 {
            let (a, b) = toon_shared::inventory::sight_zoom_range(l);
            zooms.extend([a, b]);
        }
        for h in [720.0f32, 1080.0] {
            let s = (h / 720.0).max(0.8);
            let size = (14.0 * s).max(12.0);
            for w in WeaponId::all() {
                let v = Ballistics::of(w);
                let (lo, hi) = w.zoom_range();
                for zoom in zooms.iter().copied().chain([lo, hi, w.def().ads_zoom]) {
                    let hf = 80f32.to_radians();
                    let fy = 2.0 * ((hf * 0.5).tan() / (16.0 / 9.0)).atan();
                    let fy = 2.0 * ((fy * 0.5).tan() / zoom.max(1.0)).atan();
                    let px = (h * 0.5) / (fy * 0.5).tan();
                    let drop = |m: f32| (v.drop_at(m) / m).atan() * px;
                    let limit = h * 0.46 * 0.8;
                    let rungs = ladder(&drop, v.max_range.min(1500.0), limit, s, size);
                    for pair in rungs.windows(2) {
                        let gap = pair[1].dy - pair[0].dy;
                        assert!(
                            gap >= 7.0 * s - 0.01 || pair[1].metres / 100.0 >= 8.0,
                            "{w:?} ×{zoom} at {h}: marks {gap:.1} px apart"
                        );
                    }
                    let numbered: Vec<&Rung> = rungs.iter().filter(|r| r.label).collect();
                    for pair in numbered.windows(2) {
                        assert!(
                            pair[1].dy - pair[0].dy >= size * 1.25 - 0.01,
                            "{w:?} ×{zoom} at {h}: numbers touch"
                        );
                    }
                    assert!(rungs.iter().all(|r| r.dy <= limit));
                }
            }
        }
    }
}
