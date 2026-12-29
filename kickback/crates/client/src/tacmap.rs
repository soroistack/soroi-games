//! The map: the whole valley cut open from base to base. Large on M, and as a thin strip behind the flags at the top.

use std::collections::{HashMap, HashSet};

use bevy::{
    asset::RenderAssetUsages,
    input::InputSystems,
    prelude::*,
    render::render_resource::{Extent3d, TextureDimension, TextureFormat},
    window::PrimaryWindow,
};
use kickback_sim::{
    Map, PlayerId, Soldier, Team, World, calls,
    calls::CallKind,
    grenades::smoke_blocks,
    map::Material,
    rules::{self, FOBS},
    squads,
    water::SHOWS,
};

use crate::{
    LocalPlayer, Sim,
    calls::{MakeCall, color_of, icon_of, meaning},
    pad::PadAim,
    sight::Seen,
    ui::{self, Icon},
};

/// Pixels of the large picture and of the strip.
const LARGE: UVec2 = UVec2::new(1536, 288);
const SMALL: UVec2 = UVec2::new(620, 42);
/// Heights are drawn this much taller than widths, so the floors of a house read.
const STRETCH: f32 = 1.7;
/// Share of the window width.
const SPAN: f32 = 0.9;
/// M held longer than this closes the map when it is let go.
const PEEK: f32 = 0.35;
const REPAINT: f32 = 0.5;
/// How far a mate sees an enemy.
const EYES: f32 = 1700.0;

pub struct TacMapPlugin;

impl Plugin for TacMapPlugin {
    fn build(&self, app: &mut App) {
        app.insert_resource(MapOpen(std::env::var("KICKBACK_MAP_DEMO").is_ok_and(|v| v == "1")))
            .init_resource::<Spotted>()
            .init_resource::<Pictures>()
            .add_systems(PreUpdate, keys.after(InputSystems).after(crate::pad::navigate).before(crate::menu::swallow_input))
            .add_systems(Update, (spot, paint, screen, marks, pointer).chain());
    }
}

#[derive(Resource)]
pub struct MapOpen(pub bool);

/// Enemies that somebody of the player's team sees right now.
#[derive(Resource, Default)]
struct Spotted(HashSet<PlayerId>);

fn keys(
    mut keys: ResMut<ButtonInput<KeyCode>>,
    time: Res<Time<Real>>,
    sim: Res<Sim>,
    (menu, shop, page, sheet): (Res<crate::menu::MenuOpen>, Res<crate::shop_ui::ShopOpen>, Res<crate::horde::Screen>, Res<crate::pages::Page>),
    mut open: ResMut<MapOpen>,
    mut held: Local<f32>,
    mut demo: Local<Option<bool>>,
) {
    let demo = *demo.get_or_insert(open.0);
    if menu.0 || shop.0 || *page != crate::horde::Screen::None || *sheet != crate::pages::Page::None || sim.0.drill.is_some() {
        open.0 = false;
        return;
    }
    if keys.just_pressed(KeyCode::KeyM) {
        open.0 = !open.0;
        *held = 0.0;
    } else if keys.pressed(KeyCode::KeyM) {
        *held += time.delta_secs();
    } else if keys.just_released(KeyCode::KeyM) && *held > PEEK {
        open.0 = false;
    }
    // Esc closes the map and nothing else.
    if open.0 && keys.just_pressed(KeyCode::Escape) {
        open.0 = false;
        keys.reset(KeyCode::Escape);
    }
    open.0 |= demo;
}

/// The part of the world that the picture shows.
#[derive(Clone, Copy, Default)]
struct Frame {
    width: f32,
    lo: f32,
    hi: f32,
}

impl Frame {
    fn of(map: &Map) -> Frame {
        let low = map.ground.iter().copied().fold(f32::MAX, f32::min);
        let high = map.ground.iter().copied().fold(f32::MIN, f32::max);
        let roofs = map.buildings.iter().map(|b| b.backdrop.1.y).chain(map.bases.iter().map(|b| b.1.y)).chain(map.decks.iter().map(|d| d.y));
        Frame { width: map.width, lo: low - 90.0, hi: roofs.fold(high, f32::max) + 170.0 }
    }

