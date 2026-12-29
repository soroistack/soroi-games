//! Long, low and smooth like a drop, with two wings that swing out in the air.

use bevy::prelude::*;

use super::Stuff::*;
use super::cockpit::furnish;
use super::skin::{area, block, path};
use super::*;

const HULL: [[f32; 17]; 14] = [
    [-2.34, 0.50, -0.26, 0.58, -0.24, 0.62, -0.19, 0.60, -0.12, 0.50, -0.075, 0.35, -0.055, 0.18, -0.045, 0.0, -0.042],
    [-2.18, 0.70, -0.34, 0.78, -0.29, 0.82, -0.19, 0.80, -0.07, 0.68, 0.005, 0.48, 0.015, 0.24, 0.025, 0.0, 0.028],
    [-1.90, 0.84, -0.37, 0.91, -0.27, 0.945, -0.09, 0.925, 0.09, 0.80, 0.165, 0.56, 0.100, 0.28, 0.085, 0.0, 0.088],
    [-1.60, 0.90, -0.37, 0.96, -0.21, 0.985, 0.03, 0.965, 0.215, 0.83, 0.285, 0.58, 0.170, 0.29, 0.135, 0.0, 0.138],
    [-1.30, 0.91, -0.37, 0.97, -0.19, 0.995, 0.07, 0.975, 0.255, 0.83, 0.320, 0.58, 0.220, 0.29, 0.180, 0.0, 0.183],
    [-0.90, 0.89, -0.37, 0.94, -0.22, 0.965, 0.02, 0.945, 0.21, 0.81, 0.275, 0.58, 0.240, 0.29, 0.225, 0.0, 0.227],
    [-0.30, 0.86, -0.37, 0.88, -0.24, 0.910, -0.02, 0.915, 0.17, 0.81, 0.235, 0.60, 0.250, 0.30, 0.255, 0.0, 0.257],
    [0.40, 0.87, -0.37, 0.90, -0.23, 0.930, 0.00, 0.935, 0.20, 0.83, 0.265, 0.62, 0.265, 0.31, 0.265, 0.0, 0.265],
    [0.90, 0.90, -0.37, 0.95, -0.20, 0.980, 0.06, 0.970, 0.26, 0.85, 0.325, 0.63, 0.285, 0.31, 0.270, 0.0, 0.270],
    [1.30, 0.90, -0.36, 0.96, -0.18, 0.995, 0.09, 0.980, 0.28, 0.85, 0.345, 0.62, 0.290, 0.30, 0.265, 0.0, 0.263],
    [1.70, 0.86, -0.31, 0.92, -0.16, 0.955, 0.07, 0.940, 0.25, 0.82, 0.320, 0.59, 0.275, 0.28, 0.250, 0.0, 0.248],
    [2.15, 0.72, -0.22, 0.78, -0.12, 0.810, 0.05, 0.800, 0.19, 0.70, 0.250, 0.50, 0.235, 0.25, 0.220, 0.0, 0.218],
    [2.50, 0.54, -0.12, 0.59, -0.06, 0.610, 0.05, 0.600, 0.14, 0.53, 0.185, 0.38, 0.190, 0.19, 0.185, 0.0, 0.185],
    [2.62, 0.46, -0.08, 0.50, -0.04, 0.520, 0.05, 0.510, 0.12, 0.45, 0.155, 0.32, 0.165, 0.16, 0.165, 0.0, 0.165],
];
const CABIN: [[f32; 11]; 9] = [
    [-0.92, 0.42, 0.230, 0.38, 0.245, 0.29, 0.258, 0.16, 0.264, 0.0, 0.266],
    [-0.66, 0.53, 0.240, 0.48, 0.325, 0.38, 0.388, 0.21, 0.413, 0.0, 0.420],
    [-0.25, 0.61, 0.250, 0.555, 0.425, 0.45, 0.555, 0.25, 0.600, 0.0, 0.610],
    [0.10, 0.62, 0.255, 0.565, 0.465, 0.46, 0.620, 0.255, 0.670, 0.0, 0.680],
    [0.50, 0.60, 0.260, 0.54, 0.440, 0.435, 0.590, 0.24, 0.640, 0.0, 0.650],
    [1.00, 0.51, 0.270, 0.45, 0.375, 0.35, 0.495, 0.19, 0.542, 0.0, 0.552],
    [1.60, 0.37, 0.260, 0.31, 0.310, 0.235, 0.385, 0.13, 0.415, 0.0, 0.422],
    [2.20, 0.23, 0.220, 0.19, 0.245, 0.14, 0.280, 0.08, 0.296, 0.0, 0.300],
    [2.50, 0.15, 0.185, 0.12, 0.192, 0.09, 0.205, 0.05, 0.212, 0.0, 0.214],
];

