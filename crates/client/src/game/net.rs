//! Messages from the server, chat and the connection itself.

use super::*;
use toon_shared::arcade::ModeInfo;

impl GameClient {
    /// Seconds since the server last said anything.
    pub fn net_silence(&self) -> f32 {
        self.net.last_recv.elapsed().as_secs_f32()
    }

    /// The server has gone quiet: we stand where we are (nobody else moves either) and
    /// wait for it, up to [`NET_GIVE_UP`] seconds.
    pub fn net_lost(&self) -> bool {
        self.net_silence() > NET_LOST_AFTER
    }

    /// How long (s of silence) we may still come back as ourselves: the half minute the
    /// server waits for a silent connection and the time it then keeps our place (in a
    /// battle royale only while we are alive in the round).
    pub fn give_up_after(&self) -> f32 {
        let kept = self.mode != Mode::Br || (self.alive && self.state == MatchState::Playing);
        NET_GIVE_UP
            + if kept {
                self.gs.reconnect.max(0.0)
            } else {
                0.0
            }
    }

    /// Seconds left to come back as ourselves while a new connection is being tried.
    pub fn rejoin_left(&self) -> f32 {
        self.rejoin
            .until
            .map_or(self.give_up_after() - self.net_silence(), |u| {
                (u - crate::clock::now()) as f32
            })
            .max(0.0)
    }

    /// The server said it no longer has us: come back on a new connection at once while it
    /// keeps our place, or go.
    fn lost_by_server(&mut self) {
        if self.rejoin.until.is_some() {
            return;
        }
        let kept = self.give_up_after() - NET_GIVE_UP;
        if kept <= 0.0 {
            self.leave = Some(Leave::Bye(Farewell::Lost));
            return;
        }
        self.rejoin.until = Some(crate::clock::now() + kept as f64);
        self.rejoin.forced = true;
    }

    /// The server silent (or it said it lost us): tries a new connection now and then (1,
    /// 2, 4, 8, 8... s apart); the first that is let in takes the old one's place. Past
    /// the time our place is kept we go back to the menu.
    pub fn try_rejoin(&mut self) {
        let silence = self.net_silence();
        let now = crate::clock::now();
        if !self.rejoin.forced {
            if silence < REJOIN_AFTER {
                // (it came back by itself)
                self.rejoin = Rejoin::default();
                return;
            }
            if self.rejoin.until.is_none() {
                self.rejoin.until = Some(now - silence as f64 + self.give_up_after() as f64);
            }
        }
        if self.rejoin.until.is_some_and(|u| now > u) {
            self.leave = Some(Leave::Bye(Farewell::Lost));
            return;
        }
        if let Some(net) = &mut self.rejoin.pending {
            net.maybe_flush(0.1);
            let msgs = net.poll();
            if let Some(at) = msgs.iter().position(|m| matches!(m, S2C::Welcome { .. })) {
                let net = self.rejoin.pending.take().expect("pending");
                self.rejoined(net, msgs.into_iter().skip(at).collect());
                return;
            }
            for m in &msgs {
                if let S2C::Reject(why) = m {
                    // (the server still hears the old connection: try again later;
                    // anything else, the server will not have us)
                    if !playing_elsewhere(why) {
                        self.leave = Some(Leave::Refused(why.clone()));
                    }
                    self.rejoin.pending = None;
                }
            }
        }
        if now >= self.rejoin.next_try {
            self.rejoin.pending = self.net.again().ok();
            self.rejoin.tries += 1;
            let wait = if self.rejoin.wait > 0.0 {
                self.rejoin.wait
            } else {
                1.0
            };
            self.rejoin.next_try = now + wait;
            self.rejoin.wait = (wait * 2.0).min(REJOIN_MAX_WAIT);
        }
    }

    /// A new connection was let in: it is ours from now on. As the same player (the
    /// server kept our place) we go on as we were; otherwise as anyone who just came in.
    fn rejoined(&mut self, net: NetClient, msgs: Vec<S2C>) {
        self.net = net;
        // (a new connection tells everything afresh; what it sent so far came now)
        self.snaps.clear();
        self.arrived = self.now;
        self.rejoin = Rejoin::default();
        let mut rest = msgs.into_iter();
        if let Some(S2C::Welcome {
            id,
            map,
            mode,
            settings,
            nonce,
            ..
        }) = rest.next()
        {
            if id != self.my_id || map != self.map.id || mode != self.mode {
                self.load_map(map, mode, settings);
                self.alive = false;
            } else {
                self.gs = settings;
            }
            self.my_id = id;
            self.rcon_nonce = nonce;
            self.rcon_seq = 0;
        }
        self.center_msg(
            toon_shared::lang::t("Зв'язок відновлено", "Connection restored").to_string(),
            2.0,
            crate::ui::GOOD,
        );
        for m in rest {
            self.handle_msg(m, &mut None);
        }
    }

