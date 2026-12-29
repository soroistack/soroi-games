//! The music of a race, sample by sample: four rounds of eight bars in D minor, each played another way, whose layers
//! follow the drive.

use std::f32::consts::TAU;

use super::{Dial, Low, Noise, RATE, Ring, STEP, ease};

#[derive(Default)]
pub struct Dials {
    pub volume: Dial,
    /// A `Mood`.
    pub mood: Dial,
    /// How near the start is: 1 is the moment before it.
    pub rise: Dial,
    /// 0 stands, 1 is as fast as it gets.
    pub speed: Dial,
    /// -1 far behind the best run, 1 far ahead.
    pub ahead: Dial,
    /// 1 on the last part of the track.
    pub last: Dial,
    /// 1 high in the air.
    pub air: Dial,
    /// Counts up with every start: the beat drops in.
    pub drops: Dial,
    /// Counts up with every finish.
    pub ends: Dial,
    /// 0 without a medal, then bronze, silver, gold and apex.
    pub medal: Dial,
    /// 1 for a new best.
    pub best: Dial,
}

#[derive(Clone, Copy)]
pub enum Mood {
    /// Only a soft pad.
    Still,
    /// Before the start.
    Show,
    /// Three, two, one.
    Hush,
    Race,
    /// Under the results.
    Calm,
}

impl Mood {
    pub fn dial(self) -> f32 {
        self as usize as f32
    }
}

const KICK: usize = 2;
const ARP: usize = 4;
const HATS: usize = 5;
const SNARE: usize = 6;
const LEAD: usize = 7;

/// How loud each layer is in each mood.
const LAYERS: [[f32; 8]; 5] = [
    [0.80, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0],
    [1.00, 0.6, 0.0, 0.0, 0.25, 0.0, 0.0, 0.0],
    [0.30, 1.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0],
    [0.70, 0.0, 1.0, 1.0, 0.75, 0.7, 0.8, 0.0],
    [0.90, 0.3, 0.45, 0.5, 0.45, 0.25, 0.2, 0.0],
];

/// Sixteenths in a second, at 130 beats a minute.
const PACE: f32 = 130.0 / 60.0 * 4.0;

/// The bass and the chord of each bar, as keys of a piano.
const BARS: [(f32, [f32; 4]); 8] = [
    (38.0, [62.0, 65.0, 69.0, 76.0]),
    (36.0, [62.0, 65.0, 69.0, 72.0]),
    (34.0, [58.0, 65.0, 69.0, 74.0]),
    (36.0, [60.0, 64.0, 67.0, 74.0]),
    (31.0, [58.0, 62.0, 67.0, 69.0]),
    (33.0, [60.0, 65.0, 69.0, 72.0]),
    (34.0, [58.0, 62.0, 65.0, 72.0]),
    (33.0, [57.0, 61.0, 64.0, 69.0]),
];

/// The third round goes somewhere else before it comes home.
const AWAY: [(f32, [f32; 4]); 8] = [
    (34.0, [58.0, 65.0, 69.0, 74.0]),
    (36.0, [60.0, 64.0, 67.0, 74.0]),
    (38.0, [62.0, 65.0, 69.0, 76.0]),
    (41.0, [60.0, 65.0, 69.0, 72.0]),
    (31.0, [58.0, 62.0, 67.0, 69.0]),
    (38.0, [57.0, 62.0, 65.0, 72.0]),
    (34.0, [58.0, 62.0, 65.0, 74.0]),
    (36.0, [60.0, 64.0, 67.0, 72.0]),
];

/// One for each round.
const ARPEGGIOS: [[usize; 16]; 4] = [
    [0, 2, 1, 3, 2, 1, 3, 2, 0, 3, 1, 2, 3, 1, 2, 3],
    [3, 1, 2, 0, 3, 1, 2, 1, 3, 0, 2, 1, 3, 2, 0, 1],
    [0, 1, 2, 3, 1, 2, 3, 2, 0, 1, 3, 2, 1, 2, 3, 1],
    [2, 0, 3, 1, 2, 3, 0, 1, 2, 0, 3, 2, 1, 3, 0, 2],
];
/// How much of the arpeggio, the hats and the snare is there in each half of a round. A race can be long.
const ROUNDS: [[[f32; 3]; 2]; 4] = [
    [[1.0, 1.0, 1.0], [1.0, 1.0, 1.0]],
    [[0.40, 1.0, 1.0], [0.85, 0.7, 1.0]],
    [[0.80, 0.25, 0.45], [1.0, 0.8, 0.9]],
    [[0.45, 0.8, 1.0], [0.20, 1.0, 1.0]],
];

