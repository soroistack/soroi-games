//! What bullets and blasts do to things: earth, wood, brick, concrete, steel and water each answer in their own way.

use super::{studio::{Recipe, recording, takes}, *};

const BLASTS: [&[u8]; 4] = [include_bytes!("../../sounds/blast_0.ogg"), include_bytes!("../../sounds/blast_1.ogg"), include_bytes!("../../sounds/blast_2.ogg"), include_bytes!("../../sounds/blast_3.ogg")];
const SNAPS: [&[u8]; 4] = [include_bytes!("../../sounds/snap_0.ogg"), include_bytes!("../../sounds/snap_1.ogg"), include_bytes!("../../sounds/snap_2.ogg"), include_bytes!("../../sounds/snap_3.ogg")];
const FLYBYS: [&[u8]; 3] = [include_bytes!("../../sounds/flyby_0.ogg"), include_bytes!("../../sounds/flyby_1.ogg"), include_bytes!("../../sounds/flyby_2.ogg")];
/// Made with ElevenLabs, like the shouts and most of what never stops.
const CROW: &[u8] = include_bytes!("../../sounds/crow_0.ogg");
const FLOCK: &[u8] = include_bytes!("../../sounds/crow_1.ogg");

pub(super) fn recipes(list: &mut Vec<Recipe>) {
    for (key, files) in [(Sfx::Snap, SNAPS.as_slice()), (Sfx::Flyby, &FLYBYS), (Sfx::Blast, &BLASTS), (Sfx::Crow, &[CROW]), (Sfx::Flock, &[FLOCK])] {
        for file in files {
            takes(list, key, 1, move |_| recording(file, 1.0));
        }
    }
    for file in BLASTS {
        takes(list, Sfx::FarBlast, 1, move |rng| firearm::far(rng, &recording(file, 0.85), 3.4, 330.0));
    }
    for m in [Material::Earth, Material::Concrete, Material::Metal, Material::Wood, Material::Brick, Material::Rubble] {
        takes(list, Sfx::Impact(m), 4, move |rng| impact(rng, m));
    }
    takes(list, Sfx::Bag, 4, bag);
    takes(list, Sfx::Shower, 4, shower);
    takes(list, Sfx::Splash, 4, splash);
    takes(list, Sfx::Ricochet, 3, ricochet);
    takes(list, Sfx::Daze, 2, daze);
    takes(list, Sfx::Wade, 4, wade);
    takes(list, Sfx::Plunge, 2, plunge);
}

