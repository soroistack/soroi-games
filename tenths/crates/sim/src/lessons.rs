//! The driving school: six short roads, each made to learn one thing. Patches of light on the road, the marks, show
//! where to drive and what to do there. They come from a run of the auto driver, so they can always be reached.

use glam::DVec3;
use serde::{Deserialize, Serialize};

use crate::Race;
use crate::bot::{self, Style};
use crate::ground::Land;
use crate::math::atan2;
use crate::run::Run;
use crate::track::{Block, Block::*, DISH, Node, Plan, START_HEIGHT, Track};
use crate::tracks::{HOP, hill, left, right};
use crate::weather::Weather;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Skill {
    Line,
    Brake,
    Slide,
    Jump,
    Wall,
    Wet,
}

pub struct Lesson {
    pub id: &'static str,
    pub name: &'static str,
    /// One short sentence.
    pub goal: &'static str,
    /// Three very short steps the teacher says.
    pub how: [&'static str; 3],
    pub skill: Skill,
}

pub const LESSONS: [Lesson; 6] = [
    Lesson {
        id: "school-line",
        name: "The fast line",
        goal: "Start wide, touch the inside, run wide again.",
        how: ["Go to the outside", "Cut to the inside", "Let the car run wide"],
        skill: Skill::Line,
    },
    Lesson {
        id: "school-brake",
        name: "Brake late",
        goal: "Stay on the gas until the light, then brake hard.",
        how: ["Full gas to the light", "Brake in the light", "Let go and turn"],
        skill: Skill::Brake,
    },
    Lesson {
        id: "school-slide",
        name: "Big slides",
        goal: "Slide the car around the big corners.",
        how: ["Steer into the corner", "Tap the brake, keep the gas", "Steer until you are around"],
        skill: Skill::Slide,
    },
    Lesson {
        id: "school-jump",
        name: "Clean jumps",
        goal: "Jump straight and land in the light.",
        how: ["Point the car straight", "Gas up the ramp", "Land in the light"],
        skill: Skill::Jump,
    },
    Lesson {
        id: "school-wall",
        name: "Ride the wall",
        goal: "Drive up the curved side and stay high.",
        how: ["Come in fast", "Steer up the side", "Stay up in the light"],
        skill: Skill::Wall,
    },
    Lesson {
        id: "school-wet",
        name: "Wet road",
        goal: "Go around the puddles and steer gently.",
        how: ["Slow down a bit sooner", "Drive around the puddles", "Turn gently"],
        skill: Skill::Wet,
    },
];

/// What the car has to do inside a mark.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Need {
    Pass,
    Brake,
    Slide,
    Land,
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
pub struct Mark {
    pub node: usize,
    /// Metres along the surface from the middle, right positive, for Node::at and Node::frame.
    pub side: f64,
    /// Half width in metres.
    pub wide: f64,
    /// Half length in nodes along the road.
    pub long: f64,
    pub need: Need,
}

#[derive(Clone, Serialize, Deserialize)]
pub struct Class {
    /// Settled, with its weather in place.
    pub track: Track,
    pub teacher: Run,
    pub marks: Vec<Mark>,
    /// Milliseconds for the third star.
    pub star_time: u32,
}

/// Three clean corners, each tighter than the one before.
const LINE: &[Block] = &[
    Wide(3.0),
    Straight(80.0),
    right(60.0, 85.0),
    Straight(100.0),
    left(90.0, 55.0),
    Straight(45.0),
    Checkpoint,
    Straight(45.0),
    right(120.0, 36.0),
    Straight(80.0),
];

/// Long straights into tight corners.
const BRAKE: &[Block] = &[
    Wide(2.0),
    Straight(115.0),
    right(150.0, 22.0),
    Straight(140.0),
    left(160.0, 22.0),
    Straight(20.0),
    Checkpoint,
    Boost,
    Straight(120.0),
    right(150.0, 22.0),
    Straight(60.0),
];

/// Wide hairpins between the towers.
const SLIDE: &[Block] = &[
    Wide(4.0),
    Straight(90.0),
    right(170.0, 28.0),
    Straight(110.0),
    left(180.0, 30.0),
    Straight(35.0),
    Checkpoint,
    Straight(60.0),
    right(170.0, 26.0),
    Straight(70.0),
];

/// A small hop, a real one and a big one.
const JUMP: &[Block] = &[
    Wide(3.0),
    Straight(30.0),
    Boost,
    Jump { ramp: 20.0, lift: 1.4, gap: 14.0, land: 50.0, fall: 1.5, level: -1.0 },
    Straight(70.0),
    HOP,
    Straight(50.0),
    hill(80.0, 10.0),
    right(40.0, 90.0),
    Checkpoint,
    Straight(30.0),
    Boost,
    Jump { ramp: 30.0, lift: 5.0, gap: 46.0, land: 70.0, fall: 6.0, level: -9.0 },
    Straight(70.0),
];

/// Three bowls, each higher than the one before.
const WALL: &[Block] = &[
    Wide(2.0),
    Straight(80.0),
    dish(-110.0, 60.0, 62.0, 0.0),
    Straight(50.0),
    Checkpoint,
    dish(150.0, 54.0, 76.0, 4.0),
    Straight(30.0),
    Boost,
    Straight(50.0),
    dish(-140.0, 50.0, 84.0, 0.0),
    Straight(60.0),
];

/// Sweeping corners in the rain.
const WET: &[Block] = &[
    Wide(3.0),
    Straight(70.0),
    right(70.0, 80.0),
    Straight(30.0),
    left(90.0, 70.0),
    Straight(40.0),
    Checkpoint,
    right(100.0, 60.0),
    Straight(50.0),
    left(80.0, 55.0),
    Straight(60.0),
];

const fn dish(turn: f64, radius: f64, high: f64, climb: f64) -> Block {
    Dish { turn, radius, high, climb }
}

pub fn build(i: usize) -> Class {
    let Lesson { id, name, skill, .. } = LESSONS[i];
    // The land, the seed, the height of the start, the road, how the teacher drives and how much slower the star is.
    let (land, seed, high, blocks, (nerve, cut, slide), share) = match skill {
        Skill::Line => (Land::Coast, 21, START_HEIGHT, LINE, (48.0, 0.9, 0.0), 1.10),
        Skill::Brake => (Land::Canyon, 22, START_HEIGHT, BRAKE, (48.0, 0.8, 0.0), 1.10),
        Skill::Slide => (Land::City, 23, START_HEIGHT, SLIDE, (50.0, 0.6, 1.3), 1.12),
        Skill::Jump => (Land::Alps, 24, 14.0, JUMP, (50.0, 0.6, 0.0), 1.10),
        Skill::Wall => (Land::Lagoon, 25, 9.0, WALL, (54.0, 0.9, 0.0), 1.12),
        Skill::Wet => (Land::Autumn, 26, START_HEIGHT, WET, (50.0, 0.6, 0.0), 1.10),
    };
    let mut track = Track::build(Plan { id, name, seed, land, rails: false, high, blocks, laps: 0 });
    track.settle();
    if skill == Skill::Wet {
        track.set_weather(Some(Weather::Rain));
    }
    let (teacher, _) = std::iter::once((nerve, cut, slide))
        .chain(bot::STYLES)
        .find_map(|(nerve, cut, slide)| bot::attempt(&track, Style { nerve, cut, slide }))
        .expect("the teacher finishes every lesson");
    let marks = marks(&track, skill, blocks, &teacher);
    let star_time = (teacher.time as f64 * share) as u32;
    Class { track, teacher, marks, star_time }
}

/// The car at one step of the teacher's run.
struct Seen {
    node: usize,
    side: f64,
    pos: DVec3,
    drift: f64,
    brake: bool,
    landed: bool,
}

fn watch(track: &Track, run: &Run) -> Vec<Seen> {
    let mut race = Race::new(track);
    let (mut node, mut air) = (track.start.node, 0.0);
    run.inputs
        .iter()
        .map(|&input| {
            race.step(input, track);
            let car = &race.car;
            node = track.node_near(car.pos, node);
            let landed = touches_down(air, car.air_time);
            air = car.air_time;
            Seen { node, side: side(&track.nodes[node], car.pos), pos: car.pos, drift: car.drift, brake: input.brake && car.grounded() > 0, landed }
        })
        .collect()
}

/// The drift from which on it counts as a slide.
const SLIDES: f64 = 0.35;

fn touches_down(before: f64, now: f64) -> bool {
    before > 0.25 && now == 0.0
}

/// Metres along the surface from the middle to the place under a car, also up on a curl: Node::at the other way round.
fn side(n: &Node, p: DVec3) -> f64 {
    let d = p - n.pos;
    let across = d.dot(n.right());
    let dish = n.dish[(across > 0.0) as usize];
    let over = across.abs() - n.half;
    if dish == 0.0 || over <= 0.0 {
        return across;
    }
    let down = DISH - d.dot(n.up);
    let angle = atan2(over, down);
    let along = if angle <= dish {
        angle * DISH
    } else {
        // Above the curl the surface goes on straight.
        let (s, c) = (crate::math::sin(dish), crate::math::cos(dish));
        dish * DISH + over * c - down * s
    };
    across.signum() * (n.half + along)
}

fn marks(track: &Track, skill: Skill, blocks: &[Block], teacher: &Run) -> Vec<Mark> {
    let seen = watch(track, teacher);
    let nodes = &track.nodes;
    let between = |from: usize, to: usize| seen.iter().filter(move |s| (from..=to).contains(&s.node));
    // Where the teacher came furthest to one side.
    let furthest = |from: usize, to: usize, way: f64| between(from, to).max_by(|a, b| (a.side * way).total_cmp(&(b.side * way)));
    let pass = |s: &Seen, wide: f64, long: f64| Mark { node: s.node, side: s.side, wide, long, need: Need::Pass };
    let mut marks = Vec::new();

    if skill == Skill::Jump {
        for lip in (0..nodes.len()).filter(|&i| nodes[i].fly.is_some()) {
            marks.extend(between(lip - 8, lip).next().map(|s| pass(s, 4.0, 7.0)));
            marks.extend(seen.iter().find(|s| s.landed && s.node > lip).map(|s| Mark { need: Need::Land, ..pass(s, 4.5, 15.0) }));
        }
        return marks;
    }

    // The first and last node of each corner, and which way it goes.
    let corners = blocks.iter().enumerate().filter_map(|(i, block)| {
        let (Curve { turn, .. } | Dish { turn, .. }) = block else { return None };
        let own = |n: &Node| n.block == i + 1;
        Some((nodes.iter().position(own)?, nodes.iter().rposition(own)?, turn.signum()))
    });
    for (from, to, way) in corners {
        let middle = (from + to) / 2;
        match skill {
            Skill::Line => {
                marks.extend(furthest(from - 35, from + 8, -way).map(|s| pass(s, 2.2, 5.0)));
                marks.extend(furthest(from + 9, to - 9, way).map(|s| pass(s, 2.2, 5.0)));
                marks.extend(furthest(to - 8, to + 35, -way).map(|s| pass(s, 2.2, 5.0)));
            }
            Skill::Brake => {
                // The light begins a little before the place where the teacher brakes.
                marks.extend(between(from - 90, middle).find(|s| s.brake).map(|s| {
                    let node = s.node + 8;
                    Mark { node, side: 0.0, wide: nodes[node].half - 0.5, long: 14.0, need: Need::Brake }
                }));
                marks.extend(furthest(from, to, way).map(|s| pass(s, 2.6, 5.0)));
            }
            Skill::Slide => {
                let sliding: Vec<&Seen> = between(from, to).filter(|s| s.drift > SLIDES + 0.1).collect();
                for part in [1, 3] {
                    marks.extend(sliding.get(sliding.len() * part / 4).map(|s| Mark { need: Need::Slide, ..pass(s, 6.0, 9.0) }));
                }
            }
            Skill::Wall => {
                for part in [38, 64] {
                    marks.extend(between(from + (to - from) * part / 100, to).next().map(|s| pass(s, 2.5, 7.0)));
                }
            }
            Skill::Wet => {
                for (from, to) in [(from + 5, middle - 8), (middle + 8, to - 5)] {
                    let dry = |s: &&Seen| beside_water(track, s);
                    marks.extend(between(from, to).step_by(20).max_by(|a, b| dry(a).total_cmp(&dry(b))).map(|s| pass(s, 2.4, 5.0)));
                }
            }
            Skill::Jump => {}
        }
    }
    marks
}

/// High where there is a puddle on the road that the teacher drives around.
fn beside_water(track: &Track, s: &Seen) -> f64 {
    let Some(chart) = &track.chart else { return 0.0 };
    let n = &track.nodes[s.node];
    let skies = track.skies(0.0);
    let deep = |p: DVec3| skies.hold(chart.look(s.node, n, p), 40.0).3;
    let most = (-4..=4).map(|k| deep(n.at(k as f64 * 2.5, 0.0))).fold(0.0, f64::max);
    most - 2.0 * deep(s.pos)
}

/// Follows a run and says which marks it got.
#[derive(Clone, Debug)]
pub struct Judge {
    pub marks: Vec<Mark>,
    /// None is still ahead, Some(true) got it, Some(false) missed it.
    pub hits: Vec<Option<bool>>,
    at: usize,
    air: f64,
}

impl Judge {
    pub fn new(class: &Class) -> Judge {
        Judge { marks: class.marks.clone(), hits: vec![None; class.marks.len()], at: class.track.start.node, air: 0.0 }
    }

