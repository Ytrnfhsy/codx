//! Siege: the squad (people, with bots to fill it up) against waves of bots that get
//! better and more. Between waves everybody comes back, is healed and supplied, and picks
//! one card of three. Every fifth wave has a boss. A death in a wave costs one of the
//! squad's respawns; the siege is over when nobody is left and none remain.
//!
//! Only so many attackers are on the field at once (`SiegeConfig::foes`): a big wave takes
//! longer, not more of the computer.

use crate::game::{Dest, Game, Player, WState};
use toon_shared::arcade::{
    count, max_health, wave_size, Card, Foe, SiegeInfo, Twist, CLAW_DAMAGE, CLAW_EVERY, CLAW_REACH,
    CLAW_STRIKE,
};
use toon_shared::lang::t;
use toon_shared::protocol::S2C;
use toon_shared::rng::Rng;
use toon_shared::weapons::{Cause, Killstreak, Lethal, Loadout, Tactical, WeaponId};
use toon_shared::{tr, vec2, Team, Vec3};

/// A wave not beaten by then is left behind, at the price of a respawn (s).
const WAVE_TIME: f64 = 240.0;
/// The first break: only a card to pick.
const FIRST_BREAK: f64 = 15.0;
/// Once everybody has picked, the next wave comes in this many seconds at most.
const PICKED_BREAK: f64 = 6.0;
/// Seconds between attackers coming in.
/// The most attackers at once an admin may ask for (`set siegefoes`).
pub const FOES_TRIED: usize = 30;
const SPAWN_EVERY: f64 = 0.35;
/// With this many left, the squad sees where they are.
const LAST_ONES: usize = 3;
/// A helper bot is back this much later than a person would be (s).
const HELPER_BACK: f64 = 12.0;
pub const MAX_LIVES: u8 = 9;
/// People in one siege at most.
pub const SEATS: usize = 8;
/// A wave score everyone gets for beating it, times its number.
const SCORE_WAVE: i32 = 10;

#[derive(Default)]
pub struct Siege {
    /// The wave being fought, or in a break the next one (0: not begun).
    pub wave: u16,
    pub fighting: bool,
    /// Attackers yet to come in, the last first.
    pub queue: Vec<Foe>,
    pub twist: Twist,
    pub lives: u8,
    pub score: u32,
    pub killed: u32,
    next_spawn: f64,
    /// (Admin) the wave the next siege begins from, asked for before it began (0: the first).
    pub from: u16,
    /// (Admin) the next wave is to be all zombies.
    pub horde: bool,
    /// Blasts of cards and bombers waiting to go off: when, where, whose, how strong
    /// (they hurt, but break nothing: every one of them would cost each client a rebuild).
    pub bursts: Vec<(f64, Vec3, u8, f32)>,
}

const BURST_RADIUS: f32 = 4.5;

/// What makes up a wave, in the order it comes in (last first).
pub fn compose(wave: u16, people: usize, twist: Twist, rng: &mut Rng) -> Vec<Foe> {
    let n = wave_size(wave, people);
    let n = match twist {
        Twist::Swarm => (n * 3 / 2).min(60),
        Twist::Iron => (n / 3).max(3),
        Twist::Boss => n * 2 / 3,
        Twist::Zombies => (n * 5 / 4).min(60),
        _ => n,
    };
    let mut out: Vec<Foe> = (0..n)
        .map(|_| match twist {
            Twist::Rush => Foe::Runner,
            Twist::Iron => Foe::Heavy,
            Twist::Zombies => Foe::Zombie,
            Twist::Fireworks if rng.chance(0.7) => Foe::Bomber,
            Twist::Snipers if rng.chance(0.4) => Foe::Sniper,
            _ => {
                let r = rng.below(100);
                match r {
                    0..=14 if wave >= 2 => Foe::Runner,
                    15..=24 if wave >= 3 => Foe::Bomber,
                    25..=31 if wave >= 4 => Foe::Sniper,
                    32..=39 if wave >= 6 => Foe::Heavy,
                    40..=54 if wave >= 2 => Foe::Zombie,
                    55..=62 if wave >= 4 => Foe::Gunner,
                    _ => Foe::Grunt,
                }
            }
        })
        .collect();
    if twist == Twist::Boss {
        // (in the middle of its guard; two of them from the twentieth wave on)
        let at = out.len() / 2;
        for _ in 0..if wave >= 20 { 2 } else { 1 } {
            out.insert(at, Foe::Boss);
        }
    }
    out
}

