//! The motors. Each spark sends a push down its own header, the pushes meet in the pipes and steepen there, and the body
//! answers. Around that: air that goes in, turbo or blower, gears, valves, and fuel that burns too late.

use std::f32::consts::{E, PI, TAU};

use super::breath::Breath;
use super::{Low, Noise, Pipe, RATE, STEP, ease};

/// How many samples the colour of an exhaust lasts.
const TAPS: usize = 1024;
/// Samples between two looks at the slow things.
const SLOW: u32 = 32;
/// Room for a push that is still on its way down a header.
const HEADER: usize = 256;
/// All cylinders share one pipe, heard on both sides.
const BOTH: usize = 2;

/// What the car asks of its motor now.
pub struct Drive {
    pub rpm: f32,
    /// How far the throttle is open.
    pub gas: f32,
    /// -1 the motor holds the car back, 1 it pulls as hard as it can.
    pub load: f32,
    /// 1 while the limiter takes the spark away.
    pub cut: f32,
    /// Metres per second.
    pub speed: f32,
    /// 1 to 6, eased from one to the next.
    pub gear: f32,
    /// 1 with the wheels in the air or spinning freely.
    pub spin: f32,
    /// 1 with all wheels on the road.
    pub road: f32,
}

/// What makes one motor sound unlike another.
pub struct Make {
    /// Where its revs stop.
    limit: f32,
    /// In the order they fire: the pipe each cylinder fires into, how hard, and how many milliseconds its header takes.
    order: &'static [(usize, f32, f32)],
    /// How far it turns when the dial says 1.
    quick: f32,
    /// Seconds the sound takes through the two pipes.
    long: [f32; 2],
    /// How loud the body answers at 90, 180, 360, 720, 1440, 2880 and 5760 hertz.
    colour: [f32; 7],
    drive: f32,
    /// How much loud pushes steepen on their way out, as in a trumpet.
    rasp: f32,
    /// How unevenly it turns over at idle.
    lope: f32,
    /// The pitch of the air box and of the trumpets in it, and how loud the air roars.
    air: [f32; 2],
    roar: f32,
    turbo: f32,
    blower: f32,
    gears: f32,
    valves: f32,
    pops: f32,
    crack: f32,
    /// Seconds fuel stays in the pipes off the gas.
    linger: f32,
    /// Air that rushes through the body, and the wings that carry off the ground.
    jet: f32,
    /// How much is heard of it when it holds the car back.
    hold: f32,
    level: f32,
}

