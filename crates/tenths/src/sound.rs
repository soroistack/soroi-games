//! All sound is made here, sample by sample: motor, tyres, wind, knocks and chimes. The game only turns the dials.

use std::sync::atomic::{AtomicU32, Ordering::Relaxed};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use bevy::audio::{AddAudioSource, ChannelCount, Decodable, SampleRate, Source};
use bevy::prelude::*;
use tenths_sim::Event;

use crate::car_view::ghost_run;
use crate::game::{Drive, Happened, Screen, Seen};
use crate::library::Library;

const RATE: u32 = 44_100;

pub struct SoundPlugin;

impl Plugin for SoundPlugin {
    fn build(&self, app: &mut App) {
        app.add_audio_source::<Synth>()
            .init_resource::<Dials>()
            .add_systems(Startup, start)
            .add_systems(Update, turn_dials);
    }
}

#[derive(Default)]
struct Dial(AtomicU32);

impl Dial {
    fn set(&self, v: f32) {
        self.0.store(v.to_bits(), Relaxed);
    }

    fn get(&self) -> f32 {
        f32::from_bits(self.0.load(Relaxed))
    }
}

#[derive(Default)]
struct Panel {
    volume: Dial,
    /// Motor turns per second.
    motor: Dial,
    load: Dial,
    skid: Dial,
    wind: Dial,
    boost: Dial,
    /// Chimes and knocks that wait to start.
    strikes: Mutex<Vec<Strike>>,
}

/// A short tone or thud.
#[derive(Clone, Copy)]
struct Strike {
    /// Hertz.
    pitch: f32,
    /// Seconds until it is almost gone.
    fade: f32,
    loud: f32,
    /// Seconds to wait before it starts.
    wait: f32,
    /// 0 is a clean chime, 1 is all noise.
    rough: f32,
}

#[derive(Resource, Default)]
struct Dials(Arc<Panel>);

#[derive(Asset, TypePath)]
struct Synth(Arc<Panel>);

fn start(mut commands: Commands, dials: Res<Dials>, mut synths: ResMut<Assets<Synth>>) {
    commands.spawn(AudioPlayer(synths.add(Synth(dials.0.clone()))));
}

fn chime(pitch: f32, wait: f32) -> Strike {
    Strike {
        pitch,
        fade: 0.5,
        loud: 0.16,
        wait,
        rough: 0.0,
    }
}

fn turn_dials(
    keys: Res<ButtonInput<KeyCode>>,
    time: Res<Time>,
    screen: Res<State<Screen>>,
    drive: Option<Res<Drive>>,
    library: Res<Library>,
    seen: Res<Seen>,
    dials: Res<Dials>,
    mut happened: MessageReader<Happened>,
    mut muted: Local<bool>,
    mut revs: Local<f32>,
) {
    let Some(drive) = drive else { return };
    if keys.just_pressed(KeyCode::KeyM) {
        *muted = !*muted;
    }
    let car = &drive.race.car;
    let p = &dials.0;
    // The auto driver in the menu is quieter.
    let volume = if *screen.get() == Screen::Menu {
        0.18
    } else {
        0.55
    };
    p.volume.set(if *muted { 0.0 } else { volume });

    // Five gears, each from about 60 percent of the revs to the top.
    let gears = [0.0, 17.0, 29.0, 42.0, 56.0, 100.0];
    let gear = (1..6).find(|&g| seen.speed < gears[g]).unwrap_or(5);
    let floor = if gear == 1 { 0.22 } else { 0.58 };
    let mut want =
        floor + (1.0 - floor) * (seen.speed - gears[gear - 1]) / (gears[gear] - gears[gear - 1]);
    if car.grounded() == 0 && seen.gas {
        want += 0.15;
    }
    *revs += (want - *revs) * (1.0 - (-14.0 * time.delta_secs()).exp());
    p.motor.set(28.0 + 105.0 * *revs);
    p.load.set(if seen.gas { 1.0 } else { 0.25 });
    let slide = if car.sliding {
        (car.slip().abs() as f32 * 2.2).min(1.0)
    } else {
        0.0
    };
    let brake = if seen.brake && seen.speed > 6.0 && car.grounded() > 2 {
        0.45
    } else {
        0.0
    };
    p.skid.set(slide.max(brake));
    p.wind.set((seen.speed / 80.0).powi(2).min(1.3));
    p.boost.set((car.boost as f32 * 3.0).min(1.0));

    let Ok(mut strikes) = p.strikes.lock() else {
        return;
    };
    if seen.hit > 1.5 {
        let loud = (seen.hit * 0.03).min(0.5);
        strikes.push(Strike {
            pitch: 70.0,
            fade: 0.18,
            loud,
            wait: 0.0,
            rough: 0.7,
        });
    }
    if *screen.get() == Screen::Menu {
        happened.clear();
        return;
    }
    for Happened(event) in happened.read() {
        match *event {
            Event::Checkpoint(i, at) => {
                let ahead = ghost_run(&drive, &library).is_none_or(|(g, _)| at <= g.splits[i]);
                strikes.push(chime(659.3, 0.0));
                strikes.push(chime(if ahead { 987.8 } else { 523.3 }, 0.09));
            }
            Event::Finish(_) => {
                for (i, pitch) in [523.3, 659.3, 784.0, 1046.5].into_iter().enumerate() {
                    strikes.push(Strike {
                        fade: 0.9,
                        ..chime(pitch, i as f32 * 0.09)
                    });
                }
            }
            Event::Missed => strikes.push(chime(220.0, 0.0)),
            Event::Splash => strikes.push(Strike {
                pitch: 90.0,
                fade: 0.8,
                loud: 0.5,
                wait: 0.0,
                rough: 1.0,
            }),
            Event::Start | Event::Respawn => strikes.push(Strike {
                fade: 0.15,
                ..chime(784.0, 0.0)
            }),
        }
    }
}

