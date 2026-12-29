//! A single seater with its wheels in the open.

use bevy::prelude::*;

use super::Stuff::*;
use super::cockpit::{HIDE, sit};
use super::skin::{area, path};
use super::*;

const TUB: [[f32; 17]; 10] = [
    [-2.30, 0.05, -0.25, 0.08, -0.235, 0.10, -0.21, 0.095, -0.18, 0.08, -0.165, 0.055, -0.155, 0.03, -0.15, 0.0, -0.15],
    [-2.00, 0.08, -0.27, 0.12, -0.25, 0.145, -0.20, 0.14, -0.14, 0.115, -0.105, 0.08, -0.09, 0.04, -0.085, 0.0, -0.083],
    [-1.50, 0.12, -0.30, 0.17, -0.27, 0.20, -0.18, 0.195, -0.06, 0.165, 0.00, 0.115, 0.025, 0.06, 0.035, 0.0, 0.038],
    [-1.00, 0.17, -0.33, 0.24, -0.29, 0.28, -0.15, 0.275, 0.03, 0.235, 0.11, 0.16, 0.14, 0.08, 0.15, 0.0, 0.153],
    [-0.50, 0.22, -0.35, 0.31, -0.30, 0.36, -0.12, 0.355, 0.12, 0.31, 0.20, 0.22, 0.225, 0.11, 0.23, 0.0, 0.232],
    [0.05, 0.24, -0.36, 0.34, -0.31, 0.39, -0.10, 0.385, 0.17, 0.345, 0.25, 0.26, 0.27, 0.13, 0.27, 0.0, 0.27],
    [0.42, 0.25, -0.36, 0.34, -0.31, 0.385, -0.08, 0.37, 0.20, 0.31, 0.34, 0.22, 0.46, 0.12, 0.53, 0.0, 0.55],
    [0.80, 0.24, -0.36, 0.33, -0.30, 0.36, -0.08, 0.33, 0.18, 0.26, 0.31, 0.17, 0.41, 0.08, 0.48, 0.0, 0.50],
    [1.40, 0.19, -0.34, 0.25, -0.28, 0.275, -0.10, 0.25, 0.12, 0.19, 0.22, 0.12, 0.29, 0.06, 0.33, 0.0, 0.34],
    [2.04, 0.12, -0.26, 0.15, -0.20, 0.165, -0.07, 0.15, 0.06, 0.12, 0.12, 0.08, 0.15, 0.04, 0.165, 0.0, 0.17],
];

pub static FORM: Form = Form {
    hull: &TUB,
    cabin: &[],
    round: (0.0, 0.0),
    mouth: 0.0,
    cuts: (-1.60, 1.60),
    over: |_, u, z| pod(u, z),
    over_z: (-0.42, 1.53),
    hole: (0.0, 0.0),
    door: Vec3::new(0.18, -0.16, 0.20),
    top: Vec3::new(0.0, -1.12, 0.19),
    marks,
};

/// The pods with the coolers get slim towards the tail, like a bottle.
fn pod(u: f32, z: f32) -> Vec3 {
    let v = (z + 0.42) / 1.95;
    let shut = smoothstep(0.25, 0.95, v);
    let a = u * std::f32::consts::FRAC_PI_2;
    let (wide, high) = (0.80 - 0.50 * shut, 0.50 - 0.30 * shut);
    Vec3::new(0.12 + (wide - 0.12) * a.cos().max(0.0).powf(0.42), -0.375 + high * a.sin().powf(0.45), z)
}

