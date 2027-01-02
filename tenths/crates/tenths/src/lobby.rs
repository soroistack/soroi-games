//! Where players join and pick a game: a poster for each game, its rule in big letters, and the code for the phones.

use bevy::asset::RenderAssetUsages;
use bevy::image::ImageSampler;
use bevy::prelude::*;
use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};

use crate::conditions::{way_in, words};
use crate::controls::Behind;
use crate::game::Screen;
use crate::hud::{DIM, Fonts, INK, SLOWER, dot, night};
use crate::library::Library;
use crate::modes::{Mode, ROUNDS};
use crate::parts::{Holds, MARK, button, cap, foot};
use crate::party::{PLAYERS, Party};
use crate::party_ui::{clear, gap, row};
use crate::phones::CAN_JOIN;
use crate::qr;
use crate::ring::Stop;
use crate::style::{Comes, ROUND, TITLE, page};

pub struct LobbyPlugin;

impl Plugin for LobbyPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(OnExit(Screen::Lobby), clear::<Lobby>)
            .add_systems(Update, (lobby, grow).chain().run_if(in_state(Screen::Lobby)));
    }
}

#[derive(Component)]
struct Lobby;

/// Seconds since this game was picked.
#[derive(Component)]
#[require(UiTransform)]
struct Grow(f32);

fn grow(time: Res<Time>, mut all: Query<(&mut Grow, &mut UiTransform)>) {
    for (mut age, mut transform) in &mut all {
        age.0 += time.delta_secs();
        let left = 1.0 - (age.0 / 0.18).min(1.0);
        transform.scale = Vec2::splat(1.0 - 0.2 * left.powi(3));
    }
}

#[derive(Default)]
struct Pictures {
    address: String,
    code: Handle<Image>,
    /// The games in the order of `Mode::ALL`, then the mix.
    posters: Vec<Handle<Image>>,
}

