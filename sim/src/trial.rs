//! A short match with made-up inputs. Two builds can have the same version
//! number and still differ in the rules. Comparing its result notices that,
//! before an online match and before watching a replay.

use crate::{Buttons, GameData, Input, MatchConfig, SetupError, Sim};
use alloc::vec;

/// Long enough to land, crawl, swing and leap. It takes a few milliseconds.
const FRAMES: u32 = 240;

/// Plays a few seconds with this setup and returns the hash at the end.
pub fn trial_match(config: &MatchConfig, data: &GameData) -> Result<u64, SetupError> {
    let mut sim = Sim::new(config, data)?;
    let mut number = config.seed | 1;
    let mut inputs = vec![Input::default(); config.players.len()];
    for frame in 0..FRAMES {
        for input in &mut inputs {
            if frame.is_multiple_of(12) {
                number = number.wrapping_mul(0x5851_f42d_4c95_7f2d).wrapping_add(1);
                *input = Input::from_bytes(number.rotate_left(29).to_le_bytes());
                input.buttons &= Buttons::JUMP | Buttons::WEB | Buttons::USE;
            }
        }
        sim.step(&inputs);
    }
    Ok(sim.hash())
}
