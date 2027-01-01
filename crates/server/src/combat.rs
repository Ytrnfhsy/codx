//! Shooting, damage, deaths, grenades, melee and killstreaks.

use crate::game::{Dest, Fire, Game, Grenade, Heli, PendingBlast, Player, WState};
use glam::{vec3, Vec3};
use toon_shared::ballistics::{trace_path, Ballistics, Path};
use toon_shared::consts::*;
use toon_shared::lang::{pick, t};
use toon_shared::protocol::{MatchState, ShotFx, S2C};
use toon_shared::ray::{ray_player, ray_sphere, Build, HitZone};
use toon_shared::tr;
use toon_shared::weapons::{Cause, Killstreak, Nade, WeaponId};
use toon_shared::{look_dir, Mode, Team};

/// Result of tracing one bullet.
pub enum Hit {
    None,
    Player(u8, f32, HitZone),
    Heli(usize, f32),
    Vehicle(usize, f32),
    Car(usize, f32),
}

/// A bullet in flight.
pub struct Bullet {
    pub owner: u8,
    pub weapon: WeaponId,
    pub team: Team,
    pub origin: Vec3,
    pub path: Path,
    /// When it left the barrel.
    pub fired: f64,
    /// Players are checked where the shooter saw them: this much in the past (negative).
    pub rewind: f64,
    /// Pieces of the path already checked.
    pub checked: usize,
    /// Which shot it belongs to (the pellets of a shotgun share one).
    pub shot: u32,
    /// Its tracer among this tick's shots.
    pub fx: Option<usize>,
    /// What is left of its force after the bodies it went through (1 = all).
    pub power: f32,
    /// The players it already went through.
    pub passed: Vec<u8>,
}

/// How much of a bullet's force is left after going through a body: a sniper or machine
/// gun round keeps a good part of it, a pistol round little, buckshot none; a vest (or a
/// helmet, for a head) takes more away. Below `MIN_PIERCE` it stays in the body.
pub fn body_pass(w: WeaponId, zone: HitZone, armor: u8, helmet: u8) -> f32 {
    use toon_shared::weapons::WeaponClass as C;
    let base = match w.def().class {
        C::Sniper => 0.6,
        C::Marksman => 0.55,
        C::Lmg => 0.5,
        // (a bolt goes in and stays; a rocket blows up)
        C::Launcher => 0.0,
        C::Rifle => 0.4,
        C::Smg => 0.2,
        C::Pistol if w == WeaponId::Revolver => 0.3,
        C::Pistol => 0.12,
        C::Shotgun => 0.0,
    };
    let worn = match zone {
        HitZone::Head => helmet,
        HitZone::Torso => armor,
        HitZone::Legs => 0,
    };
    base * (1.0 - 0.22 * worn.min(3) as f32)
}

/// Kills this close together make a double kill, a triple…
pub const MULTI_KILL_WINDOW: f64 = 4.0;
/// Bonus points for each kill of a run after the first.
const SCORE_MULTI: i32 = 25;
/// How much longer than the server saw a grenade's pin out a cook may be (s): the
/// network's jitter between the pin and the throw.
const COOK_SLACK: f32 = 0.15;

/// What a run of `n` quick kills is called.
pub fn multi_kill_name(n: u8) -> String {
    match n {
        2 => t("Подвійне вбивство!", "Double kill!").into(),
        3 => t("Потрійне вбивство!", "Triple kill!").into(),
        4 => t("Четверне вбивство!", "Quad kill!").into(),
        _ => toon_shared::tr!("Мультивбивство ×{n}!", "Multi kill ×{n}!"),
    }
}

/// Less force than this left after a body: the bullet stops there.
pub const MIN_PIERCE: f32 = 0.15;

/// Most bullets in the air at once.
const MAX_BULLETS: usize = 3000;

/// Radius of a helicopter's hit sphere.
const HELI_HIT_RADIUS: f32 = 2.6;

/// A knocked-down player's shield: the share of damage that gets through from the front
/// (within ~65° of where they look) and from anywhere else.
pub const DOWNED_SHIELD_FRONT: f32 = 0.15;
pub const DOWNED_SHIELD_REST: f32 = 0.5;
const DOWNED_SHIELD_COS: f32 = 0.42;

/// How far a shot's own moment may lie either side of what the shooter's ping and
/// interpolation explain (s): the spread of their lag. Further, and it is moved back
/// within: a stamp cannot reach for where a target was a moment longer (behind cover by
/// now) than the lag accounts for.
pub const SEEN_WINDOW: f64 = 0.05;
/// How much later than it was fired a shot may count as having come (s): two resends of a
/// lost datagram, and their spread.
pub const LATE_MAX: f64 = 0.3;
/// How much each input moves what we take our clock less the client's to be.
const CLOCK_FOLLOW: f64 = 0.05;
/// An input this far (s) from it: their clock was set again; start over from it.
const CLOCK_JUMP: f64 = 1.0;
/// A datagram found missing this long after a shot's moment (s) can have been the one
/// that held it: the next one has to come first (and the server sees it at its tick).
const MISSED_NEAR: f64 = 0.15;

impl Game {
    /// An input the client stamped `at` on its clock came now: how its clock goes with
    /// ours is the mean of such lately, the time on the way as it usually is included (the
    /// quickest would leave a shot that came late by the usual spread of the way up more
    /// than its loss made it).
    pub fn clock_sample(&mut self, id: u8, at: f64) {
        let now = self.time;
        let Some(p) = self.pm(id).filter(|_| at.is_finite()) else {
            return;
        };
        let sample = now - at;
        p.clock_off = Some(match p.clock_off {
            Some(o) if (sample - o).abs() < CLOCK_JUMP => o + (sample - o) * CLOCK_FOLLOW,
            _ => sample,
        });
    }

    /// A datagram from `id` was found missing just now (a later one came first).
    pub fn datagram_missed(&mut self, id: u8) {
        let now = self.time;
        if let Some(p) = self.pm(id) {
            p.missed.push_back(now);
            while p.missed.front().is_some_and(|t| *t < now - 1.0) {
                p.missed.pop_front();
            }
        }
    }

    /// How much later than it could have, a shot fired at `at` on the client's clock came
    /// (s, `LATE_MAX` at most). Only when a datagram of theirs went missing about then:
    /// otherwise it came as quickly as it could, and a client could claim any shot of its
    /// own was late to reach further back.
    pub fn shot_late(&self, id: u8, at: f64) -> f64 {
        let Some((p, off)) = self
            .p(id)
            .and_then(|p| Some((p, p.clock_off?)))
            .filter(|_| at.is_finite())
        else {
            return 0.0;
        };
        // when it would have come, as quickly as the others
        let due = at + off;
        let late = self.time - due;
        let lost = p
            .missed
            .iter()
            .any(|&t| t >= due - TICK_DT as f64 && t <= due + MISSED_NEAR);
        if lost {
            late.clamp(0.0, LATE_MAX)
        } else {
            0.0
        }
    }
    fn combat_allowed(&self) -> bool {
        matches!(self.state, MatchState::Warmup | MatchState::Playing)
    }

    /// Traces a bullet against the world, players (rewound to `t`) and helicopters.
    /// A bullet's flight: how far it got, what it hit, and the share of its damage left
    /// after the wood and cloth it went through on the way.
    pub fn trace(
        &self,
        shooter: Option<u8>,
        o: Vec3,
        d: Vec3,
        max: f32,
        t: f64,
    ) -> (f32, Hit, f32) {
        let (best, _, pierced) = self.world.bullet_trace(o, d, max);
        let (best, hit) = self.trace_targets(shooter, &[], o, d, best, (t, 0.0));
        let left = pierced
            .iter()
            .filter(|p| p.t < best)
            .filter_map(|p| p.mat.bullet_pass())
            .product();
        (best, hit, left)
    }

