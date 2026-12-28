//! Draws the menu and the lobby. `menu.rs` decides what's on them.

use crate::Session;
use crate::address::with_port;
use crate::controls::{Device, MOST_PLAYERS, Seats};
use crate::menu::{Goal, Item, KEYPAD_WIDTH, Menu, Screen};
use crate::online::{How, Now, Online};
use crate::recording::{KEPT, now};
use crate::replays::{Entry, how_long_ago, time};
use crate::shown::name_and_color;
use bevy::prelude::*;
use bevy::ui::RelativeCursorPosition;

const LIT: Color = Color::srgb(1.0, 0.54, 0.08);
const WORDS: Color = Color::srgb(0.72, 0.75, 0.9);
const QUIET: Color = Color::srgb(0.42, 0.45, 0.62);
const WRONG: Color = Color::srgb(1.0, 0.45, 0.4);
const EDGE: Color = Color::srgb(0.16, 0.19, 0.38);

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
}

#[derive(Clone, Debug, PartialEq)]
enum Row {
    Words {
        text: String,
        size: f32,
        ink: Color,
    },
    /// A dot in a player's color, and who that is.
    Person {
        ink: Color,
        text: String,
    },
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
        keys: Vec<&'static str>,
        lit: usize,
    },
    /// When it was, who played, how long, and who won.
    Replay {
        item: usize,
        cells: [String; 4],
        lit: bool,
    },
    /// Some room between two groups.
    Gap,
}

fn words(text: impl Into<String>, size: f32, ink: Color) -> Row {
    Row::Words { text: text.into(), size, ink }
}

pub fn set_up(mut commands: Commands) {
    commands.spawn((
        Root,
        Node {
            position_type: PositionType::Absolute,
            width: percent(100),
            height: percent(100),
            align_items: AlignItems::Center,
            justify_content: JustifyContent::Center,
            ..default()
        },
        // The fight behind the menu stays visible, but it doesn't distract.
        BackgroundColor(Color::srgba(0.0, 0.0, 0.0, 0.55)),
        GlobalZIndex(1),
        Visibility::Hidden,
    ));
}

pub fn show(
    mut commands: Commands,
    session: Res<Session>,
    seats: Res<Seats>,
    mut root: Single<(Entity, &mut Visibility), With<Root>>,
    mut last: Local<Page>,
) {
    let page = page(&session.menu, session.online.as_ref(), &seats.devices);
    if page == *last {
        return;
    }
    let (root, visibility) = &mut *root;
    **visibility = if page.rows.is_empty() { Visibility::Hidden } else { Visibility::Visible };
    commands.entity(*root).despawn_children().with_children(|root| spawn(root, &page));
    *last = page;
}

fn page(menu: &Menu, online: Option<&Online>, devices: &[Device]) -> Page {
    let mut rows = Vec::new();
    let title = match menu.screen() {
        Screen::Closed => return Page::default(),
        Screen::Start => "SPIDERS",
        Screen::Form(Goal::Open) => "OPEN A MATCH",
        Screen::Form(Goal::Join) => "JOIN A MATCH",
        Screen::Keypad => "ADDRESS",
        Screen::Replays => {
            if menu.replays.is_empty() {
                let text = "There are none yet. Every match gets recorded by itself.";
                rows.push(words(text, 18.0, WORDS));
            }
            "REPLAYS"
        }
        Screen::Players(_) => {
            who_plays(&mut rows, devices);
            "WHO PLAYS HERE?"
        }
        Screen::Lobby(goal) => match online {
            Some(online) => lobby(&mut rows, *goal, online),
            None => "LOBBY",
        },
        Screen::Leave => {
            rows.push(words("The others play on without you.", 18.0, WORDS));
            "LEAVE THE MATCH?"
        }
        Screen::Over(why) => {
            rows.push(words(why, 18.0, WORDS));
            if online.is_some_and(Online::has_played) { "MATCH OVER" } else { "NO MATCH" }
        }
    };
    if *menu.screen() == Screen::Keypad {
        rows.push(words(format!("{}_", menu.address), 26.0, Color::WHITE));
        let keys = menu.items().iter().map(|item| keypad_label(*item)).collect();
        let lit = menu.items().iter().position(|item| Some(*item) == menu.lit());
        rows.extend([Row::Gap, Row::Keypad { keys, lit: lit.unwrap_or(0) }, Row::Gap]);
        rows.push(words("A presses a key, X takes one away, B goes back", 14.0, QUIET));
        return Page { title: title.into(), rows };
    }
    if !rows.is_empty() {
        rows.push(Row::Gap);
    }
    let can_start = online.is_none_or(Online::can_start);
    for (i, item) in menu.items().iter().enumerate() {
        let lit = Some(*item) == menu.lit();
        rows.push(match item {
            Item::Address => field(i, "Address", &menu.address, lit),
            Item::Name => field(i, "Your name", &menu.name, lit),
            Item::Replay(replay) => {
                let cells = menu.replays.get(*replay).map(describe).unwrap_or_default();
                Row::Replay { item: i, cells, lit }
            }
            _ => {
                let works = *item != Item::StartMatch || can_start;
                Row::Button { item: i, text: label(*item, menu, online), lit, works }
            }
        });
    }
    if let Some(note) = &menu.note {
        rows.push(words(note, 16.0, WRONG));
    }
    let help = match menu.screen() {
        Screen::Start => "Arrows and Enter, a gamepad, or the mouse      F11 full screen".into(),
        Screen::Players(_) => crate::controls_help(),
        Screen::Replays => format!(
            "The last {KEPT} stay in {}\nRename one to keep it for good. Whoever you send it to \
             also gets the names\nand your data files, because they belong to the match.",
            menu.replay_folder.display()
        ),
        _ => return Page { title: title.into(), rows },
    };
    rows.extend([Row::Gap, words(help, 13.0, QUIET)]);
    Page { title: title.into(), rows }
}

