//! The look of every screen and sign: colours, type, painted plates with one cut corner, and stencil icons drawn in code.

use std::f32::consts::{FRAC_PI_2, PI, TAU};

use bevy::{
    asset::{RenderAssetUsages, uuid::Uuid},
    ecs::system::SystemParam,
    image::ImageSampler,
    prelude::*,
    render::render_resource::{Extent3d, TextureDimension, TextureFormat},
    text::LetterSpacing,
};

use crate::pad::{Act, PadInUse};

pub const INK: Color = Color::srgb(0.93, 0.92, 0.88);
pub const DIM: Color = Color::srgba(0.93, 0.92, 0.88, 0.6);
pub const FAINT: Color = Color::srgba(0.93, 0.92, 0.88, 0.16);
pub const RUST: Color = Color::srgb(0.84, 0.38, 0.27);
pub const SLATE: Color = Color::srgb(0.5, 0.62, 0.84);
pub const GOLD: Color = Color::srgb(0.93, 0.74, 0.36);
pub const AMBER: Color = Color::srgb(0.98, 0.6, 0.18);
pub const GOOD: Color = Color::srgb(0.5, 0.78, 0.42);
pub const BAD: Color = Color::srgb(0.9, 0.36, 0.28);
pub const PANEL: Color = Color::srgba(0.025, 0.03, 0.04, 0.8);
pub const SHADE: Color = Color::srgb(0.015, 0.02, 0.025);

pub fn text(value: impl Into<String>, size: f32, color: Color) -> impl Bundle {
    (Text::new(value), crate::ui_font(size), TextColor(color))
}

pub fn caps(value: impl Into<String>, size: f32, color: Color) -> impl Bundle {
    (text(value, size, color), LetterSpacing::Px(size * 0.12))
}

/// Every screen is drawn for a window of this size and grows with a bigger one, so text has the same share of the
/// picture on each monitor.
const DRAWN_FOR: Vec2 = Vec2::new(1440.0, 810.0);
/// Smaller than this the small print cannot be read.
const LEAST_SCALE: f32 = 0.88;

fn fit(camera: Single<&Camera, With<IsDefaultUiCamera>>, mut scale: ResMut<UiScale>) {
    let Some(size) = camera.logical_target_size() else { return };
    let fits = (size / DRAWN_FOR).min_element().max(LEAST_SCALE);
    if (scale.0 - fits).abs() > 0.001 {
        scale.0 = fits;
    }
}

/// Finds places of the world on the screen, in the units that nodes are laid out in.
#[derive(SystemParam)]
pub struct OnScreen<'w, 's> {
    world: Single<'w, 's, (&'static Camera, &'static GlobalTransform), With<crate::camera::MainCamera>>,
    ui: Single<'w, 's, &'static Camera, With<IsDefaultUiCamera>>,
    scale: Res<'w, UiScale>,
}

impl OnScreen<'_, '_> {
    pub fn size(&self) -> Vec2 {
        self.ui.logical_target_size().unwrap_or(DRAWN_FOR) / self.scale.0
    }

    pub fn at(&self, place: Vec2) -> Option<Vec2> {
        let (camera, transform) = *self.world;
        let view = camera.logical_viewport_size()?;
        Some(camera.world_to_viewport(transform, place.extend(0.0)).ok()? / view * self.size())
    }

    /// A point in the pixels of the window, like the mouse.
    pub fn of_window(&self, pixels: Vec2) -> Vec2 {
        pixels / self.scale.0
    }
}

/// Cubic ease out.
pub fn ease(t: f32) -> f32 {
    1.0 - (1.0 - t.clamp(0.0, 1.0)).powi(3)
}

const ICONS: u128 = 0x9d41_7c02_5a6e_4f10_8b33_0000_0000_0000;
const PLATE: Handle<Image> = bevy::asset::uuid_handle!("9d417c02-5a6e-4f10-8b33-0000000000ff");
/// Pixels of an icon picture. It carries its own smaller copies, so small icons stay clean.
const SIDE: u32 = 128;
const PLATE_SIDE: u32 = 48;
const CUT: f32 = 15.0;

pub fn icon(icon: Icon, size: f32, color: Color) -> impl Bundle {
    (Node { width: px(size), height: px(size), flex_shrink: 0.0, ..default() }, ImageNode { image: icon.image(), color, image_mode: NodeImageMode::Stretch, ..default() })
}

