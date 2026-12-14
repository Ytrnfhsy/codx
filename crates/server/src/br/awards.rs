//! The battle royale's best player and awards at the match's end: places by squad, and
//! the score that names the best player.

use super::*;
use crate::game::Player;
use std::collections::HashMap;

/// Points of the best player's score: a kill, a knock, an assist, a point of damage, a
/// squadmate picked up (and the more under fire), and the most a squad's place gives.
pub const MVP_KILL: f32 = 100.0;
pub const MVP_KNOCK: f32 = 40.0;
pub const MVP_ASSIST: f32 = 40.0;
pub const MVP_DAMAGE: f32 = 0.3;
pub const MVP_REVIVE: f32 = 60.0;
pub const MVP_REVIVE_UNDER_FIRE: f32 = 40.0;
pub const MVP_PLACE: f32 = 200.0;

/// Each player's squad's place among the squads (1: the winners), and how many squads
/// there were (a player without a squad is a squad of one).
pub struct SquadPlaces {
    pub rank: HashMap<u8, u16>,
    pub squads: u16,
}

impl SquadPlaces {
    /// What a place is worth: all of `MVP_PLACE` for the winners, nothing for the first
    /// squad out.
    pub fn bonus(&self, id: u8) -> f32 {
        let Some(&rank) = self.rank.get(&id) else {
            return 0.0;
        };
        if self.squads <= 1 {
            return MVP_PLACE;
        }
        MVP_PLACE * (1.0 - (rank - 1) as f32 / (self.squads - 1) as f32)
    }
}

/// The best player's score in a battle royale (the winner is not always the best).
pub fn mvp_score(p: &Player, places: &SquadPlaces) -> f32 {
    MVP_KILL * p.kills as f32
        + MVP_KNOCK * p.ms.knocks as f32
        + MVP_ASSIST * p.assists as f32
        + MVP_DAMAGE * p.br_dmg
        + MVP_REVIVE * p.ms.revives as f32
        + MVP_REVIVE_UNDER_FIRE * p.ms.revives_under_fire as f32
        + places.bonus(p.id)
}

impl Game {
    /// The squads' places this round, from the players' (a squad goes out together).
    pub fn br_squad_places(&self) -> SquadPlaces {
        // (a squad's place: the best of its players'; 0 is still in, and squads still in
        // when the round ended — every person out — share the first place)
        let mut best: HashMap<u32, u16> = HashMap::new();
        let group = |p: &Player| {
            if p.squad != 0 {
                p.squad as u32
            } else {
                1000 + p.id as u32
            }
        };
        let entrants: Vec<&Player> = self
            .players
            .iter()
            .flatten()
            .filter(|p| p.team.is_playing() && (p.br_place != 0 || p.alive || p.in_plane))
            .collect();
        for p in &entrants {
            let place = p.br_place;
            let e = best.entry(group(p)).or_insert(place);
            *e = (*e).min(place);
        }
        // (still in: 0, before every place)
        let key = |pl: u16| if pl == 0 { 0 } else { pl as u32 + 1 };
        let rank_of: HashMap<u32, u16> = best
            .iter()
            .map(|(g, pl)| {
                let ahead = best.values().filter(|o| key(**o) < key(*pl)).count();
                (*g, ahead as u16 + 1)
            })
            .collect();
        SquadPlaces {
            rank: entrants
                .iter()
                .map(|p| (p.id, rank_of[&group(p)]))
                .collect(),
            squads: best.len() as u16,
        }
    }

    /// Seconds a player lasted this round (from the plane's take-off).
    pub fn br_survived(&self, p: &Player) -> f32 {
        let till = if p.br_place != 0 && p.br_out_at > 0.0 {
            p.br_out_at
        } else {
            self.time
        };
        (till - self.br.plane_t0).max(0.0) as f32
    }
}
