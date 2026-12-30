//! Server-side bots: perception, aiming, shooting and mode-aware goals.

use crate::game::Game;
use glam::{vec2, vec3, Vec2, Vec3};
use toon_shared::ballistics::{lead, Ballistics};
use toon_shared::consts::MELEE_RANGE;
use toon_shared::physics::{MoveInput, Stance};
use toon_shared::prof;
use toon_shared::protocol::{flags, MatchState};
use toon_shared::ray::smoke_blocks;
use toon_shared::rng::Rng;
use toon_shared::tuning::WeaponStats;
use toon_shared::weapons::{WeaponClass, WeaponId};
use toon_shared::{look_dir, wrap_angle, yaw_basis, yaw_of, Mode, Team};

pub const BOT_NAMES: [&str; 20] = [
    "Пиріжок",
    "Вареник",
    "Борщик",
    "Котик",
    "Бублик",
    "Сирник",
    "Галушка",
    "Кавун",
    "Пончик",
    "Їжак",
    "Хом'як",
    "Бобер",
    "Ковбаска",
    "Пельмень",
    "Шкварка",
    "Гарбуз",
    "Кабанчик",
    "Горішок",
    "Тарас",
    "Мурчик",
];

/// Everything that depends on difficulty, for one skill value 0..1: the server's tuning
/// (`Tuning::bots`) at that skill, the angles worked out.
#[derive(Clone, Copy, Debug)]
pub struct SkillProfile {
    /// Seconds between noticing an enemy and opening fire.
    pub reaction: f32,
    /// Base seconds to notice a fully visible enemy right in front, plus per metre.
    pub notice_base: f32,
    pub notice_per_m: f32,
    /// cos of the half field of view.
    pub fov_cos: f32,
    pub max_sight: f32,
    /// Radius in which gunfire is heard.
    pub hearing: f32,
    /// Radius in which footsteps are heard.
    pub footsteps: f32,
    /// Initial aim error (rad) when acquiring a target.
    pub aim_initial: f32,
    /// How fast the initial error settles (1/s).
    pub aim_settle: f32,
    /// Permanent hand wobble (rad) that never goes away.
    pub aim_wobble: f32,
    /// Bots aim where a moving target was this many seconds ago.
    pub track_lag: f32,
    /// Fires once the aim is within this angle (rad) — sloppy bots shoot too early.
    pub fire_tolerance: f32,
    /// Max turn speed (rad/s).
    pub turn_speed: f32,
    /// Uses ADS beyond this distance.
    pub ads_distance: f32,
    /// 0 = aims at the chest, 1 = at the head.
    pub head_bias: f32,
    /// Seconds a lost target is remembered.
    pub memory: f32,
    /// How well recoil is pulled down (0..1).
    pub recoil_control: f32,
    /// An automatic gun's burst and the pause after it (s).
    pub burst: f32,
    pub burst_pause: f32,
    /// Seconds from when it may first fire until its bursts are full and its pauses short
    /// (it starts with short bursts and long pauses).
    pub fire_ramp: f32,
    /// How long a change in the target's movement takes to be read (s).
    pub read_lag: f32,
    /// How fully the target's movement is led (0..1).
    pub lead: f32,
}

fn lerp(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

impl SkillProfile {
    pub fn new(bots: &toon_shared::tuning::BotTuning, s: f32) -> SkillProfile {
        let l = bots.at(s.clamp(0.0, 1.0));
        SkillProfile {
            reaction: l.reaction,
            notice_base: l.notice_base,
            notice_per_m: l.notice_per_m,
            fov_cos: l.fov_deg.to_radians().cos(),
            max_sight: l.max_sight,
            hearing: l.hearing,
            footsteps: l.footsteps,
            aim_initial: l.aim_initial,
            aim_settle: l.aim_settle,
            aim_wobble: l.aim_wobble,
            track_lag: l.track_lag,
            fire_tolerance: l.fire_tolerance,
            turn_speed: l.turn_speed,
            ads_distance: l.ads_distance,
            head_bias: l.head_bias,
            memory: l.memory,
            recoil_control: l.recoil_control,
            burst: l.burst,
            burst_pause: l.burst_pause,
            fire_ramp: l.fire_ramp,
            read_lag: l.read_lag,
            lead: l.lead,
        }
    }
}

/// Parses a difficulty: number 0..1 or a preset name.
pub fn parse_skill(v: &str) -> Option<f32> {
    match v.to_lowercase().as_str() {
        "easy" | "легко" | "легкий" => Some(0.1),
        "normal" | "нормально" | "середній" => Some(0.4),
        "hard" | "важко" | "важкий" => Some(0.7),
        "veteran" | "ветеран" => Some(1.0),
        n => n
            .replace(',', ".")
            .parse::<f32>()
            .ok()
            .filter(|x| x.is_finite())
            .map(|x| x.clamp(0.0, 1.0)),
    }
}

pub fn skill_name(s: f32) -> &'static str {
    match s {
        x if x < 0.25 => toon_shared::lang::t("легкі", "easy"),
        x if x < 0.55 => toon_shared::lang::t("звичайні", "normal"),
        x if x < 0.85 => toon_shared::lang::t("важкі", "hard"),
        _ => toon_shared::lang::t("ветерани", "veteran"),
    }
}

/// An enemy this close (m, in the open) moving or shooting is noticed whichever way a bot
/// looks, and whatever it is busy with (racing for the bomb, the zone, loot).
pub const NEAR_THREAT: f32 = 10.0;

pub struct Bot {
    /// Personal deviation from the server-wide skill, -1..1 of `Tuning::bots.spread`.
    pub skill_offset: f32,
    /// Battle royale: when to jump out of the plane.
    pub br_jump_at: f64,
    /// Battle royale: where to come down (spread out from the other bots).
    pub br_land: Option<Vec3>,
    /// No changing guns again before this.
    next_switch: f64,
    /// Blinded by a flashbang until then.
    pub blind_until: f64,
    /// Battle royale: the thing being fetched and since when the bot has stood by it
    /// without getting it (an item a floor up or down), and things given up on (until).
    pub fetch: Option<(u16, f64)>,
    pub skip: Vec<(u16, f64)>,
    /// How close (0..1) the bot is to noticing each enemy.
    awareness: Vec<(u8, f32)>,
    last_percept: f64,
    /// Something heard/felt outside the view: turn there.
    alert: Option<(Vec3, f64)>,
    wobble_phase: f32,
    /// How the bot reads its target's movement: a velocity that catches up with a change
    /// of direction only after a moment, like a person's eye.
    vel_seen: Vec3,
    shot_streak: u32,
    last_fire: f64,
    was_ads: bool,
    path: Vec<Vec3>,
    path_goal: Option<Vec3>,
    repath_at: f64,
    /// The last search for a route failed: do not search again before this.
    path_fail_until: f64,
    target: Option<u8>,
    seen_at: f64,
    last_seen: Option<(Vec3, f64)>,
    aim_err: Vec2,
    strafe: f32,
    strafe_until: f64,
    stuck_pos: Vec3,
    stuck_at: f64,
    stuck_count: u32,
    pub(crate) roam_goal: Option<Vec3>,
    pub(crate) roam_until: f64,
    burst_until: f64,
    pause_until: f64,
    next_semi: f64,
    nade_ready: f64,
    attacked_by: Option<(u8, Vec3, f64)>,
    detour_until: f64,
    /// What this bot does for the team.
    pub role: Role,
    /// A spot it holds (anchors and snipers).
    hold: Option<Hold>,
    /// Got there and is holding it.
    hold_reached: bool,
    /// Cover it is falling back to (reloading, hurt) and until when it counts.
    cover: Option<(Vec3, f64)>,
    cover_check: f64,
    /// Stance picked for the current exchange of fire, and until when.
    fight_stance: (Stance, f64),
    /// Seconds of sprint used up (the same breath a player has: it runs out after
    /// `sprint_time`, then comes back slowly).
    pub winded_by: f32,
    /// Out of breath: no sprinting until a good part of it is back.
    pub winded: bool,
}

