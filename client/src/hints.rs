//! What to press. Every screen shows the thing that someone used last: the
//! keyboard, or a gamepad with what's on its own buttons. `look.rs` draws them.

use crate::controls::{Device, Seats};
use crate::looks::Looks;
use crate::menu::{Ahead, Goal, Item, Menu, Screen};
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
        const NAMES: [(&str, &str, &str); 10] = [
            ("A", "Cross", "B"),
            ("B", "Circle", "A"),
            ("X", "Square", "Y"),
            ("Y", "Triangle", "X"),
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
    /// More about it, in small words below. Only where there's room.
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
    if menu.lit() == Some(Item::Volume) {
        let turn = match tool.is_gamepad() {
            true => vec![Button::Stick("L")],
            false => vec![Button::Key("Left"), Button::Key("Right")],
        };
        return vec![choose, hint(turn, "softer or louder")];
    }
    if matches!(
        menu.lit(),
        Some(Item::Modifier(_) | Item::Often | Item::Weapon(_) | Item::Shake | Item::Flashes)
    ) {
        let turn = match tool.is_gamepad() {
            true => vec![Button::Stick("L")],
            false => vec![Button::Key("Left"), Button::Key("Right")],
        };
        let steps = match menu.lit() {
            Some(Item::Modifier(_)) => "off, on, or strong",
            Some(Item::Often) => "fewer or more",
            Some(Item::Weapon(_)) => "off or on",
            _ => "off, less, or full",
        };
        return vec![hint(turn, steps), back("done")];
    }
    if matches!(menu.lit(), Some(Item::Bots | Item::Skill)) {
        let all = hint([tool.either("Enter", "A")], "change");
        return vec![choose, all, back("leave")];
    }
    if menu.lit() == Some(Item::Wins) {
        let turn = match tool.is_gamepad() {
            true => vec![Button::Stick("L")],
            false => vec![Button::Key("Left"), Button::Key("Right")],
        };
        return vec![choose, hint(turn, "shorter or longer match"), back("back")];
    }
    match menu.screen() {
        Screen::Closed => vec![],
        Screen::Start if tool.is_gamepad() => vec![choose, ok("go")],
        Screen::Start => vec![choose, ok("go"), hint([Button::Key("F11")], "full screen")],
        Screen::Form(_) => match (menu.lit(), tool.is_gamepad()) {
            (Some(Item::Address | Item::Name), true) => vec![ok("write"), choose, back("back")],
            (Some(Item::Address), false) => {
                vec![hint([Button::Key("Ctrl + V")], "paste"), ok("next"), back("back")]
            }
            (Some(Item::Name), false) => vec![ok("next"), back("back")],
            _ => vec![choose, ok("go"), back("back")],
        },
        Screen::Keypad | Screen::Letters(_) if tool.is_gamepad() => vec![
            ok("write"),
            hint([tool.drawn("X")], "delete"),
            hint([tool.drawn("Start")], "done"),
            back("back"),
        ],
        Screen::Keypad | Screen::Letters(_) => vec![choose, ok("write"), back("back")],
        Screen::Replays => vec![choose, ok("watch"), back("back")],
        Screen::Map(Ahead::Match)
            if matches!(menu.lit(), Some(Item::Modifiers | Item::Weapons)) =>
        {
            vec![choose, ok("go"), back("back")]
        }
        Screen::Modifiers(_) | Screen::Weapons(_) | Screen::Comfort(_) => {
            vec![choose, ok("done"), back("done")]
        }
        Screen::Map(Ahead::Match) => vec![choose, ok("fight here"), back("back")],
        Screen::Map(Ahead::Lobby) => vec![choose, ok("take this one"), back("back")],
        Screen::JoinHere | Screen::Players(_) => {
            let mut hints = vec![hint([tool.either("Space", "A")], "go on")];
            let can = |item| menu.items().contains(&item);
            hints.extend(can(Item::Bots).then(|| hint([tool.either("X", "X")], "bots")));
            hints.extend(can(Item::Skill).then(|| hint([tool.either("Y", "Y")], "how good")));
            hints.push(back("leave"));
            hints
        }
        Screen::Paused => {
            vec![choose, ok("go"), hint([tool.either("Esc", "Start")], "play on")]
        }
        Screen::Leave => vec![choose, ok("go"), back("keep playing")],
        Screen::Lobby(Goal::Join) if menu.lit().is_none() => {
            vec![change_picks(tool, "change"), other_pick(tool), back("leave")]
        }
        Screen::Lobby(_) => vec![choose, ok("go"), other_pick(tool), back("leave")],
        Screen::Waiting | Screen::Returning if menu.lit().is_none() => vec![choose],
        Screen::Waiting | Screen::Returning => vec![choose, ok("go")],
        Screen::Over(_) => vec![choose, ok("go"), back("menu")],
    }
}

