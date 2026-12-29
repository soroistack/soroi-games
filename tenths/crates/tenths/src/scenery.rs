//! What stands on the land: trees, rocks, houses, towers, and roofs over the road.

use bevy::prelude::*;
use tenths_sim::ground::{Land, Thing};
use tenths_sim::track::{HALF_WIDTH, Track};

use crate::journeys;
use crate::noise::noise;
use crate::road::{at, coral};
use crate::shape::{Shape, Skin, on, rgb};

const TAU: f32 = std::f32::consts::TAU;


/// Where each frond of a palm starts and how it bends: way out, length, how high it rises first.
fn fronds(dice: &mut fastrand::Rng, count: usize) -> Vec<(Vec3, f32, f32)> {
    (0..count)
        .map(|i| {
            let a = i as f32 * 2.399_963 + dice.f32() * 0.4;
            let old = i as f32 / count as f32;
            (Vec3::new(a.cos(), 0.0, a.sin()), 0.30 + dice.f32() * 0.10, 0.62 - old * 1.15)
        })
        .collect()
}

/// The way a frond goes, `t` from the trunk to its tip.
fn frond(top: Vec3, (out, long, rise): (Vec3, f32, f32), t: f32) -> Vec3 {
    top + out * long * t * (1.0 - 0.16 * t * t) + Vec3::Y * long * (rise * t - 0.95 * t * t)
}

/// A palm, a metre high: a bent trunk and fronds of many narrow leaves.
pub fn palm(seed: u64) -> Mesh {
    let mut dice = fastrand::Rng::with_seed(seed + 90);
    let mut tree = Shape::default();
    let lean = Vec3::new(dice.f32() - 0.5, 0.0, dice.f32() - 0.5).normalize() * (0.10 + dice.f32() * 0.12);
    let stem = |t: f32| lean * t * t + Vec3::Y * t * 0.80;
    let wood = on(LinearRgba::rgb(0.21, 0.165, 0.115), Skin::Leaf);
    let ring = on(LinearRgba::rgb(0.12, 0.092, 0.065), Skin::Leaf);
    for i in 0..9 {
        let (a, b) = (i as f32 / 9.0, (i + 1) as f32 / 9.0);
        let wide = |t: f32| 0.021 - 0.009 * t + 0.012 * (1.0 - t).powi(6);
        tree.lathe(stem(a) - Vec3::Y * 0.01, stem(b), &[(0.0, wide(a) * 1.12), (0.85, wide(b)), (1.0, wide(b) * 1.1)], 7, |k| if k == 0 { ring } else { wood });
    }
    let top = stem(1.0);
    let nut = on(LinearRgba::rgb(0.10, 0.055, 0.022), Skin::Leaf);
    for i in 0..5 {
        let a = i as f32 * 1.3;
        let p = top + Vec3::new(a.cos() * 0.028, -0.022, a.sin() * 0.028);
        tree.lathe(p - Vec3::Y * 0.018, p + Vec3::Y * 0.018, &[(0.0, 0.0), (0.3, 0.015), (0.7, 0.015), (1.0, 0.0)], 6, |_| nut);
    }
    for (k, line) in fronds(&mut dice, 19).into_iter().enumerate() {
        let side = Vec3::Y.cross(line.0);
        let old = k as f32 / 19.0;
        let light = 0.75 + dice.f32() * 0.45;
        let color = LinearRgba::rgb(0.085, 0.165, 0.030).mix(&LinearRgba::rgb(0.23, 0.17, 0.05), old.powi(4) * 0.7) * light;
        let leaves = 15;
        for i in 0..leaves {
            let t = 0.10 + i as f32 / leaves as f32 * 0.90;
            let p = frond(top, line, t);
            let ahead = (frond(top, line, t + 0.02) - p).normalize();
            let long = 0.105 * (1.0 - (t * 1.9 - 0.75).powi(2) * 0.55) * line.1 / 0.35;
            for s in [-1.0f32, 1.0] {
                let way = (side * s + ahead * 0.75 - Vec3::Y * (0.30 + 0.5 * old)).normalize();
                let tip = p + way * long - Vec3::Y * long * 0.22;
                let half = ahead * 0.0085;
                let n = (Vec3::Y * 0.8 + line.0 * 0.4 + side * s * 0.35).normalize();
                let mid = p.lerp(tip, 0.5) + Vec3::Y * long * 0.05;
                let shade = on(color * (0.8 + 0.4 * t), Skin::Leaf);
                tree.smooth_quad([p - half, p + half, mid + half * 1.5, mid - half * 1.5], [n; 4], [Vec2::splat(0.5); 4], shade);
                tree.smooth_quad([mid - half * 1.5, mid + half * 1.5, tip, tip], [n; 4], [Vec2::splat(0.5); 4], shade);
            }
        }
        for i in 0..5 {
            let (a, b) = (i as f32 / 5.0, (i + 1) as f32 / 5.0);
            tree.tube(frond(top, line, a), frond(top, line, b), 0.0035, on(color * 0.9, Skin::Leaf));
        }
    }
    tree.dip(Vec2::splat(0.5));
    tree.mesh()
}

fn far_palm(shape: &mut Shape, foot: Vec3, tall: f32, turn: f32, kind: usize) {
    let mut dice = fastrand::Rng::with_seed(kind as u64 % 3 + 90);
    let lean = Vec3::new(dice.f32() - 0.5, 0.0, dice.f32() - 0.5).normalize() * (0.10 + dice.f32() * 0.12);
    let place = Transform::from_translation(foot).with_rotation(Quat::from_rotation_y(turn)).with_scale(Vec3::splat(tall));
    let stem = |t: f32| place * (lean * t * t + Vec3::Y * t * 0.80);
    let wood = on(LinearRgba::rgb(0.15, 0.115, 0.08), Skin::Leaf);
    for i in 0..3 {
        shape.lathe(stem(i as f32 / 3.0), stem((i + 1) as f32 / 3.0), &[(0.0, 0.017 * tall), (1.0, 0.014 * tall)], 5, |_| wood);
    }
    let top = lean + Vec3::Y * 0.80;
    for line in fronds(&mut dice, 11) {
        let side = Vec3::Y.cross(line.0) * 0.045;
        let green = on(LinearRgba::rgb(0.055, 0.105, 0.022), Skin::Leaf);
        for (a, b, wa, wb) in [(0.05, 0.5, 0.5, 1.0), (0.5, 1.0, 1.0, 0.1)] {
            let (p, q) = (frond(top, line, a), frond(top, line, b));
            let c = [p - side * wa, p + side * wa, q + side * wb, q - side * wb].map(|p| place * p);
            shape.quad(c, green);
            shape.quad([c[3], c[2], c[1], c[0]], green);
        }
    }
}

