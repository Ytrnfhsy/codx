//! Persistent player settings.

use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use toon_shared::weapons::{Loadout, DEFAULT_CLASSES};

/// A loadout saved by another version (guns that no longer exist, perks…) is dropped,
/// not the whole settings file with it.
fn lenient_loadout<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Option<Loadout>, D::Error> {
    let v = serde_json::Value::deserialize(d)?;
    Ok(serde_json::from_value(v).ok())
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct HostSettings {
    pub name: String,
    pub port: u16,
    pub mode: String,
    pub map: String,
    pub bots: usize,
    pub bot_skill: f32,
    pub rcon: String,
    pub password: String,
    pub max_players: usize,
    /// The battle royale's own player limit and bots.
    pub br_max_players: usize,
    pub br_bots: usize,
    /// Players per battle royale squad (1 = everyone on their own).
    pub br_squad: u8,
    /// Battle royale weather: "random" or a weather's name.
    #[serde(default = "random_weather")]
    pub br_weather: String,
    /// Seconds between matches (the results and the best moments).
    #[serde(default = "twenty")]
    pub postmatch: f32,
}

fn twenty() -> f32 {
    20.0
}

fn random_weather() -> String {
    "random".into()
}

impl Default for HostSettings {
    fn default() -> Self {
        HostSettings {
            name: toon_shared::lang::t("Мій сервер", "My server").into(),
            port: toon_shared::consts::DEFAULT_PORT,
            mode: "tdm".into(),
            map: "depot".into(),
            bots: 6,
            bot_skill: 0.4,
            rcon: String::new(),
            password: String::new(),
            max_players: 12,
            br_max_players: 50,
            br_bots: 50,
            br_squad: 1,
            br_weather: random_weather(),
            postmatch: twenty(),
        }
    }
}

/// A match we are in, as last heard from: where, when (Unix seconds) and how long after
/// the server would keep our place (s, on top of the half minute it waits for a silent
/// connection).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct LastMatch {
    pub addr: String,
    pub seen: u64,
    pub hold: f32,
}

impl LastMatch {
    /// Seconds left to go back at Unix time `now` (None: too late).
    pub fn left(&self, now: u64) -> Option<u64> {
        let until = self.seen + crate::game::NET_GIVE_UP as u64 + self.hold.max(0.0) as u64;
        (self.hold > 0.0 && now < until).then(|| until - now)
    }
}

/// Unix time, in seconds.
pub fn unix_now() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

/// A friend: whom the public list knows by `pid`, and their name when last seen.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Friend {
    pub pid: String,
    pub name: String,
}

