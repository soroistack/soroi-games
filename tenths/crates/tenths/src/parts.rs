//! Pieces that the menu and the results share.

use bevy::prelude::*;

use crate::count::{Chime, Glide};
use crate::hud::{DIM, Fonts, INK, Pop, dot, night};
use crate::library::{Entry, Medal, clock};
use crate::ring::{Main, Stop};
use crate::style;

pub const MARK: Color = Color::srgb(0.93, 0.33, 0.24);

/// What the player has in the hands, so the screen can name the right buttons.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Holds {
    Keys,
    Xbox,
    PlayStation,
}

impl Holds {
    pub fn of<'a>(pads: impl IntoIterator<Item = &'a Gamepad>) -> Holds {
        const SONY: u16 = 0x054c;
        match pads.into_iter().next() {
            None => Holds::Keys,
            Some(pad) if pad.vendor_id() == Some(SONY) => Holds::PlayStation,
            Some(_) => Holds::Xbox,
        }
    }

    /// The key, or the button that does the same. `button` is its name on an Xbox pad.
    pub fn name(self, key: &'static str, button: &'static str) -> &'static str {
        match (self, button) {
            (Holds::Keys, _) => key,
            (Holds::Xbox, _) => button,
            (_, "A") => "Cross",
            (_, "B") => "Circle",
            (_, "X") => "Square",
            (_, "Y") => "Triangle",
            (_, "LB") => "L1",
            (_, "RB") => "R1",
            (_, "LB RB") => "L1 R1",
            (_, "LT") => "L2",
            (_, "RT") => "R2",
            (_, "Start") => "Options",
            (_, "Select") => "Share",
            _ => button,
        }
    }
}

/// A key, or a button of a pad, as a small cap. "A D" is two of them.
pub fn cap(p: &mut ChildSpawnerCommands, fonts: &Fonts, key: &str) {
    let caps: Vec<&str> = if key.ends_with("stick") { vec![key] } else { key.split(' ').collect() };
    p.spawn((Node { column_gap: px(4), ..default() }, Pickable::IGNORE)).with_children(|p| {
        for one in caps {
            p.spawn((
                Node { min_width: px(27), padding: UiRect::axes(px(7), px(1)), border: px(1.5).all(), border_radius: BorderRadius::all(px(5)), justify_content: JustifyContent::Center, ..default() },
                BorderColor::all(INK.with_alpha(0.5)),
                BackgroundColor(night(0.35)),
                Pickable::IGNORE,
            ))
            .with_child((fonts.number(sign(one), 18.0, INK), Pickable::IGNORE));
        }
    });
}

fn sign(key: &str) -> &str {
    match key {
        "Left" => "←",
        "Right" => "→",
        "Up" => "↑",
        "Down" => "↓",
        _ => key,
    }
}

/// The keys to drive with, large enough to see beside the road: each with what it does under it.
pub fn wheel(p: &mut ChildSpawnerCommands, fonts: &Fonts, holds: Holds) {
    let keys = if holds == Holds::Keys {
        vec![("W", "gas"), ("A", "left"), ("D", "right"), ("S", "brake")]
    } else {
        vec![(holds.name("", "RT"), "gas"), ("Left stick", "steer"), (holds.name("", "LT"), "brake")]
    };
    p.spawn(Node { column_gap: px(24), ..default() }).with_children(|p| {
        for (key, does) in keys {
            p.spawn(Node { flex_direction: FlexDirection::Column, align_items: AlignItems::Center, row_gap: px(6), ..default() }).with_children(|p| {
                p.spawn((
                    Node {
                        min_width: px(70),
                        height: px(70),
                        padding: UiRect::axes(px(16), px(0)),
                        border: UiRect { bottom: px(6), ..px(2).all() },
                        border_radius: BorderRadius::all(px(10)),
                        align_items: AlignItems::Center,
                        justify_content: JustifyContent::Center,
                        ..default()
                    },
                    BackgroundColor(night(0.78)),
                    BorderColor::all(INK),
                ))
                .with_child(fonts.number(key, 36.0, INK));
                p.spawn(fonts.strong(does, 22.0, INK));
            });
        }
    });
}

/// The lowest line of a page: the way back and the smaller ways on the left, and what the page is for on the right.
pub fn foot(p: &mut ChildSpawnerCommands, small: impl FnOnce(&mut ChildSpawnerCommands), main: impl FnOnce(&mut ChildSpawnerCommands)) {
    let line = Node { align_items: AlignItems::Center, column_gap: px(8), ..default() };
    p.spawn((Node { width: percent(100), min_height: px(60), justify_content: JustifyContent::SpaceBetween, flex_shrink: 0.0, ..line.clone() }, Pickable::IGNORE)).with_children(|p| {
        p.spawn((Node { margin: UiRect::left(px(-12)), ..line.clone() }, Pickable::IGNORE)).with_children(small);
        p.spawn((line, Pickable::IGNORE)).with_children(main);
    });
}

