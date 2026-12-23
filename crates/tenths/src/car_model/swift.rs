//! A low coupe with its engine in the middle.

use bevy::prelude::*;

use super::*;

const NOSE: f32 = -2.24;
const TAIL: f32 = 2.14;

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


pub fn car(color: LinearRgba) -> Model {
    let mut m = Model::default();
    let form = Form { hull: &HULL, cabin: &CABIN, round: (0.30, 0.15), mouth: -0.275 };
    form.shell(&mut m, color);
    let hull = |u: f32, z: f32| form.hull(u, z);
    let cabin = |u: f32, z: f32| form.cabin(u, z);
    let bow = |x: f32, z: f32| form.bow(x, z);
    let on_hull = |u: (f32, f32), v: (f32, f32), steps, lift| Patch { u, v, lift, ..whole(&hull, steps) };
    for y in [-0.315, -0.265, -0.215] {
        let slat = |u: f32, v: f32| {
            let x = 0.76 * (1.0 - u);
            Vec3::new(x, y + 0.010 * v, NOSE + 0.030 + bow(x, NOSE) + 0.02 * v)
        };
        patch(&mut m.carbon, Patch { inside: true, ..whole(&slat, (16, 1)) }, LinearRgba::rgb(0.05, 0.052, 0.056));
    }

    // Glass all around, then the roof, its long arch and the engine cover over it.
    let on_cabin = |u: (f32, f32), v: (f32, f32), steps, lift| Patch { u, v, lift, ..whole(&cabin, steps) };
    patch(&mut m.glass, on_cabin((0.0, 1.0), (-0.98, 0.86), (20, 40), 0.0), BLACK);
    patch(&mut m.paint, on_cabin((0.0, 1.0), (0.84, 2.05), (20, 26), 0.003), color);
    patch(&mut m.paint, on_cabin((0.42, 0.53), (-0.96, 0.86), (4, 40), 0.005), color);
    patch(&mut m.paint, on_cabin((0.53, 1.0), (0.02, 0.86), (12, 20), 0.005), color);
    for i in 0..6 {
        let z = 0.96 + i as f32 * 0.095;
        patch(&mut m.carbon, on_cabin((0.60, 1.0), (z, z + 0.050), (8, 2), 0.006), BLACK);
    }

    // A stripe from nose to tail with a thin line beside it.
    for (from, to) in [(0.955, 1.0), (0.915, 0.93)] {
        patch(&mut m.paint, on_hull((from, to), (NOSE + 0.02, -0.96), (3, 30), 0.003), CREAM);
    }
    for (from, to) in [(0.885, 1.0), (0.79, 0.825)] {
        patch(&mut m.paint, on_cabin((from, to), (0.05, 0.93), (4, 20), 0.008), CREAM);
    }

    // Joints of the doors and the bonnet.
    for z in [-0.72, 0.36] {
        patch(&mut m.carbon, on_hull((0.14, 0.60), (z, z + 0.007), (20, 1), 0.002), BLACK);
    }
    patch(&mut m.carbon, on_hull((0.725, 0.732), (-2.0, -0.95), (1, 24), 0.002), BLACK);
    // Air for the engine goes in behind the doors, and out behind the front wheels.
    let intake = |u: f32, v: f32| hull(0.20 + 0.27 * u, (0.40 + 0.16 * u) + (0.27 - 0.13 * u) * v);
    patch(&mut m.carbon, Patch { lift: 0.004, ..whole(&intake, (10, 8)) }, BLACK);
    let gill = |u: f32, v: f32| hull(0.17 + 0.20 * u, (-0.80 - 0.05 * u) + 0.10 * v - 0.02);
    patch(&mut m.carbon, Patch { lift: 0.004, ..whole(&gill, (8, 3)) }, BLACK);
    for i in 0..4 {
        let z = -1.42 + i as f32 * 0.075;
        patch(&mut m.carbon, on_hull((0.545, 0.66), (z, z + 0.038), (6, 2), 0.004), BLACK);
    }

    // Slim lamps that run back along the shoulders.
    let lamp = |u: f32, v: f32| hull(0.44 + 0.20 * u, -2.10 + 0.10 * u + (0.30 - 0.14 * u) * v);
    patch(&mut m.glass, Patch { lift: 0.004, ..whole(&lamp, (10, 10)) }, BLACK);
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

    lip(&mut m, -2.27, 0.30);
    form.mirrors(&mut m, Vec3::new(0.84, 0.385, -0.62), color);
    pipes(&mut m, EXHAUST[0], 0.078);

    diffuser(&mut m, 2.14);

    // A slim blade over the tail on two fins. It stays below the roof, so it hides nothing from behind.
    let wing = Blade { at: Vec3::new(0.0, 0.545, 1.86), half: 0.90, long: 0.25, rise: 0.035, droop: 0.10, sweep: 0.13 };
    wing.build(&mut m.carbon, CARBON);
    wing.edge(&mut m.paint, CREAM);
    plate(&mut m.carbon, 0.56, [(0.30, 1.72), (0.30, 2.05), (0.545, 2.02), (0.545, 1.86)], CARBON);
    m
}
