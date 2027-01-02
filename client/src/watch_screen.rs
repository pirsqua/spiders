//! The controls under a replay: buttons, a time bar with a mark for every
//! knockout, and what the keys, the mouse and gamepads do. What the buttons
//! lead to is in `watch.rs`.

use crate::Session;
use crate::hints::Tool;
use crate::lettering::Painted;
use crate::look::{EDGE, LIT, QUIET, READ, SMALL, WORDS, plain, spawn_letters};
use crate::looks::Looks;
use crate::menu::Press;
use crate::replays::time;
use crate::watch::{Watching, Wish};
use bevy::prelude::*;
use bevy::ui::RelativeCursorPosition;
use bevy::window::CursorMoved;

const WARNING: Color = Color::srgb(1.0, 0.8, 0.25);
const PAPER: Color = Color::srgba(0.012, 0.014, 0.035, 0.85);

/// While it plays and nobody touches anything, only the thin bar stays, in
/// seconds. Text takes longer to read.
const SHOWN: f32 = 3.0;
const SHOWN_WITH_NOTES: f32 = 10.0;

/// Every button: what it does and says, and what does the same on the keyboard
/// and on a gamepad. For the arrows, that's the left stick too.
const BUTTONS: [(Wish, &str, &str, &str); 10] = [
    (Wish::KnockoutBefore, "< KO", "B", "LB"),
    (Wish::Seconds(-5), "-5 sec", "Left", "Left"),
    (Wish::Frames(-1), "-1", ",", "LT"),
    (Wish::PlayOrPause, "", "Space", "A"),
    (Wish::Frames(1), "+1", ".", "RT"),
    (Wish::Seconds(5), "+5 sec", "Right", "Right"),
    (Wish::NextKnockout, "KO >", "N", "RB"),
    (Wish::Slower, "Slow", "Down", "Down"),
    (Wish::Faster, "Fast", "Up", "Up"),
    (Wish::Leave, "Back", "Esc", "B"),
];

const KEYS: [(KeyCode, Wish); 10] = [
    (KeyCode::KeyB, Wish::KnockoutBefore),
    (KeyCode::ArrowLeft, Wish::Seconds(-5)),
    (KeyCode::Comma, Wish::Frames(-1)),
    (KeyCode::Space, Wish::PlayOrPause),
    (KeyCode::KeyP, Wish::PlayOrPause),
    (KeyCode::Period, Wish::Frames(1)),
    (KeyCode::ArrowRight, Wish::Seconds(5)),
    (KeyCode::KeyN, Wish::NextKnockout),
    (KeyCode::ArrowDown, Wish::Slower),
    (KeyCode::ArrowUp, Wish::Faster),
];

/// Bevy calls the bumpers triggers, and the triggers second ones.
const PAD_BUTTONS: [(GamepadButton, Wish); 7] = [
    (GamepadButton::LeftTrigger, Wish::KnockoutBefore),
    (GamepadButton::LeftTrigger2, Wish::Frames(-1)),
    (GamepadButton::South, Wish::PlayOrPause),
    (GamepadButton::Start, Wish::PlayOrPause),
    (GamepadButton::RightTrigger2, Wish::Frames(1)),
    (GamepadButton::RightTrigger, Wish::NextKnockout),
    (GamepadButton::East, Wish::Leave),
];

/// The arrows and the stick are like the ones in the menu: `hands.rs` reads them,
/// and holding one goes on.
const PAD_ARROWS: [(Press, Wish); 4] = [
    (Press::Left, Wish::Seconds(-5)),
    (Press::Right, Wish::Seconds(5)),
    (Press::Down, Wish::Slower),
    (Press::Up, Wish::Faster),
];

/// Lies over the lower edge of the window while there's a replay.
#[derive(Component)]
pub struct Root;

#[derive(Component)]
pub struct WishButton(Wish);

/// The time bar, a bit higher than it looks, so that it's easy to hit.
#[derive(Component)]
pub struct Bar;

/// The part of the bar that has been played.
#[derive(Component)]
pub struct Played;

/// Minutes and seconds.
#[derive(Component)]
pub struct Clock;

/// How fast it goes and which frame that is, for somebody who looks closely.
#[derive(Component)]
pub struct Details;

