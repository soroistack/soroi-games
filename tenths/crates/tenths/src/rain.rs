//! Rain and snow in the air around every camera. One mesh of many small quads that the graphics card puts in place, so it
//! costs next to nothing on the processor.

use bevy::asset::{RenderAssetUsages, uuid_handle};
use bevy::camera::visibility::NoFrustumCulling;
use bevy::light::NotShadowCaster;
use bevy::mesh::{Indices, MeshVertexBufferLayoutRef, PrimitiveTopology};
use bevy::pbr::{MaterialPipeline, MaterialPipelineKey};
use bevy::prelude::*;
use bevy::render::render_resource::{AsBindGroup, RenderPipelineDescriptor, SpecializedMeshPipelineError};
use bevy::shader::ShaderRef;

use crate::game::{Screen, Seat, Seen};
use crate::library::Library;
use crate::noise::smoothstep;
use crate::scenery::covers;
use crate::sky::add_shader;
use crate::weather::Air;
use crate::world::Now;

const SHADER: Handle<Shader> = uuid_handle!("e04f6b1a-7c52-4e8b-b1d3-95a86cf02e47");
/// Drops or flakes in the box around a camera.
const COUNT: usize = 11_000;

#[derive(Asset, AsBindGroup, TypePath, Debug, Clone, Default)]
struct Fall {
    /// Rain, snow, seconds, how bright a flash is.
    #[uniform(0)]
    how: Vec4,
    /// How fast it falls, with the wind in it.
    #[uniform(1)]
    way: Vec4,
    /// How fast the camera goes.
    #[uniform(2)]
    camera: Vec4,
    #[uniform(3)]
    light: Vec4,
    /// Two roofs: from here to there, and in w how wide they are.
    #[uniform(4)]
    roofs: [Vec4; 4],
    #[texture(5)]
    #[sampler(6)]
    air: Handle<Image>,
}

impl Material for Fall {
    fn vertex_shader() -> ShaderRef {
        SHADER.into()
    }

    fn fragment_shader() -> ShaderRef {
        SHADER.into()
    }

    fn alpha_mode(&self) -> AlphaMode {
        AlphaMode::Blend
    }

    fn enable_shadows() -> bool {
        false
    }

    fn specialize(_: &MaterialPipeline, descriptor: &mut RenderPipelineDescriptor, _: &MeshVertexBufferLayoutRef, _: MaterialPipelineKey<Self>) -> Result<(), SpecializedMeshPipelineError> {
        descriptor.primitive.cull_mode = None;
        Ok(())
    }
}

#[derive(Component)]
struct Curtain;

pub struct RainPlugin;

impl Plugin for RainPlugin {
    fn build(&self, app: &mut App) {
        add_shader(app, &SHADER, include_str!("rain.wesl"), "tenths/rain.wesl");
        app.add_plugins(MaterialPlugin::<Fall>::default()).add_systems(Startup, hang).add_systems(Update, fall);
    }
}

fn hang(mut commands: Commands, mut meshes: ResMut<Assets<Mesh>>, mut falls: ResMut<Assets<Fall>>) {
    let mut dice = fastrand::Rng::with_seed(4);
    let (mut seeds, mut corners, mut order) = (Vec::new(), Vec::new(), Vec::new());
    for i in 0..COUNT as u32 {
        let seed = [dice.f32(), dice.f32(), dice.f32()];
        for corner in [[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]] {
            seeds.push(seed);
            corners.push(corner);
        }
        order.extend([0, 1, 2, 0, 2, 3].map(|k| i * 4 + k));
    }
    let mesh = Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::RENDER_WORLD)
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, seeds)
        .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, corners)
        .with_inserted_indices(Indices::U32(order));
    commands.spawn((Curtain, Mesh3d(meshes.add(mesh)), MeshMaterial3d(falls.add(Fall::default())), NoFrustumCulling, NotShadowCaster, Visibility::Hidden));
}

fn fall(
    mut air: ResMut<Air>,
    now: Res<Now>,
    time: Res<Time>,
    screen: Res<State<Screen>>,
    library: Res<Library>,
    seats: Query<(&Seat, &Seen)>,
    mut falls: ResMut<Assets<Fall>>,
    mut curtain: Query<(&MeshMaterial3d<Fall>, &mut Visibility), With<Curtain>>,
    mut roofs: Local<(String, Vec<(Vec3, Vec3)>)>,
) {
    let Ok((material, mut visible)) = curtain.single_mut() else { return };
    let (rain, snow) = (air.sky.rain as f32, air.sky.snow as f32);
    let on = (rain > 0.01 || snow > 0.01) && *screen.get() != Screen::Garage;
    visible.set_if_neq(if on { Visibility::Visible } else { Visibility::Hidden });
    if !on {
        return;
    }
    if let Some(entry) = library.current().filter(|e| e.track.base() != roofs.0) {
        let track = &entry.track;
        let at = |i: usize| track.nodes[i].pos.as_vec3();
        // In short pieces, because a roof can follow a bend.
        let pieces = covers(track).into_iter().flat_map(|(from, to)| (from..to).step_by(12).map(move |i| (i, (i + 12).min(to))));
        *roofs = (track.base().to_string(), pieces.map(|(a, b)| (at(a), at(b))).collect());
    }
    let race = !matches!(screen.get(), Screen::Menu | Screen::Lobby | Screen::Challenge);
    let seen = seats.iter().find(|(s, _)| s.no == 0).map(|(_, seen)| seen).filter(|_| race);
    let vel = seen.map_or(Vec3::ZERO, |s| s.vel);
    let mut near: Vec<(Vec3, Vec3)> = roofs.1.clone();
    if let Some(seen) = seen {
        let ahead = seen.pos + seen.rot * Vec3::NEG_Z * 10.0;
        near.sort_by(|a, b| a.0.distance_squared(ahead).total_cmp(&b.0.distance_squared(ahead)));
    }
    let mut over = [Vec4::ZERO; 4];
    let roof = seen.zip(near.first()).map_or(0.0, |(seen, (a, b))| {
        let along = (seen.pos - a).dot(b - a) / a.distance_squared(*b).max(1.0);
        1.0 - smoothstep(6.0, 12.0, seen.pos.distance(a.lerp(*b, along.clamp(0.0, 1.0))))
    });
    air.roof += (roof - air.roof) * (time.delta_secs() * 9.0).min(1.0);
    for (i, (a, b)) in near.into_iter().take(2).enumerate() {
        over[i * 2] = a.extend(10.5);
        over[i * 2 + 1] = b.extend(0.0);
    }
    if let Some(mut fall) = falls.get_mut(&material.0) {
        let wind = air.wind();
        let down = if snow > rain { 2.4 } else { 13.0 };
        *fall = Fall {
            how: Vec4::new(rain, snow, time.elapsed_secs() % 900.0, air.flash.w),
            way: (wind * if snow > rain { 7.0 } else { 9.0 } - Vec3::Y * down).extend(0.0),
            camera: vel.extend(0.0),
            light: Vec4::new(now.sun.red, now.sun.green, now.sun.blue, now.lamps),
            roofs: over,
            air: now.air.clone(),
        };
    }
}
