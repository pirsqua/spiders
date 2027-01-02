//! The game that people see: a window, a menu, and everything that they press.
//!
//! This only shows the match and passes on what players press. Every rule is
//! in the `sim` crate.

mod address;
mod again;
mod aim;
mod banner;
mod blade;
mod clarity;
mod comfort;
mod controls;
mod couch;
mod draw;
mod effects;
mod files;
mod flow;
mod game;
mod girders;
mod glow;
mod grenade;
mod gun;
mod hands;
mod haze;
mod heads;
mod hints;
mod lamps;
mod lava;
mod lens;
mod lettering;
mod light;
mod look;
mod looks;
mod menu;
mod menu_screen;
mod neon;
mod online;
mod paint;
mod pass;
mod picks;
mod pretend;
mod ready;
mod recording;
mod remembered;
mod replays;
mod scenery;
mod score;
mod screen;
mod script;
mod shown;
mod sign;
mod sparks;
mod speaker;
mod spear;
mod spider;
mod splatter;
mod strip;
mod tags;
mod tunnel;
mod valley;
mod walls;
mod watch;
mod watch_screen;
mod way_back;

use again::Ending;
use bevy::prelude::*;
use bevy::render::RenderPlugin;
use bevy::render::view::screenshot::{Screenshot, save_to_disk};
use bevy::ui::UiSystems;
use bevy::window::{MonitorSelection, PresentMode, WindowMode};
use comfort::{Amount, Comfort};
use controls::{MOST_PLAYERS, Seats};
use draw::Stage;
use files::DataFolder;
use game::Game;
use harness::bots::Bot;
use harness::rivals::Skills;
use hints::Tool;
use lettering::Album;
use look::{READ, SMALL, plain, spawn_letters};
use looks::Looks;
use menu::{Goal, Menu, Screen};
use neon::{Eye, NeonPlugin};
use online::{Online, Plan};
use picks::{Choices, Picks};
use recording::Recording;
use remembered::Remembered;
use script::{SaveResult, Script};
use shown::Shown;
use sim::{ModifierPick, Phase};
use sound::director::Ears;
use speaker::Speaker;
use splatter::Knock;
use std::path::Path;
use std::time::Duration;
use watch::Watching;
use way_back::WayBack;

/// Everything the game keeps between two pictures.
#[derive(Resource)]
struct Session {
    /// The match on this computer. Behind the menu, spiders fight on their own.
    game: Game,
    /// Seconds since that match was decided.
    over_for: f32,
    /// What comes after somebody has won, here or online.
    ending: Option<Ending>,
    /// They play whenever people don't.
    bots: Vec<Bot>,
    menu: Menu,
    /// Seconds since a screen came up by itself, not because somebody picked it.
    screen_for: f32,
    /// What somebody used last. The screens talk about the buttons on that.
    tool: Tool,
    /// From the lobby until everyone is back in the menu.
    online: Option<Online>,
    /// The map and the swords of the match on this computer. From the menu they
    /// change with the next match.
    picks: Picks,
    /// How to get into the last online match again.
    plan: Option<Plan>,
    /// The replay that's on the screen, instead of a match.
    watching: Option<Watching>,
    /// Nothing if the options said what to do. Those aren't worth remembering.
    remembered: Option<Remembered>,
    stage: Stage,
    speaker: Speaker,
    /// The frame that the online match on the stage began with. That's another one after
    /// somebody here was away. Nothing if the stage shows something else.
    stage_began: Option<u32>,
    /// The stage hasn't had its first picture yet.
    stage_is_new: bool,
    folder: DataFolder,
    /// How good the bots are that people can fight against.
    skills: Skills,
    /// What's wrong with a data file, until it's fixed.
    problem: Option<String>,
    /// Something else that went wrong, and for how many seconds it still shows.
    news: Option<(String, f32)>,
    /// The same for something that's only good to know.
    hint: Option<(String, f32)>,
    next_look: f32,
    /// A different number for every match, so rounds don't repeat.
    seed: u64,
    show_details: bool,
    /// What everyone at this computer pressed last.
    inputs: Vec<sim::Input>,
    /// Only if the game was started with `--control`.
    script: Option<Script>,
}