/// What the lava left of a tree.
fn snag(shape: &mut Shape, foot: Vec3, tall: f32, seed: f32) {
    let coal = on(LinearRgba::rgb(0.016, 0.014, 0.014), Skin::Leaf);
    let lean = Vec3::new((seed * 3.1).sin(), 0.0, (seed * 5.7).cos()) * tall * 0.10;
    let top = foot + Vec3::Y * tall + lean;
    shape.lathe(foot - Vec3::Y * 0.4, top, &[(0.0, tall * 0.045), (0.15, tall * 0.028), (1.0, 0.03)], 6, |_| coal);
    for i in 0..5 {
        let t = 0.38 + i as f32 * 0.12;
        let a = seed * 4.0 + i as f32 * 2.4;
        let p = foot + (top - foot) * t;
        let elbow = p + Vec3::new(a.cos(), 0.35, a.sin()) * tall * 0.15 * (1.3 - t);
        shape.tube(p, elbow, 0.05, coal);
        shape.tube(elbow, elbow + Vec3::new(a.cos() * 0.4, 1.0, a.sin() * 0.4) * tall * 0.12, 0.03, coal);
    }
}

/// A lump with a rough skin: a rock, or an island of stone far away.
pub fn lump(shape: &mut Shape, middle: Vec3, size: Vec3, seed: f32, rough: f32, parts: (usize, usize), color: LinearRgba) {
    let (across, up) = parts;
    let place = |i: usize, j: usize| {
        let (a, b) = (-((i % across) as f32) / across as f32 * TAU, (j as f32 / up as f32 - 0.5) * std::f32::consts::PI);
        let out = Vec3::new(a.cos() * b.cos(), b.sin(), a.sin() * b.cos());
        middle + out * size * (1.0 + (noise(out * 1.6 + seed, 0) - 0.5) * rough)
    };
    let points: Vec<_> = (0..=up)
        .flat_map(|j| (0..=across).map(move |i| (i, j)))
        .map(|(i, j)| {
            let p = place(i, j);
            let (low, high) = (j.saturating_sub(1), (j + 1).min(up));
            let n = (place(i + 1, j) - place(i + across - 1, j)).cross(place(i, high) - place(i, low)).normalize_or((p - middle).normalize_or(Vec3::Y));
            (p, n, color, Vec2::ZERO)
        })
        .collect();
    shape.net(&points, across + 1, |_| true);
}

pub fn rock(shape: &mut Shape, land: Land, t: &Thing) {
    let (r, tall) = (t.radius as f32 * 1.15, t.tall as f32);
    let foot = t.foot.as_vec3();
    if land == Land::Salt {
        return heap(shape, foot, r, tall);
    }
    if land == Land::Summit && t.radius < 1.1 {
        return cairn(shape, foot, r, t.turn as f32);
    }
    if land == Land::Summit {
        return crate::crags::boulder(shape, foot, r, tall, t.turn as f32);
    }
    let parts = if r > 1.8 { (14, 9) } else { (9, 6) };
    lump(shape, foot + Vec3::Y * tall * 0.22, Vec3::new(r, tall * 0.8, r * 0.85), t.turn as f32 * 9.0, 1.1, parts, on(LinearRgba::BLACK, Skin::Land));
}

/// Salt that somebody raked together.
pub fn heap(shape: &mut Shape, foot: Vec3, r: f32, tall: f32) {
    let white = on(LinearRgba::rgb(0.80, 0.79, 0.78), Skin::Snow);
    shape.lathe(foot - Vec3::Y * 0.3, foot + Vec3::Y * tall, &[(0.0, r * 1.08), (0.5, r * 0.56), (0.92, r * 0.12), (1.0, 0.0)], 10, |_| white);
}

/// Flat stones on top of each other, for everybody who came this far.
fn cairn(shape: &mut Shape, foot: Vec3, r: f32, seed: f32) {
    let mut y = -0.1;
    for i in 0..5 {
        let wide = r * (1.0 - i as f32 * 0.17);
        let thick = wide * 0.34;
        let off = Vec3::new((seed + i as f32 * 2.1).sin(), 0.0, (seed * 1.7 + i as f32).cos()) * r * 0.10;
        lump(shape, foot + off + Vec3::Y * (y + thick), Vec3::new(wide, thick, wide * 0.85), seed * 7.0 + i as f32 * 3.0, 0.5, (8, 4), on(LinearRgba::BLACK, Skin::Land));
        y += thick * 1.8;
    }
}

/// What is no tree of `flora`: a cactus, a palm, or what the lava left.
pub fn far_tree(shape: &mut Shape, land: Land, t: &Thing, kind: usize) {
    let (foot, tall, turn) = (t.foot.as_vec3(), t.tall as f32, t.turn as f32);
    match land {
        Land::Canyon => cactus(shape, t),
        Land::Volcano => snag(shape, foot, tall, turn),
        Land::Salt => {
            // Nothing grows here. Somebody left a post.
            let wood = on(LinearRgba::rgb(0.13, 0.095, 0.070), Skin::Painted);
            shape.lathe(foot - Vec3::Y * 0.6, foot + Vec3::Y * tall * 0.5, &[(0.0, 0.17), (0.96, 0.13), (1.0, 0.0)], 7, |_| wood);
        }
        _ => far_palm(shape, foot, tall, turn, kind),
    }
}

