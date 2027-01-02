//! The auto driver. It proves that a track can be finished, sets the medal times and drives the demo.

use glam::DVec3;

use crate::car::{Car, GRAVITY, HZ, in_wet};
use crate::make::USUAL;
use crate::run::Run;
use crate::track::{DISH, Node, Surface, Track};
use crate::yards;
use crate::{Event, Input, Race};

/// How it takes the corners. Several of these race for the best time.
#[derive(Clone, Copy, Debug)]
pub struct Style {
    /// Sideways acceleration it plans for.
    pub nerve: f64,
    /// How far it cuts to the edge of the road, 0 to 1. From 0.8 on it also climbs the sides of dishes.
    pub cut: f64,
    /// How much faster it goes into tight corners to slide through them. 0 never slides.
    pub slide: f64,
}

pub struct Bot {
    line: Vec<DVec3>,
    speed: Vec<f64>,
    at: usize,
    slides: bool,
    /// Nodes of one lap on a circuit.
    round: Option<usize>,
    /// Where the road is, for a car with wings.
    road: Vec<bool>,
}

impl Bot {
    pub fn new(track: &Track, style: Style) -> Bot {
        let nodes = track.unrolled(track.laps);
        let line = racing_line(&nodes, style.cut);
        let speed = speeds(track, &nodes, &line, style);
        Bot {
            line,
            speed,
            at: track.start.node,
            slides: style.slide > 0.0,
            round: (track.laps > 0).then(|| track.round()),
            road: nodes.iter().map(|n| n.road).collect(),
        }
    }

    pub fn drive(&mut self, race: &Race) -> Input {
        let car = &race.car;
        let is = car.make.nature();
        if race.events.contains(&Event::Respawn) {
            let (from, to) = self.round.map_or((0, self.line.len()), |r| (self.at.saturating_sub(r / 2), (self.at + 60).min(self.line.len())));
            self.at = nearest(&self.line, car.pos, from, to);
        }
        self.at = nearest(
            &self.line,
            car.pos,
            self.at,
            (self.at + 30).min(self.line.len()),
        );
        let speed = car.vel.length();
        // Where the road rolls over, only what is close lies ahead.
        let ahead = (if car.on(Surface::Deck) > 0.0 { 5.0 + speed * 0.22 } else { 6.0 + speed * 0.4 }) as usize;
        let aim = self.line[(self.at + ahead).min(self.line.len() - 1)];
        let to = car.rot.conjugate() * (aim - car.pos);
        let to = DVec3::new(to.x, 0.0, to.z);
        // The turn rate whose circle goes through the aim point, against the turn rate of full lock.
        let bend = 2.0 * to.x / to.length_squared().max(1.0);
        let lock = 1.0 / (is.tightest + speed * speed / is.steer_grip);
        let mut steer = (bend / lock / car.follows()).clamp(-1.0, 1.0);
        if !is.studs && car.on(Surface::Ice) > 0.5 && speed > 6.0 {
            // The path follows the angle of the nose, so it steers for the angle that bends the path enough.
            let up = car.up();
            let way = (car.vel - up * car.vel.dot(up)).normalize();
            let far = aim - car.pos;
            let pull = 2.0 * far.dot(way.cross(up)) / far.length_squared().max(1.0) * speed * speed;
            steer = (pull / 26.0).clamp(-1.0, 1.0);
        }
        // The tyres alone do not get it around: the brake lets the tail out until they do.
        let slide = self.slides && (bend / lock).abs() > 1.05 && speed > 20.0 && car.slip().abs() < 0.38 && car.up().y > 0.8;
        let want = self.speed[(self.at + 2).min(self.speed.len() - 1)];
        let gas = if is.lift > 0.0 && car.grounded() == 0 { self.falls_short(car) } else { speed < want || slide };
        Input {
            steer: (steer * 127.0).round() as i8,
            gas,
            brake: (speed > want + 1.5 || slide) && car.grounded() == 4,
            respawn: false,
        }
    }

    /// Whether the car comes down before the road goes on, if the wings stay shut.
    fn falls_short(&self, car: &Car) -> bool {
        let mut at = self.at;
        for i in 1..60 {
            let t = i as f64 * 0.05;
            let p = car.pos + car.vel * t - DVec3::Y * (GRAVITY / 2.0 * t * t);
            at = nearest(&self.line, p, at, (at + 12).min(self.line.len()));
            if p.y < self.line[at].y + 0.4 {
                return !self.road[at] || !self.road[at.saturating_sub(5)];
            }
        }
        true
    }
}