/// The lead: when, which key, and for how many sixteenths.
const MOTIF: [(u32, f32, u32); 30] = [
    (0, 74.0, 3), (3, 77.0, 3), (6, 81.0, 5), (12, 79.0, 2), (14, 77.0, 2),
    (16, 76.0, 6), (24, 74.0, 2), (26, 76.0, 2), (28, 77.0, 4),
    (32, 74.0, 3), (35, 77.0, 3), (38, 82.0, 5), (44, 81.0, 2), (46, 77.0, 2),
    (48, 79.0, 8), (58, 76.0, 2), (60, 79.0, 4),
    (64, 82.0, 3), (67, 81.0, 3), (70, 79.0, 5), (76, 77.0, 2), (78, 79.0, 2),
    (80, 81.0, 8), (90, 77.0, 2), (92, 72.0, 4),
    (96, 74.0, 3), (99, 77.0, 3), (102, 81.0, 8),
    (112, 81.0, 8), (122, 73.0, 6),
];

/// Three chords at the finish, for each medal. The last one stays.
const ENDS: [[[f32; 5]; 3]; 5] = [
    [[46.0, 58.0, 62.0, 65.0, 69.0], [43.0, 55.0, 62.0, 65.0, 70.0], [38.0, 57.0, 62.0, 64.0, 65.0]],
    [[43.0, 55.0, 62.0, 65.0, 70.0], [48.0, 55.0, 60.0, 64.0, 67.0], [41.0, 57.0, 60.0, 65.0, 69.0]],
    [[46.0, 58.0, 62.0, 65.0, 70.0], [48.0, 60.0, 64.0, 67.0, 72.0], [41.0, 60.0, 65.0, 69.0, 79.0]],
    [[46.0, 58.0, 65.0, 70.0, 74.0], [48.0, 60.0, 67.0, 72.0, 76.0], [38.0, 62.0, 66.0, 69.0, 78.0]],
    [[46.0, 65.0, 70.0, 74.0, 77.0], [48.0, 67.0, 72.0, 76.0, 79.0], [38.0, 66.0, 69.0, 74.0, 81.0]],
];
/// Seconds between those chords, how long the beat rests, and when the last chord is gone.
const HIT: f32 = 0.36;
const REST: f32 = 2.5;
const GONE: f32 = 3.8;

fn hertz(key: f32) -> f32 {
    440.0 * 2f32.powf((key - 69.0) / 12.0)
}

/// A saw without the sharp corner that would ring.
#[derive(Default, Clone, Copy)]
struct Saw {
    phase: f32,
    step: f32,
}

impl Saw {
    fn tune(&mut self, key: f32) {
        self.step = hertz(key) * STEP;
    }

    fn run(&mut self) -> f32 {
        self.phase += self.step;
        if self.phase >= 1.0 {
            self.phase -= 1.0;
        }
        let (t, d) = (self.phase, self.step);
        let corner = if t < d {
            let x = t / d;
            2.0 * x - x * x - 1.0
        } else if t > 1.0 - d {
            let x = (t - 1.0) / d;
            x * x + 2.0 * x + 1.0
        } else {
            0.0
        };
        2.0 * t - 1.0 - corner
    }
}

/// Too soft to hear. Numbers even closer to 0 are very slow to work with, so nothing eases below this.
const NOTHING: f32 = 1e-7;

/// Gets smaller, and ends at a true 0.
fn fade(v: &mut f32, seconds: f32) {
    *v *= 1.0 - STEP / seconds;
    if *v < 1e-5 {
        *v = 0.0;
    }
}

