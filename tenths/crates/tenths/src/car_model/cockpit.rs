//! The inside of a car. The one who drives it is in `driver.rs`.

use bevy::prelude::*;

use super::Stuff::*;
use super::*;

/// Where the driver's head is.
pub const DRIVER: [Vec3; CARS] = [
    Vec3::new(-0.30, 0.385, 0.18), Vec3::new(0.0, 0.36, 0.10), Vec3::new(-0.36, 0.545, 0.34), Vec3::new(-0.30, 0.47, 0.56),
    Vec3::new(0.0, 0.415, 0.10), Vec3::new(-0.34, 0.495, 0.40), Vec3::new(-0.34, 0.505, 0.18), Vec3::new(-0.27, 0.425, 0.22),
];

const SEAT: LinearRgba = LinearRgba::rgb(0.036, 0.036, 0.040);
/// Leather on the board and suede on the steering wheel.
pub const HIDE: LinearRgba = LinearRgba::rgb(0.026, 0.025, 0.025);
const STRAP: LinearRgba = LinearRgba::rgb(0.42, 0.035, 0.025);

pub fn shoulder(design: usize, side: f32) -> Vec3 {
    DRIVER[design] + Vec3::new(side * 0.185, -0.235, 0.03)
}

/// The middle of the steering wheel and how far it leans back.
pub fn steering_at(design: usize) -> Transform {
    let reach = if open(design) { Vec3::new(0.0, -0.17, -0.40) } else { Vec3::new(0.0, -0.265, -0.43) };
    Transform::from_translation(DRIVER[design] + reach).with_rotation(Quat::from_rotation_x(-0.38))
}

/// A spot on the rim of the steering wheel, `a` from the right against the clock. Flat below, and above in the open car.
pub fn rim(design: usize, a: f32) -> Vec3 {
    let r = 0.148;
    Vec3::new(a.cos() * r, (a.sin() * r).clamp(-r * 0.80, if open(design) { r * 0.62 } else { r }), 0.0)
}

fn floor(design: usize) -> f32 {
    if open(design) { -0.30 } else { -0.36 }
}

/// The knob of the gear lever. The open car has none.
pub fn lever(design: usize) -> Vec3 {
    Vec3::new(-0.01, floor(design) + 0.375, steering_at(design).translation.z + 0.06)
}

/// What the driver sits on, and turns around when he leans.
pub fn hip(design: usize) -> Vec3 {
    let head = DRIVER[design];
    Vec3::new(head.x, (head.y - 0.66).max(floor(design) + 0.10), head.z - 0.06)
}

/// A ball stretched along each axis.
fn blob(to: &mut Shape, at: Vec3, size: Vec3, lean: Quat, color: LinearRgba) {
    let (rows, columns) = (16, 24);
    let points: Vec<_> = (0..=rows)
        .flat_map(|j| {
            let a = j as f32 / rows as f32 * std::f32::consts::PI;
            (0..=columns).map(move |i| {
                let b = i as f32 / columns as f32 * std::f32::consts::TAU;
                let d = Vec3::new(a.sin() * b.sin(), -a.cos(), a.sin() * b.cos());
                (at + lean * (d * size), (lean * (d / size)).normalize(), color, Vec2::ZERO)
            })
        })
        .collect();
    to.net(&points, columns + 1, |_| true);
}

fn rod(to: &mut Shape, from: Vec3, bend: &[Vec3], radius: f32, color: LinearRgba) {
    let mut from = from;
    for &p in bend {
        to.lathe(from, p, &[(0.0, radius), (1.0, radius)], 10, |_| color);
        from = p;
    }
}

