//! The track of the day: made from the date alone, so everyone gets the same one.

use serde::{Deserialize, Serialize};
use crate::bot;
use crate::ground::Land;
use crate::math::Dice;
use crate::run::Run;
use crate::track::{Block, Block::*, Plan, Sight, Surface, Track};
use crate::yards::{self, Place};
use crate::tracks::{HOP, LEDGE, dish, hill};

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct Date {
    pub year: i64,
    pub month: u32,
    pub day: u32,
}

impl Date {
    /// From whole days since 1 January 1970, UTC.
    pub fn from_days(days: i64) -> Date {
        // Counts in 400-year eras that start on 1 March, so the leap day comes last.
        let z = days + 719_468;
        let era = z.div_euclid(146_097);
        let doe = z.rem_euclid(146_097);
        let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
        let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
        let mp = (5 * doy + 2) / 153;
        let month = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
        let year = yoe + era * 400 + (month <= 2) as i64;
        Date {
            year,
            month,
            day: (doy - (153 * mp + 2) / 5 + 1) as u32,
        }
    }

    pub fn id(&self) -> String {
        format!("daily-{:04}-{:02}-{:02}", self.year, self.month, self.day)
    }

    pub fn name(&self) -> String {
        const MONTHS: [&str; 12] = [
            "January",
            "February",
            "March",
            "April",
            "May",
            "June",
            "July",
            "August",
            "September",
            "October",
            "November",
            "December",
        ];
        format!("{} {}", self.day, MONTHS[self.month as usize - 1])
    }
}

/// The day's track and the auto driver's run on it. Tracks that run into themselves, that the auto driver cannot
/// finish or that are too short or long are thrown away, always in the same order.
pub fn build(date: Date) -> (Track, Run) {
    let seed = (date.year * 372 + date.month as i64 * 31 + date.day as i64) as u64;
    let mut dice = Dice(seed);
    loop {
        let blocks = draw(&mut dice, seed);
        let mut track = lay(date, seed, &blocks);
        if track.clash().is_some() {
            continue;
        }
        // One try finds most tracks that are too hard, too short or too long, long before all styles are tried.
        let first = bot::attempt(&track, bot::Style { nerve: 40.0, cut: 0.6, slide: 0.0 });
        if first.is_none_or(|(r, _)| !(SHORTEST..LONGEST * 6 / 5).contains(&r.time)) {
            continue;
        }
        if let Some(run) = bot::best(&track).filter(|r| (SHORTEST..LONGEST).contains(&r.time)) {
            track.settle();
            // Over the edge of the road the land may have been in the way.
            let run = if run.replay(&track).is_some() { Some(run) } else { bot::best(&track) };
            if let Some(run) = run {
                return (track, run);
            }
        }
    }
}

const SHORTEST: u32 = 30_000;
const LONGEST: u32 = 60_000;

/// A land, the height of the start on it, how hilly its roads are, and what stands beside them.
const PLACES: [(Land, f64, f64, Sight); 9] = [
    (Land::Coast, 16.0, 0.8, Sight::Lake(90.0)),
    (Land::Alps, 20.0, 1.0, Sight::Peak { wide: 120.0, high: 74.0 }),
    (Land::Canyon, 24.0, 0.9, Sight::Mesa { wide: 120.0, high: 52.0 }),
    (Land::Autumn, 24.0, 1.0, Sight::Lake(95.0)),
    (Land::Winter, 20.0, 0.8, Sight::Peak { wide: 120.0, high: 80.0 }),
    (Land::City, 14.0, 0.35, Sight::Peak { wide: 58.0, high: 20.0 }),
    (Land::Lagoon, 10.0, 0.3, Sight::Peak { wide: 75.0, high: 58.0 }),
    (Land::Port, 9.0, 0.25, Sight::Peak { wide: 60.0, high: 18.0 }),
    (Land::Volcano, 62.0, 0.9, Sight::Crater { wide: 120.0, high: 32.0 }),
];

