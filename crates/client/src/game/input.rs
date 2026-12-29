//! The frame's update: input, movement prediction, actions.

use super::*;
use crate::nade_keys::{self, GEvent};
use toon_shared::prof;
use toon_shared::weapons::FireMode;

impl GameClient {
    /// Per-frame update. `input_enabled` is false while menus are open.
    pub fn update(&mut self, dt: f32, settings: &Settings, audio: Option<&Audio>) {
        self.sync_settings(settings);
        self.watch_allies(audio);
        self.now = crate::clock::now();
        // while a replay plays, the live game is silent
        self.hud_hp = if self.me.hp < self.hud_hp {
            (self.hud_hp - dt * 45.0).max(self.me.hp)
        } else {
            self.me.hp
        };
        self.swing_doors(dt);
        {
            let _p = prof::scope("  update: net messages");
            self.poll_net(audio);
        }
        {
            let _p = prof::scope("  update: replays, ragdolls");
            self.update_replays(dt, audio);
            self.age_things(dt);
        }

        // (nor in a frame whose keys were the chat's: see `keys::game_gets_keys`)
        let playing_input = self.overlay == Overlay::None
            && self.chat_input.is_none()
            && !self.chat_took_keys
            && !self.big_map;
        self.update_marker();
        self.update_look(dt, settings, playing_input);
        self.update_watching(dt, playing_input);

        self.update_cars(dt);
        self.ambient_effects();
        // ---- local player
        let steer = self.alive && playing_input && !self.frozen() && self.killcam.is_none();
        self.update_piloting(dt, steer);
        // while steering a vehicle the soldier just stands there
        let can_act = steer && self.piloting.is_none();
        let def = self.ws().clone();
        let scoped_weapon = self.weapon().def().scoped;
        if self.alive {
            {
                let _p = prof::scope("  update: movement");
                self.update_movement(dt, can_act, &def, scoped_weapon, audio);
            }
            let _p = prof::scope("  update: weapons, actions");
            let shielded = self.update_weapons(dt, can_act, &def, audio);
            self.update_actions(can_act, shielded, audio);
        } else {
            self.update_dead(playing_input);
        }
        self.send_input();

        // ---- remotes interpolation
        let live_audio = if self.killcam.is_some() { None } else { audio };
        {
            let _p = prof::scope("  update: other players");
            self.update_remotes(dt, live_audio);
        }

        self.update_timers(dt);
        {
            let _p = prof::scope("  update: effects");
            self.rain_splashes(dt, settings);
            self.update_effects(dt, audio);
        }
        let _p = prof::scope("  update: sound");
        self.update_ambient_sound(audio);
    }

    /// The squad's notices: a squadmate went down (with a sound of its own), is being
    /// picked up, is lost; and the longest bleeding time seen, for the badge's ring.
    fn watch_allies(&mut self, audio: Option<&Audio>) {
        use toon_shared::lang::{pick, squad};
        let Some(br) = &self.br else {
            self.ally_watch.clear();
            return;
        };
        let now = self.now;
        let me = self.body.pos;
        let mut notices = Vec::new();
        let mut sound = false;
        for m in br.squad.iter().filter(|m| m.id != self.my_id) {
            let was = self.ally_watch.get(&m.id).copied();
            let w = self.ally_watch.entry(m.id).or_default();
            let at = Vec3::from_array(m.pos);
            if let Some(was) = was {
                if m.alive && m.downed && !was.downed {
                    notices.push((
                        format!(
                            "{} {} — {:.0} {}",
                            m.name,
                            pick(squad::DOWN),
                            at.distance(me),
                            toon_shared::lang::t("м", "m")
                        ),
                        crate::ui::BAD,
                    ));
                    sound = true;
                } else if m.reviving && !was.reviving {
                    notices.push((
                        format!("{}: {}", pick(squad::BEING_REVIVED_NOTICE), m.name),
                        crate::ui::GOOD,
                    ));
                } else if !m.alive && was.alive {
                    notices.push((
                        format!("{} {}", m.name, pick(squad::LOST)),
                        crate::ui::MUTED,
                    ));
                }
            }
            w.bleed_most = if m.downed {
                if was.is_some_and(|x| x.downed) {
                    w.bleed_most.max(m.bleed_left)
                } else {
                    m.bleed_left
                }
            } else {
                0.0
            };
            w.alive = m.alive;
            w.downed = m.downed;
            w.reviving = m.reviving;
        }
        self.ally_notices.retain(|n| n.until > now);
        for (text, color) in notices {
            self.ally_notices.push(AllyNotice {
                text,
                until: now + 4.0,
                color,
            });
        }
        // (at most three at once, the newest)
        let n = self.ally_notices.len();
        if n > 3 {
            self.ally_notices.drain(..n - 3);
        }
        if sound {
            if let Some(a) = audio {
                a.play(Sfx::MateDown, 0.7);
            }
        }
    }

    /// Tells the server what changed in the settings (the character, the language).
    fn sync_settings(&mut self, settings: &Settings) {
        self.fx.cap = [350, 1500, 3000][settings.effects.min(2) as usize];
        self.swap_hold = if settings.instant_swap {
            0.0
        } else {
            settings.swap_hold.clamp(0.0, 2.0)
        };
        if settings.skin != self.sent_skin {
            self.sent_skin = settings.skin;
            self.net.send(C2S::SetSkin(settings.skin));
        }
        if settings.lang != self.sent_lang {
            self.sent_lang = settings.lang;
            self.net.send(C2S::Lang(settings.lang));
        }
    }

    /// Doors swing to where they stand (a new map: straight there).
    fn swing_doors(&mut self, dt: f32) {
        if self.door_swing.len() != self.world.doors.len() {
            self.door_swing = self
                .world
                .door_open
                .iter()
                .map(|o| *o as u8 as f32)
                .collect();
        }
        for (s, open) in self.door_swing.iter_mut().zip(&self.world.door_open) {
            let to = *open as u8 as f32;
            *s += (to - *s).clamp(-dt * 4.5, dt * 4.5);
        }
    }

    /// Everything the server sent since the last frame.
    fn poll_net(&mut self, audio: Option<&Audio>) {
        let mut audio_opt = if self.killcam.is_some() { None } else { audio };
        if let (Some(a), None) = (audio, &self.killcam) {
            a.set_listener_yaw(self.camera().1);
        }
        for (ago, m) in self.net.poll_timed() {
            // when it came, on our clock (a made-up clock, `--fixed-clock`: now)
            self.arrived = if crate::clock::is_fixed() {
                self.now
            } else {
                self.now - ago
            };
            let (kind, t0) = (m.kind(), std::time::Instant::now());
            self.handle_msg(m, &mut audio_opt);
            let took = t0.elapsed().as_secs_f32();
            if took > self.netstat.slowest.0 {
                self.netstat.slowest = (took, kind);
            }
        }
        // the network's figures: the share lost on the way down taken each second
        if self.now >= self.netq.next_take {
            self.netq.next_take = self.now + 1.0;
            if let Some(l) = self.net.down_loss() {
                self.netq.down_loss(self.now, l);
            }
        }
        let ping = self
            .scoreboard
            .iter()
            .find(|r| r.id == self.my_id)
            .map_or(0.0, |r| r.ping as f32 / 1000.0);
        // (a made-up clock, `--fixed-clock`, says nothing of how snapshots come)
        if !crate::clock::is_fixed() {
            self.net_now = self.netq.figures(self.now, ping, self.interp);
            if self.netstat.last_snapshot.is_some() {
                self.netstat.jitter.push(self.net_now.jitter);
                if self.net_now.bad() {
                    self.netstat.sign.0 += 1;
                    self.netstat.sign_why[self.net_now.worst()] += 1;
                }
                self.netstat.sign.1 += 1;
            }
        }
        if let Some(a) = audio {
            a.tick();
        }
    }

