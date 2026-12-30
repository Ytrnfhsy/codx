//! The main lobby: where the game starts. Our character (and our squad's) on podiums, the
//! mode to play, the squad from the public list's lobby, and «Play»: the game finds the
//! nearest server with that mode and room for the squad, and the squad follows the leader.

use crate::menu::{MenuAction, MenuState, Page};
use crate::netclient::ServerInfo;
use crate::party::{Doing, PartyClient, PartyView, Where};
use crate::settings::Settings;
use crate::ui::*;
use macroquad::prelude::*;
use serde_json::json;
use std::time::{Duration, Instant};
use toon_shared::lang::t;
use toon_shared::tr;

/// The modes, as the public list and the servers name them.
pub const MODES: [&str; 6] = ["br", "siege", "gun", "dom", "tdm", "sab"];

pub fn mode_name(m: &str) -> &'static str {
    toon_shared::Mode::parse(m)
        .unwrap_or(toon_shared::Mode::Br)
        .name()
}

/// What a mode is about, in a line.
fn mode_about(m: &str) -> &'static str {
    match m {
        "siege" => t(
            "Загін проти хвиль ботів: картки, боси, рекорд",
            "The squad against waves of bots: cards, bosses, a record",
        ),
        "gun" => t(
            "Кожне вбивство — нова зброя, останнє — ножем",
            "A new gun for every kill, the last one with the knife",
        ),
        "dom" => t(
            "Три точки: тримай їх, щоб набирати очки",
            "Three points: hold them to score",
        ),
        "tdm" => t("Команда на команду", "Side against side"),
        "sab" => t(
            "Донеси бомбу до бази ворога",
            "Carry the bomb to the enemy's base",
        ),
        _ => t("Останній загін на острові", "The last squad on the island"),
    }
}

/// A player's tag: the start of the id the public list knows them by (the same for an
/// installation of the game), so two of the same name can be told apart.
pub fn short(pid: &str) -> &str {
    &pid[..pid.len().min(4)]
}

/// The tag as it follows a name («#a3f9»).
pub fn tag_of(pid: &str) -> String {
    format!(" #{}", short(pid))
}

/// The colour tags are drawn in: quiet, so they do not catch the eye.
const TAG: Color = Color::new(0.6, 0.63, 0.7, 0.55);

/// A line of text and, when `show`, the player's tag after it, smaller and quieter.
#[allow(clippy::too_many_arguments)]
fn text_tagged(ui: &Ui, text: &str, pid: &str, show: bool, x: f32, y: f32, size: u16, c: Color) {
    ui.text(text, x, y, size, c);
    if show {
        let w = ui.width(text, size, false);
        ui.text(&tag_of(pid), x + w, y, size.saturating_sub(3), TAG);
    }
}

/// The names (in lower case) more than one player in the lobby has: their tags show
/// without pointing at them.
fn clashing(v: &PartyView) -> Vec<String> {
    let all: Vec<String> = v
        .members
        .iter()
        .map(|m| m.name.to_lowercase())
        .chain(v.invites.iter().map(|i| i.name.to_lowercase()))
        .chain(v.online.iter().map(|o| o.name.to_lowercase()))
        .collect();
    let mut out: Vec<String> = all
        .iter()
        .filter(|n| all.iter().filter(|m| m == n).count() > 1)
        .cloned()
        .collect();
    out.dedup();
    out
}

/// The mouse over this rectangle.
fn hovered(ui: &Ui, x: f32, y: f32, w: f32, h: f32) -> bool {
    let m = ui.mouse;
    m.x >= x && m.x <= x + w && m.y >= y && m.y <= y + h
}

/// How long to wait for the servers' answers before picking.
const SEARCH_MIN: f32 = 1.5;
const SEARCH_MAX: f32 = 3.5;

/// Who stands on the podiums: we in the middle (look id, character), then the squad.
pub fn cast(st: &MenuState, s: &Settings) -> Vec<(u8, u8)> {
    let mut c = vec![(250u8, s.skin)];
    if let Some(p) = &st.party {
        let v = p.view();
        for (k, m) in v.members.iter().filter(|m| m.pid != v.me).enumerate() {
            c.push((251 + k as u8, m.skin));
        }
    }
    c
}

/// The mode chosen to play: in a squad, the leader's.
pub fn mode(st: &MenuState, s: &Settings) -> String {
    match st.party.as_ref().map(|p| p.view()) {
        Some(v) if v.ok && v.members.len() > 1 && !v.mode.is_empty() => v.mode,
        _ => s.play_mode.clone(),
    }
}

/// The best server for the mode: same version, no password, room for the squad; the
/// closest first, those with people on them before empty ones, and (battle royale) those
/// still in the lobby before ones with a match on.
pub fn pick_server(list: &[ServerInfo], mode: &str, squad: u64) -> Option<String> {
    list.iter()
        .filter(|s| s.mode_id == mode)
        .filter(|s| s.version == toon_shared::consts::PROTOCOL_VERSION as u64)
        .filter(|s| !s.password)
        .filter(|s| s.max == 0 || s.players + squad <= s.max)
        .map(|s| {
            let mut score = s.ping_ms as i64 - (s.players.min(12) as i64) * 15;
            if s.players == 0 {
                score += 150;
            }
            if mode == "br" && s.state != "Warmup" && s.state != "PreRound" {
                score += 400;
            }
            (score, s)
        })
        .min_by_key(|(score, _)| *score)
        .map(|(_, s)| s.addr.clone())
}

