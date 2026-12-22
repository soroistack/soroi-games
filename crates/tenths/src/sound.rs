//! Listens to the game and turns the dials of the synth.

use std::sync::Arc;
use std::time::Duration;

use bevy::audio::{AddAudioSource, ChannelCount, Decodable, SampleRate, Source};
use bevy::prelude::*;
use tenths_sim::Event;

use crate::car_view::ghost_run;
use crate::game::{Drive, Happened, Screen, Seen, TrackChanged};
use crate::library::Library;
use crate::motor::Motor;
use crate::shot::Shot;
use crate::synth::{Kind, Panel, Player, RATE, Strike};
use crate::world::Now;

/// Plays the sound, or writes it to a file when there is a `Shot`.
pub struct SoundPlugin;

impl Plugin for SoundPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Dials>().add_systems(Update, turn_dials);
        if app.world().contains_resource::<Shot>() {
            app.add_systems(PostUpdate, record);
        } else {
            app.add_audio_source::<Synth>().add_systems(Startup, start);
        }
    }
}

#[derive(Resource, Default)]
struct Dials(Arc<Panel>);

#[derive(Asset, TypePath)]
struct Synth(Arc<Panel>);

fn start(mut commands: Commands, dials: Res<Dials>, mut synths: ResMut<Assets<Synth>>) {
    commands.spawn(AudioPlayer(synths.add(Synth(dials.0.clone()))));
}

fn turn_dials(
    keys: Res<ButtonInput<KeyCode>>,
    screen: Res<State<Screen>>,
    drive: Option<Res<Drive>>,
    library: Res<Library>,
    seen: Res<Seen>,
    motor: Res<Motor>,
    now: Res<Now>,
    dials: Res<Dials>,
    mut happened: MessageReader<Happened>,
    mut changed: MessageReader<TrackChanged>,
    mut muted: Local<bool>,
    mut flown: Local<f32>,
    mut was: Local<Screen>,
) {
    let Some(drive) = drive else { return };
    if keys.just_pressed(KeyCode::KeyM) {
        *muted = !*muted;
    }
    let car = &drive.race.car;
    let p = &dials.0;
    let menu = *screen.get() == Screen::Menu;
    // The auto driver in the menu is quieter.
    p.volume.set(if *muted { 0.0 } else if menu { 0.30 } else { 0.95 });
    p.rpm.set(motor.rpm);
    p.gas.set(motor.gas);
    p.shifts.set(motor.shifts as f32);
    p.speed.set(seen.speed);
    p.slide.set(car.drift as f32 * (0.45 + car.slip().abs() as f32 * 1.2).min(1.0));
    p.brake.set(if seen.brake && seen.speed > 4.0 { 1.0 } else { 0.0 });
    p.boost.set((car.boost as f32 * 3.0).min(1.0));
    p.road.set(car.grounded() as f32 / 4.0);
    p.scrape.set((seen.hit * 0.45).min(1.0));
    p.wet.set(now.wet);

    if let Some(entry) = &library.entries[drive.index] {
        let nodes = &entry.track.nodes;
        let near = nodes.iter().min_by(|a, b| a.pos.distance_squared(car.pos).total_cmp(&b.pos.distance_squared(car.pos)));
        // The kerb is the outer 0.62 metres and the wheels stand 0.82 to the side.
        let on = near.is_some_and(|n| (car.pos - n.pos).dot(n.right()).abs() + 0.82 > n.half - 0.62);
        p.kerb.set(if on { 1.0 } else { 0.0 });
    }

    let Ok(mut strikes) = p.strikes.lock() else { return };
    let mut strike = |kind: Kind, loud: f32, wait: f32, pan: f32| strikes.push(Strike { kind, loud, wait, pan });
    if seen.hit > 1.5 {
        let side = (seen.rot.inverse() * (seen.hit_at - seen.pos)).x.clamp(-1.0, 1.0);
        strike(Kind::Knock, (0.10 + seen.hit * 0.045).min(0.75), 0.0, side);
    }
    if car.grounded() == 0 {
        *flown = car.air_time as f32;
    } else if *flown > 0.0 {
        if *flown > 0.22 {
            strike(Kind::Landing, (*flown * 0.85).min(0.9), 0.0, 0.0);
        }
        *flown = 0.0;
    }
    if changed.read().last().is_some() || *was != *screen.get() {
        *was = *screen.get();
        // Loud enough under the quieter menu.
        strike(Kind::Tick, if menu { 0.7 } else { 0.25 }, 0.0, 0.0);
    }
    if menu {
        happened.clear();
        return;
    }
    for Happened(event) in happened.read() {
        match *event {
            Event::Checkpoint(i, at) => {
                let ahead = ghost_run(&drive, &library).is_none_or(|(g, _)| at <= g.splits[i]);
                strike(Kind::Whoosh, 0.5, 0.0, 0.0);
                strike(Kind::Bell(659.3), 0.32, 0.0, -0.3);
                strike(Kind::Bell(if ahead { 987.8 } else { 523.3 }), 0.32, 0.10, 0.3);
            }
            Event::Finish(_) => {
                strike(Kind::Whoosh, 0.7, 0.0, 0.0);
                for (i, pitch) in [523.3, 659.3, 784.0, 1046.5, 1318.5].into_iter().enumerate() {
                    strike(Kind::Bell(pitch), 0.34, i as f32 * 0.085, i as f32 * 0.3 - 0.6);
                }
                for pitch in [261.6, 392.0] {
                    strike(Kind::Bell(pitch), 0.42, 0.42, 0.0);
                }
            }
            Event::Missed => {
                strike(Kind::Bell(233.1), 0.45, 0.0, 0.0);
                strike(Kind::Bell(185.0), 0.45, 0.16, 0.0);
            }
            Event::Splash => strike(Kind::Splash, 0.9, 0.0, 0.0),
            Event::Start => strike(Kind::Bell(784.0), 0.30, 0.0, 0.0),
            Event::Respawn => strike(Kind::Whoosh, 0.6, 0.0, 0.0),
        }
    }
}

