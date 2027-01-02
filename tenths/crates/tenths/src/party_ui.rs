//! What the big screen says while players race together.

use bevy::camera::{CameraOutputMode, visibility::RenderLayers};
use bevy::prelude::*;
use bevy::render::render_resource::BlendState;
use tenths_sim::Event;

use crate::camera::Eye;
use crate::game::{Happened, Screen, Seat, Seen, lap_of};
use crate::hud::{FASTER, Fonts, INK, SLOWER, dot, night};
use crate::library::{Library, clock, delta};
use crate::modes::{Mode, Round};
use crate::party::{PLAYERS, Party, Phase, place};

pub struct PartyUiPlugin;

impl Plugin for PartyUiPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(OnEnter(Screen::Party), spawn_overlay)
            .add_systems(OnExit(Screen::Party), clear::<Overlay>)
            .add_systems(OnExit(Screen::Party), clear::<View>)
            .add_systems(
                Update,
                (spawn_views, views, splits, tags, call_out, standings, step_aside).chain().run_if(in_state(Screen::Party)),
            );
    }
}

pub(crate) fn clear<T: Component>(mut commands: Commands, all: Query<Entity, With<T>>) {
    for e in &all {
        commands.entity(e).despawn();
    }
}

pub(crate) fn gap(size: f32) -> Node {
    Node { width: px(size), height: px(size), ..default() }
}

pub(crate) fn row(space: f32) -> Node {
    Node { align_items: AlignItems::Center, column_gap: px(space), ..default() }
}

/// A camera that sees nothing but the words over all views.
#[derive(Component)]
struct Overlay;

#[derive(Component)]
struct CallOut;

#[derive(Component)]
struct Hurry;

#[derive(Component)]
struct Standings;

fn spawn_overlay(mut commands: Commands, fonts: Res<Fonts>) {
    let camera = commands
        .spawn((
            Overlay,
            Camera2d,
            Camera {
                order: 10,
                clear_color: ClearColorConfig::Custom(Color::NONE),
                output_mode: CameraOutputMode::Write {
                    blend_state: Some(BlendState::PREMULTIPLIED_ALPHA_BLENDING),
                    clear_color: ClearColorConfig::None,
                },
                ..default()
            },
            Msaa::Off,
            RenderLayers::none(),
        ))
        .id();
    let full = Node {
        position_type: PositionType::Absolute,
        width: percent(100),
        height: percent(100),
        flex_direction: FlexDirection::Column,
        justify_content: JustifyContent::Center,
        align_items: AlignItems::Center,
        ..default()
    };
    commands.spawn((Overlay, UiTargetCamera(camera), full.clone())).with_children(|p| {
        p.spawn((CallOut, fonts.strong("", 150.0, INK)));
        p.spawn((Hurry, fonts.strong("", 30.0, INK)));
    });
    commands.spawn((
        Overlay,
        UiTargetCamera(camera),
        Standings,
        Node { left: percent(50), top: percent(50), width: percent(50), height: percent(50), row_gap: px(12), ..full },
    ));
}

/// The words in one player's view.
#[derive(Component)]
struct View;

#[derive(Component, Clone, Copy, PartialEq)]
enum Says {
    Place,
    Speed,
    Clock,
    Lap,
}

/// Belongs to the view with this number.
#[derive(Component)]
struct In(usize);

#[derive(Component)]
struct Split {
    left: f32,
}

/// The name over somebody else's car.
#[derive(Component)]
struct Tag {
    view: usize,
    seat: usize,
}

/// With four views the words keep to the outer corners, so the middle is free for the clock of the game.
pub(crate) fn right_side(views: usize, seat: usize) -> bool {
    views > 2 && seat % 2 == 1
}

