//! The hall where the car of your choice stands and turns. It is a room of its own, seen only by the camera in it.

use std::f32::consts::{FRAC_PI_2, PI, TAU};
use std::sync::Mutex;
use std::sync::mpsc::{Receiver, channel};

use bevy::asset::uuid_handle;
use bevy::camera::visibility::RenderLayers;
use bevy::input::mouse::{AccumulatedMouseMotion, AccumulatedMouseScroll};
use bevy::light::NotShadowCaster;
use bevy::mesh::MeshVertexBufferLayoutRef;
use bevy::pbr::{MaterialPipeline, MaterialPipelineKey};
use bevy::post_process::effect_stack::ChromaticAberration;
use bevy::prelude::*;
use bevy::render::render_resource::{AsBindGroup, RenderPipelineDescriptor, ShaderType, SpecializedMeshPipelineError};
use bevy::render::view::{ColorGrading, ColorGradingGlobal, ColorGradingSection};
use bevy::shader::ShaderRef;

use crate::camera::Eye;
use crate::car_model::{HUB, form};
use crate::car_view::{Coated, Kit, Stance, assemble};
use crate::flight::aim;
use crate::game::Screen;
use crate::garage::Garage;
use crate::livery::{Livery, Row};
use crate::noise::smoothstep;
use crate::parcel::Drawn;
use crate::shape::{Shape, rgb};
use crate::sky::{EXPOSURE, add_shader, cubes};
use crate::wear::Wear;
use crate::world::Now;

const ROOM_SHADER: Handle<Shader> = uuid_handle!("0f7a2b1e-93c4-4d5e-b6a7-18c9d0e1f2a3");

/// Everything in the hall is on this layer, and nothing else is.
pub const LAYER: usize = 8;
/// Half as wide as each of the lamps under the roof.
const LAMPS: [f32; 3] = [0.20, 0.85, 0.20];
/// How high the body of a car is over the floor.
const HIGH: f32 = tenths_sim::car::RIDE as f32;

pub struct ShowroomPlugin;

impl Plugin for ShowroomPlugin {
    fn build(&self, app: &mut App) {
        add_shader(app, &ROOM_SHADER, include_str!("room.wesl"), "tenths/room.wesl");
        app.add_plugins(MaterialPlugin::<Walls>::default())
            .init_resource::<Desk>()
            .add_systems(Startup, set_up)
            .add_systems(PreUpdate, open.run_if(in_state(Screen::Garage).and_then(not(resource_exists::<Scene>))))
            .add_systems(OnExit(Screen::Garage), close)
            .add_systems(Update, (dress, turn, look).chain().run_if(in_state(Screen::Garage).and_then(resource_exists::<Scene>)));
    }
}

/// What you are choosing. Row 0 is the car, the others are those of `Row::ALL`.
#[derive(Resource, Default, PartialEq, Clone, Copy)]
pub struct Desk {
    pub row: usize,
    /// Something you have not earned yet. It is only tried on.
    pub trying: Option<usize>,
}

impl Desk {
    pub fn row(&self) -> Option<Row> {
        self.row.checked_sub(1).map(|i| Row::ALL[i].0)
    }

    pub fn livery(&self, garage: &Garage) -> Livery {
        let mut look = garage.look(garage.car);
        if let (Some(row), Some(i)) = (self.row(), self.trying) {
            look.set(row, i);
        }
        look
    }
}

#[derive(Asset, AsBindGroup, TypePath, Debug, Clone)]
struct Walls {
    #[uniform(0)]
    room: Room,
    floor: bool,
}

/// As in `room.wesl`.
#[derive(ShaderType, Clone, Copy, Debug, Default)]
struct Room {
    light: Vec4,
    car: Vec4,
}

impl Material for Walls {
    fn fragment_shader() -> ShaderRef {
        ROOM_SHADER.into()
    }

    fn alpha_mode(&self) -> AlphaMode {
        if self.floor { AlphaMode::Premultiplied } else { AlphaMode::Opaque }
    }

    fn enable_shadows() -> bool {
        false
    }

    /// The floor covers the glass of the car below it.
    fn depth_bias(&self) -> f32 {
        if self.floor { 1.0e4 } else { 0.0 }
    }

