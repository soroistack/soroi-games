//! What the hands work with: the panel of a place of work, with the needle and what only its crew gets to know, the line about
//! the load in the arms, and what E does at a thing that lies or stands in reach.

use bevy::{prelude::*};
use kickback_sim::{
    Event, MAX_HEALTH, PlayerId, World as SimWorld,
    horde::{
        Horde, Phase, SITES,
        dead::{News, What},
        jobs::{GREEN, HANDS_REACH, LISTEN, Load, MAKES, STROKES, Station, TUNED, green, needle},
        map::{self, POSTS},
    },
    rules,
};

use super::{
    Screen,
    hud::{BLOOD, PANEL, SHADOW, TRACK, key},
    marks::FEW,
    playing,
};
use crate::{
    pad::Act,
    LocalPlayer, Sim, SimEvent,
    menu::MenuOpen,
    ui::{DIM, GOLD, GOOD, INK, RUST, caps, text},
};

const WIDTH: f32 = 460.0;
const BAR: f32 = 300.0;
const PROMPT_WIDTH: f32 = 420.0;
/// The can runs over from this tilt on.
const SPILLS: f32 = 0.72;

pub struct PanelPlugin;

impl Plugin for PanelPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(PostStartup, setup).add_systems(Update, (frame, (panel, prompt).run_if(playing)).chain());
    }
}

#[derive(Component)]
struct Root;
#[derive(Component)]
struct Panel;
#[derive(Component)]
struct Needle;
#[derive(Component)]
struct Share;
#[derive(Component)]
struct Big;
#[derive(Component)]
struct Back;
#[derive(Component)]
struct Prompt;

fn setup(mut commands: Commands, camera: Single<Entity, With<IsDefaultUiCamera>>) {
    let full = Node { position_type: PositionType::Absolute, width: percent(100), height: percent(100), ..default() };
    commands.spawn((Root, full, UiTargetCamera(*camera), GlobalZIndex(32), Visibility::Hidden)).with_children(|p| {
        p.spawn((Panel, Node { position_type: PositionType::Absolute, flex_direction: FlexDirection::Column, align_items: AlignItems::Center, row_gap: px(7), padding: UiRect::axes(px(16), px(9)), max_width: px(WIDTH), ..default() }, BackgroundColor(PANEL), Visibility::Hidden));
        p.spawn((Prompt, Node { position_type: PositionType::Absolute, width: px(PROMPT_WIDTH), flex_direction: FlexDirection::Column, align_items: AlignItems::Center, row_gap: px(3), ..default() }, Visibility::Hidden));
    });
}

fn frame(sim: Res<Sim>, screen: Res<Screen>, menu: Res<MenuOpen>, mut root: Single<&mut Visibility, With<Root>>) {
    let on = sim.0.horde.is_some() && *screen == Screen::None && !menu.0;
    root.set_if_neq(if on { Visibility::Inherited } else { Visibility::Hidden });
}

#[derive(PartialEq, Clone, Copy)]
enum Bar {
    None,
    /// Strike while the needle is in the green part around this.
    Strokes(f32),
    Tilt,
    Dial,
}

/// What stands in the panel. It is built again only when this changes; the needle moves by itself.
#[derive(PartialEq)]
struct View {
    title: String,
    task: &'static str,
    /// The choices, which one is picked, and whether there is any of it.
    chips: Vec<(String, bool, bool)>,
    bar: Bar,
    /// Good strokes so far, and how many it takes.
    pips: (u8, u8),
    lines: Vec<(String, Color)>,
    keys: Vec<(&'static str, &'static str)>,
}

/// Percent in steps of five, so a line does not change all the time.
fn share(v: f32) -> i32 {
    (v * 20.0).round() as i32 * 5
}

fn side(x: f32) -> &'static str {
    if x < 0.0 { "LEFT" } else { "RIGHT" }
}

