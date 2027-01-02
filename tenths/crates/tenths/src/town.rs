//! The houses of the city, and the small parts everything people built is made of.

use std::f32::consts::{FRAC_PI_2, TAU};

use bevy::prelude::*;
use fastrand::Rng;
use tenths_sim::ground::Thing;

use crate::shape::{Shape, Skin, on, rgb};

/// One floor, as the shader of the tower fronts draws it.
const FLOOR: f32 = 3.3;
const BAY: f32 = 2.7;

pub fn paint(r: f32, g: f32, b: f32) -> LinearRgba {
    on(rgb(r, g, b), Skin::Painted)
}

pub fn stone(light: f32) -> LinearRgba {
    on(LinearRgba::rgb(light, light * 0.97, light * 0.92), Skin::Concrete)
}

pub fn steel() -> LinearRgba {
    on(LinearRgba::rgb(0.36, 0.38, 0.40), Skin::Steel)
}

pub fn dark() -> LinearRgba {
    paint(0.13, 0.14, 0.16)
}

pub fn wood(tone: f32) -> LinearRgba {
    paint(0.50 * tone, 0.36 * tone, 0.23 * tone)
}

pub fn glass() -> LinearRgba {
    on(rgb(0.17, 0.23, 0.27), Skin::Pane)
}

pub fn green(tone: f32) -> LinearRgba {
    on(LinearRgba::rgb(0.075 * tone, 0.135 * tone, 0.030 * tone), Skin::Leaf)
}

/// The same stuff in less light.
pub fn shade(color: LinearRgba, by: f32) -> LinearRgba {
    (color * by).with_alpha(color.alpha)
}

pub fn pick(dice: &mut Rng, colors: &[(f32, f32, f32)]) -> (f32, f32, f32) {
    colors[dice.usize(0..colors.len())]
}

pub const CLOTHS: [(f32, f32, f32); 6] = [(0.76, 0.22, 0.17), (0.15, 0.40, 0.40), (0.86, 0.62, 0.22), (0.20, 0.33, 0.52), (0.36, 0.45, 0.25), (0.55, 0.20, 0.28)];
pub const CARS: [(f32, f32, f32); 6] = [(0.66, 0.15, 0.12), (0.88, 0.87, 0.83), (0.16, 0.28, 0.42), (0.20, 0.21, 0.23), (0.30, 0.46, 0.38), (0.84, 0.62, 0.22)];

/// A box without its back, on a front: from and to, along it, up and out of it.
pub fn ledge(shape: &mut Shape, front: &Transform, x: (f32, f32), y: (f32, f32), z: (f32, f32), color: LinearRgba) {
    let v = |x: f32, y: f32, z: f32| *front * Vec3::new(x, y, z);
    lip(shape, front, x, y, z, color);
    shape.quad([v(x.1, y.0, z.1), v(x.1, y.0, z.0), v(x.1, y.1, z.0), v(x.1, y.1, z.1)], color);
    shape.quad([v(x.0, y.0, z.0), v(x.0, y.0, z.1), v(x.0, y.1, z.1), v(x.0, y.1, z.0)], color);
}

/// The same without its ends.
pub fn lip(shape: &mut Shape, front: &Transform, x: (f32, f32), y: (f32, f32), z: (f32, f32), color: LinearRgba) {
    let v = |x: f32, y: f32, z: f32| *front * Vec3::new(x, y, z);
    panel(shape, front, x, y, z.1, color);
    shape.quad([v(x.0, y.1, z.1), v(x.1, y.1, z.1), v(x.1, y.1, z.0), v(x.0, y.1, z.0)], color);
    shape.quad([v(x.0, y.0, z.0), v(x.1, y.0, z.0), v(x.1, y.0, z.1), v(x.0, y.0, z.1)], color);
}

/// An upright rib on a front.
fn fin(shape: &mut Shape, front: &Transform, x: f32, half: f32, y: (f32, f32), out: f32, color: LinearRgba) {
    let v = |x: f32, y: f32, z: f32| *front * Vec3::new(x, y, z);
    let (a, b) = (x - half, x + half);
    panel(shape, front, (a, b), y, out, color);
    shape.quad([v(b, y.0, out), v(b, y.0, 0.0), v(b, y.1, 0.0), v(b, y.1, out)], color);
    shape.quad([v(a, y.0, 0.0), v(a, y.0, out), v(a, y.1, out), v(a, y.1, 0.0)], color);
}

pub fn panel(shape: &mut Shape, front: &Transform, x: (f32, f32), y: (f32, f32), z: f32, color: LinearRgba) {
    let v = |x: f32, y: f32| *front * Vec3::new(x, y, z);
    shape.quad([v(x.0, y.0), v(x.1, y.0), v(x.1, y.1), v(x.0, y.1)], color);
}

