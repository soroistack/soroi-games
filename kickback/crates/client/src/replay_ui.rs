//! What is written over a film: the bars, who did it and how, the title of the best moment and the keys.

use bevy::{prelude::*, text::LetterSpacing};
use kickback_sim::{
    Cause, Event, HitZone, PlayerId, STAND_HEIGHT, WeaponKind,
    net::{Snapshot, SoldierState},
};

use crate::{
    LocalPlayer,
    clip::ClipState,
    replay::{Frame, Kind, Playing, Theater},
};
use crate::ui::{DIM, GOLD, INK, PANEL, RUST};

const TRACK: Color = Color::srgba(0.93, 0.92, 0.88, 0.16);
const SLATE: Color = Color::srgb(0.5, 0.62, 0.84);
const UNITS_PER_METRE: f32 = STAND_HEIGHT / 1.8;

const TITLE: f32 = 84.0;
const BIG: f32 = 22.0;
const SMALL: f32 = 13.0;
/// Share of the picture each black bar takes, in percent.
const KILL_BAR: f32 = 9.0;
const BEST_BAR: f32 = 12.0;
/// Space left and right of the words, in percent.
const SIDE: f32 = 4.0;
/// Seconds the bars take to slide in, and all of it to go away.
const FADE: f32 = 0.35;
/// When the title of the best moment comes and goes, in seconds.
const TITLE_IN: f32 = 0.4;
const TITLE_OUT: f32 = 3.4;
const PROGRESS_WIDTH: f32 = 200.0;
const RULE_WIDTH: f32 = 220.0;
/// A kill from this many metres away is a long shot.
const LONG_SHOT: f32 = 50.0;
/// Seconds the news about a saved clip stays.
const CLIP_NEWS: f32 = 6.0;

pub struct ReplayUiPlugin;

impl Plugin for ReplayUiPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Startup, setup).add_systems(Update, ((start, animate).chain(), clip_line));
    }
}

/// The root of everything over one film.
#[derive(Component)]
struct Film {
    kind: Kind,
    /// Where the tape lies in memory, to tell a new film from this one.
    reel: usize,
    bar: f32,
    age: f32,
    /// 0..1, how far it has gone away after the end.
    out: f32,
    /// The frames in which the star killed somebody.
    kills: Vec<usize>,
    at: usize,
    done: usize,
    /// Seconds since the last of them.
    ticked: f32,
}

/// A node that changes its size.
#[derive(Component)]
enum Grows {
    Bar,
    Rule,
    Progress,
}

/// What a node belongs to, which says when it is seen.
#[derive(Clone, Copy)]
enum Part {
    Info,
    Headline,
    /// The star's name under the title, and in the bar once the title is gone.
    Star,
    Name,
    Mark(usize),
}

#[derive(Component)]
struct Fade(Part, Color);

/// Only its border fades in. Every node has a background too.
#[derive(Component)]
struct Keycap;

#[derive(Component)]
struct CountText;

/// What the clip recorder does. `seen` is 0..1, `left` the seconds it still stays.
#[derive(Component)]
struct ClipLine {
    seen: f32,
    left: f32,
}

struct Death {
    at: usize,
    victim: PlayerId,
    weapon: Option<WeaponKind>,
    cause: Option<Cause>,
    head: bool,
    pos: Vec2,
}

fn deaths_by(tape: &[std::sync::Arc<Frame>], by: PlayerId) -> Vec<Death> {
    let mut out = Vec::new();
    for (at, frame) in tape.iter().enumerate() {
        for event in &frame.events {
            if let Event::Killed { victim, killer, weapon, zone, cause, pos, .. } = *event
                && killer == Some(by)
                && victim != by
            {
                out.push(Death { at, victim, weapon, cause, head: zone == Some(HitZone::Head), pos });
            }
        }
    }
    out
}

fn soldier(snap: &Snapshot, id: PlayerId) -> Option<&SoldierState> {
    snap.soldiers.iter().find(|s| s.id == id)
}

fn metres(film: &Playing, by: PlayerId, d: &Death) -> Option<f32> {
    soldier(&film.tape[d.at].snap, by).map(|s| s.pos.distance(d.pos) / UNITS_PER_METRE)
}

fn weapon_name(weapon: Option<WeaponKind>, cause: Option<Cause>) -> String {
    match (weapon, cause) {
        (Some(w), _) => w.stats().name.to_uppercase(),
        (None, Some(cause)) => match cause {
            Cause::Grenade => "GRENADE",
            Cause::Bleeding => "BLED OUT",
            Cause::Butt => "RIFLE BUTT",
            Cause::Knife => "KNIFE",
            Cause::Crushed => "CRUSHED",
        }
        .into(),
        (None, None) => String::new(),
    }
}

