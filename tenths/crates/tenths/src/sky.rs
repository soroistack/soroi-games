//! The time of day. Sunlight scatters through the air the way it does outside, clouds are marched through, and the
//! result lights everything: the sky you see, the reflections in paint and water, and the colour of the sun.

use std::f32::consts::{PI, TAU};
use std::path::Path;

use bevy::asset::{RenderAssetUsages, uuid_handle};
use bevy::image::{ImageAddressMode, ImageFilterMode, ImageSampler, ImageSamplerDescriptor};
use bevy::math::Vec3Swizzles;
use bevy::prelude::*;
use bevy::render::render_resource::{
    AsBindGroup, Extent3d, TextureDimension, TextureFormat, TextureViewDescriptor, TextureViewDimension,
};
use bevy::shader::ShaderRef;

use crate::noise::{cells, fbm, fbm2, rows, smoothstep};

/// What a camera at EV 10.9 divides light by.
pub const EXPOSURE: f32 = 2293.0;

const SKY_SHADER: Handle<Shader> = uuid_handle!("6c0f3c7e-51f0-4b0e-9f0a-2d8a5d1f7b11");
pub const AIR: &str = include_str!("air.wesl.txt");

pub struct Mood {
    pub name: &'static str,
    /// Where the sun stands: turn and height in degrees.
    sun_at: (f32, f32),
    /// 1 is clean mountain air.
    dust: f32,
    /// Share of the sky under low clouds.
    cover: f32,
    /// High thin streaks.
    veil: f32,
    /// How bright the picture is.
    bright: f32,
    sun_gain: f32,
    /// How far you see, as the haze per metre.
    pub haze: f32,
    /// 0 dry road, 1 puddles.
    pub wet: f32,
    /// How bright lamps look: day 1, night many times that.
    pub lamps: f32,
    /// How the eye gets used to warm light: the picture turns bluer by this.
    pub cool: f32,
    pub deep: LinearRgba,
    pub shallow: LinearRgba,
}

pub const MOODS: [Mood; 5] = [
    // Hard noon.
    Mood {
        name: "noon",
        sun_at: (-24.0, 50.0),
        dust: 1.0,
        cover: 0.40,
        veil: 0.35,
        bright: 0.50,
        sun_gain: 1.0,
        haze: 0.00042,
        wet: 0.0,
        lamps: 1.5,
        cool: 0.0,
        deep: LinearRgba::new(0.002, 0.050, 0.085, 1.0),
        shallow: LinearRgba::new(0.02, 0.33, 0.34, 1.0),
    },
    // Clear morning.
    Mood {
        name: "morning",
        sun_at: (38.0, 27.0),
        dust: 1.4,
        cover: 0.46,
        veil: 0.45,
        bright: 0.52,
        sun_gain: 1.1,
        haze: 0.00055,
        wet: 0.12,
        lamps: 1.5,
        cool: 0.0,
        deep: LinearRgba::new(0.004, 0.050, 0.075, 1.0),
        shallow: LinearRgba::new(0.03, 0.27, 0.28, 1.0),
    },
    // Low sun, long shadows.
    Mood {
        name: "gold",
        sun_at: (-46.0, 11.0),
        dust: 2.4,
        cover: 0.44,
        veil: 0.75,
        bright: 0.46,
        sun_gain: 1.7,
        haze: 0.00065,
        wet: 0.0,
        lamps: 3.0,
        cool: 0.014,
        deep: LinearRgba::new(0.010, 0.035, 0.055, 1.0),
        shallow: LinearRgba::new(0.05, 0.17, 0.18, 1.0),
    },
    // Just after rain.
    Mood {
        name: "rain",
        sun_at: (118.0, 31.0),
        dust: 3.2,
        cover: 0.90,
        veil: 0.6,
        bright: 0.42,
        sun_gain: 1.1,
        haze: 0.00095,
        wet: 1.0,
        lamps: 4.0,
        cool: 0.0,
        deep: LinearRgba::new(0.012, 0.040, 0.048, 1.0),
        shallow: LinearRgba::new(0.05, 0.16, 0.16, 1.0),
    },
    // Northern summer night: the sun only just under way.
    Mood {
        name: "dusk",
        sun_at: (17.0, 4.2),
        dust: 1.7,
        cover: 0.38,
        veil: 0.9,
        bright: 0.34,
        sun_gain: 2.2,
        haze: 0.0006,
        wet: 0.55,
        lamps: 7.0,
        cool: 0.030,
        deep: LinearRgba::new(0.012, 0.022, 0.050, 1.0),
        shallow: LinearRgba::new(0.05, 0.09, 0.14, 1.0),
    },
];