/// A box that stands at that height.
pub fn slab(shape: &mut Shape, place: &Transform, (x, low, z): (f32, f32, f32), (wide, tall, deep): (f32, f32, f32), color: LinearRgba) {
    shape.cuboid(*place * Transform::from_xyz(x, low + tall / 2.0, z), Vec3::new(wide, tall, deep), color);
}

/// A box with another size at the top.
pub fn taper(shape: &mut Shape, place: &Transform, (low, high): (f32, f32), (w0, d0): (f32, f32), (w1, d1): (f32, f32), color: LinearRgba) {
    let v = |x: f32, y: f32, z: f32| *place * Vec3::new(x / 2.0, y, z / 2.0);
    let ring = |w: f32, d: f32, y: f32| [v(-w, y, d), v(w, y, d), v(w, y, -d), v(-w, y, -d)];
    let (a, b) = (ring(w0, d0, low), ring(w1, d1, high));
    shape.hexa([a[0], a[1], a[2], a[3], b[0], b[1], b[2], b[3]], color);
}

/// A thin bar.
pub fn bar(shape: &mut Shape, a: Vec3, b: Vec3, half: f32, color: LinearRgba) {
    shape.lathe(a, b, &[(0.0, half), (1.0, half)], 4, |_| color);
}

pub fn drum(shape: &mut Shape, a: Vec3, b: Vec3, radius: f32, count: usize, color: LinearRgba) {
    shape.lathe(a, b, &[(0.0, radius), (1.0, radius), (1.0, 0.0)], count, |_| color);
}

pub fn bush(shape: &mut Shape, foot: Vec3, wide: f32, tall: f32, color: LinearRgba) {
    shape.lathe(foot, foot + Vec3::Y * tall, &[(0.0, wide * 0.6), (0.4, wide), (0.8, wide * 0.65), (1.0, 0.0)], 6, |k| if k > 1 { color * 1.25 } else { color }.with_alpha(color.alpha));
}

/// A roof with its ridge along z, and the walls under both ends.
pub fn gable(shape: &mut Shape, place: &Transform, (wide, deep): (f32, f32), (eave, ridge): (f32, f32), over: f32, roof: LinearRgba, wall: LinearRgba) {
    let v = |x: f32, y: f32, z: f32| *place * Vec3::new(x, y, z);
    let low = eave - over * (ridge - eave) / (wide / 2.0);
    let long = deep / 2.0 + over;
    for s in [-1.0f32, 1.0] {
        let x = s * (wide / 2.0 + over);
        let q = [v(x, low, long), v(x, low, -long), v(0.0, ridge, -long), v(0.0, ridge, long)];
        let back = [q[3], q[2], q[1], q[0]];
        let (out, inside) = if s > 0.0 { (q, back) } else { (back, q) };
        shape.quad(out.map(|p| p + Vec3::Y * 0.14), roof);
        shape.quad(inside, shade(wall, 0.6));
        let end = [v(-wide / 2.0, eave, s * deep / 2.0), v(wide / 2.0, eave, s * deep / 2.0), v(0.0, ridge, s * deep / 2.0)];
        shape.triangle(if s > 0.0 { end } else { [end[1], end[0], end[2]] }, wall);
    }
}

/// The four fronts of a box: right in the middle at the bottom of each, looking out, and how wide it is.
fn fronts(turn: &Transform, wide: f32, deep: f32) -> [(Transform, f32); 4] {
    [(0.0, deep, wide), (1.0, wide, deep), (2.0, deep, wide), (3.0, wide, deep)]
        .map(|(k, out, long)| (*turn * Transform::from_rotation(Quat::from_rotation_y(k * FRAC_PI_2)) * Transform::from_xyz(0.0, 0.0, out / 2.0), long))
}

fn own_dice(t: &Thing, salt: u64) -> Rng {
    Rng::with_seed(t.foot.x.to_bits() ^ t.foot.z.to_bits().rotate_left(23) ^ salt.wrapping_mul(0x9e37_79b9_7f4a_7c15))
}

/// How wide and deep a house of the city is.
fn footprint(t: &Thing) -> (f32, f32) {
    let mut dice = own_dice(t, 11);
    let r = t.radius as f32;
    (r * (1.25 + dice.f32() * 0.30), r * (1.10 + dice.f32() * 0.25))
}

/// A house of the city. It looks at the road and stays inside its round post.
pub fn building(shape: &mut Shape, glow: &mut Shape, t: &Thing) {
    let mut dice = own_dice(t, 1);
    let (wide, deep) = footprint(t);
    let turn = Transform::from_translation(t.foot.as_vec3()).with_rotation(Quat::from_rotation_y(t.turn as f32));
    let tall = t.tall as f32;
    slab(shape, &turn, (0.0, -4.0, 0.0), (wide + 0.7, 4.15, deep + 0.7), stone(0.24));
    let size = (wide, deep);
    let floors = ((tall - 4.2) / FLOOR).round().clamp(2.0, 6.0) as usize;
    match (tall > 26.0, dice.usize(0..10)) {
        (true, 0..=5) => tower(shape, glow, &mut dice, &turn, size, tall),
        (true, _) | (_, 6..=7) => modern(shape, glow, &mut dice, &turn, size, tall),
        (_, 0..=2) => brick(shape, glow, &mut dice, &turn, size, floors),
        (_, 3..=5) => plaster(shape, glow, &mut dice, &turn, size, floors),
        _ => corner(shape, glow, &mut dice, &turn, size, floors),
    }
}