/// What is odd about a wave: a boss every fifth, nothing in the first two, something in
/// about half of the rest.
pub fn twist_of(wave: u16, rng: &mut Rng) -> Twist {
    if wave > 0 && wave.is_multiple_of(5) {
        return Twist::Boss;
    }
    if wave < 3 || rng.chance(0.45) {
        return Twist::None;
    }
    let all = [
        Twist::Rush,
        Twist::Snipers,
        Twist::Fireworks,
        Twist::Swarm,
        Twist::Golden,
        Twist::Zombies,
        Twist::Iron,
    ];
    // (no knights before the squad has cards to face them with)
    let n = if wave < 6 { all.len() - 1 } else { all.len() };
    all[rng.below(n)]
}

/// Three different cards for this player, rarer ones less often; none they have enough of.
pub fn deal(deck: &[(Card, u8)], rng: &mut Rng) -> Vec<Card> {
    let mut from: Vec<Card> = Card::ALL
        .into_iter()
        .filter(|c| count(deck, *c) < c.most())
        .collect();
    let mut out = Vec::with_capacity(3);
    while out.len() < 3 && !from.is_empty() {
        let total: usize = from.iter().map(|c| c.rarity().weight()).sum();
        let mut r = rng.below(total);
        let k = from
            .iter()
            .position(|c| {
                let w = c.rarity().weight();
                if r < w {
                    true
                } else {
                    r -= w;
                    false
                }
            })
            .unwrap_or(0);
        out.push(from.remove(k));
    }
    out
}

fn guns(foe: Foe, wave: u16, rng: &mut Rng) -> Loadout {
    use WeaponId as W;
    let pick = |of: &[W], rng: &mut Rng| of[rng.below(of.len())];
    let primary = match foe {
        Foe::Grunt if wave < 4 => pick(&[W::Bizon, W::Mp7, W::Uar15], rng),
        Foe::Grunt => pick(&[W::Uar15, W::Ak12, W::Fort221, W::Bizon], rng),
        Foe::Runner => pick(&[W::Mp7, W::Vector], rng),
        Foe::Heavy => W::Pkm,
        Foe::Sniper => pick(&[W::Svd, W::Mk14], rng),
        Foe::Bomber => pick(&[W::Ksg, W::Bizon], rng),
        Foe::Boss => W::Negev,
        // (never in its hands: `Player::holstered`)
        Foe::Zombie => W::Bizon,
        Foe::Gunner => pick(&[W::Bizon, W::Uar15], rng),
    };
    Loadout {
        primary,
        secondary: W::Fort17,
        lethal: Lethal::Frag,
        tactical: Tactical::Smoke,
    }
}

impl Player {
    /// What the cards make of them.
    fn deck_boost(&mut self) {
        let d = &self.arcade.deck;
        self.arcade.boost.max_hp = max_health(d);
        self.arcade.boost.dealt = 1.0 + 0.15 * count(d, Card::Firepower) as f32;
        self.arcade.boost.taken = 0.88f32.powi(count(d, Card::Plating) as i32);
    }
}

impl Game {
    /// The most attackers there may be on the field at once.
    fn siege_most(&self) -> usize {
        self.siege_foes
            .unwrap_or_else(|| (self.cfg.siege.foes + 2 * self.people().saturating_sub(1)).min(20))
    }

    /// Attackers on the field at once: fewer in the first waves.
    pub(crate) fn siege_cap(&self) -> usize {
        if let Some(n) = self.siege_foes {
            return n;
        }
        let most = self.siege_most();
        if self.siege.wave == 0 {
            return most.min(4);
        }
        (4 + self.siege.wave as usize).min(most)
    }

