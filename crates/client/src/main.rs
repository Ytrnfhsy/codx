#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
//! Toon Warfare — game client.

mod args;
mod audio;
mod binds;
mod character;
mod clips;
mod clock;
mod effects;
mod game;
mod gpu_timer;
mod highlights;
mod hud;
mod inv_ui;
mod keys;
mod killcam;
mod level;
mod loadout_menu;
mod lobby;
mod menu;
mod mesh;
mod models;
mod nade_keys;
mod netclient;
mod party;
mod pilot;
mod profile;
mod progress;
mod ragdoll;
mod render;
mod ruins;
mod settings;
mod soldier;
mod summary;
mod textures;
mod ui;
mod updater;
mod video_check;

use args::{parse_args, Args};
use game::{GameClient, Overlay, Welcome};
use macroquad::prelude::*;
use menu::{MenuAction, MenuState};
use netclient::NetClient;
use settings::Settings;
use std::time::Instant;
use toon_shared::lang::t;
use toon_shared::map::MapId;
use toon_shared::protocol::{C2S, S2C};
use toon_shared::tr;
use toon_shared::{Mode, Team};

enum Screen {
    Menu,
    Connecting {
        net: NetClient,
        address: String,
        since: Instant,
    },
    Game(Box<GameClient>),
}

/// Whether the window was created with vsync (changing it needs a restart).
pub static VSYNC_AT_START: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(true);

fn window_conf(a: &Args, vsync: bool, fullscreen: bool) -> macroquad::conf::Conf {
    let mut platform = miniquad::conf::Platform::default();
    platform.swap_interval = Some(if vsync { 1 } else { 0 });
    macroquad::conf::Conf {
        miniquad_conf: Conf {
            platform,
            window_title: "Toon Warfare".to_owned(),
            // the game's icon (assets/icon/icon.svg) in the title bar and the task bar
            icon: Some(miniquad::conf::Icon {
                small: *include_bytes!("../../../assets/icon/icon-16.rgba"),
                medium: *include_bytes!("../../../assets/icon/icon-32.rgba"),
                big: *include_bytes!("../../../assets/icon/icon-64.rgba"),
            }),
            window_width: a.width,
            window_height: a.height,
            high_dpi: false,
            window_resizable: true,
            fullscreen,
            // the 3D world is drawn into its own target (with its own smoothing and a
            // precise depth buffer); the window itself needs neither
            sample_count: 1,
        },
        draw_call_vertex_capacity: 24000,
        draw_call_index_capacity: 36000,
        ..Default::default()
    }
}

/// (Testing, `--auto-play`) plays by itself once alive, the same way every run: runs and
/// turns, sprints, jumps, crouches, aims, fires bursts and taps the use key (for a bad
/// network's run to have held keys and shots to lose).
fn auto_play(g: &mut GameClient, t: f64) {
    use binds::Action as A;
    if !g.alive || t <= 0.0 {
        binds::fake(&[]);
        return;
    }
    let cycle = |period: f64, on: f64, at: f64| (t + at).rem_euclid(period) < on;
    let mut held = vec![A::Forward];
    if cycle(4.0, 2.0, 0.0) {
        held.push(A::Left);
    } else {
        held.push(A::Right);
    }
    if cycle(6.0, 3.0, 1.0) {
        held.push(A::Sprint);
    } else if cycle(5.0, 1.5, 0.0) {
        held.push(A::Aim);
    }
    for (what, period, on, at) in [
        (A::Jump, 4.3, 0.1, 0.5),
        (A::Crouch, 7.1, 0.1, 2.0),
        (A::Fire, 2.5, 0.4, 0.7),
        // a short tap of the use key (as when opening a door in passing)
        (A::Use, 3.1, 0.08, 1.3),
    ] {
        if cycle(period, on, at) {
            held.push(what);
        }
    }
    binds::fake(&held);
    // (round and round: not into one wall for ever)
    g.yaw = toon_shared::wrap_angle(g.yaw + clock::frame_time() * 0.5);
}

/// (Testing, `--auto-play-br`) the battle royale played the same way every run: alive,
/// sprinting over the island with a jump now and then and a slow turn (fields, hills,
/// the shore); under the plane, steering one way and the other down to the ground; out
/// of it, watching (the next player every 10 s).
fn auto_play_br(g: &mut GameClient, t: f64) {
    use binds::Action as A;
    let cycle = |period: f64, on: f64| t.rem_euclid(period) < on;
    if !g.alive {
        let next = g.spectate.is_some() && cycle(10.0, 0.05);
        binds::fake(if next { &[A::Fire] } else { &[] });
        return;
    }
    let mut held = vec![A::Forward];
    if g.body.chute != toon_shared::physics::Chute::None {
        held.push(if cycle(8.0, 4.0) { A::Left } else { A::Right });
    } else {
        held.push(A::Sprint);
        if cycle(4.3, 0.1) {
            held.push(A::Jump);
        }
    }
    binds::fake(&held);
    // (a slow turn, one way then the other: not into one wall for ever)
    let turn = if cycle(40.0, 20.0) { 0.25 } else { -0.25 };
    g.yaw = toon_shared::wrap_angle(g.yaw + clock::frame_time() * turn);
}

fn main() {
    let args = parse_args();
    let _ = netclient::IMPAIR.set(args.net);
    let _ = mesh::CPU_BONES.set(args.cpu_bones);
    let _ = soldier::DRESS.set(args.dress);
    if args.fixed_clock {
        clock::fix();
    }
    let loaded = Settings::load();
    let vsync = loaded.vsync && !args.no_vsync;
    VSYNC_AT_START.store(vsync, std::sync::atomic::Ordering::Relaxed);
    let conf = window_conf(&args, vsync, loaded.fullscreen);
    macroquad::Window::from_config(conf, amain(args));
}

struct Backdrop {
    mesh: mesh::ToonMesh,
    sky: mesh::MeshBuilder,
    map: toon_shared::map::Map,
}

