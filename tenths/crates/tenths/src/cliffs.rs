//! Steep ground gets a face of broken blocks and ledges. It lies over the net of the land and ends inside it, so the
//! wheels never meet it.

use std::collections::HashSet;

use bevy::prelude::*;
use tenths_sim::ground::Land;
use tenths_sim::track::Track;

use crate::noise::{cells, noise, rows, smoothstep};
use crate::shape::{Shape, Skin, on};

/// As wide as a square of the land.
const CELL: f32 = 2.5;
/// Each square is cut into this many on a side.
const FINE: usize = 3;
const PATCH: i32 = 8;
/// How far from the road faces are worth it.
const REACH: f32 = 95.0;

/// How far the rock stands out here, and how deep in a crack it is.
pub fn face(p: Vec3, beds: f32) -> (f32, f32) {
    let bend = noise(p * 0.045, 0) * 5.0;
    let y = (p.y + bend) / beds;
    let bed = y.floor();
    let along = y - bed;
    let q = Vec3::new(p.x * 0.20, bed * 7.3, p.z * 0.20);
    let (near, next) = cells(q, 0, true);
    let edge = smoothstep(0.0, 0.16, next - near) * smoothstep(0.0, 0.09, along) * smoothstep(1.0, 0.94, along);
    let block = noise(Vec3::new(q.x * 1.3, bed * 3.7, q.z * 1.3), 0);
    let grain = noise(p * 0.55, 0) - 0.5;
    ((0.18 + block * 1.25 + along * 0.22) * (0.30 + 0.70 * edge) + grain * 0.55, 1.0 - edge)
}

pub fn build(track: &Track) -> Shape {
    let ground = &track.ground;
    let beds = match ground.land {
        Land::City | Land::Port | Land::Metro | Land::Airfield | Land::Blossom | Land::Salt => return Shape::default(),
        Land::Canyon | Land::Gorge => 2.2,
        Land::Coast | Land::Lagoon => 1.7,
        _ => 3.1,
    };
    let high = |p: Vec2| ground.high(p.x as f64, p.y as f64) as f32;
    let size = PATCH as f32 * CELL;
    let far = (REACH / size) as i32;
    let mut places: HashSet<(i32, i32)> = HashSet::new();
    let corner = ground.area().0.as_vec2();
    for n in track.nodes.iter().step_by(6) {
        let at = ((n.pos.as_vec3().xz() - corner) / size).floor().as_ivec2();
        for z in -far..=far {
            for x in -far..=far {
                if x * x + z * z <= far * far {
                    places.insert((at.x + x, at.y + z));
                }
            }
        }
    }
    let mut places: Vec<_> = places.into_iter().collect();
    places.sort_unstable();
    let mut made: Vec<Shape> = places.iter().map(|_| Shape::default()).collect();
    let end = ground.area().1.as_vec2();
    rows(&mut made, 1, |i, out| {
        let from = Vec2::new(places[i].0 as f32, places[i].1 as f32) * size;
        if from.min_element() < 0.0 || (from + size).cmpgt(end).any() {
            return;
        }
        let steep = |p: Vec2| {
            let e = 1.8;
            let slope = Vec2::new(high(p + Vec2::X * e) - high(p - Vec2::X * e), high(p + Vec2::Y * e) - high(p - Vec2::Y * e)) / (2.0 * e);
            (smoothstep(0.80, 1.20, slope.length()) * smoothstep(3.0, 6.0, ground.away(p.x as f64, p.y as f64) as f32), slope)
        };
        let places = PATCH as usize * FINE + 1;
        let mut steeps = Vec::with_capacity(places * places);
        for k in 0..places * places {
            let p = corner + from + Vec2::new((k % places) as f32, (k / places) as f32) * CELL / FINE as f32;
            steeps.push((p, steep(p)));
        }
        if steeps.iter().all(|s| s.1.0 <= 0.0) {
            return;
        }
        let points: Vec<_> = steeps
            .iter()
            .map(|&(at, (steep, slope))| {
                let p = Vec3::new(at.x, high(at), at.y);
                if steep <= 0.0 {
                    return (p - Vec3::Y * 0.3, Vec3::Y, on(LinearRgba::BLACK, Skin::Land), Vec2::new(0.0, 0.25));
                }
                let n = Vec3::new(-slope.x, 1.0, -slope.y).normalize();
                let (a, b) = n.any_orthonormal_pair();
                let (out, crack) = face(p, beds);
                let e = 0.45;
                let (da, db) = (face(p + a * e, beds).0 - out, face(p + b * e, beds).0 - out);
                let bent = (n * e - (a * da + b * db) * steep).normalize();
                (p + n * (out * steep - 0.35 * (1.0 - steep)), bent, on(LinearRgba::BLACK, Skin::Land), Vec2::new(crack * steep, 0.25))
            })
            .collect();
        // From right to left, so the faces look up.
        let turned: Vec<_> = (0..places).flat_map(|z| (0..places).rev().map(move |x| z * places + x)).map(|k| points[k]).collect();
        let hard: Vec<bool> = (0..places).flat_map(|z| (0..places).rev().map(move |x| z * places + x)).map(|k| steeps[k].1.0 > 0.0).collect();
        out[0].net(&turned, places, |k| hard[k] || hard[k + 1] || hard[k + places] || hard[k + places + 1]);
    });
    let mut all = Shape::default();
    for part in made {
        all.add(part, Transform::IDENTITY);
    }
    all
}
