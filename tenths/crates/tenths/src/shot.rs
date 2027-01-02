//! Pictures and films of the game without a window and without sound.
//!
//! `--shot out.png`: the auto driver drives and frame after frame is drawn offscreen at a fixed 60 per second.
//! - `--track 0..19`: 0 is the track of the day
//! - `--press 1.5:Right,4:Enter`: keys that a player presses, and when. Nobody else drives, but with `--result` the auto driver does
//! - `--result better`, `slower` or `first`: how the run compares
//! - `--at 3.5`: seconds since the start; several, as in `--at 3.5,8`, write out-1.png, out-2.png
//! - `--car 0..7`: which car
//! - `--garage`: the garage instead of a race
//! - `--school`: the page with the lessons; `--lesson 0..5`: in one of them, where `--script` with Enter ends the teacher's drive
//! - `--look "0 1 1 1 0 1 0 0 24"`: how it looks, as in the file `looks`
//! - `--count`: with the countdown before the start
//! - `--show`: with the show before it too
//! - `--menu`: the page with all tracks instead of a race; with `--home` the first page of the game
//! - `--challenge`: the challenge of today or of `--day`, its page with `--menu`
//! - `--graphics low`, `medium`, `high` or `ultra`
//! - `--party 3`: that many auto drivers race together, or wait in the lobby with `--menu`
//! - `--mode last`, `tag`, `relay`, `bomb` or `mix`: the game they play; `--played 4`: rounds before this one
//! - `--run file`: a saved run drives, against the slower ghost, up to the result
//! - `--again 6.5`: seconds since the start when R is pressed
//! - `--replay 0`: watches a run instead: 0 the best, then the last ones, then the auto driver
//! - `--seek 12.5`: from this second of the race on; `--hour 0..7`; `--weather rain`; `--day 20813`: the daily track of this day
//! - `--ghosts goal`, `tries`, `parts`, `all` or `nobody`
//! - `--orbit turn,height,distance`: look at the car from the side
//! - `--wreck 0.7`: damage of that size, 1 is a wreck. `--cheer 1.2`: the driver that many seconds after the finish
//! - `--inside`: look from behind the wheel
//! - `--notes`: the co-driver calls the corners
//! - `--size 1920x1080`
//! - `--film dir`: every frame up to the last `--at` as a numbered picture, 60 for a second
//! - `--from 3`: the film starts that many seconds in
//! - `--sound out.wav`: what you would hear up to the last `--at`
//! - `--fresh`: somebody who starts for the first time: no best times, the hints, and settings that are kept in `TENTHS_DATA`
//! - `--canvas`: the render scale of the settings, which pictures leave out
//! - `--bench`: no pictures, prints how long the frames took
//! - `--script file`: what hands do in it, a line for each: `2.0 move 800 450`, `2.1 click`, `2.1 hold 1.5` (the mouse
//!   button), `3 key R`, `3 key W 2.5` (held), `4 look 300 20 1.0` (pixels and seconds), `5 wheel -3`, `6 type words`.
//!   In a drive the auto driver has the keys
//!   `7 pad A`, `7 stick 0.5 0 1.0` (the left stick for a second) are a PS4 pad
//! - `--live dir`: the lobby in real time, so real phones and browsers can join and race. A file `dir/ask` with the name
//!   `x` in it takes the picture `dir/x.png`. Prints for every frame what each car does and what the auto driver would do.

use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use tenths_sim::bot::{Bot, Style};

use crate::game::{Screen, Seat, Seen};
use crate::garage::Garage;
use crate::library::Library;
use crate::modes::Mode;
use crate::party::Party;
use crate::pause::{Pause, stopped};

use bevy::app::ScheduleRunnerPlugin;
use bevy::audio::AudioPlugin;
use bevy::camera::{CameraUpdateSystems, RenderTarget};
use bevy::diagnostic::DiagnosticsStore;
use bevy::input::ButtonState;
use bevy::input::gamepad::{GamepadConnection, GamepadConnectionEvent, RawGamepadAxisChangedEvent, RawGamepadButtonChangedEvent, RawGamepadEvent};
use bevy::input::keyboard::{Key, KeyboardInput};
use bevy::input::mouse::{AccumulatedMouseMotion, AccumulatedMouseScroll};
use bevy::prelude::*;
use bevy::render::{Render, RenderApp, RenderPlugin, RenderSystems};
use bevy::render::diagnostic::RenderDiagnosticsPlugin;
use bevy::render::settings::{RenderCreation, WgpuFeatures, WgpuSettings};
use bevy::render::render_resource::{PollType, TextureFormat};
use bevy::render::renderer::{RenderDevice, RenderQueue};
use bevy::render::view::screenshot::{Screenshot, ScreenshotCaptured, save_to_disk};
use bevy::time::TimeUpdateStrategy;
use bevy::window::{ExitCondition, PresentMode};
use bevy::winit::WinitPlugin;
use tenths_sim::run::Run;
use tenths_sim::weather::Weather;

