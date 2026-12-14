//! Knocked down in a squad: bleeding out and being picked up.

use super::*;

impl Game {
    /// Knocked-down players bleed and are picked up by squadmates holding the use key next
    /// to them; a squad with nobody standing is out.
    pub(super) fn br_downed(&mut self, dt: f32) {
        let mut out: Vec<u8> = Vec::new();
        let ids: Vec<u8> = self
            .players
            .iter()
            .flatten()
            .filter(|p| p.alive && p.squad != 0)
            .map(|p| p.id)
            .collect();
        for &id in &ids {
            if let Some(p) = self.pm(id) {
                p.progress = 0.0;
            }
        }
        for &id in &ids {
            let Some(v) = self.p(id) else { continue };
            if !v.downed {
                continue;
            }
            let (squad, pos) = (v.squad, v.body.pos);
            let standing = self
                .players
                .iter()
                .flatten()
                .any(|o| o.squad == squad && o.alive && !o.downed);
            if !standing {
                out.push(id);
                continue;
            }
            // a squadmate holding the use key on them (`interact`)
            // (each measured to where their own client shows the crawling one)
            let mates: Vec<(u8, Vec3)> = self
                .players
                .iter()
                .flatten()
                .filter(|o| o.squad == squad && o.id != id)
                .map(|o| {
                    let at = self.p(id).map_or(pos, |v| {
                        v.rewound(self.time - o.rewind(self.cfg.max_rewind)).0
                    });
                    (o.id, at)
                })
                .collect();
            let reviver = mates.into_iter().find_map(|(o, at)| {
                self.holding(o, toon_shared::interact::Kind::Revive, id as u16, at)
                    .then_some(o)
            });
            let now = self.time;
            let (bleed, revive_time, revive_hp) = (
                self.cfg.br.bleed_time.max(1.0),
                self.cfg.br.revive_time.max(0.1),
                self.cfg.br.revive_hp,
            );
            let Some(v) = self.pm(id) else { continue };
            match reviver {
                Some(_) => {
                    if v.revive <= 0.0 {
                        v.revive_since = now;
                    }
                    v.revive += dt / revive_time
                }
                None => {
                    v.revive = 0.0;
                    v.hp -= DOWNED_HP / bleed * dt;
                }
            }
            let revive = v.revive;
            if revive >= 1.0 {
                // (told before the stamp below hides when it was last hit)
                let hit = v.last_damage;
                v.downed = false;
                v.downed_by = None;
                v.revive = 0.0;
                v.hp = revive_hp;
                v.last_damage = now;
                let name = v.name.clone();
                if let Some(r) = reviver {
                    self.br_revived(r, id, hit);
                    // (done: the key has to come up and go down again for the next)
                    if let Some(rp) = self.pm(r) {
                        rp.hold = None;
                    }
                    self.say(Dest::One(r), || S2C::Center {
                        text: tr!("Піднято: {name}", "Picked up: {name}"),
                        secs: 1.5,
                    });
                }
                continue;
            }
            v.progress = revive;
            if v.hp <= 0.0 {
                out.push(id);
            }
            if let Some(r) = reviver.and_then(|r| self.pm(r)) {
                r.progress = revive;
            }
        }
        for id in out {
            self.kill(id, None, Cause::Bleed, false);
        }
    }
}
