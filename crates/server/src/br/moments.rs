//! The battle royale round's moments (a kill from afar, the last of a squad, a squadmate
//! picked up under fire, the last shot) and each player's numbers for the report at the
//! end (`BrSummary`).

use super::clips::{STREAK, STREAK_GAP};
use super::*;
use crate::game::Player;
use toon_shared::physics::Chute;
use toon_shared::protocol::MomentKind;
use toon_shared::weapons::Cause;

/// How far a kill must be to be remembered (m).
pub const LONG_KILL: f32 = 300.0;

impl Game {
    /// A moment of `who`'s, to `whom`, now.
    fn br_moment(
        &self,
        kind: MomentKind,
        who: u8,
        whom: u8,
        value: f32,
        weapon: Option<WeaponId>,
    ) -> Option<Moment> {
        let p = self.p(who)?;
        let v = self.p(whom);
        Some(Moment {
            kind,
            who,
            squad: p.squad,
            name: p.name.clone(),
            bot: p.is_bot(),
            whom: v.map(|v| v.name.clone()).unwrap_or_default(),
            whom_id: v.map(|v| v.id),
            value,
            weapon,
            t0: self.time,
            t: self.time,
            at: std::iter::once(p.body.pos)
                .chain(v.map(|v| v.body.pos))
                .collect(),
        })
    }

    /// Keeps a moment, its replay cut once its tail is in.
    fn br_keep(&mut self, m: Moment) {
        self.br.moments.push(m);
        self.br_clip_later(self.br.moments.len() - 1);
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
        let weapon = match cause {
            Cause::Weapon(w) => Some(w),
            _ => None,
        };
        if far >= LONG_KILL {
            if let Some(m) = self.br_moment(MomentKind::LongKill, killer, victim, far, weapon) {
                self.br_keep(m);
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
                    victim,
                    squad.len() as f32,
                    weapon,
                ) {
                    self.br_keep(m);
                }
            }
        }
        // kills in a row: a streak from the third, one moment growing with each
        let now = self.time;
        let run = self.br.clips.runs.entry(killer).or_default();
        if run.last().is_some_and(|t| now - t > STREAK_GAP) {
            run.clear();
        }
        run.push(now);
        let (n, first) = (run.len(), run[0]);
        if n >= STREAK {
            let open =
                self.br.moments.iter().rposition(|m| {
                    m.kind == MomentKind::Streak && m.who == killer && m.t0 == first
                });
            match open {
                Some(i) => {
                    let pos = self.p(killer).map(|p| p.body.pos);
                    let vpos = self.p(victim).map(|p| p.body.pos);
                    let m = &mut self.br.moments[i];
                    m.value = n as f32;
                    m.t = now;
                    m.at.extend(pos.into_iter().chain(vpos));
                    self.br_clip_later(i);
                }
                None => {
                    if let Some(mut m) =
                        self.br_moment(MomentKind::Streak, killer, victim, n as f32, weapon)
                    {
                        m.t0 = first;
                        self.br_keep(m);
                    }
                }
            }
        }
        self.br.last_kill = self.br_moment(MomentKind::LastShot, killer, victim, far, weapon);
    }

    /// `reviver` picked `downed` up: counted, and remembered if somebody was shooting at
    /// either of them meanwhile.
    /// `hit_down`: when the one picked up was last hit, read before the revive stamps it.
    pub(crate) fn br_revived(&mut self, reviver: u8, downed: u8, hit_down: f64) {
        let Some(v) = self.p(downed) else { return };
        let since = v.revive_since;
        let hit_up = self.p(reviver).map_or(f64::NEG_INFINITY, |r| r.last_damage);
        // (hit after it began: the hit that knocked them down may come the same moment)
        let under_fire = hit_down > since || hit_up > since;
        if let Some(r) = self.pm(reviver) {
            r.ms.revives += 1;
            r.ms.revives_under_fire += under_fire as u16;
        }
        if under_fire {
            if let Some(mut m) =
                self.br_moment(MomentKind::ReviveUnderFire, reviver, downed, 0.0, None)
            {
                m.t0 = since;
                self.br_keep(m);
            }
        }
    }

    /// The round is over: its latest kill is its last shot.
    pub(crate) fn br_last_shot(&mut self) {
        if let Some(m) = self.br.last_kill.take() {
            self.br_keep(m);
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
        toon_shared::protocol::BrStats {
            kills: p.kills,
            knocks: p.ms.knocks,
            assists: p.assists,
            damage: p.br_dmg.round(),
            longest: p.br_longest.round(),
            revives: p.ms.revives,
            revives_under_fire: p.ms.revives_under_fire,
            // (whole seconds and metres: the figures change less often)
            survived: self.br_survived(p).floor(),
            walked: (p.ms.walked / 10.0).floor() * 10.0,
            driven: (p.ms.driven / 10.0).floor() * 10.0,
        }
    }

    /// `me`'s own report once out: their place and numbers, and their records here (the
    /// squad, the best players and the moments are on the screen at the match's end).
    pub(crate) fn br_report(&self, me: &Player) -> toon_shared::protocol::BrSummary {
        let rec = self.br_stats.get(&me.stats_key());
        toon_shared::protocol::BrSummary {
            place: me.br_place,
            // (places are the sides': squads, and players on their own)
            of: self.br.sides.max(1) as u16,
            me: self.br_numbers(me),
            over: !self.br.running,
            matches: rec.matches,
            wins: rec.wins,
            total_kills: rec.kills,
            best: rec.best,
        }
    }
}
