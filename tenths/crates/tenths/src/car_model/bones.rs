//! What is behind the bumpers, for a car that has lost one.

use bevy::prelude::*;

use super::Stuff::*;
use super::*;

const ALLOY: LinearRgba = LinearRgba::rgb(0.62, 0.62, 0.60);
const RUST: LinearRgba = LinearRgba::rgb(0.22, 0.15, 0.10);
const HOSE: LinearRgba = LinearRgba::rgb(0.35, 0.02, 0.02);

fn bent(to: &mut Shape, points: &[Vec3], radius: f32, color: LinearRgba) {
    for pair in points.windows(2) {
        to.lathe(pair[0], pair[1] + (pair[1] - pair[0]) * 0.08, &[(0.0, radius), (1.0, radius)], 9, |_| color);
    }
}

/// A hollow beam across the car that follows its bow, with holes in its face. The face looks along dir.
fn beam(m: &mut Clay, at: impl Fn(f32) -> Vec3, half: f32, high: f32, dir: f32) {
    let count = 14;
    for i in 0..count {
        let x = |k: usize| half * (2.0 * k as f32 / count as f32 - 1.0);
        let (a, b) = (at(x(i)), at(x(i + 1)));
        let turn = Quat::from_rotation_arc(Vec3::X, (b - a).normalize());
        let place = Transform::from_translation((a + b) / 2.0).with_rotation(turn);
        let long = a.distance(b) + 0.004;
        m[Metal].cuboid(place, Vec3::new(long, high, 0.055), ALLOY);
        // Ribs above and below make it look pressed.
        for y in [-1.0f32, 1.0] {
            m[Metal].cuboid(place * Transform::from_xyz(0.0, y * high * 0.40, dir * 0.032), Vec3::new(long, high * 0.18, 0.016), ALLOY * 0.85);
        }
        if i % 2 == 0 {
            m[Trim].cuboid(place * Transform::from_xyz(0.0, 0.0, dir * 0.029), Vec3::new(long * 0.42, high * 0.28, 0.006), DARK);
        }
    }
}

/// A box that folds up in a crash, with creases around it.
fn can(m: &mut Clay, from: Vec3, to: Vec3, wide: f32) {
    let long = to.z - from.z;
    m[Metal].cuboid(Transform::from_translation((from + to) / 2.0), Vec3::new(wide, wide, long.abs()), ALLOY * 0.8);
    for k in 1..4 {
        let at = from.lerp(to, k as f32 / 4.0);
        m[Metal].cuboid(Transform::from_translation(at), Vec3::new(wide * 1.12, wide * 1.12, 0.014), ALLOY * 0.6);
    }
    m[Metal].cuboid(Transform::from_translation(to), Vec3::new(wide * 1.6, wide * 1.5, 0.012), STEEL * 0.6);
}

