//! Trees of many species. Each has a full mesh for near, a light one for the middle distance, and a solid core of a few
//! faces that is there at any distance and throws the shadow. All three grow around the same frame.

use bevy::prelude::*;
use fastrand::Rng;
use tenths_sim::ground::Land;

use crate::flora_art::{Sprig, spot};
use crate::noise::{fbm2, noise, rows};
use crate::shape::{Shape, Skin, on};

const TAU: f32 = std::f32::consts::TAU;
/// Turns each branch away from the one before.
const GOLD: f32 = 2.399_963;

#[derive(Clone, Copy, PartialEq)]
enum Species {
    Spruce,
    SnowSpruce,
    Pine,
    Larch,
    Birch,
    Oak,
    Maple,
    Beech,
    Poplar,
    Willow,
    Cherry,
    Cypress,
    Olive,
    Acacia,
    Bare,
}

/// A species in the colour of its season.
type Kind = (Species, [f32; 3]);

const KINDS: [Kind; 27] = [
    (Species::Spruce, [0.058, 0.118, 0.052]),
    (Species::Spruce, [0.042, 0.090, 0.050]),
    (Species::SnowSpruce, [0.66, 0.73, 0.78]),
    (Species::Pine, [0.080, 0.125, 0.046]),
    (Species::Pine, [0.058, 0.108, 0.056]),
    (Species::Larch, [0.125, 0.190, 0.050]),
    (Species::Larch, [0.500, 0.270, 0.042]),
    (Species::Birch, [0.150, 0.220, 0.052]),
    (Species::Birch, [0.640, 0.430, 0.045]),
    (Species::Oak, [0.088, 0.145, 0.032]),
    (Species::Oak, [0.370, 0.140, 0.030]),
    (Species::Maple, [0.100, 0.175, 0.038]),
    (Species::Maple, [0.560, 0.080, 0.022]),
    (Species::Maple, [0.660, 0.235, 0.025]),
    (Species::Beech, [0.115, 0.190, 0.036]),
    (Species::Beech, [0.520, 0.290, 0.036]),
    (Species::Poplar, [0.112, 0.180, 0.044]),
    (Species::Poplar, [0.620, 0.460, 0.050]),
    (Species::Willow, [0.150, 0.205, 0.058]),
    (Species::Willow, [0.460, 0.380, 0.070]),
    (Species::Cherry, [0.860, 0.560, 0.610]),
    (Species::Cypress, [0.044, 0.086, 0.036]),
    (Species::Olive, [0.150, 0.178, 0.098]),
    (Species::Acacia, [0.130, 0.158, 0.046]),
    (Species::Acacia, [0.235, 0.205, 0.070]),
    (Species::Bare, [0.170, 0.128, 0.094]),
    (Species::Bare, [0.500, 0.530, 0.580]),
];

/// Different trees of each kind.
const SEEDS: usize = 2;
pub const COUNT: usize = KINDS.len() * SEEDS;

/// How a tree with a crown grows. Lengths are shares of its height.
struct Habit {
    leaf: Sprig,
    bark: Sprig,
    wood: [f32; 3],
    girth: f32,
    /// Where the crown starts and how many clumps of leaves it has.
    low: f32,
    clumps: usize,
    /// How far they stand out, how big they are and how flat.
    reach: f32,
    size: f32,
    flat: f32,
    /// How far out at which height of the crown.
    outline: fn(f32) -> f32,
    lean: f32,
}