fn describe(entry: &Entry) -> [String; 4] {
    match &entry.about {
        Ok(about) => {
            let winner = about.winner.and_then(|winner| about.names.get(winner));
            [
                how_long_ago(about.began, now()),
                about.names.join(", "),
                time(about.frames),
                winner.map_or("no winner".into(), |name| format!("{name} won")),
            ]
        }
        Err(problem) => {
            let name = entry.path.file_name().unwrap_or_default().to_string_lossy().into_owned();
            [name, problem.clone(), String::new(), String::new()]
        }
    }
}

fn field(item: usize, label: &'static str, text: &str, lit: bool) -> Row {
    let text = if lit { format!("{text}_") } else { text.into() };
    Row::Field { item, label, text, lit }
}

fn label(item: Item, menu: &Menu, online: Option<&Online>) -> String {
    let opens = online.is_some_and(|online| matches!(online.plan.how, How::Open { .. }));
    let label = match item {
        Item::PlayHere => "Play on this screen",
        Item::Open => "Open an online match",
        Item::Join => "Join an online match",
        Item::Replays => "Watch a replay",
        Item::Older => "Older ones",
        Item::Newer => "Newer ones",
        Item::Quit => "Quit",
        Item::Next => "Next",
        Item::Connect if *menu.screen() == Screen::Players(Goal::Open) => "Open the match",
        Item::Connect => "Join the match",
        Item::StartMatch if !online.is_some_and(Online::can_start) => "Waiting for the others",
        Item::StartMatch => "Start the match",
        Item::Stay => "Keep playing",
        Item::LeaveMatch => "Leave",
        Item::Again if !online.is_some_and(Online::has_played) => "Try again",
        Item::Again if opens => "Open again",
        Item::Again => "Join again",
        Item::Back if matches!(menu.screen(), Screen::Over(_)) => "Back to the menu",
        Item::Back => "Back",
        // These have their own place on the screen.
        Item::Address | Item::Name | Item::Key(_) | Item::Replay(_) => "",
        Item::Erase | Item::Clear | Item::Done => "",
    };
    label.into()
}

fn keypad_label(item: Item) -> &'static str {
    match item {
        Item::Key(c) => {
            let all = "0123456789.:";
            all.find(c).map_or("", |at| &all[at..at + 1])
        }
        Item::Erase => "Delete",
        Item::Clear => "Clear",
        _ => "Done",
    }
}

fn who_plays(rows: &mut Vec<Row>, devices: &[Device]) {
    rows.push(words(
        "Everyone who plays at this computer:\npress Space, or A on a gamepad.",
        18.0,
        WORDS,
    ));
    let mut gamepads = 0;
    for device in devices {
        let text = match device {
            Device::KeyboardAndMouse => "Keyboard and mouse".into(),
            Device::Gamepad(_) => {
                gamepads += 1;
                format!("Gamepad {gamepads}")
            }
        };
        // The colors are handed out in the lobby.
        rows.push(Row::Person { ink: Color::WHITE, text });
    }
    if devices.is_empty() {
        rows.push(Row::Person { ink: EDGE, text: "Nobody yet".into() });
    }
}