/// A lamp beside the road that leans over it.
pub fn lamp(solid: &mut Shape, glow: &mut Shape, t: &Thing) {
    let to = Vec3::new((t.turn as f32).sin(), 0.0, (t.turn as f32).cos());
    let foot = t.foot.as_vec3();
    let steel = on(LinearRgba::rgb(0.36, 0.38, 0.40), Skin::Steel);
    let points = [(0.0, -0.5), (0.0, 7.0), (0.4, 7.9), (1.2, 8.4), (2.9, 8.55)].map(|(x, y)| foot + to * x + Vec3::Y * y);
    for p in points.windows(2) {
        solid.tube(p[0], p[1], 0.085, steel);
    }
    let head = Transform::from_translation(points[4] + to * 0.4).looking_to(to, Vec3::Y);
    solid.cuboid(head, Vec3::new(0.40, 0.10, 1.2), on(LinearRgba::rgb(0.030, 0.034, 0.040), Skin::Painted));
    glow.cuboid(head * Transform::from_xyz(0.0, -0.06, 0.0), Vec3::new(0.28, 0.03, 1.05), LinearRgba::WHITE);
}

/// A board with an arrow that points at the road.
pub fn sign(solid: &mut Shape, glow: &mut Shape, t: &Thing) {
    let front = Vec3::new((t.turn as f32).sin(), 0.0, (t.turn as f32).cos());
    let place = Transform::from_translation(t.foot.as_vec3() + Vec3::Y * 1.95).looking_to(-front, Vec3::Y);
    let steel = on(LinearRgba::rgb(0.36, 0.38, 0.40), Skin::Steel);
    solid.cuboid(place, Vec3::new(2.5, 1.5, 0.10), on(coral(), Skin::Painted));
    solid.cuboid(place * Transform::from_xyz(0.0, 0.0, 0.03), Vec3::new(2.3, 1.3, 0.10), on(LinearRgba::rgb(0.030, 0.034, 0.040), Skin::Painted));
    for x in [-0.8f32, 0.8] {
        let p = place * Vec3::new(x, 0.0, -0.09);
        solid.tube(p - Vec3::Y * 2.4, p + Vec3::Y * 0.6, 0.055, steel);
    }
    for k in 0..3 {
        for half in [-1.0f32, 1.0] {
            // Up, the way the road goes.
            let p = |along: f32, side: f32| place * Vec3::new(side * half * 0.78, -0.45 + k as f32 * 0.36 + along, 0.085);
            let q = [p(-0.16, 1.0), p(0.0, 1.0), p(0.32, 0.0), p(0.16, 0.0)];
            glow.quad(if half < 0.0 { [q[3], q[2], q[1], q[0]] } else { q }, LinearRgba::WHITE);
        }
    }
}

fn cactus(shape: &mut Shape, t: &Thing) {
    let (foot, tall) = (t.foot.as_vec3(), t.tall as f32);
    let green = on(LinearRgba::rgb(0.075, 0.115, 0.045), Skin::Leaf);
    let luck = (t.turn as f32 * 5.3).fract();
    let r = 0.27;
    let round = |shape: &mut Shape, from: Vec3, to: Vec3, r: f32| {
        shape.lathe(from, to, &[(0.0, r), (0.90, r), (0.97, r * 0.72), (1.0, 0.0)], 9, |_| green);
    };
    round(shape, foot - Vec3::Y * 0.3, foot + Vec3::Y * tall, r);
    let arms = 1 + (luck * 10.0) as usize % 3;
    for i in 0..arms {
        let a = t.turn as f32 + i as f32 * 2.4;
        let out = Vec3::new(a.cos(), 0.0, a.sin());
        let low = foot + Vec3::Y * tall * (0.35 + 0.13 * i as f32);
        let elbow = low + out * 0.95 + Vec3::Y * 0.12;
        round(shape, low, elbow + out * 0.1, r * 0.72);
        round(shape, elbow - Vec3::Y * 0.12, elbow + Vec3::Y * tall * (0.36 - 0.07 * i as f32), r * 0.72);
    }
}

pub fn house(shape: &mut Shape, land: Land, t: &Thing) {
    match land {
        Land::Port => return stack(shape, t),
        Land::Lagoon => return hut(shape, t),
        Land::Blossom => return tea_house(shape, t),
        _ => {}
    }
    let luck = |k: f32| (t.turn as f32 * 3.7 * k + t.foot.x as f32 * 0.37 * k).sin().abs();
    let turn = Transform::from_translation(t.foot.as_vec3()).with_rotation(Quat::from_rotation_y(t.turn as f32));
    let (wide, deep, wall) = (8.6 + luck(1.0) * 1.6, 6.6 + luck(1.7) * 1.2, 3.1 + if luck(2.3) > 0.55 { 1.6 } else { 0.0 });
    let colors = match land {
        Land::Alps | Land::Winter | Land::Timber => [rgb(0.48, 0.31, 0.19), rgb(0.38, 0.24, 0.15), rgb(0.58, 0.41, 0.26)],
        Land::Autumn => [rgb(0.55, 0.16, 0.11), rgb(0.87, 0.83, 0.74), rgb(0.62, 0.44, 0.24)],
        _ => [rgb(0.58, 0.17, 0.12), rgb(0.88, 0.72, 0.40), rgb(0.90, 0.89, 0.85)],
    };
    let paint = on(colors[(luck(5.1) * 2.99) as usize], Skin::Painted);
    let trim = on(rgb(0.93, 0.92, 0.88), Skin::Painted);
    let roof = on([rgb(0.27, 0.26, 0.27), rgb(0.46, 0.22, 0.16)][(luck(3.3) > 0.5) as usize], Skin::Roof);
    let slab = |shape: &mut Shape, x: f32, y: f32, z: f32, size: Vec3, color: LinearRgba| {
        shape.cuboid(turn * Transform::from_xyz(x, y, z), size, color);
    };
    slab(shape, 0.0, -0.4, 0.0, Vec3::new(wide + 0.3, 1.8, deep + 0.3), on(LinearRgba::rgb(0.27, 0.26, 0.25), Skin::Concrete));
    slab(shape, 0.0, 0.5 + wall / 2.0, 0.0, Vec3::new(wide, wall, deep), paint);
    // The gable ends, and a roof that reaches over the walls.
    let (eave, ridge) = (0.5 + wall, 0.5 + wall + deep * 0.42);
    let over = 0.75;
    let v = |x: f32, y: f32, z: f32| turn * Vec3::new(x, y, z);
    for s in [-1.0f32, 1.0] {
        let x = s * wide / 2.0;
        let gable = [v(x, eave, deep / 2.0), v(x, eave, -deep / 2.0), v(x, ridge, 0.0)];
        shape.triangle(if s > 0.0 { gable } else { [gable[1], gable[0], gable[2]] }, paint);
        let half = wide / 2.0 + over;
        let slope = (ridge - eave) / (deep / 2.0);
        let (low, out) = (eave - over * slope, s * (deep / 2.0 + over));
        let thick = 0.22;
        let mut c = [
            v(-half, low, out), v(half, low, out), v(half, ridge, 0.0), v(-half, ridge, 0.0),
            v(-half, low + thick, out), v(half, low + thick, out), v(half, ridge + thick, 0.0), v(-half, ridge + thick, 0.0),
        ];
        if s < 0.0 {
            c.swap(0, 1);
            c.swap(2, 3);
            c.swap(4, 5);
            c.swap(6, 7);
        }
        shape.hexa(c, roof);
    }
    // Windows with frames on the long sides, and a door to the road.
    let count = (wide / 2.3) as i32;
    let glass = on(rgb(0.20, 0.27, 0.32), Skin::Pane);
    for s in [-1.0f32, 1.0] {
        for floor in 0..if wall > 4.0 { 2 } else { 1 } {
            for i in 0..count {
                let x = (i as f32 - (count - 1) as f32 / 2.0) * wide / count as f32;
                let y = 1.95 + floor as f32 * 2.2;
                if s > 0.0 && floor == 0 && i == count / 2 {
                    slab(shape, x, 1.5, s * (deep / 2.0 + 0.03), Vec3::new(1.1, 2.0, 0.08), on(rgb(0.24, 0.36, 0.33), Skin::Painted));
                    slab(shape, x, 0.35, s * (deep / 2.0 + 0.6), Vec3::new(1.8, 0.35, 1.2), on(LinearRgba::rgb(0.27, 0.26, 0.25), Skin::Concrete));
                    continue;
                }
                slab(shape, x, y, s * (deep / 2.0 + 0.02), Vec3::new(1.15, 1.25, 0.08), trim);
                slab(shape, x, y, s * (deep / 2.0 + 0.05), Vec3::new(0.90, 1.0, 0.08), glass);
            }
        }
    }
    let stack = Vec3::new(wide * 0.22, ridge + 0.1, -deep * 0.14);
    slab(shape, stack.x, stack.y, stack.z, Vec3::new(0.8, 2.0, 0.8), on(rgb(0.42, 0.24, 0.19), Skin::Concrete));
    if matches!(land, Land::Alps | Land::Winter) && wall > 4.0 {
        slab(shape, 0.0, 2.75, deep / 2.0 + 0.75, Vec3::new(wide * 0.94, 0.16, 1.5), paint);
        slab(shape, 0.0, 3.3, deep / 2.0 + 1.45, Vec3::new(wide * 0.94, 0.75, 0.08), paint);
    }
}

