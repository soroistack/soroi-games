//! The lens of a film camera: things smear as far as they move while the shutter is open, and only one distance is
//! sharp. One pass over the finished picture does both. It works out the way of every spot from its depth, so no thing in
//! the world has to be drawn a second time.

use bevy::asset::uuid_handle;
use bevy::core_pipeline::tonemapping::tonemapping;
use bevy::core_pipeline::{Core3d, Core3dSystems, FullscreenShader};
use bevy::post_process::bloom::bloom;
use bevy::camera::CameraProjection;
use bevy::prelude::*;
use bevy::render::diagnostic::RecordDiagnostics;
use bevy::render::extract_component::{ComponentUniforms, DynamicUniformIndex, ExtractComponent, ExtractComponentPlugin, UniformComponentPlugin};
use bevy::render::render_resource::binding_types::{sampler, texture_2d, texture_depth_2d, texture_depth_2d_multisampled, uniform_buffer};
use bevy::render::render_resource::{
    BindGroupEntries, BindGroupLayoutDescriptor, BindGroupLayoutEntries, BindGroupLayoutEntryBuilder, CachedRenderPipelineId, ColorTargetState, ColorWrites, FilterMode,
    FragmentState, Operations, PipelineCache, RenderPassColorAttachment, RenderPassDescriptor, RenderPipelineDescriptor, Sampler,
    SamplerBindingType, SamplerDescriptor, ShaderStages, ShaderType, SpecializedRenderPipeline, SpecializedRenderPipelines, TextureFormat,
    TextureSampleType, TextureUsages,
};
use bevy::render::renderer::{RenderContext, RenderDevice, ViewQuery};
use bevy::render::view::{ExtractedView, ViewDepthStencilTexture, ViewTarget};
use bevy::render::{Render, RenderApp, RenderStartup, RenderSystems};

use crate::camera::Eye;
use crate::controls::Page;
use crate::director::View;
use crate::game::{Screen, Seat, Seen};
use crate::pause::{Pause, stopped};
use crate::replay::underside;
use crate::settings::Settings;
use crate::sky::add_shader;

const SHADER: Handle<Shader> = uuid_handle!("a5b3f0c2-6d1e-4f7a-9c38-2e41b7d90c56");

pub struct LensPlugin;

impl Plugin for LensPlugin {
    fn build(&self, app: &mut App) {
        add_shader(app, &SHADER, include_str!("lens.wesl"), "tenths/lens.wesl");
        app.add_plugins((ExtractComponentPlugin::<Lens>::default(), UniformComponentPlugin::<Lens>::default()))
            .add_systems(PostUpdate, (readable_depth, race.run_if(not(in_state(Screen::Replay)))));
        let Some(render) = app.get_sub_app_mut(RenderApp) else { return };
        render
            .init_resource::<SpecializedRenderPipelines<Pipeline>>()
            .add_systems(RenderStartup, set_up)
            .add_systems(Render, prepare.in_set(RenderSystems::Prepare))
            .add_systems(Core3d, pass.in_set(Core3dSystems::PostProcess).before(bloom).before(tonemapping));
    }
}

#[derive(Component, Clone, Copy, Default, ShaderType, ExtractComponent)]
#[extract_app(RenderApp)]
pub struct Lens {
    /// From a spot of the picture to where it was when the shutter opened: the world, and the car.
    world_back: Mat4,
    car_back: Mat4,
    /// From a spot of the picture to the car's own space.
    to_car: Mat4,
    /// Metres to what is sharp, how much the rest blurs, the near plane, how far down the car reaches.
    focus: Vec4,
    /// Hot air: where it is in the picture, how wide and how much it bends the light.
    hot: Vec4,
    /// Seconds in x, metres to the hot air in y, how the underside of the car leans in z and w.
    time: Vec4,
}

