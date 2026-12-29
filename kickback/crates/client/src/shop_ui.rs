use bevy::{
    prelude::*,
    window::{CursorOptions, PrimaryWindow},
};
use kickback_sim::{
    Event, Fits, Mods, PlayerId, Soldier, Team, WeaponKind, World,
    net::ClientMsg,
    shop,
};

use crate::{
    LocalPlayer, Sim,
    barracks::Barracks,
    bench::{self, Bench, PART_KEYS, picked},
    career::Profile,
    focus::{Chosen, Focus, Place, Stop},
    net_client::{NetStatus, ToServer},
    pad::PadInUse,
    replay::{Fact, filming},
    ui::{self, DIM, GOLD, INK, Icon, PANEL, SHADE, caps, icon, keycap, plate, text},
};

const OPEN_TIME: f32 = 0.2;
const CLOSE_TIME: f32 = 0.14;
/// After a death the loadout waits this long, so the fall and the killer show first. B opens it sooner.
const DEATH_WAIT: f32 = 3.4;
/// What a brand new player picks from: one gun for everything, one for close by and one for far away.
const STARTERS: [WeaponKind; 3] = [WeaponKind::Rifle, WeaponKind::Smg, WeaponKind::Dmr];

// Numbers of the focus stops. A gun's own number is its place in the enum.
pub const PART_STOPS: u32 = 100;
const BARRACKS_STOP: u32 = 200;
const ALL_GUNS_STOP: u32 = 210;

pub struct ShopUiPlugin;

impl Plugin for ShopUiPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<ShopOpen>()
            .init_resource::<AllGuns>()
            .add_systems(Startup, (setup, demo))
            .add_systems(Update, (toggle.run_if(not(filming)), choose, keys_pick, look, slide, rebuild, bench::slide_bars, fade).chain());
    }
}

/// While true, mouse clicks belong to the shop and must not fire.
#[derive(Resource, Default)]
pub struct ShopOpen(pub bool);

/// A new player asked for the whole list.
#[derive(Resource, Default)]
struct AllGuns(bool);

#[derive(Clone, Copy)]
pub enum Press {
    /// Opens the barracks over this menu.
    Barracks,
    Buy(WeaponKind),
    AllGuns,
    /// Fits a part to this gun or takes it off.
    Fit(WeaponKind, Mods),
}

/// What a click does. A thing that cannot be picked now still takes the click.
#[derive(Component)]
pub struct ShopButton(pub Option<Press>);

/// How far the menu has slid in, 0 to 1.
#[derive(Component)]
struct ShopRoot(f32);

/// `KICKBACK_SHOP_DEMO=1` opens the menu with a gun picked, for `--shot`.
fn demo(mut open: ResMut<ShopOpen>, mut sim: ResMut<Sim>, me: Res<LocalPlayer>) {
    if std::env::var("KICKBACK_SHOP_DEMO").is_err() {
        return;
    }
    open.0 = true;
    let s = sim.0.soldier_mut(me.0).unwrap();
    s.alive = true;
    let _ = shop::buy_weapon(&mut sim.0, me.0, WeaponKind::Rifle);
}

fn backdrop(alpha: f32) -> BackgroundGradient {
    BackgroundGradient::from(LinearGradient::to_right(vec![
        ColorStop::percent(SHADE.with_alpha(0.92 * alpha), 0.0),
        ColorStop::percent(SHADE.with_alpha(0.84 * alpha), 60.0),
        ColorStop::percent(SHADE.with_alpha(0.8 * alpha), 88.0),
    ]))
}

fn setup(mut commands: Commands) {
    commands.spawn((
        ShopRoot(0.0),
        Node {
            position_type: PositionType::Absolute,
            width: percent(100),
            height: percent(100),
            flex_direction: FlexDirection::Column,
            padding: UiRect::new(px(72), px(72), px(48), px(40)),
            display: Display::None,
            ..default()
        },
        backdrop(0.0),
        GlobalZIndex(100),
    ));
}

