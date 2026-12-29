//! What the farm writes over the game: the wave, the scrap and the radio on top, the mates on the left, what the hands can
//! do at a marked place, the upgrades to pick from, and a card for each kind of enemy that is new.

use bevy::{picking::hover::Hovered, prelude::*, text::LetterSpacing};
use kickback_sim::{
    MAX_HEALTH, Soldier,
    emplacements::MAN_REACH,
    horde::{self, Act, BuildKind, Horde, Perk, Phase, SITES, WAVES, Work, dead::Kind, map},
    rules,
};

use super::{Screen, act, clock, panel, playing};
use crate::{
    LocalPlayer, Sim,
    camera::MainCamera,
    hints::Known,
    menu::MenuOpen,
    ui::{DIM, GOLD, INK, RUST, caps, text},
};
pub(super) use crate::ui::PANEL;

pub(super) const SHADOW: TextShadow = TextShadow { offset: Vec2::new(0.0, 1.5), color: Color::srgba(0.0, 0.0, 0.0, 0.8) };
pub(super) const TRACK: Color = Color::srgba(0.93, 0.92, 0.88, 0.16);
pub(super) const BLOOD: Color = Color::srgb(0.88, 0.16, 0.12);
const TITLE_SECONDS: f32 = 3.0;
const CARD_SECONDS: f32 = 5.0;
const CARD_WIDTH: f32 = 270.0;
const PROMPT_WIDTH: f32 = 420.0;
/// A bar this low is painted as a warning.
const LOW: f32 = 0.35;

pub struct HudPlugin;

impl Plugin for HudPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(PostStartup, setup)
            .add_systems(Update, (frame, title, (top, mates, perks, upgrades, hover, prompt, edges, card).run_if(playing)))
            .add_observer(pick);
    }
}

#[derive(Component)]
struct Root;

/// A line of the panel on top.
#[derive(Component, Clone, Copy, PartialEq)]
enum Line {
    Wave,
    Count,
    CountWord,
    Scrap,
    Radio,
    Start,
}

#[derive(Component)]
struct RadioFill;

/// The row about the start of the wave. It is there only between two waves.
#[derive(Component)]
struct StartRow;

#[derive(Component)]
struct Mates;
#[derive(Component)]
struct Perks;
#[derive(Component)]
struct Title;
/// True for the big line.
#[derive(Component)]
struct TitleText(bool);
#[derive(Component)]
struct FoeCard;
#[derive(Component)]
struct Offer;
/// One of the three upgrades. While the mouse is on it a click must not fire the gun.
#[derive(Component)]
pub struct Card(u8);
#[derive(Component)]
struct Prompt;
#[derive(Component)]
struct PromptFill;
/// Points to the enemies who are out of the picture, on the left or on the right.
#[derive(Component)]
struct Edge(f32);
#[derive(Component)]
struct EdgeText {
    side: f32,
    big: bool,
}

/// The names of the upgrades and how often each was taken.
pub fn stacked(perks: &[Perk]) -> Vec<(&'static str, usize)> {
    Perk::ALL.into_iter().map(|p| (p.name(), perks.iter().filter(|q| **q == p).count())).filter(|(_, n)| *n > 0).collect()
}

fn over() -> Node {
    Node { position_type: PositionType::Absolute, width: percent(100), ..default() }
}

pub(super) fn key(p: &mut ChildSpawnerCommands, name: &str, color: Color) {
    p.spawn(crate::ui::keycap(name, 14.0, color));
}

