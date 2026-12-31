//! Says which modifiers are on when a round begins, so that nobody wonders why they
//! float. It stands under the big words, where nobody is, and it's gone when somebody comes
//! near it (`draw.rs`). During a pause and in the lobby
//! the menu says it, too.

use crate::Session;
use crate::lettering::width;
use crate::look::{LIT, READ, SMALL, spawn_fitting};
use crate::picks::called;
use crate::shown::Shown;
use bevy::prelude::*;
use sim::{FRAMES_PER_SECOND, Phase, View};

/// In the first round it stays this long, in seconds from the start of the match, to
/// give people time to read, unless somebody comes near it. After that only until
/// everyone can move.
const FIRST_TIME: u32 = 2;

/// More than these would be too much to read. The rest is a number.
const MOST: usize = 4;

/// Around the lines, between two of them, and how wide one can be.
const PADDING: Vec2 = Vec2::new(22.0, 11.0);
const GAP: f32 = 9.0;
const WIDEST: f32 = 1100.0;
/// The shape of the window that all sizes are for.
const WINDOW: f32 = 1280.0 / 720.0;

#[derive(Component)]
pub struct Root;

pub fn set_up(mut commands: Commands) {
    let row = Node {
        position_type: PositionType::Absolute,
        width: percent(100),
        justify_content: JustifyContent::Center,
        ..default()
    };
    commands.spawn((Root, row));
}

pub fn show(
    mut commands: Commands,
    session: Res<Session>,
    mut root: Single<(Entity, &mut Node), With<Root>>,
    mut last: Local<Vec<String>>,
) {
    let place = session.stage.note_at();
    let new = place.map_or(Vec::new(), |_| describe(&session));
    let (root, node) = &mut *root;
    if let Some(place) = place {
        let (left, top) = (percent(100.0 * (place.x - 0.5)), percent(100.0 * place.y));
        node.set_if_neq(Node { left, top, ..(**node).clone() });
    }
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
        row_gap: px(GAP),
        padding: UiRect::axes(px(PADDING.x), px(PADDING.y)),
        border_radius: BorderRadius::all(px(8)),
        ..default()
    };
    root.spawn((paper, BackgroundColor(Color::srgba(0.0, 0.0, 0.0, 0.4)))).with_children(|paper| {
        for (line, high) in lines(names) {
            spawn_fitting(paper, &line, high, WIDEST, LIT);
        }
    });
}

fn lines(names: &[String]) -> Vec<(String, f32)> {
    // Two next to each other, so that it stays short.
    let twos = names[..names.len().min(MOST)].chunks(2);
    let mut lines: Vec<_> = twos.map(|two| (two.join("  +  "), READ)).collect();
    if names.len() > MOST {
        lines.push((format!("and {} more", names.len() - MOST), SMALL));
    }
    lines
}

/// How much of a screen of this shape it takes, as shares of the width and the height.
pub fn size(session: &Session, aspect: f32) -> Vec2 {
    share(&describe(session), aspect)
}

pub fn share(names: &[String], aspect: f32) -> Vec2 {
    let size = measure(&lines(names));
    // Everything in the menus grows with the window until one side is full.
    size / Vec2::new(720.0 * aspect.max(WINDOW), 1280.0 / aspect.min(WINDOW))
}

/// The same for a window of 1280 to 720.
fn measure(lines: &[(String, f32)]) -> Vec2 {
    if lines.is_empty() {
        return Vec2::ZERO;
    }
    let size = |(words, high): &(String, f32)| {
        let wide = width(words, *high);
        Vec2::new(wide.min(WIDEST), high * (WIDEST / wide).min(1.0) + GAP)
    };
    let all = lines
        .iter()
        .map(size)
        .fold(Vec2::ZERO, |all, line| Vec2::new(all.x.max(line.x), all.y + line.y));
    all - Vec2::Y * GAP + 2.0 * PADDING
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
                // The big words look for a place with room for exactly this.
                let world = app.world();
                let paper = world.get::<Children>(root).unwrap()[0];
                let real = world.get::<ComputedNode>(paper).unwrap().size();
                let scale = world.resource::<UiScale>().0;
                let thought = measure(&lines(&all[..count])) * scale;
                assert!(real.distance(thought) < 4.0, "{real} instead of {thought}");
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