/// The most friends kept.
pub const FRIENDS_MAX: usize = 50;

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    /// (Measurements) set for this run only: nothing is written back (`--video`).
    #[serde(skip)]
    pub read_only: bool,
    /// There was no settings file: the game's first launch on this computer.
    #[serde(skip)]
    pub fresh: bool,
    /// The video preset was tried in a real match (the first launch's check, `video_check`).
    /// Settings files from before it count as checked: their owners chose already.
    #[serde(default = "yes")]
    pub video_checked: bool,
    /// That check lowered the preset (the video page says so).
    #[serde(default)]
    pub auto_preset: bool,
    /// The old 64-bit number of an installation from before `player_secret` (0: a newer
    /// installation): sent only for servers to move what they kept under it.
    #[serde(default)]
    pub player_key: u64,
    /// This installation's secret, 128 random bits from the system's secure source (32 hex
    /// digits), made once: servers keep our records and a dropped game's place under its
    /// SHA-256. Not to be used anywhere but the game.
    #[serde(default)]
    pub player_secret: String,
    /// Our secret for the main lobby on the public list (others see only an id made of
    /// it, and game servers never see it).
    pub party_token: String,
    /// The match we are in (or were in when the game closed): the main menu offers to go
    /// back while the server still keeps our place.
    #[serde(default)]
    pub last_match: Option<LastMatch>,
    /// The mode picked in the main lobby (`lobby::MODES`).
    pub play_mode: String,
    /// Friends, kept on this computer: their id on the public list and the name they had.
    #[serde(default)]
    pub friends: Vec<Friend>,
    pub name: String,
    pub address: String,
    pub password: String,
    pub sensitivity: f32,
    pub fov: f32,
    pub volume: f32,
    pub invert_y: bool,
    /// Average mouse movement over two frames: removes the stair-stepping you get when the
    /// mouse reports at a different rate than the game draws frames.
    pub mouse_smoothing: bool,
    /// A gun on the ground that would replace one in hand: the use key held this long (s)
    /// swaps it, a shorter tap does not (so passing by does not drop your gun).
    #[serde(default = "hold_to_swap")]
    pub swap_hold: f32,
    /// The old way: a tap swaps at once.
    #[serde(default)]
    pub instant_swap: bool,
    /// (Battle royale) squadmates' shapes in their colour through walls. Off by default.
    #[serde(default)]
    pub xray_squad: bool,
    /// Leave bots out of the statistics at a match's end (the tables, the best moments
    /// and a battle royale's report), whatever the server does.
    #[serde(default)]
    pub hide_bot_stats: bool,
    /// The battle royale inventory's kinds in the order the player put them in.
    #[serde(default)]
    pub bag_order: Vec<toon_shared::inventory::Bag>,
    pub show_fps: bool,
    pub fullscreen: bool,
    /// Draw cartoon outlines on characters (slightly slower).
    pub outlines: bool,
    /// Sun shadows from buildings and props.
    pub shadows: bool,
    /// Surface detail textures (brick, planks, sand...).
    pub textures: bool,
    /// 3D resolution scale (0.5 = half resolution, much faster on weak GPUs).
    pub render_scale: f32,
    /// Vertical sync (FPS locked to the monitor refresh rate). Applied on restart.
    pub vsync: bool,
    /// Battle royale character (`toon_shared::skins`).
    pub skin: u8,
    /// Smooth jagged edges: multisampling, 0 (off), 2 or 4 samples a pixel. (Settings
    /// files from before kept it as on/off: on reads as 4.)
    #[serde(default = "four", deserialize_with = "samples")]
    pub msaa: u8,
    /// Colour grading of the finished picture (contrast, richer colours, darker corners).
    #[serde(default = "yes")]
    pub color_grade: bool,
    /// Quick edge smoothing on the finished picture (cheaper than multisampling).
    #[serde(default)]
    pub fxaa: bool,
    /// Very bright things (the sun, fire, flashes) glow.
    #[serde(default)]
    pub bloom: bool,
    /// FPS cap when vsync is off (0 = unlimited).
    pub fps_limit: u32,
    /// Sharpness of sun shadows: 1 low, 2 medium, 3 high.
    pub shadow_quality: u8,
    /// How far the world is drawn, as a share of the full distance (0.5..1).
    pub view_distance: f32,
    /// Smoke, dust, sparks and debris: 0 few, 1 normal, 2 many.
    pub effects: u8,
    /// Grass near you on big maps: 0 none, 1 some, 2 thick.
    #[serde(default = "one")]
    pub grass: u8,
    /// Language of the game (the system's one at first start).
    pub lang: toon_shared::lang::Lang,
    /// The loadout for the team modes (the guns picked last time).
    #[serde(deserialize_with = "lenient_loadout")]
    pub loadout: Option<Loadout>,
    pub recent: Vec<String>,
    /// Keys and mouse buttons for every action.
    pub binds: crate::binds::Binds,
    /// Favourite servers, as typed (an IP or a domain, with or without the port).
    pub favorites: Vec<String>,
    /// The public server list ("host:port"; empty = only the LAN and the servers above).
    pub master: String,
    pub host: HostSettings,
}

impl Default for Settings {
    fn default() -> Self {
        // the system's language at first start, also for the default names below
        let lang = sys_locale::get_locale()
            .map(|l| toon_shared::lang::Lang::from_locale(&l))
            .unwrap_or_default();
        toon_shared::lang::with(lang, || Settings::defaults(lang))
    }
}

