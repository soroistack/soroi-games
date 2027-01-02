//! What goes up in the air at a good moment: confetti and fireworks at the finish, flames beside the gates. One mesh of
//! small quads that the graphics card puts in place, so it costs next to nothing on the processor.

use std::sync::Arc;

use bevy::asset::{RenderAssetUsages, uuid_handle};
use bevy::camera::visibility::NoFrustumCulling;
use bevy::light::NotShadowCaster;
use bevy::mesh::{Indices, MeshVertexBufferLayoutRef, PrimitiveTopology};
use bevy::pbr::{MaterialPipeline, MaterialPipelineKey};
use bevy::prelude::*;
use bevy::render::render_resource::{AsBindGroup, RenderPipelineDescriptor, SpecializedMeshPipelineError};
use bevy::shader::ShaderRef;
use tenths_sim::car::DT;
use tenths_sim::track::Spot;

use crate::game::{Drive, Screen, Seat};
use crate::library::{Library, Medal};
use crate::replay::Reel;
use crate::shape::rgb;
use crate::sky::add_shader;
use crate::world::Now;

const SHADER: Handle<Shader> = uuid_handle!("5d0c7a52-1b9e-4c34-8f6a-2e71d4b8c913");

/// Seconds until the last piece is gone.
const LONG: f32 = 9.8;

#[derive(Asset, AsBindGroup, TypePath, Debug, Clone, Default)]
struct Pyro {
    /// The middle of the gate, and the seconds since the shot.
    #[uniform(0)]
    place: Vec4,
    /// To the right of the gate, and how far its edge is.
    #[uniform(1)]
    right: Vec4,
    #[uniform(2)]
    up: Vec4,
    /// Confetti, how many fireworks, flames, seed.
    #[uniform(3)]
    what: Vec4,
    /// The colour of the medal, and how bright lamps look.
    #[uniform(4)]
    tint: Vec4,
    #[uniform(5)]
    sun: Vec4,
    #[uniform(6)]
    sun_dir: Vec4,
    #[texture(7)]
    #[sampler(8)]
    air: Handle<Image>,
}

impl Material for Pyro {
    fn vertex_shader() -> ShaderRef {
        SHADER.into()
    }

    fn fragment_shader() -> ShaderRef {
        SHADER.into()
    }

    /// Paper covers what is behind it, with an alpha of 1. Fire only adds light, with an alpha of 0.
    fn alpha_mode(&self) -> AlphaMode {
        AlphaMode::Premultiplied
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
struct Cannons;

/// The flames at the first start after a show.
#[derive(Default)]
struct Launch {
    armed: bool,
    starts: u32,
    since: Option<f32>,
}

struct Shot<'a> {
    gate: &'a Spot,
    since: f32,
    /// None is only flames.
    won: Option<Win>,
}

struct Win {
    time: u32,
    medal: Option<Medal>,
}

pub struct ConfettiPlugin;

impl Plugin for ConfettiPlugin {
    fn build(&self, app: &mut App) {
        add_shader(app, &SHADER, include_str!("confetti.wesl"), "tenths/confetti.wesl");
        app.add_plugins(MaterialPlugin::<Pyro>::default()).add_systems(Startup, load).add_systems(Update, shoot);
    }
}

fn load(mut commands: Commands, mut meshes: ResMut<Assets<Mesh>>, mut pyros: ResMut<Assets<Pyro>>) {
    let mut dice = fastrand::Rng::with_seed(9);
    let (mut seeds, mut kinds, mut corners, mut order) = (Vec::new(), Vec::new(), Vec::new(), Vec::new());
    // Confetti from six cannons, five fireworks, two flames.
    for (kind, groups, each) in [(0.0, 6, 160), (1.0, 5, 70), (2.0, 2, 45)] {
        for i in 0..groups * each {
            let at = seeds.len() as u32;
            let seed = [dice.f32(), dice.f32(), dice.f32()];
            for corner in [[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]] {
                seeds.push(seed);
                kinds.push([kind, (i / each) as f32, 0.0]);
                corners.push(corner);
            }
            order.extend([0, 1, 2, 0, 2, 3].map(|k| at + k));
        }
    }
    let mesh = Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::RENDER_WORLD)
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, seeds)
        .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, kinds)
        .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, corners)
        .with_inserted_indices(Indices::U32(order));
    commands.spawn((Cannons, Mesh3d(meshes.add(mesh)), MeshMaterial3d(pyros.add(Pyro::default())), NoFrustumCulling, NotShadowCaster, Visibility::Hidden));
}