pub fn main_lobby(ui: &mut Ui, st: &mut MenuState, s: &mut Settings) -> Option<MenuAction> {
    let (w, h) = (screen_width(), screen_height());
    if st.party.is_none() && !s.master.trim().is_empty() {
        st.party = PartyClient::start(&s.master, &s.party_token);
    }
    let view = st.party.as_ref().map(|p| p.view()).unwrap_or_default();
    let online = view.ok;
    let squad: Vec<crate::party::Member> = view.members.clone();
    let leading = !online || view.leading();
    let in_squad = online && squad.len() > 1;
    let mode = mode(st, s);
    let mut action = None;

    // the title
    ui.centered("TOON WARFARE", w / 2.0, 52.0, 40, ACCENT);
    // the modes
    let (tw, th) = (230.0, 34.0);
    let x0 = w / 2.0 - tw * 1.5 - 8.0;
    for (k, m) in MODES.iter().enumerate() {
        let x = x0 + (k % 3) as f32 * (tw + 8.0);
        let y = 66.0 + (k / 3) as f32 * (th + 6.0);
        let hit = if *m == mode {
            ui.button(mode_name(m), x, y, tw, th)
        } else {
            ui.button2(mode_name(m), x, y, tw, th)
        };
        if hit && leading && st.searching.is_none() && view.doing == Doing::Idle {
            s.play_mode = m.to_string();
            s.save();
            st.nothing_found = None;
            if let Some(p) = &st.party {
                p.send(json!({"op": "mode", "mode": m}));
            }
        }
    }
    // (an invitation shows there instead)
    if view.invites.is_empty() {
        let line = if in_squad && !leading {
            t(
                "Режим обирає лідер загону",
                "The squad's leader picks the mode",
            )
        } else {
            mode_about(&mode)
        };
        ui.centered(line, w / 2.0, 160.0, 14, MUTED);
    }

    // our character: drag it round, the wheel brings it closer
    let side = (w * 0.27).clamp(260.0, 360.0);
    let m = ui.mouse;
    let over = m.x > side + 30.0 && m.x < w - side - 30.0 && m.y > 166.0 && m.y < h - 150.0;
    if is_mouse_button_down(MouseButton::Left) {
        if let Some(last) = st.drag {
            st.turn += (m.x - last.x) * 0.012;
        }
        if st.drag.is_some() || over && is_mouse_button_pressed(MouseButton::Left) {
            st.drag = Some(m);
        }
    } else {
        st.drag = None;
    }
    let wheel = mouse_wheel().1;
    if over && wheel.abs() > 0.01 {
        st.zoom = (st.zoom + wheel.signum() * 0.12).clamp(0.0, 1.0);
    }
    // names over the podiums
    // (a tag shows pointing at the name, or when somebody else has the same name)
    let clash = clashing(&view);
    let mut names: Vec<(String, bool, bool, String)> =
        vec![(s.name.clone(), true, false, String::new())];
    for m in squad.iter().filter(|m| m.pid != view.me) {
        names.push((m.name.clone(), m.ready, m.pid == view.leader, m.pid.clone()));
    }
    if in_squad && view.leader == view.me {
        names[0].2 = true;
    }
    for (k, (name, ready, lead, pid)) in names.iter().enumerate().take(4) {
        let (x, z) = crate::render::LOBBY_SPOTS[k];
        let p = crate::render::lobby_screen_pos(vec3(x, 2.25, z), st.zoom) - vec2(0.0, 46.0);
        let p = vec2(p.x, p.y.max(172.0));
        let show = !pid.is_empty()
            && (hovered(ui, p.x - 90.0, p.y, 180.0, 46.0) || clash.contains(&name.to_lowercase()));
        let tag = if show { tag_of(pid) } else { String::new() };
        let label = if *lead {
            format!("★ {name}")
        } else {
            name.clone()
        };
        let sz = if k == 0 { 20 } else { 16 };
        let nw = ui.width(&label, sz, true);
        let gw = if tag.is_empty() {
            0.0
        } else {
            ui.width(&tag, sz - 4, false)
        };
        let tw = nw + gw;
        soft_rect(
            p.x - tw / 2.0 - 10.0,
            p.y,
            tw + 20.0,
            46.0,
            Color::new(0.0, 0.0, 0.0, 0.55),
        );
        ui.bold(
            &label,
            p.x - tw / 2.0,
            p.y + 22.0,
            sz,
            if k == 0 { ACCENT } else { TEXT },
        );
        if !tag.is_empty() {
            ui.text(&tag, p.x - tw / 2.0 + nw, p.y + 22.0, sz - 4, TAG);
        }
        if k > 0 {
            let (rt, rc) = if *ready {
                (t("ГОТОВИЙ", "READY"), GOOD)
            } else {
                (t("не готовий", "not ready"), MUTED)
            };
            let rw = ui.width(rt, 13, true);
            ui.bold(rt, p.x - rw / 2.0, p.y + 40.0, 13, rc);
        }
    }

    // the squad, on the left
    let (px, py) = (16.0, 150.0);
    let ph = (h - py - 46.0).max(240.0);
    ui.panel(px, py, side, ph);
    ui.bold(t("Загін", "Squad"), px + 18.0, py + 32.0, 22, ACCENT);
    if let Some(p) = st.party.clone() {
        squad_panel(ui, st, s, &p, &view, px, py + 50.0, side, py + ph - 10.0);
    } else {
        ui.text(
            t(
                "Каталог не задано в налаштуваннях",
                "No public list in the settings",
            ),
            px + 18.0,
            py + 66.0,
            13,
            MUTED,
        );
    }

    // the rest, on the right
    let rx = w - side - 16.0;
    ui.panel(rx, py, side, 380.0);
    let bw = side - 36.0;
    ui.field(
        41,
        t("Твоє ім'я", "Your name"),
        &mut s.name,
        rx + 18.0,
        py + 42.0,
        bw,
        false,
        20,
    );
    let n_sk = toon_shared::skins::count();
    let d = ui.stepper(
        t("Персонаж", "Character"),
        toon_shared::skins::name(s.skin),
        rx + 18.0,
        py + 112.0,
        bw,
    );
    if d != 0 {
        s.skin = ((s.skin as i32 + d).rem_euclid(n_sk as i32)) as u8;
        s.save();
    }
    let mut y = py + 164.0;
    if ui.button2(
        t("Сервери вручну", "Servers by hand"),
        rx + 18.0,
        y,
        bw,
        42.0,
    ) {
        st.page = Page::Main;
    }
    y += 52.0;
    if ui.button2(
        t("Створити сервер", "Host a server"),
        rx + 18.0,
        y,
        bw,
        42.0,
    ) {
        st.page = Page::Host;
        st.back = Page::Lobby;
    }
    y += 52.0;
    let half = (bw - 10.0) / 2.0;
    if ui.button2(t("Налаштування", "Settings"), rx + 18.0, y, half, 42.0) {
        st.page = Page::Settings;
        st.back = Page::Lobby;
    }
    if ui.button_colored(t("Вихід", "Quit"), rx + 28.0 + half, y, half, 42.0, BAD) {
        action = Some(MenuAction::Quit);
    }
    if online {
        // our tag: the same for this installation, to tell friends so they find us
        ui.text(
            &tr!(
                "Твій тег: #{} — скажи його друзям",
                "Your tag: #{} — tell it to your friends",
                short(&view.me)
            ),
            rx + 18.0,
            py + 346.0,
            13,
            ACCENT,
        );
        ui.text(
            &tr!("У лоббі зараз: {}", "In the lobby now: {}", view.in_lobby),
            rx + 18.0,
            py + 366.0,
            13,
            MUTED,
        );
    }

    profile_panel(ui, rx, py + 390.0, side, h - 46.0);

    // what came of what we did
    if let Some(p) = &st.party {
        if let Some(n) = p.take_notice() {
            st.notice = Some((notice_text(&n), Instant::now()));
        }
        if let Some(n) = view.note.as_deref() {
            if st.noted.as_deref() != Some(n) {
                st.notice = Some((notice_text(n), Instant::now()));
            }
        }
        st.noted = view.note.clone();
        p.set_friends(&s.friends.iter().map(|f| f.pid.clone()).collect::<Vec<_>>());
    }
    keep_pings(st, s, online);
    remember_friend_names(s, &view);

    // following the squad to the server the public list found (or the leader picked)
    if let (Some((addr, seq)), true) = (&view.go, online) {
        match st.followed {
            None => st.followed = Some(*seq),
            Some(f) if f != *seq => {
                st.followed = Some(*seq);
                st.search_wanted = None;
                join_as_squad(&view);
                return Some(MenuAction::Matched {
                    address: addr.clone(),
                });
            }
            _ => {}
        }
    } else if online && st.followed.is_none() {
        st.followed = Some(0);
    }
    if view.doing != Doing::Idle {
        st.search_wanted = None;
    }

    // «Play again» from a battle royale round: the search starts by itself (the leader's;
    // the others say they are ready)
    if std::mem::take(&mut st.play_again) {
        if !online {
            s.play_mode = "br".into();
            s.save();
            start_local_search(st, s, "br");
        } else if let Some(p) = st.party.clone() {
            if leading {
                s.play_mode = "br".into();
                s.save();
                p.send(json!({"op": "mode", "mode": "br"}));
                play(&p, st, s, &view, "br");
            } else {
                p.send(json!({"op": "ready", "ready": true}));
            }
        }
    }
    // the leader's search waits for the others to be ready (back from a match, say)
    if let (Some(since), Some(p), true) = (st.search_wanted, st.party.clone(), leading) {
        if since.elapsed() > SEARCH_WAIT {
            // not left hanging: who it waited for, or (nobody to wait for, and the list
            // did not start) the game looks itself
            st.search_wanted = None;
            let names = view.not_ready();
            if names.is_empty() {
                start_local_search(st, s, &mode);
                st.go_squad = in_squad;
            } else {
                let text = tr!(
                    "Не дочекалися: {} не готові",
                    "Gave up waiting: {} not ready",
                    names.join(", ")
                );
                st.notice = Some((text, Instant::now()));
            }
        } else if st.search_tried.elapsed() > Duration::from_secs(2) {
            st.search_tried = Instant::now();
            p.send(json!({"op": "search"}));
        }
    }

    let (bw, bh) = (340.0, 62.0);
    let (bx, by) = ((w - bw) / 2.0, h - 132.0);
    // the game closed in a match whose server still keeps our place: back into it
    let idle = st.searching.is_none() && view.doing == Doing::Idle && st.search_wanted.is_none();
    let back = s
        .last_match
        .as_ref()
        .and_then(|m| Some((m.addr.clone(), m.left(crate::settings::unix_now())?)));
    let returning = back.is_some();
    if let (Some((addr, left)), true) = (back, idle) {
        let label = tr!(
            "Повернутися в матч (ще {left} с)",
            "Back to the match ({left} s left)"
        );
        if ui.button_colored(&label, bx, by - 58.0, bw, 46.0, ACCENT) {
            return Some(MenuAction::Connect { address: addr });
        }
    }
    // what came of the last thing we did, a few seconds
    if let Some((text, at)) = &st.notice {
        if at.elapsed().as_secs_f32() < 5.0 {
            let text = ui.fit(text, 16, false, w - 2.0 * side - 60.0);
            ui.centered(&text, w / 2.0, by - 74.0, 16, ACCENT);
        } else {
            st.notice = None;
        }
    }
    // (the game's own search: without the public list, or for an older one)
    if online && st.searching.is_none() {
        if let Some(a) = squad_search(ui, st, s, &view, &mode, leading, (bx, by, bw, bh)) {
            action = Some(a);
        }
    } else if let Some(a) = local_search(ui, st, s, &mode, (bx, by, bw, bh)) {
        action = Some(a);
    }
    // nothing for that mode: a game of our own, with bots
    let nothing = if online && matches!(view.doing, Doing::NothingFound(_)) {
        Some(mode.clone())
    } else {
        st.nothing_found.clone()
    };
    // a game with bots at once, whatever the servers have
    if nothing.is_none() && idle && !in_squad && !returning {
        let label = t("Грати з ботами зараз", "Play with bots now");
        if ui.button2(label, bx, by - 48.0, bw, 38.0) {
            s.save();
            action = Some(MenuAction::Quick(mode.clone()));
        }
    }
    if let (Some(m), true) = (nothing, leading) {
        let text = tr!(
            "Немає вільного сервера з режимом «{}»",
            "No server with room for «{}»",
            mode_name(&m)
        );
        ui.centered(&text, w / 2.0, by - 46.0, 16, BAD);
        // and why: the public list's word on its servers, or why it has none to give
        let why = match &view.doing {
            Doing::NothingFound(why) if online => nothing_why(why, &mode),
            _ => None,
        };
        if let Some(line) = why {
            let line = ui.fit(&line, 14, false, w - 40.0);
            ui.centered(&line, w / 2.0, by - 68.0, 14, BAD);
        } else if let Some((line, true)) = st.browser.catalog_line() {
            let line = ui.fit(&line, 14, false, w - 40.0);
            ui.centered(&line, w / 2.0, by - 68.0, 14, BAD);
        }
        if ui.button2(
            t(
                "Грати з ботами на своєму сервері",
                "Play with bots on a server of your own",
            ),
            (w - 380.0) / 2.0,
            by - 38.0,
            380.0,
            32.0,
        ) {
            st.nothing_found = None;
            action = Some(MenuAction::Quick(m));
        }
    }
    action
}

