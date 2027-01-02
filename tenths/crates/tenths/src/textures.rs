//! Surface detail, worked out at the start: bumps, spots and roughness for asphalt, concrete, rock, grass and water.

use bevy::image::{ImageAddressMode, ImageFilterMode, ImageSampler, ImageSamplerDescriptor};
use bevy::prelude::*;
use bevy::render::render_resource::{TextureFormat, TextureViewDescriptor, TextureViewDimension};

use crate::noise::{cells, fbm, rows, smoothstep};
use crate::sky::picture;
use crate::world::done;

const SIZE: usize = 512;
const LAYERS: usize = 9;

/// One spot of a surface: its height for the bumps, how light it is and how rough, the last two around 0.5.
type Spot = (f32, f32, f32);

fn asphalt(p: Vec2) -> Spot {
    let q = Vec3::new(p.x, 0.0, p.y);
    let (near, next) = cells(q * 90.0, 90, true);
    let stone = smoothstep(0.02, 0.35, next - near);
    let (small, _) = cells(q * 170.0, 170, true);
    let base = fbm(q * 12.0, 4, 12);
    // Each stone has its own grey.
    let tint = fbm((q * 90.0 + near).floor() * 0.37, 1, 0);
    let high = stone * 0.55 + (1.0 - small.min(1.0)) * 0.25 + base * 0.3;
    (high * 0.011, 0.24 + stone * 0.22 + (tint - 0.5) * 0.35 + (base - 0.5) * 0.35, 0.62 - stone * 0.2)
}

fn concrete(p: Vec2) -> Spot {
    let q = Vec3::new(p.x, 0.0, p.y);
    let base = fbm(q * 5.0, 6, 5);
    let (hole, _) = cells(q * 70.0, 70, true);
    let pore = 1.0 - smoothstep(0.03, 0.13, hole);
    let grain = fbm(q * 60.0, 2, 60);
    (base * 0.012 + grain * 0.003 - pore * 0.003, 0.5 + (base - 0.5) * 0.7 + (grain - 0.5) * 0.18 - pore * 0.18, 0.5 + pore * 0.2)
}

fn rock(p: Vec2) -> Spot {
    let q = Vec3::new(p.x, 0.0, p.y);
    let bend = fbm(q * 4.0, 4, 4);
    // Layers that lie on top of each other, broken by cracks from top to bottom.
    let layer = fbm(Vec3::new(p.x * 3.0, 0.4, p.y * 16.0 + (bend - 0.5) * 2.0), 5, 0);
    let (near, next) = cells(Vec3::new(p.x * 7.0, 0.0, p.y * 5.0) + Vec3::splat((bend - 0.5) * 1.3), 0, true);
    let crack = 1.0 - smoothstep(0.0, 0.10, next - near);
    let seam = wrap_blend(p, layer);
    (seam * 0.10 + bend * 0.04 - crack * 0.03, 0.5 + (seam - 0.5) * 1.1 - crack * 0.25, 0.55)
}

/// Fades a pattern that does not repeat into its middle value at the edges, so tiles meet without a step.
fn wrap_blend(p: Vec2, v: f32) -> f32 {
    let edge = |t: f32| smoothstep(0.0, 0.06, t.min(1.0 - t));
    0.5 + (v - 0.5) * edge(p.x) * edge(p.y)
}

fn grass(p: Vec2) -> Spot {
    let q = Vec3::new(p.x, 0.0, p.y);
    let clump = fbm(q * 14.0, 4, 14);
    let blade = fbm(q * 80.0, 2, 80);
    (clump * 0.03 + blade * 0.02, 0.5 + (clump - 0.5) * 0.9 + (blade - 0.5) * 0.9, 0.5)
}

/// The same number between 0 and 1 for the same three whole numbers.
fn luck(x: i32, y: i32, k: i32) -> f32 {
    let mut h = (x as u32).wrapping_mul(0x9e37_79b1) ^ (y as u32).wrapping_mul(0x85eb_ca77) ^ (k as u32).wrapping_mul(0xc2b2_ae3d);
    h = (h ^ (h >> 15)).wrapping_mul(0x2c1b_3c6d);
    h = (h ^ (h >> 12)).wrapping_mul(0x297a_2d39);
    ((h ^ (h >> 15)) >> 8) as f32 / 16_777_215.0
}