impl Mood {
    pub fn sun_dir(&self) -> Vec3 {
        let (turn, high) = (self.sun_at.0.to_radians(), self.sun_at.1.to_radians());
        Vec3::new(turn.sin() * high.cos(), high.sin(), -turn.cos() * high.cos())
    }
}

const GROUND: f32 = 6_360_000.0;
const TOP: f32 = 6_440_000.0;

/// What one metre of air does at a height: scatters by its molecules, scatters by dust, and takes away.
fn air_at(high: f32, dust: f32) -> (Vec3, f32, Vec3) {
    let thin = (-high / 8000.0).exp();
    let dusty = (-high / 1200.0).exp() * dust * 4.0e-6;
    let blue = Vec3::new(5.8e-6, 13.5e-6, 33.1e-6) * thin;
    let ozone = Vec3::new(0.65e-6, 1.88e-6, 0.085e-6) * (1.0 - (high - 25_000.0).abs() / 15_000.0).max(0.0);
    (blue, dusty, blue + Vec3::splat(dusty * 1.1) + ozone)
}

/// How far a ray goes until it leaves the air, or None when it hits the ground.
fn way_out(from: Vec3, dir: Vec3, radius: f32) -> f32 {
    let b = from.dot(dir);
    let c = from.length_squared() - radius * radius;
    -b + (b * b - c).max(0.0).sqrt()
}

fn sun_left(from: Vec3, sun: Vec3, dust: f32) -> Vec3 {
    let far = way_out(from, sun, TOP);
    let steps = 12;
    let mut thick = Vec3::ZERO;
    let mut last = 0.0;
    for i in 1..=steps {
        let t = far * (i as f32 / steps as f32).powi(2);
        let p = from + sun * (last + t) / 2.0;
        thick += air_at((p.length() - GROUND).max(0.0), dust).2 * (t - last);
        last = t;
    }
    (-thick).exp()
}

fn haze_lobe(cos: f32, g: f32) -> f32 {
    (1.0 - g * g) / (4.0 * PI * (1.0 + g * g - 2.0 * g * cos).powf(1.5))
}

/// Light from the sky in one direction, for a sun of strength 1.
fn scattered(dir: Vec3, sun: Vec3, dust: f32) -> Vec3 {
    let from = Vec3::Y * (GROUND + 30.0);
    let dir = Vec3::new(dir.x, dir.y.max(0.002), dir.z).normalize();
    let far = way_out(from, dir, TOP);
    let cos = dir.dot(sun);
    let clean = 3.0 / (16.0 * PI) * (1.0 + cos * cos);
    let dusty = haze_lobe(cos, 0.78) * 0.85 + haze_lobe(cos, -0.2) * 0.15;
    let steps = 40;
    let (mut sum, mut thick, mut last) = (Vec3::ZERO, Vec3::ZERO, 0.0);
    for i in 1..=steps {
        let t = far * (i as f32 / steps as f32).powi(2);
        let step = t - last;
        let p = from + dir * (last + t) / 2.0;
        last = t;
        let (blue, dust_here, gone) = air_at((p.length() - GROUND).max(0.0), dust);
        thick += gone * step;
        let left = (-(thick - gone * step * 0.5)).exp();
        let lit = sun_left(p, sun, dust);
        // Light that has bounced more than once, from everywhere and a little bluer.
        let again = lit.powf(0.55) * 0.045;
        sum += left * step * (lit * (blue * clean + dust_here * dusty) + again * (blue + dust_here));
    }
    sum
}

