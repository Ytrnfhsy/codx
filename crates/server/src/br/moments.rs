//! The battle royale round's moments (a kill from afar, the last of a squad, a squadmate
//! picked up under fire, the last shot) and each player's numbers for the report at the
//! end (`BrSummary`).

use super::*;
use crate::game::Player;
use toon_shared::physics::Chute;
use toon_shared::protocol::MomentKind;
use toon_shared::weapons::Cause;

/// How far a kill must be to be remembered (m).
pub const LONG_KILL: f32 = 300.0;

impl Game {
    /// A moment of `who`'s.
    fn br_moment(
        &self,
        kind: MomentKind,
        who: u8,
        whom: &str,
        value: f32,
        weapon: Option<WeaponId>,
    ) -> Option<Moment> {
        let p = self.p(who)?;
        Some(Moment {
            kind,
            who,
            squad: p.squad,
            name: p.name.clone(),
            bot: p.is_bot(),
            whom: whom.to_string(),
            value,
            weapon,
        })
    }

    /// `killer` killed `victim` (of squad `vsquad`) from `far` m: a long kill, the last of
    /// their squad, and the round's latest kill.
    pub(crate) fn br_kill_moments(
        &mut self,
        killer: u8,
        victim: u8,
        far: f32,
        cause: Cause,
        vsquad: u8,
    ) {
        let whom = self.p(victim).map(|v| v.name.clone()).unwrap_or_default();
        let weapon = match cause {
            Cause::Weapon(w) => Some(w),
            _ => None,
        };
        if far >= LONG_KILL {
            if let Some(m) = self.br_moment(MomentKind::LongKill, killer, &whom, far, weapon) {
                self.br.moments.push(m);
            }
        }
        // the last of a squad of two or more standing (those knocked down bleed out)
        if vsquad != 0 {
            let squad: Vec<&Player> = self
                .players
                .iter()
                .flatten()
                .filter(|p| p.squad == vsquad)
                .collect();
            let standing = squad.iter().any(|p| p.id != victim && p.alive && !p.downed);
            if squad.len() >= 2 && !standing {
                if let Some(m) = self.br_moment(
                    MomentKind::SquadWipe,
                    killer,
                    &whom,
                    squad.len() as f32,
                    weapon,
                ) {
                    self.br.moments.push(m);
                }
            }
        }
        self.br.last_kill = self.br_moment(MomentKind::LastShot, killer, &whom, far, weapon);
    }

    /// `reviver` picked `downed` up: counted, and remembered if somebody was shooting at
    /// either of them meanwhile.
    /// `hit_down`: when the one picked up was last hit, read before the revive stamps it.
    pub(crate) fn br_revived(&mut self, reviver: u8, downed: u8, hit_down: f64) {
        let Some(v) = self.p(downed) else { return };
        let (since, whom) = (v.revive_since, v.name.clone());
        let hit_up = self.p(reviver).map_or(f64::NEG_INFINITY, |r| r.last_damage);
        // (hit after it began: the hit that knocked them down may come the same moment)
        let under_fire = hit_down > since || hit_up > since;
        if let Some(r) = self.pm(reviver) {
            r.ms.revives += 1;
            r.ms.revives_under_fire += under_fire as u16;
        }
        if under_fire {
            if let Some(m) = self.br_moment(MomentKind::ReviveUnderFire, reviver, &whom, 0.0, None)
            {
                self.br.moments.push(m);
            }
        }
    }

    /// The round is over: its latest kill is its last shot.
    pub(crate) fn br_last_shot(&mut self) {
        if let Some(m) = self.br.last_kill.take() {
            self.br.moments.push(m);
        }
    }

