//! The one who drives, in pieces that move: a helmet, a suit with belts, sleeves and gloves that hold the wheel.

use bevy::prelude::*;

use super::Stuff::*;
use super::*;
use crate::driver::Limb;

const SUIT: LinearRgba = LinearRgba::rgb(0.050, 0.055, 0.068);
const PALE: LinearRgba = LinearRgba::rgb(0.42, 0.42, 0.40);
const RED: LinearRgba = LinearRgba::rgb(0.45, 0.05, 0.03);
const GLOVE: LinearRgba = LinearRgba::rgb(0.32, 0.035, 0.022);
const SOLE: LinearRgba = LinearRgba::rgb(0.015, 0.015, 0.017);

/// From the shoulder to the elbow, and on to the wrist.
pub const ARM: (f32, f32) = (0.27, 0.25);
/// In the right hand, with the rim through its middle along y: where the arm ends and where the fingers start.
pub const WRIST: Vec3 = Vec3::new(0.030, -0.016, 0.062);
pub const KNUCKLES: Vec3 = Vec3::new(0.040, 0.0, -0.010);

pub fn limbs(design: usize) -> Vec<(Limb, Clay)> {
    let (upper, lower, hand, fingers) = (upper(), lower(), hand(), fingers());
    vec![
        (Limb::Head, helmet()),
        (Limb::Chest, chest(design)),
        (Limb::Legs, legs()),
        (Limb::Steering, cockpit::steering(design)),
        (Limb::Upper(-1.0), mirrored(&upper)),
        (Limb::Upper(1.0), upper),
        (Limb::Lower(-1.0), mirrored(&lower)),
        (Limb::Lower(1.0), lower),
        (Limb::Hand(-1.0), mirrored(&hand)),
        (Limb::Hand(1.0), hand),
        (Limb::Fingers(-1.0), mirrored(&fingers)),
        (Limb::Fingers(1.0), fingers),
    ]
}

fn mirrored(clay: &Clay) -> Clay {
    Clay(std::array::from_fn(|i| clay.0[i].mirrored()))
}

/// The same on both sides.
fn both(to: &mut Shape, half: Shape) {
    to.add(half.mirrored(), Transform::IDENTITY);
    to.add(half, Transform::IDENTITY);
}

/// A bent surface over the unit square, seen from where u goes right and v goes up. The colour knows the place and v.
fn sheet(to: &mut Shape, (nu, nv): (usize, usize), form: &dyn Fn(f32, f32) -> Vec3, color: &dyn Fn(Vec3, f32) -> LinearRgba) {
    let e = 0.004;
    let mut points = Vec::with_capacity((nu + 1) * (nv + 1));
    for j in 0..=nv {
        for i in 0..=nu {
            let (u, v) = (i as f32 / nu as f32, j as f32 / nv as f32);
            // A little off the ends, where a round thing shuts to a point.
            let w = v.clamp(0.02, 0.98);
            let n = (form(u + e, w) - form(u - e, w)).cross(form(u, w + e) - form(u, w - e)).normalize_or(Vec3::Y);
            let p = form(u, v);
            points.push((p, n, color(p, v), Vec2::ZERO));
        }
    }
    to.net(&points, nu + 1, |_| true);
}

/// A smooth way through some places.
fn way(points: &[Vec3], t: f32) -> Vec3 {
    let last = points.len() - 1;
    let t = t.clamp(0.0, 1.0) * last as f32;
    let i = (t as usize).min(last - 1);
    let t = t - i as f32;
    let (a, b) = (points[i], points[i + 1]);
    let (m0, m1) = ((b - points[i.saturating_sub(1)]) / 2.0, (points[(i + 2).min(last)] - a) / 2.0);
    let (t2, t3) = (t * t, t * t * t);
    a * (2.0 * t3 - 3.0 * t2 + 1.0) + m0 * (t3 - 2.0 * t2 + t) + b * (3.0 * t2 - 2.0 * t3) + m1 * (t3 - t2)
}