/// Everything that rarely changes. The nodes are only made again when it does.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Page {
    is_open: bool,
    has_controls: bool,
    /// The button in the middle.
    play: &'static str,
    /// Whose buttons the hints are about.
    tool: Tool,
    /// Where on the bar someone went down, from 0 to 1, and in which color.
    marks: Vec<(f32, Color)>,
    notes: String,
}

pub fn set_up(mut commands: Commands) {
    let node = Node {
        position_type: PositionType::Absolute,
        bottom: px(0),
        width: percent(100),
        flex_direction: FlexDirection::Column,
        ..default()
    };
    commands.spawn((Root, node));
}

/// What people do while a replay is on the screen. The way back with Escape is
/// the same as from a match, so that's in `flow.rs`.
#[expect(clippy::too_many_arguments, reason = "Bevy passes everything a system needs this way")]
pub fn use_controls(
    mut session: ResMut<Session>,
    keys: Res<ButtonInput<KeyCode>>,
    mouse: Res<ButtonInput<MouseButton>>,
    pads: Query<&Gamepad>,
    mut moved: MessageReader<CursorMoved>,
    buttons: Query<(&WishButton, &RelativeCursorPosition)>,
    bar: Query<&RelativeCursorPosition, With<Bar>>,
    // Where on the bar the mouse holds it.
    mut held: Local<Option<f32>>,
) {
    let mouse_moved = moved.read().any(|event| event.delta.is_some_and(|by| by != Vec2::ZERO));
    let Some(watching) = &mut session.watching else { return };
    let mut wishes = Vec::new();
    let by_key = KEYS.iter().filter(|(key, _)| keys.just_pressed(*key));
    wishes.extend(by_key.map(|(_, wish)| *wish));
    for pad in &pads {
        let pressed = PAD_BUTTONS.iter().filter(|(button, _)| pad.just_pressed(*button));
        wishes.extend(pressed.map(|(_, wish)| *wish));
    }
    if mouse.just_pressed(MouseButton::Left) {
        let under = buttons.iter().find(|(_, mouse)| mouse.cursor_over());
        wishes.extend(under.map(|(button, _)| button.0));
        // Anything but where the mouse is now.
        *held = bar.iter().any(|mouse| mouse.cursor_over()).then_some(f32::NAN);
    } else if !mouse.pressed(MouseButton::Left) {
        *held = None;
    }
    if let Some(held) = &mut *held
        && let Some(at) = bar.iter().find_map(|mouse| mouse.normalized)
        && *held != at.x
    {
        *held = at.x;
        // Bevy counts from the middle.
        wishes.push(Wish::Place(at.x + 0.5));
    }
    if mouse_moved || !wishes.is_empty() {
        watching.untouched_for = 0.0;
    }
    for wish in wishes {
        watching.wish(wish);
    }
}

/// Someone pushed an arrow or the stick of a gamepad.
pub fn push(watching: &mut Watching, press: &Press) {
    if let Some((_, wish)) = PAD_ARROWS.iter().find(|(arrow, _)| arrow == press) {
        watching.untouched_for = 0.0;
        watching.wish(*wish);
    }
}

/// Lets the replay go on and shows it like a match.
pub fn play(session: &mut Session, seconds: f32) {
    let Some(watching) = &mut session.watching else { return };
    let mut events = watching.advance(seconds);
    watching.untouched_for += seconds;
    // A stage without its first picture has no air that could be stirred up.
    let is_new = std::mem::take(&mut session.stage_is_new);
    let jumped = !is_new && watching.take_jump();
    if is_new {
        events.retain(|event| matches!(event.kind, sim::EventKind::RoundStarted { .. }));
    } else if jumped {
        let camera = &session.game.data().camera;
        session.stage.settle(&watching.view(), watching.sim().room(), camera);
        session.speaker.forget();
    }
    let view = watching.view();
    session.follow_paint(is_new || jumped);
    session.react(&events, &view);
    if let Some(script) = &mut session.script {
        script.note(&events, &view);
    }
}

