//! Behind the wheel: a camera on the driver's shoulders, a dashboard for each car, the windscreen with its wipers and a
//! mirror. The dials, the drops and the mirror are drawn by one small shader, so nothing of the world is drawn twice.

use bevy::asset::uuid_handle;
use bevy::camera::visibility::RenderLayers;
use bevy::light::NotShadowCaster;
use bevy::prelude::*;
use bevy::render::render_resource::{AsBindGroup, ShaderType};
use bevy::shader::ShaderRef;

use crate::car_model::{self, DRIVER, cockpit, open};
use crate::car_view::{Phantom, Posed, Stance};
use crate::driver::Limb;
use crate::pause::stopped;
use crate::game::{Screen, Seat, Seen};
use crate::garage::CARS;
use crate::library::{Library, folder, way_in};
use crate::motor::{Motor, gears};
use crate::noise::smoothstep;
use crate::shape::Shape;
use crate::shot::Shot;
use crate::sky::add_shader;
use crate::weather::Air;
use crate::world::Now;

const SHADER: Handle<Shader> = uuid_handle!("7d0b6a52-1f3c-4b8e-9a67-5c2e84d1f093");

pub struct CabinPlugin;

impl Plugin for CabinPlugin {
    fn build(&self, app: &mut App) {
        add_shader(app, &SHADER, include_str!("cabin.wesl"), "tenths/cabin.wesl");
        app.add_plugins(MaterialPlugin::<Alive>::default())
            .init_resource::<Sight>()
            .add_systems(Startup, |mut sight: ResMut<Sight>, shot: Option<Res<Shot>>| {
                sight.inside = match shot {
                    Some(shot) => shot.inside,
                    None => folder().and_then(|f| crate::disk::read_to_string(f.join("view")).ok()).is_some_and(|t| t.trim() == "inside"),
                };
            })
            .add_systems(OnExit(Screen::Race), |mut sight: ResMut<Sight>| sight.on = false)
            .add_systems(Update, change.run_if(in_state(Screen::Race).and_then(not(stopped))))
            .add_systems(Update, (fit, dress, run).chain().after(crate::camera::Followed).after(Posed));
    }
}

/// Where the player looks from.
#[derive(Resource, Default)]
pub struct Sight {
    /// What is wanted, and whether the picture is taken from the seat right now.
    inside: bool,
    pub on: bool,
    /// The car around the driver.
    design: usize,
    turn: f32,
    shake: f32,
}

impl Sight {
    /// Whether the picture comes from the seat in this frame. `may` is false while a film or the results are shown.
    pub fn sits(&mut self, may: bool) -> bool {
        self.on = self.inside && may;
        self.on
    }

    /// There is a roof over the camera, so no drop falls on its lens.
    pub fn dry(&self) -> bool {
        self.on && !open(self.design)
    }

    /// The eye of the driver, and how many degrees it sees.
    pub fn look(&mut self, dt: f32, seen: &Seen, stance: &Stance) -> (Transform, f32) {
        self.design = stance.design;
        let way = seen.rot.inverse() * seen.vel;
        // The driver looks where the car goes. In a slide the car turns around the view.
        let slide = if way.z < -6.0 { (way.x / -way.z).atan() } else { 0.0 };
        let want = (-slide * 0.9).clamp(-0.6, 0.6);
        self.turn += (want - self.turn) * (1.0 - (-14.0 * dt).exp());
        self.shake = self.shake.max((seen.hit * 0.0006 + seen.landed * 0.0008).min(0.010)) * (-7.0 * dt).exp();
        let t = seen.tick as f32 / 240.0;
        let fast = (seen.speed / 75.0).clamp(0.0, 1.3);
        let shake = (self.shake + fast.powi(3) * 0.0005) * ((t * 83.0).sin() + (t * 131.0).sin() * 0.5);

        let body = Transform::from_translation(seen.pos).with_rotation(seen.rot) * stance.body();
        let mut eye = stance.driver.place(stance.design, Limb::Head).translation + Vec3::new(0.0, 0.02, -0.02);
        eye.x = DRIVER[stance.design].x;
        let sit = stance.driver.sit();
        // The neck keeps the head level when the car leans on its springs.
        let rotation = seen.rot * Quat::from_rotation_y(self.turn) * Quat::from_rotation_x(-0.115 + sit.y * 0.35 + shake);
        (Transform::from_translation(body.transform_point(eye)).with_rotation(rotation), 68.0 + 9.0 * fast.powf(1.6))
    }
}

