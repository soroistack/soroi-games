//! The tracks you can drive, with your best run and the auto driver's run on each. Building them takes a second, so
//! threads do it while the menu already shows.

use std::collections::{HashMap, HashSet, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex};

use bevy::prelude::*;
use serde::{Deserialize, Serialize};
use tenths_sim::bot::Verdict;
use tenths_sim::daily::{self, Date};
use tenths_sim::make::Make;
use tenths_sim::run::Run;
use tenths_sim::track::Track;
use tenths_sim::weather::Weather;
use tenths_sim::car::HZ;
use tenths_sim::{Input, RULES, Race, bot, lap_times, tracks};

/// The track of the day and those that come with the game.
pub const TRACKS: usize = tracks::COUNT + 1;
/// The place of the lesson that is on.
pub const SCHOOL: usize = TRACKS;
/// The place of the challenge of the day.
pub const CHALLENGE: usize = TRACKS + 1;
const DAY: u64 = 24 * 3600;

/// How many of your last runs on a track stay in memory.
const TRIES: usize = 3;

#[derive(Clone, Copy, Serialize, Deserialize)]
pub struct Pose {
    pub pos: Vec3,
    pub rot: Quat,
    pub steer: f32,
}

impl Pose {
    pub fn of(race: &Race) -> Pose {
        let car = &race.car;
        Pose { pos: car.pos.as_vec3(), rot: car.rot.as_quat(), steer: car.steer as f32 }
    }
}

/// How far along the road a place is, counted in nodes. `near` is the last answer for the same car. On a circuit it goes
/// on from lap to lap. `lap` is how many are done, for a car that lost the road.
pub fn way_in(track: &Track, p: Vec3, near: f32, lap: usize) -> f32 {
    let far = |i: usize| track.nodes[track.on_ring(i)].pos.as_vec3().distance_squared(p);
    let nearest = |from: usize, to: usize| (from..to).min_by(|&a, &b| far(a).total_cmp(&far(b))).unwrap_or(0);
    let (ring, from) = (track.laps > 0, near as usize);
    let last = if ring { track.round() } else { track.nodes.len() };
    let mut i = nearest(from.saturating_sub(12), if ring { from + 30 } else { (from + 30).min(last) });
    // Back at a checkpoint, or lost beside the road.
    if far(i) > 900.0 {
        i = nearest(0, last);
        if ring {
            // The first nodes lie before the line, so they end a lap.
            i += (lap + (i < track.start.node) as usize) * last;
        }
    }
    let node = &track.nodes[track.on_ring(i)];
    (i as f32 + (p - node.pos.as_vec3()).dot(node.fwd.as_vec3()).clamp(-1.0, 1.0)).max(0.0)
}

/// A run driven once, for ghosts and replays: the pose at every step.
#[derive(Serialize, Deserialize)]
pub struct Trace {
    /// Its time is 0 when it never reached the finish.
    pub run: Run,
    pub poses: Vec<Pose>,
    pub splits: Vec<u32>,
    /// The seconds after which the car first got as far as each node of the road, one lap after the other.
    pub when: Vec<f32>,
}

impl Trace {
    pub fn from_poses(run: Run, poses: Vec<Pose>, splits: Vec<u32>, track: &Track) -> Trace {
        let (mut when, mut at) = (Vec::with_capacity(track.nodes.len()), track.start.node as f32);
        let gates = track.gates.len();
        for (i, pose) in poses.iter().enumerate() {
            let lap = splits.chunks_exact(gates).filter(|l| l[gates - 1] as usize * HZ as usize <= i * 1000).count();
            at = way_in(track, pose.pos, at, lap);
            while when.len() <= at as usize {
                when.push(i as f32 / HZ as f32);
            }
        }
        Trace { run, poses, splits, when }
    }

    /// The same drive, spread evenly over another time.
    pub fn stretched(&self, time: u32) -> Trace {
        let k = time as f32 / self.run.time as f32;
        let count = (self.poses.len() as f32 * k) as usize;
        Trace {
            run: Run { time, ..self.run.clone() },
            poses: (0..count).filter_map(|i| self.at(i as f32 / k / HZ as f32)).collect(),
            splits: self.splits.iter().map(|s| (*s as f32 * k) as u32).collect(),
            when: self.when.iter().map(|t| t * k).collect(),
        }
    }

