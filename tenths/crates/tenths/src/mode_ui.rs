//! The words of the quick party games: what the game is, who is it, who is out and how long it still goes.

use bevy::prelude::*;

use crate::camera::Eye;
use crate::game::{Screen, Seat};
use crate::hud::{DIM, FASTER, Fonts, INK, Pop, SLOWER, night};
use crate::modes::{Mode, Moment, Round};
use crate::party::{PLAYERS, Party, Phase, place};
use crate::party_ui::right_side;

mod relay;
mod results;
mod view;
mod words;

pub struct ModeUiPlugin;

impl Plugin for ModeUiPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Beat>()
            .add_systems(OnExit(Screen::Party), (clear::<Words>, clear::<results::Panel>))
            .add_systems(
                Update,
                (
                    (renew, results::panel, results::count).chain(),
                    (
                        (beat, intro, view::badges, view::glow, view::veils, words::moments, words::rise, tick, sign).chain(),
                        (relay::lines, relay::turns, relay::sweep).chain(),
                    )
                        .chain()
                        .run_if(playing),
                )
                    .chain()
                    .run_if(in_state(Screen::Party)),
            );
    }
}

fn playing(party: Res<Party>, round: Res<Round>) -> bool {
    party.phase != Phase::Results && round.mode != Mode::Race
}

fn clear<T: Component>(mut commands: Commands, all: Query<Entity, With<T>>) {
    for e in &all {
        commands.entity(e).despawn();
    }
}

