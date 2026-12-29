//! One picture with the leaves, needles, twigs and bark of all trees, painted at the start. Grey, so each tree brings
//! its own colour.

use bevy::prelude::*;
use bevy::render::render_resource::TextureFormat;
use fastrand::Rng;

use crate::noise::{fbm, rows, smoothstep};
use crate::sky::picture;
use crate::textures::tiled;

/// Cells on each side of the picture, and how wide one is.
const CELLS: usize = 4;
const W: usize = 256;
/// Nothing is painted this close to the side of a cell, so small sizes do not mix with their neighbours.
const RIM: f32 = 7.0;
/// Smaller sizes would mix the cells.
const LEVELS: usize = 7;

#[derive(Clone, Copy, PartialEq)]
pub enum Sprig {
    Birch,
    Oak,
    Maple,
    Beech,
    Pine,
    Spruce,
    Larch,
    Willow,
    Cypress,
    Blossom,
    Bare,
    Olive,
    Snowy,
    Bush,
    PaleBark,
    Bark,
}

const ALL: [Sprig; CELLS * CELLS] = [
    Sprig::Birch,
    Sprig::Oak,
    Sprig::Maple,
    Sprig::Beech,
    Sprig::Pine,
    Sprig::Spruce,
    Sprig::Larch,
    Sprig::Willow,
    Sprig::Cypress,
    Sprig::Blossom,
    Sprig::Bare,
    Sprig::Olive,
    Sprig::Snowy,
    Sprig::Bush,
    Sprig::PaleBark,
    Sprig::Bark,
];

/// Where a spot of a cell is in the whole picture. The stem of a sprig enters at v = 1.
pub fn spot(sprig: Sprig, u: f32, v: f32) -> Vec2 {
    let cell = sprig as usize;
    let inside = |t: f32| 0.008 + t.clamp(0.0, 1.0) * 0.984;
    Vec2::new((cell % CELLS) as f32 + inside(u), (cell / CELLS) as f32 + inside(v)) / CELLS as f32
}

/// Light and cover of each pixel.
struct Cell(Vec<Vec2>);

impl Cell {
    fn dab(&mut self, at: Vec2, reach: f32, paint: impl Fn(Vec2) -> Vec2) {
        let (lo, hi) = ((at - reach).max(Vec2::splat(RIM)), (at + reach).min(Vec2::splat(W as f32 - RIM)));
        for y in lo.y as i32..hi.y as i32 {
            for x in lo.x as i32..hi.x as i32 {
                let new = paint(Vec2::new(x as f32 + 0.5, y as f32 + 0.5) - at);
                let old = &mut self.0[y as usize * W + x as usize];
                if new.y > 0.0 {
                    *old = Vec2::new(old.x + (new.x - old.x) * new.y, new.y + old.y * (1.0 - new.y));
                }
            }
        }
    }

    /// A line that gets thinner towards its end.
    fn stroke(&mut self, from: Vec2, to: Vec2, wide: f32, light: f32) {
        let way = to - from;
        let long = way.length_squared().max(0.01);
        self.dab((from + to) / 2.0, way.length() / 2.0 + wide + 1.0, |d| {
            let p = d + way / 2.0;
            let t = (p.dot(way) / long).clamp(0.0, 1.0);
            let cover = (wide * (1.0 - 0.6 * t) + 0.5 - p.distance(way * t)).clamp(0.0, 1.0);
            Vec2::new(light, cover)
        });
    }

    /// A leaf that starts at `root`. `line` is half its width along it, 0 to 1.
    fn leaf(&mut self, root: Vec2, way: Vec2, (long, wide): (f32, f32), light: f32, line: fn(f32) -> f32) {
        self.dab(root + way * long / 2.0, long / 2.0 + wide, |d| {
            let (u, v) = (d.dot(way) / long + 0.5, d.dot(way.perp()));
            if !(0.0..1.0).contains(&u) {
                return Vec2::ZERO;
            }
            let half = wide * line(u);
            let cover = (half - v.abs() + 0.5).clamp(0.0, 1.0);
            // A rib, veins that leave it, and one half that looks away from the light.
            let rib = 1.0 - smoothstep(0.5, 1.6, v.abs());
            let vein = ((u * long - v.abs() * 0.8) * 1.15).sin() * 0.05;
            Vec2::new(light * (1.0 + vein + if v > 0.0 { 0.05 } else { -0.07 }) + rib * 0.12, cover)
        });
    }

