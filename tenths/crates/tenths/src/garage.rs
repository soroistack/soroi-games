//! The car you picked and how each one looks. It is kept on disk next to your best runs.

use bevy::prelude::*;

use crate::challenge::Days;
use crate::game::{Drive, Happened, Screen, Seat, Seen};
use crate::library::{Library, folder};
use crate::livery::{Done, FAST, FLY, Feat, Livery, NEW, Row, SLIDE};
use tenths_sim::Event;
use tenths_sim::make::Make;

pub const CARS: usize = 8;
/// The first ones all drive the same.
pub const USUAL: usize = 4;
pub const NAMES: [&str; CARS] = ["Swift", "Needle", "Badger", "Heron", "Wasp", "Bison", "Lynx", "Kite"];

/// How a car drives, in one line.
pub fn way(car: usize) -> &'static str {
    match Make::of(car) {
        Make::Usual => "The first four cars drive the same.",
        Make::Wasp => "Light and nervous. Turns at once, slides at once.",
        Make::Bison => "Heavy, with a lot of power. Brake early.",
        Make::Lynx => "Holds on ice, snow, grass and wet roads.",
        Make::Kite => "Keep the gas on in the air and it glides.",
    }
}

/// How good it is at five things, from 0 to 1.
pub fn talents(car: usize) -> [(&'static str, f64); 5] {
    let is = Make::of(car).nature();
    let share = |v: f64, from: f64, to: f64| ((v - from) / (to - from)).clamp(0.06, 1.0);
    [
        ("Top speed", share(is.top, 58.0, 82.0)),
        ("Power", share(is.power * is.pull, 4000.0, 14040.0)),
        ("Corners", share(is.steer_grip, 45.0, 74.0)),
        ("Ice and gravel", share(is.ice_grip + (1.0 - is.soft_drag) * 0.5, 0.45, 1.21)),
        ("Flying", share(is.lift + is.air_turn * 3.0, 0.0, 17.9)),
    ]
}

#[derive(Resource, Clone)]
pub struct Garage {
    pub car: usize,
    pub looks: [Livery; CARS],
    pub done: Done,
    /// Everything is open, for pictures.
    pub open: bool,
}

impl Default for Garage {
    fn default() -> Garage {
        Garage { car: 0, looks: NEW, done: Done::default(), open: false }
    }
}

impl Garage {
    pub fn load() -> Garage {
        let read = |name: &str| folder().and_then(|f| crate::disk::read_to_string(f.join(name)).ok()).unwrap_or_default();
        let mut garage = Garage { car: NAMES.iter().position(|n| *n == read("car").trim()).unwrap_or(0), ..default() };
        garage.read(&read("looks"));
        garage
    }

    fn read(&mut self, text: &str) {
        for (name, words) in text.lines().filter_map(|l| l.split_once(' ')) {
            if name == "Feats" {
                self.done.feats = words.trim().parse().unwrap_or(0);
            } else if let Some(i) = NAMES.iter().position(|n| *n == name) {
                self.looks[i] = self.looks[i].read(words);
            }
        }
    }

    fn write(&self) -> String {
        let looks: String = NAMES.iter().zip(self.looks).map(|(name, look)| format!("{name} {}\n", look.write())).collect();
        format!("{looks}Feats {}\n", self.done.feats)
    }

    fn keep(&self, name: &str, text: String) {
        let Some(folder) = folder().filter(|_| !self.open) else { return };
        if let Err(e) = crate::disk::create_dir_all(&folder).and_then(|_| crate::disk::write(folder.join(name), text)) {
            warn!("could not save the garage: {e}");
        }
    }

    pub fn pick(&mut self, car: usize) {
        self.car = car % CARS;
        self.keep("car", NAMES[self.car].into());
    }

    pub fn has(&self, row: Row, i: usize) -> bool {
        self.open || row.choice(i).2.met(&self.done)
    }

    pub fn look(&self, car: usize) -> Livery {
        self.looks[car]
    }

    pub fn choose(&mut self, row: Row, i: usize) {
        if self.has(row, i) {
            let car = self.car;
            self.looks[car].set(row, i);
            self.keep("looks", self.write());
        }
    }
}

/// Looks that opened with the last run, for the results.
#[derive(Resource, Default)]
pub struct News(pub Vec<String>);

pub struct GaragePlugin;

impl Plugin for GaragePlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<News>().add_systems(Update, (watch.run_if(in_state(Screen::Race)), count, take).chain());
    }
}