fn place(seed: u64) -> (Land, f64, f64, Sight) {
    PLACES[(seed % PLACES.len() as u64) as usize]
}

fn lay(date: Date, seed: u64, blocks: &[Block]) -> Track {
    let (land, high, ..) = place(seed);
    let mut track = Track::build(Plan {
        id: &date.id(),
        name: &date.name(),
        seed,
        land,
        rails: false,
        high,
        blocks,
        laps: 0,
    });
    track.spread_gates();
    track
}

/// Phrases below this number are plain road, the others are show pieces.
const PLAIN: u64 = 8;
const PHRASES: u64 = 17;

fn draw(dice: &mut Dice, seed: u64) -> Vec<Block> {
    let (.., hills, sight) = place(seed);
    let side = dice.pick(&[-1.0, 1.0]);
    // Some days have a narrow road and some a wide one.
    let base = dice.pick(&[-5.0, -4.5, -4.0, -3.5, -3.0, -2.0, 1.0]);
    let mut blocks = vec![
        Hills(hills),
        Wide(base),
        Straight(60.0),
        View { sight, side: side * 165.0 },
        sweep(side * dice.pick(&[120.0, 145.0, 170.0]), 115.0, 1.4),
        Straight(50.0),
    ];
    let parts = dice.pick(&[8, 9, 10]);
    // One or two show pieces a day, never beside each other.
    let shows = dice.pick(&[&[4][..], &[2, 6][..], &[3, 6][..]]);
    // Two days of three the road opens into a field.
    let field = if dice.next() % 3 > 0 { Some(parts / 2) } else { None };
    let mut used = Vec::new();
    for part in 0..parts {
        // Room for a phrase is tried before it is kept, so few whole tracks go to waste.
        for _ in 0..12 {
            let kind = if shows.contains(&part) { PLAIN + dice.next() % (PHRASES - PLAIN) } else { dice.next() % PLAIN };
            if used.iter().rev().take(3).any(|k| *k == kind) || (kind >= PLAIN && used.contains(&kind)) {
                continue;
            }
            let mut longer = blocks.clone();
            longer.extend(if field == Some(part) { vec![Straight(50.0), Yard(yards::Yard { place: open(place(seed).0, dice), flip: dice.next() % 2 == 0 }), Straight(60.0)] } else { phrase(kind, base, dice) });
            let track = lay(Date::from_days(0), seed, &longer);
            if track.clash().is_none() {
                blocks = longer;
                used.push(kind);
                break;
            }
        }
    }
    blocks
}

fn sweep(turn: f64, radius: f64, open: f64) -> Block {
    Sweep { turn, radius, open, bank: if radius < 80.0 { 6.0 } else { 4.0 }, climb: 0.0 }
}

/// The field that fits this land.
fn open(land: Land, dice: &mut Dice) -> Place {
    match land {
        Land::Coast | Land::Lagoon => Place::Beach,
        Land::Canyon => Place::DryLake,
        Land::Autumn => Place::Sawmill,
        Land::Winter => Place::FrozenLake,
        Land::City => dice.pick(&[Place::Square, Place::CarPark, Place::Stadium]),
        Land::Port => Place::Harbour,
        _ => Place::Quarry,
    }
}