    fn specialize(
        _: &MaterialPipeline,
        descriptor: &mut RenderPipelineDescriptor,
        _: &MeshVertexBufferLayoutRef,
        _: MaterialPipelineKey<Self>,
    ) -> Result<(), SpecializedMeshPipelineError> {
        descriptor.primitive.cull_mode = None;
        Ok(())
    }
}

#[derive(Clone, Copy)]
enum Stuff {
    Stone = 0,
    Wood = 1,
    Steel = 2,
    Lamp = 3,
    Sea = 4,
    Floor = 5,
    Plain = 6,
    Panel = 7,
}

fn of(stuff: Stuff, color: LinearRgba) -> LinearRgba {
    color.with_alpha(stuff as i32 as f32 / 32.0)
}

/// The meshes and materials of the hall, and the light in it once a thread has worked it out.
#[derive(Resource)]
struct Hall {
    room: Handle<Mesh>,
    below: Handle<Mesh>,
    floor: Handle<Mesh>,
    looks: [Handle<Walls>; 3],
    light: Mutex<Receiver<(Drawn, Drawn)>>,
    around: Option<(Handle<Image>, Handle<Image>)>,
}

/// Goes when you leave the hall.
#[derive(Component)]
struct Inside;

/// The car on the table, or the one in the floor.
#[derive(Component)]
struct Shown;

/// One of the lamps on the car, and how bright it gets.
#[derive(Component)]
struct Spot(f32);

/// How things stand in the hall right now.
#[derive(Resource)]
struct Scene {
    since: f32,
    /// Goes down while cars are swapped.
    bright: f32,
    /// What is on the table.
    car: Option<(usize, u8)>,
    livery: Livery,
    fresh: f32,
    turn: f32,
    lift: f32,
    near: f32,
    /// Seconds until the table turns by itself again.
    rest: f32,
    spin: f32,
    eye: Vec3,
    target: Vec3,
    fov: f32,
    /// How far the car stands above its springs, and how fast that changes.
    sink: Vec2,
}

fn set_up(mut commands: Commands, mut meshes: ResMut<Assets<Mesh>>, mut walls: ResMut<Assets<Walls>>) {
    let (send, light) = channel();
    crate::threads::errands(0, |_: ()| cubes(hall), vec![()], move |made| {
        // Nobody listens any more once the game closes.
        let _ = send.send(made);
    });
    let mut floor = Shape::default();
    floor.quad([Vec3::new(-9.0, 0.0, 12.0), Vec3::new(9.0, 0.0, 12.0), Vec3::new(9.0, 0.0, -9.0), Vec3::new(-9.0, 0.0, -9.0)], of(Stuff::Floor, LinearRgba::BLACK));
    commands.insert_resource(Hall {
        room: meshes.add(room().mesh()),
        below: meshes.add(room().flipped().mesh()),
        floor: meshes.add(floor.mesh()),
        looks: [false, false, true].map(|floor| walls.add(Walls { room: Room::default(), floor })),
        light: Mutex::new(light),
        around: None,
    });
}

