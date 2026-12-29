//! A single seater with its wheels in the open.

use bevy::prelude::*;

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

pub fn car(color: LinearRgba) -> Model {
    let mut m = Model::default();
    let form = Form { hull: &TUB, cabin: &[], round: (0.0, 0.0), mouth: 0.0 };
    let (nose, tail) = (form.nose(), form.tail());
    form.on_hull(&mut m.paint, (0.0, 1.0), (nose, tail), (30, 90), 0.0, color);
    let cap = |u: f32, v: f32| form.hull(1.0 - u, nose).lerp(Vec3::new(0.0, -0.20, nose - 0.03), v);
    patch(&mut m.paint, whole(&cap, (30, 4)), CREAM);
    let end = |u: f32, v: f32| form.hull(u, tail).lerp(Vec3::new(0.0, -0.05, tail), v);
    patch(&mut m.carbon, whole(&end, (30, 2)), BLACK);
    form.on_hull(&mut m.paint, (0.0, 1.0), (nose, nose + 0.22), (30, 6), 0.003, CREAM);
    form.on_hull(&mut m.paint, (0.88, 1.0), (nose + 0.2, -0.62), (4, 30), 0.003, CREAM);

    // The driver sits in the open, behind a small screen and under a hoop.
    form.on_hull(&mut m.carbon, (0.66, 1.0), (-0.46, 0.34), (10, 16), 0.004, BLACK);
    let ball: Vec<(f32, f32)> = (0..=14)
        .map(|i| {
            let a = i as f32 / 14.0 * std::f32::consts::PI;
            (0.5 - 0.5 * a.cos(), a.sin() * 0.135)
        })
        .collect();
    let head = Vec3::new(0.0, 0.36, 0.10);
    m.paint.lathe(head - Vec3::Y * 0.145, head + Vec3::Y * 0.145, &ball, 26, |k| if (6..9).contains(&k) { CREAM } else { color });
    let visor = |u: f32, v: f32| {
        let (a, b) = ((1.0 - u) * 1.25, -0.10 + v * 0.42);
        head + Vec3::new(a.sin() * b.cos() * 0.140, b.sin() * 0.148, -a.cos() * b.cos() * 0.140)
    };
    patch(&mut m.glass, Patch { inside: true, ..whole(&visor, (12, 6)) }, BLACK);
    let hoop: Vec<Vec3> = (0..=12)
        .map(|i| {
            let a = i as f32 / 12.0 * std::f32::consts::FRAC_PI_2;
            Vec3::new(0.27 * a.sin(), 0.50 - 0.10 * (a.sin()).powi(4), 0.30 - 0.66 * a.cos())
        })
        .collect();
    for s in [-1.0f32, 1.0] {
        let flip = Vec3::new(s, 1.0, 1.0);
        for pair in hoop.windows(2) {
            m.carbon.tube(pair[0] * flip, pair[1] * flip, 0.024, CARBON);
        }
        m.carbon.tube(hoop[12] * flip, Vec3::new(s * 0.27, 0.30, 0.46), 0.024, CARBON);
    }
    m.carbon.tube(hoop[0], Vec3::new(0.0, 0.21, -0.60), 0.022, CARBON);
    // Air for the engine goes in over the driver's head.
    let scoop = |u: f32, v: f32| {
        let a = (1.0 - u) * std::f32::consts::PI;
        Vec3::new(a.sin() * 0.115 * (1.0 - v), 0.465 - a.cos() * 0.075 * (1.0 - v), 0.40)
    };
    patch(&mut m.carbon, Patch { inside: true, ..whole(&scoop, (20, 2)) }, BLACK);
    let cowl = |u: f32, v: f32| {
        let a = (1.0 - u) * std::f32::consts::PI;
        Vec3::new(a.sin() * 0.135, 0.465 - a.cos() * 0.095, 0.38 + v * 0.35)
    };
    patch(&mut m.paint, whole(&cowl, (20, 4)), color);
    m.paint.hexa(
        [
            Vec3::new(-0.010, 0.25, 1.86), Vec3::new(0.010, 0.25, 1.86), Vec3::new(0.012, 0.46, 0.62), Vec3::new(-0.012, 0.46, 0.62),
            Vec3::new(-0.006, 0.46, 1.80), Vec3::new(0.006, 0.46, 1.80), Vec3::new(0.012, 0.555, 0.72), Vec3::new(-0.012, 0.555, 0.72),
        ],
        color,
    );

    // The pods with the coolers get slim towards the tail, like a bottle.
    let pod = |u: f32, v: f32| {
        let z = -0.42 + 1.95 * v;
        let shut = smoothstep(0.25, 0.95, v);
        let a = u * std::f32::consts::FRAC_PI_2;
        let (wide, high) = (0.80 - 0.50 * shut, 0.50 - 0.30 * shut);
        Vec3::new(0.12 + (wide - 0.12) * a.cos().powf(0.42), -0.375 + high * a.sin().powf(0.45), z)
    };
    patch(&mut m.paint, whole(&pod, (22, 40)), color);
    let inlet = |u: f32, v: f32| pod(u, 0.0).lerp(Vec3::new(0.40, -0.10, -0.40), v);
    patch(&mut m.paint, Patch { v: (0.0, 0.18), inside: true, ..whole(&inlet, (22, 2)) }, CREAM);
    patch(&mut m.carbon, Patch { v: (0.18, 1.0), inside: true, ..whole(&inlet, (22, 3)) }, BLACK);
    for i in 0..5 {
        let v = 0.30 + i as f32 * 0.045;
        patch(&mut m.carbon, Patch { u: (0.72, 0.95), v: (v, v + 0.022), lift: 0.004, ..whole(&pod, (8, 2)) }, BLACK);
    }
    let line = |u: f32, v: f32| pod(0.30 + 0.05 * u, v * 0.62);
    patch(&mut m.paint, Patch { lift: 0.004, ..whole(&line, (1, 26)) }, CREAM);
    m.carbon.cuboid(Transform::from_xyz(0.0, -0.385, 0.12), Vec3::new(1.62, 0.022, 1.30), CARBON);
    m.carbon.cuboid(Transform::from_xyz(0.0, -0.385, 1.30), Vec3::new(1.10, 0.022, 1.20), CARBON);

    // Arms hold the wheels.
    let z = WHEEL_Z as f32;
    for s in [-1.0f32, 1.0] {
        for (z, inner) in [(-z, 0.20), (z, 0.22)] {
            for (dz, low, high) in [(-0.24, -0.24, HUB - 0.13), (0.26, -0.24, HUB - 0.13), (-0.20, 0.00, HUB + 0.12), (0.24, 0.02, HUB + 0.12)] {
                m.carbon.tube(Vec3::new(s * inner, low, z + dz), Vec3::new(s * 0.70, high, z), 0.014, CARBON);
            }
            m.carbon.tube(Vec3::new(s * inner, HUB, z), Vec3::new(s * 0.74, HUB, z), 0.020, STEEL);
        }
    }

    // Wings at both ends, each of two blades between upright plates.
    for (at, half, long, rise) in [(Vec3::new(0.0, -0.335, -2.42), 0.94, 0.30, 0.05), (Vec3::new(0.0, -0.275, -2.20), 0.92, 0.20, 0.10)] {
        let blade = Blade { at, half, long, rise, droop: 0.0, sweep: -0.16 };
        blade.build(&mut m.carbon, CARBON);
        blade.edge(&mut m.paint, CREAM);
    }
    plate(&mut m.paint, 0.945, [(-0.375, -2.30), (-0.375, -1.86), (-0.15, -1.86), (-0.23, -2.24)], color);
    plate(&mut m.carbon, 0.10, [(-0.33, -2.36), (-0.33, -2.16), (-0.20, -2.10), (-0.20, -2.26)], CARBON);
    for (y, z, long, rise) in [(0.46, 1.92, 0.30, 0.05), (0.545, 2.10, 0.18, 0.10)] {
        let blade = Blade { at: Vec3::new(0.0, y, z), half: 0.66, long, rise, droop: 0.0, sweep: 0.0 };
        blade.build(&mut m.paint, color);
        blade.edge(&mut m.paint, CREAM);
    }
    plate(&mut m.carbon, 0.665, [(0.05, 1.95), (0.05, 2.24), (0.67, 2.30), (0.60, 1.84)], CARBON);
    plate(&mut m.carbon, 0.10, [(0.08, 1.80), (0.08, 1.98), (0.47, 2.12), (0.47, 1.98)], CARBON);
    let beam = Blade { at: Vec3::new(0.0, 0.08, 1.98), half: 0.65, long: 0.18, rise: 0.05, droop: 0.0, sweep: 0.0 };
    beam.build(&mut m.carbon, CARBON);

    pipes(&mut m, EXHAUST[1], 0.055);
    for s in [-1.0f32, 1.0] {
        m.tail.cuboid(Transform::from_xyz(s * 0.665, 0.33, 2.268), Vec3::new(0.026, 0.42, 0.02), LinearRgba::WHITE);
        m.head.cuboid(Transform::from_xyz(s * 0.945, -0.20, -2.265), Vec3::new(0.024, 0.05, 0.05), LinearRgba::WHITE);
    }
    m.carbon.cuboid(Transform::from_xyz(0.0, -0.16, 2.06), Vec3::new(0.16, 0.20, 0.06), CARBON);
    m.tail.cuboid(Transform::from_xyz(0.0, -0.16, 2.096), Vec3::new(0.09, 0.14, 0.02), LinearRgba::WHITE);
    form.mirrors(&mut m, Vec3::new(0.50, 0.30, -0.42), color);
    m
}
