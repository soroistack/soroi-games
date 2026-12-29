//! Air that rushes past, what the car drives by, and the people who watch. The air is turbulence and never a tone.
//! People are throats with a mouth that moves, and hands.

use super::{Low, Noise, STEP};
use std::f32::consts::PI;

/// Slow things are worked out once in so many samples.
const SLOW: u32 = 32;
const TICK: f32 = SLOW as f32 * STEP;

fn chance(noise: &mut Noise) -> f32 {
    noise.next() * 0.5 + 0.5
}

/// Moves towards a value once a tick.
fn glide(now: &mut f32, want: f32, seconds: f32) {
    *now += (want - *now) * (TICK / seconds).min(1.0);
}

/// Something that wanders by itself, once a tick. Mostly between -1 and 1.
#[derive(Default)]
struct Drift(f32, f32);

impl Drift {
    fn run(&mut self, hertz: f32, noise: &mut Noise) -> f32 {
        let k = (std::f32::consts::TAU * hertz * TICK).min(1.0);
        self.0 += (noise.next() - self.0) * k;
        self.1 += (self.0 - self.1) * k;
        (self.1 * (6.0 * (2.0 - k) / k).sqrt()).clamp(-2.5, 2.5)
    }
}

/// A Ring whose pitch is set once a tick, so many of them are cheap.
#[derive(Default)]
struct Band {
    g: f32,
    k: f32,
    h: f32,
    a: f32,
    b: f32,
}

impl Band {
    fn tune(&mut self, pitch: f32, q: f32) {
        self.g = (PI * (pitch * STEP).clamp(0.0005, 0.45)).tan();
        self.k = 1.0 / q;
        self.h = 1.0 / (1.0 + self.g * (self.g + self.k));
    }

    fn run(&mut self, v: f32) -> f32 {
        let high = (v - (self.k + self.g) * self.a - self.b) * self.h;
        let band = high * self.g + self.a;
        self.a = high * self.g + band;
        self.b += band * self.g * 2.0;
        band * self.k
    }
}

/// The air around one ear.
#[derive(Default)]
struct Ear {
    gust: Drift,
    shake: Drift,
    wander: Drift,
    /// How close a wall is.
    wall: f32,
    /// The weight of the air, its body, the rush on top, and what whirls off the mirror and the pillar.
    press: [Low; 2],
    body: Band,
    rush: Band,
    whirl: [Band; 2],
    /// How far the weight of the air reaches up, in hertz, and how loud each of the four is.
    reach: f32,
    loud: [f32; 4],
    /// The jet tears the air, crack by crack.
    tear: Band,
    crack: f32,
}

#[derive(Default)]
pub struct Wind {
    count: u32,
    gust: Drift,
    beat: Drift,
    flying: f32,
    /// The boost of a moment ago: when it kicks in it is stronger than later.
    used: f32,
    push: [Low; 2],
    /// How loud the push and the tearing are.
    jet: [f32; 2],
    ears: [Ear; 2],
}

impl Wind {
    /// Turn is 1 when the air comes from the right. Walls are in metres, `high` is 1 on a bridge.
    pub fn run(&mut self, speed: f32, boost: f32, flying: f32, turn: f32, walls: [f32; 2], high: f32, noise: &mut Noise) -> [f32; 2] {
        if self.count % SLOW == 0 {
            self.tick(speed, boost, flying, turn, walls, high, noise);
        }
        self.count = self.count.wrapping_add(1);
        let [a, b] = &mut self.push;
        let push = b.run(a.run(noise.next(), 105.0), 85.0) * self.jet[0];
        let tearing = self.jet[1];
        self.ears.each_mut().map(|ear| {
            let (n, m) = (noise.next(), noise.next());
            let [a, b] = &mut ear.press;
            let press = b.run(a.run(m, ear.reach), ear.reach);
            let [mirror, pillar] = &mut ear.whirl;
            let whirl = mirror.run(n) * 1.5 + pillar.run(m);
            let air = press * ear.loud[0] + ear.body.run(n) * ear.loud[1] + ear.rush.run(m) * ear.loud[2] + whirl * ear.loud[3];
            if chance(noise) < 170.0 * tearing * STEP {
                ear.crack += 0.6 + chance(noise) * 1.6;
            }
            ear.crack = ear.crack * (1.0 - STEP / 0.0017) + 1e-7;
            air + push + ear.tear.run(n * (0.42 + ear.crack) + ear.crack * 0.4) * tearing
        })
    }