use crate::controls::Page;
use crate::director::LEAD;
use crate::game::{Drive, GhostOf};
use crate::ghosts::company;
use crate::graphics::Level;
use crate::replay::Reel;
use crate::world::Now;

#[derive(Resource, Clone)]
pub struct Shot {
    path: String,
    pub script: Option<Script>,
    pub hall: bool,
    pub school: bool,
    pub lesson: Option<usize>,
    pub challenge: bool,
    pub graphics: Option<Level>,
    at: Vec<f32>,
    pub size: UVec2,
    film: Option<String>,
    from: f32,
    pub sound: Option<String>,
    bench: bool,
    pub fresh: bool,
    pub canvas: bool,
    pub live: Option<String>,
    pub menu: bool,
    pub car: usize,
    /// The view from behind the wheel.
    pub inside: bool,
    /// The co-driver talks.
    pub notes: bool,
    look: Option<String>,
    pub count: bool,
    pub show: bool,
    pub track: usize,
    pub presses: Vec<(f32, KeyCode)>,
    result: Option<String>,
    pub party: usize,
    pub mode: Mode,
    pub mix: bool,
    pub played: u32,
    pub orbit: Option<Vec3>,
    pub run: Option<Run>,
    pub again: Option<f32>,
    pub replay: Option<usize>,
    pub ghosts: GhostOf,
    seek: Option<f32>,
    pub hour: Option<usize>,
    pub weather: Option<Weather>,
    /// The day whose track is the daily one, instead of today.
    pub day: Option<i64>,
    pub wreck: Option<f32>,
    pub cheer: Option<f32>,
}

const FRAME: Duration = Duration::from_nanos(1_000_000_000 / 60);

#[derive(Resource)]
struct Target(Handle<Image>);

