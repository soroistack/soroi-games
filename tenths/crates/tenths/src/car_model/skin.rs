//! The map of a car's skin: panel gaps, vents, windows, bolts and handles, drawn in metres on the bent surface and baked
//! into a picture for the shader. Also our own digits.

use bevy::image::{ImageFilterMode, ImageSampler, ImageSamplerDescriptor};
use bevy::prelude::*;
use bevy::render::render_resource::TextureFormat;

use super::{Form, HULL_SHARE, OVER_AT, curve, form, ring};
use crate::noise::smoothstep;
use crate::sky::picture;

const SIZE: (usize, usize) = (1024, 2048);

/// A place on the skin. `p.x` is never negative, as both sides are the same.
pub struct Spot {
    pub p: Vec3,
    pub u: f32,
    pub z: f32,
    /// On the cabin or the pods, not on the hull.
    pub over: bool,
}

impl Spot {
    pub fn side(&self) -> Vec2 {
        Vec2::new(self.p.z, self.p.y)
    }

    pub fn top(&self) -> Vec2 {
        Vec2::new(self.p.x, self.p.z)
    }
}

/// What the skin is like at one place: how high it stands, how much light reaches it, and if there is paint (1), trim
/// (0.6) or an opening (0).
pub struct Ink {
    high: f32,
    shade: f32,
    matter: f32,
}

fn less(edge: f32, soft: f32, d: f32) -> f32 {
    1.0 - smoothstep(edge, edge + soft, d)
}

impl Ink {
    /// A joint between two panels, `d` metres away.
    pub fn gap(&mut self, d: f32) {
        let d = d.abs();
        self.high -= 0.0048 * less(0.0010, 0.0040, d) + 0.0016 * less(0.004, 0.011, d);
        self.shade *= 1.0 - 0.94 * less(0.0014, 0.0026, d);
    }

    /// A soft fold in the metal.
    pub fn fold(&mut self, d: f32, high: f32, wide: f32) {
        self.high += high * less(0.0, wide, d.abs());
    }

    /// Lies higher or lower inside.
    pub fn step(&mut self, d: f32, high: f32, soft: f32) {
        self.high += high * less(-soft, soft, d);
        self.shade *= 1.0 - 0.5 * less(0.0, soft, d.abs()) * (high.abs() * 150.0).min(1.0);
    }

    pub fn trim(&mut self, d: f32) {
        self.matter = self.matter.min(1.0 - 0.4 * less(-0.002, 0.004, d));
    }

    /// Cut out, with a rolled edge.
    pub fn hole(&mut self, d: f32) {
        self.high -= 0.005 * less(-0.002, 0.012, d);
        self.matter = self.matter.min(((d + 0.003) / 0.006).clamp(0.0, 1.0));
    }

    /// An opening with blades of trim across it, `way` metres along them.
    pub fn vent(&mut self, d: f32, way: f32, every: f32) {
        self.high -= 0.005 * less(-0.002, 0.012, d);
        if d < 0.004 {
            let k = (way / every).rem_euclid(1.0);
            let blade = less(0.18, 0.06, (k - 0.5).abs());
            self.high += 0.006 * less(0.0, 0.32, (k - 0.5).abs());
            self.matter = self.matter.min(0.62 * blade.max(smoothstep(-0.007, -0.001, d)));
        }
    }

    /// Glass, with a black border and a seal around it.
    pub fn window(&mut self, d: f32, border: f32) {
        self.high -= 0.003 * less(border - 0.002, 0.008, d);
        self.trim(d - border);
        self.matter = self.matter.min(((d + 0.003) / 0.006).clamp(0.0, 1.0));
    }

    pub fn bolt(&mut self, d: f32, size: f32) {
        self.high += 0.0035 * less(size * 0.55, size * 0.5, d);
        self.high -= 0.003 * less(size * 0.10, size * 0.22, d);
        self.shade *= 1.0 - 0.6 * less(0.0, size * 0.3, (d - size * 1.1).abs());
    }

    /// A pocket with a grip in it.
    pub fn handle(&mut self, q: Vec2) {
        let d = block(q, Vec2::new(0.078, 0.021), 0.018);
        self.high -= 0.010 * less(-0.006, 0.010, d);
        self.shade *= 1.0 - 0.75 * less(-0.010, 0.012, d);
        let grip = block(q - Vec2::new(0.0, 0.004), Vec2::new(0.084, 0.008), 0.007);
        self.high += 0.012 * less(-0.003, 0.005, grip);
        if grip < 0.002 {
            self.shade = 1.0;
        }
        self.gap(d - 0.002);
    }

