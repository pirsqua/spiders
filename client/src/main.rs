//! The rough version of the game: enough to feel the swing and fight a round.
//!
//! This only shows the match and passes on what players press. Every rule is
//! in the `sim` crate.

mod controls;
mod draw;
mod effects;
mod files;
mod game;
mod legs;
mod light;
mod neon;
mod paint;
mod walls;

use bevy::asset::RenderAssetUsages;
use bevy::camera::ScalingMode;
use bevy::camera::visibility::NoFrustumCulling;
use bevy::mesh::{Indices, PrimitiveTopology};
use bevy::prelude::*;
use bevy::render::view::screenshot::{Screenshot, save_to_disk};
use bevy::sprite_render::Material2dPlugin;
use bevy::window::{MonitorSelection, PresentMode, WindowMode};
use controls::{MOST_PLAYERS, Seats};
use draw::{PLAYERS, Stage};
use files::DataFolder;
use game::Game;
use neon::Neon;
use sim::Phase;

/// Everything the game keeps between two pictures.
#[derive(Resource)]
struct Session {
    game: Game,
    stage: Stage,
    folder: DataFolder,
    /// What's wrong with a data file, until it's fixed.
    problem: Option<String>,
    next_look: f32,
    /// A different number for every match, so rounds don't repeat.
    seed: u64,
    show_details: bool,
    /// What everyone pressed last.
    inputs: Vec<sim::Input>,
}

/// For testing without a player: `--demo` lets the game play itself,
/// `--players 4` starts with that many spiders, and
/// `--picture file.png seconds` saves a picture. It can be given several times,
/// and the game quits after the last one. `--seed 7` always plays the same
/// match. `--film folder from to` saves every frame between two seconds, and
/// the game waits for each of them, so a slow computer films smoothly too.
#[derive(Resource)]
struct Options {
    demo: bool,
    players: usize,
    pictures: Vec<(String, f32)>,
    seed: Option<u64>,
    film: Option<Film>,
}

struct Film {
    folder: String,
    from: f32,
    to: f32,
}

/// Time since the last picture, for everything that moves.
#[derive(Resource, Default)]
struct Clock {
    pictures: u32,
    seconds: f32,
}

#[derive(Component)]
struct Picture;

#[derive(Component, PartialEq)]
enum Label {
    /// One player's name and wins, in their color.
    Score(usize),
    Message,
    Help,
    Problem,
    Details,
}

fn main() {
    let options = read_options();
    let session = match start(&options) {
        Ok(session) => session,
        Err(problem) => {
            eprintln!("The game can't start.\n\n{problem}\n\nPress Enter to close this window.");
            let _ = std::io::stdin().read_line(&mut String::new());
            std::process::exit(1);
        }
    };
    println!("Feel values: {}", session.folder.path().join("feel.toml").display());
    println!("Change a number there and save, and the running game picks it up.");

    let window = Window {
        title: "Spiders".into(),
        resolution: (1280, 720).into(),
        present_mode: PresentMode::AutoVsync,
        ..default()
    };
    App::new()
        .add_plugins(DefaultPlugins.set(WindowPlugin { primary_window: Some(window), ..default() }))
        .add_plugins(Material2dPlugin::<Neon>::default())
        .insert_resource(ClearColor(Color::BLACK))
        .insert_resource(session)
        .insert_resource(options)
        .init_resource::<Seats>()
        .init_resource::<Clock>()
        .add_systems(Startup, set_up)
        .add_systems(Update, (tick, shortcuts, watch_files, play, paint, write_labels).chain())
        .add_systems(Update, take_pictures)
        .run();
}

fn start(options: &Options) -> Result<Session, String> {
    let mut folder = DataFolder::find()?;
    let data = folder.read()?;
    let clock = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH);
    let seed = options.seed.unwrap_or(clock.map_or(1, |time| time.as_secs()));
    let game = Game::new(data, options.players, seed).map_err(|error| error.to_string())?;
    Ok(Session {
        game,
        stage: Stage::default(),
        folder,
        problem: None,
        next_look: 0.0,
        seed,
        show_details: false,
        inputs: Vec::new(),
    })
}

