//! A short rally car with a big wing on its roof.

use bevy::prelude::*;

use super::Stuff::*;
use super::cockpit::furnish;
use super::skin::{area, block, path};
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

pub static FORM: Form = Form {
    hull: &HULL,
    cabin: &CABIN,
    round: (0.16, 0.05),
    mouth: -0.24,
    cuts: (-1.74, 1.74),
    over: Form::cabin,
    over_z: (-0.76, 1.94),
    hole: (-0.60, 1.86),
    door: Vec3::new(-0.09, -0.005, 0.27),
    top: Vec3::new(0.0, 0.92, 0.40),
    marks,
};

fn marks(ink: &mut Ink, s: &Spot) {
    if s.over {
        let q = Vec2::new(s.u, s.z);
        ink.window(area(q, &[(0.575, -0.60), (1.4, -0.68), (1.4, 0.06), (0.575, 0.07)], 0.014), 0.018);
        ink.window(area(q, &[(0.10, -0.52), (0.10, 0.34), (0.38, 0.35), (0.38, -0.34)], 0.014), 0.013);
        ink.window(area(q, &[(0.10, 0.46), (0.10, 1.00), (0.38, 1.00), (0.38, 0.46)], 0.014), 0.013);
        ink.window(area(q, &[(0.11, 1.15), (0.11, 1.52), (0.36, 1.44), (0.38, 1.15)], 0.014), 0.013);
        ink.window(area(q, &[(0.57, 1.60), (1.4, 1.60), (1.4, 1.84), (0.57, 1.84)], 0.014), 0.016);
        ink.gap(if q.x < 0.44 { q.y - 0.40 } else { 9.0 });
        ink.gap(if q.x < 0.44 { q.y - 1.08 } else { 9.0 });
        // Folds along the roof, and the nets' bolts.
        for u in [0.70, 0.86] {
            ink.fold(path(q, &[(u, 0.80), (u, 1.42)]), 0.004, 0.02);
        }
        ink.gap(if q.x > 0.55 { q.y - 1.545 } else { 9.0 });
        return;
    }
    let (side, top) = (s.side(), s.top());
    ink.gap(s.z - FORM.cuts.0);
    ink.gap(s.z - FORM.cuts.1);
    if s.u < 0.60 {
        ink.gap(path(side, &[(-0.60, 0.40), (-0.63, 0.0), (-0.60, -0.25), (-0.55, -0.29), (0.34, -0.29), (0.40, -0.24), (0.40, 0.42)]));
        ink.gap(path(side, &[(0.40, -0.24), (0.46, -0.29), (0.72, -0.29), (0.84, -0.10), (1.06, 0.30), (1.08, 0.42)]));
        ink.handle(side - Vec2::new(0.27, 0.205));
        ink.handle(side - Vec2::new(0.93, 0.255));
        ink.fold(path(side, &[(-0.90, 0.135), (0.88, 0.155)]), 0.0055, 0.028);
        ink.step(block(side - Vec2::new(0.0, -0.225), Vec2::new(0.84, 0.035), 0.02), 0.012, 0.012);
        // Bolts hold wide arches on.
        for w in [-WHEEL_Z as f32, WHEEL_Z as f32] {
            let q = side - Vec2::new(w, HUB);
            let r = q.length();
            if q.y > -0.03 {
                ink.step(r - 0.475, 0.014, 0.010);
                let a = q.y.atan2(q.x);
                let near = ((a / 0.36 - 0.5).round() + 0.5) * 0.36;
                ink.bolt((q - Vec2::from_angle(near) * 0.452).length(), 0.011);
            }
        }
        ink.cap(side - Vec2::new(1.23, 0.355), 0.055);
        ink.trim(block(side - Vec2::new(-1.82, 0.10), Vec2::new(0.045, 0.014), 0.010));
    } else {
        ink.gap(path(top, &[(0.73, -1.74), (0.70, -1.30), (0.66, -0.80), (0.60, -0.755), (0.0, -0.75)]));
        ink.vent(area(top, &[(0.40, -1.48), (0.62, -1.48), (0.60, -1.18), (0.42, -1.18)], 0.015), top.y, 0.058);
        ink.vent(area(top, &[(-0.1, -1.05), (0.20, -1.05), (0.18, -0.90), (-0.1, -0.90)], 0.015), top.y, 0.05);
        ink.fold(path(top, &[(0.32, -1.72), (0.30, -0.80)]), 0.007, 0.035);
        for p in [(0.63, -1.66), (0.58, -0.84)] {
            ink.bolt((top - Vec2::from(p)).length(), 0.015);
        }
    }
}