/// What a bot does for its side, so that they do not all run the same way.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Role {
    /// Goes for the enemy (or the objective) the direct way.
    Rusher,
    /// Comes at the enemy from the side.
    Flanker,
    /// Holds a spot with a view, crouched, and watches its sector.
    Anchor,
    /// Holds high ground lying down and picks off people from afar.
    Sniper,
}

#[derive(Clone, Copy, Debug)]
struct Hold {
    spot: Vec3,
    /// Where to watch (yaw).
    look: f32,
    until: f64,
}

impl Bot {
    /// What the bot is up to, for tests and logs.
    pub fn describe(&self) -> String {
        format!(
            "{:?} hold {:?} reached {} cover {:?} stance {:?}; target {:?}, roam {:?}, path {} pts (goal {:?}, fail until {:.1}), last seen {:?}, attacked {:?}",
            self.role,
            self.hold.map(|h| (h.spot, h.until)),
            self.hold_reached,
            self.cover,
            self.fight_stance,
            self.target,
            self.roam_goal,
            self.path.len(),
            self.path_goal,
            self.path_fail_until,
            self.last_seen,
            self.attacked_by
        )
    }

    pub fn new(rng: &mut Rng) -> Bot {
        Bot {
            skill_offset: rng.range(-1.0, 1.0),
            awareness: Vec::new(),
            last_percept: 0.0,
            alert: None,
            wobble_phase: rng.range(0.0, 100.0),
            vel_seen: Vec3::ZERO,
            shot_streak: 0,
            last_fire: -10.0,
            was_ads: false,
            path: Vec::new(),
            path_goal: None,
            repath_at: 0.0,
            path_fail_until: 0.0,
            br_jump_at: 0.0,
            br_land: None,
            next_switch: 0.0,
            blind_until: 0.0,
            fetch: None,
            skip: Vec::new(),
            target: None,
            seen_at: 0.0,
            last_seen: None,
            aim_err: Vec2::ZERO,
            strafe: 1.0,
            strafe_until: 0.0,
            stuck_pos: Vec3::ZERO,
            stuck_at: 0.0,
            stuck_count: 0,
            roam_goal: None,
            roam_until: 0.0,
            burst_until: 0.0,
            pause_until: 0.0,
            next_semi: 0.0,
            nade_ready: 0.0,
            attacked_by: None,
            detour_until: 0.0,
            winded_by: 0.0,
            winded: false,
            role: match rng.f32() {
                r if r < 0.35 => Role::Rusher,
                r if r < 0.6 => Role::Flanker,
                r if r < 0.85 => Role::Anchor,
                _ => Role::Sniper,
            },
            hold: None,
            hold_reached: false,
            cover: None,
            cover_check: 0.0,
            fight_stance: (Stance::Stand, 0.0),
        }
    }

    /// Standing at a spot it holds (it stays put on purpose).
    pub fn holding(&self) -> bool {
        self.hold_reached && self.hold.is_some()
    }

    pub fn on_spawn(&mut self) {
        self.path.clear();
        self.path_goal = None;
        self.target = None;
        self.last_seen = None;
        self.roam_goal = None;
        self.attacked_by = None;
        self.stuck_count = 0;
        self.awareness.clear();
        self.alert = None;
        self.hold = None;
        self.hold_reached = false;
        self.cover = None;
        self.fight_stance = (Stance::Stand, 0.0);
    }

    /// Current target (for tests / debugging).
    pub fn target(&self) -> Option<u8> {
        self.target
    }

    pub fn on_damaged(&mut self, attacker: u8, from: Vec3) {
        self.attacked_by = Some((attacker, from, 0.0));
    }
}

/// What a bot knows about itself at the start of its tick (read once, used by every
/// phase of `update_bot`).
struct BotView {
    time: f64,
    team: Team,
    skydiving: bool,
    /// A zombie: no gun, only claws.
    claws: bool,
    eye: Vec3,
    pos: Vec3,
    yaw: f32,
    pitch: f32,
    weapon: WeaponId,
    class: WeaponClass,
    def: WeaponStats,
    mag: u16,
    reserve: u16,
    reloading: bool,
    grenades: u8,
    smokes: u8,
    team_now: Team,
    vel: Vec3,
    hp: f32,
    protected_me: bool,
    skill: f32,
    sk: SkillProfile,
    walk_speed: f32,
    ballistic: Ballistics,
    sight: f32,
    clouds: Vec<(Vec3, f32)>,
}

/// The target as a bot sees it: id, chest, eye, position, velocity, on the ground.
type Seen = (u8, Vec3, Vec3, Vec3, Vec3, bool);

/// What a bot decided this tick, for its movement.
#[derive(Clone, Copy)]
struct BotPlan {
    target: Option<Seen>,
    goal: Option<Vec3>,
    urgent: bool,
    fighting: bool,
    use_key: bool,
    ads: bool,
    dist_to_target: f32,
}

impl Game {
    /// An enemy bot's place in the parade (`Game::bots_parade`): rows of six from 6 m on,
    /// swaying at a walk. False: this bot takes no part.
    fn parade(&mut self, id: u8) -> bool {
        let mut all = self.players.iter().flatten();
        let Some(person) = all.find(|p| !p.is_bot() && p.alive && p.team.is_playing()) else {
            return false;
        };
        let (team, from, yaw) = (person.team, person.body.pos, person.yaw);
        let foe = |p: &&crate::game::Player| p.alive && p.is_bot() && p.team != team;
        if self.p(id).filter(foe).is_none() {
            return false;
        }
        let rank = self
            .players
            .iter()
            .flatten()
            .filter(foe)
            .filter(|p| p.id < id)
            .count();
        let (f, r) = yaw_basis(yaw);
        let t = self.time as f32 * 1.5 + (rank / 6) as f32;
        let side = (rank % 6) as f32 * 2.0 - 5.0 + t.sin() * 1.5;
        let mut pos = from + f * (6.0 + 3.0 * (rank / 6) as f32) + r * side;
        let above = pos + vec3(0.0, 1.5, 0.0);
        pos.y = self.world.floor_below(above, 4.0).unwrap_or(from.y);
        if let Some(p) = self.pm(id) {
            p.body.pos = pos;
            p.body.vel = r * (t.cos() * 2.25);
            p.body.on_ground = true;
            p.body.stance = Stance::Stand;
            p.flags = flags::ON_GROUND;
            (p.yaw, p.pitch) = (wrap_angle(yaw + std::f32::consts::PI), 0.0);
        }
        true
    }