/// Rows of windows over the shops. The front gets frames and sills, the back only glass.
fn windows(shape: &mut Shape, fronts: &[(Transform, f32); 4], floors: usize, half: f32, trim: LinearRgba) {
    for (k, (front, long)) in fronts.iter().enumerate() {
        let count = ((long - 0.8) / BAY) as i32;
        for floor in 0..floors {
            let y = 4.2 + floor as f32 * FLOOR + 0.75;
            for i in 0..count {
                let x = (i as f32 - (count - 1) as f32 / 2.0) * long / count as f32;
                let high = (y, y + 1.85);
                if k == 2 {
                    panel(shape, front, (x - half, x + half), high, 0.02, glass());
                    continue;
                }
                panel(shape, front, (x - half - 0.13, x + half + 0.13), (high.0 - 0.1, high.1 + 0.16), 0.03, trim);
                if k > 0 {
                    panel(shape, front, (x - half, x + half), high, 0.05, glass());
                    continue;
                }
                panel(shape, front, (x - half, x - 0.05), high, 0.05, glass());
                panel(shape, front, (x + 0.05, x + half), high, 0.05, glass());
                lip(shape, front, (x - half - 0.2, x + half + 0.2), (high.0 - 0.22, high.0 - 0.08), (0.0, 0.2), trim);
            }
        }
    }
}

/// A cloth with stripes over a window or a stall. It hangs from `y` and reaches `out`.
pub fn awning(shape: &mut Shape, front: &Transform, x: (f32, f32), y: f32, out: f32, cloth: LinearRgba) {
    let v = |x: f32, y: f32, z: f32| *front * Vec3::new(x, y, z);
    let count = (((x.1 - x.0) / 0.5) as usize).clamp(3, 7);
    let white = paint(0.93, 0.90, 0.83);
    for i in 0..count {
        let at = |i: usize| x.0 + (x.1 - x.0) * i as f32 / count as f32;
        let (a, b) = (at(i), at(i + 1));
        let color = if i % 2 == 0 { cloth } else { white };
        let q = [v(a, y - 0.55, out), v(b, y - 0.55, out), v(b, y, 0.0), v(a, y, 0.0)];
        shape.quad(q, color);
        shape.quad([q[3], q[2], q[1], q[0]], shade(color, 0.7));
        panel(shape, front, (a, b), (y - 0.80, y - 0.55), out, color);
    }
}

/// The ground floor: shop windows between pillars, doors, awnings and signs.
fn shops(shape: &mut Shape, glow: &mut Shape, dice: &mut Rng, front: &Transform, long: f32, pillar: LinearRgba) {
    let bays = (long / 3.9).round().max(2.0) as usize;
    let step = long / bays as f32;
    let door = dice.usize(0..bays);
    for i in 0..bays {
        let (a, b) = (-long / 2.0 + step * i as f32 + 0.30, -long / 2.0 + step * (i + 1) as f32 - 0.30);
        let (r, g, blue) = pick(dice, &CLOTHS);
        let board = paint(r * 0.55, g * 0.55, blue * 0.55);
        panel(shape, front, (a, b), (0.1, 3.5), 0.03, board);
        if i == door {
            let m = (a + b) / 2.0;
            panel(shape, front, (m - 0.65, m + 0.65), (0.15, 2.45), 0.06, glass());
            panel(shape, front, (m - 0.03, m + 0.03), (0.15, 2.45), 0.07, board);
            panel(shape, front, (a + 0.12, m - 0.8), (0.7, 2.9), 0.06, glass());
            panel(shape, front, (m + 0.8, b - 0.12), (0.7, 2.9), 0.06, glass());
            ledge(shape, front, (m - 0.9, m + 0.9), (2.72, 2.86), (0.0, 0.9), pillar);
            lip(glow, front, (m - 0.5, m + 0.5), (2.64, 2.71), (0.2, 0.7), LinearRgba::WHITE);
            ledge(shape, front, (m - 1.0, m + 1.0), (0.0, 0.14), (0.0, 0.9), stone(0.30));
        } else {
            panel(shape, front, (a + 0.12, b - 0.12), (0.55, 2.95), 0.06, glass());
            // What stands in the window.
            for k in 0..2 {
                let (x, tone) = (a + 0.5 + (b - a - 1.2) * dice.f32(), pick(dice, &CLOTHS));
                let wide = 0.2 + dice.f32() * 0.35;
                panel(shape, front, (x, x + wide), (0.62, 0.95 + dice.f32() * 0.7), 0.07 + k as f32 * 0.01, paint(tone.0, tone.1, tone.2));
            }
        }
        if i != door && dice.f32() < 0.62 {
            awning(shape, front, (a - 0.1, b + 0.1), 3.45, 1.35, paint(r, g, blue));
        }
        ledge(shape, front, (a - 0.05, b + 0.05), (3.5, 4.02), (0.0, 0.32), board);
        // A name nobody can read.
        let m = (a + b) / 2.0;
        let pale = paint(0.93, 0.87, 0.72);
        panel(shape, front, (m - 0.75, m + 0.35), (3.68, 3.84), 0.34, pale);
        let v = |x: f32, y: f32| *front * Vec3::new(m + 0.75 + x, 3.76 + y, 0.34);
        shape.quad([v(0.0, -0.17), v(0.17, 0.0), v(0.0, 0.17), v(-0.17, 0.0)], pale);
    }
    for i in 0..=bays {
        fin(shape, front, (-long / 2.0 + step * i as f32).clamp(-long / 2.0 + 0.3, long / 2.0 - 0.3), 0.28, (0.0, 4.05), 0.36, pillar);
    }
}