/// Containers piled up as high as the ground carries them.
fn stack(shape: &mut Shape, t: &Thing) {
    let mut dice = fastrand::Rng::with_seed((t.foot.x * 31.0 + t.foot.z * 7.0).to_bits());
    // They stand in lines with the quay and not every way.
    let turn = Transform::from_translation(t.foot.as_vec3()).with_rotation(Quat::from_rotation_y((t.turn as f32 / 0.785).round() * 0.785));
    let paints = [rgb(0.66, 0.20, 0.13), rgb(0.13, 0.32, 0.45), rgb(0.80, 0.52, 0.14), rgb(0.72, 0.71, 0.67), rgb(0.16, 0.38, 0.30), rgb(0.40, 0.17, 0.14), rgb(0.28, 0.31, 0.35)];
    let line = paints[dice.usize(0..paints.len())];
    let levels = (t.tall as f32 / 2.6).round().max(1.0) as i32;
    for row in 0..4 {
        let high = (levels - dice.i32(0..3)).max(1);
        for level in 0..high {
            let color = if dice.f32() < 0.45 { line } else { paints[dice.usize(0..paints.len())] };
            let at = turn * Transform::from_xyz(dice.f32() * 0.3 - 0.15, level as f32 * 2.6 + 1.25, row as f32 * 2.55 - 3.82);
            shape.cuboid(at, Vec3::new(12.1, 2.55, 2.42), on(color, Skin::Folded));
        }
    }
}

/// A house on legs with a roof of palm leaves and a deck around it.
fn hut(shape: &mut Shape, t: &Thing) {
    let luck = |k: f32| (t.turn as f32 * 3.7 * k + t.foot.x as f32 * 0.37 * k).sin().abs();
    let turn = Transform::from_translation(t.foot.as_vec3()).with_rotation(Quat::from_rotation_y(t.turn as f32));
    let wood = on(rgb(0.52, 0.40, 0.28), Skin::Painted);
    let pale = on(rgb(0.80, 0.68, 0.50), Skin::Painted);
    let straw = on(rgb(0.60, 0.50, 0.32) * (0.8 + luck(2.0) * 0.3), Skin::Roof);
    let slab = |shape: &mut Shape, x: f32, y: f32, z: f32, size: Vec3, color: LinearRgba| {
        shape.cuboid(turn * Transform::from_xyz(x, y, z), size, color);
    };
    slab(shape, 0.0, 1.1, 0.4, Vec3::new(8.4, 0.18, 7.8), wood);
    for x in [-3.8f32, 0.0, 3.8] {
        for z in [-3.1f32, 0.4, 4.0] {
            shape.tube(turn * Vec3::new(x, -1.5, z), turn * Vec3::new(x, if z > 3.0 { 4.0 } else { 1.1 }, z), 0.13, wood);
        }
    }
    slab(shape, 0.0, 2.4, -0.7, Vec3::new(6.2, 2.5, 4.6), pale);
    for i in 0..11 {
        slab(shape, i as f32 * 0.61 - 3.05, 2.4, -0.7, Vec3::new(0.09, 2.52, 4.68), wood);
    }
    slab(shape, 0.0, 2.2, 1.62, Vec3::new(1.5, 2.1, 0.08), on(rgb(0.10, 0.08, 0.07), Skin::Painted));
    let cloth = on([coral(), rgb(0.13, 0.52, 0.54), rgb(0.95, 0.75, 0.28)][(luck(5.1) * 2.99) as usize], Skin::Painted);
    for s in [-1.0f32, 1.0] {
        slab(shape, s * 1.15, 2.3, 1.7, Vec3::new(0.6, 1.9, 0.06), cloth);
    }
    for (z, x0, x1) in [(4.0, -3.9f32, -1.2f32), (4.0, 1.2, 3.9)] {
        shape.tube(turn * Vec3::new(x0, 2.0, z), turn * Vec3::new(x1, 2.0, z), 0.05, wood);
    }
    // The roof: two hoods over each other, ragged below.
    for (low, high, wide, top) in [(3.35f32, 5.7f32, 5.4f32, 1.2f32), (5.2, 7.0, 2.0, 0.05)] {
        let count = 24;
        let v = |i: usize, up: bool| {
            let a = i as f32 / count as f32 * TAU;
            let r = if up { top } else { wide * (1.0 + 0.05 * (i % 2) as f32) };
            turn * Vec3::new(a.cos() * r, if up { high } else { low - 0.22 * (i % 2) as f32 }, 0.35 - a.sin() * r * 0.92)
        };
        for i in 0..count {
            let q = [v(i, false), v(i + 1, false), v(i + 1, true), v(i, true)];
            shape.quad(q, straw);
            shape.quad([q[3], q[2], q[1], q[0]], on(rgb(0.30, 0.24, 0.16), Skin::Painted));
        }
    }
}