/// Rock that broke into blocks: beds that lie on top of each other, each split by cracks of its own.
fn crag(p: Vec2) -> Spot {
    const BEDS: f32 = 6.0;
    let q = Vec3::new(p.x, 0.0, p.y);
    let bend = fbm(q * 3.0, 3, 3) - 0.5;
    let small = fbm(q * 24.0, 4, 24) - 0.5;
    let y = p.y * BEDS + bend * 1.5 + small * 0.16;
    let bed = y.floor();
    let row = (bed as i32).rem_euclid(BEDS as i32);
    let count = 2 + (luck(row, 0, 1) * 4.0) as i32;
    let x = (p.x + bend * 0.10 + luck(row, 0, 2)) * count as f32 + small * 0.10;
    let block = luck(row, (x.floor() as i32).rem_euclid(count), 3);
    let (fx, fy) = (x - x.floor(), y - bed);
    let edge = (fx.min(1.0 - fx) / count as f32).min(fy.min(1.0 - fy) / BEDS);
    let round = smoothstep(0.0, 0.016 + block * 0.012, edge);
    let (near, next) = cells(q * Vec3::new(9.0, 1.0, 9.0), 9, true);
    let chip = 1.0 - smoothstep(0.0, 0.07, next - near);
    let grain = fbm(q * 9.0, 5, 9) - 0.5;
    let high = round * (0.020 + block * 0.030) + grain * 0.045 + small * 0.010 - chip * 0.007 + fy * 0.012;
    (high, 0.5 + (block - 0.5) * 0.26 + grain * 0.75 + small * 0.25 - (1.0 - round) * 0.30 - chip * 0.10, 0.5 + (block - 0.5) * 0.5)
}

/// Round pebbles that lie apart: how high this spot of one is, and its luck. Zero is the earth between them.
fn pebbles(p: Vec2, count: i32, share: f32, k: i32) -> (f32, f32) {
    let q = p * count as f32;
    let base = q.floor();
    let mut best = (0.0f32, 0.0);
    for (x, y) in (-1..=1).flat_map(|x| (-1..=1).map(move |y| (x, y))) {
        let cell = (base.x as i32 + x, base.y as i32 + y);
        let l = |n: i32| luck(cell.0.rem_euclid(count), cell.1.rem_euclid(count), k + n);
        if l(0) > share {
            continue;
        }
        let d = q - Vec2::new(cell.0 as f32 + 0.2 + l(1) * 0.6, cell.1 as f32 + 0.2 + l(2) * 0.6);
        let d = Vec2::from_angle(l(3) * 6.3).rotate(d) / Vec2::new(1.0, 0.72 + l(4) * 0.2);
        let far = d.length() / (0.16 + l(5) * 0.30);
        if far < 1.0 {
            let high = (1.0 - far * far).sqrt() * (0.4 + l(5) * 0.6);
            best = if high > best.0 { (high, l(6)) } else { best };
        }
    }
    best
}

/// Packed earth with grit in it, and a few pebbles on top.
fn scree(p: Vec2) -> Spot {
    let q = Vec3::new(p.x, 0.0, p.y);
    let soft = fbm(q * 7.0, 4, 7) - 0.5;
    let grit = fbm(q * 74.0, 3, 74) - 0.5;
    let (big, who) = pebbles(p, 19, 0.20, 10);
    let (small, other) = pebbles(p, 53, 0.42, 30);
    let (stone, luck, tall) = if big > 0.0 { (big, who, 0.0085) } else { (small, other, 0.0032) };
    let on = smoothstep(0.0, 0.25, stone);
    let earth = 0.45 + soft * 0.55 + grit * 0.42;
    (soft * 0.016 + grit * 0.0045 + stone * tall, earth + (0.40 + luck * 0.36 + stone * 0.10 - earth) * on, 0.25 + on * (0.15 + luck * 0.6))
}