    pub(crate) fn siege_foes_alive(&self) -> usize {
        self.players
            .iter()
            .flatten()
            .filter(|p| p.alive && p.team == Team::Axis)
            .count()
    }

    /// May this player come in now (they are down, on a side and have a class)?
    pub(crate) fn siege_can_spawn(&self, p: &Player) -> bool {
        let s = &self.siege;
        if p.team == Team::Axis {
            return s.fighting
                && !s.queue.is_empty()
                && self.time >= s.next_spawn
                && self.siege_foes_alive() < self.siege_cap();
        }
        let back = if p.is_bot() {
            // (a helper comes back on its own, only not at once)
            self.time >= p.respawn_at + HELPER_BACK
        } else {
            s.lives > 0
        };
        !s.fighting || p.arcade.wave != s.wave || back
    }

    /// Readies somebody coming in: an attacker gets the next part of the wave, a person's
    /// return costs a respawn.
    pub(crate) fn siege_enter(&mut self, id: u8) {
        let (wave, fighting) = (self.siege.wave, self.siege.fighting);
        let Some(p) = self.p(id) else { return };
        let (team, bot, back) = (p.team, p.is_bot(), p.arcade.wave == wave);
        if team == Team::Axis {
            let foe = if fighting {
                // (all there before the client's 5 s of warming up are over)
                let every = if self.bots_parade { 0.1 } else { SPAWN_EVERY };
                self.siege.next_spawn = self.time + every;
                self.siege.queue.pop()
            } else {
                None
            };
            let l = guns(foe.unwrap_or(Foe::Grunt), wave, &mut self.rng);
            let people = self.people().max(1);
            let w = wave as f32;
            let Some(p) = self.pm(id) else { return };
            p.arcade.foe = foe;
            p.arcade.claw = None;
            p.holstered = foe == Some(Foe::Zombie);
            if let Some(foe) = foe {
                p.next_loadout = Some(l);
                let mut hp = foe.health() * (0.6 + 0.05 * w).min(2.5);
                if foe == Foe::Boss {
                    hp *= 1.0 + 0.35 * (people - 1) as f32;
                }
                p.arcade.boost = crate::arcade::Boost {
                    max_hp: hp,
                    dealt: (0.3 + 0.045 * w).min(1.3),
                    taken: 1.0,
                    pace: foe.pace(),
                };
                if let Some(b) = p.bot.as_mut() {
                    b.role = if foe == Foe::Sniper {
                        crate::bots::Role::Sniper
                    } else {
                        crate::bots::Role::Rusher
                    };
                }
            }
            return;
        }
        if fighting && back && !bot {
            self.siege.lives = self.siege.lives.saturating_sub(1);
        }
        let Some(p) = self.pm(id) else { return };
        p.arcade.wave = wave;
        if bot {
            // (helpers keep up a little with the waves)
            p.arcade.boost.max_hp = 100.0 + 8.0 * wave as f32;
            p.arcade.boost.dealt = (0.6 + 0.02 * wave as f32).min(1.2);
        } else {
            p.deck_boost();
        }
    }

    pub(crate) fn siege_start(&mut self) {
        let people = self.people() as u8;
        let from = self.siege.from;
        self.siege = Siege {
            wave: from.max(1),
            horde: self.siege.horde,
            lives: (self.cfg.siege.lives + people.saturating_sub(1)).min(MAX_LIVES),
            ..Default::default()
        };
        self.round_end = self.time + if from > 0 { 1.0 } else { FIRST_BREAK };
        self.deal_cards();
        self.center_all(
            || t("ОБЛОГА! Обери першу картку", "SIEGE! Pick your first card").into(),
            3.0,
        );
    }

    /// (Admin) on to wave `n` at once.
    pub(crate) fn siege_jump(&mut self, n: u16) {
        if self.siege.fighting {
            self.end_wave(true);
        }
        self.siege.wave = n;
        self.round_end = self.time + 1.0;
    }

