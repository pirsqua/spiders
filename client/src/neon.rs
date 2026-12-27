//! The one material that everything is drawn with, and the camera that makes
//! bright things glow.

use bevy::core_pipeline::tonemapping::{DebandDither, Tonemapping};
use bevy::mesh::MeshVertexBufferLayoutRef;
use bevy::post_process::bloom::Bloom;
use bevy::prelude::*;
use bevy::render::render_resource::{
    AsBindGroup, BlendState, RenderPipelineDescriptor, SpecializedMeshPipelineError,
};
use bevy::sprite_render::{AlphaMode2d, Material2d, Material2dKey, Material2dPipeline};

/// Shows the colors of a mesh as they are. A corner's last number says how much
/// it hides of what's behind it, so one mesh can hold both solid shapes and
/// pure light (see `paint::Ink`).
#[derive(Asset, TypePath, AsBindGroup, Clone, Default)]
pub struct Neon {}

impl Material2d for Neon {
    fn alpha_mode(&self) -> AlphaMode2d {
        AlphaMode2d::Blend
    }

    fn specialize(
        _: &Material2dPipeline,
        descriptor: &mut RenderPipelineDescriptor,
        _: &MeshVertexBufferLayoutRef,
        _: Material2dKey<Self>,
    ) -> Result<(), SpecializedMeshPipelineError> {
        if let Some(fragment) = &mut descriptor.fragment {
            for target in fragment.targets.iter_mut().flatten() {
                target.blend = Some(BlendState::PREMULTIPLIED_ALPHA_BLENDING);
            }
        }
        Ok(())
    }
}

/// Colors above 1 bleed into their surroundings, and very bright ones turn
/// white in the middle, like a real neon tube.
pub fn camera() -> impl Bundle {
    (
        Camera2d,
        Bloom { intensity: 0.32, ..Bloom::NATURAL },
        Tonemapping::AcesFitted,
        // Soft light on black shows stripes without this.
        DebandDither::Enabled,
    )
}
