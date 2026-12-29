//! A big coupe with a flat bonnet and a blower that sticks out of it.

use bevy::prelude::*;

use super::Stuff::*;
use super::cockpit::furnish;
use super::skin::{area, block, path};
use super::*;

const HULL: [[f32; 17]; 13] = [
    [-2.30, 0.84, -0.33, 0.88, -0.26, 0.90, -0.10, 0.89, 0.10, 0.82, 0.225, 0.58, 0.262, 0.29, 0.272, 0.0, 0.274],
    [-2.18, 0.88, -0.36, 0.925, -0.25, 0.945, -0.06, 0.935, 0.16, 0.85, 0.285, 0.60, 0.312, 0.30, 0.322, 0.0, 0.324],
    [-1.85, 0.92, -0.37, 0.965, -0.22, 0.985, 0.02, 0.970, 0.23, 0.87, 0.335, 0.62, 0.345, 0.31, 0.355, 0.0, 0.355],
    [-1.30, 0.94, -0.37, 0.995, -0.16, 1.020, 0.12, 1.005, 0.29, 0.88, 0.370, 0.63, 0.365, 0.32, 0.375, 0.0, 0.375],
    [-0.88, 0.92, -0.37, 0.965, -0.20, 0.990, 0.05, 0.970, 0.26, 0.87, 0.355, 0.64, 0.375, 0.32, 0.385, 0.0, 0.385],
    [-0.40, 0.89, -0.37, 0.910, -0.22, 0.935, 0.00, 0.925, 0.24, 0.86, 0.340, 0.65, 0.385, 0.32, 0.392, 0.0, 0.392],
    [0.30, 0.89, -0.37, 0.910, -0.22, 0.935, 0.01, 0.930, 0.25, 0.86, 0.350, 0.65, 0.390, 0.32, 0.395, 0.0, 0.395],
    [0.82, 0.92, -0.37, 0.965, -0.20, 0.995, 0.05, 0.985, 0.31, 0.88, 0.405, 0.66, 0.398, 0.33, 0.398, 0.0, 0.398],
    [1.30, 0.95, -0.37, 1.015, -0.16, 1.050, 0.13, 1.035, 0.35, 0.90, 0.445, 0.67, 0.415, 0.33, 0.410, 0.0, 0.410],
    [1.75, 0.93, -0.35, 0.985, -0.18, 1.015, 0.08, 1.000, 0.33, 0.88, 0.435, 0.66, 0.428, 0.33, 0.428, 0.0, 0.428],
    [2.05, 0.89, -0.31, 0.935, -0.17, 0.960, 0.05, 0.950, 0.30, 0.85, 0.415, 0.64, 0.435, 0.32, 0.440, 0.0, 0.440],
    [2.24, 0.86, -0.27, 0.895, -0.15, 0.915, 0.04, 0.905, 0.28, 0.82, 0.400, 0.62, 0.435, 0.31, 0.445, 0.0, 0.446],
    [2.30, 0.85, -0.25, 0.880, -0.14, 0.900, 0.04, 0.890, 0.275, 0.81, 0.393, 0.61, 0.430, 0.31, 0.440, 0.0, 0.441],
];
const CABIN: [[f32; 11]; 8] = [
    [-0.62, 0.60, 0.345, 0.55, 0.365, 0.42, 0.380, 0.22, 0.387, 0.0, 0.389],
    [-0.40, 0.69, 0.350, 0.63, 0.450, 0.53, 0.520, 0.29, 0.540, 0.0, 0.545],
    [-0.05, 0.745, 0.355, 0.685, 0.545, 0.59, 0.660, 0.32, 0.692, 0.0, 0.698],
    [0.28, 0.755, 0.360, 0.695, 0.575, 0.60, 0.712, 0.33, 0.746, 0.0, 0.752],
    [0.78, 0.745, 0.375, 0.685, 0.565, 0.585, 0.695, 0.32, 0.728, 0.0, 0.734],
    [1.25, 0.71, 0.400, 0.635, 0.505, 0.53, 0.600, 0.29, 0.628, 0.0, 0.633],
    [1.70, 0.65, 0.420, 0.565, 0.450, 0.46, 0.492, 0.25, 0.508, 0.0, 0.511],
    [2.02, 0.57, 0.418, 0.49, 0.428, 0.39, 0.438, 0.21, 0.444, 0.0, 0.446],
];

