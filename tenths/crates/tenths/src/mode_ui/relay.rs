//! One car for everybody: who has the wheel, who is next, and how the turns went.

use super::*;
use crate::game::Seen;
use crate::hud::dot;
use crate::library::clock;

/// Knows who had the wheel in the last frame.
#[derive(Component)]
pub(super) struct Plate(usize);

#[derive(Component)]
pub(super) enum Line {
    Driver,
    Next,
    Speed,
    Clock,
}

/// Knows how many turns it shows.
#[derive(Component)]
pub(super) struct Turns(usize);

/// The colour of the new driver runs over the picture. Counts its seconds.
#[derive(Component)]
pub(super) struct Sweep(f32);

pub(super) fn spawn(commands: &mut Commands, to: UiTargetCamera, fonts: &Fonts) {
    let corner = |left: Val, right: Val, top: Val, bottom: Val, node: Node| Node {
        position_type: PositionType::Absolute,
        left,
        right,
        top,
        bottom,
        ..node
    };
    let line = |space: f32, align: AlignItems, node: Node| Node { flex_direction: FlexDirection::Row, align_items: align, column_gap: px(space), ..node };
    commands
        .spawn((Words, Plate(usize::MAX), Pop(-2.0), to.clone(), corner(px(28), auto(), px(24), auto(), chip(26.0, 10.0)), BackgroundColor(night(0.62))))
        .with_child((Line::Driver, fonts.strong("", 60.0, INK)));
    commands
        .spawn((
            Words,
            to.clone(),
            corner(px(28), auto(), px(128), auto(), line(12.0, AlignItems::Baseline, chip(18.0, 8.0))),
            BackgroundColor(night(0.62)),
        ))
        .with_children(|p| {
            p.spawn(fonts.label("Next", 30.0, DIM));
            p.spawn((Line::Next, fonts.strong("", 30.0, INK)));
        });
    commands.spawn((
        Words,
        Turns(0),
        to.clone(),
        corner(auto(), px(28), px(24), auto(), line(26.0, AlignItems::Center, chip(20.0, 10.0))),
        BackgroundColor(night(0.62)),
        Visibility::Hidden,
    ));
    commands
        .spawn((Words, to.clone(), corner(auto(), px(28), auto(), px(20), line(8.0, AlignItems::Baseline, Node::default()))))
        .with_children(|p| {
            p.spawn((Line::Speed, fonts.number("0", 64.0, INK)));
            p.spawn(fonts.label("km/h", 22.0, DIM));
        });
    commands
        .spawn((Words, to, Node { top: auto(), bottom: px(20), ..across(auto()) }))
        .with_child((Line::Clock, fonts.number("", 56.0, INK)));
}

pub(super) fn lines(
    party: Res<Party>,
    round: Res<Round>,
    seats: Query<(&Seat, &Seen)>,
    mut plates: Query<(&mut Plate, &mut BackgroundColor, &mut Pop)>,
    mut texts: Query<(&Line, &mut Text, &mut TextColor)>,
) {
    let Some((seat, seen)) = seats.iter().next().filter(|_| round.mode == Mode::Relay) else { return };
    let driver = round.crew[round.driver];
    let next = round.crew[(round.driver + 1) % round.crew.len()];
    for (mut plate, mut back, mut pop) in &mut plates {
        if plate.0 != driver {
            (plate.0, back.0, pop.0) = (driver, PLAYERS[driver], 0.0);
        }
    }
    for (line, mut text, mut color) in &mut texts {
        let (words, ink) = match line {
            Line::Driver => (format!("{} drives", name(&party, driver)), ink_on(PLAYERS[driver])),
            Line::Next => (name(&party, next).into(), PLAYERS[next].mix(&Color::WHITE, 0.25)),
            Line::Speed => (format!("{:.0}", seen.speed * 3.6), INK),
            Line::Clock => (clock(seat.race.time()), INK),
        };
        text.set_if_neq(Text(words));
        color.0 = ink;
    }
}

/// The last turns, with the time won or lost against the gold run.
pub(super) fn turns(mut commands: Commands, fonts: Res<Fonts>, round: Res<Round>, mut rows: Query<(Entity, &mut Turns, &mut Visibility)>) {
    for (row, mut shown, mut visible) in &mut rows {
        if shown.0 == round.turns.len() {
            continue;
        }
        shown.0 = round.turns.len();
        *visible = Visibility::Inherited;
        commands.entity(row).despawn_children().with_children(|p| {
            for (n, turn) in round.turns.iter().enumerate().skip(round.turns.len().saturating_sub(5)) {
                let fresh = n + 1 == round.turns.len();
                p.spawn((Pop(if fresh { 0.0 } else { -2.0 }), Node { align_items: AlignItems::Center, column_gap: px(9), ..default() })).with_children(|p| {
                    p.spawn(dot(PLAYERS[turn.player], 22.0));
                    let ink = if turn.lost <= 0 { FASTER } else { SLOWER };
                    p.spawn(fonts.number(format!("{:+.2}", turn.lost as f32 / 1000.0), 30.0, ink));
                });
            }
        });
    }
}

/// Stays above the road, so the new driver can see where to go.
pub(super) fn sweep(
    time: Res<Time>,
    mut commands: Commands,
    fonts: Res<Fonts>,
    party: Res<Party>,
    cameras: Flat,
    mut moments: MessageReader<Moment>,
    mut sweeps: Query<(Entity, &mut Sweep, &mut UiTransform)>,
) {
    for (e, mut sweep, mut transform) in &mut sweeps {
        sweep.0 += time.delta_secs();
        let at = sweep.0;
        if at > 0.9 {
            commands.entity(e).despawn();
            continue;
        }
        let come = (1.0 - at / 0.2).max(0.0).powi(3);
        let go = ((at - 0.66) / 0.24).max(0.0).powi(2);
        transform.translation.x = percent(100.0 * (go - come));
    }
    for moment in moments.read() {
        let (Moment::Turn(player), Some(camera)) = (*moment, flat(&cameras)) else { continue };
        let color = PLAYERS[player];
        commands
            .spawn((
                Words,
                Sweep(0.0),
                GlobalZIndex(5),
                UiTargetCamera(camera),
                Node { height: px(156), justify_content: JustifyContent::Center, ..across(percent(12)) },
                BackgroundColor(color.with_alpha(0.94)),
                UiTransform::from_xy(percent(-100), px(0)),
            ))
            .with_child(fonts.strong(name(&party, player), 122.0, ink_on(color)));
    }
}
