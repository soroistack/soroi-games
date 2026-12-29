//! More plants than the sim knows of: flowers and ferns in the grass. Nothing here stops a bullet or a soldier. What stands still is merged into a
//! few meshes per stretch of map, with the leaf shader of `nature`. Client only.

use std::f32::consts::{FRAC_PI_2, TAU};

use bevy::prelude::*;
use fastrand::Rng;
use kickback_sim::{
    Event,
    biome::Biome,
    collapse::pick,
    map::Map,
    place::Place,
};

use crate::{
    Sim, SimEvent,
    camera::MainCamera,
    lighting::SceneLights,
    nature::{Foliage, Kind, LEAF, LeafData, LeafMaterial, WOOD, plant, sway, tear, vary},
    soldier_view::{rgb, tone},
    weather::{Daylight, Weather},
    z,
};

/// Width of the stretch of map that shares its meshes.
const CHUNK: f32 = 1200.0;
/// The shader bends a plant by its height over the middle of its mesh. A mesh of many plants must not bend, so it is
/// taken for a very tall one. Its leaves still shake.
const STILL: f32 = 1e7;
/// A blast tears the plants away this far around it.
const BLAST: f32 = 55.0;

// The meshes of a chunk, back to front.
const LOW: usize = 0;
const FRONT: usize = 1;
const DEPTHS: [f32; 2] = [z::BACKDROPS + 5.2, z::SOLDIERS + 1.1];

type Beds = Vec<[Foliage; 2]>;

pub struct FloraPlugin;

impl Plugin for FloraPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Update, (grow, shade).chain());
    }
}

/// One merged mesh, by the x where its chunk starts.
#[derive(Component)]
struct Bed(f32);

#[allow(clippy::too_many_arguments)]
fn grow(
    mut commands: Commands,
    sim: Res<Sim>,
    daylight: Res<Daylight>,
    weather: Res<Weather>,
    mut grown: Local<Option<(u64, u32)>>,
    old: Query<Entity, With<Bed>>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<LeafMaterial>>,
) {
    let map = &sim.0.map;
    let before = grown.replace((map.seed, map.revision));
    if before.is_some_and(|(seed, revision)| seed == map.seed && revision <= map.revision) {
        return;
    }
    for e in &old {
        commands.entity(e).despawn();
    }
    let mut rng = Rng::with_seed(map.seed ^ 0xF10A);
    let mut beds: Beds = (0..(map.width / CHUNK).ceil() as usize).map(|_| std::array::from_fn(|_| Foliage::default())).collect();
    let place = Place::of(map.seed);
    match place {
        Place::Hill | Place::Village => meadow(&mut beds, &mut rng, map),
        _ => {}
    }
    for (k, layers) in beds.into_iter().enumerate() {
        let from = k as f32 * CHUNK;
        for (mut f, depth) in layers.into_iter().zip(DEPTHS) {
            if f.pivot.is_empty() {
                continue;
            }
            stretch(&mut f);
            let mut data = LeafData::new(&daylight, &weather, STILL);
            // What earlier shells did, for a player who joins late.
            for h in map.hits.iter().filter(|h| h.radius > 10.0 && reaches(from, h.pos)) {
                tear(&mut data, h.pos, BLAST);
            }
            commands.spawn((Bed(from), Mesh2d(meshes.add(f.mesh())), MeshMaterial2d(materials.add(LeafMaterial { data })), Transform::from_xyz(0.0, 0.0, depth)));
        }
    }
}

/// A blast at `p` can hurt what grows in the chunk that starts at `from`.
fn reaches(from: f32, p: Vec2) -> bool {
    p.x > from - 100.0 && p.x < from + CHUNK + 100.0
}

/// The bounds of a mesh come from the points its pieces turn about, and a reed turns about its foot. Two empty pieces
/// widen them, so a bed is not culled while its tips are in view.
fn stretch(f: &mut Foliage) {
    let (lo, hi) = f.pivot.iter().fold((Vec2::MAX, Vec2::MIN), |(lo, hi), p| (lo.min(Vec2::new(p[0], p[1])), hi.max(Vec2::new(p[0], p[1]))));
    for at in [lo - 40.0, hi + Vec2::new(40.0, 90.0)] {
        f.piece(WOOD, 1.0, 0.0, at, &[(at, Vec3::Z, LinearRgba::BLACK); 3]);
    }
}

