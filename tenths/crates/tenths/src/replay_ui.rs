//! What lies over a replay: the clock like on TV and the buttons with the timeline.

use std::sync::Arc;

use bevy::prelude::*;

use crate::director::LEAD;
use crate::game::{Drive, GhostOf, Screen, Seen};
use crate::ghosts::{Ghost, Standing, company, gap_words, lost_here, won_ink};
use crate::hud::{DIM, FASTER, Fonts, INK, SLOWER, night};
use crate::library::{Library, clock};
use crate::parts::{MARK, button, light_up};
use crate::replay::{RATES, Reel};

pub struct ReplayUiPlugin;

impl Plugin for ReplayUiPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(OnExit(Screen::Replay), clear).add_systems(
            Update,
            (
                (clear, spawn).chain().run_if(resource_added::<Reel>.or_else(new_run)),
                (cast, facts, controls).run_if(resource_exists::<Reel>),
            )
                .chain()
                .run_if(in_state(Screen::Replay)),
        );
    }
}

/// Another run took the place of the last one.
fn new_run(reel: Option<Res<Reel>>, mut was: Local<usize>) -> bool {
    let now = reel.map_or(0, |r| std::sync::Arc::as_ptr(&r.trace) as usize);
    std::mem::replace(&mut *was, now) != now && now != 0
}

#[derive(Component)]
struct Over;

/// The strip with the clock.
#[derive(Component)]
struct Cast;

#[derive(Component)]
struct Controls;

#[derive(Component)]
enum Says {
    Lap,
    Clock,
    Speed,
    Gap,
    FactBig,
    FactSmall,
    Rate,
    Play,
    Ghosts,
    Time,
}

/// The caption for a moment, and how far it has come in.
#[derive(Component)]
struct Fact(f32);

#[derive(Component)]
struct Filled;

fn clear(mut commands: Commands, old: Query<Entity, With<Over>>) {
    for e in &old {
        commands.entity(e).despawn();
    }
}

fn slab() -> BackgroundColor {
    BackgroundColor(night(0.80))
}