    /// The nearest player, helicopter or vehicle on a straight piece of a bullet's path,
    /// closer than `best`. Players are rewound to `when.0` and as much later as the
    /// bullet takes to come level with them, `when.1` seconds a metre.
    fn trace_targets(
        &self,
        shooter: Option<u8>,
        passed: &[u8],
        o: Vec3,
        d: Vec3,
        mut best: f32,
        when: (f64, f64),
    ) -> (f32, Hit) {
        let mut hit = Hit::None;
        // (not the car the shooter sits in, nor the others in it: they shoot out of it)
        let own = shooter.and_then(|s| self.seat_of(s)).map(|s| s.0);
        for p in self.players.iter().flatten() {
            if !p.alive || Some(p.id) == shooter || passed.contains(&p.id) {
                continue;
            }
            if own.is_some() && self.seat_of(p.id).map(|s| s.0) == own {
                continue;
            }
            // far from this piece of the path (rewinding moves nobody more than a few metres)
            let rel = p.body.pos - o;
            let along = rel.dot(d).clamp(0.0, best);
            if (rel - d * along).length_squared() > 36.0 {
                continue;
            }
            let (pos, yaw, stance) = p.rewound(when.0 + along as f64 * when.1);
            if let Some((dist, zone)) = ray_player(
                o,
                d,
                pos,
                yaw,
                (p.build(self.mode, self.sides), stance),
                best,
            ) {
                if dist < best {
                    best = dist;
                    hit = Hit::Player(p.id, dist, zone);
                }
            }
        }
        for (i, h) in self.helis.iter().enumerate() {
            if let Some(dist) = ray_sphere(o, d, h.pos, HELI_HIT_RADIUS) {
                if dist < best {
                    best = dist;
                    hit = Hit::Heli(i, dist);
                }
            }
        }
        for (i, v) in self.vehicles.iter().enumerate() {
            let (c, r) = v.sphere();
            if let Some(dist) = ray_sphere(o, d, c, r) {
                if dist < best {
                    best = dist;
                    hit = Hit::Vehicle(i, dist);
                }
            }
        }
        for (i, c) in self.cars.iter().enumerate() {
            if Some(i) == own {
                continue;
            }
            let (cc, r) = c.sphere();
            if let Some(dist) = ray_sphere(o, d, cc, r) {
                if dist < best {
                    best = dist;
                    hit = Hit::Car(i, dist);
                }
            }
        }
        (best, hit)
    }

    pub fn fire(&mut self, id: u8, weapon: WeaponId, origin: Vec3, dirs: &[Vec3]) {
        self.fire_drawn(id, weapon, origin, dirs, 1.0);
    }

    /// A shot; `draw` is how far a bow was drawn (the server allows no more than the time
    /// since the last shot gave).
    pub fn fire_drawn(&mut self, id: u8, weapon: WeaponId, origin: Vec3, dirs: &[Vec3], draw: f32) {
        self.fire_seen(id, weapon, origin, dirs, draw, None, None);
    }

    /// A shot from a client that showed the world at tick `seen` (fractional) when it
    /// fired, and came `late` (s, `shot_late`): hit checks rewind to then, within
    /// `SEEN_WINDOW` of what its ping and interpolation explain (and the lateness), the
    /// server's `max_rewind` at most. Without it, by the ping and the interpolation.
    pub fn fire_seen(
        &mut self,
        id: u8,
        weapon: WeaponId,
        origin: Vec3,
        dirs: &[Vec3],
        draw: f32,
        seen: Option<(f64, f64)>,
        pull: Option<u16>,
    ) {
        if !self.combat_allowed() {
            return;
        }
        let time = self.time;
        let Some(cur) = self.p(id).map(|p| p.weapon().id) else {
            return;
        };
        // the driver keeps both hands on the wheel
        if matches!(self.seat_of(id), Some((_, 0))) {
            return;
        }
        // not with the weapon put away, nor before it is out again (a little early is the
        // network's jitter between the input that drew it and the shot)
        let draw_time = (self.tuning.movement.draw_time - 0.15).max(0.0) as f64;
        if self
            .p(id)
            .is_some_and(|p| p.holstered || time < p.drawn_at + draw_time)
        {
            return;
        }
        // nobody shoots while skydiving or swimming
        if self.p(id).is_some_and(|p| {
            p.body.chute != toon_shared::physics::Chute::None || p.body.swimming(&self.world)
        }) {
            return;
        }
        let cur_mag = self.tuning.weapon(cur).mag;
        let def = self.tuning.weapon(weapon).clone();
        // (a bot sees a person as late as their lag: its shot is judged in that world too, as
        // a person's is in the one their client showed)
        let bot_target_lag = self
            .p(id)
            .filter(|p| p.is_bot())
            .and_then(|p| p.bot.as_ref()?.target())
            .and_then(|t| self.p(t))
            .map(|t| t.rewind(self.cfg.max_rewind));
        let Some(p) = self.players[id as usize].as_mut() else {
            return;
        };
        let cur_mag = p.mag_cap(cur_mag);
        let quiet = p.suppressed() || weapon.silent();
        // The client finishes reloads/switches by its own clock, which runs ahead of ours by
        // roughly the one-way latency; accept shots that arrive slightly "early".
        let slack = (p.ping * 0.5 + 0.12).min(0.35) as f64;
        if let Some(end) = p.reload_end {
            if time >= end - slack {
                let w = p.weapon_mut();
                let take = cur_mag.saturating_sub(w.mag).min(w.reserve);
                w.mag += take;
                w.reserve -= take;
                p.reload_end = None;
            } else {
                return;
            }
        }
        if !p.alive
            || p.downed
            || p.weapon().id != weapon
            || p.weapon().mag == 0
            || time < p.switch_end - slack
        {
            return;
        }
        if p.shot_budget < 0.8 {
            return;
        }
        // single shots (and a semi-automatic gun): one per pull of the trigger; a burst
        // its shots; a person's pulls are counted, a bot's not
        let modes = toon_shared::weapons::FireMode::modes(weapon.def().class, def.auto, def.burst);
        let per_pull = p.fire_mode(weapon).effective(&modes).per_pull(def.burst);
        if let (Some(pull), Some(n)) = (pull, per_pull) {
            if p.pull.0 == pull && p.pull.1 >= n {
                return;
            }
        }
        // invulnerable players can't attack (they must drop the protection first)
        if time < p.protected_until {
            return;
        }
        // weapons need a moment to come up after sprinting (heavier ones longer)
        if time - p.last_sprint < (def.sprint_out_time * 0.5) as f64 {
            return;
        }
        p.shot_budget -= 1.0;
        if let Some(pull) = pull {
            p.pull = if p.pull.0 == pull {
                (pull, p.pull.1.saturating_add(1))
            } else {
                (pull, 1)
            };
        }
        let draw_time = weapon.draw_time();
        let (speed, force) = if draw_time > 0.0 {
            // the string is drawn after the arrow is nocked: no sooner than the reload
            // (or the previous shot) let it start
            let nocked = (p.last_shot + def.reload_time as f64).max(p.switch_end);
            let since = (time - nocked) as f32 + slack as f32;
            let d = if draw.is_finite() { draw } else { 0.0 };
            WeaponId::draw_power(d.min(since / draw_time))
        } else {
            (1.0, 1.0)
        };
        // shooting puts the medkit away
        p.inv.healing = 0.0;
        p.weapon_mut().mag -= 1;
        p.last_shot = time;
        let eye = p.eye();
        let look = look_dir(p.yaw, p.pitch);
        let origin = if origin.is_finite() && origin.distance(eye) < 1.2 {
            origin
        } else {
            eye
        };
        let max_angle =
            (def.hip_spread.max(def.ads_spread) * 2.0 + def.move_spread + 12.0).to_radians();
        let max = self.cfg.max_rewind;
        let lag = bot_target_lag.unwrap_or_else(|| p.rewind(max));
        let rewind = match seen.filter(|(t, l)| t.is_finite() && l.is_finite() && !p.is_bot()) {
            Some((t, late)) => ((self.tick as f64 - t) * TICK_DT as f64)
                .clamp(
                    (lag + late - SEEN_WINDOW).max(0.0),
                    lag + late + SEEN_WINDOW,
                )
                .min(max as f64),
            None => lag,
        };
        let team = p.team;
        let t = time - rewind;

        let mut b = Ballistics::of(weapon);
        b.velocity *= speed;
        b.max_range *= speed;
        let mut fired = 0;
        for (k, d) in dirs.iter().take(def.pellets.max(1) as usize).enumerate() {
            if !d.is_finite() || d.length_squared() < 0.5 {
                continue;
            }
            let d = d.normalize();
            if d.dot(look).clamp(-1.0, 1.0).acos() > max_angle {
                continue;
            }
            let path = trace_path(&self.world, origin, d, &b);
            // the first pellets show a tracer to where the bullet ends up
            let fx = (k < 3).then(|| {
                self.shots.push(ShotFx {
                    id,
                    weapon,
                    from: origin.to_array(),
                    to: path.end().to_array(),
                    flesh: false,
                    quiet,
                    seq: 0,
                });
                self.shots.len() - 1
            });
            fired += 1;
            if self.bullets.len() < MAX_BULLETS {
                self.bullets.push(Bullet {
                    owner: id,
                    weapon,
                    team,
                    origin,
                    path,
                    // it covers its first tick of flight at once: point blank is instant
                    fired: time - TICK_DT as f64,
                    rewind: t - time,
                    checked: 0,
                    shot: self.shot_serial,
                    fx,
                    power: force,
                    passed: Vec::new(),
                });
            }
        }
        self.shot_serial = self.shot_serial.wrapping_add(1);
        if let Some(p) = self.pm(id) {
            if fired > 0 {
                p.shots_fired += 1;
            }
        }
        self.update_bullets();
    }