/// Behind the wheel and back out.
fn change(keys: Res<ButtonInput<KeyCode>>, pads: Query<&Gamepad>, seat: Single<&Seat>, shot: Option<Res<Shot>>, mut sight: ResMut<Sight>) {
    // After the finish the same key starts the replay.
    let asked = keys.just_pressed(KeyCode::KeyV) || pads.iter().any(|p| p.just_pressed(GamepadButton::RightThumb));
    if !asked || seat.race.finished.is_some() {
        return;
    }
    sight.inside = !sight.inside;
    let Some(folder) = folder().filter(|_| shot.is_none()) else { return };
    let word = if sight.inside { "inside" } else { "behind" };
    if let Err(e) = crate::disk::create_dir_all(&folder).and_then(|_| crate::disk::write(folder.join("view"), word)) {
        warn!("could not save the view: {e}");
    }
}

/// The body of the car with this number, for what is fitted into it.
#[derive(Component)]
pub struct Shell(pub usize);

/// Only there when you look from outside, or only from the seat.
#[derive(Component, Clone, Copy, PartialEq)]
pub enum Only {
    Outside,
    Inside,
}

/// As `Inside` in `cabin.wesl`.
#[derive(ShaderType, Clone, Copy, Debug, Default)]
struct Inside {
    how: Vec4,
    car: Vec4,
    pose: Vec4,
    rain: Vec4,
    glass: Vec4,
    dials: [Vec4; 3],
    words: [Vec4; 2],
    lamps: Vec4,
    face: Vec4,
    ink: Vec4,
    needle: Vec4,
    road: [Vec4; 12],
    others: [Vec4; 3],
    tints: [Vec4; 3],
    sky: Vec4,
    land: Vec4,
}

#[derive(Asset, AsBindGroup, TypePath, Debug, Clone)]
struct Alive {
    #[uniform(0)]
    state: Inside,
}

impl Material for Alive {
    fn fragment_shader() -> ShaderRef {
        SHADER.into()
    }

    fn alpha_mode(&self) -> AlphaMode {
        if self.state.how.x == Piece::Glass as i32 as f32 { AlphaMode::Blend } else { AlphaMode::Opaque }
    }

    fn enable_shadows() -> bool {
        false
    }
}

#[derive(Component, Clone, Copy, PartialEq)]
enum Piece {
    Board = 0,
    Glass = 1,
    Mirror = 2,
}

/// Turns with the steering wheel.
#[derive(Component)]
struct OnWheel(Vec3);

/// What a dial shows.
const REVS: f32 = 1.0;
const SPEED: f32 = 2.0;
const SLIDE: f32 = 3.0;
const HORIZON: f32 = 4.0;
/// Not round, but a row of small lamps for the revs.
const BAR: f32 = 5.0;
const NONE: [f32; 4] = [0.0; 4];
/// What digits show.
const GEAR: f32 = 1.0;
const DIGITS: f32 = 2.0;

/// The dashboard of a car. All places and sizes in centimetres from its middle.
struct Board {
    /// Half its width and height.
    half: [f32; 2],
    /// Metres from the middle of the steering wheel, and whether it turns with it.
    at: Vec3,
    turns: bool,
    /// x, y, radius and what it shows.
    dials: [[f32; 4]; 3],
    /// x, y, half the height of a digit and what they show.
    words: [[f32; 4]; 2],
    /// Height, count, half width and size of the shift lights.
    lamps: [f32; 4],
    /// Colour, and how bright the rings are.
    face: [f32; 4],
    ink: [f32; 3],
    needle: [f32; 3],
}

const BEHIND: Vec3 = Vec3::new(0.0, 0.036, -0.056);

