//! Smoke, sparks, spray, streaks of air and the marks tyres leave.

mod rubber;
mod stream;

use std::collections::VecDeque;

use bevy::asset::{RenderAssetUsages, uuid_handle};
use bevy::camera::primitives::Aabb;
use bevy::camera::visibility::{NoFrustumCulling, RenderLayers};
use bevy::light::NotShadowCaster;
use bevy::mesh::{Indices, MeshVertexBufferLayoutRef, PrimitiveTopology};
use bevy::pbr::{MaterialPipeline, MaterialPipelineKey};
use bevy::prelude::*;
use bevy::render::render_resource::{AsBindGroup, RenderPipelineDescriptor, SpecializedMeshPipelineError};
use bevy::shader::ShaderRef;
use tenths_sim::Event;
use tenths_sim::car::{GRAVITY, RIDE, Struck, WHEELS};
use tenths_sim::track::{Node, Surface, WALL_HEIGHT};

use crate::camera::Eye;
use crate::car_view::Stance;
use crate::game::{Drive, Happened, Screen, Seat, Seen, TrackChanged};
use crate::library::Library;
use crate::noise::smoothstep;
use crate::replay::Reel;
use crate::settings::Settings;
use crate::sky::{ASH, NIGHT, add_shader};
use crate::textures;
use crate::weather::Air;
use crate::wear::Wear;
use crate::world::{Now, SEATS};

use rubber::{Marks, mark_road, wipe_marks};

const SHADER: Handle<Shader> = uuid_handle!("53a1de0c-1a53-4f0e-8a61-9f2f6a3c7e44");

pub struct FxPlugin;

impl Plugin for FxPlugin {
    fn build(&self, app: &mut App) {
        add_shader(app, &SHADER, include_str!("fx.wesl"), "tenths/fx.wesl");
        app.add_plugins(MaterialPlugin::<Smoke>::default())
            .add_message::<Cleared>()
            .init_resource::<Marks>()
            .init_resource::<Bits>()
            .init_resource::<Trails>()
            .add_systems(Startup, setup)
            .add_systems(Update, ((emit, stream::flow, fly, trail, draw).chain(), (mark_road, wipe_marks).chain(), match_light, dodge));
    }
}

#[derive(Asset, AsBindGroup, TypePath, Debug, Clone)]
struct Smoke {
    #[texture(0)]
    #[sampler(1)]
    air: Handle<Image>,
    #[texture(2)]
    puffs: Handle<Image>,
    #[uniform(3)]
    sun: LinearRgba,
    /// Place, where it goes and its up side, for up to four cars.
    #[uniform(4)]
    cars: [Vec4; 12],
}

impl Material for Smoke {
    fn fragment_shader() -> ShaderRef {
        SHADER.into()
    }

    fn alpha_mode(&self) -> AlphaMode {
        AlphaMode::Blend
    }

    /// After the shade under a car, or that would lie on the smoke.
    fn depth_bias(&self) -> f32 {
        200.0
    }

    fn enable_shadows() -> bool {
        false
    }