    pub fn update_bot(&mut self, id: u8, dt: f32) {
        let time = self.time;
        let active = matches!(self.state, MatchState::Warmup | MatchState::Playing);
        if self.bots_parade && self.parade(id) {
            return;
        }
        let Some(p) = self.pm(id) else { return };
        if !p.alive {
            return;
        }
        let Some(mut bot) = p.bot.take() else { return };
        if !active {
            p.flags = flags::ON_GROUND;
            p.bot = Some(bot);
            return;
        }
        if let Some(a) = bot.attacked_by.as_mut() {
            if a.2 == 0.0 {
                a.2 = time;
            }
        }

        let v = self.bot_view(id, &bot);
        let (mut yaw, mut pitch) = (v.yaw, v.pitch);
        {
            let _p = prof::scope("  bots: perception");
            self.bot_perceive(id, &mut bot, &v);
        }
        // (passive bots, for testing: nobody to fight)
        let target = if self.bots_passive {
            None
        } else {
            self.bot_target(&mut bot, &v)
        };
        let (aim_err_angle, dist_to_target) =
            Self::bot_aim(&mut bot, &v, target, dt, &mut yaw, &mut pitch);

        let BotView { team, pos, .. } = v;
        // ---- goal selection
        let (mut goal, mut use_key, mut urgent) = {
            let _p = prof::scope("  bots: goals");
            self.bot_goal(id, &mut bot, team, pos)
        };
        // nobody shoots from the water: with an enemy about (seen, or one who hit us), out
        // onto the nearest land first, whatever else we were after
        let threatened = target.is_some() || bot.attacked_by.is_some_and(|a| v.time - a.2 < 3.0);
        if threatened && self.p(id).is_some_and(|p| p.body.swimming(&self.world)) {
            if let Some(land) = self.nav.nearest_land(pos, 60.0) {
                (goal, urgent) = (Some(land), true);
                use_key = false;
            }
        }
        if target.is_none() {
            bot.was_ads = false;
        }
        let fighting =
            target.is_some() && !(use_key && self.p(id).map(|p| p.progress > 0.5).unwrap_or(false));
        if fighting {
            use_key = false;
        }
        // (claws: straight at them, never mind the shooting)
        let fighting = fighting && !v.claws;

        let (ads, fire_dirs) = self.bot_shoot(
            id,
            &mut bot,
            &v,
            target,
            aim_err_angle,
            dist_to_target,
            &mut yaw,
            &mut pitch,
        );
        if !self.bots_passive {
            self.bot_sab_smoke(id, &v);
        }
        let inp = self.bot_move(
            id,
            &mut bot,
            &v,
            BotPlan {
                target,
                goal,
                urgent,
                fighting,
                use_key,
                ads,
                dist_to_target,
            },
            dt,
            &mut yaw,
            &mut pitch,
        );
        self.bot_apply(id, bot, &v, &inp, (yaw, pitch), use_key, fire_dirs, dt);
        // the use key held: on what the shared choice picks (`interact`)
        self.bot_use(id, use_key);
        if !v.claws {
            self.bot_pick_gun(id, &v, target, dist_to_target);
        }
        let BotView {
            mag,
            reserve,
            reloading,
            ref def,
            ..
        } = v;
        let need_reload = mag == 0 || (target.is_none() && (mag as f32) < def.mag as f32 * 0.4);
        if need_reload && reserve > 0 && !reloading {
            self.start_reload(id);
        }
    }

    /// What the bot knows about itself at the start of its tick.
    fn bot_view(&self, id: u8, bot: &Bot) -> BotView {
        let time = self.time;
        let me = self.p(id).unwrap();
        let team = me.team;
        let skydiving = me.body.chute != toon_shared::physics::Chute::None;
        let eye = me.eye();
        let pos = me.body.pos;
        let yaw = me.yaw;
        let pitch = me.pitch;
        let weapon = me.weapon().id;
        let class = weapon.def().class;
        let def = self.tuning.weapon(weapon).clone();
        let mag = me.weapon().mag;
        let reserve = me.weapon().reserve;
        let reloading = me.reload_end.is_some();
        let grenades = me.grenades;
        let smokes = me.smokes;
        let team_now = me.team;
        let vel = me.body.vel;
        let hp = me.hp;
        let protected_me = me.protected_until > time;
        let gunner = me.arcade.foe == Some(toon_shared::arcade::Foe::Gunner);
        let base = if gunner {
            self.siege_skill() * 0.5
        } else if me.arcade.foe.is_some() {
            self.siege_skill()
        } else {
            self.cfg.bot_skill
        };
        let skill = (base + bot.skill_offset * self.tuning.bots.spread).clamp(0.0, 1.0);
        let mut sk = SkillProfile::new(&self.tuning.bots, skill);
        if gunner {
            // (a clumsy shot: a few rounds and a long think)
            sk.burst = sk.burst.min(0.35);
            sk.burst_pause = sk.burst_pause.max(1.2);
        }
        let walk_speed = self.tuning.movement.walk_speed;
        // how far it looks: as far as its best loaded gun reaches (a sniper scans the hills)
        let ballistic = Ballistics::of(weapon);
        // (a scope lets it pick out targets further away)
        let reach = me
            .weapons
            .iter()
            .zip(me.inv.sights)
            .filter(|(w, _)| w.mag + w.reserve > 0)
            .map(|(w, s)| Ballistics::of(w.id).engage * (1.0 + 0.08 * s as f32))
            .fold(ballistic.engage, f32::max);
        let sight = sk.max_sight.max(reach * lerp(0.7, 1.0, skill));
        // (rain and fog hide what is far away from bots too)
        let sight = if self.mode == Mode::Br {
            sight * self.br.weather.visibility()
        } else {
            sight
        };
        let clouds = self.smoke_clouds();
        BotView {
            time,
            team,
            skydiving,
            claws: me.arcade.foe == Some(toon_shared::arcade::Foe::Zombie),
            eye,
            pos,
            yaw,
            pitch,
            weapon,
            class,
            def,
            mag,
            reserve,
            reloading,
            grenades,
            smokes,
            team_now,
            vel,
            hp,
            protected_me,
            skill,
            sk,
            walk_speed,
            ballistic,
            sight,
            clouds,
        }
    }

    /// Perception: enemies are noticed gradually, only inside the field of view.
    fn bot_perceive(&mut self, id: u8, bot: &mut Bot, v: &BotView) {
        let BotView {
            time,
            team,
            eye,
            yaw,
            sk,
            sight,
            ref clouds,
            ..
        } = *v;
        // ---- perception: enemies are noticed gradually, only inside the field of view
        if time - bot.last_percept >= 0.1 {
            let pdt = (time - bot.last_percept).min(0.5) as f32;
            bot.last_percept = time;
            let fwd = look_dir(yaw, 0.0);
            let mut best: Option<(u8, f32)> = None;
            let mut heard: Option<(Vec3, f32)> = None;
            let me = self.p(id);
            let blind = bot.blind_until;
            if time < blind {
                bot.target = None;
            }
            for o in self.players.iter().flatten() {
                let friend = me.is_some_and(|me| self.allied(me, o));
                if !o.alive || o.id == id || friend || !o.team.is_playing() {
                    continue;
                }
                // a person is seen as late as they see us: by their ping and how far behind
                // their client shows others (a bot, as it is)
                let late = o.rewind(self.cfg.max_rewind);
                let back = o.rewound(time - late).0 - o.body.pos;
                let (c, o_eye) = (o.chest() + back, o.eye() + back);
                let to = c - eye;
                let d = to.length();
                let flat = vec3(to.x, 0.0, to.z).normalize_or_zero();
                let facing = flat.dot(fwd);
                // (the last shot only is known: one fired a moment ago, under their lag, is
                // taken as part of firing that went on)
                let shooting = time - o.last_shot < 0.6 + late;
                let hit_me = bot
                    .attacked_by
                    .map(|a| a.0 == o.id && time - a.2 < 2.0)
                    .unwrap_or(false);
                // a threat is answered whatever the bot is busy with: the one who just hit
                // it, or an enemy close by moving or shooting, is seen whichever way it
                // looks (one standing still and silent behind it can still sneak up)
                let moving = vec2(o.body.vel.x, o.body.vel.z).length() > 2.0
                    && o.body.stance == Stance::Stand;
                let threat = hit_me || d <= NEAR_THREAT && (moving || shooting);
                let in_view =
                    d < sight && (facing > sk.fov_cos || d < 2.5 || threat) && time >= blind;
                let los = in_view
                    && ((self.world.line_of_sight(eye, o_eye)
                        && !smoke_blocks(eye, o_eye, clouds))
                        || (self.world.line_of_sight(eye, c) && !smoke_blocks(eye, c, clouds)));
                // sounds outside the view make the bot turn around
                // (a suppressor: heard only close by)
                let hearing = if o.suppressed() {
                    sk.hearing * 0.35
                } else {
                    sk.hearing
                };
                let audible = (shooting && d < hearing) || (moving && d < sk.footsteps) || hit_me;
                if !los && audible && heard.map(|h| d < h.1).unwrap_or(true) {
                    heard = Some((o.body.pos + back, d));
                }
                let entry = match bot.awareness.iter().position(|e| e.0 == o.id) {
                    Some(i) => i,
                    None => {
                        bot.awareness.push((o.id, 0.0));
                        bot.awareness.len() - 1
                    }
                };
                let aw = &mut bot.awareness[entry].1;
                if los {
                    // farther, on the edge of the view, crouched/prone or still = harder to spot
                    let edge = if threat {
                        0.0
                    } else {
                        ((1.0 - facing) / (1.0 - sk.fov_cos).max(0.05)).clamp(0.0, 1.0)
                    };
                    let mut t = (sk.notice_base + d * sk.notice_per_m) * (1.0 + 1.5 * edge);
                    t *= match o.body.stance {
                        Stance::Stand => 1.0,
                        Stance::Crouch => 1.3,
                        Stance::Prone => 1.8,
                    };
                    if vec2(o.body.vel.x, o.body.vel.z).length() < 0.5 {
                        t *= 1.25;
                    }
                    if shooting || hit_me {
                        t *= 0.4;
                    }
                    *aw = (*aw + pdt / t.max(0.05)).min(1.5);
                } else {
                    *aw = (*aw - pdt / sk.memory).max(0.0);
                }
                // freshly respawned (protected) players are not engaged
                let protected = o.protected_until > time;
                if los && *aw >= 1.0 && !protected && best.map(|b| d < b.1).unwrap_or(true) {
                    best = Some((o.id, d));
                }
            }
            bot.awareness
                .retain(|e| e.1 > 0.0 || Some(e.0) == bot.target);
            if let Some((p, _)) = heard {
                bot.alert = Some((p, time));
            }
            match best {
                Some((t, _)) => {
                    if bot.target != Some(t) {
                        // tell the teammates around
                        if let Some(o) = self.p(t) {
                            self.intel.push((o.body.pos, time, team));
                            if self.intel.len() > 24 {
                                self.intel.remove(0);
                            }
                        }
                        bot.target = Some(t);
                        bot.seen_at = time + self.rng.range(-0.1, 0.25) as f64;
                        // (mostly to a side: a body is tall, an error straight down
                        // would still hit the legs)
                        let m = sk.aim_initial * self.rng.range(0.6, 1.0);
                        let side = if self.rng.chance(0.5) { 1.0 } else { -1.0 };
                        bot.aim_err = vec2(
                            side * m * self.rng.range(0.7, 1.0),
                            m * self.rng.range(-0.3, 0.3),
                        );
                        bot.shot_streak = 0;
                    }
                }
                None => bot.target = None,
            }
        }
    }

