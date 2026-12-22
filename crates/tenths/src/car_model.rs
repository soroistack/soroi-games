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

/// A piece of a bent surface, `lift` metres above it. `mirror` makes the same piece on the other side of the car.
struct Patch<'a> {
    form: &'a dyn Fn(f32, f32) -> Vec3,
    u: (f32, f32),
    v: (f32, f32),
    steps: (usize, usize),
    lift: f32,
    inside: bool,
}

fn patch(shape: &mut Shape, piece: Patch, color: LinearRgba) {
    let Patch { form, u, v, steps: (nu, nv), lift, inside } = piece;
    for mirror in [false, true] {
        let mut points = Vec::with_capacity((nu + 1) * (nv + 1));
        for j in 0..=nv {
            for i in 0..=nu {
                let i = if mirror != inside { nu - i } else { i };
                let (a, b) = (u.0 + (u.1 - u.0) * i as f32 / nu as f32, v.0 + (v.1 - v.0) * j as f32 / nv as f32);
                let e = 0.004;
                let du = form(a + e, b) - form(a - e, b);
                let dv = form(a, b + e) - form(a, b - e);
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
    Patch { form, u: (0.0, 1.0), v: (0.0, 1.0), steps, lift: 0.0, inside: false }
}

/// Half of a rounded box from its lowest to its highest point: `round` 2 is an ellipse, more is boxier.
fn rib(t: f32, wide: f32, low: f32, high: f32, round: f32) -> (f32, f32) {
    let a = (t.clamp(-0.1, 1.1) - 0.5) * std::f32::consts::PI;
    let power = 2.0 / round;
    let bend = |v: f32| v.signum() * v.abs().powf(power);
    (bend(a.cos().max(0.0)) * wide, (low + high) / 2.0 + bend(a.sin()) * (high - low) / 2.0)
}

fn span(keys: &[[f32; 5]], v: f32) -> [f32; 5] {
    let (from, to) = (keys[0][0], keys[keys.len() - 1][0]);
    curve(keys, from + (to - from) * v)
}

// Along the car, half width, lowest, highest, how boxy.
const TUB: [[f32; 5]; 11] = [
    [-2.30, 0.10, -0.29, -0.21, 2.0],
    [-2.20, 0.34, -0.33, -0.15, 2.3],
    [-1.95, 0.46, -0.35, -0.06, 2.6],
    [-1.45, 0.50, -0.36, 0.05, 2.8],
    [-0.90, 0.56, -0.37, 0.15, 3.0],
    [-0.20, 0.64, -0.37, 0.22, 3.2],
    [0.50, 0.67, -0.37, 0.25, 3.2],
    [1.10, 0.60, -0.36, 0.28, 3.0],
    [1.65, 0.48, -0.30, 0.28, 2.8],
    [2.05, 0.38, -0.20, 0.24, 2.6],
    [2.16, 0.33, -0.14, 0.20, 2.5],
];
const CANOPY: [[f32; 5]; 7] = [
    [-1.00, 0.20, 0.02, 0.135, 2.2],
    [-0.75, 0.36, 0.02, 0.27, 2.2],
    [-0.40, 0.44, 0.02, 0.43, 2.3],
    [-0.05, 0.47, 0.02, 0.525, 2.4],
    [0.30, 0.46, 0.02, 0.555, 2.4],
    [0.62, 0.42, 0.02, 0.545, 2.3],
    [0.80, 0.38, 0.02, 0.530, 2.3],
];
const SPINE: [[f32; 5]; 6] = [
    [0.40, 0.468, 0.02, 0.572, 2.4],
    [0.75, 0.42, 0.02, 0.560, 2.3],
    [1.10, 0.34, 0.05, 0.505, 2.2],
    [1.50, 0.24, 0.10, 0.425, 2.1],
    [1.90, 0.13, 0.15, 0.345, 2.0],
    [2.14, 0.05, 0.18, 0.260, 2.0],
];
const POD: [[f32; 5]; 6] = [
    [-0.66, 0.16, -0.30, 0.05, 3.4],
    [-0.45, 0.20, -0.36, 0.10, 3.4],
    [0.00, 0.235, -0.37, 0.145, 3.4],
    [0.50, 0.24, -0.37, 0.165, 3.4],
    [0.90, 0.21, -0.37, 0.17, 3.2],
    [1.15, 0.16, -0.35, 0.16, 3.0],
];

// Along the car, height of the ridge, half width, lowest point of the skirt.
const FRONT: [[f32; 4]; 9] = [
    [-2.24, -0.235, 0.115, -0.33],
    [-2.12, -0.105, 0.165, -0.35],
    [-1.90, 0.055, 0.19, -0.36],
    [-1.62, 0.215, 0.20, -0.36],
    [-1.32, 0.285, 0.205, -0.36],
    [-1.05, 0.255, 0.205, -0.36],
    [-0.80, 0.165, 0.195, -0.36],
    [-0.55, 0.035, 0.17, -0.36],
    [-0.36, -0.09, 0.13, -0.34],
];
const REAR: [[f32; 4]; 9] = [
    [0.40, 0.00, 0.12, -0.34],
    [0.60, 0.13, 0.17, -0.36],
    [0.88, 0.255, 0.20, -0.36],
    [1.18, 0.325, 0.215, -0.36],
    [1.45, 0.335, 0.215, -0.34],
    [1.75, 0.315, 0.21, -0.28],
    [1.98, 0.280, 0.20, -0.22],
    [2.12, 0.240, 0.19, -0.18],
    [2.17, 0.215, 0.18, -0.15],
];

/// A guard over a wheel, from the bottom of its outer side, where the wheel has its opening, over the ridge to the
/// bottom of its inner side.
fn guard(keys: &[[f32; 4]], wheel: f32, u: f32, v: f32) -> Vec3 {
    let (from, to) = (keys[0][0], keys[keys.len() - 1][0]);
    let z = from + (to - from) * v;
    let [_, ridge, wide, skirt] = curve(keys, z);
    let gap: f32 = 0.415;
    let open = (gap * gap - (z - wheel) * (z - wheel)).max(0.0).sqrt();
    let low = if open > 0.0 { skirt.max(HUB + open - 0.02) } else { skirt };
    let a = (0.5 - u.clamp(-0.05, 1.05)) * std::f32::consts::PI;
    let bend = |v: f32, p: f32| v.signum() * v.abs().powf(p);
    let x = bend(a.sin(), 0.62) * wide;
    let bottom = if u < 0.5 { low } else { skirt };
    let y = bottom + (ridge - bottom) * bend(a.cos().max(0.0), 0.50);
    // The outer side leans in a little towards its foot, and the ridge sits a bit outwards.
    let lean = 0.03 * (1.0 - smoothstep(-0.35, 0.2, y)) * a.sin();
    Vec3::new(0.835 + x - lean + 0.02 * a.cos(), y, z)
}

pub fn car() -> Model {
    let mut m = Model::default();
    let red = LinearRgba::rgb(0.52, 0.014, 0.010);
    let cream = LinearRgba::rgb(0.78, 0.74, 0.66);
    let black = LinearRgba::rgb(0.012, 0.013, 0.015);
    let carbon = LinearRgba::rgb(0.020, 0.021, 0.024);
    let grey = LinearRgba::rgb(0.10, 0.105, 0.11);

    let round = |keys: &'static [[f32; 5]], middle: f32| {
        move |u: f32, v: f32| {
            let [z, wide, low, high, box_] = span(keys, v);
            let (x, y) = rib(u, wide, low, high, box_);
            Vec3::new(middle + x, y, z)
        }
    };
    let tub = round(&TUB, 0.0);
    let canopy = round(&CANOPY, 0.0);
    let spine = round(&SPINE, 0.0);

    // The lower third is bare carbon, the rest is painted.
    patch(&mut m.paint, Patch { u: (0.36, 1.0), ..whole(&tub, (18, 60)) }, red);
    patch(&mut m.carbon, Patch { u: (0.0, 0.36), ..whole(&tub, (8, 60)) }, carbon);
    patch(&mut m.paint, Patch { u: (0.875, 1.0), v: (0.04, 0.34), lift: 0.003, ..whole(&tub, (5, 30)) }, cream);
    patch(&mut m.glass, whole(&canopy, (22, 34)), black);
    patch(&mut m.paint, whole(&spine, (18, 30)), red);
    patch(&mut m.paint, Patch { u: (0.885, 1.0), v: (0.02, 0.9), lift: 0.003, ..whole(&spine, (5, 24)) }, cream);
    // A frame around the glass, and an opening for air behind it.
    patch(&mut m.carbon, Patch { u: (0.0, 1.0), v: (0.785, 0.80), lift: 0.004, ..whole(&canopy, (22, 2)) }, carbon);

    for (keys, side) in [(&POD, 1.0f32)] {
        // A full rounded box beside the tub: its outer half, then its inner one.
        let outer = move |u: f32, v: f32| {
            let [z, wide, low, high, box_] = span(keys, v);
            let (x, y) = rib(u, wide, low, high, box_);
            Vec3::new(side * 0.70 + x, y, z)
        };
        patch(&mut m.paint, Patch { u: (0.42, 1.0), ..whole(&outer, (14, 30)) }, red);
        patch(&mut m.carbon, Patch { u: (0.0, 0.42), ..whole(&outer, (8, 30)) }, carbon);
        patch(&mut m.paint, Patch { u: (0.45, 0.50), v: (0.05, 1.0), lift: 0.003, ..whole(&outer, (3, 26)) }, cream);
        for s in [-1.0f32, 1.0] {
            let x = s * 0.70;
            m.carbon.quad(
                [Vec3::new(x - 0.13, -0.27, -0.665), Vec3::new(x - 0.13, 0.03, -0.665), Vec3::new(x + 0.13, 0.03, -0.665), Vec3::new(x + 0.13, -0.27, -0.665)],
                LinearRgba::rgb(0.002, 0.002, 0.002),
            );
            // The top of the pod runs on to the tub.
            m.paint.cuboid(Transform::from_xyz(s * 0.62, 0.05, 0.25), Vec3::new(0.24, 0.17, 1.6), red);
        }
    }

    for (keys, wheel, front) in [(&FRONT, -WHEEL_Z as f32, true), (&REAR, WHEEL_Z as f32, false)] {
        let form = move |u: f32, v: f32| guard(keys, wheel, u, v);
        patch(&mut m.paint, whole(&form, (22, 64)), red);
        patch(&mut m.carbon, Patch { lift: -0.012, inside: true, ..whole(&form, (16, 64)) }, black);
        // A cream line along the ridge.
        patch(&mut m.paint, Patch { u: (0.345, 0.40), v: (0.30, 1.0), lift: 0.003, ..whole(&form, (3, 40)) }, if front { cream } else { red });
        // Slots that let the air out over the wheel.
        for i in 0..4 {
            let v = (if front { 0.52 } else { 0.44 }) + i as f32 * 0.026;
            patch(&mut m.carbon, Patch { u: (0.44, 0.64), v: (v, v + 0.013), lift: 0.003, ..whole(&form, (6, 1)) }, black);
        }
        if front {
            patch(&mut m.glass, Patch { u: (0.20, 0.67), v: (0.075, 0.235), lift: 0.004, ..whole(&form, (12, 8)) }, black);
            for i in 0..3 {
                let v = 0.105 + i as f32 * 0.042;
                patch(&mut m.head, Patch { u: (0.26, 0.60), v: (v, v + 0.013), lift: 0.008, ..whole(&form, (10, 1)) }, LinearRgba::WHITE);
            }
        }
    }

    // Nose plate with its small fins.
    let plate = |u: f32, v: f32| {
        let x = 1.0 - u;
        let front = -2.40 + 0.20 * x.abs().powf(2.6);
        Vec3::new(x, -0.375 + 0.012 * (1.0 - v), front + v * (0.62 - 0.2 * x.abs().powf(2.6)))
    };
    patch(&mut m.carbon, whole(&plate, (18, 4)), carbon);
    patch(&mut m.carbon, Patch { lift: -0.022, inside: true, ..whole(&plate, (18, 4)) }, carbon);
    let rim = |u: f32, v: f32| plate(u, 0.0) + Vec3::Y * (v - 0.5) * 0.026;
    patch(&mut m.paint, Patch { lift: 0.002, ..whole(&rim, (18, 1)) }, cream);
    m.carbon.cuboid(Transform::from_xyz(0.0, -0.385, 0.0), Vec3::new(1.72, 0.03, 3.4), carbon);

    for s in [-1.0f32, 1.0] {
        let tilt = Quat::from_rotation_z(s * 0.12) * Quat::from_rotation_x(0.30);
        m.carbon.cuboid(Transform::from_xyz(s * 1.03, -0.16, -1.98).with_rotation(tilt), Vec3::new(0.16, 0.012, 0.30), carbon);
        m.carbon.cuboid(Transform::from_xyz(s * 1.01, -0.345, 0.25), Vec3::new(0.10, 0.05, 1.7), carbon);
        // Mirrors.
        m.carbon.tube(Vec3::new(s * 0.40, 0.30, -0.52), Vec3::new(s * 0.70, 0.40, -0.60), 0.013, carbon);
        m.paint.lathe(Vec3::new(s * 0.72, 0.41, -0.70), Vec3::new(s * 0.72, 0.41, -0.54), &[(0.0, 0.01), (0.25, 0.055), (0.75, 0.075), (1.0, 0.07)], 14, |_| red);
        m.glass.lathe(Vec3::new(s * 0.72, 0.41, -0.545), Vec3::new(s * 0.72, 0.41, -0.535), &[(0.0, 0.066), (1.0, 0.0)], 14, |_| grey);
        // Exhausts.
        let pipe = Vec3::new(s * 0.17, 0.065, 2.11);
        m.carbon.lathe(pipe, pipe + Vec3::Z * 0.17, &[(0.0, 0.075), (1.0, 0.075), (0.98, 0.058), (0.2, 0.055)], 18, |k| if k < 2 { LinearRgba::rgb(0.30, 0.29, 0.28) } else { LinearRgba::rgb(0.004, 0.004, 0.004) });
        // The outer end of each rear light turns down along the guard.
        m.tail.cuboid(Transform::from_xyz(s * 0.985, 0.075, 2.205), Vec3::new(0.034, 0.17, 0.03), LinearRgba::WHITE);
    }

    // The back: a dark panel, the light bar and the fins of the diffuser.
    m.carbon.cuboid(Transform::from_xyz(0.0, 0.065, 2.14), Vec3::new(2.05, 0.23, 0.10), black);
    for i in 0..9 {
        // Ribs of the grille between the lights.
        let y = -0.020 + i as f32 * 0.0165;
        m.carbon.cuboid(Transform::from_xyz(0.0, y, 2.192), Vec3::new(1.86, 0.005, 0.016), grey);
    }
    m.carbon.cuboid(Transform::from_xyz(0.0, 0.192, 2.13), Vec3::new(2.06, 0.034, 0.21), carbon);
    m.tail.cuboid(Transform::from_xyz(0.0, 0.150, 2.215), Vec3::new(1.90, 0.030, 0.03), LinearRgba::WHITE);
    let ramp = [Vec3::new(-0.70, -0.37, 1.45), Vec3::new(0.70, -0.37, 1.45), Vec3::new(0.90, -0.055, 2.20), Vec3::new(-0.90, -0.055, 2.20)];
    m.carbon.quad(ramp, carbon);
    m.carbon.quad([ramp[3], ramp[2], ramp[1], ramp[0]], carbon);
    for i in 0..6 {
        let x = -0.60 + i as f32 * 0.24;
        let end = if i == 0 || i == 5 { 0.05 } else { 0.0 };
        m.carbon.hexa(
            [
                Vec3::new(x - 0.008, -0.30 - end, 2.10), Vec3::new(x + 0.008, -0.30 - end, 2.10), Vec3::new(x + 0.008, -0.38, 1.50), Vec3::new(x - 0.008, -0.38, 1.50),
                Vec3::new(x - 0.008, -0.05, 2.20), Vec3::new(x + 0.008, -0.05, 2.20), Vec3::new(x + 0.008, -0.33, 1.50), Vec3::new(x - 0.008, -0.33, 1.50),
            ],
            carbon,
        );
    }

    // Fin from the roof to the wing.
    {
        let fin = [(0.75, 0.53), (1.15, 0.665), (1.90, 0.70), (2.10, 0.66), (2.05, 0.24), (1.2, 0.30)];
        let v = |i: usize, x: f32| Vec3::new(x, fin[i].1, fin[i].0);
        for i in 1..5 {
            m.paint.triangle([v(0, 0.010), v(i, 0.010), v(i + 1, 0.010)], red);
            m.paint.triangle([v(0, -0.010), v(i + 1, -0.010), v(i, -0.010)], red);
        }
        m.paint.quad([v(0, -0.010), v(0, 0.010), v(1, 0.010), v(1, -0.010)], red);
        m.paint.quad([v(1, -0.010), v(1, 0.010), v(2, 0.010), v(2, -0.010)], red);
    }
    // The wing hangs from two necks. Its outline is round in front and thin behind.
    let foil = |z: f32, y: f32, long: f32, tilt: f32| {
        move |u: f32, v: f32| {
            let a = v * std::f32::consts::TAU;
            let along = 0.5 - 0.5 * a.cos();
            let thick = 0.055 * along.sqrt() * (1.0 - along) * a.sin().signum();
            let camber = -0.07 * (1.0 - (2.0 * along - 1.0).powi(2));
            let (z0, y0) = ((along - 0.5) * long, (thick * 1.4 + camber) * long / 0.4);
            Vec3::new((1.0 - u) * 0.97, y + y0 * tilt.cos() + z0 * tilt.sin(), z + z0 * tilt.cos() - y0 * tilt.sin())
        }
    };
    let (main, flap) = (foil(1.92, 0.74, 0.40, 0.12), foil(2.17, 0.825, 0.17, 0.55));
    patch(&mut m.paint, whole(&main, (6, 28)), cream);
    patch(&mut m.carbon, whole(&flap, (6, 20)), carbon);
    for s in [-1.0f32, 1.0] {
        let end = [(1.66, 0.60), (1.70, 0.86), (2.02, 0.92), (2.30, 0.92), (2.30, 0.74), (2.16, 0.56), (1.80, 0.54)];
        let v = |i: usize, x: f32| Vec3::new(s * x, end[i].1, end[i].0);
        for i in 1..6 {
            let (a, b) = if s > 0.0 { (i, i + 1) } else { (i + 1, i) };
            m.paint.triangle([v(0, 0.985), v(a, 0.985), v(b, 0.985)], red);
            m.paint.triangle([v(0, 0.967), v(b, 0.967), v(a, 0.967)], cream);
        }
        for i in 0..7 {
            let j = (i + 1) % 7;
            let q = [v(i, 0.967), v(i, 0.985), v(j, 0.985), v(j, 0.967)];
            m.paint.quad(if s < 0.0 { q } else { [q[3], q[2], q[1], q[0]] }, red);
        }
        let neck = [Vec3::new(s * 0.30, 0.20, 1.78), Vec3::new(s * 0.30, 0.58, 1.70), Vec3::new(s * 0.30, 0.84, 1.76), Vec3::new(s * 0.30, 0.83, 1.90)];
        for pair in neck.windows(2) {
            let at = (pair[0] + pair[1]) / 2.0;
            let turn = Quat::from_rotation_arc(Vec3::Y, (pair[1] - pair[0]).normalize());
            m.carbon.cuboid(Transform::from_translation(at).with_rotation(turn), Vec3::new(0.022, pair[0].distance(pair[1]) + 0.02, 0.10), carbon);
        }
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
