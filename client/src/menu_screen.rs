//! Draws the menu and the lobby. `menu.rs` decides what's on them.

use crate::Session;
use crate::address::{Own, with_port};
use crate::controls::{Device, MOST_PLAYERS, Seats};
use crate::heads::head_of;
use crate::hints::{self, Button, Hint, Tool};
use crate::lettering::{Motif, Painted};
use crate::look::{
    EDGE, LIT, ON_LIT, PICK, QUIET, READ, SMALL, WORDS, glow, plain, spawn_buttons, spawn_controls,
    spawn_edge, spawn_fitting, spawn_hints, spawn_letters, spawn_slab,
};
use crate::menu::{Goal, Item, Menu, Screen};
use crate::online::{How, Now, Online};
use crate::recording::{KEPT, now};
use crate::replays::{Entry, how_long_ago, time};
use crate::shown::name_and_color;
use bevy::prelude::*;
use bevy::ui::RelativeCursorPosition;

const WRONG: Color = Color::srgb(1.0, 0.45, 0.4);
/// Something to pick that isn't chosen, and a place at the table.
const DARK: Color = Color::srgba(0.010, 0.010, 0.030, 0.88);
const SLAB_EDGE: Color = Color::srgb(0.30, 0.31, 0.52);

/// Covers the whole window while there's a menu.
#[derive(Component)]
pub struct Root;

/// Something that can be clicked: its place in `Menu::items`.
#[derive(Component)]
pub struct ItemNode(pub usize);

/// Everything on a screen. The nodes are only made again when this changes.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Page {
    title: String,
    rows: Vec<Row>,
    /// What to press, at the bottom of every screen.
    hints: Vec<Hint>,
}

