//! The use key (`C2S::Interact`): one place that checks what a player asks to use —
//! their state, whether the thing is still there, near enough with the lag margin, not
//! through a wall — and hands it to its kind's own code, then answers the client
//! (`S2C::InteractResult`: done, or why not).
//!
//! Requests are handled one at a time, so when two players reach for the same thing in
//! the same tick the first gets it and the second hears it is gone.

use crate::game::Game;
use glam::Vec3;
use toon_shared::interact::{Action, Interactable, Kind, Refusal, Target};
use toon_shared::protocol::S2C;
use toon_shared::Mode;

impl Game {
    /// A client's `C2S::Interact`.
    pub fn interact(&mut self, id: u8, kind: Kind, thing: u16, action: Action) {
        // (a cancelled hold needs no answer)
        if action == Action::HoldCancel {
            if let Some(p) = self.pm(id) {
                if p.hold == Some(Target { kind, id: thing }) {
                    p.hold = None;
                }
            }
            return;
        }
        // (each request casts a few rays: not more often than the budget allows)
        match self.pm(id) {
            Some(p) if p.use_budget >= 1.0 => p.use_budget -= 1.0,
            _ => return,
        }
        let refused = self.try_interact(id, kind, thing, action).err();
        self.send(
            id,
            S2C::InteractResult {
                kind,
                id: thing,
                refused,
            },
        );
    }

    fn try_interact(
        &mut self,
        id: u8,
        kind: Kind,
        thing: u16,
        action: Action,
    ) -> Result<(), Refusal> {
        let p = self.p(id).ok_or(Refusal::NotNow)?;
        if !p.alive || p.downed || p.in_plane {
            return Err(Refusal::NotNow);
        }
        // a held thing only by holding, the rest only by a tap
        if kind.held() != (action == Action::HoldStart) {
            return Err(Refusal::WrongAction);
        }
        if kind.held() {
            let pos = self.held_pos(id, kind, thing)?;
            let it = Interactable {
                kind,
                id: thing,
                pos,
            };
            self.p(id)
                .ok_or(Refusal::NotNow)?
                .reacher()
                .server_check(&self.world, &it)?;
            if let Some(p) = self.pm(id) {
                p.hold = Some(it.target());
            }
            return Ok(());
        }
        // in a seat: another free one (its number is `thing`)
        if kind == (Kind::Seat { change: true }) {
            return if self.car_change_seat(id, thing as usize) {
                Ok(())
            } else {
                Err(Refusal::Unavailable)
            };
        }
        // in a seat the key gets out (`CarCmd::Exit`); nothing else is in reach
        if self.seat_of(id).is_some() {
            return Err(Refusal::NotNow);
        }
        let pos = self.thing_pos(kind, thing).ok_or(Refusal::Gone)?;
        // (a door is reached by its panel or, open, through its doorway: either will do)
        let points = match kind {
            Kind::Door { .. } => self
                .world
                .door_points(thing as usize)
                .map_or(vec![pos], |p| p.to_vec()),
            _ => vec![pos],
        };
        let who = self.p(id).ok_or(Refusal::NotNow)?.reacher();
        let mut check = Err(Refusal::TooFar);
        for pos in points {
            let it = Interactable {
                kind,
                id: thing,
                pos,
            };
            check = who.server_check(&self.world, &it);
            if check.is_ok() {
                break;
            }
        }
        check?;
        let done = match kind {
            Kind::Weapon | Kind::Loot => {
                let before = self.thing_state(kind, thing);
                self.pick_up(id, thing);
                self.thing_state(kind, thing) != before
            }
            Kind::DeathBox => {
                if let Some(p) = self.pm(id) {
                    p.open_box = Some(thing);
                }
                true
            }
            Kind::Door { .. } => self.use_door(id, thing, None),
            Kind::Seat { .. } => {
                self.car_enter(id, thing);
                self.car_hint(id);
                self.seat_of(id).is_some()
            }
            _ => return Err(Refusal::WrongAction),
        };
        if done {
            Ok(())
        } else {
            Err(Refusal::Unavailable)
        }
    }

    /// Where a held thing is, if player `id` may hold the key on it now: a knocked-down
    /// squadmate; the site the bomb they carry goes to; the bomb planted on their site; a
    /// landed supply crate.
    fn held_pos(&self, id: u8, kind: Kind, thing: u16) -> Result<Vec3, Refusal> {
        let me = self.p(id).ok_or(Refusal::NotNow)?;
        match kind {
            Kind::Revive => {
                let v = self.p(thing as u8).ok_or(Refusal::Gone)?;
                if thing > u8::MAX as u16 || v.id == id || !(v.alive && v.downed) {
                    return Err(Refusal::Gone);
                }
                if me.squad == 0 || v.squad != me.squad {
                    return Err(Refusal::Unavailable);
                }
                // (they crawl: where the reviver's client showed them)
                Ok(v.rewound(self.time - me.rewind(self.cfg.max_rewind)).0)
            }
            Kind::BombSite { defuse } if self.mode == Mode::Sab => {
                let site = match thing {
                    0 => toon_shared::Team::Allies,
                    1 => toon_shared::Team::Axis,
                    _ => return Err(Refusal::Gone),
                };
                if defuse {
                    // the bomb lies planted on our own site
                    if self.sab.planted_at != Some(site) || site != me.team {
                        return Err(Refusal::Unavailable);
                    }
                    Ok(self.sab.pos)
                } else {
                    // we carry it, to the enemy's site
                    if self.sab.carrier != Some(id) || site != me.team.enemy() {
                        return Err(Refusal::Unavailable);
                    }
                    Ok(self.map.sites[site.index()])
                }
            }
            // a landed crate, still shut
            Kind::SupplyDrop => self
                .br
                .drops
                .iter()
                .find(|d| d.id == thing)
                .filter(|d| d.landed)
                .map(|d| d.pos)
                .ok_or(Refusal::Gone),
            _ => Err(Refusal::Unavailable),
        }
    }