fn lobby(
    mut commands: Commands,
    old: Query<Entity, With<Lobby>>,
    fonts: Res<Fonts>,
    library: Res<Library>,
    party: Res<Party>,
    pads: Query<&Gamepad>,
    mut images: ResMut<Assets<Image>>,
    mut pictures: Local<Pictures>,
    mut was: Local<(String, usize)>,
) {
    let track = library.current().map_or("Laying today's track".into(), |e| crate::weather::name(&e.track));
    let sky = words(&library);
    let names = party.players.iter().map(|p| p.as_ref().map(|p| (&p.name, p.points, p.here())));
    let holds = Holds::of(&pads);
    let picked = if party.mix { Mode::ALL.len() } else { Mode::ALL.iter().position(|m| *m == party.mode).unwrap_or(0) };
    let now = format!("{track} {sky} {} {picked} {} {} {:?} {holds:?}", party.address(), party.close, party.played, names.collect::<Vec<_>>());
    if was.0 == now && !old.is_empty() {
        return;
    }
    let age = if was.1 == picked && !old.is_empty() { 1.0 } else { 0.0 };
    *was = (now, picked);
    if pictures.address != party.address() {
        pictures.address = party.address().into();
        pictures.code = images.add(code_image(party.address()));
    }
    if pictures.posters.is_empty() {
        pictures.posters = Mode::ALL.into_iter().map(Some).chain([None]).map(|m| images.add(poster(m))).collect();
    }
    for e in &old {
        commands.entity(e).despawn();
    }
    let here = party.players.iter().flatten().filter(|p| p.here()).count();
    let column = Node { flex_direction: FlexDirection::Column, ..default() };
    let full = Node { position_type: PositionType::Absolute, width: percent(100), height: percent(100), ..default() };
    let dark_left = LinearGradient::to_right(vec![ColorStop::percent(night(0.78), 0), ColorStop::percent(night(0.0), 44)]);
    let dark_bottom = LinearGradient::to_top(vec![
        ColorStop::percent(night(0.92), 0),
        ColorStop::percent(night(0.86), 44),
        ColorStop::percent(night(0.0), 66),
    ]);
    commands.spawn((Lobby, Behind, full.clone(), BackgroundGradient::from(dark_left)));
    commands
        .spawn((
            Lobby,
            Behind,
            Node {
                flex_direction: FlexDirection::Column,
                justify_content: JustifyContent::SpaceBetween,
                padding: page(),
                ..full
            },
            BackgroundGradient::from(dark_bottom),
        ))
        .with_children(|p| {
            p.spawn((Comes::with_page(0.0, -60.0), Node { justify_content: JustifyContent::SpaceBetween, align_items: AlignItems::Start, ..default() })).with_children(|p| {
                p.spawn(column.clone()).with_children(|p| {
                    p.spawn(fonts.strong("Race together", TITLE, INK));
                    if party.played > 0 {
                        p.spawn(fonts.strong(format!("Round {} of {ROUNDS}", (party.played + 1).min(ROUNDS)), 30.0, INK));
                    }
                    p.spawn(gap(14.0));
                    players(p, &fonts, &party);
                });
                if CAN_JOIN {
                    join(p, &fonts, &party, pictures.code.clone());
                }
            });
            p.spawn((Comes::with_page(0.0, 90.0), column)).with_children(|p| {
                p.spawn(Node { align_items: AlignItems::End, column_gap: px(14), ..default() }).with_children(|p| {
                    for (i, picture) in pictures.posters.iter().enumerate() {
                        let mode = Mode::ALL.get(i);
                        let few = mode.is_some_and(|m| m.needs() > here);
                        tile(p, &fonts, mode.copied(), picture.clone(), (i == picked).then_some(age), few);
                    }
                });
                let rule = if party.mix { "Every round is another game." } else { party.mode.rule() };
                p.spawn(fonts.strong(rule, 36.0, INK));
                p.spawn(Node { margin: UiRect::vertical(px(12)), ..row(12.0) }).with_children(|p| {
                    cap(p, &fonts, "Left Right");
                    p.spawn(fonts.label("Game", 22.0, DIM));
                    p.spawn(gap(12.0));
                    cap(p, &fonts, "Up Down");
                    p.spawn(fonts.label("Track", 22.0, DIM));
                    p.spawn(fonts.strong(track, 22.0, INK));
                    p.spawn(gap(12.0));
                    p.spawn(fonts.label("Time and weather", 22.0, DIM));
                    p.spawn(fonts.strong(sky, 22.0, INK));
                });
                let (go, back) = match holds {
                    Holds::Keys => ("Start", "Home"),
                    _ if party.has_pads() => ("Start", "Leave"),
                    _ => ("Join", "Home"),
                };
                foot(
                    p,
                    |p| {
                        button(p, &fonts, holds.name("Esc", "B"), back, false).observe(|_: On<PointerPress>, mut party: ResMut<Party>| party.clicks[3] = true);
                        let words = if party.has_keys() { "Leave the keyboard" } else { "Play with the keyboard" };
                        button(p, &fonts, "K", words, false).observe(|_: On<PointerPress>, mut party: ResMut<Party>| party.turn_keys());
                        let words = if party.close { "Keep it close: on" } else { "Keep it close: off" };
                        button(p, &fonts, holds.name("H", "X"), words, false).observe(|_: On<PointerPress>, mut party: ResMut<Party>| party.close = !party.close);
                        way_in(p, &fonts, holds, "Time and weather");
                    },
                    |p| {
                        button(p, &fonts, holds.name("Enter", "A"), go, true).observe(|_: On<PointerPress>, mut party: ResMut<Party>| party.clicks[0] = true);
                    },
                );
            });
        });
}

fn players(p: &mut ChildSpawnerCommands, fonts: &Fonts, party: &Party) {
    for (player, color) in party.players.iter().zip(PLAYERS) {
        p.spawn(Node { height: px(42), width: px(430), ..row(14.0) }).with_children(|p| {
            let (color, ink) = if player.as_ref().is_some_and(|p| p.here()) { (color, INK) } else { (color.with_alpha(0.25), DIM) };
            p.spawn(dot(color, 24.0));
            p.spawn((
                Node { flex_grow: 1.0, ..default() },
                fonts.strong(player.as_ref().map_or("Free", |p| &p.name), 27.0, ink),
            ));
            if player.as_ref().is_some_and(|p| !p.here()) {
                p.spawn(fonts.label("Not connected", 20.0, DIM));
            }
            if let Some(player) = player.as_ref().filter(|p| p.points > 0) {
                p.spawn(fonts.number(format!("{} points", player.points), 22.0, INK));
            }
        });
    }
}

