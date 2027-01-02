//! The cars you race against alone: your best run, the medals and your last tries. Each has its own colour and look, and a
//! name over it. With more than one there is a short list of who is where.

use bevy::prelude::*;
use std::sync::Arc;

use crate::camera::Eye;
use crate::car_view::Phantom;
use crate::controls::Page;
use crate::game::{Drive, GhostOf, Screen, Seat, Seen};
use crate::hud::{FASTER, Fonts, INK, SLOWER, corner_shade, dot, night};
use crate::library::{Entry, Library, Medal, Trace, way_in};
use crate::pause::{Pause, stopped};
use crate::replay::Reel;
use crate::school::{School, Stage};
use crate::shape::rgb;
use crate::shot::Shot;

pub struct GhostsPlugin;

impl Plugin for GhostsPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Standing>()
            .add_systems(Startup, spawn_tags)
            .add_systems(OnEnter(Screen::Race), spawn_list)
            .add_systems(OnExit(Screen::Race), clear_list)
            .add_systems(Update, (ask.run_if(in_state(Screen::Race)), compare, (list.run_if(in_state(Screen::Race)), tags)).chain());
    }
}

/// The most ghosts at once: your best, four medals, three tries, a friend and your best parts.
pub const GHOSTS: usize = 10;

/// How a ghost is drawn.
#[derive(Clone, Copy, PartialEq)]
pub enum Look {
    /// A shell of light with fine lines that wander over it.
    Light = 0,
    /// Tinted glass, brighter where it turns away.
    Glass = 1,
    /// Only stripes.
    Stripes = 2,
}

#[derive(Clone)]
pub struct Ghost {
    pub name: String,
    pub trace: Arc<Trace>,
    pub color: LinearRgba,
    pub ink: Color,
    pub look: Look,
    /// Its place among the ghosts, the same as long as you race.
    pub slot: usize,
}

fn best(entry: &Entry) -> Option<Ghost> {
    entry.best.as_ref().map(|trace| Ghost {
        name: "Your best".into(),
        trace: trace.clone(),
        color: rgb(0.35, 0.80, 1.0),
        ink: Color::srgb(0.52, 0.86, 1.0),
        look: Look::Light,
        slot: 0,
    })
}

/// The quickest drive of each part, one after the other.
fn together(entry: &Entry) -> Option<Ghost> {
    entry.together.as_ref().map(|trace| Ghost {
        name: "Your best parts".into(),
        trace: trace.clone(),
        color: rgb(0.62, 0.92, 0.30),
        ink: Color::srgb(0.78, 0.96, 0.52),
        look: Look::Light,
        slot: 9,
    })
}

/// What your gap is measured against: the first ghost, and in practice your best parts.
pub fn target(drive: &Drive, entry: &Entry) -> Option<Ghost> {
    if drive.drill.on() {
        return together(entry).or_else(|| best(entry));
    }
    company(drive.ghost, entry).into_iter().next()
}

fn medal(entry: &Entry, medal: Medal) -> Option<Ghost> {
    let name = match medal {
        Medal::Bronze => "Bronze",
        Medal::Silver => "Silver",
        Medal::Gold => "Gold",
        Medal::Apex => "Apex",
    };
    let trace = entry.medals.as_ref()?[medal as usize].clone();
    let color = medal.color();
    Some(Ghost { name: name.into(), trace, color: color.to_linear(), ink: color, look: Look::Glass, slot: 1 + medal as usize })
}

/// The car to follow in a lesson.
fn teacher(entry: &Entry) -> Ghost {
    Ghost { name: "Teacher".into(), trace: entry.pilot.clone(), color: rgb(1.0, 0.72, 0.26), ink: Color::srgb(1.0, 0.82, 0.46), look: Look::Light, slot: 8 }
}

