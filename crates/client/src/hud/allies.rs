//! Our side on the screen: a marker and the distance over allies in sight (their name too
//! near the crosshair), a badge with the time left over a knocked-down squadmate, arrows
//! on the screen's edge for those out of sight, and notices when a squadmate goes down,
//! is being picked up, or is lost.
//!
//! The battle royale's squad only (team modes keep plain names over allies in sight, see
//! `hud/mod.rs`): the server sends nothing new about enemies for any of this. Sizes follow
//! the screen's height, never below a readable minimum.

use super::*;
use toon_shared::lang::{pick as pick_text, squad as words};

/// An ally as the HUD draws them.
pub(super) struct Ally {
    pub id: u8,
    pub name: String,
    pub feet: Vec3,
    pub color: Color,
    pub downed: bool,
    pub reviving: bool,
    /// Knocked down: seconds before they bleed out, and of how many.
    pub bleed: Option<(f32, f32)>,
}

impl GameClient {
    /// Our squadmates alive in the battle royale (where the squad list says, or nearer
    /// where we see them); nobody elsewhere.
    pub(super) fn allies(&self) -> Vec<Ally> {
        let Some(br) = self.br.as_ref().filter(|_| self.mode.solo()) else {
            return Vec::new();
        };
        br.squad
            .iter()
            .filter(|m| m.id != self.my_id && m.alive)
            .map(|m| Ally {
                id: m.id,
                name: m.name.clone(),
                feet: self
                    .remotes
                    .get(&m.id)
                    .filter(|r| r.alive)
                    .map_or(Vec3::from_array(m.pos), |r| r.pos),
                color: self.mate_color(m.id),
                downed: m.downed,
                reviving: m.reviving,
                bleed: m.downed.then(|| {
                    let most = self
                        .ally_watch
                        .get(&m.id)
                        .map_or(m.bleed_left, |w| w.bleed_most);
                    (m.bleed_left, most.max(m.bleed_left).max(0.1))
                }),
            })
            .collect()
    }

    /// Markers, badges and edge arrows for our squadmates in the battle royale (drawn over
    /// everything, so they show through walls).
    pub(super) fn draw_allies(&self, ui: &Ui, view: &View) {
        if !self.alive || self.killcam.is_some() {
            return;
        }
        let (w, h) = (screen_width(), screen_height());
        let s = (h / 720.0).max(0.8);
        let centre = vec2(w / 2.0, h / 2.0);
        let mut list = self.allies();
        // the knocked down last: on top, and their arrows over the others'
        list.sort_by_key(|a| a.downed);
        for a in &list {
            let head = a.feet + vec3(0.0, if a.downed { 0.7 } else { 2.05 }, 0.0);
            let d = a.feet.distance(view.pos);
            let on = view
                .project(head)
                .filter(|p| p.x > 0.0 && p.x < w && p.y > 0.0 && p.y < h);
            match on {
                Some(p) if a.downed => self.draw_downed_badge(ui, p, a, d, s),
                Some(p) => {
                    let near_aim = (p - centre).length() < h * 0.12;
                    draw_ally_marker(ui, p, a, d, near_aim, s);
                }
                None => self.draw_edge_arrow(ui, view, head, a, d, s),
            }
        }
    }

    /// Over a knocked-down squadmate: a red badge ringed in their colour, the time left
    /// before they bleed out going round it (green while they are being picked up).
    fn draw_downed_badge(&self, ui: &Ui, p: Vec2, a: &Ally, d: f32, s: f32) {
        let r = 12.0 * s;
        draw_circle(p.x, p.y, r + 4.0 * s, BLACK);
        draw_circle(p.x, p.y, r + 2.5 * s, a.color);
        draw_circle(p.x, p.y, r, BAD);
        draw_rectangle(p.x - 2.0 * s, p.y - 7.0 * s, 4.0 * s, 14.0 * s, WHITE);
        draw_rectangle(p.x - 7.0 * s, p.y - 2.0 * s, 14.0 * s, 4.0 * s, WHITE);
        if let Some((left, most)) = a.bleed {
            let col = if a.reviving { GOOD } else { WHITE };
            draw_ring_part(p, r + 8.0 * s, 3.0 * s, (left / most).clamp(0.0, 1.0), col);
            // (within reach the use hint says it all under the crosshair)
            if self.hold_target.is_some_and(|h| {
                h.kind == toon_shared::interact::Kind::Revive && h.id == a.id as u16
            }) {
                return;
            }
            let size = (14.0 * s).max(12.0) as u16;
            let label = if a.reviving {
                format!("{} · {}", a.name, pick_text(words::BEING_REVIVED))
            } else {
                format!(
                    "{} · {:.0} {} · {:.0} {}",
                    a.name,
                    left,
                    t("с", "s"),
                    d,
                    t("м", "m")
                )
            };
            let tw = ui.width(&label, size, true);
            ui.shadowed(&label, p.x - tw / 2.0, p.y + r + 22.0 * s, size, a.color);
        }
    }

