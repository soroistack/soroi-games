//! The title screen: a few big buttons over the running battle, and one page each for settings, controls and scores.

use bevy::{
    input::{
        InputSystems,
        keyboard::{Key, KeyboardInput},
    },
    prelude::*,
    text::LetterSpacing,
    ui::RelativeCursorPosition,
    window::{CursorOptions, PrimaryWindow},
};
use kickback_sim::PlayerId;

use crate::{
    LocalPlayer, Sim,
    camera::{LOWEST_VIEW, MainCamera, ViewWidth},
    focus::{Chosen, Focus, Place, Sideways, Stop},
    graphics::Graphics,
    net_client::NetStatus,
    pad::{Act, Nav, PadInUse},
    settings::Settings,
    ui::{self, DIM, FAINT, GOLD, INK, Icon, PANEL, RUST, caps, icon, keycap, plate, text},
};

const MAX_NAME: usize = 16;
const COLUMN: f32 = 440.0;
/// The view behind the title goes to another part of the battle this often.
const SHOT_SECONDS: f32 = 14.0;

pub struct MenuPlugin;

impl Plugin for MenuPlugin {
    fn build(&self, app: &mut App) {
        let shot = std::env::args().any(|a| a == "--shot");
        let open = !shot || std::env::var("KICKBACK_MENU_DEMO").is_ok_and(|v| Page::named(&v).is_some());
        app.insert_resource(MenuOpen(open))
            .insert_resource(PlayerName(load_name()))
            .insert_resource(std::env::var("KICKBACK_MENU_DEMO").ok().and_then(|v| Page::named(&v)).unwrap_or(Page::Home))
            .init_resource::<MenuNotice>()
            .insert_resource(Board { rows: Vec::new(), table: 1 })
            .add_systems(PostStartup, setup)
            .add_systems(PreUpdate, swallow_input.after(InputSystems).run_if(menu_open.or_else(crate::horde::covered).or_else(crate::pages::covered)))
            .add_systems(Update, (reopen, back, type_name, choose, nudge, show, fetch_board, build, show_sliders).chain())
            .add_systems(Update, (blink, slide_in))
            // Right after the camera follows, so the background layers see this frame's view.
            .add_systems(Update, tour.after(crate::camera::follow).run_if(menu_open));
    }
}

/// While true the title screen is up and the local soldier must get no input.
#[derive(Resource)]
pub struct MenuOpen(pub bool);

/// Set when the player leaves the menu. Asks net_client to join the shared server.
#[derive(Resource, Clone)]
pub struct JoinRequest {
    pub name: String,
    /// Watch instead of fighting.
    pub spectate: bool,
}

/// The leaderboard: the rows of all tables, fetched each time the menu opens, and which table shows.
#[derive(Resource)]
struct Board {
    /// (table, points, kills, rank, name).
    rows: Vec<(String, u32, u32, u16, String)>,
    table: usize,
}

const TABLES: [(&str, &str); 3] = [("today", "TODAY"), ("week", "WEEK"), ("all", "ALL TIME")];
const BOARD_ROWS: usize = 10;

/// One line shown under the buttons the next time the menu opens, e.g. why joining failed.
#[derive(Resource, Default)]
pub struct MenuNotice(pub String);

#[derive(Resource)]
pub(crate) struct PlayerName(pub String);

#[derive(Resource, Clone, Copy, PartialEq, Eq, Debug)]
enum Page {
    Home,
    Settings,
    Controls,
    Scores,
}

impl Page {
    /// `KICKBACK_MENU_DEMO=1|settings|controls|scores` opens the menu on that page for `--shot`.
    fn named(name: &str) -> Option<Page> {
        match name {
            "1" => Some(Page::Home),
            "settings" => Some(Page::Settings),
            "controls" => Some(Page::Controls),
            "scores" => Some(Page::Scores),
            _ => None,
        }
    }

    /// The stop of the button that opens this page. On the title itself it is PLAY.
    fn stop(self) -> u32 {
        match self {
            Page::Home => 0,
            Page::Settings => 5,
            Page::Controls => 6,
            Page::Scores => 7,
        }
    }
}

/// The stop of the BACK button, and the first one in the middle of a page.
const BACK: u32 = 10;
const FIRST: u32 = 20;

/// What a button does.
#[derive(Component, Clone, Copy)]
enum Do {
    Play,
    Farm,
    Training,
    Barracks,
    Spectate,
    Go(Page),
    Look(Graphics),
    Table(usize),
    Tips,
}