    /// The killcam and the match's best moments.
    fn update_replays(&mut self, dt: f32, audio: Option<&Audio>) {
        let now = self.now;
        // killcam replay
        if self.pending_killcam.as_ref().is_some_and(|p| now >= p.0) {
            let (_, info, final_cam) = self.pending_killcam.take().unwrap();
            if final_cam || !self.alive {
                self.start_killcam(info, final_cam);
            }
        }
        if let Some(k) = &mut self.killcam {
            k.update(dt, &self.world, &self.tuning, audio);
            if k.done {
                self.killcam = None;
                if self.summary_active() {
                    self.reel += 1;
                }
            }
        }
        // the moments: cut while the match is on, played one after another on the results
        if self.state == MatchState::Playing {
            let clock = (now - self.match_t0) as f32;
            self.highlights.update(&self.recorder, clock);
        }
        // (a battle royale's moments come from the server: their replays as they arrive)
        self.sync_br_moments();
        // (bots' moments left out when bots are hidden, unless they are ours)
        if self.summary_active() && self.stats_hide_bots() {
            let bot = |id: u8| self.scoreboard.iter().any(|r| r.id == id && r.bot);
            let me = self.my_id;
            self.highlights
                .clips
                .retain(|c| c.who().0 == me || c.who().1 == me || !bot(c.who().0));
        }
        if self.summary_active() && self.killcam.is_none() && !self.highlights.clips.is_empty() {
            if self.keys_free() && is_key_pressed(KeyCode::Space) {
                self.reel += 1;
            }
            let n = self.highlights.clips.len();
            for _ in 0..n {
                let i = self.reel % n;
                self.killcam = self.highlights.clips[i].replay();
                if self.killcam.is_some() {
                    break;
                }
                self.reel += 1;
            }
        } else if self.summary_active() && self.keys_free() && is_key_pressed(KeyCode::Space) {
            // next moment now
            self.killcam = None;
            self.reel += 1;
        }
    }

    /// Ragdolls, blows and explosions grow old; a silent server is given up on.
    fn age_things(&mut self, dt: f32) {
        let now = self.now;
        for (_, r) in &mut self.ragdolls {
            r.update(&self.world, dt);
        }
        self.ragdolls
            .retain(|(_, r)| r.age < crate::ragdoll::LIFETIME);
        self.blows.retain(|_, b| now - b.1 < 3.0);
        self.explosions.retain(|e| now - e.1 < 2.0);
        self.try_rejoin();
    }

    /// The big map's marker: put down and taken away with the mouse, gone once reached.
    fn update_marker(&mut self) {
        // the big map: a click puts a marker there, a right click takes it away
        if self.big_map && self.overlay == Overlay::None {
            if let Some(img) = &self.level.image {
                let (x0, y0, side) = crate::hud::big_map_rect();
                let (mx, my) = mouse_position();
                let inside = mx >= x0 && my >= y0 && mx <= x0 + side && my <= y0 + side;
                if inside && is_mouse_button_pressed(MouseButton::Left) {
                    let k = img.size / side;
                    self.marker = Some(img.origin + vec2(mx - x0, my - y0) * k);
                    // the squad sees it too
                    self.net.send(C2S::Marker(self.marker.map(|m| [m.x, m.y])));
                }
                if is_mouse_button_pressed(MouseButton::Right) {
                    self.marker = None;
                    self.net.send(C2S::Marker(None));
                }
            }
        }
        // reached the marker: it has done its job
        if let Some(mk) = self.marker {
            let at = self
                .seat()
                .and_then(|_| self.seated_at(self.my_id))
                .map_or(self.body.pos, |s| s.0);
            let here = vec2(at.x, at.z);
            if self.alive && here.distance(mk) < MARKER_REACHED {
                self.marker = None;
                self.net.send(C2S::Marker(None));
            }
        }
    }

    /// Mouse look, the gun's sway and the aim coming back after a burst.
    fn update_look(&mut self, dt: f32, settings: &Settings, playing_input: bool) {
        let now = self.now;
        // ---- mouse look
        let md = self.mouse_delta;
        if playing_input && self.gkey.ring_open() {
            // the grenade ring open: the mouse picks from it, the view holds still
            self.ring_v += md;
        } else if playing_input && self.piloting.is_some() {
            self.pilot_look(md, settings.sensitivity * 0.0011, settings.invert_y);
        } else if playing_input {
            let zoom = (1.0 + (self.ads_zoom() - 1.0) * self.ads_t) * self.draw_zoom();
            let sens = settings.sensitivity * 0.0011 / zoom;
            self.yaw -= md.x * sens;
            let dy = md.y * sens * if settings.invert_y { -1.0 } else { 1.0 };
            self.pitch = (self.pitch - dy).clamp(-1.5, 1.5);
            if dy > 0.0 {
                // pulling down compensates recoil, so less to recover later
                self.recoil_accum = (self.recoil_accum - dy).max(0.0);
            }
            // heavier weapons lag behind the view more
            let inertia = 0.00025 + self.ws().weight * 0.00004;
            self.sway = (self.sway + vec2(md.x, md.y) * inertia)
                .clamp(Vec2::splat(-0.05), Vec2::splat(0.05));
        }
        let settle = 8.0 / (1.0 + self.ws().weight * 0.08);
        self.sway *= 1.0 - (dt * settle).min(1.0);
        // aim returns after a burst
        let ws = self.ws();
        if self.recoil_accum > 0.0 && now - self.last_fire > (ws.fire_interval() * 1.5) as f64 {
            let d = self.recoil_accum * (1.0 - (-ws.recoil_recover * dt).exp());
            self.pitch -= d;
            self.recoil_accum -= d;
        }
        self.yaw = wrap_angle(self.yaw);
    }

    /// Watching (knocked out, or a spectator) and the jump out of the plane.
    fn update_watching(&mut self, dt: f32, playing_input: bool) {
        if self.br_out() {
            self.update_br_spectate(playing_input);
        } else if self.spectate.is_some() || self.spec_free {
            self.spectate = None;
            self.spec_free = false;
        }
        if !self.team.is_playing()
            || (!self.alive && self.state != MatchState::PostMatch && self.team == Team::Spectator)
            || self.br_out() && self.spectate.is_none()
        {
            self.update_spectator(dt, playing_input);
        }

        // battle royale: riding the plane, the jump key gets you out
        if !self.alive
            && playing_input
            && self.br.as_ref().is_some_and(|b| b.in_plane)
            && binds::pressed(Action::Jump)
        {
            self.net.send(C2S::BrJump);
        }
    }

    /// Flames over molotov fires and red smoke over landed supply crates.
    fn ambient_effects(&mut self) {
        let now = self.now;
        // flames over molotov fires
        if now >= self.next_flame {
            self.next_flame = now + 0.05;
            let fires: Vec<(Vec3, f32)> = self
                .ents
                .iter()
                .filter_map(|e| match e {
                    EntSnap::Fire { pos, radius, .. } => Some((Vec3::from_array(*pos), *radius)),
                    _ => None,
                })
                .collect();
            for (p, r) in fires {
                self.fx.flames(p, r);
            }
        }
        // red smoke over landed supply crates
        if now >= self.next_flare {
            self.next_flare = now + 0.15;
            let flares: Vec<Vec3> = self
                .ents
                .iter()
                .filter_map(|e| match e {
                    EntSnap::AirDrop {
                        pos, landed: true, ..
                    } => Some(Vec3::from_array(*pos) + vec3(0.0, 1.5, 0.0)),
                    _ => None,
                })
                .collect();
            for p in flares {
                self.fx.flare_smoke(p);
            }
        }
    }

