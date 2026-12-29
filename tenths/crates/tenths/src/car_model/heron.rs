//! A long bonnet, a small cabin far back and round lamps: a grand tourer from the sixties.

use bevy::prelude::*;

use super::Stuff::*;
use super::cockpit::furnish;
use super::skin::{area, block, path};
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

pub static FORM: Form = Form {
    hull: &HULL,
    cabin: &CABIN,
    round: (0.10, 0.12),
    mouth: -0.07,
    cuts: (-1.78, 1.76),
    over: Form::cabin,
    over_z: (-0.32, 1.99),
    hole: (-0.16, 1.24),
    door: Vec3::new(0.22, -0.045, 0.235),
    top: Vec3::new(0.0, -1.10, 0.30),
    marks,
};

fn marks(ink: &mut Ink, s: &Spot) {
    if s.over {
        let q = Vec2::new(s.u, s.z);
        ink.window(area(q, &[(0.595, -0.16), (1.4, -0.24), (1.4, 0.24), (0.595, 0.24)], 0.016), 0.012);
        ink.window(area(q, &[(0.09, -0.10), (0.09, 0.74), (0.37, 0.76), (0.38, 0.16)], 0.016), 0.010);
        ink.window(area(q, &[(0.10, 0.84), (0.37, 0.86), (0.28, 1.24), (0.12, 1.06)], 0.016), 0.010);
        ink.window(area(q, &[(0.59, 0.90), (1.4, 0.88), (1.4, 1.32), (0.64, 1.30)], 0.016), 0.012);
        ink.gap(if q.x < 0.44 { q.y - 0.80 } else { 9.0 });
        ink.gap(area(q, &[(0.55, 1.42), (1.4, 1.42), (1.4, 1.93), (0.60, 1.90)], 0.02));
        ink.bolt((q - Vec2::new(0.98, 1.88)).length(), 0.014);
        return;
    }
    let (side, top) = (s.side(), s.top());
    ink.gap(if s.u < 0.70 { s.z - FORM.cuts.1 } else { 9.0 });
    ink.gap(if s.u < 0.55 { s.z - FORM.cuts.0 } else { 9.0 });
    if s.u < 0.60 {
        ink.gap(path(side, &[(-0.20, 0.34), (-0.225, 0.0), (-0.18, -0.24), (-0.12, -0.295), (0.66, -0.295), (0.74, -0.22), (0.80, 0.02), (0.81, 0.34)]));
        ink.handle(side - Vec2::new(0.64, 0.145));
        for i in 0..4 {
            let x = -0.79 + i as f32 * 0.105;
            ink.hole(area(side, &[(x, 0.10), (x + 0.045, 0.10), (x + 0.030, -0.17), (x - 0.015, -0.17)], 0.010));
        }
        ink.gap(area(side, &[(-0.835, 0.13), (-0.40, 0.13), (-0.42, -0.20), (-0.835, -0.20)], 0.012));
        ink.fold(path(side, &[(-0.90, 0.03), (0.85, 0.05)]), 0.004, 0.035);
        ink.cap(side - Vec2::new(1.30, 0.345), 0.052);
    } else {
        // The whole nose opens forward.
        ink.gap(path(top, &[(0.72, -1.78), (0.71, -1.30), (0.66, -0.60), (0.60, -0.42), (0.0, -0.40)]));
        ink.gap(path(top, &[(0.72, -1.78), (0.62, -1.98), (0.40, -2.09), (0.0, -2.12)]));
        ink.vent(area(top, &[(0.42, -0.92), (0.56, -0.90), (0.54, -0.66), (0.42, -0.66)], 0.012), top.y, 0.048);
        for p in [(0.60, -1.70), (0.53, -0.50)] {
            ink.bolt((top - Vec2::from(p)).length(), 0.014);
        }
        // Leather straps.
        ink.step(block(top - Vec2::new(0.30, -2.09), Vec2::new(0.022, 0.12), 0.01), 0.006, 0.006);
        ink.trim(block(top - Vec2::new(0.30, -2.09), Vec2::new(0.022, 0.12), 0.01));
    }
}