fn setup(mut commands: Commands, camera: Single<Entity, With<IsDefaultUiCamera>>) {
    let root = commands.spawn((Root, Node { height: percent(100), ..over() }, UiTargetCamera(*camera), GlobalZIndex(31), Visibility::Hidden)).id();
    commands.entity(root).with_children(|p| {
        p.spawn(Node { top: px(14), flex_direction: FlexDirection::Column, align_items: AlignItems::Center, row_gap: px(9), ..over() }).with_children(|p| {
            p.spawn((Node { width: px(470), align_items: AlignItems::Center, padding: UiRect::new(px(18), px(18), px(5), px(7)), ..default() }, BackgroundColor(PANEL))).with_children(|p| {
                p.spawn(Node { flex_grow: 1.0, flex_basis: px(0), ..default() }).with_child((Line::Wave, caps("", 15.0, INK), TextLayout::no_wrap()));
                p.spawn(Node { flex_direction: FlexDirection::Column, align_items: AlignItems::Center, ..default() }).with_children(|p| {
                    p.spawn((Line::Count, text("", 34.0, INK), TextLayout::no_wrap()));
                    p.spawn((Line::CountWord, caps("", 11.0, DIM), TextLayout::no_wrap()));
                });
                p.spawn(Node { flex_grow: 1.0, flex_basis: px(0), justify_content: JustifyContent::FlexEnd, align_items: AlignItems::Baseline, column_gap: px(8), ..default() }).with_children(|p| {
                    p.spawn(caps("SCRAP", 12.0, DIM));
                    p.spawn((Line::Scrap, text("", 24.0, INK), TextLayout::no_wrap()));
                });
            });
            p.spawn(Node { align_items: AlignItems::Center, column_gap: px(12), ..default() }).with_children(|p| {
                p.spawn((Line::Radio, caps("", 13.0, INK), SHADOW, TextLayout::no_wrap()));
                p.spawn((Node { width: px(300), height: px(8), ..default() }, BackgroundColor(TRACK))).with_child((RadioFill, Node { height: percent(100), ..default() }, BackgroundColor(INK)));
            });
            p.spawn((StartRow, Node { align_items: AlignItems::Center, column_gap: px(9), ..default() })).with_children(|p| {
                key(p, "ENTER", GOLD);
                p.spawn((Line::Start, caps("", 14.0, INK), SHADOW, TextLayout::no_wrap()));
            });
        });

        p.spawn((Mates, Node { position_type: PositionType::Absolute, left: px(24), top: px(18), flex_direction: FlexDirection::Column, row_gap: px(7), ..default() }));
        p.spawn((Perks, Node { position_type: PositionType::Absolute, left: px(24), bottom: px(104), max_width: px(300), flex_wrap: FlexWrap::Wrap, column_gap: px(5), row_gap: px(5), ..default() }));

        p.spawn((Title, Node { top: percent(21), flex_direction: FlexDirection::Column, align_items: AlignItems::Center, row_gap: px(2), ..over() }, Visibility::Hidden)).with_children(|p| {
            p.spawn((TitleText(true), text("", 46.0, INK), LetterSpacing::Px(4.0), SHADOW, TextLayout::no_wrap()));
            p.spawn((TitleText(false), text("", 18.0, INK), LetterSpacing::Px(0.5), SHADOW, TextLayout::no_wrap()));
        });

        p.spawn((
            FoeCard,
            Node { position_type: PositionType::Absolute, right: px(24), top: percent(25), width: px(CARD_WIDTH), flex_direction: FlexDirection::Column, row_gap: px(3), padding: UiRect::axes(px(15), px(9)), border: UiRect::left(px(3)), ..default() },
            BorderColor::all(RUST),
            BackgroundColor(PANEL),
            Visibility::Hidden,
            UiTransform::default(),
        ));

        for side in [-1.0, 1.0] {
            let place = if side < 0.0 { Node { left: px(22), ..default() } } else { Node { right: px(22), ..default() } };
            let from = if side < 0.0 { FlexDirection::Row } else { FlexDirection::RowReverse };
            p.spawn((Edge(side), Node { position_type: PositionType::Absolute, top: percent(46), flex_direction: from, align_items: AlignItems::Center, column_gap: px(14), ..place }, Visibility::Hidden, UiTransform::default())).with_children(|p| {
                // Two sides of a turned square make the arrow.
                p.spawn((Node { width: px(20), height: px(20), border: UiRect::new(px(0), px(4), px(4), px(0)), ..default() }, BorderColor::all(RUST), UiTransform::from_rotation(Rot2::degrees(if side < 0.0 { 135.0 } else { -45.0 }))));
                p.spawn(Node { flex_direction: FlexDirection::Column, align_items: if side < 0.0 { AlignItems::FlexStart } else { AlignItems::FlexEnd }, ..default() }).with_children(|p| {
                    p.spawn((EdgeText { side, big: true }, text("", 26.0, INK), SHADOW, TextLayout::no_wrap()));
                    p.spawn((EdgeText { side, big: false }, caps("", 12.0, RUST), SHADOW, TextLayout::no_wrap()));
                });
            });
        }

        p.spawn((Prompt, Node { position_type: PositionType::Absolute, width: px(PROMPT_WIDTH), flex_direction: FlexDirection::Column, align_items: AlignItems::Center, row_gap: px(6), ..default() }, Visibility::Hidden));
        p.spawn((Offer, Node { bottom: px(26), flex_direction: FlexDirection::Column, align_items: AlignItems::Center, row_gap: px(9), ..over() }, UiTransform::default()));
    });
}