/// What the best moment is called.
fn headline(film: &Playing, star: PlayerId, kills: &[Death]) -> String {
    let alone = |d: &Death| {
        let snap = &film.tape[d.at].snap;
        let Some(me) = soldier(snap, star) else { return false };
        let mut mates = snap.soldiers.iter().filter(|s| s.team == me.team && s.id != star).peekable();
        mates.peek().is_some() && mates.all(|s| !s.alive)
    };
    let long = kills.iter().any(|d| d.weapon.is_some() && metres(film, star, d).is_some_and(|m| m >= LONG_SHOT));
    match kills.len() {
        n if n >= 2 && kills.iter().all(alone) => "LAST STAND".into(),
        3 => "TRIPLE KILL".into(),
        n if n > 3 => format!("{n} KILLS"),
        _ if long => "LONG SHOT".into(),
        2 => "DOUBLE KILL".into(),
        _ if kills.iter().any(|d| d.head) => "HEADSHOT".into(),
        _ => "KEY KILL".into(),
    }
}

fn setup(mut commands: Commands) {
    commands
        .spawn((
            Node { position_type: PositionType::Absolute, left: percent(SIDE), bottom: percent(BEST_BAR + 1.0), ..default() },
            GlobalZIndex(71),
        ))
        .with_child((
            ClipLine { seen: 0.0, left: 0.0 },
            Text::default(),
            crate::ui_font(SMALL),
            TextColor(Color::NONE),
            LetterSpacing::Px(1.6),
            TextLayout::no_wrap(),
            Node { padding: UiRect::axes(px(12), px(6)), ..default() },
            BackgroundColor(Color::NONE),
        ));
}

fn words(part: Part, value: impl Into<String>, size: f32, color: Color) -> impl Bundle {
    (Fade(part, color), Text::new(value), crate::ui_font(size), TextColor(Color::NONE), LetterSpacing::Px(1.6), TextLayout::no_wrap())
}

fn key(p: &mut ChildSpawnerCommands, name: &'static str, what: &'static str) {
    p.spawn((
        (Keycap, Fade(Part::Info, DIM)),
        Node { min_width: px(22), justify_content: JustifyContent::Center, padding: UiRect::axes(px(6), px(1)), border: px(1).all(), ..default() },
        BorderColor::all(Color::NONE),
    ))
    .with_child(words(Part::Info, name, SMALL, INK));
    p.spawn(words(Part::Info, what, SMALL, DIM));
}