/// Fallen leaves that lie over each other. The last value says which colour a leaf has.
fn litter(p: Vec2) -> Spot {
    const COUNT: i32 = 17;
    let q = p * COUNT as f32;
    let base = q.floor();
    let mut top = (0.0f32, 0.26 + (fbm(Vec3::new(p.x, 0.0, p.y) * 50.0, 2, 50) - 0.5) * 0.4, 0.0);
    for pass in 0..3 {
        for y in -1..=1 {
            for x in -1..=1 {
                let cell = (base.x as i32 + x, base.y as i32 + y);
                let l = |k: i32| luck(cell.0.rem_euclid(COUNT), cell.1.rem_euclid(COUNT), 40 + pass * 9 + k);
                let level = (pass as f32 + l(0)) / 3.0;
                if level < top.0 {
                    continue;
                }
                let d = q - Vec2::new(cell.0 as f32 + l(1), cell.1 as f32 + l(2));
                let (s, c) = (l(3) * 6.3).sin_cos();
                let (u, v) = ((d.x * c + d.y * s) / (0.42 + l(4) * 0.25), (d.y * c - d.x * s) / 0.30);
                // A point at one end, round at the other, with teeth.
                let wide = (1.0 - u * u).max(0.0).sqrt() * (0.80 - 0.45 * u) * (0.88 + 0.12 * (u * 21.0).sin());
                if u.abs() < 1.0 && v.abs() < wide {
                    let rib = 1.0 - smoothstep(0.0, 0.07, v.abs());
                    let curl = v.abs() / wide.max(0.05);
                    top = (level, 0.36 + l(5) * 0.36 + curl * 0.10 - rib * 0.12, l(6));
                }
            }
        }
    }
    (top.0 * 0.016, top.1, top.2)
}

/// Wide soft patches in the light value, thin wandering lines in the roughness value.
fn patches(p: Vec2) -> Spot {
    let q = Vec3::new(p.x, 0.0, p.y);
    let bend = fbm(q * 6.0 + 9.0, 3, 6);
    let line = (fbm(q * 5.0 + Vec3::splat(bend * 0.0) + 3.0, 4, 5) - 0.5).abs() * 2.0;
    (0.0, 0.5 + (fbm(q * 4.0, 5, 4) - 0.5) * 1.7, 1.0 - smoothstep(0.0, 0.035, line))
}

/// Two more fields of patches for the same layer: as wide ones in other places, and small ones.
fn other_patches(p: Vec2) -> (f32, f32) {
    let field = |cells: f32, octaves: u32, off: f32| 0.5 + (fbm(Vec3::new(p.x, 0.0, p.y) * cells + off, octaves, cells as i32) - 0.5) * 1.7;
    (field(7.0, 4, 21.0), field(23.0, 3, 5.0))
}

fn waves() -> Vec<f32> {
    // Many small waves of every length that fits the tile, most of them with the wind.
    let mut dice = fastrand::Rng::with_seed(11);
    let mut list = Vec::new();
    for _ in 0..110 {
        let long = 2.0 + dice.f32().powi(2) * 34.0;
        let turn = (dice.f32() + dice.f32() - 1.0) * 1.5 + 0.6;
        let k = Vec2::new((turn.cos() * long).round(), (turn.sin() * long).round());
        if k != Vec2::ZERO {
            list.push((k * std::f32::consts::TAU, dice.f32() * 6.3, 0.045 / k.length().powf(1.35)));
        }
    }
    let mut high = vec![0.0; SIZE * SIZE];
    rows(&mut high, SIZE, |y, row| {
        for (x, out) in row.iter_mut().enumerate() {
            let p = Vec2::new(x as f32, y as f32) / SIZE as f32;
            // Sharp tops and wide valleys, like water has.
            *out = list.iter().map(|(k, at, size)| size * (((k.dot(p) + at).sin() * 0.5 + 0.5).powf(1.7) * 2.0 - 0.85)).sum();
        }
    });
    high
}