    /// The local player's body: stance, sprint and breath, aiming down the sights, the
    /// movement itself (or the car seat), landing, the view's smoothing, footsteps.
    fn update_movement(
        &mut self,
        dt: f32,
        can_act: bool,
        def: &WeaponStats,
        scoped_weapon: bool,
        audio: Option<&Audio>,
    ) {
        let now = self.now;
        let key = |a: Action| can_act && binds::down(a);
        let pressed = |a: Action| can_act && binds::pressed(a);
        if pressed(Action::Crouch) {
            self.want_stance = if self.want_stance == Stance::Crouch {
                Stance::Stand
            } else {
                Stance::Crouch
            };
        }
        if pressed(Action::Prone) {
            self.want_stance = if self.want_stance == Stance::Prone {
                Stance::Stand
            } else {
                Stance::Prone
            };
        }
        let mut fwd = 0.0;
        let mut right = 0.0;
        if key(Action::Forward) {
            fwd += 1.0;
        }
        if key(Action::Back) {
            fwd -= 1.0;
        }
        if key(Action::Right) {
            right += 1.0;
        }
        if key(Action::Left) {
            right -= 1.0;
        }
        let downed = self.downed();
        let jump = pressed(Action::Jump) && !downed;
        if jump {
            self.want_stance = Stance::Stand;
        }
        // knocked down: crawling, no aiming, no sprinting
        if downed {
            self.want_stance = Stance::Prone;
        }
        // (a click shorter than a frame still counts)
        let ads_held = can_act
            && (binds::down(Action::Aim) || binds::pressed(Action::Aim) || self.hold_ads)
            && !downed;
        let reloading = self.reload_until.is_some();
        if self.winded && (!key(Action::Sprint) || self.stamina >= self.sprint_max() * 0.35) {
            self.winded = false;
        }
        // Shift with a movement key gets you up off your knees or belly (and running
        // once you are up); Shift alone does not (a sniper lying down holds his
        // breath with it), nor anything while aiming
        if key(Action::Sprint)
            && (fwd != 0.0 || right != 0.0)
            && !downed
            && self.body.stance != Stance::Stand
            && !ads_held
            && self.ads_t <= 0.0
        {
            self.want_stance = Stance::Stand;
        }
        let want_sprint = key(Action::Sprint)
            && !downed
            && fwd > 0.0
            && self.body.stance == Stance::Stand
            && !ads_held
            && self.stamina > 0.0
            && !self.winded
            && now - self.last_fire > 0.2;
        // scoped snipers use Shift to hold breath instead
        let want_sprint = want_sprint && !(scoped_weapon && self.ads_t > 0.5);
        if self.sprinting && !want_sprint {
            self.sprint_end = now;
        }
        self.sprinting = want_sprint;
        let target = if self.sprinting { 1.0 } else { 0.0 };
        self.sprint_pose += (target - self.sprint_pose) * (dt * 12.0).min(1.0);
        if self.sprinting {
            self.stamina = (self.stamina - dt).max(0.0);
            if self.stamina <= 0.0 {
                self.winded = true;
            }
        } else {
            self.stamina =
                (self.stamina + dt * self.tuning.movement.sprint_recover).min(self.sprint_max());
        }
        let holding = scoped_weapon && self.ads_t > 0.5 && binds::down(Action::Sprint);
        if holding {
            self.breath = (self.breath - dt).max(0.0);
        } else {
            self.breath = (self.breath + dt * 0.5).min(4.0);
        }
        // the sway eases off while you hold your breath (the sight drifts back to the
        // crosshair instead of stopping where it was) and comes back gently after
        let (want, rate) = if holding && self.breath > 0.0 {
            (0.05, 3.0)
        } else {
            (1.0, 1.2)
        };
        self.steady += (want - self.steady) * (dt * rate).min(1.0);
        // after sprinting the weapon has to come back up first (longer for heavy guns)
        let raising = now - self.sprint_end < def.sprint_out_time as f64;
        let ads_ok = ads_held
            && !self.hand_empty()
            && !self.holstered
            && self.nade_hand.is_none()
            && !self.sprinting
            && !raising
            && !reloading
            && now >= self.switch_until
            && now >= self.melee_until;
        // up at the gun's pace, down at once (a released button drops the sight
        // straight away, so quick clicks never leave it hanging)
        let speed = 1.0 / def.ads_time.max(0.05);
        self.ads_t = if ads_ok {
            (self.ads_t + dt * speed).min(1.0)
        } else {
            (self.ads_t - dt * speed.max(1.0 / 0.08) * 1.5).max(0.0)
        };

        let inp = MoveInput {
            forward: if self.frozen() { 0.0 } else { fwd },
            right: if self.frozen() { 0.0 } else { right },
            yaw: self.yaw,
            jump: jump && !self.frozen(),
            sprint: self.sprinting,
            ads: self.ads_t > 0.5,
            want_stance: self.want_stance,
            speed_mult: def.move_mult,
            sprint_mult: def.sprint_mult
                * if self.holstered {
                    self.tuning.movement.holster_sprint.max(1.0)
                } else {
                    1.0
                },
            weight: def.weight,
        };
        let eye_before = self.body.stance.eye();
        let seat = self
            .seat()
            .map(|(c, k)| (c.seat_pos(k), c.state.velocity(), k));
        if seat.is_none() && self.was_seated {
            // out of the car: back on our feet
            self.want_stance = Stance::Stand;
        }
        self.was_seated = seat.is_some();
        if let Some((at, vel, k)) = seat {
            // in a car: it carries us (and the driver drives it)
            self.body.pos = at;
            self.body.vel = vel;
            self.body.on_ground = true;
            self.body.stance = Stance::Crouch;
            self.want_stance = Stance::Crouch;
            if k == 0 && now >= self.next_drive {
                self.next_drive = now + 1.0 / 30.0;
                let throttle = (key(Action::Forward) as i8 - key(Action::Back) as i8) * 100;
                let steer = (key(Action::Left) as i8 - key(Action::Right) as i8) * 100;
                self.net.send(C2S::Car(CarCmd::Drive {
                    throttle,
                    steer,
                    brake: key(Action::Jump),
                }));
            }
        } else {
            let mut t = dt.min(0.1);
            let kicks = self.body.wall_jumps;
            let lunge = self.lunge.filter(|(_, until)| now < *until).map(|l| l.0);
            while t > 0.0 {
                let h = t.min(1.0 / 60.0);
                if let Some(dir) = lunge {
                    // (carried towards the enemy; walls stop it as they stop running)
                    self.body.vel.x = dir.x * LUNGE_SPEED;
                    self.body.vel.z = dir.z * LUNGE_SPEED;
                }
                self.body.step(&self.world, &inp, &self.tuning.movement, h);
                t -= h;
            }
            if self.body.wall_jumps > kicks {
                self.kicked_until = crate::clock::now() + 0.15;
            }
        }
        if !self.body.on_ground {
            self.fall_speed = self.fall_speed.max(-self.body.vel.y);
        } else if !self.was_on_ground {
            if self.fall_speed > 6.5 {
                if let Some(a) = audio {
                    a.play(Sfx::Land, ((self.fall_speed - 5.0) / 8.0).clamp(0.2, 0.8));
                }
                self.shake = (self.shake + (self.fall_speed - 6.0) * 0.03).min(0.4);
            }
            self.fall_speed = 0.0;
        }
        self.was_on_ground = self.body.on_ground;
        // stairs and stance changes move the view smoothly, not in one jump
        let snap = self.body.take_snap() + (self.body.stance.eye() - eye_before);
        if snap.abs() < 1.5 {
            self.cam_smooth.y -= snap;
        }
        // sunk into something solid (a correction, a stance change in a tight spot):
        // out onto the floor above at once, and the view with it
        if !toon_shared::physics::fits(&self.world, self.body.pos, self.body.stance) {
            let up = self.body.pos + vec3(0.0, 2.0, 0.0);
            if let Some(y) = self.world.floor_below(up, 2.0) {
                let np = vec3(self.body.pos.x, y + 0.001, self.body.pos.z);
                if y > self.body.pos.y
                    && y - self.body.pos.y < 1.7
                    && toon_shared::physics::fits(&self.world, np, self.body.stance)
                {
                    self.body.pos = np;
                    self.cam_smooth = Vec3::ZERO;
                }
            }
        }
        self.cam_smooth.y = self.cam_smooth.y.clamp(-1.3, 1.3);
        if self.body.stance != self.want_stance && self.want_stance == Stance::Stand {
            // blocked from standing up — keep trying silently
        }
        // footsteps & bob
        let hs = vec2(self.body.vel.x, self.body.vel.z).length();
        // the view leans a little into a strafe
        let (_, right) = yaw_basis(self.yaw);
        let side = self.body.vel.dot(right) / self.tuning.movement.walk_speed.max(0.1);
        let lean = side.clamp(-1.2, 1.2) * 0.02 * (1.0 - self.ads_t);
        self.view_roll += (lean - self.view_roll) * (dt * 8.0).min(1.0);
        self.walk_amount += ((hs / self.tuning.movement.walk_speed).min(1.5) - self.walk_amount)
            * (dt * 8.0).min(1.0);
        self.bob_phase += hs * dt * 1.8;
        if self.body.on_ground && hs > 1.5 && self.body.stance == Stance::Stand {
            self.step_acc += hs * dt;
            if self.step_acc > if self.sprinting { 2.6 } else { 2.0 } {
                self.step_acc = 0.0;
                if let Some(a) = audio {
                    a.play(step_sfx(&self.world, self.body.pos), 0.25);
                }
            }
        }
    }

