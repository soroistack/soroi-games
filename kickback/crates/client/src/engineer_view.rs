//! What engineers build and how it looks while they do: the timber in the trenches they dig, begun pieces, the earth that
//! flies off the spade, and the ghost of the next piece. Client only.

use std::f32::consts::TAU;

use bevy::{camera::visibility::NoFrustumCulling, prelude::*, sprite_render::AlphaMode2d};
use kickback_sim::{
    Event, Map, WeaponKind,
    engineer::{self, Plan, Site, Work},
};

use crate::{
    LocalPlayer, Sim, SimEvent,
    camera::{CursorWorld, MainCamera, Shake},
    fx::{Additive, Batch, Bit, Fx, Glow, GlowKind, GlowMaterial, MAX_CHIPS, Puff, empty_mesh, push, rand, soft_dot, soil, srgb, tone},
    input::Toolbox,
    lighting::{PropMaterial, WritesDepth},
    z,
};

/// Behind the ground and in front of the houses in the distance.
const BACK: f32 = z::BACKDROPS + 2.4;
const MID: f32 = z::SOLDIERS - 1.8;
const GLOW: f32 = z::SOLDIERS - 0.15;
/// Over the lights and the fog, so it reads at night.
const GHOST: f32 = z::LIGHTS + 2.0;

/// Height of one board.
const BOARD: f32 = 8.0;

#[derive(Component, Clone, Copy, PartialEq)]
enum Layer {
    Back,
    Mid,
    Glow,
    Ghost,
}

/// Ground columns that engineers dug, found again after each hit on the terrain.
#[derive(Default)]
struct Dug {
    key: (u64, usize),
    columns: Vec<i32>,
}

pub struct EngineerViewPlugin;

impl Plugin for EngineerViewPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Startup, setup).add_systems(Update, (strokes, draw));
    }
}

fn setup(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut props: ResMut<Assets<PropMaterial>>,
    mut glows: ResMut<Assets<GlowMaterial>>,
    mut colors: ResMut<Assets<ColorMaterial>>,
    mut images: ResMut<Assets<Image>>,
) {
    let base = ColorMaterial { texture: Some(images.add(soft_dot())), alpha_mode: AlphaMode2d::Blend, ..default() };
    let prop = props.add(PropMaterial { base: ColorMaterial::default(), extension: WritesDepth {} });
    for (layer, z) in [(Layer::Back, BACK), (Layer::Mid, MID)] {
        commands.spawn((layer, Mesh2d(meshes.add(empty_mesh())), MeshMaterial2d(prop.clone()), Transform::from_xyz(0.0, 0.0, z), NoFrustumCulling));
    }
    let glow = GlowMaterial { base: base.clone(), extension: Additive { after: z::LIGHTS + 0.2 - GLOW } };
    commands.spawn((Layer::Glow, Mesh2d(meshes.add(empty_mesh())), MeshMaterial2d(glows.add(glow)), Transform::from_xyz(0.0, 0.0, GLOW), NoFrustumCulling));
    commands.spawn((Layer::Ghost, Mesh2d(meshes.add(empty_mesh())), MeshMaterial2d(colors.add(base)), Transform::from_xyz(0.0, 0.0, GHOST), NoFrustumCulling));
}

/// Earth and sparks under each stroke.
fn strokes(sim: Res<Sim>, me: Res<LocalPlayer>, mut events: MessageReader<SimEvent>, mut fx: ResMut<Fx>, mut shake: ResMut<Shake>) {
    let map = &sim.0.map;
    let fx = &mut *fx;
    for SimEvent(event) in events.read() {
        match *event {
            Event::Stroke { id, pos, work, done } => {
                let ground = soil(map, pos.x);
                let spread = if work == Work::Trench { 42.0 } else { 20.0 };
                let at = |k: f32| Vec2::new(pos.x + k, map.ground_height(pos.x + k) + 3.0);
                if matches!(work, Work::Trench | Work::Bags) {
                    let from = at(rand(-spread, spread));
                    let side = if fastrand::bool() { 1.0 } else { -1.0 };
                    for _ in 0..11 {
                        let s = rand(1.6, 4.6);
                        let vel = Vec2::new(side * rand(20.0, 150.0), rand(130.0, 330.0));
                        let color = (ground * rand(0.35, 0.85)).with_w(1.0);
                        push(&mut fx.chips, MAX_CHIPS, Bit { pos: from, vel, angle: rand(0.0, TAU), spin: rand(-20.0, 20.0), size: Vec2::new(s, s * rand(0.6, 0.95)), color, bounces: 1, resting: false, life: rand(1.6, 4.0), fade: 1.0 });
                    }
                    dust(fx, from, ground, 2);
                } else {
                    for _ in 0..5 {
                        let vel = Vec2::new(rand(-170.0, 170.0), rand(60.0, 240.0));
                        push(&mut fx.glows, fx.max_sparks, Glow { kind: GlowKind::Ember, pos: pos + Vec2::Y * 12.0, vel, dir: Vec2::X, scale: rand(0.4, 0.8), life: rand(0.12, 0.35), max_life: 0.4 });
                    }
                }
                if done {
                    for k in [-1.0, -0.4, 0.4, 1.0] {
                        dust(fx, at(k * spread * 1.4), ground, 1);
                    }
                }
                if id == me.0 {
                    shake.trauma = (shake.trauma + if done { 0.12 } else { 0.06 }).min(1.0);
                }
            }
            _ => {}
        }
    }
}