fn frame(sim: Res<Sim>, screen: Res<Screen>, menu: Res<MenuOpen>, mut root: Single<&mut Visibility, With<Root>>) {
    let on = sim.0.horde.is_some() && *screen == Screen::None && !menu.0;
    root.set_if_neq(if on { Visibility::Inherited } else { Visibility::Hidden });
}

/// The words for a new part of the night.
fn words(h: &Horde) -> (String, &'static str) {
    match h.phase {
        Phase::Build if h.wave == 1 && h.night > 1 => (format!("NIGHT {}", h.night), "They are more, and tougher."),
        Phase::Build if h.wave == 1 => ("DUSK".into(), "Build and take a gun. They come over the fields."),
        Phase::Build => (format!("WAVE {} HELD", h.wave - 1), "Repair, refuel, reload."),
        Phase::Fight if h.wave == WAVES => ("THE LAST WAVE".into(), "The relief comes at dawn."),
        Phase::Fight => (format!("WAVE {}", h.wave), if h.wave == 1 { "Keep them away from the radio." } else { "" }),
        Phase::Won => ("DAWN".into(), "The relief is here."),
        Phase::Lost => ("THE FARM IS LOST".into(), ""),
    }
}

/// A new part of the night, once and without hurry.
fn title(
    sim: Res<Sim>,
    screen: Res<Screen>,
    time: Res<Time>,
    mut card: Single<&mut Visibility, With<Title>>,
    mut lines: Query<(&TitleText, &mut Text, &mut TextColor, &mut TextShadow)>,
    mut last: Local<Option<(Phase, u32, u32)>>,
    mut age: Local<f32>,
) {
    let Some(h) = sim.0.horde.as_deref().filter(|_| *screen != Screen::Lobby) else {
        *last = None;
        return;
    };
    *age += time.delta_secs();
    let now = Some((h.phase, h.wave, h.night));
    if *last != now {
        (*last, *age) = (now, 0.0);
        let (big, small) = words(h);
        for (line, mut value, ..) in &mut lines {
            value.0 = if line.0 { big.clone() } else { small.into() };
        }
    }
    let on = *age < TITLE_SECONDS;
    card.set_if_neq(if on { Visibility::Inherited } else { Visibility::Hidden });
    if !on {
        return;
    }
    for (line, _, mut tint, mut shadow) in &mut lines {
        let start = if line.0 { 0.0 } else { 0.5 };
        let alpha = ((*age - start) / 0.7).clamp(0.0, 1.0) * ((TITLE_SECONDS - *age) / 0.9).clamp(0.0, 1.0);
        tint.0 = INK.with_alpha(alpha);
        shadow.color = SHADOW.color.with_alpha(0.8 * alpha);
    }
}

/// What `top` saw last, to show a change.
#[derive(Default)]
struct Seen {
    scrap: u32,
    radio: f32,
    /// Seconds left of the glow after new scrap, and after a hit on the radio.
    paid: f32,
    hurt: f32,
}