static BOARDS: [Board; CARS] = [
    // Swift: the revs in the middle, everything else beside them.
    Board {
        half: [12.5, 5.0],
        at: BEHIND,
        turns: false,
        dials: [[0.0, -0.75, 4.0, REVS], [-8.3, -0.9, 3.1, SPEED], NONE],
        words: [[8.3, 1.3, 1.7, GEAR], [8.3, -2.6, 1.05, DIGITS]],
        lamps: [4.35, 9.0, 5.2, 0.30],
        face: [0.012, 0.013, 0.016, 0.7],
        ink: [0.80, 0.80, 0.76],
        needle: [1.0, 0.22, 0.03],
    },
    // Needle: a small screen on the wheel itself.
    Board {
        half: [5.4, 3.5],
        at: Vec3::new(0.0, 0.006, 0.026),
        turns: true,
        dials: [[0.0, 1.35, 4.8, BAR], [3.5, -1.3, 1.35, SLIDE], NONE],
        words: [[0.0, -1.2, 1.55, GEAR], [-3.3, -1.3, 0.72, DIGITS]],
        lamps: [2.85, 11.0, 4.9, 0.25],
        face: [0.006, 0.010, 0.014, 0.3],
        ink: [0.35, 0.95, 0.85],
        needle: [0.95, 0.70, 0.05],
    },
    // Badger: three round dials in a row, easy to read when it shakes.
    Board {
        half: [13.0, 5.0],
        at: BEHIND,
        turns: false,
        dials: [[-8.4, -0.6, 3.7, SPEED], [0.0, -0.6, 3.9, REVS], [8.4, -0.6, 3.2, SLIDE]],
        words: [[0.0, -3.0, 0.75, GEAR], [-8.4, -2.9, 0.60, DIGITS]],
        lamps: [4.25, 6.0, 3.8, 0.36],
        face: [0.020, 0.021, 0.018, 0.5],
        ink: [0.92, 0.86, 0.62],
        needle: [1.0, 0.45, 0.02],
    },
    // Heron: two large dials in chrome rings and one red lamp, as in the sixties.
    Board {
        half: [13.0, 5.0],
        at: BEHIND,
        turns: false,
        dials: [[-6.6, -0.1, 4.4, SPEED], [6.6, -0.1, 4.4, REVS], [0.0, -2.4, 1.6, SLIDE]],
        words: [[0.0, 0.9, 1.0, GEAR], NONE],
        lamps: [3.7, 1.0, 1.0, 0.50],
        face: [0.075, 0.034, 0.014, 2.0],
        ink: [0.90, 0.84, 0.66],
        needle: [0.90, 0.80, 0.55],
    },
    // Wasp: the clock of a motorbike on a stalk.
    Board {
        half: [6.2, 5.6],
        at: Vec3::new(0.0, 0.080, -0.090),
        turns: false,
        dials: [[0.0, -0.75, 4.6, REVS], NONE, NONE],
        words: [[0.0, -3.7, 0.70, GEAR], [0.0, -2.0, 0.62, DIGITS]],
        lamps: [4.8, 7.0, 4.4, 0.34],
        face: [0.012, 0.012, 0.012, 0.6],
        ink: [0.95, 0.75, 0.10],
        needle: [1.0, 0.10, 0.02],
    },
    // Bison: one big dial with two small ones, like gauges bolted to a truck.
    Board {
        half: [13.0, 5.0],
        at: BEHIND,
        turns: false,
        dials: [[0.0, -0.6, 4.2, REVS], [-8.6, -0.9, 3.0, SPEED], [8.6, -0.9, 3.0, SLIDE]],
        words: [[0.0, -3.1, 0.80, GEAR], NONE],
        lamps: [4.45, 4.0, 3.0, 0.38],
        face: [0.030, 0.030, 0.032, 1.6],
        ink: [0.95, 0.42, 0.10],
        needle: [0.95, 0.92, 0.85],
    },
    // Lynx: only numbers and lamps, the gear as large as it goes.
    Board {
        half: [11.5, 4.8],
        at: BEHIND,
        turns: false,
        dials: [[0.0, 2.2, 10.2, BAR], [7.4, -1.7, 2.2, SLIDE], NONE],
        words: [[0.0, -1.6, 2.1, GEAR], [-7.2, -1.8, 1.25, DIGITS]],
        lamps: [3.95, 12.0, 10.2, 0.34],
        face: [0.008, 0.009, 0.010, 0.3],
        ink: [0.85, 0.92, 1.0],
        needle: [0.15, 0.55, 1.0],
    },
    // Kite: a horizon for the time in the air, between revs and speed.
    Board {
        half: [13.0, 5.0],
        at: BEHIND,
        turns: false,
        dials: [[0.0, -0.4, 4.1, HORIZON], [-8.7, -0.7, 3.2, REVS], [8.7, -0.7, 3.2, SPEED]],
        words: [[-8.7, -2.9, 0.62, GEAR], [8.7, -2.9, 0.50, DIGITS]],
        lamps: [4.5, 5.0, 3.4, 0.30],
        face: [0.016, 0.020, 0.024, 0.9],
        ink: [0.75, 0.92, 0.95],
        needle: [1.0, 0.75, 0.08],
    },
];