fn spawn_views(
    mut commands: Commands,
    old: Query<Entity, With<View>>,
    eyes: Query<(Entity, &Eye)>,
    fonts: Res<Fonts>,
    party: Res<Party>,
    round: Res<Round>,
    mut was: Local<u32>,
) {
    if (*was == party.round && !old.is_empty()) || eyes.iter().len() != party.racers.len() {
        return;
    }
    *was = party.round;
    for e in &old {
        commands.entity(e).despawn();
    }
    // One car for all has its own words.
    if round.mode == Mode::Relay {
        return;
    }
    let k = match party.racers.len() {
        1 => 1.0,
        2 => 0.82,
        _ => 0.7,
    };
    let corner = |left: Val, right: Val, top: Val, bottom: Val, align: AlignItems| Node {
        position_type: PositionType::Absolute,
        left,
        right,
        top,
        bottom,
        flex_direction: FlexDirection::Column,
        align_items: align,
        ..default()
    };
    let name = |i: usize| party.players[i].as_ref().map_or("", |p| &p.name);
    for (camera, eye) in &eyes {
        let to = UiTargetCamera(camera);
        let me = party.racers[eye.0];
        let right = right_side(party.racers.len(), eye.0);
        let side = |space: f32| if right { (auto(), px(space * k)) } else { (px(space * k), auto()) };
        let (name_left, name_right) = side(20.0);
        let (speed_left, speed_right) = if party.racers.len() > 2 { side(28.0) } else { (auto(), px(28.0 * k)) };
        commands
            .spawn((
                View,
                to.clone(),
                Node {
                    flex_direction: FlexDirection::Row,
                    column_gap: px(14.0 * k),
                    padding: UiRect::axes(px(16.0 * k), px(8.0 * k)),
                    border_radius: BorderRadius::all(px(8)),
                    ..corner(name_left, name_right, px(18.0 * k), auto(), AlignItems::Center)
                },
                BackgroundColor(night(0.62)),
            ))
            .with_children(|p| {
                p.spawn(dot(PLAYERS[me], 24.0 * k));
                p.spawn(fonts.strong(name(me), 32.0 * k, INK));
                p.spawn((In(eye.0), Says::Place, fonts.strong("", 32.0 * k, FASTER)));
            });
        // Numbers stand on the same dark plate as the name, so snow and sand never swallow them.
        let plate = |mut node: Node| {
            node.padding = UiRect::axes(px(14.0 * k), px(2.0 * k));
            node.border_radius = BorderRadius::all(px(8));
            (node, BackgroundColor(night(0.62)))
        };
        commands.spawn((View, to.clone(), plate(corner(speed_left, speed_right, auto(), px(20.0 * k), AlignItems::End)))).with_children(|p| {
            p.spawn(Node { align_items: AlignItems::Baseline, ..row(8.0 * k) }).with_children(|p| {
                p.spawn((In(eye.0), Says::Speed, fonts.number("0", 52.0 * k, INK)));
                p.spawn(fonts.label("km/h", 22.0 * k, INK));
            });
        });
        // With two views the car stands where the clock would be.
        let clock = if party.racers.len() == 2 {
            corner(px(28.0 * k), auto(), auto(), px(20.0 * k), AlignItems::Start)
        } else {
            corner(px(0), px(0), auto(), px(18.0 * k), AlignItems::Center)
        };
        let clock = if round.mode == Mode::Race { plate(clock) } else { (clock, BackgroundColor(Color::NONE)) };
        commands.spawn((View, to.clone(), clock)).with_children(|p| {
            p.spawn((In(eye.0), Says::Lap, fonts.strong("", 28.0 * k, INK)));
            p.spawn((In(eye.0), Says::Clock, fonts.number("", 52.0 * k, INK)));
        });
        commands.spawn((View, to.clone(), corner(px(0), px(0), percent(17), auto(), AlignItems::Center))).with_children(|p| {
            p.spawn((In(eye.0), Split { left: 0.0 }, fonts.number("", 38.0 * k, INK)));
        });
        for (seat, &other) in party.racers.iter().enumerate().filter(|(seat, _)| *seat != eye.0) {
            commands.spawn((
                View,
                to.clone(),
                Tag { view: eye.0, seat },
                Node { position_type: PositionType::Absolute, padding: UiRect::axes(px(7), px(0)), border_radius: BorderRadius::all(px(6)), ..default() },
                BackgroundColor(night(0.55)),
                Visibility::Hidden,
                fonts.strong(name(other), 24.0 * k, PLAYERS[other].mix(&Color::WHITE, 0.6)),
            ));
        }
    }
}

fn views(seats: Query<(&Seat, &Seen)>, library: Res<Library>, party: Res<Party>, round: Res<Round>, mut texts: Query<(&In, &Says, &mut Text, &mut TextColor)>) {
    for (view, says, mut text, mut color) in &mut texts {
        if *says == Says::Place {
            // Only the first one is green.
            color.set_if_neq(TextColor(if party.order.first() == Some(&view.0) { FASTER } else { INK }));
        }
        let Some((seat, seen)) = seats.iter().find(|(s, _)| s.no == view.0) else { continue };
        let away = party.players[party.racers[view.0]].as_ref().is_some_and(|p| !p.here());
        let words = match says {
            Says::Place if away => "Not connected".into(),
            Says::Place | Says::Clock if round.mode != Mode::Race => String::new(),
            Says::Place if party.racers.len() < 2 || matches!(party.phase, Phase::Countdown(_)) => String::new(),
            Says::Place => party.order.iter().position(|&n| n == view.0).map_or(String::new(), |n| place(n).into()),
            Says::Speed => format!("{:.0}", seen.speed * 3.6),
            Says::Clock => clock(seat.race.time()),
            Says::Lap => {
                let lap = library.current().and_then(|e| Some((lap_of(&seat.race, &e.track)?.0, e.track.laps)));
                lap.map_or(String::new(), |(lap, laps)| format!("Lap {lap} of {laps}"))
            }
        };
        text.set_if_neq(Text(words));
    }
}