impl Settings {
    fn defaults(lang: toon_shared::lang::Lang) -> Self {
        use toon_shared::lang::t;
        Settings {
            read_only: false,
            fresh: false,
            video_checked: false,
            auto_preset: false,
            player_key: 0,
            last_match: None,
            player_secret: String::new(),
            party_token: String::new(),
            friends: Vec::new(),
            play_mode: "br".into(),
            name: format!(
                "{}{}",
                t("Боєць", "Soldier"),
                (std::process::id() % 900) + 100
            ),
            address: format!("127.0.0.1:{}", toon_shared::consts::DEFAULT_PORT),
            password: String::new(),
            sensitivity: 2.0,
            fov: 80.0,
            volume: 0.7,
            invert_y: false,
            mouse_smoothing: true,
            swap_hold: 0.25,
            instant_swap: false,
            xray_squad: false,
            hide_bot_stats: false,
            bag_order: Vec::new(),
            show_fps: true,
            fullscreen: false,
            outlines: true,
            shadows: true,
            textures: true,
            render_scale: 1.0,
            vsync: true,
            msaa: 4,
            color_grade: true,
            fxaa: false,
            bloom: false,
            skin: 0,
            fps_limit: 144,
            shadow_quality: 2,
            view_distance: 1.0,
            effects: 1,
            grass: 1,
            lang,
            loadout: None,
            recent: Vec::new(),
            favorites: Vec::new(),
            master: toon_shared::consts::MASTER_DEFAULT.into(),
            binds: Default::default(),
            host: HostSettings::default(),
        }
    }
}

pub(crate) fn path() -> PathBuf {
    let base = if cfg!(windows) {
        std::env::var_os("APPDATA").map(PathBuf::from)
    } else {
        std::env::var_os("XDG_CONFIG_HOME")
            .map(PathBuf::from)
            .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config")))
    };
    base.unwrap_or_else(|| PathBuf::from("."))
        .join("toon-warfare")
        .join("settings.json")
}

impl Settings {
    pub fn load() -> Settings {
        let text = std::fs::read_to_string(path()).ok();
        let mut s: Settings = text
            .as_deref()
            .and_then(|t| serde_json::from_str(t).ok())
            .unwrap_or_default();
        // (the window's setup reads the settings first and writes them back: whether
        // there was a file is what the process's first look found)
        static FRESH: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
        s.fresh = *FRESH.get_or_init(|| text.is_none());
        // (a new installation gets only the secret; an old one keeps its number to move
        // its records over)
        if parse_secret(&s.player_secret).is_none() {
            // (no secure randomness: no secret this time, and the next start tries again)
            s.player_secret = toon_server::secure::token().unwrap_or_default();
            s.save();
        }
        if s.party_token.len() < 16 {
            s.party_token = toon_server::secure::token().unwrap_or_default();
            s.save();
        }
        crate::netclient::PLAYER_KEY.store(s.player_key, std::sync::atomic::Ordering::Relaxed);
        if let Some(sec) = parse_secret(&s.player_secret) {
            let _ = crate::netclient::PLAYER_SECRET.set(sec);
        }
        s
    }

    /// These settings with some changed by name, as in settings.json (`--set msaa=false`).
    /// A value is read as JSON (true, 0.8, 2) or else taken as text; an unknown name or a
    /// value of the wrong kind is reported and left out.
    pub fn with_overrides(&self, set: &[(String, String)]) -> Settings {
        let Ok(serde_json::Value::Object(mut map)) = serde_json::to_value(self) else {
            return self.clone();
        };
        for (k, v) in set {
            if !map.contains_key(k) {
                eprintln!("--set: no setting `{k}`");
                continue;
            }
            let v = serde_json::from_str(v).unwrap_or(serde_json::Value::String(v.clone()));
            let old = map.insert(k.clone(), v);
            if serde_json::from_value::<Settings>(serde_json::Value::Object(map.clone())).is_err() {
                eprintln!("--set: `{k}` cannot be that");
                if let Some(old) = old {
                    map.insert(k.clone(), old);
                }
            }
        }
        serde_json::from_value(serde_json::Value::Object(map)).unwrap_or_else(|_| self.clone())
    }

    pub fn save(&self) {
        // (tests never write the real settings file)
        if self.read_only || cfg!(test) {
            return;
        }
        let p = path();
        if let Some(d) = p.parent() {
            let _ = std::fs::create_dir_all(d);
        }
        if let Ok(t) = serde_json::to_string_pretty(self) {
            let _ = std::fs::write(p, t);
        }
    }

    pub fn is_favorite(&self, addr: &str) -> bool {
        let a = server_key(addr);
        !a.is_empty() && self.favorites.iter().any(|f| server_key(f) == a)
    }