    /// The target as the bot sees it (where it was a moment ago).
    fn bot_target(&self, bot: &mut Bot, v: &BotView) -> Option<Seen> {
        let BotView { time, sk, .. } = *v;
        // (a person sees where the target was a moment ago, not where it is now; a person
        // as target, later still by their own lag: `bot_perceive`)
        let target = bot
            .target
            .and_then(|t| self.p(t))
            .filter(|t| t.alive)
            .map(|t| {
                let lag_t = time - sk.track_lag as f64 - t.rewind(self.cfg.max_rewind);
                let then = t
                    .history
                    .iter()
                    .rev()
                    .find(|h| h.t <= lag_t)
                    .map_or(t.body.pos, |h| h.pos);
                let back = then - t.body.pos;
                (
                    t.id,
                    t.chest() + back,
                    t.eye() + back,
                    t.body.pos,
                    t.body.vel,
                    t.body.on_ground,
                )
            });
        if target.is_none() {
            bot.target = None;
        }
        if let Some((_, _, _, tp, _, _)) = target {
            bot.last_seen = Some((tp, time));
        }
        target
    }

    /// Aiming; returns how far the aim is off the point it wants (rad) and the distance.
    fn bot_aim(
        bot: &mut Bot,
        v: &BotView,
        target: Option<Seen>,
        dt: f32,
        yaw_io: &mut f32,
        pitch_io: &mut f32,
    ) -> (f32, f32) {
        let BotView {
            time,
            eye,
            skill,
            sk,
            ballistic,
            ..
        } = *v;
        let (mut yaw, mut pitch) = (*yaw_io, *pitch_io);
        // ---- aiming: the initial error settles into a permanent wobble; moving targets are tracked late
        bot.wobble_phase += dt;
        let w = bot.wobble_phase;
        // aiming down sights steadies the hands
        // (and for a long shot it holds its breath, like a player in a scope)
        let far = target.is_some_and(|t| t.1.distance(eye) > 60.0);
        let steady = match (bot.was_ads, far) {
            (true, true) => 0.25,
            (true, false) => 0.55,
            _ => 1.0,
        };
        // a target running across the view, or in the air (a jump, a kick off a wall), is
        // much harder to hold the sights on — the weaker the shooter, the more so
        let moving = match target {
            Some((_, chest, _, _, tvel, grounded)) => {
                let to = (chest - eye).normalize_or_zero();
                let across = (tvel - to * tvel.dot(to)).length();
                (1.0 + (across / 4.5).min(1.6) * lerp(1.6, 1.1, skill))
                    * if grounded {
                        1.0
                    } else {
                        lerp(1.9, 1.35, skill)
                    }
            }
            None => 1.0,
        };
        let wobble = vec2(
            (w * 1.3).sin() + (w * 3.1).sin() * 0.5,
            (w * 1.7).cos() * 0.8 + (w * 2.6).sin() * 0.3,
        ) * sk.aim_wobble
            * steady
            * moving;
        bot.aim_err = bot.aim_err.lerp(wobble, (sk.aim_settle * dt).min(1.0));
        let mut aim_err_angle = 10.0;
        let mut dist_to_target = 0.0;
        if let Some((_, chest, head, _, tvel, _)) = target {
            // its movement is read with a delay: a sharp turn fools a weak shooter for a
            // good part of a second, a veteran only briefly
            let read = sk.read_lag;
            bot.vel_seen = bot.vel_seen.lerp(tvel, (dt / read).min(1.0));
            // aimed ahead of where it was seen: by the moment it was seen ago and the
            // bullet's flight (better bots lead more fully)
            let seen = chest.lerp(head, sk.head_bias);
            let ahead = bot.vel_seen * sk.lead;
            let (aim, _) = lead(eye, seen + ahead * sk.track_lag, ahead, ballistic.velocity);
            let d = aim - eye;
            dist_to_target = d.length();
            let want_yaw = yaw_of(d) + bot.aim_err.x;
            let want_pitch = (d.y / dist_to_target.max(0.01)).asin() + bot.aim_err.y;
            let turn = sk.turn_speed * dt;
            let dy = wrap_angle(want_yaw - yaw);
            yaw = wrap_angle(yaw + dy.clamp(-turn, turn));
            // recoil climb is pulled down only partially by weaker bots
            let pull = turn * (0.3 + 0.7 * sk.recoil_control);
            let dp = want_pitch - pitch;
            pitch += if dp < 0.0 {
                dp.max(-pull)
            } else {
                dp.min(turn)
            };
            // the bot fires when it is on the point it *believes* is right; its aim error
            // then turns into honest misses instead of waiting for a lucky alignment
            aim_err_angle = wrap_angle(want_yaw - yaw).abs() + (want_pitch - pitch).abs();
        } else {
            let look_at = bot
                .attacked_by
                .filter(|a| time - a.2 < 2.0)
                .map(|a| a.1)
                .or(bot.alert.filter(|a| time - a.1 < 1.5).map(|a| a.0));
            if let Some(from) = look_at {
                let d = from - eye;
                let dy = wrap_angle(yaw_of(d) - yaw);
                let turn = sk.turn_speed * 0.7 * dt;
                yaw = wrap_angle(yaw + dy.clamp(-turn, turn));
            }
        }
        (*yaw_io, *pitch_io) = (yaw, pitch);
        (aim_err_angle, dist_to_target)
    }