    /// The time from each checkpoint to the next, from the start to the finish.
    pub fn parts(&self) -> Vec<u32> {
        self.splits.iter().scan(0, |last, end| Some(end - std::mem::replace(last, *end))).collect()
    }

    /// Where the car is this many seconds after the start, until the run ends.
    pub fn at(&self, seconds: f32) -> Option<Pose> {
        let step = seconds.max(0.0) * HZ as f32;
        let a = self.poses.get(step as usize)?;
        let b = self.poses.get(step as usize + 1).unwrap_or(a);
        let t = step.fract();
        Some(Pose { pos: a.pos.lerp(b.pos, t), rot: a.rot.slerp(b.rot, t), steer: a.steer })
    }

    /// When it got this far along the road, if it did.
    pub fn reached(&self, way: f32) -> Option<f32> {
        let i = way.max(0.0) as usize;
        let (a, b) = (self.when.get(i)?, self.when.get(i + 1)?);
        Some(a + (b - a) * way.max(0.0).fract())
    }

    pub fn new(run: Run, track: &Track) -> Option<Trace> {
        let done = run.replay(track)?;
        let mut race = Race::new(track);
        let mut poses = Vec::with_capacity(run.inputs.len());
        for &input in &run.inputs {
            race.step(input, track);
            poses.push(Pose::of(&race));
        }
        Some(Trace::from_poses(run, poses, done.splits, track))
    }
}

/// These inputs, as far as they go. There is always at least the start.
fn drive(inputs: &[Input], track: &Track) -> Trace {
    let mut race = Race::new(track);
    let mut poses = vec![Pose::of(&race)];
    for &input in inputs {
        race.step(input, track);
        poses.push(Pose::of(&race));
    }
    let run = Run { track: track.id.clone(), time: 0, inputs: inputs.to_vec() };
    Trace::from_poses(run, poses, Vec::new(), track)
}

/// A ghost that finishes at each medal time: the auto driver with less nerve, stretched by the little that is left.
fn medal_ghosts(entry: &Entry) -> [Arc<Trace>; 4] {
    Medal::ALL.map(|medal| {
        let goal = entry.medal_time(medal);
        let off = |time: u32| (time as i64 - goal as i64).abs();
        let mut best = entry.pilot.run.clone();
        let (mut low, mut high) = (12.0, 58.0);
        for _ in 0..7 {
            if off(best.time) < goal as i64 / 80 {
                break;
            }
            let nerve = (low + high) / 2.0;
            let run = bot::attempt(&entry.track, bot::Style { nerve, cut: 0.4, slide: 0.0 }).map(|(run, _)| run);
            match run {
                Some(run) => {
                    if run.time as i64 > goal as i64 { low = nerve } else { high = nerve }
                    if off(run.time) < off(best.time) {
                        best = run;
                    }
                }
                None => high = nerve,
            }
        }
        let trace = Trace::new(best, &entry.track).map(|t| t.stretched(goal));
        Arc::new(trace.unwrap_or_else(|| entry.pilot.stretched(goal)))
    })
}

/// The best run of the auto driver, with every way to drive tried at the same time.
fn quickest(track: &Track) -> Option<Run> {
    crate::threads::scope(|all| {
        let tries = bot::STYLES.map(|(nerve, cut, slide)| all.spawn(move || bot::attempt(track, bot::Style { nerve, cut, slide }).map(|(run, _)| run)));
        tries.into_iter().filter_map(|t| t.join().ok()?).min_by_key(|run| run.time)
    })
}

#[derive(Clone, Serialize, Deserialize)]
pub struct Entry {
    pub track: Arc<Track>,
    pub pilot: Arc<Trace>,
    pub best: Option<Arc<Trace>>,
    /// Your quickest single lap on a circuit, also from runs that you gave up.
    pub best_lap: Option<u32>,
    /// There a moment after the first race on the track starts.
    pub medals: Option<[Arc<Trace>; 4]>,
    /// Your quickest drive of each part, put together as one run. None when that is your best run itself.
    pub together: Option<Arc<Trace>>,
    /// Your last runs, the newest first. Also those that ended before the finish.
    pub tries: VecDeque<Arc<Trace>>,
    /// Somebody has reached the finish. Without that there are no medals, and the pilot is a drive that went wrong.
    pub proven: bool,
}