#[derive(Component)]
struct MenuRoot;

/// The left column. It slides in when the menu opens or the page changes.
#[derive(Component)]
struct MenuColumn;

#[derive(Component)]
struct Caret;

/// A setting you drag along a bar.
#[derive(Component, Clone, Copy, PartialEq)]
enum Slider {
    Zoom,
    Sound,
    Music,
    Shake,
}

impl Slider {
    /// Where the handle sits, 0..1.
    fn at(self, view: &ViewWidth, settings: &Settings) -> f32 {
        match self {
            Slider::Zoom => (view.0 - ViewWidth::MIN) / (ViewWidth::MAX - ViewWidth::MIN),
            Slider::Sound => settings.sound,
            Slider::Music => settings.music,
            Slider::Shake => settings.shake,
        }
    }

    fn put(self, share: f32, view: &mut ViewWidth, settings: &mut Settings) {
        let t = share.clamp(0.0, 1.0);
        match self {
            Slider::Zoom => view.0 = (ViewWidth::MIN + (ViewWidth::MAX - ViewWidth::MIN) * t).round(),
            Slider::Sound => settings.sound = t,
            Slider::Music => settings.music = t,
            Slider::Shake => settings.shake = t,
        }
    }
}

#[derive(Component)]
struct SliderBar(Slider);

#[derive(Component)]
struct SliderHandle(Slider);

/// The filled part of the track, left of the handle.
#[derive(Component)]
struct SliderTrail(Slider);

#[derive(Component)]
struct SliderText(Slider);

fn menu_open(open: Res<MenuOpen>) -> bool {
    open.0
}

fn setup(mut commands: Commands, camera: Single<Entity, With<IsDefaultUiCamera>>) {
    commands
        .spawn((
            MenuRoot,
            Node {
                position_type: PositionType::Absolute,
                width: percent(100),
                height: percent(100),
                flex_direction: FlexDirection::Column,
                justify_content: JustifyContent::Center,
                padding: UiRect::left(px(96)),
                ..default()
            },
            // Dark behind the words, clear over the battle.
            BackgroundGradient::from(LinearGradient::to_right(vec![
                ColorStop::percent(shade(0.94), 0),
                ColorStop::percent(shade(0.74), 34),
                ColorStop::percent(shade(0.0), 78),
            ])),
            GlobalZIndex(200),
            // Other cameras draw the background layers; the menu belongs on the main one.
            UiTargetCamera(*camera),
        ))
        .with_child((MenuColumn, Node { flex_direction: FlexDirection::Column, align_items: AlignItems::FlexStart, ..default() }, UiTransform::default()));
}

#[allow(clippy::too_many_arguments)]
fn build(
    mut commands: Commands,
    (open, page, board, pad): (Res<MenuOpen>, Res<Page>, Res<Board>, Res<PadInUse>),
    (name, graphics): (Res<PlayerName>, Res<Graphics>),
    profile: Res<crate::career::Profile>,
    status: Option<Res<NetStatus>>,
    mut notice: ResMut<MenuNotice>,
    mut focus: ResMut<Focus>,
    column: Single<Entity, With<MenuColumn>>,
    mut said: Local<String>,
    mut was: Local<Option<bool>>,
) {
    if !open.0 {
        return;
    }
    if focus.0.is_none() {
        focus.0 = Some(match *page {
            Page::Home => 0,
            Page::Settings => FIRST + *graphics as u32,
            Page::Scores => FIRST + board.table as u32,
            Page::Controls => BACK,
        });
    }
    // Some while a game runs: true when the player only watches it.
    let playing = status.filter(|s| s.connected).map(|s| s.spectating);
    let changed = open.is_changed() || page.is_changed() || board.is_changed() || pad.is_changed() || name.is_changed() || graphics.is_changed() || *was != playing;
    if !changed {
        return;
    }
    if open.is_changed() {
        *said = std::mem::take(&mut notice.0);
    }
    *was = playing;
    commands.entity(*column).despawn_children().with_children(|p| match *page {
        Page::Home => home(p, &name.0, playing, profile.xp == 0, pad.0, &said),
        Page::Settings => settings_page(p, *graphics, pad.0),
        Page::Controls => controls_page(p, pad.0),
        Page::Scores => scores_page(p, &board, pad.0),
    });
}

