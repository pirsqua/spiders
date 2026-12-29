//! What to press. Every screen shows the thing that someone used last: the
//! keyboard, or a gamepad with what's on its own buttons. `look.rs` draws them.

use crate::controls::{Device, Seats};
use crate::menu::{Item, Menu, Screen};
use bevy::prelude::*;

/// What was used last.
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq)]
pub enum Tool {
    #[default]
    Keyboard,
    /// Also the Steam Deck, and everything that nobody recognizes.
    Xbox,
    PlayStation,
    Nintendo,
}

impl Tool {
    pub fn of(pad: &Gamepad) -> Self {
        // The numbers under which these companies build things for USB.
        match pad.vendor_id() {
            Some(0x054c) => Tool::PlayStation,
            Some(0x057e) => Tool::Nintendo,
            _ => Tool::Xbox,
        }
    }

    pub fn is_gamepad(self) -> bool {
        self != Tool::Keyboard
    }

    /// What this gamepad calls the button that has this name on an Xbox one.
    /// It's about the place: the lower one of four is A, a cross, or a B.
    pub fn button(self, xbox: &'static str) -> &'static str {
        const NAMES: [(&str, &str, &str); 9] = [
            ("A", "Cross", "B"),
            ("B", "Circle", "A"),
            ("X", "Square", "Y"),
            ("Start", "Options", "+"),
            ("Select", "Share", "-"),
            ("LB", "L1", "L"),
            ("RB", "R1", "R"),
            ("LT", "L2", "ZL"),
            ("RT", "R2", "ZR"),
        ];
        let Some((_, playstation, nintendo)) = NAMES.iter().find(|(name, ..)| *name == xbox) else {
            return xbox;
        };
        match self {
            Tool::PlayStation => playstation,
            Tool::Nintendo => nintendo,
            Tool::Keyboard | Tool::Xbox => xbox,
        }
    }

    /// The same button, to draw.
    fn drawn(self, xbox: &'static str) -> Button {
        let name = self.button(xbox);
        match xbox {
            "A" | "B" | "X" | "Y" => Button::Round(name),
            "LB" | "RB" => Button::Bumper(name),
            "LT" | "RT" => Button::Trigger(name),
            _ => Button::Small(name),
        }
    }

    /// The button for this, on whatever was used last.
    fn either(self, key: &'static str, xbox: &'static str) -> Button {
        if self.is_gamepad() { self.drawn(xbox) } else { Button::Key(key) }
    }
}

/// Something to press, by its shape. The words are what's written on it.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum Button {
    Key(&'static str),
    /// One of the four on the right side of a gamepad.
    Round(&'static str),
    /// The upper one behind each corner.
    Bumper(&'static str),
    /// The lower one.
    Trigger(&'static str),
    /// The ones in the middle, like Start.
    Small(&'static str),
    Stick(&'static str),
    Mouse(Side),
}

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum Side {
    Left,
    Right,
    /// Moving it, not clicking.
    Whole,
}

/// Buttons, and what they do. If there are several, each of them does it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Hint {
    pub buttons: Vec<Button>,
    pub does: String,
    /// More about it, where there's room.
    pub how: &'static str,
}

fn hint(buttons: impl IntoIterator<Item = Button>, does: impl Into<String>) -> Hint {
    Hint { buttons: buttons.into_iter().collect(), does: does.into(), how: "" }
}

/// Under every screen of the menu.
pub fn in_menu(menu: &Menu, tool: Tool) -> Vec<Hint> {
    let (ok, back) = (tool.either("Enter", "A"), tool.either("Esc", "B"));
    let choose = match tool.is_gamepad() {
        true => hint([Button::Stick("L")], "choose"),
        false => hint([Button::Key("Arrows"), Button::Mouse(Side::Whole)], "choose"),
    };
    let ok = |does: &str| hint([ok], does);
    let back = |does: &str| hint([back], does);
    match menu.screen() {
        Screen::Closed => vec![],
        Screen::Start if tool.is_gamepad() => vec![choose, ok("go")],
        Screen::Start => vec![choose, ok("go"), hint([Button::Key("F11")], "full screen")],
        Screen::Form(_) => match (menu.lit(), tool.is_gamepad()) {
            (Some(Item::Address | Item::Name), true) => vec![ok("write"), choose, back("back")],
            (Some(Item::Address), false) => {
                vec![hint([Button::Key("Ctrl + V")], "or type it"), ok("next"), back("back")]
            }
            (Some(Item::Name), false) => {
                vec![hint([], "Type a name"), ok("next"), back("back")]
            }
            _ => vec![choose, ok("go"), back("back")],
        },
        Screen::Keypad | Screen::Letters(_) if tool.is_gamepad() => vec![
            ok("write"),
            hint([tool.drawn("X")], "delete"),
            hint([tool.drawn("Start")], "done"),
            back("back"),
        ],
        Screen::Keypad | Screen::Letters(_) => {
            vec![hint([], "Type it, or"), choose, ok("write"), back("back")]
        }
        Screen::Replays => vec![choose, ok("watch"), back("back")],
        Screen::JoinHere | Screen::Players(_) => {
            vec![hint([tool.either("Space", "A")], "again to go on"), back("leave, or back")]
        }
        Screen::Paused => {
            vec![choose, ok("go"), hint([tool.either("Esc", "Start")], "play on")]
        }
        Screen::Leave => vec![choose, ok("go"), back("keep playing")],
        Screen::Lobby(_) if menu.lit().is_none() => vec![back("leave")],
        Screen::Lobby(_) => vec![ok("go"), back("leave")],
        Screen::Over(_) => vec![choose, ok("go"), back("back to the menu")],
    }
}

/// How a player gets another head.
pub fn change_head(tool: Tool) -> Hint {
    let turn = if tool.is_gamepad() { Button::Stick("L") } else { Button::Key("Arrows") };
    hint([turn], "another head")
}

/// How somebody who isn't playing yet gets in.
pub fn join(tool: Tool, does: impl Into<String>) -> Hint {
    hint([tool.drawn("A"), Button::Key("Space")], does)
}

/// Everything there is to press in a fight, on all of these.
pub fn controls(tools: &[Tool]) -> Vec<Hint> {
    let all = |does: &str, how, keys: &[Button], pad: fn(Tool) -> Vec<Button>| {
        let mut buttons = Vec::new();
        for tool in [Tool::Xbox, Tool::PlayStation, Tool::Nintendo, Tool::Keyboard] {
            if tools.contains(&tool) {
                buttons.extend(if tool.is_gamepad() { pad(tool) } else { keys.to_vec() });
            }
        }
        // The sticks are the same on all of them.
        let mut only_once: Vec<Button> = Vec::new();
        for button in buttons {
            if !only_once.contains(&button) {
                only_once.push(button);
            }
        }
        Hint { buttons: only_once, does: does.into(), how }
    };
    let clicks = [Button::Mouse(Side::Left), Button::Mouse(Side::Right)];
    vec![
        all("move", "and aim the web", &[Button::Key("W A S D")], |_| vec![Button::Stick("L")]),
        all("jump", "", &[Button::Key("Space")], |tool| vec![tool.drawn("LB")]),
        all("aim", "the blade", &[Button::Mouse(Side::Whole)], |_| vec![Button::Stick("R")]),
        all("web", "hold it to get pulled in,\nlet go to fly", &clicks, |tool| {
            vec![tool.drawn("RB")]
        }),
        all("leap", "hold it to charge,\nlet go to shoot forward", &[Button::Key("E")], |tool| {
            vec![tool.drawn("RT")]
        }),
        all("pause", "", &[Button::Key("Esc")], |tool| vec![tool.drawn("Start")]),
    ]
}

/// The mouse has a button more than a gamepad needs.
pub fn clicks() -> Vec<Hint> {
    vec![
        hint([Button::Mouse(Side::Left)], "web where the keys point"),
        hint([Button::Mouse(Side::Right)], "web to the mouse"),
    ]
}

/// Under a match on this computer. The buttons only show until everyone has had
/// a round to learn them.
pub fn in_match(seats: &Seats, tools: &[Tool], players: usize, is_first_round: bool) -> Vec<Hint> {
    let mut hints = if is_first_round { controls(tools) } else { Vec::new() };
    for hint in &mut hints {
        if hint.does == "web" || hint.does == "leap" {
            hint.does += " (hold)";
        }
    }
    let playing = seats.devices.len();
    if playing < players {
        let color = crate::shown::name_and_color(playing).0;
        hints.push(join(Tool::Xbox, format!("join as {color}")));
    }
    hints
}

/// The gamepads and keyboards that people play with.
pub fn tools(seats: &Seats, pads: &Query<&Gamepad>) -> Vec<Tool> {
    let tool = |device: &Device| match device {
        Device::KeyboardAndMouse => Some(Tool::Keyboard),
        Device::Gamepad(entity) => pads.get(*entity).ok().map(Tool::of),
    };
    seats.devices.iter().filter_map(tool).collect()
}

/// When a match on this computer is won.
pub fn after_match(tool: Tool) -> Vec<Hint> {
    vec![
        hint([tool.either("Enter", "Start")], "play again"),
        hint([tool.either("Esc", "B")], "back to the menu"),
    ]
}

/// When an online match is over.
pub fn to_the_lobby(tool: Tool, seconds: impl std::fmt::Display) -> Vec<Hint> {
    let does = format!("to the lobby, which opens in {seconds} s");
    vec![hint([tool.either("Enter", "Start")], does)]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn buttons_have_the_name_that_is_on_them() {
        assert_eq!(Tool::Xbox.button("LB"), "LB");
        assert_eq!(Tool::PlayStation.button("RT"), "R2");
        // The lower one of the four.
        assert_eq!(Tool::Nintendo.button("A"), "B");
        assert_eq!(Tool::PlayStation.button("Left"), "Left", "the arrows are the same on all");
        assert_eq!(Tool::of(&Gamepad::default()), Tool::Xbox);
    }

    #[test]
    fn every_screen_says_how_to_go_on() {
        let mut menu = Menu::new("Sam", "");
        let button = |menu: &Menu, tool, does: &str| {
            let hints = in_menu(menu, tool);
            hints.iter().find(|hint| hint.does == does).map(|hint| hint.buttons[0])
        };
        assert_eq!(button(&menu, Tool::Keyboard, "go"), Some(Button::Key("Enter")));
        assert_eq!(button(&menu, Tool::Xbox, "go"), Some(Button::Round("A")));
        menu.show(Screen::Paused);
        let play_on = button(&menu, Tool::PlayStation, "play on");
        assert_eq!(play_on, Some(Button::Small("Options")));
        menu.show(Screen::Closed);
        assert_eq!(in_menu(&menu, Tool::Xbox), []);
    }

    #[test]
    fn everyone_finds_their_own_buttons() {
        let hints = controls(&[Tool::Keyboard, Tool::PlayStation, Tool::Xbox]);
        let buttons = |does| &hints.iter().find(|hint| hint.does == does).unwrap().buttons;
        let jump = [Button::Bumper("LB"), Button::Bumper("L1"), Button::Key("Space")];
        assert_eq!(*buttons("jump"), jump);
        assert_eq!(*buttons("move"), [Button::Stick("L"), Button::Key("W A S D")], "once");
    }
}
