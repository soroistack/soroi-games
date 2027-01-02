//! Runs the race: takes the keys, steps the sim and keeps the best run. The menu shows the same race with the auto
//! driver at the wheel. Racing together lives in `party`.

use bevy::input::InputSystems;
use bevy::prelude::*;
use tenths_sim::car::{Car, DT, HZ};
use tenths_sim::make::Make;
use tenths_sim::track::Track;
use tenths_sim::{Event, Input, Race, lap_times};

use crate::car_view::PAINT;
use crate::challenge::Days;
use crate::debrief::Debrief;
use crate::flight::parked;
use crate::garage::Garage;
use crate::ghosts::{Ghost, company};
use crate::guide::Guide;
use crate::library::{CHALLENGE, Library, Medal, Pose, SCHOOL, TRACKS};
use crate::livery::Livery;
use crate::mastery::Mastery;
use crate::motor::Motor;
use crate::noise::smoothstep;
use crate::party::Party;
use crate::pause::stopped;
use crate::practice::{self, Drill};
use crate::remote::Remote;
use crate::replay::Watch;
use crate::show::{SHOW, skipped};
use crate::school::{School, Stage, conduct, is_lesson};
use crate::world::Now;

#[derive(States, Clone, Copy, PartialEq, Eq, Hash, Debug, Default)]
pub enum Screen {
    #[default]
    Menu,
    Race,
    /// Phones join here.
    Lobby,
    /// Several players at once.
    Party,
    /// The challenge of the day, with the days before it.
    Challenge,
    /// The cars and how they look.
    Garage,
    /// A run that is over, seen by the cameras along the track.
    Replay,
    /// The lessons to pick from.
    School,
    /// In one of them.
    Lesson,
}

impl Screen {
    /// The page where the road in this place of the library is picked.
    pub fn of(index: usize) -> Screen {
        if index == CHALLENGE { Screen::Challenge } else { Screen::Menu }
    }

    /// The pages with the flight over the track behind them.
    pub fn flies(self) -> bool {
        matches!(self, Screen::Menu | Screen::Challenge)
    }
}

/// Which ghosts drive along.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum GhostOf {
    /// The next medal, or your best run once you have them all.
    Goal,
    /// Your best run and the last ones.
    Tries,
    /// Your best run and the best parts of all runs, put together.
    Parts,
    All,
    Nobody,
}

impl GhostOf {
    pub fn next(self) -> GhostOf {
        match self {
            GhostOf::Goal => GhostOf::Tries,
            GhostOf::Tries => GhostOf::Parts,
            GhostOf::Parts => GhostOf::All,
            GhostOf::All => GhostOf::Nobody,
            GhostOf::Nobody => GhostOf::Goal,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            GhostOf::Goal => "Next goal",
            GhostOf::Tries => "My runs",
            GhostOf::Parts => "Your best parts",
            GhostOf::All => "All",
            GhostOf::Nobody => "Off",
        }
    }
}

/// A run shorter than this many steps is no try to remember.
const TRY: usize = 3 * HZ as usize;

/// Seconds for each number of the countdown: the first time on a track, and when you skip the show before it. When you
/// start over there is none: the car stands on the line and the clock starts with the gas.
const BEAT: f32 = 0.8;
const QUICK_BEAT: f32 = 0.45;

/// How the run that just finished compares.
#[derive(Clone, Copy)]
pub struct Outcome {
    pub time: u32,
    /// Against the best run before this one.
    pub delta: Option<i64>,
    pub medal: Option<Medal>,
}

/// A lap that is done, and your best one before it.
#[derive(Clone, Copy)]
pub struct Lap {
    pub time: u32,
    pub before: Option<u32>,
}

impl Lap {
    pub fn is_best(&self) -> bool {
        self.before.is_none_or(|b| self.time < b)
    }
}

/// Which lap a car is in, counted from 1, and for how long. None on a track without laps.
pub fn lap_of(race: &Race, track: &Track) -> Option<(usize, u32)> {
    let gates = track.gates.len();
    let done = race.splits.len() / gates;
    let from = if done > 0 { race.splits[done * gates - 1] } else { 0 };
    (track.laps > 0).then(|| ((done + 1).min(track.laps), race.time() - from))
}