/// Returns the title.
fn lobby(rows: &mut Vec<Row>, goal: Goal, online: &Online) -> &'static str {
    let title = if goal == Goal::Open { "YOUR MATCH IS OPEN" } else { "LOBBY" };
    let entries = match online.now() {
        Now::Lobby(entries) => entries,
        Now::Checking => {
            let text = "Checking that everyone can reach everyone...";
            rows.push(words(text, 18.0, WORDS));
            return title;
        }
        _ => Vec::new(),
    };
    match &online.plan.how {
        How::Open { port } => tell_the_others(rows, online, *port),
        How::Join(address) if entries.is_empty() => {
            let text = match (online.plan.again, online.now()) {
                (true, _) => "Waiting for the player who opens the match...".into(),
                (_, Now::LookingUp) => format!("Looking for {address}..."),
                _ => format!("Knocking at {address}..."),
            };
            rows.push(words(text, 18.0, WORDS));
            return title;
        }
        How::Join(_) => {
            let opener = entries.first().map_or("The opener", |entry| &entry.name);
            rows.push(words(format!("{opener} starts the match."), 18.0, WORDS));
        }
    }
    let mut seat = 0;
    for entry in &entries {
        for number in 1..=entry.players {
            let text = match entry.players {
                1 => entry.name.clone(),
                _ => format!("{} {number}", entry.name),
            };
            let (color, ink) = name_and_color(seat);
            rows.push(Row::Person { ink, text: format!("{text}   {color}") });
            seat += 1;
        }
    }
    for _ in seat..MOST_PLAYERS {
        rows.push(Row::Person { ink: EDGE, text: "free".into() });
    }
    title
}

fn tell_the_others(rows: &mut Vec<Row>, online: &Online, port: u16) {
    if online.own_addresses.is_empty() {
        let text = "I can't find the address of this computer. Is there a network?";
        rows.push(words(text, 18.0, WRONG));
        return;
    }
    // The computers also connect with each other, so a mix doesn't work.
    let title = match online.own_addresses.len() {
        1 => "The others join with this address:",
        _ => "The others join with one of these, all with the same:",
    };
    rows.push(words(title, 18.0, WORDS));
    for own in &online.own_addresses {
        rows.push(words(with_port(&own.ip.to_string(), port), 28.0, Color::WHITE));
        rows.push(words(own.reach, 14.0, QUIET));
    }
}

fn spawn(root: &mut ChildSpawnerCommands, page: &Page) {
    if page.rows.is_empty() {
        return;
    }
    let panel = Node {
        width: px(if page.title == "REPLAYS" { 860 } else { 640 }),
        flex_direction: FlexDirection::Column,
        align_items: AlignItems::Center,
        padding: UiRect::axes(px(28), px(26)),
        row_gap: px(9),
        border: px(1.5).all(),
        border_radius: BorderRadius::all(px(16)),
        ..default()
    };
    let paper = BackgroundColor(Color::srgba(0.012, 0.014, 0.035, 0.93));
    let panel = (panel, paper, BorderColor::all(EDGE), glow(EDGE, 34.0));
    root.spawn(panel).with_children(|panel| {
        let size = if page.title == "SPIDERS" { 60.0 } else { 32.0 };
        panel.spawn(text(&page.title, size, Color::WHITE));
        // A neon tube under the title.
        let tube = Node {
            width: px(if size > 40.0 { 300 } else { 180 }),
            height: px(3),
            margin: UiRect::bottom(px(12)),
            border_radius: BorderRadius::all(px(2)),
            ..default()
        };
        panel.spawn((tube, BackgroundColor(Color::srgb(1.0, 0.85, 0.65)), glow(LIT, 14.0)));
        for row in &page.rows {
            spawn_row(panel, row);
        }
    });
}

