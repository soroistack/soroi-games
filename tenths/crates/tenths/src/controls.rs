//! The settings, and what every key and button does. The page covers only the left side, so what you change shows at once
//! on the right. The race waits while it is open.

use bevy::prelude::*;

use crate::conditions;
use crate::game::Screen;
use crate::graphics::{Graphics, LIMITS, Level};
use crate::hud::{DIM, Fonts, INK};
use crate::parts::{Holds, MARK, button, cap, foot, light_up};
use crate::settings::{LOUDEST, SWAYS, Settings, VIEWS};
use crate::style;

pub struct ControlsPlugin;

impl Plugin for ControlsPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Page>()
            // After everybody else has seen the key, so the one that closes the page does nothing more.
            .add_systems(PostUpdate, (turn, conditions::keys, show, conditions::show, hide).chain());
    }
}

#[derive(Resource, Default)]
pub struct Page {
    pub open: bool,
    /// It shows the time of day and the weather, not the settings.
    pub sky: bool,
    tab: usize,
    /// The line that is chosen.
    row: usize,
}

impl Page {
    pub fn open_sky(&mut self) {
        (self.open, self.sky) = (true, true);
    }

    pub fn close(&mut self) {
        (self.open, self.sky) = (false, false);
    }
}

pub fn reading(page: Option<Res<Page>>) -> bool {
    page.is_some_and(|p| p.open)
}

/// A page that makes room while the settings are open.
#[derive(Component)]
#[require(Visibility)]
pub struct Behind;

fn hide(page: Res<Page>, mut all: Query<&mut Visibility, With<Behind>>) {
    let want = if page.open { Visibility::Hidden } else { Visibility::Inherited };
    for mut visible in &mut all {
        visible.set_if_neq(want);
    }
}

#[derive(Clone, Copy, PartialEq)]
#[cfg_attr(target_arch = "wasm32", allow(dead_code))]
enum Row {
    Level,
    Scale,
    Dynamic,
    Shadows,
    Far,
    Plants,
    Mirror,
    Smoke,
    Smooth,
    Glow,
    Blur,
    Sway,
    View,
    Limit,
    Sync,
    Full,
    Rate,
    Sound,
    Music,
    Turn,
    Dead,
    Shake,
}

const GRAPHICS: &[Row] = &[
    Row::Level,
    Row::Scale,
    Row::Dynamic,
    Row::Shadows,
    Row::Far,
    Row::Plants,
    Row::Mirror,
    Row::Smoke,
    Row::Smooth,
    Row::Glow,
    Row::Blur,
    Row::Sway,
    Row::View,
    #[cfg(not(target_arch = "wasm32"))]
    Row::Limit,
    #[cfg(not(target_arch = "wasm32"))]
    Row::Sync,
    #[cfg(not(target_arch = "wasm32"))]
    Row::Full,
    Row::Rate,
];

const TABS: [(&str, &[Row]); 3] = [
    ("Graphics", GRAPHICS),
    ("Sound", &[Row::Sound, Row::Music]),
    ("Controls", &[Row::Turn, Row::Dead, Row::Shake]),
];

const SWITCH: [&str; 2] = ["Off", "On"];

fn on(yes: bool) -> String {
    SWITCH[yes as usize].into()
}

