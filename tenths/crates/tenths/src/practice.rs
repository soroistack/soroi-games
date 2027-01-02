//! Practice: drives one part again and again, or from a checkpoint to the finish, from exactly the car you had there.
//! It also keeps the quickest drive of each part and puts them together as one run.

use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, channel};
use std::sync::{Arc, Mutex};

use bevy::prelude::*;
use tenths_sim::car::HZ;
use tenths_sim::run::Run;
use tenths_sim::track::Track;
use tenths_sim::{Event, Race};

use crate::debrief::Debrief;
use crate::game::{Drive, Moved, Screen, Seat};
use crate::guide::Guide;
use crate::library::{Entry, Library, Pose, SCHOOL, Trace, way_in};
use crate::noise::smoothstep;
use crate::shot::Shot;

pub struct PracticePlugin;

impl Plugin for PracticePlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(PreUpdate, prepare.after(Moved));
    }
}

/// Seconds the car waits at the checkpoint, so you can look first.
const READY: f32 = 0.7;
/// Seconds it rolls on after the part, and after the finish.
const REST: f32 = 0.45;
const REST_AT_FINISH: f32 = 2.4;
/// Seconds in which the ghost of the best parts moves over from one drive to the next.
const BLEND: f32 = 0.4;

/// A run at the moment it went through a checkpoint. The race goes on from it as if nothing happened.
struct Snap {
    race: Race,
    poses: Vec<Pose>,
}

type Marks = Vec<Option<Arc<Snap>>>;

/// The quickest drive of one part, with the run it was driven in.
#[derive(Clone)]
struct Piece {
    time: u32,
    trace: Arc<Trace>,
}

/// One part, or the rest of the track, driven over and over.
pub struct Bout {
    /// The checkpoint it starts at, counted from 1. 0 is the start line.
    pub from: usize,
    /// Only up to the next checkpoint.
    pub looped: bool,
    start: Arc<Snap>,
    /// The race time at that checkpoint.
    pub at: u32,
    /// How far along the road the car stands there, and after how many seconds of its run.
    way: f32,
    sec: f32,
    /// The quickest time so far, and the last one with its gap to the best before it.
    pub best: Option<u32>,
    pub last: Option<(u32, Option<i64>)>,
    /// Seconds to wait before the start, and after the end.
    wait: f32,
    over: Option<f32>,
}

/// What a thread worked out from saved runs.
struct Found {
    marks: Marks,
    parts: Vec<(usize, Arc<Trace>)>,
}

#[derive(Default)]
pub struct Drill {
    /// The track it belongs to. Empty until the first race there.
    id: String,
    /// The car at each checkpoint, as you last went through.
    marks: Marks,
    parts: Vec<Option<Piece>>,
    pub bout: Option<Bout>,
    /// The parts changed since they were last put together, and since they were saved.
    stale: bool,
    unsaved: bool,
    found: Option<Mutex<Receiver<Found>>>,
}

fn count(track: &Track) -> usize {
    track.gates.len() * track.laps.max(1)
}

/// How far along the road the start and each checkpoint are, one lap after the other.
pub fn gate_ways(track: &Track) -> Vec<f32> {
    let (start, last) = (track.start.node, track.gates.len() - 1);
    let mut ways = vec![start as f32];
    for lap in 0..track.laps.max(1) {
        for (i, gate) in track.gates.iter().enumerate() {
            // The last gate of a lap is the line itself.
            let node = if track.laps > 0 && i == last { start + (lap + 1) * track.round() } else { gate.node + lap * track.round() };
            ways.push(node as f32);
        }
    }
    ways
}

pub fn part_name(track: &Track, part: usize) -> String {
    let gates = track.gates.len();
    if track.laps > 0 { format!("Lap {}, part {}", part / gates + 1, part % gates + 1) } else { format!("Part {}", part + 1) }
}

fn mark(marks: &mut Marks, race: &Race, poses: &[Pose]) {
    let gate = race.splits.len();
    if marks.len() <= gate {
        marks.resize(gate + 1, None);
    }
    let mut race = race.clone();
    race.events.clear();
    marks[gate] = Some(Arc::new(Snap { race, poses: poses.to_vec() }));
}

/// Drives these inputs, as far as they go.
fn drive_again(run: Run, track: &Track, mut marks: Option<&mut Marks>) -> Trace {
    let mut race = Race::new(track);
    let mut poses = Vec::with_capacity(run.inputs.len());
    for &input in &run.inputs {
        race.step(input, track);
        poses.push(Pose::of(&race));
        let passed = race.events.iter().any(|e| matches!(e, Event::Checkpoint(..)));
        if passed && let Some(marks) = marks.as_deref_mut() {
            mark(marks, &race, &poses);
        }
    }
    Trace { run, poses, splits: race.splits, when: Vec::new() }
}