pub const MAKES: [Make; 8] = [
    // Eight cylinders that never take turns evenly between the sides: a deep, rolling beat, and a small blower on top.
    Make {
        limit: 8600.0,
        order: &[(0, 1.0, 0.3), (1, 0.82, 1.9), (1, 1.12, 0.6), (0, 0.90, 2.3), (1, 0.96, 1.2), (0, 1.16, 0.9), (0, 0.80, 1.7), (1, 1.06, 0.2)],
        quick: 0.86,
        long: [0.0071, 0.0079],
        colour: [1.2, 1.5, 1.3, 1.1, 1.1, 0.9, 0.40],
        drive: 1.5,
        rasp: 2.0,
        lope: 1.0,
        air: [165.0, 520.0],
        roar: 0.9,
        turbo: 0.0,
        blower: 1.0,
        gears: 0.25,
        valves: 0.8,
        pops: 1.0,
        crack: 1.4,
        linger: 0.75,
        jet: 0.0,
        hold: 1.0,
        level: 1.08,
    },
    // Ten small ones that scream, with even headers and straight cut gears.
    Make {
        limit: 8600.0,
        order: &[(0, 1.0, 0.20), (1, 0.86, 0.45), (0, 1.14, 0.05), (1, 0.84, 0.15), (0, 0.90, 0.50), (1, 1.16, 0.10), (0, 0.84, 0.30), (1, 1.06, 0.55), (0, 1.12, 0.12), (1, 0.90, 0.32)],
        quick: 1.52,
        long: [0.0052, 0.0036],
        colour: [1.0, 1.2, 1.1, 1.0, 1.4, 1.4, 0.75],
        drive: 1.3,
        rasp: 4.0,
        lope: 0.35,
        air: [390.0, 1250.0],
        roar: 1.25,
        turbo: 0.0,
        blower: 0.0,
        gears: 1.5,
        valves: 1.0,
        pops: 0.6,
        crack: 1.7,
        linger: 0.75,
        jet: 0.0,
        hold: 0.85,
        level: 0.90,
    },
    // Five in a row and a big turbo.
    Make {
        limit: 8600.0,
        order: &[(BOTH, 1.0, 0.1), (BOTH, 0.78, 0.9), (BOTH, 1.14, 0.4), (BOTH, 0.88, 1.3), (BOTH, 1.05, 0.7)],
        quick: 0.92,
        long: [0.0088, 0.0082],
        colour: [1.4, 1.1, 1.3, 1.3, 1.0, 0.8, 0.40],
        drive: 1.9,
        rasp: 2.6,
        lope: 0.6,
        air: [230.0, 700.0],
        roar: 0.7,
        turbo: 1.0,
        blower: 0.0,
        gears: 0.35,
        valves: 0.8,
        pops: 1.7,
        crack: 1.5,
        linger: 0.75,
        jet: 0.0,
        hold: 0.9,
        level: 0.86,
    },
    // A flat six with a dry rasp and valves you can hear.
    Make {
        limit: 8600.0,
        order: &[(0, 1.0, 0.1), (1, 0.90, 0.7), (0, 1.08, 0.5), (1, 0.84, 0.2), (0, 0.94, 0.9), (1, 1.12, 0.4)],
        quick: 1.0,
        long: [0.0062, 0.0066],
        colour: [1.2, 1.2, 1.0, 1.2, 1.5, 1.2, 0.60],
        drive: 1.6,
        rasp: 5.0,
        lope: 0.5,
        air: [310.0, 940.0],
        roar: 1.15,
        turbo: 0.0,
        blower: 0.0,
        gears: 0.30,
        valves: 1.5,
        pops: 1.1,
        crack: 1.2,
        linger: 0.75,
        jet: 0.0,
        hold: 1.1,
        level: 1.10,
    },
    // Wasp: four tiny ones out of a motorbike, through short pipes, and a gearbox that sings.
    Make {
        limit: 13000.0,
        order: &[(0, 1.0, 0.05), (1, 0.80, 0.38), (1, 1.16, 0.12), (0, 0.90, 0.28)],
        quick: 1.0,
        long: [0.0027, 0.0031],
        colour: [0.5, 0.7, 1.0, 1.3, 1.6, 1.6, 0.95],
        drive: 1.6,
        rasp: 4.5,
        lope: 0.4,
        air: [430.0, 1400.0],
        roar: 1.2,
        turbo: 0.0,
        blower: 0.0,
        gears: 1.7,
        valves: 1.3,
        pops: 0.6,
        crack: 1.8,
        linger: 0.45,
        jet: 0.0,
        hold: 0.85,
        level: 1.12,
    },
    // Bison: eight huge ones that stumble over each other, with a blower on top.
    Make {
        limit: 6200.0,
        order: &[(0, 1.12, 0.4), (1, 0.74, 2.6), (0, 0.98, 1.3), (1, 1.20, 0.5), (1, 0.70, 2.9), (0, 1.16, 0.8), (1, 0.92, 1.9), (0, 0.80, 2.3)],
        quick: 1.0,
        long: [0.0112, 0.0127],
        colour: [2.0, 1.9, 1.4, 0.9, 0.8, 0.7, 0.35],
        drive: 1.8,
        rasp: 1.6,
        lope: 1.5,
        air: [120.0, 380.0],
        roar: 0.9,
        turbo: 0.0,
        blower: 1.8,
        gears: 0.12,
        valves: 0.6,
        pops: 2.0,
        crack: 1.6,
        linger: 1.2,
        jet: 0.0,
        hold: 1.1,
        level: 1.25,
    },
    // Lynx: five that limp, a big turbo that chokes when you lift, and bangs on the line.
    Make {
        limit: 7600.0,
        order: &[(BOTH, 1.10, 0.1), (BOTH, 0.72, 1.6), (BOTH, 1.18, 0.5), (BOTH, 0.80, 2.1), (BOTH, 1.0, 0.9)],
        quick: 1.0,
        long: [0.0078, 0.0069],
        colour: [1.1, 1.3, 1.0, 1.5, 1.5, 1.1, 0.55],
        drive: 1.9,
        rasp: 3.2,
        lope: 0.9,
        air: [260.0, 800.0],
        roar: 0.7,
        turbo: 1.3,
        blower: 0.0,
        gears: 0.9,
        valves: 0.9,
        pops: 2.2,
        crack: 1.6,
        linger: 0.85,
        jet: 0.0,
        hold: 1.0,
        level: 0.90,
    },
    // Kite: twelve that melt into one hum, and air that rushes through the body.
    Make {
        limit: 10500.0,
        order: &[(0, 1.0, 0.1), (1, 0.90, 0.3), (0, 1.10, 0.2), (1, 1.04, 0.1), (0, 0.88, 0.4), (1, 1.08, 0.1), (0, 1.02, 0.3), (1, 0.92, 0.2), (0, 1.12, 0.1), (1, 0.98, 0.4), (0, 0.90, 0.1), (1, 1.06, 0.2)],
        quick: 1.0,
        long: [0.0050, 0.0035],
        colour: [1.2, 1.4, 1.4, 1.1, 0.9, 0.7, 0.35],
        drive: 1.2,
        rasp: 2.2,
        lope: 0.15,
        air: [340.0, 1000.0],
        roar: 0.8,
        turbo: 0.0,
        blower: 0.0,
        gears: 0.25,
        valves: 0.5,
        pops: 0.15,
        crack: 0.4,
        linger: 0.5,
        jet: 1.0,
        hold: 0.6,
        level: 1.0,
    },
];

