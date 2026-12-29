//! The cars and the ghost on the screen: wheels, lights and the lean of the body.

use bevy::asset::uuid_handle;
use bevy::camera::visibility::RenderLayers;
use bevy::light::NotShadowCaster;
use bevy::prelude::*;
use bevy::render::render_resource::AsBindGroup;
use bevy::shader::ShaderRef;
use tenths_sim::car::{GRAVITY, RIDE, WHEEL_R, WHEELS};

use crate::boost::{self, Glow};
use crate::car_model::{self, Model};
use crate::garage::CARS;
use crate::game::{Drive, GhostOf, Screen, Seat, Seen};
use crate::library::{Library, Trace};
use crate::noise::smoothstep;
use crate::shape::{Shape, rgb};
use crate::sky::add_shader;
use crate::world::{Now, SEATS};

const GHOST_SHADER: Handle<Shader> = uuid_handle!("2d6f2f4a-7b8e-4c58-8a5e-b1b9f0a1c9d3");

pub struct CarViewPlugin;

impl Plugin for CarViewPlugin {
    fn build(&self, app: &mut App) {
        add_shader(app, &GHOST_SHADER, include_str!("ghost.wesl"), "tenths/ghost.wesl");
        app.add_plugins(MaterialPlugin::<Hologram>::default())
            .add_systems(Startup, spawn)
            .add_systems(Update, ((build, choose_skin, place_car).chain(), place_ghost));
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

/// Belongs to the car with this number.
#[derive(Component)]
struct Of(usize);

/// Drawn in the views where the car is far enough away to be solid, or in the others.
#[derive(Component)]
enum Skin {
    Solid,
    Light,
}

/// Leans in corners and dips under braking. Only for the eye: the sim's car stays level on its springs.
#[derive(Component, Default)]
#[require(Transform, Visibility)]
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

/// Behind an exhaust, or the shine of both on the road.
#[derive(Component)]
enum Flame {
    Fire,
    Shine,
}

/// The dark under the car, where no light from the sky gets.
#[derive(Component)]
struct Underside;

#[derive(Component)]
struct GhostRoot;

#[derive(Component)]
struct GhostWheel(usize);

/// The meshes of one design.
struct Parts {
    paint: [Handle<Mesh>; SEATS],
    /// Carbon, glass, head lamps and tail lamps.
    body: [Handle<Mesh>; 4],
    /// Tyre, rim, disc and caliper.
    wheel: [Handle<Mesh>; 4],
}

/// What cars are made of.
#[derive(Resource)]
struct Kit {
    cars: [Parts; CARS],
    fire: Handle<Mesh>,
    pool: Handle<Mesh>,
    dark: Handle<Mesh>,
    gloss: Handle<StandardMaterial>,
    carbon: Handle<StandardMaterial>,
    glass: Handle<StandardMaterial>,
    rubber: Handle<StandardMaterial>,
    metal: Handle<StandardMaterial>,
    shade: Handle<StandardMaterial>,
    ghost: Handle<Hologram>,
}

/// The parts of one car that glow on their own, and how its wheels stand.
#[derive(Component)]
struct Looks {
    head: Handle<StandardMaterial>,
    tail: Handle<StandardMaterial>,
    disc: Handle<StandardMaterial>,
    flame: Handle<Glow>,
    /// How strong the fire burns, 0 to 1.
    fire: f32,
    last_vel: Vec3,
    heat: f32,
    steer: f32,
}

/// The paint of each player, as in `hud::PLAYERS`.
const PAINT: [LinearRgba; SEATS] = [
    LinearRgba::rgb(0.52, 0.014, 0.010),
    LinearRgba::rgb(0.010, 0.105, 0.62),
    LinearRgba::rgb(0.78, 0.36, 0.008),
    LinearRgba::rgb(0.27, 0.020, 0.50),
];

fn spawn(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut holograms: ResMut<Assets<Hologram>>,
) {
    let gloss = materials.add(StandardMaterial {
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
    let ghost = holograms.add(Hologram { color: LinearRgba::WHITE });

    let cars = std::array::from_fn(|design| {
        let paint = PAINT.map(|color| meshes.add(car_model::car(design, color).paint.mesh()));
        let Model { carbon: b, glass: c, head: d, tail: e, .. } = car_model::car(design, PAINT[0]);
        let body = [b, c, d, e].map(|s| meshes.add(s.mesh()));
        let wheel = car_model::wheel(design);
        let wheel = [wheel.tyre, wheel.rim, wheel.disc, wheel.caliper].map(|s| meshes.add(s.mesh()));
        Parts { paint, body, wheel }
    });
    let (fire, pool) = (meshes.add(boost::fire()), meshes.add(boost::pool()));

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

    commands.spawn((GhostRoot, Transform::default(), Visibility::Hidden));
    commands.insert_resource(Kit { cars, fire, pool, dark, gloss, carbon, glass, rubber, metal, shade, ghost });
}

/// The shape of a car as a hologram. `mark` gets 0 to 3 for the wheels and 4 for the rest.
fn light_car<M: Bundle>(
    p: &mut ChildSpawnerCommands,
    parts: &Parts,
    look: &Handle<Hologram>,
    mark: impl Fn(usize) -> M,
) {
    for mesh in [&parts.paint[0], &parts.body[0], &parts.body[1]] {
        p.spawn((mark(4), Mesh3d(mesh.clone()), MeshMaterial3d(look.clone()), NotShadowCaster));
    }
    for (i, mount) in WHEELS.iter().enumerate() {
        p.spawn((
            mark(i),
            Mesh3d(parts.wheel[0].clone()),
            MeshMaterial3d(look.clone()),
            Transform::from_translation(mount.as_vec3() + Vec3::Y * (WHEEL_R - RIDE) as f32),
            NotShadowCaster,
        ));
    }
}

/// Every car on the line gets a body, and one of light for the views that are too close to it.
fn build(
    mut commands: Commands,
    seats: Query<(Entity, &Seat), Added<Seat>>,
    kit: Res<Kit>,
    ghost: Single<Entity, With<GhostRoot>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut holograms: ResMut<Assets<Hologram>>,
    mut glows: ResMut<Assets<Glow>>,
) {
    for (entity, seat) in &seats {
        let parts = &kit.cars[seat.car];
        if seat.no == 0 {
            commands.entity(*ghost).despawn_children().with_children(|p| light_car(p, parts, &kit.ghost, GhostWheel));
        }
        let no = seat.no;
        let lamp = |r: f32, g: f32, b: f32| StandardMaterial { base_color: Color::linear_rgb(r, g, b), perceptual_roughness: 0.3, ..default() };
        let head = materials.add(lamp(0.8, 0.8, 0.8));
        let tail = materials.add(lamp(0.4, 0.01, 0.01));
        let disc = materials.add(StandardMaterial { perceptual_roughness: 0.35, metallic: 0.8, ..default() });
        let light = holograms.add(Hologram { color: (PAINT[seat.paint] * 2.2).with_alpha(0.7) });
        let flame = glows.add(Glow { color: LinearRgba::NONE });
        let paint = &parts.paint[seat.paint];
        let [carbon, glass, front, back] = &parts.body;
        let [tyre, rim, plate, caliper] = &parts.wheel;
        let part = |mesh: &Handle<Mesh>, material: &Handle<StandardMaterial>| {
            (Of(no), Skin::Solid, Mesh3d(mesh.clone()), MeshMaterial3d(material.clone()), RenderLayers::layer(no + 1))
        };
        commands.entity(entity).with_children(|p| {
            p.spawn((part(&kit.dark, &kit.shade), Underside, NotShadowCaster));
            let burning = |mesh: &Handle<Mesh>| (Of(no), Skin::Solid, Mesh3d(mesh.clone()), MeshMaterial3d(flame.clone()), RenderLayers::layer(no + 1), NotShadowCaster);
            p.spawn((burning(&kit.pool), Flame::Shine, Transform::from_xyz(0.0, 0.05 - RIDE as f32, 3.1).with_scale(Vec3::new(1.5, 1.0, 2.2))));
            p.spawn((Of(no), Body::default())).with_children(|p| {
                for (mesh, material) in [(paint, &kit.gloss), (carbon, &kit.carbon), (glass, &kit.glass), (front, &head), (back, &tail)] {
                    p.spawn(part(mesh, material));
                }
                for side in [-1.0, 1.0] {
                    p.spawn((burning(&kit.fire), Flame::Fire, Transform::from_translation(car_model::EXHAUST[seat.car] * Vec3::new(side, 1.0, 1.0) - Vec3::Z * 0.05)));
                }
            });
            for index in 0..4 {
                p.spawn((Of(no), Mount(index), Transform::default(), Visibility::default())).with_children(|p| {
                    // The wheel is made for the right side. On the left it is turned around.
                    let side = Transform::from_rotation(Quat::from_rotation_y(if index % 2 == 0 { std::f32::consts::PI } else { 0.0 }));
                    p.spawn((side, Visibility::default())).with_children(|p| {
                        p.spawn(part(caliper, &kit.carbon));
                        p.spawn((Of(no), Spinning { index, turned: 0.0 }, Transform::default(), Visibility::default())).with_children(|p| {
                            for (mesh, material) in [(tyre, &kit.rubber), (rim, &kit.metal), (plate, &disc)] {
                                p.spawn(part(mesh, material));
                            }
                        });
                    });
                });
            }
            p.spawn((Transform::default(), Visibility::default())).with_children(|p| {
                light_car(p, parts, &light, |_| (Of(no), Skin::Light, RenderLayers::none()));
            });
        });
        commands.entity(entity).insert(Looks { head, tail, disc, flame, fire: 0.0, last_vel: Vec3::ZERO, heat: 0.0, steer: 0.0 });
    }
}

/// Cars drive through each other. One that is in your car or between it and your eye is only light, so you always see
/// where you go.
fn choose_skin(
    seats: Query<(&Seat, &Seen)>,
    fresh: Query<(), Added<Skin>>,
    mut parts: Query<(&Of, &Skin, &mut RenderLayers)>,
    mut was: Local<[[bool; SEATS]; SEATS]>,
) {
    let mut near = [[false; SEATS]; SEATS];
    for (seat, seen) in &seats {
        for (view, own) in seats.iter().filter(|(s, _)| s.no != seat.no) {
            let gap = own.rot.inverse() * (seen.pos - own.pos);
            let more = if was[seat.no][view.no] { 0.4 } else { 0.0 };
            near[seat.no][view.no] = gap.x.abs() < 2.4 + more && gap.y.abs() < 5.0 && (-5.2 - more..9.5 + more).contains(&gap.z);
        }
    }
    if *was == near && fresh.is_empty() {
        return;
    }
    *was = near;
    for (of, skin, mut layers) in &mut parts {
        let light = matches!(skin, Skin::Light);
        *layers = (0..SEATS)
            .filter(|&view| near[of.0][view] == light)
            .fold(RenderLayers::none(), |layers, view| layers.with(view + 1));
    }
}

fn place_car(
    time: Res<Time>,
    now: Res<Now>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut glows: ResMut<Assets<Glow>>,
    mut seats: Query<(&Seat, &Seen, &mut Looks, &mut Transform), (Without<Body>, Without<Mount>, Without<Spinning>, Without<Flame>, Without<Underside>)>,
    mut unders: Query<(&Of, &mut Transform, &mut Visibility), (With<Underside>, Without<Body>, Without<Mount>, Without<Spinning>, Without<Flame>)>,
    mut bodies: Query<(&Of, &mut Body, &mut Transform), (Without<Mount>, Without<Spinning>, Without<Flame>)>,
    mut mounts: Query<(&Of, &Mount, &mut Transform), (Without<Spinning>, Without<Flame>)>,
    mut spinning: Query<(&Of, &mut Spinning, &mut Transform), Without<Flame>>,
    mut flames: Query<(&Of, &Flame, &mut Transform, &mut Visibility)>,
) {
    let dt = time.delta_secs().max(1e-4);
    for (seat, seen, mut looks, mut root) in &mut seats {
        let looks = &mut *looks;
        let car = &seat.race.car;
        root.translation = seen.pos;
        root.rotation = seen.rot;

        let push = seen.rot.inverse() * ((seen.vel - looks.last_vel) / dt).clamp_length_max(60.0);
        looks.last_vel = seen.vel;
        let grounded = car.grounded() >= 3;
        let want = if grounded { Vec2::new(-push.x * 0.0025, -push.z * 0.0021) } else { Vec2::ZERO };
        // The body hangs on soft springs, so it leans in, comes back and settles.
        let Some((_, mut body, mut transform)) = bodies.iter_mut().find(|(of, ..)| of.0 == seat.no) else { continue };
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
        looks.steer += (want.clamp(-0.65, 0.65) - looks.steer) * (1.0 - (-18.0 * dt).exp());
        let squeeze = car.wheels.iter().map(|w| w.squeeze).sum::<f64>() / 4.0;
        for (_, mut under, mut visible) in unders.iter_mut().filter(|(of, ..)| of.0 == seat.no) {
            *visible = if car.grounded() == 4 { Visibility::Inherited } else { Visibility::Hidden };
            under.translation.y = 0.025 - (RIDE + rest - squeeze) as f32;
        }
        for (_, mount, mut transform) in mounts.iter_mut().filter(|(of, ..)| of.0 == seat.no) {
            let i = mount.0;
            let squeeze = car.wheels[i].squeeze.clamp(-0.12, 0.25);
            let drop = (RIDE + rest - squeeze - WHEEL_R) as f32;
            let mut place = WHEELS[i].as_vec3();
            place.y -= drop;
            transform.translation = transform.translation.lerp(place, 1.0 - (-30.0 * dt).exp());
            transform.rotation = Quat::from_rotation_y(if i < 2 { looks.steer } else { 0.0 });
        }
        for (_, mut wheel, mut transform) in spinning.iter_mut().filter(|(of, ..)| of.0 == seat.no) {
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
        looks.heat += (if braking { 1.0 } else { 0.0 } - looks.heat) * (1.0 - (-dt * if braking { 1.6 } else { 0.7 }).exp());
        let mut glow = |handle: &Handle<StandardMaterial>, color: LinearRgba| {
            if let Some(mut material) = materials.get_mut(handle) {
                material.emissive = color;
            }
        };
        glow(&looks.tail, LinearRgba::rgb(1.0, 0.030, 0.015) * if seen.brake { 16.0 } else { 1.6 });
        glow(&looks.head, LinearRgba::rgb(1.0, 0.95, 0.85) * (2.5 + now.lamps));
        glow(&looks.disc, LinearRgba::rgb(1.0, 0.16, 0.02) * looks.heat.powi(2) * 9.0);

        // Blue fire from a boost pad, a smaller orange one from the shove after a slide.
        let want = if car.boost > 0.0 { 1.0 } else { car.shove as f32 * 0.6 };
        looks.fire += (want - looks.fire) * (1.0 - (-dt * if want > looks.fire { 26.0 } else { 7.0 }).exp());
        let fire = looks.fire;
        if let Some(mut glow) = glows.get_mut(&looks.flame) {
            let color = if car.boost > 0.0 { rgb(0.02, 0.74, 1.0) } else if car.shove > 0.0 { rgb(1.0, 0.45, 0.10) } else { glow.color };
            glow.color = color.with_alpha(fire * (1.5 + now.lamps * 0.1));
        }
        for (_, flame, mut transform, mut visible) in flames.iter_mut().filter(|(of, ..)| of.0 == seat.no) {
            let on = fire > 0.03 && (matches!(flame, Flame::Fire) || car.grounded() == 4);
            *visible = if on { Visibility::Inherited } else { Visibility::Hidden };
            if matches!(flame, Flame::Fire) {
                let wide = 0.75 + 0.55 * fire;
                transform.scale = Vec3::new(wide, wide, (0.35 + 1.25 * fire) * (0.90 + 0.2 * fastrand::f32()));
            }
        }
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
    seats: Query<(&Seat, &Seen)>,
    now: Res<Now>,
    kit: Res<Kit>,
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
    let Ok((seat, seen)) = seats.single() else { return };
    if *screen.get() != Screen::Race {
        return;
    }
    let (at, part) = drive.ghost_step(&seat.race);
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
    if let Some(mut material) = holograms.get_mut(&kit.ghost) {
        material.color = (rgb(0.35, 0.80, 1.0) * (0.9 + now.lamps * 0.25)).with_alpha(alpha);
    }
    for (wheel, mut t) in &mut wheels {
        if wheel.0 < 2 {
            t.rotation = Quat::from_rotation_y(-a.steer * 0.42);
        }
    }
}