/// The painted plate, in place of a BackgroundColor.
pub fn plate(color: Color) -> impl Bundle {
    ImageNode {
        image: PLATE,
        color,
        image_mode: NodeImageMode::Sliced(TextureSlicer { border: BorderRect::all(20.0), max_corner_scale: 1.0, ..default() }),
        visual_box: VisualBox::BorderBox,
        ..default()
    }
}

pub fn badge(kind: Icon, size: f32, color: Color) -> impl Bundle {
    (
        Node { width: px(size), height: px(size), flex_shrink: 0.0, align_items: AlignItems::Center, justify_content: JustifyContent::Center, ..default() },
        plate(color),
        children![icon(kind, size * 0.72, INK)],
    )
}

pub fn keycap(label: impl Into<String>, size: f32, color: Color) -> impl Bundle {
    (
        Node {
            min_width: px(size * 1.75),
            flex_shrink: 0.0,
            justify_content: JustifyContent::Center,
            align_items: AlignItems::Center,
            padding: UiRect::axes(px(size * 0.45), px(size * 0.18)),
            border: UiRect::new(px(1.5), px(1.5), px(1.5), px(3.5)),
            border_radius: BorderRadius::all(px(size * 0.28)),
            ..default()
        },
        BorderColor::all(color.with_alpha(color.alpha() * 0.7)),
        BackgroundColor(SHADE.with_alpha(0.55 * color.alpha())),
        children![text(label, size, color)],
    )
}

/// The key cap of an action. It follows the hands of the player from the keyboard to a gamepad and back.
#[derive(Component)]
pub struct KeyOf(Act);

pub fn key(act: Act, size: f32, color: Color) -> impl Bundle {
    (KeyOf(act), keycap(act.label(false), size, color))
}

fn relabel(pad: Res<PadInUse>, keys: Query<(Ref<KeyOf>, &Children)>, mut words: Query<&mut Text>) {
    for (key, parts) in keys.iter().filter(|k| pad.is_changed() || k.0.is_added()) {
        if let Ok(mut label) = words.get_mut(parts[0]) {
            label.set_if_neq(Text::new(key.0.label(pad.0)));
        }
    }
}

macro_rules! icons {
    ($($name:ident),* $(,)?) => {
        #[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
        pub enum Icon { $($name),* }
        impl Icon {
            pub const ALL: [Icon; [$(Icon::$name),*].len()] = [$(Icon::$name),*];
        }
    };
}

icons!(
    Rifle, Pistol, Bullet, Frag, Flash, Smoke, Law, Mine, Satchel, Medic, Down, Skull, Flag, Shield, Sword, Attack, Hold, Follow, Help, Enemy, Danger, Thanks,
    Yes, No, Nice, Sorry, Water, Strike, Move, Jump, Run, Crouch, Prone, Aim, Reload, Star, Medal, Map, Chat, Gear, Speaker, Music, Eye,
    Trophy, People, Clock, Check, Lock, Arrow, Exit, Keyboard, Pad, Shirt, Hat, Knife, Ladder, Spree, Spade,
);

impl Icon {
    pub fn image(self) -> Handle<Image> {
        Handle::Uuid(Uuid::from_u128(ICONS + self as u128 + 1), std::marker::PhantomData)
    }
}

pub struct UiKitPlugin;

impl Plugin for UiKitPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(PreUpdate, fit).add_systems(PostUpdate, relabel.before(bevy::ui::UiSystems::Prepare));
        let mut images = app.world_mut().resource_mut::<Assets<Image>>();
        for icon in Icon::ALL {
            images.insert(icon.image().id(), picture(SIDE, |p| cover(&art(icon), p * (32.0 / SIDE as f32), 32.0 / SIDE as f32))).expect("fixed icon id");
        }
        let side = PLATE_SIDE as f32;
        let plate = [vec2(0.0, 0.0), vec2(side, 0.0), vec2(side, side - CUT), vec2(side - CUT, side), vec2(0.0, side)];
        images.insert(PLATE.id(), picture(PLATE_SIDE, |p| (0.5 - polygon(p, &plate)).clamp(0.0, 1.0))).expect("fixed plate id");
    }
}