fn nearest(line: &[DVec3], p: DVec3, from: usize, to: usize) -> usize {
    let mut best = from;
    for i in from..to {
        if line[i].distance_squared(p) < line[best].distance_squared(p) {
            best = i;
        }
    }
    best
}

/// Road less than this from the middle to the edge is driven down the middle.
const THIN: f64 = 5.6;
/// From this much cutting on it also takes the short grass.
const DARES: f64 = 0.8;

/// How far left and right a driver may go beside an island and shortly before and after it. Those who cut most take the
/// outside of the bend, where the boost pads are, and the others the short way. Empty without islands.
fn lanes(nodes: &[Node], cut: f64) -> Vec<Option<(f64, f64)>> {
    if nodes.iter().all(|n| n.split == 0.0) {
        return Vec::new();
    }
    let mut lanes = vec![None; nodes.len()];
    let mut from = 0;
    while from < nodes.len() {
        if nodes[from].split == 0.0 {
            from += 1;
            continue;
        }
        let to = (from..nodes.len()).find(|&k| nodes[k].split == 0.0).unwrap_or(nodes.len());
        let left: f64 = nodes[from..to].windows(2).map(|w| w[0].fwd.cross(w[1].fwd).dot(w[0].up)).sum();
        let inside = if left > 0.0 { -1.0 } else { 1.0 };
        let side = if cut > 0.8 { -inside } else { inside };
        for k in from.saturating_sub(50)..(to + 50).min(nodes.len()) {
            let n = &nodes[k];
            if (from..to).contains(&k) {
                let (near, far) = (n.split + 2.0, n.half - 2.0);
                let (middle, reach) = ((near + far) / 2.0 * side, (far - near) / 2.0 * cut);
                lanes[k] = Some((middle - reach, middle + reach));
            } else if lanes[k].is_none() && n.road && n.fly.is_none() && n.up.y > 0.9 && n.dish == [0.0; 2] {
                let room = n.half - 2.2;
                lanes[k] = Some((-room, room));
            }
        }
        from = to;
    }
    lanes
}

/// Bends a springy rod along the road, inside its edges.
pub fn racing_line(nodes: &[Node], cut: f64) -> Vec<DVec3> {
    let mut off: Vec<f64> = nodes.iter().map(|n| n.yard.map_or(0.0, |y| y.way)).collect();
    let lanes = lanes(nodes, cut);
    // On a field it keeps to one way between the things that stand there.
    let fields: Vec<Option<(f64, f64)>> = nodes
        .iter()
        .map(|n| {
            let (way, (left, right)) = (n.yard?.way, yards::lane(n)?);
            Some((way + (left - way) * cut, way + (right - way) * cut))
        })
        .collect();
    // On a piece that turns the car over it stays in the middle.
    let mut over = vec![false; nodes.iter().map(|n| n.block).max().unwrap_or(0) + 1];
    for n in nodes.iter().filter(|n| n.up.y < -0.2) {
        over[n.block] = true;
    }
    let at = |off: &[f64], i: usize| nodes[i].at(off[i], 0.0);
    for reach in [32, 16, 8, 4] {
        for _ in 0..120 {
            for i in reach * 2..nodes.len() - reach * 2 {
                let n = &nodes[i];
                // Straight over jumps and pads, and through the middle of narrow and looping road.
                let room =
                    if n.half < THIN || over[n.block] || n.fly.is_some() || !n.road || n.up.y < 0.3 {
                        0.6
                    } else {
                        (n.half - 2.2) * cut
                    };
                // Bends as little as it can: wide in, past the inside edge, wide out.
                let near = at(&off, i - reach) + at(&off, i + reach);
                let far = at(&off, i - reach * 2) + at(&off, i + reach * 2);
                let pull = (near * 4.0 - far) / 6.0 - at(&off, i);
                let more = |side: usize| if cut > DARES && room > 1.0 { (n.lawn[side] - 1.0).max(0.0) } else { 0.0 };
                let (least, most) = fields[i].or(lanes.get(i).copied().flatten()).unwrap_or((-room - more(0), room + more(1)));
                off[i] = (off[i] + pull.dot(n.right()) * 0.7).clamp(least, most);
            }
        }
    }
    if cut > 0.7 && nodes.iter().any(|n| n.dish != [0.0; 2]) {
        for (n, off) in nodes.iter().zip(&mut off) {
            let [left, right] = n.dish;
            if (left > 0.0) != (right > 0.0) {
                let (curl, side) = if left > 0.0 { (left, -1.0) } else { (right, 1.0) };
                let climb = (curl / 1.0).min(1.0);
                *off += (side * (n.half + curl * DISH * 0.62) - *off) * climb;
            }
        }
        for _ in 0..3 {
            let was = off.clone();
            for i in 8..off.len() - 8 {
                off[i] = was[i - 8..=i + 8].iter().sum::<f64>() / 17.0;
            }
        }
    }
    (0..nodes.len()).map(|i| at(&off, i)).collect()
}

