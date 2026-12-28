//! What to press, in words. Every screen talks about the thing that someone used
//! last: the keyboard, or a gamepad with the names that its own buttons have.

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

    /// The button for this, on whatever was used last.
    fn either(self, key: &'static str, xbox: &'static str) -> &'static str {
        if self.is_gamepad() { self.button(xbox) } else { key }
    }
}

/// Buttons and what they do, all in one line.
fn line(hints: &[(&str, &str)]) -> String {
    let hints: Vec<_> = hints.iter().map(|(button, does)| format!("{button}: {does}")).collect();
    hints.join("     ")
}

/// Under every screen of the menu.
pub fn in_menu(menu: &Menu, tool: Tool) -> String {
    let (ok, back) = (tool.either("Enter", "A"), tool.either("Esc", "B"));
    let choose = if tool.is_gamepad() { "Stick" } else { "Arrows or mouse" };
    match menu.screen() {
        Screen::Closed => String::new(),
        Screen::Start if tool.is_gamepad() => line(&[(choose, "choose"), (ok, "go")]),
        Screen::Start => line(&[(choose, "choose"), (ok, "go"), ("F11", "full screen")]),
        Screen::Form(_) => match (menu.lit(), tool.is_gamepad()) {
            (Some(Item::Address | Item::Name), true) => {
                line(&[(ok, "write"), (choose, "choose"), (back, "back")])
            }
            (Some(Item::Address), false) => {
                line(&[("Type it, or Ctrl + V", "paste"), (ok, "next"), (back, "back")])
            }
            (Some(Item::Name), false) => {
                line(&[("Type it", "a name"), (ok, "next"), (back, "back")])
            }
            _ => line(&[(choose, "choose"), (ok, "go"), (back, "back")]),
        },
        Screen::Keypad | Screen::Letters(_) if tool.is_gamepad() => line(&[
            (ok, "press the key"),
            (tool.button("X"), "delete"),
            (tool.button("Start"), "done"),
            (back, "back"),
        ]),
        Screen::Keypad | Screen::Letters(_) => {
            line(&[("Type it, or arrows and Enter", "press a key"), (back, "back")])
        }
        Screen::Replays => line(&[(choose, "choose"), (ok, "watch"), (back, "back")]),
        Screen::JoinHere | Screen::Players(_) => {
            let join = tool.either("Space", "A");
            line(&[(join, "join, and once more to go on"), (back, "leave, or back")])
        }
        Screen::Paused => {
            line(&[(choose, "choose"), (ok, "go"), (tool.either("Esc", "Start"), "go on playing")])
        }
        Screen::Leave => line(&[(choose, "choose"), (ok, "go"), (back, "keep playing")]),
        Screen::Lobby(_) if menu.lit().is_none() => line(&[(back, "leave")]),
        Screen::Lobby(_) => line(&[(ok, "go"), (back, "leave")]),
        Screen::Over(_) => line(&[(choose, "choose"), (ok, "go"), (back, "back to the menu")]),
    }
}

/// Who presses what, for the first time someone plays.
pub fn controls(tool: Tool) -> String {
    let button = |xbox| tool.button(xbox);
    let keyboard = "Keyboard: W A S D to move, Space to jump, mouse to aim the blade, E to leap\n\
        Left button: web where the keys point. Right button: web to the mouse.";
    let gamepad = format!(
        "Gamepad: left stick to move and aim the web, right stick to aim the blade\n\
        {} or {}: jump. {}: web. {}: leap.",
        button("LB"),
        button("A"),
        button("RB"),
        button("RT")
    );
    let web = "Hold the web button to get pulled in. Let go to fly.\n\
        Hold the leap button to charge the blade. Let go to shoot forward with it.";
    format!("{gamepad}\n\n{keyboard}\n\n{web}")
}

/// Under a match on this computer. The buttons only show until everyone has had
/// a round to learn them.
pub fn in_match(seats: &Seats, tools: &[Tool], players: usize, is_first_round: bool) -> String {
    let mut lines = Vec::new();
    let playing = seats.devices.len();
    if playing < players {
        let color = crate::shown::name_and_color(playing).0;
        lines.push(format!("Press A on a gamepad, or Space, to join as {color}"));
    }
    if is_first_round {
        for tool in [Tool::Xbox, Tool::PlayStation, Tool::Nintendo, Tool::Keyboard] {
            if tools.contains(&tool) {
                lines.push(all_buttons(tool));
            }
        }
    }
    lines.join("\n")
}

/// The gamepads and keyboards that people play with.
pub fn tools(seats: &Seats, pads: &Query<&Gamepad>) -> Vec<Tool> {
    let tool = |device: &Device| match device {
        Device::KeyboardAndMouse => Some(Tool::Keyboard),
        Device::Gamepad(entity) => pads.get(*entity).ok().map(Tool::of),
    };
    seats.devices.iter().filter_map(tool).collect()
}

fn all_buttons(tool: Tool) -> String {
    let button = |xbox| tool.button(xbox);
    if tool == Tool::Keyboard {
        return line(&[
            ("W A S D", "move"),
            ("Space", "jump"),
            ("Mouse", "aim"),
            ("Left button", "web"),
            ("E", "hold to charge, let go to leap"),
            ("Esc", "pause"),
        ]);
    }
    line(&[
        ("Left stick", "move"),
        (button("LB"), "jump"),
        ("Right stick", "aim"),
        (button("RB"), "web"),
        (button("RT"), "hold to charge, let go to leap"),
        (button("Start"), "pause"),
    ])
}

/// When a match on this computer is won.
pub fn after_match(tool: Tool) -> String {
    line(&[
        (tool.either("Enter", "Start"), "play again"),
        (tool.either("Esc", "B"), "back to the menu"),
    ])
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
        assert!(in_menu(&menu, Tool::Keyboard).contains("Enter: go"));
        assert!(in_menu(&menu, Tool::Xbox).contains("A: go"));
        menu.show(Screen::Paused);
        assert!(in_menu(&menu, Tool::PlayStation).contains("Options: go on"));
        menu.show(Screen::Closed);
        assert_eq!(in_menu(&menu, Tool::Xbox), "");
    }
}
