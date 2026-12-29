//! The ground tells the season and answers to feet: deep snow with tracks, spring mud with footprints and new flowers,
//! and drifts of autumn leaves. Client only.

use std::collections::HashMap;
use std::f32::consts::{PI, TAU};

use bevy::{camera::visibility::NoFrustumCulling, prelude::*};
use kickback_sim::{PlayerId, World as SimWorld, biome::{self, Biome}, map::Map, water::water_at};

use super::{Sound, Stir, Voice, view};
use crate::{
    Sim,
    camera::MainCamera,
    fixtures::open,
    fx::{Batch, empty_mesh, srgb, tone},
    lighting::{PropMaterial, WritesDepth},
    litter::Shed,
    terrain::stroke,
    weather::{Weather, gust},
    z,
};

pub struct SeasonsPlugin;

impl Plugin for SeasonsPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Ground>().add_systems(Startup, setup).add_systems(Update, (place, blasts, feet, sway, draw).chain());
    }
}

const FLAT: [[f32; 2]; 4] = [[0.5, 0.5]; 4];
/// Width of a column of snow.
const COLUMN: f32 = 4.0;
/// A hit that digs at least this wide is a blast, not a bullet.
const BLAST: f32 = 18.0;
/// A soldier leaves a footstep each time he went this far.
const PACE: f32 = 26.0;
const MAX_PRINTS: usize = 110;
const MAX_BITS: usize = 170;

/// Which of the two meshes: behind the soldiers or in front of their feet.
#[derive(Component, Clone, Copy, PartialEq)]
enum Side {
    Behind,
    Front,
}

#[derive(Clone, Copy, PartialEq)]
enum Kind {
    Grass,
    Snowdrop,
    Marigold,
    Catkin,
    Aster,
    Mushroom,
}

struct Plant {
    x: f32,
    kind: Kind,
    bend: f32,
    swing: f32,
    seed: f32,
}

/// Fallen leaves the wind piled up.
struct Drift {
    x: f32,
    half: f32,
    high: f32,
    /// What is left of it, 0..1.
    left: f32,
    seed: f32,
}

struct Print {
    at: Vec2,
    way: f32,
    age: f32,
}

/// Snow powder or a drop of mud in the air.
struct Bit {
    pos: Vec2,
    vel: Vec2,
    long: f32,
    angle: f32,
    spin: f32,
    size: f32,
    color: Vec4,
    age: f32,
    life: f32,
    /// How fast it falls: powder floats.
    weight: f32,
}

#[derive(Resource, Default)]
struct Ground {
    seed: Option<u64>,
    revision: u32,
    hits: usize,
    measure_in: f32,
    plants: Vec<Plant>,
    drifts: Vec<Drift>,
    prints: Vec<Print>,
    bits: Vec<Bit>,
    /// How deep the snow can lie on each column, and the share of it that lies there now.
    deep: Vec<f32>,
    snow: Vec<f32>,
    /// Where each soldier was last seen, and how far he went since his last footstep.
    paces: HashMap<PlayerId, (f32, f32)>,
}

impl Ground {
    fn bit(&mut self, bit: Bit) {
        if self.bits.len() < MAX_BITS {
            self.bits.push(bit);
        }
    }

    /// Presses the snow down to `to` round x.
    fn press(&mut self, x: f32, half: f32, to: f32) {
        let last = self.snow.len() as f32 - 1.0;
        if last < 0.0 {
            return;
        }
        let (from, until) = (((x - half) / COLUMN).clamp(0.0, last) as usize, ((x + half) / COLUMN).clamp(0.0, last) as usize);
        for s in &mut self.snow[from..=until] {
            *s = s.min(to);
        }
    }
}

fn setup(mut commands: Commands, mut meshes: ResMut<Assets<Mesh>>, mut props: ResMut<Assets<PropMaterial>>) {
    for (side, z) in [(Side::Behind, z::SOLDIERS - 3.0), (Side::Front, z::SOLDIERS + 1.5)] {
        commands.spawn((
            side,
            Mesh2d(meshes.add(empty_mesh())),
            MeshMaterial2d(props.add(PropMaterial { base: ColorMaterial::default(), extension: WritesDepth {} })),
            Transform::from_xyz(0.0, 0.0, z),
            NoFrustumCulling,
        ));
    }
}

