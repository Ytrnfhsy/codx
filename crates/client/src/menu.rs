//! Main menu: join a server, host one, browse the LAN, settings.

use crate::netclient::{Browser, ServerInfo};
use crate::settings::{server_key, Settings};
use crate::ui::*;
use macroquad::prelude::*;
use toon_shared::lang::{t, Lang};
use toon_shared::map::MapId;
use toon_shared::tr;

#[derive(Clone, Copy, PartialEq)]
pub enum Page {
    /// The main lobby: the squad, the mode, «Play» (and the server finds itself).
    Lobby,
    /// Joining a server by hand.
    Main,
    Host,
    Browser,
    Settings,
    Video,
    Controls,
}

pub enum MenuAction {
    Connect {
        address: String,
    },
    /// A server the main lobby found (no password).
    Matched {
        address: String,
    },
    Host,
    /// A game of this mode with bots, on a server of our own, now.
    Quick(String),
    StopServer,
    Quit,
}

/// A game that ended for us (not by our leaving): why, and the server.
pub struct Parting {
    pub bye: toon_shared::protocol::Farewell,
    pub addr: String,
}

pub struct MenuState {
    /// Shown over the menu until it is closed.
    pub parting: Option<Parting>,
    /// Back from a battle royale round to look for a new one at once ("Play again").
    pub play_again: bool,
    pub page: Page,
    pub browser: Browser,
    pub error: Option<String>,
    pub host_info: Option<String>,
    pub lan_ip: Option<String>,
    pub updater: crate::updater::Updater,
    /// The "add a favourite" field on the server list.
    pub fav_input: String,
    pub binds_editor: crate::binds::Editor,
    /// Already looked again for an update after a server said we are outdated.
    rechecked: bool,
    /// The main lobby's squad on the public list.
    pub party: Option<crate::party::PartyClient>,
    /// Looking for a server since (for the mode).
    pub searching: Option<(std::time::Instant, String)>,
    /// Nothing found for the mode: offer a game with bots.
    pub nothing_found: Option<String>,
    /// The leader's last «go to that server» we followed (None: not heard from yet).
    pub followed: Option<u64>,
    /// Our character in the lobby: turned round, the camera brought closer, a drag.
    pub turn: f32,
    /// When the podiums were last drawn (s).
    pub stood: f32,
    pub zoom: f32,
    pub drag: Option<Vec2>,
    /// Where «Back» leads from the host, browser and settings pages.
    pub back: Page,
    /// The leader asked for a search (it waits for the others to be ready), and when it
    /// asked the public list last.
    pub search_wanted: Option<std::time::Instant>,
    pub search_tried: std::time::Instant,
    /// The game's own search (`searching`) is for the squad: what it finds, the leader
    /// sends everybody to (an older public list that does not search itself).
    pub go_squad: bool,
    /// When the servers' pings were measured last, and whether the list was told them.
    pub pings_at: Option<std::time::Instant>,
    pub pings_told: bool,
    /// What came of the last thing we did, and since when it shows.
    pub notice: Option<(String, std::time::Instant)>,
    /// The public list's last note to us (shown once).
    pub noted: Option<String>,
    /// The «a friend's code» field.
    pub code_input: String,
    /// Under the squad: 0 friends, 1 the others in the lobby.
    pub people_tab: u8,
}

pub fn lan_ip() -> Option<String> {
    let s = std::net::UdpSocket::bind("0.0.0.0:0").ok()?;
    s.connect("8.8.8.8:80").ok()?;
    Some(s.local_addr().ok()?.ip().to_string())
}

impl MenuState {
    /// `updates`: look for game updates (release builds only).
    pub fn new(updates: bool) -> MenuState {
        MenuState {
            parting: None,
            play_again: false,
            page: Page::Lobby,
            browser: Browser::new(),
            error: None,
            host_info: None,
            lan_ip: lan_ip(),
            updater: crate::updater::Updater::new(updates, toon_shared::consts::RELEASE_BUILD),
            rechecked: false,
            party: None,
            searching: None,
            nothing_found: None,
            followed: None,
            turn: 0.0,
            stood: 0.0,
            zoom: 0.0,
            drag: None,
            back: Page::Lobby,
            search_wanted: None,
            search_tried: std::time::Instant::now(),
            go_squad: false,
            pings_at: None,
            pings_told: false,
            notice: None,
            noted: None,
            code_input: String::new(),
            people_tab: 0,
            fav_input: String::new(),
            binds_editor: Default::default(),
        }
    }
}

