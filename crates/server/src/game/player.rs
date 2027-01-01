//! A player on the server: their state, gear and the history the hit checks rewind.

use super::*;

/// Wrong `/rcon` proofs before a connection gets no more tries.
pub(super) const RCON_TRIES: u32 = 5;

pub struct Player {
    pub id: u8,
    pub name: String,
    /// Language the server writes to this player in.
    pub lang: Lang,
    pub addr: Option<SocketAddr>,
    pub ip: String,
    pub bot: Option<Box<Bot>>,
    pub team: Team,
    pub alive: bool,
    pub hp: f32,
    pub body: Body,
    pub yaw: f32,
    pub pitch: f32,
    pub flags: u8,
    pub slot: u8,
    pub loadout: Loadout,
    pub has_loadout: bool,
    pub next_loadout: Option<Loadout>,
    pub weapons: [WState; 2],
    pub grenades: u8,
    pub smokes: u8,
    /// The killstreak vehicle this player is steering.
    pub driving: Option<u16>,
    pub shot_budget: f32,
    pub reload_end: Option<f64>,
    pub switch_end: f64,
    pub melee_ready: f64,
    pub last_damage: f64,
    pub last_shot: f64,
    /// When this player could last see each other player (by id): enemies they cannot
    /// see are left out of their snapshots (see `Game::update_visibility`).
    pub seen_at: [f64; MAX_PLAYERS],
    /// Last time an input had the sprint flag (weapon raise delay).
    pub last_sprint: f64,
    /// The weapon put away (`flags::HOLSTERED`): it may not shoot, it sprints quicker.
    pub holstered: bool,
    /// When it was last drawn again (it shoots `movement.draw_time` later).
    pub drawn_at: f64,
    /// How much quicker than the guns allow it may run now (the holster's sprint).
    pub sprint_bonus: f32,
    /// The fire mode chosen for each gun (`C2S::FireMode`; the rest fire as they first can).
    pub fire_modes: Vec<(WeaponId, toon_shared::weapons::FireMode)>,
    /// The last pull of the trigger shots came from, and how many it fired.
    pub pull: (u16, u8),
    /// A grenade held with its pin out, and since when (server time).
    pub cook: Option<(toon_shared::weapons::Nade, f64)>,
    /// Invulnerable until this time (spawn protection).
    pub protected_until: f64,
    /// Accuracy stats for this match.
    pub shots_fired: u32,
    pub shots_hit: u32,
    pub kills: u16,
    pub deaths: u16,
    pub assists: u16,
    pub score: i32,
    pub streak: u32,
    pub rewards: Vec<Killstreak>,
    pub attackers: Vec<(u8, f64)>,
    pub respawn_at: f64,
    pub life: u16,
    pub ping: f32,
    /// How the client's clock goes with ours: our time less theirs as their inputs come
    /// (`Game::clock_sample`).
    pub clock_off: Option<f64>,
    /// When we found a datagram from them missing (our time), the last second.
    pub missed: VecDeque<f64>,
    /// The share of their datagrams that went missing on the way here lately (0..1).
    pub up_loss: f32,
    /// How far in the past their client shows other players (s, `MAX_INTERP` at most).
    pub interp: f32,
    /// Pressed «Ready» (the match waits for everybody).
    pub ready: bool,
    /// Battle royale squad (0 = on your own).
    pub squad: u8,
    /// The squad chosen in the lobby (0 = none): kept from match to match.
    pub party: u8,
    /// Battle royale: went back to the lobby during a match (waits for the next one).
    pub lobby_wait: bool,
    /// The squad they came with from the main lobby (0 = none).
    pub party_tag: u64,
    /// Strangers may fill their squad's empty places (the main lobby's setting).
    pub squad_fill: bool,
    /// When they last pinged.
    pub last_ping: f64,
    /// Battle royale: knocked down (crawling, `hp` bleeds out) and who did it.
    pub downed: bool,
    pub downed_by: Option<u8>,
    /// Revive progress 0..1 (on the one being revived).
    pub revive: f32,
    /// When the pick-up going on began (to tell if it was under fire).
    pub revive_since: f64,
    /// The map marker this player shares with the squad.
    pub marker: Option<[f32; 2]>,
    /// The death box they look into.
    pub open_box: Option<u16>,
    /// What they hold the use key on (`interact`: a revive, the bomb), from `HoldStart`
    /// until it is done, cancelled, or broken off (moved away, shot, hurt).
    pub hold: Option<toon_shared::interact::Target>,
    /// Out of the battle royale: whom they watch (or a free camera), and who got them.
    pub spectating: Option<u8>,
    pub spec_free: bool,
    pub killed_by: Option<u8>,
    /// How far the one who knocked them down was (for the kill feed).
    pub downed_dist: u16,
    /// This battle royale round: damage dealt, longest kill, place once out, when out.
    pub br_dmg: f32,
    pub br_longest: f32,
    pub br_place: u16,
    pub br_out_at: f64,
    pub last_seq: u32,
    /// The newest snapshot the client says it has put together (its tick; 0: none): the
    /// next ones are told against it if the connection still keeps it (`delta::Sender`).
    pub snap_ack: u32,
    /// What may be moved besides the time between inputs (m): where the server put
    /// them, the client may not be yet (`MOVE_GRACE_SECS`; going over a second).
    pub move_grace: f32,
    /// The client's clock on its last input (`InputState::at`; `None`: none yet on this
    /// connection) and ours then.
    pub move_at: Option<(f64, f64)>,
    /// How far the client's stamps have run ahead of our clock (s, `MOVE_AHEAD_MAX` at
    /// most; behind by `MOVE_BEHIND_MAX` at most).
    pub move_ahead: f32,
    /// How far they have gone beyond the time between inputs, not yet paid back (m,
    /// `MOVE_OVER_MAX` at most).
    pub move_over: f32,
    /// Corrections sent to this player, by why (`fix::*`).
    pub fixes: [u32; fix::COUNT],
    /// The last correction's number (`S2C::Correction::n`): until the client says it
    /// has it, its positions are from before it.
    pub fix_n: u16,
    /// How far they have moved, all lives (m).
    pub moved: f32,
    pub history: VecDeque<HistEntry>,
    pub rcon: bool,
    pub rcon_fails: u32,
    /// This connection's number for admin command proofs, and the last command's count.
    pub nonce: u64,
    pub rcon_seq: u32,
    /// What this installation's records are kept under: "@" and the start of the
    /// SHA-256 of its secret (`identity`), empty for none. The secret itself is never kept.
    pub ident: String,
    /// Their connection dropped: their place is kept until then (`Game::drop_player`).
    pub away_until: Option<f64>,
    pub progress: f32,
    pub joined_at: f64,
    pub chat_budget: f32,
    /// The things on the ground this player's client knows of.
    pub lying: std::collections::HashMap<u16, EntSnap>,
    /// The height of the last place they stood on, and the highest point of the fall
    /// they are in (None: not falling, or it does not count — a parachute, a car).
    pub support_y: f32,
    /// Been by a wall since the feet left the ground (kicks off walls lift further).
    pub by_wall: bool,
    pub fall_top: Option<f32>,
    pub(super) fall_life: u16,
    /// Kicks off walls since the feet left the ground, and whether the last input said
    /// it had just kicked (a kick stops a fall: it counts from there).
    pub(super) kicks: u8,
    pub(super) kicking: bool,
    /// Backpack actions left (refills; nobody needs to drop things a hundred times a second).
    pub item_budget: f32,
    /// Use-key presses (`interact`) it may still make now.
    pub use_budget: f32,
    /// Battle royale: still riding the plane.
    pub in_plane: bool,
    /// Battle royale: everything carried besides the guns.
    pub inv: toon_shared::inventory::Inventory,
    /// Battle royale: each slot's reserve as last matched with the inventory (a reload
    /// takes rounds out of the reserve, and so out of the inventory).
    pub ammo_seen: [u16; 2],
    /// Battle royale: the slots that hold no gun yet, one bit each (the next gun picked up
    /// goes in one of them).
    pub empty: u8,
    /// Battle royale character.
    pub skin: u8,
    /// Battle royale: what the variable scope on each gun magnifies (0 = its weakest).
    pub scope_zoom: [f32; 2],
    /// Kills in a quick run (each within `MULTI_KILL_WINDOW` of the last) and when the
    /// last one was.
    pub multi: u8,
    /// What this match counts for the awards at its end.
    pub ms: MatchStats,
    pub multi_at: f64,
    /// The arcade modes: cards, boosts, the ladder.
    pub arcade: crate::arcade::Arcade,
}