fn home(p: &mut ChildSpawnerCommands, name: &str, playing: Option<bool>, new: bool, pad: bool, notice: &str) {
    wordmark(p);
    p.spawn((Node { width: px(COLUMN), align_items: AlignItems::Center, column_gap: px(12), margin: UiRect::new(px(0), px(0), px(22), px(14)), padding: UiRect::new(px(14), px(18), px(8), px(10)), ..default() }, plate(PANEL))).with_children(|p| {
        p.spawn(icon(Icon::People, 24.0, DIM));
        p.spawn(Node { align_items: AlignItems::Center, column_gap: px(3), ..default() }).with_children(|p| {
            if name.is_empty() {
                p.spawn((Caret, Node { width: px(2), height: px(26), ..default() }, BackgroundColor(GOLD)));
                p.spawn((text("TYPE YOUR NAME", 24.0, DIM), TextLayout::no_wrap()));
            } else {
                p.spawn((text(name, 24.0, INK), TextLayout::no_wrap()));
                p.spawn((Caret, Node { width: px(2), height: px(26), ..default() }, BackgroundColor(GOLD)));
            }
        });
    });
    p.spawn(Node { flex_direction: FlexDirection::Column, row_gap: px(8), ..default() }).with_children(|p| {
        let play = if playing == Some(false) { "BACK TO THE FIGHT" } else { "PLAY" };
        big_button(p, 0, Do::Play, Icon::Attack, play, "", true);
        big_button(p, 1, Do::Training, Icon::People, "TRAINING", if new { "NEW HERE? START WITH THIS" } else { "SEVEN STATIONS, ALL GUNS" }, false);
        big_button(p, 11, Do::Farm, Icon::Hold, "HOLD THE FARM", "CO-OP, 1 TO 8", false);
        big_button(p, 2, Do::Spectate, Icon::Eye, if playing == Some(true) { "BACK TO WATCHING" } else { "WATCH" }, "EVERY SOLDIER, UP CLOSE", false);
        p.spawn(Node { width: px(COLUMN), column_gap: px(8), ..default() }).with_children(|p| {
            for (stop, does, kind, label) in [
                (4, Do::Barracks, Icon::Shirt, "BARRACKS"),
                (Page::Settings.stop(), Do::Go(Page::Settings), Icon::Gear, "SETTINGS"),
                (Page::Controls.stop(), Do::Go(Page::Controls), if pad { Icon::Pad } else { Icon::Keyboard }, "CONTROLS"),
                (Page::Scores.stop(), Do::Go(Page::Scores), Icon::Trophy, "SCORES"),
            ] {
                p.spawn((
                    Stop(Place::Menu, stop),
                    does,
                    Node { flex_grow: 1.0, flex_basis: px(0), flex_direction: FlexDirection::Column, align_items: AlignItems::Center, row_gap: px(4), padding: UiRect::new(px(8), px(8), px(10), px(12)), ..default() },
                    plate(PANEL),
                ))
                .with_children(|p| {
                    p.spawn(icon(kind, 30.0, INK));
                    p.spawn((caps(label, 13.0, INK), TextLayout::no_wrap()));
                });
            }
        });
    });
    if !notice.is_empty() {
        p.spawn(Node { align_items: AlignItems::Center, column_gap: px(10), margin: UiRect::top(px(16)), ..default() }).with_children(|p| {
            p.spawn(icon(Icon::Danger, 22.0, ui::AMBER));
            p.spawn(caps(notice.to_uppercase(), 14.0, ui::AMBER));
        });
    }
    p.spawn((Node { margin: UiRect::top(px(18)), ..default() }, children![caps(format!("VERSION {}", env!("CARGO_PKG_VERSION")), 10.0, FAINT)]));
}

fn big_button(p: &mut ChildSpawnerCommands, stop: u32, does: Do, kind: Icon, label: &str, hint: &str, main: bool) {
    let size = if main { 30.0 } else { 22.0 };
    p.spawn((
        Stop(Place::Menu, stop),
        does,
        Node { width: px(COLUMN), align_items: AlignItems::Center, column_gap: px(16), padding: UiRect::new(px(14), px(24), px(if main { 13 } else { 9 }), px(if main { 15 } else { 11 })), ..default() },
        plate(if main { RUST } else { PANEL }),
    ))
    .with_children(|p| {
        p.spawn(icon(kind, size * 1.15, INK));
        p.spawn((Node { flex_grow: 1.0, ..default() }, caps(label, size, INK), TextLayout::no_wrap()));
        if !hint.is_empty() {
            p.spawn((caps(hint, 12.0, DIM), TextLayout::no_wrap()));
        }
    });
}

