//! Small parts that cars share: wipers, a skid plate and blades on the corners of the nose.

use bevy::prelude::*;

use super::Stuff::*;
use super::*;

/// A spot on the outside of the cabin, `x` metres from the middle, and the way the skin faces there.
fn on_cabin(form: &Form, x: f32, z: f32) -> (Vec3, Vec3) {
    let (mut low, mut high) = (0.30f32, 1.0f32);
    for _ in 0..16 {
        let u = (low + high) / 2.0;
        if form.cabin(u, z).x > x.abs() {
            low = u;
        } else {
            high = u;
        }
    }
    let (u, e) = (low, 0.01);
    let n = (form.cabin(u + e, z) - form.cabin(u - e, z)).cross(form.cabin(u, z + e) - form.cabin(u, z - e)).normalize_or(Vec3::Y);
    let flip = Vec3::new(if x < 0.0 { -1.0 } else { 1.0 }, 1.0, 1.0);
    (form.cabin(u, z) * flip, n * flip)
}

/// Two wipers at rest. They turn where `wiped` in `car.wesl` has the middle of its arcs. They go with the glass, as the
/// view from the seat has wipers of its own.
pub fn wipers(m: &mut Model, form: &Form) {
    let foot = form.over_z.0 + 0.12;
    let to = &mut m.glass[Trim];
    for pivot in [-0.42f32, 0.06] {
        let at = |far: f32, lift: f32| {
            let (p, n) = on_cabin(form, pivot + far * 0.985, foot + far * 0.10);
            p + n * lift
        };
        let blade: Vec<Vec3> = (0..=5).map(|i| at(0.13 + 0.33 * i as f32 / 5.0, 0.008)).collect();
        for pair in blade.windows(2) {
            to.tube(pair[0], pair[1], 0.005, BLACK);
        }
        to.tube(at(0.0, 0.016), at(0.15, 0.026), 0.008, BLACK);
        to.tube(at(0.15, 0.026), at(0.30, 0.012), 0.0055, BLACK);
        to.lathe(at(0.0, 0.0), at(0.0, 0.026), &[(0.0, 0.016), (0.8, 0.014), (1.0, 0.0)], 10, |_| BLACK);
    }
}

/// A plate of steel under the nose that slides over stones. It starts at this height.
pub fn skid(m: &mut Model, nose: f32, high: f32) {
    let (from, to) = (Vec3::new(0.0, high, nose - 0.012), Vec3::new(0.0, -0.392, nose + 0.30));
    let (long, lean) = (from.distance(to), ((from.y - to.y) / (to.z - from.z)).atan());
    let place = Transform::from_translation((from + to) / 2.0).with_rotation(Quat::from_rotation_x(lean));
    m.front[Metal].cuboid(place, Vec3::new(0.86, 0.010, long), STEEL * 0.7);
    for x in [-0.27f32, 0.0, 0.27] {
        // A slot, and a rib pressed into the steel beside it.
        m.front[Trim].cuboid(place * Transform::from_xyz(x, 0.0055, -long * 0.10), Vec3::new(0.15, 0.002, 0.030), DARK);
        m.front[Metal].cuboid(place * Transform::from_xyz(x + 0.135, 0.006, 0.0), Vec3::new(0.016, 0.008, long * 0.92), STEEL * 0.55);
    }
}

/// Two small blades on each corner of the nose. They press it down.
pub fn dives(m: &mut Model, at: Vec3) {
    for s in [-1.0f32, 1.0] {
        for (up, back, wide) in [(0.0, 0.0, 0.12), (0.105, 0.035, 0.095)] {
            let place = Transform::from_translation((at + Vec3::new(0.0, up, back)) * Vec3::new(s, 1.0, 1.0)).with_rotation(Quat::from_rotation_z(s * 0.14) * Quat::from_rotation_x(-0.24));
            m.front[Carbon].cuboid(place, Vec3::new(wide, 0.008, 0.19), CARBON);
            m.front[Rim].cuboid(place * Transform::from_xyz(s * wide * 0.5, 0.008, 0.0), Vec3::new(0.005, 0.022, 0.19), ANY);
        }
    }
}