/// Settings controls shared by the main menu and the in-game pause menu.
pub fn settings_widgets(ui: &mut Ui, s: &mut Settings, x: f32, y: f32, w: f32) {
    s.sensitivity = ui.slider(
        t("Чутливість миші", "Mouse sensitivity"),
        s.sensitivity,
        0.2,
        8.0,
        x,
        y,
        w,
        "{}",
    );
    s.fov = ui
        .slider(
            t("Поле зору (FOV)", "Field of view (FOV)"),
            s.fov,
            65.0,
            110.0,
            x,
            y + 56.0,
            w,
            "{}°",
        )
        .round();
    s.volume = ui.slider(
        t("Гучність", "Volume"),
        s.volume,
        0.0,
        1.0,
        x,
        y + 112.0,
        w,
        "{}",
    );
    // two columns of switches
    let col2 = x + w * 0.52;
    let row = |k: usize| y + 148.0 + k as f32 * 32.0;
    ui.toggle(t("Інвертувати Y", "Invert Y"), &mut s.invert_y, x, row(0));
    ui.toggle(
        t("Згладжування миші", "Mouse smoothing"),
        &mut s.mouse_smoothing,
        col2,
        row(0),
    );
    ui.toggle(t("FPS і пінг", "FPS and ping"), &mut s.show_fps, x, row(1));
    ui.toggle(
        t("Миттєва заміна зброї", "Instant weapon swap"),
        &mut s.instant_swap,
        col2,
        row(1),
    );
    ui.toggle(
        t(
            "Напарники крізь стіни (королівська битва)",
            "Squadmates through walls (battle royale)",
        ),
        &mut s.xray_squad,
        x,
        row(2),
    );
    ui.toggle(
        t("Ховати ботів у статистиці", "Hide bots in the statistics"),
        &mut s.hide_bot_stats,
        col2,
        row(2),
    );
    let li = Lang::ALL.iter().position(|l| *l == s.lang).unwrap_or(0);
    // in the panel's title row, top right
    let d = ui.stepper(
        "Мова / Language",
        s.lang.name(),
        x + w - 230.0,
        y - 58.0,
        230.0,
    );
    if d != 0 {
        s.lang = Lang::ALL[((li as i32 + d).rem_euclid(Lang::ALL.len() as i32)) as usize];
        toon_shared::lang::set(s.lang);
    }
}

/// Height of the general settings panel.
pub const SETTINGS_H: f32 = 300.0;

/// Height of the Video panel.
pub const VIDEO_H: f32 = 672.0;