fn bed(beds: &mut Beds, layer: usize, x: f32) -> &mut Foliage {
    let k = ((x / CHUNK).max(0.0) as usize).min(beds.len() - 1);
    &mut beds[k][layer]
}

// ---- Where they grow.

fn walk(rng: &mut Rng, from: f32, to: f32, every: (f32, f32)) -> Vec<f32> {
    let mut out = Vec::new();
    let mut x = from + every.1 * rng.f32();
    while x < to {
        out.push(x);
        x += every.0 + (every.1 - every.0) * rng.f32();
    }
    out
}

/// Open ground: not in a house, a trench or a crater, and not too steep.
fn clear(map: &Map, x: f32) -> bool {
    let ground = |d: f32| map.ground_height(x + d);
    let rim = |way: f32| (1..=8).map(|k| ground(way * k as f32 * 20.0)).fold(f32::MIN, f32::max);
    (560.0..map.width - 560.0).contains(&x)
        && (ground(-15.0) - ground(15.0)).abs() < 22.0
        && rim(-1.0).min(rim(1.0)) - ground(0.0) < 18.0
        && !map.indoors(x)
}

/// Tufts of flowers and ferns in the grass.
fn meadow(beds: &mut Beds, rng: &mut Rng, map: &Map) {
    for x in walk(rng, 600.0, map.width - 600.0, (60.0, 170.0)) {
        let biome = pick(map, rng, x);
        let ferns = match biome {
            Biome::Autumn => 0.5,
            Biome::Marsh => 0.55,
            Biome::Winter => 0.35,
            Biome::Steppe => 0.12,
        };
        for _ in 0..2 + rng.usize(..5) {
            let x = x + 36.0 * sway(rng);
            if !clear(map, x) {
                continue;
            }
            let at = Vec2::new(x, map.ground_height(x) - 1.0);
            let tall = rng.f32();
            if rng.f32() < ferns {
                bed(beds, LOW, x).add(plant(rng, Kind::Fern, biome, 0.0).mesh, at);
            } else if rng.f32() < 0.25 {
                flowers(bed(beds, FRONT, x), rng, biome, at, 8.0 + 5.0 * tall);
            } else {
                flowers(bed(beds, LOW, x), rng, biome, at, 12.0 + 10.0 * tall);
            }
        }
    }
}

// ---- Small plants. All pieces of a stalk turn about its foot, so none of them comes off in the wind.

/// A leaf or petal from `at` along `dir`, on the stalk that stands at `foot`.
#[allow(clippy::too_many_arguments)]
fn blade(f: &mut Foliage, hold: f32, foot: Vec2, at: Vec2, dir: Vec2, long: f32, wide: f32, c: LinearRgba) {
    let (belly, side, n) = (at + dir * long * 0.45, dir.perp() * wide * 0.5, (dir * 0.4 + Vec2::Y * 0.25).extend(0.7));
    f.piece(LEAF, hold, 0.8, foot, &[(at, n, tone(c, 0.7)), (belly - side, n, tone(c, 0.9)), (at + dir * long, n, tone(c, 1.15)), (belly + side, n, c)]);
}

fn stem(f: &mut Foliage, hold: f32, foot: Vec2, top: Vec2, half: f32, c: LinearRgba) {
    let (w, n) = (Vec2::X * half, Vec3::new(0.2, 0.2, 0.8));
    f.piece(LEAF, hold, 0.4, foot, &[(foot - w, n, tone(c, 0.55)), (foot + w, n, tone(c, 0.65)), (top + w * 0.6, n, tone(c, 1.1)), (top - w * 0.6, n, c)]);
}

fn green(rng: &mut Rng, biome: Biome) -> LinearRgba {
    let c = match biome {
        Biome::Autumn => rgb(0.36, 0.4, 0.2),
        Biome::Winter => rgb(0.31, 0.25, 0.17),
        Biome::Steppe => rgb(0.5, 0.43, 0.24),
        Biome::Marsh => rgb(0.3, 0.41, 0.19),
    };
    vary(rng, c, 0.16)
}

