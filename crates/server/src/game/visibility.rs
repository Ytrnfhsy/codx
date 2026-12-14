//! What each player may be told about: interest on big maps and enemies in sight.

use super::*;

impl Game {
    /// How far a player looking through a magnifying scope sees others (the client's fog
    /// recedes up to 2.5 times when scoped).
    pub(super) const SCOPE_RANGE: f32 = 850.0;
    /// Pairs further apart than this are looked at every other time (five times a second
    /// instead of ten): far off, a moment later makes no difference, and one seen stays
    /// shown for `SEEN_LINGER` anyway.
    pub(super) const FAR_PAIR: f32 = 250.0;

    /// Builds the snapshot for one recipient.
    /// Where a player looks from (their body and whatever they steer), on big maps; None
    /// sees everything (small maps, spectators).
    pub(super) fn interest(&self, id: u8) -> Option<Vec<Vec3>> {
        self.map.terrain.as_ref()?;
        let p = self.p(id)?;
        if !p.team.is_playing() {
            return None;
        }
        // out of the battle royale and watching somebody: what is around them
        if !p.alive && self.mode == Mode::Br {
            if let Some(t) = p.spectating.and_then(|t| self.p(t)).filter(|t| t.alive) {
                return Some(vec![t.body.pos, p.body.pos]);
            }
        }
        let mut pts = vec![p.body.pos];
        pts.extend(
            self.vehicles
                .iter()
                .filter(|v| v.owner == id)
                .map(|v| v.pos),
        );
        Some(pts)
    }

    /// Whether `t` may be left out of `viewer`'s snapshots when out of their sight: an
    /// enemy, alive on the ground, not given away anyway (radar, gunfire on the radar, a
    /// car, the sky, footsteps close enough to hear) and not the one being watched.
    pub(crate) fn hideable(&self, viewer: &Player, t: &Player) -> bool {
        if t.id == viewer.id || !viewer.team.is_playing() || !t.team.is_playing() {
            return false;
        }
        if !t.alive || self.allied(viewer, t) || viewer.spectating == Some(t.id) {
            return false;
        }
        if t.in_plane || t.body.chute != toon_shared::physics::Chute::None {
            return false;
        }
        if self.seat_of(t.id).is_some() {
            return false;
        }
        if !self.mode.solo() {
            let team = viewer.team.index();
            let uav = self.uav_until[team] > self.time;
            let pinged = self.time - t.last_shot < RADAR_PING_TIME as f64;
            if uav || pinged {
                return false;
            }
        }
        // footsteps: someone walking or running near enough is heard (and shown where)
        let speed = vec2(t.body.vel.x, t.body.vel.z).length();
        if t.body.stance == Stance::Stand && speed > FOOTSTEPS_WALK_SPEED {
            let hear = if speed > FOOTSTEPS_RUN_SPEED {
                FOOTSTEPS_RUN_HEARD
            } else {
                FOOTSTEPS_WALK_HEARD
            };
            if viewer.body.pos.distance(t.body.pos) < hear {
                return false;
            }
        }
        true
    }

