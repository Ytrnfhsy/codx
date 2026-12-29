//! The arcade modes on the screen: the siege's wave, respawns, boss and cards, the gun
//! ladder, Domination's points; and medals and challenges as they are earned.

use super::*;
use crate::progress::{Medal, Note, Toast, TOAST};
use toon_shared::arcade::{self, ModeInfo, PointInfo, Rarity, SiegeInfo, Twist, LADDER_STEPS};

const DARK: Color = Color::new(0.0, 0.0, 0.0, 0.55);

fn rarity_color(r: Rarity) -> Color {
    match r {
        Rarity::Common => Color::new(0.62, 0.78, 0.95, 1.0),
        Rarity::Rare => Color::new(0.80, 0.55, 1.0, 1.0),
        Rarity::Epic => Color::new(1.0, 0.72, 0.25, 1.0),
    }
}

pub(super) fn point_letter(k: usize) -> &'static str {
    ["A", "B", "C"][k.min(2)]
}

/// A round share of `k` (0..1) of a disc, from the top clockwise.
fn pie(x: f32, y: f32, r: f32, k: f32, c: Color) {
    let steps = 28;
    let at = |i: f32| {
        let a = -std::f32::consts::FRAC_PI_2 + i / steps as f32 * std::f32::consts::TAU;
        vec2(x + a.cos() * r, y + a.sin() * r)
    };
    let full = k.clamp(0.0, 1.0) * steps as f32;
    let mut i = 0.0;
    while i < full {
        draw_triangle(vec2(x, y), at(i), at((i + 1.0).min(full)), c);
        i += 1.0;
    }
}

impl GameClient {
    pub(crate) fn siege(&self) -> Option<&SiegeInfo> {
        match &self.mode_info {
            Some(ModeInfo::Siege(s)) => Some(s),
            _ => None,
        }
    }

    pub(super) fn points(&self) -> &[PointInfo] {
        match &self.mode_info {
            Some(ModeInfo::Dom(p)) => p,
            _ => &[],
        }
    }

    /// The most health we have now (a siege's cards raise it).
    pub(super) fn max_hp(&self) -> f32 {
        self.siege()
            .map_or(MAX_HEALTH, |s| arcade::max_health(&s.deck))
    }

    pub(super) fn owner_color(&self, o: Option<Team>) -> Color {
        match o {
            None => Color::new(0.75, 0.78, 0.82, 1.0),
            Some(t) if self.team.is_playing() && t != self.team => BAD,
            Some(t) => self.tcol(t),
        }
    }

    /// The panel under the minimap, for the modes that have one of their own.
    /// (True: drawn, no scores wanted.)
    pub(super) fn draw_mode_panel(&self, ui: &Ui, x: f32, y: f32, bw: f32) -> bool {
        if self.state != MatchState::Playing {
            return false;
        }
        match &self.mode_info {
            Some(ModeInfo::Siege(s)) => {
                soft_rect(x - 4.0, y - 4.0, bw + 8.0, 64.0, DARK);
                let title = if s.fighting {
                    tr!("Хвиля {}", "Wave {}", s.wave)
                } else {
                    tr!("Далі хвиля {}", "Next: wave {}", s.wave)
                };
                let size = if s.fighting { 20 } else { 15 };
                ui.shadowed(&title, x + 4.0, y + 18.0, size, ACCENT);
                let time = fmt_time(self.time_left);
                let tw = ui.width(&time, 16, true);
                ui.shadowed(&time, x + bw - tw - 4.0, y + 18.0, 16, TEXT);
                let lives = tr!("Відродження: {}", "Respawns: {}", s.lives);
                let c = if s.lives == 0 { BAD } else { TEXT };
                ui.shadowed(&lives, x + 4.0, y + 38.0, 15, c);
                let line = tr!("Очки: {}", "Score: {}", s.score);
                ui.shadowed(&line, x + 4.0, y + 56.0, 14, MUTED);
                // the cards we have
                for (i, (card, n)) in s.deck.iter().enumerate() {
                    let yy = y + 80.0 + i as f32 * 18.0;
                    let label = if *n > 1 {
                        format!("{} ×{n}", card.name())
                    } else {
                        card.name().to_string()
                    };
                    draw_circle(x + 8.0, yy - 4.0, 4.0, rarity_color(card.rarity()));
                    ui.shadowed(&label, x + 18.0, yy, 13, TEXT);
                }
                true
            }
            _ => false,
        }
    }