fn read_options() -> Options {
    // Two spiders from the start, so that there's always someone to hit.
    let mut options =
        Options { demo: false, players: 2, pictures: Vec::new(), seed: None, film: None };
    let mut words = std::env::args().skip(1);
    while let Some(word) = words.next() {
        match word.as_str() {
            "--demo" => options.demo = true,
            "--players" => {
                let count = words.next().and_then(|text| text.parse().ok()).unwrap_or(2);
                options.players = count.clamp(1, MOST_PLAYERS);
            }
            "--picture" => {
                let file = words.next().unwrap_or("picture.png".into());
                let seconds = words.next().and_then(|text| text.parse().ok()).unwrap_or(3.0);
                options.pictures.push((file, seconds));
            }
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

fn set_up(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<Neon>>,
) {
    commands.spawn(neon::camera());

    // One mesh for everything. It's filled again for every picture.
    commands.spawn((
        Picture,
        Mesh2d(meshes.add(empty_mesh())),
        MeshMaterial2d(materials.add(Neon::default())),
        NoFrustumCulling,
    ));

    let place = |top: Val, bottom: Val| Node {
        position_type: PositionType::Absolute,
        width: percent(100),
        justify_content: JustifyContent::Center,
        top,
        bottom,
        ..default()
    };
    let labels = [
        (Label::Message, place(percent(22), auto()), 54.0, Color::WHITE),
        (Label::Help, place(auto(), px(2)), 15.0, Color::srgb(0.72, 0.75, 0.9)),
        (Label::Problem, place(px(44), auto()), 20.0, Color::srgb(1.0, 0.45, 0.4)),
    ];
    for (label, node, size, ink) in labels {
        commands.spawn(node).with_child((
            label,
            Text::default(),
            TextFont { font_size: FontSize::Px(size), ..default() },
            TextColor(ink),
            TextLayout::justify(Justify::Center),
        ));
    }
    commands.spawn(place(px(2), auto())).with_children(|row| {
        for player in 0..PLAYERS.len() {
            let font = TextFont { font_size: FontSize::Px(20.0), ..default() };
            let ink = TextColor(name_and_color(player).1);
            row.spawn((Label::Score(player), Text::default(), font, ink));
        }
    });
    commands.spawn((
        Label::Details,
        Text::default(),
        TextFont { font_size: FontSize::Px(15.0), ..default() },
        Node { position_type: PositionType::Absolute, top: px(40), left: px(14), ..default() },
    ));
}

fn empty_mesh() -> Mesh {
    Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::default())
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, vec![[0.0f32; 3]; 3])
        .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, vec![[0.0f32; 4]; 3])
        .with_inserted_indices(Indices::U32(vec![0, 1, 2]))
}

/// A player's name and color, for text.
fn name_and_color(player: usize) -> (&'static str, Color) {
    let (name, ink) = PLAYERS[player % PLAYERS.len()];
    (name, Color::linear_rgb(ink.0, ink.1, ink.2))
}

/// While filming, every picture is exactly 1/60 of a second after the last one.
fn tick(options: Res<Options>, time: Res<Time<Real>>, mut clock: ResMut<Clock>) {
    clock.pictures += 1;
    clock.seconds = if options.film.is_some() { 1.0 / 60.0 } else { time.delta_secs() };
}

/// Keys that belong to the game itself rather than to a player.
fn shortcuts(
    keys: Res<ButtonInput<KeyCode>>,
    mut session: ResMut<Session>,
    mut window: Single<&mut Window>,
    mut exit: MessageWriter<AppExit>,
) {
    let session = &mut *session;
    if keys.just_pressed(KeyCode::KeyP) {
        session.game.paused = !session.game.paused;
    }
    if keys.just_pressed(KeyCode::KeyT) {
        session.game.slow_motion = !session.game.slow_motion;
    }
    if keys.just_pressed(KeyCode::KeyR) {
        restart(session, session.game.players());
    }
    if keys.just_pressed(KeyCode::F1) {
        session.show_details = !session.show_details;
    }
    if keys.just_pressed(KeyCode::F11) {
        window.mode = match window.mode {
            WindowMode::Windowed => WindowMode::BorderlessFullscreen(MonitorSelection::Current),
            _ => WindowMode::Windowed,
        };
    }
    if keys.just_pressed(KeyCode::Escape) {
        exit.write(AppExit::Success);
    }
}

fn restart(session: &mut Session, players: usize) {
    session.seed += 1;
    if let Err(error) = session.game.restart(players, session.seed) {
        session.problem = Some(error.to_string());
    }
    session.stage = Stage::default();
}

