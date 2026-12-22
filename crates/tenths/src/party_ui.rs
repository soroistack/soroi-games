//! What the big screen says while players join and race together.

use bevy::asset::RenderAssetUsages;
use bevy::camera::{CameraOutputMode, visibility::RenderLayers};
use bevy::image::ImageSampler;
use bevy::prelude::*;
use bevy::render::render_resource::{BlendState, Extent3d, TextureDimension, TextureFormat};
use tenths_sim::Event;

use crate::camera::Eye;
use crate::game::{Happened, Screen, Seat, Seen};
use crate::hud::{DIM, FASTER, Fonts, INK, SLOWER, dot, keys, night};
use crate::library::{Library, clock, delta};
use crate::party::{PLAYERS, Party, Phase, place};
use crate::qr;

pub struct PartyUiPlugin;

impl Plugin for PartyUiPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(OnEnter(Screen::Party), spawn_overlay)
            .add_systems(OnExit(Screen::Party), clear::<Overlay>)
            .add_systems(OnExit(Screen::Party), clear::<View>)
            .add_systems(OnExit(Screen::Lobby), clear::<Lobby>)
            .add_systems(
                Update,
                (
                    lobby.run_if(in_state(Screen::Lobby)),
                    (spawn_views, views, splits, tags, call_out, standings, results).chain().run_if(in_state(Screen::Party)),
                ),
            );
    }
}

fn clear<T: Component>(mut commands: Commands, all: Query<Entity, With<T>>) {
    for e in &all {
        commands.entity(e).despawn();
    }
}

fn gap(size: f32) -> Node {
    Node { width: px(size), height: px(size), ..default() }
}

fn row(space: f32) -> Node {
    Node { align_items: AlignItems::Center, column_gap: px(space), ..default() }
}

#[derive(Component)]
struct Lobby;

fn lobby(
    mut commands: Commands,
    old: Query<Entity, With<Lobby>>,
    fonts: Res<Fonts>,
    library: Res<Library>,
    party: Res<Party>,
    mut images: ResMut<Assets<Image>>,
    mut picture: Local<(String, Handle<Image>)>,
    mut was: Local<String>,
) {
    let track = library.current().map_or("Laying today's track", |e| &e.track.name);
    let names = party.players.iter().map(|p| p.as_ref().map(|p| (&p.name, p.points)));
    let now = format!("{track} {} {:?}", party.address(), names.collect::<Vec<_>>());
    if *was == now && !old.is_empty() {
        return;
    }
    *was = now;
    if picture.0 != party.address() {
        *picture = (party.address().into(), images.add(code_image(party.address())));
    }
    for e in &old {
        commands.entity(e).despawn();
    }
    commands
        .spawn((
            Lobby,
            Node {
                position_type: PositionType::Absolute,
                width: percent(100),
                height: percent(100),
                flex_direction: FlexDirection::Column,
                justify_content: JustifyContent::Center,
                align_items: AlignItems::Start,
                padding: UiRect::left(px(84)),
                ..default()
            },
            BackgroundGradient::from(LinearGradient::to_right(vec![
                ColorStop::percent(night(0.90), 0),
                ColorStop::percent(night(0.82), 48),
                ColorStop::percent(night(0.0), 76),
            ])),
        ))
        .with_children(|p| {
            p.spawn(fonts.strong("Race together", 72.0, INK));
            p.spawn(gap(26.0));
            p.spawn(row(34.0)).with_children(|p| {
                p.spawn((
                    Node { width: px(270), height: px(270), border_radius: BorderRadius::all(px(10)), ..default() },
                    ImageNode::new(picture.1.clone()),
                ));
                p.spawn(Node { flex_direction: FlexDirection::Column, row_gap: px(6), ..default() }).with_children(|p| {
                    p.spawn(fonts.strong("Scan with your phone", 32.0, INK));
                    p.spawn(fonts.label("It becomes your steering wheel. No app needed.", 19.0, DIM));
                    p.spawn(gap(10.0));
                    p.spawn(fonts.label("On the same Wi-Fi, or type", 19.0, DIM));
                    p.spawn(fonts.number(party.address().trim_start_matches("http://"), 26.0, INK));
                });
            });
            p.spawn(gap(30.0));
            for (player, color) in party.players.iter().zip(PLAYERS) {
                p.spawn(Node { height: px(42), width: px(430), ..row(14.0) }).with_children(|p| {
                    let (color, ink) = if player.is_some() { (color, INK) } else { (color.with_alpha(0.25), DIM) };
                    p.spawn(dot(color, 22.0));
                    p.spawn((
                        Node { flex_grow: 1.0, ..default() },
                        fonts.strong(player.as_ref().map_or("Free", |p| &p.name), 25.0, ink),
                    ));
                    if let Some(player) = player.as_ref().filter(|p| p.points > 0) {
                        p.spawn(fonts.number(format!("{} points", player.points), 20.0, DIM));
                    }
                });
            }
            p.spawn(gap(24.0));
            p.spawn(Node { align_items: AlignItems::Baseline, ..row(12.0) }).with_children(|p| {
                p.spawn(fonts.label("First track", 25.0, DIM));
                p.spawn(fonts.strong(track, 25.0, INK));
            });
            p.spawn(gap(22.0));
            p.spawn(keys(
                &fonts,
                if party.has_keys() {
                    &[("Enter", "start"), ("Up Down", "track"), ("K", "leave the keyboard"), ("Esc", "back")]
                } else {
                    &[("Enter", "start"), ("Up Down", "track"), ("K", "play with the keyboard too"), ("Esc", "back")]
                },
            ));
        });
}

