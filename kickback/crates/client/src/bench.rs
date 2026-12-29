//! The right side of the loadout: the gun from close by, its four bars and the parts that go on it. It also paints the small
//! pictures of all guns for the cards.

use bevy::{
    camera::{RenderTarget, ScalingMode, primitives::MeshAabb, visibility::RenderLayers},
    core_pipeline::tonemapping::Tonemapping,
    prelude::*,
    render::render_resource::TextureFormat,
};
use kickback_sim::{Fits, Mods, Soldier, WeaponKind, WeaponState, shop};

use crate::{
    LocalPlayer, Sim,
    focus::{Place, Stop},
    career::Profile,
    guns::{Gun, GunArt},
    shop_ui::{PART_STOPS, Press, ShopButton, ShopOpen},
    soldier_view::SoldierMaterial,
    ui::{BAD, DIM, FAINT, GOLD, GOOD, INK, Icon, PANEL, badge, caps, keycap, plate, text},
};

const LAYER: usize = 6;
const PICTURE: UVec2 = UVec2::new(1280, 440);
/// The cards show their guns from one big picture with a cell for each gun.
const RACK_LAYER: usize = 5;
const CELL: UVec2 = UVec2::new(320, 120);
const COLUMNS: u32 = 3;
const ROWS: u32 = 6;
pub const PART_KEYS: [(KeyCode, &str); 4] = [(KeyCode::KeyY, "Y"), (KeyCode::KeyU, "U"), (KeyCode::KeyI, "I"), (KeyCode::KeyO, "O")];

pub struct BenchPlugin;

impl Plugin for BenchPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Bench>().add_systems(Startup, setup).add_systems(Update, (keep_fits, show, hang));
    }
}

#[derive(Resource, Default)]
pub struct Bench {
    /// The gun the player looks at. Without one it is the gun in hand.
    pub look: Option<WeaponKind>,
    picture: Handle<Image>,
    rack: Handle<Image>,
}

fn all_guns() -> impl Iterator<Item = WeaponKind> {
    WeaponKind::PRIMARIES.into_iter().chain(WeaponKind::SECONDARIES)
}

impl Bench {
    pub fn gun(&self, primary: Option<WeaponKind>, secondary: WeaponKind) -> WeaponKind {
        self.look.or(primary).unwrap_or(secondary)
    }

    /// The small picture of a gun.
    pub fn gun_picture(&self, kind: WeaponKind, width: f32, tint: Color) -> impl Bundle + use<> {
        let i = all_guns().position(|k| k == kind).unwrap_or(0) as u32;
        let corner = (UVec2::new(i % COLUMNS, i / COLUMNS) * CELL).as_vec2();
        (
            Node { width: px(width), height: px(width * CELL.y as f32 / CELL.x as f32), flex_shrink: 0.0, ..default() },
            ImageNode { image: self.rack.clone(), color: tint, rect: Some(Rect::from_corners(corner, corner + CELL.as_vec2())), image_mode: NodeImageMode::Stretch, ..default() },
        )
    }
}

#[derive(Component)]
struct BenchGun;

#[derive(Component)]
struct BenchCamera;

#[derive(Component)]
struct RackCamera;

