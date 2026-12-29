//! Cuts a run like a race on TV. It finds the moments worth seeing, puts cameras beside the road where nothing stands in
//! the way, and gives every camera its own hand. Where a camera looks depends only on the step of the run, so you can
//! stop and wind back at any time.


use bevy::prelude::*;
use tenths_sim::car::{Car, HZ};
use tenths_sim::collide::ray;
use tenths_sim::track::{Surface, Track};
use tenths_sim::{Event, Race};

use crate::library::{Trace, clock, way_in};
use crate::moving::Whale;
use crate::noise::smoothstep;

const SECOND: f32 = HZ as f32;
/// Steps that the car stands on the line before it goes.
pub const LEAD: usize = (2.4 * SECOND) as usize;
/// Steps after the finish.
const TAIL: usize = 5 * HZ as usize;

/// A whole run, driven once and kept.
pub struct Film {
    cars: Vec<Car>,
    pub events: Vec<(usize, Event)>,
    /// The gates in the order they were taken.
    pub gates: Vec<(usize, usize)>,
    /// The steps at which each lap but the last was done.
    pub laps: Vec<usize>,
    pub finish: Option<usize>,
    pub time: u32,
    /// Sums of all places so far, for the middle of any part, and the metres driven.
    sums: Vec<Vec3>,
    metres: Vec<f32>,
    /// How far along the road, in nodes, every 8 steps.
    pub ways: Vec<f32>,
}

impl Film {
    pub fn new(trace: &Trace, track: &Track, fresh: &Race) -> Film {
        let mut race = fresh.clone();
        let mut film = Film {
            cars: vec![race.car.clone(); LEAD],
            events: Vec::new(),
            gates: Vec::new(),
            laps: Vec::new(),
            finish: None,
            time: trace.run.time,
            sums: vec![Vec3::ZERO],
            metres: vec![0.0],
            ways: Vec::new(),
        };
        for input in trace.run.inputs.iter().copied().chain(std::iter::repeat_n(default(), TAIL)) {
            // A run that was given up stops where it ended.
            if film.cars.len() >= LEAD + trace.run.inputs.len() && race.finished.is_none() {
                break;
            }
            let before = race.taken.clone();
            race.step(input, track);
            let at = film.cars.len();
            film.events.extend(race.events.iter().map(|e| (at, *e)));
            film.gates.extend((0..before.len()).filter(|&i| race.taken[i] && !before[i]).map(|i| (at, i)));
            film.laps.extend(race.events.iter().any(|e| matches!(e, Event::Lap(..))).then_some(at));
            if race.finished.is_some() && film.finish.is_none() {
                film.finish = Some(at);
            }
            film.cars.push(race.car.clone());
        }
        let mut near = track.start.node as f32;
        for i in 0..film.cars.len() {
            let p = film.cars[i].pos.as_vec3();
            film.sums.push(film.sums[i] + (p - film.cars[0].pos.as_vec3()));
            let step = if i == 0 { 0.0 } else { p.distance(film.cars[i - 1].pos.as_vec3()) };
            film.metres.push(film.metres[i] + if step > 3.0 { 0.0 } else { step });
            if i % 8 == 0 {
                near = way_in(track, p, near, film.lap(i));
                film.ways.push(near);
            }
        }
        film
    }

    pub fn last(&self) -> usize {
        self.cars.len() - 1
    }

    pub fn car(&self, step: usize) -> &Car {
        &self.cars[step.min(self.last())]
    }

    /// How many laps are done at this step.
    pub fn lap(&self, step: usize) -> usize {
        self.laps.partition_point(|l| *l <= step)
    }

    /// How far along the road the car is, from lap to lap.
    pub fn way(&self, at: f32) -> f32 {
        self.ways[(at.max(0.0) as usize / 8).min(self.ways.len() - 1)]
    }

    fn pos(&self, at: f32) -> Vec3 {
        let (a, b) = (self.car(at.max(0.0) as usize), self.car(at.max(0.0) as usize + 1));
        a.pos.as_vec3().lerp(b.pos.as_vec3(), at.max(0.0).fract())
    }

    fn vel(&self, at: f32) -> Vec3 {
        self.car(at.max(0.0) as usize).vel.as_vec3()
    }

