//! The tracks you can drive, with your best run and the auto driver's run on each. Building them takes a second, so
//! a thread does it while the menu already shows.

use std::path::PathBuf;
use std::sync::mpsc::{Receiver, channel};
use std::sync::{Arc, Mutex};
use std::time::{SystemTime, UNIX_EPOCH};

use bevy::prelude::*;
use tenths_sim::daily::{self, Date};
use tenths_sim::run::Run;
use tenths_sim::track::Track;
use tenths_sim::{Race, bot, tracks};

pub const TRACKS: usize = tracks::COUNT + 1;
const DAY: u64 = 24 * 3600;

#[derive(Clone, Copy)]
pub struct Pose {
    pub pos: Vec3,
    pub rot: Quat,
    pub steer: f32,
}

/// A run driven once from start to finish, for the ghost: the pose at every step.
pub struct Trace {
    pub run: Run,
    pub poses: Vec<Pose>,
    pub splits: Vec<u32>,
}

impl Trace {
    fn new(run: Run, track: &Track) -> Option<Trace> {
        let done = run.replay(track)?;
        let mut race = Race::new(track);
        let mut poses = Vec::with_capacity(run.inputs.len());
        for &input in &run.inputs {
            race.step(input, track);
            let car = &race.car;
            poses.push(Pose {
                pos: car.pos.as_vec3(),
                rot: car.rot.as_quat(),
                steer: car.steer as f32,
            });
        }
        Some(Trace {
            run,
            poses,
            splits: done.splits,
        })
    }
}

#[derive(Clone)]
pub struct Entry {
    pub track: Arc<Track>,
    pub pilot: Arc<Trace>,
    pub best: Option<Arc<Trace>>,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Medal {
    Bronze,
    Silver,
    Gold,
    Apex,
}

impl Medal {
    pub const ALL: [Medal; 4] = [Medal::Bronze, Medal::Silver, Medal::Gold, Medal::Apex];

    pub fn color(self) -> Color {
        match self {
            Medal::Bronze => Color::srgb(0.80, 0.50, 0.31),
            Medal::Silver => Color::srgb(0.80, 0.85, 0.89),
            Medal::Gold => Color::srgb(0.97, 0.77, 0.27),
            Medal::Apex => Color::srgb(0.32, 0.90, 0.76),
        }
    }
}

impl Entry {
    /// The time to beat, from the auto driver's best time.
    pub fn medal_time(&self, medal: Medal) -> u32 {
        let share = match medal {
            Medal::Bronze => 1.35,
            Medal::Silver => 1.15,
            Medal::Gold => 1.07,
            Medal::Apex => 0.99,
        };
        (self.pilot.run.time as f64 * share) as u32
    }

    pub fn medal(&self, time: u32) -> Option<Medal> {
        Medal::ALL
            .into_iter()
            .rev()
            .find(|&m| time <= self.medal_time(m))
    }
}

#[derive(Resource)]
pub struct Library {
    /// The track of the day first, then the hand-made ones.
    pub entries: Vec<Option<Entry>>,
    pub selected: usize,
    pub date: Date,
    folder: Option<PathBuf>,
    incoming: Mutex<Receiver<(usize, Entry)>>,
}

impl Library {
    /// `offline` is for pictures and checks: no saved runs are read or written, and all tracks are there at once.
    pub fn new(offline: bool, selected: usize) -> Library {
        Library::open(if offline { None } else { folder() }, offline, selected)
    }

    #[cfg(test)]
    pub fn in_folder(folder: &std::path::Path, selected: usize) -> Library {
        Library::open(Some(folder.into()), false, selected)
    }

