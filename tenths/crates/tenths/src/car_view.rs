//! The cars and the ghosts on the screen: what they are put together from, and how the parts move.

use std::collections::HashMap;
use std::sync::Mutex;
use std::sync::mpsc::{Receiver, channel};

use bevy::asset::uuid_handle;
use bevy::camera::visibility::RenderLayers;
use bevy::light::NotShadowCaster;
use bevy::pbr::{ExtendedMaterial, MaterialExtension};
use bevy::prelude::*;
use bevy::render::render_resource::{AsBindGroup, ShaderType};
use bevy::shader::ShaderRef;
use tenths_sim::car::{GRAVITY, HZ, RIDE, WHEEL_R, WHEELS};
use tenths_sim::track::Track;

use crate::boost::{self, Glow};
use crate::cabin::{Only, Shell};
use crate::car_model::{self, Clay, bones, skin, wheel};
use crate::debris::{self, Path};
use crate::driver::{Driver, Feel, Limb};
use crate::game::{Drive, Seat, Seen};
use crate::garage::{CARS, Garage};
use crate::ghosts::{GHOSTS, Look};
use crate::library::Library;
use crate::livery::{LAMPS, Livery, NEW, Paint};
use crate::motor::{Motor, gears};
use crate::noise::smoothstep;
use crate::parcel::Drawn;
use crate::replay::Reel;
use crate::shape::{Shape, rgb};
use crate::shot::Shot;
use crate::sky::{MOODS, add_shader};
use crate::sprung;
use crate::wear::{Ageing, Lost, Met, Wear};
use crate::world::{Now, SEATS};

const GHOST_SHADER: Handle<Shader> = uuid_handle!("2d6f2f4a-7b8e-4c58-8a5e-b1b9f0a1c9d3");

const CAR_SHADER: Handle<Shader> = uuid_handle!("5f1f0c0e-0c5b-4f0b-8f55-6d1b0a7f3c42");

/// Everything a car is made of. `car_model::Stuff` says which part is what.
pub type Coated = ExtendedMaterial<StandardMaterial, Coat>;

#[derive(Asset, AsBindGroup, TypePath, Debug, Clone)]
pub struct Coat {
    #[uniform(100)]
    state: State,
    /// Panel gaps, vents and windows of this design.
    #[texture(101)]
    #[sampler(102)]
    detail: Handle<Image>,
    #[texture(103)]
    digits: Handle<Image>,
}

/// As `Car` in `car.wesl`.
#[derive(ShaderType, Clone, Copy, Debug, Default)]
struct State {
    to_car: Mat4,
    drive: Vec4,
    dust: Vec4,
    cover: Vec4,
    lights: Vec4,
    beam: Vec4,
    more: Vec4,
    panes: Vec4,
    hurt: Vec4,
    knocks: [Vec4; 8],
    others: [Vec4; 9],
    paint: Paint,
    was: Paint,
}

impl MaterialExtension for Coat {
    fn vertex_shader() -> ShaderRef {
        CAR_SHADER.into()
    }

    fn fragment_shader() -> ShaderRef {
        CAR_SHADER.into()
    }
}

/// All cars and their parts are in their places for this frame.
#[derive(SystemSet, Clone, PartialEq, Eq, Hash, Debug)]
pub struct Posed;

pub struct CarViewPlugin;

impl Plugin for CarViewPlugin {
    fn build(&self, app: &mut App) {
        const LIVERY: &str = include_str!("livery.wesl.txt");
        add_shader(app, &GHOST_SHADER, &include_str!("ghost.wesl").replace("//#livery", LIVERY), "tenths/ghost.wesl");
        add_shader(app, &CAR_SHADER, &include_str!("car.wesl").replace("//#livery", LIVERY), "tenths/car.wesl");
        app.add_plugins((MaterialPlugin::<Hologram>::default(), MaterialPlugin::<Coated>::default()))
            .add_systems(Startup, spawn)
            .add_systems(Update, ((unpack, build, choose_skin, wear_down, come_off, place_car, pose).chain().in_set(Posed), tint_ghosts.after(build)));
    }
}

#[derive(Asset, AsBindGroup, TypePath, Debug, Clone)]
struct Hologram {
    #[uniform(0)]
    color: LinearRgba,
    /// Which `Look` in x, and how much of the pattern shows in y.
    #[uniform(1)]
    look: Vec4,
    #[uniform(2)]
    paint: Paint,
    /// Your head lamps, as in `others` of a car.
    #[uniform(3)]
    lamps: [Vec4; 3],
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

/// A part of a car that moves on its own.
#[derive(Component, Clone, Copy, PartialEq)]
enum Part {
    /// Leans out of corners, dips under braking, sinks when it lands and jolts when it hits a wall. Only for the eye:
    /// the sim's car stays level on its springs.
    Body,
    Front,
    Rear,
    Wing,
    /// -1 on the left.
    Mirror(f32),
    /// The same for a wing that swings out.
    Fin(f32),
    Limb(Limb),
    /// What is under the front and the rear bumper.
    Bones(usize),
    /// Stands with the wheel: steers and moves up and down.
    Mount(usize),
    /// Turns with the wheel.
    Turning(usize),
}

impl Part {
    /// Its number in `Wear::lost`.
    fn piece(self) -> Option<usize> {
        match self {
            Part::Front => Some(0),
            Part::Rear => Some(1),
            Part::Wing => Some(2),
            Part::Mirror(side) => Some(if side < 0.0 { 3 } else { 4 }),
            _ => None,
        }
    }
}

/// How a car stands right now. What moves it, a race or the garage, only has to fill this in.
#[derive(Component, Default)]
pub struct Stance {
    /// The number of the car, for `Of`.
    pub no: usize,
    pub design: usize,
    pub livery: Livery,
    pub tint: Option<LinearRgba>,
    /// What it wore before, and how far back the new paint has come.
    pub before: Livery,
    pub fresh: f32,
    pub garage: bool,
    /// How high the floor is that shows this car upside down.
    pub floor: Option<f32>,
    pub steer: f32,
    /// Roll, pitch and height of the body.
    pub lean: Vec3,
    speed: Vec3,
    /// How far each wheel hangs below its mount, and how far it has turned.
    pub drops: [f32; 4],
    pub turned: [f32; 4],
    /// How fast the rim of each wheel goes, in metres per second.
    rims: [f32; 4],
    /// Metres driven, and for each frame.
    metres: f32,
    rush: f32,
    /// How far the spokes are gone in front and at the back.
    blurred: [f32; 2],
    /// How bright the lamps are.
    pub head: f32,
    pub brake: bool,
    /// How hot the brakes are, 0 to 1.
    pub heat: f32,
    /// How much light comes up from a boost pad.
    flash: f32,
    /// How hot the pipes are, and how strong the fire burns.
    pipes: f32,
    fire: f32,
    /// How often the gearbox had changed up, and if the foot was on the gas.
    shifts: u32,
    gas: bool,
    pub wear: Wear,
    /// How far the wings are out, for the car that has them.
    pub spread: f32,
    last_vel: Vec3,
    pub driver: Driver,
    /// Seconds since the finish.
    pub done: Option<f32>,
    /// The place on the track it was at last.
    node: usize,
    /// Where the lost parts fly and lie.
    paths: [Option<(Lost, Path)>; 5],
    tick: f32,
    seconds: f32,
    /// Runs on while the car waits on the line.
    clock: f32,
}

impl Stance {
    pub fn new(design: usize, livery: Livery, tint: Option<LinearRgba>) -> Stance {
        Stance { design, livery, tint, before: livery, wear: Wear::new(), fresh: 99.0, ..default() }
    }