pub fn show(
    mut commands: Commands,
    session: Res<Session>,
    root: Single<Entity, With<Root>>,
    mut played: Query<&mut Node, With<Played>>,
    mut clocks: Query<&mut Painted, With<Clock>>,
    mut details: Query<&mut Text, With<Details>>,
    mut last: Local<Page>,
) {
    let describe = |watching| describe(watching, session.tool);
    let page = session.watching.as_ref().map(describe).unwrap_or_default();
    if let Some(watching) = &session.watching {
        for mut node in &mut played {
            node.width = percent(100.0 * share(watching.frame(), watching));
        }
        for mut painted in &mut clocks {
            painted.set_if_neq(Painted::words(&clock(watching), READ));
        }
        for mut text in &mut details {
            text.set_if_neq(Text(more(watching)));
        }
    }
    if page != *last {
        let mut root = commands.entity(*root);
        root.despawn_children();
        if let Some(watching) = &session.watching {
            root.with_children(|root| spawn(root, &page, watching));
        }
        *last = page;
    }
}

fn describe(watching: &Watching, tool: Tool) -> Page {
    let notes: Vec<String> =
        watching.warning.iter().cloned().chain(watching.difference()).collect();
    let limit = if notes.is_empty() { SHOWN } else { SHOWN_WITH_NOTES };
    let stands_still = watching.is_paused() || watching.is_at_end();
    let looks = Looks::of(&watching.sim().config().players);
    let knockouts = watching.knockouts().iter();
    Page {
        is_open: true,
        has_controls: !watching.by_script && (stands_still || watching.untouched_for < limit),
        play: match (watching.is_at_end(), watching.is_paused()) {
            (true, _) => "Again",
            (_, true) => "Play",
            _ => "Pause",
        },
        tool,
        marks: knockouts.map(|it| (share(it.frame, watching), looks.ink(it.player))).collect(),
        notes: notes.join("\n"),
    }
}

/// How far along the bar this frame is, from 0 to 1.
fn share(frame: u32, watching: &Watching) -> f32 {
    frame as f32 / watching.frames().max(1) as f32
}

fn clock(watching: &Watching) -> String {
    format!("{} / {}", time(watching.frame()), time(watching.frames()))
}

fn more(watching: &Watching) -> String {
    format!("{} x   frame {}", watching.chosen_speed(), watching.frame())
}

fn spawn(root: &mut ChildSpawnerCommands, page: &Page, watching: &Watching) {
    let panel = Node {
        flex_direction: FlexDirection::Column,
        padding: UiRect::axes(px(22), px(if page.has_controls { 10 } else { 2 })),
        row_gap: px(6),
        ..default()
    };
    let paper = if page.has_controls { PAPER } else { Color::NONE };
    root.spawn((panel, BackgroundColor(paper))).with_children(|panel| {
        if page.has_controls {
            if !page.notes.is_empty() {
                let node = Node { align_self: AlignSelf::Center, ..default() };
                panel.spawn((plain(&page.notes, SMALL, WARNING), node));
            }
            spawn_controls(panel, page, watching);
        }
        spawn_bar(panel, page, watching);
    });
}

/// The buttons in a row, and the time at the end of it. Who plays stands under
/// the score.
fn spawn_controls(panel: &mut ChildSpawnerCommands, page: &Page, watching: &Watching) {
    let row = |justify_content, column_gap| Node {
        justify_content,
        align_items: AlignItems::Center,
        column_gap: px(column_gap),
        ..default()
    };
    panel.spawn(row(JustifyContent::SpaceBetween, 16)).with_children(|line| {
        line.spawn(row(JustifyContent::Center, 6)).with_children(|buttons| {
            for (wish, label, key, pad_button) in BUTTONS {
                let label = if label.is_empty() { page.play } else { label };
                let hint = if page.tool.is_gamepad() { page.tool.button(pad_button) } else { key };
                spawn_button(buttons, wish, label, hint);
            }
        });
        let right = Node {
            flex_direction: FlexDirection::Column,
            align_items: AlignItems::FlexEnd,
            row_gap: px(6),
            ..default()
        };
        line.spawn(right).with_children(|right| {
            spawn_letters(right, &clock(watching), READ, Color::WHITE).insert(Clock);
            let details = plain(&more(watching), SMALL, WORDS);
            right.spawn((Details, details)).insert(TextLayout::no_wrap());
        });
    });
}