    /// Lines and paper are seen from both sides.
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

#[derive(Clone, Copy, PartialEq)]
enum Look {
    /// One of the four pictures of smoke, and how fast it turns.
    Puff(usize, f32),
    /// A line of light, this long for each metre per second it is seen to move.
    Line(f32),
    /// A piece of paper that tumbles about this axis, this many times as long as it is wide.
    Paper(Vec3, f32),
}

struct Bit {
    look: Look,
    pos: Vec3,
    vel: Vec3,
    age: f32,
    life: f32,
    /// Width at birth and at the end.
    size: (f32, f32),
    turn: f32,
    fall: f32,
    /// How quickly the air stops it.
    drag: f32,
    color: LinearRgba,
    /// Only one view sees it.
    only: Option<usize>,
    /// The road it was born on: which way is up, and how far along that. It fades out where it would sink in.
    floor: Option<(Vec3, f32)>,
    /// The node of the road it is beside, for the walls there.
    node: Option<usize>,
}

/// The car was put somewhere else, so what hangs in the air is wrong.
#[derive(Message)]
pub struct Cleared;

#[derive(Resource, Default)]
pub struct Bits(Vec<Bit>);

/// White water thrown up around a place.
pub fn fountain(bits: &mut Bits, at: Vec3, wide: f32, high: f32, count: usize) {
    for _ in 0..count {
        let out = scatter(2.0).with_y(0.0);
        let vel = out * wide * 0.7 + Vec3::Y * high * between(0.25, 1.0);
        let mut one = puff(at + out * wide * 0.5, vel, (wide * 0.25, wide * between(0.5, 1.1)), between(0.9, 1.9), LinearRgba::new(0.80, 0.82, 0.84, 0.6));
        one.fall = 13.0;
        one.drag = 0.5;
        bits.0.push(one);
    }
}

/// Smoke or dust that something beside the road throws up.
pub fn smoke(bits: &mut Bits, at: Vec3, vel: Vec3, size: (f32, f32), life: f32, color: LinearRgba) {
    bits.0.push(puff(at, vel, size, life, color));
}

/// A line of light that falls.
pub fn spark(bits: &mut Bits, at: Vec3, vel: Vec3, wide: f32, life: f32, color: LinearRgba) {
    bits.0.push(Bit { look: Look::Line(0.05), fall: 9.0, drag: 1.1, ..puff(at, vel, (wide, wide * 0.5), life, color) });
}

/// Lines of light that the ends of the tail lamps leave when something pushes the car: place of both, age, strength.
#[derive(Resource, Default)]
struct Trails([VecDeque<([Vec3; 2], f32, f32)>; SEATS]);

const TRAIL: f32 = 0.20;

/// Bits face the eye that looks at them, so every view has its own.
#[derive(Component)]
struct BitsView(usize);

#[derive(Component)]
struct MarksView;

fn setup(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut images: ResMut<Assets<Image>>,
    mut smokes: ResMut<Assets<Smoke>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    let smoke = smokes.add(Smoke {
        air: Handle::default(),
        puffs: images.add(textures::puffs()),
        sun: LinearRgba::WHITE,
        cars: [Vec4::ZERO; 12],
    });
    for no in 0..SEATS {
        commands.spawn((
            BitsView(no),
            Mesh3d(meshes.add(Net::default().mesh())),
            MeshMaterial3d(smoke.clone()),
            RenderLayers::layer(no + 1),
            Aabb::default(),
            NoFrustumCulling,
            NotShadowCaster,
        ));
    }
    commands.spawn((
        MarksView,
        Mesh3d(meshes.add(Net::default().mesh())),
        MeshMaterial3d(materials.add(StandardMaterial {
            base_color: Color::WHITE,
            alpha_mode: AlphaMode::Blend,
            perceptual_roughness: 0.75,
            reflectance: 0.2,
            depth_bias: 40.0,
            ..default()
        })),
        Aabb::default(),
        NoFrustumCulling,
        NotShadowCaster,
    ));
}

fn match_light(now: Res<Now>, mut smokes: ResMut<Assets<Smoke>>) {
    if now.is_changed() {
        for (_, smoke) in smokes.iter_mut() {
            smoke.air = now.air.clone();
            smoke.sun = now.sun;
        }
    }
}

/// Tells the smoke where the cars are, so it thins out at them and no body cuts it with a sharp edge.
fn dodge(seats: Query<(&Seat, &Seen)>, bits: Res<Bits>, mut smokes: ResMut<Assets<Smoke>>) {
    if bits.0.is_empty() {
        return;
    }
    let mut cars = [Vec4::ZERO; 12];
    for (seat, seen) in seats.iter().filter(|(s, _)| s.no < 4) {
        cars[seat.no * 3] = seen.pos.extend(1.0);
        cars[seat.no * 3 + 1] = (seen.rot * Vec3::NEG_Z).extend(0.0);
        cars[seat.no * 3 + 2] = (seen.rot * Vec3::Y).extend(0.0);
    }
    for (_, smoke) in smokes.iter_mut() {
        smoke.cars = cars;
    }
}

/// Dust in the air is paler than the ground it comes from, most of all over red rock, or nobody sees it there.
fn cloud(now: &Now) -> LinearRgba {
    let red = smoothstep(0.24, 0.46, now.dust.red - now.dust.blue);
    now.dust.mix(&LinearRgba::rgb(0.98, 0.84, 0.70), red * 0.60)
}

/// Metres to the inner side of the nearest wall, and metres over the top of it.
fn beside(n: &Node, p: Vec3) -> Vec2 {
    let (p, mut near) = (p.as_dvec3(), Vec2::splat(9.0));
    for (k, side) in [-1.0, 1.0].into_iter().enumerate() {
        if n.walls[k] {
            let foot = n.at(side * n.edge(k), 0.0);
            let off = ((foot - p).dot(n.right()) * side) as f32;
            if off < near.x {
                near = Vec2::new(off, ((p - foot).dot(n.up) - WALL_HEIGHT) as f32);
            }
        }
    }
    near
}

fn wheel_contact(seen: &Seen, seat: &Seat, i: usize) -> Vec3 {
    let mount = WHEELS[i].as_vec3();
    let down = RIDE + GRAVITY / (4.0 * 62.0) - seat.race.car.wheels[i].squeeze;
    seen.pos + seen.rot * (mount - Vec3::Y * down as f32)
}

/// How much the rear wheels spin while the car pulls away.
fn spinning(seat: &Seat, seen: &Seen) -> f32 {
    let car = &seat.race.car;
    if !seen.gas || seen.speed < 0.5 || car.grounded() < 3 || car.soft() > 0.0 || car.make.nature().studs {
        return 0.0;
    }
    1.0 - smoothstep(5.0, 15.0, seen.speed)
}

fn scatter(size: f32) -> Vec3 {
    Vec3::new(fastrand::f32() - 0.5, fastrand::f32() - 0.5, fastrand::f32() - 0.5) * size
}

fn between(from: f32, to: f32) -> f32 {
    from + (to - from) * fastrand::f32()
}

fn puff(pos: Vec3, vel: Vec3, size: (f32, f32), life: f32, color: LinearRgba) -> Bit {
    Bit {
        look: Look::Puff(fastrand::usize(0..4), between(-1.2, 1.2)),
        pos,
        vel,
        age: 0.0,
        life,
        size,
        turn: between(0.0, std::f32::consts::TAU),
        fall: 0.0,
        drag: 2.2,
        color,
        only: None,
        floor: None,
        node: None,
    }
}

fn emit(
    time: Res<Time>,
    screen: Res<State<Screen>>,
    seats: Query<(&Seat, &Seen)>,
    drive: Option<Res<Drive>>,
    (now, air, settings, library): (Res<Now>, Res<Air>, Res<Settings>, Res<Library>),
    mut bits: ResMut<Bits>,
    mut happened: MessageReader<Happened>,
    reel: Option<Res<Reel>>,
    stances: Query<&Stance>,
    (mut due, mut kept, mut rubs): (Local<f32>, Local<u32>, Local<[(f32, Vec3); SEATS]>),
) {
    *due += time.delta_secs() * 60.0;
    let rounds = *due as usize;
    *due -= rounds as f32;
    let happened: Vec<Happened> = happened.read().copied().collect();
    let first = bits.0.len();
    for (seat, seen) in &seats {
        let splash = happened.iter().any(|h| h.0 == seat.no && h.1 == Event::Splash);
        let from = bits.0.len();
        emit_one(rounds, seat, seen, &now, &mut bits.0, splash, &mut rubs[seat.no]);
        if seat.race.car.grounded() > 2 {
            let up = seen.rot * Vec3::Y;
            let floor = Some((up, up.dot(wheel_contact(seen, seat, 2))));
            bits.0[from..].iter_mut().for_each(|b| b.floor = floor);
        }
        if bits.0.len() > from
            && let Some(entry) = library.current()
        {
            let far = |n: &Node| n.pos.as_vec3().distance_squared(seen.pos);
            let node = entry.track.nodes.iter().enumerate().min_by(|a, b| far(a.1).total_cmp(&far(b.1))).map(|n| n.0);
            bits.0[from..].iter_mut().for_each(|b| b.node = node);
        }
        for _ in 0..rounds {
            blown(seen, &now, &air, &mut bits.0);
        }
        // A bumper that hangs down scrapes along the road.
        let stance = stances.iter().find(|s| s.no == seat.no);
        if let Some(wear) = stance.map(|s| s.wear)
            && seat.race.car.grounded() > 2
            && seen.speed > 10.0
        {
            let hangs = [(wear.front, wear.sides.x, -1.95, wear.lost[0]), (wear.rear, wear.sides.y, 1.95, wear.lost[1])];
            for (loose, side, z, _) in hangs.into_iter().filter(|h| h.3.is_none()) {
                let much = smoothstep(0.6, 1.0, loose) * smoothstep(10.0, 40.0, seen.speed);
                if (0..rounds).any(|_| fastrand::f32() < much * 0.4) {
                    let up = seen.rot * Vec3::Y;
                    sparks(2, seen.pos + seen.rot * Vec3::new(side * between(0.55, 0.85), -0.44, z), up, seen, &now, &mut bits.0);
                }
            }
        }
        if let Some(stance) = stance {
            for at in stance.scrapes() {
                if (0..rounds).any(|_| fastrand::f32() < 0.5) {
                    sparks(2, at, Vec3::Y, seen, &now, &mut bits.0);
                }
            }
            for _ in 0..rounds {
                steam(seen, &stance.wear, &mut bits.0);
            }
        }
        if let Some(reel) = &reel {
            // Nobody has to see the road through it, so it stays where it was made and hangs there.
            for one in bits.0[from..].iter_mut().filter(|b| matches!(b.look, Look::Puff(..))) {
                one.vel -= seen.vel * if splash { 0.0 } else { 0.42 };
                one.life *= 2.3;
                one.size.1 *= 1.5;
                one.color.alpha *= 0.8;
            }
            if now.wet < 0.4 {
                for _ in 0..rounds {
                    road_dust(seat, seen, &now, &mut bits.0);
                }
            }
            if reel.film.finish.is_some_and(|f| (f as f32..f as f32 + 2.4 * 240.0).contains(&reel.step())) {
                for _ in 0..rounds * 2 {
                    paper(seen, &mut bits.0);
                }
            }
        }
        // Paper from both sides of the road for a new best.
        if let Some(drive) = &drive
            && *screen.get() == Screen::Race
            && drive.done < 2.4
            && drive.outcome.is_some_and(|o| o.delta.is_none_or(|d| d < 0))
        {
            for _ in 0..rounds * 2 {
                paper(seen, &mut bits.0);
            }
        }
    }
    thin(&mut bits.0, first, &settings, &mut kept);
}

/// Drops the share of the new bits that the graphics settings do not want, evenly, so smoke gets no holes.
fn thin(bits: &mut Vec<Bit>, first: usize, settings: &Settings, count: &mut u32) {
    let keep = [0.25, 0.5, 1.0][settings.graphics().smoke];
    if keep < 1.0 {
        let new = bits.split_off(first);
        bits.extend(new.into_iter().filter(|_| {
            *count = count.wrapping_add(1) % 100_000;
            (*count as f64 * 0.618_034).fract() < keep
        }));
    }
}

/// A cooler that broke steams out of the nose, and the wind tears it back over the car.
fn steam(seen: &Seen, wear: &Wear, bits: &mut Vec<Bit>) {
    let much = smoothstep(0.55, 1.0, wear.front) * if wear.lost[0].is_some() { 1.0 } else { 0.6 };
    if fastrand::f32() > much * 0.55 {
        return;
    }
    let at = seen.pos + seen.rot * Vec3::new(between(-0.45, 0.45), between(-0.15, 0.05), between(-1.95, -1.70));
    let vel = seen.vel * between(0.55, 0.85) + seen.rot * Vec3::Y * between(0.8, 2.2) + scatter(0.8);
    let mut one = puff(at, vel, (0.14, between(0.7, 1.7)), between(0.35, 1.1), LinearRgba::new(0.86, 0.88, 0.90, between(0.07, 0.17)));
    one.fall = -1.2;
    bits.push(one);
}

/// The little that fast wheels lift off a dry road.
fn road_dust(seat: &Seat, seen: &Seen, now: &Now, bits: &mut Vec<Bit>) {
    for i in [2, 3] {
        if seat.race.car.wheels[i].touching && fastrand::f32() < smoothstep(18.0, 65.0, seen.speed) * 0.8 {
            let at = wheel_contact(seen, seat, i) - seen.vel * fastrand::f32() / 60.0 + scatter(0.3);
            let vel = seen.vel * between(0.05, 0.25) + seen.rot * Vec3::Y * between(0.2, 1.4) + scatter(1.6);
            bits.push(puff(at + Vec3::Y * 0.1, vel, (0.4, between(1.4, 3.4)), between(0.7, 1.7), cloud(now).with_alpha(between(0.03, 0.10))));
        }
    }
}

fn paper(seen: &Seen, bits: &mut Vec<Bit>) {
    const COLORS: [LinearRgba; 4] = [
        LinearRgba::rgb(0.12, 0.85, 0.55),
        LinearRgba::rgb(0.95, 0.52, 0.05),
        LinearRgba::rgb(0.90, 0.88, 0.82),
        LinearRgba::rgb(0.75, 0.03, 0.02),
    ];
    let up = seen.rot * Vec3::Y;
    for side in [-1.0, 1.0] {
        let out = seen.rot * Vec3::X * side;
        let ahead = seen.rot * Vec3::NEG_Z * between(-7.0, 5.0);
        let vel = seen.vel * between(0.3, 0.7) - out * between(2.0, 9.0) + up * between(7.0, 15.0) + scatter(3.0);
        let size = between(0.07, 0.12);
        bits.push(Bit {
            look: Look::Paper(scatter(1.0).normalize_or(Vec3::X), between(1.0, 2.2)),
            fall: 5.0,
            drag: 1.9,
            ..puff(seen.pos + out * 6.5 + ahead, vel, (size, size), between(3.0, 5.0), COLORS[fastrand::usize(0..4)])
        });
    }
}

/// What each kind of road throws up besides smoke, and what is in the air of a land.
fn special(seat: &Seat, seen: &Seen, now: &Now, bits: &mut Vec<Bit>) {
    let car = &seat.race.car;
    let up = seen.rot * Vec3::Y;
    let line = |pos: Vec3, vel: Vec3, life: f32, wide: f32, fall: f32, color: LinearRgba| Bit {
        look: Look::Line(0.02),
        size: (wide, wide * 0.6),
        fall,
        drag: 0.6,
        ..puff(pos, vel, (wide, wide), life, color)
    };
    let quick = smoothstep(6.0, 40.0, seen.speed);
    if car.on(Surface::Water) > 0.0 && seen.speed > 5.0 {
        // Two sheets off the nose, and a wake that boils up behind.
        for _ in 0..3 {
            let at = seen.pos + seen.rot * Vec3::new(between(-0.95, 0.95), -0.32, between(1.7, 2.5));
            let mut one = puff(at, seen.vel * between(0.55, 0.92) + Vec3::Y * between(0.4, 2.8), (0.45, between(1.0, 2.0)), between(0.35, 0.8), LinearRgba::new(0.80, 0.88, 0.90, 0.60));
            one.fall = 6.0;
            bits.push(one);
        }
        for side in [-1.0f32, 1.0] {
            let out = seen.rot * Vec3::X * side;
            for _ in 0..3 {
                let at = seen.pos + out * 0.85 + seen.rot * Vec3::NEG_Z * between(-0.6, 1.7) - up * 0.25;
                let vel = seen.vel * between(0.55, 0.85) + out * between(4.0, 12.0) * quick + Vec3::Y * between(2.5, 8.5) * quick;
                let mut one = puff(at, vel, (0.30, between(1.4, 3.2)), between(0.45, 1.0), LinearRgba::new(0.78, 0.86, 0.88, 0.42));
                one.fall = 17.0;
                one.drag = 1.3;
                bits.push(one);
                bits.push(line(at, vel * 1.05 + scatter(3.0), between(0.4, 0.9), 0.035, 19.0, now.sun.mix(&LinearRgba::WHITE, 0.6).with_alpha(0.55)));
            }
        }
    }
    let ice = car.on(Surface::Ice) as f32;
    if ice > 0.0 {
        let slide = (car.slip() as f32).abs() * 3.0 + if seen.brake { 0.6 } else { 0.12 };
        for i in 0..4 {
            if car.wheels[i].touching && fastrand::f32() < slide * quick {
                let at = wheel_contact(seen, seat, i) + up * 0.08;
                let vel = seen.vel * between(0.45, 0.85) + up * between(0.4, 2.6) + scatter(3.4);
                let mut one = puff(at, vel, (0.18, between(0.8, 2.0)), between(0.5, 1.3), LinearRgba::new(0.85, 0.93, 1.0, 0.30));
                one.fall = 3.0;
                bits.push(one);
                bits.push(line(at, vel + scatter(4.0) + up * 2.0, between(0.3, 0.8), 0.022, 12.0, LinearRgba::new(0.7, 1.1, 1.4, 0.8)));
            }
        }
    }
    if car.on(Surface::Gravel) + car.on(Surface::Dirt) > 0.0 {
        // Dust that hangs in the air behind the car, and stones off the tyres.
        let slide = quick * (0.35 + (car.slip() as f32).abs() * 2.2 + if seen.gas { 0.15 } else { 0.0 });
        for i in 0..4 {
            if !car.wheels[i].touching || fastrand::f32() > slide {
                continue;
            }
            let at = wheel_contact(seen, seat, i) + up * 0.10;
            let mut dust = puff(at, seen.vel * between(0.10, 0.35) + up * between(0.6, 2.2) + scatter(1.6), (0.40, between(2.0, 4.4)), between(0.8, 1.8), cloud(now).with_alpha(0.22));
            dust.fall = 0.2;
            bits.push(dust);
            bits.push(line(at, seen.vel * between(0.2, 0.6) + up * between(1.5, 5.0) + scatter(3.0), between(0.3, 0.7), 0.035, 19.0, (cloud(now) * 0.6).with_alpha(1.0)));
        }
    }
    if car.on(Surface::Deck) > 0.0 && fastrand::f32() < quick * 0.9 {
        // The magnets in the deck crackle under the wheels.
        let i = fastrand::usize(0..4);
        let tone = if now.mood == ASH { LinearRgba::rgb(9.0, 2.6, 0.5) } else { LinearRgba::rgb(0.8, 5.5, 8.0) };
        let vel = seen.vel * between(0.7, 1.0) + up * between(0.5, 4.0) + scatter(5.0);
        bits.push(line(wheel_contact(seen, seat, i) + up * 0.05, vel, between(0.10, 0.30), 0.03, 6.0, tone));
    }
    let around = seen.pos + seen.vel * 0.55 + scatter(46.0) * Vec3::new(1.0, 0.45, 1.0);
    if now.mood == ASH {
        let glow = between(3.0, 11.0);
        bits.push(line(around, Vec3::new(1.5, between(0.8, 3.4), 0.6) + scatter(2.5), between(1.2, 2.6), between(0.025, 0.06), -0.6, LinearRgba::rgb(glow, glow * 0.24, glow * 0.03)));
        if fastrand::f32() < 0.35 {
            bits.push(line(around + Vec3::Y * 6.0, Vec3::new(1.0, -1.1, 0.4) + scatter(1.4), 2.2, 0.10, 0.0, LinearRgba::new(0.10, 0.09, 0.09, 0.7)));
        }
    } else if now.mood == NIGHT {
        for _ in 0..2 {
            let at = seen.pos + seen.vel * 0.55 + scatter(46.0) * Vec3::new(1.0, 0.45, 1.0) + Vec3::Y * 5.0;
            bits.push(line(at, Vec3::new(0.9, -1.5, 0.5) + scatter(1.0), 2.2, between(0.02, 0.045), 0.0, LinearRgba::new(0.50, 0.58, 0.66, 0.8)));
        }
    }
}

/// Leaves and dust that a strong wind drives over the road.
fn blown(seen: &Seen, now: &Now, air: &Air, bits: &mut Vec<Bit>) {
    const LEAVES: [LinearRgba; 4] =
        [LinearRgba::new(0.42, 0.20, 0.04, 1.0), LinearRgba::new(0.30, 0.10, 0.03, 1.0), LinearRgba::new(0.20, 0.22, 0.05, 1.0), LinearRgba::new(0.46, 0.33, 0.08, 1.0)];
    let wind = air.wind();
    let hard = smoothstep(0.30, 0.95, wind.length());
    if hard <= 0.0 || air.sky.snow > 0.0 {
        return;
    }
    let light = 0.35 + 0.65 * air.shine();
    let near = |bits: &mut Vec<Bit>, mut one: Bit| {
        one.pos += seen.pos + seen.vel * 0.9 - wind * 16.0;
        bits.push(one);
    };
    for _ in 0..(hard * 2.0 + fastrand::f32()) as usize {
        let size = between(0.08, 0.20);
        let at = scatter(1.0) * Vec3::new(60.0, 7.0, 60.0) + Vec3::Y * 2.6;
        let vel = wind * between(11.0, 21.0) + scatter(5.0);
        let color = LEAVES[fastrand::usize(0..4)] * light;
        near(bits, Bit {
            look: Look::Paper(scatter(1.0).normalize_or(Vec3::X), between(1.2, 1.9)),
            fall: 0.8,
            drag: 0.5,
            ..puff(at, vel, (size, size), between(1.6, 3.0), color.with_alpha(1.0))
        });
    }
    if air.sky.film < 0.1 && fastrand::f32() < hard * 0.5 {
        let at = scatter(1.0) * Vec3::new(56.0, 0.8, 56.0);
        near(bits, Bit { fall: 0.0, drag: 0.3, ..puff(at, wind * between(13.0, 20.0), (1.2, between(3.0, 5.5)), between(0.9, 1.8), (cloud(now) * light).with_alpha(0.20)) });
    }
}

/// Water that the wheels throw up: drops off the tyres, a mist that hangs behind the car, and sheets to both sides where
/// it stands deep.
fn spray(seat: &Seat, seen: &Seen, now: &Now, bits: &mut Vec<Bit>) {
    let car = &seat.race.car;
    let fast = smoothstep(9.0, 52.0, seen.speed);
    if fast <= 0.0 {
        return;
    }
    let (up, right) = (seen.rot * Vec3::Y, seen.rot * Vec3::X);
    let shine = LinearRgba::new(0.84, 0.90, 0.95, 1.0);
    for i in 0..4 {
        let wheel = &car.wheels[i];
        if !wheel.touching || wheel.soft {
            continue;
        }
        let film = if wheel.wet > 0.0 { wheel.wet as f32 } else { now.wet }.max(car.on(Surface::Wet) as f32);
        if film < 0.12 {
            continue;
        }
        let side = if WHEELS[i].x < 0.0 { -1.0 } else { 1.0 };
        let at = wheel_contact(seen, seat, i) - seen.vel * fastrand::f32() / 60.0;
        let much = film * fast;
        if i > 1 {
            // The mist drops back slowly, so it stands behind the car like a sail.
            for _ in 0..2 {
                let vel = seen.vel * between(0.30, 0.72) + up * between(0.6, 3.4) + right * side * between(-0.4, 1.6) + scatter(1.6);
                let mut one = puff(at + up * 0.18 + scatter(0.3), vel, (0.35, between(1.6, 3.6)), between(0.6, 1.6), shine.with_alpha(between(0.10, 0.24) * much));
                one.fall = 2.2;
                one.drag = 1.7;
                bits.push(one);
            }
        }
        for _ in 0..2 {
            if fastrand::f32() < much {
                let vel = seen.vel * between(0.55, 0.92) + up * between(0.8, 5.2) + right * side * between(-0.3, 2.4) + scatter(1.4);
                bits.push(Bit {
                    look: Look::Line(0.014),
                    size: (between(0.012, 0.028), 0.010),
                    fall: 13.0,
                    drag: 0.9,
                    ..puff(at + up * between(0.05, 0.35), vel, (0.02, 0.01), between(0.18, 0.42), shine.with_alpha(0.42 * much))
                });
            }
        }
        let deep = wheel.pool as f32 * smoothstep(12.0, 40.0, seen.speed);
        if deep > 0.12 {
            for _ in 0..3 {
                let out = right * side;
                let vel = seen.vel * between(0.62, 0.90) + out * between(2.5, 9.0) * deep + up * between(1.4, 5.4) * deep;
                let mut one = puff(at + out * 0.25 + up * 0.1, vel, (0.22, between(1.0, 2.3)), between(0.30, 0.70), shine.with_alpha(0.34 * deep));
                one.fall = 13.0;
                one.drag = 1.2;
                bits.push(one);
                bits.push(Bit {
                    look: Look::Line(0.018),
                    size: (0.030, 0.012),
                    fall: 15.0,
                    drag: 0.8,
                    ..puff(at + up * 0.1, vel * 1.04 + scatter(2.4), (0.03, 0.01), between(0.25, 0.65), shine.with_alpha(0.55 * deep))
                });
            }
        }
    }
}

/// Bright bits of metal that fly off a surface with this normal.
fn sparks(count: usize, at: Vec3, off: Vec3, seen: &Seen, now: &Now, bits: &mut Vec<Bit>) {
    for _ in 0..count {
        // Most of them keep up with the car for a moment, or they would be behind the eye before you see them.
        let vel = seen.vel * between(0.55, 1.05) + off * between(0.5, 8.0) + Vec3::Y * between(0.0, 6.0) + scatter(6.0);
        bits.push(Bit {
            look: Look::Line(0.030),
            pos: at + off * 0.05,
            vel,
            age: 0.0,
            life: between(0.2, 0.8),
            size: (between(0.018, 0.042), 0.010),
            turn: 0.0,
            fall: 16.0,
            drag: 0.8,
            color: LinearRgba::new(12.0, 4.6, 1.0, 1.0) * (0.6 + now.lamps * 0.25),
            only: None,
            floor: None,
            node: None,
        });
    }
}

/// From the place of a knock towards the car, across the way it goes.
fn knocked_off(seen: &Seen) -> Vec3 {
    let along = seen.vel.normalize_or(seen.rot * Vec3::NEG_Z);
    let to = seen.pos - seen.hit_at;
    (to - along * to.dot(along)).normalize_or(seen.rot * Vec3::Y)
}

fn emit_one(
    rounds: usize,
    seat: &Seat,
    seen: &Seen,
    now: &Now,
    bits: &mut Vec<Bit>,
    splash: bool,
    rubs: &mut (f32, Vec3),
) {
    let car = &seat.race.car;
    let up = seen.rot * Vec3::Y;
    let white = |a: f32| LinearRgba::new(0.80, 0.80, 0.82, a);

    // Sparks of light from the lamps of a pad, thrown back past the wheels.
    if car.boost > 0.5 {
        for side in [-1.0, 1.0].into_iter().cycle().take(rounds.min(4) * 2) {
            let pos = seen.pos + seen.rot * Vec3::new(side * between(0.8, 1.5), -0.40, between(-1.6, 1.8));
            let vel = seen.vel * between(0.55, 0.85) + up * between(0.6, 2.6) + scatter(1.2);
            let color = LinearRgba::new(6.0, 2.7, 0.5, 1.0) * (0.6 + now.lamps * 0.2);
            bits.push(Bit { look: Look::Line(0.035), size: (0.035, 0.008), fall: 2.0, ..puff(pos, vel, (0.035, 0.008), between(0.2, 0.45), color) });
        }
    }

    // Smoke grows with how far the car slides and how hard the tyres rub.
    let rub = car.drift as f32 * smoothstep(6.0, 22.0, seen.speed) * (0.45 + (car.slip() as f32).abs() * 2.2).min(1.4);
    for _ in 0..rounds {
        for i in [2, 3] {
            if !car.wheels[i].touching {
                continue;
            }
            let slide = car.drift as f32;
            // Spread over the way since the last one, or fast smoke turns into a string of beads.
            let at = wheel_contact(seen, seat, i) - seen.vel * fastrand::f32() / 60.0 + scatter(0.25);
            if car.wheels[i].soft {
                if fastrand::f32() < seen.speed / 26.0 {
                    let vel = seen.vel * between(0.25, 0.6) + up * between(0.8, 3.2 + slide * 2.0) + scatter(2.6);
                    let mut one = puff(at + up * 0.15, vel, (0.45, between(1.6, 3.4) + slide * 1.6), between(0.6, 1.3) + slide * 0.5, cloud(now).with_alpha(0.42 + slide * 0.12));
                    one.fall = 2.0;
                    bits.push(one);
                }
                continue;
            }
            if fastrand::f32() < rub * 1.7 {
                // The car drags its smoke along, or it would be past the eye before you see it. All of it goes about as
                // fast, so it stays one cloud.
                let vel = seen.vel * between(0.68, 0.78) + up * between(0.3, 1.3) + scatter(1.8);
                let mut one = puff(at + up * 0.20, vel, (0.85, between(3.4, 5.4)), between(1.0, 1.8), white(0.40 * rub.min(1.0)));
                one.fall = -0.5;
                one.drag = 1.7;
                bits.push(one);
            }
            // The spinning tyre throws a dense jet out of its arch, against the way it slides.
            if seen.gas && fastrand::f32() < rub * 1.3 {
                let out = (seen.rot * Vec3::X).dot(seen.vel).signum() * (seen.rot * Vec3::X);
                let vel = seen.vel * between(0.55, 0.75) - out * between(0.5, 3.5) + up * between(1.0, 3.2) + scatter(1.2);
                bits.push(puff(at + up * 0.10, vel, (0.28, between(0.9, 1.5)), between(0.22, 0.45), white(0.62 * rub.min(1.0))));
            }
        }
        spray(seat, seen, now, bits);
        special(seat, seen, now, bits);
    }

    // The car touches a wall only in some of the frames. What flies off goes on in between.
    if seen.hit > 0.25 {
        *rubs = (0.14, seen.rot.inverse() * (seen.hit_at - seen.pos));
    }
    if rubs.0 > 0.0 {
        let at = seen.pos + seen.rot * rubs.1;
        for _ in 0..rounds {
            rubs.0 -= 1.0 / 60.0;
            if matches!(car.hit_on, Struck::Land) {
                // Earth and rock turn to dust.
                for _ in 0..2 {
                    if fastrand::f32() < smoothstep(3.0, 18.0, seen.speed) {
                        let vel = seen.vel * between(0.55, 0.80) + Vec3::Y * between(0.6, 2.6) + scatter(2.6);
                        bits.push(puff(at + scatter(0.9), vel, (0.55, between(1.8, 3.6)), between(0.7, 1.4), (cloud(now) * 1.15).with_alpha(0.42)));
                    }
                }
            } else {
                sparks((smoothstep(8.0, 30.0, seen.speed) * 2.5 + fastrand::f32()) as usize, at, knocked_off(seen), seen, now, bits);
            }
        }
    }
    if seen.hit > 0.25 {
        let off = knocked_off(seen);
        // A stream while it rubs along, a burst when it hits.
        let burst = if seen.hit > 1.5 { 12.0 + seen.hit * 5.0 } else { 0.0 };
        let land = matches!(car.hit_on, Struck::Land);
        let metal = if land { 0.4 } else { 1.0 };
        sparks((burst * metal).min(90.0) as usize, seen.hit_at, off, seen, now, bits);
        if seen.hit > 4.0 && off.dot(up) < 0.7 {
            let hard = (seen.hit / 20.0).min(1.0);
            for _ in 0..(5.0 + hard * 9.0) as usize {
                let vel = seen.vel * between(0.6, 0.95) + off * between(1.0, 5.0) + Vec3::Y * between(1.0, 6.0) + scatter(4.0);
                let color = if land { cloud(now).with_alpha(0.40) } else { white(0.34) };
                bits.push(puff(seen.hit_at, vel, (0.4, between(1.2, 2.6)), between(0.4, 1.0), color));
            }
        }
    }
    // Dust where the wheels come down after a jump, thrown out to all sides.
    if seen.landed > 1.5 {
        let ground = if car.soft() > 0.0 { cloud(now).with_alpha(0.45) } else { white(0.36) };
        for i in 0..(10.0 + seen.landed * 3.5).min(44.0) as usize {
            let out = scatter(2.0);
            let out = (out - up * out.dot(up)).normalize_or(up) * between(2.0, 5.0 + seen.landed * 0.6);
            let vel = seen.vel * between(0.7, 0.98) + out + up * between(0.4, 2.0);
            let at = wheel_contact(seen, seat, i % 4) + up * 0.35;
            let mut one = puff(at, vel, (0.5, between(1.6, 3.2)), between(0.5, 1.1), ground);
            one.drag = 1.4;
            bits.push(one);
        }
    }
    if splash {
        let at = Vec3::new(seen.pos.x, 0.2, seen.pos.z);
        for i in 0..90 {
            let high = if i < 45 { between(6.0, 17.0) } else { between(1.0, 5.0) };
            let out = scatter(if i < 45 { 6.0 } else { 17.0 }).with_y(0.0);
            let mut one = puff(at + out * 0.12, out + Vec3::Y * high + seen.vel.with_y(0.0) * 0.12, (0.5, between(1.6, 3.6)), between(0.8, 1.7), white(0.55));
            one.fall = 18.0;
            one.drag = 0.7;
            bits.push(one);
        }
    }
}

/// The most bits there are at once, for each step of the smoke setting.
const MOST: [usize; 3] = [450, 900, 1800];

fn fly(time: Res<Time>, air: Res<Air>, settings: Res<Settings>, library: Res<Library>, mut bits: ResMut<Bits>) {
    let dt = time.delta_secs();
    let nodes = library.current().map_or(&[][..], |e| &e.track.nodes[..]);
    let wind = if air.kind.is_some() { air.wind() * 13.0 } else { Vec3::ZERO };
    bits.0.retain_mut(|b| {
        b.age += dt;
        b.vel = wind + (b.vel - wind) * (-b.drag * dt).exp();
        b.vel.y -= b.fall * dt;
        b.pos += b.vel * dt;
        if let Look::Puff(_, speed) = b.look {
            b.turn += speed * dt;
        }
        // It drifts along the road from node to node.
        if let Some(at) = &mut b.node {
            for _ in 0..12 {
                let Some(next) = nodes.get(*at + 1) else { break };
                if (b.pos.as_dvec3() - next.pos).dot(next.fwd) < 0.0 {
                    break;
                }
                *at += 1;
            }
        }
        b.age < b.life
    });
    // The first ones are the farthest away, because they were sorted for the last picture.
    let over = bits.0.len().saturating_sub(MOST[settings.graphics().smoke]);
    bits.0.drain(..over);
}

fn trail(time: Res<Time>, seats: Query<(&Seat, &Seen)>, mut trails: ResMut<Trails>) {
    let dt = time.delta_secs();
    for (no, line) in trails.0.iter_mut().enumerate() {
        for point in line.iter_mut() {
            point.1 += dt;
        }
        line.retain(|point| point.1 < TRAIL);
        let Some((seat, seen)) = seats.iter().find(|(s, _)| s.no == no) else {
            line.clear();
            continue;
        };
        let car = &seat.race.car;
        let strong = (car.boost as f32 * 3.0).min(1.0);
        if strong <= 0.0 && line.is_empty() {
            continue;
        }
        let ends = [-1.0, 1.0].map(|s| seen.pos + seen.rot * (crate::car_model::LAMP[seat.car] * Vec3::new(s, 1.0, 1.0)));
        // A respawn is no line.
        if line.back().is_some_and(|last| last.0[0].distance(ends[0]) > 8.0) {
            line.clear();
        }
        line.push_back((ends, 0.0, strong));
    }
}

fn draw(
    eyes: Query<(&Eye, &GlobalTransform)>,
    now: Res<Now>,
    seats: Query<(&Seat, &Seen)>,
    mut bits: ResMut<Bits>,
    trails: Res<Trails>,
    mut views: Query<(&BitsView, &Mesh3d, &mut Aabb)>,
    reel: Option<Res<Reel>>,
    library: Res<Library>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut empty: Local<bool>,
) {
    let nothing = bits.0.is_empty() && trails.0.iter().all(VecDeque::is_empty);
    if nothing && *empty {
        return;
    }
    *empty = nothing;
    let nodes = library.current().map_or(&[][..], |e| &e.track.nodes[..]);
    for (eye, camera) in &eyes {
        let Some((_, seen)) = seats.iter().find(|(s, _)| s.no == eye.0) else { continue };
        let Some((_, view, mut place)) = views.iter_mut().find(|(v, ..)| v.0 == eye.0) else { continue };
        // What you see through is drawn from far to near by this place. Smoke comes last, or the shade of the car and the
        // tyre marks lie on it.
        place.center = (camera.translation() + camera.back() * 600.0).into();
        if let Some(mut mesh) = meshes.get_mut(&view.0) {
            let with = if reel.as_ref().is_some_and(|r| !r.view(r.step()).rides) { Vec3::ZERO } else { seen.vel * 0.9 };
            *mesh = bits_mesh(&mut bits, &trails, nodes, eye.0, camera.translation(), with, &now);
        }
    }
}

fn bits_mesh(bits: &mut Bits, trails: &Trails, nodes: &[Node], no: usize, eye: Vec3, eye_vel: Vec3, now: &Now) -> Mesh {
    bits.0.sort_by(|a, b| b.pos.distance_squared(eye).total_cmp(&a.pos.distance_squared(eye)));
    let mut net = Net::default();
    let red = LinearRgba::rgb(3.2, 0.26, 0.10) * (0.6 + now.lamps * 0.08);
    for line in &trails.0 {
        for (a, b) in line.iter().zip(line.iter().skip(1)) {
            for side in 0..2 {
                let row = |p: &([Vec3; 2], f32, f32)| {
                    let old = p.1 / TRAIL;
                    let across = (b.0[side] - a.0[side]).cross(p.0[side] - eye).normalize_or(Vec3::Y) * 0.036 * (1.0 - old);
                    (p.0[side] - across, p.0[side] + across, red.with_alpha((1.0 - old).powi(2) * p.2 * 0.26))
                };
                let (from, to) = (row(a), row(b));
                net.quad(
                    [to.0, to.1, from.1, from.0],
                    Vec3::Z,
                    [to.2, to.2, from.2, from.2],
                    [Vec2::new(0.0, 0.5), Vec2::new(1.0, 0.5), Vec2::new(1.0, 0.5), Vec2::new(0.0, 0.5)],
                );
            }
        }
    }
    for b in bits.0.iter().filter(|b| b.only.is_none_or(|only| only == no)) {
        let t = b.age / b.life;
        // Quick to open up, slow to thin out.
        let size = b.size.0 + (b.size.1 - b.size.0) * (1.0 - (1.0 - t) * (1.0 - t));
        let to = (b.pos - eye).normalize_or(Vec3::NEG_Z);
        match b.look {
            Look::Puff(kind, _) => {
                let right = to.cross(Vec3::Y).normalize_or(Vec3::X);
                let high = right.cross(to);
                let (s, c) = b.turn.sin_cos();
                let (x, y) = (right * c + high * s, high * c - right * s);
                let light = Vec2::new(now.sun_dir.dot(x), now.sun_dir.dot(y)).normalize_or(Vec2::Y).extend(0.0);
                let fade = (t * 22.0).min(1.0) * (1.0 - t) * (1.0 - t * 0.4);
                let color = b.color.with_alpha(b.color.alpha * fade);
                let (u0, u1) = (kind as f32 / 4.0 + 0.004, (kind + 1) as f32 / 4.0 - 0.004);
                let h = size / 2.0;
                let ends = [b.pos - x * h - y * h, b.pos + x * h - y * h, b.pos + x * h + y * h, b.pos - x * h + y * h];
                net.quad(ends, light, [color; 4], [Vec2::new(u0, 1.0), Vec2::new(u1, 1.0), Vec2::new(u1, 0.0), Vec2::new(u0, 0.0)]);
                // Kilometres over its road, small enough not to change the light.
                let from = net.normal.len() - 4;
                for (normal, end) in net.normal[from..].iter_mut().zip(ends) {
                    normal[2] = b.floor.map_or(0.1, |(up, high)| (up.dot(end) - high) / 1000.0);
                }
                if let Some(n) = b.node.and_then(|at| nodes.get(at)) {
                    for (wall, end) in net.walls[from..].iter_mut().zip(ends) {
                        *wall = beside(n, end).to_array();
                    }
                }
            }
            Look::Line(long) => {
                // As long as it smears past the eye.
                let seen_vel = b.vel - eye_vel;
                let along = seen_vel.normalize_or(Vec3::Y);
                let side = along.cross(to).normalize_or(Vec3::X) * size * 0.5;
                let half = along * (seen_vel.length() * long * 0.5).max(size);
                let color = b.color.with_alpha(b.color.alpha * (1.0 - t * t) * (t * 8.0).min(1.0));
                net.quad(
                    [b.pos - half - side, b.pos - half + side, b.pos + half + side, b.pos + half - side],
                    Vec3::Z,
                    [color; 4],
                    [Vec2::ZERO, Vec2::X, Vec2::ONE, Vec2::Y],
                );
            }
            Look::Paper(axis, long) => {
                let turn = Quat::from_axis_angle(axis, b.turn + b.age * 11.0);
                let (x, y) = (turn * axis.any_orthonormal_vector() * size * 0.5, turn * axis * size * long * 0.5);
                let shine = (turn * axis.any_orthonormal_vector().cross(axis)).dot(now.sun_dir).abs();
                let color = b.color.with_alpha(b.color.alpha * ((1.0 - t) * 5.0).min(1.0));
                net.quad([b.pos - x - y, b.pos + x - y, b.pos + x + y, b.pos - x + y], Vec3::new(shine, 0.0, -1.0), [color; 4], [Vec2::ZERO; 4]);
            }
        }
    }
    net.mesh()
}

/// Loose quads that are drawn as one thing.
#[derive(Default)]
struct Net {
    pos: Vec<[f32; 3]>,
    normal: Vec<[f32; 3]>,
    color: Vec<[f32; 4]>,
    uv: Vec<[f32; 2]>,
    /// What `beside` says.
    walls: Vec<[f32; 2]>,
}

impl Net {
    fn quad(&mut self, p: [Vec3; 4], normal: Vec3, color: [LinearRgba; 4], uv: [Vec2; 4]) {
        for i in 0..4 {
            self.pos.push(p[i].to_array());
            self.normal.push(normal.to_array());
            self.color.push(color[i].to_f32_array());
            self.uv.push(uv[i].to_array());
            self.walls.push([9.0; 2]);
        }
    }

    fn mesh(mut self) -> Mesh {
        if self.pos.is_empty() {
            // The renderer wants at least one face.
            self.quad([Vec3::Y * -50.0; 4], Vec3::Y, [LinearRgba::NONE; 4], [Vec2::ZERO; 4]);
        }
        let index = (0..self.pos.len() as u32 / 4).flat_map(|q| [0, 1, 2, 0, 2, 3].map(|k| q * 4 + k)).collect();
        Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::default())
            .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, self.pos)
            .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, self.normal)
            .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, self.color)
            .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, self.uv)
            .with_inserted_attribute(Mesh::ATTRIBUTE_UV_1, self.walls)
            .with_inserted_indices(Indices::U32(index))
    }
}