    pub fn handle_msg(&mut self, m: S2C, audio: &mut Option<&Audio>) {
        let now = crate::clock::now();
        match m {
            S2C::Welcome { .. } => {}
            S2C::Reject(reason) => self.leave = Some(Leave::Refused(reason)),
            S2C::Bye(Farewell::Lost) => self.lost_by_server(),
            S2C::Bye(bye) => self.leave = Some(Leave::Bye(bye)),
            S2C::MapChange {
                map,
                mode,
                settings,
            } => {
                self.load_map(map, mode, settings);
                self.marker = None;
                self.big_map = false;
                let name = self.map.id.name();
                self.center_msg(format!("{name} — {}", mode.name()), 4.0, crate::ui::ACCENT);
            }
            S2C::Snapshot(s) => self.on_snapshot(*s, audio),
            S2C::SnapDelta(d) => {
                // (its base gone: dropped, the server tells the next against what we have)
                match self.snaps.receive(&d) {
                    Some(s) => self.on_snapshot(s, audio),
                    None => {
                        // (its shots are all there all the same: shown, once)
                        self.netstat.unbuilt += 1;
                        let shots: Vec<ShotFx> = d
                            .shots
                            .into_iter()
                            .filter(|sh| self.seen_shots.first(sh.seq))
                            .collect();
                        self.netstat.shots += shots.len() as u64;
                        self.play_shots(shots, *audio);
                    }
                }
            }
            S2C::Scoreboard(rows) => self.scoreboard = rows,
            S2C::Spawned {
                pos,
                yaw,
                life,
                loadout,
            } => {
                self.body = Body {
                    pos: Vec3::from_array(pos),
                    vel: Vec3::ZERO,
                    on_ground: true,
                    stance: Stance::Stand,
                    ..Default::default()
                };
                // battle royale: out of the plane, falling
                let p = Vec3::from_array(pos);
                let ground = self
                    .world
                    .floor_below(p, 400.0)
                    .into_iter()
                    .chain(self.world.ground(p.x, p.z))
                    .fold(f32::MIN, f32::max);
                if self.mode == Mode::Br && p.y > ground + 20.0 {
                    self.body.chute = toon_shared::physics::Chute::FreeFall;
                    self.body.on_ground = false;
                }
                self.cam_smooth = Vec3::ZERO;
                self.fix_smooth = Vec3::ZERO;
                self.want_stance = Stance::Stand;
                self.yaw = yaw;
                self.pitch = 0.0;
                self.life = life;
                self.alive = true;
                self.loadout = loadout;
                self.weapons = [
                    (
                        loadout.primary,
                        self.tuning.weapon(loadout.primary).mag,
                        loadout.reserve_for(loadout.primary, &self.tuning),
                    ),
                    (
                        loadout.secondary,
                        self.tuning.weapon(loadout.secondary).mag,
                        loadout.reserve_for(loadout.secondary, &self.tuning),
                    ),
                ];
                self.slot = 0;
                self.holstered = false;
                self.nade_hand = None;
                self.gkey = Default::default();
                self.grenades = loadout.grenades();
                self.smokes = loadout.tacticals();
                self.kit = loadout;
                self.reload_until = None;
                self.switch_until = now + 0.3;
                self.switch_dur = 0.3;
                self.ads_t = 0.0;
                self.shot_streak = 0;
                self.recoil_accum = 0.0;
                self.protection_dropped = false;
                self.stamina = self.sprint_max();
                self.cooking = None;
                self.death_info = None;
                self.has_class = true;
                if !self.killcam.as_ref().is_some_and(|k| k.final_cam) {
                    self.killcam = None;
                }
                self.pending_killcam = None;
                self.reload_cue = 0;
                self.spawn_time = now;
                if matches!(self.overlay, Overlay::Class | Overlay::Team) {
                    self.overlay = Overlay::None;
                }
            }
            S2C::TeamSet(t) => {
                self.team = t;
                if t.is_playing() && matches!(self.mode, Mode::Br | Mode::Gun) && !self.has_class {
                    // no classes in the battle royale (you find your weapons) and in the gun
                    // game (the ladder gives them)
                    self.choose_class(DEFAULT_CLASSES[0].1);
                    // (the lobby has the character chooser)
                    self.overlay = Overlay::None;
                } else if t.is_playing() {
                    if !self.has_class {
                        self.overlay = Overlay::Class;
                    }
                } else {
                    self.alive = false;
                    if self.overlay == Overlay::Team {
                        self.overlay = Overlay::None;
                    }
                }
            }
            // (its number, said back with each input, is the connection's: `NetClient`)
            S2C::Correction { pos, life, why, .. } => {
                if life == self.life {
                    let new = Vec3::from_array(pos);
                    if why != fix::PLACED {
                        let off = (self.body.pos - new).length();
                        let n = &mut self.netstat;
                        n.corrections += 1;
                        n.fixes[(why as usize).min(n.fixes.len() - 1)] += 1;
                        n.fix_metres += off;
                        n.fix_most = n.fix_most.max(off);
                    }
                    // the view glides there over a tenth of a second instead of jumping
                    // (out of a car it is put there at once)
                    let err = self.body.pos - new;
                    if why != fix::PLACED && err.length() < 20.0 {
                        self.fix_smooth += err;
                    }
                    self.body.pos = new;
                    self.body.vel = Vec3::ZERO;
                }
            }
            S2C::Kill {
                killer,
                victim,
                cause,
                headshot,
                killer_name,
                victim_name,
                killer_team,
                victim_team,
                dist,
                gear,
            } => {
                let st = self.server_now();
                self.recorder.event(
                    st,
                    Event::Kill {
                        killer,
                        victim,
                        cause,
                        headshot,
                        gear,
                    },
                );
                if let Some(k) = killer {
                    if self.state == MatchState::Playing {
                        self.highlights.on_kill(
                            st,
                            KillInfo {
                                killer: k,
                                victim,
                                killer_name: killer_name.clone(),
                                victim_name: victim_name.clone(),
                                killer_team,
                                cause,
                                headshot,
                                gear,
                            },
                            dist,
                        );
                    }
                }
                self.count_kill(
                    (killer, victim),
                    (&killer_name, &victim_name),
                    (cause, headshot, dist as f32),
                    killer_team != victim_team || self.mode.solo(),
                    now,
                );
                let blow = DeathBlow {
                    cause,
                    headshot,
                    from: self.blow_source(killer, cause),
                };
                self.blows.insert(victim, (blow, now));
                if victim == self.my_id {
                    let was_alive = self.alive;
                    self.alive = false;
                    self.death_time = now;
                    self.death_pos = self.eye();
                    self.spec_pos = self.death_pos + vec3(0.0, 4.0, 0.0);
                    self.death_info =
                        Some((killer_name.clone(), cause, killer.filter(|k| *k != victim)));
                    self.cooking = None;
                    self.nade_hand = None;
                    if was_alive && self.team.is_playing() {
                        let r = Ragdoll::new(
                            self.body.pos,
                            self.yaw,
                            self.body.stance,
                            self.body.vel,
                            self.team,
                            blow,
                            &mut self.rng,
                        );
                        self.add_ragdoll(victim, r);
                    }
                    // killcam a moment later, once the replay has the whole kill
                    if let Some(k) = killer.filter(|k| *k != victim && has_killcam(cause)) {
                        self.pending_killcam = Some((
                            now + KILLCAM_DELAY,
                            KillInfo {
                                killer: k,
                                victim,
                                killer_name: killer_name.clone(),
                                victim_name: victim_name.clone(),
                                killer_team,
                                cause,
                                headshot,
                                gear,
                            },
                            false,
                        ));
                    }
                }
                if killer == Some(self.my_id) && victim != self.my_id {
                    if let Some(a) = audio {
                        a.play(Sfx::Kill, 0.6);
                    }
                }
                self.killfeed.push(KillLine {
                    killer: killer_name,
                    victim: victim_name,
                    kteam: killer_team,
                    vteam: victim_team,
                    cause,
                    headshot,
                    time: now,
                    kme: killer == Some(self.my_id),
                    vme: victim == self.my_id,
                    dist,
                });
                if self.killfeed.len() > 6 {
                    self.killfeed.remove(0);
                }
            }
            S2C::HitConfirm { kill, headshot } => {
                self.hitmarker = now;
                self.hit_kill = kill;
                self.hit_head = headshot;
                if let Some(a) = audio {
                    a.play(Sfx::Hit, 0.55);
                    if headshot {
                        a.play(Sfx::HitHead, 0.55);
                    }
                }
            }
            S2C::Flashed(k) => {
                let k = k.clamp(0.0, 1.0);
                self.flashed = (now + 0.6 + 3.5 * k as f64, k);
                if let Some(a) = audio {
                    a.play(Sfx::Explosion, 0.6 * k);
                }
            }
            S2C::Damaged { from, amount } => {
                self.dmg_dirs.push((Vec3::from_array(from), now));
                self.dmg_flash = now;
                self.shake = (self.shake + amount * 0.01).min(0.6);
                if let Some(a) = audio {
                    a.play(Sfx::Hurt, 0.5);
                }
            }
            S2C::Explosion { pos, radius, big } => {
                let p = Vec3::from_array(pos);
                self.recorder
                    .event(self.server_now(), Event::Explosion { pos: p, radius });
                self.explosions.push((p, now));
                self.fx.explosion(p, radius);
                let d = p.distance(self.eye());
                self.shake = (self.shake
                    + (1.0 - d / (radius * 4.0)).max(0.0) * if big { 1.0 } else { 0.6 })
                .min(1.2);
                if let Some(a) = audio {
                    a.play_at(Sfx::Explosion, p, self.camera().0, 1.0, 260.0);
                }
            }
            S2C::Blast(b) => {
                let now = crate::clock::now();
                let ear = self.camera().0;
                self.ruins.blast(
                    b,
                    &mut self.map,
                    &mut self.world,
                    &mut self.level,
                    &mut self.fx,
                    *audio,
                    ear,
                    now,
                );
            }
            S2C::Blasts(list) => {
                self.ruins
                    .replay(list, &mut self.map, &mut self.world, &mut self.level);
            }
            S2C::Melee { id } => {
                self.recorder.event(self.server_now(), Event::Melee(id));
                if let Some(r) = self.remotes.get_mut(&id) {
                    r.melee_t = now;
                    if let Some(a) = audio {
                        a.play_at(Sfx::Knife, r.pos, self.body.pos, 0.8, 25.0);
                    }
                }
            }
            S2C::Doors(open) => {
                for k in 0..self.world.doors.len() {
                    let state = open.iter().find(|o| o.0 as usize == k).map_or(0, |o| o.1);
                    self.world.set_door_state(k, state);
                }
            }
            S2C::Leaderboards(boards) => {
                self.leaderboards = Some(boards);
            }
            S2C::Door(k, open) => {
                let k = k as usize;
                if k < self.world.doors.len() && self.world.door_state(k) != open {
                    self.world.set_door_state(k, open);
                    let eye = self.eye();
                    let c = self.world.doors[k].centre();
                    if let Some(a) = audio.filter(|_| c.distance(eye) < 30.0) {
                        let s = if open != 0 { Sfx::Door } else { Sfx::DoorShut };
                        a.play_at(s, c, eye, 0.8, 30.0);
                    }
                }
            }
            S2C::Ents { add, remove } => {
                for id in remove {
                    self.lying.remove(&id);
                }
                for e in add {
                    self.lying.insert(e.id(), e);
                }
            }
            S2C::ScorePopup { points, text } => {
                self.popups.push((format!("+{points} {text}"), now));
                if self.state == MatchState::Playing {
                    self.progress.score(points, now);
                }
            }
            S2C::Chat {
                from,
                team,
                text,
                team_only,
            } => {
                let line = if from.is_empty() {
                    text
                } else if team_only {
                    tr!("(команда) {from}: {text}", "(team) {from}: {text}")
                } else {
                    format!("{from}: {text}")
                };
                let color = if from.is_empty() {
                    crate::ui::MUTED
                } else if from == "Адмін" || from == "Admin" {
                    crate::ui::ACCENT
                } else {
                    self.tcol(team)
                };
                self.push_chat(line, color);
            }
            S2C::Center { text, secs } => self.center_msg(text, secs as f64, crate::ui::TEXT),
            // the server turned the use key down: say why, and take back what was shown
            // at once (the box's screen)
            S2C::InteractResult {
                kind,
                id,
                refused: Some(why),
            } => {
                // a hold the server did not take: it is not held
                if self.holding == Some(toon_shared::interact::Target { kind, id }) {
                    self.holding = None;
                }
                // a thing we hid at once: back
                if self.taking.is_some_and(|(t, _)| t == id) {
                    self.taking = None;
                }
                if kind == toon_shared::interact::Kind::DeathBox
                    && self.overlay == Overlay::DeathBox
                {
                    self.overlay = Overlay::None;
                }
                self.center_msg(toon_shared::lang::pick(why.text()), 1.2, crate::ui::TEXT);
            }
            S2C::InteractResult { .. } => {}
            S2C::StreakReady(k) => {
                self.center_msg(
                    tr!(
                        "{} готовий! Натисни {}",
                        "{} ready! Press {}",
                        k.name(),
                        binds::key(Action::Killstreak)
                    ),
                    3.0,
                    crate::ui::ACCENT,
                );
                self.streak_hint = Some(k);
                if let Some(a) = audio {
                    a.play(Sfx::Streak, 0.7);
                }
            }
            S2C::StreakUsed { by, team, streak } => {
                let friendly = team == self.team;
                let text = if friendly {
                    tr!("{by}: {} — дружній!", "{by}: {} — friendly!", streak.name())
                } else {
                    tr!("Ворожий {}!", "Enemy {}!", streak.name().to_lowercase())
                };
                self.center_msg(
                    text,
                    2.5,
                    if friendly {
                        crate::ui::GOOD
                    } else {
                        crate::ui::BAD
                    },
                );
            }
            S2C::Artillery { target, radius } => {
                let t = Vec3::from_array(target);
                self.artillery.push((t, radius, now));
                // shells whistle in over a few seconds
                if let Some(a) = audio {
                    let d = t.distance(self.eye());
                    let v = (1.0 - d / 140.0).clamp(0.25, 1.0);
                    for k in 0..6 {
                        a.play_later(Sfx::Whistle, 2.2 + k as f32 * 0.7, v * 0.8);
                    }
                }
            }
            S2C::Airstrike { from, to } => {
                self.airstrikes
                    .push((Vec3::from_array(from), Vec3::from_array(to), now));
                if let Some(a) = audio {
                    a.play(Sfx::Jet, 0.9);
                }
            }
            S2C::MatchSummary(sum) => {
                self.summary = Some((sum, now));
                self.reel = 0;
                self.clips = Default::default();
            }
            S2C::ClipPart {
                clip,
                part,
                parts,
                data,
            } => self.clips.add(clip, part, parts, data),
            S2C::Mode(info) => self.on_mode_info(info, now),
            S2C::MatchEnd { winner, text } => {
                // (watching earns nothing; a battle royale's winners are told by place)
                if self.team.is_playing() && self.has_class {
                    let won = if self.mode == Mode::Br {
                        self.scoreboard
                            .iter()
                            .any(|r| r.id == self.my_id && r.place == 1)
                    } else {
                        winner == Some(self.team)
                    };
                    self.progress.finish(won, now);
                }
                self.match_end = Some((text, winner, now));
                self.queue_final_killcam(now);
            }
            S2C::RoundEnd { winner, text } => {
                self.queue_final_killcam(now);
                let c = match winner {
                    Some(t) if t == self.team => crate::ui::GOOD,
                    Some(_) => crate::ui::BAD,
                    None => crate::ui::TEXT,
                };
                self.center_msg(text, 5.0, c);
            }
            S2C::BombEvent { text } => {
                self.center_msg(text, 2.5, crate::ui::ACCENT);
                if let Some(a) = audio {
                    a.play(Sfx::Bomb, 0.6);
                }
            }
            S2C::RconReply(text) => {
                for l in text.lines() {
                    self.push_chat(format!("[rcon] {l}"), crate::ui::ACCENT);
                }
            }
            S2C::Ping { ms, up_loss } => {
                self.net.send_unreliable(C2S::Pong(ms));
                self.netq.up_loss(now, up_loss);
            }
            S2C::Settings(gs) => self.gs = gs,
            S2C::Tuning(mut t) => {
                t.finalize();
                if (self.tuning.movement != t.movement || self.tuning.weapons != t.weapons)
                    && self.have_clock
                {
                    self.push_chat(
                        toon_shared::lang::t(
                            "Сервер оновив налаштування руху/зброї",
                            "The server changed movement/weapon settings",
                        )
                        .into(),
                        crate::ui::MUTED,
                    );
                }
                self.tuning = *t;
            }
        }
    }