/// A white picture with this alpha, with all its halved copies.
fn picture(side: u32, alpha: impl Fn(Vec2) -> f32) -> Image {
    let mut level: Vec<f32> = (0..side * side).map(|i| alpha(vec2((i % side) as f32 + 0.5, (i / side) as f32 + 0.5))).collect();
    let mut data = Vec::new();
    let (mut size, mut levels) = (side as usize, 0);
    loop {
        data.extend(level.iter().flat_map(|a| [255, 255, 255, (a * 255.0).round() as u8]));
        levels += 1;
        if size % 2 == 1 || size <= 8 {
            break;
        }
        let half = size / 2;
        level = (0..half * half)
            .map(|i| {
                let (x, y) = (i % half * 2, i / half * 2);
                (level[y * size + x] + level[y * size + x + 1] + level[(y + 1) * size + x] + level[(y + 1) * size + x + 1]) * 0.25
            })
            .collect();
        size = half;
    }
    let extent = Extent3d { width: side, height: side, depth_or_array_layers: 1 };
    let mut image = Image::new_uninit(extent, TextureDimension::D2, TextureFormat::Rgba8UnormSrgb, RenderAssetUsages::RENDER_WORLD);
    image.texture_descriptor.mip_level_count = levels;
    image.data = Some(data);
    image.sampler = ImageSampler::linear();
    image
}

/// One stroke of a stencil. Icons are 32 units wide with y down.
enum Mark {
    Fill(Vec<Vec2>),
    Line(Vec<Vec2>, f32),
    Disc(Vec2, f32),
    Ring(Vec2, f32, f32),
    /// The same marks taken out of what is drawn so far.
    Cut(Box<Mark>),
}

use Mark::{Disc, Fill, Line, Ring};

fn cut(mark: Mark) -> Mark {
    Mark::Cut(Box::new(mark))
}

fn pts<const N: usize>(p: [(f32, f32); N]) -> Vec<Vec2> {
    p.into_iter().map(|(x, y)| vec2(x, y)).collect()
}

fn fill<const N: usize>(p: [(f32, f32); N]) -> Mark {
    Fill(pts(p))
}

fn line<const N: usize>(w: f32, p: [(f32, f32); N]) -> Mark {
    Line(pts(p), w)
}

fn disc(x: f32, y: f32, r: f32) -> Mark {
    Disc(vec2(x, y), r)
}

fn ring(x: f32, y: f32, r: f32, w: f32) -> Mark {
    Ring(vec2(x, y), r, w)
}

fn block(x0: f32, y0: f32, x1: f32, y1: f32) -> Mark {
    fill([(x0, y0), (x1, y0), (x1, y1), (x0, y1)])
}

/// An arc from angle a to b, clockwise on screen, 0 to the right.
fn arc(c: (f32, f32), r: f32, a: f32, b: f32, w: f32) -> Mark {
    Line((0..=16).map(|i| vec2(c.0, c.1) + Vec2::from_angle(a + (b - a) * i as f32 / 16.0) * r).collect(), w)
}

fn star(c: (f32, f32), points: usize, outer: f32, inner: f32) -> Mark {
    Fill((0..points * 2).map(|i| vec2(c.0, c.1) + Vec2::from_angle(PI * i as f32 / points as f32 - FRAC_PI_2) * if i % 2 == 0 { outer } else { inner }).collect())
}

fn segment(p: Vec2, a: Vec2, b: Vec2) -> f32 {
    let ab = b - a;
    (p - a - ab * ((p - a).dot(ab) / ab.length_squared().max(1e-6)).clamp(0.0, 1.0)).length()
}

/// Distance to the edge, negative inside.
fn polygon(p: Vec2, points: &[Vec2]) -> f32 {
    let (mut d, mut inside) = (f32::MAX, false);
    for (i, &a) in points.iter().enumerate() {
        let b = points[(i + 1) % points.len()];
        d = d.min(segment(p, a, b));
        if (a.y > p.y) != (b.y > p.y) && p.x < (b.x - a.x) * (p.y - a.y) / (b.y - a.y) + a.x {
            inside = !inside;
        }
    }
    if inside { -d } else { d }
}

fn distance(mark: &Mark, p: Vec2) -> f32 {
    match mark {
        Fill(points) => polygon(p, points),
        Line(points, w) => points.windows(2).map(|s| segment(p, s[0], s[1])).fold(f32::MAX, f32::min) - w * 0.5,
        Disc(c, r) => p.distance(*c) - r,
        Ring(c, r, w) => (p.distance(*c) - r).abs() - w * 0.5,
        Mark::Cut(inner) => distance(inner, p),
    }
}

