//! The quickest line you know, drawn on the road: green with the gas on, wide and red where it brakes, pale where it rolls.

use bevy::camera::visibility::NoFrustumCulling;
use bevy::light::NotShadowCaster;
use bevy::math::DVec3;
use bevy::prelude::*;
use tenths_sim::collide::ray;
use tenths_sim::lap_times;
use tenths_sim::car::HZ;
use tenths_sim::track::Track;

use crate::game::{Drive, Screen};
use crate::hud::{DIM, FASTER, Fonts, INK, SLOWER, dot, night};
use crate::library::{Library, Trace};
use crate::shape::{Shape, rgb};

pub struct GuidePlugin;

impl Plugin for GuidePlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Update, (draw, explain).run_if(in_state(Screen::Race))).add_systems(OnExit(Screen::Race), clear);
    }
}

/// The line is on the road.
#[derive(Resource, Default)]
pub struct Guide(pub bool);

#[derive(Component)]
struct Line;

/// What the colours mean, for this many seconds more.
#[derive(Component)]
struct Legend(f32);

const EXPLAINED: f32 = 5.0;
/// Steps of the run from one pair of corners to the next.
const STRIDE: usize = 3;
/// Metres over the road.
const LIFT: f64 = 0.05;
/// How far under the middle of the car the road can be. Further down it flies.
const REACH: f64 = 1.3;

fn clear(mut commands: Commands, old: Query<Entity, Or<(With<Line>, With<Legend>)>>) {
    for e in &old {
        commands.entity(e).despawn();
    }
}

fn draw(
    mut commands: Commands,
    guide: Res<Guide>,
    drive: Option<Res<Drive>>,
    library: Res<Library>,
    old: Query<Entity, With<Line>>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut was: Local<Option<usize>>,
) {
    let entry = drive.filter(|_| guide.0).and_then(|d| library.entries[d.index].as_ref());
    let want = entry.map(|e| (e.together.as_ref().or(e.best.as_ref()).unwrap_or(&e.pilot), &e.track));
    let key = want.map(|(trace, _)| std::sync::Arc::as_ptr(trace) as usize);
    // The screen was left in between when the line is gone.
    if *was == key && old.is_empty() == key.is_none() {
        return;
    }
    *was = key;
    for e in &old {
        commands.entity(e).despawn();
    }
    let Some((trace, track)) = want else { return };
    commands.spawn((
        Line,
        Mesh3d(meshes.add(ribbon(trace, track))),
        MeshMaterial3d(materials.add(StandardMaterial { unlit: true, cull_mode: None, alpha_mode: AlphaMode::Blend, depth_bias: 42.0, ..default() })),
        NoFrustumCulling,
        NotShadowCaster,
    ));
}

/// The steps to draw: the whole run, or its quickest lap.
fn steps(trace: &Trace, track: &Track) -> std::ops::Range<usize> {
    let all = 0..trace.poses.len();
    if track.laps == 0 {
        return all;
    }
    let gates = track.gates.len();
    let times = lap_times(&trace.splits, gates);
    let Some(lap) = (0..times.len()).min_by_key(|i| times[*i]) else { return all };
    let step = |ms: u32| (ms as u64 * HZ as u64 / 1000) as usize;
    let from = if lap == 0 { 0 } else { step(trace.splits[lap * gates - 1]) };
    from..step(trace.splits[(lap + 1) * gates - 1]).min(all.end)
}

fn ribbon(trace: &Trace, track: &Track) -> Mesh {
    let mut shape = Shape::default();
    let (gas, brake, roll) = (rgb(0.32, 0.92, 0.66), rgb(1.0, 0.24, 0.16), rgb(0.98, 0.95, 0.84));
    let mut last: Option<(u32, Vec3)> = None;
    for i in steps(trace, track).step_by(STRIDE) {
        let pose = trace.poses[i];
        let (before, after) = (trace.poses[i.saturating_sub(STRIDE)].pos, trace.poses[(i + STRIDE).min(trace.poses.len() - 1)].pos);
        let way = after - before;
        let from = pose.pos.as_dvec3();
        let down = (pose.rot * Vec3::NEG_Y).as_dvec3();
        let reach = DVec3::splat(REACH + 0.5);
        let near = track.collider.near(from - reach, from + reach);
        let road = ray(&near, from, down, REACH);
        let land = track.ground.ray(from, down, road.as_ref().map_or(REACH, |h| h.dist));
        // Nothing in the air, and nothing where it stands still.
        let Some(hit) = land.or(road).filter(|_| way.length() > 0.05) else {
            last = None;
            continue;
        };
        let up = hit.n.as_vec3();
        let at = (from + down * hit.dist + hit.n * LIFT).as_vec3();
        // A tap on a key would only be a speck, so a tenth of a second counts together.
        let inputs = &trace.run.inputs;
        let around = &inputs[i.saturating_sub(12).min(inputs.len())..(i + 12).min(inputs.len())];
        let share = |on: usize| on as f32 / around.len().max(1) as f32;
        let braked = share(around.iter().filter(|i| i.brake).count());
        let gassed = share(around.iter().filter(|i| i.gas && !i.brake).count());
        let ink = roll.mix(&gas, gassed).mix(&brake, (braked * 1.6).min(1.0)).with_alpha(0.55 + 0.3 * braked);
        let side = way.cross(up).normalize_or_zero() * (0.15 + 0.17 * braked);
        let corner = shape.count();
        shape.vertex(at - side, up, ink, Vec2::ZERO);
        shape.vertex(at + side, up, ink, Vec2::ZERO);
        // A car that was put back on the road leaves a gap.
        if let Some((c, _)) = last.filter(|(_, p)| p.distance(at) < 4.0) {
            shape.face([c, c + 1, corner + 1, corner]);
        }
        last = Some((corner, at));
    }
    // The renderer wants at least one face.
    if shape.count() < 4 {
        shape.quad([Vec3::Y * -50.0; 4], LinearRgba::NONE);
    }
    shape.mesh()
}

/// Says what the colours mean, just after the line was switched on.
fn explain(
    mut commands: Commands,
    time: Res<Time>,
    fonts: Res<Fonts>,
    guide: Res<Guide>,
    drive: Option<Res<Drive>>,
    library: Res<Library>,
    mut old: Query<(Entity, &mut Legend)>,
    mut was: Local<bool>,
) {
    for (e, mut legend) in &mut old {
        legend.0 -= time.delta_secs();
        if legend.0 < 0.0 || !guide.0 {
            commands.entity(e).despawn();
        }
    }
    let turned = guide.0 != *was;
    *was = guide.0;
    let Some(entry) = drive.filter(|_| turned && guide.0).and_then(|d| library.entries[d.index].as_ref()) else { return };
    let whose = if entry.together.is_some() {
        "The line of your best parts"
    } else if entry.best.is_some() {
        "The line of your best run"
    } else {
        "The line of the auto driver"
    };
    commands
        .spawn((
            Legend(EXPLAINED),
            Node {
                position_type: PositionType::Absolute,
                left: px(32),
                bottom: px(66),
                align_items: AlignItems::Center,
                column_gap: px(10),
                padding: UiRect::axes(px(12), px(7)),
                ..default()
            },
            BackgroundColor(night(0.5)),
        ))
        .with_children(|p| {
            p.spawn(fonts.strong(whose, 17.0, INK));
            for (color, does) in [(FASTER, "gas"), (INK, "roll"), (SLOWER, "brake")] {
                p.spawn(dot(color, 12.0));
                p.spawn(fonts.label(does, 17.0, DIM));
            }
        });
}