    /// Adds the server to the favourites, or takes it off.
    pub fn toggle_favorite(&mut self, addr: &str) {
        let a = server_key(addr);
        if a.is_empty() {
            return;
        }
        if self.is_favorite(addr) {
            self.favorites.retain(|f| server_key(f) != a);
        } else {
            self.favorites.push(addr.trim().to_string());
        }
    }

    /// Servers the browser asks directly: favourites, then recent ones.
    pub fn servers_to_ask(&self) -> Vec<String> {
        let mut v = self.favorites.clone();
        for r in &self.recent {
            if !self.is_favorite(r) {
                v.push(r.clone());
            }
        }
        v
    }

    pub fn remember_server(&mut self, addr: &str) {
        self.recent.retain(|a| a != addr);
        self.recent.insert(0, addr.to_string());
        self.recent.truncate(8);
    }

    /// The loadout for the team modes.
    pub fn loadout(&self) -> Loadout {
        self.loadout.unwrap_or(DEFAULT_CLASSES[0].1).sanitized()
    }

    /// Ready loadouts (for `--class` in smoke tests).
    pub fn classes(&self) -> Vec<(String, Loadout)> {
        DEFAULT_CLASSES
            .iter()
            .map(|(n, l)| (n.to_string(), *l))
            .collect()
    }
}

/// A server address in one form for comparing: lower case, with the default port.
pub fn server_key(addr: &str) -> String {
    let a = addr.trim().to_lowercase();
    if a.is_empty() || a.contains(':') {
        a
    } else {
        format!("{a}:{}", toon_shared::consts::DEFAULT_PORT)
    }
}

/// Ready-made video settings, from the weakest computers up.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Preset {
    Low,
    Medium,
    High,
    Ultra,
}

impl Preset {
    pub const ALL: [Preset; 4] = [Preset::Low, Preset::Medium, Preset::High, Preset::Ultra];

    /// `low`, `medium`, `high` or `ultra` (the command line's `--video`).
    pub fn parse(s: &str) -> Option<Preset> {
        match s {
            "low" => Some(Preset::Low),
            "medium" => Some(Preset::Medium),
            "high" => Some(Preset::High),
            "ultra" => Some(Preset::Ultra),
            _ => None,
        }
    }

    pub fn name(self) -> &'static str {
        use toon_shared::lang::t;
        match self {
            Preset::Low => t("Низька", "Low"),
            Preset::Medium => t("Середня", "Medium"),
            Preset::High => t("Висока", "High"),
            Preset::Ultra => t("Максимум", "Ultra"),
        }
    }
}

impl Settings {
    /// Sets every video option that decides speed to the preset's values.
    pub fn apply_preset(&mut self, p: Preset) {
        let (scale, shadows, sq, textures, outlines, msaa, view, fx) = match p {
            Preset::Low => (0.6, false, 1, false, false, 0, 0.6, 0),
            Preset::Medium => (0.8, true, 1, true, true, 0, 0.8, 1),
            // (4× multisampling was half of High's frame on a laptop's own graphics,
            // docs/PERF.md; 2× is most of the look for much less)
            Preset::High => (1.0, true, 2, true, true, 2, 1.0, 1),
            Preset::Ultra => (1.0, true, 3, true, true, 4, 1.0, 2),
        };
        // (without multisampling the quick smoothing takes over; glow from High up)
        self.fxaa = matches!(p, Preset::Medium);
        self.bloom = matches!(p, Preset::High | Preset::Ultra);
        self.grass = match p {
            Preset::Low => 0,
            Preset::Medium | Preset::High => 1,
            Preset::Ultra => 2,
        };
        self.render_scale = scale;
        self.shadows = shadows;
        self.shadow_quality = sq;
        self.textures = textures;
        self.outlines = outlines;
        self.msaa = msaa;
        self.view_distance = view;
        self.effects = fx;
    }

    /// The preset the current options match, if any.
    pub fn preset(&self) -> Option<Preset> {
        Preset::ALL.into_iter().find(|p| {
            let mut s = self.clone();
            s.apply_preset(*p);
            (s.render_scale - self.render_scale).abs() < 0.01
                && s.shadows == self.shadows
                && (s.shadow_quality == self.shadow_quality || !self.shadows)
                && s.textures == self.textures
                && s.outlines == self.outlines
                && s.msaa == self.msaa
                && (s.view_distance - self.view_distance).abs() < 0.01
                && s.effects == self.effects
                && s.grass == self.grass
                && s.fxaa == self.fxaa
                && s.bloom == self.bloom
        })
    }