/// A bent sausage. `side` must not lie along the way.
fn hose(to: &mut Shape, steps: (usize, usize), points: &[Vec3], side: Vec3, radius: (f32, f32), color: LinearRgba) {
    let form = |u: f32, v: f32| {
        let along = (way(points, v + 0.01) - way(points, v - 0.01)).normalize_or(Vec3::NEG_Z);
        let a = along.cross(side).normalize_or(Vec3::Y);
        let b = a.cross(along);
        let end = 1.0 - (v.min(1.0 - v) / 0.13).clamp(0.0, 1.0);
        let turn = -u * std::f32::consts::TAU;
        way(points, v) + (a * turn.cos() + b * turn.sin()) * (radius.0 + (radius.1 - radius.0) * v) * (1.0 - end * end).sqrt()
    };
    sheet(to, steps, &form, &|_, _| color);
}

fn egg(to: &mut Shape, at: Vec3, size: Vec3, color: LinearRgba) {
    let form = |u: f32, v: f32| {
        let (a, b) = (-u * std::f32::consts::TAU, v * std::f32::consts::PI);
        at + Vec3::new(b.sin() * a.cos(), -b.cos(), b.sin() * a.sin()) * size
    };
    sheet(to, (10, 6), &form, &|_, _| color);
}

/// A flat band: half its width to each side of the way.
fn band(to: &mut Shape, points: &[Vec3], half: Vec3, count: usize, color: LinearRgba) {
    sheet(to, (1, count), &|u, v| way(points, v) + half * (u * 2.0 - 1.0), &|_, _| color);
}

/// The helmet from the edge below to the crown: height, half the width, how far to the front and to the back.
const SHELL: [[f32; 5]; 11] = [
    [0.0, -0.112, 0.078, 0.118, 0.080],
    [0.1, -0.126, 0.092, 0.139, 0.096],
    [0.2, -0.110, 0.105, 0.154, 0.110],
    [0.3, -0.075, 0.115, 0.161, 0.124],
    [0.4, -0.040, 0.120, 0.156, 0.136],
    [0.5, 0.000, 0.1215, 0.147, 0.147],
    [0.6, 0.045, 0.119, 0.135, 0.150],
    [0.7, 0.085, 0.106, 0.112, 0.139],
    [0.8, 0.118, 0.079, 0.078, 0.107],
    [0.9, 0.138, 0.043, 0.041, 0.059],
    [1.0, 0.145, 0.000, 0.000, 0.000],
];

/// A spot on the helmet, `a` from the front over the left to the back.
fn shell(a: f32, s: f32) -> Vec3 {
    let [_, y, wide, front, back] = curve(&SHELL, s);
    let (sin, cos) = a.sin_cos();
    Vec3::new(-sin * wide, y, -cos * if cos > 0.0 { front } else { back })
}

fn over(a: f32, s: f32, lift: f32) -> Vec3 {
    let e = 0.01;
    let n = (shell(a + e, s) - shell(a - e, s)).cross(shell(a, s + e) - shell(a, s - e)).normalize_or(Vec3::Y);
    shell(a, s) + n * lift
}

