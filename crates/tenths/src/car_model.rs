//! The shape of the car: curved panels bent from a few cross-sections, like the clay model of a real one.

use bevy::prelude::*;
use tenths_sim::car::{RIDE, WHEEL_R, WHEEL_Z};

use crate::noise::smoothstep;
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

const HUB: f32 = (WHEEL_R - RIDE) as f32;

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
struct Patch<'a> {
    form: &'a dyn Fn(f32, f32) -> Vec3,
    /// Where the light falls as if the surface had this form.
    shade: &'a dyn Fn(f32, f32) -> Vec3,
    u: (f32, f32),
    v: (f32, f32),
    steps: (usize, usize),
    lift: f32,
    inside: bool,
}

fn patch(shape: &mut Shape, piece: Patch, color: LinearRgba) {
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

fn whole<'a>(form: &'a dyn Fn(f32, f32) -> Vec3, steps: (usize, usize)) -> Patch<'a> {
    Patch { form, shade: form, u: (0.0, 1.0), v: (0.0, 1.0), steps, lift: 0.0, inside: false }
}

const NOSE: f32 = -2.24;
const TAIL: f32 = 2.14;
/// Radius of the openings for the wheels.
const ARCH: f32 = 0.405;

// Cross-sections of the body: the place along the car, then the way from the sill over the waist, the outer shoulder
// (4) and its ridge (5) down to the bonnet and to the middle of the car.
const HULL: [[f32; 17]; 14] = [
    [-2.24, 0.80, -0.37, 0.83, -0.33, 0.84, -0.28, 0.82, -0.20, 0.70, -0.150, 0.50, -0.135, 0.26, -0.130, 0.0, -0.125],
    [-2.14, 0.86, -0.37, 0.89, -0.29, 0.90, -0.18, 0.87, -0.090, 0.75, -0.035, 0.52, -0.065, 0.27, -0.080, 0.0, -0.075],
    [-1.90, 0.90, -0.37, 0.93, -0.24, 0.955, -0.07, 0.935, 0.085, 0.81, 0.140, 0.55, 0.020, 0.28, -0.015, 0.0, -0.005],
    [-1.62, 0.93, -0.37, 0.97, -0.20, 0.99, 0.04, 0.970, 0.215, 0.83, 0.275, 0.57, 0.140, 0.29, 0.065, 0.0, 0.075],
    [-1.30, 0.94, -0.37, 0.98, -0.18, 1.00, 0.10, 0.980, 0.265, 0.84, 0.325, 0.58, 0.215, 0.30, 0.130, 0.0, 0.140],
    [-0.95, 0.93, -0.37, 0.96, -0.20, 0.985, 0.05, 0.965, 0.225, 0.83, 0.285, 0.59, 0.210, 0.30, 0.185, 0.0, 0.195],
    [-0.50, 0.89, -0.37, 0.88, -0.22, 0.925, 0.00, 0.950, 0.165, 0.83, 0.225, 0.60, 0.230, 0.30, 0.240, 0.0, 0.240],
    [0.10, 0.87, -0.37, 0.85, -0.22, 0.905, 0.02, 0.955, 0.185, 0.85, 0.240, 0.62, 0.250, 0.30, 0.260, 0.0, 0.260],
    [0.60, 0.90, -0.37, 0.90, -0.20, 0.965, 0.06, 1.005, 0.255, 0.87, 0.325, 0.64, 0.280, 0.30, 0.280, 0.0, 0.280],
    [1.00, 0.93, -0.37, 0.97, -0.18, 1.010, 0.12, 1.025, 0.315, 0.88, 0.380, 0.65, 0.300, 0.30, 0.290, 0.0, 0.290],
    [1.35, 0.94, -0.36, 0.98, -0.16, 1.020, 0.14, 1.025, 0.335, 0.88, 0.395, 0.65, 0.310, 0.30, 0.290, 0.0, 0.290],
    [1.75, 0.93, -0.28, 0.97, -0.10, 1.010, 0.15, 1.005, 0.320, 0.87, 0.380, 0.64, 0.310, 0.30, 0.290, 0.0, 0.290],
    [2.05, 0.90, -0.16, 0.94, -0.02, 0.975, 0.16, 0.970, 0.310, 0.85, 0.370, 0.62, 0.345, 0.30, 0.335, 0.0, 0.335],
    [2.14, 0.885, -0.12, 0.92, 0.00, 0.955, 0.16, 0.955, 0.305, 0.84, 0.368, 0.61, 0.360, 0.30, 0.355, 0.0, 0.355],
];
// The cabin and the engine cover behind it, from the foot of the window over the edge of the roof (3) to the middle.
const CABIN: [[f32; 11]; 9] = [
    [-0.98, 0.50, 0.150, 0.46, 0.170, 0.36, 0.185, 0.20, 0.190, 0.0, 0.192],
    [-0.75, 0.56, 0.190, 0.50, 0.240, 0.41, 0.290, 0.22, 0.312, 0.0, 0.318],
    [-0.35, 0.615, 0.210, 0.56, 0.355, 0.46, 0.475, 0.25, 0.512, 0.0, 0.522],
    [0.00, 0.63, 0.220, 0.575, 0.400, 0.475, 0.550, 0.26, 0.592, 0.0, 0.602],
    [0.35, 0.63, 0.230, 0.57, 0.410, 0.465, 0.565, 0.25, 0.608, 0.0, 0.618],
    [0.80, 0.60, 0.250, 0.54, 0.390, 0.43, 0.515, 0.24, 0.560, 0.0, 0.572],
    [1.30, 0.52, 0.260, 0.45, 0.345, 0.35, 0.425, 0.20, 0.462, 0.0, 0.472],
    [1.75, 0.42, 0.270, 0.35, 0.310, 0.27, 0.345, 0.15, 0.362, 0.0, 0.368],
    [2.05, 0.34, 0.310, 0.28, 0.325, 0.20, 0.340, 0.10, 0.346, 0.0, 0.348],
];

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

