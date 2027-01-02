//! Listens to the race and tells the music what to play.

use bevy::prelude::*;
use tenths_sim::Event;

use crate::game::{Drive, Happened, Screen, Seat, Seen};
use crate::hud::measure;
use crate::library::Library;
use crate::party::Party;
use crate::settings::Settings;
use crate::show::SHOW;
use crate::sound::{Dials, Mute};
use crate::synth::Mood;

pub struct MusicPlugin;

impl Plugin for MusicPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Update, turn_music);
    }
}

#[derive(Default)]
struct Told {
    counting: bool,
    over: bool,
    drops: f32,
    ends: f32,
    ahead: f32,
}

fn turn_music(
    screen: Res<State<Screen>>,
    drive: Option<Res<Drive>>,
    library: Res<Library>,
    party: Res<Party>,
    (mute, settings): (Res<Mute>, Res<Settings>),
    dials: Res<Dials>,
    seats: Query<(&Seat, &Seen)>,
    mut happened: MessageReader<Happened>,
    mut told: Local<Told>,
) {
    let Some(drive) = drive else { return };
    let music = &dials.0[0].music;
    let screen = *screen.get();

    for Happened(no, event) in happened.read() {
        if let Event::Checkpoint(i, at) = *event
            && *no == 0
            && screen == Screen::Race
        {
            let best = measure(&drive, &library).and_then(|g| g.trace.splits.get(i).copied());
            // A third of a second is a lot here, and a hair ahead should already sound like it.
            told.ahead = best.map_or(0.4, |best| {
                let gap = best as f32 - at as f32;
                (gap / 350.0 + if gap >= 0.0 { 0.35 } else { -0.35 }).clamp(-1.0, 1.0)
            });
        }
    }

    let racing = matches!(screen, Screen::Race | Screen::Party);
    // How much of the countdown is over.
    let count = match screen {
        Screen::Party => party.counting().map(|n| (4.0 - n as f32) / 3.0),
        Screen::Race => drive.count_share().map(|share| 1.0 - share),
        _ => None,
    };
    let over = drive.outcome.is_some();
    let (mood, volume) = match screen {
        Screen::Menu | Screen::Lobby | Screen::Challenge | Screen::School => (Mood::Show, 0.34),
        Screen::Garage => (Mood::Still, 0.18),
        Screen::Replay => (Mood::Race, 0.17),
        Screen::Race if over => (Mood::Calm, 0.38),
        Screen::Race if drive.show > 0.0 => (Mood::Show, 0.42),
        _ if count.is_some() => (Mood::Hush, 0.42),
        Screen::Party => (Mood::Race, 0.36),
        Screen::Race => (Mood::Race, 0.42),
        // Quieter, so the teacher and the coach have your ear.
        Screen::Lesson => (Mood::Calm, 0.26),
    };
    music.mood.set(mood.dial());
    music.volume.set(if *mute == Mute::Nothing { volume * settings.loud_music() } else { 0.0 });
    music.rise.set(match (count, mood) {
        (Some(over), _) => over,
        (None, Mood::Show) if screen == Screen::Race => 1.0 - drive.show / SHOW,
        (None, Mood::Show) => 0.2,
        _ => 0.0,
    });

    let (mut speed, mut air, mut last) = (0.0, 0.0, 0.0);
    if let Some((seat, seen)) = seats.iter().find(|(seat, _)| seat.no == 0)
        && matches!(mood, Mood::Race)
    {
        speed = (seen.speed / 70.0).min(1.0);
        air = ((seat.race.car.air_time as f32 - 0.15) / 0.35).clamp(0.0, 1.0);
        let taken = seat.race.taken.iter().filter(|t| **t).count();
        // The finish is the last gate.
        if racing && taken > 0 && taken + 1 >= seat.race.taken.len() {
            last = 1.0;
        }
    }
    if matches!(mood, Mood::Show | Mood::Hush) {
        told.ahead = 0.0;
    }
    music.speed.set(speed);
    music.air.set(air);
    music.last.set(last);
    music.ahead.set(if screen == Screen::Race { told.ahead } else { 0.0 });

    if told.counting && count.is_none() && matches!(mood, Mood::Race) {
        told.drops += 1.0;
        music.drops.set(told.drops);
    }
    told.counting = count.is_some();
    if let Some(outcome) = drive.outcome
        && !told.over
        && screen == Screen::Race
    {
        music.medal.set(outcome.medal.map_or(0.0, |m| m as usize as f32 + 1.0));
        music.best.set(if outcome.delta.is_none_or(|d| d < 0) { 1.0 } else { 0.0 });
        told.ends += 1.0;
        music.ends.set(told.ends);
    }
    told.over = over;
}