    /// The middle of the way from `reach` steps before to `reach` steps after.
    fn around(&self, at: f32, reach: f32) -> Vec3 {
        let sum = |t: f32| {
            let t = t.clamp(0.0, self.last() as f32);
            self.sums[t as usize].lerp(self.sums[t as usize + 1], t.fract())
        };
        let (from, to) = ((at - reach).clamp(0.0, self.last() as f32 - 1.0), (at + reach).clamp(1.0, self.last() as f32));
        self.cars[0].pos.as_vec3() + (sum(to) - sum(from)) / (to - from).max(0.5)
    }

    /// The step when the car has driven this many metres more.
    fn ahead(&self, at: f32, metres: f32) -> f32 {
        let i = at.clamp(0.0, self.last() as f32) as usize;
        let want = self.metres[i] + (self.metres[i + 1] - self.metres[i]) * at.fract() + metres;
        let j = self.metres.partition_point(|m| *m < want).clamp(1, self.metres.len() - 1);
        let (a, b) = (self.metres[j - 1], self.metres[j]);
        j as f32 - 1.0 + ((want - a) / (b - a).max(1e-4)).clamp(0.0, 1.0)
    }

    fn node<'a>(&self, track: &'a Track, at: f32) -> &'a tenths_sim::track::Node {
        &track.nodes[track.on_ring(self.way(at) as usize)]
    }
}

/// Where a camera stands or what it rides on.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Mount {
    /// Rolls past the nose while the car waits on the line.
    Grid,
    /// On a tripod: turns with the car and zooms, so the car keeps its size. The height of the picture at the car in
    /// metres, at the start and at the end.
    Side { eye: Vec3, tall: (f32, f32) },
    /// Low beside the road with a wide lens that does not zoom.
    Low { eye: Vec3 },
    /// On an arm that goes up with the car.
    Crane { eye: Vec3, rise: f32 },
    Heli,
    /// In front of the car, looking back at it.
    Lead,
    /// Beside a wheel: the side, and whether it looks back from the front.
    Wheel { side: f32, back: bool },
    Roof,
    /// Over the bonnet, looking at the one who drives.
    Driver,
    /// Around the car.
    Round,
}

/// What a camera sees at one moment.
#[derive(Clone, Copy)]
pub struct View {
    pub eye: Vec3,
    pub rot: Quat,
    /// The height of the picture in degrees.
    pub fov: f32,
    /// Metres to what is sharp.
    pub focus: f32,
    /// How open the lens is.
    pub open: f32,
    /// It moves with the car.
    pub rides: bool,
}

#[derive(Clone, Copy, Debug)]
pub struct Cut {
    pub from: f32,
    pub to: f32,
    pub mount: Mount,
}

/// Something to tell about a moment: a number and what it is.
pub struct Fact {
    pub at: f32,
    pub big: String,
    pub small: &'static str,
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Kind {
    Jump,
    Slide,
    Loop,
    Wall,
    Water,
    /// A jump with a whale over it.
    Whale,
    /// Into something hard.
    Crash,
}

#[derive(Clone, Copy, Debug)]
struct Moment {
    kind: Kind,
    from: f32,
    peak: f32,
    to: f32,
    worth: f32,
}

#[derive(Default)]
pub struct Plan {
    pub cuts: Vec<Cut>,
    pub facts: Vec<Fact>,
    /// The middle and half the length of each part in slow motion.
    pub slow: Vec<(f32, f32)>,
}

impl Plan {
    pub fn cut(&self, at: f32) -> Cut {
        let i = self.cuts.partition_point(|c| c.from <= at).max(1) - 1;
        self.cuts[i]
    }

