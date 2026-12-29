//! The sounds of the world around the fight. All of them are made here, like most sounds of the parent module.

use super::*;
use crate::life::{Sound, Voice as Call};

pub(super) fn play_calls(mut calls: MessageReader<Call>, mut play: impl FnMut(Sfx, Vec2, f32)) {
    for c in calls.read() {
        play(Sfx::Life(c.kind), c.pos, c.volume);
    }
}

/// A voice of an animal: a buzz from the throat through the shape of the mouth. `pitch` and `mouth` follow 0..1 of
/// the call.
fn throat(b: &mut [f32], rng: &mut Rng, start: f32, len: f32, amp: f32, rough: f32, pitch: impl Fn(f32) -> f32, mouth: [(f32, f32, f32); 3]) {
    let mut forms = mouth.map(|(f, q, _)| Biquad::new(Pass::Band, f, q));
    let (mut phase, mut drift) = (0.0f32, 0.0f32);
    let n = idx(len);
    for (j, out) in b.iter_mut().skip(idx(start)).take(n).enumerate() {
        let u = j as f32 / n as f32;
        let w = rng.f32() * 2.0 - 1.0;
        drift += (w - drift) * 0.01;
        phase = (phase + pitch(u) * (1.0 + drift * rough) / SR).fract();
        let buzz = (1.0 - 2.0 * phase) * (1.0 - rough * 0.5) + w * rough;
        let env = (u / 0.12).min(1.0) * ((1.0 - u) / 0.35).min(1.0);
        *out += forms.iter_mut().zip(mouth).map(|(f, m)| f.run(buzz) * m.2).sum::<f32>() * env * amp;
    }
}

pub(super) fn synth(rng: &mut Rng) -> Vec<(Sfx, Vec<f32>)> {
    let mut out: Vec<(Sfx, Vec<f32>)> = Vec::new();
    let mut add = |kind: Sound, b: Vec<f32>, peak: f32| out.push((Sfx::Life(kind), finish(b, peak)));
    for k in 0..4 {
        // One short bark, or two.
        let mut b = vec![0.0; idx(0.75)];
        let size = jitter(1.0, 0.12);
        for t in if k % 2 == 0 { vec![0.0] } else { vec![0.0, 0.3] } {
            throat(&mut b, rng, t, 0.17, 1.0, 0.45, |u| size * (210.0 + 330.0 * (u * 3.4).min(1.0) - 260.0 * u), [(620.0 * size, 2.5, 1.0), (1250.0 * size, 3.0, 0.8), (2500.0, 3.0, 0.3)]);
            thump(&mut b, t, 260.0, 130.0, 0.02, 0.35, 0.05);
        }
        drive(&mut b, 2.0);
        echo(&mut b, &[(0.21, 0.16)]);
        add(Sound::Bark, b, 0.85);
        let mut b = vec![0.0; idx(0.8)];
        throat(&mut b, rng, 0.0, jitter(0.62, 0.2), 1.0, 0.08, |u| 720.0 + 260.0 * (u * 3.0).sin() - 200.0 * u, [(1000.0, 3.0, 1.0), (2100.0, 4.0, 0.4), (3300.0, 4.0, 0.1)]);
        add(Sound::Whine, b, 0.6);
        let mut b = vec![0.0; idx(1.2)];
        throat(&mut b, rng, 0.0, 1.1, 1.0, 0.7, |u| 74.0 + 14.0 * (u * 9.0).sin(), [(380.0, 2.0, 1.0), (900.0, 2.5, 0.5), (1700.0, 2.0, 0.2)]);
        add(Sound::Growl, b, 0.6);
        let mut b = vec![0.0; idx(2.3)];
        let deep = jitter(1.0, 0.1);
        throat(&mut b, rng, 0.0, jitter(1.7, 0.15), 1.0, 0.16, |u| deep * (96.0 + 58.0 * (u * 2.2).min(1.0) - 48.0 * (u - 0.6).max(0.0)), [(290.0, 2.0, 1.0), (680.0, 3.0, 0.55), (2300.0, 3.0, 0.1)]);
        echo(&mut b, &[(0.26, 0.22), (0.5, 0.1)]);
        add(Sound::Moo, b, 0.8);
        let mut b = vec![0.0; idx(0.75)];
        throat(&mut b, rng, 0.0, jitter(0.33, 0.15), 1.0, 0.65, |u| 530.0 - 110.0 * u, [(1250.0, 2.5, 1.0), (1750.0, 3.0, 0.8), (3000.0, 2.0, 0.3)]);
        drive(&mut b, 1.8);
        echo(&mut b, &[(0.24, 0.22)]);
        add(Sound::Caw, b, 0.7);
        // Sparrows: short falling whistles, never twice the same.
        let mut b = vec![0.0; idx(0.6)];
        for j in 0..2 + k {
            let f = jitter(4300.0, 0.18);
            thump(&mut b, j as f32 * jitter(0.1, 0.25), f * 1.28, f, 0.012, 0.7, 0.014);
        }
        add(Sound::Chirp, b, 0.55);
        // Many wings at once: soft puffs that spread out.
        let mut b = vec![0.0; idx(1.0)];
        for j in 0..22 {
            let u = j as f32 / 22.0;
            let mut air = Biquad::new(Pass::Band, jitter(1050.0, 0.35), 0.9);
            let start = u * 0.8 + 0.02 * rng.f32();
            noise(&mut b, rng, start, (1.0 - u).powf(1.2) * 1.4, 0.006, 0.016, |x| air.run(x));
        }
        add(Sound::Flap, b, 0.6);
        // Packed powder: it squeaks as it gives way.
        let mut b = vec![0.0; idx(0.3)];
        let mut grain = Biquad::new(Pass::Band, jitter(2300.0, 0.15), 1.8);
        crackle(&mut b, rng, 0.0, 0.15, 1500.0, 2.0, |x| grain.run(x));
        let mut press = Biquad::new(Pass::Band, jitter(700.0, 0.15), 1.0);
        noise(&mut b, rng, 0.02, 1.2, 0.05, 0.035, |x| press.run(x));
        add(Sound::SnowStep, b, 0.6);
        // In with a slap, out with a suck.
        let mut b = vec![0.0; idx(0.4)];
        thump(&mut b, 0.0, 150.0, 70.0, 0.02, 0.8, 0.04);
        let mut wet = Biquad::new(Pass::Band, jitter(620.0, 0.2), 2.0);
        noise(&mut b, rng, 0.0, 1.8, 0.004, 0.03, |x| wet.run(x));
        for j in 0..6 {
            let f = 320.0 + 90.0 * j as f32;
            let mut suck = Biquad::new(Pass::Band, f, 6.0);
            noise(&mut b, rng, 0.13 + 0.016 * j as f32, 1.1, 0.008, 0.012, |x| suck.run(x));
        }
        add(Sound::MudStep, b, 0.6);
        let mut b = vec![0.0; idx(0.35)];
        let mut leaf = Biquad::new(Pass::Band, jitter(2900.0, 0.2), 1.1);
        crackle(&mut b, rng, 0.0, 0.2, 420.0, 2.4, |x| leaf.run(x));
        rustle(&mut b, rng, 0.0, 0.5);
        add(Sound::LeafStep, b, 0.6);
    }
    {
        // Thin iron, cracked: a dull clank.
        let mut b = vec![0.0; idx(0.4)];
        tap(&mut b, rng, 0.0, 1.0, 620.0);
        metal(&mut b, rng, 0.0, 0.2, 910.0, 0.015);
        add(Sound::CowBell, b, 0.5);
    }
    out
}
