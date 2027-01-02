//! The lights over the start line: five columns that turn red one after the other and go out together. Small ones on both
//! legs of the gantry do the same, so the driver sees them without looking up.

use std::f32::consts::PI;

use bevy::light::NotShadowCaster;
use bevy::prelude::*;
use tenths_sim::car::DT;
use tenths_sim::track::Spot;

use crate::boost::Glow;
use crate::director::LEAD;
use crate::game::{Drive, Screen, Seat};
use crate::library::Library;
use crate::party::Party;
use crate::replay::Reel;
use crate::shape::{Shape, rgb};
use crate::world::Now;

const COLUMNS: usize = 5;

/// What the boost shader draws a round, soft light for.
const ROUND: LinearRgba = LinearRgba::rgb(3.0, 0.0, 0.0);

pub struct StartLightsPlugin;

impl Plugin for StartLightsPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Startup, wire).add_systems(Update, (hang, light).chain());
    }
}

/// The five red ones, then the green bar.
#[derive(Resource)]
struct Bulbs {
    body: Handle<StandardMaterial>,
    lamps: [Handle<StandardMaterial>; COLUMNS + 1],
    glows: [Handle<Glow>; COLUMNS + 1],
}

#[derive(Component)]
struct Rig;

/// The soft light around the lamps of one column.
#[derive(Component)]
struct Halo(usize);

fn red() -> LinearRgba {
    rgb(1.0, 0.17, 0.10)
}

fn green() -> LinearRgba {
    rgb(0.25, 1.0, 0.50)
}

fn wire(mut commands: Commands, mut materials: ResMut<Assets<StandardMaterial>>, mut glows: ResMut<Assets<Glow>>) {
    commands.insert_resource(Bulbs {
        // The hoods are thin, and you see them from inside.
        body: materials.add(StandardMaterial { perceptual_roughness: 0.65, double_sided: true, cull_mode: None, ..default() }),
        lamps: std::array::from_fn(|i| {
            let base_color = if i < COLUMNS { Color::srgb(0.24, 0.05, 0.04) } else { Color::srgb(0.05, 0.16, 0.09) };
            materials.add(StandardMaterial { base_color, perceptual_roughness: 0.25, ..default() })
        }),
        glows: std::array::from_fn(|i| glows.add(Glow::new(if i < COLUMNS { red() } else { green() }))),
    });
}

/// Everything in the space of the gate: right, up, and towards the car.
#[derive(Default)]
struct Parts {
    body: Shape,
    lamps: [Shape; COLUMNS + 1],
    halos: [Shape; COLUMNS + 1],
}

impl Parts {
    fn case(&mut self, at: Vec3, size: Vec3) {
        self.body.cuboid(Transform::from_translation(at), size, rgb(0.13, 0.14, 0.15));
        // A light edge around the face, so the dark box stands out in front of the steel.
        let (w, h, z) = (size.x / 2.0, size.y / 2.0, size.z / 2.0 + 0.012);
        let line = 0.035;
        for (x, y, wide, high) in [(0.0, h, size.x, line), (0.0, -h, size.x, line), (-w, 0.0, line, size.y), (w, 0.0, line, size.y)] {
            self.body.cuboid(Transform::from_translation(at + Vec3::new(x, y, z)), Vec3::new(wide, high, 0.024), rgb(0.55, 0.57, 0.58));
        }
    }

    fn lamp(&mut self, column: usize, at: Vec3, r: f32) {
        self.lamps[column].lathe(at, at + Vec3::Z * r * 0.4, &[(0.0, r), (0.5, r * 0.84), (0.85, r * 0.46), (1.0, 0.0)], 16, |_| LinearRgba::WHITE);
        // The hood: most of a ring, longest at the top.
        let edge = |k: usize| {
            let turn = -0.35 + (PI + 0.7) * k as f32 / 12.0;
            let out = Vec3::new(turn.cos(), turn.sin(), 0.0) * r * 1.16;
            (at + out, at + out + Vec3::Z * r * (0.55 + 0.75 * turn.sin().max(0.0)))
        };
        for k in 0..12 {
            let ((a, far_a), (b, far_b)) = (edge(k), edge(k + 1));
            self.body.quad([a, far_a, far_b, b], rgb(0.09, 0.095, 0.10));
        }
        self.halo(column, at + Vec3::Z * r * 1.4, Vec2::splat(r * 3.4));
    }

    fn halo(&mut self, column: usize, at: Vec3, half: Vec2) {
        let corners = [Vec2::NEG_ONE, Vec2::new(1.0, -1.0), Vec2::ONE, Vec2::new(-1.0, 1.0)];
        self.halos[column].smooth_quad(corners.map(|c| at + (c * half).extend(0.0)), [Vec3::Z; 4], corners, ROUND);
    }

    fn bar(&mut self, at: Vec3, wide: f32, high: f32) {
        self.lamps[COLUMNS].cuboid(Transform::from_translation(at), Vec3::new(wide, high, 0.05), LinearRgba::WHITE);
        self.halo(COLUMNS, at + Vec3::Z * 0.12, Vec2::new(wide * 0.85, high * 5.0));
    }