fn working(w: &SimWorld, h: &Horde, me: PlayerId, k: Station) -> View {
    let c = h.jobs.crew(k);
    let name = |id: PlayerId| w.soldier(id).map_or(String::new(), |s| s.name.to_uppercase());
    let mut v = View {
        title: k.name().into(),
        task: "",
        chips: Vec::new(),
        bar: Bar::Strokes(green(k, c.step)),
        pips: (c.step, STROKES[k as usize]),
        lines: Vec::new(),
        keys: vec![("CLICK", "in the green")],
    };
    match k {
        Station::Medic => {
            for s in h.farmers.iter().filter_map(|f| w.soldier(f.id)) {
                let bites = h.farmer(s.id).map_or(0, |f| f.bites);
                if !s.alive {
                    v.lines.push((format!("{} IS DOWN, {}", name(s.id), side(s.pos.x - k.x())), BLOOD));
                } else if bites > 0 || s.health < MAX_HEALTH * 0.7 {
                    let bitten = match bites {
                        0 => String::new(),
                        1 => ", 1 BITE".into(),
                        n => format!(", {n} BITES"),
                    };
                    v.lines.push((format!("{} {}%{bitten}", name(s.id), share(s.health / MAX_HEALTH)), GOLD));
                }
            }
            if v.lines.is_empty() {
                v.lines.push(("ALL ARE WELL. PACKS A MEDKIT".into(), DIM));
            }
        }
        Station::Radio => {
            v.bar = Bar::Dial;
            v.pips = (0, 0);
            v.chips = vec![("LISTEN".into(), c.pick == 0, true), ("CALL SUPPLIES".into(), c.pick == 1, !h.jobs.called)];
            if let Some(n) = h.jobs.news {
                v.lines.push((format!("{} FROM THE {}. WORST: {}", n.count, side(n.side), n.worst.name()), GOLD));
            }
            if h.jobs.drop_in > 0.0 {
                v.lines.push((format!("SUPPLIES LAND IN {:.0}", h.jobs.drop_in.ceil()), GOOD));
            } else if c.pick == 1 && h.jobs.called {
                v.lines.push(("NO SECOND DROP IN THIS WAVE".into(), RUST));
            }
            v.keys = vec![("A D", "turn"), ("SHIFT", "slowly"), ("W S", "listen or call")];
        }
        Station::Power => {
            let pours = h.farmer(me).is_some_and(|f| f.load == Some(Load::Fuel));
            if pours {
                (v.bar, v.pips) = (Bar::Tilt, (0, 0));
                v.keys = vec![("HOLD CLICK", "not into the red")];
            } else if h.jobs.on {
                v.pips = (0, 0);
            }
            if !h.jobs.on {
                v.lines.push(("NO LAMPS, NO SENTRY GUNS".into(), RUST));
            }
            v.lines.push((format!("FUEL {}%", share(h.jobs.fuel)), if h.jobs.fuel < 0.25 { RUST } else { INK }));
            v.lines.push((format!("HEAT {}%", share(h.jobs.strain)), if h.jobs.strain > 0.6 { RUST } else { INK }));
        }
        Station::Store => {
            v.chips = [Load::Belts, Load::Fuel].map(|l| (format!("{} {}", l.name(), h.jobs.stock[l as usize]), l == Load::Belts, h.jobs.stock[l as usize] > 0)).to_vec();
            let color = |n: u16| if n < FEW { RUST } else { INK };
            let guns = POSTS.iter().zip(&w.emplacements).zip(h.guns).filter(|((_, e), _)| e.x > 0.0);
            let sentries = h.jobs.sentries.iter().map(|q| (q.ammo, format!("SENTRY {}", side(q.at.x - map::RADIO))));
            let mut low: Vec<_> = guns.map(|((p, _), n)| (n, p.name.to_string())).chain(sentries).collect();
            low.sort_by_key(|g| g.0);
            v.lines = low.into_iter().take(3).map(|(n, name)| (format!("{name} {n}"), color(n))).collect();
        }
        Station::Bench => {
            v.chips = MAKES.iter().enumerate().map(|(n, (load, price))| (format!("{} {price}", load.name()), c.pick as usize == n, c.part > 0.0 || h.scrap >= *price)).collect();
            let mut worn: Vec<_> = SITES.iter().zip(&h.builds).filter(|(_, b)| b.level > 0 && b.hp < 0.9).collect();
            worn.sort_by(|a, b| a.1.hp.total_cmp(&b.1.hp));
            v.lines = worn.into_iter().take(2).map(|(s, b)| (format!("{} {} {}%", side(s.x - map::RADIO), s.kind.name(), share(b.hp)), if b.hp < 0.4 { RUST } else { GOLD })).collect();
            if v.lines.is_empty() {
                v.lines.push(("EVERYTHING HOLDS".into(), DIM));
            }
            if c.part == 0.0 {
                v.keys.push(("W S", "what to make"));
            }
        }
    }
    v.keys.push(("E", "leave"));
    v
}