/// How a phone gets in.
pub fn join(p: &mut ChildSpawnerCommands, fonts: &Fonts, party: &Party, code: Handle<Image>) {
    let offline = party.address().contains("//127.");
    p.spawn((
        Node {
            flex_direction: FlexDirection::Column,
            align_items: AlignItems::Center,
            row_gap: px(6),
            padding: px(20).all(),
            border_radius: BorderRadius::all(px(ROUND)),
            ..default()
        },
        BackgroundColor(night(0.72)),
    ))
    .with_children(|p| {
        p.spawn(fonts.strong("Scan with your phone", 24.0, INK));
        p.spawn((
            Node { width: px(204), height: px(204), margin: px(6).all(), border_radius: BorderRadius::all(px(8)), ..default() },
            ImageNode::new(code),
        ));
        let where_to = if offline { "This computer has no Wi-Fi yet" } else { "On the same Wi-Fi, or type" };
        p.spawn(fonts.label(where_to, 18.0, if offline { SLOWER } else { DIM }));
        p.spawn(fonts.number(party.address().trim_start_matches("http://"), 21.0, INK));
    });
}

/// A poster with its name. `picked` is the age of the choice.
fn tile(p: &mut ChildSpawnerCommands, fonts: &Fonts, mode: Option<Mode>, picture: Handle<Image>, picked: Option<f32>, few: bool) {
    let name = mode.map_or("Mix", |m| m.name());
    let wide = if picked.is_some() { 208.0 } else { 156.0 };
    let light = match (picked.is_some(), few) {
        (true, false) => 1.0,
        (true, true) => 0.85,
        (false, false) => 0.62,
        (false, true) => 0.4,
    };
    p.spawn(Node { width: px(wide), flex_direction: FlexDirection::Column, row_gap: px(8), ..default() }).with_children(|p| {
        let mut poster = p.spawn((
            Node {
                width: px(wide),
                height: px(wide * TALL as f32 / WIDE as f32),
                border: px(3).all(),
                border_radius: BorderRadius::all(px(ROUND)),
                ..default()
            },
            BorderColor::all(if picked.is_some() { MARK } else { Color::NONE }),
            ImageNode { image: picture, color: Color::srgb(light, light, light), ..default() },
            Stop,
        ));
        poster.observe(move |_: On<PointerPress>, mut party: ResMut<Party>| {
            party.mix = mode.is_none();
            party.mode = mode.unwrap_or(party.mode);
        });
        if let Some(age) = picked {
            poster.insert(Grow(age));
        }
        p.spawn(Node { height: px(62), flex_direction: FlexDirection::Column, ..default() }).with_children(|p| {
            p.spawn(fonts.strong(name, if picked.is_some() { 24.0 } else { 19.0 }, if picked.is_some() { INK } else { DIM }));
            if few {
                p.spawn(fonts.label("Needs two", 18.0, DIM));
            }
        });
    });
}

/// The code with the light border it needs around it, one pixel for each square.
pub fn code_image(text: &str) -> Image {
    let size = qr::SIZE + 8;
    let mut pixels = vec![255u8; size * size * 4];
    for (y, line) in qr::code(text).iter().enumerate() {
        for x in (0..qr::SIZE).filter(|&x| line[x]) {
            let at = ((y + 4) * size + x + 4) * 4;
            pixels[at..at + 3].copy_from_slice(&[8, 20, 30]);
        }
    }
    let mut image = picture(size, size, pixels);
    image.sampler = ImageSampler::nearest();
    image
}

fn picture(width: usize, height: usize, pixels: Vec<u8>) -> Image {
    let extent = Extent3d { width: width as u32, height: height as u32, depth_or_array_layers: 1 };
    Image::new(extent, TextureDimension::D2, pixels, TextureFormat::Rgba8UnormSrgb, RenderAssetUsages::RENDER_WORLD)
}

/// The size of a poster in its own units, and how many pixels one unit has.
const WIDE: usize = 160;
const TALL: usize = 130;
const FINE: usize = 2;

