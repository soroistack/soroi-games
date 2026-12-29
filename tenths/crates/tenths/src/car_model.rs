//! What all cars are made with: curved panels bent from a few cross-sections, like the clay model of a real one.

mod badger;
mod heron;
mod needle;
mod swift;

use bevy::prelude::*;
use tenths_sim::car::{RIDE, WHEEL_R, WHEEL_Z};

use crate::noise::smoothstep;
use crate::garage::CARS;
use crate::shape::{Shape, rgb};

/// The car's meshes, by what they are made of.
#[derive(Default)]
pub struct Model {
    pub paint: Shape,
    pub carbon: Shape,
    pub glass: Shape,
    pub head: Shape,
    pub tail: Shape,
}

/// Wheel meshes with the outside towards +x.
#[derive(Default)]
pub struct Wheel {
    pub tyre: Shape,
    pub rim: Shape,
    pub disc: Shape,
    pub caliper: Shape,
}

pub const HUB: f32 = (WHEEL_R - RIDE) as f32;

/// A smooth line through values at given places.
fn curve<const N: usize>(keys: &[[f32; N]], z: f32) -> [f32; N] {
    let last = keys.len() - 1;
    let i = keys.iter().rposition(|k| k[0] <= z).unwrap_or(0).min(last - 1);
    let (a, b) = (keys[i], keys[i + 1]);
    let (before, after) = (keys[i.saturating_sub(1)], keys[(i + 2).min(last)]);
    let wide = b[0] - a[0];
    let t = ((z - a[0]) / wide).clamp(0.0, 1.0);
    std::array::from_fn(|k| {
        if k == 0 {
            return z;
        }
        let m0 = (b[k] - before[k]) / (b[0] - before[0]) * wide;
        let m1 = (after[k] - a[k]) / (after[0] - a[0]) * wide;
        let (t2, t3) = (t * t, t * t * t);
        (2.0 * t3 - 3.0 * t2 + 1.0) * a[k] + (t3 - 2.0 * t2 + t) * m0 + (3.0 * t2 - 2.0 * t3) * b[k] + (t3 - t2) * m1
    })
}

/// A piece of a bent surface, `lift` metres above it. It is made on both sides of the car.
pub struct Patch<'a> {
    pub form: &'a dyn Fn(f32, f32) -> Vec3,
    /// Where the light falls as if the surface had this form.
    pub shade: &'a dyn Fn(f32, f32) -> Vec3,
    pub u: (f32, f32),
    pub v: (f32, f32),
    pub steps: (usize, usize),
    pub lift: f32,
    pub inside: bool,
}

pub fn patch(shape: &mut Shape, piece: Patch, color: LinearRgba) {
    let Patch { form, shade, u, v, steps: (nu, nv), lift, inside } = piece;
    for mirror in [false, true] {
        let mut points = Vec::with_capacity((nu + 1) * (nv + 1));
        for j in 0..=nv {
            for i in 0..=nu {
                let i = if mirror != inside { nu - i } else { i };
                let (a, b) = (u.0 + (u.1 - u.0) * i as f32 / nu as f32, v.0 + (v.1 - v.0) * j as f32 / nv as f32);
                let e = 0.004;
                let du = shade(a + e, b) - shade(a - e, b);
                let dv = shade(a, b + e) - shade(a, b - e);
                let mut n = du.cross(dv).normalize_or(Vec3::Y);
                let mut p = form(a, b) + n * lift;
                if inside {
                    n = -n;
                }
                if mirror {
                    p.x = -p.x;
                    n.x = -n.x;
                }
                points.push((p, n, color, Vec2::ZERO));
            }
        }
        shape.net(&points, nu + 1, |_| true);
    }
}

pub fn whole<'a>(form: &'a dyn Fn(f32, f32) -> Vec3, steps: (usize, usize)) -> Patch<'a> {
    Patch { form, shade: form, u: (0.0, 1.0), v: (0.0, 1.0), steps, lift: 0.0, inside: false }
}

/// Radius of the openings for the wheels.
pub const ARCH: f32 = 0.405;