    /// The top of the screen: who is winning what.
    pub(super) fn draw_mode_top(&self, ui: &Ui) {
        if self.state != MatchState::Playing || self.big_map {
            return;
        }
        let cx = screen_width() / 2.0;
        // (the FPS counter is above)
        let top = 32.0;
        match &self.mode_info {
            Some(ModeInfo::Siege(s)) if s.fighting => {
                let mut text = tr!("Ворогів: {}", "Enemies: {}", s.left);
                if s.twist != Twist::None {
                    text = format!("{} · {text}", s.twist.name());
                }
                let tw = ui.width(&text, 20, true);
                soft_rect(cx - tw / 2.0 - 14.0, top + 6.0, tw + 28.0, 30.0, DARK);
                ui.centered(&text, cx, top + 28.0, 20, TEXT);
                if let Some(b) = s.boss {
                    let bw = (screen_width() * 0.34).clamp(260.0, 520.0);
                    let (x, y) = (cx - bw / 2.0, top + 60.0);
                    ui.centered(arcade::Foe::Boss.name(), cx, y - 5.0, 16, ACCENT);
                    soft_rect(x - 3.0, y - 1.0, bw + 6.0, 16.0, DARK);
                    draw_rectangle(x, y + 2.0, bw * b as f32 / 100.0, 10.0, BAD);
                }
            }
            Some(ModeInfo::Gun(g)) => {
                let step = (g.level + 1).min(LADDER_STEPS);
                let text = tr!(
                    "Сходинка {step} із {LADDER_STEPS}",
                    "Step {step} of {LADDER_STEPS}"
                );
                let next = match (arcade::ladder_gun(g.level), arcade::ladder_gun(g.level + 1)) {
                    (None, _) => t(
                        "ОСТАННЯ СХОДИНКА: убий НОЖЕМ!",
                        "THE LAST STEP: a KNIFE kill!",
                    )
                    .to_string(),
                    (_, Some(w)) => tr!("далі {}", "next: {}", w.def().name()),
                    _ => t("далі НІЖ", "next: THE KNIFE").to_string(),
                };
                let lead = tr!(
                    "Попереду: {} ({})",
                    "In the lead: {} ({})",
                    g.leader,
                    (g.best + 1).min(LADDER_STEPS)
                );
                let bw = [(&text, 20), (&next, 15), (&lead, 14)]
                    .iter()
                    .map(|(s, z)| ui.width(s, *z, true))
                    .fold(240.0, f32::max);
                soft_rect(cx - bw / 2.0 - 14.0, top + 6.0, bw + 28.0, 78.0, DARK);
                ui.centered(&text, cx, top + 27.0, 20, ACCENT);
                let k = g.level as f32 / LADDER_STEPS as f32;
                draw_rectangle(
                    cx - bw / 2.0,
                    top + 33.0,
                    bw,
                    4.0,
                    Color::new(1.0, 1.0, 1.0, 0.15),
                );
                draw_rectangle(cx - bw / 2.0, top + 33.0, bw * k, 4.0, ACCENT);
                ui.centered(&next, cx, top + 54.0, 15, TEXT);
                ui.centered(&lead, cx, top + 74.0, 14, MUTED);
            }
            Some(ModeInfo::Dom(points)) => {
                soft_rect(cx - 96.0, top + 6.0, 192.0, 52.0, DARK);
                for (k, p) in points.iter().enumerate() {
                    self.draw_point(
                        ui,
                        p,
                        k,
                        vec2(cx + (k as f32 - 1.0) * 58.0, top + 32.0),
                        19.0,
                    );
                }
            }
            _ => {}
        }
    }

    /// A point's badge: its owner's colour, whoever is taking it filling it round.
    fn draw_point(&self, ui: &Ui, p: &PointInfo, k: usize, at: Vec2, r: f32) {
        draw_circle(at.x, at.y, r + 3.0, Color::new(0.0, 0.0, 0.0, 0.7));
        draw_circle(at.x, at.y, r, with_alpha(self.owner_color(p.owner), 0.85));
        if p.taker.is_some() && p.progress > 0 {
            pie(
                at.x,
                at.y,
                r,
                p.progress as f32 / 100.0,
                self.owner_color(p.taker),
            );
        }
        if p.contested && (self.now * 4.0).fract() < 0.5 {
            draw_circle_lines(at.x, at.y, r + 2.0, 3.0, ACCENT);
        }
        let l = point_letter(k);
        let size = (r * 1.15) as u16;
        let lw = ui.width(l, size, true);
        ui.shadowed(l, at.x - lw / 2.0, at.y + size as f32 * 0.36, size, WHITE);
    }

