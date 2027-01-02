//! The quick games of a party: who is it, who is out, what counts. No drawing here, `mode_ui`, `mode_fx` and
//! `winner` show it. `party` calls `step` for every step of the sim.

use bevy::prelude::*;
use tenths_sim::car::DT;
use tenths_sim::track::Track;
use tenths_sim::{Event, Race};

use crate::noise::smoothstep;

/// Rounds in an evening. After the last one comes the winner show and the points start over.
pub const ROUNDS: u32 = 5;

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Mode {
    /// First through the finish.
    #[default]
    Race,
    /// Every few seconds the car at the back is out.
    Last,
    /// One is it. The others collect seconds while they are free.
    Tag,
    /// One car, and the wheel goes to the next player at every checkpoint.
    Relay,
    /// Touch somebody to get rid of it before it goes off.
    Bomb,
}

impl Mode {
    pub const ALL: [Mode; 5] = [Mode::Last, Mode::Tag, Mode::Relay, Mode::Bomb, Mode::Race];

    pub fn name(self) -> &'static str {
        match self {
            Mode::Race => "Race",
            Mode::Last => "Last car standing",
            Mode::Tag => "Tag",
            Mode::Relay => "One car",
            Mode::Bomb => "Hot bomb",
        }
    }

    /// One sentence that says how to win.
    pub fn rule(self) -> &'static str {
        match self {
            Mode::Race => "First through the finish wins.",
            Mode::Last => "When the clock hits zero, the last car is out.",
            Mode::Tag => "Do not get caught. Touch another car to pass it on.",
            Mode::Relay => "You share one car. The wheel moves on at every checkpoint.",
            Mode::Bomb => "Touch another car to give the bomb away before it blows.",
        }
    }

    pub fn tag(self) -> &'static str {
        match self {
            Mode::Race => "race",
            Mode::Last => "last",
            Mode::Tag => "tag",
            Mode::Relay => "relay",
            Mode::Bomb => "bomb",
        }
    }

    pub fn color(self) -> Color {
        match self {
            Mode::Race => Color::srgb(0.93, 0.92, 0.87),
            Mode::Last => Color::srgb(0.98, 0.52, 0.20),
            Mode::Tag => Color::srgb(0.99, 0.80, 0.22),
            Mode::Relay => Color::srgb(0.27, 0.78, 0.72),
            Mode::Bomb => Color::srgb(0.95, 0.27, 0.24),
        }
    }

    /// The fewest players that make sense.
    pub fn needs(self) -> usize {
        match self {
            Mode::Race => 1,
            _ => 2,
        }
    }
}

/// What a game knows about one car. The place in the list is the number of the seat.
#[derive(Clone, Default, Debug)]
pub struct Part {
    /// Out of the game, and how many cars were still in it.
    pub out: Option<usize>,
    /// Tag: seconds free. Bomb: bangs.
    pub score: f32,
    /// Metres along the track.
    pub way: f32,
    /// How much help it gets from "Keep it close": below 0 it is held back, above 0 it is pushed, at most 1.
    pub help: f32,
    /// Who leads the evening gets less help.
    pub burden: f32,
}

/// Relay: one player's turn, and the time won (below 0) or lost against the gold run.
#[derive(Clone, Copy, Debug)]
pub struct Turn {
    pub player: usize,
    pub lost: i64,
}

/// The game that runs now. Empty in a plain race.
#[derive(Resource, Clone, Default, Debug)]
pub struct Round {
    pub mode: Mode,
    /// One for each seat. The relay has one seat for everybody.
    pub cars: Vec<Part>,
    /// The seat that is it, or has the bomb.
    pub holder: Option<usize>,
    /// Seconds until the holder can pass it on again.
    pub safe: f32,
    /// Seconds until the last car goes out or the bomb goes off, and how long that was in full.
    pub left: f32,
    pub of: f32,
    /// Seconds until the round is over in any case.
    pub ends: f32,
    /// Relay: all players in the order they drive, which of them has the wheel, and the turns that are over.
    pub crew: Vec<usize>,
    pub driver: usize,
    pub turns: Vec<Turn>,
    /// The splits of the gold run.
    gold: Vec<u32>,
    dice: u32,
    since: f32,
    /// Seconds the player at the wheel has had it.
    pub held: f32,
    pub over: bool,
}