fn spawn(mut commands: Commands, fonts: Res<Fonts>, reel: Option<Res<Reel>>, library: Res<Library>) {
    let Some(reel) = reel else { return };
    let against = library.current().and_then(|e| company(GhostOf::All, e).into_iter().find(|g| !Arc::ptr_eq(&g.trace, &reel.trace)));
    let at = |left: Val, right: Val, top: Val, bottom: Val| Node { position_type: PositionType::Absolute, left, right, top, bottom, ..default() };

    commands
        .spawn((Over, Cast, Node { align_items: AlignItems::Stretch, ..at(px(40), auto(), auto(), px(38)) }))
        .with_children(|p| {
            p.spawn((Node { width: px(5), ..default() }, BackgroundColor(MARK)));
            p.spawn((Node { flex_direction: FlexDirection::Column, justify_content: JustifyContent::Center, padding: UiRect::axes(px(20), px(10)), width: px(236), ..default() }, slab()))
                .with_children(|p| {
                    p.spawn(fonts.strong(reel.name, 23.0, INK));
                    p.spawn(fonts.label(crate::weather::name(&reel.track), 17.0, DIM));
                });
            p.spawn((
                Node { align_items: AlignItems::Center, column_gap: px(18), padding: UiRect::axes(px(20), px(8)), ..default() },
                BackgroundColor(night(0.62)),
            ))
            .with_children(|p| {
                if reel.track.laps > 0 {
                    p.spawn((Says::Lap, Node { width: px(116), ..default() }, fonts.strong("", 23.0, INK)));
                }
                p.spawn((Says::Clock, Node { width: px(142), ..default() }, fonts.number("0.000", 40.0, INK)));
                p.spawn((Says::Gap, Node { width: px(76), ..default() }, fonts.number("", 23.0, FASTER)));
                p.spawn((Says::Speed, Node { width: px(104), justify_content: JustifyContent::End, ..default() }, fonts.number("", 23.0, DIM)));
            });
        });

    commands
        .spawn((Over, Fact(0.0), Visibility::Hidden, Node { align_items: AlignItems::Stretch, ..at(auto(), px(40), auto(), px(38)) }))
        .with_children(|p| {
            p.spawn((Node { align_items: AlignItems::Baseline, column_gap: px(14), padding: UiRect::axes(px(22), px(10)), ..default() }, slab())).with_children(|p| {
                p.spawn((Says::FactBig, fonts.number("", 44.0, INK)));
                p.spawn((Says::FactSmall, fonts.label("", 21.0, INK)));
            });
            p.spawn((Node { width: px(5), ..default() }, BackgroundColor(MARK)));
        });

    commands
        .spawn((
            Over,
            Controls,
            Node { flex_direction: FlexDirection::Column, row_gap: px(12), padding: UiRect { left: px(40), right: px(40), top: px(46), bottom: px(16) }, ..at(px(0), px(0), auto(), px(0)) },
            BackgroundGradient::from(LinearGradient::to_bottom(vec![ColorStop::percent(night(0.0), 0), ColorStop::percent(night(0.90), 55)])),
        ))
        .with_children(|p| {
            timeline(p, &reel, against.as_ref());
            p.spawn(Node { justify_content: JustifyContent::SpaceBetween, align_items: AlignItems::Center, ..default() }).with_children(|p| {
                let row = || Node { align_items: AlignItems::Center, margin: UiRect::left(px(-10)), ..default() };
                p.spawn(row()).with_children(|p| {
                    word(p, &fonts, "Space", Says::Play, 62.0).observe(|_: On<PointerPress>, mut reel: ResMut<Reel>| reel.toggle());
                    p.spawn((Says::Time, Node { width: px(156), margin: UiRect::horizontal(px(4)), ..default() }, fonts.number("", 17.0, INK)));
                    word(p, &fonts, "X", Says::Rate, 34.0).observe(|_: On<PointerPress>, mut reel: ResMut<Reel>| reel.rate = (reel.rate + 1) % RATES.len());
                });
                p.spawn(Node { margin: UiRect::right(px(-12)), ..row() }).with_children(|p| {
                    word(p, &fonts, "G", Says::Ghosts, 92.0).observe(|_: On<PointerPress>, mut drive: ResMut<Drive>| drive.ghost = drive.ghost.next());
                    button(p, &fonts, "Tab", "Next run", false);
                    button(p, &fonts, "H", "Hide", false).observe(|_: On<PointerPress>, mut reel: ResMut<Reel>| reel.hidden = true);
                    button(p, &fonts, "Esc", "Back", false);
                });
            });
        });
}

/// A key and what it does right now.
fn word<'a>(p: &'a mut ChildSpawnerCommands, fonts: &Fonts, key: &str, says: Says, wide: f32) -> EntityCommands<'a> {
    let mut one = p.spawn((Node { padding: UiRect::axes(px(10), px(7)), column_gap: px(8), align_items: AlignItems::Center, ..default() }, BackgroundColor(Color::NONE)));
    one.with_children(|p| {
        p.spawn((fonts.number(key, 17.0, INK), Pickable::IGNORE));
        p.spawn((says, Node { width: px(wide), ..default() }, fonts.strong("", 19.0, DIM), Pickable::IGNORE));
    });
    light_up(&mut one, Color::NONE, night(0.6));
    one
}