    /// The gun and the grenades: reloading, switching, the scope's wheel, the trigger (and
    /// the bow's draw), throws and the knife. Returns whether attacks are blocked (spawn
    /// protection, knocked down, driving).
    fn update_weapons(
        &mut self,
        dt: f32,
        can_act: bool,
        def: &WeaponStats,
        audio: Option<&Audio>,
    ) -> bool {
        let now = self.now;
        let pressed = |a: Action| can_act && binds::pressed(a);
        // ---- weapon actions
        self.spread_bonus = (self.spread_bonus - dt * def.spread_recover).max(0.0);
        self.recoil_vis = (self.recoil_vis - dt * 7.0).max(0.0);
        if let Some((end, _)) = self.reload_until {
            if now >= end {
                let s = self.slot as usize;
                let m = self.mag_cap();
                let take = m.saturating_sub(self.weapons[s].1).min(self.weapons[s].2);
                self.weapons[s].1 += take;
                self.weapons[s].2 -= take;
                self.reload_until = None;
            }
        }
        if let (Some(a), Some((end, dur))) = (audio, self.reload_until) {
            let p = (1.0 - ((end - now) / dur) as f32).clamp(0.0, 1.0);
            let cues = crate::audio::reload_cues(self.weapon().def().class);
            while self.reload_cue < cues.len() && p >= cues[self.reload_cue].0 {
                a.play(cues[self.reload_cue].1.of(self.weapon()), 0.5);
                self.reload_cue += 1;
            }
        }
        let (slot_before, was_holstered) = (self.slot, self.holstered);
        // (while the siege's cards are up, 1 to 3 pick one)
        let gun_key = if self.pick_card() {
            None
        } else if pressed(Action::Primary) {
            Some(0)
        } else if pressed(Action::Secondary) {
            Some(1)
        } else {
            None
        };
        let holster_key = can_act && pressed(Action::Holster);
        if self.nade_hand.is_some() && (gun_key.is_some() || holster_key) {
            // a grenade in hand: back to that gun (or the weapon put away)
            self.put_nade_away();
            match gun_key {
                Some(s) if s != self.slot => self.switch_to(s),
                Some(_) => {}
                None => self.holster(),
            }
        } else {
            match holster_keys(self.holstered, self.slot, holster_key, gun_key) {
                HolsterDo::PutAway => self.holster(),
                HolsterDo::Draw(s) => self.draw_weapon(s),
                HolsterDo::Switch(s) => self.switch_to(s),
                HolsterDo::Nothing => {}
            }
        }
        let wheel = mouse_wheel().1;
        let variable = self.scope_turns();
        // (the range of an enemy under the crosshair is kept a moment for the holdover)
        if self.scoped() {
            if let Some((d, true)) = self.scope_target() {
                self.range_lock = Some((d, now));
            }
        }
        let wheel_does = if can_act && wheel.abs() > 0.1 {
            wheel_use(self.ads_t, variable)
        } else {
            WheelUse::Nothing
        };
        if wheel_does == WheelUse::Zoom {
            // aiming through a variable scope: the wheel turns its magnification
            // (five steps from the weakest to the strongest)
            let k = &mut self.scope_turn[self.slot as usize & 1];
            *k = (*k + wheel.signum() * 0.25).clamp(0.0, 1.0);
            // (the server keeps it for the killcam of whoever we shoot)
            let zoom = (self.ads_zoom() * 10.0).round() as u8;
            self.net.send(C2S::ScopeZoom {
                slot: self.slot & 1,
                zoom,
            });
            if let Some(a) = audio {
                a.play(Sfx::Click, 0.35);
            }
        } else if wheel_does == WheelUse::Switch && self.nade_hand.is_none() {
            match holster_wheel(was_holstered, self.holstered, self.slot) {
                HolsterDo::Draw(s) => self.draw_weapon(s),
                HolsterDo::Switch(s) => self.switch_to(s),
                _ => {}
            }
        }
        if self.slot != slot_before || self.holstered != was_holstered {
            if let Some(a) = audio {
                a.play(Sfx::Raise, 0.45);
            }
        }
        if pressed(Action::Reload) && !self.holstered && self.nade_hand.is_none() {
            self.start_reload();
        }
        // nobody shoots while skydiving or swimming
        let can_act = can_act
            && self.body.chute == toon_shared::physics::Chute::None
            && !self.body.swimming(&self.world);
        let trig_down = can_act && (binds::down(Action::Fire) || self.hold_fire);
        // also catch very quick clicks (press + release within one frame)
        let trig_pressed =
            can_act && (binds::pressed(Action::Fire) || (trig_down && !self.trigger_was_down));
        self.trigger_was_down = trig_down;
        // spawn protection: you can't be hurt, so you can't attack either.
        // Any attack key gives the protection up instead (no shot is fired).
        if self.is_protected()
            && (trig_pressed
                || pressed(Action::Grenade)
                || pressed(Action::Knife)
                || pressed(Action::Killstreak))
        {
            self.protection_dropped = true;
            self.net.send(C2S::DropProtection);
            self.next_fire = now + 0.25;
            self.melee_ready = self.melee_ready.max(now + 0.25);
            self.throw_until = self.throw_until.max(now + 0.25);
            self.trigger_was_down = true; // the click must not also fire
        }
        // fall through with attacks blocked below
        // (knocked down: no attacks of any kind)
        let shielded =
            self.is_protected() || self.downed() || self.seat().is_some_and(|(_, k)| k == 0);
        // each pull of the trigger counted (the server allows single shots and bursts that
        // many per pull); the fire mode says what the trigger asks for
        let mode = self.fire_mode_now();
        if trig_pressed {
            self.pull = self.pull.wrapping_add(1);
            self.burst_left = match mode {
                FireMode::Burst => self.ws().burst.max(1),
                _ => 0,
            };
        }
        if can_act && pressed(Action::FireMode) {
            self.next_fire_mode(&audio);
        }
        let trigger = trigger_wants(mode, trig_down, trig_pressed, self.burst_left);
        let raising = now - self.sprint_end < def.sprint_out_time as f64;
        let busy = shielded
            || self.reload_until.is_some()
            || now < self.switch_until
            || now < self.melee_until
            || now < self.throw_until
            || self.sprinting
            || raising
            || self.cooking.is_some()
            || self.nade_hand.is_some()
            || self.holstered
            || self.hand_empty();
        // a machine gun spins up while the trigger is held, down when let go
        self.spin_held = if trig_down && !busy {
            self.spin_held + dt
        } else {
            (self.spin_held - dt * 2.0).max(0.0)
        };
        let bow = self.weapon().draw_time() > 0.0;
        if bow {
            // the bow: hold to draw, let go to loose
            let mag = self.weapons[self.slot as usize].1;
            if !trig_down {
                self.draw_blocked = false;
            }
            if self.draw_from.is_some() && pressed(Action::Reload) {
                // let the string down gently: no shot
                self.draw_from = None;
                self.draw_blocked = true;
            }
            if busy || mag == 0 || now < self.next_fire || self.draw_blocked {
                self.draw_from = None;
            } else if trig_down {
                self.draw_from.get_or_insert(now);
            } else if self.draw_from.is_some() {
                let d = self.draw_now();
                self.draw_from = None;
                self.fire(&audio, d);
            }
        } else {
            self.draw_from = None;
        }
        if trigger && !bow && !busy && now >= self.next_fire {
            let (_, mag, res) = self.weapons[self.slot as usize];
            if mag > 0 {
                self.fire(&audio, 1.0);
            } else {
                if trig_pressed {
                    if let Some(a) = audio {
                        a.play(Sfx::Empty, 0.5);
                    }
                }
                if res > 0 {
                    self.start_reload();
                }
            }
        }
        // auto reload on empty after the last shot
        if self.weapons[self.slot as usize].1 == 0
            && self.weapons[self.slot as usize].2 > 0
            && self.reload_until.is_none()
            && now - self.last_fire > 0.25
            && !busy
        {
            self.start_reload();
        }
        // ---- grenades: a tap of the key takes the usual one into the hand (again: back
        // to the gun), held it opens the ring to pick from; in hand, the trigger pulls the
        // pin and holds it, let go it throws (held past its fuse, it goes off in the hand)
        let carried = self.carried_nades();
        let g_ok = can_act && !shielded;
        let (g_down, g_pressed) = (
            g_ok && binds::down(Action::Grenade),
            g_ok && pressed(Action::Grenade),
        );
        match self.gkey.update(g_down, g_pressed, now) {
            GEvent::Tap => match nade_keys::tap(self.nade_hand, self.nade_usual, &carried) {
                Some(n) => self.take_nade(n),
                None => self.put_nade_away(),
            },
            GEvent::OpenRing => self.ring_v = Vec2::ZERO,
            GEvent::CloseRing => {
                if let Some(n) = nade_keys::ring_pick(self.ring_v, &carried) {
                    if self.cooking.take().is_some() {
                        self.net.send(C2S::PinBack);
                    }
                    self.nade_usual = n;
                    self.take_nade(n);
                }
            }
            GEvent::None => {}
        }
        if let Some(n) = self.nade_hand {
            if !shielded
                && trig_pressed
                && self.cooking.is_none()
                && now >= self.throw_until
                && self.nades_of(n) > 0
            {
                self.cooking = Some(now);
                if n.fuse(self.tuning.grenade.fuse).is_some() {
                    self.net.send(C2S::PullPin(n));
                }
            }
            if let Some(start) = self.cooking {
                let fuse = nade_keys::fuse_left(n, start, now, self.tuning.grenade.fuse);
                if fuse.is_some_and(|l| l <= 0.0) {
                    self.nade_blown(n);
                    self.center_msg(
                        toon_shared::lang::t(
                            "Граната вибухнула в руці!",
                            "It went off in your hand!",
                        ),
                        2.0,
                        crate::ui::BAD,
                    );
                } else if !trig_down || shielded {
                    self.cooking = None;
                    if self.alive && !shielded {
                        self.throw_nade(n, start);
                        if let Some(a) = audio {
                            a.play(Sfx::Knife, 0.4);
                        }
                    } else {
                        self.net.send(C2S::PinBack);
                    }
                }
            }
        }
        // (with the weapon put away, or empty-handed in the battle royale, the knife is the
        // weapon: the trigger stabs with it too, but not with the click that threw a grenade)
        let stab = pressed(Action::Knife)
            || (self.hand_empty() || self.holstered)
                && self.nade_hand.is_none()
                && now >= self.throw_until
                && pressed(Action::Fire);
        if !shielded && stab && now >= self.melee_ready && self.lunge.is_none() {
            self.melee_ready = now + MELEE_COOLDOWN as f64;
            self.melee_until = now + 0.45;
            self.reload_until = None;
            // an enemy a step out of reach: a lunge first, the stab as it ends
            let me = self.body.pos;
            let others = self
                .remotes
                .values()
                .filter(|r| r.alive && !self.is_friend(r))
                .filter(|r| {
                    let chest = r.pos + Vec3::Y * r.stance.height() * 0.62;
                    self.world.line_of_sight(self.eye(), chest)
                })
                .map(|r| r.pos)
                .collect::<Vec<_>>();
            match lunge_at(me, self.yaw, &others) {
                Some((dir, secs)) if self.body.on_ground && self.seat().is_none() => {
                    self.lunge = Some((dir, now + secs as f64));
                }
                _ => self.net.send(C2S::Melee),
            }
            if let Some(a) = audio {
                a.play(Sfx::Knife, 0.7);
            }
        }
        // the lunge over (or cut short): the stab
        if let Some((_, until)) = self.lunge {
            if now >= until || !self.alive || self.seat().is_some() {
                self.lunge = None;
                if self.alive {
                    self.net.send(C2S::Melee);
                }
            }
        }
        shielded
    }