/// Something to see and hear. Numbers are seats, but a turn names the player.
#[derive(Message, Clone, Copy, Debug)]
pub enum Moment {
    /// The last car is out.
    Out(usize),
    /// It, or the bomb, went from one car to the other.
    Passed(usize, usize),
    /// The bomb went off on this car.
    Bang(usize),
    /// This player has the wheel now.
    Turn(usize),
}

/// Cars this near to each other touch, in metres.
const TOUCH: f64 = 4.4;
/// Seconds before the first one is it, so all can get away from the line.
const HEAD_START: f32 = 3.0;
/// A car this far behind in a game that needs others close by comes back to them.
const LOST: f32 = 170.0;

impl Round {
    pub fn new(mode: Mode, crew: Vec<usize>, burdens: Vec<f32>, dice: u32) -> Round {
        let seats = if mode == Mode::Relay { 1 } else { crew.len() };
        let cars = (0..seats).map(|i| Part { burden: burdens[i], ..default() }).collect();
        let mut round = Round { mode, cars, crew, dice: dice | 1, ends: 45.0, ..default() };
        match mode {
            Mode::Last => round.arm(),
            Mode::Relay => round.ends = 90.0,
            Mode::Bomb | Mode::Race => round.ends = 600.0,
            Mode::Tag => {}
        }
        round
    }

    /// The cars stand on the line of this track.
    pub fn go(&mut self, track: &Track, gold: Vec<u32>) {
        for car in &mut self.cars {
            car.way = track.start.node as f32;
        }
        self.gold = gold;
    }

    /// The seat a view follows: its own, or the leader when its car is out.
    pub fn sees(&self, seat: usize) -> usize {
        if self.is_out(seat) { self.order().first().copied().unwrap_or(seat) } else { seat }
    }

    pub fn is_out(&self, seat: usize) -> bool {
        self.cars.get(seat).is_some_and(|c| c.out.is_some())
    }

    fn alive(&self) -> Vec<usize> {
        (0..self.cars.len()).filter(|&i| self.cars[i].out.is_none()).collect()
    }

    /// The car at the back of those that are in.
    pub fn last(&self) -> Option<usize> {
        self.alive().into_iter().min_by(|&a, &b| self.cars[a].way.total_cmp(&self.cars[b].way))
    }

    /// The seats from the best to the worst.
    pub fn order(&self) -> Vec<usize> {
        let mut seats: Vec<usize> = (0..self.cars.len()).collect();
        seats.sort_by(|&a, &b| {
            let (a, b) = (&self.cars[a], &self.cars[b]);
            let score = match self.mode {
                Mode::Tag => b.score.total_cmp(&a.score),
                Mode::Last => b.way.total_cmp(&a.way),
                _ => std::cmp::Ordering::Equal,
            };
            a.out.unwrap_or(0).cmp(&b.out.unwrap_or(0)).then(score)
        });
        seats
    }

    fn roll(&mut self) -> f32 {
        self.dice ^= self.dice << 13;
        self.dice ^= self.dice >> 17;
        self.dice ^= self.dice << 5;
        (self.dice >> 8) as f32 / (1 << 24) as f32
    }

    /// Sets the clock for the next car to go.
    fn arm(&mut self) {
        let left = self.alive().len();
        self.of = match self.mode {
            Mode::Bomb => 7.0 + 18.0 / left as f32 + 4.0 * self.roll(),
            _ if left == 2 && self.cars.len() == 2 => 20.0,
            _ => 8.0 + left as f32,
        };
        self.left = self.of;
    }

    fn drop_out(&mut self, seat: usize, races: &mut [&mut Race]) {
        self.cars[seat].out = Some(self.alive().len());
        races[seat].car.vel = default();
    }