/// A few blocks that drive well together. Each ends on plain road without a lawn.
fn phrase(kind: u64, base: f64, dice: &mut Dice) -> Vec<Block> {
    let side = dice.pick(&[-1.0, 1.0]);
    let straight = Straight(dice.pick(&[40.0, 60.0, 80.0]));
    let wide = Wide(base + dice.pick(&[0.0, 0.0, 1.0]));
    let loose = dice.pick(&[Surface::Dirt, Surface::Gravel]);
    match kind {
        // One long corner that opens.
        0 => vec![wide, sweep(side * dice.pick(&[90.0, 120.0, 150.0]), dice.pick(&[70.0, 85.0, 100.0]), dice.pick(&[1.4, 1.7])), straight],
        // An S for the flick.
        1 => {
            let (turn, radius) = (side * dice.pick(&[70.0, 90.0]), dice.pick(&[75.0, 90.0]));
            vec![wide, sweep(turn, radius, 1.4), Straight(20.0), sweep(-turn, radius, 1.5), straight]
        }
        // A wide hairpin.
        2 => vec![straight, Wide(base + 3.5), sweep(side * dice.pick(&[150.0, 170.0]), dice.pick(&[52.0, 60.0]), 2.0), Wide(base), Straight(50.0)],
        // Two corners with short grass inside, for who dares.
        3 => {
            let turn = side * dice.pick(&[75.0, 90.0]);
            vec![
                wide,
                straight,
                Lawn(side * 23.0),
                sweep(turn, 78.0, 1.6),
                Straight(20.0),
                Lawn(side * -23.0),
                sweep(-turn, 78.0, 1.6),
                Lawn(0.0),
                Straight(40.0),
            ]
        }
        // A long slide on loose ground.
        4 => vec![On(loose), Wide(base.max(-3.0) + 4.0), Straight(30.0), sweep(side * dice.pick(&[100.0, 130.0]), 95.0, 1.6), Straight(30.0), On(Surface::Road), Wide(base), straight],
        // A thin lane.
        5 => vec![Wide(-6.5), Straight(50.0), sweep(side * dice.pick(&[30.0, 40.0]), 150.0, 1.2), Straight(60.0), wide, Straight(30.0)],
        // A rise, and fast bends on the way down.
        6 => {
            let climb = dice.pick(&[6.0, 9.0]);
            vec![wide, hill(90.0, climb), sweep(side * 60.0, 110.0, 1.4), hill(90.0, -climb), straight]
        }
        // Loose esses.
        7 => vec![On(loose), Wide(base + 1.0), Straight(30.0), sweep(side * 60.0, 100.0, 1.3), sweep(side * -60.0, 100.0, 1.3), On(Surface::Road), Wide(base), straight],
        8 => vec![Boost, Wide(-3.0), Boost, Straight(20.0), Loop { radius: 12.0, shift: side * 30.0 }, Straight(60.0), Wide(base)],
        9 => vec![Boost, Wide(-1.0), Straight(40.0), dice.pick(&[HOP, LEDGE]), Straight(80.0), Wide(base)],
        10 => vec![Straight(20.0), Wide(-6.0), Bridge { len: dice.pick(&[70.0, 90.0]), deep: 30.0 }, Straight(30.0), Wide(base)],
        // Around on a wall.
        11 => vec![
            Boost,
            Wide(-2.0),
            On(Surface::Deck),
            Straight(30.0),
            Wall { turn: side * dice.pick(&[130.0, 165.0]), radius: 58.0, bank: 78.0, climb: 0.0 },
            On(Surface::Road),
            Wide(base),
            Straight(60.0),
        ],
        // A bowl to climb.
        12 => vec![Wide(-1.0), Straight(30.0), dish(side * dice.pick(&[130.0, 160.0]), 56.0, 80.0, 0.0), Wide(base), straight],
        13 => vec![wide, Straight(30.0), Ford(dice.pick(&[60.0, 80.0])), straight],
        // Slippery esses.
        14 => {
            let turn = side * dice.pick(&[60.0, 80.0]);
            let slick = dice.pick(&[Surface::Ice, Surface::Wet]);
            vec![On(slick), Wide(6.0), Straight(30.0), sweep(turn, 120.0, 1.3), Straight(20.0), sweep(-turn, 120.0, 1.3), On(Surface::Road), Wide(base), straight]
        }
        15 => vec![
            Boost,
            Wide(-1.0),
            Straight(80.0),
            On(Surface::Deck),
            Straight(24.0),
            Corkscrew { len: 170.0, radius: side * 5.5 },
            On(Surface::Road),
            Wide(base),
            Straight(70.0),
        ],
        _ => vec![Boost, Wide(-1.0), Straight(20.0), Pipe { len: dice.pick(&[140.0, 180.0]), high: 80.0, climb: 5.0 }, Wide(base), straight],
    }
}