/// The Video page in a panel at (x, y), `pw` wide (its height is `VIDEO_H`): everything
/// that trades looks for speed, with presets for a quick start. Returns true when done.
pub fn video_page(ui: &mut Ui, s: &mut Settings, x: f32, y: f32, pw: f32) -> bool {
    use crate::settings::Preset;
    ui.panel(x, y, pw, VIDEO_H);
    ui.bold(t("Відео", "Video"), x + 24.0, y + 40.0, 26, ACCENT);
    let (x0, w) = (x + 24.0, pw - 48.0);
    let col2 = x0 + w * 0.52;

    // presets
    let current = s.preset();
    ui.text(
        &format!(
            "{}: {}{}",
            t("Якість", "Quality"),
            current.map_or(t("своя", "custom"), |p| p.name()),
            // (the first match lowered it: say so while it is still that preset)
            if s.auto_preset && current.is_some() {
                t(" (вибрано автоматично)", " (picked automatically)")
            } else {
                ""
            }
        ),
        x0,
        y + 76.0,
        16,
        MUTED,
    );
    let bw = (w - 3.0 * 8.0) / 4.0;
    for (k, p) in Preset::ALL.into_iter().enumerate() {
        let bx = x0 + k as f32 * (bw + 8.0);
        let hit = if current == Some(p) {
            ui.button(p.name(), bx, y + 86.0, bw, 40.0)
        } else {
            ui.button2(p.name(), bx, y + 86.0, bw, 40.0)
        };
        if hit {
            s.apply_preset(p);
            s.auto_preset = false;
        }
    }

    // resolution and distance
    let y1 = y + 166.0;
    s.render_scale = (ui.slider(
        t(
            "Масштаб рендеру (менше = швидше)",
            "Render scale (lower = faster)",
        ),
        s.render_scale * 100.0,
        40.0,
        100.0,
        x0,
        y1,
        w,
        "{}%",
    ) / 5.0)
        .round()
        * 5.0
        / 100.0;
    s.view_distance = (ui.slider(
        t(
            "Дальність промальовування (великі карти)",
            "View distance (big maps)",
        ),
        s.view_distance * 100.0,
        50.0,
        100.0,
        x0,
        y1 + 56.0,
        w,
        "{}%",
    ) / 5.0)
        .round()
        * 5.0
        / 100.0;

    // switches
    let row = |k: usize| y1 + 92.0 + k as f32 * 32.0;
    ui.toggle(
        t("Повний екран", "Full screen"),
        &mut s.fullscreen,
        x0,
        row(0),
    );
    let was = s.vsync;
    ui.toggle(
        t("Верт. синхронізація", "Vertical sync"),
        &mut s.vsync,
        col2,
        row(0),
    );
    ui.toggle(t("Тіні", "Shadows"), &mut s.shadows, x0, row(1));
    ui.toggle(t("Текстури", "Textures"), &mut s.textures, col2, row(1));
    ui.toggle(t("Контури", "Outlines"), &mut s.outlines, x0, row(2));
    // (a click goes round: off, 2×, 4×)
    let mut on = s.msaa > 0;
    let label = match s.msaa {
        0 => t("Згладжування країв", "Anti-aliasing").to_string(),
        n => format!("{} {n}×", t("Згладжування країв", "Anti-aliasing")),
    };
    ui.toggle(&label, &mut on, col2, row(2));
    if on != (s.msaa > 0) {
        s.msaa = match s.msaa {
            0 => 2,
            2 => 4,
            _ => 0,
        };
    }

    ui.toggle(
        t("Кольорокорекція", "Colour grading"),
        &mut s.color_grade,
        x0,
        row(3),
    );
    ui.toggle(
        t("Згладжування FXAA", "FXAA smoothing"),
        &mut s.fxaa,
        col2,
        row(3),
    );
    ui.toggle(
        t("Світіння яскравого", "Glow of bright things"),
        &mut s.bloom,
        x0,
        row(4),
    );

    // steppers
    let y2 = row(5) + 30.0;
    let sw = w * 0.48;
    if s.shadows {
        let names = [
            t("низька", "low"),
            t("середня", "medium"),
            t("висока", "high"),
        ];
        let i = s.shadow_quality.clamp(1, 3) as i32 - 1;
        let d = ui.stepper(
            t("Якість тіней", "Shadow quality"),
            names[i as usize],
            x0,
            y2,
            sw,
        );
        if d != 0 {
            s.shadow_quality = ((i + d).rem_euclid(3) + 1) as u8;
        }
    }
    let fx_names = [
        t("мало", "few"),
        t("звичайно", "normal"),
        t("багато", "many"),
    ];
    let i = s.effects.min(2) as i32;
    let d = ui.stepper(
        t("Ефекти (дим, пил, іскри)", "Effects (smoke, dust, sparks)"),
        fx_names[i as usize],
        col2,
        y2,
        x0 + w - col2,
    );
    if d != 0 {
        s.effects = (i + d).rem_euclid(3) as u8;
    }
    // the FPS cap only matters without vsync
    let y3 = y2 + 62.0;
    let grass_names = [t("немає", "none"), t("рідка", "some"), t("густа", "thick")];
    let i = s.grass.min(2) as i32;
    let d = ui.stepper(
        t("Трава (великі карти)", "Grass (big maps)"),
        grass_names[i as usize],
        col2,
        y3,
        x0 + w - col2,
    );
    if d != 0 {
        s.grass = (i + d).rem_euclid(3) as u8;
    }
    if !s.vsync {
        const LIMITS: [u32; 6] = [60, 120, 144, 165, 240, 0];
        let i = LIMITS.iter().position(|l| *l == s.fps_limit).unwrap_or(2);
        let label = if s.fps_limit == 0 {
            t("без обмеження", "unlimited").to_string()
        } else {
            format!("{} FPS", s.fps_limit)
        };
        let d = ui.stepper(t("Обмеження FPS", "FPS limit"), &label, x0, y3, sw);
        if d != 0 {
            s.fps_limit = LIMITS[((i as i32 + d).rem_euclid(LIMITS.len() as i32)) as usize];
        }
    }
    if s.vsync != was || s.vsync != crate::VSYNC_AT_START.load(std::sync::atomic::Ordering::Relaxed)
    {
        ui.text(
            t(
                "Синхронізація зміниться після перезапуску",
                "Vertical sync changes after a restart",
            ),
            x0,
            y3 + 56.0,
            14,
            ACCENT,
        );
    }

    let by = y + VIDEO_H - 60.0;
    ui.text(
        t(
            "Слабкий ПК: «Низька», масштаб 50–70 %",
            "Weak PC: «Low», render scale 50–70 %",
        ),
        x0,
        by + 28.0,
        14,
        MUTED,
    );
    if ui.button(t("Готово", "Done"), x + pw - 200.0, by, 176.0, 44.0) {
        s.save();
        return true;
    }
    false
}

/// A ★ button: gold when the server is a favourite, a hollow ☆ when not.
fn star_button(ui: &mut Ui, fav: bool, x: f32, y: f32, w: f32, h: f32) -> bool {
    let clicked = ui.button2("", x, y, w, h);
    let (star, color) = if fav { ("★", ACCENT) } else { ("☆", MUTED) };
    ui.centered(star, x + w / 2.0, y + h / 2.0 + 9.0, 26, color);
    clicked
}

/// The Controls page in a panel at (x, y), `pw` wide (its height is `controls_h()`).
/// Returns true when the player is done with it.
pub fn controls_page(
    ui: &mut Ui,
    ed: &mut crate::binds::Editor,
    s: &mut Settings,
    x: f32,
    y: f32,
    pw: f32,
) -> bool {
    ui.panel(x, y, pw, controls_h());
    ui.bold(t("Клавіші", "Controls"), x + 24.0, y + 40.0, 26, ACCENT);
    if ed.draw(ui, &mut s.binds, x + 24.0, y + 64.0, pw - 48.0) {
        crate::binds::use_binds(&s.binds);
        s.save();
    }
    let by = y + controls_h() - 60.0;
    if !ed.listening() && ui.button2(t("Скинути все", "Reset all"), x + 24.0, by, 176.0, 44.0)
    {
        s.binds = Default::default();
        crate::binds::use_binds(&s.binds);
        s.save();
    }
    if !ed.listening() && ui.button(t("Готово", "Done"), x + pw - 200.0, by, 176.0, 44.0) {
        ed.close();
        s.save();
        return true;
    }
    false
}