impl Row {
    fn name(self) -> &'static str {
        match self {
            Row::Level => "Quality",
            Row::Scale => "Render scale",
            Row::Dynamic => "Dynamic resolution",
            Row::Shadows => "Shadows",
            Row::Far => "View distance",
            Row::Plants => "Grass and crowd",
            Row::Mirror => "Reflections",
            Row::Smoke => "Smoke and particles",
            Row::Smooth => "Anti aliasing",
            Row::Glow => "Glow",
            Row::Blur => "Motion blur",
            Row::Sway => "Camera motion",
            Row::View => "Field of view",
            Row::Limit => "Frame limit",
            Row::Sync => "VSync",
            Row::Full => "Full screen",
            Row::Rate => "Show frames per second",
            Row::Sound => "Cars and world",
            Row::Music => "Music",
            Row::Turn => "Steering",
            Row::Dead => "Dead zone",
            Row::Shake => "Rumble",
        }
    }

    /// The part of the graphics that this line sets.
    fn part(self, parts: &mut Graphics) -> Option<&mut usize> {
        match self {
            Row::Scale => Some(&mut parts.scale),
            Row::Dynamic => Some(&mut parts.dynamic),
            Row::Shadows => Some(&mut parts.shadows),
            Row::Far => Some(&mut parts.far),
            Row::Plants => Some(&mut parts.plants),
            Row::Mirror => Some(&mut parts.mirror),
            Row::Smoke => Some(&mut parts.smoke),
            Row::Smooth => Some(&mut parts.smooth),
            Row::Glow => Some(&mut parts.glow),
            Row::Blur => Some(&mut parts.blur),
            _ => None,
        }
    }

    /// The names of the steps of that part.
    fn steps(self) -> &'static [&'static str] {
        match self {
            Row::Scale => &["50 %", "60 %", "70 %", "80 %", "90 %", "100 %"],
            Row::Shadows => &["Off", "Near", "Normal", "Far"],
            Row::Far => &["Near", "Medium", "Far", "Very far"],
            Row::Plants => &["None", "Some", "Normal", "Lots"],
            Row::Smoke => &["Little", "Some", "All"],
            Row::Smooth => &["Off", "FXAA", "MSAA 4x"],
            _ => &SWITCH,
        }
    }

    fn value(self, now: &Settings) -> String {
        if let Some(at) = self.part(&mut now.graphics()) {
            return self.steps()[*at].into();
        }
        match self {
            Row::Level => match (now.level, now.measured) {
                (Level::Auto, Some(found)) => format!("Automatic ({})", found.name()),
                (level, _) => level.name().into(),
            },
            Row::Sway => format!("{:.0} %", SWAYS[now.sway] * 100.0),
            Row::View => format!("{:.0}°", VIEWS[now.view]),
            Row::Limit if now.limit == 0 => "Off".into(),
            Row::Limit => LIMITS[now.limit].to_string(),
            Row::Sync => on(now.sync),
            Row::Full => on(now.full),
            Row::Rate => on(now.rate),
            Row::Sound => format!("{} %", now.sound * 100 / LOUDEST),
            Row::Music => format!("{} %", now.music * 100 / LOUDEST),
            Row::Turn => ["Calm", "Quick", "Sharp"][now.turn].into(),
            Row::Dead => ["Small", "Large"][now.dead].into(),
            Row::Shake => on(now.shake),
            _ => String::new(),
        }
    }

    /// What it does and what it costs, in one line.
    fn about(self) -> &'static str {
        match self {
            Row::Level => "Sets everything down to motion blur. Automatic measures this computer",
            Row::Scale => "Draws fewer pixels and sharpens them. The biggest help for a slow computer",
            Row::Dynamic => "Lowers the render scale only while the frame rate drops",
            Row::Shadows => "Shadows of the sun. Costs a lot, most of all Far",
            Row::Far => "How far away trees and big screens keep their detail. Costs some",
            Row::Plants => "Grass, flowers and people beside the road. Costs a lot",
            Row::Mirror => "The world in wet roads and on salt. Costs a lot in the rain",
            Row::Smoke => "Tyre smoke, dust, sparks and spray. Costs a little",
            Row::Smooth => "Smooth edges. FXAA costs almost nothing, MSAA looks best and costs a lot",
            Row::Glow => "Light around lamps and the sun. Costs a little",
            Row::Blur => "The road smears at speed, your car stays sharp. Costs some",
            Row::Sway => "How much braking, corners and bumps move the picture. 0 % keeps it still",
            Row::View => "How wide the camera sees. Wider feels faster. Costs a little",
            Row::Limit => "The most frames in a second. A lower one keeps the computer cool and quiet",
            Row::Sync => "Off answers a little sooner, but the picture can tear",
            Row::Full => "F11 does the same",
            Row::Rate => "A small number in the corner. Costs nothing",
            Row::Sound => "Motors, tyres, wind and people",
            Row::Music => "M turns the music and then all sound off, also in a race",
            Row::Turn => "How far the stick goes for a full turn of the wheel",
            Row::Dead => "Large helps when the car turns by itself",
            Row::Shake => "Kerbs, slides, landings and walls in your hands",
        }
    }

    /// One step up or down. `around` starts over at the end.
    fn turn(self, now: &mut Settings, by: isize, around: bool) {
        let next = |at: usize, count: usize| {
            let to = at as isize + by;
            if around { to.rem_euclid(count as isize) as usize } else { to.clamp(0, count as isize - 1) as usize }
        };
        if let Some(at) = self.part(&mut now.graphics()).map(|at| *at) {
            let to = next(at, self.steps().len());
            if to != at {
                now.set(|parts| {
                    if let Some(at) = self.part(parts) {
                        *at = to;
                    }
                });
            }
            return;
        }
        match self {
            Row::Level => {
                let at = Level::ALL.iter().position(|l| *l == now.level).unwrap_or(0);
                let to = Level::ALL[next(at, Level::ALL.len())];
                if to == Level::Auto && now.level != to {
                    now.measured = None;
                }
                now.level = to;
            }
            Row::Sway => now.sway = next(now.sway, SWAYS.len()),
            Row::View => now.view = next(now.view, VIEWS.len()),
            Row::Limit => now.limit = next(now.limit, LIMITS.len()),
            Row::Sync => now.sync = !now.sync,
            Row::Full => now.full = !now.full,
            Row::Rate => now.rate = !now.rate,
            Row::Sound => now.sound = next(now.sound, LOUDEST + 1),
            Row::Music => now.music = next(now.music, LOUDEST + 1),
            Row::Turn => now.turn = next(now.turn, 3),
            Row::Dead => now.dead = next(now.dead, 2),
            Row::Shake => now.shake = !now.shake,
            _ => {}
        }
    }
}