/// What the car sees around it, in the colours of `room.wesl`.
fn hall(dir: Vec3) -> Vec3 {
    let from = Vec3::new(0.0, 0.5, 0.0);
    let far = |from: f32, dir: f32, low: f32, high: f32| if dir > 0.0 { (high - from) / dir } else { (low - from) / dir.min(-1e-6) };
    let t = [far(from.x, dir.x, -9.0, 9.0), far(from.y, dir.y, 0.0, 5.2), far(from.z, dir.z, -9.0, 12.0)];
    let near = t[0].min(t[1]).min(t[2]);
    let p = from + dir * near;
    let warm = Vec3::new(1.0, 0.80, 0.58);
    if near == t[1] {
        if dir.y < 0.0 {
            return Vec3::new(0.030, 0.027, 0.025) * (1.0 - 0.7 * smoothstep(3.0, 0.5, p.xz().length()));
        }
        let i = ((p.x + 4.2) / 4.2).round().clamp(0.0, 2.0);
        let edge = smoothstep(0.03, -0.05, (p.x - i * 4.2 + 4.2).abs() - LAMPS[i as usize]) * smoothstep(8.2, 7.9, p.z) * smoothstep(-5.7, -5.4, p.z);
        return Vec3::new(0.030, 0.021, 0.014).lerp(Vec3::new(1.0, 0.92, 0.81) * 9.0, edge);
    }
    if near == t[0] {
        let stone = warm * 0.085 * (0.4 + p.y * 0.2);
        if dir.x > 0.0 {
            let frame = smoothstep(4.1, 3.9, p.y) * smoothstep(0.6, 0.8, p.y) * smoothstep(5.2, 4.9, p.z) * smoothstep(-3.4, -3.1, p.z);
            return stone.lerp(Vec3::new(1.0, 0.85, 0.66) * 2.6, frame);
        }
        return stone;
    }
    if dir.z < 0.0 && p.y > 0.55 && p.y < 4.25 && p.x.abs() < 7.6 {
        let high = (dir.y / -dir.z).max(0.0);
        let glow = (-((dir.x / -dir.z + 0.20) * 1.5).powi(2)).exp();
        let low = Vec3::new(1.0, 0.40, 0.13) * (0.45 + 0.85 * glow);
        return low.lerp(Vec3::new(0.050, 0.085, 0.18), smoothstep(0.01, 0.09, high));
    }
    let stone = warm * 0.075 * (0.4 + p.y * 0.2);
    if dir.z > 0.0 {
        // A big soft lamp behind you, so the side you look at is never dark.
        let frame = smoothstep(4.6, 4.2, p.x.abs()) * smoothstep(1.0, 1.4, p.y) * smoothstep(4.4, 4.0, p.y);
        return stone.lerp(Vec3::new(1.0, 0.95, 0.88) * 3.0, frame);
    }
    stone
}

