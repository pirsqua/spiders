//! Turns keys, gamepads and the mouse into moves in the menu, and finds the few
//! buttons that mean something besides playing while a match runs.

use crate::Clock;
use crate::again::Pressed;
use crate::controls::Device;
use crate::hints::Tool;
use crate::menu::{Press, Screen};
use crate::menu_screen::ItemNode;
use bevy::clipboard::Clipboard;
use bevy::ecs::system::SystemParam;
use bevy::input::keyboard::{Key, KeyboardInput};
use bevy::prelude::*;
use bevy::ui::RelativeCursorPosition;
use bevy::window::CursorMoved;

/// Whoever holds a stick or an arrow moves again after this many seconds, and
/// then again and again. It's about what keyboards do.
const FIRST_REPEAT: f32 = 0.4;
const NEXT_REPEAT: f32 = 0.11;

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
    /// What each gamepad holds down in the menu.
    held: Local<'s, Vec<(Entity, Held)>>,
    /// The screen in the last picture.
    screen: Local<'s, Option<Screen>>,
    /// What was used last, once something was.
    tool: Local<'s, Option<Tool>>,
    items: Query<'w, 's, (&'static ItemNode, &'static RelativeCursorPosition)>,
    clipboard: ResMut<'w, Clipboard>,
    clock: Res<'w, Clock>,
    window: Query<'w, 's, &'static Window>,
    /// Whether the window had the focus in the last picture.
    had_focus: Local<'s, bool>,
}

/// A button that says something while a match runs, besides playing.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum Knob {
    /// Space or A. It's also the button to jump, so it only counts from someone
    /// who doesn't play yet.
    Jump,
    /// Enter or Start.
    Start,
    /// Escape or Select.
    Menu,
    /// B.
    Back,
}

