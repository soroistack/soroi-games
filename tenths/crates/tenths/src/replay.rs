//! Watches a run again: play, stop and wind. The cameras cut by themselves.

use std::sync::Arc;

use bevy::input::InputSystems;
use bevy::input::mouse::{AccumulatedMouseMotion, AccumulatedMouseScroll};
use bevy::post_process::effect_stack::ChromaticAberration;
use bevy::prelude::*;
use tenths_sim::car::{Car, DT, GRAVITY, HZ, RIDE, WHEELS};
use tenths_sim::track::Track;
use tenths_sim::{Input, Race};

use crate::camera::Eye;
use crate::director::{Film, LEAD, Plan, Stage, View};
use crate::fx::Cleared;
use crate::game::{Drive, Happened, Moved, Screen, Seat, Seen};
use crate::lens::Lens;
use crate::library::{Entry, Library, Trace};
use crate::motion::bolted;
use crate::road::boards;
use crate::settings::Settings;
use crate::shot::Shot;
use crate::world::Now;

pub struct ReplayPlugin;

impl Plugin for ReplayPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(
            PreUpdate,
            (open, steer, play).chain().in_set(Moved).after(InputSystems).run_if(in_state(Screen::Replay)),
        )
        .add_systems(Update, film.run_if(in_state(Screen::Replay)))
        .add_systems(OnExit(Screen::Replay), close);
    }
}

/// Set before the screen changes: which run to show and where to go back to.
#[derive(Resource, Clone)]
pub struct Watch {
    pub trace: Arc<Trace>,
    pub name: &'static str,
    pub back: Screen,
}

impl Watch {
    /// The run that just ended.
    pub fn newest(library: &Library) -> Option<Watch> {
        let entry = library.current()?;
        let trace = entry.tries.front().or(entry.best.as_ref())?.clone();
        let name = runs(entry).into_iter().find(|(_, t)| Arc::ptr_eq(t, &trace)).map_or("Your last run", |r| r.0);
        Some(Watch { trace, name, back: Screen::Race })
    }

    /// The best run of the track in view: yours, or the auto driver's.
    pub fn best(library: &Library) -> Option<Watch> {
        let (name, trace) = runs(library.current()?).swap_remove(0);
        Some(Watch { trace, name, back: Screen::of(library.selected) })
    }
}