    /// From the top left of the picture, 0..1.
    fn at(self, p: Vec2) -> Vec2 {
        Vec2::new(p.x / self.width, (self.hi - p.y) / (self.hi - self.lo)).clamp(Vec2::ZERO, Vec2::ONE)
    }

    fn world(self, at: Vec2) -> Vec2 {
        Vec2::new(at.x * self.width, self.hi - at.y * (self.hi - self.lo))
    }
}

/// One picture and what it shows.
#[derive(Default)]
struct Picture {
    image: Handle<Image>,
    frame: Frame,
    /// Seed, revision, hits and who holds each FOB when it was painted.
    shows: Option<(u64, u32, usize, [Option<Team>; FOBS])>,
    age: f32,
}

#[derive(Resource)]
struct Pictures {
    large: Picture,
    small: Picture,
}

impl FromWorld for Pictures {
    fn from_world(world: &mut bevy::ecs::world::World) -> Pictures {
        let mut images = world.resource_mut::<Assets<Image>>();
        let mut blank = |size: UVec2| {
            let image = Image::new_fill(Extent3d { width: size.x, height: size.y, depth_or_array_layers: 1 }, TextureDimension::D2, &[0; 4], TextureFormat::Rgba8UnormSrgb, RenderAssetUsages::default());
            Picture { image: images.add(image), ..default() }
        };
        Pictures { large: blank(LARGE), small: blank(SMALL) }
    }
}

fn team_color(world: &World, team: Team) -> Color {
    if team == world.attackers { ui::RUST } else { ui::SLATE }
}

/// Paints again only when the ground, a wall or a flag changed.
fn paint(sim: Res<Sim>, time: Res<Time<Real>>, open: Res<MapOpen>, mut pictures: ResMut<Pictures>, mut images: ResMut<Assets<Image>>) {
    let w = &sim.0;
    let shows = (w.map.seed, w.map.revision, w.map.hits.len(), std::array::from_fn(|k| rules::owner(w, k)));
    let Pictures { large, small } = &mut *pictures;
    for (picture, size, wanted) in [(large, LARGE, open.0), (small, SMALL, true)] {
        picture.age += time.delta_secs();
        let fresh = picture.shows.is_none_or(|s| s.0 != shows.0);
        if !wanted || picture.shows == Some(shows) || !(fresh || picture.age > REPAINT) {
            continue;
        }
        if fresh {
            picture.frame = Frame::of(&w.map);
        }
        (picture.shows, picture.age) = (Some(shows), 0.0);
        if let Some(mut image) = images.get_mut(&picture.image)
            && let Some(data) = image.data.as_mut()
        {
            draw(w, picture.frame, size, data);
        }
    }
}