/// A plucked tone: bright at first, then dull.
#[derive(Default, Clone, Copy)]
struct Pluck {
    saw: Saw,
    fall: f32,
    loud: f32,
    low: [Low; 2],
    pan: f32,
}

impl Pluck {
    fn hit(&mut self, key: f32, loud: f32, pan: f32) {
        self.saw.tune(key);
        self.fall = loud;
        self.pan = pan;
    }

    fn run(&mut self, lasts: f32, dark: f32, bright: f32) -> f32 {
        fade(&mut self.fall, lasts);
        ease(&mut self.loud, self.fall.max(NOTHING), 0.002);
        let cutoff = dark + bright * self.fall;
        let v = self.saw.run();
        let v = self.low[0].run(v, cutoff);
        self.low[1].run(v, cutoff) * self.loud
    }
}

#[derive(Clone, Copy)]
struct End {
    age: f32,
    medal: usize,
    best: bool,
    /// How many chords and how many high notes came already.
    chords: usize,
    sparks: usize,
}

pub struct Music {
    noise: Noise,
    count: u32,
    mood: usize,
    want: [f32; 8],
    loud: [f32; 8],
    volume: f32,
    rise: f32,
    speed: f32,
    ahead: f32,
    last: f32,
    air: f32,
    /// How far the filters are open, in hertz.
    open: f32,
    drops: f32,
    ends: f32,
    /// The sixteenth that sounds, and how much of it is over.
    step: u32,
    part: f32,
    /// Keys the whole song is higher.
    lift: f32,
    kick: f32,
    kick_drop: f32,
    kick_phase: f32,
    /// How far the kick pushes the rest down.
    duck: f32,
    pads: [Saw; 8],
    pad_low: [[Low; 2]; 2],
    bass: Pluck,
    pulse: Pluck,
    plucks: [Pluck; 6],
    next: usize,
    hat: f32,
    hat_lasts: f32,
    hat_low: [Low; 2],
    snare: f32,
    snare_phase: f32,
    snare_tone: Ring,
    lead: [Saw; 4],
    lead_left: u32,
    lead_on: f32,
    lead_low: [Low; 2],
    riser: Ring,
    echo: [Vec<f32>; 2],
    echo_at: usize,
    echo_low: [Low; 2],
    brass: [Saw; 10],
    brass_fall: f32,
    brass_loud: f32,
    brass_low: [[Low; 2]; 2],
    end: Option<End>,
    out: [[Low; 2]; 2],
}

impl Default for Music {
    fn default() -> Music {
        let mut music = Music {
            noise: Noise(0x9e37_79b9),
            count: 0,
            mood: 0,
            want: [0.0; 8],
            loud: [0.0; 8],
            volume: 0.0,
            rise: 0.0,
            speed: 0.0,
            ahead: 0.0,
            last: 0.0,
            air: 0.0,
            open: 500.0,
            drops: 0.0,
            ends: 0.0,
            step: 0,
            part: 0.0,
            lift: 0.0,
            kick: 0.0,
            kick_drop: 0.0,
            kick_phase: 0.0,
            duck: 0.0,
            pads: [Saw::default(); 8],
            pad_low: Default::default(),
            bass: Pluck::default(),
            pulse: Pluck::default(),
            plucks: [Pluck::default(); 6],
            next: 0,
            hat: 0.0,
            hat_lasts: 0.03,
            hat_low: Default::default(),
            snare: 0.0,
            snare_phase: 0.0,
            snare_tone: Ring::default(),
            lead: [Saw::default(); 4],
            lead_left: 0,
            lead_on: 0.0,
            lead_low: Default::default(),
            riser: Ring::default(),
            // Three sixteenths.
            echo: [0, 1].map(|_| vec![0.0; (3.0 / PACE * RATE as f32) as usize]),
            echo_at: 0,
            echo_low: Default::default(),
            brass: [Saw::default(); 10],
            brass_fall: 0.0,
            brass_loud: 0.0,
            brass_low: Default::default(),
            end: None,
            out: Default::default(),
        };
        // Saws that all start together would sound like one.
        for (i, saw) in music.pads.iter_mut().chain(&mut music.brass).chain(&mut music.lead).enumerate() {
            saw.phase = (i as f32 * 0.618).fract();
            saw.tune(62.0);
        }
        music.sound_step();
        music
    }
}

