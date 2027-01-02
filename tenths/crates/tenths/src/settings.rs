//! What the player set: graphics, sound and controls. It is kept in the file `settings` next to the best runs, with the
//! last track and the hints that were seen.

use bevy::input::gamepad::{AxisSettings, GamepadSettings};
use bevy::prelude::*;
use bevy::window::{MonitorSelection, PresentMode, PrimaryWindow, WindowMode};
use tenths_sim::weather::Weather;

use crate::game::Screen;
use crate::graphics::{Graphics, LIMITS, Level, Measure};
use crate::hud::{DIM, Fonts};
use crate::library::{Library, TRACKS, folder};
use crate::shot::Shot;
use crate::weather::TIMES;

/// The loudest step of the two volumes.
pub const LOUDEST: usize = 10;

/// The steps of the field of view in degrees, as high as the picture is.
pub const VIEWS: [f32; 7] = [52.0, 56.0, 60.0, 64.0, 70.0, 76.0, 82.0];
/// The one the camera was made for.
pub const VIEW: usize = 3;
/// How much the camera shakes.
pub const SWAYS: [f32; 4] = [0.0, 0.5, 1.0, 1.5];

/// How far the stick has to go for a full turn of the wheel.
const TURNS: [f32; 3] = [1.0, 0.82, 0.66];
/// How far the stick moves before anything happens. Old sticks do not come back to the middle.
const DEADS: [f32; 2] = [0.05, 0.16];

#[derive(Resource, Clone, PartialEq, Debug)]
pub struct Settings {
    pub sound: usize,
    pub music: usize,
    pub full: bool,
    pub level: Level,
    /// What the measure at the first start found.
    pub measured: Option<Level>,
    /// The parts that were set by hand.
    own: Graphics,
    /// One of the `VIEWS`, of the `SWAYS` and of the `LIMITS`.
    pub view: usize,
    pub sway: usize,
    pub limit: usize,
    pub sync: bool,
    pub rate: bool,
    /// One of the `TURNS` and one of the `DEADS`.
    pub turn: usize,
    pub dead: usize,
    pub shake: bool,
    /// One bit for each hint that was seen.
    pub hints: u32,
    /// The track of the last race.
    last: Option<usize>,
    /// The choice for all tracks. None is what each track has itself.
    pub weather: Option<Weather>,
    pub hour: Option<usize>,
    /// Pictures and checks save nothing.
    kept: bool,
}

impl Default for Settings {
    fn default() -> Settings {
        Settings {
            sound: LOUDEST,
            music: LOUDEST,
            full: false,
            level: Level::Auto,
            measured: None,
            own: Level::High.parts(),
            view: VIEW,
            sway: 2,
            limit: 0,
            sync: true,
            rate: false,
            turn: 0,
            dead: 0,
            shake: true,
            hints: 0,
            last: None,
            weather: None,
            hour: None,
            kept: false,
        }
    }
}

impl Settings {
    pub fn load() -> Settings {
        let text = folder().and_then(|f| crate::disk::read_to_string(f.join("settings")).ok()).unwrap_or_default();
        Settings { kept: true, ..Settings::read(&text) }
    }