/// Things that stand on a flat roof.
fn roof_things(shape: &mut Shape, dice: &mut Rng, turn: &Transform, (wide, deep): (f32, f32), high: f32, count: usize) {
    for i in 0..count.min(4) {
        let (x, z) = ((i % 2) as f32 - 0.5, (i / 2) as f32 - 0.5);
        let at = *turn * Transform::from_xyz(x * wide * 0.5, high, -z * deep * 0.5);
        match dice.usize(0..5) {
            0 => {
                // Cooling with a fan on top.
                slab(shape, &at, (0.0, 0.0, 0.0), (2.2, 1.2, 1.5), on(LinearRgba::rgb(0.42, 0.43, 0.43), Skin::Concrete));
                drum(shape, at * (Vec3::Y * 1.2), at * (Vec3::Y * 1.42), 0.55, 8, dark());
                slab(shape, &at, (1.7, 0.0, 0.3), (0.5, 0.6, 1.9), steel());
            }
            1 => {
                for (x, z) in [(-0.8, -0.8), (0.8, -0.8), (0.8, 0.8), (-0.8, 0.8)] {
                    bar(shape, at * Vec3::new(x, 0.0, z), at * Vec3::new(x, 1.8, z), 0.08, dark());
                }
                let brown = on(rgb(0.42, 0.29, 0.20), Skin::Roof);
                shape.lathe(at * (Vec3::Y * 1.7), at * (Vec3::Y * 5.2), &[(0.0, 0.0), (0.0, 1.25), (0.70, 1.25), (0.70, 1.4), (1.0, 0.0)], 9, |k| if k > 2 { on(rgb(0.30, 0.29, 0.29), Skin::Roof) } else { brown });
            }
            2 => {
                let mast = dice.f32() * 2.5 + 3.5;
                bar(shape, at * Vec3::ZERO, at * (Vec3::Y * mast), 0.05, steel());
                for k in 0..3 {
                    let y = mast - 0.3 - k as f32 * 0.45;
                    bar(shape, at * Vec3::new(-0.7, y, 0.0), at * Vec3::new(0.7, y, 0.0), 0.03, steel());
                }
            }
            3 => {
                // Somebody likes to sit up here.
                slab(shape, &at, (0.0, 0.0, 0.0), (3.2, 0.12, 2.6), wood(1.0));
                parasol(shape, &(at * Transform::from_xyz(0.0, 0.1, 0.0)), pick(dice, &CLOTHS));
                for x in [-1.3f32, 1.3] {
                    slab(shape, &at, (x, 0.1, -1.0), (0.7, 0.5, 0.5), stone(0.35));
                    bush(shape, at * Vec3::new(x, 0.5, -1.0), 0.5, 1.1, green(1.0));
                }
            }
            _ => {
                slab(shape, &at, (0.0, 0.0, 0.0), (0.9, 2.1, 0.9), on(rgb(0.46, 0.25, 0.19), Skin::Roof));
                slab(shape, &at, (0.0, 2.1, 0.0), (1.1, 0.2, 1.1), stone(0.30));
                drum(shape, at * (Vec3::Y * 2.3), at * (Vec3::Y * 2.8), 0.2, 6, paint(0.62, 0.34, 0.22));
            }
        }
    }
}