const SKY_SIZE: (usize, usize) = (256, 128);
const CLOUD_SIZE: (usize, usize) = (3072, 640);

/// The finished sky of a mood, ready for the graphics card.
pub struct Sky {
    pub sun: LinearRgba,
    /// Light per square metre for the directional light.
    pub lux: f32,
    pub air: Image,
    pub clouds: Image,
    pub diffuse: Image,
    pub shiny: Image,
}

struct Dome {
    air: Vec<Vec3>,
    clouds: Vec<Vec4>,
    /// A smaller cloud picture, for light that is spread out anyway.
    small: Vec<Vec4>,
    sun: Vec3,
}

fn dir_of(u: f32, high: f32) -> Vec3 {
    let (turn, high) = (u * TAU, high * PI / 2.0);
    Vec3::new(turn.sin() * high.cos(), high.sin(), -turn.cos() * high.cos())
}

fn tap<T: Copy + std::ops::Mul<f32, Output = T> + std::ops::Add<Output = T>>(
    data: &[T],
    (w, h): (usize, usize),
    u: f32,
    v: f32,
) -> T {
    let (x, y) = (u.rem_euclid(1.0) * w as f32 - 0.5, (v * h as f32 - 0.5).clamp(0.0, h as f32 - 1.0));
    let (fx, fy) = (x - x.floor(), y - y.floor());
    let x = x.floor().rem_euclid(w as f32) as usize % w;
    let (y, x1) = (y as usize, (x + 1) % w);
    let y1 = (y + 1).min(h - 1);
    (data[y * w + x] * (1.0 - fx) + data[y * w + x1] * fx) * (1.0 - fy)
        + (data[y1 * w + x] * (1.0 - fx) + data[y1 * w + x1] * fx) * fy
}

const SMALL: (usize, usize) = (384, 80);

impl Dome {
    fn air(&self, dir: Vec3) -> Vec3 {
        let high = dir.y.clamp(-1.0, 1.0).asin() / (PI / 2.0);
        tap(&self.air, SKY_SIZE, dir.x.atan2(-dir.z) / TAU, 0.5 - 0.5 * high.signum() * high.abs().sqrt())
    }

    fn seen(&self, dir: Vec3) -> Vec3 {
        let high = dir.y.clamp(0.0, 1.0).asin() / (PI / 2.0);
        let c = tap(&self.small, SMALL, dir.x.atan2(-dir.z) / TAU, 1.0 - high.sqrt());
        self.air(dir) * (1.0 - c.w) + c.truncate()
    }
}

/// The sky, scaled so its horizon has the brightness the mood wants. Also returns the sunlight in the same scale.
fn dome_air(mood: &Mood) -> (Vec<Vec3>, Vec3) {
    let sun = mood.sun_dir();
    let (w, h) = SKY_SIZE;
    let mut air = vec![Vec3::ZERO; w * h];
    rows(&mut air, w, |y, row| {
        let v = 1.0 - (y as f32 + 0.5) / h as f32 * 2.0;
        let high = v.signum() * v * v;
        for (x, out) in row.iter_mut().enumerate() {
            *out = scattered(dir_of((x as f32 + 0.5) / w as f32, high.max(0.0)), sun, mood.dust);
        }
    });
    let count = (w * h / 2) as f32;
    let mean = air[..w * h / 2].iter().map(|c| c.dot(Vec3::new(0.2, 0.7, 0.1))).sum::<f32>() / count;
    let scale = mood.bright * 0.62 / mean;
    for c in &mut air {
        *c *= scale;
        // Near the sun it would burn out; the disc itself is drawn apart.
        *c = *c / (1.0 + c.max_element() * 0.10);
    }
    let light = sun_left(Vec3::Y * (GROUND + 30.0), sun, mood.dust) * scale * mood.sun_gain;
    (air, light)
}

const LOW: f32 = 1100.0;
const HIGH: f32 = 2300.0;

/// Random numbers worked out once. Marching looks them up a billion times.
struct Lumps {
    weather: Vec<f32>,
    base: Vec<f32>,
    fine: Vec<f32>,
}