    /// Ten times a second for every real player (a third of them each tick): which of the
    /// enemies they could hide from them are in sight (those further than `FAR_PAIR` five
    /// times a second, none further than the day's sight). A line from their eyes (and where their eyes will be in a
    /// moment) to the enemy's head, body, feet, sides or where they are heading, none of it
    /// through a wall, a floor or the ground. Bots read the world directly and need none.
    pub(super) fn update_visibility(&mut self) {
        let now = self.time;
        // who checks this tick, from where (their eyes, and where their eyes will be)
        let mut viewers: Vec<(&Player, [Vec3; 2])> = Vec::new();
        for v in self.players.iter().flatten() {
            if v.is_bot() && !self.everyone_watches || !v.team.is_playing() {
                continue;
            }
            // a third of the players each tick, each in turn (the work spread out, not
            // all of it on every third tick)
            if !(self.tick + v.id as u32).is_multiple_of(3) {
                continue;
            }
            // watching somebody after death: through their eyes
            let from = v
                .spectating
                .and_then(|w| self.p(w))
                .filter(|_| !v.alive)
                .unwrap_or(v);
            let eye = from.eye();
            let ahead = if from.body.vel.is_finite() {
                eye + from.body.vel.clamp_length_max(12.0) * 0.15
            } else {
                eye
            };
            viewers.push((v, [eye, ahead]));
        }
        // how far anybody sees today: through a scope on a clear day, less in rain, fog
        // or at night (the client's fog closes in just as much)
        let sight = Self::SCOPE_RANGE
            * if self.mode == Mode::Br {
                self.br.weather.visibility()
            } else {
                1.0
            }
            + 50.0;
        // (this tick's round of checks: far pairs take every other one)
        let round = self.tick / 3;
        let look = |viewers: &[(&Player, [Vec3; 2])]| {
            let mut seen: Vec<(u8, u8)> = Vec::new();
            for (v, eyes) in viewers {
                for t in self.players.iter().flatten() {
                    let far = t.body.pos.distance(eyes[0]);
                    if far > sight || !self.hideable(v, t) {
                        continue;
                    }
                    if far > Self::FAR_PAIR
                        && !(round + v.id as u32 + t.id as u32).is_multiple_of(2)
                    {
                        continue;
                    }
                    if Self::can_see(&self.world, *eyes, t) {
                        seen.push((v.id, t.id));
                    }
                }
            }
            seen
        };
        // (`threads` in server.json: the viewers shared out among that many threads; the
        // answer is the same, only sooner)
        let threads = self.threads().min(viewers.len()).max(1);
        let seen = if threads == 1 {
            look(&viewers)
        } else {
            let per = viewers.len().div_ceil(threads);
            std::thread::scope(|s| {
                let parts: Vec<_> = viewers
                    .chunks(per)
                    .map(|part| s.spawn(move || look(part)))
                    .collect();
                parts
                    .into_iter()
                    .flat_map(|h| h.join().unwrap_or_else(|e| std::panic::resume_unwind(e)))
                    .collect::<Vec<_>>()
            })
        };
        for (v, t) in seen {
            if let Some(p) = self.pm(v) {
                p.seen_at[t as usize] = now;
            }
        }
    }

    /// How many threads the visibility check may use (`threads` in server.json, 0: one
    /// per processor core).
    pub fn threads(&self) -> usize {
        match self.cfg.threads {
            0 => std::thread::available_parallelism().map_or(1, |n| n.get()),
            n => n,
        }
    }

