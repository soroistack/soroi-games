//! A long bonnet, a small cabin far back and round lamps: a grand tourer from the sixties.

use bevy::prelude::*;

use super::*;

const HULL: [[f32; 17]; 13] = [
    [-2.28, 0.40, -0.22, 0.50, -0.19, 0.55, -0.12, 0.54, -0.03, 0.46, 0.040, 0.32, 0.075, 0.16, 0.090, 0.0, 0.092],
    [-2.15, 0.62, -0.32, 0.72, -0.27, 0.78, -0.15, 0.77, 0.00, 0.68, 0.100, 0.48, 0.125, 0.24, 0.135, 0.0, 0.140],
    [-1.90, 0.80, -0.36, 0.88, -0.28, 0.93, -0.10, 0.915, 0.10, 0.80, 0.220, 0.56, 0.185, 0.28, 0.185, 0.0, 0.195],
    [-1.60, 0.88, -0.37, 0.95, -0.24, 0.99, 0.02, 0.975, 0.22, 0.83, 0.320, 0.58, 0.235, 0.29, 0.235, 0.0, 0.250],
    [-1.30, 0.90, -0.37, 0.965, -0.22, 1.00, 0.07, 0.985, 0.275, 0.83, 0.360, 0.58, 0.265, 0.29, 0.270, 0.0, 0.290],
    [-0.90, 0.88, -0.37, 0.94, -0.24, 0.975, 0.03, 0.955, 0.235, 0.82, 0.325, 0.59, 0.280, 0.29, 0.295, 0.0, 0.315],
    [-0.30, 0.85, -0.37, 0.89, -0.26, 0.915, -0.02, 0.905, 0.19, 0.82, 0.275, 0.61, 0.290, 0.30, 0.305, 0.0, 0.320],
    [0.30, 0.85, -0.37, 0.89, -0.26, 0.92, -0.02, 0.915, 0.21, 0.84, 0.288, 0.63, 0.300, 0.31, 0.305, 0.0, 0.305],
    [0.85, 0.89, -0.37, 0.95, -0.22, 0.985, 0.06, 0.97, 0.28, 0.86, 0.355, 0.64, 0.320, 0.31, 0.315, 0.0, 0.315],
    [1.30, 0.90, -0.36, 0.97, -0.20, 1.01, 0.09, 0.995, 0.31, 0.86, 0.390, 0.64, 0.335, 0.31, 0.325, 0.0, 0.325],
    [1.70, 0.86, -0.32, 0.93, -0.20, 0.975, 0.06, 0.955, 0.27, 0.83, 0.355, 0.61, 0.330, 0.30, 0.325, 0.0, 0.325],
    [2.00, 0.74, -0.24, 0.82, -0.16, 0.86, 0.02, 0.845, 0.20, 0.75, 0.295, 0.55, 0.315, 0.27, 0.325, 0.0, 0.325],
    [2.12, 0.64, -0.18, 0.71, -0.12, 0.745, 0.02, 0.735, 0.17, 0.66, 0.265, 0.49, 0.310, 0.24, 0.325, 0.0, 0.328],
];
const CABIN: [[f32; 11]; 8] = [
    [-0.32, 0.52, 0.265, 0.47, 0.290, 0.36, 0.308, 0.20, 0.314, 0.0, 0.316],
    [-0.08, 0.60, 0.280, 0.54, 0.390, 0.44, 0.460, 0.24, 0.485, 0.0, 0.490],
    [0.25, 0.64, 0.285, 0.58, 0.490, 0.475, 0.605, 0.26, 0.640, 0.0, 0.648],
    [0.55, 0.645, 0.290, 0.585, 0.515, 0.475, 0.645, 0.26, 0.682, 0.0, 0.690],
    [0.90, 0.63, 0.300, 0.57, 0.490, 0.455, 0.610, 0.25, 0.645, 0.0, 0.653],
    [1.35, 0.57, 0.310, 0.50, 0.420, 0.39, 0.505, 0.21, 0.535, 0.0, 0.542],
    [1.75, 0.48, 0.320, 0.41, 0.358, 0.31, 0.398, 0.17, 0.413, 0.0, 0.417],
    [1.99, 0.38, 0.312, 0.32, 0.322, 0.24, 0.332, 0.13, 0.338, 0.0, 0.340],
];

