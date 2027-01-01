//! What a match hands over from one round to the next. That's very little: a round
//! begins with an untouched map, new spiders and new weapons, so all that counts is how
//! far the match is, who has won how often, which maps are next, and where the random
//! numbers are. Somebody who
//! dropped out of an online match gets this instead of a copy of everything. It fits
//! into one small packet.

use crate::map_order::MapOrder;
use crate::rng::Rng;
use crate::round::Phase;
use crate::world::World;
use crate::{GameData, MatchConfig, SetupError, Sim};
use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec::Vec;
use serde::{Deserialize, Serialize};

/// A match in the frame before a new round begins.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Standing {
    frame: u32,
    /// Rounds that are over.
    round: u32,
    /// Won rounds, one number per player.
    wins: Vec<u32>,
    /// The map of the last round, and the ones that haven't had their turn.
    maps: MapOrder,
    rng: Rng,
}

impl Standing {
    /// How many frames were played before. The next one begins the round.
    pub fn frame(&self) -> u32 {
        self.frame
    }

    pub fn wins(&self) -> &[u32] {
        &self.wins
    }
}

impl Sim {
    /// Whether the next frame begins a new round. Everybody who isn't marked as gone
    /// in that frame gets a spider.
    pub fn is_before_a_round(&self) -> bool {
        matches!(self.state.phase, Phase::RoundOver { frames_left: 0, .. })
    }

    /// What somebody needs to go on with this match. Only right before a round begins.
    pub fn standing(&self) -> Option<Standing> {
        self.is_before_a_round().then(|| Standing {
            frame: self.state.frame,
            round: self.state.round,
            wins: self.state.players.iter().map(|player| player.wins).collect(),
            maps: self.state.maps.clone(),
            rng: self.state.rng.clone(),
        })
    }

    /// Goes on with a match that somebody else has played up to here. In this frame the
    /// map is still empty, so its hash isn't the one that the others have. From the next
    /// one on, everything is the same. The standing may come from another computer, so
    /// it can be nonsense.
    pub fn resume(
        config: &MatchConfig,
        data: &GameData,
        standing: &Standing,
    ) -> Result<Self, SetupError> {
        let mut sim = Sim::new(config, data)?;
        let Standing { frame, round, wins, maps, rng } = standing;
        let nonsense = if wins.len() != config.players.len() {
            format!("it has {} players instead of {}", wins.len(), config.players.len())
        } else if wins.iter().any(|wins| *wins >= sim.wins_needed()) {
            "somebody has won it already".to_string()
        } else if !maps.fits(config.maps.len()) {
            format!("it's on a map that isn't one of the {}", config.maps.len())
        } else if *frame > u32::MAX / 2 || round > frame {
            format!("nobody has played {round} rounds in {frame} frames")
        } else {
            String::new()
        };
        if !nonsense.is_empty() {
            return Err(SetupError(format!("the match can't go on: {nonsense}")));
        }
        let world = World::new(&sim.rules.place(maps).map);
        let state = &mut sim.state;
        (state.maps, state.world) = (maps.clone(), world);
        (state.frame, state.round, state.rng) = (*frame, *round, rng.clone());
        state.phase = Phase::RoundOver { winner: None, frames_left: 0 };
        for (player, wins) in state.players.iter_mut().zip(wins) {
            (player.spider, player.wins) = (None, *wins);
        }
        state.spiders.clear();
        state.items.clear();
        state.burns.clear();
        sim.forget_events();
        Ok(sim)
    }
}
