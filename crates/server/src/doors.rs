//! Doors on the island: anyone next to one opens or shuts it with the use key, bots open
//! the ones in their way, and every client is told which stand open.

use crate::game::Game;
use toon_shared::interact;
use toon_shared::physics::body_box;
use toon_shared::protocol::S2C;

/// A door cannot be worked again sooner than this.
const DOOR_COOLDOWN: f64 = 0.4;

impl Game {
    /// Which doors stand open, for the clients.
    pub fn doors_msg(&self) -> S2C {
        S2C::Doors(
            (0..self.world.doors.len())
                .filter(|k| self.world.door_open[*k])
                .map(|k| (k as u16, self.world.door_state(k)))
                .collect(),
        )
    }

    /// Every door shut (a new round, a new map).
    pub fn shut_doors(&mut self) {
        if self.world.doors.is_empty() {
            return;
        }
        for k in 0..self.world.doors.len() {
            self.world.set_door(k, false);
        }
        self.door_used.clear();
        let msg = self.doors_msg();
        self.broadcast(msg);
    }

    /// Opens or shuts a door for a player standing next to it. Returns whether it moved.
    pub fn use_door(&mut self, id: u8, k: u16, open: Option<bool>) -> bool {
        let k = k as usize;
        let Some(d) = self.world.doors.get(k).copied() else {
            return false;
        };
        let Some(p) = self.p(id) else { return false };
        if !p.alive || p.downed || p.in_plane || self.seat_of(id).is_some() {
            return false;
        }
        let now = self.world.door_open[k];
        // (reached for where its panel stands now or, open, through its doorway)
        let points = self.world.door_points(k).unwrap_or([d.centre(); 2]);
        if !points
            .iter()
            .any(|at| self.reaches(id, interact::Kind::Door { open: now }, k as u16, *at))
        {
            return false;
        }
        let want = open.unwrap_or(!now);
        if want == now {
            return false;
        }
        if self
            .door_used
            .get(&(k as u16))
            .is_some_and(|t| self.time - t < DOOR_COOLDOWN)
        {
            return false;
        }
        // it does not swing through anybody: into the room if it can, otherwise out of it
        // (somebody standing inside by the hinge must still get out)
        let clear = |state: u8| {
            self.world.door_box(k, state).is_some_and(|panel| {
                !self.players.iter().flatten().any(|q| {
                    q.alive && panel.overlaps(&body_box(q.body.pos, q.body.stance.height()))
                })
            })
        };
        let state = if !want {
            0
        } else if clear(1) {
            1
        } else {
            2
        };
        if !clear(state) {
            return false;
        }
        self.world.set_door_state(k, state);
        self.door_used.insert(k as u16, self.time);
        self.broadcast(S2C::Door(k as u16, state));
        true
    }

    /// Bots open the shut doors they come up to: a shut door the shared choice picks for
    /// them (`interact::choose`: in reach, looked at — bots look where they go — and not
    /// through a wall), worked through the same check as a person's tap.
    pub fn bots_open_doors(&mut self) {
        if self.world.doors.is_empty() || !self.tick.is_multiple_of(5) {
            return;
        }
        let shut: Vec<interact::Interactable> = (0..self.world.doors.len())
            .filter(|&k| !self.world.door_open[k])
            .map(|k| interact::Interactable {
                kind: interact::Kind::Door { open: false },
                id: k as u16,
                pos: self.world.doors[k].centre(),
            })
            .collect();
        if shut.is_empty() {
            return;
        }
        let mut want: Vec<(u8, u16)> = Vec::new();
        for p in self.players.iter().flatten() {
            if !p.is_bot() || !p.alive || p.in_plane || p.downed {
                continue;
            }
            if let Some(d) = interact::choose(&p.reacher(), &shut, None, &self.world) {
                want.push((p.id, d.id));
            }
        }
        for (id, k) in want {
            // (two bots at one door: the second finds it open and leaves it so)
            if !self.world.door_open[k as usize] {
                self.bot_tap(id, interact::Kind::Door { open: false }, k);
            }
        }
    }
}