fn habit(species: Species) -> Habit {
    let usual = Habit {
        leaf: Sprig::Oak,
        bark: Sprig::Bark,
        wood: [0.150, 0.115, 0.085],
        girth: 0.030,
        low: 0.40,
        clumps: 10,
        reach: 0.21,
        size: 0.150,
        flat: 0.80,
        outline: |t| (1.0 - (t * 1.5 - 0.45).powi(2)).max(0.0),
        lean: 0.05,
    };
    match species {
        Species::Oak => Habit { girth: 0.040, reach: 0.27, low: 0.36, clumps: 11, ..usual },
        Species::Maple => Habit { leaf: Sprig::Maple, low: 0.34, reach: 0.21, ..usual },
        Species::Beech => Habit { leaf: Sprig::Beech, wood: [0.27, 0.25, 0.22], low: 0.30, reach: 0.19, clumps: 11, outline: |t| (1.0 - t * 0.85) * (0.6 + t), ..usual },
        Species::Birch => Habit {
            leaf: Sprig::Birch,
            bark: Sprig::PaleBark,
            wood: [0.78, 0.76, 0.71],
            girth: 0.018,
            low: 0.34,
            reach: 0.13,
            size: 0.115,
            flat: 1.10,
            outline: |t| (1.0 - t * 0.75) * (0.7 + t * 0.6),
            lean: 0.09,
            ..usual
        },
        Species::Poplar => Habit { leaf: Sprig::Birch, girth: 0.024, low: 0.17, clumps: 11, reach: 0.050, size: 0.082, flat: 1.45, outline: |t| 1.0 - t * 0.7, lean: 0.015, ..usual },
        Species::Willow => Habit { leaf: Sprig::Beech, girth: 0.042, low: 0.55, clumps: 9, reach: 0.25, size: 0.130, flat: 0.62, lean: 0.10, ..usual },
        Species::Cherry => Habit { leaf: Sprig::Blossom, wood: [0.120, 0.072, 0.060], low: 0.42, reach: 0.25, size: 0.145, flat: 0.70, lean: 0.10, ..usual },
        Species::Cypress => Habit { leaf: Sprig::Cypress, girth: 0.020, low: 0.10, clumps: 12, reach: 0.018, size: 0.075, flat: 1.60, outline: |t| 1.0 - t * 0.9, lean: 0.01, ..usual },
        Species::Olive => Habit { leaf: Sprig::Olive, wood: [0.21, 0.185, 0.15], girth: 0.050, low: 0.46, clumps: 9, reach: 0.27, size: 0.165, flat: 0.72, lean: 0.16, ..usual },
        Species::Acacia => Habit { leaf: Sprig::Olive, girth: 0.032, low: 0.80, clumps: 11, reach: 0.40, size: 0.150, flat: 0.34, outline: |t| 1.0 - t * 0.8, lean: 0.14, ..usual },
        Species::Pine => Habit {
            leaf: Sprig::Pine,
            wood: [0.36, 0.175, 0.090],
            girth: 0.026,
            low: 0.56,
            clumps: 10,
            reach: 0.19,
            size: 0.125,
            flat: 0.52,
            outline: |t| (1.0 - t * 0.8) * (0.55 + t),
            lean: 0.09,
            ..usual
        },
        Species::Bare => Habit { leaf: Sprig::Bare, wood: [0.17, 0.135, 0.105], low: 0.40, clumps: 9, reach: 0.22, size: 0.130, lean: 0.08, ..usual },
        Species::Spruce | Species::SnowSpruce | Species::Larch => Habit { girth: 0.016, low: 0.08, lean: 0.02, ..usual },
    }
}

/// The trunk and where the clumps of leaves are.
struct Frame {
    lean: Vec3,
    high: f32,
    clumps: Vec<(Vec3, f32)>,
}

impl Frame {
    fn new(habit: &Habit, seed: u64) -> Frame {
        let mut dice = Rng::with_seed(seed * 77 + 5);
        let lean = Vec3::new(dice.f32() - 0.5, 0.0, dice.f32() - 0.5).normalize_or(Vec3::X) * habit.lean;
        let high = 1.0 - habit.size * habit.flat * 0.8;
        let mut frame = Frame { lean, high, clumps: Vec::new() };
        let turn = dice.f32() * TAU;
        for i in 0..habit.clumps {
            let t = i as f32 / (habit.clumps - 1) as f32;
            let y = habit.low + (high - habit.low) * (t + (dice.f32() - 0.5) * 0.10).clamp(0.0, 1.0);
            let far = habit.reach * (habit.outline)(t) * (0.80 + dice.f32() * 0.40);
            let a = turn + i as f32 * GOLD;
            let middle = frame.stem(y / high) + Vec3::new(a.cos(), 0.0, a.sin()) * far;
            frame.clumps.push((middle, habit.size * (0.85 + dice.f32() * 0.30) * (1.0 - t * 0.22)));
        }
        frame
    }

    /// The middle of the trunk, 0 at the foot to 1 at the top.
    fn stem(&self, t: f32) -> Vec3 {
        self.lean * t * t + Vec3::Y * self.high * t
    }
}

/// A piece of wood with bark on it.
fn limb(tree: &mut Shape, (a, b): (Vec3, Vec3), (wide, thin): (f32, f32), count: usize, bark: Sprig, color: LinearRgba) {
    let from = tree.count();
    tree.lathe(a, b, &[(0.0, wide), (1.0, thin)], count, |_| color);
    tree.lay(from, (0..2).flat_map(|k| (0..=count).map(move |i| spot(bark, i as f32 / count as f32, 1.0 - k as f32))));
}