    /// The use key, «Ready», pings, the battle royale's items and the killstreak.
    /// The use key tapped on `pick`: asked of the server, and shown at once — a click, and
    /// a gun or supplies gone from the hints until the server answers (`taking`).
    fn take(&mut self, ent: u16, pick: Pick, audio: Option<&Audio>) {
        self.net.send(C2S::tap(kind_of(pick), ent));
        if let Some(a) = audio {
            a.play(Sfx::Click, 0.35);
        }
        if matches!(pick, Pick::Weapon(_) | Pick::Loot(..)) {
            self.taking = Some((ent, self.now + 1.0));
        }
    }

    fn update_actions(&mut self, can_act: bool, shielded: bool, audio: Option<&Audio>) {
        let now = self.now;
        let key = |a: Action| can_act && binds::down(a);
        let pressed = |a: Action| can_act && binds::pressed(a);
        self.using = key(Action::Use);
        // dropped weapons: F swaps (unless F is needed for the bomb right here)
        let seated = self.me.seat.is_some();
        self.pickup_target = if seated { None } else { self.find_pickup() };
        if seated && pressed(Action::Use) {
            self.net.send(C2S::Car(CarCmd::Exit));
        }
        // in a car: to another free seat (the server checks it is still free)
        if let Some((seats, mine)) = self.seat().map(|(c, k)| (c.seats, k)) {
            for (s, a) in Action::SEATS.into_iter().enumerate() {
                if pressed(a) && s != mine && seats[s] == 255 {
                    self.net.send(C2S::tap(
                        toon_shared::interact::Kind::Seat { change: true },
                        s as u16,
                    ));
                }
            }
        }
        // held things (a squadmate down, the bomb): the key going down starts the hold,
        // coming up (or the thing out of reach) ends it; the server counts the time
        let hold = if seated || !self.alive {
            None
        } else {
            self.find_hold()
        };
        self.hold_target = hold;
        let use_down = key(Action::Use);
        match self.holding {
            None if use_down && binds::pressed(Action::Use) => {
                if let Some(h) = hold {
                    self.net.send(C2S::Interact {
                        kind: h.kind,
                        id: h.id,
                        action: toon_shared::interact::Action::HoldStart,
                    });
                    self.holding = Some(h.target());
                }
            }
            Some(h) if !use_down || hold.map(|t| t.target()) != Some(h) => {
                // (a crate that vanished under the hand was opened: its box comes up)
                if h.kind == toon_shared::interact::Kind::SupplyDrop && use_down {
                    self.crate_opening = Some((h.id, now + 1.0));
                }
                self.net.send(C2S::Interact {
                    kind: h.kind,
                    id: h.id,
                    action: toon_shared::interact::Action::HoldCancel,
                });
                self.holding = None;
            }
            _ => {}
        }
        if let Some((_, until)) = self.crate_opening {
            let opened = self.br.as_ref().is_some_and(|b| b.open_box.is_some());
            if now > until {
                self.crate_opening = None;
            } else if opened && self.overlay == Overlay::None {
                self.overlay = Overlay::DeathBox;
                self.inventory_opened = now;
                self.crate_opening = None;
            }
        }
        // the thing in reach: a tap takes it, but a gun that would replace one in hand
        // wants the key held a moment (`swap_hold`), so walking past does not swap
        let target = self
            .pickup_target
            .filter(|_| !self.near_objective() && hold.is_none());
        match target {
            Some((ent, pick)) if self.swap_needed(pick) => {
                if pressed(Action::Use) {
                    self.swap_press = Some((ent, now, false));
                }
                match self.swap_press {
                    Some((e, t0, false)) if e == ent && use_down => {
                        if now - t0 >= self.swap_hold as f64 {
                            self.take(ent, pick, audio);
                            self.swap_press = Some((e, t0, true));
                        }
                    }
                    Some((e, _, true)) if e == ent && use_down => {}
                    _ => self.swap_press = None,
                }
            }
            Some((ent, pick)) => {
                self.swap_press = None;
                if pressed(Action::Use) {
                    self.take(ent, pick, audio);
                    // (the box's screen opens at once; the server's refusal closes it)
                    if pick == Pick::DeathBox {
                        self.overlay = Overlay::DeathBox;
                        self.inventory_opened = now;
                    }
                }
            }
            None => self.swap_press = None,
        }
        if let Some((_, _, me, _)) = self.ready {
            if pressed(Action::Ready) {
                self.net.send(C2S::Ready(!me));
            }
        }
        if pressed(Action::Ping) && self.alive {
            self.ping();
        }
        if self.mode == Mode::Br && pressed(Action::Heal) {
            self.net.send(C2S::UseMedkit);
        }
        if self.mode == Mode::Br && pressed(Action::Bandage) {
            self.net.send(C2S::UseBandage);
        }
        if self.mode == Mode::Br && pressed(Action::Drink) {
            self.net.send(C2S::UseDrink);
        }
        if self.mode == Mode::Br
            && self.br.as_ref().is_some_and(|b| !b.in_plane)
            && pressed(Action::Inventory)
        {
            self.overlay = Overlay::Inventory;
            self.inventory_opened = now;
        }
        if !shielded && pressed(Action::Killstreak) {
            match self.me.rewards.last() {
                Some(k) if k.needs_target() => self.overlay = Overlay::Airstrike,
                Some(Killstreak::Nrk) => self.overlay = Overlay::RobotMode,
                Some(_) => self.net.send(C2S::UseKillstreak {
                    target: None,
                    pilot: true,
                }),
                None => self.center_msg(
                    toon_shared::lang::t("Немає доступних кілстріків", "No killstreaks available"),
                    1.5,
                    crate::ui::MUTED,
                ),
            }
        }
    }

