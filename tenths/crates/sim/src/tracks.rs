//! The hand-made tracks.

use crate::ground::Land;
use crate::track::{Block, Block::*, Plan, Track};

pub const fn right(turn: f64, radius: f64) -> Block {
    Curve {
        turn,
        radius,
        bank: 0.0,
        climb: 0.0,
    }
}

pub const fn left(turn: f64, radius: f64) -> Block {
    right(-turn, radius)
}

pub const fn hill(len: f64, climb: f64) -> Block {
    Slope { len, climb }
}

/// Clears at about 110 km/h and still lands well at 200.
pub const HOP: Block = Jump {
    ramp: 22.0,
    lift: 2.2,
    gap: 24.0,
    land: 45.0,
    fall: 2.0,
    level: -2.0,
};
/// Off a ledge, down to a lower road.
pub const LEDGE: Block = Jump {
    ramp: 8.0,
    lift: 0.3,
    gap: 24.0,
    land: 40.0,
    fall: 2.0,
    level: -7.0,
};

/// Wide, walled and quick: a bit of everything, without punishment.
const LOW_TIDE: &[Block] = &[
    Straight(50.0),
    right(60.0, 80.0),
    Straight(40.0),
    left(90.0, 60.0),
    Checkpoint,
    Boost,
    hill(70.0, 7.0),
    Straight(20.0),
    left(90.0, 50.0),
    hill(70.0, -7.0),
    Checkpoint,
    Curve {
        turn: 90.0,
        radius: 60.0,
        bank: 14.0,
        climb: 0.0,
    },
    Straight(30.0),
    left(60.0, 70.0),
    Boost,
    Straight(30.0),
];

/// Hairpins up a cliff: braking and sliding.
const SWITCHBACK: &[Block] = &[
    Straight(50.0),
    Curve {
        turn: 180.0,
        radius: 24.0,
        bank: 0.0,
        climb: 4.0,
    },
    Straight(60.0),
    Curve {
        turn: -180.0,
        radius: 20.0,
        bank: 0.0,
        climb: 4.0,
    },
    Straight(40.0),
    Checkpoint,
    hill(70.0, 6.0),
    left(90.0, 26.0),
    Straight(50.0),
    right(90.0, 30.0),
    left(90.0, 24.0),
    Checkpoint,
    left(90.0, 30.0),
    Straight(30.0),
    right(180.0, 22.0),
    Straight(50.0),
    left(60.0, 40.0),
    right(60.0, 40.0),
    Checkpoint,
    left(150.0, 22.0),
    hill(80.0, -8.0),
];

/// Jumps, one after another.
const GULL_HOPS: &[Block] = &[
    Straight(20.0),
    Boost,
    HOP,
    Straight(40.0),
    right(90.0, 45.0),
    Checkpoint,
    hill(60.0, 9.0),
    Straight(15.0),
    LEDGE,
    Straight(25.0),
    right(90.0, 45.0),
    hill(50.0, 6.0),
    Boost,
    HOP,
    HOP,
    Checkpoint,
    left(90.0, 40.0),
    hill(60.0, 10.0),
    left(60.0, 50.0),
    Straight(60.0),
    Boost,
    Jump {
        ramp: 30.0,
        lift: 5.0,
        gap: 46.0,
        land: 70.0,
        fall: 6.0,
        level: -9.0,
    },
    Straight(50.0),
];

/// Steep banked corners, almost never off the gas.
const THE_BOWL: &[Block] = &[
    Boost,
    Straight(20.0),
    Curve {
        turn: 270.0,
        radius: 60.0,
        bank: 38.0,
        climb: 14.0,
    },
    Straight(40.0),
    Checkpoint,
    Curve {
        turn: -180.0,
        radius: 45.0,
        bank: 45.0,
        climb: 0.0,
    },
    Boost,
    hill(90.0, -10.0),
    Curve {
        turn: -90.0,
        radius: 70.0,
        bank: 30.0,
        climb: 0.0,
    },
    Checkpoint,
    Curve {
        turn: 60.0,
        radius: 75.0,
        bank: 15.0,
        climb: 0.0,
    },
    Curve {
        turn: -60.0,
        radius: 75.0,
        bank: 15.0,
        climb: 0.0,
    },
    Boost,
    Curve {
        turn: 270.0,
        radius: 55.0,
        bank: 46.0,
        climb: 16.0,
    },
    Checkpoint,
    Straight(50.0),
    Curve {
        turn: 90.0,
        radius: 60.0,
        bank: 30.0,
        climb: 0.0,
    },
];

