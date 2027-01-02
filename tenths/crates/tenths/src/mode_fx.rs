//! What the party games put into the world: the bomb, the ring of the one who is it, the gate behind the last car,
//! sparkles and bangs, and their sounds. It is all drawn as four meshes that are filled again in every frame.

mod bits;
mod models;

use bevy::asset::{RenderAssetUsages, uuid_handle};
use bevy::camera::visibility::{NoFrustumCulling, RenderLayers};
use bevy::light::NotShadowCaster;
use bevy::mesh::MeshVertexBufferLayoutRef;
use bevy::pbr::{MaterialPipeline, MaterialPipelineKey};
use bevy::prelude::*;
use bevy::render::render_resource::{AsBindGroup, RenderPipelineDescriptor, SpecializedMeshPipelineError};
use bevy::shader::ShaderRef;

use crate::game::{Drive, Screen, Seat, Seen};
use crate::library::Library;
use crate::modes::{Mode, Moment, Round};
use crate::party::{PLAYERS, Party, Phase};
use crate::shape::{Shape, rgb};
use crate::sky::add_shader;
use crate::sound::Loud;
use crate::synth::{Kind, Strike};
use crate::world::{Now, SEATS};

use bits::{Bits, Look};
use models::{Sheets, bomb, crown, floor, gate, lengths, pool, ring, roof};

/// Seconds the bomb flies from one car to the other.
const THROW: f32 = 0.35;
/// Seconds the ring takes to run over the car when the wheel moves on.
const SWEEP: f32 = 0.75;
const SHADER: Handle<Shader> = uuid_handle!("c4d27a51-6e0b-4b8a-9c3e-71f5b2a8de16");

pub struct ModeFxPlugin;

impl Plugin for ModeFxPlugin {
    fn build(&self, app: &mut App) {
        add_shader(app, &SHADER, include_str!("mode_fx.wesl"), "tenths/mode_fx.wesl");
        app.add_plugins(MaterialPlugin::<Shine>::default())
            .init_resource::<Round>()
            .add_message::<Moment>()
            .add_systems(Startup, setup)
            .add_systems(Update, (show, match_light));
    }
}

/// Smoke in the light of the track, or light that is added on top.
#[derive(Asset, AsBindGroup, TypePath, Debug, Clone)]
struct Shine {
    #[texture(0)]
    #[sampler(1)]
    air: Handle<Image>,
    #[uniform(2)]
    sun: LinearRgba,
    /// Where the sun is. In w 1 is smoke and 0 is light.
    #[uniform(3)]
    look: Vec4,
}

impl Material for Shine {
    fn fragment_shader() -> ShaderRef {
        SHADER.into()
    }

    fn alpha_mode(&self) -> AlphaMode {
        if self.look.w > 0.5 { AlphaMode::Blend } else { AlphaMode::Add }
    }

    /// After the water and the smoke of the tyres, and light after our own smoke.
    fn depth_bias(&self) -> f32 {
        if self.look.w > 0.5 { 205.0 } else { 210.0 }
    }

    fn enable_shadows() -> bool {
        false
    }