/// One car on the track with its own view. Alone there is one, together one for each player.
#[derive(Component)]
#[require(Seen, Motor, Transform, Visibility)]
pub struct Seat {
    /// Counts the views from 0.
    pub no: usize,
    pub race: Race,
    before: Car,
    /// Counts restarts, so the camera and the motor know when to jump.
    pub starts: u32,
    /// Which of the car designs it is, and how it looks.
    pub car: usize,
    pub livery: Livery,
    /// The main colour of a player among others.
    pub tint: Option<LinearRgba>,
}

#[derive(Resource)]
pub struct Drive {
    pub index: usize,
    track: String,
    /// At the start line with the springs settled. A restart copies it, so it takes no time.
    pub fresh: Race,
    pub left_over: f64,
    pub ghost: GhostOf,
    pub outcome: Option<Outcome>,
    /// The laps of this run so far.
    pub laps: Vec<Lap>,
    /// The auto driver has the wheel.
    pub auto: bool,
    /// It starts in the middle of the track, so it is no run to keep.
    pub loose: bool,
    /// One part again and again, and what was learned for it.
    pub drill: Drill,
    /// Seconds left of the show before the first start.
    pub show: f32,
    /// Seconds to the start. Below 0 it says "Go".
    count: Option<f32>,
    /// Seconds for each number.
    beat: f32,
    /// Seconds since the finish.
    pub done: f32,
    gates: usize,
    /// Where the car was at each step of the run so far.
    poses: Vec<Pose>,
    /// What the last run was measured against: its name and its drive.
    pub against: Option<Ghost>,
    /// A run that was given up: its inputs, poses and splits.
    given_up: Option<(Vec<Input>, Vec<Pose>, Vec<u32>)>,
}

/// The car this frame, between its last two steps.
#[derive(Component, Default)]
pub struct Seen {
    pub pos: Vec3,
    pub rot: Quat,
    pub vel: Vec3,
    pub speed: f32,
    /// Hardest knock since the last frame and where it was.
    pub hit: f32,
    pub hit_at: Vec3,
    /// The car at every step in which it hit something, so the damage is the same in the replay.
    pub knocks: Vec<Car>,
    /// How fast the car came down on its wheels since the last frame.
    pub landed: f32,
    pub gas: bool,
    pub brake: bool,
    /// Steps since the start, for what moves over the road.
    pub tick: f64,
}

/// What happened to the car with this number.
#[derive(Message, Clone, Copy)]
pub struct Happened(pub usize, pub Event);

/// Set when the track in view changes, so the world is built again.
#[derive(Message)]
pub struct TrackChanged;

/// The race has moved for this frame; everything that draws it runs after.
#[derive(SystemSet, Clone, PartialEq, Eq, Hash, Debug)]
pub struct Moved;

pub struct GamePlugin;

impl Plugin for GamePlugin {
    fn build(&self, app: &mut App) {
        app.init_state::<Screen>()
            .init_resource::<Debrief>()
            .init_resource::<Mastery>()
            .init_resource::<Guide>()
            .add_message::<Happened>()
            .add_message::<TrackChanged>()
            .add_systems(
                PreUpdate,
                (
                    load,
                    seat.run_if(not(in_state(Screen::Garage))),
                    take_wheel,
                    conduct.run_if(in_state(Screen::School).or_else(in_state(Screen::Lesson))),
                    (keys, practice::keys).chain().run_if(not(stopped)),
                    step.run_if(not(in_state(Screen::Party)).and_then(not(in_state(Screen::Replay))).and_then(not(in_state(Screen::Garage))).and_then(not(parked)).and_then(not(stopped))),
                )
                    .chain()
                    .in_set(Moved)
                    .after(InputSystems),
            );
    }
}

