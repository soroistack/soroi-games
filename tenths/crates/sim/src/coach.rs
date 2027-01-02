//! The coach: finds where a drive lost time against the teacher, why, and says it in one sentence.

use glam::DVec3;
use serde::{Deserialize, Serialize};

use crate::car::{DT, HZ};
use crate::lessons::{Judge, Need, Skill};
use crate::math::atan2;
use crate::track::{DISH, Node, Track};
use crate::{Event, Input, Race, millis};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fault {
    None,
    BrakedEarly,
    BrakedLate,
    /// Turned in from the inside, not from outside.
    WideEntry,
    MissedApex,
    GasLate,
    LiftedOff,
    SlidTooLong,
    NoSlide,
    HitWall,
    OffRoad,
    CrookedLanding,
    SlowTakeoff,
    /// On the wall.
    TooLow,
    Puddle,
    Respawned,
    Slow,
}

#[derive(Clone, Debug)]
pub struct Advice {
    /// One sentence.
    pub words: String,
    pub fault: Fault,
    /// The nodes of the road to draw the better line on.
    pub from: usize,
    pub to: usize,
    /// Milliseconds lost there.
    pub lost: u32,
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
pub struct Step {
    pub pos: DVec3,
    pub speed: f64,
    pub gas: bool,
    pub brake: bool,
    pub drift: f64,
    /// Metres along the surface from the middle, right positive.
    pub side: f64,
    /// Angle between the nose and the way it goes.
    pub slip: f64,
    pub air: bool,
    /// How hard it hit something from the side.
    pub hit: f64,
    pub soft: f64,
    pub pool: f64,
    pub respawn: bool,
}

#[derive(Serialize, Deserialize)]
pub struct Drive {
    pub steps: Vec<Step>,
    /// For each node of the road the first step that got that far. Shorter than the road when it never got there.
    pub when: Vec<usize>,
}

impl Drive {
    fn at(&self, node: usize) -> &Step {
        &self.steps[self.when[node]]
    }