fn draw_backdrop(b: &Backdrop, mats: &mesh::Materials) {
    let t = clock::now() as f32 * 0.05;
    let c = b.map.center();
    let r = b.map.size().max_element() * 0.55;
    let pos = vec3(c.x + t.cos() * r, 16.0, c.y + t.sin() * r);
    let cam = Camera3D {
        position: pos,
        target: vec3(c.x, 0.0, c.y),
        up: Vec3::Y,
        fovy: 0.9,
        z_near: 0.1,
        z_far: 600.0,
        ..Default::default()
    };
    let fog = Color::from_rgba(b.map.fog[0], b.map.fog[1], b.map.fog[2], 255);
    clear_background(fog);
    set_camera(&cam);
    {
        let gl = mesh::quad_gl();
        gl.push_model_matrix(Mat4::from_translation(vec3(pos.x, 0.0, pos.z)));
    }
    mats.set_view(Vec3::ZERO, fog, 10_000.0, 20_000.0);
    gl_use_material(&mats.world);
    b.sky.draw();
    gl_use_default_material();
    {
        let gl = mesh::quad_gl();
        gl.pop_model_matrix();
    }
    mats.set_view(pos, fog, 70.0, 260.0);
    mats.draw_toon(&b.mesh);
    set_default_camera();
    draw_rectangle(
        0.0,
        0.0,
        screen_width(),
        screen_height(),
        Color::new(0.05, 0.06, 0.1, 0.35),
    );
}

/// What one frame read from the keyboard and the mouse.
struct FrameInput {
    dt: f32,
    /// Typed text (and pasted).
    chars: Vec<char>,
    backspace: bool,
    enter: bool,
    mx: f32,
    my: f32,
}

/// What a screen wants once its frame is drawn.
enum Flow {
    Stay,
    Go(Screen),
    Quit,
}

/// What the screens share from frame to frame.
struct App {
    args: Args,
    fonts: ui::Fonts,
    mats: mesh::Materials,
    settings: Settings,
    audio: audio::Audio,
    backdrop: Backdrop,
    menu: MenuState,
    server: Option<toon_server::ServerHandle>,
    focus: Option<u32>,
    grabbed: bool,
    fps: f32,
    /// A held Backspace keeps deleting (after a short pause, like any text box).
    backspace_next: f64,
    start: f64,
    auto_done: bool,
    auto_switch: bool,
    alive_at: Option<f64>,
    exec_once: Option<String>,
    low_res: Option<(RenderTarget, i32)>,
    reel_rt: Option<RenderTarget>,
    prev_mouse: Vec2,
    video_check: video_check::VideoCheck,
    window: WindowWatch,
}

/// Whether the window is minimised (macroquad tells it only as an event).
struct WindowWatch {
    events: usize,
    minimized: bool,
}

impl WindowWatch {
    fn new() -> WindowWatch {
        WindowWatch {
            events: utils::register_input_subscriber(),
            minimized: false,
        }
    }

    /// Once a frame: takes in what happened to the window since.
    fn update(&mut self) {
        let id = self.events;
        utils::repeat_all_miniquad_input(self, id);
    }
}

impl miniquad::EventHandler for WindowWatch {
    fn update(&mut self) {}
    fn draw(&mut self) {}
    fn window_minimized_event(&mut self) {
        self.minimized = true;
    }
    fn window_restored_event(&mut self) {
        self.minimized = false;
    }
}

/// The game's main loop: one frame of the current screen, then the frame is shown.
async fn amain(args: Args) {
    let frame_hitch = args.frame_hitch;
    let mut app = load(args).await;
    let mut screen = first_screen(&mut app);
    let mut frame_start = Instant::now();
    let mut hitched = Instant::now();
    let mut fps_window = (Instant::now(), 0u32);
    let mut worst_frame = 0.0f32;
    let mut fullscreen_now = app.settings.fullscreen;
    let mut profiling = app.args.profile.map(|secs| {
        let game = app.args.host || app.args.connect.is_some();
        profile::ProfileRun::new(
            secs,
            app.args.profile_out.clone(),
            app.args.profile_csv.clone(),
            game,
        )
    });
    let mut last_shown = Instant::now();
    loop {
        apply_settings(&mut app.settings, &app.audio, &mut fullscreen_now);
        let input = read_input(&mut app);

        if is_quit_requested() {
            if let Screen::Game(g) = &mut screen {
                g.disconnect();
            }
            app.settings.save();
            break;
        }

        // the main lobby's squad hears whether we are playing just now
        if let Some(p) = &app.menu.party {
            p.set_me(
                &app.settings.name,
                app.settings.skin,
                matches!(screen, Screen::Game(_)),
            );
        }
        app.window.update();
        if let Screen::Game(g) = &mut screen {
            // live play only (`video_check`): in the match on foot or in a vehicle, not the
            // plane, the lobby, a killcam, the results, a menu or the chat (the cursor is the
            // game's then), the window not minimised
            let live = g.alive
                && !g.br.as_ref().is_some_and(|b| b.in_plane)
                && g.killcam.is_none()
                && !g.summary_active()
                && app.grabbed
                && !app.window.minimized;
            let now = clock::now();
            let gold = Color::new(1.0, 0.85, 0.4, 1.0);
            if let Some(video_check::Verdict::Lowered(from, to)) =
                app.video_check
                    .frame(clock::frame_time(), live, now, &mut app.settings)
            {
                g.center_msg(
                    format!(
                        "{} «{}» · F10 — {} «{}»",
                        t("Графіку знижено:", "Graphics lowered:"),
                        to.name(),
                        t("повернути", "back to"),
                        from.name()
                    ),
                    video_check::REVERT_SECS,
                    gold,
                );
            }
            if is_key_pressed(KeyCode::F10) {
                if let Some(p) = app.video_check.revert(now, &mut app.settings) {
                    g.center_msg(
                        format!(
                            "{} «{}»",
                            t("Графіку повернено:", "Graphics back to:"),
                            p.name()
                        ),
                        3.0,
                        gold,
                    );
                }
            }
        }
        let flow = match &mut screen {
            Screen::Menu => {
                gpu_timer::begin("gpu: menu");
                let _p = toon_shared::prof::scope("menu");
                menu_frame(&mut app, &input).await
            }
            Screen::Connecting {
                net,
                address,
                since,
            } => connecting_frame(&mut app, &input, net, address, *since).await,
            Screen::Game(g) => game_frame(&mut app, &input, g).await,
        };
        let next = match flow {
            Flow::Stay => None,
            Flow::Go(s) => Some(s),
            Flow::Quit => break,
        };
        let start = app.start;
        let App { args, settings, .. } = &mut app;

        // screenshot for automated testing
        if let Some(path) = &args.shot {
            let in_killcam = match (&screen, args.shot_killcam) {
                (Screen::Game(g), Some(t)) => g.killcam.as_ref().is_some_and(|k| k.age >= t),
                _ => false,
            };
            if in_killcam || clock::now() - start > args.shot_after as f64 {
                let file = if args.shot_frames > 1 {
                    let (stem, ext) = path.rsplit_once('.').unwrap_or((path.as_str(), "png"));
                    format!("{stem}_{}.{ext}", args.shots_taken)
                } else {
                    path.clone()
                };
                get_screen_data().export_png(&file);
                println!("screenshot saved: {file}");
                args.shots_taken += 1;
                if args.shots_taken >= args.shot_frames {
                    if let Screen::Game(g) = &mut screen {
                        g.disconnect();
                    }
                    break;
                }
            }
        }

        if let Some(s) = next {
            screen = s;
        }
        let _ = Mode::Tdm;
        // FPS cap when vsync is off: wait until a full frame period has passed since the
        // previous frame began (this includes the time spent presenting it)
        // (not while measuring: the cap's wait is not work)
        if !VSYNC_AT_START.load(std::sync::atomic::Ordering::Relaxed)
            && settings.fps_limit > 0
            && profiling.is_none()
        {
            let target = std::time::Duration::from_secs_f64(1.0 / settings.fps_limit as f64);
            let elapsed = frame_start.elapsed();
            if elapsed < target {
                let left = target - elapsed;
                if left > std::time::Duration::from_micros(1500) {
                    std::thread::sleep(left - std::time::Duration::from_micros(1000));
                }
                while frame_start.elapsed() < target {
                    std::hint::spin_loop();
                }
            }
        }
        frame_start = Instant::now();
        next_frame().await;
        clock::frame_done();
        // (testing: a slow machine's hitch, once a second)
        if frame_hitch > 0.0 && hitched.elapsed().as_secs_f64() >= 1.0 {
            hitched = Instant::now();
            std::thread::sleep(std::time::Duration::from_secs_f64(frame_hitch / 1000.0));
        }
        if let Some(p) = &mut profiling {
            let present = frame_start.elapsed().as_secs_f64() * 1000.0;
            let frame = last_shown.elapsed().as_secs_f64() * 1000.0;
            let in_game = matches!(screen, Screen::Game(_));
            let net = || match &screen {
                Screen::Game(g) => Some(g.net_report()),
                _ => None,
            };
            // (a siege: its wave is what weighs, not the break before it)
            let waiting = match &screen {
                Screen::Game(g) => g.mode == Mode::Siege && !g.siege().is_some_and(|s| s.fighting),
                _ => false,
            };
            if p.frame(in_game, waiting, present, frame, settings, net) {
                if let Screen::Game(g) = &mut screen {
                    g.disconnect();
                }
                break;
            }
        }
        last_shown = Instant::now();
        if args.log_fps {
            fps_window.1 += 1;
            worst_frame = worst_frame.max(clock::frame_time());
            if fps_window.0.elapsed().as_secs_f32() >= 1.0 {
                // the worst frame shows hitches an average hides
                println!(
                    "fps {:.0}  worst frame {:.1} ms",
                    fps_window.1 as f32 / fps_window.0.elapsed().as_secs_f32(),
                    worst_frame * 1000.0
                );
                fps_window = (Instant::now(), 0);
                worst_frame = 0.0;
            }
        }
    }
    if let Some(mut s) = app.server.take() {
        s.shutdown();
    }
}

