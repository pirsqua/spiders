//! What every screen with words on it is made of: colors, letters, and buttons
//! that look like the real ones.

use crate::hints::{Button, Hint, Side};
use crate::lettering::{Motif, Painted, width};
use crate::sign::can_write;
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

/// How high capital letters are, in a window of 1280 to 720: on a button, in what
/// you have to read, in the strip under a fight, and in what's only good to know. On a small handheld nothing
/// lower than the last one can be read, and on a television it's 20 dots.
pub const PICK: f32 = 22.0;
pub const READ: f32 = 20.0;
pub const STRIP: f32 = 18.0;
pub const SMALL: f32 = 14.0;

/// Words in our own letters, or in ordinary ones if a sign is missing there.
pub fn spawn_letters<'a>(
    parent: &'a mut ChildSpawnerCommands,
    words: &str,
    high: f32,
    ink: Color,
) -> EntityCommands<'a> {
    if !can_write(words) {
        return parent.spawn(plain(words, high, ink));
    }
    let shown = ImageNode { color: ink, ..default() };
    // A long line doesn't give in to a small box.
    let node = Node { flex_shrink: 0.0, ..default() };
    parent.spawn((Painted::words(words, high), shown, node))
}

/// The same, but lower if they're wider than this. If that would make them too
/// small to read, the end is missing instead.
pub fn spawn_fitting<'a>(
    parent: &'a mut ChildSpawnerCommands,
    words: &str,
    high: f32,
    wide: f32,
    ink: Color,
) -> EntityCommands<'a> {
    let mut words = words;
    while width(words, SMALL) > wide
        && let Some((last, _)) = words.char_indices().next_back()
    {
        words = &words[..last];
    }
    let fits = high * (wide / width(words, high)).min(1.0);
    spawn_letters(parent, words, fits, ink)
}

/// Ordinary letters, for whole sentences and for what somebody types: there,
/// small and capital letters matter, and nobody may take a 0 for an O. `high` is
/// how high a capital letter is.
pub fn plain(words: &str, high: f32, ink: Color) -> impl Bundle + use<> {
    (
        Text::new(words),
        TextFont { font_size: FontSize::Px(high / PLAIN_CAPITALS), ..default() },
        TextColor(ink),
        // The name of a folder can be longer than a line, without any space in it.
        TextLayout::justify(Justify::Center).with_linebreak(LineBreak::WordOrCharacter),
    )
}

/// How high the capitals of Bevy's typeface are, compared to its size.
pub const PLAIN_CAPITALS: f32 = 0.689;

/// Light around a box.
pub fn glow(ink: Color, reach: f32) -> BoxShadow {
    BoxShadow::new(ink.with_alpha(0.55 * ink.alpha()), px(0), px(0), px(1), px(reach))
}

/// A slab behind whatever else is in this node.
pub fn spawn_slab(parent: &mut ChildSpawnerCommands, wide: f32, high: f32, ink: Color) {
    spawn_behind(parent, Painted::new(Motif::Slab, wide, high), ink);
}

/// The edge around it.
pub fn spawn_edge(parent: &mut ChildSpawnerCommands, wide: f32, high: f32, ink: Color) {
    spawn_behind(parent, Painted::new(Motif::Edge, wide, high), ink);
}

fn spawn_behind(parent: &mut ChildSpawnerCommands, painted: Painted, ink: Color) {
    let node = Node { position_type: PositionType::Absolute, left: px(0), top: px(0), ..default() };
    parent.spawn((painted, ImageNode { color: ink, ..default() }, node));
}

/// Buttons and what they do, next to each other. `high` is for the letters.
pub fn spawn_hints(parent: &mut ChildSpawnerCommands, hints: &[Hint], high: f32) {
    let row = Node {
        flex_wrap: FlexWrap::Wrap,
        justify_content: JustifyContent::Center,
        align_items: AlignItems::Center,
        column_gap: px(30),
        row_gap: px(8),
        ..default()
    };
    parent.spawn(row).with_children(|row| {
        for hint in hints {
            row.spawn(side_by_side(10.0)).with_children(|one| {
                spawn_buttons(one, &hint.buttons);
                spawn_letters(one, &hint.does, high, Color::WHITE);
            });
        }
    });
}

