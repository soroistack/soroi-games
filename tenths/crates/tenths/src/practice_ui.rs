//! What you see while you look for tenths: the gap to your best above the road, and the numbers of a practice.

use bevy::prelude::*;

use crate::controls::Page;
use crate::game::{Drive, Screen, Seat};
use crate::ghosts::Standing;
use crate::hud::{DIM, FASTER, Fonts, INK, SLOWER, keys, night};
use crate::library::{Library, clock};
use crate::parts::Holds;
use crate::pause::{Pause, stopped};
use crate::practice::part_name;

pub struct PracticeUiPlugin;

impl Plugin for PracticeUiPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(OnEnter(Screen::Race), (spawn_gap, spawn_panel))
            .add_systems(OnExit(Screen::Race), clear)
            .add_systems(Update, (gap, panel).run_if(in_state(Screen::Race)));
    }
}

#[derive(Component)]
struct Ours;

fn clear(mut commands: Commands, old: Query<Entity, With<Ours>>) {
    for e in &old {
        commands.entity(e).despawn();
    }
}

#[derive(Component)]
struct GapBox;

#[derive(Component)]
struct GapBar;

/// Half the length of the bar, and the seconds that fill it.
const HALF: f32 = 150.0;
const FULL: f32 = 1.5;

fn spawn_gap(mut commands: Commands) {
    let bar = |left: f32, width: f32| Node { position_type: PositionType::Absolute, left: px(left), top: px(0), width: px(width), height: percent(100), ..default() };
    commands
        .spawn((
            (Ours, GapBox),
            GlobalZIndex(-3),
            Visibility::Hidden,
            Node { position_type: PositionType::Absolute, left: px(56), bottom: px(184), width: px(HALF * 2.0), height: px(9), border_radius: BorderRadius::all(px(4.5)), overflow: Overflow::clip(), ..default() },
            BackgroundColor(night(0.62)),
        ))
        .with_children(|p| {
            p.spawn((GapBar, bar(HALF, 0.0), BackgroundColor(INK)));
            p.spawn((bar(HALF - 1.0, 2.0), BackgroundColor(INK)));
        });
}

/// The bar grows to the left when you are ahead and to the right when you are behind. It is green while you gain and
/// red while you lose, so it also says how this corner goes.
fn gap(
    time: Res<Time>,
    standing: Res<Standing>,
    (pause, page): (Option<Res<Pause>>, Option<Res<Page>>),
    mut shown: Single<&mut Visibility, With<GapBox>>,
    bar: Single<(&mut Node, &mut BackgroundColor), With<GapBar>>,
    (mut slow, mut seen): (Local<f32>, Local<f32>),
) {
    let Some((_, gap)) = standing.target.as_ref().filter(|_| !stopped(pause, page)) else {
        shown.set_if_neq(Visibility::Hidden);
        (*slow, *seen) = (0.0, 0.0);
        return;
    };
    shown.set_if_neq(Visibility::Inherited);
    let dt = time.delta_secs();
    *seen += (gap - *seen) * (1.0 - (-14.0 * dt).exp());
    *slow += (gap - *slow) * (1.0 - (-2.0 * dt).exp());
    let (mut node, mut back) = bar.into_inner();
    let long = (seen.abs() / FULL).min(1.0).sqrt() * HALF;
    node.left = px(if *seen < 0.0 { HALF - long } else { HALF });
    node.width = px(long);
    let turn = *seen - *slow;
    let calm = 1.0 - (turn.abs() / 0.05).min(1.0);
    let tone = if turn < 0.0 { FASTER } else { SLOWER };
    back.set_if_neq(BackgroundColor(tone.mix(&INK, calm)));
}

#[derive(Component)]
struct Panel;

#[derive(Component, Clone, Copy)]
enum Says {
    Title,
    Last,
    Gap,
    Best,
}

fn spawn_panel(mut commands: Commands, fonts: Res<Fonts>, pads: Query<&Gamepad>) {
    let k = |key, button| Holds::of(&pads).name(key, button);
    let row = || Node { align_items: AlignItems::Baseline, column_gap: px(12), ..default() };
    commands
        .spawn((
            (Ours, Panel),
            Visibility::Hidden,
            Node {
                position_type: PositionType::Absolute,
                right: px(56),
                top: px(36),
                flex_direction: FlexDirection::Column,
                align_items: AlignItems::End,
                padding: UiRect::axes(px(18), px(13)),
                row_gap: px(6),
                ..default()
            },
            BackgroundColor(night(0.5)),
        ))
        .with_children(|p| {
            p.spawn((Says::Title, fonts.strong("", 24.0, INK)));
            p.spawn(row()).with_children(|p| {
                p.spawn((Says::Gap, fonts.number("", 22.0, INK)));
                p.spawn((Says::Last, fonts.number("", 34.0, INK)));
            });
            p.spawn(row()).with_children(|p| {
                p.spawn(fonts.label("Best", 17.0, DIM));
                p.spawn((Says::Best, fonts.number("", 20.0, INK)));
            });
            p.spawn(Node { height: px(4), ..default() });
            keys(p, &fonts, &[(k("Q E", "Down Up"), "checkpoint"), (k("L", "L3"), "one part or to the finish")]);
            keys(p, &fonts, &[(k("R", "Y"), "again"), (k("P", "RB"), "back to the race")]);
        });
}

fn panel(
    drive: Option<Res<Drive>>,
    library: Res<Library>,
    seat: Option<Single<&Seat>>,
    mut panel: Single<&mut Visibility, With<Panel>>,
    mut says: Query<(&Says, &mut Text, &mut TextColor)>,
) {
    let (Some(drive), Some(seat)) = (drive, seat) else { return };
    let (Some(bout), Some(entry)) = (&drive.drill.bout, library.entries[drive.index].as_ref()) else {
        panel.set_if_neq(Visibility::Hidden);
        return;
    };
    panel.set_if_neq(Visibility::Inherited);
    for (what, mut text, mut color) in &mut says {
        let (words, ink) = match what {
            Says::Title if bout.looped => (format!("{}, again and again", part_name(&entry.track, bout.from)), INK),
            Says::Title if bout.from == 0 => ("From the start to the finish".into(), INK),
            Says::Title => (format!("From checkpoint {} to the finish", bout.from), INK),
            // Until the first try is done it is the clock.
            Says::Last => (clock(bout.last.map_or(seat.race.time().saturating_sub(bout.at), |l| l.0)), if bout.last.is_some() { INK } else { DIM }),
            Says::Gap => match bout.last {
                Some((_, Some(gap))) => (format!("{:+.3}", gap as f32 / 1000.0), if gap <= 0 { FASTER } else { SLOWER }),
                _ => (String::new(), INK),
            },
            Says::Best => (bout.best.map_or("none yet".into(), clock), INK),
        };
        text.set_if_neq(Text(words));
        color.set_if_neq(TextColor(ink));
    }
}