fn title(p: &mut ChildSpawnerCommands, words: &str) {
    p.spawn((caps(words, 72.0, INK), TextLayout::no_wrap(), Node { margin: UiRect::bottom(px(20)), ..default() }));
}

fn back_button(p: &mut ChildSpawnerCommands, pad: bool) {
    p.spawn((Stop(Place::Menu, BACK), Do::Go(Page::Home), Node { align_items: AlignItems::Center, column_gap: px(12), margin: UiRect::top(px(26)), padding: UiRect::new(px(14), px(26), px(8), px(10)), ..default() }, plate(PANEL))).with_children(|p| {
        p.spawn(keycap(if pad { "B" } else { "ESC" }, 13.0, DIM));
        p.spawn(caps("BACK", 18.0, INK));
    });
}

/// A row of choices. The one in use is filled.
fn choices<const N: usize>(p: &mut ChildSpawnerCommands, first: u32, items: [(Do, &str, bool); N]) {
    p.spawn(Node { column_gap: px(8), ..default() }).with_children(|p| {
        for (i, (does, label, on)) in items.into_iter().enumerate() {
            p.spawn((
                Stop(Place::Menu, first + i as u32),
                does,
                Node { min_width: px(110), justify_content: JustifyContent::Center, padding: UiRect::new(px(14), px(20), px(8), px(10)), ..default() },
                plate(if on { RUST } else { PANEL }),
            ))
            .with_child((caps(label, 15.0, if on { INK } else { DIM }), TextLayout::no_wrap()));
        }
    });
}

fn settings_page(p: &mut ChildSpawnerCommands, graphics: Graphics, pad: bool) {
    title(p, "SETTINGS");
    let mut level = Graphics::Low;
    let levels: [(Do, &str, bool); 4] = std::array::from_fn(|_| {
        let now = level;
        level = level.next();
        (Do::Look(now), now.label(), now == graphics)
    });
    p.spawn((caps("GRAPHICS", 14.0, DIM), Node { margin: UiRect::bottom(px(8)), ..default() }));
    choices(p, FIRST, levels);
    p.spawn(Node { width: px(560), flex_direction: FlexDirection::Column, row_gap: px(8), margin: UiRect::vertical(px(22)), ..default() }).with_children(|p| {
        for (i, (kind, picture, label)) in
            [(Slider::Zoom, Icon::Eye, "VIEW"), (Slider::Sound, Icon::Speaker, "SOUND"), (Slider::Music, Icon::Music, "MUSIC"), (Slider::Shake, Icon::Strike, "SCREEN SHAKE")].into_iter().enumerate()
        {
            slider(p, FIRST + 4 + i as u32, kind, picture, label);
        }
    });
    p.spawn((Stop(Place::Menu, FIRST + 8), Do::Tips, Node { align_items: AlignItems::Center, column_gap: px(12), padding: UiRect::new(px(14), px(26), px(8), px(10)), ..default() }, plate(PANEL))).with_children(|p| {
        p.spawn(icon(Icon::Help, 22.0, INK));
        p.spawn(caps("SHOW TIPS AGAIN", 18.0, INK));
    });
    back_button(p, pad);
}

fn slider(p: &mut ChildSpawnerCommands, stop: u32, kind: Slider, picture: Icon, label: &str) {
    p.spawn((Stop(Place::Menu, stop), Sideways, kind, Node { align_items: AlignItems::Center, column_gap: px(14), padding: UiRect::new(px(14), px(22), px(8), px(9)), ..default() }, plate(PANEL))).with_children(|p| {
        p.spawn(icon(picture, 22.0, INK));
        p.spawn((Node { width: px(150), flex_shrink: 0.0, ..default() }, children![(caps(label, 15.0, INK), TextLayout::no_wrap())]));
        p.spawn((SliderBar(kind), RelativeCursorPosition::default(), Node { flex_grow: 1.0, height: px(24), align_items: AlignItems::Center, ..default() }))
            .with_child((Node { width: percent(100), height: px(6), ..default() }, BackgroundColor(FAINT)))
            .with_children(|p| {
                p.spawn((SliderTrail(kind), Node { position_type: PositionType::Absolute, height: px(6), ..default() }, BackgroundColor(GOLD)));
                p.spawn((SliderHandle(kind), Node { position_type: PositionType::Absolute, width: px(6), height: px(20), margin: UiRect::left(px(-3)), ..default() }, BackgroundColor(INK)));
            })
            .observe(move |_: On<PointerPress>, mut commands: Commands| commands.run_system_cached_with(set_slider, kind))
            .observe(move |_: On<PointerDrag>, mut commands: Commands| commands.run_system_cached_with(set_slider, kind))
            .observe(|_: On<PointerRelease>, view: Res<ViewWidth>, settings: Res<Settings>| {
                view.save();
                settings.save();
            });
        p.spawn(Node { width: px(56), flex_shrink: 0.0, justify_content: JustifyContent::FlexEnd, ..default() }).with_child((SliderText(kind), text("", 17.0, INK)));
    });
}

