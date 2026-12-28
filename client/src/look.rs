//! What every screen with words on it is made of: colors, letters, and buttons
//! that look like the real ones.

use crate::hints::{Button, Hint, Side};
use bevy::prelude::*;

/// What's chosen right now. It's as pale as moonlight, because every strong
/// color belongs to a player.
pub const LIT: Color = Color::srgb(0.88, 0.85, 1.0);
/// Words on something that's lit.
pub const ON_LIT: Color = Color::srgb(0.05, 0.03, 0.13);
pub const WORDS: Color = Color::srgb(0.72, 0.75, 0.9);
pub const QUIET: Color = Color::srgb(0.5, 0.53, 0.7);
pub const EDGE: Color = Color::srgb(0.16, 0.19, 0.38);

/// The outline of a drawn button, and what's inside.
const RIM: Color = Color::srgb(0.66, 0.65, 0.86);
const INSIDE: Color = Color::srgb(0.07, 0.065, 0.14);

/// Ordinary words, to read.
pub fn text(words: &str, size: f32, ink: Color) -> impl Bundle + use<> {
    (
        Text::new(words),
        TextFont { font_size: FontSize::Px(size), ..default() },
        TextColor(ink),
        // The name of a folder can be longer than a line, without any space in it.
        TextLayout::justify(Justify::Center).with_linebreak(LineBreak::WordOrCharacter),
    )
}

/// Titles, and the words on things to choose. This is the one place where they
/// get their lettering.
pub fn letters(words: &str, size: f32, ink: Color) -> impl Bundle + use<> {
    text(words, size, ink)
}

/// Light around a box.
pub fn glow(ink: Color, reach: f32) -> BoxShadow {
    BoxShadow::new(ink.with_alpha(0.55 * ink.alpha()), px(0), px(0), px(1), px(reach))
}

/// Buttons and what they do, next to each other.
pub fn spawn_hints(parent: &mut ChildSpawnerCommands, hints: &[Hint]) {
    let row = Node {
        flex_wrap: FlexWrap::Wrap,
        justify_content: JustifyContent::Center,
        align_items: AlignItems::Center,
        column_gap: px(28),
        row_gap: px(8),
        ..default()
    };
    parent.spawn(row).with_children(|row| {
        for hint in hints {
            row.spawn(side_by_side(9.0)).with_children(|one| {
                spawn_buttons(one, &hint.buttons);
                one.spawn(text(&hint.does, 16.0, WORDS));
            });
        }
    });
}

/// The same with more room, for people who see it for the first time: three in a
/// row, each with its buttons on top.
pub fn spawn_controls(parent: &mut ChildSpawnerCommands, hints: &[Hint]) {
    let grid = Node {
        width: px(660),
        flex_wrap: FlexWrap::Wrap,
        justify_content: JustifyContent::Center,
        row_gap: px(16),
        ..default()
    };
    parent.spawn(grid).with_children(|grid| {
        for hint in hints {
            let cell = Node {
                width: px(220),
                flex_direction: FlexDirection::Column,
                align_items: AlignItems::Center,
                row_gap: px(4),
                ..default()
            };
            grid.spawn(cell).with_children(|cell| {
                cell.spawn(side_by_side(0.0)).with_children(|line| {
                    spawn_buttons(line, &hint.buttons);
                });
                cell.spawn(text(&hint.does, 17.0, Color::WHITE));
                if !hint.how.is_empty() {
                    cell.spawn(text(hint.how, 14.0, WORDS));
                }
            });
        }
    });
}

fn side_by_side(gap: f32) -> Node {
    Node { align_items: AlignItems::Center, column_gap: px(gap), ..default() }
}

fn spawn_buttons(line: &mut ChildSpawnerCommands, buttons: &[Button]) {
    if buttons.is_empty() {
        return;
    }
    line.spawn(side_by_side(6.0)).with_children(|line| {
        for button in buttons {
            spawn_button(line, *button);
        }
    });
}

/// As high as every button is, in pixels of a window of 1280 to 720.
const HIGH: f32 = 28.0;