pub fn car() -> Model {
    let mut m = Model::default();
    let form = &FORM;
    form.shell(&mut m);
    let (nose, tail) = (form.nose(), form.tail());
    form.on_over(&mut m.body[Paint], (0.0, 1.0), form.over_z, (32, 80), 0.0, ANY);
    form.on_over(&mut m.glass[Glass], (0.0, 1.0), (-0.32, 1.40), (16, 32), -0.004, ANY);
    furnish(&mut m, form, 3, 1.08);
    trim::wipers(&mut m, form);
    // A bright strip along the sill makes it longer.
    patch(&mut m.body[Chrome], Patch { u: (0.050, 0.078), v: (-0.86, 0.86), lift: 0.005, ..whole(&|u, z| form.hull(u, z), (1, 24)) }, SILVER);
    // Bright frames around the glass.
    let frame = |to: &mut Shape, u: (f32, f32), z: (f32, f32)| patch(to, Patch { u, v: z, lift: 0.004, ..whole(&|u, z| form.cabin(u, z), (if u.1 - u.0 > 0.1 { 20 } else { 1 }, if z.1 - z.0 > 0.1 { 40 } else { 1 })) }, SILVER);
    frame(&mut m.body[Chrome], (0.045, 0.066), (-0.26, 1.24));
    frame(&mut m.body[Chrome], (0.408, 0.420), (0.12, 1.20));
    frame(&mut m.body[Chrome], (0.56, 1.0), (0.268, 0.278));

    // Bars across the mouth, a bulge on the bonnet and an oval of chrome around the nose.
    for k in 0..7 {
        let x = -0.36 + k as f32 * 0.12;
        let high = 0.105 * (1.0 - (x / 0.46).powi(2)).max(0.0).sqrt();
        m.front[Chrome].tube(Vec3::new(x, -0.065 - high, nose + 0.035), Vec3::new(x, -0.065 + high, nose + 0.035), 0.006, SILVER);
    }
    let ring: Vec<Vec3> = (0..=48).map(|i| {
        let p = form.hull(((i as f32 / 24.0) - 1.0).abs(), nose);
        let low = i <= 24;
        // Along the lower edge the hull is open, so the ring closes there with a flat bow.
        let x = if low { -p.x } else { p.x };
        Vec3::new(x, p.y, p.z - 0.006)
    }).collect();
    for pair in ring.windows(2) {
        if pair[0].distance(pair[1]) > 1e-4 {
            m.front[Chrome].tube(pair[0], pair[1], 0.011, SILVER);
        }
    }
    let bulge = |u: f32, v: f32| {
        let z = -1.75 + 1.30 * v;
        let size = (v * std::f32::consts::PI).sin().max(0.0).sqrt();
        let p = form.hull(0.86 + 0.14 * u, z);
        p + Vec3::Y * 0.045 * size * (u * std::f32::consts::FRAC_PI_2).sin().sqrt()
    };
    patch(&mut m.body[Paint], Patch { lift: 0.002, ..whole(&bulge, (12, 36)) }, ANY);

    let (u, z) = (0.50, -2.02);
    let spot = |du: f32, dz: f32| form.hull(u + du, z + dz);
    let out = (spot(0.0, -0.05) - spot(0.0, 0.05)).cross(spot(0.05, 0.0) - spot(-0.05, 0.0)).normalize();
    let out = if out.z > 0.0 { -out } else { out };
    lamp(&mut m.front, &mut m.glass, spot(0.0, 0.0) + out * 0.022, (out + Vec3::NEG_Z * 0.7).normalize(), 0.125, true);
    lamp(&mut m.front, &mut m.glass, Vec3::new(0.40, -0.24, -2.22), Vec3::new(0.05, 0.0, -1.0), 0.060, true);
    for x in [0.38, 0.60] {
        lamp(&mut m.rear, &mut m.glass, Vec3::new(x, 0.11, tail + form.bow(x, tail) + 0.01), Vec3::new(x * 0.15, 0.0, 1.0), 0.078, false);
    }
    // Slim bumpers.
    for (z, y, way) in [(nose + 0.10, -0.20, -1.0f32), (tail + 0.02, -0.06, 1.0)] {
        for s in [-1.0f32, 1.0] {
            let line = [(0.34, 0.03), (0.60, 0.0), (0.80, -0.10), (0.93, -0.32)].map(|(x, out)| Vec3::new(s * x, y, z + way * out));
            let to = if way < 0.0 { &mut m.front[Chrome] } else { &mut m.rear[Chrome] };
            for pair in line.windows(2) {
                to.lathe(pair[0], pair[1], &[(0.0, 0.022), (1.0, 0.022)], 12, |_| SILVER);
            }
        }
    }
    // The tail turns up at its end.
    let duck = |u: f32, v: f32| {
        let x = 0.66 * (1.0 - u);
        let edge = 1.0 - (x / 0.70).powi(4);
        Vec3::new(x, 0.315 - 0.05 * (x / 0.66).powi(2) + 0.085 * edge * v * v, 1.90 + 0.27 * v - 0.12 * x * x)
    };
    patch(&mut m.wing[Paint], whole(&duck, (20, 8)), ANY);
    patch(&mut m.wing[Paint], Patch { inside: true, lift: -0.012, ..whole(&duck, (20, 8)) }, ANY);
    let edge = |u: f32, v: f32| duck(u, 1.0) + Vec3::Y * (0.006 - 0.022 * v);
    patch(&mut m.wing[Rim], Patch { lift: 0.002, ..whole(&edge, (20, 1)) }, ANY);

    lip(&mut m, -2.12, 0.34);
    form.mirrors(&mut m, Vec3::new(0.80, 0.42, -0.62), Chrome);
    pipes(&mut m.rear, EXHAUST[3], 0.050);
    pipes(&mut m.rear, EXHAUST[3] - Vec3::X * 0.12, 0.050);
    m
}