fn rand(a: f32, b: f32) -> f32 {
    a + (b - a) * fastrand::f32()
}

fn wet(world: &SimWorld, x: f32) -> bool {
    !world.water.is_empty() && water_at(&world.map, &world.water, x).is_some_and(|top| top > world.map.ground_height(x) + 1.0)
}

/// How deep the snow can lie on each column: thin on slopes, none under a roof, on ice or water.
fn blanket(world: &SimWorld) -> Vec<f32> {
    let map = &world.map;
    (0..(map.width / COLUMN) as usize)
        .map(|i| {
            let x = (i as f32 + 0.5) * COLUMN;
            let winter = biome::weights(map, x)[Biome::Winter as usize];
            if winter < 0.05 || map.indoors(x) || world.water.get((x / map.ground_step).round() as usize).is_some_and(|d| *d > 1.0) {
                return 0.0;
            }
            let slope = (map.ground_height(x + 10.0) - map.ground_height(x - 10.0)).abs() / 20.0;
            let waves = 6.4 + 1.5 * (x * 0.021).sin() + 0.9 * (x * 0.057 + 1.7).sin() + 0.35 * (x * 0.19).sin();
            waves * winter * (1.15 - slope).clamp(0.0, 1.0)
        })
        .collect()
}

/// Sets up the ground of a new map, and measures the snow again when the map changed.
fn place(sim: Res<Sim>, time: Res<Time>, mut ground: ResMut<Ground>) {
    let world = &sim.0;
    let map = &world.map;
    if ground.seed == Some(map.seed) && ground.hits <= map.hits.len() {
        ground.measure_in -= time.delta_secs();
        if ground.revision != map.revision && ground.measure_in <= 0.0 {
            ground.revision = map.revision;
            ground.measure_in = 1.2;
            ground.deep = blanket(world);
        }
        return;
    }
    let mut rng = fastrand::Rng::with_seed(map.seed ^ 0x5EA5_0A);
    let deep = blanket(world);
    let mut out = Ground { seed: Some(map.seed), revision: map.revision, snow: vec![1.0; deep.len()], deep, ..default() };

    let mut x = 700.0;
    while x < map.width - 700.0 {
        x += 16.0 + rng.f32() * 46.0;
        let w = biome::weights(map, x);
        let (autumn, marsh) = (w[Biome::Autumn as usize], w[Biome::Marsh as usize]);
        if rng.f32() > autumn * 0.45 + marsh * 0.95 || !open(map, x, 6.0) || wet(world, x) {
            continue;
        }
        let r = rng.f32();
        let kind = if marsh > autumn {
            if r < 0.5 { Kind::Grass } else if r < 0.72 { Kind::Snowdrop } else if r < 0.93 { Kind::Marigold } else { Kind::Catkin }
        } else if r < 0.45 {
            Kind::Aster
        } else if r < 0.7 {
            Kind::Mushroom
        } else {
            Kind::Grass
        };
        out.plants.push(Plant { x, kind, bend: 0.0, swing: 0.0, seed: rng.f32() * 40.0 });
    }

    // The wind piles leaves up at walls and crates, and in hollows.
    let sheltered = map.backdrops.iter().chain(&map.covers).flat_map(|(lo, hi)| [lo.x - 20.0, hi.x + 20.0]);
    let mut spots: Vec<f32> = sheltered.collect();
    let mut x = 800.0;
    while x < map.width - 800.0 {
        x += 90.0 + rng.f32() * 260.0;
        let dip = map.ground_height(x - 40.0) + map.ground_height(x + 40.0) - 2.0 * map.ground_height(x);
        if dip > 6.0 || rng.f32() < 0.3 {
            spots.push(x);
        }
    }
    for x in spots {
        let autumn = biome::weights(map, x)[Biome::Autumn as usize];
        if x > 500.0 && x < map.width - 500.0 && rng.f32() < autumn * 0.8 && !map.indoors(x) && !wet(world, x) {
            out.drifts.push(Drift { x, half: 13.0 + rng.f32() * 19.0, high: 5.0 + rng.f32() * 6.0, left: 1.0, seed: rng.f32() * 40.0 });
        }
    }
    *ground = out;
}