    /// Shooting and grenades; returns whether it aims down the sights and the shot, if any.
    fn bot_shoot(
        &mut self,
        id: u8,
        bot: &mut Bot,
        v: &BotView,
        target: Option<Seen>,
        aim_err_angle: f32,
        dist_to_target: f32,
        yaw_io: &mut f32,
        pitch_io: &mut f32,
    ) -> (bool, Option<Vec<Vec3>>) {
        let BotView {
            time,
            eye,
            class,
            ref def,
            mag,
            reloading,
            grenades,
            vel,
            protected_me,
            skill,
            sk,
            walk_speed,
            ballistic,
            ..
        } = *v;
        if v.claws {
            let near = target.map_or(f32::MAX, |t| vec2(t.1.x - eye.x, t.1.z - eye.z).length());
            if near <= toon_shared::arcade::CLAW_START
                && aim_err_angle < 0.6
                && time - bot.seen_at > sk.reaction as f64
            {
                self.zombie_swing(id);
            }
            return (false, None);
        }
        let (mut yaw, mut pitch) = (*yaw_io, *pitch_io);
        // ---- shooting (with real spread and recoil, like players)
        let mut ads = false;
        let mut fire_dirs: Option<Vec<Vec3>> = None;
        if target.is_some() {
            ads = dist_to_target > sk.ads_distance && class != WeaponClass::Shotgun;
            bot.was_ads = ads;
            // (far away a body is a small mark: wait until the sights settle on it)
            let d = dist_to_target.max(1.0);
            let tol = if d > 60.0 {
                // a long shot: the sights must sit on the body (about 0.4 m), give or take
                // what a sloppier shooter accepts
                0.35 / d + sk.fire_tolerance * 0.02
            } else {
                sk.fire_tolerance.min(0.9 / d) + 0.5 / d
            };
            let in_range = dist_to_target < ballistic.engage * 1.15
                && (class != WeaponClass::Shotgun || dist_to_target < 20.0);
            let reacted = time - bot.seen_at > sk.reaction as f64;
            if reacted && protected_me {
                // like a player: give up spawn protection to start fighting
                if let Some(p) = self.pm(id) {
                    p.protected_until = 0.0;
                    p.switch_end = p.switch_end.max(time + 0.2);
                }
            }
            // a long shot waits for the moment the sights are still on the mark (better
            // shooters are pickier about it)
            let steady_shot = dist_to_target < 60.0
                || bot.aim_err.length() * dist_to_target < lerp(3.0, 0.5, skill);
            if reacted
                && !protected_me
                && aim_err_angle < tol
                && steady_shot
                && mag > 0
                && !reloading
                && in_range
            {
                // the fire picks up: short bursts with long pauses at first
                let warm = if sk.fire_ramp > 0.0 {
                    ((time - bot.seen_at - sk.reaction as f64) as f32 / sk.fire_ramp)
                        .clamp(0.0, 1.0)
                } else {
                    1.0
                };
                let (shorter, longer) = (0.35 + 0.65 * warm, 1.0 + 1.5 * (1.0 - warm));
                let can = if def.auto {
                    if time > bot.burst_until && time > bot.pause_until {
                        // weak bots spray long bursts, good ones tap
                        let len = sk.burst * shorter * self.rng.range(0.6, 1.2);
                        bot.burst_until = time + len as f64;
                        bot.pause_until = bot.burst_until
                            + (sk.burst_pause * longer) as f64 * self.rng.range(0.7, 1.4) as f64;
                    }
                    time <= bot.burst_until
                } else if time >= bot.next_semi {
                    bot.next_semi = time
                        + (def.fire_interval()
                            * self.rng.range(1.15, lerp(2.6, 1.5, skill))
                            * longer) as f64;
                    true
                } else {
                    false
                };
                if can && time >= bot.last_fire + def.fire_interval() as f64 {
                    let speed = vec2(vel.x, vel.z).length();
                    let hip = def.hip_spread;
                    let mut spread = if ads { def.ads_spread } else { hip };
                    spread += (speed / walk_speed).min(1.3)
                        * def.move_spread
                        * if ads { 0.2 } else { 1.0 };
                    let base = look_dir(yaw, pitch);
                    let dirs = (0..def.pellets.max(1))
                        .map(|_| cone(&mut self.rng, base, spread.to_radians()))
                        .collect();
                    fire_dirs = Some(dirs);
                    if time - bot.last_fire > (def.fire_interval() * 2.5 + 0.05) as f64 {
                        bot.shot_streak = 0;
                    }
                    bot.last_fire = time;
                    // recoil kicks the bot's aim up, exactly like a player
                    let ramp = def.recoil_scale(bot.shot_streak);
                    bot.shot_streak += 1;
                    let ads_k = if ads { 0.55 } else { 1.0 };
                    pitch += (def.recoil_v * 0.55 * ads_k * ramp * self.rng.range(0.8, 1.2))
                        .to_radians();
                    yaw += (def.recoil_h * 0.5 * ads_k * self.rng.range(-1.0, 1.0)).to_radians();
                }
            }
            // the knife: an enemy within its reach, and no shot to fire right now (an empty
            // gun, a reload, empty hands) — the same reach as a person's (`Game::melee`)
            if let Some((_, chest, _, _, _, _)) = target {
                let near = vec2(chest.x - eye.x, chest.z - eye.z).length();
                let no_shot = mag == 0 || reloading;
                if reacted
                    && !protected_me
                    && no_shot
                    && near <= MELEE_RANGE
                    && aim_err_angle < 0.5
                    && self.p(id).is_some_and(|p| time >= p.melee_ready)
                {
                    self.melee(id);
                }
            }
            // grenade
            let gt = &self.tuning.grenade;
            let (g_speed, g_reach) = (
                gt.throw_speed,
                gt.max_range(self.tuning.movement.gravity) * 0.9,
            );
            if !protected_me
                && grenades > 0
                && time > bot.nade_ready
                && dist_to_target > 7.0
                && dist_to_target < g_reach
                && self.rng.chance(lerp(0.004, 0.015, skill))
            {
                bot.nade_ready = time + 15.0;
                if let Some((_, chest, _, _, _, _)) = target {
                    // low ballistic arc for the configured throw speed: R = v² sin(2θ) / g
                    let d = chest - eye;
                    let flat = vec3(d.x, 0.0, d.z);
                    let s = (self.tuning.movement.gravity * flat.length() / (g_speed * g_speed))
                        .min(1.0);
                    let theta = 0.5 * s.asin();
                    let dir = flat.normalize() * theta.cos() + vec3(0.0, theta.sin(), 0.0);
                    let dir = cone(&mut self.rng, dir, lerp(0.15, 0.03, skill));
                    self.throw_grenade(id, eye, dir, 0.8, false);
                }
            }
        }
        (*yaw_io, *pitch_io) = (yaw, pitch);
        (ads, fire_dirs)
    }

    /// Sabotage: the bomb carrier smokes the last stretch to the enemy site.
    fn bot_sab_smoke(&mut self, id: u8, v: &BotView) {
        let BotView {
            eye,
            pos,
            smokes,
            team_now,
            protected_me,
            ..
        } = *v;
        // the bomb carrier covers the last stretch to the enemy site with smoke
        if self.mode == Mode::Sab && self.sab.carrier == Some(id) && smokes > 0 && !protected_me {
            let site = self.map.sites[team_now.enemy().index()];
            let to = site - pos;
            let d = vec3(to.x, 0.0, to.z).length();
            if d > 7.0 && d < 24.0 && self.rng.chance(0.03) {
                let flat = vec3(to.x, 0.0, to.z).normalize_or_zero();
                // drop it about halfway, on a low arc
                let dir = (flat + vec3(0.0, 0.35, 0.0)).normalize();
                self.throw_grenade(id, eye, dir, 0.0, true);
            }
        }
    }