/// Puts the selected track in place as soon as it is ready.
fn load(
    mut commands: Commands,
    mut library: ResMut<Library>,
    drive: Option<ResMut<Drive>>,
    shot: Option<Res<crate::shot::Shot>>,
    mut changed: MessageWriter<TrackChanged>,
) {
    if !library.bypass_change_detection().receive() && !library.is_changed() {
        return;
    }
    library.set_changed();
    let Some(entry) = library.current() else {
        return;
    };
    let index = library.selected;
    if drive.as_ref().is_some_and(|d| d.index == index && d.track == entry.track.id) {
        return;
    }
    commands.insert_resource(Drive {
        index,
        track: entry.track.id.clone(),
        loose: false,
        drill: Drill::default(),
        show: 0.0,
        fresh: Race::new(&entry.track),
        left_over: 0.0,
        ghost: drive.map_or(shot.as_ref().map_or(GhostOf::Goal, |s| s.ghosts), |d| d.ghost),
        outcome: None,
        laps: Vec::new(),
        against: None,
        auto: false,
        count: (shot.is_none() || shot.is_some_and(|s| s.count)).then_some(3.0 * BEAT),
        beat: BEAT,
        done: 0.0,
        gates: entry.track.gates.len(),
        poses: Vec::new(),
        given_up: None,
    });
    changed.write(TrackChanged);
}

/// Puts one car on the line, or one for each player when they race together.
fn seat(
    mut commands: Commands,
    screen: Res<State<Screen>>,
    drive: Option<Res<Drive>>,
    party: Res<Party>,
    garage: Res<Garage>,
    days: Option<Res<Days>>,
    seats: Query<Entity, With<Seat>>,
    mut was: Local<(String, Vec<usize>, u32, usize, Vec<Livery>)>,
    mut starts: Local<u32>,
) {
    let Some(drive) = drive else { return };
    let together = *screen.get() == Screen::Party;
    // The challenge lends you a car, in the colours that yours of that kind has.
    let alone = days.filter(|_| drive.index == CHALLENGE).and_then(|d| d.car()).unwrap_or(garage.car);
    let now = if together {
        let looks = party.racers.iter().map(|&r| party.look(r, &garage).1).collect();
        (drive.track.clone(), party.racers.clone(), party.round, garage.car, looks)
    } else {
        (drive.track.clone(), vec![0], 0, alone, vec![garage.look(alone)])
    };
    if *was == now {
        return;
    }
    *was = now;
    for e in &seats {
        commands.entity(e).despawn();
    }
    let track = &drive.fresh.car;
    let right = track.rot * bevy::math::DVec3::X;
    let count = was.1.len();
    *starts += 1000;
    for (no, &who) in was.1.iter().enumerate() {
        let mut race = drive.fresh.clone();
        let car = match drive.index {
            _ if together => party.look(who, &garage).0,
            // The teacher drives the usual car.
            SCHOOL if Make::of(garage.car) != Make::Usual => 0,
            _ => alone,
        };
        if together {
            race.car.make = Make::of(car);
        }
        // Side by side on the line.
        race.car.pos += right * (no as f64 - (count - 1) as f64 / 2.0) * 3.2;
        // It also stands on the line while a page is open and no time goes by.
        let seen = Seen { pos: race.car.pos.as_vec3(), rot: race.car.rot.as_quat(), ..default() };
        commands.spawn((
            Seat {
                no,
                before: race.car.clone(),
                race,
                starts: *starts,
                car,
                livery: was.4[no],
                tint: together.then_some(PAINT[who]),
            },
            seen,
        ));
    }
}

/// Hands the car over when the screen changes.
fn take_wheel(
    screen: Res<State<Screen>>,
    drive: Option<ResMut<Drive>>,
    mut seats: Query<&mut Seat>,
    shot: Option<Res<crate::shot::Shot>>,
    school: Option<Res<School>>,
) {
    let Some(mut drive) = drive else { return };
    let auto = match screen.get() {
        Screen::Menu | Screen::Lobby | Screen::Garage | Screen::Challenge | Screen::School => true,
        Screen::Lesson => school.is_some_and(|s| s.stage == Stage::Watch),
        Screen::Race => shot.as_ref().is_some_and(|s| s.drives()),
        Screen::Party => false,
        Screen::Replay => return,
    };
    if drive.auto != auto {
        drive.auto = auto;
        if *screen.get() != Screen::Party
            && let Ok(mut seat) = seats.single_mut()
        {
            drive.restart(&mut seat);
            drive.count = ((!auto || shot.as_ref().is_some_and(|s| s.count))).then_some(3.0 * BEAT);
            drive.beat = BEAT;
            let wanted = shot.as_ref().map_or(drive.count.is_some(), |s| s.show);
            drive.show = if *screen.get() == Screen::Race && wanted { SHOW } else { 0.0 };
        }
    }
}

