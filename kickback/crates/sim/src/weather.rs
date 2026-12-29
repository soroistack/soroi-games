//! The weather. It follows the server clock, so every player sees the same sky and the same rain fills the ditches.
//! Each biome has its own kinds of weather and changes on its own, and the weather blends where the biomes do.
//! New weather comes as a front that crosses the map with the wind, from left to right. The teams swap sides at half
//! time, so nobody always gets it first.

use glam::Vec2;

use crate::biome::{self, Biome};
use crate::map::Map;
use crate::place::Place;
use crate::{DT, World};

/// Seconds one kind of weather lasts.
const SPELL: f32 = 150.0;
/// Seconds it takes to turn into the next kind, once the front is there.
const CHANGE: f32 = 9.0;
/// Seconds a front takes from one end of the map to the other.
const CROSSING: f32 = 50.0;
/// How long before it arrives a front can be seen and told.
pub const WARNING: f32 = 22.0;
/// How long after that its clouds still stand in the sky.
pub const PASSED: f32 = 70.0;
/// How far back the ground remembers rain and snow, in steps this long.
const MEMORY: f32 = 15.0;
const MEMORIES: usize = 16;
/// Wet ground dries and new snow settles over about this long.
const DRIES: f32 = 60.0;
const SETTLES: f32 = 150.0;
/// The most that rain-soaked earth and fresh snow slow a run.
const MUD_SLOWS: f32 = 0.18;
const SNOW_SLOWS: f32 = 0.12;
/// How far a bot sees at night, as a share of the day.
const NIGHT_EYES: f32 = 0.72;
/// Lightning may strike in each slot this long.
const BOLT_SLOT: f32 = 0.5;
/// A bolt this far away lights the sky a third as much.
const FLASH_REACH: f32 = 3000.0;

/// The weather now, all values 0..1. It follows the server clock, so every player sees the same sky.
#[derive(Default, Clone, Copy, PartialEq, Debug)]
pub struct Weather {
    pub rain: f32,
    pub snow: f32,
    /// Dust blown along the ground.
    pub dust: f32,
    pub fog: f32,
    /// Dark clouds over the sun.
    pub gloom: f32,
    pub wind: f32,
    /// How often lightning strikes.
    pub storm: f32,
    /// Lightning on screen now.
    pub flash: f32,
    /// The slot number of the latest bolt, so audio plays each thunder once.
    pub bolt: u64,
    /// World x of the latest bolt.
    pub bolt_x: f32,
}

impl Weather {
    /// Share of the normal sight range left in fog, rain, snow and dust.
    pub fn visibility(&self) -> f32 {
        (1.0 - 0.7 * self.fog - 0.2 * self.rain - 0.22 * self.snow - 0.3 * self.dust).max(0.35)
    }

    /// Share of the normal distance at which a gun or a step is heard. Rain drums it out, wind blows it away.
    pub fn hearing(&self) -> f32 {
        1.0 - 0.4 * self.rain - 0.15 * self.snow - 0.3 * (self.wind - 0.4).max(0.0)
    }

    /// How much there is to tell about it. Clear sky is 0.
    pub fn harsh(&self) -> f32 {
        (self.rain + self.snow + self.dust + self.fog).min(1.0)
    }

    /// The same air with nothing falling and no fog.
    fn clear(self) -> Weather {
        kind(0.0, 0.0, 0.0, if self.wind > 0.3 { 0.3 } else { self.wind }, 0.0)
    }

    /// The weathers mixed by their shares, without lightning.
    fn mix<const N: usize>(parts: [(Weather, f32); N]) -> Weather {
        let sum = |f: fn(&Weather) -> f32| parts.iter().map(|(w, k)| f(w) * k).sum::<f32>();
        Weather {
            rain: sum(|w| w.rain),
            snow: sum(|w| w.snow),
            dust: sum(|w| w.dust),
            fog: sum(|w| w.fog),
            gloom: sum(|w| w.gloom),
            wind: sum(|w| w.wind),
            storm: sum(|w| w.storm),
            ..Weather::default()
        }
    }
}

/// `fall` is rain here. `of` turns it into snow in winter and blown dust on the steppe.
const fn kind(fall: f32, fog: f32, gloom: f32, wind: f32, storm: f32) -> Weather {
    Weather { rain: fall, snow: 0.0, dust: 0.0, fog, gloom, wind, storm, flash: 0.0, bolt: 0, bolt_x: 0.0 }
}

