//! A hill in the middle distance: farms with smoke and lit windows, a mill, and the fields of the season. Client only.

use std::f32::consts::PI;

use bevy::{camera::visibility::NoFrustumCulling, prelude::*, transform::TransformSystems};
use kickback_sim::{TICK_HZ, World as SimWorld, biome};

use super::{view};
use crate::{
    Sim,
    camera::MainCamera,
    fx::{Batch, empty_mesh, srgb, tone},
    lighting::{PropMaterial, WritesDepth},
    terrain::stroke,
    weather::{DARKEST, Daylight, Weather, gust},
    z,
};

mod land;

use land::{Farm, draw_farm, draw_hill, settle};

pub struct FarPlugin;

impl Plugin for FarPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Far>().add_systems(Startup, setup).add_systems(Update, (run, draw).chain()).add_systems(PostUpdate, follow.before(TransformSystems::Propagate));
    }
}

/// How much the hill moves with the world, as in background.rs. It lies between the layers at 0.42 and 0.52.
const PARALLAX: f32 = 0.47;
/// Must match CAM_REF_Y in background.rs.
const CAM_REF_Y: f32 = 200.0;
const FLAT: [[f32; 2]; 4] = [[0.5, 0.5]; 4];

#[derive(Component)]
struct FarMesh;

/// Everything here lives in the space of the layer: x runs slower than in the world.
#[derive(Resource, Default)]
struct Far {
    seed: Option<u64>,
    farms: Vec<Farm>,
    /// The turn of the sails of the mills.
    sails: f32,
}

fn setup(mut commands: Commands, mut meshes: ResMut<Assets<Mesh>>, mut props: ResMut<Assets<PropMaterial>>) {
    commands.spawn((
        FarMesh,
        Mesh2d(meshes.add(empty_mesh())),
        MeshMaterial2d(props.add(PropMaterial { base: ColorMaterial::default(), extension: WritesDepth {} })),
        Transform::from_xyz(0.0, 0.0, z::PARALLAX + 13.0),
        NoFrustumCulling,
    ));
}

fn follow(camera: Single<&Transform, (With<MainCamera>, Without<FarMesh>)>, mut hill: Single<&mut Transform, With<FarMesh>>) {
    let at = (camera.translation.truncate() - Vec2::Y * CAM_REF_Y) * (1.0 - PARALLAX);
    (hill.translation.x, hill.translation.y) = (at.x, at.y);
}

/// The top of the hill, where the road runs.
fn crest(x: f32) -> f32 {
    222.0 + 8.0 * (x * 0.0043).sin() + 5.0 * (x * 0.0117 + 1.3).sin() + 1.6 * (x * 0.031 + 0.6).sin()
}

/// The light and the haze on the hill now.
#[derive(Clone, Copy)]
struct Air {
    light: Vec3,
    haze: Vec3,
    thick: f32,
    /// 0 by day, 1 at night: how much a lamp shows.
    dark: f32,
    wind: f32,
    /// What the layer is moved by, to find the land under a point of it.
    shift: f32,
    t: f32,
}

impl Air {
    fn new(daylight: &Daylight, weather: &Weather, shift: f32, t: f32) -> Air {
        let night = (daylight.night / DARKEST).min(1.0);
        let mix = |dusk: Vec3, day: Vec3, dawn: Vec3, midnight: Vec3| dusk.lerp(day, daylight.day).lerp(dawn, daylight.dawn).lerp(midnight, night);
        Air {
            light: mix(Vec3::new(0.15, 0.105, 0.09), Vec3::new(0.58, 0.6, 0.58), Vec3::new(0.19, 0.135, 0.15), Vec3::new(0.026, 0.04, 0.065)) * (1.0 - 0.3 * weather.gloom.clamp(0.0, 1.0)),
            haze: mix(Vec3::new(0.36, 0.125, 0.05), Vec3::new(0.6, 0.72, 0.84), Vec3::new(0.46, 0.22, 0.19), Vec3::new(0.042, 0.054, 0.076)),
            thick: (0.17 + 0.3 * weather.fog + 0.16 * weather.snow + 0.2 * weather.dust + 0.1 * weather.rain).min(0.75),
            dark: (0.7 * (1.0 - daylight.day) * (1.0 - 0.6 * daylight.dawn)).max(night),
            wind: weather.wind,
            shift,
            t,
        }
    }

    /// A colour as it looks through the air between.
    fn on(&self, c: Vec4) -> Vec4 {
        (c.truncate() * self.light).lerp(self.haze, self.thick).extend(c.w)
    }

    fn gust(&self, x: f32) -> f32 {
        gust(self.wind, x + self.shift, self.t)
    }
}

fn run(
    sim: Res<Sim>,
    time: Res<Time>,
    weather: Res<Weather>,
    camera: Single<(&Transform, &Projection), With<MainCamera>>,
    mut far: ResMut<Far>,
) {
    let dt = time.delta_secs().min(0.05);
    let world = &sim.0;
    let far = &mut *far;
    if far.seed != Some(world.map.seed) {
        *far = Far { seed: Some(world.map.seed), ..default() };
        far.farms = settle(world);
    }
    let (world_mid, _) = view(*camera);
    far.sails += (0.15 + 0.9 * gust(weather.wind, world_mid, time.elapsed_secs())) * dt;
}

#[allow(clippy::too_many_arguments)]
fn draw(
    sim: Res<Sim>,
    time: Res<Time>,
    weather: Res<Weather>,
    daylight: Res<Daylight>,
    camera: Single<(&Transform, &Projection), With<MainCamera>>,
    far: Res<Far>,
    hill: Single<&Mesh2d, With<FarMesh>>,
    mut meshes: ResMut<Assets<Mesh>>,
) {
    let world = &sim.0;
    let mut batch = Batch::default();
    let (world_mid, half) = view(*camera);
    let mid = world_mid * PARALLAX;
    let air = Air::new(&daylight, &weather, world_mid - mid, time.elapsed_secs());
    let seen = |x: f32, r: f32| (x - mid).abs() < half + r;
    // Houses stand behind the road, their feet hidden by the hill.
    for f in far.farms.iter().filter(|f| seen(f.x, 160.0)) {
        let snow = biome::weights(&world.map, (f.x + air.shift).clamp(0.0, world.map.width))[biome::Biome::Winter as usize];
        draw_farm(&mut batch, &air, f, snow, far.sails, world.tick as f32 / TICK_HZ as f32);
    }
    draw_hill(&mut batch, &air, world, mid - half - 30.0, mid + half + 30.0);
    if let Some(mut mesh) = meshes.get_mut(*hill) {
        batch.write(&mut mesh);
    }
}