impl Seat {
    /// One step of the sim.
    pub fn step(
        &mut self,
        seen: &mut Seen,
        input: Input,
        track: &Track,
        happened: &mut MessageWriter<Happened>,
    ) {
        self.before.clone_from(&self.race.car);
        self.race.step(input, track);
        self.feel(seen, happened);
    }

    /// One step in practice, where the finish is a checkpoint like any other: no page and no crowd.
    fn rehearse(&mut self, seen: &mut Seen, input: Input, track: &Track, happened: &mut MessageWriter<Happened>) {
        self.before.clone_from(&self.race.car);
        self.race.step(input, track);
        let gate = self.race.splits.len().saturating_sub(1);
        for event in &mut self.race.events {
            if let Event::Finish(time) = *event {
                *event = Event::Checkpoint(gate, time);
            }
        }
        self.feel(seen, happened);
    }

    /// One step of a run that is known already.
    pub fn follow(&mut self, seen: &mut Seen, car: &Car, events: impl Iterator<Item = Event>, happened: &mut MessageWriter<Happened>) {
        self.before.clone_from(&self.race.car);
        self.race.car.clone_from(car);
        self.race.events.clear();
        self.race.events.extend(events);
        self.feel(seen, happened);
    }

    /// Puts the car somewhere else in the run.
    pub fn jump(&mut self, before: &Car, car: &Car) {
        self.before.clone_from(before);
        self.race.car.clone_from(car);
    }

    fn feel(&mut self, seen: &mut Seen, happened: &mut MessageWriter<Happened>) {
        let car = &self.race.car;
        if car.hit > 1.6 {
            seen.knocks.push(car.clone());
        }
        if car.hit as f32 > seen.hit {
            seen.hit = car.hit as f32;
            seen.hit_at = car.hit_at.as_vec3();
        }
        if self.before.air_time > 0.15 && car.air_time == 0.0 && !self.race.events.contains(&Event::Respawn) {
            seen.landed = seen.landed.max(-self.before.vel.dot(self.before.up()) as f32);
        }
        for &event in &self.race.events {
            happened.write(Happened(self.no, event));
            if event == Event::Respawn {
                self.before.clone_from(&self.race.car);
            }
        }
    }

    /// Where the car is seen this frame, between its last two steps.
    pub fn show(&self, seen: &mut Seen, input: Input, left_over: f64) {
        let part = (left_over / DT).clamp(0.0, 1.0);
        let car = &self.race.car;
        seen.pos = self.before.pos.lerp(car.pos, part).as_vec3();
        seen.rot = self
            .before
            .rot
            .as_quat()
            .slerp(car.rot.as_quat(), part as f32);
        seen.tick = car.tick as f64 - if car.tick > self.before.tick { 1.0 - part } else { 0.0 };
        seen.vel = car.vel.as_vec3();
        seen.speed = seen.vel.length();
        let over = self.race.finished.is_some() || self.race.out;
        seen.gas = input.gas && !over;
        seen.brake = input.brake || over;
    }
}

impl Drive {
    pub fn gates(&self) -> usize {
        self.gates
    }

    /// The number to call out before the start.
    pub fn counting(&self) -> Option<u32> {
        self.count_share().map(|share| ((share * 3.0).ceil() as u32).clamp(1, 3))
    }

    /// From 1 to 0 while the countdown runs.
    pub fn count_share(&self) -> Option<f32> {
        self.count.filter(|&left| left > 0.0 && self.show == 0.0).map(|left| left / (3.0 * self.beat))
    }