/// The speed to have at each node: corners set it, and braking works backwards from them.
fn speeds(track: &Track, nodes: &[Node], line: &[DVec3], style: Style) -> Vec<f64> {
    let is = track.make.nature();
    let mut speed = vec![120.0f64; nodes.len()];
    let reach = 5;
    // The grip and pull the weather leaves at a node, when the car gets there about on time.
    let worn = track.twist.map_or((1.0, 1.0), |t| t.holds());
    let left = |i: usize, speed: f64| {
        let Some(chart) = &track.chart else { return worn };
        let tick = i.saturating_sub(track.start.node) as f64 / 40.0 * HZ as f64;
        let (grip, pull, ..) = track.skies(tick).hold(chart.look(track.on_ring(i), &nodes[i], line[i]), speed);
        let (grip, pull) = in_wet((grip, pull), is);
        let (grip, pull) = (grip * worn.0, pull * worn.1);
        if matches!(nodes[i].skin, Surface::Road | Surface::Gravel | Surface::Dirt | Surface::Grass) { ((grip * is.grip / is.steer_grip).min(1.0), pull) } else { (1.0, 1.0) }
    };
    for i in reach..nodes.len() - reach {
        let n = &nodes[i];
        let (a, b, c) = (line[i - reach], line[i], line[i + reach]);
        let (before, after) = ((b - a).normalize(), (c - b).normalize());
        let right = if n.dish == [0.0; 2] {
            n.right()
        } else {
            let off = (b - n.pos).dot(n.right());
            let over = (off.abs() - n.half).max(0.0);
            // From metres across to metres along the curl.
            n.frame(off.signum() * (n.half + DISH * libm::asin((over / DISH).min(1.0)))).1
        };
        let bend = (after - before).dot(right) / ((c - a).length() / 2.0);
        // On a banked corner gravity pulls towards the inside and helps.
        let help = -GRAVITY * right.y * bend.signum();
        if bend.abs() > 1e-4 {
            let tight = bend.abs() > 1.0 / 45.0 && n.up.y > 0.9;
            let skin = if let Some(here) = n.yard {
                here.yard.skin(here.along, here.mid + (b - n.pos).dot(n.right()))
            } else if n.lawn != [0.0; 2] && (b - n.pos).dot(n.right()).abs() > n.half { Surface::Grass } else { n.skin };
            let nerve = is.steer_grip / USUAL.steer_grip * match skin {
                Surface::Road | Surface::Kerb | Surface::Deck => style.nerve * if tight { style.slide.max(1.0) } else { 1.0 },
                Surface::Ice => style.nerve * if is.studs { 0.9 } else { 0.4 },
                Surface::Wet | Surface::Water => style.nerve * 0.66,
                Surface::Dirt => style.nerve * 0.80,
                Surface::Gravel => style.nerve * 0.72,
                Surface::Grass => style.nerve * 0.68,
            };
            let dry = ((nerve + help).max(5.0) / bend.abs()).sqrt();
            speed[i] = if track.chart.is_some() || worn.0 < 1.0 { ((nerve * left(i, dry.min(60.0)).0 + help).max(5.0) / bend.abs()).sqrt() } else { dry };
        }
    }
    for (i, n) in nodes.iter().enumerate() {
        if let Some(fly) = n.fly {
            for s in &mut speed[i.saturating_sub(6)..=i] {
                *s = s.min(fly);
            }
        }
    }
    for i in (1..speed.len()).rev() {
        let step = line[i].distance(line[i - 1]);
        // No brakes in the air.
        let brake = match nodes[i].skin {
            _ if !nodes[i].road => 0.0,
            Surface::Ice if is.studs => 15.0,
            Surface::Ice => 4.0,
            Surface::Wet => 13.0,
            Surface::Gravel | Surface::Grass => 17.0 * left(i, 45.0).1,
            _ => 20.0 * left(i, 45.0).1,
        } * (is.brake / USUAL.brake);
        let brake = track.twist.map_or(brake, |t| t.slows(brake));
        speed[i - 1] = speed[i - 1].min((speed[i] * speed[i] + 2.0 * brake * step).sqrt());
    }
    speed
}

