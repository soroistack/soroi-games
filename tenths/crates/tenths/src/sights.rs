//! What stands on the sights a road goes around: a lighthouse, a chapel, a ruin, a watch tower, a dome on a peak, and a
//! house on the water of a lake.

use std::f32::consts::TAU;

use bevy::prelude::*;
use tenths_sim::ground::Land as Region;
use tenths_sim::track::{Sight, Track};

use crate::land::Land;
use crate::road::coral;
use crate::shape::{Shape, Skin, on, rgb};

pub fn build(land: &mut Land, track: &Track) {
    for view in &track.views {
        let p = view.at.as_vec3();
        let near = track.nodes.iter().map(|n| n.pos.as_vec3()).min_by(|a, b| a.distance_squared(p).total_cmp(&b.distance_squared(p)));
        let to = near.map_or(Vec3::X, |n| (n - p).with_y(0.0).normalize_or(Vec3::X));
        let foot = p.with_y(track.ground.high(view.at.x, view.at.z) as f32);
        // Its front looks at the road.
        let turn = Transform::from_translation(foot).looking_to(to, Vec3::Y);
        match view.sight {
            Sight::Crater { .. } => {}
            Sight::Lake(_) => pavilion(land, turn.with_translation(foot.with_y(foot.y.max(0.0)))),
            Sight::Mesa { .. } => ruin(&mut land.things, turn, track.ground.land),
            Sight::Peak { .. } => match track.ground.land {
                Region::Coast | Region::Lagoon | Region::Port => lighthouse(land, turn),
                Region::Alps | Region::Winter | Region::Autumn | Region::Blossom => chapel(land, turn, track.ground.land == Region::Winter),
                Region::Canyon | Region::Gorge | Region::Volcano => ruin(&mut land.things, turn, track.ground.land),
                Region::Timber | Region::City | Region::Metro => lookout(land, turn),
                Region::Salt | Region::Summit | Region::Airfield => dome(land, turn),
            },
        }
    }
}

fn painted(r: f32, g: f32, b: f32) -> LinearRgba {
    on(rgb(r, g, b), Skin::Painted)
}

fn stone(light: f32) -> LinearRgba {
    on(LinearRgba::rgb(0.33 * light, 0.31 * light, 0.27 * light), Skin::Concrete)
}

/// White and red bands, a balcony and a room of glass with the light.
fn lighthouse(land: &mut Land, turn: Transform) {
    let v = |x: f32, y: f32, z: f32| turn * Vec3::new(x, y, z);
    let (white, red, dark) = (painted(0.93, 0.92, 0.88), on(coral(), Skin::Painted), painted(0.13, 0.15, 0.17));
    let solid = &mut land.things;
    solid.lathe(v(0.0, -6.0, 0.0), v(0.0, 1.2, 0.0), &[(0.0, 7.5), (1.0, 6.4), (1.0, 0.0)], 24, |_| stone(1.0));
    let (bands, tall, low, high) = (7, 27.0f32, 4.3f32, 2.6f32);
    for k in 0..bands {
        let at = |k: usize| k as f32 / bands as f32;
        let wide = |t: f32| low + (high - low) * t;
        solid.lathe(v(0.0, 1.2 + tall * at(k), 0.0), v(0.0, 1.2 + tall * at(k + 1), 0.0), &[(0.0, wide(at(k))), (1.0, wide(at(k + 1)))], 24, |_| if k % 2 == 0 { white } else { red });
    }
    let top = 1.2 + tall;
    solid.lathe(v(0.0, top, 0.0), v(0.0, top + 0.6, 0.0), &[(0.0, 2.6), (0.0, 4.0), (1.0, 4.0), (1.0, 0.0)], 24, |_| dark);
    for k in 0..16 {
        let a = k as f32 / 16.0 * TAU;
        let b = (k + 1) as f32 / 16.0 * TAU;
        solid.tube(v(a.cos() * 3.8, top + 0.6, a.sin() * 3.8), v(a.cos() * 3.8, top + 1.7, a.sin() * 3.8), 0.06, dark);
        solid.tube(v(a.cos() * 3.8, top + 1.7, a.sin() * 3.8), v(b.cos() * 3.8, top + 1.7, b.sin() * 3.8), 0.06, dark);
    }
    for k in 0..8 {
        let a = k as f32 / 8.0 * TAU;
        solid.tube(v(a.cos() * 2.0, top + 0.6, a.sin() * 2.0), v(a.cos() * 2.0, top + 4.2, a.sin() * 2.0), 0.09, dark);
    }
    solid.lathe(v(0.0, top + 4.2, 0.0), v(0.0, top + 7.0, 0.0), &[(0.0, 0.0), (0.0, 2.7), (0.75, 0.5), (0.8, 0.35), (1.0, 0.0)], 20, |_| red);
    land.glow.lathe(v(0.0, top + 0.8, 0.0), v(0.0, top + 4.0, 0.0), &[(0.0, 0.0), (0.1, 1.2), (0.9, 1.2), (1.0, 0.0)], 14, |_| LinearRgba::WHITE);
    // The house of the keeper.
    let house = turn * Transform::from_xyz(9.5, 0.0, 2.0);
    solid.cuboid(house * Transform::from_xyz(0.0, 0.0, 0.0), Vec3::new(8.0, 8.4, 6.0), white);
    gable(solid, house * Transform::from_xyz(0.0, 4.2, 0.0), Vec3::new(9.0, 3.0, 7.0), on(rgb(0.45, 0.20, 0.15), Skin::Roof));
}