/// The weather a track is in and the car it is for. Each of them has times of its own.
type State = (Option<Weather>, Make);

fn state(track: &Track) -> State {
    (track.weather, track.make)
}

/// The name of a track in another state.
fn name_in(usual: &Track, (weather, make): State) -> String {
    let mut id = usual.id.clone();
    if let Some(weather) = weather.filter(|w| usual.weather != Some(*w) && w.is_felt()) {
        id += &format!("~{}", weather.tag());
    }
    if make != Make::Usual {
        id += &format!("~{}", make.tag());
    }
    id
}

enum News {
    Entry(usize, Box<Entry>),
    Other(usize, State, Box<Entry>),
    Medals(usize, String, [Arc<Trace>; 4]),
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub enum Medal {
    Bronze,
    Silver,
    Gold,
    Apex,
}

static GOALS: [Medal; 4] = Medal::ALL;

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
    /// A track with what the auto driver says about it.
    pub fn driven(track: Arc<Track>, verdict: Option<Verdict>, folder: Option<&PathBuf>) -> Entry {
        let saved = |end: &str| {
            let text = crate::disk::read_to_string(folder?.join(format!("{}.{end}", track.id))).ok()?;
            Trace::new(Run::from_text(&text)?, &track).map(Arc::new)
        };
        let best = saved("run");
        let (pilot, proven) = match verdict {
            Some(Verdict::Fine(run)) => (Trace::new(run, &track), true),
            // Whoever drives it to the end has shown that it can be done.
            _ if best.is_some() => (best.as_ref().and_then(|b| Trace::new(b.run.clone(), &track)), true),
            Some(Verdict::Fails(inputs, _)) => (Some(drive(&inputs, &track)), false),
            None => (None, false),
        };
        let pilot = Arc::new(pilot.unwrap_or_else(|| drive(&[], &track)));
        let best_lap = best_lap(folder, &track, best.as_deref());
        Entry { track, pilot, best, best_lap, medals: None, together: None, tries: VecDeque::new(), proven }
    }

    /// Takes over what you did in another weather that the car does not feel: there it is the same road.
    fn learn(&mut self, from: &Entry) {
        if self.track.id == from.track.id {
            let track = self.track.clone();
            *self = Entry { track, ..from.clone() };
        }
    }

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

    /// The medals you can win here. A challenge has no Apex.
    pub fn goals(&self) -> &'static [Medal] {
        if self.track.twist.is_some() { &GOALS[..3] } else { &GOALS }
    }

    pub fn medal(&self, time: u32) -> Option<Medal> {
        self.goals().iter().copied().rev().find(|&m| time <= self.medal_time(m))
    }

    /// The next one above this best time.
    pub fn next_medal(&self, best: Option<u32>) -> Option<Medal> {
        self.goals().iter().copied().find(|&m| best.is_none_or(|b| b > self.medal_time(m)))
    }
}

/// The runs of the auto driver, made by `examples/pilots.rs` of the sim.
const PILOTS: &str = include_str!("../assets/pilots.runs");

fn pilot(track: &Track) -> Option<Run> {
    let own = format!("\n{}\n", track.id);
    PILOTS.split("#\n").filter(|text| text.contains(&own)).filter_map(Run::from_text).find(|r| r.replay(track).is_some())
}

#[derive(Serialize, Deserialize)]
struct Errand {
    i: usize,
    date: Date,
    folder: Option<PathBuf>,
    learner: bool,
    offline: bool,
}

