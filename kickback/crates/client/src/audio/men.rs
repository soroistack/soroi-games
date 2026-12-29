//! The voices of men. The shouts are recorded. Cries, effort, breath and the cheer are made in code: a throat that is never
//! quite steady, a mouth that moves, and breath, without words.

use super::{studio::{Recipe, recording, takes}, *};

/// What teammates shout, by two voices made with ElevenLabs.
const SHOUTS: [(Say, [&[u8]; VOICES]); 6] = [
    (Say::FragOut, [include_bytes!("../../sounds/bark_0_0.ogg"), include_bytes!("../../sounds/bark_1_0.ogg")]),
    (Say::Reloading, [include_bytes!("../../sounds/bark_0_1.ogg"), include_bytes!("../../sounds/bark_1_1.ogg")]),
    (Say::ManDown, [include_bytes!("../../sounds/bark_0_2.ogg"), include_bytes!("../../sounds/bark_1_2.ogg")]),
    (Say::Grenade, [include_bytes!("../../sounds/bark_0_3.ogg"), include_bytes!("../../sounds/bark_1_3.ogg")]),
    (Say::Contact, [include_bytes!("../../sounds/bark_0_4.ogg"), include_bytes!("../../sounds/bark_1_4.ogg")]),
    (Say::TakingFire, [include_bytes!("../../sounds/bark_0_5.ogg"), include_bytes!("../../sounds/bark_1_5.ogg")]),
];
pub(super) const VOICES: usize = 2;

/// Pitch in Hz of a calm voice, and how much shorter than usual the mouth is. A soldier keeps his by his id.
const THROATS: [(f32, f32); 4] = [(112.0, 1.0), (128.0, 1.05), (98.0, 0.95), (140.0, 1.09)];
/// How many voices a chorus has.
const CHORUS: usize = 9;

/// The first four tones of a mouth in Hz.
type Mouth = [f32; 4];
const AH: Mouth = [760.0, 1180.0, 2480.0, 3450.0];
const OO: Mouth = [360.0, 800.0, 2250.0, 3200.0];
const UH: Mouth = [560.0, 1300.0, 2450.0, 3400.0];

/// Points of a line over the whole call: (when, 0..1, and how much).
type Line = &'static [(f32, f32)];

#[derive(Clone, Copy)]
struct Cry {
    len: f32,
    /// Times the calm pitch.
    pitch: Line,
    loud: Line,
    mouth: &'static [(f32, Mouth)],
    /// 0 is a murmur, 1 a full shout.
    effort: f32,
    breath: f32,
    /// The voice sets in this late, 0..1. Before it there is only air.
    onset: f32,
}

const HURT: Cry = Cry {
    len: 0.3,
    pitch: &[(0.0, 1.9), (0.3, 1.6), (1.0, 1.0)],
    loud: &[(0.0, 0.0), (0.06, 1.0), (0.4, 0.6), (1.0, 0.0)],
    mouth: &[(0.0, UH), (0.4, AH), (1.0, OO)],
    effort: 0.7,
    breath: 0.45,
    onset: 0.02,
};
const LAST_CRY: Cry = Cry {
    len: 0.95,
    pitch: &[(0.0, 2.1), (0.15, 2.2), (0.5, 1.5), (1.0, 0.8)],
    loud: &[(0.0, 0.0), (0.05, 1.0), (0.35, 0.7), (0.7, 0.25), (1.0, 0.0)],
    mouth: &[(0.0, AH), (0.4, AH), (0.75, UH), (1.0, OO)],
    effort: 0.75,
    breath: 0.5,
    onset: 0.02,
};
const HEAVE: Cry = Cry {
    len: 0.24,
    pitch: &[(0.0, 1.2), (0.4, 1.35), (1.0, 1.05)],
    loud: &[(0.0, 0.0), (0.15, 0.7), (0.6, 0.5), (1.0, 0.0)],
    mouth: &[(0.0, UH), (1.0, OO)],
    effort: 0.35,
    breath: 0.7,
    onset: 0.15,
};
const CHEER: Cry = Cry {
    len: 1.9,
    pitch: &[(0.0, 1.7), (0.16, 2.0), (0.26, 1.9), (0.4, 2.5), (0.75, 2.4), (1.0, 1.7)],
    loud: &[(0.0, 0.0), (0.05, 0.7), (0.18, 0.8), (0.25, 0.35), (0.34, 1.0), (0.75, 0.9), (1.0, 0.0)],
    mouth: &[(0.0, OO), (0.2, OO), (0.32, AH), (1.0, AH)],
    effort: 0.95,
    breath: 0.2,
    onset: 0.03,
};

pub(super) fn recipes(list: &mut Vec<Recipe>) {
    for (say, files) in SHOUTS {
        for file in files {
            takes(list, Sfx::Shout(say), 1, move |_| recording(file, 1.0));
        }
    }
    for (key, cry) in [(Sfx::Hurt, HURT), (Sfx::LastCry, LAST_CRY), (Sfx::Heave, HEAVE)] {
        for throat in THROATS {
            takes(list, key, 1, move |rng| voice(rng, throat, &cry));
        }
    }
    takes(list, Sfx::Breath, 3, breath);
    takes(list, Sfx::Cheer, 2, cheer);
}