fn dust(fx: &mut Fx, at: Vec2, ground: Vec4, count: usize) {
    for _ in 0..count {
        let life = rand(0.6, 1.3);
        let color = (ground * rand(0.6, 0.95)).with_w(rand(0.16, 0.3));
        push(&mut fx.puffs, fx.max_puffs, Puff { pos: at, vel: Vec2::new(rand(-30.0, 30.0), rand(8.0, 40.0)), size: rand(8.0, 14.0), grow: rand(14.0, 26.0), drift: Vec2::Y * 6.0, color, life, max_life: life, ..default() });
    }
}

#[allow(clippy::too_many_arguments)]
fn draw(
    sim: Res<Sim>,
    me: Res<LocalPlayer>,
    cursor: Res<CursorWorld>,
    toolbox: Res<Toolbox>,
    time: Res<Time>,
    camera: Single<(&Transform, &Projection), With<MainCamera>>,
    layers: Query<(&Layer, &Mesh2d)>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut dug: Local<Dug>,
) {
    let world = &sim.0;
    let map = &world.map;
    let now = time.elapsed_secs();
    let Projection::Orthographic(lens) = camera.1 else { return };
    let (middle, half) = (camera.0.translation.x, lens.area.width() * 0.5 + 40.0);
    let near = |x: f32, room: f32| (x - middle).abs() < half + room;
    let (mut back, mut mid, glow, mut ghost) = (Batch::default(), Batch::default(), Batch::default(), Batch::default());

    let step = map.ground_step;
    let key = (map.seed, map.hits.len());
    if dug.key != key {
        let mut columns: Vec<i32> = map.cuts().iter().flat_map(|&(x, _)| ((x - 100.0) / step) as i32..((x + 100.0) / step) as i32).collect();
        columns.sort_unstable();
        columns.dedup();
        *dug = Dug { key, columns };
    }
    for &i in dug.columns.iter().filter(|&&i| near(i as f32 * step, 0.0)) {
        revet(&mut back, map, i);
    }
    for q in world.sites.iter().filter(|q| near(q.at.x, q.size.x)) {
        site(&mut mid, map, q);
    }

    if let Some(s) = world.soldier(me.0).filter(|s| s.alive && s.holding.is_none()) {
        match s.held().kind {
            WeaponKind::Tools => {
                for q in world.sites.iter().filter(|q| q.team == s.team && q.at.distance(s.pos) < 700.0) {
                    pips(&mut ghost, q.at + Vec2::Y * (if q.work == Work::Trench { 26.0 } else { q.size.y + 20.0 }), q.done, q.work.strokes());
                }
                preview(&mut ghost, &engineer::plan(world, s, toolbox.0, cursor.0), now);
            }
            _ => {}
        }
    }

    let mut batches = [(Layer::Back, back), (Layer::Mid, mid), (Layer::Glow, glow), (Layer::Ghost, ghost)].map(|(l, b)| (l, Some(b)));
    for (layer, mesh) in &layers {
        if let Some(mut mesh) = meshes.get_mut(&mesh.0) {
            batches.iter_mut().find(|(l, _)| l == layer).and_then(|(_, b)| b.take()).unwrap().write(&mut mesh);
        }
    }
}

fn wood() -> Vec4 {
    srgb(0.4, 0.29, 0.17)
}

/// The same number from 0 to 1 for the same board in every frame.
fn grain(k: i32) -> f32 {
    ((k as f32 * 12.9898).sin() * 43758.547).fract().abs()
}