fn shoot(
    time: Res<Time>,
    screen: Res<State<Screen>>,
    drive: Option<Res<Drive>>,
    seats: Query<&Seat>,
    library: Res<Library>,
    reel: Option<Res<Reel>>,
    now: Res<Now>,
    mut pyros: ResMut<Assets<Pyro>>,
    mut cannons: Query<(&MeshMaterial3d<Pyro>, &mut Transform, &mut Visibility), With<Cannons>>,
    mut launch: Local<Launch>,
) {
    let Ok((material, mut transform, mut visible)) = cannons.single_mut() else { return };
    let entry = drive.as_ref().and_then(|d| library.entries[d.index].as_ref());
    let shot = match (screen.get(), &drive, entry) {
        (Screen::Race, Some(drive), Some(entry)) => {
            let starts = seats.iter().next().map_or(0, |s| s.starts);
            launch.follow(drive, starts, time.delta_secs());
            let flames = launch.since.map(|since| Shot { gate: &entry.track.start, since, won: None });
            let best = drive.outcome.filter(|o| o.delta.is_none_or(|gap| gap < 0));
            let finish = best.zip(entry.track.gates.last()).map(|(o, gate)| Shot { gate, since: drive.done, won: Some(Win { time: o.time, medal: o.medal }) });
            finish.or(flames)
        }
        (Screen::Replay, _, Some(entry)) => {
            *launch = Launch::default();
            reel.as_ref().filter(|r| entry.best.as_ref().is_some_and(|b| Arc::ptr_eq(b, &r.trace))).and_then(|reel| {
                let since = (reel.step() - reel.film.finish? as f32) * DT as f32;
                Some(Shot { gate: entry.track.gates.last()?, since, won: Some(Win { time: reel.film.time, medal: entry.medal(reel.film.time) }) })
            })
        }
        _ => {
            *launch = Launch::default();
            None
        }
    };
    let shot = shot.filter(|s| {
        let long = if s.won.is_some() { LONG } else { 1.0 };
        (0.0..long).contains(&s.since)
    });
    visible.set_if_neq(if shot.is_some() { Visibility::Visible } else { Visibility::Hidden });
    let Some((shot, mut pyro)) = shot.zip(pyros.get_mut(&material.0)) else { return };
    let gate = shot.gate;
    // Only for its place among the other things that let light through.
    transform.translation = gate.pos.as_vec3();
    let medal = shot.won.as_ref().and_then(|w| w.medal);
    let tint = medal.map_or(rgb(0.35, 0.80, 1.0), |m| m.color().to_linear());
    let fireworks = match medal {
        Some(Medal::Apex) => 5.0,
        Some(Medal::Gold) => 3.0,
        _ => 0.0,
    };
    let seed = shot.won.as_ref().map_or(0.0, |w| (w.time % 97) as f32 * 0.37);
    *pyro = Pyro {
        place: gate.pos.as_vec3().extend(shot.since),
        right: gate.right().as_vec3().extend(gate.half as f32),
        up: gate.up.as_vec3().extend(0.0),
        what: Vec4::new(shot.won.is_some() as u32 as f32, fireworks, 1.0, seed),
        tint: Vec4::new(tint.red, tint.green, tint.blue, now.lamps),
        sun: Vec4::new(now.sun.red, now.sun.green, now.sun.blue, 0.0),
        sun_dir: now.sun_dir.extend(0.0),
        air: now.air.clone(),
    };
}

impl Launch {
    fn follow(&mut self, drive: &Drive, starts: u32, dt: f32) {
        if drive.show > 0.0 {
            *self = Launch { armed: true, starts, since: None };
        } else if self.starts != starts {
            *self = Launch { starts, ..default() };
        } else if self.armed && drive.go() {
            *self = Launch { starts, since: Some(0.0), armed: false };
        } else if let Some(since) = &mut self.since {
            *since += dt;
        }
    }
}
