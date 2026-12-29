//! The barracks: the player's soldier in a hut under a lamp, and next to him his looks, guns, medals, goals and record.

use std::cmp::Reverse;

use bevy::{
    asset::{AssetPath, embedded_asset, embedded_path},
    camera::{RenderTarget, ScalingMode, primitives::MeshAabb, visibility::RenderLayers},
    core_pipeline::tonemapping::Tonemapping,
    input::InputSystems,
    picking::hover::Hovered,
    prelude::*,
    render::render_resource::{AsBindGroup, TextureFormat},
    shader::ShaderRef,
    sprite_render::{AlphaMode2d, Material2d, Material2dPlugin},
};
use kickback_sim::{Look, Part, WeaponKind, look::FINISHES};

use crate::{
    LocalPlayer, Sim,
    bench::picked,
    career::{self, GoalView, MASTERY, Medal, Need, Profile, ROMAN, days_left, need_text},
    debrief::meter,
    focus::{Chosen, Focus, Place, Stop},
    guns::{Gun, GunArt, SWATCHES},
    medal_art::MedalArt,
    menu::MenuOpen,
    pad::Nav,
    shop_ui::ShopOpen,
    soldier_view::{self, SoldierArt, SoldierMaterial, figure},
    ui::{self, DIM, FAINT, GOLD, INK, PANEL, RUST, caps, keycap, text},
    wardrobe::Wardrobe,
};

const SLATE: Color = Color::srgb(0.5, 0.62, 0.84);
const SHADE: Color = Color::srgb(0.012, 0.014, 0.018);

const LAYER: usize = 7;
const PICTURE: UVec2 = UVec2::new(1920, 1080);
/// What the picture shows of the hut. The shader is drawn for this height.
const HIGH: f32 = 74.0;
const MIDDLE: Vec2 = Vec2::new(22.0, 27.0);
const MAN_X: f32 = 12.0;
/// The lamp hangs on a cord from here.
const HOOK: Vec2 = Vec2::new(25.5, 85.0);
const CORD: f32 = 28.0;
const EDGE: f32 = 64.0;
const PANEL_WIDTH: f32 = 540.0;

pub struct BarracksPlugin;

impl Plugin for BarracksPlugin {
    fn build(&self, app: &mut App) {
        embedded_asset!(app, "barracks.wesl");
        app.add_plugins(Material2dPlugin::<Hut>::default())
            .init_resource::<Barracks>()
            .init_resource::<Trying>()
            .add_systems(Startup, build_hut)
            .add_systems(PostStartup, (setup, demo).chain())
            .add_systems(PreUpdate, keys.after(InputSystems).after(crate::focus::walk).before(crate::menu::swallow_input))
            // Before the pose, so a new figure never shows with its limbs in a heap.
            .add_systems(Update, (visit, pick, pages, try_on, furnish, dress).chain().before(soldier_view::pose_figures))
            .add_systems(Update, (light, fit_picture, hover));
    }
}

/// It opens over the main menu or the loadout, so the game below already gets no input.
#[derive(Resource)]
pub struct Barracks {
    pub open: bool,
    page: Page,
    part: Part,
    gun: WeaponKind,
    /// The side whose uniform the soldier wears: 0 red, 1 blue.
    role: usize,
    picture: Handle<Image>,
}

impl Default for Barracks {
    fn default() -> Barracks {
        Barracks { open: false, page: Page::Soldier, part: Part::Head, gun: WeaponKind::Rifle, role: 0, picture: Handle::default() }
    }
}

/// The style under the mouse, which the soldier tries on, also when it is still locked.
#[derive(Resource, Default)]
struct Trying(Option<Act>);

#[derive(Clone, Copy, PartialEq)]
pub enum Page {
    Soldier,
    Guns,
    Medals,
    Goals,
}

impl Page {
    const ALL: [Page; 4] = [Page::Soldier, Page::Guns, Page::Medals, Page::Goals];

    fn name(self) -> &'static str {
        match self {
            Page::Soldier => "SOLDIER",
            Page::Guns => "GUNS",
            Page::Medals => "MEDALS",
            Page::Goals => "GOALS",
        }
    }

    fn step(self, by: usize) -> Page {
        Page::ALL[(self as usize + by) % Page::ALL.len()]
    }
}