fn top(
    sim: Res<Sim>,
    me: Res<LocalPlayer>,
    time: Res<Time>,
    mut lines: Query<(&Line, &mut Text, &mut TextColor)>,
    fill: Single<(&mut Node, &mut BackgroundColor), With<RadioFill>>,
    mut start: Single<&mut Node, (With<StartRow>, Without<RadioFill>)>,
    mut seen: Local<Seen>,
) {
    let w = &sim.0;
    let h = w.horde.as_deref().unwrap();
    let radio = h.builds[0];
    let hp = if radio.level == 0 { 0.0 } else { radio.hp };
    let dt = time.delta_secs();
    seen.paid = if h.scrap > seen.scrap { 0.9 } else { (seen.paid - dt).max(0.0) };
    seen.hurt = if hp < seen.radio { 0.8 } else { (seen.hurt - dt).max(0.0) };
    (seen.scrap, seen.radio) = (h.scrap, hp);

    let build = h.phase == Phase::Build;
    let left = h.to_come as usize + h.dead.len();
    let waits = h.farmers.iter().filter(|f| !f.ready && w.soldier(f.id).is_some_and(|s| !s.is_bot)).count();
    let ready = h.farmer(me.0).is_some_and(|f| f.ready);
    let alarm = RUST.mix(&INK, 0.5 + 0.5 * (time.elapsed_secs() * 7.0).sin());
    for (line, mut value, mut tint) in &mut lines {
        let (now, color) = match line {
            Line::Wave => (if h.wave == WAVES { "LAST WAVE".into() } else { format!("WAVE {} OF {WAVES}", h.wave) }, INK),
            Line::Count if build => (clock(h.left.ceil()), if h.left < 6.0 { GOLD } else { INK }),
            Line::Count => (left.to_string(), INK),
            Line::CountWord => (if build { "TO BUILD" } else { "DEAD LEFT" }.into(), DIM),
            Line::Scrap => (h.scrap.to_string(), INK.mix(&GOLD, seen.paid.min(1.0))),
            Line::Radio => (if radio.level == horde::TOP_LEVEL { "STRONG RADIO" } else { "RADIO" }.into(), if hp < LOW || seen.hurt > 0.0 { alarm } else { INK }),
            Line::Start if ready && waits > 0 => (format!("READY. WAITING FOR {waits}"), DIM),
            Line::Start => ("START NOW".into(), INK),
        };
        value.set_if_neq(Text::new(now));
        tint.set_if_neq(TextColor(color));
    }
    let (mut node, mut back) = fill.into_inner();
    let width = percent(hp * 100.0);
    if node.width != width {
        node.width = width;
    }
    back.set_if_neq(BackgroundColor(if hp < LOW { RUST } else { INK.mix(&RUST, seen.hurt.min(1.0)) }));
    let display = if build { Display::Flex } else { Display::None };
    if start.display != display {
        start.display = display;
    }
}

/// How one of the others is, as it stands in the list.
#[derive(PartialEq)]
struct Mate {
    name: String,
    /// Health in twelfths.
    health: u8,
    state: String,
    color: Color,
}