    /// The points over the world, with how far they are; what is happening on ours.
    pub(super) fn draw_point_markers(&self, ui: &Ui, view: &View) {
        if self.state != MatchState::Playing {
            return;
        }
        let me = self.body.pos;
        for (k, p) in self.points().iter().enumerate() {
            let pos = Vec3::from_array(p.pos);
            if self.alive && pos.distance(me) < arcade::POINT_RADIUS {
                let text = if p.contested {
                    t(
                        "Точка оспорюється: виженіть ворога",
                        "Contested: get the enemy off it",
                    )
                } else if p.owner == Some(self.team) {
                    t("Точка наша", "The point is ours")
                } else {
                    t("Захоплення…", "Taking the point…")
                };
                ui.centered(text, screen_width() / 2.0, 116.0, 18, ACCENT);
                continue;
            }
            let Some(sp) = view.project(pos + vec3(0.0, 2.6, 0.0)) else {
                continue;
            };
            self.draw_point(ui, p, k, sp, 13.0);
            let d = tr!("{:.0}м", "{:.0}m", pos.distance(me));
            let tw = ui.width(&d, 12, true);
            ui.shadowed(&d, sp.x - tw / 2.0, sp.y + 29.0, 12, TEXT);
        }
    }

    /// Health, as a bar with numbers: in a siege it is more than a hundred.
    pub(super) fn draw_siege_health(&self, ui: &Ui) {
        if self.siege().is_none() || !self.alive || self.piloting.is_some() {
            return;
        }
        let most = self.max_hp();
        let (x, y, w) = (16.0, screen_height() - 34.0, 220.0);
        let k = (self.me.hp / most).clamp(0.0, 1.0);
        soft_rect(x - 3.0, y - 3.0, w + 6.0, 22.0, DARK);
        draw_rectangle(x, y, w * k, 16.0, if k < 0.3 { BAD } else { GOOD });
        ui.shadowed(
            &format!("{:.0} / {most:.0}", self.me.hp.ceil().max(1.0)),
            x + 8.0,
            y + 13.0,
            14,
            TEXT,
        );
    }

    /// The three cards to pick one of (keys 1, 2 and 3).
    pub(super) fn draw_cards(&self, ui: &Ui) {
        let Some(s) = self.siege().filter(|s| !s.offer.is_empty()) else {
            return;
        };
        if self.overlay != Overlay::None || self.state != MatchState::Playing {
            return;
        }
        let (w, h) = (screen_width(), screen_height());
        let cw = ((w - 80.0) / 3.0).min(236.0);
        let (ch, gap) = (112.0, 12.0);
        let x0 = (w - 3.0 * cw - 2.0 * gap) / 2.0;
        let y0 = h * 0.60;
        ui.centered(
            t("Обери картку: 1, 2 або 3", "Pick a card: 1, 2 or 3"),
            w / 2.0,
            y0 - 12.0,
            20,
            ACCENT,
        );
        for (i, c) in s.offer.iter().enumerate() {
            let x = x0 + i as f32 * (cw + gap);
            let col = rarity_color(c.rarity());
            round_rect(x - 2.0, y0 - 2.0, cw + 4.0, ch + 4.0, 12.0, col);
            round_rect(x, y0, cw, ch, 10.0, Color::new(0.08, 0.1, 0.16, 1.0));
            draw_circle(x + 22.0, y0 + 24.0, 14.0, col);
            let n = format!("{}", i + 1);
            let nw = ui.width(&n, 18, true);
            ui.bold(
                &n,
                x + 22.0 - nw / 2.0,
                y0 + 30.0,
                18,
                Color::new(0.08, 0.1, 0.16, 1.0),
            );
            ui.bold(
                &ui.fit(c.name(), 16, true, cw - 52.0),
                x + 44.0,
                y0 + 30.0,
                16,
                TEXT,
            );
            for (k, line) in wrap(ui, c.text(), 14, cw - 24.0).iter().enumerate() {
                ui.text(line, x + 12.0, y0 + 58.0 + k as f32 * 17.0, 14, TEXT);
            }
            ui.text(c.rarity().name(), x + 12.0, y0 + ch - 9.0, 12, col);
            let have = arcade::count(&s.deck, *c);
            if have > 0 {
                let l = tr!("є ×{have}", "have ×{have}");
                let lw = ui.width(&l, 12, false);
                ui.text(&l, x + cw - 12.0 - lw, y0 + ch - 9.0, 12, MUTED);
            }
        }
    }