fn setup(mut commands: Commands, mut images: ResMut<Assets<Image>>, mut materials: ResMut<Assets<SoldierMaterial>>, mut bench: ResMut<Bench>) {
    bench.picture = images.add(Image::new_target_texture(PICTURE.x, PICTURE.y, TextureFormat::Rgba8UnormSrgb, None));
    commands.spawn((
        BenchCamera,
        Camera2d,
        Camera { order: -2, is_active: false, clear_color: Color::NONE.into(), ..default() },
        RenderTarget::Image(bench.picture.clone().into()),
        Projection::Orthographic(OrthographicProjection { scaling_mode: ScalingMode::FixedHorizontal { viewport_width: 60.0 }, ..OrthographicProjection::default_2d() }),
        Tonemapping::None,
        Msaa::Off,
        RenderLayers::layer(LAYER),
    ));
    commands.spawn((BenchGun, Mesh2d::default(), MeshMaterial2d(materials.add(SoldierMaterial::studio())), Transform::default(), RenderLayers::layer(LAYER)));

    bench.rack = images.add(Image::new_target_texture(CELL.x * COLUMNS, CELL.y * ROWS, TextureFormat::Rgba8UnormSrgb, None));
    commands.spawn((
        RackCamera,
        Camera2d,
        Camera { order: -3, is_active: false, clear_color: Color::NONE.into(), ..default() },
        RenderTarget::Image(bench.rack.clone().into()),
        Projection::Orthographic(OrthographicProjection { scaling_mode: ScalingMode::FixedHorizontal { viewport_width: (CELL.x * COLUMNS) as f32 }, ..OrthographicProjection::default_2d() }),
        Tonemapping::None,
        Msaa::Off,
        RenderLayers::layer(RACK_LAYER),
    ));
}

/// Hangs all guns in front of the rack camera the first time the loadout opens. The camera works only while it is open.
fn hang(
    mut commands: Commands,
    open: Res<ShopOpen>,
    mut art: ResMut<GunArt>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<SoldierMaterial>>,
    mut camera: Single<&mut Camera, With<RackCamera>>,
    mut hung: Local<bool>,
) {
    if camera.is_active != open.0 {
        camera.is_active = open.0;
    }
    if !open.0 || *hung {
        return;
    }
    *hung = true;
    let paint = materials.add(SoldierMaterial::studio());
    let cell = CELL.as_vec2();
    for (i, kind) in all_guns().enumerate() {
        let mesh = art.whole(&mut meshes, (kind, Mods::NONE, 0));
        let Some(b) = meshes.get(&mesh).and_then(|m| m.get_aabb()) else { continue };
        let (column, row) = (i as u32 % COLUMNS, i as u32 / COLUMNS);
        let middle = Vec2::new((column as f32 + 0.5 - COLUMNS as f32 / 2.0) * cell.x, (ROWS as f32 / 2.0 - row as f32 - 0.5) * cell.y);
        // Short guns stay shorter than long ones.
        let scale = (0.94 * cell.x / (2.0 * b.half_extents.x)).min(0.9 * cell.y / (2.0 * b.half_extents.y)).min(9.0);
        let at = middle - Vec2::new(b.center.x, b.center.y) * scale;
        commands.spawn((Mesh2d(mesh), MeshMaterial2d(paint.clone()), Transform::from_translation(at.extend(0.0)).with_scale(Vec3::new(scale, scale, 1.0)), RenderLayers::layer(RACK_LAYER)));
    }
}

/// The soldier in the game always gets the parts picked in the menu.
fn keep_fits(mut sim: ResMut<Sim>, me: Res<LocalPlayer>, profile: Res<Profile>) {
    let Some(s) = sim.0.soldier(me.0) else { return };
    let wrong: Vec<WeaponKind> = WeaponKind::EVERY.into_iter().filter(|&k| s.fits[k as usize] != profile.fits[k as usize]).collect();
    for kind in wrong {
        let _ = shop::fit(&mut sim.0, me.0, kind, profile.fits[kind as usize]);
    }
}