/// The kinds of weather of each biome. Clear sky comes up most often, so rain does not set in for long.
/// Kept mild: thick fog and dark storms were hard on the eyes.
const AUTUMN: [Weather; 8] = [
    kind(0.0, 0.0, 0.0, 0.2, 0.0),
    kind(0.0, 0.0, 0.0, 0.3, 0.0),
    kind(0.0, 0.05, 0.3, 0.4, 0.0),
    kind(0.45, 0.05, 0.35, 0.5, 0.0),
    kind(0.0, 0.0, 0.2, 0.6, 0.0),
    kind(0.7, 0.1, 0.55, 0.8, 1.0),
    kind(0.0, 0.6, 0.2, 0.05, 0.0),
    kind(0.15, 0.25, 0.3, 0.1, 0.0),
];
const WINTER: [Weather; 6] = [
    kind(0.0, 0.0, 0.05, 0.2, 0.0),
    kind(0.0, 0.1, 0.3, 0.3, 0.0),
    kind(0.4, 0.1, 0.3, 0.2, 0.0),
    kind(0.8, 0.25, 0.45, 0.9, 0.0),
    kind(0.2, 0.3, 0.2, 0.05, 0.0),
    kind(0.0, 0.0, 0.0, 0.1, 0.0),
];
/// Dry storms: lightning without rain.
const STEPPE: [Weather; 6] = [
    kind(0.0, 0.0, 0.0, 0.3, 0.0),
    kind(0.0, 0.0, 0.0, 0.5, 0.0),
    kind(0.0, 0.1, 0.0, 0.1, 0.0),
    kind(0.45, 0.05, 0.15, 0.8, 0.0),
    kind(0.8, 0.1, 0.3, 1.0, 0.0),
    kind(0.0, 0.0, 0.45, 0.7, 0.8),
];
/// Fog hangs over the marsh more often than not.
const MARSH: [Weather; 7] = [
    kind(0.0, 0.6, 0.15, 0.05, 0.0),
    kind(0.2, 0.3, 0.3, 0.1, 0.0),
    kind(0.0, 0.1, 0.05, 0.2, 0.0),
    kind(0.5, 0.1, 0.4, 0.5, 0.0),
    kind(0.7, 0.15, 0.55, 0.8, 1.0),
    kind(0.0, 0.2, 0.3, 0.3, 0.0),
    kind(0.0, 0.05, 0.0, 0.2, 0.0),
];

fn hash(n: u64) -> u64 {
    let mut x = n.wrapping_mul(0x9E37_79B9_7F4A_7C15) ^ 0xD1B5_4A32_D192_ED03;
    x ^= x >> 31;
    x = x.wrapping_mul(0xBF58_476D_1CE4_E5B9);
    x ^ (x >> 29)
}

fn unit(n: u64) -> f32 {
    (hash(n) >> 40) as f32 / (1u64 << 24) as f32
}

fn spell(seed: u64, b: Biome, i: u64) -> Weather {
    let kinds: &[Weather] = match b {
        Biome::Autumn => &AUTUMN,
        Biome::Winter => &WINTER,
        Biome::Steppe => &STEPPE,
        Biome::Marsh => &MARSH,
    };
    // Every match starts under a clear sky, and its first front brings something.
    if i == 0 {
        return kinds[0].clear();
    }
    let mut n = hash(i ^ ((b as u64) << 48) ^ hash(seed));
    if i == 1 {
        for _ in 0..32 {
            if kinds[(n % kinds.len() as u64) as usize].harsh() >= 0.3 {
                break;
            }
            n = hash(n);
        }
    }
    kinds[(n % kinds.len() as u64) as usize]
}

/// The weather of one biome on the map `seed` at `t` seconds of its own time, see `local`, without lightning.
pub fn of(seed: u64, b: Biome, t: f32) -> Weather {
    let i = (t / SPELL) as u64;
    let into = t - i as f32 * SPELL;
    let k = ((into - (SPELL - CHANGE)) / CHANGE).clamp(0.0, 1.0);
    let k = k * k * (3.0 - 2.0 * k);
    let mut w = Weather::mix([(spell(seed, b, i), 1.0 - k), (spell(seed, b, i + 1), k)]);
    match b {
        Biome::Winter => (w.snow, w.rain) = (w.rain, 0.0),
        Biome::Steppe => (w.dust, w.rain) = (w.rain, 0.0),
        Biome::Autumn | Biome::Marsh => {}
    }
    w
}