    pub fn cap(&mut self, q: Vec2, r: f32) {
        self.gap(q.length() - r);
        self.high += 0.002 * less(r * 0.6, r * 0.3, q.length());
        self.bolt((q - Vec2::new(r * 0.62, 0.0)).length(), 0.006);
    }
}

pub fn line(q: Vec2, a: Vec2, b: Vec2) -> f32 {
    let ab = b - a;
    (q - a - ab * ((q - a).dot(ab) / ab.length_squared()).clamp(0.0, 1.0)).length()
}

pub fn path(q: Vec2, points: &[(f32, f32)]) -> f32 {
    points.windows(2).map(|w| line(q, w[0].into(), w[1].into())).fold(f32::MAX, f32::min)
}

/// A block with round corners around the origin.
pub fn block(q: Vec2, half: Vec2, round: f32) -> f32 {
    let d = q.abs() - half + round;
    d.max(Vec2::ZERO).length() + d.x.max(d.y).min(0.0) - round
}

/// Any closed shape, with its corners rounded.
pub fn area(q: Vec2, points: &[(f32, f32)], round: f32) -> f32 {
    let (mut d, mut inside) = (f32::MAX, false);
    for i in 0..points.len() {
        let (a, b): (Vec2, Vec2) = (points[i].into(), points[(i + 1) % points.len()].into());
        d = d.min(line(q, a, b));
        if (a.y > q.y) != (b.y > q.y) && q.x < (b.x - a.x) * (q.y - a.y) / (b.y - a.y) + a.x {
            inside = !inside;
        }
    }
    (if inside { -d } else { d }) - round
}

fn row(form: &Form, z: f32) -> Vec<(Vec3, bool, f32)> {
    let hull = curve(form.hull, z);
    let over = !form.cabin.is_empty() || form.over_z.1 > form.over_z.0;
    (0..SIZE.0)
        .map(|i| {
            let at = (i as f32 + 0.5) / SIZE.0 as f32;
            if at < (HULL_SHARE + OVER_AT) / 2.0 {
                let u = (at / HULL_SHARE).min(1.0);
                let p = ring(&hull, u);
                (Vec3::new(p.x, p.y, z + form.bow(p.x, z)), false, u)
            } else {
                let u = ((at - OVER_AT) / (1.0 - OVER_AT)).max(0.0);
                let z = z.clamp(form.over_z.0, form.over_z.1);
                (if over { (form.over)(form, u, z) } else { Vec3::ZERO }, true, u)
            }
        })
        .collect()
}

/// Takes a moment, so it runs on threads.
pub fn bake(design: usize) -> Image {
    let form = form(design);
    let (w, h) = SIZE;
    let long = form.tail() - form.nose();
    let mut inks: Vec<(f32, f32, f32, f32)> = vec![(0.0, 1.0, 1.0, 1.0); w * h];
    let threads = 4;
    crate::threads::scope(|scope| {
        for (n, part) in inks.chunks_mut(w * h / threads).enumerate() {
            scope.spawn(move || {
                for (j, line) in part.chunks_mut(w).enumerate() {
                    let z = form.nose() + (n * h / threads + j) as f32 / h as f32 * long;
                    let places = row(form, z);
                    for i in 0..w {
                        let (p, over, u) = places[i];
                        let mut ink = Ink { high: 0.0, shade: 1.0, matter: 1.0 };
                        (form.marks)(&mut ink, &Spot { p, u, z, over });
                        let wide = places[(i + 1).min(w - 1)].0.distance(places[i.saturating_sub(1)].0) / 2.0;
                        line[i] = (ink.high, ink.shade, ink.matter, wide.clamp(5e-4, 0.01));
                    }
                }
            });
        }
    });
    let deep = long / h as f32;
    let at = |i: usize, j: usize| inks[j.min(h - 1) * w + i.min(w - 1)];
    let mut level: Vec<Vec4> = (0..w * h)
        .map(|k| {
            let (i, j) = (k % w, k / w);
            let (_, shade, matter, wide) = inks[k];
            let du = (at(i.saturating_sub(1), j).0 - at(i + 1, j).0) / (2.0 * wide);
            let dz = (at(i, j.saturating_sub(1)).0 - at(i, j + 1).0) / (2.0 * deep);
            Vec4::new(0.5 + du.clamp(-1.2, 1.2) / 2.4, 0.5 + dz.clamp(-1.2, 1.2) / 2.4, shade, matter)
        })
        .collect();
    let (mut data, mut size, mut levels) = (Vec::with_capacity(w * h * 6), (w, h), 0);
    loop {
        data.extend(level.iter().flat_map(|c| (*c * 255.0 + 0.5).to_array().map(|v| v as u8)));
        levels += 1;
        if levels == 7 {
            break;
        }
        let (a, b) = size;
        level = (0..a / 2 * (b / 2))
            .map(|i| {
                let (x, y) = (i % (a / 2) * 2, i / (a / 2) * 2);
                (level[y * a + x] + level[y * a + x + 1] + level[(y + 1) * a + x] + level[(y + 1) * a + x + 1]) / 4.0
            })
            .collect();
        size = (a / 2, b / 2);
    }
    let mut image = picture(SIZE, 1, TextureFormat::Rgba8Unorm, data, levels);
    image.sampler = soft();
    image
}

