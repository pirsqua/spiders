//! What an online match has under the score: everyone's name, and how good the
//! connection to them is. The score itself is painted by `sign.rs`.

use crate::Session;
use crate::shown::name_and_color;
use crate::sign::score_width;
use bevy::prelude::*;
use net::Connection;
use std::time::Duration;

const QUIET: Color = Color::srgb(0.55, 0.58, 0.75);
const WARNING: Color = Color::srgb(1.0, 0.8, 0.25);
const ALARM: Color = Color::srgb(1.0, 0.35, 0.3);

/// Someone sends sixty packets per second. After this long without any,
/// something is wrong, and after two seconds the match goes on without them.
const SILENCE: Duration = Duration::from_millis(350);
/// From about here on, fast moves of the others jump now and then.
const SLOW: Duration = Duration::from_millis(180);

#[derive(Component)]
pub struct Root;

#[derive(Clone, Debug, PartialEq)]
pub struct Card {
    name: String,
    ink: Color,
    /// Ping, or what's wrong. Empty for people at this computer.
    status: String,
    status_ink: Color,
    alarm: bool,
}

/// Everything on the screen that comes from here.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Cards {
    cards: Vec<Card>,
    /// Something like "Sam left."
    news: String,
    /// How wide a player's part of the score is, in percent of the window's
    /// height. It has the same proportions as in `sign::paint_score`.
    width: f32,
}

pub fn set_up(mut commands: Commands) {
    let row = Node {
        position_type: PositionType::Absolute,
        // Right under the lamps, whatever the size of the window.
        top: vh(5.3),
        width: percent(100),
        justify_content: JustifyContent::Center,
        align_items: AlignItems::FlexStart,
        ..default()
    };
    commands.spawn((Root, row));
}

/// Makes the cards new whenever something on them changes.
pub fn show(
    mut commands: Commands,
    session: Res<Session>,
    root: Single<Entity, With<Root>>,
    mut last: Local<Cards>,
) {
    let new = describe(&session);
    if new == *last {
        return;
    }
    let mut root = commands.entity(*root);
    root.despawn_children();
    root.with_children(|row| {
        for card in &new.cards {
            let column =
                Node { width: vh(new.width), justify_content: JustifyContent::Center, ..default() };
            row.spawn(column).with_children(|column| spawn(column, card));
        }
        if !new.news.is_empty() {
            let place = Node { position_type: PositionType::Absolute, top: vh(8), ..default() };
            row.spawn((words(&new.news, 2.6, Color::WHITE), place));
        }
    });
    *last = new;
}

fn describe(session: &Session) -> Cards {
    let width = score_width(session.game.wins_needed());
    let running = session.online.as_ref().and_then(|online| Some((online, online.session()?)));
    let Some((online, session)) = running else { return Default::default() };
    // After the end everyone is silent, and that's fine.
    let connections = if session.end().is_none() { session.connections() } else { Vec::new() };
    let card = |player: usize| {
        let there = connections.iter().find(|it| it.players.contains(&player));
        let (status, status_ink, alarm) = there.map_or((String::new(), QUIET, false), status);
        Card {
            name: online.name(session, player).unwrap_or_default(),
            ink: name_and_color(player).1,
            status,
            status_ink,
            alarm,
        }
    };
    let cards = (0..session.sim().config().players.len()).map(card).collect();
    Cards { cards, news: online.news().unwrap_or_default().into(), width }
}

fn status(there: &Connection) -> (String, Color, bool) {
    if there.gone {
        return ("left".into(), QUIET, false);
    }
    if there.silent_for > SILENCE {
        return (format!("no signal for {:.1} s", there.silent_for.as_secs_f32()), ALARM, true);
    }
    match there.ping {
        None => ("...".into(), QUIET, false),
        Some(ping) if ping > SLOW => (format!("slow, {} ms", steady(ping)), WARNING, false),
        Some(ping) => (format!("{} ms", steady(ping)), QUIET, false),
    }
}

/// Steps of 5, because a number that changes all the time draws the eye.
fn steady(ping: Duration) -> u128 {
    ping.as_millis().div_ceil(5) * 5
}

fn spawn(row: &mut ChildSpawnerCommands, card: &Card) {
    let node = Node {
        flex_direction: FlexDirection::Column,
        align_items: AlignItems::Center,
        padding: UiRect::axes(px(8), px(2)),
        border: px(1.5).all(),
        border_radius: BorderRadius::all(px(8)),
        ..default()
    };
    let (edge, paper) = match card.alarm {
        true => (ALARM, Color::srgba(0.25, 0.0, 0.0, 0.85)),
        // Names have to be readable in front of an explosion too.
        false => (Color::NONE, Color::srgba(0.0, 0.0, 0.0, 0.45)),
    };
    row.spawn((node, BorderColor::all(edge), BackgroundColor(paper))).with_children(|node| {
        node.spawn(words(&card.name, 2.1, card.ink));
        node.spawn(words(&card.status, 1.7, card.status_ink));
    });
}

/// The size is in percent of the window's height, like the score.
fn words(words: &str, size: f32, ink: Color) -> impl Bundle + use<> {
    (
        Text::new(words),
        TextFont { font_size: FontSize::Vh(size), ..default() },
        TextColor(ink),
        TextLayout::no_wrap(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn there(ping: u64, silent_for: u64, gone: bool) -> Connection {
        Connection {
            name: "Sam".into(),
            players: 1..2,
            ping: Some(Duration::from_millis(ping)),
            frames_behind: 0,
            silent_for: Duration::from_millis(silent_for),
            gone,
        }
    }

    #[test]
    fn a_bad_connection_stands_out() {
        assert_eq!(status(&there(33, 20, false)), ("35 ms".into(), QUIET, false));
        assert_eq!(status(&there(201, 20, false)).1, WARNING);
        let (text, ink, alarm) = status(&there(33, 900, false));
        assert_eq!((text.as_str(), ink, alarm), ("no signal for 0.9 s", ALARM, true));
        assert_eq!(status(&there(33, 5000, true)).0, "left");
    }
}