/// Builds the screen when a new film starts.
fn start(mut commands: Commands, theater: Res<Theater>, me: Res<LocalPlayer>, films: Query<(Entity, &Film)>) {
    let Some(film) = &theater.now else { return };
    let reel = film.tape.as_ptr() as usize;
    if films.iter().any(|(_, f)| f.reel == reel && f.kind == film.kind && f.out == 0.0) {
        return;
    }
    for (old, _) in &films {
        commands.entity(old).despawn();
    }

    let (who, bar) = match film.kind {
        Kind::Kill { killer, .. } => (killer, KILL_BAR),
        Kind::Best { star, .. } => (star, BEST_BAR),
    };
    let kills = deaths_by(&film.tape, who);
    let name = film.names.iter().find(|n| n.0 == who).map(|n| n.1.clone()).unwrap_or_default();
    // A killer who was never seen is not on the tape. Only enemies are left out of it.
    let team = film.tape.iter().rev().find_map(|f| soldier(&f.snap, who)).map(|s| s.team).or_else(|| soldier(&film.tape[0].snap, me.0).map(|s| s.team.other()));
    let color = team.map_or(INK, |t| if t == film.tape[0].snap.attackers { RUST } else { SLATE });

    let over = Node { position_type: PositionType::Absolute, width: percent(100), ..default() };
    let row = Node { align_items: AlignItems::Center, column_gap: px(18), ..default() };
    let frames = kills.iter().map(|d| d.at).collect();
    commands
        .spawn((Film { kind: film.kind, reel, bar, age: 0.0, out: 0.0, kills: frames, at: 0, done: 0, ticked: 0.0 }, Node { height: percent(100), ..over.clone() }, GlobalZIndex(70)))
        .with_children(|p| {
            p.spawn((Grows::Bar, Node { top: px(0), height: px(0), ..over.clone() }, BackgroundColor(Color::BLACK)));
            p.spawn((Grows::Bar, Node { bottom: px(0), height: px(0), ..over.clone() }, BackgroundColor(Color::BLACK)));

            if matches!(film.kind, Kind::Best { .. }) {
                p.spawn(Node {
                    position_type: PositionType::Absolute,
                    left: percent(SIDE),
                    bottom: percent(BEST_BAR + 6.0),
                    flex_direction: FlexDirection::Column,
                    row_gap: px(10),
                    ..default()
                })
                .with_children(|p| {
                    // The title rises out of the line under it.
                    p.spawn(Node { overflow: Overflow::clip_y(), ..default() }).with_child((words(Part::Headline, headline(film, who, &kills), TITLE, INK), TextShadow::default()));
                    p.spawn((Grows::Rule, Fade(Part::Headline, color), Node { width: px(0), height: px(2), ..default() }, BackgroundColor(Color::NONE)));
                    p.spawn((words(Part::Star, name.clone(), BIG, color), TextShadow::default()));
                });
            }

            p.spawn(Node {
                bottom: px(0),
                height: percent(bar),
                padding: UiRect::horizontal(percent(SIDE)),
                justify_content: JustifyContent::SpaceBetween,
                align_items: AlignItems::Center,
                ..over
            })
            .with_children(|p| {
                p.spawn(Node { flex_direction: FlexDirection::Column, row_gap: px(4), ..default() }).with_children(|p| match film.kind {
                    Kind::Kill { killer, weapon, seen } => {
                        let death = kills.iter().rev().find(|d| d.victim == me.0);
                        p.spawn(words(Part::Info, name, BIG, color));
                        p.spawn(row.clone()).with_children(|p| {
                            p.spawn(words(Part::Info, weapon_name(weapon, death.and_then(|d| d.cause)), SMALL, INK));
                            let Some(d) = death else { return };
                            if d.head {
                                p.spawn(words(Part::Info, "HEADSHOT", SMALL, GOLD));
                            }
                            // A killer the player never saw may still be alive in the same place.
                            if !seen {
                                return;
                            }
                            if let Some(s) = soldier(&film.tape[d.at].snap, killer).filter(|s| s.alive) {
                                p.spawn(words(Part::Info, format!("{:.0} HEALTH LEFT", s.health.ceil()), SMALL, DIM));
                            }
                            if let Some(m) = metres(film, killer, d) {
                                p.spawn(words(Part::Info, format!("{m:.0} M"), SMALL, DIM));
                            }
                        });
                    }
                    Kind::Best { star, .. } => {
                        p.spawn(words(Part::Name, name, BIG, color));
                        p.spawn(row.clone()).with_children(|p| {
                            if let [d] = &kills[..] {
                                p.spawn(words(Part::Info, weapon_name(d.weapon, d.cause), SMALL, INK));
                                if let Some(m) = metres(film, star, d) {
                                    p.spawn(words(Part::Info, format!("{m:.0} M"), SMALL, DIM));
                                }
                                return;
                            }
                            p.spawn((CountText, words(Part::Info, "", SMALL, INK)));
                            p.spawn(Node { column_gap: px(5), ..default() }).with_children(|p| {
                                for k in 0..kills.len() {
                                    p.spawn((Fade(Part::Mark(k), color), Node { width: px(4), height: px(14), ..default() }, BackgroundColor(Color::NONE)));
                                }
                            });
                        });
                    }
                });

                p.spawn(Node { flex_direction: FlexDirection::Column, align_items: AlignItems::FlexEnd, row_gap: px(10), ..default() }).with_children(|p| {
                    p.spawn(Node { column_gap: px(8), ..row }).with_children(|p| {
                        if matches!(film.kind, Kind::Best { .. }) {
                            key(p, "V", "SAVE CLIP");
                            p.spawn(Node { width: px(10), ..default() });
                        }
                        key(p, "SPACE", "SKIP");
                    });
                    p.spawn((Fade(Part::Info, TRACK), Node { width: px(PROGRESS_WIDTH), height: px(2), ..default() }, BackgroundColor(Color::NONE)))
                        .with_child((Grows::Progress, Fade(Part::Info, INK), Node { width: px(0), height: percent(100), ..default() }, BackgroundColor(Color::NONE)));
                });
            });
        });
}

/// 0..1 with a soft start and a soft end.
fn ramp(t: f32, from: f32, seconds: f32) -> f32 {
    let x = ((t - from) / seconds).clamp(0.0, 1.0);
    x * x * (3.0 - 2.0 * x)
}

