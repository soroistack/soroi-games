//! What you see behind the menu: a slow flight over the track, then the auto driver on it, then your car on the line.

use std::f32::consts::TAU;
use crate::threads::JoinHandle;

use bevy::post_process::effect_stack::ChromaticAberration;
use bevy::prelude::*;
use tenths_sim::Input;
use tenths_sim::track::Track;

use crate::camera::Eye;
use crate::game::{Drive, Screen, Seat, Seen};
use crate::garage::Garage;
use crate::home::Place;
use crate::hud::night;
use crate::library::{Library, Pose};
use crate::shot::Shot;
use crate::sky::MOODS;
use crate::world::{Hour, Now, mood_of};

const LAND_FOV: f32 = 47.0;
const LAND_AT: Vec2 = Vec2::new(0.10, 0.20);
/// How far everything moves to the right at home, where the words stand on the left.
const HOME: Vec2 = Vec2::new(0.24, -0.14);

pub struct FlightPlugin;

impl Plugin for FlightPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Flight>()
            .add_systems(OnEnter(Screen::Menu), begin)
            .add_systems(OnExit(Screen::Menu), end)
            .add_systems(OnEnter(Screen::Challenge), begin)
            .add_systems(OnExit(Screen::Challenge), end)
            .add_systems(Update, fly.run_if(in_state(Screen::Menu).or_else(in_state(Screen::Challenge))));
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Default)]
enum View {
    #[default]
    Land,
    Driver,
    /// Ahead of the car, looking back at it.
    Ahead,
    Car,
}

#[derive(Resource, Default)]
pub struct Flight {
    view: View,
    /// Seconds in this view, and how many are left.
    seen: f32,
    left: f32,
    /// The track the flight was planned for, and the car that was picked.
    track: String,
    car: usize,
    over: Over,
    beside: f32,
    /// The track that was in view when the page opened. The camera flies on over it, so that needs no veil.
    arrived: String,
}

/// Where to fly over the track that is picked, or the thread that still looks for it.
struct Plan {
    track: String,
    work: Option<JoinHandle<Over>>,
    over: Option<Over>,
}

/// The place in the air that shows the most road.
#[derive(Default, Clone, Copy)]
struct Over {
    middle: Vec3,
    turn: f32,
    far: f32,
    high: f32,
}

/// Close enough to the car to hear it.
pub fn hears(flight: &Flight) -> bool {
    flight.view != View::Land
}

/// Your car waits on the line while you look at it.
pub fn parked(screen: Res<State<Screen>>, flight: Option<Res<Flight>>) -> bool {
    screen.get().flies() && flight.is_some_and(|f| f.view == View::Car)
}

/// Hides the cut from one view to the next.
#[derive(Component)]
struct Veil(f32);

fn begin(mut commands: Commands, mut flight: ResMut<Flight>, garage: Res<Garage>, now: Option<Res<Now>>) {
    let arrived = now.map_or(String::new(), |n| n.track.clone());
    let dark = if arrived.is_empty() { 1.0 } else { 0.0 };
    *flight = Flight { car: garage.car, arrived, ..default() };
    commands.spawn((
        Veil(dark),
        GlobalZIndex(-1),
        Node { position_type: PositionType::Absolute, width: percent(100), height: percent(100), ..default() },
        BackgroundColor(night(dark)),
    ));
}

fn end(mut commands: Commands, veils: Query<Entity, With<Veil>>) {
    for e in &veils {
        commands.entity(e).despawn();
    }
}