fn mates(mut commands: Commands, sim: Res<Sim>, me: Res<LocalPlayer>, list: Single<Entity, With<Mates>>, mut last: Local<Vec<Mate>>) {
    let w = &sim.0;
    let h = w.horde.as_deref().unwrap();
    let here = w.soldier(me.0).map_or(0.0, |s| s.pos.x);
    let others = h.farmers.iter().filter(|f| f.id != me.0).filter_map(|f| Some((f, w.soldier(f.id)?)));
    let now: Vec<Mate> = others
        .map(|(f, s)| {
            let way = if s.pos.x < here { "LEFT" } else { "RIGHT" };
            let does = h.jobs.of(f.id).map(|k| k.name().to_string()).or(f.load.map(|l| format!("BRINGS {}", l.name())));
            let (state, color) = match () {
                _ if f.out => ("OUT OF THIS WAVE".into(), DIM),
                _ if !s.alive && s.revive > 0.0 => ("GETS UP".into(), GOLD),
                _ if !s.alive => (format!("DOWN  {:.0}  {way}", s.respawn_in.max(0.0).ceil()), BLOOD),
                _ if f.held > 0 => (format!("HELD  {way}"), BLOOD),
                _ if h.phase == Phase::Build && f.ready && !s.is_bot => ("READY".into(), GOLD),
                _ if does.is_some() => (does.unwrap_or_default(), DIM),
                _ if f.bites > 0 => ("BITTEN".into(), GOLD),
                _ => (String::new(), if s.health < MAX_HEALTH * LOW { GOLD } else { INK }),
            };
            Mate { name: s.name.to_uppercase(), health: if s.alive { (s.health / MAX_HEALTH * 12.0).ceil().clamp(1.0, 12.0) as u8 } else { 0 }, state, color }
        })
        .collect();
    if *last == now {
        return;
    }
    commands.entity(*list).despawn_children().with_children(|p| {
        for m in &now {
            p.spawn((Node { align_items: AlignItems::Center, column_gap: px(10), padding: UiRect::new(px(10), px(14), px(4), px(5)), border: UiRect::left(px(2)), ..default() }, BorderColor::all(m.color), BackgroundColor(PANEL.with_alpha(0.5)))).with_children(|p| {
                p.spawn((Node { width: px(54), height: px(5), ..default() }, BackgroundColor(TRACK)))
                    .with_child((Node { width: percent(m.health as f32 / 12.0 * 100.0), height: percent(100), ..default() }, BackgroundColor(m.color)));
                p.spawn((caps(m.name.clone(), 13.0, if m.health == 0 { DIM } else { INK }), TextLayout::no_wrap()));
                if !m.state.is_empty() {
                    p.spawn((caps(m.state.clone(), 13.0, m.color), TextLayout::no_wrap()));
                }
            });
        }
    });
    *last = now;
}

fn perks(mut commands: Commands, sim: Res<Sim>, me: Res<LocalPlayer>, list: Single<Entity, With<Perks>>, mut last: Local<Vec<Perk>>) {
    let mine = sim.0.horde.as_deref().unwrap().farmer(me.0).map_or(&[][..], |f| &f.perks);
    if *last == mine {
        return;
    }
    *last = mine.to_vec();
    commands.entity(*list).despawn_children().with_children(|p| {
        for (name, n) in stacked(mine) {
            let label = if n > 1 { format!("{name} x{n}") } else { name.into() };
            p.spawn((Node { padding: UiRect::new(px(8), px(8), px(2), px(3)), border: UiRect::bottom(px(1.5)), ..default() }, BorderColor::all(GOLD.with_alpha(0.7)), BackgroundColor(PANEL))).with_child((caps(label, 11.0, INK), TextLayout::no_wrap()));
        }
    });
}

/// The three upgrades. The keys work too: `super` reads them.
fn upgrades(
    mut commands: Commands,
    sim: Res<Sim>,
    me: Res<LocalPlayer>,
    time: Res<Time>,
    row: Single<(Entity, &mut UiTransform), With<Offer>>,
    mut last: Local<Option<[Perk; 3]>>,
    mut age: Local<f32>,
) {
    let farmer = sim.0.horde.as_deref().unwrap().farmer(me.0);
    let offer = farmer.and_then(|f| f.offer);
    let (entity, mut slide) = row.into_inner();
    *age += time.delta_secs();
    let rise = 40.0 * (1.0 - (*age / 0.35).min(1.0)).powi(3);
    slide.set_if_neq(UiTransform::from_translation(Val2::px(0.0, rise)));
    if *last == offer {
        return;
    }
    (*last, *age) = (offer, 0.0);
    commands.entity(entity).despawn_children();
    let (Some(offer), Some(farmer)) = (offer, farmer) else { return };
    commands.entity(entity).with_children(|p| {
        p.spawn((caps("PICK ONE", 14.0, INK), SHADOW));
        p.spawn(Node { column_gap: px(10), ..default() }).with_children(|p| {
            for (k, perk) in offer.into_iter().enumerate() {
                p.spawn((
                    Card(k as u8),
                    Hovered::default(),
                    Node { width: px(200), min_height: px(116), flex_direction: FlexDirection::Column, row_gap: px(7), padding: UiRect::axes(px(14), px(12)), border: UiRect::top(px(3)), ..default() },
                    BorderColor::all(GOLD.with_alpha(0.6)),
                    BackgroundColor(PANEL.with_alpha(0.88)),
                ))
                .with_children(|p| {
                    p.spawn(Node { align_items: AlignItems::Center, column_gap: px(10), ..default() }).with_children(|p| {
                        key(p, &(k + 1).to_string(), GOLD);
                        p.spawn((text(perk.name(), 18.0, INK), LetterSpacing::Px(1.0), TextLayout::no_wrap()));
                    });
                    p.spawn(text(perk.text(), 15.0, DIM));
                    if farmer.perks.contains(&perk) {
                        p.spawn(caps("ADDS TO YOURS", 11.0, GOLD));
                    }
                });
            }
        });
    });
}