const WIDE: usize = 512;
const BLOCK: usize = 96;

impl Lumps {
    fn new() -> Lumps {
        let mut weather = vec![0.0; WIDE * WIDE];
        rows(&mut weather, WIDE, |y, row| {
            for (x, out) in row.iter_mut().enumerate() {
                *out = fbm(Vec3::new(x as f32, 5.9, y as f32) / WIDE as f32 * 12.0, 4, 12);
            }
        });
        let volume = |cell: i32, soft: f32| {
            let mut out = vec![0.0; BLOCK * BLOCK * BLOCK];
            rows(&mut out, BLOCK * BLOCK, |z, slab| {
                for (i, out) in slab.iter_mut().enumerate() {
                    let p = Vec3::new((i % BLOCK) as f32, (i / BLOCK) as f32, z as f32) / BLOCK as f32;
                    let p = p * cell as f32;
                    let round = 1.0 - cells(p, cell, false).0.min(1.0);
                    let small = 1.0 - cells(p * 2.0, cell * 2, false).0.min(1.0);
                    *out = fbm(p, 3, cell) * soft + (round * 0.65 + small * 0.35) * (1.0 - soft);
                }
            });
            out
        };
        Lumps { weather, base: volume(6, 0.45), fine: volume(8, 0.5) }
    }

    fn weather(&self, x: f32, z: f32) -> f32 {
        let (x, z) = (x * WIDE as f32, z * WIDE as f32);
        let (fx, fz) = (x - x.floor(), z - z.floor());
        let at = |x: f32, z: f32| {
            let wrap = |v: f32| (v as i64).rem_euclid(WIDE as i64) as usize;
            self.weather[wrap(z) * WIDE + wrap(x)]
        };
        let (x, z) = (x.floor(), z.floor());
        let near = at(x, z) + (at(x + 1.0, z) - at(x, z)) * fx;
        let far = at(x, z + 1.0) + (at(x + 1.0, z + 1.0) - at(x, z + 1.0)) * fx;
        near + (far - near) * fz
    }
}

fn lump(volume: &[f32], p: Vec3) -> f32 {
    let p = p * BLOCK as f32;
    let base = p.floor();
    let f = p - base;
    let wrap = |v: f32| (v as i64).rem_euclid(BLOCK as i64) as usize;
    let (x, y, z) = (wrap(base.x), wrap(base.y), wrap(base.z));
    let next = |v: usize| if v + 1 == BLOCK { 0 } else { v + 1 };
    let (x1, y1, z1) = (next(x), next(y), next(z));
    let at = |x: usize, y: usize, z: usize| volume[(z * BLOCK + y) * BLOCK + x];
    let line = |y: usize, z: usize| at(x, y, z) + (at(x1, y, z) - at(x, y, z)) * f.x;
    let sheet = |z: usize| line(y, z) + (line(y1, z) - line(y, z)) * f.y;
    sheet(z) + (sheet(z1) - sheet(z)) * f.z
}

fn thickness(lumps: &Lumps, p: Vec3, up: f32, cover: f32, fine: bool) -> f32 {
    if !(0.0..1.0).contains(&up) {
        return 0.0;
    }
    let weather = lumps.weather(p.x / 62_000.0 + cover * 9.0, p.z / 62_000.0);
    let edge = 0.62 - cover * 0.36;
    let here = smoothstep(edge, edge + 0.22, weather);
    if here <= 0.0 {
        return 0.0;
    }
    // Flat below, round above, and taller where there is more of it.
    let tall = 0.25 + 0.75 * here;
    let shape = smoothstep(0.0, 0.10, up) * (1.0 - smoothstep(tall * 0.45, tall, up));
    if shape <= 0.0 {
        return 0.0;
    }
    let base = lump(&lumps.base, p / 6300.0);
    let mut d = base * shape * (0.45 + here * 0.8) - 0.30;
    if d > 0.0 && fine {
        let curl = lump(&lumps.fine, p / 1900.0) * 0.62 + lump(&lumps.fine, p.zxy() / 640.0) * 0.38;
        d -= (1.0 - curl) * 0.33 * (1.0 - (d * 2.0).min(0.7));
    }
    d.max(0.0) * 3.0
}