    fn tick(&mut self, speed: f32, boost: f32, flying: f32, turn: f32, walls: [f32; 2], high: f32, noise: &mut Noise) {
        let time = if flying > self.flying { 0.14 } else { 0.05 };
        glide(&mut self.flying, flying, time);
        glide(&mut self.used, boost, 0.6);
        let kick = (boost - self.used).max(0.0);
        let beat = 1.0 + 0.22 * self.beat.run(13.0, noise);
        self.jet = [boost * (2.6 + 3.2 * kick) * beat, boost * (0.36 + 0.20 * kick)];
        let fly = self.flying;
        let w = (speed / 78.0).clamp(0.0, 1.35);
        let gust = self.gust.run(0.4, noise) * (0.13 + 0.14 * high);
        for (i, (ear, side)) in self.ears.iter_mut().zip([-turn, turn]).enumerate() {
            // A wall close by squeezes the air between it and the car.
            glide(&mut ear.wall, ((14.0 - walls[i]) / 11.0).clamp(0.0, 1.0), 0.05);
            let wall = ear.wall;
            let gust = 1.0 + gust + ear.gust.run(1.2, noise) * (0.12 + 0.10 * high) + side * 0.28 + 0.14 * high;
            // From about 35 metres a second the air no longer flows along the car, it beats on it.
            let shake = ear.shake.run(6.0 + 11.0 * w, noise);
            let beat = (1.0 + shake * (0.06 + 0.26 * (w - 0.42).max(0.0))).max(0.2);
            let wander = 1.0 + ear.wander.run(2.6, noise) * 0.10;
            let air = (w * gust).max(0.0);
            ear.reach = 65.0 + 150.0 * air + 60.0 * fly;
            ear.body.tune((230.0 + 610.0 * air) * wander * (1.0 + 0.35 * fly), 0.6);
            ear.rush.tune((1400.0 + 2500.0 * air) * (2.0 - wander) * (1.0 + 0.25 * fly), 0.75);
            // Whirls leave a thing as often as its width fits into a fifth of the speed.
            ear.whirl[0].tune((40.0 + speed * 1.2) * wander, 2.0);
            ear.whirl[1].tune((90.0 + speed * 4.1) * (2.0 - wander), 1.6);
            let sharp = air * air * air * air.sqrt();
            ear.loud = [
                air * (1.05 + 0.7 * fly) * beat,
                air * air * (0.28 + 0.20 * fly + 0.24 * wall) * beat,
                sharp * (0.125 + 0.10 * fly) * (0.55 + 0.45 * beat),
                air * air * air * (0.26 + 0.20 * fly) * (0.35 + 0.65 * shake * shake).min(2.2),
            ];
            ear.tear.tune((1150.0 + 1000.0 * boost + 900.0 * kick) * wander, 0.65);
        }
    }
}

/// Where a mouth rings when it says a, o, e, ä and õ.
const VOWELS: [[f32; 3]; 5] = [[780.0, 1180.0, 2600.0], [500.0, 860.0, 2450.0], [470.0, 1850.0, 2560.0], [680.0, 1540.0, 2480.0], [540.0, 1250.0, 2450.0]];

/// One person, or four who stand close together.
#[derive(Default)]
struct Throat {
    /// The size of the head: 1 for a man, more is smaller. 0 before the first word.
    size: f32,
    usual: f32,
    place: f32,
    phase: [f32; 4],
    /// How high each of the four is, and how uneven the last push of the throat was.
    higher: [f32; 4],
    uneven: [f32; 4],
    pitch: f32,
    lift: f32,
    says: usize,
    mouth: [f32; 3],
    bands: [Band; 3],
    loud: f32,
    want: f32,
    breath: f32,
    /// Seconds until the next sound.
    left: f32,
}