pub fn parasol(shape: &mut Shape, place: &Transform, (r, g, b): (f32, f32, f32)) {
    let v = |x: f32, y: f32, z: f32| *place * Vec3::new(x, y, z);
    bar(shape, v(0.0, 0.0, 0.0), v(0.0, 2.45, 0.0), 0.035, paint(0.90, 0.88, 0.82));
    for i in 0..8 {
        let at = |i: usize| {
            let a = i as f32 / 8.0 * TAU;
            v(a.cos() * 1.35, 2.05, -a.sin() * 1.35)
        };
        let color = if i % 2 == 0 { paint(r, g, b) } else { paint(0.92, 0.89, 0.82) };
        shape.triangle([at(i), at(i + 1), v(0.0, 2.6, 0.0)], color);
        shape.triangle([at(i + 1), at(i), v(0.0, 2.6, 0.0)], shade(color, 0.65));
    }
}

/// Bricks, pillars at the corners, a cornice and a steep roof with rooms in it.
fn brick(shape: &mut Shape, glow: &mut Shape, dice: &mut Rng, turn: &Transform, (wide, deep): (f32, f32), floors: usize) {
    let (r, g, b) = pick(dice, &[(0.52, 0.25, 0.18), (0.44, 0.22, 0.17), (0.63, 0.43, 0.29), (0.56, 0.32, 0.22)]);
    let wall = on(rgb(r, g, b), Skin::Roof);
    let trim = paint(0.82, 0.77, 0.67);
    let top = 4.2 + floors as f32 * FLOOR;
    slab(shape, turn, (0.0, 0.0, 0.0), (wide, top, deep), wall);
    let sides = fronts(turn, wide, deep);
    windows(shape, &sides, floors, 0.55, trim);
    shops(shape, glow, dice, &sides[0].0, wide, trim);
    let front = &sides[0].0;
    for x in [-wide / 2.0 + 0.35, wide / 2.0 - 0.35] {
        fin(shape, front, x, 0.33, (4.1, top), 0.18, trim);
    }
    for floor in (0..floors).step_by(2) {
        let y = 4.12 + floor as f32 * FLOOR;
        for (side, long) in sides.iter().take(2).chain([&sides[3]]) {
            lip(shape, side, (-long / 2.0, long / 2.0), (y, y + 0.2), (0.0, 0.14), trim);
        }
    }
    slab(shape, turn, (0.0, top, 0.0), (wide + 0.5, 0.35, deep + 0.5), trim);
    slab(shape, turn, (0.0, top + 0.35, 0.0), (wide + 1.0, 0.25, deep + 1.0), trim);
    let slate = on(rgb(0.25, 0.27, 0.30), Skin::Roof);
    let (low, high) = (top + 0.6, top + 4.0);
    taper(shape, turn, (low, high), (wide + 0.2, deep + 0.2), (wide - 2.6, deep - 2.6), slate);
    slab(shape, turn, (0.0, high, 0.0), (wide - 2.2, 0.2, deep - 2.2), trim);
    let count = ((wide - 2.0) / 3.4) as i32;
    for i in 0..count {
        let x = (i as f32 - (count - 1) as f32 / 2.0) * 3.4;
        let room = *turn * Transform::from_xyz(x, low + 0.45, deep / 2.0 - 0.75);
        slab(shape, &room, (0.0, 0.0, 0.0), (1.5, 1.9, 1.7), trim);
        panel(shape, &room, (-0.5, 0.5), (0.25, 1.6), 0.87, glass());
        slab(shape, &room, (0.0, 1.9, 0.0), (1.8, 0.16, 2.0), slate);
    }
    for s in [-1.0f32, 1.0] {
        slab(shape, turn, (s * (wide / 2.0 - 1.1), high - 2.4, -deep * 0.2), (0.8, 4.2, 1.5), wall);
        for z in [-0.4f32, 0.4] {
            let foot = *turn * Vec3::new(s * (wide / 2.0 - 1.1), high + 1.8, -deep * 0.2 + z);
            drum(shape, foot, foot + Vec3::Y * 0.5, 0.17, 5, paint(0.62, 0.34, 0.22));
        }
    }
}

fn balcony(shape: &mut Shape, front: &Transform, x: f32, y: f32, floor: LinearRgba) {
    let iron = dark();
    ledge(shape, front, (x - 1.05, x + 1.05), (y - 0.18, y), (0.0, 1.0), floor);
    lip(shape, front, (x - 1.05, x + 1.05), (y + 0.92, y + 0.98), (0.94, 1.0), iron);
    for i in 0..7 {
        let at = x - 1.02 + i as f32 * 0.33;
        panel(shape, front, (at, at + 0.05), (y, y + 0.92), 0.98, iron);
    }
    for s in [-1.03f32, 1.03] {
        bar(shape, *front * Vec3::new(x + s, y + 0.95, 0.0), *front * Vec3::new(x + s, y + 0.95, 0.97), 0.03, iron);
    }
}

