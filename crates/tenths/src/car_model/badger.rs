//! A short rally car with a big wing on its roof.

use bevy::prelude::*;

use super::*;

const HULL: [[f32; 17]; 13] = [
    [-1.98, 0.74, -0.36, 0.78, -0.30, 0.80, -0.20, 0.79, -0.02, 0.74, 0.100, 0.55, 0.155, 0.28, 0.165, 0.0, 0.168],
    [-1.90, 0.80, -0.37, 0.85, -0.27, 0.88, -0.12, 0.87, 0.08, 0.80, 0.190, 0.57, 0.215, 0.29, 0.225, 0.0, 0.228],
    [-1.72, 0.92, -0.37, 0.97, -0.20, 1.00, 0.05, 0.985, 0.24, 0.86, 0.310, 0.60, 0.275, 0.30, 0.275, 0.0, 0.278],
    [-1.30, 0.95, -0.37, 1.00, -0.15, 1.025, 0.14, 1.010, 0.31, 0.87, 0.375, 0.61, 0.325, 0.30, 0.325, 0.0, 0.325],
    [-0.88, 0.92, -0.37, 0.97, -0.18, 0.995, 0.08, 0.975, 0.28, 0.86, 0.350, 0.62, 0.355, 0.31, 0.360, 0.0, 0.360],
    [-0.55, 0.87, -0.37, 0.885, -0.20, 0.905, 0.02, 0.905, 0.25, 0.85, 0.340, 0.64, 0.375, 0.32, 0.385, 0.0, 0.385],
    [0.20, 0.87, -0.37, 0.885, -0.20, 0.905, 0.02, 0.905, 0.26, 0.85, 0.355, 0.65, 0.390, 0.33, 0.395, 0.0, 0.395],
    [0.50, 0.87, -0.37, 0.89, -0.20, 0.915, 0.03, 0.91, 0.27, 0.85, 0.360, 0.65, 0.392, 0.33, 0.397, 0.0, 0.397],
    [0.88, 0.92, -0.37, 0.97, -0.18, 0.995, 0.08, 0.975, 0.30, 0.865, 0.378, 0.66, 0.395, 0.33, 0.400, 0.0, 0.400],
    [1.30, 0.95, -0.37, 1.00, -0.15, 1.030, 0.14, 1.015, 0.335, 0.88, 0.400, 0.66, 0.410, 0.33, 0.415, 0.0, 0.415],
    [1.70, 0.93, -0.34, 0.975, -0.16, 1.00, 0.08, 0.98, 0.31, 0.87, 0.390, 0.66, 0.415, 0.33, 0.420, 0.0, 0.420],
    [1.90, 0.86, -0.30, 0.89, -0.15, 0.905, 0.06, 0.90, 0.30, 0.84, 0.390, 0.65, 0.420, 0.33, 0.425, 0.0, 0.425],
    [1.98, 0.82, -0.28, 0.85, -0.14, 0.865, 0.06, 0.86, 0.29, 0.80, 0.385, 0.63, 0.420, 0.32, 0.425, 0.0, 0.425],
];
const CABIN: [[f32; 11]; 8] = [
    [-0.76, 0.60, 0.330, 0.55, 0.355, 0.42, 0.375, 0.22, 0.382, 0.0, 0.384],
    [-0.52, 0.70, 0.340, 0.64, 0.460, 0.54, 0.545, 0.30, 0.565, 0.0, 0.570],
    [-0.15, 0.775, 0.345, 0.715, 0.560, 0.62, 0.700, 0.34, 0.735, 0.0, 0.742],
    [0.18, 0.79, 0.350, 0.73, 0.600, 0.64, 0.765, 0.35, 0.800, 0.0, 0.807],
    [0.90, 0.79, 0.360, 0.73, 0.600, 0.635, 0.775, 0.35, 0.810, 0.0, 0.817],
    [1.45, 0.77, 0.370, 0.715, 0.585, 0.62, 0.745, 0.34, 0.780, 0.0, 0.787],
    [1.72, 0.74, 0.380, 0.68, 0.540, 0.59, 0.660, 0.32, 0.685, 0.0, 0.690],
    [1.94, 0.69, 0.390, 0.62, 0.450, 0.53, 0.500, 0.29, 0.515, 0.0, 0.518],
];