impl Session {
    /// What's on the screen: the match, or how it ended in slow motion.
    fn shown(&self) -> Shown<'_> {
        let shown = self.match_shown();
        again::showing(self).map_or(shown, |again| Shown::Again(again, shown.sim()))
    }

    /// The match that's on the screen, or behind the slow motion.
    fn match_shown(&self) -> Shown<'_> {
        if let Some(watching) = &self.watching {
            return Shown::Replay(watching);
        }
        let online = self.online.as_ref().and_then(|online| Some((online, online.session()?)));
        match online {
            Some((online, session)) => Shown::Online(online, session),
            None => Shown::Here(&self.game),
        }
    }

    /// Whether people play on this computer only. Then they can pause, start
    /// over and change the data files.
    fn is_local_match(&self) -> bool {
        self.online.is_none() && self.watching.is_none() && !self.menu.is_open()
    }

    /// Whether there's only the fight behind the menu, which nobody plays.
    fn is_show(&self) -> bool {
        let is_match = !self.menu.is_open() || self.menu.is_paused();
        !is_match && !matches!(self.match_shown(), Shown::Online(..))
    }

    /// Another match comes onto the screen, and nothing from the last one stays.
    fn clear_stage(&mut self) {
        let last_map = self.stage.map_version;
        self.stage = Stage::default();
        // The new map has to get another number, or the old one stays visible.
        self.stage.map_version = last_map;
        self.stage_is_new = true;
        self.ending = None;
        // They think in frames of the match that they were made for.
        self.bots.clear();
        self.speaker.forget();
    }

    /// In a replay, the paint on the walls is the one that belongs to this moment, wherever
    /// people came from.
    fn follow_paint(&mut self, jumped: bool) {
        let Some(watching) = &mut self.watching else { return };
        let looks = Looks::of(&watching.sim().config().players);
        let knocks = watching.knockouts_until_now().iter().map(|it| Knock {
            frame: it.frame,
            player: it.player,
            map: it.map,
            at: it.at,
            from: it.from,
            ink: looks.colors(it.player).body,
        });
        let knocks: Vec<Knock> = knocks.collect();
        self.stage.splatter.follow(&knocks, jumped);
    }

    /// Shows what just happened, and lets you hear it.
    fn react(&mut self, events: &[sim::Event], view: &sim::View) {
        let looks = self.shown().looks();
        self.stage.react(events, view, looks);
        let shown = self.shown();
        // Sounds go by the last frame. A picture is somewhere between two.
        let (now, swords) = (shown.frame(), shown.sim().swords().to_vec());
        let (map, looks) = (shown.sim().map_place(), shown.looks());
        self.stage.splash(events, &now, map, &looks);
        let lens = &self.stage.lens;
        let ears = Ears { middle: lens.center.x, half: lens.size().x / 2.0 };
        self.speaker.hear(events, &now, &swords, ears);
    }
}

/// For testing without a player: `--demo` lets the game play itself,
/// `--players 4` starts with that many spiders, and
/// `--picture file.png seconds` saves a picture. It can be given several times,
/// and the game quits after the last one. `--seed 7` always plays the same
/// match. `--film folder from to` saves every frame between two seconds and the
/// sound to it, and the game waits for each of them, so a slow computer films
/// smoothly too.
/// All of these skip the menu, but together with `--control` a film begins there,
/// and a script can go through it with pretend gamepads.
///
/// `--open 7777` and `--join address` go straight to an online match, under the
/// name from `--name`. With `--demo` nobody has to press anything: the opener
/// starts once somebody is there, and `--players` says how many play here.
///
/// `--replay file` shows a replay.
///
/// `--map first` and `--swords short,regular,long` pick the map, and the swords of
/// the players on this computer in seat order. Without them it's what was picked
/// last. In the menu, both can still change. `--colors violet,mint` and
/// `--heads skull,alien` do the same for what the spiders look like. `--modifiers dust,overgrown=strong`
/// switches these on. With `--wins 3`, three won rounds win a match.
/// `--shake off` and `--flashes less` say how much of a hit this screen shows.
///
/// `--control` takes commands from a script through standard input and answers
/// through standard output (see `script.rs`). Nothing else turns that on.
#[derive(Resource, Default)]
struct Options {
    demo: bool,
    /// Leaves out the spiders, to compare with a film that has them.
    hide_fighters: bool,
    players: Option<usize>,
    /// The port to open a match on.
    open: Option<u16>,
    /// The address to join.
    join: Option<String>,
    name: Option<String>,
    replay: Option<String>,
    pictures: Vec<(String, f32)>,
    seed: Option<u64>,
    map: Option<String>,
    swords: Option<Vec<String>>,
    colors: Option<Vec<String>>,
    heads: Option<Vec<String>>,
    modifiers: Vec<ModifierPick>,
    /// Rounds that win.
    wins: Option<u32>,
    /// Which weapons appear, and how often.
    weapons: Option<sim::WeaponPicks>,
    comfort: Option<Comfort>,
    film: Option<Film>,
    control: bool,
}

impl Options {
    /// Whether to go straight to an online match, and how.
    fn goal(&self) -> Option<Goal> {
        match (self.open, &self.join) {
            (Some(_), _) => Some(Goal::Open),
            (_, Some(_)) => Some(Goal::Join),
            _ => None,
        }
    }

    fn skip_menu(&self) -> bool {
        if self.control && self.film.is_some() {
            return false;
        }
        self.demo
            || self.players.is_some()
            || self.seed.is_some()
            || self.film.is_some()
            || !self.pictures.is_empty()
    }
}

struct Film {
    folder: String,
    from: f32,
    to: f32,
}

impl Film {
    fn has(&self, picture: u32) -> bool {
        (self.from..self.to).contains(&(picture as f32 / 60.0))
    }
}

/// What the sound of a film is called, next to its pictures.
const FILM_SOUND: &str = "sound.wav";