/// The checkpoints of your best run, and the saved parts.
fn find(track: &Track, best: Option<Run>, file: Option<PathBuf>) -> Found {
    let mut marks = Marks::new();
    if let Some(run) = best {
        drive_again(run, track, Some(&mut marks));
    }
    let text = file.and_then(|f| crate::disk::read_to_string(f).ok()).unwrap_or_default();
    let mut parts = Vec::new();
    for block in text.split("\n\n") {
        let Some((numbers, run)) = block.split_once('\n') else { continue };
        let Some(run) = Run::from_text(run).filter(|r| r.track == track.id) else { continue };
        let trace = Arc::new(drive_again(run, track, None));
        parts.extend(numbers.split(',').filter_map(|n| n.parse::<usize>().ok()).map(|n| (n, trace.clone())));
    }
    Found { marks, parts }
}

/// The best parts one after another as one run. None while a part is missing, or when all come from the same run.
fn join(parts: &[Option<Piece>], track: &Track) -> Option<Trace> {
    let first = parts.first()?.as_ref()?;
    if parts.iter().flatten().all(|p| Arc::ptr_eq(&p.trace, &first.trace)) {
        return None;
    }
    let (mut poses, mut inputs, mut splits): (Vec<Pose>, Vec<_>, Vec<u32>) = default();
    let mut gone = 0u32;
    let second = HZ as f32;
    for (i, part) in parts.iter().enumerate() {
        let part = part.as_ref()?;
        let from = match i.checked_sub(1) {
            Some(before) => *part.trace.splits.get(before)?,
            None => 0,
        };
        let place = |n: usize| n as f32 / second + (from as f32 - gone as f32) / 1000.0;
        let begin = poses.len();
        // How far the last drive ended from where this one begins.
        let seam = poses.last().copied().zip(part.trace.at(place(begin) - 1.0 / second)).map(|(a, b)| (a.pos - b.pos, a.rot * b.rot.inverse()));
        let end = ((gone + part.time) as u64 * HZ as u64 / 1000) as usize;
        for n in begin..end {
            let at = place(n).max(0.0);
            let Some(mut pose) = part.trace.at(at) else { break };
            if let Some((shift, turn)) = seam {
                let left = 1.0 - smoothstep(0.0, BLEND, (n - begin) as f32 / second);
                pose.pos += shift * left;
                pose.rot = Quat::IDENTITY.slerp(turn, left) * pose.rot;
            }
            poses.push(pose);
            inputs.push(part.trace.run.inputs.get((at * second + 0.5) as usize).copied().unwrap_or_default());
        }
        gone += part.time;
        splits.push(gone);
    }
    let run = Run { track: track.id.clone(), time: gone, inputs };
    Some(Trace::from_poses(run, poses, splits, track))
}

impl Drill {
    /// The quickest time of a part.
    fn part(&self, part: usize) -> Option<u32> {
        self.parts.get(part)?.as_ref().map(|p| p.time)
    }

    /// What your best parts make together.
    pub fn sum(&self) -> Option<u32> {
        let all: Option<u32> = self.parts.iter().map(|p| p.as_ref().map(|p| p.time)).sum();
        all.filter(|_| !self.parts.is_empty())
    }

    fn offer(&mut self, part: usize, trace: &Arc<Trace>, track: &Track) -> bool {
        self.parts.resize(count(track), None);
        let Some(time) = trace.parts().get(part).copied() else { return false };
        if part >= self.parts.len() || self.part(part).is_some_and(|b| b <= time) {
            return false;
        }
        self.parts[part] = Some(Piece { time, trace: trace.clone() });
        self.stale = true;
        true
    }

    /// Looks at the race after each step. At a checkpoint it remembers the car and the time of the part.
    pub fn passed(&mut self, race: &Race, poses: &[Pose], track: &Track) {
        if !race.events.iter().any(|e| matches!(e, Event::Checkpoint(..) | Event::Finish(_))) {
            return;
        }
        if race.finished.is_none() {
            mark(&mut self.marks, race, poses);
        }
        let part = race.splits.len() - 1;
        let time = race.splits[part] - part.checked_sub(1).map_or(0, |b| race.splits[b]);
        if self.part(part).is_none_or(|b| time < b) {
            let run = Run { track: track.id.clone(), time: 0, inputs: race.inputs.clone() };
            let trace = Arc::new(Trace { run, poses: poses.to_vec(), splits: race.splits.clone(), when: Vec::new() });
            self.unsaved |= self.offer(part, &trace, track);
        }
        let Some(bout) = self.bout.as_mut().filter(|b| b.over.is_none()) else { return };
        if bout.looped && part == bout.from || race.finished.is_some() {
            let time = race.splits[part] - bout.at;
            bout.last = Some((time, bout.best.map(|b| time as i64 - b as i64)));
            bout.best = Some(bout.best.map_or(time, |b| b.min(time)));
            bout.over = Some(if bout.looped { REST } else { REST_AT_FINISH });
        }
    }