/// The answer of metal, pipe and road to one sharp push. Every pitch comes back as loud as the colour says, only at its
/// own moment, the deep ones last. No pitch rings longer than its neighbours, so the motor never sounds like a pipe.
fn answer(colour: &[f32; 7], seed: u32) -> Vec<f32> {
    let mut noise = Noise(seed);
    let circle: Vec<f32> = (0..TAPS).map(|i| (i as f32 / TAPS as f32 * TAU).cos()).collect();
    let mut out = vec![0.0f32; TAPS];
    let mut turn = 0.0;
    for k in 1..TAPS / 2 {
        let pitch = k as f32 * RATE as f32 / TAPS as f32;
        let at = (pitch / 90.0).log2().clamp(0.0, 5.999);
        let i = at as usize;
        let loud = colour[i] + (colour[i + 1] - colour[i]) * at.fract();
        let size = loud * (1.0 + 0.18 * noise.next()) * (300.0 / pitch.max(110.0)).powf(0.42) * (pitch / 60.0).min(1.0);
        // How many samples later than the push it comes.
        turn += (20.0 + 210.0 * (120.0 / (pitch + 120.0)).sqrt() * (1.0 + 0.75 * noise.next())) % TAPS as f32;
        for (i, v) in out.iter_mut().enumerate() {
            *v += size * circle[(i * k + TAPS * 512 - turn as usize) % TAPS];
        }
    }
    for (i, v) in out.iter_mut().enumerate() {
        *v *= (1.0 - i as f32 / TAPS as f32).powf(0.7);
    }
    let size = out.iter().map(|v| v * v).sum::<f32>().sqrt();
    // Backwards, the way it is read.
    out.iter().rev().map(|v| v / size).collect()
}

/// Close to a sine, for a phase from 0 to 1, and much cheaper.
fn wave(phase: f32) -> f32 {
    let x = phase * 2.0 - 1.0;
    -4.0 * x * (1.0 - x.abs())
}

