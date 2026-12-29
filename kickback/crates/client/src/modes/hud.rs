//! The goal of the player under the strip of trenches, the mark of the front on the strip, and a calm sign in the
//! world over the trench it is about. Client only.

use bevy::{prelude::*, text::LetterSpacing};
use kickback_sim::{
    STAND_HEIGHT, Team, World,
    modes, rules,
};

use super::words::{self, Now};
use crate::{
    LocalPlayer, Sim,
    callout::team_color,
    hud::{BADGE, HudRoot, STRIP_WIDTH},
};
use crate::ui::{GOLD, INK, PANEL};

const SHADOW: TextShadow = TextShadow { offset: Vec2::new(0.0, 1.5), color: Color::srgba(0.0, 0.0, 0.0, 0.75) };
const UNITS_PER_METRE: f32 = STAND_HEIGHT / 1.8;

const SIGN: f32 = 30.0;
/// Seconds for which a new goal stays on the screen.
const GOAL_SECONDS: f32 = 7.0;
/// The sign fades out between these distances from the place.
const NEAR: f32 = 380.0;
const FAR: f32 = 700.0;

pub struct ModesHudPlugin;

impl Plugin for ModesHudPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(PostStartup, setup).add_systems(Update, (goal, strip, signs));
    }
}

#[derive(Component)]
struct GoalPlate;
#[derive(Component)]
struct GoalText;
#[derive(Component)]
struct GoalSub;
/// Where the two teams face each other.
#[derive(Component)]
struct FrontMark;
/// The sign over the trench to take or to win back.
#[derive(Component)]
struct Sign;
#[derive(Component)]
struct SignPlate;
#[derive(Component)]
struct SignName;
#[derive(Component)]
struct SignWay;

fn line(value: &str, size: f32, color: Color, spacing: f32) -> impl Bundle {
    (Text::new(value), crate::ui_font(size), TextColor(color), LetterSpacing::Px(spacing), SHADOW)
}

fn setup(mut commands: Commands, root: Single<Entity, With<HudRoot>>) {
    commands
        .spawn((ChildOf(*root), Node { position_type: PositionType::Absolute, top: px(74.0 + BADGE + 38.0), width: percent(100), justify_content: JustifyContent::Center, ..default() }))
        .with_children(|p| {
            p.spawn((GoalPlate, Node { flex_direction: FlexDirection::Column, align_items: AlignItems::Center, row_gap: px(1), padding: UiRect::axes(px(18), px(6)), ..default() }, BackgroundColor(PANEL.with_alpha(0.6)), Visibility::Hidden)).with_children(|p| {
                p.spawn((GoalText, line("", 18.0, INK, 2.2)));
                p.spawn((GoalSub, line("", 12.0, INK.with_alpha(0.8), 1.8)));
            });
        });
    commands.spawn((ChildOf(*root), Node { position_type: PositionType::Absolute, top: px(74), width: percent(100), justify_content: JustifyContent::Center, ..default() })).with_children(|p| {
        p.spawn(Node { width: px(STRIP_WIDTH), height: px(BADGE), ..default() }).with_children(|p| {
            p.spawn((FrontMark, Node { position_type: PositionType::Absolute, top: px(-7), width: px(4), height: px(BADGE + 14.0), ..default() }, BackgroundColor(GOLD), Visibility::Hidden));
        });
    });
    commands
        .spawn((ChildOf(*root), Sign, Node { position_type: PositionType::Absolute, width: px(90), flex_direction: FlexDirection::Column, align_items: AlignItems::Center, row_gap: px(2), display: Display::None, ..default() }))
        .with_children(|p| {
            p.spawn((
                SignPlate,
                Node { min_width: px(SIGN), height: px(SIGN), padding: UiRect::horizontal(px(9)), justify_content: JustifyContent::Center, align_items: AlignItems::Center, border: px(2).all(), border_radius: BorderRadius::all(px(3)), ..default() },
                BackgroundColor(PANEL),
                BorderColor::all(INK),
            ))
            .with_child((SignName, line("", 15.0, INK, 1.2)));
            p.spawn((SignWay, line("", 12.0, INK, 0.5)));
        });
}

