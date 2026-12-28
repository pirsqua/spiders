//! Turns keys, gamepads and the mouse into moves in the menu.

use crate::controls::Device;
use crate::menu::Press;
use crate::menu_screen::ItemNode;
use bevy::clipboard::Clipboard;
use bevy::ecs::system::SystemParam;
use bevy::input::keyboard::{Key, KeyboardInput};
use bevy::prelude::*;
use bevy::ui::RelativeCursorPosition;
use bevy::window::CursorMoved;

/// Everything that people can use to move through the menu.
#[derive(SystemParam)]
pub struct Hands<'w, 's> {
    typed: MessageReader<'w, 's, KeyboardInput>,
    keys: Res<'w, ButtonInput<KeyCode>>,
    /// Whether a control key was down at the end of the last picture.
    control: Local<'s, bool>,
    moved: MessageReader<'w, 's, CursorMoved>,
    mouse: Res<'w, ButtonInput<MouseButton>>,
    pads: Query<'w, 's, (Entity, &'static Gamepad)>,
    /// Gamepads whose stick is pushed. The menu moves once for each push.
    pushed: Local<'s, Vec<Entity>>,
    items: Query<'w, 's, (&'static ItemNode, &'static RelativeCursorPosition)>,
    clipboard: ResMut<'w, Clipboard>,
}

impl Hands<'_, '_> {
    /// What everyone just did, and with what. `typing` says whether letters go
    /// into a text. Call it for every picture, so that old presses don't pile up.
    pub fn presses(&mut self, typing: bool) -> Vec<(Device, Press)> {
        let mut presses = Vec::new();
        let either_control = [KeyCode::ControlLeft, KeyCode::ControlRight];
        // Control and V can both be over within one picture, so what counts is
        // the order in which it happened.
        let mut control = *self.control;
        for event in self.typed.read() {
            if either_control.contains(&event.key_code) {
                control = event.state.is_pressed();
            }
            if !event.state.is_pressed() {
                continue;
            }
            let is_v =
                matches!(&event.logical_key, Key::Character(c) if c.eq_ignore_ascii_case("v"));
            if control && is_v {
                let text = self.clipboard.fetch_text().poll_result().and_then(Result::ok);
                presses.extend(text.map(Press::Paste));
            } else if !control {
                presses.extend(key_press(event, typing));
            }
        }
        *self.control = self.keys.any_pressed(either_control);
        // A mouse that lies still doesn't take the light away from the keys,
        // also not when the window opens right under it.
        let by_hand = |event: &CursorMoved| event.delta.is_some_and(|by| by != Vec2::ZERO);
        let moved = self.moved.read().filter(|event| by_hand(event)).count() > 0;
        let under = self.items.iter().find(|(_, mouse)| mouse.cursor_over());
        if let Some((ItemNode(item), _)) = under {
            presses.extend(moved.then_some(Press::Point(*item)));
            let clicked = self.mouse.just_pressed(MouseButton::Left);
            presses.extend(clicked.then_some(Press::Click(*item)));
        }
        let mut presses: Vec<_> =
            presses.into_iter().map(|press| (Device::KeyboardAndMouse, press)).collect();
        for (entity, pad) in &self.pads {
            let was_pushed = self.pushed.contains(&entity);
            let (is_pushed, by_pad) = pad_presses(pad, was_pushed);
            if is_pushed && !was_pushed {
                self.pushed.push(entity);
            } else if !is_pushed {
                self.pushed.retain(|other| *other != entity);
            }
            presses.extend(by_pad.into_iter().map(|press| (Device::Gamepad(entity), press)));
        }
        presses
    }

    /// While there's no menu: whether someone wants one.
    pub fn want_menu(&self) -> bool {
        self.keys.just_pressed(KeyCode::Escape)
            || self.pads.iter().any(|(_, pad)| pad.just_pressed(GamepadButton::Select))
    }