/// What a click does.
#[derive(Component, Clone, Copy, PartialEq)]
pub enum Act {
    Close,
    Turn(Page),
    Pick(Part),
    Wear(Part, u8),
    Gun(WeaponKind),
    Paint(WeaponKind, u8),
    Side(usize),
}

impl Act {
    fn stop(self) -> Stop {
        let n = match self {
            Act::Turn(page) => page as u32,
            Act::Pick(part) => 100 + part as u32,
            Act::Wear(_, style) => 200 + style as u32,
            Act::Gun(gun) => 300 + gun as u32,
            Act::Paint(_, finish) => 400 + finish as u32,
            Act::Side(role) => 900 + role as u32,
            Act::Close => 910,
        };
        Stop(Place::Barracks, n)
    }
}

/// Background at rest and under the mouse.
#[derive(Component)]
struct Tone(Color, Color);

#[derive(Component)]
struct Root;

#[derive(Component)]
struct Picture;

#[derive(Component)]
struct Content;

#[derive(Component)]
struct HutCamera;

/// A gun on the rack or a medal in the case.
#[derive(Component)]
struct Furniture;

#[derive(Asset, TypePath, AsBindGroup, Clone)]
struct Hut {
    /// Seconds, 1 for the air in front of the soldier, how far the lamp is on, how far the eye has drifted sideways.
    #[uniform(0)]
    info: Vec4,
    /// The bulb, the angle the lamp swings at, where the soldier stands.
    #[uniform(0)]
    lamp: Vec4,
}

impl Material2d for Hut {
    fn fragment_shader() -> ShaderRef {
        ShaderRef::Path(AssetPath::from_path_buf(embedded_path!("barracks.wesl")).with_source("embedded"))
    }

    fn alpha_mode(&self) -> AlphaMode2d {
        if self.info.y > 0.5 { AlphaMode2d::Blend } else { AlphaMode2d::Opaque }
    }
}

fn build_hut(
    mut commands: Commands,
    mut images: ResMut<Assets<Image>>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut huts: ResMut<Assets<Hut>>,
    mut barracks: ResMut<Barracks>,
) {
    barracks.picture = images.add(Image::new_target_texture(PICTURE.x, PICTURE.y, TextureFormat::Rgba8UnormSrgb, None));
    let width = HIGH * PICTURE.x as f32 / PICTURE.y as f32;
    commands.spawn((
        HutCamera,
        Camera2d,
        Camera { order: -2, is_active: false, clear_color: Color::BLACK.into(), ..default() },
        RenderTarget::Image(barracks.picture.clone().into()),
        Projection::Orthographic(OrthographicProjection { scaling_mode: ScalingMode::Fixed { width, height: HIGH }, ..OrthographicProjection::default_2d() }),
        Transform::from_translation(MIDDLE.extend(0.0)),
        Tonemapping::None,
        Msaa::Off,
        RenderLayers::layer(LAYER),
    ));
    let sheet = meshes.add(Rectangle::new(width + 10.0, HIGH + 10.0));
    for (front, z) in [(0.0, 0.0), (1.0, 20.0)] {
        let hut = Hut { info: Vec4::new(0.0, front, 0.0, 0.0), lamp: Vec4::new(HOOK.x, HOOK.y - CORD, 0.0, MAN_X) };
        commands.spawn((Mesh2d(sheet.clone()), MeshMaterial2d(huts.add(hut)), Transform::from_translation(MIDDLE.extend(z)), RenderLayers::layer(LAYER)));
    }
}

fn setup(mut commands: Commands, barracks: Res<Barracks>, camera: Single<Entity, With<IsDefaultUiCamera>>) {
    let whole = || Node { position_type: PositionType::Absolute, width: percent(100), height: percent(100), ..default() };
    commands
        .spawn((Root, Node { display: Display::None, overflow: Overflow::clip(), ..whole() }, BackgroundColor(SHADE), GlobalZIndex(210), UiTargetCamera(*camera)))
        .with_children(|p| {
            p.spawn((Picture, ImageNode::new(barracks.picture.clone()), whole(), Pickable::IGNORE));
            p.spawn((
                whole(),
                Pickable::IGNORE,
                BackgroundGradient(vec![
                    LinearGradient::to_right(vec![
                        ColorStop::px(SHADE, 0),
                        ColorStop::px(SHADE.with_alpha(0.9), EDGE + PANEL_WIDTH * 0.8),
                        ColorStop::px(SHADE.with_alpha(0.0), EDGE + PANEL_WIDTH + 170.0),
                    ])
                    .into(),
                    LinearGradient::to_bottom(vec![ColorStop::percent(SHADE.with_alpha(0.0), 70), ColorStop::percent(SHADE.with_alpha(0.85), 100)]).into(),
                ]),
            ));
            p.spawn((Content, whole(), Pickable::IGNORE));
        });
}

