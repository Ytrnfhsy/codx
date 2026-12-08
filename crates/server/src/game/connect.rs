//! Players coming and going: names, admission, the welcome, leaving.

use super::*;
use toon_shared::protocol::fix;

impl Game {
    /// Who a real player is, from what their client gave: records are kept under the
    /// SHA-256 of its secret (`identity`); those kept under its old 64-bit number (`legacy`,
    /// from before secrets) move there the first time.
    pub fn set_identity(&mut self, id: u8, legacy: u64, secret: [u8; 16]) {
        let ident = identity(secret)
            .or_else(|| (legacy != 0).then(|| format!("#{legacy:016x}")))
            .unwrap_or_default();
        if let Some(p) = self.pm(id) {
            p.ident = ident.clone();
        }
        if legacy != 0 && ident.starts_with('@') {
            let old = format!("#{legacy:016x}");
            self.registry.rekey(&old, &ident);
            self.br_stats.rekey(&old, &ident);
        }
        // (the visit starts here: the identity is what it is kept under)
        if let Some(p) = self.p(id).filter(|p| !p.is_bot()) {
            let (k, name, ip) = (p.stats_key(), p.name.clone(), p.ip.clone());
            self.registry.join(&k, &name, &ip);
        }
    }
}

/// What records are kept under for a secret: "@" and the first 16 bytes of its SHA-256,
/// in hex (None: no secret). One way: nobody can get the secret back from it.
pub fn identity(secret: [u8; 16]) -> Option<String> {
    use sha2::{Digest, Sha256};
    if secret == [0; 16] {
        return None;
    }
    let h = Sha256::digest(secret);
    Some(format!(
        "@{}",
        h[..16]
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect::<String>()
    ))
}

impl Game {
    // ---------------------------------------------------------------- connections

    pub fn sanitize_name(&self, raw: &str, skip: Option<u8>) -> String {
        let mut name: String = raw
            .chars()
            .filter(|c| !c.is_control())
            .take(20)
            .collect::<String>()
            .trim()
            .to_string();
        if name.is_empty() {
            name = "Гравець".into();
        }
        let taken = |n: &str| {
            self.players
                .iter()
                .flatten()
                .any(|p| Some(p.id) != skip && p.name == n)
        };
        if !taken(&name) {
            return name;
        }
        for i in 2..100 {
            let n = format!("{name}({i})");
            if !taken(&n) {
                return n;
            }
        }
        name
    }

    /// Handles a `Hello` from a new address. Returns the player id or a reject reason.
    pub fn connect(
        &mut self,
        addr: SocketAddr,
        name: &str,
        password: &str,
        version: u16,
    ) -> Result<u8, String> {
        self.connect_as(addr, name, password, version, GAME_VERSION, Lang::Uk)
    }

    /// `connect` for a client of game version `game`.
    pub fn connect_as(
        &mut self,
        addr: SocketAddr,
        name: &str,
        password: &str,
        version: u16,
        game: &str,
        lang: Lang,
    ) -> Result<u8, String> {
        self.connect_squad(addr, name, password, version, game, lang, 0)
    }

    /// `connect_as` for one of a squad from the main lobby (`tag`, 0 = none): the places
    /// kept for its rest are theirs to take.
    #[allow(clippy::too_many_arguments)]
    pub fn connect_squad(
        &mut self,
        addr: SocketAddr,
        name: &str,
        password: &str,
        version: u16,
        game: &str,
        lang: Lang,
        tag: u64,
    ) -> Result<u8, String> {
        // a refusal is written in the newcomer's language
        let id = toon_shared::lang::with(lang, || {
            self.admit(addr, name, password, version, game, tag)
        })?;
        if let Some(p) = self.pm(id) {
            p.lang = lang;
        }
        self.welcome(id);
        Ok(id)
    }

