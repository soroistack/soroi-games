//! Listens to the game and turns the dials of the synth.

use std::sync::Arc;
use crate::threads::JoinHandle;
use std::time::Duration;

use bevy::audio::{AddAudioSource, ChannelCount, Decodable, SampleRate, Source};
use bevy::prelude::*;
use tenths_sim::Event;
use tenths_sim::car::{Car, Struck, WHEELS};
use tenths_sim::track::{Surface, Track};

use crate::around::{Around, Heard};
use crate::flight::{Flight, hears};
use crate::hud::measure;
use crate::game::{Drive, Happened, Screen, Seat, Seen, TrackChanged};
use crate::library::Library;
use crate::motor::{Motor, gears};
use crate::replay::Reel;
use crate::settings::Settings;
use crate::shot::Shot;
use crate::synth::air::{Pass, Post};
use crate::synth::{Kind, On, Panel, Player, RATE, Strike};
use crate::party::Party;
use crate::weather::Air;
use crate::winner::{Show, WIN};
use crate::world::{Heads, Now, SEATS, Stands};

/// Plays the sound, or writes it to a file when there is a `Shot`.
pub struct SoundPlugin;

impl Plugin for SoundPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Dials>().init_resource::<Mute>().add_systems(Update, turn_dials);
        if app.world().contains_resource::<Shot>() {
            app.add_systems(PostUpdate, record);
        } else {
            app.add_audio_source::<Synth>().add_systems(Startup, start);
        }
    }
}

/// Something out there that everybody hears.
#[derive(Message)]
pub struct Loud(pub Strike);

/// What a car went through last, so each hit and each landing sounds once.
#[derive(Default)]
struct Felt {
    /// Whether it was in water.
    deep: bool,
    /// Whether it was on a boost pad.
    pressed: bool,
    flown: f32,
    /// How fast it came down, in metres per second.
    fall: f32,
    hit: f32,
    scrape: f32,
    shifts: u32,
    downs: u32,
    /// How much the people have to shout about.
    cheer: f32,
    heard: Heard,
    /// How far behind each other car was, in metres.
    behind: [f32; SEATS],
}

/// One set for each car.
#[derive(Resource, Default)]
pub(crate) struct Dials(pub(crate) [Arc<Panel>; SEATS]);

/// What the M key takes away.
#[derive(Resource, Default, Clone, Copy, PartialEq)]
pub(crate) enum Mute {
    #[default]
    Nothing,
    Music,
    All,
}

/// What is around the next track, still being worked out.
struct Hearing(Arc<Track>, JoinHandle<Around>);

#[derive(Asset, TypePath)]
struct Synth(Arc<Panel>);

fn start(mut commands: Commands, dials: Res<Dials>, mut synths: ResMut<Assets<Synth>>) {
    for panel in &dials.0 {
        commands.spawn(AudioPlayer(synths.add(Synth(panel.clone()))));
    }
}

