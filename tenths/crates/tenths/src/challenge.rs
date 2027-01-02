//! The challenge of the day: its road takes a place of its own in the library, so racing, ghosts
//! and replays work there as everywhere else. The days before stay open.

pub mod book;
mod card;
mod page;
mod race;

use std::path::PathBuf;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex};

use bevy::prelude::*;
use tenths_sim::challenge::{Challenge, FIRST, build, id};
use tenths_sim::daily::Date;
use tenths_sim::run::Run;

use crate::game::{Moved, Screen};
use crate::library::{CHALLENGE, Entry, Library, Medal, TRACKS, Trace, folder, today};
use crate::shot::Shot;
use book::Book;

pub struct ChallengePlugin;

impl Plugin for ChallengePlugin {
    fn build(&self, app: &mut App) {
        let days = Days::new(app.world().get_resource::<Shot>());
        app.insert_resource(days)
            .add_systems(PreUpdate, bring.before(Moved))
            .add_systems(OnEnter(Screen::Challenge), arrive)
            .add_systems(OnExit(Screen::Challenge), leave)
            .add_plugins((page::plugin, race::plugin));
    }
}

#[derive(Resource)]
pub struct Days {
    pub today: i64,
    /// The day in view or in the race.
    pub day: i64,
    pub book: Book,
    /// The car of the road that is in the library.
    car: Option<usize>,
    made: Vec<(Challenge, Entry)>,
    asked: Vec<i64>,
    send: Sender<(Challenge, Entry)>,
    incoming: Mutex<Receiver<(Challenge, Entry)>>,
    folder: Option<PathBuf>,
    /// The track of the menu that was in view before.
    back: usize,
    /// Seconds the same day has been in view, so nothing is built while you leaf through them.
    rest: f32,
    /// Pictures wait for the roads and stay on their day.
    wait: bool,
    still: bool,
}

/// Builds the road of a day, with your best run there. The run of the auto driver is kept, so the next time is quick.
fn lay((day, folder): (i64, Option<PathBuf>)) -> (Challenge, Entry) {
    let folder = folder.as_deref();
    let read = |end: &str| crate::disk::read_to_string(folder?.join(format!("{}.{end}", id(day)))).ok();
    let known = read("pilot").and_then(|text| {
        let (n, run) = text.split_once('\n')?;
        Some((n.parse().ok()?, Run::from_text(run)?))
    });
    let (challenge, n, track, run) = build(day, known);
    if let Some(folder) = folder {
        // Only saves the wait next time.
        let file = folder.join(format!("{}.pilot", id(day)));
        let _ = crate::disk::create_dir_all(folder).and_then(|_| crate::disk::write(file, format!("{n}\n{}", run.to_text())));
    }
    let best = read("run").and_then(|text| Trace::new(Run::from_text(&text)?, &track)).map(Arc::new);
    let pilot = Arc::new(Trace::new(run, &track).expect("a run that was just checked replays"));
    let entry = Entry {
        track: Arc::new(track),
        pilot,
        together: None,
        best,
        best_lap: None,
        medals: None,
        tries: default(),
        proven: true,
    };
    (challenge, entry)
}

impl Days {
    fn new(shot: Option<&Shot>) -> Days {
        let (send, incoming) = channel();
        let folder = folder().filter(|_| shot.is_none()).map(|f| f.join("challenge"));
        let today = shot.and_then(|s| s.day).unwrap_or_else(today).max(FIRST);
        let mut book = Book::load(folder.clone());
        if shot.is_some() {
            book.pretend(today);
        }
        Days {
            today,
            day: today,
            book,
            car: None,
            made: Vec::new(),
            asked: Vec::new(),
            send,
            incoming: Mutex::new(incoming),
            folder,
            back: 0,
            rest: 0.0,
            wait: shot.is_some_and(|s| s.waits()),
            still: shot.is_some(),
        }
    }

    /// Which of the cars drives the challenge in the library.
    pub fn car(&self) -> Option<usize> {
        self.car
    }

    /// What a day is about, once its road is there.
    pub fn of(&self, day: i64) -> Option<&Challenge> {
        self.made.iter().find(|m| m.0.day == day).map(|m| &m.0)
    }

    /// Goes to another day, as far as there are any.
    pub fn choose(&mut self, day: i64) {
        let day = day.clamp(FIRST, self.today);
        if day != self.day {
            self.day = day;
            self.rest = 0.0;
        }
    }