/// The code with the light border it needs around it, one pixel for each square.
fn code_image(text: &str) -> Image {
    let size = qr::SIZE + 8;
    let mut pixels = vec![255u8; size * size * 4];
    for (y, line) in qr::code(text).iter().enumerate() {
        for x in (0..qr::SIZE).filter(|&x| line[x]) {
            let at = ((y + 4) * size + x + 4) * 4;
            pixels[at..at + 3].copy_from_slice(&[8, 20, 30]);
        }
    }
    let extent = Extent3d { width: size as u32, height: size as u32, depth_or_array_layers: 1 };
    let mut image = Image::new(extent, TextureDimension::D2, pixels, TextureFormat::Rgba8UnormSrgb, RenderAssetUsages::RENDER_WORLD);
    image.sampler = ImageSampler::nearest();
    image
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

#[derive(Component)]
struct ResultPanel;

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
        Node { left: percent(50), top: percent(50), width: percent(50), height: percent(50), row_gap: px(12), ..full.clone() },
    ));
    commands.spawn((Overlay, UiTargetCamera(camera), ResultPanel, Visibility::Hidden, full, BackgroundColor(night(0.88))));
}

/// The words in one player's view.
#[derive(Component)]
struct View;

#[derive(Component, Clone, Copy, PartialEq)]
enum Says {
    Place,
    Speed,
    Clock,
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

fn spawn_views(
    mut commands: Commands,
    old: Query<Entity, With<View>>,
    eyes: Query<(Entity, &Eye)>,
    fonts: Res<Fonts>,
    party: Res<Party>,
    mut was: Local<u32>,
) {
    if (*was == party.round && !old.is_empty()) || eyes.iter().len() != party.racers.len() {
        return;
    }
    *was = party.round;
    for e in &old {
        commands.entity(e).despawn();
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
        commands
            .spawn((
                View,
                to.clone(),
                Node {
                    flex_direction: FlexDirection::Row,
                    column_gap: px(14.0 * k),
                    padding: UiRect::axes(px(16.0 * k), px(8.0 * k)),
                    border_radius: BorderRadius::all(px(8)),
                    ..corner(px(20.0 * k), auto(), px(18.0 * k), auto(), AlignItems::Center)
                },
                BackgroundColor(night(0.62)),
            ))
            .with_children(|p| {
                p.spawn(dot(PLAYERS[me], 24.0 * k));
                p.spawn(fonts.strong(name(me), 32.0 * k, INK));
                p.spawn((In(eye.0), Says::Place, fonts.strong("", 32.0 * k, FASTER)));
            });
        commands.spawn((View, to.clone(), corner(auto(), px(28.0 * k), auto(), px(20.0 * k), AlignItems::End))).with_children(|p| {
            p.spawn(Node { align_items: AlignItems::Baseline, ..row(8.0 * k) }).with_children(|p| {
                p.spawn((In(eye.0), Says::Speed, fonts.number("0", 52.0 * k, INK)));
                p.spawn(fonts.label("km/h", 19.0 * k, DIM));
            });
        });
        // With two views the car stands where the clock would be.
        let clock = if party.racers.len() == 2 {
            corner(px(28.0 * k), auto(), auto(), px(20.0 * k), AlignItems::Start)
        } else {
            corner(px(0), px(0), auto(), px(18.0 * k), AlignItems::Center)
        };
        commands.spawn((View, to.clone(), clock)).with_children(|p| {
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
                Node { position_type: PositionType::Absolute, ..default() },
                Visibility::Hidden,
                fonts.strong(name(other), 24.0 * k, PLAYERS[other].mix(&Color::WHITE, 0.6)),
            ));
        }
    }
}