    pub fn on(&self) -> bool {
        self.bout.is_some()
    }

    /// The car still stands at the checkpoint.
    pub fn holds(&mut self, seconds: f32) -> bool {
        let Some(bout) = &mut self.bout else { return false };
        bout.wait -= seconds;
        bout.wait > 0.0
    }

    /// It is time for the next try.
    pub fn rested(&mut self, seconds: f32) -> bool {
        let Some(over) = self.bout.as_mut().and_then(|b| b.over.as_mut()) else { return false };
        *over -= seconds;
        *over <= 0.0
    }

    /// How far along the road the car waits.
    pub fn held(&self) -> Option<f32> {
        self.bout.as_ref().filter(|b| b.wait > 0.0).map(|b| b.way)
    }

    /// Seconds that you came to the start of the practice later than this run. Ghosts wait for you there.
    pub fn late(&self, trace: &Trace) -> f32 {
        self.bout.as_ref().map_or(0.0, |b| b.sec - trace.reached(b.way).unwrap_or(b.sec))
    }

    /// The same in thousandths, for splits.
    pub fn late_at_gate(&self, splits: &[u32]) -> i64 {
        let Some(bout) = self.bout.as_ref().filter(|b| b.from > 0) else { return 0 };
        splits.get(bout.from - 1).map_or(0, |s| bout.at as i64 - *s as i64)
    }

    /// The race time at which the practice starts.
    pub fn since(&self) -> u32 {
        self.bout.as_ref().map_or(0, |b| b.at)
    }

    fn known(&self, gate: usize) -> bool {
        gate == 0 || self.marks.get(gate).is_some_and(|m| m.is_some())
    }

    /// The next checkpoint in this direction that you have been through.
    fn beside(&self, gate: usize, by: i32) -> Option<usize> {
        let mut gate = gate as i32 + by;
        while gate >= 0 && gate <= self.marks.len() as i32 {
            if self.known(gate as usize) {
                return Some(gate as usize);
            }
            gate += by;
        }
        None
    }

    /// Runs with the numbers of the parts that are taken from them.
    fn to_text(&self) -> String {
        let mut out = String::new();
        for (i, piece) in self.parts.iter().enumerate() {
            let Some(piece) = piece else { continue };
            let same = |p: &Option<Piece>| p.as_ref().is_some_and(|p| Arc::ptr_eq(&p.trace, &piece.trace));
            if self.parts[..i].iter().any(same) {
                continue;
            }
            let numbers: Vec<String> = (i..self.parts.len()).filter(|k| same(&self.parts[*k])).map(|k| k.to_string()).collect();
            out += &format!("{}\n{}\n", numbers.join(","), piece.trace.run.to_text());
        }
        out
    }
}

/// Puts the car at a checkpoint, with everything it had when you went through.
pub fn begin(drive: &mut Drive, seat: &mut Seat, entry: &Entry, from: usize, looped: bool) {
    let track = &entry.track;
    let start = if from == 0 {
        Arc::new(Snap { race: drive.fresh.clone(), poses: Vec::new() })
    } else {
        let Some(snap) = drive.drill.marks.get(from).cloned().flatten() else { return };
        snap
    };
    let split = |splits: &[u32]| if from == 0 { Some(0) } else { splits.get(from - 1).copied() };
    let Some(at) = split(&start.race.splits) else { return };
    let way = if from == 0 {
        track.start.node as f32
    } else {
        way_in(track, start.race.car.pos.as_vec3(), gate_ways(track)[from], from / track.gates.len())
    };
    let best = if looped {
        drive.drill.part(from)
    } else {
        entry.best.as_ref().and_then(|b| split(&b.splits).map(|s| b.run.time - s))
    };
    let sec = ((start.race.ticks as f32 - 1.0) / HZ as f32).max(0.0);
    drive.drill.bout = Some(Bout { from, looped, start, at, way, sec, best, last: None, wait: READY, over: None });
    again(drive, seat);
}

