//! Splinters of a crash: glass, paint, carbon and bolts that fly, bounce and stay on the road. The graphics card works
//! out the place of each from its luck and its age, so a replay can jump to any moment.

use bevy::asset::{RenderAssetUsages, uuid_handle};
use bevy::camera::visibility::NoFrustumCulling;
use bevy::light::NotShadowCaster;
use bevy::mesh::{Indices, MeshVertexBufferLayoutRef, PrimitiveTopology};
use bevy::pbr::{MaterialPipeline, MaterialPipelineKey};
use bevy::prelude::*;
use bevy::render::render_resource::{AsBindGroup, RenderPipelineDescriptor, ShaderType, SpecializedMeshPipelineError};
use bevy::shader::ShaderRef;
use tenths_sim::car::HZ;
use tenths_sim::track::Track;

use crate::car_model::{form, open};
use crate::car_view::Stance;
use crate::debris::{block, ground};
use crate::game::{Seat, Seen};
use crate::library::Library;
use crate::livery::COLORS;
use crate::sky::add_shader;
use crate::wear::{Lost, Wear};
use crate::world::{Now, SEATS};

const SHADER: Handle<Shader> = uuid_handle!("9c3b7e52-41d6-4c0a-9f27-6a58e1d4b093");
const COUNT: u32 = 260;
/// Bursts of one car: five parts, four panes and the last four knocks.
const BURSTS: usize = 13;

/// As Burst in bits.wesl.
#[derive(ShaderType, Clone, Copy, Debug, Default)]
struct Burst {
    /// The middle, and the seconds since then.
    from: Vec4,
    turn: Vec4,
    /// Half its size, and what flies: 0 glass, 1 pieces of a part, 2 flakes of paint.
    half: Vec4,
    /// How fast it went, and the share of pieces that are there.
    vel: Vec4,
    /// A point on the ground, and how hard it was.
    floor: Vec4,
    up: Vec4,
    paint: Vec4,
    sun: Vec4,
    sun_dir: Vec4,
}

#[derive(Asset, AsBindGroup, TypePath, Debug, Clone, Default)]
struct Shards {
    #[uniform(0)]
    burst: Burst,
    #[texture(1)]
    #[sampler(2)]
    air: Handle<Image>,
}