    /// Goes after every Race::step.
    pub fn step(&mut self, race: &Race, track: &Track) {
        let car = &race.car;
        self.at = track.node_near(car.pos, self.at);
        let at = self.at as f64;
        if race.events.contains(&crate::Event::Respawn) {
            // What lies ahead again can be tried again.
            for (mark, hit) in self.marks.iter().zip(&mut self.hits) {
                if *hit == Some(false) && mark.node as f64 > at {
                    *hit = None;
                }
            }
        }
        let landed = touches_down(self.air, car.air_time);
        self.air = car.air_time;
        let side = side(&track.nodes[self.at], car.pos);
        let brakes = car.grounded() > 0 && race.inputs.last().is_some_and(|i| i.brake);
        for (mark, hit) in self.marks.iter().zip(&mut self.hits).filter(|(_, hit)| hit.is_none()) {
            let far = at - mark.node as f64;
            let done = match mark.need {
                Need::Pass => true,
                Need::Brake => brakes,
                Need::Slide => car.drift > SLIDES,
                Need::Land => landed,
            };
            if done && far.abs() <= mark.long && (side - mark.side).abs() <= mark.wide {
                *hit = Some(true);
            } else if far > mark.long || race.finished.is_some() {
                *hit = Some(false);
            }
        }
    }