    pub fn send_chat(&mut self, text: String, team_only: bool) {
        let t = text.trim().to_string();
        if t.is_empty() {
            return;
        }
        if let Some(rest) = t.strip_prefix("/rcon") {
            let rest = rest.trim();
            if let Some((pass, then)) = split_login(rest) {
                self.rcon_pass = pass;
                self.push_chat(
                    toon_shared::lang::t(
                        "[rcon] пароль збережено — тепер: /rcon <команда>",
                        "[rcon] password saved — now: /rcon <command>",
                    )
                    .into(),
                    crate::ui::ACCENT,
                );
                // (the commands after it on the same line go now, logged in)
                if let Some(cmd) = then {
                    self.send_chat(format!("/rcon {cmd}"), team_only);
                }
            } else if self.rcon_pass.is_empty() {
                self.push_chat(
                    toon_shared::lang::t(
                        "[rcon] спершу: /rcon login <пароль>",
                        "[rcon] first: /rcon login <password>",
                    )
                    .into(),
                    crate::ui::BAD,
                );
            } else {
                let cmd = if rest.is_empty() {
                    "help".to_string()
                } else {
                    rest.to_string()
                };
                self.rcon_seq += 1;
                let proof = rcon_proof(&self.rcon_pass, self.rcon_nonce, self.rcon_seq, &cmd);
                self.net.send(C2S::Rcon {
                    seq: self.rcon_seq,
                    proof,
                    cmd,
                });
            }
            return;
        }
        self.net.send(C2S::Chat { text: t, team_only });
    }