fn controls_page(p: &mut ChildSpawnerCommands, pad: bool) {
    title(p, "CONTROLS");
    let groups: [(Icon, &str, &[(Act, &str)]); 3] = [
        (Icon::Run, "MOVE", &[(Act::Move, "WALK"), (Act::Sprint, "RUN"), (Act::Jump, "JUMP, CLIMB"), (Act::Crouch, "GET DOWN"), (Act::Prone, "LIE DOWN")]),
        (
            Icon::Aim,
            "FIGHT",
            &[(Act::Fire, "SHOOT"), (Act::Aim, "AIM"), (Act::Reload, "RELOAD"), (Act::Grenade, "GRENADE"), (Act::LastGun, "OTHER GUN"), (Act::Melee, "HIT UP CLOSE"), (Act::Loadout, "LOADOUT")],
        ),
        (
            Icon::People,
            "TEAM",
            &[
                (Act::Use, "REVIVE, TAKE"),
                (Act::Ping, "SHOW A PLACE"),
                (Act::Wheel, "HOLD TO TALK"),
                (Act::Map, "MAP"),
                (Act::Scores, "SCORES"),
                (Act::Follow, "SQUAD, FOLLOW ME"),
                (Act::Hold, "SQUAD, HOLD"),
                (Act::Attack, "SQUAD, ATTACK"),
            ],
        ),
    ];
    let more = [("1 2", "GUN, SIDEARM"), ("3 4 5", "PICK A GRENADE"), ("1 TO 7", "TOOLS: WHAT TO BUILD"), ("SHIFT S", "SLIDE"), ("E A D", "PULL A WOUNDED MAN"), ("K", "MUSIC"), ("N", "NEXT SONG"), ("F", "FULL SCREEN")];
    p.spawn((Node { column_gap: px(44), padding: UiRect::new(px(18), px(34), px(18), px(24)), ..default() }, plate(PANEL))).with_children(|p| {
        for (kind, name, acts) in groups {
            group(p, kind, name, acts.iter().map(|&(act, words)| (act.label(pad), words)));
        }
        if !pad {
            group(p, Icon::Keyboard, "MORE", more.into_iter());
        }
    });
    back_button(p, pad);
}

fn group<'a>(p: &mut ChildSpawnerCommands, kind: Icon, name: &str, rows: impl Iterator<Item = (&'a str, &'a str)>) {
    p.spawn(Node { flex_direction: FlexDirection::Column, row_gap: px(9), ..default() }).with_children(|p| {
        p.spawn(Node { align_items: AlignItems::Center, column_gap: px(10), margin: UiRect::bottom(px(6)), ..default() }).with_children(|p| {
            p.spawn(icon(kind, 26.0, GOLD));
            p.spawn(caps(name, 20.0, GOLD));
        });
        for (key, words) in rows {
            p.spawn(Node { align_items: AlignItems::Center, column_gap: px(12), ..default() }).with_children(|p| {
                p.spawn(Node { min_width: px(58), justify_content: JustifyContent::FlexEnd, ..default() }).with_child(keycap(key, 14.0, INK));
                p.spawn((caps(words, 14.0, INK), TextLayout::no_wrap()));
            });
        }
    });
}