/// Our rank, the day's challenges and, where there is room, records and medals.
fn profile_panel(ui: &Ui, x: f32, y: f32, w: f32, bottom: f32) {
    use crate::progress::{self, Medal};
    let room = bottom - y;
    if room < 122.0 {
        return;
    }
    let p = progress::with(|p| p.clone());
    let tall = room >= 262.0;
    ui.panel(x, y, w, if tall { 256.0 } else { 122.0 });
    let (rank, have, need) = progress::rank(p.xp);
    let (lx, inner) = (x + 18.0, w - 36.0);
    ui.bold(
        &tr!(
            "Ранг {rank} · {}",
            "Rank {rank} · {}",
            progress::rank_name(rank)
        ),
        lx,
        y + 24.0,
        17,
        ACCENT,
    );
    let xp = format!("{have} / {need}");
    let xw = ui.width(&xp, 12, false);
    ui.text(&xp, lx + inner - xw, y + 24.0, 12, MUTED);
    let bar = |yy: f32, h: f32, k: f32, c: Color| {
        draw_rectangle(lx, yy, inner, h, Color::new(1.0, 1.0, 1.0, 0.12));
        draw_rectangle(lx, yy, inner * k.clamp(0.0, 1.0), h, c);
    };
    bar(y + 31.0, 6.0, have as f32 / need.max(1) as f32, ACCENT);
    let row = if p.days_row > 1 {
        tr!(
            "Завдання дня · {} дн. поспіль",
            "Today · {} days in a row",
            p.days_row
        )
    } else {
        t("Завдання дня", "Today's challenges").to_string()
    };
    ui.text(&row, lx, y + 54.0, 13, MUTED);
    for (k, c) in p.today.iter().enumerate() {
        let yy = y + 72.0 + k as f32 * 19.0;
        let col = if c.done() { GOOD } else { TEXT };
        let count = format!("{}/{}", c.have, c.need);
        let cw = ui.width(&count, 13, true);
        ui.text(
            &ui.fit(&c.goal.text(c.need), 13, false, inner - cw - 10.0),
            lx,
            yy,
            13,
            col,
        );
        ui.bold(&count, lx + inner - cw, yy, 13, col);
        bar(yy + 4.0, 2.0, c.have as f32 / c.need.max(1) as f32, col);
    }
    if !tall {
        return;
    }
    let lines = [
        tr!(
            "Знищено: {} · у голову: {} · перемог: {}",
            "Kills: {} · headshots: {} · wins: {}",
            p.kills,
            p.headshots,
            p.wins
        ),
        tr!(
            "Рекорди: серія {} · постріл {:.0} м",
            "Records: streak {} · shot {:.0} m",
            p.streak,
            p.longest
        ),
        tr!(
            "Облога: хвиля {} · очки {}",
            "Siege: wave {} · score {}",
            p.wave,
            p.siege_score
        ),
    ];
    for (k, l) in lines.iter().enumerate() {
        let l = ui.fit(l, 13, false, inner);
        ui.text(&l, lx, y + 144.0 + k as f32 * 18.0, 13, MUTED);
    }
    // the medals, those not won yet dim; the one pointed at says its name
    let step = inner / Medal::ALL.len() as f32;
    for (k, m) in Medal::ALL.iter().enumerate() {
        let n = p.medals.get(m).copied().unwrap_or(0);
        let (cx, cy) = (lx + (k as f32 + 0.5) * step, y + 210.0);
        let [r, g, b] = m.rgb();
        let c = if n > 0 {
            Color::from_rgba(r, g, b, 255)
        } else {
            Color::new(0.35, 0.37, 0.42, 1.0)
        };
        crate::hud::modes_hud::draw_medal(cx, cy, 9.0, c, 1.0);
        if hovered(ui, cx - step / 2.0, cy - 14.0, step, 28.0) {
            ui.text(&format!("{} ×{n}", m.name()), lx, y + 244.0, 13, c);
        }
    }
}