/// Height of the Controls panel: the title, the table, the buttons.
pub fn controls_h() -> f32 {
    64.0 + crate::binds::Editor::height() + 70.0
}

pub fn draw_menu(
    ui: &mut Ui,
    st: &mut MenuState,
    s: &mut Settings,
    server_running: Option<u16>,
) -> Option<MenuAction> {
    let (w, h) = (screen_width(), screen_height());
    if st.parting.is_some() {
        let action = parting_page(ui, st);
        menu_footer(ui, st, s);
        return action;
    }
    if st.page == Page::Lobby {
        let action = crate::lobby::main_lobby(ui, st, s);
        crate::lobby::invites_bar(ui, st, 116.0);
        menu_footer(ui, st, s);
        return action;
    }
    // title
    let title = "TOON WARFARE";
    let tw = ui.width(title, 64, true);
    ui.bold(
        title,
        (w - tw) / 2.0 + 5.0,
        98.0,
        64,
        Color::new(0.0, 0.0, 0.0, 0.6),
    );
    ui.bold(title, (w - tw) / 2.0, 92.0, 64, ACCENT);
    ui.centered(
        t(
            "мультяшний мультиплеєрний шутер",
            "a cartoon multiplayer shooter",
        ),
        w / 2.0,
        124.0,
        20,
        TEXT,
    );

    let pw = 560.0f32.min(w - 40.0);
    let x = (w - pw) / 2.0;
    // a little higher on short windows so the tallest page (hosting) still fits
    let y = (h - 575.0).clamp(134.0, 150.0);
    let mut action = None;
    match st.page {
        Page::Lobby => {}
        Page::Main => {
            if ui.button2(t("← Лоббі", "← Lobby"), 16.0, 16.0, 140.0, 40.0)
                || is_key_pressed(KeyCode::Escape)
            {
                st.page = Page::Lobby;
            }
            // a running server adds a status line and its own row of buttons
            ui.panel(
                x,
                y,
                pw,
                if server_running.is_some() {
                    510.0
                } else {
                    470.0
                },
            );
            ui.field(
                1,
                t("Твоє ім'я", "Your name"),
                &mut s.name,
                x + 24.0,
                y + 40.0,
                pw - 48.0,
                false,
                20,
            );
            let enter = ui.field(
                2,
                t("Адреса сервера (IP:порт)", "Server address (IP:port)"),
                &mut s.address,
                x + 24.0,
                y + 110.0,
                pw - 48.0 - 54.0,
                false,
                64,
            );
            // ★ keeps this address among the favourites
            let fav = s.is_favorite(&s.address);
            if star_button(ui, fav, x + pw - 24.0 - 44.0, y + 110.0, 44.0, 36.0) {
                let a = s.address.clone();
                s.toggle_favorite(&a);
                s.save();
            }
            ui.field(
                3,
                t("Пароль сервера (якщо є)", "Server password (if any)"),
                &mut s.password,
                x + 24.0,
                y + 180.0,
                pw - 48.0,
                true,
                32,
            );
            if ui.button(
                t("ПІД'ЄДНАТИСЯ", "CONNECT"),
                x + 24.0,
                y + 232.0,
                pw - 48.0,
                54.0,
            ) || enter
            {
                action = Some(MenuAction::Connect {
                    address: s.address.clone(),
                });
            }
            let bw = (pw - 60.0) / 2.0;
            if ui.button2(
                t("Створити сервер", "Host a server"),
                x + 24.0,
                y + 300.0,
                bw,
                46.0,
            ) {
                st.page = Page::Host;
                st.back = Page::Main;
            }
            if ui.button2(
                t("Знайти сервери", "Find servers"),
                x + 36.0 + bw,
                y + 300.0,
                bw,
                46.0,
            ) {
                st.page = Page::Browser;
                st.back = Page::Main;
                st.browser.refresh(&s.servers_to_ask(), &s.master);
            }
            if ui.button2(t("Налаштування", "Settings"), x + 24.0, y + 356.0, bw, 46.0)
            {
                st.page = Page::Settings;
                st.back = Page::Main;
            }
            if ui.button_colored(t("Вихід", "Quit"), x + 36.0 + bw, y + 356.0, bw, 46.0, BAD) {
                action = Some(MenuAction::Quit);
            }
            if let Some(port) = server_running {
                let ip = st
                    .lan_ip
                    .clone()
                    .unwrap_or_else(|| t("твій-IP", "your-IP").into());
                ui.text(
                    &tr!(
                        "Твій сервер працює: {ip}:{port}",
                        "Your server is running: {ip}:{port}"
                    ),
                    x + 24.0,
                    y + 426.0,
                    16,
                    GOOD,
                );
                if let Some(i) = &st.host_info {
                    ui.text(i, x + 24.0, y + 446.0, 13, MUTED);
                }
                let bw = (pw - 60.0) / 2.0;
                if ui.button2(
                    t("Грати на ньому", "Play on it"),
                    x + 24.0,
                    y + 458.0,
                    bw,
                    36.0,
                ) {
                    action = Some(MenuAction::Connect {
                        address: format!("127.0.0.1:{port}"),
                    });
                }
                if ui.button_colored(
                    t("Зупинити", "Stop"),
                    x + 36.0 + bw,
                    y + 458.0,
                    bw,
                    36.0,
                    BAD,
                ) {
                    action = Some(MenuAction::StopServer);
                }
            } else {
                ui.text(
                    t(
                        "Порада: створи сервер — друзі під'єднаються за твоїм IP.",
                        "Tip: host a server and friends can join by your IP.",
                    ),
                    x + 24.0,
                    y + 440.0,
                    15,
                    MUTED,
                );
            }
        }
        Page::Host => {
            ui.panel(x, y, pw, 560.0);
            ui.bold(
                t("Створити сервер", "Host a server"),
                x + 24.0,
                y + 40.0,
                26,
                ACCENT,
            );
            let hs = &mut s.host;
            ui.field(
                10,
                t("Назва сервера", "Server name"),
                &mut hs.name,
                x + 24.0,
                y + 86.0,
                pw - 48.0,
                false,
                40,
            );
            let mut port = hs.port.to_string();
            ui.field(
                11,
                t("Порт (UDP + TCP)", "Port (UDP + TCP)"),
                &mut port,
                x + 24.0,
                y + 150.0,
                200.0,
                false,
                5,
            );
            if let Ok(p) = port.parse::<u16>() {
                hs.port = p;
            } else if port.is_empty() {
                hs.port = 0;
            }
            ui.field(
                12,
                t("RCON-пароль (адмінка)", "RCON password (admin)"),
                &mut hs.rcon,
                x + 250.0,
                y + 150.0,
                pw - 274.0,
                true,
                32,
            );
            let modes = ["siege", "gun", "dom", "tdm", "sab", "br"];
            let mi = modes.iter().position(|m| *m == hs.mode).unwrap_or(3);
            let mode_name = toon_shared::Mode::parse(modes[mi]).unwrap().name();
            let d = ui.stepper(
                t("Режим", "Mode"),
                mode_name,
                x + 24.0,
                y + 214.0,
                (pw - 60.0) / 2.0,
            );
            if d != 0 {
                hs.mode = modes[((mi as i32 + d).rem_euclid(modes.len() as i32)) as usize].into();
                // the battle royale is played on its own maps, the rest anywhere else
                let on_br = MapId::parse(&hs.map).is_some_and(MapId::is_br);
                if hs.mode == "br" && !on_br {
                    hs.map = MapId::Island.short().into();
                } else if hs.mode != "br" && on_br {
                    hs.map = MapId::ALL[0].short().into();
                }
            }
            let maps = MapId::EVERY;
            let cur = MapId::parse(&hs.map).unwrap_or(MapId::Depot);
            let ci = maps.iter().position(|m| *m == cur).unwrap_or(0);
            let d = ui.stepper(
                t("Карта", "Map"),
                cur.name(),
                x + 36.0 + (pw - 60.0) / 2.0,
                y + 214.0,
                (pw - 60.0) / 2.0,
            );
            if d != 0 {
                hs.map = maps[((ci as i32 + d).rem_euclid(maps.len() as i32)) as usize]
                    .short()
                    .into();
                // the battle royale's maps are for it only, and the other way round
                if MapId::parse(&hs.map).is_some_and(MapId::is_br) {
                    hs.mode = "br".into();
                } else if hs.mode == "br" {
                    hs.mode = "tdm".into();
                }
            }
            // (settings saved before the two went together)
            let on_br = MapId::parse(&hs.map).is_some_and(MapId::is_br);
            if (hs.mode == "br") != on_br {
                hs.mode = "br".into();
                if !on_br {
                    hs.map = MapId::Island.short().into();
                }
            }
            // the battle royale keeps its own bots and player limit (it wants many more;
            // the team modes in the rotation keep theirs)
            let br = hs.mode == "br";
            let most = if br {
                toon_shared::consts::MAX_PLAYERS
            } else {
                toon_shared::consts::MAX_PLAYERS_ARENA
            } as f32;
            let (mut bots, mut max) = if br {
                (hs.br_bots, hs.br_max_players)
            } else {
                (hs.bots, hs.max_players)
            };
            let (bots_label, max_label) = if br {
                (
                    t(
                        "Боти в королівській битві (до)",
                        "Battle royale bots (fill up to)",
                    ),
                    t(
                        "Макс. гравців у королівській битві",
                        "Battle royale max players",
                    ),
                )
            } else {
                (
                    t("Боти (заповнення до)", "Bots (fill up to)"),
                    t("Макс. гравців", "Max players"),
                )
            };
            bots = ui
                .slider(
                    bots_label,
                    (bots as f32).min(most),
                    0.0,
                    most,
                    x + 24.0,
                    y + 280.0,
                    pw - 48.0,
                    "{}",
                )
                .round() as usize;
            let skill = toon_server::bots::skill_name(hs.bot_skill);
            let skill_label = tr!("Складність ботів ({skill})", "Bot difficulty ({skill})");
            // the other half of the row: the squads (battle royale) or the pause between
            // matches
            let sw = (pw - 60.0) / 2.0;
            if !br {
                hs.postmatch = ui
                    .slider(
                        t("Між матчами (підсумки), с", "Between matches (results), s"),
                        hs.postmatch,
                        10.0,
                        60.0,
                        x + 36.0 + sw,
                        y + 330.0,
                        sw,
                        "{}",
                    )
                    .round();
            }
            hs.bot_skill = ui.slider(
                &skill_label,
                hs.bot_skill,
                0.0,
                1.0,
                x + 24.0,
                y + 330.0,
                sw,
                "{}",
            );
            if br {
                const SIZES: [u8; 3] = [1, 2, 4];
                let i = SIZES.iter().position(|s| *s == hs.br_squad).unwrap_or(0);
                let label = match hs.br_squad {
                    2 => t("Дуо (по 2)", "Duos (2)").to_string(),
                    4 => t("Загони по 4", "Squads of 4").to_string(),
                    _ => t("Кожен сам за себе", "Every one for themselves").to_string(),
                };
                let d = ui.stepper(
                    t("Загони", "Squads"),
                    &label,
                    x + 36.0 + (pw - 60.0) / 2.0,
                    y + 318.0,
                    (pw - 60.0) / 2.0,
                );
                if d != 0 {
                    hs.br_squad = SIZES[((i as i32 + d).rem_euclid(3)) as usize];
                }
            }
            max = ui
                .slider(
                    max_label,
                    (max as f32).min(most),
                    2.0,
                    most,
                    x + 24.0,
                    y + 380.0,
                    sw,
                    "{}",
                )
                .round() as usize;
            if br {
                use toon_shared::weather::Weather;
                // random first, then each weather
                let cur = Weather::parse(&hs.br_weather);
                let i = cur.map_or(0, |w| {
                    Weather::ALL.iter().position(|x| *x == w).unwrap_or(0) + 1
                });
                let label = cur.map_or(t("Випадкова", "Random"), |w| w.name());
                let d = ui.stepper(
                    t("Погода", "Weather"),
                    label,
                    x + 36.0 + (pw - 60.0) / 2.0,
                    y + 368.0,
                    (pw - 60.0) / 2.0,
                );
                if d != 0 {
                    let n = Weather::ALL.len() as i32 + 1;
                    let k = (i as i32 + d).rem_euclid(n) as usize;
                    hs.br_weather = if k == 0 {
                        "random".into()
                    } else {
                        format!("{:?}", Weather::ALL[k - 1]).to_lowercase()
                    };
                }
            }
            // bots only fill up free places
            bots = bots.min(max);
            if br {
                (hs.br_bots, hs.br_max_players) = (bots, max);
            } else {
                (hs.bots, hs.max_players) = (bots, max);
            }
            ui.field(
                13,
                t(
                    "Пароль для входу (порожньо = відкритий)",
                    "Join password (empty = open)",
                ),
                &mut hs.password,
                x + 24.0,
                y + 430.0,
                pw - 48.0,
                true,
                32,
            );
            if ui.button(
                t("ЗАПУСТИТИ", "START"),
                x + pw - 220.0,
                y + 490.0,
                196.0,
                50.0,
            ) {
                action = Some(MenuAction::Host);
            }
            if ui.button2(t("Назад", "Back"), x + 24.0, y + 490.0, 140.0, 50.0) {
                st.page = st.back;
            }
        }
        Page::Browser => {
            ui.panel(x - 100.0, y, pw + 200.0, 530.0);
            let x = x - 100.0;
            let pw = pw + 200.0;
            ui.bold(t("Сервери", "Servers"), x + 24.0, y + 40.0, 26, ACCENT);
            ui.text(
                t(
                    "★ обрані · загальний каталог · локальна мережа · нещодавні",
                    "★ favourites · public list · local network · recent",
                ),
                x + 190.0,
                y + 40.0,
                15,
                MUTED,
            );
            st.browser.poll();
            let results: Vec<ServerInfo> = st.browser.results.clone();
            // favourites first (also those that do not answer, so they can be removed)
            let mut rows: Vec<(String, Option<ServerInfo>)> = Vec::new();
            for f in &s.favorites {
                let found = results
                    .iter()
                    .find(|r| server_key(&r.addr) == server_key(f));
                if found.is_some() || st.browser.age() > 1.5 {
                    rows.push((f.clone(), found.cloned()));
                }
            }
            for r in &results {
                if !s.is_favorite(&r.addr) {
                    rows.push((r.addr.clone(), Some(r.clone())));
                }
            }
            if rows.is_empty() {
                ui.text(
                    t(
                        "Шукаю… (переконайся, що сервер запущено і порт відкрито)",
                        "Searching… (make sure the server is running and the port is open)",
                    ),
                    x + 24.0,
                    y + 90.0,
                    16,
                    MUTED,
                );
            }
            let mut toggle = None;
            for (i, (addr, info)) in rows.iter().take(7).enumerate() {
                let ry = y + 64.0 + i as f32 * 48.0;
                let label = match info {
                    Some(r) => {
                        let lock = if r.password {
                            t("[пароль] ", "[password] ")
                        } else {
                            ""
                        };
                        // (a long name is cut short: the rest of the row matters too)
                        let name = ui.fit(&r.name, 16, true, (pw - 102.0) * 0.36);
                        let (map, mode) = (r.map_name(), r.mode_name());
                        let (players, max, bots, ping) = (r.players, r.max, r.bots, r.ping_ms);
                        tr!(
                            "{lock}{name}  ·  {map}  ·  {mode}  ·  {players}/{max} (+{bots} ботів)  ·  {ping} мс",
                            "{lock}{name}  ·  {map}  ·  {mode}  ·  {players}/{max} (+{bots} bots)  ·  {ping} ms"
                        )
                    }
                    None => tr!("{addr}  ·  не відповідає", "{addr}  ·  not answering"),
                };
                if ui.button2(&label, x + 24.0, ry, pw - 48.0 - 54.0, 40.0) {
                    s.address = addr.clone();
                    st.page = Page::Main;
                }
                if star_button(
                    ui,
                    s.is_favorite(addr),
                    x + pw - 24.0 - 44.0,
                    ry,
                    44.0,
                    40.0,
                ) {
                    toggle = Some(addr.clone());
                }
            }
            if let Some(a) = toggle {
                s.toggle_favorite(&a);
                s.save();
            }
            // what the public list said: never an empty list left unexplained
            if let Some((line, bad)) = st.browser.catalog_line() {
                let line = ui.fit(&line, 15, false, pw - 48.0);
                ui.text(
                    &line,
                    x + 24.0,
                    y + 414.0,
                    15,
                    if bad { BAD } else { MUTED },
                );
            }
            // add one by address (an IP or a domain)
            let add_w = 170.0;
            let enter = ui.field(
                30,
                t(
                    "Додати сервер в обрані (IP або домен)",
                    "Add a favourite server (IP or domain)",
                ),
                &mut st.fav_input,
                x + 24.0,
                y + 428.0,
                pw - 48.0 - add_w - 12.0,
                false,
                64,
            );
            let add = ui.button2(
                t("★ Додати", "★ Add"),
                x + pw - 24.0 - add_w,
                y + 428.0,
                add_w,
                36.0,
            );
            if (add || enter) && !st.fav_input.trim().is_empty() {
                let a = st.fav_input.trim().to_string();
                if !s.is_favorite(&a) {
                    s.toggle_favorite(&a);
                    s.save();
                }
                st.fav_input.clear();
                st.browser.refresh(&s.servers_to_ask(), &s.master);
            }
            if ui.button(
                t("Оновити", "Refresh"),
                x + pw - 200.0,
                y + 474.0,
                176.0,
                44.0,
            ) {
                st.browser.refresh(&s.servers_to_ask(), &s.master);
            }
            if ui.button2(t("Назад", "Back"), x + 24.0, y + 474.0, 140.0, 44.0) {
                st.page = st.back;
            }
        }
        Page::Settings => {
            ui.panel(x, y, pw, SETTINGS_H + 110.0);
            ui.bold(
                t("Налаштування", "Settings"),
                x + 24.0,
                y + 40.0,
                26,
                ACCENT,
            );
            settings_widgets(ui, s, x + 24.0, y + 90.0, pw - 48.0);
            let by = y + SETTINGS_H + 40.0;
            if ui.button2(t("Відео", "Video"), x + 24.0, by, 140.0, 44.0) {
                st.page = Page::Video;
            }
            if ui.button2(t("Клавіші", "Controls"), x + 172.0, by, 140.0, 44.0) {
                st.page = Page::Controls;
            }
            if ui.button(t("Зберегти", "Save"), x + pw - 176.0, by, 152.0, 44.0) {
                s.save();
                st.page = st.back;
            }
        }
        Page::Video => {
            let pw = 600.0f32.min(w - 20.0);
            let (vx, vy) = ((w - pw) / 2.0, (h - VIDEO_H).max(0.0) / 2.0);
            if video_page(ui, s, vx, vy, pw) || is_key_pressed(KeyCode::Escape) {
                s.save();
                st.page = Page::Settings;
            }
        }
        Page::Controls => {
            let pw = 900.0f32.min(w - 20.0);
            let (cx, cy) = ((w - pw) / 2.0, (h - controls_h()).max(0.0) / 2.0);
            // Esc leaves the page unless it was only cancelling a key being chosen
            let esc = is_key_pressed(KeyCode::Escape) && !st.binds_editor.listening();
            let back = controls_page(ui, &mut st.binds_editor, s, cx, cy, pw) || esc;
            if back {
                st.binds_editor.close();
                st.page = Page::Settings;
            }
        }
    }
    menu_footer(ui, st, s);
    // (asked into a squad while on another page)
    crate::lobby::invites_bar(ui, st, 8.0);
    action
}