/// One layer in all sizes down to one pixel.
fn layer(layer: usize, kind: fn(Vec2) -> Spot) -> Vec<u8> {
    let mut bytes = Vec::new();
    let mut spots = vec![(0.0f32, 0.5f32, 0.5f32); SIZE * SIZE];
    if layer == 5 {
        let high = waves();
        let (lo, hi) = high.iter().fold((9.0f32, -9.0f32), |(a, b), h| (a.min(*h), b.max(*h)));
        for (s, h) in spots.iter_mut().zip(high) {
            *s = (h, (h - lo) / (hi - lo), 0.5);
        }
    } else {
        rows(&mut spots, SIZE, |y, row| {
            for (x, out) in row.iter_mut().enumerate() {
                *out = kind(Vec2::new(x as f32 + 0.5, y as f32 + 0.5) / SIZE as f32);
            }
        });
    }
    let high = |x: usize, y: usize| spots[y % SIZE * SIZE + x % SIZE].0;
    let mut level: Vec<Vec4> = (0..SIZE * SIZE)
        .map(|i| {
            let (x, y) = (i % SIZE, i / SIZE);
            let across = (high(x + 1, y) - high(x + SIZE - 1, y)) * SIZE as f32 / 2.0;
            let along = (high(x, y + 1) - high(x, y + SIZE - 1)) * SIZE as f32 / 2.0;
            Vec4::new(0.5 + across * 0.25, 0.5 + along * 0.25, spots[i].1, spots[i].2)
        })
        .collect();
    if layer == 4 {
        // Patches have no slope, so there is room for more of them.
        rows(&mut level, SIZE, |y, row| {
            for (x, c) in row.iter_mut().enumerate() {
                (c.x, c.y) = other_patches(Vec2::new(x as f32 + 0.5, y as f32 + 0.5) / SIZE as f32);
            }
        });
    }
    let mut size = SIZE;
    loop {
        for c in &level {
            bytes.extend((*c * 255.0 + 0.5).to_array().map(|v| v.clamp(0.0, 255.0) as u8));
        }
        if size == 1 {
            break;
        }
        level = (0..size / 2 * (size / 2))
            .map(|i| {
                let (x, y) = (i % (size / 2) * 2, i / (size / 2) * 2);
                (level[y * size + x] + level[y * size + x + 1] + level[(y + 1) * size + x] + level[(y + 1) * size + x + 1]) / 4.0
            })
            .collect();
        size /= 2;
    }
    bytes
}

/// Layers: asphalt, concrete, rock, grass, patches, waves, crags, loose stones, fallen leaves. Red and green hold the slope, blue how light the spot is,
/// alpha how rough. The patches have no slope: there red and green are two more fields of patches. Comes in all sizes down to one pixel, so nothing shimmers far away.
pub fn detail() -> Image {
    let kinds: [fn(Vec2) -> Spot; LAYERS] = [asphalt, concrete, rock, grass, patches, patches, crag, scree, litter];
    let layers = crate::threads::scope(|scope| {
        let work: Vec<_> = kinds.into_iter().enumerate().map(|(i, kind)| scope.spawn(move || layer(i, kind))).collect();
        work.into_iter().map(done).collect::<Vec<_>>()
    });
    let mut image = picture((SIZE, SIZE), LAYERS, TextureFormat::Rgba8Unorm, layers.concat(), SIZE.ilog2() + 1);
    image.sampler = tiled();
    image.texture_view_descriptor = Some(TextureViewDescriptor {
        dimension: Some(TextureViewDimension::D2Array),
        ..default()
    });
    image
}

pub fn tiled() -> ImageSampler {
    ImageSampler::Descriptor(ImageSamplerDescriptor {
        address_mode_u: ImageAddressMode::Repeat,
        address_mode_v: ImageAddressMode::Repeat,
        mag_filter: ImageFilterMode::Linear,
        min_filter: ImageFilterMode::Linear,
        mipmap_filter: ImageFilterMode::Linear,
        anisotropy_clamp: 8,
        ..default()
    })
}

/// The same for soft patches: a flat view costs one look and not eight.
pub fn soft() -> ImageSampler {
    ImageSampler::Descriptor(ImageSamplerDescriptor {
        address_mode_u: ImageAddressMode::Repeat,
        address_mode_v: ImageAddressMode::Repeat,
        mag_filter: ImageFilterMode::Linear,
        min_filter: ImageFilterMode::Linear,
        mipmap_filter: ImageFilterMode::Linear,
        ..default()
    })
}

