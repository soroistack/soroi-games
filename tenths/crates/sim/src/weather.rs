//! The weather of a race. It follows only from its kind, the track and the step, so a replay and a ghost meet the same
//! rain in the same corner. A track without one drives as it always did.

use glam::{DVec2, DVec3};
use serde::{Deserialize, Serialize};

use crate::bot::racing_line;
use crate::car::HZ;
use crate::ground::noise;
use crate::math::{Dice, cos, exp, sin, smooth};
use crate::track::{Node, Surface, Track};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Weather {
    Clear,
    Clouds,
    /// Comes in after the start, and the road dries again.
    Shower,
    Rain,
    Storm,
    Fog,
    Snow,
    Wind,
}

/// What it is like at one step. Everything goes from 0 to 1.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Skies {
    pub rain: f64,
    pub snow: f64,
    /// How wet the road is, how full its puddles are, and how far the tyres have dried their line.
    pub film: f64,
    pub fill: f64,
    pub dry: f64,
    /// Snow that lies on the road.
    pub cover: f64,
    /// Clouds in front of the sun.
    pub gloom: f64,
    pub fog: f64,
    /// Which way the air goes, and how hard.
    pub wind: DVec3,
}

/// One flash of a storm.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Bolt {
    /// Seconds since the start.
    pub at: f64,
    pub yaw: f64,
    /// Metres away. The thunder needs a second for 340 of them.
    pub far: f64,
    pub seed: u64,
}

/// Seconds from one shower to the next.
const ROUND: f64 = 78.0;
/// A shower: the rain starts, falls hard, gets weaker and is over.
const FALLS: [f64; 4] = [5.0, 8.5, 19.0, 23.0];
/// Seconds that have one flash each.
const FLASH: f64 = 6.5;

/// Grip on a wet road and in a puddle, slow and fast, and the speeds that means.
const WET: (f64, f64) = (0.80, 0.55);
const POOL: (f64, f64) = (0.86, 0.34);
const QUICK: (f64, f64) = (22.0, 58.0);
const WET_PULL: f64 = 0.72;
const POOL_PULL: f64 = 0.60;
const SNOW_GRIP: f64 = 0.56;
const SNOW_PULL: f64 = 0.62;

impl Weather {
    pub const ALL: [Weather; 8] = [
        Weather::Clear,
        Weather::Clouds,
        Weather::Shower,
        Weather::Rain,
        Weather::Storm,
        Weather::Fog,
        Weather::Snow,
        Weather::Wind,
    ];