pub const BLACK: LinearRgba = LinearRgba::rgb(0.010, 0.011, 0.013);
pub const CARBON: LinearRgba = LinearRgba::rgb(0.020, 0.021, 0.024);
pub const CREAM: LinearRgba = LinearRgba::rgb(0.80, 0.77, 0.70);
pub const STEEL: LinearRgba = LinearRgba::rgb(0.30, 0.29, 0.28);

/// Where the exhausts of each car end, on the right side.
pub const EXHAUST: [Vec3; CARS] =
    [Vec3::new(0.12, 0.045, 2.20), Vec3::new(0.10, 0.06, 2.10), Vec3::new(0.50, -0.27, 2.06), Vec3::new(0.34, -0.25, 2.16)];
/// The outer end of the tail lamps. They leave a trail at speed.
pub const LAMP: [Vec3; CARS] =
    [Vec3::new(0.89, 0.21, 2.02), Vec3::new(0.63, 0.30, 2.24), Vec3::new(0.80, 0.24, 2.00), Vec3::new(0.62, 0.13, 2.10)];

pub fn car(design: usize, color: LinearRgba) -> Model {
    match design {
        0 => swift::car(color),
        1 => needle::car(color),
        2 => badger::car(color),
        _ => heron::car(color),
    }
}

/// The skin of a car as cross-sections: the place along the car, then points from the sill over the waist, the outer
/// shoulder (4) and its ridge (5) to the middle. The cabin goes from the foot of the window over the edge of the roof.
pub struct Form {
    pub hull: &'static [[f32; 17]],
    pub cabin: &'static [[f32; 11]],
    /// How round the nose and the tail are, seen from above.
    pub round: (f32, f32),
    /// The dark opening of the nose: how high its middle is.
    pub mouth: f32,
}

/// The point at `u` on the smooth line through a cross-section. It arrives level in the middle of the car.
fn ring<const N: usize>(row: &[f32; N], u: f32) -> Vec2 {
    let count = (N - 1) / 2;
    let p = |i: i32| {
        let k = if i >= count as i32 { 2 * count as i32 - 2 - i } else { i.max(0) } as usize;
        let side = if i >= count as i32 { -1.0 } else { 1.0 };
        Vec2::new(row[1 + 2 * k] * side, row[2 + 2 * k])
    };
    let t = u * (count - 1) as f32;
    let i = (t.floor() as i32).clamp(0, count as i32 - 2);
    let t = t - i as f32;
    let (a, b) = (p(i), p(i + 1));
    let (m0, m1) = ((b - p(i - 1)) / 2.0, (p(i + 2) - a) / 2.0);
    let (t2, t3) = (t * t, t * t * t);
    a * (2.0 * t3 - 3.0 * t2 + 1.0) + m0 * (t3 - 2.0 * t2 + t) + b * (3.0 * t2 - 2.0 * t3) + m1 * (t3 - t2)
}

const RIDGE: f32 = 4.0 / 7.0;

impl Form {
    pub fn nose(&self) -> f32 {
        self.hull[0][0]
    }

    pub fn tail(&self) -> f32 {
        self.hull[self.hull.len() - 1][0]
    }

    pub fn bow(&self, x: f32, z: f32) -> f32 {
        let (nose, tail) = (self.nose(), self.tail());
        x * x * (self.round.0 * (1.0 - smoothstep(nose, nose + 0.52, z)) - self.round.1 * smoothstep(tail - 0.42, tail, z))
    }

    pub fn hull(&self, u: f32, z: f32) -> Vec3 {
        let p = ring(&curve(self.hull, z), u);
        Vec3::new(p.x, p.y, z + self.bow(p.x, z))
    }

    pub fn cabin(&self, u: f32, z: f32) -> Vec3 {
        let p = ring(&curve(self.cabin, z), u);
        Vec3::new(p.x, p.y, z)
    }

    /// The body with the wheels cut out: over a wheel the side starts at the opening.
    fn cut_hull(&self, u: f32, z: f32) -> Vec3 {
        let mut p = self.hull(u, z);
        let row = curve(self.hull, z);
        let off = (z.abs() - WHEEL_Z as f32).abs();
        if u < RIDGE && off < ARCH {
            let (sill, ridge) = (row[2], row[10]);
            let low = HUB + (ARCH * ARCH - off * off).sqrt();
            p.y = low + (p.y - sill) / (ridge - sill) * (ridge - low);
        }
        p
    }

