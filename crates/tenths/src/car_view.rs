//! The car and the ghost: the model, the wheels, the lights and the lean of the body.

use bevy::light::NotShadowCaster;
use bevy::prelude::*;
use tenths_sim::car::{GRAVITY, RIDE, WHEEL_R, WHEELS};

use crate::game::{Drive, GhostOf, Screen, Seen};
use crate::library::{Library, Trace};
use crate::shape::{Shape, rgb, ring};

pub struct CarViewPlugin;

impl Plugin for CarViewPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Startup, spawn)
            .add_systems(Update, (place_car, place_ghost));
    }
}

#[derive(Component)]
struct CarRoot;

/// Leans in corners and dips under braking. Only for the eye: the sim's car stays level on its springs.
#[derive(Component, Default)]
struct Body {
    lean: Vec2,
}

#[derive(Component)]
struct WheelView {
    index: usize,
    turned: f32,
}

#[derive(Component)]
struct TailLight;

#[derive(Component)]
struct Flame;

#[derive(Component)]
struct GhostRoot;

#[derive(Component)]
struct GhostWheel(usize);

#[derive(Resource)]
struct Looks {
    tail: Handle<StandardMaterial>,
    ghost: Handle<StandardMaterial>,
}

fn spawn(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    let paint = materials.add(StandardMaterial {
        perceptual_roughness: 0.38,
        reflectance: 0.5,
        ..default()
    });
    let rubber = materials.add(StandardMaterial {
        perceptual_roughness: 0.8,
        ..default()
    });
    let tail = materials.add(StandardMaterial {
        base_color: Color::srgb(0.8, 0.05, 0.05),
        ..default()
    });
    let flame = materials.add(StandardMaterial {
        base_color: Color::srgb(0.8, 1.0, 0.3),
        emissive: rgb(0.80, 0.98, 0.22) * 14.0,
        ..default()
    });
    let ghost = materials.add(StandardMaterial {
        base_color: Color::srgba(0.70, 0.95, 1.0, 0.4),
        emissive: rgb(0.45, 0.80, 0.95) * 0.35,
        perceptual_roughness: 1.0,
        alpha_mode: AlphaMode::Blend,
        ..default()
    });
    // The ghost is one pale colour, without the paint.
    let bare = |mut mesh: Mesh| {
        mesh.remove_attribute(Mesh::ATTRIBUTE_COLOR);
        mesh
    };
    let ghost_body = meshes.add(bare(body()));
    let ghost_wheel = meshes.add(bare(wheel()));
    let body = meshes.add(body());
    let wheel = meshes.add(wheel());
    let mut lights = Shape::default();
    lights.cuboid(
        Transform::from_xyz(0.0, 0.17, 2.06),
        Vec3::new(1.15, 0.09, 0.06),
        LinearRgba::WHITE,
    );
    let mut cone = Shape::default();
    for x in [-0.32, 0.32] {
        let mouth: Vec<Vec3> = ring(Vec3::ZERO, 0.15, 7, 0.0)
            .iter()
            .map(|p| Vec3::new(p.x + x, p.z, 0.0))
            .collect();
        cone.fan(&mouth, Vec3::new(x, 0.0, 1.0), |_| LinearRgba::WHITE);
    }

    commands
        .spawn((CarRoot, Transform::default(), Visibility::default()))
        .with_children(|p| {
            p.spawn((Body::default(), Transform::default(), Visibility::default()))
                .with_children(|p| {
                    p.spawn((Mesh3d(body), MeshMaterial3d(paint)));
                    p.spawn((
                        TailLight,
                        Mesh3d(meshes.add(lights.mesh())),
                        MeshMaterial3d(tail.clone()),
                    ));
                    p.spawn((
                        Flame,
                        Mesh3d(meshes.add(cone.mesh())),
                        MeshMaterial3d(flame),
                        Transform::from_xyz(0.0, 0.0, 2.0),
                        NotShadowCaster,
                    ));
                });
            for index in 0..4 {
                p.spawn((
                    WheelView { index, turned: 0.0 },
                    Mesh3d(wheel.clone()),
                    MeshMaterial3d(rubber.clone()),
                    Transform::default(),
                ));
            }
        });
    commands
        .spawn((GhostRoot, Transform::default(), Visibility::Hidden))
        .with_children(|p| {
            p.spawn((
                Mesh3d(ghost_body),
                MeshMaterial3d(ghost.clone()),
                NotShadowCaster,
            ));
            for (i, mount) in WHEELS.iter().enumerate() {
                p.spawn((
                    GhostWheel(i),
                    Mesh3d(ghost_wheel.clone()),
                    MeshMaterial3d(ghost.clone()),
                    Transform::from_translation(
                        mount.as_vec3() + Vec3::Y * (WHEEL_R - RIDE) as f32,
                    ),
                    NotShadowCaster,
                ));
            }
        });
    commands.insert_resource(Looks { tail, ghost });
}