/// `KICKBACK_BARRACKS_DEMO` opens the barracks on a page (soldier, guns, medals or goals), for `--shot`.
fn demo(mut barracks: ResMut<Barracks>, mut menu: ResMut<MenuOpen>) {
    let Ok(page) = std::env::var("KICKBACK_BARRACKS_DEMO") else { return };
    menu.0 = true;
    barracks.open = true;
    barracks.page = Page::ALL.into_iter().find(|p| p.name().eq_ignore_ascii_case(&page)).unwrap_or(Page::Soldier);
}

/// Esc leaves, and Q and E or the shoulder buttons turn the pages. No key or click gets through to the menu below.
fn keys(
    mut nav: ResMut<Nav>,
    mut barracks: ResMut<Barracks>,
    mut keys: ResMut<ButtonInput<KeyCode>>,
    mut mouse: ResMut<ButtonInput<MouseButton>>,
) {
    if !barracks.open {
        return;
    }
    if nav.back {
        barracks.open = false;
    }
    match nav.tab {
        0 => {}
        way if way > 0 => barracks.page = barracks.page.step(1),
        _ => barracks.page = barracks.page.step(Page::ALL.len() - 1),
    }
    *nav = Nav::default();
    keys.reset_all();
    mouse.reset_all();
}

/// The soldier comes in with his own side and gun. When the menu below closes, for example on a respawn, the barracks close too.
fn visit(
    mut barracks: ResMut<Barracks>,
    menu: Res<MenuOpen>,
    shop: Res<ShopOpen>,
    sim: Res<Sim>,
    me: Res<LocalPlayer>,
    mut focus: ResMut<Focus>,
    mut was: Local<bool>,
    mut page: Local<Option<Page>>,
) {
    if barracks.open && !menu.0 && !shop.0 {
        barracks.open = false;
    }
    if barracks.open
        && !*was
        && let Some(s) = sim.0.soldier(me.0)
    {
        barracks.role = soldier_view::role(&sim.0, s);
        barracks.gun = picked(s).0.filter(|k| WeaponKind::PRIMARIES.contains(k)).unwrap_or(WeaponKind::Rifle);
    }
    *was = barracks.open;
    // The gold frame starts on the tab of the page.
    let now = barracks.open.then_some(barracks.page);
    if *page != now {
        *page = now;
        focus.0 = now.map(|p| p as u32);
    }
}

fn pick(mut chosen: MessageReader<Chosen>, acts: Query<&Act>, mut barracks: ResMut<Barracks>, mut profile: ResMut<Profile>) {
    let Some(&act) = chosen.read().filter_map(|c| acts.get(c.0).ok()).last() else { return };
    match act {
        Act::Close => barracks.open = false,
        Act::Turn(page) => barracks.page = page,
        Act::Pick(part) => barracks.part = part,
        Act::Gun(gun) => barracks.gun = gun,
        Act::Side(role) => barracks.role = role,
        Act::Wear(part, style) => {
            if profile.need(part, style) == Need::Open {
                profile.look.parts[part as usize] = style;
                profile.save();
            }
        }
        Act::Paint(gun, finish) => {
            if profile.finish_open(gun, finish) {
                profile.look.finish[gun as usize] = finish;
                profile.save();
            }
        }
    }
}

fn hover(mut buttons: Query<(&Tone, &Hovered, &mut BackgroundColor), Changed<Hovered>>) {
    for (tone, hovered, mut background) in &mut buttons {
        background.0 = if hovered.get() { tone.1 } else { tone.0 };
    }
}

/// The mouse moves the gold frame too, so the frame alone tells what to try on.
fn try_on(focus: Res<Focus>, mut trying: ResMut<Trying>, buttons: Query<(&Act, &Stop)>) {
    let now = buttons.iter().find(|(act, stop)| focus.0 == Some(stop.1) && matches!(act, Act::Wear(..) | Act::Paint(..))).map(|(act, _)| *act);
    if trying.0 != now {
        trying.0 = now;
    }
}