/// Where a wing turns on the body.
pub const FIN: Vec3 = Vec3::new(0.83, 0.375, 0.42);

pub static FORM: Form = Form {
    hull: &HULL,
    cabin: &CABIN,
    round: (0.16, 0.10),
    mouth: -0.16,
    cuts: (-1.80, 1.80),
    over: Form::cabin,
    over_z: (-0.92, 2.50),
    hole: (-0.74, 1.30),
    door: Vec3::new(-0.10, -0.075, 0.24),
    top: Vec3::new(0.0, -1.42, 0.30),
    marks,
};

fn marks(ink: &mut Ink, s: &Spot) {
    if s.over {
        let q = Vec2::new(s.u, s.z);
        // One bubble of glass with two thin hoops in it.
        ink.window(area(q, &[(0.56, -0.70), (1.4, -0.84), (1.4, 0.06), (0.56, 0.06)], 0.014), 0.010);
        ink.window(area(q, &[(0.10, -0.62), (0.10, 0.34), (0.46, 0.34), (0.46, -0.56)], 0.014), 0.010);
        ink.window(area(q, &[(0.12, 0.44), (0.46, 0.44), (0.46, 0.92), (0.20, 0.86)], 0.014), 0.010);
        ink.vent(area(q, &[(0.60, 0.98), (1.4, 0.98), (1.4, 1.36), (0.66, 1.36)], 0.014), q.y, 0.064);
        ink.gap(if q.x < 0.50 { q.y - 0.39 } else { 9.0 });
        ink.gap(q.y - 1.66);
        return;
    }
    let (side, top) = (s.side(), s.top());
    ink.gap(s.z - FORM.cuts.0);
    ink.gap(s.z - FORM.cuts.1);
    if s.u < 0.60 {
        ink.gap(path(side, &[(-0.66, 0.30), (-0.69, 0.0), (-0.64, -0.23), (-0.57, -0.290), (0.22, -0.290), (0.30, -0.23), (0.38, 0.02), (0.40, 0.30)]));
        ink.handle(side - Vec2::new(0.24, 0.115));
        ink.fold(path(side, &[(-0.90, 0.05), (0.90, 0.07)]), 0.0045, 0.040);
        ink.hole(area(side, &[(0.50, 0.06), (0.78, 0.10), (0.78, -0.10), (0.56, -0.04)], 0.02));
        ink.gap(if side.x > -0.86 && side.x < 0.86 { side.y + 0.318 } else { 9.0 });
        ink.fold(path(side, &[(1.74, 0.06), (2.56, 0.05)]), 0.0045, 0.030);
    } else {
        ink.gap(path(top, &[(0.66, -1.80), (0.62, -1.30), (0.52, -1.02), (0.40, -0.97), (0.0, -0.965)]));
        // Two long drops let the air out behind the wheels.
        ink.vent(area(top, &[(0.66, -1.04), (0.80, -1.00), (0.78, -0.72), (0.70, -0.72)], 0.015), top.y, 0.045);
        ink.hole(area(top, &[(0.10, -1.06), (0.26, -1.04), (0.18, -1.24)], 0.012));
        // The slot that the wing turns in, and the seam of the long tail.
        ink.hole(block(top - Vec2::new(0.79, 0.44), Vec2::new(0.040, 0.100), 0.035));
        ink.gap(path(top, &[(0.70, 1.80), (0.52, 2.30), (0.0, 2.36)]));
        ink.fold(path(top, &[(0.44, 1.10), (0.32, 2.30)]), 0.005, 0.040);
        for p in [(0.57, -1.72), (0.44, -1.06)] {
            ink.bolt((top - Vec2::from(p)).length(), 0.013);
        }
    }
}