fn timeline(p: &mut ChildSpawnerCommands, reel: &Reel, against: Option<&Ghost>) {
    let last = reel.film.last() as f32;
    let share = |step: f32| percent(step / last * 100.0);
    let mark = |step: f32, wide: f32, top: f32, tall: f32, color: Color| {
        (
            Node { position_type: PositionType::Absolute, left: share(step), top: px(top), width: px(wide), height: px(tall), ..default() },
            BackgroundColor(color),
            Pickable::IGNORE,
        )
    };
    // Where the mouse is along the line, which goes from one side of the window to the other.
    let to = |x: f32, reel: &mut Reel, node: (&ComputedNode, &UiGlobalTransform)| {
        let (node, place) = node;
        let wide = node.size().x * node.inverse_scale_factor();
        let left = place.translation.x * node.inverse_scale_factor() - wide / 2.0;
        reel.seek((x - left) / wide);
    };
    p.spawn(Node { height: px(26), ..default() })
        .observe(move |on: On<PointerPress>, mut reel: ResMut<Reel>, nodes: Query<(&ComputedNode, &UiGlobalTransform)>| {
            if let Ok(node) = nodes.get(on.entity) {
                to(on.pointer.position.x, &mut reel, node);
            }
        })
        .observe(move |on: On<PointerDrag>, mut reel: ResMut<Reel>, nodes: Query<(&ComputedNode, &UiGlobalTransform)>| {
            if let Ok(node) = nodes.get(on.entity) {
                to(on.pointer.position.x, &mut reel, node);
            }
        })
        .with_children(|p| {
            let line = |wide: Val, color: Color| {
                (
                    Node { position_type: PositionType::Absolute, left: px(0), top: px(11), height: px(5), width: wide, ..default() },
                    BackgroundColor(color),
                    Pickable::IGNORE,
                )
            };
            p.spawn(line(percent(100), INK.with_alpha(0.25)));
            // Under the line: green where this run gained on its best rival, red where it lost.
            if let Some(against) = against {
                const PARTS: usize = 90;
                for i in 0..PARTS {
                    let step = (i as f32 + 0.5) / PARTS as f32 * last;
                    if (LEAD as f32..reel.film.finish.map_or(last, |f| f as f32)).contains(&step) {
                        let color = won_ink(lost_here(&reel.trace, &against.trace, reel.film.way(step)));
                        p.spawn((
                            Node { position_type: PositionType::Absolute, left: percent(i as f32 / PARTS as f32 * 100.0), top: px(18), width: percent(100.0 / PARTS as f32 + 0.05), height: px(3), ..default() },
                            BackgroundColor(color.with_alpha(0.8)),
                            Pickable::IGNORE,
                        ));
                    }
                }
            }
            // Slow motion is a brighter stretch, a checkpoint a line across and a moment a short one on top.
            for (mid, half) in &reel.plan().slow {
                let wide = percent(half * 2.0 / last * 100.0);
                p.spawn((Node { position_type: PositionType::Absolute, left: share(mid - half), top: px(11), width: wide, height: px(5), ..default() }, BackgroundColor(INK.with_alpha(0.5)), Pickable::IGNORE));
            }
            p.spawn((Filled, line(percent(0), MARK)));
            for (step, _) in &reel.film.gates {
                p.spawn(mark(*step as f32, 2.0, 5.0, 17.0, INK.with_alpha(0.75)));
            }
            for step in &reel.film.laps {
                p.spawn(mark(*step as f32, 4.0, 1.0, 25.0, INK));
            }
            for fact in &reel.plan().facts {
                p.spawn(mark(fact.at, 2.0, 1.0, 7.0, FASTER));
            }
        });
}

