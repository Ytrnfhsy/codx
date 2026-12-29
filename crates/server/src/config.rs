//! Server configuration (`server.json`). Missing fields fall back to defaults.

use serde::{Deserialize, Serialize};
use std::path::Path;
use toon_shared::consts::DEFAULT_PORT;
use toon_shared::map::MapId;
use toon_shared::tuning::Tuning;
use toon_shared::Mode;

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct RotationEntry {
    pub map: String,
    pub mode: String,
}

impl Default for RotationEntry {
    fn default() -> Self {
        RotationEntry {
            map: "depot".into(),
            mode: "tdm".into(),
        }
    }
}

impl RotationEntry {
    pub fn resolve(&self) -> (MapId, Mode) {
        // (the island and the battle royale only go together)
        Mode::pair(
            MapId::parse(&self.map).unwrap_or(MapId::Depot),
            Mode::parse(&self.mode).unwrap_or(Mode::Tdm),
        )
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct TdmConfig {
    /// Kills needed to win.
    pub score_limit: i32,
    /// Minutes.
    pub time_limit: f32,
    pub respawn_delay: f32,
}

impl Default for TdmConfig {
    fn default() -> Self {
        TdmConfig {
            score_limit: 75,
            time_limit: 10.0,
            respawn_delay: 3.0,
        }
    }
}

/// How long a player whose connection dropped (not one who left) keeps their place (s;
/// 0: not at all): coming back with the same secret within it, they go on as they were.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct ReconnectConfig {
    /// The battle royale: they stand where they were (and can be shot) meanwhile.
    pub br: f32,
    /// Team deathmatch and sabotage: they are off the field, their place in the team and
    /// their score kept.
    pub team: f32,
}

impl Default for ReconnectConfig {
    fn default() -> Self {
        ReconnectConfig {
            br: 60.0,
            team: 120.0,
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct BrConfig {
    pub max_players: usize,
    /// Fill the server with bots up to this many players.
    pub bots: usize,
    /// Players per squad: 1 (everyone on their own), 2 or 4.
    pub squad: u8,
    /// Weather each round: "random", or one of "clear", "evening", "overcast", "rain",
    /// "fog", "night".
    pub weather: String,
    /// Seconds a knocked-down player lasts before bleeding out (left alone, unhurt).
    pub bleed_time: f32,
    /// Seconds a squadmate holds the use key to pick them up.
    pub revive_time: f32,
    /// Health they get up with.
    pub revive_hp: f32,
    /// Seconds of the warm-up on the island (with a pistol, back at once after a death)
    /// before the plane takes off; it starts with the first player and is cut to 10 s
    /// once the server is full.
    pub warmup: f32,
}

impl Default for BrConfig {
    fn default() -> Self {
        BrConfig {
            max_players: 50,
            bots: 50,
            squad: 1,
            weather: "random".into(),
            bleed_time: 40.0,
            revive_time: 5.0,
            revive_hp: 30.0,
            warmup: 60.0,
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct SabConfig {
    /// Minutes per round before sudden-death overtime.
    pub time_limit: f32,
    pub rounds_to_win: u8,
    pub bomb_timer: f32,
    pub plant_time: f32,
    pub defuse_time: f32,
    pub respawn_delay: f32,
    /// Minutes of overtime before the round is a draw.
    pub overtime_limit: f32,
}

impl Default for SabConfig {
    fn default() -> Self {
        SabConfig {
            time_limit: 10.0,
            rounds_to_win: 2,
            bomb_timer: 30.0,
            plant_time: 5.0,
            defuse_time: 5.0,
            respawn_delay: 5.0,
            overtime_limit: 4.0,
        }
    }
}

/// Siege: the squad against waves of bots.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct SiegeConfig {
    /// Bots fill the squad up to this many (people beyond it are welcome).
    pub squad: usize,
    /// Attackers on the field at once with one person playing (two more for each other
    /// one, 20 at most): fewer is lighter on a slow computer, the waves only last longer.
    pub foes: usize,
    /// Respawns the squad begins with (one more for each other person).
    pub lives: u8,
    /// Seconds between waves.
    pub break_time: f32,
    pub respawn_delay: f32,
}

impl Default for SiegeConfig {
    fn default() -> Self {
        SiegeConfig {
            squad: 3,
            foes: 10,
            lives: 3,
            break_time: 20.0,
            respawn_delay: 5.0,
        }
    }
}

/// Gun Game.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct GunConfig {
    /// Minutes.
    pub time_limit: f32,
    pub respawn_delay: f32,
}

impl Default for GunConfig {
    fn default() -> Self {
        GunConfig {
            time_limit: 12.0,
            respawn_delay: 2.0,
        }
    }
}

/// Domination.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct DomConfig {
    /// Points needed to win (each point held gives one every five seconds).
    pub score_limit: i32,
    /// Minutes.
    pub time_limit: f32,
    pub respawn_delay: f32,
}

impl Default for DomConfig {
    fn default() -> Self {
        DomConfig {
            score_limit: 120,
            time_limit: 12.0,
            respawn_delay: 4.0,
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct ServerConfig {
    pub name: String,
    /// Address to bind (UDP game + TCP web/admin on the same port number).
    pub bind: String,
    pub port: u16,
    pub max_players: usize,
    /// Join password (empty = public).
    pub password: String,
    /// Admin password for the web panel and in-game `/rcon` (empty = admin disabled).
    pub rcon_password: String,
    pub motd: String,
    pub rotation: Vec<RotationEntry>,
    pub tdm: TdmConfig,
    pub sab: SabConfig,
    pub siege: SiegeConfig,
    pub gun: GunConfig,
    pub dom: DomConfig,
    /// The battle royale has its own player limit and bots (it wants many more).
    pub br: BrConfig,
    /// A dropped player's place, kept for their return.
    pub reconnect: ReconnectConfig,
    pub friendly_fire: bool,
    pub auto_balance: bool,
    /// Fill the server with bots up to this many players.
    pub bots: usize,
    /// 0.0 (easy) .. 1.0 (hard).
    pub bot_skill: f32,
    /// Seconds of invulnerability after respawning (0 = off). Ends early when you shoot.
    pub spawn_protection: f32,
    /// Lag compensation rewinds hits at most this far (s): a player whose ping and
    /// interpolation add up to more has to lead targets by the rest; a bigger value is
    /// kinder to them and harder on those they shoot (hit behind cover a moment longer).
    pub max_rewind: f32,
    /// Players required to start a match (otherwise warmup).
    pub min_players: usize,
    /// The match waits until every player has pressed «Ready».
    pub ready_check: bool,
    /// ...but not for ever: once somebody is ready, the rest get this many seconds (and
    /// with nobody ready, twice as long), then it starts anyway (0 = wait for everyone).
    pub ready_timeout: f32,
    pub http_enabled: bool,
    /// Only let in clients of exactly the server's game version (a server updated to a
    /// new release then asks every player to update too).
    pub require_same_version: bool,
    /// Directory for bans and logs.
    pub data_dir: String,
    /// On the public server list everybody's game shows: `null` until the owner is asked
    /// (on the first start in a console), then true or false.
    pub public: Option<bool>,
    /// The public list's address ("host:port").
    pub master: String,
    /// The address the public list shows this server at (an IP, or IP:port), when it
    /// would see another: the list and the server on one machine or one network, or the
    /// server reached through a forwarded address. Empty: the one it announces from.
    pub public_addr: String,
    /// The admin's player list shows each address's country, asked of ip-api.com (the
    /// players' addresses go to that service; false keeps them here).
    pub geoip: bool,
    /// Threads the visibility check may use: 1 (the default) keeps the server on one core,
    /// 0 takes one per core. With 64 people in a battle royale it is the costliest part of
    /// the tick; more threads give the same answer sooner.
    pub threads: usize,
    /// The dice's seed: the same seed plays the same match (screenshots, tests). None (the
    /// default, left out of server.json) seeds them from the clock.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub seed: Option<u64>,
    /// Seconds between matches: the final kill's replay, then the best players and the
    /// match's best moments (5..90).
    pub postmatch_time: f32,
    /// Bots in the match's statistics: "show", "hide", or "auto" (hidden once
    /// `bot_stats_humans` people play). Hidden, they are left out of the tables and the
    /// summaries at the end, their moments are not told, and the best player and the
    /// awards go to people only. A player's own moments (bots they killed too) and their
    /// place in a battle royale stay; the scoreboard during the match shows everybody.
    pub bot_stats: String,
    pub bot_stats_humans: usize,
    /// Fine tuning of movement and every weapon (see `tune` admin command).
    /// Missing fields fall back to factory defaults.
    pub tuning: serde_json::Value,
}

impl Default for ServerConfig {
    fn default() -> Self {
        ServerConfig {
            name: "Toon Warfare сервер".into(),
            bind: "0.0.0.0".into(),
            port: DEFAULT_PORT,
            max_players: 18,
            password: String::new(),
            rcon_password: String::new(),
            motd: toon_shared::lang::t("Ласкаво просимо! Грай чесно :)", "Welcome! Play fair :)")
                .into(),
            rotation: vec![
                RotationEntry {
                    map: "wreck".into(),
                    mode: "tdm".into(),
                },
                RotationEntry {
                    map: "site".into(),
                    mode: "sab".into(),
                },
                RotationEntry {
                    map: "depot".into(),
                    mode: "tdm".into(),
                },
                RotationEntry {
                    map: "market".into(),
                    mode: "sab".into(),
                },
                RotationEntry {
                    map: "cargo".into(),
                    mode: "tdm".into(),
                },
                RotationEntry {
                    map: "depot".into(),
                    mode: "sab".into(),
                },
                RotationEntry {
                    map: "market".into(),
                    mode: "tdm".into(),
                },
            ],
            tdm: TdmConfig::default(),
            sab: SabConfig::default(),
            siege: SiegeConfig::default(),
            gun: GunConfig::default(),
            dom: DomConfig::default(),
            br: BrConfig::default(),
            reconnect: ReconnectConfig::default(),
            friendly_fire: false,
            auto_balance: true,
            postmatch_time: 20.0,
            bot_stats: "auto".into(),
            bot_stats_humans: 8,
            bots: 6,
            bot_skill: 0.4,
            spawn_protection: 3.0,
            max_rewind: 0.4,
            min_players: 2,
            ready_check: true,
            ready_timeout: 30.0,
            http_enabled: true,
            require_same_version: true,
            data_dir: "data".into(),
            geoip: true,
            threads: 1,
            seed: None,
            public: None,
            master: toon_shared::consts::MASTER_DEFAULT.into(),
            public_addr: String::new(),
            tuning: tuning_json(&Tuning::default()),
        }
    }
}

impl ServerConfig {
    /// Loads the config, creating a default file if it does not exist.
    pub fn load_or_create(path: &Path) -> Result<ServerConfig, String> {
        if path.exists() {
            let text =
                std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
            let cfg: ServerConfig =
                serde_json::from_str(&text).map_err(|e| format!("{}: {e}", path.display()))?;
            Ok(cfg.sanitized())
        } else {
            let cfg = ServerConfig::default();
            cfg.save(path)?;
            Ok(cfg)
        }
    }

    pub fn save(&self, path: &Path) -> Result<(), String> {
        let text = serde_json::to_string_pretty(self).map_err(|e| e.to_string())?;
        std::fs::write(path, text).map_err(|e| format!("{}: {e}", path.display()))
    }

    /// Factory defaults overlaid with the config's (possibly partial) `tuning` section.
    pub fn tuning(&self) -> Tuning {
        let mut base = serde_json::to_value(Tuning::default()).expect("tuning json");
        merge_json(&mut base, &self.tuning);
        let mut t: Tuning = serde_json::from_value(base).unwrap_or_default();
        t.finalize();
        t
    }

    pub fn sanitized(mut self) -> ServerConfig {
        self.max_players = self
            .max_players
            .clamp(2, toon_shared::consts::MAX_PLAYERS_ARENA);
        self.bots = self.bots.min(self.max_players);
        self.br.max_players = self
            .br
            .max_players
            .clamp(2, toon_shared::consts::MAX_PLAYERS);
        self.br.bots = self.br.bots.min(self.br.max_players);
        self.br.bleed_time = self.br.bleed_time.clamp(5.0, 600.0);
        self.br.revive_time = self.br.revive_time.clamp(0.5, 60.0);
        self.br.revive_hp = self
            .br
            .revive_hp
            .clamp(1.0, toon_shared::consts::MAX_HEALTH);
        self.bot_skill = self.bot_skill.clamp(0.0, 1.0);
        self.spawn_protection = self.spawn_protection.clamp(0.0, 30.0);
        for v in [&mut self.reconnect.br, &mut self.reconnect.team] {
            *v = if v.is_finite() {
                v.clamp(0.0, 600.0)
            } else {
                60.0
            };
        }
        self.max_rewind = if self.max_rewind.is_finite() {
            self.max_rewind
                .clamp(0.0, toon_shared::consts::REWIND_LIMIT)
        } else {
            0.4
        };
        self.postmatch_time = if self.postmatch_time.is_finite() {
            self.postmatch_time.clamp(5.0, 90.0)
        } else {
            20.0
        };
        self.min_players = self.min_players.max(1);
        if self.rotation.is_empty() {
            self.rotation.push(RotationEntry::default());
        }
        self.tdm.score_limit = self.tdm.score_limit.max(1);
        self.tdm.time_limit = self.tdm.time_limit.max(0.5);
        self.siege.squad = self.siege.squad.min(crate::siege::SEATS);
        self.siege.foes = self.siege.foes.clamp(2, 20);
        self.siege.lives = self.siege.lives.min(crate::siege::MAX_LIVES);
        self.dom.score_limit = self.dom.score_limit.max(1);
        for (v, lo, hi) in [
            (&mut self.siege.break_time, 5.0, 120.0),
            (&mut self.siege.respawn_delay, 0.0, 60.0),
            (&mut self.gun.time_limit, 0.5, 600.0),
            (&mut self.gun.respawn_delay, 0.0, 60.0),
            (&mut self.dom.time_limit, 0.5, 600.0),
            (&mut self.dom.respawn_delay, 0.0, 60.0),
        ] {
            *v = if v.is_finite() { v.clamp(lo, hi) } else { lo };
        }
        self.sab.time_limit = self.sab.time_limit.max(0.5);
        self.sab.rounds_to_win = self.sab.rounds_to_win.max(1);
        self.sab.bomb_timer = self.sab.bomb_timer.max(5.0);
        self.sab.plant_time = self.sab.plant_time.max(0.5);
        self.sab.defuse_time = self.sab.defuse_time.max(0.5);
        // store the full, validated tuning so admins see every knob in the file
        self.tuning = tuning_json(&self.tuning());
        self
    }
}

/// Rounds every float to 4 decimals (f32 values otherwise show up as 1.399999976158142).
pub fn round_json(v: &mut serde_json::Value) {
    match v {
        serde_json::Value::Number(n) if n.is_f64() => {
            let f = (n.as_f64().unwrap_or(0.0) * 10_000.0).round() / 10_000.0;
            *v = serde_json::json!(f);
        }
        serde_json::Value::Array(a) => a.iter_mut().for_each(round_json),
        serde_json::Value::Object(o) => o.values_mut().for_each(round_json),
        _ => {}
    }
}

/// Tuning as clean JSON.
pub fn tuning_json(t: &Tuning) -> serde_json::Value {
    let mut v = serde_json::to_value(t).expect("tuning json");
    round_json(&mut v);
    v
}

/// Recursively overlays `over` onto `base` (objects merge, everything else replaces).
pub fn merge_json(base: &mut serde_json::Value, over: &serde_json::Value) {
    match (base, over) {
        (serde_json::Value::Object(b), serde_json::Value::Object(o)) => {
            for (k, v) in o {
                match b.get_mut(k) {
                    Some(bv) => merge_json(bv, v),
                    None => {
                        b.insert(k.clone(), v.clone());
                    }
                }
            }
        }
        (b, o) if !o.is_null() => *b = o.clone(),
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn partial_tuning_overrides_merge_onto_defaults() {
        let cfg: ServerConfig = serde_json::from_str(r#"{ "tuning": { "movement": { "sprint_speed": 9.5 }, "weapons": { "negev": { "rpm": 900, "weight": 12 } } } }"#).unwrap();
        let t = cfg.sanitized().tuning();
        assert_eq!(t.movement.sprint_speed, 9.5);
        assert_eq!(t.movement.walk_speed, Tuning::default().movement.walk_speed);
        let negev = t.weapon(toon_shared::weapons::WeaponId::Negev);
        assert_eq!(negev.rpm, 900.0);
        assert_eq!(negev.weight, 12.0);
        assert_eq!(negev.mag, 150);
    }
}