/// The ghosts that drive along. The first one is the one your splits are measured against.
pub fn company(of: GhostOf, entry: &Entry) -> Vec<Ghost> {
    let mut all: Vec<Ghost> = Vec::new();
    if of == GhostOf::Nobody {
        return all;
    }
    if of == GhostOf::Parts {
        all.extend(together(entry).or_else(|| best(entry)));
        return all;
    }
    let time = entry.best.as_ref().map(|b| b.run.time);
    let next = entry.next_medal(time);
    // One car to chase is enough: the next medal, or yourself once you have them all.
    if of == GhostOf::Goal {
        all.extend(next.and_then(|m| medal(entry, m)).or_else(|| best(entry)));
        return all;
    }
    all.extend(best(entry));
    if of == GhostOf::All {
        // The next goal first, for the splits of a first run.
        all.extend(next.into_iter().chain(entry.goals().iter().copied().filter(|m| Some(*m) != next)).filter_map(|m| medal(entry, m)));
    } else if time.is_none() {
        all.extend(next.and_then(|m| medal(entry, m)));
    }
    for (i, trace) in entry.tries.iter().enumerate() {
        if entry.best.as_ref().is_some_and(|b| Arc::ptr_eq(b, trace)) {
            continue;
        }
        let faint = 1.0 - i as f32 * 0.22;
        all.push(Ghost {
            name: ["Last run", "2 runs ago", "3 runs ago"][i].into(),
            trace: trace.clone(),
            color: rgb(0.95, 0.46, 0.80) * faint,
            ink: Color::srgb(0.98, 0.62, 0.86).mix(&INK, 0.25 * i as f32),
            look: Look::Stripes,
            slot: 5 + i,
        });
    }
    all
}

/// One ghost against you right now.
pub struct Rival {
    pub ghost: Ghost,
    /// Seconds you are behind it at this place of the road. None when it never got here.
    pub gap: Option<f32>,
}

#[derive(Resource, Default)]
pub struct Standing {
    pub rivals: Vec<Rival>,
    /// The name of what the big gap is measured against, and the seconds you are behind it.
    pub target: Option<(String, f32)>,
    /// How far along the road you are, and which run and track that belongs to.
    way: f32,
}

fn ask(mut library: ResMut<Library>, shot: Option<Res<Shot>>) {
    library.bypass_change_detection().ask_medals(shot.is_some());
}

/// How long the race in view has been going on, in seconds.
fn seconds(seat: &Seat, drive: &Drive, reel: Option<&Reel>) -> f32 {
    match reel {
        Some(reel) => reel.seconds(),
        None => ((seat.race.ticks as f64 - 2.0) / tenths_sim::car::HZ as f64 + drive.left_over).max(0.0) as f32,
    }
}

fn compare(
    screen: Res<State<Screen>>,
    drive: Option<Res<Drive>>,
    library: Res<Library>,
    reel: Option<Res<Reel>>,
    seats: Query<(&Seat, &Seen)>,
    school: Option<Res<School>>,
    mut standing: ResMut<Standing>,
    mut phantoms: Query<(&mut Phantom, &mut Transform)>,
) {
    standing.rivals.clear();
    standing.target = None;
    let watching = *screen.get() == Screen::Replay;
    let (Some(drive), Ok((seat, seen))) = (drive, seats.single()) else { return };
    let taught = *screen.get() == Screen::Lesson && school.is_some_and(|s| s.stage == Stage::Drive);
    let Some(entry) = library.entries[drive.index].as_ref().filter(|_| watching || taught || *screen.get() == Screen::Race) else {
        phantoms.iter_mut().for_each(|(mut p, _)| p.alpha = 0.0);
        return;
    };
    let reel = reel.as_deref().filter(|_| watching);
    let now = seconds(seat, &drive, reel);
    let (near, lap) = match reel {
        Some(reel) => (reel.film.way(reel.step()), reel.film.lap(reel.step() as usize)),
        None => (standing.way, seat.race.splits.len() / entry.track.gates.len()),
    };
    standing.way = match drive.drill.held().filter(|_| !watching) {
        Some(way) => way,
        None if now <= 0.0 => entry.track.start.node as f32,
        None => way_in(&entry.track, seen.pos, near, lap),
    };
    let at = standing.way;
    let over = seat.race.finished.is_some() && !watching;
    let mut ghosts = if taught && !over { vec![teacher(entry)] } else { company(if over || drive.show > 0.0 { GhostOf::Nobody } else { drive.ghost }, entry) };
    // The teacher drives a little ahead and waits for you.
    let moment = if taught { (now + 0.9).min(entry.pilot.reached(at).unwrap_or(now) + 1.5) } else { now };
    if let Some(reel) = reel {
        ghosts.retain(|g| !Arc::ptr_eq(&g.trace, &reel.trace));
    }
    // In practice everybody starts beside you.
    let late = |trace: &Trace| if watching { 0.0 } else { drive.drill.late(trace) };
    for (mut phantom, mut place) in &mut phantoms {
        phantom.alpha = 0.0;
        let Some(ghost) = ghosts.iter().find(|g| g.slot == phantom.slot) else { continue };
        let Some(pose) = ghost.trace.at(moment - late(&ghost.trace)) else { continue };
        *place = Transform::from_translation(pose.pos).with_rotation(pose.rot);
        phantom.steer = pose.steer;
        phantom.color = ghost.color;
        phantom.look = ghost.look;
        // Faint when it would hide your own car.
        phantom.alpha = ((pose.pos.distance(seen.pos) - 1.6) / 9.0).clamp(0.0, 1.0);
    }
    let started = seat.race.started && !taught;
    if started && !over && !watching {
        standing.target = target(&drive, entry).and_then(|g| Some((g.name, now - late(&g.trace) - g.trace.reached(at)?)));
    }
    standing.rivals.extend(ghosts.into_iter().map(|ghost| {
        let gap = if started { ghost.trace.reached(at).map(|t| now - late(&ghost.trace) - t) } else { Some(0.0).filter(|_| !taught) };
        Rival { ghost, gap }
    }));
}