/// Words you can click, with their key. The main one of a screen stands out.
pub fn button<'a>(
    p: &'a mut ChildSpawnerCommands,
    fonts: &Fonts,
    key: &str,
    does: &str,
    main: bool,
) -> EntityCommands<'a> {
    let (rest, over) = if main { (MARK, Color::srgb(1.0, 0.43, 0.32)) } else { (Color::NONE, night(0.45)) };
    let (pad, size) = if main { (UiRect::axes(px(24), px(11)), 28.0) } else { (UiRect::axes(px(12), px(7)), 19.0) };
    let mut button = p.spawn((
        Node { padding: pad, column_gap: px(if main { 16 } else { 9 }), align_items: AlignItems::Center, border_radius: BorderRadius::all(px(style::ROUND)), ..default() },
        BackgroundColor(rest),
    ));
    button.with_children(|p| {
        let words = (fonts.strong(does, size, INK), Pickable::IGNORE);
        if main {
            p.spawn(words);
            cap(p, fonts, key);
        } else {
            if !key.is_empty() {
                cap(p, fonts, key);
            }
            p.spawn(words);
        }
    });
    light_up(&mut button, rest, over);
    if main {
        button.insert(Main);
    }
    button
}

/// Shows that the mouse can click here. The ring can stand here too.
pub fn light_up(node: &mut EntityCommands, rest: Color, over: Color) {
    node.insert(Stop).observe(move |on: On<PointerOver>, mut backs: Query<&mut BackgroundColor>| {
        if let Ok(mut back) = backs.get_mut(on.entity) {
            back.0 = over;
        }
    })
    .observe(move |on: On<PointerOut>, mut backs: Query<&mut BackgroundColor>| {
        if let Ok(mut back) = backs.get_mut(on.entity) {
            back.0 = rest;
        }
    });
}

/// The medal times on one line, quicker to the right. It is lit up to your best time, and a run that just ended
/// has its own mark: it slides to its place and rings at each medal that is new.
pub fn ladder(p: &mut ChildSpawnerCommands, fonts: &Fonts, entry: &Entry, wide: f32, best: Option<u32>, run: Option<u32>) {
    const LINE: f32 = 34.0;
    /// The time has landed by then.
    const WAIT: f32 = 0.55;
    let place = |time: u32| {
        let share = time as f32 / entry.pilot.run.time as f32;
        ((1.42 - share) / (1.42 - 0.95)).clamp(0.0, 1.0) * wide
    };
    let bar = |left: f32, top: f32, w: f32, h: f32| Node {
        position_type: PositionType::Absolute,
        left: px(left),
        top: px(top),
        width: px(w),
        height: px(h),
        ..default()
    };
    let top = best.into_iter().chain(run).min();
    p.spawn(Node { width: px(wide), height: px(LINE + 58.0), ..default() }).with_children(|p| {
        p.spawn((bar(0.0, LINE - 1.5, wide, 3.0), BackgroundColor(INK.with_alpha(0.28))));
        if let Some(time) = top {
            let mut line = p.spawn((bar(0.0, LINE - 1.5, place(time), 3.0), BackgroundColor(INK)));
            if run == Some(time) {
                line.insert(Glide::fill(place(time), WAIT));
            }
        }
        // Medals that lie close together still have room for their times, and the last one stays on the page.
        let room = if entry.goals().iter().any(|m| entry.medal_time(*m) >= 60_000) { 102.0 } else { 80.0 };
        let mut words: Vec<f32> = entry.goals().iter().map(|m| place(entry.medal_time(*m))).collect();
        for i in 1..words.len() {
            words[i] = words[i].max(words[i - 1] + room);
        }
        let mut most = wide - room / 2.0 + 28.0;
        for at in words.iter_mut().rev() {
            *at = at.min(most);
            most = *at - room;
        }
        for (&medal, words) in entry.goals().iter().zip(words) {
            let time = entry.medal_time(medal);
            let have = top.is_some_and(|t| t <= time);
            let at = place(time);
            let spot = |size: f32| Node { position_type: PositionType::Absolute, left: px(at - size / 2.0), top: px(LINE - size / 2.0), ..default() };
            let new = run.filter(|r| *r <= time && best.is_none_or(|b| b > time));
            if have && new.is_none() {
                p.spawn(spot(20.0)).with_child(dot(medal.color(), 20.0));
            } else {
                p.spawn(spot(14.0)).with_child(dot(medal.color().mix(&night(1.0), 0.45), 14.0));
            }
            if let Some(run) = new {
                let late = Glide::past(at, place(run), WAIT);
                p.spawn(spot(24.0)).with_child((Pop(late), Chime(late, 523.3 * [1.0, 1.26, 1.5, 2.0][medal as usize]), dot(medal.color(), 24.0)));
            }
            p.spawn(Node { flex_direction: FlexDirection::Column, align_items: AlignItems::Center, ..bar(words - 50.0, LINE + 14.0, 100.0, 40.0) })
                .with_children(|p| {
                    let ink = if have { INK } else { DIM };
                    p.spawn(fonts.strong(format!("{medal:?}"), 15.0, ink));
                    p.spawn(fonts.number(clock(time), 15.0, ink));
                });
        }
        if let Some(best) = best {
            p.spawn((bar(place(best) - 1.5, LINE - 20.0, 3.0, 40.0), BackgroundColor(INK)));
        }
        if let Some(run) = run {
            p.spawn((Glide::to(place(run) - 3.0, WAIT), bar(0.0, LINE - 30.0, 6.0, 60.0 - 18.0), BackgroundColor(MARK)));
        }
    });
}

/// What to drive for next.
pub fn goal(entry: &Entry, best: Option<u32>) -> String {
    let Some(best) = best else {
        return format!("Bronze at {}", clock(entry.medal_time(Medal::Bronze)));
    };
    match entry.next_medal(Some(best)) {
        Some(medal) => format!("{} to {medal:?}", clock(best - entry.medal_time(medal))),
        None => "Beat your own time".into(),
    }
}