/// Around its middle, looks along -z. The neck goes with it.
fn helmet() -> Clay {
    let pi = std::f32::consts::PI;
    let mut m = Clay::default();
    // The shader changes to the second colour where red falls below a half: a band over the top and a sweep to the back.
    let paint = |p: Vec3, _: f32| {
        let sweep = p.y + 0.045 - 0.28 * p.z;
        let d = if p.z < 0.0 && p.y < 0.05 { sweep } else { sweep.min(p.x.abs() - 0.026) };
        let k = (0.5 + d * 15.0).clamp(0.0, 1.0);
        LinearRgba::rgb(k, k, k)
    };
    sheet(&mut m[Helmet], (40, 24), &|u, v| shell(u * 2.0 * pi, v), &paint);

    let reach = 1.42;
    let edge = |a: f32, high: bool| {
        let k = (a / reach).powi(2);
        if high { 0.655 - 0.045 * k } else { 0.385 + 0.05 * k }
    };
    let strip = |from: (bool, f32), to: (bool, f32), lift: f32| {
        move |u: f32, v: f32| {
            let a = (u * 2.0 - 1.0) * reach;
            let (low, high) = (edge(a, from.0) + from.1, edge(a, to.0) + to.1);
            over(a, low + (high - low) * v, lift)
        }
    };
    sheet(&mut m[Chrome], (20, 6), &strip((false, 0.0), (true, 0.0), 0.0065), &|_, _| LinearRgba::rgb(0.11, 0.080, 0.052));
    // A strip against the sun, then rubber around the opening.
    sheet(&mut m[Helmet], (20, 1), &strip((true, -0.050), (true, 0.0), 0.0078), &|_, _| LinearRgba::BLACK);
    for high in [false, true] {
        sheet(&mut m[Trim], (20, 2), &strip((high, -0.016), (high, 0.016), if high { 0.0085 } else { 0.0075 }), &|_, _| BLACK);
    }
    // The tabs of the films that he tears off.
    for (a, color) in [(1.10f32, PALE), (1.16, RED)] {
        let at = over(a, 0.52, 0.010);
        m[Trim].cuboid(Transform::from_translation(at).with_rotation(Quat::from_rotation_y(a)), Vec3::new(0.012, 0.016, 0.003), color);
    }
    for s in [-1.0f32, 1.0] {
        // Air for the mouth and the brow.
        for (a, b, low, high) in [(0.06f32, 0.40f32, 0.225f32, 0.262f32), (0.08, 0.34, 0.290, 0.322), (0.16, 0.42, 0.735, 0.762)] {
            let slot = |u: f32, v: f32| over(s * (a + (b - a) * if s > 0.0 { u } else { 1.0 - u }), low + (high - low) * v, 0.0012);
            sheet(&mut m[Trim], (4, 1), &slot, &|_, _| DARK);
            let lip = |u: f32, v: f32| slot(u, 1.0 + v * 0.35) + Vec3::NEG_Z * 0.004 * (1.0 - v);
            sheet(&mut m[Trim], (4, 1), &lip, &|_, _| BLACK);
        }
        m[Metal].lathe(Vec3::new(s * 0.114, 0.004, -0.012), Vec3::new(s * 0.131, 0.004, -0.012), &[(0.0, 0.021), (0.75, 0.019), (1.0, 0.012), (1.0, 0.0)], 12, |_| STEEL);
        let post = shell(s * 2.0, 0.24);
        m[Metal].lathe(post * Vec3::new(0.97, 1.0, 0.97), post * Vec3::new(1.07, 1.0, 1.07), &[(0.0, 0.007), (0.8, 0.007), (1.0, 0.0)], 8, |_| STEEL);
    }
    // The tail that keeps it calm in the wind.
    let tail = |u: f32, v: f32| {
        let k = u * 2.0 - 1.0;
        let a = pi + k * 0.80;
        let tip = shell(a, 0.70) + Vec3::new(0.0, 0.006, 0.038 * (1.0 - k * k));
        if v < 0.5 { shell(a, 0.60).lerp(tip, v * 2.0) } else { tip.lerp(shell(a, 0.86), v * 2.0 - 1.0) }
    };
    sheet(&mut m[Helmet], (14, 6), &tail, &|_, _| LinearRgba::BLACK);
    m[Cloth].lathe(Vec3::new(0.0, -0.215, 0.040), Vec3::new(0.0, -0.085, 0.015), &[(0.0, 0.074), (0.4, 0.066), (0.6, 0.068), (1.0, 0.064)], 14, |_| SOLE);
    m
}

/// The body in slices from the hip to the collar: half the width, how deep to the front and to the back.
const TORSO: [[f32; 4]; 9] = [
    [-0.12, 0.140, 0.090, 0.085],
    [0.00, 0.166, 0.112, 0.094],
    [0.25, 0.152, 0.106, 0.090],
    [0.50, 0.164, 0.110, 0.094],
    [0.72, 0.186, 0.120, 0.098],
    [0.86, 0.194, 0.106, 0.098],
    [0.95, 0.165, 0.080, 0.088],
    [1.02, 0.094, 0.066, 0.074],
    [1.07, 0.080, 0.062, 0.066],
];
const ROUND: f32 = 2.5;