    /// On the edge of the screen towards an ally out of sight: an arrow in their colour
    /// and how far; a knocked-down one's is red, ringed in their colour, and pulses.
    fn draw_edge_arrow(&self, ui: &Ui, view: &View, at: Vec3, a: &Ally, d: f32, s: f32) {
        let (w, h) = (screen_width(), screen_height());
        let c = view.matrix * at.extend(1.0);
        // in front (off the screen's side): straight towards them; behind us: low on the
        // screen, on their side (left or right)
        let dir = if c.w > 0.0 {
            vec2(c.x, -c.y).normalize_or(vec2(0.0, 1.0))
        } else {
            let side = c.x.signum();
            (vec2(side * 0.8, 1.0)).normalize()
        };
        let margin = 46.0 * s;
        let (rx, ry) = (w / 2.0 - margin, h / 2.0 - margin);
        // where the direction leaves the inner rectangle
        let k = (rx / dir.x.abs().max(1e-4)).min(ry / dir.y.abs().max(1e-4));
        let p = vec2(w / 2.0, h / 2.0) + dir * k;
        let perp = vec2(-dir.y, dir.x);
        let pulse = if a.downed {
            1.0 + 0.18 * (self.now * 7.0).sin() as f32
        } else {
            1.0
        };
        let len = (if a.downed { 20.0 } else { 15.0 }) * s * pulse;
        let tip = p + dir * len * 0.6;
        let back = p - dir * len * 0.5;
        let out = 3.0 * s;
        draw_triangle(
            tip + dir * out,
            back + perp * (len * 0.55 + out) - dir * out,
            back - perp * (len * 0.55 + out) - dir * out,
            if a.downed { a.color } else { BLACK },
        );
        draw_triangle(
            tip,
            back + perp * len * 0.55,
            back - perp * len * 0.55,
            if a.downed { BAD } else { a.color },
        );
        let size = (13.0 * s).max(12.0) as u16;
        let label = format!("{:.0} {}", d, t("м", "m"));
        let tw = ui.width(&label, size, true);
        let lp = p - dir * (len + 12.0 * s);
        ui.shadowed(
            &label,
            lp.x - tw / 2.0,
            lp.y + size as f32 / 3.0,
            size,
            if a.downed { BAD } else { a.color },
        );
    }

    /// The squad's notices at the top of the screen (over a scope's mask too): who went
    /// down and how far, who is being picked up, who is lost.
    pub(super) fn draw_ally_notices(&self, ui: &Ui) {
        let (w, h) = (screen_width(), screen_height());
        let s = (h / 720.0).max(0.8);
        let size = (20.0 * s).max(15.0) as u16;
        let mut y = h * 0.16;
        for n in self.ally_notices.iter().filter(|n| n.until > self.now) {
            let tw = ui.width(&n.text, size, true);
            soft_rect(
                w / 2.0 - tw / 2.0 - 12.0 * s,
                y - size as f32 - 4.0 * s,
                tw + 24.0 * s,
                size as f32 + 14.0 * s,
                Color::new(0.0, 0.0, 0.0, 0.55),
            );
            draw_rectangle(
                w / 2.0 - tw / 2.0 - 12.0 * s,
                y - size as f32 - 4.0 * s,
                4.0 * s,
                size as f32 + 14.0 * s,
                n.color,
            );
            ui.centered(&n.text, w / 2.0, y, size, n.color);
            y += size as f32 + 20.0 * s;
        }
    }
}

/// Over a squadmate in sight: an arrow pointing down at them in their colour, the
/// distance under it, their name over it only near the crosshair. Drawn over everything,
/// so it shows through walls; the text sits above the head, never on it.
fn draw_ally_marker(ui: &Ui, p: Vec2, a: &Ally, d: f32, near_aim: bool, s: f32) {
    let k = (8.5 * s).max(7.0);
    let size = (13.0 * s).max(12.0) as u16;
    let label = format!("{:.0} {}", d, t("м", "m"));
    let tw = ui.width(&label, size, true);
    let mut y = p.y - 2.0 * s;
    ui.shadowed(&label, p.x - tw / 2.0, y, size, a.color);
    y -= size as f32 + 2.0 * s;
    // the arrow: tip at the bottom, outlined in black
    let tip = vec2(p.x, y - 1.0 * s);
    let top = tip.y - k * 1.3;
    let o = 1.8 * s;
    draw_triangle(
        tip + vec2(0.0, o * 1.4),
        vec2(p.x - k - o * 1.3, top - o),
        vec2(p.x + k + o * 1.3, top - o),
        BLACK,
    );
    draw_triangle(tip, vec2(p.x - k, top), vec2(p.x + k, top), a.color);
    if near_aim {
        let size = (14.0 * s).max(12.0) as u16;
        let tw = ui.width(&a.name, size, true);
        ui.shadowed(&a.name, p.x - tw / 2.0, top - 6.0 * s, size, a.color);
    }
}

/// A part (`frac` of the way round, clockwise from the top) of a ring.
fn draw_ring_part(c: Vec2, r: f32, thick: f32, frac: f32, col: Color) {
    let n = 36;
    let k = (frac * n as f32).ceil() as usize;
    for i in 0..k {
        let a0 = i as f32 / n as f32 * std::f32::consts::TAU - std::f32::consts::FRAC_PI_2;
        let a1 = ((i + 1) as f32 / n as f32).min(frac) * std::f32::consts::TAU
            - std::f32::consts::FRAC_PI_2;
        draw_line(
            c.x + a0.cos() * r,
            c.y + a0.sin() * r,
            c.x + a1.cos() * r,
            c.y + a1.sin() * r,
            thick,
            col,
        );
    }
}