fn spawn_button(line: &mut ChildSpawnerCommands, button: Button) {
    // Everything has a rim and is dark inside, whatever its shape is.
    let shape = |width: Val, sides: f32, corners: [f32; 4], rim: UiRect| {
        let [top_left, top_right, bottom_right, bottom_left] =
            corners.map(|size| CornerRadius::from(px(size)));
        let node = Node {
            width,
            height: px(HIGH),
            padding: UiRect::horizontal(px(sides)),
            align_items: AlignItems::Center,
            justify_content: JustifyContent::Center,
            border: rim,
            border_radius: BorderRadius { top_left, top_right, bottom_left, bottom_right },
            ..default()
        };
        (node, BorderColor::all(RIM), BackgroundColor(INSIDE))
    };
    let thin = UiRect::all(px(1.5));
    let name = |button: &mut ChildSpawnerCommands, words: &str| {
        let size = if words.len() == 1 { 16.0 } else { 13.0 };
        button.spawn(text(words, size, Color::WHITE)).insert(TextLayout::no_wrap());
    };
    match button {
        // The thick lower edge is the front side of a key.
        Button::Key(words) => {
            let rim = UiRect { bottom: px(4), ..thin };
            line.spawn(shape(auto(), 9.0, [6.0; 4], rim)).with_children(|it| name(it, words));
        }
        Button::Round(words) => {
            line.spawn(shape(px(HIGH), 0.0, [HIGH / 2.0; 4], thin))
                .with_children(|button| spawn_sign(button, words));
        }
        // They're bent around the corner of the gamepad that they sit on.
        Button::Bumper(words) => {
            let corners = if words.starts_with('L') { [13.0, 5.0] } else { [5.0, 13.0] };
            let corners = [corners[0], corners[1], 5.0, 5.0];
            line.spawn(shape(auto(), 9.0, corners, thin)).with_children(|it| name(it, words));
        }
        // Rounder, and with a lip at the bottom for the finger.
        Button::Trigger(words) => {
            let corners = [12.0, 12.0, 3.0, 3.0];
            let rim = UiRect { bottom: px(4), ..thin };
            line.spawn(shape(auto(), 8.0, corners, rim)).with_children(|it| name(it, words));
        }
        Button::Small(words) => {
            line.spawn(shape(auto(), 11.0, [HIGH / 2.0; 4], thin))
                .with_children(|it| name(it, words));
        }
        // A round knob in a round hole.
        Button::Stick(words) => {
            let knob = Node {
                width: px(19),
                height: px(19),
                align_items: AlignItems::Center,
                justify_content: JustifyContent::Center,
                border_radius: BorderRadius::all(percent(50)),
                ..default()
            };
            line.spawn(shape(px(HIGH), 0.0, [HIGH / 2.0; 4], thin)).with_children(|hole| {
                hole.spawn((knob, BackgroundColor(RIM))).with_child(text(words, 14.0, ON_LIT));
            });
        }
        // With the side to click filled, or a wheel if it's about moving it.
        Button::Mouse(side) => {
            line.spawn(shape(px(21), 0.0, [10.0; 4], thin)).with_children(|mouse| {
                let part = |left: f32, width: f32, top: f32, corners: [f32; 2]| Node {
                    position_type: PositionType::Absolute,
                    left: px(left),
                    top: px(top),
                    width: px(width),
                    height: px(if top > 0.0 { 7 } else { 12 }),
                    border_radius: BorderRadius {
                        top_left: px(corners[0]).into(),
                        top_right: px(corners[1]).into(),
                        ..default()
                    },
                    ..default()
                };
                let part = match side {
                    Side::Left => part(0.0, 8.5, 0.0, [8.0, 0.0]),
                    Side::Right => part(9.5, 8.5, 0.0, [0.0, 8.0]),
                    Side::Whole => part(8.0, 2.0, 4.0, [1.0, 1.0]),
                };
                mouse.spawn((part, BackgroundColor(LIT)));
            });
        }
    }
}

/// What's on a round button: a letter, or one of the shapes that some have.
fn spawn_sign(button: &mut ChildSpawnerCommands, words: &str) {
    let node = |width: f32, height: f32, rim: f32, corners: Val| Node {
        position_type: PositionType::Absolute,
        width: px(width),
        height: px(height),
        border: px(rim).all(),
        border_radius: BorderRadius::all(corners),
        ..default()
    };
    match words {
        "Cross" => {
            for turn in [45.0f32, -45.0] {
                let turn = UiTransform::from_rotation(Rot2::degrees(turn));
                button.spawn((node(16.0, 2.0, 0.0, px(0)), turn, BackgroundColor(Color::WHITE)));
            }
        }
        "Circle" => {
            button.spawn((node(14.0, 14.0, 2.0, percent(50)), BorderColor::all(Color::WHITE)));
        }
        "Square" => {
            button.spawn((node(12.0, 12.0, 2.0, px(0)), BorderColor::all(Color::WHITE)));
        }
        _ => {
            button.spawn(text(words, 16.0, Color::WHITE));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::draw::PLAYERS;

    #[test]
    fn what_is_chosen_has_no_players_color() {
        let strength = |ink: Color| Hsva::from(ink).saturation;
        assert!(strength(LIT) < 0.2);
        for (name, ink) in PLAYERS {
            let ink = Color::linear_rgb(ink.0, ink.1, ink.2);
            assert!(strength(ink) > 0.6, "{name} is almost as pale as what's chosen");
        }
    }
}