    /// How fast time goes here.
    pub fn pace(&self, at: f32) -> f32 {
        let deep = self.slow.iter().map(|(mid, half)| 1.0 - smoothstep(*half, half + 0.14 * SECOND, (at - mid).abs())).fold(0.0, f32::max);
        1.0 - 0.74 * deep
    }
}

/// Stretches of the run that do the same thing, at least this many steps long.
fn stretches(film: &Film, least: usize, does: impl Fn(&Car) -> bool) -> Vec<(usize, usize)> {
    let mut found = Vec::new();
    let mut from = None;
    for i in LEAD..=film.finish.unwrap_or(film.last()) + 1 {
        let on = i <= film.last() && does(film.car(i));
        match (on, from) {
            (true, None) => from = Some(i),
            (false, Some(a)) => {
                if i - a >= least {
                    found.push((a, i));
                }
                from = None;
            }
            _ => {}
        }
    }
    found
}

const LAP: &str = "on the line";
const BEST_LAP: &str = "the best lap";

fn moments(film: &Film, track: &Track) -> (Vec<Moment>, Vec<Fact>) {
    let mut found = Vec::new();
    let mut facts = Vec::new();
    for (a, b) in stretches(film, 12, |c| c.up().y < 0.55) {
        if (a..b).any(|i| film.car(i).up().y < -0.5) {
            let (from, to) = (a as f32 - 0.5 * SECOND, b as f32 + 0.45 * SECOND);
            found.push(Moment { kind: Kind::Loop, from, peak: (a + b) as f32 / 2.0, to, worth: 2.6 });
            let steep = (a..b).map(|i| film.car(i).fwd().y.abs()).fold(0.0, f64::max);
            facts.push(Fact { at: b as f32, big: "360\u{b0}".into(), small: if steep > 0.8 { "around the loop" } else { "around the corkscrew" } });
        }
    }
    for (a, b) in stretches(film, (0.3 * SECOND) as usize, |c| c.up().y < 0.72 && c.grounded() > 1) {
        let low = (a..b).map(|i| film.car(i).up().y).fold(1.0, f64::min);
        // Not the beginning or the end of a loop.
        let around = found.iter().any(|m| m.kind == Kind::Loop && m.from < b as f32 + 0.4 * SECOND && m.to > a as f32 - 0.4 * SECOND);
        if !around && low > -0.5 {
            found.push(Moment { kind: Kind::Wall, from: a as f32, peak: (a + b) as f32 / 2.0, to: b as f32, worth: 1.7 + (0.7 - low as f32) });
            facts.push(Fact { at: b as f32, big: format!("{:.0}\u{b0}", low.acos().to_degrees()), small: "up the wall" });
        }
    }
    let mut quiet = 0;
    for i in LEAD..=film.finish.unwrap_or(film.last()) {
        let car = film.car(i);
        if i < quiet || car.hit < 6.0 || car.hit_n.y > 0.6 {
            continue;
        }
        quiet = i + 2 * HZ as usize;
        let at = i as f32;
        found.push(Moment { kind: Kind::Crash, from: at, peak: at + 0.16 * SECOND, to: at + 0.9 * SECOND, worth: 1.9 + car.hit as f32 / 10.0 });
        facts.push(Fact { at, big: format!("{:.0} km/h", film.car(i - 1).vel.length() * 3.6), small: "into the wall" });
    }
    for (a, b) in stretches(film, 20, |c| c.on(Surface::Water) > 0.0) {
        found.push(Moment { kind: Kind::Water, from: a as f32, peak: a as f32 + 0.25 * SECOND, to: b as f32, worth: 2.0 });
    }
    if let Some(whale) = Whale::of(track)
        && let Some(i) = film.ways.iter().position(|w| *w >= whale.node as f32).filter(|&i| i > 0)
    {
        let at = i as f32 * 8.0;
        found.push(Moment { kind: Kind::Whale, from: at - 0.9 * SECOND, peak: at, to: at + 0.9 * SECOND, worth: 4.0 });
        facts.push(Fact { at, big: "Under".into(), small: "the whale" });
    }
    for (a, b) in stretches(film, (0.42 * SECOND) as usize, |c| c.grounded() == 0 && c.up().y > 0.55) {
        let air = (b - a) as f32 / SECOND;
        let far = film.pos(a as f32).distance(film.pos(b as f32));
        found.push(Moment { kind: Kind::Jump, from: a as f32, peak: a as f32 + (b - a) as f32 * 0.55, to: b as f32, worth: 0.6 + air * 1.7 });
        let down = film.pos(a as f32).y - film.pos(b as f32).y;
        if down > 12.0 {
            facts.push(Fact { at: b as f32, big: format!("{down:.0} m"), small: "straight down" });
        } else if far > 18.0 {
            facts.push(Fact { at: b as f32, big: format!("{far:.0} m"), small: "through the air" });
        }
    }
    for (a, b) in stretches(film, (0.45 * SECOND) as usize, |c| c.drift > 0.35 && c.slip().abs() > 0.17) {
        let deepest = (a..b).max_by(|&x, &y| film.car(x).slip().abs().total_cmp(&film.car(y).slip().abs())).unwrap_or(a);
        let angle = film.car(deepest).slip().abs() as f32;
        let long = ((b - a) as f32 / SECOND).min(1.6);
        found.push(Moment { kind: Kind::Slide, from: a as f32, peak: deepest as f32, to: b as f32, worth: angle * 1.9 + long * 0.5 });
        if angle > 0.42 {
            facts.push(Fact { at: deepest as f32, big: format!("{:.0}\u{b0}", angle.to_degrees()), small: "sideways" });
        }
    }
    let end = film.finish.unwrap_or(film.last());
    let fastest = (LEAD..end).max_by(|&x, &y| film.car(x).vel.length_squared().total_cmp(&film.car(y).vel.length_squared()));
    if let Some(i) = fastest {
        facts.push(Fact { at: i as f32, big: format!("{:.0} km/h", film.car(i).vel.length() * 3.6), small: "top speed" });
    }
    let laps: Vec<(usize, usize, u32)> = film.events.iter().filter_map(|(at, e)| if let Event::Lap(n, time) = e { Some((*at, *n, *time)) } else { None }).collect();
    let last = laps.last().zip(film.finish).map(|_| film.time - laps.iter().map(|l| l.2).sum::<u32>());
    let best = laps.iter().map(|l| l.2).chain(last).min();
    for (at, n, time) in laps {
        let small = if Some(time) == best { BEST_LAP } else { LAP };
        facts.push(Fact { at: at as f32, big: format!("Lap {}, {}", n + 1, clock(time)), small });
    }
    if let Some(finish) = film.finish {
        facts.push(Fact { at: finish as f32, big: clock(film.time), small: "at the finish" });
    }
    // Only one at a time.
    facts.sort_by(|a, b| a.at.total_cmp(&b.at));
    let mut last = f32::MIN;
    facts.retain(|f| {
        let keep = f.at - last > 1.9 * SECOND || ["at the finish", BEST_LAP, LAP].contains(&f.small);
        if keep {
            last = f.at;
        }
        keep
    });
    (found, facts)
}

/// What a camera beside the road is for.
#[derive(Clone, Copy, PartialEq)]
enum Style {
    Tele,
    Close,
    Low,
    Wide,
    Crane,
}

pub struct Stage<'a> {
    pub film: &'a Film,
    pub track: &'a Track,
    pub sun: Vec3,
    /// The boards with arrows in the corners.
    pub boards: &'a [Vec3],
}