/// Under every page of the menu: an error, the updater, the version.
fn menu_footer(ui: &mut Ui, st: &mut MenuState, s: &mut Settings) {
    let (w, h) = (screen_width(), screen_height());
    if let Some(e) = &st.error {
        let ew = ui.width(e, 18, true) + 40.0;
        draw_rectangle(
            (w - ew) / 2.0,
            h - 58.0,
            ew,
            38.0,
            Color::new(0.5, 0.08, 0.08, 0.9),
        );
        ui.centered(e, w / 2.0, h - 32.0, 18, TEXT);
    }
    // a server turned us away for an old version: look for the update again if the
    // first look failed, and show what can be done
    let outdated = st.error.as_deref().is_some_and(|e| {
        let (uk, en) = toon_shared::consts::OUTDATED;
        e.starts_with(uk) || e.starts_with(en)
    });
    if outdated && !st.rechecked {
        st.rechecked = true;
        if matches!(
            st.updater.state(),
            crate::updater::State::Off
                | crate::updater::State::CheckFailed(_)
                | crate::updater::State::UpToDate
        ) {
            st.updater.check();
        }
    }
    if st.updater.draw(ui, outdated) {
        s.save();
        toon_server::update::restart();
    }
    ui.text(
        &format!(
            "v{}  ·  {} {}",
            toon_shared::consts::GAME_VERSION,
            t("протокол", "protocol"),
            toon_shared::consts::PROTOCOL_VERSION
        ),
        10.0,
        h - 10.0,
        14,
        MUTED,
    );
}