/// The panel for hands that are not at a station: the load in them.
fn carrying(w: &SimWorld, h: &Horde, me: PlayerId) -> Option<View> {
    w.soldier(me).filter(|s| s.alive)?;
    let load = h.farmer(me)?.load?;
    Some(View { title: load.name().into(), task: if load == Load::Sentry { load.goes() } else { "" }, chips: Vec::new(), bar: Bar::None, pips: (0, 0), lines: Vec::new(), keys: vec![("E", "give it or put it down")] })
}

/// The parts that move all the time: the needle, the thin bar under it, and the big number.
fn moving(h: &Horde, k: Station, bar: Bar, clock: f32) -> (f32, f32, Color, String) {
    let c = h.jobs.crew(k);
    match bar {
        Bar::None => (0.0, 0.0, INK, String::new()),
        Bar::Strokes(_) => (needle(clock), 0.0, INK, String::new()),
        Bar::Tilt => (c.part, c.clock, GOLD, String::new()),
        Bar::Dial => {
            let off = (c.part - h.jobs.frequency(h.wave, h.seconds)).abs();
            let word = if c.clock > 0.0 { "HOLD IT THERE" } else if off < 0.12 { "VOICES" } else { "NOISE" };
            if off < TUNED { (c.part, c.clock / LISTEN, GOOD, word.into()) } else { (c.part, (1.0 - off / 0.4).max(0.03), DIM, word.into()) }
        }
    }
}

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
fn panel(
    mut commands: Commands,
    sim: Res<Sim>,
    me: Res<LocalPlayer>,
    time: Res<Time>,
    mut events: MessageReader<SimEvent>,
    on_screen: crate::ui::OnScreen,
    panel: Single<(Entity, &mut Visibility, &mut Node, &ComputedNode), (With<Panel>, Without<Needle>, Without<Share>)>,
    mut needles: Query<&mut Node, (With<Needle>, Without<Share>)>,
    mut shares: Query<(&mut Node, &mut BackgroundColor), (With<Share>, Without<Back>)>,
    mut backs: Query<&mut BackgroundColor, With<Back>>,
    mut bigs: Query<&mut Text, With<Big>>,
    mut last: Local<Option<View>>,
    mut clock: Local<(f32, u8)>,
    mut flash: Local<f32>,
) {
    let w = &sim.0;
    let h = w.horde.as_deref().unwrap();
    *flash -= *flash * (time.delta_secs() * 5.0).min(1.0);
    for SimEvent(event) in events.read() {
        match event {
            Event::Farm(News { what: What::Good | What::Done, id, .. }) if *id == me.0 => *flash = 1.0,
            Event::Farm(News { what: What::Slip, id, .. }) if *id == me.0 => *flash = -1.0,
            _ => {}
        }
    }
    let at = h.jobs.of(me.0);
    let now = match at {
        Some(k) => Some(working(w, h, me.0, k)),
        None => carrying(w, h, me.0),
    };
    let (entity, mut shown, mut node, computed) = panel.into_inner();
    shown.set_if_neq(if now.is_some() { Visibility::Inherited } else { Visibility::Hidden });
    let Some(now) = now else {
        *last = None;
        return;
    };
    // Under the place of work, so it never lies over the hands. The three upgrades stand at the lower edge.
    let window = on_screen.size();
    let size = computed.size() * computed.inverse_scale_factor();
    let lowest = window.y - size.y - if h.farmer(me.0).is_some_and(|f| f.offer.is_some()) { 190.0 } else { 14.0 };
    let under = at.and_then(|k| on_screen.at(map::ground(&w.map, k.x()))).unwrap_or(Vec2::new(window.x * 0.5, window.y - 176.0 - size.y));
    (node.left, node.top) = (px(under.x - size.x * 0.5), px((under.y + 22.0).min(lowest)));
    let (place, thin, color, big) = match at {
        Some(k) => {
            // Snapshots come in steps, the needle must not.
            let c = h.jobs.crew(k);
            clock.0 += time.delta_secs();
            if clock.1 != c.step || (clock.0 - c.clock).abs() > 0.1 {
                *clock = (c.clock, c.step);
            }
            moving(h, k, now.bar, clock.0)
        }
        None => (0.0, 0.0, INK, String::new()),
    };
    for mut n in &mut needles {
        n.left = percent(place * 100.0);
    }
    for (mut n, mut back) in &mut shares {
        n.width = percent(thin * 100.0);
        back.set_if_neq(BackgroundColor(color));
    }
    for mut back in &mut backs {
        back.set_if_neq(BackgroundColor(TRACK.mix(if *flash > 0.0 { &GOOD } else { &BLOOD }, 0.6 * flash.abs())));
    }
    for mut value in &mut bigs {
        value.set_if_neq(Text::new(big.clone()));
    }
    if last.as_ref() == Some(&now) {
        return;
    }
    commands.entity(entity).despawn_children().with_children(|p| {
        p.spawn(Node { align_items: AlignItems::Baseline, column_gap: px(14), ..default() }).with_children(|p| {
            p.spawn((caps(now.title.clone(), 17.0, INK), TextLayout::no_wrap()));
            if !now.task.is_empty() {
                p.spawn((text(now.task, 14.0, DIM), TextLayout::no_wrap()));
            }
        });
        if !now.chips.is_empty() {
            p.spawn(Node { column_gap: px(7), ..default() }).with_children(|p| {
                for (label, on, some) in &now.chips {
                    let ink = if !*some { RUST } else if *on { INK } else { DIM };
                    p.spawn((Node { padding: UiRect::new(px(10), px(10), px(3), px(4)), border: UiRect::bottom(px(2.5)), ..default() }, BorderColor::all(if *on { GOLD } else { Color::NONE }), BackgroundColor(if *on { TRACK } else { Color::NONE })))
                        .with_child((caps(label.clone(), 13.0, ink), TextLayout::no_wrap()));
                }
            });
        }
        if matches!(now.bar, Bar::Dial) {
            p.spawn((Big, text(big, 22.0, INK), TextLayout::no_wrap()));
        }
        if now.bar != Bar::None {
            p.spawn((Back, Node { width: px(BAR), height: px(18), ..default() }, BackgroundColor(TRACK))).with_children(|p| {
                let zone = match now.bar {
                    Bar::Strokes(middle) => Some((middle - GREEN, middle + GREEN, GOOD)),
                    Bar::Tilt => Some((SPILLS, 1.0, BLOOD)),
                    _ => None,
                };
                if let Some((from, to, color)) = zone {
                    let from = from.max(0.0);
                    p.spawn((Node { position_type: PositionType::Absolute, left: percent(from * 100.0), width: percent((to.min(1.0) - from) * 100.0), height: percent(100), ..default() }, BackgroundColor(color.with_alpha(0.75))));
                }
                p.spawn((Needle, Node { position_type: PositionType::Absolute, left: percent(place * 100.0), top: px(-5), width: px(4), height: px(28), margin: UiRect::left(px(-2)), ..default() }, BackgroundColor(INK)));
            });
        }
        if matches!(now.bar, Bar::Tilt | Bar::Dial) {
            p.spawn((Node { width: px(BAR), height: px(5), ..default() }, BackgroundColor(TRACK))).with_child((Share, Node { width: percent(thin * 100.0), height: percent(100), ..default() }, BackgroundColor(color)));
        }
        if now.pips.1 > 0 {
            p.spawn(Node { column_gap: px(6), ..default() }).with_children(|p| {
                for n in 0..now.pips.1 {
                    p.spawn((Node { width: px(26), height: px(6), ..default() }, BackgroundColor(if n < now.pips.0 { GOLD } else { TRACK })));
                }
            });
        }
        if !now.lines.is_empty() {
            p.spawn(Node { flex_wrap: FlexWrap::Wrap, justify_content: JustifyContent::Center, column_gap: px(18), row_gap: px(4), ..default() }).with_children(|p| {
                for (line, color) in &now.lines {
                    p.spawn((caps(line.clone(), 13.0, *color), TextLayout::no_wrap()));
                }
            });
        }
        p.spawn(Node { align_items: AlignItems::Center, column_gap: px(8), ..default() }).with_children(|p| {
            for (name, what) in &now.keys {
                key(p, name, DIM);
                p.spawn((text(*what, 14.0, DIM), Node { margin: UiRect::right(px(6)), ..default() }, TextLayout::no_wrap()));
            }
        });
    });
    *last = Some(now);
}