    /// Five fingers around the end of a stem.
    fn hand(&mut self, at: Vec2, way: Vec2, size: f32, light: f32) {
        self.dab(at, size, |d| {
            let (r, a) = (d.length() / size, way.angle_to(d).abs());
            let finger = |middle: f32, long: f32| long * (1.0 - (a - middle).abs() / 0.46);
            let edge = finger(0.0, 1.0).max(finger(0.90, 0.86)).max(finger(1.85, 0.60)).max(0.34);
            let rib = [0.0f32, 0.90, 1.85].into_iter().map(|m| (a - m).abs() * r * size).fold(9.0, f32::min);
            Vec2::new(light + (1.0 - smoothstep(0.4, 1.5, rib)) * 0.12, ((edge - r) * size + 0.5).clamp(0.0, 1.0))
        });
    }
}

fn oval(u: f32) -> f32 {
    (std::f32::consts::PI * u.powf(0.85)).sin().max(0.0).sqrt()
}

fn heart(u: f32) -> f32 {
    (1.0 - u).powf(0.8) * smoothstep(0.0, 0.20, u) * (1.12 + 0.12 * (u * 40.0).sin())
}

fn lobes(u: f32) -> f32 {
    (std::f32::consts::PI * u.powf(1.2)).sin().max(0.0).powf(0.6) * (0.74 + 0.28 * (u * 24.0).cos())
}

fn blade(u: f32) -> f32 {
    (std::f32::consts::PI * u.powf(0.7)).sin().max(0.0)
}

/// Twigs on both sides of a stem that goes up from the bottom, each with places for leaves: where, which way, how much
/// in front from 0 to 1.
fn twigs(cell: &mut Cell, dice: &mut Rng, count: usize, reach: f32, apart: f32, wood: f32) -> Vec<(Vec2, Vec2, f32)> {
    let size = W as f32;
    let bend = (dice.f32() - 0.5) * 0.12;
    let stem = |t: f32| Vec2::new(0.5 + bend * (t * 3.0).sin(), 0.97 - t * 0.86) * size;
    let mut places = Vec::new();
    for i in 0..10 {
        cell.stroke(stem(i as f32 / 10.0), stem((i + 1) as f32 / 10.0), 2.6 - i as f32 * 0.18, wood);
    }
    for i in 0..count {
        let t = 0.06 + i as f32 / count as f32 * 0.88;
        let side = if i % 2 == 0 { 1.0 } else { -1.0 };
        let long = reach * size * (0.55 + 0.45 * (std::f32::consts::PI * (0.18 + t * 0.72)).sin()) * (0.82 + dice.f32() * 0.3) * (1.0 - t * t * 0.45);
        let way = Vec2::from_angle(-std::f32::consts::FRAC_PI_2 + side * (1.12 - t * 0.55 + (dice.f32() - 0.5) * 0.3));
        let root = stem(t);
        cell.stroke(root, root + way * long, 1.5, wood);
        let steps = (long / apart) as usize + 1;
        for k in 0..=steps {
            let u = k as f32 / steps as f32;
            let lean = if k == steps { 0.0 } else { (if k % 2 == 0 { 0.85 } else { -0.85 }) + (dice.f32() - 0.5) * 0.6 };
            places.push((root + way * long * u, Vec2::from_angle(lean).rotate(way), dice.f32()));
        }
    }
    places.push((stem(1.0), Vec2::NEG_Y, 1.0));
    // Those in front come last.
    places.sort_by(|a, b| a.2.total_cmp(&b.2));
    places
}

fn leafy(cell: &mut Cell, dice: &mut Rng, (count, reach, apart): (usize, f32, f32), size: (f32, f32), line: fn(f32) -> f32) {
    for (at, way, front) in twigs(cell, dice, count, reach, apart, 0.24) {
        let grow = 0.78 + dice.f32() * 0.44;
        cell.leaf(at, way, (size.0 * grow, size.1 * grow), 0.40 + front * 0.36 + dice.f32() * 0.18, line);
    }
}