fn impact(rng: &mut Rng, m: Material) -> Vec<f32> {
    let mut b = vec![0.0; idx(0.55)];
    match m {
        Material::Earth => {
            // A dull thud, then the thrown dirt patters down.
            thump(&mut b, 0.0, jitter(230.0, 0.15), 95.0, 0.01, 0.8, 0.035);
            let mut soft = Biquad::new(Pass::Band, jitter(360.0, 0.2), 0.8);
            noise(&mut b, rng, 0.0, 4.2, 0.0006, 0.03, |x| soft.run(x));
            let mut puff = Biquad::new(Pass::Band, jitter(1400.0, 0.2), 0.7);
            noise(&mut b, rng, 0.002, 1.2, 0.004, 0.04, |x| puff.run(x));
            let mut dirt = Biquad::new(Pass::Band, jitter(1500.0, 0.25), 1.2);
            crackle(&mut b, rng, 0.07, 0.4, 150.0, 2.6, |x| dirt.run(x));
        }
        Material::Wood => {
            // A plank: hollow, short, and splinters fly off it.
            let tone = jitter(1.0, 0.18);
            for (f, amp, decay) in [(265.0, 1.0, 0.032), (590.0, 0.7, 0.022), (1010.0, 0.4, 0.014)] {
                thump(&mut b, 0.0, f * tone * 1.05, f * tone, 0.006, amp, decay);
            }
            let mut bite = Biquad::new(Pass::Band, jitter(2300.0, 0.2), 0.8);
            noise(&mut b, rng, 0.0, 2.6, 0.0, 0.006, |x| bite.run(x));
            let mut body = Biquad::new(Pass::Band, 480.0 * tone, 2.2);
            noise(&mut b, rng, 0.0, 3.0, 0.0005, 0.024, |x| body.run(x));
            let mut splinters = Biquad::new(Pass::Band, jitter(3300.0, 0.2), 1.8);
            crackle(&mut b, rng, 0.012, 0.16, 330.0, 1.7, |x| splinters.run(x));
        }
        Material::Brick => {
            let mut bite = Biquad::new(Pass::Band, jitter(2700.0, 0.18), 0.7);
            noise(&mut b, rng, 0.0, 3.0, 0.0, 0.007, |x| bite.run(x));
            let mut body = Biquad::new(Pass::Band, jitter(760.0, 0.18), 1.0);
            noise(&mut b, rng, 0.0, 3.6, 0.0005, 0.03, |x| body.run(x));
            thump(&mut b, 0.0, jitter(210.0, 0.15), 75.0, 0.012, 0.8, 0.04);
            // Crumbs, and a breath of dust.
            let mut crumbs = Biquad::new(Pass::Band, jitter(2100.0, 0.2), 1.6);
            crackle(&mut b, rng, 0.03, 0.4, 210.0, 2.0, |x| crumbs.run(x));
            let mut dust = Biquad::new(Pass::Band, 3800.0, 0.6);
            noise(&mut b, rng, 0.01, 0.22, 0.03, 0.11, |x| dust.run(x));
        }
        Material::Concrete => {
            let mut bite = Biquad::new(Pass::Band, jitter(3700.0, 0.15), 0.7);
            noise(&mut b, rng, 0.0, 3.4, 0.0, 0.0055, |x| bite.run(x));
            let mut body = Biquad::new(Pass::Band, jitter(1150.0, 0.15), 1.1);
            noise(&mut b, rng, 0.0, 3.0, 0.0004, 0.02, |x| body.run(x));
            thump(&mut b, 0.0, jitter(260.0, 0.15), 95.0, 0.01, 0.7, 0.03);
            for _ in 0..7 {
                let t = 0.05 + rng.f32() * 0.42;
                let mut chip = Biquad::new(Pass::Band, jitter(3600.0, 0.3), 3.0);
                noise(&mut b, rng, t, 0.9 * (1.0 - t), 0.0, 0.004, |x| chip.run(x));
            }
        }
        Material::Rubble => {
            for _ in 0..5 {
                let t = rng.f32().powi(2) * 0.3;
                let mut stone = Biquad::new(Pass::Band, jitter(720.0, 0.4), 1.8);
                noise(&mut b, rng, t, 3.2 * (1.0 - 2.4 * t).max(0.2), 0.0003, 0.016, |x| stone.run(x));
            }
            let mut bite = Biquad::new(Pass::Band, jitter(2300.0, 0.2), 0.8);
            noise(&mut b, rng, 0.0, 2.2, 0.0, 0.006, |x| bite.run(x));
            let mut grit = Biquad::new(Pass::Band, jitter(2700.0, 0.2), 1.3);
            crackle(&mut b, rng, 0.02, 0.42, 260.0, 1.7, |x| grit.run(x));
        }
        Material::Metal => {
            // Thick steel: a hard clank that dies at once. It must not ring.
            let tone = jitter(1.0, 0.16);
            for (f, amp, decay) in [(430.0, 0.7, 0.04), (770.0, 0.6, 0.034), (1290.0, 0.5, 0.026), (2140.0, 0.34, 0.018), (3350.0, 0.2, 0.011)] {
                thump(&mut b, 0.0, f * tone * 1.02, f * tone, 0.008, amp, decay);
            }
            let mut bite = Biquad::new(Pass::High, 2900.0, 0.7);
            noise(&mut b, rng, 0.0, 1.5, 0.0, 0.0035, |x| bite.run(x));
            let mut plate = Biquad::new(Pass::Band, jitter(900.0, 0.15), 1.3);
            noise(&mut b, rng, 0.0, 2.6, 0.0004, 0.022, |x| plate.run(x));
            let mut loose = Biquad::new(Pass::Band, jitter(2600.0, 0.2), 2.0);
            crackle(&mut b, rng, 0.02, 0.09, 160.0, 0.8, |x| loose.run(x));
        }
    }
    drive(&mut b, 1.7);
    finish(b, 0.9)
}

