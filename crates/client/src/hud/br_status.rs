//! The battle royale's own status: the panel, alerts, and the screen once knocked out.

use super::*;
use toon_shared::protocol::{BrMoment, BrSummary, MomentKind};

/// Where the report starts, as a share of the screen's height.
const REPORT_TOP: f32 = 0.08;
const KILLER_H: f32 = 28.0;
const TITLE_H: f32 = 76.0;
const STATS_H: f32 = 52.0;
const ROW_H: f32 = 21.0;
/// Moments shown at most.
const MOMENTS: usize = 5;

fn squad_height(s: &BrSummary) -> f32 {
    if s.squad.is_empty() {
        0.0
    } else {
        ROW_H * (s.squad.len() + 1) as f32 + 10.0
    }
}

fn moments_height(s: &BrSummary) -> f32 {
    if s.moments.is_empty() {
        0.0
    } else {
        ROW_H * (s.moments.len().min(MOMENTS) + 1) as f32 + 10.0
    }
}

/// The report's height (the line of records at the bottom included).
fn report_height(s: &BrSummary, killer: bool) -> f32 {
    let k = if killer { KILLER_H } else { 0.0 };
    k + TITLE_H + STATS_H + squad_height(s) + moments_height(s) + 32.0
}

/// A way gone, in metres or kilometres.
fn way(m: f32) -> String {
    if m < 1000.0 {
        tr!("{:.0} м", "{:.0} m", m)
    } else {
        tr!("{:.1} км", "{:.1} km", m / 1000.0)
    }
}

/// Who did what to whom, and how far.
fn moment_line(m: &BrMoment) -> String {
    let gun = m
        .weapon
        .map(|w| format!(" · {}", w.def().name()))
        .unwrap_or_default();
    match m.kind {
        MomentKind::LastShot | MomentKind::LongKill => {
            tr!(
                "{} → {} · {:.0} м{gun}",
                "{} → {} · {:.0} m{gun}",
                m.who,
                m.whom,
                m.value
            )
        }
        MomentKind::ReviveUnderFire => tr!("{} підняв {}", "{} picked up {}", m.who, m.whom),
        MomentKind::SquadWipe => tr!(
            "{} → {}, останній із загону{gun}",
            "{} → {}, the last of their squad{gun}",
            m.who,
            m.whom
        ),
    }
}

impl GameClient {
    /// The battle royale report shown now, and who got us (None: not shown).
    fn br_report(&self) -> Option<(BrSummary, Option<String>)> {
        let mut s = self.br.as_ref()?.summary.clone()?;
        if !(self.br_out() || self.match_end.is_some()) || self.killcam.is_some() {
            return None;
        }
        // (the server leaves bots out when it hides them; the player may for themselves)
        if self.hide_bot_stats {
            s.squad.retain(|m| !m.bot);
            s.moments.retain(|m| m.mine || !m.bot);
        }
        let killer = self
            .death_info
            .as_ref()
            .filter(|_| s.place != 1)
            .map(|(killer, cause, _)| {
                if killer.is_empty() {
                    tr!("Ти вибув ({})", "You are out ({})", cause.name())
                } else {
                    tr!(
                        "Тебе вибив {killer} — {}",
                        "Knocked out by {killer} — {}",
                        cause.name()
                    )
                }
            });
        Some((s, killer))
    }

    /// Where the battle royale's round summary ends on the screen (None: not shown).
    pub(super) fn br_summary_bottom(&self) -> Option<f32> {
        let (s, killer) = self.br_report()?;
        let again = if self.can_play_again() { 44.0 } else { 0.0 };
        Some(screen_height() * REPORT_TOP + report_height(&s, killer.is_some()) + again)
    }

