//! Gamepads that don't exist. A script plugs them in and presses their buttons,
//! to try out everything around a match: menus, joining, pausing, a battery that
//! runs out.
//!
//! They send the same raw messages as the driver of a real one, so everything
//! behind that is the real game. Only `script.rs` has any, and only until an
//! online match begins: from the lobby on they're all pulled out, because others
//! play in it too.

use bevy::ecs::system::SystemParam;
use bevy::input::gamepad::{
    GamepadConnection, GamepadConnectionEvent, RawGamepadAxisChangedEvent,
    RawGamepadButtonChangedEvent, RawGamepadEvent,
};
use bevy::prelude::*;
use harness::control::{Pad, PadButton};
use std::collections::BTreeMap;

#[derive(Default)]
pub struct PretendPads {
    /// Every one that was ever there, and whether it's plugged in. Like a real
    /// one, it's the same as before when it comes back.
    known: BTreeMap<usize, (Entity, bool)>,
    /// What the game doesn't know yet.
    news: Vec<(usize, Option<Pad>)>,
}

/// Where the driver of a real gamepad puts its messages.
#[derive(SystemParam)]
pub struct Driver<'w, 's> {
    commands: Commands<'w, 's>,
    connections: MessageWriter<'w, GamepadConnectionEvent>,
    changes: MessageWriter<'w, RawGamepadEvent>,
}

impl PretendPads {
    /// Holds this one like that until the next time. Nothing pulls it out.
    pub fn hold(&mut self, number: usize, pad: Option<Pad>) {
        self.news.push((number, pad));
    }

    pub fn pull_all_out(&mut self) {
        let there = self.known.iter().filter(|(_, (_, is_there))| *is_there);
        self.news = there.map(|(number, _)| (*number, None)).collect();
    }

    /// Whether the game has yet to hear about something.
    pub fn has_news(&self) -> bool {
        !self.news.is_empty()
    }

    /// The game reads this at the beginning of its next picture.
    pub fn send(&mut self, driver: &mut Driver) {
        for (number, pad) in self.news.drain(..) {
            let (entity, is_there) = self
                .known
                .entry(number)
                .or_insert_with(|| (driver.commands.spawn_empty().id(), false));
            if pad.is_some() != *is_there {
                *is_there = pad.is_some();
                driver.connect(*entity, number, *is_there);
            }
            if let Some(pad) = pad {
                driver.change(*entity, &pad);
            }
        }
    }
}

impl Driver<'_, '_> {
    fn connect(&mut self, gamepad: Entity, number: usize, is_there: bool) {
        let connection = match is_there {
            true => GamepadConnection::Connected {
                name: format!("Pretend gamepad {number}"),
                // Nobody has this one, so it's not mistaken for a real make.
                vendor_id: Some(0),
                product_id: Some(number as u16),
            },
            false => GamepadConnection::Disconnected,
        };
        let event = GamepadConnectionEvent { gamepad, connection };
        self.connections.write(event.clone());
        self.changes.write(event.into());
    }

    fn change(&mut self, gamepad: Entity, pad: &Pad) {
        for (_, button) in PadButton::ALL {
            let value = if pad.hold.contains(&button) { 1.0 } else { 0.0 };
            let button = bevy_button(button);
            self.changes.write(RawGamepadButtonChangedEvent { gamepad, button, value }.into());
        }
        let axes = [
            (GamepadAxis::LeftStickX, pad.left.x),
            (GamepadAxis::LeftStickY, pad.left.y),
            (GamepadAxis::RightStickX, pad.right.x),
            (GamepadAxis::RightStickY, pad.right.y),
        ];
        for (axis, value) in axes {
            self.changes.write(RawGamepadAxisChangedEvent { gamepad, axis, value }.into());
        }
    }
}

/// Bevy calls the bumpers triggers, and the triggers second ones.
fn bevy_button(button: PadButton) -> GamepadButton {
    match button {
        PadButton::A => GamepadButton::South,
        PadButton::B => GamepadButton::East,
        PadButton::X => GamepadButton::West,
        PadButton::Y => GamepadButton::North,
        PadButton::LB => GamepadButton::LeftTrigger,
        PadButton::RB => GamepadButton::RightTrigger,
        PadButton::LT => GamepadButton::LeftTrigger2,
        PadButton::RT => GamepadButton::RightTrigger2,
        PadButton::Start => GamepadButton::Start,
        PadButton::Select => GamepadButton::Select,
        PadButton::Up => GamepadButton::DPadUp,
        PadButton::Down => GamepadButton::DPadDown,
        PadButton::Left => GamepadButton::DPadLeft,
        PadButton::Right => GamepadButton::DPadRight,
    }
}