impl Hands<'_, '_> {
    /// What everyone just did, and with what. `typing` says whether letters go
    /// into a text. Call it for every picture, so that old presses don't pile up.
    pub fn presses(&mut self, screen: &Screen, typing: bool) -> Vec<(Device, Press)> {
        let mut presses = Vec::new();
        let either_control = [KeyCode::ControlLeft, KeyCode::ControlRight];
        // Control and V can both be over within one picture, so what counts is
        // the order in which it happened.
        let mut control = *self.control;
        let mut uses_keyboard = false;
        for event in self.typed.read() {
            if either_control.contains(&event.key_code) {
                control = event.state.is_pressed();
            }
            if !event.state.is_pressed() {
                continue;
            }
            uses_keyboard = true;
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
        let ways = self.moved.read().filter_map(|event| event.delta).map(Vec2::length);
        let way = ways.fold(0.0, f32::max);
        let clicked = self.mouse.just_pressed(MouseButton::Left);
        let under = self.items.iter().find(|(_, mouse)| mouse.cursor_over());
        if let Some((ItemNode(item), _)) = under {
            presses.extend((way > 0.0).then_some(Press::Point(*item)));
            presses.extend(clicked.then_some(Press::Click(*item)));
        }
        // One that trembles because someone sits down on the couch isn't used.
        uses_keyboard |= clicked || way > 3.0;
        let mut presses: Vec<_> =
            presses.into_iter().map(|press| (Device::KeyboardAndMouse, press)).collect();

        let is_new_screen = self.screen.as_ref() != Some(screen);
        if is_new_screen {
            *self.screen = Some(screen.clone());
        }
        let mut used = uses_keyboard.then_some(Tool::Keyboard);
        self.held.retain(|(entity, _)| self.pads.contains(*entity));
        for (entity, pad) in &self.pads {
            if self.held.iter().all(|(other, _)| *other != entity) {
                self.held.push((entity, Held::default()));
            }
            let Some((_, held)) = self.held.iter_mut().find(|(other, _)| *other == entity) else {
                continue;
            };
            if is_new_screen {
                held.stop_repeating();
            }
            let by_pad = pad_presses(pad, held, self.clock.seconds);
            if pad.get_just_pressed().next().is_some() || pad.left_stick().length() > 0.6 {
                used = Some(Tool::of(pad));
            }
            presses.extend(by_pad.into_iter().map(|press| (Device::Gamepad(entity), press)));
        }
        *self.tool = used.or(*self.tool);
        presses
    }

    /// What was used last. In the beginning, that's a gamepad if there is one.
    pub fn tool(&self) -> Tool {
        let any = || self.pads.iter().next().map(|(_, pad)| Tool::of(pad));
        self.tool.or_else(any).unwrap_or_default()
    }

    pub fn pads(&self) -> Vec<(Entity, &Gamepad)> {
        self.pads.iter().collect()
    }

    /// While a match runs: what was pressed that isn't only for playing.
    pub fn knobs(&self) -> Vec<(Device, Knob)> {
        const KEYS: [(KeyCode, Knob); 4] = [
            (KeyCode::Space, Knob::Jump),
            (KeyCode::Enter, Knob::Start),
            (KeyCode::NumpadEnter, Knob::Start),
            (KeyCode::Escape, Knob::Menu),
        ];
        const BUTTONS: [(GamepadButton, Knob); 4] = [
            (GamepadButton::South, Knob::Jump),
            (GamepadButton::Start, Knob::Start),
            (GamepadButton::Select, Knob::Menu),
            (GamepadButton::East, Knob::Back),
        ];
        let keys = KEYS.iter().filter(|(key, _)| self.keys.just_pressed(*key));
        let mut knobs: Vec<_> = keys.map(|(_, knob)| (Device::KeyboardAndMouse, *knob)).collect();
        for (entity, pad) in &self.pads {
            let pressed = BUTTONS.iter().filter(|(button, _)| pad.just_pressed(*button));
            knobs.extend(pressed.map(|(_, knob)| (Device::Gamepad(entity), *knob)));
        }
        knobs
    }

    /// While a match runs: whether anybody pressed anything. Keys that are about the
    /// window don't count, and neither does letting go or a button that stays down.
    pub fn pressed(&self) -> Pressed {
        const PLAY_KEYS: [KeyCode; 13] = [
            KeyCode::KeyW,
            KeyCode::KeyA,
            KeyCode::KeyS,
            KeyCode::KeyD,
            KeyCode::ArrowUp,
            KeyCode::ArrowLeft,
            KeyCode::ArrowDown,
            KeyCode::ArrowRight,
            KeyCode::KeyE,
            KeyCode::KeyQ,
            KeyCode::KeyF,
            KeyCode::Space,
            KeyCode::ShiftLeft,
        ];
        const PLAY_BUTTONS: [GamepadButton; 10] = [
            GamepadButton::South,
            GamepadButton::West,
            GamepadButton::LeftTrigger,
            GamepadButton::LeftTrigger2,
            GamepadButton::RightTrigger,
            GamepadButton::RightTrigger2,
            GamepadButton::DPadUp,
            GamepadButton::DPadLeft,
            GamepadButton::DPadDown,
            GamepadButton::DPadRight,
        ];
        const NOT_FOR_US: [KeyCode; 9] = [
            KeyCode::F1,
            KeyCode::F11,
            KeyCode::AltLeft,
            KeyCode::AltRight,
            KeyCode::ControlLeft,
            KeyCode::ControlRight,
            KeyCode::SuperLeft,
            KeyCode::SuperRight,
            KeyCode::PrintScreen,
        ];
        let keys = self.keys.get_just_pressed().filter(|key| !NOT_FOR_US.contains(key));
        let plays = self.mouse.get_just_pressed().map(|_| true);
        let plays = plays.chain(keys.map(|key| PLAY_KEYS.contains(key)));
        let pads = self.pads.iter().flat_map(|(_, pad)| pad.get_just_pressed());
        plays.chain(pads.map(|button| PLAY_BUTTONS.contains(button))).fold(
            Pressed::default(),
            |pressed, plays| Pressed { any: true, other: pressed.other || !plays },
        )
    }

    /// Whether another window has just come to the front. Call it for every
    /// picture.
    pub fn lost_focus(&mut self) -> bool {
        let has_focus = self.window.iter().any(|window| window.focused);
        std::mem::replace(&mut *self.had_focus, has_focus) && !has_focus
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

/// What a gamepad holds down in the menu, to do it again after a while.
#[derive(Debug, Default)]
struct Held {
    press: Option<Press>,
    /// Seconds until it counts again.
    again_in: f32,
}

impl Held {
    /// Someone held the stick when the screen changed. They meant the old one.
    fn stop_repeating(&mut self) {
        self.again_in = f32::INFINITY;
    }

    /// Whether this counts now: when it's new, and then again and again.
    fn counts(&mut self, press: Option<Press>, is_new: bool, seconds: f32) -> bool {
        if is_new || self.press != press {
            (self.press, self.again_in) = (press, FIRST_REPEAT);
            return self.press.is_some();
        }
        self.again_in -= seconds;
        let counts = self.press.is_some() && self.again_in <= 0.0;
        if counts {
            self.again_in = NEXT_REPEAT;
        }
        counts
    }
}

fn pad_presses(pad: &Gamepad, held: &mut Held, seconds: f32) -> Vec<Press> {
    let buttons = [
        (GamepadButton::South, Press::Confirm { gamepad: true }),
        (GamepadButton::Start, Press::Start),
        (GamepadButton::East, Press::Back),
        (GamepadButton::Select, Press::Back),
    ];
    let pressed = buttons.into_iter().filter(|(button, _)| pad.just_pressed(*button));
    let mut presses: Vec<Press> = pressed.map(|(_, press)| press).collect();

    // These go on for as long as they're held.
    let arrows = [
        (GamepadButton::DPadUp, Press::Up),
        (GamepadButton::DPadDown, Press::Down),
        (GamepadButton::DPadLeft, Press::Left),
        (GamepadButton::DPadRight, Press::Right),
        (GamepadButton::West, Press::Erase),
        (GamepadButton::North, Press::Upper),
    ];
    let is_down = |button| pad.pressed(button) || pad.just_pressed(button);
    let arrow = arrows.into_iter().find(|(button, _)| is_down(*button));
    let is_new = arrow.as_ref().is_some_and(|(button, _)| pad.just_pressed(*button));
    let press = arrow.map(|(_, press)| press).or_else(|| stick(pad, held.press.as_ref()));
    if held.counts(press.clone(), is_new, seconds) {
        presses.extend(press);
    }
    presses
}

/// Where the stick is pushed, if it is. Letting go takes more than it took to
/// push, so that a shaky stick counts once.
fn stick(pad: &Gamepad, last: Option<&Press>) -> Option<Press> {
    let Vec2 { x, y } = pad.left_stick();
    let ways = [(Press::Up, y), (Press::Down, -y), (Press::Left, -x), (Press::Right, x)];
    if let Some((way, _)) = ways.iter().find(|(way, by)| Some(way) == last && *by > 0.35) {
        return Some(way.clone());
    }
    let (way, by) = ways.into_iter().max_by(|(_, a), (_, b)| a.total_cmp(b))?;
    (by > 0.6).then_some(way)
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

    /// A gamepad in the menu, picture after picture.
    #[derive(Default)]
    struct Try {
        pad: Gamepad,
        held: Held,
    }

    impl Try {
        fn push(&mut self, x: f32, y: f32) -> Vec<Press> {
            self.pad.analog_mut().set(GamepadAxis::LeftStickX, x);
            self.pad.analog_mut().set(GamepadAxis::LeftStickY, y);
            self.wait(0.016)
        }

        fn wait(&mut self, seconds: f32) -> Vec<Press> {
            let presses = pad_presses(&self.pad, &mut self.held, seconds);
            self.pad.digital_mut().clear();
            presses
        }
    }

    #[test]
    fn a_pushed_stick_moves_one_step() {
        let mut hand = Try::default();
        assert_eq!(hand.push(0.0, -0.9), [Press::Down]);
        assert_eq!(hand.push(0.0, -0.5), []);
        assert_eq!(hand.push(0.7, -0.5), [], "still down, although more to the side");
        assert_eq!(hand.push(0.0, -0.1), []);
        assert_eq!(hand.push(0.0, 0.9), [Press::Up]);
        assert_eq!(hand.push(0.9, 0.0), [Press::Right]);
    }

    #[test]
    fn holding_an_arrow_or_the_stick_goes_on() {
        let mut hand = Try::default();
        hand.pad.digital_mut().press(GamepadButton::DPadDown);
        assert_eq!(hand.wait(0.016), [Press::Down]);
        assert_eq!(hand.wait(0.3), []);
        assert_eq!(hand.wait(0.11), [Press::Down]);
        assert_eq!(hand.wait(0.05), []);
        assert_eq!(hand.wait(0.07), [Press::Down]);
        // On the next screen it counts after letting go.
        hand.held.stop_repeating();
        assert_eq!(hand.wait(5.0), []);
        hand.pad.digital_mut().release(GamepadButton::DPadDown);
        assert_eq!(hand.wait(0.016), []);
        assert_eq!(hand.push(0.0, -1.0), [Press::Down]);
        assert_eq!(hand.wait(0.5), [Press::Down]);
    }

    #[test]
    fn gamepad_buttons_pick_and_go_back() {
        let buttons = [
            (GamepadButton::South, Press::Confirm { gamepad: true }),
            (GamepadButton::Start, Press::Start),
            (GamepadButton::East, Press::Back),
            (GamepadButton::West, Press::Erase),
        ];
        for (button, press) in buttons {
            let mut hand = Try::default();
            hand.pad.digital_mut().press(button);
            assert_eq!(hand.wait(0.016), [press]);
        }
    }
}
