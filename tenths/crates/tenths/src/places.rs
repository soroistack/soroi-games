//! What people left between the houses: squares and streets of the city, villages, farms, beaches, quays and old
//! mines. Only for the eye, so all of it stands where no car comes. Each square of the land has its own luck.

use std::collections::{HashMap, HashSet};
use std::f32::consts::{FRAC_PI_2, PI, TAU};

use bevy::prelude::*;
use fastrand::Rng;
use tenths_sim::ground::{Kind, Land};
use tenths_sim::track::Track;

use crate::field;
use crate::river::Rivers;
use crate::shape::{Shape, Skin, on, rgb};
use crate::town::{CARS, CLOTHS, awning, bar, bush, dark, drum, gable, glass, green, ledge, lip, paint, panel, parasol, pick, slab, steel, stone, taper, wood};

#[derive(Default)]
pub struct Town {
    pub solid: Shape,
    pub glow: Shape,
    /// Closed ways for things on wheels.
    pub paths: Vec<Vec<Vec3>>,
    /// Where people walk from one end to the other and back.
    pub walks: Vec<(Vec3, Vec3)>,
    /// Where animals graze, and how far around.
    pub meadows: Vec<(Vec3, f32)>,
}

/// Hard things stay this far from the road.
const ROOM: f32 = 14.0;
const BLOCK: f32 = 16.0;
/// How far from the road all this is worth it.
const REACH: f32 = 78.0;

fn block(p: Vec2) -> (i32, i32) {
    let b = (p / BLOCK).floor();
    (b.x as i32, b.y as i32)
}

struct Yard<'a> {
    track: &'a Track,
    rivers: &'a Rivers,
    taken: HashMap<(i32, i32), Vec<(Vec2, f32)>>,
    houses: Vec<(Vec2, f32, f32)>,
}

impl Yard<'_> {
    fn high(&self, p: Vec2) -> f32 {
        self.track.ground.high(p.x as f64, p.y as f64) as f32
    }

    fn on(&self, p: Vec2) -> Vec3 {
        Vec3::new(p.x, self.high(p), p.y)
    }

    fn block(&mut self, p: Vec2, radius: f32) {
        self.taken.entry(block(p)).or_default().push((p, radius));
    }

    /// Whether something this wide fits here on flat dry land.
    fn free(&self, p: Vec2, radius: f32) -> bool {
        let ground = &self.track.ground;
        let high = self.high(p);
        let start = self.track.start.pos.as_vec3().xz();
        if high < 1.3 || (ground.away(p.x as f64, p.y as f64) as f32) < ROOM + radius || start.distance(p) < 42.0 + radius {
            return false;
        }
        let flat = (0..6).map(|i| p + Vec2::from_angle(i as f32 * TAU / 6.0) * radius).chain([p]).all(|q| (self.high(q) - high).abs() < 0.12 + radius * 0.13 && self.rivers.wet(q.x, q.y) <= 0.0);
        let (x, z) = block(p);
        flat && (-1..2).flat_map(|i| (-1..2).map(move |j| (x + i, z + j))).all(|key| {
            self.taken.get(&key).into_iter().flatten().all(|(at, wide)| at.distance(p) > wide + radius)
        })
    }

    /// Whether there is a house around here.
    fn home(&self, p: Vec2, reach: f32) -> bool {
        self.houses.iter().any(|(at, radius, _)| at.distance(p) < radius + reach)
    }

    /// Squares of this size near the road, each with a place in it and its luck.
    fn squares(&self, size: f32, salt: u64) -> Vec<(Vec2, Rng)> {
        let mut seen: HashSet<(i32, i32)> = HashSet::new();
        let far = (REACH / size).ceil() as i32;
        for n in self.track.nodes.iter().step_by(8) {
            let at = (n.pos.as_vec3().xz() / size).floor().as_ivec2();
            seen.extend((-far..=far).flat_map(|x| (-far..=far).map(move |z| (at.x + x, at.y + z))));
        }
        let mut seen: Vec<_> = seen.into_iter().collect();
        seen.sort_unstable();
        seen.into_iter()
            .map(|(x, z)| {
                let place = (x as i64 as u64).wrapping_mul(0x9e37_79b9_7f4a_7c15) ^ (z as i64 as u64).wrapping_mul(0xc2b2_ae3d_27d4_eb4f);
                let mut dice = Rng::with_seed(place ^ (self.track.seed + salt * 613).wrapping_mul(0x1656_67b1_9e37_79f9));
                let p = (Vec2::new(x as f32, z as f32) + Vec2::new(0.25 + dice.f32() * 0.5, 0.25 + dice.f32() * 0.5)) * size;
                (p, dice)
            })
            .collect()
    }

    /// How far one can go that way before something is in the way.
    fn open(&self, p: Vec2, way: Vec2, radius: f32, most: f32) -> f32 {
        let mut far = 0.0;
        while far < most && self.free(p + way * (far + 2.0), radius) {
            far += 2.0;
        }
        far
    }

    fn stand(&self, p: Vec2, turn: f32) -> Transform {
        Transform::from_translation(self.on(p) - Vec3::Y * 0.05).with_rotation(Quat::from_rotation_y(turn))
    }
}

/// A car of no known make. It looks towards -z.
pub fn car(shape: &mut Shape, at: &Transform, (r, g, b): (f32, f32, f32)) {
    let body = paint(r, g, b);
    taper(shape, at, (0.28, 0.62), (1.72, 4.05), (1.82, 4.20), body);
    taper(shape, at, (0.62, 0.88), (1.82, 4.20), (1.64, 3.95), body);
    let cabin = *at * Transform::from_xyz(0.0, 0.0, 0.25);
    taper(shape, &cabin, (0.88, 1.36), (1.58, 2.45), (1.26, 1.50), glass());
    taper(shape, &cabin, (1.36, 1.42), (1.28, 1.52), (1.16, 1.36), body);
    for (x, z) in [(-0.84, -1.28), (0.84, -1.28), (-0.84, 1.28), (0.84, 1.28)] {
        let (a, b) = (*at * Vec3::new(x - 0.10, 0.31, z), *at * Vec3::new(x + 0.10, 0.31, z));
        shape.lathe(a, b, &[(0.0, 0.0), (0.0, 0.31), (1.0, 0.31), (1.0, 0.0)], 10, |_| paint(0.07, 0.07, 0.08));
        let out = if x > 0.0 { b } else { a };
        let way = *at * Vec3::new(x * 1.14, 0.31, z);
        shape.lathe(out, way, &[(0.0, 0.17), (0.4, 0.15), (0.4, 0.0)], 8, |_| steel());
    }
    for x in [-0.62f32, 0.62] {
        slab(shape, at, (x, 0.62, -2.06), (0.36, 0.14, 0.08), paint(0.92, 0.92, 0.88));
        slab(shape, at, (x, 0.64, 2.06), (0.36, 0.14, 0.08), paint(0.55, 0.04, 0.04));
    }
}

/// A small lorry with a closed back. It looks towards -z.
pub fn van(shape: &mut Shape, at: &Transform, (r, g, b): (f32, f32, f32)) {
    let body = paint(r, g, b);
    slab(shape, at, (0.0, 0.55, 0.9), (2.05, 2.1, 4.0), paint(0.90, 0.89, 0.84));
    panel(shape, &(*at * Transform::from_xyz(1.03, 0.0, 0.9).with_rotation(Quat::from_rotation_y(FRAC_PI_2))), (-1.6, 1.6), (1.2, 1.9), 0.01, body);
    panel(shape, &(*at * Transform::from_xyz(-1.03, 0.0, 0.9).with_rotation(Quat::from_rotation_y(-FRAC_PI_2))), (-1.6, 1.6), (1.2, 1.9), 0.01, body);
    let front = *at * Transform::from_xyz(0.0, 0.0, -1.95);
    taper(shape, &front, (0.45, 1.25), (1.95, 1.65), (1.95, 1.60), body);
    taper(shape, &front, (1.25, 2.05), (1.90, 1.55), (1.70, 1.00), glass());
    slab(shape, &front, (0.0, 2.05, 0.1), (1.74, 0.10, 1.0), body);
    for (x, z) in [(-0.92, -1.9), (0.92, -1.9), (-0.92, 1.9), (0.92, 1.9)] {
        shape.lathe(*at * Vec3::new(x - 0.13, 0.40, z), *at * Vec3::new(x + 0.13, 0.40, z), &[(0.0, 0.0), (0.0, 0.40), (1.0, 0.40), (1.0, 0.0)], 10, |_| paint(0.07, 0.07, 0.08));
    }
}