/// A sheet with a sprig that starts at `root`.
fn sheet(tree: &mut Shape, (root, tip): (Vec3, Vec3), side: Vec3, normal: Vec3, sprig: Sprig, color: LinearRgba) {
    let uv = [spot(sprig, 0.0, 1.0), spot(sprig, 1.0, 1.0), spot(sprig, 1.0, 0.0), spot(sprig, 0.0, 0.0)];
    tree.smooth_quad([root - side, root + side, tip + side, tip - side], [normal; 4], uv, color);
}

fn tinted(tint: [f32; 3], light: f32) -> LinearRgba {
    on(LinearRgba::rgb(tint[0], tint[1], tint[2]) * light, Skin::Leaf)
}

fn is_conifer(species: Species) -> bool {
    matches!(species, Species::Spruce | Species::SnowSpruce | Species::Larch)
}

/// How far the branches of a spruce reach at this height.
fn skirt(species: Species, t: f32) -> f32 {
    let wide = if species == Species::Larch { 0.185 } else { 0.225 };
    wide * (1.0 - t).powf(0.86) + 0.020
}

fn conifer(tree: &mut Shape, (species, tint): Kind, seed: u64, whorls: usize, near: bool) {
    let mut dice = Rng::with_seed(seed * 31 + species as u64);
    let sprig = match species {
        Species::SnowSpruce => Sprig::Snowy,
        Species::Larch => Sprig::Larch,
        _ => Sprig::Spruce,
    };
    for w in 0..whorls {
        let t = w as f32 / (whorls - 1) as f32;
        let y = 0.09 + t * 0.87;
        let long = skirt(species, t) * (0.86 + dice.f32() * 0.28);
        let count = if t < 0.6 { if near { 7 } else { 5 } } else { 4 };
        let turn = dice.f32() * TAU;
        // Old branches hang, young ones reach up.
        let droop = 0.60 - t * 0.85;
        for i in 0..count {
            let a = turn + (i as f32 + dice.f32() * 0.5) / count as f32 * TAU;
            let out = Vec3::new(a.cos(), 0.0, a.sin());
            let side = Vec3::Y.cross(out) * (long * if near { 0.50 } else { 0.78 } + 0.012);
            let light = 0.52 + 0.42 * t + dice.f32() * 0.28;
            let spine = [Vec3::Y * (y + 0.012), Vec3::Y * (y - long * droop * 0.50) + out * long * 0.55, Vec3::Y * (y - long * droop * 0.62) + out * long];
            // Snow comes from the picture, so the shader finds little that looks up.
            let normal = (out + Vec3::Y * if species == Species::SnowSpruce { 0.32 } else { 0.70 }).normalize();
            let color = tinted(tint, light);
            if !near {
                sheet(tree, (spine[0], spine[2]), side, normal, sprig, color);
                continue;
            }
            for k in 0..2 {
                let v = (1.0 - k as f32 * 0.5, 0.5 - k as f32 * 0.5);
                let uv = [spot(sprig, 0.0, v.0), spot(sprig, 1.0, v.0), spot(sprig, 1.0, v.1), spot(sprig, 0.0, v.1)];
                let (p, q) = (spine[k], spine[k + 1]);
                // The inside is in the shade of the rest.
                let shade = if k == 0 { tinted(tint, light * 0.62) } else { color };
                tree.smooth_quad([p - side, p + side, q + side, q - side], [normal; 4], uv, shade);
            }
        }
    }
}

/// `per` sheets in each clump, `grow` times as big as they are from near.
fn crown(tree: &mut Shape, habit: &Habit, frame: &Frame, tint: [f32; 3], seed: u64, per: usize, grow: f32) {
    let mut dice = Rng::with_seed(seed * 13 + 3);
    let middle = frame.lean * 0.6 + Vec3::Y * (habit.low + frame.high) * 0.5;
    for &(at, size) in &frame.clumps {
        let turn = dice.f32() * TAU;
        for i in 0..per {
            // Spread evenly over a ball.
            let y = 1.0 - 2.0 * (i as f32 + 0.5) / per as f32;
            let a = turn + i as f32 * GOLD;
            let flat = (1.0 - y * y).sqrt();
            let out = Vec3::new(flat * a.cos(), y, flat * a.sin());
            let squash = Vec3::new(1.0, habit.flat, 1.0);
            let root = at + out * size * squash * (0.10 + dice.f32() * 0.35);
            let wild = Vec3::new(dice.f32() - 0.5, dice.f32() - 0.5, dice.f32() - 0.5);
            let way = (out * squash + wild * 0.7 + Vec3::Y * 0.10).normalize_or(Vec3::Y);
            let long = size * grow * (0.82 + dice.f32() * 0.40);
            let tip = root + way * long;
            let side = way.cross(out + wild * 1.6).normalize_or(way.any_orthonormal_vector()) * long * 0.52;
            // Dark inside and below, light at the tips.
            let high = ((tip.y - habit.low) / (1.0 - habit.low)).clamp(0.0, 1.0);
            let light = (0.46 + 0.36 * high + 0.24 * y) * (0.80 + dice.f32() * 0.40);
            let normal = (out * 0.7 + Vec3::Y * 0.45 + (tip - middle) * 1.6).normalize_or(Vec3::Y);
            sheet(tree, (root, tip), side, normal, habit.leaf, tinted(tint, light.max(0.22)));
        }
    }
}

