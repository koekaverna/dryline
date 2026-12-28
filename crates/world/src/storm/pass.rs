//! The two render passes of the storm: a half resolution march through the dust
//! and a full resolution composite over the scene. Both run before bloom.

use bevy::core_pipeline::{Core3d, Core3dSystems, FullscreenShader};
use bevy::core_pipeline::prepass::ViewPrepassTextures;
use bevy::prelude::*;
use bevy::render::extract_component::{
    ComponentUniforms, DynamicUniformIndex, ExtractComponentPlugin, UniformComponentPlugin,
};
use bevy::render::render_asset::RenderAssets;
use bevy::render::render_resource::binding_types::{
    sampler, texture_2d, texture_3d, texture_depth_2d, uniform_buffer,
};
use bevy::render::render_resource::*;
use bevy::render::renderer::{RenderContext, RenderDevice, ViewQuery};
use bevy::render::texture::{CachedTexture, GpuImage, TextureCache};
use bevy::render::view::{ViewTarget, ViewUniform, ViewUniformOffset, ViewUniforms};
use bevy::render::diagnostic::RecordDiagnostics;
use bevy::render::{Render, RenderApp, RenderStartup, RenderSystems};

use super::{StormFx, StormTextures};

const FORMAT: TextureFormat = TextureFormat::Rgba16Float;

/// The storm's two passes; the sun's come after them.
#[derive(SystemSet, Debug, Clone, PartialEq, Eq, Hash)]
pub struct DrawStorm;

pub struct StormPassPlugin;

impl Plugin for StormPassPlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins((
            ExtractComponentPlugin::<StormFx>::default(),
            UniformComponentPlugin::<StormFx>::default(),
            ExtractComponentPlugin::<StormTextures>::default(),
        ));
        let Some(render_app) = app.get_sub_app_mut(RenderApp) else { return };
        render_app
            .add_systems(RenderStartup, init)
            .add_systems(Render, prepare.in_set(RenderSystems::PrepareResources))
            // After the main pass, before bloom picks up the bolts and glass.
            .add_systems(Core3d, draw.in_set(DrawStorm).in_set(Core3dSystems::EarlyPostProcess));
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
struct HalfTarget(CachedTexture);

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
            uniform_buffer::<StormFx>(true),
            texture_3d(TextureSampleType::Float { filterable: true }),
            sampler(SamplerBindingType::Filtering),
            texture_depth_2d(),
        )
    };
    let march_layout = BindGroupLayoutDescriptor::new(
        "storm_march",
        &BindGroupLayoutEntries::sequential(ShaderStages::FRAGMENT, shared()),
    );
    let (a, b, c, d, e) = shared();
    let composite_layout = BindGroupLayoutDescriptor::new(
        "storm_composite",
        &BindGroupLayoutEntries::sequential(
            ShaderStages::FRAGMENT,
            (a, b, c, d, e, float(), float(), float(), sampler(SamplerBindingType::Filtering)),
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
    let march = pipeline("storm_march", "shaders/world/storm_march.wesl", &march_layout);
    let composite = pipeline("storm_composite", "shaders/world/storm_composite.wesl", &composite_layout);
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
    views: Query<(Entity, &ViewTarget, &StormFx)>,
) {
    for (entity, target, fx) in &views {
        if !fx.active() {
            commands.entity(entity).remove::<HalfTarget>();
            continue;
        }
        let full = target.main_texture().size();
        let half = textures.get(
            &device,
            TextureDescriptor {
                label: Some("storm_half"),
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
        commands.entity(entity).insert(HalfTarget(half));
    }
}

fn draw(
    view: ViewQuery<(
        &ViewTarget,
        &ViewPrepassTextures,
        &ViewUniformOffset,
        &StormFx,
        &DynamicUniformIndex<StormFx>,
        &StormTextures,
        &HalfTarget,
    )>,
    pipelines: Res<Pipelines>,
    cache: Res<PipelineCache>,
    view_uniforms: Res<ViewUniforms>,
    storm_uniforms: Res<ComponentUniforms<StormFx>>,
    images: Res<RenderAssets<GpuImage>>,
    mut ctx: RenderContext,
) {
    let (target, prepass, view_offset, fx, fx_index, textures, half) = view.into_inner();
    // `HalfTarget` may linger for a frame after the storm is gone.
    if !fx.active() || target.main_texture_format() != FORMAT {
        return;
    }
    let (Some(march), Some(composite), Some(depth), Some(view_binding), Some(storm_binding), Some(noise), Some(data)) = (
        cache.get_render_pipeline(pipelines.march),
        cache.get_render_pipeline(pipelines.composite),
        prepass.depth.as_ref(),
        view_uniforms.uniforms.binding(),
        storm_uniforms.uniforms().binding(),
        images.get(&textures.noise),
        images.get(&textures.data),
    ) else {
        return;
    };
    let depth = &depth.texture.default_view;
    let offsets = [view_offset.offset, fx_index.index()];

    let march_group = ctx.render_device().create_bind_group(
        "storm_march",
        &cache.get_bind_group_layout(&pipelines.march_layout),
        &BindGroupEntries::sequential((
            view_binding.clone(),
            storm_binding.clone(),
            &noise.texture_view,
            &pipelines.tiling,
            depth,
        )),
    );
    let diagnostics = ctx.diagnostic_recorder();
    let diagnostics = diagnostics.as_deref();
    let span = diagnostics.time_span(ctx.command_encoder(), "storm_march");
    pass(&mut ctx, "storm_march", &half.0.default_view, march, &march_group, &offsets);
    span.end(ctx.command_encoder());

    let write = target.post_process_write();
    let composite_group = ctx.render_device().create_bind_group(
        "storm_composite",
        &cache.get_bind_group_layout(&pipelines.composite_layout),
        &BindGroupEntries::sequential((
            view_binding,
            storm_binding,
            &noise.texture_view,
            &pipelines.tiling,
            depth,
            write.source,
            &half.0.default_view,
            &data.texture_view,
            &pipelines.clamped,
        )),
    );
    let span = diagnostics.time_span(ctx.command_encoder(), "storm_composite");
    pass(&mut ctx, "storm_composite", write.destination, composite, &composite_group, &offsets);
    span.end(ctx.command_encoder());
}

pub fn pass(
    ctx: &mut RenderContext,
    label: &'static str,
    target: &TextureView,
    pipeline: &RenderPipeline,
    group: &BindGroup,
    offsets: &[u32],
) {
    let mut pass = ctx.command_encoder().begin_render_pass(&RenderPassDescriptor {
        label: Some(label),
        color_attachments: &[Some(RenderPassColorAttachment {
            view: target,
            depth_slice: None,
            resolve_target: None,
            ops: Operations::default(),
        })],
        depth_stencil_attachment: None,
        timestamp_writes: None,
        occlusion_query_set: None,
        multiview_mask: None,
    });
    pass.set_pipeline(pipeline);
    pass.set_bind_group(0, group, offsets);
    pass.draw(0..3, 0..1);
}