pub fn front(design: usize) -> Clay {
    let mut m = Clay::default();
    let form = form(design);
    if open(design) {
        tub_end(&mut m, form);
        return m;
    }
    let (nose, cut) = (form.nose(), form.cuts.0);
    let low = -0.35;
    // The bonnet falls to the nose, so everything has to stay under it.
    let roof = |z: f32| form.hull(1.0, z).y.min(form.hull(0.80, z).y) - 0.07;
    let z = nose + 0.19;
    let y = ((low + roof(z)) / 2.0).min(form.mouth + 0.06);
    beam(&mut m, |x| Vec3::new(x, y, z + form.bow(x, nose)), 0.68, 0.10, -1.0);
    for s in [-1.0f32, 1.0] {
        can(&mut m, Vec3::new(s * 0.43, y, z + 0.05), Vec3::new(s * 0.43, y, cut + 0.02), 0.085);
    }

    // A radiator between two tanks, with a fan behind the fins.
    let back = nose + 0.36;
    let (floor, high) = (low + 0.02, roof(back));
    let (tall, mid) = (high - floor, (high + floor) / 2.0);
    m[Trim].cuboid(Transform::from_xyz(0.0, mid, back + 0.045), Vec3::new(0.70, tall, 0.012), DARK);
    for i in 0..52 {
        let x = -0.33 + 0.66 * i as f32 / 51.0;
        m[Metal].cuboid(Transform::from_xyz(x, mid, back), Vec3::new(0.0035, tall * 0.94, 0.030), ALLOY * if i % 2 == 0 { 0.55 } else { 0.35 });
    }
    for k in 0..6 {
        let y = floor + tall * (k as f32 + 0.5) / 6.0;
        m[Metal].cuboid(Transform::from_xyz(0.0, y, back - 0.012), Vec3::new(0.68, 0.007, 0.010), ALLOY * 0.7);
    }
    for s in [-1.0f32, 1.0] {
        m[Trim].cuboid(Transform::from_xyz(s * 0.365, mid, back), Vec3::new(0.055, tall, 0.060), BLACK);
        // Air for the brakes and the pipes of the cooler.
        bent(&mut m[Rubber], &[Vec3::new(s * 0.57, low + 0.07, back - 0.05), Vec3::new(s * 0.60, low + 0.09, back + 0.08), Vec3::new(s * 0.63, low + 0.12, cut + 0.03)], 0.036, BLACK);
        bent(
            &mut m[if s > 0.0 { Metal } else { Rubber }],
            &[Vec3::new(s * 0.37, high - 0.05, back - 0.02), Vec3::new(s * 0.45, high - 0.03, back + 0.02), Vec3::new(s * 0.49, high - 0.04, cut + 0.04)],
            0.022,
            if s > 0.0 { ALLOY } else { HOSE },
        );
        // The back of a lamp with its plug and a wire that hangs out.
        let lamp = form.hull(0.55, cut - 0.10) * Vec3::new(s, 1.0, 1.0) + Vec3::new(-s * 0.08, -0.13, 0.0);
        m[Trim].lathe(lamp - Vec3::Z * 0.05, lamp + Vec3::Z * 0.06, &[(0.0, 0.0), (0.0, 0.060), (0.45, 0.066), (0.55, 0.046), (1.0, 0.040), (1.0, 0.0)], 16, |k| if k < 2 { SILVER * 0.3 } else { BLACK });
        for (k, color) in [LinearRgba::rgb(0.55, 0.38, 0.02), LinearRgba::rgb(0.02, 0.10, 0.45), HOSE].into_iter().enumerate() {
            let k = k as f32 * 0.012;
            bent(
                &mut m[Trim],
                &[lamp + Vec3::new(0.0, -0.02, 0.0), lamp + Vec3::new(-s * (0.05 + k), -0.09 - k, -0.03), Vec3::new(s * (0.50 + k), y + 0.03, z + 0.12 + k), Vec3::new(s * 0.40, high - 0.02 - k, back + 0.02)],
                0.0035,
                color,
            );
        }
        // Stays from the beam to the frame.
        m[Metal].tube(Vec3::new(s * 0.60, y, z + form.bow(0.60, nose) + 0.02), Vec3::new(s * 0.62, y + 0.02, cut + 0.02), 0.011, RUST);
    }
    m[Carbon].cuboid(Transform::from_xyz(0.0, low - 0.015, (nose + cut) / 2.0 + 0.14), Vec3::new(1.20, 0.012, cut - nose - 0.24), CARBON);
    m
}

/// The end of the tub where the nose was bolted on.
fn tub_end(m: &mut Clay, form: &Form) {
    let z = form.cuts.0;
    let wall = |u: f32, v: f32| form.hull(1.0 - u, z).lerp(Vec3::new(0.0, -0.10, z), v) + Vec3::Z * 0.004;
    patch(&mut m[Carbon], whole(&wall, (24, 3)), CARBON);
    for (x, y) in [(0.13f32, -0.22f32), (0.14, -0.08), (0.07, 0.005)] {
        for s in [-1.0f32, 1.0] {
            m[Metal].lathe(Vec3::new(s * x, y, z + 0.01), Vec3::new(s * x, y, z - 0.05), &[(0.0, 0.016), (0.5, 0.016), (0.5, 0.008), (1.0, 0.007), (1.0, 0.0)], 10, |_| STEEL);
        }
    }
    // A foam block that takes the first of a crash, brake fluid and the wires of the front wing.
    m[Trim].cuboid(Transform::from_xyz(0.0, -0.17, z - 0.03), Vec3::new(0.15, 0.10, 0.07), BLACK);
    for s in [-1.0f32, 1.0] {
        m[Metal].lathe(Vec3::new(s * 0.045, -0.055, z), Vec3::new(s * 0.045, -0.055, z - 0.085), &[(0.0, 0.022), (0.75, 0.022), (0.8, 0.027), (1.0, 0.024), (1.0, 0.0)], 12, |k| if k > 2 { HOSE } else { ALLOY });
        bent(&mut m[Trim], &[Vec3::new(s * 0.09, -0.12, z), Vec3::new(s * 0.10, -0.15, z - 0.07), Vec3::new(s * 0.07, -0.26, z - 0.10)], 0.004, LinearRgba::rgb(0.55, 0.38, 0.02));
    }
}

