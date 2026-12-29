//! Gun Game: every kill gives the next gun of the ladder, a knife kill also takes a step
//! from its victim; the first through the last step (the knife itself) wins it for their
//! side. A side's score is how far its best player has got.

use crate::game::{Dest, Game, WState};
use toon_shared::arcade::{ladder_gun, LADDER_STEPS};
use toon_shared::lang::t;
use toon_shared::protocol::S2C;
use toon_shared::weapons::{Cause, WeaponId};
use toon_shared::{tr, Team};

/// The gun next to the ladder's.
const SIDEARM: WeaponId = WeaponId::Fort17;

impl Game {
    /// Puts the gun of their step in a player's hands.
    pub(crate) fn gun_arm(&mut self, id: u8) {
        let tuning = &self.tuning;
        let time = self.time;
        let Some(p) = self.players[id as usize].as_mut() else {
            return;
        };
        let full = |w: WeaponId| WState {
            id: w,
            mag: tuning.weapon(w).mag,
            reserve: tuning.weapon(w).reserve,
        };
        p.weapons = match ladder_gun(p.arcade.level) {
            Some(g) => [full(g), full(SIDEARM)],
            None => {
                // the last step: an empty pistol and the knife
                let w = WState {
                    id: SIDEARM,
                    mag: 0,
                    reserve: 0,
                };
                [w, w]
            }
        };
        p.slot = 0;
        p.grenades = 0;
        p.smokes = 0;
        p.reload_end = None;
        p.switch_end = p.switch_end.max(time + 0.3);
    }

    pub(crate) fn gun_kill(&mut self, victim: u8, killer: Option<u8>, cause: Cause) {
        let Some(k) = killer.filter(|k| *k != victim && !self.allied_ids(*k, victim)) else {
            return;
        };
        let knife = cause == Cause::Knife;
        let Some(p) = self.pm(k) else { return };
        // (a shot fired before the last step does not win the match)
        if ladder_gun(p.arcade.level).is_none() && !knife {
            return;
        }
        p.arcade.level += 1;
        let (level, team, name, alive) = (p.arcade.level, p.team, p.name.clone(), p.alive);
        if knife {
            if let Some(v) = self.pm(victim).filter(|v| v.arcade.level > 0) {
                v.arcade.level -= 1;
                self.say(Dest::One(victim), || S2C::Center {
                    text: t("Ніж! Ти втратив сходинку", "Knifed! You lost a step").into(),
                    secs: 2.0,
                });
            }
        }
        self.gun_scores();
        if level >= LADDER_STEPS {
            self.announce(vec![crate::stats::News(tr!(
                "★ {name} проходить усю драбину зброї!",
                "★ {name} climbs the whole gun ladder!"
            ))]);
            self.end_match(
                Some(team),
                ("Драбину зброї пройдено", "The gun ladder is climbed"),
            );
            return;
        }
        if alive {
            self.gun_arm(k);
        }
        if ladder_gun(level).is_none() {
            self.center_all(
                || {
                    tr!(
                        "{name}: остання сходинка — НІЖ!",
                        "{name}: the last step — THE KNIFE!"
                    )
                },
                3.0,
            );
        }
    }

    /// The sides' scores: their best players' steps.
    pub(crate) fn gun_scores(&mut self) {
        for t in [Team::Allies, Team::Axis] {
            self.scores[t.index()] = self
                .players
                .iter()
                .flatten()
                .filter(|p| p.team == t)
                .map(|p| p.arcade.level as i32)
                .max()
                .unwrap_or(0);
        }
    }
}