pub fn turn(
    keys: Res<ButtonInput<KeyCode>>,
    pads: Query<&Gamepad>,
    screen: Res<State<Screen>>,
    mut page: ResMut<Page>,
    mut settings: ResMut<Settings>,
) {
    let pad = |buttons: &[GamepadButton]| pads.iter().any(|p| p.any_just_pressed(buttons.iter().copied()));
    if !page.open {
        let menu = screen.get().flies();
        if (menu || *screen.get() == Screen::Race) && (keys.just_pressed(KeyCode::KeyC) || pad(&[if menu { GamepadButton::Start } else { GamepadButton::Select }])) {
            page.open = true;
        }
        return;
    }
    // The key that opened it from a list is still down in this frame.
    if page.is_changed() || page.sky {
        return;
    }
    if keys.any_just_pressed([KeyCode::KeyC, KeyCode::Escape]) || pad(&[GamepadButton::East, GamepadButton::Start, GamepadButton::Select]) {
        page.open = false;
        return;
    }
    let side = keys.any_just_pressed([KeyCode::KeyE, KeyCode::Tab]) || pad(&[GamepadButton::RightTrigger]);
    if side || keys.just_pressed(KeyCode::KeyQ) || pad(&[GamepadButton::LeftTrigger]) {
        page.tab = (page.tab + if side { 1 } else { TABS.len() - 1 }) % TABS.len();
        page.row = 0;
        return;
    }
    let rows = TABS[page.tab].1;
    let down = keys.any_just_pressed([KeyCode::ArrowDown, KeyCode::KeyS]) || pad(&[GamepadButton::DPadDown]);
    if down || keys.any_just_pressed([KeyCode::ArrowUp, KeyCode::KeyW]) || pad(&[GamepadButton::DPadUp]) {
        page.row = (page.row + if down { 1 } else { rows.len() - 1 }) % rows.len();
    }
    let row = rows[page.row.min(rows.len() - 1)];
    if keys.any_just_pressed([KeyCode::ArrowRight, KeyCode::KeyD]) || pad(&[GamepadButton::DPadRight]) {
        row.turn(&mut settings, 1, false);
    }
    if keys.any_just_pressed([KeyCode::ArrowLeft, KeyCode::KeyA]) || pad(&[GamepadButton::DPadLeft]) {
        row.turn(&mut settings, -1, false);
    }
    if keys.any_just_pressed([KeyCode::Enter, KeyCode::Space]) || pad(&[GamepadButton::South]) {
        row.turn(&mut settings, 1, true);
    }
}