impl Shot {
    pub fn from_args() -> Option<Shot> {
        let args: Vec<String> = std::env::args().collect();
        let has = |flag: &str| args.iter().any(|a| a == flag);
        let value = |flag: &str| {
            args.iter()
                .position(|a| a == flag)
                .and_then(|i| args.get(i + 1))
                .cloned()
        };
        let numbers = |s: String, by: char| -> Vec<f32> {
            s.split(by).map(|n| n.parse().expect("a number")).collect()
        };
        if !["--shot", "--film", "--sound", "--bench", "--live"].into_iter().any(has) {
            return None;
        }
        let size = value("--size").map_or(vec![1600.0, 900.0], |s| numbers(s, 'x'));
        Some(Shot {
            path: value("--shot").unwrap_or_default(),
            script: value("--script").map(|f| Script::read(&crate::disk::read_to_string(f).expect("can read the script"))),
            hall: has("--garage"),
            challenge: has("--challenge"),
            graphics: value("--graphics").map(|s| Level::ALL.into_iter().find(|l| l.name().eq_ignore_ascii_case(&s)).expect("a level of the graphics")),
            school: has("--school"),
            lesson: value("--lesson").map(|s| s.parse().expect("a lesson number")),
            at: value("--at").map_or(vec![3.0], |s| numbers(s, ',')),
            size: UVec2::new(size[0] as u32, size[1] as u32),
            film: value("--film"),
            from: value("--from").map_or(0.0, |s| s.parse().expect("seconds")),
            sound: value("--sound"),
            bench: has("--bench"),
            fresh: has("--fresh"),
            canvas: has("--canvas"),
            live: value("--live"),
            menu: has("--menu") || has("--live"),
            car: value("--car").map_or(0, |s| s.parse().expect("a car number")),
            inside: has("--inside"),
            notes: has("--notes"),
            look: value("--look"),
            count: has("--count") || has("--show"),
            show: has("--show"),
            track: value("--track").map_or(1, |s| s.parse().expect("a track number")),
            presses: value("--press").map_or(vec![], |s| {
                s.split(',')
                    .map(|one| {
                        let (at, key) = one.split_once(':').expect("seconds:key");
                        (at.parse().expect("seconds"), key_of(key))
                    })
                    .collect()
            }),
            result: value("--result"),
            party: value("--party").map_or(0, |s| s.parse().expect("a number of players")),
            mode: value("--mode").and_then(|s| Mode::ALL.into_iter().find(|m| m.tag() == s)).unwrap_or_default(),
            mix: value("--mode").as_deref() == Some("mix"),
            played: value("--played").map_or(0, |s| s.parse().expect("a number of rounds")),
            orbit: value("--orbit").map(|s| Vec3::from_slice(&numbers(s, ','))),
            run: value("--run").map(|f| {
                let text = crate::disk::read_to_string(f).expect("can read the run");
                Run::from_text(&text).expect("a saved run")
            }),
            again: value("--again").map(|s| s.parse().expect("seconds")),
            replay: value("--replay").map(|s| s.parse().expect("a number")),
            ghosts: match value("--ghosts").as_deref() {
                Some("goal") => GhostOf::Goal,
                Some("tries") => GhostOf::Tries,
                Some("parts") => GhostOf::Parts,
                Some("nobody") => GhostOf::Nobody,
                _ if has("--fresh") => GhostOf::Goal,
                _ => GhostOf::All,
            },
            seek: value("--seek").map(|s| s.parse().expect("seconds")),
            day: value("--day").map(|s| s.parse().expect("days since 1970")),
            weather: value("--weather").map(|s| Weather::ALL.into_iter().find(|w| w.tag() == s).expect("a weather")),
            hour: value("--hour").map(|s| s.parse().expect("a number")),
            wreck: value("--wreck").map(|s| s.parse().expect("a number")),
            cheer: value("--cheer").map(|s| s.parse().expect("seconds")),
        })
    }
}

impl Shot {
    /// The garage for a picture: everything is open, and `--look` is a line as in the file `looks`.
    pub fn garage(&self) -> Garage {
        let mut garage = Garage { car: self.car, open: true, ..default() };
        if let Some(look) = &self.look {
            garage.looks[self.car] = garage.looks[self.car].read(look);
        }
        garage
    }

    /// The auto driver has the wheel.
    pub fn drives(&self) -> bool {
        self.presses.is_empty() && self.script.is_none() || self.result.is_some()
    }

    /// How a replay opens for a picture.
    pub fn set_up(&self, reel: &mut Reel) {
        if let Some(seek) = self.seek {
            reel.start_at(seek * 240.0 + LEAD as f32);
        }
        reel.idle = 100.0;
    }

    /// Pictures wait for what threads make. A measurement does not, just like the game.
    pub fn waits(&self) -> bool {
        !self.bench
    }

    /// The last frame.
    pub fn end(&self) -> u32 {
        (self.at.iter().fold(0.0f32, |a, b| a.max(*b)) * 60.0) as u32 + 2
    }
}

fn key_of(name: &str) -> KeyCode {
    use KeyCode::*;
    match name {
        "Left" => ArrowLeft,
        "Right" => ArrowRight,
        "Up" => ArrowUp,
        "Down" => ArrowDown,
        "Enter" => Enter,
        "Space" => Space,
        "Esc" => Escape,
        "Tab" => Tab,
        "Del" => Delete,
        _ => {
            const LETTERS: [KeyCode; 26] = [KeyA, KeyB, KeyC, KeyD, KeyE, KeyF, KeyG, KeyH, KeyI, KeyJ, KeyK, KeyL, KeyM, KeyN, KeyO, KeyP, KeyQ, KeyR, KeyS, KeyT, KeyU, KeyV, KeyW, KeyX, KeyY, KeyZ];
            const DIGITS: [KeyCode; 10] = [Digit0, Digit1, Digit2, Digit3, Digit4, Digit5, Digit6, Digit7, Digit8, Digit9];
            let c = name.chars().next().filter(|_| name.len() == 1).expect("a key");
            c.to_digit(10).map(|d| DIGITS[d as usize]).unwrap_or_else(|| LETTERS[(c.to_ascii_lowercase() as usize).checked_sub('a' as usize).expect("a letter")])
        }
    }
}