/// A roof on four sides that bends in and lifts its corners. `low` is where its edge is, `half` and `top` how far it
/// reaches below and above.
pub fn hood(shape: &mut Shape, turn: Transform, low: f32, rise: f32, half: Vec2, top: Vec2, color: LinearRgba) {
    let (across, up) = (6usize, 3usize);
    let lift = rise * 0.36;
    let under = on(rgb(0.30, 0.13, 0.09), Skin::Painted);
    for side in 0..4 {
        let face = turn * Transform::from_rotation(Quat::from_rotation_y(side as f32 * TAU / 4.0));
        let (low_end, high_end) = if side % 2 == 0 { (half, top) } else { (half.yx(), top.yx()) };
        let v = |i: usize, j: usize| {
            let (u, t) = (i as f32 / across as f32 * 2.0 - 1.0, j as f32 / up as f32);
            let reach = low_end.lerp(high_end, t);
            face * Vec3::new(u * reach.x, low + rise * t.powf(1.6) + lift * u.abs().powi(3) * (1.0 - t).powi(2), reach.y)
        };
        for j in 0..up {
            for i in 0..across {
                let q = [v(i, j), v(i + 1, j), v(i + 1, j + 1), v(i, j + 1)];
                shape.quad(q, color);
                shape.quad([q[3], q[2], q[1], q[0]], under);
            }
        }
    }
}

/// A wooden house with paper windows, a porch all around and a curved roof.
fn tea_house(shape: &mut Shape, t: &Thing) {
    let luck = |k: f32| (t.turn as f32 * 3.7 * k + t.foot.x as f32 * 0.37 * k).sin().abs();
    let turn = Transform::from_translation(t.foot.as_vec3()).with_rotation(Quat::from_rotation_y(t.turn as f32));
    let wood = on([rgb(0.36, 0.22, 0.14), rgb(0.47, 0.15, 0.10)][(luck(1.0) > 0.6) as usize], Skin::Painted);
    let cream = on(rgb(0.90, 0.86, 0.76), Skin::Painted);
    let paper = on(rgb(0.86, 0.78, 0.60), Skin::Pane);
    let tiles = on([rgb(0.23, 0.26, 0.30), rgb(0.20, 0.30, 0.29)][(luck(2.0) > 0.5) as usize], Skin::Roof);
    let mut slab = |x: f32, y: f32, z: f32, size: Vec3, color: LinearRgba| {
        shape.cuboid(turn * Transform::from_xyz(x, y, z), size, color);
    };
    let (wide, deep) = (7.2 + luck(3.0) * 1.0, 5.6);
    slab(0.0, -0.6, 0.0, Vec3::new(wide + 2.2, 1.8, deep + 2.2), on(LinearRgba::rgb(0.27, 0.26, 0.25), Skin::Concrete));
    slab(0.0, 0.45, 0.0, Vec3::new(wide + 2.4, 0.18, deep + 2.4), wood);
    slab(0.0, 1.95, 0.0, Vec3::new(wide, 2.9, deep), cream);
    for s in [-1.0f32, 1.0] {
        for i in 0..5 {
            let x = (i as f32 - 2.0) * wide / 4.0;
            slab(x, 1.95, s * deep / 2.0, Vec3::new(0.18, 2.9, 0.16), wood);
            if i < 4 {
                slab(x + wide / 8.0, 1.75, s * (deep / 2.0 + 0.01), Vec3::new(wide / 4.0 - 0.34, 1.9, 0.08), paper);
                slab(x + wide / 8.0, 1.75, s * (deep / 2.0 + 0.03), Vec3::new(wide / 4.0 - 0.3, 0.07, 0.08), wood);
            }
            slab(x * 1.24, 1.9, s * (deep / 2.0 + 1.0), Vec3::new(0.14, 2.9, 0.14), wood);
        }
        slab(s * wide / 2.0, 1.75, 0.0, Vec3::new(0.08, 1.7, deep * 0.55), paper);
        slab(0.0, 3.25, s * (deep / 2.0 + 0.02), Vec3::new(wide, 0.3, 0.2), wood);
    }
    hood(shape, turn, 3.1, 1.3, Vec2::new(wide / 2.0 + 1.9, deep / 2.0 + 1.9), Vec2::new(wide / 2.0 - 0.5, deep / 2.0 - 0.7), tiles);
    shape.cuboid(turn * Transform::from_xyz(0.0, 4.55, 0.0), Vec3::new(wide - 1.4, 0.7, deep - 1.8), cream);
    hood(shape, turn, 4.75, 1.7, Vec2::new(wide / 2.0 + 0.5, deep / 2.0 + 0.3), Vec2::new(wide / 2.0 - 1.0, 0.12), tiles);
    shape.cuboid(turn * Transform::from_xyz(0.0, 6.5, 0.0), Vec3::new(wide - 1.6, 0.28, 0.36), wood);
}


/// How much further than eight metres the road reaches from its middle here. The roofs are drawn for eight.
pub fn spare(track: &Track, from: usize, to: usize) -> f32 {
    track.nodes[from..=to].iter().map(|n| n.half).fold(0.0, f64::max) as f32 - 8.0
}

