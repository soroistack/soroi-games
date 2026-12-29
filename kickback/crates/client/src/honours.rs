//! A medal, or a new look, comes in from the right, without a sound, the moment it is earned.

use std::collections::VecDeque;

use bevy::{prelude::*, text::LetterSpacing};

use crate::{
    Sim,
    career::Medal,
    medal_art::MedalArt,
    progress::{Award, AwardKind},
};
use crate::ui::{DIM, GOLD, INK, PANEL};

const GREEN: Color = Color::srgb(0.55, 0.78, 0.5);

const SECONDS: f32 = 3.6;
const OUT: f32 = 0.35;
/// A new one waits this long after the last, so each is seen on its own.
const APART: f32 = 0.45;
const MOST: usize = 2;

pub struct HonoursPlugin;

impl Plugin for HonoursPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Waiting>().add_systems(Startup, setup).add_systems(Update, (listen, show).chain());
    }
}

enum Honour {
    Medal(Medal, u32),
    Look(String),
}

#[derive(Resource, Default)]
struct Waiting(VecDeque<Honour>);

#[derive(Component)]
struct Stack;

/// Seconds it has shown.
#[derive(Component)]
struct Card(f32);

fn setup(mut commands: Commands) {
    commands.spawn((
        Stack,
        Node { position_type: PositionType::Absolute, right: px(24), top: percent(38), flex_direction: FlexDirection::Column, align_items: AlignItems::FlexEnd, row_gap: px(8), ..default() },
        GlobalZIndex(115),
        Pickable::IGNORE,
    ));
}

fn listen(mut awards: MessageReader<Award>, mut waiting: ResMut<Waiting>, sim: Res<Sim>) {
    let news: Vec<&Award> = awards.read().collect();
    if sim.0.scripted() {
        waiting.0.clear();
        return;
    }
    let ranked = news.iter().any(|a| a.kind == AwardKind::RankUp);
    for a in news {
        match a.kind {
            AwardKind::Medal(m) => waiting.0.push_back(Honour::Medal(m, a.xp)),
            AwardKind::Opened if !ranked => waiting.0.push_back(Honour::Look(a.label.clone())),
            _ => {}
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn show(
    mut commands: Commands,
    time: Res<Time>,
    art: Res<MedalArt>,
    #[cfg(feature = "menu")] menu: Res<crate::menu::MenuOpen>,
    mut waiting: ResMut<Waiting>,
    stack: Single<(Entity, &mut Visibility), With<Stack>>,
    mut cards: Query<(Entity, &mut Card, &mut UiTransform)>,
    children: Query<&Children>,
    mut colors: Query<(Option<&mut TextColor>, Option<&mut ImageNode>)>,
    mut since: Local<f32>,
) {
    let (stack, mut visible) = stack.into_inner();
    #[cfg(feature = "menu")]
    visible.set_if_neq(if menu.0 { Visibility::Hidden } else { Visibility::Inherited });
    #[cfg(not(feature = "menu"))]
    visible.set_if_neq(Visibility::Inherited);
    *since += time.delta_secs();
    if *since > APART
        && cards.iter().len() < MOST
        && let Some(next) = waiting.0.pop_front()
    {
        *since = 0.0;
        let card = commands.spawn((ChildOf(stack), Card(0.0), UiTransform::from_translation(Val2::px(360.0, 0.0)), plate(&next))).id();
        commands.entity(card).with_children(|p| match &next {
            Honour::Medal(m, xp) => {
                p.spawn((ImageNode::new(art.medal(*m)), Node { width: px(54), height: px(72), ..default() }));
                p.spawn(Node { flex_direction: FlexDirection::Column, row_gap: px(2), ..default() }).with_children(|p| {
                    p.spawn((text(m.name(), 20.0, INK), LetterSpacing::Px(1.5), TextLayout::no_wrap()));
                    p.spawn((text(format!("+{xp} XP"), 15.0, GOLD), LetterSpacing::Px(1.0)));
                });
            }
            Honour::Look(name) => {
                p.spawn(Node { flex_direction: FlexDirection::Column, row_gap: px(2), ..default() }).with_children(|p| {
                    p.spawn((text("NEW IN THE BARRACKS", 11.0, DIM), LetterSpacing::Px(1.8)));
                    p.spawn((text(name.clone(), 19.0, INK), LetterSpacing::Px(1.2), TextLayout::no_wrap()));
                });
            }
        });
    }
    for (entity, mut card, mut at) in &mut cards {
        card.0 += time.delta_secs();
        if card.0 > SECONDS {
            commands.entity(entity).despawn();
            continue;
        }
        // Swings in a little too far and settles. It goes out the same way it came.
        let come = 1.0 - (-card.0 * 9.0).exp() * (card.0 * 11.0).cos();
        let leave = ((card.0 - SECONDS + OUT) / OUT).clamp(0.0, 1.0);
        at.translation = Val2::px(360.0 * (1.0 - come) + 120.0 * leave * leave, 0.0);
        if leave > 0.0 {
            for child in children.iter_descendants(entity) {
                let Ok((text, image)) = colors.get_mut(child) else { continue };
                if let Some(mut t) = text {
                    t.0.set_alpha(1.0 - leave);
                }
                if let Some(mut i) = image {
                    i.color.set_alpha(1.0 - leave);
                }
            }
        }
    }
}

fn plate(honour: &Honour) -> impl Bundle + use<> {
    let edge = match honour {
        Honour::Medal(m, _) if m.team() => GREEN,
        Honour::Medal(..) => GOLD,
        Honour::Look(_) => INK,
    };
    (
        Node { align_items: AlignItems::Center, column_gap: px(12), padding: UiRect::new(px(12), px(18), px(8), px(8)), border: UiRect::right(px(3)), ..default() },
        BackgroundColor(PANEL),
        BorderColor::all(edge),
    )
}

fn text(value: impl Into<String>, size: f32, color: Color) -> impl Bundle {
    (Text::new(value), crate::ui_font(size), TextColor(color))
}