fn hover(mut cards: Query<(&Hovered, &mut BorderColor, &mut BackgroundColor), (With<Card>, Changed<Hovered>)>) {
    for (hovered, mut border, mut back) in &mut cards {
        let on = hovered.get();
        *border = BorderColor::all(if on { GOLD } else { GOLD.with_alpha(0.6) });
        back.0 = if on { PANEL.mix(&GOLD, 0.14).with_alpha(0.94) } else { PANEL.with_alpha(0.88) };
    }
}

fn pick(click: On<PointerClick>, cards: Query<&Card>, mut commands: Commands) {
    if let Ok(card) = cards.get(click.entity) {
        act(&mut commands, Act::Pick(card.0));
    }
}

/// What E does at the marked place in reach and what it costs, on the ground under it.
#[allow(clippy::too_many_arguments)]
fn prompt(
    mut commands: Commands,
    sim: Res<Sim>,
    me: Res<LocalPlayer>,
    on_screen: crate::ui::OnScreen,
    plate: Single<(Entity, &mut Node, &mut Visibility), (With<Prompt>, Without<PromptFill>)>,
    mut fills: Query<&mut Node, With<PromptFill>>,
    mut last: Local<Option<(usize, Work, u32, bool)>>,
) {
    let w = &sim.0;
    let h = w.horde.as_deref().unwrap();
    // E helps a mate up first, and takes what lies here.
    let free = h.jobs.of(me.0).is_none() && h.farmer(me.0).is_some_and(|f| f.load.is_none()) && panel::near(w, h, me.0).is_none();
    // At a gun E mans it, unless there is scrap to build with.
    let gun = |s: &Soldier| !horde::hammers(w, s) && w.emplacements.iter().any(|e| e.gun.is_some() && e.pos(&w.map).distance(s.pos) < MAN_REACH);
    let hands = w.soldier(me.0).filter(|s| free && s.alive && !gun(s) && s.mount.is_none() && rules::patient_of(w, s).is_none());
    let site = hands.and_then(|s| horde::site_at(s.pos.x));
    let now = site.and_then(|k| horde::work(h, k, me.0).map(|(work, price)| (k, work, price, h.scrap >= price)));
    let (entity, mut node, mut shown) = plate.into_inner();
    shown.set_if_neq(if now.is_some() { Visibility::Inherited } else { Visibility::Hidden });
    let Some((k, work, price, enough)) = now else {
        *last = None;
        return;
    };
    if let Some(p) = on_screen.at(map::ground(&w.map, SITES[k].x) - Vec2::Y * 26.0) {
        (node.left, node.top) = (px(p.x - PROMPT_WIDTH * 0.5), px(p.y));
    }
    for mut fill in &mut fills {
        fill.width = percent(h.builds[k].work * 100.0);
    }
    if *last == now {
        return;
    }
    *last = now;
    let kind: BuildKind = SITES[k].kind;
    let what = match work {
        Work::Build => kind.name().to_string(),
        Work::Repair => format!("REPAIR {}", kind.name()),
        Work::Upgrade => format!("UPGRADE {}", kind.name()),
    };
    let ink = if enough { INK } else { DIM };
    commands.entity(entity).despawn_children().with_children(|p| {
        p.spawn((Node { align_items: AlignItems::Center, column_gap: px(11), padding: UiRect::axes(px(12), px(6)), ..default() }, BackgroundColor(PANEL))).with_children(|p| {
            p.spawn(crate::ui::key(crate::pad::Act::Use, 14.0, if enough { GOLD } else { DIM }));
            p.spawn((caps(what, 16.0, ink), TextLayout::no_wrap()));
            p.spawn((text(price.to_string(), 19.0, if enough { GOLD } else { RUST }), TextLayout::no_wrap()));
            if !enough {
                p.spawn((caps("NOT ENOUGH SCRAP", 11.0, DIM), TextLayout::no_wrap()));
            }
        });
        p.spawn((Node { width: px(180), height: px(4), ..default() }, BackgroundColor(TRACK))).with_child((PromptFill, Node { width: percent(0), height: percent(100), ..default() }, BackgroundColor(GOLD)));
    });
}