/// What E does to the nearest thing in reach: the place, the words, and whether it can be done now. In the order in which the
/// rules look for them.
pub(super) fn near(w: &SimWorld, h: &Horde, me: PlayerId) -> Option<(Vec2, String, String, bool)> {
    let s = w.soldier(me).filter(|s| s.alive && s.grounded && s.mount.is_none() && !h.over())?;
    if h.farmer(me)?.load.is_some() || h.jobs.of(me).is_some() || rules::patient_of(w, s).is_some() {
        return None;
    }
    let reach = |at: Vec2| at.distance(s.pos) < HANDS_REACH;
    if let Some(q) = h.jobs.sentries.iter().find(|q| reach(q.at)) {
        if q.jam {
            return Some((q.at, "CLEAR THE SENTRY GUN".into(), "Press while its lamp is on".into(), q.lit()));
        }
        if h.phase == Phase::Build {
            return Some((q.at, "PICK UP THE SENTRY GUN".into(), String::new(), true));
        }
    }
    let desk = Station::ALL.into_iter().filter(|k| h.jobs.crew(*k).who == 0).map(|k| (s.pos.x - k.x()).abs()).fold(HANDS_REACH, f32::min);
    if let Some(p) = h.jobs.piles.iter().find(|p| p.at.distance(s.pos) < desk) {
        return Some((p.at, format!("TAKE {}", p.load.name()), p.load.goes().into(), true));
    }
    let ground = |x: f32| map::ground(&w.map, x);
    if (s.pos.y - ground(s.pos.x).y).abs() > 30.0 {
        return None;
    }
    if (s.pos.x - map::FUEL).abs() < HANDS_REACH {
        let left = h.jobs.stock[Load::Fuel as usize];
        let line = if left > 0 { Load::Fuel.goes() } else { "Call supplies on the radio" };
        return Some((ground(map::FUEL), if left > 0 { format!("TAKE A FUEL CAN, {left} LEFT") } else { "NO FUEL LEFT".into() }, line.into(), left > 0));
    }
    let k = Station::ALL.into_iter().find(|k| (s.pos.x - k.x()).abs() < HANDS_REACH)?;
    let who = h.jobs.crew(k).who;
    let line = if who == 0 { k.task().into() } else { format!("{} works here", w.soldier(who).map_or("Somebody", |s| s.name.as_str())) };
    Some((ground(k.x()), k.name().into(), line, who == 0))
}

