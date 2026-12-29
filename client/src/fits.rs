//! Only for tests: lays out a screen without a window and looks whether all of it
//! has a place and can be read.

use crate::lettering::{self, Album, Motif, Painted};
use crate::look::PLAIN_CAPITALS;
use bevy::camera::{ComputedCameraValues, RenderTargetInfo};
use bevy::image::TextureAtlasPlugin;
use bevy::input::InputPlugin;
use bevy::input_focus::InputFocusPlugin;
use bevy::prelude::*;
use bevy::text::TextPlugin;
use bevy::transform::TransformPlugin;
use bevy::ui::{ComputedNode, UiGlobalTransform, UiPlugin, UiSystems};
use bevy::window::{WindowPlugin, WindowResolution};

/// A small window, a Steam Deck, a television and a wide screen.
pub const SIZES: [UVec2; 4] =
    [UVec2::new(1280, 720), UVec2::new(1280, 800), UVec2::new(1920, 1080), UVec2::new(2560, 1080)];

/// Everything that Bevy needs to lay out a screen of this size.
pub fn app(size: UVec2) -> App {
    let mut app = App::new();
    let resolution = WindowResolution::new(size.x, size.y);
    let window = Window { resolution, ..default() };
    app.add_plugins((
        MinimalPlugins,
        AssetPlugin::default(),
        InputPlugin,
        WindowPlugin { primary_window: Some(window), ..default() },
        TransformPlugin,
        (ImagePlugin::default(), TextureAtlasPlugin, InputFocusPlugin),
        TextPlugin,
        UiPlugin,
    ));
    app.init_resource::<Album>()
        .add_systems(PreUpdate, crate::fit_words_to_window)
        .add_systems(PostUpdate, lettering::paint.before(UiSystems::Prepare));
    let target_info = Some(RenderTargetInfo { physical_size: size, scale_factor: 1.0 });
    let computed = ComputedCameraValues { target_info, ..default() };
    app.world_mut().spawn((Camera2d, Camera { computed, ..default() }));
    app
}

/// The one thing that has this component.
pub fn the_only<T: Component>(app: &mut App) -> Entity {
    let world = app.world_mut();
    world.query_filtered::<Entity, With<T>>().single(world).unwrap()
}

/// `root` has rows of things in it, one below the other.
pub fn check(app: &mut App, root: Entity, name: &str) {
    // One for the new nodes, and one for what depends on their size.
    (0..3).for_each(|_| app.update());
    let world = app.world_mut();
    let window = world.query::<&Window>().single(world).unwrap().size();
    let name = format!("{name} at {window}");
    let scale = world.resource::<UiScale>().0;
    let mut boxes = world.query::<(&ComputedNode, &UiGlobalTransform)>();
    let place = |world: &World, entity: Entity| {
        let (node, at) = boxes.get(world, entity).unwrap();
        Rect::from_center_size(at.translation, node.size())
    };
    let mut place = place;
    let mut open = vec![(root, Rect::from_corners(Vec2::ZERO, window))];
    let mut seen = 0;
    while let Some((entity, around)) = open.pop() {
        seen += 1;
        let spot = place(world, entity);
        let painted = world.get::<Painted>(entity);
        // The light around a title may leave the picture.
        if !painted.is_some_and(|painted| matches!(painted.what, Motif::Title(_))) {
            let sticks_out = (around.min - spot.min).max(spot.max - around.max).max_element();
            assert!(sticks_out < 1.5, "{name}: {spot:?} is outside of {around:?}, {painted:?}");
        }
        let high = match (painted, world.get::<TextFont>(entity)) {
            (
                Some(Painted {
                    what: Motif::Words(_) | Motif::Title(_) | Motif::Rimmed(_),
                    high,
                    ..
                }),
                _,
            ) => *high,
            (_, Some(TextFont { font_size: FontSize::Px(size), .. })) => size * PLAIN_CAPITALS,
            _ => f32::MAX,
        };
        let least = if window.y < 1000.0 { 13.9 } else { 20.0 };
        assert!(high * scale >= least, "{name}: {painted:?} is only {} high", high * scale);
        // Things in one row or column don't cover each other.
        let children: Vec<Entity> =
            world.get::<Children>(entity).map_or(Vec::new(), |all| all.to_vec());
        let is_apart = |child: &Entity| {
            world
                .get::<Node>(*child)
                .is_some_and(|node| node.position_type == PositionType::Relative)
                && !world
                    .get::<Painted>(*child)
                    .is_some_and(|it| matches!(it.what, Motif::Title(_)))
        };
        let spots: Vec<Rect> = children
            .iter()
            .filter(|child| is_apart(child))
            .map(|child| place(world, *child))
            .collect();
        for (i, one) in spots.iter().enumerate() {
            for other in &spots[..i] {
                let shared = one.intersect(*other).size();
                assert!(shared.min_element() < 1.5, "{name}: {one:?} covers {other:?}");
            }
        }
        // What's cut off on purpose may be longer.
        let clips =
            world.get::<Node>(entity).is_some_and(|node| node.overflow != Overflow::visible());
        if !clips {
            open.extend(children.into_iter().map(|child| (child, spot)));
        }
    }
    assert!(seen > 3, "{name} is empty");
}