    /// How the files name it.
    pub fn tag(self) -> &'static str {
        match self {
            Weather::Clear => "clear",
            Weather::Clouds => "clouds",
            Weather::Shower => "shower",
            Weather::Rain => "rain",
            Weather::Storm => "storm",
            Weather::Fog => "fog",
            Weather::Snow => "snow",
            Weather::Wind => "wind",
        }
    }

    /// Whether the car drives differently in it. In the others a run counts for the usual road.
    pub fn is_felt(self) -> bool {
        !matches!(self, Weather::Clear | Weather::Clouds | Weather::Fog)
    }

    pub fn at(self, seed: u64, tick: f64) -> Skies {
        let t = tick / HZ as f64;
        let turn = (seed % 628) as f64 / 100.0;
        let blow = |hard: f64| {
            let gust = 0.62 + 0.22 * sin(t * 0.9 + turn) + 0.16 * sin(t * 2.3 + turn * 3.0);
            let yaw = turn + 0.25 * sin(t * 0.21);
            DVec3::new(cos(yaw), 0.0, sin(yaw)) * (hard * gust)
        };
        match self {
            Weather::Clear => Skies { wind: blow(0.05), ..Skies::default() },
            Weather::Clouds => Skies { gloom: 0.48 + 0.24 * sin(t * 0.13 + turn), wind: blow(0.2), ..Skies::default() },
            Weather::Shower => {
                let t = t % ROUND;
                let [on, full, less, off] = FALLS;
                let rain = smooth((t - on) / (full - on)) * (1.0 - smooth((t - less) / (off - less)));
                Skies {
                    rain: rain * 0.8,
                    film: smooth((t - on - 0.5) / 6.0) * (1.0 - smooth((t - off - 2.0) / 30.0)),
                    fill: 0.62 * smooth((t - on - 2.5) / 9.0) * (1.0 - smooth((t - off - 3.0) / 38.0)),
                    dry: smooth((t - off + 1.0) / 9.0) * (1.0 - smooth((t - 66.0) / 8.0)),
                    gloom: 0.30 + 0.66 * smooth(t / 5.0) * (1.0 - smooth((t - 15.0) / 13.0)),
                    wind: blow(0.25 + 0.25 * rain),
                    ..Skies::default()
                }
            }
            Weather::Rain => Skies {
                rain: 0.46 + 0.10 * sin(t * 0.31 + turn),
                film: 0.90,
                fill: 0.55,
                dry: 0.30,
                gloom: 0.90,
                fog: 0.14,
                wind: blow(0.22),
                ..Skies::default()
            },
            Weather::Storm => Skies {
                rain: 0.90 + 0.10 * sin(t * 0.5 + turn),
                film: 1.0,
                fill: 0.85,
                gloom: 1.0,
                fog: 0.22,
                wind: blow(0.72),
                ..Skies::default()
            },
            Weather::Fog => Skies { gloom: 0.48, fog: 0.85 + 0.15 * sin(t * 0.17 + turn), wind: blow(0.06), ..Skies::default() },
            Weather::Snow => Skies {
                snow: 0.85,
                cover: 0.45 + 0.45 * smooth(t / 80.0),
                dry: 0.55,
                gloom: 0.85,
                fog: 0.24,
                wind: blow(0.24),
                ..Skies::default()
            },
            Weather::Wind => Skies { gloom: 0.28 + 0.22 * sin(t * 0.4 + turn), wind: blow(1.0), ..Skies::default() },
        }
    }

    /// The flashes that light the sky or roll as thunder around this second.
    pub fn bolts(self, seed: u64, second: f64) -> impl Iterator<Item = Bolt> {
        let now = (second / FLASH).floor() as i64;
        let from = if self == Weather::Storm { (now - 2).max(0) } else { now + 1 };
        (from..=now).map(move |k| {
            let mut dice = Dice(seed ^ (k as u64 + 7).wrapping_mul(0x9e37_79b9));
            Bolt { at: (k as f64 + 0.15 + 0.7 * dice.share()) * FLASH, yaw: dice.share() * std::f64::consts::TAU, far: 350.0 + 2100.0 * dice.share() * dice.share(), seed: dice.next() }
        })
    }
}

impl Skies {
    /// The share of grip and of the pull of motor and brakes that is left on a road with this much of a dip in it and
    /// this much of the line that all tyres take, and how wet it is and how deep the water.
    pub fn hold(&self, (dip, line): (f64, f64), speed: f64) -> (f64, f64, f64, f64) {
        let fast = ((speed - QUICK.0) / (QUICK.1 - QUICK.0)).clamp(0.0, 1.0);
        let mix = |a: f64, b: f64, t: f64| a + (b - a) * t;
        let gone = self.dry * line;
        let wet = self.film * (1.0 - 0.94 * gone);
        let pool = pool(dip, self.fill) * (1.0 - 0.5 * gone);
        let mut grip = mix(1.0, mix(WET.0, WET.1, fast), wet);
        let mut pull = mix(1.0, WET_PULL, wet);
        grip = mix(grip, mix(POOL.0, POOL.1, fast), pool);
        pull = mix(pull, POOL_PULL, pool);
        let snow = self.cover * (1.0 - 0.8 * gone);
        (grip * mix(1.0, SNOW_GRIP, snow), pull * mix(1.0, SNOW_PULL, snow), wet, pool)
    }
}

/// How deep the water stands: a dip fills from its lowest place. The shader of the road does the same.
fn pool(dip: f64, fill: f64) -> f64 {
    if fill <= 0.0 { 0.0 } else { smooth((dip - (1.0 - 0.55 * fill)) / 0.12) }
}

/// Where water stands and where tyres run, for each node of the road.
#[derive(Clone, Serialize, Deserialize)]
pub struct Chart {
    /// Dip and line of each cell, from left to right, node after node.
    pub cells: Vec<[u8; 2]>,
}

impl Chart {
    /// Cells across the road, and how many metres each is wide.
    pub const WIDE: usize = 64;
    pub const CELL: f64 = 0.5;