fn draw(w: &World, frame: Frame, size: UVec2, data: &mut [u8]) {
    let map = &w.map;
    let (across, down) = (size.x as i32, size.y as i32);
    let scale = size.as_vec2();
    let col = |x: f32| (x / frame.width * scale.x) as i32;
    let row = |y: f32| ((frame.hi - y) / (frame.hi - frame.lo) * scale.y) as i32;
    data.fill(0);
    let mut put = |x: i32, y: i32, color: Srgba, alpha: f32| {
        if x < 0 || y < 0 || x >= across || y >= down {
            return;
        }
        let i = ((y * across + x) * 4) as usize;
        for (k, c) in [color.red, color.green, color.blue].into_iter().enumerate() {
            data[i + k] = (c * 255.0) as u8;
        }
        data[i + 3] = (alpha * 255.0) as u8;
    };
    let ink = ui::INK.to_srgba();
    let mut slab = |lo: Vec2, hi: Vec2, color: Srgba, alpha: f32| {
        for y in row(hi.y)..=row(lo.y).max(row(hi.y)) {
            for x in col(lo.x)..=col(hi.x) {
                put(x, y, color, alpha);
            }
        }
    };

    // The rooms that still stand, then the shells of the bases and sheds.
    let room = Srgba::rgb(0.2, 0.215, 0.24);
    let house = |b: &(Vec2, Vec2)| map.buildings.iter().any(|h| h.backdrop.0 == b.0);
    for (lo, hi) in map.backdrops.iter().filter(|b| !house(b)).chain(&map.bases) {
        slab(*lo, *hi, room, 0.9);
    }
    for r in map.structure.rooms.iter().filter(|r| r.stands()) {
        slab(r.min, r.max, room, 0.9);
    }

    // The land, in the colour of the team that holds the FOB nearest to it. The front line is where the colour changes.
    let nearest = |x: f32| (0..FOBS).min_by(|&a, &b| (map.fobs[a].x - x).abs().total_cmp(&(map.fobs[b].x - x).abs())).unwrap_or(0);
    let bare = Srgba::rgb(0.27, 0.26, 0.24);
    let water = Srgba::rgb(0.24, 0.42, 0.56);
    for x in 0..across {
        let at = (x as f32 + 0.5) / scale.x * frame.width;
        let owner = rules::owner(w, nearest(at)).map(|t| team_color(w, t).to_srgba());
        let earth = owner.map_or(bare, |c| bare.mix(&c, 0.6));
        let edge = owner.map_or(ink.mix(&bare, 0.4), |c| c.mix(&ink, 0.35));
        let ground = map.ground_height(at);
        let top = row(ground);
        let column = ((at / map.ground_step) as usize).min(w.water.len().saturating_sub(1));
        let depth = w.water.get(column).copied().unwrap_or(0.0);
        if depth > SHOWS {
            for y in row(ground + depth)..top {
                put(x, y, water, 0.95);
            }
        }
        for y in top..down {
            let deep = (y - top) as f32 / down as f32;
            if y < top + 2 { put(x, y, edge, 1.0) } else { put(x, y, earth, 0.92 - 0.7 * deep.min(1.0)) }
        }
    }

    let mut slab = |lo: Vec2, hi: Vec2, color: Srgba, alpha: f32| {
        for y in row(hi.y)..=row(lo.y).max(row(hi.y)) {
            for x in col(lo.x)..=col(hi.x) {
                put(x, y, color, alpha);
            }
        }
    };
    for p in map.platforms.iter().filter(|p| !p.broken) {
        let (lo, hi) = p.bounds();
        let color = match p.material {
            Material::Earth => bare,
            Material::Wood => Srgba::rgb(0.56, 0.46, 0.34),
            Material::Metal => Srgba::rgb(0.56, 0.6, 0.64),
            Material::Rubble => Srgba::rgb(0.42, 0.4, 0.38),
            _ => Srgba::rgb(0.76, 0.75, 0.71),
        };
        slab(lo, hi, color, 1.0);
    }
    for d in &map.decks {
        slab(Vec2::new(d.a, d.y - 4.0), Vec2::new(d.b, d.y), Srgba::rgb(0.6, 0.62, 0.64), 1.0);
    }
    for l in &map.ladders {
        slab(l.foot, Vec2::new(l.foot.x, l.top), ink, 0.5);
    }
}

