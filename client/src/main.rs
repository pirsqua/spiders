//! The rough version of the game: enough to feel the swing and fight a round.
//!
//! This only shows the match and passes on what players press. Every rule is
//! in the `sim` crate.

mod controls;
mod draw;
mod files;
mod game;
mod legs;
mod paint;

use bevy::asset::RenderAssetUsages;
use bevy::camera::ScalingMode;
use bevy::camera::visibility::NoFrustumCulling;
use bevy::mesh::{Indices, PrimitiveTopology};
use bevy::prelude::*;
use bevy::render::view::screenshot::{Screenshot, save_to_disk};
use bevy::sprite_render::AlphaMode2d;
use bevy::window::{MonitorSelection, PresentMode, WindowMode};
use controls::Seats;
use draw::{BACKGROUND, PLAYERS, Stage};
use files::DataFolder;
use game::Game;
use paint::Ink;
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
}

/// For testing without a player: `--demo` lets the game play itself, and
/// `--picture file.png seconds` saves one picture and quits.
#[derive(Resource, Default)]
struct Options {
    demo: bool,
    picture: Option<(String, f32)>,
}

#[derive(Component)]
struct Picture;

#[derive(Component, PartialEq)]
enum Label {
    Score,
    Message,
    Help,
    Problem,
    Details,
}

fn main() {
    let session = match start() {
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
        .insert_resource(ClearColor(color(BACKGROUND)))
        .insert_resource(session)
        .insert_resource(read_options())
        .init_resource::<Seats>()
        .add_systems(Startup, set_up)
        .add_systems(Update, (shortcuts, watch_files, play, paint, write_labels).chain())
        .add_systems(Update, take_picture)
        .run();
}

fn start() -> Result<Session, String> {
    let mut folder = DataFolder::find()?;
    let data = folder.read()?;
    let clock = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH);
    let seed = clock.map_or(1, |time| time.as_secs());
    // Two spiders from the start, so that there's always someone to hit.
    let game = Game::new(data, 2, seed).map_err(|error| error.to_string())?;
    Ok(Session {
        game,
        stage: Stage::default(),
        folder,
        problem: None,
        next_look: 0.0,
        seed,
        show_details: false,
    })
}

fn read_options() -> Options {
    let mut options = Options::default();
    let mut words = std::env::args().skip(1);
    while let Some(word) = words.next() {
        match word.as_str() {
            "--demo" => options.demo = true,
            "--picture" => {
                let file = words.next().unwrap_or("picture.png".into());
                let seconds = words.next().and_then(|text| text.parse().ok()).unwrap_or(3.0);
                options.picture = Some((file, seconds));
            }
            _ => eprintln!("I don't know the option {word}"),
        }
    }
    options
}