/// Draws the gun into the picture while the menu is open. A new gun or part swings in.
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
fn show(
    open: Res<ShopOpen>,
    bench: Res<Bench>,
    sim: Res<Sim>,
    me: Res<LocalPlayer>,
    profile: Res<Profile>,
    time: Res<Time>,
    mut art: ResMut<GunArt>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<SoldierMaterial>>,
    camera: Single<(&mut Camera, &mut Projection, &mut Transform), With<BenchCamera>>,
    gun: Single<(&mut Mesh2d, &MeshMaterial2d<SoldierMaterial>, &mut Transform), (With<BenchGun>, Without<BenchCamera>)>,
    mut shown: Local<Option<Gun>>,
    mut age: Local<f32>,
) {
    let (mut camera, mut projection, mut eye) = camera.into_inner();
    if camera.is_active != open.0 {
        camera.is_active = open.0;
    }
    let Some(s) = sim.0.soldier(me.0).filter(|_| open.0) else { return };
    let (primary, secondary) = picked(s);
    let kind = bench.gun(primary, secondary);
    let now = (kind, profile.fits[kind as usize], profile.look.finish[kind as usize]);
    let (mut mesh, material, mut at) = gun.into_inner();
    if *shown != Some(now) {
        (*shown, *age) = (Some(now), 0.0);
        mesh.0 = art.whole(&mut meshes, now);
        if let Some(mut m) = materials.get_mut(&material.0) {
            *m = SoldierMaterial::studio();
        }
        if let Some(b) = meshes.get(&mesh.0).and_then(|m| m.get_aabb())
            && let Projection::Orthographic(p) = &mut *projection
        {
            let wide = (b.half_extents.x * 2.24).max(b.half_extents.y * 2.5 * PICTURE.x as f32 / PICTURE.y as f32).max(30.0);
            p.scaling_mode = ScalingMode::FixedHorizontal { viewport_width: wide };
            eye.translation = Vec3::new(b.center.x, b.center.y, eye.translation.z);
        }
    }
    *age += time.delta_secs();
    let swing = (-*age * 7.0).exp();
    at.rotation = Quat::from_rotation_z(0.05 * swing * (*age * 16.0).cos() + 0.008 * (time.elapsed_secs() * 0.7).sin());
    at.translation.y = -3.0 * swing;
}

/// The gear in hand, or of the next life for a man who is down.
pub fn picked(s: &Soldier) -> (Option<WeaponKind>, WeaponKind) {
    if s.alive { (s.has_primary().then_some(s.weapon.kind), s.secondary.kind) } else { ((s.kit.primary != WeaponKind::Pistol).then_some(s.kit.primary), s.kit.secondary) }
}

/// The picture of a part, and what it does to the gun: better first, then worse.
fn effects(m: Mods) -> (Icon, &'static str, &'static str) {
    match m {
        Mods::SIGHT => (Icon::Aim, "AIMED SHOTS", "HIP SHOTS"),
        Mods::BARREL => (Icon::Arrow, "RANGE", "RUN SPEED"),
        Mods::SUPPRESSOR => (Icon::Speaker, "QUIET", "RANGE"),
        _ => (Icon::Hold, "LESS KICK", "RELOAD"),
    }
}

/// How the gun does, each from 0 to 1: the damage of one shot (all of it is a sure kill), the range, the rate of fire, and the
/// handling: running, aim, kick and reload together.
fn strengths(kind: WeaponKind, mods: Mods) -> [f32; 4] {
    let s = WeaponState { mods, ..WeaponState::new(kind) }.stats();
    let damage = s.blast.as_ref().map_or(s.damage * s.pellets as f32, |b| b.damage);
    let far = all_guns().map(|k| k.stats().range).filter(|r| r.is_finite()).fold(1.0, f32::max);
    let steady = 0.03 / (0.03 + s.spread + s.kick);
    let handling = (s.carry * steady * 2.0 / (1.0 + s.reload)).cbrt();
    [(damage / 130.0).sqrt(), (s.range / far).sqrt(), 60.0 / s.fire_interval / 1000.0, handling].map(|v| v.clamp(0.04, 1.0))
}

/// One part of a bar. It slides to its share, also when the screen is built again.
#[derive(Component)]
pub struct Bar {
    at: usize,
    to: f32,
}

pub fn slide_bars(time: Res<Time>, mut bars: Query<(&Bar, &mut Node)>, mut now: Local<[f32; 8]>) {
    for (bar, mut node) in &mut bars {
        let v = &mut now[bar.at];
        v.smooth_nudge(&bar.to, 16.0, time.delta_secs());
        let width = percent((*v * 1000.0).round() / 10.0);
        if node.width != width {
            node.width = width;
        }
    }
}