/// Makes the sound of each frame of a film and writes it as a wav at the end.
fn record(
    shot: Res<Shot>,
    dials: Res<Dials>,
    mut player: Local<Option<Player>>,
    mut heard: Local<Vec<u8>>,
    mut frame: Local<u32>,
) {
    let Some(path) = &shot.sound else { return };
    let player = player.get_or_insert_with(|| Player::new(dials.0.clone()));
    let samples = RATE as usize / 60 * 2;
    heard.extend(player.take(samples).flat_map(|v| ((v * 32000.0) as i16).to_le_bytes()));
    *frame += 1;
    if *frame == shot.end() {
        let size = heard.len() as u32;
        let mut wav = Vec::new();
        wav.extend(b"RIFF");
        wav.extend((36 + size).to_le_bytes());
        wav.extend(b"WAVEfmt ");
        wav.extend(16u32.to_le_bytes());
        wav.extend([1u16, 2].map(u16::to_le_bytes).concat());
        wav.extend([RATE, RATE * 4].map(u32::to_le_bytes).concat());
        wav.extend([4u16, 16].map(u16::to_le_bytes).concat());
        wav.extend(b"data");
        wav.extend(size.to_le_bytes());
        wav.extend(&*heard);
        std::fs::write(path, wav).expect("can write the sound");
    }
}

impl Decodable for Synth {
    type Decoder = Player;

    fn decoder(&self) -> Player {
        Player::new(self.0.clone())
    }
}

impl Source for Player {
    fn current_span_len(&self) -> Option<usize> {
        None
    }

    fn channels(&self) -> ChannelCount {
        ChannelCount::new(2).unwrap()
    }

    fn sample_rate(&self) -> SampleRate {
        SampleRate::new(RATE).unwrap()
    }

    fn total_duration(&self) -> Option<Duration> {
        None
    }
}