fn place_car(
    time: Res<Time>,
    drive: Option<Res<Drive>>,
    seen: Res<Seen>,
    looks: Res<Looks>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut root: Single<
        &mut Transform,
        (
            With<CarRoot>,
            Without<Body>,
            Without<WheelView>,
            Without<Flame>,
        ),
    >,
    mut body: Single<(&mut Body, &mut Transform), (Without<WheelView>, Without<Flame>)>,
    mut wheels: Query<(&mut WheelView, &mut Transform), Without<Flame>>,
    mut flame: Single<(&mut Transform, &mut Visibility), With<Flame>>,
    mut last_vel: Local<Vec3>,
) {
    let Some(drive) = drive else { return };
    let dt = time.delta_secs().max(1e-4);
    let car = &drive.race.car;
    root.translation = seen.pos;
    root.rotation = seen.rot;

    let push = seen.rot.inverse() * ((seen.vel - *last_vel) / dt).clamp_length_max(60.0);
    *last_vel = seen.vel;
    let grounded = car.grounded() >= 3;
    let want = if grounded {
        Vec2::new(-push.x * 0.0021, -push.z * 0.0016)
    } else {
        Vec2::ZERO
    };
    let (body, transform) = &mut *body;
    let ease = 1.0 - (-9.0 * dt).exp();
    let lean = body.lean + (want - body.lean) * ease;
    body.lean = lean;
    transform.rotation = Quat::from_rotation_z(lean.x) * Quat::from_rotation_x(-lean.y);

    let ahead = seen.vel.dot(seen.rot * Vec3::NEG_Z);
    let rest = GRAVITY / (4.0 * 62.0);
    for (mut wheel, mut transform) in &mut wheels {
        let front = wheel.index < 2;
        let locked = seen.brake && ahead > 3.0 && car.sliding && !front;
        if !locked {
            wheel.turned = (wheel.turned + ahead * dt / WHEEL_R as f32) % std::f32::consts::TAU;
        }
        let squeeze = car.wheels[wheel.index].squeeze.clamp(-0.12, 0.25);
        let drop = (RIDE + rest - squeeze - WHEEL_R) as f32;
        let mut mount = WHEELS[wheel.index].as_vec3();
        mount.y -= drop;
        transform.translation = transform.translation.lerp(mount, 1.0 - (-30.0 * dt).exp());
        let steer = if front { -car.steer as f32 * 0.42 } else { 0.0 };
        transform.rotation = Quat::from_rotation_y(steer) * Quat::from_rotation_x(-wheel.turned);
    }

    if let Some(mut tail) = materials.get_mut(&looks.tail) {
        tail.emissive = rgb(1.0, 0.08, 0.05) * if seen.brake { 14.0 } else { 1.2 };
    }
    let (transform, visible) = &mut *flame;
    **visible = if car.boost > 0.0 {
        Visibility::Inherited
    } else {
        Visibility::Hidden
    };
    let flicker = 0.8 + 0.4 * fastrand::f32();
    transform.scale = Vec3::new(1.0, 1.0, (0.3 + car.boost as f32 * 1.6) * flicker);
}

/// The run the ghost drives, if any: your best, or the auto driver's while you have none.
pub fn ghost_run<'a>(drive: &Drive, library: &'a Library) -> Option<(&'a Trace, bool)> {
    let entry = library.entries[drive.index].as_ref()?;
    match drive.ghost {
        GhostOf::Best => entry
            .best
            .as_deref()
            .map(|b| (b, true))
            .or(Some((&*entry.pilot, false))),
        GhostOf::Pilot => Some((&*entry.pilot, false)),
        GhostOf::Nobody => None,
    }
}