/// Time since the last picture, for everything that moves.
#[derive(Resource, Default)]
struct Clock {
    pictures: u32,
    seconds: f32,
}

#[derive(Component)]
enum Label {
    Problem,
    Details,
}

/// A short line under the score, in our own letters.
#[derive(Component)]
struct Hint;

fn main() {
    if let Some([with, without]) = films_to_judge() {
        println!("{}", clarity::judge(Path::new(&with), Path::new(&without)).unwrap_or_else(|e| e));
        return;
    }
    let options = read_options(std::env::args().skip(1));
    let mut session = match start(&options) {
        Ok(session) => session,
        Err(problem) => {
            eprintln!("The game can't start.\n\n{problem}\n\nPress Enter to close this window.");
            let _ = std::io::stdin().read_line(&mut String::new());
            std::process::exit(1);
        }
    };
    // A script takes its time between two frames, and that's nothing to listen to.
    session.speaker = match &options {
        Options { film: Some(Film { folder, .. }), .. } => {
            if let Err(error) = std::fs::create_dir_all(folder) {
                eprintln!("I can't make the folder {folder}: {error}");
            }
            Speaker::for_film()
        }
        _ if options.control => Speaker::silent(),
        _ => Speaker::loud(),
    };
    // Answers for a script go to the ordinary output, so words go to the other.
    eprintln!("Feel values: {}", session.folder.path().join("feel.toml").display());
    eprintln!("Change a number there and save, and the running game picks it up.");

    let window = Window {
        title: "Spiders".into(),
        resolution: (1280, 720).into(),
        present_mode: PresentMode::AutoVsync,
        ..default()
    };
    let window = WindowPlugin { primary_window: Some(window), ..default() };
    // Otherwise everything that isn't ready to be drawn yet is just missing for a
    // moment. A script could ask for a picture right then.
    let render = RenderPlugin { synchronous_pipeline_compilation: options.control, ..default() };
    let mut app = App::new();
    app.add_plugins(DefaultPlugins.set(window).set(render))
        .add_plugins(NeonPlugin)
        .insert_resource(ClearColor(Color::BLACK));
    add_rules(&mut app, session, options);
    app.add_systems(
        Startup,
        (
            screen::set_up,
            set_up,
            tags::set_up,
            strip::set_up,
            score::set_up,
            banner::set_up,
            menu_screen::set_up,
            watch_screen::set_up,
        ),
    )
    .add_systems(PreUpdate, fit_words_to_window)
    .add_systems(
        Update,
        (screen::show, write_labels, write_hint, take_pictures)
            .chain()
            .after(play)
            .before(flow::use_menu),
    )
    .add_systems(Update, tags::show.after(screen::show))
    .add_systems(Update, screen::hide_arrow.after(flow::use_menu))
    .add_systems(Update, strip::show.after(play).before(screen::show))
    .add_systems(Update, watch_screen::show.after(play))
    .add_systems(
        Update,
        (menu_screen::show, score::show, banner::show).chain().after(flow::use_menu),
    )
    .init_resource::<Album>()
    // After everything that could give a node other words, and before Bevy looks
    // how much room they need.
    .add_systems(PostUpdate, lettering::paint.before(UiSystems::Prepare))
    .add_systems(Last, flow::say_goodbye)
    .run();
}

/// Everything that decides what happens, without anything to look at. Tests run
/// the same (see `evening.rs`).
fn add_rules(app: &mut App, session: Session, options: Options) {
    let mut seats = Seats::default();
    seats.last_swords = session.picks.swords.clone();
    seats.last_looks = session.picks.looks.clone();
    app.insert_resource(session)
        .insert_resource(options)
        .insert_resource(seats)
        .init_resource::<Clock>()
        .add_systems(Update, speaker::listen.after(flow::use_menu))
        // The menu comes last, so the press that closes it isn't a jump as well.
        .add_systems(Update, (tick, shortcuts, watch_files, play, flow::use_menu).chain())
        .add_systems(Update, script::follow.after(shortcuts).before(play))
        .add_systems(Update, watch_screen::use_controls.after(tick).before(play));
}

