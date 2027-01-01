//! Which map a round is on, when a match has more than one. Every round has another
//! map, and none comes again before all of them had their turn.

use crate::rng::Rng;
use alloc::vec::Vec;
use serde::{Deserialize, Serialize};

/// The numbers are places in the list of maps in the match setup.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct MapOrder {
    /// The one that people are on.
    now: usize,
    /// The ones that still have their turn, the next one at the end.
    left: Vec<usize>,
}

impl MapOrder {
    pub fn now(&self) -> usize {
        self.now
    }

    /// Moves on to the map of the next round. With only one there's nothing to choose,
    /// so the random numbers stay as they are, like in matches from before.
    pub fn next(&mut self, maps: usize, is_first: bool, rng: &mut Rng) {
        if maps < 2 {
            return;
        }
        if self.left.is_empty() {
            self.left = (0..maps).collect();
            rng.shuffle(&mut self.left);
            // The last one before shuffling again can't be the first one after it.
            if !is_first && self.left.last() == Some(&self.now) {
                self.left.swap(0, maps - 1);
            }
        }
        self.now = self.left.pop().unwrap_or(0);
    }

    /// Whether this can belong to a match with so many maps. It may come from another
    /// computer.
    pub fn fits(&self, maps: usize) -> bool {
        let is_one = |map: &usize| *map < maps;
        is_one(&self.now) && self.left.len() < maps && self.left.iter().all(is_one)
    }
}
