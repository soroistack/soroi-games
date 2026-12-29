//! The sounds that give the enemies with a trade away, made in code.

use super::*;
use crate::cue::{Cue, CueKind};

const REACH: f32 = 1900.0;
/// Seconds until the same sound may play again.
const GAP: f32 = 0.07;

/// By `CueKind as usize`.
#[derive(Resource)]
pub(super) struct Cues(Vec<AudioSource>);

pub(super) fn start(mut commands: Commands) {
    let mut rng = Rng::with_seed(71);
    let sounds = CueKind::ALL.iter().map(|&k| AudioSource { bytes: wav(&finish(make(k, &mut rng), 0.7)).into() }).collect();
    commands.insert_resource(Cues(sounds));
}

#[allow(clippy::too_many_arguments)]
pub(super) fn play(mut commands: Commands, mut cues: MessageReader<Cue>, bank: Res<Cues>, sim: Res<Sim>, camera: Single<&Transform, With<MainCamera>>, time: Res<Time>, mut heard: ResMut<Assets<Heard>>, mut last: Local<Vec<(CueKind, f32)>>) {
    let (ear, now) = (camera.translation.truncate(), time.elapsed_secs());
    last.retain(|l| now - l.1 < GAP);
    for c in cues.read() {
        let off = c.pos - ear;
        let near = (1.0 - off.length() / REACH).max(0.0);
        let volume = c.volume * near * near;
        if volume < 0.01 || last.iter().any(|l| l.0 == c.kind) {
            continue;
        }
        last.push((c.kind, now));
        let map = &sim.0.map;
        let muffled = !map.line_of_sight(ear, c.pos);
        let space = Space { delay: off.length() / 9000.0, cutoff: (14000.0 * near + 900.0) * if muffled { 0.55 } else { 1.0 }, room: if indoors(map, c.pos) { 0.5 } else { 0.0 }, hills: 0.25 * (1.0 - near), ..Space::CLEAR };
        let settings = PlaybackSettings::DESPAWN.with_volume(Volume::Linear(volume)).with_speed(0.96 + 0.08 * fastrand::f32()).with_spatial(true).with_spatial_scale(SpatialScale::new(0.25));
        commands.spawn((AudioPlayer(heard.add(Heard { source: bank.0[c.kind as usize].clone(), space })), settings, Transform::from_xyz(-2.0 * (off.x / 900.0).clamp(-1.0, 1.0), 0.0, 0.0), Voice(volume, now + FAINT_AFTER)));
    }
}

/// A tone with soft ends. `wave` turns the phase into a sample.
fn tone(b: &mut [f32], start: f32, len: f32, amp: f32, pitch: impl Fn(f32) -> f32, wave: impl Fn(f32) -> f32) {
    let n = idx(len);
    let mut phase = 0.0f32;
    for (j, out) in b.iter_mut().skip(idx(start)).take(n).enumerate() {
        let t = j as f32 / SR;
        phase = (phase + TAU * pitch(t) / SR) % TAU;
        let ends = (t / 0.006).min(1.0) * ((len - t) / 0.02).clamp(0.0, 1.0);
        *out += wave(phase) * amp * ends;
    }
}