fn fly(
    time: Res<Time>,
    now: Res<Now>,
    library: Res<Library>,
    garage: Res<Garage>,
    place: Res<Place>,
    drive: Option<ResMut<Drive>>,
    (hour, shot): (Res<Hour>, Option<Res<Shot>>),
    (mut flight, mut plan): (ResMut<Flight>, Local<Option<Plan>>),
    seat: Option<Single<(&mut Seat, &mut Seen)>>,
    veil: Single<(&mut Veil, &mut BackgroundColor)>,
    mut eyes: Query<(&mut Transform, &mut Projection, Option<&mut ChromaticAberration>), With<Eye>>,
) {
    let (mut veil, mut shade) = veil.into_inner();
    // The best place in the air takes a moment to find, so a thread looks for it as soon as a track is picked.
    if let Some(e) = library.current().filter(|e| plan.as_ref().is_none_or(|p| p.track != e.track.base())) {
        let (track, sun) = (e.track.clone(), MOODS[mood_of(&e.track, hour.0.or(library.hour_of(library.selected)))].sun_dir());
        *plan = Some(Plan { track: track.base().into(), work: Some(crate::threads::spawn(move || best_view(&track, sun))), over: None });
    }
    if let Some(p) = &mut *plan
        && let Some(work) = p.work.take_if(|w| w.is_finished() || shot.is_some_and(|s| s.waits()))
    {
        p.over = Some(work.join().expect("a view is always found"));
    }
    let over = plan.as_ref().and_then(|p| p.over);
    let ready = library.current().filter(|e| e.track.id == now.track && over.is_some());
    let (Some(entry), Some(mut drive), Some(seat)) = (ready, drive, seat) else {
        // The last picture sinks into the dark until the next track is there.
        veil.0 = (veil.0 + time.delta_secs() / 0.4).min(1.0);
        shade.0 = night(veil.0);
        return;
    };
    let (mut seat, mut seen) = seat.into_inner();
    let dt = time.delta_secs().min(0.05);
    flight.seen += dt;
    flight.left -= dt;

    let mut cut = None;
    if flight.track != entry.track.base() {
        flight.track = entry.track.base().into();
        flight.over = over.unwrap_or_default();
        flight.beside = best_side(&entry.track, now.sun_dir);
        cut = Some((View::Land, 9.0));
    } else if flight.car != garage.car {
        // The next car takes the place of the last one. A short dip covers the swap.
        flight.left = 12.0;
        veil.0 = 0.75;
        if flight.view != View::Car {
            cut = Some((View::Car, 12.0));
        }
    } else if flight.left <= 0.0 {
        cut = Some(match flight.view {
            View::Land => (View::Driver, 7.0),
            View::Driver => (View::Ahead, 6.0),
            View::Ahead => (View::Car, 8.0),
            View::Car => (View::Land, 9.0),
        });
    }
    flight.car = garage.car;
    if let Some((view, left)) = cut {
        flight.view = view;
        flight.left = left;
        flight.seen = 0.0;
        veil.0 = if std::mem::take(&mut flight.arrived) == entry.track.id { 0.0 } else { 1.0 };
        if !matches!(view, View::Driver | View::Ahead) {
            drive.restart(&mut seat);
        }
    }
    veil.0 = (veil.0 - dt / 0.45).max(0.0);
    shade.0 = night(veil.0 * veil.0);

    let t = flight.seen;
    let last = entry.pilot.poses.len().saturating_sub(1);
    let ticks = seat.race.ticks as usize;
    let (eye, target, fov, at) = match flight.view {
        // On the road ahead, where nothing stands in the way. At the end of the run there is no road ahead.
        View::Ahead if ticks + 150 < last => {
            let ahead = around(&entry.pilot.poses, ticks + 90, 24);
            (ahead + Vec3::Y * 1.9, seen.pos + Vec3::Y * 0.5, 44.0, Vec2::new(0.0, 0.10))
        }
        View::Land => {
            let over = flight.over;
            let turn = over.turn + (t - 4.5) * 0.022;
            let out = Vec3::new(turn.sin(), 0.0, turn.cos());
            let eye = over.middle + out * over.far * (1.04 - t * 0.012) + Vec3::Y * over.high;
            (eye, over.middle, LAND_FOV, LAND_AT)
        }
        View::Driver | View::Ahead => {
            // Where the car was a moment ago is always over the road, so nothing stands in the way.
            let back = around(&entry.pilot.poses, ticks.saturating_sub(170), 90);
            let ahead = around(&entry.pilot.poses, ticks + 20, 30);
            (back + Vec3::Y * 8.0, ahead, 46.0, Vec2::new(0.0, 0.08))
        }
        View::Car => {
            seat.show(&mut seen, Input::default(), 0.0);
            let turn = flight.beside + t * 0.030;
            let out = seen.rot * Vec3::new(turn.sin(), 0.0, -turn.cos());
            (seen.pos + out * 7.6 + Vec3::Y * 0.75, seen.pos + Vec3::Y * 0.1, 36.0, Vec2::new(0.26, 0.10))
        }
    };
    let at = if *place == Place::Home { at + if flight.view == View::Car { HOME * 0.4 } else { HOME } } else { at };
    for (mut transform, mut projection, split) in &mut eyes {
        if let Projection::Perspective(p) = &mut *projection {
            p.fov = f32::to_radians(fov);
            *transform = aim(eye, target, fov, at, p.aspect_ratio).0;
        }
        if let Some(mut split) = split {
            split.intensity = 0.0;
        }
    }
}