const LIST: [(&str, &str, &str); 14] = [
    ("Gas", "W or Up", "RT or A"),
    ("Steer", "A D or Left Right", "Left stick"),
    ("Brake, a tap in a corner slides", "S or Down", "LT or X"),
    ("Start over", "R", "Y"),
    ("Back to the checkpoint", "Enter", "B"),
    ("Pause", "Esc", "Start"),
    ("Practise from the last checkpoint", "P", "RB"),
    ("The best line on the road", "F", "Up"),
    ("Change the ghosts", "G", "LB"),
    ("Look from inside", "V", "R3"),
    ("Co-driver", "K", "Down"),
    ("Settings", "C", "Select"),
    ("Music off, then all sound", "M", ""),
    ("Go to any button on a page", "Tab", "Right stick"),
];

#[derive(Component)]
struct Over;

fn show(
    mut commands: Commands,
    page: Res<Page>,
    settings: Res<Settings>,
    fonts: Res<Fonts>,
    pads: Query<&Gamepad>,
    old: Query<Entity, With<Over>>,
    mut was: Local<Option<(usize, usize, Settings, Holds)>>,
) {
    let holds = Holds::of(&pads);
    let now = (page.open && !page.sky).then(|| (page.tab, page.row, settings.clone(), holds));
    if *was == now {
        return;
    }
    for e in &old {
        commands.entity(e).despawn();
    }
    *was = now;
    if was.is_none() {
        return;
    }
    let (_, rows) = TABS[page.tab];
    let chosen = page.row.min(rows.len() - 1);
    commands
        .spawn((
            Over,
            GlobalZIndex(20),
            Node {
                position_type: PositionType::Absolute,
                width: percent(100),
                height: percent(100),
                flex_direction: FlexDirection::Column,
                justify_content: JustifyContent::SpaceBetween,
                align_items: AlignItems::Start,
                padding: style::page(),
                ..default()
            },
            style::settings(),
        ))
        .with_children(|p| {
            p.spawn(Node { width: px(656), flex_direction: FlexDirection::Column, ..default() }).with_children(|p| {
                p.spawn(fonts.strong("Settings", style::TITLE, INK));
                p.spawn(Node { column_gap: px(8), margin: UiRect { left: px(-12), top: px(4), bottom: px(10), ..default() }, align_items: AlignItems::Center, ..default() }).with_children(|p| {
                    for (i, (name, _)) in TABS.into_iter().enumerate() {
                        let here = i == page.tab;
                        let mut tab = p.spawn((
                            Node { padding: UiRect::axes(px(12), px(4)), border: UiRect::bottom(px(3)), border_radius: BorderRadius::top(px(style::ROUND)), ..default() },
                            BorderColor::all(if here { MARK } else { Color::NONE }),
                            BackgroundColor(Color::NONE),
                        ));
                        tab.observe(move |_: On<PointerPress>, mut page: ResMut<Page>| (page.tab, page.row) = (i, 0))
                            .with_child((fonts.strong(name, 22.0, if here { INK } else { DIM }), Pickable::IGNORE));
                        light_up(&mut tab, Color::NONE, style::lit(1.0));
                    }
                    cap(p, &fonts, holds.name("Q E", "LB RB"));
                });
                for (i, row) in rows.iter().enumerate() {
                    // The parts of the quality stand together.
                    if matches!(row, Row::Scale | Row::Sway) {
                        p.spawn(Node { height: px(12), ..default() });
                    }
                    line(p, &fonts, *row, i, i == chosen, &settings);
                }
                if page.tab == 2 {
                    p.spawn(Node { height: px(24), ..default() });
                    for (does, key, name) in LIST {
                        // Some things only a keyboard has.
                        let all = if holds == Holds::Keys { key } else { name };
                        if all.is_empty() {
                            continue;
                        }
                        p.spawn(Node { align_items: AlignItems::Center, height: px(33), column_gap: px(8), ..default() }).with_children(|p| {
                            p.spawn(Node { width: px(330), ..default() }).with_child(fonts.label(does, 18.0, INK));
                            for one in all.split(" or ") {
                                cap(p, &fonts, if holds == Holds::Keys { one } else { holds.name("", one) });
                            }
                        });
                    }
                }
            });
            p.spawn(Node { flex_direction: FlexDirection::Column, row_gap: px(8), ..default() }).with_children(|p| {
                p.spawn(fonts.label(rows[chosen].about(), 22.0, INK));
                foot(
                    p,
                    |p| {
                        button(p, &fonts, holds.name("Esc", "B"), "Done", false).observe(|_: On<PointerPress>, mut page: ResMut<Page>| page.open = false);
                    },
                    |_| {},
                );
            });
        });
}