    /// The show was cut short or there was none, so everybody is out of the way at once.
    pub fn hurried(&self) -> bool {
        self.beat == QUICK_BEAT
    }

    /// The moment after the countdown.
    pub fn go(&self) -> bool {
        self.count.is_some_and(|left| left <= 0.0)
    }

    /// 1 when the countdown starts, 0 from "one" on. Always 0 when you skipped the show or start over.
    pub fn arriving(&self) -> f32 {
        self.count.filter(|_| self.beat == BEAT && self.show == 0.0).map_or(0.0, |left| (left / BEAT - 1.0).max(0.0) / 2.0)
    }

    /// How fast time goes: the car crosses the finish slowly and then rolls out. The run is over by then, so its time
    /// stays the same.
    fn pace(&self) -> f32 {
        if self.outcome.is_none() { 1.0 } else { 0.2 + 0.8 * smoothstep(0.5, 1.4, self.done) }
    }

    /// A run that ends here is still a try to remember.
    fn give_up(&mut self, seat: &mut Seat) {
        let poses = std::mem::take(&mut self.poses);
        if poses.len() > TRY && seat.race.finished.is_none() && !self.loose {
            self.given_up = Some((std::mem::take(&mut seat.race.inputs), poses, std::mem::take(&mut seat.race.splits)));
        }
    }

    /// Goes on from the middle of a run, for practice.
    pub fn put(&mut self, seat: &mut Seat, race: Race, poses: Vec<Pose>) {
        self.give_up(seat);
        self.poses = poses;
        seat.race = race;
        seat.before = seat.race.car.clone();
        seat.starts += 1;
        self.loose = true;
        self.left_over = 0.0;
        self.outcome = None;
        self.laps.clear();
        self.count = None;
        self.beat = QUICK_BEAT;
        self.done = 0.0;
    }

    pub fn restart(&mut self, seat: &mut Seat) {
        self.give_up(seat);
        if self.drill.bout.take().is_some() {
            self.loose = false;
        }
        seat.race = self.fresh.clone();
        seat.before = seat.race.car.clone();
        seat.starts += 1;
        self.left_over = 0.0;
        self.outcome = None;
        self.laps.clear();
        self.count = None;
        self.beat = QUICK_BEAT;
        self.show = 0.0;
        self.done = 0.0;
    }
}

fn keys(
    mut commands: Commands,
    keys: Res<ButtonInput<KeyCode>>,
    pads: Query<&Gamepad>,
    screen: Res<State<Screen>>,
    mut next: ResMut<NextState<Screen>>,
    mut library: ResMut<Library>,
    drive: Option<ResMut<Drive>>,
    mut seats: Query<&mut Seat>,
    shot: Option<Res<crate::shot::Shot>>,
    (mut page, sheet): (ResMut<Debrief>, Res<Mastery>),
) {
    let Some(mut drive) = drive else { return };
    let Ok(mut seat) = seats.single_mut() else {
        return;
    };
    if *screen.get() != Screen::Race || drive.auto && shot.is_none_or(|s| s.presses.is_empty()) {
        return;
    }
    let pad = |button| pads.iter().any(|p| p.just_pressed(button));
    let practice = drive.drill.on();
    let done = seat.race.finished.is_some() && !practice;
    // A page over the result closes first. The one with the corners does so itself.
    let back = keys.just_pressed(KeyCode::Escape) || pad(GamepadButton::Start) || pad(GamepadButton::East);
    if done && (sheet.open || page.0 && back) {
        page.0 = false;
        return;
    }
    // Practice has its own ways to go on.
    if !practice && (keys.just_pressed(KeyCode::KeyR) || pad(GamepadButton::North) || done && (keys.just_pressed(KeyCode::Enter) || pad(GamepadButton::South)))
    {
        drive.restart(&mut seat);
    }
    if keys.just_pressed(KeyCode::KeyG) || pad(GamepadButton::LeftTrigger) {
        drive.ghost = drive.ghost.next();
    }
    if done
        && (keys.just_pressed(KeyCode::KeyV) || pad(GamepadButton::DPadUp))
        && let Some(watch) = Watch::newest(&library)
    {
        commands.insert_resource(watch);
        next.set(Screen::Replay);
    }
    // The brake is on the same button, so not in the first moment.
    if done && drive.done > 1.0 && library.selected < TRACKS && (keys.just_pressed(KeyCode::KeyN) || pad(GamepadButton::West)) {
        library.step(1);
    }
    // Before the finish this opens the pause.
    if done && (keys.just_pressed(KeyCode::Escape) || pad(GamepadButton::Start)) {
        next.set(Screen::of(drive.index));
    }
}