fn turn(phase: &mut f32, pitch: f32) {
    *phase = (*phase + pitch * STEP).fract();
}

/// Teeth, lobes and blades: air and metal rush around one pitch and never settle on it, so it whirs and does not whistle.
#[derive(Default)]
struct Whir {
    phase: f32,
    sway: [Low; 2],
}

impl Whir {
    /// `wide` is how many hertz it spreads to each side.
    fn run(&mut self, pitch: f32, wide: f32, noise: &mut Noise) -> f32 {
        turn(&mut self.phase, pitch);
        let k = TAU * wide * STEP;
        // As loud for every width.
        let even = (6.0 / k).sqrt();
        let [a, b] = &mut self.sway;
        let (a, b) = (a.run(noise.next(), wide) * even, b.run(noise.next(), wide) * even);
        let other = (self.phase + 0.25).fract();
        wave(self.phase) * (a + 0.25) + wave(other) * b + 0.5 * wave((self.phase * 2.0).fract()) * b
    }
}

/// A `Ring` that is tuned now and then instead of at every sample.
#[derive(Default)]
struct Band {
    a: f32,
    b: f32,
    g: f32,
    k: f32,
    d: f32,
}

impl Band {
    fn tune(&mut self, pitch: f32, q: f32) {
        self.g = (PI * (pitch * STEP).clamp(0.0005, 0.4)).tan();
        self.k = 1.0 / q;
        self.d = 1.0 / (1.0 + self.g * (self.g + self.k));
    }

    /// What is around the pitch and what is below it.
    fn run(&mut self, v: f32) -> (f32, f32) {
        let high = (v - (self.k + self.g) * self.a - self.b) * self.d;
        let band = high * self.g + self.a;
        self.a = high * self.g + band;
        let low = band * self.g + self.b;
        self.b = band * self.g + low;
        (band * self.k, low)
    }
}

/// One exhaust.
struct Side {
    /// Pushes on their way down the headers.
    header: [f32; HEADER],
    /// The valve opens with a sharp push, then the piston drives out the rest.
    sharp: [f32; 2],
    slow: [f32; 2],
    /// Fuel that burns in the pipe: how hard now, and how fast it is over.
    bang: f32,
    fade: f32,
    still: Low,
    edge: Low,
    /// The last samples of the pipe in which loud pushes run ahead of quiet ones.
    horn: [f32; 32],
    first: Pipe,
    second: Pipe,
    tone: [Low; 2],
    chest: Band,
    answer: Vec<f32>,
    /// The last pushes, twice in a row, so they can always be read in one piece.
    past: Vec<f32>,
}

impl Side {
    fn new(m: &Make, i: usize, seed: u32) -> Side {
        Side {
            header: [0.0; HEADER],
            sharp: [0.0; 2],
            slow: [0.0; 2],
            bang: 0.0,
            fade: 1.0 - STEP / 0.003,
            still: Low::default(),
            edge: Low::default(),
            horn: [0.0; 32],
            first: Pipe::new(m.long[i], -0.36, 3200.0),
            second: Pipe::new(m.long[i] * 0.37, 0.20, 5000.0),
            tone: [Low::default(); 2],
            chest: Band::default(),
            answer: answer(&m.colour, seed),
            past: vec![0.0; TAPS * 2],
        }
    }

    /// Loud air is hot and fast: the front of a hard push catches up with the push before it.
    fn steepen(&mut self, at: usize, v: f32, rasp: f32) -> f32 {
        self.horn[at % 32] = v;
        let back = 14.0 - (self.horn[(at + 18) % 32] * rasp).clamp(-12.0, 12.0);
        let i = back as usize;
        let (a, b) = (self.horn[(at + 32 - i) % 32], self.horn[(at + 31 - i) % 32]);
        a + (b - a) * back.fract()
    }