fn start(options: &Options) -> Result<Session, String> {
    let mut folder = DataFolder::find()?;
    let data = folder.read()?;
    let skills = folder.read_skills()?;
    let clock = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH);
    let seed = options.seed.unwrap_or(clock.map_or(1, |time| time.as_secs()));
    let players = options.players.unwrap_or(2);
    let remembered = Remembered::read(folder.beside("online.txt"));
    let mut picks = remembered.picks.clone();
    if let Some(map) = &options.map {
        picks.maps = picks::read_maps(map);
    }
    if let Some(swords) = &options.swords {
        picks.swords = swords.clone();
    }
    if options.colors.is_some() || options.heads.is_some() {
        let [colors, heads] = [&options.colors, &options.heads].map(|it| it.as_deref());
        picks.looks = looks::from_names(colors.unwrap_or_default(), heads.unwrap_or_default());
    }
    picks.modifiers.clone_from(&options.modifiers);
    picks.wins_needed = options.wins.or(picks.wins_needed);
    if let Some(weapons) = &options.weapons {
        picks.weapons = weapons.clone();
    }
    // Last time, or in somebody's shortcut, there may have been a map that's gone.
    let picks = picks.fit(&data);
    let now = picks::write_maps(&picks.maps);
    if options.map.as_ref().is_some_and(|map| *map != now) {
        eprintln!("--map: there's no such map, so this is {now}");
    }
    let choices = Choices::new(&data);
    let game = Game::new(data, &picks.config(players, seed)).map_err(|error| error.to_string())?;
    let name = options.name.as_ref().unwrap_or(&remembered.name);
    let address = options.join.as_ref().unwrap_or(&remembered.address);
    let mut menu = Menu::new(name, address);
    menu.port = options.open.unwrap_or(menu.port);
    menu.volume = remembered.volume;
    menu.comfort = options.comfort.unwrap_or(remembered.comfort);
    menu.offer(choices);
    menu.pick_maps(&picks.maps);
    menu.modifiers.clone_from(&picks.modifiers);
    menu.weapons.clone_from(&picks.weapons);
    menu.wins_needed = picks.wins_needed;
    menu.bots.clone_from(&picks.bots);
    menu.offer_skills(skills.names());
    let has_options = options.goal().is_some() || options.name.is_some();
    menu.can_go_back = !has_options && remembered.way_back.as_ref().is_some_and(WayBack::is_fresh);
    match options.goal() {
        Some(goal) => menu.show(Screen::Players(goal)),
        None if options.skip_menu() => menu.show(Screen::Closed),
        None => {}
    }
    let mut session = Session {
        game,
        over_for: 0.0,
        ending: None,
        bots: Vec::new(),
        menu,
        screen_for: f32::INFINITY,
        tool: Tool::default(),
        online: None,
        picks,
        plan: None,
        watching: None,
        remembered: (!has_options).then_some(remembered),
        stage: Stage::default(),
        speaker: Speaker::silent(),
        stage_began: None,
        stage_is_new: true,
        folder,
        skills,
        problem: None,
        news: None,
        hint: None,
        next_look: 0.0,
        seed,
        show_details: false,
        inputs: Vec::new(),
        script: options.control.then(|| Script::new(std::io::stdin())),
    };
    if let Some(goal) = options.goal().filter(|_| options.demo) {
        flow::connect_from_menu(&mut session, goal, options.players.unwrap_or(1));
    }
    if let Some(file) = &options.replay {
        flow::list_replays(&mut session);
        flow::watch(&mut session, Path::new(file));
        // In a film there's nobody to press the buttons under it.
        if let Some(watching) = session.watching.as_mut().filter(|_| options.film.is_some()) {
            watching.untouched_for = f32::INFINITY;
        }
    }
    Ok(session)
}

/// The two folders after `--judge`, if that's what we were started for.
fn films_to_judge() -> Option<[String; 2]> {
    let mut words = std::env::args().skip_while(|word| word != "--judge").skip(1);
    Some([words.next()?, words.next()?])
}

fn read_options(words: impl Iterator<Item = String>) -> Options {
    let mut options = Options::default();
    let mut words = words.peekable();
    while let Some(word) = words.next() {
        match word.as_str() {
            "--demo" => options.demo = true,
            "--control" => options.control = true,
            "--players" => {
                let count = words.next().and_then(|text| text.parse().ok()).unwrap_or(2);
                options.players = Some(count.clamp(1, MOST_PLAYERS));
            }
            "--open" => {
                let port = words.next_if(|text| !text.starts_with("--"));
                let port = port.map_or(Ok(address::PORT), |text| address::read_port(&text));
                match port {
                    Ok(port) => options.open = Some(port),
                    Err(problem) => eprintln!("--open: {problem}"),
                }
            }
            "--join" => options.join = Some(words.next().unwrap_or_default()),
            "--name" => options.name = words.next(),
            "--map" => options.map = words.next(),
            "--swords" => options.swords = words.next().map(|names| picks::read_swords(&names)),
            "--colors" => options.colors = words.next().map(|names| looks::read_names(&names)),
            "--heads" => options.heads = words.next().map(|names| looks::read_names(&names)),
            "--modifiers" => {
                options.modifiers = picks::read_modifiers(&words.next().unwrap_or_default());
            }
            "--weapons" => {
                options.weapons = words.next().map(|text| picks::read_weapons(&text));
            }
            "--wins" => options.wins = words.next().and_then(|text| text.parse().ok()),
            "--shake" | "--flashes" => {
                let amount = Amount::read(&words.next().unwrap_or_default());
                let comfort = options.comfort.get_or_insert_default();
                let which =
                    if word == "--shake" { &mut comfort.shake } else { &mut comfort.flashes };
                *which = amount;
            }
            "--replay" => options.replay = Some(words.next().unwrap_or_default()),
            "--picture" => {
                let file = words.next().unwrap_or("picture.png".into());
                let seconds = words.next().and_then(|text| text.parse().ok()).unwrap_or(3.0);
                options.pictures.push((file, seconds));
            }
            "--hide-spiders" => options.hide_fighters = true,
            "--seed" => options.seed = words.next().and_then(|text| text.parse().ok()),
            "--film" => {
                let folder = words.next().unwrap_or("film".into());
                let mut second = |or| words.next().and_then(|text| text.parse().ok()).unwrap_or(or);
                options.film = Some(Film { folder, from: second(0.0), to: second(5.0) });
            }
            _ => eprintln!("I don't know the option {word}"),
        }
    }
    options
}

