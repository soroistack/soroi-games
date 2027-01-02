//! Rubber on every ground. Each tyre sticks and slips by itself, the road is noise that the speed colours, and what the
//! wheels run over is counted in metres, so it comes at the right rate.

use std::f32::consts::PI;

use super::{Low, Noise, SCRAPE, STEP, sample};

/// Slow things are worked out once in so many samples.
const EVERY: u32 = 32;
const SLOW: f32 = EVERY as f32 * STEP;
/// Metres from the front wheels to the rear ones, and from one kerb stripe to the next.
const BASE: f32 = 2.6;
const STRIPE: f32 = 0.95;

fn unit(noise: &mut Noise) -> f32 {
    noise.next() * 0.5 + 0.5
}

/// True so many times a second, at no fixed beat.
fn chance(noise: &mut Noise, often: f32) -> bool {
    unit(noise) < often * STEP
}

/// A value that wanders between -1 and 1 and takes a new way so many times a second.
#[derive(Default, Clone, Copy)]
struct Drift {
    now: f32,
    want: f32,
}

impl Drift {
    fn run(&mut self, often: f32, noise: &mut Noise) -> f32 {
        if unit(noise) < often * SLOW {
            self.want = noise.next();
        }
        self.now += (self.want - self.now) * (often * SLOW * 4.0).min(1.0);
        self.now
    }
}

/// A `Ring` whose pitch is only worked out when it changes.
#[derive(Default, Clone, Copy)]
struct Band {
    g: f32,
    k: f32,
    d: f32,
    a: f32,
    b: f32,
}

impl Band {
    fn set(&mut self, pitch: f32, q: f32) {
        self.g = (PI * (pitch * STEP).clamp(0.0003, 0.40)).tan();
        self.k = 1.0 / q;
        self.d = 1.0 / (1.0 + self.g * (self.g + self.k));
    }

    fn run(&mut self, v: f32) -> f32 {
        let high = (v - (self.k + self.g) * self.a - self.b) * self.d;
        let band = high * self.g + self.a;
        self.a = high * self.g + band;
        self.b += band * self.g * 2.0;
        band * self.k
    }

    /// Hits it, so it rings by itself.
    fn hit(&mut self, size: f32) {
        self.a += size / self.k;
    }
}

/// One tyre that slides: the rubber is pulled along, lets go, and is pulled along again. No two pulls are the same.
#[derive(Default, Clone, Copy)]
struct Tyre {
    phase: f32,
    step: f32,
    rough: f32,
    luck: f32,
    size: f32,
    sway: Drift,
    /// It sings for a while, then only rubs for a while.
    sings: bool,
    hold: f32,
    open: f32,
    bend: f32,
    want: f32,
    loud: f32,
    deep: Band,
    high: Band,
}

impl Tyre {
    /// `urge` is how far it slides, `across` how much it is dragged sideways, `caught` is 1 when it just holds again.
    fn think(&mut self, urge: f32, across: f32, caught: f32, loud: f32, pitch: f32, noise: &mut Noise) {
        let share = ((urge - 0.12) / 0.50).clamp(0.0, 1.0);
        if caught > 0.9 {
            (self.sings, self.hold, self.bend) = (true, 0.05, 0.0);
        }
        self.hold -= SLOW;
        if self.hold <= 0.0 {
            let long = unit(noise);
            let sings = unit(noise) < share;
            if sings && !self.sings {
                self.bend = 0.08 + 0.17 * unit(noise);
            }
            self.sings = sings;
            self.hold = if sings { 0.035 + long * (0.08 + 0.55 * share * share) } else { 0.02 + long * 0.17 * (1.0 - 0.8 * share) };
        }
        // Even while it only rubs, a little of the howl stays when it slides far.
        let (to, k) = if self.sings { (1.0, 0.09) } else { (0.35 * share, 0.035) };
        self.open += (to - self.open) * k;
        self.bend *= 1.0 - SLOW / 0.055;
        let pitch = pitch * (1.0 + self.bend + 0.075 * self.sway.run(6.0, noise)) * (1.0 + 0.45 * caught * (1.0 - caught));
        self.step = pitch * STEP;
        self.rough = 0.08 + 0.08 * urge + 0.16 * across;
        self.want = (loud * self.open.max(caught)).max(1e-6);
        self.deep.set(pitch * 1.1, 0.9);
        self.high.set(pitch * 2.7, 1.2);
    }