/// The figure is made again when what it wears or holds changes.
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
fn dress(
    mut commands: Commands,
    barracks: Res<Barracks>,
    trying: Res<Trying>,
    profile: Res<Profile>,
    art: Res<SoldierArt>,
    mut wardrobe: ResMut<Wardrobe>,
    mut guns: ResMut<GunArt>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<SoldierMaterial>>,
    mut shown: Local<Option<(Entity, (Look, usize, Gun))>>,
) {
    if !barracks.open {
        return;
    }
    let mut look = profile.look;
    match trying.0 {
        Some(Act::Wear(part, style)) => look.parts[part as usize] = style,
        Some(Act::Paint(gun, finish)) => look.finish[gun as usize] = finish,
        _ => {}
    }
    let kind = barracks.gun;
    let now = (look, barracks.role, (kind, profile.fits[kind as usize], look.finish[kind as usize]));
    if shown.is_some_and(|(_, worn)| worn == now) {
        return;
    }
    if let Some((old, _)) = shown.take() {
        commands.entity(old).despawn();
    }
    let man = figure(&mut commands, RenderLayers::layer(LAYER), &mut wardrobe, &mut guns, &mut meshes, &mut materials, &art, &now.0, now.1, now.2);
    commands.entity(man).insert(Transform::from_xyz(MAN_X, 0.0, 5.0));
    *shown = Some((man, now));
}

/// The three guns with the most kills hang on the rack, and every medal earned lies in the case.
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
fn furnish(
    mut commands: Commands,
    barracks: Res<Barracks>,
    profile: Res<Profile>,
    medals: Res<MedalArt>,
    mut guns: ResMut<GunArt>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<SoldierMaterial>>,
    old: Query<Entity, With<Furniture>>,
    mut shown: Local<Option<([Gun; 3], Vec<Medal>)>>,
) {
    if !barracks.open {
        return;
    }
    let mut kinds = all_guns();
    kinds.sort_by_key(|&k| Reverse(profile.mastery(k).0));
    let rack: [Gun; 3] = std::array::from_fn(|i| (kinds[i], profile.fits[kinds[i] as usize], profile.look.finish[kinds[i] as usize]));
    let earned: Vec<Medal> = Medal::ALL.into_iter().filter(|&m| profile.medals[m as usize] > 0).collect();
    if shown.as_ref().is_some_and(|(r, e)| *r == rack && *e == earned) {
        return;
    }
    for entity in &old {
        commands.entity(entity).despawn();
    }
    let paint = materials.add(SoldierMaterial::studio());
    for (i, &gun) in rack.iter().enumerate() {
        let mesh = guns.whole(&mut meshes, gun);
        let Some(b) = meshes.get(&mesh).and_then(|m| m.get_aabb()) else { continue };
        let scale = (7.6 / b.half_extents.x).min(0.55);
        let at = Vec3::new(43.0 - b.center.x * scale, 51.2 - 5.3 * i as f32 - b.center.y * scale, 2.0);
        commands.spawn((Furniture, Mesh2d(mesh), MeshMaterial2d(paint.clone()), Transform::from_translation(at).with_scale(Vec3::new(scale, scale, 1.0)), RenderLayers::layer(LAYER)));
    }
    for (i, &medal) in earned.iter().enumerate() {
        let at = Vec3::new(38.0 + 2.0 * (i % 6) as f32, 20.7 - 2.5 * (i / 6) as f32, 2.0);
        commands.spawn((
            Furniture,
            Sprite { image: medals.medal(medal), custom_size: Some(Vec2::new(1.74, 2.32)), color: Color::srgb(0.88, 0.8, 0.7), ..default() },
            Transform::from_translation(at),
            RenderLayers::layer(LAYER),
        ));
    }
    *shown = Some((rack, earned));
}