    /// Out of the battle royale: whom we watch, and how the round went.
    pub(super) fn draw_br_out(&self, ui: &Ui) {
        let (w, h) = (screen_width(), screen_height());
        if self.br_out() {
            let name = self
                .spectate
                .and_then(|t| self.name_of(t))
                .map(|n| n.to_string());
            let line = match name {
                Some(n) => tr!(
                    "Спостерігаєш: {n}  ·  ЛКМ / ПКМ — наступний / попередній  ·  Пробіл — вільна камера",
                    "Watching: {n}  ·  LMB / RMB — next / previous  ·  Space — free camera"
                ),
                None => t(
                    "Вільна камера  ·  Пробіл — дивитися очима гравців",
                    "Free camera  ·  Space — watch through players' eyes",
                )
                .into(),
            };
            soft_rect(0.0, h - 40.0, w, 40.0, Color::new(0.0, 0.0, 0.0, 0.45));
            ui.centered(&line, w / 2.0, h - 14.0, 16, TEXT);
        }
        // the round in numbers (once out, or when it is over)
        let Some((s, killer)) = self.br_report() else {
            return;
        };
        let won = s.place == 1;
        let pw = 700.0f32.min(w - 20.0);
        let (x, y0) = ((w - pw) / 2.0, h * REPORT_TOP);
        let ph = report_height(&s, killer.is_some());
        soft_rect(
            x,
            y0,
            pw,
            ph,
            if won {
                Color::new(0.22, 0.16, 0.02, 0.8)
            } else {
                Color::new(0.0, 0.0, 0.0, 0.6)
            },
        );
        if won {
            round_rect(x, y0, pw, 4.0, 2.0, ACCENT);
        }
        let mut y = y0;
        // who got us, above the rest
        if let Some(k) = &killer {
            ui.centered(k, w / 2.0, y + 26.0, 17, MUTED);
            y += KILLER_H;
        }
        // the place
        if won {
            ui.centered(t("ПЕРЕМОГА!", "WINNER!"), w / 2.0, y + 40.0, 36, ACCENT);
            let of = if s.squad.is_empty() {
                tr!("Останній із {}", "The last of {}", s.of)
            } else {
                tr!(
                    "Ваш загін — останній із {} гравців",
                    "Your squad outlasted {} players",
                    s.of
                )
            };
            ui.centered(&of, w / 2.0, y + 64.0, 16, TEXT);
        } else if s.place == 0 {
            ui.centered(
                t(
                    "Ти вибув — загін ще в грі",
                    "You are out — your squad plays on",
                ),
                w / 2.0,
                y + 40.0,
                24,
                TEXT,
            );
            ui.centered(
                t(
                    "Підсумок оновлюється, поки загін воює",
                    "The report updates while your squad fights",
                ),
                w / 2.0,
                y + 64.0,
                14,
                MUTED,
            );
        } else {
            ui.centered(
                &tr!("#{} із {}", "#{} of {}", s.place, s.of),
                w / 2.0,
                y + 44.0,
                32,
                TEXT,
            );
        }
        y += TITLE_H;
        // our numbers
        let me = &s.me;
        let line = tr!(
            "Вбивства {} · Збиття {} · Допомоги {} · Урон {:.0} · Найдальше {:.0} м",
            "Kills {} · Knocks {} · Assists {} · Damage {:.0} · Longest {:.0} m",
            me.kills,
            me.knocks,
            me.assists,
            me.damage,
            me.longest
        );
        ui.centered(
            &ui.fit(&line, 16, false, pw - 24.0),
            w / 2.0,
            y + 18.0,
            16,
            TEXT,
        );
        let secs = me.survived as u32;
        let line = tr!(
            "Підняв {} (під вогнем {}) · Протримався {}:{:02} · Пішки {} · За кермом {}",
            "Picked up {} ({} under fire) · Survived {}:{:02} · On foot {} · Driving {}",
            me.revives,
            me.revives_under_fire,
            secs / 60,
            secs % 60,
            way(me.walked),
            way(me.driven)
        );
        ui.centered(
            &ui.fit(&line, 15, false, pw - 24.0),
            w / 2.0,
            y + 40.0,
            15,
            MUTED,
        );
        y += STATS_H;
        // the squad, a row each
        if !s.squad.is_empty() {
            let (lx, cols) = (x + 20.0, x + pw - 330.0);
            let heads: [&str; 6] = [
                t("Вб.", "K"),
                t("Зб.", "Kn"),
                t("Доп.", "A"),
                t("Урон", "Dmg"),
                t("Підн.", "Rev"),
                "",
            ];
            ui.text(t("Загін", "Squad"), lx, y + 18.0, 13, MUTED);
            for (i, hd) in heads.iter().enumerate() {
                ui.text(hd, cols + i as f32 * 52.0, y + 18.0, 13, MUTED);
            }
            for (k, m) in s.squad.iter().enumerate() {
                let yy = y + 18.0 + (k + 1) as f32 * ROW_H;
                let name = if m.bot {
                    format!("{} ({})", m.name, t("бот", "bot"))
                } else {
                    m.name.clone()
                };
                let c = if m.alive { TEXT } else { MUTED };
                ui.text(&ui.fit(&name, 15, false, cols - lx - 12.0), lx, yy, 15, c);
                let st = &m.stats;
                let cells = [
                    st.kills.to_string(),
                    st.knocks.to_string(),
                    st.assists.to_string(),
                    format!("{:.0}", st.damage),
                    st.revives.to_string(),
                ];
                for (i, v) in cells.iter().enumerate() {
                    ui.text(v, cols + i as f32 * 52.0, yy, 15, c);
                }
                let (state, sc) = if m.alive {
                    (t("у грі", "in"), GOOD)
                } else {
                    (t("вибув", "out"), MUTED)
                };
                ui.text(state, cols + 5.0 * 52.0, yy, 14, sc);
            }
            y += squad_height(&s);
        }
        // the moments
        if !s.moments.is_empty() {
            ui.text(t("Моменти", "Moments"), x + 20.0, y + 18.0, 13, MUTED);
            for (k, m) in s.moments.iter().take(MOMENTS).enumerate() {
                let yy = y + 18.0 + (k + 1) as f32 * ROW_H;
                let c = if m.mine { ACCENT } else { TEXT };
                let line = format!("{} — {}", m.kind.title(), moment_line(m));
                ui.text(&ui.fit(&line, 15, false, pw - 40.0), x + 20.0, yy, 15, c);
            }
            y += moments_height(&s);
        }
        let total = tr!(
            "Усього на сервері: матчів {} · перемог {} · вбивств {} · найкраще місце #{}",
            "On this server: matches {} · wins {} · kills {} · best place #{}",
            s.matches,
            s.wins,
            s.total_kills,
            s.best.max(1)
        );
        ui.centered(
            &ui.fit(&total, 14, false, pw - 24.0),
            w / 2.0,
            y + 20.0,
            14,
            MUTED,
        );
        y = y0 + ph;
        if self.can_play_again() {
            let again = t(
                "Enter — грати знову (новий матч)  ·  Esc → «У лобі»",
                "Enter — play again (a new match)  ·  Esc → «To the lobby»",
            );
            let aw = ui.width(again, 17, true) + 32.0;
            soft_rect(
                (w - aw) / 2.0,
                y + 8.0,
                aw,
                34.0,
                Color::new(0.1, 0.35, 0.15, 0.75),
            );
            ui.centered(again, w / 2.0, y + 31.0, 17, GOOD);
        }
    }