    /// Places along the car, close together where the openings for the wheels start and end. Every fifth is one part.
    fn along(&self, v: f32) -> f32 {
        let w = WHEEL_Z as f32;
        let part = ((v * 5.0).floor()).clamp(0.0, 4.0);
        let t = v * 5.0 - part;
        let round = -(t * std::f32::consts::PI).cos() * (ARCH - 1e-4);
        match part as i32 {
            0 => self.nose() + (-w - ARCH - self.nose()) * t,
            1 => -w + round,
            2 => -w + ARCH + 2.0 * (w - ARCH) * t,
            3 => w + round,
            _ => w + ARCH + (self.tail() - w - ARCH) * t,
        }
    }

    /// The body in one piece on a sill of bare carbon, with houses for the wheels and closed ends.
    pub fn shell(&self, m: &mut Model, color: LinearRgba) {
        let form = |u: f32, v: f32| self.cut_hull(u, self.along(v));
        let shade = |u: f32, v: f32| self.hull(u, self.along(v));
        let sill = 0.12;
        patch(&mut m.paint, Patch { shade: &shade, u: (sill, 1.0), ..whole(&form, (44, 100)) }, color);
        patch(&mut m.carbon, Patch { shade: &shade, u: (0.0, sill), ..whole(&form, (4, 100)) }, CARBON);
        for w in [-WHEEL_Z as f32, WHEEL_Z as f32] {
            let house = move |u: f32, v: f32| {
                let a = (v * 1.3 - 0.15) * std::f32::consts::PI;
                Vec3::new(0.74 + 0.235 * u, HUB + a.sin() * (ARCH + 0.004), w - a.cos() * (ARCH + 0.004))
            };
            patch(&mut m.carbon, Patch { inside: true, ..whole(&house, (1, 28)) }, BLACK);
            let wall = move |u: f32, v: f32| {
                let a = v * std::f32::consts::PI;
                Vec3::new(0.66, (HUB + a.sin() * ARCH * u).min(0.24), w - a.cos() * ARCH * u)
            };
            patch(&mut m.carbon, Patch { shade: &|u, v| Vec3::new(0.0, u, -v), ..whole(&wall, (4, 20)) }, BLACK);
            let lip = move |u: f32, v: f32| {
                let a = v * std::f32::consts::PI;
                let z = w - a.cos() * ARCH;
                let edge = self.cut_hull(0.0, z.clamp(w - ARCH + 1e-3, w + ARCH - 1e-3));
                Vec3::new(edge.x + 0.006, HUB + a.sin() * (ARCH + 0.022 * u), z)
            };
            patch(&mut m.carbon, Patch { lift: 0.004, ..whole(&lip, (1, 28)) }, CARBON);
        }
        let (nose, tail) = (self.nose(), self.tail());
        // The nose and the tail are closed by dark panels with a painted rim.
        let mouth = |u: f32, v: f32| {
            let p = self.hull(1.0 - u, nose);
            let to = Vec3::new(p.x.min(0.60) * 0.9, self.mouth, nose + 0.05);
            let mid = p.lerp(to, v);
            Vec3::new(mid.x, mid.y, nose + self.bow(mid.x, nose) + if v > 0.2 { 0.05 } else { -0.012 * (v * 5.0 * std::f32::consts::PI).sin() + 0.05 * (v * 5.0) })
        };
        patch(&mut m.paint, Patch { v: (0.0, 0.22), ..whole(&mouth, (40, 6)) }, color);
        patch(&mut m.carbon, Patch { v: (0.2, 1.0), ..whole(&mouth, (40, 5)) }, BLACK);
        let back = |u: f32, v: f32| {
            let p = self.hull(u, tail);
            let to = Vec3::new(p.x.min(0.80), 0.10, 0.0);
            let mid = p.lerp(to, v);
            let t = (v / 0.16).min(1.0);
            Vec3::new(mid.x, mid.y, tail + self.bow(mid.x, tail) + 0.022 * (t * std::f32::consts::PI).sin() - 0.05 * t * t)
        };
        patch(&mut m.paint, Patch { v: (0.0, 0.16), ..whole(&back, (44, 6)) }, color);
        patch(&mut m.carbon, Patch { v: (0.16, 1.0), ..whole(&back, (44, 5)) }, BLACK);
    }