impl Throat {
    fn tick(&mut self, joy: f32, noise: &mut Noise) {
        if self.size == 0.0 {
            self.size = 0.94 + 0.28 * chance(noise);
            self.usual = if self.size < 1.06 { 98.0 } else { 175.0 } + 60.0 * chance(noise);
            self.place = noise.next();
            self.higher = [1.0, 0.81, 1.23, 1.44];
            self.mouth = VOWELS[0];
            self.pitch = self.usual;
        }
        self.left -= TICK;
        if self.left <= 0.0 {
            self.higher[(chance(noise) * 3.99) as usize] = 0.78 + 0.75 * chance(noise);
            if self.want > 0.0 && chance(noise) < 0.30 - 0.15 * joy {
                self.want = 0.0;
                self.left = 0.12 + (1.3 - 0.9 * joy) * chance(noise) * chance(noise);
            } else if chance(noise) < 0.05 + 0.90 * joy {
                // A long call, high and open.
                self.says = (chance(noise) * 2.99) as usize;
                self.lift = self.usual * (1.35 + 0.95 * chance(noise) * (0.4 + 0.6 * joy));
                self.want = 0.75 + 0.65 * chance(noise);
                self.left = 0.30 + 0.95 * chance(noise);
                self.breath = 0.35;
            } else {
                self.says = (chance(noise) * 4.99) as usize;
                self.lift = self.usual * (0.90 + 0.40 * chance(noise));
                self.want = 0.35 + 0.40 * chance(noise);
                self.left = 0.09 + 0.17 * chance(noise);
                self.breath = 0.16;
            }
        }
        // Every word sinks a little and closes at its end.
        self.lift *= 1.0 - 0.22 * TICK;
        glide(&mut self.pitch, self.lift.max(70.0), 0.045);
        glide(&mut self.loud, self.want * (self.left * 16.0).clamp(0.0, 1.0), 0.030);
        for (i, q) in [6.5, 9.0, 12.0].into_iter().enumerate() {
            glide(&mut self.mouth[i], VOWELS[self.says][i] * self.size, 0.050);
            self.bands[i].tune(self.mouth[i], q);
        }
    }

    fn run(&mut self, people: usize, noise: &mut Noise) -> f32 {
        let mut voice = 0.0;
        for i in 0..people {
            let p = &mut self.phase[i];
            *p += self.pitch * self.higher[i] * (1.0 + self.uneven[i]) * STEP;
            if *p >= 1.0 {
                *p -= 1.0;
                self.uneven[i] = noise.next() * 0.025;
            }
            // The air opens the throat slowly and it claps shut.
            voice += *p * (2.0 - 3.0 * *p);
        }
        let v = voice * self.loud + noise.next() * (self.breath * self.loud + 1e-7);
        let [low, middle, high] = &mut self.bands;
        low.run(v) + middle.run(v) * 0.80 + high.run(v) * 0.60 + v * 0.04
    }
}

/// Two hands that clap, never quite in time.
#[derive(Default)]
struct Hands {
    /// Seconds between two claps. 0 before the first.
    every: f32,
    left: f32,
    /// How much joy these need before they start.
    keen: f32,
    place: f32,
    clap: f32,
    skin: Band,
}

impl Hands {
    fn tick(&mut self, joy: f32, noise: &mut Noise) {
        if self.every == 0.0 {
            self.every = 0.19 + 0.13 * chance(noise);
            self.keen = 0.10 + 0.75 * chance(noise);
            self.place = noise.next();
            self.left = self.every * chance(noise);
        }
        self.left -= TICK;
        if self.left <= 0.0 {
            self.left = self.every * (1.0 + 0.14 * noise.next());
            if joy > self.keen {
                self.clap = 0.55 + 0.45 * chance(noise);
                self.skin.tune(850.0 + 1100.0 * self.keen + 350.0 * noise.next(), 1.3);
            }
        }
    }

    fn run(&mut self, noise: &mut Noise) -> f32 {
        self.clap = self.clap * (1.0 - STEP / 0.0040) + 1e-7;
        self.skin.run(noise.next() * self.clap)
    }
}

/// A whistle on two fingers, or an air horn: now and then, for a moment.
#[derive(Default)]
struct Blow {
    left: f32,
    long: f32,
    pitch: f32,
    bend: f32,
    place: f32,
    loud: f32,
}

impl Blow {
    /// Starts by itself about so often a second. How far through it is, 0 to 1.
    fn tick(&mut self, often: f32, long: f32, pitch: f32, noise: &mut Noise) -> f32 {
        if self.left <= 0.0 && chance(noise) < often * TICK {
            self.long = long * (0.6 + 0.8 * chance(noise));
            self.left = self.long;
            self.pitch = pitch * (1.0 + 0.16 * noise.next());
            self.bend = 0.12 + 0.20 * chance(noise);
            self.place = noise.next();
        }
        self.left = (self.left - TICK).max(0.0);
        let at = if self.long > 0.0 { 1.0 - self.left / self.long } else { 1.0 };
        self.loud = (at * 9.0).min(1.0) * ((1.0 - at) * 6.0).min(1.0);
        at
    }
}