/// How long the leader's search waits for the others to be ready.
const SEARCH_WAIT: Duration = Duration::from_secs(30);
/// How often the servers' pings are measured again (and told to the public list).
const PINGS_EVERY: Duration = Duration::from_secs(45);

/// The squad's number and size, for the server it goes to.
fn join_as_squad(v: &PartyView) {
    use std::sync::atomic::Ordering::Relaxed;
    crate::netclient::PARTY_TAG.store(v.tag, Relaxed);
    crate::netclient::PARTY_SIZE.store(v.members.len().clamp(1, 4) as u8, Relaxed);
}

/// What we measured to the servers: {addr: ms}, those of our game only.
fn pings_of(b: &crate::netclient::Browser) -> serde_json::Map<String, serde_json::Value> {
    b.results
        .iter()
        .filter(|s| s.version == toon_shared::consts::PROTOCOL_VERSION as u64)
        .map(|s| (s.addr.clone(), json!(s.ping_ms)))
        .collect()
}

/// The servers' pings, measured now and then while in the lobby and told to the public
/// list: it picks the server that suits the whole squad.
fn keep_pings(st: &mut MenuState, s: &Settings, online: bool) {
    if !online || st.searching.is_some() {
        return;
    }
    let Some(p) = st.party.clone() else { return };
    match st.pings_at {
        Some(at) if at.elapsed() < PINGS_EVERY => {
            if !st.pings_told && at.elapsed().as_secs_f32() > SEARCH_MAX {
                st.browser.poll();
                st.pings_told = true;
                let pings = pings_of(&st.browser);
                if !pings.is_empty() {
                    p.send(json!({"op": "pings", "pings": pings}));
                }
            }
        }
        _ => {
            st.browser.refresh(&s.servers_to_ask(), &s.master);
            st.pings_at = Some(Instant::now());
            st.pings_told = false;
        }
    }
}