fn needles(cell: &mut Cell, dice: &mut Rng, (count, reach): (usize, f32), (long, wide): (f32, f32), light: (f32, f32)) {
    for (at, way, front) in twigs(cell, dice, count, reach, 4.0, 0.22) {
        for _ in 0..3 {
            let turn = Vec2::from_angle((dice.f32() - 0.5) * 1.5).rotate(way);
            cell.stroke(at, at + turn * long * (0.7 + dice.f32() * 0.5), wide, light.0 + (light.1 - light.0) * (front * 0.6 + dice.f32() * 0.4));
        }
    }
}

fn paint(sprig: Sprig) -> Cell {
    let size = W as f32;
    let mut dice = Rng::with_seed(sprig as u64 + 71);
    let ground = if sprig == Sprig::Snowy { 0.55 } else { 0.62 };
    let mut cell = Cell(vec![Vec2::new(ground, 0.0); W * W]);
    let (c, dice) = (&mut cell, &mut dice);
    match sprig {
        Sprig::Birch => leafy(c, dice, (15, 0.46, 15.0), (20.0, 9.0), heart),
        Sprig::Oak => leafy(c, dice, (11, 0.44, 21.0), (38.0, 13.0), lobes),
        Sprig::Beech => leafy(c, dice, (12, 0.46, 18.0), (29.0, 10.5), oval),
        Sprig::Bush => leafy(c, dice, (16, 0.46, 13.0), (17.0, 7.5), oval),
        Sprig::Olive => leafy(c, dice, (14, 0.45, 13.0), (24.0, 3.8), blade),
        Sprig::Maple => {
            for (at, way, front) in twigs(c, dice, 10, 0.42, 25.0, 0.24) {
                c.hand(at + way * 12.0, way, 19.0 + dice.f32() * 8.0, 0.42 + front * 0.34 + dice.f32() * 0.18);
            }
        }
        Sprig::Blossom => {
            for (at, way, front) in twigs(c, dice, 13, 0.44, 13.0, 0.13) {
                let light = 0.62 + front * 0.30;
                for k in 0..5 {
                    let petal = Vec2::from_angle(k as f32 * 1.2566 + front * 6.0);
                    c.leaf(at + way * 5.0, petal, (9.0, 4.6), light + dice.f32() * 0.1, oval);
                }
                c.dab(at + way * 5.0, 3.0, |d| Vec2::new(0.42, (2.2 - d.length()).clamp(0.0, 1.0)));
            }
        }
        Sprig::Pine => needles(c, dice, (9, 0.40), (30.0, 1.5), (0.34, 0.98)),
        Sprig::Spruce => needles(c, dice, (22, 0.47), (11.0, 1.7), (0.36, 0.98)),
        Sprig::Larch => needles(c, dice, (17, 0.46), (8.0, 1.5), (0.45, 1.0)),
        Sprig::Cypress => needles(c, dice, (24, 0.36), (12.0, 2.3), (0.34, 0.95)),
        Sprig::Snowy => {
            needles(c, dice, (22, 0.47), (11.0, 1.7), (0.10, 0.24));
            // Snow lies on the twigs in soft lumps.
            for (at, way, front) in twigs(c, dice, 18, 0.42, 9.0, 0.7) {
                if front > 0.25 {
                    let (long, wide) = (7.0 + dice.f32() * 5.0, 4.2 + dice.f32() * 2.4);
                    c.dab(at, long, |d| {
                        let far = Vec2::new(d.dot(way) / long, d.dot(way.perp()) / wide).length();
                        Vec2::new(0.86 + 0.14 * front - far * 0.10, ((1.0 - far) * 4.0).clamp(0.0, 1.0))
                    });
                }
            }
        }
        Sprig::Willow => {
            // Long strands that hang from the stem side to the tip.
            for i in 0..11 {
                let x = size * (0.10 + 0.80 * (i as f32 + dice.f32() * 0.6) / 11.0);
                let long = size * (0.62 + dice.f32() * 0.32);
                let sway = (dice.f32() - 0.5) * 26.0;
                let at = |t: f32| Vec2::new(x + sway * t * t, size * 0.97 - long * t);
                for k in 0..8 {
                    c.stroke(at(k as f32 / 8.0), at((k + 1) as f32 / 8.0), 1.2, 0.30);
                }
                for k in 0..26 {
                    let side = if k % 2 == 0 { 0.55 } else { -0.55 };
                    let light = 0.42 + dice.f32() * 0.50;
                    c.leaf(at(k as f32 / 26.0), Vec2::from_angle(-std::f32::consts::FRAC_PI_2 + side), (22.0, 3.6), light, blade);
                }
            }
        }
        Sprig::Bare => {
            for (at, way, front) in twigs(c, dice, 11, 0.46, 17.0, 0.55) {
                let long = 16.0 + dice.f32() * 18.0;
                let tip = at + way * long;
                c.stroke(at, tip, 1.1, 0.45 + front * 0.3);
                for s in [-0.5f32, 0.6] {
                    c.stroke(at + way * long * 0.5, at + way * long * 0.5 + Vec2::from_angle(s).rotate(way) * long * 0.6, 0.9, 0.5 + front * 0.3);
                }
            }
        }
        Sprig::PaleBark | Sprig::Bark => {
            for (i, px) in c.0.iter_mut().enumerate() {
                let p = Vec2::new((i % W) as f32, (i / W) as f32) / size;
                *px = Vec2::new(if sprig == Sprig::Bark { rough(p) } else { pale(p) }, 1.0);
            }
        }
    }
    cell
}