impl Material for Shards {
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

/// A place for one burst of one car.
#[derive(Component)]
struct Slot {
    seat: usize,
    burst: usize,
    /// The step it was at, and the ground there.
    floor: Option<(u32, Vec3, Vec3)>,
}

pub struct BitsPlugin;

impl Plugin for BitsPlugin {
    fn build(&self, app: &mut App) {
        add_shader(app, &SHADER, include_str!("bits.wesl"), "tenths/bits.wesl");
        app.add_plugins(MaterialPlugin::<Shards>::default()).add_systems(Startup, lay_out).add_systems(Update, burst);
    }
}

fn lay_out(mut commands: Commands, mut meshes: ResMut<Assets<Mesh>>, mut shards: ResMut<Assets<Shards>>) {
    let mut dice = fastrand::Rng::with_seed(11);
    let (mut seeds, mut corners, mut order) = (Vec::new(), Vec::new(), Vec::new());
    for i in 0..COUNT {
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
    let mesh = meshes.add(mesh);
    for seat in 0..SEATS {
        for burst in 0..BURSTS {
            commands.spawn((
                Slot { seat, burst, floor: None },
                Mesh3d(mesh.clone()),
                MeshMaterial3d(shards.add(Shards::default())),
                NoFrustumCulling,
                NotShadowCaster,
                Visibility::Hidden,
            ));
        }
    }
}

/// The middle and half the size of a window. The open car only has a small screen.
fn pane(design: usize, i: usize) -> Option<(Vec3, Vec3)> {
    if open(design) {
        return (i == 0).then_some((Vec3::new(0.0, 0.26, -0.42), Vec3::new(0.20, 0.06, 0.06)));
    }
    let form = form(design);
    let (a, b) = form.over_z;
    Some(match i {
        0 => (form.cabin(1.0, a + 0.42), Vec3::new(0.42, 0.09, 0.28)),
        3 => (form.cabin(1.0, b - 0.50), Vec3::new(0.34, 0.07, 0.24)),
        _ => (form.cabin(0.2, a + (b - a) * 0.36) * Vec3::new(if i == 1 { -1.0 } else { 1.0 }, 1.0, 1.0), Vec3::new(0.03, 0.08, 0.38)),
    })
}

/// What a burst is made of: when, its middle, half its size, what flies and how much.
fn burst_of(wear: &Wear, design: usize, i: usize) -> Option<(Lost, Vec3, Vec3, f32, f32)> {
    match i {
        0..5 => {
            let (at, half) = block(i, design);
            wear.lost[i].map(|lost| (lost, at, half, 1.0, if i > 2 { 0.25 } else { 0.9 }))
        }
        5..9 => {
            let (at, half) = pane(design, i - 5)?;
            wear.broken[i - 5].map(|lost| (lost, at, half, 0.0, 1.0))
        }
        _ => wear.scars[i - 9].map(|lost| (lost, lost.at, Vec3::splat(0.14), 2.0, 0.45)),
    }
}

/// The plane the pieces fall on. It goes from under the car to where most of them come down.
fn plane(track: &Track, lost: &Lost) -> (Vec3, Vec3) {
    let below = |p: Vec3| ground(track, p.as_dvec3(), 8.0).map(|(p, up)| (p.as_vec3(), up.as_vec3()));
    let Some((here, up)) = below(lost.pos) else { return (lost.pos - Vec3::Y * 90.0, Vec3::Y) };
    let there = below(lost.pos + lost.vel * 0.30).filter(|(p, _)| p.distance(here) > 1.5);
    let way = there.map_or(Vec3::ZERO, |(p, _)| (p - here).normalize());
    let side = way.cross(up);
    (here, side.cross(way).normalize_or(up))
}

fn burst(
    now: Res<Now>,
    library: Res<Library>,
    seats: Query<(&Seat, &Seen, &Stance)>,
    mut shards: ResMut<Assets<Shards>>,
    mut slots: Query<(&mut Slot, &MeshMaterial3d<Shards>, &mut Visibility)>,
) {
    let entry = library.current();
    for (mut slot, material, mut visible) in &mut slots {
        let seat = seats.iter().find(|(seat, ..)| seat.no == slot.seat);
        let found = seat.and_then(|(seat, seen, stance)| Some((seen, stance, burst_of(&stance.wear, seat.car, slot.burst)?)));
        // While a replay is before the crash, there is nothing yet.
        let found = found.filter(|(seen, _, (lost, ..))| seen.tick as f32 >= lost.tick as f32);
        visible.set_if_neq(if found.is_some() { Visibility::Visible } else { Visibility::Hidden });
        let (Some((seen, stance, (lost, at, half, kind, share))), Some(entry)) = (found, entry) else {
            slot.floor = None;
            continue;
        };
        if slot.floor.is_none_or(|f| f.0 != lost.tick) {
            let (here, up) = plane(&entry.track, &lost);
            slot.floor = Some((lost.tick, here, up));
        }
        let Some((_, floor, up)) = slot.floor else { continue };
        let paint = stance.tint.unwrap_or(COLORS[stance.livery.main as usize].1);
        if let Some(mut shard) = shards.get_mut(&material.0) {
            shard.air = now.air.clone();
            shard.burst = Burst {
                from: (lost.pos + lost.rot * at).extend((seen.tick as f32 - lost.tick as f32) / HZ as f32),
                turn: Vec4::from(lost.rot),
                half: half.extend(kind),
                vel: lost.vel.extend(share),
                floor: floor.extend((lost.vel.length() / 45.0).clamp(0.25, 1.0)),
                up: up.extend(0.0),
                paint: Vec4::new(paint.red, paint.green, paint.blue, lost.tick as f32 % 97.0),
                sun: Vec4::new(now.sun.red, now.sun.green, now.sun.blue, now.lamps),
                sun_dir: now.sun_dir.extend(0.0),
            };
        }
    }
}