fn soft() -> ImageSampler {
    ImageSampler::Descriptor(ImageSamplerDescriptor {
        mag_filter: ImageFilterMode::Linear,
        min_filter: ImageFilterMode::Linear,
        mipmap_filter: ImageFilterMode::Linear,
        ..default()
    })
}

/// The ten digits next to each other, as distances to their edges.
pub fn digits() -> Image {
    const LOOP: &[(f32, f32)] = &[(-0.55, 1.0), (0.55, 1.0), (1.0, 0.65), (1.0, -0.65), (0.55, -1.0), (-0.55, -1.0), (-1.0, -0.65), (-1.0, 0.65), (-0.55, 1.0)];
    const SIX: &[(f32, f32)] = &[(0.75, 1.0), (0.05, 1.0), (-1.0, -0.15), (-1.0, -0.65), (-0.55, -1.0), (0.55, -1.0), (1.0, -0.65), (1.0, -0.25), (0.55, 0.10), (-0.75, 0.10)];
    let strokes: [&[&[(f32, f32)]]; 10] = [
        &[LOOP],
        &[&[(-0.65, 0.60), (0.05, 1.0), (0.05, -1.0)], &[(-0.65, -1.0), (0.75, -1.0)]],
        &[&[(-1.0, 0.60), (-0.55, 1.0), (0.55, 1.0), (1.0, 0.65), (1.0, 0.25), (-1.0, -1.0), (1.0, -1.0)]],
        &[&[(-1.0, 1.0), (0.95, 1.0), (0.0, 0.15), (0.55, 0.15), (1.0, -0.20), (1.0, -0.65), (0.55, -1.0), (-0.55, -1.0), (-1.0, -0.68)]],
        &[&[(0.45, -1.0), (0.45, 1.0), (-1.0, -0.45), (1.0, -0.45)]],
        &[&[(0.95, 1.0), (-0.80, 1.0), (-0.92, 0.12), (0.55, 0.12), (1.0, -0.22), (1.0, -0.65), (0.55, -1.0), (-0.55, -1.0), (-1.0, -0.68)]],
        &[SIX],
        &[&[(-1.0, 1.0), (1.0, 1.0), (-0.25, -1.0)]],
        &[
            &[(-0.55, 0.08), (-0.92, 0.38), (-0.92, 0.70), (-0.50, 1.0), (0.50, 1.0), (0.92, 0.70), (0.92, 0.38), (0.55, 0.08), (-0.55, 0.08)],
            &[(-0.55, 0.08), (-1.0, -0.26), (-1.0, -0.66), (-0.55, -1.0), (0.55, -1.0), (1.0, -0.66), (1.0, -0.26), (0.55, 0.08)],
        ],
        &[SIX],
    ];
    let (w, h, thick) = (80, 128, 0.092);
    let reach = Vec2::new(0.31 - thick, 0.5 - thick);
    let mut data = vec![0u8; w * 10 * h];
    for (n, lines) in strokes.iter().enumerate() {
        for i in 0..w * h {
            let q = Vec2::new(((i % w) as f32 + 0.5) / w as f32 - 0.5, 0.5 - ((i / w) as f32 + 0.5) / h as f32) * Vec2::new(0.80, 1.28);
            let q = if n == 9 { -q } else { q };
            let d = lines.iter().flat_map(|l| l.windows(2)).map(|s| line(q, Vec2::from(s[0]) * reach, Vec2::from(s[1]) * reach)).fold(f32::MAX, f32::min) - thick;
            data[i / w * w * 10 + n * w + i % w] = ((0.5 + d * 2.0).clamp(0.0, 1.0) * 255.0) as u8;
        }
    }
    let mut image = picture((w * 10, h), 1, TextureFormat::R8Unorm, data, 1);
    image.sampler = soft();
    image
}