impl Music {
    pub fn next(&mut self, dials: &Dials) -> [f32; 2] {
        if self.count % 32 == 0 {
            self.listen(dials);
        }
        self.count = self.count.wrapping_add(1);
        let volume = dials.volume.get();
        if volume == 0.0 && self.volume < 1e-4 {
            return [0.0; 2];
        }
        ease(&mut self.volume, volume, 0.12);
        self.clock();

        for i in 0..8 {
            ease(&mut self.loud[i], self.want[i].max(NOTHING), 0.10);
        }
        let hiss = self.noise.next();
        let tiny = hiss * 1e-6;
        let [pad, pulse, kick, bass, arp, hats, snare, lead] = self.loud;
        let thin = 1.0 - 0.6 * self.air;

        fade(&mut self.kick, 0.15);
        fade(&mut self.kick_drop, 0.028);
        self.kick_phase = (self.kick_phase + (47.0 + 150.0 * self.kick_drop) * STEP) % 1.0;
        let hit = if self.end.is_some_and(|e| e.age < REST) { 0.7 } else { kick };
        let thump = (self.kick_phase * TAU).sin() * self.kick * hit;
        ease(&mut self.duck, self.kick * hit, 0.004);
        let under = 1.0 - 0.68 * self.duck;

        let mut dry = thump * 0.42 * thin;

        let low = self.bass.run(0.16, 140.0, 260.0 + self.open * 0.30);
        let sub = (self.bass.saw.phase * TAU).sin() * self.bass.loud;
        dry += (low * 0.52 + sub * 0.42) * bass * under * thin;
        dry += self.pulse.run(0.13, 160.0, 260.0 + 1100.0 * self.rise) * pulse * 0.32;

        fade(&mut self.hat, self.hat_lasts);
        let low = self.hat_low[0].run(hiss, 6000.0);
        let low = self.hat_low[1].run(hiss - low, 3000.0);
        dry += (hiss - self.hat_low[0].0 - low) * self.hat * hats * 0.55;

        fade(&mut self.snare, 0.075);
        self.snare_phase = (self.snare_phase + 186.0 * STEP) % 1.0;
        let (rattle, _) = self.snare_tone.run(hiss, 1900.0, 0.7);
        dry += (rattle * 0.75 + (self.snare_phase * TAU).sin() * 0.26) * self.snare * snare;

        let up = self.rise * self.rise;
        let (air, _) = self.riser.run(hiss, 450.0 + 4200.0 * up, 1.1);
        dry += air * up * 0.34 * pulse;

        let mut out = [dry; 2];
        for (s, side) in out.iter_mut().enumerate() {
            let sum = self.pads[s * 4..s * 4 + 4].iter_mut().fold(0.0, |sum, saw| sum + saw.run());
            let v = self.pad_low[s][0].run(sum, self.open);
            *side += self.pad_low[s][1].run(v, self.open) * pad * under * 0.105;
        }

        let mut send = [tiny; 2];
        let shine = if self.end.is_some() { 0.8 } else { arp };
        let bright = 500.0 + self.open * 1.3;
        for pluck in &mut self.plucks {
            let v = pluck.run(0.11, 220.0, bright) * shine * 0.32;
            send[0] += v * (1.0 - pluck.pan).min(1.0);
            send[1] += v * (1.0 + pluck.pan).min(1.0);
        }
        ease(&mut self.lead_on, if self.lead_left > 0 { 1.0 } else { NOTHING }, 0.018);
        let [a, b, c, d] = [0, 1, 2, 3].map(|i| self.lead[i].run());
        // The second voice only comes in when you are ahead.
        let sum = (a + b) * 0.5 + (c + d) * 0.32 * self.ahead.max(0.0);
        let cutoff = 1100.0 + 1900.0 * self.speed + 900.0 * self.ahead.max(0.0);
        let v = self.lead_low[0].run(sum, cutoff);
        let v = self.lead_low[1].run(v, cutoff) * self.lead_on * lead * 0.20;
        send = send.map(|s| s + v);

        let back = [0, 1].map(|s| self.echo_low[s].run(self.echo[s][self.echo_at], 2600.0));
        for s in 0..2 {
            // From one side to the other and back.
            self.echo[s][self.echo_at] = send[s] * 0.5 + back[1 - s] * 0.42;
            out[s] += send[s] * (0.6 + 0.4 * under) + back[s] * 0.62 * under;
        }
        self.echo_at = (self.echo_at + 1) % self.echo[0].len();

        if let Some(end) = self.end {
            let last = end.age >= HIT * 2.0;
            fade(&mut self.brass_fall, if last { 1.15 } else { 0.30 });
            ease(&mut self.brass_loud, self.brass_fall, 0.012);
            let power = 0.62 + 0.11 * end.medal as f32;
            let cutoff = 260.0 + (900.0 + 650.0 * end.medal as f32) * self.brass_fall;
            for s in 0..2usize {
                let sum = self.brass[s * 5..s * 5 + 5].iter_mut().fold(0.0, |sum, saw| sum + saw.run());
                let v = self.brass_low[s][0].run(sum, cutoff);
                out[s] += self.brass_low[s][1].run(v, cutoff) * self.brass_loud * power * 0.19;
            }
        }

        // In the air the world goes dull for a moment.
        let cutoff = 9000.0 - 8300.0 * self.air.sqrt();
        [0, 1].map(|s| {
            let v = self.out[s][0].run(out[s] + tiny, cutoff);
            let v = self.out[s][1].run(v, cutoff);
            (v * 0.95).tanh() * self.volume
        })
    }

