//! A track as one line, seen from above.

use bevy::asset::RenderAssetUsages;
use bevy::prelude::*;
use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};
use tenths_sim::track::Track;

/// The track in a picture of this size, with a line of this half width. `ink` gives the colour at a node.
pub fn draw(track: &Track, size: Vec2, half: f32, ink: impl Fn(usize) -> [u8; 3]) -> Image {
    let place = frame(track, size, half);
    let mut line: Vec<Vec2> = road(track).into_iter().map(place).collect();
    if track.laps > 0 {
        line.push(line[0]);
    }

    let wide = size.x as usize;
    let mut near = vec![(f32::MAX, 0); wide * size.y as usize];
    let mut paint = |a: Vec2, b: Vec2, more: f32, node: usize| {
        let (lo, hi) = ((a.min(b) - more - 1.0).max(Vec2::ZERO), (a.max(b) + more + 1.0).min(size - 1.0));
        for y in lo.y as usize..=hi.y as usize {
            for x in lo.x as usize..=hi.x as usize {
                let far = to_piece(Vec2::new(x as f32, y as f32) + 0.5, a, b) - more;
                let spot = &mut near[y * wide + x];
                if far < spot.0 {
                    *spot = (far, node);
                }
            }
        }
    };
    for (i, w) in line.windows(2).enumerate() {
        paint(w[0], w[1], half, i * 3);
    }
    // The start is a dot.
    paint(line[0], line[0], half * 2.4, 0);
    let pixels = near
        .into_iter()
        .flat_map(|(far, node)| {
            let [r, g, b] = ink(node);
            [r, g, b, ((0.5 - far).clamp(0.0, 1.0) * 255.0) as u8]
        })
        .collect();
    Image::new(
        Extent3d { width: size.x as u32, height: size.y as u32, depth_or_array_layers: 1 },
        TextureDimension::D2,
        pixels,
        TextureFormat::Rgba8UnormSrgb,
        RenderAssetUsages::RENDER_WORLD,
    )
}

fn road(track: &Track) -> Vec<Vec2> {
    track.nodes.iter().step_by(3).map(|n| n.way().as_vec3().xz()).collect()
}

/// Where a place on the ground lies in such a picture. The track is turned so that it lies as flat as it can.
pub fn frame(track: &Track, size: Vec2, half: f32) -> impl Fn(Vec2) -> Vec2 + use<> {
    let road = road(track);
    let (scale, turn) = (0..36)
        .map(|i| {
            let turn = Vec2::from_angle(i as f32 * 5f32.to_radians());
            (((size - 6.0 * half) / box_of(&road, turn).size()).min_element(), turn)
        })
        .max_by(|a, b| a.0.total_cmp(&b.0))
        .unwrap();
    let middle = box_of(&road, turn).center();
    move |p| (turn.rotate(p) - middle) * scale + size / 2.0
}

fn box_of(road: &[Vec2], turn: Vec2) -> Rect {
    road.iter().fold(Rect::EMPTY, |r, p| r.union_point(turn.rotate(*p)))
}

fn to_piece(p: Vec2, a: Vec2, b: Vec2) -> f32 {
    let way = b - a;
    let t = ((p - a).dot(way) / way.length_squared().max(1e-6)).clamp(0.0, 1.0);
    p.distance(a + way * t)
}