    pub fn on_hull(&self, to: &mut Shape, u: (f32, f32), z: (f32, f32), steps: (usize, usize), lift: f32, color: LinearRgba) {
        patch(to, Patch { u, v: z, lift, ..whole(&|u, z| self.hull(u, z), steps) }, color);
    }

    pub fn on_cabin(&self, to: &mut Shape, u: (f32, f32), z: (f32, f32), steps: (usize, usize), lift: f32, color: LinearRgba) {
        patch(to, Patch { u, v: z, lift, ..whole(&|u, z| self.cabin(u, z), steps) }, color);
    }

    /// The start number: an eight on a light disc, as it reads the same from both sides.
    pub fn number(&self, to: &mut Shape, u: f32, z: f32, size: f32) {
        let per = 0.05 / self.hull(u + 0.025, z).distance(self.hull(u - 0.025, z));
        let at = |x: f32, y: f32| self.hull(u + y * size * per, z + x * size);
        let round = std::f32::consts::TAU;
        let disc = |u: f32, v: f32| at((v * round).sin() * u, (v * round).cos() * u);
        patch(to, Patch { u: (0.01, 1.0), lift: 0.005, ..whole(&disc, (4, 40)) }, CREAM);
        for (y, r) in [(0.27, 0.23), (-0.24, 0.29)] {
            let ring = |u: f32, v: f32| at((v * round).sin() * (r - 0.13 + 0.13 * u), y + (v * round).cos() * (r - 0.13 + 0.13 * u));
            patch(to, Patch { lift: 0.008, ..whole(&ring, (1, 28)) }, BLACK);
        }
    }

    /// Mirrors on thin arms.
    pub fn mirrors(&self, m: &mut Model, at: Vec3, color: LinearRgba) {
        for s in [-1.0f32, 1.0] {
            let p = at * Vec3::new(s, 1.0, 1.0);
            m.carbon.tube(p + Vec3::new(-s * 0.26, -0.085, 0.10), p + Vec3::new(-s * 0.02, -0.01, 0.04), 0.012, CARBON);
            m.paint.lathe(p - Vec3::Z * 0.08, p + Vec3::Z * 0.07, &[(0.0, 0.008), (0.25, 0.042), (0.75, 0.060), (1.0, 0.056)], 14, |_| color);
            m.glass.lathe(p + Vec3::Z * 0.068, p + Vec3::Z * 0.075, &[(0.0, 0.053), (1.0, 0.0)], 14, |_| BLACK);
        }
    }
}

/// Two pipes with a dark inside.
pub fn pipes(m: &mut Model, at: Vec3, wide: f32) {
    for s in [-1.0f32, 1.0] {
        let end = at * Vec3::new(s, 1.0, 1.0);
        let ring = [(0.0, wide), (1.0, wide), (0.98, wide * 0.80), (0.2, wide * 0.75), (0.21, 0.0)];
        m.carbon.lathe(end - Vec3::Z * 0.16, end, &ring, 22, |k| if k < 2 { STEEL } else { LinearRgba::rgb(0.003, 0.003, 0.003) });
    }
}

/// A blade across the car: its middle, half its width, how long it is and how much it stands up. The ends come forward.
pub struct Blade {
    pub at: Vec3,
    pub half: f32,
    pub long: f32,
    pub rise: f32,
    pub droop: f32,
    pub sweep: f32,
}

impl Blade {
    fn point(&self, u: f32, v: f32) -> Vec3 {
        let x = self.half * (1.0 - u);
        let a = v * std::f32::consts::TAU;
        let back = 0.5 - 0.5 * a.cos();
        let thick = self.long * 0.16;
        let y = thick * back.sqrt() * (1.0 - back) * a.sin().signum() - thick * 0.45 * (1.0 - (2.0 * back - 1.0).powi(2)) + self.rise * back;
        let drop = self.droop * smoothstep(self.half * 0.78, self.half, x);
        self.at + Vec3::new(x, y - drop, self.long * back - self.sweep * x * x)
    }

    pub fn build(&self, to: &mut Shape, color: LinearRgba) {
        patch(to, whole(&|u, v| self.point(u, v), (24, 28)), color);
    }

