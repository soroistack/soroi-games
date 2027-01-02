//! The stage of the winner show, modelled in its own metres: x to the right, z to the people on the sofa.

use std::f32::consts::{PI, TAU};

use bevy::prelude::*;

use crate::shape::{Shape, rgb};

/// A step under a car: how wide and how deep.
pub const STEP: Vec2 = Vec2::new(4.9, 5.4);
/// How high the steps are, from the winner down, and where they stand.
pub const HIGH: [f32; 4] = [2.7, 1.8, 1.2, 0.7];
pub const PLACES: [f32; 4] = [0.0, -5.05, 5.05, 10.1];
/// Half of the floor.
pub const WIDE: f32 = 14.0;
pub const BACK: f32 = -8.5;
pub const FRONT: f32 = 5.0;
/// The ring of light behind the winner.
const RING: Vec3 = Vec3::new(0.0, 5.0, -5.6);

fn v(x: f32, y: f32, z: f32) -> Vec3 {
    Vec3::new(x, y, z)
}

fn bar(s: &mut Shape, at: Vec3, size: Vec3, color: LinearRgba) {
    s.cuboid(Transform::from_translation(at), size, color);
}

/// The blades behind the stage: where they stand and how high they are. The tallest are behind the winner.
fn blades() -> impl Iterator<Item = (Vec3, f32)> {
    (-8..=8).map(|i| {
        let x = i as f32 * 1.65;
        let rise = (x / 14.0 * PI / 2.0).cos().powi(2);
        (v(x, 0.0, -6.9 + x * x * 0.012), 3.4 + 5.6 * rise)
    })
}

/// Everything that only takes light: the floor, the steps and the blades.
pub fn solid(steps: &[(f32, f32)]) -> Shape {
    let mut s = Shape::default();
    let stone = rgb(0.20, 0.22, 0.28);
    let steel = rgb(0.13, 0.15, 0.20);
    // It reaches far down, because the ground beside a road can lie deep.
    let middle = (FRONT + BACK) / 2.0;
    bar(&mut s, v(0.0, -0.25, middle), v(WIDE * 2.0, 0.5, FRONT - BACK), stone);
    bar(&mut s, v(0.0, -7.5, middle), v(WIDE * 2.0 - 0.8, 14.0, FRONT - BACK - 0.8), steel);
    for &(x, high) in steps {
        bar(&mut s, v(x, high / 2.0, 0.0), v(STEP.x, high, STEP.y), stone);
        bar(&mut s, v(x, high + 0.03, 0.0), v(STEP.x - 0.5, 0.06, STEP.y - 0.5), rgb(0.30, 0.32, 0.38));
    }
    for (at, high) in blades() {
        bar(&mut s, at + Vec3::Y * high / 2.0, v(0.62, high, 1.1), steel);
    }
    bar(&mut s, v(0.0, 1.3, -7.6), v(WIDE * 2.0, 2.6, 0.3), steel);
    s
}

/// The line of light down the front of each blade, and the one along the floor.
pub fn lines() -> Shape {
    let mut s = Shape::default();
    for (at, high) in blades() {
        bar(&mut s, at + v(0.0, high / 2.0, 0.56), v(0.09, high - 0.3, 0.04), LinearRgba::WHITE);
    }
    bar(&mut s, v(0.0, -0.07, FRONT + 0.01), v(WIDE * 2.0, 0.07, 0.04), LinearRgba::WHITE);
    s
}