/// One look into the clouds: their light, and how much they cover.
fn clouds_in(lumps: &Lumps, dir: Vec3, mood: &Mood, sun: Vec3, light: Vec3, dome: &Dome, dice: f32) -> Vec4 {
    let shell = |h: f32| {
        let s = GROUND * dir.y;
        (s * s + 2.0 * GROUND * h).sqrt() - s
    };
    let (near, far) = (shell(LOW), shell(HIGH));
    let cos = dir.dot(sun);
    let lobe = haze_lobe(cos, 0.72) * 0.65 + haze_lobe(cos, -0.15) * 0.35;
    let (top, side) = (dome.air(Vec3::Y), dome.air(Vec3::new(-dir.x, 0.25, -dir.z).normalize()));
    let mut sum = Vec3::ZERO;
    let mut left = 1.0f32;
    let mut depth = 0.0;
    if near < 60_000.0 {
        let steps = 96;
        let step = ((far - near) / steps as f32).min(120.0);
        let mut t = near + step * dice;
        while t < far && left > 0.01 {
            let p = dir * t;
            let high = (p + Vec3::Y * GROUND).length() - GROUND;
            let up = (high - LOW) / (HIGH - LOW);
            let d = thickness(lumps, p, up, mood.cover, true);
            if d > 0.001 {
                let mut shade = 0.0;
                for (i, len) in [40.0, 90.0, 180.0, 340.0, 620.0].into_iter().enumerate() {
                    let q = p + sun * len;
                    let up = ((q + Vec3::Y * GROUND).length() - GROUND - LOW) / (HIGH - LOW);
                    shade += thickness(lumps, q, up, mood.cover, i < 2) * len * 0.75;
                }
                let through = |k: f32| (-shade * 0.011 * k).exp();
                // Three rounds of light: straight through, and scattered inside once and twice.
                let lit = through(1.0) * lobe + through(0.35) * lobe.mul_add(0.35, 0.028) + through(0.1) * 0.022;
                let powder = 1.0 - 0.55 * (-d * 7.0).exp();
                let sky = top * (0.35 + 0.65 * up) + side * 0.35 + light * 0.012;
                let glow = light * lit * powder * 3.3 + sky * 0.42;
                let gone = (-d * step * 0.013).exp();
                sum += glow * left * (1.0 - gone);
                depth += t * left * (1.0 - gone);
                left *= gone;
            }
            t += step * if d > 0.0 { 0.5 } else { 1.0 };
        }
    }
    let mut cover = 1.0 - left;
    if cover > 0.001 {
        // Far clouds sink into the haze.
        let clear = (-(depth / cover / 26_000.0).powf(1.3)).exp();
        sum *= clear;
        cover *= clear;
    }
    // The high streaks lie behind the low clouds.
    if mood.veil > 0.0 {
        let t = shell(8200.0);
        let p = dir * t / 1000.0;
        let lean = Vec2::new(p.x * 0.9 + p.z * 0.42, p.z * 0.9 - p.x * 0.42);
        let lean = lean + mood.cover * 300.0;
        let bend = fbm2(lean * 0.05, 3) * 2.6;
        let thread = fbm2(Vec2::new(lean.x * 0.05 + bend, lean.y * 0.42 + bend), 5);
        let patch = smoothstep(0.42, 0.68, fbm2(lean * 0.028 + 3.0, 3));
        let ripple = 0.75 + 0.25 * smoothstep(0.35, 0.65, fbm2(lean * 1.1, 3));
        let a = smoothstep(0.40, 0.78, thread) * patch * ripple * mood.veil * (-(t / 70_000.0)).exp();
        let glow = light * (haze_lobe(cos, 0.6) * 1.6 + 0.05) + top * 0.55 + side * 0.2;
        sum += glow * a * (1.0 - cover);
        cover += a * (1.0 - cover);
    }
    sum.extend(cover)
}