/// What the blasts since the last frame did to the ground. Who joins late gets the whole round at once.
fn blasts(sim: Res<Sim>, stir: Res<Stir>, mut ground: ResMut<Ground>, mut shed: MessageWriter<Shed>) {
    let map = &sim.0.map;
    let ground = &mut *ground;
    let live = map.hits.len() - ground.hits.min(map.hits.len()) < 40;
    for hit in map.hits.iter().skip(ground.hits).filter(|h| h.radius >= BLAST) {
        let near_ground = hit.pos.y - map.ground_height(hit.pos.x) < 90.0;
        if !near_ground {
            continue;
        }
        ground.plants.retain(|p| (p.x - hit.pos.x).abs() > hit.radius);
        ground.press(hit.pos.x, hit.radius * 1.15, 0.0);
        ground.press(hit.pos.x, hit.radius * 1.9, 0.6);
    }
    ground.hits = map.hits.len();
    if !live {
        return;
    }
    for &b in &stir.blasts {
        if (b.y - map.ground_height(b.x)).abs() > 160.0 {
            continue;
        }
        for d in ground.drifts.iter_mut().filter(|d| (d.x - b.x).abs() < 210.0 && d.left > 0.1) {
            for _ in 0..(d.left * 12.0) as usize {
                let at = Vec2::new(d.x + rand(-d.half, d.half), map.ground_height(d.x) + rand(2.0, 7.0));
                let away = (at - b).normalize_or(Vec2::Y);
                shed.write(Shed { at, vel: away * rand(60.0, 240.0) + Vec2::Y * rand(50.0, 170.0), color: leaf_color(fastrand::f32()).truncate() });
            }
            d.left *= 0.25;
        }
        // The shock shakes powder off the snow around.
        for _ in 0..18 {
            let x = b.x + rand(-190.0, 190.0);
            if snow_at(ground, x) > 2.5 {
                let away = (x - b.x).signum();
                ground.bit(powder(Vec2::new(x, map.ground_height(x) + 5.0), Vec2::new(away * rand(20.0, 90.0), rand(25.0, 95.0)), rand(2.0, 4.6)));
            }
        }
    }
}

fn snow_at(ground: &Ground, x: f32) -> f32 {
    let i = (x / COLUMN).max(0.0) as usize;
    ground.deep.get(i).zip(ground.snow.get(i)).map_or(0.0, |(d, s)| d * s)
}

fn powder(pos: Vec2, vel: Vec2, size: f32) -> Bit {
    Bit { pos, vel, long: 0.0, angle: 0.0, spin: 0.0, size, color: srgb(0.72, 0.78, 0.86).with_w(0.5), age: 0.0, life: rand(0.5, 1.1), weight: 85.0 }
}