    fn read(text: &str) -> Settings {
        let mut all = Settings::default();
        for (name, value) in text.lines().filter_map(|l| l.split_once(' ')) {
            let number = value.parse::<usize>().ok();
            let up_to = |most: usize, now: usize| number.map_or(now, |n| n.min(most));
            match name {
                "sound" => all.sound = up_to(LOUDEST, all.sound),
                "music" => all.music = up_to(LOUDEST, all.music),
                "full" if !cfg!(target_arch = "wasm32") => all.full = value == "1",
                "level" => all.level = Level::ALL[up_to(Level::ALL.len() - 1, 0)],
                "measured" => all.measured = number.filter(|n| (1..5).contains(n)).map(|n| Level::ALL[n]),
                "own" => {
                    let numbers: Vec<usize> = value.split(' ').filter_map(|n| n.parse().ok()).collect();
                    if let Ok(numbers) = numbers.try_into() {
                        all.own = Graphics::of(numbers);
                    }
                }
                "view" => all.view = up_to(VIEWS.len() - 1, VIEW),
                "sway" => all.sway = up_to(SWAYS.len() - 1, 2),
                "limit" => all.limit = up_to(LIMITS.len() - 1, 0),
                "sync" => all.sync = value == "1",
                "rate" => all.rate = value == "1",
                "turn" => all.turn = up_to(TURNS.len() - 1, 0),
                "dead" => all.dead = up_to(DEADS.len() - 1, 0),
                "shake" => all.shake = value == "1",
                "hints" => all.hints = value.parse().unwrap_or(0),
                "last" => all.last = number.filter(|n| *n < TRACKS),
                "weather" => all.weather = Weather::ALL.into_iter().find(|w| w.tag() == value),
                "hour" => all.hour = number.filter(|n| TIMES.iter().any(|t| t.0 == *n)),
                _ => {}
            }
        }
        all
    }

    fn write(&self) -> String {
        let place = |level: Level| Level::ALL.iter().position(|l| *l == level).unwrap_or(0).to_string();
        let own = self.own.numbers().map(|n| n.to_string()).join(" ");
        let number = |n: Option<usize>| n.map_or("-".into(), |n| n.to_string());
        [
            ("sound", self.sound.to_string()),
            ("music", self.music.to_string()),
            ("full", (self.full as u8).to_string()),
            ("level", place(self.level)),
            ("measured", self.measured.map_or("-".into(), place)),
            ("own", own),
            ("view", self.view.to_string()),
            ("sway", self.sway.to_string()),
            ("limit", self.limit.to_string()),
            ("sync", (self.sync as u8).to_string()),
            ("rate", (self.rate as u8).to_string()),
            ("turn", self.turn.to_string()),
            ("dead", self.dead.to_string()),
            ("shake", (self.shake as u8).to_string()),
            ("hints", self.hints.to_string()),
            ("last", number(self.last)),
            ("weather", self.weather.map_or("-".into(), |w| w.tag().to_string())),
            ("hour", number(self.hour)),
        ]
        .map(|(name, value)| format!("{name} {value}\n"))
        .concat()
    }

    fn save(&self) {
        let Some(folder) = folder().filter(|_| self.kept) else { return };
        if let Err(e) = crate::disk::create_dir_all(&folder).and_then(|_| crate::disk::write(folder.join("settings"), self.write())) {
            warn!("could not save the settings: {e}");
        }
    }

    /// How loud everything but the music is, from 0 to 1.
    pub fn loud(&self) -> f32 {
        share(self.sound)
    }

    pub fn loud_music(&self) -> f32 {
        share(self.music)
    }

    /// The track that the large button of the home drives: the one of the last race.
    pub fn last_track(&self) -> usize {
        self.last.unwrap_or(1)
    }

    /// What there is to draw now.
    pub fn graphics(&self) -> Graphics {
        let parts = match self.level {
            Level::Own => self.own,
            Level::Auto => self.measured.unwrap_or(if cfg!(target_arch = "wasm32") { Level::Medium } else { Level::High }).parts(),
            level => level.parts(),
        };
        let smooth = if cfg!(target_arch = "wasm32") { parts.smooth.min(1) } else { parts.smooth };
        Graphics { smooth, ..parts }
    }

    /// Changes one part. The others stay as they are now.
    pub fn set(&mut self, part: impl Fn(&mut Graphics)) {
        let mut own = self.graphics();
        part(&mut own);
        self.own = own;
        self.level = Level::Own;
    }

    /// The share of the camera movement that is left.
    pub fn motion(&self) -> f32 {
        SWAYS[self.sway]
    }

    /// Degrees that the camera sees more than it was made for.
    pub fn wider(&self) -> f32 {
        VIEWS[self.view] - VIEWS[VIEW]
    }
}

/// Half the steps should sound half as loud.
fn share(step: usize) -> f32 {
    (step as f32 / LOUDEST as f32).powf(1.6)
}

