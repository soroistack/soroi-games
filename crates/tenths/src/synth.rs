//! The sound itself, sample by sample. Every cylinder fires into a pipe, tyres stick and slip, and knocks ring like the
//! metal they come from. The game only turns the dials.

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
    pub rpm: Dial,
    pub gas: Dial,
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
    pub scrape: Dial,
    pub wet: Dial,
    pub strikes: Mutex<Vec<Strike>>,
}

#[derive(Clone, Copy, PartialEq)]
pub enum Kind {
    /// Hertz.
    Bell(f32),
    Knock,
    Landing,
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

const CYLINDERS: usize = 8;

struct Bank {
    first: Pipe,
    second: Pipe,
    still: Low,
    tone: Ring,
    bright: Ring,
    chest: Ring,
}

struct Engine {
    /// Through one full cycle of all cylinders, 0 to 1.
    phase: f32,
    next: usize,
    /// Seconds since each cylinder fired, and how hard.
    fired: [(f32, f32); CYLINDERS],
    banks: [Bank; 2],
    spool: f32,
    blow: f32,
    blow_tone: Ring,
    whistle: f32,
    whine: f32,
    pops: f32,
    had_gas: f32,
    intake: Ring,
}

impl Engine {
    fn new() -> Engine {
        let bank = |long: f32| Bank {
            first: Pipe::new(long, -0.58, 2600.0),
            second: Pipe::new(long * 0.31, 0.38, 4200.0),
            still: Low::default(),
            tone: Ring::default(),
            bright: Ring::default(),
            chest: Ring::default(),
        };
        Engine {
            phase: 0.0,
            next: 0,
            fired: [(1.0, 0.0); CYLINDERS],
            banks: [bank(0.0061), bank(0.0068)],
            spool: 0.0,
            blow: 0.0,
            blow_tone: Ring::default(),
            whistle: 0.0,
            whine: 0.0,
            pops: 0.0,
            had_gas: 0.0,
            intake: Ring::default(),
        }
    }