    /// Size of the shadow map.
    pub fn shadow_res(&self) -> u32 {
        match self.shadow_quality {
            0 | 1 => 1024,
            2 => 2048,
            _ => 4096,
        }
    }
}

fn yes() -> bool {
    true
}

fn hold_to_swap() -> f32 {
    0.25
}

fn four() -> u8 {
    4
}

/// Multisampling's samples from a number, or from the old on/off.
fn samples<'de, D: serde::Deserializer<'de>>(d: D) -> Result<u8, D::Error> {
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum Old {
        OnOff(bool),
        Samples(u8),
    }
    Ok(match Old::deserialize(d)? {
        Old::OnOff(on) => {
            if on {
                4
            } else {
                0
            }
        }
        Old::Samples(n) => match n {
            0 | 1 => 0,
            2 | 3 => 2,
            _ => 4,
        },
    })
}

fn one() -> u8 {
    1
}

#[cfg(test)]
mod override_tests {
    /// The main menu offers to go back while the server would still keep our place.
    #[test]
    fn a_last_match_is_offered_while_the_place_is_kept() {
        let m = LastMatch {
            addr: "1.2.3.4:27960".into(),
            seen: 1000,
            hold: 120.0,
        };
        assert_eq!(m.left(1000), Some(150));
        assert_eq!(m.left(1149), Some(1));
        assert_eq!(m.left(1150), None);
        let dead = LastMatch { hold: 0.0, ..m };
        assert_eq!(dead.left(1000), None, "nothing kept");
    }

    use super::*;

    #[test]
    fn single_settings_change_by_name() {
        let mut s = Settings::default();
        s.apply_preset(Preset::High);
        let o = s.with_overrides(&[
            ("msaa".into(), "false".into()),
            ("shadow_quality".into(), "1".into()),
            ("render_scale".into(), "0.8".into()),
            ("no_such_thing".into(), "1".into()),
            ("grass".into(), "lots".into()),
        ]);
        assert!(o.msaa == 0 && o.shadows);
        assert_eq!((o.shadow_quality, o.render_scale), (1, 0.8));
        // (the wrong kind of value leaves the setting as it was)
        assert_eq!(o.grass, s.grass);
    }

    #[test]
    fn old_on_off_multisampling_still_reads() {
        let read = |v: &str| -> u8 {
            let mut j = serde_json::to_value(Settings::default()).unwrap();
            j["msaa"] = serde_json::from_str(v).unwrap();
            serde_json::from_value::<Settings>(j).unwrap().msaa
        };
        assert_eq!(
            (read("true"), read("false"), read("2"), read("8")),
            (4, 0, 2, 4)
        );
        let mut j = serde_json::to_value(Settings::default()).unwrap();
        j.as_object_mut().unwrap().remove("msaa");
        assert_eq!(serde_json::from_value::<Settings>(j).unwrap().msaa, 4);
    }
}

/// A secret written as 32 hex digits (None: not one, or all zero).
pub fn parse_secret(hex: &str) -> Option<[u8; 16]> {
    if hex.len() != 32 || !hex.is_ascii() {
        return None;
    }
    let mut out = [0u8; 16];
    for (i, b) in out.iter_mut().enumerate() {
        *b = u8::from_str_radix(&hex[i * 2..i * 2 + 2], 16).ok()?;
    }
    (out != [0; 16]).then_some(out)
}

#[cfg(test)]
mod secret_tests {
    use super::parse_secret;

    /// A new installation's secret: 128 bits from the system's secure source, written as 32
    /// hex digits, read back the same; two are never alike; nothing else passes for one.
    #[test]
    fn a_new_secret_is_128_random_bits() {
        let a = toon_server::secure::token().unwrap();
        let b = toon_server::secure::token().unwrap();
        assert_eq!(a.len(), 32);
        assert_ne!(a, b);
        let bytes = parse_secret(&a).unwrap();
        let back: String = bytes.iter().map(|x| format!("{x:02x}")).collect();
        assert_eq!(back, a);
        assert_eq!(parse_secret(""), None);
        assert_eq!(parse_secret(&"0".repeat(32)), None);
        assert_eq!(parse_secret("zz"), None);
        assert_eq!(parse_secret(&"g".repeat(32)), None);
    }
}
