//! Rock that stands up on its own: blocks on the far peaks, where the net of the land is too coarse to look like rock,
//! and boulders that broke off in slabs.

use bevy::prelude::*;
use tenths_sim::ground::Land;
use tenths_sim::track::Track;

use crate::cliffs::face;
use crate::noise::{noise, rows, smoothstep};
use crate::shape::{Shape, Skin, on};
use crate::terrain::Net;

const STEP: f32 = 3.2;
const PATCH: usize = 20;
/// Closer to the road than this `cliffs` has finer faces.
const NEAR: f32 = 92.0;
const REACH: f32 = 420.0;
/// How much larger the blocks are than those beside the road.
const GROW: f32 = 3.2;

pub fn peaks(track: &Track, net: &Net) -> Shape {
    let ground = &track.ground;
    if ground.land != Land::Summit {
        return Shape::default();
    }
    let (corner, area) = (ground.area().0.as_vec2(), ground.area().1.as_vec2());
    let size = PATCH as f32 * STEP;
    let (wide, deep) = ((area.x / size) as usize, (area.y / size) as usize);
    let road: Vec<Vec2> = track.nodes.iter().step_by(8).map(|n| n.pos.as_vec3().xz()).collect();
    let high = |p: Vec2| ground.high(p.x as f64, p.y as f64) as f32;
    let mut made: Vec<Shape> = (0..wide * deep).map(|_| Shape::default()).collect();
    rows(&mut made, 1, |i, out| {
        let from = corner + Vec2::new((i % wide) as f32, (i / wide) as f32) * size;
        let by: Vec<Vec2> = road.iter().copied().filter(|p| p.distance(from + size / 2.0) < REACH + size).collect();
        if by.is_empty() {
            return;
        }
        let columns = PATCH + 1;
        // From right to left, so the faces look up.
        let points: Vec<_> = (0..columns * columns)
            .map(|k| {
                let at = from + Vec2::new((PATCH - k % columns) as f32, (k / columns) as f32) * STEP;
                let away = by.iter().map(|p| p.distance_squared(at)).fold(f32::MAX, f32::min).sqrt();
                let e = STEP;
                let slope = Vec2::new(high(at + Vec2::X * e) - high(at - Vec2::X * e), high(at + Vec2::Y * e) - high(at - Vec2::Y * e)) / (2.0 * e);
                let top = high(at).max(net.high(at));
                let part = smoothstep(0.50, 0.85, slope.length()) * smoothstep(NEAR, NEAR + 20.0, away) * smoothstep(REACH, REACH - 60.0, away) * smoothstep(2.0, 10.0, top);
                let p = Vec3::new(at.x, top, at.y);
                if part <= 0.0 {
                    return (part, (p - Vec3::Y * 1.5, Vec3::Y, on(LinearRgba::BLACK, Skin::Land), Vec2::new(0.0, 0.25)));
                }
                let n = Vec3::new(-slope.x, 1.0, -slope.y).normalize();
                let (a, b) = n.any_orthonormal_pair();
                let (stands, crack) = face(p / GROW, 3.1);
                let e = 0.45;
                let (da, db) = (face(p / GROW + a * e, 3.1).0 - stands, face(p / GROW + b * e, 3.1).0 - stands);
                let bent = (n * e - (a * da + b * db) * part).normalize();
                let place = p + n * (stands * GROW * part - 1.5 * (1.0 - part));
                (part, (place, bent, on(LinearRgba::BLACK, Skin::Land), Vec2::new(crack * part, 0.25)))
            })
            .collect();
        if points.iter().all(|p| p.0 <= 0.0) {
            return;
        }
        let net: Vec<_> = points.iter().map(|p| p.1).collect();
        let hard = |k: usize| points[k].0 > 0.0;
        out[0].net(&net, columns, |k| hard(k) || hard(k + 1) || hard(k + columns) || hard(k + columns + 1));
    });
    let mut all = Shape::default();
    for part in made {
        all.add(part, Transform::IDENTITY);
    }
    all
}

/// A large one has a lower piece that leans on it.
pub fn boulder(shape: &mut Shape, foot: Vec3, r: f32, tall: f32, seed: f32) {
    block(shape, foot + Vec3::Y * tall * 0.30, Vec3::new(r * 0.86, tall * 0.70, r * 0.76), seed, (14, 10));
    if r > 1.6 {
        let way = Vec3::new(seed.cos(), 0.0, seed.sin());
        block(shape, foot + way * r * 0.55 + Vec3::Y * tall * 0.10, Vec3::new(r * 0.50, tall * 0.42, r * 0.56), seed + 3.7, (10, 7));
    }
}

/// A box with worn edges, in three beds that do not lie quite on top of each other.
fn block(shape: &mut Shape, middle: Vec3, size: Vec3, seed: f32, parts: (usize, usize)) {
    let (across, up) = parts;
    let turn = Quat::from_rotation_y(seed * 2.3) * Quat::from_rotation_x((seed * 1.7).sin() * 0.16) * Quat::from_rotation_z((seed * 2.9).cos() * 0.14);
    let place = |i: usize, j: usize| {
        let (a, b) = (-((i % across) as f32) / across as f32 * std::f32::consts::TAU, (j as f32 / up as f32 - 0.5) * std::f32::consts::PI);
        let out = Vec3::new(a.cos() * b.cos(), b.sin(), a.sin() * b.cos());
        let four = out * out * out * out;
        let square = out / four.element_sum().sqrt().sqrt();
        let bed = ((square.y * 0.5 + 0.5) * 3.0).floor().clamp(0.0, 2.0);
        let slip = noise(Vec3::new(bed * 5.3 + 0.4, seed, 0.6), 0) - 0.5;
        let wide = 1.06 - bed * 0.11 + slip * 0.34;
        let worn = 1.0 + (noise(out * 1.9 + seed, 0) - 0.5) * 0.45;
        middle + turn * (square * Vec3::new(wide, 1.0, wide) * size * worn)
    };
    let points: Vec<_> = (0..=up)
        .flat_map(|j| (0..=across).map(move |i| (i, j)))
        .map(|(i, j)| {
            let p = place(i, j);
            let (low, high) = (j.saturating_sub(1), (j + 1).min(up));
            let n = (place(i + 1, j) - place(i + across - 1, j)).cross(place(i, high) - place(i, low)).normalize_or((p - middle).normalize_or(Vec3::Y));
            (p, n, on(LinearRgba::BLACK, Skin::Land), Vec2::ZERO)
        })
        .collect();
    shape.net(&points, across + 1, |_| true);
}