pub fn cafe(shape: &mut Shape, dice: &mut Rng, at: &Transform) {
    let cloth = pick(dice, &CLOTHS);
    for (x, z) in [(-1.9, -1.5), (1.9, -1.2), (-1.5, 1.8), (2.1, 1.7)] {
        let table = *at * Transform::from_xyz(x, 0.0, z);
        parasol(shape, &table, cloth);
        drum(shape, table * (Vec3::Y * 0.70), table * (Vec3::Y * 0.74), 0.45, 10, paint(0.90, 0.88, 0.82));
        for i in 0..3 {
            let a = i as f32 * TAU / 3.0 + x;
            let chair = table * Transform::from_xyz(a.cos() * 0.95, 0.0, a.sin() * 0.95).with_rotation(Quat::from_rotation_y(-a + FRAC_PI_2));
            slab(shape, &chair, (0.0, 0.42, 0.0), (0.42, 0.05, 0.42), wood(1.2));
            slab(shape, &chair, (0.0, 0.47, 0.19), (0.42, 0.42, 0.04), wood(1.2));
            for (cx, cz) in [(-0.18, -0.18), (0.18, 0.18)] {
                bar(shape, chair * Vec3::new(cx, 0.0, cz), chair * Vec3::new(cx, 0.42, cz), 0.02, dark());
            }
        }
    }
}

fn kiosk(shape: &mut Shape, glow: &mut Shape, dice: &mut Rng, at: &Transform) {
    let (r, g, b) = pick(dice, &CLOTHS);
    let body = paint(r * 0.7, g * 0.7, b * 0.7);
    slab(shape, at, (0.0, 0.0, 0.0), (2.6, 2.5, 2.0), body);
    let front = *at * Transform::from_xyz(0.0, 0.0, 1.0);
    panel(shape, &front, (-1.05, 1.05), (1.05, 2.15), 0.02, glass());
    ledge(shape, &front, (-1.15, 1.15), (0.95, 1.04), (0.0, 0.35), wood(1.3));
    awning(shape, &front, (-1.3, 1.3), 2.75, 1.1, paint(r, g, b));
    taper(shape, at, (2.5, 3.1), (3.0, 2.4), (0.5, 0.3), on(rgb(0.30, 0.31, 0.33), Skin::Roof));
    lip(glow, &front, (-0.9, 0.9), (2.20, 2.26), (0.0, 0.10), LinearRgba::WHITE);
}

pub fn stall(shape: &mut Shape, dice: &mut Rng, at: &Transform) {
    let cloth = pick(dice, &CLOTHS);
    for (x, z) in [(-1.4, -0.8), (1.4, -0.8), (-1.4, 0.8), (1.4, 0.8)] {
        bar(shape, *at * Vec3::new(x, 0.0, z), *at * Vec3::new(x, 2.35, z), 0.04, wood(1.0));
    }
    let top = *at * Transform::from_xyz(0.0, 0.0, -0.9);
    awning(shape, &top, (-1.6, 1.6), 2.75, 1.9, paint(cloth.0, cloth.1, cloth.2));
    slab(shape, at, (0.0, 0.0, 0.2), (2.7, 0.85, 1.0), wood(1.1));
    let fruit = [rgb(0.80, 0.20, 0.10), rgb(0.88, 0.55, 0.10), rgb(0.40, 0.58, 0.15), rgb(0.86, 0.76, 0.25), rgb(0.45, 0.14, 0.32)];
    for i in 0..5 {
        let color = on(fruit[dice.usize(0..5)], Skin::Leaf);
        let box_ = *at * Transform::from_xyz(-1.06 + i as f32 * 0.53, 0.85, 0.2);
        slab(shape, &box_, (0.0, 0.0, 0.0), (0.48, 0.14, 0.8), wood(1.4));
        for k in 0..6 {
            let p = box_ * Vec3::new((k % 2) as f32 * 0.2 - 0.1, 0.12, (k / 2) as f32 * 0.24 - 0.24);
            shape.lathe(p, p + Vec3::Y * 0.17, &[(0.0, 0.06), (0.5, 0.10), (1.0, 0.0)], 5, |_| color);
        }
    }
}

/// A bench between two tubs with round trees.
fn bench(shape: &mut Shape, at: &Transform) {
    for x in [-1.9f32, 1.9] {
        slab(shape, at, (x, 0.0, 0.0), (1.0, 0.6, 1.0), stone(0.34));
        let foot = *at * Vec3::new(x, 0.55, 0.0);
        bar(shape, foot, foot + Vec3::Y * 1.0, 0.05, wood(0.6));
        bush(shape, foot + Vec3::Y * 0.8, 0.75, 1.5, green(1.0));
    }
    for z in [-0.18f32, 0.0, 0.18] {
        slab(shape, at, (0.0, 0.44, z), (2.2, 0.05, 0.14), wood(1.2));
    }
    for y in [0.62f32, 0.80] {
        slab(shape, at, (0.0, y, -0.28), (2.2, 0.12, 0.04), wood(1.2));
    }
    for x in [-0.9f32, 0.9] {
        slab(shape, at, (x, 0.0, -0.05), (0.07, 0.85, 0.45), dark());
    }
}

/// A round pillar with posters nobody can read.
fn column(shape: &mut Shape, dice: &mut Rng, at: &Transform) {
    let at = |y: f32| *at * (Vec3::Y * y);
    let deep = on(rgb(0.15, 0.27, 0.23), Skin::Painted);
    shape.lathe(at(0.0), at(3.9), &[(0.0, 0.78), (0.09, 0.78), (0.10, 0.64), (0.78, 0.64), (0.79, 0.86), (0.84, 0.86), (0.93, 0.42), (1.0, 0.0)], 14, |k| if k == 2 || k == 3 { paint(0.80, 0.76, 0.66) } else { deep });
    for i in 0..5 {
        let a = i as f32 * TAU / 5.0;
        let side = Transform::from_translation(at(0.0)).with_rotation(Quat::from_rotation_y(a)) * Transform::from_xyz(0.0, 0.0, 0.62);
        let (r, g, b) = pick(dice, &CLOTHS);
        panel(shape, &side, (-0.28, 0.28), (0.8, 1.75), 0.05, paint(r, g, b));
        let (r, g, b) = pick(dice, &CLOTHS);
        panel(shape, &side, (-0.18, 0.12), (1.0, 1.4), 0.06, paint(r, g, b));
        panel(shape, &side, (-0.28, 0.28), (1.85, 2.7), 0.05, paint(b, g, r));
    }
}

fn bikes(shape: &mut Shape, dice: &mut Rng, at: &Transform) {
    for i in 0..5 {
        let place = *at * Transform::from_xyz(i as f32 * 0.65 - 1.3, 0.0, 0.0);
        bar(shape, place * Vec3::new(0.25, 0.0, -0.3), place * Vec3::new(0.25, 0.75, -0.3), 0.025, steel());
        if dice.f32() < 0.25 {
            continue;
        }
        let (r, g, b) = pick(dice, &CLOTHS);
        let color = paint(r, g, b);
        let v = |y: f32, z: f32| place * Vec3::new(0.0, y, z);
        for z in [-0.52f32, 0.52] {
            for k in 0..8 {
                let (a, b) = (k as f32 / 8.0 * TAU, (k + 1) as f32 / 8.0 * TAU);
                bar(shape, v(0.34 + a.sin() * 0.33, z + a.cos() * 0.33), v(0.34 + b.sin() * 0.33, z + b.cos() * 0.33), 0.018, dark());
            }
        }
        for (a, b) in [((0.34, 0.52), (0.36, 0.08)), ((0.36, 0.08), (0.80, 0.24)), ((0.80, 0.24), (0.80, -0.36)), ((0.80, -0.36), (0.36, 0.08)), ((0.34, 0.52), (0.80, 0.24)), ((0.34, -0.52), (0.98, -0.34))] {
            bar(shape, v(a.0, a.1), v(b.0, b.1), 0.02, color);
        }
        bar(shape, place * Vec3::new(-0.24, 0.99, -0.32), place * Vec3::new(0.24, 0.99, -0.32), 0.02, dark());
        slab(shape, &place, (0.0, 0.88, 0.27), (0.13, 0.06, 0.24), dark());
    }
}

/// A shelter where nobody has to wait in the rain.
fn shelter(shape: &mut Shape, glow: &mut Shape, dice: &mut Rng, at: &Transform) {
    for x in [-1.9f32, 1.9] {
        for z in [-0.7f32, 0.7] {
            bar(shape, *at * Vec3::new(x, 0.0, z), *at * Vec3::new(x, 2.4, z), 0.04, dark());
        }
    }
    slab(shape, at, (0.0, 2.4, 0.0), (4.3, 0.12, 1.9), paint(0.88, 0.87, 0.83));
    slab(shape, at, (0.0, 0.25, -0.68), (3.7, 1.9, 0.04), glass());
    slab(shape, at, (0.0, 0.44, -0.40), (2.8, 0.06, 0.40), wood(1.2));
    slab(shape, at, (1.92, 0.25, 0.0), (0.10, 1.9, 1.2), dark());
    let (r, g, b) = pick(dice, &CLOTHS);
    panel(shape, &(*at * Transform::from_xyz(1.92, 0.0, 0.0).with_rotation(Quat::from_rotation_y(-FRAC_PI_2))), (-0.5, 0.5), (0.4, 2.0), 0.07, paint(r, g, b));
    slab(glow, at, (0.0, 2.34, 0.0), (3.4, 0.05, 0.12), LinearRgba::WHITE);
}