fn place_ghost(
    screen: Res<State<Screen>>,
    drive: Option<Res<Drive>>,
    library: Res<Library>,
    seen: Res<Seen>,
    looks: Res<Looks>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut ghost: Single<(&mut Transform, &mut Visibility), (With<GhostRoot>, Without<GhostWheel>)>,
    mut wheels: Query<(&GhostWheel, &mut Transform)>,
) {
    let (transform, visible) = &mut *ghost;
    **visible = Visibility::Hidden;
    let Some(drive) = drive else { return };
    let Some((run, _)) = ghost_run(&drive, &library) else {
        return;
    };
    if *screen.get() == Screen::Menu {
        return;
    }
    let (at, part) = drive.ghost_step();
    let Some(a) = run.poses.get(at) else { return };
    let b = run.poses.get(at + 1).unwrap_or(a);
    transform.translation = a.pos.lerp(b.pos, part);
    transform.rotation = a.rot.slerp(b.rot, part);
    // Faint when it would hide your own car.
    let gap = transform.translation.distance(seen.pos);
    let alpha = 0.55 * ((gap - 1.5) / 9.0).clamp(0.0, 1.0);
    if alpha < 0.02 {
        return;
    }
    **visible = Visibility::Inherited;
    if let Some(mut material) = materials.get_mut(&looks.ghost) {
        material.base_color.set_alpha(alpha);
    }
    for (wheel, mut t) in &mut wheels {
        if wheel.0 < 2 {
            t.rotation = Quat::from_rotation_y(-a.steer * 0.42);
        }
    }
}

/// One slice through the hull: how far along, then the half widths and heights that shape it.
struct Slice {
    z: f32,
    floor: (f32, f32),
    side: (f32, f32),
    shoulder: f32,
    top: (f32, f32),
}

const fn slice(
    z: f32,
    floor: (f32, f32),
    side: (f32, f32),
    shoulder: f32,
    top: (f32, f32),
) -> Slice {
    Slice {
        z,
        floor,
        side,
        shoulder,
        top,
    }
}

const HULL: [Slice; 9] = [
    slice(-2.15, (0.50, -0.30), (0.62, -0.24), -0.14, (0.48, -0.10)),
    slice(-1.85, (0.72, -0.32), (0.80, -0.20), -0.04, (0.58, 0.01)),
    slice(-1.30, (0.55, -0.32), (0.60, -0.16), 0.06, (0.50, 0.12)),
    slice(-0.75, (0.72, -0.33), (0.86, -0.16), 0.12, (0.56, 0.18)),
    slice(0.0, (0.74, -0.33), (0.92, -0.14), 0.16, (0.60, 0.22)),
    slice(0.75, (0.70, -0.33), (0.89, -0.12), 0.20, (0.58, 0.26)),
    slice(1.30, (0.55, -0.32), (0.60, -0.10), 0.24, (0.52, 0.32)),
    slice(1.85, (0.66, -0.22), (0.80, -0.04), 0.26, (0.56, 0.34)),
    slice(2.05, (0.60, -0.10), (0.74, 0.02), 0.24, (0.52, 0.30)),
];

const CABIN: [Slice; 5] = [
    slice(-0.95, (0.50, 0.10), (0.50, 0.12), 0.14, (0.44, 0.15)),
    slice(-0.25, (0.56, 0.10), (0.56, 0.20), 0.38, (0.40, 0.52)),
    slice(0.35, (0.56, 0.10), (0.56, 0.22), 0.42, (0.38, 0.58)),
    slice(0.95, (0.52, 0.10), (0.52, 0.24), 0.36, (0.32, 0.50)),
    slice(1.65, (0.40, 0.10), (0.40, 0.26), 0.30, (0.20, 0.36)),
];

fn loft(shape: &mut Shape, slices: &[Slice], colors: [LinearRgba; 6]) {
    let ribs: Vec<[Vec3; 7]> = slices
        .iter()
        .map(|s| {
            [
                (0.0, s.floor.1),
                s.floor,
                s.side,
                (s.side.0 * 0.96, s.shoulder),
                s.top,
                (0.17f32.min(s.top.0), s.top.1),
                (0.0, s.top.1),
            ]
            .map(|(x, y)| Vec3::new(x, y, s.z))
        })
        .collect();
    let mirror = |p: Vec3| Vec3::new(-p.x, p.y, p.z);
    for pair in ribs.windows(2) {
        let (a, b) = (&pair[0], &pair[1]);
        for k in 0..6 {
            let q = [b[k], a[k], a[k + 1], b[k + 1]];
            shape.quad(q, colors[k]);
            shape.quad([q[3], q[2], q[1], q[0]].map(mirror), colors[k]);
        }
    }
    let (front, back) = (&ribs[0], &ribs[ribs.len() - 1]);
    for k in 0..6 {
        let c = if k < 2 { colors[1] } else { colors[2] };
        shape.quad(
            [
                front[k],
                mirror(front[k]),
                mirror(front[k + 1]),
                front[k + 1],
            ],
            c,
        );
        shape.quad(
            [mirror(back[k]), back[k], back[k + 1], mirror(back[k + 1])],
            colors[1],
        );
    }
}

