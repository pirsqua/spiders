//! Draws the menu and the lobby. `menu.rs` decides what's on them.

use crate::Session;
use crate::address::{Own, with_port};
use crate::comfort::{Amount, Comfort};
use crate::controls::{MOST_PLAYERS, Pick, Seats};
use crate::draw::{PLAYERS, sword_ink};
use crate::hints::{self, Button, Hint, Tool};
use crate::lettering::{Motif, Painted, SWORD_HIGH, SWORD_ROOM};
use crate::look::{
    EDGE, LIT, ON_LIT, PICK, QUIET, READ, SMALL, WORDS, glow, plain, spawn_buttons, spawn_controls,
    spawn_edge, spawn_fitting, spawn_hints, spawn_letters, spawn_slab,
};
use crate::looks::Looks;
use crate::menu::{Ahead, Goal, Item, Menu, Screen};
use crate::online::{How, Now, Online};
use crate::paint::Ink;
use crate::picks::{self, Choices, LEVELS, OFTEN};
use crate::recording::{KEPT, now};
use crate::replays::{Entry, how_long_ago, time};
use crate::sign::LEAN;
use bevy::prelude::*;
use bevy::ui::RelativeCursorPosition;
use harness::looks::{self, BOT_HEAD, is_free};
use sim::{FRAMES_PER_SECOND, ModifierPick, Often, WeaponKind, WeaponPicks};
use std::time::Duration;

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
    /// The maps, next to each other.
    Maps(Vec<Card>),
    /// Modifiers or settings, one below the other.
    Switches(Vec<Switch>),
    /// Buttons next to each other: the item, what it says, and whether it's lit
    /// and works.
    Buttons(Vec<(usize, String, [bool; 2])>),
    /// Whose gamepad is gone.
    Lost(Vec<(&'static str, Color)>),
    /// What the others type, and who can use it.
    Addresses(Vec<(String, &'static str)>),
    Button {
        item: usize,
        text: String,
        lit: bool,
        works: bool,
        high: f32,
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
    /// The colors that they can pick from, for the players here.
    colors: Option<Motif>,
    /// What they hold.
    sword: Option<picks::Sword>,
    /// What left and right change right now. Nothing if they never do.
    picking: Option<Pick>,
    /// What to press to sit down here.
    join: Vec<Button>,
}

/// One of the maps.
#[derive(Clone, Debug, PartialEq)]
struct Card {
    item: usize,
    map: picks::Place,
    lit: bool,
    /// There's a place to start for everybody.
    works: bool,
}

/// Something with a few steps from off to all of it, like a modifier.
#[derive(Clone, Debug, PartialEq)]
struct Switch {
    item: usize,
    name: String,
    does: String,
    steps: Vec<&'static str>,
    /// Which of the steps it is.
    now: usize,
    lit: bool,
    /// It counts. Without any weapons it doesn't matter which kinds are on.
    counts: bool,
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
            lost_gamepads(&mut rows, seats, online, tool);
            if seats.lost().is_empty() {
                // There's less room than in the lobby, so the weapons are in few words.
                let weapons = match menu.weapons == WeaponPicks::default() {
                    true => None,
                    false => Some(weapons_button(menu)),
                };
                let names = weapons.into_iter().chain(menu.choices.names_of(&menu.modifiers));
                rows.extend(in_lines(&names.collect::<Vec<_>>()));
            }
            "PAUSED"
        }
        Screen::Replays => {
            if menu.replays.is_empty() {
                rows.push(line("None yet. Every match gets recorded.", READ, WORDS));
            }
            "REPLAYS"
        }
        Screen::Players(_) | Screen::JoinHere => {
            let bots = match menu.screen() {
                Screen::JoinHere => menu.bot_count(),
                _ => 0,
            };
            rows.push(Row::Places(who_plays(seats, tool, &menu.choices, bots, &menu.bots.skill)));
            if seats.devices.is_empty() {
                // Nobody can go on yet. How to sit down is on every place.
                hints.remove(0);
            } else {
                hints.insert(0, hints::change_picks(tool, "head, color and sword"));
            }
            "WHO PLAYS?"
        }
        Screen::Map(ahead) => {
            let players = match ahead {
                Ahead::Match => seats.devices.len() + menu.bot_count(),
                // Others can still come.
                Ahead::Lobby => MOST_PLAYERS,
            };
            rows.push(Row::Maps(maps(menu, players)));
            "WHERE?"
        }
        Screen::Modifiers(_) => {
            rows.push(Row::Switches(switches(menu)));
            "MODIFIERS"
        }
        Screen::Weapons(_) => {
            rows.push(Row::Switches(weapons(menu)));
            "WEAPONS"
        }
        Screen::Comfort(_) => {
            rows.push(Row::Switches(comforts(menu)));
            rows.push(Row::Gap);
            rows.push(line("Only for this screen. A match stays the same.", SMALL, WORDS));
            "SHAKE AND FLASHES"
        }
        Screen::Lobby(goal) => {
            if let Some(online) = online {
                lobby(&mut rows, *goal, online, seats, menu);
            }
            lost_gamepads(&mut rows, seats, online, tool);
            "LOBBY"
        }
        Screen::Waiting => {
            rows.extend(online.into_iter().flat_map(waiting));
            lost_gamepads(&mut rows, seats, online, tool);
            "WAITING"
        }
        Screen::Returning => {
            rows.extend(online.into_iter().flat_map(returning));
            lost_gamepads(&mut rows, seats, online, tool);
            "GETTING BACK IN"
        }
        Screen::Leave => {
            lost_gamepads(&mut rows, seats, online, tool);
            rows.push(line("The others play on.", READ, WORDS));
            "LEAVE?"
        }
        Screen::Over(why) => {
            rows.push(note(why, Color::WHITE));
            match online {
                Some(online) if online.nobody_answered() => "NO ANSWER",
                Some(online) if online.has_played() => "MATCH OVER",
                _ => "NO MATCH",
            }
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
    // Whoever opened the match has the fullest screen of all, and the room is needed.
    if !rows.is_empty() && *menu.screen() != Screen::Lobby(Goal::Open) {
        rows.push(Row::Gap);
    }
    let can_start = online.is_none_or(Online::can_start);
    // Below the players there's only room for one line of buttons.
    let is_in_line = *menu.screen() == Screen::JoinHere;
    let mut line_of_buttons = Vec::new();
    // The same goes for these two, in the lobby of whoever opened the match.
    let in_pairs = *menu.screen() == Screen::Lobby(Goal::Open) && {
        let items = menu.items();
        items.contains(&Item::Weapons) && items.contains(&Item::Modifiers)
    };
    // The pause has the most of them, once somebody new wants to join.
    let is_crowded = *menu.screen() == Screen::Paused && menu.one_more.is_some();
    let high = if is_crowded { LOW_BUTTON } else { BUTTON };
    for (i, item) in menu.items().iter().enumerate() {
        let lit = Some(*item) == menu.lit();
        rows.push(match item {
            // They're there already.
            Item::Map(_) | Item::Modifier(_) | Item::Shake | Item::Flashes => continue,
            Item::Often | Item::Weapon(_) => continue,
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
                let is_alone =
                    *item == Item::StartHere && seats.devices.len() == 1 && menu.bot_count() == 0;
                let text = if is_alone { "Practice alone" } else { label(*item, menu, online) };
                let text = match (item, menu.one_more) {
                    (Item::OneMore, Some(players)) => format!("New match for {players}"),
                    (Item::PickMap, _) => match online.map(Online::now) {
                        Some(Now::Lobby(lobby)) => {
                            format!("{}, {}", map_name(menu, &lobby.maps), first_to(menu.wins()))
                        }
                        _ => "Map".into(),
                    },
                    (Item::Modifiers, _) => match menu.modifiers.len() {
                        0 => "Modifiers: none".into(),
                        count => format!("Modifiers: {count} on"),
                    },
                    (Item::Weapons, _) => weapons_button(menu),
                    (Item::Bots, _) if menu.bot_count() == 0 => "Bots: none".into(),
                    (Item::Bots, _) => format!("Bots: {}", menu.bot_count()),
                    (Item::Skill, _) => menu.bots.skill.clone(),
                    (Item::Wins, _) => format!("Rounds to win: {}", menu.wins()),
                    (Item::Volume, _) if menu.volume == 0 => "Volume off".into(),
                    (Item::Volume, _) => format!("Volume {}", menu.volume),
                    _ => text.into(),
                };
                // On these, left and right do something.
                let turns = matches!(item, Item::Wins | Item::Volume);
                let text = if turns && lit { format!("<  {text}  >") } else { text };
                if is_in_line {
                    // The way back is on the left.
                    line_of_buttons.insert(0, (i, text, [lit, works]));
                    continue;
                }
                match item {
                    Item::Weapons if in_pairs => {
                        line_of_buttons.push((i, text, [lit, works]));
                        continue;
                    }
                    Item::Modifiers if in_pairs => {
                        line_of_buttons.push((i, text, [lit, works]));
                        Row::Buttons(std::mem::take(&mut line_of_buttons))
                    }
                    _ => Row::Button { item: i, text, lit, works, high },
                }
            }
        });
    }
    if is_in_line {
        rows.push(Row::Buttons(line_of_buttons));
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
                rows.extend((!is_crowded).then_some(Row::Gap));
                rows.push(Row::Hints(hints::clicks()));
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
            let color = |player| about.looks.ink(player);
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
    let can_try_again = |online: &Online| !online.has_played() || online.nobody_answered();
    match item {
        Item::BackToMatch => "Back to the match",
        Item::PlayHere => "Play here",
        Item::Open => "Open online",
        Item::Join => "Join online",
        Item::Replays => "Replays",
        Item::Older => "Older",
        Item::Newer => "Newer",
        Item::Comfort => "Shake and flashes",
        Item::Quit => "Quit",
        Item::StartHere => "Next",
        Item::PickAgain => "Picks and map",
        Item::GoOn => "Go on",
        Item::Restart => "Start over",
        Item::LeaveMatch if *menu.screen() == Screen::Paused => "Menu",
        Item::Next => "Next",
        Item::Connect if *menu.screen() == Screen::Players(Goal::Open) => "Open",
        Item::Connect => "Join",
        Item::StartMatch if !online.is_some_and(Online::can_start) => "Waiting...",
        Item::StartMatch => "Start",
        Item::Stay => "Keep playing",
        Item::LeaveMatch if *menu.screen() == Screen::Waiting => "End the match",
        Item::LeaveMatch => "Leave",
        Item::Again if online.is_none_or(can_try_again) => "Try again",
        Item::Again if opens => "Open again",
        Item::Again => "Join again",
        Item::Back if matches!(menu.screen(), Screen::Over(_)) => "Menu",
        Item::Back
            if matches!(
                menu.screen(),
                Screen::Modifiers(_) | Screen::Weapons(_) | Screen::Comfort(_)
            ) =>
        {
            "Done"
        }
        Item::Back => "Back",
        // These have their own place on the screen, or a number in them.
        Item::Address | Item::Name | Item::Key(_) | Item::Replay(_) => "",
        Item::OneMore | Item::Volume | Item::Map(_) | Item::PickMap => "",
        Item::Weapons | Item::Often | Item::Weapon(_) => "",
        Item::Modifiers | Item::Modifier(_) | Item::Wins | Item::Bots | Item::Skill => "",
        Item::Erase | Item::Clear | Item::Done | Item::Shake | Item::Flashes => "",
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
fn lost_gamepads(rows: &mut Vec<Row>, seats: &Seats, online: Option<&Online>, tool: Tool) {
    let lost = seats.lost();
    if !lost.is_empty() {
        if matches!(rows.last(), Some(Row::Line { high, .. }) if *high >= BIG) {
            rows.push(Row::Gap);
        }
        let here = || (seats.looks(), 0);
        let (looks, first) = online.and_then(Online::looks).unwrap_or_else(here);
        let who = lost.into_iter().map(|seat| first + seat);
        let who = who.map(|player| (looks.name(player), looks.ink(player)));
        rows.push(Row::Lost(who.collect()));
        rows.push(Row::Hints(vec![hints::join(tool, seats, "Plug it in, or go on with another")]));
    }
}

/// A place for everyone who can play, whether somebody has it or not. The bots come right
/// after the people.
fn who_plays(seats: &Seats, tool: Tool, choices: &Choices, bots: usize, skill: &str) -> Vec<Place> {
    // They have the color that whoever sits down there gets.
    let in_match = Looks::new(&seats.wishes());
    let first_bot = seats.devices.len().max(1);
    // Once there's no free place, people can still have a bot's.
    let is_full = !seats.devices.is_empty() && first_bot + bots == MOST_PLAYERS;
    let (looks, swords, picking) = (seats.looks(), seats.swords(), seats.picking());
    let place = |player: usize| {
        if player >= seats.devices.len() {
            let join = hints::join(tool, seats, "").buttons;
            if (first_bot..first_bot + bots).contains(&player) {
                let color = in_match.color(player);
                return Place {
                    ink: in_match.ink(player),
                    picture: Some(Motif::Head(looks::head(player, BOT_HEAD), color)),
                    with: format!("{skill} bot"),
                    join: if is_full { join } else { Vec::new() },
                    ..free(in_match.name(player))
                };
            }
            return Place { join, ..free("Join") };
        }
        Place {
            ink: looks.ink(player),
            picture: Some(Motif::Head(looks.head(player), looks.color(player))),
            with: seats.name(player),
            colors: Some(row_of_colors(&looks, player)),
            sword: choices.sword(&swords[player]).cloned(),
            picking: Some(picking[player]),
            ..free(looks.name(player))
        }
    };
    (0..MOST_PLAYERS).map(place).collect()
}

/// The colors that this player can pick from, next to everybody else.
fn row_of_colors(looks: &Looks, player: usize) -> Motif {
    let others = looks.others(player);
    let taken = (0..PLAYERS.len()).filter(|color| !is_free(*color, &others)).collect();
    Motif::Colors { picked: looks.color(player), taken }
}

/// How many maps fit next to each other.
const MAPS_SHOWN: usize = 3;

/// How many of them the card for all maps shows.
const MOST_IN_A_PICTURE: usize = 3;
/// Between those.
const MAP_GAP: f32 = 8.0;

/// The picked one and the ones around it.
fn maps(menu: &Menu, players: usize) -> Vec<Card> {
    let all = &menu.choices.maps;
    let last_first = all.len().saturating_sub(MAPS_SHOWN);
    let first = menu.map.saturating_sub(MAPS_SHOWN / 2).min(last_first);
    let card = |(item, map): (usize, &picks::Place)| Card {
        item,
        map: map.clone(),
        lit: menu.lit() == Some(Item::Map(item)),
        works: players <= map.most_players,
    };
    all.iter().enumerate().skip(first).take(MAPS_SHOWN).map(card).collect()
}

/// How many modifiers fit below each other.
const MODIFIERS_SHOWN: usize = 7;

/// All of them, or the lit one and the ones around it.
fn switches(menu: &Menu) -> Vec<Switch> {
    let all = &menu.choices.modifiers;
    let lit = match menu.lit() {
        Some(Item::Modifier(number)) => number,
        _ => all.len(),
    };
    let last_first = all.len().saturating_sub(MODIFIERS_SHOWN);
    let first = lit.saturating_sub(MODIFIERS_SHOWN / 2).min(last_first);
    let switch = |(item, twist): (usize, &picks::Twist)| Switch {
        item,
        name: twist.name.clone(),
        does: twist.does.clone(),
        steps: vec!["off", "on", "strong"],
        now: LEVELS
            .iter()
            .position(|it| *it == picks::level_of(&menu.modifiers, &twist.id))
            .unwrap_or(0),
        lit: item == lit,
        counts: true,
    };
    all.iter().enumerate().skip(first).take(MODIFIERS_SHOWN).map(switch).collect()
}

/// The two for shaking and flashes.
fn comforts(menu: &Menu) -> Vec<Switch> {
    let Comfort { shake, flashes } = menu.comfort;
    let all = [
        (Item::Shake, "Screen shake", "how far hits push the picture", shake),
        (Item::Flashes, "Flashes", "how brightly hits light it up", flashes),
    ];
    let switch = |(item, (what, name, does, amount)): (usize, (Item, &str, &str, Amount))| Switch {
        item,
        name: name.into(),
        does: does.into(),
        steps: Amount::ALL.map(Amount::name).into(),
        now: amount as usize,
        lit: menu.lit() == Some(what),
        counts: true,
    };
    all.into_iter().enumerate().map(switch).collect()
}

/// How many weapons appear, and then each kind.
fn weapons(menu: &Menu) -> Vec<Switch> {
    let (picks, lit) = (&menu.weapons, menu.lit());
    let how_many = Switch {
        item: 0,
        name: "How many".into(),
        does: String::new(),
        steps: OFTEN.map(|(_, name)| name).into(),
        now: picks::often_step(picks),
        lit: lit == Some(Item::Often),
        counts: true,
    };
    let kind = |(number, kind): (usize, &WeaponKind)| Switch {
        item: number + 1,
        name: picks::weapon_name(*kind).0.into(),
        does: String::new(),
        steps: vec!["off", "on"],
        now: usize::from(!picks.off.contains(kind)),
        lit: lit == Some(Item::Weapon(number)),
        counts: picks.often != Often::Never,
    };
    [how_many].into_iter().chain(WeaponKind::ALL.iter().enumerate().map(kind)).collect()
}

fn weapons_button(menu: &Menu) -> String {
    format!("Weapons: {}", picks::weapons_in_short(&menu.weapons))
}

/// What's different from usual: the weapons, and then the modifiers. Nothing if nothing is.
fn with_rules(menu: &Menu, weapons: &WeaponPicks, modifiers: &[ModifierPick]) -> Vec<Row> {
    let weapons = picks::weapons_in_words(weapons).map(|text| line(text, SMALL, LIT));
    weapons.into_iter().chain(in_lines(&menu.choices.names_of(modifiers))).collect()
}

/// What's on, in as many lines as that takes.
fn in_lines(names: &[String]) -> Vec<Row> {
    names.chunks(3).map(|names| line(names.join(",  "), SMALL, LIT)).collect()
}

fn free(name: &str) -> Place {
    Place {
        ink: SLAB_EDGE,
        picture: None,
        name: name.into(),
        with: String::new(),
        colors: None,
        sword: None,
        picking: None,
        join: Vec::new(),
    }
}

/// What people call this map.
fn map_name<'a>(menu: &'a Menu, maps: &'a [String]) -> &'a str {
    let map = menu.choices.map_number(maps).and_then(|number| menu.choices.maps.get(number));
    map.map_or(maps.first().map_or("", String::as_str), |map| &map.name)
}

/// How long a match takes, in the words that people use for it.
fn first_to(wins: u32) -> String {
    format!("first to {wins}")
}

/// On the screens where people wait for somebody there's nothing else to read.
const BIG: f32 = 30.0;
const CLOCK: f32 = 62.0;

/// Minutes and seconds. The last one is still there until it's over.
fn clock(left: Duration) -> Row {
    line(time(left.as_secs_f32().ceil() as u32 * FRAMES_PER_SECOND), CLOCK, Color::WHITE)
}

/// For the last one in a match, who can't play the next round alone.
fn waiting(online: &Online) -> Vec<Row> {
    let Now::Waiting(left) = online.now() else { return Vec::new() };
    who_is_missing(&online.who_dropped_out(), left)
}

fn who_is_missing(names: &[String], left: Duration) -> Vec<Row> {
    let names = match names {
        [one] => one.clone(),
        [one, other] => format!("{one} and {other}"),
        _ => "Everybody".into(),
    };
    vec![line(format!("{names} dropped out"), BIG, WORDS), Row::Gap, clock(left)]
}

/// For somebody who lost the others, or has closed the game.
fn returning(online: &Online) -> Vec<Row> {
    let Now::Returning(returning) = online.now() else { return Vec::new() };
    match returning.plan() {
        _ if returning.is_in_line() => in_line(),
        Some(_) => vec![line("Not everybody answers yet", BIG, WORDS)],
        None => nobody_yet(returning.time_left()),
    }
}

fn in_line() -> Vec<Row> {
    vec![line("You play again next round", BIG, Color::WHITE)]
}

fn nobody_yet(left: Duration) -> Vec<Row> {
    vec![line("Nobody answers yet", BIG, WORDS), Row::Gap, clock(left)]
}

fn lobby(rows: &mut Vec<Row>, goal: Goal, online: &Online, seats: &Seats, menu: &Menu) {
    let lobby = match online.now() {
        Now::Lobby(lobby) => lobby,
        Now::Checking => {
            return rows.push(line("Checking all connections...", READ, WORDS));
        }
        _ => net::Lobby::default(),
    };
    let entries = &lobby.machines;
    match &online.plan.how {
        // Whoever has lost a gamepad has something else to read, and there's no room for
        // both.
        How::Open { .. } if !seats.lost().is_empty() => {}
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
            let map = map_name(menu, &lobby.maps);
            let wins = first_to(lobby.wins_needed.unwrap_or(menu.choices.usual_wins));
            rows.push(line(format!("{opener} starts the match on {map}, {wins}"), READ, WORDS));
            rows.extend(with_rules(menu, &lobby.weapons, &lobby.modifiers));
        }
    }
    if goal == Goal::Join {
        rows.push(Row::Gap);
    }
    rows.push(Row::Places(places_in_lobby(&lobby, seats, &menu.choices, goal)));
}

/// Everybody with their look and their sword. Only the players here have arrows around
/// theirs.
fn places_in_lobby(lobby: &net::Lobby, seats: &Seats, choices: &Choices, goal: Goal) -> Vec<Place> {
    let mut places = Vec::new();
    let players = lobby.machines.iter().flat_map(|machine| &machine.players);
    let looks = Looks::new(players.map(|player| &player.look));
    for (machine, entry) in lobby.machines.iter().enumerate() {
        for (i, player) in entry.players.iter().enumerate() {
            let name = match entry.players.len() {
                1 => entry.name.clone(),
                _ => format!("{} {}", entry.name, i + 1),
            };
            let seat = places.len();
            let is_mine = machine == lobby.you && i < seats.devices.len();
            places.push(Place {
                ink: looks.ink(seat),
                picture: Some(Motif::Head(looks.head(seat), looks.color(seat))),
                sword: choices.held_by(&player.spider).cloned(),
                colors: is_mine.then(|| row_of_colors(&looks, seat)),
                picking: is_mine.then(|| seats.picking()[i]),
                ..free(&name)
            });
        }
    }
    let waits = if goal == Goal::Open { "Free" } else { "" };
    places.resize(places.len().max(MOST_PLAYERS), free(waits));
    places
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
        Row::Places(places) => spawn_places(panel, places),
        Row::Maps(cards) => spawn_maps(panel, cards),
        Row::Switches(switches) => {
            let column =
                Node { flex_direction: FlexDirection::Column, row_gap: px(8), ..default() };
            panel.spawn(column).with_children(|column| {
                for switch in switches {
                    spawn_switch(column, switch);
                }
            });
        }
        Row::Buttons(buttons) => {
            panel.spawn(in_a_row(12.0)).with_children(|row| {
                let wide = if buttons.len() > 2 { 270.0 } else { 400.0 };
                for (item, text, how) in buttons {
                    spawn_word(row, *item, text, *how, Vec2::new(wide, BUTTON));
                }
            });
        }
        Row::Lost(players) => {
            panel.spawn(in_a_row(16.0)).with_children(|row| {
                for (color, ink) in players {
                    spawn_letters(row, color, READ, *ink);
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
        Row::Button { item, text, lit, works, high } => {
            spawn_word(panel, *item, text, [*lit, *works], Vec2::new(400.0, *high));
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

/// How high a button is, and how high where there are a lot of them.
const BUTTON: f32 = 48.0;
const LOW_BUTTON: f32 = 42.0;

/// A button with a word on it.
fn spawn_word(
    parent: &mut ChildSpawnerCommands,
    item: usize,
    text: &str,
    [lit, works]: [bool; 2],
    size: Vec2,
) {
    let ink = match (works, lit) {
        (false, true) => SLAB_EDGE,
        (false, _) => QUIET,
        (_, true) => ON_LIT,
        _ => WORDS,
    };
    spawn_item(parent, item, size, lit, false).with_children(|button| {
        spawn_fitting(button, text, PICK, size.x - 40.0, ink);
    });
}

/// The slab of a player: alone, with a sword on it, and with a sword where
/// there's less room. For the last two, that's also how big the head is.
const SLAB: Vec2 = Vec2::new(292.0, 226.0);
const WITH_SWORD: [f32; 2] = [320.0, 88.0];
const IN_LOBBY: [f32; 2] = [244.0, 76.0];

/// The row of colors on it.
const COLORS: Vec2 = Vec2::new(190.0, 19.0);

/// How many pixels a meter of a sword has there, and how long the arrows leave
/// room for.
const SWORD_SCALE: f32 = 25.0;
const LONGEST: f32 = 6.0;

/// A slab leans, so further down its middle is further left. That's for something
/// so many pixels below the middle of the slab.
fn on_slab(below: f32) -> Node {
    let by = px(2.0 * below.abs() * LEAN);
    let margin = if below > 0.0 { UiRect::right(by) } else { UiRect::left(by) };
    Node { margin, flex_shrink: 0.0, ..default() }
}

fn spawn_places(panel: &mut ChildSpawnerCommands, places: &[Place]) {
    let has_swords = places.iter().any(|place| place.sword.is_some());
    let [high, head] = match places.iter().any(|place| !place.with.is_empty()) {
        _ if !has_swords => [SLAB.y, 116.0],
        true => WITH_SWORD,
        false => IN_LOBBY,
    };
    panel.spawn(in_a_row(10.0)).with_children(|row| {
        for place in places {
            spawn_place(row, place, high, head);
        }
    });
}

/// A player with a big head on a slab of their own, or an invitation.
fn spawn_place(row: &mut ChildSpawnerCommands, place: &Place, high: f32, head: f32) {
    let size = Vec2::new(SLAB.x, high);
    let gap = if place.sword.is_some() { 9.0 } else { 13.0 };
    // What's on it from top to bottom, and how high each of them is.
    let sword_high = SWORD_HIGH * SWORD_SCALE;
    let is_there = |is_there: bool, high: f32| if is_there { high + gap } else { 0.0 };
    let on_top = is_there(place.picture.is_some(), head) + is_there(!place.join.is_empty(), 34.0);
    let with = is_there(!place.with.is_empty(), SMALL);
    let sword = is_there(place.sword.is_some(), sword_high + gap + READ + gap + SMALL);
    // Wherever there are swords, somebody can pick a color as well.
    let with_colors = is_there(place.sword.is_some(), COLORS.y);
    let mut top = -(on_top + READ + gap + with + with_colors + sword - gap) / 2.0;
    let arrows = |pick: Pick| place.picking.map(|now| now == pick);
    // The place of the next one, so high.
    let mut next = |high: f32| {
        let middle = top + high / 2.0;
        top += high + gap;
        on_slab(middle)
    };
    let node = Node {
        width: px(size.x),
        height: px(size.y),
        flex_direction: FlexDirection::Column,
        align_items: AlignItems::Center,
        justify_content: JustifyContent::Center,
        row_gap: px(gap),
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
                width: px(SLAB.x - 60.0),
                height: px(SLAB.y - 8.0),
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
            let picture = Painted::new(picture.clone(), head, head);
            spawn_choice(slab, picture, head, arrows(Pick::Head), next(head));
        }
        if !place.join.is_empty() {
            next(34.0);
            spawn_buttons(slab, &place.join);
        }
        let ink = match (&place.picture, place.join.is_empty()) {
            (Some(_), _) => place.ink,
            (None, false) => Color::WHITE,
            (None, true) => QUIET,
        };
        spawn_fitting(slab, &place.name, READ, size.x - 74.0, ink).insert(next(READ));
        if !place.with.is_empty() {
            spawn_letters(slab, &place.with, SMALL, WORDS).insert(next(SMALL));
        }
        if let Some(colors) = &place.colors {
            let row = Painted::new(colors.clone(), COLORS.x, COLORS.y);
            spawn_choice(slab, row, COLORS.x, arrows(Pick::Color), next(COLORS.y));
        } else if with_colors > 0.0 {
            // So that everybody's sword is as high up as the others.
            slab.spawn(Node { height: px(COLORS.y), ..next(COLORS.y) });
        }
        let Some(sword) = &place.sword else { return };
        let long = (sword.length.min(LONGEST) + SWORD_ROOM) * SWORD_SCALE;
        let picture = Painted::new(Motif::Sword(sword.id.clone()), long, sword_high);
        // The arrows stay where they are, however long it is.
        let widest = (LONGEST + SWORD_ROOM) * SWORD_SCALE;
        spawn_choice(slab, picture, widest, arrows(Pick::Sword), next(sword_high));
        let ink = readable(sword_ink(&sword.id));
        spawn_fitting(slab, &sword.name, READ, 200.0, ink).insert(next(READ));
        let about = format!("{} m, {}", sword.length, sword.good_at);
        spawn_fitting(slab, &about, SMALL, 206.0, WORDS).insert(next(SMALL));
    });
}

/// Something between two arrows. They're bright while left and right change it, and
/// aren't there at all if nothing can.
fn spawn_choice(
    slab: &mut ChildSpawnerCommands,
    picture: impl Bundle,
    wide: f32,
    arrows: Option<bool>,
    place: Node,
) {
    let line = Node { margin: place.margin, ..in_a_row(10.0) };
    slab.spawn(line).with_children(|line| {
        let ink = arrows.map(|now| if now { Color::WHITE } else { EDGE });
        if let Some(ink) = ink {
            spawn_letters(line, "<", PICK, ink);
        }
        let middle = Node { width: px(wide), ..in_a_row(0.0) };
        line.spawn(middle).with_children(|middle| _ = middle.spawn(picture));
        if let Some(ink) = ink {
            spawn_letters(line, ">", PICK, ink);
        }
    });
}

/// A blade's color for words: pale enough that also blue can be read on black.
fn readable(ink: Ink) -> Color {
    let Ink(red, green, blue, _) = ink.mix(Ink(1.0, 1.0, 1.0, 1.0), 0.16);
    Color::linear_rgb(red, green, blue)
}

/// Each map on its own slab. All of them have the same scale, so you see which one
/// is bigger.
fn spawn_maps(panel: &mut ChildSpawnerCommands, cards: &[Card]) {
    const PICTURE: Vec2 = Vec2::new(286.0, 163.0);
    let sketches = cards.iter().flat_map(|card| &card.map.sketches);
    let biggest = sketches.map(|sketch| sketch.size()).fold(Vec2::ONE, Vec2::max);
    let scale = (PICTURE / biggest).min_element();
    panel.spawn(in_a_row(10.0)).with_children(|row| {
        for card in cards {
            spawn_map(row, card, PICTURE, scale);
        }
    });
}

fn spawn_map(row: &mut ChildSpawnerCommands, card: &Card, picture: Vec2, scale: f32) {
    let size = Vec2::new(picture.x + 108.0, picture.y + 98.0);
    let loud = if card.lit { LIT } else { WORDS };
    let mut item = spawn_item(row, card.item, size, false, true);
    if card.lit {
        item.insert(glow(LIT.with_alpha(0.6), 18.0));
    }
    item.with_children(|slab| {
        if card.lit {
            // Nothing of the glow behind it shines through.
            spawn_slab(slab, size.x, size.y, DARK.with_alpha(1.0));
            spawn_edge(slab, size.x, size.y, LIT);
        }
        let column = Node {
            flex_direction: FlexDirection::Column,
            align_items: AlignItems::Center,
            row_gap: px(10),
            ..default()
        };
        slab.spawn(column).with_children(|column| {
            // The card for all maps has each of them, smaller and below each other.
            let shown = &card.map.sketches[..card.map.sketches.len().min(MOST_IN_A_PICTURE)];
            let gaps = MAP_GAP * shown.len().saturating_sub(1) as f32;
            let scale = scale * (1.0 - gaps / picture.y) / (shown.len() as f32).max(1.0);
            let room = Node {
                height: px(picture.y),
                margin: on_slab(-15.0).margin,
                flex_direction: FlexDirection::Column,
                justify_content: JustifyContent::Center,
                align_items: AlignItems::Center,
                row_gap: px(MAP_GAP),
                ..default()
            };
            column.spawn(room).with_children(|room| {
                for sketch in shown {
                    let (motif, around) = (Motif::Map(sketch.clone()), sketch.size() * scale);
                    let shown = ImageNode { color: loud, ..default() };
                    room.spawn((Painted::new(motif, around.x, around.y), shown));
                }
            });
            let wide = size.x - 90.0;
            let name = match card.works {
                true => card.map.name.clone(),
                false => format!("{}, only for {}", card.map.name, card.map.most_players),
            };
            spawn_fitting(column, &name, READ, wide, loud).insert(on_slab(86.0));
        });
    });
}

/// Its name, what it does, and its three steps next to each other. The
/// one that counts is a pale slab, so what's on can be seen from the couch.
fn spawn_switch(column: &mut ChildSpawnerCommands, switch: &Switch) {
    const SIZE: Vec2 = Vec2::new(1080.0, 56.0);
    const STEP: Vec2 = Vec2::new(106.0, 36.0);
    let Switch { item, name: called, does, steps, now, lit, counts } = switch;
    let is_on = *now > 0 && *counts;
    let mut slab = spawn_item(column, *item, SIZE, false, true);
    if *lit {
        slab.insert(glow(LIT.with_alpha(0.6), 18.0));
    }
    slab.with_children(|slab| {
        if *lit {
            spawn_slab(slab, SIZE.x, SIZE.y, DARK.with_alpha(1.0));
            spawn_edge(slab, SIZE.x, SIZE.y, LIT);
        }
        let part =
            |wide: f32| Node { width: px(wide), align_items: AlignItems::Center, ..default() };
        let name = if is_on || *lit { Color::WHITE } else { WORDS };
        slab.spawn(part(310.0)).with_children(|part| {
            spawn_fitting(part, called, READ, 296.0, name);
        });
        // Whatever the steps leave, so that the last ones stand below each other.
        let middle = 370.0 - STEP.x * (steps.len() as f32 - 3.0);
        slab.spawn(part(middle)).with_children(|part| {
            if !does.is_empty() {
                spawn_fitting(part, does, SMALL, middle - 14.0, WORDS);
            }
        });
        for (step, word) in steps.iter().enumerate() {
            let node = Node { width: px(STEP.x), height: px(STEP.y), ..in_a_row(0.0) };
            slab.spawn(node).with_children(|node| {
                let ink = match (step == *now, is_on) {
                    (true, true) => {
                        spawn_slab(node, STEP.x, STEP.y, LIT);
                        ON_LIT
                    }
                    // Off is nothing to look at.
                    (true, false) => {
                        spawn_slab(node, STEP.x, STEP.y, EDGE);
                        Color::WHITE
                    }
                    _ => QUIET,
                };
                spawn_letters(node, word, SMALL, ink);
            });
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
    use crate::files::DataFolder;
    use crate::fits::{self, SIZES};
    use crate::menu::Behind;
    use crate::replays::Summary;
    use net::LobbyEntry;
    use sim::{Level, PlayerSetup};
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
            Screen::Map(Ahead::Match),
            Screen::Modifiers(Ahead::Match),
            Screen::Weapons(Ahead::Lobby),
            Screen::Paused,
            Screen::Letters(Goal::Open),
            Screen::Replays,
            Screen::Players(Goal::Open),
            Screen::Lobby(Goal::Join),
            Screen::Waiting,
            Screen::Returning,
            Screen::Leave,
            Screen::Comfort(Behind::Start),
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

    fn all_strong() -> Vec<ModifierPick> {
        let data = DataFolder::find().unwrap().read().unwrap();
        let pick = |id: &String| ModifierPick { modifier: id.clone(), level: Level::Strong };
        data.modifiers.keys().map(pick).collect()
    }

    fn menu(screen: Screen, names: &[&str]) -> Menu {
        let mut menu = Menu::new(names[0], "my-computer.tail1234.ts.net:7778");
        let names = names.iter().map(|name| (*name).into()).collect();
        let about = Summary {
            began: 0,
            names,
            looks: Looks::default(),
            frames: 60 * 60 * 59,
            winner: Some(3),
        };
        menu.replays = [Ok(about), Err("It's broken.".into())]
            .map(|about| Entry { path: "2026-12-29 14-05-33.replay".into(), about })
            .into();
        for _ in 0..crate::menu::REPLAYS_PER_PAGE {
            menu.replays.insert(0, menu.replays[0].clone());
        }
        menu.offer(Choices::new(&DataFolder::find().unwrap().read().unwrap()));
        menu.replay_folder = "/home/somebody/games/spiders/replays".into();
        menu.can_go_back = true;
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
        assert_eq!(items, 8 + 3 + 4 + 15 + 2 + 7 + 6 + 7 + 6 + 40 + 8 + 2 + 1 + 1 + 1 + 4 + 3 + 2);
    }

    /// Four players, long names, every kind of gamepad and something wrong: all of
    /// it has a place in every shape of window, and nobody needs glasses.
    #[test]
    fn every_screen_fits_and_can_be_read() {
        let mut pages = Vec::new();
        for (players, lost) in [(4, 0), (4, 3), (2, 0), (1, 0)] {
            for screen in screens() {
                let mut menu = menu(screen, &NAMES);
                // So many that they fill the table, or as many as there can be.
                menu.offer_skills(vec!["Normal".into()]);
                menu.people = players;
                menu.bots.wanted = Some(3);
                if menu.is_typing() {
                    menu.note = Some(
                        "Only addresses like 192.0.2.10 work, not the long ones (IPv6).".into(),
                    );
                }
                menu.modifiers = all_strong();
                menu.weapons = picks::read_weapons("many,-grenade,-sword");
                menu.one_more = (*menu.screen() == Screen::Paused).then_some(4);
                let seats = seats(players, lost);
                pages.push(page(&menu, None, &seats, Tool::PlayStation, &TOOLS));
                pages.push(page(&menu, None, &seats, Tool::Keyboard, &TOOLS[2..]));
                // With only one kind of them, there are small words below the buttons.
                let only_one = [Tool::PlayStation, Tool::Keyboard];
                pages.extend(only_one.map(|tool| page(&menu, None, &seats, tool, &[tool])));
            }
        }
        // The fullest lobby. In a real one this needs four computers.
        let own = |ip: [u8; 4], reach| Own { ip: Ipv4Addr::from(ip), reach };
        let own = [
            own([192, 168, 178, 123], "in the same network"),
            own([100, 100, 123, 214], "through Tailscale"),
        ];
        let long = PlayerSetup::new("long");
        let machine = |(i, name): (usize, &&str)| LobbyEntry {
            name: format!("{name} {i}"),
            players: vec![long.clone()],
            address: None,
        };
        let machines = NAMES.iter().enumerate().map(machine).collect();
        let modifiers = all_strong();
        let everyone = net::Lobby {
            machines,
            maps: vec!["bridge".into(), "switchback".into()],
            modifiers,
            wins_needed: Some(10),
            weapons: Default::default(),
            you: 1,
        };
        let choices = Choices::new(&DataFolder::find().unwrap().read().unwrap());
        let places = places_in_lobby(&everyone, &seats(4, 0), &choices, Goal::Open);
        assert_eq!(places.iter().filter(|place| place.picking.is_some()).count(), 1);
        assert!(places.iter().all(|place| place.sword.is_some()));
        for lost in [0, 3] {
            let menu = menu(Screen::Lobby(Goal::Open), &NAMES);
            let mut lobby = page(&menu, None, &seats(4, lost), Tool::Xbox, &TOOLS);
            let mut rows = Vec::new();
            if lost == 0 {
                tell_the_others(&mut rows, &own, 12345);
            }
            rows.push(Row::Places(places.clone()));
            lobby.rows.splice(0..0, rows);
            pages.push(lobby);
        }

        // While somebody waits for two friends, or for an answer.
        let long = Duration::from_secs(120);
        let missing = NAMES.map(String::from);
        let waits = who_is_missing(&missing[..2], long);
        let all = [(Screen::Waiting, waits), (Screen::Returning, nobody_yet(long))];
        for (screen, rows) in all.into_iter().chain([(Screen::Returning, in_line())]) {
            let menu = menu(screen, &NAMES);
            let mut shown = page(&menu, None, &seats(4, 3), Tool::Xbox, &TOOLS);
            shown.rows.splice(0..0, rows);
            pages.push(shown);
        }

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
    fn whoever_waits_sees_for_whom_and_how_long() {
        let missing = |names: &[&str], seconds: f32| {
            let names: Vec<String> = names.iter().map(|name| (*name).into()).collect();
            let rows = who_is_missing(&names, Duration::from_secs_f32(seconds));
            let text = |row: Row| match row {
                Row::Line { text, .. } => Some(text),
                _ => None,
            };
            rows.into_iter().filter_map(text).collect::<Vec<_>>()
        };
        assert_eq!(missing(&["Bo"], 119.2), ["Bo dropped out", "2:00"]);
        assert_eq!(missing(&["Ann", "Bo", "Cleo"], 61.0), ["Everybody dropped out", "1:01"]);
        assert_eq!(missing(&["Ann", "Bo"], 0.1), ["Ann and Bo dropped out", "0:01"]);
    }

    #[test]
    fn a_running_match_has_no_menu() {
        let mut menu = Menu::new("Sam", "");
        menu.show(Screen::Closed);
        assert_eq!(page(&menu, None, &Seats::default(), Tool::Xbox, &[]), Page::default());
    }

    #[test]
    fn a_free_place_says_how_to_sit_down() {
        let join = |seats: &Seats| {
            who_plays(seats, Tool::Xbox, &Choices::default(), 0, "").pop().unwrap().join
        };
        let a = Button::Round("A");
        assert_eq!(join(&Seats::default()), [a, Button::Key("Space")]);
        // There's only one keyboard.
        assert_eq!(join(&seats(2, 0)), [a]);
        assert_eq!(join(&seats(4, 0)), []);
    }

    #[test]
    fn the_winner_comes_first_in_the_list() {
        let about = Summary {
            began: 0,
            names: NAMES.map(String::from).into(),
            looks: Looks::default(),
            frames: 0,
            winner: Some(2),
        };
        let about = describe(&Entry { path: "a.replay".into(), about: Ok(about) });
        let names: Vec<&str> = about.names.iter().map(|(name, _)| name.as_str()).collect();
        assert_eq!(names, [NAMES[2], NAMES[0], NAMES[1], NAMES[3]]);
        // And everyone keeps their color.
        assert_eq!(about.names[0].1, Looks::default().ink(2));
    }
}