fn cover(marks: &[Mark], p: Vec2, pixel: f32) -> f32 {
    marks.iter().fold(0.0, |a: f32, mark| {
        let on = (0.5 - distance(mark, p) / pixel).clamp(0.0, 1.0);
        if matches!(mark, Mark::Cut(_)) { a.min(1.0 - on) } else { a.max(on) }
    })
}

/// A small man from joints: head, then lines for the body, both arms and both legs.
fn man<const A: usize, const L: usize>(head: (f32, f32), body: [(f32, f32); 2], arms: [(f32, f32); A], legs: [(f32, f32); L]) -> Vec<Mark> {
    vec![disc(head.0, head.1, 3.3), line(5.0, body), line(2.8, arms), line(3.2, legs)]
}

fn art(icon: Icon) -> Vec<Mark> {
    use Icon::*;
    match icon {
        Rifle => vec![
            fill([(1.5, 13.0), (9.0, 13.0), (10.0, 11.5), (21.0, 11.5), (21.0, 13.0), (30.5, 13.0), (30.5, 15.0), (21.0, 15.0), (20.0, 17.0), (9.5, 17.0), (2.5, 20.5), (1.5, 20.5)]),
            fill([(14.0, 16.5), (18.0, 16.5), (20.5, 24.0), (16.5, 24.5)]),
            fill([(10.0, 16.5), (13.0, 16.5), (11.5, 22.0), (8.5, 22.0)]),
            fill([(26.5, 10.0), (28.0, 10.0), (28.0, 13.5), (26.5, 13.5)]),
            fill([(12.0, 9.5), (17.0, 9.5), (17.0, 12.0), (12.0, 12.0)]),
        ],
        Pistol => vec![
            fill([(4.0, 9.0), (28.0, 9.0), (28.0, 14.5), (15.5, 14.5), (14.0, 17.5), (12.0, 17.5), (10.5, 25.5), (4.0, 25.5), (6.5, 15.0), (4.0, 13.0)]),
            line(1.6, [(14.5, 15.0), (18.5, 15.0), (18.0, 19.0), (12.5, 19.0)]),
            cut(line(1.0, [(20.0, 9.0), (20.0, 12.0)])),
        ],
        Bullet => vec![
            fill([(12.0, 14.0), (20.0, 14.0), (20.0, 28.0), (12.0, 28.0)]),
            fill([(12.0, 12.5), (12.6, 8.0), (14.2, 4.5), (16.0, 3.0), (17.8, 4.5), (19.4, 8.0), (20.0, 12.5)]),
            cut(line(1.2, [(11.0, 25.0), (21.0, 25.0)])),
        ],
        Frag => vec![
            disc(15.5, 19.5, 8.5),
            block(12.5, 7.0, 18.5, 12.5),
            line(2.4, [(17.0, 7.5), (22.5, 8.5), (25.5, 15.0)]),
            ring(9.5, 7.5, 2.8, 1.6),
            cut(line(1.2, [(6.0, 17.0), (25.0, 17.0)])),
            cut(line(1.2, [(6.0, 22.0), (25.0, 22.0)])),
            cut(line(1.2, [(15.5, 14.0), (15.5, 29.0)])),
        ],
        Flash => vec![disc(16.0, 16.0, 4.5), star((16.0, 16.0), 8, 14.0, 4.5)],
        Smoke => vec![disc(11.0, 19.0, 6.0), disc(20.5, 18.0, 7.0), disc(15.0, 12.5, 6.0), disc(23.0, 12.0, 3.6), block(8.0, 20.0, 23.0, 25.0), disc(25.0, 21.5, 3.5)],
        Law => vec![
            line(5.0, [(4.0, 22.0), (24.0, 11.0)]),
            fill([(21.0, 9.0), (26.0, 7.0), (28.5, 11.5), (24.0, 14.5)]),
            line(2.4, [(13.0, 18.0), (15.5, 24.5)]),
            line(2.0, [(17.0, 14.0), (15.5, 9.5), (18.0, 8.5)]),
        ],
        Mine => vec![
            fill([(5.0, 22.0), (8.0, 17.0), (24.0, 17.0), (27.0, 22.0), (27.0, 25.0), (5.0, 25.0)]),
            block(13.0, 13.0, 19.0, 18.0),
            line(1.8, [(16.0, 13.0), (16.0, 6.5)]),
            line(1.8, [(16.0, 12.0), (11.5, 7.5)]),
            line(1.8, [(16.0, 12.0), (20.5, 7.5)]),
        ],
        Spade => vec![
            block(11.0, 3.0, 21.0, 5.6),
            line(2.8, [(16.0, 4.0), (16.0, 18.0)]),
            fill([(10.0, 16.0), (22.0, 16.0), (22.0, 23.0), (16.0, 29.5), (10.0, 23.0)]),
        ],
        Satchel => vec![
            block(5.0, 13.0, 27.0, 26.0),
            line(2.4, [(10.0, 13.0), (11.0, 7.0), (21.0, 7.0), (22.0, 13.0)]),
            cut(line(1.4, [(12.0, 13.0), (12.0, 26.0)])),
            cut(line(1.4, [(20.0, 13.0), (20.0, 26.0)])),
            cut(line(1.4, [(5.0, 17.5), (27.0, 17.5)])),
        ],
        Medic => vec![block(12.0, 4.5, 20.0, 27.5), block(4.5, 12.0, 27.5, 20.0)],
        Down => vec![disc(6.5, 19.5, 3.4), line(5.0, [(12.0, 22.0), (19.0, 22.5)]), line(3.2, [(19.0, 22.5), (24.0, 18.5), (28.0, 23.5)]), line(2.6, [(12.0, 21.0), (15.0, 15.5), (19.0, 17.5)]), block(2.0, 25.8, 30.0, 27.4)],
        Skull => vec![
            disc(16.0, 13.5, 10.0),
            block(10.5, 19.0, 21.5, 27.5),
            cut(disc(12.0, 14.0, 2.9)),
            cut(disc(20.0, 14.0, 2.9)),
            cut(fill([(16.0, 17.0), (18.0, 20.5), (14.0, 20.5)])),
            cut(line(1.2, [(14.2, 23.0), (14.2, 28.0)])),
            cut(line(1.2, [(17.8, 23.0), (17.8, 28.0)])),
        ],
        Flag => vec![block(6.0, 3.0, 8.8, 29.5), fill([(8.8, 4.5), (27.5, 4.5), (23.0, 11.5), (27.5, 18.5), (8.8, 18.5)])],
        Shield => vec![
            fill([(16.0, 2.5), (27.0, 6.5), (27.0, 15.0), (24.5, 21.5), (16.0, 29.5), (7.5, 21.5), (5.0, 15.0), (5.0, 6.5)]),
            cut(fill([(16.0, 6.0), (16.0, 25.0), (10.0, 19.5), (8.2, 15.0), (8.2, 8.8)])),
        ],
        Sword => vec![fill([(25.5, 2.5), (29.0, 3.0), (29.5, 6.5), (13.5, 22.5), (9.5, 18.5)]), line(2.8, [(6.5, 16.0), (16.0, 25.5)]), line(3.2, [(10.0, 22.0), (4.5, 27.5)])],
        Attack => vec![fill([(3.0, 6.0), (10.0, 6.0), (18.0, 16.0), (10.0, 26.0), (3.0, 26.0), (11.0, 16.0)]), fill([(14.0, 6.0), (21.0, 6.0), (29.5, 16.0), (21.0, 26.0), (14.0, 26.0), (22.0, 16.0)])],
        Hold => vec![block(5.0, 5.0, 27.0, 9.0), fill([(9.0, 12.0), (23.0, 12.0), (23.0, 17.0), (27.5, 17.0), (16.0, 28.5), (4.5, 17.0), (9.0, 17.0)])],
        Follow => {
            let mut m = man((21.0, 6.5), [(20.0, 13.0), (18.5, 18.0)], [(20.5, 12.5), (26.0, 16.0)], [(25.0, 28.0), (18.5, 19.0), (14.5, 28.0)]);
            m.extend([line(2.8, [(3.0, 10.0), (8.0, 15.5), (3.0, 21.0)]), line(2.8, [(8.5, 10.0), (13.5, 15.5), (8.5, 21.0)])]);
            m
        }
        Help => vec![block(13.2, 4.0, 18.8, 20.0), block(13.2, 23.0, 18.8, 28.5)],
        Enemy => vec![disc(16.0, 10.0, 5.5), fill([(6.0, 27.5), (7.0, 20.0), (11.0, 17.0), (21.0, 17.0), (25.0, 20.0), (26.0, 27.5)]), fill([(9.0, 9.5), (10.5, 4.5), (16.0, 2.5), (21.5, 4.5), (23.0, 9.5)])],
        Danger => vec![fill([(16.0, 3.0), (30.0, 28.0), (2.0, 28.0)]), cut(line(3.0, [(16.0, 11.5), (16.0, 19.0)])), cut(disc(16.0, 23.6, 1.8))],
        Thanks => vec![fill([(16.0, 28.0), (4.0, 15.5), (3.0, 10.0), (6.0, 5.5), (11.0, 5.0), (16.0, 9.5), (21.0, 5.0), (26.0, 5.5), (29.0, 10.0), (28.0, 15.5)])],
        Yes => vec![
            fill([(11.0, 14.5), (15.5, 4.0), (18.5, 4.0), (19.5, 7.0), (18.0, 12.5), (27.0, 12.5), (28.0, 15.0), (25.5, 26.0), (23.5, 27.5), (11.0, 27.5)]),
            block(4.0, 14.5, 9.0, 27.5),
        ],
        No => vec![line(5.4, [(7.0, 7.0), (25.0, 25.0)]), line(5.4, [(25.0, 7.0), (7.0, 25.0)])],
        Nice => vec![star((16.0, 17.0), 5, 14.5, 6.2)],
        Sorry => vec![ring(16.0, 16.0, 11.5, 3.0), disc(11.8, 13.0, 1.9), disc(20.2, 13.0, 1.9), arc((16.0, 25.0), 5.6, PI + 0.5, TAU - 0.5, 2.4)],
        Water => vec![
            arc((7.0, 7.0), 5.0, 0.15, PI - 0.3, 2.8),
            arc((16.0, 13.0), 5.6, PI + 0.6, TAU - 0.6, 2.8),
            arc((25.0, 7.0), 5.0, 0.3, PI - 0.15, 2.8),
            arc((7.0, 16.0), 5.0, 0.15, PI - 0.3, 2.8),
            arc((16.0, 22.0), 5.6, PI + 0.6, TAU - 0.6, 2.8),
            arc((25.0, 16.0), 5.0, 0.3, PI - 0.15, 2.8),
            line(2.8, [(3.0, 28.0), (29.0, 28.0)]),
        ],
        Strike => vec![
            fill([(16.0, 22.0), (11.5, 14.5), (11.5, 6.0), (20.5, 6.0), (20.5, 14.5)]),
            block(9.5, 2.0, 22.5, 4.8),
            line(2.6, [(3.5, 21.0), (8.0, 28.0), (24.0, 28.0), (28.5, 21.0)]),
        ],
        Move => vec![fill([(2.0, 16.0), (10.0, 8.0), (10.0, 13.5), (22.0, 13.5), (22.0, 8.0), (30.0, 16.0), (22.0, 24.0), (22.0, 18.5), (10.0, 18.5), (10.0, 24.0)])],
        Jump => {
            let mut m = man((17.0, 6.0), [(16.5, 12.0), (15.5, 17.0)], [(9.0, 7.5), (13.0, 12.0), (19.0, 11.5), (24.5, 7.0)], [(23.0, 21.5), (21.0, 16.5), (15.5, 18.0), (11.0, 23.0)]);
            m.push(line(2.2, [(7.0, 28.5), (25.0, 28.5)]));
            m
        }
        Run => man((20.5, 5.5), [(18.5, 11.5), (15.5, 17.0)], [(11.0, 15.5), (13.0, 11.0), (19.0, 11.0), (22.5, 15.5), (27.0, 14.0)], [(6.0, 24.5), (12.0, 23.5), (15.5, 17.5), (21.0, 20.5), (20.0, 28.5)]),
        Crouch => man((17.5, 9.5), [(15.5, 15.5), (12.0, 21.0)], [(16.0, 15.0), (21.5, 18.0), (27.0, 16.0)], [(9.0, 28.0), (12.0, 21.5), (20.5, 21.5), (20.5, 28.0)]),
        Prone => vec![disc(23.0, 15.5, 3.3), line(4.8, [(18.0, 20.0), (9.0, 22.5)]), line(3.0, [(9.0, 23.0), (2.5, 24.0)]), line(2.6, [(19.0, 21.0), (24.0, 23.0), (30.0, 20.5)]), block(2.0, 26.5, 30.0, 28.2)],
        Aim => vec![ring(16.0, 16.0, 9.0, 2.6), line(2.6, [(16.0, 2.0), (16.0, 10.0)]), line(2.6, [(16.0, 22.0), (16.0, 30.0)]), line(2.6, [(2.0, 16.0), (10.0, 16.0)]), line(2.6, [(22.0, 16.0), (30.0, 16.0)]), disc(16.0, 16.0, 1.8)],
        Reload => vec![arc((16.0, 16.0), 10.0, -0.5, TAU - 1.5, 3.4), fill([(21.0, 1.5), (22.0, 12.5), (12.5, 7.5)])],
        Star => vec![star((16.0, 17.0), 5, 14.5, 6.2)],
        Medal => vec![fill([(8.0, 2.5), (14.0, 2.5), (17.5, 11.0), (12.5, 13.0)]), fill([(24.0, 2.5), (18.0, 2.5), (14.5, 11.0), (19.5, 13.0)]), disc(16.0, 20.5, 8.8), cut(star((16.0, 21.0), 5, 5.8, 2.5))],
        Map => vec![
            fill([(3.0, 7.0), (11.0, 4.0), (11.0, 25.0), (3.0, 28.0)]),
            fill([(12.4, 4.0), (19.6, 7.0), (19.6, 28.0), (12.4, 25.0)]),
            fill([(21.0, 7.0), (29.0, 4.0), (29.0, 25.0), (21.0, 28.0)]),
        ],
        Chat => vec![fill([(3.0, 5.0), (29.0, 5.0), (29.0, 22.0), (15.0, 22.0), (8.5, 28.5), (8.5, 22.0), (3.0, 22.0)]), cut(disc(10.0, 13.5, 1.9)), cut(disc(16.0, 13.5, 1.9)), cut(disc(22.0, 13.5, 1.9))],
        Gear => vec![star((16.0, 16.0), 8, 14.5, 9.5), disc(16.0, 16.0, 10.5), cut(disc(16.0, 16.0, 4.6))],
        Speaker => vec![fill([(3.0, 11.5), (9.0, 11.5), (17.0, 4.5), (17.0, 27.5), (9.0, 20.5), (3.0, 20.5)]), arc((17.0, 16.0), 5.0, -0.8, 0.8, 2.4), arc((17.0, 16.0), 10.5, -0.8, 0.8, 2.4)],
        Music => vec![disc(9.5, 24.0, 4.4), disc(23.5, 21.0, 4.4), line(2.4, [(12.8, 24.0), (12.8, 7.0), (26.8, 4.0), (26.8, 21.0)]), fill([(12.0, 6.0), (28.0, 2.6), (28.0, 8.0), (12.0, 11.4)])],
        Eye => vec![
            fill([(1.5, 16.0), (7.0, 10.0), (16.0, 7.0), (25.0, 10.0), (30.5, 16.0), (25.0, 22.0), (16.0, 25.0), (7.0, 22.0)]),
            cut(disc(16.0, 16.0, 6.2)),
            disc(16.0, 16.0, 3.4),
        ],
        Trophy => vec![
            fill([(9.0, 3.5), (23.0, 3.5), (22.5, 13.0), (19.5, 17.5), (17.8, 18.5), (17.8, 23.5), (14.2, 23.5), (14.2, 18.5), (12.5, 17.5), (9.5, 13.0)]),
            block(9.0, 24.0, 23.0, 28.0),
            arc((8.5, 9.0), 4.0, FRAC_PI_2, PI + FRAC_PI_2, 2.2),
            arc((23.5, 9.0), 4.0, -FRAC_PI_2, FRAC_PI_2, 2.2),
        ],
        People => vec![
            disc(16.0, 10.0, 4.5),
            fill([(8.0, 27.0), (9.0, 19.5), (12.5, 16.5), (19.5, 16.5), (23.0, 19.5), (24.0, 27.0)]),
            disc(6.5, 12.5, 3.2),
            disc(25.5, 12.5, 3.2),
            fill([(1.5, 25.0), (2.0, 19.5), (4.5, 17.2), (8.0, 17.2), (6.6, 25.0)]),
            fill([(30.5, 25.0), (30.0, 19.5), (27.5, 17.2), (24.0, 17.2), (25.4, 25.0)]),
        ],
        Clock => vec![ring(16.0, 16.0, 11.8, 3.0), line(2.8, [(16.0, 9.0), (16.0, 16.5), (21.0, 19.5)])],
        Check => vec![line(5.0, [(5.0, 17.0), (12.5, 24.5), (27.0, 8.0)])],
        Lock => vec![block(6.0, 14.0, 26.0, 28.0), line(3.2, [(10.5, 14.0), (10.5, 9.0), (13.0, 5.5), (19.0, 5.5), (21.5, 9.0), (21.5, 14.0)]), cut(disc(16.0, 19.5, 2.2)), cut(line(1.8, [(16.0, 20.0), (16.0, 24.5)]))],
        Arrow => vec![fill([(3.0, 12.5), (17.0, 12.5), (17.0, 5.0), (29.5, 16.0), (17.0, 27.0), (17.0, 19.5), (3.0, 19.5)])],
        Exit => vec![line(3.0, [(16.0, 4.5), (5.0, 4.5), (5.0, 27.5), (16.0, 27.5)]), fill([(11.0, 13.5), (20.0, 13.5), (20.0, 7.5), (30.0, 16.0), (20.0, 24.5), (20.0, 18.5), (11.0, 18.5)])],
        Keyboard => {
            let mut m = vec![block(2.0, 8.0, 30.0, 25.0)];
            for row in 0..2 {
                m.extend((0..5).map(|k| cut(block(4.8 + k as f32 * 4.8, 11.0 + row as f32 * 4.4, 7.8 + k as f32 * 4.8, 13.6 + row as f32 * 4.4))));
            }
            m.push(cut(block(9.5, 19.8, 22.5, 22.2)));
            m
        }
        Pad => vec![
            fill([(8.0, 8.0), (24.0, 8.0), (28.0, 11.5), (30.5, 23.0), (28.5, 26.0), (25.5, 25.5), (21.0, 20.0), (11.0, 20.0), (6.5, 25.5), (3.5, 26.0), (1.5, 23.0), (4.0, 11.5)]),
            cut(line(1.8, [(7.5, 14.0), (13.0, 14.0)])),
            cut(line(1.8, [(10.25, 11.2), (10.25, 16.8)])),
            cut(disc(20.0, 15.6, 1.5)),
            cut(disc(23.8, 12.4, 1.5)),
        ],
        Shirt => vec![fill([(11.5, 4.0), (13.5, 6.5), (18.5, 6.5), (20.5, 4.0), (30.0, 9.0), (27.0, 15.5), (23.5, 14.0), (23.5, 28.0), (8.5, 28.0), (8.5, 14.0), (5.0, 15.5), (2.0, 9.0)])],
        Hat => vec![
            Fill((0..=16).map(|i| vec2(16.0, 19.0) + Vec2::from_angle(PI + PI * i as f32 / 16.0) * vec2(11.5, 12.5)).collect()),
            block(2.5, 19.0, 29.5, 22.6),
            line(2.0, [(8.5, 22.0), (12.0, 28.0), (20.0, 28.0), (23.5, 22.0)]),
        ],
        Knife => vec![fill([(29.5, 3.0), (28.0, 11.0), (16.0, 20.5), (12.0, 16.5)]), line(3.0, [(9.5, 15.5), (17.0, 23.0)]), line(4.4, [(11.0, 21.5), (5.0, 27.0)])],
        Ladder => {
            let mut m = vec![line(3.0, [(9.0, 2.5), (9.0, 29.5)]), line(3.0, [(23.0, 2.5), (23.0, 29.5)])];
            m.extend([7.0, 13.0, 19.0, 25.0].map(|y| line(2.6, [(9.0, y), (23.0, y)])));
            m
        }
        Spree => vec![fill([(18.5, 2.0), (24.5, 10.5), (26.0, 18.5), (22.5, 26.0), (16.0, 29.5), (9.5, 26.0), (6.0, 19.0), (8.0, 12.5), (11.5, 16.0), (14.5, 10.5)]), cut(fill([(16.5, 16.5), (20.5, 22.0), (18.5, 26.5), (13.8, 26.5), (12.0, 22.5)]))],
    }
}