/// How many are still out of the picture on each side, and the worst of them.
fn edges(
    sim: Res<Sim>,
    time: Res<Time>,
    camera: Single<(&Camera, &GlobalTransform), With<MainCamera>>,
    mut arrows: Query<(&Edge, &mut Visibility, &mut UiTransform)>,
    mut lines: Query<(&EdgeText, &mut Text)>,
) {
    let w = &sim.0;
    let h = w.horde.as_deref().unwrap();
    let (camera, transform) = *camera;
    let Some(view) = camera.logical_viewport_size() else { return };
    let side = |at: Vec2| {
        let x = camera.world_to_viewport(transform, at.extend(0.0)).map_or(0.5 * view.x, |p| p.x);
        if x < 0.0 { -1.0 } else if x > view.x { 1.0 } else { 0.0 }
    };
    let far: Vec<(f32, Kind)> = h.dead.iter().map(|z| (side(z.pos), z.kind)).collect();
    let on = |edge: f32| far.iter().filter(move |f| f.0 == edge);
    for (edge, mut shown, mut push) in &mut arrows {
        shown.set_if_neq(if on(edge.0).next().is_some() { Visibility::Inherited } else { Visibility::Hidden });
        push.translation = Val2::px(edge.0 * 4.0 * (time.elapsed_secs() * 3.0).sin(), 0.0);
    }
    for (line, mut value) in &mut lines {
        let worst = on(line.side).map(|f| f.1).filter(|k| *k != Kind::Walker).max_by_key(|k| *k as usize);
        value.set_if_neq(Text::new(if line.big { on(line.side).count().to_string() } else { worst.map_or("", Kind::name).into() }));
    }
}

/// Introduces each kind of enemy once ever, when the player sees it for the first time.
fn card(
    mut commands: Commands,
    sim: Res<Sim>,
    time: Res<Time>,
    card: Single<(Entity, &mut Visibility, &mut UiTransform), With<FoeCard>>,
    camera: Single<(&Transform, &Projection), With<MainCamera>>,
    mut known: ResMut<Known>,
    mut left: Local<f32>,
) {
    let (entity, mut shown, mut slide) = card.into_inner();
    let Projection::Orthographic(o) = camera.1 else { return };
    let (center, half) = (camera.0.translation.x, o.area.width() * 0.45);
    *left = (*left - time.delta_secs()).max(0.0);
    let new = sim.0.horde.as_deref().unwrap().dead.iter().filter(|z| (z.pos.x - center).abs() < half).map(|z| z.kind).find(|k| !known.has(k.name()));
    if *left == 0.0
        && let Some(kind) = new
    {
        known.learn(kind.name());
        *left = CARD_SECONDS;
        commands.entity(entity).despawn_children().with_children(|p| {
            p.spawn((text(kind.name(), 19.0, INK), LetterSpacing::Px(2.5)));
            p.spawn(text(kind.advice(), 15.0, DIM));
        });
    }
    shown.set_if_neq(if *left > 0.0 { Visibility::Inherited } else { Visibility::Hidden });
    let edge = ((CARD_SECONDS - *left) / 0.35).min(*left / 0.35).clamp(0.0, 1.0);
    slide.translation = Val2::px((CARD_WIDTH + 40.0) * (1.0 - edge).powi(2), 0.0);
}