fn scores_page(p: &mut ChildSpawnerCommands, board: &Board, pad: bool) {
    title(p, "SCORES");
    let tabs: [(Do, &str, bool); 3] = std::array::from_fn(|i| (Do::Table(i), TABLES[i].1, i == board.table));
    choices(p, FIRST, tabs);
    let table = TABLES[board.table].0;
    let shown: Vec<_> = board.rows.iter().filter(|r| r.0 == table).take(BOARD_ROWS).collect();
    p.spawn(Node { width: px(560), flex_direction: FlexDirection::Column, row_gap: px(4), margin: UiRect::top(px(16)), ..default() }).with_children(|p| {
        if shown.is_empty() {
            p.spawn(caps("NO SCORES YET. BOTS DO NOT COUNT.", 14.0, DIM));
        }
        for (place, (_, points, kills, rank, name)) in shown.into_iter().enumerate() {
            let ink = if place == 0 { GOLD } else { INK };
            p.spawn((Node { height: px(34), column_gap: px(14), align_items: AlignItems::Center, padding: UiRect::horizontal(px(14)), ..default() }, BackgroundColor(PANEL))).with_children(|p| {
                p.spawn((Node { width: px(22), ..default() }, text((place + 1).to_string(), 16.0, DIM)));
                p.spawn(Node { width: px(32), ..default() }).with_children(|p| {
                    if *rank > 0 {
                        p.spawn(crate::progress::rank_badge(*rank, 11.0));
                    }
                });
                p.spawn((Node { flex_grow: 1.0, ..default() }, text(name.clone(), 18.0, ink), TextLayout::no_wrap()));
                p.spawn(icon(Icon::Skull, 15.0, DIM));
                p.spawn((Node { width: px(44), ..default() }, text(kills.to_string(), 16.0, DIM)));
                p.spawn(Node { width: px(64), justify_content: JustifyContent::FlexEnd, ..default() }).with_child(text(points.to_string(), 18.0, ink));
            });
        }
    });
    back_button(p, pad);
}

/// Tall condensed caps with a rust copy offset behind, cut through by a thin stencil line.
fn wordmark(p: &mut ChildSpawnerCommands) {
    let letters = |color: Color| (text("KICKBACK", 156.0, color), LetterSpacing::Px(6.0));
    p.spawn(Node { margin: UiRect::left(px(-8)), align_self: AlignSelf::FlexStart, ..default() }).with_children(|p| {
        p.spawn((Node { position_type: PositionType::Absolute, left: px(6), top: px(5), ..default() }, letters(RUST.with_alpha(0.7))));
        p.spawn((letters(INK), TextShadow { offset: Vec2::new(0.0, 3.0), color: Color::srgba(0.0, 0.0, 0.0, 0.5) }));
        p.spawn((Node { position_type: PositionType::Absolute, left: px(0), right: px(0), top: percent(57), height: px(4), ..default() }, BackgroundColor(shade(0.92))));
    });
}

fn shade(alpha: f32) -> Color {
    Color::srgba(0.015, 0.02, 0.025, alpha)
}

/// Keys typed into the name field must not also open the shop, toggle music or move the soldier.
pub(crate) fn swallow_input(mut keys: ResMut<ButtonInput<KeyCode>>, mut mouse: ResMut<ButtonInput<MouseButton>>) {
    keys.reset_all();
    mouse.reset_all();
}

fn reopen(keys: Res<ButtonInput<KeyCode>>, mut open: ResMut<MenuOpen>, #[cfg(feature = "shop_ui")] shop: Res<crate::shop_ui::ShopOpen>) {
    #[cfg(feature = "shop_ui")]
    // The press that closed the loadout does not also open the menu.
    if shop.0 || shop.is_changed() {
        return;
    }
    if !open.0 && keys.just_pressed(KeyCode::Escape) {
        open.0 = true;
    }
}

/// Esc or B goes back to the title, and from there back into a running game.
fn back(nav: Res<Nav>, (farm, sheet): (Res<crate::horde::Screen>, Res<crate::pages::Page>), status: Option<Res<NetStatus>>, mut open: ResMut<MenuOpen>, mut page: ResMut<Page>, mut focus: ResMut<Focus>) {
    // The press that opened the menu does not also close it.
    if !nav.back || !open.0 || open.is_changed() || *farm != crate::horde::Screen::None || *sheet != crate::pages::Page::None {
        return;
    }
    if *page != Page::Home {
        focus.0 = Some(page.stop());
        *page = Page::Home;
    } else if status.is_some_and(|s| s.connected) {
        open.0 = false;
    }
}

