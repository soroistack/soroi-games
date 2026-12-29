//! What the day does to a body: out of breath, cold, snowed in, dripping wet. Breath shows in cold air, drops fall off wet cloth.

use std::collections::HashMap;
use std::f32::consts::TAU;

use bevy::prelude::*;
use bevy::sprite_render::AlphaMode2d;

use super::{Posture, Dressed, Frame, lerp, smooth};
use crate::soldier_view::{HEAD_SCALE, Shape, SoldierRig, arc};
use crate::{Sim, z};

/// A run at this speed wears a man out.
const HARD_RUN: f32 = 235.0;
const PUFF_SECONDS: f32 = 1.15;
const PUFF_LEVELS: usize = 6;
/// Colder than this the breath shows.
const VAPOUR: f32 = 0.3;
const MAX_PUFFS: usize = 60;
const MAX_DROPS: usize = 120;

pub struct TollPlugin;

impl Plugin for TollPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Startup, make_art).add_systems(Update, (breathe, drip).after(Dressed));
    }
}

/// What a soldier does and stands in during this frame.
pub struct Strain {
    pub speed: f32,
    /// Climbs, crawls or pulls somebody along.
    pub toils: bool,
    pub run: f32,
    pub prone: f32,
    /// Aims or shoots: then the body holds still.
    pub ready: bool,
    pub fear: f32,
    /// How cold the place is, 0..1, and how hard it snows.
    pub cold: f32,
    pub snow: f32,
    /// Nothing overhead.
    pub open: bool,
    pub seed: u32,
}

#[derive(Default, Clone)]
pub struct Toll {
    tired: f32,
    cold: f32,
    frost: f32,
    /// Counts breaths.
    breath: f32,
    still: f32,
    shiver: f32,
}

impl Toll {
    pub fn tired(&self) -> f32 {
        self.tired
    }

    pub fn cold(&self) -> f32 {
        self.cold
    }

    /// The snow that lies on hat and shoulders, 0..1.
    pub fn frost(&self) -> f32 {
        self.frost
    }

    pub fn breath(&self) -> f32 {
        self.breath
    }

    pub fn step(&mut self, s: &Strain, fresh: bool, dt: f32) -> Posture {
        if fresh {
            // He did not just arrive in this weather.
            *self = Toll { cold: s.cold, frost: 0.5 * s.snow * s.open as u8 as f32, breath: s.seed as f32 * 0.37, ..default() };
        }
        let gets = if s.toils {
            0.13
        } else if s.speed > HARD_RUN {
            0.1
        } else if s.speed > 120.0 {
            0.015
        } else {
            -0.085
        };
        self.tired = (self.tired + gets * dt).clamp(0.0, 1.0);
        self.cold += (s.cold - self.cold) * (1.0 - (-0.3 * dt).exp());
        let settles = if s.open { 0.05 * s.snow * (1.0 - 0.8 * s.run) } else { -0.05 };
        self.frost = (self.frost + (settles - 0.05 * s.run - 0.12 * (0.25 - self.cold).max(0.0)) * dt).clamp(0.0, 1.0);
        self.breath += dt * (0.27 + 0.5 * self.tired + 0.22 * s.fear.min(1.0));

        let quiet = (1.0 - s.run) * (1.0 - s.prone) * if s.ready { 0.25 } else { 1.0 };
        self.still += (quiet - self.still) * (1.0 - (-6.0 * dt).exp());
        self.shiver += dt * (41.0 + 9.0 * (self.breath * 1.7).sin());
        let (w, tired) = (self.still, smooth(self.tired * 1.25 - 0.15));
        let heave = (self.breath * TAU).sin() * tired;
        // Cold comes in fits, not as one even buzz.
        let fit = smooth((self.cold - 0.35) / 0.4) * smooth((self.breath * 0.9 + s.seed as f32).sin() * 1.6 - 0.3);
        let shiver = self.shiver.sin() * fit * w;
        let hunch = smooth((self.cold - 0.25) / 0.5) * w;
        Posture {
            hip: vec2(-0.6 * tired, -1.3 * tired - 0.5 * hunch) * w,
            lean: (-0.13 * tired + 0.035 * heave) * w - 0.05 * hunch + 0.012 * shiver,
            head: (-0.14 * tired + 0.05 * heave) * w - 0.08 * hunch + 0.02 * shiver,
            shoulder: vec2(0.0, 0.9 * heave * lerp(0.4, 1.0, w) + 0.7 * hunch) + vec2(0.18, 0.1) * shiver,
            gun: vec2(-0.7 * hunch, -1.2 * tired * w + 0.5 * heave * w),
            gun_angle: (-0.1 * tired + 0.02 * heave) * w + 0.01 * shiver,
            hand: None,
        }
    }
}

#[derive(Resource)]
struct TollArt {
    puff: Handle<Mesh>,
    /// From just breathed out to gone.
    air: Vec<Handle<ColorMaterial>>,
}

#[derive(Component)]
struct Puff {
    vel: Vec2,
    age: f32,
    size: f32,
    level: usize,
}

#[derive(Component)]
struct Bead(Vec2);