/// The lamp flickers on when the player comes in, swings, and settles.
fn light(
    time: Res<Time>,
    barracks: Res<Barracks>,
    camera: Single<(&mut Camera, &mut Transform), With<HutCamera>>,
    sheets: Query<&MeshMaterial2d<Hut>>,
    mut huts: ResMut<Assets<Hut>>,
    mut age: Local<f32>,
) {
    let (mut camera, mut eye) = camera.into_inner();
    if camera.is_active != barracks.open {
        camera.is_active = barracks.open;
    }
    if !barracks.open {
        *age = 0.0;
        return;
    }
    *age += time.delta_secs();
    let t = time.elapsed_secs();
    let on = match *age {
        a if a < 0.18 => 0.0,
        a if a < 0.26 => 0.7,
        a if a < 0.42 => 0.08,
        a => (0.6 + (a - 0.42) * 1.6).min(1.0) - 0.025 * (0.5 + 0.5 * (t * 23.0).sin() * (t * 7.3).sin()),
    };
    let swing = 0.022 * (t * 1.15).sin() + 0.1 * (-*age * 0.45).exp() * (*age * 1.9).sin();
    let bulb = HOOK + CORD * Vec2::new(swing.sin(), -swing.cos());
    let drift = 0.9 * (t * 0.17).sin();
    eye.translation.x = MIDDLE.x + drift;
    for sheet in &sheets {
        if let Some(mut hut) = huts.get_mut(&sheet.0) {
            hut.info = Vec4::new(t, hut.info.y, on, drift);
            hut.lamp = Vec4::new(bulb.x, bulb.y, swing, MAN_X);
        }
    }
}

/// The picture covers the window. On a narrow one it moves right, so the soldier never stands behind the text.
fn fit_picture(root: Single<&ComputedNode, With<Root>>, mut picture: Single<&mut Node, With<Picture>>) {
    let size = root.size() * root.inverse_scale_factor();
    if size.min_element() <= 0.0 {
        return;
    }
    let aspect = PICTURE.x as f32 / PICTURE.y as f32;
    let wide = size.x.max(size.y * aspect);
    let man = 0.5 + (MAN_X - MIDDLE.x) / (HIGH * aspect);
    let left = ((size.x - wide) * 0.5).max(EDGE + PANEL_WIDTH + (0.1 - man) * wide);
    let (left, top, width, height) = (px(left), px((size.y - wide / aspect) * 0.5), px(wide), px(wide / aspect));
    if (picture.left, picture.top, picture.width, picture.height) != (left, top, width, height) {
        (picture.left, picture.top, picture.width, picture.height) = (left, top, width, height);
    }
}

fn all_guns() -> Vec<WeaponKind> {
    WeaponKind::PRIMARIES.into_iter().chain(WeaponKind::SECONDARIES).collect()
}

/// Everything the pages show.
#[derive(PartialEq)]
struct Shown {
    page: Page,
    part: Part,
    gun: WeaponKind,
    role: usize,
    profile: Profile,
}

/// Built again only when something on it changes, so the button under the mouse stays.
fn pages(
    mut commands: Commands,
    barracks: Res<Barracks>,
    profile: Res<Profile>,
    art: Res<MedalArt>,
    mut root: Single<&mut Node, With<Root>>,
    content: Single<Entity, With<Content>>,
    mut shown: Local<Option<Shown>>,
) {
    let display = if barracks.open { Display::Flex } else { Display::None };
    if root.display != display {
        root.display = display;
    }
    if !barracks.open {
        if shown.take().is_some() {
            commands.entity(*content).despawn_children();
        }
        return;
    }
    if shown.is_some() && !barracks.is_changed() && !profile.is_changed() {
        return;
    }
    let mut now = Shown { page: barracks.page, part: barracks.part, gun: barracks.gun, role: barracks.role, profile: profile.clone() };
    // The clock runs on during a round.
    now.profile.totals.seconds = now.profile.totals.seconds / 60 * 60;
    if shown.as_ref() == Some(&now) {
        return;
    }
    commands.entity(*content).despawn_children().with_children(|p| {
        p.spawn(Node { position_type: PositionType::Absolute, left: px(EDGE), top: px(44), width: px(PANEL_WIDTH), flex_direction: FlexDirection::Column, ..default() }).with_children(|p| {
            p.spawn((caps("BARRACKS", 54.0, INK), TextLayout::no_wrap()));
            p.spawn(Node { column_gap: px(8), margin: UiRect::vertical(px(18)), ..default() }).with_children(|p| {
                for page in Page::ALL {
                    tab(p, Act::Turn(page), page.name(), page == now.page, RUST);
                }
            });
            match now.page {
                Page::Soldier => soldier_page(p, &now),
                Page::Guns => guns_page(p, &now),
                Page::Medals => medals_page(p, &now.profile, &art),
                Page::Goals => goals_page(p, &now.profile),
            }
        });
        p.spawn(Node { position_type: PositionType::Absolute, left: px(EDGE), bottom: px(32), align_items: AlignItems::Center, column_gap: px(26), ..default() }).with_children(|p| {
            p.spawn((
                Act::Close,
                Act::Close.stop(),
                Node { align_items: AlignItems::Center, column_gap: px(12), padding: UiRect::new(px(14), px(26), px(8), px(10)), ..default() },
                ui::plate(PANEL),
            ))
            .with_children(|p| {
                p.spawn(keycap("ESC", 12.0, DIM));
                p.spawn(caps("BACK", 18.0, INK));
            });
            p.spawn(Node { align_items: AlignItems::Center, column_gap: px(4), ..default() }).with_children(|p| {
                p.spawn((caps("UNIFORM", 11.0, DIM), Node { margin: UiRect::right(px(6)), ..default() }));
                tab(p, Act::Side(0), "RED", now.role == 0, RUST);
                tab(p, Act::Side(1), "BLUE", now.role == 1, SLATE);
            });
        });
        plate(p, &now.profile, &art);
    });
    *shown = Some(now);
}