/// How many of the throats are one person each, close by. The others are four each, further back.
const CLOSE: usize = 7;

#[derive(Default)]
pub struct Crowd {
    count: u32,
    /// The cheer as it was called for, and as it is heard.
    call: f32,
    joy: f32,
    swell: Drift,
    throats: [Throat; 12],
    hands: [Hands; 9],
    /// The claps of all the others, for each ear.
    many: [f32; 2],
    skin: [Band; 2],
    whistle: Blow,
    lips: Band,
    horn: Blow,
    reeds: [f32; 2],
    bell: Low,
    /// How loud each throat, each pair of hands, the whistle and the horn are on each ear.
    mix: [[f32; 23]; 2],
    level: f32,
    /// The air takes the highs away on the long way here.
    cutoff: f32,
    far: [[Low; 2]; 2],
}

impl Crowd {
    pub fn run(&mut self, near: f32, pan: f32, cheer: f32, noise: &mut Noise) -> [f32; 2] {
        if near < 1e-3 {
            return [0.0; 2];
        }
        if cheer > self.call + 0.15 {
            // Everybody sees it, but nobody at the same moment.
            for throat in &mut self.throats {
                throat.left = throat.left.min(0.02 + 0.20 * chance(noise));
            }
        }
        self.call = self.call.max(cheer);
        if self.count % SLOW == 0 {
            self.tick(near.min(1.0), pan, noise);
        }
        self.count = self.count.wrapping_add(1);

        let mut out = [0.0; 2];
        let mut add = |i: usize, v: f32| {
            out[0] += v * self.mix[0][i];
            out[1] += v * self.mix[1][i];
        };
        for (i, throat) in self.throats.iter_mut().enumerate() {
            add(i, throat.run(if i < CLOSE { 1 } else { 4 }, noise));
        }
        for (i, hands) in self.hands.iter_mut().enumerate() {
            add(12 + i, hands.run(noise));
        }
        add(21, self.lips.run(noise.next() * self.whistle.loud + 1e-7));
        let mut reeds = 0.0;
        for (phase, higher) in self.reeds.iter_mut().zip([1.0, 1.262]) {
            *phase = (*phase + self.horn.pitch * higher * STEP).fract();
            reeds += *phase * (2.0 - 3.0 * *phase);
        }
        add(22, self.bell.run(reeds * self.horn.loud + noise.next() * 1e-6, 1500.0));

        for ear in 0..2 {
            if chance(noise) < 130.0 * self.joy * STEP {
                self.many[ear] += 0.3 + 0.7 * chance(noise);
                self.skin[ear].tune(1000.0 + 1100.0 * chance(noise), 1.1);
            }
            self.many[ear] = self.many[ear] * (1.0 - STEP / 0.0032) + 1e-7;
            out[ear] += self.skin[ear].run(noise.next() * self.many[ear]) * 0.32;
            let [a, b] = &mut self.far[ear];
            out[ear] = b.run(a.run(out[ear], self.cutoff), self.cutoff * 1.5) * self.level;
        }
        out
    }

    fn tick(&mut self, near: f32, pan: f32, noise: &mut Noise) {
        self.call *= 1.0 - TICK / 0.85;
        let slow = if self.call > self.joy { 0.085 } else { 0.16 };
        glide(&mut self.joy, self.call, slow);
        let joy = self.joy;
        for throat in &mut self.throats {
            throat.tick(joy, noise);
        }
        for hands in &mut self.hands {
            hands.tick(joy + near * 0.14, noise);
        }
        let at = self.whistle.tick(0.07 + 0.55 * joy, 0.55, 2250.0, noise);
        // Up, over the top and up again.
        self.lips.tune(self.whistle.pitch * (1.0 + self.whistle.bend * ((at * 7.5).sin() * 0.6 + at * 0.5)), 24.0);
        let was = self.horn.left;
        let at = self.horn.tick(0.025 + 0.10 * joy, 0.75, 395.0, noise);
        if self.horn.left > 0.0 && was > 0.0 {
            // The pressure in the can falls, and the reeds with it.
            self.horn.pitch *= 1.0 - self.horn.bend * 0.35 * TICK + noise.next() * 0.0012;
        }
        self.horn.loud *= if (at * 2.6).fract() < 0.80 { 1.0 } else { 0.12 };

        let swell = (1.0 + self.swell.run(0.22, noise) * 0.20).clamp(0.55, 1.5);
        self.level = near * swell * (0.95 + 0.75 * joy);
        self.cutoff = 520.0 + 7000.0 * near * near.sqrt() + 900.0 * joy;
        let wide = 0.30 + 0.55 * near;
        for i in 0..23 {
            let (loud, place) = match i {
                0..CLOSE => (0.30 + 0.90 * near, self.throats[i].place),
                CLOSE..12 => (0.62, self.throats[i].place),
                12..21 => (0.15 + 0.45 * near, self.hands[i - 12].place),
                21 => (0.75, self.whistle.place),
                _ => (0.11, self.horn.place),
            };
            let place = (pan + place * wide).clamp(-1.0, 1.0) * 0.72;
            self.mix[0][i] = loud * (1.0 - place).min(1.0);
            self.mix[1][i] = loud * (1.0 + place).min(1.0);
        }
    }
}