/// A twig full of round leaves, grey, so each tree brings its own colour.
pub fn twig() -> Image {
    const W: usize = 256;
    let mut dice = fastrand::Rng::with_seed(9);
    let mut px = vec![Vec4::new(0.45, 0.45, 0.45, 0.0); W * W];
    for i in 0..210 {
        // Those in front come last and are lighter.
        let front = i as f32 / 210.0;
        let from = Vec2::from_angle(dice.f32() * std::f32::consts::TAU) * dice.f32().sqrt() * 0.40;
        let at = (from + 0.5) * W as f32;
        let turn = Vec2::from_angle(dice.f32() * std::f32::consts::TAU);
        let (long, wide) = (11.0 + dice.f32() * 7.0, 6.5 + dice.f32() * 4.0);
        let light = 0.40 + front * 0.42 + dice.f32() * 0.25;
        for y in (at.y - long) as i32..=(at.y + long) as i32 {
            for x in (at.x - long) as i32..=(at.x + long) as i32 {
                if x < 0 || y < 0 || x >= W as i32 || y >= W as i32 {
                    continue;
                }
                let d = turn.rotate(Vec2::new(x as f32 + 0.5, y as f32 + 0.5) - at);
                let edge = (d / Vec2::new(long, wide * (1.0 - 0.35 * d.x / long))).length();
                let a = ((1.0 - edge) * 6.0).clamp(0.0, 1.0);
                // A rib down the middle.
                let shade = light * (0.88 + 0.16 * (d.y.abs() / 2.0).min(1.0));
                let spot = &mut px[y as usize * W + x as usize];
                *spot = Vec4::new(shade, shade, shade, 1.0) * a + *spot * (1.0 - a);
            }
        }
    }
    cutout(px)
}

/// A picture with holes, in all sizes down to one pixel.
fn cutout(mut px: Vec<Vec4>) -> Image {
    const W: usize = 256;
    let mut bytes = Vec::new();
    let mut size = W;
    let mut levels = 0;
    loop {
        for c in &px {
            let s = Color::linear_rgb(c.x, c.y, c.z).to_srgba();
            // Smaller sizes lose their thin needles, so what is left counts for more.
            let a = (c.w * (1.0 + levels as f32 * 0.22)).min(1.0);
            bytes.extend([s.red, s.green, s.blue, a].map(|v| (v.clamp(0.0, 1.0) * 255.0) as u8));
        }
        levels += 1;
        if size == 1 {
            break;
        }
        px = (0..size / 2 * (size / 2))
            .map(|i| {
                let (x, y) = (i % (size / 2) * 2, i / (size / 2) * 2);
                (px[y * size + x] + px[y * size + x + 1] + px[(y + 1) * size + x] + px[(y + 1) * size + x + 1]) / 4.0
            })
            .collect();
        size /= 2;
    }
    let mut image = picture((W, W), 1, TextureFormat::Rgba8UnormSrgb, bytes, levels);
    image.sampler = tiled();
    image
}

/// A round puff of smoke: red is its light from the side, green from above, alpha how thick it is. Four different ones
/// side by side.
pub fn puffs() -> Image {
    const W: usize = 128;
    let mut data = vec![[0u8; 4]; W * 4 * W];
    rows(&mut data, W * 4, |y, row| {
        for (i, out) in row.iter_mut().enumerate() {
            let (kind, x) = (i / W, i % W);
            let p = Vec2::new(x as f32 + 0.5, y as f32 + 0.5) / W as f32 * 2.0 - 1.0;
            let thick = |p: Vec2| {
                let q = Vec3::new(p.x * 1.6, kind as f32 * 7.7, p.y * 1.6);
                let bend = fbm(q * 1.3, 3, 0) - 0.5;
                let n = fbm(q * 1.7 + bend * 1.6, 4, 0);
                let round = 1.0 - p.length();
                (round * 1.25 + (n - 0.5) * 0.90 - 0.04).clamp(0.0, 1.0) * smoothstep(0.0, 0.45, round)
            };
            let here = thick(p);
            let lean = |d: Vec2| (0.5 + (here - thick(p + d * 0.16)) * 0.65 + p.dot(-d) * -0.22).clamp(0.0, 1.0);
            *out = [lean(Vec2::X), lean(Vec2::NEG_Y), 0.0, smoothstep(0.0, 0.95, here)].map(|v| (v * 255.0) as u8);
        }
    });
    let mut image = picture((W * 4, W), 1, TextureFormat::Rgba8Unorm, data.into_flattened(), 1);
    image.sampler = ImageSampler::linear();
    image
}