/// All of it, with a loop.
const FULL_CIRCLE: &[Block] = &[
    Straight(20.0),
    Boost,
    Boost,
    Loop {
        radius: 11.0,
        shift: 19.0,
    },
    Straight(30.0),
    Checkpoint,
    right(90.0, 45.0),
    Straight(30.0),
    left(90.0, 24.0),
    Straight(40.0),
    HOP,
    Straight(20.0),
    Checkpoint,
    Curve {
        turn: -90.0,
        radius: 45.0,
        bank: 30.0,
        climb: 6.0,
    },
    Narrow(90.0),
    Curve {
        turn: -90.0,
        radius: 40.0,
        bank: 20.0,
        climb: 0.0,
    },
    Straight(30.0),
    Boost,
    LEDGE,
    Straight(20.0),
    Checkpoint,
    right(60.0, 30.0),
    left(150.0, 24.0),
    right(90.0, 24.0),
    Straight(40.0),
];

/// A long way over a gorge.
const FAR: Block = Jump {
    ramp: 30.0,
    lift: 5.0,
    gap: 46.0,
    land: 70.0,
    fall: 6.0,
    level: -9.0,
};

const fn bank(turn: f64, radius: f64, bank: f64, climb: f64) -> Block {
    Curve { turn, radius, bank, climb }
}

/// Up a mountain in the snow, and down again much faster.
const FIRST_SNOW: &[Block] = &[
    Straight(40.0),
    bank(180.0, 48.0, 24.0, 12.0),
    hill(80.0, 9.0),
    left(90.0, 45.0),
    Straight(30.0),
    Checkpoint,
    bank(-150.0, 40.0, 28.0, 10.0),
    Boost,
    Straight(30.0),
    HOP,
    right(60.0, 60.0),
    Straight(30.0),
    Checkpoint,
    hill(120.0, -13.0),
    right(50.0, 50.0),
    left(50.0, 50.0),
    hill(90.0, -8.0),
    bank(120.0, 42.0, 20.0, 0.0),
    Checkpoint,
    Boost,
    FAR,
    Straight(60.0),
    left(90.0, 40.0),
    Straight(30.0),
];

/// Flat out through the desert, from one rock to the next.
const RED_MILE: &[Block] = &[
    Boost,
    Straight(30.0),
    HOP,
    Straight(20.0),
    right(45.0, 80.0),
    hill(70.0, 9.0),
    Checkpoint,
    bank(-120.0, 60.0, 32.0, 6.0),
    Boost,
    FAR,
    Straight(40.0),
    right(90.0, 50.0),
    Narrow(90.0),
    Checkpoint,
    left(75.0, 45.0),
    hill(70.0, 10.0),
    Boost,
    HOP,
    HOP,
    Straight(30.0),
    bank(-135.0, 50.0, 36.0, 0.0),
    Checkpoint,
    hill(60.0, 8.0),
    LEDGE,
    Straight(20.0),
    right(60.0, 55.0),
    left(60.0, 55.0),
    Boost,
    Straight(40.0),
];

/// Tight streets, a flyover and a loop between the towers.
const NIGHT_SHIFT: &[Block] = &[
    Straight(50.0),
    right(90.0, 26.0),
    Straight(40.0),
    left(90.0, 26.0),
    Straight(20.0),
    Checkpoint,
    hill(58.0, 11.0),
    bank(-270.0, 48.0, 26.0, 6.0),
    Straight(60.0),
    hill(90.0, -13.0),
    Checkpoint,
    right(90.0, 30.0),
    left(90.0, 30.0),
    Boost,
    Boost,
    Loop { radius: 11.0, shift: 19.0 },
    Straight(40.0),
    Checkpoint,
    right(180.0, 24.0),
    Straight(50.0),
    left(90.0, 28.0),
    Boost,
    HOP,
    Straight(30.0),
];

pub const COUNT: usize = 8;

pub fn build(index: usize) -> Track {
    // The seed also picks the light.
    let (id, name, seed, land, rails, blocks) = [
        ("low-tide", "Low Tide", 1, Land::Coast, true, LOW_TIDE),
        ("switchback", "Switchback", 7, Land::Alps, false, SWITCHBACK),
        ("gull-hops", "Gull Hops", 10, Land::Canyon, false, GULL_HOPS),
        ("the-bowl", "The Bowl", 4, Land::City, false, THE_BOWL),
        ("full-circle", "Full Circle", 8, Land::Autumn, false, FULL_CIRCLE),
        ("first-snow", "First Snow", 11, Land::Winter, false, FIRST_SNOW),
        ("red-mile", "Red Mile", 12, Land::Canyon, false, RED_MILE),
        ("night-shift", "Night Shift", 14, Land::City, false, NIGHT_SHIFT),
    ][index];
    let mut track = Track::build(Plan { id, name, seed, land, rails, blocks });
    track.settle();
    track
}