/// B opens and closes it. It also opens `DEATH_WAIT` after the player dies, and closes again when the player is back up. On the first
/// spawn without a primary it opens too, and closes once a primary is picked.
#[allow(clippy::too_many_arguments)]
fn toggle(
    keys: Res<ButtonInput<KeyCode>>,
    mut open: ResMut<ShopOpen>,
    mut events: MessageReader<Fact>,
    me: Res<LocalPlayer>,
    sim: Res<Sim>,
    time: Res<Time>,
    mut wait: Local<Option<f32>>,
    mut opened_on_death: Local<bool>,
    mut opened_on_spawn: Local<bool>,
    mut greeted: Local<Option<PlayerId>>,
    cursor: Option<Single<&mut CursorOptions, With<PrimaryWindow>>>,
    #[cfg(feature = "menu")] menu: Res<crate::menu::MenuOpen>,
) {
    #[cfg(feature = "menu")]
    let in_game = !menu.0;
    #[cfg(not(feature = "menu"))]
    let in_game = true;
    if sim.0.scripted() || !in_game {
        events.clear();
        if open.0 {
            open.0 = false;
        }
        return;
    }
    let me_soldier = sim.0.soldier(me.0);
    if events.read().any(|e| matches!(e.0, Event::Killed { victim, .. } if victim == me.0)) {
        *wait = Some(DEATH_WAIT);
    } else if me_soldier.is_some_and(|s| s.alive) {
        *wait = None;
    }
    if let Some(left) = wait.as_mut() {
        *left -= time.delta_secs();
    }
    if wait.is_some_and(|left| left <= 0.0) {
        *wait = None;
        if !open.0 {
            (open.0, *opened_on_death, *opened_on_spawn) = (true, true, false);
        }
    } else if *opened_on_death && me_soldier.is_some_and(|s| s.alive) {
        (open.0, *opened_on_death) = (false, false);
    } else if *opened_on_spawn && me_soldier.is_some_and(|s| s.has_primary()) {
        (open.0, *opened_on_spawn) = (false, false);
    } else if *greeted != Some(me.0) && me_soldier.is_some_and(|s| s.alive) {
        *greeted = Some(me.0);
        if !open.0 && me_soldier.is_some_and(|s| !s.has_primary()) {
            (open.0, *opened_on_spawn) = (true, true);
        }
    }
    if sim.0.round_over_in > 0.0 {
        if open.0 {
            open.0 = false;
        }
        (*wait, *opened_on_death, *opened_on_spawn) = (None, false, false);
    } else if keys.just_pressed(KeyCode::KeyB) {
        // Opened while down, it still closes on the way back.
        *opened_on_death = !open.0 && me_soldier.is_some_and(|s| !s.alive);
        (*wait, *opened_on_spawn) = (None, false);
        open.0 = !open.0;
    } else if open.0 && keys.just_pressed(KeyCode::Escape) {
        (open.0, *opened_on_spawn) = (false, false);
    }
    if open.is_changed()
        && let Some(mut cursor) = cursor
    {
        cursor.visible = open.0;
    }
}

/// Slides the menu in from the left and fades the backdrop with it.
fn slide(time: Res<Time>, open: Res<ShopOpen>, root: Single<(&mut ShopRoot, &mut Node, &mut BackgroundGradient)>) {
    let (mut root, mut node, mut gradient) = root.into_inner();
    let step = time.delta_secs() / if open.0 { OPEN_TIME } else { -CLOSE_TIME };
    let t = (root.0 + step).clamp(0.0, 1.0);
    if t == root.0 {
        return;
    }
    root.0 = t;
    node.display = if t > 0.0 { Display::Flex } else { Display::None };
    *gradient = backdrop(ui::ease(t));
}

fn fade(
    root: Single<(Entity, &ShopRoot)>,
    children: Query<&Children>,
    mut colors: crate::Paints,
) {
    let (entity, root) = *root;
    if root.0 > 0.0 && root.0 < 1.0 {
        crate::fade_tree(entity, ui::ease(root.0), &children, &mut colors);
    }
}