/// The light on one step: its edges, a wash down the front and a circle under the car.
pub fn edges(x: f32, high: f32) -> Shape {
    let mut s = Shape::default();
    let (w, d) = (STEP.x / 2.0, STEP.y / 2.0);
    let line = LinearRgba::WHITE;
    bar(&mut s, v(x, high - 0.04, d), v(STEP.x + 0.06, 0.09, 0.06), line);
    for side in [-w, w] {
        bar(&mut s, v(x + side, high - 0.04, 0.0), v(0.06, 0.09, STEP.y + 0.06), line);
        bar(&mut s, v(x + side, high / 2.0, d), v(0.06, high, 0.06), line);
    }
    let wash = |x: f32, y: f32, share: f32| (v(x, y, d + 0.012), Vec3::Z, LinearRgba::rgb(share, share, share), Vec2::ZERO);
    s.net(&[wash(x - w, 0.0, 0.03), wash(x + w, 0.0, 0.03), wash(x - w, high, 0.30), wash(x + w, high, 0.30)], 2, |_| true);
    let circle: Vec<_> = [2.30f32, 2.22]
        .into_iter()
        .flat_map(|r| (0..=64).map(move |i| (r, i as f32 / 64.0 * TAU)))
        .map(|(r, a)| (v(x + r * a.sin(), high + 0.075, r * a.cos()), Vec3::Y, line, Vec2::ZERO))
        .collect();
    s.net(&circle, 65, |_| true);
    s
}

pub fn ring() -> Shape {
    let mut s = Shape::default();
    for (r, thick) in [(3.7, 0.13), (3.25, 0.04)] {
        let at = |i: usize| {
            let a = i as f32 / 72.0 * TAU;
            RING + v(a.sin(), a.cos(), 0.0) * r
        };
        for i in 0..72 {
            s.tube(at(i), at(i + 1), thick, LinearRgba::WHITE);
        }
    }
    s
}

/// A column of light one metre wide at the foot, soft because three lie in each other.
pub fn beam() -> Shape {
    let mut s = Shape::default();
    let share = |t: f32| 0.16 * (1.0 - t).powf(1.6);
    for wide in [1.0, 0.62, 0.30] {
        let rings: [(f32, f32); 9] = std::array::from_fn(|i| {
            let t = i as f32 / 8.0;
            (t, wide * (0.28 + 1.5 * t))
        });
        s.lathe(Vec3::ZERO, Vec3::Y * 26.0, &rings, 24, |k| LinearRgba::WHITE.with_alpha(share(rings[k].0)));
    }
    s
}

fn ball(s: &mut Shape, at: Vec3, r: f32, color: LinearRgba) {
    let rings: [(f32, f32); 9] = std::array::from_fn(|i| {
        let a = i as f32 / 8.0 * PI;
        ((1.0 - a.cos()) / 2.0, r * a.sin())
    });
    s.lathe(at - Vec3::Y * r, at + Vec3::Y * r, &rings, 16, |_| color);
}

/// Eight points on a band, about a metre wide.
pub fn crown() -> Shape {
    let mut s = Shape::default();
    let gold = LinearRgba::WHITE;
    s.lathe(Vec3::ZERO, Vec3::Y * 0.17, &[(0.0, 0.50), (0.0, 0.545), (0.25, 0.525), (0.75, 0.525), (1.0, 0.545), (1.0, 0.50)], 48, |_| gold);
    let around = |a: f32, r: f32, y: f32| v(r * a.sin(), y, r * a.cos());
    let row = |top: bool| {
        (0..=96).map(move |i| {
            let peak = 1.0 - ((i as f32 / 12.0).fract() * 2.0 - 1.0).abs();
            let up = if top { 0.05 + peak * 0.42 } else { 0.0 };
            let a = i as f32 / 96.0 * TAU;
            (around(a, 0.52 + up * 0.28, 0.16 + up), around(a, 1.0, -0.25).normalize(), gold, Vec2::ZERO)
        })
    };
    let points: Vec<_> = row(false).chain(row(true)).collect();
    s.net(&points, 97, |_| true);
    for i in 0..8 {
        let a = (i as f32 + 0.5) / 8.0 * TAU;
        ball(&mut s, around(a, 0.655, 0.66), 0.062, gold);
        ball(&mut s, around(a, 0.53, 0.085), 0.045, if i % 2 == 0 { LinearRgba::rgb(0.75, 0.02, 0.03) } else { LinearRgba::rgb(0.03, 0.20, 0.80) });
    }
    s
}