    fn run(&mut self, rpm: f32, gas: f32, speed: f32, crack: bool, noise: &mut Noise) -> [f32; 2] {
        // No two cylinders are quite the same. That is what makes it growl.
        const HARD: [f32; CYLINDERS] = [1.0, 0.74, 1.16, 0.84, 0.92, 1.22, 0.72, 1.06];
        const LATE: [f32; CYLINDERS] = [0.0, 0.008, -0.003, 0.005, -0.006, 0.004, 0.009, -0.004];
        let revs = rpm / 8600.0;
        if self.had_gas > 0.5 && gas < 0.5 {
            if rpm > 4200.0 {
                self.pops = revs;
            }
            if self.spool > 0.4 {
                self.blow = self.spool;
            }
        }
        self.had_gas = gas;
        self.pops *= 1.0 - STEP / 0.45;
        if crack {
            self.pops = self.pops.max(0.8);
        }

        self.phase += rpm / 120.0 * STEP;
        while self.phase >= (self.next as f32 + LATE[self.next % CYLINDERS]) / CYLINDERS as f32 {
            let i = self.next % CYLINDERS;
            let mut hard = HARD[i] * (0.24 + 0.76 * gas) * (1.0 + noise.next() * (0.16 - 0.11 * gas));
            // Fuel that burns late, in the pipe.
            if gas < 0.6 && noise.next() * 0.5 + 0.5 < self.pops * 0.30 {
                hard += 1.3 + noise.next().abs() * 1.7;
            }
            self.fired[i] = (0.0, hard);
            self.next += 1;
            if self.next >= CYLINDERS {
                self.next = 0;
                self.phase -= 1.0;
                break;
            }
        }
        let quick = 0.00105 - 0.00068 * revs.min(1.0);
        let mut out = [0.0; 2];
        let mut breath = 0.0;
        for (b, bank) in self.banks.iter_mut().enumerate() {
            let mut push = 0.0;
            for i in (b..CYLINDERS).step_by(2) {
                let (age, hard) = &mut self.fired[i];
                let t = *age / quick;
                if t < 14.0 {
                    push += *hard * t * (1.0 - t).exp();
                    *age += STEP;
                }
            }
            breath += push;
            let push = push + noise.next() * push * 0.22;
            let push = push - bank.still.run(push, 30.0);
            let sound = bank.first.run(push);
            let sound = bank.second.run(sound);
            let hot = (sound * (0.55 + 0.75 * gas)).tanh();
            // Wide open it is bright, off the gas the sound stays in the pipe.
            let cutoff = 420.0 + (900.0 + 5200.0 * revs) * (0.16 + 0.84 * gas);
            let (_, body) = bank.tone.run(hot, cutoff, 0.85);
            let (edge, _) = bank.bright.run(hot, 1500.0 + 1300.0 * revs, 1.4);
            let (chest, _) = bank.chest.run(hot, 85.0 + 75.0 * revs, 0.9);
            out[b] = body * 0.58 + edge * (0.12 + 0.46 * gas * revs) + chest * 0.75;
        }

        let (air, _) = self.intake.run(breath * 0.35 + noise.next() * breath * 0.5, 330.0 + 620.0 * revs, 2.2);
        let load = gas * (rpm / 5200.0).min(1.0);
        let time = if load > self.spool { 0.65 } else { 0.35 };
        ease(&mut self.spool, load, time);
        self.whistle = (self.whistle + (2300.0 + 5200.0 * self.spool) * STEP) % 1.0;
        self.whine = (self.whine + speed * 27.0 * STEP) % 2.0;
        self.blow *= 1.0 - STEP / 0.16;
        let flutter = 0.6 + 0.4 * (self.blow * 24.0).sin();
        let (hiss, _) = self.blow_tone.run(noise.next(), 1500.0 + 2600.0 * self.blow, 1.1);
        let middle = air * gas * 0.30
            + (self.whistle * TAU).sin() * self.spool.powi(3) * 0.010
            + ((self.whine * TAU).sin() + 0.5 * (self.whine * 1.5 * TAU).sin()) * (speed / 75.0).min(1.2) * (0.35 + 0.65 * gas) * 0.013
            + hiss * self.blow.powf(1.3) * flutter * 0.42;
        let strong = 0.50 + 0.50 * revs;
        // One bank from each side.
        [0, 1].map(|s| (out[s] * 0.66 + out[1 - s] * 0.34) * strong + middle)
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
    metal: [Ring; 3],
    shake: f32,
}

struct Feel {
    speed: f32,
    slide: f32,
    brake: f32,
    road: f32,
    kerb: f32,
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
        let grip = f.slide.powf(1.25) * f.road * quick.min(1.0);
        let howl = howl * rough * grip * (1.0 - 0.72 * f.wet) * 0.52;
        let (rub, _) = self.rub.run(noise.next(), 640.0 + 500.0 * quick, 0.8);
        let rub = rub * (grip * 0.30 + f.brake * f.road * quick * 0.26);

        let go = (f.speed / 70.0).min(1.3);
        let roll = self.roll.run(noise.next(), 90.0 + 260.0 * go) * go * f.road * 0.95;
        let wash = noise.next();
        let wash = (wash - self.spray.run(wash, 2400.0)) * f.wet * f.road * go * (0.10 + 0.10 * f.slide);

        // Kerb stones hit the wheels one by one.
        self.kerb = (self.kerb + f.speed / 0.95 * STEP) % 1.0;
        let stone = (self.kerb * TAU).sin().max(0.0).powi(5);
        let bump = self.deep.run(stone * (1.0 + noise.next() * 0.7), 420.0) * f.kerb * f.road * go.min(1.0) * 0.75;

