//! What the things of the party games look like: rings, glows, the bomb and the red gate.

use std::f32::consts::TAU;

use bevy::prelude::*;
use tenths_sim::track::Track;

use super::between;
use crate::game::Seen;
use crate::shape::{Shape, rgb};

/// All that is drawn in a frame, one mesh for each way to draw.
#[derive(Default)]
pub struct Sheets {
    /// Lit like everything else.
    pub solid: Shape,
    pub smoke: Shape,
    /// Light that is added on top.
    pub light: Shape,
    /// Black on the road.
    pub burnt: Shape,
}

/// The road under a car, a hand above it.
pub fn floor(seen: &Seen) -> Vec3 {
    seen.pos - seen.rot * Vec3::Y * 0.42
}

/// The middle of a bomb that sits on the car.
pub fn roof(seen: &Seen) -> Vec3 {
    seen.pos + seen.rot * Vec3::Y * 1.40
}

pub fn ball(shape: &mut Shape, at: Vec3, size: f32, color: LinearRgba) {
    let rings = [0.0f32, 0.05, 0.18, 0.36, 0.5, 0.64, 0.82, 0.95, 1.0].map(|t| (t, size * (1.0 - (t * 2.0 - 1.0).powi(2)).max(0.0).sqrt()));
    let half = Vec3::Y * size.max(0.01);
    shape.lathe(at - half, at + half, &rings, 12, |_| color);
}

/// A ball that is thin at the rim. The seed makes one puff of smoke unlike another.
pub fn glow(shape: &mut Shape, at: Vec3, size: f32, color: LinearRgba, seed: f32) {
    let from = shape.count();
    ball(shape, at, size, color);
    shape.stamp(from, Vec2::new(1.0, seed));
}

/// Rings of colour around a middle: how far out, and the colour there.
pub fn disc(shape: &mut Shape, at: Vec3, up: Vec3, rings: &[(f32, LinearRgba)]) {
    const PARTS: usize = 40;
    let right = up.any_orthonormal_vector();
    let ahead = up.cross(right);
    let mut points = Vec::with_capacity(rings.len() * (PARTS + 1));
    for &(wide, color) in rings {
        for i in 0..=PARTS {
            let (s, c) = (i as f32 / PARTS as f32 * TAU).sin_cos();
            points.push((at + (right * s + ahead * c) * wide, up, color, Vec2::ZERO));
        }
    }
    shape.net(&points, PARTS + 1, |_| true);
}

pub fn ring(shape: &mut Shape, at: Vec3, up: Vec3, wide: f32, soft: f32, color: LinearRgba) {
    let none = color.with_alpha(0.0);
    disc(shape, at, up, &[((wide - soft).max(0.0), none), (wide, color), (wide + soft * 0.45, none)]);
}

/// Shine on the road under a car.
pub fn pool(shape: &mut Shape, seen: &Seen, wide: f32, color: LinearRgba) {
    let part = |a: f32| color.with_alpha(color.alpha * a);
    disc(shape, floor(seen) - seen.rot * Vec3::Y * 0.02, seen.rot * Vec3::Y, &[(0.0, color), (wide * 0.35, part(0.80)), (wide * 0.7, part(0.25)), (wide, part(0.0))]);
}

/// Light that stands over a car: how high, and how strong there.
fn shaft(light: &mut Shape, at: Vec3, wide: f32, color: LinearRgba, rows: &[(f32, f32)]) {
    let mut points = Vec::with_capacity(rows.len() * 17);
    for &(high, a) in rows {
        for i in 0..=16 {
            let (s, c) = (i as f32 / 16.0 * TAU).sin_cos();
            let out = Vec3::new(s, 0.0, c);
            points.push((at + out * wide + Vec3::Y * high, out, color.with_alpha(a), Vec2::X));
        }
    }
    light.net(&points, 17, |_| true);
}

/// Everybody has to see who is it, also from the other side of the track.
pub fn crown(light: &mut Shape, seen: &Seen, now: f32, safe: bool) {
    let up = seen.rot * Vec3::Y;
    let floor = floor(seen);
    let yellow = rgb(1.0, 0.76, 0.08);
    // It blinks until it can be passed on.
    let strong = if safe { 0.45 + 0.40 * (now * 20.0).sin() } else { 1.0 };
    let beat = (now * 1.4).fract();
    pool(light, seen, 3.4, (yellow * 0.9).with_alpha(0.5 * strong));
    ring(light, floor, up, 2.7, 0.38, (yellow * 2.8).with_alpha(strong));
    ring(light, floor, up, 2.7 + beat * 2.4, 0.35, (yellow * 1.8).with_alpha(strong * (1.0 - beat).powi(2)));
    shaft(light, seen.pos, 1.5, yellow * 1.6, &[(1.7, 0.0), (5.0, 0.26 * strong), (15.0, 0.16 * strong), (36.0, 0.0)]);
}