/// The team's eyes, four times a second.
fn spot(sim: Res<Sim>, me: Res<LocalPlayer>, seen: Res<Seen>, time: Res<Time>, mut wait: Local<f32>, mut spotted: ResMut<Spotted>) {
    *wait -= time.delta_secs();
    if *wait > 0.0 {
        return;
    }
    *wait = 0.25;
    let w = &sim.0;
    let Some(mine) = w.soldier(me.0) else {
        spotted.0.clear();
        return;
    };
    let chest = |s: &Soldier| s.pos + Vec2::Y * (s.height() * 0.6);
    let sees = |m: &Soldier, e: &Soldier| {
        if m.id == mine.id {
            return seen.shows(e.id) && m.pos.distance(e.pos) < 2600.0;
        }
        let (eye, d) = (m.head_center(), m.pos.distance(e.pos));
        let ahead = (e.pos.x - m.pos.x) * m.facing > 0.0 || d < 220.0;
        ahead && d < EYES && m.flashed < 0.5 && w.map.line_of_sight(eye, chest(e)) && !smoke_blocks(&w.smokes, eye, chest(e))
    };
    let mates: Vec<&Soldier> = w.soldiers.iter().filter(|s| s.alive && s.team == mine.team).collect();
    spotted.0 = w.soldiers.iter().filter(|e| e.alive && e.team != mine.team && mates.iter().any(|m| sees(m, e))).map(|e| e.id).collect();
}

#[derive(Component)]
struct Screen(f32);

/// The picture that marks sit on. True for the large one.
#[derive(Component)]
struct Canvas(bool);

#[derive(Component)]
struct GoalLine;

#[derive(Component)]
struct GoalIcon;

/// The picture behind the flags of the strip.
#[derive(Component)]
struct StripPicture;

/// The strip behind the flags, and the marks that go in front of them.
pub fn strip_picture() -> impl Bundle {
    (StripPicture, Node { position_type: PositionType::Absolute, width: percent(100), height: percent(100), ..default() }, ImageNode { color: Color::WHITE.with_alpha(0.62), image_mode: NodeImageMode::Stretch, ..default() })
}

pub fn strip_marks() -> impl Bundle {
    (Canvas(false), Node { position_type: PositionType::Absolute, width: percent(100), height: percent(100), ..default() })
}

#[allow(clippy::too_many_arguments)]
fn screen(
    mut commands: Commands,
    open: Res<MapOpen>,
    time: Res<Time<Real>>,
    pictures: Res<Pictures>,
    (sim, me): (Res<Sim>, Res<LocalPlayer>),
    windows: Query<&Window, With<PrimaryWindow>>,
    mut strips: Query<&mut ImageNode, (With<StripPicture>, Without<GoalIcon>)>,
    mut root: Query<(Entity, &mut Screen, &mut BackgroundColor, &mut UiTransform)>,
    mut line: Query<&mut Text, With<GoalLine>>,
    mut goal: Query<&mut ImageNode, (With<GoalIcon>, Without<StripPicture>)>,
) {
    for mut strip in &mut strips {
        if strip.image != pictures.small.image {
            strip.image = pictures.small.image.clone();
        }
    }
    if !open.0 {
        for (e, ..) in &root {
            commands.entity(e).despawn();
        }
        return;
    }
    let w = &sim.0;
    let (icon, words) = match w.soldier(me.0) {
        Some(s) => (Icon::Flag, crate::modes::words::goal(w, s.team).0),
        None => (Icon::Eye, "SPECTATING".into()),
    };
    if let Ok((_, mut age, mut shade, mut transform)) = root.single_mut() {
        age.0 += time.delta_secs();
        let t = ui::ease(age.0 / 0.16);
        shade.0 = ui::SHADE.with_alpha(0.84 * t);
        transform.scale = Vec2::new(1.0, 0.92 + 0.08 * t);
        for mut text in &mut line {
            text.set_if_neq(Text::new(words.clone()));
        }
        for mut image in &mut goal {
            if image.image != icon.image() {
                image.image = icon.image();
            }
        }
        return;
    }
    let window = windows.single().map_or(Vec2::new(1600.0, 900.0), |w| w.size());
    let frame = pictures.large.frame;
    let width = window.x * SPAN;
    let height = (width * (frame.hi - frame.lo) * STRETCH / frame.width.max(1.0)).clamp(window.y * 0.24, window.y * 0.62);
    commands
        .spawn((
            Screen(0.0),
            Node {
                position_type: PositionType::Absolute,
                width: percent(100),
                height: percent(100),
                flex_direction: FlexDirection::Column,
                justify_content: JustifyContent::Center,
                align_items: AlignItems::Center,
                row_gap: px(44),
                ..default()
            },
            BackgroundColor(Color::NONE),
            UiTransform::default(),
            GlobalZIndex(70),
            Pickable::IGNORE,
        ))
        .with_children(|p| {
            p.spawn((Canvas(true), Node { width: px(width), height: px(height), ..default() }, ImageNode { image: pictures.large.image.clone(), image_mode: NodeImageMode::Stretch, ..default() }));
            p.spawn(Node { align_items: AlignItems::Center, column_gap: px(16), ..default() }).with_children(|p| {
                p.spawn((GoalIcon, ui::icon(icon, 40.0, ui::GOLD)));
                p.spawn((GoalLine, ui::caps(words, 34.0, ui::INK), TextLayout::no_wrap()));
            });
        });
}

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
enum Key {
    Fob(usize),
    Soldier(PlayerId),
    Gun(usize),
    Call(PlayerId, CallKind),
}

