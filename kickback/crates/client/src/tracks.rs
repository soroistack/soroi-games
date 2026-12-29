//! What the weather leaves on the ground: puddles that mirror the sky, boot prints and the ruts of cars in snow and
//! mud. Snow that falls fills them again.

use std::collections::HashMap;

use bevy::{camera::visibility::NoFrustumCulling, prelude::*};
use kickback_sim::{
    PlayerId,
    biome::{self, Biome},
    map::Map,
    water,
};

use crate::{
    Sim,
    camera::MainCamera,
    fx::{Batch, empty_mesh, push},
    weather::{Biomes, Daylight, Weather, gust},
    z,
};

const MAX_PRINTS: usize = 700;
/// Seconds a mark stays. Falling snow fills it up to five times as fast.
const MARK_LIFE: f32 = 75.0;
/// A step, and a piece of a rut.
const STEP: f32 = 24.0;
const RUT: f32 = 12.0;
/// Marks and puddles this far from the camera are not drawn.
const REACH: f32 = 1500.0;
/// One puddle at most in each stretch this wide.
const PUDDLES: f32 = 150.0;
/// The ground must be this wet before water stands on it.
const STANDS: f32 = 0.3;

#[derive(Clone, Copy)]
struct Mark {
    a: Vec2,
    b: Vec2,
    /// Pressed into snow, not into mud.
    snow: bool,
    /// How soft the ground was, 0..1.
    deep: f32,
    age: f32,
}

#[derive(Resource, Default)]
struct Tracks {
    seed: u64,
    prints: Vec<Mark>,
    ruts: Vec<Mark>,
    /// Where each soldier and each car left its last mark.
    feet: HashMap<PlayerId, f32>,
}

#[derive(Component)]
struct TracksMesh;

pub struct TracksPlugin;

impl Plugin for TracksPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Tracks>().add_systems(Startup, setup).add_systems(Update, (press, draw).chain());
    }
}

fn setup(mut commands: Commands, mut meshes: ResMut<Assets<Mesh>>, mut materials: ResMut<Assets<ColorMaterial>>) {
    commands.spawn((TracksMesh, Mesh2d(meshes.add(empty_mesh())), MeshMaterial2d(materials.add(ColorMaterial::default())), Transform::from_xyz(0.0, 0.0, z::SOLDIERS - 1.5), NoFrustumCulling));
}

/// What a boot or a wheel leaves on the ground at `x`: in snow or not, and how deep. None on dry ground.
fn soft(map: &Map, biomes: &Biomes, x: f32) -> Option<(bool, f32)> {
    let ground = biomes.ground(x);
    let winter = biome::weights(map, x)[Biome::Winter as usize];
    if winter > 0.4 {
        return Some((true, (0.55 + 0.6 * ground.snow) * winter));
    }
    (ground.wet > 0.25).then_some((false, ground.wet))
}

fn on_earth(map: &Map, depth: &[f32], at: Vec2) -> bool {
    (at.y - map.ground_height(at.x)).abs() < 4.0 && !map.indoors(at.x) && water::water_at(map, depth, at.x).is_none() && water::ice_at(map, depth, at.x).is_none()
}

fn press(sim: Res<Sim>, time: Res<Time>, biomes: Res<Biomes>, weather: Res<Weather>, mut tracks: ResMut<Tracks>) {
    let world = &sim.0;
    let map = &world.map;
    let tracks = &mut *tracks;
    if tracks.seed != map.seed {
        *tracks = Tracks { seed: map.seed, ..default() };
    }
    let old = time.delta_secs() * (1.0 + 4.0 * weather.snow);
    for list in [&mut tracks.prints, &mut tracks.ruts] {
        list.retain_mut(|m| {
            m.age += old;
            m.age < MARK_LIFE
        });
    }
    for s in world.soldiers.iter().filter(|s| s.alive && s.grounded) {
        let last = *tracks.feet.entry(s.id).or_insert(s.pos.x);
        // On his belly he leaves one long furrow.
        let step = if s.prone { RUT } else { STEP };
        if (s.pos.x - last).abs() < step {
            continue;
        }
        tracks.feet.insert(s.id, s.pos.x);
        if !on_earth(map, &world.water, s.pos) {
            continue;
        }
        let Some((snow, deep)) = soft(map, &biomes, s.pos.x) else { continue };
        let half = if s.prone || s.slide_left > 0.0 { step * 0.5 } else { 4.2 };
        let on = |x: f32| Vec2::new(x, map.ground_height(x));
        push(&mut tracks.prints, MAX_PRINTS, Mark { a: on(s.pos.x - half), b: on(s.pos.x + half), snow, deep, age: 0.0 });
    }
}

fn hash(n: i32) -> f32 {
    let h = (n as u32).wrapping_mul(0x9E37_79B1);
    let h = (h ^ (h >> 15)).wrapping_mul(0x2C1B_3C6D);
    ((h ^ (h >> 13)) & 0xffff) as f32 / 65535.0
}