impl Player {
    /// The character they are seen as (`skins`): their own where there are no teams; in a
    /// siege the people's, and what kind of attacker each is; else their team's.
    pub fn look(&self, mode: Mode, sides: toon_shared::skins::Sides) -> u8 {
        match mode {
            Mode::Siege => match self.arcade.foe {
                Some(f) => f.skin(),
                None if self.team == Team::Allies && !self.is_bot() => self.skin,
                None => 0,
            },
            m if m.solo() => self.skin,
            _ => toon_shared::skins::side_skin(self.team, sides),
        }
    }

    /// Which hitboxes they have: those of the character everybody sees.
    pub fn build(&self, mode: Mode, sides: toon_shared::skins::Sides) -> toon_shared::ray::Build {
        toon_shared::ray::Build::of(self.look(mode, sides))
    }

    /// How many rounds the gun in hand holds (an extended magazine holds more).
    pub fn mag_cap(&self, base: u16) -> u16 {
        toon_shared::inventory::mag_size(
            base,
            self.inv
                .has_mod(self.slot as usize, toon_shared::inventory::MOD_EXTMAG),
        )
    }

    /// Battle royale: what is on the gun in hand, for the killcam.
    pub fn gear(&self) -> Gear {
        use toon_shared::inventory::{sight_fits, sight_zoom_range};
        let k = self.slot as usize & 1;
        if self.is_empty(k) {
            return Default::default();
        }
        let id = self.weapons[k].id;
        let sight = Some(self.inv.sights[k])
            .filter(|&l| sight_fits(l, id))
            .unwrap_or(0);
        let (lo, hi) = sight_zoom_range(sight);
        let zoom = if sight >= 2 {
            self.scope_zoom[k].clamp(lo, hi)
        } else {
            0.0
        };
        Gear {
            sight,
            mods: self.inv.mods[k],
            zoom,
        }
    }