/// The clock of the weather at `x`. It runs late away from the left end, so each change crosses the map as a front.
fn local(map: &Map, t: f32, x: f32) -> f32 {
    (t - CROSSING * (x / map.width).clamp(0.0, 1.0)).max(0.0)
}

/// The weather at `x` on `map` at `t` seconds of server time, without lightning: the biomes there blended.
pub fn air(map: &Map, t: f32, x: f32) -> Weather {
    let (t, k) = (local(map, t, x), biome::band_weights(map, x));
    let [a, b, c] = biome::bands(map).map(|b| of(map.seed, b, t));
    Weather::mix([(a, k[0]), (b, k[1]), (c, k[2])])
}

/// The weather at `x` on `map` at `t` seconds of server time, with the latest lightning.
pub fn at(map: &Map, t: f32, x: f32) -> Weather {
    let mut w = air(map, t, x);
    // The newest of the last few slots that had a bolt. Bolts strike only where a storm is.
    let slot = (t / BOLT_SLOT) as u64;
    let bolt_x = |s: u64| unit(s ^ 0xABCD) * map.width;
    if let Some(s) = (slot.saturating_sub(6)..=slot).rev().find(|&s| unit(s) < 0.06 * air(map, t, bolt_x(s)).storm) {
        let age = t - s as f32 * BOLT_SLOT;
        w.bolt = s;
        w.bolt_x = bolt_x(s);
        // Two quick flickers, then it fades.
        let flicker = if (0.08..0.16).contains(&age) { 0.3 } else { 1.0 };
        w.flash = (-age * 6.0).exp() * flicker * (-(x - w.bolt_x).abs() / FLASH_REACH).exp();
    }
    w
}

/// A change of weather on its way over the map.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Front {
    /// Its leading edge. It starts out left of the map and leaves it on the right.
    pub x: f32,
    /// Seconds until it reaches where the caller asked, less than 0 once it is there.
    pub left: f32,
    /// What it brings there.
    pub to: Weather,
}

/// The front on its way to `x` or just past it, from `WARNING` seconds before it arrives.
pub fn front(map: &Map, t: f32, x: f32) -> Option<Front> {
    let share = (x / map.width).clamp(0.0, 1.0);
    let i = ((t + WARNING - CROSSING * share + CHANGE) / SPELL).floor();
    if i < 1.0 {
        return None;
    }
    let from = i * SPELL - CHANGE;
    let left = from + CROSSING * share - t;
    let k = biome::band_weights(map, x);
    let [a, b, c] = biome::bands(map).map(|b| of(map.seed, b, i * SPELL));
    (left > -PASSED).then_some(Front { x: (t - from) / CROSSING * map.width, left, to: Weather::mix([(a, k[0]), (b, k[1]), (c, k[2])]) })
}

/// What the weather left on the ground, 0..1.
#[derive(Default, Clone, Copy, PartialEq, Debug)]
pub struct Ground {
    /// Soaked by rain.
    pub wet: f32,
    /// Fresh snow, on top of what always lies in winter.
    pub snow: f32,
}

/// The ground at `x`. It remembers the last few minutes, so mud dries and tracks fill slowly.
pub fn ground(map: &Map, t: f32, x: f32) -> Ground {
    let (mut dry, mut bare) = (1.0, 1.0);
    for k in 0..MEMORIES {
        let age = k as f32 * MEMORY;
        if age > t {
            break;
        }
        let w = air(map, t - age, x);
        // The newest step grows in, so nothing jumps.
        dry *= 1.0 - 0.5 * w.rain * (-age / DRIES).exp();
        bare *= 1.0 - 0.3 * w.snow * (-age / SETTLES).exp();
    }
    Ground { wet: 1.0 - dry, snow: 1.0 - bare }
}

/// Seconds of server time.
fn now(world: &World) -> f32 {
    world.tick as f32 * DT
}

/// How hard the wind pushes smoke and grenades at `x`, to the right. None under a roof, and the farm and the training
/// ground have their own calm sky.
pub fn wind(world: &World, x: f32) -> f32 {
    if world.scripted() || world.map.indoors(x) { 0.0 } else { air(&world.map, now(world), x).wind }
}

/// How much soaked earth or fresh snow slows a run at `x`: 0 none.
pub(crate) fn drag(map: &Map, t: f32, x: f32) -> f32 {
    let g = ground(map, t, x);
    MUD_SLOWS * g.wet + SNOW_SLOWS * g.snow
}

