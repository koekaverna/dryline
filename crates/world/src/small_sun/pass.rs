//! Two passes, run only while there is a sun or its aftermath in the air: the
//! clouds marched at half resolution, then ground marks, clouds, the star and
//! the flash over the scene. After the storm, before bloom.

use bevy::core_pipeline::prepass::ViewPrepassTextures;
use bevy::core_pipeline::{Core3d, Core3dSystems, FullscreenShader};
use bevy::prelude::*;
use bevy::render::diagnostic::RecordDiagnostics;
use bevy::render::extract_component::{
    ComponentUniforms, DynamicUniformIndex, ExtractComponentPlugin, UniformComponentPlugin,
};
use bevy::render::render_asset::RenderAssets;
use bevy::render::render_resource::binding_types::{sampler, texture_2d, texture_3d, texture_depth_2d, uniform_buffer};
use bevy::render::render_resource::*;
use bevy::render::renderer::{RenderContext, RenderDevice, ViewQuery};
use bevy::render::texture::{CachedTexture, GpuImage, TextureCache};
use bevy::render::view::{ViewTarget, ViewUniform, ViewUniformOffset, ViewUniforms};
use bevy::render::{Render, RenderApp, RenderStartup, RenderSystems};

use super::SunFx;
use crate::storm::{DrawStorm, StormNoise, fullscreen_pass};

const FORMAT: TextureFormat = TextureFormat::Rgba16Float;

pub struct SunPassPlugin;

impl Plugin for SunPassPlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins((ExtractComponentPlugin::<SunFx>::default(), UniformComponentPlugin::<SunFx>::default()));
        let Some(render_app) = app.get_sub_app_mut(RenderApp) else { return };
        render_app
            .add_systems(RenderStartup, init)
            .add_systems(ExtractSchedule, extract_noise)
            .add_systems(Render, prepare.in_set(RenderSystems::PrepareResources))
            .add_systems(Core3d, draw.in_set(Core3dSystems::EarlyPostProcess).after(DrawStorm));
    }
}

#[derive(Resource)]
struct Noise(Handle<Image>);

fn extract_noise(mut commands: Commands, noise: bevy::render::Extract<Option<Res<StormNoise>>>, have: Option<Res<Noise>>) {
    if have.is_none()
        && let Some(noise) = noise.as_ref()
    {
        commands.insert_resource(Noise(noise.0.clone()));
    }
}

#[derive(Resource)]
struct Pipelines {
    march_layout: BindGroupLayoutDescriptor,
    composite_layout: BindGroupLayoutDescriptor,
    march: CachedRenderPipelineId,
    composite: CachedRenderPipelineId,
    tiling: Sampler,
    clamped: Sampler,
}

#[derive(Component)]
struct CloudTarget(CachedTexture);

fn init(
    mut commands: Commands,
    device: Res<RenderDevice>,
    assets: Res<AssetServer>,
    fullscreen: Res<FullscreenShader>,
    cache: Res<PipelineCache>,
) {
    let float = || texture_2d(TextureSampleType::Float { filterable: true });
    let shared = || {
        (
            uniform_buffer::<ViewUniform>(true),
            uniform_buffer::<SunFx>(true),
            texture_3d(TextureSampleType::Float { filterable: true }),
            sampler(SamplerBindingType::Filtering),
            texture_depth_2d(),
        )
    };
    let march_layout = BindGroupLayoutDescriptor::new(
        "sun_cloud",
        &BindGroupLayoutEntries::sequential(ShaderStages::FRAGMENT, shared()),
    );
    let (a, b, c, d, e) = shared();
    let composite_layout = BindGroupLayoutDescriptor::new(
        "sun_composite",
        &BindGroupLayoutEntries::sequential(
            ShaderStages::FRAGMENT,
            (a, b, c, d, e, float(), float(), sampler(SamplerBindingType::Filtering)),
        ),
    );
    let pipeline = |label: &'static str, shader: &'static str, layout: &BindGroupLayoutDescriptor| {
        cache.queue_render_pipeline(RenderPipelineDescriptor {
            label: Some(label.into()),
            layout: vec![layout.clone()],
            vertex: fullscreen.to_vertex_state(),
            fragment: Some(FragmentState {
                shader: assets.load(shader),
                targets: vec![Some(ColorTargetState { format: FORMAT, blend: None, write_mask: ColorWrites::ALL })],
                ..default()
            }),
            ..default()
        })
    };
    let march = pipeline("sun_cloud", "shaders/world/sun_cloud.wesl", &march_layout);
    let composite = pipeline("sun_composite", "shaders/world/sun_composite.wesl", &composite_layout);
    let linear = |mode| {
        device.create_sampler(&SamplerDescriptor {
            address_mode_u: mode,
            address_mode_v: mode,
            address_mode_w: mode,
            mag_filter: FilterMode::Linear,
            min_filter: FilterMode::Linear,
            ..default()
        })
    };
    commands.insert_resource(Pipelines {
        march_layout,
        composite_layout,
        march,
        composite,
        tiling: linear(AddressMode::Repeat),
        clamped: linear(AddressMode::ClampToEdge),
    });
}