fn make_art(mut commands: Commands, mut meshes: ResMut<Assets<Mesh>>, mut materials: ResMut<Assets<ColorMaterial>>) {
    let mut puff = Shape::default();
    puff.fill(&arc(Vec2::ZERO, 1.0, 0.0, TAU, 16)[..16], |p| LinearRgba::new(0.86, 0.9, 0.96, if p.length_squared() < 0.01 { 1.0 } else { 0.0 }));
    let air = (0..PUFF_LEVELS)
        .map(|k| materials.add(ColorMaterial { color: Color::WHITE.with_alpha(0.34 * (1.0 - k as f32 / PUFF_LEVELS as f32)), alpha_mode: AlphaMode2d::Blend, ..default() }))
        .collect();
    commands.insert_resource(TollArt { puff: meshes.add(puff.mesh()), air });
}

/// One small cloud for each breath in cold air. It leaves with the speed of the man and stays behind.
#[allow(clippy::type_complexity)]
fn breathe(
    mut commands: Commands,
    time: Res<Time>,
    weather: Res<crate::weather::Weather>,
    art: Res<TollArt>,
    rigs: Query<(&SoldierRig, &Frame)>,
    mut puffs: Query<(Entity, &mut Puff, &mut Transform, &mut MeshMaterial2d<ColorMaterial>)>,
    mut counted: Local<HashMap<u32, i32>>,
) {
    let dt = time.delta_secs().min(0.05);
    let mut there = 0;
    for (entity, mut puff, mut tf, mut material) in &mut puffs {
        there += 1;
        puff.age += dt;
        let u = puff.age / PUFF_SECONDS;
        if u >= 1.0 {
            commands.entity(entity).despawn();
            continue;
        }
        let wind = vec2(weather.wind * 40.0, 7.0);
        let vel = puff.vel;
        puff.vel += (wind - vel) * (1.0 - (-3.2 * dt).exp());
        tf.translation += (puff.vel * dt).extend(0.0);
        let size = puff.size * (0.35 + 0.65 * u.sqrt());
        tf.scale = vec3(size * 1.25, size, 1.0);
        let level = ((u * PUFF_LEVELS as f32) as usize).min(PUFF_LEVELS - 1);
        if level != puff.level {
            puff.level = level;
            material.0 = art.air[level].clone();
        }
    }
    for (rig, frame) in &rigs {
        let now = frame.breath.floor() as i32;
        let new = counted.insert(rig.id, now) != Some(now);
        if !new || !frame.shown || frame.fresh || frame.cold < VAPOUR || there >= MAX_PUFFS {
            continue;
        }
        there += 1;
        let mirror = if frame.head_back { -1.0 } else { 1.0 };
        let face = Vec2::from_angle(frame.head_angle);
        let mouth = frame.world(frame.neck + face.rotate(vec2(7.2 * mirror, 2.6) * HEAD_SCALE));
        let out = (frame.world(frame.neck + face.rotate(vec2(8.2 * mirror, 2.6) * HEAD_SCALE)) - mouth).normalize_or(Vec2::X);
        let strong = smooth((frame.cold - VAPOUR) / 0.4);
        commands.spawn((
            Puff { vel: frame.vel * 0.7 + out * 30.0, age: 0.0, size: 3.4 + 3.6 * strong, level: 0 },
            Mesh2d(art.puff.clone()),
            MeshMaterial2d(art.air[0].clone()),
            Transform::from_translation(mouth.extend(z::BULLETS - 1.0)).with_scale(Vec3::splat(1.0)),
        ));
    }
}

/// Water runs off wet cloth and drips from the elbows and the hem.
fn drip(
    mut commands: Commands,
    time: Res<Time>,
    sim: Res<Sim>,
    rigs: Query<(&SoldierRig, &Frame)>,
    mut drops: Query<(Entity, &mut Bead, &mut Transform)>,
    mut due: Local<HashMap<u32, f32>>,
) {
    let dt = time.delta_secs().min(0.05);
    let mut there = 0;
    for (entity, mut bead, mut tf) in &mut drops {
        there += 1;
        bead.0.y -= 780.0 * dt;
        tf.translation += (bead.0 * dt).extend(0.0);
        if tf.translation.y < sim.0.map.ground_height(tf.translation.x) || bead.0.y < -420.0 {
            commands.entity(entity).despawn();
        }
    }
    for (rig, frame) in &rigs {
        if !frame.shown || frame.wet < 0.15 || there >= MAX_DROPS {
            continue;
        }
        let wait = due.entry(rig.id).or_insert(0.0);
        *wait -= dt * (1.0 + 7.0 * frame.wet * frame.wet);
        if *wait > 0.0 {
            continue;
        }
        *wait = 0.4 + 0.8 * fastrand::f32();
        there += 1;
        let from = match fastrand::u8(..4) {
            0 => frame.elbows[0],
            1 => frame.hands[1],
            2 => frame.gun,
            _ => frame.hip,
        };
        commands.spawn((
            Bead(frame.vel * 0.5),
            Sprite::from_color(Color::srgba(0.62, 0.72, 0.82, 0.6), vec2(0.7, 2.0)),
            Transform::from_translation(frame.world(from).extend(z::BULLETS - 1.0)),
        ));
    }
}