/// The labels at the top of the window.
#[derive(Component)]
struct Top;

/// They begin this far from the edge: under the score, and online also under the
/// names and what's the matter with them.
const UNDER_SCORE: Val = Val::Px(34.0);
const UNDER_NAMES: Val = Val::Px(92.0);

fn set_up(mut commands: Commands) {
    let across = |top: Val, bottom: Val| Node {
        position_type: PositionType::Absolute,
        width: percent(100),
        flex_direction: FlexDirection::Column,
        align_items: AlignItems::Center,
        row_gap: px(6),
        top,
        bottom,
        ..default()
    };
    let node = || Node {
        flex_direction: FlexDirection::Column,
        align_items: AlignItems::Center,
        row_gap: px(9),
        padding: UiRect::axes(px(16), px(10)),
        display: Display::None,
        ..default()
    };
    // One under the other, so that they never cover each other. They're on top
    // of the menu too, because a mistake in a file matters there as well.
    commands.spawn((Top, across(UNDER_SCORE, auto()), GlobalZIndex(2))).with_children(|top| {
        let paper = BackgroundColor(Color::srgba(0.1, 0.0, 0.0, 0.85));
        let words = plain("", 15.0, Color::srgb(1.0, 0.45, 0.4));
        top.spawn((Label::Problem, words, node(), paper));
        let paper = BackgroundColor(Color::srgba(0.012, 0.014, 0.035, 0.9));
        top.spawn((Hint, node(), paper));
    });
    let corner = Node { left: px(14), ..across(auto(), px(40)) };
    let corner = Node { align_items: AlignItems::FlexStart, ..corner };
    commands.spawn(corner).with_children(|corner| {
        let left = TextLayout::justify(Justify::Left);
        corner.spawn((Label::Details, plain("", SMALL, Color::WHITE), node())).insert(left);
    });
}

/// While filming, every picture is exactly 1/60 of a second after the last one.
fn tick(options: Res<Options>, time: Res<Time<Real>>, mut clock: ResMut<Clock>) {
    clock.pictures += 1;
    clock.seconds = if options.film.is_some() { 1.0 / 60.0 } else { time.delta_secs() };
}

/// All sizes are made for a window of 1280 to 720. On a television or a small
/// screen, words and buttons grow or shrink with the picture.
fn fit_words_to_window(window: Single<&Window>, mut scale: ResMut<UiScale>) {
    let fits = (window.width() / 1280.0).min(window.height() / 720.0).max(0.1);
    if (scale.0 - fits).abs() > 0.001 {
        scale.0 = fits;
    }
}

/// Keys that belong to the game itself rather than to a player. The ones for
/// tuning the feel only work together with F1: R and T are right next to E, and
/// that's the key for the leap.
fn shortcuts(
    keys: Res<ButtonInput<KeyCode>>,
    mut session: ResMut<Session>,
    mut window: Single<&mut Window>,
) {
    let session = &mut *session;
    let is_tuning = session.show_details || session.game.by_script;
    if session.is_local_match() && is_tuning {
        if keys.just_pressed(KeyCode::KeyP) {
            session.game.paused = !session.game.paused;
        }
        if keys.just_pressed(KeyCode::KeyT) {
            session.game.slow_motion = !session.game.slow_motion;
        }
        if keys.just_pressed(KeyCode::KeyR) {
            let bots = (0..session.game.players()).filter(|it| session.game.has_bot(*it)).count();
            restart(session, session.game.players() - bots, bots);
        }
    } else if keys.just_pressed(KeyCode::KeyP) && again::showing(session).is_none() {
        if session.is_local_match() {
            couch::pause(session);
        } else if *session.menu.screen() == Screen::Paused {
            couch::go_on(session);
        }
    }
    if keys.just_pressed(KeyCode::F1) {
        session.show_details = !session.show_details;
        if !session.show_details && session.is_local_match() && !session.game.by_script {
            (session.game.paused, session.game.slow_motion) = (false, false);
        }
    }
    if keys.just_pressed(KeyCode::F11) {
        window.mode = match window.mode {
            WindowMode::Windowed => WindowMode::BorderlessFullscreen(MonitorSelection::Current),
            _ => WindowMode::Windowed,
        };
    }
}