fn pad_of(name: &str) -> GamepadButton {
    use GamepadButton::*;
    match name {
        "A" => South,
        "B" => East,
        "X" => West,
        "Y" => North,
        "LB" => LeftTrigger,
        "RB" => RightTrigger,
        "Up" => DPadUp,
        "Down" => DPadDown,
        "Left" => DPadLeft,
        "Right" => DPadRight,
        "Select" => Select,
        "Start" => Start,
        _ => panic!("no button {name}"),
    }
}

#[derive(Clone, PartialEq, Debug)]
enum Deed {
    Move(Vec2),
    Button(MouseButton, f32),
    Key(KeyCode, f32),
    Look(Vec2, f32),
    Wheel(f32),
    Type(String),
    Pad(GamepadButton, f32),
    Stick(Vec2, f32),
}

/// What the hands of a player do, and when.
#[derive(Clone)]
pub struct Script(Vec<(f32, Deed)>);

impl Script {
    fn read(text: &str) -> Script {
        let lines = text.lines().map(|l| l.split('#').next().unwrap_or_default().trim()).filter(|l| !l.is_empty());
        let mut deeds: Vec<(f32, Deed)> = lines
            .map(|line| {
                let words: Vec<&str> = line.split_whitespace().collect();
                let number = |i: usize| words.get(i).map(|w| w.parse::<f32>().expect("a number"));
                let deed = match words[1] {
                    "move" => Deed::Move(Vec2::new(number(2).unwrap(), number(3).unwrap())),
                    "click" => Deed::Button(MouseButton::Left, 0.08),
                    "hold" => Deed::Button(MouseButton::Left, number(2).unwrap()),
                    "key" => Deed::Key(key_of(words[2]), number(3).unwrap_or(0.03)),
                    "look" => Deed::Look(Vec2::new(number(2).unwrap(), number(3).unwrap()), number(4).unwrap()),
                    "wheel" => Deed::Wheel(number(2).unwrap()),
                    "type" => Deed::Type(words[2..].join(" ")),
                    "pad" => Deed::Pad(pad_of(words[2]), number(3).unwrap_or(0.05)),
                    "stick" => Deed::Stick(Vec2::new(number(2).unwrap(), number(3).unwrap()), number(4).unwrap()),
                    other => panic!("nobody can {other}"),
                };
                (number(0).unwrap(), deed)
            })
            .collect();
        deeds.sort_by(|a, b| a.0.total_cmp(&b.0));
        Script(deeds)
    }
}