/// Seconds that one run lost on the other around this place of the road.
pub fn lost_here(mine: &Trace, other: &Trace, way: f32) -> f32 {
    let gap = |way: f32| Some(mine.reached(way)? - other.reached(way)?);
    gap(way + 9.0).zip(gap((way - 9.0).max(0.0))).map_or(0.0, |(b, a)| b - a)
}

/// Green where one run gained on the other, red where it lost.
pub fn won_ink(lost: f32) -> Color {
    INK.mix(&if lost < 0.0 { FASTER } else { SLOWER }, (lost.abs() / 0.06).min(1.0))
}

pub fn gap_words(gap: f32) -> String {
    let sign = if gap.abs() < 0.005 { "" } else if gap < 0.0 { "-" } else { "+" };
    format!("{sign}{:.2}", gap.abs())
}

pub fn gap_ink(gap: f32) -> Color {
    if gap.abs() < 0.005 {
        INK
    } else if gap < 0.0 {
        FASTER
    } else {
        SLOWER
    }
}

/// The short list on the left: a line for each ghost, only when you asked for more than one.
#[derive(Component)]
struct Board;

#[derive(Component)]
struct Line(usize);

#[derive(Component)]
enum Says {
    Dot,
    Name,
    Gap,
}

/// More lines than this nobody reads at speed.
const LINES: usize = 4;

fn clear_list(mut commands: Commands, boards: Query<Entity, With<Board>>) {
    for e in &boards {
        commands.entity(e).despawn();
    }
}

fn spawn_list(mut commands: Commands, fonts: Res<Fonts>) {
    commands
        .spawn((
            Board,
            Visibility::Hidden,
            Node {
                position_type: PositionType::Absolute,
                left: px(0),
                top: px(0),
                padding: UiRect { left: px(56), right: px(230), top: px(36), bottom: px(120) },
                flex_direction: FlexDirection::Column,
                row_gap: px(4),
                ..default()
            },
            corner_shade(UiPosition::TOP_LEFT, 0.92),
        ))
        .with_children(|p| {
            for no in 0..LINES {
                p.spawn((Line(no), Visibility::Hidden, Node { align_items: AlignItems::Center, column_gap: px(10), ..default() })).with_children(|p| {
                    p.spawn((Says::Dot, dot(INK, 14.0)));
                    p.spawn((Says::Name, Node { width: px(130), ..default() }, fonts.strong("", 22.0, INK)));
                    p.spawn((Says::Gap, fonts.number("", 22.0, INK)));
                });
            }
        });
}