/// A roof with two sides, its ridge along x.
fn gable(solid: &mut Shape, turn: Transform, size: Vec3, color: LinearRgba) {
    let h = size / 2.0;
    let v = |x: f32, y: f32, z: f32| turn * Vec3::new(x * h.x, y * size.y, z * h.z);
    let (a, b) = (v(-1.0, 1.0, 0.0), v(1.0, 1.0, 0.0));
    solid.quad([v(-1.0, 0.0, 1.0), v(1.0, 0.0, 1.0), b, a], color);
    solid.quad([v(1.0, 0.0, -1.0), v(-1.0, 0.0, -1.0), a, b], color);
    solid.triangle([v(1.0, 0.0, 1.0), v(1.0, 0.0, -1.0), b], color);
    solid.triangle([v(-1.0, 0.0, -1.0), v(-1.0, 0.0, 1.0), a], color);
    solid.quad([v(-1.0, 0.0, -1.0), v(1.0, 0.0, -1.0), v(1.0, 0.0, 1.0), v(-1.0, 0.0, 1.0)], color);
}

/// A white chapel with a tower and a pointed roof.
fn chapel(land: &mut Land, turn: Transform, snow: bool) {
    let white = painted(0.90, 0.88, 0.82);
    let roof = if snow { on(LinearRgba::rgb(0.74, 0.79, 0.86), Skin::Snow) } else { on(rgb(0.30, 0.17, 0.13), Skin::Roof) };
    let solid = &mut land.things;
    solid.cuboid(turn * Transform::from_xyz(0.0, -2.6, 0.0), Vec3::new(24.0, 6.4, 15.0), stone(0.9));
    solid.cuboid(turn * Transform::from_xyz(2.0, 4.0, 0.0), Vec3::new(14.0, 7.0, 8.0), white);
    gable(solid, turn * Transform::from_xyz(2.0, 7.4, 0.0), Vec3::new(15.4, 5.0, 9.6), roof);
    solid.cuboid(turn * Transform::from_xyz(-7.0, 8.0, 0.0), Vec3::new(5.2, 15.4, 5.2), white);
    // Four sides that meet high above the bells.
    let v = |x: f32, y: f32, z: f32| turn * Vec3::new(-7.0 + x, y, z);
    let tip = v(0.0, 26.0, 0.0);
    let eaves = [v(-3.2, 15.6, 3.2), v(3.2, 15.6, 3.2), v(3.2, 15.6, -3.2), v(-3.2, 15.6, -3.2)];
    for k in 0..4 {
        solid.triangle([eaves[k], eaves[(k + 1) % 4], tip], roof);
    }
    solid.quad([eaves[3], eaves[2], eaves[1], eaves[0]], roof);
    let gold = on(LinearRgba::rgb(0.80, 0.50, 0.14), Skin::Steel);
    solid.tube(tip - Vec3::Y * 0.4, tip + Vec3::Y * 2.2, 0.10, gold);
    solid.tube(v(-0.7, 27.4, 0.0), v(0.7, 27.4, 0.0), 0.10, gold);
    for x in [-2.0f32, 2.0, 6.0] {
        for z in [-4.05f32, 4.05] {
            land.glow.cuboid(turn * Transform::from_xyz(x, 4.6, z), Vec3::new(1.0, 3.0, 0.06), LinearRgba::WHITE);
        }
    }
    for (x, z) in [(0.0, 2.65f32), (0.0, -2.65)] {
        land.glow.cuboid(turn * Transform::from_xyz(-7.0 + x, 12.6, z), Vec3::new(1.5, 2.4, 0.06), LinearRgba::WHITE);
    }
}