/// Fonts, materials, settings, sounds and the menu's backdrop.
async fn load(args: Args) -> App {
    let fonts = ui::Fonts::load();
    let mats = mesh::Materials::new();
    let mut settings = Settings::load();
    binds::use_binds(&settings.binds);
    // new actions found in old saved bindings: written back now (the word about them is
    // said once, in the first game)
    if binds::has_news() {
        settings.save();
    }
    match args.lang.as_deref() {
        Some("en") => settings.lang = toon_shared::lang::Lang::En,
        Some("uk") => settings.lang = toon_shared::lang::Lang::Uk,
        _ => {}
    }
    toon_shared::lang::set(settings.lang);
    if let Some(n) = &args.name {
        settings.name = n.clone();
    }
    if let Some(r) = args.render_scale {
        settings.render_scale = r;
    }
    // the first launch starts on High; the first match steps it down if this computer
    // cannot keep it smooth (`video_check`). Automated runs keep their settings.
    let automated = args.auto || args.shot.is_some() || args.profile.is_some();
    if settings.fresh && !automated {
        settings.apply_preset(settings::Preset::High);
    } else if !settings.video_checked && automated {
        settings.video_checked = true;
    }
    // (measurements: the preset for this run only; the saved settings stay as they are)
    if let Some(p) = args.video.as_deref().and_then(settings::Preset::parse) {
        settings.apply_preset(p);
        settings.read_only = true;
    }
    if !args.set.is_empty() {
        settings = settings.with_overrides(&args.set);
        settings.read_only = true;
    }
    // (measurements and screenshots do not count as playing)
    progress::READ_ONLY.store(
        settings.read_only || automated,
        std::sync::atomic::Ordering::Relaxed,
    );
    let audio = audio::Audio::load(settings.volume, !args.no_sound).await;
    let backdrop = {
        let map = toon_shared::maps::build(MapId::Market);
        let mut mesh = game::build_map_mesh(&map);
        let mut sky = game::build_sky(&map);
        mesh.freeze();
        sky.freeze();
        Backdrop { mesh, sky, map }
    };
    let menu = MenuState::new(!args.no_update);
    App {
        start: clock::now(),
        fonts,
        mats,
        settings,
        audio,
        backdrop,
        menu,
        server: None,
        focus: None,
        grabbed: false,
        fps: 60.0,
        backspace_next: 0.0,
        auto_done: false,
        auto_switch: false,
        alive_at: None,
        exec_once: args.exec.clone(),
        low_res: None,
        reel_rt: None,
        prev_mouse: Vec2::ZERO,
        video_check: video_check::VideoCheck::new(
            args.autoquality_threshold
                .unwrap_or(video_check::MIN_1PCT_LOW_FPS),
        ),
        window: WindowWatch::new(),
        args,
    }
}