    /// Reads the dials and decides how loud each layer should be.
    fn listen(&mut self, dials: &Dials) {
        let calm = |v: f32| if v.is_finite() { v.clamp(-1.0, 1.0) } else { 0.0 };
        let near = |now: &mut f32, want: f32, seconds: f32| {
            *now += (want - *now) * (32.0 * STEP / seconds).min(1.0);
            if now.abs() < 1e-6 {
                *now = 0.0;
            }
        };
        // Before the mood, which the game sets first: a drop never meets the mood before it.
        let (drops, ends) = (dials.drops.get(), dials.ends.get());
        self.mood = (dials.mood.get() as usize).min(LAYERS.len() - 1);
        let race = self.mood == Mood::Race as usize;
        near(&mut self.rise, calm(dials.rise.get()).max(0.0), 0.30);
        near(&mut self.speed, calm(dials.speed.get()).max(0.0), 0.35);
        near(&mut self.ahead, calm(dials.ahead.get()), 0.50);
        self.last = calm(dials.last.get());
        let air = calm(dials.air.get()).max(0.0);
        let quick = if air > self.air { 0.16 } else { 0.05 };
        near(&mut self.air, air, quick);

        let (rise, speed, ahead) = (self.rise, self.speed, self.ahead);
        self.want = LAYERS[self.mood];
        let open = if race {
            let [arp, hats, snare] = ROUNDS[self.round()][self.step as usize / 64 % 2];
            self.want[ARP] *= arp;
            self.want[HATS] *= hats;
            self.want[SNARE] *= snare;
            self.want[HATS] *= 0.5 + 0.5 * speed;
            self.want[ARP] *= 0.65 + 0.35 * speed;
            self.want[LEAD] = (ahead * 1.2).clamp(0.0, 0.85).max(self.last * (0.7 + 0.2 * ahead));
            950.0 + 2900.0 * speed + 600.0 * ahead + 400.0 * self.last
        } else if self.mood == Mood::Show as usize {
            self.want[ARP] += 0.5 * rise;
            self.want[KICK] = (rise - 0.45).max(0.0) * 0.7;
            self.want[HATS] = (rise - 0.6).max(0.0);
            450.0 + 2200.0 * rise * rise
        } else if self.mood == Mood::Hush as usize {
            280.0 + 300.0 * rise
        } else if self.mood == Mood::Calm as usize {
            1000.0
        } else {
            520.0
        };
        near(&mut self.open, open.max(200.0), 0.20);

        // What happened in silence stays silent.
        let heard = self.volume > 1e-3 || dials.volume.get() > 0.0;
        if ends != self.ends {
            self.ends = ends;
            if heard {
                let medal = (dials.medal.get() as usize).min(ENDS.len() - 1);
                self.end = Some(End { age: 0.0, medal, best: dials.best.get() > 0.5, chords: 0, sparks: 0 });
            }
        }
        if self.end.is_some() && self.mood != Mood::Calm as usize {
            self.end = None;
        }
        if self.end.is_some_and(|e| e.age < REST) {
            self.want = [0.0; 8];
        }
        if drops != self.drops {
            self.drops = drops;
            // Everything else blends, a drop is sharp.
            self.loud = self.want;
            self.open = open.max(200.0);
            self.rise = 0.0;
            self.step = (self.step + 8) / 16 * 16;
            self.part = 0.0;
            self.sound_step();
        }
    }

