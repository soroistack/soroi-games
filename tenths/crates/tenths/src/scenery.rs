//! What stands on the land: trees, rocks, houses, towers, and roofs over the road.

use bevy::prelude::*;
use tenths_sim::ground::{Land, Thing};
use tenths_sim::track::{HALF_WIDTH, Track};

use crate::noise::noise;
use crate::road::at;
use crate::shape::{Shape, Skin, on, rgb};

const TAU: f32 = std::f32::consts::TAU;

/// How a crown of leaves is coloured, for each kind of tree with leaves.
pub const CROWNS: [[LinearRgba; 3]; 2] = [
    [LinearRgba::rgb(0.085, 0.155, 0.030), LinearRgba::rgb(0.120, 0.185, 0.040), LinearRgba::rgb(0.070, 0.135, 0.035)],
    [LinearRgba::rgb(0.62, 0.225, 0.020), LinearRgba::rgb(0.72, 0.400, 0.030), LinearRgba::rgb(0.45, 0.085, 0.018)],
];

fn bark() -> LinearRgba {
    on(LinearRgba::rgb(0.075, 0.055, 0.040), Skin::Leaf)
}

/// A tree with a round crown, a metre high: a trunk and many small sheets full of leaves.
pub fn leafy(seed: u64, color: LinearRgba) -> Mesh {
    let mut dice = fastrand::Rng::with_seed(seed + 40);
    let mut tree = Shape::default();
    let top = Vec3::new((dice.f32() - 0.5) * 0.06, 0.55, (dice.f32() - 0.5) * 0.06);
    tree.lathe(Vec3::NEG_Y * 0.03, top, &[(0.0, 0.034), (0.12, 0.022), (1.0, 0.010)], 7, |_| bark());
    let mut puffs = vec![(Vec3::new(0.0, 0.70, 0.0), 0.24)];
    for i in 0..6 {
        let a = (i as f32 + dice.f32() * 0.6) / 6.0 * TAU;
        let p = Vec3::new(a.cos() * 0.19, 0.50 + dice.f32() * 0.24, a.sin() * 0.19);
        tree.tube(top * 0.75, p, 0.006, bark());
        puffs.push((p, 0.13 + dice.f32() * 0.05));
    }
    // The wood hides behind a leaf in the middle of the picture.
    tree.dip(Vec2::splat(0.5));
    for (middle, size) in puffs {
        let count = (size * 190.0) as usize;
        for i in 0..count {
            // Spread evenly over a ball.
            let y = 1.0 - 2.0 * (i as f32 + 0.5) / count as f32;
            let a = i as f32 * 2.399_963 + dice.f32() * 0.5;
            let out = Vec3::new((1.0 - y * y).sqrt() * a.cos(), y, (1.0 - y * y).sqrt() * a.sin());
            let p = middle + out * size * (0.62 + dice.f32() * 0.30) * Vec3::new(1.0, 0.86, 1.0);
            let face = (out + Vec3::new(dice.f32() - 0.5, dice.f32() - 0.5, dice.f32() - 0.5) * 1.1).normalize_or(Vec3::Y);
            let (r, u) = face.any_orthonormal_pair();
            let half = 0.060 + dice.f32() * 0.030;
            // Darker inside and below, so the crown has depth.
            let light = (0.55 + 0.35 * (p.y - 0.4) / 0.5 + 0.25 * y) * (0.80 + dice.f32() * 0.4);
            let tint = on(color * light.max(0.25), Skin::Leaf);
            let n = (out * 0.8 + Vec3::Y * 0.45 + (p - Vec3::Y * 0.6)).normalize();
            tree.smooth_quad(
                [p - r * half - u * half, p + r * half - u * half, p + r * half + u * half, p - r * half + u * half],
                [n; 4],
                [Vec2::new(0.0, 1.0), Vec2::new(1.0, 1.0), Vec2::new(1.0, 0.0), Vec2::new(0.0, 0.0)],
                tint,
            );
        }
    }
    tree.mesh()
}

