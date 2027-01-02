//! What an online match and a replay have under the score: everyone's name, and
//! what's wrong with the connection to them, if something is, or that they dropped out or
//! are back. While people fight, only those who have that second line show, because a
//! spider can hang right there. The score itself is painted by `sign.rs`.

use crate::Session;
use crate::look::{QUIET, SMALL, WORDS, spawn_fitting};
use crate::menu::Screen;
use crate::shown::Shown;
use crate::sign::score_width;
use bevy::prelude::*;
use net::Connection;
use sim::Phase;
use std::time::Duration;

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
    /// What's wrong, or what's new. Usually that's nothing.
    status: String,
    status_ink: Color,
    edge: Edge,
}

/// What's around a card.
#[derive(Copy, Clone, Debug, Default, PartialEq)]
enum Edge {
    #[default]
    None,
    /// Somebody has just dropped out, or is back.
    News,
    Alarm,
}

/// Everything on the screen that comes from here.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Cards {
    cards: Vec<Card>,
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
            row.spawn(column).with_children(|column| {
                if !card.name.is_empty() {
                    spawn(column, card);
                }
            });
        }
    });
    *last = new;
}

fn describe(session: &Session) -> Cards {
    // There it's big and in the middle, and the title needs the place.
    if matches!(session.menu.screen(), Screen::Waiting | Screen::Returning) {
        return Cards::default();
    }
    let mut cards = everyone(session);
    let shown = session.shown();
    let is_calm = match shown {
        // Whoever looks closely at a replay wants to know who that is.
        Shown::Replay(watching) => watching.is_paused() || watching.is_at_end(),
        _ => session.menu.is_open(),
    };
    if shown.view().phase == Phase::Fight && !is_calm {
        // The others keep their places.
        for card in cards.cards.iter_mut().filter(|card| card.status.is_empty()) {
            card.name.clear();
        }
    }
    cards
}

fn everyone(session: &Session) -> Cards {
    let looks = session.shown().looks();
    if let Shown::Replay(watching) = session.shown() {
        let card = |(player, name): (usize, &String)| Card {
            name: name.clone(),
            ink: looks.ink(player),
            status: String::new(),
            status_ink: QUIET,
            edge: Edge::None,
        };
        let width = score_width(watching.sim().wins_needed(), true);
        let cards = watching.names.iter().enumerate().map(card).collect();
        return Cards { cards, width };
    }
    let width = score_width(session.game.wins_needed(), true);
    let running = session.online.as_ref().and_then(|online| Some((online, online.session()?)));
    let Some((online, session)) = running else { return Default::default() };
    // After the end everyone is silent, and that's fine.
    let connections = if session.end().is_none() { session.connections() } else { Vec::new() };
    let card = |player: usize| {
        let there = connections.iter().find(|it| it.players.contains(&player));
        let is_news = online.is_news(player);
        let nothing = (String::new(), QUIET, Edge::None);
        let (status, status_ink, edge) = there.map_or(nothing, |there| status(there, is_news));
        Card {
            name: online.name(session, player).unwrap_or_default(),
            ink: looks.ink(player),
            status,
            status_ink,
            edge,
        }
    };
    let cards = (0..session.sim().config().players.len()).map(card).collect();
    Cards { cards, width }
}

/// `is_news` if they've just gone, or just come back.
fn status(there: &Connection, is_news: bool) -> (String, Color, Edge) {
    let news = |what: &str| match is_news {
        true => (what.into(), Color::WHITE, Edge::News),
        false => (what.into(), WORDS, Edge::None),
    };
    match there {
        Connection { for_good: true, .. } => return news("left"),
        Connection { coming_back: true, .. } => return news("next round"),
        Connection { gone: true, .. } => return news("dropped out"),
        _ => {}
    }
    if there.silent_for > SILENCE {
        return (format!("silent {:.1} sec", there.silent_for.as_secs_f32()), ALARM, Edge::Alarm);
    }
    match there.ping {
        _ if is_news => news("back"),
        Some(ping) if ping > SLOW => (format!("slow {} ms", steady(ping)), WARNING, Edge::None),
        // The number is in the details (F1), for whoever wants to know.
        _ => (String::new(), QUIET, Edge::None),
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
        // The name of a winner stands right below.
        row_gap: px(4),
        padding: UiRect::axes(px(8), px(4)),
        border: px(1.5).all(),
        border_radius: BorderRadius::all(px(8)),
        ..default()
    };
    let (edge, paper) = match card.edge {
        Edge::Alarm => (ALARM, Color::srgba(0.25, 0.0, 0.0, 0.85)),
        Edge::News => (card.ink, Color::srgba(0.0, 0.0, 0.0, 0.85)),
        // Names have to be readable in front of an explosion and on top of paint, too.
        Edge::None => (Color::NONE, Color::srgba(0.0, 0.0, 0.0, 0.7)),
    };
    row.spawn((node, BorderColor::all(edge), BackgroundColor(paper))).with_children(|node| {
        spawn_fitting(node, &card.name, SMALL, NAME, card.ink);
        if !card.status.is_empty() {
            spawn_fitting(node, &card.status, SMALL, NAME, card.status_ink);
        }
    });
}

/// How wide a name can get, in a window of 1280 to 720.
const NAME: f32 = 164.0;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::lettering::width;

    fn there(ping: u64, silent_for: u64, gone: bool) -> Connection {
        Connection {
            name: "Sam".into(),
            players: 1..2,
            ping: Some(Duration::from_millis(ping)),
            frames_behind: 0,
            silent_for: Duration::from_millis(silent_for),
            gone,
            for_good: false,
            coming_back: false,
        }
    }

    #[test]
    fn a_bad_connection_stands_out() {
        assert_eq!(status(&there(33, 20, false), false), (String::new(), QUIET, Edge::None));
        assert_eq!(status(&there(201, 20, false), false).1, WARNING);
        let (text, ink, edge) = status(&there(33, 900, false), false);
        assert_eq!((text.as_str(), ink, edge), ("silent 0.9 sec", ALARM, Edge::Alarm));
    }

    #[test]
    fn whoever_goes_or_comes_back_has_it_under_their_name() {
        let words = |there: Connection| {
            let (words, _, edge) = status(&there, true);
            assert_eq!((status(&there, false).0 == words, edge), (there.gone, Edge::News));
            assert!(width(&words, SMALL) < NAME, "{words} is cut off");
            words
        };
        let gone = there(33, 5000, true);
        assert_eq!(words(gone.clone()), "dropped out");
        assert_eq!(words(Connection { coming_back: true, ..gone.clone() }), "next round");
        assert_eq!(words(Connection { for_good: true, ..gone }), "left");
        assert_eq!(words(there(33, 20, false)), "back");
    }
}
