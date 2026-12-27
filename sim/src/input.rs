//! What one player does in one frame: six bytes. This is all that goes over
//! the network and into a replay.

use crate::{Vec2, math};
use serde::{Deserialize, Serialize};

/// The number of directions `aim` can point in. Coarser aim also means fewer
/// wrong guesses about the other players online.
pub const AIM_STEPS: u16 = 1024;

/// Names for the bits in [`Input::buttons`].
pub struct Buttons;

impl Buttons {
    pub const JUMP: u16 = 1 << 0;
    /// Press to shoot a web, hold to reel in, release to let go.
    pub const WEB: u16 = 1 << 1;
    /// Fires a gun, later. The blade doesn't need it.
    pub const USE: u16 = 1 << 2;
    pub const THROW: u16 = 1 << 3;
    pub const GRAB: u16 = 1 << 4;
    /// This player has left. It travels as an input so that a replay shows the
    /// same thing.
    pub const LEFT: u16 = 1 << 15;
}

#[derive(Copy, Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Input {
    /// Left stick, from -127 to 127.
    pub move_x: i8,
    pub move_y: i8,
    /// Where the right stick points, counted counterclockwise from "right".
    pub aim: u16,
    pub buttons: u16,
}

impl Input {
    /// Rounds two sticks to what the sim uses. `aim` keeps the old direction
    /// when the right stick is near its center.
    pub fn from_sticks(movement: Vec2, aim: Vec2, previous_aim: u16, buttons: u16) -> Self {
        let movement = math::limit(movement, 1.0);
        let aim = if math::length(aim) > 0.35 {
            let turns = libm::atan2f(aim.y, aim.x) / core::f32::consts::TAU;
            let step = libm::roundf(turns * f32::from(AIM_STEPS)) as i32;
            step.rem_euclid(i32::from(AIM_STEPS)) as u16
        } else {
            previous_aim
        };
        Input {
            move_x: libm::roundf(movement.x * 127.0) as i8,
            move_y: libm::roundf(movement.y * 127.0) as i8,
            aim,
            buttons,
        }
    }

    pub fn holds(&self, button: u16) -> bool {
        self.buttons & button != 0
    }

    pub(crate) fn stick(&self) -> Vec2 {
        let stick = Vec2::new(f32::from(self.move_x), f32::from(self.move_y)) / 127.0;
        if math::length(stick) < 0.15 { Vec2::ZERO } else { math::limit(stick, 1.0) }
    }

    pub(crate) fn aim_direction(&self) -> Vec2 {
        let turn = f32::from(self.aim % AIM_STEPS) / f32::from(AIM_STEPS);
        math::direction(turn * core::f32::consts::TAU)
    }

    pub fn to_bytes(self) -> [u8; 6] {
        let [a0, a1] = self.aim.to_le_bytes();
        let [b0, b1] = self.buttons.to_le_bytes();
        [self.move_x as u8, self.move_y as u8, a0, a1, b0, b1]
    }

    pub fn from_bytes(b: [u8; 6]) -> Self {
        Input {
            move_x: b[0] as i8,
            move_y: b[1] as i8,
            aim: u16::from_le_bytes([b[2], b[3]]),
            buttons: u16::from_le_bytes([b[4], b[5]]),
        }
    }
}