pub fn car(color: LinearRgba) -> Model {
    let mut m = Model::default();
    let form = Form { hull: &HULL, cabin: &CABIN, round: (0.16, 0.05), mouth: -0.24 };
    form.shell(&mut m, color);
    let (nose, tail) = (form.nose(), form.tail());

    form.on_cabin(&mut m.glass, (0.0, 1.0), (-0.76, 1.94), (20, 54), 0.0, BLACK);
    // The roof, and a frame around every window.
    form.on_cabin(&mut m.paint, (0.53, 1.0), (0.10, 1.52), (12, 28), 0.005, color);
    form.on_cabin(&mut m.paint, (0.42, 0.54), (-0.74, 1.94), (4, 54), 0.006, color);
    for (from, to) in [(0.36, 0.42), (1.02, 1.13), (1.60, 1.94)] {
        form.on_cabin(&mut m.paint, (0.0, 0.50), (from, to), (12, 6), 0.004, color);
    }
    form.on_cabin(&mut m.paint, (0.0, 0.09), (-0.70, 1.94), (2, 54), 0.004, color);
    form.on_cabin(&mut m.paint, (0.42, 1.0), (1.84, 1.94), (12, 3), 0.005, color);

    // A scoop on the roof and a rack of lamps on the bonnet: this one drives at night in the woods.
    m.paint.hexa(
        [
            Vec3::new(-0.17, 0.78, 0.55), Vec3::new(0.17, 0.78, 0.55), Vec3::new(0.20, 0.78, 0.22), Vec3::new(-0.20, 0.78, 0.22),
            Vec3::new(-0.15, 0.83, 0.55), Vec3::new(0.15, 0.83, 0.55), Vec3::new(0.18, 0.875, 0.24), Vec3::new(-0.18, 0.875, 0.24),
        ],
        color,
    );
    m.carbon.cuboid(Transform::from_xyz(0.0, 0.842, 0.232), Vec3::new(0.32, 0.045, 0.02), BLACK);
    for x in [0.17, 0.50] {
        lamp(&mut m, Vec3::new(x, 0.12, -2.09 + x * 0.1), Vec3::new(x * 0.12, 0.0, -1.0), 0.105, true);
    }
    m.carbon.cuboid(Transform::from_xyz(0.0, 0.0, -2.02), Vec3::new(1.20, 0.035, 0.05), CARBON);
    // Square lamps at the corners.
    let square = |u: f32, v: f32| {
        let x = 0.60 + 0.20 * (1.0 - u);
        Vec3::new(x, -0.06 + 0.15 * v, nose + form.bow(x, nose) - 0.022)
    };
    patch(&mut m.glass, Patch { inside: false, ..whole(&square, (6, 4)) }, BLACK);
    patch(&mut m.head, Patch { u: (0.15, 0.85), v: (0.2, 0.8), lift: 0.006, ..whole(&square, (6, 4)) }, LinearRgba::WHITE);

    // Two wide stripes that run off to one side of the bonnet, over the roof and down the back.
    for (from, to) in [(0.86, 1.0), (0.79, 0.83)] {
        form.on_hull(&mut m.paint, (from, to), (nose + 0.02, -0.74), (4, 24), 0.003, CREAM);
    }
    for (from, to) in [(0.86, 1.0), (0.79, 0.83)] {
        form.on_cabin(&mut m.paint, (from, to), (0.12, 1.50), (4, 24), 0.008, CREAM);
    }
    // Along the sides a band of cream, broken by the number.
    form.on_hull(&mut m.paint, (0.16, 0.22), (-0.84, 0.84), (3, 30), 0.003, CREAM);
    form.number(&mut m.paint, 0.34, -0.08, 0.20);
    for z in [-0.62, 0.42] {
        form.on_hull(&mut m.carbon, (0.14, 0.62), (z, z + 0.007), (20, 1), 0.002, BLACK);
    }
    for i in 0..5 {
        let z = -1.62 + i as f32 * 0.09;
        form.on_hull(&mut m.carbon, (0.74, 0.83), (z, z + 0.045), (5, 2), 0.004, BLACK);
    }
    // Bolts hold wide arches on.
    for w in [-WHEEL_Z as f32, WHEEL_Z as f32] {
        for i in 0..9 {
            let a = (0.08 + 0.105 * i as f32) * std::f32::consts::PI;
            let (z, y) = (w - a.cos() * 0.50, HUB + a.sin() * 0.50);
            let u = (0..60).map(|k| 0.10 + k as f32 * 0.008).min_by(|a, b| (form.hull(*a, z).y - y).abs().total_cmp(&(form.hull(*b, z).y - y).abs())).unwrap();
            let p = form.hull(u, z);
            for s in [-1.0f32, 1.0] {
                m.carbon.lathe(Vec3::new(s * (p.x - 0.004), p.y, p.z), Vec3::new(s * (p.x + 0.008), p.y, p.z), &[(0.0, 0.013), (0.8, 0.012), (1.0, 0.0)], 8, |_| STEEL);
            }
        }
    }

    // Tall lamps at the back.
    let back = |x: f32, y: f32| Vec3::new(x, y, tail + form.bow(x, tail) - 0.012);
    let tall = |u: f32, v: f32| back(0.82 - 0.17 * u, 0.02 + 0.28 * v);
    patch(&mut m.glass, Patch { inside: true, ..whole(&tall, (4, 6)) }, BLACK);
    for v in [(0.08, 0.30), (0.39, 0.61), (0.70, 0.92)] {
        patch(&mut m.tail, Patch { u: (0.12, 0.88), v, lift: -0.008, inside: true, ..whole(&tall, (4, 2)) }, LinearRgba::WHITE);
    }

    lip(&mut m, -2.06, 0.16);
    diffuser(&mut m, 1.98);
    form.mirrors(&mut m, Vec3::new(0.94, 0.47, -0.48), color);
    pipes(&mut m, EXHAUST[2], 0.062);
    // Flaps behind the wheels keep the stones down.
    for z in [-0.84, 1.76] {
        plate(&mut m.carbon, 0.90, [(-0.44, z), (-0.44, z + 0.012), (-0.18, z + 0.012), (-0.18, z)], BLACK);
        for s in [-1.0f32, 1.0] {
            m.paint.cuboid(Transform::from_xyz(s * 0.88, -0.32, z), Vec3::new(0.22, 0.24, 0.012), color);
        }
    }

    // The wing stands on the edge of the roof.
    for (y, z, long, rise) in [(0.90, 1.52, 0.36, 0.06), (1.00, 1.72, 0.20, 0.09)] {
        let wing = Blade { at: Vec3::new(0.0, y, z), half: 0.74, long, rise, droop: 0.0, sweep: 0.0 };
        wing.build(&mut m.paint, color);
        wing.edge(&mut m.paint, CREAM);
    }
    plate(&mut m.carbon, 0.745, [(0.66, 1.60), (0.62, 1.86), (1.10, 1.96), (1.00, 1.46)], CARBON);
    plate(&mut m.carbon, 0.28, [(0.74, 1.46), (0.70, 1.62), (0.91, 1.76), (0.91, 1.60)], CARBON);
    m
}