    fn run(&mut self, noise: &mut Noise) -> f32 {
        self.loud += (self.want - self.loud) * 0.012;
        if self.loud < 1e-5 {
            return 0.0;
        }
        self.phase += self.step * (1.0 + self.luck);
        if self.phase >= 1.0 {
            self.phase -= 1.0;
            self.luck = noise.next() * self.rough;
            self.size = noise.next() * 0.30;
        }
        let pull = if self.phase < 0.78 { self.phase / 0.78 } else { (1.0 - self.phase) / 0.22 };
        let push = pull * (1.0 + self.size) + noise.next() * 0.30;
        (self.deep.run(push) + self.high.run(push) * 0.9) * self.loud
    }
}

pub struct Feel {
    /// Metres per second.
    pub speed: f32,
    /// 0 grips, 1 slides far.
    pub slide: f32,
    /// How far the nose points away from where the car goes, in radians.
    pub angle: f32,
    /// How much the rear wheels spin at the start.
    pub spin: f32,
    pub brake: f32,
    /// Share of the wheels that touch.
    pub road: f32,
    pub kerb: f32,
    /// Share of the wheels off the road.
    pub soft: f32,
    /// Grass, sand, snow, gravel and packed earth, together 1.
    pub earth: [f32; 5],
    pub scrape: f32,
    /// Where the car touches a wall: -1 left, 1 right.
    pub side: f32,
    /// Up to 2.6 in a ford.
    pub wet: f32,
    pub ice: f32,
    /// Steel or a magnet.
    pub deck: f32,
    /// Where the weight is: -1 left, 1 right.
    pub lean: f32,
    /// How hollow the road is under the car.
    pub bridge: f32,
}

#[derive(Default)]
pub struct Tyres {
    tick: u32,
    /// How loud each part is, and where it goes. The names are in `run`.
    now: [f32; 18],
    want: [f32; 18],
    earth: [f32; 5],

    /// Front left, front right, rear left, rear right.
    tyres: [Tyre; 4],
    sway: Drift,
    hop: Drift,
    heat: f32,
    /// How far the slide went that is still on, and 1 in the moment it is over.
    held: f32,
    caught: f32,
    /// How hard the tyres bite then.
    bite: f32,
    /// Follows the brake slowly, so the first bite is known.
    dive: f32,
    rub: Band,

    /// The road is not the same everywhere.
    patch: Drift,
    dark: f32,
    road: [Low; 2],
    tread: [Band; 2],
    often: f32,
    grain: f32,
    texture: Band,

    /// Metres to the next joint in the road, and until the rear wheels are on the last one.
    joint: f32,
    rear: f32,
    gap: f32,
    stripe: f32,
    long: f32,
    thump: f32,
    body: [Band; 2],
    slap: Band,
    hollow: [Band; 3],

    /// Water that still falls off the wheels.
    wake: f32,
    surge: Drift,
    spray: [Low; 2],
    drops: f32,
    arch: Band,
    ford: [[Low; 2]; 2],

    glass: [Band; 2],
    flake: Drift,
    /// Seconds left of a creak in the ice.
    creak: f32,
    crack: f32,
    pull: f32,
    bent: Band,

    blades: Drift,
    hush: [Band; 2],
    under: [[Low; 2]; 2],
    heavy: f32,
    crunch: f32,
    pack: Band,
    squeak: Band,
    grit: f32,
    stones: Band,
    knock: f32,
    floor: Band,
    pings: [Band; 2],
    ping: usize,
    clod: f32,
    clods: Band,

    ribs: [Band; 2],
    beat: Drift,
    plate: Band,

    /// Where the scraping is in its loop.
    scratch: f32,
}

