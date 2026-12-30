//! Puts what `draw` paints onto the screen: meshes, cameras and pictures that
//! are filled again and again.

use crate::controls::Seats;
use crate::draw::Scene;
use crate::neon::{self, Air, Eye, Finish, LIGHT_LAYER, Lamp, LightEye, Neon, Shine, Smoke};
use crate::paint::{Ink, Painter};
use crate::spider::Colors;
use crate::valley::DEPTH;
use crate::{Clock, Options, Session, again, message};
use bevy::asset::RenderAssetUsages;
use bevy::camera::ScalingMode;
use bevy::camera::visibility::{NoFrustumCulling, RenderLayers};
use bevy::mesh::{Indices, PrimitiveTopology};
use bevy::prelude::*;

/// The light picture shows a bit more than the screen, so that there's still
/// light at the edges when the camera shakes.
const EXTRA_LIGHT: f32 = 1.12;
/// Calm words on the screen.
pub const SIGN: Colors = Colors { body: Ink(0.62, 0.55, 1.0, 1.0), blade: Ink::hex(0xff4326) };

/// Everything that `show` fills again.
#[derive(Resource)]
pub struct Screen {
    neon: Handle<Neon>,
    smoke: Handle<Smoke>,
    smoke_picture: Handle<Image>,
    scene: Handle<Mesh>,
    lamps: Handle<Mesh>,
    map: Handle<Mesh>,
    valley: [Handle<Mesh>; 3],
    air: Handle<Mesh>,
    map_version: u32,
    dots: Vec<u8>,
}

/// A layer of the valley, from far to near.
#[derive(Component)]
pub struct Backdrop(usize);

pub fn set_up(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut images: ResMut<Assets<Image>>,
    mut neons: ResMut<Assets<Neon>>,
    mut lamp_materials: ResMut<Assets<Lamp>>,
    mut smokes: ResMut<Assets<Smoke>>,
) {
    let light = images.add(neon::light_picture());
    let smoke_picture = images.add(neon::plain_picture([1, 1], vec![0; 4]));
    let neon = neons.add(Neon { shine: Shine::default(), light: light.clone() });
    let smoke = Smoke { air: Air::default(), light: light.clone(), smoke: smoke_picture.clone() };
    let mut mesh = || meshes.add(empty_mesh());
    let screen = Screen {
        neon,
        smoke: smokes.add(smoke),
        smoke_picture,
        scene: mesh(),
        lamps: mesh(),
        map: mesh(),
        valley: [mesh(), mesh(), mesh()],
        air: mesh(),
        map_version: 0,
        dots: Vec::new(),
    };

    commands.spawn(neon::eye());
    commands.spawn(neon::light_eye(light));
    let at = |depth: f32| Transform::from_xyz(0.0, 0.0, depth);
    for (i, layer) in screen.valley.iter().enumerate() {
        commands.spawn((
            Backdrop(i),
            Mesh2d(layer.clone()),
            MeshMaterial2d(screen.neon.clone()),
            at(-30.0 + 5.0 * i as f32),
            NoFrustumCulling,
        ));
    }
    commands.spawn((
        Mesh2d(screen.air.clone()),
        MeshMaterial2d(screen.smoke.clone()),
        at(-5.0),
        NoFrustumCulling,
    ));
    for (mesh, depth) in [(&screen.map, 0.0), (&screen.scene, 5.0)] {
        commands.spawn((
            Mesh2d(mesh.clone()),
            MeshMaterial2d(screen.neon.clone()),
            at(depth),
            NoFrustumCulling,
        ));
    }
    commands.spawn((
        Mesh2d(screen.lamps.clone()),
        MeshMaterial2d(lamp_materials.add(Lamp::default())),
        RenderLayers::layer(LIGHT_LAYER),
        NoFrustumCulling,
    ));
    commands.insert_resource(screen);
}

