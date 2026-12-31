//! The command line: what to connect to or host, and the switches for screenshots and
//! smoke tests.

use macroquad::prelude::{vec3, Vec3};

#[derive(Default, Clone)]
pub(crate) struct Args {
    /// Battle royale weather for a hosted game ("rain", "fog", …).
    pub(crate) weather: Option<String>,
    pub(crate) connect: Option<String>,
    pub(crate) name: Option<String>,
    pub(crate) host: bool,
    pub(crate) no_sound: bool,
    pub(crate) shot: Option<String>,
    pub(crate) shot_after: f32,
    /// (`--screenshot-frames N`) that many frames in a row, `NAME_0.png`…: what shows in
    /// one frame and not the next.
    pub(crate) shot_frames: u32,
    /// (the frames taken so far)
    pub(crate) shots_taken: u32,
    /// Take the screenshot this many seconds into the first killcam instead.
    pub(crate) shot_killcam: Option<f32>,
    pub(crate) score_limit: Option<i32>,
    pub(crate) model_gallery: bool,
    pub(crate) auto: bool,
    pub(crate) class: Option<usize>,
    /// (smoke tests) this gun instead of the class's (a sidearm also goes into the hand)
    pub(crate) gun: Option<String>,
    /// (smoke tests) leave the loadout screen open
    pub(crate) open_loadout: bool,
    /// (smoke tests) the Controls page open
    pub(crate) open_controls: bool,
    /// (screenshots) the battle royale inventory open
    pub(crate) open_inventory: bool,
    /// (Testing) the battle royale's big map open.
    pub(crate) open_map: bool,
    /// (screenshots) the Esc menu open
    pub(crate) open_menu: bool,
    /// (measurements) out of the battle royale's plane as soon as it flies
    pub(crate) br_jump: bool,
    /// (screenshots) every frame lasts exactly 1/30 s, so that runs come out the same
    pub(crate) fixed_clock: bool,
    /// (screenshots, tests) the hosted server's dice seed
    pub(crate) seed: Option<u64>,
    /// (Measurements) after a 5 s warm-up, measure this many seconds, write the report
    /// (`profile_out`) and quit.
    pub(crate) profile: Option<f32>,
    pub(crate) profile_out: Option<String>,
    /// (Measurements) every frame's numbers too, as CSV
    pub(crate) profile_csv: Option<String>,
    /// (Testing) the first match's video check steps down below this 1% low instead of
    /// 45 FPS (`--autoquality-threshold 500`: any computer steps down, to see it happen).
    pub(crate) autoquality_threshold: Option<f32>,
    /// (Measurements) a video preset for this run only: low, medium, high, ultra.
    pub(crate) video: Option<String>,
    /// (Measurements) single settings on top of the preset, `key=value` (as in
    /// settings.json: `msaa=0`, `shadow_quality=1`, `render_scale=0.8`)
    pub(crate) set: Vec<(String, String)>,
    /// (smoke tests) hold the trigger down once alive
    pub(crate) hold_fire: bool,
    /// (smoke tests) hold the trigger for a second, then let go (a bow's shot)
    pub(crate) tap_fire: bool,
    /// (smoke tests) aim down the sights once alive
    pub(crate) ads: bool,
    /// (smoke tests) keep looking this far up (radians; negative: down)
    pub(crate) pitch: Option<f32>,
    /// (screenshots) no HUD over the world
    pub(crate) no_hud: bool,
    /// (Testing) the network made bad on purpose, both ways: `--net-lag MS`,
    /// `--net-jitter MS`, `--net-loss PERCENT`, `--net-seed N`
    pub(crate) net: toon_shared::netsim::Impair,
    /// (Testing) once alive, play by itself: run, crouch, aim, shoot, tap the use key
    pub(crate) auto_play: bool,
    /// (`--auto-play-br`) the battle royale's way instead: sprinting over the island
    /// (in the warm-up too), steering down from the plane, watching once out.
    pub(crate) auto_play_br: bool,
    /// (Testing) once a second one frame takes this much longer (ms): a slow machine's
    /// hitches, to see they are not taken for the network's.
    pub(crate) frame_hitch: f64,
    /// (screenshots) hold the scoreboard key
    pub(crate) open_scoreboard: bool,
    /// (screenshots) the scope's holdover keeps this range, as if an enemy's (metres)
    pub(crate) lock_range: Option<f32>,
    /// (smoke tests) an admin command sent once alive (needs --rcon)
    pub(crate) exec: Option<String>,
    /// (smoke tests) keep looking at this point
    pub(crate) look_at: Option<Vec3>,
    /// (smoke tests) a spectator's camera here
    pub(crate) spec_at: Option<Vec3>,
    pub(crate) team: Option<String>,
    pub(crate) map: Option<String>,
    pub(crate) mode: Option<String>,
    pub(crate) bots: Option<usize>,
    /// (Hosting) the battle royale's squad size, 1..4 (bots fill our squad).
    pub(crate) squad: Option<u8>,
    pub(crate) look: Option<(f32, f32)>,
    pub(crate) spec_pos: Option<Vec3>,
    pub(crate) render_scale: Option<f32>,
    pub(crate) rcon: Option<String>,
    pub(crate) no_vsync: bool,
    /// (`--bones cpu`) characters with bodies of their own are bent by the processor, not
    /// the graphics card.
    pub(crate) cpu_bones: bool,
    /// (Measuring, `--dress N`) everybody with a body of their own is shown as character N.
    pub(crate) dress: Option<u8>,
    /// Do not look for game updates.
    pub(crate) no_update: bool,
    /// Language for this run (also saved): "uk" or "en".
    pub(crate) lang: Option<String>,
    pub(crate) log_fps: bool,
    pub(crate) width: i32,
    pub(crate) height: i32,
}