    /// Moves every bullet in flight along its path and applies what it hits.
    pub fn update_bullets(&mut self) {
        if self.bullets.is_empty() {
            return;
        }
        let time = self.time;
        // (bullet, what it hit, how far along, its force there)
        let mut hits: Vec<(usize, Hit, f32, f32)> = Vec::new();
        let mut done: Vec<usize> = Vec::new();
        // bullets that went on through somebody: their force and whom they went through
        let mut through: Vec<(usize, f32, Vec<u8>)> = Vec::new();
        // bullets that stopped in something (their tracers end there)
        let mut stuck: Vec<usize> = Vec::new();
        // where each stopped one stopped, and whether in a body
        let mut stops: Vec<(usize, f32)> = Vec::new();
        // how far along its path each one has been checked now
        let mut progress: Vec<usize> = Vec::with_capacity(self.bullets.len());
        for (bi, bl) in self.bullets.iter().enumerate() {
            // players are where the shooter saw them, moved on by the time the bullet
            // takes to each piece of its path (`fired` is a tick early: point blank is
            // instant)
            let seen = bl.fired + TICK_DT as f64 + bl.rewind;
            // ...as far as that is known by now: a piece the bullet gets to later than
            // the world has come waits for a tick (else the players on it would be taken
            // where they are now, not where they will be then)
            let known = ((time - seen) / toon_shared::ballistics::STEP as f64 + 1e-6).floor();
            let upto = bl
                .path
                .piece_at((time - bl.fired) as f32)
                .min(known.max(0.0) as usize)
                .max(bl.checked);
            progress.push(upto);
            let mut i = bl.checked;
            let mut stopped = false;
            let mut power = bl.power;
            let mut passed = bl.passed.clone();
            let pierced_before = passed.len();
            'pieces: while i < upto {
                let (a, c) = (bl.path.points[i], bl.path.points[i + 1]);
                let seg = c - a;
                let len = seg.length();
                // one piece can hold several bodies one behind another
                // (each piece is `STEP` of flight)
                let at = seen + (i as f32 * toon_shared::ballistics::STEP) as f64;
                let per_m = toon_shared::ballistics::STEP as f64 / len.max(1e-4) as f64;
                while len > 1e-4 && passed.len() < 8 {
                    let (dist, hit) =
                        self.trace_targets(Some(bl.owner), &passed, a, seg / len, len, (at, per_m));
                    match hit {
                        Hit::None => break,
                        Hit::Player(v, _, zone) => {
                            hits.push((bi, hit, bl.path.dist[i] + dist, power));
                            let (armor, helmet) = self.p(v).map_or((0, 0), |p| {
                                (
                                    if p.inv.armor_hp > 0.0 { p.inv.armor } else { 0 },
                                    if p.inv.helmet_hp > 0.0 {
                                        p.inv.helmet
                                    } else {
                                        0
                                    },
                                )
                            });
                            power *= body_pass(bl.weapon, zone, armor, helmet);
                            passed.push(v);
                            // (a rocket goes off on the first body it meets)
                            if power < MIN_PIERCE || bl.weapon.blast().is_some() {
                                stops.push((bi, bl.path.dist[i] + dist));
                                stopped = true;
                                break 'pieces;
                            }
                        }
                        _ => {
                            hits.push((bi, hit, bl.path.dist[i] + dist, power));
                            stops.push((bi, bl.path.dist[i] + dist));
                            stopped = true;
                            break 'pieces;
                        }
                    }
                }
                i += 1;
            }
            if stopped {
                stuck.push(bi);
            }
            if stopped || upto + 1 >= bl.path.points.len() {
                done.push(bi);
            } else if passed.len() > pierced_before {
                through.push((bi, power, passed));
            }
        }
        for (bl, upto) in self.bullets.iter_mut().zip(progress) {
            bl.checked = upto;
        }
        for (bi, power, passed) in through {
            let bl = &mut self.bullets[bi];
            bl.power = power;
            bl.passed = passed;
        }
        // pellets of one shot that hit the same player add up into one hit
        let mut per_victim: Vec<(u8, u8, WeaponId, f32, bool, Vec3)> = Vec::new();
        let mut counted: Vec<(u8, u32)> = Vec::new();
        let mut heli_dmg: Vec<(u8, Team, usize, f32)> = Vec::new();
        let mut vehicle_dmg: Vec<(u8, usize, f32)> = Vec::new();
        let mut car_dmg: Vec<(u8, usize, f32)> = Vec::new();
        for (bi, hit, dist, power) in hits {
            let bl = &self.bullets[bi];
            let def = self.tuning.weapon(bl.weapon);
            let left = bl.path.left_at(dist);
            let base = def.damage_at(dist) * left * power;
            let point = bl.path.point_at(dist);
            // the tracer of a shot fired this tick ends where it really hit
            if let Some(i) = bl
                .fx
                .filter(|_| time - bl.fired <= TICK_DT as f64 + 1e-6 && stuck.contains(&bi))
            {
                if let Some(s) = self.shots.get_mut(i) {
                    s.to = point.to_array();
                    s.flesh = matches!(hit, Hit::Player(..));
                }
            }
            match hit {
                Hit::Player(v, _, zone) => {
                    let head = match self.players[v as usize]
                        .as_ref()
                        .map(|p| p.build(self.mode, self.sides))
                    {
                        Some(Build::Big) => toon_shared::arcade::BIG_HEAD,
                        _ => def.head_mult,
                    };
                    let dmg = base * zone.mult(head);
                    if !counted.contains(&(bl.owner, bl.shot)) {
                        counted.push((bl.owner, bl.shot));
                    }
                    match per_victim.iter_mut().find(|e| e.0 == bl.owner && e.1 == v) {
                        Some(e) => {
                            e.3 += dmg;
                            e.4 |= zone == HitZone::Head;
                        }
                        None => per_victim.push((
                            bl.owner,
                            v,
                            bl.weapon,
                            dmg,
                            zone == HitZone::Head,
                            bl.origin,
                        )),
                    }
                }
                Hit::Heli(i, _) => heli_dmg.push((bl.owner, bl.team, i, base)),
                Hit::Vehicle(i, _) => vehicle_dmg.push((bl.owner, i, base)),
                Hit::Car(i, _) => car_dmg.push((bl.owner, i, base)),
                Hit::None => {}
            }
        }
        // where rockets go off and big rounds knock pieces out of walls
        let mut booms: Vec<(Vec3, WeaponId, u8)> = Vec::new();
        let mut chips: Vec<(Vec3, f32)> = Vec::new();
        for &bi in &done {
            let bl = &self.bullets[bi];
            let in_body = stops.iter().find(|s| s.0 == bi);
            let stop = match in_body {
                Some(&(_, d)) => bl.path.point_at(d),
                None => bl.path.end(),
            };
            if bl.weapon.blast().is_some() {
                // (back off the wall a little: the blast is on our side of it)
                let back = (bl.path.end() - bl.origin).normalize_or_zero() * 0.3;
                booms.push((stop - back, bl.weapon, bl.owner));
            } else if bl.weapon.chips() > 0.0 && bl.path.hit_world && in_body.is_none() {
                chips.push((bl.path.end(), bl.weapon.chips()));
            }
        }
        done.sort_unstable();
        for bi in done.into_iter().rev() {
            self.bullets.swap_remove(bi);
        }
        for (owner, _) in counted {
            if let Some(p) = self.pm(owner) {
                p.shots_hit += 1;
            }
        }
        for (owner, v, weapon, dmg, head, origin) in per_victim {
            self.damage(v, Some(owner), dmg, Cause::Weapon(weapon), head, origin);
        }
        for (pos, weapon, owner) in booms {
            if let Some((radius, dmg)) = weapon.blast() {
                self.explode(pos, radius, dmg, Some(owner), Cause::Weapon(weapon), false);
            }
        }
        for (pos, r) in chips {
            self.break_things(pos, r, false);
        }
        for (owner, i, dmg) in vehicle_dmg {
            self.damage_vehicle(i, dmg, Some(owner));
        }
        for (owner, i, dmg) in car_dmg {
            self.damage_car(i, dmg, Some(owner));
        }
        for (owner, team, i, dmg) in heli_dmg {
            if let Some(h) = self.helis.get_mut(i) {
                if h.team != team || self.cfg.friendly_fire {
                    h.hp -= dmg;
                    self.outbox.push((
                        Dest::One(owner),
                        S2C::HitConfirm {
                            kill: false,
                            headshot: false,
                        },
                        true,
                    ));
                }
            }
        }
    }

    /// Applies damage. `from` is where the damage came from (for the indicator).
    pub fn damage(
        &mut self,
        victim: u8,
        attacker: Option<u8>,
        amount: f32,
        cause: Cause,
        headshot: bool,
        from: Vec3,
    ) {
        // your own killstreak never hurts you (the pilot often stands right under it)
        if attacker == Some(victim)
            && matches!(
                cause,
                Cause::Drop | Cause::Artillery | Cause::Fpv | Cause::Nrk | Cause::Airstrike
            )
        {
            return;
        }
        let ff = self.cfg.friendly_fire;
        let solo = self.mode.solo();
        let time = self.time;
        let friends = attacker.is_some_and(|a| a != victim && self.allied_ids(a, victim));
        // battle royale squads: a knock-down instead of death while a squadmate still stands
        let can_knock = solo
            && self.p(victim).is_some_and(|v| {
                v.squad != 0
                    && !v.downed
                    && self
                        .players
                        .iter()
                        .flatten()
                        .any(|o| o.id != victim && o.squad == v.squad && o.alive && !o.downed)
            });
        let boosted = self.arcade_damage(victim, attacker, amount, cause, headshot);
        let Some(v) = self.pm(victim) else { return };
        if !v.alive {
            return;
        }
        // spawn protection: nothing but falling out of the world hurts
        if time < v.protected_until && !matches!(cause, Cause::Fall | Cause::World) {
            return;
        }
        if friends && !ff {
            return;
        }
        let mut amount = boosted;
        // battle royale: the vest takes part of a body hit, the helmet part of a head
        // hit, while they last
        if solo && !v.downed && !matches!(cause, Cause::Zone | Cause::Fall | Cause::World) {
            amount = v.inv.soak(amount, headshot);
            v.inv.healing = 0.0;
        }
        // knocked down: a shield in their hands takes most of what comes from the front,
        // and the rest of them is harder to finish off too
        if v.downed && !matches!(cause, Cause::Zone | Cause::Fall | Cause::World) {
            let to = from - v.body.pos;
            let facing = look_dir(v.yaw, 0.0);
            let front = vec3(to.x, 0.0, to.z)
                .normalize_or_zero()
                .dot(vec3(facing.x, 0.0, facing.z).normalize_or_zero());
            amount *= if front > DOWNED_SHIELD_COS {
                DOWNED_SHIELD_FRONT
            } else {
                DOWNED_SHIELD_REST
            };
        }
        let dealt = amount.min(v.hp.max(0.0));
        v.hp -= amount;
        // a hurt player lets go of what they held the use key on
        v.hold = None;
        // knocked down: on the ground with a fresh pool of "bleeding" health
        if v.hp <= 0.0 && can_knock && cause != Cause::World {
            v.downed = true;
            v.downed_by = attacker.filter(|a| *a != victim);
            v.hp = crate::br::DOWNED_HP;
            v.revive = 0.0;
            v.reload_end = None;
            v.inv.healing = 0.0;
            v.body.stance = toon_shared::physics::Stance::Prone;
            v.last_damage = time;
            let name = v.name.clone();
            let vpos = v.body.pos;
            self.say(Dest::One(victim), || S2C::Center {
                text: t(
                    "Тебе поранено! Повзи в укриття — напарник може підняти",
                    "You are down! Crawl to cover — a squadmate can pick you up",
                )
                .into(),
                secs: 3.0,
            });
            if let Some(a) = attacker.filter(|a| *a != victim) {
                let far = self.p(a).map_or(0.0, |k| k.body.pos.distance(vpos));
                if let Some(v) = self.pm(victim) {
                    v.downed_dist = far.round().min(9999.0) as u16;
                }
                if let Some(ap) = self.pm(a) {
                    ap.br_dmg += dealt;
                    ap.ms.knocks += 1;
                }
                self.send(
                    a,
                    S2C::HitConfirm {
                        kill: false,
                        headshot,
                    },
                );
                self.say(Dest::One(a), || S2C::Center {
                    text: tr!("Поранено: {name}", "Knocked down: {name}"),
                    secs: 1.5,
                });
            }
            return;
        }
        v.last_damage = time;
        if let Some(a) = attacker {
            if a != victim {
                v.attackers.retain(|e| e.0 != a);
                v.attackers.push((a, time));
            }
        }
        let dead = v.hp <= 0.0;
        if let Some(b) = v.bot.as_mut() {
            if let Some(a) = attacker {
                b.on_damaged(a, from);
            }
        }
        self.send(
            victim,
            S2C::Damaged {
                from: from.to_array(),
                amount,
            },
        );
        if let Some(a) = attacker {
            if a != victim {
                if solo && !friends {
                    if let Some(ap) = self.pm(a) {
                        ap.br_dmg += dealt;
                    }
                }
                self.send(
                    a,
                    S2C::HitConfirm {
                        kill: dead,
                        headshot,
                    },
                );
            }
        }
        if dead {
            self.kill(victim, attacker, cause, headshot);
        }
    }

    pub fn kill(&mut self, victim: u8, attacker: Option<u8>, cause: Cause, headshot: bool) {
        let time = self.time;
        let delay = self.respawn_delay() as f64;
        let warmup = self.br_warmup();
        let Some(v) = self.pm(victim) else { return };
        if !v.alive {
            return;
        }
        let dropped = *v.weapon();
        // a knocked-down player who bleeds out or is finished: the knock-down earns the kill
        let bled = attacker.is_none() && v.downed && v.downed_by.is_some();
        let attacker = match (attacker, v.downed_by) {
            (None, Some(d)) if v.downed => Some(d),
            (a, _) => a,
        };
        v.killed_by = attacker.filter(|a| *a != victim);
        let downed_dist = v.downed_dist;
        v.downed = false;
        v.downed_by = None;
        v.revive = 0.0;
        let vpos_now = v.body.pos;
        v.alive = false;
        v.hp = 0.0;
        v.deaths += 1;
        v.streak = 0;
        v.reload_end = None;
        v.respawn_at = time + delay;
        v.history.clear();
        let vpos = v.body.pos;
        let vteam = v.team;
        let vsquad = v.squad;
        let mut dist = 0u16;
        if let Some(a) = attacker.filter(|a| *a != victim) {
            let far = self.p(a).map_or(0.0, |k| k.body.pos.distance(vpos_now));
            // (bled out: as far as the shot that knocked them down)
            dist = if bled {
                downed_dist
            } else {
                far.round().min(9999.0) as u16
            };
            let far = if bled { downed_dist as f32 } else { far };
            if let Some(k) = self.pm(a) {
                k.br_longest = k.br_longest.max(far);
            }
            // a new longest kill on this server: everybody hears of it at once (not in
            // the battle royale's warm-up: nothing there counts)
            let human = self.p(a).is_some_and(|k| !k.is_bot()) && !warmup;
            if human && far >= 60.0 && far > self.record_longest {
                self.record_longest = far;
                let name = self.p(a).map(|k| k.name.clone()).unwrap_or_default();
                self.announce(vec![crate::stats::News(tr!(
                    "★ Новий рекорд сервера: {} — вбивство з {:.0} м",
                    "★ New server record: {} — a kill from {:.0} m",
                    name,
                    far
                ))]);
            }
        }
        // the battle royale's moments: a kill from afar, the last of a squad, and the
        // latest kill (the round's last shot, once it is over)
        if self.mode == Mode::Br && self.br.running && !warmup {
            if let Some(a) = attacker.filter(|a| *a != victim) {
                self.br_kill_moments(a, victim, dist as f32, cause, vsquad);
            }
        }
        let Some(v) = self.pm(victim) else { return };
        let vname = v.name.clone();
        let assist_list: Vec<u8> = v
            .attackers
            .iter()
            .filter(|e| time - e.1 < 10.0 && Some(e.0) != attacker)
            .map(|e| e.0)
            .collect();
        v.attackers.clear();
        self.recent_deaths.push((vpos, time));
        self.drop_bomb_if_carrier(victim);
        // (battle royale: the rounds are in the inventory, which drops by itself)
        let dropped = if self.mode.solo() {
            WState {
                reserve: 0,
                ..dropped
            }
        } else {
            dropped
        };
        if self.state != MatchState::PostMatch && self.mode == Mode::Br && self.br.running {
            // battle royale: the guns go in the death box with the rest
            let guns: Vec<WState> = self
                .p(victim)
                .map(|v| {
                    v.weapons
                        .iter()
                        .enumerate()
                        .filter(|(k, _)| !v.is_empty(*k))
                        .map(|(_, w)| WState { reserve: 0, ..*w })
                        .collect()
                })
                .unwrap_or_default();
            if !guns.is_empty() {
                let b = self.br_box_of(victim);
                self.br.boxes[b].guns.extend(guns);
            }
        } else if self.state != MatchState::PostMatch && !warmup && self.mode != Mode::Gun {
            self.drop_weapon(dropped, vpos);
            // battle royale: everything they carried is up for grabs
            if self.mode.solo() {
                let other = self
                    .p(victim)
                    .and_then(|v| v.weapons.iter().find(|w| w.id != dropped.id).copied());
                let other_empty = self.p(victim).is_some_and(|v| {
                    v.weapons
                        .iter()
                        .position(|w| w.id != dropped.id)
                        .is_some_and(|k| v.is_empty(k))
                });
                if let Some(w) = other.filter(|_| !other_empty) {
                    self.drop_weapon(WState { reserve: 0, ..w }, vpos + vec3(0.6, 0.0, 0.3));
                }
            }
        }

        let solo = self.mode.solo();
        let streaks_on = !solo && self.mode != Mode::Gun;
        let mut killer_name = String::new();
        let mut killer_team = Team::Spectator;
        let counts = self.state == MatchState::Playing;
        if let Some(a) = attacker {
            if a != victim {
                let mut reward: Option<Killstreak> = None;
                let streaks = self.tuning.streaks.clone();
                let mut popup = None;
                let mut multi = None;
                if let Some(k) = self.pm(a) {
                    killer_name = k.name.clone();
                    killer_team = k.team;
                    if k.team != vteam || solo && !(vsquad != 0 && k.squad == vsquad) {
                        k.kills += 1;
                        k.streak += 1;
                        k.multi = if time - k.multi_at <= MULTI_KILL_WINDOW {
                            k.multi.saturating_add(1)
                        } else {
                            1
                        };
                        k.multi_at = time;
                        if k.multi >= 2 {
                            k.score += SCORE_MULTI;
                            multi = Some((k.multi, k.name.clone()));
                        }
                        let pts = SCORE_KILL + if headshot { SCORE_HEADSHOT_BONUS } else { 0 };
                        k.score += pts;
                        popup = Some((
                            pts,
                            if headshot {
                                ("Хедшот!", "Headshot!")
                            } else {
                                ("Вбивство", "Kill")
                            },
                        ));
                        // no killstreaks in the battle royale, for a siege's attackers or
                        // where only the ladder's guns count
                        if streaks_on && k.arcade.foe.is_none() {
                            reward = Killstreak::for_streak(k.streak, &streaks);
                        }
                        if let Some(r) = reward {
                            if !k.rewards.contains(&r) {
                                k.rewards.push(r);
                            }
                        }
                    } else {
                        k.score -= SCORE_KILL;
                    }
                }
                if let Some((pts, text)) = popup {
                    self.say(Dest::One(a), || S2C::ScorePopup {
                        points: pts,
                        text: pick(text).into(),
                    });
                    if let Some((n, name)) = multi {
                        self.say(Dest::One(a), || S2C::ScorePopup {
                            points: SCORE_MULTI,
                            text: multi_kill_name(n),
                        });
                        self.say(Dest::One(a), || S2C::Center {
                            text: multi_kill_name(n).to_uppercase(),
                            secs: 2.0,
                        });
                        // three and more: everybody hears of it
                        if n >= 3 {
                            let text = toon_shared::tr!(
                                "★ {name}: {}",
                                "★ {name}: {}",
                                multi_kill_name(n)
                            );
                            self.announce(vec![crate::stats::News(text)]);
                        }
                    }
                    // (a spectator's kill, as by a leftover grenade, counts for no side)
                    if counts && self.mode == Mode::Tdm && killer_team.is_playing() {
                        self.scores[killer_team.index()] += 1;
                    }
                }
                if let Some(r) = reward {
                    self.send(a, S2C::StreakReady(r));
                }
            }
        }
        for aid in assist_list {
            if let Some(p) = self.pm(aid) {
                if p.team != vteam || solo {
                    p.assists += 1;
                    p.score += SCORE_ASSIST;
                    self.say(Dest::One(aid), || S2C::ScorePopup {
                        points: SCORE_ASSIST,
                        text: t("Допомога", "Assist").into(),
                    });
                }
            }
        }
        let line = if killer_name.is_empty() || attacker == Some(victim) {
            format!("{vname} загинув ({})", cause.name())
        } else {
            format!("{killer_name} [{}] {vname}", cause.name())
        };
        self.logf(line);
        // (the gun's sight and attachments, for the killcam)
        let gear = match cause {
            Cause::Weapon(w) => attacker
                .and_then(|a| self.p(a))
                .filter(|k| k.weapon().id == w)
                .map(|k| k.gear())
                .unwrap_or_default(),
            _ => Default::default(),
        };
        if !warmup {
            self.record_fight(victim, attacker, cause, headshot, dist as f32);
            self.note_for_awards(victim, attacker, cause, headshot, dist as f32);
        }
        self.br_clip_kill(toon_shared::protocol::ClipKill {
            t: self.time,
            killer: attacker,
            victim,
            cause,
            headshot,
            gear,
        });
        self.broadcast(S2C::Kill {
            killer: attacker,
            victim,
            cause,
            headshot,
            killer_name,
            victim_name: vname,
            killer_team,
            victim_team: vteam,
            dist,
            gear,
        });

        if counts && self.mode == Mode::Tdm {
            for t in [Team::Allies, Team::Axis] {
                if self.scores[t.index()] >= self.cfg.tdm.score_limit {
                    self.end_match(Some(t), ("Досягнуто ліміту очок", "Score limit reached"));
                    break;
                }
            }
        }
        if counts && self.mode == Mode::Sab && self.overtime {
            self.check_elimination();
        }
        if self.mode == Mode::Br {
            self.br_on_death(victim);
        }
        self.arcade_kill(victim, attacker, cause);
    }

    /// What the awards at the match's end count (bots too).
    fn note_for_awards(
        &mut self,
        victim: u8,
        attacker: Option<u8>,
        cause: Cause,
        headshot: bool,
        dist: f32,
    ) {
        let Some(a) = attacker.filter(|a| *a != victim) else {
            return;
        };
        if self.allied_ids(a, victim) {
            return;
        }
        let Some(p) = self.pm(a) else { return };
        let claws = p.arcade.foe == Some(toon_shared::arcade::Foe::Zombie);
        let m = &mut p.ms;
        m.headshots += headshot as u16;
        m.best_streak = m.best_streak.max(p.streak);
        if let Cause::Weapon(w) = cause {
            if dist > m.longest {
                m.longest = dist;
                m.longest_with = Some(w);
            }
            if matches!(w, WeaponId::Bow | WeaponId::Crossbow) {
                m.arrow_kills += 1;
            }
            if w == WeaponId::Rpg7 {
                m.blast_kills += 1;
            }
        }
        match cause {
            // (a zombie has claws, not a knife)
            Cause::Knife => m.knife_kills += !claws as u16,
            Cause::Grenade
            | Cause::Fire
            | Cause::Airstrike
            | Cause::Artillery
            | Cause::Fpv
            | Cause::Drop
            | Cause::Nrk => m.blast_kills += 1,
            _ => {}
        }
    }

    /// A death in the admin's player records: the victim's, and the killer's kill (not a
    /// team kill).
    fn record_fight(
        &mut self,
        victim: u8,
        attacker: Option<u8>,
        cause: Cause,
        headshot: bool,
        dist: f32,
    ) {
        if let Some(k) = self
            .p(victim)
            .filter(|p| !p.is_bot())
            .map(|p| p.stats_key())
        {
            let own = attacker.is_none_or(|a| a == victim);
            let f = self.registry.fight(&k);
            f.deaths += 1;
            if own {
                f.suicides += 1;
            }
            *f.killed_by.entry(cause.name().to_string()).or_default() += 1;
        }
        let Some(a) = attacker.filter(|a| *a != victim) else {
            return;
        };
        if self.allied_ids(a, victim) {
            return;
        }
        let Some((k, multi, streak)) = self
            .p(a)
            .filter(|p| !p.is_bot())
            .map(|p| (p.stats_key(), p.multi, p.streak))
        else {
            return;
        };
        let f = self.registry.fight(&k);
        f.kills += 1;
        f.headshots += headshot as u32;
        match cause {
            Cause::Knife => f.knife_kills += 1,
            Cause::Grenade | Cause::Fire => f.grenade_kills += 1,
            Cause::Airstrike
            | Cause::Helicopter
            | Cause::Artillery
            | Cause::Fpv
            | Cause::Drop
            | Cause::Nrk => f.streak_kills += 1,
            _ => {}
        }
        f.longest = f.longest.max(dist);
        f.best_streak = f.best_streak.max(streak);
        if multi >= 2 {
            f.multi[(multi as usize - 2).min(3)] += 1;
        }
        *f.by_weapon.entry(cause.name().to_string()).or_default() += 1;
    }

    pub fn start_reload(&mut self, id: u8) {
        let time = self.time;
        let Some(cur) = self.p(id).map(|p| p.weapon().id) else {
            return;
        };
        let def = self.tuning.weapon(cur).clone();
        let Some(p) = self.players[id as usize].as_mut() else {
            return;
        };
        if !p.alive || p.reload_end.is_some() {
            return;
        }
        if p.weapon().mag >= p.mag_cap(def.mag) || p.weapon().reserve == 0 {
            return;
        }
        p.reload_end = Some(
            time + (def.reload_time * toon_shared::arcade::reload_mult(&p.arcade.deck)) as f64
                - 0.05,
        );
    }

    pub fn switch_weapon(&mut self, id: u8, slot: u8) {
        let time = self.time;
        let Some(next) = self.p(id).map(|p| p.weapons[slot as usize & 1].id) else {
            return;
        };
        let swap = self.tuning.weapon(next).swap_time;
        let Some(p) = self.players[id as usize].as_mut() else {
            return;
        };
        if !p.alive || slot > 1 || slot == p.slot {
            return;
        }
        p.slot = slot;
        p.reload_end = None;
        p.switch_end = time + swap as f64;
        p.shot_budget = p.shot_budget.min(1.0);
    }

    /// A bot's grenade: the lethal one (`tactical`: the smoke or flashbang) its loadout
    /// carries, or in the battle royale a frag (a smoke). Its cook is its own business.
    pub fn throw_grenade(&mut self, id: u8, origin: Vec3, dir: Vec3, cook: f32, tactical: bool) {
        let Some(p) = self.p(id) else { return };
        let nade = match (self.mode == Mode::Br, tactical) {
            (true, false) => Nade::Frag,
            (true, true) => Nade::Smoke,
            (false, false) => Nade::of_lethal(p.loadout.lethal),
            (false, true) => Nade::of_tactical(p.loadout.tactical),
        };
        self.throw_from_hand(id, origin, dir, nade, cook, true);
    }

    /// How many of `nade` a player carries (None: not this life's kind).
    fn nades_left(mode: Mode, p: &mut Player, nade: Nade) -> Option<&mut u8> {
        if mode == Mode::Br {
            return Some(match nade {
                Nade::Frag => &mut p.grenades,
                Nade::Smoke => &mut p.smokes,
                Nade::Molotov => &mut p.inv.molotovs,
                Nade::Flash => &mut p.inv.flashes,
            });
        }
        if nade == Nade::of_lethal(p.loadout.lethal) {
            Some(&mut p.grenades)
        } else if nade == Nade::of_tactical(p.loadout.tactical) {
            Some(&mut p.smokes)
        } else {
            None
        }
    }

    /// A grenade's pin out: its fuse runs from now on the server's clock (`throw_nade`
    /// holds the cook to it, `update_cooks` sets it off in the hand once it runs out).
    pub fn pull_pin(&mut self, id: u8, nade: Nade) {
        let (time, mode, allowed) = (self.time, self.mode, self.combat_allowed());
        let Some(p) = self.players[id as usize].as_mut() else {
            return;
        };
        p.cook = None;
        if !allowed || !p.alive || p.downed || time < p.protected_until {
            return;
        }
        if nade.fuse(self.tuning.grenade.fuse).is_none() {
            return;
        }
        if Self::nades_left(mode, p, nade).is_some_and(|n| *n > 0) {
            p.cook = Some((nade, time));
        }
    }

    /// A person's throw from the hand: its cook counts only as long as the server saw the
    /// pin out (a little more for the network), and never the whole fuse.
    pub fn throw_nade(&mut self, id: u8, origin: Vec3, dir: Vec3, nade: Nade, cook: f32) {
        self.throw_from_hand(id, origin, dir, nade, cook, false);
    }

    /// Thrown from the hand; a bot's cook (`bot`) is taken as it says (as long as it leaves
    /// a moment of the fuse).
    fn throw_from_hand(
        &mut self,
        id: u8,
        origin: Vec3,
        dir: Vec3,
        nade: Nade,
        cook: f32,
        bot: bool,
    ) {
        use toon_shared::inventory::{THROW_FLASH, THROW_MOLOTOV};
        if !self.combat_allowed() || !dir.is_finite() || dir.length_squared() < 0.1 {
            return;
        }
        let (time, mode) = (self.time, self.mode);
        let gt = self.tuning.grenade.clone();
        let Some(p) = self.players[id as usize].as_mut() else {
            return;
        };
        let held = p.cook.take();
        if !p.alive || p.downed || time < p.protected_until {
            return;
        }
        let Some(left) = Self::nades_left(mode, p, nade) else {
            return;
        };
        if *left == 0 {
            return;
        }
        *left -= 1;
        if matches!(nade, Nade::Molotov | Nade::Flash) {
            p.inv.healing = 0.0;
        }
        let fuse = match nade {
            Nade::Frag => gt.fuse,
            Nade::Flash => FLASH_FUSE,
            Nade::Smoke => SMOKE_FUSE,
            Nade::Molotov => 5.0,
        };
        let cook = if nade.fuse(gt.fuse).is_none() || !cook.is_finite() {
            0.0
        } else if bot {
            cook.clamp(0.0, (fuse - 0.3).max(0.0))
        } else {
            let seen = held
                .filter(|(n, _)| *n == nade)
                .map_or(0.0, |(_, at)| (time - at) as f32 + COOK_SLACK);
            cook.clamp(0.0, seen.min(fuse - 0.05).max(0.0))
        };
        let eye = p.eye();
        let origin = if origin.is_finite() && origin.distance(eye) < 1.2 {
            origin
        } else {
            eye
        };
        // (a huge direction would normalise to NaN, a broken speed spoil the throw)
        let dir = dir.normalize_or_zero();
        let own = if p.body.vel.is_finite() {
            p.body.vel
        } else {
            Vec3::ZERO
        };
        let vel = dir * gt.throw_speed + own * gt.inherit_velocity;
        if dir == Vec3::ZERO || !vel.is_finite() {
            return;
        }
        let kind = match nade {
            Nade::Molotov => THROW_MOLOTOV,
            Nade::Flash => THROW_FLASH,
            Nade::Frag | Nade::Smoke => 0,
        };
        eprintln!(
            "NADE {time:.3} {id} {kind} {} {:?} {:?}",
            time + (fuse - cook) as f64,
            origin,
            vel
        );
        let gid = self.new_ent_id();
        self.grenades.push(Grenade {
            id: gid,
            owner: id,
            pos: origin,
            vel,
            // (a molotov bursts on impact, or after a while in the air)
            explode_at: time + (fuse - cook) as f64,
            smoke: nade == Nade::Smoke,
            kind,
        });
    }

    /// Grenades held past their fuse go off in the hand.
    pub fn update_cooks(&mut self) {
        let (time, mode, frag_fuse) = (self.time, self.mode, self.tuning.grenade.fuse);
        let mut blown = Vec::new();
        for p in self.players.iter_mut().flatten() {
            let Some((nade, at)) = p.cook else { continue };
            if !p.alive || p.downed {
                p.cook = None;
                continue;
            }
            let fuse = nade.fuse(frag_fuse).unwrap_or(f32::MAX);
            if time < at + (fuse + COOK_SLACK) as f64 {
                continue;
            }
            p.cook = None;
            let hand = p.eye() - vec3(0.0, 0.35, 0.0);
            if let Some(left) = Self::nades_left(mode, p, nade) {
                if *left > 0 {
                    *left -= 1;
                    blown.push((p.id, nade, hand));
                }
            }
        }
        for (id, nade, at) in blown {
            let gid = self.new_ent_id();
            self.grenades.push(Grenade {
                id: gid,
                owner: id,
                pos: at,
                vel: Vec3::ZERO,
                explode_at: time,
                smoke: false,
                kind: if nade == Nade::Flash {
                    toon_shared::inventory::THROW_FLASH
                } else {
                    0
                },
            });
        }
    }

    /// Fires burn whoever stands in them (twice a second) and die down.
    pub fn update_fires(&mut self) {
        let now = self.time;
        self.fires.retain(|f| f.until > now);
        if self.fires.is_empty() || now < self.next_burn_fire {
            return;
        }
        self.next_burn_fire = now + 0.5;
        let mut burn: Vec<(u8, u8, Vec3)> = Vec::new();
        for f in &self.fires {
            for p in self.players.iter().flatten() {
                let d = p.body.pos - f.pos;
                if p.alive && vec3(d.x, 0.0, d.z).length() < f.radius && d.y.abs() < 1.8 {
                    burn.push((p.id, f.owner, f.pos));
                }
            }
        }
        for (v, owner, at) in burn {
            self.damage(v, Some(owner), 7.0, Cause::Fire, false, at);
        }
    }

    /// A flashbang goes off: blinds those who can see it, the more the nearer and the
    /// more they look its way.
    fn flashbang(&mut self, pos: Vec3) {
        let time = self.time;
        let mut hit: Vec<(u8, f32, bool)> = Vec::new();
        for p in self.players.iter().flatten() {
            if !p.alive {
                continue;
            }
            let eye = p.eye();
            let d = pos.distance(eye);
            if d > 22.0 || !self.world.line_of_sight(eye, pos + vec3(0.0, 0.3, 0.0)) {
                continue;
            }
            let facing = look_dir(p.yaw, p.pitch).dot((pos - eye).normalize_or_zero());
            let k = (1.0 - d / 22.0) * (0.35 + 0.65 * ((facing + 1.0) * 0.5).powi(2));
            if k > 0.08 {
                hit.push((p.id, k.min(1.0), p.is_bot()));
            }
        }
        for (id, k, bot) in hit {
            if bot {
                if let Some(b) = self.pm(id).and_then(|p| p.bot.as_mut()) {
                    b.blind_until = time + 4.0 * k as f64;
                }
            } else {
                self.send(id, S2C::Flashed(k));
            }
        }
        self.broadcast(S2C::Explosion {
            pos: pos.to_array(),
            radius: 1.0,
            big: false,
        });
    }

    pub fn update_grenades(&mut self, dt: f32) {
        let bounce = self.tuning.grenade.bounce;
        let mut boom = Vec::new();
        for g in self.grenades.iter_mut() {
            g.vel.y -= self.tuning.movement.gravity * dt;
            let step = g.vel * dt;
            let len = step.length();
            if len > 1e-5 {
                let d = step / len;
                if let Some((t, n)) = self.world.raycast(g.pos, d, len + 0.08) {
                    g.pos += d * (t - 0.08).max(0.0);
                    // a molotov's bottle breaks on whatever it hits
                    if g.kind == toon_shared::inventory::THROW_MOLOTOV {
                        g.explode_at = self.time;
                    }
                    g.vel = g.vel - 2.0 * g.vel.dot(n) * n;
                    g.vel *= bounce;
                    if n.y > 0.5 && g.vel.y.abs() < 1.0 {
                        g.vel.y = 0.0;
                        g.vel *= 0.6;
                    }
                } else {
                    g.pos += step;
                }
            }
            if self.time >= g.explode_at {
                boom.push((g.pos, g.owner, g.smoke, g.id, g.kind));
            }
        }
        let now = self.time;
        self.grenades.retain(|g| now < g.explode_at);
        for (pos, owner, smoke, gid, kind) in boom {
            if kind == toon_shared::inventory::THROW_MOLOTOV {
                // fire spreads over the ground where it broke
                let floor = self
                    .world
                    .floor_below(pos + vec3(0.0, 0.5, 0.0), 6.0)
                    .unwrap_or(pos.y);
                self.fires.push(Fire {
                    id: gid,
                    owner,
                    pos: vec3(pos.x, floor, pos.z),
                    radius: 3.5,
                    until: now + 8.0,
                });
                continue;
            }
            if kind == toon_shared::inventory::THROW_FLASH {
                self.flashbang(pos);
                continue;
            }
            if smoke {
                self.smokes
                    .push((gid, pos + vec3(0.0, SMOKE_LIFT, 0.0), now));
                continue;
            }
            let (r, dmg) = (self.tuning.grenade.radius, self.tuning.grenade.damage);
            self.explode(
                pos + vec3(0.0, 0.2, 0.0),
                r,
                dmg,
                Some(owner),
                Cause::Grenade,
                false,
            );
        }
    }

    pub fn update_blasts(&mut self) {
        let now = self.time;
        let due: Vec<PendingBlast> = {
            let (due, keep): (Vec<_>, Vec<_>) = std::mem::take(&mut self.blasts)
                .into_iter()
                .partition(|b| b.at <= now);
            self.blasts = keep;
            due
        };
        for b in due {
            self.explode(b.pos, b.radius, b.damage, b.owner, b.cause, true);
        }
    }

    /// Radius damage with line-of-sight check.
    pub fn explode(
        &mut self,
        pos: Vec3,
        radius: f32,
        max_dmg: f32,
        owner: Option<u8>,
        cause: Cause,
        big: bool,
    ) {
        self.broadcast(S2C::Explosion {
            pos: pos.to_array(),
            radius,
            big,
        });
        self.break_things(pos, radius, big);
        self.hurt_around(pos, radius, max_dmg, owner, cause, big);
    }

    /// A blast that hurts and breaks nothing.
    pub(crate) fn blow_up(
        &mut self,
        pos: Vec3,
        radius: f32,
        max_dmg: f32,
        owner: Option<u8>,
        cause: Cause,
    ) {
        self.broadcast(S2C::Explosion {
            pos: pos.to_array(),
            radius,
            big: false,
        });
        self.hurt_around(pos, radius, max_dmg, owner, cause, false);
    }

    fn hurt_around(
        &mut self,
        pos: Vec3,
        radius: f32,
        max_dmg: f32,
        owner: Option<u8>,
        cause: Cause,
        big: bool,
    ) {
        let victims: Vec<(u8, f32)> = self
            .players
            .iter()
            .flatten()
            .filter(|p| p.alive)
            .filter_map(|p| {
                let c = p.chest();
                let d = c.distance(pos);
                if d > radius {
                    return None;
                }
                let probe = pos + vec3(0.0, 0.25, 0.0);
                if !self.world.line_of_sight(probe, c) && !self.world.line_of_sight(probe, p.eye())
                {
                    return None;
                }
                let k = 1.0 - d / radius;
                Some((p.id, (max_dmg * k).max(15.0)))
            })
            .collect();
        for (v, dmg) in victims {
            self.damage(v, owner, dmg, cause, false, pos);
        }
        // vehicles caught in the blast
        let hits: Vec<(usize, f32)> = self
            .vehicles
            .iter()
            .enumerate()
            .filter_map(|(i, v)| {
                let (c, r) = v.sphere();
                let d = (c.distance(pos) - r).max(0.0);
                (d < radius).then_some((i, max_dmg * (1.0 - d / radius)))
            })
            .collect();
        for (i, dmg) in hits {
            self.damage_vehicle(i, dmg, owner);
        }
        // and cars
        let hits: Vec<(usize, f32)> = self
            .cars
            .iter()
            .enumerate()
            .filter_map(|(i, c)| {
                let (cc, r) = c.sphere();
                let d = (cc.distance(pos) - r).max(0.0);
                (d < radius).then_some((i, max_dmg * 1.5 * (1.0 - d / radius)))
            })
            .collect();
        for (i, dmg) in hits {
            self.damage_car(i, dmg, owner);
        }
        // helicopters caught in big blasts
        if big {
            for h in self.helis.iter_mut() {
                if h.pos.distance(pos) < radius {
                    h.hp -= max_dmg;
                }
            }
        }
    }

    pub fn melee(&mut self, id: u8) {
        if !self.combat_allowed() {
            return;
        }
        let time = self.time;
        let max_rewind = self.cfg.max_rewind;
        let Some(p) = self.pm(id) else { return };
        if !p.alive || p.downed || time < p.melee_ready || time < p.protected_until {
            return;
        }
        p.melee_ready = time + MELEE_COOLDOWN as f64;
        let eye = p.eye();
        // (where the attacker saw the others when they struck, like a shot)
        let seen = time - p.rewind(max_rewind);
        let target = self.melee_target(id, seen, MELEE_RANGE);
        self.outbox.push((Dest::All, S2C::Melee { id }, false));
        if let Some(v) = target {
            self.damage(v, Some(id), MELEE_DAMAGE, Cause::Knife, false, eye);
        }
    }

    /// Who a blow struck now, reaching `reach` metres, would land on, everybody being where they were at `seen`.
    pub(crate) fn melee_target(&self, id: u8, seen: f64, reach: f32) -> Option<u8> {
        let p = self.p(id)?;
        let eye = p.eye();
        let feet = p.body.pos;
        let fwd = look_dir(p.yaw, 0.0);
        let ff = self.cfg.friendly_fire;
        self.players
            .iter()
            .flatten()
            .filter(|o| o.alive && o.id != id && (ff || !self.allied_ids(id, o.id)))
            .filter_map(|o| {
                let (pos, _, stance) = o.rewound(seen);
                let c = pos + vec3(0.0, stance.height() * 0.62, 0.0);
                // body to body along the ground, in front, about level, not through a wall
                let flat = vec3(pos.x - feet.x, 0.0, pos.z - feet.z);
                let d = flat.length();
                // (a body with a broken position is nobody to stab)
                if !d.is_finite()
                    || d > reach
                    || (pos.y - feet.y).abs() > MELEE_HEIGHT
                    || d > 0.3 && flat.dot(fwd) < 0.5 * d
                    || !self.world.line_of_sight(eye, c)
                {
                    return None;
                }
                Some((o.id, d))
            })
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .map(|t| t.0)
    }

    pub fn use_killstreak(&mut self, id: u8, target: Option<[f32; 2]>, pilot: bool) {
        if self.state != MatchState::Playing && self.state != MatchState::Warmup {
            return;
        }
        let time = self.time;
        let Some(p) = self.pm(id) else { return };
        if !p.alive || time < p.protected_until || p.driving.is_some() {
            return;
        }
        let Some(&k) = p.rewards.last() else { return };
        let team = p.team;
        let name = p.name.clone();
        match k {
            Killstreak::Uav => {
                self.uav_until[team.index()] = time + self.tuning.streaks.uav_time as f64;
            }
            Killstreak::Airstrike => {
                let Some([tx, tz]) = target else { return };
                let tx = tx.clamp(self.map.min.x, self.map.max.x);
                let tz = tz.clamp(self.map.min.y, self.map.max.y);
                // planes come from our side of the map
                let home = self.map.spawns[team.index()]
                    .iter()
                    .fold(Vec3::ZERO, |a, s| a + s.pos)
                    / self.map.spawns[team.index()].len().max(1) as f32;
                let tgt = vec3(tx, 0.0, tz);
                let mut dir = vec3(tgt.x - home.x, 0.0, tgt.z - home.z);
                if dir.length_squared() < 1.0 {
                    dir = vec3(1.0, 0.0, 0.0);
                }
                let dir = dir.normalize();
                let st = self.tuning.streaks.clone();
                let n = st.airstrike_bombs as usize;
                for i in 0..n {
                    // a line of bombs centred on the target, ~2.8 m apart
                    let off = (i as f32 - (n as f32 - 1.0) / 2.0) * 2.8 + self.rng.range(-0.6, 0.6);
                    let side = vec3(-dir.z, 0.0, dir.x) * self.rng.range(-2.0, 2.0);
                    let mut p = tgt + dir * off + side;
                    p.y = self
                        .world
                        .floor_below(vec3(p.x, 120.0, p.z), 140.0)
                        .unwrap_or(0.0)
                        + 0.3;
                    self.blasts.push(PendingBlast {
                        at: time + st.airstrike_delay as f64 + i as f64 * 0.1,
                        pos: p,
                        radius: st.airstrike_radius,
                        damage: st.airstrike_damage,
                        owner: Some(id),
                        cause: Cause::Airstrike,
                    });
                }
                let from = tgt - dir * 120.0 + vec3(0.0, 35.0, 0.0);
                let to = tgt + dir * 120.0 + vec3(0.0, 35.0, 0.0);
                self.broadcast(S2C::Airstrike {
                    from: from.to_array(),
                    to: to.to_array(),
                });
            }
            Killstreak::Artillery => {
                let Some([tx, tz]) = target else { return };
                let tx = tx.clamp(self.map.min.x, self.map.max.x);
                let tz = tz.clamp(self.map.min.y, self.map.max.y);
                let st = self.tuning.streaks.clone();
                let spread = st.artillery_spread;
                // a barrage: shells land one after another over a few seconds
                for k in 0..st.artillery_shells {
                    let a = self.rng.range(0.0, std::f32::consts::TAU);
                    let r = spread * self.rng.f32().sqrt();
                    let x = tx + a.cos() * r;
                    let z = tz + a.sin() * r;
                    let y = self
                        .world
                        .floor_below(vec3(x, 40.0, z), 50.0)
                        .unwrap_or(0.0)
                        + 0.3;
                    self.blasts.push(PendingBlast {
                        at: time
                            + st.artillery_delay as f64
                            + k as f64 * st.artillery_interval as f64
                            + self.rng.range(0.0, 0.15) as f64,
                        pos: vec3(x, y, z),
                        radius: st.artillery_radius,
                        damage: st.artillery_damage,
                        owner: Some(id),
                        cause: Cause::Artillery,
                    });
                }
                self.broadcast(S2C::Artillery {
                    target: [tx, 0.0, tz],
                    radius: spread,
                });
            }
            Killstreak::Fpv | Killstreak::Bomber | Killstreak::Nrk => {
                let kind = k.vehicle().unwrap();
                if !self.launch_vehicle(id, kind, pilot) {
                    return;
                }
            }
            Killstreak::Helicopter => {
                if self.helis.iter().any(|h| h.team == team) {
                    self.say(Dest::One(id), || S2C::Center {
                        text: t("Гелікоптер вже в повітрі", "A helicopter is already up").into(),
                        secs: 2.0,
                    });
                    return;
                }
                let hid = self.new_ent_id();
                let c = self.map.center();
                self.helis.push(Heli {
                    id: hid,
                    owner: id,
                    team,
                    angle: 0.0,
                    pos: vec3(c.x, HELI_HEIGHT, c.y),
                    yaw: 0.0,
                    hp: self.tuning.streaks.heli_health,
                    until: time + self.tuning.streaks.heli_time as f64,
                    next_shot: time + 2.0,
                    next_target: time,
                    target: None,
                });
            }
        }
        if let Some(p) = self.pm(id) {
            p.rewards.pop();
        }
        self.logf(format!("{name}: {}", k.name()));
        self.broadcast(S2C::StreakUsed {
            by: name,
            team,
            streak: k,
        });
    }

    pub fn update_helis(&mut self, dt: f32) {
        let time = self.time;
        let heli_interval = self.tuning.streaks.heli_fire_interval as f64;
        let c = self.map.center();
        let radius = (self.map.size().min_element() * 0.28).max(8.0);
        let mut shots: Vec<(u8, Vec3, Vec3)> = Vec::new();
        let mut downed = Vec::new();
        for (i, h) in self.helis.iter_mut().enumerate() {
            h.angle += 7.0 / radius * dt;
            let goal = vec3(
                c.x + h.angle.cos() * radius,
                HELI_HEIGHT,
                c.y + h.angle.sin() * radius,
            );
            h.pos = h.pos.lerp(goal, (dt * 1.5).min(1.0));
            if h.hp <= 0.0 {
                downed.push(i);
                continue;
            }
            if time >= h.next_target {
                h.next_target = time + 0.5;
                let eye = h.pos - vec3(0.0, 1.5, 0.0);
                h.target = crate::game::live_enemies(&self.players, h.team)
                    .filter(|p| self.world.line_of_sight(eye, p.chest()))
                    .min_by(|a, b| {
                        a.body
                            .pos
                            .distance(h.pos)
                            .total_cmp(&b.body.pos.distance(h.pos))
                    })
                    .map(|p| p.id);
            }
            let tpos = h
                .target
                .and_then(|t| self.players[t as usize].as_ref())
                .filter(|p| p.alive)
                .map(|p| p.chest());
            match tpos {
                Some(tp) => {
                    let d = tp - h.pos;
                    h.yaw = toon_shared::yaw_of(d);
                    if time >= h.next_shot {
                        h.next_shot = time + heli_interval;
                        // the gun fires from just outside the helicopter's own hit
                        // sphere: from inside it every bullet "hit" the helicopter
                        let muzzle = h.pos + d.normalize_or_zero() * (HELI_HIT_RADIUS + 0.3);
                        shots.push((h.owner, muzzle, tp));
                    }
                }
                None => {
                    h.yaw = toon_shared::yaw_of(vec3(-h.angle.sin(), 0.0, h.angle.cos()));
                }
            }
        }
        for i in downed.into_iter().rev() {
            let h = self.helis.remove(i);
            self.broadcast(S2C::Explosion {
                pos: h.pos.to_array(),
                radius: 6.0,
                big: true,
            });
            self.center_all(
                || t("Гелікоптер збито!", "Helicopter shot down!").into(),
                2.5,
            );
        }
        self.helis.retain(|h| time < h.until);
        for (owner, from, to) in shots {
            let spread = self.tuning.streaks.heli_spread;
            let d = (to - from).normalize();
            let d = (d + vec3(
                self.rng.range(-spread, spread),
                self.rng.range(-spread, spread),
                self.rng.range(-spread, spread),
            ))
            .normalize();
            let (dist, hit, left) = self.trace(None, from, d, 120.0, time);
            let mut flesh = false;
            if let Hit::Player(v, _, _) = hit {
                let same = self.p(owner).map(|o| o.team) == self.p(v).map(|p| p.team);
                if !same {
                    flesh = true;
                    let owner_present = self.p(owner).is_some();
                    self.damage(
                        v,
                        if owner_present { Some(owner) } else { None },
                        self.tuning.streaks.heli_damage * left,
                        Cause::Helicopter,
                        false,
                        from,
                    );
                }
            }
            self.shots.push(ShotFx {
                id: 255,
                weapon: WeaponId::Negev,
                from: from.to_array(),
                to: (from + d * dist).to_array(),
                flesh,
                quiet: false,
                seq: 0,
            });
        }
    }
}