    /// Whether player `who` holds the use key on a held thing this tick: a hold they
    /// started on it (`HoldStart`, a bot's `bot_use`) that still reaches it; one that no
    /// longer reaches is let go, and has to be started again.
    pub fn holding(&mut self, who: u8, kind: Kind, thing: u16, pos: Vec3) -> bool {
        let Some(p) = self.p(who) else { return false };
        if !p.alive || p.downed {
            return false;
        }
        let target = Target { kind, id: thing };
        if p.hold != Some(target) {
            return false;
        }
        let it = Interactable {
            kind,
            id: thing,
            pos,
        };
        let ok = p.reacher().server_allows(&self.world, &it);
        if !ok {
            if let Some(p) = self.pm(who) {
                p.hold = None;
            }
        }
        ok
    }

    /// A bot's use key: held (`down`) on the held thing `interact::choose` picks for it —
    /// a squadmate down, a bomb site, the planted bomb, a landed crate — through the same
    /// checks as a person's `HoldStart`; let go when the key is up.
    pub fn bot_use(&mut self, id: u8, down: bool) {
        if !down {
            if let Some(p) = self.pm(id) {
                p.hold = None;
            }
            return;
        }
        let Some(p) = self.p(id) else { return };
        let (who, last) = (p.reacher(), p.hold);
        let mut list = Vec::new();
        let (squad, team) = (p.squad, p.team);
        for o in self.players.iter().flatten() {
            if squad != 0 && o.squad == squad && o.id != id && o.alive && o.downed {
                list.push(Interactable {
                    kind: Kind::Revive,
                    id: o.id as u16,
                    pos: o.body.pos,
                });
            }
        }
        if self.mode == Mode::Sab {
            if self.sab.carrier == Some(id) {
                let site = team.enemy();
                list.push(Interactable {
                    kind: Kind::BombSite { defuse: false },
                    id: site.index() as u16,
                    pos: self.map.sites[site.index()],
                });
            } else if self.sab.planted_at == Some(team) {
                list.push(Interactable {
                    kind: Kind::BombSite { defuse: true },
                    id: team.index() as u16,
                    pos: self.sab.pos,
                });
            }
        }
        for d in self.br.drops.iter().filter(|d| d.landed) {
            list.push(Interactable {
                kind: Kind::SupplyDrop,
                id: d.id,
                pos: d.pos,
            });
        }
        let Some(it) = toon_shared::interact::choose(&who, &list, last, &self.world) else {
            return;
        };
        if last != Some(it.target()) {
            let _ = self.try_interact(id, it.kind, it.id, Action::HoldStart);
        }
    }

    /// A bot taps the use key on a thing (a gun, supplies, a door): the same checks as a
    /// person's, without the answer. Whether it was done.
    pub fn bot_tap(&mut self, id: u8, kind: Kind, thing: u16) -> bool {
        self.try_interact(id, kind, thing, Action::Tap).is_ok()
    }

    /// Where a thing is, if it is there.
    fn thing_pos(&self, kind: Kind, thing: u16) -> Option<Vec3> {
        match kind {
            // (a gun or supplies: whichever list holds it, the client may not know)
            Kind::Weapon | Kind::Loot => self
                .pickups
                .iter()
                .find(|p| p.id == thing)
                .map(|p| p.pos)
                .or_else(|| self.br.loot.iter().find(|l| l.id == thing).map(|l| l.pos)),
            Kind::DeathBox => self.br.boxes.iter().find(|b| b.id == thing).map(|b| b.pos),
            Kind::Door { .. } => self.world.door_points(thing as usize).map(|p| p[0]),
            Kind::Seat { .. } => self
                .cars
                .iter()
                .find(|c| c.id == thing)
                .map(|c| c.state.pos),
            _ => None,
        }
    }

    /// What can be seen of a thing from outside, to tell whether using it changed it:
    /// whether it is there and how much of it.
    fn thing_state(&self, kind: Kind, thing: u16) -> Option<(u16, Vec3)> {
        match kind {
            Kind::Weapon | Kind::Loot => self
                .pickups
                .iter()
                .find(|p| p.id == thing)
                .map(|p| (p.w.mag.saturating_add(p.w.reserve), p.pos))
                .or_else(|| {
                    self.br
                        .loot
                        .iter()
                        .find(|l| l.id == thing)
                        .map(|l| (l.amount, l.pos))
                }),
            _ => None,
        }
    }
}