/// Strands of a willow, down from the clumps.
fn strands(tree: &mut Shape, frame: &Frame, tint: [f32; 3], seed: u64, per: usize) {
    let mut dice = Rng::with_seed(seed * 17 + 9);
    for &(at, size) in &frame.clumps {
        for i in 0..per {
            let a = (i as f32 + dice.f32() * 0.7) / per as f32 * TAU;
            let out = Vec3::new(a.cos(), 0.0, a.sin());
            let root = at + out * size * (0.75 + dice.f32() * 0.35);
            let long = (0.30 + dice.f32() * 0.22).min(root.y - 0.05);
            let side = Vec3::Y.cross(out) * (0.26 / per as f32 + 0.028);
            let color = tinted(tint, 0.55 + dice.f32() * 0.45);
            sheet(tree, (root, root - Vec3::Y * long + out * 0.035), side, (out + Vec3::Y * 0.6).normalize(), Sprig::Willow, color);
        }
    }
}

fn trunk(tree: &mut Shape, habit: &Habit, frame: &Frame, count: usize, pieces: usize) {
    let color = tinted(habit.wood, 1.0);
    let wide = |t: f32| habit.girth * ((1.0 - t * 0.82) + 0.55 * (1.0 - t).powi(9));
    for i in 0..pieces {
        let (a, b) = (i as f32 / pieces as f32, (i + 1) as f32 / pieces as f32);
        limb(tree, (frame.stem(a) - Vec3::Y * if i == 0 { 0.04 } else { 0.0 }, frame.stem(b)), (wide(a), wide(b)), count, habit.bark, color);
    }
}

fn parts(which: usize) -> (Kind, u64) {
    (KINDS[which / SEEDS], (which % SEEDS) as u64)
}

/// One mesh for each tree there is.
pub fn all(make: fn(usize) -> Mesh) -> Vec<Mesh> {
    let mut all: Vec<Option<Mesh>> = (0..COUNT).map(|_| None).collect();
    rows(&mut all, 1, |which, out| out[0] = Some(make(which)));
    all.into_iter().flatten().collect()
}

/// A full tree, a metre high.
pub fn near(which: usize) -> Mesh {
    let ((species, tint), seed) = parts(which);
    let habit = habit(species);
    let frame = Frame::new(&habit, seed);
    let mut tree = Shape::default();
    trunk(&mut tree, &habit, &frame, 7, 5);
    if is_conifer(species) {
        conifer(&mut tree, (species, tint), seed, 17, true);
        return tree.mesh();
    }
    let color = tinted(habit.wood, 0.85);
    for &(at, size) in &frame.clumps {
        // Branches leave the trunk below their leaves.
        let t = ((at.y - at.xz().length() * 0.8 - size * 0.3) / frame.high).clamp(0.12, 0.95);
        let root = frame.stem(t);
        let elbow = root.lerp(at, 0.55) - Vec3::Y * 0.02;
        let wide = habit.girth * 0.42 * (1.1 - t * 0.6);
        limb(&mut tree, (root, elbow), (wide, wide * 0.7), 5, habit.bark, color);
        limb(&mut tree, (elbow, at + Vec3::Y * size * 0.2), (wide * 0.7, wide * 0.25), 4, habit.bark, color);
    }
    let per = match species {
        Species::Bare => 9,
        Species::Willow => 14,
        Species::Poplar | Species::Cypress => 22,
        _ => 26,
    };
    crown(&mut tree, &habit, &frame, tint, seed, per, 1.0);
    if species == Species::Willow {
        strands(&mut tree, &frame, tint, seed, 8);
    }
    tree.mesh()
}