    fn deal_cards(&mut self) {
        let wave = self.siege.wave;
        for id in self.ids() {
            let Some(p) = self.p(id).filter(|p| !p.is_bot() && p.team == Team::Allies) else {
                continue;
            };
            // somebody who came late catches up: a card for every two waves missed
            let mut deck = p.arcade.deck.clone();
            let have: usize = deck.iter().map(|c| c.1 as usize).sum();
            for _ in have..(wave as usize / 2).saturating_sub(1) {
                let kept = deal(&deck, &mut self.rng)
                    .into_iter()
                    .find(|c| !c.instant());
                if let Some(c) = kept {
                    add(&mut deck, c);
                }
            }
            let offer = deal(&deck, &mut self.rng);
            if let Some(p) = self.pm(id) {
                p.arcade.deck = deck;
                p.arcade.offer = offer;
                p.deck_boost();
            }
        }
    }

    /// A player takes a card of their offer.
    pub fn pick_card(&mut self, id: u8, k: u8) {
        if self.mode != toon_shared::Mode::Siege {
            return;
        }
        let Some(p) = self.pm(id) else { return };
        let Some(&card) = p.arcade.offer.get(k as usize) else {
            return;
        };
        p.arcade.offer.clear();
        match card {
            Card::Reinforcement => self.siege.lives = (self.siege.lives + 1).min(MAX_LIVES),
            Card::Arsenal => self.siege_streak(id),
            _ => {
                let before = p.arcade.boost.max_hp;
                add(&mut p.arcade.deck, card);
                p.deck_boost();
                if p.alive {
                    p.hp += p.arcade.boost.max_hp - before;
                }
            }
        }
    }

    /// A random killstreak in a player's hands.
    fn siege_streak(&mut self, id: u8) {
        let all = [
            Killstreak::Airstrike,
            Killstreak::Artillery,
            Killstreak::Helicopter,
            Killstreak::Fpv,
            Killstreak::Bomber,
            Killstreak::Nrk,
        ];
        let k = all[self.rng.below(all.len())];
        let Some(p) = self.pm(id) else { return };
        if !p.rewards.contains(&k) {
            p.rewards.push(k);
        }
        self.send(id, S2C::StreakReady(k));
    }

    pub(crate) fn update_siege(&mut self) {
        self.siege_bursts();
        self.siege_claws();
        if !self.siege.fighting {
            let picked = self
                .players
                .iter()
                .flatten()
                .all(|p| p.is_bot() || p.team != Team::Allies || p.arcade.offer.is_empty());
            if picked {
                self.round_end = self.round_end.min(self.time + PICKED_BREAK);
            }
            if self.time >= self.round_end {
                self.begin_wave();
            }
            return;
        }
        // nobody of the people left, and nothing to come back with
        let standing =
            self.players.iter().flatten().any(|p| {
                !p.is_bot() && p.team == Team::Allies && (p.alive || self.can_spawn(p.id))
            });
        if !standing {
            self.siege_over();
            return;
        }
        let left = self.siege.queue.len() + self.siege_foes_alive();
        if left == 0 {
            self.end_wave(true);
            return;
        }
        if left <= LAST_ONES {
            self.uav_until[Team::Allies.index()] = self.time + 1.0;
        }
        if self.time >= self.round_end {
            self.end_wave(false);
        }
    }