/// The middle of the car's way around this step.
fn around(poses: &[Pose], tick: usize, reach: usize) -> Vec3 {
    let last = poses.len() - 1;
    let part = &poses[tick.saturating_sub(reach).min(last)..=(tick + reach).min(last)];
    part.iter().map(|p| p.pos).sum::<Vec3>() / part.len() as f32
}

/// Looks at the track from all around and takes the place that sees the most road, with the sun in the back.
fn best_view(track: &Track, sun: Vec3) -> Over {
    let road: Vec<Vec3> = track.nodes.iter().step_by(14).map(|n| n.pos.as_vec3() + Vec3::Y * 1.5).collect();
    let (lo, hi) = road.iter().fold((Vec3::MAX, Vec3::MIN), |(lo, hi), p| (lo.min(*p), hi.max(*p)));
    let all = (lo + hi) / 2.0;
    let reach = road.iter().map(|p| p.distance(all)).fold(0.0, f32::max);
    // The whole track, or a part of it from nearer by.
    let parts = (1..6).map(|i| (road[road.len() * i / 6].lerp(all, 0.3), 0.62));
    let mut best = (f32::MIN, Over::default());
    for (middle, near) in std::iter::once((all, 1.0)).chain(parts) {
        for i in 0..20 {
            let turn = i as f32 / 20.0 * TAU;
            let out = Vec3::new(turn.sin(), 0.0, turn.cos());
            for high in [0.17, 0.27, 0.42] {
                let over = Over { middle, turn, far: reach * near, high: reach * near * high + 14.0 };
                let eye = middle + out * over.far + Vec3::Y * over.high;
                if eye.y - high_at(track, eye) < 12.0 {
                    continue;
                }
                let (from, tall) = aim(eye, middle, LAND_FOV, LAND_AT, 1.6);
                let back = from.to_matrix().inverse();
                let in_view: Vec<(&Vec3, f32)> = road
                    .iter()
                    .filter(|p| {
                        let q = back.transform_point3(**p);
                        let (x, y) = (q.x / -q.z / tall / 1.6, q.y / -q.z / tall);
                        // The words cover the lower part.
                        q.z < 0.0 && x.abs() < 0.95 && (-0.2..0.95).contains(&y)
                    })
                    .map(|p| (p, (reach * 0.8 / p.distance(eye)).clamp(0.4, 1.6)))
                    .collect();
                // A lower view shows more of the land and its sky.
                let score = |sees: f32| sees / road.len() as f32 + out.dot(sun) * 0.15 - high * 0.5;
                // Whether land stands in the way takes long to find out, so only where it could still win.
                if score(in_view.iter().map(|p| p.1).sum()) <= best.0 {
                    continue;
                }
                let score = score(in_view.iter().filter(|(p, _)| clear(track, eye, **p)).map(|p| p.1).sum());
                if score > best.0 {
                    best = (score, over);
                }
            }
        }
    }
    best.1
}

/// A camera at `eye` that has the target at this place of the picture, away from the words. Also half the height of
/// the picture one metre away.
pub fn aim(eye: Vec3, target: Vec3, fov: f32, at: Vec2, aspect: f32) -> (Transform, f32) {
    let half = (fov.to_radians() / 2.0).tan();
    let mut transform = Transform::from_translation(eye).looking_at(target, Vec3::Y);
    transform.rotate_y((at.x * half * aspect).atan());
    transform.rotate_local_x(-(at.y * half).atan());
    (transform, half)
}

/// The side of the nose to look at the car from: where the sun is, with nothing in between.
fn best_side(track: &Track, sun: Vec3) -> f32 {
    let start = &track.start;
    let (fwd, right) = (start.fwd.as_vec3(), start.right().as_vec3());
    [-0.95f32, -0.6, 0.45, 0.8]
        .into_iter()
        .max_by(|a, b| {
            let light = |turn: f32| (right * turn.sin() + fwd * turn.cos()).dot(sun);
            light(*a).total_cmp(&light(*b))
        })
        .unwrap()
}

fn high_at(track: &Track, p: Vec3) -> f32 {
    track.ground.high(p.x as f64, p.z as f64) as f32
}

fn clear(track: &Track, from: Vec3, to: Vec3) -> bool {
    (1..24).map(|i| from.lerp(to, i as f32 / 24.0)).all(|p| p.y > high_at(track, p))
}
