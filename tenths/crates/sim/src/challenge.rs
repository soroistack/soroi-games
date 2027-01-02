//! The challenge of the day: one road, one car, one sky and one twist, made from the date alone, so everyone gets the
//! same one. A day only stands when the auto driver gets round in it, quickly and also with little nerve.

use serde::{Deserialize, Serialize};
use crate::bot::{self, Style};
use crate::daily::Date;
use crate::ground::Land;
use crate::make::Make;
use crate::math::Dice;
use crate::run::Run;
use crate::track::{Block, Plan, Surface, Track};
use crate::tracks;
use crate::weather::Weather;
use crate::yards::Yard;
use crate::Input;

/// The first day that had one.
pub const FIRST: i64 = 20_813;

/// What is different today.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Twist {
    /// The brake does nothing.
    NoBrakes,
    /// Worn tyres hold less, on any road.
    Worn,
    /// Left is right.
    Mirrored,
    /// Nothing brings the car back: off the road, the run is over.
    OneLife,
    /// The parts of the road come in the other order.
    Backwards,
    /// A knock against a wall ends the run.
    Glass,
    /// The gas stays down.
    StuckGas,
}

/// A knock that breaks glass, in metres per second. A light scrape along a wall is less.
const BREAKS: f64 = 1.5;

impl Twist {
    pub const ALL: [Twist; 7] = [Twist::NoBrakes, Twist::Mirrored, Twist::Worn, Twist::OneLife, Twist::Backwards, Twist::StuckGas, Twist::Glass];

    pub fn title(self) -> &'static str {
        match self {
            Twist::NoBrakes => "No brakes",
            Twist::Worn => "Worn tyres",
            Twist::Mirrored => "Mirrored",
            Twist::OneLife => "One life",
            Twist::Backwards => "Backwards",
            Twist::Glass => "Made of glass",
            Twist::StuckGas => "Stuck gas",
        }
    }

    /// What it means, in one line.
    pub fn words(self) -> &'static str {
        match self {
            Twist::NoBrakes => "The brake does nothing. Lift early and use the whole road",
            Twist::Worn => "The tyres hold much less. Brake sooner and turn in gently",
            Twist::Mirrored => "Every left is a right. Forget what your hands know",
            Twist::OneLife => "No way back to a checkpoint. Off the road, the run is over",
            Twist::Backwards => "The parts of the road come in the other order",
            Twist::Glass => "One knock against a wall and the run is over",
            Twist::StuckGas => "The gas stays down. Only the brake slows the car",
        }
    }

    /// What reaches the car of what you press.
    pub fn hands(self, input: Input) -> Input {
        match self {
            Twist::NoBrakes => Input { brake: false, ..input },
            Twist::StuckGas => Input { gas: true, ..input },
            _ => input,
        }
    }

    /// The share of grip and of the pull of motor and brakes that is left.
    pub fn holds(self) -> (f64, f64) {
        if self == Twist::Worn { (0.60, 0.80) } else { (1.0, 1.0) }
    }

    /// How hard the auto driver can count on slowing down, from what it could without the twist.
    pub fn slows(self, brake: f64) -> f64 {
        match self {
            Twist::NoBrakes => brake.min(3.5),
            Twist::StuckGas => brake * 0.5,
            _ => brake,
        }
    }

    /// Whether a knock this hard, against something this steep, ends the run.
    pub fn breaks(self, hit: f64, steep: f64) -> bool {
        self == Twist::Glass && hit > BREAKS && steep < 0.7
    }
}

/// One day.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Challenge {
    pub day: i64,
    /// Which of the built-in tracks it runs on.
    pub road: usize,
    pub twist: Twist,
    pub land: Land,
    pub weather: Option<Weather>,
    /// The time of day, as a place in the moods of the game.
    pub hour: usize,
    /// The car, as a place in the garage.
    pub car: usize,
}

/// The roads it draws from. New tracks do not change the days that were.
const ROADS: u64 = 12;
/// Lands any road can lie in.
const LANDS: [Land; 8] = [Land::Coast, Land::Alps, Land::Canyon, Land::Autumn, Land::Winter, Land::City, Land::Lagoon, Land::Port];
/// Sunrise, morning, noon, golden hour, dusk and night.
const HOURS: [usize; 6] = [7, 1, 0, 2, 4, 5];
/// After this many the day gets an easy road, so a day is never without one.
const PATIENCE: u64 = 30;

/// Milliseconds the auto driver may need.
const LONG: std::ops::Range<u32> = 18_000..95_000;
/// A driver with little nerve still gets bronze with this share of the best time.
const CALM: f64 = 1.33;