    pub fn join_team(&mut self, t: Option<Team>) {
        self.net.send(C2S::JoinTeam(t));
        self.overlay = if t == Some(Team::Spectator) || matches!(self.mode, Mode::Br | Mode::Gun) {
            Overlay::None
        } else {
            Overlay::Class
        };
    }

    /// A kill in our progress: experience, medals, records.
    fn count_kill(
        &mut self,
        (killer, victim): (Option<u8>, u8),
        (killer_name, victim_name): (&str, &str),
        (cause, headshot, dist): (Cause, bool, f32),
        enemy: bool,
        now: f64,
    ) {
        if self.state != MatchState::Playing {
            return;
        }
        let me = Some(self.my_id);
        let boss = self.mode == Mode::Siege
            && crate::soldier::skin_of(victim) == toon_shared::arcade::Foe::Boss.skin();
        self.progress.kill(&crate::progress::Kill {
            mine: killer == me && Some(victim) != me && enemy,
            me_by: (Some(victim) == me && killer.is_some() && killer != me).then_some(killer_name),
            victim: victim_name,
            first: self.scoreboard.iter().map(|r| r.kills as u32).sum::<u32>() <= 1,
            headshot,
            knife: cause == Cause::Knife,
            gun: matches!(cause, Cause::Weapon(_)),
            dist,
            boss,
            health: if self.alive {
                self.me.hp / MAX_HEALTH
            } else {
                0.0
            },
            now,
        });
        if Some(victim) == me {
            self.progress.died();
        }
    }

