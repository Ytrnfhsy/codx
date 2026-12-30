//! What the arcade modes (Siege, Gun Game, Domination) share: what a player carries from
//! them, what each one's screen is told, and which mode's rules a kill or a hit goes by.

use crate::game::{Dest, Game};
use toon_shared::arcade::{count, Card, Deck, Foe, GunInfo, ModeInfo};
use toon_shared::consts::{MAX_HEALTH, REGEN_DELAY};
use toon_shared::protocol::{MatchState, S2C};
use toon_shared::weapons::Cause;
use toon_shared::{Mode, Team};

/// How far a player is off an ordinary one (all 1: not at all).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Boost {
    pub max_hp: f32,
    pub dealt: f32,
    pub taken: f32,
    /// Walking speed (bots only: a person's game runs at its own).
    pub pace: f32,
}

impl Default for Boost {
    fn default() -> Self {
        Boost {
            max_hp: MAX_HEALTH,
            dealt: 1.0,
            taken: 1.0,
            pace: 1.0,
        }
    }
}

/// What a player has from the arcade mode being played.
#[derive(Clone, Debug, Default)]
pub struct Arcade {
    pub boost: Boost,
    /// (Siege) their cards, and those they may pick one of.
    pub deck: Deck,
    pub offer: Vec<Card>,
    /// (Siege) the attacker this bot plays.
    pub foe: Option<Foe>,
    /// (Siege) a zombie's blow on its way: when it lands.
    pub claw: Option<f64>,
    /// (Siege) the last wave they went into: coming back in the same one costs a respawn.
    pub wave: u16,
    /// (Gun Game) the step of the ladder they are on.
    pub level: u8,
    /// What their screen was last told (`S2C::Mode`).
    pub told: Option<ModeInfo>,
}

impl Arcade {
    /// Seconds after being hurt before health comes back.
    pub fn regen_delay(&self) -> f32 {
        REGEN_DELAY - 1.5 * count(&self.deck, Card::Medic) as f32
    }
}

/// Ticks between looks at whether a screen needs telling (6: five times a second).
const TELL_EVERY: u32 = 6;

impl Game {
    /// A new match, or another map: nothing is left of the last one's cards and levels.
    pub(crate) fn arcade_reset(&mut self) {
        for p in self.players.iter_mut().flatten() {
            p.arcade = Default::default();
        }
        // (a wave asked for before the siege began stays asked for: siege_start takes it)
        let (from, horde) = if self.mode == Mode::Siege {
            (self.siege.from, self.siege.horde)
        } else {
            (0, false)
        };
        self.siege = Default::default();
        self.siege.from = from;
        self.siege.horde = horde;
        self.dom = Default::default();
        if self.mode == Mode::Dom {
            self.dom_reset();
        }
    }

    /// Once the match is on.
    pub(crate) fn arcade_start(&mut self) {
        match self.mode {
            Mode::Siege => self.siege_start(),
            Mode::Gun => self.gun_scores(),
            _ => {}
        }
    }

    /// One tick of the mode while the match is on.
    pub(crate) fn update_arcade(&mut self, dt: f32) {
        match self.mode {
            Mode::Siege => self.update_siege(),
            Mode::Dom => self.update_dom(dt),
            _ => {}
        }
    }

    /// A hit's damage with both sides' boosts and cards.
    pub(crate) fn arcade_damage(
        &self,
        victim: u8,
        attacker: Option<u8>,
        amount: f32,
        cause: Cause,
        headshot: bool,
    ) -> f32 {
        if self.mode != Mode::Siege || matches!(cause, Cause::Fall | Cause::World) {
            return amount;
        }
        let mut k = self.p(victim).map_or(1.0, |v| v.arcade.boost.taken);
        if attacker == Some(victim) {
            // (blasts set off close by are part of the fun here)
            return amount * k * 0.3;
        }
        if let Some(a) = attacker.and_then(|a| self.p(a)) {
            k *= a.arcade.boost.dealt;
            let deck = &a.arcade.deck;
            if headshot {
                k *= 1.0 + 0.3 * count(deck, Card::Headhunter) as f32;
            }
            if a.hp < a.arcade.boost.max_hp * 0.4 {
                k *= 1.0 + 0.4 * count(deck, Card::Adrenaline) as f32;
            }
        }
        amount * k
    }

    /// The mode's rules on a kill (not a friend's, not one's own).
    pub(crate) fn arcade_kill(&mut self, victim: u8, killer: Option<u8>, cause: Cause) {
        if self.state != MatchState::Playing {
            return;
        }
        match self.mode {
            Mode::Siege => self.siege_kill(victim, killer),
            Mode::Gun => self.gun_kill(victim, killer, cause),
            _ => {}
        }
    }

    /// Tells every person's screen what changed in the mode.
    pub(crate) fn tell_arcade(&mut self) {
        if !self.tick.is_multiple_of(TELL_EVERY)
            || !matches!(self.mode, Mode::Siege | Mode::Gun | Mode::Dom)
        {
            return;
        }
        for id in 0..self.players.len() as u8 {
            if self
                .p(id)
                .is_none_or(|p| p.is_bot() || p.away_until.is_some())
            {
                continue;
            }
            let info = match self.mode {
                Mode::Siege => ModeInfo::Siege(self.siege_info(id)),
                Mode::Gun => ModeInfo::Gun(self.gun_info(id)),
                _ => ModeInfo::Dom(self.dom_info()),
            };
            let Some(p) = self.pm(id) else { continue };
            if p.arcade.told.as_ref() != Some(&info) {
                p.arcade.told = Some(info.clone());
                self.outbox.push((Dest::One(id), S2C::Mode(info), true));
            }
        }
    }

    fn gun_info(&self, id: u8) -> GunInfo {
        let best = self
            .players
            .iter()
            .flatten()
            .filter(|p| p.team.is_playing())
            .max_by_key(|p| (p.arcade.level, std::cmp::Reverse(p.id)));
        GunInfo {
            level: self.p(id).map_or(0, |p| p.arcade.level),
            leader: best.map(|p| p.name.clone()).unwrap_or_default(),
            best: best.map_or(0, |p| p.arcade.level),
        }
    }

    /// Real players on the field's side of the match.
    pub(crate) fn people(&self) -> usize {
        self.players
            .iter()
            .flatten()
            .filter(|p| !p.is_bot() && p.team.is_playing() && p.away_until.is_none())
            .count()
    }

    /// The nearest living player of `team` to a place.
    pub(crate) fn nearest_of(
        &self,
        team: Team,
        at: toon_shared::Vec3,
        people: bool,
    ) -> Option<toon_shared::Vec3> {
        self.players
            .iter()
            .flatten()
            .filter(|p| p.alive && p.team == team && !(people && p.is_bot()))
            .map(|p| p.body.pos)
            .min_by(|a, b| a.distance_squared(at).total_cmp(&b.distance_squared(at)))
    }
}