    /// A medal, a challenge done, a new rank: one after the other.
    pub(super) fn draw_toasts(&self, ui: &Ui) {
        let Some((toast, since)) = self.progress.shown.first() else {
            return;
        };
        let age = (self.now - since) as f32;
        if age < 0.0 {
            return;
        }
        let a = (age / 0.15).min(1.0) * ((TOAST as f32 - age) / 0.4).clamp(0.0, 1.0);
        // (pops in, then rests)
        let pop = 1.0 + 0.5 * (1.0 - (age / 0.18).min(1.0)).powi(2);
        let (cx, y) = (screen_width() / 2.0, screen_height() * 0.2);
        let (title, sub, rgb) = match toast {
            Toast::Medal(m) => (
                m.name().to_string(),
                tr!("+{} досвіду", "+{} XP", m.xp()),
                m.rgb(),
            ),
            Toast::Note(Note::Done(g, n)) => (
                t("Завдання дня виконано!", "Daily challenge done!").to_string(),
                format!(
                    "{} · +{}",
                    g.text(*n),
                    tr!("{} досвіду", "{} XP", crate::progress::CHALLENGE_XP)
                ),
                [155, 227, 122],
            ),
            Toast::Note(Note::AllThree(days)) => (
                t("Усі завдання дня!", "All of today's challenges!").to_string(),
                tr!("Днів поспіль: {days}", "Days in a row: {days}"),
                [255, 201, 74],
            ),
            Toast::Note(Note::Rank(r)) => (
                tr!("Новий ранг: {r}", "Rank up: {r}"),
                crate::progress::rank_name(*r).to_string(),
                [255, 201, 74],
            ),
        };
        let c = with_alpha(Color::from_rgba(rgb[0], rgb[1], rgb[2], 255), a);
        draw_medal(cx, y, 21.0 * pop, c, a);
        ui.centered(&title, cx, y + 44.0, 20, c);
        ui.centered(&sub, cx, y + 62.0, 14, with_alpha(TEXT, a));
    }
}

/// A medal: a disc with a star on it.
pub(crate) fn draw_medal(x: f32, y: f32, r: f32, c: Color, a: f32) {
    draw_circle(x, y, r + 3.0, Color::new(0.0, 0.0, 0.0, 0.6 * a));
    draw_circle(x, y, r, c);
    draw_circle(x, y, r * 0.8, Color::new(0.09, 0.11, 0.17, a));
    let at = |k: usize, r: f32| {
        let t = -std::f32::consts::FRAC_PI_2 + k as f32 * std::f32::consts::PI / 5.0;
        vec2(x + t.cos() * r, y + t.sin() * r)
    };
    let (far, near) = (r * 0.66, r * 0.28);
    for k in 0..5 {
        let (tip, l, rr) = (
            at(k * 2, far),
            at((k * 2 + 9) % 10, near),
            at(k * 2 + 1, near),
        );
        draw_triangle(tip, l, rr, c);
        draw_triangle(vec2(x, y), l, rr, c);
    }
}

/// Words on as many lines as they need.
fn wrap(ui: &Ui, s: &str, size: u16, w: f32) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for word in s.split(' ') {
        match out.last_mut() {
            Some(l) if ui.width(&format!("{l} {word}"), size, false) <= w => {
                l.push(' ');
                l.push_str(word);
            }
            _ => out.push(word.to_string()),
        }
    }
    out
}

/// The match's medals, one line: «★ Помста ×2 · Клинок».
pub(crate) fn medals_line(m: &[Medal]) -> String {
    Medal::ALL
        .iter()
        .filter_map(|k| {
            let n = m.iter().filter(|x| *x == k).count();
            match n {
                0 => None,
                1 => Some(k.name().to_string()),
                _ => Some(format!("{} ×{n}", k.name())),
            }
        })
        .collect::<Vec<_>>()
        .join(" · ")
}