    /// Where parts that came off scrape along the ground right now.
    pub fn scrapes(&self) -> impl Iterator<Item = Vec3> {
        let tick = self.tick;
        self.paths.iter().flatten().filter_map(move |(_, path)| path.scrapes(tick))
    }

    /// How the body stands on its springs.
    pub fn body(&self) -> Transform {
        let lean = self.lean;
        // More up on one side than down on the other, or the tyres would come through the body.
        let up = lean.z + 0.6 * (lean.x.abs() * 0.82 + lean.y.abs() * 1.3);
        // In a loop the springs are at their end.
        let up = self.drops.iter().fold(up, |up, drop| up.max(-drop - 0.045));
        Transform::from_xyz(0.0, up, 0.0).with_rotation(Quat::from_rotation_z(lean.x) * Quat::from_rotation_x(-lean.y))
    }
}

/// The materials of one car: what you cannot look through, and what you can.
#[derive(Component)]
struct Coats([Handle<Coated>; 2]);

#[derive(Component)]
struct Flames {
    flame: Handle<Glow>,
}

/// Behind an exhaust, or the shine of both on the road.
#[derive(Component)]
enum Flame {
    Fire,
    Shine,
}

/// What the eye sees of the spokes: the bars themselves, or a disc of grey when they turn too fast. In front (0) or at
/// the back (1).
#[derive(Component)]
enum Spokes {
    Bars(usize),
    Blur(usize),
}

/// The dark under the car, where no light from the sky gets.
#[derive(Component)]
struct Underside;

/// A car of light that drives a run from before.
#[derive(Component)]
pub struct Phantom {
    pub slot: usize,
    pub color: LinearRgba,
    pub look: Look,
    /// 0 is not there.
    pub alpha: f32,
    pub steer: f32,
    skin: Handle<Hologram>,
}

#[derive(Component)]
struct GhostWheel(usize);

/// The meshes of one design.
struct Parts {
    body: Handle<Mesh>,
    glass: Handle<Mesh>,
    loose: Vec<(Part, Vec3, Handle<Mesh>)>,
    limbs: Vec<(Limb, Handle<Mesh>)>,
    bones: [Handle<Mesh>; 2],
    /// A simple one for cars made of light.
    shell: Handle<Mesh>,
}

/// What cars are made of.
#[derive(Resource)]
pub struct Kit {
    cars: Vec<Parts>,
    /// The car that stands upside down in the floor of the garage.
    turned: HashMap<usize, Parts>,
    /// By design, by style, and if it is for the floor: what turns, the caliper, the spokes and their blur.
    wheels: HashMap<(usize, usize, bool), [Handle<Mesh>; 4]>,
    maps: Vec<Handle<Image>>,
    digits: Handle<Image>,
    baked: Mutex<Receiver<(usize, Drawn)>>,
    fire: Handle<Mesh>,
    pool: Handle<Mesh>,
    dark: Handle<Mesh>,
    shade: Handle<StandardMaterial>,
}

/// The paint of each player, as in `party::PLAYERS`.
pub const PAINT: [LinearRgba; SEATS] = [
    LinearRgba::rgb(0.52, 0.014, 0.010),
    LinearRgba::rgb(0.010, 0.105, 0.62),
    LinearRgba::rgb(0.78, 0.36, 0.008),
    LinearRgba::rgb(0.27, 0.020, 0.50),
];

/// Where a loose part hangs: it turns around this place.
pub const HINGES: [[Vec3; 3]; CARS] = [
    [Vec3::new(0.80, 0.05, -1.75), Vec3::new(0.80, 0.10, 1.76), Vec3::new(0.0, 0.32, 1.80)],
    [Vec3::new(0.0, -0.10, -1.60), Vec3::ZERO, Vec3::new(0.0, 0.10, 1.90)],
    [Vec3::new(0.82, 0.05, -1.75), Vec3::new(0.82, 0.10, 1.74), Vec3::new(0.0, 0.72, 1.50)],
    [Vec3::new(0.80, 0.02, -1.78), Vec3::new(0.80, 0.05, 1.76), Vec3::new(0.0, 0.32, 1.90)],
    [Vec3::new(0.0, -0.10, -1.40), Vec3::ZERO, Vec3::new(0.0, 0.08, 1.66)],
    [Vec3::new(0.82, 0.05, -1.78), Vec3::new(0.82, 0.08, 1.78), Vec3::new(0.0, 0.44, 1.98)],
    [Vec3::new(0.82, 0.05, -1.74), Vec3::new(0.82, 0.10, 1.73), Vec3::new(0.0, 0.40, 1.62)],
    [Vec3::new(0.80, 0.02, -1.80), Vec3::new(0.74, 0.05, 1.80), Vec3::new(0.0, 0.20, 2.10)],
];

fn parts(design: usize, meshes: &mut Assets<Mesh>, turned: bool) -> Parts {
    let model = car_model::car(design);
    let [front, rear, wing] = HINGES[design];
    let mut loose = Vec::new();
    let mirror = model.mirror.fire();
    let fin = model.fin.fire();
    for (part, at, shape) in [
        (Part::Front, front, model.front.fire()),
        (Part::Rear, rear, model.rear.fire()),
        (Part::Wing, wing, model.wing.fire()),
        (Part::Mirror(-1.0), Vec3::ZERO, mirror.mirrored()),
        (Part::Mirror(1.0), Vec3::ZERO, mirror),
        (Part::Fin(-1.0), Vec3::ZERO, fin.mirrored()),
        (Part::Fin(1.0), Vec3::ZERO, fin),
    ] {
        if shape.count() > 0 {
            loose.push((part, at, meshes.add(shape.car_mesh(turned))));
        }
    }
    let mut add = |clay: Clay| meshes.add(clay.fire().car_mesh(turned));
    Parts {
        body: add(model.body),
        glass: add(model.glass),
        limbs: car_model::driver::limbs(design).into_iter().map(|(limb, clay)| (limb, add(clay))).collect(),
        bones: [bones::front(design), bones::rear(design)].map(&mut add),
        loose,
        shell: meshes.add(car_model::shell(design).car_mesh(false)),
    }
}

impl Kit {
    fn wheel(&mut self, key: (usize, usize, bool), meshes: &mut Assets<Mesh>) -> [Handle<Mesh>; 4] {
        self.wheels
            .entry(key)
            .or_insert_with(|| {
                let w = wheel::wheel(key.0, key.1);
                [w.turns, w.caliper, w.spokes, w.veil].map(|c| {
                    let mut shape = c.fire();
                    // Tells the shader that this is a wheel, and how wide its tyre is.
                    shape.dip(Vec2::new(0.30 + wheel::WIDE[key.0], 0.0));
                    meshes.add(shape.car_mesh(key.2))
                })
            })
            .clone()
    }
}

fn spawn(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut images: ResMut<Assets<Image>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut holograms: ResMut<Assets<Hologram>>,
) {
    let cars = (0..CARS).map(|design| parts(design, &mut meshes, false)).collect();
    let (send, baked) = channel();
    crate::threads::errands(0, |design| (design, Drawn(skin::bake(design))), (0..CARS).collect(), move |made| {
        // Nobody listens any more once the game closes.
        let _ = send.send(made);
    });
    let maps = (0..CARS).map(|_| images.reserve_handle()).collect();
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


    for slot in 0..GHOSTS {
        let skin = holograms.add(Hologram { color: LinearRgba::WHITE, look: Vec4::ZERO, paint: Paint::default(), lamps: default() });
        commands.spawn((Phantom { slot, color: LinearRgba::WHITE, look: Look::Light, alpha: 0.0, steer: 0.0, skin }, Transform::default(), Visibility::Hidden));
    }
    commands.insert_resource(Kit {
        cars,
        turned: HashMap::new(),
        wheels: HashMap::new(),
        maps,
        digits: images.add(skin::digits()),
        baked: Mutex::new(baked),
        fire,
        pool,
        dark,
        shade,
    });
}

fn unpack(mut kit: ResMut<Kit>, mut images: ResMut<Assets<Image>>, shot: Option<Res<Shot>>, mut left: Local<Option<usize>>) {
    let left = left.get_or_insert(CARS);
    while *left > 0 {
        let baked = kit.baked.get_mut().unwrap();
        // Pictures wait for it, a game does not.
        let next = if shot.as_ref().is_some_and(|s| s.waits()) { baked.recv().ok() } else { baked.try_recv().ok() };
        let Some((design, image)) = next else { return };
        *left -= 1;
        if let Err(e) = images.insert(&kit.maps[design], image.0) {
            warn!("no map for the skin of a car: {e}");
        }
    }
}

/// The shape of a car as a hologram. `mark` gets 0 to 3 for the wheels and 4 for the rest.
fn light_car<M: Bundle>(
    p: &mut ChildSpawnerCommands,
    shell: &Handle<Mesh>,
    wheel: &Handle<Mesh>,
    look: &Handle<Hologram>,
    mark: impl Fn(usize) -> M,
) {
    p.spawn((mark(4), Mesh3d(shell.clone()), MeshMaterial3d(look.clone()), NotShadowCaster));
    for (i, mount) in WHEELS.iter().enumerate() {
        p.spawn((
            mark(i),
            Mesh3d(wheel.clone()),
            MeshMaterial3d(look.clone()),
            Transform::from_translation(mount.as_vec3() + Vec3::Y * (WHEEL_R - RIDE) as f32),
            NotShadowCaster,
        ));
    }
}

/// Puts a whole car together under `root`, for one layer of views. `more` hangs other things on the body.
pub fn assemble(
    commands: &mut Commands,
    root: Entity,
    mut stance: Stance,
    no: usize,
    layer: usize,
    (kit, meshes, coated): (&mut Kit, &mut Assets<Mesh>, &mut Assets<Coated>),
    more: impl FnOnce(&mut ChildSpawnerCommands),
) {
    let (design, livery, turned) = (stance.design, stance.livery, stance.floor.is_some());
    if turned && !kit.turned.contains_key(&design) {
        kit.turned.insert(design, parts(design, meshes, true));
    }
    let [turns, caliper, spokes, veil] = kit.wheel((design, livery.wheels as usize, turned), meshes);
    let set = if turned { &kit.turned[&design] } else { &kit.cars[design] };
    let extension = Coat { state: State::default(), detail: kit.maps[design].clone(), digits: kit.digits.clone() };
    let base = StandardMaterial { clearcoat: 1.0, clearcoat_perceptual_roughness: 0.05, cull_mode: None, double_sided: true, ..default() };
    let clear = StandardMaterial { alpha_mode: AlphaMode::Premultiplied, depth_bias: 20.0, ..default() };
    let coats = [base, clear].map(|base| coated.add(Coated { base, extension: extension.clone() }));
    let part = |mesh: &Handle<Mesh>, coat: usize| (Of(no), Skin::Solid, Mesh3d(mesh.clone()), MeshMaterial3d(coats[coat].clone()), RenderLayers::layer(layer));
    let empty = || (Of(no), Transform::default(), Visibility::default());
    commands.entity(root).with_children(|p| {
        p.spawn((empty(), Part::Body, Shell(no))).with_children(|p| {
            p.spawn(part(&set.body, 0));
            p.spawn((part(&set.glass, 1), NotShadowCaster, Only::Outside));
            for (kind, _, mesh) in &set.loose {
                p.spawn((part(mesh, 0), *kind));
            }
            for (limb, mesh) in &set.limbs {
                let mut one = p.spawn((part(mesh, 0), Part::Limb(*limb)));
                // The camera sits where they are.
                if matches!(limb, Limb::Head | Limb::Chest) {
                    one.insert(Only::Outside);
                }
            }
            for (i, mesh) in set.bones.iter().enumerate() {
                p.spawn((part(mesh, 0), Part::Bones(i), Visibility::Hidden));
            }
            more(p);
        });
        for index in 0..4 {
            p.spawn((empty(), Part::Mount(index))).with_children(|p| {
                // The wheel is made for the right side. On the left it is turned around.
                let side = Transform::from_rotation(Quat::from_rotation_y(if index % 2 == 0 { std::f32::consts::PI } else { 0.0 }));
                p.spawn((side, Visibility::default())).with_children(|p| {
                    p.spawn(part(&caliper, 0));
                    p.spawn((part(&veil, 1), Spokes::Blur(index / 2), NotShadowCaster));
                    p.spawn((empty(), Part::Turning(index))).with_children(|p| {
                        p.spawn(part(&turns, 0));
                        p.spawn((part(&spokes, 0), Spokes::Bars(index / 2)));
                    });
                });
            });
        }
    });
    stance.no = no;
    commands.entity(root).insert((stance, Coats(coats)));
}

/// Every car on the line gets a body, and one of light for the views that are too close to it.
fn build(
    mut commands: Commands,
    seats: Query<(Entity, &Seat), Added<Seat>>,
    mut kit: ResMut<Kit>,
    phantoms: Query<(Entity, &Phantom)>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut holograms: ResMut<Assets<Hologram>>,
    mut glows: ResMut<Assets<Glow>>,
    mut coated: ResMut<Assets<Coated>>,
) {
    for (entity, seat) in &seats {
        let no = seat.no;
        let tyre = kit.wheel((seat.car, seat.livery.wheels as usize, false), &mut meshes)[0].clone();
        let shell = kit.cars[seat.car].shell.clone();
        if no == 0 {
            for (ghost, phantom) in &phantoms {
                commands.entity(ghost).despawn_children().with_children(|p| light_car(p, &shell, &tyre, &phantom.skin, GhostWheel));
            }
        }
        let paint = seat.livery.paint(seat.car, seat.tint, false);
        let main = seat.tint.unwrap_or(crate::livery::COLORS[seat.livery.main as usize].1);
        let light = holograms.add(Hologram { color: (main * 2.2).with_alpha(0.7), look: Vec4::ZERO, paint, lamps: default() });
        let flame = glows.add(Glow::new(LinearRgba::NONE));
        let layer = RenderLayers::layer(no + 1);
        let glow = |mesh: &Handle<Mesh>, material: &Handle<Glow>| {
            (Of(no), Skin::Solid, Mesh3d(mesh.clone()), MeshMaterial3d(material.clone()), layer.clone(), NotShadowCaster)
        };
        commands.entity(entity).with_children(|p| {
            p.spawn((Of(no), Skin::Solid, Mesh3d(kit.dark.clone()), MeshMaterial3d(kit.shade.clone()), layer.clone(), Underside, NotShadowCaster));
            p.spawn((glow(&kit.pool, &flame), Flame::Shine, Transform::from_xyz(0.0, 0.05 - RIDE as f32, 3.1).with_scale(Vec3::new(1.5, 1.0, 2.2))));
            p.spawn((Transform::default(), Visibility::default())).with_children(|p| {
                light_car(p, &shell, &tyre, &light, |_| (Of(no), Skin::Light, RenderLayers::none()));
            });
        });
        let fire = kit.fire.clone();
        let stance = Stance::new(seat.car, seat.livery, seat.tint);
        assemble(&mut commands, entity, stance, no, no + 1, (&mut kit, &mut meshes, &mut coated), |p| {
            for side in [-1.0, 1.0] {
                p.spawn((glow(&fire, &flame), Flame::Fire, Transform::from_translation(car_model::EXHAUST[seat.car] * Vec3::new(side, 1.0, 1.0) - Vec3::Z * 0.05)));
            }
        });
        commands.entity(entity).insert(Flames { flame });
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
    for (of, skin, mut layers) in parts.iter_mut().filter(|p| p.0.0 < SEATS) {
        let light = matches!(skin, Skin::Light);
        *layers = (0..SEATS)
            .filter(|&view| near[of.0][view] == light)
            .fold(RenderLayers::none(), |layers, view| layers.with(view + 1));
    }
}

/// Dust, snow and scratches follow the car. In a replay they are those of that moment.
fn wear_down(
    time: Res<Time>,
    now: Res<Now>,
    library: Res<Library>,
    reel: Option<Res<Reel>>,
    mut seats: Query<(&Seat, &Seen, &mut Stance)>,
    shot: Option<Res<Shot>>,
    mut starts: Local<[u32; SEATS]>,
    mut film: Local<Option<(usize, Ageing)>>,
) {
    let Some(land) = library.current().map(|e| e.track.ground.land) else { return };
    if let Some(k) = shot.and_then(|s| s.wreck) {
        for (.., mut stance) in &mut seats {
            stance.wear = Wear::wrecked(k);
        }
        return;
    }
    if let Some(reel) = reel {
        let car = |i: usize| reel.film.car(i);
        let id = std::sync::Arc::as_ptr(&reel.trace) as usize;
        if film.as_ref().is_none_or(|f| f.0 != id) {
            *film = Some((id, Ageing::new(reel.film.last() + 1, car, land, now.wet)));
        }
        if let (Some((_, ageing)), Ok((.., mut stance))) = (film.as_ref(), seats.single_mut()) {
            stance.wear = ageing.at(reel.step() as usize, car, land, now.wet);
        }
        *starts = [0; SEATS];
        return;
    }
    *film = None;
    for (seat, seen, mut stance) in &mut seats {
        if starts[seat.no] != seat.starts {
            starts[seat.no] = seat.starts;
            stance.wear = Wear::new();
        }
        if seat.race.finished.is_none() {
            stance.wear.meet(&Met::of(&seat.race.car, time.delta_secs().min(0.1), 0.0, Vec3::ZERO), land, now.wet);
            for car in &seen.knocks {
                stance.wear.meet(&Met::of(car, 0.0, car.hit as f32, car.hit_at.as_vec3()), land, now.wet);
            }
        }
    }
}

/// What has come off gets its way through the air, once for each part.
fn come_off(library: Res<Library>, mut seats: Query<(&Seat, &mut Stance)>) {
    let Some(entry) = library.current() else { return };
    for (seat, mut stance) in &mut seats {
        for piece in 0..5 {
            let lost = stance.wear.lost[piece];
            if stance.paths[piece].as_ref().map(|p| p.0) != lost {
                stance.paths[piece] = lost.map(|lost| (lost, debris::path(&lost, piece, seat.car, &entry.track)));
            }
        }
    }
}

/// How far to the left the road goes ahead of the car, in radians.
fn bend(stance: &mut Stance, seen: &Seen, track: &Track) -> f32 {
    let far = |i: usize| track.nodes[i].pos.as_vec3().distance_squared(seen.pos);
    let last = track.nodes.len() - 1;
    let near = stance.node.saturating_sub(12)..=(stance.node + 12).min(last);
    let closest = |of: &mut dyn Iterator<Item = usize>| of.min_by(|&a, &b| far(a).total_cmp(&far(b))).unwrap_or(0);
    stance.node = closest(&mut near.into_iter());
    let wide = track.nodes[stance.node].half as f32 + 18.0;
    if far(stance.node) > wide * wide {
        stance.node = closest(&mut (0..=last));
    }
    let reach = 14.0 + seen.speed * 0.55;
    let ahead = (stance.node..last).find(|&i| far(i) > reach * reach).unwrap_or(last);
    let to = seen.rot.inverse() * (track.nodes[ahead].way().as_vec3() - seen.pos);
    if to.z < -4.0 { (-to.x).atan2(-to.z) } else { 0.0 }
}

fn place_car(
    (time, pace): (Res<Time>, Res<Time<Virtual>>),
    now: Res<Now>,
    (library, reel, drive, shot): (Res<Library>, Option<Res<Reel>>, Option<Res<Drive>>, Option<Res<Shot>>),
    mut glows: ResMut<Assets<Glow>>,
    mut seats: Query<(&Seat, &Seen, &Motor, &Flames, &mut Stance, &mut Transform), (Without<Flame>, Without<Underside>)>,
    mut unders: Query<(&Of, &mut Transform, &mut Visibility), (With<Underside>, Without<Flame>)>,
    mut flames: Query<(&Of, &Flame, &mut Transform, &mut Visibility)>,
) {
    let dt = time.delta_secs().max(1e-4);
    for (seat, seen, motor, burning, mut stance, mut root) in &mut seats {
        let stance = &mut *stance;
        let car = &seat.race.car;
        root.translation = seen.pos;
        root.rotation = seen.rot;

        let push = seen.rot.inverse() * ((seen.vel - stance.last_vel) / dt).clamp_length_max(60.0);
        stance.last_vel = seen.vel;
        let grounded = car.grounded() >= 3;
        let springs = sprung::springs(seat.car);
        let want = springs.lean(push, grounded);
        let [left, right] = library.current().map_or([false; 2], |e| sprung::kerbs(car, &e.track));
        let rolling = (seen.speed / 12.0).min(1.0);
        // The body hangs on soft springs, so it leans over, comes back and settles.
        let step = dt.min(0.02);
        let kerb = (right as i32 - left as i32) as f32 * rolling;
        stance.clock = (stance.clock + if pace.is_paused() { 0.0 } else { dt }) % 600.0;
        let gears = gears(seat.car);
        let shake = sprung::tremble(stance.metres, car.soft() as f32 * rolling, kerb) + springs.idle(stance.clock, motor.rpm / gears.limit, seen.speed);
        let pull = springs.pull(want, stance.lean, stance.speed) + shake;
        let from = seen.rot.inverse() * (seen.hit_at - seen.pos);
        let hard = (seen.hit * 0.10).min(1.5);
        let jolt = Vec3::new(-from.x.clamp(-1.0, 1.0) * hard, -from.z.clamp(-1.0, 1.0) * hard * 0.3, -(seen.landed * 0.13).min(1.3));
        // It nods when a gear goes in, as the motor lets go for a moment.
        let nod = if motor.shifts != stance.shifts && grounded { Vec3::Y * gears.clunk * 0.55 } else { Vec3::ZERO };
        stance.speed += pull * step + jolt + nod;
        stance.lean += stance.speed * step;

        let ahead = seen.vel.dot(seen.rot * Vec3::NEG_Z);
        let rest = GRAVITY / (4.0 * 62.0);
        // In a slide the front wheels point where the car goes.
        let want = -(car.steer as f32) * 0.40 * (1.0 - car.drift as f32 * 0.6) + car.slip() as f32 * car.drift as f32 * 0.95;
        // While a replay stands still, everything is where it belongs at once.
        let settle = |rate: f32| if pace.is_paused() { 1.0 } else { 1.0 - (-rate * dt).exp() };
        stance.steer += (want.clamp(-0.65, 0.65) - stance.steer) * settle(18.0);
        stance.tick = seen.tick as f32;
        stance.done = match (&reel, seat.race.finished) {
            (Some(reel), Some(_)) => reel.film.finish.map(|f| (reel.step() - f as f32).max(0.0) / HZ as f32),
            (None, Some(_)) => Some(stance.done.unwrap_or(0.0) + dt),
            (_, None) => None,
        };
        let cheer = shot.as_ref().and_then(|s| s.cheer).or(stance.done);
        let bend = library.current().map_or(0.0, |entry| bend(stance, seen, &entry.track));
        let won = drive.as_ref().and_then(|d| d.outcome.as_ref()).is_none_or(|o| o.delta.is_none_or(|d| d < 0));
        stance.driver.live(&Feel {
            dt: dt.min(0.05),
            still: pace.is_paused(),
            push,
            grounded,
            steer: stance.steer,
            speed: ahead,
            drift: car.drift as f32,
            gas: seen.gas,
            brake: seen.brake,
            landed: seen.landed,
            knock: if seen.hit > 1.6 { -from.normalize_or_zero() * seen.hit } else { Vec3::ZERO },
            bend,
            fly: car.air_time as f32,
            rough: (car.soft() as f32 + if left || right { 0.7 } else { 0.0 }).min(1.0) * rolling,
            cheer,
            won,
            seconds: seen.tick as f32 / HZ as f32,
        });
        let squeeze = car.wheels.iter().map(|w| w.squeeze).sum::<f64>() / 4.0;
        for (_, mut under, mut visible) in unders.iter_mut().filter(|(of, ..)| of.0 == seat.no) {
            *visible = if car.grounded() == 4 { Visibility::Inherited } else { Visibility::Hidden };
            under.translation.y = 0.025 - (RIDE + rest - squeeze) as f32;
        }
        for i in 0..4 {
            // In the air the wheels hang down.
            let hang = if car.wheels[i].touching { 0.0 } else { springs.droop };
            let squeeze = car.wheels[i].squeeze.clamp(-0.12, 0.25) - hang;
            let soft = if car.wheels[i].soft { rolling } else { 0.0 };
            let striped = if [left, right][i % 2] { rolling } else { 0.0 };
            let bump = if pace.is_paused() || !car.wheels[i].touching { 0.0 } else { sprung::patter(stance.metres, i, soft, striped) };
            stance.drops[i] += ((RIDE + rest - squeeze - WHEEL_R) as f32 - bump - stance.drops[i]) * settle(45.0);
            let turns = sprung::Turns {
                ahead,
                drift: car.drift as f32,
                gas: seen.gas && seat.race.started,
                brake: seen.brake,
                touching: car.wheels[i].touching,
                // All four of Lynx pull.
                driven: i >= 2 || seat.car == 6,
            };
            stance.rims[i] = sprung::rim(stance.rims[i], &turns, dt);
            stance.turned[i] = (stance.turned[i] + stance.rims[i] * dt / WHEEL_R as f32) % std::f32::consts::TAU;
        }

        // How far the spokes get while a picture is taken, against the room between two of them.
        if !pace.is_paused() {
            let bars = wheel::bars(stance.livery.wheels as usize) / std::f32::consts::TAU;
            stance.blurred = [0usize, 2].map(|i| {
                let fast = (stance.rims[i].abs() + stance.rims[i + 1].abs()) / 2.0;
                smoothstep(0.30, 1.1, fast / WHEEL_R as f32 / 60.0 * pace.effective_speed().min(1.0) * bars)
            });
        }
        stance.metres = (stance.metres + ahead * dt) % 5040.0;
        stance.rush = ahead.abs() / 60.0 * pace.effective_speed().min(1.0);
        stance.seconds = seen.tick as f32 / 240.0;
        stance.head = 2.5 + now.lamps;
        stance.brake = seen.brake;

        let glides = car.make.nature().lift > 0.0 && car.grounded() == 0 && car.air_time > 0.12 && seen.gas && !seen.brake;
        stance.spread += (if glides { 1.0 } else { 0.0 } - stance.spread) * settle(if glides { 11.0 } else { 8.0 });

        // Discs glow after hard braking and cool down slowly.
        stance.heat = sprung::discs(stance.heat, seen.brake && ahead > 8.0 && grounded, push.z, ahead, dt);

        // Bright fire from a boost pad.
        let want = if car.boost > 0.0 { 1.0 } else { 0.0 };
        // The lamps of the pad light up the car from below for a moment.
        let lit = if car.boost > 0.5 { 1.0 } else { car.boost as f32 * 0.5 };
        stance.flash += (lit - stance.flash) * (1.0 - (-dt * if lit > stance.flash { 40.0 } else { 6.0 }).exp());
        stance.fire += (want - stance.fire) * (1.0 - (-dt * if want > stance.fire { 26.0 } else { 7.0 }).exp());
        // A closed throttle at high revs leaves petrol that burns in the pipe: a crack when you lift, a small one in each gear.
        let high = motor.rpm > gears.limit * 0.70 && ahead > 12.0;
        let pops = high && !pace.is_paused() && (motor.shifts != stance.shifts || stance.gas && !seen.gas);
        (stance.shifts, stance.gas) = (motor.shifts, seen.gas);
        if pops {
            stance.fire = stance.fire.max(0.20 + gears.clunk);
        }
        let fire = stance.fire;
        stance.pipes += (want.max(if seen.gas { 0.07 } else { 0.0 }) - stance.pipes) * (1.0 - (-dt * if want > stance.pipes { 5.0 } else { 0.8 }).exp());
        if let Some(mut glow) = glows.get_mut(&burning.flame) {
            let color = if car.boost > 0.0 { rgb(1.0, 0.56, 0.20) } else if pops { rgb(1.0, 0.45, 0.10) } else { glow.color };
            glow.color = color.with_alpha((fire + stance.flash) * (1.5 + now.lamps * 0.1));
        }
        for (_, flame, mut transform, mut visible) in flames.iter_mut().filter(|(of, ..)| of.0 == seat.no) {
            let on = match flame {
                Flame::Fire => fire > 0.03,
                Flame::Shine => fire > 0.03 && car.grounded() == 4,
            };
            *visible = if on { Visibility::Inherited } else { Visibility::Hidden };
            if matches!(flame, Flame::Fire) {
                let wide = 0.75 + 0.55 * fire;
                transform.scale = Vec3::new(wide, wide, (0.35 + 1.25 * fire + 0.6 * stance.flash) * (0.90 + 0.2 * fastrand::f32()));
            } else {
                transform.scale = Vec3::new(1.5 + 2.0 * stance.flash, 1.0, 2.2 + 2.8 * stance.flash);
            }
        }
    }
}

/// Turns something around a place that is not its middle.
fn around(at: Vec3, turn: Quat, by: Vec3) -> Transform {
    Transform::from_translation(at - turn * at + by).with_rotation(turn)
}

/// Puts every part where the stance of its car wants it, and tells the materials.
fn pose(
    now: Res<Now>,
    mut coated: ResMut<Assets<Coated>>,
    cars: Query<(&Stance, &Coats, &Transform), Without<Part>>,
    mut parts: Query<(&Of, &Part, &mut Transform)>,
    mut spokes: Query<(&Of, &Spokes, &mut Visibility)>,
    mut bones: Query<(&Of, &Part, &mut Visibility), Without<Spokes>>,
) {
    let find = |of: &Of| cars.iter().find(|c| c.0.no == of.0);
    for (of, part, mut t) in &mut parts {
        let Some((s, _, root)) = find(of) else { continue };
        let w = &s.wear;
        let design = s.design;
        // What hangs loose shakes with the road.
        let shake = |rate: f32| {
            let a = s.metres * rate;
            (a.sin() + (a * 1.73 + 1.0).sin() * 0.6) * (s.rush * 1.5).min(1.0)
        };
        let [front, rear, wing] = HINGES[design];
        let body = s.body();
        if let Some(i) = part.piece()
            && let Some((_, path)) = &s.paths[i]
        {
            // It lies in the world, and the car drives on.
            let frame = root.to_matrix() * body.to_matrix();
            *t = Transform::from_matrix(frame.inverse() * path.at(s.tick).to_matrix());
            continue;
        }
        *t = match *part {
            Part::Body => body,
            Part::Limb(limb) => s.driver.place(design, limb),
            Part::Bones(_) => continue,
            Part::Front => {
                let k = smoothstep(0.18, 0.95, w.front);
                let at = Vec3::new(-w.sides.x * front.x, front.y, front.z);
                let shake = k * shake(2.9) * 0.012;
                if car_model::open(design) {
                    around(front, Quat::from_rotation_z(w.sides.x * -0.10 * k + shake) * Quat::from_rotation_x(-0.035 * k), Vec3::ZERO)
                } else {
                    let hang = if design == 2 { 0.080 } else { 0.048 };
                    around(at, Quat::from_rotation_z(-w.sides.x * (hang * k + shake)) * Quat::from_rotation_y(w.sides.x * 0.018 * k), Vec3::new(0.0, -0.012, -0.012) * k)
                }
            }
            Part::Rear => {
                let k = smoothstep(0.18, 0.95, w.rear);
                let at = Vec3::new(-w.sides.y * rear.x, rear.y, rear.z);
                around(at, Quat::from_rotation_z(-w.sides.y * (0.075 * k + k * shake(3.3) * 0.011)) * Quat::from_rotation_y(-w.sides.y * 0.05 * k), Vec3::new(0.0, -0.010, 0.02) * k)
            }
            Part::Wing => {
                let k = smoothstep(0.45, 1.0, w.rear);
                around(wing, Quat::from_rotation_z(-w.sides.y * (0.07 * k + k * shake(4.1) * 0.010)), Vec3::ZERO)
            }
            Part::Mirror(side) => {
                let k = smoothstep(0.30, 0.90, if side < 0.0 { w.mirrors.x } else { w.mirrors.y });
                // It folds back along the window and then dangles.
                around(Vec3::new(side * 0.66, 0.30, -0.45), Quat::from_rotation_z(-side * (0.30 * k + k * shake(3.7) * 0.05)) * Quat::from_rotation_y(-side * 0.75 * k), Vec3::ZERO)
            }
            Part::Fin(side) => {
                let at = car_model::kite::FIN * Vec3::new(side, 1.0, 1.0);
                let away = 1.0 - s.spread;
                let bend = s.spread * (0.07 + 0.012 * (s.seconds * 31.0).sin() * (s.rush * 1.5).min(1.0));
                around(at, Quat::from_rotation_y(-side * 1.50 * away) * Quat::from_rotation_z(side * bend), Vec3::ZERO)
            }
            Part::Mount(i) => {
                let mut place = WHEELS[i].as_vec3();
                place.y -= s.drops[i];
                // A bent wheel leans in at the top and points a little off.
                let (side, bent) = (if i % 2 == 0 { -1.0 } else { 1.0 }, w.bent[i]);
                place.x -= side * bent * 0.03;
                Transform::from_translation(place)
                    .with_rotation(Quat::from_rotation_y(if i < 2 { s.steer } else { 0.0 } + side * bent * 0.10) * Quat::from_rotation_z(side * bent * 0.20))
            }
            // The rim is no longer true, so it wobbles as it turns.
            Part::Turning(i) => Transform::from_rotation(Quat::from_rotation_x(if i % 2 == 0 { s.turned[i] } else { -s.turned[i] }) * Quat::from_rotation_z(w.bent[i] * 0.07)),
        };
    }
    for (of, what, mut visible) in &mut spokes {
        let Some((s, ..)) = find(of) else { continue };
        let on = match what {
            Spokes::Bars(axle) => s.blurred[*axle] < 0.97,
            Spokes::Blur(axle) => s.blurred[*axle] > 0.02,
        };
        visible.set_if_neq(if on { Visibility::Inherited } else { Visibility::Hidden });
    }
    for (of, part, mut visible) in &mut bones {
        if let (Part::Bones(i), Some((s, ..))) = (part, find(of)) {
            visible.set_if_neq(if s.wear.lost[*i].is_some() { Visibility::Inherited } else { Visibility::Hidden });
        }
    }
    let beams: Vec<[Vec4; 3]> = cars.iter().filter(|c| !c.0.garage).map(|(s, _, root)| beam(&now, s.livery.lamps, root.translation, root.rotation)).collect();
    for (s, coats, root) in &cars {
        let mut others = [Vec4::ZERO; 9];
        // Nobody shines on their own car.
        let near = beams.iter().filter(|b| !s.garage && b[0].w > 0.0 && b[0].truncate().distance_squared(root.translation) > 1.0);
        others.chunks_exact_mut(3).zip(near).for_each(|(to, from)| to.copy_from_slice(from));
        let lamps = LAMPS[s.livery.lamps as usize].1;
        let up = if s.floor.is_some() { Vec3::new(1.0, -1.0, 1.0) } else { Vec3::ONE };
        let state = State {
            to_car: Transform { translation: root.translation * up, rotation: root.rotation, scale: Vec3::ONE }.to_matrix().inverse(),
            drive: Vec4::new(s.metres, if s.garage { 0.0 } else { now.lamps }, s.rush, s.seconds),
            dust: Vec4::new(now.dust.red * 0.32, now.dust.green * 0.32, now.dust.blue * 0.32, s.wear.dirt),
            cover: Vec4::new(s.wear.snow, if s.garage { 0.0 } else { s.wear.wet }, 0.0, s.floor.unwrap_or(-999.0)),
            lights: Vec4::new(s.head, if s.garage { 1.2 } else { 1.6 + now.lamps * 0.25 }, if s.brake { 22.0 } else { 0.0 }, s.heat),
            beam: Vec4::new(lamps.red, lamps.green, lamps.blue, s.pipes),
            more: Vec4::new(s.blurred[0], s.fresh, s.blurred[1], if s.garage { 0.0 } else { s.flash }),
            panes: s.wear.panes,
            hurt: Vec4::new(s.wear.lamps.x, s.wear.lamps.y, s.wear.hurt(), s.wear.lost[0].is_some() as i32 as f32 + if s.design != 1 && s.wear.lost[1].is_some() { 2.0 } else { 0.0 }),
            knocks: s.wear.knocks,
            others,
            paint: s.livery.paint(s.design, s.tint, s.garage),
            was: s.before.paint(s.design, s.tint, s.garage),
        };
        for handle in &coats.0 {
            if let Some(mut coat) = coated.get_mut(handle) {
                coat.extension.state = state;
            }
        }
    }
}

/// The head lamps of a car as its neighbours see them: place and whether they are on, where they go, and their light.
fn beam(now: &Now, lamps: u8, place: Vec3, rot: Quat) -> [Vec4; 3] {
    let light = LAMPS[lamps as usize].1;
    let on = smoothstep(4.5, 5.6, now.lamps) * if MOODS[now.mood].lamps > 5.0 { 1.2 } else { 0.3 };
    [place.extend(on), (rot * Vec3::NEG_Z).extend(0.0), Vec4::new(light.red, light.green, light.blue, 0.0)]
}

fn tint_ghosts(
    now: Res<Now>,
    seats: Query<(&Seat, &Seen)>,
    garage: Res<Garage>,
    mut holograms: ResMut<Assets<Hologram>>,
    mut phantoms: Query<(&Phantom, &mut Visibility, &Children)>,
    mut wheels: Query<(&GhostWheel, &mut Transform)>,
) {
    let lamps = seats.iter().find(|s| s.0.no == 0).map(|(seat, seen)| beam(&now, seat.livery.lamps, seen.pos, seen.rot)).unwrap_or_default();
    for (phantom, mut visible, parts) in &mut phantoms {
        visible.set_if_neq(if phantom.alpha < 0.02 { Visibility::Hidden } else { Visibility::Inherited });
        if phantom.alpha < 0.02 {
            continue;
        }
        if let Some(mut material) = holograms.get_mut(&phantom.skin) {
            material.color = (phantom.color * (0.9 + now.lamps * 0.25)).with_alpha(phantom.alpha);
            // Your own runs wear your colours, the others are plain.
            let own = !matches!(phantom.look, Look::Glass);
            material.lamps = lamps;
            material.look = Vec4::new(phantom.look as i32 as f32, own as i32 as f32, 0.0, 0.0);
            let look = if own { garage.look(garage.car) } else { Livery { plate: 3, pattern: 0, ..NEW[garage.car] } };
            material.paint = look.paint(garage.car, None, false);
        }
        for part in parts.iter() {
            if let Ok((wheel, mut t)) = wheels.get_mut(part)
                && wheel.0 < 2
            {
                t.rotation = Quat::from_rotation_y(-phantom.steer * 0.42);
            }
        }
    }
}