fn room() -> Shape {
    let mut s = Shape::default();
    let stone = of(Stuff::Stone, LinearRgba::WHITE);
    let steel = of(Stuff::Steel, rgb(0.16, 0.17, 0.18));
    let black = of(Stuff::Steel, rgb(0.09, 0.09, 0.10));
    let wall = |s: &mut Shape, a: Vec3, b: Vec3, color| s.quad([a, Vec3::new(b.x, a.y, b.z), b, Vec3::new(a.x, b.y, a.z)], color);
    let v = Vec3::new;
    // The wall with the window: below, above and beside it.
    wall(&mut s, v(-9.0, 0.0, -9.0), v(9.0, 0.55, -9.0), stone);
    wall(&mut s, v(-9.0, 4.25, -9.0), v(9.0, 5.2, -9.0), stone);
    for side in [-1.0, 1.0] {
        wall(&mut s, v(side * 9.0, 0.55, -9.0), v(side * 7.6, 4.25, -9.0), stone);
        wall(&mut s, v(side * 7.6, 0.55, -9.0), v(side * 7.6, 4.25, -9.4), stone);
        wall(&mut s, v(side * 9.0, 0.0, -9.0), v(side * 9.0, 5.2, 12.0), stone);
    }
    wall(&mut s, v(-7.6, 0.55, -9.4), v(7.6, 4.25, -9.4), of(Stuff::Sea, LinearRgba::BLACK));
    wall(&mut s, v(-9.0, 0.0, 12.0), v(9.0, 5.2, 12.0), stone);
    let bar = |s: &mut Shape, at: Vec3, size: Vec3, color| s.cuboid(Transform::from_translation(at), size, color);
    for i in 0..=6 {
        bar(&mut s, v(-7.6 + i as f32 * 15.2 / 6.0, 2.4, -9.3), v(0.075, 3.7, 0.12), black);
    }
    for y in [0.58, 3.25, 4.22] {
        bar(&mut s, v(0.0, y, -9.3), v(15.2, 0.06, 0.10), black);
    }
    // A bench under it, all the way along.
    bar(&mut s, v(0.0, 0.52, -8.75), v(15.4, 0.07, 0.55), of(Stuff::Plain, rgb(0.42, 0.30, 0.19)));

    // The roof: planks on steel.
    s.quad([v(-9.0, 5.2, -9.4), v(9.0, 5.2, -9.4), v(9.0, 5.2, 12.0), v(-9.0, 5.2, 12.0)], of(Stuff::Wood, LinearRgba::WHITE));
    for i in 0..6 {
        let z = -8.0 + i as f32 * 3.6;
        bar(&mut s, v(0.0, 5.12, z), v(18.0, 0.05, 0.22), steel);
        bar(&mut s, v(0.0, 4.98, z), v(18.0, 0.26, 0.05), steel);
        bar(&mut s, v(0.0, 4.86, z), v(18.0, 0.04, 0.22), steel);
        for side in [-1.0, 1.0] {
            bar(&mut s, v(side * 8.86, 2.5, z), v(0.24, 5.0, 0.18), steel);
        }
    }
    for (i, wide) in LAMPS.into_iter().enumerate() {
        let x = i as f32 * 4.2 - 4.2;
        bar(&mut s, v(x, 4.84, 1.25), v(wide * 2.0, 0.03, 13.5), of(Stuff::Lamp, LinearRgba::rgb(i as f32 / 8.0, 0.0, 0.0)));
        bar(&mut s, v(x, 4.90, 1.25), v(wide * 2.0 + 0.10, 0.09, 13.6), black);
    }
    // The wall of light on the right.
    s.quad([v(8.7, 0.7, -3.2), v(8.7, 0.7, 5.0), v(8.7, 4.0, 5.0), v(8.7, 4.0, -3.2)], of(Stuff::Panel, LinearRgba::WHITE));
    bar(&mut s, v(8.78, 2.35, 0.9), v(0.10, 3.5, 8.4), black);

    // Things that belong to people who work on cars.
    let plain = |r, g, b| of(Stuff::Plain, rgb(r, g, b));
    let tyre = plain(0.055, 0.055, 0.06);
    for (x, z, count) in [(-7.6, -7.4, 4), (-6.8, -7.7, 3), (6.9, -7.6, 4)] {
        for i in 0..count {
            let y = 0.13 + i as f32 * 0.265;
            let at = v(x + (i as f32 * 2.3).sin() * 0.02, y, z);
            s.lathe(at - Vec3::Y * 0.125, at + Vec3::Y * 0.125, &[(0.0, 0.20), (0.02, 0.30), (0.15, 0.355), (0.85, 0.355), (0.98, 0.30), (1.0, 0.20)], 28, |_| tyre);
        }
    }
    // A chest of drawers on wheels, and a jack.
    let red = plain(0.62, 0.10, 0.07);
    bar(&mut s, v(5.6, 0.60, -7.9), v(1.0, 0.86, 0.50), red);
    for i in 0..5 {
        bar(&mut s, v(5.6, 0.27 + i as f32 * 0.165, -7.64), v(0.92, 0.012, 0.02), plain(0.20, 0.03, 0.03));
        bar(&mut s, v(5.6, 0.33 + i as f32 * 0.165, -7.63), v(0.50, 0.02, 0.03), plain(0.75, 0.75, 0.76));
    }
    bar(&mut s, v(5.6, 1.05, -7.9), v(1.04, 0.04, 0.54), plain(0.10, 0.10, 0.11));
    // Shelves on the left wall with tins of paint in the colours of the game.
    for (k, y) in [1.05f32, 1.75, 2.45].into_iter().enumerate() {
        bar(&mut s, v(-8.70, y, -3.4), v(0.42, 0.045, 4.4), plain(0.45, 0.33, 0.21));
        for i in 0..14 {
            let z = -5.4 + i as f32 * 0.30 + (i as f32 * 1.7 + k as f32).sin() * 0.05;
            if (i * 7 + k * 5) % 6 == 0 {
                continue;
            }
            let (_, color, _) = crate::livery::COLORS[(i * 3 + k * 7) % crate::livery::COLORS.len()];
            let foot = v(-8.70, y + 0.02, z);
            s.lathe(foot, foot + Vec3::Y * 0.22, &[(0.0, 0.0), (0.0, 0.085), (0.18, 0.088), (0.19, 0.088), (0.80, 0.088), (0.81, 0.088), (0.98, 0.088), (1.0, 0.08), (1.0, 0.0)], 14, |ring| {
                if (3..6).contains(&ring) { of(Stuff::Plain, color) } else { plain(0.62, 0.62, 0.63) }
            });
        }
    }
    s
}