/// Stretches of road that get a roof or an arch: the first and last node of each.
pub fn covers(track: &Track) -> Vec<(usize, usize)> {
    let nodes = &track.nodes;
    if nodes.iter().any(|n| n.roof) {
        return journeys::roofed(track);
    }
    let (long, most) = match track.ground.land {
        // They would come and go with every piece, and hide the road you work on.
        _ if track.base() == "thin-ice" => (104, 1),
        Land::Alps | Land::Winter => (64, 2),
        Land::Canyon => (16, 5),
        Land::City => (44, 2),
        Land::Coast | Land::Autumn => (40, 1),
        Land::Lagoon | Land::Port | Land::Blossom | Land::Salt | Land::Summit | Land::Metro | Land::Timber | Land::Gorge | Land::Airfield => (0, 0),
        Land::Volcano => (16, 3),
    };
    // An arch of rock may be wide, a roof may not.
    let widest = if long == 16 { 18.0 } else { HALF_WIDTH + 1.1 };
    let mut found: Vec<(usize, usize)> = Vec::new();
    let mut i = 40;
    while i + long + 60 < nodes.len() && found.len() < most {
        let part = &nodes[i - 8..i + long + 8];
        let calm = part.iter().all(|n| n.road && n.fly.is_none() && n.up.y > 0.975 && n.fwd.y.abs() < 0.16 && n.half < widest);
        let gate = track.gates.iter().chain([&track.start]).any(|g| (i.saturating_sub(24)..i + long + 24).contains(&g.node));
        let alone = part.iter().step_by(6).all(|n| {
            nodes.iter().enumerate().step_by(4).all(|(k, o)| {
                let d = o.pos - n.pos;
                (i - 40..i + long + 40).contains(&k) || d.x * d.x + d.z * d.z > 26.0 * 26.0
            })
        });
        // On the ground, not on a bridge. Nothing comes flying out of a jump into a roof.
        let grounded = part.iter().step_by(6).all(|n| n.pos.y - track.ground.high(n.pos.x, n.pos.z) < 2.5);
        let landing = nodes[i.saturating_sub(70)..i].iter().any(|n| !n.road);
        if calm && !gate && alone && grounded && !landing {
            found.push((i, i + long));
            i += long + if track.ground.land == Land::Canyon { 90 } else { 220 };
        } else {
            i += 6;
        }
    }
    found
}

/// Puts the roofs up. The lamps in them go into the second shape.
pub fn cover(solid: &mut Shape, glow: &mut Shape, track: &Track) {
    for (from, to) in covers(track) {
        match track.ground.land {
            _ if track.nodes[from].roof => journeys::roof(solid, glow, track, from, to),
            Land::Winter if track.base() == "thin-ice" => cave(solid, glow, track, from, to),
            Land::Canyon | Land::Volcano => arch(solid, track, (from + to) / 2),
            Land::City => ribs(solid, glow, track, from, to),
            Land::Autumn => barn(solid, glow, track, from, to),
            _ => gallery(solid, glow, track, from, to),
        }
    }
}

/// A tunnel through old ice, wider and higher than the road, with light behind its walls.
fn cave(solid: &mut Shape, glow: &mut Shape, track: &Track, from: usize, to: usize) {
    let blue = on(LinearRgba::rgb(1.0, 1.0, 1.0), Skin::Frozen);
    let around = 30usize;
    let more = spare(track, from, to);
    let rows = (to - from) / 3;
    let node = |j: usize| &track.nodes[(from + j * 3).min(to)];
    let inside = |i: usize, j: usize| {
        let a = -0.25 + i as f32 / around as f32 * (std::f32::consts::PI + 0.5);
        let n = node(j);
        let p = n.pos.as_vec3() * 0.075 + Vec3::new(a.cos(), a.sin(), 0.0) * 1.7;
        // It opens up at both ends and in a hall in the middle.
        let s = j as f32 / rows as f32;
        let hall = (1.0 - (s * 2.0 - 1.0).abs()).min(1.0) * 4.5 + (s * 14.0 - 13.0).max(0.0) * 3.0;
        let bump = (noise(p, 0) - 0.5) * 4.6 + (noise(p * 3.1, 0) - 0.5) * 1.5;
        at(n, a.cos() * (11.8 + more + hall * 0.8 + bump).max(10.0 + more), a.sin() * (9.0 + hall + bump).max(6.6) - 1.0)
    };
    // The faces look inward.
    let points: Vec<_> = (0..=rows)
        .flat_map(|j| (0..=around).map(move |i| (i, j)))
        .map(|(i, j)| {
            let (l, r) = (inside(i.saturating_sub(1), j), inside((i + 1).min(around), j));
            let (d, u) = (inside(i, j.saturating_sub(1)), inside(i, (j + 1).min(rows)));
            let p = inside(i, j);
            let n = (r - l).cross(u - d).normalize_or(Vec3::Y);
            let to = at(node(j), 0.0, 3.0) - p;
            (p, if n.dot(to) > 0.0 { n } else { -n }, blue, Vec2::ZERO)
        })
        .collect();
    solid.net(&points, around + 1, |_| true);
    let back: Vec<_> = (0..=rows)
        .flat_map(|j| (0..=around).rev().map(move |i| j * (around + 1) + i))
        .map(|k| {
            let (p, n, _, uv) = points[k];
            let j = k / (around + 1);
            let up = at(node(j), 0.0, 1.0);
            let out = (p - up) * 0.22 + (p - up).normalize() * 2.5 - Vec3::Y * if k % (around + 1) < 2 || k % (around + 1) > around - 2 { 5.0 } else { 0.0 };
            (p + out, -n, on(LinearRgba::rgb(0.74, 0.79, 0.86), Skin::Snow), uv)
        })
        .collect();
    solid.net(&back, around + 1, |_| true);
    // Both mouths, from the inner edge to the outer one.
    for (j, way) in [(0usize, true), (rows, false)] {
        for i in 0..around {
            let row = j * (around + 1);
            let (a, b) = (points[row + i].0, points[row + i + 1].0);
            let (c, d) = (back[row + around - i].0, back[row + around - i - 1].0);
            solid.quad(if way { [b, a, c, d] } else { [a, b, d, c] }, blue);
        }
    }
    let mut dice = fastrand::Rng::with_seed(7);
    for j in 1..rows {
        for _ in 0..3 {
            // Icicles, and light caught deep in the ice.
            let i = dice.usize(6..around - 6);
            let p = inside(i, j) + Vec3::Y * 0.6;
            let long = 0.8 + dice.f32().powi(3) * 3.6;
            if p.y - long > node(j).pos.y as f32 + 5.2 {
                solid.lathe(p, p - Vec3::Y * long, &[(0.0, 0.10 + long * 0.09), (0.5, 0.05 + long * 0.035), (1.0, 0.0)], 6, |_| blue);
            }
        }
        if j % 5 == 2 {
            for i in [3usize, around - 3] {
                let (p, n) = (inside(i, j), points[j * (around + 1) + i].1);
                glow.lathe(p - n * 0.15, p + n * 0.25, &[(0.0, 0.42), (0.6, 0.30), (1.0, 0.0)], 9, |_| LinearRgba::WHITE);
            }
        }
    }
}