    /// One step of the game, after the step of the cars. True when the round is over.
    pub fn step(&mut self, races: &mut [&mut Race], track: &Track, close: bool, moments: &mut Vec<Moment>) -> bool {
        let dt = DT as f32;
        self.since += dt;
        self.held += dt;
        self.ends -= dt;
        self.safe = (self.safe - dt).max(0.0);
        for (car, race) in self.cars.iter_mut().zip(&*races) {
            let from = car.way as usize;
            let back = race.events.contains(&Event::Respawn);
            let near = if back { nearest(track, race) } else { track.node_near(race.car.pos, from) };
            car.way = if race.finished.is_some() { track.nodes.len() as f32 } else { near as f32 };
        }
        if self.mode != Mode::Relay {
            self.bump(races);
            self.pull(races, track, close);
        }
        let home = races.iter().any(|r| r.finished.is_some());
        match self.mode {
            Mode::Race => false,
            Mode::Last => {
                self.left -= dt;
                if self.left <= 0.0
                    && let Some(last) = self.last()
                {
                    self.drop_out(last, races);
                    moments.push(Moment::Out(last));
                    self.arm();
                }
                home || self.alive().len() < 2
            }
            Mode::Tag => {
                self.pass(races, moments);
                if let Some(holder) = self.holder {
                    for (_, car) in self.cars.iter_mut().enumerate().filter(|(i, _)| *i != holder) {
                        car.score += dt;
                    }
                }
                home || self.ends <= 0.0
            }
            Mode::Bomb => {
                self.pass(races, moments);
                if let Some(holder) = self.holder {
                    self.left -= dt;
                    if self.left <= 0.0 {
                        self.drop_out(holder, races);
                        moments.push(Moment::Bang(holder));
                        self.holder = None;
                        self.since = HEAD_START - 1.4;
                    }
                }
                home || self.alive().len() < 2
            }
            Mode::Relay => {
                let race = &races[0];
                for event in &race.events {
                    let (Event::Checkpoint(..) | Event::Finish(_)) = event else { continue };
                    let part = race.splits.len() - 1;
                    let took = |splits: &[u32]| splits[part] as i64 - if part > 0 { splits[part - 1] as i64 } else { 0 };
                    let lost = if part < self.gold.len() { took(&race.splits) - took(&self.gold) } else { 0 };
                    self.turns.push(Turn { player: self.crew[self.driver], lost });
                    if race.finished.is_none() {
                        self.driver = (self.driver + 1) % self.crew.len();
                        self.held = 0.0;
                        moments.push(Moment::Turn(self.crew[self.driver]));
                    }
                }
                home || self.ends <= 0.0
            }
        }
    }

    /// Who is it, and whether it touches somebody.
    fn pass(&mut self, races: &[&mut Race], moments: &mut Vec<Moment>) {
        let Some(holder) = self.holder else {
            if self.since > HEAD_START {
                let alive = self.alive();
                let new = alive[(self.roll() * alive.len() as f32) as usize % alive.len()];
                self.holder = Some(new);
                self.safe = 1.0;
                if self.mode == Mode::Bomb {
                    self.arm();
                }
                moments.push(Moment::Passed(new, new));
            }
            return;
        };
        if self.safe > 0.0 {
            return;
        }
        let at = races[holder].car.pos;
        let near = self
            .alive()
            .into_iter()
            .filter(|&i| i != holder)
            .map(|i| (races[i].car.pos.distance(at), i))
            .min_by(|a, b| a.0.total_cmp(&b.0));
        if let Some((_, other)) = near.filter(|n| n.0 < TOUCH) {
            self.holder = Some(other);
            self.safe = 1.6;
            moments.push(Moment::Passed(holder, other));
        }
    }

    /// Cars push each other aside, softly.
    fn bump(&self, races: &mut [&mut Race]) {
        let alive = self.alive();
        for (n, &a) in alive.iter().enumerate() {
            for &b in &alive[n + 1..] {
                let to = races[b].car.pos - races[a].car.pos;
                let far = to.length();
                if !(0.2..3.4).contains(&far) || self.since < 1.0 {
                    continue;
                }
                let up = races[a].car.up();
                let push = (to - up * to.dot(up)).normalize_or_zero() * 46.0 * (1.0 - far / 3.4) * DT;
                races[a].car.vel -= push;
                races[b].car.vel += push;
            }
        }
    }