/// Where the line is at `u`: how far between two of its points.
fn between(times: impl Iterator<Item = f32>, u: f32) -> (usize, f32) {
    let (mut last, mut k) = (0.0, 0);
    for (i, t) in times.enumerate() {
        if u <= t && i > 0 {
            return (i - 1, ((u - last) / (t - last).max(1e-4)).clamp(0.0, 1.0));
        }
        (last, k) = (t, i);
    }
    (k, 0.0)
}

fn on(line: Line, u: f32) -> f32 {
    let (i, k) = between(line.iter().map(|p| p.0), u);
    lerp(line[i].1, line[(i + 1).min(line.len() - 1)].1, k * k * (3.0 - 2.0 * k))
}

fn shape(mouth: &[(f32, Mouth)], u: f32) -> Mouth {
    let (i, k) = between(mouth.iter().map(|p| p.0), u);
    let (a, b) = (mouth[i].1, mouth[(i + 1).min(mouth.len() - 1)].1);
    std::array::from_fn(|f| lerp(a[f], b[f], k))
}

fn voice(rng: &mut Rng, (base, size): (f32, f32), cry: &Cry) -> Vec<f32> {
    let len = cry.len * jitter(1.0, 0.06);
    let n = idx(len);
    let mut b = vec![0.0; n + idx(0.03)];
    let base = base * jitter(1.0, 0.05);
    let mut tract: [Biquad; 5] = std::array::from_fn(|_| Biquad::default());
    let (mut air, mut chest) = (Biquad::new(Pass::High, 1500.0, 0.7), Biquad::new(Pass::Low, 300.0, 0.7));
    // A tired throat closes a little differently each time.
    let (mut phase, mut drift, mut slip, mut hard, mut odd) = (0.0f32, 0.0f32, 0.0f32, 1.0f32, false);
    // How long the throat is open in each stroke. A shout snaps shut early.
    let open = 0.64 - 0.2 * cry.effort;
    for (j, out) in b.iter_mut().take(n).enumerate() {
        let u = j as f32 / n as f32;
        if j % 32 == 0 {
            // A shout opens the jaw, which lifts the first tone.
            let [f1, f2, f3, f4] = shape(cry.mouth, u);
            let tones = [f1 * (1.0 + 0.16 * cry.effort), f2, f3, f4, 4600.0];
            for (band, (f, q)) in tract.iter_mut().zip(tones.into_iter().zip([4.5, 7.0, 10.0, 10.0, 9.0])) {
                band.set(Pass::Band, f * size, q);
            }
        }
        let white = rng.f32() * 2.0 - 1.0;
        drift += (white - drift) * 0.0006;
        phase += base * on(cry.pitch, u) * (1.0 + 1.6 * drift + slip) / SR;
        if phase >= 1.0 {
            phase -= 1.0;
            odd = !odd;
            slip = (rng.f32() * 2.0 - 1.0) * (0.008 + 0.014 * cry.effort);
            hard = (1.0 - 0.28 * cry.effort * rng.f32()) * if odd { 1.0 - 0.16 * cry.effort } else { 1.0 };
        }
        let flow = if phase < open {
            let x = phase / open;
            (4.24 * x).sin() * (2.2 * x).exp() / 8.05
        } else {
            -(-(phase - open) * 24.0).exp()
        };
        let voiced = ((u - cry.onset) / 0.05).clamp(0.0, 1.0);
        let hiss = air.run(white) * cry.breath * (1.4 - voiced * if phase < open { 0.4 } else { 1.0 });
        let x = flow * hard * voiced + hiss;
        let mut said = 0.25 * chest.run(x);
        for (k, band) in tract.iter_mut().enumerate() {
            let gain = [1.0, -0.85, 0.5, -0.36, 0.2][k] * if k > 1 { 0.6 + 1.1 * cry.effort } else { 1.0 };
            said += band.run(x) * gain;
        }
        *out = (said * (1.6 + 2.4 * cry.effort)).tanh() * on(cry.loud, u);
    }
    finish(b, 0.85)
}

/// A hard breath in and out.
fn breath(rng: &mut Rng) -> Vec<f32> {
    let mut b = vec![0.0; idx(1.35)];
    for (at, f1, f2, amp) in [(0.0, 900.0, 2300.0, 0.7), (0.62, 620.0, 1500.0, 1.0)] {
        let (mut low, mut high) = (Biquad::new(Pass::Band, jitter(f1, 0.1), 1.6), Biquad::new(Pass::Band, jitter(f2, 0.1), 1.8));
        noise(&mut b, rng, at, amp, 0.16, 0.13, |x| low.run(x) + 0.6 * high.run(x));
    }
    finish(b, 0.6)
}

/// The men who won.
fn cheer(rng: &mut Rng) -> Vec<f32> {
    chorus(rng, 3.0, CHORUS, 0.45, &CHEER)
}

/// A few men yell as they get into a trench.
pub(super) fn shouting(rng: &mut Rng) -> Vec<f32> {
    chorus(rng, 1.9, 5, 0.3, &Cry { len: 1.1, ..CHEER })
}

fn chorus(rng: &mut Rng, seconds: f32, men: usize, spread: f32, cry: &Cry) -> Vec<f32> {
    let mut b = vec![0.0; idx(seconds)];
    for k in 0..men {
        let man = voice(rng, THROATS[k % THROATS.len()], cry);
        let (at, loud) = (idx(rng.f32() * spread), 0.4 + 0.6 * rng.f32());
        for (out, x) in b.iter_mut().skip(at).zip(&man) {
            *out += x * loud;
        }
    }
    drive(&mut b, 1.3);
    finish(b, 0.85)
}
