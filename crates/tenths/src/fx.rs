//! Smoke, sparks, spray, streaks of air and the marks tyres leave.

use std::collections::VecDeque;

use bevy::asset::{RenderAssetUsages, uuid_handle};
use bevy::camera::visibility::{NoFrustumCulling, RenderLayers};
use bevy::light::NotShadowCaster;
use bevy::mesh::{Indices, PrimitiveTopology};
use bevy::prelude::*;
use bevy::render::render_resource::AsBindGroup;
use bevy::shader::ShaderRef;
use tenths_sim::Event;
use tenths_sim::car::{GRAVITY, RIDE, WHEELS};

use crate::camera::Eye;
use crate::game::{Happened, Screen, Seat, Seen, TrackChanged};
use crate::noise::smoothstep;
use crate::sky::add_shader;
use crate::textures;
use crate::world::{Now, SEATS};

const MARKS: usize = 900;
const SHADER: Handle<Shader> = uuid_handle!("53a1de0c-1a53-4f0e-8a61-9f2f6a3c7e44");

pub struct FxPlugin;

impl Plugin for FxPlugin {
    fn build(&self, app: &mut App) {
        add_shader(app, &SHADER, include_str!("fx.wesl"), "tenths/fx.wesl");
        app.add_plugins(MaterialPlugin::<Smoke>::default())
            .init_resource::<Marks>()
            .init_resource::<Bits>()
            .init_resource::<Trails>()
            .add_systems(Startup, setup)
            .add_systems(Update, ((emit, fly, trail, draw).chain(), mark_road, wipe_marks, match_light));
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
}

impl Material for Smoke {
    fn fragment_shader() -> ShaderRef {
        SHADER.into()
    }

    fn alpha_mode(&self) -> AlphaMode {
        AlphaMode::Blend
    }