/// One round in four is at night, never the first.
pub fn night(world: &World) -> bool {
    !world.scripted() && hour(world) == 0
}

/// The time of day of this round: 0 night, 1 dusk, 2 dawn, 3 day. Each map starts in the light that suits it best.
/// The client paints the same.
pub fn hour(world: &World) -> usize {
    if world.gentle {
        return 3;
    }
    let hours = match Place::of(world.map.seed) {
        Place::Hill => [2, 3, 1, 0],
        Place::Village => [3, 2, 0, 1],
        Place::OldTown => [1, 2, 0, 3],
        Place::HighRise => [1, 0, 2, 3],
        Place::Trenches | Place::Farm => [3, 1, 2, 0],
    };
    hours[(world.score[0] + world.score[1]) as usize % 4]
}

/// What the weather and the dark leave of the sight and hearing of bots.
pub(crate) struct Senses {
    t: f32,
    calm: bool,
    dark: bool,
    /// The bots go easy on people.
    pub easy: bool,
}

impl Senses {
    pub fn of(world: &World) -> Senses {
        Senses { t: now(world), calm: world.scripted(), dark: night(world), easy: world.easy() }
    }

    /// Share of the normal sight range left between two points.
    pub fn sight(&self, map: &Map, from: Vec2, to: Vec2) -> f32 {
        if self.calm {
            return 1.0;
        }
        let (a, b) = (at(map, self.t, from.x), air(map, self.t, to.x));
        let lit = !self.dark || a.flash > 0.3;
        a.visibility().min(b.visibility()) * if lit { 1.0 } else { NIGHT_EYES }
    }

    pub fn hearing(&self, map: &Map, x: f32) -> f32 {
        if self.calm { 1.0 } else { air(map, self.t, x).hearing() }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn weather_changes_slowly_and_storms_bring_lightning() {
        let map = Map::generate(3);
        let mut bolts = 0;
        for x in [500.0, 3600.0, 7200.0] {
            let mut last = at(&map, 0.0, x);
            let mut t = 0.0;
            while t < 40.0 * SPELL {
                let w = at(&map, t, x);
                assert!((w.rain - last.rain).abs() < 0.05 && (w.fog - last.fog).abs() < 0.05, "a jump at {t}");
                bolts += (w.flash > 0.9 && w.storm > 0.5) as u32;
                last = w;
                t += 0.25;
            }
        }
        assert!(bolts > 0, "no lightning in 40 spells");
    }

    #[test]
    fn snow_falls_in_winter_dust_blows_on_the_steppe_and_rain_comes_now_and_then() {
        let spells = |b: Biome, f: fn(&Weather) -> f32| (0..200).filter(|&i| f(&of(7, b, i as f32 * SPELL)) > 0.05).count();
        assert_eq!(spells(Biome::Winter, |w| w.rain + w.dust), 0);
        assert_eq!(spells(Biome::Steppe, |w| w.rain + w.snow), 0);
        assert!(spells(Biome::Winter, |w| w.snow) > 40);
        assert!(spells(Biome::Steppe, |w| w.dust) > 30);
        for b in [Biome::Autumn, Biome::Marsh] {
            let rainy = spells(b, |w| w.rain);
            assert!(rainy > 20 && rainy < 100, "{b:?} rains in {rainy} of 200 spells");
        }
    }

    #[test]
    fn a_front_is_told_before_it_comes_and_brings_what_it_said_to_the_left_first() {
        let map = Map::generate(3);
        for x in [500.0, 7200.0, 13000.0] {
            let mut t = 0.0;
            let f = loop {
                t += 0.5;
                if let Some(f) = front(&map, t, x) {
                    break f;
                }
            };
            assert!((f.left - WARNING).abs() < 1.0 && f.x < x, "{f:?}");
            assert!(air(&map, t, x).harsh() < 0.01, "still clear at {x}");
            let w = air(&map, t + f.left + CHANGE + 1.0, x);
            assert!((w.harsh() - f.to.harsh()).abs() < 0.02 && f.to.harsh() > 0.0, "{w:?} is not {f:?}");
        }
        let half = SPELL + CROSSING * 0.5;
        assert!(air(&map, half, 200.0).harsh() > 0.2 && air(&map, half, 14200.0).harsh() < 0.01, "the left end has it before the right end");
    }
}