fn march(lumps: &Lumps, mood: &Mood, air: Vec<Vec3>, light: Vec3) -> Vec<Vec4> {
    let dome = Dome { air, clouds: Vec::new(), small: Vec::new(), sun: light };
    let sun = mood.sun_dir();
    let (w, h) = CLOUD_SIZE;
    let mut out = vec![Vec4::ZERO; w * h];
    rows(&mut out, w, |y, row| {
        let mut dice = fastrand::Rng::with_seed(y as u64);
        let v = 1.0 - (y as f32 + 0.5) / h as f32;
        for (x, out) in row.iter_mut().enumerate() {
            let dir = dir_of((x as f32 + 0.5) / w as f32, v * v);
            // Two looks per spot, each starting somewhere else, instead of visible slices.
            for _ in 0..2 {
                *out += clouds_in(lumps, dir, mood, sun, light, &dome, dice.f32()) / 2.0;
            }
        }
    });
    out
}

/// Marches the clouds of every mood and writes them as pictures into the assets folder.
pub fn bake(folder: &Path) {
    let lumps = Lumps::new();
    for mood in &MOODS {
        let start = std::time::Instant::now();
        let (air, light) = dome_air(mood);
        let clouds = march(&lumps, mood, air, light);
        let mut image = clouds_image(&clouds, false);
        image.texture_descriptor.format = TextureFormat::Rgba8UnormSrgb;
        let path = folder.join(format!("clouds-{}.png", mood.name));
        image.try_into_dynamic().expect("a plain picture").save(&path).expect("can write the picture");
        println!("{} in {:.1} s", path.display(), start.elapsed().as_secs_f32());
    }
}

const CLOUDS: [&[u8]; 5] = [
    include_bytes!("../assets/clouds-noon.png"),
    include_bytes!("../assets/clouds-morning.png"),
    include_bytes!("../assets/clouds-gold.png"),
    include_bytes!("../assets/clouds-rain.png"),
    include_bytes!("../assets/clouds-dusk.png"),
];

pub fn wrap_around() -> ImageSampler {
    ImageSampler::Descriptor(ImageSamplerDescriptor {
        address_mode_u: ImageAddressMode::Repeat,
        address_mode_v: ImageAddressMode::ClampToEdge,
        mag_filter: ImageFilterMode::Linear,
        min_filter: ImageFilterMode::Linear,
        mipmap_filter: ImageFilterMode::Linear,
        ..default()
    })
}

pub fn picture(size: (usize, usize), layers: usize, format: TextureFormat, data: Vec<u8>, levels: u32) -> Image {
    let mut image = Image::new_uninit(
        Extent3d {
            width: size.0 as u32,
            height: size.1 as u32,
            depth_or_array_layers: layers as u32,
        },
        TextureDimension::D2,
        format,
        RenderAssetUsages::RENDER_WORLD,
    );
    image.data = Some(data);
    image.texture_descriptor.mip_level_count = levels;
    image
}

fn halve(data: &[Vec4], w: usize, h: usize) -> Vec<Vec4> {
    (0..w / 2 * (h / 2))
        .map(|i| {
            let (x, y) = (i % (w / 2) * 2, i / (w / 2) * 2);
            (data[y * w + x] + data[y * w + x + 1] + data[(y + 1) * w + x] + data[(y + 1) * w + x + 1]) / 4.0
        })
        .collect()
}

fn clouds_image(clouds: &[Vec4], small_too: bool) -> Image {
    let (mut w, mut h) = CLOUD_SIZE;
    let mut level = clouds.to_vec();
    let mut data = Vec::new();
    let mut levels = 0;
    loop {
        for c in &level {
            let light = (c.truncate() / 3.0).clamp(Vec3::ZERO, Vec3::ONE).map(f32::sqrt) * 255.0;
            data.extend([light.x as u8, light.y as u8, light.z as u8, (c.w * 255.0) as u8]);
        }
        levels += 1;
        if !small_too || levels == 7 {
            break;
        }
        level = halve(&level, w, h);
        (w, h) = (w / 2, h / 2);
    }
    let mut image = picture(CLOUD_SIZE, 1, TextureFormat::Rgba8Unorm, data, levels);
    image.sampler = wrap_around();
    image
}