/// What to say about a game that ended for us: a title, the details, whether coming back
/// makes sense.
pub fn parting_words(bye: &toon_shared::protocol::Farewell) -> (String, String, bool) {
    use toon_shared::protocol::Farewell as F;
    match bye {
        F::Lost => (
            t("Зв'язок із сервером втрачено", "Lost connection to the server").into(),
            t(
                "Сервер довго не відповідав, і місце в матчі вже не тримається. Перевір інтернет і під'єднайся знову.",
                "The server did not answer for too long, and your place in the match is no longer kept. Check your internet and join again.",
            )
            .into(),
            true,
        ),
        F::Kicked(why) => (
            t("Тебе вигнано з сервера", "You were kicked from the server").into(),
            tr!("Причина: {why}. Можна під'єднатися знову.", "Reason: {why}. You can join again."),
            true,
        ),
        F::Banned(why) => (
            t("Тебе заблоковано на цьому сервері", "You are banned from this server").into(),
            tr!("Причина: {why}.", "Reason: {why}."),
            false,
        ),
        F::Shutdown => (
            t("Сервер вимкнено", "The server shut down").into(),
            t(
                "Адмін вимкнув або перезапускає сервер. Спробуй під'єднатися за хвилину.",
                "The admin shut the server down or is restarting it. Try joining in a minute.",
            )
            .into(),
            true,
        ),
    }
}