#[allow(clippy::type_complexity)]
fn animate(
    mut commands: Commands,
    time: Res<Time<Real>>,
    theater: Res<Theater>,
    mut films: Query<(Entity, &mut Film)>,
    mut nodes: Query<(&Grows, &mut Node)>,
    mut count: Query<&mut Text, With<CountText>>,
    mut fades: Query<(&Fade, Has<Keycap>, &mut UiTransform, Option<&mut TextColor>, Option<&mut BackgroundColor>, Option<&mut BorderColor>, Option<&mut TextShadow>, Option<&mut LetterSpacing>)>,
    mut progress: Local<f32>,
) {
    let Ok((root, mut film)) = films.single_mut() else { return };
    let dt = time.delta_secs();
    film.age += dt;
    film.ticked += dt;
    if let Some(now) = &theater.now {
        *progress = (now.at + 1) as f32 / now.tape.len() as f32;
        // Saving a clip starts the film over. The bars are in already.
        if now.at < film.at {
            film.age = TITLE_IN;
        }
        film.at = now.at;
        let done = film.kills.iter().filter(|&&k| k <= now.at).count();
        if done != film.done {
            (film.done, film.ticked) = (done, 0.0);
        }
    } else {
        film.out += dt / FADE;
        if film.out >= 1.0 {
            commands.entity(root).despawn();
            return;
        }
    }

    let t = film.age;
    let stay = 1.0 - ramp(film.out, 0.0, 1.0);
    let leave = 1.0 - ramp(t, TITLE_OUT, 0.4);
    for (grows, mut node) in &mut nodes {
        match grows {
            Grows::Bar => node.height = percent(film.bar * ramp(t, 0.0, FADE) * stay),
            Grows::Rule => node.width = px(RULE_WIDTH * ramp(t, TITLE_IN, 0.7)),
            Grows::Progress => node.width = percent(100.0 * *progress),
        }
    }
    for mut text in &mut count {
        text.set_if_neq(Text::new(format!("{} OF {} KILLS", film.done, film.kills.len())));
    }

    let rise = 1.0 - (1.0 - ((t - TITLE_IN - 0.15) / 0.7).clamp(0.0, 1.0)).powi(3);
    for (&Fade(part, color), keycap, mut transform, text, background, border, shadow, spacing) in &mut fades {
        let info = ramp(t, TITLE_IN - 0.3, 0.3);
        let (color, alpha) = match part {
            Part::Info => (color, info),
            Part::Headline => (color, ramp(t, TITLE_IN, 0.3) * leave),
            Part::Star => (color, ramp(t, TITLE_IN + 0.6, 0.4) * leave),
            Part::Name => (color, ramp(t, TITLE_OUT + 0.2, 0.4)),
            Part::Mark(k) => {
                let lit = if k + 1 == film.done { ramp(film.ticked, 0.0, 0.25) } else if k < film.done { 1.0 } else { 0.0 };
                (TRACK.mix(&color, lit), info)
            }
        };
        let alpha = alpha * stay;
        let tint = color.with_alpha(color.alpha() * alpha);
        if let Some(mut c) = text {
            c.set_if_neq(TextColor(tint));
        } else if let Some(mut c) = background.filter(|_| !keycap) {
            c.set_if_neq(BackgroundColor(tint));
        }
        if let Some(mut c) = border {
            c.set_if_neq(BorderColor::all(tint));
        }
        if let Some(mut s) = shadow {
            s.set_if_neq(TextShadow { offset: Vec2::new(0.0, 2.0), color: Color::BLACK.with_alpha(0.7 * alpha) });
        }
        match (part, spacing) {
            (Part::Headline, Some(mut spacing)) => {
                transform.set_if_neq(UiTransform::from_translation(Val2::px(0.0, TITLE * 1.2 * (1.0 - rise))));
                spacing.set_if_neq(LetterSpacing::Px(3.0 + 12.0 * (1.0 - rise)));
            }
            (Part::Mark(k), _) if k + 1 == film.done => {
                transform.set_if_neq(UiTransform::from_scale(Vec2::new(1.0, 1.0 + 0.6 * (1.0 - ramp(film.ticked, 0.0, 0.4)))));
            }
            _ => {}
        }
    }
}

/// Stays up after the film, because the file may be ready only then.
fn clip_line(time: Res<Time<Real>>, clip: Res<ClipState>, line: Single<(&mut ClipLine, &mut Text, &mut TextColor, &mut BackgroundColor)>) {
    let (mut line, mut text, mut ink, mut plate) = line.into_inner();
    let news = if clip.recording {
        Some(format!("SAVING CLIP   {} FRAMES", clip.frames))
    } else if let Some(error) = &clip.error {
        Some(format!("CLIP NOT SAVED   {error}"))
    } else {
        clip.saved.as_ref().map(|path| format!("CLIP SAVED   {}", path.display()))
    };
    let dt = time.delta_secs();
    line.left -= dt;
    if let Some(news) = news
        && (clip.recording || text.0 != news)
    {
        line.left = CLIP_NEWS;
        text.set_if_neq(Text::new(news));
    }
    line.seen = (line.seen + if line.left > 0.0 { dt } else { -dt } / FADE).clamp(0.0, 1.0);
    let alpha = ramp(line.seen, 0.0, 1.0);
    ink.set_if_neq(TextColor(INK.with_alpha(alpha)));
    plate.set_if_neq(BackgroundColor(PANEL.with_alpha(PANEL.alpha() * alpha)));
}