    /// Battle royale: players left, kills, the zone clock, health and armour.
    pub(super) fn draw_br_panel(&self, ui: &Ui) {
        let Some(br) = &self.br else { return };
        let size = (screen_height() * 0.26).clamp(150.0, 240.0);
        let (x, y) = (16.0, 16.0 + size + 12.0);
        let w = size;
        let panel_h = if self.alive { 112.0 } else { 60.0 };
        soft_rect(
            x - 4.0,
            y - 4.0,
            w + 8.0,
            panel_h,
            Color::new(0.0, 0.0, 0.0, 0.55),
        );
        let kills = self
            .scoreboard
            .iter()
            .find(|r| r.id == self.my_id)
            .map(|r| r.kills)
            .unwrap_or(0);
        let at = tr!("Живих: {}", "Alive: {}", br.alive);
        ui.shadowed(&at, x + 4.0, y + 20.0, 18, TEXT);
        let kt = tr!("Вбивств: {kills}", "Kills: {kills}");
        let kw = ui.width(&kt, 15, true);
        if ui.width(&at, 18, true) + kw + 16.0 < w {
            ui.shadowed(&kt, x + w - kw - 4.0, y + 20.0, 15, ACCENT);
        }
        let secs = br.timer.max(0.0) as u32;
        let clock = format!("{}:{:02}", secs / 60, secs % 60);
        let (zt, zc) = if self.state != MatchState::Playing || br.zone[2] <= 0.0 {
            (String::new(), MUTED)
        } else if br.shrinking {
            (
                tr!("Зона звужується! {clock}", "Zone closing! {clock}"),
                BAD,
            )
        } else if br.next[2] < br.zone[2] - 0.5 {
            (
                tr!("Зона рушить через {clock}", "Zone moves in {clock}"),
                TEXT,
            )
        } else {
            (t("Остання зона", "Final zone").into(), BAD)
        };
        ui.shadowed(&zt, x + 4.0, y + 46.0, 16, zc);
        // health and armour
        if self.alive {
            let bar = |yy: f32, k: f32, c: Color| {
                round_rect(
                    x + 4.0,
                    yy,
                    w - 8.0,
                    10.0,
                    5.0,
                    Color::new(0.0, 0.0, 0.0, 0.5),
                );
                let fill = (w - 8.0) * k.clamp(0.0, 1.0);
                if fill > 1.0 {
                    round_rect(x + 4.0, yy, fill, 10.0, 5.0, c);
                }
            };
            ui.shadowed(t("Здоров'я", "Health"), x + 4.0, y + 66.0, 12, MUTED);
            // (health just lost lingers in white for a moment, then drains away)
            let hp = self.me.hp / MAX_HEALTH;
            let was = self.hud_hp / MAX_HEALTH;
            if was > hp + 0.005 {
                bar(y + 70.0, was, Color::new(1.0, 1.0, 1.0, 0.75));
            }
            let low = hp < 0.3;
            let pulse = 0.75 + 0.25 * ((self.now * 6.0).sin() as f32);
            bar(
                y + 70.0,
                hp,
                if low {
                    Color::new(BAD.r, BAD.g, BAD.b, pulse)
                } else {
                    GOOD
                },
            );
            ui.shadowed(t("Броня", "Armour"), x + 4.0, y + 94.0, 12, MUTED);
            let vest = toon_shared::inventory::armor_durability(br.inv.armor);
            bar(
                y + 96.0,
                if vest > 0.0 {
                    br.inv.armor_hp / vest
                } else {
                    0.0
                },
                Color::new(0.4, 0.6, 1.0, 1.0),
            );
        }
    }