/// Bright plaster, shutters, balconies and flowers under a roof of tiles.
fn plaster(shape: &mut Shape, glow: &mut Shape, dice: &mut Rng, turn: &Transform, (wide, deep): (f32, f32), floors: usize) {
    let (r, g, b) = pick(dice, &[(0.86, 0.67, 0.42), (0.83, 0.58, 0.48), (0.91, 0.85, 0.73), (0.66, 0.74, 0.64), (0.64, 0.74, 0.80), (0.80, 0.50, 0.36)]);
    let trim = paint(0.94, 0.92, 0.87);
    let top = 4.2 + floors as f32 * FLOOR;
    slab(shape, turn, (0.0, 0.0, 0.0), (wide, top, deep), paint(r, g, b));
    let sides = fronts(turn, wide, deep);
    windows(shape, &sides, floors, 0.50, trim);
    shops(shape, glow, dice, &sides[0].0, wide, trim);
    let front = &sides[0].0;
    let count = ((wide - 0.8) / BAY) as i32;
    let (r, g, b) = pick(dice, &[(0.22, 0.38, 0.33), (0.25, 0.36, 0.48), (0.48, 0.26, 0.18), (0.34, 0.36, 0.30)]);
    let shutter = paint(r, g, b);
    let first = dice.i32(0..2);
    for floor in 0..floors {
        let y = 4.2 + floor as f32 * FLOOR;
        for i in 0..count {
            let x = (i as f32 - (count - 1) as f32 / 2.0) * wide / count as f32;
            if i % 2 == first && floor < 4 && i > 0 && i < count - 1 {
                balcony(shape, front, x, y + 0.35, trim);
                continue;
            }
            for s in [-1.0f32, 1.0] {
                let m = x + s * 0.88;
                panel(shape, front, (m - 0.23, m + 0.23), (y + 0.72, y + 2.65), 0.07, shutter);
            }
            if dice.f32() < 0.35 {
                ledge(shape, front, (x - 0.6, x + 0.6), (y + 0.55, y + 0.80), (0.2, 0.48), wood(0.8));
                let bloom = [rgb(0.80, 0.16, 0.18), rgb(0.88, 0.52, 0.62), rgb(0.92, 0.72, 0.20)][dice.usize(0..3)];
                ledge(shape, front, (x - 0.65, x + 0.65), (y + 0.78, y + 1.05), (0.12, 0.56), on(bloom.mix(&rgb(0.25, 0.42, 0.14), 0.45), Skin::Leaf));
            }
        }
    }
    let tiles = on(rgb(0.60, 0.29, 0.20), Skin::Roof);
    slab(shape, turn, (0.0, top, 0.0), (wide + 0.6, 0.22, deep + 0.6), trim);
    let high = top + 0.2 + deep * 0.26;
    taper(shape, turn, (top + 0.2, high), (wide + 1.0, deep + 1.0), ((wide - deep * 0.7).max(1.5), 0.3), tiles);
    for s in [-1.0f32, 1.0] {
        let x = s * wide * 0.27;
        slab(shape, turn, (x, top + 0.8, -deep * 0.18), (0.8, deep * 0.26, 0.8), paint(r * 0.9, g * 0.9, b * 0.9));
        slab(shape, turn, (x, top + 0.8 + deep * 0.26, -deep * 0.18), (1.0, 0.15, 1.0), tiles);
    }
}

/// Where the lines between the windows of a tower front are, as the shader puts them.
fn lines(front: &Transform, long: f32) -> impl Iterator<Item = f32> {
    let n = front.rotation * Vec3::Z;
    let from = front.translation.z * n.x - front.translation.x * n.z;
    let first = ((from - long / 2.0) / BAY).ceil() as i32;
    let last = ((from + long / 2.0) / BAY).floor() as i32;
    (first..=last).map(move |k| from - k as f32 * BAY).filter(move |x| x.abs() < long / 2.0 - 0.15)
}

/// The heights over the foot of a house where the shader starts a new floor.
fn levels(foot: f32, low: f32, high: f32) -> impl Iterator<Item = f32> {
    let (first, last) = (((foot + low) / FLOOR).ceil() as i32, ((foot + high) / FLOOR).floor() as i32);
    (first..=last).map(move |k| k as f32 * FLOOR - foot)
}