        let mut metal = 0.0;
        for (ring, pitch) in self.metal.iter_mut().zip([870.0, 1930.0, 3310.0]) {
            metal += ring.run(noise.next(), pitch * (0.94 + 0.10 * go), 9.0).0;
        }
        let metal = metal * f.scrape * (0.35 + 0.65 * go) * 0.55;
        let both = howl + rub + bump + metal;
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

struct Voice {
    strike: Strike,
    age: f32,
    /// Makes each knock a little different.
    luck: f32,
    ring: Ring,
}

impl Voice {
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
        let (long, sound, echo) = match self.strike.kind {
            Kind::Bell(pitch) => {
                let s = wave(pitch) * fade(1.3)
                    + wave(pitch * 2.003) * fade(0.8) * 0.34
                    + wave(pitch * 3.01) * fade(0.45) * 0.20
                    + wave(pitch * 5.43) * fade(0.16) * 0.14;
                (1.6, s * (t * 700.0).min(1.0) * 0.55, 0.55)
            }
            Kind::Knock => {
                let base = 250.0 + 170.0 * self.luck;
                let mut s = drum(105.0, 46.0, 0.30) * 1.5;
                for (i, times) in [1.0, 1.73, 2.62, 3.91, 5.34, 7.1].into_iter().enumerate() {
                    s += wave(base * times) * fade(0.42 / (1.0 + i as f32 * 0.7)) * 0.30;
                }
                let (_, crunch) = self.ring.run(noise.next(), 3800.0 * fade(0.5) + 300.0, 0.7);
                (0.6, s + crunch * fade(0.16) * 1.5, 0.30)
            }
            Kind::Landing => {
                let (_, dust) = self.ring.run(noise.next(), 700.0, 0.7);
                (0.6, drum(92.0, 37.0, 0.42) * 1.5 + dust * fade(0.22) * 1.1 + wave(410.0 + 90.0 * self.luck) * fade(0.09) * 0.25, 0.12)
            }
            Kind::Splash => {
                let (_, s) = self.ring.run(noise.next(), 420.0 + 5200.0 * fade(1.1), 0.75);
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
                let (s, _) = self.ring.run(noise.next(), 420.0 + 1700.0 * shape, 1.1);
                (0.5, s * shape * 1.7, 0.2)
            }
            Kind::Tick => (0.06, wave(1650.0) * fade(0.035) + wave(2490.0) * fade(0.02) * 0.4, 0.2),
        };
        (t < long).then_some((sound * self.strike.loud, echo))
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
    /// The dials as they are heard: rpm, gas, speed, slide, brake, boost, road, kerb, scrape, wet, volume.
    now: [f32; 11],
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
            engine: Engine::new(),
            tyres: Tyres::default(),
            wind: Wind::default(),
            voices: Vec::new(),
            hall: Hall {
                lines: [1559, 1889, 2273, 2689].map(|n| vec![0.0; n]),
                at: [0; 4],
                dull: [Low::default(); 4],
            },
            now: [1300.0, 0.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0],
            peak: 0.0,
            right: None,
        }
    }

    fn pair(&mut self) -> [f32; 2] {
        if self.count % 128 == 0
            && let Ok(mut new) = self.panel.strikes.try_lock()
        {
            for strike in new.drain(..) {
                let luck = self.noise.next() * 0.5 + 0.5;
                self.voices.push(Voice { strike, age: -strike.wait, luck, ring: Ring::default() });
            }
        }
        self.count = self.count.wrapping_add(1);
        let p = &self.panel;
        if p.volume.get() == 0.0 && self.now[10] < 1e-4 {
            self.voices.clear();
            return [0.0; 2];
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
        ];
        for (now, (want, time)) in self.now.iter_mut().zip(want) {
            ease(now, want, time);
        }
        let [rpm, gas, speed, slide, brake, boost, road, kerb, scrape, wet, volume] = self.now;
        let shifts = p.shifts.get();
        let crack = shifts != self.shifts;
        self.shifts = shifts;

        let noise = &mut self.noise;
        let engine = self.engine.run(rpm, gas, speed, crack, noise);
        let tyres = self.tyres.run(&Feel { speed, slide, brake, road, kerb, scrape, wet }, noise);
        let wind = self.wind.run(speed, boost, noise);
        let mut out = [0, 1].map(|s| engine[s] * 0.62 + tyres[s] + wind[s]);
        let mut echo = (engine[0] + engine[1]) * 0.030 + (tyres[0] + tyres[1]) * 0.05;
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
        for dial in [&panel.slide, &panel.brake, &panel.kerb, &panel.scrape, &panel.wet] {
            dial.set(1.0);
        }
        for kind in [Kind::Bell(1318.5), Kind::Knock, Kind::Landing, Kind::Splash, Kind::Whoosh, Kind::Tick] {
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