/// The far wall of a cut in one ground column: bare earth, and boards with posts where it is deep.
fn revet(b: &mut Batch, map: &Map, i: i32) {
    let step = map.ground_step;
    let xs = [i as f32 * step, (i + 1) as f32 * step];
    let floor = xs.map(|x| map.ground_height(x));
    let depth = xs.map(|x| map.cut_depth(x).max(0.0));
    let rim = [floor[0] + depth[0], floor[1] + depth[1]];
    if depth[0].max(depth[1]) < 3.0 {
        return;
    }
    let earth = soil(map, xs[0]);
    let (low, high) = (tone(earth, 0.2).with_w(1.0), tone(earth, 0.48).with_w(1.0));
    b.quad([Vec2::new(xs[0], floor[0] - 3.0), Vec2::new(xs[1], floor[1] - 3.0), Vec2::new(xs[1], rim[1] - 1.0), Vec2::new(xs[0], rim[0] - 1.0)], [[0.5, 0.5]; 4], [low, low, high, high]);
    // Stones and roots in the bare earth.
    let g = grain(i * 7);
    b.solid(Vec2::new(xs[0] + 4.0 + 12.0 * g, floor[0] + depth[0] * (0.3 + 0.5 * grain(i * 11))), Vec2::new(3.0 + 3.0 * g, 2.4), g * 3.0, tone(earth, 0.75).with_w(1.0));
    if depth[0].min(depth[1]) < 40.0 {
        return;
    }
    let (y0, y1) = (floor[0].min(floor[1]) - 2.0, rim[0].min(rim[1]) - 7.0);
    let rows = ((y1 - y0) / BOARD) as i32;
    for r in 0..rows {
        // Boards are three columns long, and each row starts one column further.
        let shade = 0.42 + 0.3 * grain((i + r).div_euclid(3) * 31 + r);
        let y = y0 + r as f32 * BOARD;
        b.rect(Vec2::new(xs[0], y), Vec2::new(xs[1], y + BOARD), tone(wood(), 0.12), tone(wood(), 0.12));
        b.rect(Vec2::new(xs[0], y + 1.0), Vec2::new(xs[1], y + BOARD), tone(wood(), shade * 0.75), tone(wood(), shade));
        if (i + r).rem_euclid(3) == 0 {
            b.solid(Vec2::new(xs[0] + 0.6, y + BOARD * 0.5), Vec2::new(1.2, BOARD), 0.0, tone(wood(), 0.12));
        }
    }
    if i % 2 == 0 {
        b.bar(Vec2::new(xs[0] + 10.0, y0), Vec2::new(xs[0] + 10.0 + 2.0 * (g - 0.5), y1 + 5.0), 5.0, tone(wood(), 0.62));
    }
    for k in 0..2 {
        let x = xs[0] + step * (0.25 + 0.5 * k as f32);
        b.prop(Vec2::new(x, floor[0] + (floor[1] - floor[0]) * (0.25 + 0.5 * k as f32) + 1.0), Vec2::new(step * 0.4, 3.2), 0.0, tone(wood(), 0.75 + 0.3 * grain(i * 2 + k)));
    }
}

/// A begun piece: stakes with tape round it, and the parts that are there already.
fn site(b: &mut Batch, map: &Map, q: &Site) {
    let steel = srgb(0.24, 0.245, 0.25);
    let ground = |x: f32| Vec2::new(x, map.ground_height(x));
    let ends = [-1.0, 1.0].map(|k| ground(q.at.x + k * (q.size.x * 0.5 + 6.0)));
    if q.work == Work::Trench {
        for p in ends {
            b.bar(p - Vec2::Y * 4.0, p + Vec2::Y * 19.0, 3.0, tone(wood(), 0.9));
            b.solid(p + Vec2::new(0.0, 16.0), Vec2::new(4.0, 4.0), 0.0, srgb(0.75, 0.3, 0.15));
        }
    }
    match q.work {
        Work::Wire => {
            for k in 0..=q.done as i32 {
                let x = q.at.x + q.size.x * (-0.4 + 0.27 * k as f32);
                let p = ground(x);
                b.bar(p - Vec2::new(8.0, 4.0), p + Vec2::new(7.0, 25.0), 3.0, tone(wood(), 0.6));
                b.bar(p - Vec2::new(-8.0, 4.0), p + Vec2::new(-7.0, 25.0), 3.0, tone(wood(), 0.5));
            }
            b.prop(ends[0] + Vec2::new(-4.0, 8.0), Vec2::new(17.0, 15.0), 0.0, steel);
        }
        _ => {}
    }
}

fn line(b: &mut Batch, from: Vec2, to: Vec2, width: f32, color: Vec4) {
    let way = to - from;
    b.solid((from + to) * 0.5, Vec2::new(way.length(), width), way.to_angle(), color);
}