fn cast(
    reel: Res<Reel>,
    real: Res<Time<Real>>,
    standing: Res<Standing>,
    seen: Single<&Seen>,
    mut strip: Single<(&mut Node, &mut Visibility), With<Cast>>,
    mut says: Query<(&Says, &mut Text, &mut TextColor)>,
    mut due: Local<f32>,
) {
    let (node, visible) = &mut *strip;
    visible.set_if_neq(if reel.hidden { Visibility::Hidden } else { Visibility::Inherited });
    // Makes room for the buttons.
    let want = if reel.controls() { 138.0 } else { 38.0 };
    let Val::Px(now) = node.bottom else { return };
    node.bottom = px(now + (want - now) * (1.0 - (-12.0 * real.delta_secs()).exp()));

    *due -= real.delta_secs();
    let fresh = *due <= 0.0;
    if fresh {
        *due = 0.1;
    }
    let time = (reel.seconds().max(0.0) * 1000.0) as u32;
    let time = if reel.film.finish.is_some_and(|f| reel.step() >= f as f32) { reel.film.time } else { time };
    let rival = standing.rivals.first().and_then(|r| r.gap).filter(|_| time > 0);
    for (what, mut text, mut color) in &mut says {
        match what {
            Says::Lap => _ = text.set_if_neq(Text(format!("Lap {} of {}", (reel.film.lap(reel.step() as usize) + 1).min(reel.track.laps), reel.track.laps))),
            Says::Clock => _ = text.set_if_neq(Text(clock(time))),
            Says::Speed if fresh => _ = text.set_if_neq(Text(format!("{:.0} km/h", seen.speed * 3.6))),
            Says::Gap if fresh => {
                text.set_if_neq(Text(rival.map_or(String::new(), gap_words)));
                color.set_if_neq(TextColor(if rival.is_some_and(|g| g > 0.0) { SLOWER } else { FASTER }));
            }
            _ => {}
        }
    }
}

fn facts(
    reel: Res<Reel>,
    real: Res<Time<Real>>,
    caption: Single<(&mut Fact, &mut Node, &mut Visibility)>,
    mut says: Query<(&Says, &mut Text)>,
) {
    let (mut fact, mut node, mut visible) = caption.into_inner();
    let step = reel.step();
    // It comes at the moment and stays for a while.
    let now = reel.plan().facts.iter().rev().find(|f| step >= f.at && step < f.at + 1.5 * 240.0).filter(|_| !reel.hidden);
    fact.0 = (fact.0 + if now.is_some() { 1.0 } else { -1.0 } * real.delta_secs() / 0.22).clamp(0.0, 1.0);
    visible.set_if_neq(if fact.0 > 0.0 { Visibility::Inherited } else { Visibility::Hidden });
    let t = 1.0 - (1.0 - fact.0).powi(3);
    node.right = px(40.0 - 460.0 * (1.0 - t));
    node.bottom = px(if reel.controls() { 138.0 } else { 38.0 });
    let Some(now) = now else { return };
    for (what, mut text) in &mut says {
        match what {
            Says::FactBig => _ = text.set_if_neq(Text(now.big.clone())),
            Says::FactSmall => _ = text.set_if_neq(Text(now.small.into())),
            _ => {}
        }
    }
}

fn controls(
    reel: Res<Reel>,
    drive: Option<Res<Drive>>,
    mut root: Single<&mut Visibility, With<Controls>>,
    mut filled: Single<&mut Node, With<Filled>>,
    mut says: Query<(&Says, &mut Text)>,
) {
    root.set_if_neq(if reel.controls() { Visibility::Inherited } else { Visibility::Hidden });
    filled.width = percent(reel.share() * 100.0);
    for (what, mut text) in &mut says {
        let words = match what {
            Says::Play => if reel.paused { "Play" } else { "Pause" }.to_string(),
            Says::Rate => RATES[reel.rate].1.to_string(),
            Says::Time => format!("{} / {}", clock((reel.seconds().max(0.0) * 1000.0) as u32), clock(reel.film.time)),
            Says::Ghosts => match drive.as_ref().map(|d| d.ghost) {
                Some(GhostOf::Goal) => "Next goal",
                Some(GhostOf::Tries) => "My runs",
                Some(GhostOf::Parts) => "Best parts",
                Some(GhostOf::All) => "All ghosts",
                _ => "No ghosts",
            }
            .to_string(),
            _ => continue,
        };
        text.set_if_neq(Text(words));
    }
}