    /// The gun in hand has a suppressor on.
    pub fn suppressed(&self) -> bool {
        self.inv
            .has_mod(self.slot as usize, toon_shared::inventory::MOD_SUPPRESSOR)
    }

    /// Battle royale: slot `k` holds no gun.
    pub fn is_empty(&self, k: usize) -> bool {
        self.empty & (1 << k) != 0
    }

    /// Battle royale: every gun's reserve is the inventory's ammo of its calibre.
    pub fn br_refresh_reserve(&mut self) {
        let empty = self.empty;
        for (k, w) in self.weapons.iter_mut().enumerate() {
            if empty & (1 << k) != 0 {
                w.reserve = 0;
            } else {
                w.reserve = self.inv.ammo(toon_shared::inventory::AmmoType::of(w.id));
            }
            self.ammo_seen[k] = w.reserve;
        }
    }

    /// Battle royale: rounds a reload moved from a reserve into a magazine leave the
    /// inventory too.
    pub fn br_sync_ammo(&mut self) {
        for k in 0..2 {
            let w = self.weapons[k];
            if self.is_empty(k) {
                continue;
            }
            let used = self.ammo_seen[k].saturating_sub(w.reserve);
            if used > 0 {
                let t = toon_shared::inventory::AmmoType::of(w.id);
                self.inv.ammo[t.index()] = self.inv.ammo[t.index()].saturating_sub(used);
            }
        }
        self.br_refresh_reserve();
    }

    /// A new connection (a game come back, maybe a new process): everything that belongs
    /// to the connection starts again as for anyone coming in (input numbers, the clock,
    /// ping and interpolation, loss, administration); what the player has in the game
    /// stays.
    pub fn new_connection(&mut self, addr: SocketAddr) {
        let fresh = Player::new(self.id, String::new(), Some(addr), 0.0);
        self.addr = Some(addr);
        self.last_seq = fresh.last_seq;
        self.fix_n = fresh.fix_n;
        self.ping = fresh.ping;
        self.interp = fresh.interp;
        self.up_loss = fresh.up_loss;
        self.clock_off = fresh.clock_off;
        self.move_at = fresh.move_at;
        self.move_ahead = fresh.move_ahead;
        self.missed = fresh.missed;
        self.lying = fresh.lying;
        self.rcon = fresh.rcon;
        self.rcon_fails = fresh.rcon_fails;
        self.rcon_seq = fresh.rcon_seq;
        self.nonce = fresh.nonce;
        self.arcade.told = None;
    }