/// The single seater has no rear bumper to lose.
pub fn rear(design: usize) -> Clay {
    let mut m = Clay::default();
    if open(design) {
        m[Metal].cuboid(Transform::from_xyz(0.0, -0.10, 1.70), Vec3::new(0.10, 0.10, 0.10), STEEL);
        return m;
    }
    let form = form(design);
    let (cut, tail) = (form.cuts.1, form.tail());
    let z = tail - 0.12;
    beam(&mut m, |x| Vec3::new(x, 0.03, z + form.bow(x, tail)), 0.70, 0.11, 1.0);
    for s in [-1.0f32, 1.0] {
        can(&mut m, Vec3::new(s * 0.50, 0.03, z - 0.05), Vec3::new(s * 0.50, 0.03, cut - 0.04), 0.09);
        m[Metal].tube(Vec3::new(s * 0.62, 0.05, z + form.bow(0.62, tail)), Vec3::new(s * 0.62, 0.12, cut - 0.02), 0.011, RUST);
    }
    // The silencer lies across under the beam, blue from the heat at its ends.
    let (y, mid) = (-0.16, tail - 0.25);
    let shell = [(0.0, 0.0), (0.0, 0.085), (0.02, 0.100), (0.12, 0.104), (0.14, 0.098), (0.86, 0.098), (0.88, 0.104), (0.98, 0.100), (1.0, 0.085), (1.0, 0.0)];
    m[Metal].lathe(Vec3::new(-0.40, y, mid), Vec3::new(0.40, y, mid), &shell, 26, |k| if (3..7).contains(&k) { STEEL * 0.75 } else { LinearRgba::rgb(0.24, 0.22, 0.34) });
    for x in [-0.16f32, 0.16] {
        m[Metal].cuboid(Transform::from_xyz(x, y, mid), Vec3::new(0.018, 0.215, 0.215), RUST);
        m[Metal].tube(Vec3::new(x, y + 0.10, mid), Vec3::new(x, 0.03, mid + 0.06), 0.008, STEEL);
    }
    let out = EXHAUST[design];
    for s in [-1.0f32, 1.0] {
        let end = Vec3::new(s * out.x, out.y, out.z - 0.10);
        bent(&mut m[Metal], &[Vec3::new(s * out.x.min(0.34), y, mid + 0.06), Vec3::new(s * out.x, (y + out.y) / 2.0, mid + 0.12), end], 0.036, STEEL * 0.8);
        bent(&mut m[Metal], &[Vec3::new(s * 0.30, y, mid - 0.06), Vec3::new(s * 0.27, y + 0.03, mid - 0.16), Vec3::new(s * 0.20, y + 0.06, cut - 0.05)], 0.030, RUST * 1.4);
        // Wires that went to the tail lamps.
        for (k, color) in [LinearRgba::rgb(0.55, 0.38, 0.02), HOSE].into_iter().enumerate() {
            let k = k as f32 * 0.018;
            bent(&mut m[Trim], &[Vec3::new(s * (0.66 + k), 0.16, cut + 0.02), Vec3::new(s * (0.70 + k), 0.10 - k, cut + 0.14), Vec3::new(s * (0.67 - k), 0.01, z + 0.02)], 0.004, color);
        }
    }
    // Foil against the heat.
    m[Chrome].cuboid(Transform::from_xyz(0.0, -0.10, cut + 0.02), Vec3::new(1.0, 0.30, 0.008), ALLOY * 0.5);
    m
}
