//! What a blast leaves round its hole: earth thrown up on both rims, clods, and water that gathers at the bottom.
//! One mesh for each hole, built again only when the ground under it changes.

use std::collections::VecDeque;

use bevy::prelude::*;
use kickback_sim::{
    biome::{self, Biome},
    map::Map,
};

use crate::{
    Sim,
    fx::{Batch, empty_mesh, tone},
    lighting::{PropMaterial, WritesDepth},
    terrain::Wet,
    trench_view::earth,
    z,
};

/// In front of the ground, behind who stands on it.
const DEPTH: f32 = z::SPLATS + 0.6;
/// The oldest holes lose their heaps first.
const MOST: usize = 60;
const PLAIN: [[f32; 2]; 4] = [[0.5, 0.5]; 4];

struct Hole {
    x: f32,
    /// Half its width.
    reach: f32,
    drawn: Option<Entity>,
}

#[derive(Resource, Default)]
struct Holes {
    map: Option<(u64, usize)>,
    hits: usize,
    wet: bool,
    all: VecDeque<Hole>,
}

pub struct ShellHolesPlugin;

impl Plugin for ShellHolesPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Holes>().add_systems(Update, dress);
    }
}

fn dress(
    mut commands: Commands,
    sim: Res<Sim>,
    wet: Res<Wet>,
    mut look: Local<Option<Handle<PropMaterial>>>,
    mut props: ResMut<Assets<PropMaterial>>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut holes: ResMut<Holes>,
) {
    let map = &sim.0.map;
    let of = (map.seed, map.ground.len());
    let soaked = wet.0 > if holes.wet { 0.25 } else { 0.4 };
    if holes.map == Some(of) && holes.hits == map.hits.len() && holes.wet == soaked {
        return;
    }
    let holes = &mut *holes;
    // Fewer hits than before: the round began again on the same map.
    if holes.map != Some(of) || map.hits.len() < holes.hits {
        for e in holes.all.drain(..).filter_map(|h| h.drawn) {
            commands.entity(e).despawn();
        }
        holes.map = Some(of);
        holes.hits = 0;
    }
    let turned = holes.wet != soaked;
    holes.wet = soaked;
    let fresh = &map.hits[holes.hits..];
    holes.hits = map.hits.len();
    for old in &mut holes.all {
        // The strokes of engineers have no radius, their cuts are up to about 200 wide.
        let moved = fresh.iter().any(|h| (h.pos.x - old.x).abs() < old.reach * 1.5 + if h.radius > 0.0 { h.radius * 1.1 } else { 200.0 });
        if (turned || moved) && let Some(e) = old.drawn.take() {
            commands.entity(e).despawn();
        }
    }
    for h in fresh.iter().filter(|h| h.radius > 10.0) {
        let x = h.pos.x;
        if map.cut_depth(x) < 4.0 || map.indoors(x) {
            continue;
        }
        let reach = h.radius * 1.1;
        // A blast in an old hole takes it over.
        if let Some(k) = holes.all.iter().position(|o| (o.x - x).abs() < o.reach.max(reach) * 0.4)
            && let Some(old) = holes.all.remove(k)
            && let Some(e) = old.drawn
        {
            commands.entity(e).despawn();
        }
        if holes.all.len() >= MOST
            && let Some(old) = holes.all.pop_front()
            && let Some(e) = old.drawn
        {
            commands.entity(e).despawn();
        }
        holes.all.push_back(Hole { x, reach, drawn: None });
    }
    let look = look.get_or_insert_with(|| props.add(PropMaterial { base: ColorMaterial::default(), extension: WritesDepth {} }));
    for hole in holes.all.iter_mut().filter(|h| h.drawn.is_none()) {
        let mut b = Batch::default();
        paint(&mut b, map, hole, soaked);
        let mut mesh = empty_mesh();
        b.write(&mut mesh);
        hole.drawn = Some(commands.spawn((Mesh2d(meshes.add(mesh)), MeshMaterial2d(look.clone()), Transform::from_xyz(0.0, 0.0, DEPTH))).id());
    }
}