/// Plays the script. In a drive it steers like the auto driver would, with keys.
pub fn play(
    shot: Res<Shot>,
    // The hands also move while the race stands still.
    time: Res<Time<Real>>,
    screen: Res<State<Screen>>,
    (library, pause, page): (Res<Library>, Option<Res<Pause>>, Option<Res<Page>>),
    seats: Query<&Seat>,
    (mut keys, mut buttons): (ResMut<ButtonInput<KeyCode>>, ResMut<ButtonInput<MouseButton>>),
    (mut motion, mut scroll): (ResMut<AccumulatedMouseMotion>, ResMut<AccumulatedMouseScroll>),
    mut typed: MessageWriter<KeyboardInput>,
    (mut raw, mut connected, mut commands, mut pad): (MessageWriter<RawGamepadEvent>, MessageWriter<GamepadConnectionEvent>, Commands, Local<Option<Entity>>),
    mut bot: Local<Option<(u32, Bot)>>,
    mut held: Local<Vec<KeyCode>>,
) {
    let Some(script) = &shot.script else { return };
    let (now, dt) = (time.elapsed_secs(), time.delta_secs());
    let starts = |t: f32| (t / dt).round() == (now / dt).round();
    let has_pad = script.0.iter().any(|(_, d)| matches!(d, Deed::Pad(..) | Deed::Stick(..)));
    let pad = *pad.get_or_insert_with(|| {
        let pad = commands.spawn_empty().id();
        if has_pad {
            let connection = GamepadConnection::Connected { name: "Script".into(), vendor_id: Some(0x054c), product_id: None };
            connected.write(GamepadConnectionEvent { gamepad: pad, connection });
        }
        pad
    });
    for (at, deed) in &script.0 {
        match deed {
            Deed::Pad(button, long) => {
                for (_, value) in [(*at, 1.0), (at + long, 0.0)].into_iter().filter(|(t, _)| starts(*t)) {
                    raw.write(RawGamepadEvent::Button(RawGamepadButtonChangedEvent { gamepad: pad, button: *button, value }));
                }
            }
            Deed::Stick(by, long) => {
                for (_, by) in [(*at, *by), (at + long, Vec2::ZERO)].into_iter().filter(|(t, _)| starts(*t)) {
                    for (axis, value) in [(GamepadAxis::LeftStickX, by.x), (GamepadAxis::LeftStickY, by.y)] {
                        raw.write(RawGamepadEvent::Axis(RawGamepadAxisChangedEvent { gamepad: pad, axis, value }));
                    }
                }
            }
            Deed::Button(button, long) => {
                if starts(*at) {
                    buttons.press(*button);
                } else if starts(at + long.max(dt)) {
                    buttons.release(*button);
                }
            }
            Deed::Key(key, long) => {
                if starts(*at) {
                    keys.press(*key);
                    if *key == KeyCode::Enter {
                        typed.write(stroke(Key::Enter, None));
                    }
                } else if starts(at + long.max(dt)) {
                    keys.release(*key);
                }
            }
            Deed::Look(by, long) if *at <= now && now < at + long => {
                buttons.press(MouseButton::Right);
                let t = (now - at) / long;
                motion.delta = *by * (6.0 * t * (1.0 - t)) * dt / *long;
            }
            Deed::Look(_, long) if starts(at + long) => buttons.release(MouseButton::Right),
            // A turn of the wheel takes a third of a second.
            Deed::Wheel(by) if *at <= now && now < at + 0.33 => scroll.delta.y = by * dt / 0.33,
            Deed::Type(words) => {
                for (i, c) in words.chars().enumerate().filter(|(i, _)| starts(at + *i as f32 * 0.07)) {
                    let _ = i;
                    typed.write(stroke(Key::Character(c.to_string().into()), Some(c.to_string())));
                }
            }
            _ => {}
        }
    }
    for key in held.drain(..) {
        keys.release(key);
    }
    let (Screen::Race | Screen::Lesson, Ok(seat), Some(entry)) = (screen.get(), seats.single(), library.current()) else { return };
    if bot.as_ref().is_none_or(|b| b.0 != seat.starts) {
        *bot = Some((seat.starts, Bot::new(&entry.track, Style { nerve: 38.0, cut: 0.3, slide: 0.0 })));
    }
    // On the page over the race its keys would walk through the lines.
    let Some((_, bot)) = bot.as_mut().filter(|_| seat.race.finished.is_none() && !stopped(pause, page)) else { return };
    let want = bot.drive(&seat.race);
    for (on, key) in [(want.gas, KeyCode::ArrowUp), (want.brake, KeyCode::ArrowDown), (want.steer < -40, KeyCode::ArrowLeft), (want.steer > 40, KeyCode::ArrowRight)] {
        if on {
            keys.press(key);
            held.push(key);
        }
    }
}

fn stroke(logical_key: Key, text: Option<String>) -> KeyboardInput {
    KeyboardInput { key_code: KeyCode::Enter, logical_key, state: ButtonState::Pressed, text: text.map(Into::into), repeat: false, window: Entity::PLACEHOLDER }
}

pub fn press(
    shot: Res<Shot>,
    mut keys: ResMut<ButtonInput<KeyCode>>,
    (mut count, mut frames): (Local<usize>, Local<u32>),
) {
    *frames += 1;
    if let Some(&(_, last)) = shot.presses[..*count].last() {
        keys.release(last);
    }
    if let Some(&(at, key)) = shot.presses.get(*count)
        && *frames as f32 >= at * 60.0
    {
        keys.press(key);
        *count += 1;    }
}

/// The run at the wheel is your best run, so for a picture of the results it has to be compared with something else.
pub fn pretend(shot: Res<Shot>, library: Res<crate::library::Library>, drive: Option<ResMut<Drive>>, mut news: ResMut<crate::garage::News>) {
    let (Some(result), Some(mut drive), Some(entry)) = (&shot.result, drive, library.current()) else { return };
    let Some(mut outcome) = drive.outcome.filter(|o| o.delta == Some(0)) else { return };
    let run = outcome.time;
    // Something slower to be measured against.
    drive.against = company(GhostOf::Tries, entry).pop();
    if result == "better" {
        outcome.time = entry.pilot.run.time;
    }
    if result == "first" {
        news.0 = ["Paint: Glacier", "Wheels: Knives"].map(String::from).into();
    }
    outcome.delta = match result.as_str() {
        "better" => Some(outcome.time as i64 - run as i64),
        "slower" => {
            outcome.time += 412;
            Some(412)
        }
        _ => None,
    };
    outcome.medal = entry.medal(outcome.time);
    drive.outcome = Some(outcome);
}