/// Around the hip.
fn chest(design: usize) -> Clay {
    let mut m = Clay::default();
    let top = DRIVER[design] + Vec3::new(0.0, -0.17, 0.04) - cockpit::hip(design);
    let body = |u: f32, v: f32| {
        let t = -0.12 + 1.19 * v;
        let [_, wide, front, back] = curve(&TORSO, t);
        let (sin, cos) = (u * std::f32::consts::TAU).sin_cos();
        // The cloth folds where he sits.
        let fold = 0.004 * (t * 44.0 + sin * 2.0).sin() * (1.0 - smoothstep(0.30, 0.62, t));
        let round = |x: f32| x.signum() * x.abs().powf(2.0 / ROUND);
        Vec3::new(0.0, top.y * t, top.z * t) - Vec3::new(round(sin) * (wide + fold), 0.0, round(cos) * (if cos > 0.0 { front } else { back } + fold))
    };
    let color = |p: Vec3, _: f32| {
        let t = p.y / top.y;
        if t > 1.03 {
            RED
        } else if t > 0.80 {
            PALE
        } else if t > 0.755 {
            RED
        } else {
            SUIT
        }
    };
    sheet(&mut m[Cloth], (28, 24), &body, &color);

    // On the front of the body.
    let on = |x: f32, t: f32, lift: f32| {
        let [_, wide, front, _] = curve(&TORSO, t);
        Vec3::new(x, top.y * t, top.z * t - front * (1.0 - (x / wide).abs().min(1.0).powf(ROUND)).powf(1.0 / ROUND) - lift)
    };
    let path = |lift: f32| {
        [
            Vec3::new(0.090, top.y - 0.035, top.z + 0.115),
            Vec3::new(0.086, top.y + 0.010 + lift, top.z + 0.020),
            on(0.084, 0.93, lift),
            on(0.078, 0.78, lift),
            on(0.062, 0.60, lift),
            on(0.028, 0.42, lift),
        ]
    };
    let mut belts = Shape::default();
    band(&mut belts, &path(0.017), Vec3::X * 0.024, 16, RED);
    band(&mut belts, &[on(0.020, 0.40, 0.012), on(0.090, 0.27, 0.012), on(0.140, 0.12, 0.014), Vec3::new(0.172, 0.0, 0.0)], Vec3::new(0.008, 0.024, 0.0), 10, RED);
    both(&mut m[Cloth], belts);
    let buckle = on(0.0, 0.41, 0.0);
    m[Metal].lathe(buckle, buckle - Vec3::Z * 0.026, &[(0.0, 0.034), (0.7, 0.032), (1.0, 0.024), (1.0, 0.0)], 14, |_| STEEL);

    // The yoke that holds the head in a crash: two legs under the belts and a collar behind the helmet.
    let mut legs = Shape::default();
    band(&mut legs, &path(0.010)[1..5], Vec3::X * 0.034, 10, CARBON);
    both(&mut m[Carbon], legs);
    for inner in [false, true] {
        let collar = |u: f32, v: f32| {
            let k = if inner { 1.0 - u * 2.0 } else { u * 2.0 - 1.0 };
            let a = std::f32::consts::PI + k * 1.75;
            let r = 0.104 + 0.014 * v - if inner { 0.007 } else { 0.0 };
            Vec3::new(-a.sin() * r, top.y - 0.012 + v * (0.068 - 0.040 * k * k), top.z - a.cos() * r)
        };
        sheet(&mut m[Carbon], (18, 2), &collar, &|_, _| CARBON);
    }
    m
}