    /// Dead: no aiming or running; a click skips the killcam, then respawns.
    fn update_dead(&mut self, playing_input: bool) {
        self.ads_t = 0.0;
        self.sprinting = false;
        self.using = false;
        // click skips the killcam, then respawns
        if playing_input && binds::pressed(Action::Fire) {
            // a click skips the killcam; once it is over, a click respawns
            if !self.skip_killcam() && self.team.is_playing() && self.me.respawn_in <= 0.0 {
                self.net.send(C2S::Spawn);
            }
        }
    }

    /// Where we are and what we hold, to the server 30 times a second.
    fn send_input(&mut self) {
        let now = self.now;
        // ---- send input @30 Hz
        if now - self.last_input_send >= 1.0 / 30.0 {
            self.last_input_send = now;
            self.send_drive();
            self.seq += 1;
            let mut f = 0;
            if self.sprinting {
                f |= flags::SPRINT;
            }
            if self.ads_t > 0.5 {
                f |= flags::ADS;
            }
            if self.body.on_ground {
                f |= flags::ON_GROUND;
            }
            if self.using {
                f |= flags::USE;
            }
            if now < self.kicked_until {
                f |= flags::KICKED;
            }
            if self.holstered {
                f |= flags::HOLSTERED;
            }
            self.net.send_unreliable(C2S::Input(InputState {
                seq: self.seq,
                life: self.life,
                pos: self.body.pos.to_array(),
                vel: self.body.vel.to_array(),
                yaw: self.yaw,
                pitch: self.pitch,
                stance: self.body.stance.to_u8(),
                flags: f,
                slot: self.slot,
                interp_ms: (self.interp * 1000.0).round() as u16,
                snap_ack: self.snaps.ack(),
                at: crate::clock::now(),
                fixed: self.net.fixed(),
            }));
            self.net.flush();
        }
        self.net.maybe_flush(1.0 / 60.0);
    }