    /// What every entry is checked for, a return too: the same protocol (and game, where
    /// the server asks for it), no ban, the password.
    fn entry_checks(
        &self,
        addr: SocketAddr,
        password: &str,
        version: u16,
        game: &str,
    ) -> Result<(), String> {
        if version != PROTOCOL_VERSION || (self.cfg.require_same_version && game != GAME_VERSION) {
            if crate::update::newer(game, GAME_VERSION) {
                return Err(tr!(
                    "{} На сервері v{GAME_VERSION}, у тебе v{game}: адміну треба оновити сервер (toon-server --update).",
                    "{} The server has v{GAME_VERSION}, you have v{game}: the admin needs to update the server (toon-server --update).",
                    pick(SERVER_OUTDATED)
                ));
            }
            return Err(tr!(
                "{} На сервері гра v{GAME_VERSION}, у тебе v{game}. Онови гру: кнопка «Оновити» справа вгорі в меню (або завантаж її з Releases на GitHub).",
                "{} The server has v{GAME_VERSION}, you have v{game}. Update the game: the Update button in the top right of the menu (or download it from GitHub Releases).",
                pick(OUTDATED)
            ));
        }
        let ip = addr.ip().to_canonical().to_string();
        if let Some(b) = self.bans.find(&ip) {
            return Err(tr!(
                "Тебе заблоковано на цьому сервері: {}",
                "You are banned from this server: {}",
                b.reason
            ));
        }
        if !self.cfg.password.is_empty() && password != self.cfg.password {
            return Err(t("Невірний пароль сервера", "Wrong server password").into());
        }
        Ok(())
    }

    fn admit(
        &mut self,
        addr: SocketAddr,
        name: &str,
        password: &str,
        version: u16,
        game: &str,
        tag: u64,
    ) -> Result<u8, String> {
        self.entry_checks(addr, password, version, game)?;
        let ip = addr.ip().to_canonical().to_string();
        if self.humans() + self.held_seats(tag) >= self.max_players() {
            return Err(t("Сервер заповнений", "The server is full").into());
        }
        // make room by removing a bot if needed
        if self.players.iter().flatten().count() >= self.max_players() {
            if let Some(bot) = self
                .players
                .iter()
                .flatten()
                .find(|p| p.is_bot())
                .map(|p| p.id)
            {
                self.remove_player(bot, None);
            }
        }
        let Some(slot) = self.players.iter().position(|p| p.is_none()) else {
            return Err(t("Сервер заповнений", "The server is full").into());
        };
        let id = slot as u8;
        let name = self.sanitize_name(name, None);
        self.players[slot] = Some(Player::new(id, name.clone(), Some(addr), self.time));
        self.logf(format!("+ {name} ({ip}) підключився як #{id}"));
        Ok(id)
    }

    /// First messages to a player who just got in, and the news for everyone.
    fn welcome(&mut self, id: u8) {
        let name = self.p(id).map(|p| p.name.clone()).unwrap_or_default();
        self.send(
            id,
            S2C::Welcome {
                id,
                server_name: self.cfg.name.clone(),
                motd: self.cfg.motd.clone(),
                map: self.map.id,
                mode: self.mode,
                settings: self.settings(),
                nonce: self.p(id).map_or(0, |p| p.nonce),
            },
        );
        self.send(id, S2C::Tuning(Box::new(self.tuning.clone())));
        if !self.world.doors.is_empty() {
            let doors = self.doors_msg();
            self.send(id, doors);
        }
        if !self.wreck.log.is_empty() {
            self.send(id, S2C::Blasts(self.wreck.log.clone()));
        }
        self.say(Dest::All, || S2C::Chat {
            from: String::new(),
            team: Team::Spectator,
            text: tr!("{name} приєднався до гри", "{name} joined the game"),
            team_only: false,
        });
    }

    /// A real player's connection dropped (they did not leave): their place is kept
    /// (`ReconnectConfig`) where there is one to keep: in a team mode they go off the field,
    /// their team and score kept; in a battle royale round they stand where they were. Else
    /// they are removed.
    pub fn drop_player(&mut self, id: u8) {
        let Some(p) = self.p(id) else { return };
        let hold = match self.mode {
            Mode::Br if self.br.running && p.alive => self.cfg.reconnect.br,
            Mode::Br => 0.0,
            Mode::Tdm | Mode::Sab => self.cfg.reconnect.team,
        };
        if p.is_bot() || p.ident.is_empty() || hold <= 0.0 || p.away_until.is_some() {
            self.remove_player(id, Some("втрачено з'єднання"));
            return;
        }
        let name = p.name.clone();
        if self.mode != Mode::Br {
            self.drop_bomb_if_carrier(id);
            if let Some(p) = self.pm(id) {
                p.alive = false;
                p.hold = None;
            }
        }
        let until = self.time + hold as f64;
        if let Some(p) = self.pm(id) {
            p.away_until = Some(until);
            p.addr = None;
            p.lying.clear();
        }
        self.logf(format!(
            "~ {name}: втрачено з'єднання, місце тримається {hold:.0} с"
        ));
        self.say(Dest::All, || S2C::Chat {
            from: String::new(),
            team: Team::Spectator,
            text: tr!(
                "{name} втратив зв'язок — чекаємо {hold:.0} с",
                "{name} lost the connection — waiting {hold:.0} s"
            ),
            team_only: false,
        });
    }