    fn begin_wave(&mut self) {
        // (whoever has not picked gets the first of the three)
        for id in self.ids() {
            if self.p(id).is_some_and(|p| !p.arcade.offer.is_empty()) {
                self.pick_card(id, 0);
            }
        }
        let wave = self.siege.wave;
        let twist = if std::mem::take(&mut self.siege.horde) {
            Twist::Zombies
        } else {
            twist_of(wave, &mut self.rng)
        };
        let people = self.people().max(1);
        let mut queue = compose(wave, people, twist, &mut self.rng);
        if let (Some(n), Some(&foe)) = (self.siege_foes, queue.first()) {
            // (enough of them to keep that many on the field for a while)
            queue.resize(queue.len().max(n * 3), foe);
        }
        self.siege.queue = queue;
        self.siege.twist = twist;
        self.siege.fighting = true;
        self.siege.next_spawn = self.time;
        self.scores = [wave as i32, 0];
        self.round_end = self.time + WAVE_TIME;
        for p in self.players.iter_mut().flatten() {
            if p.alive && p.team == Team::Allies {
                p.arcade.wave = wave;
                let more = count(&p.arcade.deck, Card::Grenadier);
                p.grenades = p.grenades.max(p.loadout.grenades()) + more;
            }
            if p.team == Team::Axis {
                p.respawn_at = 0.0;
            }
        }
        self.center_all(
            || {
                let odd = twist.name();
                if odd.is_empty() {
                    tr!("ХВИЛЯ {wave}", "WAVE {wave}")
                } else {
                    tr!("ХВИЛЯ {wave} — {odd}", "WAVE {wave} — {odd}")
                }
            },
            3.0,
        );
    }

    /// The wave is beaten, or (its time up) left behind.
    fn end_wave(&mut self, beaten: bool) {
        let wave = self.siege.wave;
        let boss = self.siege.twist == Twist::Boss;
        let now = self.time;
        self.siege.fighting = false;
        self.siege.queue.clear();
        for id in self.ids() {
            let Some(p) = self.pm(id) else { continue };
            if p.team == Team::Axis {
                p.alive = false;
                p.arcade.foe = None;
                continue;
            }
            // back on their feet at once, healed and with full pockets
            p.respawn_at = now - 3.0;
            if beaten {
                p.score += SCORE_WAVE * wave as i32;
            }
            if self.p(id).is_some_and(|p| p.alive) {
                self.siege_supply(id);
            }
            if beaten && boss && self.p(id).is_some_and(|p| !p.is_bot()) {
                self.siege_streak(id);
            }
        }
        if beaten {
            self.siege.score += SCORE_WAVE as u32 * wave as u32;
            if boss {
                self.siege.lives = (self.siege.lives + 1).min(MAX_LIVES);
            }
        } else {
            self.siege.lives = self.siege.lives.saturating_sub(1);
        }
        self.siege.wave += 1;
        self.siege.twist = Twist::None;
        self.round_end = self.time + self.cfg.siege.break_time as f64;
        self.deal_cards();
        self.center_all(
            || match (beaten, boss) {
                (true, true) => t(
                    "БОСА ПЕРЕМОЖЕНО! +1 відродження і кілстрік кожному",
                    "THE BOSS IS DOWN! +1 respawn and a killstreak for everyone",
                )
                .into(),
                (true, false) => tr!("Хвилю {wave} відбито!", "Wave {wave} beaten!"),
                _ => t(
                    "Час вийшов: ворог відступив, -1 відродження",
                    "Time is up: the enemy fell back, -1 respawn",
                )
                .into(),
            },
            3.0,
        );
    }

    /// Full health, magazines and pockets.
    fn siege_supply(&mut self, id: u8) {
        let tuning = &self.tuning;
        let Some(p) = self.players[id as usize].as_mut() else {
            return;
        };
        p.hp = p.arcade.boost.max_hp;
        for w in p.weapons.iter_mut() {
            let d = tuning.weapon(w.id);
            *w = WState {
                id: w.id,
                mag: w.mag.max(d.mag),
                reserve: w.reserve.max(d.reserve),
            };
        }
        p.reload_end = None;
        p.grenades = p.grenades.max(p.loadout.grenades());
        p.smokes = p.smokes.max(p.loadout.tacticals());
    }