/// The same for people who see it for the first time: all of it in a row, with
/// the buttons on top.
pub fn spawn_controls(parent: &mut ChildSpawnerCommands, hints: &[Hint]) {
    // With small words below, it has to be one row, and they need some air between them.
    // Without, it's two rows when one is too long.
    let is_explained = hints.iter().any(|hint| !hint.how.is_empty());
    let (wide, gap) = if is_explained { (96.0, 18.0) } else { (160.0, 12.0) };
    let row = Node {
        justify_content: JustifyContent::Center,
        flex_wrap: FlexWrap::Wrap,
        column_gap: px(gap),
        row_gap: px(0),
        max_width: px(1180),
        ..default()
    };
    parent.spawn(row).with_children(|row| {
        for hint in hints {
            let cell = Node {
                min_width: px(wide),
                flex_direction: FlexDirection::Column,
                align_items: AlignItems::Center,
                row_gap: px(5),
                ..default()
            };
            row.spawn(cell).with_children(|cell| {
                spawn_buttons(cell, &hint.buttons);
                spawn_letters(cell, &hint.does, READ, Color::WHITE);
                if !hint.how.is_empty() {
                    spawn_letters(cell, hint.how, SMALL, WORDS);
                }
            });
        }
    });
}

fn side_by_side(gap: f32) -> Node {
    Node { align_items: AlignItems::Center, column_gap: px(gap), ..default() }
}

pub fn spawn_buttons(line: &mut ChildSpawnerCommands, buttons: &[Button]) {
    if buttons.is_empty() {
        return;
    }
    line.spawn(side_by_side(7.0)).with_children(|line| {
        for button in buttons {
            spawn_button(line, *button);
        }
    });
}