fn half(v: f32) -> [u8; 2] {
    // Only for plain positive numbers, which light always is.
    let bits = v.clamp(6.2e-5, 65_000.0).to_bits();
    ((((bits >> 23) - 112) << 10 | (bits >> 13 & 0x3ff)) as u16).to_le_bytes()
}

fn halves(c: Vec3, out: &mut Vec<u8>) {
    for v in [c.x, c.y, c.z, 1.0] {
        out.extend(half(v));
    }
}

impl Sky {
    /// Takes a moment, so it runs on a thread of its own.
    pub fn new(index: usize) -> Sky {
        let mood = &MOODS[index];
        let (air, light) = dome_air(mood);
        let png = image_from_png(CLOUDS[index]);
        let clouds: Vec<Vec4> = png
            .chunks_exact(4)
            .map(|c| {
                let v = Vec3::new(c[0] as f32, c[1] as f32, c[2] as f32) / 255.0;
                (v * v * 3.0).extend(c[3] as f32 / 255.0)
            })
            .collect();
        let mut small = clouds.clone();
        let (mut w, mut h) = CLOUD_SIZE;
        while w > SMALL.0 {
            small = halve(&small, w, h);
            (w, h) = (w / 2, h / 2);
        }
        let dome = Dome { air, clouds, small, sun: light };

        let mut bytes = Vec::new();
        for c in &dome.air {
            halves(*c, &mut bytes);
        }
        let mut air_image = picture(SKY_SIZE, 1, TextureFormat::Rgba16Float, bytes, 1);
        air_image.sampler = wrap_around();
        let strength = light.max_element().max(1e-3);
        let colour = |v: Vec3| LinearRgba::rgb(v.x, v.y, v.z);
        let (diffuse, shiny) = mirror(mood, &dome);
        Sky {
            sun: colour(light / strength),
            lux: strength * EXPOSURE,
            clouds: clouds_image(&dome.clouds, true),
            air: air_image,
            diffuse,
            shiny,
        }
    }
}

fn image_from_png(bytes: &[u8]) -> Vec<u8> {
    use bevy::image::{CompressedImageFormats, ImageType};
    let image = Image::from_buffer(
        bytes,
        ImageType::Extension("png"),
        CompressedImageFormats::NONE,
        false,
        ImageSampler::Default,
        RenderAssetUsages::MAIN_WORLD,
    );
    image.expect("the baked clouds are pictures").data.expect("with pixels")
}

const FACE: usize = 128;
const LEVELS: usize = 6;

/// The world direction of a spot on a cube map. Cube maps are left-handed, so z turns around.
fn cube_dir(face: usize, x: f32, y: f32) -> Vec3 {
    let d = match face {
        0 => Vec3::new(1.0, -y, -x),
        1 => Vec3::new(-1.0, -y, x),
        2 => Vec3::new(x, 1.0, y),
        3 => Vec3::new(x, -1.0, -y),
        4 => Vec3::new(x, -y, 1.0),
        _ => Vec3::new(-x, -y, -1.0),
    };
    Vec3::new(d.x, d.y, -d.z).normalize()
}