impl Lens {
    pub fn new(view: &View, before: &View, car: Transform, car_before: Transform, projection: &Projection, low: Vec3, seconds: f32) -> Lens {
        let Projection::Perspective(film) = projection else { return default() };
        let clip = |v: &View| {
            PerspectiveProjection { fov: v.fov.to_radians(), ..film.clone() }.get_clip_from_view()
                * Transform::from_translation(v.eye).with_rotation(v.rot).to_matrix().inverse()
        };
        let world = clip(view).inverse();
        let (now, was) = (car.to_matrix(), car_before.to_matrix());
        let tele = 0.5 / (view.fov.to_radians() * 0.5).tan();
        // Behind the exhaust the air shivers.
        let pipes = car * Vec3::new(0.0, 0.12, 2.9);
        let to_pipes = pipes - view.eye;
        let there = clip(view).project_point3(pipes);
        let size = tele * 0.9 / to_pipes.length().max(1.0);
        let hot = Vec4::new(there.x * 0.5 + 0.5, 0.5 - there.y * 0.5, size, 0.0042 * size.min(0.4));
        Lens {
            world_back: clip(before) * world,
            car_back: clip(before) * was * now.inverse() * world,
            to_car: now.inverse() * world,
            focus: Vec4::new(view.focus.max(0.3), tele * tele * 0.0125 / view.focus.max(0.3) * view.open, film.near, low.x),
            hot,
            time: Vec4::new(seconds, to_pipes.dot(view.rot * Vec3::NEG_Z), low.y, low.z),
        }
    }
}

/// Seconds the shutter is open in a race.
const SHUTTER: f32 = 1.0 / 90.0;

/// The blur of fast things in a race, from where the camera and the car were a frame ago.
fn race(
    mut commands: Commands,
    time: Res<Time>,
    screen: Res<State<Screen>>,
    settings: Res<Settings>,
    pause: Option<Res<Pause>>,
    page: Option<Res<Page>>,
    seats: Query<(&Seat, &Seen)>,
    mut eyes: Query<(Entity, &Eye, &Transform, &Projection, Option<&mut Lens>)>,
    mut last: Local<Option<(View, Transform)>>,
) {
    let on = settings.graphics().blur == 1 && *screen.get() == Screen::Race && !stopped(pause, page) && time.delta_secs() > 0.0;
    let (true, Ok((seat, seen))) = (on, seats.single()) else {
        *last = None;
        for (entity, .., lens) in &eyes {
            if lens.is_some() {
                commands.entity(entity).remove::<Lens>();
            }
        }
        return;
    };
    let Some((entity, _, at, projection, lens)) = eyes.iter_mut().find(|e| e.1.0 == 0) else { return };
    let Projection::Perspective(film) = projection else { return };
    let view = View { eye: at.translation, rot: at.rotation, fov: film.fov.to_degrees(), focus: 8.0, open: 0.0, rides: false };
    let car = Transform::from_translation(seen.pos).with_rotation(seen.rot);
    // A jump to another place is no movement.
    let (was, car_was) = last.filter(|(v, _)| v.eye.distance(view.eye) < 6.0).unwrap_or((view, car));
    let share = (SHUTTER / time.delta_secs()).min(1.0);
    let before = View { eye: view.eye.lerp(was.eye, share), rot: view.rot.slerp(was.rot, share), fov: view.fov + (was.fov - view.fov) * share, ..view };
    let car_before = Transform::from_translation(car.translation.lerp(car_was.translation, share)).with_rotation(car.rotation.slerp(car_was.rotation, share));
    *last = Some((view, car));
    let mut new = Lens::new(&view, &before, car, car_before, projection, underside(&seat.race.car), time.elapsed_secs());
    // Hot air is for the film.
    new.hot.w = 0.0;
    match lens {
        Some(mut lens) => *lens = new,
        None => {
            commands.entity(entity).insert(new);
        }
    }
}

fn readable_depth(mut cameras: Query<&mut Camera3d, Added<Lens>>) {
    for mut camera in &mut cameras {
        camera.depth_texture_usages = (TextureUsages::from(camera.depth_texture_usages) | TextureUsages::TEXTURE_BINDING).into();
    }
}