    /// Fits under the board of the gantry in `road`.
    fn over(gate: &Spot) -> Parts {
        let mut parts = Parts::default();
        parts.case(Vec3::new(0.0, 5.95, 0.60), Vec3::new(4.1, 1.6, 0.30));
        for x in [-1.5, 1.5] {
            parts.body.tube(Vec3::new(x, 6.7, 0.55), Vec3::new(x, 7.45, 0.55), 0.05, rgb(0.5, 0.52, 0.53));
        }
        for i in 0..COLUMNS {
            let x = (i as f32 - 2.0) * 0.76;
            for y in [6.40, 5.84] {
                parts.lamp(i, Vec3::new(x, y, 0.755), 0.205);
            }
        }
        parts.bar(Vec3::new(0.0, 5.36, 0.775), 3.5, 0.12);
        let leg = gate.half as f32 + 1.25;
        for x in [-leg, leg] {
            parts.case(Vec3::new(x, 2.12, 0.72), Vec3::new(0.46, 2.3, 0.18));
            for i in 0..COLUMNS {
                parts.lamp(i, Vec3::new(x, 1.22 + i as f32 * 0.38, 0.815), 0.125);
            }
            parts.bar(Vec3::new(x, 3.09, 0.835), 0.32, 0.10);
        }
        parts
    }
}

fn hang(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    bulbs: Res<Bulbs>,
    screen: Res<State<Screen>>,
    drive: Option<Res<Drive>>,
    library: Res<Library>,
    rigs: Query<Entity, With<Rig>>,
    mut shown: Local<Option<String>>,
) {
    let on = matches!(screen.get(), Screen::Race | Screen::Replay | Screen::Party);
    let track = drive.filter(|_| on).and_then(|d| library.entries[d.index].as_ref()).map(|e| &e.track);
    if shown.as_deref() == track.map(|t| t.id.as_str()) {
        return;
    }
    *shown = track.map(|t| t.id.clone());
    for rig in &rigs {
        commands.entity(rig).despawn();
    }
    let Some(track) = track else { return };
    let gate = &track.start;
    let parts = Parts::over(gate);
    let place = Transform::from_translation(gate.pos.as_vec3()).looking_to(gate.fwd.as_vec3(), gate.up.as_vec3());
    commands.spawn((Rig, place, Visibility::default())).with_children(|p| {
        p.spawn((Mesh3d(meshes.add(parts.body.mesh())), MeshMaterial3d(bulbs.body.clone())));
        for (lamp, material) in parts.lamps.into_iter().zip(&bulbs.lamps) {
            p.spawn((Mesh3d(meshes.add(lamp.mesh())), MeshMaterial3d(material.clone()), NotShadowCaster));
        }
        for (i, (halo, glow)) in parts.halos.into_iter().zip(&bulbs.glows).enumerate() {
            p.spawn((Halo(i), Mesh3d(meshes.add(halo.mesh())), MeshMaterial3d(glow.clone()), NotShadowCaster, Visibility::Hidden));
        }
    });
}

/// How many columns are red, and if the bar is green.
fn state(screen: Screen, drive: Option<&Drive>, party: &Party, reel: Option<&Reel>, seats: &Query<&Seat>) -> (usize, bool) {
    // The last one is on a while before they all go out.
    let red = |left: f32| (((1.0 - left) * 5.6) as usize + 1).min(COLUMNS);
    let first = |s: &Seat| s.race.started && s.race.finished.is_none() && s.race.time() < 1000;
    match screen {
        Screen::Race => (drive.and_then(|d| d.count_share()).map_or(0, red), drive.is_some_and(|d| d.go()) || seats.iter().any(first)),
        Screen::Party => (party.counting().map_or(0, |n| red(n as f32 / 3.0 - 0.2)), seats.iter().any(first)),
        Screen::Replay => reel.map_or((0, false), |r| {
            let seconds = r.seconds();
            let left = -seconds / (LEAD as f32 * DT as f32);
            (if seconds < 0.0 { red(left) } else { 0 }, (0.0..1.0).contains(&seconds))
        }),
        _ => (0, false),
    }
}

fn light(
    screen: Res<State<Screen>>,
    drive: Option<Res<Drive>>,
    party: Res<Party>,
    reel: Option<Res<Reel>>,
    seats: Query<&Seat>,
    now: Res<Now>,
    bulbs: Res<Bulbs>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut glows: ResMut<Assets<Glow>>,
    mut halos: Query<(&Halo, &mut Visibility)>,
    mut was: Local<Option<(usize, bool, f32)>>,
) {
    let (lit, go) = state(*screen.get(), drive.as_deref(), &party, reel.as_deref(), &seats);
    let on = |i: usize| if i < COLUMNS { i < lit } else { go };
    for (halo, mut visible) in &mut halos {
        visible.set_if_neq(if on(halo.0) { Visibility::Inherited } else { Visibility::Hidden });
    }
    // The light follows the clouds, and small steps of it do not show.
    let state = (lit, go, (now.lamps * 4.0).round() / 4.0);
    if *was == Some(state) {
        return;
    }
    *was = Some(state);
    for i in 0..=COLUMNS {
        let color = if i < COLUMNS { red() } else { green() };
        if let Some(mut lamp) = materials.get_mut(&bulbs.lamps[i]) {
            lamp.emissive = if on(i) { color * (0.9 + 1.1 * now.lamps) } else { LinearRgba::BLACK };
        }
        if let Some(mut glow) = glows.get_mut(&bulbs.glows[i]) {
            glow.color = color.with_alpha(0.5 + 0.4 * now.lamps);
        }
    }
}