/// Stretches a line of points across the road from one node to another. Both sides show.
fn sheet(shape: &mut Shape, track: &Track, (from, to): (usize, usize), line: &[(f32, f32)], color: LinearRgba) {
    for i in (from..to).step_by(4) {
        let (a, b) = (&track.nodes[i], &track.nodes[(i + 4).min(to)]);
        for pair in line.windows(2) {
            let q = [at(a, pair[0].0, pair[0].1), at(a, pair[1].0, pair[1].1), at(b, pair[1].0, pair[1].1), at(b, pair[0].0, pair[0].1)];
            shape.quad(q, color);
        }
    }
}

/// A road under a roof against falling stones: a wall to one side, pillars to the other.
fn gallery(solid: &mut Shape, glow: &mut Shape, track: &Track, from: usize, to: usize) {
    let grey = on(LinearRgba::rgb(0.30, 0.295, 0.285), Skin::Concrete);
    let top = on(LinearRgba::BLACK, Skin::Land);
    let side = {
        let n = &track.nodes[(from + to) / 2];
        let high = |s: f64| {
            let p = n.pos + n.right() * s * 22.0;
            track.ground.high(p.x, p.z)
        };
        if high(1.0) > high(-1.0) { 1.0f32 } else { -1.0 }
    };
    let flip = |line: &[(f32, f32)]| -> Vec<(f32, f32)> {
        let line = line.iter().map(|(x, y)| (x * side, *y));
        if side > 0.0 { line.collect() } else { line.rev().collect() }
    };
    let w = 9.6 + spare(track, from, to);
    let h = 7.4;
    // Inside: the wall and the ceiling. Outside: a sloping back that carries earth.
    sheet(solid, track, (from, to), &flip(&[(w, -0.6), (w, h - 1.2), (w - 1.4, h), (-w - 1.0, h)]), grey);
    sheet(solid, track, (from, to), &flip(&[(-w - 1.0, h), (-w - 1.0, h + 0.9)]), grey);
    sheet(solid, track, (from, to), &flip(&[(-w - 1.0, h + 0.9), (w, h + 1.5), (w + 9.0, h - 1.5), (w + 22.0, -4.0)]), top);
    for (k, i) in [from, to].into_iter().enumerate() {
        let n = &track.nodes[i];
        let line = flip(&[(w, -1.5), (w + 22.0, -4.0), (w + 9.0, h - 1.5), (w, h + 1.5), (-w - 1.0, h + 0.9), (-w - 1.0, h), (w - 1.4, h), (w, h - 1.2)]);
        // Two fans, as the outline bends in.
        for part in [[0usize, 1, 2], [0, 2, 3], [0, 3, 7], [7, 3, 6], [3, 4, 6], [4, 5, 6]] {
            let p = if side > 0.0 { part } else { part.map(|i| 7 - i) };
            let t = p.map(|i| at(n, line[i].0, line[i].1));
            let ahead = (t[1] - t[0]).cross(t[2] - t[0]).dot(n.fwd.as_vec3()) > 0.0;
            solid.triangle(if ahead == (k == 1) { t } else { [t[0], t[2], t[1]] }, grey);
        }
    }
    for i in (from..=to).step_by(8) {
        let n = &track.nodes[i];
        let turn = Transform::default().looking_to(n.fwd.as_vec3(), n.up.as_vec3()).rotation;
        let x = -side * (w + 0.45);
        solid.cuboid(Transform::from_translation(at(n, x, h / 2.0 - 1.0)).with_rotation(turn), Vec3::new(0.8, h + 2.0, 0.8), grey);
        solid.cuboid(Transform::from_translation(at(n, 0.0, h - 0.25)).with_rotation(turn), Vec3::new(w * 2.0, 0.5, 0.6), grey);
        if i % 16 == from % 16 {
            glow.cuboid(Transform::from_translation(at(n, side * 4.0, h - 0.55)).with_rotation(turn), Vec3::new(0.35, 0.08, 3.4), LinearRgba::WHITE);
        }
    }
}

/// Red rock that grows over the road.
fn arch(solid: &mut Shape, track: &Track, node: usize) {
    let n = &track.nodes[node];
    let seed = node as f32 * 0.7;
    let lean = (noise(Vec3::splat(seed), 0) - 0.5) * 9.0;
    let more = spare(track, node, node);
    let (across, up) = (15usize, 26usize);
    let place = |i: usize, j: usize| {
        let a = j as f32 / up as f32 * std::f32::consts::PI;
        let b = (i % across) as f32 / across as f32 * TAU;
        // Thick feet, a thin middle.
        let foot = (1.0 - a.sin()).powi(2);
        let thick = 2.4 + 3.2 * foot + (noise(Vec3::new(a * 2.2, seed, 0.0), 0) - 0.5) * 2.4;
        let line = Vec3::new(-a.cos() * (19.0 + more), a.sin() * (15.0 + more * 0.3) - 5.0 * foot, lean * a.cos());
        let out = Vec3::new(-a.cos() * b.cos(), a.sin() * b.cos(), b.sin() * 1.25);
        let bump = 1.0 + (noise(line * 0.22 + out * 1.3 + seed, 0) - 0.5) * 0.9;
        line + out * thick * bump
    };
    let turn = Transform::from_translation(n.pos.as_vec3()).looking_to(Vec3::new(n.fwd.x as f32, 0.0, n.fwd.z as f32), Vec3::Y);
    let points: Vec<_> = (0..=up)
        .flat_map(|j| (0..=across).map(move |i| (i, j)))
        .map(|(i, j)| {
            let (low, high) = (j.saturating_sub(1), (j + 1).min(up));
            let slope = (place(i, high) - place(i, low)).cross(place(i + 1, j) - place(i + across - 1, j)).normalize_or(Vec3::Y);
            (turn * place(i, j), turn.rotation * slope, on(LinearRgba::BLACK, Skin::Land), Vec2::ZERO)
        })
        .collect();
    let turned: Vec<_> = (0..=up).flat_map(|j| (0..=across).rev().map(move |i| j * (across + 1) + i)).map(|k| points[k]).collect();
    solid.net(&turned, across + 1, |_| true);
}