impl Tyres {
    fn think(&mut self, f: &Feel, noise: &mut Noise) {
        let slide = f.slide.clamp(0.0, 1.0);
        let spin = f.spin.clamp(0.0, 1.0);
        let wet = f.wet.clamp(0.0, 2.6);
        let quick = (f.speed / 45.0).clamp(0.0, 1.3);
        let go = (f.speed / 70.0).clamp(0.0, 1.3);
        let hard = f.road * (1.0 - f.soft).max(0.0);

        // Rubber. Hot rubber sings lower, and loaded rubber lower and louder.
        self.heat += (slide.max(spin) - self.heat) * SLOW / 1.1;
        self.dive += (f.brake - self.dive) * SLOW / 0.45;
        let bite = (f.brake - self.dive).max(0.0);
        let hop = self.hop.run(26.0 - 10.0 * spin, noise);
        let across = (f.angle / 0.75).clamp(0.0, 1.0);

        // The moment a slide is over: the rubber chirps up once, the weight falls back on all four wheels, then it is quiet.
        self.caught *= 1.0 - SLOW / 0.075;
        if slide >= self.held {
            self.held = slide;
        } else if self.held > 0.40 && slide < self.held * 0.42 {
            self.bite = self.held * hard * quick.min(1.0).sqrt() * (1.0 - 0.7 * wet.min(1.0)) * (1.0 - f.ice);
            self.caught = 1.0;
            self.thump += self.bite * 1.1;
            self.held = 0.0;
        } else {
            self.held -= (self.held - slide) * SLOW / 1.5;
        }
        let holds = hard * (1.0 - 0.72 * wet.min(1.0)) * (1.0 - 0.75 * f.scrape) * (1.0 - 0.85 * f.ice) * (1.0 + 0.32 * hop);
        // A small angle sings high and light, a wide one howls deep and tears.
        let pitch = (560.0 + 110.0 * slide + 250.0 * quick) * (1.06 - 0.10 * self.heat) * (1.08 - 0.36 * across) * (1.0 + 0.06 * self.sway.run(1.3, noise));
        let lock = (bite * 0.62 + f.brake * 0.17) * quick.min(1.0);
        for (i, tyre) in self.tyres.iter_mut().enumerate() {
            let load = (1.0 + 0.75 * if i % 2 == 0 { -f.lean } else { f.lean }).clamp(0.2, 1.75);
            let (urge, pace, times) = if i < 2 {
                (slide.max(lock), quick.min(1.0), [1.0, 1.045][i])
            } else {
                (slide.max(spin), quick.min(1.0).max(spin), [0.80, 0.842][i - 2] * (1.0 - 0.20 * spin))
            };
            // The rear ones carry a wide slide.
            let wide = if i < 2 { 1.0 - 0.45 * across } else { 0.80 + 0.45 * across };
            let loud = urge.max(0.0).powf(1.2) * pace * load * holds * wide * 0.32 + self.caught * self.bite * load * 0.21;
            tyre.think(urge, across, self.caught, loud, pitch * times * (1.04 - 0.05 * load), noise);
        }
        self.rub.set((640.0 + 520.0 * quick) * (1.0 - 0.30 * across) * (1.0 + 0.14 * hop) * (1.0 - 0.25 * spin), 0.75);
        let grip = slide.sqrt() * (0.35 + 0.65 * slide) * quick.min(1.0);
        let scrub = (grip * (0.18 + 0.46 * across) + f.brake * quick * 0.24 + spin * 0.36) * hard * (1.0 + 0.40 * hop) * (1.0 - 0.5 * wet.min(1.0)) * (1.0 - 0.6 * f.ice);

        // The road under the wheels, that changes a little every few seconds.
        let patch = self.patch.run(0.45, noise);
        self.dark = (90.0 + 270.0 * go) * (1.0 + 0.30 * patch);
        self.tread[0].set((70.0 + 13.5 * f.speed) * (1.0 + 0.05 * patch), 4.0);
        self.tread[1].set((90.0 + 17.4 * f.speed) * (1.0 - 0.04 * hop), 3.5);
        self.texture.set(1300.0 + 900.0 * go + 350.0 * patch, 0.9);
        self.often = 60.0 + 900.0 * go;
        self.gap = if f.bridge > 0.3 { 10.0 } else if f.deck > 0.3 { 7.0 } else { 34.0 };
        self.body[0].set(66.0 + 10.0 * hop, 1.3);
        self.body[1].set(172.0 + 22.0 * patch, 1.6);
        self.slap.set(760.0 + 420.0 * go, 0.8);
        for (band, pitch) in self.hollow.iter_mut().zip([57.0, 96.0, 151.0]) {
            band.set(pitch * (1.0 + 0.07 * self.sway.now + 0.05 * hop), 3.2);
        }

        // Wheels stay wet for a while.
        self.wake += (wet - self.wake) * SLOW / if wet > self.wake { 0.04 } else { 0.55 };
        let film = self.wake.min(1.0);
        let deep = ((self.wake - 0.9) / 1.7).clamp(0.0, 1.0);
        let surge = self.surge.run(5.0, noise);
        self.arch.set(520.0 + 380.0 * go + 160.0 * surge, 1.0);

        let flake = self.flake.run(18.0, noise);
        self.glass[0].set(2500.0 + 1300.0 * go + 700.0 * flake, 1.7);
        self.glass[1].set(980.0 + 480.0 * go + 260.0 * self.sway.now, 1.1);
        self.creak -= SLOW;
        if self.creak < -0.12 && unit(noise) < f.ice * (0.5 + 1.8 * slide + f.brake) * go.min(1.0) * SLOW {
            self.creak = 0.07 + 0.20 * unit(noise);
            self.pull = 70.0 + 90.0 * unit(noise);
            self.bent.set(700.0 + 900.0 * unit(noise), 3.0);
        }
        self.pull *= 1.0 + 0.0022 * flake + 0.0012;
        self.pull = self.pull.min(320.0);

        // Soft ground: one hush whose colour moves from land to land, and what is special in each.
        for (now, want) in self.earth.iter_mut().zip(f.earth) {
            *now += (want - *now) * SLOW / 0.12;
        }
        let [grass, sand, snow, gravel, dirt] = self.earth;
        let blades = self.blades.run(13.0, noise);
        let digs = f.soft * f.road * go.min(1.0).sqrt().max(spin * 0.7) * (1.0 + 0.45 * slide);
        let colour = grass * (2100.0 + 900.0 * go) + sand * (620.0 + 500.0 * go) + snow * (1150.0 + 500.0 * go) + gravel * (950.0 + 700.0 * go) + dirt * (720.0 + 620.0 * go);
        for (band, way) in self.hush.iter_mut().zip([1.0, -1.0]) {
            band.set(colour.max(200.0) * (1.0 + 0.22 * way * blades + 0.10 * surge), 0.55);
        }
        self.heavy = (grass * 105.0 + sand * 190.0 + snow * 130.0 + gravel * 160.0 + dirt * 120.0) * (0.75 + 0.7 * go) * (1.0 + 0.25 * surge);
        let swish = digs * (grass * 0.20 * (1.0 + 0.55 * blades) + sand * 0.17 * (1.0 + 0.3 * surge) + snow * 0.10 + gravel * 0.13 + dirt * 0.26 * (1.0 + 0.35 * blades));
        let weight = digs * (grass * 0.9 + sand * 2.3 * (1.0 + 0.25 * surge) + snow * 1.1 + gravel * 1.2 + dirt * 2.6 * (1.0 + 0.2 * surge));
        let bumps = digs * (grass * 0.62 + sand * 0.30 + snow * 0.34 + gravel * 0.42 + dirt * 1.3);
        self.clods.set(430.0 + 260.0 * go + 110.0 * blades, 0.9);
        self.pack.set(980.0 + 420.0 * go + 180.0 * blades, 0.8);
        self.squeak.set(1750.0 + 420.0 * blades + 260.0 * flake, 7.0);
        self.stones.set(1650.0 + 500.0 * go + 380.0 * blades, 1.0);
        self.floor.set(330.0 + 50.0 * hop, 2.0);

        // A deck: the ribs under the steel go by so fast that they rush. Wide bands, so no tone stands in them.
        let high = 74.0 + 96.0 * go;
        let beat = self.beat.run(7.0, noise);
        self.ribs[0].set(high * (1.0 + 0.10 * beat), 1.5);
        self.ribs[1].set(high * 2.3 * (1.0 - 0.12 * beat), 1.3);
        self.plate.set(high * (5.6 + 0.9 * surge), 1.4);

        self.want = [
            scrub,
            go * hard * (0.95 + 0.12 * patch) + go * f.road * f.soft * 0.25,
            go * hard * (0.13 + 0.05 * patch) * (1.0 - 0.6 * film),
            go.min(1.0) * hard * (0.9 + 0.35 * patch) * (1.0 - 0.7 * film) * (1.0 - 0.8 * f.ice.max(f.deck)),
            hard * (go * 2.5).min(1.0) * (0.10 + 0.04 * patch + 0.26 * f.bridge + 0.13 * f.deck),
            f.kerb * f.road * go.min(1.0).sqrt() * 0.62,
            f.bridge * hard * go.sqrt() * (0.85 + 0.25 * surge),
            film * f.road * go * (0.12 + 0.09 * slide) * (1.0 + 0.22 * surge),
            self.wake.min(1.6) * f.road * go.min(1.0) * 0.55,
            deep * f.road * go.min(1.0).sqrt() * (1.0 + 0.35 * surge) * 1.7,
            f.ice * f.road * go.min(1.0) * (0.85 + 0.4 * flake),
            swish,
            weight,
            bumps,
            digs * snow,
            digs * gravel,
            f.deck * f.road * go.min(1.0).sqrt() * (1.0 + 0.25 * beat) * 0.62,
            digs * dirt,
        ]
        .map(|v| v.max(1e-6));
    }