/// Paints the match and hands the result to Bevy.
#[expect(clippy::too_many_arguments, reason = "Bevy passes everything a system needs this way")]
#[expect(clippy::type_complexity, reason = "Two cameras need two filters")]
pub fn show(
    mut session: ResMut<Session>,
    mut screen: ResMut<Screen>,
    seats: Res<Seats>,
    clock: Res<Clock>,
    options: Res<Options>,
    window: Single<&Window>,
    eye: Single<(&mut Transform, &mut Projection, &mut Finish), With<Eye>>,
    light_eye: Single<(&mut Transform, &mut Projection), (With<LightEye>, Without<Eye>)>,
    mut backdrops: Query<(&Backdrop, &mut Transform), (Without<Eye>, Without<LightEye>)>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut images: ResMut<Assets<Image>>,
    mut neons: ResMut<Assets<Neon>>,
    mut smokes: ResMut<Assets<Smoke>>,
) {
    let (session, screen) = (&mut *session, &mut *screen);
    let shown = session.shown();
    let seconds = clock.seconds.min(0.1) * shown.speed();
    let (view, solids, room) = (shown.view(), shown.sim().solids(), shown.sim().room());
    // Everyone who plays on this screen sees where their next web would go.
    // Online, the players before the first one here sit somewhere else.
    let elsewhere = std::iter::repeat_n(None, shown.first_here());
    let here = if session.menu.is_open() { 0 } else { seats.devices.len() };
    let here = session.inputs.iter().take(here).map(|input| Some(input.web_direction()));
    let next_webs: Vec<_> = elsewhere.chain(here).collect();
    // Nobody knows what players on other computers picked, or who played in a
    // match from before.
    let heads = match session.online.is_some() || session.watching.is_some() {
        true => Vec::new(),
        false => seats.heads(),
    };
    let (words, whose) = message(session);
    // Nobody counts the fight behind the menu.
    let needed = if session.is_show() { 0 } else { shown.sim().wins_needed() };
    let has_names = shown.has_names();
    let swords = shown.sim().swords().to_vec();
    let map = shown.sim().map().clone();
    let closeup = again::closeup(session);
    session.stage.paint(&Scene {
        view: &view,
        solids: &solids,
        room,
        map: &map,
        next_webs: &next_webs,
        heads: &heads,
        swords: &swords,
        words: (&words, sign_colors(whose)),
        needed,
        has_names,
        aspect: window.width() / window.height().max(1.0),
        dots: window.physical_height() as f32,
        camera: &session.game.data().camera,
        closeup,
        seconds,
        real_seconds: clock.seconds.min(0.1),
        hide_fighters: options.hide_fighters,
    });

    let stage = &session.stage;
    let lens = &stage.lens;
    let (shaken, turned) = lens.shaken();
    let look_at = |eye: &mut Transform, lens: &mut Projection, center: Vec2, size: Vec2| {
        eye.translation = center.extend(eye.translation.z);
        if let Projection::Orthographic(lens) = lens {
            lens.scaling_mode = ScalingMode::Fixed { width: size.x, height: size.y };
        }
    };
    let (mut place, mut projection, mut finish) = eye.into_inner();
    look_at(&mut place, &mut projection, lens.center + shaken, lens.size());
    place.rotation = Quat::from_rotation_z(turned);
    let shine = Shine { center: lens.center, size: lens.size() * EXTRA_LIGHT };
    let (mut place, mut projection) = light_eye.into_inner();
    look_at(&mut place, &mut projection, shine.center, shine.size);
    for (backdrop, mut place) in &mut backdrops {
        let slide = lens.center * DEPTH[backdrop.0];
        (place.translation.x, place.translation.y) = (slide.x, slide.y);
    }

    finish.split = 0.0035 * lens.trouble().powi(2) + 0.012 * again::jolt(session);
    finish.corners = 0.25;
    finish.time = clock.pictures as f32 / 60.0;

    if let Some(mut neon) = neons.get_mut(&screen.neon) {
        neon.shine = shine;
    }
    if let Some(mut smoke) = smokes.get_mut(&screen.smoke) {
        smoke.air = Air {
            center: shine.center,
            size: shine.size,
            room: stage.haze.covers(),
            time: (clock.pictures % 216_000) as f32 / 60.0,
            strength: 0.055,
        };
    }
    stage.haze.picture(&mut screen.dots);
    let new = neon::plain_picture(stage.haze.size(), screen.dots.clone());
    // The picture keeps its handle, so the material finds the new dots.
    let _ = images.insert(&screen.smoke_picture, new);

    let mut fill = |handle: &Handle<Mesh>, painter: &Painter| {
        if let Some(mut mesh) = meshes.get_mut(handle) {
            mesh.insert_attribute(Mesh::ATTRIBUTE_POSITION, painter.corners.clone());
            mesh.insert_attribute(Mesh::ATTRIBUTE_COLOR, painter.colors.clone());
            mesh.insert_attribute(Mesh::ATTRIBUTE_UV_0, painter.lit.clone());
            mesh.insert_indices(Indices::U32(painter.triangles.clone()));
        }
    };
    fill(&screen.scene, &stage.painter);
    fill(&screen.lamps, &stage.lamps);
    if screen.map_version != stage.map_version {
        screen.map_version = stage.map_version;
        fill(&screen.map, &stage.map);
        for (mesh, painter) in screen.valley.iter().zip(&stage.backdrop.layers) {
            fill(mesh, painter);
        }
        let mut air = Painter::default();
        air.block(Vec2::ZERO, room / 2.0, Vec2::X, Ink::default());
        fill(&screen.air, &air);
    }
}

fn empty_mesh() -> Mesh {
    Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::default())
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, vec![[0.0f32; 3]; 3])
        .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, vec![[0.0f32; 4]; 3])
        .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, vec![[0.0f32; 2]; 3])
        .with_inserted_indices(Indices::U32(vec![0, 1, 2]))
}

/// The colors of the big words: those of whoever they're about, or calm ones.
pub fn sign_colors(whose: Option<usize>) -> Colors {
    whose.map_or(SIGN, crate::draw::colors)
}