pub fn car() -> Model {
    let mut m = Model::default();
    let form = &FORM;
    form.shell(&mut m);
    let tail = form.tail();
    form.on_over(&mut m.body[Paint], (0.0, 1.0), form.over_z, (32, 96), 0.0, ANY);
    form.on_over(&mut m.glass[Glass], (0.0, 1.0), (-0.92, 1.00), (16, 32), -0.004, ANY);
    furnish(&mut m, form, 7, 0.80);
    trim::wipers(&mut m, form);
    m.body[Trim].cuboid(Transform::from_xyz(0.0, 0.10, 1.40), Vec3::new(0.90, 0.05, 0.90), DARK);

    // The rear wheels hide behind skirts, so the air slides past them.
    let w = WHEEL_Z as f32;
    let skirt = |u: f32, v: f32| {
        let p = form.hull(u, w + 0.425 * (2.0 * v - 1.0));
        // Its lower edge follows the wheel.
        let low = 0.045 + 0.05 * (1.0 - (2.0 * v - 1.0).powi(2));
        Vec3::new(p.x + 0.006, p.y.max(low), p.z)
    };
    patch(&mut m.body[Paint], Patch { u: (0.20, 0.52), ..whole(&skirt, (18, 26)) }, ANY);
    let hem = |u: f32, v: f32| skirt(0.20, v) + Vec3::new(0.003, 0.018 * (0.5 - u), 0.0);
    patch(&mut m.body[Rim], Patch { inside: true, ..whole(&hem, (1, 26)) }, ANY);
    for s in [-1.0f32, 1.0] {
        for z in [w - 0.33, w + 0.33] {
            let p = form.hull(0.40, z);
            m.body[Chrome].lathe(Vec3::new(s * (p.x + 0.004), p.y, z), Vec3::new(s * (p.x + 0.013), p.y, z), &[(0.0, 0.016), (0.7, 0.014), (1.0, 0.0)], 14, |_| SILVER);
        }
    }

    // Lamps lie flush under long covers: two lenses behind each other and a line of light below them.
    let cover = |u: f32, v: f32| form.hull(0.40 + 0.17 * u, -2.10 + 0.30 * v - 0.05 * u);
    let deep = |u: f32, v: f32| cover(u, v) - Vec3::new(0.010, 0.030, 0.0);
    patch(&mut m.front[Trim], Patch { lift: 0.0015, ..whole(&cover, (10, 12)) }, BLACK);
    patch(&mut m.front[Chrome], Patch { u: (0.10, 0.90), v: (0.10, 0.90), lift: 0.003, ..whole(&cover, (8, 10)) }, SILVER * 0.25);
    for (v, wide) in [(0.26, 0.040), (0.62, 0.034)] {
        for s in [-1.0f32, 1.0] {
            let at = (deep(0.5, v) + Vec3::Y * 0.030) * Vec3::new(s, 1.0, 1.0);
            let way = Vec3::new(s * 0.25, 0.35, -1.0).normalize();
            m.front[Chrome].lathe(at - way * 0.02, at + way * 0.012, &[(0.0, wide), (0.8, wide * 1.2), (1.0, wide * 1.12), (0.9, wide)], 24, |_| SILVER * 0.6);
            m.front[Head].lathe(at, at + way * 0.016, &[(0.0, wide), (0.6, wide * 0.75), (1.0, 0.0)], 24, |_| ANY);
        }
    }
    let line = |u: f32, v: f32| form.hull(0.375 + 0.010 * u, -2.12 + 0.36 * v);
    patch(&mut m.front[Head], Patch { lift: 0.004, ..whole(&line, (1, 16)) }, ANY);
    patch(&mut m.glass[Lens], Patch { lift: 0.022, ..whole(&cover, (10, 12)) }, LinearRgba::BLACK);

    // A line of light around the end of the tail, brakes inside it.
    let back = |x: f32, y: f32| Vec3::new(x, y, tail + form.bow(x, tail) - 0.012);
    let bar = |u: f32, v: f32| back(0.46 * (1.0 - v), 0.105 + 0.016 * u);
    patch(&mut m.rear[Tail], whole(&bar, (1, 18)), ANY);
    let stop = |u: f32, v: f32| back(0.40 - 0.20 * v, 0.025 + 0.050 * u);
    patch(&mut m.rear[Brake], whole(&stop, (2, 6)), ANY);

    lip(&mut m, -2.20, 0.26);
    diffuser(&mut m, 2.40);
    form.mirrors(&mut m, Vec3::new(0.78, 0.400, -0.58), Paint);
    pipes(&mut m.rear, EXHAUST[7], 0.058);

    // Two tall fins hold a thin blade over the tail.
    plate(&mut m.wing[Paint], 0.545, [(0.22, 1.74), (0.13, 2.58), (0.62, 2.70), (0.55, 2.36)], ANY);
    for s in [-1.0f32, 1.0] {
        // A line of light up the back of each fin: at night you see how high it flies.
        m.wing[Tail].cuboid(Transform::from_xyz(s * 0.545, 0.40, 2.655).with_rotation(Quat::from_rotation_x(0.24)), Vec3::new(0.012, 0.36, 0.012), ANY);
        // Thin tubes at the nose measure the wind, as on a plane.
        m.front[Metal].lathe(Vec3::new(s * 0.30, -0.085, form.nose() + 0.03), Vec3::new(s * 0.30, -0.085, form.nose() - 0.19), &[(0.0, 0.016), (0.25, 0.010), (0.35, 0.0055), (1.0, 0.0050), (1.0, 0.0)], 10, |_| STEEL);
    }
    let blade = Blade { at: Vec3::new(0.0, 0.575, 2.40), half: 0.545, long: 0.26, rise: 0.030, droop: 0.0, sweep: 0.0 };
    blade.build(&mut m.wing[Carbon], CARBON);
    blade.edge(&mut m.wing[Rim], ANY);

    // The right wing, spread out: thick and long at the body, thin at its tip, which stands up.
    let fin = |u: f32, v: f32| {
        let far = 1.0 - u;
        let c = v * std::f32::consts::TAU;
        let deep = 0.5 - 0.5 * c.cos();
        let long = 0.34 - 0.17 * far;
        let thick = 0.036 * (1.0 - 0.72 * far);
        let y = thick * (deep.sqrt() * (1.0 - deep) * 2.6 * c.sin().signum());
        FIN + Vec3::new(1.02 * far, y + 0.09 * smoothstep(0.80, 1.0, far) * far, -0.13 + 0.10 * far + long * deep)
    };
    patch_right(&mut m.fin[Paint], &fin, (0.0, 1.0), (0.0, 1.0), (30, 24), ANY);
    let edge = |u: f32, v: f32| fin(u, 0.5) + Vec3::Z * 0.003 + Vec3::Y * (0.5 - v) * 0.012;
    patch_right(&mut m.fin[Rim], &edge, (0.0, 1.0), (0.0, 1.0), (30, 1), ANY);
    let flap = |u: f32, v: f32| fin(u, 0.30 + 0.16 * v) + Vec3::Y * 0.002;
    patch_right(&mut m.fin[Rim], &flap, (0.30, 0.34), (0.0, 1.0), (1, 6), ANY);
    m.fin[Metal].lathe(FIN - Vec3::Y * 0.055, FIN + Vec3::Y * 0.030, &[(0.0, 0.058), (0.85, 0.058), (1.0, 0.044), (1.0, 0.0)], 24, |_| STEEL);
    m.fin[Tail].cuboid(Transform::from_translation(fin(0.0, 0.5) + Vec3::new(0.0, 0.0, 0.004)), Vec3::new(0.012, 0.030, 0.012), ANY);
    m
}

/// As `patch`, but only on the right side.
fn patch_right(to: &mut Shape, form: &dyn Fn(f32, f32) -> Vec3, u: (f32, f32), v: (f32, f32), steps: (usize, usize), color: LinearRgba) {
    let (nu, nv) = steps;
    let at = |i: usize, n: usize, r: (f32, f32)| r.0 + (r.1 - r.0) * i as f32 / n as f32;
    let e = 0.004;
    let points: Vec<_> = (0..=nv)
        .flat_map(|j| {
            (0..=nu).map(move |i| {
                let (a, b) = (at(i, nu, u), at(j, nv, v));
                let n = (form(a + e, b) - form(a - e, b)).cross(form(a, b + e) - form(a, b - e)).normalize_or(Vec3::Y);
                (form(a, b), n, color, Vec2::ZERO)
            })
        })
        .collect();
    to.net(&points, nu + 1, |_| true);
}