/// The windscreen of the cars with a roof, as cut in `marks` of each: from where on it is glass, its lower edge at the
/// side and in the middle, and its upper edge.
fn pane(design: usize) -> Option<[f32; 4]> {
    match design {
        0 => Some([0.590, -0.755, -0.825, -0.02]),
        2 => Some([0.590, -0.600, -0.640, 0.05]),
        3 => Some([0.608, -0.160, -0.195, 0.23]),
        5 => Some([0.594, -0.440, -0.485, 0.02]),
        6 => Some([0.588, -0.660, -0.730, -0.05]),
        7 => Some([0.574, -0.700, -0.770, 0.05]),
        _ => None,
    }
}

/// The inner side of the windscreen. Its texture places are metres: to the right, and up along the glass.
fn windscreen(design: usize, [u, side, middle, top]: [f32; 4]) -> (Mesh, Vec2) {
    const COLUMNS: usize = 24;
    const ROWS: usize = 12;
    let form = car_model::form(design);
    let at = |i: usize, j: usize| {
        let s = i as f32 / COLUMNS as f32 * 2.0 - 1.0;
        let low = middle + (side - middle) * s.abs();
        let p = form.cabin(1.0 - (1.0 - u) * s.abs(), low + (top - low) * j as f32 / ROWS as f32);
        Vec3::new(p.x * s.signum(), p.y - 0.012, p.z + 0.004)
    };
    let mut points = Vec::with_capacity((COLUMNS + 1) * (ROWS + 1));
    let mut up = 0.0;
    for j in 0..=ROWS {
        if j > 0 {
            up += at(COLUMNS / 2, j).distance(at(COLUMNS / 2, j - 1));
        }
        for i in 0..=COLUMNS {
            let p = at(i, j);
            points.push((p, Vec3::Z, LinearRgba::WHITE, Vec2::new(p.x, up)));
        }
    }
    let mut shape = Shape::default();
    shape.net(&points, COLUMNS + 1, |_| true);
    (shape.mesh(), Vec2::new(at(COLUMNS, 0).x, up))
}

/// A picture that looks along +z, with texture places up to `reach`.
fn picture(half: Vec2, reach: Vec2) -> Mesh {
    let mut shape = Shape::default();
    let corners = [Vec2::new(-1.0, -1.0), Vec2::new(1.0, -1.0), Vec2::ONE, Vec2::new(-1.0, 1.0)];
    shape.smooth_quad(corners.map(|c| (c * half).extend(0.0)), [Vec3::Z; 4], corners.map(|c| c * reach), LinearRgba::WHITE);
    shape.mesh()
}