/// Starts a server on this computer (with bots) for the menu's «Host» or --host.
/// A server of our own. `quick`: straight from the main lobby, with this mode — no
/// waiting for anybody, one arena after another.
fn host(
    settings: &Settings,
    args: &Args,
    quick: Option<&str>,
) -> Result<toon_server::ServerHandle, String> {
    let hs = &settings.host;
    let mut cfg = toon_server::config::ServerConfig::default();
    cfg.name = hs.name.clone();
    cfg.port = hs.port;
    cfg.bots = hs.bots;
    cfg.br.bots = hs.br_bots;
    cfg.br.max_players = hs.br_max_players;
    cfg.br.squad = args.squad.unwrap_or(hs.br_squad).clamp(1, 4);
    cfg.br.weather = args.weather.clone().unwrap_or(hs.br_weather.clone());
    cfg.bot_skill = hs.bot_skill;
    cfg.postmatch_time = hs.postmatch.clamp(5.0, 90.0);
    cfg.rcon_password = args.rcon.clone().unwrap_or(hs.rcon.clone());
    cfg.password = hs.password.clone();
    cfg.max_players = hs.max_players;
    cfg.min_players = 1;
    cfg.seed = args.seed;
    if let Some(n) = args.score_limit {
        cfg.tdm.score_limit = n.max(1);
    }
    // (the island and the battle royale only go together)
    let mut entry = toon_server::config::RotationEntry {
        map: args.map.clone().unwrap_or(hs.map.clone()),
        mode: match quick {
            Some(m) => m.to_string(),
            None => args.mode.clone().unwrap_or(hs.mode.clone()),
        },
    };
    let arenas: Vec<MapId> = MapId::ALL.into_iter().filter(|m| !m.is_br()).collect();
    if quick.is_some() {
        cfg.ready_check = false;
        cfg.bots = cfg.bots.max(8);
        cfg.max_players = cfg.max_players.max(cfg.bots + 2);
        // (another arena each time)
        let k = settings::unix_now() as usize % arenas.len();
        entry.map = arenas[k].short().into();
        if entry.mode == "br" {
            entry.map = MapId::Island.short().into();
        }
    }
    let (map, mode) = entry.resolve();
    let (map, mode) = (map.short().to_string(), mode.short().to_string());
    // --bots: for the mode we start with
    if let Some(n) = args.bots {
        if Mode::parse(&mode) == Some(Mode::Br) {
            cfg.br.bots = n;
            cfg.br.max_players = cfg.br.max_players.max(n);
        } else {
            cfg.bots = n;
            cfg.max_players = cfg.max_players.max(n);
        }
    }
    if Mode::parse(&mode) == Some(Mode::Br) {
        // a battle royale server plays round after round of it
        cfg.rotation = vec![toon_server::config::RotationEntry { map, mode }];
    } else if quick.is_some() || !matches!(mode.as_str(), "tdm" | "sab") {
        // the same mode over all the arenas, from this one on
        let first = arenas.iter().position(|m| m.short() == map).unwrap_or(0);
        cfg.rotation = (0..arenas.len())
            .map(|k| toon_server::config::RotationEntry {
                map: arenas[(first + k) % arenas.len()].short().into(),
                mode: mode.clone(),
            })
            .collect();
    } else {
        cfg.rotation.retain(|r| !(r.map == map && r.mode == mode));
        cfg.rotation
            .insert(0, toon_server::config::RotationEntry { map, mode });
    }
    if quick.is_none() {
        return toon_server::start(cfg, None);
    }
    // (our usual port taken, by another server on this computer say: any free one)
    toon_server::start(cfg.clone(), None).or_else(|_| {
        cfg.port = 0;
        toon_server::start(cfg, None)
    })
}

/// Where the game starts: hosting (--host), connecting (--connect) or the menu.
fn first_screen(app: &mut App) -> Screen {
    if app.args.host {
        match host(&app.settings, &app.args, None) {
            Ok(h) => {
                let port = h.port;
                app.server = Some(h);
                match NetClient::connect(
                    &format!("127.0.0.1:{port}"),
                    &app.settings.name,
                    &app.settings.host.password,
                ) {
                    Ok(net) => {
                        return Screen::Connecting {
                            net,
                            address: format!("127.0.0.1:{port}"),
                            since: Instant::now(),
                        };
                    }
                    Err(e) => app.menu.error = Some(e),
                }
            }
            Err(e) => app.menu.error = Some(e),
        }
    } else if let Some(addr) = &app.args.connect {
        match NetClient::connect(addr, &app.settings.name, &app.settings.password) {
            Ok(net) => {
                return Screen::Connecting {
                    net,
                    address: addr.clone(),
                    since: Instant::now(),
                };
            }
            Err(e) => app.menu.error = Some(e),
        }
    }
    Screen::Menu
}

/// Full screen, the volume and the language follow the settings at once.
fn apply_settings(settings: &mut Settings, audio: &audio::Audio, fullscreen_now: &mut bool) {
    // full screen / window switches at once (F11 too)
    if is_key_pressed(KeyCode::F11) {
        settings.fullscreen = !settings.fullscreen;
        settings.save();
    }
    if settings.fullscreen != *fullscreen_now {
        *fullscreen_now = settings.fullscreen;
        set_fullscreen(*fullscreen_now);
    }
    // the volume slider works at once, in the menu and in a game
    if (audio.volume() - settings.volume).abs() > 1e-4 {
        audio.set_volume(settings.volume);
    }
    // the chosen language for everything this frame draws and says
    toon_shared::lang::set(settings.lang);
}

/// The frame's time step (and the FPS shown), typed text, Backspace, Enter, the mouse.
fn read_input(app: &mut App) -> FrameInput {
    let dt = clock::frame_time().min(0.1);
    app.fps = app.fps * 0.95 + (1.0 / dt.max(1e-4)) * 0.05;
    // typed text, and Ctrl+V (Cmd+V, Shift+Insert) pastes the clipboard. With Ctrl
    // held, the letters are shortcuts, not text (but AltGr, which is Ctrl+Alt on
    // Windows, still types)
    // (held, or pressed this very frame: a quick shortcut can go down and up between
    // two frames)
    let held = |k: KeyCode| is_key_down(k) || is_key_pressed(k);
    let ctrl = held(KeyCode::LeftControl)
        || held(KeyCode::RightControl)
        || held(KeyCode::LeftSuper)
        || held(KeyCode::RightSuper);
    let alt = held(KeyCode::LeftAlt) || held(KeyCode::RightAlt);
    let shift = held(KeyCode::LeftShift) || held(KeyCode::RightShift);
    let mut chars = Vec::new();
    while let Some(c) = get_char_pressed() {
        if !(ctrl && !alt) {
            chars.push(c);
        }
    }
    if (ctrl && !alt && is_key_pressed(KeyCode::V)) || (shift && is_key_pressed(KeyCode::Insert)) {
        if let Some(clip) = miniquad::window::clipboard_get() {
            chars.extend(
                clip.chars()
                    .map(|c| if c.is_whitespace() { ' ' } else { c })
                    .filter(|c| !c.is_control())
                    .take(200),
            );
        }
    }
    let now_t = clock::now();
    let backspace = if is_key_pressed(KeyCode::Backspace) {
        app.backspace_next = now_t + 0.45;
        true
    } else if is_key_down(KeyCode::Backspace) && now_t >= app.backspace_next {
        app.backspace_next = now_t + 0.035;
        true
    } else {
        false
    };
    let enter = is_key_pressed(KeyCode::Enter) || is_key_pressed(KeyCode::KpEnter);
    let (mx, my) = mouse_position();
    FrameInput {
        dt,
        chars,
        backspace,
        enter,
        mx,
        my,
    }
}