fn spawn_button(line: &mut ChildSpawnerCommands, wish: Wish, label: &str, hint: &str) {
    let node = Node {
        min_width: px(80),
        flex_direction: FlexDirection::Column,
        align_items: AlignItems::Center,
        row_gap: px(8),
        padding: UiRect::axes(px(8), px(9)),
        border: px(1.5).all(),
        border_radius: BorderRadius::all(px(7)),
        ..default()
    };
    let colors = (BackgroundColor(Color::srgba(0.03, 0.035, 0.08, 0.8)), BorderColor::all(EDGE));
    let button = (WishButton(wish), RelativeCursorPosition::default(), node, colors);
    line.spawn(button).with_children(|button| {
        spawn_letters(button, label, SMALL, Color::WHITE);
        spawn_letters(button, hint, SMALL, QUIET);
    });
}

fn spawn_bar(panel: &mut ChildSpawnerCommands, page: &Page, watching: &Watching) {
    let bar = Node { height: px(16), width: percent(100), ..default() };
    let across = |top: f32, height: f32, width| Node {
        position_type: PositionType::Absolute,
        top: px(top),
        height: px(height),
        width,
        ..default()
    };
    panel.spawn((Bar, RelativeCursorPosition::default(), bar)).with_children(|bar| {
        bar.spawn((across(6.0, 4.0, percent(100)), BackgroundColor(EDGE)));
        let width = percent(100.0 * share(watching.frame(), watching));
        bar.spawn((Played, across(6.0, 4.0, width), BackgroundColor(LIT)));
        for (place, ink) in &page.marks {
            let node = Node { left: percent(100.0 * place), ..across(1.0, 14.0, px(3)) };
            bar.spawn((node, BackgroundColor(*ink)));
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fits;
    use crate::watch::tests::watching;

    /// Bevy only notices at run time when something on a screen doesn't fit
    /// together.
    #[test]
    fn the_controls_can_be_drawn() {
        let mut watching = watching();
        watching.warning = Some("Something is odd.".into());
        watching.wish(Wish::NextKnockout);
        let mut world = World::new();
        for (has_controls, buttons) in [(true, BUTTONS.len()), (false, 0)] {
            let page = Page { has_controls, ..describe(&watching, Tool::Xbox) };
            assert!(!page.marks.is_empty());
            world.commands().spawn_empty().with_children(|root| spawn(root, &page, &watching));
            world.flush();
            let count = world.query::<&WishButton>().iter(&world).count();
            assert_eq!(count, buttons);
            world.clear_entities();
        }
    }

    #[test]
    fn the_controls_have_room_and_can_be_read() {
        let mut watching = watching();
        watching.warning = Some("Something is odd, and that takes a few more words.".into());
        for size in fits::SIZES {
            let mut app = fits::app(size);
            app.add_systems(Startup, set_up);
            app.update();
            let root = fits::the_only::<Root>(&mut app);
            for tool in [Tool::Keyboard, Tool::PlayStation] {
                let page = describe(&watching, tool);
                assert!(page.has_controls && !page.notes.is_empty());
                let mut commands = app.world_mut().commands();
                let mut place = commands.entity(root);
                place.despawn_children().with_children(|root| spawn(root, &page, &watching));
                fits::check(&mut app, root, "replay");
            }
        }
    }

    #[test]
    fn the_controls_leave_when_nobody_needs_them() {
        let mut watching = watching();
        let describe = |watching: &Watching| describe(watching, Tool::Keyboard);
        assert!(describe(&watching).has_controls);
        watching.untouched_for = SHOWN;
        assert!(!describe(&watching).has_controls);
        push(&mut watching, &Press::Up);
        assert!(describe(&watching).has_controls);
        watching.wish(Wish::PlayOrPause);
        assert_eq!((describe(&watching).has_controls, describe(&watching).play), (true, "Play"));
    }

    /// The hints under the buttons say what the keys do.
    #[test]
    fn every_button_has_a_key() {
        for (wish, ..) in BUTTONS.iter().filter(|(wish, ..)| *wish != Wish::Leave) {
            assert!(KEYS.iter().any(|(_, other)| other == wish), "{wish:?}");
        }
        for (wish, ..) in BUTTONS {
            let on_pad = PAD_BUTTONS.map(|(_, other)| other);
            let on_arrows = PAD_ARROWS.map(|(_, other)| other);
            assert!(on_pad.contains(&wish) || on_arrows.contains(&wish), "{wish:?}");
        }
    }
}
