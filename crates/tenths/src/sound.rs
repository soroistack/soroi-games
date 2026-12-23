//! Listens to the game and turns the dials of the synth.

use std::sync::Arc;
use std::time::Duration;

use bevy::audio::{AddAudioSource, ChannelCount, Decodable, SampleRate, Source};
use bevy::prelude::*;
use tenths_sim::Event;
use tenths_sim::track::Track;

use crate::car_view::ghost_run;
use crate::game::{Drive, Happened, Screen, Seat, Seen, TrackChanged};
use crate::library::Library;
use crate::motor::Motor;
use crate::shot::Shot;
use crate::synth::{Kind, Panel, Player, RATE, Strike};
use crate::party::Party;
use crate::world::{Now, SEATS};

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

/// What a car went through last, so each hit and each landing sounds once.
#[derive(Default)]
struct Felt {
    flown: f32,
    /// How fast it came down, in metres per second.
    fall: f32,
    hit: f32,
    scrape: f32,
    shifts: u32,
}

/// One set for each car.
#[derive(Resource, Default)]
struct Dials([Arc<Panel>; SEATS]);

#[derive(Asset, TypePath)]
struct Synth(Arc<Panel>);

fn start(mut commands: Commands, dials: Res<Dials>, mut synths: ResMut<Assets<Synth>>) {
    for panel in &dials.0 {
        commands.spawn(AudioPlayer(synths.add(Synth(panel.clone()))));
    }
}

fn turn_dials(
    time: Res<Time>,
    keys: Res<ButtonInput<KeyCode>>,
    screen: Res<State<Screen>>,
    drive: Option<Res<Drive>>,
    library: Res<Library>,
    party: Res<Party>,
    seats: Query<(&Seat, &Seen, &Motor)>,
    now: Res<Now>,
    dials: Res<Dials>,
    mut happened: MessageReader<Happened>,
    mut changed: MessageReader<TrackChanged>,
    mut muted: Local<bool>,
    mut felt: Local<[Felt; SEATS]>,
    mut was: Local<Screen>,
    mut last_count: Local<u32>,
) {
    let Some(drive) = drive else { return };
    if keys.just_pressed(KeyCode::KeyM) {
        *muted = !*muted;
    }
    let menu = matches!(screen.get(), Screen::Menu | Screen::Lobby);
    let cars = seats.iter().len();
    // The auto driver in the menu is quieter, and four cars together are about as loud as one.
    let volume = match cars {
        _ if *muted => 0.0,
        _ if menu => 0.30,
        1 => 0.72,
        n => 0.90 / (n as f32).sqrt(),
    };
    for (no, panel) in dials.0.iter().enumerate() {
        panel.volume.set(if no < cars { volume } else { 0.0 });
    }
    let track = library.entries[drive.index].as_ref().map(|e| &*e.track);
    for (seat, seen, motor) in &seats {
        turn_car(&dials.0[seat.no], seat, seen, motor, track, now.wet, time.delta_secs(), &mut felt[seat.no]);
    }

    let strike = |no: usize, kind: Kind, loud: f32, wait: f32, pan: f32| {
        if let Ok(mut strikes) = dials.0[no].strikes.lock() {
            strikes.push(Strike { kind, loud, wait, pan });
        }
    };
    if changed.read().last().is_some() || *was != *screen.get() {
        *was = *screen.get();
        // Loud enough under the quieter menu.
        strike(0, Kind::Tick, if menu { 0.7 } else { 0.25 }, 0.0, 0.0);
    }
    if menu {
        happened.clear();
        return;
    }
    let together = *screen.get() == Screen::Party;
    if let Some(count) = party.counting().or(drive.counting())
        && count != *last_count
    {
        *last_count = count;
        strike(0, Kind::Bell(392.0), 0.55, 0.0, 0.0);
    }
    for Happened(no, event) in happened.read() {
        let no = *no;
        match *event {
            Event::Checkpoint(..) if together => strike(no, Kind::Bell(659.3), 0.22, 0.0, no as f32 * 0.4 - 0.6),
            Event::Start => {
                *last_count = 0;
                if no == 0 {
                    strike(0, Kind::Bell(784.0), 0.6, 0.0, 0.0);
                }
            }
            Event::Checkpoint(i, at) => {
                let ahead = ghost_run(&drive, &library).is_none_or(|(g, _)| at <= g.splits[i]);
                strike(no, Kind::Whoosh, 0.5, 0.0, 0.0);
                strike(no, Kind::Bell(659.3), 0.32, 0.0, -0.3);
                strike(no, Kind::Bell(if ahead { 987.8 } else { 523.3 }), 0.32, 0.10, 0.3);
            }
            Event::Finish(_) => {
                strike(no, Kind::Whoosh, 0.7, 0.0, 0.0);
                for (i, pitch) in [523.3, 659.3, 784.0, 1046.5, 1318.5].into_iter().enumerate() {
                    strike(no, Kind::Bell(pitch), 0.34, i as f32 * 0.085, i as f32 * 0.3 - 0.6);
                }
                for pitch in [261.6, 392.0] {
                    strike(no, Kind::Bell(pitch), 0.42, 0.42, 0.0);
                }
            }
            Event::Missed => {
                strike(no, Kind::Bell(233.1), 0.45, 0.0, 0.0);
                strike(no, Kind::Bell(185.0), 0.45, 0.16, 0.0);
            }
            Event::Splash => strike(no, Kind::Splash, 0.9, 0.0, 0.0),
            Event::Respawn => strike(no, Kind::Whoosh, 0.6, 0.0, 0.0),
        }
    }
}