fn turn_dials(
    (time, pace, settings): (Res<Time>, Res<Time<Virtual>>, Res<Settings>),
    reel: Option<Res<Reel>>,
    keys: Res<ButtonInput<KeyCode>>,
    screen: Res<State<Screen>>,
    drive: Option<Res<Drive>>,
    library: Res<Library>,
    (party, show): (Res<Party>, Option<Res<Show>>),
    seats: Query<(&Seat, &Seen, &Motor)>,
    (now, stands, flight, air, heads): (Res<Now>, Res<Stands>, Res<Flight>, Res<Air>, Option<Res<Heads>>),
    dials: Res<Dials>,
    (mut happened, mut loud): (MessageReader<Happened>, MessageReader<Loud>),
    mut changed: MessageReader<TrackChanged>,
    (mut mute, mut last_count): (ResMut<Mute>, Local<u32>),
    (mut around, mut hearing, shot): (Local<Option<(Arc<Track>, Around)>>, Local<Option<Hearing>>, Option<Res<Shot>>),
    mut felt: Local<[Felt; SEATS]>,
    mut was: Local<Screen>,
) {
    let Some(drive) = drive else { return };
    if keys.just_pressed(KeyCode::KeyM) {
        *mute = match *mute {
            Mute::Nothing => Mute::Music,
            Mute::Music => Mute::All,
            Mute::All => Mute::Nothing,
        };
    }
    let menu = matches!(screen.get(), Screen::Menu | Screen::Lobby | Screen::Garage | Screen::Challenge | Screen::School);
    // A room of its own, away from the track.
    let apart = *screen.get() == Screen::Garage;
    let mut pitch = 1.0;
    let cars = seats.iter().len();
    // The auto driver in the menu is quieter, and four cars together are about as loud as one.
    let volume = match cars {
        _ if *mute == Mute::All || pace.is_paused() => 0.0,
        _ if menu => 0.30,
        1 => 0.72,
        n => 0.72 / (n as f32).sqrt(),
    } * settings.loud();
    for (no, panel) in dials.0.iter().enumerate() {
        panel.volume.set(if no < cars { volume } else { 0.0 });
        panel.others.set(cars.saturating_sub(1) as f32);
    }
    // From high above the track you hear no motor, so nothing starts over when you look at another one.
    dials.0[0].away.set(if apart || screen.get().flies() && !hears(&flight) { 1.0 } else { 0.0 });
    let entry = library.entries[drive.index].as_ref();
    // It takes up to half a second, so the picture does not wait for it.
    let heads_new = heads.as_ref().is_some_and(|h| h.is_changed());
    if let Some(entry) = entry
        && (heads_new
            || (*around).as_ref().is_none_or(|(of, _)| !Arc::ptr_eq(of, &entry.track))
                && hearing.as_ref().is_none_or(|h| !Arc::ptr_eq(&h.0, &entry.track)))
    {
        let track = entry.track.clone();
        let lamps = heads.as_ref().map_or(vec![], |h| h.0.to_vec());
        *hearing = Some(Hearing(track.clone(), crate::threads::spawn(move || Around::new(&track, &lamps))));
    }
    if let Some(Hearing(track, work)) = hearing.take_if(|h| h.1.is_finished() || shot.as_ref().is_some_and(|s| s.waits())) {
        *around = Some((track, work.join().expect("the surroundings can be heard")));
    }
    let around = (*around).as_ref().filter(|(of, _)| entry.is_some_and(|e| Arc::ptr_eq(of, &e.track))).map(|(_, around)| around);
    // A roof keeps most of it away.
    let open = 1.0 - 0.72 * air.roof;
    dials.0[0].rain.set(if apart { 0.0 } else { air.sky.rain as f32 * open });
    dials.0[0].gale.set(if apart { 0.0 } else { (air.wind().length() * 0.8 - 0.05).clamp(0.0, 1.0) * open });
    let (mut far, mut pan) = (0.0, 0.0);
    let mut rides = !menu;
    if let (Some(reel), Ok((_, seen, _))) = (&reel, seats.single()) {
        // A replay is heard from where the camera is.
        let view = reel.view(reel.step());
        let to = view.eye - seen.pos;
        let near = if view.rides { 1.0 } else { 1.0 / (1.0 + (to.length() - 5.0).max(0.0) / 18.0) };
        dials.0[0].volume.set(if reel.paused { 0.0 } else { volume * near });
        rides = view.rides;
        far = 0.9 * (1.0 - near);
        pan = if view.rides { 0.0 } else { (view.rot.inverse() * -to).normalize_or_zero().x };
        let towards = if view.rides { 0.0 } else { seen.vel.dot(to.normalize_or_zero()) };
        pitch = 343.0 / (343.0 - towards.clamp(-120.0, 120.0)) * pace.effective_speed().clamp(0.2, 1.0).powf(0.55);
    }
    for (seat, seen, motor) in &seats {
        let panel = &dials.0[seat.no];
        turn_car(panel, seat, seen, motor, now.wet, time.delta_secs(), &mut felt[seat.no]);
        if let Some(around) = around {
            // Things go by the car, so only somebody who rides along hears them.
            listen(panel, around, &seat.race.car, seen, time.delta_secs(), rides, &mut felt[seat.no]);
        }
        panel.rpm.set(motor.rpm * pitch);
        panel.far.set(far);
        // Several cars stand next to each other for the ear, too.
        panel.pan.set(if cars > 1 { seat.no as f32 / (cars - 1) as f32 - 0.5 } else { pan });
        let near = if menu { 0.0 } else { stands.near(seen.pos) };
        // The whole stand cheers for the winner.
        panel.crowd.set(show.as_ref().map_or(near * 0.75, |s| if s.time > WIN { 0.9 } else { 0.25 }));
        panel.crowd_pan.set(stands.side(seen.pos, seen.rot));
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
    for Loud(strike) in loud.read().filter(|_| !menu || matches!(screen.get(), Screen::Challenge | Screen::Menu)) {
        if let Ok(mut strikes) = dials.0[0].strikes.lock() {
            strikes.push(*strike);
        }
    }
    if menu {
        happened.clear();
        return;
    }
    let together = *screen.get() == Screen::Party;
    // One car goes past another.
    for (a, seen, _) in &seats {
        for (b, other, _) in &seats {
            if a.no == b.no {
                continue;
            }
            let to = seen.rot.inverse() * (other.pos - seen.pos);
            let was = std::mem::replace(&mut felt[a.no].behind[b.no], to.z);
            let quick = (seen.vel - other.vel).length();
            if was * to.z < 0.0 && was.abs() < 5.0 && to.x.abs() < 9.0 && to.y.abs() < 4.0 && quick > 5.0 {
                let pass = Pass { post: Post::Car, quick: (quick / 25.0).min(1.3), near: 1.0 - to.x.abs() / 10.0 };
                strike(a.no, Kind::Pass(pass), 0.9, 0.0, (to.x / 4.0).clamp(-1.0, 1.0));
            }
        }
    }
    if let Some(count) = party.counting().or(drive.counting())
        && count != *last_count
    {
        *last_count = count;
        strike(0, Kind::Bell(392.0), 0.55, 0.0, 0.0);
    }
    for Happened(no, event) in happened.read() {
        let no = *no;
        // People jump up when a car starts, comes through or is home.
        felt[no].cheer = match event {
            Event::Finish(_) => 1.0,
            Event::Start => 0.7,
            Event::Checkpoint(..) | Event::Lap(..) | Event::Splash => 0.6,
            Event::Missed | Event::Respawn => felt[no].cheer,
        };
        match *event {
            Event::Lap(..) if together => strike(no, Kind::Bell(784.0), 0.22, 0.12, no as f32 * 0.4 - 0.6),
            // After the bells of the checkpoint on the same line. A new best lap goes two steps higher.
            Event::Lap(..) => {
                let best = reel.is_none() && drive.laps.last().is_some_and(|l| l.is_best());
                for (i, pitch) in [1318.5, 1568.0, 2093.0].into_iter().take(if best { 3 } else { 1 }).enumerate() {
                    strike(no, Kind::Bell(pitch), 0.26, 0.22 + i as f32 * 0.11, i as f32 * 0.4 - 0.4);
                }
            }
            Event::Checkpoint(..) if together => strike(no, Kind::Bell(659.3), 0.22, 0.0, no as f32 * 0.4 - 0.6),
            Event::Start => {
                *last_count = 0;
                if no == 0 {
                    strike(0, Kind::Bell(784.0), 0.6, 0.0, 0.0);
                }
            }
            Event::Checkpoint(i, at) => {
                let ahead = measure(&drive, &library).is_none_or(|g| g.trace.splits.get(i).is_none_or(|s| at as i64 - drive.drill.late_at_gate(&g.trace.splits) <= *s as i64));
                strike(no, Kind::Whoosh, 0.5, 0.0, 0.0);
                strike(no, Kind::Bell(659.3), 0.32, 0.0, -0.3);
                strike(no, Kind::Bell(if ahead { 987.8 } else { 523.3 }), 0.32, 0.10, 0.3);
            }
            Event::Finish(_) => {
                strike(no, Kind::Whoosh, 0.7, 0.0, 0.0);
                // The music has its own chords here, in another key.
                if *mute == Mute::Nothing && *screen.get() == Screen::Race {
                    continue;
                }
                for (i, pitch) in [523.3, 659.3, 784.0, 1046.5, 1318.5].into_iter().enumerate() {
                    strike(no, Kind::Bell(pitch), 0.34, i as f32 * 0.085, i as f32 * 0.3 - 0.6);
                }
                for pitch in [261.6, 392.0] {
                    strike(no, Kind::Bell(pitch), 0.42, 0.42, 0.0);
                }
                // Two more on top for a new best.
                if drive.outcome.is_some_and(|o| o.delta.is_some_and(|d| d < 0)) {
                    for (i, pitch) in [1568.0, 2093.0].into_iter().enumerate() {
                        strike(no, Kind::Bell(pitch), 0.26, 0.60 + i as f32 * 0.12, i as f32 * 0.8 - 0.4);
                    }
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

fn turn_car(p: &Panel, seat: &Seat, seen: &Seen, motor: &Motor, wet: f32, dt: f32, felt: &mut Felt) {
    let car = &seat.race.car;
    p.car.set(seat.car as f32);
    p.rpm.set(motor.rpm);
    p.gas.set(motor.gas);
    p.cut.set(if motor.cut { 1.0 } else { 0.0 });
    p.shifts.set(motor.shifts as f32);
    p.downs.set(motor.downs as f32);
    p.load.set(motor.load);
    p.gear.set(motor.gear as f32);
    let flying = car.grounded() == 0;
    p.flying.set(if flying { 1.0 } else { 0.0 });
    // The rear wheels spin freely in the air, a little on ice, and for the first metres after the start.
    let start = if seat.race.started { (1.0 - seen.speed / 12.0).max(0.0) * 0.8 } else { 0.0 };
    let loose = if flying { 1.0 } else { start.max(car.on(Surface::Ice) as f32 * 0.5) };
    p.spin.set(motor.gas * loose);
    let (mut left, mut right) = (0.0, 0.0);
    for (wheel, mount) in car.wheels.iter().zip(WHEELS) {
        let weight = if wheel.touching { wheel.squeeze.max(0.0) as f32 } else { 0.0 };
        *if mount.x < 0.0 { &mut left } else { &mut right } += weight;
    }
    p.lean.set(if left + right > 0.01 { ((right - left) / (left + right) * 1.6).clamp(-1.0, 1.0) } else { 0.0 });
    p.cheer.set(felt.cheer);
    felt.cheer = (felt.cheer - dt * 3.0).max(0.0);
    p.speed.set(seen.speed);
    // Tyres that only corner hard whisper, so you hear a slide before it comes.
    let hard = (car.steer.abs() as f32 - 0.5).max(0.0) * (seen.speed / 45.0).min(1.0) * 0.36;
    let (ice, water) = (car.on(Surface::Ice) as f32, car.on(Surface::Water) as f32);
    p.slide.set((car.drift as f32 * (0.35 + car.slip().abs() as f32 * 1.6).min(1.0)).max(hard) * (1.0 - ice));
    p.angle.set(car.slip().abs() as f32);
    p.ice.set(ice * (0.45 + car.slip().abs() as f32 * 1.8).min(1.0));
    p.deck.set(car.on(Surface::Deck) as f32);
    p.brake.set(if seen.brake && seen.speed > 4.0 { 1.0 } else { 0.0 });
    p.boost.set((car.boost as f32 * 3.0).min(1.0));
    p.road.set(car.grounded() as f32 / 4.0);
    p.soft.set((car.soft() + (car.on(Surface::Gravel) + car.on(Surface::Dirt)) * 0.45 + car.on(Surface::Grass) * 0.55) as f32);
    // A car that slides along a wall presses with only 0.2 to 0.6 metres per second.
    let rub = (seen.hit * 2.5).min(1.0);
    felt.scrape = if rub > felt.scrape { rub } else { felt.scrape * (-dt / 0.12).exp() };
    p.scrape.set(felt.scrape);
    let side = (seen.rot.inverse() * (seen.hit_at - seen.pos)).x.clamp(-1.0, 1.0);
    p.side.set(side);
    // A puddle roars.
    let (film, pool) = car.wheels.iter().fold((0.0, 0.0), |(f, p), w| (f + w.wet as f32 / 4.0, p + w.pool as f32 / 4.0));
    let wet = if film > 0.0 { film } else { wet };
    p.wet.set(wet.max(car.on(Surface::Wet) as f32) * (1.0 - ice) + water * 2.6 + pool * 1.5);

    p.kerb.set(if car.on(Surface::Kerb) > 0.0 { 1.0 } else { 0.0 });

    let Ok(mut strikes) = p.strikes.lock() else { return };
    let near = p.away.get() < 0.5;
    let mut strike = |kind: Kind, loud: f32, wait: f32, pan: f32| strikes.extend(near.then_some(Strike { kind, loud, wait, pan }));
    // Rubbing along a wall is one hit and then a scrape, not a hit in every frame.
    felt.hit -= dt * 14.0;
    if seen.hit > felt.hit.max(1.2) {
        let hard = ((seen.hit - 1.2) / 15.0).clamp(0.0, 1.0).powf(0.7);
        let up = seen.rot * Vec3::Y;
        let under = car.hit_n.as_vec3().dot(up) > 0.6;
        let on = match car.hit_on {
            // Trees, rocks and houses stand on the land, and they are hard.
            Struck::Land if under || car.hit_n.y > 0.5 => On::Earth,
            Struck::Land => On::Wall,
            // On its floor, its side or its roof.
            Struck::Road if under || car.hit_n.y > 0.7 => On::Road,
            Struck::Road => On::Wall,
        };
        // The wheels make the sound of a landing. The floor only adds to it.
        let loud = if under { 0.15 + 0.55 * hard } else { 0.32 + 0.78 * hard };
        strike(Kind::Crash(on, hard), loud, 0.0, side);
        felt.hit = seen.hit + 2.0;
    }
    if (car.boost > 0.5) != felt.pressed {
        felt.pressed = car.boost > 0.5;
        if felt.pressed {
            strike(Kind::Shove, 1.0, 0.0, 0.0);
        }
    }
    if (water > 0.4) != felt.deep {
        felt.deep = water > 0.4;
        if felt.deep {
            strike(Kind::Splash, (seen.speed / 40.0).min(1.0) * 0.8, 0.0, 0.0);
        }
    }
    if felt.shifts != motor.shifts {
        felt.shifts = motor.shifts;
        strike(Kind::Gear, gears(seat.car).clunk, 0.02, 0.0);
    }
    if felt.downs != motor.downs {
        felt.downs = motor.downs;
        strike(Kind::Gear, gears(seat.car).clunk * 0.47, 0.05, 0.0);
    }
    if car.grounded() == 0 {
        felt.flown = car.air_time as f32;
        felt.fall = -seen.vel.dot(seen.rot * Vec3::Y);
    } else if felt.flown > 0.0 {
        if felt.flown > 0.12 && felt.fall > 1.0 {
            let hard = ((felt.fall - 1.0) / 9.0).clamp(0.0, 1.0).powf(0.7);
            strike(Kind::Landing { hard, quick: (seen.speed / 40.0).min(1.0) }, 0.32 + 0.62 * hard, 0.0, 0.0);
            if felt.flown > 0.8 {
                felt.cheer = 0.8;
            }
        }
        felt.flown = 0.0;
    }
}

/// The room around the car, and what it drives by.
fn listen(p: &Panel, around: &Around, car: &Car, seen: &Seen, dt: f32, rides: bool, felt: &mut Felt) {
    let node = around.node(seen.pos);
    let space = around.space(node, seen.pos, seen.rot);
    p.roof.set(space.roof);
    p.hollow.set(space.hollow);
    p.left.set(space.walls[0]);
    p.right.set(space.walls[1]);
    // What the wheels stand on counts first. The land is only what lies beside the road.
    let [grass, gravel, dirt] = [Surface::Grass, Surface::Gravel, Surface::Dirt].map(|s| car.on(s));
    let lanes = grass + gravel + dirt;
    let land = if lanes > 0.0 { car.soft() } else { 1.0 };
    let share = |part: f64| (part / (land + lanes)) as f32;
    let [a, b, c, d] = space.earth.map(|part| part * share(land));
    for (dial, part) in [&p.grass, &p.sand, &p.snow, &p.gravel, &p.dirt].into_iter().zip([a + share(grass), b, c, d + share(gravel), share(dirt)]) {
        dial.set(part);
    }
    if !rides || p.away.get() > 0.5 {
        return;
    }
    let Ok(mut strikes) = p.strikes.lock() else { return };
    around.passed(node, (seen.pos, seen.vel, seen.rot), dt, &mut felt.heard, |pass, loud, wait, pan| {
        strikes.push(Strike { kind: Kind::Pass(pass), loud: 0.9 * loud, wait, pan });
    });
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
        crate::disk::write(path, wav).expect("can write the sound");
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