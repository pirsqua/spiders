//! How things get onto the screen: the materials, the two cameras and the
//! last touch on the finished picture.
//!
//! First a small extra camera draws only light into a picture of its own.
//! Then the real camera draws the scene, and everything that isn't a light
//! itself looks up how much light falls on it there.

use bevy::asset::{RenderAssetUsages, embedded_asset};
use bevy::camera::visibility::RenderLayers;
use bevy::camera::{ClearColorConfig, Hdr, RenderTarget};
use bevy::core_pipeline::fullscreen_material::{FullscreenMaterial, FullscreenMaterialPlugin};
use bevy::core_pipeline::tonemapping::{DebandDither, Tonemapping, tonemapping};
use bevy::core_pipeline::{Core2d, Core2dSystems};
use bevy::ecs::schedule::{ScheduleConfigs, ScheduleLabel};
use bevy::ecs::system::BoxedSystem;
use bevy::mesh::MeshVertexBufferLayoutRef;
use bevy::post_process::bloom::{Bloom, bloom};
use bevy::prelude::*;
use bevy::render::RenderApp;
use bevy::render::extract_component::ExtractComponent;
use bevy::render::render_resource::{
    AsBindGroup, BlendComponent, BlendFactor, BlendOperation, BlendState, Extent3d,
    RenderPipelineDescriptor, ShaderType, SpecializedMeshPipelineError, TextureDimension,
    TextureFormat,
};
use bevy::shader::ShaderRef;
use bevy::sprite_render::Material2dPlugin;
use bevy::sprite_render::{AlphaMode2d, Material2d, Material2dKey, Material2dPipeline};

/// Size of the light picture. Light is soft, so it can be much smaller than the
/// screen.
const LIGHT_SIZE: [u32; 2] = [640, 400];
/// Things on this layer are only seen by the light camera.
pub const LIGHT_LAYER: usize = 1;

/// Light that's always there, so that nothing is lost completely.
const STARLIGHT: Color = Color::linear_rgb(0.040, 0.040, 0.095);

pub struct NeonPlugin;

impl Plugin for NeonPlugin {
    fn build(&self, app: &mut App) {
        embedded_asset!(app, "shaders/neon.wgsl");
        embedded_asset!(app, "shaders/light.wgsl");
        embedded_asset!(app, "shaders/haze.wgsl");
        embedded_asset!(app, "shaders/finish.wgsl");
        app.add_plugins((
            Material2dPlugin::<Neon>::default(),
            Material2dPlugin::<Lamp>::default(),
            Material2dPlugin::<Smoke>::default(),
            FullscreenMaterialPlugin::<Finish>::default(),
        ));
    }
}

/// The part of the world that the light picture shows, in meters.
#[derive(ShaderType, Clone, Copy, Default, Debug)]
pub struct Shine {
    pub center: Vec2,
    pub size: Vec2,
}

/// Everything in the scene is drawn with this one. A corner's last number says
/// how much it hides of what's behind it, so one mesh can hold both solid
/// shapes and pure light (see `paint::Ink`).
#[derive(Asset, TypePath, AsBindGroup, Clone)]
pub struct Neon {
    #[uniform(0)]
    pub shine: Shine,
    #[texture(1)]
    #[sampler(2)]
    pub light: Handle<Image>,
}

impl Material2d for Neon {
    fn fragment_shader() -> ShaderRef {
        "embedded://spiders/shaders/neon.wgsl".into()
    }

    fn alpha_mode(&self) -> AlphaMode2d {
        AlphaMode2d::Blend
    }

    fn specialize(
        _: &Material2dPipeline,
        descriptor: &mut RenderPipelineDescriptor,
        _: &MeshVertexBufferLayoutRef,
        _: Material2dKey<Self>,
    ) -> Result<(), SpecializedMeshPipelineError> {
        blend_with(descriptor, BlendState::PREMULTIPLIED_ALPHA_BLENDING);
        Ok(())
    }
}

/// Light on its way into the light picture.
#[derive(Asset, TypePath, AsBindGroup, Clone, Default)]
pub struct Lamp {}

/// Adds to what's there, and never hides anything.
const ADD: BlendState = {
    let sum = BlendComponent {
        src_factor: BlendFactor::One,
        dst_factor: BlendFactor::One,
        operation: BlendOperation::Add,
    };
    BlendState { color: sum, alpha: sum }
};

impl Material2d for Lamp {
    fn fragment_shader() -> ShaderRef {
        "embedded://spiders/shaders/light.wgsl".into()
    }

