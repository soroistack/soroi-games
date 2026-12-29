//! The build bar of an engineer: what each number key builds and what it takes, with a line that says why a piece
//! cannot go there.

use bevy::prelude::*;
use kickback_sim::{
    WeaponKind, World,
    engineer::{self, Work},
};

use crate::{
    LocalPlayer, Sim,
    camera::CursorWorld,
    hud::{DIM, GOLD, HudRoot, INK, PANEL, RUST, caps, keycap},
    input::Toolbox,
};

#[derive(Component)]
struct BuildBar;

/// What the bar shows now. It is built again when this changes.
#[derive(Default, PartialEq)]
struct Shown {
    /// The picked work and the supplies, with the tools in hand.
    tools: Option<(Work, u16)>,
    line: String,
    bad: bool,
}

pub struct BuildBarPlugin;

impl Plugin for BuildBarPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(PostStartup, setup).add_systems(Update, fill);
    }
}

fn setup(mut commands: Commands, root: Single<Entity, With<HudRoot>>) {
    commands.spawn((
        ChildOf(*root),
        BuildBar,
        Node { position_type: PositionType::Absolute, right: px(24), bottom: px(24), flex_direction: FlexDirection::Column, align_items: AlignItems::FlexEnd, row_gap: px(8), ..default() },
    ));
}

fn look(world: &World, me: &LocalPlayer, work: Work, aim: Vec2) -> Shown {
    let Some(s) = world.soldier(me.0).filter(|s| s.alive && s.holding.is_none()) else { return Shown::default() };
    match s.held().kind {
        WeaponKind::Tools => {
            let no = engineer::plan(world, s, work, aim).no;
            let hint = match work {
                Work::Trench => "HOLD FIRE TO DIG",
                _ => "HOLD FIRE TO BUILD",
            };
            Shown { tools: Some((work, s.held().ammo)), line: no.map_or(hint, |w| w.text()).to_string(), bad: no.is_some() }
        }
        _ => Shown::default(),
    }
}

fn fill(mut commands: Commands, sim: Res<Sim>, me: Res<LocalPlayer>, toolbox: Res<Toolbox>, cursor: Res<CursorWorld>, bar: Single<Entity, With<BuildBar>>, mut last: Local<Shown>) {
    let now = look(&sim.0, &me, toolbox.0, cursor.0);
    if *last == now {
        return;
    }
    commands.entity(*bar).despawn_children().with_children(|p| {
        if !now.line.is_empty() {
            p.spawn((Node { padding: UiRect::axes(px(10), px(3)), ..default() }, BackgroundColor(PANEL))).with_child(caps(now.line.clone(), 12.0, if now.bad { RUST } else { INK }));
        }
        let Some((picked, supplies)) = now.tools else { return };
        p.spawn(Node { width: px(290), flex_wrap: FlexWrap::Wrap, column_gap: px(4), row_gap: px(4), ..default() }).with_children(|p| {
            for (n, work) in Work::ALL.into_iter().enumerate() {
                let held = work == picked;
                let ink = if held { INK } else { DIM };
                p.spawn((
                    Node { width: px(143), flex_direction: FlexDirection::Column, row_gap: px(5), padding: UiRect::new(px(9), px(9), px(6), px(6)), border: UiRect::bottom(px(2)), ..default() },
                    BackgroundColor(PANEL),
                    BorderColor::all(if held { GOLD } else { Color::NONE }),
                ))
                .with_children(|p| {
                    p.spawn(Node { align_items: AlignItems::Center, column_gap: px(7), ..default() }).with_children(|p| {
                        p.spawn(keycap(&(n + 1).to_string(), ink));
                        p.spawn(caps(work.name(), 12.0, ink));
                    });
                    // One mark for each supply it takes, red for the ones that are missing.
                    p.spawn(Node { height: px(4), column_gap: px(2), ..default() }).with_children(|p| {
                        for k in 0..work.cost() {
                            let color = if k < supplies { GOLD.with_alpha(if held { 1.0 } else { 0.55 }) } else { RUST.with_alpha(0.7) };
                            p.spawn((Node { width: px(7), height: px(4), ..default() }, BackgroundColor(color)));
                        }
                    });
                });
            }
        });
    });
    *last = now;
}