/// Seen from above, the nose and the tail are round.
fn bow(x: f32, z: f32) -> f32 {
    x * x * (0.30 * (1.0 - smoothstep(NOSE, -1.72, z)) - 0.15 * smoothstep(1.72, TAIL, z))
}

fn hull(u: f32, z: f32) -> Vec3 {
    let p = ring(&curve(&HULL, z), u);
    Vec3::new(p.x, p.y, z + bow(p.x, z))
}

const RIDGE: f32 = 4.0 / 7.0;

/// The body with the wheels cut out: over a wheel the side starts at the opening.
fn cut_hull(u: f32, z: f32) -> Vec3 {
    let mut p = hull(u, z);
    let row = curve(&HULL, z);
    let off = (z.abs() - WHEEL_Z as f32).abs();
    if u < RIDGE && off < ARCH {
        let (sill, ridge) = (row[2], row[10]);
        let low = HUB + (ARCH * ARCH - off * off).sqrt();
        p.y = low + (p.y - sill) / (ridge - sill) * (ridge - low);
    }
    p
}

/// Places along the car, close together where the openings for the wheels start and end. Every fifth is one part.
fn along(v: f32) -> f32 {
    let w = WHEEL_Z as f32;
    let part = ((v * 5.0).floor()).clamp(0.0, 4.0);
    let t = v * 5.0 - part;
    let round = -(t * std::f32::consts::PI).cos() * (ARCH - 1e-4);
    match part as i32 {
        0 => NOSE + (-w - ARCH - NOSE) * t,
        1 => -w + round,
        2 => -w + ARCH + 2.0 * (w - ARCH) * t,
        3 => w + round,
        _ => w + ARCH + (TAIL - w - ARCH) * t,
    }
}

fn cabin(u: f32, z: f32) -> Vec3 {
    let p = ring(&curve(&CABIN, z), u);
    Vec3::new(p.x, p.y, z)
}

/// Where the exhausts end.
pub const EXHAUST: Vec3 = Vec3::new(0.12, 0.045, 2.20);