#[derive(Clone, Debug, PartialEq)]
enum Row {
    /// A few words in our own letters.
    Line {
        text: String,
        high: f32,
        ink: Color,
    },
    /// Whole sentences.
    Note {
        text: String,
        high: f32,
        ink: Color,
    },
    /// Everybody who plays, side by side.
    Places(Vec<Place>),
    /// Whose gamepad is gone.
    Lost(Vec<usize>),
    /// What the others type, and who can use it.
    Addresses(Vec<(String, &'static str)>),
    Button {
        item: usize,
        text: String,
        lit: bool,
        works: bool,
    },
    Field {
        item: usize,
        label: &'static str,
        text: String,
        lit: bool,
    },
    Keypad {
        keys: Vec<String>,
        /// How many there are next to each other.
        width: usize,
        lit: usize,
    },
    Replay {
        item: usize,
        about: About,
        lit: bool,
    },
    /// What to press, in one line.
    Hints(Vec<Hint>),
    /// The same for a whole fight.
    Controls(Vec<Hint>),
    /// Some room between two groups.
    Gap,
}

/// Somebody's place, or a free one.
#[derive(Clone, Debug, PartialEq)]
struct Place {
    ink: Color,
    /// What's big in the middle. Nothing for a free place.
    picture: Option<Motif>,
    name: String,
    /// What they play with.
    with: String,
    /// They can pick another head right now.
    has_choice: bool,
    /// What to press to sit down here.
    join: Vec<Button>,
}

/// One line in the list of replays.
#[derive(Clone, Debug, Default, PartialEq)]
struct About {
    when: String,
    /// Everyone's name and color, the winner first.
    names: Vec<(String, Color)>,
    has_winner: bool,
    long: String,
    /// Why it can't be played.
    problem: String,
}

fn line(text: impl Into<String>, high: f32, ink: Color) -> Row {
    Row::Line { text: text.into(), high, ink }
}

fn note(text: impl Into<String>, ink: Color) -> Row {
    Row::Note { text: text.into(), high: 15.0, ink }
}

pub fn set_up(mut commands: Commands) {
    // The fight behind the menu stays visible at the sides, but it doesn't distract.
    let veil = |at: f32, dark: f32| {
        ColorStop::new(Color::srgba(0.008, 0.006, 0.022, dark), percent(at * 100.0))
    };
    let veil = vec![veil(0.0, 0.8), veil(0.16, 0.94), veil(0.84, 0.94), veil(1.0, 0.8)];
    commands.spawn((
        Root,
        Node {
            position_type: PositionType::Absolute,
            width: percent(100),
            height: percent(100),
            flex_direction: FlexDirection::Column,
            align_items: AlignItems::Center,
            padding: UiRect::new(px(20), px(20), px(38), px(24)),
            ..default()
        },
        BackgroundGradient::from(LinearGradient::new(LinearGradient::TO_RIGHT, veil)),
        GlobalZIndex(1),
        Visibility::Hidden,
    ));
}

pub fn show(
    mut commands: Commands,
    session: Res<Session>,
    seats: Res<Seats>,
    pads: Query<&Gamepad>,
    mut root: Single<(Entity, &mut Visibility), With<Root>>,
    mut last: Local<Page>,
) {
    let used = hints::tools(&seats, &pads);
    let page = page(&session.menu, session.online.as_ref(), &seats, session.tool, &used);
    if page == *last {
        return;
    }
    let (root, visibility) = &mut *root;
    **visibility = if page.title.is_empty() { Visibility::Hidden } else { Visibility::Visible };
    commands.entity(*root).despawn_children().with_children(|root| spawn(root, &page));
    *last = page;
}

/// `tool` was used last, and `used` is what people play with.
fn page(menu: &Menu, online: Option<&Online>, seats: &Seats, tool: Tool, used: &[Tool]) -> Page {
    let mut rows = Vec::new();
    let mut hints = hints::in_menu(menu, tool);
    let title = match menu.screen() {
        Screen::Closed => return Page::default(),
        Screen::Start => "SPIDERS",
        Screen::Form(Goal::Open) => "OPEN ONLINE",
        Screen::Form(Goal::Join) => "JOIN ONLINE",
        Screen::Keypad => "ADDRESS",
        Screen::Letters(_) => "YOUR NAME",
        Screen::Paused => {
            lost_gamepads(&mut rows, seats, tool);
            "PAUSED"
        }
        Screen::Replays => {
            if menu.replays.is_empty() {
                rows.push(line("None yet. Every match gets recorded.", READ, WORDS));
            }
            "REPLAYS"
        }
        Screen::Players(_) | Screen::JoinHere => {
            let is_here = *menu.screen() == Screen::JoinHere;
            rows.push(Row::Places(who_plays(seats, tool, is_here)));
            if seats.devices.is_empty() {
                // Nobody can go on yet. How to sit down is on every place.
                hints.remove(0);
            } else if is_here {
                hints.insert(0, hints::change_head(tool));
            }
            "WHO PLAYS?"
        }
        Screen::Lobby(goal) => {
            if let Some(online) = online {
                lobby(&mut rows, *goal, online);
            }
            lost_gamepads(&mut rows, seats, tool);
            "LOBBY"
        }
        Screen::Leave => {
            lost_gamepads(&mut rows, seats, tool);
            rows.push(line("The others play on.", READ, WORDS));
            "LEAVE?"
        }
        Screen::Over(why) => {
            rows.push(note(why, Color::WHITE));
            if online.is_some_and(Online::has_played) { "MATCH OVER" } else { "NO MATCH" }
        }
    };
    if let Some(width) = menu.keypad_width() {
        // A name looks the way the others will see it.
        rows.push(match menu.screen() {
            Screen::Keypad => Row::Note {
                text: format!("{}_", tail(&menu.address)),
                high: 26.0,
                ink: Color::WHITE,
            },
            _ => line(format!("{}_", menu.name), 30.0, Color::WHITE),
        });
        let keys = menu.items().iter().map(|item| keypad_label(*item)).collect();
        let lit = menu.items().iter().position(|item| Some(*item) == menu.lit());
        rows.extend([Row::Gap, Row::Keypad { keys, width, lit: lit.unwrap_or(0) }]);
        return Page { title: title.into(), rows, hints };
    }
    if !rows.is_empty() {
        rows.push(Row::Gap);
    }
    let can_start = online.is_none_or(Online::can_start);
    for (i, item) in menu.items().iter().enumerate() {
        let lit = Some(*item) == menu.lit();
        rows.push(match item {
            Item::Address => field(i, "Address", &menu.address, lit),
            Item::Name => field(i, "Name", &menu.name, lit),
            Item::Replay(replay) => {
                let about = menu.replays.get(*replay).map(describe).unwrap_or_default();
                Row::Replay { item: i, about, lit }
            }
            _ => {
                let works = match item {
                    Item::StartMatch => can_start,
                    Item::StartHere | Item::Connect => !seats.devices.is_empty(),
                    _ => true,
                };
                // Alone, there's a second spider that only stands there.
                let is_alone = *item == Item::StartHere && seats.devices.len() == 1;
                let text = if is_alone { "Practice alone" } else { label(*item, menu, online) };
                let text = match (item, menu.one_more) {
                    (Item::OneMore, Some(players)) => format!("New match for {players}"),
                    (Item::Volume, _) if menu.volume == 0 => "Volume off".into(),
                    (Item::Volume, _) => format!("Volume {}", menu.volume),
                    _ => text.into(),
                };
                Row::Button { item: i, text, lit, works }
            }
        });
    }
    if let Some(wrong) = &menu.note {
        rows.push(note(wrong, WRONG));
    }
    match menu.screen() {
        // Whoever has lost a gamepad has something else to read.
        Screen::Paused if !seats.lost().is_empty() => {}
        Screen::JoinHere | Screen::Paused => {
            // Before anyone has joined, for whatever they may pick up.
            let pad = if tool.is_gamepad() { tool } else { Tool::Xbox };
            let used = if used.is_empty() { &[pad, Tool::Keyboard] } else { used };
            rows.extend([Row::Gap, Row::Controls(hints::controls(used))]);
            if *menu.screen() == Screen::Paused && used.contains(&Tool::Keyboard) {
                rows.extend([Row::Gap, Row::Hints(hints::clicks())]);
            }
        }
        Screen::Replays => {
            let help = format!(
                "The last {KEPT} stay in {}\nRename one to keep it. The players' names and your data \
                 files are in it.",
                menu.replay_folder.display()
            );
            rows.extend([Row::Gap, note(help, QUIET)]);
        }
        _ => {}
    }
    Page { title: title.into(), rows, hints }
}

fn describe(entry: &Entry) -> About {
    match &entry.about {
        Ok(about) => {
            let color = |player| name_and_color(player).1;
            let names = about.names.iter().enumerate();
            let mut names: Vec<_> = names.map(|(i, name)| (name.clone(), color(i))).collect();
            let winner = about.winner.filter(|winner| *winner < names.len());
            if let Some(winner) = winner {
                names[..=winner].rotate_right(1);
            }
            About {
                when: how_long_ago(about.began, now()),
                names,
                has_winner: winner.is_some(),
                long: time(about.frames),
                problem: String::new(),
            }
        }
        Err(problem) => {
            let name = entry.path.file_name().unwrap_or_default().to_string_lossy();
            About { problem: format!("{name}   {problem}"), ..default() }
        }
    }
}

/// The end of a long address, because that's where it grows.
fn tail(address: &str) -> &str {
    let skipped = address.len().saturating_sub(32);
    address.get(skipped..).unwrap_or(address)
}

fn field(item: usize, label: &'static str, text: &str, lit: bool) -> Row {
    let text = if lit { format!("{text}_") } else { text.into() };
    Row::Field { item, label, text, lit }
}

fn label(item: Item, menu: &Menu, online: Option<&Online>) -> &'static str {
    let opens = online.is_some_and(|online| matches!(online.plan.how, How::Open { .. }));
    match item {
        Item::PlayHere => "Play here",
        Item::Open => "Open online",
        Item::Join => "Join online",
        Item::Replays => "Replays",
        Item::Older => "Older",
        Item::Newer => "Newer",
        Item::Quit => "Quit",
        Item::StartHere => "Start",
        Item::GoOn => "Go on",
        Item::Restart => "Start over",
        Item::LeaveMatch if *menu.screen() == Screen::Paused => "Menu",
        Item::Next => "Next",
        Item::Connect if *menu.screen() == Screen::Players(Goal::Open) => "Open",
        Item::Connect => "Join",
        Item::StartMatch if !online.is_some_and(Online::can_start) => "Waiting...",
        Item::StartMatch => "Start",
        Item::Stay => "Keep playing",
        Item::LeaveMatch => "Leave",
        Item::Again if !online.is_some_and(Online::has_played) => "Try again",
        Item::Again if opens => "Open again",
        Item::Again => "Join again",
        Item::Back if matches!(menu.screen(), Screen::Over(_)) => "Menu",
        Item::Back => "Back",
        // These have their own place on the screen, or a number in them.
        Item::Address | Item::Name | Item::Key(_) | Item::Replay(_) => "",
        Item::OneMore | Item::Volume => "",
        Item::Erase | Item::Clear | Item::Done => "",
    }
}

fn keypad_label(item: Item) -> String {
    match item {
        Item::Key(' ') => "Space".into(),
        Item::Key(c) => c.into(),
        Item::Erase => "Delete".into(),
        Item::Clear => "Clear".into(),
        _ => "Done".into(),
    }
}

/// Whose gamepad is gone, and what they can do.
fn lost_gamepads(rows: &mut Vec<Row>, seats: &Seats, tool: Tool) {
    let lost = seats.lost();
    if !lost.is_empty() {
        rows.push(Row::Lost(lost));
        rows.push(Row::Hints(vec![hints::join(tool, seats, "Plug it in, or go on with another")]));
    }
}

/// A place for everyone who can play, whether somebody has it or not.
fn who_plays(seats: &Seats, tool: Tool, is_here: bool) -> Vec<Place> {
    let heads = seats.heads();
    let place = |player: usize| {
        let Some(device) = seats.devices.get(player) else {
            let join = hints::join(tool, seats, "").buttons;
            return Place { join, ..free("Join") };
        };
        let (color, ink) = name_and_color(player);
        if is_here {
            let picture = Some(Motif::Head(heads[player]));
            let (name, with) = (color.into(), seats.name(player));
            return Place { ink, picture, name, with, has_choice: true, join: Vec::new() };
        }
        // Online, the lobby hands out the colors, and the heads with them.
        let picture = match device {
            Device::KeyboardAndMouse => Motif::Keyboard,
            Device::Gamepad(_) => Motif::Gamepad,
        };
        Place { ink: LIT, picture: Some(picture), ..free(&seats.name(player)) }
    };
    (0..MOST_PLAYERS).map(place).collect()
}

fn free(name: &str) -> Place {
    Place {
        ink: SLAB_EDGE,
        picture: None,
        name: name.into(),
        with: String::new(),
        has_choice: false,
        join: Vec::new(),
    }
}

fn lobby(rows: &mut Vec<Row>, goal: Goal, online: &Online) {
    let entries = match online.now() {
        Now::Lobby(entries) => entries,
        Now::Checking => {
            return rows.push(line("Checking all connections...", READ, WORDS));
        }
        _ => Vec::new(),
    };
    match &online.plan.how {
        How::Open { port } => tell_the_others(rows, &online.own_addresses, *port),
        How::Join(address) if entries.is_empty() => {
            return rows.push(match (online.plan.again, online.now()) {
                (true, _) => line("Waiting for whoever opens it...", READ, WORDS),
                (_, Now::LookingUp) => note(format!("Looking for {address}..."), WORDS),
                _ => note(format!("Knocking at {address}..."), WORDS),
            });
        }
        How::Join(_) => {
            let opener = entries.first().map_or("The opener", |entry| &entry.name);
            rows.push(line(format!("{opener} starts the match"), READ, WORDS));
        }
    }
    let mut places = Vec::new();
    for entry in &entries {
        for number in 1..=entry.players {
            let name = match entry.players {
                1 => entry.name.clone(),
                _ => format!("{} {number}", entry.name),
            };
            places.push(place_in_lobby(places.len(), &name));
        }
    }
    let waits = if goal == Goal::Open { "Free" } else { "" };
    places.resize(places.len().max(MOST_PLAYERS), free(waits));
    rows.extend([Row::Gap, Row::Places(places)]);
}

fn place_in_lobby(seat: usize, name: &str) -> Place {
    let picture = Some(Motif::Head(head_of(&[], seat)));
    Place { ink: name_and_color(seat).1, picture, ..free(name) }
}

fn tell_the_others(rows: &mut Vec<Row>, own_addresses: &[Own], port: u16) {
    if own_addresses.is_empty() {
        return rows.push(note("This computer has no address. Is there a network?", WRONG));
    }
    // The computers also connect with each other, so a mix doesn't work.
    let title = match own_addresses.len() {
        1 => "Your friends type this:",
        _ => "Your friends type one of these, all the same one:",
    };
    rows.push(line(title, SMALL, WORDS));
    let address = |ip: &std::net::Ipv4Addr| with_port(&ip.to_string(), port);
    let own = own_addresses.iter().map(|own| (address(&own.ip), own.reach));
    rows.push(Row::Addresses(own.collect()));
}

fn spawn(root: &mut ChildSpawnerCommands, page: &Page) {
    if page.title.is_empty() {
        return;
    }
    let is_start = page.title == "SPIDERS";
    let high = if is_start { 104.0 } else { 46.0 };
    let above = Node { height: px(if is_start { 34 } else { 0 }), flex_shrink: 0.0, ..default() };
    root.spawn(above);
    let title = Painted::new(Motif::Title(page.title.clone()), 0.0, high);
    root.spawn((title, Node { flex_shrink: 0.0, ..default() }));
    let middle = Node {
        flex_grow: 1.0,
        flex_direction: FlexDirection::Column,
        align_items: AlignItems::Center,
        justify_content: JustifyContent::Center,
        row_gap: px(8),
        ..default()
    };
    root.spawn(middle).with_children(|middle| {
        for row in &page.rows {
            spawn_row(middle, row);
        }
    });
    spawn_hints(root, &page.hints, SMALL);
}

fn spawn_row(panel: &mut ChildSpawnerCommands, row: &Row) {
    match row {
        Row::Line { text, high, ink } => {
            spawn_fitting(panel, text, *high, 1180.0, *ink);
        }
        Row::Note { text, high, ink } => {
            let node = Node { max_width: px(1160), ..default() };
            panel.spawn((plain(text, *high, *ink), node));
        }
        Row::Hints(hints) => spawn_hints(panel, hints, SMALL),
        Row::Controls(hints) => spawn_controls(panel, hints),
        Row::Gap => {
            panel.spawn(Node { height: px(12), ..default() });
        }
        Row::Places(places) => {
            panel.spawn(in_a_row(10.0)).with_children(|row| {
                for place in places {
                    spawn_place(row, place);
                }
            });
        }
        Row::Lost(players) => {
            panel.spawn(in_a_row(16.0)).with_children(|row| {
                for player in players {
                    let (color, ink) = name_and_color(*player);
                    spawn_letters(row, color, READ, ink);
                }
                let what =
                    if players.len() == 1 { "lost a gamepad" } else { "lost their gamepads" };
                spawn_letters(row, what, READ, Color::WHITE);
            });
        }
        Row::Addresses(all) => {
            let node = Node { margin: UiRect::vertical(px(6)), ..in_a_row(60.0) };
            panel.spawn(node).with_children(|row| {
                for (address, reach) in all {
                    let one = Node {
                        flex_direction: FlexDirection::Column,
                        align_items: AlignItems::Center,
                        row_gap: px(13),
                        ..default()
                    };
                    row.spawn(one).with_children(|one| {
                        spawn_letters(one, address, 30.0, Color::WHITE);
                        spawn_letters(one, reach, SMALL, WORDS);
                    });
                }
            });
        }
        Row::Button { item, text, lit, works } => {
            let ink = match (*works, *lit) {
                (false, true) => SLAB_EDGE,
                (false, _) => QUIET,
                (_, true) => ON_LIT,
                _ => WORDS,
            };
            spawn_item(panel, *item, Vec2::new(400.0, 48.0), *lit, false).with_children(|button| {
                spawn_letters(button, text, PICK, ink);
            });
        }
        Row::Field { item, label, text, lit } => {
            let (quiet, ink) = if *lit { (EDGE, ON_LIT) } else { (QUIET, Color::WHITE) };
            spawn_item(panel, *item, Vec2::new(760.0, 54.0), *lit, true).with_children(|field| {
                let label_node = Node { width: px(150), ..default() };
                field.spawn(label_node).with_children(|node| {
                    spawn_letters(node, label, SMALL, quiet);
                });
                let line = Node { width: px(540), overflow: Overflow::clip(), ..default() };
                field.spawn(line).with_children(|line| {
                    if *label == "Name" {
                        spawn_letters(line, text, READ, ink);
                    } else {
                        line.spawn(plain(tail(text), 18.0, ink)).insert(TextLayout::no_wrap());
                    }
                });
            });
        }
        Row::Replay { item, about, lit } => {
            let ink = |ink: Color| if *lit { ON_LIT } else { ink };
            spawn_item(panel, *item, Vec2::new(1160.0, 42.0), *lit, false).with_children(|line| {
                if !about.problem.is_empty() {
                    line.spawn(plain(&about.problem, SMALL, ink(QUIET)));
                    return;
                }
                let when = Node { width: px(190), ..default() };
                line.spawn(when).with_children(|it| {
                    spawn_letters(it, &about.when, SMALL, ink(QUIET));
                });
                let names = Node { width: px(830), overflow: Overflow::clip(), ..in_a_row(16.0) };
                let names = Node { justify_content: JustifyContent::FlexStart, ..names };
                line.spawn(names).with_children(|names| {
                    for (i, (name, color)) in about.names.iter().enumerate() {
                        if i == 1 {
                            let word = if about.has_winner { "beat" } else { "against" };
                            spawn_letters(names, word, SMALL, ink(WORDS));
                        }
                        spawn_letters(names, name, SMALL, ink(*color));
                    }
                });
                spawn_letters(line, &about.long, SMALL, ink(QUIET));
            });
        }
        Row::Keypad { keys, width, lit } => {
            // Three wide ones for an address, or ten for a name.
            let key = Vec2::new(if *width > 3 { 98.0 } else { 130.0 }, 52.0);
            let grid = Node {
                width: px((key.x + 8.0) * *width as f32),
                flex_wrap: FlexWrap::Wrap,
                justify_content: JustifyContent::Center,
                column_gap: px(8),
                row_gap: px(8),
                ..default()
            };
            panel.spawn(grid).with_children(|grid| {
                for (i, word) in keys.iter().enumerate() {
                    let high = if word.len() == 1 { PICK } else { SMALL };
                    let ink = if i == *lit { ON_LIT } else { Color::WHITE };
                    spawn_item(grid, i, key, i == *lit, true).with_children(|key| {
                        spawn_letters(key, word, high, ink);
                    });
                }
            });
        }
    }
}

fn in_a_row(gap: f32) -> Node {
    Node {
        align_items: AlignItems::Center,
        justify_content: JustifyContent::Center,
        column_gap: px(gap),
        ..default()
    }
}

/// A player with a big head on a slab of their own, or an invitation.
fn spawn_place(row: &mut ChildSpawnerCommands, place: &Place) {
    let size = Vec2::new(292.0, 226.0);
    let node = Node {
        width: px(size.x),
        height: px(size.y),
        flex_direction: FlexDirection::Column,
        align_items: AlignItems::Center,
        justify_content: JustifyContent::Center,
        row_gap: px(13),
        ..default()
    };
    row.spawn(node).with_children(|slab| {
        spawn_slab(slab, size.x, size.y, DARK);
        if place.picture.is_some() {
            // Its light falls on the slab.
            let light = Node {
                position_type: PositionType::Absolute,
                left: px(30),
                top: px(4),
                width: px(size.x - 60.0),
                height: px(size.y - 8.0),
                ..default()
            };
            let stop =
                |alpha: f32, at: f32| ColorStop::new(place.ink.with_alpha(alpha), percent(at));
            let around = RadialGradient::new(
                UiPosition::CENTER.at_y(percent(-10)),
                RadialGradientShape::ClosestSide,
                vec![stop(0.16, 0.0), stop(0.07, 40.0), stop(0.015, 70.0), stop(0.0, 100.0)],
            );
            slab.spawn((light, BackgroundGradient::from(around)));
        }
        spawn_edge(slab, size.x, size.y, place.ink);
        if let Some(picture) = &place.picture {
            slab.spawn(in_a_row(16.0)).with_children(|line| {
                let arrow = |line: &mut ChildSpawnerCommands, words: &str| {
                    if place.has_choice {
                        spawn_letters(line, words, PICK, place.ink.with_alpha(0.75));
                    }
                };
                arrow(line, "<");
                let wide = if matches!(picture, Motif::Head(_)) { 116.0 } else { 150.0 };
                let shown = ImageNode { color: place.ink, ..default() };
                line.spawn((Painted::new(picture.clone(), wide, 116.0), shown));
                arrow(line, ">");
            });
        }
        if !place.join.is_empty() {
            spawn_buttons(slab, &place.join);
        }
        let ink = match (&place.picture, place.join.is_empty()) {
            (Some(_), _) => place.ink,
            (None, false) => Color::WHITE,
            (None, true) => QUIET,
        };
        // The slab leans, so down here its middle is further left. And its corner at
        // the lower right is cut off.
        let further_left =
            |by: f32| Node { margin: UiRect::right(px(by)), flex_shrink: 0.0, ..default() };
        spawn_fitting(slab, &place.name, READ, size.x - 74.0, ink).insert(further_left(16.0));
        if !place.with.is_empty() {
            spawn_letters(slab, &place.with, SMALL, WORDS).insert(further_left(20.0));
        }
    });
}

/// Something that can be picked. The lit one is a slab of light.
fn spawn_item<'a>(
    parent: &'a mut ChildSpawnerCommands,
    item: usize,
    size: Vec2,
    lit: bool,
    has_edge: bool,
) -> EntityCommands<'a> {
    let node = Node {
        width: px(size.x),
        height: px(size.y),
        flex_shrink: 0.0,
        align_items: AlignItems::Center,
        justify_content: JustifyContent::Center,
        ..default()
    };
    let mut entity = parent.spawn((ItemNode(item), RelativeCursorPosition::default(), node));
    if lit {
        entity.insert(glow(LIT.with_alpha(0.6), 18.0));
    }
    entity.with_children(|it| {
        if lit {
            spawn_slab(it, size.x, size.y, LIT);
        } else if has_edge {
            spawn_slab(it, size.x, size.y, DARK);
            spawn_edge(it, size.x, size.y, SLAB_EDGE);
        }
    });
    entity
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::controls::Device;
    use crate::fits::{self, SIZES};
    use crate::replays::Summary;
    use std::net::Ipv4Addr;

    /// The longest name there can be, and the widest one.
    const NAMES: [&str; 4] = ["Bartholomew1", "WWWWWWWWWWWW", "Maximiliane", "Sam"];
    const TOOLS: [Tool; 4] = [Tool::Xbox, Tool::PlayStation, Tool::Nintendo, Tool::Keyboard];

    fn screens() -> Vec<Screen> {
        vec![
            Screen::Start,
            Screen::Form(Goal::Open),
            Screen::Form(Goal::Join),
            Screen::Keypad,
            Screen::JoinHere,
            Screen::Paused,
            Screen::Letters(Goal::Open),
            Screen::Replays,
            Screen::Players(Goal::Open),
            Screen::Lobby(Goal::Join),
            Screen::Leave,
            Screen::Over("Gone.".into()),
        ]
    }

    /// Keyboard and gamepads. The last ones are lost.
    fn seats(players: usize, lost: usize) -> Seats {
        let mut world = World::new();
        let pads: Vec<_> = (1..players).map(|_| world.spawn_empty().id()).collect();
        let mut seats = Seats::default();
        seats.take(Device::KeyboardAndMouse);
        for pad in &pads {
            seats.take(Device::Gamepad(*pad));
        }
        let gamepad = Gamepad::default();
        let there = pads.iter().take(players - 1 - lost).map(|pad| (*pad, &gamepad));
        seats.notice(&there.collect::<Vec<_>>());
        assert_eq!(seats.lost().len(), lost);
        seats
    }

    fn menu(screen: Screen, names: &[&str]) -> Menu {
        let mut menu = Menu::new(names[0], "my-computer.tail1234.ts.net:7778");
        let names = names.iter().map(|name| (*name).into()).collect();
        let about = Summary { began: 0, names, frames: 60 * 60 * 59, winner: Some(3) };
        menu.replays = [Ok(about), Err("It's broken.".into())]
            .map(|about| Entry { path: "2026-12-29 14-05-33.replay".into(), about })
            .into();
        for _ in 0..crate::menu::REPLAYS_PER_PAGE {
            menu.replays.insert(0, menu.replays[0].clone());
        }
        menu.replay_folder = "/home/somebody/games/spiders/replays".into();
        menu.show(screen);
        menu
    }

    /// Bevy only notices at run time when something on a screen doesn't fit
    /// together.
    #[test]
    fn every_screen_can_be_drawn() {
        let mut world = World::new();
        for screen in screens() {
            let mut menu = menu(screen, &NAMES);
            menu.note = Some("Something is wrong.".into());
            let page = page(&menu, None, &seats(2, 1), Tool::PlayStation, &[]);
            assert!(!page.title.is_empty());
            world.commands().spawn_empty().with_children(|root| spawn(root, &page));
            world.flush();
        }
        let items = world.query::<&ItemNode>().iter(&world).count();
        assert_eq!(items, 6 + 3 + 4 + 15 + 2 + 4 + 40 + 8 + 2 + 1 + 3 + 2);
    }

    /// Four players, long names, every kind of gamepad and something wrong: all of
    /// it has a place in every shape of window, and nobody needs glasses.
    #[test]
    fn every_screen_fits_and_can_be_read() {
        let mut pages = Vec::new();
        for (players, lost) in [(4, 0), (4, 3), (1, 0)] {
            for screen in screens() {
                let mut menu = menu(screen, &NAMES);
                if menu.is_typing() {
                    menu.note = Some(
                        "Only addresses like 192.0.2.10 work, not the long ones (IPv6).".into(),
                    );
                }
                menu.one_more = (*menu.screen() == Screen::Paused).then_some(4);
                let seats = seats(players, lost);
                pages.push(page(&menu, None, &seats, Tool::PlayStation, &TOOLS));
                pages.push(page(&menu, None, &seats, Tool::Keyboard, &TOOLS[2..]));
            }
        }
        // The fullest lobby. In a real one this needs four computers.
        let own = |ip: [u8; 4], reach| Own { ip: Ipv4Addr::from(ip), reach };
        let own = [
            own([192, 168, 178, 123], "in the same network"),
            own([100, 100, 123, 214], "through Tailscale"),
        ];
        let mut lobby =
            page(&menu(Screen::Lobby(Goal::Open), &NAMES), None, &seats(4, 3), Tool::Xbox, &TOOLS);
        let mut rows = Vec::new();
        tell_the_others(&mut rows, &own, 12345);
        let places =
            NAMES.iter().enumerate().map(|(i, name)| place_in_lobby(i, &format!("{name} {i}")));
        rows.extend([Row::Gap, Row::Places(places.collect())]);
        lobby.rows.splice(0..0, rows);
        pages.push(lobby);

        for size in SIZES {
            let mut app = fits::app(size);
            app.add_systems(Startup, set_up);
            app.update();
            let root = fits::the_only::<Root>(&mut app);
            for page in &pages {
                app.world_mut()
                    .commands()
                    .entity(root)
                    .despawn_children()
                    .with_children(|root| spawn(root, page));
                fits::check(&mut app, root, &page.title);
            }
        }
    }

    /// Everything but whole sentences is in our own letters.
    #[test]
    fn no_word_of_ours_has_a_sign_that_is_missing() {
        for screen in screens() {
            for tool in TOOLS {
                let menu = menu(screen.clone(), &NAMES);
                let page = page(&menu, None, &seats(4, 1), tool, &TOOLS[..1]);
                let mut world = World::new();
                world.commands().spawn_empty().with_children(|root| spawn(root, &page));
                world.flush();
                for (text, font) in world.query::<(&Text, &TextFont)>().iter(&world) {
                    let is_sentence =
                        text.contains(". ") || text.contains(".t") || text.ends_with('.');
                    assert!(is_sentence, "{} has {text:?} in {font:?}", page.title);
                }
            }
        }
    }

    #[test]
    fn a_running_match_has_no_menu() {
        let mut menu = Menu::new("Sam", "");
        menu.show(Screen::Closed);
        assert_eq!(page(&menu, None, &Seats::default(), Tool::Xbox, &[]), Page::default());
    }

    #[test]
    fn a_free_place_says_how_to_sit_down() {
        let join = |seats: &Seats| who_plays(seats, Tool::Xbox, true).pop().unwrap().join;
        let a = Button::Round("A");
        assert_eq!(join(&Seats::default()), [a, Button::Key("Space")]);
        // There's only one keyboard.
        assert_eq!(join(&seats(2, 0)), [a]);
        assert_eq!(join(&seats(4, 0)), []);
    }

    #[test]
    fn the_winner_comes_first_in_the_list() {
        let about =
            Summary { began: 0, names: NAMES.map(String::from).into(), frames: 0, winner: Some(2) };
        let about = describe(&Entry { path: "a.replay".into(), about: Ok(about) });
        let names: Vec<&str> = about.names.iter().map(|(name, _)| name.as_str()).collect();
        assert_eq!(names, [NAMES[2], NAMES[0], NAMES[1], NAMES[3]]);
        // And everyone keeps their color.
        assert_eq!(about.names[0].1, name_and_color(2).1);
    }
}