/// A sandbag swallows the bullet: a tight dull slap of canvas, then sand runs out of the hole.
fn bag(rng: &mut Rng) -> Vec<f32> {
    let mut b = vec![0.0; idx(0.75)];
    thump(&mut b, 0.0, jitter(320.0, 0.12), 130.0, 0.007, 1.0, 0.026);
    let mut cloth = Biquad::new(Pass::Band, jitter(620.0, 0.12), 1.1);
    noise(&mut b, rng, 0.0, 3.4, 0.0004, 0.016, |x| cloth.run(x));
    let mut slap = Biquad::new(Pass::Band, jitter(2100.0, 0.15), 0.8);
    noise(&mut b, rng, 0.0, 1.3, 0.0, 0.004, |x| slap.run(x));
    drive(&mut b, 1.7);
    let mut sand = Biquad::new(Pass::Band, jitter(3300.0, 0.15), 0.7);
    noise(&mut b, rng, 0.03, 0.16, 0.05, jitter(0.13, 0.25), |x| sand.run(x));
    let mut grains = Biquad::new(Pass::Band, jitter(2700.0, 0.2), 1.2);
    crackle(&mut b, rng, 0.06, 0.55, 420.0, 0.5, |x| grains.run(x));
    finish(b, 0.9)
}

/// The parapet over your head is hit: the ground jumps, and earth comes down on helmet and shoulders.
fn shower(rng: &mut Rng) -> Vec<f32> {
    let mut b = vec![0.0; idx(1.15)];
    thump(&mut b, 0.0, jitter(170.0, 0.12), 72.0, 0.016, 1.0, 0.06);
    let mut jolt = Biquad::new(Pass::Band, jitter(270.0, 0.15), 0.8);
    noise(&mut b, rng, 0.0, 3.2, 0.001, 0.045, |x| jolt.run(x));
    drive(&mut b, 1.6);
    let mut fall = Biquad::new(Pass::Band, jitter(1250.0, 0.2), 0.8);
    crackle(&mut b, rng, 0.1, 0.8, 190.0, 1.5, |x| fall.run(x));
    // The bigger lumps knock on steel, close and dull.
    for _ in 0..5 + rng.usize(..5) {
        let t = 0.14 + rng.f32().powf(1.3) * 0.7;
        knock(&mut b, rng, t, 0.24 * (1.1 - t), jitter(780.0, 0.3));
    }
    finish(b, 0.85)
}

/// Bubbles that close under the surface: short blips that rise.
fn bubbles(b: &mut [f32], rng: &mut Rng, start: f32, len: f32, count: usize, amp: f32) {
    for _ in 0..count {
        let f = 380.0 + rng.f32() * 900.0;
        thump(b, start + rng.f32() * len, f, f * (1.4 + rng.f32()), 0.012, amp * (0.4 + 0.6 * rng.f32()), 0.014);
    }
}