impl Errand {
    fn run(self) -> (usize, Entry) {
        let Errand { i, date, folder, learner, offline } = self;
        let (track, run) = if i == 0 {
            daily::build(date)
        } else {
            let track = tracks::build(i - 1);
            let run = pilot(&track).or_else(|| bot::best(&track)).expect("the auto driver finishes every track");
            (track, run)
        };
        let best = if offline {
            let style = bot::Style { nerve: 47.0, cut: 0.6, slide: 1.3 };
            bot::attempt(&track, style).and_then(|(r, _)| Trace::new(r, &track))
        } else {
            folder.as_ref()
                .and_then(|f| crate::disk::read_to_string(f.join(file_name(&track))).ok())
                .and_then(|text| Trace::new(Run::from_text(&text)?, &track))
        };
        let best = best.map(Arc::new);
        let pilot = Arc::new(Trace::new(run, &track).expect("a fresh run replays"));
        let mut tries = VecDeque::new();
        if learner {
            let more = [(41.0, 0.8), (36.0, 0.2)].map(|(nerve, cut)| bot::attempt(&track, bot::Style { nerve, cut, slide: 0.0 }));
            tries.extend(more.into_iter().flatten().filter_map(|(r, _)| Trace::new(r, &track)).map(Arc::new));
        }
        let best_lap = best_lap(folder.as_ref(), &track, best.as_deref());
        (i, Entry { track: Arc::new(track), pilot, together: None, best, best_lap, medals: None, tries, proven: true })
    }
}

fn in_state((usual, want, folder, offline): (Entry, State, Option<PathBuf>, bool)) -> Entry {
    let track = match want.0.filter(|w| usual.track.weather != Some(*w)) {
        Some(weather) => &usual.track.in_weather(weather),
        None => &*usual.track,
    };
    let track = Arc::new(track.for_make(want.1));
    let file = folder.as_ref().map(|f| f.join(format!("{}.pilot", track.id)));
    let known = file.as_ref().and_then(|f| Run::from_text(&crate::disk::read_to_string(f).ok()?)).filter(|r| r.replay(&track).is_some());
    let run = known.or_else(|| pilot(&track)).or_else(|| {
        let run = quickest(&track)?;
        if let Some(file) = &file {
            // Only saves the wait next time.
            let _ = crate::disk::create_dir_all(file.parent()?).and_then(|_| crate::disk::write(file, run.to_text()));
        }
        Some(run)
    });
    let verdict = run.map(Verdict::Fine).or_else(|| bot::check(&track, || true));
    let mut entry = Entry::driven(track, verdict, folder.as_ref());
    if !entry.proven && usual.proven {
        // A road this car is not made for: the usual one sets the medals.
        entry.pilot = usual.pilot;
        entry.proven = true;
    }
    if offline {
        let style = bot::Style { nerve: 47.0, cut: 0.6, slide: 1.3 };
        entry.best = bot::attempt(&entry.track, style).and_then(|(r, _)| Trace::new(r, &entry.track)).map(Arc::new);
        entry.best_lap = best_lap(None, &entry.track, entry.best.as_deref());
    }
    entry
}

#[derive(Resource)]
pub struct Library {
    /// The track of the day first, then the hand-made ones, the lesson and the challenge.
    pub entries: Vec<Option<Entry>>,
    pub selected: usize,
    pub folder: Option<PathBuf>,
    send: Mutex<Sender<News>>,
    incoming: Mutex<Receiver<News>>,
    /// The names of the tracks whose medal ghosts are on their way.
    asked: Vec<String>,
    /// The weather to race in. None is the usual state of each track.
    pub weather: Option<Weather>,
    /// The car to race with.
    pub make: Make,
    /// The time of day that is wanted, one of the `MOODS`. It changes nothing for the wheels, so times stay the same.
    pub hour: Option<usize>,
    /// The usual entry of a track whose place is taken by the same track in other weather or for another car.
    usual: HashMap<usize, Entry>,
    /// Tracks in another state that are not in view, and all that were ever asked for.
    other: HashMap<(usize, State), Entry>,
    wanted: HashSet<(String, State)>,
    offline: bool,
}

impl Library {
    /// `offline` is for pictures and checks: no saved runs are read or written, and the tracks are there at once. Without `all` only the selected one is made.
    pub fn new(offline: bool, all: bool, selected: usize, day: Option<i64>) -> Library {
        Library::open(if offline { None } else { folder() }, offline, all, selected, day)
    }

    #[cfg(test)]
    pub fn in_folder(folder: &std::path::Path, selected: usize) -> Library {
        Library::open(Some(folder.into()), false, true, selected, None)
    }