/// Walls and towers of an old castle, each as high as time has left it.
fn ruin(solid: &mut Shape, turn: Transform, region: Region) {
    let tone = match region {
        Region::Canyon | Region::Gorge => LinearRgba::rgb(0.42, 0.22, 0.13),
        Region::Volcano => LinearRgba::rgb(0.075, 0.066, 0.066),
        _ => LinearRgba::rgb(0.30, 0.28, 0.24),
    };
    let color = |light: f32| on(tone * light, Skin::Concrete);
    let v = |x: f32, y: f32, z: f32| turn * Vec3::new(x, y, z);
    let towers = [(-14.0f32, 10.0f32, 13.0f32), (14.0, 10.0, 19.0), (14.0, -10.0, 9.0), (-14.0, -10.0, 23.0)];
    for (i, &(x, z, tall)) in towers.iter().enumerate() {
        solid.lathe(v(x, -8.0, z), v(x, tall, z), &[(0.0, 4.6), (0.4, 3.9), (1.0, 3.7), (1.0, 2.6), (0.9, 2.6), (0.9, 0.0)], 18, |k| color(if k > 2 { 0.6 } else { 1.0 }));
        for k in 0..8 {
            // Teeth on the tower, and some are gone.
            if (k * 5 + i * 3) % 7 < 2 {
                continue;
            }
            let a = k as f32 / 8.0 * TAU;
            let at = turn * Transform::from_xyz(x + a.cos() * 3.2, tall + 0.7, z + a.sin() * 3.2).with_rotation(Quat::from_rotation_y(-a));
            solid.cuboid(at, Vec3::new(1.0, 1.5, 1.3), color(0.95));
        }
        let (to_x, to_z, _) = towers[(i + 1) % 4];
        let long = Vec2::new(to_x - x, to_z - z).length();
        let parts = 7;
        for k in 0..parts {
            let t = (k as f32 + 0.5) / parts as f32;
            let left = 4.0 + 3.6 * ((i * 7 + k * 3) as f32 * 1.7).sin().abs();
            // A gap where the gate was.
            if i == 1 && k == 3 {
                continue;
            }
            let at = Transform::from_xyz(x + (to_x - x) * t, left / 2.0 - 4.0, z + (to_z - z) * t).with_rotation(Quat::from_rotation_y(-(to_z - z).atan2(to_x - x)));
            solid.cuboid(turn * at, Vec3::new(long / parts as f32 + 0.05, left + 8.0, 1.8), color(0.86 + 0.06 * (k % 3) as f32));
        }
    }
}

/// A cabin on four long legs with a light on its roof.
fn lookout(land: &mut Land, turn: Transform) {
    let (wood, dark, red) = (painted(0.36, 0.25, 0.17), painted(0.13, 0.15, 0.17), on(coral(), Skin::Painted));
    let v = |x: f32, y: f32, z: f32| turn * Vec3::new(x, y, z);
    let solid = &mut land.things;
    let floors = 4;
    let tall = 22.0f32;
    let wide = |t: f32| 5.2 - 2.2 * t;
    let corner = |k: usize, t: f32| {
        let (x, z) = [(-1.0f32, 1.0f32), (1.0, 1.0), (1.0, -1.0), (-1.0, -1.0)][k % 4];
        v(x * wide(t), tall * t, z * wide(t))
    };
    for k in 0..4 {
        let foot = corner(k, 0.0);
        solid.tube(foot - Vec3::Y * 5.0, foot, 0.36, wood);
        for f in 0..floors {
            let (a, b) = (f as f32 / floors as f32, (f + 1) as f32 / floors as f32);
            solid.tube(corner(k, a), corner(k, b), 0.32, wood);
            solid.tube(corner(k, a), corner(k + 1, b), 0.14, wood);
            solid.tube(corner(k + 1, a), corner(k, b), 0.14, wood);
            solid.tube(corner(k, b), corner(k + 1, b), 0.18, wood);
        }
    }
    solid.cuboid(turn * Transform::from_xyz(0.0, tall + 0.2, 0.0), Vec3::new(9.4, 0.4, 9.4), dark);
    solid.cuboid(turn * Transform::from_xyz(0.0, tall + 1.0, 0.0), Vec3::new(6.4, 1.4, 6.4), red);
    solid.cuboid(turn * Transform::from_xyz(0.0, tall + 3.6, 0.0), Vec3::new(6.4, 0.5, 6.4), red);
    land.glow.cuboid(turn * Transform::from_xyz(0.0, tall + 2.5, 0.0), Vec3::new(6.0, 1.7, 6.0), LinearRgba::WHITE);
    gable(solid, turn * Transform::from_xyz(0.0, tall + 3.8, 0.0), Vec3::new(8.8, 2.6, 8.8), dark);
    solid.tube(v(0.0, tall + 6.0, 0.0), v(0.0, tall + 14.0, 0.0), 0.12, on(LinearRgba::rgb(0.36, 0.38, 0.40), Skin::Steel));
    land.glow.lathe(v(0.0, tall + 14.0, 0.0), v(0.0, tall + 14.8, 0.0), &[(0.0, 0.0), (0.5, 0.4), (1.0, 0.0)], 8, |_| LinearRgba::WHITE);
}