    fn alpha_mode(&self) -> AlphaMode2d {
        AlphaMode2d::Blend
    }

    fn specialize(
        _: &Material2dPipeline,
        descriptor: &mut RenderPipelineDescriptor,
        _: &MeshVertexBufferLayoutRef,
        _: Material2dKey<Self>,
    ) -> Result<(), SpecializedMeshPipelineError> {
        blend_with(descriptor, ADD);
        Ok(())
    }
}

#[derive(ShaderType, Clone, Copy, Default, Debug)]
pub struct Air {
    pub center: Vec2,
    pub size: Vec2,
    pub room: Vec2,
    pub time: f32,
    pub strength: f32,
}

/// The smoke in the room, lit by the light picture.
#[derive(Asset, TypePath, AsBindGroup, Clone)]
pub struct Smoke {
    #[uniform(0)]
    pub air: Air,
    #[texture(1)]
    #[sampler(2)]
    pub light: Handle<Image>,
    #[texture(3)]
    #[sampler(4)]
    pub smoke: Handle<Image>,
}

impl Material2d for Smoke {
    fn fragment_shader() -> ShaderRef {
        "embedded://spiders/shaders/haze.wgsl".into()
    }

    fn alpha_mode(&self) -> AlphaMode2d {
        AlphaMode2d::Blend
    }

    fn specialize(
        _: &Material2dPipeline,
        descriptor: &mut RenderPipelineDescriptor,
        _: &MeshVertexBufferLayoutRef,
        _: Material2dKey<Self>,
    ) -> Result<(), SpecializedMeshPipelineError> {
        blend_with(descriptor, ADD);
        Ok(())
    }
}

fn blend_with(descriptor: &mut RenderPipelineDescriptor, blend: BlendState) {
    if let Some(fragment) = &mut descriptor.fragment {
        for target in fragment.targets.iter_mut().flatten() {
            target.blend = Some(blend);
        }
    }
}

/// The last touch, after the glow: see `finish.wgsl`.
#[derive(Component, ExtractComponent, Clone, Copy, ShaderType, Default)]
#[extract_app(RenderApp)]
pub struct Finish {
    pub shocks: [Vec4; 4],
    pub aspect: f32,
    pub split: f32,
    pub corners: f32,
    pub time: f32,
}

impl FullscreenMaterial for Finish {
    fn fragment_shader() -> ShaderRef {
        "embedded://spiders/shaders/finish.wgsl".into()
    }

    fn schedule() -> impl ScheduleLabel + Clone {
        Core2d
    }

    fn schedule_configs(system: ScheduleConfigs<BoxedSystem>) -> ScheduleConfigs<BoxedSystem> {
        system.in_set(Core2dSystems::PostProcess).after(bloom).before(tonemapping)
    }
}

/// The camera that you see through. Colors above 1 bleed into their
/// surroundings, and very bright ones turn white in the middle, like a real
/// neon tube.
#[derive(Component)]
pub struct Eye;

/// The camera that only sees light.
#[derive(Component)]
pub struct LightEye;

pub fn eye() -> impl Bundle {
    (
        Eye,
        Camera2d,
        Bloom { intensity: 0.13, low_frequency_boost: 0.45, ..Bloom::NATURAL },
        // `finish.wgsl` does this itself.
        Tonemapping::None,
        // Soft light on black shows stripes without this.
        DebandDither::Enabled,
        Finish::default(),
    )
}

pub fn light_eye(picture: Handle<Image>) -> impl Bundle {
    (
        LightEye,
        Camera2d,
        Camera { order: -1, clear_color: ClearColorConfig::Custom(STARLIGHT), ..default() },
        RenderTarget::from(picture),
        RenderLayers::layer(LIGHT_LAYER),
        Hdr,
        Msaa::Off,
        Tonemapping::None,
        DebandDither::Disabled,
    )
}

pub fn light_picture() -> Image {
    Image::new_target_texture(LIGHT_SIZE[0], LIGHT_SIZE[1], TextureFormat::Rgba16Float, None)
}

/// A small picture that the game fills in itself, 4 bytes for each dot.
pub fn plain_picture(size: [u32; 2], dots: Vec<u8>) -> Image {
    let size = Extent3d { width: size[0], height: size[1], depth_or_array_layers: 1 };
    Image::new(
        size,
        TextureDimension::D2,
        dots,
        TextureFormat::Rgba8Unorm,
        RenderAssetUsages::default(),
    )
}