pub(crate) fn parse_args() -> Args {
    parse(std::env::args().skip(1).collect())
}

/// The switches in `v` (without the program's name).
fn parse(v: Vec<String>) -> Args {
    let mut a = Args {
        shot_after: 6.0,
        shot_frames: 1,
        shots_taken: 0,
        width: 1280,
        height: 720,
        ..Default::default()
    };
    let mut i = 0;
    while i < v.len() {
        let next = v.get(i + 1).cloned();
        match v[i].as_str() {
            "--connect" => {
                a.connect = next;
                i += 1;
            }
            "--name" => {
                a.name = next;
                i += 1;
            }
            "--host" => a.host = true,
            "--no-vsync" => a.no_vsync = true,
            "--bones" => {
                a.cpu_bones = next.as_deref() == Some("cpu");
                i += 1;
            }
            "--dress" => {
                a.dress = next.and_then(|s| s.parse().ok());
                i += 1;
            }
            "--no-update" => a.no_update = true,
            "--lang" => {
                a.lang = next;
                i += 1;
            }
            "--log-fps" => a.log_fps = true,
            "--no-sound" | "--mute" => a.no_sound = true,
            "--screenshot" => {
                a.shot = next;
                i += 1;
            }
            "--screenshot-after" => {
                a.shot_after = next.and_then(|s| s.parse().ok()).unwrap_or(6.0);
                i += 1;
            }
            "--screenshot-frames" => {
                a.shot_frames = next.and_then(|s| s.parse().ok()).unwrap_or(1).max(1);
                i += 1;
            }
            "--screenshot-killcam" => {
                a.shot_killcam = next.and_then(|s| s.parse().ok());
                i += 1;
            }
            "--score-limit" => {
                a.score_limit = next.and_then(|s| s.parse().ok());
                i += 1;
            }
            "--model-gallery" => a.model_gallery = true,
            "--auto" => a.auto = true,
            "--gun" => {
                a.gun = next;
                i += 1;
            }
            "--open-loadout" => a.open_loadout = true,
            "--open-controls" => a.open_controls = true,
            "--open-inventory" => a.open_inventory = true,
            "--open-map" => a.open_map = true,
            "--open-menu" => a.open_menu = true,
            "--open-scoreboard" => a.open_scoreboard = true,
            "--lock-range" => {
                a.lock_range = next.and_then(|s| s.parse().ok());
                i += 1;
            }
            "--br-jump" => a.br_jump = true,
            "--fixed-clock" => a.fixed_clock = true,
            "--profile" => {
                a.profile = next.and_then(|s| s.parse().ok());
                i += 1;
            }
            "--autoquality-threshold" => {
                a.autoquality_threshold = next.and_then(|s| s.parse().ok());
                i += 1;
            }
            "--profile-csv" => {
                a.profile_csv = next;
                i += 1;
            }
            "--profile-out" => {
                a.profile_out = next;
                i += 1;
            }
            "--set" => {
                if let Some((k, v)) = next.as_deref().and_then(|s| s.split_once('=')) {
                    a.set.push((k.to_string(), v.to_string()));
                }
                i += 1;
            }
            "--video" => {
                a.video = next;
                i += 1;
            }
            "--seed" => {
                a.seed = next.and_then(|s| s.parse().ok());
                i += 1;
            }
            "--net-lag" | "--net-jitter" | "--net-loss" | "--net-seed" => {
                let x = next
                    .and_then(|s| s.parse::<f64>().ok())
                    .unwrap_or(0.0)
                    .max(0.0);
                match v[i].as_str() {
                    "--net-lag" => a.net.lag = x / 1000.0,
                    "--net-jitter" => a.net.jitter = x / 1000.0,
                    "--net-loss" => a.net.loss = (x / 100.0).min(1.0) as f32,
                    _ => a.net.seed = x as u64,
                }
                i += 1;
            }
            "--auto-play" => a.auto_play = true,
            "--auto-play-br" => {
                a.auto_play = true;
                a.auto_play_br = true;
            }
            "--frame-hitch" => {
                a.frame_hitch = next.and_then(|s| s.parse().ok()).unwrap_or(0.0);
                i += 1;
            }
            "--hold-fire" => a.hold_fire = true,
            "--tap-fire" => a.tap_fire = true,
            "--ads" => a.ads = true,
            "--pitch" => {
                a.pitch = next.and_then(|s| s.parse().ok());
                i += 1;
            }
            "--no-hud" => a.no_hud = true,
            "--exec" => {
                a.exec = next;
                i += 1;
            }
            "--spec-at" => {
                a.spec_at = next.and_then(|s| {
                    let v: Vec<f32> = s.split(',').filter_map(|x| x.trim().parse().ok()).collect();
                    (v.len() == 3).then(|| vec3(v[0], v[1], v[2]))
                });
                i += 1;
            }
            "--look-at" => {
                a.look_at = next.and_then(|s| {
                    let v: Vec<f32> = s.split(',').filter_map(|x| x.trim().parse().ok()).collect();
                    (v.len() == 3).then(|| vec3(v[0], v[1], v[2]))
                });
                i += 1;
            }
            "--class" => {
                a.class = next.and_then(|s| s.parse().ok());
                i += 1;
            }
            "--team" => {
                a.team = next;
                i += 1;
            }
            "--map" => {
                a.map = next;
                i += 1;
            }
            "--mode" => {
                a.mode = next;
                i += 1;
            }
            "--weather" => {
                a.weather = next;
                i += 1;
            }
            "--squad" => {
                a.squad = next.and_then(|s| s.parse().ok());
                i += 1;
            }
            "--bots" => {
                a.bots = next.and_then(|s| s.parse().ok());
                i += 1;
            }
            "--look" => {
                a.look = next.and_then(|s| {
                    let (y, p) = s.split_once(',')?;
                    Some((y.parse().ok()?, p.parse().ok()?))
                });
                i += 1;
            }
            "--spec-pos" => {
                a.spec_pos = next.and_then(|s| {
                    let v: Vec<f32> = s.split(',').filter_map(|x| x.parse().ok()).collect();
                    (v.len() == 3).then(|| vec3(v[0], v[1], v[2]))
                });
                i += 1;
            }
            "--rcon" => {
                a.rcon = next;
                i += 1;
            }
            "--render-scale" => {
                a.render_scale = next.and_then(|s| s.parse().ok());
                i += 1;
            }
            "--size" => {
                if let Some((w, h)) = next.as_deref().and_then(|s| s.split_once('x')) {
                    a.width = w.parse().unwrap_or(1280);
                    a.height = h.parse().unwrap_or(720);
                }
                i += 1;
            }
            "-h" | "--help" => {
                println!(
                    "toon-warfare [--connect IP:порт] [--name ім'я] [--host] [--map wreck|site|depot|market|cargo] [--mode tdm|sab] [--bots N] [--score-limit N] [--no-sound] [--no-update] [--lang uk|en] [--size 1280x720]"
                );
                std::process::exit(0);
            }
            _ => {}
        }
        i += 1;
    }
    a
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(s: &str) -> Args {
        parse(s.split_whitespace().map(String::from).collect())
    }

    #[test]
    fn defaults_without_switches() {
        let a = args("");
        assert!(!a.host && a.connect.is_none() && !a.fixed_clock);
        assert_eq!((a.width, a.height, a.shot_after), (1280, 720, 6.0));
        assert_eq!(a.shot_frames, 1);
    }

    #[test]
    fn frames_in_a_row() {
        assert_eq!(args("--screenshot-frames 4").shot_frames, 4);
        // (at least the one)
        assert_eq!(args("--screenshot-frames 0").shot_frames, 1);
    }

    #[test]
    fn hosting_and_screenshots() {
        let a = args(
            "--host --map island --mode br --bots 12 --seed 7 --fixed-clock \
             --screenshot out.png --screenshot-after 9 --size 800x600 --open-inventory",
        );
        assert!(a.host && a.fixed_clock && a.open_inventory);
        assert_eq!(a.map.as_deref(), Some("island"));
        assert_eq!(a.mode.as_deref(), Some("br"));
        assert_eq!((a.bots, a.seed), (Some(12), Some(7)));
        assert_eq!(a.shot.as_deref(), Some("out.png"));
        assert_eq!((a.shot_after, a.width, a.height), (9.0, 800, 600));
    }

    #[test]
    fn a_bad_network_by_switches() {
        let a = args("--net-lag 60 --net-jitter 20 --net-loss 1.5 --net-seed 4 --auto-play");
        assert_eq!(a.net.lag, 0.06);
        assert_eq!(a.net.jitter, 0.02);
        assert_eq!(a.net.loss, 0.015);
        assert_eq!(a.net.seed, 4);
        assert!(a.auto_play && a.net.active());
        assert!(!args("").net.active());
    }

    #[test]
    fn points_and_values_follow_their_switch() {
        let a = args("--spec-at -560,45,-560 --connect 1.2.3.4:27015 --gun awm --pitch -0.3");
        assert_eq!(a.spec_at, Some(vec3(-560.0, 45.0, -560.0)));
        assert_eq!(a.connect.as_deref(), Some("1.2.3.4:27015"));
        assert_eq!(a.gun.as_deref(), Some("awm"));
        assert_eq!(a.pitch, Some(-0.3));
        // (a value glued on with `=` is not understood: the switch is skipped)
        let b = args("--spec-at=1,2,3 --seed nope");
        assert_eq!((b.spec_at, b.seed), (None, None));
    }
}