    fn open(folder: Option<PathBuf>, offline: bool, all: bool, selected: usize, day: Option<i64>) -> Library {
        if let Some(folder) = &folder {
            put_old_runs_away(folder);
        }
        let (send, incoming) = channel();
        let date = Date::from_days(day.unwrap_or((now() / DAY) as i64));
        let rest: Vec<usize> = (0..TRACKS).filter(|i| all && *i != selected).collect();
        let parts = std::iter::once(vec![selected]).chain((0..4).map(|first| rest.iter().copied().skip(first).step_by(4).collect()));
        let work: Vec<_> = parts.enumerate().map(|(rank, part)| {
            let send = send.clone();
            let part = part.into_iter().map(|i| Errand { i, date, folder: folder.clone(), learner: offline && i == selected, offline }).collect();
            crate::threads::errands(rank.min(1) as u32, Errand::run, part, move |(i, entry)| {
                let _ = send.send(News::Entry(i, Box::new(entry)));
            })
        }).collect();
        let mut library = Library {
            entries: vec![None; CHALLENGE + 1],
            selected,
            folder,
            send: Mutex::new(send),
            incoming: Mutex::new(incoming),
            asked: Vec::new(),
            weather: None,
            make: Make::Usual,
            hour: None,
            usual: HashMap::new(),
            other: HashMap::new(),
            wanted: HashSet::new(),
            offline,
        };
        if offline {
            for one in work {
                one.join().expect("tracks build");
            }
            library.receive();
        }
        library
    }

    /// The next track.
    pub fn step(&mut self, by: isize) {
        self.selected = (self.selected as isize + by).rem_euclid(TRACKS as isize) as usize;
    }

    pub fn receive(&mut self) -> bool {
        let new: Vec<_> = self.incoming.get_mut().unwrap().try_iter().collect();
        let any = !new.is_empty();
        for news in new {
            match news {
                News::Entry(i, entry) => {
                    self.entries[i] = Some(*entry);
                }
                News::Other(i, state, entry) => {
                    self.other.insert((i, state), *entry);
                }
                News::Medals(i, id, ghosts) => {
                    if let Some(entry) = self.entries[i].as_mut().filter(|e| e.track.id == id) {
                        entry.medals = Some(ghosts);
                    }
                }
            }
        }
        self.put_state() || any
    }

    fn wanted_state(&self, usual: &Track) -> State {
        (self.weather.or(usual.weather), self.make)
    }

    /// Puts the track in view into the state that is wanted, and all others back. A place is empty while its track is
    /// not ready yet.
    fn put_state(&mut self) -> bool {
        let at = self.selected;
        let differs = |e: &Entry| Some(self.wanted_state(&e.track)).filter(|s| at < TRACKS && *s != state(&e.track));
        let want = self.usual.get(&at).or(self.entries[at].as_ref()).and_then(differs);
        let mut any = false;
        for i in self.usual.keys().copied().collect::<Vec<_>>() {
            let have = self.entries[i].as_ref().map(|e| state(&e.track));
            if i == at && want.is_some() && (have == want || have.is_none()) {
                continue;
            }
            if let Some((entry, state)) = self.entries[i].take().zip(have) {
                for other in self.usual.get_mut(&i).into_iter().chain(self.other.iter_mut().filter(|o| o.0.0 == i).map(|o| o.1)) {
                    other.learn(&entry);
                }
                self.other.insert((i, state), entry);
            }
            self.entries[i] = self.usual.remove(&i);
            any = true;
        }
        let Some(want) = want else { return any };
        if !self.usual.contains_key(&at) {
            let Some(entry) = self.entries[at].take() else { return any };
            self.usual.insert(at, entry);
            any = true;
        }
        if self.entries[at].is_some() {
            return any;
        }
        if let Some(mut entry) = self.other.remove(&(at, want)) {
            if let Some(usual) = self.usual.get(&at) {
                entry.learn(usual);
            }
            self.entries[at] = Some(entry);
            return true;
        }
        self.ask_state(at, want);
        any
    }

    /// Makes the same road in another state on a thread, and has it driven there.
    fn ask_state(&mut self, i: usize, want: State) {
        let Some(usual) = self.usual.get(&i).cloned() else { return };
        if !self.wanted.insert((usual.track.id.clone(), want)) {
            return;
        }
        let (send, folder, offline) = (self.send.get_mut().unwrap().clone(), self.folder.clone(), self.offline);
        let work = crate::threads::errands(0, in_state, vec![(usual, want, folder, offline)], move |entry| {
            let _ = send.send(News::Other(i, want, Box::new(entry)));
        });
        if offline {
            work.join().expect("the auto driver drives in the rain");
            self.receive();
        }
    }