pub fn player_input<'a>(keys: &ButtonInput<KeyCode>, pads: impl IntoIterator<Item = &'a Gamepad>) -> Input {
    let held = |options: [KeyCode; 2]| keys.any_pressed(options);
    let mut steer = held([KeyCode::ArrowRight, KeyCode::KeyD]) as i32
        - held([KeyCode::ArrowLeft, KeyCode::KeyA]) as i32;
    steer *= 127;
    let mut input = Input {
        steer: 0,
        gas: held([KeyCode::ArrowUp, KeyCode::KeyW]),
        brake: held([KeyCode::ArrowDown, KeyCode::KeyS]) || keys.pressed(KeyCode::Space),
        respawn: held([KeyCode::Enter, KeyCode::Backspace]),
    };
    for pad in pads {
        const DEAD: f32 = 0.08;
        let stick = pad.left_stick().x;
        if stick.abs() > DEAD {
            // Finer near the middle, for small corrections at speed.
            let far = ((stick.abs() - DEAD) / (0.97 - DEAD)).min(1.0).powf(1.4);
            steer = (far * 127.0 * stick.signum()) as i32;
        }
        let pressed = |button| pad.pressed(button) as i32;
        steer += 127 * (pressed(GamepadButton::DPadRight) - pressed(GamepadButton::DPadLeft));
        input.gas |= pad.pressed(GamepadButton::RightTrigger2) || pad.pressed(GamepadButton::South);
        input.brake |= pad.pressed(GamepadButton::LeftTrigger2) || pad.pressed(GamepadButton::West);
        input.respawn |= pad.pressed(GamepadButton::East);
    }
    input.steer = steer.clamp(-127, 127) as i8;
    input
}