fn prepare(
    mut commands: Commands,
    device: Res<RenderDevice>,
    mut textures: ResMut<TextureCache>,
    views: Query<(Entity, &ViewTarget, &SunFx)>,
) {
    for (entity, target, fx) in &views {
        if !fx.active() {
            commands.entity(entity).remove::<CloudTarget>();
            continue;
        }
        let full = target.main_texture().size();
        let half = textures.get(
            &device,
            TextureDescriptor {
                label: Some("sun_cloud"),
                size: Extent3d {
                    width: full.width.div_ceil(2),
                    height: full.height.div_ceil(2),
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count: 1,
                dimension: TextureDimension::D2,
                format: FORMAT,
                usage: TextureUsages::RENDER_ATTACHMENT | TextureUsages::TEXTURE_BINDING,
                view_formats: &[],
            },
        );
        commands.entity(entity).insert(CloudTarget(half));
    }
}

fn draw(
    view: ViewQuery<(
        &ViewTarget,
        &ViewPrepassTextures,
        &ViewUniformOffset,
        &SunFx,
        &DynamicUniformIndex<SunFx>,
        &CloudTarget,
    )>,
    pipelines: Res<Pipelines>,
    cache: Res<PipelineCache>,
    view_uniforms: Res<ViewUniforms>,
    sun_uniforms: Res<ComponentUniforms<SunFx>>,
    noise: Option<Res<Noise>>,
    images: Res<RenderAssets<GpuImage>>,
    mut ctx: RenderContext,
) {
    let (target, prepass, view_offset, fx, fx_index, half) = view.into_inner();
    // `CloudTarget` may linger for a frame after the last sun.
    if !fx.active() || target.main_texture_format() != FORMAT {
        return;
    }
    let (Some(march), Some(composite), Some(depth), Some(view_binding), Some(sun_binding), Some(noise)) = (
        cache.get_render_pipeline(pipelines.march),
        cache.get_render_pipeline(pipelines.composite),
        prepass.depth.as_ref(),
        view_uniforms.uniforms.binding(),
        sun_uniforms.uniforms().binding(),
        noise.and_then(|n| images.get(&n.0)),
    ) else {
        return;
    };
    let depth = &depth.texture.default_view;
    let offsets = [view_offset.offset, fx_index.index()];
    let diagnostics = ctx.diagnostic_recorder();
    let diagnostics = diagnostics.as_deref();

    let march_group = ctx.render_device().create_bind_group(
        "sun_cloud",
        &cache.get_bind_group_layout(&pipelines.march_layout),
        &BindGroupEntries::sequential((
            view_binding.clone(),
            sun_binding.clone(),
            &noise.texture_view,
            &pipelines.tiling,
            depth,
        )),
    );
    let span = diagnostics.time_span(ctx.command_encoder(), "sun_cloud");
    fullscreen_pass(&mut ctx, "sun_cloud", &half.0.default_view, march, &march_group, &offsets);
    span.end(ctx.command_encoder());

    let write = target.post_process_write();
    let composite_group = ctx.render_device().create_bind_group(
        "sun_composite",
        &cache.get_bind_group_layout(&pipelines.composite_layout),
        &BindGroupEntries::sequential((
            view_binding,
            sun_binding,
            &noise.texture_view,
            &pipelines.tiling,
            depth,
            write.source,
            &half.0.default_view,
            &pipelines.clamped,
        )),
    );
    let span = diagnostics.time_span(ctx.command_encoder(), "sun_composite");
    fullscreen_pass(&mut ctx, "sun_composite", write.destination, composite, &composite_group, &offsets);
    span.end(ctx.command_encoder());
}