    /// Whether this is the track with the weather and the car that are wanted, or one that drives the same.
    pub fn is_as_wanted(&self, i: usize, track: &Track) -> bool {
        self.in_usual_state(i).is_some_and(|u| name_in(&u.track, self.wanted_state(&u.track)) == track.id)
    }

    pub fn hour_of(&self, i: usize) -> Option<usize> {
        self.hour.filter(|_| i < TRACKS)
    }

    /// The tracks in their usual state, also while one is seen in other weather.
    pub fn in_usual_state(&self, i: usize) -> Option<&Entry> {
        self.usual.get(&i).or(self.entries[i].as_ref()).filter(|e| !e.track.id.contains('~'))
    }

    /// Your best time on a track in the weather that is wanted, with the car that is picked.
    pub fn best_time(&self, i: usize) -> Option<u32> {
        self.best_in(i, self.make)
    }

    /// The same for any car.
    pub fn best_in(&self, i: usize, make: Make) -> Option<u32> {
        let usual = self.in_usual_state(i)?;
        let want = (self.wanted_state(&usual.track).0, make);
        let id = name_in(&usual.track, want);
        let known = self.entries[i].iter().chain(self.other.get(&(i, want))).chain([usual]);
        match known.into_iter().find(|e| e.track.id == id) {
            Some(entry) => Some(entry.best.as_ref()?.run.time),
            None => {
                let text = crate::disk::read_to_string(self.folder.as_ref()?.join(format!("{id}.run"))).ok()?;
                text.lines().nth(2)?.parse().ok()
            }
        }
    }

    /// Makes the medal ghosts of the track in view on a thread. With `wait` they are there at once.
    pub fn ask_medals(&mut self, wait: bool) {
        let i = self.selected;
        if i >= TRACKS {
            return;
        }
        let Some(entry) = self.entries[i].clone().filter(|e| !self.asked.contains(&e.track.id)) else { return };
        self.asked.push(entry.track.id.clone());
        let send = self.send.get_mut().unwrap().clone();
        let id = entry.track.id.clone();
        let work = crate::threads::errands(0, |entry: Entry| medal_ghosts(&entry), vec![entry], move |ghosts| {
            // Nobody listens any more once the game closes.
            let _ = send.send(News::Medals(i, id.clone(), ghosts));
        });
        if wait {
            work.join().expect("the auto driver drives slowly too");
            self.receive();
        }
    }

    /// Remembers a run of yours, finished or not.
    pub fn tried(&mut self, index: usize, inputs: Vec<Input>, poses: Vec<Pose>, splits: Vec<u32>, time: u32) {
        let Some(entry) = &mut self.entries[index] else { return };
        let run = Run { track: entry.track.id.clone(), time, inputs };
        entry.tries.push_front(Arc::new(Trace::from_poses(run, poses, splits, &entry.track)));
        entry.tries.truncate(TRIES);
        if time > 0 {
            self.keep(index);
        }
    }

    /// Remembers a full lap of yours, and gives the best one before it.
    pub fn lapped(&mut self, index: usize, time: u32) -> Option<u32> {
        let entry = self.entries[index].as_mut()?;
        let before = entry.best_lap;
        if before.is_none_or(|b| time < b) {
            entry.best_lap = Some(time);
            if let Some(folder) = &self.folder {
                let file = folder.join(format!("{}.lap", entry.track.id));
                let saved = crate::disk::create_dir_all(folder).and_then(|_| crate::disk::write(&file, format!("tenths {RULES}\n{time}\n")));
                if let Err(e) = saved {
                    warn!("could not save the lap to {}: {e}", file.display());
                }
            }
        }
        before
    }

    pub fn current(&self) -> Option<&Entry> {
        self.entries[self.selected].as_ref()
    }