/// One setting: its name, and its value between two arrows.
fn line(p: &mut ChildSpawnerCommands, fonts: &Fonts, row: Row, no: usize, on: bool, settings: &Settings) {
    let ink = if on { INK } else { DIM };
    // At its end an arrow goes away.
    let more = |by: isize| {
        let mut next = settings.clone();
        row.turn(&mut next, by, false);
        next != *settings
    };
    p.spawn((
        Node {
            height: px(33),
            align_items: AlignItems::Center,
            margin: UiRect::left(px(-12)),
            padding: UiRect::left(px(12)),
            border_radius: BorderRadius::all(px(style::ROUND)),
            ..default()
        },
        BackgroundColor(style::lit(if on { 1.0 } else { 0.0 })),
    ))
    .observe(move |_: On<PointerOver>, mut page: ResMut<Page>| {
        if page.row != no {
            page.row = no;
        }
    })
    .with_children(|p| {
        p.spawn((Node { flex_grow: 1.0, ..default() }, Pickable::IGNORE)).with_child((fonts.strong(row.name(), 22.0, ink), Pickable::IGNORE));
        arrow(p, fonts, row, "‹", -1, if more(-1) { ink } else { Color::NONE });
        p.spawn((Node { width: px(200), justify_content: JustifyContent::Center, ..default() }, Pickable::IGNORE))
            .with_child((fonts.strong(row.value(settings), 22.0, ink), Pickable::IGNORE));
        arrow(p, fonts, row, "›", 1, if more(1) { ink } else { Color::NONE });
    });
}

fn arrow(p: &mut ChildSpawnerCommands, fonts: &Fonts, row: Row, words: &str, by: isize, ink: Color) {
    let mut arrow = p.spawn((
        Node { width: px(40), height: percent(100), justify_content: JustifyContent::Center, align_items: AlignItems::Center, border_radius: BorderRadius::all(px(6)), ..default() },
        BackgroundColor(Color::NONE),
    ));
    arrow
        .observe(move |_: On<PointerPress>, mut settings: ResMut<Settings>| row.turn(&mut settings, by, false))
        .with_children(|p| {
            if ink != Color::NONE {
                p.spawn((fonts.strong(words, 28.0, ink), Pickable::IGNORE));
            }
        });
    light_up(&mut arrow, Color::NONE, Color::srgba(1.0, 1.0, 1.0, 0.22));
}