/// How far behind the first one you came through a checkpoint. The first one sees the time.
fn splits(
    time: Res<Time>,
    party: Res<Party>,
    library: Res<Library>,
    round: Res<Round>,
    seats: Query<&Seat>,
    mut happened: MessageReader<Happened>,
    mut texts: Query<(&In, &mut Split, &mut Text, &mut TextColor)>,
) {
    let happened: Vec<Happened> = happened.read().copied().collect();
    for (view, mut split, mut text, mut color) in &mut texts {
        for Happened(_, event) in happened.iter().filter(|h| h.0 == view.0 && round.mode == Mode::Race) {
            let (words, ink) = match *event {
                Event::Checkpoint(i, at) => {
                    let best = seats.iter().filter_map(|s| s.race.splits.get(i)).min().copied().unwrap_or(at);
                    if at <= best {
                        (clock(at), FASTER)
                    } else {
                        (delta(at as i64 - best as i64), SLOWER)
                    }
                }
                // Beside the gap that came with the same line.
                Event::Lap(lap, _) if library.current().is_some_and(|e| lap + 2 == e.track.laps) => (format!("Last lap   {}", text.0), color.0),
                Event::Finish(_) if party.racers.len() > 1 => ("Finished".into(), INK),
                Event::Missed => ("Missed a checkpoint".into(), SLOWER),
                _ => continue,
            };
            text.0 = words;
            color.0 = ink;
            split.left = if matches!(event, Event::Finish(_)) { 99.0 } else { 2.2 };
        }
        split.left -= time.delta_secs();
        if split.left < 0.0 && !text.0.is_empty() {
            text.0.clear();
        }
    }
}

fn tags(
    eyes: Query<(&Eye, &Camera, &Transform)>,
    seats: Query<(&Seat, &Seen)>,
    scale: Res<UiScale>,
    party: Res<Party>,
    round: Res<Round>,
    mut tags: Query<(&Tag, &ComputedNode, &mut Node, &mut Visibility)>,
) {
    let mut taken: Vec<(usize, Vec2, Vec2)> = Vec::new();
    for (tag, size, mut node, mut visible) in &mut tags {
        let at = (|| {
            let (_, camera, view) = eyes.iter().find(|(e, ..)| e.0 == tag.view)?;
            let (_, seen) = seats.iter().find(|(s, _)| s.no == tag.seat)?;
            let head = seen.pos + Vec3::Y * 1.0;
            let far = head.distance(view.translation);
            let at = camera.world_to_viewport(&GlobalTransform::from(*view), head).ok()? - camera.logical_viewport_rect()?.min;
            (7.0..170.0).contains(&far).then_some(at / scale.0)
        })();
        visible.set_if_neq(if at.is_some() && party.phase != Phase::Results && !round.is_out(tag.seat) { Visibility::Inherited } else { Visibility::Hidden });
        if let Some(at) = at {
            let size = size.size() * size.inverse_scale_factor() / scale.0;
            let mut at = at - Vec2::new(size.x / 2.0, size.y);
            // Names of cars that drive close together stand in a pile.
            while let Some((_, other, _)) = taken.iter().find(|(view, o, wide)| *view == tag.view && o.x < at.x + size.x && at.x < o.x + wide.x && (o.y - at.y).abs() < size.y) {
                at.y = other.y - size.y - 2.0;
            }
            taken.push((tag.view, at, size));
            node.left = px(at.x);
            node.top = px(at.y);
        }
    }
}

fn call_out(
    party: Res<Party>,
    seats: Query<&Seat>,
    mut call: Single<&mut Text, (With<CallOut>, Without<Hurry>)>,
    mut hurry: Single<&mut Text, (With<Hurry>, Without<CallOut>)>,
) {
    let run = seats.iter().map(|s| s.race.time()).max().unwrap_or(0);
    let some_drive = seats.iter().any(|s| s.race.finished.is_none());
    call.set_if_neq(Text(match party.phase {
        Phase::Countdown(_) => party.counting().map_or(String::new(), |n| n.max(1).to_string()),
        Phase::Racing(_) if run < 900 => "Go".into(),
        _ => String::new(),
    }));
    hurry.set_if_neq(Text(match party.phase {
        Phase::Racing(Some(left)) if some_drive => format!("{} seconds left", left.ceil()),
        _ => String::new(),
    }));
}

/// With three players the last quarter shows who leads.
fn standings(
    mut commands: Commands,
    fonts: Res<Fonts>,
    party: Res<Party>,
    panel: Single<Entity, With<Standings>>,
    mut was: Local<(u32, Vec<usize>)>,
) {
    if was.0 == party.round && was.1 == party.order {
        return;
    }
    *was = (party.round, party.order.clone());
    commands.entity(*panel).despawn_children();
    if party.racers.len() != 3 {
        return;
    }
    commands.entity(*panel).with_children(|p| {
        for (n, &view) in party.order.iter().enumerate() {
            let player = party.racers[view];
            p.spawn(Node { width: px(260), ..row(16.0) }).with_children(|p| {
                p.spawn(fonts.strong(place(n), 30.0, PLAYERS[player]));
                p.spawn(fonts.strong(party.players[player].as_ref().map_or("", |p| &p.name), 30.0, INK));
            });
        }
    });
}

/// The views make room for the page after the round.
fn step_aside(party: Res<Party>, mut others: Query<&mut Visibility, (Or<(With<View>, With<Standings>)>, Without<Tag>)>) {
    let over = party.phase == Phase::Results;
    for mut other in &mut others {
        other.set_if_neq(if over { Visibility::Hidden } else { Visibility::Inherited });
    }
}
