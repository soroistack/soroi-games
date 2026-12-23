//! The sound itself, sample by sample. Every cylinder fires into a pipe and a body that colour it, tyres stick and slip,
//! and a crash is a few hundred small breaks. The game only turns the dials.

use std::f32::consts::TAU;
use std::sync::atomic::{AtomicU32, Ordering::Relaxed};
use std::sync::{Arc, Mutex};

pub const RATE: u32 = 44_100;
const STEP: f32 = 1.0 / RATE as f32;

#[derive(Default)]
pub struct Dial(AtomicU32);

impl Dial {
    pub fn set(&self, v: f32) {
        self.0.store(v.to_bits(), Relaxed);
    }

    fn get(&self) -> f32 {
        f32::from_bits(self.0.load(Relaxed))
    }
}

#[derive(Default)]
pub struct Panel {
    pub volume: Dial,
    /// Which car it is, for its motor.
    pub car: Dial,
    pub rpm: Dial,
    pub gas: Dial,
    /// 1 while the limiter takes the spark away.
    pub cut: Dial,
    /// Counts up with every gear.
    pub shifts: Dial,
    /// Metres per second.
    pub speed: Dial,
    /// 0 grips, 1 slides far.
    pub slide: Dial,
    pub brake: Dial,
    pub boost: Dial,
    /// 1 with all wheels on the road.
    pub road: Dial,
    pub kerb: Dial,
    /// 1 with all wheels on grass or gravel.
    pub soft: Dial,
    pub scrape: Dial,
    pub wet: Dial,
    pub strikes: Mutex<Vec<Strike>>,
}

