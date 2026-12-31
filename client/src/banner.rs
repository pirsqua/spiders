//! Says which modifiers are on when a round begins, so that nobody wonders why they
//! float. It's gone before it can be in anybody's way. During a pause and in the lobby
//! the menu says it, too.

use crate::Session;
use crate::look::{LIT, READ, SMALL, spawn_fitting, spawn_letters};
use crate::picks::called;
use crate::shown::Shown;
use bevy::prelude::*;
use sim::{FRAMES_PER_SECOND, Phase, View};

/// In the first round it stays this long, in seconds from the start of the match, to
/// give people time to read. After that only until everyone can move.
const FIRST_TIME: u32 = 2;

/// More than these would be too much to read. The rest is a number.
const MOST: usize = 4;

#[derive(Component)]
pub struct Root;

pub fn set_up(mut commands: Commands) {
    let row = Node {
        position_type: PositionType::Absolute,
        // Right below the big words before a round, where nobody starts.
        top: vh(76),
        width: percent(100),
        justify_content: JustifyContent::Center,
        ..default()
    };
    commands.spawn((Root, row));
}

pub fn show(
    mut commands: Commands,
    session: Res<Session>,
    root: Single<Entity, With<Root>>,
    mut last: Local<Vec<String>>,
) {
    let new = describe(&session);
    if new == *last {
        return;
    }
    commands.entity(*root).despawn_children().with_children(|root| spawn(root, &new));
    *last = new;
}

fn describe(session: &Session) -> Vec<String> {
    let shown = session.shown();
    if session.menu.is_open() || matches!(shown, Shown::Again(..)) || !is_time(&shown.frame()) {
        return Vec::new();
    }
    shown.sim().modifiers().iter().map(|(name, level)| called(name, *level)).collect()
}

fn is_time(view: &View) -> bool {
    match view.phase {
        Phase::GetReady { .. } => true,
        Phase::Fight => view.frame < FIRST_TIME * FRAMES_PER_SECOND,
        _ => false,
    }
}

fn spawn(root: &mut ChildSpawnerCommands, names: &[String]) {
    if names.is_empty() {
        return;
    }
    let paper = Node {
        flex_direction: FlexDirection::Column,
        align_items: AlignItems::Center,
        row_gap: px(9),
        padding: UiRect::axes(px(22), px(11)),
        border_radius: BorderRadius::all(px(8)),
        ..default()
    };
    root.spawn((paper, BackgroundColor(Color::srgba(0.0, 0.0, 0.0, 0.4)))).with_children(|paper| {
        // Two next to each other, so that it stays short.
        for two in names[..names.len().min(MOST)].chunks(2) {
            spawn_fitting(paper, &two.join("  +  "), READ, 1100.0, LIT);
        }
        if names.len() > MOST {
            spawn_letters(paper, &format!("and {} more", names.len() - MOST), SMALL, LIT);
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::files::DataFolder;
    use crate::fits::{self, SIZES};
    use sim::{Level, Sim};

    #[test]
    fn it_fits_on_every_screen() {
        let data = DataFolder::find().unwrap().read().unwrap();
        let all: Vec<String> =
            data.modifiers.values().map(|it| called(&it.name, Level::Strong)).collect();
        for size in SIZES {
            let mut app = fits::app(size);
            app.add_systems(Startup, set_up);
            app.update();
            let root = fits::the_only::<Root>(&mut app);
            // One and two are a line, like the first of three.
            for count in 3..=all.len() {
                let mut commands = app.world_mut().commands();
                let mut root_commands = commands.entity(root);
                root_commands.despawn_children().with_children(|root| spawn(root, &all[..count]));
                fits::check(&mut app, root, "modifiers");
            }
        }
    }

    #[test]
    fn it_leaves_soon_after_the_fight_begins() {
        let data = DataFolder::find().unwrap().read().unwrap();
        let mut sim = Sim::new(&crate::picks::Picks::default().config(2, 1), &data).unwrap();
        let mut shown = 0;
        for _ in 0..600 {
            shown += u32::from(is_time(&sim.view()));
            sim.step(&[]);
        }
        assert_eq!(shown, FIRST_TIME * FRAMES_PER_SECOND);
    }
}