/// The leader's «Play» with the public list: the list finds a server for the squad; an
/// older list that cannot (it does not tell the squad's state) leaves it to the game,
/// which sends the squad where it found room.
fn play(p: &PartyClient, st: &mut MenuState, s: &Settings, v: &PartyView, mode: &str) {
    if v.searches {
        start_search(p, st);
    } else {
        start_local_search(st, s, mode);
        st.go_squad = v.members.len() > 1;
    }
}

/// What the leader sees while the list has not started the search: whom it waits for
/// (ready, and in the lobby), or nobody — the search is on its way.
fn waiting_line(not_ready: &[String], secs: u64) -> String {
    if not_ready.is_empty() {
        tr!("Пошук… 0:{secs:02}", "Searching… 0:{secs:02}")
    } else {
        tr!(
            "Чекаємо готовності: {} · {secs} с",
            "Waiting for {} to be ready · {secs} s",
            not_ready.join(", ")
        )
    }
}

/// Why the public list found no server for the squad, in words (none for an older list
/// that does not say).
fn nothing_why(why: &str, mode: &str) -> Option<String> {
    Some(match why {
        "no_servers" => t(
            "У загальному каталозі зараз немає жодного сервера",
            "The public list has no servers just now",
        )
        .to_string(),
        "version" => t(
            "Сервери є, але з іншою версією гри (оновіть гру або дочекайтеся їхнього оновлення)",
            "There are servers, but of another version of the game (update, or wait for them)",
        )
        .to_string(),
        "mode" => tr!(
            "Жоден сервер не грає «{}»",
            "No server plays «{}»",
            mode_name(mode)
        ),
        "password" => t(
            "Вільні сервери лише з паролем",
            "The free servers all need a password",
        )
        .to_string(),
        "full" => t(
            "Для всього загону ніде немає місця",
            "Nowhere has room for the whole squad",
        )
        .to_string(),
        "started" => t(
            "Усі королівські битви вже йдуть: нова почнеться за хвилину-дві",
            "Every battle royale is under way: a new one starts in a minute or two",
        )
        .to_string(),
        _ => return None,
    })
}

/// The leader asks the public list to find a server (once the others are ready).
fn start_search(p: &PartyClient, st: &mut MenuState) {
    st.nothing_found = None;
    st.error = None;
    let pings = pings_of(&st.browser);
    if !pings.is_empty() {
        p.send(json!({"op": "pings", "pings": pings}));
    }
    p.send(json!({"op": "search"}));
    st.search_wanted = Some(Instant::now());
    st.search_tried = Instant::now();
}

/// No public list: the game asks the servers itself and picks one.
fn start_local_search(st: &mut MenuState, s: &Settings, mode: &str) {
    st.nothing_found = None;
    st.error = None;
    st.browser.refresh(&s.servers_to_ask(), &s.master);
    st.searching = Some((Instant::now(), mode.to_string()));
}

/// The bottom of the lobby with the public list: «Play» or «Ready», and the squad's
/// search as everybody in it sees it (the time it takes, and how to stop it).
fn squad_search(
    ui: &mut Ui,
    st: &mut MenuState,
    s: &mut Settings,
    v: &PartyView,
    mode: &str,
    leading: bool,
    (bx, by, bw, bh): (f32, f32, f32, f32),
) -> Option<MenuAction> {
    let w = screen_width();
    let p = st.party.clone()?;
    let in_squad = v.members.len() > 1;
    if let Doing::Searching(secs) = v.doing {
        let secs = secs as u32;
        ui.centered(
            &tr!(
                "Пошук… {}:{:02}",
                "Searching… {}:{:02}",
                secs / 60,
                secs % 60
            ),
            w / 2.0,
            by + 22.0,
            26,
            ACCENT,
        );
        ui.centered(mode_name(mode), w / 2.0, by + 96.0, 15, TEXT);
        let (label, c) = if leading {
            (t("Скасувати", "Cancel"), MUTED)
        } else {
            (t("Вийти із загону", "Leave the squad"), BAD)
        };
        if ui.button_colored(label, (w - 220.0) / 2.0, by + 34.0, 220.0, 34.0, c) {
            if leading {
                p.send(json!({"op": "cancel"}));
            } else {
                p.send(json!({"op": "leave"}));
            }
        }
        return None;
    }
    if let (Some(since), true) = (st.search_wanted, leading) {
        let secs = since.elapsed().as_secs();
        ui.centered(
            &waiting_line(&v.not_ready(), secs),
            w / 2.0,
            by + 26.0,
            22,
            ACCENT,
        );
        if ui.button_colored(
            t("Скасувати", "Cancel"),
            (w - 220.0) / 2.0,
            by + 36.0,
            220.0,
            36.0,
            MUTED,
        ) {
            st.search_wanted = None;
        }
        return None;
    }
    if leading {
        let others_ready = v.members.iter().filter(|m| m.pid != v.me).all(|m| m.ready);
        let label = if others_ready {
            t("ГРАТИ", "PLAY").to_string()
        } else {
            let r = v
                .members
                .iter()
                .filter(|m| m.pid != v.me && m.ready)
                .count();
            tr!(
                "ГРАТИ (готові {r}/{})",
                "PLAY ({r}/{} ready)",
                v.members.len().saturating_sub(1)
            )
        };
        if ui.button_colored(
            &label,
            bx,
            by,
            bw,
            bh,
            if others_ready { GOOD } else { ACCENT },
        ) {
            s.save();
            play(&p, st, s, v, mode);
        }
        ui.centered(mode_name(mode), w / 2.0, by + bh + 22.0, 15, TEXT);
    } else if in_squad {
        let me_ready = v.members.iter().any(|m| m.pid == v.me && m.ready);
        let (label, c) = if me_ready {
            (t("НЕ ГОТОВИЙ", "NOT READY"), MUTED)
        } else {
            (t("ГОТОВИЙ", "READY"), GOOD)
        };
        if ui.button_colored(label, bx, by, bw, bh, c) {
            p.send(json!({"op": "ready", "ready": !me_ready}));
        }
        let text = if matches!(v.doing, Doing::NothingFound(_)) {
            tr!(
                "{} · нічого не знайшлося, лідер вирішує, що далі",
                "{} · nothing found, the leader decides what next",
                mode_name(mode)
            )
        } else {
            tr!(
                "{} · гру почне лідер загону",
                "{} · the squad's leader starts the game",
                mode_name(mode)
            )
        };
        ui.centered(&text, w / 2.0, by + bh + 22.0, 15, TEXT);
    }
    None
}