/// The same tree with a tenth of the faces.
pub fn middle(which: usize) -> Mesh {
    let ((species, tint), seed) = parts(which);
    let habit = habit(species);
    let frame = Frame::new(&habit, seed);
    let mut tree = Shape::default();
    trunk(&mut tree, &habit, &frame, 4, 2);
    if is_conifer(species) {
        conifer(&mut tree, (species, tint), seed, 8, false);
        return tree.mesh();
    }
    crown(&mut tree, &habit, &frame, tint, seed, if species == Species::Bare { 3 } else { 5 }, 1.45);
    if species == Species::Willow {
        strands(&mut tree, &frame, tint, seed, 3);
    }
    tree.mesh()
}

/// A ball with a rough outline and few faces.
fn lump(shape: &mut Shape, middle: Vec3, size: Vec3, seed: f32, tint: [f32; 3]) {
    const ACROSS: usize = 6;
    const UP: usize = 4;
    let mut points = Vec::with_capacity((ACROSS + 1) * (UP + 1));
    for j in 0..=UP {
        for i in 0..=ACROSS {
            let (a, b) = (-((i % ACROSS) as f32) / ACROSS as f32 * TAU, (j as f32 / UP as f32 - 0.5) * std::f32::consts::PI);
            let out = Vec3::new(a.cos() * b.cos(), b.sin(), a.sin() * b.cos());
            let p = middle + out * size * (0.78 + 0.44 * noise(out * 1.7 + seed, 0));
            points.push((p, (out + Vec3::Y * 0.25).normalize_or(Vec3::Y), tinted(tint, 0.42 + 0.22 * out.y), Vec2::ZERO));
        }
    }
    shape.net(&points, ACROSS + 1, |_| true);
}

/// The core of a tree, inside the leaves of the other two.
pub fn far(shape: &mut Shape, which: usize, foot: Vec3, tall: f32, turn: f32) {
    let ((species, tint), seed) = parts(which);
    let habit = habit(species);
    let place = Transform::from_translation(foot).with_rotation(Quat::from_rotation_y(turn)).with_scale(Vec3::splat(tall));
    if is_conifer(species) {
        let mut dice = Rng::with_seed((turn * 1000.0) as u64);
        for (low, high) in [(0.10, 0.52), (0.30, 0.72), (0.50, 0.88), (0.70, 0.99)] {
            let wide = skirt(species, low) * 0.80;
            let start = dice.f32() * TAU;
            let rim: Vec<Vec3> = (0..7)
                .map(|i| {
                    let a = start + i as f32 / 7.0 * TAU;
                    let out = wide * (0.84 + dice.f32() * 0.26);
                    Vec3::new(a.cos() * out, low - 0.02, -a.sin() * out)
                })
                .collect();
            let top = Vec3::Y * high;
            for i in 0..7 {
                let (a, b) = (rim[i], rim[(i + 1) % 7]);
                let n = |p: Vec3| place.rotation * (p.with_y(0.0).normalize_or(Vec3::X) + Vec3::Y * 0.5).normalize();
                shape.smooth_quad([place * a, place * b, place * top, place * top], [n(a), n(b), n(a), n(a)], [Vec2::ZERO; 4], tinted(tint, 0.40 + low * 0.22));
            }
        }
        return;
    }
    let frame = Frame::new(&habit, seed);
    let wood = tinted(habit.wood, 0.6);
    shape.lathe(foot - Vec3::Y * 0.4, place * frame.stem(0.92), &[(0.0, tall * habit.girth), (1.0, tall * habit.girth * 0.35)], 5, |_| wood);
    if species == Species::Bare {
        for &(at, _) in frame.clumps.iter().step_by(2) {
            let root = place * frame.stem((at.y - 0.22).max(0.2) / frame.high);
            shape.lathe(root, place * at, &[(0.0, tall * 0.007), (1.0, tall * 0.002)], 3, |_| wood);
        }
        return;
    }
    // Three groups of clumps, one over the other, each a lump of its own.
    let groups = if matches!(species, Species::Acacia) { 2 } else { 3 };
    let per = frame.clumps.len().div_ceil(groups);
    for (k, group) in frame.clumps.chunks(per).enumerate() {
        let mean = group.iter().map(|c| c.0).sum::<Vec3>() / group.len() as f32;
        let wide = group.iter().map(|c| (c.0 - mean).xz().length() + c.1 * 0.62).sum::<f32>() / group.len() as f32;
        let high = group.iter().map(|c| (c.0 - mean).y.abs()).fold(0.0, f32::max) + habit.size * habit.flat * 0.66;
        lump(shape, place * mean, Vec3::new(wide, high, wide) * tall, turn * 5.0 + k as f32 * 3.7, tint);
    }
}