pub static FORM: Form = Form {
    hull: &HULL,
    cabin: &CABIN,
    round: (0.09, 0.05),
    mouth: -0.02,
    cuts: (-1.78, 1.78),
    over: Form::cabin,
    over_z: (-0.62, 2.02),
    hole: (-0.46, 1.50),
    door: Vec3::new(0.12, -0.025, 0.30),
    top: Vec3::new(0.0, 0.52, 0.36),
    marks,
};

fn marks(ink: &mut Ink, s: &Spot) {
    if s.over {
        let q = Vec2::new(s.u, s.z);
        ink.window(area(q, &[(0.580, -0.44), (1.4, -0.53), (1.4, 0.02), (0.585, 0.04)], 0.014), 0.018);
        ink.window(area(q, &[(0.10, -0.36), (0.10, 0.62), (0.37, 0.64), (0.38, -0.14)], 0.014), 0.012);
        // Slats over the small window behind the door and the big one at the back.
        ink.vent(area(q, &[(0.12, 0.78), (0.37, 0.80), (0.30, 1.22), (0.15, 1.10)], 0.012), q.y + q.x * 0.3, 0.075);
        ink.vent(area(q, &[(0.585, 1.02), (1.4, 1.00), (1.4, 1.72), (0.62, 1.70)], 0.016), q.y, 0.105);
        ink.gap(if q.x < 0.46 { q.y - 0.70 } else { 9.0 });
        ink.fold(path(q, &[(0.74, 0.10), (0.74, 0.92)]), 0.004, 0.02);
        ink.gap(area(q, &[(0.54, 0.94), (1.4, 0.92), (1.4, 1.80), (0.58, 1.78)], 0.02));
        return;
    }
    let (side, top) = (s.side(), s.top());
    ink.gap(s.z - FORM.cuts.0);
    ink.gap(s.z - FORM.cuts.1);
    if s.u < 0.60 {
        ink.gap(path(side, &[(-0.50, 0.40), (-0.525, 0.0), (-0.49, -0.24), (-0.44, -0.295), (0.62, -0.295), (0.69, -0.23), (0.72, 0.02), (0.72, 0.42)]));
        ink.handle(side - Vec2::new(0.55, 0.215));
        // A hard edge along the hip, and gills behind the front wheel.
        ink.fold(path(side, &[(-0.88, 0.185), (0.62, 0.165), (0.86, 0.23)]), 0.0075, 0.030);
        ink.fold(path(side, &[(-0.86, -0.175), (0.86, -0.175)]), -0.006, 0.030);
        for i in 0..3 {
            let x = -0.80 + i as f32 * 0.085;
            ink.hole(area(side, &[(x, 0.12), (x + 0.045, 0.12), (x + 0.045, -0.10), (x, -0.10)], 0.008));
        }
        ink.trim(block(side - Vec2::new(-2.02, 0.05), Vec2::new(0.075, 0.022), 0.012));
        ink.trim(block(side - Vec2::new(2.02, 0.06), Vec2::new(0.075, 0.022), 0.012));
        ink.gap(if side.x > -0.86 && side.x < 0.86 { side.y + 0.318 } else { 9.0 });
        ink.cap(side - Vec2::new(1.24, 0.375), 0.060);
    } else {
        // The bonnet has a hole in the middle for what does not fit under it.
        ink.hole(area(top, &[(-0.1, -1.62), (0.225, -1.62), (0.225, -0.92), (-0.1, -0.92)], 0.03));
        ink.fold(area(top, &[(-0.1, -1.62), (0.225, -1.62), (0.225, -0.92), (-0.1, -0.92)], 0.03) - 0.022, 0.012, 0.022);
        ink.gap(path(top, &[(0.76, -1.78), (0.75, -1.20), (0.70, -0.72), (0.62, -0.645), (0.0, -0.64)]));
        ink.vent(area(top, &[(0.40, -1.44), (0.60, -1.44), (0.58, -1.08), (0.40, -1.08)], 0.015), top.y, 0.060);
        for p in [(0.66, -1.70), (0.60, -0.76)] {
            ink.bolt((top - Vec2::from(p)).length(), 0.016);
        }
        ink.fold(path(top, &[(0.34, -2.10), (0.33, -0.74)]), 0.009, 0.030);
        ink.gap(path(top, &[(0.72, 1.98), (0.72, 1.60)]));
    }
}

