//! Sun, sky dome and the colours they share with the haze.

use bevy::light::{CascadeShadowConfigBuilder, DirectionalLightShadowMap, NotShadowCaster};
use bevy::mesh::MeshVertexBufferLayoutRef;
use bevy::pbr::{Material, MaterialPipeline, MaterialPipelineKey};
use bevy::prelude::*;
use bevy::render::render_resource::{
    AsBindGroup, RenderPipelineDescriptor, ShaderType, SpecializedMeshPipelineError,
};
use bevy::shader::ShaderRef;
use dryline_view::{MainCamera, Quality};

/// Direction towards the sun: low in the north-west.
pub const SUN: Vec3 = Vec3::new(-0.76, 0.37, -0.42);
pub const HAZE: LinearRgba = LinearRgba::rgb(0.50, 0.265, 0.19);
/// Extra light in the haze towards the sun, and its tightness.
pub const GLOW: LinearRgba = LinearRgba::rgb(0.55, 0.27, 0.08);
pub const GLOW_POWER: f32 = 8.0;
pub const FOG_DENSITY: f32 = 0.0042;
pub const SUN_COLOR: Color = Color::srgb(1.0, 0.82, 0.60);
pub const SUN_LUX: f32 = 13_000.0;
/// Brightness of the sky and ground bounce.
pub const AMBIENT: f32 = 1100.0;

#[derive(Component)]
pub struct Sun;

#[derive(Clone, Copy, ShaderType, Debug)]
pub struct SkyColors {
    sun: Vec4,
    haze: Vec4,
    glow: Vec4,
    /// xy: where the storm lies, z: how strong it is, w: how near.
    weather: Vec4,
}

#[derive(Asset, TypePath, AsBindGroup, Clone, Debug)]
pub struct SkyMaterial {
    #[uniform(0)]
    pub colors: SkyColors,
    #[texture(1)]
    #[sampler(2)]
    pub detail: Handle<Image>,
}

impl SkyMaterial {
    pub fn new(detail: Handle<Image>) -> Self {
        let haze = HAZE.to_vec4();
        let colors = SkyColors { sun: SUN.normalize().extend(0.0), haze, glow: GLOW.to_vec3().extend(GLOW_POWER), weather: Vec4::new(-1.0, 0.0, 0.0, 0.0) };
        Self { colors, detail }
    }

    pub fn set_weather(&mut self, toward: Vec2, strength: f32, near: f32) {
        self.colors.weather = Vec4::new(toward.x, toward.y, strength, near);
    }
}

impl Material for SkyMaterial {
    fn fragment_shader() -> ShaderRef {
        "shaders/world/sky.wesl".into()
    }

    fn enable_prepass() -> bool {
        false
    }

    fn enable_shadows() -> bool {
        false
    }

    fn specialize(
        _: &MaterialPipeline,
        descriptor: &mut RenderPipelineDescriptor,
        _: &MeshVertexBufferLayoutRef,
        _: MaterialPipelineKey<Self>,
    ) -> Result<(), SpecializedMeshPipelineError> {
        // Seen from inside.
        descriptor.primitive.cull_mode = None;
        Ok(())
    }
}

#[derive(Component)]
pub struct SkyDome;

pub fn spawn(
    commands: &mut Commands,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<SkyMaterial>,
    detail: Handle<Image>,
    quality: Quality,
) {
    commands.spawn((
        SkyDome,
        Mesh3d(meshes.add(Sphere::new(850.0).mesh().uv(48, 24))),
        MeshMaterial3d(materials.add(SkyMaterial::new(detail))),
        NotShadowCaster,
    ));

    let (cascades, reach, first, resolution) = match quality {
        Quality::High => (4, 140.0, 20.0, 4096),
        Quality::Medium => (3, 110.0, 24.0, 2048),
        Quality::Low => (2, 80.0, 30.0, 1024),
    };
    commands.insert_resource(DirectionalLightShadowMap { size: resolution });
    commands.spawn((
        Sun,
        DirectionalLight {
            color: SUN_COLOR,
            illuminance: SUN_LUX,
            shadow_maps_enabled: true,
            ..default()
        },
        CascadeShadowConfigBuilder {
            num_cascades: cascades,
            first_cascade_far_bound: first,
            maximum_distance: reach,
            ..default()
        }
        .build(),
        Transform::IDENTITY.looking_to(-SUN.normalize(), Vec3::Y),
    ));
}

pub fn follow_camera(
    camera: Query<&Transform, (With<MainCamera>, Without<SkyDome>)>,
    mut dome: Query<&mut Transform, With<SkyDome>>,
) {
    if let (Ok(camera), Ok(mut dome)) = (camera.single(), dome.single_mut()) {
        dome.translation = camera.translation;
    }
}