/// Black and round, with a fuse that gets shorter. `near` is 1 when it goes off, `beat` jumps to 1 with every tick.
/// Gives back where the fuse burns.
pub fn bomb(sheets: &mut Sheets, seen: &Seen, at: Vec3, near: f32, beat: f32) -> Vec3 {
    let (solid, light) = (&mut sheets.solid, &mut sheets.light);
    let hot = rgb(1.0, 0.09, 0.03);
    let size = 0.33 * (1.0 + 0.30 * near + (0.05 + 0.22 * near) * beat);
    let red = (0.12 + 0.88 * near) * beat;
    ball(solid, at, size, rgb(0.06, 0.06, 0.075).mix(&rgb(1.0, 0.10, 0.05), red));
    glow(light, at, size * 1.03, (hot * 1.6).with_alpha(red), 0.0);
    glow(light, at, size * 3.2, hot.with_alpha(0.12 + 0.55 * red), 0.0);
    pool(light, seen, 4.2, (hot * 1.3).with_alpha(0.15 + 0.65 * red));
    shaft(light, seen.pos, 0.9, hot * 1.5, &[(2.3, 0.0), (4.5, 0.10 + 0.22 * red), (9.0, 0.06 + 0.10 * red), (17.0, 0.0)]);

    let up = (seen.rot * Vec3::new(0.35, 1.0, 0.15)).normalize();
    let bend = seen.rot * Vec3::X;
    let neck = at + up * size * 0.90;
    let grey = rgb(0.24, 0.24, 0.27);
    solid.lathe(neck, neck + up * 0.10, &[(0.0, size * 0.32), (0.99, size * 0.32), (1.0, 0.0)], 10, |_| grey);
    let mut end = neck + up * 0.10;
    for k in 0..5 {
        let next = end + (up + bend * (0.28 * k as f32)).normalize() * 0.075 * (1.0 - 0.8 * near);
        solid.tube(end, next, 0.026, rgb(0.88, 0.80, 0.62));
        end = next;
    }
    glow(light, end, 0.07, rgb(1.0, 0.92, 0.70).with_alpha(3.0), 0.0);
    glow(light, end, between(0.22, 0.38), rgb(1.0, 0.60, 0.18).with_alpha(1.3), 0.0);
    end
}

/// How far along the track every node is, in metres.
pub fn lengths(track: &Track) -> Vec<f32> {
    let mut sum = 0.0;
    let steps = track.nodes.windows(2).map(|n| {
        sum += n[0].pos.distance(n[1].pos) as f32;
        sum
    });
    std::iter::once(0.0).chain(steps).collect()
}

/// A wall of red light across the road, this many metres along the track. Its shine runs ahead to the car it hunts.
pub fn gate(light: &mut Shape, track: &Track, lengths: &[f32], along: f32, left: f32, now: f32) {
    let place = |on: f32, side: f32, high: f32| {
        let at = along + on;
        let i = lengths.partition_point(|l| *l < at).clamp(1, lengths.len() - 1);
        let part = ((at - lengths[i - 1]) / (lengths[i] - lengths[i - 1]).max(1e-3)).clamp(0.0, 1.0);
        let point = |k: usize| {
            let node = &track.nodes[k];
            node.at(node.half * side as f64, high as f64).as_vec3()
        };
        point(i - 1).lerp(point(i), part)
    };
    let up = (place(0.0, 0.0, 1.0) - place(0.0, 0.0, 0.0)).normalize_or(Vec3::Y);
    // Nervous in the last three seconds.
    let hurry = if left < 3.0 { 0.80 + 0.30 * (now * 17.0).sin() } else { 0.75 };
    let red = |a: f32| (rgb(1.0, 0.10, 0.04) * 2.8).with_alpha(a * hurry);
    let mut strip = |rows: &[(f32, f32, f32)]| {
        let mut points = Vec::with_capacity(rows.len() * 13);
        for &(on, high, a) in rows {
            for k in 0..=12 {
                points.push((place(on, k as f32 / 6.0 - 1.0, high), up, red(a), Vec2::ZERO));
            }
        }
        light.net(&points, 13, |_| true);
    };
    strip(&[(-0.40, 0.07, 0.0), (-0.16, 0.07, 1.0), (0.16, 0.07, 1.0), (0.40, 0.07, 0.30), (3.0, 0.07, 0.16), (6.0, 0.07, 0.06), (9.0, 0.07, 0.0)]);
    strip(&[(0.0, 0.05, 0.36), (0.0, 0.9, 0.14), (0.0, 3.4, 0.0)]);
    let scan = 0.35 + 1.3 * (1.0 - (now * 3.2).cos());
    strip(&[(0.0, scan - 0.30, 0.0), (0.0, scan, 0.60), (0.0, scan + 0.05, 0.0)]);
    for side in [-1.0, 1.0] {
        let (foot, top) = (place(0.0, side, 0.0), place(0.0, side, 3.6));
        for (wide, a) in [(0.06, 1.4), (0.34, 0.35)] {
            let from = light.count();
            light.lathe(foot, top, &[(0.0, wide), (1.0, wide)], 8, |_| red(a));
            light.stamp(from, Vec2::X);
        }
    }
}