/// One full run, or None when it does not finish in three minutes for each lap.
pub fn attempt(track: &Track, style: Style) -> Option<(Run, Race)> {
    try_out(track, style).ok()
}

/// One full run, or the drive up to where it went wrong.
fn try_out(track: &Track, style: Style) -> Result<(Run, Race), Race> {
    let mut bot = Bot::new(track, style);
    let mut race = Race::new(track);
    let mut seen = 0;
    while race.ticks < 180 * HZ * track.laps.max(1) as u32 {
        let input = bot.drive(&race);
        race.step(
            Input {
                gas: input.gas || !race.started,
                ..input
            },
            track,
        );
        if let Some(time) = race.finished {
            return Ok((
                Run {
                    track: track.id.clone(),
                    time,
                    inputs: race.inputs.clone(),
                },
                race,
            ));
        }
        // It never gives up on its own, but a run that fell off is no proof.
        if race.out || race.events.contains(&Event::Respawn) {
            return Err(race);
        }
        // Stands before something it cannot get over.
        if race.ticks > 12 * HZ && race.ticks % (4 * HZ) == 0 {
            if bot.at < seen + 6 {
                return Err(race);
            }
            seen = bot.at;
        }
    }
    Err(race)
}

/// What the auto driver says about a track.
#[derive(Clone)]
pub enum Verdict {
    Fine(Run),
    /// The inputs of the drive that came furthest, and the node of the road where it ended.
    Fails(Vec<Input>, usize),
}

/// Drives a track that somebody builds. Gives up when `wanted` says so.
pub fn check(track: &Track, wanted: impl Fn() -> bool) -> Option<Verdict> {
    let mut best: Option<Run> = None;
    let mut far = (0, Vec::new());
    for (nerve, cut, slide) in STYLES {
        if !wanted() {
            return None;
        }
        match try_out(track, Style { nerve, cut, slide }) {
            Ok((run, _)) if best.as_ref().is_none_or(|b| run.time < b.time) => best = Some(run),
            Ok(_) => {}
            Err(race) => {
                // Where it last was on the road.
                let nodes = track.unrolled(track.laps);
                let mut at = track.start.node;
                let mut again = Race::new(track);
                for &input in &race.inputs {
                    again.step(input, track);
                    if again.car.grounded() > 1 && !again.events.contains(&Event::Respawn) {
                        let line = |i: usize| nodes[i].pos.distance_squared(again.car.pos);
                        let near = (at..(at + 40).min(nodes.len())).min_by(|a, b| line(*a).total_cmp(&line(*b))).unwrap_or(at);
                        if line(near) < 100.0 {
                            at = near;
                        }
                    }
                }
                if at >= far.0 {
                    far = (at, race.inputs);
                }
            }
        }
    }
    Some(match best {
        Some(run) => Verdict::Fine(run),
        None => Verdict::Fails(far.1, track.on_ring(far.0)),
    })
}

pub const STYLES: [(f64, f64, f64); 10] = [
    (58.0, 0.9, 1.3),
    (50.0, 0.9, 1.3),
    (50.0, 0.6, 1.3),
    (58.0, 0.6, 1.1),
    (58.0, 0.6, 0.0),
    (50.0, 0.9, 0.0),
    (42.0, 0.6, 0.0),
    (42.0, 0.0, 0.0),
    (32.0, 0.6, 0.0),
    (32.0, 0.0, 0.0),
];

/// The best run of a few styles.
pub fn best(track: &Track) -> Option<Run> {
    let mut best: Option<Run> = None;
    for (nerve, cut, slide) in STYLES {
        if let Some((run, _)) = attempt(track, Style { nerve, cut, slide })
            && best.as_ref().is_none_or(|b| run.time < b.time)
        {
            best = Some(run);
        }
    }
    best
}