/// A new match for so many people, and bots in the seats after them. Says whether there is
/// one. If not, the old one goes on.
fn restart(session: &mut Session, people: usize, bots: usize) -> bool {
    if session.game.by_script {
        // People get it back. The feel values may have been the script's own.
        reload_files(session);
        session.game.paused = false;
    }
    session.seed += 1;
    session.over_for = 0.0;
    let swords = &session.menu.choices.swords;
    // A file with somebody's sword or map may be gone since they picked it.
    let picks = session.picks.clone().fit(session.game.data());
    let config = picks.with_bots(people, bots, session.seed, swords);
    if let Err(error) = session.game.restart(&config) {
        session.problem = Some(error.to_string());
        return false;
    }
    if bots > 0 {
        session.game.add_bots(people, &session.picks.bots.skill, &session.skills);
    }
    session.clear_stage();
    true
}

/// How long a message stays that nobody has to act on, in seconds.
const NEWS_SHOWN: f32 = 8.0;

/// Every match gets written down, from its first frame on. Not being able to is
/// no reason to stop playing.
fn record(session: &mut Session, seconds: f32) {
    if session.is_local_match()
        && session.game.recording.is_none()
        && session.game.sim().frame() == 0
    {
        let folder = session.folder.beside(recording::FOLDER);
        let config = session.game.sim().config();
        let names = vec![String::new(); config.players.len()];
        let recording = Recording::start(&folder, names, config, session.game.data());
        session.game.recording = recording.ok();
    }
    let here = session.game.recording.as_mut();
    let online = session.online.as_mut().and_then(Online::recording);
    for recording in here.into_iter().chain(online) {
        if let Some(problem) = recording.problem() {
            eprintln!("{problem}");
            session.news = Some((problem, NEWS_SHOWN));
        }
    }
    for message in [&mut session.news, &mut session.hint] {
        message.take_if(|(_, left)| {
            *left -= seconds;
            *left < 0.0
        });
    }
}

/// Picks up saved data files while the game runs. Not online: there, everyone
/// has to play by the same numbers until the match is over.
fn watch_files(mut session: ResMut<Session>, time: Res<Time<Real>>) {
    let session = &mut *session;
    if session.online.is_some() || time.elapsed_secs() < session.next_look {
        return;
    }
    // A script counts on the values that its match began with.
    if session.game.by_script {
        return;
    }
    session.next_look = time.elapsed_secs() + 0.25;
    reload_files(session);
}

fn reload_files(session: &mut Session) {
    if !session.folder.changed() {
        return;
    }
    let loaded = session.folder.read();
    let applied =
        loaded.and_then(|data| session.game.reload(data).map_err(|error| error.to_string()));
    let applied = applied.and_then(|()| {
        // What there is to pick from goes with the match, whatever the bots' file says.
        session.menu.offer(Choices::new(session.game.data()));
        session.skills = session.folder.read_skills()?;
        session.game.teach_bots(&session.skills);
        session.menu.offer_skills(session.skills.names());
        Ok(())
    });
    // After a mistake the old values stay.
    session.problem = applied.err();
}

/// Reads the controls and moves the match forward.
#[expect(clippy::too_many_arguments, reason = "Bevy passes everything a system needs this way")]
fn play(
    mut session: ResMut<Session>,
    mut seats: ResMut<Seats>,
    options: Res<Options>,
    keys: Res<ButtonInput<KeyCode>>,
    mouse: Res<ButtonInput<MouseButton>>,
    pads: Query<(Entity, &Gamepad)>,
    clock: Res<Clock>,
    time: Res<Time<Real>>,
    window: Single<&Window>,
    camera: Single<(&Camera, &GlobalTransform), With<Eye>>,
) {
    let session = &mut *session;
    if session.watching.is_some() {
        return watch_screen::play(session, clock.seconds);
    }
    if session.game.by_script && session.online.is_none() {
        // `script::follow` plays that one.
        return;
    }
    record(session, clock.seconds);
    match session.menu.screen() {
        Screen::Closed => {}
        // Nothing happens until somebody goes on.
        _ if session.menu.is_paused() => return seats.look_away(),
        _ => seats.let_go(),
    }
    // Whatever skips the slow motion isn't a jump as well.
    let is_again = again::showing(session).is_some();
    if is_again {
        seats.let_go();
    }

    let shown = session.match_shown();
    let (view, first) = (shown.view(), shown.first_here());
    let is_online = matches!(shown, Shown::Online(..));
    let (camera, place) = *camera;
    let mouse_at =
        window.cursor_position().and_then(|at| camera.viewport_to_world_2d(place, at).ok());
    let from_spider_to_mouse = |player: usize| {
        let spider = &view.spiders[view.players.get(first + player)?.spider?];
        // Further than a stick can go, so that it always counts.
        Some((sim::Vec2::from(mouse_at?.to_array()) - spider.at) * 10.0)
    };
    let players_here = match &session.online {
        Some(online) if is_online => online.plan.players,
        _ => session.game.players(),
    };
    let nobody_plays = session.is_show();
    let inputs = if options.demo || nobody_plays {
        let solids = session.shown().sim().solids();
        let all = bot_inputs(&mut session.bots, &view, &solids, session.seed);
        all.into_iter().skip(first).take(players_here).collect()
    } else if session.menu.is_open() || is_again {
        // Someone thinks about leaving, or watches how it ended. Their spider keeps
        // its weapon up.
        let still = |input: &sim::Input| sim::Input { aim: input.aim, ..default() };
        session.inputs.iter().map(still).collect()
    } else {
        let pads: Vec<_> = pads.iter().collect();
        seats.read(players_here, clock.seconds, &keys, &mouse, &pads, from_spider_to_mouse)
    };

    let mut events = Vec::new();
    // Online play also needs its turn in the lobby and after the end.
    if let Some(online) = &mut session.online {
        events = online.update(time.delta(), &inputs);
    }
    // The match here waits for that long. Online, the others may need our inputs.
    if !is_online && !is_again {
        let one_frame = session.game.paused && keys.just_pressed(KeyCode::Period);
        if one_frame {
            events.extend(session.game.one_frame(&inputs));
        }
        events.extend(session.game.advance(clock.seconds, &inputs));
    }
    let is_over = matches!(session.game.phase(), Phase::MatchOver { .. });
    session.over_for = if is_over { session.over_for + clock.seconds } else { 0.0 };
    // There's always a fight behind the menu.
    if nobody_plays && session.over_for > 4.0 {
        restart(session, session.game.players(), 0);
    }
    session.inputs = inputs;

    // From the lobby to the match or back, everything is somewhere else.
    let began = match session.match_shown() {
        Shown::Online(_, online) => Some(online.began()),
        _ => None,
    };
    if began != session.stage_began {
        session.stage_began = began;
        session.clear_stage();
        // They happened in the match that was on the screen until now.
        events.clear();
    }
    // Before its first picture a stage has no air that anything could stir up.
    // All it needs to know then is that a round starts.
    if std::mem::take(&mut session.stage_is_new) {
        events.retain(|event| matches!(event.kind, sim::EventKind::RoundStarted { .. }));
    }
    // Nobody counts the fight behind the menu.
    if !nobody_plays {
        let view = session.match_shown().view();
        if let Some(script) = &mut session.script {
            script.note(&events, &view);
        }
    }
    let events = again::follow(session, events, clock.seconds);
    let view = session.shown().view();
    session.react(&events, &view);
}