fn spawn_row(panel: &mut ChildSpawnerCommands, row: &Row) {
    match row {
        Row::Words { text: words, size, ink } => {
            panel.spawn(text(words, *size, *ink));
        }
        Row::Gap => {
            panel.spawn(Node { height: px(6), ..default() });
        }
        Row::Person { ink, text: name } => {
            let line = Node {
                width: px(300),
                align_items: AlignItems::Center,
                column_gap: px(14),
                ..default()
            };
            let dot = Node {
                width: px(13),
                height: px(13),
                border_radius: BorderRadius::all(percent(50)),
                ..default()
            };
            let letters = if *ink == EDGE { QUIET } else { *ink };
            panel.spawn(line).with_children(|line| {
                line.spawn((dot, BackgroundColor(*ink), glow(*ink, 9.0)));
                line.spawn(text(name, 20.0, letters));
            });
        }
        Row::Button { item, text: label, lit, works } => {
            let ink = match (*works, *lit) {
                (false, _) => QUIET,
                (_, true) => Color::WHITE,
                _ => WORDS,
            };
            spawn_item(panel, *item, px(380), *lit).with_child(text(label, 20.0, ink));
        }
        Row::Field { item, label, text: value, lit } => {
            spawn_item(panel, *item, px(540), *lit).with_children(|field| {
                let label_node = Node { width: px(130), ..default() };
                let ink = if *lit { WORDS } else { QUIET };
                field.spawn(label_node).with_child(text(label, 16.0, ink));
                let line = Node { width: px(350), overflow: Overflow::clip(), ..default() };
                field.spawn(line).with_child(text(value, 20.0, Color::WHITE));
            });
        }
        Row::Replay { item, cells, lit } => {
            let ink = if *lit { Color::WHITE } else { WORDS };
            spawn_item(panel, *item, px(800), *lit).with_children(|line| {
                for (cell, width) in cells.iter().zip([170, 350, 70, 180]) {
                    let node = Node { width: px(width), overflow: Overflow::clip(), ..default() };
                    line.spawn(node).with_children(|node| {
                        // What doesn't fit gets cut off, not put on a second line.
                        node.spawn(text(cell, 17.0, ink)).insert(TextLayout::no_wrap());
                    });
                }
            });
        }
        Row::Keypad { keys, lit } => {
            let grid = Node {
                width: px(110 * KEYPAD_WIDTH as i32),
                flex_wrap: FlexWrap::Wrap,
                justify_content: JustifyContent::Center,
                column_gap: px(8),
                row_gap: px(8),
                ..default()
            };
            panel.spawn(grid).with_children(|grid| {
                for (i, key) in keys.iter().enumerate() {
                    let size = if key.len() > 1 { 16.0 } else { 24.0 };
                    let ink = if i == *lit { Color::WHITE } else { WORDS };
                    spawn_item(grid, i, px(100), i == *lit).with_child(text(key, size, ink));
                }
            });
        }
    }
}

/// A box that can be picked. The lit one glows.
fn spawn_item<'a>(
    parent: &'a mut ChildSpawnerCommands,
    item: usize,
    width: Val,
    lit: bool,
) -> EntityCommands<'a> {
    let node = Node {
        width,
        height: px(44),
        align_items: AlignItems::Center,
        justify_content: JustifyContent::Center,
        border: px(1.5).all(),
        border_radius: BorderRadius::all(px(9)),
        ..default()
    };
    let (edge, inside, light) = match lit {
        true => (LIT, Color::srgba(0.30, 0.13, 0.01, 0.75), glow(LIT, 16.0)),
        false => (EDGE, Color::srgba(0.03, 0.035, 0.08, 0.8), glow(Color::NONE, 0.0)),
    };
    let colors = (BackgroundColor(inside), BorderColor::all(edge), light);
    parent.spawn((ItemNode(item), RelativeCursorPosition::default(), node, colors))
}

fn text(words: &str, size: f32, ink: Color) -> impl Bundle + use<> {
    (
        Text::new(words),
        TextFont { font_size: FontSize::Px(size), ..default() },
        TextColor(ink),
        // The name of a folder can be longer than a line, without any space in it.
        TextLayout::justify(Justify::Center).with_linebreak(LineBreak::WordOrCharacter),
    )
}

/// Light around a box.
fn glow(ink: Color, reach: f32) -> BoxShadow {
    BoxShadow::new(ink.with_alpha(0.55 * ink.alpha()), px(0), px(0), px(1), px(reach))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::replays::Summary;

    /// Bevy only notices at run time when something on a screen doesn't fit
    /// together.
    #[test]
    fn every_screen_can_be_drawn() {
        let screens = [
            Screen::Start,
            Screen::Form(Goal::Open),
            Screen::Form(Goal::Join),
            Screen::Keypad,
            Screen::Replays,
            Screen::Players(Goal::Open),
            Screen::Lobby(Goal::Join),
            Screen::Leave,
            Screen::Over("Gone.".into()),
        ];
        let mut world = World::new();
        for screen in screens {
            let mut menu = Menu::new("Sam", "192.0.2.10");
            let names = vec!["Sam".into(), "Ann".into()];
            let about = Summary { began: 0, names, frames: 600, winner: Some(1) };
            menu.replays = [Ok(about), Err("It's broken.".into())]
                .map(|about| Entry { path: "a.replay".into(), about })
                .into();
            menu.show(screen);
            menu.note = Some("Something is wrong.".into());
            let page = page(&menu, None, &[Device::KeyboardAndMouse]);
            assert!(!page.title.is_empty());
            world.commands().spawn_empty().with_children(|root| spawn(root, &page));
            world.flush();
        }
        let items = world.query::<&ItemNode>().iter(&world).count();
        assert_eq!(items, 5 + 3 + 4 + 15 + 3 + 2 + 1 + 2 + 2);
    }

    #[test]
    fn a_running_match_has_no_menu() {
        let mut menu = Menu::new("Sam", "");
        menu.show(Screen::Closed);
        assert_eq!(page(&menu, None, &[]), Page::default());
    }
}