/// Footsteps: tracks in the snow, prints in the mud, leaves that fly up, and the sound of each.
fn feet(sim: Res<Sim>, time: Res<Time>, camera: Single<(&Transform, &Projection), With<MainCamera>>, mut ground: ResMut<Ground>, mut voices: MessageWriter<Voice>, mut shed: MessageWriter<Shed>) {
    let dt = time.delta_secs().min(0.05);
    let world = &sim.0;
    let map = &world.map;
    let (mid, half) = view(*camera);
    let ground = &mut *ground;
    ground.paces.retain(|id, _| world.soldiers.iter().any(|s| s.id == *id));
    for s in &world.soldiers {
        let x = s.pos.x;
        let (last, gone) = ground.paces.entry(s.id).or_insert((x, 0.0));
        let went = (x - *last).abs();
        *last = x;
        let on_earth = s.alive && s.grounded && (s.pos.y - map.ground_height(x)).abs() < 5.0;
        if !on_earth || went > 60.0 {
            continue;
        }
        *gone += went;
        let step = *gone > PACE;
        if step {
            *gone = 0.0;
        }
        let low = s.prone || s.slide_left > 0.0;
        ground.press(x, if low { 19.0 } else { 4.0 }, if low { 0.3 } else { 0.42 });
        if (x - mid).abs() > half + 200.0 {
            continue;
        }
        let run = s.vel.x.abs();
        for d in ground.drifts.iter_mut().filter(|d| (d.x - x).abs() < d.half && d.left > 0.12 && run > 70.0) {
            d.left -= dt * 0.55;
            if fastrand::f32() < dt * 26.0 {
                let at = s.pos + Vec2::new(rand(-6.0, 6.0), rand(1.0, 6.0));
                shed.write(Shed { at, vel: Vec2::new(s.vel.x * rand(0.2, 0.7), rand(35.0, 120.0)), color: leaf_color(fastrand::f32()).truncate() });
            }
        }
        if !step {
            continue;
        }
        let loud = 0.16 + 0.24 * (run / 220.0).min(1.0);
        let w = biome::weights(map, x);
        let mud = map.mud_at(x);
        let mut sound = |kind: Sound, volume: f32| {
            voices.write(Voice { kind, pos: s.pos, volume });
        };
        let foot = s.pos + Vec2::X * if fastrand::bool() { 3.0 } else { -3.0 };
        if snow_at(ground, x) > 0.8 {
            sound(Sound::SnowStep, loud);
            if run > 110.0 {
                for _ in 0..3 {
                    ground.bit(powder(foot + Vec2::Y * 2.0, Vec2::new(s.vel.x * rand(0.1, 0.55), rand(20.0, 75.0)), rand(1.6, 3.6)));
                }
            }
        } else if mud > 1.0 && !wet(world, x) {
            sound(Sound::MudStep, loud);
            if ground.prints.len() >= MAX_PRINTS {
                ground.prints.remove(0);
            }
            ground.prints.push(Print { at: Vec2::new(foot.x, map.ground_height(foot.x)), way: if s.facing < 0.0 { -1.0 } else { 1.0 }, age: 0.0 });
            if run > 90.0 {
                for _ in 0..4 {
                    ground.bit(Bit { pos: foot + Vec2::Y, vel: Vec2::new(s.vel.x * rand(-0.2, 0.6), rand(50.0, 135.0)), long: 1.0, angle: 0.0, spin: 0.0, size: rand(0.8, 1.9), color: srgb(0.15, 0.115, 0.08), age: 0.0, life: 1.4, weight: 420.0 });
                }
            }
        } else if w[Biome::Autumn as usize] > 0.5 && !map.indoors(x) {
            sound(Sound::LeafStep, loud * if ground.drifts.iter().any(|d| (d.x - x).abs() < d.half) { 1.0 } else { 0.4 });
        }
    }
}

/// Plants swing in the wind and make way for legs, bits fly, prints fade and new snow fills the tracks.
fn sway(sim: Res<Sim>, time: Res<Time>, weather: Res<Weather>, camera: Single<(&Transform, &Projection), With<MainCamera>>, mut ground: ResMut<Ground>) {
    let (dt, t) = (time.delta_secs().min(0.033), time.elapsed_secs());
    let map = &sim.0.map;
    let (mid, half) = view(*camera);
    let seen = |x: f32| (x - mid).abs() < half + 60.0;
    let ground = &mut *ground;
    let legs: Vec<(f32, f32)> = sim.0.soldiers.iter().filter(|s| s.alive && seen(s.pos.x) && s.pos.y - map.ground_height(s.pos.x) < 40.0).map(|s| (s.pos.x, s.vel.x)).collect();
    // Which way and how hard the nearest legs push at x. A positive bend leans left, like an angle.
    let push = |x: f32, reach: f32| {
        legs.iter().filter(|l| (l.0 - x).abs() < reach).map(|&(at, vel)| {
            let side = if vel.abs() > 30.0 { vel.signum() } else { (x - at).signum() };
            -side * (1.0 - (at - x).abs() / reach)
        }).sum::<f32>().clamp(-1.0, 1.0)
    };
    for p in ground.plants.iter_mut().filter(|p| seen(p.x)) {
        let wind = gust(weather.wind, p.x, t);
        let want = -0.2 * wind - 0.08 * wind * (t * 4.1 + p.seed).sin() + 1.25 * push(p.x, 11.0);
        p.swing += ((want - p.bend) * 90.0 - p.swing * 8.0) * dt;
        p.bend += p.swing * dt;
    }
    ground.prints.retain_mut(|p| {
        p.age += dt;
        p.age < 45.0
    });
    let wind = weather.wind;
    ground.bits.retain_mut(|b| {
        b.age += dt;
        b.vel.y -= b.weight * dt;
        let drag = if b.weight < 100.0 { 2.8 } else { 0.5 };
        b.vel.x += (wind * 40.0 - b.vel.x) * (drag * dt * 0.6).min(1.0);
        b.vel.y -= b.vel.y * (drag * dt).min(1.0);
        b.pos += b.vel * dt;
        b.angle += b.spin * dt;
        let floor = map.ground_height(b.pos.x) + 0.8;
        if b.pos.y < floor {
            return false;
        }
        b.age < b.life
    });
    if weather.snow > 0.05 {
        let fill = dt * 0.007 * weather.snow;
        ground.snow.iter_mut().for_each(|s| *s = (*s + fill).min(1.0));
    }
}

