//! The battle royale moments' replays, put back together from the pieces the server
//! sends between matches (`S2C::ClipPart`). One that has not all come is shown as a card.

use std::collections::HashMap;
use toon_shared::protocol::Clip;

#[derive(Default)]
pub struct ClipsIn {
    /// Pieces of each replay still coming in.
    coming: HashMap<u8, Vec<Option<Vec<u8>>>>,
    /// Replays come in whole, by their place in `MatchSummary::moments`.
    pub done: HashMap<u8, Clip>,
}

impl ClipsIn {
    pub fn add(&mut self, clip: u8, part: u16, parts: u16, data: Vec<u8>) {
        if self.done.contains_key(&clip) || parts == 0 {
            return;
        }
        let slots = self
            .coming
            .entry(clip)
            .or_insert_with(|| vec![None; parts as usize]);
        if slots.len() != parts as usize || part >= parts {
            return;
        }
        slots[part as usize] = Some(data);
        if slots.iter().all(Option::is_some) {
            let bytes: Vec<u8> = self
                .coming
                .remove(&clip)
                .into_iter()
                .flatten()
                .flatten()
                .flatten()
                .collect();
            if let Some(c) = Clip::unpack(&bytes) {
                self.done.insert(clip, c);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pieces_in_any_order_make_the_clip() {
        let clip = Clip {
            t: 12.5,
            who: 3,
            whom: Some(7),
            frames: Vec::new(),
            kills: Vec::new(),
            names: vec![(3, "Ворон".into(), toon_shared::Team::Allies)],
        };
        let (packed, _) = clip.pack();
        let parts: Vec<Vec<u8>> = packed.chunks(5).map(|c| c.to_vec()).collect();
        let n = parts.len() as u16;
        let mut c = ClipsIn::default();
        for (i, p) in parts.iter().enumerate().rev() {
            assert!(!c.done.contains_key(&0));
            c.add(0, i as u16, n, p.clone());
        }
        assert_eq!(c.done.get(&0), Some(&clip));
    }
}