fn step(
    time: Res<Time>,
    keys: Res<ButtonInput<KeyCode>>,
    pads: Query<&Gamepad>,
    shot: Option<Res<crate::shot::Shot>>,
    now: Option<Res<Now>>,
    remote: Option<Res<Remote>>,
    mut library: ResMut<Library>,
    drive: Option<ResMut<Drive>>,
    mut seats: Query<(&mut Seat, &mut Seen)>,
    mut happened: MessageWriter<Happened>,
    mut school: Option<ResMut<School>>,
) {
    let Some(mut drive) = drive else { return };
    let drive = &mut *drive;
    let Ok((mut seat, mut seen)) = seats.single_mut() else {
        return;
    };
    let Some(entry) = library.entries[drive.index].clone() else {
        return;
    };
    if let Some((inputs, poses, splits)) = drive.given_up.take() {
        library.tried(drive.index, inputs, poses, splits, 0);
    }
    let mut input = player_input(&keys, &pads);
    if let Some(remote) = &remote {
        input = remote.with(input);
    }
    seen.hit = 0.0;
    seen.knocks.clear();
    seen.landed = 0.0;
    if let Some(shot) = &shot
        && let Some(at) = shot.again
        && (at..at + time.delta_secs()).contains(&time.elapsed_secs())
    {
        drive.restart(&mut seat);
    }
    // The teacher waits until the road is there.
    if drive.auto && is_lesson(&entry.track) && now.as_ref().is_some_and(|n| n.track != entry.track.id) {
        seat.show(&mut seen, input, 0.0);
        return;
    }
    if drive.show > 0.0 {
        if skipped(&keys, &pads) {
            drive.show = 0.0;
            drive.beat = QUICK_BEAT;
            drive.count = Some(3.0 * QUICK_BEAT);
        } else if now.as_ref().is_none_or(|n| n.track == entry.track.id) {
            drive.show = (drive.show - time.delta_secs().min(0.1)).max(0.0);
        }
        seat.show(&mut seen, input, 0.0);
        return;
    }
    if let Some(count) = &mut drive.count {
        // The track may still be on its way.
        if now.is_none_or(|n| n.track == entry.track.id) {
            *count -= time.delta_secs().min(0.1);
        }
        if *count > 0.0 {
            seat.show(&mut seen, input, 0.0);
            return;
        }
        if *count < -0.7 {
            drive.count = None;
        }
    }
    if drive.drill.holds(time.delta_secs()) {
        seat.show(&mut seen, input, 0.0);
        return;
    }
    // After a long hitch the race goes on from where it was, instead of jumping ahead.
    let pace = if drive.auto && shot.is_none() { 1.0 } else { drive.pace() };
    drive.left_over += time.delta_secs_f64().min(0.1) * pace as f64;
    if seat.race.finished.is_some() {
        drive.done += time.delta_secs();
    }
    while drive.left_over >= DT {
        drive.left_over -= DT;
        if drive.auto {
            // In pictures a slower run is at the wheel, so the auto driver's ghost is there to see.
            let run = match &shot {
                Some(shot) => shot.run.as_ref().unwrap_or(&entry.best.as_ref().unwrap_or(&entry.pilot).run),
                None => &entry.pilot.run,
            };
            input = run
                .inputs
                .get(seat.race.ticks as usize)
                .copied()
                .unwrap_or_default();
        }
        // After the countdown the clock starts by itself, with the gas on for one step: a saved run starts with the
        // first touch of it.
        let go = Input { gas: input.gas || drive.go() && !seat.race.started, ..input };
        let driving = seat.race.finished.is_none() && !seat.race.out;
        // In pictures the auto driver stands in for you.
        let by_hand = !drive.auto || shot.is_some() && !is_lesson(&entry.track);
        if drive.drill.on() {
            seat.rehearse(&mut seen, go, &entry.track, &mut happened);
        } else {
            seat.step(&mut seen, go, &entry.track, &mut happened);
        }
        if is_lesson(&entry.track)
            && let Some(judge) = school.as_mut().and_then(|s| s.judge.as_mut())
        {
            judge.step(&seat.race, &entry.track);
        }
        if by_hand && driving && seat.race.started {
            drive.poses.push(Pose::of(&seat.race));
            if !is_lesson(&entry.track) {
                drive.drill.passed(&seat.race, &drive.poses, &entry.track);
            }
        }
        for &event in &seat.race.events {
            let lap = match event {
                Event::Lap(_, lap) => Some(lap),
                Event::Finish(_) if entry.track.laps > 0 => lap_times(&seat.race.splits, entry.track.gates.len()).pop(),
                _ => None,
            };
            if let Some(time) = lap.filter(|_| by_hand) {
                drive.laps.push(Lap { time, before: library.lapped(drive.index, time) });
            }
            if let Event::Finish(time) = event {
                drive.outcome = Some(Outcome {
                    time,
                    delta: entry.best.as_ref().map(|b| time as i64 - b.run.time as i64),
                    medal: entry.medal(time),
                });
                if by_hand {
                    drive.against = company(GhostOf::Tries, &entry).into_iter().next();
                    let poses = std::mem::take(&mut drive.poses);
                    library.tried(drive.index, seat.race.inputs.clone(), poses, seat.race.splits.clone(), time);
                }
            }
        }
    }
    if drive.drill.rested(time.delta_secs()) {
        practice::again(drive, &mut seat);
    }
    if drive.auto && drive.done > 3.0 && shot.is_none_or(|s| s.run.is_none()) {
        drive.restart(&mut seat);
    }
    seat.show(&mut seen, input, drive.left_over);
}

#[cfg(test)]
mod tests {
    use std::path::Path;
    use std::time::Duration;

    use bevy::state::app::StatesPlugin;
    use bevy::time::TimeUpdateStrategy;
    use tenths_sim::bot::{Bot, Style};

    use super::*;
    use crate::garage::{GaragePlugin, News};
    use crate::library::TRACKS;