/// How a player gets another sword, or whatever else there is.
pub fn change_picks(tool: Tool, what: &str) -> Hint {
    let turn = if tool.is_gamepad() { Button::Stick("L") } else { Button::Key("Arrows") };
    hint([turn], what)
}

/// In a lobby, up and down are for the buttons. So this one goes from the head to the
/// color and to the sword.
fn other_pick(tool: Tool) -> Hint {
    hint([tool.either("X", "X")], "head, color or sword")
}

/// How somebody who isn't playing yet gets in. There's only one keyboard, so once
/// somebody plays with it, a gamepad is the only way.
pub fn join(tool: Tool, seats: &Seats, does: impl Into<String>) -> Hint {
    let pad = if tool.is_gamepad() { tool } else { Tool::Xbox };
    let keyboard =
        (!seats.devices.contains(&Device::KeyboardAndMouse)).then_some(Button::Key("Space"));
    hint([pad.drawn("A")].into_iter().chain(keyboard), does)
}

/// Everything there is to press in a fight, on all of these. What a new player
/// needs first comes first.
pub fn controls(tools: &[Tool]) -> Vec<Hint> {
    // The small words only have room if everybody has the same buttons.
    let kinds = (0..tools.len()).filter(|i| !tools[..*i].contains(&tools[*i])).count();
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
        Hint { buttons: only_once, does: does.into(), how: if kinds > 1 { "" } else { how } }
    };
    let clicks = [Button::Mouse(Side::Left), Button::Mouse(Side::Right)];
    // LB jumps too, so that no thumb has to leave its stick. That's worth knowing,
    // but next to the buttons of a second kind of gamepad it would be too much.
    let jump: fn(Tool) -> Vec<Button> = match kinds {
        0..=1 => |tool| vec![tool.drawn("A"), tool.drawn("LB")],
        _ => |tool| vec![tool.drawn("A")],
    };
    let mut hints = vec![
        all("move", "aims webs", &[Button::Key("W A S D")], |_| vec![Button::Stick("L")]),
        all("jump", "", &[Button::Key("Space")], jump),
        all("aim", "weapons", &[Button::Mouse(Side::Whole)], |_| vec![Button::Stick("R")]),
        all("web", "hold to pull", &clicks, |tool| vec![tool.drawn("RB")]),
        // It shoots a gun and arms a grenade too, but the leap is what nobody guesses.
        all("fire", "hold to leap", &[Button::Key("E")], |tool| vec![tool.drawn("RT")]),
        all("throw", "where you aim", &[Button::Key("Q")], |tool| vec![tool.drawn("LT")]),
        all("grab", "or call back", &[Button::Key("F")], |tool| vec![tool.drawn("X")]),
    ];
    // With every kind of gamepad there is, there's no room for the one button that
    // everybody finds.
    if kinds < 3 {
        hints.push(all("pause", "", &[Button::Key("Esc")], |tool| vec![tool.drawn("Start")]));
    }
    hints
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
pub fn in_match(
    seats: &Seats,
    tools: &[Tool],
    players: usize,
    is_first_round: bool,
    has_bots: bool,
    looks: &Looks,
) -> Vec<Hint> {
    let mut hints = if is_first_round { controls(tools) } else { Vec::new() };
    // Everybody finds that one, and there's more room without it.
    hints.retain(|hint| hint.does != "pause");
    let playing = seats.devices.len();
    if playing < players && !has_bots {
        let color = looks.name(playing);
        hints.push(join(Tool::Xbox, seats, format!("join as {color}")));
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
    let again = hint([tool.either("Enter", "Start")], "again");
    vec![again, hint([tool.either("Esc", "B")], "picks and map")]
}

/// While the last knockout comes once more. Any other button does it too.
pub fn last_knockout(tool: Tool) -> Vec<Hint> {
    vec![hint([], "last knockout"), hint([tool.either("Space", "A")], "skip")]
}

/// When an online match is over.
pub fn to_the_lobby(tool: Tool, seconds: impl std::fmt::Display) -> Vec<Hint> {
    let does = format!("lobby in {seconds}");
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
        let jump = [Button::Round("A"), Button::Round("Cross"), Button::Key("Space")];
        assert_eq!(*buttons("jump"), jump);
        assert_eq!(*buttons("move"), [Button::Stick("L"), Button::Key("W A S D")], "once");
    }

    #[test]
    fn a_new_player_finds_the_jump_right_away() {
        let mut seats = Seats::default();
        seats.take(Device::Gamepad(Entity::PLACEHOLDER));
        let first = |tool| (Button::Round(Tool::button(tool, "A")), [tool]);
        for (a, tools) in [Tool::Xbox, Tool::PlayStation, Tool::Nintendo].map(first) {
            for hints in
                [controls(&tools), in_match(&seats, &tools, 2, true, false, &Looks::default())]
            {
                assert_eq!((hints[1].does.as_str(), hints[1].buttons[0]), ("jump", a));
            }
        }
        assert_eq!(controls(&[Tool::Keyboard])[1].buttons, [Button::Key("Space")]);
    }
}