pub fn fountain(shape: &mut Shape, at: &Transform) {
    let at = |y: f32| *at * (Vec3::Y * y);
    let pale = stone(0.42);
    let water = on(rgb(0.36, 0.55, 0.60), Skin::Pane);
    shape.lathe(at(0.0), at(0.75), &[(0.0, 4.1), (0.6, 3.9), (0.75, 4.2), (1.0, 4.2), (1.0, 3.7), (0.72, 3.7)], 24, |_| pale);
    shape.lathe(at(0.50), at(0.52), &[(0.0, 3.75), (1.0, 0.0)], 24, |_| water);
    shape.lathe(at(0.3), at(3.5), &[(0.0, 0.9), (0.10, 0.5), (0.48, 0.38), (0.52, 1.9), (0.57, 1.95), (0.58, 0.35), (0.82, 0.26), (0.85, 0.95), (0.88, 1.0), (0.89, 0.12), (1.0, 0.0)], 18, |_| pale);
    // Water that runs over both bowls.
    let white = on(rgb(0.86, 0.92, 0.95), Skin::Snow);
    for i in 0..12 {
        let a = i as f32 * TAU / 12.0;
        for (y, r, low) in [(3.12f32, 1.0f32, 2.15f32), (2.12, 1.95, 0.52)] {
            let out = Vec3::new(a.cos(), 0.0, a.sin());
            let (p, q) = (at(y) + out * r, at(low) + out * (r + 0.45));
            shape.lathe(p, p.lerp(q, 0.4) + Vec3::Y * 0.18, &[(0.0, 0.035), (1.0, 0.03)], 4, |_| white);
            shape.lathe(p.lerp(q, 0.4) + Vec3::Y * 0.18, q, &[(0.0, 0.03), (1.0, 0.06)], 4, |_| white);
        }
    }
    shape.lathe(at(3.4), at(4.6), &[(0.0, 0.05), (0.8, 0.12), (1.0, 0.0)], 6, |_| white);
}

/// Somebody on a horse, or what is left when you see it from far away.
fn statue(shape: &mut Shape, at: &Transform) {
    let bronze = on(rgb(0.34, 0.46, 0.40), Skin::Concrete);
    slab(shape, at, (0.0, 0.0, 0.0), (3.4, 0.4, 4.6), stone(0.38));
    slab(shape, at, (0.0, 0.4, 0.0), (1.9, 2.4, 3.0), stone(0.42));
    slab(shape, at, (0.0, 2.8, 0.0), (2.2, 0.25, 3.3), stone(0.38));
    let v = |x: f32, y: f32, z: f32| *at * Vec3::new(x, y + 3.05, z);
    shape.lathe(v(0.0, 1.45, 0.95), v(0.0, 1.65, -0.85), &[(0.0, 0.0), (0.08, 0.36), (0.5, 0.40), (0.9, 0.36), (1.0, 0.1)], 9, |_| bronze);
    shape.lathe(v(0.0, 1.65, -0.75), v(0.0, 2.55, -1.30), &[(0.0, 0.30), (1.0, 0.16)], 7, |_| bronze);
    shape.lathe(v(0.0, 2.60, -1.15), v(0.0, 2.25, -1.85), &[(0.0, 0.18), (0.4, 0.17), (1.0, 0.08)], 7, |_| bronze);
    for (x, z, up) in [(-0.2, -0.7, 0.55), (0.2, -0.7, 0.0), (-0.2, 0.75, 0.0), (0.2, 0.75, 0.0)] {
        let knee = v(x, 0.75 + up * 0.5, z - up * 0.9);
        bar(shape, v(x, 1.35, z), knee, 0.13, bronze);
        bar(shape, knee, v(x, up, z - up * 0.5), 0.09, bronze);
    }
    bar(shape, v(0.0, 1.5, 1.0), v(0.0, 0.7, 1.35), 0.10, bronze);
    shape.lathe(v(0.0, 1.85, 0.05), v(0.0, 2.85, 0.0), &[(0.0, 0.26), (0.7, 0.32), (1.0, 0.10)], 8, |_| bronze);
    shape.lathe(v(0.0, 2.85, 0.0), v(0.0, 3.25, 0.0), &[(0.0, 0.08), (0.5, 0.17), (1.0, 0.0)], 7, |_| bronze);
    bar(shape, v(0.28, 2.65, 0.0), v(0.55, 3.25, -0.55), 0.08, bronze);
    for x in [-0.42f32, 0.42] {
        bar(shape, v(x * 0.5, 1.9, 0.0), v(x, 1.1, -0.15), 0.11, bronze);
    }
}

/// A church with a tower: of stone in a town, white with a wooden roof in a village.
fn church(shape: &mut Shape, glow: &mut Shape, dice: &mut Rng, at: &Transform, grand: bool) {
    let wall = if grand { on(rgb(0.74, 0.68, 0.57), Skin::Concrete) } else { paint(0.90, 0.88, 0.82) };
    let roof = on(if grand { rgb(0.33, 0.50, 0.44) } else { rgb(0.29, 0.25, 0.23) }, Skin::Roof);
    let trim = stone(0.45);
    let k = if grand { 1.5 } else { 1.0 };
    let nave = *at * Transform::from_xyz(0.0, 0.0, -3.0 * k);
    slab(shape, &nave, (0.0, -1.5, 0.0), (7.6 * k, 2.0, 13.6 * k), stone(0.24));
    slab(shape, &nave, (0.0, 0.3, 0.0), (7.0 * k, 4.9 * k, 13.0 * k), wall);
    gable(shape, &nave, (7.0 * k, 13.0 * k), (0.3 + 4.9 * k, 9.2 * k), 0.4, roof, wall);
    for s in [-1.0f32, 1.0] {
        let side = nave * Transform::from_rotation(Quat::from_rotation_y(s * FRAC_PI_2)) * Transform::from_xyz(0.0, 0.0, 3.5 * k);
        for i in 0..4 {
            let x = (i as f32 - 1.5) * 3.0 * k;
            panel(shape, &side, (x - 0.62 * k, x + 0.62 * k), (1.3 * k, 4.3 * k), 0.03, trim);
            panel(shape, &side, (x - 0.46 * k, x + 0.46 * k), (1.5 * k, 4.1 * k), 0.06, glass());
            slab(shape, &side, (x + 1.5 * k, 0.0, 0.25), (0.6 * k, 4.2 * k, 0.6), wall);
        }
    }
    let tower = *at * Transform::from_xyz(0.0, 0.0, 5.2 * k);
    let high = 13.0 * k;
    slab(shape, &tower, (0.0, -1.5, 0.0), (4.6 * k, high + 1.5, 4.6 * k), wall);
    for y in [5.6 * k, 9.4 * k, high] {
        slab(shape, &tower, (0.0, y, 0.0), (5.0 * k, 0.35, 5.0 * k), trim);
    }
    let time = dice.f32() * TAU;
    for i in 0..4 {
        let side = tower * Transform::from_rotation(Quat::from_rotation_y(i as f32 * FRAC_PI_2)) * Transform::from_xyz(0.0, 0.0, 2.3 * k);
        for x in [-0.75f32, 0.75] {
            panel(shape, &side, ((x - 0.4) * k, (x + 0.4) * k), (10.2 * k, 12.4 * k), 0.04, dark());
        }
        let face = side * Vec3::new(0.0, 7.7 * k, 0.0);
        let out = side.rotation * Vec3::Z;
        shape.lathe(face, face + out * 0.18, &[(0.0, 1.1 * k), (1.0, 1.1 * k), (1.0, 0.0)], 18, |_| paint(0.93, 0.91, 0.84));
        for (a, long, half) in [(time, 0.55, 0.07), (time * 12.0, 0.90, 0.045)] {
            let way = side.rotation * Vec3::new(a.sin(), a.cos(), 0.0);
            bar(shape, face + out * 0.22, face + out * 0.22 + way * long * k, half, dark());
        }
    }
    taper(shape, &tower, (high + 0.35, high + 2.4 * k), (4.8 * k, 4.8 * k), (2.6 * k, 2.6 * k), roof);
    taper(shape, &tower, (high + 2.4 * k, high + 9.0 * k), (2.6 * k, 2.6 * k), (0.1, 0.1), roof);
    let gold = on(rgb(0.90, 0.70, 0.28), Skin::Steel);
    let top = tower * (Vec3::Y * (high + 9.0 * k));
    bar(shape, top - Vec3::Y * 0.2, top + Vec3::Y * 1.3, 0.05, gold);
    drum(shape, top, top + Vec3::Y * 0.35, 0.18, 7, gold);
    let door = tower * Transform::from_xyz(0.0, 0.0, 2.3 * k);
    panel(shape, &door, (-1.0, 1.0), (0.0, 3.0), 0.05, trim);
    panel(shape, &door, (-0.75, 0.75), (0.0, 2.7), 0.08, wood(0.7));
    ledge(shape, &door, (-1.5, 1.5), (-0.5, 0.12), (0.0, 1.2), stone(0.36));
    slab(glow, &door, (0.0, 3.15, 0.25), (0.35, 0.35, 0.25), LinearRgba::WHITE);
}