    /// Which of the four ways to play the eight bars it is.
    fn round(&self) -> usize {
        self.step as usize / 128 % 4
    }

    fn clock(&mut self) {
        if let Some(mut end) = self.end {
            let before = end.age;
            end.age += STEP;
            if end.chords < 3 && end.age >= end.chords as f32 * HIT {
                for (i, saw) in self.brass.iter_mut().enumerate() {
                    let apart = if i < 5 { -0.05 } else { 0.05 };
                    saw.tune(ENDS[end.medal][end.chords][i % 5] + self.lift + apart);
                }
                self.brass_fall = 1.0;
                end.chords += 1;
                if end.medal > 0 || end.chords == 3 {
                    self.hit_kick();
                }
            }
            let sparks = end.medal * 3 + if end.best { 7 } else { 0 };
            if end.sparks < sparks && end.age >= HIT * 2.0 + 0.085 * end.sparks as f32 {
                let chord = ENDS[end.medal][2];
                let key = chord[1 + end.sparks % 4] + 12.0 * (1 + end.sparks / 4 % 2) as f32;
                self.pluck(key + self.lift, 0.75, if end.sparks % 2 == 0 { -0.5 } else { 0.5 });
                end.sparks += 1;
            }
            self.end = (end.age < GONE).then_some(end);
            if end.age < REST {
                return;
            }
            if before < REST {
                self.step = 0;
                self.part = 0.0;
                self.sound_step();
            }
        }
        self.part += PACE * STEP;
        if self.part >= 1.0 {
            self.part -= 1.0;
            self.step = self.step.wrapping_add(1);
            self.sound_step();
        }
    }

    fn hit_kick(&mut self) {
        (self.kick, self.kick_drop, self.kick_phase) = (1.0, 1.0, 0.0);
    }

    fn pluck(&mut self, key: f32, loud: f32, pan: f32) {
        self.plucks[self.next].hit(key, loud, pan);
        self.next = (self.next + 1) % self.plucks.len();
    }