/// The bottom of the lobby without the public list: the game asks the servers it knows
/// and picks one itself.
fn local_search(
    ui: &mut Ui,
    st: &mut MenuState,
    s: &mut Settings,
    mode: &str,
    (bx, by, bw, bh): (f32, f32, f32, f32),
) -> Option<MenuAction> {
    let w = screen_width();
    if let Some((since, m)) = st.searching.clone() {
        st.browser.poll();
        let age = since.elapsed().as_secs_f32();
        let dots = ".".repeat(1 + (age * 3.0) as usize % 3);
        ui.centered(
            &tr!("Шукаємо сервер{dots}", "Looking for a server{dots}"),
            w / 2.0,
            by + 38.0,
            26,
            ACCENT,
        );
        let enough = age > SEARCH_MIN && !st.browser.results.is_empty() || age > SEARCH_MAX;
        if enough {
            st.searching = None;
            let squad = std::mem::take(&mut st.go_squad);
            let size = st
                .party
                .as_ref()
                .map_or(1, |p| p.view().members.len().max(1)) as u64;
            match pick_server(&st.browser.results, &m, if squad { size } else { 1 }) {
                // (a squad: everybody, the leader too, follows the order the list passes on)
                Some(addr) if squad => {
                    if let Some(p) = &st.party {
                        p.send(json!({"op": "go", "addr": addr}));
                    }
                }
                Some(addr) => {
                    use std::sync::atomic::Ordering::Relaxed;
                    crate::netclient::PARTY_TAG.store(0, Relaxed);
                    crate::netclient::PARTY_SIZE.store(1, Relaxed);
                    return Some(MenuAction::Matched { address: addr });
                }
                None => st.nothing_found = Some(m),
            }
        }
        return None;
    }
    if ui.button_colored(t("ГРАТИ", "PLAY"), bx, by, bw, bh, GOOD) {
        s.save();
        start_local_search(st, s, mode);
    }
    ui.centered(mode_name(mode), w / 2.0, by + bh + 22.0, 15, TEXT);
    None
}

/// A squad's code as people read it out: «ABC-123».
fn shown_code(code: &str) -> String {
    if code.len() == 6 && code.is_ascii() {
        format!("{}-{}", &code[..3], &code[3..])
    } else {
        code.to_string()
    }
}

/// What a notice from the public list means.
fn notice_text(n: &str) -> String {
    match n {
        "full" => t("У тому загоні вже немає місця", "That squad is full"),
        "slow" => t(
            "Забагато спроб — зачекай трохи",
            "Too many tries — wait a little",
        ),
        "no such code" => t("Немає загону з таким кодом", "No squad has that code"),
        "busy" => t(
            "Гравець зараз у матчі — запроси, коли повернеться в лобі",
            "They are in a match — ask them when they are back in the lobby",
        ),
        "not ready" => t(
            "Не всі в загоні готові",
            "Not everybody in the squad is ready",
        ),
        "kicked" => t(
            "Лідер вивів тебе із загону",
            "The leader put you out of the squad",
        ),
        _ => return n.to_string(),
    }
    .to_string()
}

pub fn is_friend(s: &Settings, pid: &str) -> bool {
    s.friends.iter().any(|f| f.pid == pid)
}

pub fn add_friend(s: &mut Settings, pid: &str, name: &str) {
    if pid.is_empty() || is_friend(s, pid) || s.friends.len() >= crate::settings::FRIENDS_MAX {
        return;
    }
    s.friends.push(crate::settings::Friend {
        pid: pid.to_string(),
        name: name.to_string(),
    });
    s.save();
}

/// Friends' names as the public list has them now (they may have changed it).
fn remember_friend_names(s: &mut Settings, v: &PartyView) {
    let mut changed = false;
    for (pid, name, _) in &v.friends {
        let Some(name) = name.as_deref().filter(|n| !n.is_empty()) else {
            continue;
        };
        if let Some(f) = s
            .friends
            .iter_mut()
            .find(|f| f.pid == *pid && f.name != name)
        {
            f.name = name.to_string();
            changed = true;
        }
    }
    if changed {
        s.save();
    }
}

/// Invitations into a squad, over any page of the menu: who asks, their squad, and
/// «Accept» / «No». (In a match nobody is asked: they wait for the lobby.)
pub fn invites_bar(ui: &mut Ui, st: &mut MenuState, y: f32) {
    let Some(p) = st.party.clone() else { return };
    let v = p.view();
    if !v.ok || v.invites.is_empty() {
        return;
    }
    let w = screen_width();
    let bw = (w - 32.0).min(680.0);
    let x = (w - bw) / 2.0;
    let mut y = y;
    for i in v.invites.iter().take(2) {
        soft_rect(x, y, bw, 36.0, Color::new(0.08, 0.3, 0.12, 0.92));
        let text = tr!(
            "{} кличе в загін ({}/4, {}) · {} с",
            "{} asks you into their squad ({}/4, {}) · {} s",
            i.name,
            i.squad,
            mode_name(&i.mode),
            i.left
        );
        let text = ui.fit(&text, 14, false, bw - 230.0);
        ui.text(&text, x + 12.0, y + 23.0, 14, TEXT);
        if ui.button_colored(
            t("Прийняти", "Accept"),
            x + bw - 210.0,
            y + 4.0,
            116.0,
            28.0,
            GOOD,
        ) {
            p.send(json!({"op": "accept", "from": i.pid}));
        }
        if ui.button_colored(t("Ні", "No"), x + bw - 88.0, y + 4.0, 80.0, 28.0, MUTED) {
            p.send(json!({"op": "decline", "from": i.pid}));
        }
        y += 40.0;
    }
}

/// A small button with a word on it, right-aligned at `right`; its left edge comes back.
fn small_button(ui: &mut Ui, label: &str, right: f32, y: f32, c: Color, hit: &mut bool) -> f32 {
    let bw = ui.width(label, 14, false) + 18.0;
    if ui.button_colored(label, right - bw, y, bw, 28.0, c) {
        *hit = true;
    }
    right - bw - 6.0
}