/// Lamps on a line between two houses.
fn lights(shape: &mut Shape, glow: &mut Shape, a: Vec3, b: Vec3) {
    let sag = a.distance(b) * 0.09;
    let at = |t: f32| a.lerp(b, t) - Vec3::Y * sag * 4.0 * t * (1.0 - t);
    const COUNT: usize = 14;
    for i in 0..COUNT {
        let (p, q) = (at(i as f32 / COUNT as f32), at((i + 1) as f32 / COUNT as f32));
        shape.lathe(p, q, &[(0.0, 0.018), (1.0, 0.018)], 3, |_| dark());
        if i > 0 {
            shape.lathe(p - Vec3::Y * 0.10, p, &[(0.0, 0.05), (1.0, 0.03)], 4, |_| dark());
            glow.lathe(p - Vec3::Y * 0.26, p - Vec3::Y * 0.10, &[(0.0, 0.0), (0.4, 0.075), (1.0, 0.03)], 6, |_| LinearRgba::WHITE);
        }
    }
}

/// Posts and two rails along a line of points on the land.
fn fence(shape: &mut Shape, line: &[Vec3], color: LinearRgba) {
    for pair in line.windows(2) {
        let (a, b) = (pair[0], pair[1]);
        bar(shape, a - Vec3::Y * 0.3, a + Vec3::Y * 1.15, 0.065, color);
        for y in [0.5f32, 0.95] {
            bar(shape, a + Vec3::Y * y, b + Vec3::Y * y, 0.045, color);
        }
    }
}

fn bales(shape: &mut Shape, dice: &mut Rng, at: &Transform) {
    let hay = on(LinearRgba::rgb(0.42, 0.30, 0.11), Skin::Concrete);
    let end = on(LinearRgba::rgb(0.50, 0.37, 0.15), Skin::Concrete);
    for (x, z) in [(-1.6, 0.0), (0.6, 1.3), (1.2, -1.4)] {
        let a = dice.f32() * TAU;
        let (p, way) = (*at * Vec3::new(x, 0.68, z), Vec3::new(a.cos(), 0.0, a.sin()) * 0.62);
        shape.lathe(p - way, p + way, &[(0.0, 0.0), (0.0, 0.66), (0.05, 0.72), (0.95, 0.72), (1.0, 0.66), (1.0, 0.0)], 13, |k| if k == 0 || k == 5 { end } else { hay });
    }
}

/// Logs that lie on each other between two posts.
fn wood_pile(shape: &mut Shape, dice: &mut Rng, at: &Transform, snow: bool) {
    let pale = on(LinearRgba::rgb(0.38, 0.27, 0.16), Skin::Concrete);
    let bark = on(LinearRgba::rgb(0.12, 0.085, 0.06), Skin::Concrete);
    for row in 0..5 {
        for i in 0..9 - row % 2 {
            let r = 0.115 + dice.f32() * 0.025;
            let (x, y) = ((i as f32 - 4.0 + (row % 2) as f32 * 0.5) * 0.27, 0.14 + row as f32 * 0.225);
            let z = 0.45 + dice.f32() * 0.08;
            shape.lathe(*at * Vec3::new(x, y, -z), *at * Vec3::new(x, y, z), &[(0.0, 0.0), (0.0, r), (1.0, r), (1.0, 0.0)], 6, |k| if k == 0 || k == 3 { pale } else { bark });
        }
    }
    let top = if snow { on(LinearRgba::rgb(0.74, 0.79, 0.87), Skin::Snow) } else { on(rgb(0.30, 0.26, 0.23), Skin::Roof) };
    slab(shape, at, (0.0, 1.22, 0.0), (2.9, if snow { 0.26 } else { 0.08 }, 1.2), top);
    for x in [-1.32f32, 1.32] {
        slab(shape, at, (x, 0.0, 0.0), (0.09, 1.25, 0.9), wood(0.7));
    }
}

fn shed(shape: &mut Shape, glow: &mut Shape, at: &Transform, tone: f32) {
    let wall = wood(tone);
    slab(shape, at, (0.0, -0.4, 0.0), (3.4, 2.8, 4.4), wall);
    gable(shape, at, (3.4, 4.4), (2.4, 3.7), 0.35, on(rgb(0.30, 0.25, 0.23), Skin::Roof), wall);
    let front = *at * Transform::from_xyz(0.0, 0.0, 2.2);
    for i in 0..8 {
        let x = -1.5 + i as f32 * 0.43;
        panel(shape, &front, (x, x + 0.03), (0.0, 2.4), 0.012, wood(tone * 0.45));
    }
    panel(shape, &front, (-0.65, 0.65), (0.0, 2.05), 0.03, wood(tone * 0.7));
    for (a, b) in [((-0.65, 0.1), (0.65, 1.95)), ((-0.65, 1.95), (0.65, 0.1))] {
        bar(shape, front * Vec3::new(a.0, a.1, 0.05), front * Vec3::new(b.0, b.1, 0.05), 0.04, wood(tone * 1.4));
    }
    slab(glow, &front, (0.0, 2.2, 0.12), (0.16, 0.2, 0.16), LinearRgba::WHITE);
}

fn tractor(shape: &mut Shape, dice: &mut Rng, at: &Transform) {
    let (r, g, b) = pick(dice, &[(0.70, 0.13, 0.09), (0.20, 0.42, 0.18), (0.16, 0.32, 0.52)]);
    let body = paint(r, g, b);
    slab(shape, at, (0.0, 0.75, -1.0), (0.85, 0.75, 1.9), body);
    slab(shape, at, (0.0, 0.55, 0.4), (0.7, 0.5, 1.4), dark());
    slab(shape, at, (0.0, 1.05, 0.75), (0.6, 0.12, 0.55), dark());
    slab(shape, at, (0.0, 1.15, 1.02), (0.6, 0.45, 0.08), dark());
    panel(shape, &(*at * Transform::from_xyz(0.0, 0.0, -1.95).with_rotation(Quat::from_rotation_y(PI))), (-0.32, 0.32), (0.82, 1.42), 0.01, steel());
    let pipe = *at * Vec3::new(0.25, 1.5, -1.2);
    bar(shape, pipe, pipe + Vec3::Y * 0.9, 0.05, dark());
    for x in [-0.62f32, 0.62] {
        for z in [0.0f32, 1.3] {
            bar(shape, *at * Vec3::new(x, 1.0, z), *at * Vec3::new(x, 2.45, z), 0.035, body);
        }
        for (z, r, w) in [(0.75, 0.82, 0.24), (-1.45, 0.46, 0.16)] {
            let (a, b) = (*at * Vec3::new(x * 1.25 - w, r, z), *at * Vec3::new(x * 1.25 + w, r, z));
            shape.lathe(a, b, &[(0.0, r * 0.5), (0.0, r * 0.92), (0.2, r), (0.8, r), (1.0, r * 0.92), (1.0, r * 0.5)], 14, |_| paint(0.07, 0.07, 0.07));
            shape.lathe(a.lerp(b, 0.2), a.lerp(b, 0.8), &[(0.0, 0.0), (0.0, r * 0.52), (1.0, r * 0.52), (1.0, 0.0)], 10, |_| paint(0.84, 0.66, 0.24));
        }
    }
    slab(shape, at, (0.0, 2.45, 0.65), (1.5, 0.08, 1.7), body);
}