pub fn car() -> Model {
    let mut m = Model::default();
    let form = &FORM;
    form.shell(&mut m);
    let (nose, tail) = (form.nose(), form.tail());
    form.on_over(&mut m.body[Paint], (0.0, 1.0), form.over_z, (32, 80), 0.0, ANY);
    form.on_over(&mut m.glass[Glass], (0.0, 1.0), (-0.62, 1.84), (16, 38), -0.004, ANY);
    furnish(&mut m, form, 5, 1.10);
    trim::wipers(&mut m, form);
    blower(&mut m.body);

    // The grille: four round lamps in a dark mouth with bright bars, and a beam of steel below.
    let face = |x: f32, y: f32, out: f32| Vec3::new(x, y, nose + form.bow(x, nose) - out);
    for y in [-0.115, -0.035, 0.045, 0.125] {
        let bar = |u: f32, v: f32| face(0.36 * (1.0 - u), y + 0.012 * v, 0.004);
        patch(&mut m.front[Chrome], Patch { inside: true, ..whole(&bar, (10, 1)) }, SILVER);
    }
    m.front[Rim].cuboid(Transform::from_translation(face(0.0, 0.011, 0.014)), Vec3::new(0.15, 0.085, 0.012), ANY);
    let frame = |u: f32, v: f32| face(0.80 * (1.0 - u), -0.155 + 0.325 * v, -0.012);
    patch(&mut m.front[Grille], Patch { inside: true, ..whole(&frame, (14, 2)) }, BLACK);
    for x in [0.485, 0.700] {
        lamp(&mut m.front, &mut m.glass, face(x, 0.012, 0.012), Vec3::new(x * 0.10, 0.0, -1.0), 0.098, true);
    }
    let beam = |to: &mut Shape, end: f32, way: f32, y: f32| {
        for s in [-1.0f32, 1.0] {
            let line = [0.0, 0.30, 0.60, 0.82, 0.93].map(|x: f32| Vec3::new(s * x, y, end + way * (0.075 - 0.10 * x * x) - way * 0.10 * smoothstep(0.80, 0.94, x)));
            for pair in line.windows(2) {
                let (a, b) = if s > 0.0 { (pair[0], pair[1]) } else { (pair[1], pair[0]) };
                let (h, d) = (Vec3::Y * 0.050, Vec3::Z * 0.030);
                to.hexa([a - h - d, b - h - d, b - h + d, a - h + d, a + h - d, b + h - d, b + h + d, a + h + d], SILVER * 0.8);
            }
        }
    };
    beam(&mut m.front[Chrome], nose, -1.0, -0.225);
    beam(&mut m.rear[Chrome], tail, 1.0, -0.120);
    for s in [-1.0f32, 1.0] {
        for (end, way, y) in [(nose, -1.0f32, -0.225), (tail, 1.0, -0.120)] {
            let to = if way < 0.0 { &mut m.front[Rubber] } else { &mut m.rear[Rubber] };
            to.cuboid(Transform::from_xyz(s * 0.40, y, end + way * 0.095), Vec3::new(0.055, 0.135, 0.050), BLACK);
        }
    }

    // Three upright lamps on each side of the tail, in a dark band.
    let back = |x: f32, y: f32| Vec3::new(x, y, tail + form.bow(x, tail) - 0.014);
    let band = |u: f32, v: f32| back(0.86 * (1.0 - u), 0.055 + 0.215 * v);
    patch(&mut m.rear[Trim], whole(&band, (16, 3)), BLACK);
    for k in 0..3 {
        let x = 0.785 - 0.150 * k as f32;
        let block = |u: f32, v: f32| back(x + 0.055 * (1.0 - 2.0 * u), 0.080 + 0.165 * v);
        patch(&mut m.rear[Tail], Patch { v: (0.0, 1.0), lift: 0.006, ..whole(&block, (2, 3)) }, ANY);
        patch(&mut m.rear[Brake], Patch { u: (0.22, 0.78), v: (0.14, 0.86), lift: 0.010, ..whole(&block, (2, 3)) }, ANY);
        patch(&mut m.glass[Lens], Patch { lift: 0.020, ..whole(&block, (3, 4)) }, LinearRgba::rgb(0.5, 0.01, 0.01));
    }
    m.rear[Chrome].lathe(back(0.0, 0.160), back(0.0, 0.160) + Vec3::Z * 0.030, &[(0.0, 0.066), (0.7, 0.064), (1.0, 0.050), (1.0, 0.0)], 28, |_| SILVER);

    lip(&mut m, -2.33, 0.10);
    diffuser(&mut m, 2.26);
    form.mirrors(&mut m, Vec3::new(0.93, 0.455, -0.40), Chrome);
    pipes(&mut m.rear, EXHAUST[5], 0.084);
    // Pipes as thick as an arm run along the sills.
    for s in [-1.0f32, 1.0] {
        m.body[Chrome].lathe(Vec3::new(s * 0.955, -0.320, -0.84), Vec3::new(s * 0.955, -0.320, 0.84), &[(0.0, 0.0), (0.004, 0.040), (0.05, 0.052), (0.95, 0.052), (0.996, 0.040), (1.0, 0.0)], 20, |_| STEEL);
        for z in [-0.55, 0.0, 0.55] {
            m.body[Trim].lathe(Vec3::new(s * 0.955, -0.320, z - 0.014), Vec3::new(s * 0.955, -0.320, z + 0.014), &[(0.0, 0.056), (1.0, 0.056)], 20, |_| BLACK);
        }
    }

    // The boot ends in a tall lip from side to side.
    let duck = |u: f32, v: f32| {
        let x = 0.84 * (1.0 - u);
        let edge = 1.0 - (x / 0.88).powi(6);
        Vec3::new(x, 0.440 - 0.035 * (x / 0.84).powi(4) + 0.165 * edge * v * v, 1.98 + 0.36 * v - 0.05 * x * x)
    };
    patch(&mut m.wing[Paint], whole(&duck, (22, 8)), ANY);
    patch(&mut m.wing[Paint], Patch { inside: true, lift: -0.016, ..whole(&duck, (22, 8)) }, ANY);
    let edge = |u: f32, v: f32| duck(u, 1.0) + Vec3::Y * (0.006 - 0.026 * v);
    patch(&mut m.wing[Rim], Patch { lift: 0.002, ..whole(&edge, (22, 1)) }, ANY);
    m
}