pub fn car() -> Model {
    let mut m = Model::default();
    let form = &FORM;
    form.shell(&mut m);
    let (nose, tail) = (form.nose(), form.tail());
    form.on_over(&mut m.body[Paint], (0.0, 1.0), form.over_z, (32, 80), 0.0, ANY);
    form.on_over(&mut m.glass[Glass], (0.0, 1.0), form.over_z, (16, 40), -0.004, ANY);
    // Air from the cabin leaves below the rear window.
    let vent = |u: f32, v: f32| {
        let p = form.cabin(u, tail.min(form.over_z.1));
        Vec3::new(p.x, p.y + (0.33 - p.y) * v, p.z - 0.012)
    };
    patch(&mut m.body[Grille], whole(&vent, (24, 2)), BLACK);
    furnish(&mut m, form, 2, 1.40);
    trim::wipers(&mut m, form);
    trim::skid(&mut m, form.nose(), -0.245);
    // A bar of the bumper runs across the mouth, with air above and below it.
    let bar = |u: f32, v: f32| {
        let x = 0.77 * (1.0 - u);
        Vec3::new(x, -0.205 + 0.095 * v, nose + form.bow(x, nose) + 0.010 - 0.040 * (v * std::f32::consts::PI).sin())
    };
    patch(&mut m.front[Paint], whole(&bar, (14, 6)), ANY);
    // A spare wheel lies in the back.
    let spare = Vec3::new(0.0, 0.10, 1.60);
    m.body[Rubber].lathe(spare - Vec3::Y * 0.09, spare + Vec3::Y * 0.09, &[(0.0, 0.0), (0.0, 0.26), (0.2, 0.31), (0.8, 0.31), (1.0, 0.27), (1.0, 0.19)], 36, |_| BLACK);
    m.body[Rim].lathe(spare + Vec3::Y * 0.02, spare + Vec3::Y * 0.085, &[(1.0, 0.20), (0.4, 0.17), (0.4, 0.05), (1.0, 0.045), (1.0, 0.0)], 32, |_| ANY);

    // A scoop on the roof with a flap, and four lamps before the bonnet: this one drives at night in the woods.
    let scoop = |u: f32, v: f32| {
        let a = (1.0 - u) * std::f32::consts::FRAC_PI_2;
        let k = 1.0 - smoothstep(0.35, 1.0, v);
        Vec3::new(a.sin().powf(0.5) * (0.19 - 0.05 * v), 0.782 + a.cos().max(0.0).powf(0.45) * (0.085 * k + 0.006), 0.20 + 0.42 * v)
    };
    patch(&mut m.body[Paint], whole(&scoop, (14, 14)), ANY);
    m.body[Grille].cuboid(Transform::from_xyz(0.0, 0.820, 0.225), Vec3::new(0.35, 0.066, 0.02), BLACK);
    for x in [0.17, 0.50] {
        lamp(&mut m.front, &mut m.glass, Vec3::new(x, 0.12, -2.09 + x * 0.1), Vec3::new(x * 0.12, 0.0, -1.0), 0.105, true);
    }
    m.front[Metal].cuboid(Transform::from_xyz(0.0, 0.0, -2.02), Vec3::new(1.20, 0.035, 0.05), STEEL * 0.4);
    for s in [-1.0f32, 1.0] {
        m.front[Metal].tube(Vec3::new(s * 0.52, 0.0, -2.0), Vec3::new(s * 0.52, 0.02, -1.90), 0.014, STEEL * 0.4);
        m.front[Red].lathe(Vec3::new(s * 0.34, -0.30, nose - 0.02), Vec3::new(s * 0.34, -0.30, nose - 0.09), &[(0.0, 0.016), (0.8, 0.016), (1.0, 0.0)], 12, |_| LinearRgba::rgb(0.7, 0.03, 0.02));
    }
    // Square lamps at the corners, each with a cross of light.
    let square = |u: f32, v: f32| {
        let x = 0.60 + 0.20 * (1.0 - u);
        Vec3::new(x, -0.075 + 0.16 * v, nose + form.bow(x, nose) - 0.018)
    };
    patch(&mut m.front[Trim], Patch { u: (-0.06, 1.06), v: (-0.08, 1.08), lift: -0.004, ..whole(&square, (6, 4)) }, BLACK);
    patch(&mut m.front[Chrome], Patch { u: (0.06, 0.94), v: (0.08, 0.92), lift: 0.002, ..whole(&square, (6, 4)) }, SILVER * 0.6);
    for (u, v) in [((0.08, 0.92), (0.44, 0.56)), ((0.45, 0.55), (0.10, 0.90))] {
        patch(&mut m.front[Head], Patch { u, v, lift: 0.008, ..whole(&square, (6, 4)) }, ANY);
    }
    patch(&mut m.glass[Lens], Patch { lift: 0.014, ..whole(&square, (6, 4)) }, LinearRgba::BLACK);

    // Tall lamps at the back: three blocks, the middle one brakes.
    let back = |x: f32, y: f32| Vec3::new(x, y, tail + form.bow(x, tail) - 0.012);
    let tall = |u: f32, v: f32| back(0.82 - 0.17 * u, 0.02 + 0.28 * v);
    patch(&mut m.rear[Trim], Patch { inside: true, ..whole(&tall, (4, 6)) }, BLACK);
    for (k, v) in [(0.08, 0.30), (0.39, 0.61), (0.70, 0.92)].into_iter().enumerate() {
        let to = if k == 1 { &mut m.rear[Brake] } else { &mut m.rear[Tail] };
        patch(to, Patch { u: (0.12, 0.88), v, lift: -0.008, inside: true, ..whole(&tall, (4, 2)) }, ANY);
    }
    patch(&mut m.glass[Lens], Patch { inside: true, lift: -0.018, ..whole(&tall, (4, 6)) }, LinearRgba::rgb(0.5, 0.01, 0.01));

    lip(&mut m, -2.00, 0.15);
    diffuser(&mut m, 1.98);
    form.mirrors(&mut m, Vec3::new(0.95, 0.47, -0.46), Paint);
    pipes(&mut m.rear, EXHAUST[2], 0.062);
    // Flaps behind the wheels keep the stones down.
    for z in [-0.84, 1.76] {
        for s in [-1.0f32, 1.0] {
            m.body[Rim].cuboid(Transform::from_xyz(s * 0.88, -0.32, z).with_rotation(Quat::from_rotation_x(-0.10)), Vec3::new(0.22, 0.24, 0.008), ANY);
        }
    }
    // An aerial.
    m.body[Trim].tube(Vec3::new(0.24, 0.79, 1.30), Vec3::new(0.24, 1.18, 1.52), 0.004, BLACK);

    // The wing stands on the edge of the roof.
    for (y, z, long, rise) in [(0.90, 1.52, 0.36, 0.06), (1.00, 1.72, 0.20, 0.09)] {
        let wing = Blade { at: Vec3::new(0.0, y, z), half: 0.74, long, rise, droop: 0.0, sweep: 0.0 };
        wing.build(&mut m.wing[Paint], ANY);
        wing.edge(&mut m.wing[Rim], ANY);
    }
    plate(&mut m.wing[Carbon], 0.745, [(0.66, 1.60), (0.62, 1.86), (1.10, 1.96), (1.00, 1.46)], CARBON);
    plate(&mut m.wing[Carbon], 0.28, [(0.74, 1.46), (0.70, 1.62), (0.91, 1.76), (0.91, 1.60)], CARBON);
    m
}