fn open(
    mut commands: Commands,
    mut hall: ResMut<Hall>,
    mut images: ResMut<Assets<Image>>,
    mut desk: ResMut<Desk>,
    garage: Res<Garage>,
    eyes: Query<(Entity, &Eye)>,
) {
    let hall = &mut *hall;
    if hall.around.is_none() {
        let light = hall.light.get_mut().unwrap();
        if let Some((diffuse, shiny)) = if cfg!(target_arch = "wasm32") { light.try_recv().ok() } else { light.recv().ok() } {
            hall.around = Some((images.add(diffuse.0), images.add(shiny.0)));
        } else if cfg!(target_arch = "wasm32") {
            return;
        }
    }
    *desk = Desk::default();
    commands.insert_resource(Scene {
        since: 0.0,
        bright: 1.0,
        car: None,
        livery: garage.look(garage.car),
        fresh: 99.0,
        turn: PI - 0.95,
        lift: 0.0,
        near: 1.0,
        rest: 0.0,
        spin: 0.0,
        eye: Vec3::new(0.0, 0.7, 11.0),
        target: Vec3::Y * 0.4,
        fov: 27.0,
        sink: Vec2::ZERO,
    });
    let layer = RenderLayers::layer(LAYER);
    let curve = ColorGradingSection { gamma: 0.90, contrast: 1.02, ..default() };
    for (mesh, look) in [(&hall.room, 0), (&hall.below, 1), (&hall.floor, 2)] {
        commands.spawn((Inside, Mesh3d(mesh.clone()), MeshMaterial3d(hall.looks[look].clone()), layer.clone(), NotShadowCaster));
    }
    // The big one from the left, a cool one from behind that draws the line of the roof, and a low one that looks into
    // the nose and under the arches.
    let from = |at: Vec3| Transform::from_translation(at).looking_at(Vec3::Y * 0.3, Vec3::Y);
    let lamp = SpotLight { intensity: 0.0, range: 30.0, radius: 0.0, inner_angle: 0.25, outer_angle: 0.62, shadow_maps_enabled: true, color: Color::srgb(1.0, 0.95, 0.89), ..default() };
    commands.spawn((Inside, Spot(2.3e6), lamp, from(Vec3::new(-4.2, 4.7, 5.2)), layer.clone()));
    commands.spawn((Inside, Spot(1.5e6), SpotLight { shadow_maps_enabled: false, color: Color::srgb(0.70, 0.83, 1.0), ..lamp }, from(Vec3::new(4.6, 3.4, -6.4)), layer.clone()));
    commands.spawn((Inside, Spot(0.42e6), SpotLight { shadow_maps_enabled: false, color: Color::srgb(1.0, 0.90, 0.78), ..lamp }, from(Vec3::new(2.6, 0.95, 7.0)), layer.clone()));
    for (eye, _) in eyes.iter().filter(|(_, e)| e.0 == 0) {
        commands.entity(eye).insert((
            layer.clone(),
            AmbientLight { brightness: 0.0, ..default() },
            ColorGrading {
                global: ColorGradingGlobal { exposure: 0.35, post_saturation: 1.12, ..default() },
                shadows: curve,
                midtones: curve,
                highlights: curve,
            },
        ));
    }
}

fn close(mut commands: Commands, now: Option<Res<Now>>, inside: Query<Entity, With<Inside>>, eyes: Query<(Entity, &Eye)>) {
    commands.remove_resource::<Scene>();
    for e in &inside {
        commands.entity(e).despawn();
    }
    for (eye, _) in eyes.iter().filter(|(_, e)| e.0 == 0) {
        commands.entity(eye).insert(RenderLayers::layer(0).with(1).with(crate::screens::LAYER)).remove::<AmbientLight>();
        if let Some(now) = &now {
            commands.entity(eye).insert(now.eyes());
        }
    }
}