    /// Movement: where it walks, how it stands, and where it looks while not aiming.
    fn bot_move(
        &mut self,
        id: u8,
        bot: &mut Bot,
        v: &BotView,
        plan: BotPlan,
        dt: f32,
        yaw_io: &mut f32,
        pitch_io: &mut f32,
    ) -> MoveInput {
        let BotView {
            time,
            team,
            skydiving,
            pos,
            class,
            ref def,
            reloading,
            hp,
            ..
        } = *v;
        let (mut yaw, mut pitch) = (*yaw_io, *pitch_io);
        let BotPlan {
            target,
            goal,
            urgent,
            fighting,
            use_key,
            ads,
            dist_to_target,
        } = plan;
        // ---- movement
        let mut move_dir = Vec3::ZERO;
        let mut sprint = false;
        let mut jump = false;
        let mut stance = Stance::Stand;
        // at the spot it holds?
        let at_hold = bot.hold.filter(|h| {
            goal == Some(h.spot) && vec3(h.spot.x - pos.x, 0.0, h.spot.z - pos.z).length() < 1.3
        });
        if at_hold.is_some() {
            bot.hold_reached = true;
        }
        let hold_stance = if bot.role == Role::Sniper {
            Stance::Prone
        } else {
            Stance::Crouch
        };
        if let Some(g) = goal.filter(|_| skydiving) {
            // falling from the plane: steer straight for where we want to land, and open the
            // parachute early when the spot is further than a free fall can carry us
            let flat = vec3(g.x - pos.x, 0.0, g.z - pos.z);
            move_dir = flat.normalize_or_zero();
            let ground = self.world.ground(pos.x, pos.z).unwrap_or(0.0).max(g.y);
            jump = flat.length() > crate::br::glide_reach(pos.y - ground, false);
        } else if fighting && !urgent && at_hold.is_some() {
            // hold the spot and shoot from it
            stance = if hold_stance == Stance::Prone && dist_to_target < 15.0 {
                Stance::Crouch
            } else {
                hold_stance
            };
        } else if fighting && !urgent {
            // hurt or reloading: duck behind something the enemy cannot see through
            if (reloading || hp < 40.0) && time > bot.cover_check {
                bot.cover_check = time + 2.0;
                if let Some((_, _, enemy_eye, _, _, _)) = target {
                    let cands = self.nav.sample_near(pos, 9.0, 8, &mut self.rng);
                    bot.cover = cands
                        .into_iter()
                        .filter(|c| {
                            !self
                                .world
                                .line_of_sight(enemy_eye, *c + vec3(0.0, 1.0, 0.0))
                        })
                        .min_by(|a, b| a.distance(pos).total_cmp(&b.distance(pos)))
                        .map(|c| (c, time + 3.5));
                }
            }
            if let Some((c, _)) = bot.cover.filter(|c| time < c.1) {
                let to = vec3(c.x - pos.x, 0.0, c.z - pos.z);
                if to.length() > 0.5 {
                    move_dir = to.normalize();
                }
                stance = Stance::Crouch;
            } else {
                if time > bot.strafe_until {
                    bot.strafe_until = time + self.rng.range(0.6, 1.6) as f64;
                    bot.strafe = if self.rng.chance(0.5) { 1.0 } else { -1.0 };
                }
                let (f, r) = yaw_basis(yaw);
                move_dir = r * bot.strafe;
                if class == WeaponClass::Shotgun || class == WeaponClass::Smg {
                    if dist_to_target > 6.0 {
                        move_dir += f * 0.8;
                    }
                } else if dist_to_target < 5.0 {
                    move_dir -= f * 0.6;
                }
                // at range: crouch (or lie down with a long gun) for a steadier aim
                if time > bot.fight_stance.1 {
                    let r = self.rng.f32();
                    let long_gun = matches!(class, WeaponClass::Lmg | WeaponClass::Sniper);
                    let st = if long_gun && dist_to_target > 28.0 && r < 0.4 {
                        Stance::Prone
                    } else if dist_to_target > 14.0
                        && class != WeaponClass::Shotgun
                        && r < if long_gun { 0.8 } else { 0.55 }
                        || dist_to_target > 8.0 && r < 0.2
                    {
                        Stance::Crouch
                    } else {
                        Stance::Stand
                    };
                    bot.fight_stance = (st, time + self.rng.range(1.2, 2.8) as f64);
                }
                stance = bot.fight_stance.0;
                match stance {
                    Stance::Prone => move_dir = Vec3::ZERO,
                    Stance::Crouch => move_dir *= 0.35,
                    Stance::Stand => {}
                }
            }
        } else if let Some(h) = at_hold.filter(|_| !fighting) {
            // holding: keep low and watch the sector, sweeping slowly across it
            stance = hold_stance;
            let want = h.look + ((time * 0.35).sin() as f32) * 0.55;
            let dy = wrap_angle(want - yaw);
            yaw = wrap_angle(yaw + dy.clamp(-1.2 * dt, 1.2 * dt));
            pitch *= 1.0 - (2.0 * dt).min(1.0);
        } else if let Some(g) = goal {
            let flat_d = vec3(g.x - pos.x, 0.0, g.z - pos.z).length();
            // far goals may drift a little before the route is worth planning again
            let slack = (flat_d * 0.08).max(2.5);
            let need_path = bot.path.is_empty()
                || bot
                    .path_goal
                    .map(|pg| pg.distance(g) > slack)
                    .unwrap_or(true)
                || time >= bot.repath_at;
            // a few route searches per tick at most, so that fifty bots never plan all at once
            if need_path && flat_d > 1.2 && time >= bot.path_fail_until && self.path_budget > 0 {
                self.path_budget -= 1;
                bot.path_goal = Some(g);
                bot.repath_at =
                    time + 2.5 + (flat_d as f64 / 60.0).min(5.0) + self.rng.range(0.0, 1.5) as f64;
                let path = {
                    let _p = prof::scope("  bots: route search");
                    prof::value("bot route searches", 1.0);
                    self.nav.path(pos, g)
                };
                match path {
                    Some(p) => bot.path = p,
                    None => {
                        // no way there: rest a moment and pick somewhere else to go
                        bot.path.clear();
                        bot.path_fail_until = time + 1.5;
                        bot.roam_until = time;
                    }
                }
            }
            while let Some(wp) = bot.path.first() {
                // reached when close horizontally and on (roughly) the same floor
                if vec3(wp.x - pos.x, 0.0, wp.z - pos.z).length() < 0.55
                    && (wp.y - pos.y).abs() < 1.5
                {
                    bot.path.remove(0);
                } else {
                    break;
                }
            }
            if let Some(wp) = bot.path.first() {
                move_dir = vec3(wp.x - pos.x, 0.0, wp.z - pos.z).normalize_or_zero();
            } else if flat_d > 0.8 {
                move_dir = vec3(g.x - pos.x, 0.0, g.z - pos.z).normalize_or_zero();
            }
            // keep a little apart from teammates instead of walking in a clump
            if !self.mode.solo() && !fighting && move_dir.length_squared() > 0.01 {
                let mut push = Vec3::ZERO;
                for o in self.players.iter().flatten() {
                    if o.id == id || !o.alive || o.team != team {
                        continue;
                    }
                    let d = vec3(pos.x - o.body.pos.x, 0.0, pos.z - o.body.pos.z);
                    let l = d.length();
                    if l > 0.01 && l < 3.0 && (o.body.pos.y - pos.y).abs() < 1.5 {
                        push += d / l * (3.0 - l) / 3.0;
                    }
                }
                if push.length_squared() > 0.0 {
                    move_dir = (move_dir + push * 0.9).normalize_or_zero();
                }
            }
            sprint = flat_d > 8.0 && !use_key && !fighting;
            if fighting {
                // run-and-gun towards the objective
                if time > bot.strafe_until {
                    bot.strafe_until = time + self.rng.range(0.5, 1.2) as f64;
                    bot.strafe = if self.rng.chance(0.5) { 1.0 } else { -1.0 };
                }
                let side = vec3(-move_dir.z, 0.0, move_dir.x) * bot.strafe * 0.35;
                move_dir = (move_dir + side).normalize_or_zero();
            }
            if use_key {
                move_dir = Vec3::ZERO;
                stance = Stance::Crouch;
            }
            // look where we walk
            if target.is_none() && move_dir.length_squared() > 0.01 {
                let want = yaw_of(move_dir);
                let dy = wrap_angle(want - yaw);
                yaw = wrap_angle(yaw + dy.clamp(-5.0 * dt, 5.0 * dt));
                pitch *= 1.0 - (3.0 * dt).min(1.0);
            }
        }
        if time < bot.detour_until {
            move_dir = (move_dir + vec3(bot.strafe, 0.0, -bot.strafe) * 0.8).normalize_or_zero();
        }
        if v.claws {
            let near = target.is_some_and(|t| {
                vec2(t.1.x - pos.x, t.1.z - pos.z).length() < toon_shared::arcade::CLAW_STOP
            });
            if near {
                move_dir = Vec3::ZERO;
            }
        }

        // stuck detection
        if time - bot.stuck_at > 1.0 {
            if move_dir.length_squared() > 0.1 && pos.distance(bot.stuck_pos) < 0.4 {
                bot.stuck_count += 1;
                jump = true;
                if bot.stuck_count >= 3 {
                    bot.path.clear();
                    bot.detour_until = time + 1.2;
                    bot.strafe = -bot.strafe;
                    bot.stuck_count = 0;
                }
            } else {
                bot.stuck_count = 0;
            }
            bot.stuck_pos = pos;
            bot.stuck_at = time;
        }

        // knocked down: crawl
        let downed = self.p(id).is_some_and(|p| p.downed);
        if downed {
            stance = Stance::Prone;
            sprint = false;
            jump = false;
        }
        // bots get tired like players: a few seconds of sprint, then a walk until their
        // breath is back
        {
            let m = &self.tuning.movement;
            let most = m.sprint_time;
            if bot.winded && bot.winded_by <= most * 0.65 {
                bot.winded = false;
            }
            sprint = sprint && !bot.winded && stance == Stance::Stand;
            if sprint && move_dir.dot(yaw_basis(yaw).0) > 0.5 {
                bot.winded_by += dt;
                if bot.winded_by >= most {
                    bot.winded = true;
                }
            } else {
                bot.winded_by = (bot.winded_by - dt * m.sprint_recover).max(0.0);
            }
        }
        let (f, r) = yaw_basis(yaw);
        let inp = MoveInput {
            forward: move_dir.dot(f),
            right: move_dir.dot(r),
            yaw,
            jump,
            sprint,
            ads,
            want_stance: stance,
            speed_mult: def.move_mult * self.p(id).map_or(1.0, |p| p.arcade.boost.pace),
            sprint_mult: def.sprint_mult,
            weight: def.weight,
        };
        (*yaw_io, *pitch_io) = (yaw, pitch);
        inp
    }

