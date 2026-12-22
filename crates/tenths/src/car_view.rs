//! The car and the ghost on the screen: wheels, lights and the lean of the body.

use bevy::asset::uuid_handle;
use bevy::light::NotShadowCaster;
use bevy::prelude::*;
use bevy::render::render_resource::AsBindGroup;
use bevy::shader::ShaderRef;
use tenths_sim::car::{GRAVITY, RIDE, WHEEL_R, WHEELS};

use crate::car_model::{self, Model};
use crate::game::{Drive, GhostOf, Screen, Seen};
use crate::library::{Library, Trace};
use crate::noise::smoothstep;
use crate::shape::{Shape, rgb};
use crate::sky::add_shader;
use crate::world::Now;

const GHOST_SHADER: Handle<Shader> = uuid_handle!("2d6f2f4a-7b8e-4c58-8a5e-b1b9f0a1c9d3");

pub struct CarViewPlugin;

impl Plugin for CarViewPlugin {
    fn build(&self, app: &mut App) {
        add_shader(app, &GHOST_SHADER, include_str!("ghost.wesl"), "tenths/ghost.wesl");
        app.add_plugins(MaterialPlugin::<Hologram>::default())
            .add_systems(Startup, spawn)
            .add_systems(Update, (place_car, place_ghost));
    }
}

#[derive(Asset, AsBindGroup, TypePath, Debug, Clone)]
struct Hologram {
    #[uniform(0)]
    color: LinearRgba,
}

impl Material for Hologram {
    fn fragment_shader() -> ShaderRef {
        GHOST_SHADER.into()
    }

    fn alpha_mode(&self) -> AlphaMode {
        AlphaMode::Blend
    }

    fn enable_shadows() -> bool {
        false
    }
}

#[derive(Component)]
struct CarRoot;

/// Leans in corners and dips under braking. Only for the eye: the sim's car stays level on its springs.
#[derive(Component, Default)]
struct Body {
    lean: Vec2,
    speed: Vec2,
}

/// Stands with the wheel: steers and moves up and down.
#[derive(Component)]
struct Mount(usize);

/// Turns with the wheel.
#[derive(Component)]
struct Spinning {
    index: usize,
    turned: f32,
}

#[derive(Component)]
struct Flame;

/// The dark under the car, where no light from the sky gets.
#[derive(Component)]
struct Underside;

#[derive(Component)]
struct GhostRoot;

#[derive(Component)]
struct GhostWheel(usize);

#[derive(Resource)]
struct Looks {
    head: Handle<StandardMaterial>,
    tail: Handle<StandardMaterial>,
    disc: Handle<StandardMaterial>,
    ghost: Handle<Hologram>,
}

