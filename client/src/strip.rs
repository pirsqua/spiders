//! The strip at the bottom of a match that says what to press. The camera leaves
//! room for it, so nothing of the fight is ever behind it.

use crate::controls::Seats;
use crate::hints::{self, Hint};
use crate::look::{EDGE, STRIP, spawn_hints};
use crate::shown::Shown;
use crate::{Options, Session};
use bevy::prelude::*;
use sim::Phase;

/// How high one line of it is, in pixels of a window of 1280 to 720.
const LINE: f32 = 48.0;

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
    let hints = match session.menu.is_paused() {
        true => last.clone(),
        false => describe(&session, &seats, &tools, options.demo),
    };
    let high = LINE * lines(&tools, &hints);
    let whole = (window.height() / scale.0).max(1.0);
    // During a pause the menu says the same, with more words.
    let is_paused = session.menu.is_paused();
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
        commands
            .entity(root)
            .despawn_children()
            .with_children(|root| spawn_hints(root, &hints, STRIP));
        *last = hints;
    }
}

/// Two lines for three kinds of gamepads, and for all the buttons of the first
/// round since throwing and grabbing came in.
fn lines(tools: &[hints::Tool], hints: &[Hint]) -> f32 {
    if tools.len() > 2 || hints.len() > 6 { 2.0 } else { 1.0 }
}

fn describe(session: &Session, seats: &Seats, tools: &[hints::Tool], is_demo: bool) -> Vec<Hint> {
    if session.menu.is_open() || session.game.by_script {
        return Vec::new();
    }
    let shown = session.shown();
    if let Shown::Again(..) = shown {
        return shown.what_next(session.tool);
    }
    let view = shown.view();
    match view.phase {
        Phase::MatchOver { .. } => shown.what_next(session.tool),
        // Nobody learns the buttons there.
        _ if session.is_local_match() && !is_demo => {
            let (players, looks) = (view.players.len(), shown.looks());
            let has_bots = (0..players).any(|player| session.game.has_bot(player));
            hints::in_match(seats, tools, players, view.round == 1, has_bots, &looks)
        }
        _ => Vec::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::controls::Device;
    use crate::fits::{self, SIZES};
    use crate::hints::Tool;
    use crate::looks::Looks;

    #[test]
    fn it_has_room_for_everyone() {
        let mut one = Seats::default();
        one.take(Device::Gamepad(Entity::PLACEHOLDER));
        let all = [Tool::Xbox, Tool::PlayStation, Tool::Nintendo, Tool::Keyboard];
        for size in SIZES {
            let mut app = fits::app(size);
            app.add_systems(Startup, set_up);
            app.update();
            let root = fits::the_only::<Root>(&mut app);
            for tools in [&all[..1], &all[1..2], &all[2..], &all[..]] {
                // Only somebody who's alone sees that there's a free seat.
                for players in if tools.len() == 1 { 1..3 } else { 1..2 } {
                    let hints =
                        hints::in_match(&one, tools, players, true, false, &Looks::default());
                    let mut commands = app.world_mut().commands();
                    let mut strip = commands.entity(root);
                    strip.despawn_children();
                    strip.with_children(|strip| spawn_hints(strip, &hints, STRIP));
                    let lines = lines(tools, &hints);
                    app.world_mut().get_mut::<Node>(root).unwrap().height = px(LINE * lines);
                    fits::check(&mut app, root, "strip");
                }
            }
        }
    }
}