    pub(crate) fn siege_kill(&mut self, victim: u8, killer: Option<u8>) {
        let time = self.time;
        let Some(v) = self.p(victim).filter(|v| v.team == Team::Axis) else {
            return;
        };
        let foe = v.arcade.foe.unwrap_or(Foe::Grunt);
        let at = v.body.pos + Vec3::Y;
        if let Some(v) = self.pm(victim) {
            // (the next one is on its way)
            v.respawn_at = time + 1.0;
        }
        self.siege.killed += 1;
        self.scores[1] = self.siege.killed.min(i32::MAX as u32) as i32;
        if foe == Foe::Bomber {
            self.siege.bursts.push((time + 0.35, at, victim, 70.0));
        }
        let gold = if self.siege.twist == Twist::Golden {
            2
        } else {
            1
        };
        self.siege.score += (10 + foe.points() as u32) * gold;
        let Some(k) = killer.filter(|k| *k != victim) else {
            return;
        };
        let Some(p) = self.players[k as usize].as_mut() else {
            return;
        };
        if p.team != Team::Allies {
            return;
        }
        p.score += foe.points() * gold as i32 + 10 * (gold as i32 - 1);
        let deck = &p.arcade.deck;
        let vamp = count(deck, Card::Vampire) as f32 * 8.0;
        let loot = count(deck, Card::Marauder) as u16;
        let boom = count(deck, Card::Detonator);
        if p.alive && vamp > 0.0 {
            p.hp = (p.hp + vamp).min(p.arcade.boost.max_hp);
        }
        if loot > 0 {
            let w = p.weapon_mut();
            let d = self.tuning.weapon(w.id);
            // (at least a round, never past twice what it comes with)
            let more = (d.mag / 20).max(1) * loot;
            w.reserve = (w.reserve + more).min(d.reserve.saturating_mul(2));
        }
        if boom > 0 {
            let dmg = 60.0 + 40.0 * boom as f32;
            self.siege.bursts.push((time + 0.12, at, k, dmg));
        }
    }

    fn siege_bursts(&mut self) {
        let time = self.time;
        while let Some(i) = self.siege.bursts.iter().position(|b| time >= b.0) {
            let (_, at, owner, dmg) = self.siege.bursts.swap_remove(i);
            self.blow_up(at, BURST_RADIUS, dmg, Some(owner), Cause::Grenade);
        }
    }

    /// A zombie next to somebody it sees: the swing begins, and the blow follows it, so
    /// there is time to step back.
    pub(crate) fn zombie_swing(&mut self, id: u8) {
        let time = self.time;
        let Some(p) = self.pm(id).filter(|p| time >= p.melee_ready) else {
            return;
        };
        p.melee_ready = time + CLAW_EVERY as f64;
        p.arcade.claw = Some(time + CLAW_STRIKE as f64);
        self.outbox.push((Dest::All, S2C::Melee { id }, false));
    }

    fn siege_claws(&mut self) {
        let time = self.time;
        for id in 0..self.players.len() as u8 {
            let Some(p) = self.pm(id) else { continue };
            if p.arcade.claw.is_none_or(|at| time < at) {
                continue;
            }
            p.arcade.claw = None;
            if !p.alive {
                continue;
            }
            let eye = p.eye();
            if let Some(v) = self.melee_target(id, time, CLAW_REACH) {
                self.damage(v, Some(id), CLAW_DAMAGE, Cause::Knife, false, eye);
            }
        }
    }

    fn siege_over(&mut self) {
        let (wave, killed, score) = (self.siege.wave, self.siege.killed, self.siege.score);
        self.siege.fighting = false;
        self.siege.queue.clear();
        for p in self.players.iter_mut().flatten() {
            p.arcade.offer.clear();
        }
        self.record_match(None);
        self.end_match_text(|| {
            tr!(
                "Оборона впала на хвилі {wave} · ворогів знищено: {killed} · очки: {score}",
                "The defence fell on wave {wave} · enemies killed: {killed} · score: {score}"
            )
        });
    }