const DARK: Color = Color::srgb(0.06, 0.11, 0.15);
const LIGHT: Color = Color::srgb(0.98, 0.97, 0.94);

struct Poster(Vec<Vec3>);

impl Poster {
    /// Paints all points where `far` is below zero. `far` is how far a point is from the edge of the shape.
    fn fill(&mut self, color: Color, far: impl Fn(Vec2) -> f32) {
        let color = color.to_srgba();
        let ink = Vec3::new(color.red, color.green, color.blue);
        for (i, pixel) in self.0.iter_mut().enumerate() {
            let at = Vec2::new((i % (WIDE * FINE)) as f32 + 0.5, (i / (WIDE * FINE)) as f32 + 0.5) / FINE as f32;
            let cover = (0.5 - far(at) * FINE as f32).clamp(0.0, 1.0) * color.alpha;
            *pixel = pixel.lerp(ink, cover);
        }
    }

    fn circle(&mut self, color: Color, x: f32, y: f32, r: f32) {
        self.fill(color, |p| p.distance(Vec2::new(x, y)) - r);
    }

    fn ring(&mut self, color: Color, x: f32, y: f32, r: f32, thick: f32) {
        self.fill(color, |p| (p.distance(Vec2::new(x, y)) - r).abs() - thick / 2.0);
    }

    fn line(&mut self, color: Color, a: (f32, f32), b: (f32, f32), thick: f32) {
        let (a, b) = (Vec2::from(a), Vec2::from(b));
        self.fill(color, |p| {
            let t = ((p - a).dot(b - a) / a.distance_squared(b)).clamp(0.0, 1.0);
            p.distance(a.lerp(b, t)) - thick / 2.0
        });
    }

    /// A box with round corners, turned around its middle.
    fn block(&mut self, color: Color, middle: Vec2, half: Vec2, round: f32, turn: f32) {
        self.fill(color, |p| {
            let q = Vec2::from_angle(-turn).rotate(p - middle).abs() - half + round;
            q.max(Vec2::ZERO).length() + q.x.max(q.y).min(0.0) - round
        });
    }

    /// From the side, with its nose to the right. It is 60 long at size 1.
    fn car(&mut self, color: Color, x: f32, y: f32, size: f32, turn: f32) {
        let at = |dx: f32, dy: f32| Vec2::new(x, y) + Vec2::from_angle(turn).rotate(Vec2::new(dx, dy) * size);
        let half = |w: f32, h: f32| Vec2::new(w, h) * size;
        self.block(color, at(-27.0, -11.0), half(6.0, 1.6), 1.0 * size, turn);
        self.block(color, at(-26.0, -7.0), half(1.4, 5.0), 1.0 * size, turn);
        self.block(color, at(-4.0, -8.0), half(15.0, 8.0), 6.5 * size, turn);
        self.block(color, at(0.0, 1.0), half(30.0, 7.0), 5.0 * size, turn);
        self.block(DARK, at(-3.0, -9.0), half(11.0, 4.0), 3.0 * size, turn);
        for wheel in [-17.0, 17.0] {
            let c = at(wheel, 7.0);
            self.circle(DARK, c.x, c.y, 7.5 * size);
            self.circle(LIGHT, c.x, c.y, 3.2 * size);
        }
    }
}

