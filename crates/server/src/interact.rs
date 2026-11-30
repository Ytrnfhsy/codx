//! The use key (`C2S::Interact`): one place that checks what a player asks to use —
//! their state, whether the thing is still there, near enough with the lag margin, not
//! through a wall — and hands it to its kind's own code, then answers the client
//! (`S2C::InteractResult`: done, or why not).
//!
//! Requests are handled one at a time, so when two players reach for the same thing in
//! the same tick the first gets it and the second hears it is gone.

use crate::game::Game;
use glam::Vec3;
use toon_shared::interact::{Action, Interactable, Kind, Refusal};
use toon_shared::protocol::S2C;

impl Game {
    /// A client's `C2S::Interact`.
    pub fn interact(&mut self, id: u8, kind: Kind, thing: u16, action: Action) {
        // (a cancelled hold needs no answer)
        if action == Action::HoldCancel {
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
        // (held things wait for the next step: the hold messages)
        if kind.held() || action != Action::Tap {
            return Err(Refusal::WrongAction);
        }
        // in a seat the key gets out (`CarCmd::Exit`); nothing else is in reach
        if self.seat_of(id).is_some() {
            return Err(Refusal::NotNow);
        }
        let pos = self.thing_pos(kind, thing).ok_or(Refusal::Gone)?;
        let it = Interactable {
            kind,
            id: thing,
            pos,
        };
        self.p(id)
            .ok_or(Refusal::NotNow)?
            .reacher()
            .server_check(&self.world, &it)?;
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
            Kind::Door { .. } => self.world.doors.get(thing as usize).map(|d| d.centre()),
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