fn washing(shape: &mut Shape, dice: &mut Rng, at: &Transform) {
    for x in [-2.6f32, 2.6] {
        bar(shape, *at * Vec3::new(x, -0.2, 0.0), *at * Vec3::new(x, 2.0, 0.0), 0.05, wood(1.1));
        bar(shape, *at * Vec3::new(x, 1.95, -0.4), *at * Vec3::new(x, 1.95, 0.4), 0.04, wood(1.1));
    }
    for z in [-0.35f32, 0.35] {
        bar(shape, *at * Vec3::new(-2.6, 1.97, z), *at * Vec3::new(2.6, 1.97, z), 0.012, dark());
        let mut x = -2.3;
        while x < 1.7 {
            let (wide, long) = (0.45 + dice.f32() * 0.65, 0.6 + dice.f32() * 0.6);
            let (r, g, b) = if dice.f32() < 0.5 { (0.93, 0.91, 0.86) } else { pick(dice, &CLOTHS) };
            let hung = *at * Transform::from_xyz(0.0, 0.0, z);
            panel(shape, &hung, (x, x + wide), (1.96 - long, 1.96), 0.0, paint(r, g, b));
            let back = hung * Transform::from_rotation(Quat::from_rotation_y(PI));
            panel(shape, &back, (-x - wide, -x), (1.96 - long, 1.96), 0.0, paint(r * 0.8, g * 0.8, b * 0.8));
            x += wide + 0.12;
        }
    }
}

fn hives(shape: &mut Shape, dice: &mut Rng, at: &Transform) {
    for i in 0..4 {
        let (r, g, b) = pick(dice, &[(0.90, 0.86, 0.72), (0.52, 0.66, 0.70), (0.86, 0.70, 0.34), (0.62, 0.72, 0.52)]);
        let place = *at * Transform::from_xyz(i as f32 * 1.15 - 1.7, 0.0, dice.f32() * 0.4);
        slab(shape, &place, (0.0, 0.0, 0.0), (0.45, 0.3, 0.4), wood(0.8));
        slab(shape, &place, (0.0, 0.3, 0.0), (0.58, 0.72, 0.52), paint(r, g, b));
        slab(shape, &place, (0.0, 1.02, 0.0), (0.72, 0.09, 0.66), steel());
        slab(shape, &place, (0.0, 0.34, 0.27), (0.30, 0.05, 0.05), dark());
    }
}

/// Rows of cabbages, beans on sticks and somebody made of straw.
fn garden(shape: &mut Shape, dice: &mut Rng, at: &Transform) {
    for row in 0..4 {
        let z = row as f32 * 1.15 - 1.7;
        slab(shape, at, (0.0, -0.1, z), (5.2, 0.24, 0.7), on(LinearRgba::rgb(0.060, 0.040, 0.026), Skin::Concrete));
        for i in 0..9 {
            let p = *at * Vec3::new(i as f32 * 0.58 - 2.3, 0.1, z);
            if row == 3 {
                bar(shape, p, p + Vec3::Y * 1.5, 0.018, wood(1.3));
                bush(shape, p, 0.20, 1.2, green(0.9));
            } else {
                bush(shape, p, 0.17 + dice.f32() * 0.08, 0.26, green([1.5, 0.8, 1.2][row]));
            }
        }
    }
    let p = *at * Vec3::new(2.9, 0.0, 0.4);
    let side = at.rotation * Vec3::X;
    bar(shape, p, p + Vec3::Y * 1.75, 0.03, wood(1.0));
    bar(shape, p + Vec3::Y * 1.35 - side * 0.6, p + Vec3::Y * 1.35 + side * 0.6, 0.07, paint(0.56, 0.22, 0.16));
    shape.lathe(p + Vec3::Y * 0.7, p + Vec3::Y * 1.45, &[(0.0, 0.26), (1.0, 0.13)], 7, |_| paint(0.56, 0.22, 0.16));
    shape.lathe(p + Vec3::Y * 1.5, p + Vec3::Y * 2.0, &[(0.0, 0.09), (0.4, 0.14), (0.5, 0.30), (0.55, 0.14), (1.0, 0.09), (1.0, 0.0)], 8, |_| wood(1.5));
}

fn well(shape: &mut Shape, at: &Transform) {
    let up = |y: f32| *at * (Vec3::Y * y);
    shape.lathe(up(-0.3), up(0.85), &[(0.0, 1.0), (1.0, 0.95), (1.0, 0.70), (0.4, 0.70), (0.4, 0.0)], 14, |k| if k == 4 { dark() } else { stone(0.30) });
    for x in [-0.85f32, 0.85] {
        bar(shape, *at * Vec3::new(x, 0.6, 0.0), *at * Vec3::new(x, 2.2, 0.0), 0.06, wood(0.9));
    }
    bar(shape, *at * Vec3::new(-0.95, 1.75, 0.0), *at * Vec3::new(1.1, 1.75, 0.0), 0.07, wood(0.8));
    let roof = *at * Transform::from_rotation(Quat::from_rotation_y(FRAC_PI_2));
    gable(shape, &roof, (1.7, 2.0), (2.1, 2.9), 0.15, on(rgb(0.42, 0.24, 0.18), Skin::Roof), wood(0.9));
}

pub fn snowman(shape: &mut Shape, dice: &mut Rng, at: &Transform) {
    let snow = on(LinearRgba::rgb(0.78, 0.82, 0.89), Skin::Snow);
    let up = |y: f32| *at * (Vec3::Y * y);
    let ball = [(0.0, 0.55), (0.12, 0.8), (0.5, 1.0), (0.88, 0.75), (1.0, 0.0)];
    for (low, r) in [(-0.1, 0.56), (0.80, 0.40), (1.46, 0.27)] {
        shape.lathe(up(low), up(low + r * 1.9), &ball.map(|(t, w)| (t, w * r)), 12, |_| snow);
    }
    let nose = *at * Vec3::new(0.0, 1.73, 0.25);
    shape.lathe(nose, nose + at.rotation * Vec3::Z * 0.32, &[(0.0, 0.045), (1.0, 0.0)], 6, |_| paint(0.90, 0.42, 0.10));
    for (x, y, z) in [(-0.09, 1.82, 0.25), (0.09, 1.82, 0.25), (0.0, 1.35, 0.37), (0.0, 1.12, 0.40)] {
        slab(shape, at, (x, y, z), (0.05, 0.05, 0.05), dark());
    }
    for s in [-1.0f32, 1.0] {
        bar(shape, *at * Vec3::new(0.32 * s, 1.2, 0.0), *at * Vec3::new(0.95 * s, 1.55, 0.05), 0.022, wood(0.6));
    }
    let (r, g, b) = pick(dice, &CLOTHS);
    shape.lathe(up(1.40), up(1.54), &[(0.0, 0.28), (0.5, 0.33), (1.0, 0.27)], 12, |_| paint(r, g, b));
    shape.lathe(up(1.92), up(2.32), &[(0.0, 0.36), (0.08, 0.36), (0.09, 0.20), (1.0, 0.19), (1.0, 0.0)], 12, |_| dark());
}

fn sledge(shape: &mut Shape, at: &Transform) {
    for x in [-0.24f32, 0.24] {
        bar(shape, *at * Vec3::new(x, 0.08, 0.6), *at * Vec3::new(x, 0.08, -0.45), 0.025, wood(1.3));
        bar(shape, *at * Vec3::new(x, 0.08, -0.45), *at * Vec3::new(x, 0.38, -0.68), 0.025, wood(1.3));
        for z in [-0.3f32, 0.4] {
            bar(shape, *at * Vec3::new(x, 0.08, z), *at * Vec3::new(x, 0.32, z), 0.02, wood(1.3));
        }
    }
    for i in 0..4 {
        slab(shape, at, (i as f32 * 0.15 - 0.225, 0.32, 0.05), (0.11, 0.03, 1.05), wood(1.5));
    }
}

/// A rowing boat, dry side up.
fn upturned(shape: &mut Shape, dice: &mut Rng, at: &Transform) {
    let (r, g, b) = pick(dice, &CLOTHS);
    let ribs = [(-2.0, 0.05, 0.42), (-1.2, 0.52, 0.60), (0.0, 0.68, 0.64), (1.2, 0.60, 0.60), (1.9, 0.42, 0.50)];
    for pair in ribs.windows(2) {
        let ((z0, w0, h0), (z1, w1, h1)) = (pair[0], pair[1]);
        let v = |x: f32, y: f32, z: f32| *at * Vec3::new(x, y, z);
        for (low, high, out, inn, color) in [(0.0, 0.55, 1.0, 0.86, paint(r, g, b)), (0.55, 1.0, 0.86, 0.12, paint(0.88, 0.86, 0.80))] {
            let right = [v(w1 * out, h1 * low, z1), v(w0 * out, h0 * low, z0), v(w0 * inn, h0 * high, z0), v(w1 * inn, h1 * high, z1)];
            shape.quad(right, color);
            let left = [v(-w0 * out, h0 * low, z0), v(-w1 * out, h1 * low, z1), v(-w1 * inn, h1 * high, z1), v(-w0 * inn, h0 * high, z0)];
            shape.quad(left, color);
        }
        shape.quad([v(w1 * 0.12, h1, z1), v(w0 * 0.12, h0, z0), v(-w0 * 0.12, h0, z0), v(-w1 * 0.12, h1, z1)], wood(0.9));
    }
    let v = |x: f32, y: f32| *at * Vec3::new(x, y, 1.9);
    shape.quad([v(-0.42, 0.0), v(0.42, 0.0), v(0.36, 0.28), v(-0.36, 0.28)], paint(r, g, b));
    shape.quad([v(-0.36, 0.28), v(0.36, 0.28), v(0.05, 0.50), v(-0.05, 0.50)], paint(0.88, 0.86, 0.80));
}