    /// Saves the newest run when it is the best so far.
    fn keep(&mut self, index: usize) {
        let Some(entry) = &mut self.entries[index] else { return };
        let Some(new) = entry.tries.front().cloned() else { return };
        let run = &new.run;
        if entry.best.as_ref().is_some_and(|b| b.run.time <= run.time) {
            return;
        }
        if let Some(folder) = &self.folder {
            // Runs of the challenges stay apart from those that go to the world.
            let folder = &if index == CHALLENGE { folder.join("challenge") } else { folder.clone() };
            let file = folder.join(file_name(&entry.track));
            let saved =
                crate::disk::create_dir_all(folder).and_then(|_| crate::disk::write(&file, run.to_text()));
            if let Err(e) = saved {
                warn!("could not save the run to {}: {e}", file.display());
            }
        }
        entry.best = Some(new);
        if !entry.proven {
            // You have shown that it can be done, so your run sets the medals.
            entry.pilot = entry.best.clone().expect("just set");
            entry.proven = true;
        }
    }
}

pub fn until_next_day() -> (u64, u64) {
    let left = DAY - now() % DAY;
    (left / 3600, left % 3600 / 60)
}

/// Whole days since 1 January 1970, UTC. Everyone changes to the next one at the same moment.
pub fn today() -> i64 {
    (now() / DAY) as i64
}

fn now() -> u64 {
    #[cfg(target_arch = "wasm32")]
    return (js_sys::Date::now() / 1000.0) as u64;
    #[cfg(not(target_arch = "wasm32"))]
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .expect("the clock is past 1970")
        .as_secs()
}

/// The quickest lap that is saved, or that is in the best run.
fn best_lap(folder: Option<&PathBuf>, track: &Track, best: Option<&Trace>) -> Option<u32> {
    if track.laps == 0 {
        return None;
    }
    let saved = || lap_from_text(&crate::disk::read_to_string(folder?.join(format!("{}.lap", track.id))).ok()?);
    let driven = best.and_then(|b| lap_times(&b.splits, track.gates.len()).into_iter().min());
    saved().into_iter().chain(driven).min()
}

fn lap_from_text(text: &str) -> Option<u32> {
    let mut lines = text.lines();
    if lines.next()? != format!("tenths {RULES}") {
        return None;
    }
    lines.next()?.parse().ok()
}

/// Runs and laps from before a change of the rules do not count any more, and a new best would write over them.
fn put_old_runs_away(folder: &Path) {
    let Ok(files) = crate::disk::read_dir(folder) else { return };
    for file in files.flatten().map(|f| f.path()) {
        let old = |text: String| match file.extension().and_then(|e| e.to_str()) {
            Some("run") => Run::from_text(&text).is_none(),
            Some("lap") => lap_from_text(&text).is_none(),
            _ => false,
        };
        if crate::disk::read_to_string(&file).is_ok_and(old) {
            let away = folder.join("old-rules");
            let name = file.file_name().unwrap_or_default().to_string_lossy();
            let moved = crate::disk::create_dir_all(&away).and_then(|_| crate::disk::rename(&file, away.join(format!("{}-{name}", now()))));
            if let Err(e) = moved {
                warn!("could not put {} away: {e}", file.display());
            }
        }
    }
}

fn file_name(track: &Track) -> String {
    format!("{}.run", track.id)
}