/// The camera of the words over all views.
type Flat<'w, 's> = Query<'w, 's, (Entity, &'static Camera), With<Camera2d>>;

fn flat(cameras: &Flat) -> Option<Entity> {
    cameras.iter().find(|(_, c)| c.order == 10).map(|(e, _)| e)
}

fn name(party: &Party, player: usize) -> &str {
    party.players[player].as_ref().map_or("", |p| &p.name)
}

/// Text that can be read on this colour.
fn ink_on(color: Color) -> Color {
    if color.luminance() > 0.3 { night(1.0) } else { INK }
}

/// Words are smaller in a smaller view.
fn size_of(views: usize) -> f32 {
    match views {
        1 => 1.0,
        2 => 0.82,
        _ => 0.7,
    }
}

fn across(top: Val) -> Node {
    Node {
        position_type: PositionType::Absolute,
        left: px(0),
        top,
        width: percent(100),
        flex_direction: FlexDirection::Column,
        align_items: AlignItems::Center,
        ..default()
    }
}

fn chip(wide: f32, high: f32) -> Node {
    Node {
        padding: UiRect::axes(px(wide), px(high)),
        border_radius: BorderRadius::all(px(10)),
        flex_direction: FlexDirection::Column,
        align_items: AlignItems::Center,
        ..default()
    }
}

/// Everything that goes away with the round.
#[derive(Component)]
struct Words;

#[derive(Component)]
struct Intro;

#[derive(Component)]
struct ClockBox;

#[derive(Component)]
struct ClockWords;

#[derive(Component)]
struct Sign;

fn renew(
    mut commands: Commands,
    old: Query<Entity, With<Words>>,
    eyes: Query<(Entity, &Eye)>,
    cameras: Flat,
    fonts: Res<Fonts>,
    party: Res<Party>,
    round: Res<Round>,
    mut was: Local<Option<(u32, Entity, Vec<Entity>)>>,
) {
    let mut views: Vec<Entity> = eyes.iter().map(|e| e.0).collect();
    views.sort();
    let over = party.phase == Phase::Results || round.mode == Mode::Race;
    let now = flat(&cameras).filter(|_| !over && views.len() == round.cars.len()).map(|c| (party.round, c, views));
    if *was == now {
        return;
    }
    for e in &old {
        commands.entity(e).despawn();
    }
    if let Some((_, camera, _)) = now {
        let to = UiTargetCamera(camera);
        spawn_intro(&mut commands, to.clone(), &fonts, &round);
        spawn_clock(&mut commands, to.clone(), &fonts, &round);
        if round.mode == Mode::Relay {
            relay::spawn(&mut commands, to, &fonts);
        } else {
            for (camera, eye) in &eyes {
                let to = UiTargetCamera(camera);
                view::spawn(&mut commands, to, &fonts, &round, eye.0);
            }
        }
    }
    *was = now;
}

fn spawn_intro(commands: &mut Commands, to: UiTargetCamera, fonts: &Fonts, round: &Round) {
    commands
        .spawn((
            Words,
            Intro,
            GlobalZIndex(-1),
            to,
            Node { height: percent(46), padding: UiRect::top(px(84)), row_gap: px(6), ..across(px(0)) },
            BackgroundGradient::from(LinearGradient::to_bottom(vec![
                ColorStop::percent(night(0.88), 0),
                ColorStop::percent(night(0.74), 58),
                ColorStop::percent(night(0.0), 100),
            ])),
        ))
        .with_children(|p| {
            p.spawn((Pop(0.15), fonts.strong(round.mode.name(), 124.0, round.mode.color())));
            p.spawn((Pop(0.5), fonts.strong(round.mode.rule(), 36.0, INK)));
        });
}

fn spawn_clock(commands: &mut Commands, to: UiTargetCamera, fonts: &Fonts, round: &Round) {
    let one = round.cars.len() == 1;
    let node = Node {
        height: percent(100),
        justify_content: if one { JustifyContent::Start } else { JustifyContent::Center },
        // Two views lie on each other, and the upper car stands in the middle.
        align_items: if round.cars.len() == 2 { AlignItems::End } else { AlignItems::Center },
        padding: UiRect::right(px(if round.cars.len() == 2 { 250 } else { 0 })),
        ..across(if one { px(18) } else { px(0) })
    };
    commands.spawn((Words, to, node)).with_children(|p| {
        if round.mode == Mode::Bomb {
            let part = |x: f32, y: f32, wide: f32, high: f32| Node {
                position_type: PositionType::Absolute,
                left: px(x),
                top: px(y),
                width: px(wide),
                height: px(high),
                border_radius: BorderRadius::MAX,
                ..default()
            };
            let ball = Node { width: px(96), height: px(96), border_radius: BorderRadius::MAX, ..default() };
            p.spawn((Sign, Visibility::Hidden, ball, BackgroundColor(night(0.78)))).with_children(|p| {
                p.spawn((part(43.0, 21.0, 18.0, 14.0), BackgroundColor(round.mode.color().darker(0.12))));
                p.spawn((part(21.0, 28.0, 52.0, 52.0), BackgroundColor(round.mode.color())));
                p.spawn((part(32.0, 38.0, 12.0, 12.0), BackgroundColor(INK.with_alpha(0.8))));
                p.spawn((part(58.0, 9.0, 15.0, 15.0), BackgroundColor(Mode::Tag.color())));
            });
            return;
        }
        p.spawn((ClockBox, Visibility::Hidden, Node { min_width: px(128), ..chip(22.0, 6.0) }, BackgroundColor(night(0.78)))).with_children(|p| {
            p.spawn((ClockWords, fonts.number("", 64.0, INK)));
            if round.mode == Mode::Last {
                p.spawn(fonts.label("next out", 20.0, DIM));
            }
        });
    });
}

fn intro(mut commands: Commands, party: Res<Party>, cards: Query<Entity, With<Intro>>) {
    if !matches!(party.phase, Phase::Countdown(_)) {
        for e in &cards {
            commands.entity(e).despawn();
        }
    }
}

/// From 0 to 1: how soon something happens.
fn urgency(round: &Round) -> f32 {
    if round.of > 0.0 { (1.0 - round.left / round.of).clamp(0.0, 1.0) } else { 0.35 }
}

/// Jumps to 1 with every beat of the heart and falls to 0. Beats faster when it gets close.
#[derive(Resource, Default)]
struct Beat(f32);

fn beat(time: Res<Time>, round: Res<Round>, mut beat: ResMut<Beat>, mut at: Local<f32>) {
    *at = (*at + time.delta_secs() * (1.1 + 5.5 * urgency(&round).powi(2))).fract();
    beat.0 = (1.0 - *at).powi(3);
}

/// "Go" stands in the middle at first.
fn after_go(party: &Party, seats: &Query<&Seat>) -> bool {
    matches!(party.phase, Phase::Racing(_)) && seats.iter().any(|s| s.race.time() >= 900)
}

fn tick(
    party: Res<Party>,
    round: Res<Round>,
    seats: Query<&Seat>,
    mut boxes: Query<&mut Visibility, With<ClockBox>>,
    mut words: Query<(&mut Text, &mut TextColor, &mut UiTransform), With<ClockWords>>,
) {
    let left = if round.mode == Mode::Last { round.left } else { round.ends }.max(0.0);
    let show = after_go(&party, &seats) && (round.mode != Mode::Relay || left < 10.0);
    for mut visible in &mut boxes {
        visible.set_if_neq(if show { Visibility::Inherited } else { Visibility::Hidden });
    }
    let whole = left.ceil();
    let soon = whole <= if round.mode == Mode::Last { 3.0 } else { 5.0 };
    for (mut text, mut color, mut transform) in &mut words {
        text.set_if_neq(Text(format!("{whole:.0}")));
        color.0 = if soon { round.mode.color() } else { INK };
        transform.scale = Vec2::splat(if soon { 1.0 + 0.5 * (left + 1.0 - whole).powi(4) } else { 1.0 });
    }
}

fn sign(party: Res<Party>, round: Res<Round>, beat: Res<Beat>, seats: Query<&Seat>, mut signs: Query<(&mut Visibility, &mut UiTransform), With<Sign>>) {
    for (mut visible, mut transform) in &mut signs {
        let show = round.holder.is_some() && after_go(&party, &seats);
        visible.set_if_neq(if show { Visibility::Inherited } else { Visibility::Hidden });
        transform.scale = Vec2::splat(0.94 + (0.12 + 0.24 * urgency(&round)) * beat.0);
    }
}