fn spawn(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut holograms: ResMut<Assets<Hologram>>,
) {
    let paint = materials.add(StandardMaterial {
        perceptual_roughness: 0.42,
        metallic: 0.25,
        reflectance: 0.5,
        clearcoat: 1.0,
        clearcoat_perceptual_roughness: 0.06,
        ..default()
    });
    let carbon = materials.add(StandardMaterial { perceptual_roughness: 0.38, reflectance: 0.5, ..default() });
    let glass = materials.add(StandardMaterial { perceptual_roughness: 0.05, reflectance: 0.7, ..default() });
    let rubber = materials.add(StandardMaterial { perceptual_roughness: 0.86, reflectance: 0.3, ..default() });
    let metal = materials.add(StandardMaterial { perceptual_roughness: 0.28, metallic: 0.9, ..default() });
    let lamp = |r: f32, g: f32, b: f32| StandardMaterial { base_color: Color::linear_rgb(r, g, b), perceptual_roughness: 0.3, ..default() };
    let head = materials.add(lamp(0.8, 0.8, 0.8));
    let tail = materials.add(lamp(0.4, 0.01, 0.01));
    let disc = materials.add(StandardMaterial { perceptual_roughness: 0.35, metallic: 0.8, ..default() });
    let flame = materials.add(StandardMaterial {
        base_color: Color::BLACK,
        emissive: LinearRgba::rgb(0.35, 0.75, 1.0) * 22.0,
        ..default()
    });
    let ghost = holograms.add(Hologram { color: LinearRgba::WHITE });

    let Model { paint: a, carbon: b, glass: c, head: d, tail: e } = car_model::car();
    let [a, b, c, d, e] = [a, b, c, d, e].map(|s| meshes.add(s.mesh()));
    let wheel = car_model::wheel();
    let [tyre, rim, plate, caliper] = [wheel.tyre, wheel.rim, wheel.disc, wheel.caliper].map(|s| meshes.add(s.mesh()));
    let cone = meshes.add(Cone { radius: 0.05, height: 1.0 }.mesh().resolution(12).build().rotated_by(Quat::from_rotation_x(std::f32::consts::FRAC_PI_2)).translated_by(Vec3::Z * 0.5));

    let mut dark = Shape::default();
    let points: Vec<(Vec3, Vec3, LinearRgba, Vec2)> = (0..21 * 13)
        .map(|i| {
            let (x, z) = ((i % 13) as f32 / 6.0 - 1.0, 1.0 - (i / 13) as f32 / 10.0);
            let out = |v: f32, flat: f32| 1.0 - smoothstep(flat, 1.0, v.abs());
            let a = out(x, 0.45) * out(z, 0.62) * 0.86;
            (Vec3::new(x * 1.55, 0.0, z * 3.0), Vec3::Y, LinearRgba::new(0.0, 0.0, 0.0, a), Vec2::ZERO)
        })
        .collect();
    dark.net(&points, 13, |_| true);
    let dark = meshes.add(dark.mesh());
    let shade = materials.add(StandardMaterial { unlit: true, alpha_mode: AlphaMode::Blend, depth_bias: 60.0, ..default() });

    commands.spawn((CarRoot, Transform::default(), Visibility::default())).with_children(|p| {
        p.spawn((Underside, Mesh3d(dark), MeshMaterial3d(shade), Transform::default(), Visibility::default(), NotShadowCaster));
        p.spawn((Body::default(), Transform::default(), Visibility::default())).with_children(|p| {
            for (mesh, material) in [(&a, &paint), (&b, &carbon), (&c, &glass), (&d, &head), (&e, &tail)] {
                p.spawn((Mesh3d(mesh.clone()), MeshMaterial3d(material.clone())));
            }
            for x in [-0.17, 0.17] {
                p.spawn((Flame, Mesh3d(cone.clone()), MeshMaterial3d(flame.clone()), Transform::from_xyz(x, 0.065, 2.26), NotShadowCaster));
            }
        });
        for index in 0..4 {
            p.spawn((Mount(index), Transform::default(), Visibility::default())).with_children(|p| {
                // The wheel is made for the right side. On the left it is turned around.
                let side = Transform::from_rotation(Quat::from_rotation_y(if index % 2 == 0 { std::f32::consts::PI } else { 0.0 }));
                p.spawn((side, Visibility::default())).with_children(|p| {
                    p.spawn((Mesh3d(caliper.clone()), MeshMaterial3d(carbon.clone())));
                    p.spawn((Spinning { index, turned: 0.0 }, Transform::default(), Visibility::default())).with_children(|p| {
                        for (mesh, material) in [(&tyre, &rubber), (&rim, &metal), (&plate, &disc)] {
                            p.spawn((Mesh3d(mesh.clone()), MeshMaterial3d(material.clone())));
                        }
                    });
                });
            });
        }
    });
    commands.spawn((GhostRoot, Transform::default(), Visibility::Hidden)).with_children(|p| {
        for mesh in [&a, &b, &c] {
            p.spawn((Mesh3d(mesh.clone()), MeshMaterial3d(ghost.clone()), NotShadowCaster));
        }
        for (i, mount) in WHEELS.iter().enumerate() {
            p.spawn((
                GhostWheel(i),
                Mesh3d(tyre.clone()),
                MeshMaterial3d(ghost.clone()),
                Transform::from_translation(mount.as_vec3() + Vec3::Y * (WHEEL_R - RIDE) as f32),
                NotShadowCaster,
            ));
        }
    });
    commands.insert_resource(Looks { head, tail, disc, ghost });
}