    fn on_mode_info(&mut self, info: ModeInfo, now: f64) {
        use crate::progress::Goal;
        match (&info, &self.mode_info) {
            (ModeInfo::Siege(s), was) => {
                let had = matches!(was, Some(ModeInfo::Siege(w)) if !w.offer.is_empty());
                if !had {
                    self.offered_at = now;
                }
                if self.team.is_playing() && s.fighting {
                    self.progress.siege(s.wave, s.score, now);
                }
            }
            (ModeInfo::Gun(g), _) => self.progress.goal(Goal::Ladder, g.level as u32 + 1, now),
            (ModeInfo::Dom(p), Some(ModeInfo::Dom(was))) => {
                // (ours now, and we stood on it)
                let me = self.body.pos;
                let taken = p.iter().zip(was).filter(|(p, w)| {
                    p.owner == Some(self.team)
                        && w.owner != p.owner
                        && Vec3::from_array(p.pos).distance(me)
                            < toon_shared::arcade::POINT_RADIUS + 1.0
                });
                let n = taken.count() as u32;
                if n > 0 && self.alive {
                    self.progress.goal(Goal::Points, n, now);
                }
            }
            _ => {}
        }
        self.mode_info = Some(info);
    }

    /// Keys 1 to 3 while the siege offers cards: the key was one of them (and takes a
    /// card, unless the offer has only just come up: it was meant for a gun then).
    pub(super) fn pick_card(&mut self) -> bool {
        use macroquad::prelude::{is_key_pressed, KeyCode};
        let Some(ModeInfo::Siege(s)) = &self.mode_info else {
            return false;
        };
        if s.offer.is_empty() || self.overlay != Overlay::None || !self.keys_free() {
            return false;
        }
        let keys = [KeyCode::Key1, KeyCode::Key2, KeyCode::Key3];
        let Some(k) = keys.iter().position(|k| is_key_pressed(*k)) else {
            return false;
        };
        if self.now - self.offered_at > 0.5 {
            self.net.send(C2S::PickCard(k as u8));
        }
        true
    }