fn leaf_color(r: f32) -> Vec4 {
    let own = [(0.72, 0.33, 0.1), (0.6, 0.19, 0.08), (0.76, 0.52, 0.16), (0.42, 0.26, 0.12), (0.66, 0.42, 0.12)][((r * 5.0) as usize).min(4)];
    srgb(own.0, own.1, own.2)
}

fn draw(sim: Res<Sim>, camera: Single<(&Transform, &Projection), With<MainCamera>>, ground: Res<Ground>, sides: Query<(&Side, &Mesh2d)>, mut meshes: ResMut<Assets<Mesh>>) {
    let map = &sim.0.map;
    let (mid, half) = view(*camera);
    let seen = |x: f32| (x - mid).abs() < half + 90.0;
    let (mut behind, mut front) = (Batch::default(), Batch::default());
    for d in ground.drifts.iter().filter(|d| seen(d.x) && d.left > 0.08) {
        draw_drift(&mut behind, map, d);
    }
    for p in ground.prints.iter().filter(|p| seen(p.at.x)) {
        draw_print(&mut front, p);
    }
    for p in ground.plants.iter().filter(|p| seen(p.x)) {
        draw_plant(&mut behind, Vec2::new(p.x, map.ground_height(p.x) - 0.5), p);
    }
    draw_snow(&mut front, map, &ground, (mid - half - 20.0, mid + half + 20.0));
    for b in ground.bits.iter().filter(|b| seen(b.pos.x)) {
        let k = 1.0 - b.age / b.life;
        if b.long > 0.0 {
            front.quad(stroke(b.pos, b.pos - b.vel * 0.018, b.size), FLAT, [b.color; 4]);
        } else {
            let (x, y) = (Vec2::X * b.size * (1.7 - k), Vec2::Y * b.size * (1.5 - k));
            let clear = b.color.with_w(0.0);
            let full = b.color.with_w(b.color.w * k);
            for (p, q) in [(x, y), (y, -x), (-x, -y), (-y, x)] {
                front.quad([b.pos, b.pos + p, b.pos + (p + q) * 0.72, b.pos + q], FLAT, [full, clear, clear, clear]);
            }
        }
    }
    let mut batches = [Some(behind), Some(front)];
    for (side, mesh) in &sides {
        if let Some(batch) = batches[*side as usize].take()
            && let Some(mut mesh) = meshes.get_mut(mesh)
        {
            batch.write(&mut mesh);
        }
    }
}

/// A long leaf that rises from the stem and hangs down at its end.
fn blade(batch: &mut Batch, root: Vec2, angle: f32, long: f32, wide: f32, droop: f32, c: Vec4) {
    let side = if angle.cos() < 0.0 { -1.0 } else { 1.0 };
    let mid = root + Vec2::from_angle(angle) * long * 0.5;
    let tip = mid + Vec2::from_angle(angle - side * droop) * long * 0.55;
    let (u, v) = ((mid - root).normalize_or(Vec2::X).perp() * side, (tip - mid).normalize_or(Vec2::X).perp() * side);
    batch.quad([root - u * wide * 0.25, mid - v * wide * 0.5, mid + v * wide * 0.5, root + u * wide * 0.25], FLAT, [tone(c, 0.6), tone(c, 0.8), tone(c, 1.2), tone(c, 0.85)]);
    batch.quad([mid - v * wide * 0.5, tip, tip, mid + v * wide * 0.5], FLAT, [tone(c, 0.75), tone(c, 0.9), c, tone(c, 1.15)]);
}