/// The squad panel: who is in it (here, in a match, ready, their ping) and what the
/// leader may do with them; the squad's code and whether strangers may fill it; below,
/// friends and the others in the lobby, with «Invite».
#[allow(clippy::too_many_arguments)]
fn squad_panel(
    ui: &mut Ui,
    st: &mut MenuState,
    s: &mut Settings,
    p: &PartyClient,
    v: &PartyView,
    x: f32,
    top: f32,
    pw: f32,
    bottom: f32,
) {
    let inner = pw - 36.0;
    let right = x + 18.0 + inner;
    let mut y = top;
    let clash = clashing(v);
    if !v.ok {
        let e = v.error.clone().unwrap_or_default();
        ui.text(
            t(
                "Каталог недоступний — грай через «Сервери вручну»",
                "The public list is down — use «Servers by hand»",
            ),
            x + 18.0,
            y + 14.0,
            12,
            BAD,
        );
        if !e.is_empty() {
            let e = ui.fit(&e, 11, false, inner);
            ui.text(&e, x + 18.0, y + 30.0, 11, MUTED);
        }
        return;
    }
    let lead = v.leading() && v.members.len() > 1;
    for m in &v.members {
        soft_rect(x + 18.0, y, inner, 34.0, Color::new(0.0, 0.0, 0.0, 0.3));
        let me = m.pid == v.me;
        // what may be done with them, from the right
        let mut r = right - 3.0;
        if !me {
            let (mut kick, mut promote, mut friend) = (false, false, false);
            if lead {
                r = small_button(ui, "✕", r, y + 3.0, MUTED, &mut kick);
                r = small_button(ui, "★", r, y + 3.0, ACCENT, &mut promote);
            }
            if !is_friend(s, &m.pid) {
                r = small_button(ui, "+", r, y + 3.0, PANEL2, &mut friend);
            }
            if kick {
                p.send(json!({"op": "kick", "pid": m.pid}));
            }
            if promote {
                p.send(json!({"op": "lead", "pid": m.pid}));
            }
            if friend {
                add_friend(s, &m.pid, &m.name);
            }
        }
        // where they are: no connection, in a match, ready or not (the leader starts)
        let (state, sc) = if !m.here {
            (t("немає зв'язку", "no connection"), BAD)
        } else if m.busy {
            (t("у матчі", "in a match"), MUTED)
        } else if m.pid == v.leader {
            ("", MUTED)
        } else if m.ready {
            (t("готовий", "ready"), GOOD)
        } else {
            (t("не готовий", "not ready"), MUTED)
        };
        if !state.is_empty() {
            let sw = ui.width(state, 12, true);
            r -= sw + 4.0;
            ui.bold(state, r, y + 22.0, 12, sc);
        }
        if let Some(ms) = m.ping.filter(|_| m.here && !m.busy) {
            let pt = tr!("{ms} мс", "{ms} ms");
            r -= ui.width(&pt, 11, false) + 8.0;
            ui.text(&pt, r, y + 22.0, 11, MUTED);
        }
        let mut name = m.name.clone();
        if m.pid == v.leader && v.members.len() > 1 {
            name = format!("★ {name}");
        }
        if me {
            name = tr!("{name} (ти)", "{name} (you)");
        }
        let name = ui.fit(&name, 15, false, (r - x - 36.0).max(40.0));
        let show = hovered(ui, x + 18.0, y, inner, 34.0) || clash.contains(&m.name.to_lowercase());
        let c = if me { GOOD } else { TEXT };
        text_tagged(ui, &name, &m.pid, show, x + 28.0, y + 23.0, 15, c);
        y += 40.0;
    }
    if v.members.len() > 1 {
        if ui.button_colored(
            t("Вийти із загону", "Leave the squad"),
            x + 18.0,
            y,
            inner,
            30.0,
            BAD,
        ) {
            p.send(json!({"op": "leave"}));
        }
        y += 38.0;
    }
    // the squad's code: told to friends, they join by it
    if !v.code.is_empty() {
        ui.text(
            &tr!("Код загону: {}", "Squad code: {}", shown_code(&v.code)),
            x + 18.0,
            y + 20.0,
            15,
            ACCENT,
        );
        if ui.button2(t("Копіювати", "Copy"), right - 110.0, y, 110.0, 28.0) {
            miniquad::window::clipboard_set(&shown_code(&v.code));
            st.notice = Some((
                t("Код скопійовано", "The code is copied").to_string(),
                Instant::now(),
            ));
        }
        y += 34.0;
    }
    let go = ui.field(
        42,
        t("Код друга", "A friend's code"),
        &mut st.code_input,
        x + 18.0,
        y + 20.0,
        inner - 116.0,
        false,
        8,
    );
    if (ui.button2(t("Увійти", "Join"), right - 106.0, y + 20.0, 106.0, 36.0) || go)
        && !st.code_input.trim().is_empty()
    {
        p.send(json!({"op": "code", "code": st.code_input.trim().to_uppercase()}));
        st.code_input.clear();
    }
    y += 64.0;
    // strangers in the empty places (the leader says)
    if v.leading() {
        let mut fill = v.fill;
        ui.toggle(
            t("Доповнювати чужими", "Fill with strangers"),
            &mut fill,
            x + 18.0,
            y,
        );
        if fill != v.fill {
            p.send(json!({"op": "fill", "fill": fill}));
        }
    } else {
        let text = if v.fill {
            t(
                "Порожні місця доповнять чужі",
                "Strangers fill the empty places",
            )
        } else {
            t("Закритий загін: без чужих", "A closed squad: no strangers")
        };
        ui.text(text, x + 18.0, y + 18.0, 13, MUTED);
    }
    y += 38.0;
    // friends, and the others in the lobby
    let half = (inner - 8.0) / 2.0;
    let friends_on = v
        .friends
        .iter()
        .filter(|f| matches!(f.2, Where::Lobby | Where::Match))
        .count();
    let tabs = [
        tr!("Друзі ({friends_on})", "Friends ({friends_on})"),
        tr!("У лобі ({})", "In the lobby ({})", v.online.len()),
    ];
    for (k, label) in tabs.iter().enumerate() {
        let bx = x + 18.0 + k as f32 * (half + 8.0);
        let hit = if st.people_tab == k as u8 {
            ui.button(label, bx, y, half, 30.0)
        } else {
            ui.button2(label, bx, y, half, 30.0)
        };
        if hit {
            st.people_tab = k as u8;
        }
    }
    y += 38.0;
    let full = v.members.len() >= toon_server::party::PARTY_MAX;
    let mut invite: Option<String> = None;
    if st.people_tab == 0 {
        if s.friends.is_empty() {
            ui.text(
                t(
                    "Додай друга кнопкою «+» біля його імені",
                    "Add a friend with «+» next to their name",
                ),
                x + 28.0,
                y + 16.0,
                13,
                MUTED,
            );
        }
        let mut gone: Option<String> = None;
        for f in s.friends.clone() {
            if y + 34.0 > bottom {
                break;
            }
            let at = v
                .friends
                .iter()
                .find(|x| x.0 == f.pid)
                .map_or(Where::Off, |x| x.2);
            soft_rect(x + 18.0, y, inner, 34.0, Color::new(0.0, 0.0, 0.0, 0.3));
            let mut r = right - 3.0;
            let mut remove = false;
            r = small_button(ui, "✕", r, y + 3.0, MUTED, &mut remove);
            if remove {
                gone = Some(f.pid.clone());
            }
            if at == Where::Lobby && !full {
                let mut hit = false;
                r = small_button(ui, t("Запросити", "Invite"), r, y + 3.0, ACCENT, &mut hit);
                if hit {
                    invite = Some(f.pid.clone());
                }
            }
            let (state, sc) = match at {
                Where::Lobby => (t("у лобі", "in the lobby"), GOOD),
                Where::Match => (t("у матчі", "in a match"), MUTED),
                Where::Squad => (t("з тобою", "with you"), ACCENT),
                Where::Off => (t("не в мережі", "offline"), MUTED),
            };
            let sw = ui.width(state, 12, false);
            r -= sw + 4.0;
            ui.text(state, r, y + 22.0, 12, sc);
            let name = ui.fit(&f.name, 14, false, (r - x - 36.0).max(40.0));
            let c = if at == Where::Off { MUTED } else { TEXT };
            text_tagged(
                ui,
                &name,
                &f.pid,
                hovered(ui, x + 18.0, y, inner, 34.0),
                x + 28.0,
                y + 23.0,
                14,
                c,
            );
            y += 40.0;
        }
        if let Some(pid) = gone {
            s.friends.retain(|f| f.pid != pid);
            s.save();
        }
    } else {
        if v.online.is_empty() {
            ui.text(
                t("Поки нікого", "Nobody yet"),
                x + 28.0,
                y + 16.0,
                13,
                MUTED,
            );
        }
        for o in &v.online {
            if y + 34.0 > bottom {
                break;
            }
            soft_rect(x + 18.0, y, inner, 34.0, Color::new(0.0, 0.0, 0.0, 0.3));
            let mut r = right - 3.0;
            if !is_friend(s, &o.pid) {
                let mut hit = false;
                r = small_button(ui, "+", r, y + 3.0, PANEL2, &mut hit);
                if hit {
                    add_friend(s, &o.pid, &o.name);
                }
            }
            // (somebody in a match is asked once back in the lobby)
            if o.busy {
                let state = t("у матчі", "in a match");
                let sw = ui.width(state, 12, false);
                r -= sw + 4.0;
                ui.text(state, r, y + 22.0, 12, MUTED);
            } else if !full {
                let mut hit = false;
                r = small_button(ui, t("Запросити", "Invite"), r, y + 3.0, ACCENT, &mut hit);
                if hit {
                    invite = Some(o.pid.clone());
                }
            }
            let label = if o.squad > 1 {
                tr!("{} (загін {})", "{} (squad of {})", o.name, o.squad)
            } else {
                o.name.clone()
            };
            let label = ui.fit(&label, 14, false, (r - x - 36.0).max(40.0));
            let show =
                hovered(ui, x + 18.0, y, inner, 34.0) || clash.contains(&o.name.to_lowercase());
            text_tagged(ui, &label, &o.pid, show, x + 28.0, y + 23.0, 14, TEXT);
            y += 40.0;
        }
    }
    if let Some(to) = invite {
        p.send(json!({"op": "invite", "to": to}));
        st.notice = Some((
            t("Запрошення надіслано", "The invitation is sent").to_string(),
            Instant::now(),
        ));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::party::{Member, PartyView};

    fn member(pid: &str, ready: bool, here: bool) -> Member {
        Member {
            pid: pid.into(),
            name: pid.to_uppercase(),
            ready,
            here,
            ..Default::default()
        }
    }

    /// Alone, «Play» waits for nobody: the line says the search is on its way. In a
    /// squad it names whom it waits for (not ready, or away from the lobby).
    #[test]
    fn the_wait_names_whom_it_waits_for() {
        toon_shared::lang::with(toon_shared::lang::Lang::Uk, || {
            let solo = PartyView {
                me: "a".into(),
                leader: "a".into(),
                members: vec![member("a", false, true)],
                ..Default::default()
            };
            assert!(solo.not_ready().is_empty());
            assert_eq!(waiting_line(&solo.not_ready(), 3), "Пошук… 0:03");
            let squad = PartyView {
                members: vec![
                    member("a", false, true),
                    member("b", true, true),
                    member("c", false, true),
                    member("d", true, false),
                ],
                ..solo
            };
            assert_eq!(squad.not_ready(), ["C", "D"]);
            assert_eq!(
                waiting_line(&squad.not_ready(), 7),
                "Чекаємо готовності: C, D · 7 с"
            );
        });
    }

    /// Every reason the list gives has its words; one it does not know (an older or a
    /// newer list) none, and the game says what it can by itself.
    #[test]
    fn nothing_found_is_told_why() {
        for why in [
            "no_servers",
            "version",
            "mode",
            "password",
            "full",
            "started",
        ] {
            assert!(
                nothing_why(why, "br").is_some_and(|t| !t.is_empty()),
                "{why}"
            );
        }
        assert_eq!(nothing_why("", "br"), None);
        assert_eq!(nothing_why("later", "br"), None);
    }
}