fn marks(ink: &mut Ink, s: &Spot) {
    if s.over {
        let q = Vec2::new(s.p.x, s.z);
        if s.u > 0.5 {
            ink.vent(area(q, &[(0.36, 0.10), (0.62, 0.10), (0.52, 0.52), (0.34, 0.52)], 0.015), q.y + q.x * 0.3, 0.052);
            ink.gap(path(q, &[(0.70, -0.30), (0.70, 0.02), (0.60, 0.62), (0.40, 1.0)]));
        }
        ink.gap(s.z - 0.72);
        for z in [-0.34, 0.64, 0.80] {
            ink.bolt(Vec2::new((s.u - 0.22) * 0.7, s.z - z).length(), 0.011);
        }
        return;
    }
    let top = s.top();
    // The cockpit is open.
    if s.u > 0.45 {
        ink.hole(area(top, &[(-0.1, -0.44), (0.15, -0.44), (0.225, -0.10), (0.215, 0.32), (-0.1, 0.34)], 0.03));
        ink.fold(area(top, &[(-0.1, -0.44), (0.15, -0.44), (0.225, -0.10), (0.215, 0.32), (-0.1, 0.34)], 0.03) - 0.02, 0.008, 0.02);
        ink.gap(path(top, &[(0.10, -1.55), (0.13, -1.0), (0.17, -0.66), (0.0, -0.64)]));
        for z in [-1.45, -0.75] {
            ink.bolt((top - Vec2::new(0.085, z)).length(), 0.010);
        }
    }
    ink.gap(s.z - FORM.cuts.0);
    ink.gap(s.z - 0.72);
    ink.gap(if s.z > 0.72 { s.u * 0.6 - 0.24 } else { 9.0 });
    ink.gap(if s.z < -0.4 { s.u * 0.4 - 0.13 } else { 9.0 });
    if s.z > 0.8 {
        ink.vent(area(Vec2::new(s.z, s.u), &[(0.95, 0.55), (1.45, 0.55), (1.40, 0.72), (0.98, 0.72)], 0.01), s.z, 0.055);
    }
}

/// Arms hold the wheels. They start this far from the middle, in front and behind.
pub fn arms(m: &mut Clay, inner: (f32, f32)) {
    let z = WHEEL_Z as f32;
    for s in [-1.0f32, 1.0] {
        for (z, inner) in [(-z, inner.0), (z, inner.1)] {
            for (dz, low, high) in [(-0.24, -0.24, HUB - 0.13), (0.26, -0.24, HUB - 0.13), (-0.20, 0.00, HUB + 0.12), (0.24, 0.02, HUB + 0.12)] {
                m[Carbon].tube(Vec3::new(s * inner, low, z + dz), Vec3::new(s * 0.70, high, z), 0.014, CARBON);
            }
            m[Metal].tube(Vec3::new(s * inner, HUB, z), Vec3::new(s * 0.74, HUB, z), 0.020, STEEL);
            m[Metal].tube(Vec3::new(s * inner, HUB + 0.02, z - 0.12), Vec3::new(s * 0.70, HUB - 0.10, z), 0.009, STEEL);
        }
    }
}

