//! Runs the race: takes the keys, steps the sim and keeps the best run. The menu shows the same race with the auto
//! driver at the wheel. Racing together lives in `party`.

use bevy::input::InputSystems;
use bevy::prelude::*;
use tenths_sim::car::{Car, DT};
use tenths_sim::track::Track;
use tenths_sim::{Event, Input, Race};

use crate::garage::{CARS, Garage};
use crate::library::{Library, Medal};
use crate::motor::Motor;
use crate::party::Party;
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
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum GhostOf {
    Best,
    Pilot,
    Nobody,
}

/// Time to look at the car and the first corner.
const FIRST: Count = Count { left: 3.0 * 0.8, beat: 0.8 };
/// After a restart you know them.
const AGAIN: Count = Count { left: 3.0 * 0.42, beat: 0.42 };

/// How the run that just finished compares.
#[derive(Clone, Copy)]
pub struct Outcome {
    pub time: u32,
    /// Against the best run before this one.
    pub delta: Option<i64>,
    pub medal: Option<Medal>,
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
    pub paint: usize,
    /// Which of the car designs it is.
    pub car: usize,
}

/// Three, two, one, go.
#[derive(Clone, Copy)]
struct Count {
    left: f32,
    /// Seconds for each number.
    beat: f32,
}

#[derive(Resource)]
pub struct Drive {
    pub index: usize,
    /// At the start line with the springs settled. A restart copies it, so it takes no time.
    pub fresh: Race,
    pub left_over: f64,
    pub ghost: GhostOf,
    pub outcome: Option<Outcome>,
    /// The auto driver has the wheel.
    pub auto: bool,
    count: Option<Count>,
    rest: f32,
    gates: usize,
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
    pub gas: bool,
    pub brake: bool,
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
            .add_message::<Happened>()
            .add_message::<TrackChanged>()
            .add_systems(
                PreUpdate,
                (
                    load,
                    seat,
                    take_wheel,
                    keys,
                    step.run_if(not(in_state(Screen::Party))),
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
    if drive.as_ref().is_some_and(|d| d.index == index) {
        return;
    }
    commands.insert_resource(Drive {
        index,
        fresh: Race::new(&entry.track),
        left_over: 0.0,
        ghost: drive.map_or(
            if shot.is_some() {
                GhostOf::Pilot
            } else {
                GhostOf::Best
            },
            |d| d.ghost,
        ),
        outcome: None,
        auto: false,
        count: (shot.is_none() || shot.is_some_and(|s| s.count)).then_some(FIRST),
        rest: 0.0,
        gates: entry.track.gates.len(),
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
    seats: Query<Entity, With<Seat>>,
    mut was: Local<(usize, Vec<usize>, u32, usize)>,
    mut starts: Local<u32>,
) {
    let Some(drive) = drive else { return };
    let together = *screen.get() == Screen::Party;
    let now = if together {
        (drive.index, party.racers.clone(), party.round, garage.car)
    } else {
        (drive.index, vec![0], 0, garage.car)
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
    for (no, &paint) in was.1.iter().enumerate() {
        let mut race = drive.fresh.clone();
        // Side by side on the line.
        race.car.pos += right * (no as f64 - (count - 1) as f64 / 2.0) * 3.2;
        commands.spawn(Seat {
            no,
            before: race.car.clone(),
            race,
            starts: *starts,
            paint,
            // The first one gets the car picked in the menu, the others the next ones. All drive the same.
            car: (garage.car + paint) % CARS,
        });
    }
}

/// Hands the car over when the screen changes.
fn take_wheel(
    screen: Res<State<Screen>>,
    drive: Option<ResMut<Drive>>,
    mut seats: Query<&mut Seat>,
    shot: Option<Res<crate::shot::Shot>>,
) {
    let Some(mut drive) = drive else { return };
    let auto = match screen.get() {
        Screen::Menu | Screen::Lobby => true,
        Screen::Race => shot.is_some(),
        Screen::Party => false,
    };
    if drive.auto != auto {
        drive.auto = auto;
        if *screen.get() != Screen::Party
            && let Ok(mut seat) = seats.single_mut()
        {
            drive.restart(&mut seat);
            drive.count = (!auto || shot.is_some_and(|s| s.count)).then_some(FIRST);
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
        let car = &self.race.car;
        if car.hit as f32 > seen.hit {
            seen.hit = car.hit as f32;
            seen.hit_at = car.hit_at.as_vec3();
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
        seen.vel = car.vel.as_vec3();
        seen.speed = seen.vel.length();
        seen.gas = input.gas && self.race.finished.is_none();
        seen.brake = input.brake || self.race.finished.is_some();
    }
}

impl Drive {
    /// The ghost's step for this frame and how far it is to the next one.
    pub fn ghost_step(&self, race: &Race) -> (usize, f32) {
        (
            (race.ticks as usize).saturating_sub(1),
            (self.left_over / DT) as f32,
        )
    }

    pub fn gates(&self) -> usize {
        self.gates
    }

    /// The number to call out before the start.
    pub fn counting(&self) -> Option<u32> {
        self.count.map(|c| ((c.left / c.beat).ceil() as u32).clamp(1, 3))
    }

    /// 1 when the first countdown starts, 0 from "one" on. Always 0 after a restart.
    pub fn arriving(&self) -> f32 {
        self.count.filter(|c| c.beat == FIRST.beat).map_or(0.0, |c| (c.left / c.beat - 1.0).max(0.0) / 2.0)
    }

    pub fn restart(&mut self, seat: &mut Seat) {
        seat.race = self.fresh.clone();
        seat.before = seat.race.car.clone();
        seat.starts += 1;
        self.left_over = 0.0;
        self.outcome = None;
        self.count = (!self.auto).then_some(AGAIN);
        self.rest = 0.0;
    }
}

fn keys(
    keys: Res<ButtonInput<KeyCode>>,
    pads: Query<&Gamepad>,
    screen: Res<State<Screen>>,
    mut next: ResMut<NextState<Screen>>,
    mut library: ResMut<Library>,
    drive: Option<ResMut<Drive>>,
    mut seats: Query<&mut Seat>,
) {
    let Some(mut drive) = drive else { return };
    let Ok(mut seat) = seats.single_mut() else {
        return;
    };
    if *screen.get() != Screen::Race || drive.auto {
        return;
    }
    let pad = |button| pads.iter().any(|p| p.just_pressed(button));
    let done = seat.race.finished.is_some();
    if keys.just_pressed(KeyCode::KeyR)
        || pad(GamepadButton::North)
        || done && (keys.just_pressed(KeyCode::Enter) || pad(GamepadButton::South))
    {
        drive.restart(&mut seat);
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

pub fn player_input(keys: &ButtonInput<KeyCode>, pads: &Query<&Gamepad>) -> Input {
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
    now: Option<Res<Now>>,
    mut library: ResMut<Library>,
    drive: Option<ResMut<Drive>>,
    mut seats: Query<(&mut Seat, &mut Seen)>,
    mut happened: MessageWriter<Happened>,
) {
    let Some(mut drive) = drive else { return };
    let drive = &mut *drive;
    let Ok((mut seat, mut seen)) = seats.single_mut() else {
        return;
    };
    let Some(entry) = library.entries[drive.index].clone() else {
        return;
    };
    let mut input = player_input(&keys, &pads);
    seen.hit = 0.0;
    if let Some(count) = &mut drive.count {
        // The track may still be on its way.
        if now.is_none_or(|n| n.track == entry.track.id) {
            count.left -= time.delta_secs().min(0.1);
        }
        if count.left > 0.0 {
            seat.show(&mut seen, input, 0.0);
            return;
        }
        drive.count = None;
    }
    // After a long hitch the race goes on from where it was, instead of jumping ahead.
    drive.left_over += time.delta_secs_f64().min(0.1);
    while drive.left_over >= DT {
        drive.left_over -= DT;
        if drive.auto {
            // In pictures a slower run is at the wheel, so the auto driver's ghost is there to see.
            let run = if shot.is_some() {
                entry.best.as_ref().unwrap_or(&entry.pilot)
            } else {
                &entry.pilot
            };
            let run = &run.run.inputs;
            input = run
                .get(seat.race.ticks as usize)
                .copied()
                .unwrap_or_default();
        }
        // The clock starts by itself, with the gas on for one step: a saved run starts with the first touch of it.
        let go = Input { gas: input.gas || !seat.race.started, ..input };
        seat.step(&mut seen, go, &entry.track, &mut happened);
        for &event in &seat.race.events {
            if let Event::Finish(time) = event {
                drive.outcome = Some(Outcome {
                    time,
                    delta: entry.best.as_ref().map(|b| time as i64 - b.run.time as i64),
                    medal: entry.medal(time),
                });
                if !drive.auto {
                    let inputs = seat.race.inputs.clone();
                    library.keep(tenths_sim::run::Run {
                        track: entry.track.id.clone(),
                        time,
                        inputs,
                    });
                }
            }
        }
    }
    if drive.auto && seat.race.finished.is_some() {
        drive.rest += time.delta_secs();
        if drive.rest > 3.0 {
            drive.restart(&mut seat);
        }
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

    fn game(folder: &Path) -> App {
        let mut app = App::new();
        app.add_plugins((MinimalPlugins, StatesPlugin, GamePlugin))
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

        let slow = lap(&mut app, 20.0);
        assert_eq!(best(&app).unwrap().0, slow);

        press(&mut app, &[KeyCode::KeyR]);
        assert!(
            !race(&mut app).started && app.world().resource::<Drive>().outcome.is_none(),
            "one key puts you back on the line"
        );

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
        std::fs::remove_dir_all(&folder).unwrap();
    }
}