/// A tuft of thin stalks with a bloom on each. In winter they are dry seed heads and red hips under snow.
fn flowers(f: &mut Foliage, rng: &mut Rng, biome: Biome, at: Vec2, tall: f32) {
    let hues = match biome {
        Biome::Autumn => [rgb(0.55, 0.42, 0.7), rgb(0.82, 0.64, 0.2), rgb(0.8, 0.78, 0.7)],
        Biome::Winter => [rgb(0.42, 0.3, 0.2), rgb(0.6, 0.13, 0.1), rgb(0.5, 0.38, 0.26)],
        Biome::Steppe => [rgb(0.48, 0.44, 0.68), rgb(0.78, 0.63, 0.28), rgb(0.66, 0.36, 0.34)],
        Biome::Marsh => [rgb(0.84, 0.69, 0.18), rgb(0.85, 0.84, 0.78), rgb(0.62, 0.33, 0.54)],
    };
    let hue = hues[rng.usize(..3)];
    for _ in 0..3 + rng.usize(..4) {
        let foot = at + Vec2::X * 8.0 * sway(rng);
        let top = foot + Vec2::new(4.0 * sway(rng), tall * (0.6 + 0.4 * rng.f32()));
        let (hold, leaf) = (0.15 + 0.85 * rng.f32(), green(rng, biome));
        stem(f, hold, foot, top, 0.55, leaf);
        for side in [-1.0, 1.0] {
            let dir = Vec2::from_angle(FRAC_PI_2 - side * (0.6 + 0.4 * rng.f32()));
            blade(f, hold, foot, foot.lerp(top, 0.15 + 0.35 * rng.f32()), dir, tall * 0.34, 1.6, leaf);
        }
        let (petal, r, turn) = (vary(rng, hue, 0.16), 2.2 + 1.1 * rng.f32(), TAU * rng.f32());
        for k in 0..5 {
            blade(f, hold, foot, top, Vec2::from_angle(turn + k as f32 / 5.0 * TAU), r, r * 0.8, petal);
        }
        let heart = if biome == Biome::Winter { rgb(0.7, 0.73, 0.8) } else { rgb(0.62, 0.42, 0.13) };
        let lift = if biome == Biome::Winter { r * 0.6 } else { 0.0 };
        blade(f, hold, foot, top + Vec2::new(-r * 0.45, lift), Vec2::X, r * 0.9, r * 0.7, heart);
    }
}

// ---- Each frame.

/// Gives the beds the light of the day and of the brightest lamp in view, and tears them where a blast went off.
fn shade(
    daylight: Res<Daylight>,
    weather: Res<Weather>,
    scene: Res<SceneLights>,
    camera: Single<(&Transform, &Projection), With<MainCamera>>,
    mut events: MessageReader<SimEvent>,
    beds: Query<(&Bed, &MeshMaterial2d<LeafMaterial>)>,
    mut materials: ResMut<Assets<LeafMaterial>>,
) {
    let blasts: Vec<Vec2> = events.read().filter_map(|SimEvent(e)| if let Event::Explosion { pos, .. } = *e { Some(pos) } else { None }).collect();
    let Projection::Orthographic(o) = camera.1 else { return };
    let (eye, half) = (camera.0.translation.truncate(), o.area.width() * 0.5);
    for (bed, material) in &beds {
        let Some(now) = materials.get(&material.0).map(|m| m.data) else { continue };
        let mut data = LeafData::new(&daylight, &weather, STILL);
        (data.holes, data.light) = (now.holes, now.light);
        for &at in blasts.iter().filter(|at| reaches(bed.0, **at)) {
            tear(&mut data, at, BLAST);
        }
        let near = Vec2::new(eye.x.clamp(bed.0, bed.0 + CHUNK), eye.y);
        if (near.x - eye.x).abs() < half {
            let lamp = scene.brightest::<1>(near)[0].filter(|l| l.0.distance(near) < l.1 + half);
            data.light = lamp.map_or([Vec4::ZERO; 2], |(at, r, c)| [Vec4::new(at.x.round(), at.y.round(), r, 0.0), ((c * 10.0).round() / 10.0).extend(0.0)]);
        }
        if data != now
            && let Some(mut m) = materials.get_mut(&material.0)
        {
            m.data = data;
        }
    }
}
