//! Runs the race: takes the keys, steps the sim and keeps the best run. The menu shows the same race with the auto
//! driver at the wheel.

use bevy::input::InputSystems;
use bevy::prelude::*;
use tenths_sim::car::{Car, DT};
use tenths_sim::{Event, Input, Race};

use crate::library::{Library, Medal};

#[derive(States, Clone, Copy, PartialEq, Eq, Hash, Debug, Default)]
pub enum Screen {
    #[default]
    Menu,
    Race,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum GhostOf {
    Best,
    Pilot,
    Nobody,
}

/// How the run that just finished compares.
#[derive(Clone, Copy)]
pub struct Outcome {
    pub time: u32,
    /// Against the best run before this one.
    pub delta: Option<i64>,
    pub medal: Option<Medal>,
}

#[derive(Resource)]
pub struct Drive {
    pub index: usize,
    /// At the start line with the springs settled. A restart copies it, so it takes no time.
    fresh: Race,
    pub race: Race,
    before: Car,
    left_over: f64,
    pub ghost: GhostOf,
    pub outcome: Option<Outcome>,
    /// The auto driver has the wheel.
    pub auto: bool,
    rest: f32,
    /// Counts restarts, so the camera and the smoke know when to jump.
    pub starts: u32,
}

/// The car this frame, between its last two steps.
#[derive(Resource, Default)]
pub struct Seen {
    pub pos: Vec3,
    pub rot: Quat,
    pub vel: Vec3,
    pub speed: f32,
    /// Hardest knock since the last frame and where it was.
    pub hit: f32,
    pub hit_at: Vec3,
    pub gas: bool,
    pub brake: bool,
}

#[derive(Message, Clone, Copy)]
pub struct Happened(pub Event);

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
            .init_resource::<Seen>()
            .add_message::<Happened>()
            .add_message::<TrackChanged>()
            .add_systems(PreUpdate, (load, take_wheel, keys, step).chain().in_set(Moved).after(InputSystems));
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
    let Some(entry) = library.current() else { return };
    let index = library.selected;
    if drive.as_ref().is_some_and(|d| d.index == index) {
        return;
    }
    let race = Race::new(&entry.track);
    commands.insert_resource(Drive {
        index,
        fresh: race.clone(),
        before: race.car.clone(),
        race,
        left_over: 0.0,
        ghost: drive.map_or(if shot.is_some() { GhostOf::Pilot } else { GhostOf::Best }, |d| d.ghost),
        outcome: None,
        auto: false,
        rest: 0.0,
        starts: 0,
    });
    changed.write(TrackChanged);
}

/// Hands the car over when the screen changes.
fn take_wheel(screen: Res<State<Screen>>, drive: Option<ResMut<Drive>>, shot: Option<Res<crate::shot::Shot>>) {
    let Some(mut drive) = drive else { return };
    let auto = *screen.get() == Screen::Menu || shot.is_some();
    if drive.auto != auto {
        drive.auto = auto;
        drive.restart();
    }
}

impl Drive {
    /// The ghost's step for this frame and how far it is to the next one.
    pub fn ghost_step(&self) -> (usize, f32) {
        ((self.race.ticks as usize).saturating_sub(1), (self.left_over / DT) as f32)
    }

    pub fn restart(&mut self) {
        self.race = self.fresh.clone();
        self.before = self.race.car.clone();
        self.left_over = 0.0;
        self.outcome = None;
        self.rest = 0.0;
        self.starts += 1;
    }
}

