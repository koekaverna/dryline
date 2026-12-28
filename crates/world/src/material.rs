//! Extensions of `StandardMaterial` for the ground and the fulgurite.

use bevy::math::{UVec4, Vec2, Vec4};
use bevy::pbr::{ExtendedMaterial, MaterialExtension};
use bevy::prelude::*;
use bevy::render::render_resource::{AsBindGroup, ShaderType};
use bevy::shader::ShaderRef;

pub type SandMaterial = ExtendedMaterial<StandardMaterial, Sand>;
pub type GlassMaterial = ExtendedMaterial<StandardMaterial, Glass>;

#[derive(Clone, Copy, Default, ShaderType, Reflect, Debug)]
pub struct MapInfo {
    pub size: Vec2,
    pub pad: Vec2,
}

/// Craters the ground can show; older ones are forgotten.
pub const CRATERS: usize = 16;

#[derive(Clone, Copy, Default, ShaderType, Reflect, Debug)]
pub struct Craters {
    /// x, z, core radius, and when on the shaders' clock it will be cold.
    pub list: [Vec4; CRATERS],
    /// x: how many of them, y: seconds one takes to cool.
    pub count: UVec4,
}

#[derive(Asset, TypePath, AsBindGroup, Clone, Debug)]
pub struct Sand {
    #[uniform(106)]
    pub craters: Craters,
    #[uniform(100)]
    pub map: MapInfo,
    #[texture(101)]
    #[sampler(102)]
    pub detail: Handle<Image>,
    #[texture(103)]
    pub ripples: Handle<Image>,
    #[texture(104)]
    #[sampler(105)]
    pub data: Handle<Image>,
}

impl MaterialExtension for Sand {
    fn fragment_shader() -> ShaderRef {
        "shaders/world/terrain.wesl".into()
    }
}

#[derive(Asset, TypePath, AsBindGroup, Clone, Debug)]
pub struct Glass {
    #[uniform(100)]
    pub map: MapInfo,
    #[texture(101)]
    #[sampler(102)]
    pub detail: Handle<Image>,
    #[texture(104)]
    #[sampler(105)]
    pub data: Handle<Image>,
}

impl MaterialExtension for Glass {
    fn fragment_shader() -> ShaderRef {
        "shaders/world/glass.wesl".into()
    }
}
