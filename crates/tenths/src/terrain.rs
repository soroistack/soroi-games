//! The ground as a mesh: fine near the road, coarser the further away it is.

use bevy::prelude::*;
use tenths_sim::track::Track;

use crate::noise::{rows, smoothstep};
use crate::shape::{Shape, Skin};

/// Squares on each side of a piece.
const PARTS: usize = 16;
/// The whole land is a square this wide.
const WIDE: f32 = 3840.0;
const FINEST: f32 = 40.0;

struct Piece {
    corner: Vec2,
    size: f32,
    /// Heights with one more row on every side, for the slopes at the edges.
    high: Vec<f32>,
    worn: Vec<f32>,
}

fn cut(corner: Vec2, size: f32, road: &[Vec2], out: &mut Vec<Piece>) {
    let middle = corner + size / 2.0;
    let far = road.iter().map(|p| ((*p - middle).abs() - size / 2.0).max(Vec2::ZERO).length_squared()).fold(f32::MAX, f32::min).sqrt();
    if size > FINEST && far < (size - FINEST) * 0.9 + 6.0 {
        for i in 0..4 {
            cut(corner + Vec2::new((i % 2) as f32, (i / 2) as f32) * size / 2.0, size / 2.0, road, out);
        }
    } else {
        out.push(Piece { corner, size, high: Vec::new(), worn: Vec::new() });
    }
}

pub fn build(track: &Track) -> Shape {
    let ground = &track.ground;
    let road: Vec<Vec2> = track.nodes.iter().step_by(8).map(|n| Vec2::new(n.pos.x as f32, n.pos.z as f32)).collect();
    let (lo, size) = ground.area();
    let middle = (lo + size / 2.0).as_vec2();
    // On the net of the sim, so the mesh is where the wheels are.
    let corner = lo.as_vec2() + ((middle - WIDE / 2.0 - lo.as_vec2()) / FINEST).round() * FINEST;
    let mut pieces = Vec::new();
    cut(corner, WIDE, &road, &mut pieces);
    let columns = PARTS + 3;
    rows(&mut pieces, 1, |_, piece| {
        let piece = &mut piece[0];
        let cell = piece.size / PARTS as f32;
        for i in 0..columns * columns {
            let p = piece.corner + Vec2::new((i % columns) as f32 - 1.0, (i / columns) as f32 - 1.0) * cell;
            piece.high.push(ground.high(p.x as f64, p.y as f64) as f32);
            piece.worn.push(1.0 - smoothstep(0.6, 3.6, ground.away(p.x as f64, p.y as f64) as f32));
        }
    });

    let mut shape = Shape::default();
    for piece in &pieces {
        if piece.high.iter().all(|h| *h < -4.0) {
            continue;
        }
        let cell = piece.size / PARTS as f32;
        // The outer rows hang down like a curtain, so no gap shows where fine and coarse pieces meet.
        let points: Vec<_> = (0..columns * columns)
            .map(|i| {
                // From right to left, so the faces look up.
                let (x, z) = (columns - 1 - i % columns, i / columns);
                let (inx, inz) = (x.clamp(1, columns - 2), z.clamp(1, columns - 2));
                let at = |x: usize, z: usize| piece.high[z * columns + x];
                let k = inz * columns + inx;
                let n = Vec3::new(at(inx - 1, inz) - at(inx + 1, inz), 2.0 * cell, at(inx, inz - 1) - at(inx, inz + 1)).normalize();
                let p = piece.corner + Vec2::new(inx as f32 - 1.0, inz as f32 - 1.0) * cell;
                let hang = if (inx, inz) == (x, z) { 0.0 } else { cell * 0.7 };
                let color = LinearRgba::new(piece.worn[k], 0.0, 0.0, Skin::Land as i32 as f32 / 10.0);
                (Vec3::new(p.x, piece.high[k] - hang, p.y), n, color, Vec2::ZERO)
            })
            .collect();
        shape.net(&points, columns, |i| {
            let at = |i: usize| points[i].0.y;
            at(i).max(at(i + 1)).max(at(i + columns)).max(at(i + columns + 1)) > -4.0
        });
    }
    shape
}