/// The main menu (and its lobby).
async fn menu_frame(app: &mut App, input: &FrameInput) -> Flow {
    let App {
        args,
        fonts,
        mats,
        settings,
        backdrop,
        menu,
        server,
        focus,
        grabbed,
        audio,
        ..
    } = app;
    let FrameInput {
        ref chars,
        backspace,
        enter,
        mx,
        my,
        ..
    } = *input;
    let mut next: Option<Screen> = None;
    if args.model_gallery {
        render::draw_model_gallery(mats);
        return Flow::Stay;
    }
    {
        if *grabbed {
            set_cursor_grab(false);
            show_mouse(true);
            *grabbed = false;
        }
        {
            let _p = toon_shared::prof::scope("  menu: backdrop");
            draw_backdrop(backdrop, mats);
        }
        if menu.page == menu::Page::Lobby {
            let _p = toon_shared::prof::scope("  menu: lobby podiums");
            let now = clock::now() as f32;
            let before = std::mem::replace(&mut menu.stood, now);
            // (only our own is heard, and nothing that went by while we were elsewhere)
            if now - before < 0.5 && soldier::Act::crackles(settings.skin, before, now) {
                audio.play(audio::Sfx::Zap, 0.5);
            }
            render::draw_lobby_scene(
                mats,
                &lobby::cast(menu, settings),
                now,
                menu.turn,
                menu.zoom,
                lobby::mode(menu, settings) == "siege",
            );
        }
        let mut ui = ui::Ui {
            fonts,
            mouse: vec2(mx, my),
            clicked: is_mouse_button_pressed(MouseButton::Left),
            down: is_mouse_button_down(MouseButton::Left),
            focus,
            chars,
            backspace,
            enter,
            hot: false,
        };
        let running = server.as_ref().filter(|s| s.is_running()).map(|s| s.port);
        let action = {
            let _p = toon_shared::prof::scope("  menu: pages");
            menu::draw_menu(&mut ui, menu, settings, running)
        };
        match action {
            Some(MenuAction::Matched { address }) => {
                menu.error = None;
                netclient::MATCHED.store(true, std::sync::atomic::Ordering::Relaxed);
                settings.save();
                match NetClient::connect(&address, &settings.name, "") {
                    Ok(net) => {
                        next = Some(Screen::Connecting {
                            net,
                            address,
                            since: Instant::now(),
                        })
                    }
                    Err(e) => menu.error = Some(e),
                }
            }
            Some(MenuAction::Connect { address }) => {
                menu.error = None;
                settings.save();
                // (by hand: on our own)
                netclient::PARTY_TAG.store(0, std::sync::atomic::Ordering::Relaxed);
                netclient::MATCHED.store(false, std::sync::atomic::Ordering::Relaxed);
                netclient::QUICK.store(false, std::sync::atomic::Ordering::Relaxed);
                match NetClient::connect(&address, &settings.name, &settings.password) {
                    Ok(net) => {
                        next = Some(Screen::Connecting {
                            net,
                            address,
                            since: Instant::now(),
                        })
                    }
                    Err(e) => menu.error = Some(e),
                }
            }
            Some(start @ (MenuAction::Host | MenuAction::Quick(_))) => {
                let quick = match &start {
                    MenuAction::Quick(m) => Some(m.as_str()),
                    _ => None,
                };
                netclient::QUICK.store(quick.is_some(), std::sync::atomic::Ordering::Relaxed);
                menu.error = None;
                settings.save();
                netclient::PARTY_TAG.store(0, std::sync::atomic::Ordering::Relaxed);
                netclient::MATCHED.store(false, std::sync::atomic::Ordering::Relaxed);
                if let Some(mut s) = server.take() {
                    s.shutdown();
                }
                match host(settings, args, quick) {
                    Ok(h) => {
                        let port = h.port;
                        // back from the game, the main page shows the server's status
                        menu.page = menu::Page::Main;
                        menu.host_info = Some(
                            (if h.http_port.is_some() {
                                tr!(
                                    "адмінка: http://localhost:{port}/admin",
                                    "admin: http://localhost:{port}/admin"
                                )
                            } else {
                                String::new()
                            })
                            .to_string(),
                        );
                        *server = Some(h);
                        let addr = format!("127.0.0.1:{port}");
                        match NetClient::connect(&addr, &settings.name, &settings.host.password) {
                            Ok(net) => {
                                next = Some(Screen::Connecting {
                                    net,
                                    address: addr,
                                    since: Instant::now(),
                                })
                            }
                            Err(e) => menu.error = Some(e),
                        }
                    }
                    Err(e) => menu.error = Some(e),
                }
            }
            Some(MenuAction::StopServer) => {
                if let Some(mut s) = server.take() {
                    s.shutdown();
                }
                menu.host_info = None;
            }
            Some(MenuAction::Quit) => {
                settings.save();
                return Flow::Quit;
            }
            None => {}
        }
    }
    next.map_or(Flow::Stay, Flow::Go)
}

/// Waiting for the server's welcome.
async fn connecting_frame(
    app: &mut App,
    input: &FrameInput,
    net: &mut NetClient,
    address: &str,
    since: Instant,
) -> Flow {
    let App {
        args,
        fonts,
        mats,
        settings,
        backdrop,
        menu,
        focus,
        ..
    } = app;
    let FrameInput { mx, my, .. } = *input;
    let mut next: Option<Screen> = None;
    draw_backdrop(backdrop, mats);
    let ui = ui::Ui {
        fonts,
        mouse: vec2(mx, my),
        clicked: false,
        down: false,
        focus,
        chars: &[],
        backspace: false,
        enter: false,
        hot: false,
    };
    let dots = ".".repeat(((clock::now() * 3.0) as usize) % 4);
    ui.centered(
        &tr!(
            "Під'єднання до {address}{dots}",
            "Connecting to {address}{dots}"
        ),
        screen_width() / 2.0,
        screen_height() / 2.0,
        28,
        ui::ACCENT,
    );
    ui.centered(
        t("Esc — скасувати", "Esc — cancel"),
        screen_width() / 2.0,
        screen_height() / 2.0 + 36.0,
        16,
        ui::MUTED,
    );
    net.maybe_flush(0.1);
    let msgs = net.poll();
    let mut welcome = None;
    let mut rest = Vec::new();
    for m in msgs {
        match m {
            S2C::Welcome {
                id,
                server_name,
                motd,
                map,
                mode,
                settings: gs,
                nonce,
            } if welcome.is_none() => {
                welcome = Some(Welcome {
                    nonce,
                    id,
                    server_name,
                    motd,
                    map,
                    mode,
                    settings: gs,
                });
            }
            S2C::Reject(r) => {
                menu.error = Some(r);
                next = Some(Screen::Menu);
            }
            other => rest.push(other),
        }
    }
    if let Some(w) = welcome {
        settings.remember_server(address);
        settings.save();
        let net = std::mem::replace(
            net,
            NetClient::connect("127.0.0.1:1", "", "").expect("dummy socket"),
        );
        let mut g = GameClient::new(net, w, settings, rest);
        if let Some((y, p)) = args.look {
            g.yaw = y;
            g.pitch = p;
        }
        if let Some(p) = args.spec_pos {
            g.spec_pos = p;
        }
        next = Some(Screen::Game(Box::new(g)));
    } else if since.elapsed().as_secs_f32() > 8.0 {
        menu.error = Some(tr!(
            "Сервер {address} не відповідає. Перевір адресу і чи відкрито UDP-порт.",
            "Server {address} does not answer. Check the address and that the UDP port is open."
        ));
        next = Some(Screen::Menu);
    } else if is_key_pressed(KeyCode::Escape) {
        next = Some(Screen::Menu);
    }
    next.map_or(Flow::Stay, Flow::Go)
}