impl Challenge {
    /// The nth try to make this day. Two days in a row never have the same road or the same twist.
    fn draw(day: i64, n: u64) -> Challenge {
        let mut dice = Dice((day as u64).wrapping_mul(1_000_003) ^ (n << 40));
        let easy = n >= PATIENCE;
        let road = ((day.rem_euclid(ROADS as i64) as u64 * 5 + n) % ROADS) as usize;
        // It moves on by three each day and by one more each week, so no weekday keeps its twist.
        let count = Twist::ALL.len() as i64;
        let turn = (day * 3 + day.div_euclid(7)).rem_euclid(count) + (n / ROADS) as i64;
        let twist = if easy { Twist::Mirrored } else { Twist::ALL[(turn % count) as usize] };
        let own = tracks::plan(road).land;
        let land = if easy || dice.share() < 0.5 { own } else { dice.pick(&LANDS) };
        let snowy = matches!(land, Land::Winter | Land::Alps);
        let weather = match dice.next() % 12 {
            _ if easy => None,
            // Tyres that hold little on a road that holds little is no fun.
            4.. if twist == Twist::Worn => None,
            0 | 1 => Some(Weather::Clouds),
            2 => Some(Weather::Clear),
            3 => Some(Weather::Wind),
            4 => Some(Weather::Fog),
            5 | 6 => Some(Weather::Shower),
            7 => Some(if snowy { Weather::Snow } else { Weather::Rain }),
            8 => Some(Weather::Storm),
            _ => None,
        };
        let hour = dice.pick(&HOURS);
        let car = if easy { 0 } else { (dice.next() % 8) as usize };
        Challenge { day, road, twist, land, weather, hour, car }
    }

    pub fn date(&self) -> Date {
        Date::from_days(self.day)
    }

    pub fn id(&self) -> String {
        id(self.day)
    }

    /// The name of the road.
    pub fn name(&self) -> &'static str {
        tracks::plan(self.road).name
    }

    /// The road with its sky and its twist. None when it runs into itself.
    fn track(&self) -> Option<Track> {
        let plan = tracks::plan(self.road);
        let blocks: Vec<Block> = match self.twist {
            Twist::Mirrored => plan.blocks.iter().map(|b| mirror(*b)).collect(),
            Twist::Backwards => backwards(plan.blocks)?,
            _ => plan.blocks.to_vec(),
        };
        let id = self.id();
        let seed = (self.day.rem_euclid(1000)) as u64;
        let lay = |high: f64| Track::build(Plan { id: &id, name: plan.name, seed, land: self.land, rails: plan.rails, high, blocks: &blocks, laps: 0 });
        let mut track = lay(plan.high);
        if self.twist == Twist::Backwards {
            // Its lowest place stays as high over the sea as it was.
            let low = |t: &Track| t.nodes.iter().map(|n| n.pos.y).fold(f64::MAX, f64::min);
            let was = low(&Track::build(tracks::plan(self.road)));
            track = lay(plan.high + was - low(&track));
            if track.clash().is_some() {
                return None;
            }
        }
        track.spread_gates();
        track.make = Make::of(self.car);
        track.hour = Some(self.hour);
        track.twist = Some(self.twist);
        Some(track)
    }

    /// The whole track and the best run of the auto driver, or None when the day would not be fair.
    fn check(&self) -> Option<(Track, Run)> {
        let mut track = self.track()?;
        // One try finds most of what is too hard, long before the land is made.
        bot::attempt(&track, Style { nerve: 40.0, cut: 0.6, slide: 0.0 })?;
        track.settle();
        track.set_weather(self.weather);
        let calm = [0.6, 0.0].into_iter().filter_map(|cut| bot::attempt(&track, Style { nerve: 32.0, cut, slide: 0.0 })).map(|(run, _)| run.time).min()?;
        let best = bot::best(&track)?;
        (LONG.contains(&best.time) && (calm as f64) < best.time as f64 * CALM).then_some((track, best))
    }
}

pub fn id(day: i64) -> String {
    Date::from_days(day).id().replacen("daily", "challenge", 1)
}

/// The day, its track and the auto driver's run on it. `known` is what `build` gave the last time: which try it was,
/// and the run. It saves the driving.
pub fn build(day: i64, known: Option<(u64, Run)>) -> (Challenge, u64, Track, Run) {
    if let Some((n, run)) = known {
        let challenge = Challenge::draw(day, n);
        if let Some(mut track) = challenge.track() {
            track.settle();
            track.set_weather(challenge.weather);
            if run.replay(&track).is_some() {
                return (challenge, n, track, run);
            }
        }
    }
    let mut n = 0;
    loop {
        let challenge = Challenge::draw(day, n);
        if let Some((track, run)) = challenge.check() {
            return (challenge, n, track, run);
        }
        n += 1;
    }
}