fn prompt(
    mut commands: Commands,
    sim: Res<Sim>,
    me: Res<LocalPlayer>,
    on_screen: crate::ui::OnScreen,
    prompt: Single<(Entity, &mut Node, &mut Visibility), With<Prompt>>,
    mut last: Local<Option<(String, String, bool)>>,
) {
    let w = &sim.0;
    let now = near(w, w.horde.as_deref().unwrap(), me.0);
    let (entity, mut node, mut shown) = prompt.into_inner();
    shown.set_if_neq(if now.is_some() { Visibility::Inherited } else { Visibility::Hidden });
    let Some((at, what, line, free)) = now else { return };
    if let Some(p) = on_screen.at(at - Vec2::Y * 26.0) {
        (node.left, node.top) = (px(p.x - PROMPT_WIDTH * 0.5), px(p.y));
    }
    let now = Some((what, line, free));
    if *last == now {
        return;
    }
    let (what, line, _) = now.as_ref().unwrap();
    commands.entity(entity).despawn_children().with_children(|p| {
        p.spawn((Node { align_items: AlignItems::Center, column_gap: px(11), padding: UiRect::axes(px(12), px(6)), ..default() }, BackgroundColor(PANEL))).with_children(|p| {
            p.spawn(crate::ui::key(Act::Use, 14.0, if free { GOLD } else { DIM }));
            p.spawn((caps(what.clone(), 16.0, if free { INK } else { DIM }), TextLayout::no_wrap()));
        });
        if !line.is_empty() {
            p.spawn((text(line.clone(), 14.0, INK), SHADOW, TextLayout::no_wrap()));
        }
    });
    *last = now;
}