/// A frame of the game: keys, the mouse, the test automation, the update, the world
/// and the HUD.
async fn game_frame(app: &mut App, input: &FrameInput, g: &mut GameClient) -> Flow {
    use toon_shared::prof::scope;
    let chars_for_ui = {
        let _p = scope("input");
        let c = game_keys(g, input, &mut app.settings);
        grab_mouse(app, g);
        automate(app, g);
        c
    };
    {
        let _p = scope("update");
        g.update(input.dt, &app.settings, Some(&app.audio));
    }
    let (view, tags) = render_game(app, g);
    gpu_timer::begin("gpu: hud");
    let _p = scope("hud");
    draw_game_hud(app, input, g, &chars_for_ui, &view, &tags)
}

/// Keys that go to the chat or move between pages; returns the text for the page's
/// text boxes.
fn game_keys(g: &mut GameClient, input: &FrameInput, settings: &mut Settings) -> Vec<char> {
    let FrameInput {
        ref chars,
        backspace,
        enter,
        ..
    } = *input;
    // ---- keyboard routing
    let mut chars_for_ui: Vec<char> = Vec::new();
    // (the chat open, every key of this frame is its own: see `keys`)
    let was_open = g.chat_input.is_some();
    let chat = keys::chat(
        &mut g.chat_input,
        &keys::ChatKeys {
            chars: chars.clone(),
            backspace,
            enter,
            escape: is_key_pressed(KeyCode::Escape),
        },
    );
    g.chat_took_keys = chat.took_keys();
    let had = g.chat_took_keys;
    if let keys::Chat::Sent(t, team) = chat {
        g.send_chat(t, team);
    } else if g.chat_took_keys {
        // (typing, or put away with Esc: no other key acts this frame)
    } else if g.overlay == Overlay::None {
        use binds::Action;
        if binds::pressed(Action::ChatAll) {
            g.chat_input = Some((String::new(), false));
        } else if binds::pressed(Action::ChatTeam) {
            g.chat_input = Some((String::new(), true));
        } else if is_key_pressed(KeyCode::Escape) && g.big_map {
            g.big_map = false;
        } else if is_key_pressed(KeyCode::Escape) {
            // Esc first skips a killcam (like a click), then opens the pause menu
            if !g.skip_killcam() {
                g.overlay = Overlay::Pause;
            }
        } else if binds::pressed(Action::Class) && g.team.is_playing() {
            if g.mode == Mode::Br {
                // no classes in the battle royale: the key opens the map
                g.big_map = !g.big_map;
            } else {
                g.overlay = Overlay::Class;
            }
        }
    } else {
        chars_for_ui = chars.clone();
        // (while the Controls page waits for a key, Esc only cancels that)
        if is_key_pressed(KeyCode::Escape) && !binds::capturing() {
            g.pick = None;
            g.pick_col = None;
            g.overlay = match g.overlay {
                Overlay::Settings | Overlay::Leaders => Overlay::Pause,
                Overlay::Achievements => Overlay::Leaders,
                Overlay::Video => {
                    settings.save();
                    Overlay::Settings
                }
                Overlay::Controls => {
                    g.binds_editor.close();
                    Overlay::Settings
                }
                // before a class is chosen, Esc must still lead somewhere: the
                // pause menu (settings, disconnect) instead of doing nothing
                Overlay::Team | Overlay::Class if !g.has_class => Overlay::Pause,
                Overlay::Pause => g.after_pause(),
                _ => Overlay::None,
            };
        }
    }
    // the frame the chat sent, put away or opened is the chat's alone (the last letter
    // and Enter come together on a slow computer); keys still held stay its own
    let opened = !was_open && g.chat_input.is_some();
    g.chat_took_keys = !keys::game_gets_keys(&keys::Chat::had(had), opened);
    binds::frame_keys(g.chat_took_keys);
    chars_for_ui
}

/// The cursor is held by the game while nothing else wants it; the mouse turns the view.
fn grab_mouse(app: &mut App, g: &mut GameClient) {
    let App {
        settings,
        grabbed,
        prev_mouse,
        ..
    } = app;
    // ---- cursor grab
    // (the big map wants the cursor too: a click puts a marker on it)
    // (the results screen too: its buttons)
    let want_grab =
        g.overlay == Overlay::None && g.chat_input.is_none() && !g.big_map && !g.summary_active();
    if want_grab != *grabbed {
        set_cursor_grab(want_grab);
        show_mouse(!want_grab);
        *grabbed = want_grab;
    }
    let md = mouse_delta_position();
    let pixel = vec2(-md.x * screen_width() * 0.5, -md.y * screen_height() * 0.5);
    let pixel = if *grabbed {
        pixel.clamp(Vec2::splat(-400.0), Vec2::splat(400.0))
    } else {
        Vec2::ZERO
    };
    // a mouse reporting at 125-1000 Hz and frames drawn at another rate give
    // some frames no movement and others a double step; averaging two frames
    // evens that out without changing how far the view turns
    g.mouse_delta = if settings.mouse_smoothing {
        (pixel + *prev_mouse) * 0.5
    } else {
        pixel
    };
    *prev_mouse = pixel;
}