pub struct SettingsPlugin;

impl Plugin for SettingsPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Update, remember.run_if(in_state(Screen::Race)))
            .add_systems(PostUpdate, (sticks, save.run_if(resource_changed::<Settings>)));
        if !app.world().contains_resource::<Shot>() {
            app.add_systems(Update, (full_screen, show_window.run_if(resource_changed::<Settings>.or_else(resource_changed::<Measure>)), rate).chain());
        }
    }
}

fn save(settings: Res<Settings>) {
    settings.save();
}

/// Keeps the track for the button that goes back to it.
fn remember(library: Res<Library>, mut settings: ResMut<Settings>) {
    let last = Some(library.selected).filter(|i| *i < TRACKS);
    if last.is_some() && settings.last != last {
        settings.last = last;
    }
}

fn full_screen(keys: Res<ButtonInput<KeyCode>>, mut settings: ResMut<Settings>) {
    if keys.just_pressed(KeyCode::F11) {
        settings.full = !settings.full;
    }
}

fn show_window(settings: Res<Settings>, measure: Res<Measure>, window: Option<Single<&mut Window, With<PrimaryWindow>>>) {
    let Some(mut window) = window else { return };
    let full = window.mode != WindowMode::Windowed;
    if full != settings.full {
        window.mode = if settings.full { WindowMode::BorderlessFullscreen(MonitorSelection::Current) } else { WindowMode::Windowed };
    }
    let present = if settings.sync && !measure.runs() { PresentMode::AutoVsync } else { PresentMode::AutoNoVsync };
    if window.present_mode != present {
        window.present_mode = present;
    }
}

/// Tells every pad how its stick should feel, also one that comes later.
fn sticks(settings: Res<Settings>, mut pads: Query<(&mut GamepadSettings, Ref<Gamepad>)>) {
    for (mut pad, there) in &mut pads {
        if !settings.is_changed() && !there.is_added() {
            continue;
        }
        let (live, dead) = (TURNS[settings.turn], DEADS[settings.dead]);
        if let Ok(axis) = AxisSettings::new(-live, -dead, dead, live, 0.01) {
            pad.default_axis_settings = axis;
        }
    }
}

#[derive(Component)]
struct Rate;

/// Pictures for each second, in the corner.
fn rate(
    mut commands: Commands,
    time: Res<Time<Real>>,
    settings: Res<Settings>,
    fonts: Res<Fonts>,
    mut shown: Query<(Entity, &mut Text), With<Rate>>,
    mut count: Local<(u32, f32)>,
) {
    if !settings.rate {
        for (e, _) in &shown {
            commands.entity(e).despawn();
        }
        return;
    }
    if shown.is_empty() {
        commands.spawn((
            Rate,
            GlobalZIndex(30),
            Pickable::IGNORE,
            Node { position_type: PositionType::Absolute, right: px(10), top: px(6), ..default() },
            fonts.number("", 18.0, DIM),
        ));
    }
    count.0 += 1;
    count.1 += time.delta_secs();
    if count.1 < 0.5 {
        return;
    }
    let words = format!("{:.0} fps", count.0 as f32 / count.1);
    *count = (0, 0.0);
    for (_, mut text) in &mut shown {
        if text.0 != words {
            text.0 = words.clone();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn settings_are_kept() {
        let mut set = Settings { sound: 3, music: 0, full: true, measured: Some(Level::Medium), turn: 2, shake: false, hints: 5, last: Some(3), weather: Some(Weather::Rain), hour: Some(5), limit: 2, ..default() };
        set.set(|g| g.shadows = 0);
        assert_eq!((set.level, set.graphics().shadows, set.graphics().scale), (Level::Own, 0, 4), "the rest stays as it was");
        assert_eq!(Settings::read(&set.write()), set);
        assert_eq!(Settings::read("sound 99\nnonsense\nlevel x\nown 1 2\n"), Settings::default(), "a broken file is no reason to be silent");
    }
}
