//! What makes each battlefield a place: the landmark behind the open ground in the middle, and the four trench lines.
//! Client only.

use bevy::{camera::visibility::NoFrustumCulling, prelude::*};
use kickback_sim::{map::Map, place::Place};

use crate::{
    Sim,
    camera::MainCamera,
    fx::{Batch, empty_mesh, srgb},
    lighting::{LightFlash, PropMaterial, WritesDepth},
    weather::{Daylight, Weather},
    z,
};
use common::{Live, pen};
use line::Shore;

mod common;
mod high_rise;
mod hill;
mod line;
mod old_town;
mod trenches;
mod village;

pub struct SitesPlugin;

impl Plugin for SitesPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Startup, setup).add_systems(Update, (build, stir, lamps));
    }
}

#[derive(Component, Clone, Copy, PartialEq)]
enum Layer {
    /// The landmark, behind the trees and the houses.
    Back,
    /// What turns and swings on the landmark.
    BackMoving,
    /// The trench walls, behind the soldiers.
    Front,
    FrontMoving,
}

fn setup(mut commands: Commands, mut meshes: ResMut<Assets<Mesh>>, mut props: ResMut<Assets<PropMaterial>>) {
    let prop = props.add(PropMaterial { base: ColorMaterial::default(), extension: WritesDepth {} });
    for (layer, depth) in [
        (Layer::Back, z::BACKDROPS - 0.8),
        (Layer::BackMoving, z::BACKDROPS - 0.7),
        (Layer::Front, z::BACKDROPS + 3.4),
        (Layer::FrontMoving, z::BACKDROPS + 3.45),
    ] {
        commands.spawn((layer, Mesh2d(meshes.add(empty_mesh())), MeshMaterial2d(prop.clone()), Transform::from_xyz(0.0, 0.0, depth), NoFrustumCulling));
    }
}

/// The training field is as bare as the farm.
fn site(map: &Map) -> Place {
    if kickback_sim::drill::here(map.seed) { Place::Farm } else { Place::of(map.seed) }
}

/// The foot of the landmark. Shells do not move it.
fn mid(map: &Map) -> Vec2 {
    Vec2::new(map.width * 0.5, line::lip(map, 1) - 20.0)
}

/// Draws what stands still, anew when a blast changed the ground.
fn build(sim: Res<Sim>, layers: Query<(&Layer, &Mesh2d)>, mut meshes: ResMut<Assets<Mesh>>, mut built: Local<Option<(u64, u32)>>) {
    let map = &sim.0.map;
    let now = Some((map.seed, map.revision));
    if *built == now {
        return;
    }
    let place = site(map);
    if built.is_none_or(|(seed, _)| seed != map.seed) {
        let mut back = Batch::default();
        let p = &mut pen(&mut back, mid(map), 1.0);
        match place {
            Place::Hill => hill::build(p),
            Place::OldTown => old_town::build(p),
            Place::HighRise => high_rise::build(p),
            Place::Trenches => trenches::build(p),
            Place::Village => village::build(p),
            Place::Farm => {}
        }
        put(&layers, &mut meshes, Layer::Back, back);
    }
    *built = now;
    let mut front = Batch::default();
    let shore = Shore {
        board: match place {
            Place::OldTown => srgb(0.3, 0.24, 0.17),
            Place::Village => srgb(0.26, 0.19, 0.13),
            _ => srgb(0.27, 0.205, 0.14),
        },
        snowy: place == Place::Village,
    };
    if place != Place::Farm {
        for k in 0..map.fobs.len() {
            line::build(&mut front, map, k, &shore);
        }
    }
    put(&layers, &mut meshes, Layer::Front, front);
}

fn put(layers: &Query<(&Layer, &Mesh2d)>, meshes: &mut Assets<Mesh>, wanted: Layer, batch: Batch) {
    let Some((_, mesh)) = layers.iter().find(|l| *l.0 == wanted) else { return };
    let Some(mut mesh) = meshes.get_mut(&mesh.0) else { return };
    batch.write(&mut mesh);
}

/// Sails, bells, flags and lanterns.
fn stir(
    sim: Res<Sim>,
    time: Res<Time>,
    weather: Res<Weather>,
    camera: Single<(&Transform, &Projection), With<MainCamera>>,
    layers: Query<(&Layer, &Mesh2d)>,
    mut meshes: ResMut<Assets<Mesh>>,
) {
    let Projection::Orthographic(o) = camera.1 else { return };
    let map = &sim.0.map;
    let place = site(map);
    let (mut back, mut front) = (Batch::default(), Batch::default());
    let view = (camera.0.translation.x, o.area.width() * 0.5 + 300.0);
    let mut live = Live { map, mid: mid(map), back: &mut back, front: &mut front, t: time.elapsed_secs(), wind: weather.wind, view };
    if place != Place::Farm {
        line::stir(&mut live);
    }
    if live.sees(live.mid.x) {
        match place {
            Place::Hill => hill::stir(&mut live),
            Place::OldTown => old_town::stir(&mut live),
            Place::HighRise => high_rise::stir(&mut live),
            Place::Trenches => trenches::stir(&mut live),
            Place::Village => village::stir(&mut live),
            Place::Farm => {}
        }
    }
    put(&layers, &mut meshes, Layer::BackMoving, back);
    put(&layers, &mut meshes, Layer::FrontMoving, front);
}

/// Lamps on the landmark and in the trenches, from dusk on.
fn lamps(sim: Res<Sim>, daylight: Res<Daylight>, time: Res<Time>, camera: Single<&Transform, With<MainCamera>>, mut lights: MessageWriter<LightFlash>) {
    if daylight.day > 0.8 {
        return;
    }
    let map = &sim.0.map;
    let own = match site(map) {
        Place::Hill => hill::LAMPS,
        Place::OldTown => old_town::LAMPS,
        Place::HighRise => high_rise::LAMPS,
        Place::Trenches => trenches::LAMPS,
        Place::Village => village::LAMPS,
        Place::Farm => return,
    };
    let mut shine = |pos: Vec2, color: [f32; 3], radius: f32| {
        if (pos.x - camera.translation.x).abs() < 1500.0 {
            let flicker = 0.9 + 0.1 * (time.elapsed_secs() * 4.7 + pos.x).sin();
            let color = LinearRgba::rgb(color[0], color[1], color[2]) * (1.0 - daylight.day) * flicker;
            lights.write(LightFlash { pos, color, radius, life: 0.0, cone: Vec2::ZERO });
        }
    };
    let mid = mid(map);
    for &(x, y, color, radius) in own {
        shine(mid + Vec2::new(x, y), color, radius);
    }
    for (k, fob) in map.fobs.iter().enumerate() {
        for off in line::LANTERNS {
            shine(Vec2::new(fob.x + off, line::lip(map, k) - 16.0), [1.0, 0.62, 0.28], 250.0);
        }
    }
}