fn body() -> Mesh {
    let mut shape = Shape::default();
    let (red, deep, cream, dark) = (
        rgb(0.92, 0.28, 0.20),
        rgb(0.76, 0.19, 0.15),
        rgb(0.95, 0.92, 0.85),
        rgb(0.11, 0.12, 0.15),
    );
    let (glass, pane) = (rgb(0.09, 0.14, 0.20), rgb(0.16, 0.24, 0.32));
    loft(&mut shape, &HULL, [dark, dark, deep, red, red, cream]);
    loft(&mut shape, &CABIN, [glass, glass, glass, pane, red, cream]);
    // A guard over each wheel, like on old racers.
    for mount in WHEELS {
        let m = mount.as_vec3() + Vec3::Y * (WHEEL_R - RIDE) as f32;
        let color = if m.z < 0.0 { red } else { deep };
        for i in 0..7 {
            let a = (12.0 + 26.0 * i as f32).to_radians();
            let r = 0.45;
            let at = m + Vec3::new(m.x.signum() * 0.02, a.sin() * r, -a.cos() * r);
            let turn = Quat::from_rotation_x(a - std::f32::consts::FRAC_PI_2);
            shape.cuboid(
                Transform::from_translation(at).with_rotation(turn),
                Vec3::new(0.36, 0.05, 0.22),
                color,
            );
        }
        let strut = Transform::from_xyz(m.x.signum() * 0.6, m.y, m.z);
        shape.cuboid(strut, Vec3::new(0.22, 0.08, 0.10), dark);
    }
    shape.cuboid(
        Transform::from_xyz(0.0, 0.70, 1.92),
        Vec3::new(1.72, 0.05, 0.40),
        cream,
    );
    for side in [-1.0, 1.0] {
        shape.cuboid(
            Transform::from_xyz(side * 0.86, 0.66, 1.92),
            Vec3::new(0.05, 0.24, 0.48),
            red,
        );
        shape.cuboid(
            Transform::from_xyz(side * 0.42, 0.50, 1.90),
            Vec3::new(0.05, 0.38, 0.16),
            dark,
        );
        let lamp = Transform::from_xyz(side * 0.50, -0.06, -2.02)
            .with_rotation(Quat::from_rotation_x(-0.5));
        shape.cuboid(lamp, Vec3::new(0.24, 0.10, 0.12), rgb(1.0, 0.98, 0.9));
        shape.cuboid(
            Transform::from_xyz(side * 0.32, 0.0, 2.05),
            Vec3::new(0.24, 0.20, 0.10),
            dark,
        );
    }
    shape.cuboid(
        Transform::from_xyz(0.0, -0.32, -2.16),
        Vec3::new(1.5, 0.05, 0.34),
        dark,
    );
    shape.mesh()
}

fn wheel() -> Mesh {
    let mut shape = Shape::default();
    let (r, half) = (WHEEL_R as f32, 0.15);
    let count = 14;
    let round = |x: f32, r: f32| -> Vec<Vec3> {
        ring(Vec3::ZERO, r, count, 0.0)
            .into_iter()
            .map(|p| Vec3::new(x, p.x, p.z))
            .collect()
    };
    let (tyre, side, hub) = (
        rgb(0.10, 0.10, 0.11),
        rgb(0.15, 0.15, 0.16),
        rgb(0.90, 0.87, 0.80),
    );
    let rings = [
        (round(-half, r * 0.60), side),
        (round(-half, r * 0.90), tyre),
        (round(-half * 0.75, r), tyre),
        (round(half * 0.75, r), tyre),
        (round(half, r * 0.90), side),
        (round(half, r * 0.60), side),
    ];
    for pair in rings.windows(2) {
        shape.band(&pair[1].0, &pair[0].0, |_| pair[0].1);
    }
    for x in [-half + 0.02, half - 0.02] {
        let rim = round(x, r * 0.62);
        // Every other wedge is dark, so you see the wheel turn.
        let color = |i: usize| if i % 4 < 2 { hub } else { side };
        if x > 0.0 {
            let back: Vec<Vec3> = rim.iter().rev().copied().collect();
            shape.fan(&back, Vec3::new(x, 0.0, 0.0), color);
        } else {
            shape.fan(&rim, Vec3::new(x, 0.0, 0.0), color);
        }
    }
    shape.mesh()
}