/// Around the origin, seen from +z.
pub fn steering(design: usize) -> Clay {
    let mut m = Clay::default();
    let flat = |a: f32| rim(design, a);
    let ring: Vec<Vec3> = (0..=40).map(|i| flat(i as f32 / 40.0 * std::f32::consts::TAU)).collect();
    for (i, pair) in ring.windows(2).enumerate().filter(|(_, p)| p[0].distance(p[1]) > 1e-4) {
        // A yellow band at the top shows how far it is turned.
        let color = if i == 9 || i == 10 { LinearRgba::rgb(0.70, 0.42, 0.02) } else { HIDE };
        m[Cloth].lathe(pair[0], pair[1] + (pair[1] - pair[0]) * 0.12, &[(0.0, 0.0145), (1.0, 0.0145)], 9, |_| color);
    }
    for a in [0.12f32, 3.02, 4.71] {
        m[Metal].hexa(spoke(flat(a) * 0.96), STEEL * 0.5);
    }
    m[Carbon].cuboid(Transform::from_xyz(0.0, 0.0, 0.004), Vec3::new(0.105, 0.075, 0.018), CARBON);
    m[Screen].cuboid(Transform::from_xyz(0.0, 0.016, 0.014), Vec3::new(0.062, 0.026, 0.003), LinearRgba::rgb(0.25, 0.75, 1.0));
    for (x, color) in [(-0.040, LinearRgba::rgb(0.8, 0.05, 0.02)), (0.040, LinearRgba::rgb(0.05, 0.5, 0.1)), (0.0, LinearRgba::rgb(0.7, 0.5, 0.04))] {
        m[Trim].lathe(Vec3::new(x, -0.018, 0.010), Vec3::new(x, -0.018, 0.022), &[(0.0, 0.008), (0.9, 0.007), (1.0, 0.0)], 10, |_| color);
    }
    m
}

fn spoke(to: Vec3) -> [Vec3; 8] {
    let side = to.cross(Vec3::Z).normalize() * 0.011;
    let z = Vec3::Z * 0.003;
    [to * 0.2 - side - z, to * 0.2 + side - z, to + side - z, to - side - z, to * 0.2 - side + z, to * 0.2 + side + z, to + side + z, to - side + z]
}