/// Which tree grows there and how high against its usual height. None where the land has plants of its own.
pub fn pick(seed: u64, land: Land, foot: Vec3, luck: f32) -> Option<(usize, f32)> {
    use Species::*;
    let list: &[(Species, usize, f32)] = match land {
        Land::Coast if foot.y < 5.0 => &[(Olive, 0, 0.75), (Pine, 0, 1.1), (Olive, 0, 0.7), (Pine, 1, 1.15)],
        Land::Coast => &[(Olive, 0, 0.75), (Cypress, 0, 1.2), (Pine, 0, 1.15), (Pine, 1, 1.2), (Oak, 0, 1.0), (Birch, 0, 1.05), (Oak, 0, 1.05), (Beech, 0, 1.0), (Willow, 0, 0.9)],
        Land::Alps if foot.y > 95.0 => &[(Larch, 0, 0.8), (Spruce, 1, 0.7), (Pine, 1, 0.6)],
        Land::Alps => &[(Larch, 0, 1.0), (Larch, 0, 1.1), (Spruce, 0, 1.0), (Spruce, 1, 1.1), (Spruce, 0, 1.1), (Pine, 1, 1.0), (Spruce, 1, 1.0), (Birch, 0, 0.8)],
        Land::Canyon | Land::Gorge => &[(Acacia, 0, 1.25), (Olive, 0, 0.9), (Acacia, 1, 1.15), (Bare, 0, 1.0), (Acacia, 0, 1.1)],
        Land::Autumn => {
            &[(Larch, 1, 1.1), (Birch, 1, 1.05), (Birch, 1, 1.0), (Beech, 1, 1.0), (Maple, 2, 1.0), (Maple, 1, 0.95), (Oak, 1, 1.0), (Maple, 2, 0.9), (Poplar, 1, 1.2), (Spruce, 1, 1.1), (Willow, 1, 0.9)]
        }
        Land::Winter => &[(Bare, 1, 0.85), (SnowSpruce, 0, 1.0), (SnowSpruce, 0, 1.1), (Spruce, 1, 1.05), (SnowSpruce, 0, 0.95), (Pine, 1, 1.05), (Bare, 1, 0.8)],
        Land::City | Land::Port | Land::Metro => &[(Cherry, 0, 0.85), (Beech, 0, 1.1), (Maple, 0, 1.05), (Poplar, 0, 1.6), (Beech, 0, 1.05), (Cherry, 0, 0.8), (Maple, 0, 1.0)],
        Land::Blossom => &[(Cherry, 0, 1.0), (Cherry, 0, 1.1), (Cherry, 0, 0.9), (Maple, 2, 0.9), (Cherry, 0, 1.0), (Cherry, 0, 1.15), (Pine, 1, 1.2)],
        Land::Timber => &[(Spruce, 0, 1.1), (Pine, 0, 1.2), (Spruce, 1, 1.15), (Pine, 1, 1.1), (Spruce, 0, 1.0), (Larch, 0, 1.1), (Pine, 0, 1.25), (Birch, 0, 1.0)],
        Land::Airfield => &[(Birch, 0, 1.0), (Oak, 0, 1.0), (Poplar, 0, 1.2), (Birch, 0, 1.1), (Beech, 0, 1.0), (Pine, 1, 1.1)],
        Land::Summit => &[(Larch, 0, 0.8), (Spruce, 1, 0.8), (Pine, 1, 0.7), (Spruce, 0, 0.85)],
        Land::Lagoon | Land::Volcano | Land::Salt => return None,
    };
    // Neighbours are of one kind, with a few strangers between them.
    let grove = fbm2(foot.xz() / 62.0 + (seed % 89) as f32 * 3.1, 3);
    let share = ((grove - 0.5) * 2.1 + 0.5 + (luck - 0.5) * 0.30).clamp(0.0, 0.999);
    let (species, season, high) = list[(share * list.len() as f32) as usize];
    let kind = KINDS.iter().enumerate().filter(|(_, k)| k.0 == species).nth(season)?.0;
    Some((kind * SEEDS + ((luck * 97.0) as usize) % SEEDS, high * (0.88 + 0.24 * (luck * 31.0).fract())))
}