    /// Moves the bot, sets its flags and fires the shot it decided on.
    fn bot_apply(
        &mut self,
        id: u8,
        bot: Box<Bot>,
        v: &BotView,
        inp: &MoveInput,
        (yaw, pitch): (f32, f32),
        use_key: bool,
        fire_dirs: Option<Vec<Vec3>>,
        dt: f32,
    ) {
        let BotView { weapon, .. } = *v;
        let (ads, sprint) = (inp.ads, inp.sprint);
        // apply
        let world = &self.world;
        let mt = &self.tuning.movement;
        let p = self.players[id as usize].as_mut().unwrap();
        p.yaw = yaw;
        p.pitch = pitch.clamp(-1.4, 1.4);
        p.body.step(world, inp, mt, dt);
        let mut fl = 0;
        if p.body.on_ground {
            fl |= flags::ON_GROUND;
        }
        if ads {
            fl |= flags::ADS;
        }
        if sprint && inp.forward > 0.5 {
            fl |= flags::SPRINT;
        }
        if use_key {
            fl |= flags::USE;
        }
        p.flags = fl;
        p.bot = Some(bot);

        if let Some(dirs) = fire_dirs {
            let eye = self.p(id).unwrap().eye();
            self.fire(id, weapon, eye, &dirs);
        }
    }

    /// The right gun for the distance: the closest-reaching one that still reaches, the
    /// longest-reaching otherwise; and never an empty one.
    fn bot_pick_gun(&mut self, id: u8, v: &BotView, target: Option<Seen>, dist_to_target: f32) {
        let BotView {
            time, reloading, ..
        } = *v;
        let next_switch = self
            .p(id)
            .and_then(|p| p.bot.as_ref())
            .map_or(0.0, |b| b.next_switch);
        if time >= next_switch && !reloading {
            if let Some(me) = self.p(id) {
                let (slot, weps) = (me.slot as usize, me.weapons);
                let loaded = |k: usize| weps[k].mag + weps[k].reserve > 0;
                let eng = |k: usize| Ballistics::of(weps[k].id).engage;
                let other = 1 - slot;
                let better = loaded(other)
                    && (!loaded(slot)
                        || match target {
                            Some(_) => {
                                let d = dist_to_target;
                                let fits = |k: usize| eng(k) >= d;
                                if fits(slot) {
                                    fits(other) && eng(other) < eng(slot) && d < 15.0
                                } else {
                                    eng(other) > eng(slot)
                                }
                            }
                            // between fights: the main gun
                            None => {
                                eng(other) > eng(slot)
                                    && weps[slot].id.def().class == WeaponClass::Pistol
                            }
                        });
                if better {
                    if let Some(b) = self.pm(id).and_then(|p| p.bot.as_mut()) {
                        b.next_switch = time + 2.5;
                    }
                    self.switch_weapon(id, other as u8);
                }
            }
        }
    }