/// Boards that stand in the sand.
fn surf(shape: &mut Shape, dice: &mut Rng, at: &Transform) {
    for i in 0..4 {
        let (r, g, b) = pick(dice, &CLOTHS);
        let (color, white) = (paint(r, g, b), paint(0.93, 0.91, 0.84));
        let board = *at * Transform::from_xyz(i as f32 * 0.75 - 1.1, -0.25, 0.0).with_rotation(Quat::from_rotation_x(-0.10 - dice.f32() * 0.12));
        let half = |t: f32| 0.29 * (PI * t.powf(0.75)).sin().max(0.0).powf(0.55);
        for k in 0..9 {
            let (a, b) = (k as f32 / 9.0, (k + 1) as f32 / 9.0);
            for (z, s) in [(0.03, 1.0f32), (-0.03, -1.0)] {
                let v = |x: f32, t: f32| board * Vec3::new(x * s, t * 2.4, z);
                shape.quad([v(-half(a), a), v(half(a), a), v(half(b), b), v(-half(b), b)], if (3..5).contains(&k) { white } else { color });
            }
        }
    }
}

/// A hammock between two posts, and torches.
fn hammock(shape: &mut Shape, glow: &mut Shape, dice: &mut Rng, at: &Transform) {
    let v = |x: f32, y: f32, z: f32| *at * Vec3::new(x, y, z);
    for x in [-1.9f32, 1.9] {
        bar(shape, v(x, -0.3, 0.0), v(x * 1.05, 1.9, 0.0), 0.08, wood(1.0));
    }
    let (r, g, b) = pick(dice, &CLOTHS);
    let line = |t: f32| (-1.5 + 3.0 * t, 0.65 + (t * 2.0 - 1.0).powi(2) * 0.75, 0.10 + 0.42 * (PI * t).sin());
    for k in 0..8 {
        let ((x0, y0, w0), (x1, y1, w1)) = (line(k as f32 / 8.0), line((k + 1) as f32 / 8.0));
        let color = if k % 2 == 0 { paint(r, g, b) } else { paint(0.92, 0.88, 0.78) };
        let q = [v(x0, y0, w0), v(x1, y1, w1), v(x1, y1, -w1), v(x0, y0, -w0)];
        shape.quad(q, color);
        shape.quad([q[3], q[2], q[1], q[0]], color);
    }
    for s in [-1.0f32, 1.0] {
        bar(shape, v(1.5 * s, 1.4, 0.0), v(1.95 * s, 1.7, 0.0), 0.02, wood(1.4));
        let foot = v(2.8 * s, -0.2, 1.2);
        bar(shape, foot, foot + Vec3::Y * 1.9, 0.04, wood(0.8));
        shape.lathe(foot + Vec3::Y * 1.8, foot + Vec3::Y * 2.1, &[(0.0, 0.05), (1.0, 0.11)], 7, |_| wood(0.5));
        glow.lathe(foot + Vec3::Y * 2.08, foot + Vec3::Y * 2.5, &[(0.0, 0.08), (0.35, 0.10), (1.0, 0.0)], 7, |_| LinearRgba::WHITE);
    }
}

/// Boards on piles that go out over the water.
fn jetty(shape: &mut Shape, dice: &mut Rng, from: Vec3, way: Vec3) {
    let side = Vec3::Y.cross(way);
    let turn = Transform::from_translation(from.with_y(1.15)).looking_to(way, Vec3::Y);
    for i in 0..26 {
        slab(shape, &turn, ((dice.f32() - 0.5) * 0.08, 0.0, -(i as f32) * 0.55), (1.9, 0.07, 0.48), wood(1.0 + dice.f32() * 0.4));
    }
    for i in 0..5 {
        for s in [-0.85f32, 0.85] {
            let p = from.with_y(0.0) + way * (i as f32 * 3.4 + 0.6) + side * s;
            shape.lathe(p.with_y(-4.0), p.with_y(1.75), &[(0.0, 0.11), (1.0, 0.10), (1.0, 0.0)], 7, |_| wood(0.7));
        }
    }
}

fn cargo(shape: &mut Shape, dice: &mut Rng, at: &Transform) {
    match dice.usize(0..4) {
        0 => {
            for (x, z, count) in [(-1.0, 0.0, 7), (0.5, 0.2, 4), (-0.2, 1.5, 9)] {
                for k in 0..count {
                    let place = *at * Transform::from_xyz(x, k as f32 * 0.15, z).with_rotation(Quat::from_rotation_y((dice.f32() - 0.5) * 0.08));
                    slab(shape, &place, (0.0, 0.0, 0.0), (1.2, 0.02, 0.8), wood(1.3));
                    slab(shape, &place, (0.0, 0.03, 0.0), (1.1, 0.07, 0.12), wood(1.0));
                    slab(shape, &place, (0.0, 0.11, 0.0), (1.2, 0.025, 0.8), wood(1.5));
                }
            }
        }
        1 => {
            for i in 0..7 {
                let (r, g, b) = pick(dice, &[(0.16, 0.36, 0.50), (0.72, 0.36, 0.12), (0.30, 0.42, 0.24)]);
                let p = *at * Vec3::new((i % 3) as f32 * 0.68 - 0.7, 0.0, (i / 3) as f32 * 0.7 - 0.6);
                shape.lathe(p, p + Vec3::Y * 0.9, &[(0.0, 0.30), (0.32, 0.29), (0.34, 0.31), (0.36, 0.29), (0.64, 0.29), (0.66, 0.31), (0.68, 0.29), (1.0, 0.30), (1.0, 0.0)], 11, |_| paint(r, g, b));
            }
        }
        2 => {
            for (x, z) in [(-1.2, 0.3), (1.1, -0.4)] {
                let (a, b) = (*at * Vec3::new(x, 1.0, z - 0.6), *at * Vec3::new(x, 1.0, z + 0.6));
                shape.lathe(a, b, &[(0.0, 0.0), (0.0, 1.0), (0.12, 1.0), (0.12, 0.62), (0.88, 0.62), (0.88, 1.0), (1.0, 1.0), (1.0, 0.0)], 16, |k| if k == 3 || k == 4 { dark() } else { wood(1.2) });
            }
        }
        _ => {
            // A forklift.
            let yellow = paint(0.88, 0.60, 0.12);
            slab(shape, at, (0.0, 0.35, 0.5), (1.15, 0.85, 1.5), yellow);
            slab(shape, at, (0.0, 0.35, -0.5), (1.15, 0.35, 0.8), dark());
            for x in [-0.5f32, 0.5] {
                bar(shape, *at * Vec3::new(x, 1.1, 1.0), *at * Vec3::new(x, 2.15, 0.8), 0.035, dark());
                bar(shape, *at * Vec3::new(x, 0.7, -0.8), *at * Vec3::new(x, 2.15, -0.5), 0.035, dark());
                slab(shape, at, (x * 0.7, 0.1, -1.0), (0.10, 2.6, 0.12), steel());
                slab(shape, at, (x * 0.6, 0.12, -1.6), (0.13, 0.05, 1.1), steel());
                for z in [-0.55f32, 0.85] {
                    shape.lathe(*at * Vec3::new(x * 1.1 - 0.1, 0.27, z), *at * Vec3::new(x * 1.1 + 0.1, 0.27, z), &[(0.0, 0.0), (0.0, 0.27), (1.0, 0.27), (1.0, 0.0)], 10, |_| dark());
                }
            }
            slab(shape, at, (0.0, 2.15, 0.15), (1.2, 0.07, 1.5), yellow);
        }
    }
}

fn water_tower(shape: &mut Shape, at: &Transform) {
    let v = |x: f32, y: f32, z: f32| *at * Vec3::new(x, y, z);
    let corners = [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)];
    for i in 0..4 {
        let ((x, z), (x2, z2)) = (corners[i], corners[(i + 1) % 4]);
        bar(shape, v(x * 2.2, -0.5, z * 2.2), v(x * 1.5, 6.6, z * 1.5), 0.15, wood(0.9));
        for (low, high) in [(0.4, 3.1), (3.4, 6.2)] {
            let r = |y: f32| 2.2 - 0.7 * y / 6.6;
            bar(shape, v(x * r(low), low, z * r(low)), v(x2 * r(high), high, z2 * r(high)), 0.06, wood(0.8));
        }
    }
    slab(shape, at, (0.0, 6.5, 0.0), (4.4, 0.22, 4.4), wood(0.9));
    shape.lathe(v(0.0, 6.7, 0.0), v(0.0, 10.0, 0.0), &[(0.0, 1.95), (0.28, 2.0), (0.30, 2.04), (0.33, 2.0), (0.68, 1.95), (0.70, 1.99), (0.73, 1.95), (1.0, 1.9)], 16, |k| if k == 2 || k == 5 { dark() } else { wood(1.1) });
    shape.lathe(v(0.0, 10.0, 0.0), v(0.0, 11.6, 0.0), &[(0.0, 2.2), (1.0, 0.0)], 16, |_| on(rgb(0.45, 0.30, 0.22), Skin::Roof));
    bar(shape, v(1.6, 6.9, 0.0), v(3.0, 5.2, 0.0), 0.10, steel());
}