    /// A bright line along the back.
    pub fn edge(&self, to: &mut Shape, color: LinearRgba) {
        let edge = |u: f32, v: f32| self.point(u, 0.5) + Vec3::Y * (0.5 - v) * 0.014 + Vec3::Z * 0.004;
        patch(to, whole(&edge, (24, 1)), color);
    }
}

/// A thin upright plate: four corners seen from the side, as (y, z), counted from the low front.
pub fn plate(to: &mut Shape, x: f32, p: [(f32, f32); 4], color: LinearRgba) {
    let v = |x: f32, k: usize| Vec3::new(x, p[k].0, p[k].1);
    for s in [-1.0f32, 1.0] {
        let (l, r) = (s * x - 0.009, s * x + 0.009);
        to.hexa([v(l, 1), v(r, 1), v(r, 0), v(l, 0), v(l, 2), v(r, 2), v(r, 3), v(l, 3)], color);
    }
}

/// The lip under the nose and the floor behind it.
pub fn lip(m: &mut Model, front: f32, round: f32) {
    let plate = |u: f32, v: f32| {
        let x = 0.93 * (1.0 - u);
        Vec3::new(x, -0.385 + 0.010 * (1.0 - v), front + round * x * x + v * (0.53 - round * x * x))
    };
    patch(&mut m.carbon, whole(&plate, (18, 4)), CARBON);
    patch(&mut m.carbon, Patch { lift: -0.022, inside: true, ..whole(&plate, (18, 4)) }, CARBON);
    let rim = |u: f32, v: f32| plate(u, 0.0) + Vec3::Y * (v - 0.5) * 0.024;
    patch(&mut m.paint, Patch { lift: 0.002, ..whole(&rim, (18, 1)) }, CREAM);
    m.carbon.cuboid(Transform::from_xyz(0.0, -0.385, 0.0), Vec3::new(1.70, 0.03, 3.4), CARBON);
    for s in [-1.0f32, 1.0] {
        m.carbon.cuboid(Transform::from_xyz(s * 0.915, -0.375, 0.0), Vec3::new(0.10, 0.022, 1.74), CARBON);
    }
}

/// The floor rises to the tail between upright fins.
pub fn diffuser(m: &mut Model, tail: f32) {
    let ramp = [Vec3::new(-0.62, -0.38, 1.45), Vec3::new(0.62, -0.38, 1.45), Vec3::new(0.62, -0.115, tail - 0.04), Vec3::new(-0.62, -0.115, tail - 0.04)];
    m.carbon.quad(ramp, CARBON);
    m.carbon.quad([ramp[3], ramp[2], ramp[1], ramp[0]], CARBON);
    for x in [0.122, 0.366, 0.61] {
        plate(&mut m.carbon, x, [(-0.385, 1.50), (-0.235, tail - 0.08), (-0.10, tail), (-0.34, 1.50)], CARBON);
    }
}

/// A round lamp that looks along `way`: a steel ring, the glass and its light.
pub fn lamp(m: &mut Model, at: Vec3, way: Vec3, wide: f32, front: bool) {
    for s in [-1.0f32, 1.0] {
        let flip = Vec3::new(s, 1.0, 1.0);
        let (at, way) = (at * flip, (way * flip).normalize());
        m.carbon.lathe(at - way * wide * 0.7, at + way * 0.012, &[(0.0, wide * 0.7), (0.6, wide), (1.0, wide), (1.0, wide * 0.86)], 24, |_| STEEL);
        m.glass.lathe(at, at + way * 0.006, &[(0.0, wide * 0.88), (1.0, 0.0)], 24, |_| BLACK);
        let light = if front { &mut m.head } else { &mut m.tail };
        light.lathe(at + way * 0.007, at + way * 0.012, &[(0.0, wide * 0.62), (1.0, 0.0)], 24, |_| LinearRgba::WHITE);
    }
}