    /// Where the bot wants to go, whether to hold "use", and whether the objective is urgent
    /// enough to keep moving while under fire.
    fn bot_goal(
        &mut self,
        id: u8,
        bot: &mut Bot,
        team: Team,
        pos: Vec3,
    ) -> (Option<Vec3>, bool, bool) {
        let time = self.time;
        if self.mode == Mode::Br && self.state == MatchState::Playing && self.br.running {
            return self.br_bot_goal(id, bot, pos);
        }
        // waiting for the battle royale to start: stroll about nearby (a route across a
        // big island for nothing would only cost time)
        if self.mode == Mode::Br {
            let time = self.time;
            if bot.roam_goal.is_none() || time > bot.roam_until {
                bot.roam_until = time + self.rng.range(5.0, 10.0) as f64;
                bot.roam_goal = self
                    .nav
                    .sample_near(pos, 12.0, 1, &mut self.rng)
                    .first()
                    .copied()
                    .or(Some(pos));
            }
            return (bot.roam_goal, false, false);
        }
        if self.mode == Mode::Sab && self.state == MatchState::Playing {
            let s = &self.sab;
            if let Some(site) = s.planted_at {
                if site == team {
                    let near = pos.distance(s.pos) < 1.4;
                    return (Some(s.pos), near, true);
                }
                // guard our planted bomb
                return (Some(self.guard_point(bot, s.pos, 7.0)), false, false);
            }
            match s.carrier {
                Some(c) if c == id => {
                    let site = self.map.sites[team.enemy().index()];
                    let near = pos.distance(site) < 1.6;
                    return (Some(site), near, true);
                }
                Some(c) => {
                    let cpos = self.p(c).map(|p| p.body.pos).unwrap_or(s.pos);
                    let carrier_team = self.p(c).map(|p| p.team);
                    if carrier_team == Some(team) {
                        let site = self.map.sites[team.enemy().index()];
                        let g = if id.is_multiple_of(2) { cpos } else { site };
                        return (Some(self.guard_point(bot, g, 4.0)), false, false);
                    }
                    return (Some(cpos), false, false);
                }
                None => {
                    // a loose bomb is anyone's: most bots race for it, a few hold home
                    if s.owner.is_none() || !id.is_multiple_of(3) {
                        let close = pos.distance(s.pos) < 20.0;
                        return (Some(s.pos), false, close);
                    }
                    let mine = self.map.sites[team.index()];
                    return (Some(self.guard_point(bot, mine, 6.0)), false, false);
                }
            }
        }
        if self.mode == Mode::Dom && self.state == MatchState::Playing {
            let (at, taking) = self.dom_goal(id, team, pos);
            return (Some(self.guard_point(bot, at, 3.5)), false, taking);
        }
        if self.mode == Mode::Siege && self.state == MatchState::Playing {
            if let Some((at, around)) = self.siege_goal(id, team, pos) {
                if around > 0.0 {
                    return (Some(self.guard_point(bot, at, around)), false, false);
                }
                return (Some(at), false, false);
            }
        }
        // anchors and snipers hold a spot with a view (they turn towards fire, they do
        // not run after it)
        if matches!(bot.role, Role::Anchor | Role::Sniper) && !self.mode.solo() {
            if let Some(spot) = self.bot_hold(bot, team, pos) {
                return (Some(spot), false, false);
            }
        }
        // a teammate has just spotted somebody not far away: go and help
        if matches!(bot.role, Role::Rusher | Role::Flanker) && !self.mode.solo() {
            let help = self
                .intel
                .iter()
                .rev()
                .find(|i| {
                    let d = i.0.distance(pos);
                    i.2 == team && time - i.1 < 6.0 && d > 8.0 && d < 70.0
                })
                .map(|i| i.0);
            if let Some(p) = help {
                if bot.last_seen.is_none_or(|l| time - l.1 > 4.0) {
                    return (Some(p), false, false);
                }
            }
        }
        // deathmatch-style hunting / roaming
        if let Some((p, t)) = bot.last_seen {
            if time - t < 4.0 && pos.distance(p) > 2.0 {
                return (Some(p), false, false);
            }
        }
        if let Some((_, from, t)) = bot.attacked_by {
            if time - t < 3.0 {
                return (Some(from), false, false);
            }
        }
        let reached = bot
            .roam_goal
            .map(|g| vec3(g.x - pos.x, 0.0, g.z - pos.z).length() < 2.0)
            .unwrap_or(true);
        if reached || time > bot.roam_until {
            bot.roam_until = time + 18.0;
            let hunt = self.rng.chance(0.55);
            let enemy = if hunt {
                let enemies: Vec<Vec3> = self
                    .players
                    .iter()
                    .flatten()
                    .filter(|o| {
                        o.alive
                            && o.id != id
                            && (o.team == team.enemy() || self.mode.solo() && o.team.is_playing())
                    })
                    .map(|o| o.body.pos)
                    .collect();
                if enemies.is_empty() {
                    None
                } else {
                    Some(enemies[self.rng.below(enemies.len())])
                }
            } else {
                None
            };
            // flankers come at the enemy from the side
            let enemy = enemy.map(|e| {
                if bot.role != Role::Flanker {
                    return e;
                }
                let dir = vec3(e.x - pos.x, 0.0, e.z - pos.z).normalize_or_zero();
                let side = vec3(-dir.z, 0.0, dir.x) * if self.rng.chance(0.5) { 1.0 } else { -1.0 };
                let p = e + side * self.rng.range(15.0, 25.0) - dir * 6.0;
                self.nav.snap(p).unwrap_or(e)
            });
            bot.roam_goal = Some(enemy.unwrap_or_else(|| self.nav.random_point(&mut self.rng)));
        }
        (bot.roam_goal, false, false)
    }

    /// The spot an anchor or a sniper holds (a new one every half minute or so): a long
    /// view towards the enemy side, something low in front to duck behind, and for a
    /// sniper, height. Holders spread out over different spots.
    fn bot_hold(&mut self, bot: &mut Bot, team: Team, _pos: Vec3) -> Option<Vec3> {
        let time = self.time;
        if bot.hold.is_none_or(|h| time > h.until) {
            let home = self.map.spawns[team.index()].first()?.pos;
            let away = self.map.spawns[team.enemy().index()].first()?.pos;
            let mid = home.lerp(away, self.rng.range(0.25, 0.5));
            let sniper = bot.role == Role::Sniper;
            let cands: Vec<Vec3> = if sniper {
                (0..30)
                    .map(|_| self.nav.random_point(&mut self.rng))
                    .filter(|p| vec3(p.x - mid.x, 0.0, p.z - mid.z).length() < 60.0)
                    .collect()
            } else {
                self.nav.sample_near(mid, 22.0, 12, &mut self.rng)
            };
            let taken: Vec<Vec3> = self
                .players
                .iter()
                .flatten()
                .filter(|p| p.team == team)
                .filter_map(|p| p.bot.as_ref().and_then(|b| b.hold).map(|h| h.spot))
                .collect();
            let mut best: Option<(Vec3, f32)> = None;
            for c in cands {
                let to = away - c;
                let dir = vec3(to.x, 0.0, to.z).normalize_or_zero();
                if dir == Vec3::ZERO {
                    continue;
                }
                let eye = c + vec3(0.0, 1.1, 0.0);
                let view = self.world.raycast(eye, dir, 60.0).map_or(60.0, |h| h.0);
                let low_cover = self
                    .world
                    .raycast(c + vec3(0.0, 0.5, 0.0), dir, 2.0)
                    .is_some()
                    && view > 3.0;
                let mut score = view.min(45.0) + if low_cover { 15.0 } else { 0.0 };
                if sniper {
                    score += (c.y - home.y).max(0.0) * 4.0;
                }
                if taken.iter().any(|t| t.distance(c) < 8.0) {
                    score -= 40.0;
                }
                if best.is_none_or(|b| score > b.1) {
                    best = Some((c, score));
                }
            }
            let (spot, _) = best?;
            bot.hold = Some(Hold {
                spot,
                look: yaw_of(away - spot),
                until: time + self.rng.range(25.0, 50.0) as f64,
            });
            bot.hold_reached = false;
        }
        bot.hold.map(|h| h.spot)
    }

    fn guard_point(&mut self, bot: &mut Bot, around: Vec3, r: f32) -> Vec3 {
        let time = self.time;
        let ok = bot
            .roam_goal
            .map(|g| g.distance(around) < r + 1.0)
            .unwrap_or(false)
            && time < bot.roam_until;
        if !ok {
            bot.roam_until = time + 6.0;
            let a = self.rng.range(0.0, std::f32::consts::TAU);
            let rr = self.rng.range(1.5, r);
            let mut g = around + vec3(a.cos() * rr, 0.0, a.sin() * rr);
            if let Some(w) = self.nav.snap(g) {
                g = w;
            }
            bot.roam_goal = Some(g);
        }
        bot.roam_goal.unwrap()
    }
}

/// Random direction inside a cone of half-angle `a` around `dir`.
pub fn cone(rng: &mut Rng, dir: Vec3, a: f32) -> Vec3 {
    if a <= 0.0 {
        return dir;
    }
    let up = if dir.y.abs() > 0.95 { Vec3::X } else { Vec3::Y };
    let u = dir.cross(up).normalize();
    let v = dir.cross(u).normalize();
    let r = a * rng.f32().sqrt();
    let t = rng.range(0.0, std::f32::consts::TAU);
    (dir + u * (r * t.cos()) + v * (r * t.sin())).normalize()
}