/// The runs of a track that can be watched, the best first.
pub fn runs(entry: &Entry) -> Vec<(&'static str, Arc<Trace>)> {
    let mut all: Vec<(&'static str, Arc<Trace>)> = Vec::new();
    all.extend(entry.best.iter().map(|b| ("Your best", b.clone())));
    for (name, one) in ["Your last run", "2 runs ago", "3 runs ago"].into_iter().zip(&entry.tries) {
        if !entry.best.as_ref().is_some_and(|b| Arc::ptr_eq(b, one)) {
            all.push((name, one.clone()));
        }
    }
    all.push(("The auto driver", entry.pilot.clone()));
    all
}

/// How fast the replay runs.
pub const RATES: [(f32, &str); 5] = [(1.0, "1x"), (0.5, "1/2"), (0.25, "1/4"), (0.1, "1/10"), (2.0, "2x")];

#[derive(Resource)]
pub struct Reel {
    pub trace: Arc<Trace>,
    pub name: &'static str,
    back: Screen,
    pub film: Film,
    plan: Plan,
    /// Steps into the film.
    at: f64,
    seek: Option<f64>,
    pub rate: usize,
    pub paused: bool,
    /// Without anything over the picture.
    pub hidden: bool,
    /// Real seconds since somebody touched something.
    pub idle: f32,
    /// The race the car goes back to.
    before: Race,
    pub track: Arc<Track>,
    sun: Vec3,
}

impl Reel {
    fn new(watch: Watch, entry: &Entry, before: Race, fresh: &Race, sun: Vec3) -> Reel {
        let film = Film::new(&watch.trace, &entry.track, fresh);
        let boards: Vec<Vec3> = boards(&entry.track).into_iter().map(|(place, _)| place.translation).collect();
        let stage = Stage { film: &film, track: &entry.track, sun, boards: &boards };
        let plan = stage.plan();
        Reel {
            trace: watch.trace,
            name: watch.name,
            back: watch.back,
            film,
            plan,
            at: 0.0,
            seek: Some(0.0),
            rate: 0,
            paused: false,
            hidden: false,
            idle: 0.0,
            before,
            track: entry.track.clone(),
            sun,
        }
    }

    /// Seconds since the start of the race, below 0 before it.
    pub fn seconds(&self) -> f32 {
        ((self.at - LEAD as f64) * DT) as f32
    }

    pub fn step(&self) -> f32 {
        self.at as f32
    }

    /// 0 at the beginning of the film, 1 at its end.
    pub fn share(&self) -> f32 {
        (self.at / self.film.last() as f64) as f32
    }

    pub fn seek(&mut self, share: f32) {
        self.seek = Some(share.clamp(0.0, 1.0) as f64 * self.film.last() as f64);
        self.idle = 0.0;
    }

    pub fn plan(&self) -> &Plan {
        &self.plan
    }

    /// The buttons and the timeline are there.
    pub fn controls(&self) -> bool {
        !self.hidden && (self.idle < 3.2 || self.paused)
    }

    pub fn toggle(&mut self) {
        self.idle = 0.0;
        if self.at >= self.film.last() as f64 - 1.0 {
            self.seek = Some(0.0);
            self.paused = false;
        } else {
            self.paused = !self.paused;
        }
    }

    /// Opens the film here instead of at its start.
    pub fn start_at(&mut self, step: f32) {
        self.at = step as f64;
        self.seek = Some(self.at);
    }

    /// What the lens looks through at this step.
    pub fn view(&self, at: f32) -> View {
        let stage = Stage { film: &self.film, track: &self.track, sun: self.sun, boards: &[] };
        stage.look(&self.plan.cut(self.at as f32), at)
    }
}

/// How high the lowest part of the car is over its middle, and how that changes to the right and to the back.
pub fn underside(car: &Car) -> Vec3 {
    if car.grounded() < 3 {
        return Vec3::new(-0.85, 0.0, 0.0);
    }
    let [a, b, c, d] = std::array::from_fn(|i| (car.wheels[i].squeeze - RIDE - GRAVITY / (4.0 * 62.0)) as f32);
    Vec3::new((a + b + c + d) / 4.0, (b + d - a - c) / 4.0 / WHEELS[1].x as f32, (c + d - a - b) / 4.0 / WHEELS[2].z as f32)
}

/// Makes the film as soon as there is a car to show.
fn open(
    mut commands: Commands,
    watch: Option<Res<Watch>>,
    reel: Option<Res<Reel>>,
    drive: Option<Res<Drive>>,
    library: Res<Library>,
    now: Res<Now>,
    shot: Option<Res<Shot>>,
    mut seats: Query<&mut Seat>,
) {
    let (Some(drive), Ok(mut seat)) = (drive, seats.single_mut()) else { return };
    let Some(entry) = library.entries[drive.index].as_ref() else { return };
    if watch.is_none() && reel.is_some() {
        return;
    }
    let watch = watch.map(|w| w.clone()).unwrap_or_else(|| {
        let all = runs(entry);
        let which = shot.as_ref().and_then(|s| s.replay).unwrap_or(0).min(all.len() - 1);
        let (name, trace) = all[which].clone();
        Watch { trace, name, back: Screen::of(library.selected) }
    });
    commands.remove_resource::<Watch>();
    let before = reel.map_or_else(|| seat.race.clone(), |r| r.before.clone());
    let mut new = Reel::new(watch, entry, before, &drive.fresh, now.sun_dir);
    if let Some(shot) = &shot {
        shot.set_up(&mut new);
    }
    seat.starts += 1;
    commands.insert_resource(new);
}

fn close(
    mut commands: Commands,
    reel: Option<Res<Reel>>,
    mut seats: Query<&mut Seat>,
    mut virt: ResMut<Time<Virtual>>,
    mut cleared: MessageWriter<Cleared>,
    eyes: Query<Entity, With<Eye>>,
) {
    virt.set_relative_speed(1.0);
    virt.unpause();
    cleared.write(Cleared);
    for e in &eyes {
        commands.entity(e).remove::<Lens>();
    }
    if let (Some(reel), Ok(mut seat)) = (reel, seats.single_mut()) {
        seat.race = reel.before.clone();
        let car = seat.race.car.clone();
        seat.jump(&car, &car);
        seat.starts += 1;
    }
    commands.remove_resource::<Reel>();
}

/// Keys, mouse and gamepad.
fn steer(
    real: Res<Time<Real>>,
    keys: Res<ButtonInput<KeyCode>>,
    (motion, wheel): (Res<AccumulatedMouseMotion>, Res<AccumulatedMouseScroll>),
    pads: Query<&Gamepad>,
    library: Res<Library>,
    reel: Option<ResMut<Reel>>,
    mut drive: Option<ResMut<Drive>>,
    mut next: ResMut<NextState<Screen>>,
    mut commands: Commands,
) {
    let Some(mut reel) = reel else { return };
    let reel = &mut *reel;
    let dt = real.delta_secs().min(0.05);
    let pad = |button| pads.iter().any(|p| p.just_pressed(button));
    reel.idle += real.delta_secs();
    if keys.get_just_pressed().next().is_some() || motion.delta.length() > 1.5 || wheel.delta.y != 0.0 {
        reel.idle = 0.0;
    }
    if keys.just_pressed(KeyCode::Escape) || pad(GamepadButton::East) || pad(GamepadButton::Start) {
        next.set(reel.back);
        return;
    }
    if keys.just_pressed(KeyCode::Space) || pad(GamepadButton::South) {
        reel.toggle();
    }
    if keys.just_pressed(KeyCode::KeyH) {
        reel.hidden = !reel.hidden;
    }
    if keys.just_pressed(KeyCode::KeyR) {
        reel.seek = Some(0.0);
        reel.paused = false;
    }
    if keys.just_pressed(KeyCode::KeyX) || pad(GamepadButton::DPadDown) {
        reel.rate = (reel.rate + 1) % RATES.len();
    }
    if keys.just_pressed(KeyCode::KeyG)
        && let Some(drive) = &mut drive
    {
        drive.ghost = drive.ghost.next();
    }
    if keys.just_pressed(KeyCode::Tab)
        && let Some(entry) = library.current()
    {
        let all = runs(entry);
        let i = all.iter().position(|(_, t)| Arc::ptr_eq(t, &reel.trace)).map_or(0, |i| (i + 1) % all.len());
        let (name, trace) = all[i].clone();
        commands.insert_resource(Watch { trace, name, back: reel.back });
    }

    let wind = keys.pressed(KeyCode::ArrowRight) as i32 as f32 - keys.pressed(KeyCode::ArrowLeft) as i32 as f32
        + pads.iter().map(|p| p.get(GamepadButton::RightTrigger2).unwrap_or(0.0) - p.get(GamepadButton::LeftTrigger2).unwrap_or(0.0)).sum::<f32>();
    if wind != 0.0 {
        let fast = if keys.pressed(KeyCode::ShiftLeft) { 0.5 } else { 3.0 };
        reel.seek = Some(reel.at + (wind * fast * dt) as f64 * HZ as f64);
        reel.idle = 0.0;
    }
    // One step of a sixtieth.
    for (key, by) in [(KeyCode::Comma, -4.0), (KeyCode::Period, 4.0)] {
        if keys.just_pressed(key) {
            reel.paused = true;
            reel.seek = Some(reel.at + by);
        }
    }
}

fn play(
    time: Res<Time>,
    mut virt: ResMut<Time<Virtual>>,
    reel: Option<ResMut<Reel>>,
    mut seats: Query<(&mut Seat, &mut Seen)>,
    mut happened: MessageWriter<Happened>,
    mut cleared: MessageWriter<Cleared>,
) {
    let (Some(mut reel), Ok((mut seat, mut seen))) = (reel, seats.single_mut()) else { return };
    let reel = &mut *reel;
    let film = &reel.film;
    let last = film.last() as f64 - 0.01;
    seen.hit = 0.0;
    seen.knocks.clear();
    seen.landed = 0.0;
    let mut to = (reel.at + time.delta_secs_f64() * HZ as f64).min(last);
    if let Some(seek) = reel.seek.take() {
        to = seek.clamp(0.0, last);
        let i = to as usize;
        if (to - reel.at).abs() > 40.0 || i == 0 {
            cleared.write(Cleared);
            seat.starts += 1;
        }
        seat.jump(film.car(i.saturating_sub(1)), film.car(i));
    } else {
        for i in reel.at as usize + 1..=to as usize {
            let events = film.events[film.events.partition_point(|e| e.0 < i)..].iter().take_while(|e| e.0 == i).map(|e| e.1);
            seat.follow(&mut seen, film.car(i), events, &mut happened);
        }
    }
    reel.at = to;
    let i = to as usize;
    let race = &mut seat.race;
    race.started = i >= LEAD;
    race.ticks = i.saturating_sub(LEAD) as u32;
    race.finished = film.finish.filter(|f| i >= *f).map(|_| film.time);
    race.taken.fill(false);
    // Every lap has all of them ahead again.
    let line = film.lap(i).checked_sub(1).map_or(0, |l| film.laps[l]);
    for (_, gate) in film.gates.iter().filter(|g| (line..=i).contains(&g.0)) {
        race.taken[*gate] = true;
    }
    let mut input = reel.trace.run.inputs.get(i.saturating_sub(LEAD)).copied().unwrap_or_default();
    if i < LEAD {
        // The motor sings on the line for a moment.
        input = Input { gas: i > LEAD / 2, ..default() };
    }
    seat.show(&mut seen, input, to.fract() * DT);

    let over = to >= last;
    let pace = if reel.rate == 0 { reel.plan.pace(to as f32) } else { 1.0 };
    virt.set_relative_speed(RATES[reel.rate].0 * pace);
    if over {
        reel.paused = true;
    }
    if reel.paused != virt.is_paused() {
        virt.toggle();
    }
}

/// Points the lens.
fn film(
    mut commands: Commands,
    reel: Option<Res<Reel>>,
    settings: Res<Settings>,
    mut eyes: Query<(Entity, &Eye, &mut Transform, &mut Projection, Option<&mut ChromaticAberration>, Option<&mut Lens>)>,
) {
    let Some(reel) = reel else { return };
    let at = reel.at as f32;
    let mut view = reel.view(at);
    // The same turn for both ends of the open shutter, or the whole picture would smear.
    let shiver = if view.rides { bolted(reel.film.car(at as usize), &reel.track, at, settings.motion()) } else { Quat::IDENTITY };
    view.rot *= shiver;
    let Some((entity, _, mut transform, mut projection, split, lens)) = eyes.iter_mut().find(|e| e.1.0 == 0) else { return };
    *transform = Transform::from_translation(view.eye).with_rotation(view.rot);
    if let Projection::Perspective(p) = &mut *projection {
        p.fov = view.fov.to_radians();
        p.near = if view.rides { 0.08 } else { 0.2 };
    }
    if let Some(mut split) = split {
        split.intensity = 0.0;
    }
    // While the shutter is open the car and the camera move on.
    let open_for = HZ as f32 / 85.0;
    let pose = |at: f32| {
        let (a, b) = (reel.film.car(at.max(0.0) as usize), reel.film.car(at.max(0.0) as usize + 1));
        let t = at.max(0.0).fract();
        Transform::from_translation(a.pos.as_vec3().lerp(b.pos.as_vec3(), t)).with_rotation(a.rot.as_quat().slerp(b.rot.as_quat(), t))
    };
    let (car, car_before) = (pose(at), pose(at - open_for));
    let mut before = reel.view(at - open_for);
    before.rot *= shiver;
    let new = Lens::new(&view, &before, car, car_before, &projection, underside(reel.film.car(at as usize)), at / HZ as f32);
    match lens {
        Some(mut lens) => *lens = new,
        None => {
            commands.entity(entity).insert(new);
        }
    }
}
