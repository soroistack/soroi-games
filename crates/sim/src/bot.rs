//! The auto driver. It proves that a track can be finished, sets the medal times and drives the demo.

use glam::DVec3;

use crate::car::{GRAVITY, HZ, STEER_GRIP, TIGHTEST};
use crate::run::Run;
use crate::track::{HALF_WIDTH, Track};
use crate::{Event, Input, Race};

/// How it takes the corners. Several of these race for the best time.
#[derive(Clone, Copy, Debug)]
pub struct Style {
    /// Sideways acceleration it plans for.
    pub nerve: f64,
    /// How far it cuts to the edge of the road, 0 to 1.
    pub cut: f64,
    /// How much faster it goes into tight corners to slide through them. 0 never slides.
    pub slide: f64,
}

pub struct Bot {
    line: Vec<DVec3>,
    speed: Vec<f64>,
    at: usize,
    slides: bool,
}

impl Bot {
    pub fn new(track: &Track, style: Style) -> Bot {
        let line = racing_line(track, style.cut);
        let speed = speeds(track, &line, style);
        Bot {
            line,
            speed,
            at: track.start.node,
            slides: style.slide > 0.0,
        }
    }

    pub fn drive(&mut self, race: &Race) -> Input {
        let car = &race.car;
        if race.events.contains(&Event::Respawn) {
            self.at = nearest(&self.line, car.pos, 0, self.line.len());
        }
        self.at = nearest(
            &self.line,
            car.pos,
            self.at,
            (self.at + 30).min(self.line.len()),
        );
        let speed = car.vel.length();
        let ahead = (6.0 + speed * 0.4) as usize;
        let aim = self.line[(self.at + ahead).min(self.line.len() - 1)];
        let to = car.rot.conjugate() * (aim - car.pos);
        let to = DVec3::new(to.x, 0.0, to.z);
        // The turn rate whose circle goes through the aim point, against the turn rate of full lock.
        let bend = 2.0 * to.x / to.length_squared().max(1.0);
        let lock = 1.0 / (TIGHTEST + speed * speed / STEER_GRIP);
        let steer = (bend / lock).clamp(-1.0, 1.0);
        // The tyres alone do not get it around: the brake lets the tail out until they do.
        let slide = self.slides && (bend / lock).abs() > 1.05 && speed > 20.0 && car.slip().abs() < 0.38 && car.up().y > 0.8;
        let want = self.speed[(self.at + 2).min(self.speed.len() - 1)];
        Input {
            steer: (steer * 127.0).round() as i8,
            gas: speed < want || slide,
            brake: (speed > want + 1.5 || slide) && car.grounded() == 4,
            respawn: false,
        }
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

/// Pulls the centre line tight like a rubber band, inside the road.
fn racing_line(track: &Track, cut: f64) -> Vec<DVec3> {
    let nodes = &track.nodes;
    let mut off = vec![0.0; nodes.len()];
    let at = |off: &[f64], i: usize| nodes[i].pos + nodes[i].right() * off[i];
    for reach in [24, 12, 6, 3] {
        for _ in 0..60 {
            for i in reach..nodes.len() - reach {
                let n = &nodes[i];
                // Straight over jumps and pads, and through the middle of narrow and looping road.
                let room =
                    if n.half < HALF_WIDTH - 0.5 || n.fly.is_some() || !n.road || n.up.y < 0.3 {
                        0.6
                    } else {
                        (n.half - 2.2) * cut
                    };
                let pull = (at(&off, i - reach) + at(&off, i + reach)) / 2.0 - at(&off, i);
                off[i] = (off[i] + pull.dot(n.right()) * 0.5).clamp(-room, room);
            }
        }
    }
    (0..nodes.len()).map(|i| at(&off, i)).collect()
}

/// The speed to have at each node: corners set it, and braking works backwards from them.
fn speeds(track: &Track, line: &[DVec3], style: Style) -> Vec<f64> {
    let nodes = &track.nodes;
    let mut speed = vec![120.0f64; nodes.len()];
    let reach = 5;
    for i in reach..nodes.len() - reach {
        let n = &nodes[i];
        let (a, b, c) = (line[i - reach], line[i], line[i + reach]);
        let (before, after) = ((b - a).normalize(), (c - b).normalize());
        let bend = (after - before).dot(n.right()) / ((c - a).length() / 2.0);
        // On a banked corner gravity pulls towards the inside and helps.
        let help = -GRAVITY * n.right().y * bend.signum();
        if bend.abs() > 1e-4 {
            let tight = bend.abs() > 1.0 / 45.0 && n.up.y > 0.9;
            let nerve = style.nerve * if tight { style.slide.max(1.0) } else { 1.0 };
            speed[i] = ((nerve + help).max(5.0) / bend.abs()).sqrt();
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
        let brake = if nodes[i].road { 20.0 } else { 0.0 };
        speed[i - 1] = speed[i - 1].min((speed[i] * speed[i] + 2.0 * brake * step).sqrt());
    }
    speed
}

/// One full run, or None when it does not finish in three minutes.
pub fn attempt(track: &Track, style: Style) -> Option<(Run, Race)> {
    let mut bot = Bot::new(track, style);
    let mut race = Race::new(track);
    while race.ticks < 180 * HZ {
        let input = bot.drive(&race);
        race.step(
            Input {
                gas: input.gas || !race.started,
                ..input
            },
            track,
        );
        if let Some(time) = race.finished {
            return Some((
                Run {
                    track: track.id.clone(),
                    time,
                    inputs: race.inputs.clone(),
                },
                race,
            ));
        }
        // It never gives up on its own, but a run that fell off is no proof.
        if race.events.contains(&Event::Respawn) {
            return None;
        }
    }
    None
}

/// The best run of a few styles.
pub fn best(track: &Track) -> Option<Run> {
    let mut best: Option<Run> = None;
    for (nerve, cut, slide) in [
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
    ] {
        if let Some((run, _)) = attempt(track, Style { nerve, cut, slide })
            && best.as_ref().is_none_or(|b| run.time < b.time)
        {
            best = Some(run);
        }
    }
    best
}