/// What the car goes past.
#[derive(Clone, Copy, PartialEq)]
pub enum Post {
    Tree,
    /// Anything thin: a tick of air.
    Lamp,
    House,
    Pillar,
    /// An arch over the road.
    Gate,
    Car,
}

#[derive(Clone, Copy, PartialEq)]
pub struct Pass {
    pub post: Post,
    /// Speed / 60, up to 1.3.
    pub quick: f32,
    pub near: f32,
}

/// Seconds until the thing is beside the car.
pub const BESIDE: f32 = 0.11;

/// The sound of the car that comes back from one thing, and the air between the two.
#[derive(Default)]
pub struct By {
    count: u32,
    /// The last 512 samples. What comes back is one of them, sooner the closer the thing is.
    line: [[f32; 32]; 16],
    late: f32,
    slew: f32,
    band: Band,
    deep: [Low; 2],
    reach: f32,
    loud: f32,
}

impl By {
    /// How long it lasts, and its sound now.
    pub fn run(&mut self, t: f32, p: &Pass, luck: f32, noise: &mut Noise) -> (f32, f32) {
        // Half its width in seconds at 60 metres a second, its pitch, how sharp that is, how much weight it has, how loud.
        let (width, pitch, q, weight, loud) = match p.post {
            Post::Lamp => (0.0065, 3300.0, 0.9, 0.0, 0.34),
            Post::Tree => (0.0210, 1450.0, 0.6, 0.5, 0.42),
            Post::Pillar => (0.0150, 1000.0, 0.8, 1.6, 0.60),
            Post::House => (0.0700, 620.0, 0.5, 2.2, 0.62),
            Post::Gate => (0.0460, 400.0, 0.6, 5.0, 0.66),
            Post::Car => (0.0420, 860.0, 0.5, 2.6, 0.66),
        };
        let quick = p.quick.clamp(0.05, 1.3);
        let other = (luck * 7.13).fract();
        let width = width * (0.75 + 0.5 * other) / (0.3 + 0.7 * quick);
        if self.count % SLOW == 0 {
            let at = (t - BESIDE) / width;
            // It comes up fast and the air behind it closes slowly.
            let shape = if at < 0.0 { (-at * at * 0.5).exp() } else { (1.0 + at) * (-at).exp() };
            self.loud = shape * (t * 25.0).min(1.0) * p.near * quick * quick.sqrt() * loud;
            self.band.tune(pitch * (0.72 + 0.56 * luck) * (0.65 + 0.45 * quick) * (1.0 - 0.26 * at / (1.0 + at.abs())), q);
            self.reach = 55.0 + 120.0 * shape;
            let gap = 1.3 - 0.8 * p.near + 0.4 * other;
            let along = (t - BESIDE) * quick * 18.0;
            let late = ((gap * gap + along * along).sqrt() * 257.0).clamp(2.0, 505.0);
            if self.count == 0 {
                self.late = late;
            }
            self.slew = (late - self.late) / SLOW as f32;
        }
        let v = noise.next();
        let at = self.count as usize % 512;
        self.line[at / 32][at % 32] = v;
        self.count = self.count.wrapping_add(1);
        self.late += self.slew;
        let back = self.late as usize;
        let read = |back: usize| {
            let i = (at + 512 - back) % 512;
            self.line[i / 32][i % 32]
        };
        let (sooner, later) = (read(back), read(back + 1));
        let echo = sooner + (later - sooner) * self.late.fract();
        let [a, b] = &mut self.deep;
        let deep = b.run(a.run(noise.next(), self.reach), self.reach) * weight;
        (BESIDE + width * 6.5, (self.band.run(v + echo * 0.85) + deep) * self.loud)
    }
}