fn draw_plant(batch: &mut Batch, foot: Vec2, p: &Plant) {
    let r = |k: usize| (p.seed * (1.7 + k as f32 * 0.61)).fract();
    let up = PI * 0.5 + p.bend;
    let green = srgb(0.26, 0.42, 0.14).lerp(srgb(0.4, 0.5, 0.18), r(0));
    match p.kind {
        Kind::Grass => {
            for k in 0..7 {
                let from = foot + Vec2::X * (k as f32 - 3.0) * 1.3;
                let a = up + (3.0 - k as f32) * 0.13;
                blade(batch, from, a, 9.0 + 8.0 * r(k), 1.3, 0.5, tone(green, 0.75 + 0.35 * r(k + 9)));
            }
        }
        Kind::Snowdrop => {
            let white = srgb(0.86, 0.88, 0.84);
            for k in 0..3 + (r(1) * 3.0) as usize {
                let from = foot + Vec2::X * (k as f32 * 3.4 - 6.0 + 2.0 * r(k + 2));
                let top = from + Vec2::from_angle(up + 0.2 * (r(k + 4) - 0.5)) * (8.0 + 2.5 * r(k + 3));
                blade(batch, from, up + 0.35, 7.5, 1.0, 0.3, tone(green, 0.8));
                blade(batch, from, up - 0.35, 6.5, 1.0, 0.3, green);
                batch.quad(stroke(from, top, 0.6), FLAT, [tone(green, 0.9); 4]);
                // The bell hangs from a small hook.
                let bell = top + Vec2::new(1.5, -0.6);
                batch.quad(stroke(top, bell, 0.5), FLAT, [green; 4]);
                batch.quad([bell + Vec2::new(-1.2, -2.9), bell + Vec2::new(1.2, -2.9), bell + Vec2::new(0.5, 0.0), bell + Vec2::new(-0.5, 0.0)], FLAT, [tone(white, 0.72), white, white, tone(white, 0.8)]);
            }
        }
        Kind::Marigold => {
            let gold = srgb(0.9, 0.68, 0.08);
            for k in 0..4 {
                let side = if k % 2 == 0 { 1.0 } else { -1.0 };
                blade(batch, foot, up - side * (0.6 + 0.35 * r(k)), 7.0 + 2.0 * r(k + 3), 4.6, 0.8, tone(green, 0.65 + 0.2 * r(k + 6)));
            }
            for k in 0..3 {
                let head = foot + Vec2::from_angle(up + (k as f32 - 1.0) * 0.5) * (8.0 + 2.5 * r(k + 5));
                batch.quad(stroke(foot, head, 0.7), FLAT, [tone(green, 0.8); 4]);
                for j in 0..5 {
                    let a = j as f32 / 5.0 * TAU + r(k);
                    let ray = Vec2::new(a.cos(), a.sin() * 0.6);
                    let across = Vec2::new(-a.sin(), a.cos() * 0.6) * 0.95;
                    batch.quad([head, head + ray * 1.3 - across, head + ray * 2.4, head + ray * 1.3 + across], FLAT, [tone(gold, 0.7), gold, tone(gold, 1.15), gold]);
                }
            }
        }
        Kind::Catkin => {
            // A young willow: thin rods with furry buds.
            let bark = srgb(0.3, 0.2, 0.13);
            for k in 0..4 {
                let a = up + (k as f32 - 1.5) * 0.24;
                let mid = foot + Vec2::from_angle(a) * (15.0 + 5.0 * r(k));
                let tip = mid + Vec2::from_angle(a + 0.5 * p.bend + (k as f32 - 1.5) * 0.1) * (13.0 + 6.0 * r(k + 2));
                batch.quad(stroke(foot, mid, 1.3), FLAT, [tone(bark, 0.7), tone(bark, 0.7), bark, bark]);
                batch.quad(stroke(mid, tip, 0.8), FLAT, [bark; 4]);
                for j in 0..5 {
                    let bud = mid.lerp(tip, 0.1 + 0.2 * j as f32) + Vec2::X * if j % 2 == 0 { 1.1 } else { -1.1 };
                    let fur = srgb(0.68, 0.67, 0.6);
                    batch.quad([bud - Vec2::Y * 1.4, bud + Vec2::new(0.9, 0.0), bud + Vec2::Y * 1.7, bud - Vec2::X * 0.9], FLAT, [tone(fur, 0.6), fur, tone(fur, 1.2), tone(fur, 0.8)]);
                }
            }
        }
        Kind::Aster => {
            let petal = if r(1) < 0.6 { srgb(0.5, 0.36, 0.62) } else { srgb(0.68, 0.6, 0.72) };
            for k in 0..4 {
                let head = foot + Vec2::from_angle(up + (k as f32 - 1.5) * 0.28) * (12.0 + 6.0 * r(k));
                batch.quad(stroke(foot, head, 0.7), FLAT, [tone(green, 0.6); 4]);
                blade(batch, foot.lerp(head, 0.5), up + if k % 2 == 0 { 0.8 } else { -0.8 }, 4.5, 1.2, 0.6, tone(green, 0.7));
                for j in 0..8 {
                    let a = j as f32 / 8.0 * TAU;
                    let ray = Vec2::new(a.cos(), a.sin() * 0.7);
                    batch.quad(stroke(head + ray * 0.6, head + ray * 2.6, 0.9), FLAT, [tone(petal, 0.75), tone(petal, 1.1), petal, tone(petal, 0.75)]);
                }
                batch.solid(head, Vec2::splat(1.5), 0.6, srgb(0.72, 0.52, 0.14));
            }
        }
        Kind::Mushroom => {
            let cap = if r(1) < 0.4 { srgb(0.6, 0.12, 0.07) } else { srgb(0.45, 0.28, 0.14) };
            for k in 0..2 + (r(2) * 2.0) as usize {
                let size = 0.7 + 0.6 * r(k + 3);
                let from = foot + Vec2::X * (k as f32 * 5.5 - 5.0);
                let top = from + Vec2::from_angle(PI * 0.5 + p.bend * 0.3) * 5.0 * size;
                let stem = srgb(0.68, 0.62, 0.5);
                batch.quad(stroke(from, top, 1.9 * size), FLAT, [tone(stem, 0.6), tone(stem, 0.8), stem, tone(stem, 0.75)]);
                let edge = |x: f32, y: f32| top + Vec2::new(x, y) * size;
                batch.quad([edge(-3.9, -0.4), edge(3.9, -0.4), edge(2.8, 1.7), edge(-2.8, 1.7)], FLAT, [tone(cap, 0.55), tone(cap, 0.65), tone(cap, 1.1), tone(cap, 0.9)]);
                batch.quad([edge(-2.8, 1.7), edge(2.8, 1.7), edge(1.2, 2.8), edge(-1.2, 2.8)], FLAT, [tone(cap, 0.9), tone(cap, 1.1), tone(cap, 1.4), tone(cap, 1.2)]);
            }
        }
    }
}