/// Screenshots and smoke tests: joining, the gun, holding the trigger or the sights,
/// where to look, admin commands, pages to open.
fn automate(app: &mut App, g: &mut GameClient) {
    let App {
        args,
        settings,
        start,
        auto_done,
        auto_switch,
        alive_at,
        exec_once,
        ..
    } = app;
    let start = *start;
    // ---- test automation (screenshots / smoke tests)
    if args.auto && !*auto_done && clock::now() - start > 1.0 {
        let team = match args.team.as_deref() {
            Some("axis") => Some(Team::Axis),
            Some("allies") => Some(Team::Allies),
            Some("spec") => Some(Team::Spectator),
            _ => None,
        };
        g.join_team(team);
        let classes = settings.classes();
        let c = args.class.unwrap_or(0).min(classes.len() - 1);
        let mut l = classes[c].1;
        let gun = args
            .gun
            .as_deref()
            .and_then(|k| toon_shared::weapons::WeaponId::all().find(|w| w.key() == k));
        if let Some(w) = gun {
            if w.def().class.is_sidearm() {
                l.secondary = w;
                *auto_switch = true;
            } else {
                l.primary = w;
            }
        }
        g.net.send(C2S::SetLoadout(l));
        g.has_class = true;
        g.overlay = Overlay::None;
        // (screenshots and smoke tests do not wait for a click on «Ready»)
        g.net.send(C2S::Ready(true));
        *auto_done = true;
    }

    // (a sidearm asked for by --gun: take it in hand once alive)
    if *auto_switch && g.alive && clock::now() - start > 4.0 {
        g.switch_to(1);
        *auto_switch = false;
    }
    let held = clock::now() - start;
    let playing = g.state == toon_shared::protocol::MatchState::Playing
        || args.auto_play_br && g.state == toon_shared::protocol::MatchState::Warmup;
    if g.alive && !g.is_protected() && playing && alive_at.is_none() {
        *alive_at = Some(clock::now());
    }
    // (a tap: drawn for a second, from a while after spawning)
    let since_alive = alive_at.map_or(0.0, |a| clock::now() - a);
    g.hold_ads = args.ads && g.alive && held > 5.0;
    g.hold_fire = g.alive
        && (args.hold_fire && held > 5.0
            || args.tap_fire && alive_at.is_some() && (0.3..1.5).contains(&since_alive));
    if let Some(m) = args.lock_range {
        g.range_lock = Some((m, g.now));
    }
    if args.auto_play_br {
        auto_play_br(g, held);
    } else if args.auto_play {
        auto_play(g, since_alive);
    } else if args.open_scoreboard {
        binds::fake(&[binds::Action::Scoreboard]);
    }
    if let Some(p) = args.pitch.filter(|_| g.alive) {
        g.pitch = p;
    }
    if let Some(p) = args.spec_at.filter(|_| !g.alive) {
        g.spec_pos = p;
    }
    if let Some(at) = args.look_at {
        let d = (at - g.camera().0).normalize_or_zero();
        g.yaw = toon_shared::yaw_of(d);
        g.pitch = d.y.clamp(-1.0, 1.0).asin();
    }
    if (g.alive || args.spec_at.is_some()) && clock::now() - start > 6.0 {
        if let Some(cmd) = exec_once.take() {
            g.rcon_pass = args.rcon.clone().unwrap_or_default();
            for c in cmd.split(';').map(str::trim).filter(|c| !c.is_empty()) {
                g.send_chat(format!("/rcon {c}"), false);
            }
        }
    }
    if args.open_loadout && g.alive && clock::now() - start > 5.0 {
        g.overlay = Overlay::Class;
    }
    if args.open_controls && g.alive && clock::now() - start > 5.0 {
        g.overlay = Overlay::Controls;
    }
    if args.open_inventory && clock::now() - start > 4.0 {
        // (out of the plane first: the inventory is for the living)
        if !g.alive {
            g.net.send(C2S::BrJump);
        } else if g.br.is_some() {
            g.overlay = Overlay::Inventory;
        }
    }
    if args.open_map && g.br.is_some() && clock::now() - start > 4.0 {
        g.big_map = true;
    }
    if args.br_jump && !g.alive && g.br.as_ref().is_some_and(|b| b.in_plane) {
        g.net.send(C2S::BrJump);
    }
    if args.open_menu && clock::now() - start > 5.0 {
        g.overlay = Overlay::Pause;
    }
}