fn make(kind: CueKind, rng: &mut Rng) -> Vec<f32> {
    let room = |seconds: f32| vec![0.0; idx(seconds)];
    match kind {
        CueKind::Whistle => {
            let mut b = room(1.05);
            for (start, len) in [(0.0, 0.62), (0.72, 0.26)] {
                pea_whistle(&mut b, rng, start, len, 0.6);
            }
            b
        }
        CueKind::Glint => {
            let mut b = room(1.3);
            click(&mut b, rng, 0.0, 0.7, 1500.0);
            slide(&mut b, rng, 0.05, 0.09, 0.5, 1500.0, 2600.0);
            metal(&mut b, rng, 0.15, 0.9, 940.0, 0.05);
            b
        }
        CueKind::Bandage => {
            let mut b = room(0.55);
            let mut cloth = Biquad::new(Pass::Band, 2100.0, 0.8);
            crackle(&mut b, rng, 0.0, 0.42, 900.0, 1.6, |x| cloth.run(x));
            let mut air = Biquad::new(Pass::High, 1700.0, 0.7);
            noise(&mut b, rng, 0.0, 0.25, 0.2, 0.09, |x| air.run(x));
            b
        }
        CueKind::Dig => {
            let mut b = room(0.6);
            let mut soil = Biquad::new(Pass::Band, 900.0, 0.8);
            noise(&mut b, rng, 0.0, 1.0, 0.012, 0.06, |x| soil.run(x));
            metal(&mut b, rng, 0.004, 0.25, 1250.0, 0.04);
            let mut fall = Biquad::new(Pass::Low, 1500.0, 0.8);
            crackle(&mut b, rng, 0.24, 0.24, 240.0, 1.4, |x| fall.run(x));
            b
        }
        CueKind::Legs => {
            let mut b = room(0.5);
            metal(&mut b, rng, 0.0, 0.8, 1450.0, 0.04);
            metal(&mut b, rng, 0.1, 0.7, 1210.0, 0.05);
            knock(&mut b, rng, 0.24, 1.0, 170.0);
            metal(&mut b, rng, 0.245, 0.4, 700.0, 0.08);
            b
        }
        CueKind::Belt => {
            let mut b = room(0.24);
            for k in 0..6 {
                let (late, loud, high) = (rng.f32(), rng.f32(), rng.f32());
                metal(&mut b, rng, 0.012 + 0.027 * k as f32 + 0.008 * late, 0.3 + 0.3 * loud, 2500.0 + 900.0 * high, 0.016);
            }
            b
        }
        CueKind::Huh => {
            let mut b = room(0.5);
            // A closed mouth: low, and it rises like a question.
            tone(&mut b, 0.02, 0.4, 0.7, |t| 104.0 + 95.0 * (t / 0.4).powi(2), |p| p.sin() + 0.6 * (2.0 * p).sin() + 0.35 * (3.0 * p).sin() + 0.12 * (5.0 * p).sin());
            let mut air = Biquad::new(Pass::Band, 900.0, 1.0);
            noise(&mut b, rng, 0.0, 0.18, 0.02, 0.12, |x| air.run(x));
            b
        }
        CueKind::Shout => {
            let mut b = room(0.75);
            for (start, len, pitch) in [(0.0, 0.2, 235.0), (0.25, 0.42, 290.0)] {
                let mut mouth = Biquad::new(Pass::Band, 950.0, 0.9);
                let mut voice = vec![0.0; b.len()];
                tone(&mut voice, start, len, 0.9, |t| pitch * (1.0 + 0.12 * (t * 14.0).min(1.0) - 0.35 * (t / len).powi(3)), |p| p.sin() + 0.8 * (2.0 * p).sin() + 0.7 * (3.0 * p).sin() + 0.5 * (4.0 * p).sin() + 0.3 * (6.0 * p).sin());
                for (out, x) in b.iter_mut().zip(voice) {
                    *out += 0.35 * x + 1.2 * mouth.run(x);
                }
            }
            b
        }
        CueKind::Grab => {
            let mut b = room(0.9);
            let mut cloth = Biquad::new(Pass::Band, 1300.0, 0.8);
            noise(&mut b, rng, 0.0, 0.7, 0.02, 0.12, |x| cloth.run(x));
            tone(&mut b, 0.07, 0.2, 0.25, |t| 150.0 - 180.0 * t, |p| p.sin() + 0.3 * (2.0 * p).sin());
            thump(&mut b, 0.42, 110.0, 55.0, 0.05, 0.8, 0.12);
            let mut fall = Biquad::new(Pass::Low, 900.0, 0.8);
            noise(&mut b, rng, 0.42, 0.4, 0.01, 0.12, |x| fall.run(x));
            b
        }
        CueKind::Snip => {
            let mut b = room(0.4);
            click(&mut b, rng, 0.0, 0.5, 1700.0);
            metal(&mut b, rng, 0.07, 0.9, 2300.0, 0.05);
            metal(&mut b, rng, 0.09, 0.3, 610.0, 0.16);
            b
        }
        CueKind::PowerOff | CueKind::PowerOn => {
            let off = kind == CueKind::PowerOff;
            let mut b = room(1.5);
            knock(&mut b, rng, 0.0, 1.0, 130.0);
            metal(&mut b, rng, 0.005, 0.5, 520.0, 0.12);
            let hum = move |t: f32| if off { 100.0 * (1.0 - t / 1.8) } else { 100.0 * (t / 0.6).clamp(0.2, 1.0) };
            tone(&mut b, 0.05, 1.35, 0.32, hum, |p| p.sin() + 0.5 * (2.0 * p).sin() + 0.3 * (6.0 * p).sin());
            b
        }
        CueKind::Book => {
            let mut b = room(0.7);
            let mut paper = Biquad::new(Pass::Band, 3200.0, 0.7);
            for start in [0.0, 0.16, 0.29] {
                noise(&mut b, rng, start, 0.35, 0.03, 0.05, |x| paper.run(x));
            }
            thump(&mut b, 0.47, 210.0, 90.0, 0.03, 0.7, 0.06);
            b
        }
    }
}