pub fn car(color: LinearRgba) -> Model {
    let mut m = Model::default();
    let cream = LinearRgba::rgb(0.80, 0.77, 0.70);
    let black = LinearRgba::rgb(0.010, 0.011, 0.013);
    let carbon = LinearRgba::rgb(0.020, 0.021, 0.024);
    let steel = LinearRgba::rgb(0.30, 0.29, 0.28);

    // The body in one piece, on a sill of bare carbon.
    let form = |u: f32, v: f32| cut_hull(u, along(v));
    let shade = |u: f32, v: f32| hull(u, along(v));
    let sill = 0.12;
    patch(&mut m.paint, Patch { shade: &shade, u: (sill, 1.0), ..whole(&form, (44, 100)) }, color);
    patch(&mut m.carbon, Patch { shade: &shade, u: (0.0, sill), ..whole(&form, (4, 100)) }, carbon);
    let on_hull = |u: (f32, f32), v: (f32, f32), steps, lift| Patch { u, v, lift, ..whole(&hull, steps) };
    // The wheel houses.
    for w in [-WHEEL_Z as f32, WHEEL_Z as f32] {
        let house = move |u: f32, v: f32| {
            let a = (v * 1.3 - 0.15) * std::f32::consts::PI;
            Vec3::new(0.74 + 0.235 * u, HUB + a.sin() * (ARCH + 0.004), w - a.cos() * (ARCH + 0.004))
        };
        patch(&mut m.carbon, Patch { inside: true, ..whole(&house, (1, 28)) }, black);
        let lip = move |u: f32, v: f32| {
            let a = v * std::f32::consts::PI;
            let z = w - a.cos() * ARCH;
            let edge = cut_hull(0.0, z.clamp(w - ARCH + 1e-3, w + ARCH - 1e-3));
            Vec3::new(edge.x + 0.006, HUB + a.sin() * (ARCH + 0.022 * u), z)
        };
        patch(&mut m.carbon, Patch { lift: 0.004, ..whole(&lip, (1, 28)) }, carbon);
    }

    // The nose and the tail are closed by dark panels with a painted rim.
    let mouth = |u: f32, v: f32| {
        let p = hull(1.0 - u, NOSE);
        let to = Vec3::new(p.x.min(0.60) * 0.9, -0.275, NOSE + 0.05);
        let mid = p.lerp(to, v);
        Vec3::new(mid.x, mid.y, NOSE + bow(mid.x, NOSE) + if v > 0.2 { 0.05 } else { -0.012 * (v * 5.0 * std::f32::consts::PI).sin() + 0.05 * (v * 5.0) })
    };
    patch(&mut m.paint, Patch { v: (0.0, 0.22), ..whole(&mouth, (40, 6)) }, color);
    patch(&mut m.carbon, Patch { v: (0.2, 1.0), ..whole(&mouth, (40, 5)) }, black);
    for y in [-0.315, -0.265, -0.215] {
        let slat = |u: f32, v: f32| {
            let x = 0.76 * (1.0 - u);
            Vec3::new(x, y + 0.010 * v, NOSE + 0.030 + bow(x, NOSE) + 0.02 * v)
        };
        patch(&mut m.carbon, Patch { lift: 0.0, inside: true, ..whole(&slat, (16, 1)) }, LinearRgba::rgb(0.05, 0.052, 0.056));
    }
    let back = |u: f32, v: f32| {
        let p = hull(u, TAIL);
        let to = Vec3::new(p.x.min(0.80), 0.10, 0.0);
        let mid = p.lerp(to, v);
        let t = (v / 0.16).min(1.0);
        Vec3::new(mid.x, mid.y, TAIL + bow(mid.x, TAIL) + 0.022 * (t * std::f32::consts::PI).sin() - 0.05 * t * t)
    };
    patch(&mut m.paint, Patch { v: (0.0, 0.16), ..whole(&back, (44, 6)) }, color);
    patch(&mut m.carbon, Patch { v: (0.16, 1.0), ..whole(&back, (44, 5)) }, black);

    // Glass all around, then the roof, its long arch and the engine cover over it.
    let on_cabin = |u: (f32, f32), v: (f32, f32), steps, lift| Patch { u, v, lift, ..whole(&cabin, steps) };
    patch(&mut m.glass, on_cabin((0.0, 1.0), (-0.98, 0.86), (20, 40), 0.0), black);
    patch(&mut m.paint, on_cabin((0.0, 1.0), (0.84, 2.05), (20, 26), 0.003), color);
    patch(&mut m.paint, on_cabin((0.42, 0.53), (-0.96, 0.86), (4, 40), 0.005), color);
    patch(&mut m.paint, on_cabin((0.53, 1.0), (0.02, 0.86), (12, 20), 0.005), color);
    for i in 0..6 {
        let z = 0.96 + i as f32 * 0.095;
        patch(&mut m.carbon, on_cabin((0.60, 1.0), (z, z + 0.050), (8, 2), 0.006), black);
    }

    // A stripe from nose to tail with a thin line beside it.
    for (from, to) in [(0.955, 1.0), (0.915, 0.93)] {
        patch(&mut m.paint, on_hull((from, to), (NOSE + 0.02, -0.96), (3, 30), 0.003), cream);
    }
    for (from, to) in [(0.885, 1.0), (0.79, 0.825)] {
        patch(&mut m.paint, on_cabin((from, to), (0.05, 0.93), (4, 20), 0.008), cream);
    }

    // Joints of the doors and the bonnet.
    for z in [-0.72, 0.36] {
        patch(&mut m.carbon, on_hull((0.14, 0.60), (z, z + 0.007), (20, 1), 0.002), black);
    }
    patch(&mut m.carbon, on_hull((0.725, 0.732), (-2.0, -0.95), (1, 24), 0.002), black);
    // Air for the engine goes in behind the doors, and out behind the front wheels.
    let intake = |u: f32, v: f32| hull(0.20 + 0.27 * u, (0.40 + 0.16 * u) + (0.27 - 0.13 * u) * v);
    patch(&mut m.carbon, Patch { lift: 0.004, ..whole(&intake, (10, 8)) }, black);
    let gill = |u: f32, v: f32| hull(0.17 + 0.20 * u, (-0.80 - 0.05 * u) + 0.10 * v - 0.02);
    patch(&mut m.carbon, Patch { lift: 0.004, ..whole(&gill, (8, 3)) }, black);
    for i in 0..4 {
        let z = -1.42 + i as f32 * 0.075;
        patch(&mut m.carbon, on_hull((0.545, 0.66), (z, z + 0.038), (6, 2), 0.004), black);
    }

    // Slim lamps that run back along the shoulders.
    let lamp = |u: f32, v: f32| hull(0.44 + 0.20 * u, -2.10 + 0.10 * u + (0.30 - 0.14 * u) * v);
    patch(&mut m.glass, Patch { lift: 0.004, ..whole(&lamp, (10, 10)) }, black);
    let blade = |u: f32, v: f32| lamp(0.10 + 0.78 * u, 0.12 + 0.16 * v);
    patch(&mut m.head, Patch { lift: 0.008, ..whole(&blade, (10, 2)) }, LinearRgba::WHITE);
    let hook = |u: f32, v: f32| lamp(0.10 + 0.12 * u, 0.12 + 0.70 * v);
    patch(&mut m.head, Patch { lift: 0.008, ..whole(&hook, (2, 8)) }, LinearRgba::WHITE);

    // One line of light across the tail, with hooks at its ends.
    let tail = |x: f32, y: f32| Vec3::new(x, y, TAIL + bow(x, TAIL) - 0.018);
    let bar = |u: f32, v: f32| tail(0.90 * (1.0 - v), 0.232 + 0.026 * u);
    patch(&mut m.tail, whole(&bar, (1, 24)), LinearRgba::WHITE);
    let hooks = |u: f32, v: f32| tail(0.90 - 0.026 * v, 0.095 + 0.14 * u);
    patch(&mut m.tail, whole(&hooks, (4, 1)), LinearRgba::WHITE);

    // The lip under the nose and the floor.
    let plate = |u: f32, v: f32| {
        let x = 0.93 * (1.0 - u);
        Vec3::new(x, -0.385 + 0.010 * (1.0 - v), -2.27 + 0.30 * x * x + v * (0.53 - 0.30 * x * x))
    };
    patch(&mut m.carbon, whole(&plate, (18, 4)), carbon);
    patch(&mut m.carbon, Patch { lift: -0.022, inside: true, ..whole(&plate, (18, 4)) }, carbon);
    let rim = |u: f32, v: f32| plate(u, 0.0) + Vec3::Y * (v - 0.5) * 0.024;
    patch(&mut m.paint, Patch { lift: 0.002, ..whole(&rim, (18, 1)) }, cream);
    m.carbon.cuboid(Transform::from_xyz(0.0, -0.385, 0.0), Vec3::new(1.70, 0.03, 3.4), carbon);
    for s in [-1.0f32, 1.0] {
        m.carbon.cuboid(Transform::from_xyz(s * 0.915, -0.375, 0.0), Vec3::new(0.10, 0.022, 1.74), carbon);
        // Mirrors on thin arms.
        m.carbon.tube(Vec3::new(s * 0.56, 0.30, -0.52), Vec3::new(s * 0.80, 0.375, -0.58), 0.012, carbon);
        m.paint.lathe(Vec3::new(s * 0.84, 0.385, -0.70), Vec3::new(s * 0.84, 0.385, -0.55), &[(0.0, 0.008), (0.25, 0.042), (0.75, 0.060), (1.0, 0.056)], 14, |_| color);
        m.glass.lathe(Vec3::new(s * 0.84, 0.385, -0.552), Vec3::new(s * 0.84, 0.385, -0.545), &[(0.0, 0.053), (1.0, 0.0)], 14, |_| black);
        let end = EXHAUST * Vec3::new(s, 1.0, 1.0);
        m.carbon.lathe(end - Vec3::Z * 0.16, end, &[(0.0, 0.078), (1.0, 0.078), (0.98, 0.062), (0.2, 0.058), (0.21, 0.0)], 22, |k| if k < 2 { steel } else { LinearRgba::rgb(0.003, 0.003, 0.003) });
    }

    // The diffuser rises to the tail.
    let ramp = [Vec3::new(-0.62, -0.38, 1.45), Vec3::new(0.62, -0.38, 1.45), Vec3::new(0.62, -0.115, 2.10), Vec3::new(-0.62, -0.115, 2.10)];
    m.carbon.quad(ramp, carbon);
    m.carbon.quad([ramp[3], ramp[2], ramp[1], ramp[0]], carbon);
    for i in 0..6 {
        let x = -0.61 + i as f32 * 0.244;
        m.carbon.hexa(
            [
                Vec3::new(x - 0.008, -0.235, 2.06), Vec3::new(x + 0.008, -0.235, 2.06), Vec3::new(x + 0.008, -0.385, 1.50), Vec3::new(x - 0.008, -0.385, 1.50),
                Vec3::new(x - 0.008, -0.10, 2.14), Vec3::new(x + 0.008, -0.10, 2.14), Vec3::new(x + 0.008, -0.34, 1.50), Vec3::new(x - 0.008, -0.34, 1.50),
            ],
            carbon,
        );
    }

    // A slim blade over the tail on two fins. It stays below the roof, so it hides nothing from behind.
    let wing = |u: f32, v: f32| {
        let x = 0.90 * (1.0 - u);
        let a = v * std::f32::consts::TAU;
        let back = 0.5 - 0.5 * a.cos();
        let y = 0.040 * back.sqrt() * (1.0 - back) * a.sin().signum() - 0.018 * (1.0 - (2.0 * back - 1.0).powi(2)) + 0.035 * back;
        let drop = 0.10 * smoothstep(0.70, 0.90, x);
        Vec3::new(x, 0.545 + y - drop, 1.86 + 0.25 * back - 0.13 * x * x)
    };
    patch(&mut m.carbon, whole(&wing, (24, 28)), carbon);
    let edge = |u: f32, v: f32| wing(u, 0.5) + Vec3::Y * (0.5 - v) * 0.014 + Vec3::Z * 0.004;
    patch(&mut m.paint, whole(&edge, (24, 1)), cream);
    for s in [-1.0f32, 1.0] {
        let x = s * 0.56;
        m.carbon.hexa(
            [
                Vec3::new(x - 0.009, 0.30, 2.05), Vec3::new(x + 0.009, 0.30, 2.05), Vec3::new(x + 0.009, 0.30, 1.72), Vec3::new(x - 0.009, 0.30, 1.72),
                Vec3::new(x - 0.009, 0.545, 2.02), Vec3::new(x + 0.009, 0.545, 2.02), Vec3::new(x + 0.009, 0.545, 1.86), Vec3::new(x - 0.009, 0.545, 1.86),
            ],
            carbon,
        );
    }
    m
}

pub fn wheel() -> Wheel {
    let mut w = Wheel::default();
    let r = WHEEL_R as f32;
    let axis = |x: f32| Vec3::X * x;
    let rubber = LinearRgba::rgb(0.017, 0.017, 0.018);
    let metal = LinearRgba::rgb(0.20, 0.19, 0.18);
    let edge = rgb(0.90, 0.30, 0.16);
    // From the inner bead over the tread to the outer bead.
    let half = 0.155;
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
    for i in 0..10 {
        let turn = Quat::from_rotation_x(i as f32 / 10.0 * std::f32::consts::TAU);
        for lean in [-0.13f32, 0.13] {
            let v = |x: f32, y: f32, z: f32| turn * Vec3::new(x, y, z + lean * smoothstep(0.05, 0.24, y) * 0.32);
            let (n, f) = (0.013, 0.011);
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