fn type_name(mut events: MessageReader<KeyboardInput>, open: Res<MenuOpen>, page: Res<Page>, (farm, barracks, sheet): (Res<crate::horde::Screen>, Res<crate::barracks::Barracks>, Res<crate::pages::Page>), mut name: ResMut<PlayerName>) {
    if !open.0 || barracks.open || *page != Page::Home || *farm != crate::horde::Screen::None || *sheet != crate::pages::Page::None {
        events.clear();
        return;
    }
    for event in events.read().filter(|e| e.state.is_pressed()) {
        if event.logical_key == Key::Backspace {
            name.0.pop();
        }
        let typed = event.text.iter().flat_map(|t| t.chars()).filter(|c| c.is_alphanumeric() || "-_. ".contains(*c));
        for c in typed {
            if name.0.chars().count() < MAX_NAME {
                name.0.push(c);
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn choose(
    mut chosen: MessageReader<Chosen>,
    buttons: Query<&Do>,
    mut commands: Commands,
    (mut open, mut page, mut board): (ResMut<MenuOpen>, ResMut<Page>, ResMut<Board>),
    mut graphics: ResMut<Graphics>,
    mut lessons: ResMut<crate::coach::Lessons>,
    mut focus: ResMut<Focus>,
    mut barracks: ResMut<crate::barracks::Barracks>,
    name: Res<PlayerName>,
    mut sim: ResMut<Sim>,
    me: Res<LocalPlayer>,
) {
    for &does in chosen.read().filter_map(|c| buttons.get(c.0).ok()) {
        match does {
            Do::Play | Do::Spectate => leave(&mut commands, &mut open, &name.0, &mut sim, me.0, matches!(does, Do::Spectate)),
            Do::Farm => commands.queue(crate::horde::open),
            Do::Training => commands.queue(crate::drill::open),
            Do::Barracks => barracks.open = true,
            Do::Go(to) => {
                focus.0 = Some(if to == Page::Home { page.stop() } else { FIRST });
                *page = to;
            }
            Do::Look(level) => {
                *graphics = level;
                graphics.save();
            }
            Do::Table(i) => board.table = i,
            Do::Tips => {
                lessons.reset();
                focus.0 = Some(page.stop());
                *page = Page::Home;
            }
        }
    }
}

fn leave(commands: &mut Commands, open: &mut MenuOpen, name: &str, sim: &mut Sim, me: kickback_sim::PlayerId, spectate: bool) {
    let name = name.trim();
    let name = if name.is_empty() { "You" } else { name };
    if let Some(s) = sim.0.soldier_mut(me) {
        s.name = name.to_string();
    }
    save_name(name);
    commands.insert_resource(JoinRequest { name: name.to_string(), spectate });
    open.0 = false;
}

fn show(
    (open, farm, sheet): (Res<MenuOpen>, Res<crate::horde::Screen>, Res<crate::pages::Page>),
    mut root: Single<&mut Node, With<MenuRoot>>,
    cursor: Option<Single<&mut CursorOptions, With<PrimaryWindow>>>,
) {
    if !open.is_changed() && !farm.is_changed() && !sheet.is_changed() {
        return;
    }
    let covered = *farm != crate::horde::Screen::None || *sheet != crate::pages::Page::None;
    root.display = if open.0 && !covered { Display::Flex } else { Display::None };
    if let Some(mut cursor) = cursor {
        cursor.visible = open.0 || covered;
    }
}

fn fetch_board(open: Res<MenuOpen>, mut rx: Local<Option<std::sync::mpsc::Receiver<String>>>, mut board: ResMut<Board>) {
    if open.is_changed() && open.0 {
        *rx = Some(crate::net_client::fetch_board());
    }
    let Some(text) = rx.as_ref().and_then(|rx| rx.try_recv().ok()) else { return };
    board.rows = text
        .lines()
        .filter_map(|line| {
            let mut f = line.splitn(5, '\t');
            Some((f.next()?.to_string(), f.next()?.parse().ok()?, f.next()?.parse().ok()?, f.next()?.parse().ok()?, f.next()?.to_string()))
        })
        .collect();
}

fn set_slider(In(kind): In<Slider>, bars: Query<(&SliderBar, &RelativeCursorPosition)>, mut view: ResMut<ViewWidth>, mut settings: ResMut<Settings>) {
    let Some(at) = bars.iter().find(|(k, _)| k.0 == kind).and_then(|(_, bar)| bar.normalized) else { return };
    kind.put(at.x + 0.5, &mut view, &mut settings);
}

/// Left and right move the slider in the frame.
fn nudge(nav: Res<Nav>, open: Res<MenuOpen>, focus: Res<Focus>, sliders: Query<(&Stop, &Slider)>, mut view: ResMut<ViewWidth>, mut settings: ResMut<Settings>) {
    if !open.0 || nav.step.x == 0 {
        return;
    }
    if let Some((_, &kind)) = sliders.iter().find(|(s, _)| Some(s.1) == focus.0) {
        kind.put(kind.at(&view, &settings) + 0.05 * nav.step.x as f32, &mut view, &mut settings);
        view.save();
        settings.save();
    }
}

fn show_sliders(
    view: Res<ViewWidth>,
    settings: Res<Settings>,
    mut handles: Query<(&SliderHandle, &mut Node)>,
    mut trails: Query<(&SliderTrail, &mut Node), Without<SliderHandle>>,
    mut labels: Query<(&SliderText, &mut Text)>,
) {
    for (handle, mut node) in &mut handles {
        let at = percent(handle.0.at(&view, &settings) * 100.0);
        if node.left != at {
            node.left = at;
        }
    }
    for (trail, mut node) in &mut trails {
        let width = percent(trail.0.at(&view, &settings) * 100.0);
        if node.width != width {
            node.width = width;
        }
    }
    for (label, mut text) in &mut labels {
        text.set_if_neq(Text(format!("{:.0}%", label.0.at(&view, &settings) * 100.0)));
    }
}

/// Slides the column in each time the menu opens or turns a page.
fn slide_in(time: Res<Time>, open: Res<MenuOpen>, page: Res<Page>, mut column: Single<&mut UiTransform, With<MenuColumn>>, mut t: Local<f32>) {
    if (open.is_changed() && open.0) || page.is_changed() {
        *t = 0.0;
    }
    if *t >= 1.0 {
        return;
    }
    *t = (*t + time.delta_secs() / 0.2).min(1.0);
    column.translation = Val2::px(-40.0 * (1.0 - ui::ease(*t)), 0.0);
}

fn blink(time: Res<Time>, mut caret: Query<&mut Visibility, With<Caret>>) {
    let on = if time.elapsed_secs().fract() < 0.55 { Visibility::Inherited } else { Visibility::Hidden };
    for mut v in &mut caret {
        v.set_if_neq(on);
    }
}

/// What the view behind the title looks at.
#[derive(Default)]
struct Shot {
    who: Option<PlayerId>,
    at: Vec2,
    left: f32,
}

/// Behind the title the view goes from fight to fight. In a running game it stays with the player and only drifts.
fn tour(time: Res<Time>, sim: Res<Sim>, status: Option<Res<NetStatus>>, view: Res<ViewWidth>, mut camera: Single<&mut Transform, With<MainCamera>>, mut shot: Local<Shot>) {
    let w = &sim.0;
    let t = time.elapsed_secs();
    let drift = Vec2::new((t * 0.21).sin() * 90.0, (t * 0.13).sin() * 30.0);
    if status.is_some_and(|s| s.connected) {
        *shot = Shot::default();
        camera.translation += drift.extend(0.0);
        return;
    }
    shot.left -= time.delta_secs();
    let alive = |id: PlayerId| w.soldier(id).filter(|s| s.alive);
    if shot.left <= 0.0 || shot.who.and_then(alive).is_none() {
        let last = shot.who;
        // The man closest to an enemy: there is something to see.
        let danger = |s: &kickback_sim::Soldier| w.soldiers.iter().filter(|e| e.alive && e.team != s.team).map(|e| e.pos.distance(s.pos)).fold(f32::MAX, f32::min);
        let next = w.soldiers.iter().filter(|s| s.alive && Some(s.id) != last).map(|s| (danger(s), s)).min_by(|a, b| a.0.total_cmp(&b.0)).map(|(_, s)| s);
        if let Some(s) = next {
            // Far away is a cut, close by is a glide.
            if shot.who.is_none() || shot.at.distance(s.pos) > 1800.0 {
                shot.at = s.pos;
            }
            (shot.who, shot.left) = (Some(s.id), SHOT_SECONDS);
        }
    }
    let Some(s) = shot.who.and_then(alive) else { return };
    shot.at.smooth_nudge(&s.pos, 0.9, time.delta_secs());
    // The fight stands to the right of the words.
    let place = shot.at + Vec2::new(-0.17 * view.0, 0.09 * view.0) + drift;
    (camera.translation.x, camera.translation.y) = (place.x, place.y.max(LOWEST_VIEW + 0.29 * view.0));
}

fn load_name() -> String {
    let saved = crate::config_file("name").and_then(|f| std::fs::read_to_string(f).ok()).unwrap_or_default();
    saved.trim().chars().take(MAX_NAME).collect()
}

fn save_name(name: &str) {
    let Some(file) = crate::config_file("name") else { return };
    // A name that cannot be saved is only asked again next time.
    let _ = file.parent().map(std::fs::create_dir_all);
    let _ = std::fs::write(file, name);
}