fn dent(batch: &mut Batch, m: &Mark, light: f32, thick: f32) {
    let fade = ((1.0 - m.age / MARK_LIFE) * 2.5).min(1.0);
    // Shaded snow is blue, trodden mud nearly black.
    let (deep, lip) = if m.snow { (Vec3::new(0.10, 0.13, 0.2), Vec3::new(0.62, 0.66, 0.76)) } else { (Vec3::new(0.022, 0.017, 0.012), Vec3::new(0.2, 0.19, 0.19)) };
    let a = (0.45 + 0.45 * m.deep).min(0.9) * fade;
    let down = Vec2::Y * thick * (0.6 + 0.6 * m.deep);
    let dark = (deep * light).extend(a);
    batch.quad([m.a - down, m.b - down, m.b + Vec2::Y, m.a + Vec2::Y], [[0.5, 0.5]; 4], [dark.with_w(0.0), dark.with_w(0.0), dark, dark]);
    // The pushed-up rim catches the light.
    let rim = (lip * light).extend(a * if m.snow { 0.8 } else { 0.45 });
    let side = Vec2::new(1.6, 1.4);
    batch.quad([m.b - Vec2::Y * 0.6, m.b + side - Vec2::Y * 1.6, m.b + side, m.b + Vec2::Y * 1.2], [[0.5, 0.5]; 4], [rim; 4]);
}

fn draw(
    sim: Res<Sim>,
    tracks: Res<Tracks>,
    (biomes, weather, daylight): (Res<Biomes>, Res<Weather>, Res<Daylight>),
    time: Res<Time>,
    camera: Single<&Transform, With<MainCamera>>,
    mesh: Single<&Mesh2d, With<TracksMesh>>,
    mut meshes: ResMut<Assets<Mesh>>,
) {
    let Some(mut mesh) = meshes.get_mut(&mesh.0) else { return };
    let world = &sim.0;
    let map = &world.map;
    let cam = camera.translation.x;
    let t = time.elapsed_secs();
    let light = 0.55 + 0.6 * daylight.day + 0.15 * daylight.dawn - 0.25 * daylight.night;
    let mut batch = Batch::default();
    let near = |m: &&Mark| (m.a.x - cam).abs() < REACH;
    for m in tracks.ruts.iter().filter(near) {
        dent(&mut batch, m, light, 4.0);
    }
    for m in tracks.prints.iter().filter(near) {
        dent(&mut batch, m, light, 3.0);
    }
    let sky = daylight.sky() * 0.95 + daylight.sun() * 0.06 + Vec3::new(0.8, 0.88, 1.0) * weather.flash * 0.7;
    for k in ((cam - REACH) / PUDDLES) as i32..=((cam + REACH) / PUDDLES) as i32 {
        let x = (k as f32 + 0.2 + 0.6 * hash(k)) * PUDDLES;
        if x < 60.0 || x > map.width - 60.0 || hash(k + 7919) > 0.72 {
            continue;
        }
        let wet = biomes.ground(x).wet;
        let winter = biome::weights(map, x)[Biome::Winter as usize];
        let full = ((wet - STANDS) / 0.4).clamp(0.0, 1.0) * (1.0 - 2.0 * winter).max(0.0);
        let half = (16.0 + 30.0 * hash(k + 104_729)) * full.sqrt();
        let (left, right) = (map.ground_height(x - half), map.ground_height(x + half));
        let level = left.min(right);
        // Water stands only where the ground is flat, and not in a pool that is there already.
        if full <= 0.02 || (left - right).abs() > 5.0 || (map.ground_height(x) - level).abs() > 4.0 || !on_earth(map, &world.water, Vec2::new(x, map.ground_height(x))) {
            continue;
        }
        puddle(&mut batch, map, (x, half, full), sky, &weather, t);
    }
    batch.write(&mut mesh);
}

/// A flat mirror in the ground: bright at its far edge, dark at the near one, with rings where drops fall.
fn puddle(batch: &mut Batch, map: &Map, (x, half, full): (f32, f32, f32), sky: Vec3, weather: &Weather, t: f32) {
    const PARTS: usize = 8;
    let shape = |i: usize| {
        let u = i as f32 / PARTS as f32 * 2.0 - 1.0;
        let at = x + u * half;
        let thick = (1.0 - u * u).sqrt() * (2.4 + 2.6 * full);
        (Vec2::new(at, map.ground_height(at) + 0.7), thick, u)
    };
    let shiver = 0.08 * (0.4 + weather.wind) * gust(weather.wind, x, t);
    for i in 0..PARTS {
        let ((a, da, ua), (b, db, ub)) = (shape(i), shape(i + 1));
        let bright = |u: f32| (sky * (1.0 + shiver * (u * 9.0 + t * 5.0).sin())).extend(0.62);
        let low = (sky * 0.22).extend(0.5);
        batch.quad([a - Vec2::Y * da, b - Vec2::Y * db, b, a], [[0.5, 0.5]; 4], [low, low, bright(ub), bright(ua)]);
    }
    if weather.rain < 0.05 {
        return;
    }
    // Each drop leaves a ring that widens and is gone.
    for n in 0..3 {
        let beat = t * (1.6 + 0.5 * n as f32) + x * 0.37 + n as f32 * 0.4;
        let (turn, age) = (beat.floor(), beat.fract());
        let u = hash(turn as i32 * 31 + n * 7 + x as i32) * 1.4 - 0.7;
        let at = Vec2::new(x + u * half, map.ground_height(x + u * half) - 1.0);
        let wide = (2.0 + 7.0 * age).min(half * 0.4);
        let c = (sky * 1.7).extend(0.55 * (1.0 - age) * weather.rain.min(1.0));
        batch.solid(at + Vec2::Y * 0.8, Vec2::new(wide * 2.0, 0.7), 0.0, c);
        batch.solid(at - Vec2::Y * 0.8, Vec2::new(wide * 1.4, 0.5), 0.0, c.with_w(c.w * 0.6));
    }
}