fn wagon(shape: &mut Shape, at: &Transform) {
    slab(shape, at, (0.0, 0.8, 0.0), (1.5, 0.12, 3.2), wood(1.0));
    for x in [-0.75f32, 0.75] {
        slab(shape, at, (x, 0.9, 0.0), (0.06, 0.5, 3.2), wood(1.1));
        for (z, r) in [(-1.1, 0.55), (1.1, 0.70)] {
            let hub = Vec3::new(x * 1.25, r, z);
            for k in 0..10 {
                let (a, b) = (k as f32 / 10.0 * TAU, (k + 1) as f32 / 10.0 * TAU);
                let rim = |a: f32| *at * (hub + Vec3::new(0.0, a.sin(), a.cos()) * r);
                bar(shape, rim(a), rim(b), 0.05, wood(0.8));
                if k % 2 == 0 {
                    bar(shape, *at * hub, rim(a), 0.028, wood(1.0));
                }
            }
        }
    }
    bar(shape, *at * Vec3::new(0.0, 0.8, -1.6), *at * Vec3::new(0.3, 0.05, -3.4), 0.05, wood(0.9));
}

/// Three houses of a town that ran out of gold: high fronts, little behind.
fn ghost_town(shape: &mut Shape, dice: &mut Rng, at: &Transform) {
    for i in 0..3 {
        let (wide, tall) = (4.2 + dice.f32() * 1.2, 4.6 + dice.f32() * 1.8);
        let tone = 0.95 + dice.f32() * 0.5;
        let place = *at * Transform::from_xyz((i as f32 - 1.0) * 5.6, 0.0, -1.5);
        slab(shape, &place, (0.0, -0.5, -0.4), (wide - 0.3, 3.6, 5.0), wood(tone));
        slab(shape, &place, (0.0, -0.2, 2.2), (wide, tall + 0.2, 0.18), wood(tone * 1.1));
        slab(shape, &place, (0.0, tall, 2.25), (wide + 0.4, 0.2, 0.4), wood(tone * 0.7));
        let front = place * Transform::from_xyz(0.0, 0.0, 2.3);
        for k in 0..(tall / 0.32) as usize {
            panel(shape, &front, (-wide / 2.0, wide / 2.0), (k as f32 * 0.32, k as f32 * 0.32 + 0.03), 0.012, wood(tone * 0.5));
        }
        panel(shape, &front, (-0.55, 0.55), (0.1, 2.2), 0.02, dark());
        for x in [-1.45f32, 1.45] {
            panel(shape, &front, (x - 0.42, x + 0.42), (1.0, 2.0), 0.02, dark());
            bar(shape, front * Vec3::new(x - 0.5, 1.1, 0.06), front * Vec3::new(x + 0.5, 1.9, 0.06), 0.06, wood(tone * 1.3));
        }
        let (r, g, b) = pick(dice, &CLOTHS);
        panel(shape, &front, (-wide * 0.36, wide * 0.36), (tall - 1.3, tall - 0.55), 0.03, paint(0.35 + r * 0.4, 0.33 + g * 0.35, 0.30 + b * 0.35));
        slab(shape, &front, (0.0, 0.0, 0.9), (wide, 0.12, 1.8), wood(tone * 0.9));
        slab(shape, &front, (0.0, 2.6, 0.9), (wide, 0.10, 1.9), wood(tone * 0.8));
        for x in [-wide / 2.0 + 0.15, wide / 2.0 - 0.15] {
            bar(shape, front * Vec3::new(x, 0.0, 1.7), front * Vec3::new(x, 2.6, 1.7), 0.06, wood(tone));
        }
    }
}

/// People who listen to the mountain: a hut on legs, a mast and a panel for the sun.
fn station(shape: &mut Shape, glow: &mut Shape, at: &Transform) {
    slab(shape, at, (0.0, 0.7, 0.0), (3.0, 2.2, 2.4), paint(0.84, 0.42, 0.14));
    slab(shape, at, (0.0, 2.9, 0.0), (3.3, 0.14, 2.7), steel());
    for (x, z) in [(-1.3, -1.0), (1.3, -1.0), (-1.3, 1.0), (1.3, 1.0)] {
        bar(shape, *at * Vec3::new(x, -0.6, z), *at * Vec3::new(x, 0.75, z), 0.07, steel());
    }
    let front = *at * Transform::from_xyz(0.0, 0.0, 1.2);
    panel(shape, &front, (-0.95, -0.15), (0.8, 2.6), 0.02, paint(0.86, 0.85, 0.80));
    panel(shape, &front, (0.35, 1.15), (1.5, 2.3), 0.02, glass());
    let mast = *at * Vec3::new(2.4, -0.3, -0.6);
    bar(shape, mast, mast + Vec3::Y * 7.5, 0.05, steel());
    for k in 0..3 {
        let y = Vec3::Y * (7.1 - k as f32 * 0.9);
        bar(shape, mast + y - Vec3::X * 0.5, mast + y + Vec3::X * 0.5, 0.025, steel());
    }
    slab(glow, &Transform::from_translation(mast + Vec3::Y * 7.5), (0.0, 0.0, 0.0), (0.16, 0.2, 0.16), LinearRgba::WHITE);
    let sun = *at * Transform::from_xyz(-2.8, 1.0, 0.0).with_rotation(Quat::from_rotation_x(-0.9));
    slab(shape, &sun, (0.0, 0.0, 0.0), (1.6, 1.1, 0.06), on(rgb(0.07, 0.11, 0.22), Skin::Pane));
    bar(shape, *at * Vec3::new(-2.8, -0.2, 0.0), *at * Vec3::new(-2.8, 1.2, 0.0), 0.05, steel());
}

/// A closed way around a straight line, one lane there and one back.
fn lane(yard: &Yard, a: Vec2, b: Vec2) -> Vec<Vec3> {
    let way = (b - a).normalize_or(Vec2::X);
    let side = way.perp() * 1.5;
    let long = a.distance(b);
    let steps = (long / 5.0).ceil() as usize;
    let mut line: Vec<Vec2> = (0..=steps).map(|i| a.lerp(b, i as f32 / steps as f32) + side).collect();
    line.extend((1..4).map(|i| b + Vec2::from_angle(-(i as f32) * PI / 4.0).rotate(side)));
    line.extend((0..=steps).rev().map(|i| a.lerp(b, i as f32 / steps as f32) - side));
    line.extend((1..4).map(|i| a + Vec2::from_angle(-(i as f32) * PI / 4.0).rotate(-side)));
    line.into_iter().map(|p| yard.on(p) + Vec3::Y * 0.02).collect()
}

/// Straight open ground for traffic and for walks. What is found is kept free.
fn ways(town: &mut Town, yard: &mut Yard, land: Land) {
    let traffic = match land {
        Land::City => 9,
        Land::Port => 6,
        _ => 0,
    };
    let walks = match land {
        Land::City => 22,
        Land::Coast | Land::Alps | Land::Autumn | Land::Winter | Land::Lagoon => 8,
        _ => 0,
    };
    for (want, size, radius, least, most) in [(traffic, 30.0, 2.8, 42.0, 60.0), (walks, 17.0, 0.9, 11.0, 14.0)] {
        let mut found = 0;
        for (p, mut dice) in yard.squares(size, 5) {
            if found >= want {
                break;
            }
            if !yard.free(p, radius) || (radius < 1.0 && land != Land::City && !yard.home(p, 16.0)) {
                continue;
            }
            let first = dice.f32() * PI;
            let best = (0..6)
                .map(|i| {
                    let way = Vec2::from_angle(first + i as f32 * PI / 6.0);
                    (p - way * yard.open(p, -way, radius, most), p + way * yard.open(p, way, radius, most))
                })
                .max_by(|a, b| a.0.distance(a.1).total_cmp(&b.0.distance(b.1)));
            let Some((a, b)) = best.filter(|(a, b)| a.distance(*b) >= least) else { continue };
            found += 1;
            let steps = (a.distance(b) / radius.max(1.5)) as usize + 1;
            for i in 0..=steps {
                yard.block(a.lerp(b, i as f32 / steps as f32), radius);
            }
            if radius > 1.0 {
                town.paths.push(lane(yard, a, b));
            } else {
                town.walks.push((yard.on(a), yard.on(b)));
            }
        }
    }
}