/// The picture of a game. No game is the mix.
fn poster(mode: Option<Mode>) -> Image {
    let ground = mode.map_or(Color::srgb(0.24, 0.38, 0.47), Mode::color).to_srgba();
    let mut p = Poster(vec![Vec3::new(ground.red, ground.green, ground.blue); WIDE * TALL * FINE * FINE]);
    let shade = DARK.with_alpha(0.16);
    let [red, blue, ..] = PLAYERS;
    match mode {
        Some(Mode::Race) => {
            p.block(shade, Vec2::new(80.0, 120.0), Vec2::new(90.0, 14.0), 0.0, 0.0);
            p.line(DARK, (40.0, 16.0), (40.0, 104.0), 4.0);
            for (i, j) in (0..6).flat_map(|i| (0..4).map(move |j| (i, j))) {
                let wave = (i as f32 * 0.9).sin() * 4.0;
                let color = if (i + j) % 2 == 0 { DARK } else { Color::WHITE };
                p.block(color, Vec2::new(48.0 + i as f32 * 13.0, 24.0 + j as f32 * 13.0 + wave), Vec2::splat(6.6), 0.0, 0.0);
            }
            p.car(red, 92.0, 98.0, 1.2, 0.0);
        }
        Some(Mode::Last) => {
            p.block(shade, Vec2::new(80.0, 120.0), Vec2::new(90.0, 20.0), 0.0, 0.0);
            p.car(DARK.with_alpha(0.35), 34.0, 90.0, 0.75, 2.8);
            p.car(DARK.with_alpha(0.35), 62.0, 44.0, 0.6, 3.6);
            p.car(LIGHT, 106.0, 88.0, 1.35, 0.0);
        }
        Some(Mode::Tag) => {
            p.block(shade, Vec2::new(80.0, 118.0), Vec2::new(90.0, 24.0), 0.0, 0.0);
            p.car(blue, 122.0, 86.0, 1.0, 0.0);
            p.car(red, 40.0, 86.0, 1.0, 0.0);
            for turn in [-1.0f32, -0.5, 0.0, 0.5, 1.0] {
                let (s, c) = turn.sin_cos();
                p.line(DARK, (81.0 + s * 24.0, 72.0 - c * 24.0), (81.0 + s * 42.0, 72.0 - c * 42.0), 6.0);
            }
        }
        Some(Mode::Relay) => {
            p.ring(DARK, 80.0, 66.0, 40.0, 13.0);
            p.line(DARK, (42.0, 62.0), (118.0, 62.0), 11.0);
            p.line(DARK, (80.0, 64.0), (80.0, 104.0), 11.0);
            p.circle(DARK, 80.0, 65.0, 13.0);
            p.circle(LIGHT, 80.0, 65.0, 5.0);
            p.block(red, Vec2::new(41.0, 60.0), Vec2::new(12.0, 16.0), 11.0, 0.15);
            p.block(LIGHT, Vec2::new(119.0, 60.0), Vec2::new(12.0, 16.0), 11.0, -0.15);
        }
        Some(Mode::Bomb) => {
            p.circle(shade, 80.0, 74.0, 60.0);
            p.block(DARK, Vec2::new(99.0, 42.0), Vec2::new(12.0, 9.0), 2.0, 0.75);
            p.circle(DARK, 74.0, 76.0, 38.0);
            p.ring(LIGHT.with_alpha(0.25), 60.0, 62.0, 9.0, 6.0);
            p.line(LIGHT, (104.0, 37.0), (114.0, 26.0), 5.0);
            p.line(LIGHT, (114.0, 26.0), (126.0, 27.0), 5.0);
            for i in 0..8 {
                let (s, c) = (i as f32 * std::f32::consts::FRAC_PI_4).sin_cos();
                p.line(PLAYERS[2], (130.0, 28.0), (130.0 + s * 16.0, 28.0 + c * 16.0), 5.0);
            }
            p.circle(LIGHT, 130.0, 28.0, 6.0);
        }
        None => {
            p.block(LIGHT, Vec2::new(58.0, 72.0), Vec2::splat(31.0), 9.0, -0.2);
            p.block(DARK, Vec2::new(112.0, 56.0), Vec2::splat(25.0), 8.0, 0.3);
            let spot = |middle: Vec2, turn: f32, x: f32, y: f32| middle + Vec2::from_angle(turn).rotate(Vec2::new(x, y));
            for (i, (x, y)) in [(-15.0, -15.0), (15.0, -15.0), (0.0, 0.0), (-15.0, 15.0), (15.0, 15.0)].into_iter().enumerate() {
                let at = spot(Vec2::new(58.0, 72.0), -0.2, x, y);
                p.circle(Mode::ALL[i].color(), at.x, at.y, 6.5);
            }
            for x in [-11.0, 0.0, 11.0] {
                let at = spot(Vec2::new(112.0, 56.0), 0.3, x, x);
                p.circle(LIGHT, at.x, at.y, 5.0);
            }
        }
    }
    let pixels = p.0.iter().flat_map(|c| [c.x, c.y, c.z, 1.0].map(|v| (v * 255.0).round() as u8)).collect();
    picture(WIDE * FINE, TALL * FINE, pixels)
}