    pub fn run(&mut self, f: &Feel, noise: &mut Noise) -> [f32; 2] {
        if self.tick == 0 {
            self.think(f, noise);
        }
        self.tick = (self.tick + 1) % EVERY;
        for (now, want) in self.now.iter_mut().zip(self.want) {
            *now += (want - *now) * 0.0022;
        }
        let [scrub, roll, tread, grain, joint, kerb, boom, film, arch, ford, ice, swish, weight, bumps, snow, gravel, deck, dirt] = self.now;
        let ears = [noise.next(), noise.next()];
        let hiss = noise.next();
        let wide = ears[0] + ears[1];
        let mut out = [0.0f32; 2];

        for (i, tyre) in self.tyres.iter_mut().enumerate() {
            let sound = tyre.run(noise);
            out[i % 2] += sound * 0.9;
            out[1 - i % 2] += sound * 0.5;
        }
        let mut both = self.rub.run(hiss) * scrub;

        // Asphalt: a rumble, the tread that hums through it, and the small stones in it.
        if chance(noise, self.often) {
            self.grain += noise.next().powi(3) * 3.0;
        }
        self.grain = self.grain * (1.0 - STEP / 0.00035) + 1e-9;
        both += (self.tread[0].run(wide) + self.tread[1].run(hiss)) * tread + self.texture.run(self.grain) * grain * 0.10;

        // Both axles go over every joint and every stripe.
        let moved = f.speed.max(0.0) * STEP;
        self.joint -= moved;
        if self.joint <= 0.0 {
            self.joint = self.gap * (0.7 + 0.9 * unit(noise));
            self.rear = BASE;
            self.thump += joint;
        }
        if self.rear > 0.0 {
            self.rear -= moved;
            if self.rear <= 0.0 {
                self.thump += joint * 0.8;
            }
        }
        let was = self.stripe;
        self.stripe += moved;
        if was < BASE % STRIPE && self.stripe >= BASE % STRIPE {
            self.thump += kerb * (0.62 + 0.38 * noise.next());
        }
        if self.stripe >= STRIPE + self.long {
            self.stripe = 0.0;
            // Paint, dirt and wear: no stripe is like the one before it.
            self.long = noise.next() * 0.17;
            self.thump += kerb * (0.95 + 0.50 * noise.next());
        }
        if bumps > 1e-5 && chance(noise, 5.0 + 0.32 * f.speed) {
            self.thump += bumps * unit(noise);
        }
        self.thump = self.thump * (1.0 - STEP / 0.0038) + 1e-9;
        let knock = self.thump + hiss * 1e-7;
        both += self.body[0].run(knock) * 0.95 + self.body[1].run(knock) * 0.70 + self.slap.run(hiss * self.thump) * 0.75;
        if boom > 1e-5 {
            let push = wide * 0.9 + self.thump * 3.0;
            both += self.hollow.iter_mut().map(|h| h.run(push)).sum::<f32>() * boom;
        }

        if arch > 1e-5 {
            if chance(noise, 40.0 + 420.0 * arch) {
                self.drops += unit(noise).powi(2);
            }
            self.drops = self.drops * (1.0 - STEP / 0.0016) + 1e-9;
            both += self.arch.run(hiss * self.drops) * arch * 0.55;
        }
        if ice > 1e-5 {
            let thin = self.glass[0].run(hiss) * 0.42 + self.glass[1].run(ears[0]) * 0.36;
            self.crack = self.crack * (1.0 - STEP / 0.0009) + 1e-9;
            if self.creak > 0.0 && chance(noise, self.pull * 2.0) {
                self.crack = 0.5 + 0.5 * unit(noise);
            }
            both += (thin + self.bent.run(self.crack) * 0.40) * ice;
        }
        if snow > 1e-5 {
            if chance(noise, 16.0 + 0.7 * f.speed) {
                self.crunch = self.crunch.max(0.3 + 0.7 * unit(noise));
            }
            self.crunch = self.crunch * (1.0 - STEP / 0.013) + 1e-9;
            let dry = hiss * self.crunch;
            both += (self.pack.run(dry) * 0.85 + self.squeak.run(dry) * 0.55 * self.crunch) * snow;
        }
        if gravel > 1e-5 {
            if chance(noise, 70.0 + 16.0 * f.speed) {
                self.grit = noise.next().powi(3) * 4.6;
            }
            self.grit = self.grit * (1.0 - STEP / 0.0006) + 1e-9;
            // A bigger one hits the floor. Some of them ping.
            if chance(noise, 5.0 + 0.5 * f.speed) {
                let size = unit(noise);
                self.knock += size;
                if unit(noise) < 0.45 {
                    let pitch = 1700.0 + 2500.0 * unit(noise);
                    self.ping = 1 - self.ping;
                    let ping = &mut self.pings[self.ping];
                    ping.set(pitch, PI * pitch * 0.0045);
                    ping.hit(size * 0.10);
                }
            }
            self.knock = self.knock * (1.0 - STEP / 0.0014) + 1e-9;
            let pings = self.pings.iter_mut().map(|p| p.run(hiss * 1e-6)).sum::<f32>();
            both += (self.stones.run(self.grit) * 0.50 + self.grit * 0.05 + self.floor.run(self.knock) * 0.60 + pings) * gravel;
        }
        if deck > 1e-5 {
            both += (self.ribs[0].run(wide) * 0.75 + self.ribs[1].run(hiss) * 0.70 + self.plate.run(ears[1]) * 0.62) * deck;
        }
        if dirt > 1e-5 {
            // Clods come off the tread and drum on the arches, dull and never two alike.
            if chance(noise, 26.0 + 5.5 * f.speed) {
                self.clod += unit(noise).powi(3) * 1.5;
            }
            self.clod = self.clod * (1.0 - STEP / 0.0034) + 1e-9;
            both += self.clods.run(hiss * self.clod) * dirt * 1.1;
        }

        // The side of the car on concrete. Faster is higher and louder, and a car that stands makes no sound.
        let go = (f.speed / 70.0).min(1.3);
        self.scratch = (self.scratch + 0.72 + 0.42 * go.min(1.2)) % (SCRAPE.len() / 2 - 1) as f32;
        let along = sample(SCRAPE, self.scratch).unwrap_or(0.0) * f.scrape * (f.speed / 8.0).min(1.0) * (0.45 + 0.55 * go.min(1.0)) * 0.80;
        let side = f.side * 0.6;

        for (i, out) in out.iter_mut().enumerate() {
            let n = ears[i];
            *out += both + self.road[i].run(n, self.dark) * roll + along * [1.0 - side, 1.0 + side][i].min(1.0);
            if film > 1e-5 {
                *out += (n - self.spray[i].run(n, 2100.0) * 0.6) * film;
            }
            if ford > 1e-5 {
                let [a, b] = &mut self.ford[i];
                *out += b.run(a.run(n, 420.0), 900.0) * ford;
            }
            if weight > 1e-5 {
                let [a, b] = &mut self.under[i];
                *out += self.hush[i].run(n) * swish + b.run(a.run(n, self.heavy), self.heavy * 1.7) * weight;
            }
        }
        out
    }
}
