//! The squad panel in a battle royale match: names, health, who is down.

use super::*;

impl GameClient {
    /// The squad on the left: names, health, who is down.
    pub(super) fn draw_squad_panel(&self, ui: &Ui) {
        let Some(br) = &self.br else { return };
        if br.squad.len() < 2 {
            return;
        }
        let x = 16.0;
        let mut y = screen_height() * 0.5 - 20.0;
        for m in &br.squad {
            let c = self.mate_color(m.id);
            soft_rect(x, y, 190.0, 30.0, Color::new(0.0, 0.0, 0.0, 0.45));
            draw_rectangle(x, y, 5.0, 30.0, c);
            // the status on the right (down: the seconds left, or being picked up; out),
            // the name in what room is left
            let status: Option<(String, Color)> = if m.downed {
                Some(if m.reviving {
                    (
                        toon_shared::lang::pick(toon_shared::lang::squad::BEING_REVIVED)
                            .to_string(),
                        GOOD,
                    )
                } else {
                    (
                        format!(
                            "{} {:.0} {}",
                            toon_shared::lang::pick(toon_shared::lang::squad::DOWN_SHORT),
                            m.bleed_left,
                            t("с", "s")
                        ),
                        BAD,
                    )
                })
            } else if !m.alive {
                Some((t("вибув", "out").to_string(), MUTED))
            } else {
                None
            };
            let status_w = status
                .as_ref()
                .map_or(0.0, |(s, _)| ui.width(s, 12, false) + 8.0);
            let name = ui.fit(&m.name, 14, false, 170.0 - status_w);
            ui.text(
                &name,
                x + 12.0,
                y + 14.0,
                14,
                if m.alive { TEXT } else { MUTED },
            );
            let (frac, col) = if !m.alive {
                (0.0, MUTED)
            } else if m.downed {
                (m.hp / 100.0, BAD)
            } else {
                (m.hp / MAX_HEALTH, GOOD)
            };
            soft_rect(
                x + 12.0,
                y + 20.0,
                168.0,
                5.0,
                Color::new(0.0, 0.0, 0.0, 0.5),
            );
            draw_rectangle(x + 12.0, y + 20.0, 168.0 * frac.clamp(0.0, 1.0), 5.0, col);
            if let Some((label, c)) = status {
                let tw = ui.width(&label, 12, false);
                ui.text(&label, x + 184.0 - tw, y + 14.0, 12, c);
            }
            y += 34.0;
        }
    }
}