    pub(crate) fn siege_info(&self, id: u8) -> SiegeInfo {
        let s = &self.siege;
        let boss = self
            .players
            .iter()
            .flatten()
            .filter(|p| p.alive && p.arcade.foe == Some(Foe::Boss))
            .map(|p| p.hp / p.arcade.boost.max_hp.max(1.0))
            .reduce(f32::max)
            .map(|k| (k * 100.0).ceil().clamp(1.0, 100.0) as u8);
        let me = self.p(id);
        SiegeInfo {
            wave: s.wave,
            fighting: s.fighting,
            left: if s.fighting {
                (s.queue.len() + self.siege_foes_alive()) as u16
            } else {
                0
            },
            twist: s.twist,
            lives: s.lives,
            boss,
            offer: me.map(|p| p.arcade.offer.clone()).unwrap_or_default(),
            deck: me.map(|p| p.arcade.deck.clone()).unwrap_or_default(),
            score: s.score,
        }
    }

    /// How good an attacker is: from well under the server's bots up, wave by wave.
    pub(crate) fn siege_skill(&self) -> f32 {
        (self.cfg.bot_skill * 0.45 + 0.025 * self.siege.wave as f32).clamp(0.05, 0.9)
    }

    /// Where a bot goes in a siege (None: about its usual business). Attackers come for the
    /// nearest of the squad; helpers keep near the people.
    pub(crate) fn siege_goal(&self, id: u8, team: Team, pos: Vec3) -> Option<(Vec3, f32)> {
        if team == Team::Axis {
            let foe = self.p(id)?.arcade.foe?;
            if foe == Foe::Sniper {
                return None;
            }
            return self.nearest_of(Team::Allies, pos, false).map(|p| (p, 0.0));
        }
        let near = self.nearest_of(Team::Allies, pos, true)?;
        let d = near - pos;
        (vec2(d.x, d.z).length() > 14.0).then_some((near, 9.0))
    }

    /// Bots by what the siege needs: the squad filled up, attackers for the field.
    pub(crate) fn manage_siege_bots(&mut self) {
        let of = |g: &Game, t: Team| -> Vec<u8> {
            g.players
                .iter()
                .flatten()
                .filter(|p| p.is_bot() && p.team == t)
                .map(|p| p.id)
                .collect()
        };
        let people = self.people();
        let most = self.siege_most();
        let want = [self.cfg.siege.squad.saturating_sub(people), most];
        for (t, want) in [Team::Allies, Team::Axis].into_iter().zip(want) {
            let have = of(self, t);
            for _ in have.len()..want.min(have.len() + 8) {
                if let Some(id) = self.add_bot() {
                    self.set_team(id, t, false);
                }
            }
            for id in have.iter().skip(want).take(8) {
                // (an attacker is not taken off the field alive)
                if t == Team::Allies || self.p(*id).is_some_and(|p| !p.alive) {
                    self.remove_player(*id, None);
                }
            }
        }
    }
}

fn add(deck: &mut Vec<(Card, u8)>, c: Card) {
    match deck.iter_mut().find(|d| d.0 == c) {
        Some(d) => d.1 = d.1.saturating_add(1),
        None => deck.push((c, 1)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_deal_is_three_different_cards_still_open() {
        let mut rng = Rng::new(7);
        let full: Vec<(Card, u8)> = Card::ALL
            .into_iter()
            .filter(|c| *c != Card::Vitality && !c.instant())
            .map(|c| (c, c.most()))
            .collect();
        for _ in 0..500 {
            let d = deal(&[], &mut rng);
            assert_eq!(d.len(), 3);
            assert!(d[0] != d[1] && d[1] != d[2] && d[0] != d[2]);
            // all but three used up: exactly those come
            let d = deal(&full, &mut rng);
            assert_eq!(d.len(), 3);
            assert!(d.contains(&Card::Vitality));
        }
    }

    #[test]
    fn every_fifth_wave_has_a_boss() {
        let mut rng = Rng::new(3);
        for w in 1..40u16 {
            let t = twist_of(w, &mut rng);
            let foes = compose(w, 1, t, &mut rng);
            assert_eq!(t == Twist::Boss, w % 5 == 0);
            assert_eq!(foes.contains(&Foe::Boss), w % 5 == 0);
            assert!(foes.len() >= 3 && foes.len() <= 62);
            assert!(w >= 4 || !foes.contains(&Foe::Gunner));
        }
    }
}
