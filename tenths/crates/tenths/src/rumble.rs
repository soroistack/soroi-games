//! What the hands feel on a controller: kerbs, slides, landings and walls.

use std::time::Duration;

use bevy::input::gamepad::{GamepadRumbleIntensity, GamepadRumbleRequest};
use bevy::prelude::*;
use tenths_sim::track::Surface;

use crate::game::{Drive, Moved, Screen, Seat, Seen};
use crate::library::Library;
use crate::party::Party;
use crate::settings::Settings;

pub struct RumblePlugin;

impl Plugin for RumblePlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(PreUpdate, shake.after(Moved).run_if(in_state(Screen::Race).or_else(in_state(Screen::Party)).or_else(in_state(Screen::Lesson))));
    }
}

/// Seconds between two pushes of what goes on for a while.
const BEAT: f32 = 0.08;

fn shake(
    time: Res<Time>,
    screen: Res<State<Screen>>,
    drive: Option<Res<Drive>>,
    library: Res<Library>,
    party: Res<Party>,
    settings: Res<Settings>,
    seats: Query<(&Seat, &Seen)>,
    pads: Query<Entity, With<Gamepad>>,
    mut next: Local<f32>,
    mut out: MessageWriter<GamepadRumbleRequest>,
) {
    let Some(drive) = drive.filter(|d| !d.auto && settings.shake) else { return };
    if library.entries[drive.index].is_none() {
        return;
    }
    *next -= time.delta_secs();
    let beat = *next <= 0.0;
    if beat {
        *next = BEAT;
    }
    for (seat, seen) in &seats {
        let mut push = |strong: f32, weak: f32, seconds: f32| {
            for gamepad in &pads {
                if *screen.get() != Screen::Party || party.with_pad(gamepad) == Some(party.racers[seat.no]) {
                    out.write(GamepadRumbleRequest::Add {
                        duration: Duration::from_secs_f32(seconds),
                        intensity: GamepadRumbleIntensity { strong_motor: strong.min(1.0), weak_motor: weak.min(1.0) },
                        gamepad,
                    });
                }
            }
        };
        if seen.hit > 1.5 {
            push(0.25 + seen.hit * 0.05, 0.3, 0.14);
        }
        if seen.landed > 1.5 {
            push(0.15 + seen.landed * 0.05, 0.1, 0.12);
        }
        if beat && seat.race.car.boost > 0.5 {
            push(0.75, 0.6, 0.16);
        }
        if beat && seat.race.started && seat.race.finished.is_none() {
            let car = &seat.race.car;
            let kerb: f32 = if car.on(Surface::Kerb) > 0.0 { 0.35 } else { 0.0 };
            let slide = car.drift as f32 * (car.slip().abs() as f32 * 1.2).min(0.35);
            let soft = car.soft() as f32 * (seen.speed / 40.0).min(1.0) * 0.4;
            let weak = kerb.max(slide).max(car.boost as f32 * 0.6);
            if weak.max(soft) > 0.05 {
                push(soft, weak, BEAT * 1.3);
            }
        }
    }
}