#[allow(clippy::too_many_arguments)]
fn choose(
    mut chosen: MessageReader<Chosen>,
    buttons: Query<&ShopButton>,
    mut barracks: ResMut<Barracks>,
    mut all: ResMut<AllGuns>,
    mut sim: ResMut<Sim>,
    me: Res<LocalPlayer>,
    mut profile: ResMut<Profile>,
    online: Option<Res<NetStatus>>,
    mut to_server: MessageWriter<ToServer>,
) {
    for press in chosen.read().filter_map(|c| buttons.get(c.0).ok()?.0) {
        match press {
            Press::Barracks => barracks.open = true,
            Press::Buy(kind) => buy_gun(&mut sim.0, me.0, kind, online.is_some(), &mut to_server),
            Press::AllGuns => all.0 = true,
            Press::Fit(kind, part) => fit(&mut profile, kind, part),
        }
    }
}

/// The parts are kept with the player's progress. `bench::keep_fits` and the net client pass them on.
fn fit(profile: &mut Profile, kind: WeaponKind, part: Mods) {
    let mods = &mut profile.fits[kind as usize];
    *mods = mods.toggle(part);
    profile.save();
}

/// Online the server decides. The change is also made here so the menu answers at once.
fn buy_gun(world: &mut World, me: PlayerId, weapon: WeaponKind, online: bool, to_server: &mut MessageWriter<ToServer>) {
    if online {
        to_server.write(ToServer(ClientMsg::BuyWeapon { weapon }));
    }
    // The menu shows only valid guns, so an error here changes nothing worth showing.
    let _ = shop::buy_weapon(world, me, weapon);
}

/// Keys that pick the primaries in order, and their labels.
const PICK_KEYS: [(KeyCode, &str); 10] = [
    (KeyCode::Digit1, "1"),
    (KeyCode::Digit2, "2"),
    (KeyCode::Digit3, "3"),
    (KeyCode::Digit4, "4"),
    (KeyCode::Digit5, "5"),
    (KeyCode::Digit6, "6"),
    (KeyCode::Digit7, "7"),
    (KeyCode::Digit8, "8"),
    (KeyCode::Digit9, "9"),
    (KeyCode::Digit0, "0"),
];

/// 1 to 0 pick a primary, Shift with a number a sidearm, and `PART_KEYS` fit parts.
#[allow(clippy::too_many_arguments)]
fn keys_pick(
    keys: Res<ButtonInput<KeyCode>>,
    open: Res<ShopOpen>,
    all: Res<AllGuns>,
    mut sim: ResMut<Sim>,
    me: Res<LocalPlayer>,
    mut bench: ResMut<Bench>,
    mut profile: ResMut<Profile>,
    online: Option<Res<NetStatus>>,
    mut to_server: MessageWriter<ToServer>,
) {
    if !open.0 {
        return;
    }
    let first = profile.xp == 0 && !all.0;
    if !first
        && let Some(n) = PART_KEYS.iter().position(|&(k, _)| keys.just_pressed(k))
        && let Some(s) = sim.0.soldier(me.0)
    {
        let (primary, secondary) = picked(s);
        let kind = bench.gun(primary, secondary);
        if kind.takes(Mods::EVERY[n]) {
            fit(&mut profile, kind, Mods::EVERY[n]);
        }
    }
    let Some(n) = PICK_KEYS.iter().position(|&(k, _)| keys.just_pressed(k)) else { return };
    let guns: &[WeaponKind] = match (first, keys.pressed(KeyCode::ShiftLeft)) {
        (true, _) => &STARTERS,
        (_, true) => &WeaponKind::SECONDARIES,
        _ => &WeaponKind::PRIMARIES,
    };
    if let Some(&kind) = guns.get(n) {
        bench.look = Some(kind);
        buy_gun(&mut sim.0, me.0, kind, online.is_some(), &mut to_server);
    }
}

/// The gun in the frame lies on the bench.
fn look(open: Res<ShopOpen>, focus: Res<Focus>, mut bench: ResMut<Bench>) {
    if !open.0 {
        bench.look = None;
    } else if focus.is_changed()
        && let Some(&kind) = focus.0.and_then(|at| WeaponKind::EVERY.get(at as usize))
    {
        bench.look = Some(kind);
    }
}

