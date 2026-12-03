//! Battle royale death boxes: everything a knocked-out player carried goes into one box
//! where they fell, and whoever comes by takes what they want from it.

use crate::br::Loot;
use crate::game::{Game, WState};
use crate::pickups::Pickup;
use glam::{vec3, Vec3};
use toon_shared::interact::Kind;
use toon_shared::protocol::{BoxView, EntSnap, LootKind};

/// How far apart (m, on the ground) death boxes and supply crates stand: one never
/// takes another's place, and each can be reached on its own.
pub const BOX_GAP: f32 = 1.1;

#[derive(Clone, Debug)]
pub struct DeathBox {
    pub id: u16,
    /// Whose things these were.
    pub owner: u8,
    pub name: String,
    pub pos: Vec3,
    pub items: Vec<(LootKind, u16)>,
    pub guns: Vec<WState>,
    /// When it was made (a death fills one box, guns and all).
    pub born: f64,
}

impl Game {
    /// The box of a player just knocked out (made on first use).
    pub fn br_box_of(&mut self, victim: u8) -> usize {
        if let Some(i) = self
            .br
            .boxes
            .iter()
            .position(|b| b.owner == victim && b.born == self.time)
        {
            return i;
        }
        let (pos, name) = self
            .p(victim)
            .map(|p| (p.body.pos, p.name.clone()))
            .unwrap_or_default();
        let at = self.free_box_spot(pos);
        let id = self.new_ent_id();
        self.br.boxes.push(DeathBox {
            id,
            owner: victim,
            name,
            pos: at,
            items: Vec::new(),
            guns: Vec::new(),
            born: self.time,
        });
        self.br.boxes.len() - 1
    }

    /// Where a box for somebody who fell at `pos` goes: there, on the floor, or the
    /// nearest place round it no box or crate already takes (`BOX_GAP` apart), on about
    /// the same floor and in sight of where they fell (not through a wall).
    pub fn free_box_spot(&self, pos: Vec3) -> Vec3 {
        let floor_at = |p: Vec3| {
            self.world
                .floor_below(p + vec3(0.0, 0.5, 0.0), 4.0)
                .or_else(|| self.world.ground(p.x, p.z))
        };
        let here = vec3(pos.x, floor_at(pos).unwrap_or(pos.y), pos.z);
        let taken: Vec<Vec3> = self
            .br
            .boxes
            .iter()
            .map(|b| b.pos)
            .chain(
                self.br
                    .drops
                    .iter()
                    .map(|d| vec3(d.pos.x, d.ground, d.pos.z)),
            )
            .collect();
        let free = |p: Vec3| {
            taken
                .iter()
                .all(|t| vec3(t.x - p.x, 0.0, t.z - p.z).length() >= BOX_GAP)
        };
        if free(here) {
            return here;
        }
        for ring in 1..=4 {
            let r = ring as f32 * BOX_GAP;
            let n = 8 * ring;
            for k in 0..n {
                let a = k as f32 / n as f32 * std::f32::consts::TAU;
                let q = here + vec3(a.cos() * r, 0.0, a.sin() * r);
                let Some(fl) = floor_at(q) else { continue };
                let p = vec3(q.x, fl, q.z);
                let up = vec3(0.0, 0.5, 0.0);
                if (fl - here.y).abs() < 0.6
                    && free(p)
                    && self.world.line_of_sight(here + up, p + up)
                {
                    return p;
                }
            }
        }
        here
    }

    fn box_near(&self, id: u8, box_id: u16) -> Option<usize> {
        let i = self.br.boxes.iter().position(|b| b.id == box_id)?;
        self.reaches(id, Kind::DeathBox, box_id, self.br.boxes[i].pos)
            .then_some(i)
    }