    /// Rings and sparks are seen from both sides.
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

#[derive(Component, Clone, Copy)]
enum Sheet {
    Solid,
    Smoke,
    Light,
    Burnt,
}

/// Floats over the car with this number.
#[derive(Component)]
struct Arrow(usize);

#[derive(Resource)]
struct Paints([Handle<StandardMaterial>; SEATS]);

#[derive(Default)]
struct Stage {
    round: u32,
    bits: Bits,
    /// The seat the bomb flies from, and for how long already.
    thrown: Option<(usize, f32)>,
    /// Counts the ticks of the bomb.
    beat: f32,
    /// How far along the track every node is, and the gate.
    lengths: Vec<f32>,
    gate: Option<f32>,
    /// The player who takes the wheel, and since when.
    sweep: Option<(usize, f32)>,
    left: f32,
}

fn setup(mut commands: Commands, mut meshes: ResMut<Assets<Mesh>>, mut materials: ResMut<Assets<StandardMaterial>>, mut shines: ResMut<Assets<Shine>>) {
    let sheet = |sheet: Sheet, meshes: &mut Assets<Mesh>| (sheet, Mesh3d(meshes.add(filled(Shape::default()))), NoFrustumCulling, NotShadowCaster, Visibility::Hidden);
    let solid = StandardMaterial { perceptual_roughness: 0.45, cull_mode: None, double_sided: true, ..default() };
    let burnt = StandardMaterial { unlit: true, alpha_mode: AlphaMode::Blend, depth_bias: 45.0, ..default() };
    for (kind, material) in [(Sheet::Solid, solid), (Sheet::Burnt, burnt)] {
        commands.spawn((sheet(kind, &mut meshes), MeshMaterial3d(materials.add(material))));
    }
    for (kind, w) in [(Sheet::Smoke, 1.0), (Sheet::Light, 0.0)] {
        let shine = Shine { air: Handle::default(), sun: LinearRgba::WHITE, look: Vec4::new(0.0, 1.0, 0.0, w) };
        commands.spawn((sheet(kind, &mut meshes), MeshMaterial3d(shines.add(shine))));
    }

    let mut arrow = Shape::default();
    arrow.lathe(Vec3::ZERO, Vec3::Y * 0.5, &[(0.0, 0.0), (1.0, 0.36), (1.0, 0.0)], 4, |k| LinearRgba::WHITE * if k == 2 { 0.7 } else { 1.0 });
    let arrow = meshes.add(arrow.mesh());
    let paints = PLAYERS.map(|color| materials.add(StandardMaterial { base_color: color, unlit: true, cull_mode: None, ..default() }));
    for no in 0..SEATS {
        commands.spawn((
            Arrow(no),
            Mesh3d(arrow.clone()),
            MeshMaterial3d(paints[no].clone()),
            RenderLayers::none(),
            NotShadowCaster,
            Transform::default(),
            Visibility::Hidden,
        ));
    }
    commands.insert_resource(Paints(paints));
}

fn match_light(now: Res<Now>, mut shines: ResMut<Assets<Shine>>) {
    if now.is_changed() {
        for (_, shine) in shines.iter_mut() {
            shine.air = now.air.clone();
            shine.sun = now.sun;
            shine.look = now.sun_dir.extend(shine.look.w);
        }
    }
}

fn filled(mut shape: Shape) -> Mesh {
    if shape.count() == 0 {
        // The renderer wants at least one face.
        shape.triangle([Vec3::Y * -50.0; 3], LinearRgba::NONE);
    }
    let mut mesh = shape.mesh();
    mesh.asset_usage = RenderAssetUsages::default();
    mesh
}

fn scatter(size: f32) -> Vec3 {
    Vec3::new(fastrand::f32() - 0.5, fastrand::f32() - 0.5, fastrand::f32() - 0.5) * size
}

fn between(from: f32, to: f32) -> f32 {
    from + (to - from) * fastrand::f32()
}

fn show(
    time: Res<Time>,
    screen: Res<State<Screen>>,
    (party, round): (Res<Party>, Res<Round>),
    (drive, library): (Option<Res<Drive>>, Res<Library>),
    seats: Query<(&Seat, &Seen)>,
    mut moments: MessageReader<Moment>,
    mut loud: MessageWriter<Loud>,
    mut meshes: ResMut<Assets<Mesh>>,
    paints: Res<Paints>,
    mut views: Query<(&Sheet, &Mesh3d, &mut Visibility), Without<Arrow>>,
    mut arrows: Query<(&Arrow, &mut Transform, &mut Visibility, &mut MeshMaterial3d<StandardMaterial>, &mut RenderLayers), Without<Sheet>>,
    mut stage: Local<Stage>,
) {
    let stage = &mut *stage;
    if *screen.get() != Screen::Party || round.mode == Mode::Race {
        moments.clear();
        *stage = Stage::default();
        for mut visible in views.iter_mut().map(|v| v.2).chain(arrows.iter_mut().map(|a| a.2)) {
            visible.set_if_neq(Visibility::Hidden);
        }
        return;
    }
    if stage.round != party.round {
        *stage = Stage { round: party.round, ..default() };
    }
    let dt = time.delta_secs().min(0.05);
    let now = time.elapsed_secs();
    let mut cars: [Option<(&Seat, &Seen)>; SEATS] = [None; SEATS];
    for (seat, seen) in &seats {
        cars[seat.no] = Some((seat, seen));
    }
    let car = |no: usize| cars.get(no).copied().flatten().map(|c| c.1);
    let paint = |no: usize| {
        let player = if round.mode == Mode::Relay { round.crew.get(round.driver) } else { party.racers.get(no) };
        player.copied().unwrap_or(no) % SEATS
    };
    let mut strike = |kind: Kind, how: f32, wait: f32| {
        loud.write(Loud(Strike { kind, loud: how, wait, pan: 0.0 }));
    };

    for moment in moments.read() {
        match *moment {
            Moment::Out(no) => {
                strike(Kind::Horn, 0.8, 0.0);
                if let Some(seen) = car(no) {
                    stage.bits.pieces(seen, PLAYERS[paint(no)].to_linear());
                    stage.bits.wave(seen, 10.0, 0.7, rgb(1.0, 0.24, 0.10) * 2.4);
                }
            }
            Moment::Passed(from, to) => {
                strike(Kind::Throw, 0.85, 0.0);
                if round.mode == Mode::Bomb {
                    stage.thrown = Some((from, 0.0));
                    if from == to {
                        stage.beat = 0.0;
                    }
                } else if let Some(seen) = car(to) {
                    stage.bits.wave(seen, 9.0, 0.6, rgb(1.0, 0.76, 0.08) * 2.6);
                }
            }
            Moment::Bang(no) => {
                strike(Kind::Blast, 1.0, 0.0);
                stage.thrown = None;
                if let Some((seat, seen)) = cars.get(no).copied().flatten() {
                    stage.bits.bang(seen, seat.race.car.grounded() > 1);
                }
            }
            Moment::Turn(player) => {
                for (i, pitch) in [523.3, 784.0].into_iter().enumerate() {
                    strike(Kind::Pluck(pitch), 0.7, i as f32 * 0.11);
                }
                stage.sweep = Some((player % SEATS, 0.0));
            }
        }
    }

    let live = party.phase != Phase::Results;
    let mut sheets = Sheets::default();

    if live && let Some(seen) = round.holder.and_then(car) {
        if round.mode == Mode::Tag {
            crown(&mut sheets.light, seen, now, round.safe > 0.0);
        } else {
            let near = 1.0 - (round.left / round.of.max(0.1)).clamp(0.0, 1.0);
            let before = stage.beat;
            stage.beat += dt * (1.2 + 7.5 * near.powi(3));
            if stage.beat.floor() > before.floor() {
                strike(Kind::Fuse(1.0 + 0.5 * near), 0.35 + 0.35 * near, 0.0);
            }
            let mut at = roof(seen);
            let mut rate = 45.0;
            if let Some((from, age)) = stage.thrown {
                let t = (age + dt) / THROW;
                stage.thrown = (t < 1.0).then_some((from, age + dt));
                rate = 160.0;
                if t >= 1.0 {
                    stage.bits.wave(seen, 7.0, 0.5, rgb(1.0, 0.16, 0.06) * 2.4);
                } else if round.holder == Some(from) {
                    // The first one gets it from the sky.
                    at += Vec3::Y * 12.0 * (1.0 - t * t);
                } else if let Some(giver) = car(from) {
                    at = roof(giver).lerp(at, t) + Vec3::Y * 2.4 * (t * std::f32::consts::PI).sin();
                }
            }
            let end = bomb(&mut sheets, seen, at, near, (1.0 - stage.beat.fract()).powi(2));
            if fastrand::f32() < dt * rate {
                let vel = seen.vel * 0.85 + scatter(5.0) + Vec3::Y * 2.0;
                stage.bits.throw(Look::Spark, end, vel, 0.05, between(0.15, 0.4), rgb(1.0, 0.68, 0.22) * 3.5);
            }
        }
    }

    if live && round.mode == Mode::Last {
        let track = drive.and_then(|d| library.entries[d.index].as_ref().map(|e| e.track.clone()));
        if let (Some(track), Some((no, seen))) = (track, round.last().and_then(|no| Some((no, car(no)?)))) {
            if stage.lengths.is_empty() {
                stage.lengths = lengths(&track);
            }
            let near = (round.cars[no].way as usize).min(track.nodes.len() - 1);
            let node = &track.nodes[near];
            let ahead = node.fwd.as_vec3();
            // It comes past the eye in the last seconds and is at the bumper when the clock is at zero.
            let want = stage.lengths[near] + (seen.pos - node.pos.as_vec3()).dot(ahead) - 2.5 - 1.15 * round.left;
            // It moves on with the car and glides over when another car is the last one.
            let moved = stage.gate.map_or(want, |at| at + seen.vel.dot(ahead) * dt);
            let at = moved + (want - moved) * (1.0 - (-5.0 * dt).exp());
            stage.gate = Some(at);
            if at > 0.5 {
                gate(&mut sheets.light, &track, &stage.lengths, at, round.left, now);
            }
        }
        for (i, second) in [3.0, 2.0, 1.0].into_iter().enumerate() {
            if stage.left > second && round.left <= second {
                strike(Kind::Warn(587.3 + 73.4 * i as f32), 0.5, 0.0);
            }
        }
        stage.left = round.left;
    }

    if let Some((player, age)) = stage.sweep {
        let t = (age + dt) / SWEEP;
        stage.sweep = (t < 1.0).then_some((player, age + dt));
        if let Some(seen) = car(0).filter(|_| t < 1.0) {
            let (up, back) = (seen.rot * Vec3::Y, seen.rot * Vec3::Z);
            let color = PLAYERS[player].to_linear() * 2.6;
            let strong = (t * std::f32::consts::PI).sin();
            for lag in 0..4 {
                let place = seen.pos + up * 0.25 + back * (t * 7.0 - 3.5 - lag as f32 * 0.32);
                ring(&mut sheets.light, place, back, 1.75, 0.16, color.with_alpha(strong / (1.0 + lag as f32 * 1.5)));
            }
            pool(&mut sheets.light, seen, 4.5, color.with_alpha(0.45 * strong));
            ring(&mut sheets.light, floor(seen), up, 1.6 + 3.4 * t, 0.5, color.with_alpha((1.0 - t) * 0.8));
        }
    }

    stage.bits.step(dt);
    stage.bits.draw(&mut sheets);

    for (arrow, mut place, mut visible, mut material, mut layers) in &mut arrows {
        let no = arrow.0;
        let Some(seen) = car(no).filter(|_| live && no < round.cars.len() && !round.is_out(no)) else {
            visible.set_if_neq(Visibility::Hidden);
            continue;
        };
        visible.set_if_neq(Visibility::Inherited);
        material.set_if_neq(MeshMaterial3d(paints.0[paint(no)].clone()));
        // Nobody needs an arrow over the car they look at, but the shared one shows whose turn it is.
        let shared = round.mode == Mode::Relay;
        // Right beside the camera it would fill the picture.
        let close = |view: usize| car(round.sees(view)).is_some_and(|c| (c.pos + c.rot * Vec3::new(0.0, 2.2, 6.0)).distance(seen.pos) < 5.5);
        let eyes = (0..SEATS).filter(|&view| shared || round.sees(view) != no && !close(view));
        layers.set_if_neq(eyes.fold(RenderLayers::none(), |layers, view| layers.with(view + 1)));
        let high = if shared || round.mode == Mode::Bomb && round.holder == Some(no) { 2.6 } else { 2.0 };
        place.translation = seen.pos + Vec3::Y * (high + 0.12 * (now * 4.0 + no as f32).sin());
        place.rotation = Quat::from_rotation_y(now * 1.8);
        place.scale = Vec3::splat(if shared { 0.7 } else { 1.0 });
    }

    for (sheet, mesh, mut visible) in &mut views {
        let shape = std::mem::take(match sheet {
            Sheet::Solid => &mut sheets.solid,
            Sheet::Smoke => &mut sheets.smoke,
            Sheet::Light => &mut sheets.light,
            Sheet::Burnt => &mut sheets.burnt,
        });
        if shape.count() == 0 {
            visible.set_if_neq(Visibility::Hidden);
        } else if let Some(mut mesh) = meshes.get_mut(&mesh.0) {
            *mesh = filled(shape);
            visible.set_if_neq(Visibility::Inherited);
        }
    }
}