/// A white dome with a slit, on a round house.
fn dome(land: &mut Land, turn: Transform) {
    let v = |x: f32, y: f32, z: f32| turn * Vec3::new(x, y, z);
    let (white, dark, red) = (painted(0.93, 0.92, 0.88), painted(0.13, 0.15, 0.17), on(coral(), Skin::Painted));
    let solid = &mut land.things;
    solid.lathe(v(0.0, -7.0, 0.0), v(0.0, 1.0, 0.0), &[(0.0, 13.0), (1.0, 12.0), (1.0, 0.0)], 30, |_| stone(0.95));
    solid.lathe(v(0.0, 1.0, 0.0), v(0.0, 7.5, 0.0), &[(0.0, 9.0), (1.0, 9.0)], 30, |_| white);
    solid.lathe(v(0.0, 7.5, 0.0), v(0.0, 8.5, 0.0), &[(0.0, 9.0), (0.0, 9.5), (1.0, 9.5), (1.0, 0.0)], 30, |_| red);
    let rings: Vec<(f32, f32)> = (0..=10)
        .map(|k| {
            let a = k as f32 / 10.0 * TAU / 4.0;
            (a.sin(), 9.0 * a.cos())
        })
        .collect();
    solid.lathe(v(0.0, 8.5, 0.0), v(0.0, 17.5, 0.0), &rings, 30, |_| white);
    for k in 0..7 {
        // The slit goes from the rim to the top, on the side of the road.
        let a = (k as f32 + 0.5) / 7.0 * TAU / 4.4;
        let at = turn * Transform::from_xyz(0.0, 8.5 + a.sin() * 9.02, -a.cos() * 9.02).with_rotation(Quat::from_rotation_x(a));
        solid.cuboid(at, Vec3::new(2.6, 2.2, 0.3), dark);
    }
    for k in 0..10 {
        let a = (k as f32 + 0.5) / 10.0 * TAU;
        let at = turn * Transform::from_xyz(a.cos() * 9.0, 4.4, a.sin() * 9.0).with_rotation(Quat::from_rotation_y(-a));
        land.glow.cuboid(at, Vec3::new(0.10, 2.2, 1.3), LinearRgba::WHITE);
    }
}

/// A small house on piles in the middle of a lake, with a boat tied to it.
fn pavilion(land: &mut Land, turn: Transform) {
    let (wood, pale) = (painted(0.36, 0.25, 0.17), painted(0.88, 0.85, 0.77));
    let v = |x: f32, y: f32, z: f32| turn * Vec3::new(x, y, z);
    let solid = &mut land.things;
    for x in [-7.0f32, 0.0, 7.0] {
        for z in [-7.0f32, 0.0, 7.0] {
            solid.tube(v(x, -8.0, z), v(x, 1.4, z), 0.35, wood);
        }
    }
    solid.cuboid(turn * Transform::from_xyz(0.0, 1.6, 0.0), Vec3::new(17.0, 0.4, 17.0), wood);
    solid.cuboid(turn * Transform::from_xyz(0.0, 4.4, 0.0), Vec3::new(9.0, 5.4, 9.0), pale);
    land.glow.cuboid(turn * Transform::from_xyz(0.0, 4.6, 0.0), Vec3::new(9.1, 1.6, 6.0), LinearRgba::WHITE);
    land.glow.cuboid(turn * Transform::from_xyz(0.0, 4.6, 0.0), Vec3::new(6.0, 1.6, 9.1), LinearRgba::WHITE);
    let red = on(coral(), Skin::Painted);
    let tip = v(0.0, 13.0, 0.0);
    let eaves = [v(-7.0, 7.0, 7.0), v(7.0, 7.0, 7.0), v(7.0, 7.0, -7.0), v(-7.0, 7.0, -7.0)];
    for k in 0..4 {
        solid.triangle([eaves[k], eaves[(k + 1) % 4], tip], red);
    }
    solid.quad([eaves[3], eaves[2], eaves[1], eaves[0]], wood);
    let hull = [v(11.0, 0.9, -3.0), v(10.0, 0.9, 2.5), v(12.0, 0.9, 2.5), v(11.0, -0.4, 0.0)];
    for t in [[0, 1, 3], [1, 2, 3], [2, 0, 3], [0, 2, 1]] {
        solid.triangle(t.map(|i: usize| hull[i]), pale);
        solid.triangle([t[0], t[2], t[1]].map(|i: usize| hull[i]), pale);
    }
}