fn draw_drift(batch: &mut Batch, map: &Map, d: &Drift) {
    // Leaves slide off a steep side.
    let holds = |x: f32| {
        let slope = (map.ground_height(d.x + x + 7.0) - map.ground_height(d.x + x - 7.0)).abs() / 14.0;
        ((0.75 - slope) / 0.35).clamp(0.0, 1.0)
    };
    let pile = |x: f32| {
        let u = x / d.half;
        map.ground_height(d.x + x) + d.high * d.left * (1.0 - u * u).max(0.0) * holds(x)
    };
    let dark = srgb(0.2, 0.11, 0.05);
    let parts = 6;
    for k in 0..parts {
        let [a, b] = [k, k + 1].map(|k| (k as f32 / parts as f32 * 2.0 - 1.0) * d.half);
        if holds(a) + holds(b) == 0.0 {
            continue;
        }
        let low = |x: f32| Vec2::new(d.x + x, map.ground_height(d.x + x) - 1.5);
        batch.quad([low(a), low(b), Vec2::new(d.x + b, pile(b)), Vec2::new(d.x + a, pile(a))], FLAT, [dark, dark, tone(dark, 1.9), tone(dark, 1.9)]);
    }
    let count = (d.half * 1.5 * (0.35 + 0.65 * d.left)) as usize;
    for k in 0..count {
        let r = |j: f32| ((d.seed + k as f32) * (0.618 + j * 0.377)).fract();
        let x = (r(0.0) * 2.0 - 1.0) * d.half * 0.98;
        if holds(x) == 0.0 {
            continue;
        }
        let base = map.ground_height(d.x + x);
        let y = base + (pile(x) - base) * r(1.0).sqrt() + 0.6;
        let turn = Vec2::from_angle((r(2.0) - 0.5) * 1.6) * (2.1 + 1.6 * r(3.0));
        let across = turn.perp() * 0.5;
        let c = tone(leaf_color(r(4.0)), 0.5 + 0.45 * (y - base) / (d.high + 0.1));
        let at = Vec2::new(d.x + x, y);
        batch.quad([at - turn, at - across, at + turn, at + across], FLAT, [tone(c, 0.7), tone(c, 0.85), c, tone(c, 1.2)]);
    }
}