    /// Everything that starts on this sixteenth.
    fn sound_step(&mut self) {
        let step = self.step % 128;
        let (bar, at) = (step as usize / 16, step % 16);
        let race = self.mood == Mood::Race as usize;
        let last = race && self.last > 0.5;
        let behind = race && self.ahead < -0.15;
        let round = if race { self.round() } else { 0 };
        let away = round == 2;
        let (root, chord) = if away { AWAY[bar] } else { BARS[bar] };
        if at == 0 {
            self.lift = if last { 2.0 } else { 0.0 };
            for (i, saw) in self.pads.iter_mut().enumerate() {
                let apart = if i < 4 { -0.06 } else { 0.06 };
                saw.tune(chord[i % 4] + self.lift + apart);
            }
        }
        let lift = self.lift;
        // The snare builds up in every fourth bar of the last part, and the kick waits for the next one.
        let build = last && bar % 4 == 3;
        if at % 4 == 0 && !(build && at >= 12) {
            self.hit_kick();
        }
        if build && (at >= 8 || at % 2 == 0) {
            self.snare = 0.35 + 0.6 * at as f32 / 16.0;
        } else if at % 8 == 4 {
            self.snare = 1.0;
        }

        if at % 4 >= 2 || at % 4 == 1 && race && self.speed > 0.7 {
            // Half a tone above the root pulls hard when you are behind.
            let pull = if behind && at >= 14 { 1.0 } else { 0.0 };
            self.bass.hit(root + pull + lift, if at % 4 == 2 { 1.0 } else { 0.8 }, 0.0);
        }
        if at % 2 == 0 {
            self.pulse.hit(root + 12.0 + lift, if at % 4 == 0 { 1.0 } else { 0.65 }, 0.0);
        }

        if at % 4 == 2 {
            (self.hat, self.hat_lasts) = (1.0, 0.055);
        } else if race && (at % 2 == 0 && self.speed > 0.25 || self.speed > 0.55) {
            (self.hat, self.hat_lasts) = (0.30 + 0.30 * self.speed, 0.018);
        }

        if at % 2 == 0 || race && (self.speed > 0.4 || self.ahead > 0.3) {
            let high = if race && self.ahead > 0.15 && at / 4 % 2 == 1 {
                12.0
            } else if behind {
                -12.0
            } else {
                0.0
            };
            let loud = if at % 4 == 0 { 1.0 } else { 0.72 };
            // A hand never plays two notes alike.
            let loud = loud * (1.0 + 0.16 * self.noise.next());
            self.pluck(chord[ARPEGGIOS[round][at as usize]] + 12.0 + high + lift, loud, if step % 4 < 2 { -0.4 } else { 0.4 });
        }

        self.lead_left = self.lead_left.saturating_sub(1);
        if let Some(&(_, key, long)) = MOTIF.iter().find(|m| m.0 == step) {
            // Over the other chords the tune takes the tone that fits and is closest.
            let fits = |c: f32| c + 12.0 * ((key - c) / 12.0).round();
            let key = if away { chord.map(fits).into_iter().fold(0.0f32, |a, b| if (b - key).abs() < (a - key).abs() { b } else { a }) } else { key };
            // The tone of the chord that is a third or more below.
            let other = chord.iter().map(|c| key - 3.0 - (key - 3.0 - c).rem_euclid(12.0)).fold(0.0, f32::max);
            for (saw, k) in self.lead.iter_mut().zip([key - 0.05, key + 0.05, other - 0.04, other + 0.04]) {
                saw.tune(k + lift);
            }
            self.lead_left = long;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Runs so many seconds, checks every number, and says how loud it was.
    fn hear(music: &mut Music, dials: &Dials, seconds: f32) -> f32 {
        let count = (seconds * RATE as f32) as usize;
        let mut sum = 0.0f64;
        for _ in 0..count {
            for v in music.next(dials) {
                assert!(v.is_finite() && v.abs() <= 1.0, "{v}");
                sum += v.abs() as f64 / 2.0;
            }
        }
        (sum / count as f64) as f32
    }

    #[test]
    fn the_music_follows_a_race_and_never_breaks() {
        let (dials, mut music) = (Dials::default(), Music::default());
        assert_eq!(hear(&mut music, &dials, 0.1), 0.0);
        dials.volume.set(1.0);
        for second in 0..60 {
            let t = second as f32;
            let mood = [Mood::Still, Mood::Show, Mood::Hush, Mood::Race, Mood::Race, Mood::Race, Mood::Calm][second / 3 % 7];
            dials.mood.set(mood.dial());
            dials.rise.set((t * 0.37).fract());
            dials.speed.set((t * 0.23).fract());
            dials.ahead.set((t * 1.3).sin());
            dials.last.set((second / 5 % 2) as f32);
            dials.air.set(if second % 4 == 3 { 1.0 } else { 0.0 });
            dials.drops.set((second / 9) as f32);
            let loud = hear(&mut music, &dials, 1.0);
            assert!(loud > 0.003, "loudness {loud} in second {second}");
        }
        dials.air.set(0.0);
        dials.mood.set(Mood::Calm.dial());
        for medal in 0..5 {
            dials.medal.set(medal as f32);
            dials.best.set((medal % 2) as f32);
            dials.ends.set(medal as f32 + 1.0);
            let loud = hear(&mut music, &dials, REST);
            assert!(loud > 0.02, "loudness {loud} of medal {medal}");
            hear(&mut music, &dials, 1.5);
        }
    }
}