    fn game(folder: &Path) -> App {
        let mut app = App::new();
        app.add_plugins((MinimalPlugins, StatesPlugin, GamePlugin, GaragePlugin))
            .init_resource::<Party>()
            .init_resource::<Garage>()
            .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs_f64(
                1.0 / 60.0,
            )))
            .init_resource::<ButtonInput<KeyCode>>()
            .insert_resource(Library::in_folder(folder, 1))
            .insert_state(Screen::Race);
        while !app.world().contains_resource::<Drive>() {
            app.update();
        }
        app.update();
        app
    }

    fn press(app: &mut App, held: &[KeyCode]) {
        let mut keys = app.world_mut().resource_mut::<ButtonInput<KeyCode>>();
        keys.clear();
        for key in [
            KeyCode::KeyW,
            KeyCode::KeyA,
            KeyCode::KeyS,
            KeyCode::KeyD,
            KeyCode::KeyR,
        ] {
            if held.contains(&key) {
                keys.press(key)
            } else {
                keys.release(key)
            }
        }
        app.update();
    }

    fn race(app: &mut App) -> Race {
        let world = app.world_mut();
        world.query::<&Seat>().single(world).unwrap().race.clone()
    }

    /// Drives to the finish with the keys, frame by frame like a player.
    fn lap(app: &mut App, nerve: f64) -> u32 {
        let track = app
            .world()
            .resource::<Library>()
            .current()
            .unwrap()
            .track
            .clone();
        let mut bot = Bot::new(&track, Style { nerve, cut: 0.0, slide: 0.0 });
        for _ in 0..60 * 60 {
            let race = race(app);
            if let Some(time) = race.finished {
                return time;
            }
            let want = bot.drive(&race);
            let mut held = Vec::new();
            if want.gas {
                held.push(KeyCode::KeyW);
            }
            if want.brake {
                held.push(KeyCode::KeyS);
            }
            if want.steer < -40 {
                held.push(KeyCode::KeyA);
            }
            if want.steer > 40 {
                held.push(KeyCode::KeyD);
            }
            press(app, &held);
        }
        panic!("did not finish");
    }

    #[test]
    fn a_better_run_becomes_the_ghost_and_is_still_there_next_time() {
        let folder = std::env::temp_dir().join(format!("tenths-test-{}", std::process::id()));
        let mut app = game(&folder);
        let best = |app: &App| {
            let entry = app.world().resource::<Library>().current().unwrap().clone();
            entry.best.map(|b| (b.run.time, b.poses.len()))
        };
        assert_eq!(best(&app), None);
        while app.world().resource::<Library>().entries[..TRACKS].iter().any(Option::is_none) {
            app.update();
        }

        let slow = lap(&mut app, 20.0);
        assert_eq!(best(&app).unwrap().0, slow);
        app.update();
        assert!(!app.world().resource::<News>().0.is_empty(), "a first medal opens a look");

        press(&mut app, &[KeyCode::KeyR]);
        assert!(
            !race(&mut app).started && app.world().resource::<Drive>().outcome.is_none(),
            "one key puts you back on the line"
        );
        for _ in 0..60 {
            press(&mut app, &[]);
        }
        assert!(!race(&mut app).started, "the clock waits for the gas");
        for _ in 0..2 {
            press(&mut app, &[KeyCode::KeyW]);
        }
        assert!(race(&mut app).started, "and nothing holds the car");
        press(&mut app, &[KeyCode::KeyR]);

        let fast = lap(&mut app, 35.0);
        assert!(fast < slow);
        let outcome = app.world().resource::<Drive>().outcome.unwrap();
        assert_eq!(outcome.delta, Some(fast as i64 - slow as i64));
        assert_eq!(best(&app).unwrap().0, fast);

        // A slower run changes nothing.
        press(&mut app, &[KeyCode::KeyR]);
        lap(&mut app, 20.0);
        let kept = best(&app);
        assert_eq!(kept.unwrap().0, fast);

        let next_time = game(&folder);
        assert_eq!(best(&next_time), kept);
        crate::disk::remove_dir_all(&folder).unwrap();
    }
}