    fn enable_shadows() -> bool {
        false
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Look {
    /// One of the four pictures of smoke, and how fast it turns.
    Puff(usize, f32),
    /// A line of light, this long for each metre per second it is seen to move.
    Line(f32),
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
}

#[derive(Resource, Default)]
struct Bits(Vec<Bit>);

/// Lines of light that the ends of the tail lamps leave when something pushes the car: place of both, age, strength.
#[derive(Resource, Default)]
struct Trails([VecDeque<([Vec3; 2], f32, f32)>; SEATS]);

const TRAIL: f32 = 0.34;

/// Bits face the eye that looks at them, so every view has its own.
#[derive(Component)]
struct BitsView(usize);

#[derive(Component)]
struct MarksView;

#[derive(Clone, Copy)]
struct Print {
    left: Vec3,
    right: Vec3,
    dark: f32,
}

#[derive(Resource, Default)]
struct Marks {
    pieces: VecDeque<(Print, Print)>,
    /// The rear wheels' prints where they last were.
    last: [[Option<Print>; 2]; SEATS],
}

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
    });
    for no in 0..SEATS {
        commands.spawn((
            BitsView(no),
            Mesh3d(meshes.add(Net::default().mesh())),
            MeshMaterial3d(smoke.clone()),
            RenderLayers::layer(no + 1),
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

fn wheel_contact(seen: &Seen, seat: &Seat, i: usize) -> Vec3 {
    let mount = WHEELS[i].as_vec3();
    let down = RIDE + GRAVITY / (4.0 * 62.0) - seat.race.car.wheels[i].squeeze;
    seen.pos + seen.rot * (mount - Vec3::Y * down as f32)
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
    }
}

fn emit(
    time: Res<Time>,
    screen: Res<State<Screen>>,
    seats: Query<(&Seat, &Seen)>,
    now: Res<Now>,
    mut bits: ResMut<Bits>,
    mut happened: MessageReader<Happened>,
    mut due: Local<f32>,
    mut flown: Local<[f32; SEATS]>,
) {
    *due += time.delta_secs() * 60.0;
    let rounds = *due as usize;
    *due -= rounds as f32;
    let happened: Vec<Happened> = happened.read().copied().collect();
    let racing = matches!(screen.get(), Screen::Race | Screen::Party);
    for (seat, seen) in &seats {
        let splash = happened.iter().any(|h| h.0 == seat.no && h.1 == Event::Splash);
        emit_one(rounds, racing, seat, seen, &now, &mut bits.0, splash, &mut flown[seat.no]);
    }
}

fn emit_one(
    rounds: usize,
    racing: bool,
    seat: &Seat,
    seen: &Seen,
    now: &Now,
    bits: &mut Vec<Bit>,
    splash: bool,
    flown: &mut f32,
) {
    let car = &seat.race.car;
    let up = seen.rot * Vec3::Y;
    let white = |a: f32| LinearRgba::new(0.80, 0.80, 0.82, a);

    // Smoke grows with how far the car slides and how hard the tyres rub.
    let rub = car.drift as f32 * smoothstep(6.0, 22.0, seen.speed) * (0.45 + (car.slip() as f32).abs() * 2.2).min(1.4);
    for _ in 0..rounds {
        for i in [2, 3] {
            if !car.wheels[i].touching {
                continue;
            }
            // Spread over the way since the last one, or fast smoke turns into a string of beads.
            let at = wheel_contact(seen, seat, i) - seen.vel * fastrand::f32() / 60.0 + scatter(0.25);
            if car.wheels[i].soft {
                if fastrand::f32() < seen.speed / 26.0 {
                    let vel = seen.vel * between(0.25, 0.6) + up * between(0.8, 3.2) + scatter(2.6);
                    let mut one = puff(at + up * 0.15, vel, (0.45, between(1.6, 3.4)), between(0.6, 1.3), now.dust.with_alpha(0.42));
                    one.fall = 2.0;
                    bits.push(one);
                }
                continue;
            }
            if fastrand::f32() < rub * 1.7 {
                // The car drags its smoke along, or it would be past the eye before you see it.
                let vel = seen.vel * between(0.45, 0.85) + up * between(0.3, 1.6) + scatter(2.6);
                let mut one = puff(at + up * 0.15, vel, (0.55, between(1.9, 3.6)), between(0.7, 1.4), white(0.44 * rub.min(1.0)));
                one.fall = -0.5;
                bits.push(one);
            }
            if now.wet > 0.4 && seen.speed > 14.0 && fastrand::f32() < seen.speed / 60.0 {
                let vel = seen.vel * between(0.35, 0.65) + up * between(1.0, 3.6) + scatter(2.0);
                let mut one = puff(at + up * 0.1, vel, (0.25, between(0.9, 1.8)), between(0.25, 0.55), white(0.16 * now.wet));
                one.fall = 7.0;
                bits.push(one);
            }
        }
        let quick = car.boost > 0.0 || seen.speed > 62.0 && fastrand::f32() < 0.4;
        if quick && racing {
            let ahead = seen.vel.normalize_or(seen.rot * Vec3::NEG_Z);
            let a = fastrand::f32() * std::f32::consts::TAU;
            let out = seen.rot * Vec3::new(a.cos(), a.sin().abs(), 0.0) * between(5.0, 10.0);
            let light = 0.6 + now.lamps * 0.06;
            bits.push(Bit {
                look: Look::Line(0.055),
                pos: seen.pos + ahead * 34.0 + out,
                vel: -ahead * 2.0,
                age: 0.0,
                life: 0.5,
                size: (0.014, 0.014),
                turn: 0.0,
                fall: 0.0,
                drag: 0.0,
                color: LinearRgba::new(light, light, light, 0.20),
                only: Some(seat.no),
            });
        }
    }

    if seen.hit > 1.5 {
        for _ in 0..(seen.hit * 2.5).min(46.0) as usize {
            bits.push(Bit {
                look: Look::Line(0.028),
                pos: seen.hit_at,
                vel: seen.vel * between(0.35, 0.95) + up * between(0.5, 4.5) + scatter(9.0),
                age: 0.0,
                life: between(0.25, 0.75),
                size: (between(0.018, 0.04), 0.008),
                turn: 0.0,
                fall: 15.0,
                drag: 0.8,
                color: LinearRgba::new(9.0, 3.6, 0.8, 1.0) * (0.5 + now.lamps * 0.25),
                only: None,
            });
        }
        bits.push(puff(seen.hit_at, seen.vel * 0.3 + up, (0.3, 1.5), 0.5, white(0.22)));
    }
    // Dust where the wheels come down after a jump.
    if car.grounded() == 0 {
        *flown = car.air_time as f32;
    } else if *flown > 0.0 {
        if *flown > 0.35 {
            for i in 0..20 {
                let out = scatter(9.0);
                let vel = seen.vel * 0.45 + (out - up * out.dot(up)) + up * between(0.2, 1.4);
                bits.push(puff(wheel_contact(seen, seat, i % 4), vel, (0.4, between(1.4, 2.4)), between(0.4, 0.9), white(0.26)));
            }
        }
        *flown = 0.0;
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

fn fly(time: Res<Time>, mut bits: ResMut<Bits>) {
    let dt = time.delta_secs();
    bits.0.retain_mut(|b| {
        b.age += dt;
        b.vel *= (-b.drag * dt).exp();
        b.vel.y -= b.fall * dt;
        b.pos += b.vel * dt;
        if let Look::Puff(_, speed) = b.look {
            b.turn += speed * dt;
        }
        b.age < b.life
    });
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
        let strong = (car.boost as f32 * 3.0).min(1.0).max(car.shove as f32 * 0.5);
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
    views: Query<(&BitsView, &Mesh3d)>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut empty: Local<bool>,
) {
    let nothing = bits.0.is_empty() && trails.0.iter().all(VecDeque::is_empty);
    if nothing && *empty {
        return;
    }
    *empty = nothing;
    for (eye, camera) in &eyes {
        let Some((_, seen)) = seats.iter().find(|(s, _)| s.no == eye.0) else { continue };
        let Some((_, view)) = views.iter().find(|(v, _)| v.0 == eye.0) else { continue };
        if let Some(mut mesh) = meshes.get_mut(&view.0) {
            *mesh = bits_mesh(&mut bits, &trails, eye.0, camera.translation(), seen, &now);
        }
    }
}

fn bits_mesh(bits: &mut Bits, trails: &Trails, no: usize, eye: Vec3, seen: &Seen, now: &Now) -> Mesh {
    bits.0.sort_by(|a, b| b.pos.distance_squared(eye).total_cmp(&a.pos.distance_squared(eye)));
    let mut net = Net::default();
    let red = LinearRgba::rgb(3.2, 0.26, 0.10) * (0.6 + now.lamps * 0.08);
    for line in &trails.0 {
        for (a, b) in line.iter().zip(line.iter().skip(1)) {
            for side in 0..2 {
                let row = |p: &([Vec3; 2], f32, f32)| {
                    let old = p.1 / TRAIL;
                    let across = (b.0[side] - a.0[side]).cross(p.0[side] - eye).normalize_or(Vec3::Y) * 0.028 * (1.0 - old * 0.6);
                    (p.0[side] - across, p.0[side] + across, red.with_alpha((1.0 - old).powi(2) * p.2 * 0.5))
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
                let light = Vec3::new(now.sun_dir.dot(x), now.sun_dir.dot(y), 0.0);
                let fade = (t * 22.0).min(1.0) * (1.0 - t) * (1.0 - t * 0.4);
                let color = b.color.with_alpha(b.color.alpha * fade);
                let (u0, u1) = (kind as f32 / 4.0 + 0.004, (kind + 1) as f32 / 4.0 - 0.004);
                let h = size / 2.0;
                net.quad(
                    [b.pos - x * h - y * h, b.pos + x * h - y * h, b.pos + x * h + y * h, b.pos - x * h + y * h],
                    light,
                    [color; 4],
                    [Vec2::new(u0, 1.0), Vec2::new(u1, 1.0), Vec2::new(u1, 0.0), Vec2::new(u0, 0.0)],
                );
            }
            Look::Line(long) => {
                // As long as it smears past the eye.
                let seen_vel = b.vel - seen.vel * 0.9;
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
        }
    }
    net.mesh()
}

fn mark_road(
    seats: Query<(&Seat, &Seen)>,
    mut marks: ResMut<Marks>,
    view: Single<&Mesh3d, With<MarksView>>,
    mut meshes: ResMut<Assets<Mesh>>,
) {
    let mut changed = false;
    for (seat, seen) in &seats {
        changed |= mark_one(seat, seen, &mut marks);
    }
    while marks.pieces.len() > MARKS {
        marks.pieces.pop_front();
    }
    if changed && let Some(mut mesh) = meshes.get_mut(&view.0) {
        *mesh = marks_mesh(&marks);
    }
}

fn mark_one(seat: &Seat, seen: &Seen, marks: &mut Marks) -> bool {
    let car = &seat.race.car;
    let hard = if seen.brake { smoothstep(8.0, 25.0, seen.speed) * 0.45 } else { 0.0 };
    let dark = (car.drift as f32 * smoothstep(4.0, 14.0, seen.speed)).max(hard);
    let mut changed = false;
    for (slot, i) in [2usize, 3].into_iter().enumerate() {
        if !car.wheels[i].touching || car.wheels[i].soft || dark < 0.04 {
            marks.last[seat.no][slot] = None;
            continue;
        }
        let up = seen.rot * Vec3::Y;
        let at = wheel_contact(seen, seat, i) + up * 0.018;
        // Sideways the tyre draws a wider line.
        let wide = 0.13 + (car.slip() as f32).abs().min(0.6) * 0.10;
        let side = seen.vel.cross(up).normalize_or(seen.rot * Vec3::X) * wide;
        let print = Print { left: at - side, right: at + side, dark: dark * between(0.85, 1.0) };
        if let Some(last) = marks.last[seat.no][slot] {
            let moved = last.left.distance(print.left);
            if moved < 0.35 {
                continue;
            }
            // A longer step is a respawn, not a slide.
            if moved < 6.0 {
                marks.pieces.push_back((last, print));
                changed = true;
            }
        }
        marks.last[seat.no][slot] = Some(print);
    }
    changed
}

fn wipe_marks(
    mut changed: MessageReader<TrackChanged>,
    mut marks: ResMut<Marks>,
    mut bits: ResMut<Bits>,
    view: Single<&Mesh3d, With<MarksView>>,
    mut meshes: ResMut<Assets<Mesh>>,
) {
    if changed.read().last().is_some() {
        *marks = Marks::default();
        bits.0.clear();
        if let Some(mut mesh) = meshes.get_mut(&view.0) {
            *mesh = marks_mesh(&marks);
        }
    }
}

fn marks_mesh(marks: &Marks) -> Mesh {
    let mut net = Net::default();
    let rubber = |a: f32| LinearRgba::new(0.012, 0.012, 0.013, a);
    for (i, (a, b)) in marks.pieces.iter().enumerate() {
        // The oldest ones wear off before they go.
        let left = (i as f32 / 120.0 + (MARKS - marks.pieces.len()) as f32 / 60.0).min(1.0) * 0.72;
        let normal = (a.right - a.left).cross(b.left - a.left).normalize_or(Vec3::Y);
        let row = |p: &Print| [(0.0, 0.0), (0.22, 1.0), (0.78, 1.0), (1.0, 0.0)].map(|(t, on)| (p.left.lerp(p.right, t), rubber(on * p.dark * left)));
        let (near, far) = (row(a), row(b));
        for k in 0..3 {
            net.quad(
                [near[k].0, near[k + 1].0, far[k + 1].0, far[k].0],
                normal,
                [near[k].1, near[k + 1].1, far[k + 1].1, far[k].1],
                [Vec2::ZERO; 4],
            );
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
}

impl Net {
    fn quad(&mut self, p: [Vec3; 4], normal: Vec3, color: [LinearRgba; 4], uv: [Vec2; 4]) {
        for i in 0..4 {
            self.pos.push(p[i].to_array());
            self.normal.push(normal.to_array());
            self.color.push(color[i].to_f32_array());
            self.uv.push(uv[i].to_array());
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
            .with_inserted_indices(Indices::U32(index))
    }
}