    pub fn got(&self) -> usize {
        self.hits.iter().filter(|h| **h == Some(true)).count()
    }

    /// Finished with half the marks, with all but one, and that under the star time.
    pub fn stars(&self, time: Option<u32>, star_time: u32) -> [bool; 3] {
        let Some(time) = time else { return [false; 3] };
        let (got, all) = (self.got(), self.marks.len());
        let clean = got + 1 >= all;
        [got * 2 >= all, clean, clean && time <= star_time]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_teacher_gets_every_star() {
        for (i, lesson) in LESSONS.iter().enumerate() {
            let class = build(i);
            let id = lesson.id;
            assert_eq!(class.track.clash(), None, "{id}");
            assert!((12_000..32_000).contains(&class.teacher.time), "{id} takes {}", class.teacher.time);
            assert!((5..=9).contains(&class.marks.len()), "{id} has {} marks", class.marks.len());
            let mut race = Race::new(&class.track);
            let mut judge = Judge::new(&class);
            for &input in &class.teacher.inputs {
                race.step(input, &class.track);
                judge.step(&race, &class.track);
            }
            assert_eq!(judge.got(), class.marks.len(), "{id}: {:?} {:?}", judge.hits, class.marks);
            assert_eq!(judge.stars(race.finished, class.star_time), [true; 3], "{id}");
        }
    }
}