#[derive(Resource)]
pub struct Pipeline {
    /// For a depth with one sample, and with several.
    layouts: [BindGroupLayoutDescriptor; 2],
    sampler: Sampler,
    still: Sampler,
    whole: FullscreenShader,
}

#[derive(Component)]
pub struct PipelineIds([CachedRenderPipelineId; 2]);

pub fn depths() -> [BindGroupLayoutEntryBuilder; 2] {
    let single = if cfg!(target_arch = "wasm32") { texture_2d(TextureSampleType::Float { filterable: false }) } else { texture_depth_2d() };
    [single, texture_depth_2d_multisampled()]
}

fn set_up(mut commands: Commands, device: Res<RenderDevice>, whole: Res<FullscreenShader>) {
    commands.insert_resource(Pipeline {
        layouts: depths().map(|depth| {
            BindGroupLayoutDescriptor::new(
                "lens",
                &BindGroupLayoutEntries::sequential(
                    ShaderStages::FRAGMENT,
                    (
                        texture_2d(TextureSampleType::Float { filterable: true }),
                        sampler(SamplerBindingType::Filtering),
                        depth,
                        uniform_buffer::<Lens>(true),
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
    /// The second pass fills in. The last one says whether the depth has several samples.
    type Key = (TextureFormat, bool, bool);

    fn specialize(&self, (format, fill, many): Self::Key) -> RenderPipelineDescriptor {
        let mut defs = Vec::new();
        if fill {
            defs.push("FILL".into());
        }
        if many {
            defs.push("MULTISAMPLED".into());
        }
        RenderPipelineDescriptor {
            label: Some("lens".into()),
            layout: vec![self.layouts[many as usize].clone()],
            vertex: self.whole.to_vertex_state(),
            fragment: Some(FragmentState {
                shader: SHADER,
                shader_defs: defs,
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
    views: Query<(Entity, &ExtractedView, &Msaa), With<Lens>>,
) {
    for (e, view, msaa) in &views {
        let many = msaa.samples() > 1;
        commands.entity(e).insert(PipelineIds([false, true].map(|fill| pipelines.specialize(&cache, &pipeline, (view.target_format, fill, many)))));
    }
}

pub fn pass(
    view: ViewQuery<(&ViewTarget, &ViewDepthStencilTexture, &PipelineIds, &DynamicUniformIndex<Lens>, &Msaa), With<Lens>>,
    pipeline: Res<Pipeline>,
    cache: Res<PipelineCache>,
    uniforms: Res<ComponentUniforms<Lens>>,
    mut ctx: RenderContext,
) {
    let (target, depth, ids, index, msaa) = view.into_inner();
    let (Some(first), Some(second), Some(uniforms), Some(depth)) =
        (cache.get_render_pipeline(ids.0[0]), cache.get_render_pipeline(ids.0[1]), uniforms.uniforms().binding(), depth.attachment.depth_stencil_views().depth_only_view())
    else {
        return;
    };
    let diagnostics = ctx.diagnostic_recorder();
    let diagnostics = diagnostics.as_deref();
    for (ready, name) in [(first, "lens"), (second, "lens_fill")] {
        let post = target.post_process_write();
        let group = ctx.render_device().create_bind_group(
            "lens",
            &cache.get_bind_group_layout(&pipeline.layouts[(msaa.samples() > 1) as usize]),
            &BindGroupEntries::sequential((post.source, &pipeline.sampler, depth, uniforms.clone(), &pipeline.still)),
        );
        let mut render = ctx.command_encoder().begin_render_pass(&RenderPassDescriptor {
            label: Some(name),
            color_attachments: &[Some(RenderPassColorAttachment { view: post.destination, depth_slice: None, resolve_target: None, ops: Operations::default() })],
            ..default()
        });
        let span = diagnostics.pass_span(&mut render, name);
        render.set_pipeline(ready);
        render.set_bind_group(0, &group, &[index.index()]);
        render.draw(0..3, 0..1);
        span.end(&mut render);
    }
}