    pub fn new(id: u8, name: String, addr: Option<SocketAddr>, now: f64) -> Player {
        let l = DEFAULT_CLASSES[0].1;
        let nonce = crate::secure::number();
        Player {
            id,
            name,
            lang: Lang::Uk,
            ip: addr
                .map(|a| a.ip().to_canonical().to_string())
                .unwrap_or_else(|| "bot".into()),
            addr,
            bot: None,
            team: Team::Spectator,
            alive: false,
            hp: MAX_HEALTH,
            body: Body::default(),
            yaw: 0.0,
            pitch: 0.0,
            flags: 0,
            slot: 0,
            loadout: l,
            has_loadout: false,
            next_loadout: None,
            weapons: [
                WState {
                    id: l.primary,
                    mag: 0,
                    reserve: 0,
                },
                WState {
                    id: l.secondary,
                    mag: 0,
                    reserve: 0,
                },
            ],
            grenades: 0,
            smokes: 0,
            driving: None,
            shot_budget: 1.0,
            reload_end: None,
            switch_end: 0.0,
            melee_ready: 0.0,
            last_damage: -100.0,
            last_shot: -100.0,
            seen_at: [f64::NEG_INFINITY; MAX_PLAYERS],
            last_sprint: -100.0,
            holstered: false,
            drawn_at: -100.0,
            sprint_bonus: 1.0,
            cook: None,
            fire_modes: Vec::new(),
            pull: (0, 0),
            protected_until: 0.0,
            shots_fired: 0,
            shots_hit: 0,
            kills: 0,
            deaths: 0,
            assists: 0,
            score: 0,
            streak: 0,
            rewards: Vec::new(),
            attackers: Vec::new(),
            respawn_at: 0.0,
            life: 0,
            ping: 0.05,
            up_loss: 0.0,
            clock_off: None,
            missed: Default::default(),
            interp: INTERP_DELAY,
            ready: false,
            party: 0,
            lobby_wait: false,
            party_tag: 0,
            squad_fill: true,
            last_ping: f64::NEG_INFINITY,
            squad: 0,
            downed: false,
            downed_by: None,
            revive: 0.0,
            revive_since: 0.0,
            marker: None,
            open_box: None,
            hold: None,
            spectating: None,
            spec_free: false,
            killed_by: None,
            downed_dist: 0,
            br_dmg: 0.0,
            br_longest: 0.0,
            br_place: 0,
            br_out_at: 0.0,
            last_seq: 0,
            snap_ack: 0,
            move_grace: 2.0,
            move_at: None,
            move_ahead: 0.0,
            move_over: 0.0,
            fixes: Default::default(),
            moved: 0.0,
            fix_n: 0,
            history: VecDeque::new(),
            rcon: false,
            // (no secure number: `/rcon` stays shut on this connection)
            rcon_fails: if nonce.is_none() { RCON_TRIES } else { 0 },
            arcade: Default::default(),
            nonce: nonce.unwrap_or(0),
            rcon_seq: 0,
            ident: String::new(),
            away_until: None,
            progress: 0.0,
            joined_at: now,
            chat_budget: CHAT_BUDGET_MAX,
            lying: Default::default(),
            support_y: f32::MAX,
            by_wall: false,
            fall_top: None,
            kicks: 0,
            kicking: false,
            fall_life: 0,
            item_budget: ITEM_BUDGET_MAX,
            use_budget: USE_BUDGET_MAX,
            in_plane: false,
            inv: Default::default(),
            ammo_seen: [0; 2],
            empty: 0,
            scope_zoom: [0.0; 2],
            multi: 0,
            multi_at: f64::MIN,
            ms: MatchStats::default(),
            skin: 0,
        }
    }
    pub fn is_bot(&self) -> bool {
        self.bot.is_some()
    }
    pub fn eye(&self) -> Vec3 {
        self.body.pos + vec3(0.0, self.body.stance.eye(), 0.0)
    }
    /// Where the player reaches from (`interact`).
    pub fn reacher(&self) -> toon_shared::interact::Reacher {
        toon_shared::interact::Reacher {
            feet: self.body.pos,
            eye: self.eye(),
            look: toon_shared::look_dir(self.yaw, self.pitch),
        }
    }
    pub fn chest(&self) -> Vec3 {
        self.body.pos + vec3(0.0, self.body.stance.height() * 0.62, 0.0)
    }
    pub fn weapon(&self) -> &WState {
        &self.weapons[self.slot as usize & 1]
    }
    pub fn weapon_mut(&mut self) -> &mut WState {
        &mut self.weapons[self.slot as usize & 1]
    }
    /// How far back the world was as this player's client showed it when they did
    /// something (`max` at most, the server's `max_rewind`): the whole ping — the client
    /// shows the world as it was when the snapshot left (half a ping ago), and what it does
    /// reaches us half a ping later — plus how far behind the newest snapshot it shows
    /// other players. A bot sees the world as it is now.
    pub fn rewind(&self, max: f32) -> f64 {
        if self.is_bot() {
            0.0
        } else {
            (self.ping + self.interp).clamp(0.0, max) as f64
        }
    }

