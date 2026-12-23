//! The track of the day: made from the date alone, so everyone gets the same one.

use crate::bot;
use crate::run::Run;
use crate::track::{Block, Block::*, Plan, Track};
use crate::tracks::{HOP, LEDGE, hill, left, right};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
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

/// SplitMix64: small, and the same everywhere.
struct Dice(u64);

impl Dice {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        z ^ (z >> 31)
    }

    fn pick<T: Copy>(&mut self, from: &[T]) -> T {
        from[(self.next() % from.len() as u64) as usize]
    }
}

/// The day's track and the auto driver's run on it. Tracks that run into themselves, that the auto driver cannot
/// finish or that are too short or long are thrown away, always in the same order.
pub fn build(date: Date) -> (Track, Run) {
    let seed = (date.year * 372 + date.month as i64 * 31 + date.day as i64) as u64;
    let mut dice = Dice(seed);
    loop {
        let blocks = draw(&mut dice);
        let track = lay(date, seed, &blocks);
        if track.clash().is_some() {
            continue;
        }
        if let Some(run) = bot::best(&track).filter(|r| (19_000..40_000).contains(&r.time)) {
            return (track, run);
        }
    }
}

fn lay(date: Date, seed: u64, blocks: &[Block]) -> Track {
    Track::build(Plan {
        id: &date.id(),
        name: &date.name(),
        seed,
        rails: false,
        blocks,
    })
}

fn draw(dice: &mut Dice) -> Vec<Block> {
    let mut blocks = vec![Straight(dice.pick(&[20.0, 40.0]))];
    let parts = dice.pick(&[8, 9, 10]);
    let mut kinds_used = Vec::new();
    for part in 0..parts {
        // Room for a phrase is tried before it is kept, so few whole tracks go to waste.
        for _ in 0..12 {
            let kind = dice.next() % 8;
            // Show pieces come once, and nothing comes twice in a row.
            if kinds_used.last() == Some(&kind)
                || (matches!(kind, 5 | 6) && kinds_used.contains(&kind))
            {
                continue;
            }
            let mut longer = blocks.clone();
            longer.extend(phrase(kind, dice));
            if part % 3 == 2 {
                longer.push(Checkpoint);
            }
            let track = lay(Date::from_days(0), 0, &longer);
            if track.clash().is_none() {
                blocks = longer;
                kinds_used.push(kind);
                break;
            }
        }
    }
    blocks
}

/// A few blocks that drive well together.
fn phrase(kind: u64, dice: &mut Dice) -> Vec<Block> {
    let side = dice.pick(&[-1.0, 1.0]);
    let straight = Straight(dice.pick(&[20.0, 35.0, 50.0]));
    match kind {
        // A flowing corner.
        0 => vec![
            right(
                side * dice.pick(&[60.0, 90.0, 120.0]),
                dice.pick(&[45.0, 60.0, 75.0]),
            ),
            straight,
        ],
        // Esses.
        1 => {
            let (turn, radius) = (side * dice.pick(&[45.0, 60.0]), dice.pick(&[35.0, 45.0]));
            vec![right(turn, radius), left(turn, radius), straight]
        }
        // A hairpin after a straight.
        2 => vec![
            straight,
            right(
                side * dice.pick(&[150.0, 180.0]),
                dice.pick(&[22.0, 26.0, 30.0]),
            ),
            Straight(20.0),
        ],
        // A steep banked corner at speed.
        3 => {
            let (radius, bank) = (dice.pick(&[45.0, 55.0]), dice.pick(&[30.0, 40.0]));
            let climb = dice.pick(&[0.0, 6.0]);
            vec![
                Boost,
                Curve {
                    turn: side * dice.pick(&[90.0, 180.0]),
                    radius,
                    bank,
                    climb,
                },
                straight,
            ]
        }
        // Over a hill.
        4 => {
            let climb = dice.pick(&[6.0, 9.0]);
            vec![
                hill(65.0, climb),
                hill(75.0, -climb),
                right(side * 45.0, 60.0),
            ]
        }
        5 => vec![
            Straight(15.0),
            Boost,
            Boost,
            Loop {
                radius: 11.0,
                shift: side * 19.0,
            },
            Straight(40.0),
        ],
        6 => vec![Narrow(dice.pick(&[70.0, 100.0])), right(side * 60.0, 45.0)],
        // Jumps need a climb first, or the track ends up in the sea.
        _ => {
            let jump = dice.pick(&[HOP, LEDGE]);
            vec![hill(60.0, 7.0), Boost, jump, Straight(45.0)]
        }
    }
}