#[allow(clippy::type_complexity)]
fn goal(
    sim: Res<Sim>,
    me: Res<LocalPlayer>,
    time: Res<Time>,
    news: Single<&Node, With<crate::callout::Stage>>,
    title: Single<(&mut Text, &mut TextColor), With<GoalText>>,
    plate: Single<(&mut Visibility, &mut BackgroundColor), With<GoalPlate>>,
    sub: Single<(&mut Text, &mut TextColor), (With<GoalSub>, Without<GoalText>)>,
    mut told: Local<(String, f32)>,
) {
    let w = &sim.0;
    let mine = w.soldier(me.0);
    // A spectator reads the goal of the attackers.
    let team = mine.map_or(w.attackers, |s| s.team);
    let shows = !w.scripted() && modes::runs(w) && news.display == Display::None && mine.is_none_or(|s| s.alive);
    let (big, small) = if shows { words::goal(w, team) } else { Default::default() };
    if told.0 != big {
        *told = (big.clone(), 0.0);
    }
    told.1 += time.delta_secs();
    // The second attack has a mark to beat against the clock, so that stays.
    let stays = w.play.mark.is_some() && modes::attacks(w, team);
    let seen = if stays { 1.0 } else { ((GOAL_SECONDS - told.1) / 0.6).clamp(0.0, 1.0) };
    let (mut shown, mut back) = plate.into_inner();
    shown.set_if_neq(if big.is_empty() || seen == 0.0 { Visibility::Hidden } else { Visibility::Inherited });
    back.set_if_neq(BackgroundColor(PANEL.with_alpha(0.6 * seen)));
    let (mut text, mut color) = title.into_inner();
    text.set_if_neq(Text::new(big));
    color.set_if_neq(TextColor(team_color(w, team).mix(&Color::WHITE, 0.45).with_alpha(seen)));
    let (mut text, mut color) = sub.into_inner();
    text.set_if_neq(Text::new(small));
    color.set_if_neq(TextColor(INK.with_alpha(0.8 * seen)));
}

/// Halfway between the two trenches that face each other, or past the end of the row when one team holds them all.
fn front(w: &World) -> f32 {
    let at = |t: Team, end: f32| rules::front(w, t).map_or(end, |k| w.map.fobs[k].x);
    let (near, far) = (w.map.fobs[0].x - 900.0, w.map.fobs[rules::FOBS - 1].x + 900.0);
    (at(w.attackers, near) + at(w.attackers.other(), far)) * 0.5
}

/// The mark glides to its new place when a trench falls.
fn strip(sim: Res<Sim>, time: Res<Time>, mark: Single<(&mut Node, &mut Visibility), With<FrontMark>>, mut at: Local<f32>) {
    let w = &sim.0;
    let (mut node, mut shown) = mark.into_inner();
    shown.set_if_neq(if w.horde.is_none() { Visibility::Inherited } else { Visibility::Hidden });
    *at += (front(w) / w.map.width - *at) * (time.delta_secs() * 3.0).min(1.0);
    node.left = px(*at * STRIP_WIDTH - 2.0);
}

/// What the sign says: where it hangs, its word and its colour.
fn sign(w: &World, team: Team) -> Option<(Vec2, &'static str, Color)> {
    if w.horde.is_some() || !modes::runs(w) || w.scripted() {
        return None;
    }
    let over = |k: usize| w.map.fobs[k] + Vec2::Y * 260.0;
    match words::now(w, team) {
        Now::Raid(k) => Some((over(k), "HOLD", team_color(w, team))),
        Now::Go(k) => Some((over(k), "TAKE", team_color(w, team.other()))),
        Now::Hold => None,
    }
}

#[allow(clippy::type_complexity, clippy::too_many_arguments)]
fn signs(
    sim: Res<Sim>,
    me: Res<LocalPlayer>,
    on_screen: crate::ui::OnScreen,
    mut node: Single<&mut Node, With<Sign>>,
    plate: Single<(&mut BackgroundColor, &mut BorderColor), With<SignPlate>>,
    name: Single<(&mut Text, &mut TextColor), (With<SignName>, Without<SignWay>)>,
    way: Single<(&mut Text, &mut TextColor), (With<SignWay>, Without<SignName>)>,
) {
    let w = &sim.0;
    let size = on_screen.size();
    let shown = w.soldier(me.0).filter(|s| s.alive).and_then(|s| {
        let (at, word, color) = sign(w, s.team)?;
        let screen = on_screen.at(at)?;
        let away = (at.x - s.pos.x).abs();
        let alpha = ((away - NEAR) / (FAR - NEAR)).clamp(0.0, 1.0) * 0.9;
        (alpha > 0.01).then_some((screen, word, color, away, alpha))
    });
    let Some((screen, word, color, away, alpha)) = shown else {
        node.display = Display::None;
        return;
    };
    node.display = Display::Flex;
    // Past the edge of the screen the sign waits at the edge, clear of the scores on top and the health below.
    let x = screen.x.clamp(60.0, size.x - 60.0);
    node.left = px(x - 45.0);
    node.top = px(screen.y.clamp(230.0, (size.y - 330.0).max(230.0)));
    let (mut bg, mut edge) = plate.into_inner();
    bg.0 = PANEL.with_alpha(PANEL.alpha() * alpha);
    *edge = BorderColor::all(color.with_alpha(alpha));
    let (mut text, mut ink) = name.into_inner();
    text.set_if_neq(Text::new(word));
    ink.0 = color.mix(&Color::WHITE, 0.4).with_alpha(alpha);
    let metres = format!("{:.0} M", away / UNITS_PER_METRE);
    let (mut text, mut ink) = way.into_inner();
    text.set_if_neq(Text::new(if screen.x < x { format!("<  {metres}") } else if screen.x > x { format!("{metres}  >") } else { metres }));
    ink.0 = INK.with_alpha(alpha);
}