/// How a mark looks. A new look builds the mark again, a new place only moves it.
#[derive(Clone, PartialEq)]
struct Look {
    icon: Option<Icon>,
    size: f32,
    color: Color,
    /// The mark is a solid plate in this colour, with the icon or the letter on it.
    plate: Option<Color>,
    label: String,
    under: bool,
}

struct Placed {
    at: Vec2,
    look: Look,
    turn: f32,
    beat: bool,
}

#[derive(Component)]
struct Mark {
    large: bool,
    key: Key,
    look: Look,
}

fn listed(w: &World, me: PlayerId, spotted: &Spotted, frame: Frame, large: bool) -> HashMap<Key, Placed> {
    let mut list = HashMap::new();
    let team = w.soldier(me).map(|s| s.team);
    let squad: Vec<PlayerId> = squads::squad_of(w, me).map(|q| q.members.clone()).unwrap_or_default();
    let look = |icon: Option<Icon>, size: f32, color: Color| Look { icon, size, color, plate: None, label: String::new(), under: true };
    let mut add = |key: Key, at: Vec2, look: Look, turn: f32, beat: bool| {
        list.insert(key, Placed { at: frame.at(at), look, turn, beat });
    };

    if large {
        for (k, fob) in w.map.fobs.iter().enumerate() {
            let c = w.territory[k];
            let holder = team_color(w, if c > 0.0 { Team::Red } else { Team::Blue });
            let grey = Color::srgb(0.24, 0.25, 0.27);
            // Twelve steps, so a flag that changes hands is not built again each frame.
            let color = grey.mix(&holder, (c.abs() * 12.0).round() / 12.0);
            let teams = |t: Team| w.soldiers.iter().any(|s| s.alive && s.team == t && rules::fob_at(&w.map, s.pos) == Some(k));
            let fought = teams(Team::Red) && teams(Team::Blue);
            let top = Vec2::new(fob.x, frame.hi - (frame.hi - frame.lo) * 0.02);
            add(Key::Fob(k), top, Look { icon: Some(Icon::Flag), size: 46.0, color: ui::INK, plate: Some(color), label: String::new(), under: false }, 0.0, fought);
        }
        for (k, gun) in w.emplacements.iter().enumerate() {
            let at = gun.pos(&w.map);
            if at.y > frame.lo {
                add(Key::Gun(k), at + Vec2::Y * 20.0, look(Some(Icon::Aim), 15.0, ui::DIM), 0.0, false);
            }
        }
    }

    // Where names stand already. Two men side by side share one.
    let mut named: Vec<f32> = Vec::new();
    for s in w.soldiers.iter().filter(|s| !s.new_joiner) {
        let mine = Some(s.team) == team || team.is_none();
        let at = s.pos + Vec2::Y * 24.0;
        let close = squad.contains(&s.id);
        if s.id == me {
            // The arrow points where you aim. The strip has a line of its own for you.
            if large && s.alive {
                add(Key::Soldier(s.id), at, look(Some(Icon::Arrow), 30.0, ui::GOLD), -s.aim_angle, false);
            } else if large {
                add(Key::Soldier(s.id), at, look(Some(Icon::Down), 28.0, ui::GOLD), 0.0, false);
            }
        } else if !s.alive {
            if mine && team.is_some() && (large || close) {
                add(Key::Soldier(s.id), at, look(Some(Icon::Medic), if large { 18.0 } else { 10.0 }, ui::AMBER), 0.0, true);
            }
        } else if mine {
            let color = if close { ui::GOLD.mix(&ui::INK, 0.45) } else { team_color(w, s.team).mix(&ui::INK, 0.35) };
            let label = if large && close && named.iter().all(|x| (x - s.pos.x).abs() > w.map.width * 0.055) {
                named.push(s.pos.x);
                s.name.to_uppercase()
            } else {
                String::new()
            };
            if large || close {
                add(Key::Soldier(s.id), at, Look { label, ..look(None, if !large { 5.0 } else if close { 11.0 } else { 8.0 }, color) }, 0.0, false);
            }
        } else if spotted.0.contains(&s.id) {
            add(Key::Soldier(s.id), at, look(large.then_some(Icon::Enemy), if large { 20.0 } else { 5.0 }, ui::BAD), 0.0, false);
        }
    }
    for call in calls::heard(w, me).filter(|c| large || !c.kind.talk()) {
        let at = if call.kind.talk() { w.soldier(call.from).map_or(call.at, |s| s.pos) } else { call.at };
        let look = Look { icon: Some(icon_of(call.kind)), size: if large { 32.0 } else { 16.0 }, color: ui::INK, plate: Some(color_of(call.kind)), label: String::new(), under: true };
        add(Key::Call(call.from, call.kind), at + Vec2::Y * if large { 90.0 } else { 40.0 }, look, 0.0, call.age < 1.0);
    }
    list
}