    /// After a match: whether someone wants to go on. Not with the jump
    /// buttons, because people still press those when a match ends.
    pub fn want_to_go_on(&self) -> bool {
        self.keys.just_pressed(KeyCode::Enter)
            || self.pads.iter().any(|(_, pad)| pad.just_pressed(GamepadButton::Start))
    }
}

fn key_press(event: &KeyboardInput, typing: bool) -> Vec<Press> {
    let press = match event.key_code {
        KeyCode::ArrowUp => Press::Up,
        KeyCode::ArrowDown | KeyCode::Tab => Press::Down,
        KeyCode::ArrowLeft => Press::Left,
        KeyCode::ArrowRight => Press::Right,
        KeyCode::Backspace => Press::Erase,
        // Holding one of these down must not run through several screens.
        KeyCode::Enter | KeyCode::NumpadEnter | KeyCode::Escape if event.repeat => return vec![],
        KeyCode::Enter | KeyCode::NumpadEnter => Press::Confirm { gamepad: false },
        KeyCode::Escape => Press::Back,
        KeyCode::Space if !typing && event.repeat => return vec![],
        KeyCode::Space if !typing => Press::Confirm { gamepad: false },
        _ => {
            let text = event.text.as_deref().unwrap_or_default();
            return text.chars().map(Press::Type).collect();
        }
    };
    vec![press]
}

/// Also says whether the stick is pushed right now.
fn pad_presses(pad: &Gamepad, was_pushed: bool) -> (bool, Vec<Press>) {
    let buttons = [
        (GamepadButton::DPadUp, Press::Up),
        (GamepadButton::DPadDown, Press::Down),
        (GamepadButton::DPadLeft, Press::Left),
        (GamepadButton::DPadRight, Press::Right),
        (GamepadButton::South, Press::Confirm { gamepad: true }),
        (GamepadButton::Start, Press::Confirm { gamepad: true }),
        (GamepadButton::East, Press::Back),
        (GamepadButton::Select, Press::Back),
        (GamepadButton::West, Press::Erase),
    ];
    let pressed = buttons.into_iter().filter(|(button, _)| pad.just_pressed(*button));
    let mut presses: Vec<Press> = pressed.map(|(_, press)| press).collect();

    let read = |axis| pad.get(axis).unwrap_or(0.0);
    let (x, y) = (read(GamepadAxis::LeftStickX), read(GamepadAxis::LeftStickY));
    // Letting go takes more than it took to push, so a shaky stick counts once.
    let is_pushed = x.abs().max(y.abs()) > if was_pushed { 0.35 } else { 0.6 };
    if is_pushed && !was_pushed {
        presses.push(match (x.abs() > y.abs(), x > 0.0, y > 0.0) {
            (true, true, _) => Press::Right,
            (true, false, _) => Press::Left,
            (false, _, true) => Press::Up,
            (false, _, false) => Press::Down,
        });
    }
    (is_pushed, presses)
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy::input::ButtonState;

    fn key(key_code: KeyCode, text: &str, repeat: bool) -> KeyboardInput {
        KeyboardInput {
            key_code,
            logical_key: Key::Character(text.into()),
            state: ButtonState::Pressed,
            text: Some(text.into()),
            repeat,
            window: Entity::PLACEHOLDER,
        }
    }

    #[test]
    fn space_picks_an_item_unless_someone_is_typing() {
        let space = key(KeyCode::Space, " ", false);
        assert_eq!(key_press(&space, false), [Press::Confirm { gamepad: false }]);
        assert_eq!(key_press(&space, true), [Press::Type(' ')]);
        assert_eq!(key_press(&key(KeyCode::Digit1, "1", true), true), [Press::Type('1')]);
    }

    #[test]
    fn holding_enter_picks_only_once() {
        assert_eq!(key_press(&key(KeyCode::Enter, "\r", false), true).len(), 1);
        assert_eq!(key_press(&key(KeyCode::Enter, "\r", true), true), []);
    }

    #[test]
    fn a_pushed_stick_moves_one_step() {
        let mut pad = Gamepad::default();
        let mut push = |y: f32, was_pushed| {
            pad.analog_mut().set(GamepadAxis::LeftStickY, y);
            pad_presses(&pad, was_pushed)
        };
        assert_eq!(push(-0.9, false), (true, vec![Press::Down]));
        assert_eq!(push(-0.5, true), (true, vec![]));
        assert_eq!(push(-0.1, true), (false, vec![]));
        assert_eq!(push(0.9, false), (true, vec![Press::Up]));
    }

    #[test]
    fn gamepad_buttons_pick_and_go_back() {
        let mut pad = Gamepad::default();
        pad.digital_mut().press(GamepadButton::South);
        assert_eq!(pad_presses(&pad, false).1, [Press::Confirm { gamepad: true }]);
        pad.digital_mut().clear();
        pad.digital_mut().press(GamepadButton::East);
        assert_eq!(pad_presses(&pad, false).1, [Press::Back]);
    }
}
