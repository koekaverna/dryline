//! One instanced, premultiplied-blend draw per 3D view. No compute, so it runs
//! the same in browser WebGPU.

use bevy::core_pipeline::core_3d::{CORE_3D_DEPTH_FORMAT, Transparent3d, TransparentSortingInfo3d};
use bevy::ecs::system::{SystemParamItem, lifetimeless::*};
use bevy::prelude::*;
use bevy::mesh::VertexBufferLayout;
use bevy::render::{
    Extract, ExtractSchedule, Render, RenderApp, RenderStartup, RenderSystems,
    render_phase::{
        AddRenderCommand, DrawFunctions, PhaseItem, PhaseItemExtraIndex, RenderCommand,
        RenderCommandResult, SetItemPipeline, TrackedRenderPass, ViewSortedRenderPhases,
    },
    render_resource::{binding_types::uniform_buffer, *},
    renderer::{RenderDevice, RenderQueue},
    sync_world::MainEntity,
    view::{ExtractedView, Msaa, ViewUniform, ViewUniformOffset, ViewUniforms},
};
use bevy::shader::Shader;

use super::{CAPACITY, Instance};

const SHADER: &str = include_str!("../../../../assets/shaders/fx/particles.wesl");

/// Everything to draw this frame, decals first.
#[derive(Resource, Default)]
pub struct FrameInstances(pub Vec<Instance>);

#[derive(Resource, Clone, Copy, ShaderType)]
pub struct SunLight {
    pub direction: Vec4,
    pub light: Vec4,
    pub ambient: Vec4,
}

impl Default for SunLight {
    fn default() -> Self {
        Self {
            direction: Vec3::new(0.6, 0.5, 0.3).normalize().extend(0.0),
            light: Vec4::new(1.0, 0.85, 0.65, 0.0),
            ambient: Vec4::new(0.45, 0.36, 0.34, 0.0),
        }
    }
}

pub struct ParticleRenderPlugin;

impl Plugin for ParticleRenderPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<FrameInstances>().init_resource::<SunLight>();
        let Some(mut shaders) = app.world_mut().get_resource_mut::<Assets<Shader>>() else { return };
        let shader = shaders.add(Shader::from_wesl(SHADER, "fx/particles.wesl"));
        let Some(render_app) = app.get_sub_app_mut(RenderApp) else { return };
        render_app
            .insert_resource(ParticleShader(shader))
            .init_resource::<Gpu>()
            .add_render_command::<Transparent3d, DrawParticles>()
            .add_systems(RenderStartup, init_pipeline)
            .add_systems(ExtractSchedule, extract)
            .add_systems(
                Render,
                (
                    upload.in_set(RenderSystems::PrepareResources),
                    bind.in_set(RenderSystems::PrepareBindGroups),
                    queue.in_set(RenderSystems::QueueMeshes),
                ),
            );
    }
}

#[derive(Resource)]
struct ParticleShader(Handle<Shader>);

#[derive(Resource)]
struct Pipeline {
    layout: BindGroupLayoutDescriptor,
    shader: Handle<Shader>,
}

#[derive(Resource)]
struct Gpu {
    instances: RawBufferVec<Instance>,
    sun: UniformBuffer<SunLight>,
    bind_group: Option<BindGroup>,
    /// Stands in as the phase item's entity.
    anchor: Option<Entity>,
}

impl Default for Gpu {
    fn default() -> Self {
        Self {
            instances: RawBufferVec::new(BufferUsages::VERTEX),
            sun: default(),
            bind_group: None,
            anchor: None,
        }
    }
}

fn init_pipeline(mut commands: Commands, shader: Res<ParticleShader>, mut gpu: ResMut<Gpu>) {
    let layout = BindGroupLayoutDescriptor::new(
        "fx particles",
        &BindGroupLayoutEntries::sequential(
            ShaderStages::VERTEX_FRAGMENT,
            (uniform_buffer::<ViewUniform>(true), uniform_buffer::<SunLight>(false)),
        ),
    );
    commands.insert_resource(Pipeline { layout, shader: shader.0.clone() });
    gpu.anchor = Some(commands.spawn_empty().id());
}

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
struct Key {
    samples: u32,
    format: TextureFormat,
}

impl SpecializedRenderPipeline for Pipeline {
    type Key = Key;