/// Glass between upright ribs, narrower towards the top, with gardens on the steps.
fn tower(shape: &mut Shape, glow: &mut Shape, dice: &mut Rng, turn: &Transform, (wide, deep): (f32, f32), tall: f32) {
    let (r, g, b) = pick(dice, &[(0.40, 0.46, 0.50), (0.56, 0.48, 0.38), (0.76, 0.77, 0.75), (0.24, 0.28, 0.32), (0.50, 0.36, 0.29)]);
    let front = on(rgb(r, g, b), Skin::Windows);
    let rib = if r > 0.6 { paint(0.88, 0.87, 0.83) } else { on(rgb(r, g, b) * 0.8, Skin::Steel) };
    let steps: &[(f32, f32, f32)] = match dice.usize(0..3) {
        0 => &[(1.0, 0.0, 0.60), (0.80, 0.60, 1.08), (0.56, 1.08, 1.35)],
        1 => &[(1.0, 0.0, 0.30), (0.84, 0.30, 1.30)],
        _ => &[(1.0, 0.0, 0.92), (0.66, 0.92, 1.35)],
    };
    let edge = stone(0.34);
    for (k, &(size, low, high)) in steps.iter().enumerate() {
        let (w, d) = (wide * size, deep * size);
        let (low, high) = (low * tall, high * tall);
        slab(shape, turn, (0.0, low, 0.0), (w, high - low, d), front);
        if k < 2 {
            for (side, long) in &fronts(turn, w, d) {
                for x in lines(side, *long) {
                    fin(shape, side, x, 0.09, (low.max(4.3), high + 0.5), 0.34, rib);
                }
            }
        }
        slab(shape, turn, (0.0, high, 0.0), (w + 0.7, 0.55, d + 0.7), edge);
        if let Some(next) = steps.get(k + 1) {
            let (x, z) = (w * (1.0 + next.0 / size) / 4.0, d * (1.0 + next.0 / size) / 4.0);
            for i in 0..4 {
                let s = i as f32 / 3.0 * 2.0 - 1.0;
                let foot = *turn * Vec3::new(s * x, high + 0.4, z);
                bush(shape, foot, 0.8, 1.5 + dice.f32() * 1.4, green(0.8 + dice.f32() * 0.5));
            }
        }
    }
    shops(shape, glow, dice, &fronts(turn, wide, deep)[0].0, wide, edge);
    let &(size, _, high) = steps.last().unwrap();
    let (top, w, d) = (high * tall + 0.5, wide * size, deep * size);
    slab(shape, turn, (0.0, top, 0.0), (w * 0.62, 3.0, d * 0.62), dark());
    for (side, long) in &fronts(turn, w * 0.62, d * 0.62) {
        lip(glow, side, (-long / 2.0, long / 2.0), (top + 2.5, top + 2.62), (0.0, 0.08), LinearRgba::WHITE);
    }
    let mast = *turn * Vec3::new(w * 0.15, top + 3.0, 0.0);
    let long = 5.0 + dice.f32() * 7.0;
    shape.lathe(mast, mast + Vec3::Y * long, &[(0.0, 0.22), (0.5, 0.14), (1.0, 0.04)], 5, |_| paint(0.80, 0.30, 0.22));
}

/// A block with deep balconies, a stair behind a strip of glass, and shops below.
fn modern(shape: &mut Shape, glow: &mut Shape, dice: &mut Rng, turn: &Transform, (wide, deep): (f32, f32), tall: f32) {
    let (r, g, b) = pick(dice, &[(0.88, 0.86, 0.81), (0.78, 0.66, 0.50), (0.60, 0.60, 0.58), (0.72, 0.46, 0.34)]);
    let deep = deep - 1.2;
    let back = *turn * Transform::from_xyz(0.0, 0.0, -0.6);
    let turn = &back;
    slab(shape, turn, (0.0, 0.0, 0.0), (wide, tall, deep), on(rgb(r, g, b), Skin::Windows));
    let sides = fronts(turn, wide, deep);
    let front = &sides[0].0;
    let white = paint(0.90, 0.89, 0.85);
    let accent = pick(dice, &[(0.74, 0.34, 0.20), (0.20, 0.42, 0.42), (0.84, 0.62, 0.24), (0.32, 0.36, 0.42)]);
    let accent = paint(accent.0, accent.1, accent.2);
    let stair = if dice.bool() { 1.0f32 } else { -1.0 };
    let (a, b) = (-wide / 2.0 + if stair < 0.0 { 3.0 } else { 0.0 }, wide / 2.0 - if stair > 0.0 { 3.0 } else { 0.0 });
    for y in levels(turn.translation.y, 4.6, tall - 1.5) {
        ledge(shape, front, (a, b), (y - 0.12, y + 0.14), (0.0, 1.35), white);
        panel(shape, front, (a + 0.1, b - 0.1), (y + 0.14, y + 1.05), 1.30, on(rgb(0.42, 0.52, 0.54), Skin::Painted));
        lip(shape, front, (a, b), (y + 1.05, y + 1.11), (1.24, 1.36), dark());
    }
    for i in 0..=3 {
        let x = a + 0.12 + (b - a - 0.24) * i as f32 / 3.0;
        fin(shape, front, x, 0.12, (4.4, tall), 1.36, if i % 3 == 0 { white } else { accent });
    }
    let middle = stair * (wide / 2.0 - 1.5);
    ledge(shape, front, (middle - 1.5, middle + 1.5), (0.0, tall + 2.6), (0.0, 1.5), accent);
    panel(shape, front, (middle - 0.55, middle + 0.55), (3.4, tall + 1.4), 1.53, glass());
    panel(shape, front, (middle - 0.8, middle + 0.8), (0.45, 2.7), 1.53, glass());
    for k in 0..3 {
        ledge(shape, front, (middle - 1.4, middle + 1.4), (0.0, 0.45 - k as f32 * 0.15), (1.5, 1.9 + k as f32 * 0.35), stone(0.36));
    }
    ledge(shape, front, (middle - 1.3, middle + 1.3), (2.85, 3.0), (1.5, 2.5), white);
    lip(glow, front, (middle - 0.8, middle + 0.8), (2.78, 2.85), (1.7, 2.3), LinearRgba::WHITE);
    let shop = *front * Transform::from_xyz((a + b) / 2.0, 0.0, 0.0);
    shops(shape, glow, dice, &shop, b - a, white);
    slab(shape, turn, (0.0, tall, 0.0), (wide + 0.4, 0.7, deep + 0.4), white);
    roof_things(shape, dice, turn, (wide, deep), tall + 0.6, 3);
}