    /// The profile's section on the network: what the bad one (`--net-*`) lost, by kind,
    /// how long reliable messages took, and what the game made of it.
    pub fn net_report(&self) -> String {
        use toon_shared::protocol::flags as f;
        let mut out = String::from("## Network\n\n");
        match &self.net.link {
            Some(l) => {
                let imp = crate::netclient::IMPAIR.get().copied().unwrap_or_default();
                out += &format!(
                    "Made bad on purpose, each way: {}.\n\n```\n",
                    imp.describe()
                );
                let keys = [(0u8, "sprint"), (1, "aim"), (3, "use"), (4, "wall kick")];
                debug_assert_eq!(1 << 3, f::USE);
                for line in l.report(&keys) {
                    out += &line;
                    out.push('\n');
                }
                out += "```\n\n";
            }
            None => out += "The network as it is (no `--net-*`).\n\n",
        }
        let (up, down, secs) = self.net.traffic();
        out += &format!(
            "- traffic: {:.1} kB/s down, {:.1} kB/s up\n",
            down as f64 / secs.max(1.0) / 1000.0,
            up as f64 / secs.max(1.0) / 1000.0
        );
        let (mean, max, n) = self.net.reliable_delay();
        out += &format!(
            "- reliable messages (shots, throws, the use key's actions…): {n} acknowledged, \
             {:.0} ms on average from sending to the acknowledgement, at most {:.0} ms\n",
            mean * 1000.0,
            max * 1000.0
        );
        for line in self.netstat.lines() {
            out += &format!("- {line}\n");
        }
        out
    }

