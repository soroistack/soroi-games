//! A pass over the finished picture for the weather: what a wet road mirrors, the fog, and the drops on the lens. It
//! needs only the depth, so nothing is drawn a second time. Only cameras with a `Mist` have it.

use bevy::asset::uuid_handle;
use bevy::core_pipeline::tonemapping::tonemapping;
use bevy::core_pipeline::{Core3d, Core3dSystems, FullscreenShader};
use bevy::post_process::bloom::bloom;
use bevy::prelude::*;
use bevy::render::camera::ExtractedCamera;
use bevy::render::diagnostic::RecordDiagnostics;
use bevy::render::extract_component::{ComponentUniforms, DynamicUniformIndex, ExtractComponentPlugin, UniformComponentPlugin};
use bevy::render::extract_resource::{ExtractResource, ExtractResourcePlugin};
use bevy::render::render_asset::RenderAssets;
use bevy::render::render_resource::binding_types::{sampler, texture_2d, texture_2d_array, uniform_buffer};
use bevy::render::render_resource::{
    BindGroupEntries, BindGroupLayoutDescriptor, BindGroupLayoutEntries, CachedRenderPipelineId, ColorTargetState, ColorWrites, FilterMode,
    FragmentState, Operations, PipelineCache, RenderPassColorAttachment, RenderPassDescriptor, RenderPipelineDescriptor, Sampler,
    SamplerBindingType, SamplerDescriptor, ShaderStages, SpecializedRenderPipeline, SpecializedRenderPipelines, TextureFormat, TextureSampleType,
};
use bevy::render::renderer::{RenderContext, RenderDevice, ViewQuery};
use bevy::render::texture::GpuImage;
use bevy::render::view::{ExtractedView, ViewDepthStencilTexture, ViewTarget, ViewUniform, ViewUniformOffset, ViewUniforms};
use bevy::render::{Render, RenderApp, RenderStartup, RenderSystems};

use crate::lens;
use crate::sky::add_shader;
use crate::weather::Mist;

const SHADER: Handle<Shader> = uuid_handle!("3c1d7f0e-94ab-4d2c-8a55-61f0b8e2c7d9");

pub struct MistPlugin;

/// The sky the wet road mirrors, and the pattern the fog is made of.
#[derive(Resource, Clone, Default, ExtractResource)]
#[extract_app(RenderApp)]
pub struct Around {
    pub air: Handle<Image>,
    pub detail: Handle<Image>,
}

impl Plugin for MistPlugin {
    fn build(&self, app: &mut App) {
        add_shader(app, &SHADER, include_str!("mist.wesl"), "tenths/mist.wesl");
        app.init_resource::<Around>()
            .add_plugins((ExtractComponentPlugin::<Mist>::default(), UniformComponentPlugin::<Mist>::default(), ExtractResourcePlugin::<Around>::default()));
        let Some(render) = app.get_sub_app_mut(RenderApp) else { return };
        render
            .init_resource::<SpecializedRenderPipelines<Pipeline>>()
            .add_systems(RenderStartup, set_up)
            .add_systems(Render, prepare.in_set(RenderSystems::Prepare))
            .add_systems(Core3d, pass.in_set(Core3dSystems::PostProcess).before(lens::pass).before(bloom).before(tonemapping));
    }
}

#[derive(Resource)]
struct Pipeline {
    /// For a depth with one sample, and with several.
    layouts: [BindGroupLayoutDescriptor; 2],
    sampler: Sampler,
    still: Sampler,
    whole: FullscreenShader,
}

#[derive(Component)]
struct PipelineId(CachedRenderPipelineId);

