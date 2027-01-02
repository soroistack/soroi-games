//! The driving school: six short lessons with a teacher car, marks on the road, three stars and a coach. This file knows
//! which lesson is on and how far it is; `school_ui` shows it and `chalk` draws on the road.

use std::path::PathBuf;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex};

use bevy::prelude::*;
use serde::{Deserialize, Serialize};
use tenths_sim::bot::Verdict;
use tenths_sim::coach::{self, Advice};
use tenths_sim::lessons::{self, Class, Judge, LESSONS};
use tenths_sim::track::Track;

use crate::game::{Drive, Screen, Seat};
use crate::library::{SCHOOL, Entry, Library};
use crate::shot::Shot;

pub struct SchoolPlugin;

impl Plugin for SchoolPlugin {
    fn build(&self, app: &mut App) {
        let shot = app.world().get_resource::<Shot>();
        let (first, folder) = (shot.and_then(|s| s.lesson), if shot.is_none() { crate::library::folder() } else { None });
        let mut school = School::new(folder);
        if let Some(first) = first {
            school.at = first;
            school.start = true;
        }
        app.insert_resource(school).add_message::<Ask>().add_systems(OnEnter(Screen::School), enter);
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Stage {
    /// The teacher drives and you watch.
    #[default]
    Watch,
    /// You drive, with the teacher ahead of you.
    Drive,
    /// It is over and the coach talks.
    Done,
}

/// What a key or a button of the school can ask for.
#[derive(Message, Clone)]
pub enum Ask {
    /// Moves the choice on the page.
    Pick(usize),
    Start(usize),
    Watch,
    Again,
    Next,
    Leave,
}

/// A lesson that is ready to drive.
#[derive(Clone, Serialize, Deserialize)]
struct Room {
    class: Arc<Class>,
    entry: Entry,
    teacher: Arc<coach::Drive>,
}

impl Room {
    fn new((i, folder): (usize, Option<PathBuf>)) -> (usize, Room) {
        let class = Arc::new(lessons::build(i));
        let track = Arc::new(class.track.clone());
        let teacher = Arc::new(coach::replay(&track, &class.teacher.inputs));
        let entry = Entry::driven(track, Some(Verdict::Fine(class.teacher.clone())), folder.as_ref());
        (i, Room { class, entry, teacher })
    }
}

enum News {
    Room(usize, Box<Room>),
    /// What the coach found in the run that ended after this many starts.
    Advice(u32, Arc<coach::Drive>, Advice),
}

#[derive(Resource)]
pub struct School {
    /// Which of the `LESSONS`.
    pub at: usize,
    pub stage: Stage,
    pub class: Option<Arc<Class>>,
    /// The marks of the run that is on.
    pub judge: Option<Judge>,
    /// The stars that are won already, a bit for each.
    pub kept: [u8; LESSONS.len()],
    pub best: [Option<u32>; LESSONS.len()],
    /// The stars of the run that just ended, and which of them are new.
    pub got: [bool; 3],
    pub new: [bool; 3],
    pub time: Option<u32>,
    /// Stays while you try again.
    pub advice: Option<Advice>,
    pub teacher: Option<Arc<coach::Drive>>,
    pub mine: Option<Arc<coach::Drive>>,
    /// Runs that ended since you came into this lesson.
    pub runs: u32,
    /// Seconds in this stage.
    pub since: f32,
    rooms: [Option<Room>; LESSONS.len()],
    asked: bool,
    /// Into the lesson as soon as its track is there.
    start: bool,
    /// The run the marks belong to.
    starts: u32,
    /// The coach looks at the run.
    thinking: bool,
    /// The track that was chosen in the menu.
    back: usize,
    folder: Option<PathBuf>,
    send: Mutex<Sender<News>>,
    incoming: Mutex<Receiver<News>>,
}

impl School {
    fn new(folder: Option<PathBuf>) -> School {
        let (send, incoming) = channel();
        let mut school = School {
            at: 0,
            stage: Stage::Watch,
            class: None,
            judge: None,
            kept: default(),
            best: default(),
            got: default(),
            new: default(),
            time: None,
            advice: None,
            teacher: None,
            mine: None,
            runs: 0,
            since: 0.0,
            rooms: default(),
            asked: false,
            start: false,
            starts: 0,
            thinking: false,
            back: 0,
            folder,
            send: Mutex::new(send),
            incoming: Mutex::new(incoming),
        };
        school.read();
        school
    }

    pub fn stars(&self, lesson: usize) -> usize {
        self.kept[lesson].count_ones() as usize
    }

    pub fn total(&self) -> usize {
        (0..LESSONS.len()).map(|i| self.stars(i)).sum()
    }

    /// The lesson starts as soon as its road is built.
    pub fn waiting(&self) -> bool {
        self.start
    }

    fn read(&mut self) {
        let Some(text) = self.folder.as_ref().and_then(|f| crate::disk::read_to_string(f.join("school")).ok()) else { return };
        for line in text.lines() {
            let mut words = line.split(' ');
            let Some(i) = words.next().and_then(|id| LESSONS.iter().position(|l| l.id == id)) else { continue };
            self.kept[i] = words.next().and_then(|w| w.parse::<u8>().ok()).unwrap_or(0) & 7;
            self.best[i] = words.next().and_then(|w| w.parse().ok());
        }
    }

    fn write(&self) {
        let Some(folder) = &self.folder else { return };
        let lines = LESSONS.iter().enumerate().filter(|(i, _)| self.best[*i].is_some());
        let text: String = lines.map(|(i, l)| format!("{} {} {}\n", l.id, self.kept[i], self.best[i].unwrap_or(0))).collect();
        // Moved into place in one go, so a crash cannot leave half a file.
        let new = folder.join("school.new");
        let saved = crate::disk::create_dir_all(folder).and_then(|_| crate::disk::write(&new, text)).and_then(|_| crate::disk::rename(&new, folder.join("school")));
        if let Err(e) = saved {
            warn!("could not save the stars: {e}");
        }
    }

    /// Builds all lessons on a thread, the one in view first.
    fn prepare(&mut self) {
        if std::mem::replace(&mut self.asked, true) {
            return;
        }
        let (send, folder, at) = (self.send.get_mut().unwrap().clone(), self.folder.clone(), self.at);
        let all = (0..LESSONS.len()).map(|step| ((at + step) % LESSONS.len(), folder.clone())).collect();
        crate::threads::errands(0, Room::new, all, move |(i, room)| {
            // Nobody listens any more once the game closes.
            let _ = send.send(News::Room(i, Box::new(room)));
        });
    }

    fn receive(&mut self) {
        let news: Vec<News> = self.incoming.get_mut().unwrap().try_iter().collect();
        for one in news {
            match one {
                News::Room(i, room) => self.rooms[i] = Some(*room),
                News::Advice(starts, mine, advice) if self.thinking && starts == self.starts => {
                    self.thinking = false;
                    self.mine = Some(mine);
                    self.advice = Some(advice);
                    self.go(Stage::Done);
                }
                News::Advice(..) => {}
            }
        }
    }

    fn go(&mut self, stage: Stage) {
        self.stage = stage;
        self.since = 0.0;
    }

    /// Another lesson: who has no star in it sees the teacher first.
    fn choose(&mut self, lesson: usize) {
        self.at = lesson;
        self.start = false;
        self.advice = None;
        self.mine = None;
        self.time = None;
        self.runs = 0;
        self.thinking = false;
        self.go(if self.kept[lesson] == 0 { Stage::Watch } else { Stage::Drive });
    }

    /// Counts the stars of a run and has the coach look at it.
    fn end(&mut self, race: &tenths_sim::Race) {
        let (Some(time), Some(class), Some(judge), Some(teacher)) = (race.finished, self.class.clone(), self.judge.clone(), self.teacher.clone()) else { return };
        let had = self.kept[self.at];
        self.got = judge.stars(Some(time), class.star_time);
        self.new = [0, 1, 2].map(|i| self.got[i] && had >> i & 1 == 0);
        self.kept[self.at] |= (0..3).filter(|i| self.got[*i]).map(|i| 1 << i).sum::<u8>();
        self.best[self.at] = Some(self.best[self.at].map_or(time, |b| b.min(time)));
        self.time = Some(time);
        self.runs += 1;
        self.write();
        self.thinking = true;
        let (send, starts, inputs, skill) = (self.send.get_mut().unwrap().clone(), self.starts, race.inputs.clone(), LESSONS[self.at].skill);
        crate::threads::spawn(move || {
            let mine = Arc::new(coach::replay(&class.track, &inputs));
            let advice = coach::advise(&class.track, skill, &mine, &teacher, &judge);
            // Nobody listens any more once the game closes.
            let _ = send.send(News::Advice(starts, mine, advice));
        });
    }
}

/// Whether this is a track of the school.
pub fn is_lesson(track: &Track) -> bool {
    track.id.starts_with("school-")
}

fn enter(mut school: ResMut<School>, library: Res<Library>) {
    if library.selected != SCHOOL {
        school.back = library.selected;
    }
    school.prepare();
}

/// Listens to what is asked for and moves the lesson on.
pub fn conduct(
    time: Res<Time>,
    screen: Res<State<Screen>>,
    mut asks: MessageReader<Ask>,
    mut school: ResMut<School>,
    mut library: ResMut<Library>,
    drive: Option<ResMut<Drive>>,
    mut seats: Query<&mut Seat>,
    mut next: ResMut<NextState<Screen>>,
) {
    let school = &mut *school;
    school.receive();
    school.since += time.delta_secs();
    let inside = *screen.get() == Screen::Lesson;
    let (mut drive, mut seat) = (drive, seats.single_mut().ok());
    for ask in asks.read() {
        match *ask {
            Ask::Pick(i) => school.choose(i),
            Ask::Start(i) => {
                school.choose(i);
                school.start = true;
            }
            Ask::Next => school.choose((school.at + 1) % LESSONS.len()),
            Ask::Watch => school.go(Stage::Watch),
            Ask::Again => {
                school.thinking = false;
                // From the teacher's drive the car changes hands, which puts it on the line by itself.
                if school.stage != Stage::Watch
                    && let (Some(drive), Some(seat)) = (&mut drive, &mut seat)
                {
                    drive.restart(seat);
                }
                school.go(Stage::Drive);
            }
            Ask::Leave if inside => {
                school.thinking = false;
                next.set(Screen::School);
            }
            Ask::Leave => {
                school.start = false;
                library.selected = school.back;
                next.set(Screen::Menu);
                return;
            }
        }
    }
    let Some(room) = school.rooms[school.at].clone() else { return };
    if library.selected != SCHOOL || library.current().is_none_or(|e| e.track.id != room.entry.track.id) {
        library.entries[SCHOOL] = Some(room.entry);
        library.selected = SCHOOL;
        school.class = Some(room.class);
        school.teacher = Some(room.teacher);
        school.judge = None;
        school.since = 0.0;
        return;
    }
    if std::mem::take(&mut school.start) {
        // The car was driving behind the page already.
        if let (Some(drive), Some(seat)) = (&mut drive, &mut seat) {
            drive.restart(seat);
        }
        next.set(Screen::Lesson);
    }
    let (Some(seat), Some(class)) = (seat, school.class.clone()) else { return };
    if school.judge.is_none() || school.starts != seat.starts {
        school.starts = seat.starts;
        school.judge = Some(Judge::new(&class));
        school.thinking = false;
    }
    if !inside {
        return;
    }
    let over = drive.is_some_and(|d| d.done > 1.1);
    match school.stage {
        Stage::Watch if over && seat.race.finished.is_some() => school.go(Stage::Drive),
        Stage::Drive if !school.thinking && over && seat.race.finished.is_some() => school.end(&seat.race),
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Stars and best times are there after a restart, and a broken line does no harm.
    #[test]
    fn stars_are_kept() {
        let folder = std::env::temp_dir().join(format!("tenths-school-{}", std::process::id()));
        let mut school = School::new(Some(folder.clone()));
        school.kept[2] = 5;
        school.best[2] = Some(21_345);
        school.write();
        let text = crate::disk::read_to_string(folder.join("school")).unwrap();
        crate::disk::write(folder.join("school"), format!("nonsense\n{text}school-line x\n")).unwrap();
        let again = School::new(Some(folder.clone()));
        assert_eq!((again.kept, again.best), (school.kept, school.best));
        assert_eq!((again.stars(2), again.total()), (2, 2));
        crate::disk::remove_dir_all(&folder).unwrap();
    }
}