fn keys(
    keys: Res<ButtonInput<KeyCode>>,
    pads: Query<&Gamepad>,
    screen: Res<State<Screen>>,
    mut next: ResMut<NextState<Screen>>,
    mut library: ResMut<Library>,
    drive: Option<ResMut<Drive>>,
) {
    let Some(mut drive) = drive else { return };
    if *screen.get() != Screen::Race || drive.auto {
        return;
    }
    let pad = |button| pads.iter().any(|p| p.just_pressed(button));
    let done = drive.race.finished.is_some();
    if keys.just_pressed(KeyCode::KeyR)
        || pad(GamepadButton::North)
        || done && (keys.just_pressed(KeyCode::Enter) || pad(GamepadButton::South))
    {
        drive.restart();
    }
    if keys.just_pressed(KeyCode::KeyG) {
        drive.ghost = match drive.ghost {
            GhostOf::Best => GhostOf::Pilot,
            GhostOf::Pilot => GhostOf::Nobody,
            GhostOf::Nobody => GhostOf::Best,
        };
    }
    if done && keys.just_pressed(KeyCode::KeyN) {
        let count = library.entries.len();
        library.selected = (library.selected + 1) % count;
    }
    if keys.just_pressed(KeyCode::Escape) || pad(GamepadButton::Start) {
        next.set(Screen::Menu);
    }
}

fn player_input(keys: &ButtonInput<KeyCode>, pads: &Query<&Gamepad>) -> Input {
    let held = |options: [KeyCode; 2]| keys.any_pressed(options);
    let mut steer = held([KeyCode::ArrowRight, KeyCode::KeyD]) as i32 - held([KeyCode::ArrowLeft, KeyCode::KeyA]) as i32;
    steer *= 127;
    let mut input = Input {
        steer: 0,
        gas: held([KeyCode::ArrowUp, KeyCode::KeyW]),
        brake: held([KeyCode::ArrowDown, KeyCode::KeyS]) || keys.pressed(KeyCode::Space),
        respawn: held([KeyCode::Enter, KeyCode::Backspace]),
    };
    for pad in pads {
        let stick = pad.left_stick().x;
        if stick.abs() > 0.08 {
            steer = (stick * 127.0) as i32;
        }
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
    mut library: ResMut<Library>,
    drive: Option<ResMut<Drive>>,
    mut seen: ResMut<Seen>,
    mut happened: MessageWriter<Happened>,
) {
    let Some(mut drive) = drive else { return };
    let drive = &mut *drive;
    let Some(entry) = library.entries[drive.index].clone() else { return };
    let mut input = player_input(&keys, &pads);
    seen.hit = 0.0;
    // After a long hitch the race goes on from where it was, instead of jumping ahead.
    drive.left_over += time.delta_secs_f64().min(0.1);
    while drive.left_over >= DT {
        drive.left_over -= DT;
        if drive.auto {
            // In pictures a slower run is at the wheel, so the auto driver's ghost is there to see.
            let run = if shot.is_some() { entry.best.as_ref().unwrap_or(&entry.pilot) } else { &entry.pilot };
            let run = &run.run.inputs;
            input = run.get(drive.race.ticks as usize).copied().unwrap_or_default();
        }
        drive.before.clone_from(&drive.race.car);
        drive.race.step(input, &entry.track);
        let car = &drive.race.car;
        if car.hit as f32 > seen.hit {
            seen.hit = car.hit as f32;
            seen.hit_at = car.hit_at.as_vec3();
        }
        for &event in &drive.race.events {
            happened.write(Happened(event));
            if event == Event::Respawn {
                drive.before.clone_from(&drive.race.car);
            }
            if let Event::Finish(time) = event {
                drive.outcome = Some(Outcome {
                    time,
                    delta: entry.best.as_ref().map(|b| time as i64 - b.run.time as i64),
                    medal: entry.medal(time),
                });
                if !drive.auto {
                    let inputs = drive.race.inputs.clone();
                    library.keep(tenths_sim::run::Run { track: entry.track.id.clone(), time, inputs });
                }
            }
        }
    }
    if drive.auto && drive.race.finished.is_some() {
        drive.rest += time.delta_secs();
        if drive.rest > 3.0 {
            drive.restart();
        }
    }
    let part = (drive.left_over / DT).clamp(0.0, 1.0);
    let car = &drive.race.car;
    seen.pos = drive.before.pos.lerp(car.pos, part).as_vec3();
    seen.rot = drive.before.rot.as_quat().slerp(car.rot.as_quat(), part as f32);
    seen.vel = car.vel.as_vec3();
    seen.speed = seen.vel.length();
    seen.gas = input.gas && drive.race.finished.is_none();
    seen.brake = input.brake || drive.race.finished.is_some();
}