fn set_up(mut commands: Commands, device: Res<RenderDevice>, whole: Res<FullscreenShader>) {
    let picture = TextureSampleType::Float { filterable: true };    commands.insert_resource(Pipeline {
        layouts: lens::depths().map(|depth| {
            BindGroupLayoutDescriptor::new(
                "mist",
                &BindGroupLayoutEntries::sequential(
                    ShaderStages::FRAGMENT,
                    (
                        texture_2d(picture),
                        sampler(SamplerBindingType::Filtering),
                        depth,
                        uniform_buffer::<Mist>(true),
                        uniform_buffer::<ViewUniform>(true),
                        texture_2d(picture),
                        sampler(SamplerBindingType::Filtering),
                        texture_2d_array(picture),
                        sampler(SamplerBindingType::Filtering),
                        sampler(SamplerBindingType::NonFiltering),
                    ),
                ),
            )
        }),
        sampler: device.create_sampler(&SamplerDescriptor { mag_filter: FilterMode::Linear, min_filter: FilterMode::Linear, ..default() }),
        still: device.create_sampler(&SamplerDescriptor::default()),
        whole: whole.clone(),
    });
}

impl SpecializedRenderPipeline for Pipeline {
    type Key = (TextureFormat, bool);

    fn specialize(&self, (format, many): Self::Key) -> RenderPipelineDescriptor {
        RenderPipelineDescriptor {
            label: Some("mist".into()),
            layout: vec![self.layouts[many as usize].clone()],
            vertex: self.whole.to_vertex_state(),
            fragment: Some(FragmentState {
                shader: SHADER,
                shader_defs: if many { vec!["MULTISAMPLED".into()] } else { Vec::new() },
                targets: vec![Some(ColorTargetState { format, blend: None, write_mask: ColorWrites::ALL })],
                ..default()
            }),
            ..default()
        }
    }
}

fn prepare(
    mut commands: Commands,
    cache: Res<PipelineCache>,
    pipeline: Res<Pipeline>,
    mut pipelines: ResMut<SpecializedRenderPipelines<Pipeline>>,
    views: Query<(Entity, &ExtractedView, &Msaa), With<Mist>>,
) {
    for (e, view, msaa) in &views {
        commands.entity(e).insert(PipelineId(pipelines.specialize(&cache, &pipeline, (view.target_format, msaa.samples() > 1))));
    }
}

fn pass(
    view: ViewQuery<(&ViewTarget, &ViewDepthStencilTexture, &PipelineId, &DynamicUniformIndex<Mist>, &ViewUniformOffset, &ExtractedCamera, &Msaa), With<Mist>>,
    pipeline: Res<Pipeline>,
    cache: Res<PipelineCache>,
    (uniforms, views): (Res<ComponentUniforms<Mist>>, Res<ViewUniforms>),
    (around, images): (Res<Around>, Res<RenderAssets<GpuImage>>),
    mut ctx: RenderContext,
) {
    let (target, depth, id, index, offset, camera, msaa) = view.into_inner();
    let (Some(ready), Some(uniforms), Some(views), Some(depth), Some(air), Some(detail)) = (
        cache.get_render_pipeline(id.0),
        uniforms.uniforms().binding(),
        views.uniforms.binding(),
        depth.attachment.depth_stencil_views().depth_only_view(),
        images.get(&around.air),
        images.get(&around.detail),
    ) else {
        return;
    };
    let diagnostics = ctx.diagnostic_recorder();
    let diagnostics = diagnostics.as_deref();
    let post = target.post_process_write();
    let group = ctx.render_device().create_bind_group(
        "mist",
        &cache.get_bind_group_layout(&pipeline.layouts[(msaa.samples() > 1) as usize]),
        &BindGroupEntries::sequential((
            post.source,
            &pipeline.sampler,
            depth,
            uniforms,
            views,
            &air.texture_view,
            &air.sampler,
            &detail.texture_view,
            &detail.sampler,
            &pipeline.still,
        )),
    );
    let mut render = ctx.command_encoder().begin_render_pass(&RenderPassDescriptor {
        label: Some("mist"),
        color_attachments: &[Some(RenderPassColorAttachment { view: post.destination, depth_slice: None, resolve_target: None, ops: Operations::default() })],
        ..default()
    });
    let span = diagnostics.pass_span(&mut render, "mist");
    if let Some(port) = &camera.viewport {
        let (at, size) = (port.physical_position, port.physical_size);
        render.set_viewport(at.x as f32, at.y as f32, size.x as f32, size.y as f32, 0.0, 1.0);
    }
    render.set_pipeline(ready);
    render.set_bind_group(0, &group, &[index.index(), offset.offset]);
    render.draw(0..3, 0..1);
    span.end(&mut render);
}