/// Around the hip. The feet stay on the pedals.
fn legs() -> Clay {
    let mut m = Clay::default();
    let mut leg = Shape::default();
    let knee = Vec3::new(0.125, 0.125, -0.44);
    hose(&mut leg, (10, 8), &[Vec3::new(0.085, 0.0, 0.03), Vec3::new(0.115, 0.055, -0.20), knee], Vec3::X, (0.088, 0.064), SUIT);
    hose(&mut leg, (10, 7), &[knee + Vec3::Z * 0.03, Vec3::new(0.115, 0.05, -0.62), Vec3::new(0.10, -0.03, -0.80)], Vec3::X, (0.064, 0.044), SUIT);
    egg(&mut leg, Vec3::new(0.10, -0.035, -0.84), Vec3::new(0.042, 0.048, 0.095), SOLE);
    both(&mut m[Cloth], leg);
    m
}

/// A sleeve from the origin along -z, its outer side up, round at both ends.
fn sleeve(to: &mut Shape, long: f32, radius: (f32, f32), color: &dyn Fn(Vec3, f32) -> LinearRgba) {
    let form = |u: f32, v: f32| {
        let turn = -u * std::f32::consts::TAU;
        let z = -radius.0 * 0.95 + (long + (radius.0 + radius.1) * 0.95) * v;
        let t = (z / long).clamp(0.0, 1.0);
        let r = radius.0 + (radius.1 - radius.0) * t;
        let end = ((-z).max(z - long) / r).clamp(0.0, 1.0);
        // More folds on the inner side, where the arm bends.
        let fold = 0.0032 * (z * 150.0 + turn.cos() * 1.6).sin() * (0.65 - 0.55 * turn.sin()) * (1.0 - end);
        Vec3::new(turn.cos(), turn.sin(), 0.0) * (r + fold) * (1.0 - end * end).sqrt() - Vec3::Z * z
    };
    sheet(to, (12, 20), &form, color);
}

fn upper() -> Clay {
    let mut m = Clay::default();
    sleeve(&mut m[Cloth], ARM.0, (0.064, 0.046), &|p, _| if p.z > -0.075 { PALE } else if p.z > -0.095 { RED } else { SUIT });
    m
}

fn lower() -> Clay {
    let mut m = Clay::default();
    sleeve(&mut m[Cloth], ARM.1, (0.047, 0.031), &|_, _| SUIT);
    // The long cuff of the glove goes over the sleeve.
    let cuff = [(0.0, 0.036), (0.0, 0.0445), (0.10, 0.0455), (0.20, 0.0430), (0.85, 0.0355), (1.0, 0.033)];
    m[Cloth].lathe(Vec3::NEG_Z * (ARM.1 - 0.095), Vec3::NEG_Z * (ARM.1 + 0.004), &cuff, 14, |k| if k < 3 { PALE } else { GLOVE });
    m
}

/// The palm and the thumb of the right hand.
fn hand() -> Clay {
    let mut m = Clay::default();
    let to = &mut m[Cloth];
    egg(to, Vec3::new(0.036, -0.001, 0.020), Vec3::new(0.0175, 0.043, 0.043), GLOVE);
    egg(to, WRIST, Vec3::splat(0.0335), GLOVE);
    egg(to, Vec3::new(0.047, 0.001, 0.002), Vec3::new(0.0095, 0.037, 0.018), PALE);
    let thumb = [Vec3::new(0.032, 0.014, 0.034), Vec3::new(0.020, 0.032, 0.037), Vec3::new(0.004, 0.043, 0.031), Vec3::new(-0.013, 0.050, 0.023)];
    hose(to, (8, 9), &thumb, Vec3::Z, (0.0140, 0.0105), GLOVE);
    m
}

/// Four fingers around the rim, made around the knuckles.
fn fingers() -> Clay {
    let mut m = Clay::default();
    for (y, r) in [(0.030f32, 0.0104f32), (0.0105, 0.0108), (-0.0090, 0.0104), (-0.0275, 0.0092)] {
        let curl = [(0.040f32, -0.002f32), (0.032, -0.024), (0.0075, -0.0285), (-0.0140, -0.0230), (-0.0260, -0.0070), (-0.0245, 0.0085)];
        let points = curl.map(|(x, z)| Vec3::new(x, y, z) - KNUCKLES);
        hose(&mut m[Cloth], (7, 10), &points, Vec3::Y, (r * 1.06, r * 0.92), GLOVE);
    }
    m
}