/// Puts the car you chose on the table. Another one comes while the light is low, new paint runs over it from the nose.
fn dress(
    mut commands: Commands,
    time: Res<Time>,
    (garage, desk): (Res<Garage>, Res<Desk>),
    mut scene: ResMut<Scene>,
    shown: Query<Entity, With<Shown>>,
    mut stances: Query<&mut Stance, With<Shown>>,
    (mut kit, mut meshes, mut coated): (ResMut<Kit>, ResMut<Assets<Mesh>>, ResMut<Assets<Coated>>),
) {
    let dt = time.delta_secs().min(0.05);
    let livery = desk.livery(&garage);
    let want = (garage.car, livery.wheels);
    scene.since += dt;
    let swap = scene.car != Some(want);
    let other = scene.car.is_none_or(|c| c.0 != want.0);
    if swap && other && scene.car.is_some() {
        scene.bright = (scene.bright - dt / 0.16).max(0.0);
    } else {
        scene.bright = (scene.bright + dt / 0.45).min(1.0);
    }
    if swap && (!other || scene.car.is_none() || scene.bright == 0.0) {
        for e in &shown {
            commands.entity(e).despawn();
        }
        for floor in [None, Some(0.0)] {
            let root = commands.spawn((Inside, Shown, Transform::default(), Visibility::default())).id();
            let mut stance = Stance::new(garage.car, livery, None);
            (stance.garage, stance.floor, stance.wear) = (true, floor, Wear::default());
            assemble(&mut commands, root, stance, 10 + floor.is_some() as usize, LAYER, (&mut kit, &mut meshes, &mut coated), |_| {});
        }
        if other {
            scene.sink = Vec2::new(0.085, 0.0);
        } else {
            scene.sink.y -= 0.35;
        }
        scene.car = Some(want);
        scene.livery = livery;
        scene.fresh = 99.0;
        return;
    }
    if scene.car.is_some_and(|c| c.0 == garage.car) && scene.livery != livery {
        for mut stance in &mut stances {
            stance.before = scene.livery;
            stance.livery = livery;
        }
        scene.livery = livery;
        scene.fresh = -2.7;
    }
    if scene.fresh < 90.0 {
        scene.fresh += dt * 7.5;
        if scene.fresh > 2.8 {
            scene.fresh = 99.0;
        }
    }
    // It comes down on its springs and settles.
    let pull = -scene.sink.x * 210.0 - scene.sink.y * 11.0;
    scene.sink.y += pull * dt;
    scene.sink.x += scene.sink.y * dt;
}

fn turn(
    time: Res<Time>,
    desk: Res<Desk>,
    mut scene: ResMut<Scene>,
    (buttons, motion, scroll): (Res<ButtonInput<MouseButton>>, Res<AccumulatedMouseMotion>, Res<AccumulatedMouseScroll>),
    pads: Query<&Gamepad>,
    hall: Res<Hall>,
    mut walls: ResMut<Assets<Walls>>,
    mut shown: Query<(&mut Transform, &mut Stance), With<Shown>>,
    mut spots: Query<(&Spot, &mut SpotLight)>,
) {
    let dt = time.delta_secs().min(0.05);
    let scene = &mut *scene;
    let mut by = Vec2::ZERO;
    if buttons.any_pressed([MouseButton::Left, MouseButton::Right]) {
        by += motion.delta * Vec2::new(0.0055, 0.0030);
    }
    for pad in &pads {
        by += pad.right_stick() * Vec2::new(2.2, 1.2) * dt;
    }
    if by.length() > 0.0005 {
        scene.rest = 5.0;
        scene.spin = 0.0;
    }
    scene.turn += by.x;
    scene.lift = (scene.lift + by.y).clamp(-0.32, 1.6);
    scene.near = (scene.near * (1.0 - scroll.delta.y * 0.07)).clamp(0.55, 1.15);
    scene.rest -= dt;
    let side = match desk.row() {
        Some(Row::Wheels | Row::Rim) => Some(-FRAC_PI_2 - 0.42),
        Some(Row::Number | Row::Plate) => Some(-FRAC_PI_2 - 0.10),
        Some(Row::Lamps) => Some(PI + 0.52),
        _ => None,
    };
    if scene.rest <= 0.0 {
        scene.lift *= (-dt * 1.2).exp();
        match side {
            Some(want) => {
                let way = (want - scene.turn + PI).rem_euclid(TAU) - PI;
                scene.spin += (way * 3.2 - scene.spin) * (1.0 - (-dt * 6.0).exp());
            }
            None => scene.spin += (0.22 - scene.spin) * (1.0 - (-dt * 1.6).exp()),
        }
        scene.turn += scene.spin * dt;
    }
    let lit = (scene.since / 1.9).min(1.0);
    let bright = scene.bright * scene.bright * (3.0 - 2.0 * scene.bright);
    let form = form(scene.car.map_or(0, |c| c.0));
    for (i, handle) in hall.looks.iter().enumerate() {
        if let Some(mut walls) = walls.get_mut(handle) {
            walls.room = Room {
                light: Vec4::new(lit, 0.10 + 0.90 * bright, (i == 1) as i32 as f32, 0.0),
                car: Vec4::new(scene.turn.sin(), scene.turn.cos(), 0.84, (form.tail() - form.nose()) / 2.0 - 0.1),
            };
        }
    }
    for (mut place, mut stance) in &mut shown {
        let up = if stance.floor.is_some() { -1.0 } else { 1.0 };
        *place = Transform::from_xyz(0.0, HIGH * up, 0.0).with_rotation(Quat::from_rotation_y(scene.turn)).with_scale(Vec3::new(1.0, up, 1.0));
        stance.fresh = scene.fresh;
        stance.lean = Vec3::new(0.0, 0.0, scene.sink.x);
        stance.steer += (if side.is_some() { 0.30 } else { 0.16 } - stance.steer) * (1.0 - (-dt * 4.0).exp());
        stance.drops = [-HUB; 4];
        // The wings open once the light is on.
        stance.spread += (smoothstep(0.9, 1.0, bright * lit) - stance.spread) * (1.0 - (-dt * 2.6).exp());
        stance.head = if desk.row() == Some(Row::Lamps) { 5.5 } else { 2.2 } * smoothstep(0.75, 1.0, lit);
    }
    for (spot, mut light) in &mut spots {
        light.intensity = spot.0 * smoothstep(0.35, 0.8, lit) * (0.05 + 0.95 * bright);
    }
}