/// Picks up saved data files while the game runs.
fn watch_files(mut session: ResMut<Session>, time: Res<Time<Real>>) {
    let session = &mut *session;
    if time.elapsed_secs() < session.next_look {
        return;
    }
    session.next_look = time.elapsed_secs() + 0.25;
    if !session.folder.changed() {
        return;
    }
    let loaded = session.folder.read();
    let applied =
        loaded.and_then(|data| session.game.reload(data).map_err(|error| error.to_string()));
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
    window: Single<&Window>,
    camera: Single<(&Camera, &GlobalTransform)>,
) {
    let session = &mut *session;
    let already_joined = seats.devices.len();
    seats.join(&keys, &pads);
    let joined = seats.devices.len();
    if joined > session.game.players() {
        restart(session, joined);
    }
    let anyone = |button| pads.iter().any(|(_, pad)| pad.just_pressed(button));
    let again = keys.just_pressed(KeyCode::Enter) || anyone(GamepadButton::Start);
    if again && joined == already_joined && matches!(session.game.phase(), Phase::MatchOver { .. })
    {
        restart(session, session.game.players());
    }

    let view = session.game.view();
    let (camera, place) = *camera;
    let mouse_at =
        window.cursor_position().and_then(|at| camera.viewport_to_world_2d(place, at).ok());
    let from_spider_to_mouse = |player: usize| {
        let spider = &view.spiders[view.players.get(player)?.spider?];
        // Further than a stick can go, so that it always counts.
        Some((sim::Vec2::from(mouse_at?.to_array()) - spider.at) * 10.0)
    };
    let mut inputs = seats.read(session.game.players(), &keys, &mouse, &pads, from_spider_to_mouse);
    if options.demo {
        inputs = demo_inputs(&view);
    }

    let mut events = Vec::new();
    if session.game.paused && keys.just_pressed(KeyCode::Period) {
        events.extend(session.game.one_frame(&inputs));
    }
    events.extend(session.game.advance(clock.seconds, &inputs));
    session.inputs = inputs;
    let view = session.game.view();
    session.stage.react(&events, &view);
}

/// Everyone goes for the nearest other spider, to have something to look at.
fn demo_inputs(view: &sim::View) -> Vec<sim::Input> {
    let input = |player: usize| {
        let me = view.players[player].spider?;
        let at = view.spiders[me].at;
        let others = view.spiders.iter().enumerate().filter(|(i, spider)| *i != me && !spider.limp);
        let there = others
            .map(|(_, spider)| spider.at - at)
            .min_by(|a, b| a.length().total_cmp(&b.length()))
            .unwrap_or(sim::Vec2::X);
        let beat = view.frame + player as u32 * 37;
        let side = there.x.signum();
        // The weapon waves past the other one, and webs go up and towards it.
        let wave = there.y.atan2(there.x) + (beat as f32 * 0.22).sin() * 1.3;
        let aim = sim::Input::steps(sim::Vec2::new(wave.cos(), wave.sin()), 0);
        let web = sim::Input::steps(sim::Vec2::new(side * 0.6, 0.8), 0);
        let buttons = match beat % 90 {
            0..=3 => sim::Buttons::JUMP,
            10..=70 if there.length() > 5.0 => sim::Buttons::WEB,
            _ => 0,
        };
        let movement = sim::Vec2::new(side, there.y.signum() * 0.4);
        Some(sim::Input::new(movement, aim, web, buttons))
    };
    (0..view.players.len()).map(|player| input(player).unwrap_or_default()).collect()
}

fn paint(
    mut session: ResMut<Session>,
    seats: Res<Seats>,
    clock: Res<Clock>,
    picture: Single<&Mesh2d, With<Picture>>,
    camera: Single<(&mut Transform, &mut Projection), With<Camera2d>>,
    mut meshes: ResMut<Assets<Mesh>>,
) {
    let session = &mut *session;
    let slow = if session.game.slow_motion { 0.25 } else { 1.0 };
    let seconds = if session.game.paused { 0.0 } else { clock.seconds.min(0.1) * slow };
    let view = session.game.view();
    let solids = session.game.sim().solids();
    // Everyone who plays on this screen sees where their next web would go.
    let here = session.inputs.iter().take(seats.devices.len());
    let next_webs: Vec<sim::Vec2> = here.map(sim::Input::web_direction).collect();
    let room = session.game.sim().room();
    session.stage.paint(&view, &solids, room, &next_webs, seconds);

    // Show the whole room and a bit of its walls, whatever the window's shape.
    let (mut place, mut projection) = camera.into_inner();
    let shaken = session.stage.shaken();
    place.translation = Vec3::new(shaken.x, shaken.y, place.translation.z);
    if let Projection::Orthographic(lens) = &mut *projection {
        let shown = room + sim::Vec2::splat(1.6);
        lens.scaling_mode = ScalingMode::AutoMin { min_width: shown.x, min_height: shown.y };
    }

    let painter = &session.stage.painter;
    if let Some(mut mesh) = meshes.get_mut(&picture.0) {
        mesh.insert_attribute(Mesh::ATTRIBUTE_POSITION, painter.corners.clone());
        mesh.insert_attribute(Mesh::ATTRIBUTE_COLOR, painter.colors.clone());
        mesh.insert_indices(Indices::U32(painter.triangles.clone()));
    }
}