/// Rotors in a ribbed case, a belt before them and a mouth with three flaps on top.
fn blower(m: &mut Clay) {
    m[Trim].cuboid(Transform::from_xyz(0.0, 0.245, -1.27), Vec3::new(0.50, 0.05, 0.78), DARK);
    m[Metal].cuboid(Transform::from_xyz(0.0, 0.325, -1.25), Vec3::new(0.30, 0.15, 0.54), STEEL * 0.85);
    m[Rim].cuboid(Transform::from_xyz(0.0, 0.428, -1.25), Vec3::new(0.27, 0.075, 0.50), ANY);
    for k in 0..8 {
        m[Metal].cuboid(Transform::from_xyz(0.0, 0.428, -1.46 + 0.06 * k as f32), Vec3::new(0.300, 0.090, 0.012), STEEL * 0.8);
    }
    // Petrol comes along both sides, with a nozzle for each cylinder.
    for s in [-1.0f32, 1.0] {
        m[Chrome].tube(Vec3::new(s * 0.172, 0.405, -1.49), Vec3::new(s * 0.172, 0.405, -1.02), 0.010, SILVER);
        m[Rubber].tube(Vec3::new(s * 0.172, 0.405, -1.02), Vec3::new(s * 0.10, 0.36, -0.95), 0.008, LinearRgba::rgb(0.5, 0.03, 0.02));
        for k in 0..4 {
            let at = Vec3::new(s * 0.172, 0.405, -1.43 + 0.12 * k as f32);
            m[Metal].lathe(at + Vec3::Y * 0.016, at - Vec3::new(s * 0.030, 0.050, 0.0), &[(0.0, 0.0), (0.0, 0.013), (0.5, 0.013), (0.5, 0.008), (1.0, 0.008)], 10, |_| STEEL);
        }
    }
    // The belt around two wheels.
    for (y, r) in [(0.285, 0.080), (0.430, 0.052)] {
        m[Chrome].lathe(Vec3::new(0.0, y, -1.585), Vec3::new(0.0, y, -1.525), &[(0.0, 0.0), (0.0, r * 0.75), (0.1, r * 0.92), (1.0, r * 0.92)], 24, |_| SILVER);
    }
    for s in [-1.0f32, 1.0] {
        m[Rubber].hexa(
            [
                Vec3::new(s * 0.075 - 0.007, 0.270, -1.580), Vec3::new(s * 0.075 + 0.007, 0.270, -1.580), Vec3::new(s * 0.075 + 0.007, 0.270, -1.530), Vec3::new(s * 0.075 - 0.007, 0.270, -1.530),
                Vec3::new(s * 0.050 - 0.007, 0.445, -1.580), Vec3::new(s * 0.050 + 0.007, 0.445, -1.580), Vec3::new(s * 0.050 + 0.007, 0.445, -1.530), Vec3::new(s * 0.050 - 0.007, 0.445, -1.530),
            ],
            BLACK,
        );
    }
    // The mouth is higher in front than behind.
    let hat = |u: f32, v: f32| {
        let a = (1.0 - u) * std::f32::consts::FRAC_PI_2;
        let high = 0.125 - 0.075 * v * v;
        Vec3::new(0.150 * a.sin().powf(0.4), 0.465 + high * a.cos().max(0.0).powf(0.4), -1.50 + 0.46 * v)
    };
    patch(m.index_mut(Paint), whole(&hat, (14, 12)), ANY);
    let brow = |u: f32, v: f32| hat(u, 0.0) + Vec3::Z * -0.012 * (v * std::f32::consts::PI).sin() - Vec3::Y * 0.014 * v;
    patch(m.index_mut(Rim), whole(&brow, (14, 3)), ANY);
    m[Trim].cuboid(Transform::from_xyz(0.0, 0.520, -1.455), Vec3::new(0.285, 0.105, 0.010), DARK);
    for x in [-0.092, 0.0, 0.092] {
        m[Chrome].lathe(Vec3::new(x, 0.520, -1.475), Vec3::new(x, 0.520, -1.488), &[(0.0, 0.042), (1.0, 0.040), (1.0, 0.0)], 22, |_| STEEL);
        m[Trim].cuboid(Transform::from_xyz(x, 0.520, -1.490), Vec3::new(0.080, 0.006, 0.006), BLACK);
    }
}