impl Stage<'_> {
    fn ground(&self, p: Vec3) -> f32 {
        self.track.ground.high(p.x as f64, p.z as f64) as f32
    }

    /// Nothing stands between the two places.
    fn clear(&self, eye: Vec3, to: Vec3) -> bool {
        let way = to - eye;
        let long = way.length().max(0.1);
        let steps = (long / 4.0).ceil() as usize;
        if (1..steps).any(|i| {
            let p = eye + way * (i as f32 / steps as f32);
            p.y < self.ground(p) + 0.1
        }) {
            return false;
        }
        let flat = Vec2::new(way.x, way.z);
        let hidden = self.track.ground.things.iter().any(|t| {
            let foot = t.foot.as_vec3();
            let from = Vec2::new(foot.x - eye.x, foot.z - eye.z);
            let part = (from.dot(flat) / flat.length_squared().max(1e-3)).clamp(0.0, 1.0);
            let high = eye.y + way.y * part - foot.y;
            // The crown of a tree is wider than what a car can hit, and has its tip at the top.
            let wide = if t.kind == tenths_sim::ground::Kind::Tree { (t.tall as f32 - high.max(0.0)) * 0.30 + 0.8 } else { t.radius as f32 };
            from.distance(flat * part) < wide && high < t.tall as f32
        });
        let board = self.boards.iter().any(|b| {
            let part = ((b - eye).dot(way) / (long * long)).clamp(0.0, 1.0);
            let gap = (eye + way * part - b).abs();
            gap.x.hypot(gap.z) < 1.7 && gap.y < 1.0
        });
        if hidden || board {
            return false;
        }
        // Piece by piece, so only the road close to the line is looked at.
        let dir = (way / long).as_dvec3();
        let pieces = (long / 10.0).ceil() as usize;
        (0..pieces).all(|i| {
            let from = eye.as_dvec3() + dir * (long / pieces as f32 * i as f32) as f64;
            let len = (long / pieces as f32) as f64;
            let to = from + dir * len;
            ray(&self.track.collider.near(from.min(to), from.max(to)), from, dir, len).is_none()
        })
    }

    /// The best place beside the road for this part of the run, and how good it is.
    fn beside(&self, a: f32, b: f32, style: Style, last: Option<(Vec3, f32)>) -> Option<(Vec3, f32, f32)> {
        // Metres from the edge of the road, and over it.
        let places: &[(f32, f32)] = match style {
            Style::Low => &[(0.9, 0.55), (1.6, 0.45), (0.9, 1.55), (2.4, 1.7)],
            Style::Close => &[(2.0, 1.7), (3.5, 1.4), (5.0, 2.3), (8.0, 3.2)],
            Style::Tele => &[(4.0, 1.9), (9.0, 3.0), (15.0, 5.0), (24.0, 8.0)],
            Style::Crane => &[(5.0, 1.2), (9.0, 1.5), (13.0, 2.0)],
            Style::Wide => &[(16.0, 3.0), (26.0, 6.0), (36.0, 9.0), (46.0, 14.0)],
        };
        let along: &[f32] = match style {
            Style::Tele => &[0.7, 1.0, 1.25],
            Style::Wide => &[0.3, 0.5, 0.7],
            _ => &[0.45, 0.62, 0.8],
        };
        let mut best: Option<(Vec3, f32, f32)> = None;
        for part in along {
            let node = self.film.node(self.track, a + (b - a) * part);
            let right = node.right().as_vec3().with_y(0.0).normalize_or(Vec3::X);
            for side in [-1.0f32, 1.0] {
                for &(off, high) in places {
                    let mut eye = node.pos.as_vec3() + right * side * (node.half as f32 + off) + Vec3::Y * high;
                    eye.y = eye.y.max(self.ground(eye) + 0.6);
                    let away = |n: &tenths_sim::track::Node| {
                        let d = n.pos.as_vec3() - eye;
                        // Hoops and legs stand around a road that turns over.
                        let twisted = n.up.y < 0.8 || n.skin == Surface::Deck;
                        n.road && if twisted { d.length() < n.half as f32 + 14.0 } else { d.x.hypot(d.z) < n.half as f32 + 0.7 && d.y.abs() < 5.0 }
                    };
                    let inside = self.track.ground.things.iter().any(|t| {
                        let d = t.foot.as_vec3() - eye;
                        d.x.hypot(d.z) < t.radius as f32 + 1.2
                    });
                    // Not between the seats beside the start.
                    let start = &self.track.start;
                    let from = eye.as_dvec3() - start.pos;
                    let seats = (-5.0..33.0).contains(&from.dot(start.fwd)) && (9.0..26.0).contains(&from.dot(start.right()).abs());
                    if inside || seats || self.track.nodes.iter().step_by(2).any(away) {
                        continue;
                    }
                    let spots = (0..9).map(|i| a + (b - a) * i as f32 / 8.0).map(|at| self.film.pos(at) + Vec3::Y * 0.3);
                    let (mut seen, mut wheels, mut near, mut far, mut light) = (0.0, 0.0, f32::MAX, 0.0f32, 0.0);
                    for p in spots {
                        let d = p.distance(eye);
                        (near, far) = (near.min(d), far.max(d));
                        light += (eye - p).normalize_or_zero().dot(self.sun) / 9.0;
                        seen += self.clear(eye, p) as i32 as f32 / 9.0;
                        wheels += self.clear(eye, p - Vec3::Y * 0.5) as i32 as f32 / 9.0;
                    }
                    let mut score = seen * 3.0 + wheels * 0.9 + light * 0.45 + (far / near.max(1.0) / 7.0).min(0.7);
                    score -= if near < 2.4 { 0.8 } else { 0.0 } + ((far - 95.0) / 90.0).max(0.0);
                    if let Some((other, way)) = last {
                        // Not from the same spot again, and best from the same side of the road.
                        score -= (1.0 - other.distance(eye) / 30.0).max(0.0) * 0.7;
                        score += if way == side { 0.12 } else { 0.0 };
                    }
                    // Nobody carries a camera up a tower.
                    score -= ((eye.y - self.ground(eye).max(node.pos.y as f32) - 9.0) / 20.0).max(0.0);
                    if seen > 0.85 && best.is_none_or(|b| score > b.2) {
                        best = Some((eye, side, score));
                    }
                }
            }
        }
        best
    }

    pub fn plan(&self) -> Plan {
        let film = self.film;
        let (found, facts) = moments(film, self.track);
        let end = film.finish.map_or(film.last() as f32, |f| f as f32);
        let mut dice = fastrand::Rng::with_seed(film.time as u64 ^ self.track.seed);
        let grid = LEAD as f32 + 0.62 * SECOND;
        let home = end - 1.7 * SECOND;

        // The moments first, the best ones choose their time.
        let mut order = found.clone();
        order.sort_by(|a, b| b.worth.total_cmp(&a.worth));
        let mut fixed: Vec<(Cut, Moment)> = Vec::new();
        let mut last = None;
        for m in order {
            let (before, after, style) = match m.kind {
                Kind::Jump => (0.75, 0.5, if m.worth > 2.0 || dice.bool() { Style::Crane } else { Style::Low }),
                Kind::Slide => (0.6, 0.35, if dice.f32() < 0.6 { Style::Close } else { Style::Low }),
                Kind::Loop => (0.2, 0.1, Style::Wide),
                Kind::Whale => (0.8, 0.5, Style::Wide),
                Kind::Wall => (0.4, 0.3, if dice.bool() { Style::Crane } else { Style::Wide }),
                Kind::Water => (0.6, 0.4, Style::Low),
                Kind::Crash => (0.8, 0.7, Style::Close),
            };
            let (from, to) = ((m.from - before * SECOND).max(grid), (m.to + after * SECOND).min(home));
            let free = fixed.iter().all(|(c, _)| to <= c.from || from >= c.to);
            if !free || to - from < 0.9 * SECOND || to - from > 6.0 * SECOND {
                continue;
            }
            let Some((eye, side, _)) = self.beside(from, to, style, last) else { continue };
            last = Some((eye, side));
            let mount = match style {
                Style::Crane => Mount::Crane { eye, rise: 5.5 },
                Style::Low => Mount::Low { eye },
                Style::Wide => {
                    let tall = match m.kind {
                        Kind::Loop | Kind::Whale => (34.0, 30.0),
                        _ => (20.0, 15.0),
                    };
                    Mount::Side { eye, tall }
                }
                _ => Mount::Side { eye, tall: (6.5, 4.6) },
            };
            fixed.push((Cut { from, to, mount }, m));
        }
        let mut slow: Vec<(f32, f32)> = fixed.iter().filter(|(_, m)| !matches!(m.kind, Kind::Loop | Kind::Wall)).take(3).map(|(_, m)| (m.peak, SECOND * if m.kind == Kind::Crash { 0.32 } else { 0.17 })).collect();
        fixed.sort_by(|a, b| a.0.from.total_cmp(&b.0.from));

        let mut cuts = vec![Cut { from: 0.0, to: grid, mount: Mount::Grid }];
        let rounds = [Mount::Heli, Mount::Wheel { side: 1.0, back: false }, Mount::Lead, Mount::Roof, Mount::Wheel { side: -1.0, back: true }];
        let mut turn = dice.usize(0..3);
        let mut beside = true;
        let mut fill = |cuts: &mut Vec<Cut>, from: f32, to: f32| {
            let long = to - from;
            if long < 1.3 * SECOND {
                cuts.last_mut().unwrap().to = to;
                return;
            }
            let count = (long / (3.3 * SECOND)).round().max(1.0);
            for i in 0..count as usize {
                let (a, b) = (from + long * i as f32 / count, from + long * (i + 1) as f32 / count);
                let mut mount = None;
                if beside {
                    let style = [Style::Tele, Style::Low, Style::Close][dice.usize(0..3)];
                    if let Some((eye, side, _)) = self.beside(a, b, style, last).or_else(|| self.beside(a, b, Style::Wide, last)) {
                        last = Some((eye, side));
                        let tall = [(8.0, 5.5), (5.0, 7.5), (6.0, 6.0)][dice.usize(0..3)];
                        mount = Some(if style == Style::Low { Mount::Low { eye } } else { Mount::Side { eye, tall } });
                    }
                }
                let mount = mount.unwrap_or_else(|| {
                    turn += 1;
                    let next = rounds[turn % rounds.len()];
                    // The car in front must not hang upside down, and nobody flies through a loop.
                    let steep = (0..9).any(|k| film.car((a + (b - a) * k as f32 / 8.0) as usize).up().y < 0.75);
                    if steep && matches!(next, Mount::Lead | Mount::Heli) { Mount::Roof } else { next }
                });
                beside = !matches!(mount, Mount::Side { .. } | Mount::Low { .. });
                cuts.push(Cut { from: a, to: b, mount });
            }
        };
        let mut at = grid;
        for (cut, _) in &fixed {
            fill(&mut cuts, at, cut.from);
            cuts.push(*cut);
            at = cut.to;
        }
        if film.finish.is_some() {
            fill(&mut cuts, at, home);
            let over = end + 0.8 * SECOND;
            let mount = self.beside(home, over, Style::Close, None).map_or(Mount::Lead, |(eye, ..)| Mount::Side { eye, tall: (7.0, 4.4) });
            cuts.push(Cut { from: home, to: over, mount });
            let cheered = (end + 3.1 * SECOND).min(film.last() as f32);
            cuts.push(Cut { from: over, to: cheered, mount: Mount::Driver });
            cuts.push(Cut { from: cheered, to: film.last() as f32, mount: Mount::Round });
            slow.push((end + 0.03 * SECOND, 0.20 * SECOND));
        } else {
            fill(&mut cuts, at, end);
        }
        Plan { cuts, facts, slow }
    }

    pub fn look(&self, cut: &Cut, at: f32) -> View {
        let film = self.film;
        let t = ((at - cut.from) / (cut.to - cut.from).max(1.0)).clamp(0.0, 1.0);
        let s = at / SECOND;
        let car = film.pos(at);
        let part = at.max(0.0).fract();
        let rot = film.car(at.max(0.0) as usize).rot.as_quat().slerp(film.car(at.max(0.0) as usize + 1).rot.as_quat(), part);
        let vel = film.vel(at);
        let speed = vel.length();
        // Nobody holds a camera quite still.
        let hand = |size: f32| {
            let wave = |a: f32, b: f32, c: f32| ((s * a).sin() + (s * b + 1.7).sin() * 0.6 + (s * c + 4.1).sin() * 0.35) * size;
            Quat::from_euler(EulerRot::YXZ, wave(1.3, 3.1, 7.7), wave(1.7, 2.6, 8.9), wave(0.9, 2.2, 5.1) * 0.5)
        };
        let aim = |eye: Vec3, to: Vec3, up: Vec3| Transform::from_translation(eye).looking_at(to, up).rotation;
        let above = |mut eye: Vec3, by: f32| {
            eye.y = eye.y.max(self.ground(eye).max(0.0) + by);
            eye
        };
        let tripod = |eye: Vec3, tall: f32, zoom: (f32, f32)| {
            // The hand is a little late, and leaves room in front of the car.
            let to = film.around(at - 4.0, 9.0);
            let gap = film.around(at, 34.0).distance(eye);
            let fov = (2.0 * (tall * 0.5 / gap.max(1.0)).atan()).to_degrees().clamp(zoom.0, zoom.1);
            let real = to.distance(eye) * (fov.to_radians() * 0.5).tan() * 2.0;
            let ahead = film.around(at + 30.0, 30.0) - film.around(at - 30.0, 30.0);
            let to = to + ahead.normalize_or_zero() * real * 0.16 * (speed / 30.0).min(1.0) + Vec3::Y * real * 0.05;
            let gust = (speed / 60.0) * 0.012 * (-gap / 7.0).exp();
            let rot = aim(eye, to, Vec3::Y) * hand(fov.to_radians() * 0.007 + gust);
            View { eye, rot, fov, focus: car.distance(eye), open: 1.0, rides: false }
        };
        let onboard = |eye: Vec3, to: Vec3, fov: f32| {
            let shiver = hand(0.0006) * Quat::from_rotation_x((s * 141.0).sin() * 0.0016 * (speed / 60.0).min(1.2));
            let eye_at = car + rot * eye;
            View { eye: eye_at, rot: aim(eye_at, car + rot * to, rot * Vec3::Y) * shiver, fov, focus: eye.distance(to), open: 0.35, rides: true }
        };
        match cut.mount {
            Mount::Grid => {
                let start = &self.track.start;
                let (p, fwd, right) = (start.pos.as_vec3(), start.fwd.as_vec3(), start.right().as_vec3());
                // From the side where the sun is.
                let side = if right.dot(self.sun) > 0.0 { 1.0 } else { -1.0 };
                let slide = smoothstep(0.0, 1.0, t);
                let eye = p + fwd * (8.4 - 1.6 * slide) + right * side * (4.3 - 1.0 * slide) + Vec3::Y * (0.95 - 0.35 * slide);
                let to = film.around(at - 10.0, 14.0) + Vec3::Y * 0.10;
                View { eye, rot: aim(eye, to, Vec3::Y) * hand(0.002), fov: 40.0 - 5.0 * slide, focus: car.distance(eye) - 1.4, open: 0.9, rides: false }
            }
            Mount::Side { eye, tall } => tripod(eye, tall.0 + (tall.1 - tall.0) * t * t * (3.0 - 2.0 * t), (5.0, 56.0)),
            Mount::Low { eye } => View { open: 0.5, ..tripod(eye, 7.0, (17.0, 60.0)) },
            Mount::Crane { eye, rise } => {
                let up = smoothstep(0.12, 0.85, t);
                tripod(eye + Vec3::Y * rise * up, 10.5 - 3.0 * up, (14.0, 58.0))
            }
            Mount::Heli => {
                let way = film.around(at + 130.0, 190.0) - film.around(at - 130.0, 190.0);
                let dir = way.with_y(0.0).normalize_or(rot * Vec3::NEG_Z);
                let side = dir.cross(Vec3::Y);
                let turn = (cut.from * 0.013).sin();
                let eye = film.around(at, 150.0) - dir * 19.0 + side * (7.0 * turn + 5.0 * (s * 0.35).sin()) + Vec3::Y * 17.0;
                let eye = above(eye, 9.0);
                let to = film.around(at + 12.0, 26.0) + dir * 3.0;
                View { eye, rot: aim(eye, to, Vec3::Y) * hand(0.0022), fov: 33.0, focus: car.distance(eye), open: 0.7, rides: false }
            }
            Mount::Lead => {
                let sway = (s * 0.55 + cut.from).sin();
                let from = film.ahead(at, 9.5 + sway * 0.8);
                let here = film.around(from, 44.0);
                let to = car + Vec3::Y * 0.35;
                let dir = (here - to).with_y(0.0).normalize_or(rot * Vec3::NEG_Z);
                let eye = here.max(Vec3::new(f32::MIN, car.y - 0.3, f32::MIN)) + dir.cross(Vec3::Y) * (2.3 * sway) + Vec3::Y * 0.95;
                let eye = if eye.distance(car) < 5.0 { to + dir * 6.5 + Vec3::Y * 0.7 } else { eye };
                View { eye: above(eye, 0.5), rot: aim(above(eye, 0.5), to, Vec3::Y) * hand(0.003), fov: 42.0, focus: car.distance(eye) - 1.5, open: 0.7, rides: true }
            }
            Mount::Wheel { side, back: false } => onboard(Vec3::new(side * 1.50, 0.10, 2.75), Vec3::new(side * 1.02, -0.16, -1.6), 58.0),
            Mount::Wheel { side, back: true } => onboard(Vec3::new(side * 1.62, 0.02, -2.75), Vec3::new(side * 0.80, -0.10, 0.6), 52.0),
            Mount::Roof => onboard(Vec3::new(0.0, 1.22, 2.0), Vec3::new(0.0, 0.42, -6.0), 62.0),
            Mount::Driver => onboard(Vec3::new(0.62 - 0.40 * t, 0.86, -2.35), Vec3::new(-0.24, 0.42, 0.28), 25.0),
            Mount::Round => {
                let a = -0.55 + (at - cut.from) / SECOND * 0.20;
                let out = rot * Vec3::new(a.sin(), 0.0, -a.cos()).with_y(0.0);
                let eye = above(car + out.with_y(0.0).normalize_or(Vec3::X) * 6.4 + Vec3::Y * 1.25, 0.6);
                View { eye, rot: aim(eye, car + Vec3::Y * 0.05, Vec3::Y) * hand(0.003), fov: 38.0, focus: car.distance(eye) - 1.2, open: 1.0, rides: false }
            }
        }
    }
}
