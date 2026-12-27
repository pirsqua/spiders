//! Who plays with what, and what they're pressing.

use bevy::prelude::*;
use sim::{Buttons, Input};

/// The mouse aims from the spider, the right stick just points.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum Device {
    KeyboardAndMouse,
    Gamepad(Entity),
}

/// The devices that joined, in player order.
#[derive(Resource, Default)]
pub struct Seats {
    pub devices: Vec<Device>,
    /// Where each player aimed last, for when the stick is let go.
    aims: Vec<u16>,
}

/// The sim can take more. The game is meant for up to four.
pub const MOST_PLAYERS: usize = 4;

impl Seats {
    /// Gives a seat to every device that just pressed its jump button.
    pub fn join(&mut self, keys: &ButtonInput<KeyCode>, pads: &Query<(Entity, &Gamepad)>) {
        let mut pressed = Vec::new();
        if keys.just_pressed(KeyCode::Space) || keys.just_pressed(KeyCode::Enter) {
            pressed.push(Device::KeyboardAndMouse);
        }
        for (entity, pad) in pads {
            if pad.just_pressed(GamepadButton::South) || pad.just_pressed(GamepadButton::Start) {
                pressed.push(Device::Gamepad(entity));
            }
        }
        for device in pressed {
            if !self.devices.contains(&device) && self.devices.len() < MOST_PLAYERS {
                self.devices.push(device);
                self.aims.push(0);
            }
        }
    }

    /// One input per player. Seats that nobody took do nothing.
    pub fn read(
        &mut self,
        players: usize,
        keys: &ButtonInput<KeyCode>,
        mouse: &ButtonInput<MouseButton>,
        pads: &Query<(Entity, &Gamepad)>,
        from_spider_to_mouse: impl Fn(usize) -> Option<sim::Vec2>,
    ) -> Vec<Input> {
        // Someone who isn't there holds the blade up, so that you can see it.
        let mut inputs = vec![Input { aim: sim::AIM_STEPS / 4, ..Input::default() }; players];
        for (player, device) in self.devices.iter().enumerate().take(players) {
            let input = match device {
                Device::KeyboardAndMouse => {
                    let aim = from_spider_to_mouse(player).unwrap_or_default();
                    read_keyboard(keys, mouse, aim, self.aims[player])
                }
                Device::Gamepad(entity) => {
                    let Ok((_, pad)) = pads.get(*entity) else { continue };
                    read_gamepad(pad, self.aims[player])
                }
            };
            self.aims[player] = input.aim;
            inputs[player] = input;
        }
        inputs
    }
}

fn read_keyboard(
    keys: &ButtonInput<KeyCode>,
    mouse: &ButtonInput<MouseButton>,
    aim: sim::Vec2,
    previous_aim: u16,
) -> Input {
    let axis = |less: [KeyCode; 2], more: [KeyCode; 2]| {
        f32::from(keys.any_pressed(more)) - f32::from(keys.any_pressed(less))
    };
    let movement = sim::Vec2::new(
        axis([KeyCode::KeyA, KeyCode::ArrowLeft], [KeyCode::KeyD, KeyCode::ArrowRight]),
        axis([KeyCode::KeyS, KeyCode::ArrowDown], [KeyCode::KeyW, KeyCode::ArrowUp]),
    );
    let web = mouse.pressed(MouseButton::Left) || keys.pressed(KeyCode::ShiftLeft);
    let buttons = pressed(Buttons::JUMP, keys.pressed(KeyCode::Space))
        | pressed(Buttons::WEB, web)
        | pressed(Buttons::USE, mouse.pressed(MouseButton::Right));
    Input::from_sticks(movement, aim, previous_aim, buttons)
}

fn read_gamepad(pad: &Gamepad, previous_aim: u16) -> Input {
    let stick = |x, y| {
        let read = |axis| pad.get(axis).unwrap_or(0.0);
        sim::Vec2::new(read(x), read(y))
    };
    let mut movement = stick(GamepadAxis::LeftStickX, GamepadAxis::LeftStickY);
    let dpad = |less, more| f32::from(pad.pressed(more)) - f32::from(pad.pressed(less));
    movement.x += dpad(GamepadButton::DPadLeft, GamepadButton::DPadRight);
    movement.y += dpad(GamepadButton::DPadDown, GamepadButton::DPadUp);
    let aim = stick(GamepadAxis::RightStickX, GamepadAxis::RightStickY);

    let jump = [GamepadButton::LeftTrigger, GamepadButton::LeftTrigger2, GamepadButton::South];
    let web = [GamepadButton::RightTrigger, GamepadButton::RightTrigger2];
    let buttons =
        pressed(Buttons::JUMP, pad.any_pressed(jump)) | pressed(Buttons::WEB, pad.any_pressed(web));
    Input::from_sticks(movement, aim, previous_aim, buttons)
}

fn pressed(button: u16, is_pressed: bool) -> u16 {
    if is_pressed { button } else { 0 }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pad(buttons: &[GamepadButton], axes: &[(GamepadAxis, f32)]) -> Gamepad {
        let mut pad = Gamepad::default();
        for button in buttons {
            pad.digital_mut().press(*button);
        }
        for (axis, value) in axes {
            pad.analog_mut().set(*axis, *value);
        }
        pad
    }

    #[test]
    fn a_gamepad_moves_aims_jumps_and_shoots() {
        let pad = pad(
            &[GamepadButton::RightTrigger, GamepadButton::LeftTrigger],
            &[(GamepadAxis::LeftStickX, -1.0), (GamepadAxis::RightStickY, 1.0)],
        );
        let input = read_gamepad(&pad, 0);
        assert_eq!((input.move_x, input.move_y), (-127, 0));
        assert_eq!(input.aim, sim::AIM_STEPS / 4);
        assert!(input.holds(Buttons::WEB) && input.holds(Buttons::JUMP));
    }

    #[test]
    fn a_right_stick_at_rest_keeps_the_aim() {
        assert_eq!(read_gamepad(&pad(&[], &[]), 300).aim, 300);
    }

    #[test]
    fn the_keyboard_and_mouse_work_too() {
        let mut keys = ButtonInput::default();
        let mut mouse = ButtonInput::default();
        keys.press(KeyCode::KeyD);
        keys.press(KeyCode::KeyW);
        keys.press(KeyCode::Space);
        mouse.press(MouseButton::Left);
        let input = read_keyboard(&keys, &mouse, sim::Vec2::new(-5.0, 0.0), 0);
        assert_eq!(input.move_x, input.move_y);
        assert!(input.move_x > 80, "diagonal, but not faster than straight");
        assert_eq!(input.aim, sim::AIM_STEPS / 2);
        assert!(input.holds(Buttons::WEB) && input.holds(Buttons::JUMP));
    }
}