pub fn add_default_plugins(app: &mut App, shot: Option<&Shot>) {
    // With shared material tables, Intel chips now and then paint a few pixels in the colour of another material.
    let render = RenderPlugin {
        render_creation: RenderCreation::Automatic(Box::new(WgpuSettings {
            disabled_features: Some(WgpuFeatures::TEXTURE_BINDING_ARRAY),
            ..default()
        })),
        synchronous_pipeline_compilation: shot.is_some_and(Shot::waits),
        ..default()
    };
    let Some(shot) = shot else {
        app.add_plugins(DefaultPlugins.set(render).set(WindowPlugin {
            primary_window: Some(Window {
                title: "Tenths".into(),
                name: Some("tenths".into()),
                present_mode: PresentMode::AutoVsync,
                ..default()
            }),
            ..default()
        }));
        return;
    };
    app.add_plugins((
        DefaultPlugins
            .set(WindowPlugin {
                primary_window: None,
                exit_condition: ExitCondition::DontExit,
                ..default()
            })
            .set(render)
            .disable::<WinitPlugin>()
            .disable::<AudioPlugin>(),
        ScheduleRunnerPlugin::run_loop(if shot.live.is_some() { FRAME } else { Duration::ZERO }),
    ))
    .add_plugins(RenderDiagnosticsPlugin)
    .insert_resource(shot.clone())
    .insert_resource(UiScale(crate::hud::scale_of(shot.size.as_vec2())))
    .add_systems(PreStartup, make_target)
    // A camera only looks at its target when it is new.
    .add_systems(PostUpdate, redirect.before(CameraUpdateSystems));
    app.sub_app_mut(RenderApp).add_systems(Render, wait.in_set(RenderSystems::Cleanup));
    if shot.live.is_some() {
        app.add_systems(PostUpdate, live);
    } else {
        app.insert_resource(TimeUpdateStrategy::ManualDuration(FRAME)).add_systems(PostUpdate, take);
    }
}

fn make_target(mut commands: Commands, shot: Res<Shot>, mut images: ResMut<Assets<Image>>) {
    let image = Image::new_target_texture(
        shot.size.x,
        shot.size.y,
        TextureFormat::Rgba8UnormSrgb,
        None,
    );
    commands.insert_resource(Target(images.add(image)));
}

/// Without a window nothing holds the program back: frames pile up on the graphics card until the kernel resets it and
/// the whole desktop stands still. So a frame waits for the one before it, as in a window, and one that takes too long
/// ends the program.
fn wait(device: Res<RenderDevice>, queue: Res<RenderQueue>, mut last: Local<Option<PollType>>) {
    let this = PollType::Wait { submission_index: Some(queue.submit([])), timeout: Some(Duration::from_secs(4)) };
    if let Some(Err(e)) = last.replace(this).map(|before| device.poll(before)) {
        eprintln!("the graphics card is stuck: {e}");
        std::process::exit(9);
    }
}

fn redirect(target: Res<Target>, mut cameras: Query<&mut RenderTarget, With<Camera>>) {
    for mut camera in &mut cameras {
        // The camera for the big screens has a picture of its own.
        if matches!(*camera, RenderTarget::Window(_)) {
            *camera = RenderTarget::Image(target.0.clone().into());
        }
    }
}