/// Puts the track in view into the state for the car that is picked. While you look through the garage it waits until
/// you stay with one, because the auto driver has to learn the track with it.
fn take(time: Res<Time>, garage: Res<Garage>, screen: Res<State<Screen>>, mut library: ResMut<Library>, mut still: Local<f32>) {
    let make = Make::of(garage.car);
    *still = if garage.is_changed() { 0.0 } else { *still + time.delta_secs() };
    if library.make != make && (*still > 0.35 || *screen.get() != Screen::Garage) && *screen.get() != Screen::Race {
        library.make = make;
    }
}

/// Everything that can open, with its name.
fn all_open(done: &Done) -> Vec<String> {
    let rows = Row::ALL.into_iter().filter(|(row, _)| !matches!(row, Row::Number | Row::Plate | Row::Second));
    rows.flat_map(|(row, name)| (0..row.count()).map(move |i| (row, name, i)))
        .filter(|(row, _, i)| row.choice(*i).2.met(done))
        .map(|(row, name, i)| format!("{}: {}", name, row.choice(i).0))
        .collect()
}

/// Looks for things done in the race that open a look.
fn watch(
    time: Res<Time>,
    drive: Option<Res<Drive>>,
    seats: Query<(&Seat, &Seen)>,
    mut happened: MessageReader<Happened>,
    mut garage: ResMut<Garage>,
    (mut starts, mut touched, mut sliding): (Local<u32>, Local<bool>, Local<f32>),
) {
    let (Some(drive), Ok((seat, seen))) = (drive, seats.single()) else { return };
    if drive.auto {
        return;
    }
    if *starts != seat.starts {
        (*starts, *touched, *sliding) = (seat.starts, false, 0.0);
    }
    let car = &seat.race.car;
    let mut feats = 0;
    if seat.race.finished.is_none() {
        *touched |= seen.hit > 1.0;
        *sliding = if car.drift > 0.5 && car.slip().abs() > 0.12 && seen.speed > 15.0 { *sliding + time.delta_secs() } else { 0.0 };
        feats |= if car.air_time as f32 >= FLY { Feat::Fly.bit() } else { 0 };
        feats |= if seen.speed * 3.6 >= FAST { Feat::Fast.bit() } else { 0 };
        feats |= if *sliding >= SLIDE { Feat::Slide.bit() } else { 0 };
    }
    if happened.read().any(|h| matches!(h.1, Event::Finish(_))) {
        feats |= if *touched { 0 } else { Feat::Clean.bit() };
        feats |= if drive.index == 0 { Feat::Daily.bit() } else { 0 };
    }
    if feats & !garage.done.feats != 0 {
        garage.done.feats |= feats;
        garage.keep("looks", garage.write());
    }
}

/// Counts medals, and says what is new after a run.
fn count(library: Res<Library>, days: Option<Res<Days>>, screen: Res<State<Screen>>, drive: Option<Res<Drive>>, mut garage: ResMut<Garage>, mut news: ResMut<News>, mut known: Local<Option<Done>>) {
    if !library.is_changed() && !garage.is_changed() && drive.as_ref().is_none_or(|d| !d.is_changed()) {
        return;
    }
    let Some(now) = Done::count(&library, days.as_deref(), garage.done.feats) else { return };
    if garage.done != now {
        garage.done = now;
    }
    let running = *screen.get() == Screen::Race && drive.is_some_and(|d| d.outcome.is_none());
    if *screen.get() != Screen::Race || running && !news.0.is_empty() {
        news.0.clear();
    }
    let was = *known.get_or_insert(now);
    if was != now && !running {
        if *screen.get() == Screen::Race {
            let before = all_open(&was);
            news.0.extend(all_open(&now).into_iter().filter(|n| !before.contains(n)));
        }
        *known = Some(now);
    }
}