/// Over the menu: why the game ended, and what can be done.
fn parting_page(ui: &mut Ui, st: &mut MenuState) -> Option<MenuAction> {
    let (w, h) = (screen_width(), screen_height());
    let p = st.parting.as_ref()?;
    let (title, text, retry) = parting_words(&p.bye);
    let addr = p.addr.clone();
    draw_rectangle(0.0, 0.0, w, h, Color::new(0.0, 0.0, 0.0, 0.5));
    let pw = 560.0f32.min(w - 40.0);
    let (x, y) = ((w - pw) / 2.0, h / 2.0 - 130.0);
    ui.panel(x, y, pw, 230.0);
    ui.centered(&title, w / 2.0, y + 44.0, 24, BAD);
    // the details, wrapped to the panel
    let mut lines: Vec<String> = vec![String::new()];
    for word in text.split(' ') {
        let cur = lines.last_mut().expect("a line");
        let next = if cur.is_empty() {
            word.to_string()
        } else {
            format!("{cur} {word}")
        };
        if ui.width(&next, 16, false) > pw - 48.0 && !cur.is_empty() {
            lines.push(word.to_string());
        } else {
            *cur = next;
        }
    }
    for (k, l) in lines.iter().take(4).enumerate() {
        ui.centered(l, w / 2.0, y + 80.0 + k as f32 * 22.0, 16, TEXT);
    }
    ui.centered(&addr, w / 2.0, y + 172.0, 13, MUTED);
    let bw = (pw - 60.0) / 2.0;
    let by = y + 182.0;
    let mut action = None;
    if retry
        && ui.button(
            t("Під'єднатися знову", "Join again"),
            x + 20.0,
            by,
            bw,
            40.0,
        )
    {
        st.parting = None;
        action = Some(MenuAction::Connect { address: addr });
    }
    if ui.button2(t("Гаразд", "OK"), x + pw - 20.0 - bw, by, bw, 40.0)
        || is_key_pressed(KeyCode::Escape)
    {
        st.parting = None;
    }
    action
}

#[cfg(test)]
mod parting_tests {
    use super::parting_words;
    use toon_shared::protocol::Farewell as F;

    /// Each way a game can end has its words; coming back is offered except to the banned.
    #[test]
    fn every_parting_says_why_and_offers_a_way_back_where_there_is_one() {
        toon_shared::lang::with(toon_shared::lang::Lang::Uk, || {
            let (title, text, retry) = parting_words(&F::Kicked("досить".into()));
            assert!(title.contains("вигнано") && text.contains("досить") && retry);
            let (_, text, retry) = parting_words(&F::Banned("чіти".into()));
            assert!(text.contains("чіти") && !retry);
            assert!(parting_words(&F::Shutdown).2);
            assert!(parting_words(&F::Lost).2);
        });
    }
}