/// As high as every button is, in pixels of a window of 1280 to 720.
const HIGH: f32 = 34.0;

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
        spawn_letters(button, words, SMALL, Color::WHITE);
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
            let corners = if words.starts_with('L') { [16.0, 6.0] } else { [6.0, 16.0] };
            let corners = [corners[0], corners[1], 6.0, 6.0];
            line.spawn(shape(auto(), 9.0, corners, thin)).with_children(|it| name(it, words));
        }
        // Rounder, and with a lip at the bottom for the finger.
        Button::Trigger(words) => {
            let corners = [15.0, 15.0, 4.0, 4.0];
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
                width: px(25),
                height: px(25),
                align_items: AlignItems::Center,
                justify_content: JustifyContent::Center,
                border_radius: BorderRadius::all(percent(50)),
                ..default()
            };
            line.spawn(shape(px(HIGH), 0.0, [HIGH / 2.0; 4], thin)).with_children(|hole| {
                hole.spawn((knob, BackgroundColor(RIM))).with_children(|knob| {
                    spawn_letters(knob, words, SMALL, ON_LIT);
                });
            });
        }
        // With the side to click filled, or a wheel if it's about moving it.
        Button::Mouse(side) => {
            line.spawn(shape(px(26), 0.0, [12.0; 4], thin)).with_children(|mouse| {
                let part = |left: f32, width: f32, top: f32, corners: [f32; 2]| Node {
                    position_type: PositionType::Absolute,
                    left: px(left),
                    top: px(top),
                    width: px(width),
                    height: px(if top > 0.0 { 9 } else { 15 }),
                    border_radius: BorderRadius {
                        top_left: px(corners[0]).into(),
                        top_right: px(corners[1]).into(),
                        ..default()
                    },
                    ..default()
                };
                let part = match side {
                    Side::Left => part(0.0, 11.0, 0.0, [10.0, 0.0]),
                    Side::Right => part(12.0, 11.0, 0.0, [0.0, 10.0]),
                    Side::Whole => part(10.0, 3.0, 5.0, [1.5, 1.5]),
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
                button.spawn((node(20.0, 2.5, 0.0, px(0)), turn, BackgroundColor(Color::WHITE)));
            }
        }
        "Circle" => {
            button.spawn((node(17.0, 17.0, 2.5, percent(50)), BorderColor::all(Color::WHITE)));
        }
        "Square" => {
            button.spawn((node(15.0, 15.0, 2.5, px(0)), BorderColor::all(Color::WHITE)));
        }
        "Triangle" => {
            // Where the middle of each side is, and which way it goes.
            for (x, y, turn) in [(0.0, 5.5, 0.0f32), (-4.6, -1.6, -60.0), (4.6, -1.6, 60.0)] {
                let place = UiTransform {
                    translation: Val2::px(x, y),
                    rotation: Rot2::degrees(turn),
                    ..default()
                };
                button.spawn((node(18.0, 2.5, 0.0, px(0)), place, BackgroundColor(Color::WHITE)));
            }
        }
        _ => {
            spawn_letters(button, words, SMALL, Color::WHITE);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::draw::PLAYERS;
    use crate::fits::{self, SIZES};
    use crate::hints::{Tool, controls};

    #[test]
    fn a_word_that_our_alphabet_cannot_write_is_still_there() {
        let mut world = World::new();
        for (words, is_ours) in [("Sam: go on, 2/4?", true), ("100%", false), ("(Zoë)", false)] {
            world.commands().spawn_empty().with_children(|parent| {
                let entity = spawn_letters(parent, words, READ, WORDS).id();
                parent.commands().queue(move |world: &mut World| {
                    let shown = world.get::<Text>(entity).map(|text| text.0.clone());
                    assert_eq!(world.get::<Painted>(entity).is_some(), is_ours, "{words}");
                    assert_eq!(shown, (!is_ours).then(|| words.into()));
                });
            });
            world.flush();
        }
    }

    #[test]
    fn a_name_that_is_too_wide_loses_its_end_and_not_its_size() {
        let mut world = World::new();
        world.commands().spawn_empty().with_children(|parent| {
            spawn_fitting(parent, "WWWWWWWWWWWW", READ, 160.0, WORDS);
            spawn_fitting(parent, "Sam", READ, 160.0, WORDS);
        });
        world.flush();
        let mut all: Vec<_> = world.query::<&Painted>().iter(&world).cloned().collect();
        all.sort_by(|a, b| a.high.total_cmp(&b.high));
        let [wide, sam] = all.as_slice() else { panic!("{all:?}") };
        assert_eq!(*sam, Painted::words("Sam", READ));
        assert!(wide.high >= SMALL, "{wide:?}");
        let Motif::Words(words) = &wide.what else { panic!("{wide:?}") };
        assert!(words.len() < 12 && width(words, wide.high) <= 160.0, "{wide:?}");
    }

    #[test]
    fn what_is_chosen_has_no_players_color() {
        let strength = |ink: Color| Hsva::from(ink).saturation;
        assert!(strength(LIT) < 0.2);
        for (name, ink) in PLAYERS {
            let ink = Color::linear_rgb(ink.0, ink.1, ink.2);
            assert!(strength(ink) > 0.6, "{name} is almost as pale as what's chosen");
        }
    }

    /// In two rows, the small words would run into the buttons below.
    #[test]
    fn whoever_is_new_sees_every_button_in_one_row_and_what_it_does() {
        for tool in [Tool::Xbox, Tool::PlayStation, Tool::Nintendo, Tool::Keyboard] {
            let hints = controls(&[tool, tool]);
            let how = |does| hints.iter().find(|hint| hint.does == does).unwrap().how;
            assert_eq!((how("aim"), how("fire")), ("weapons", "hold to leap"));
            for size in SIZES {
                let mut app = fits::app(size);
                let root = app.world_mut().spawn(Node::default()).id();
                app.world_mut()
                    .commands()
                    .entity(root)
                    .with_children(|root| spawn_controls(root, &hints));
                fits::check(&mut app, root, "controls");
                let world = app.world_mut();
                let row = world.get::<Children>(root).unwrap()[0];
                let high = world.get::<ComputedNode>(row).unwrap().size().y;
                let cells = world.get::<Children>(row).unwrap();
                let highest =
                    cells.iter().map(|it| world.get::<ComputedNode>(it).unwrap().size().y);
                let highest = highest.fold(0.0, f32::max);
                assert!(high < highest * 1.5, "{tool:?} at {size}: {high} for cells of {highest}");
            }
        }
        // Next to the buttons of other gamepads there's no room for them.
        assert!(controls(&[Tool::Xbox, Tool::Keyboard]).iter().all(|hint| hint.how.is_empty()));
    }
}