    fn body(&mut self, at: usize, v: f32) -> f32 {
        let at = at % TAPS;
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

/// What the slow look worked out for the samples until the next one.
#[derive(Default)]
struct Now {
    revs: f32,
    gas: f32,
    /// How much the motor pulls and how much it holds back.
    pull: f32,
    coast: f32,
    /// How far the sound is let out: the throttle and the load together.
    open: f32,
    spark: f32,
    cut: f32,
    lope: f32,
    /// Full cycles in a sample.
    rate: f32,
    /// Turns of the crank in a second.
    crank: f32,
    /// How fast a push is over.
    snap: f32,
    cutoff: f32,
    strong: f32,
}

pub struct Engine {
    pub make: usize,
    m: &'static Make,
    count: u32,
    at: usize,
    now: Now,
    /// Through one full cycle of all cylinders, 0 to 1.
    phase: f32,
    next: usize,
    /// No spark comes exactly on time.
    pace: f32,
    sway: Low,
    lope: Low,
    /// Fuel that a cylinder kept because it did not burn.
    rich: [f32; 12],
    /// Fuel in the pipes.
    fuel: f32,
    /// The bang that waits for the next spark after a gear went up, and seconds until the spark is back.
    crack: f32,
    hush: f32,
    /// How much it is still between two gears.
    swap: f32,
    blip: f32,
    had_gas: f32,
    sides: [Side; 2],
    suck: [f32; 2],
    box_: Band,
    trumpet: Band,
    tap: f32,
    half: bool,
    valves: Band,
    grain: Low,
    shaft: f32,
    teeth: Whir,
    lobes: Whir,
    spool: f32,
    blades: Whir,
    whoosh: Band,
    blow: f32,
    puff: Band,
    /// Air that beats back through the turbo when the throttle shuts, and where it is in one beat.
    flutter: f32,
    flap: f32,
    beat: Band,
    breath: Breath,
}

impl Engine {
    pub fn new(make: usize) -> Engine {
        let all: &'static [Make; 8] = &MAKES;
        let m = &all[make];
        Engine {
            make,
            m,
            count: 0,
            at: 0,
            now: Now::default(),
            phase: 0.0,
            next: 0,
            pace: 1.0,
            sway: Low::default(),
            lope: Low::default(),
            rich: [0.0; 12],
            fuel: 0.0,
            crack: 0.0,
            hush: 0.0,
            swap: 0.0,
            blip: 0.0,
            had_gas: 0.0,
            sides: [0, 1].map(|i| Side::new(m, i, 0x51ed_270b + 977 * (make * 2 + i) as u32)),
            suck: [0.0; 2],
            box_: Band::default(),
            trumpet: Band::default(),
            tap: 0.0,
            half: false,
            valves: Band::default(),
            grain: Low::default(),
            shaft: 0.0,
            teeth: Whir::default(),
            lobes: Whir::default(),
            spool: 0.0,
            blades: Whir::default(),
            whoosh: Band::default(),
            blow: 0.0,
            puff: Band::default(),
            flutter: 0.0,
            flap: 0.0,
            beat: Band::default(),
            breath: Breath::default(),
        }
    }

    fn look(&mut self, d: &Drive, noise: &mut Noise) {
        let m = self.m;
        let dt = SLOW as f32 * STEP;
        let revs = (d.rpm / m.limit).clamp(0.03, 1.3);
        let turn = (d.rpm / 8600.0 * m.quick).min(1.6);
        self.blip *= 1.0 - dt / 0.10;
        self.hush = (self.hush - dt).max(0.0);
        let gas = d.gas.clamp(0.0, 1.0).max(self.blip * 0.6);
        let cut = if self.hush > 0.0 { 1.0 } else { d.cut.clamp(0.0, 1.0) };
        let pull = d.load.clamp(0.0, 1.0) * (1.0 - 0.4 * d.spin.clamp(0.0, 1.0)) * gas;
        // Between two gears it holds back at once, however short that is.
        self.swap *= 1.0 - dt / 0.16;
        let coast = (-d.load).clamp(0.0, 1.0).max(self.swap) * (1.0 - gas);
        let idle = (1.0 - revs / 0.30).max(0.0) * (1.0 - gas);
        // The pipes are still full and hot then, so it stays louder than when you lift.
        let held = coast * m.hold + 1.6 * self.swap * (1.0 - gas);

        if self.had_gas > 0.5 && gas <= 0.5 {
            if revs > 0.35 {
                self.fuel = self.fuel.max((revs * 1.1).min(1.0));
            }
            if self.spool > 0.3 {
                self.blow = self.spool;
                self.flutter = self.spool * (0.75 + 0.25 * noise.next());
                self.flap = 0.0;
            }
        }
        self.had_gas = gas;
        // On the gas the pipes are clean again soon. Off it the last fuel takes a while.
        self.fuel *= 1.0 - dt / if gas > 0.5 { 0.14 } else { m.linger };
        self.fuel += (0.85 - self.fuel).max(0.0) * cut * dt / 0.05 + 1e-7;

        let open = gas * (0.45 + 0.55 * pull);
        let lope = m.lope * idle;
        let sway = self.sway.run(noise.next(), 4.0 * SLOW as f32) * 0.07;
        let stumble = self.lope.run(noise.next(), 2.6 * SLOW as f32) * 1.6 * lope;
        let crank = revs * m.limit * m.quick / 60.0 * (1.0 + sway + stumble.clamp(-0.14, 0.14));
        let quick = 0.00125 / (1.0 + 2.1 * turn) * (1.0 + 0.7 * coast);
        self.now = Now {
            revs,
            gas,
            pull,
            coast,
            open,
            spark: (0.24 + 0.28 * gas + 0.48 * pull + 0.20 * held) * (1.0 + stumble * 2.0).max(0.2),
            cut,
            lope,
            rate: crank * 0.5 * STEP,
            crank,
            snap: 1.0 - (-STEP / quick).exp(),
            cutoff: 460.0 + 500.0 * idle + (500.0 + 1300.0 * revs) * held + (1500.0 + 8500.0 * revs) * (0.05 + 0.95 * open),
            strong: (0.62 + 0.38 * revs) * (1.0 + 1.3 * idle) * m.level,
        };

        for side in &mut self.sides {
            side.chest.tune(72.0 + 62.0 * revs, 0.8);
        }
        self.box_.tune(m.air[0] * (0.85 + 0.45 * revs), 1.5);
        self.trumpet.tune(m.air[1] * (0.90 + 0.25 * revs), 1.3);
        self.valves.tune(2900.0 + 900.0 * revs, 1.4);

        if m.turbo > 0.0 {
            let want = gas * (1.0 - 0.5 * cut) * (revs * 1.45).min(1.0) * (0.55 + 0.45 * pull);
            // Slow air takes long to get the wheel going.
            let time = if want > self.spool { 0.28 + 0.80 * (1.0 - revs).max(0.0) } else { 0.60 };
            ease(&mut self.spool, want, time / SLOW as f32);
            // The valve shuts when the throttle opens again.
            let shut = if gas > 0.5 { 0.03 } else { 0.17 };
            self.blow = self.blow * (1.0 - dt / shut) + 1e-7;
            self.flutter = self.flutter * (1.0 - dt / (shut * 1.9)) + 1e-7;
            self.whoosh.tune(1500.0 + 3000.0 * self.spool, 0.8);
            self.puff.tune(900.0 + 2700.0 * self.blow, 1.0);
            self.beat.tune(700.0 + 900.0 * self.flutter, 1.2);
        }
    }

    /// One cylinder fires, `ago` samples before now.
    fn fire(&mut self, ago: f32, noise: &mut Noise) {
        let n = &self.now;
        let (pipe, hard, header) = self.m.order[self.next];
        let rich = &mut self.rich[self.next];
        let mut size = hard * n.spark * (1.0 + noise.next() * (0.10 + 0.12 * (1.0 - n.gas) + 0.5 * n.lope));
        let luck = noise.next() * 0.5 + 0.5;
        if n.cut > 0.5 {
            size *= 0.07;
            *rich = (*rich + 0.35).min(0.9);
        } else if luck < n.coast * 0.55 {
            // Too thin to burn. What is left makes the next one harder: that is the burble.
            size *= 0.25;
            *rich = (*rich + 0.4).min(0.9);
        } else {
            size *= 1.0 + *rich * (1.0 + 0.8 * n.coast);
            *rich = 0.0;
        }

        let mut bang = 0.0;
        if self.crack > 0.0 {
            bang = std::mem::take(&mut self.crack);
        } else {
            let late = (1.0 - n.gas).max(n.cut);
            if noise.next() * 0.5 + 0.5 < self.fuel * self.fuel * self.m.pops * late * 0.030 {
                bang = 0.25 + 1.5 * noise.next().abs().powi(3) * (0.4 + 0.6 * self.fuel);
            }
        }

        let at = header * 0.001 * RATE as f32 + 1.0 - ago;
        let (i, part) = (at as usize, at.fract());
        let size = size * E / n.snap;
        for (b, side) in self.sides.iter_mut().enumerate() {
            if pipe != b && pipe != BOTH {
                continue;
            }
            side.header[(self.at + i) % HEADER] += size * (1.0 - part);
            side.header[(self.at + i + 1) % HEADER] += size * part;
            if bang > side.bang {
                side.bang = bang;
                // Small ones tick, big ones thump.
                side.fade = 1.0 - STEP / (0.0011 + 0.0042 * bang);
            }
        }
        self.suck[0] += hard * E * (1.0 + noise.next() * 0.10);
        self.tap = 0.7 + 0.3 * noise.next();
        self.pace = 1.0 + noise.next() * (0.006 + 0.03 * n.lope);
    }

    /// `up` and `down` are true in the one sample in which a gear changes.
    pub fn run(&mut self, d: &Drive, up: bool, down: bool, noise: &mut Noise) -> [f32; 2] {
        let m = self.m;
        if up {
            let hard = (d.rpm / m.limit).clamp(0.0, 1.0);
            self.crack = m.crack * hard * hard;
            self.hush = 0.030;
            self.swap = hard;
            self.fuel = self.fuel.max(0.5 * hard);
        }
        if down {
            self.blip = 1.0;
            self.fuel = self.fuel.max(0.55);
        }
        if self.count % SLOW == 0 {
            self.look(d, noise);
        }
        self.count = self.count.wrapping_add(1);

        let step = self.now.rate * self.pace;
        let cylinders = m.order.len() as f32;
        self.phase += step;
        let over = self.phase * cylinders - self.next as f32;
        if over >= 0.0 {
            self.fire((over / (step * cylinders)).min(1.0), noise);
            self.half = true;
            self.next += 1;
            if self.next == m.order.len() {
                self.next = 0;
                self.phase -= 1.0;
            }
        } else if self.half && over > -0.5 {
            // The other valves shut half way to the next spark.
            self.half = false;
            self.tap = self.tap.max(0.45 + 0.25 * noise.next());
        }

        let n = &self.now;
        let hiss = noise.next();
        // Never quite silent: numbers close to nothing are very slow to work with.
        let floor = hiss * 1e-6;
        let mut out = [0.0; 2];
        for (b, side) in self.sides.iter_mut().enumerate() {
            let new = std::mem::take(&mut side.header[self.at % HEADER]) + floor;
            let slow = n.snap * 0.3;
            side.sharp[0] += (new - side.sharp[0]) * n.snap;
            side.sharp[1] += (side.sharp[0] - side.sharp[1]) * n.snap;
            side.slow[0] += (new - side.slow[0]) * slow;
            side.slow[1] += (side.slow[0] - side.slow[1]) * slow;
            side.bang = side.bang * side.fade + 1e-7;
            let push = side.sharp[1] + side.slow[1] * 0.5;
            let push = push * (1.0 + hiss * 0.42) + side.bang * (noise.next() * 2.7 + 1.7);
            let push = push - side.still.run(push, 34.0);
            // What leaves a pipe is how fast the push changes. That is the bark.
            let bark = push - side.edge.run(push, 1500.0);
            let push = push * 0.55 + bark * (1.0 + 2.2 * n.open + 0.9 * n.coast * m.hold);
            let push = side.steepen(self.at, push, m.rasp * (0.3 + 0.7 * n.open));
            let sound = side.first.run(push);
            let sound = side.second.run(sound);
            // Wide open it is bright, off the gas the sound stays in the pipe.
            let cutoff = n.cutoff + side.bang * 5000.0;
            let sound = side.tone[0].run(sound, cutoff);
            let sound = side.tone[1].run(sound, cutoff * 1.6);
            let hot = (sound * m.drive * (0.55 + 0.30 * n.gas + 0.45 * n.pull + 0.35 * n.coast * m.hold)).tanh();
            let (chest, low) = side.chest.run(hot);
            out[b] = side.body(self.at, hot) * 0.62 + hot * 0.10 + (chest * 0.60 + low * 0.14) * (1.0 - 0.45 * n.revs);
            // Fuel that burns outside is louder than the pipe lets a spark be.
            out[b] *= 1.0 + side.bang.min(1.6) * 0.95;
        }

        // Air rushes in between the pushes. Shut, the throttle keeps nearly all of it inside.
        let snap = n.snap * 0.45;
        self.suck[0] += -self.suck[0] * snap;
        self.suck[1] += (self.suck[0] * snap - self.suck[1]) * snap;
        let breath = self.suck[1] * (1.0 + noise.next() * 0.9) + floor;
        let roar = self.box_.run(breath).0 + self.trumpet.run(breath).0 * (0.30 + 0.50 * n.revs);
        self.tap = self.tap * (1.0 - STEP / 0.0008) + 1e-7;
        let clack = self.valves.run(noise.next() * self.tap).0;

        // Teeth and lobes turn with the crank, never quite round.
        let grain = self.grain.run(noise.next(), 55.0) * 11.0;
        turn(&mut self.shaft, n.crank);
        let teeth = self.teeth.run(n.crank * (7.6 + 1.25 * d.gear), 70.0 + 110.0 * n.revs, noise);
        let teeth = teeth * (1.0 + 0.35 * wave(self.shaft) + 0.40 * grain);
        let mut middle = roar * n.gas * (0.40 + 0.60 * n.pull) * (1.0 - 0.6 * n.cut) * m.roar * 0.20
            + clack * (0.35 + 0.65 * n.revs) * (1.0 - 0.6 * n.open) * m.valves * 0.12
            + teeth * (d.speed / 75.0).min(1.2) * (0.35 + 0.40 * n.pull + 0.55 * n.coast) * m.gears * 0.010;

        if m.blower > 0.0 {
            let lobes = self.lobes.run(n.crank * 7.3, 60.0 + 120.0 * n.revs, noise);
            middle += lobes * (1.0 + 0.5 * grain) * n.revs * (0.12 + 0.88 * n.open) * m.blower * 0.020;
        }
        if m.turbo > 0.0 {
            let blades = self.blades.run(2300.0 + 4600.0 * self.spool, 420.0, noise);
            self.flap = (self.flap + (12.0 + 19.0 * self.flutter) * STEP).fract();
            let beat = (1.0 - self.flap) * (1.0 - self.flap) * (self.flap * 40.0).min(1.0);
            let whoosh = self.whoosh.run(noise.next()).0 * self.spool * self.spool * (0.25 + 0.75 * n.gas) * 0.16;
            let puff = self.puff.run(noise.next()).0 * self.blow * 0.45;
            let beat = self.beat.run(noise.next() * beat).0 * self.flutter * 0.95;
            middle += (whoosh + puff + beat + blades * self.spool.powi(3) * 0.008) * m.turbo;
        }
        if m.jet > 0.0 {
            middle += self.breath.run(n.revs, d, noise) * m.jet;
        }
        self.at = (self.at + 1) % TAPS;
        // One pipe from each side.
        [0, 1].map(|s| (out[s] * 0.70 + out[1 - s] * 0.30) * n.strong + middle)
    }
}