    fn specialize(&self, key: Key) -> RenderPipelineDescriptor {
        let attributes = (0..4)
            .map(|i| VertexAttribute {
                format: VertexFormat::Float32x4,
                offset: u64::from(i) * 16,
                shader_location: i,
            })
            .collect();
        RenderPipelineDescriptor {
            label: Some("fx particles".into()),
            layout: vec![self.layout.clone()],
            vertex: VertexState {
                shader: self.shader.clone(),
                buffers: vec![VertexBufferLayout {
                    array_stride: size_of::<Instance>() as u64,
                    step_mode: VertexStepMode::Instance,
                    attributes,
                }],
                ..default()
            },
            fragment: Some(FragmentState {
                shader: self.shader.clone(),
                targets: vec![Some(ColorTargetState {
                    format: key.format,
                    blend: Some(BlendState::PREMULTIPLIED_ALPHA_BLENDING),
                    write_mask: ColorWrites::ALL,
                })],
                ..default()
            }),
            depth_stencil: Some(DepthStencilState {
                format: CORE_3D_DEPTH_FORMAT,
                depth_write_enabled: Some(false),
                depth_compare: Some(CompareFunction::GreaterEqual),
                stencil: default(),
                bias: default(),
            }),
            multisample: MultisampleState { count: key.samples, ..default() },
            ..default()
        }
    }
}

fn extract(
    mut commands: Commands,
    frame: Extract<Res<FrameInstances>>,
    sun: Extract<Res<SunLight>>,
    mut gpu: ResMut<Gpu>,
) {
    let values = gpu.instances.values_mut();
    values.clear();
    values.extend_from_slice(&frame.0[..frame.0.len().min(CAPACITY + 2000)]);
    commands.insert_resource(**sun);
}

fn upload(
    mut gpu: ResMut<Gpu>,
    sun: Res<SunLight>,
    device: Res<RenderDevice>,
    queue: Res<RenderQueue>,
) {
    let Gpu { instances, sun: uniform, .. } = &mut *gpu;
    instances.write_buffer(&device, &queue);
    uniform.set(*sun);
    uniform.write_buffer(&device, &queue);
}

fn bind(
    mut gpu: ResMut<Gpu>,
    pipeline: Res<Pipeline>,
    cache: Res<PipelineCache>,
    views: Res<ViewUniforms>,
    device: Res<RenderDevice>,
) {
    let (Some(view), Some(sun)) = (views.uniforms.binding(), gpu.sun.binding()) else { return };
    let group = device.create_bind_group(
        "fx particles",
        &cache.get_bind_group_layout(&pipeline.layout),
        &BindGroupEntries::sequential((view, sun)),
    );
    gpu.bind_group = Some(group);
}

fn queue(
    functions: Res<DrawFunctions<Transparent3d>>,
    pipeline: Res<Pipeline>,
    mut specialized: Local<SpecializedRenderPipelines<Pipeline>>,
    cache: Res<PipelineCache>,
    gpu: Res<Gpu>,
    mut phases: ResMut<ViewSortedRenderPhases<Transparent3d>>,
    views: Query<(&ExtractedView, &Msaa)>,
) {
    let Some(anchor) = gpu.anchor else { return };
    if gpu.instances.is_empty() {
        return;
    }
    let draw_function = functions.read().id::<DrawParticles>();
    for (view, msaa) in &views {
        let Some(phase) = phases.get_mut(&view.retained_view_entity) else { continue };
        let key = Key { samples: msaa.samples(), format: view.target_format };
        let id = specialized.specialize(&cache, &pipeline, key);
        // Sorted by a point just ahead of the eye: drawn after other transparents.
        let eye = view.world_from_view.translation() + *view.world_from_view.forward();
        phase.add_transient(Transparent3d {
            sorting_info: TransparentSortingInfo3d::Sorted { mesh_center: eye, depth_bias: 0.0 },
            entity: (anchor, MainEntity::from(anchor)),
            pipeline: id,
            draw_function,
            distance: 0.0,
            batch_range: 0..1,
            extra_index: PhaseItemExtraIndex::None,
            indexed: false,
        });
    }
}

type DrawParticles = (SetItemPipeline, DrawInstances);

struct DrawInstances;

impl<P: PhaseItem> RenderCommand<P> for DrawInstances {
    type Param = SRes<Gpu>;
    type ViewQuery = Read<ViewUniformOffset>;
    type ItemQuery = ();

    fn render<'w>(
        _: &P,
        offset: &'w ViewUniformOffset,
        _: Option<()>,
        gpu: SystemParamItem<'w, '_, Self::Param>,
        pass: &mut TrackedRenderPass<'w>,
    ) -> RenderCommandResult {
        let gpu = gpu.into_inner();
        let (Some(group), Some(buffer)) = (&gpu.bind_group, gpu.instances.buffer()) else {
            return RenderCommandResult::Skip;
        };
        pass.set_bind_group(0, group, &[offset.offset]);
        pass.set_vertex_buffer(0, buffer.slice(..));
        pass.draw(0..6, 0..gpu.instances.len() as u32);
        RenderCommandResult::Success
    }
}