/// Everything in the cabin that does not move.
pub fn furnish(m: &mut Model, form: &Form, design: usize, back: f32) {
    let head = DRIVER[design];
    let b = &mut m.body;
    let front = form.hole.0;
    let (floor, belt) = (-0.36, curve(form.hull, head.z)[2 + 2 * 7] - 0.02);
    // A box to sit in.
    let quad = |to: &mut Shape, a: Vec3, b: Vec3, c: Vec3, d: Vec3| to.quad([a, b, c, d], SEAT * 0.7);
    let (x, z0, z1) = (0.70, front - 0.25, back);
    // Low enough at the front to stay under the bonnet.
    let low = curve(form.hull, z0)[16].min(curve(form.hull, z0)[14]) - 0.05;
    quad(&mut b[Cloth], Vec3::new(-x, floor, z1), Vec3::new(x, floor, z1), Vec3::new(x, floor, z0), Vec3::new(-x, floor, z0));
    quad(&mut b[Cloth], Vec3::new(-x, floor, z0), Vec3::new(x, floor, z0), Vec3::new(x, low, z0), Vec3::new(-x, low, z0));
    quad(&mut b[Cloth], Vec3::new(x, floor, z1), Vec3::new(-x, floor, z1), Vec3::new(-x, belt + 0.06, z1), Vec3::new(x, belt + 0.06, z1));
    for s in [-1.0f32, 1.0] {
        // The door from inside, with a net pocket and a strap.
        let p = |y: f32, z: f32| Vec3::new(s * (x + (y - floor) * 0.02), y, z);
        let (a, c) = if s > 0.0 { (z1, z0) } else { (z0, z1) };
        let top = |z: f32| if z == z0 { low } else { belt };
        b[Cloth].quad([p(floor, a), p(floor, c), p(top(c), c), p(top(a), a)], SEAT);
    }
    // The board: a soft roll, a hood over the dials and lit dials.
    let wheel = steering_at(design).translation;
    let (dash, high) = (wheel.z - 0.13, wheel.y + 0.055);
    let roll = |u: f32, v: f32| {
        let a = -0.7 + v * 3.4;
        Vec3::new((1.0 - u) * 0.66, high - 0.075 + a.sin() * 0.075, dash - 0.05 - a.cos() * -0.085)
    };
    patch(&mut b[Cloth], Patch { inside: true, ..whole(&roll, (6, 14)) }, HIDE);
    dress(b, wheel, dash, high);
    b[Trim].cuboid(Transform::from_xyz(wheel.x, high + 0.012, dash - 0.02), Vec3::new(0.30, 0.035, 0.14), BLACK);
    b[Screen].cuboid(Transform::from_xyz(wheel.x, high - 0.020, dash + 0.042), Vec3::new(0.20, 0.055, 0.004), LinearRgba::rgb(0.10, 0.34, 0.50));
    b[Screen].cuboid(Transform::from_xyz(wheel.x, high - 0.004, dash + 0.045), Vec3::new(0.16, 0.007, 0.004), LinearRgba::rgb(1.6, 0.35, 0.05));
    b[Trim].tube(wheel, wheel + Vec3::new(0.0, -0.05, -0.20), 0.022, BLACK);
    // The middle: a tunnel with the lever and a row of switches.
    b[Carbon].cuboid(Transform::from_xyz(0.0, floor + 0.09, (front + back) / 2.0), Vec3::new(0.15, 0.18, back - front), CARBON);
    b[Metal].tube(Vec3::new(0.0, floor + 0.17, wheel.z + 0.10), Vec3::new(-0.01, floor + 0.36, wheel.z + 0.06), 0.008, STEEL);
    blob(&mut b[Trim], Vec3::new(-0.01, floor + 0.375, wheel.z + 0.06), Vec3::splat(0.022), Quat::IDENTITY, LinearRgba::rgb(0.6, 0.03, 0.02));
    sit(b, head, floor);
    // The second seat is gone, a red bottle against fire took its place.
    b[Helmet].lathe(Vec3::new(0.18, floor + 0.09, head.z + 0.10), Vec3::new(0.52, floor + 0.09, head.z + 0.10), &[(0.0, 0.0), (0.02, 0.05), (0.08, 0.062), (0.92, 0.062), (0.98, 0.05), (1.0, 0.0)], 16, |_| LinearRgba::WHITE);
    // The cage follows the roof.
    let tube = 0.019;
    let inside = |u: f32, z: f32, k: f32| {
        let p = form.cabin(u, z);
        Vec3::new(p.x - 0.045 * k, p.y - 0.040 * k, z)
    };
    let hoop = (head.z + 0.20).min(back - 0.06);
    for s in [-1.0f32, 1.0] {
        let flip = Vec3::new(s, 1.0, 1.0);
        let main: Vec<Vec3> = (0..=12).map(|i| inside(0.05 + 0.95 * i as f32 / 12.0, hoop, 1.0) * flip).collect();
        rod(&mut b[Metal], Vec3::new(s * 0.60, floor, hoop), &main, tube, SILVER * 0.10);
        let (a, z) = (form.over_z.0 + 0.10, hoop);
        let rail: Vec<Vec3> = (0..=12).map(|i| inside(0.47, a + (z - a) * i as f32 / 12.0, 1.15) * flip).collect();
        rod(&mut b[Metal], rail[0] - Vec3::Y * 0.30, &rail, tube, SILVER * 0.10);
        rod(&mut b[Metal], Vec3::new(s * 0.62, floor + 0.12, hoop - 0.02), &[Vec3::new(s * 0.655, belt - 0.12, a + 0.30)], tube, SILVER * 0.10);
        rod(&mut b[Metal], Vec3::new(s * 0.62, belt - 0.12, hoop - 0.02), &[Vec3::new(s * 0.655, floor + 0.16, a + 0.30)], tube, SILVER * 0.10);
    }
    rod(&mut b[Metal], Vec3::new(0.55, floor + 0.1, hoop), &[inside(0.6, hoop, 1.0) * Vec3::new(-1.0, 1.0, 1.0)], tube, SILVER * 0.10);
}