/// The world (into its own render target), or the results screen's reel; then the
/// battle royale lobby's podiums.
fn render_game(app: &mut App, g: &mut GameClient) -> (render::View, Vec<render::NameTag>) {
    let App {
        mats,
        settings,
        low_res,
        reel_rt,
        ..
    } = app;
    // the 3D world goes into its own target: a 32-bit depth buffer whatever the
    // window got from the system (16 bits on some setups make far walls
    // flicker and stripe), optional smoothing, and a lower resolution for weak
    // GPUs
    let scale = settings.render_scale.clamp(0.4, 1.0);
    let (tw, th) = (
        (screen_width() * scale).max(64.0) as u32,
        (screen_height() * scale).max(64.0) as u32,
    );
    let samples = settings.msaa.max(1) as i32;
    if low_res
        .as_ref()
        .map(|(t, s): &(RenderTarget, i32)| {
            (t.texture.width() as u32, t.texture.height() as u32, *s) != (tw, th, samples)
        })
        .unwrap_or(true)
    {
        let rt = render_target_ex(
            tw,
            th,
            RenderTargetParams {
                sample_count: samples,
                depth: true,
            },
        );
        rt.texture.set_filter(if scale < 0.99 {
            FilterMode::Linear
        } else {
            FilterMode::Nearest
        });
        *low_res = Some((rt, samples));
    }
    // between matches the world is seen only in the results screen's window,
    // through the eyes of whoever made the moment
    g.hide_bot_stats = settings.hide_bot_stats;
    // (the inventory's order of cells, as the player left it)
    if std::mem::take(&mut g.inv_ui.order_changed) {
        settings.bag_order = g.inv_ui.order.clone();
        settings.save();
    }
    let summary = g.summary_active();
    let (view, tags) = if summary {
        let (rw, rh) = summary::reel_size();
        if reel_rt.as_ref().is_none_or(|t: &RenderTarget| {
            (t.texture.width() as u32, t.texture.height() as u32) != (rw, rh)
        }) {
            let rt = render_target_ex(
                rw,
                rh,
                RenderTargetParams {
                    sample_count: 1,
                    depth: true,
                },
            );
            rt.texture.set_filter(FilterMode::Linear);
            *reel_rt = Some(rt);
        }
        let rt = reel_rt.clone();
        let view = render::make_view(g, settings, rt.clone());
        let tags = if g.killcam.is_some() {
            let tags = render::render_world(g, mats, settings, &view);
            render::render_viewmodel(g, mats, settings, rt.clone());
            tags
        } else {
            Vec::new()
        };
        set_default_camera();
        clear_background(Color::new(0.06, 0.07, 0.11, 1.0));
        g.reel_texture = rt.as_ref().map(|t| t.texture.clone());
        // a still of each moment, at its moment, for the small windows
        if let (Some(k), Some(t)) = (&g.killcam, &rt) {
            let n = g.highlights.clips.len();
            if n > 0 && k.pt >= k.t_kill {
                let clip = &mut g.highlights.clips[g.reel % n];
                if clip.thumb.is_none() {
                    clip.thumb = Some(Texture2D::from_image(&t.texture.get_texture_data()));
                }
            }
        }
        (view, tags)
    } else {
        g.reel_texture = None;
        let target = low_res.as_ref().map(|l| l.0.clone());
        let view = render::make_view(g, settings, target.clone());
        let tags = {
            gpu_timer::begin("gpu: world (and shadows)");
            let _p = toon_shared::prof::scope("world");
            render::render_world(g, mats, settings, &view)
        };
        {
            gpu_timer::begin("gpu: viewmodel");
            let _p = toon_shared::prof::scope("viewmodel");
            render::render_viewmodel(g, mats, settings, target.clone());
        }
        set_default_camera();
        gpu_timer::begin("gpu: screen pass (MSAA resolve, grade, FXAA, bloom)");
        let _post = toon_shared::prof::scope("screen pass (grade, FXAA, bloom)");
        if let Some(rt) = &target {
            clear_background(BLACK);
            if settings.color_grade || settings.fxaa || settings.bloom {
                // evenings are warmer, rain and fog flatter
                use toon_shared::weather::Weather;
                let grade = if !settings.color_grade {
                    vec4(0.0, 1.0, 0.0, 0.0)
                } else {
                    match g.weather {
                        Weather::Clear => vec4(0.3, 1.14, 0.5, 0.03),
                        Weather::Evening => vec4(0.35, 1.18, 0.6, 0.05),
                        Weather::Overcast => vec4(0.22, 1.04, 0.5, 0.01),
                        Weather::Rain => vec4(0.25, 0.96, 0.7, -0.01),
                        Weather::Fog => vec4(0.15, 0.94, 0.45, 0.0),
                        Weather::Night => vec4(0.3, 0.9, 0.9, -0.03),
                    }
                };
                mats.post.set_uniform("Grade", grade);
                mats.post.set_uniform(
                    "Fx",
                    vec4(
                        1.0 / rt.texture.width(),
                        1.0 / rt.texture.height(),
                        settings.fxaa as u8 as f32,
                        if settings.bloom { 1.0 } else { 0.0 },
                    ),
                );
                gl_use_material(&mats.post);
            }
            draw_texture_ex(
                &rt.texture,
                0.0,
                0.0,
                WHITE,
                DrawTextureParams {
                    dest_size: Some(vec2(screen_width(), screen_height())),
                    flip_y: true,
                    ..Default::default()
                },
            );
            gl_use_default_material();
        }
        (view, tags)
    };
    (view, tags)
}

/// The HUD and the pages over the game; leaving goes back to the menu.
fn draw_game_hud(
    app: &mut App,
    input: &FrameInput,
    g: &mut GameClient,
    chars_for_ui: &[char],
    view: &render::View,
    tags: &[render::NameTag],
) -> Flow {
    let hosting = app.server.is_some();
    let App {
        args,
        fonts,
        mats,
        settings,
        menu,
        focus,
        fps,
        ..
    } = app;
    let fps = *fps;
    if !hosting {
        remember_match(settings, g);
    }
    let FrameInput {
        backspace,
        enter,
        mx,
        my,
        ..
    } = *input;
    let mut next: Option<Screen> = None;
    let mut ui = ui::Ui {
        fonts,
        mouse: vec2(mx, my),
        clicked: is_mouse_button_pressed(MouseButton::Left),
        down: is_mouse_button_down(MouseButton::Left),
        focus,
        chars: chars_for_ui,
        backspace,
        enter,
        hot: false,
    };
    g.skin_preview = None;
    // (--no-hud: clean pictures of the world once the game is on)
    let action = if args.no_hud && (g.alive || args.spec_at.is_some()) {
        None
    } else {
        g.draw_hud(&mut ui, view, tags, settings, fps)
    };
    if let Some(rect) = g.skin_preview {
        render::draw_skin_preview(mats, settings.skin, rect, clock::now() as f32);
    }
    if let Some((rect, team, weapon, skin)) = g.mvp_preview.filter(|_| g.summary_active()) {
        render::draw_mvp(mats, (skin, team, weapon), rect, clock::now() as f32);
    }
    if let Some(a @ (hud::HudAction::Leave | hud::HudAction::PlayAgain)) = action {
        forget_match(settings);
        g.disconnect();
        menu.page = menu::Page::Lobby;
        menu.play_again = a == hud::HudAction::PlayAgain;
        next = Some(Screen::Menu);
    }
    if let Some(why) = g.leave.take() {
        forget_match(settings);
        match why {
            game::Leave::Refused(text) => menu.error = Some(text),
            game::Leave::Bye(bye) => {
                menu.error = None;
                menu.parting = Some(menu::Parting {
                    bye,
                    addr: g.net.server.to_string(),
                });
            }
        }
        menu.page = menu::Page::Lobby;
        next = Some(Screen::Menu);
    }
    next.map_or(Flow::Stay, Flow::Go)
}

/// While we are in a match (on somebody else's server: our own goes down with the game),
/// every 10 s: where, and how long the server would keep our place if the game closed.
fn remember_match(settings: &mut Settings, g: &GameClient) {
    let now = settings::unix_now();
    if g.net_lost() || settings.read_only {
        return;
    }
    let hold = g.give_up_after() - game::NET_GIVE_UP;
    let m = (hold > 0.0).then(|| settings::LastMatch {
        addr: g.net.server.to_string(),
        seen: now,
        hold,
    });
    let stale = match (&settings.last_match, &m) {
        (Some(a), Some(b)) => a.addr != b.addr || a.hold != b.hold || now >= a.seen + 10,
        (a, b) => a.is_some() != b.is_some(),
    };
    if stale {
        settings.last_match = m;
        settings.save();
    }
}

/// We left the match (or it would not have us): nothing to go back to.
fn forget_match(settings: &mut Settings) {
    if settings.last_match.take().is_some() {
        settings.save();
    }
}