fn buy_clock(sim: &World, s: &Soldier) -> &'static str {
    match () {
        _ if !s.alive => "FOR YOUR NEXT LIFE",
        _ if kickback_sim::rules::can_buy(sim, s) => "YOU CAN CHANGE GEAR HERE",
        _ => "CHANGE GEAR BEHIND THE FRONT",
    }
}

/// What the loadout menu shows of a soldier. It is rebuilt when this changes.
#[derive(Clone, PartialEq)]
struct Shown {
    team: Team,
    /// Gear can also be picked while dead, for the next spawn.
    can_pick: bool,
    alive: bool,
    primary: Option<WeaponKind>,
    secondary: WeaponKind,
    /// The gun on the bench.
    look: WeaponKind,
    fits: Fits,
    /// A brand new player sees three guns.
    first: bool,
    pad: bool,
}

/// Rebuilt on change, and every frame while it slides so the fade starts from fresh colours.
#[allow(clippy::too_many_arguments)]
fn rebuild(
    mut commands: Commands,
    (all, pad): (Res<AllGuns>, Res<PadInUse>),
    sim: Res<Sim>,
    me: Res<LocalPlayer>,
    profile: Res<Profile>,
    bench: Res<Bench>,
    root: Single<(Entity, &ShopRoot)>,
    mut last: Local<Option<Shown>>,
) {
    let Some(s) = sim.0.soldier(me.0) else { return };
    let (primary, secondary) = picked(s);
    let shown = Shown {
        team: s.team,
        can_pick: !s.alive || kickback_sim::rules::can_buy(&sim.0, s),
        alive: s.alive,
        primary,
        secondary,
        look: bench.gun(primary, secondary),
        fits: profile.fits,
        first: profile.xp == 0 && !all.0,
        pad: pad.0,
    };
    let (root, ShopRoot(t)) = *root;
    let sliding = *t > 0.0 && *t < 1.0;
    if *t == 0.0 || (!sliding && last.as_ref() == Some(&shown)) {
        return;
    }
    *last = Some(shown.clone());
    let shift = -36.0 * (1.0 - ui::ease(*t));

    let panel = Node { width: percent(100), max_width: px(1500), height: percent(100), flex_direction: FlexDirection::Column, ..default() };
    commands.entity(root).despawn_children().with_children(|p| {
        p.spawn((panel, UiTransform::from_translation(Val2::px(shift, 0.0)))).with_children(|p| {
            p.spawn(Node { justify_content: JustifyContent::SpaceBetween, align_items: AlignItems::Center, ..default() }).with_children(|p| {
                p.spawn(Node { align_items: AlignItems::Center, column_gap: px(10), ..default() }).with_children(|p| {
                    p.spawn((caps(if shown.first { "PICK ONE" } else { "LOADOUT" }, 44.0, INK), TextLayout::no_wrap(), Node { margin: UiRect::right(px(24)), ..default() }));
                    if !shown.first {
                        p.spawn((Stop(Place::Loadout, BARRACKS_STOP), ShopButton(Some(Press::Barracks)), Node { align_items: AlignItems::Center, column_gap: px(10), padding: UiRect::new(px(14), px(22), px(7), px(9)), ..default() }, plate(PANEL))).with_children(|p| {
                            p.spawn(icon(Icon::Shirt, 22.0, INK));
                            p.spawn((caps("BARRACKS", 15.0, INK), TextLayout::no_wrap()));
                            p.spawn((caps("LOOKS, MEDALS, GOALS", 11.0, DIM), TextLayout::no_wrap()));
                        });
                    }
                });
                if !shown.first {
                }
            });

            p.spawn(Node { flex_grow: 1.0, flex_direction: FlexDirection::Column, padding: UiRect::vertical(px(20)), ..default() })
                .with_children(|p| if shown.first { starters(p, &shown, &bench) } else { weapons(p, &shown, &bench) });

            p.spawn(Node { justify_content: JustifyContent::SpaceBetween, align_items: AlignItems::Center, ..default() }).with_children(|p| {
                p.spawn(Node { align_items: AlignItems::Center, column_gap: px(10), ..default() }).with_children(|p| {
                    p.spawn(icon(if shown.can_pick { Icon::Check } else { Icon::Lock }, 20.0, if shown.can_pick { GOLD } else { DIM }));
                    p.spawn(caps(buy_clock(&sim.0, s), 13.0, if shown.can_pick { GOLD } else { DIM }));
                });
                p.spawn(Node { align_items: AlignItems::Center, column_gap: px(8), ..default() }).with_children(|p| {
                    p.spawn(keycap("B", 13.0, DIM));
                    p.spawn(caps("CLOSE", 13.0, DIM));
                });
            });
        });
    });
}