    /// Position/yaw/stance at a past time (lag compensation).
    pub fn rewound(&self, t: f64) -> (Vec3, f32, Stance) {
        let h = &self.history;
        if h.is_empty() {
            return (self.body.pos, self.yaw, self.body.stance);
        }
        // after the newest entry: on the way to where they are now (the next entry's,
        // a tick on)
        let last = *h.back().unwrap();
        if t >= last.t {
            let k = ((t - last.t) / TICK_DT as f64).clamp(0.0, 1.0) as f32;
            return (
                last.pos.lerp(self.body.pos, k),
                if k < 0.5 { last.yaw } else { self.yaw },
                if k < 0.5 {
                    last.stance
                } else {
                    self.body.stance
                },
            );
        }
        for i in (0..h.len()).rev() {
            if h[i].t <= t {
                let a = h[i];
                let b = if i + 1 < h.len() {
                    h[i + 1]
                } else {
                    return (a.pos, a.yaw, a.stance);
                };
                let k = ((t - a.t) / (b.t - a.t).max(1e-6)) as f32;
                return (
                    a.pos.lerp(b.pos, k),
                    a.yaw,
                    if k < 0.5 { a.stance } else { b.stance },
                );
            }
        }
        let a = h.front().unwrap();
        (a.pos, a.yaw, a.stance)
    }
}

impl Player {
    /// The fastest this player may move now (m/s): a gliding parachute outruns any
    /// sprint; `sprint` is the tuning's fastest sprint.
    pub fn move_speed(&self, sprint: f32) -> f32 {
        if self.body.chute != toon_shared::physics::Chute::None {
            toon_shared::physics::FREEFALL_GLIDE * 1.3
        } else {
            sprint * self.sprint_bonus * 1.2
        }
    }

    /// The mode the player chose for `w` (Auto if none).
    pub fn fire_mode(&self, w: WeaponId) -> toon_shared::weapons::FireMode {
        self.fire_modes
            .iter()
            .find(|(k, _)| *k == w)
            .map(|(_, m)| *m)
            .unwrap_or_default()
    }

    /// What may be moved where the server put a player (m, `move_grace`).
    pub fn move_grace_full(&self, sprint: f32) -> f32 {
        self.move_speed(sprint) * MOVE_GRACE_SECS
    }

    /// An input stamped `at` on the client's clock came at `now` on ours: the time it
    /// may have moved for since the last one (s). The client's clock gives it, as long as
    /// its stamps keep with ours.
    pub fn move_time(&mut self, at: f64, now: f64) -> f32 {
        if !at.is_finite() {
            return 0.0;
        }
        let Some((last_at, last_now)) = self.move_at.replace((at, now)) else {
            return 0.0;
        };
        let theirs = ((at - last_at) as f32).clamp(0.0, MOVE_GAP_MAX);
        let ours = (now - last_now).max(0.0) as f32;
        let ahead = (self.move_ahead - ours).max(-MOVE_BEHIND_MAX) + theirs;
        let over = (ahead - MOVE_AHEAD_MAX).max(0.0);
        self.move_ahead = ahead - over;
        theirs - over
    }

    /// What this player's records are kept under: the installation's number, or the name
    /// for those without one.
    pub fn stats_key(&self) -> String {
        if self.ident.is_empty() {
            self.name.clone()
        } else {
            self.ident.clone()
        }
    }
}