/// A bullet into water: a slap, a gulp, and a small column that falls back.
fn splash(rng: &mut Rng) -> Vec<f32> {
    let mut b = vec![0.0; idx(0.6)];
    let mut slap = Biquad::new(Pass::Band, jitter(1700.0, 0.2), 0.6);
    noise(&mut b, rng, 0.0, 2.4, 0.0004, 0.012, |x| slap.run(x));
    thump(&mut b, 0.004, jitter(260.0, 0.2), 620.0, 0.03, 0.8, 0.035);
    let mut spray = Biquad::new(Pass::Band, jitter(4300.0, 0.2), 0.6);
    noise(&mut b, rng, 0.015, 0.9, 0.035, 0.09, |x| spray.run(x));
    let mut heave = Biquad::new(Pass::Low, 600.0, 0.7);
    noise(&mut b, rng, 0.0, 2.0, 0.003, 0.05, |x| heave.run(x));
    bubbles(&mut b, rng, 0.14, 0.36, 7, 0.22);
    finish(b, 0.85)
}

fn wade(rng: &mut Rng) -> Vec<f32> {
    let mut b = vec![0.0; idx(0.45)];
    let mut push = Biquad::new(Pass::Band, jitter(850.0, 0.2), 0.6);
    noise(&mut b, rng, 0.0, 1.7, 0.05, 0.07, |x| push.run(x));
    let mut drip = Biquad::new(Pass::Band, jitter(3200.0, 0.2), 0.8);
    noise(&mut b, rng, 0.04, 0.45, 0.05, 0.06, |x| drip.run(x));
    bubbles(&mut b, rng, 0.05, 0.3, 5, 0.3);
    finish(b, 0.7)
}

/// A man falls in.
fn plunge(rng: &mut Rng) -> Vec<f32> {
    let mut b = vec![0.0; idx(1.4)];
    thump(&mut b, 0.0, 130.0, 52.0, 0.04, 1.1, 0.12);
    let mut slap = Biquad::new(Pass::Low, 2400.0, 0.7);
    noise(&mut b, rng, 0.0, 1.8, 0.002, 0.06, |x| slap.run(x));
    let mut spray = Biquad::new(Pass::Band, 3400.0, 0.5);
    noise(&mut b, rng, 0.05, 0.9, 0.09, 0.24, |x| spray.run(x));
    let mut heave = Biquad::new(Pass::Low, 420.0, 0.7);
    noise(&mut b, rng, 0.08, 1.8, 0.1, 0.22, |x| heave.run(x));
    bubbles(&mut b, rng, 0.2, 1.0, 18, 0.26);
    finish(b, 0.85)
}

/// A bent bullet that tumbles away: a torn whirr, no tone.
fn ricochet(rng: &mut Rng) -> Vec<f32> {
    let len = jitter(0.42, 0.2);
    let mut b = vec![0.0; idx(len)];
    let mut air = Biquad::default();
    let (from, spin, mut turn) = (jitter(2700.0, 0.2), jitter(85.0, 0.2), 0.0f32);
    for (j, x) in b.iter_mut().enumerate() {
        let u = j as f32 / SR / len;
        if j % 16 == 0 {
            air.set(Pass::Band, from * (1.0 - 0.62 * u), 3.2);
        }
        turn += TAU * spin * (1.0 - 0.5 * u) / SR;
        *x = air.run(rng.f32() * 2.0 - 1.0) * (0.55 + 0.45 * turn.sin()) * (1.0 - u).powi(2) * (u * 30.0).min(1.0);
    }
    finish(b, 0.7)
}

/// Ears after a blast right next to them: the world sinks under a dull rush. No ringing.
fn daze(rng: &mut Rng) -> Vec<f32> {
    let mut b = vec![0.0; idx(2.2)];
    thump(&mut b, 0.0, 60.0, 30.0, 0.1, 1.0, 0.3);
    let (mut rush, mut rush2) = (Biquad::new(Pass::Low, 340.0, 0.7), Biquad::new(Pass::Low, 340.0, 0.7));
    noise(&mut b, rng, 0.02, 7.0, 0.25, 0.5, |x| rush2.run(rush.run(x)));
    for t in [0.55, 0.72, 1.35, 1.52] {
        thump(&mut b, t, 62.0, 42.0, 0.03, 0.5, 0.07);
    }
    finish(b, 0.7)
}