    fn can_see(world: &World, eyes: [Vec3; 2], t: &Player) -> bool {
        let base = t.body.pos;
        let h = t.body.stance.height();
        let flat = vec3(base.x - eyes[0].x, 0.0, base.z - eyes[0].z).normalize_or_zero();
        let side = vec3(-flat.z, 0.0, flat.x) * 0.55;
        let chest = base + vec3(0.0, h * 0.6, 0.0);
        let going = if t.body.vel.is_finite() {
            chest + t.body.vel.clamp_length_max(12.0) * 0.25
        } else {
            chest
        };
        let points = [
            base + vec3(0.0, h + 0.15, 0.0),
            chest,
            base + vec3(0.0, 0.3, 0.0),
            chest + side,
            chest - side,
            going,
        ];
        eyes.iter()
            .any(|e| points.iter().any(|p| world.line_of_sight(*e, *p)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use toon_shared::map::{MapBox, Mat};

    /// An empty yard with one wall 3 m high across x = 0 (z from -5 to 5).
    fn yard_with_wall() -> World {
        let mut m = maps::test_yard();
        m.boxes = vec![MapBox {
            min: vec3(-0.2, 0.0, -5.0),
            max: vec3(0.2, 3.0, 5.0),
            color: [200, 200, 200],
            solid: true,
            visible: true,
            mat: Mat::Solid,
            shade: 0,
        }];
        World::from_map(&m)
    }

    fn player_at(pos: Vec3, stance: Stance) -> Player {
        let mut p = Player::new(1, "T".into(), None, 0.0);
        p.body.pos = pos;
        p.body.stance = stance;
        p
    }

    /// A battle royale on the island with a player and an enemy bot hanging `apart` m
    /// from each other high over it (nothing in between), the weather given; how many of
    /// the next 60 ticks (2 s) find the bot in sight, and after how many ticks first.
    fn sightings(apart: f32, weather: toon_shared::weather::Weather) -> (usize, Option<u32>) {
        let cfg = ServerConfig {
            ready_check: false,
            bots: 0,
            data_dir: std::env::temp_dir().join("tw-vis").to_string_lossy().into(),
            ..Default::default()
        };
        let mut g = Game::new(cfg);
        g.change_map(MapId::Island, Mode::Br);
        let v = PROTOCOL_VERSION;
        let me = g
            .connect("127.0.0.1:5781".parse().unwrap(), "Я", "", v)
            .unwrap();
        let bot = g.add_bot().unwrap();
        g.br.weather = weather;
        for (id, x) in [(me, -apart / 2.0), (bot, apart / 2.0)] {
            let p = g.pm(id).unwrap();
            p.team = Team::Allies;
            p.alive = true;
            p.in_plane = false;
            p.body.pos = vec3(x, 300.0, 0.0);
            p.body.vel = Vec3::ZERO;
            p.body.chute = toon_shared::physics::Chute::None;
            p.body.stance = Stance::Crouch;
        }
        g.pm(me).unwrap().squad = 1;
        g.pm(bot).unwrap().squad = 2;
        let (mut n, mut first) = (0, None);
        for k in 0..60 {
            g.tick += 1;
            g.time += TICK_DT as f64;
            let before = g.p(me).unwrap().seen_at[bot as usize];
            g.update_visibility();
            if g.p(me).unwrap().seen_at[bot as usize] > before {
                n += 1;
                first = first.or(Some(k + 1));
            }
        }
        (n, first)
    }

    /// Near, the enemy is looked at ten times a second; further than `FAR_PAIR`, five
    /// times (seen within 0.2 s all the same); past the day's sight (fog), never.
    #[test]
    fn far_enemies_are_looked_at_less_often_and_not_past_the_fog() {
        use toon_shared::weather::Weather;
        let (near, first) = sightings(100.0, Weather::Clear);
        assert!(
            near >= 19 && first.is_some_and(|f| f <= 3),
            "{near} {first:?}"
        );
        let (far, first) = sightings(400.0, Weather::Clear);
        assert!(
            (9..=11).contains(&far) && first.is_some_and(|f| f <= 6),
            "{far} {first:?}"
        );
        // fog: sight 850 m × 0.45 (+50): the 400 m one still, not one 600 m off
        assert!(sightings(400.0, Weather::Fog).0 > 0);
        assert_eq!(sightings(600.0, Weather::Fog).0, 0);
        assert!(sightings(600.0, Weather::Clear).0 > 0);
    }

    #[test]
    fn a_wall_hides_who_stands_behind_it() {
        let w = yard_with_wall();
        let eye = vec3(-10.0, 1.6, 0.0);
        let behind = player_at(vec3(2.0, 0.0, 0.0), Stance::Stand);
        assert!(!Game::can_see(&w, [eye, eye], &behind));
        // out from behind its end: seen
        let beside = player_at(vec3(2.0, 0.0, 8.0), Stance::Stand);
        assert!(Game::can_see(&w, [eye, eye], &beside));
    }

    #[test]
    fn seen_by_a_side_or_the_head_alone() {
        let w = yard_with_wall();
        let eye = vec3(-10.0, 1.6, 0.0);
        // the head, the chest and the feet are behind the wall's end, one side is not
        let edge = player_at(vec3(2.0, 0.0, 5.8), Stance::Stand);
        let head = edge.body.pos + vec3(0.0, 2.0, 0.0);
        assert!(!w.line_of_sight(eye, head));
        assert!(Game::can_see(&w, [eye, eye], &edge));
        // a viewer high above the wall sees over it
        let high = vec3(-10.0, 9.0, 0.0);
        let behind = player_at(vec3(2.0, 0.0, 0.0), Stance::Stand);
        assert!(Game::can_see(&w, [high, high], &behind));
    }

    #[test]
    fn where_the_eyes_will_be_counts() {
        let w = yard_with_wall();
        // about to step out from behind the wall's end
        let now = vec3(-1.0, 1.6, 4.0);
        let soon = vec3(-1.0, 1.6, 9.0);
        let t = player_at(vec3(2.0, 0.0, 0.0), Stance::Crouch);
        assert!(!Game::can_see(&w, [now, now], &t));
        assert!(Game::can_see(&w, [now, soon], &t));
    }
}