/// TENTHS_DATA, or the usual place for app data.
pub fn folder() -> Option<PathBuf> {
    use std::env::var_os;
    // Tests must not touch the saves of whoever runs them.
    if cfg!(test) {
        return None;
    }
    if cfg!(target_arch = "wasm32") {
        return Some("tenths".into());
    }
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

#[cfg(test)]
mod tests {
    use super::*;

    fn open(folder: &Path) -> Library {
        let mut library = Library::open(Some(folder.into()), false, false, 1, None);
        while library.entries[1].is_none() {
            crate::threads::sleep(std::time::Duration::from_millis(20));
            library.receive();
        }
        library
    }

    /// Else the game drives them all at every start. `examples/pilots.rs` writes them again.
    #[test]
    fn the_auto_driver_knows_every_track() {
        let known: Vec<Run> = PILOTS.split("#\n").filter_map(Run::from_text).collect();
        for track in (0..tracks::COUNT).map(tracks::build) {
            assert!(known.iter().any(|r| r.track == track.id && r.replay(&track).is_some()), "{}", track.id);
        }
    }

    #[test]
    fn the_best_lap_is_kept() {
        let folder = std::env::temp_dir().join(format!("tenths-lap-{}", std::process::id()));
        let _ = crate::disk::remove_dir_all(&folder);
        let mut track = tracks::build(0);
        track.laps = 2;
        let entry = || Entry::driven(Arc::new(track.clone()), None, Some(&folder));
        let mut library = Library::open(Some(folder.clone()), false, false, 0, None);
        library.entries[CHALLENGE] = Some(entry());
        assert_eq!([41_200, 43_000, 40_900].map(|time| library.lapped(CHALLENGE, time)), [None, Some(41_200), Some(41_200)]);
        crate::disk::write(folder.join("old.lap"), "tenths 3\n30000\n").unwrap();
        put_old_runs_away(&folder);
        assert_eq!(entry().best_lap, Some(40_900));
        assert!(!folder.join("old.lap").exists());
        crate::disk::remove_dir_all(&folder).unwrap();
    }

    /// The best times in all weathers and with all cars are there after a restart.
    #[test]
    fn best_times_are_kept() {
        let folder = std::env::temp_dir().join(format!("tenths-best-{}", std::process::id()));
        let _ = crate::disk::remove_dir_all(&folder);
        let (mut library, i) = (open(&folder), 1);
        let run = library.entries[i].as_ref().unwrap().pilot.run.clone();
        let time = run.time;
        library.tried(i, run.inputs, Vec::new(), Vec::new(), time);
        // A race in the rain has a best time of its own, and the usual one stays.
        library.selected = i;
        library.weather = Some(Weather::Rain);
        while library.current().is_none_or(|e| e.track.weather.is_none()) {
            library.receive();
        }
        let wet = library.current().unwrap().pilot.run.clone();
        assert!(library.best_time(i).is_none() && library.in_usual_state(i).unwrap().best.is_some());
        library.tried(i, wet.inputs.clone(), Vec::new(), Vec::new(), wet.time);
        assert_eq!(library.best_time(i), Some(wet.time));
        library.weather = None;
        library.receive();
        assert_eq!((library.best_time(i), library.current().unwrap().track.weather), (Some(time), None));
        // Fog changes nothing for the wheels, so the usual time counts there.
        library.weather = Some(Weather::Fog);
        while library.current().is_none_or(|e| e.track.weather != Some(Weather::Fog)) {
            library.receive();
        }
        assert_eq!(library.current().unwrap().best.as_ref().map(|b| b.run.time), Some(time));
        assert_eq!(library.best_time(i), Some(time));
        library.weather = None;
        library.receive();
        // A challenge on the same road leaves the usual best time alone.
        let file = file_name(&library.entries[i].as_ref().unwrap().track);
        let usual = crate::disk::read_to_string(folder.join(&file)).unwrap();
        library.entries[CHALLENGE] = library.entries[i].clone().map(|e| Entry { best: None, ..e });
        let run = library.entries[i].as_ref().unwrap().pilot.run.clone();
        library.tried(CHALLENGE, run.inputs, Vec::new(), Vec::new(), run.time);
        assert!(folder.join("challenge").join(&file).exists());
        assert_eq!(crate::disk::read_to_string(folder.join(&file)).unwrap(), usual);
        // So has a race with a car that drives its own way.
        library.make = Make::Wasp;
        while library.current().is_none_or(|e| e.track.make != Make::Wasp) {
            library.receive();
        }
        let light = library.current().unwrap().pilot.run.clone();
        assert!(library.best_time(i).is_none());
        library.tried(i, light.inputs.clone(), Vec::new(), Vec::new(), light.time);
        assert_eq!((library.best_time(i), library.best_in(i, Make::Usual)), (Some(light.time), Some(time)));
        crate::disk::write(folder.join("switchback.run"), "tenths 3\nswitchback\n17862\n").unwrap();

        let mut again = open(&folder);
        assert_eq!(again.entries[i].as_ref().unwrap().best.as_ref().unwrap().run.time, time);
        again.weather = Some(Weather::Rain);
        assert_eq!(again.best_time(i), Some(wet.time));
        again.weather = None;
        assert_eq!((again.best_in(i, Make::Wasp), again.best_in(i, Make::Usual)), (Some(light.time), Some(time)));
        let old = crate::disk::read_dir(folder.join("old-rules")).unwrap().next().unwrap().unwrap().path();
        assert!(crate::disk::read_to_string(old).unwrap().contains("17862"), "an old best time is kept");
        crate::disk::remove_dir_all(&folder).unwrap();
    }
}