pub fn car() -> Model {
    let mut m = Model::default();
    let form = &FORM;
    let (nose, tail) = (form.nose(), form.tail());
    let even = |a: f32, b: f32, n: usize| (0..=n).map(|i| a + (b - a) * i as f32 / n as f32).collect::<Vec<_>>();
    form.panel(&mut m.front[Paint], &even(nose, form.cuts.0, 24), (0.0, 1.0), 34, 0.0, &|_| true);
    form.panel(&mut m.body[Paint], &even(form.cuts.0, tail, 90), (0.0, 1.0), 34, 0.0, &|_| true);
    let cap = |u: f32, v: f32| form.hull(1.0 - u, nose).lerp(Vec3::new(0.0, -0.20, nose - 0.03), v);
    patch(&mut m.front[Paint], whole(&cap, (30, 4)), ANY);
    let end = |u: f32, v: f32| form.hull(u, tail).lerp(Vec3::new(0.0, -0.05, tail), v);
    patch(&mut m.body[Trim], whole(&end, (30, 2)), BLACK);

    // The driver sits in the open, behind a small screen and under a hoop.
    let tub = |u: f32, v: f32| {
        let p = form.hull(u, -0.50 + 0.90 * v);
        Vec3::new((p.x - 0.025).max(0.0), p.y.min(0.16) - 0.012, p.z)
    };
    patch(&mut m.body[Cloth], Patch { u: (0.0, 0.72), inside: true, ..whole(&tub, (12, 12)) }, HIDE);
    m.body[Cloth].cuboid(Transform::from_xyz(0.0, -0.30, -0.05), Vec3::new(0.50, 0.02, 0.95), BLACK);
    sit(&mut m.body, DRIVER[1], -0.30);
    let screen = |u: f32, v: f32| {
        let a = (1.0 - u) * 1.25;
        Vec3::new(a.sin() * (0.215 - 0.03 * v), 0.205 + 0.125 * v * (0.6 + 0.4 * a.cos()), -0.20 - a.cos() * (0.27 - 0.09 * v))
    };
    patch(&mut m.glass[Lens], Patch { inside: true, ..whole(&screen, (16, 6)) }, LinearRgba::rgb(0.10, 0.10, 0.10));
    for s in [-1.0f32, 1.0] {
        // Pads beside the helmet.
        m.body[Cloth].cuboid(Transform::from_xyz(s * 0.185, 0.29, 0.20), Vec3::new(0.055, 0.075, 0.34), CARBON);
    }
    let hoop: Vec<Vec3> = (0..=16)
        .map(|i| {
            let a = i as f32 / 16.0 * std::f32::consts::FRAC_PI_2;
            Vec3::new(0.27 * a.sin(), 0.50 - 0.10 * (a.sin()).powi(4), 0.30 - 0.66 * a.cos())
        })
        .collect();
    for s in [-1.0f32, 1.0] {
        let flip = Vec3::new(s, 1.0, 1.0);
        for pair in hoop.windows(2) {
            m.body[Trim].lathe(pair[0] * flip, pair[1] * flip, &[(0.0, 0.0235), (1.0, 0.0235)], 12, |_| BLACK);
        }
        m.body[Trim].tube(hoop[16] * flip, Vec3::new(s * 0.27, 0.30, 0.46), 0.024, BLACK);
    }
    // It hangs with the glass, because the driver looks through it with two eyes and the camera has only one.
    m.glass[Trim].tube(hoop[0], Vec3::new(0.0, 0.21, -0.60), 0.022, BLACK);
    // Air for the engine goes in over the driver's head.
    let scoop = |u: f32, v: f32| {
        let a = (1.0 - u) * std::f32::consts::PI;
        Vec3::new(a.sin() * 0.115 * (1.0 - v), 0.465 - a.cos() * 0.075 * (1.0 - v), 0.40)
    };
    patch(&mut m.body[Trim], Patch { inside: true, ..whole(&scoop, (20, 2)) }, DARK);
    let cowl = |u: f32, v: f32| {
        let a = (1.0 - u) * std::f32::consts::PI;
        Vec3::new(a.sin() * 0.135, 0.465 - a.cos() * 0.095, 0.38 + v * 0.35)
    };
    patch(&mut m.body[Paint], whole(&cowl, (20, 4)), ANY);
    m.body[Paint].hexa(
        [
            Vec3::new(-0.010, 0.25, 1.86), Vec3::new(0.010, 0.25, 1.86), Vec3::new(0.012, 0.46, 0.62), Vec3::new(-0.012, 0.46, 0.62),
            Vec3::new(-0.006, 0.46, 1.80), Vec3::new(0.006, 0.46, 1.80), Vec3::new(0.012, 0.555, 0.72), Vec3::new(-0.012, 0.555, 0.72),
        ],
        ANY,
    );


    form.on_over(&mut m.body[Paint], (0.0, 1.0), form.over_z, (26, 60), 0.0, ANY);
    let inlet = |u: f32, v: f32| pod(u, -0.42).lerp(Vec3::new(0.40, -0.10, -0.40), v);
    patch(&mut m.body[Rim], Patch { v: (0.0, 0.14), inside: true, ..whole(&inlet, (22, 2)) }, ANY);
    patch(&mut m.body[Grille], Patch { v: (0.14, 1.0), inside: true, ..whole(&inlet, (22, 3)) }, BLACK);
    m.body[Trim].cuboid(Transform::from_xyz(0.0, -0.10, 0.25), Vec3::new(1.1, 0.10, 0.9), DARK);
    for s in [-1.0f32, 1.0] {
        // Blades that sort the air in front of the pods.
        for k in 0..3 {
            let x = s * (0.66 + k as f32 * 0.07);
            m.body[Carbon].cuboid(Transform::from_xyz(x, -0.24, -0.62 + k as f32 * 0.06).with_rotation(Quat::from_rotation_y(-s * 0.18)), Vec3::new(0.008, 0.28, 0.16), CARBON);
        }
    }
    m.body[Carbon].cuboid(Transform::from_xyz(0.0, -0.385, 0.12), Vec3::new(1.62, 0.022, 1.50), CARBON);
    m.body[Carbon].cuboid(Transform::from_xyz(0.0, -0.385, 1.30), Vec3::new(1.10, 0.022, 1.20), CARBON);

    arms(&mut m.body, (0.20, 0.22));

    // Wings at both ends, each of two blades between upright plates.
    for (at, half, long, rise) in [(Vec3::new(0.0, -0.335, -2.42), 0.94, 0.30, 0.05), (Vec3::new(0.0, -0.275, -2.20), 0.92, 0.20, 0.10)] {
        let blade = Blade { at, half, long, rise, droop: 0.0, sweep: -0.16 };
        blade.build(&mut m.front[Carbon], CARBON);
        blade.edge(&mut m.front[Rim], ANY);
    }
    plate(&mut m.front[Paint], 0.945, [(-0.375, -2.30), (-0.375, -1.86), (-0.15, -1.86), (-0.23, -2.24)], ANY);
    plate(&mut m.front[Carbon], 0.10, [(-0.33, -2.36), (-0.33, -2.16), (-0.20, -2.10), (-0.20, -2.26)], CARBON);
    for (y, z, long, rise) in [(0.46, 1.92, 0.30, 0.05), (0.545, 2.10, 0.18, 0.10)] {
        let blade = Blade { at: Vec3::new(0.0, y, z), half: 0.66, long, rise, droop: 0.0, sweep: 0.0 };
        blade.build(&mut m.wing[Paint], ANY);
        blade.edge(&mut m.wing[Rim], ANY);
    }
    plate(&mut m.wing[Carbon], 0.665, [(0.05, 1.95), (0.05, 2.24), (0.67, 2.30), (0.60, 1.84)], CARBON);
    plate(&mut m.wing[Carbon], 0.10, [(0.08, 1.80), (0.08, 1.98), (0.47, 2.12), (0.47, 1.98)], CARBON);
    let beam = Blade { at: Vec3::new(0.0, 0.08, 1.98), half: 0.65, long: 0.18, rise: 0.05, droop: 0.0, sweep: 0.0 };
    beam.build(&mut m.wing[Carbon], CARBON);

    // Boards behind the front wheels lead the air around the pods.
    plate(&mut m.body[Carbon], 0.47, [(-0.365, -0.86), (-0.365, -0.44), (-0.09, -0.42), (-0.17, -0.76)], CARBON);
    plate(&mut m.body[Rim], 0.47, [(-0.17, -0.762), (-0.09, -0.422), (-0.078, -0.418), (-0.158, -0.766)], ANY);
    for s in [-1.0f32, 1.0] {
        for (y, z) in [(-0.33, -0.60), (-0.16, -0.56)] {
            m.body[Carbon].tube(Vec3::new(s * 0.30, y, z), Vec3::new(s * 0.47, y, z - 0.03), 0.007, CARBON);
        }
    }

    pipes(&mut m.body, EXHAUST[1], 0.055);
    for s in [-1.0f32, 1.0] {
        m.wing[Tail].cuboid(Transform::from_xyz(s * 0.665, 0.33, 2.268), Vec3::new(0.026, 0.42, 0.02), ANY);
        m.front[Head].cuboid(Transform::from_xyz(s * 0.945, -0.285, -2.278).with_rotation(Quat::from_rotation_x(0.41)), Vec3::new(0.022, 0.14, 0.012), ANY);
    }
    m.body[Carbon].cuboid(Transform::from_xyz(0.0, -0.16, 2.06), Vec3::new(0.16, 0.20, 0.06), CARBON);
    m.body[Brake].cuboid(Transform::from_xyz(0.0, -0.16, 2.096), Vec3::new(0.09, 0.14, 0.02), ANY);
    form.mirrors(&mut m, Vec3::new(0.50, 0.30, -0.42), Paint);
    m
}