/// The print of a boot that fills with dark water.
fn draw_print(batch: &mut Batch, p: &Print) {
    let fade = ((45.0 - p.age) / 12.0).min(1.0);
    let fill = (p.age / 5.0).min(1.0);
    let at = |x: f32, y: f32| p.at + Vec2::new(x * p.way, y);
    let dark = srgb(0.07, 0.05, 0.035).with_w(0.85 * fade);
    let sky = srgb(0.36, 0.39, 0.42).with_w(0.55 * fade * fill);
    let clear = sky.with_w(0.0);
    batch.quad([at(-3.6, -1.7), at(3.4, -1.7), at(4.2, 0.5), at(-4.0, 0.5)], FLAT, [dark; 4]);
    batch.quad([at(-3.0, -0.9), at(2.8, -0.9), at(3.2, 0.1), at(-3.2, 0.1)], FLAT, [clear, sky, sky, clear]);
    let rim = srgb(0.3, 0.23, 0.15).with_w(0.8 * fade);
    batch.quad([at(3.4, -0.4), at(5.4, -0.2), at(5.2, 1.0), at(4.0, 1.1)], FLAT, [rim; 4]);
}

/// The blanket of snow in front of the feet, with a bright soft edge.
fn draw_snow(batch: &mut Batch, map: &Map, ground: &Ground, (from, to): (f32, f32)) {
    let columns = ground.deep.len().min(ground.snow.len());
    if columns < 2 {
        return;
    }
    let first = (from / COLUMN).max(0.0) as usize;
    let last = ((to / COLUMN).max(0.0) as usize).min(columns - 1);
    let (low, mid, edge) = (srgb(0.4, 0.47, 0.58), srgb(0.62, 0.69, 0.79), srgb(0.86, 0.9, 0.95));
    let top = |i: usize| {
        // The edges of a track are round.
        let around = |j: usize| ground.deep[j] * ground.snow[j];
        let deep = around(i) * 0.5 + (around(i.saturating_sub(1)) + around((i + 1).min(columns - 1))) * 0.25;
        let x = (i as f32 + 0.5) * COLUMN;
        (Vec2::new(x, map.ground_height(x)), deep)
    };
    let mut last_top = None;
    for i in first..=last {
        let now = top(i);
        if let Some((p, deep)) = last_top.replace(now) {
            let (q, next): (Vec2, f32) = now;
            if deep < 0.3 && next < 0.3 {
                continue;
            }
            // The side of a track that faces the sky is brighter than the other one.
            let light = 1.0 + ((next - deep) * 0.09).clamp(-0.22, 0.14);
            let at = |p: Vec2, h: f32| p + Vec2::Y * h;
            let (bright, body) = (tone(edge, light), tone(mid, light));
            let lip = |h: f32| (h - 1.5).max(h * 0.4);
            batch.quad([at(p, -1.2), at(q, -1.2), at(q, lip(next)), at(p, lip(deep))], FLAT, [low, low, body, body]);
            batch.quad([at(p, lip(deep)), at(q, lip(next)), at(q, next), at(p, deep)], FLAT, [body, body, bright, bright]);
        }
    }
}