/// What a gun is good for, in a word or two.
fn good_for(kind: WeaponKind) -> &'static str {
    match kind {
        WeaponKind::Smg => "CLOSE",
        WeaponKind::Vector => "VERY CLOSE",
        WeaponKind::Shotgun => "CLOSE",
        WeaponKind::Ak => "HARD HITS",
        WeaponKind::Aug => "STEADY",
        WeaponKind::Lmg => "SUPPORT",
        WeaponKind::Dmr => "FAR",
        WeaponKind::Sniper => "VERY FAR",
        WeaponKind::GrenadeLauncher => "OVER COVER",
        WeaponKind::Pistol => "QUICK",
        WeaponKind::Revolver => "HARD HITS",
        WeaponKind::MachinePistol => "FAST",
        WeaponKind::SawnOff => "VERY CLOSE",
        WeaponKind::Rocket => "WALLS",
        WeaponKind::Tools => "BUILD",
        _ => "ALL ROUND",
    }
}

fn buy(shown: &Shown, kind: WeaponKind) -> ShopButton {
    let owned = shown.primary == Some(kind) || shown.secondary == kind;
    ShopButton((shown.can_pick && !owned).then_some(Press::Buy(kind)))
}

/// Three big cards for the first pick of a new player.
fn starters(p: &mut ChildSpawnerCommands, shown: &Shown, bench: &Bench) {
    p.spawn(Node { column_gap: px(20), max_width: px(1080), margin: UiRect::top(px(30)), ..default() }).with_children(|p| {
        for (kind, (_, key)) in STARTERS.into_iter().zip(PICK_KEYS) {
            let yours = shown.primary == Some(kind);
            p.spawn((
                Stop(Place::Loadout, kind as u32),
                buy(shown, kind),
                Node { flex_grow: 1.0, flex_basis: px(0), flex_direction: FlexDirection::Column, align_items: AlignItems::Center, row_gap: px(6), padding: UiRect::new(px(20), px(20), px(28), px(24)), ..default() },
                plate(if yours { PANEL.mix(&GOLD, 0.2) } else { PANEL }),
            ))
            .with_children(|p| {
                p.spawn(bench.gun_picture(kind, 260.0, Color::WHITE));
                p.spawn((caps(good_for(kind), 32.0, if yours { GOLD } else { INK }), TextLayout::no_wrap()));
                p.spawn((caps(kind.stats().name.to_uppercase(), 15.0, DIM), TextLayout::no_wrap()));
                if !shown.pad {
                    p.spawn((Node { margin: UiRect::top(px(12)), ..default() }, children![keycap(key, 18.0, INK)]));
                }
            });
        }
    });
    p.spawn((Stop(Place::Loadout, ALL_GUNS_STOP), ShopButton(Some(Press::AllGuns)), Node { align_self: AlignSelf::FlexStart, margin: UiRect::top(px(24)), padding: UiRect::new(px(18), px(26), px(8), px(10)), ..default() }, plate(PANEL)))
        .with_child(caps("ALL GUNS", 15.0, DIM));
}