/// How much room each thing needs, and what stands there.
fn furnish(town: &mut Town, yard: &mut Yard, land: Land) {
    let size = if matches!(land, Land::City | Land::Port) { 15.0 } else { 20.0 };
    for (p, mut dice) in yard.squares(size, 1) {
        let what = dice.usize(0..12);
        let home = yard.home(p, 17.0);
        let room = match (land, what) {
            (Land::City, 0 | 1) => 4.6,
            (Land::City, 2 | 3) => 3.8,
            (Land::City, 4) => 5.2,
            (Land::City, 9) => 3.2,
            (Land::City, _) => 2.6,
            (Land::Port, 0..=8) => 2.8,
            (Land::Canyon, 0) => 8.6,
            (Land::Canyon, 1) => 3.6,
            (Land::Canyon, 2) => 3.4,
            (Land::Canyon, 3 | 4) => 5.0,
            (Land::Volcano, 0) => 4.0,
            (Land::Lagoon, 0..=5) => 3.4,
            (Land::Coast | Land::Alps | Land::Autumn, 0..=2) if !home => 11.0,
            (Land::Winter, 0 | 1) if !home => 9.0,
            (Land::Coast | Land::Alps | Land::Autumn, 3) if !home => 2.8,
            (Land::Coast | Land::Alps | Land::Autumn | Land::Winter, _) if home => 3.4,
            _ => continue,
        };
        if !yard.free(p, room) {
            continue;
        }
        yard.block(p, room);
        let at = yard.stand(p, dice.f32() * TAU);
        let (shape, glow, dice) = (&mut town.solid, &mut town.glow, &mut dice);
        match (land, what) {
            (Land::City, 0 | 1) => {
                for i in 0..3 {
                    let color = pick(dice, &CARS);
                    car(shape, &(at * Transform::from_xyz(i as f32 * 2.7 - 2.7, 0.04, 0.0)), color);
                }
            }
            (Land::City, 2 | 3) => cafe(shape, dice, &at),
            (Land::City, 4) => fountain(shape, &at),
            (Land::City, 5) => kiosk(shape, glow, dice, &at),
            (Land::City, 6) => stall(shape, dice, &at),
            (Land::City, 7 | 8) => bench(shape, &at),
            (Land::City, 9) => statue(shape, &at),
            (Land::City, 10) => bikes(shape, dice, &at),
            (Land::City, _) => {
                if dice.bool() {
                    column(shape, dice, &at);
                } else {
                    shelter(shape, glow, dice, &at);
                }
            }
            (Land::Port, _) => cargo(shape, dice, &at),
            (Land::Canyon, 0) => ghost_town(shape, dice, &at),
            (Land::Canyon, 1) => water_tower(shape, &at),
            (Land::Canyon, 2) => wagon(shape, &at),
            (Land::Canyon, _) => {
                let line: Vec<Vec3> = (0..5).map(|i| yard.on(p + (at.rotation * Vec3::X).xz() * (i as f32 * 2.4 - 4.8))).collect();
                fence(shape, &line, wood(1.0));
            }
            (Land::Volcano, _) => station(shape, glow, &at),
            (Land::Lagoon, 0 | 1) => upturned(shape, dice, &at),
            (Land::Lagoon, 2 | 3) => surf(shape, dice, &at),
            (Land::Lagoon, _) => hammock(shape, glow, dice, &at),
            (Land::Winter, 0 | 1) if !home => town.meadows.push((yard.on(p), 7.0)),
            (_, 0..=2) if !home => {
                let line: Vec<Vec3> = (0..=16).map(|i| yard.on(p + Vec2::from_angle(i as f32 / 16.0 * TAU) * 10.0)).collect();
                fence(shape, &line, if land == Land::Coast { paint(0.88, 0.86, 0.80) } else { wood(0.9) });
                town.meadows.push((yard.on(p), 7.5));
            }
            (_, 3) if !home => bales(shape, dice, &at),
            (Land::Winter, 0..=2) => snowman(shape, dice, &at),
            (Land::Winter, 3) => sledge(shape, &at),
            (Land::Winter, 4..=6) => wood_pile(shape, dice, &at, true),
            (Land::Winter, _) => shed(shape, glow, &at, 0.75),
            (_, 0 | 1) => shed(shape, glow, &at, if land == Land::Alps { 0.8 } else { 1.0 }),
            (_, 2 | 3) => wood_pile(shape, dice, &at, false),
            (_, 4 | 5) => garden(shape, dice, &at),
            (_, 6) => tractor(shape, dice, &at),
            (_, 7 | 8) => washing(shape, dice, &at),
            (_, 9) => hives(shape, dice, &at),
            (_, 10) => well(shape, &at),
            _ => bench(shape, &at),
        }
    }
}

/// One church for each track, at the first good place.
fn landmark(town: &mut Town, yard: &mut Yard, land: Land) {
    let grand = land == Land::City;
    let room = if grand { 15.0 } else { 10.0 };
    if !matches!(land, Land::City | Land::Coast | Land::Alps | Land::Autumn | Land::Winter) {
        return;
    }
    let mut places = yard.squares(24.0, 2);
    // A city is full, so there a smaller one has to do.
    let found = [room, 10.0].into_iter().find_map(|room| places.iter().position(|(p, _)| yard.free(*p, room)).map(|i| (i, room)));
    let Some((i, room)) = found else { return };
    let (p, dice) = &mut places[i];
    let p = *p;
    let near = yard.track.nodes.iter().step_by(6).map(|n| n.pos.as_vec3().xz()).min_by(|a, b| a.distance_squared(p).total_cmp(&b.distance_squared(p)));
    let to = near.map_or(Vec2::Y, |n| n - p);
    church(&mut town.solid, &mut town.glow, dice, &yard.stand(p, to.x.atan2(to.y)), grand && room > 12.0);
    yard.block(p, room);
}

pub fn build(track: &Track, rivers: &Rivers) -> Town {
    let land = track.ground.land;
    let mut yard = Yard { track, rivers, taken: HashMap::new(), houses: Vec::new() };
    for t in &track.ground.things {
        let at = Vec2::new(t.foot.x as f32, t.foot.z as f32);
        yard.block(at, t.radius as f32 + if t.kind == Kind::Tree { 0.6 } else { 0.2 });
        if t.kind == Kind::House {
            yard.houses.push((at, t.radius as f32, t.foot.y as f32));
        }
    }
    for site in field::sites(track) {
        yard.block(site.place.translation.xz(), site.room);
    }
    let mut town = Town::default();
    landmark(&mut town, &mut yard, land);
    ways(&mut town, &mut yard, land);
    furnish(&mut town, &mut yard, land);

    if matches!(land, Land::City | Land::Winter) {
        let mut strings = 0;
        for (i, a) in yard.houses.iter().enumerate() {
            for b in &yard.houses[i + 1..] {
                let gap = a.0.distance(b.0) - a.1 - b.1;
                let clear = |t: f32| {
                    let p = a.0.lerp(b.0, t);
                    track.ground.away(p.x as f64, p.y as f64) > 15.0
                };
                if strings < 40 && (3.0..15.0).contains(&gap) && (a.2 - b.2).abs() < 2.5 && (0..=6).all(|k| clear(k as f32 / 6.0)) {
                    strings += 1;
                    let up = if land == Land::City { 6.2 } else { 3.6 };
                    let way = (b.0 - a.0).normalize_or(Vec2::X);
                    let (p, q) = (a.0 + way * a.1 * 0.55, b.0 - way * b.1 * 0.55);
                    lights(&mut town.solid, &mut town.glow, Vec3::new(p.x, a.2 + up, p.y), Vec3::new(q.x, b.2 + up, q.y));
                }
            }
        }
    }
    if land == Land::Lagoon {
        let mut made: Vec<Vec2> = Vec::new();
        for (p, mut dice) in yard.squares(26.0, 3) {
            let high = yard.high(p);
            let way = (0..8).map(|i| Vec2::from_angle(i as f32 * TAU / 8.0)).min_by(|a, b| yard.high(p + *a * 9.0).total_cmp(&yard.high(p + *b * 9.0))).unwrap_or(Vec2::X);
            let clear = (0..6).all(|i| {
                let q = p + way * i as f32 * 3.0;
                track.ground.away(q.x as f64, q.y as f64) > 17.0
            });
            if (0.2..1.0).contains(&high) && yard.high(p + way * 9.0) < -0.8 && clear && made.len() < 5 && made.iter().all(|m| m.distance(p) > 60.0) {
                made.push(p);
                jetty(&mut town.solid, &mut dice, yard.on(p), Vec3::new(way.x, 0.0, way.y));
            }
        }
    }
    town
}