#[allow(clippy::too_many_arguments)]
fn marks(
    mut commands: Commands,
    (sim, me, spotted, pictures): (Res<Sim>, Res<LocalPlayer>, Res<Spotted>, Res<Pictures>),
    time: Res<Time<Real>>,
    canvases: Query<(Entity, &Canvas)>,
    mut marks: Query<(Entity, &Mark, &mut Node, &mut UiTransform)>,
    mut wait: Local<f32>,
) {
    *wait -= time.delta_secs();
    let slow = *wait <= 0.0;
    if slow {
        *wait = 0.1;
    }
    let beat = 1.0 + 0.16 * (time.elapsed_secs() * 7.0).sin();
    for (canvas, &Canvas(large)) in &canvases {
        if !large && !slow {
            continue;
        }
        let frame = if large { pictures.large.frame } else { pictures.small.frame };
        let mut list = listed(&sim.0, me.0, &spotted, frame, large);
        for (entity, mark, mut node, mut transform) in marks.iter_mut().filter(|m| m.1.large == large) {
            match list.remove(&mark.key) {
                Some(p) if p.look == mark.look => {
                    (node.left, node.top) = (percent(p.at.x * 100.0), percent(p.at.y * 100.0));
                    transform.rotation = Rot2::radians(p.turn);
                    transform.scale = Vec2::splat(if p.beat { beat } else { 1.0 });
                }
                other => {
                    commands.entity(entity).despawn();
                    if let Some(p) = other {
                        list.insert(mark.key, p);
                    }
                }
            }
        }
        for (key, p) in list {
            spawn_mark(&mut commands, canvas, large, key, p);
        }
    }
}