    pub fn disconnect(&mut self) {
        self.net.disconnect();
    }
}

/// `/rcon login <password>; <commands…>`: the password (up to the first `;`) and the
/// commands after it, if any, to send once logged in. None: not a login.
pub fn split_login(rest: &str) -> Option<(String, Option<String>)> {
    let p = rest.trim().strip_prefix("login")?;
    if !(p.is_empty() || p.starts_with(char::is_whitespace) || p.starts_with(';')) {
        return None;
    }
    let (pass, then) = match p.split_once(';') {
        Some((a, b)) => (a, Some(b.trim())),
        None => (p, None),
    };
    Some((
        pass.trim().to_string(),
        then.filter(|t| !t.is_empty()).map(str::to_string),
    ))
}

/// The server's answer to a second game with our secret while it still hears the first
/// ("already playing"): not a refusal for good.
pub fn playing_elsewhere(why: &str) -> bool {
    why.contains("вже в грі") || why.contains("already playing")
}

#[cfg(test)]
mod tests {
    use super::split_login;

    #[test]
    fn a_login_can_come_first_on_a_line_of_commands() {
        assert_eq!(split_login("login test"), Some(("test".into(), None)));
        assert_eq!(
            split_login("login test; bots passive on; give gun awm"),
            Some(("test".into(), Some("bots passive on; give gun awm".into())))
        );
        assert_eq!(split_login("login test;"), Some(("test".into(), None)));
        assert_eq!(split_login("bots passive on"), None);
        assert_eq!(split_login("loginx"), None);
    }
}
