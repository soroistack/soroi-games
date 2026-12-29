//! A challenge while you drive it: what is different, the three medal times, and the end of a run that went wrong.

use bevy::prelude::*;
use tenths_sim::car::HZ;
use tenths_sim::challenge::Twist;

use super::Days;
use crate::game::{Drive, Moved, Screen, Seat};
use crate::controls::Page;
use crate::hud::{DIM, Fonts, INK, Pop, SLOWER, dot, night};
use crate::library::{CHALLENGE, Library, clock};
use crate::pause::{Pause, stopped};
use crate::sound::Loud;
use crate::synth::{Kind, Strike};

pub fn plugin(app: &mut App) {
    app.add_systems(OnEnter(Screen::Race), spawn)
        .add_systems(OnExit(Screen::Race), clear)
        .add_systems(PreUpdate, judge.after(Moved).run_if(in_state(Screen::Race).and_then(chosen)))
        .add_systems(Update, (step_aside, over).run_if(in_state(Screen::Race).and_then(chosen)));
}

/// Whether the race is a challenge.
fn chosen(library: Res<Library>, drive: Option<Res<Drive>>) -> bool {
    library.selected == CHALLENGE && drive.is_some_and(|d| d.index == CHALLENGE)
}

/// A run shorter than this is no try.
const TRY: u32 = 3 * HZ;
/// Seconds between the end of a run that went wrong and the next start. R is quicker.
const WAIT: f32 = 0.9;

/// The run right now.
#[derive(Default)]
struct Run {
    day: i64,
    starts: u32,
    ticks: u32,
    /// It is written down.
    closed: bool,
}

fn judge(drive: Res<Drive>, seat: Single<&Seat>, mut days: ResMut<Days>, mut run: Local<Run>) {
    if drive.auto {
        return;
    }
    if run.starts != seat.starts {
        if run.ticks > TRY && !run.closed {
            days.count(run.day, None, None);
        }
        *run = Run { day: days.day, starts: seat.starts, ..default() };
    }
    if run.closed || !seat.race.started {
        return;
    }
    run.ticks = seat.race.ticks;
    if let Some(outcome) = drive.outcome {
        days.count(run.day, Some(outcome.time), outcome.medal);
        run.closed = true;
    } else if seat.race.out {
        days.count(run.day, None, None);
        run.closed = true;
    }
}

#[derive(Component)]
struct Part;

/// What is different, in the corner, until the car moves.
#[derive(Component)]
struct Plate;

#[derive(Component)]
struct Over;

fn clear(mut commands: Commands, parts: Query<Entity, With<Part>>) {
    for e in &parts {
        commands.entity(e).despawn();
    }
}

fn spawn(mut commands: Commands, library: Res<Library>, days: Res<Days>, fonts: Res<Fonts>) {
    if library.selected != CHALLENGE {
        return;
    }
    let (Some(entry), Some(challenge)) = (library.current(), days.of(days.day)) else { return };
    let won = days.book.mark(days.day).medal;
    commands
        .spawn((
            (Part, Plate, Visibility::Hidden),
            Node {
                position_type: PositionType::Absolute,
                right: px(40),
                top: px(32),
                flex_direction: FlexDirection::Column,
                align_items: AlignItems::End,
                row_gap: px(8),
                ..default()
            },
        ))
        .with_children(|p| {
            p.spawn(fonts.strong(challenge.twist.words(), 28.0, INK));
            p.spawn(Node { column_gap: px(18), ..default() }).with_children(|p| {
                for medal in entry.goals() {
                    let have = won > *medal as u8;
                    p.spawn(Node { align_items: AlignItems::Center, column_gap: px(7), ..default() }).with_children(|p| {
                        p.spawn(dot(if have { medal.color() } else { medal.color().mix(&night(1.0), 0.45) }, 16.0));
                        p.spawn(fonts.number(clock(entry.medal_time(*medal)), 22.0, if have { INK } else { DIM }));
                    });
                }
            });
        });
}

fn step_aside(
    drive: Res<Drive>,
    seat: Single<&Seat>,
    pause: Option<Res<Pause>>,
    page: Option<Res<Page>>,
    mut plates: Query<&mut Visibility, With<Plate>>,
) {
    let hide = seat.race.started || drive.show > 0.0 || drive.outcome.is_some() || stopped(pause, page);
    for mut visible in &mut plates {
        visible.set_if_neq(if hide { Visibility::Hidden } else { Visibility::Inherited });
    }
}

/// Says why the run is over and starts the next one by itself.
fn over(
    mut commands: Commands,
    time: Res<Time>,
    fonts: Res<Fonts>,
    library: Res<Library>,
    mut drive: ResMut<Drive>,
    mut seat: Single<&mut Seat>,
    old: Query<Entity, With<Over>>,
    mut loud: MessageWriter<Loud>,
    mut since: Local<f32>,
) {
    if !seat.race.out {
        *since = 0.0;
        for e in &old {
            commands.entity(e).despawn();
        }
        return;
    }
    if *since == 0.0 {
        let glass = library.current().is_some_and(|e| e.track.twist == Some(Twist::Glass));
        commands
            .spawn((
                (Part, Over),
                Node { position_type: PositionType::Absolute, left: px(0), right: px(0), top: percent(26), flex_direction: FlexDirection::Column, align_items: AlignItems::Center, ..default() },
            ))
            .with_children(|p| {
                p.spawn((Pop(0.0), fonts.strong(if glass { "Broken" } else { "Off the road" }, 84.0, SLOWER)));
                p.spawn(fonts.strong("Once more", 28.0, INK));
            });
        for (wait, tone) in [(0.0, 196.0), (0.10, 146.8)] {
            loud.write(Loud(Strike { kind: Kind::Bell(tone), loud: 0.30, wait, pan: 0.0 }));
        }
    }
    *since += time.delta_secs();
    if *since > WAIT {
        drive.restart(&mut seat);
    }
}