/// The first few ghosts, always in the same order.
fn list(
    time: Res<Time>,
    standing: Res<Standing>,
    drive: Option<Res<Drive>>,
    seats: Query<&Seat>,
    (pause, page): (Option<Res<Pause>>, Option<Res<Page>>),
    mut board: Query<&mut Visibility, (With<Board>, Without<Line>)>,
    mut lines: Query<(&Line, &mut Visibility, &Children)>,
    mut says: Query<(&Says, Option<&mut Text>, Option<&mut TextColor>, Option<&mut BackgroundColor>)>,
    mut due: Local<f32>,
) {
    let asked = drive.is_some_and(|d| matches!(d.ghost, GhostOf::Tries | GhostOf::All));
    let on = asked && seats.iter().any(|s| s.race.started && s.race.finished.is_none()) && !stopped(pause, page);
    // Numbers that change in every frame cannot be read.
    *due -= time.delta_secs();
    let fresh = *due <= 0.0;
    if fresh {
        *due = 0.2;
    }
    for mut visible in &mut board {
        visible.set_if_neq(if on && !standing.rivals.is_empty() { Visibility::Inherited } else { Visibility::Hidden });
    }
    for (line, mut visible, children) in &mut lines {
        let rival = standing.rivals.get(line.0).filter(|_| on);
        visible.set_if_neq(if rival.is_some() { Visibility::Inherited } else { Visibility::Hidden });
        let Some(rival) = rival.filter(|_| fresh) else { continue };
        for child in children.iter() {
            let Ok((what, text, color, back)) = says.get_mut(child) else { continue };
            let (words, ink) = match what {
                Says::Dot => {
                    if let Some(mut back) = back {
                        back.set_if_neq(BackgroundColor(rival.ghost.ink));
                    }
                    continue;
                }
                Says::Name => (rival.ghost.name.clone(), INK),
                // It never got here.
                Says::Gap => rival.gap.map_or(("out".into(), INK), |gap| (gap_words(gap), gap_ink(gap))),
            };
            if let (Some(mut text), Some(mut color)) = (text, color) {
                text.set_if_neq(Text(words));
                color.set_if_neq(TextColor(ink));
            }
        }
    }
}

/// The name over a ghost.
#[derive(Component)]
struct Tag(usize);

fn spawn_tags(mut commands: Commands, fonts: Res<Fonts>) {
    for slot in 0..GHOSTS {
        let node = Node { position_type: PositionType::Absolute, padding: UiRect::axes(px(8), px(1)), border_radius: BorderRadius::all(px(6)), ..default() };
        commands.spawn((Tag(slot), Visibility::Hidden, GlobalZIndex(-4), node, BackgroundColor(Color::NONE), fonts.strong("", 18.0, INK)));
    }
}

fn tags(
    standing: Res<Standing>,
    scale: Res<UiScale>,
    reel: Option<Res<Reel>>,
    eyes: Query<(&Eye, &Camera, &Transform), Without<Phantom>>,
    phantoms: Query<(&Phantom, &Transform)>,
    mut tags: Query<(&Tag, &mut Node, &mut Visibility, &mut Text, &mut TextColor, &mut BackgroundColor)>,
) {
    let eye = eyes.iter().find(|(e, ..)| e.0 == 0);
    let bare = reel.is_some_and(|r| r.hidden);
    let mut taken: Vec<Vec2> = Vec::new();
    for (tag, mut node, mut visible, mut text, mut color, mut back) in &mut tags {
        let place = eye.filter(|_| !bare).and_then(|(_, camera, at)| {
            let (phantom, place) = phantoms.iter().find(|(p, _)| p.slot == tag.0 && p.alpha > 0.45)?;
            let rival = standing.rivals.iter().find(|r| r.ghost.slot == tag.0)?;
            let top = place.translation + place.rotation * Vec3::Y * 1.15;
            let far = top.distance(at.translation);
            let on_screen = camera.world_to_viewport(&GlobalTransform::from(*at), top).ok()?;
            Some((on_screen / scale.0, far, phantom.alpha, rival))
        });
        let Some((mut at, far, alpha, rival)) = place.filter(|p| p.1 < 260.0) else {
            visible.set_if_neq(Visibility::Hidden);
            continue;
        };
        visible.set_if_neq(Visibility::Inherited);
        // About ten pixels for each letter.
        at -= Vec2::new(rival.ghost.name.len() as f32 * 5.0 + 8.0, 34.0);
        // Names that would lie on each other stand in a pile.
        while let Some(other) = taken.iter().find(|t| (t.x - at.x).abs() < 120.0 && (t.y - at.y).abs() < 28.0) {
            at.y = other.y - 29.0;
        }
        taken.push(at);
        node.left = px(at.x);
        node.top = px(at.y);
        let fade = alpha * (1.0 - ((far - 160.0) / 100.0).clamp(0.0, 1.0));
        text.set_if_neq(Text(rival.ghost.name.clone()));
        color.set_if_neq(TextColor(rival.ghost.ink.with_alpha(fade)));
        back.set_if_neq(BackgroundColor(night(0.66 * fade)));
    }
}