#[derive(Clone, Copy, PartialEq)]
pub enum Kind {
    /// Hertz.
    Bell(f32),
    /// Into a wall: 0 a touch, 1 as hard as it gets.
    Crash(f32),
    /// Back on the wheels, as hard as a crash. Rubber squeals more the faster the road goes by.
    Landing { hard: f32, quick: f32 },
    /// A gear goes in.
    Gear,
    Splash,
    Whoosh,
    Tick,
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

struct Noise(u32);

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

/// How many samples the colour of an exhaust lasts.
const TAPS: usize = 2048;

/// What makes one motor sound unlike another.
struct Make {
    /// The pipe each cylinder fires into, in the order they fire, and how hard.
    order: &'static [(usize, f32)],
    /// How far it turns when the dial says 1.
    quick: f32,
    /// Seconds the sound takes through the two pipes.
    long: [f32; 2],
    /// How loud the body answers at 90, 180, 360, 720, 1440, 2880 and 5760 hertz.
    colour: [f32; 7],
    drive: f32,
    turbo: f32,
    whine: f32,
    pops: f32,
    level: f32,
}

const MAKES: [Make; 4] = [
    // Eight cylinders that never take turns evenly between the sides: a deep, rolling beat.
    Make {
        order: &[(0, 1.0), (1, 0.82), (1, 1.12), (0, 0.90), (1, 0.96), (0, 1.16), (0, 0.80), (1, 1.06)],
        quick: 0.86,
        long: [0.0071, 0.0079],
        colour: [0.9, 1.3, 1.3, 1.1, 1.2, 1.2, 0.55],
        drive: 1.5,
        turbo: 0.35,
        whine: 0.5,
        pops: 1.0,
        level: 1.0,
    },
    // Ten small ones that scream.
    Make {
        order: &[(0, 1.0), (1, 0.93), (0, 1.06), (1, 0.90), (0, 0.96), (1, 1.08), (0, 0.92), (1, 1.03), (0, 1.05), (1, 0.94)],
        quick: 1.52,
        long: [0.0043, 0.0047],
        colour: [1.3, 1.3, 1.0, 1.0, 1.2, 1.3, 0.70],
        drive: 1.3,
        turbo: 0.0,
        whine: 1.6,
        pops: 0.7,
        level: 1.0,
    },
    // Five in a row and a big turbo.
    Make {
        order: &[(0, 1.0), (0, 0.78), (0, 1.14), (0, 0.88), (0, 1.05)],
        quick: 0.92,
        long: [0.0088, 0.0082],
        colour: [1.5, 1.0, 1.2, 1.3, 1.1, 1.0, 0.45],
        drive: 1.9,
        turbo: 1.0,
        whine: 0.9,
        pops: 1.6,
        level: 1.0,
    },
    // A flat six with a dry rasp.
    Make {
        order: &[(0, 1.0), (1, 0.90), (0, 1.08), (1, 0.84), (0, 0.94), (1, 1.12)],
        quick: 1.0,
        long: [0.0062, 0.0066],
        colour: [1.6, 1.3, 1.0, 1.1, 1.4, 1.2, 0.60],
        drive: 1.6,
        turbo: 0.0,
        whine: 0.7,
        pops: 1.2,
        level: 1.0,
    },
];

/// The answer of metal, pipe and road to one sharp push: many short tones close together, as a recording has them.
fn answer(colour: &[f32; 7], seed: u32) -> Vec<f32> {
    let mut noise = Noise(seed);
    let mut out = vec![0.0f32; TAPS];
    let loud = |pitch: f32| {
        let at = (pitch / 90.0).log2().clamp(0.0, 5.999);
        let i = at as usize;
        colour[i] + (colour[i + 1] - colour[i]) * at.fract()
    };
    for k in 0..46 {
        let pitch = 62.0 * 2f32.powf(k as f32 * 0.148 + noise.next() * 0.06);
        let lasts = 0.016 * (300.0 / pitch).powf(0.55);
        let size = loud(pitch) * (0.65 + 0.35 * noise.next()) * (pitch / 300.0).powf(0.28);
        let turn = noise.next() * TAU;
        for (i, v) in out.iter_mut().enumerate() {
            let t = i as f32 * STEP;
            *v += size * (pitch * t * TAU + turn).sin() * (-t / lasts).exp();
        }
    }
    let mut soft = Low::default();
    for (i, v) in out.iter_mut().enumerate() {
        let t = i as f32 * STEP;
        *v += soft.run(noise.next(), 2600.0) * 5.0 * (-t / 0.007).exp();
        *v *= (1.0 - i as f32 / TAPS as f32).powf(0.7);
    }
    let size = out.iter().map(|v| v * v).sum::<f32>().sqrt();
    // Backwards, the way it is read.
    out.iter().rev().map(|v| v / size).collect()
}

struct Side {
    first: Pipe,
    second: Pipe,
    still: Low,
    sharp: Low,
    tone: Low,
    edge: Low,
    chest: Ring,
    answer: Vec<f32>,
    /// The last pushes, twice in a row, so they can always be read in one piece.
    past: Vec<f32>,
}

impl Side {
    fn body(&mut self, at: usize, v: f32) -> f32 {
        self.past[at] = v;
        self.past[at + TAPS] = v;
        let past = &self.past[at + 1..at + 1 + TAPS];
        let mut sums = [0.0f32; 8];
        for (p, a) in past.chunks_exact(8).zip(self.answer.chunks_exact(8)) {
            for i in 0..8 {
                sums[i] += p[i] * a[i];
            }
        }
        sums.iter().sum()
    }
}

struct Engine {
    make: usize,
    /// Through one full cycle of all cylinders, 0 to 1.
    phase: f32,
    next: usize,
    /// Seconds since each cylinder fired, and how hard.
    fired: [(f32, f32); 10],
    sides: [Side; 2],
    at: usize,
    spool: f32,
    blow: f32,
    blow_tone: Ring,
    whistle: f32,
    whine: f32,
    /// How much fuel is left in the pipes, and the last bang it made.
    fuel: f32,
    bang: f32,
    had_gas: f32,
    intake: Ring,
    valves: Ring,
}

impl Engine {
    fn new(make: usize) -> Engine {
        let m = &MAKES[make];
        let side = |i: usize| Side {
            first: Pipe::new(m.long[i], -0.52, 4200.0),
            second: Pipe::new(m.long[i] * 0.37, 0.30, 6000.0),
            still: Low::default(),
            sharp: Low::default(),
            tone: Low::default(),
            edge: Low::default(),
            chest: Ring::default(),
            answer: answer(&m.colour, 0x51ed_270b + 977 * (make * 2 + i) as u32),
            past: vec![0.0; TAPS * 2],
        };
        Engine {
            make,
            phase: 0.0,
            next: 0,
            fired: [(1.0, 0.0); 10],
            sides: [side(0), side(1)],
            at: 0,
            spool: 0.0,
            blow: 0.0,
            blow_tone: Ring::default(),
            whistle: 0.0,
            whine: 0.0,
            fuel: 0.0,
            bang: 0.0,
            had_gas: 0.0,
            intake: Ring::default(),
            valves: Ring::default(),
        }
    }