/// What the bots do. There's one for every player, also for those who sit
/// somewhere else.
fn bot_inputs(
    bots: &mut Vec<Bot>,
    view: &sim::View,
    solids: &[sim::SolidView],
    seed: u64,
) -> Vec<sim::Input> {
    let players = view.players.len();
    for player in bots.len()..players {
        bots.push(Bot::new(seed.wrapping_mul(1000).wrapping_add(player as u64 + 1)));
    }
    let all = bots.iter_mut().take(players).enumerate();
    all.map(|(player, bot)| bot.next(view, solids, player)).collect()
}

/// How long before the next round the winner's name leaves, in frames, so that
/// the next words have the place to themselves.
const LEAVE_EARLY: u16 = 13;

/// The big words on the screen, and whose color they have.
fn message(session: &Session) -> (String, Option<usize>) {
    let shown = session.shown();
    let view = shown.view();
    // The menu needs the whole screen.
    if session.menu.is_open() {
        return (String::new(), None);
    }
    // A script takes pictures while time stands still, and wants to see the game.
    if session.is_local_match() && session.game.paused && !session.game.by_script {
        return ("Paused".into(), None);
    }
    match view.phase {
        Phase::GetReady { .. } => (format!("Round {}", view.round), None),
        Phase::Fight | Phase::RoundOver { frames_left: 0..=LEAVE_EARLY, .. } => {
            (String::new(), None)
        }
        Phase::RoundOver { winner: Some(winner), .. } => {
            (wins(&shown.name(winner), ""), Some(winner))
        }
        Phase::RoundOver { winner: None, .. } => {
            let why = match shown {
                Shown::Online(online, session) => online.why_nobody_won(session),
                _ => None,
            };
            (format!("Nobody wins\n{}", why.unwrap_or_default()).trim_end().into(), None)
        }
        Phase::MatchOver { winner } => (wins(&shown.name(winner), "the match"), Some(winner)),
    }
}

/// The first line has big letters, and a long name fills it alone.
fn wins(name: &str, what: &str) -> String {
    let words = match name.chars().count() {
        ..=10 => format!("{name} wins\n{what}"),
        _ => format!("{name}\nwins {what}"),
    };
    words.trim_end().into()
}

fn write_hint(
    mut commands: Commands,
    session: Res<Session>,
    seats: Res<Seats>,
    mut place: Single<(Entity, &mut Node), With<Hint>>,
    mut last: Local<String>,
) {
    let words = hint(&session, &seats);
    if words == *last {
        return;
    }
    let (place, node) = &mut *place;
    node.display = if words.is_empty() { Display::None } else { Display::Flex };
    commands.entity(*place).despawn_children().with_children(|place| {
        for line in words.lines() {
            spawn_letters(place, line, READ, Color::WHITE);
        }
    });
    *last = words;
}