fn write_labels(
    session: Res<Session>,
    options: Res<Options>,
    seats: Res<Seats>,
    time: Res<Time<Real>>,
    mut labels: Query<(&Label, &mut Text, &mut TextColor)>,
) {
    let game = &session.game;
    let view = game.view();
    let name = |player: usize| name_and_color(player).0;
    for (label, mut text, mut ink) in &mut labels {
        let new = match label {
            Label::Score(player) => match view.players.get(*player) {
                Some(score) => format!("   {} {}   ", name(*player), score.wins),
                None => String::new(),
            },
            Label::Message if game.paused => "Paused".into(),
            Label::Message => match view.phase {
                Phase::GetReady { .. } => format!("Round {}", view.round),
                Phase::Fight => String::new(),
                Phase::RoundOver { winner: Some(winner), .. } => {
                    format!("{} wins the round", name(winner))
                }
                Phase::RoundOver { winner: None, .. } => "Nobody wins the round".into(),
                Phase::MatchOver { winner } => {
                    format!("{} wins the match!\nEnter or Start to play again", name(winner))
                }
            },
            Label::Help if options.demo => String::new(),
            Label::Help => help(&seats),
            Label::Problem => session.problem.clone().unwrap_or_default(),
            Label::Details if session.show_details => {
                let spider = view.spiders.first();
                let speed = spider.map_or(0.0, |spider| spider.velocity.length());
                format!(
                    "{:.0} pictures per second\nframe {}\nstate {:016x}\n{} at {:.1} m/s{}",
                    1.0 / time.delta_secs().max(0.0001),
                    view.frame,
                    game.sim().hash(),
                    name(0),
                    speed,
                    if game.slow_motion { "\nslow motion" } else { "" },
                )
            }
            Label::Details => String::new(),
        };
        if text.0 != new {
            text.0 = new;
            if *label == Label::Message {
                ink.0 = winner(view.phase).map_or(Color::WHITE, |player| name_and_color(player).1);
            }
        }
    }
}

fn winner(phase: Phase) -> Option<usize> {
    match phase {
        Phase::RoundOver { winner, .. } => winner,
        Phase::MatchOver { winner } => Some(winner),
        _ => None,
    }
}

fn help(seats: &Seats) -> String {
    let keyboard = "Keyboard: W A S D to move, Space to jump, mouse to aim the blade\n\
        Left button: web where the keys point. Right button: web to the mouse.";
    let gamepad = "Gamepad: left stick to move and aim the web, right stick to aim the blade\n\
        Left bumper: jump. Right bumper: web.";
    let web = "Hold the web button to swing and reel in. Let go to fly.";
    let join = "Press Space or A to join as";
    let keys = "P pause   . one frame   T slow motion   R restart   F1 details   F11 full screen";
    match seats.devices.len() {
        0 => format!("{join} {}\n\n{keyboard}\n\n{gamepad}\n\n{web}\n\n{keys}", PLAYERS[0].0),
        1 => format!("{join} {}   |   {keys}", PLAYERS[1].0),
        _ => keys.into(),
    }
}

fn take_pictures(
    mut commands: Commands,
    options: Res<Options>,
    time: Res<Time<Real>>,
    clock: Res<Clock>,
    mut taken: Local<usize>,
    mut exit: MessageWriter<AppExit>,
) {
    if let Some(film) = &options.film {
        let now = clock.pictures as f32 / 60.0;
        if (film.from..film.to).contains(&now) {
            let file = format!("{}/{:05}.png", film.folder, clock.pictures);
            commands.spawn(Screenshot::primary_window()).observe(save_to_disk(file));
        } else if now > film.to + 0.5 {
            exit.write(AppExit::Success);
        }
        return;
    }
    let Some((_, last)) = options.pictures.last() else { return };
    let now = time.elapsed_secs();
    if let Some((file, _)) = options.pictures.get(*taken).filter(|(_, seconds)| now > *seconds) {
        *taken += 1;
        commands.spawn(Screenshot::primary_window()).observe(save_to_disk(file.clone()));
    }
    // A little later the files are on disk.
    if now > last + 2.0 && *taken == options.pictures.len() {
        exit.write(AppExit::Success);
    }
}