fn take(
    mut commands: Commands,
    shot: Res<Shot>,
    target: Res<Target>,
    mut frame: Local<u32>,
    (mut times, mut loading): (Local<Vec<Instant>>, Local<Option<Instant>>),
    mut exit: MessageWriter<AppExit>,
    diagnostics: Res<DiagnosticsStore>,
    now: Res<Now>,
) {
    *frame += 1;
    let end = shot.end();
    if shot.bench {
        // The clock starts when the world is there. Until then it only counts how long that takes.
        if now.track.is_empty() {
            *frame = 0;
            loading.get_or_insert(Instant::now());
            return;
        }
        times.push(Instant::now());
        if *frame == end.max(120) {
            // The first frames set everything up. Other programs slow some frames down, so the quick tenth says most.
            let all: Vec<f64> = times.windows(2).map(|t| (t[1] - t[0]).as_secs_f64() * 1000.0).collect();
            let mut slow: Vec<usize> = (0..all.len()).collect();
            slow.sort_by(|a, b| all[*b].total_cmp(&all[*a]));
            let slow: Vec<String> = slow.into_iter().take(6).map(|i| format!("{:.0} ms at {:.1} s", all[i], i as f32 / 60.0)).collect();
            println!("the world took {:.1} s, slowest frames: {}", loading.map_or(0.0, |l| (times[0] - l).as_secs_f32()), slow.join(", "));
            let mut ms = all[60..].to_vec();
            ms.sort_by(f64::total_cmp);
            let at = |share: f64| ms[(ms.len() as f64 * share) as usize];
            println!(
                "{} frames at {}x{}: mean {:.1} ms, quick tenth {:.1} ms, middle {:.1} ms, slow tenth {:.1} ms, slowest five {:?}",
                ms.len(),
                shot.size.x,
                shot.size.y,
                ms.iter().sum::<f64>() / ms.len() as f64,
                at(0.1),
                at(0.5),
                at(0.9),
                ms.iter().rev().take(5).map(|v| v.round()).collect::<Vec<_>>()
            );
            for d in diagnostics.iter() {
                if let Some(v) = d.smoothed()
                    && d.path().as_str().ends_with("elapsed_gpu")
                    && v > 0.05
                {
                    println!("{:6.2} ms  {}", v, d.path());
                }
            }
            exit.write(AppExit::Success);
        }
        return;
    }
    let mut save = |path: String| {
        commands
            .spawn(Screenshot::image(target.0.clone()))
            .observe(save_to_disk(path));
    };
    if let Some(folder) = &shot.film {
        let first = (shot.from * 60.0) as u32 + 1;
        if (first..=end).contains(&*frame) {
            save(format!("{folder}/{:05}.png", *frame - first));
        }
    } else if !shot.path.is_empty() {
        for (i, at) in shot.at.iter().enumerate() {
            if *frame == (at * 60.0) as u32 + 2 {
                save(if shot.at.len() == 1 {
                    shot.path.clone()
                } else {
                    shot.path.replace(".png", &format!("-{}.png", i + 1))
                });
            }
        }
    }
    // A few frames more, until the last picture has come back from the graphics card.
    if *frame == end + 20 {
        commands.spawn(Screenshot::image(target.0.clone())).observe(
            |_: On<ScreenshotCaptured>, mut exit: MessageWriter<AppExit>| {
                exit.write(AppExit::Success);
            },
        );
    }
}

/// Takes the pictures that are asked for and prints the race for a program that drives with the phones.
fn live(
    mut commands: Commands,
    shot: Res<Shot>,
    target: Res<Target>,
    library: Res<Library>,
    party: Res<Party>,
    seats: Query<(&Seat, &Seen)>,
    mut bots: Local<(u32, Vec<Bot>)>,
) {
    let folder = shot.live.as_deref().unwrap_or_default();
    if let Ok(name) = crate::disk::read_to_string(format!("{folder}/ask")) {
        let _ = crate::disk::remove_file(format!("{folder}/ask"));
        commands.spawn(Screenshot::image(target.0.clone())).observe(save_to_disk(format!("{folder}/{}.png", name.trim())));
    }
    let Some(entry) = library.current() else { return };
    if bots.0 != party.round {
        *bots = (party.round, party.racers.iter().map(|_| Bot::new(&entry.track, Style { nerve: 30.0, cut: 0.0, slide: 0.0 })).collect());
    }
    let now = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_micros() as f64 / 1000.0;
    for (seat, seen) in &seats {
        let Some(bot) = bots.1.get_mut(seat.no) else { continue };
        let want = bot.drive(&seat.race);
        println!(
            "car {now:.1} {} {} {:.4} {} {} {:.1} {} {} {}",
            party.round,
            seat.no,
            seat.race.car.steer,
            seen.gas as u8,
            seen.brake as u8,
            seen.speed,
            want.steer,
            want.gas as u8 | (want.brake as u8) << 1,
            seat.race.finished.is_some() as u8,
        );
    }
}