    fn run(&mut self, rpm: f32, gas: f32, cut: f32, speed: f32, shift: bool, noise: &mut Noise) -> [f32; 2] {
        let m = &MAKES[self.make];
        let count = m.order.len();
        let revs = rpm / 8600.0;
        if self.had_gas > 0.5 && gas <= 0.5 {
            if revs > 0.45 {
                self.fuel = self.fuel.max(revs * 0.9);
            }
            if self.spool > 0.4 {
                self.blow = self.spool;
            }
        }
        self.had_gas = gas;
        self.fuel = (self.fuel * (1.0 - STEP / 0.40)).max(cut * 0.8);
        // Fuel that burns late, in the pipe. A gear that goes in always gives one.
        let chance = self.fuel * self.fuel * m.pops * 34.0 * (1.0 - 0.8 * gas * (1.0 - cut));
        let mut burst = if noise.next() * 0.5 + 0.5 < chance * STEP { 0.5 + noise.next().abs() * 1.3 } else { 0.0 };
        if shift {
            burst = 1.5;
            self.fuel = self.fuel.max(0.55);
        }
        self.bang = self.bang.max(burst) * (1.0 - STEP / 0.0032);

        self.phase += rpm * m.quick / 120.0 * STEP;
        while self.phase * count as f32 >= self.next as f32 {
            let (_, hard) = m.order[self.next];
            let spark = (0.25 + 0.75 * gas) * (1.0 - 0.93 * cut);
            self.fired[self.next] = (0.0, hard * spark * (1.0 + noise.next() * (0.20 - 0.13 * gas)));
            self.next += 1;
            if self.next == count {
                self.next = 0;
                self.phase -= 1.0;
                break;
            }
        }
        let turn = (revs * m.quick).min(1.5);
        let quick = 0.00125 / (1.0 + 2.1 * turn);
        let mut out = [0.0; 2];
        let mut breath = 0.0;
        let one_pipe = m.order.iter().all(|c| c.0 == 0);
        let hiss = noise.next();
        for (b, side) in self.sides.iter_mut().enumerate() {
            let mut push = 0.0;
            for (i, (pipe, _)) in m.order.iter().enumerate() {
                if *pipe != b && !one_pipe {
                    continue;
                }
                let (age, hard) = self.fired[i];
                let t = age / quick;
                if t < 14.0 {
                    push += hard * t * (1.0 - t).exp();
                }
            }
            breath += push;
            // Never quite silent: numbers close to nothing are very slow to work with.
            let push = push * (1.0 + hiss * 0.30) + hiss * 1e-6 + self.bang * (noise.next() * 1.5 + 0.8);
            let push = push - side.still.run(push, 38.0);
            // What leaves a pipe is how fast the push changes. That is the bark.
            let bark = push - side.sharp.run(push, 1500.0);
            let push = push * 0.55 + bark * (1.0 + 2.2 * gas);
            let sound = side.first.run(push);
            let sound = side.second.run(sound);
            // Wide open it is bright, off the gas the sound stays in the pipe.
            let cutoff = 480.0 + (1500.0 + 8500.0 * revs) * (0.08 + 0.92 * gas) + self.bang * 5000.0;
            let sound = side.edge.run(side.tone.run(sound, cutoff), cutoff * 1.6);
            let hot = (sound * m.drive * (0.55 + 0.75 * gas)).tanh();
            let (chest, low) = side.chest.run(hot, 74.0 + 58.0 * revs, 0.8);
            out[b] = side.body(self.at, hot) * 0.62 + hot * 0.10 + (chest * 0.55 + low * 0.12) * (1.0 - 0.45 * revs);
        }
        for (age, _) in &mut self.fired {
            *age += STEP;
        }
        self.at = (self.at + 1) % TAPS;

        // Air that rushes in, and the click of the valves.
        let (air, _) = self.intake.run(breath * 0.35 + noise.next() * breath * 0.6, 300.0 + 700.0 * revs, 1.7);
        let (click, _) = self.valves.run(noise.next() * breath, 3400.0, 1.6);
        let load = gas * (1.0 - 0.4 * cut) * (rpm / 5200.0).min(1.0);
        let time = if load > self.spool { 0.55 } else { 0.35 };
        ease(&mut self.spool, load, time);
        self.whistle = (self.whistle + (2100.0 + 4700.0 * self.spool) * STEP) % 1.0;
        self.whine = (self.whine + speed * 23.0 * STEP) % 2.0;
        self.blow *= 1.0 - STEP / 0.17;
        let flutter = 0.55 + 0.45 * (self.blow * 30.0).sin();
        let (puff, _) = self.blow_tone.run(noise.next(), 1200.0 + 2300.0 * self.blow, 1.3);
        let whine = (self.whine * TAU).sin() + 0.5 * (self.whine * 1.5 * TAU).sin() + 0.25 * (self.whine * 3.0 * TAU).sin();
        let middle = air * gas * 0.34
            + click * 0.05
            + (self.whistle * TAU).sin() * self.spool.powi(3) * 0.016 * m.turbo
            + whine * (speed / 75.0).min(1.2) * (0.35 + 0.65 * gas) * 0.012 * m.whine
            + puff * self.blow.powf(1.3) * flutter * 0.55 * m.turbo;
        let strong = (0.62 + 0.38 * revs) * m.level;
        // One pipe from each side.
        [0, 1].map(|s| (out[s] * 0.70 + out[1 - s] * 0.30) * strong + middle)
    }
}

#[derive(Default)]
struct Tyres {
    wander: Low,
    drift: Low,
    phase: [f32; 2],
    rings: [Ring; 3],
    rub: Ring,
    roll: Low,
    deep: Low,
    spray: Low,
    kerb: f32,
    metal: [Ring; 5],
    grind: f32,
    judder: Low,
    shake: f32,
    grit: f32,
    stones: Ring,
    earth: Ring,
}

struct Feel {
    speed: f32,
    slide: f32,
    brake: f32,
    road: f32,
    kerb: f32,
    soft: f32,
    scrape: f32,
    wet: f32,
}

impl Tyres {
    fn run(&mut self, f: &Feel, noise: &mut Noise) -> [f32; 2] {
        let hiss = noise.next();
        // Rubber sticks and slips a few hundred times a second. The pitch never stands still.
        let wander = self.wander.run(noise.next(), 7.0) * 34.0;
        let slow = self.drift.run(noise.next(), 0.9) * 90.0;
        let quick = (f.speed / 45.0).min(1.3);
        let pitch = (520.0 + 210.0 * f.slide + 120.0 * quick) * (1.0 + (wander * 0.035 + slow * 0.05).clamp(-0.16, 0.16));
        self.shake = (self.shake + (31.0 + 18.0 * quick) * STEP) % 1.0;
        let rough = 0.80 + 0.20 * (self.shake * TAU).sin();
        let mut howl = 0.0;
        for (i, (ring, times)) in self.rings.iter_mut().zip([1.0, 1.52, 2.03]).enumerate() {
            howl += ring.run(hiss, pitch * times, 24.0).0 * [5.2, 3.4, 2.2][i];
        }
        for (i, times) in [1.0, 1.52].into_iter().enumerate() {
            self.phase[i] = (self.phase[i] + pitch * times * STEP) % 1.0;
            let a = self.phase[i] * TAU;
            howl += (a.sin() + 0.35 * (a * 2.0).sin()) * [0.20, 0.10][i];
        }
        // Rubber does not howl on earth.
        let grip = f.slide.powf(1.25) * f.road * quick.min(1.0) * (1.0 - f.soft);
        let howl = howl * rough * grip * (1.0 - 0.72 * f.wet) * 0.52;
        let (rub, _) = self.rub.run(noise.next(), 640.0 + 500.0 * quick, 0.8);
        let rub = rub * (grip * 0.30 + f.brake * f.road * quick * 0.26 * (1.0 - f.soft));

        let go = (f.speed / 70.0).min(1.3);
        let roll = self.roll.run(noise.next(), 90.0 + 260.0 * go) * go * f.road * 0.95;
        let wash = noise.next();
        let wash = (wash - self.spray.run(wash, 2400.0)) * f.wet * f.road * go * (0.10 + 0.10 * f.slide);

        // Kerb stones hit the wheels one by one.
        self.kerb = (self.kerb + f.speed / 0.95 * STEP) % 1.0;
        let stone = (self.kerb * TAU).sin().max(0.0).powi(5);
        let bump = self.deep.run(stone * (1.0 + noise.next() * 0.7), 420.0) * f.kerb * f.road * go.min(1.0) * 0.75;

        // Small stones that jump up under the car, and the thud of the uneven ground.
        if noise.next() * 0.5 + 0.5 < (60.0 + 1500.0 * go) * STEP {
            self.grit = noise.next().powi(3) * 6.0;
        }
        self.grit *= 1.0 - STEP / 0.0007;
        let stones = self.stones.run(self.grit, 1700.0, 1.1).0 * 0.55 + self.grit * 0.10;
        let earth = self.earth.run(hiss, 58.0 + 40.0 * go, 1.6).0 * 1.5;
        let dirt = (stones + earth) * f.soft * f.road * go.min(1.0).sqrt() * 0.80;

        // The side of the car on concrete: it catches and lets go, never a steady hiss.
        if noise.next() * 0.5 + 0.5 < (260.0 + 900.0 * go) * STEP {
            self.grind = noise.next().powi(3) * 5.0;
        }
        self.grind *= 1.0 - STEP / 0.0011;
        let judder = 0.35 + (self.judder.run(noise.next(), 26.0) * 22.0).abs().min(1.6);
        let rub_on = (self.grind + hiss * 0.22) * judder;
        let mut metal = 0.0;
        for (ring, (pitch, size)) in self.metal.iter_mut().zip([(170.0, 1.5), (430.0, 1.3), (860.0, 1.0), (1510.0, 0.75), (2650.0, 0.5)]) {
            metal += ring.run(rub_on, pitch * (0.90 + 0.14 * go), 3.2).0 * size;
        }
        let metal = (metal * 2.2).tanh() * f.scrape * (0.35 + 0.65 * go.min(1.0)) * 0.50;
        let both = howl + rub + bump + metal + dirt;
        [both + roll * 0.9 + wash, both + roll + wash * 0.8]
    }
}

#[derive(Default)]
struct Wind {
    gust: Low,
    sides: [Ring; 2],
    rush: [Ring; 2],
    deep: f32,
}

impl Wind {
    fn run(&mut self, speed: f32, boost: f32, noise: &mut Noise) -> [f32; 2] {
        let w = (speed / 78.0).min(1.35);
        let gust = 1.0 + (self.gust.run(noise.next(), 1.6) * 30.0).clamp(-0.35, 0.35);
        self.deep = (self.deep + 47.0 * STEP) % 1.0;
        let growl = (self.deep * TAU).sin() * boost * 0.10;
        [0, 1].map(|s| {
            let (air, _) = self.sides[s].run(noise.next(), 260.0 + 720.0 * w * gust, 0.55);
            let (rush, _) = self.rush[s].run(noise.next(), 900.0 + 2300.0 * boost, 0.9);
            air * w * w * gust * 0.40 + rush * boost * 0.34 + growl
        })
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
    /// Pieces that break and fall: how strong the last one is now.
    bit: f32,
    chip: f32,
}

impl Voice {
    fn new(strike: Strike, noise: &mut Noise) -> Voice {
        // Pitch, seconds and size of what answers. None is a multiple of another, and all are over quickly: a dent, not a bell.
        let (list, bend): (&[(f32, f32, f32)], f32) = match strike.kind {
            Kind::Crash(_) => (
                &[
                    (96.0, 0.060, 1.5),
                    (143.0, 0.055, 1.5),
                    (197.0, 0.050, 1.4),
                    (268.0, 0.042, 1.3),
                    (351.0, 0.036, 1.2),
                    (472.0, 0.030, 1.1),
                    (617.0, 0.027, 1.0),
                    (823.0, 0.023, 1.0),
                    (1090.0, 0.019, 0.9),
                    (1460.0, 0.016, 0.9),
                    (1930.0, 0.013, 0.8),
                    (2580.0, 0.011, 0.7),
                    (3470.0, 0.009, 0.5),
                    (4900.0, 0.007, 0.35),
                ],
                0.10,
            ),
            Kind::Landing { .. } => (
                &[
                    (71.0, 0.070, 1.6),
                    (118.0, 0.055, 1.5),
                    (176.0, 0.045, 1.2),
                    (263.0, 0.034, 0.9),
                    (391.0, 0.026, 0.7),
                    (640.0, 0.018, 0.5),
                    (1080.0, 0.012, 0.35),
                    (2150.0, 0.008, 0.20),
                ],
                0.07,
            ),
            Kind::Gear => (&[(128.0, 0.030, 1.3), (311.0, 0.018, 0.9), (930.0, 0.010, 0.6), (2300.0, 0.006, 0.5)], 0.05),
            _ => (&[], 0.0),
        };
        let modes = list.iter().map(|&(pitch, lasts, size)| Mode::new(pitch * (1.0 + noise.next() * bend), lasts, size)).collect();
        Voice { strike, age: -strike.wait, luck: noise.next() * 0.5 + 0.5, ring: Ring::default(), modes, bit: 0.0, chip: 0.0 }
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
        let happens = |rate: f32, noise: &mut Noise| noise.next() * 0.5 + 0.5 < rate * STEP;
        let (long, sound, echo) = match self.strike.kind {
            Kind::Bell(pitch) => {
                let s = wave(pitch) * fade(1.3)
                    + wave(pitch * 2.003) * fade(0.8) * 0.34
                    + wave(pitch * 3.01) * fade(0.45) * 0.20
                    + wave(pitch * 5.43) * fade(0.16) * 0.14;
                (1.6, s * (t * 700.0).min(1.0) * 0.55, 0.55)
            }
            Kind::Crash(hard) => {
                // The body folds in many small steps, fewer and fewer of them.
                let fold = 0.10 + 0.22 * hard;
                if happens(1100.0 * (0.25 + hard) * fade(fold * 1.6), noise) {
                    self.bit = (0.3 + noise.next().abs()) * fade(fold * 2.2);
                }
                self.bit *= 1.0 - STEP / 0.0016;
                let push = hiss * (fade(0.022) * 1.5 + self.bit * (0.6 + 0.9 * hard)) + floor;
                let dull = 1300.0 + 6500.0 * hard;
                let (_, push) = self.ring.run(push, dull, 0.7);
                let body: f32 = self.modes.iter_mut().map(|m| m.run(push)).sum();
                // What breaks off lands on the road behind.
                if t > 0.10 && happens(70.0 * hard * fade(1.1), noise) {
                    self.chip = noise.next().abs().powi(2);
                }
                self.chip *= 1.0 - STEP / 0.0025;
                let thud = drum(210.0, 62.0, 0.18 + 0.08 * hard) * 1.1;
                let s = ((body * 2.0 + push * 0.6 + thud) * (0.8 + 1.1 * hard)).tanh();
                (0.45 + 0.75 * hard, s * 0.95 + self.chip * hiss * 0.16 * hard, 0.32)
            }
            Kind::Landing { hard, quick } => {
                // The front wheels, then the rear ones, then the springs reach their end.
                let hit = |at: f32| if t < at { 0.0 } else { (-(t - at) / 0.007).exp() };
                let late = 0.034 + 0.018 * self.luck;
                let push = hiss * (hit(0.0) + hit(late) * 0.9) + (hit(late + 0.022) * 1.4 * (hard - 0.35).max(0.0)) * noise.next() + floor;
                let (_, push) = self.ring.run(push, 900.0 + 2600.0 * hard, 0.7);
                let body: f32 = self.modes.iter_mut().map(|m| m.run(push)).sum();
                let sink = drum(190.0, 58.0, 0.16 + 0.10 * hard) * 1.0;
                // Rubber that stood still gets up to speed.
                let chirp = (-((t - 0.030) / 0.030).powi(2)).exp() * quick;
                let pitch = 1180.0 - 2600.0 * t;
                let squeal = ((pitch * t * TAU).sin() * 0.6 + hiss * 0.5) * chirp * 0.20;
                (0.7, ((body * 4.4 + push * 1.3 + sink) * (0.7 + 0.9 * hard)).tanh() * 0.95 + squeal, 0.14)
            }
            Kind::Gear => {
                let push = hiss * (fade(0.012) + if t > 0.028 { (-(t - 0.028) / 0.002).exp() * 0.7 } else { 0.0 }) + floor;
                let body: f32 = self.modes.iter_mut().map(|m| m.run(push)).sum();
                (0.25, (body * 2.6 + drum(130.0, 62.0, 0.11) * 0.6).tanh(), 0.10)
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
            Kind::Whoosh => {
                let shape = (-((t - 0.13) / 0.10).powi(2)).exp();
                let (s, _) = self.ring.run(hiss, 420.0 + 1700.0 * shape, 1.1);
                (0.5, s * shape * 1.7, 0.2)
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

/// The space around: four echoes that feed each other.
struct Hall {
    lines: [Vec<f32>; 4],
    at: [usize; 4],
    dull: [Low; 4],
}

impl Hall {
    fn run(&mut self, v: f32) -> [f32; 2] {
        let mut out = [0.0; 4];
        for i in 0..4 {
            out[i] = self.dull[i].run(self.lines[i][self.at[i]], 3400.0);
        }
        let mean = out.iter().sum::<f32>() / 2.0;
        for i in 0..4 {
            let at = self.at[i];
            self.lines[i][at] = v + (out[i] - mean) * 0.80;
            self.at[i] = (at + 1) % self.lines[i].len();
        }
        [out[0] + out[2], out[1] + out[3]]
    }
}

pub struct Player {
    panel: Arc<Panel>,
    noise: Noise,
    count: u32,
    engine: Engine,
    tyres: Tyres,
    wind: Wind,
    voices: Vec<Voice>,
    hall: Hall,
    /// The dials as they are heard: rpm, gas, speed, slide, brake, boost, road, kerb, scrape, wet, volume, cut, soft.
    now: [f32; 13],
    shifts: f32,
    peak: f32,
    /// The right side of the pair whose left side went out last.
    right: Option<f32>,
}

impl Player {
    pub fn new(panel: Arc<Panel>) -> Player {
        Player {
            shifts: panel.shifts.get(),
            panel,
            noise: Noise(0x2545_f491),
            count: 0,
            engine: Engine::new(0),
            tyres: Tyres::default(),
            wind: Wind::default(),
            voices: Vec::new(),
            hall: Hall {
                lines: [1559, 1889, 2273, 2689].map(|n| vec![0.0; n]),
                at: [0; 4],
                dull: [Low::default(); 4],
            },
            now: [1300.0, 0.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0],
            peak: 0.0,
            right: None,
        }
    }

    fn pair(&mut self) -> [f32; 2] {
        if self.count % 128 == 0
            && let Ok(mut new) = self.panel.strikes.try_lock()
        {
            for strike in new.drain(..) {
                self.voices.push(Voice::new(strike, &mut self.noise));
            }
        }
        self.count = self.count.wrapping_add(1);
        let p = &self.panel;
        if p.volume.get() == 0.0 && self.now[10] < 1e-4 {
            self.voices.clear();
            return [0.0; 2];
        }
        let make = p.car.get() as usize % MAKES.len();
        if make != self.engine.make {
            self.engine = Engine::new(make);
        }
        // How long each dial takes: the throttle is quick, the rest is smooth.
        let want = [
            (p.rpm.get(), 0.016),
            (p.gas.get(), 0.012),
            (p.speed.get(), 0.03),
            (p.slide.get(), 0.05),
            (p.brake.get(), 0.04),
            (p.boost.get(), 0.06),
            (p.road.get(), 0.02),
            (p.kerb.get(), 0.015),
            (p.scrape.get(), 0.03),
            (p.wet.get(), 0.2),
            (p.volume.get(), 0.05),
            (p.cut.get(), 0.004),
            (p.soft.get(), 0.03),
        ];
        for (now, (want, time)) in self.now.iter_mut().zip(want) {
            ease(now, want, time);
        }
        let [rpm, gas, speed, slide, brake, boost, road, kerb, scrape, wet, volume, cut, soft] = self.now;
        let shifts = p.shifts.get();
        let shift = shifts != self.shifts;
        self.shifts = shifts;

        let noise = &mut self.noise;
        let engine = self.engine.run(rpm, gas, cut, speed, shift, noise);
        let tyres = self.tyres.run(&Feel { speed, slide, brake, road, kerb, soft, scrape, wet }, noise);
        let wind = self.wind.run(speed, boost, noise);
        let mut out = [0, 1].map(|s| engine[s] * 0.38 + tyres[s] + wind[s]);
        let mut echo = (engine[0] + engine[1]) * 0.022 + (tyres[0] + tyres[1]) * 0.05;
        self.voices.retain_mut(|voice| {
            let Some((sound, far)) = voice.run(noise) else { return false };
            let pan = voice.strike.pan * 0.6;
            out[0] += sound * (1.0 - pan).min(1.0);
            out[1] += sound * (1.0 + pan).min(1.0);
            echo += sound * far;
            true
        });
        let far = self.hall.run(echo * 0.5);
        // Loud moments push everything else down a little, like in a film.
        let loudest = out[0].abs().max(out[1].abs());
        let time = if loudest > self.peak { 0.004 } else { 0.22 };
        ease(&mut self.peak, loudest, time);
        let press = if self.peak > 0.50 { (0.50 / self.peak).powf(0.55) } else { 1.0 };
        [0, 1].map(|s| ((out[s] * press + far[s] * 0.34) * volume).tanh())
    }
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
        for (dial, v) in [(&panel.volume, 1.0), (&panel.rpm, 9600.0), (&panel.gas, 1.0), (&panel.speed, 100.0), (&panel.boost, 1.0), (&panel.road, 1.0)] {
            dial.set(v);
        }
        for dial in [&panel.slide, &panel.brake, &panel.kerb, &panel.soft, &panel.scrape, &panel.wet] {
            dial.set(1.0);
        }
        for kind in [Kind::Bell(1318.5), Kind::Crash(1.0), Kind::Landing { hard: 1.0, quick: 1.0 }, Kind::Gear, Kind::Splash, Kind::Whoosh, Kind::Tick] {
            panel.strikes.lock().unwrap().push(Strike { kind, loud: 1.0, wait: 0.1, pan: 1.0 });
        }
        for second in 0..4 {
            panel.gas.set((second % 2) as f32);
            let loud = player.by_ref().take(RATE as usize * 2).fold(0.0, |sum, v| sum + v.abs()) / RATE as f32 / 2.0;
            assert!(loud > 0.02 && loud < 0.9, "loudness {loud} in second {second}");
        }
        assert!(player.voices.is_empty());
    }
}