/// What shiny things and shadows see around them: the sky above, the sea to the sides and the road below. Blurred in
/// steps for duller surfaces.
fn mirror(mood: &Mood, dome: &Dome) -> (Image, Image) {
    let sun = mood.sun_dir();
    let up = dome.seen(Vec3::Y);
    let road = (dome.sun * sun.y.max(0.05) / PI + up * 0.8) * 0.075;
    let sea = Vec3::new(mood.deep.red, mood.deep.green, mood.deep.blue) * 1.2;
    let all = |dir: Vec3| {
        if dir.y >= 0.0 {
            return dome.seen(dir);
        }
        let shine = (0.03 + 0.97 * (1.0 + dir.y).powi(5)).min(0.7);
        let water = sea.lerp(dome.seen(Vec3::new(dir.x, 0.12 - dir.y, dir.z).normalize()), shine);
        water.lerp(road, smoothstep(0.10, 0.45, -dir.y))
    };
    let blur = |size: usize, rough: f32, taps: usize, flat: bool| -> Vec<Vec3> {
        let mut out = vec![Vec3::ZERO; size * size * 6];
        rows(&mut out, size, |row, line| {
            let (face, y) = (row / size, row % size);
            for (x, out) in line.iter_mut().enumerate() {
                let place = |i: usize| (i as f32 + 0.5) / size as f32 * 2.0 - 1.0;
                let n = cube_dir(face, place(x), place(y));
                if taps == 1 {
                    *out = all(n);
                    continue;
                }
                let (a, b) = n.any_orthonormal_pair();
                let (mut sum, mut total) = (Vec3::ZERO, 0.0);
                for i in 0..taps {
                    let (u, turn) = ((i as f32 + 0.5) / taps as f32, i as f32 * 2.399_963);
                    let cos = if flat {
                        (1.0 - u).sqrt()
                    } else {
                        let a2 = rough.powi(4);
                        ((1.0 - u) / (1.0 + (a2 - 1.0) * u)).sqrt()
                    };
                    let sin = (1.0 - cos * cos).max(0.0).sqrt();
                    let h = n * cos + (a * turn.cos() + b * turn.sin()) * sin;
                    let dir = if flat { h } else { h * 2.0 * n.dot(h) - n };
                    let w = if flat { 1.0 } else { n.dot(dir) };
                    if w > 0.0 {
                        sum += all(dir) * w;
                        total += w;
                    }
                }
                *out = sum / total;
            }
        });
        out
    };
    let cube = |size: usize, levels: Vec<Vec<Vec3>>| {
        // Face by face, each with all its smaller sizes.
        let mut bytes = Vec::new();
        for face in 0..6 {
            for level in &levels {
                let count = level.len() / 6;
                for c in &level[face * count..(face + 1) * count] {
                    halves(*c, &mut bytes);
                }
            }
        }
        let mut image = picture((size, size), 6, TextureFormat::Rgba16Float, bytes, levels.len() as u32);
        image.texture_view_descriptor = Some(TextureViewDescriptor {
            dimension: Some(TextureViewDimension::Cube),
            ..default()
        });
        image
    };
    let shiny = (0..LEVELS)
        .map(|i| {
            let rough = i as f32 / (LEVELS - 1) as f32;
            blur(FACE >> i, rough, if i == 0 { 1 } else { 160 }, false)
        })
        .collect();
    (cube(16, vec![blur(16, 1.0, 512, true)]), cube(FACE, shiny))
}

/// The sky on the screen.
#[derive(Asset, AsBindGroup, TypePath, Debug, Clone)]
pub struct SkyLook {
    #[texture(0)]
    #[sampler(1)]
    pub air: Handle<Image>,
    #[texture(2)]
    pub clouds: Handle<Image>,
    #[uniform(3)]
    pub sun: LinearRgba,
    #[uniform(4)]
    pub sun_dir: Vec4,
}

impl Material for SkyLook {
    fn fragment_shader() -> ShaderRef {
        SKY_SHADER.into()
    }

    fn enable_shadows() -> bool {
        false
    }
}

/// Puts the functions the sky, the sea and the land share into a shader.
pub fn add_shader(app: &mut App, handle: &Handle<Shader>, source: &str, name: &str) {
    let source = source.replace("//#air", AIR);
    let mut shaders = app.world_mut().resource_mut::<Assets<Shader>>();
    shaders.insert(handle, Shader::from_wesl(source, name.to_string())).expect("a free place for the shader");
}

pub struct SkyPlugin;

impl Plugin for SkyPlugin {
    fn build(&self, app: &mut App) {
        add_shader(app, &SKY_SHADER, include_str!("sky.wesl"), "tenths/sky.wesl");
        app.add_plugins(MaterialPlugin::<SkyLook>::default());
    }
}