fn write_labels(
    session: Res<Session>,
    time: Res<Time<Real>>,
    mut labels: Query<(&Label, &mut Text, &mut Node)>,
    mut top: Single<&mut Node, (With<Top>, Without<Label>)>,
) {
    let shown = session.shown();
    let from_edge = if shown.has_names() { UNDER_NAMES } else { UNDER_SCORE };
    if top.top != from_edge {
        top.top = from_edge;
    }
    let view = shown.view();
    for (label, mut text, mut node) in &mut labels {
        let new = match label {
            Label::Problem => {
                let news = session.news.as_ref().map(|(news, _)| news);
                session.problem.as_ref().or(news).cloned().unwrap_or_default()
            }
            Label::Details if session.show_details => {
                let spider = view.spiders.first();
                let speed = spider.map_or(0.0, |spider| spider.velocity.length());
                format!(
                    "{:.0} pictures per second\nframe {}\nstate {:016x}\n{} at {:.1} m/s{}\n{TUNING}",
                    1.0 / time.delta_secs().max(0.0001),
                    view.frame,
                    shown.sim().hash(),
                    shown.name(0),
                    speed,
                    more_details(shown),
                )
            }
            Label::Details => String::new(),
        };
        if text.0 != new {
            // One without words takes no room.
            node.display = if new.is_empty() { Display::None } else { Display::Flex };
            text.0 = new;
        }
    }
}

fn more_details(shown: Shown) -> String {
    match shown {
        Shown::Here(game) if game.slow_motion => "\nslow motion".into(),
        Shown::Here(_) | Shown::Replay(_) | Shown::Again(..) => String::new(),
        Shown::Online(online, session) => {
            let same = online.hash.map(|(at, hash)| format!("\nframe {at} had {hash:016x}"));
            let longest = session.longest_rollback();
            let same = same.unwrap_or_default();
            let ping = |it: net::Connection| {
                format!("\n{} is {} ms away", it.name, it.ping.unwrap_or_default().as_millis())
            };
            let pings: String = session.connections().into_iter().map(ping).collect();
            let last = session.final_frame();
            format!("\nfinal until {last}{same}\nlongest rollback {longest}{pings}")
        }
    }
}

/// What the keys do as long as the details are there.
const TUNING: &str = "P stand still   . one frame   T slow motion   R new match   F1 hide this";

/// A gamepad that's gone while the match goes on, as it always does online. Or
/// something that's only good to know.
fn hint(session: &Session, seats: &Seats) -> String {
    let is_playing = match &session.online {
        Some(online) => online.is_playing() && !session.menu.is_open(),
        None => session.is_local_match() && session.over_for == 0.0,
    };
    if let Some(player) = seats.lost().first().filter(|_| is_playing) {
        let shown = session.shown();
        let color = shown.looks().name(shown.first_here() + player);
        return format!("{color} lost a gamepad\nPlug it in, or press A on another");
    }
    session.hint.as_ref().map(|(hint, _)| hint.clone()).unwrap_or_default()
}

#[expect(clippy::too_many_arguments, reason = "Bevy passes everything a system needs this way")]
fn take_pictures(
    mut commands: Commands,
    options: Res<Options>,
    session: Res<Session>,
    window: Single<&Window>,
    time: Res<Time<Real>>,
    clock: Res<Clock>,
    mut taken: Local<Vec<SaveResult>>,
    mut marks: Local<String>,
    mut exit: MessageWriter<AppExit>,
) {
    if let Some(film) = &options.film {
        let now = clock.pictures as f32 / 60.0;
        if film.has(clock.pictures) {
            let file = format!("{}/{:05}.png", film.folder, clock.pictures);
            commands.spawn(Screenshot::primary_window()).observe(save_to_disk(file));
            for mark in session.stage.marks(&session.shown().view(), window.size()) {
                marks.push_str(&mark.line(clock.pictures));
            }
        } else if now > film.to + 0.5 {
            let file = Path::new(&film.folder).join(clarity::MARKS);
            if let Err(error) = std::fs::write(&file, &*marks) {
                eprintln!("I can't write {}: {error}", file.display());
            }
            session.speaker.save_film(Path::new(&film.folder));
            exit.write(AppExit::Success);
        }
        return;
    }
    let Some((_, last)) = options.pictures.last() else { return };
    let now = time.elapsed_secs();
    if let Some((file, _)) = options.pictures.get(taken.len()).filter(|(_, seconds)| now > *seconds)
    {
        let result = SaveResult::default();
        commands
            .spawn(Screenshot::primary_window())
            .observe(script::save(file.into(), result.clone()));
        taken.push(result);
    }
    if taken.len() < options.pictures.len() {
        return;
    }
    let waited = Duration::from_secs_f32((now - last).max(0.0));
    match script::all_saved(&taken, waited) {
        Some(Ok(())) => _ = exit.write(AppExit::Success),
        Some(Err(problem)) => {
            eprintln!("{problem}");
            exit.write(AppExit::error());
        }
        None => {}
    }
}

// It stands down here because a test in `harness/tests/source_rules.rs` reads this
// file up to the first line like the next one.
#[cfg(test)]
mod evening;
#[cfg(test)]
mod fits;
#[cfg(test)]
mod monkey;