fn place_car(
    time: Res<Time>,
    drive: Option<Res<Drive>>,
    seen: Res<Seen>,
    now: Res<Now>,
    looks: Res<Looks>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut root: Single<&mut Transform, (With<CarRoot>, Without<Body>, Without<Mount>, Without<Spinning>, Without<Flame>, Without<Underside>)>,
    mut under: Single<(&mut Transform, &mut Visibility), (With<Underside>, Without<Body>, Without<Mount>, Without<Spinning>, Without<Flame>)>,
    mut body: Single<(&mut Body, &mut Transform), (Without<Mount>, Without<Spinning>, Without<Flame>)>,
    mut mounts: Query<(&Mount, &mut Transform), (Without<Spinning>, Without<Flame>)>,
    mut spinning: Query<(&mut Spinning, &mut Transform), Without<Flame>>,
    mut flames: Query<(&mut Transform, &mut Visibility), With<Flame>>,
    mut last_vel: Local<Vec3>,
    mut heat: Local<f32>,
    mut steer: Local<f32>,
) {
    let Some(drive) = drive else { return };
    let dt = time.delta_secs().max(1e-4);
    let car = &drive.race.car;
    root.translation = seen.pos;
    root.rotation = seen.rot;

    let push = seen.rot.inverse() * ((seen.vel - *last_vel) / dt).clamp_length_max(60.0);
    *last_vel = seen.vel;
    let grounded = car.grounded() >= 3;
    let want = if grounded { Vec2::new(-push.x * 0.0019, -push.z * 0.0017) } else { Vec2::ZERO };
    // The body hangs on soft springs, so it leans in, comes back and settles.
    let (body, transform) = &mut *body;
    let pull = (want - body.lean) * 190.0 - body.speed * 17.0;
    let step = dt.min(0.02);
    let speed = body.speed + pull * step;
    body.speed = speed;
    let lean = body.lean + speed * step;
    body.lean = lean;
    transform.rotation = Quat::from_rotation_z(lean.x) * Quat::from_rotation_x(-lean.y);

    let ahead = seen.vel.dot(seen.rot * Vec3::NEG_Z);
    let rest = GRAVITY / (4.0 * 62.0);
    // In a slide the front wheels point where the car goes.
    let want = -(car.steer as f32) * 0.40 * (1.0 - car.drift as f32 * 0.6) + car.slip() as f32 * car.drift as f32 * 0.95;
    *steer += (want.clamp(-0.65, 0.65) - *steer) * (1.0 - (-18.0 * dt).exp());
    let (under, visible) = &mut *under;
    **visible = if car.grounded() == 4 { Visibility::Inherited } else { Visibility::Hidden };
    let squeeze = car.wheels.iter().map(|w| w.squeeze).sum::<f64>() / 4.0;
    under.translation.y = 0.025 - (RIDE + rest - squeeze) as f32;
    for (mount, mut transform) in &mut mounts {
        let i = mount.0;
        let squeeze = car.wheels[i].squeeze.clamp(-0.12, 0.25);
        let drop = (RIDE + rest - squeeze - WHEEL_R) as f32;
        let mut place = WHEELS[i].as_vec3();
        place.y -= drop;
        transform.translation = transform.translation.lerp(place, 1.0 - (-30.0 * dt).exp());
        transform.rotation = Quat::from_rotation_y(if i < 2 { *steer } else { 0.0 });
    }
    for (mut wheel, mut transform) in &mut spinning {
        let rear = wheel.index >= 2;
        let locked = seen.brake && ahead > 3.0 && car.drift > 0.3 && rear;
        // Sliding under power, the rear wheels turn faster than the road goes by.
        let extra = if rear && seen.gas { 1.0 + car.drift as f32 * 0.35 } else { 1.0 };
        if !locked {
            wheel.turned = (wheel.turned + ahead * extra * dt / WHEEL_R as f32) % std::f32::consts::TAU;
        }
        let way = if wheel.index % 2 == 0 { 1.0 } else { -1.0 };
        transform.rotation = Quat::from_rotation_x(way * wheel.turned);
    }

    // Discs glow after hard braking and cool down slowly.
    let braking = seen.brake && ahead > 8.0;
    *heat += (if braking { 1.0 } else { 0.0 } - *heat) * (1.0 - (-dt * if braking { 1.6 } else { 0.7 }).exp());
    let mut glow = |handle: &Handle<StandardMaterial>, color: LinearRgba| {
        if let Some(mut material) = materials.get_mut(handle) {
            material.emissive = color;
        }
    };
    glow(&looks.tail, LinearRgba::rgb(1.0, 0.030, 0.015) * if seen.brake { 16.0 } else { 1.6 });
    glow(&looks.head, LinearRgba::rgb(1.0, 0.95, 0.85) * (2.5 + now.lamps));
    glow(&looks.disc, LinearRgba::rgb(1.0, 0.16, 0.02) * heat.powi(2) * 9.0);
    for (i, (mut transform, mut visible)) in flames.iter_mut().enumerate() {
        *visible = if car.boost > 0.0 { Visibility::Inherited } else { Visibility::Hidden };
        let flicker = 0.75 + 0.5 * fastrand::f32();
        let long = (0.35 + car.boost as f32 * 1.9) * flicker;
        transform.scale = Vec3::new(1.2, 1.2, long + i as f32 * 0.02);
    }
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
    now: Res<Now>,
    looks: Res<Looks>,
    mut holograms: ResMut<Assets<Hologram>>,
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
    let alpha = ((gap - 1.6) / 9.0).clamp(0.0, 1.0);
    if alpha < 0.02 {
        return;
    }
    **visible = Visibility::Inherited;
    if let Some(mut material) = holograms.get_mut(&looks.ghost) {
        material.color = (rgb(0.35, 0.80, 1.0) * (0.9 + now.lamps * 0.25)).with_alpha(alpha);
    }
    for (wheel, mut t) in &mut wheels {
        if wheel.0 < 2 {
            t.rotation = Quat::from_rotation_y(-a.steer * 0.42);
        }
    }
}