/// Hoops of light over the street.
fn ribs(solid: &mut Shape, glow: &mut Shape, track: &Track, from: usize, to: usize) {
    let dark = on(rgb(0.13, 0.15, 0.18), Skin::Painted);
    let more = spare(track, from, to);
    let (foot, top) = (10.4 + more, 7.8 + more);
    for i in (from..=to).step_by(9) {
        let n = &track.nodes[i];
        let line = [(-foot, -0.8), (-foot, 4.6), (-top, 7.6), (top, 7.6), (foot, 4.6), (foot, -0.8)];
        for pair in line.windows(2) {
            let (p, q) = (at(n, pair[0].0, pair[0].1), at(n, pair[1].0, pair[1].1));
            solid.tube(p, q, 0.34, dark);
            let inside = (at(n, 0.0, 3.0) - (p + q) / 2.0).normalize() * 0.33;
            glow.tube(p + inside, q + inside, 0.06, LinearRgba::WHITE);
        }
    }
    for (x, y) in [(-top, 7.6), (top, 7.6), (-foot, 4.6), (foot, 4.6)] {
        for i in (from..to).step_by(9) {
            solid.tube(at(&track.nodes[i], x, y), at(&track.nodes[(i + 9).min(to)], x, y), 0.16, dark);
        }
    }
}

/// A wooden bridge house, red with a dark roof.
fn barn(solid: &mut Shape, glow: &mut Shape, track: &Track, from: usize, to: usize) {
    let red = on(rgb(0.52, 0.15, 0.10), Skin::Painted);
    let wood = on(rgb(0.42, 0.30, 0.20), Skin::Painted);
    let roof = on(rgb(0.25, 0.24, 0.25), Skin::Roof);
    let more = spare(track, from, to);
    let (w, h, ridge) = (9.7 + more, 5.6, 10.2 + more * 0.4);
    for (x, way) in [(w, 1.0f32), (-w, -1.0)] {
        // Boards low and high, open in between.
        for (low, high) in [(-1.2, 1.9), (4.4, h)] {
            for (out, color) in [(0.0, wood), (0.22, red)] {
                let x = x + way * out;
                let line = if (way > 0.0) == (out == 0.0) { [(x, low), (x, high)] } else { [(x, high), (x, low)] };
                sheet(solid, track, (from, to), &line, color);
            }
        }
    }
    sheet(solid, track, (from, to), &[(w + 1.3, h - 0.55), (0.0, ridge)], wood);
    sheet(solid, track, (from, to), &[(0.0, ridge), (-w - 1.3, h - 0.55)], wood);
    sheet(solid, track, (from, to), &[(-w - 1.3, h - 0.30), (0.0, ridge + 0.28)], roof);
    sheet(solid, track, (from, to), &[(0.0, ridge + 0.28), (w + 1.3, h - 0.30)], roof);
    for i in (from..=to).step_by(8) {
        let n = &track.nodes[i];
        for (a, b) in [((-w, -1.0), (-w, h)), ((w, -1.0), (w, h)), ((-w, h - 0.1), (w, h - 0.1)), ((-w, h), (0.0, ridge - 0.15)), ((w, h), (0.0, ridge - 0.15)), ((0.0, h - 0.1), (0.0, ridge - 0.2))] {
            solid.tube(at(n, a.0, a.1), at(n, b.0, b.1), 0.17, wood);
        }
        if i % 16 == from % 16 {
            glow.lathe(at(n, 0.0, h - 0.62), at(n, 0.0, h - 0.30), &[(0.0, 0.05), (0.3, 0.17), (1.0, 0.10)], 10, |_| LinearRgba::WHITE);
        }
    }
    for (i, way) in [(from, -1.0f32), (to, 1.0)] {
        let n = &track.nodes[i];
        let end = [at(n, -w, h - 0.1), at(n, w, h - 0.1), at(n, 0.0, ridge)];
        for t in [end, [end[1], end[0], end[2]]] {
            solid.triangle(t.map(|p| p + n.fwd.as_vec3() * way * 0.02), red);
        }
    }
}

/// A hot-air balloon.
pub fn balloon(shape: &mut Shape, p: Vec3, size: f32, colors: [LinearRgba; 2]) {
    let line = [(0.0, 0.10), (0.10, 0.17), (0.28, 0.37), (0.48, 0.50), (0.66, 0.52), (0.82, 0.42), (0.94, 0.22), (1.0, 0.0)];
    let count = 16;
    for k in 0..line.len() - 1 {
        for i in 0..count {
            let v = |i: usize, k: usize| {
                let a = i as f32 / count as f32 * TAU;
                let r = line[k].1 * size;
                Vec3::new(a.cos() * r, line[k].0 * size * 1.12, -a.sin() * r)
            };
            let q = [v(i, k), v(i + 1, k), v(i + 1, k + 1), v(i, k + 1)];
            let n = q.map(|c| (c - Vec3::Y * size * 0.62).normalize());
            shape.smooth_quad(q.map(|c| c + p), n, [Vec2::ZERO; 4], on(colors[i / 2 % 2], Skin::Painted));
        }
    }
    let basket = p - Vec3::Y * size * 0.22;
    let brown = on(rgb(0.45, 0.31, 0.19), Skin::Painted);
    shape.cuboid(Transform::from_translation(basket), Vec3::new(0.13, 0.10, 0.13) * size, brown);
    for (x, z) in [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)] {
        let corner = Vec3::new(x, 0.0, z) * size * 0.06;
        shape.tube(basket + corner, p + corner * 1.5, 0.05, brown);
    }
}
