//! A pretend gamepad. Only the real game has a use for it, to try out menus,
//! joining and everything else that a match alone doesn't have.

use sim::Vec2;

/// The buttons as they're called on an Xbox gamepad.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum PadButton {
    A,
    B,
    X,
    Y,
    LB,
    RB,
    LT,
    RT,
    Start,
    Select,
    Up,
    Down,
    Left,
    Right,
}

impl PadButton {
    pub const ALL: [(&str, PadButton); 14] = [
        ("a", PadButton::A),
        ("b", PadButton::B),
        ("x", PadButton::X),
        ("y", PadButton::Y),
        ("lb", PadButton::LB),
        ("rb", PadButton::RB),
        ("lt", PadButton::LT),
        ("rt", PadButton::RT),
        ("start", PadButton::Start),
        ("select", PadButton::Select),
        ("up", PadButton::Up),
        ("down", PadButton::Down),
        ("left", PadButton::Left),
        ("right", PadButton::Right),
    ];

    pub fn read(name: &str) -> Option<Self> {
        Self::ALL.iter().find(|(other, _)| *other == name).map(|(_, button)| *button)
    }
}

/// What someone does with it right now.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Pad {
    pub hold: Vec<PadButton>,
    /// The two sticks, each from -1 to 1. Up is positive.
    pub left: Vec2,
    pub right: Vec2,
}