/// The gun on the bench. The bars show it against the gun in hand.
pub fn column(p: &mut ChildSpawnerCommands, bench: &Bench, kind: WeaponKind, held: Option<WeaponKind>, fits: &Fits, pad: bool) {
    let mods = fits[kind as usize];
    p.spawn((caps(kind.stats().name.to_uppercase(), 34.0, if held == Some(kind) { GOLD } else { INK }), TextLayout::no_wrap()));
    p.spawn((Node { width: percent(100), aspect_ratio: Some(PICTURE.x as f32 / PICTURE.y as f32), ..default() }, ImageNode::new(bench.picture.clone())));

    let new = strengths(kind, mods);
    let old = held.map_or(new, |h| strengths(h, fits[h as usize]));
    p.spawn(Node { flex_direction: FlexDirection::Column, row_gap: px(6), margin: UiRect::vertical(px(8)), ..default() }).with_children(|p| {
        for (i, name) in ["DAMAGE", "RANGE", "FIRE RATE", "HANDLING"].into_iter().enumerate() {
            let better = new[i] > old[i];
            p.spawn(Node { align_items: AlignItems::Center, column_gap: px(12), ..default() }).with_children(|p| {
                p.spawn((Node { width: px(96), flex_shrink: 0.0, ..default() }, children![caps(name, 13.0, DIM)]));
                p.spawn((Node { flex_grow: 1.0, height: px(9), ..default() }, BackgroundColor(FAINT))).with_children(|p| {
                    p.spawn((Bar { at: i, to: new[i].min(old[i]) }, Node { height: percent(100), ..default() }, BackgroundColor(INK)));
                    p.spawn((Bar { at: i + 4, to: (new[i] - old[i]).abs() }, Node { height: percent(100), ..default() }, BackgroundColor(if better { GOOD } else { BAD })));
                });
            });
        }
    });

    for (n, (m, (_, key))) in Mods::EVERY.into_iter().zip(PART_KEYS).enumerate().filter(|(_, (m, _))| kind.takes(*m)) {
        let on = mods.has(m);
        let (kind_of, good, bad) = effects(m);
        p.spawn((
            Stop(Place::Loadout, PART_STOPS + n as u32),
            ShopButton(Some(Press::Fit(kind, m))),
            Node { align_items: AlignItems::Center, column_gap: px(12), padding: UiRect::new(px(5), px(16), px(4), px(5)), ..default() },
            plate(if on { PANEL.mix(&GOLD, 0.2) } else { PANEL }),
        ))
        .with_children(|p| {
            p.spawn(badge(kind_of, 32.0, if on { GOLD } else { PANEL.mix(&INK, 0.12) }));
            p.spawn(Node { flex_grow: 1.0, flex_basis: px(0), min_width: px(0), flex_direction: FlexDirection::Column, row_gap: px(1), ..default() }).with_children(|p| {
                p.spawn((caps(m.name().to_uppercase(), 15.0, if on { GOLD } else { INK }), TextLayout::no_wrap()));
                p.spawn(Node { column_gap: px(14), ..default() }).with_children(|p| {
                    arrow(p, true, good);
                    arrow(p, false, bad);
                });
            });
            if !pad {
                p.spawn(keycap(key, 13.0, DIM));
            }
        });
    }
}

fn arrow(p: &mut ChildSpawnerCommands, up: bool, label: &str) {
    let color = if up { GOOD } else { BAD };
    p.spawn(Node { align_items: AlignItems::Center, column_gap: px(4), ..default() }).with_children(|p| {
        p.spawn(text(if up { "\u{25b2}" } else { "\u{25bc}" }, 11.0, color));
        p.spawn((caps(label, 11.0, color), TextLayout::no_wrap()));
    });
}
