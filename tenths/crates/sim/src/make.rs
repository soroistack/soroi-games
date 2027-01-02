//! What sets the cars apart when they drive. The first four are all the usual one: its numbers are the constants the
//! rules were made with, so old runs stay as they are.

use serde::{Deserialize, Serialize};
use crate::car::{GRIP, STEER_GRIP, TIGHTEST};
use crate::track::Track;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Make {
    #[default]
    Usual,
    /// Light and nervous.
    Wasp,
    /// Heavy, with a lot of power.
    Bison,
    /// At home on ice and gravel.
    Lynx,
    /// Glides over jumps.
    Kite,
}

/// Units as in `car.rs`.
pub struct Nature {
    pub top: f64,
    pub power: f64,
    pub pull: f64,
    pub brake: f64,
    pub steer_grip: f64,
    pub grip: f64,
    pub tightest: f64,
    /// How quickly the wheels turn in.
    pub hands: f64,
    /// Radians per second the nose settles on the line it is steered to, times `e`.
    pub settle: f64,
    pub slide_grip: f64,
    pub slide_drag: f64,
    /// The angle from which it slides by itself, and how fast the brake lets the tyres go.
    pub break_away: f64,
    pub let_go: f64,
    /// The land beside the road.
    pub soft_drag: f64,
    pub soft_slip: f64,
    pub ice_grip: f64,
    pub ice_pull: f64,
    /// Spikes in the tyres: ice is a road like any other, only with less grip.
    pub studs: bool,
    /// The share of what standing water and the weather take away that it feels.
    pub wet: f64,
    /// The most the wings carry with the gas on, and how much per metre a second squared.
    pub lift: f64,
    pub wings: f64,
    /// Radians per second it turns in the air at full lock, and how hard it pulls to that side.
    pub air_turn: f64,
    pub air_pull: f64,
    /// How hard a wall rubs its speed off.
    pub rub: f64,
}

pub const USUAL: Nature = Nature {
    top: 72.0,
    power: 440.0,
    pull: 19.0,
    brake: 27.0,
    steer_grip: STEER_GRIP,
    grip: GRIP,
    tightest: TIGHTEST,
    hands: 1.0,
    settle: 14.0,
    slide_grip: 66.0,
    slide_drag: 17.0,
    break_away: 0.35,
    let_go: 3.8,
    soft_drag: 0.42,
    soft_slip: 0.45,
    ice_grip: 0.42,
    ice_pull: 0.62,
    studs: false,
    wet: 1.0,
    lift: 0.0,
    wings: 0.0,
    air_turn: 0.9,
    air_pull: 0.0,
    rub: 0.25,
};

const WASP: Nature = Nature {
    top: 66.0,
    power: 520.0,
    pull: 27.0,
    brake: 32.0,
    steer_grip: 74.0,
    grip: 88.0,
    tightest: 5.6,
    hands: 1.55,
    settle: 19.0,
    slide_grip: 62.0,
    slide_drag: 19.0,
    break_away: 0.20,
    let_go: 5.5,
    ice_grip: 0.36,
    wet: 1.12,
    air_turn: 1.3,
    rub: 0.38,
    ..USUAL
};

const BISON: Nature = Nature {
    top: 82.0,
    power: 690.0,
    pull: 20.0,
    brake: 20.0,
    steer_grip: 53.0,
    grip: 78.0,
    tightest: 9.0,
    hands: 0.95,
    settle: 11.0,
    slide_grip: 64.0,
    slide_drag: 13.0,
    break_away: 0.42,
    let_go: 2.8,
    soft_drag: 0.34,
    ice_pull: 0.50,
    air_turn: 0.5,
    rub: 0.10,
    ..USUAL
};

const LYNX: Nature = Nature {
    top: 69.0,
    power: 430.0,
    pull: 21.0,
    steer_grip: 60.0,
    grip: 82.0,
    tightest: 6.4,
    hands: 1.1,
    slide_grip: 72.0,
    slide_drag: 13.0,
    soft_drag: 0.10,
    soft_slip: 0.10,
    ice_grip: 0.76,
    ice_pull: 0.94,
    studs: true,
    wet: 0.35,
    ..USUAL
};

const KITE: Nature = Nature {
    top: 76.0,
    power: 430.0,
    pull: 16.5,
    brake: 23.0,
    steer_grip: 58.0,
    tightest: 7.6,
    hands: 0.9,
    settle: 12.0,
    ice_grip: 0.38,
    lift: 14.0,
    wings: 0.0058,
    air_turn: 1.3,
    air_pull: 13.0,
    ..USUAL
};

impl Make {
    pub const ALL: [Make; 5] = [Make::Usual, Make::Wasp, Make::Bison, Make::Lynx, Make::Kite];

    /// The nth car in the garage.
    pub fn of(car: usize) -> Make {
        match car {
            4 => Make::Wasp,
            5 => Make::Bison,
            6 => Make::Lynx,
            7 => Make::Kite,
            _ => Make::Usual,
        }
    }

    pub fn nature(self) -> &'static Nature {
        match self {
            Make::Usual => &USUAL,
            Make::Wasp => &WASP,
            Make::Bison => &BISON,
            Make::Lynx => &LYNX,
            Make::Kite => &KITE,
        }
    }

    /// The name in the files of runs.
    pub fn tag(self) -> &'static str {
        match self {
            Make::Usual => "usual",
            Make::Wasp => "wasp",
            Make::Bison => "bison",
            Make::Lynx => "lynx",
            Make::Kite => "kite",
        }
    }
}

impl Track {
    /// The same road for another car. Its runs do not count for the usual one.
    pub fn for_make(&self, make: Make) -> Track {
        let mut track = self.clone();
        track.make = make;
        if make != Make::Usual {
            track.id = format!("{}~{}", self.id, make.tag());
        }
        track
    }
}