    /// Shakes, hit markers, messages and strike markers wear off.
    fn update_timers(&mut self, dt: f32) {
        let now = self.now;
        // ---- misc timers
        let found = if self.scoped() {
            self.hold_range()
        } else {
            None
        };
        self.hold_shown = crate::hud::smooth_hold(self.hold_shown, found, dt);
        self.shake = (self.shake - dt * 2.5).max(0.0);
        self.cam_smooth *= (-dt * 14.0).exp();
        // (a correction: 95% of the way in a tenth of a second)
        self.fix_smooth *= (-dt * 30.0).exp();
        if self.fix_smooth.length() < 0.001 {
            self.fix_smooth = Vec3::ZERO;
        }
        if self.cam_smooth.length() < 0.001 {
            self.cam_smooth = Vec3::ZERO;
        }
        self.dmg_dirs.retain(|d| now - d.1 < 1.6);
        self.popups.retain(|p| now - p.1 < 1.6);
        if let Some((_, until, _)) = &self.center {
            if now > *until {
                self.center = None;
            }
        }
        self.airstrikes.retain(|a| now - a.2 < 5.0);
        self.artillery.retain(|a| now - a.2 < 9.0);
    }

    /// Rain splashes on whatever is under the sky around us.
    fn rain_splashes(&mut self, dt: f32, settings: &Settings) {
        // rain splashes on whatever is under the sky around us
        if self.weather == Weather::Rain && self.killcam.is_none() {
            let eye = self.camera().0;
            let n = (dt * 90.0 * (1.0 + settings.effects as f32)).min(8.0);
            let mut k = n.floor() as u32 + (self.rng.f32() < n.fract()) as u32;
            while k > 0 {
                k -= 1;
                let a = self.rng.range(0.0, std::f32::consts::TAU);
                let d = 1.5 + 12.0 * self.rng.f32().sqrt();
                let p = eye + vec3(a.cos() * d, 0.0, a.sin() * d);
                let top = self
                    .world
                    .floor_below(p + vec3(0.0, 20.0, 0.0), 45.0)
                    .into_iter()
                    .chain(self.world.ground(p.x, p.z))
                    .fold(f32::MIN, f32::max);
                if top > f32::MIN && (top - eye.y).abs() < 12.0 {
                    self.fx.splash(vec3(p.x, top + 0.03, p.z));
                }
            }
        }
    }

    /// Effects: overtime cues, particles, falling ruins, grenade trails, the bomb's beeps.
    fn update_effects(&mut self, dt: f32, audio: Option<&Audio>) {
        let now = self.now;
        self.overtime_cues(audio);
        if self.progress.tidy(self.now) {
            if let Some(a) = audio {
                a.play(Sfx::Streak, 0.35);
            }
        }
        self.fx.update(dt);
        for (at, d, flesh) in std::mem::take(&mut self.fx.landed) {
            if flesh {
                self.fx.flesh(at);
            } else {
                self.bullet_hit(at, d);
            }
        }
        self.ruins.update(
            &self.map,
            &mut self.level,
            &mut self.fx,
            crate::clock::now(),
        );
        // grenade smoke trails
        for e in &self.ents {
            if let EntSnap::Grenade { pos, .. } = e {
                self.fx.smoke_trail(Vec3::from_array(*pos));
            }
        }
        // planted bomb beeps faster near the end
        if let Some(b) = &self.bomb {
            if b.planted_at.is_some() {
                let period = (b.timer / 30.0).clamp(0.12, 1.0) as f64;
                if now - self.bomb_beep > period {
                    self.bomb_beep = now;
                    if let Some(a) = audio {
                        a.play_at(Sfx::Beep, Vec3::from_array(b.pos), self.eye(), 0.6, 60.0);
                    }
                }
            }
        }
    }

    /// Sounds that follow where things are: helicopters, engines, rain, drones.
    fn update_ambient_sound(&mut self, audio: Option<&Audio>) {
        if let Some(a) = audio {
            let ear = self.camera().0;
            let nearest = |it: &mut dyn Iterator<Item = Vec3>| {
                it.min_by(|a, b| a.distance(ear).total_cmp(&b.distance(ear)))
            };
            let heli = nearest(&mut self.ents.iter().filter_map(|e| match e {
                EntSnap::Heli { pos, .. } => Some(Vec3::from_array(*pos)),
                _ => None,
            }));
            a.heli(heli.map(|p| (p, ear)));
            // the nearest running engine: ours, or a car or boat that moves or has
            // somebody in it
            let mine = self.me.seat.filter(|_| self.alive).map(|s| s.0);
            let engine = self
                .cars
                .iter()
                .filter(|(id, c)| {
                    Some(**id) == mine
                        || c.state.speed.abs() > 0.5
                        || c.seats.iter().any(|s| *s != 255)
                })
                .map(|(id, c)| {
                    let at = if Some(*id) == mine { ear } else { c.state.pos };
                    (at, c.state.speed.abs(), c.kind.max_speed())
                })
                .min_by(|a, b| a.0.distance(ear).total_cmp(&b.0.distance(ear)));
            match engine {
                Some((at, speed, max)) => a.engine(Some((at, ear)), speed / max.max(1.0)),
                None => a.engine(None, 0.0),
            }
            // rain: loud out in it, a murmur under a roof
            let rain = (self.weather == Weather::Rain && self.killcam.is_none()).then(|| {
                let eye = self.camera().0;
                if self.world.line_of_sight(eye, eye + vec3(0.0, 25.0, 0.0)) {
                    1.0
                } else {
                    0.4
                }
            });
            a.rain(rain);
            // the nearest drone buzzes (our own one right in our ears)
            let own = self
                .piloting
                .as_ref()
                .filter(|p| p.kind != toon_shared::vehicles::VehicleKind::Nrk)
                .map(|_| ear);
            let drone = nearest(
                &mut self
                    .ents
                    .iter()
                    .filter_map(|e| match e {
                        EntSnap::Vehicle { pos, kind, .. }
                            if *kind != toon_shared::vehicles::VehicleKind::Nrk =>
                        {
                            Some(Vec3::from_array(*pos))
                        }
                        _ => None,
                    })
                    .chain(own),
            );
            a.drone(drone.map(|p| (p, ear)));
        }
    }
}

/// What the mouse wheel does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WheelUse {
    /// Turns a variable scope's magnification.
    Zoom,
    /// Swaps the gun in hand.
    Switch,
    Nothing,
}

/// The wheel's job (`ads`: how far the sights are up, 0..1; `variable`: the scope can be
/// turned): aiming through a variable scope it turns it, aiming through any other sight
/// (or while the sights come up) it does nothing, not aiming it swaps the gun. (The number
/// keys swap guns as ever.)
pub fn wheel_use(ads: f32, variable: bool) -> WheelUse {
    if ads <= 0.0 {
        WheelUse::Switch
    } else if variable && ads > 0.5 {
        WheelUse::Zoom
    } else {
        WheelUse::Nothing
    }
}

/// Whether the trigger asks for a shot now: in automatic while it is held, single shots
/// as it goes down, a burst as long as the pull's shots last (held or not).
pub fn trigger_wants(mode: FireMode, down: bool, pressed: bool, burst_left: u8) -> bool {
    match mode {
        FireMode::Auto => down,
        FireMode::Single => pressed,
        FireMode::Burst => burst_left > 0,
    }
}

/// What the holster's key and the guns' keys do this frame.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HolsterDo {
    Nothing,
    PutAway,
    /// Draw the weapon again: this gun.
    Draw(u8),
    /// The other gun, as ever.
    Switch(u8),
}