/// A lump with a rough skin: a rock, or a tree too far away to have leaves.
fn lump(shape: &mut Shape, middle: Vec3, size: Vec3, seed: f32, rough: f32, parts: (usize, usize), color: LinearRgba) {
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

pub fn rock(shape: &mut Shape, t: &Thing) {
    let (r, tall) = (t.radius as f32 * 1.15, t.tall as f32);
    let foot = t.foot.as_vec3();
    let parts = if r > 1.8 { (14, 9) } else { (9, 6) };
    lump(shape, foot + Vec3::Y * tall * 0.22, Vec3::new(r, tall * 0.8, r * 0.85), t.turn as f32 * 9.0, 1.1, parts, on(LinearRgba::BLACK, Skin::Land));
}

/// A tree of a few faces for far away. The full one stands around it when you are near.
pub fn far_tree(shape: &mut Shape, land: Land, t: &Thing, kind: usize) {
    let (foot, tall) = (t.foot.as_vec3(), t.tall as f32);
    let seed = t.turn as f32;
    if land == Land::Canyon {
        return cactus(shape, t);
    }
    if let Some(crown) = crown(land, kind) {
        let color = on(CROWNS[crown][kind % 3] * 0.62, Skin::Leaf);
        shape.lathe(foot, foot + Vec3::Y * tall * 0.5, &[(0.0, tall * 0.03), (1.0, tall * 0.015)], 5, |_| bark());
        lump(shape, foot + Vec3::Y * tall * 0.64, Vec3::new(0.23, 0.19, 0.23) * tall, seed * 5.0, 0.7, (7, 5), color);
        return;
    }
    far_spruce(shape, foot, tall, seed);
}

pub fn far_spruce(shape: &mut Shape, foot: Vec3, tall: f32, seed: f32) {
    let tone = 0.75 + (seed * 7.0).fract() * 0.5;
    let green = on(LinearRgba::rgb(0.026 * tone, 0.052 * tone, 0.024 * tone), Skin::Leaf);
    for (low, high, wide) in [(0.10, 0.62, 0.15), (0.36, 0.84, 0.105), (0.60, 0.97, 0.06)] {
        shape.lathe(foot, foot + Vec3::Y * tall, &[(low, tall * wide), (high, 0.02)], 6, |_| green);
    }
}

/// Which crown a tree has here, or None for a spruce.
pub fn crown(land: Land, kind: usize) -> Option<usize> {
    match land {
        Land::Autumn => (kind % 5 != 4).then_some(1),
        Land::City => Some(0),
        Land::Coast => (kind % 3 == 0).then_some(0),
        _ => None,
    }
}

fn cactus(shape: &mut Shape, t: &Thing) {
    let (foot, tall) = (t.foot.as_vec3(), t.tall as f32);
    let green = on(LinearRgba::rgb(0.075, 0.115, 0.045), Skin::Leaf);
    let luck = (t.turn as f32 * 5.3).fract();
    if luck < 0.45 {
        // A dry bush.
        let dry = on(LinearRgba::rgb(0.23, 0.17, 0.075) * (0.7 + luck), Skin::Leaf);
        return lump(shape, foot + Vec3::Y * 0.35, Vec3::new(1.0, 0.65, 1.0) * (0.7 + luck), luck * 90.0, 1.5, (8, 5), dry);
    }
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
    if land == Land::City {
        return building(shape, t);
    }
    let luck = |k: f32| (t.turn as f32 * 3.7 * k + t.foot.x as f32 * 0.37 * k).sin().abs();
    let turn = Transform::from_translation(t.foot.as_vec3()).with_rotation(Quat::from_rotation_y(t.turn as f32));
    let (wide, deep, wall) = (8.6 + luck(1.0) * 1.6, 6.6 + luck(1.7) * 1.2, 3.1 + if luck(2.3) > 0.55 { 1.6 } else { 0.0 });
    let colors = match land {
        Land::Alps | Land::Winter => [rgb(0.48, 0.31, 0.19), rgb(0.38, 0.24, 0.15), rgb(0.58, 0.41, 0.26)],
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
    let glass = on(rgb(0.20, 0.27, 0.32), Skin::Steel);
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

fn building(shape: &mut Shape, t: &Thing) {
    let luck = |k: f32| ((t.foot.x as f32 * 12.9 * k + t.foot.z as f32 * 7.3).sin() * 437.5).fract().abs();
    let turn = Transform::from_translation(t.foot.as_vec3()).with_rotation(Quat::from_rotation_y(t.turn as f32));
    let (r, tall) = (t.radius as f32, t.tall as f32);
    let tones = [rgb(0.62, 0.58, 0.52), rgb(0.50, 0.33, 0.26), rgb(0.42, 0.45, 0.48), rgb(0.74, 0.70, 0.62), rgb(0.28, 0.31, 0.35)];
    let front = on(tones[(luck(1.0) * 4.99) as usize], Skin::Windows);
    let grey = on(LinearRgba::rgb(0.22, 0.22, 0.225), Skin::Concrete);
    let (wide, deep) = (r * (1.25 + luck(2.0) * 0.35), r * (1.15 + luck(3.0) * 0.3));
    let slab = |shape: &mut Shape, x: f32, low: f32, z: f32, size: Vec3, color: LinearRgba| {
        shape.cuboid(turn * Transform::from_xyz(x, low + size.y / 2.0, z), size, color);
    };
    slab(shape, 0.0, -4.0, 0.0, Vec3::new(wide + 0.8, 4.4, deep + 0.8), grey);
    slab(shape, 0.0, 0.0, 0.0, Vec3::new(wide, tall, deep), front);
    slab(shape, 0.0, tall, 0.0, Vec3::new(wide + 0.5, 0.7, deep + 0.5), grey);
    if tall > 26.0 {
        // Tall ones get narrower towards the top.
        slab(shape, 0.0, tall, 0.0, Vec3::new(wide * 0.68, tall * 0.35, deep * 0.68), front);
        slab(shape, 0.0, tall * 1.35, 0.0, Vec3::new(wide * 0.72, 0.6, deep * 0.72), grey);
        let top = turn * Vec3::new(0.0, tall * 1.35, 0.0);
        shape.tube(top, top + Vec3::Y * 9.0, 0.12, on(LinearRgba::rgb(0.4, 0.4, 0.4), Skin::Steel));
    } else {
        for i in 0..3 {
            let (x, z) = ((luck(4.0 + i as f32) - 0.5) * wide * 0.7, (luck(8.0 + i as f32) - 0.5) * deep * 0.7);
            slab(shape, x, tall + 0.5, z, Vec3::new(2.2, 1.3 + luck(5.0) * 1.2, 1.8), grey);
        }
    }
    // An awning over the shops at the bottom.
    let cloth = on([rgb(0.80, 0.24, 0.18), rgb(0.16, 0.42, 0.42), rgb(0.88, 0.66, 0.24)][(luck(6.0) * 2.99) as usize], Skin::Painted);
    slab(shape, 0.0, 3.0, deep / 2.0 + 0.7, Vec3::new(wide * 0.86, 0.14, 1.6), cloth);
}

/// Stretches of road that get a roof or an arch: the first and last node of each.
pub fn covers(track: &Track) -> Vec<(usize, usize)> {
    let nodes = &track.nodes;
    let (long, most) = match track.ground.land {
        Land::Alps | Land::Winter => (64, 2),
        Land::Canyon => (16, 5),
        Land::City => (44, 2),
        Land::Coast | Land::Autumn => (40, 1),
    };
    let mut found: Vec<(usize, usize)> = Vec::new();
    let mut i = 40;
    while i + long < nodes.len() - 60 && found.len() < most {
        let part = &nodes[i - 8..i + long + 8];
        let calm = part.iter().all(|n| n.road && n.fly.is_none() && n.up.y > 0.975 && n.fwd.y.abs() < 0.16 && n.half > HALF_WIDTH - 0.1);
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
            Land::Alps | Land::Winter | Land::Coast => gallery(solid, glow, track, from, to),
            Land::Canyon => arch(solid, track, (from + to) / 2),
            Land::City => ribs(solid, glow, track, from, to),
            Land::Autumn => barn(solid, glow, track, from, to),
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
    let (w, h) = (9.6, 7.4);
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
    let (across, up) = (15usize, 26usize);
    let place = |i: usize, j: usize| {
        let a = j as f32 / up as f32 * std::f32::consts::PI;
        let b = (i % across) as f32 / across as f32 * TAU;
        // Thick feet, a thin middle.
        let foot = (1.0 - a.sin()).powi(2);
        let thick = 2.4 + 3.2 * foot + (noise(Vec3::new(a * 2.2, seed, 0.0), 0) - 0.5) * 2.4;
        let line = Vec3::new(-a.cos() * 19.0, a.sin() * 15.0 - 5.0 * foot, lean * a.cos());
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
    for i in (from..=to).step_by(9) {
        let n = &track.nodes[i];
        let line = [(-10.4, -0.8), (-10.4, 4.6), (-7.8, 7.6), (7.8, 7.6), (10.4, 4.6), (10.4, -0.8)];
        for pair in line.windows(2) {
            let (p, q) = (at(n, pair[0].0, pair[0].1), at(n, pair[1].0, pair[1].1));
            solid.tube(p, q, 0.34, dark);
            let inside = (at(n, 0.0, 3.0) - (p + q) / 2.0).normalize() * 0.33;
            glow.tube(p + inside, q + inside, 0.06, LinearRgba::WHITE);
        }
    }
    for (x, y) in [(-7.8, 7.6), (7.8, 7.6), (-10.4, 4.6), (10.4, 4.6)] {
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
    let (w, h, ridge) = (9.7, 5.6, 10.2);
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