/// The next try of the same practice.
pub fn again(drive: &mut Drive, seat: &mut Seat) {
    let Some(bout) = &mut drive.drill.bout else { return };
    bout.wait = READY;
    bout.over = None;
    let start = bout.start.clone();
    drive.put(seat, start.race.clone(), start.poses.clone());
}

/// What your newest run is held against after the finish.
pub fn model(entry: &Entry, mine: &Arc<Trace>) -> (&'static str, Arc<Trace>) {
    if let Some(together) = &entry.together {
        return ("your best parts put together", together.clone());
    }
    match &entry.best {
        Some(best) if !Arc::ptr_eq(best, mine) => ("your best run", best.clone()),
        _ => ("the auto driver", entry.pilot.clone()),
    }
}

/// A part of your newest run beside the same part of its model.
#[derive(Clone, Copy)]
pub struct Row {
    pub part: usize,
    pub time: u32,
    pub model: u32,
}

impl Row {
    pub fn lost(&self) -> i64 {
        self.time as i64 - self.model as i64
    }
}

/// The parts of your newest run, the one that lost most first.
pub fn weak(entry: &Entry) -> Vec<Row> {
    let Some(mine) = entry.tries.front().filter(|t| t.run.time > 0) else { return Vec::new() };
    let model = model(entry, mine).1.parts();
    let mut rows: Vec<Row> = mine.parts().into_iter().zip(model).enumerate().map(|(part, (time, model))| Row { part, time, model }).collect();
    rows.sort_by_key(|r| -r.lost());
    rows
}

const DIGITS: [KeyCode; 6] = [KeyCode::Digit1, KeyCode::Digit2, KeyCode::Digit3, KeyCode::Digit4, KeyCode::Digit5, KeyCode::Digit6];

pub fn keys(
    keys: Res<ButtonInput<KeyCode>>,
    pads: Query<&Gamepad>,
    screen: Res<State<Screen>>,
    library: Res<Library>,
    drive: Option<ResMut<Drive>>,
    mut seats: Query<&mut Seat>,
    mut page: ResMut<Debrief>,
    mut guide: ResMut<Guide>,
    shot: Option<Res<Shot>>,
) {
    let (Some(mut drive), Ok(mut seat)) = (drive, seats.single_mut()) else { return };
    let watched = drive.auto && shot.is_none_or(|s| s.presses.is_empty());
    if *screen.get() != Screen::Race || watched || drive.show > 0.0 {
        return;
    }
    let drive = &mut *drive;
    let Some(entry) = &library.entries[drive.index] else { return };
    let hit = |key: KeyCode, button: GamepadButton| keys.just_pressed(key) || pads.iter().any(|p| p.just_pressed(button));
    let practise = hit(KeyCode::KeyP, GamepadButton::RightTrigger);
    // In practice and after the finish that button does something else.
    let free = drive.drill.bout.is_none() && drive.outcome.is_none();
    if keys.just_pressed(KeyCode::KeyF) || free && pads.iter().any(|p| p.just_pressed(GamepadButton::DPadUp)) {
        guide.0 = !guide.0;
    }
    if drive.outcome.is_some() {
        if hit(KeyCode::KeyE, GamepadButton::DPadDown) {
            page.0 = !page.0;
        }
        let picked = if practise { Some(0) } else { DIGITS.iter().position(|d| page.0 && keys.just_pressed(*d)) };
        if let Some(row) = picked.and_then(|i| weak(entry).get(i).copied()) {
            begin(drive, &mut seat, entry, row.part, true);
        }
        return;
    }
    let Some((from, looped)) = drive.drill.bout.as_ref().map(|b| (b.from, b.looped)) else {
        if practise {
            let last = seat.race.splits.len();
            let from = (0..=last).rev().find(|g| drive.drill.known(*g)).unwrap_or(0);
            begin(drive, &mut seat, entry, from, true);
        }
        return;
    };
    let by = hit(KeyCode::KeyE, GamepadButton::DPadUp) as i32 - hit(KeyCode::KeyQ, GamepadButton::DPadDown) as i32;
    if practise {
        drive.restart(&mut seat);
    } else if hit(KeyCode::KeyR, GamepadButton::North) {
        again(drive, &mut seat);
    } else if hit(KeyCode::KeyL, GamepadButton::LeftThumb) {
        begin(drive, &mut seat, entry, from, !looped);
    } else if by != 0
        && let Some(next) = drive.drill.beside(from, by)
    {
        begin(drive, &mut seat, entry, next, looped);
    }
}

