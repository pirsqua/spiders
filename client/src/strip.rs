//! The strip at the bottom of a match that says what to press. The camera leaves
//! room for it, so nothing of the fight is ever behind it.

use crate::controls::Seats;
use crate::hints::{self, Hint};
use crate::look::{EDGE, spawn_hints};
use crate::menu::Screen;
use crate::{Options, Session};
use bevy::prelude::*;
use sim::Phase;

/// How high one line of it is, in pixels of a window of 1280 to 720.
const LINE: f32 = 46.0;

#[derive(Component)]
pub struct Root;

pub fn set_up(mut commands: Commands) {
    let node = Node {
        position_type: PositionType::Absolute,
        width: percent(100),
        align_items: AlignItems::Center,
        justify_content: JustifyContent::Center,
        border: UiRect::top(px(1.5)),
        ..default()
    };
    let paper = BackgroundColor(Color::srgb(0.006, 0.005, 0.014));
    commands.spawn((Root, node, paper, BorderColor::all(EDGE), Visibility::Hidden));
}

#[expect(clippy::too_many_arguments, reason = "Bevy passes everything a system needs this way")]
pub fn show(
    mut commands: Commands,
    mut session: ResMut<Session>,
    seats: Res<Seats>,
    options: Res<Options>,
    pads: Query<&Gamepad>,
    window: Single<&Window>,
    scale: Res<UiScale>,
    root: Single<(Entity, &mut Node, &mut Visibility), With<Root>>,
    mut last: Local<Vec<Hint>>,
) {
    let (root, mut node, mut visibility) = root.into_inner();
    let tools = hints::tools(&seats, &pads);
    // During a pause everything stays where it is.
    let hints = match session.menu.screen() {
        Screen::Paused => last.clone(),
        _ if options.demo => Vec::new(),
        _ => describe(&session, &seats, &tools),
    };
    let lines = if tools.len() > 2 { 2.0 } else { 1.0 };
    let high = LINE * lines;
    let whole = (window.height() / scale.0).max(1.0);
    // During a pause the menu says the same, with more words.
    let is_paused = *session.menu.screen() == Screen::Paused;
    let lens = &mut session.stage.lens;
    lens.wants_free = if hints.is_empty() { 0.0 } else { high / whole };
    // It comes in from below together with the camera, and leaves the same way.
    let place = lens.free * whole - high;
    visibility.set_if_neq(match lens.free > 0.0 && !is_paused {
        true => Visibility::Inherited,
        false => Visibility::Hidden,
    });
    if node.height != px(high) || node.bottom != px(place) {
        (node.height, node.bottom) = (px(high), px(place));
    }
    // On its way out it still has its words.
    if hints != *last && !hints.is_empty() {
        commands.entity(root).despawn_children().with_children(|root| spawn_hints(root, &hints));
        *last = hints;
    }
}

fn describe(session: &Session, seats: &Seats, tools: &[hints::Tool]) -> Vec<Hint> {
    if session.menu.is_open() || session.game.by_script {
        return Vec::new();
    }
    let shown = session.shown();
    let view = shown.view();
    match view.phase {
        Phase::MatchOver { .. } => shown.what_next(session.tool),
        _ if session.is_local_match() => {
            hints::in_match(seats, tools, view.players.len(), view.round == 1)
        }
        _ => Vec::new(),
    }
}