    pub fn new(track: &Track) -> Chart {
        let nodes = &track.nodes;
        let mut line = racing_line(&track.unrolled(2), 0.6);
        if track.laps > 0 {
            // The second time around knows where it came from.
            line.rotate_left(track.round());
        }
        let mut cells = Vec::with_capacity(nodes.len() * Chart::WIDE);
        let mut far = 0.0;
        for (i, n) in nodes.iter().enumerate() {
            far += if i > 0 { n.pos.distance(nodes[i - 1].pos) } else { 0.0 };
            let around = |by: isize| nodes[(i as isize + by).clamp(0, nodes.len() as isize - 1) as usize].pos.y;
            let sag = ((around(-20) + around(20)) / 2.0 - n.pos.y).clamp(0.0, 0.5);
            // Water runs off a slope.
            let flat = (1.0 - smooth((n.fwd.y.abs() - 0.03) / 0.08)) * (1.0 - smooth((n.right().y.abs() - 0.03) / 0.08));
            let zone = noise(DVec2::new(far / 46.0, 0.5), track.seed + 3) - 0.5;
            let off = (line[i] - n.pos).dot(n.right());
            for c in 0..Chart::WIDE {
                let x = (c as f64 + 0.5 - Chart::WIDE as f64 / 2.0) * Chart::CELL;
                let spot = 0.64 * noise(DVec2::new(far / 10.0, x / 2.9), track.seed + 11) + 0.36 * noise(DVec2::new(far / 3.9, x / 1.6), track.seed + 17);
                let gutter = smooth((x.abs() - n.half + 3.2) / 3.0) * 0.12;
                let dip = ((spot - 0.5) * 2.1 + 0.24 + gutter + sag * 0.6 + zone * 0.55) * flat;
                let dip = if n.road && n.skin == Surface::Road && n.dish == [0.0; 2] && n.yard.is_none() { dip } else { 0.0 };
                let tyre = ((x - off).abs() - 0.82) / 0.62;
                let line = exp(-tyre * tyre).max(if (x - off).abs() < 0.82 { 0.62 } else { 0.0 });
                cells.push([dip, line].map(|v| (v.clamp(0.0, 1.0) * 255.0).round() as u8));
            }
        }
        Chart { cells }
    }

    /// Dip and line at a place on the road.
    pub fn look(&self, node: usize, n: &Node, p: DVec3) -> (f64, f64) {
        let x = (p - n.pos).dot(n.right()) / Chart::CELL + Chart::WIDE as f64 / 2.0 - 0.5;
        let x = x.clamp(0.0, Chart::WIDE as f64 - 1.001);
        let (at, t) = (x as usize, x.fract());
        let row = &self.cells[node * Chart::WIDE..][..Chart::WIDE];
        let mix = |k: usize| (row[at][k] as f64 * (1.0 - t) + row[at + 1][k] as f64 * t) / 255.0;
        (mix(0), mix(1))
    }
}

impl Track {
    /// The same road in other weather. If the car feels it, the road has its own name, so its times and ghosts stay apart.
    pub fn in_weather(&self, weather: Weather) -> Track {
        let mut track = self.clone();
        track.id = self.base().into();
        if weather.is_felt() {
            track.id += &format!("~{}", weather.tag());
        }
        track.set_weather(Some(weather));
        track
    }

    pub fn set_weather(&mut self, weather: Option<Weather>) {
        self.weather = weather;
        self.chart = weather.map(|_| Chart::new(self));
    }

    /// The name of the road, whatever the weather.
    pub fn base(&self) -> &str {
        self.id.split('~').next().unwrap_or(&self.id)
    }

    pub fn skies(&self, tick: f64) -> Skies {
        self.weather.map_or(Skies::default(), |w| w.at(self.seed, tick))
    }

    /// The node next to a place, for something that moves on from node `from`.
    pub fn node_near(&self, p: DVec3, from: usize) -> usize {
        let far = |i: usize| self.nodes[i].pos.distance_squared(p);
        let beside = |i: usize| far(i) < (self.nodes[i].half + 18.0).powi(2);
        let last = self.nodes.len() - 1;
        if self.laps > 0 && (from < 6 || from + 8 > last) {
            let near = (0..15).map(|k| (from + last + k - 6) % last).min_by(|&a, &b| far(a).total_cmp(&far(b))).unwrap_or(from);
            if beside(near) {
                return near;
            }
        }
        let near = |a: usize, b: usize| (a..=b).min_by(|&a, &b| far(a).total_cmp(&far(b))).unwrap_or(a);
        let from = from.min(last);
        let at = near(from.saturating_sub(6), (from + 8).min(last));
        if beside(at) { at } else { near(0, last) }
    }
}