    /// "Keep it close": who is behind gets a push, who runs away is held back a little.
    fn pull(&mut self, races: &mut [&mut Race], track: &Track, close: bool) {
        let alive = self.alive();
        let chase = matches!(self.mode, Mode::Tag | Mode::Bomb);
        let ways: Vec<f32> = alive.iter().map(|&i| self.cars[i].way).collect();
        let lead = ways.iter().fold(0.0f32, |a, &b| a.max(b));
        let mean = ways.iter().sum::<f32>() / ways.len().max(1) as f32;
        let prey = self.holder.and_then(|h| {
            let mine = self.cars[h].way;
            alive.iter().filter(|&&i| i != h).map(|&i| self.cars[i].way - mine).min_by(|a, b| a.abs().total_cmp(&b.abs()))
        });
        for &i in &alive {
            let race = &mut *races[i];
            if race.finished.is_some() || race.slow_left() > 0 {
                continue;
            }
            let car = &mut self.cars[i];
            let help = if self.holder == Some(i) {
                (prey.unwrap_or(0.0) / 45.0).clamp(-0.9, 1.0) + 0.15
            } else {
                let gap = mean - car.way;
                if gap > 0.0 { smoothstep(6.0, 90.0, gap) } else { -0.8 * smoothstep(10.0, 90.0, -gap) }
            };
            car.help = if close || chase { (help - car.burden).clamp(-1.0, 1.0) } else { 0.0 };
            let speed = race.car.vel.length();
            if race.car.grounded() > 2 && speed > 10.0 && speed < 88.0 && race.started {
                let fwd = race.car.fwd();
                race.car.vel += fwd * car.help as f64 * if car.help > 0.0 { 11.0 } else { 9.0 } * DT;
            }
            if chase && lead - car.way > LOST {
                let back = (lead - 45.0) as usize;
                if let Some(node) = (car.way as usize..back).rev().find(|&n| good(track, n)) {
                    race.bring(track, node, 38.0);
                    car.way = node as f32;
                }
            }
        }
    }

    /// Who did how well: player, a number that is equal for a tie, and what to write next to the name.
    pub fn result(&self, racers: &[usize]) -> Vec<(usize, i64, String)> {
        if self.mode == Mode::Relay {
            let mut rows: Vec<(usize, i64, String)> = Vec::new();
            for &player in &self.crew {
                let lost: Vec<i64> = self.turns.iter().filter(|t| t.player == player).map(|t| t.lost).collect();
                let Some(mean) = lost.iter().sum::<i64>().checked_div(lost.len() as i64) else {
                    rows.push((player, i64::MAX, "No turn".into()));
                    continue;
                };
                let word = if mean <= 0 { "won" } else { "lost" };
                rows.push((player, mean, format!("{:.2} s {word} each turn", mean.abs() as f32 / 1000.0)));
            }
            rows.sort_by_key(|r| r.1);
            return rows;
        }
        let row = |(at, seat): (usize, usize)| {
            let car = &self.cars[seat];
            let (rank, note) = match self.mode {
                Mode::Tag => (-(car.score * 10.0) as i64, format!("{:.1} s free", car.score)),
                _ => (at as i64, match car.out {
                    None if at == 0 => "Still standing".into(),
                    None => "Still in".into(),
                    Some(n) if n == self.cars.len() => "Out first".into(),
                    Some(_) => "Out".into(),
                }),
            };
            (racers[seat], rank, note)
        };
        self.order().into_iter().enumerate().map(row).collect()
    }
}

fn good(track: &Track, n: usize) -> bool {
    track.nodes.get(n).is_some_and(|n| n.road && n.up.y > 0.9 && n.water.is_none())
}

fn nearest(track: &Track, race: &Race) -> usize {
    let at = race.car.pos;
    let nodes = track.nodes.iter().enumerate();
    nodes.min_by(|a, b| a.1.pos.distance_squared(at).total_cmp(&b.1.pos.distance_squared(at))).map_or(0, |n| n.0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use tenths_sim::bot::{Bot, Style};

    /// Every game has to end by itself, with everybody in the results.
    #[test]
    fn every_game_comes_to_an_end() {
        let track = tenths_sim::tracks::build(0);
        for mode in Mode::ALL.into_iter().filter(|m| *m != Mode::Race) {
            for count in [2, 4] {
                let seats = if mode == Mode::Relay { 1 } else { count };
                let mut races = vec![Race::new(&track); seats];
                let mut bots: Vec<Bot> = (0..seats).map(|i| Bot::new(&track, Style { nerve: 36.0 - i as f64 * 4.0, cut: 0.4, slide: 0.0 })).collect();
                let mut round = Round::new(mode, (0..count).collect(), vec![0.0; count], 77);
                round.go(&track, vec![]);
                let mut moments = Vec::new();
                let over = (0..240 * 100).any(|_| {
                    for (i, race) in races.iter_mut().enumerate().filter(|(i, _)| !round.is_out(*i)) {
                        race.step(bots[i].drive(race), &track);
                    }
                    let mut all: Vec<&mut Race> = races.iter_mut().collect();
                    round.step(&mut all, &track, true, &mut moments)
                });
                assert!(over, "{mode:?} with {count}");
                assert_eq!(round.result(&(0..seats).collect::<Vec<_>>()).len(), count, "{mode:?}");
                assert!(!moments.is_empty(), "{mode:?} with {count}: nothing happened");
            }
        }
    }
}