fn paint(b: &mut Batch, map: &Map, hole: &Hole, soaked: bool) {
    let mut rng = fastrand::Rng::with_seed(map.seed ^ hole.x.to_bits() as u64);
    let (x, r) = (hole.x, hole.reach);
    let floor = |x: f32| map.ground_height(x.clamp(1.0, map.width - 1.0));
    let earth = earth(map, x);
    let scale = (r / 90.0).clamp(0.5, 1.3);

    let share = biome::weights(map, x);
    if soaked || share[Biome::Marsh as usize] > 0.45 {
        water(b, floor, x, r, share[Biome::Winter as usize]);
    }
    for side in [-1.0, 1.0] {
        // The heap on the rim. It lies flat, so nobody takes it for cover.
        const PARTS: usize = 9;
        let (near, far) = (r * (0.68 + 0.08 * rng.f32()), r * (1.2 + 0.2 * rng.f32()));
        let tall = (4.5 + 2.5 * rng.f32()) * scale;
        let line: Vec<Vec2> = (0..=PARTS)
            .map(|k| {
                let u = k as f32 / PARTS as f32;
                let at = x + side * (near + (far - near) * u);
                let ends = (u * 5.0).min(1.0) * (1.0 - u).min(0.7) / 0.7;
                Vec2::new(at, floor(at) + tall * ends * (0.75 + 0.25 * rng.f32()))
            })
            .collect();
        for pair in line.windows(2) {
            let (p, q) = (pair[0], pair[1]);
            if map.indoors(p.x) {
                continue;
            }
            let foot = |p: Vec2| Vec2::new(p.x, floor(p.x) - 2.5);
            let (low, high) = (tone(earth, 0.26), tone(earth, 0.4 + 0.12 * rng.f32()));
            b.quad([foot(p), foot(q), q, p], PLAIN, [low, low, high, high]);
        }
        for _ in 0..8 {
            let u = rng.f32();
            let at = x + side * r * (0.72 + 0.75 * u * u);
            let s = (9.0 - 5.5 * u) * scale * (0.7 + 0.6 * rng.f32());
            let slope = ((floor(at + 8.0) - floor(at - 8.0)) / 16.0).atan();
            let (lean, k) = (slope + 0.8 * (rng.f32() - 0.5), 0.34 + 0.24 * rng.f32());
            if !map.indoors(at) {
                b.prop(Vec2::new(at, floor(at) + s * 0.3 + 1.5 * (1.0 - u)), Vec2::new(s * 1.35, s), lean, tone(earth, k));
            }
        }
    }
    // Crumbs that rolled back in.
    for _ in 0..7 {
        let at = x + r * 1.1 * (rng.f32() - 0.5);
        let s = (2.0 + 3.0 * rng.f32()) * scale;
        b.solid(Vec2::new(at, floor(at) + s * 0.3), Vec2::new(s * 1.2, s), 3.0 * rng.f32(), tone(earth, 0.28 + 0.24 * rng.f32()));
    }
}

/// A shallow pool at the bottom with a dark wet edge above it. In winter it is ice.
fn water(b: &mut Batch, floor: impl Fn(f32) -> f32, x: f32, r: f32, winter: f32) {
    const STEP: f32 = 6.0;
    let count = (r * 1.4 / STEP) as i32;
    let column = |k: i32| x - r * 0.7 + k as f32 * STEP;
    let bottom = (0..=count).map(|k| floor(column(k))).fold(f32::MAX, f32::min);
    let depth = floor(x - r).min(floor(x + r)) - bottom;
    if depth < 7.0 {
        return;
    }
    let level = bottom + (depth * 0.3).min(8.0);
    let ice = Vec4::new(0.3, 0.34, 0.4, 0.9);
    let (deep, top) = (Vec4::new(0.016, 0.018, 0.017, 0.92).lerp(ice * 0.6, winter), Vec4::new(0.075, 0.083, 0.088, 0.88).lerp(ice, winter));
    let line = Vec4::new(0.2, 0.225, 0.25, 0.75).lerp(ice * 1.3, winter);
    for k in 0..count {
        let (a, z) = (column(k), column(k + 1));
        let (ga, gz) = (floor(a), floor(z));
        let damp = |g: f32| Vec4::new(0.008, 0.007, 0.006, 0.5 * (1.0 - (g - level) / 11.0).clamp(0.0, 1.0));
        b.quad([Vec2::new(a, ga - 6.0), Vec2::new(z, gz - 6.0), Vec2::new(z, gz + 0.5), Vec2::new(a, ga + 0.5)], PLAIN, [damp(ga).with_w(0.0), damp(gz).with_w(0.0), damp(gz), damp(ga)]);
        if ga.min(gz) >= level {
            continue;
        }
        let (la, lz) = (ga.min(level), gz.min(level));
        b.quad([Vec2::new(a, la - 1.0), Vec2::new(z, lz - 1.0), Vec2::new(z, level), Vec2::new(a, level)], PLAIN, [deep, deep, top, top]);
        // The skin of the water ends where the bank begins.
        let shore = |over: f32, under: f32| (level - under) / (over - under).max(0.01);
        let from = if ga > level { z - STEP * shore(ga, gz) } else { a };
        let to = if gz > level { a + STEP * shore(gz, ga) } else { z };
        b.rect(Vec2::new(from, level - 0.7), Vec2::new(to, level + 0.5), line, line);
    }
}