fn views(seats: Query<(&Seat, &Seen)>, party: Res<Party>, mut texts: Query<(&In, &Says, &mut Text)>) {
    for (view, says, mut text) in &mut texts {
        let Some((seat, seen)) = seats.iter().find(|(s, _)| s.no == view.0) else { continue };
        let words = match says {
            Says::Place if party.racers.len() < 2 || matches!(party.phase, Phase::Countdown(_)) => String::new(),
            Says::Place => party.order.iter().position(|&n| n == view.0).map_or(String::new(), |n| place(n).into()),
            Says::Speed => format!("{:.0}", seen.speed * 3.6),
            Says::Clock => clock(seat.race.time()),
        };
        text.set_if_neq(Text(words));
    }
}

/// How far behind the first one you came through a checkpoint. The first one sees the time.
fn splits(
    time: Res<Time>,
    party: Res<Party>,
    seats: Query<&Seat>,
    mut happened: MessageReader<Happened>,
    mut texts: Query<(&In, &mut Split, &mut Text, &mut TextColor)>,
) {
    let happened: Vec<Happened> = happened.read().copied().collect();
    for (view, mut split, mut text, mut color) in &mut texts {
        for Happened(_, event) in happened.iter().filter(|h| h.0 == view.0) {
            let (words, ink) = match *event {
                Event::Checkpoint(i, at) => {
                    let best = seats.iter().filter_map(|s| s.race.splits.get(i)).min().copied().unwrap_or(at);
                    if at <= best {
                        (clock(at), FASTER)
                    } else {
                        (delta(at as i64 - best as i64), SLOWER)
                    }
                }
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
    mut tags: Query<(&Tag, &ComputedNode, &mut Node, &mut Visibility)>,
) {
    for (tag, size, mut node, mut visible) in &mut tags {
        let at = (|| {
            let (_, camera, view) = eyes.iter().find(|(e, ..)| e.0 == tag.view)?;
            let (_, seen) = seats.iter().find(|(s, _)| s.no == tag.seat)?;
            let head = seen.pos + Vec3::Y * 1.0;
            let far = head.distance(view.translation);
            let at = camera.world_to_viewport(&GlobalTransform::from(*view), head).ok()? - camera.logical_viewport_rect()?.min;
            (7.0..170.0).contains(&far).then_some(at / scale.0)
        })();
        visible.set_if_neq(if at.is_some() && party.phase != Phase::Results { Visibility::Inherited } else { Visibility::Hidden });
        if let Some(at) = at {
            let size = size.size() * size.inverse_scale_factor() / scale.0;
            node.left = px(at.x - size.x / 2.0);
            node.top = px(at.y - size.y);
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

fn results(
    mut commands: Commands,
    fonts: Res<Fonts>,
    party: Res<Party>,
    library: Res<Library>,
    panel: Single<(Entity, &mut Visibility), With<ResultPanel>>,
    mut others: Query<&mut Visibility, (Or<(With<View>, With<Standings>)>, Without<ResultPanel>, Without<Tag>)>,
) {
    let (panel, mut visible) = panel.into_inner();
    let want = if party.phase == Phase::Results { Visibility::Inherited } else { Visibility::Hidden };
    if *visible == want {
        return;
    }
    *visible = want;
    for mut other in &mut others {
        *other = if party.phase == Phase::Results { Visibility::Hidden } else { Visibility::Inherited };
    }
    commands.entity(panel).despawn_children();
    let best = party.results.first().and_then(|r| r.time);
    commands.entity(panel).with_children(|p| {
        p.spawn(fonts.strong(library.current().map_or("", |e| &e.track.name), 60.0, INK));
        p.spawn(gap(26.0));
        for line in &party.results {
            let Some(player) = &party.players[line.player] else { continue };
            p.spawn(Node { height: px(58), ..row(18.0) }).with_children(|p| {
                let cell = |width: f32| Node { width: px(width), justify_content: JustifyContent::End, ..default() };
                p.spawn(dot(PLAYERS[line.player], 26.0));
                p.spawn((Node { width: px(210), ..default() }, fonts.strong(&player.name, 32.0, INK)));
                p.spawn(cell(170.0)).with_child(fonts.number(line.time.map_or("Not in".into(), clock), 32.0, INK));
                let behind = line.time.zip(best).filter(|(t, b)| t > b).map(|(t, b)| delta(t as i64 - b as i64));
                p.spawn(cell(130.0)).with_child(fonts.number(behind.unwrap_or_default(), 24.0, SLOWER));
                p.spawn(cell(90.0)).with_child(fonts.number(format!("+{}", line.points), 24.0, FASTER));
                p.spawn(cell(150.0)).with_child(fonts.number(format!("{} points", player.points), 24.0, DIM));
            });
        }
        p.spawn(gap(28.0));
        p.spawn(keys(&fonts, &[("Enter", "next track"), ("R", "same track again"), ("Esc", "players")]));
    });
}
