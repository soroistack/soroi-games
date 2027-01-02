//! A race that stands still: go on, start over, change the ghosts or the settings, or leave.

use bevy::prelude::*;

use crate::conditions::words;
use crate::controls::{Behind, Page, reading, turn};
use crate::game::{Drive, Screen, Seat, Seen};
use crate::hud::{DIM, Fonts, INK, night};
use crate::library::{Library, TRACKS, clock};
use crate::list::{List, line};
use crate::parts::{Holds, goal};
use crate::sound::Loud;
use crate::style;

/// The race waits.
#[derive(Resource, Default)]
pub struct Pause {
    pub on: bool,
}

/// Nothing moves while the pause or the settings are open.
pub fn stopped(pause: Option<Res<Pause>>, page: Option<Res<Page>>) -> bool {
    pause.is_some_and(|p| p.on) || reading(page)
}

pub struct PausePlugin;

impl Plugin for PausePlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Pause>()
            .add_systems(Update, write.run_if(in_state(Screen::Race)))
            // Before the settings, so the key that closes those does not close this page too.
            .add_systems(PostUpdate, (choose.before(turn), hold.after(turn)).run_if(in_state(Screen::Race)))
            .add_systems(OnExit(Screen::Race), leave);
    }
}

#[derive(Component)]
struct Sheet;

const GO_ON: usize = 0;
const AGAIN: usize = 1;
const GHOSTS: usize = 2;
const SKY: usize = 3;
const SETTINGS: usize = 4;
const LEAVE: usize = 5;

/// The weather of a challenge is part of it.
fn lines(index: usize) -> impl Iterator<Item = usize> {
    (GO_ON..=LEAVE).filter(move |line| *line != SKY || index < TRACKS)
}

fn choose(
    mut keys: ResMut<ButtonInput<KeyCode>>,
    mut pads: Query<&mut Gamepad>,
    (mut page, mut pause, mut list): (ResMut<Page>, ResMut<Pause>, ResMut<List>),
    drive: Option<ResMut<Drive>>,
    mut seats: Query<&mut Seat>,
    mut next: ResMut<NextState<Screen>>,
    mut loud: MessageWriter<Loud>,
) {
    let (Some(mut drive), Ok(mut seat)) = (drive, seats.single_mut()) else { return };
    if page.open {
        return;
    }
    let pad = |button| pads.iter().any(|p| p.just_pressed(button));
    let back = keys.just_pressed(KeyCode::Escape) || pad(GamepadButton::Start);
    if !pause.on {
        // After the finish the same key leaves.
        if back && seat.race.finished.is_none() {
            pause.on = true;
            *list = List::default();
        }
        return;
    }
    let sides = keys.any_just_pressed([KeyCode::ArrowLeft, KeyCode::ArrowRight, KeyCode::KeyA, KeyCode::KeyD]) || pad(GamepadButton::DPadLeft) || pad(GamepadButton::DPadRight);
    let taken = if back || pad(GamepadButton::East) {
        Some(GO_ON)
    } else if keys.just_pressed(KeyCode::KeyR) || pad(GamepadButton::North) {
        Some(AGAIN)
    } else if keys.just_pressed(KeyCode::KeyG) || pad(GamepadButton::LeftTrigger) || sides && list.at == GHOSTS {
        Some(GHOSTS)
    } else {
        list.walk(lines(drive.index).count(), &keys, &pads.as_readonly(), &mut loud).and_then(|at| lines(drive.index).nth(at))
    };
    match taken {
        Some(GHOSTS) => drive.ghost = drive.ghost.next(),
        Some(SKY) => page.open_sky(),
        Some(SETTINGS) => page.open = true,
        Some(LEAVE) => next.set(Screen::of(drive.index)),
        Some(taken) => {
            if taken == AGAIN {
                drive.restart(&mut seat);
            }
            pause.on = false;
            // Held a little longer, these would put the car back on the road.
            for key in [KeyCode::Enter, KeyCode::Escape, KeyCode::Space] {
                keys.reset(key);
            }
            for mut pad in &mut pads {
                pad.digital_mut().release(GamepadButton::East);
                pad.digital_mut().release(GamepadButton::South);
            }
        }
        None => {}
    }
}

/// Time stands still, and the last knock is not felt again in every frame.
fn hold(pause: Option<Res<Pause>>, page: Option<Res<Page>>, mut virt: ResMut<Time<Virtual>>, mut seen: Query<&mut Seen>) {
    let wait = stopped(pause, page);
    if virt.is_paused() != wait {
        if wait { virt.pause() } else { virt.unpause() }
    }
    if wait {
        for mut seen in &mut seen {
            (seen.hit, seen.landed) = (0.0, 0.0);
            seen.knocks.clear();
        }
    }
}

fn write(
    mut commands: Commands,
    pause: Res<Pause>,
    list: Res<List>,
    fonts: Res<Fonts>,
    library: Res<Library>,
    drive: Option<Res<Drive>>,
    seats: Query<&Seat>,
    pads: Query<&Gamepad>,
    old: Query<Entity, With<Sheet>>,
    mut was: Local<Option<(&'static str, Holds, String)>>,
) {
    let holds = Holds::of(&pads);
    let now = drive.as_ref().filter(|_| pause.on).map(|d| (d.ghost.name(), holds, words(&library)));
    if *was == now && old.is_empty() == now.is_none() {
        return;
    }
    let fresh = old.is_empty();
    for e in &old {
        commands.entity(e).despawn();
    }
    *was = now.clone();
    let (Some((ghosts, holds, sky)), Some(entry)) = (now, library.current()) else { return };
    let best = entry.best.as_ref().map(|b| b.run.time);
    let time = seats.iter().next().map_or(0, |s| s.race.time());
    commands
        .spawn((
            Sheet,
            Behind,
            GlobalZIndex(12),
            Node {
                position_type: PositionType::Absolute,
                width: percent(100),
                height: percent(100),
                flex_direction: FlexDirection::Column,
                padding: style::page(),
                ..default()
            },
            BackgroundColor(night(0.24)),
            style::left(),
        ))
        .with_children(|p| {
            p.spawn(fonts.strong("Paused", style::TITLE, INK));
            p.spawn(Node { column_gap: px(16), align_items: AlignItems::Baseline, ..default() }).with_children(|p| {
                p.spawn(fonts.strong(entry.track.name.clone(), 28.0, INK));
                p.spawn(fonts.number(clock(time), 28.0, INK));
                p.spawn(fonts.label(goal(entry, best), 22.0, DIM));
            });
            p.spawn(Node { height: px(32), ..default() });
            let names = [("Go on", ""), ("Start over", ""), ("Ghosts", ghosts), ("Time and weather", sky.as_str()), ("Settings", ""), ("Leave the race", "")];
            for (no, one) in lines(library.selected).enumerate() {
                line(p, &fonts, holds, list.at, no, names[one], one == GO_ON, fresh);
            }
        });
}

fn leave(mut commands: Commands, mut pause: ResMut<Pause>, mut virt: ResMut<Time<Virtual>>, old: Query<Entity, With<Sheet>>) {
    pause.on = false;
    virt.unpause();
    for e in &old {
        commands.entity(e).despawn();
    }
}