    /// Takes thing `idx` out of a box (supplies first, then guns). Supplies follow the
    /// usual rules (what does not fit stays in the box, a better vest is swapped and the
    /// old one goes in); a gun is swapped for the one in hand, which goes in the box.
    pub fn box_take(&mut self, id: u8, box_id: u16, idx: usize) {
        let Some(i) = self.box_near(id, box_id) else {
            return;
        };
        let at = self.p(id).map(|p| p.body.pos).unwrap_or_default();
        let n_items = self.br.boxes[i].items.len();
        if idx < n_items {
            let (kind, amount) = self.br.boxes[i].items[idx];
            let ent = self.new_ent_id();
            let before = self.br.loot.len();
            self.br.loot.push(Loot {
                id: ent,
                kind,
                amount,
                pos: at,
            });
            self.br_pick(id, ent);
            let remain = self.br.loot.iter().find(|l| l.id == ent).map(|l| l.amount);
            if remain == Some(amount) {
                // nothing taken (no room, or no better than what is on)
                self.br.loot.retain(|l| l.id != ent);
                return;
            }
            // what is left of it, and anything swapped out, back into the box
            let back: Vec<(LootKind, u16)> = self
                .br
                .loot
                .drain(before..)
                .map(|l| (l.kind, l.amount))
                .collect();
            let b = &mut self.br.boxes[i];
            b.items.remove(idx);
            b.items.extend(back);
        } else if let Some(&gun) = self.br.boxes[i].guns.get(idx - n_items) {
            let ent = self.new_ent_id();
            let before: Vec<u16> = self.pickups.iter().map(|p| p.id).collect();
            self.pickups.push(Pickup {
                id: ent,
                w: gun,
                pos: at,
                yaw: 0.0,
                expire: f64::INFINITY,
            });
            self.pick_up(id, ent);
            // not taken (the same gun in hand already): it stays in the box
            if let Some(k) = self.pickups.iter().position(|p| p.id == ent) {
                self.pickups.remove(k);
                return;
            }
            // the gun swapped out goes in the box instead of on the ground
            let mut out = Vec::new();
            self.pickups.retain(|p| {
                if before.contains(&p.id) {
                    true
                } else {
                    out.push(p.w);
                    false
                }
            });
            let b = &mut self.br.boxes[i];
            b.guns.remove(idx - n_items);
            b.guns.extend(out);
            // (and so do attachments that came off it)
            let mut k = 0;
            while k < self.br.loot.len() {
                let l = &self.br.loot[k];
                if l.pos.distance(at) < 0.5
                    && matches!(l.kind, LootKind::Mod(_) | LootKind::Sight(_))
                {
                    let l = self.br.loot.remove(k);
                    self.br.boxes[i].items.push((l.kind, l.amount));
                } else {
                    k += 1;
                }
            }
        }
        self.br
            .boxes
            .retain(|b| !b.items.is_empty() || !b.guns.is_empty());
    }

    /// Takes every supply (not the guns) out of a box.
    pub fn box_take_all(&mut self, id: u8, box_id: u16) {
        let Some(i) = self.box_near(id, box_id) else {
            return;
        };
        let mut idx = self.br.boxes[i].items.len();
        while idx > 0 {
            idx -= 1;
            self.box_take(id, box_id, idx);
            if !self.br.boxes.iter().any(|b| b.id == box_id) {
                break;
            }
        }
    }

    pub fn box_snaps(&self) -> impl Iterator<Item = EntSnap> + '_ {
        self.br.boxes.iter().map(|b| EntSnap::DeathBox {
            id: b.id,
            pos: b.pos.to_array(),
        })
    }

    /// What is in the box a player has open (while they stay next to it).
    pub fn box_view(&self, id: u8) -> Option<BoxView> {
        let box_id = self.p(id)?.open_box?;
        let b = self.br.boxes.iter().find(|b| b.id == box_id)?;
        self.reaches(id, Kind::DeathBox, box_id, b.pos)
            .then(|| BoxView {
                id: b.id,
                name: b.name.clone(),
                items: b.items.clone(),
                guns: b.guns.iter().map(|g| (g.id, g.mag)).collect(),
            })
    }
}