fn tab(p: &mut ChildSpawnerCommands, act: Act, label: &str, on: bool, color: Color) {
    p.spawn((
        act,
        act.stop(),
        Node { justify_content: JustifyContent::Center, padding: UiRect::new(px(14), px(20), px(7), px(9)), ..default() },
        ui::plate(if on { color } else { PANEL }),
    ))
    .with_child((caps(label, 14.0, if on { INK } else { DIM }), TextLayout::no_wrap()));
}

fn row(p: &mut ChildSpawnerCommands, act: Act, on: bool, pad: f32, inside: impl FnOnce(&mut ChildSpawnerCommands)) {
    let tone = if on { Tone(RUST.with_alpha(0.24), RUST.with_alpha(0.34)) } else { Tone(Color::NONE, INK.with_alpha(0.07)) };
    let idle = tone.0;
    p.spawn((
        act,
        act.stop(),
        tone,
        Node { align_items: AlignItems::Center, column_gap: px(10), padding: UiRect::axes(px(10), px(pad)), border: UiRect::left(px(3)), ..default() },
        BorderColor::all(if on { RUST } else { Color::NONE }),
        BackgroundColor(idle),
    ))
    .with_children(inside);
}

fn column(width: f32) -> Node {
    Node { width: px(width), flex_direction: FlexDirection::Column, row_gap: px(1), ..default() }
}

/// A name that takes the room and pushes what follows to the right.
fn wide(value: impl Into<String>, size: f32, color: Color) -> impl Bundle {
    (text(value, size, color), Node { flex_grow: 1.0, ..default() }, TextLayout::no_wrap())
}

fn hint(p: &mut ChildSpawnerCommands, words: &str) {
    p.spawn((text(words, 12.0, DIM), Node { margin: UiRect::new(px(13), px(0), px(12), px(0)), ..default() }));
}

fn soldier_page(p: &mut ChildSpawnerCommands, now: &Shown) {
    let look = now.profile.look;
    p.spawn(Node { column_gap: px(24), ..default() }).with_children(|p| {
        p.spawn(column(200.0)).with_children(|p| {
            for part in Part::ALL {
                row(p, Act::Pick(part), part == now.part, 5.0, |p| {
                    p.spawn(Node { flex_direction: FlexDirection::Column, row_gap: px(1), ..default() }).with_children(|p| {
                        p.spawn(caps(part.name().to_uppercase(), 10.0, DIM));
                        p.spawn(text(part.styles()[usize::from(look.style(part))], 16.0, INK));
                    });
                });
            }
        });
        p.spawn(column(PANEL_WIDTH - 224.0)).with_children(|p| {
            for (style, name) in (0u8..).zip(now.part.styles()) {
                let need = now.profile.need(now.part, style);
                let worn = look.style(now.part) == style;
                row(p, Act::Wear(now.part, style), worn, 7.0, |p| {
                    p.spawn(wide(*name, 17.0, if need == Need::Open { INK } else { DIM }));
                    if worn {
                        p.spawn(caps("WORN", 10.0, INK));
                    } else if need != Need::Open {
                        p.spawn((caps(need_text(need), 10.0, GOLD), TextLayout::no_wrap()));
                    }
                });
            }
            hint(p, "Point at a style to see it on your soldier.");
        });
    });
}