    /// Battle royale prompts: leaving the plane, the parachute, being outside the zone.
    pub(super) fn draw_br_alerts(&self, ui: &Ui) {
        let Some(br) = &self.br else { return };
        let (w, h) = (screen_width(), screen_height());
        if let Some(rz) = br.red.filter(|_| self.alive && !br.in_plane) {
            let me = self.body.pos;
            let inside = vec2(me.x - rz[0], me.z - rz[1]).length() < rz[2];
            let text = match (inside, rz[3] > 0.0) {
                (true, true) => tr!(
                    "ЧЕРВОНА ЗОНА: обстріл через {} с — в укриття!",
                    "RED ZONE: shelling in {} s — take cover!",
                    rz[3].ceil() as i32
                ),
                (true, false) => t("ОБСТРІЛ! Сховайся в будинку", "SHELLING! Get indoors").into(),
                (false, true) => tr!(
                    "Червона зона позначена (обстріл через {} с)",
                    "Red zone marked (shelling in {} s)",
                    rz[3].ceil() as i32
                ),
                (false, false) => t("Червона зона: обстріл", "Red zone: shelling").into(),
            };
            let c = if inside {
                BAD
            } else {
                Color::new(1.0, 0.6, 0.5, 0.9)
            };
            ui.centered(&text, w / 2.0, h * 0.16, if inside { 22 } else { 16 }, c);
        }
        if br.in_plane {
            ui.centered(
                &tr!(
                    "{} — стрибнути з літака",
                    "{} — jump out of the plane",
                    key(Action::Jump)
                ),
                w / 2.0,
                h * 0.8,
                26,
                ACCENT,
            );
            ui.centered(
                &tr!("{} — карта", "{} — map", key(Action::Class)),
                w / 2.0,
                h * 0.8 + 30.0,
                18,
                MUTED,
            );
            let n = br.aboard.max(1);
            ui.centered(
                &tr!("У літаку: {n}", "In the plane: {n}"),
                w / 2.0,
                h * 0.8 - 36.0,
                20,
                TEXT,
            );
            return;
        }
        if !self.alive {
            return;
        }
        if self.body.chute != toon_shared::physics::Chute::None {
            let ground = self
                .world
                .floor_below(self.body.pos, 400.0)
                .into_iter()
                .chain(self.world.ground(self.body.pos.x, self.body.pos.z))
                .fold(f32::MIN, f32::max);
            let alt = (self.body.pos.y - ground).max(0.0);
            let text = if self.body.chute == toon_shared::physics::Chute::FreeFall {
                tr!(
                    "Висота {alt:.0} м — парашут розкриється сам ({} — раніше)",
                    "Altitude {alt:.0} m — the parachute opens by itself ({} — sooner)",
                    key(Action::Jump)
                )
            } else {
                tr!("Висота {alt:.0} м", "Altitude {alt:.0} m")
            };
            ui.centered(&text, w / 2.0, h * 0.8, 20, TEXT);
        }
        let (c, r) = (vec2(br.zone[0], br.zone[1]), br.zone[2]);
        let me = vec2(self.body.pos.x, self.body.pos.z);
        let out = me.distance(c) - r;
        if self.state == MatchState::Playing && r > 0.0 && out > 0.0 {
            let pulse = 0.6 + 0.4 * ((self.now * 6.0).sin() as f32).abs();
            ui.centered(
                &tr!(
                    "ТИ ПОЗА ЗОНОЮ! −{:.0} HP/с · до зони {:.0} м",
                    "OUTSIDE THE ZONE! −{:.0} HP/s · {:.0} m to safety",
                    br.dps,
                    out
                ),
                w / 2.0,
                110.0,
                24,
                Color::new(1.0, 0.35, 0.3, pulse),
            );
            // an arrow towards the zone
            let to = c - me;
            let rel = wrap_angle(yaw_of(vec3(to.x, 0.0, to.y)) - self.yaw);
            let d = vec2(-rel.sin(), -rel.cos());
            let p = vec2(w / 2.0, 150.0) + d * 22.0;
            let perp = vec2(-d.y, d.x);
            draw_triangle(p + d * 16.0, p + perp * 12.0, p - perp * 12.0, BAD);
        }
    }
}