/// Puts the live pieces into a new car. They hang on its body, so they lean with it.
fn fit(
    mut commands: Commands,
    shells: Query<(Entity, &Shell), Added<Shell>>,
    seats: Query<&Seat>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut alive: ResMut<Assets<Alive>>,
    mut plain: ResMut<Assets<StandardMaterial>>,
) {
    for (body, _) in shells.iter().filter(|(_, s)| s.0 == 0) {
        let Some(design) = seats.iter().find(|s| s.no == 0).map(|s| s.car) else { continue };
        let board = &BOARDS[design];
        let wheel = cockpit::steering_at(design);
        let mut state = Inside {
            dials: board.dials.map(Vec4::from_array),
            words: board.words.map(Vec4::from_array),
            lamps: Vec4::from_array(board.lamps),
            face: Vec4::from_array(board.face),
            ink: Vec3::from_array(board.ink).extend(1.0),
            needle: Vec3::from_array(board.needle).extend(1.0),
            ..default()
        };
        let mut made = |piece: Piece, state: &mut Inside| {
            state.how.x = piece as i32 as f32;
            alive.add(Alive { state: *state })
        };
        let layer = RenderLayers::layer(1);
        let hidden = (Only::Inside, layer, NotShadowCaster, Visibility::Hidden);
        let dark = plain.add(StandardMaterial { perceptual_roughness: 0.75, cull_mode: None, double_sided: true, ..default() });
        let half = Vec2::from_array(board.half);
        let eye = DRIVER[design];

        let mut case = Shape::default();
        let black = LinearRgba::rgb(0.012, 0.012, 0.014);
        let place = Transform::from_translation(wheel.translation + board.at).with_rotation(Quat::from_rotation_x(-0.38));
        if !board.turns {
            let (w, h) = (half.x * 0.01, half.y * 0.01);
            // A box behind the dials with a hood against the sun.
            case.cuboid(place * Transform::from_xyz(0.0, 0.0, -0.012), Vec3::new(w * 2.0 + 0.012, h * 2.0 + 0.012, 0.020), black);
            case.cuboid(place * Transform::from_xyz(0.0, h + 0.008, 0.008), Vec3::new(w * 2.0 + 0.020, 0.007, 0.050), black);
            case.tube(place * Vec3::new(0.0, -h, -0.012), place * Vec3::new(0.0, -h - 0.08, -0.050), 0.014, black);
        }
        let mirror = made(Piece::Mirror, &mut state);
        let mut mirrors = Vec::new();
        if open(design) {
            // It lies on the glass of the mirrors that are there already.
            let at = if design == 1 { Vec3::new(0.50, 0.30, -0.42) } else { Vec3::new(0.56, 0.37, -0.46) };
            for s in [-1.0f32, 1.0] {
                mirrors.push((Transform::from_translation(at * Vec3::new(s, 1.0, 1.0) + Vec3::Z * 0.074), Vec2::new(0.052, 0.030)));
            }
        } else {
            let z = eye.z - 0.50;
            let at = Vec3::new(0.0, (car_model::form(design).cabin(1.0, z).y - 0.062).min(eye.y + 0.13), z);
            let turned = Transform::from_translation(at).looking_to(at - eye, Vec3::Y);
            case.cuboid(turned * Transform::from_xyz(0.0, 0.0, -0.010), Vec3::new(0.212, 0.064, 0.018), black);
            case.tube(at - Vec3::Z * 0.015, at + Vec3::new(0.0, 0.055, -0.045), 0.006, black);
            mirrors.push((turned, Vec2::new(0.100, 0.026)));
        }
        let glass = pane(design).map(|p| windscreen(design, p));
        commands.entity(body).with_children(|p| {
            let live = made(Piece::Board, &mut state);
            let mesh = meshes.add(picture(half * 0.01, half));
            let mut dials = p.spawn((hidden.clone(), Piece::Board, Mesh3d(mesh), MeshMaterial3d(live), place));
            if board.turns {
                dials.insert(OnWheel(board.at));
            }
            if case.count() > 0 {
                p.spawn((hidden.clone(), Mesh3d(meshes.add(case.mesh())), MeshMaterial3d(dark.clone())));
            }
            for (at, half) in mirrors {
                p.spawn((hidden.clone(), Piece::Mirror, Mesh3d(meshes.add(picture(half, Vec2::ONE))), MeshMaterial3d(mirror.clone()), at));
            }
            if let Some((mesh, size)) = glass {
                state.glass = size.extend(0.0).extend(0.0);
                let live = made(Piece::Glass, &mut state);
                p.spawn((hidden.clone(), Piece::Glass, Mesh3d(meshes.add(mesh)), MeshMaterial3d(live)));
            }
        });
    }
}

/// From the seat you see neither your own helmet nor the dark glass, but the live pieces.
fn dress(sight: Res<Sight>, mut parts: Query<(&Only, &mut Visibility)>) {
    for (only, mut visible) in &mut parts {
        let there = sight.on == (*only == Only::Inside);
        visible.set_if_neq(if there { Visibility::Inherited } else { Visibility::Hidden });
    }
}

/// How far behind the car the mirror looks for the road, in nodes.
const BACK: [usize; 12] = [1, 3, 6, 10, 16, 24, 34, 48, 66, 90, 125, 170];

/// The wipers and the water they fight with.
#[derive(Default)]
struct Water {
    wet: f32,
    /// Seconds in this round of the wipers, how long it takes, and how many there were.
    clock: f32,
    round: f32,
    rounds: f32,
    /// How far the drops ran.
    run: f32,
}