fn guns_page(p: &mut ChildSpawnerCommands, now: &Shown) {
    p.spawn(Node { column_gap: px(24), ..default() }).with_children(|p| {
        p.spawn(column(236.0)).with_children(|p| {
            for gun in all_guns() {
                let (kills, level, _) = now.profile.mastery(gun);
                row(p, Act::Gun(gun), gun == now.gun, 3.0, |p| {
                    p.spawn(wide(gun.stats().name, 15.0, if kills > 0 { INK } else { DIM }));
                    if level > 0 {
                        p.spawn(caps(ROMAN[level - 1], 10.0, GOLD));
                    }
                    p.spawn(text(format!("{kills}"), 13.0, DIM));
                });
            }
        });
        p.spawn(column(PANEL_WIDTH - 260.0)).with_children(|p| {
            let (kills, level, next) = now.profile.mastery(now.gun);
            p.spawn(Node { padding: UiRect::left(px(13)), flex_direction: FlexDirection::Column, row_gap: px(6), margin: UiRect::bottom(px(14)), ..default() }).with_children(|p| {
                p.spawn(text(now.gun.stats().name, 26.0, INK));
                p.spawn(caps(if level > 0 { format!("MASTERY {}", ROMAN[level - 1]) } else { "NO MASTERY YET".to_string() }, 11.0, GOLD));
                meter(p, next.map_or(1.0, |n| kills as f32 / n as f32), GOLD, 4.0);
                p.spawn(caps(next.map_or(format!("{kills} KILLS"), |n| format!("{kills} OF {n} KILLS")), 10.0, DIM));
            });
            let worn = now.profile.look.finish[now.gun as usize];
            for (finish, name) in (0u8..).zip(FINISHES) {
                let i = usize::from(finish);
                let open = now.profile.finish_open(now.gun, finish);
                row(p, Act::Paint(now.gun, finish), worn == finish, 7.0, |p| {
                    p.spawn(Node::default()).with_children(|p| {
                        for color in SWATCHES[i] {
                            p.spawn((Node { width: px(11), height: px(18), ..default() }, BackgroundColor(if open { color } else { color.with_alpha(0.45) })));
                        }
                    });
                    p.spawn(wide(name, 16.0, if open { INK } else { DIM }));
                    if worn == finish {
                        p.spawn(caps("ON", 10.0, INK));
                    } else if !open {
                        p.spawn((caps(format!("{} KILLS", MASTERY[i - 1]), 10.0, GOLD), TextLayout::no_wrap()));
                    }
                });
            }
            hint(p, "Kills with a gun open its finishes.");
        });
    });
}

fn medals_page(p: &mut ChildSpawnerCommands, profile: &Profile, art: &MedalArt) {
    let earned = profile.medals.iter().filter(|&&n| n > 0).count();
    p.spawn((caps(format!("{earned} OF {} EARNED", Medal::ALL.len()), 11.0, GOLD), Node { margin: UiRect::bottom(px(12)), ..default() }));
    p.spawn(Node { display: Display::Grid, grid_template_columns: vec![RepeatedGridTrack::flex(2, 1.0)], column_gap: px(22), row_gap: px(4), ..default() }).with_children(|p| {
        for medal in Medal::ALL {
            let times = profile.medals[medal as usize];
            let has = times > 0;
            p.spawn(Node { align_items: AlignItems::Center, column_gap: px(12), ..default() }).with_children(|p| {
                p.spawn((
                    ImageNode { image: art.medal(medal), color: if has { Color::WHITE } else { Color::srgba(0.4, 0.42, 0.46, 0.4) }, ..default() },
                    Node { width: px(36), height: px(48), flex_shrink: 0.0, ..default() },
                ));
                p.spawn(Node { flex_direction: FlexDirection::Column, row_gap: px(1), flex_shrink: 1.0, ..default() }).with_children(|p| {
                    p.spawn(Node { column_gap: px(8), align_items: AlignItems::Baseline, ..default() }).with_children(|p| {
                        p.spawn((caps(medal.name().to_uppercase(), 12.0, if has { INK } else { DIM }), TextLayout::no_wrap()));
                        if times > 1 {
                            p.spawn(text(format!("x{times}"), 12.0, GOLD));
                        }
                    });
                    p.spawn(text(medal.about(), 11.0, DIM));
                });
            });
        }
    });
}