pub fn car(color: LinearRgba) -> Model {
    let mut m = Model::default();
    let form = Form { hull: &HULL, cabin: &CABIN, round: (0.10, 0.12), mouth: -0.07 };
    form.shell(&mut m, color);
    let (nose, tail) = (form.nose(), form.tail());

    form.on_cabin(&mut m.glass, (0.0, 1.0), (-0.32, 1.30), (20, 40), 0.0, BLACK);
    form.on_cabin(&mut m.paint, (0.0, 1.0), (1.28, 1.99), (20, 20), 0.003, color);
    form.on_cabin(&mut m.paint, (0.40, 0.56), (-0.30, 1.32), (5, 40), 0.005, color);
    form.on_cabin(&mut m.paint, (0.54, 1.0), (0.28, 0.84), (12, 16), 0.005, color);
    form.on_cabin(&mut m.paint, (0.0, 0.50), (0.76, 0.86), (10, 4), 0.004, color);
    // Bright frames around the glass.
    form.on_cabin(&mut m.carbon, (0.0, 0.05), (-0.30, 1.30), (1, 40), 0.007, STEEL);
    form.on_cabin(&mut m.carbon, (0.56, 1.0), (0.262, 0.282), (12, 1), 0.008, STEEL);
    form.on_cabin(&mut m.carbon, (0.40, 1.0), (1.275, 1.295), (12, 1), 0.008, STEEL);

    // A ring of cream around the nose, and one wide stripe that starts there.
    form.on_hull(&mut m.paint, (0.0, 1.0), (nose + 0.004, nose + 0.14), (30, 6), 0.003, CREAM);
    form.on_hull(&mut m.paint, (0.90, 1.0), (nose + 0.13, -0.34), (4, 40), 0.003, CREAM);
    form.on_cabin(&mut m.paint, (0.84, 1.0), (0.30, 0.83), (4, 12), 0.009, CREAM);
    form.on_cabin(&mut m.paint, (0.78, 1.0), (1.31, 1.97), (4, 18), 0.007, CREAM);
    form.number(&mut m.paint, 0.36, 0.24, 0.21);

    // Bars across the mouth, a bulge on the bonnet and gills behind the wheels.
    for y in [-0.14, -0.09, -0.04, 0.01] {
        m.carbon.tube(Vec3::new(-0.44, y, nose + 0.05), Vec3::new(0.44, y, nose + 0.05), 0.007, STEEL);
    }
    let bulge = |u: f32, v: f32| {
        let z = -1.75 + 1.30 * v;
        let size = (v * std::f32::consts::PI).sin().max(0.0).sqrt();
        let p = form.hull(0.86 + 0.14 * u, z);
        p + Vec3::Y * 0.045 * size * (u * std::f32::consts::FRAC_PI_2).sin().sqrt()
    };
    patch(&mut m.paint, Patch { lift: 0.002, ..whole(&bulge, (10, 30)) }, color);
    patch(&mut m.paint, Patch { u: (0.28, 1.0), lift: 0.005, ..whole(&bulge, (10, 30)) }, CREAM);
    for i in 0..4 {
        let z = -0.76 + i as f32 * 0.095;
        let gill = |u: f32, v: f32| form.hull(0.24 + 0.20 * u, z + 0.05 * v + 0.03 * u);
        patch(&mut m.carbon, Patch { lift: 0.004, ..whole(&gill, (8, 2)) }, BLACK);
    }
    for z in [-0.20, 0.72] {
        form.on_hull(&mut m.carbon, (0.14, 0.62), (z, z + 0.007), (20, 1), 0.002, BLACK);
    }

    lamp(&mut m, Vec3::new(0.70, 0.10, -2.06), Vec3::new(0.16, 0.10, -1.0), 0.125, true);
    lamp(&mut m, Vec3::new(0.40, -0.24, -2.22), Vec3::new(0.05, 0.0, -1.0), 0.060, true);
    for x in [0.38, 0.60] {
        lamp(&mut m, Vec3::new(x, 0.11, tail + form.bow(x, tail) + 0.01), Vec3::new(x * 0.15, 0.0, 1.0), 0.078, false);
    }
    // Slim bumpers.
    for (z, y, way) in [(nose + 0.10, -0.20, -1.0f32), (tail + 0.02, -0.06, 1.0)] {
        for s in [-1.0f32, 1.0] {
            let line = [(0.34, 0.03), (0.60, 0.0), (0.80, -0.10), (0.93, -0.32)].map(|(x, out)| Vec3::new(s * x, y, z + way * out));
            for pair in line.windows(2) {
                m.carbon.tube(pair[0], pair[1], 0.022, STEEL);
            }
        }
    }
    // The tail turns up at its end.
    let duck = |u: f32, v: f32| {
        let x = 0.66 * (1.0 - u);
        let edge = 1.0 - (x / 0.70).powi(4);
        Vec3::new(x, 0.315 - 0.05 * (x / 0.66).powi(2) + 0.085 * edge * v * v, 1.90 + 0.27 * v - 0.12 * x * x)
    };
    patch(&mut m.paint, whole(&duck, (20, 8)), color);
    patch(&mut m.paint, Patch { inside: true, lift: -0.012, ..whole(&duck, (20, 8)) }, color);

    lip(&mut m, -2.12, 0.34);
    form.mirrors(&mut m, Vec3::new(0.82, 0.40, -0.98), STEEL);
    pipes(&mut m, EXHAUST[3], 0.050);
    pipes(&mut m, EXHAUST[3] - Vec3::X * 0.12, 0.050);
    m
}