fn turn_car(p: &Panel, seat: &Seat, seen: &Seen, motor: &Motor, track: Option<&Track>, wet: f32, dt: f32, felt: &mut Felt) {
    let car = &seat.race.car;
    p.car.set(seat.car as f32);
    p.rpm.set(motor.rpm);
    p.gas.set(motor.gas);
    p.cut.set(if motor.cut { 1.0 } else { 0.0 });
    p.shifts.set(motor.shifts as f32);
    p.speed.set(seen.speed);
    // Tyres that only corner hard whisper, so you hear a slide before it comes.
    let hard = (car.steer.abs() as f32 - 0.5).max(0.0) * (seen.speed / 45.0).min(1.0) * 0.36;
    p.slide.set((car.drift as f32 * (0.35 + car.slip().abs() as f32 * 1.6).min(1.0)).max(hard));
    p.brake.set(if seen.brake && seen.speed > 4.0 { 1.0 } else { 0.0 });
    p.boost.set((car.boost as f32 * 3.0).min(1.0).max(car.shove as f32 * 0.55));
    p.road.set(car.grounded() as f32 / 4.0);
    p.soft.set(car.soft() as f32);
    let rub = (seen.hit * 0.45).min(1.0);
    felt.scrape = if rub > felt.scrape { rub } else { felt.scrape * (-dt / 0.07).exp() };
    p.scrape.set(felt.scrape);
    p.wet.set(wet);

    if let Some(track) = track {
        let nodes = &track.nodes;
        let near = nodes.iter().min_by(|a, b| a.pos.distance_squared(car.pos).total_cmp(&b.pos.distance_squared(car.pos)));
        // The kerb is the outer 0.62 metres and the wheels stand 0.82 to the side.
        let on = near.is_some_and(|n| (car.pos - n.pos).dot(n.right()).abs() + 0.82 > n.half - 0.62);
        p.kerb.set(if on && car.soft() == 0.0 { 1.0 } else { 0.0 });
    }

    let Ok(mut strikes) = p.strikes.lock() else { return };
    let mut strike = |kind: Kind, loud: f32, wait: f32, pan: f32| strikes.push(Strike { kind, loud, wait, pan });
    // Rubbing along a wall is one hit and then a scrape, not a hit in every frame.
    felt.hit -= dt * 14.0;
    if seen.hit > felt.hit.max(1.2) {
        let side = (seen.rot.inverse() * (seen.hit_at - seen.pos)).x.clamp(-1.0, 1.0);
        let hard = ((seen.hit - 1.2) / 15.0).clamp(0.0, 1.0).powf(0.7);
        strike(Kind::Crash(hard), 0.16 + 0.74 * hard, 0.0, side);
        felt.hit = seen.hit + 2.0;
    }
    if felt.shifts != motor.shifts {
        felt.shifts = motor.shifts;
        strike(Kind::Gear, 0.30, 0.02, 0.0);
    }
    if car.grounded() == 0 {
        felt.flown = car.air_time as f32;
        felt.fall = -seen.vel.dot(seen.rot * Vec3::Y);
    } else if felt.flown > 0.0 {
        if felt.flown > 0.12 && felt.fall > 1.0 {
            let hard = ((felt.fall - 1.0) / 13.0).clamp(0.0, 1.0).powf(0.7);
            strike(Kind::Landing { hard, quick: (seen.speed / 40.0).min(1.0) }, 0.22 + 0.72 * hard, 0.0, 0.0);
        }
        felt.flown = 0.0;
    }
}

/// Makes the sound of each frame of a film and writes it as a wav at the end.
fn record(
    shot: Res<Shot>,
    dials: Res<Dials>,
    mut players: Local<Vec<Player>>,
    mut heard: Local<Vec<u8>>,
    mut frame: Local<u32>,
) {
    let Some(path) = &shot.sound else { return };
    if players.is_empty() {
        players.extend(dials.0.iter().map(|p| Player::new(p.clone())));
    }
    for _ in 0..RATE as usize / 60 * 2 {
        let v: f32 = players.iter_mut().filter_map(|p| p.next()).sum();
        heard.extend(((v * 32000.0) as i16).to_le_bytes());
    }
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