    /// The steps between two nodes.
    fn part(&self, from: usize, to: usize) -> &[Step] {
        &self.steps[self.when[from]..=self.when[to]]
    }
}

/// Drives the inputs again and keeps what the coach looks at.
pub fn replay(track: &Track, inputs: &[Input]) -> Drive {
    let mut race = Race::new(track);
    let mut drive = Drive { steps: Vec::with_capacity(inputs.len()), when: Vec::with_capacity(track.nodes.len()) };
    let mut at = track.start.node;
    for &input in inputs {
        race.step(input, track);
        let car = &race.car;
        let respawn = race.events.contains(&Event::Respawn);
        if respawn {
            at = car.node;
        }
        let far = |i: usize| track.nodes[i].pos.distance_squared(car.pos);
        at = (at.saturating_sub(12)..(at + 30).min(track.nodes.len())).min_by(|&a, &b| far(a).total_cmp(&far(b))).unwrap_or(at);
        let node = &track.nodes[at];
        while drive.when.len() <= at {
            drive.when.push(drive.steps.len());
        }
        drive.steps.push(Step {
            pos: car.pos,
            speed: car.vel.length(),
            gas: input.gas,
            brake: input.brake,
            drift: car.drift,
            side: side_of(node, car.pos),
            slip: car.slip(),
            air: car.grounded() == 0,
            hit: if car.hit_n.dot(node.up).abs() < 0.5 { car.hit } else { 0.0 },
            soft: car.soft(),
            pool: car.wheels.iter().map(|w| w.pool).sum::<f64>() / 4.0,
            respawn,
        });
    }
    drive
}

fn side_of(node: &Node, pos: DVec3) -> f64 {
    let d = pos - node.pos;
    let off = d.dot(node.right());
    let out = off.abs() - node.half;
    if out <= 0.0 || node.dish[(off > 0.0) as usize] == 0.0 {
        return off;
    }
    off.signum() * (node.half + DISH * atan2(out, DISH - d.dot(node.up)))
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
    Corner,
    Wall,
    Jump,
    Straight,
}

/// A piece of the road that has a name.
struct Place {
    kind: Kind,
    from: usize,
    to: usize,
    /// 1 for a bend to the right, -1 to the left.
    bend: f64,
    /// Where its time is counted: the way in and the way out belong to it.
    lo: usize,
    hi: usize,
    /// "the second corner"
    name: String,
}

impl Place {
    /// "in the second corner"
    fn at(&self) -> String {
        let word = match self.kind {
            Kind::Corner => "in",
            Kind::Jump => "at",
            Kind::Wall | Kind::Straight => "on",
        };
        format!("{word} {}", self.name)
    }
}

const ORDER: [&str; 10] = ["first", "second", "third", "fourth", "fifth", "sixth", "seventh", "eighth", "ninth", "tenth"];
/// Nodes before and after a place that count to it.
const WAY_IN: usize = 50;
const WAY_OUT: usize = 70;

/// Splits the road from the start to the finish into corners, walls, jumps and the straights between them.
fn places(track: &Track) -> Vec<Place> {
    let nodes = &track.nodes;
    let (start, finish) = (track.start.node, track.gates[track.gates.len() - 1].node);
    let reach = 4;
    let level = |v: DVec3| DVec3::new(v.x, 0.0, v.z);
    // Radians to the right per node.
    let turn = |i: usize| {
        let (a, b) = (nodes[i - reach].fwd, nodes[(i + reach).min(nodes.len() - 1)].fwd);
        if nodes[i].up.y < -0.05 || a.y.abs() > 0.7 || b.y.abs() > 0.7 {
            return 0.0;
        }
        level(b).dot(level(a).cross(DVec3::Y)) / (2 * reach) as f64
    };
    let mut found: Vec<Place> = Vec::new();
    let mut push = |kind, from, to, bend| found.push(Place { kind, from, to, bend, lo: from, hi: to, name: String::new() });
    // The bend that is being read: first and last node, side, and how far it has turned.
    let mut open: Option<(usize, usize, f64, f64)> = None;
    let mut gap: Option<usize> = None;
    for i in start.max(reach)..=finish {
        match (nodes[i].road, gap) {
            (false, None) => gap = Some(i),
            (true, Some(from)) => {
                push(Kind::Jump, from, i, 0.0);
                gap = None;
            }
            _ => {}
        }
        let t = turn(i);
        let bends = t.abs() > 1.0 / 95.0;
        if let Some((from, to, side, sum)) = open {
            if bends && t.signum() == side {
                open = Some((from, i, side, sum + t.abs()));
                continue;
            }
            if !bends && i < to + 12 && i < finish {
                continue;
            }
            if sum > 0.3 {
                let tips = nodes[from..=to].iter().any(|n| n.up.y < 0.6 || n.dish[0].max(n.dish[1]) > 0.3);
                push(if tips { Kind::Wall } else { Kind::Corner }, from, to, side);
            }
            open = None;
        }
        if bends {
            open = Some((i, i, t.signum(), t.abs()));
        }
    }
    found.sort_by_key(|p| p.from);
    for i in 0..found.len() {
        let before = if i > 0 { found[i - 1].to } else { start };
        let after = found.get(i + 1).map_or(finish, |p| p.from.saturating_sub(10));
        let p = &mut found[i];
        p.lo = p.from.saturating_sub(WAY_IN).max(before).min(p.from);
        p.hi = (p.to + WAY_OUT).min(after).max(p.to);
    }
    let mut straights = Vec::new();
    let mut end = start;
    for (from, to) in found.iter().map(|p| (p.lo, p.hi)).chain([(finish, finish)]) {
        if from > end + 40 {
            straights.push(Place { kind: Kind::Straight, from: end, to: from, bend: 0.0, lo: end, hi: from, name: String::new() });
        }
        end = end.max(to);
    }
    found.extend(straights);
    found.sort_by_key(|p| p.from);
    for (kind, noun) in [(Kind::Corner, "corner"), (Kind::Wall, "wall"), (Kind::Jump, "jump"), (Kind::Straight, "straight")] {
        let count = found.iter().filter(|p| p.kind == kind).count();
        for (k, p) in found.iter_mut().filter(|p| p.kind == kind).enumerate() {
            p.name = match k {
                _ if count == 1 => format!("the {noun}"),
                _ if k + 1 == count => format!("the last {noun}"),
                _ => format!("the {} {noun}", ORDER[k.min(9)]),
            };
        }
    }
    found
}

/// What may have gone wrong at a place: how sure and big it is, the number for the sentence, and the node.
struct Cause {
    fault: Fault,
    weight: f64,
    number: f64,
    node: usize,
}

fn suits(skill: Skill, fault: Fault) -> bool {
    match skill {
        Skill::Line => matches!(fault, Fault::WideEntry | Fault::MissedApex | Fault::GasLate),
        Skill::Brake => matches!(fault, Fault::BrakedEarly | Fault::BrakedLate | Fault::GasLate),
        Skill::Slide => matches!(fault, Fault::NoSlide | Fault::SlidTooLong),
        Skill::Jump => matches!(fault, Fault::CrookedLanding | Fault::SlowTakeoff),
        Skill::Wall => matches!(fault, Fault::TooLow | Fault::LiftedOff),
        Skill::Wet => matches!(fault, Fault::Puddle | Fault::BrakedLate),
    }
}

/// The most likely reason for the time lost between the nodes lo and hi of a place.
fn why(skill: Skill, place: &Place, (lo, hi): (usize, usize), mine: &Drive, teacher: &Drive) -> Cause {
    let (me, him) = (mine.part(lo, hi), teacher.part(lo, hi));
    let seconds = |part: &[Step], is: fn(&Step) -> bool| part.iter().filter(|s| is(s)).count() as f64 * DT;
    let more = |is: fn(&Step) -> bool| seconds(me, is) - seconds(him, is);
    let first = |drive: &Drive, is: fn(&Step) -> bool| (lo..hi).find(|&n| drive.steps[drive.when[n]..=drive.when[n + 1]].iter().any(is));
    let last = |drive: &Drive, is: fn(&Step) -> bool| (lo..hi).rev().find(|&n| drive.steps[drive.when[n]..=drive.when[n + 1]].iter().any(is));
    let (from, to) = (place.from.clamp(lo, hi), place.to.clamp(lo, hi));
    let middle = (from + to) / 2;
    let slowest = |part: &[Step]| part.iter().map(|s| s.speed).fold(f64::INFINITY, f64::min);
    let slower = slowest(him) - slowest(me);

    let mut causes = vec![Cause { fault: Fault::Slow, weight: 0.4, number: (slower * 3.6).max(1.0), node: middle }];
    let mut add = |fault, weight: f64, number: f64, node| causes.push(Cause { fault, weight, number, node });

    if let Some(n) = first(mine, |s| s.respawn) {
        add(Fault::Respawned, 100.0, 0.0, n);
    }
    let hardest = |part: &[Step]| part.iter().map(|s| s.hit).fold(0.0, f64::max);
    let struck = hardest(me) > 1.5 && hardest(me) > hardest(him) + 1.0;
    if struck {
        add(Fault::HitWall, 2.0 + hardest(me) / 5.0, 0.0, first(mine, |s| s.hit > 1.5).unwrap_or(middle));
    }
    let off = more(|s| s.soft > 0.25);
    if off > 0.12 {
        add(Fault::OffRoad, 2.0 + off * 4.0, 0.0, first(mine, |s| s.soft > 0.25).unwrap_or(middle));
    }
    let pool = more(|s| s.pool > 0.35);
    if pool > 0.12 {
        add(Fault::Puddle, 1.0 + pool * 4.0, 0.0, first(mine, |s| s.pool > 0.35).unwrap_or(middle));
    }

    let is_bend = matches!(place.kind, Kind::Corner | Kind::Wall);
    // A slide holds the brake with the gas, which is not braking for the corner.
    let brakes = |s: &Step| s.brake && !s.gas;
    let (my_brake, his_brake) = (first(mine, brakes), first(teacher, brakes));
    if is_bend {
        match (my_brake, his_brake) {
            (Some(m), Some(h)) if h > m + 6 => add(Fault::BrakedEarly, 1.0 + (h - m) as f64 / 12.0, (h - m) as f64, m),
            (m, Some(h)) if m.is_none_or(|m| m > h + 6) && (struck || off > 0.12 || slower > 2.0) => {
                add(Fault::BrakedLate, 2.4 + if struck || off > 0.12 { 1.5 } else { 0.0 }, from.saturating_sub(h).max(5) as f64, h);
            }
            _ => {}
        }
    }

    // Metres rolled without the gas.
    let coast = |part: &[Step]| part.iter().filter(|s| !s.gas).map(|s| s.speed * DT).sum::<f64>();
    let (my_coast, his_coast) = (coast(me), coast(him));
    if his_coast < 5.0 && my_coast > 8.0 {
        add(Fault::LiftedOff, 1.4 + my_coast / 40.0, my_coast, first(mine, |s| !s.gas).unwrap_or(middle));
    } else if is_bend && let (Some(m), Some(h)) = (last(mine, |s| !s.gas), last(teacher, |s| !s.gas))
        && m > h + 7
        && m > from
    {
        add(Fault::GasLate, 1.0 + (m - h) as f64 / 14.0, (m - h) as f64, h.max(from));
    }

    let slide = |s: &Step| s.drift > 0.35;
    let (my_slide, his_slide) = (seconds(me, slide), seconds(him, slide));
    if my_slide > his_slide + 0.4 {
        add(Fault::SlidTooLong, 1.0 + (my_slide - his_slide), my_slide - his_slide, last(mine, slide).unwrap_or(middle));
    }
    if is_bend && his_slide > 0.3 && my_slide < his_slide * 0.35 {
        add(Fault::NoSlide, 1.8, 0.0, first(teacher, slide).unwrap_or(from));
    }

    // Metres towards the inside of the bend.
    let inside = |drive: &Drive, n: usize| drive.at(n).side * place.bend;
    match place.kind {
        Kind::Corner => {
            let start = inside(mine, from) - inside(teacher, from);
            if start > 2.5 {
                add(Fault::WideEntry, 0.8 + start / 4.0, start, from);
            }
            let deepest = |drive: &Drive| (from..=to).map(|n| inside(drive, n)).fold(f64::NEG_INFINITY, f64::max);
            let missed = deepest(teacher) - deepest(mine);
            if missed > 2.0 {
                add(Fault::MissedApex, 0.8 + missed / 3.5, missed, middle);
            }
        }
        Kind::Wall => {
            let highest = |drive: &Drive| (from..=to).map(|n| -inside(drive, n)).fold(f64::NEG_INFINITY, f64::max);
            let low = highest(teacher) - highest(mine);
            if low > 1.5 {
                add(Fault::TooLow, 1.0 + low / 3.0, low, middle);
            }
        }
        Kind::Jump => {
            let behind = teacher.at(from).speed - mine.at(from).speed;
            if behind > 1.2 {
                add(Fault::SlowTakeoff, 1.0 + behind / 3.0, behind * 3.6, from.saturating_sub(20).max(lo));
            }
            let lands = |drive: &Drive| {
                let flight = &drive.steps[drive.when[from]..];
                let up = flight.iter().position(|s| s.air)?;
                flight[up..].iter().find(|s| !s.air).map(|s| s.slip.abs().to_degrees())
            };
            if let Some(crooked) = lands(mine).filter(|c| *c > 8.0 && *c > lands(teacher).unwrap_or(0.0) + 4.0) {
                add(Fault::CrookedLanding, 1.2 + crooked / 12.0, crooked, to);
            }
        }
        Kind::Straight => {}
    }

    for cause in &mut causes {
        if suits(skill, cause.fault) {
            cause.weight *= 1.5;
        }
    }
    causes.into_iter().max_by(|a, b| a.weight.total_cmp(&b.weight)).unwrap()
}

/// Compares a drive with the teacher's and says the one thing that helps most.
pub fn advise(track: &Track, skill: Skill, mine: &Drive, teacher: &Drive, judge: &Judge) -> Advice {
    let finish = track.gates[track.gates.len() - 1].node;
    let places = places(track);
    let clip = |node: usize| node.min(track.nodes.len() - 1);
    let around = |node: usize| (node.saturating_sub(40), clip(node + 50));
    let end = mine.when.len().min(teacher.when.len()).min(finish + 1).saturating_sub(1);
    if end <= track.start.node + 8 || places.is_empty() {
        let (from, to) = around(track.start.node + 40);
        return Advice { words: "Hold the gas and follow the teacher car, it shows you the way.".into(), fault: Fault::Slow, from, to, lost: 0 };
    }
    let near = |node: usize| places.iter().min_by_key(|p| p.from.saturating_sub(node).max(node.saturating_sub(p.to))).unwrap();
    // Steps behind the teacher at a node.
    let gap = |node: usize| mine.when[node] as i64 - teacher.when[node] as i64;
    let ms = |steps: i64| millis(steps.max(0) as f64);

    if mine.when.len() + 2 < finish {
        let place = near(end);
        let (from, to) = around(end);
        let (at, name) = (place.at(), &place.name);
        let words = match end % 3 {
            0 => format!("You got as far as {name}, go in slower there and follow the teacher car."),
            1 => format!("Take it easy {at}, lift off the gas before it and you will reach the finish."),
            _ => format!("The run ended {at}, so watch what the teacher does there and copy it."),
        };
        return Advice { words, fault: Fault::Respawned, from, to, lost: ms(gap(end) - gap(track.start.node)) };
    }

    let lost = |p: &Place| gap(p.hi.min(end)) - gap(p.lo.min(end));
    let place = places.iter().max_by_key(|p| lost(p)).unwrap();
    let (left, behind) = (ms(lost(place)), gap(end));
    if behind <= HZ as i64 / 10 || left < 60 {
        if let Some((mark, _)) = judge.marks.iter().zip(&judge.hits).find(|(_, hit)| **hit == Some(false)) {
            let at = near(mark.node).at();
            let (words, fault) = match mark.need {
                Need::Pass => (format!("That was quick, now drive through the light {at} as well."), Fault::MissedApex),
                Need::Brake => (format!("That was quick, now press the brake on the light {at} as well."), Fault::BrakedLate),
                Need::Slide => (format!("That was quick, now let the car slide through the light {at} as well."), Fault::NoSlide),
                Need::Land => (format!("That was quick, now land on the light {at} as well."), Fault::CrookedLanding),
            };
            let (from, to) = around(mark.node);
            return Advice { words, fault, from, to, lost: left };
        }
        let (at, t) = (place.at(), time(left));
        let words = match (left, end + left as usize) {
            (0..50, _) => format!("Lovely, you were as quick as the teacher everywhere, even {at}."),
            (_, n) if n % 2 == 0 => format!("Great run, you keep up with the teacher, and {at} there are still {t} to find."),
            _ => format!("You drive like the teacher now, only {at} you can still win {t}."),
        };
        let (from, to) = around((place.from + place.to) / 2);
        return Advice { words, fault: Fault::None, from, to, lost: left };
    }

    let cause = why(skill, place, (place.lo.min(end - 1), place.hi.min(end)), mine, teacher);
    let pick = left as usize + place.from * 7 + cause.number as usize;
    let (from, to) = around(cause.node);
    Advice { words: say(&cause, place, &time(left), pick), fault: cause.fault, from, to, lost: left }
}

fn time(ms: u32) -> String {
    format!("{:.1} seconds", (ms as f64 / 1000.0).max(0.1))
}

fn say(cause: &Cause, place: &Place, t: &str, pick: usize) -> String {
    let (at, name) = (place.at(), &place.name);
    let start = format!("{}{}", at[..1].to_uppercase(), &at[1..]);
    let n = cause.number.round().max(1.0);
    let ways = match cause.fault {
        Fault::BrakedEarly => [
            format!("{start} you braked {n} metres early, wait a little longer and you save {t}."),
            format!("Brake {n} metres later {at}, the car stops better than you think, and you win {t}."),
            format!("You braked too soon {at}, hold the gas for {n} more metres and gain {t}."),
        ],
        Fault::BrakedLate => [
            format!("You came in too fast {at}, start to brake {n} metres before it and you save {t}."),
            format!("{start} you braked too late, press it {n} metres before the bend and gain {t}."),
            format!("Brake a bit sooner for {name}, about {n} metres before it, and you win {t}."),
        ],
        Fault::WideEntry => [
            format!("Come into {name} from further outside, about {n} metres, and you save {t}."),
            format!("You turned into {name} from the inside, start {n} metres wider and gain {t}."),
            format!("{start} start wide and then cut in, {n} metres more room is worth {t}."),
        ],
        Fault::MissedApex => [
            format!("Get {n} metres closer to the inside {at} and you save {t}."),
            format!("{start} you left {n} metres free on the inside, cut closer and gain {t}."),
            format!("Aim for the inside edge {at}, {n} metres closer is worth {t}."),
        ],
        Fault::GasLate => [
            format!("{start} press the gas {n} metres sooner on the way out and you save {t}."),
            format!("You waited too long with the gas {at}, press it {n} metres earlier and gain {t}."),
            format!("Go back on the gas {n} metres sooner {at} and let the car run out wide, that is {t}."),
        ],
        Fault::LiftedOff => [
            format!("Keep the gas down {at}, you let go for {n} metres and that cost {t}."),
            format!("You can stay on the gas {at}, the {n} metres without it cost {t}."),
            format!("{start} you rolled {n} metres without gas, trust the car, hold it down and save {t}."),
        ],
        Fault::SlidTooLong => {
            let n = time((cause.number * 1000.0) as u32);
            [
                format!("You slid {n} too long {at}, straighten the wheel sooner and save {t}."),
                format!("{start} a shorter slide is faster, end it {n} sooner and gain {t}."),
                format!("Catch the slide {at} a bit earlier, {n} less sideways is worth {t}."),
            ]
        }
        Fault::NoSlide => [
            format!("{start} tap the brake while you steer so the tail slides out, that is worth {t}."),
            format!("Let the car slide {at}, steer in and hold the brake for a moment, and you save {t}."),
            format!("You took {name} without a slide, steer and tap the brake to gain {t}."),
        ],
        Fault::HitWall => [
            format!("You touched the side {at}, leave a car width of room and you save {t}."),
            format!("The bump {at} cost {t}, slow down a little earlier and turn in softly."),
            format!("{start} you hit the side, look further ahead and steer sooner to gain {t}."),
        ],
        Fault::OffRoad => [
            format!("You left the road {at}, go in a little slower and you save {t}."),
            format!("The soft ground {at} cost {t}, so keep all four wheels on the road."),
            format!("Stay on the road {at}, a bit less speed on the way in gains {t}."),
        ],
        Fault::CrookedLanding => [
            format!("You landed {n} degrees crooked {at}, keep the wheel straight in the air and save {t}."),
            format!("Point the nose straight before you land {at}, it was {n} degrees off and cost {t}."),
            format!("{start} stop steering before you take off, the crooked landing cost {t}."),
        ],
        Fault::SlowTakeoff => [
            format!("Take off {n} km/h faster {at}, keep the gas on up the ramp and save {t}."),
            format!("You were {n} km/h too slow {at}, hold the gas on the ramp and gain {t}."),
            format!("{start} stay on the gas until the wheels leave the road, {n} km/h more is worth {t}."),
        ],
        Fault::TooLow => [
            format!("Climb {n} metres higher {at}, the high line is worth {t}."),
            format!("You stayed too low {at}, steer {n} metres further up the side and save {t}."),
            format!("{start} steer outward sooner and go {n} metres higher to gain {t}."),
        ],
        Fault::Puddle => [
            format!("You drove through deep water {at}, go around the puddle and save {t}."),
            format!("The puddle {at} cost {t}, so steer around the shiny water."),
            format!("{start} keep away from the standing water, there is more grip beside it, and you gain {t}."),
        ],
        Fault::Respawned => [
            format!("You fell off {at}, go in a little slower and stay on the road to save {t}."),
            format!("Take {name} slower next time, going back to the checkpoint cost {t}."),
            format!("{start} safe is fast, one clean pass without going back saves {t}."),
        ],
        Fault::None | Fault::Slow => [
            format!("Carry {n} km/h more speed {at} and you save {t}."),
            format!("You can go {n} km/h faster {at}, try it, that is worth {t}."),
            format!("{start} the road holds more speed than you think, {n} km/h more gains {t}."),
        ],
    };
    ways.into_iter().nth(pick % 3).unwrap()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bot::{Style, attempt};
    use crate::lessons;

    #[test]
    fn says_one_thing_about_a_slow_drive_and_survives_an_empty_one() {
        let class = lessons::build(0);
        let judge = Judge::new(&class);
        let teacher = replay(&class.track, &class.teacher.inputs);
        let (run, _) = attempt(&class.track, Style { nerve: 25.0, cut: 0.0, slide: 0.0 }).expect("the timid driver gets there");
        let advice = advise(&class.track, Skill::Line, &replay(&class.track, &run.inputs), &teacher, &judge);
        assert!(advice.lost > 0 && advice.from < advice.to && advice.to < class.track.nodes.len(), "{advice:?}");
        assert!(advice.words.ends_with('.') && !advice.words.contains(". "), "{advice:?}");
        assert!(advice.words.split(' ').count() <= 24, "{advice:?}");

        for inputs in [&[][..], &run.inputs[..run.inputs.len() / 2]] {
            let advice = advise(&class.track, Skill::Line, &replay(&class.track, inputs), &teacher, &judge);
            assert!(advice.from < advice.to && !advice.words.is_empty(), "{advice:?}");
        }
    }
}