    /// The held player (a dropped connection, still within its time) whose records go
    /// under `ident`.
    pub fn held_for(&self, ident: &str) -> Option<u8> {
        self.players
            .iter()
            .flatten()
            .find(|p| p.away_until.is_some() && !ident.is_empty() && p.ident == ident)
            .map(|p| p.id)
    }

    /// A player with this identity who is here now, connected (not held).
    pub fn present_as(&self, ident: &str) -> Option<u8> {
        self.players
            .iter()
            .flatten()
            .find(|p| {
                !p.is_bot() && p.away_until.is_none() && !ident.is_empty() && p.ident == ident
            })
            .map(|p| p.id)
    }

    /// A held player comes back on a new connection, through the same checks as anyone
    /// coming in: they go on as they were (in a battle royale round where they stand, with
    /// what they carry; in a team mode back to their team and score, spawning as usual).
    pub fn reattach(
        &mut self,
        id: u8,
        addr: SocketAddr,
        password: &str,
        version: u16,
        game: &str,
        lang: Lang,
    ) -> Result<(), String> {
        toon_shared::lang::with(lang, || self.entry_checks(addr, password, version, game))?;
        let Some(p) = self.pm(id) else {
            return Err("gone".into());
        };
        p.away_until = None;
        p.lang = lang;
        p.new_connection(addr, random_u64());
        p.respawn_at = 0.0;
        let (name, team, alive) = (p.name.clone(), p.team, p.alive);
        let spawned = S2C::Spawned {
            pos: p.body.pos.to_array(),
            yaw: p.yaw,
            life: p.life,
            loadout: p.loadout,
        };
        self.logf(format!("+ {name} повернувся (#{id})"));
        self.welcome(id);
        self.send(id, S2C::TeamSet(team));
        if alive {
            self.send(id, spawned);
        }
        Ok(())
    }

    /// Held players whose time ran out leave for good (in a battle royale round: out).
    pub fn expire_held(&mut self) {
        let gone: Vec<u8> = self
            .players
            .iter()
            .flatten()
            .filter(|p| p.away_until.is_some_and(|t| self.time >= t))
            .map(|p| p.id)
            .collect();
        for id in gone {
            if let Some(p) = self.pm(id) {
                p.away_until = None;
            }
            self.remove_player(id, Some("не повернувся"));
        }
    }

    pub fn remove_player(&mut self, id: u8, reason: Option<&str>) {
        // leaving a battle royale round counts as being knocked out: the things stay in
        // a box, the place is recorded, whoever knocked them down gets the kill
        if self.mode == Mode::Br && self.br.running && self.p(id).is_some_and(|p| p.alive) {
            self.kill(id, None, Cause::World, false);
        }
        let Some(p) = self.players[id as usize].take() else {
            return;
        };
        self.party_forget(id);
        if self.sab.carrier == Some(id) {
            self.sab.carrier = None;
            self.sab.pos = p.body.pos;
            self.sab.dropped_since = self.time;
        }
        if !p.is_bot() {
            self.registry.leave(&p.stats_key());
            // (how their movement went: what an admin looks at after «it jerks»)
            let fixes: u32 = p.fixes.iter().sum();
            eprintln!(
                "[move] {}: moved {:.0} m, put back {fixes} times{}",
                p.name,
                p.moved,
                if fixes > 0 {
                    let by: Vec<String> = p
                        .fixes
                        .iter()
                        .enumerate()
                        .filter(|(_, n)| **n > 0)
                        .map(|(w, n)| format!("{} {n}", fix::name(w as u8)))
                        .collect();
                    format!(" ({})", by.join(", "))
                } else {
                    String::new()
                }
            );
            let text = match reason {
                Some(r) => format!("{} покинув гру ({r})", p.name),
                None => format!("{} покинув гру", p.name),
            };
            let name = p.name.clone();
            self.say(Dest::All, || S2C::Chat {
                from: String::new(),
                team: Team::Spectator,
                text: tr!("{name} покинув гру", "{name} left the game"),
                team_only: false,
            });
            self.logf(format!("- {text}"));
        }
    }
}