struct Voice {
    strike: Strike,
    age: f32,
    phase: f32,
}

struct Player {
    panel: Arc<Panel>,
    voices: Vec<Voice>,
    count: u32,
    noise: u32,
    phase: f32,
    /// Smoothed dials: volume, motor, load, skid, wind, boost.
    now: [f32; 6],
    low: [f32; 6],
}

impl Decodable for Synth {
    type Decoder = Player;

    fn decoder(&self) -> Player {
        Player {
            panel: self.0.clone(),
            voices: Vec::new(),
            count: 0,
            noise: 0x2545_f491,
            phase: 0.0,
            now: [0.0, 40.0, 0.0, 0.0, 0.0, 0.0],
            low: [0.0; 6],
        }
    }
}

impl Player {
    fn hiss(&mut self) -> f32 {
        self.noise ^= self.noise << 13;
        self.noise ^= self.noise >> 17;
        self.noise ^= self.noise << 5;
        self.noise as f32 / u32::MAX as f32 * 2.0 - 1.0
    }

    /// Keeps what is under the cutoff, in the given memory slot.
    fn soften(&mut self, slot: usize, v: f32, cutoff: f32) -> f32 {
        let k = 1.0 - (-std::f32::consts::TAU * cutoff / RATE as f32).exp();
        self.low[slot] += (v - self.low[slot]) * k;
        self.low[slot]
    }
}

impl Iterator for Player {
    type Item = f32;

    fn next(&mut self) -> Option<f32> {
        const STEP: f32 = 1.0 / RATE as f32;
        if self.count % 128 == 0
            && let Ok(mut new) = self.panel.strikes.try_lock()
        {
            self.voices.extend(new.drain(..).map(|strike| Voice {
                strike,
                age: -strike.wait,
                phase: 0.0,
            }));
        }
        self.count = self.count.wrapping_add(1);
        let p = &self.panel;
        let want = [
            p.volume.get(),
            p.motor.get(),
            p.load.get(),
            p.skid.get(),
            p.wind.get(),
            p.boost.get(),
        ];
        for (now, want) in self.now.iter_mut().zip(want) {
            *now += (want - *now) * 0.0009;
        }
        let [volume, motor, load, skid, wind, boost] = self.now;

        // Motor: a few harmonics with an uneven firing order, rounder off the gas.
        self.phase = (self.phase + motor * STEP) % 2.0;
        let a = self.phase * std::f32::consts::TAU;
        let raw = a.sin() * 0.9
            + (a * 0.5).sin() * 0.55
            + (a * 1.5 + 0.7).sin() * 0.4
            + (a * 2.0 + 0.3).sin() * 0.45
            + (a * 3.0).sin() * 0.25 * load
            + (a * 4.0 + 1.1).sin() * 0.16 * load;
        let grit = self.hiss() * 0.12 * load;
        let growl = ((raw + grit) * (0.9 + load * 0.8)).tanh();
        let motor_out =
            self.soften(0, growl, 500.0 + motor * 9.0 * (0.4 + load)) * (0.15 + 0.11 * load);

        let hiss = self.hiss();
        let air = self.soften(1, hiss, 300.0 + 900.0 * wind);
        let wind_out = air * wind * 0.32;
        // Tyres: noise squeezed around one pitch, wobbling a little.
        let hiss = self.hiss();
        let high = self.soften(2, hiss, 1500.0);
        let bottom = self.soften(3, high, 700.0);
        let skid_out = (high - bottom) * skid * 0.75;
        let hiss = self.hiss();
        let rush = self.soften(4, hiss, 2600.0);
        let boost_out = rush * boost * 0.22;

        let mut out = motor_out + wind_out + skid_out + boost_out;
        let noise = self.hiss();
        let thud = self.soften(5, noise, 900.0);
        for voice in &mut self.voices {
            voice.age += STEP;
            if voice.age < 0.0 {
                continue;
            }
            let s = voice.strike;
            voice.phase = (voice.phase + s.pitch * STEP) % 1.0;
            let t = voice.age / s.fade;
            let shape = (voice.age * 300.0).min(1.0) * (-5.0 * t).exp();
            let tone = (voice.phase * std::f32::consts::TAU).sin()
                + 0.2 * (voice.phase * 2.0 * std::f32::consts::TAU).sin();
            out += (tone * (1.0 - s.rough) + thud * 2.5 * s.rough) * shape * s.loud;
        }
        self.voices.retain(|v| v.age < v.strike.fade * 1.4);
        Some((out * volume).tanh())
    }
}

impl Source for Player {
    fn current_span_len(&self) -> Option<usize> {
        None
    }

    fn channels(&self) -> ChannelCount {
        ChannelCount::new(1).unwrap()
    }

    fn sample_rate(&self) -> SampleRate {
        SampleRate::new(RATE).unwrap()
    }

    fn total_duration(&self) -> Option<Duration> {
        None
    }
}