fn rough(p: Vec2) -> f32 {
    let bend = fbm(Vec3::new(p.x * 4.0, 1.0, p.y * 4.0), 3, 0) - 0.5;
    let ridge = (fbm(Vec3::new(p.x * 13.0 + bend * 2.0, 5.0, p.y * 3.0), 4, 0) - 0.5).abs() * 2.0;
    (0.30 + smoothstep(0.02, 0.35, ridge) * 0.45 + bend * 0.5).clamp(0.1, 1.0)
}

fn pale(p: Vec2) -> f32 {
    let paper = 0.84 + (fbm(Vec3::new(p.x * 5.0, 3.0, p.y * 22.0), 3, 0) - 0.5) * 0.25;
    // Short dark lines across, and a few big scars.
    let line = smoothstep(0.62, 0.70, fbm(Vec3::new(p.x * 5.0, 9.0, p.y * 46.0), 2, 0));
    let scar = smoothstep(0.63, 0.70, fbm(Vec3::new(p.x * 3.0, 17.0, p.y * 7.0), 3, 0));
    paper * (1.0 - 0.72 * line.max(scar))
}

/// The whole picture, in all sizes that keep the cells apart.
pub fn leaves() -> Image {
    let mut cells: Vec<Cell> = ALL.iter().map(|_| Cell(Vec::new())).collect();
    rows(&mut cells, 1, |i, out| out[0] = paint(ALL[i]));
    let mut size = CELLS * W;
    let mut px: Vec<Vec2> = (0..size * size)
        .map(|i| {
            let (x, y) = (i % size, i / size);
            cells[y / W * CELLS + x / W].0[y % W * W + x % W]
        })
        .collect();
    let mut bytes = Vec::with_capacity(size * size * 6);
    for level in 0..LEVELS {
        for c in &px {
            let light = (Color::linear_rgb(c.x, c.x, c.x).to_srgba().red.clamp(0.0, 1.0) * 255.0) as u8;
            // Smaller sizes lose their thin parts, so what is left counts for more.
            let cover = ((c.y * (1.0 + level as f32 * 0.22)).min(1.0) * 255.0) as u8;
            bytes.extend([light, light, light, cover]);
        }
        size /= 2;
        px = (0..size * size)
            .map(|i| {
                let (x, y) = (i % size * 2, i / size * 2);
                let wide = size * 2;
                (px[y * wide + x] + px[y * wide + x + 1] + px[(y + 1) * wide + x] + px[(y + 1) * wide + x + 1]) / 4.0
            })
            .collect();
    }
    let mut image = picture((CELLS * W, CELLS * W), 1, TextureFormat::Rgba8UnormSrgb, bytes, LEVELS as u32);
    image.sampler = tiled();
    image
}