fn run(
    time: Res<Time>,
    sight: Res<Sight>,
    now: Res<Now>,
    air: Res<Air>,
    library: Res<Library>,
    cars: Query<(&Seat, &Seen, &Motor, &Stance)>,
    phantoms: Query<(&Phantom, &Transform), Without<Piece>>,
    mut alive: ResMut<Assets<Alive>>,
    mut pieces: Query<(&Piece, &MeshMaterial3d<Alive>, &mut Transform, Option<&OnWheel>)>,
    mut water: Local<Water>,
    mut near: Local<f32>,
) {
    if !sight.on {
        return;
    }
    let Some((seat, seen, motor, stance)) = cars.iter().find(|c| c.0.no == 0) else { return };
    let dt = time.delta_secs();

    let snow = air.sky.snow as f32;
    let falls = ((air.sky.rain as f32).max(snow * 0.8) * (1.0 - air.roof) * 1.1).min(1.0);
    water.wet += (falls - water.wet) * (1.0 - (-dt * if falls > water.wet { 1.5 } else { 0.35 }).exp());
    water.clock += dt;
    // Quicker in heavy rain, and one last time after it.
    if water.round == 0.0 || water.clock >= water.round && water.wet > 0.05 {
        // At first they lie at the foot of the glass.
        water.clock = if water.round > 0.0 { 0.0 } else { 100.0 };
        water.rounds = (water.rounds + 1.0) % 64.0;
        water.round = 2.6 + (0.98 - 2.6) * water.wet;
    }
    water.run = (water.run + (0.02 + seen.speed * 0.012) * dt) % 40.0;

    let day = 1.0 - 0.9 * smoothstep(3.0, 6.0, now.lamps);
    let (up, right, ahead) = (seen.rot * Vec3::Y, seen.rot * Vec3::X, seen.rot * Vec3::NEG_Z);
    let roll = right.y.atan2(up.y);
    let how = Vec4::new(0.0, time.elapsed_secs() % 600.0, day, seen.speed / 100.0);
    let shown = Vec4::new(motor.rpm / gears(seat.car).limit, (seen.speed * 3.6).min(999.0), motor.gear as f32, 0.0);
    let pose = Vec4::new(roll, ahead.y.clamp(-1.0, 1.0).asin(), water.run, water.rounds);
    let rain = Vec4::new(water.wet, (snow > air.sky.rain as f32) as i32 as f32, water.clock, water.round);

    let mut road = [Vec4::ZERO; 12];
    let (mut others, mut tints) = ([Vec4::ZERO; 3], [Vec4::ZERO; 3]);
    let back = |p: Vec3| {
        let q = seen.rot.inverse() * (p - seen.pos) - Vec3::Y * 0.6;
        // As wide and as high as the mirror is.
        (q.z > 0.6).then(|| Vec3::new(q.x / (q.z * 0.42), q.y / (q.z * 0.112), q.z))
    };
    if let Some(entry) = library.current() {
        let track = &entry.track;
        *near = way_in(track, seen.pos, *near, 0);
        let at = *near as usize;
        for (strip, far) in road.iter_mut().zip(BACK) {
            let i = match at.checked_sub(far) {
                Some(i) => i,
                None if track.laps > 0 => at + track.round() - far,
                None => break,
            };
            let node = &track.nodes[track.on_ring(i)];
            let (p, side) = (node.pos.as_vec3(), node.right().as_vec3() * node.half as f32);
            if let (Some(a), Some(b)) = (back(p - side), back(p + side)) {
                *strip = Vec4::new(a.x.min(b.x), a.x.max(b.x), (a.y + b.y) / 2.0, node.road as i32 as f32);
            }
        }
    }
    let behind = phantoms.iter().filter(|(p, _)| p.alpha > 0.05).filter_map(|(p, t)| Some((p, back(t.translation)?))).filter(|(_, q)| q.z < 90.0);
    for ((car, tint), (phantom, q)) in others.iter_mut().zip(&mut tints).zip(behind) {
        *car = Vec4::new(q.x, q.y + 0.25 / (q.z * 0.112), 0.95 / (q.z * 0.42), 0.55 / (q.z * 0.112));
        *tint = Vec4::new(phantom.color.red, phantom.color.green, phantom.color.blue, 1.0);
    }
    let gloom = air.gloom();
    let sky = (Vec3::new(0.30, 0.48, 0.78).lerp(Vec3::splat(0.42), gloom) * day).extend(1.0);
    let land = (Vec3::new(now.dust.red, now.dust.green, now.dust.blue) * 0.6 * day).extend(1.0);

    for (_, handle, mut place, on_wheel) in &mut pieces {
        if let Some(OnWheel(at)) = on_wheel {
            *place = stance.driver.place(stance.design, Limb::Steering) * Transform::from_translation(*at);
        }
        if let Some(mut one) = alive.get_mut(&handle.0) {
            let state = &mut one.state;
            state.how = Vec4::new(state.how.x, how.y, how.z, how.w);
            (state.car, state.pose, state.rain) = (shown, pose, rain);
            (state.road, state.others, state.tints) = (road, others, tints);
            (state.sky, state.land) = (sky, land);
        }
    }
}