/// One small box for each stroke, the filled ones are done.
fn pips(b: &mut Batch, at: Vec2, done: u8, strokes: u8) {
    if strokes < 2 {
        return;
    }
    let left = at.x - (strokes - 1) as f32 * 4.0;
    b.solid(at, Vec2::new(strokes as f32 * 8.0 + 4.0, 9.0), 0.0, Vec4::new(0.01, 0.012, 0.016, 0.6));
    for k in 0..strokes {
        let color = if k < done { Vec4::new(0.85, 0.55, 0.16, 1.0) } else { Vec4::new(0.8, 0.8, 0.75, 0.22) };
        b.solid(Vec2::new(left + k as f32 * 8.0, at.y), Vec2::new(6.0, 5.0), 0.0, color);
    }
}

/// The next piece as it will stand: blue where it can go, red where it cannot. What is done of it is filled in darker.
fn preview(b: &mut Batch, p: &Plan, now: f32) {
    // A finished piece shows itself, not a red ghost over it.
    if p.no == Some(engineer::Why::Done) {
        return;
    }
    let ink = if p.no.is_none() { Vec4::new(0.32, 0.78, 1.0, 1.0) } else { Vec4::new(1.0, 0.16, 0.09, 1.0) };
    let pulse = 0.85 + 0.15 * (now * 5.0).sin();
    let (edge, fill, soft) = (ink.with_w(0.9 * pulse), ink.with_w(0.3 * pulse), ink.with_w(0.12));
    let at = |x: f32, y: f32| p.at + Vec2::new(x, y);
    let (hw, h) = (p.size.x * 0.5, p.size.y);
    let part = p.done as f32 / p.work.strokes() as f32;
    match p.work {
        Work::Bags => {
            let rows = (h / 7.5).round() as i32;
            let first = rows - 4;
            for r in 0..rows {
                let inset = r as f32 * 1.6 + if r % 2 == 1 { 6.0 } else { 0.0 };
                let count = ((p.size.x - 2.0 * inset) / 15.0).round().max(1.0);
                let wide = (p.size.x - 2.0 * inset) / count;
                for k in 0..count as i32 {
                    let middle = at(-hw + inset + (k as f32 + 0.5) * wide, r as f32 * 7.5 + 3.75);
                    b.solid(middle, Vec2::new(wide - 2.0, 6.0), 0.0, if r < first + p.done as i32 { soft } else { fill.with_w(0.45 * pulse) });
                }
            }
            frame(b, at(-hw, 0.0), at(hw, h), edge);
        }
        Work::Trench => {
            let floor = hw - 60.0;
            let cut = [at(-floor, -h), at(floor, -h), at(hw, 0.0), at(-hw, 0.0)];
            b.quad(cut, [[0.5, 0.5]; 4], [fill, fill, soft, soft]);
            line(b, cut[3], cut[0], 1.8, edge);
            line(b, cut[0], cut[1], 2.4, edge);
            line(b, cut[1], cut[2], 1.8, edge);
            let deep = at(0.0, -h * part);
            line(b, deep - Vec2::X * hw * (1.0 - part * 0.6), deep + Vec2::X * hw * (1.0 - part * 0.6), 1.0, edge);
            // The lip on the side of the enemy.
            let lip = [at(p.dir * hw, 0.0), at(p.dir * (hw + 18.0), 9.0), at(p.dir * (hw + 48.0), 0.0)];
            line(b, lip[0], lip[1], 1.8, edge);
            line(b, lip[1], lip[2], 1.8, edge);
        }
        Work::Wire => {
            for k in 0..4 {
                let x = -hw + 8.0 + k as f32 / 3.0 * (p.size.x - 16.0);
                line(b, at(x - 8.0, 0.0), at(x + 7.0, h + 5.0), 2.6, edge);
                line(b, at(x + 8.0, 0.0), at(x - 7.0, h + 5.0), 2.6, edge);
            }
            for c in 0..7 {
                let middle = at(-hw + (c as f32 + 0.5) * p.size.x / 7.0, 12.0);
                let ring = |k: i32| middle + Vec2::from_angle(k as f32 / 10.0 * TAU) * Vec2::new(10.0, 11.0);
                for k in 0..10 {
                    line(b, ring(k), ring(k + 1), 1.2, ink.with_w(0.55 * pulse));
                }
            }
        }
    }
    if p.done > 0 && p.no.is_none() {
        let top = if p.work == Work::Trench { 26.0 } else { h + 20.0 };
        pips(b, at(0.0, top), p.done, p.work.strokes());
    }
}

fn frame(b: &mut Batch, lo: Vec2, hi: Vec2, color: Vec4) {
    line(b, lo, Vec2::new(hi.x, lo.y), 1.8, color);
    line(b, Vec2::new(lo.x, hi.y), hi, 1.8, color);
    line(b, lo, Vec2::new(lo.x, hi.y), 1.8, color);
    line(b, Vec2::new(hi.x, lo.y), hi, 1.8, color);
}