pub fn wheel(design: usize) -> Wheel {
    let mut w = Wheel::default();
    // Half the width of the tyre, how many pairs of spokes, how far a pair leans apart and how thick a spoke is.
    let (half, spokes, apart, thick) = [(0.155, 10, 0.13, 0.013), (0.200, 6, 0.10, 0.022), (0.150, 6, 0.0, 0.040), (0.140, 22, 0.40, 0.004)][design];
    let r = WHEEL_R as f32;
    let axis = |x: f32| Vec3::X * x;
    let rubber = LinearRgba::rgb(0.017, 0.017, 0.018);
    let metal = [
        LinearRgba::rgb(0.20, 0.19, 0.18),
        LinearRgba::rgb(0.05, 0.05, 0.055),
        LinearRgba::rgb(0.75, 0.73, 0.68),
        LinearRgba::rgb(0.55, 0.54, 0.52),
    ][design];
    let edge = [rgb(0.90, 0.30, 0.16), rgb(0.98, 0.78, 0.20), rgb(0.93, 0.92, 0.88), rgb(0.80, 0.80, 0.78)][design];
    // From the inner bead over the tread to the outer bead.
    let line = [
        (-half + 0.015, 0.245), (-half - 0.004, 0.275), (-half - 0.004, 0.315), (-half + 0.012, 0.345), (-half + 0.035, r - 0.003),
        (-0.05, r), (0.05, r), (half - 0.035, r - 0.003), (half - 0.012, 0.345), (half + 0.004, 0.315), (half + 0.004, 0.275), (half - 0.015, 0.245),
    ];
    let long = half * 2.0 + 0.02;
    let rings: Vec<(f32, f32)> = line.iter().map(|(x, r)| ((x + half + 0.01) / long, *r)).collect();
    w.tyre.lathe(axis(-half - 0.01), axis(half + 0.01), &rings, 44, |_| rubber);
    for x in [-0.088, -0.03, 0.03, 0.088] {
        w.tyre.lathe(axis(x - 0.006), axis(x + 0.006), &[(0.0, r + 0.0015), (1.0, r + 0.0015)], 44, |_| LinearRgba::rgb(0.004, 0.004, 0.004));
    }
    w.rim.lathe(axis(half - 0.012), axis(half + 0.004), &[(0.0, 0.250), (0.6, 0.252), (1.0, 0.243), (1.0, 0.232)], 44, |k| if k < 2 { edge } else { metal });
    // The bowl of the rim, seen from outside.
    let bowl: Vec<(Vec3, Vec3, LinearRgba, Vec2)> = [(half + 0.002, 0.236), (0.06, 0.222), (-0.06, 0.215)]
        .into_iter()
        .flat_map(|(x, r)| {
            (0..=44).map(move |i| {
                let a = i as f32 / 44.0 * std::f32::consts::TAU;
                let out = Vec3::new(0.0, a.cos(), a.sin());
                (Vec3::X * x + out * r, -out, LinearRgba::rgb(0.05, 0.05, 0.05), Vec2::ZERO)
            })
        })
        .collect();
    w.rim.net(&bowl, 45, |_| true);
    for i in 0..spokes {
        let turn = Quat::from_rotation_x(i as f32 / spokes as f32 * std::f32::consts::TAU);
        for lean in [-apart, apart] {
            let v = |x: f32, y: f32, z: f32| turn * Vec3::new(x, y, z + lean * smoothstep(0.05, 0.24, y) * 0.32);
            let (n, f) = (thick, thick * 0.85);
            // Seen from outside the car, x points at you.
            w.rim.hexa(
                [
                    v(0.095, 0.05, n), v(0.125, 0.05, n), v(0.125, 0.05, -n), v(0.095, 0.05, -n),
                    v(0.115, 0.238, f), v(half - 0.004, 0.238, f), v(half - 0.004, 0.238, -f), v(0.115, 0.238, -f),
                ],
                metal,
            );
        }
    }
    w.rim.lathe(axis(0.08), axis(0.15), &[(0.0, 0.066), (0.55, 0.062), (0.70, 0.030), (1.0, 0.026), (1.0, 0.0)], 20, |k| if k < 2 { metal } else { edge });
    w.disc.lathe(axis(0.035), axis(0.062), &[(0.0, 0.0), (0.0, 0.190), (1.0, 0.190), (1.0, 0.10)], 40, |_| LinearRgba::rgb(0.16, 0.15, 0.145));
    let hold = Quat::from_rotation_x(-0.9);
    w.caliper.cuboid(Transform::from_rotation(hold) * Transform::from_xyz(0.05, 0.165, 0.0), Vec3::new(0.085, 0.075, 0.17), edge);
    w
}