fn goals_page(p: &mut ChildSpawnerCommands, profile: &Profile) {
    let (hours, days) = days_left();
    goals(p, "TODAY", left(hours, "HOUR"), &profile.daily());
    goals(p, "THIS WEEK", left(days, "DAY"), &profile.weekly());
    p.spawn((caps("SERVICE RECORD", 14.0, INK), Node { margin: UiRect::new(px(0), px(0), px(10), px(8)), ..default() }));
    let t = &profile.totals;
    let rows = [
        ("ROUNDS", t.rounds.to_string()),
        ("ROUNDS WON", t.wins.to_string()),
        ("KILLS", t.kills.to_string()),
        ("DEATHS", t.deaths.to_string()),
        ("HEADSHOTS", t.headshots.to_string()),
        ("LONGEST KILL", format!("{} M", profile.longest)),
        ("TRENCHES TAKEN", t.captures.to_string()),
        ("REVIVES", t.revives.to_string()),
        ("BEST STREAK", profile.best_streak.to_string()),
        ("TIME IN ACTION", format!("{} H {} MIN", t.seconds / 3600, t.seconds / 60 % 60)),
    ];
    p.spawn(Node { display: Display::Grid, grid_template_columns: vec![RepeatedGridTrack::flex(2, 1.0)], column_gap: px(34), row_gap: px(5), ..default() }).with_children(|p| {
        for (name, value) in rows {
            p.spawn((Node { align_items: AlignItems::Center, padding: UiRect::bottom(px(4)), border: UiRect::bottom(px(1)), ..default() }, BorderColor::all(FAINT))).with_children(|p| {
                p.spawn((caps(name, 11.0, DIM), Node { flex_grow: 1.0, ..default() }));
                p.spawn(text(value, 15.0, INK));
            });
        }
    });
}

fn left(n: u32, unit: &str) -> String {
    format!("NEW ONES IN {n} {unit}{}", if n == 1 { "" } else { "S" })
}

fn goals(p: &mut ChildSpawnerCommands, title: &str, when: String, list: &[GoalView]) {
    p.spawn(Node { align_items: AlignItems::Baseline, margin: UiRect::bottom(px(8)), ..default() }).with_children(|p| {
        p.spawn((caps(title, 14.0, INK), Node { flex_grow: 1.0, ..default() }));
        p.spawn(caps(when, 10.0, DIM));
    });
    for goal in list {
        p.spawn(Node { flex_direction: FlexDirection::Column, row_gap: px(5), margin: UiRect::bottom(px(12)), ..default() }).with_children(|p| {
            p.spawn(Node { align_items: AlignItems::Baseline, column_gap: px(14), ..default() }).with_children(|p| {
                p.spawn(wide(goal.name, 15.0, if goal.done() { DIM } else { INK }));
                p.spawn(text(if goal.done() { "DONE".to_string() } else { format!("{} / {}", goal.have, goal.target) }, 13.0, if goal.done() { GOLD } else { DIM }));
                p.spawn((Node { width: px(64), justify_content: JustifyContent::End, ..default() }, children![text(format!("{} XP", goal.xp), 13.0, GOLD)]));
            });
            meter(p, goal.share(), if goal.done() { GOLD } else { RUST }, 3.0);
        });
    }
}

/// Bottom right: the rank, how far the next one is and what it opens.
fn plate(p: &mut ChildSpawnerCommands, profile: &Profile, art: &MedalArt) {
    let (rank, into, need) = career::rank(profile.xp);
    p.spawn(Node { position_type: PositionType::Absolute, right: px(EDGE), bottom: px(36), align_items: AlignItems::Center, column_gap: px(18), ..default() }).with_children(|p| {
        p.spawn((ImageNode::new(art.grade(career::grade(rank))), Node { width: px(84), height: px(84), ..default() }));
        p.spawn(Node { width: px(250), flex_direction: FlexDirection::Column, row_gap: px(5), ..default() }).with_children(|p| {
            p.spawn(Node { align_items: AlignItems::Baseline, ..default() }).with_children(|p| {
                p.spawn(wide(career::title(rank).to_uppercase(), 24.0, INK));
                p.spawn(caps(format!("RANK {rank}"), 12.0, DIM));
            });
            meter(p, into as f32 / need.max(1) as f32, RUST, 5.0);
            p.spawn(caps(format!("{into} / {need} XP"), 10.0, DIM));
            if let Some((at, name)) = profile.next_opening() {
                p.spawn(caps(format!("RANK {at} OPENS {name}"), 10.0, GOLD));
            }
        });
    });
}