fn set_up(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<ColorMaterial>>,
) {
    commands.spawn(Camera2d);

    // One mesh for everything. It's filled again for every picture.
    let material = ColorMaterial { alpha_mode: AlphaMode2d::Blend, ..default() };
    commands.spawn((
        Picture,
        Mesh2d(meshes.add(empty_mesh())),
        MeshMaterial2d(materials.add(material)),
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
        (Label::Score, place(px(2), auto()), 19.0, Color::WHITE),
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

fn color(ink: Ink) -> Color {
    Color::srgba(ink.0, ink.1, ink.2, ink.3)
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
    time: Res<Time<Real>>,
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
    events.extend(session.game.advance(time.delta_secs(), &inputs));
    let view = session.game.view();
    session.stage.react(&events, &view);
}

/// Presses changing buttons for everyone, to have something to look at.
fn demo_inputs(view: &sim::View) -> Vec<sim::Input> {
    let input = |player: usize| {
        let beat = view.frame / 24 + player as u32 * 7;
        let side = if (beat / 5).is_multiple_of(2) { 1.0 } else { -1.0 };
        let aim = sim::Vec2::new(side * 0.6, 0.8);
        let buttons = match beat % 5 {
            0 => sim::Buttons::JUMP,
            1..=3 => sim::Buttons::WEB,
            _ => 0,
        };
        sim::Input::from_sticks(sim::Vec2::new(side, 0.3), aim, 0, buttons)
    };
    (0..view.players.len()).map(input).collect()
}

fn paint(
    mut session: ResMut<Session>,
    seats: Res<Seats>,
    time: Res<Time<Real>>,
    picture: Single<&Mesh2d, With<Picture>>,
    camera: Single<(&mut Transform, &mut Projection), With<Camera2d>>,
    mut meshes: ResMut<Assets<Mesh>>,
) {
    let session = &mut *session;
    let slow = if session.game.slow_motion { 0.25 } else { 1.0 };
    let seconds = if session.game.paused { 0.0 } else { time.delta_secs().min(0.1) * slow };
    let view = session.game.view();
    let solids = session.game.sim().solids();
    let aims: Vec<bool> = (0..view.players.len()).map(|i| i < seats.devices.len()).collect();
    session.stage.paint(&view, &solids, &aims, seconds);

    // Show the whole room and a bit of its walls, whatever the window's shape.
    let (mut place, mut projection) = camera.into_inner();
    let shaken = session.stage.shaken();
    place.translation = Vec3::new(shaken.x, shaken.y, place.translation.z);
    if let Projection::Orthographic(lens) = &mut *projection {
        let shown = session.game.sim().room() + sim::Vec2::splat(1.6);
        lens.scaling_mode = ScalingMode::AutoMin { min_width: shown.x, min_height: shown.y };
    }

    let painter = &session.stage.painter;
    let colors: Vec<[f32; 4]> =
        painter.colors.iter().map(|ink| color(*ink).to_linear().to_f32_array()).collect();
    if let Some(mut mesh) = meshes.get_mut(&picture.0) {
        mesh.insert_attribute(Mesh::ATTRIBUTE_POSITION, painter.corners.clone());
        mesh.insert_attribute(Mesh::ATTRIBUTE_COLOR, colors);
        mesh.insert_indices(Indices::U32(painter.triangles.clone()));
    }
}

fn write_labels(
    session: Res<Session>,
    seats: Res<Seats>,
    time: Res<Time<Real>>,
    mut labels: Query<(&Label, &mut Text)>,
) {
    let game = &session.game;
    let view = game.view();
    let name = |player: usize| PLAYERS[player % PLAYERS.len()].0;
    for (label, mut text) in &mut labels {
        let new = match label {
            Label::Score => {
                let score =
                    |(i, player): (usize, &sim::PlayerView)| format!("{} {}", name(i), player.wins);
                view.players.iter().enumerate().map(score).collect::<Vec<_>>().join("     ")
            }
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
        }
    }
}

fn help(seats: &Seats) -> String {
    let keyboard = "Keyboard: W A S D to move, mouse to aim, Space to jump, left button for a web";
    let gamepad = "Gamepad: left stick to move, right stick to aim, left bumper to jump, right bumper for a web";
    let web = "Hold the web button to swing and reel in. Let go to fly.";
    let join = "Press Space or A to join as";
    let keys = "P pause   . one frame   T slow motion   R restart   F1 details   F11 full screen";
    match seats.devices.len() {
        0 => format!("{join} {}\n\n{keyboard}\n{gamepad}\n{web}\n\n{keys}", PLAYERS[0].0),
        1 => format!("{join} {}   |   {keys}", PLAYERS[1].0),
        _ => keys.into(),
    }
}

fn take_picture(
    mut commands: Commands,
    options: Res<Options>,
    time: Res<Time<Real>>,
    mut asked: Local<bool>,
    mut exit: MessageWriter<AppExit>,
) {
    let Some((file, seconds)) = &options.picture else { return };
    if time.elapsed_secs() > *seconds && !*asked {
        *asked = true;
        commands.spawn(Screenshot::primary_window()).observe(save_to_disk(file.clone()));
    }
    // A little later the file is on disk.
    if time.elapsed_secs() > seconds + 2.0 {
        exit.write(AppExit::Success);
    }
}