/// A house on a corner with a round tower and a dome.
fn corner(shape: &mut Shape, glow: &mut Shape, dice: &mut Rng, turn: &Transform, (wide, deep): (f32, f32), floors: usize) {
    let (r, g, b) = pick(dice, &[(0.87, 0.80, 0.68), (0.80, 0.64, 0.50), (0.72, 0.72, 0.68), (0.56, 0.32, 0.24)]);
    let wall = paint(r, g, b);
    let trim = paint(0.93, 0.90, 0.83);
    let copper = on(rgb(0.36, 0.55, 0.47), Skin::Roof);
    let top = 4.2 + floors as f32 * FLOOR;
    slab(shape, turn, (0.0, 0.0, 0.0), (wide, top, deep), wall);
    let sides = fronts(turn, wide, deep);
    windows(shape, &sides, floors, 0.52, trim);
    let s = if dice.bool() { 1.0f32 } else { -1.0 };
    let round = 2.3;
    let shop = sides[0].0 * Transform::from_xyz(-s * 1.4, 0.0, 0.0);
    shops(shape, glow, dice, &shop, wide - 2.8, trim);
    for (side, long) in sides.iter().take(2).chain([&sides[3]]) {
        for y in [4.1, top - 0.1] {
            lip(shape, side, (-long / 2.0, long / 2.0), (y, y + 0.25), (0.0, 0.25), trim);
        }
    }
    slab(shape, turn, (0.0, top + 0.15, 0.0), (wide + 0.8, 0.3, deep + 0.8), trim);
    taper(shape, turn, (top + 0.45, top + 2.6), (wide + 0.1, deep + 0.1), (wide - 3.0, deep - 3.0), on(rgb(0.30, 0.31, 0.33), Skin::Roof));
    let foot = Vec3::new(s * (wide / 2.0 - round * 0.75), 0.0, deep / 2.0 - round * 0.75);
    let at = |y: f32| *turn * (foot + Vec3::Y * y);
    let high = top + 2.4;
    shape.lathe(at(0.0), at(high), &[(0.0, round), (1.0, round)], 14, |_| wall);
    for y in [4.1, top, high] {
        shape.lathe(at(y), at(y + 0.35), &[(0.0, round), (0.2, round + 0.28), (0.8, round + 0.28), (1.0, round - 0.2)], 14, |_| trim);
    }
    shape.lathe(at(high + 0.3), at(high + 5.4), &[(0.0, round + 0.05), (0.25, round * 0.95), (0.50, round * 0.70), (0.68, round * 0.34), (0.76, 0.42), (0.90, 0.42), (0.92, 0.55), (1.0, 0.0)], 12, |k| if (4..6).contains(&k) { trim } else { copper });
    bar(shape, at(high + 5.3), at(high + 7.2), 0.06, on(rgb(0.85, 0.65, 0.25), Skin::Steel));
    for floor in 0..=floors {
        let y = if floor == floors { top + 0.6 } else { 4.2 + floor as f32 * FLOOR + 0.75 };
        for k in 0..3 {
            let a = s * (-0.35 + k as f32 * 0.95);
            let side = *turn * Transform::from_translation(foot) * Transform::from_rotation(Quat::from_rotation_y(a)) * Transform::from_xyz(0.0, 0.0, round - 0.03);
            let tall = if floor == floors { 1.3 } else { 1.85 };
            ledge(shape, &side, (-0.55, 0.55), (y - 0.12, y + tall + 0.12), (0.0, 0.08), trim);
            panel(shape, &side, (-0.42, 0.42), (y, y + tall), 0.10, glass());
        }
    }
    roof_things(shape, dice, turn, (wide - 3.0, deep - 3.0), top + 2.6, 2);
}