fn look(
    time: Res<Time>,
    desk: Res<Desk>,
    hall: Res<Hall>,
    mut commands: Commands,
    mut scene: ResMut<Scene>,
    mut eyes: Query<(Entity, &Eye, &mut Transform, &mut Projection, Option<&mut ChromaticAberration>)>,
) {
    let dt = time.delta_secs().min(0.05);
    let (eye, target, fov) = match desk.row() {
        Some(Row::Wheels | Row::Rim) => (Vec3::new(0.65, 0.75, 5.6), Vec3::new(0.95, 0.36, 0.6), 24.0),
        Some(Row::Number | Row::Plate) => (Vec3::new(0.0, 1.9, 7.6), Vec3::new(0.0, 0.62, 0.0), 26.0),
        Some(Row::Lamps) => (Vec3::new(0.45, 0.95, 8.0), Vec3::new(0.45, 0.42, 1.0), 25.0),
        _ => (Vec3::new(0.0, 1.25, 9.0), Vec3::new(0.0, 0.50, 0.0), 27.0),
    };
    let high = Vec3::Y * scene.lift * 3.0;
    let eye = target + (eye + high - target).normalize() * (eye - target).length() * scene.near;
    let ease = 1.0 - (-dt * 2.6).exp();
    let (from, at, was) = (scene.eye, scene.target, scene.fov);
    scene.eye = from.lerp(eye, ease);
    scene.target = at.lerp(target, ease);
    scene.fov = was + (fov - was) * ease;
    let lit = (scene.since / 1.9).min(1.0);
    for (entity, _, mut transform, mut projection, split) in eyes.iter_mut().filter(|e| e.1.0 == 0) {
        if let Projection::Perspective(p) = &mut *projection {
            p.fov = scene.fov.to_radians();
            *transform = aim(scene.eye, scene.target, scene.fov, Vec2::new(0.27, -0.02), p.aspect_ratio).0;
        }
        if let Some(mut split) = split {
            split.intensity = 0.0;
        }
        if let Some((diffuse, shiny)) = &hall.around {
            let bright = (0.06 + 0.94 * smoothstep(0.1, 0.8, lit)) * (0.08 + 0.92 * scene.bright);
            commands.entity(entity).insert(EnvironmentMapLight { diffuse_map: diffuse.clone(), specular_map: shiny.clone(), intensity: EXPOSURE * bright, ..default() });
        }
    }
}