/// What people touch and look at: a painted band with vents, a row of switches, straps on the doors.
fn dress(b: &mut Clay, wheel: Vec3, dash: f32, high: f32) {
    // The band has the first colour of the car, and a seam runs above it.
    b[Helmet].cuboid(Transform::from_xyz(0.0, high - 0.115, dash + 0.034), Vec3::new(1.26, 0.034, 0.008), LinearRgba::WHITE);
    b[Cloth].tube(Vec3::new(-0.63, high - 0.093, dash + 0.036), Vec3::new(0.63, high - 0.093, dash + 0.036), 0.0025, STRAP);
    for x in [0.20f32, 0.47] {
        let at = Vec3::new(x, high - 0.050, dash + 0.026);
        b[Metal].lathe(at, at + Vec3::Z * 0.018, &[(0.0, 0.040), (0.8, 0.040), (1.0, 0.036), (0.8, 0.032)], 20, |_| STEEL);
        b[Trim].lathe(at, at + Vec3::Z * 0.006, &[(0.0, 0.033), (1.0, 0.0)], 20, |_| DARK);
        for k in [-1.0f32, 0.0, 1.0] {
            b[Trim].cuboid(Transform::from_translation(at + Vec3::new(0.0, k * 0.018, 0.012)).with_rotation(Quat::from_rotation_x(0.5)), Vec3::new(0.058, 0.003, 0.014), BLACK);
        }
    }
    // Switches in the middle, each between two guards.
    let desk = Transform::from_xyz(0.02, wheel.y - 0.115, dash + 0.055).with_rotation(Quat::from_rotation_x(-0.55));
    b[Carbon].cuboid(desk, Vec3::new(0.200, 0.090, 0.010), CARBON);
    for k in 0..5 {
        let x = -0.076 + 0.038 * k as f32;
        let from = desk.transform_point(Vec3::new(x, 0.004, 0.005));
        let to = desk.transform_point(Vec3::new(x, if k % 2 == 0 { 0.020 } else { -0.012 }, 0.030));
        b[Metal].tube(from, to, 0.0035, STEEL);
        let lit = [LinearRgba::rgb(0.05, 0.55, 0.10), LinearRgba::rgb(0.75, 0.30, 0.02)][k % 2];
        b[Screen].cuboid(desk * Transform::from_xyz(x, 0.032, 0.006), Vec3::new(0.007, 0.007, 0.004), lit);
        b[Metal].cuboid(desk * Transform::from_xyz(x + 0.019, 0.004, 0.014), Vec3::new(0.0025, 0.034, 0.020), STEEL * 0.5);
    }
    for s in [-1.0f32, 1.0] {
        // A strap to pull the door shut, and the seam of its panel.
        let at = |z: f32, y: f32, out: f32| Vec3::new(s * (0.694 - out), y, wheel.z + z);
        let strap = [at(0.12, wheel.y - 0.10, 0.0), at(0.19, wheel.y - 0.115, 0.028), at(0.30, wheel.y - 0.115, 0.028), at(0.37, wheel.y - 0.10, 0.0)];
        for pair in strap.windows(2) {
            b[Cloth].tube(pair[0], pair[1], 0.011, STRAP);
        }
        b[Cloth].tube(at(0.02, wheel.y - 0.19, 0.004), at(0.60, wheel.y - 0.19, 0.004), 0.003, STRAP);
    }
}

/// The seat, without the one in it.
pub fn sit(b: &mut Clay, head: Vec3, floor: f32) {
    let hip = Vec3::new(head.x, (head.y - 0.66).max(floor + 0.10), head.z - 0.06);
    // A shell with sides that hold you.
    let shell = |u: f32, v: f32| {
        let a = (1.0 - u) * 1.45;
        let wide = 0.225 + 0.02 * (v * 6.0).sin() - 0.07 * smoothstep(0.80, 1.0, v);
        let spine = hip.lerp(head + Vec3::new(0.0, 0.03, 0.15), v);
        spine + Vec3::new(a.sin() * wide, 0.0, 0.075 - 0.19 * (1.0 - a.cos())) - Vec3::new(head.x, 0.0, 0.0)
    };
    let mut seat = Shape::default();
    patch(&mut seat, Patch { inside: true, ..whole(&shell, (12, 16)) }, SEAT);
    patch(&mut seat, Patch { lift: 0.018, ..whole(&shell, (12, 16)) }, SEAT * 0.6);
    b[Cloth].add(seat, Transform::from_xyz(head.x, 0.0, 0.0));
    b[Cloth].cuboid(Transform::from_translation(hip + Vec3::new(0.0, -0.09, -0.18)), Vec3::new(0.40, 0.10, 0.46), SEAT);
}