    /// Metres walked and driven since last tick, for everybody on the ground (not jumps,
    /// not landing and not anything faster than a car: those are not walks).
    pub(crate) fn br_count_ways(&mut self, dt: f32) {
        let seated: Vec<u8> = self
            .players
            .iter()
            .flatten()
            .filter(|p| self.seat_of(p.id).is_some())
            .map(|p| p.id)
            .collect();
        for p in self.players.iter_mut().flatten() {
            let here = p.body.pos;
            let last = p.ms.last_pos.replace(here);
            let on_ground = p.alive && !p.in_plane && p.body.chute == Chute::None;
            let Some(last) = last.filter(|_| on_ground) else {
                continue;
            };
            let d = vec2(here.x - last.x, here.z - last.z).length();
            if d > 40.0 * dt.max(1e-3) {
                continue;
            }
            if seated.contains(&p.id) {
                p.ms.driven += d;
            } else {
                p.ms.walked += d;
            }
        }
    }
}

impl Game {
    /// Bots are left out of the match's statistics (`bot_stats`: "hide", or "auto" with
    /// `bot_stats_humans` people or more playing).
    pub fn hide_bots(&self) -> bool {
        match self.cfg.bot_stats.as_str() {
            "show" => false,
            "hide" => true,
            _ => {
                let humans = self
                    .players
                    .iter()
                    .flatten()
                    .filter(|p| !p.is_bot() && p.team.is_playing())
                    .count();
                humans >= self.cfg.bot_stats_humans.max(1)
            }
        }
    }

    /// A player's numbers this round.
    fn br_numbers(&self, p: &Player) -> toon_shared::protocol::BrStats {
        let till = if p.br_place != 0 && p.br_out_at > 0.0 {
            p.br_out_at
        } else {
            self.time
        };
        toon_shared::protocol::BrStats {
            kills: p.kills,
            knocks: p.ms.knocks,
            assists: p.assists,
            damage: p.br_dmg.round(),
            longest: p.br_longest.round(),
            revives: p.ms.revives,
            revives_under_fire: p.ms.revives_under_fire,
            // (whole seconds and metres: a living squadmate's figures change less often)
            survived: (till - self.br.plane_t0).max(0.0).floor() as f32,
            walked: (p.ms.walked / 10.0).floor() * 10.0,
            driven: (p.ms.driven / 10.0).floor() * 10.0,
        }
    }

    /// `me`'s report of the round: their place and numbers, their squad's, the moments of
    /// theirs and their squad's and the round's last shot (bots' left out when hidden),
    /// and their records here.
    pub(crate) fn br_report(&self, me: &Player) -> toon_shared::protocol::BrSummary {
        use toon_shared::protocol::{BrMate, BrMoment, BrSummary};
        let hide = self.hide_bots();
        let rec = self.br_stats.get(&me.stats_key());
        let squad = self
            .players
            .iter()
            .flatten()
            .filter(|p| me.squad != 0 && p.squad == me.squad && p.id != me.id)
            .filter(|p| !(hide && p.is_bot()))
            .map(|p| BrMate {
                name: p.name.clone(),
                bot: p.is_bot(),
                alive: p.alive,
                stats: self.br_numbers(p),
            })
            .collect();
        let ours = |m: &Moment| m.who == me.id || me.squad != 0 && m.squad == me.squad;
        let moments = self
            .br
            .moments
            .iter()
            .filter(|m| ours(m) || m.kind == MomentKind::LastShot)
            .filter(|m| m.who == me.id || !(hide && m.bot))
            .rev()
            .take(8)
            .map(|m| BrMoment {
                kind: m.kind,
                who: m.name.clone(),
                whom: m.whom.clone(),
                value: m.value,
                weapon: m.weapon,
                mine: m.who == me.id,
                bot: m.bot,
            })
            .collect();
        BrSummary {
            place: me.br_place,
            of: self.br.entrants as u16,
            me: self.br_numbers(me),
            squad,
            moments,
            over: !self.br.running,
            matches: rec.matches,
            wins: rec.wins,
            total_kills: rec.kills,
            best: rec.best,
        }
    }
}