/// Reads what was saved, and puts the best parts together while nobody drives.
fn prepare(screen: Res<State<Screen>>, drive: Option<ResMut<Drive>>, mut library: ResMut<Library>, seats: Query<&Seat>, shot: Option<Res<Shot>>) {
    let Some(mut drive) = drive else { return };
    let drive = drive.bypass_change_detection();
    if drive.index == SCHOOL {
        return;
    }
    let library = library.bypass_change_detection();
    let folder = library.folder.clone();
    let Some(entry) = &mut library.entries[drive.index] else { return };
    let track = entry.track.clone();
    let file = folder.map(|f| f.join(format!("{}.parts", track.id)));
    let drill = &mut drive.drill;
    if drill.id.is_empty() && *screen.get() == Screen::Race {
        drill.id = track.id.clone();
        for trace in entry.best.iter().chain(entry.tries.iter().filter(|t| t.run.time > 0)) {
            for part in 0..count(&track) {
                drill.offer(part, trace, &track);
            }
        }
        let (send, found) = channel();
        let (road, best, from) = (track.clone(), entry.best.as_ref().map(|b| b.run.clone()), file.clone());
        let work = crate::threads::spawn(move || {
            // Nobody listens any more once the track changes.
            let _ = send.send(find(&road, best, from));
        });
        if shot.is_some() {
            work.join().expect("a saved run can be driven again");
        }
        drill.found = Some(Mutex::new(found));
    }
    if drill.id != track.id {
        return;
    }
    let found = drill.found.as_mut().and_then(|f| f.get_mut().ok()?.try_recv().ok());
    if let Some(found) = found {
        drill.found = None;
        for (gate, snap) in found.marks.into_iter().enumerate() {
            if drill.marks.len() <= gate {
                drill.marks.resize(gate + 1, None);
            }
            if drill.marks[gate].is_none() {
                drill.marks[gate] = snap;
            }
        }
        for (part, trace) in &found.parts {
            drill.offer(*part, trace, &track);
        }
    }
    let idle = drill.held().is_some() || seats.single().is_ok_and(|s| !s.race.started || s.race.finished.is_some());
    if !drill.stale || !idle && !drive.auto {
        return;
    }
    drill.stale = false;
    entry.together = join(&drill.parts, &track).map(Arc::new);
    // Until the saved parts are read, the file may know better ones.
    if drill.unsaved
        && drill.found.is_none()
        && let Some(file) = file
    {
        drill.unsaved = false;
        save(&file, &drill.to_text());
    }
}

fn save(file: &Path, text: &str) {
    let folder = file.parent().unwrap_or(Path::new("."));
    if let Err(e) = crate::disk::create_dir_all(folder).and_then(|_| crate::disk::write(file, text)) {
        warn!("could not save the best parts to {}: {e}", file.display());
    }
}

#[cfg(test)]
mod tests {
    use tenths_sim::{bot, tracks};

    use super::*;

    /// A race that goes on from a checkpoint ends like the one it was taken from, and the best parts of two runs
    /// survive a restart.
    #[test]
    fn a_checkpoint_goes_on_and_best_parts_are_kept() {
        let track = tracks::build(0);
        let runs = [47.0, 38.0].map(|nerve| bot::attempt(&track, bot::Style { nerve, cut: 0.4, slide: 0.0 }).expect("gets to the end").0);
        let mut marks = Marks::new();
        let first = drive_again(runs[0].clone(), &track, Some(&mut marks));
        let mut race = marks[1].as_ref().unwrap().race.clone();
        for &input in &runs[0].inputs[race.ticks as usize..] {
            race.step(input, &track);
        }
        assert_eq!(race.finished, Some(runs[0].time));

        let mut drill = Drill::default();
        let second = Arc::new(drive_again(runs[1].clone(), &track, None));
        drill.offer(0, &second, &track);
        for part in 1..count(&track) {
            drill.offer(part, &Arc::new(drive_again(runs[0].clone(), &track, None)), &track);
        }
        let together = join(&drill.parts, &track).unwrap();
        assert_eq!(together.run.time, second.splits[0] + runs[0].time - first.splits[0]);
        assert!(together.reached(*gate_ways(&track).last().unwrap() - 2.0).is_some(), "it gets to the end");

        let file = std::env::temp_dir().join(format!("tenths-parts-{}", std::process::id()));
        save(&file, &drill.to_text());
        let found = find(&track, None, Some(file.clone()));
        let mut again = Drill::default();
        for (part, trace) in &found.parts {
            again.offer(*part, trace, &track);
        }
        assert_eq!(again.sum(), drill.sum());
        crate::disk::remove_file(&file).unwrap();
    }
}