fn spawn_mark(commands: &mut Commands, canvas: Entity, large: bool, key: Key, p: Placed) {
    let Look { icon, size, color, plate, label, under } = p.look.clone();
    let node = Node {
        position_type: PositionType::Absolute,
        left: percent(p.at.x * 100.0),
        top: percent(p.at.y * 100.0),
        width: px(size),
        height: px(size),
        margin: UiRect { left: px(-size * 0.5), top: px(-size * 0.5), ..default() },
        justify_content: JustifyContent::Center,
        align_items: AlignItems::Center,
        border_radius: if icon.is_none() && plate.is_none() { BorderRadius::MAX } else { BorderRadius::ZERO },
        ..default()
    };
    let mut mark = commands.spawn((ChildOf(canvas), Mark { large, key, look: p.look }, node, UiTransform::from_rotation(Rot2::radians(p.turn))));
    match plate {
        Some(plate) => {
            mark.insert(ui::plate(plate));
        }
        None if icon.is_none() => {
            mark.insert(BackgroundColor(color));
        }
        None => {}
    }
    mark.with_children(|q| {
        if let Some(icon) = icon {
            q.spawn(ui::icon(icon, if plate.is_some() { size * 0.7 } else { size }, color));
        }
        if label.is_empty() {
            return;
        }
        if under {
            q.spawn((Node { position_type: PositionType::Absolute, top: px(size + 2.0), ..default() }, children![(ui::caps(label, 10.0, ui::INK), TextLayout::no_wrap())]));
        } else {
            q.spawn(ui::text(label, size * 0.62, color));
        }
    });
}

#[derive(Component)]
struct Pointer;

/// The hand on the map. A click tells the team about that place.
#[allow(clippy::too_many_arguments)]
fn pointer(
    mut commands: Commands,
    open: Res<MapOpen>,
    mouse: Res<ButtonInput<MouseButton>>,
    keys: Res<ButtonInput<KeyCode>>,
    pad: Res<PadAim>,
    (sim, me, seen, pictures): (Res<Sim>, Res<LocalPlayer>, Res<Seen>, Res<Pictures>),
    windows: Query<&Window, With<PrimaryWindow>>,
    ui_scale: Res<UiScale>,
    mut hand: Query<(Entity, &mut Node), With<Pointer>>,
    canvas: Query<(&Canvas, &ComputedNode, &UiGlobalTransform)>,
    mut out: MessageWriter<MakeCall>,
) {
    let at = windows.single().ok().filter(|_| open.0).and_then(|w| pad.pointer(w)).map(|p| p / ui_scale.0);
    let Some(at) = at else {
        for (e, _) in &hand {
            commands.entity(e).despawn();
        }
        return;
    };
    match hand.single_mut() {
        Ok((_, mut node)) => (node.left, node.top) = (px(at.x - 9.0), px(at.y - 9.0)),
        Err(_) => {
            commands.spawn((
                Pointer,
                Node { position_type: PositionType::Absolute, left: px(at.x - 9.0), top: px(at.y - 9.0), width: px(18), height: px(18), ..default() },
                ImageNode { image: Icon::Aim.image(), color: ui::GOLD, image_mode: NodeImageMode::Stretch, ..default() },
                GlobalZIndex(75),
                Pickable::IGNORE,
            ));
        }
    }
    if !(mouse.any_just_pressed([MouseButton::Left, MouseButton::Middle]) || keys.just_pressed(KeyCode::KeyH)) {
        return;
    }
    let Some((_, node, transform)) = canvas.iter().find(|c| c.0.0) else { return };
    // Nodes are measured in physical pixels.
    let scale = node.inverse_scale_factor();
    let size = node.size() * scale;
    let spot = (at - transform.translation * scale) / size + 0.5;
    if spot.cmplt(Vec2::ZERO).any() || spot.cmpgt(Vec2::ONE).any() {
        return;
    }
    let map = &sim.0.map;
    let point = pictures.large.frame.world(spot);
    // A click in the sky or in the earth means the ground there.
    let floor = map.ground_height(point.x);
    let point = Vec2::new(point.x, if map.indoors(point.x) { point.y.max(floor) } else { floor } + 12.0);
    let (kind, at) = meaning(&sim.0, me.0, &seen, point);
    out.write(MakeCall { kind, at });
}