/// The holster's key puts the weapon away or draws it again (the gun that was in hand);
/// with it put away, either gun's key draws that gun; otherwise they swap guns.
pub fn holster_keys(holstered: bool, slot: u8, holster: bool, gun: Option<u8>) -> HolsterDo {
    match (holstered, holster, gun) {
        (true, _, Some(s)) => HolsterDo::Draw(s),
        (true, true, None) => HolsterDo::Draw(slot),
        (false, true, _) => HolsterDo::PutAway,
        (false, false, Some(s)) => HolsterDo::Switch(s),
        _ => HolsterDo::Nothing,
    }
}

/// The mouse wheel, not aiming: the other gun, or with the weapon put away the gun that was
/// in hand. In the frame the holster's key was pressed it does nothing.
pub fn holster_wheel(was_holstered: bool, holstered: bool, slot: u8) -> HolsterDo {
    match (was_holstered, holstered) {
        (true, true) => HolsterDo::Draw(slot),
        (false, false) => HolsterDo::Switch(1 - slot),
        _ => HolsterDo::Nothing,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_trigger_fires_held_once_a_press_or_a_bursts_shots() {
        use FireMode::*;
        assert!(trigger_wants(Auto, true, false, 0));
        assert!(!trigger_wants(Auto, false, false, 0));
        // single: only as it goes down
        assert!(trigger_wants(Single, true, true, 0));
        assert!(!trigger_wants(Single, true, false, 0));
        // a burst: its shots, even let go
        assert!(trigger_wants(Burst, false, false, 2));
        assert!(!trigger_wants(Burst, true, false, 0));
        // the switch goes round the gun's modes, an unknown choice falls back to the first
        let rifle = FireMode::modes(toon_shared::weapons::WeaponClass::Rifle, true, 0);
        assert_eq!(rifle, vec![Auto, Single]);
        assert_eq!(Auto.next(&rifle), Single);
        assert_eq!(Single.next(&rifle), Auto);
        assert_eq!(Burst.effective(&rifle), Auto);
        let burst = FireMode::modes(toon_shared::weapons::WeaponClass::Smg, true, 3);
        assert_eq!(Single.next(&burst), Burst);
        assert_eq!(Burst.next(&burst), Auto);
        let pistol = FireMode::modes(toon_shared::weapons::WeaponClass::Pistol, false, 0);
        assert_eq!(Auto.effective(&pistol), Single);
        let lmg = FireMode::modes(toon_shared::weapons::WeaponClass::Lmg, true, 0);
        assert_eq!(lmg, vec![Auto]);
    }

    #[test]
    fn the_holster_key_puts_away_and_draws_and_either_gun_key_draws_that_gun() {
        use HolsterDo::*;
        // out: the key puts it away, the guns' keys swap guns
        assert_eq!(holster_keys(false, 0, true, None), PutAway);
        assert_eq!(holster_keys(false, 0, false, Some(1)), Switch(1));
        assert_eq!(holster_keys(false, 0, false, None), Nothing);
        // put away: the key draws the gun that was in hand, a gun's key that gun
        assert_eq!(holster_keys(true, 1, true, None), Draw(1));
        assert_eq!(holster_keys(true, 1, false, Some(0)), Draw(0));
        assert_eq!(holster_keys(true, 1, false, Some(1)), Draw(1));
        assert_eq!(holster_keys(true, 0, false, None), Nothing);
        // the wheel: the other gun, or the one put away
        assert_eq!(holster_wheel(false, false, 0), Switch(1));
        assert_eq!(holster_wheel(true, true, 1), Draw(1));
        assert_eq!(holster_wheel(false, true, 0), Nothing);
        assert_eq!(holster_wheel(true, false, 0), Nothing);
    }

    #[test]
    fn the_wheel_zooms_a_variable_scope_and_swaps_guns_only_when_not_aiming() {
        // not aiming: whatever the sight, it swaps the gun
        assert_eq!(wheel_use(0.0, true), WheelUse::Switch);
        assert_eq!(wheel_use(0.0, false), WheelUse::Switch);
        // aiming through a 2-4x or 3-8x: the magnification
        assert_eq!(wheel_use(1.0, true), WheelUse::Zoom);
        // aiming through a red dot, the iron sights, a fixed 2x or sniper scope: nothing
        assert_eq!(wheel_use(1.0, false), WheelUse::Nothing);
        // the sights coming up: nothing yet (no gun swapped half way into the scope)
        assert_eq!(wheel_use(0.3, true), WheelUse::Nothing);
        assert_eq!(wheel_use(0.3, false), WheelUse::Nothing);
    }
}

/// How fast a knife lunge carries the player (m/s): about a sprint, which the server's
/// movement check allows.
pub const LUNGE_SPEED: f32 = 7.0;
/// How far out of the knife's reach an enemy may be for a lunge (m).
pub const LUNGE_REACH: f32 = 0.7;

/// A lunge for a stab from `me` facing `yaw`, the enemies' feet `others`: when none is in
/// the knife's reach (`MELEE_RANGE`, body to body along the ground, in front, about level,
/// as the server checks) and the nearest in front is at most `LUNGE_REACH` further — which
/// way and for how long, to end up well inside the reach.
pub fn lunge_at(me: Vec3, yaw: f32, others: &[Vec3]) -> Option<(Vec3, f32)> {
    let fwd = look_dir(yaw, 0.0);
    let mut best: Option<(Vec3, f32)> = None;
    for o in others {
        let flat = vec3(o.x - me.x, 0.0, o.z - me.z);
        let d = flat.length();
        if !d.is_finite() || (o.y - me.y).abs() > MELEE_HEIGHT || d > 0.3 && flat.dot(fwd) < 0.5 * d
        {
            continue;
        }
        if d <= MELEE_RANGE {
            // someone already in reach: just stab
            return None;
        }
        if d <= MELEE_RANGE + LUNGE_REACH && best.is_none_or(|b| d < b.1) {
            best = Some((flat / d, d));
        }
    }
    best.map(|(dir, d)| (dir, (d - (MELEE_RANGE - 0.4)) / LUNGE_SPEED))
}

#[cfg(test)]
mod lunge_tests {
    use super::*;

    /// 2.4 m off in front: a lunge towards them, long enough to end 1.6 m off; 1.8 m off:
    /// none (in reach already); 3 m, or behind, or high above: none.
    #[test]
    fn a_lunge_only_for_an_enemy_a_step_out_of_reach() {
        let me = Vec3::ZERO;
        let yaw = toon_shared::yaw_of(vec3(1.0, 0.0, 0.0));
        let (dir, secs) = lunge_at(me, yaw, &[vec3(2.4, 0.0, 0.0)]).expect("a lunge");
        assert!(dir.distance(vec3(1.0, 0.0, 0.0)) < 1e-4);
        assert!((2.4 - secs * LUNGE_SPEED - 1.6).abs() < 1e-4);
        assert!(secs < 0.15, "a lunge of {secs} s");
        assert!(lunge_at(me, yaw, &[vec3(1.8, 0.0, 0.0)]).is_none());
        assert!(lunge_at(me, yaw, &[vec3(1.8, 0.0, 0.0), vec3(2.4, 0.0, 0.0)]).is_none());
        assert!(lunge_at(me, yaw, &[vec3(3.0, 0.0, 0.0)]).is_none());
        assert!(lunge_at(me, yaw, &[vec3(-2.4, 0.0, 0.0)]).is_none());
        assert!(lunge_at(me, yaw, &[vec3(2.4, 2.0, 0.0)]).is_none());
        // the nearer of two
        let (dir, _) = lunge_at(me, yaw, &[vec3(2.6, 0.0, 0.5), vec3(2.2, 0.0, -0.3)]).unwrap();
        assert!(dir.z < 0.0);
    }
}