fn weapons(p: &mut ChildSpawnerCommands, shown: &Shown, bench: &Bench) {
    p.spawn(Node { column_gap: px(28), ..default() }).with_children(|p| {
        p.spawn(Node { flex_grow: 1.5, row_gap: px(14), ..column() }).with_children(|p| {
            p.spawn(Node { display: Display::Grid, grid_template_columns: vec![RepeatedGridTrack::flex(2, 1.0)], column_gap: px(8), row_gap: px(7), ..default() }).with_children(|p| {
                for (&kind, (_, key)) in WeaponKind::PRIMARIES.iter().zip(PICK_KEYS) {
                    gun_card(p, shown, bench, kind, key);
                }
            });
            p.spawn(Node { align_items: AlignItems::Center, column_gap: px(10), ..default() }).with_children(|p| {
                p.spawn(icon(Icon::Pistol, 20.0, INK));
                p.spawn(caps("SIDEARM", 15.0, INK));
                if !shown.pad {
                    p.spawn(keycap("SHIFT", 11.0, DIM));
                    p.spawn(keycap("1 TO 7", 11.0, DIM));
                }
            });
            p.spawn(Node { column_gap: px(7), ..default() }).with_children(|p| {
                for &kind in &WeaponKind::SECONDARIES {
                    side_card(p, shown, bench, kind);
                }
            });
        });
        p.spawn(column()).with_children(|p| {
            let held = if shown.look.is_secondary() { Some(shown.secondary) } else { shown.primary };
            bench::column(p, bench, shown.look, held, &shown.fits, shown.pad);
        });
    });
}

fn column() -> Node {
    Node { flex_grow: 1.0, flex_basis: px(0), min_width: px(0), flex_direction: FlexDirection::Column, row_gap: px(6), ..default() }
}

/// Yours is gold, one that cannot be picked now is dim: the plate, the words and the picture.
fn card_colors(shown: &Shown, kind: WeaponKind) -> (Color, Color, Color) {
    let yours = shown.primary == Some(kind) || shown.secondary == kind;
    match (yours, shown.can_pick) {
        (true, _) => (PANEL.mix(&GOLD, 0.2), GOLD, Color::WHITE),
        (_, true) => (PANEL, INK, Color::WHITE),
        _ => (PANEL.with_alpha(0.5), DIM, Color::WHITE.with_alpha(0.55)),
    }
}

fn gun_card(p: &mut ChildSpawnerCommands, shown: &Shown, bench: &Bench, kind: WeaponKind, key: &str) {
    let (back, ink, tint) = card_colors(shown, kind);
    p.spawn((
        Stop(Place::Loadout, kind as u32),
        buy(shown, kind),
        Node { align_items: AlignItems::Center, column_gap: px(8), height: px(64), min_width: px(0), padding: UiRect::new(px(10), px(16), px(3), px(3)), overflow: Overflow::clip(), ..default() },
        plate(back),
    ))
    .with_children(|p| {
        p.spawn(bench.gun_picture(kind, 112.0, tint));
        p.spawn(Node { flex_grow: 1.0, flex_basis: px(0), min_width: px(0), flex_direction: FlexDirection::Column, ..default() }).with_children(|p| {
            p.spawn((caps(kind.stats().name.to_uppercase(), 15.0, ink), TextLayout::no_wrap()));
            p.spawn((caps(good_for(kind), 12.0, DIM), TextLayout::no_wrap()));
        });
        if !shown.pad {
            p.spawn(keycap(key, 13.0, DIM));
        }
    });
}

fn side_card(p: &mut ChildSpawnerCommands, shown: &Shown, bench: &Bench, kind: WeaponKind) {
    let (back, ink, tint) = card_colors(shown, kind);
    p.spawn((
        Stop(Place::Loadout, kind as u32),
        buy(shown, kind),
        Node {
            flex_grow: 1.0,
            flex_basis: px(0),
            min_width: px(0),
            flex_direction: FlexDirection::Column,
            align_items: AlignItems::Center,
            row_gap: px(2),
            padding: UiRect::new(px(5), px(5), px(8), px(9)),
            overflow: Overflow::clip(),
            ..default()
        },
        plate(back),
    ))
    .with_children(|p| {
        p.spawn(bench.gun_picture(kind, 84.0, tint));
        p.spawn((text(kind.stats().name.to_uppercase(), 11.0, ink), TextLayout::no_wrap()));
    });
}
