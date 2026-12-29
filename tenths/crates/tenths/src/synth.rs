//! The sound itself, sample by sample. The motor, the tyres, the air and the room around the car each have a file, and
//! here they come together. A crash is a recording. The game only turns the dials.

pub mod air;
mod breath;
mod bus;
mod engine;
mod music;
mod sky;
mod space;
mod tyres;

use std::f32::consts::TAU;
use std::sync::atomic::{AtomicU32, Ordering::Relaxed};
use std::sync::{Arc, Mutex};

pub use music::Mood;

use air::{By, Crowd, Pass, Wind};
use bus::Bus;
use engine::{Drive, Engine};
use space::Space;
use tyres::{Feel, Tyres};

pub const RATE: u32 = 44_100;
const STEP: f32 = 1.0 / RATE as f32;

#[derive(Default)]
pub struct Dial(AtomicU32);

impl Dial {
    pub fn set(&self, v: f32) {
        self.0.store(v.to_bits(), Relaxed);
    }

    pub fn get(&self) -> f32 {
        f32::from_bits(self.0.load(Relaxed))
    }
}

/// Every dial, and the seconds it takes until most of a change is heard.
macro_rules! dials {
    ($($(#[$about:meta])* $name:ident $time:literal,)*) => {
        #[derive(Default)]
        pub struct Panel {
            /// Which car it is, for its motor.
            pub car: Dial,
            /// Count up with every gear up and every gear down.
            pub shifts: Dial,
            pub downs: Dial,
            $($(#[$about])* pub $name: Dial,)*
            /// Only the first panel turns these.
            pub music: music::Dials,
            pub strikes: Mutex<Vec<Strike>>,
        }

        /// The dials as they are heard.
        struct Now {
            $($name: f32,)*
        }

        impl Now {
            fn new(p: &Panel) -> Now {
                Now { $($name: p.$name.get(),)* }
            }

            fn follow(&mut self, p: &Panel) {
                $(ease(&mut self.$name, p.$name.get(), $time);)*
            }
        }
    };
}

dials! {
    volume 0.05,
    /// How many more cars play through the same speakers.
    others 0.05,
    /// 1 when nobody is near the car: nothing of the motor and the tyres is left.
    away 0.25,
    /// How far the camera of a replay is, 0 on the car, 1 far off, and which side the car is on.
    far 0.12,
    pan 0.08,
    rpm 0.016,
    gas 0.012,
    /// 1 pulls hard, -1 the motor holds the car back.
    load 0.03,
    /// 1 while the limiter takes the spark away.
    cut 0.004,
    gear 0.04,
    /// How much the driven wheels turn faster than the road goes by.
    spin 0.05,
    /// Metres per second.
    speed 0.03,
    /// 0 grips, 1 slides far.
    slide 0.05,
    /// How far the nose points away from where the car goes, in radians.
    angle 0.05,
    brake 0.04,
    boost 0.06,
    /// 1 with all wheels on the road.
    road 0.02,
    /// 1 while no wheel touches anything.
    flying 0.10,
    kerb 0.015,
    /// 1 with all wheels beside the road, and what lies there.
    soft 0.03,
    grass 0.2,
    sand 0.2,
    snow 0.2,
    gravel 0.2,
    dirt 0.2,
    /// 1 with the car pressed along a wall.
    scrape 0.03,
    /// Where the car touches: -1 left, 1 right.
    side 0.03,
    /// Which side carries more weight.
    lean 0.06,
    wet 0.2,
    /// How much of the car is on ice, and on a deck that pulls it down.
    ice 0.06,
    deck 0.05,
    /// 1 where there is only air under the road.
    hollow 0.08,
    /// 1 deep under a roof.
    roof 0.09,
    /// Metres to the wall on each side, 60 for none.
    left 0.02,
    right 0.02,
    /// How close people are, on which side, and how much they shout.
    crowd 0.25,
    crowd_pan 0.12,
    cheer 0.05,
    rain 0.02,
    /// The wind of the weather, not that of the speed.
    gale 0.02,
}

/// What a car hits. Each sounds like itself.
#[derive(Clone, Copy, PartialEq)]
pub enum On {
    Wall,
    /// The floor of the car on asphalt.
    Road,
    /// Grass, sand and snow.
    Earth,
}

#[derive(Clone, Copy, PartialEq)]
pub enum Kind {
    /// Hertz.
    Bell(f32),
    /// The body hits something: 0 a touch, 1 as hard as it gets.
    Crash(On, f32),
    /// Back on the wheels, as hard as a crash. Rubber squeals more the faster the road goes by.
    Landing { hard: f32, quick: f32 },
    /// A gear goes in.
    Gear,
    Splash,
    /// A whale.
    Call,
    /// A bolt so many metres away.
    Thunder(f32),
    Whoosh,
    /// Something beside the road goes by.
    Pass(Pass),
    Tick,
    /// One tick of the bomb. Higher is sharper.
    Fuse(f32),
    Blast,
    /// Something flies over to another car and lands.
    Throw,
    /// Somebody is out.
    Horn,
    /// A soft note on wood, in hertz.
    Pluck(f32),
    Thud,
    /// A boost pad throws the car on.
    Shove,
    /// A short beep, in hertz.
    Warn(f32),
}

/// Something that sounds once.
#[derive(Clone, Copy)]
pub struct Strike {
    pub kind: Kind,
    pub loud: f32,
    /// Seconds to wait before it starts.
    pub wait: f32,
    /// -1 left, 1 right.
    pub pan: f32,
}

/// Light, middle and hard: four takes each, one after another. Mixed from CC0 recordings of sheet metal, glass and
/// stones by rubberduck, bart and themightyglider (opengameart.org). 16 bits, one side.
const CRASHES: [&[u8]; 3] = [include_bytes!("../assets/crash-light.pcm"), include_bytes!("../assets/crash-middle.pcm"), include_bytes!("../assets/crash-hard.pcm")];
/// Four takes each.
const FLOOR: &[u8] = include_bytes!("../assets/hit-road.pcm");
const EARTH: &[u8] = include_bytes!("../assets/hit-earth.pcm");
/// Two axles come down and the springs take it: four soft takes, then four hard ones.
const LANDING: &[u8] = include_bytes!("../assets/landing.pcm");
/// Scraping on concrete, as a loop.
const SCRAPE: &[u8] = include_bytes!("../assets/scrape.pcm");

fn sample(sound: &[u8], at: f32) -> Option<f32> {
    let i = at as usize * 2;
    let [a, b, c, d] = *sound.get(i..i + 4)?.first_chunk()?;
    let (now, next) = (i16::from_le_bytes([a, b]) as f32, i16::from_le_bytes([c, d]) as f32);
    Some((now + (next - now) * at.fract()) / 32768.0)
}

pub struct Noise(u32);

impl Noise {
    fn next(&mut self) -> f32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 17;
        self.0 ^= self.0 << 5;
        self.0 as f32 / u32::MAX as f32 * 2.0 - 1.0
    }
}

/// Moves towards a value and gets most of the way in the given time.
fn ease(now: &mut f32, want: f32, seconds: f32) {
    *now += (want - *now) * (STEP / seconds).min(1.0);
}

/// Keeps what is under a cutoff.
#[derive(Default, Clone, Copy)]
struct Low(f32);

impl Low {
    fn run(&mut self, v: f32, cutoff: f32) -> f32 {
        let k = (TAU * cutoff * STEP).min(1.0);
        self.0 += (v - self.0) * k;
        self.0
    }
}

/// Rings around one pitch. Higher `q` rings longer.
#[derive(Default, Clone, Copy)]
struct Ring {
    a: f32,
    b: f32,
}

impl Ring {
    /// What is around the pitch and what is below it.
    fn run(&mut self, v: f32, pitch: f32, q: f32) -> (f32, f32) {
        let g = (std::f32::consts::PI * (pitch * STEP).min(0.45)).tan();
        let k = 1.0 / q;
        let high = (v - (k + g) * self.a - self.b) / (1.0 + g * (g + k));
        let band = high * g + self.a;
        self.a = high * g + band;
        let low = band * g + self.b;
        self.b = band * g + low;
        (band * k, low)
    }
}

/// A pipe: what goes in comes back from its far end, duller each time.
struct Pipe {
    line: Vec<f32>,
    at: usize,
    dull: Low,
    back: f32,
    cutoff: f32,
}

impl Pipe {
    fn new(seconds: f32, back: f32, cutoff: f32) -> Pipe {
        Pipe { line: vec![0.0; (seconds * RATE as f32) as usize], at: 0, dull: Low::default(), back, cutoff }
    }

    fn run(&mut self, v: f32) -> f32 {
        let end = self.dull.run(self.line[self.at], self.cutoff);
        let new = v + end * self.back;
        self.line[self.at] = new;
        self.at = (self.at + 1) % self.line.len();
        new
    }
}

/// One tone of something that was hit, worked out once.
#[derive(Clone, Copy)]
struct Mode {
    g: f32,
    k: f32,
    a: f32,
    b: f32,
    size: f32,
}

impl Mode {
    fn new(pitch: f32, lasts: f32, size: f32) -> Mode {
        let q = std::f32::consts::PI * pitch * lasts;
        Mode { g: (std::f32::consts::PI * pitch * STEP).tan(), k: 1.0 / q, a: 0.0, b: 0.0, size: size * q.sqrt() }
    }

    fn run(&mut self, v: f32) -> f32 {
        let high = (v - (self.k + self.g) * self.a - self.b) / (1.0 + self.g * (self.g + self.k));
        let band = high * self.g + self.a;
        self.a = high * self.g + band;
        self.b += band * self.g * 2.0;
        band * self.k * self.size
    }
}

struct Voice {
    strike: Strike,
    age: f32,
    /// Makes each one a little different.
    luck: f32,
    ring: Ring,
    modes: Vec<Mode>,
    /// Which recording of a crash it is, and how fast it runs.
    take: usize,
    pace: f32,
    by: By,
}

impl Voice {
    fn new(strike: Strike, noise: &mut Noise) -> Voice {
        // Pitch, seconds and size of what answers. None is a multiple of another, and all are over quickly: a dent, not a bell.
        let (list, bend): (&[(f32, f32, f32)], f32) = match strike.kind {
            Kind::Gear => (&[(128.0, 0.030, 1.3), (311.0, 0.018, 0.9), (930.0, 0.010, 0.6), (2300.0, 0.006, 0.5)], 0.05),
            _ => (&[], 0.0),
        };
        let modes = list.iter().map(|&(pitch, lasts, size)| Mode::new(pitch * (1.0 + noise.next() * bend), lasts, size)).collect();
        Voice { strike, age: -strike.wait, luck: noise.next() * 0.5 + 0.5, ring: Ring::default(), modes, take: (noise.next().abs() * 3.99) as usize, pace: 1.0 + noise.next() * 0.08, by: By::default() }
    }

    /// One of the takes that lie one after another in a recording: how long it is and how it sounds now.
    fn play(&self, takes: &[u8], count: usize, from: usize, t: f32) -> (f32, f32) {
        let size = takes.len() / 2 / count * 2;
        let one = &takes[size * (from + self.take)..][..size];
        ((size / 2) as f32 * STEP / self.pace, sample(one, t * RATE as f32 * self.pace).unwrap_or(0.0))
    }

    /// The sound now, and how much of it goes to the echo. None when it is over.
    fn run(&mut self, noise: &mut Noise) -> Option<(f32, f32)> {
        self.age += STEP;
        let t = self.age;
        if t < 0.0 {
            return Some((0.0, 0.0));
        }
        let wave = |pitch: f32| (pitch * t * TAU).sin();
        let fade = |seconds: f32| (-t * 4.6 / seconds).exp();
        // A drum: the pitch falls while it fades.
        let drum = |from: f32, to: f32, seconds: f32| {
            let k = 9.0 / seconds;
            ((to * t + (from - to) * (1.0 - (-k * t).exp()) / k) * TAU).sin() * fade(seconds)
        };
        let hiss = noise.next();
        // Never quite silent: numbers close to nothing are very slow to work with.
        let floor = hiss * 1e-7;
        let (long, sound, echo) = match self.strike.kind {
            Kind::Bell(pitch) => {
                // A soft mallet on wood and glass: two strings beat against each other, and the high parts are gone at once.
                let beat = wave(pitch) + wave(pitch * 1.0035) * 0.7;
                let body = beat * fade(0.85) * 0.42 + wave(pitch * 2.0 + 1.7) * fade(0.42) * 0.22 + wave(pitch * 0.5) * fade(0.5) * 0.16;
                let glass = (pitch * 3.0 * t * TAU + wave(pitch * 1.01) * fade(0.12) * 1.6).sin() * fade(0.22) * 0.13;
                let (tap, _) = self.ring.run(hiss, pitch * 2.6, 1.2);
                (1.25, (body + glass) * (t * 420.0).min(1.0) * 0.72 + tap * fade(0.018) * 0.35, 0.50)
            }
            Kind::Crash(on, hard) => {
                let takes = match on {
                    On::Wall => CRASHES[(hard * 2.99) as usize],
                    On::Road => FLOOR,
                    On::Earth => EARTH,
                };
                let (long, sound) = self.play(takes, 4, 0, t);
                // A ton that stops. You feel it more than you hear it.
                let ton = (drum(88.0, 33.0, 0.34) * 0.75 + drum(47.0, 30.0, 0.55) * 0.45) * hard * (t * 300.0).min(1.0);
                (long.max(0.45), sound * (1.0 + 0.45 * hard) + ton, 0.05)
            }
            Kind::Landing { hard, quick } => {
                let (long, sound) = self.play(LANDING, 8, if hard > 0.45 { 4 } else { 0 }, t);
                // Rubber that stood still gets up to speed, one axle after the other.
                let chirp = |at: f32| (-((t - at) / 0.024).powi(2)).exp();
                let (rub, _) = self.ring.run(hiss, 1500.0 - 1800.0 * t.min(0.3), 3.2);
                let squeal = rub * (chirp(0.022) + chirp(0.085) * 0.7) * quick * 0.55;
                // The springs go all the way in and the whole body answers.
                let thump = drum(92.0, 38.0, 0.34) * (0.35 + 0.75 * hard) + drum(165.0, 74.0, 0.13) * hard * 0.5;
                // Up again and down once more, softer.
                let again = t - 0.21 - 0.05 * hard;
                let sag = if again > 0.0 { (again * 52.0 * TAU).sin() * (-again * 15.0).exp() * (0.10 + 0.32 * hard) } else { 0.0 };
                (long.max(0.55), sound * 1.25 + squeal + thump * (t * 260.0).min(1.0) + sag, 0.07)
            }
            Kind::Gear => {
                let push = hiss * (fade(0.012) + if t > 0.028 { (-(t - 0.028) / 0.002).exp() * 0.7 } else { 0.0 }) + floor;
                let body: f32 = self.modes.iter_mut().map(|m| m.run(push)).sum();
                // The whole car gets a push from behind.
                (0.30, (body * 2.0 + drum(118.0, 48.0, 0.17) * 0.95).tanh(), 0.10)
            }
            Kind::Splash => {
                let (_, s) = self.ring.run(hiss, 420.0 + 5200.0 * fade(1.1), 0.75);
                let second = ((t - 0.16) * 30.0).clamp(0.0, 1.0) * (-(t - 0.16).max(0.0) * 3.4).exp();
                // Bubbles come up afterwards.
                let step = (t * 17.0).floor();
                let up = t * 17.0 - step;
                let pitch = 330.0 + 520.0 * ((step * 0.618 + self.luck) % 1.0);
                let bubble = (pitch * up / 17.0 * (1.0 + up * 0.5) * TAU).sin() * (1.0 - up).powi(2) * up.min(0.1) * 10.0;
                (2.0, s * (fade(0.5) * (t * 200.0).min(1.0) * 1.3 + second * 1.1) + bubble * fade(2.0) * (t * 2.0).min(1.0) * 0.10, 0.35)
            }
            Kind::Call => {
                // Two long notes that slide, with a rough edge, heard through water and air.
                let part = |from: f32, long: f32, low: f32, high: f32| {
                    let u = ((t - from) / long).clamp(0.0, 1.0);
                    let phase = (t - from) * low + (high - low) * long * (u * u / 2.0 - (u * TAU).sin() * 0.04);
                    let a = phase * TAU;
                    (a.sin() + 0.5 * (a * 2.0).sin() + 0.25 * (a * 3.01).sin()) * (u * std::f32::consts::PI).sin().max(0.0).powf(0.7)
                };
                let (breath, _) = self.ring.run(hiss, 700.0, 0.8);
                (2.8, (part(0.0, 1.3, 170.0, 330.0) + part(1.05, 1.6, 420.0, 210.0) * 0.8) * 0.34 + breath * fade(0.7) * 0.5, 0.8)
            }
            Kind::Thunder(far) => {
                let (long, sound) = sky::thunder(t, far, self.luck, hiss, &mut self.ring);
                (long, sound, 0.25)
            }
            Kind::Whoosh => {
                let shape = (-((t - 0.13) / if t < 0.13 { 0.055 } else { 0.15 }).powi(2)).exp();
                let (s, low) = self.ring.run(hiss, 260.0 + 1500.0 * shape, 0.8);
                (0.7, (s * 1.25 + low * 0.55) * shape, 0.25)
            }
            Kind::Pass(ref pass) => {
                let (long, sound) = self.by.run(t, pass, self.luck, noise);
                (long, sound, 0.10)
            }
            Kind::Fuse(high) => {
                let s = wave(1150.0 * high) * fade(0.035) + wave(720.0 * high) * fade(0.05) * 0.6 + hiss * fade(0.006) * 0.5;
                (0.10, s * (t * 2000.0).min(1.0) * 0.8, 0.15)
            }
            Kind::Blast => {
                let (_, rumble) = self.ring.run(hiss, 70.0 + 1900.0 * fade(0.8), 0.7);
                let s = drum(120.0, 29.0, 1.4) * 1.3 + rumble * fade(2.0) * 2.4 + hiss * fade(0.05) * 0.6;
                (2.6, (s * (t * 1500.0).min(1.0)).tanh(), 0.5)
            }
            Kind::Throw => {
                let near = (t / 0.30).min(1.0);
                let after = (t - 0.30).max(0.0);
                let (air, _) = self.ring.run(hiss, 450.0 + 2300.0 * near * near, 1.6);
                let pop = ((240.0 * after + 11.0 * (1.0 - (-after * 40.0).exp())) * TAU).sin() * (-after * 24.0).exp();
                (0.60, air * near * near * (-after * 35.0).exp() * 0.9 + pop * 0.8, 0.25)
            }
            Kind::Horn => {
                // Two reeds that sag, like a toy that runs out of air.
                let turn = 185.0 * (t - 0.09 * t * t) * TAU;
                let reed = |by: f32| (1..=6).map(|k| (turn * by * k as f32).sin() / (k as f32).powf(1.25)).sum::<f32>();
                (0.80, (reed(1.0) + reed(1.19) * 0.7) * (t * 40.0).min(1.0) * fade(2.2) * 0.30, 0.30)
            }
            Kind::Pluck(pitch) => {
                let s = wave(pitch) * fade(0.5) + wave(pitch * 2.0) * fade(0.2) * 0.22 + wave(pitch * 4.0) * fade(0.06) * 0.2;
                (0.7, s * (t * 500.0).min(1.0) * 0.5, 0.4)
            }
            Kind::Thud => {
                let (_, soft) = self.ring.run(hiss, 380.0, 0.7);
                (0.40, (drum(150.0, 46.0, 0.30) + soft * fade(0.14) * 1.4) * (t * 900.0).min(1.0) * 0.8, 0.12)
            }
            Kind::Shove => {
                // Air that a large fan throws under the car: one deep push, then it runs out.
                let rise = (t * 26.0).min(1.0);
                let (air, _) = self.ring.run(hiss, 90.0 + 420.0 * fade(0.5), 0.8);
                let push = drum(62.0, 34.0, 0.55) * 0.95 + drum(41.0, 30.0, 0.80) * 0.55;
                (1.10, ((push + air * fade(0.8) * 1.7) * rise).tanh(), 0.08)
            }
            Kind::Warn(pitch) => {
                let s = wave(pitch) + wave(pitch * 3.0) * 0.18 + wave(pitch * 5.0) * 0.06;
                (0.17, s * (t * 300.0).min(1.0) * 0.45, 0.2)
            }
            Kind::Tick => (0.06, wave(1650.0) * fade(0.035) + wave(2490.0) * fade(0.02) * 0.4, 0.2),
        };
        (t < long).then(|| {
            // Everything is quiet when it stops, so nothing clicks.
            let end = ((long - t) * 40.0).min(1.0);
            (sound * self.strike.loud * end, echo)
        })
    }
}

pub struct Player {
    panel: Arc<Panel>,
    noise: Noise,
    count: u32,
    engine: Engine,
    tyres: Tyres,
    wind: Wind,
    crowd: Crowd,
    sky: sky::Sky,
    voices: Vec<Voice>,
    space: Space,
    bus: Bus,
    music: music::Music,
    now: Now,
    shifts: f32,
    downs: f32,
    /// How long the motor has sung the same song, and what it sang.
    same: f32,
    sang: f32,
    /// How loud the last hit still is.
    hit: f32,
    /// How much the car asks the music to step back.
    calls: f32,
    /// What the distance takes away.
    dim: [Low; 2],
    /// The right side of the pair whose left side went out last.
    right: Option<f32>,
}

impl Player {
    pub fn new(panel: Arc<Panel>) -> Player {
        Player {
            shifts: panel.shifts.get(),
            downs: panel.downs.get(),
            now: Now::new(&panel),
            panel,
            noise: Noise(0x2545_f491),
            count: 0,
            engine: Engine::new(0),
            tyres: Tyres::default(),
            wind: Wind::default(),
            crowd: Crowd::default(),
            sky: sky::Sky::default(),
            voices: Vec::new(),
            space: Space::new(),
            bus: Bus::new(),
            music: music::Music::default(),
            same: 0.0,
            sang: 0.0,
            hit: 0.0,
            calls: 0.0,
            dim: Default::default(),
            right: None,
        }
    }

    fn pair(&mut self) -> [f32; 2] {
        let car = self.car();
        let music = self.music.next(&self.panel.music);
        // The music steps back while the tyres sing and for a hit, and comes back slowly.
        let calls = 0.34 * self.now.slide + 0.9 * self.hit.min(0.6);
        let time = if calls > self.calls { 0.06 } else { 0.55 };
        ease(&mut self.calls, calls * (1.0 - self.now.away), time);
        [0, 1].map(|s| soft(car[s] + music[s] * (1.0 - self.calls)))
    }

    fn car(&mut self) -> [f32; 2] {
        if self.count % 128 == 0
            && let Ok(mut new) = self.panel.strikes.try_lock()
        {
            for strike in new.drain(..) {
                self.voices.push(Voice::new(strike, &mut self.noise));
            }
        }
        self.count = self.count.wrapping_add(1);
        let p = &self.panel;
        if p.volume.get() == 0.0 && self.now.volume < 1e-4 {
            self.voices.clear();
            return [0.0; 2];
        }
        let make = p.car.get() as usize % engine::MAKES.len();
        if make != self.engine.make {
            self.engine = Engine::new(make);
        }
        self.now.follow(p);
        let up = p.shifts.get() != std::mem::replace(&mut self.shifts, p.shifts.get());
        let down = p.downs.get() != std::mem::replace(&mut self.downs, p.downs.get());
        let (n, noise) = (&self.now, &mut self.noise);

        let here = 1.0 - n.away;
        let drive = Drive { rpm: n.rpm, gas: n.gas, load: n.load, cut: n.cut, speed: n.speed, gear: n.gear, spin: n.spin, road: n.road };
        // A note that stays the same steps back bit by bit, and is all there again when the foot or a gear moves.
        let song = n.rpm / 8600.0 + n.gas;
        let stays = (song - self.sang).abs() < 0.10 && !up;
        ease(&mut self.sang, song, 1.2);
        ease(&mut self.same, if stays { 1.0 } else { 0.0 }, if stays { 7.0 } else { 0.25 });
        // Up high the air takes over from the motor.
        let fast = ((n.speed - 45.0) / 45.0).clamp(0.0, 1.0);
        let motor = 0.31 * (1.0 - 0.26 * self.same) * (1.0 - 0.20 * fast) * here;
        let engine = self.engine.run(&drive, up, down, noise).map(|v| v * motor);
        let feel = Feel {
            speed: n.speed,
            slide: n.slide,
            angle: n.angle,
            spin: n.spin,
            brake: n.brake,
            road: n.road,
            kerb: n.kerb,
            soft: n.soft,
            earth: [n.grass, n.sand, n.snow, n.gravel, n.dirt],
            scrape: n.scrape,
            side: n.side,
            wet: n.wet,
            ice: n.ice,
            deck: n.deck,
            lean: n.lean,
            bridge: n.hollow,
        };
        let tyres = self.tyres.run(&feel, noise).map(|v| v * here);
        let wind = self.wind.run(n.speed, n.boost, n.flying, n.slide * n.lean, [n.left, n.right], n.hollow, noise).map(|v| v * 0.88 * here * (1.0 - 0.35 * n.roof) * (1.0 - 0.6 * n.far));
        let crowd = self.crowd.run(n.crowd, n.crowd_pan, n.cheer, noise);
        let sky = self.sky.run(n.rain, n.gale, n.speed * here, noise);

        let mut struck = [0.0; 2];
        let (mut echo, mut hard) = (0.0, 0.0f32);
        self.voices.retain_mut(|voice| {
            let Some((sound, far)) = voice.run(noise) else { return false };
            let pan = voice.strike.pan * 0.6;
            struck[0] += sound * (1.0 - pan).min(1.0);
            struck[1] += sound * (1.0 + pan).min(1.0);
            echo += sound * far;
            if matches!(voice.strike.kind, Kind::Crash(..) | Kind::Landing { .. } | Kind::Thunder(_)) {
                hard = hard.max(sound.abs());
            }
            true
        });
        // A hit makes room for itself.
        let time = if hard > self.hit { 0.004 } else { 0.20 };
        ease(&mut self.hit, hard, time);
        let room = 1.0 / (1.0 + self.hit * 2.4);

        // The car as one thing: from far away it is duller, and it is on one side.
        let cutoff = 16000.0 * (1.0 - n.far).max(0.0).powi(2) + 1500.0;
        let car = [0, 1].map(|s| {
            let v = engine[s] + tyres[s];
            self.dim[s].run(v, cutoff) * (1.0 + n.pan * [-0.55, 0.55][s]).min(1.0)
        });
        let middle = (engine[0] + engine[1]) * 0.5 + (tyres[0] + tyres[1]) * 0.28;
        let tail = (engine[0] + engine[1]) * 0.028 + (tyres[0] + tyres[1]) * 0.018 + (crowd[0] + crowd[1]) * 0.09 + echo * 0.34;
        let back = self.space.run(middle, tail, n.roof, [n.left, n.right]);
        let out = [0, 1].map(|s| (car[s] + wind[s] + back[s]) * room + crowd[s] + sky[s] * 1.9 + struck[s]);
        // Several cars can crash in the same moment. Their sum must not clip either.
        let most = (1.38 / (1.0 + n.others).sqrt()).min(0.98);
        self.bus.run(out, most).map(|v| v * n.volume)
    }
}

/// Bends only the loudest peaks.
fn soft(v: f32) -> f32 {
    let over = v.abs() - 0.8;
    if over > 0.0 { (0.8 + 0.2 * (over / 0.2).tanh()).copysign(v) } else { v }
}

impl Iterator for Player {
    type Item = f32;

    fn next(&mut self) -> Option<f32> {
        if let Some(right) = self.right.take() {
            return Some(right);
        }
        let [left, right] = self.pair();
        self.right = Some(right);
        Some(left)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// One broken number in an echo or a filter would stay there and end all sound.
    #[test]
    fn everything_at_once_still_makes_sound() {
        let panel = Arc::new(Panel::default());
        let mut player = Player::new(panel.clone());
        for (dial, v) in [(&panel.volume, 1.0), (&panel.rpm, 9600.0), (&panel.gear, 6.0), (&panel.speed, 100.0), (&panel.left, 4.0), (&panel.right, 12.0)] {
            dial.set(v);
        }
        for dial in [&panel.gas, &panel.load, &panel.boost, &panel.road, &panel.spin, &panel.flying, &panel.hollow, &panel.roof, &panel.grass, &panel.dirt, &panel.angle, &panel.lean, &panel.cheer, &panel.slide, &panel.brake, &panel.kerb, &panel.soft, &panel.scrape, &panel.wet, &panel.ice, &panel.deck, &panel.crowd, &panel.rain, &panel.gale] {
            dial.set(1.0);
        }
        for kind in [Kind::Bell(1318.5), Kind::Crash(On::Wall, 1.0), Kind::Landing { hard: 1.0, quick: 1.0 }, Kind::Gear, Kind::Splash, Kind::Call, Kind::Whoosh, Kind::Tick, Kind::Thunder(200.0), Kind::Fuse(1.5), Kind::Blast, Kind::Throw, Kind::Horn, Kind::Pluck(1760.0), Kind::Thud, Kind::Shove, Kind::Warn(734.0)] {
            panel.strikes.lock().unwrap().push(Strike { kind, loud: 1.0, wait: 0.1, pan: 1.0 });
        }
        for second in 0..8 {
            panel.gas.set((second % 2) as f32);
            let loud = player.by_ref().take(RATE as usize * 2).fold(0.0, |sum, v| sum + v.abs()) / RATE as f32 / 2.0;
            assert!(loud > 0.02 && loud < 0.9, "loudness {loud} in second {second}");
        }
        assert!(player.voices.is_empty());
    }
}