    fn open(folder: Option<PathBuf>, offline: bool, selected: usize) -> Library {
        let (send, incoming) = channel();
        let date = Date::from_days((now() / DAY) as i64);
        let from = folder.clone();
        let work = std::thread::spawn(move || {
            // The hand-made tracks are quicker to make than the daily one.
            for i in (1..TRACKS).chain([0]) {
                let (track, run) = if i == 0 {
                    daily::build(date)
                } else {
                    let track = tracks::build(i - 1);
                    let run = bot::best(&track).expect("the auto driver finishes every track");
                    (track, run)
                };
                let best = if offline {
                    bot::attempt(
                        &track,
                        bot::Style {
                            nerve: 47.0,
                            cut: 0.6,
                            slide: 1.3,
                        },
                    )
                    .and_then(|(r, _)| Trace::new(r, &track))
                } else {
                    from.as_ref()
                        .and_then(|f| std::fs::read_to_string(f.join(file_name(&track))).ok())
                        .and_then(|text| Trace::new(Run::from_text(&text)?, &track))
                };
                let best = best.map(Arc::new);
                let pilot = Arc::new(Trace::new(run, &track).expect("a fresh run replays"));
                if send
                    .send((
                        i,
                        Entry {
                            track: Arc::new(track),
                            pilot,
                            best,
                        },
                    ))
                    .is_err()
                {
                    return;
                }
            }
        });
        let mut library = Library {
            entries: vec![None; TRACKS],
            selected,
            date,
            folder,
            incoming: Mutex::new(incoming),
        };
        if offline {
            work.join().expect("tracks build");
            library.receive();
        }
        library
    }

    pub fn receive(&mut self) -> bool {
        let new: Vec<_> = self.incoming.get_mut().unwrap().try_iter().collect();
        let any = !new.is_empty();
        for (i, entry) in new {
            self.entries[i] = Some(entry);
        }
        any
    }

    pub fn current(&self) -> Option<&Entry> {
        self.entries[self.selected].as_ref()
    }

    /// Keeps the run when it is the best so far.
    pub fn keep(&mut self, run: Run) {
        let Some(entry) = &mut self.entries[self.selected] else {
            return;
        };
        if entry.best.as_ref().is_some_and(|b| b.run.time <= run.time) {
            return;
        }
        if let Some(folder) = &self.folder {
            let file = folder.join(file_name(&entry.track));
            let saved =
                std::fs::create_dir_all(folder).and_then(|_| std::fs::write(&file, run.to_text()));
            if let Err(e) = saved {
                warn!("could not save the run to {}: {e}", file.display());
            }
        }
        entry.best = Trace::new(run, &entry.track).map(Arc::new);
    }
}

pub fn until_next_day() -> (u64, u64) {
    let left = DAY - now() % DAY;
    (left / 3600, left % 3600 / 60)
}

fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .expect("the clock is past 1970")
        .as_secs()
}

fn file_name(track: &Track) -> String {
    format!("{}.run", track.id)
}

/// TENTHS_DATA, or the usual place for app data.
pub fn folder() -> Option<PathBuf> {
    use std::env::var_os;
    if let Some(dir) = var_os("TENTHS_DATA") {
        return Some(dir.into());
    }
    let base = var_os("XDG_DATA_HOME")
        .or_else(|| var_os("APPDATA"))
        .map(PathBuf::from)
        .or_else(|| {
            let home = PathBuf::from(var_os("HOME")?);
            Some(home.join(if cfg!(target_os = "macos") {
                "Library/Application Support"
            } else {
                ".local/share"
            }))
        })?;
    Some(base.join("tenths"))
}

/// 28.412, or 1:02.345 from a minute up.
pub fn clock(ms: u32) -> String {
    let (m, s, ms) = (ms / 60_000, ms / 1000 % 60, ms % 1000);
    if m > 0 {
        format!("{m}:{s:02}.{ms:03}")
    } else {
        format!("{s}.{ms:03}")
    }
}

/// +0.123 or -0.123.
pub fn delta(ms: i64) -> String {
    format!(
        "{}{}",
        if ms < 0 { "-" } else { "+" },
        clock(ms.unsigned_abs() as u32)
    )
}