    /// Writes down a run that is over. Without a time it ended on the way.
    fn count(&mut self, day: i64, time: Option<u32>, medal: Option<Medal>) {
        let own = day == self.today;
        let mark = self.book.days.entry(day).or_default();
        mark.tries += 1;
        mark.best = mark.best.into_iter().chain(time).min();
        let level = medal.map_or(0, |m| m as u8 + 1);
        mark.medal = mark.medal.max(level);
        mark.own |= own && level > 0;
        self.book.save();
    }

    /// For the page after a run: how long the row is, when this day counts for it.
    pub fn row(&self) -> Option<(String, String)> {
        let long = self.book.streak(self.today);
        let counts = self.day == self.today && self.book.mark(self.day).own;
        (counts && long > 1).then(|| ("Challenges won in a row".into(), format!("{long} days")))
    }

    fn ask(&mut self, day: i64) {
        if self.asked.contains(&day) || self.of(day).is_some() {
            return;
        }
        self.asked.push(day);
        let (send, folder) = (self.send.clone(), self.folder.clone());
        let work = crate::threads::errands(0, lay, vec![(day, folder)], move |made| {
            // Nobody listens any more once the game closes.
            let _ = send.send(made);
        });
        if self.wait {
            work.join().expect("the road of a day can be built");
        }
    }

    fn receive(&mut self) -> bool {
        let new: Vec<_> = self.incoming.get_mut().unwrap().try_iter().collect();
        let any = !new.is_empty();
        for one in new {
            self.asked.retain(|a| *a != one.0.day);
            // The last few stay, so going back and forth is quick. Today's is on the menu.
            if self.made.len() > 7
                && let Some(i) = self.made.iter().position(|m| m.0.day != self.today)
            {
                self.made.remove(i);
            }
            self.made.push(one);
        }
        any
    }
}

/// "Saturday 26 December"
pub fn date(day: i64) -> String {
    const NAMES: [&str; 7] = ["Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday", "Sunday"];
    format!("{} {}", NAMES[weekday(day)], Date::from_days(day).name())
}

/// 0 is Monday.
fn weekday(day: i64) -> usize {
    (day + 3).rem_euclid(7) as usize
}

/// Puts the road of the chosen day into its place in the library as soon as it is ready.
fn bring(time: Res<Time>, screen: Res<State<Screen>>, mut days: ResMut<Days>, mut library: ResMut<Library>) {
    let quiet = days.bypass_change_detection();
    let mut any = quiet.receive();
    let date = today();
    if !quiet.still && date > quiet.today && screen.get().flies() {
        quiet.today = date;
        any = true;
    }
    if library.selected != CHALLENGE {
        // The menu says what today is about. That waits until all of its own tracks are there.
        if *screen.get() == Screen::Menu && library.entries[..TRACKS].iter().all(|e| e.is_some()) {
            quiet.ask(quiet.today);
        }
    } else {
        quiet.rest += time.delta_secs();
        if quiet.rest > 0.25 || quiet.wait || *screen.get() != Screen::Challenge {
            quiet.ask(quiet.day);
        }
        any |= quiet.receive();
        let here = library.entries[CHALLENGE].as_ref().map(|e| e.track.id.clone());
        let new = quiet.made.iter().find(|m| m.0.day == quiet.day).cloned();
        if here != new.as_ref().map(|m| m.1.track.id.clone()) {
            quiet.car = new.as_ref().map(|m| m.0.car).or(quiet.car);
            let old = std::mem::replace(&mut library.entries[CHALLENGE], new.map(|m| m.1));
            // Your runs stay with the road when you come back to it.
            if let Some(old) = old
                && let Some(kept) = quiet.made.iter_mut().find(|m| m.1.track.id == old.track.id)
            {
                kept.1 = old;
            }
        }
    }
    if any {
        days.set_changed();
    }
}

fn arrive(mut days: ResMut<Days>, mut library: ResMut<Library>) {
    if library.selected != CHALLENGE {
        days.back = library.selected;
        library.selected = CHALLENGE;
        days.day = days.today;
    }
    days.rest = 1.0;
}

/// Back at the tracks everything is as it was.
fn leave(screen: Res<State<Screen>>, days: Res<Days>, mut library: ResMut<Library>) {
    if *screen.get() == Screen::Menu {
        library.selected = days.back;
    }
}