/// The parts of a road in the other order. Each part starts with the surface, the width, the grass and the hills it had.
fn backwards(blocks: &[Block]) -> Option<Vec<Block>> {
    const PARTS: usize = 4;
    let same = |a: &Block, b: &Block| std::mem::discriminant(a) == std::mem::discriminant(b);
    let plain = [Block::On(Surface::Road), Block::Wide(0.0), Block::Lawn(0.0), Block::Hills(0.0)];
    let (mut now, mut open) = (plain, false);
    let mut places = Vec::new();
    for (i, block) in blocks.iter().enumerate() {
        // What needs its speed or its room right behind it stays together with that.
        let before = i.checked_sub(1).map(|b| blocks[b]);
        let tied = matches!(before, Some(Block::Boost | Block::Pad(_) | Block::Jump { .. } | Block::Loop { .. } | Block::Corkscrew { .. }));
        if i > 0 && matches!(block, Block::Straight(_)) && !tied && !open {
            places.push((i, now));
        }
        match block {
            Block::Under(roof) => open = *roof,
            Block::Island(half) => open = *half > 0.0,
            _ => {}
        }
        if let Some(slot) = now.iter_mut().find(|n| same(n, block)) {
            *slot = *block;
        }
    }
    let mut starts = vec![(0, plain)];
    for k in 1..PARTS {
        let ideal = blocks.len() * k / PARTS;
        let last = starts[starts.len() - 1].0;
        starts.extend(places.iter().copied().filter(|p| p.0 > last).min_by_key(|p| p.0.abs_diff(ideal)));
    }
    if starts.len() < 3 {
        return None;
    }
    let mut road = Vec::new();
    let mut now = plain;
    let mut end = blocks.len();
    for (start, had) in starts.into_iter().rev() {
        road.extend(had.into_iter().zip(now).filter(|(h, n)| h != n).map(|(h, _)| h));
        road.extend_from_slice(&blocks[start..end]);
        now = plain.map(|p| road.iter().rev().copied().find(|b| same(b, &p)).unwrap_or(p));
        end = start;
    }
    Some(road)
}

/// The same piece to the other side.
fn mirror(block: Block) -> Block {
    match block {
        Block::Curve { turn, radius, bank, climb } => Block::Curve { turn: -turn, radius, bank, climb },
        Block::Sweep { turn, radius, open, bank, climb } => Block::Sweep { turn: -turn, radius, open, bank, climb },
        Block::Lawn(wide) => Block::Lawn(-wide),
        Block::Yard(yard) => Block::Yard(Yard { flip: !yard.flip, ..yard }),
        Block::Pad(side) => Block::Pad(-side),
        Block::View { sight, side } => Block::View { sight, side: -side },
        Block::Loop { radius, shift } => Block::Loop { radius, shift: -shift },
        Block::Corkscrew { len, radius } => Block::Corkscrew { len, radius: -radius },
        Block::Wall { turn, radius, bank, climb } => Block::Wall { turn: -turn, radius, bank, climb },
        Block::Dish { turn, radius, high, climb } => Block::Dish { turn: -turn, radius, high, climb },
        other => other,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A few days in a row: all can be driven, the same again gives the same, and neighbours differ.
    #[test]
    fn every_day_is_fair_and_the_same_for_all() {
        let days: Vec<_> = (0..4).map(|d| build(FIRST + d, None)).collect();
        for (challenge, n, track, run) in &days {
            assert!(run.replay(track).is_some());
            let (again, _, _, same) = build(challenge.day, Some((*n, run.clone())));
            assert_eq!((again, &same), (*challenge, run));
        }
        assert!(days.windows(2).all(|w| w[0].0.twist != w[1].0.twist && w[0].0.road != w[1].0.road));
    }

    #[test]
    fn a_road_backwards_has_the_same_parts() {
        let turns = |i: &usize| {
            let blocks = tracks::plan(*i).blocks;
            backwards(blocks).is_some_and(|road| blocks.iter().all(|b| blocks.iter().filter(|o| *o == b).count() <= road.iter().filter(|o| *o == b).count()))
        };
        let count = (0..ROADS as usize).filter(turns).count();
        assert!(count >= 6, "{count} roads can be turned around");
    }
}
