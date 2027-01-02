//! Big screens beside the track with your car on them, live. A second camera films it for them, at a third of the frames.
//! When there is no car to show, they run stripes and chevrons.

use std::f32::consts::TAU;
use crate::threads::JoinHandle;

use bevy::asset::uuid_handle;
use bevy::camera::visibility::RenderLayers;
use bevy::camera::{ClearColorConfig, Exposure, Hdr, MsaaWriteback, RenderTarget};
use bevy::image::ImageSampler;
use bevy::light::NotShadowCaster;
use bevy::prelude::*;
use bevy::render::render_resource::{AsBindGroup, TextureFormat};
use bevy::render::view::{NoIndirectDrawing, Tonemapping};
use bevy::shader::ShaderRef;
use tenths_sim::Event;
use tenths_sim::ground::{Ground, Kind, Land};
use tenths_sim::track::Track;

use crate::camera::Eye;
use crate::game::{Drive, Happened, Screen, Seat, Seen};
use crate::hud::{FASTER, Fonts, INK, SLOWER, measure, night};
use crate::library::{Library, clock};
use crate::scenery::covers;
use crate::settings::Settings;
use crate::shape::{Shape, Skin, on, rgb};
use crate::sky::add_shader;
use crate::world::Now;

const SHADER: Handle<Shader> = uuid_handle!("5e92c7a4-1b36-4d08-b7f1-c4a90d63e825");

/// A camera cannot film the picture it makes, so the pictures are on a layer that only the players' eyes see.
pub const LAYER: usize = 9;

/// Half the width and height of a picture in metres.
const HALF: Vec2 = Vec2::new(7.0, 3.95);
/// Dots of the picture.
const DOTS: UVec2 = UVec2::new(512, 288);
/// How far away a screen still shows the car.
const REACH: f32 = 260.0;
/// One picture for this many frames.
const EVERY: u32 = 3;
/// The first pictures of a new camera can miss things that are not on the graphics card yet.
const WARM: u32 = 5;

pub struct ScreensPlugin;

impl Plugin for ScreensPlugin {
    fn build(&self, app: &mut App) {
        add_shader(app, &SHADER, include_str!("screen.wesl"), "tenths/screen.wesl");
        app.add_plugins(MaterialPlugin::<Led>::default())
            .add_systems(Startup, set_up)
            .add_systems(Update, (hang, film, tell).chain())
            .add_systems(Update, tint);
    }
}

#[derive(Asset, AsBindGroup, TypePath, Debug, Clone)]
struct Led {
    /// How much of the picture is live, and how bright it is.
    #[uniform(0)]
    look: Vec4,
    #[texture(1)]
    #[sampler(2)]
    picture: Handle<Image>,
}

impl Material for Led {
    fn fragment_shader() -> ShaderRef {
        SHADER.into()
    }

    fn enable_shadows() -> bool {
        false
    }
}

#[derive(Clone, Copy)]
pub struct Site {
    /// The middle of the picture. It looks to +Z of the turn.
    pub at: Vec3,
    pub turn: Quat,
    /// The height of the ground under it.
    pub foot: f32,
}

fn high(ground: &Ground, p: Vec3) -> f32 {
    ground.high(p.x as f64, p.z as f64) as f32
}

/// How far along the line from a to b the nearest place to p is, and how far p is from it.
fn beside(p: Vec2, a: Vec2, b: Vec2) -> (f32, f32) {
    let t = ((p - a).dot(b - a) / a.distance_squared(b).max(0.01)).clamp(0.0, 1.0);
    (t, p.distance(a.lerp(b, t)))
}

/// Where the screens stand: one in view of the start line, the others where a driver looks before a corner.
pub fn sites(track: &Track) -> Vec<Site> {
    let nodes = &track.nodes;
    let roofs = covers(track);
    let mut way = vec![0.0];
    for pair in nodes.windows(2) {
        way.push(way[way.len() - 1] + pair[0].pos.distance(pair[1].pos));
    }
    let on = |metres: f64| way.partition_point(|w| *w < metres).min(nodes.len() - 1);
    let (start, end) = (way[track.start.node], way[way.len() - 1] - 90.0);
    let mut found: Vec<Site> = Vec::new();
    // The stand at the start is on the right when it can be.
    let first = [0.0, 12.0, 24.0, 40.0].into_iter().find_map(|m| stand(track, &roofs, &found, (on(start + m), on(start + m + 60.0)), -1.0));
    found.extend(first);
    // One behind the finish, for the last straight.
    let line = track.gates.last().map_or(end, |g| way[g.node]);
    found.extend([45.0, 30.0, 60.0, 80.0].into_iter().find_map(|m| stand(track, &roofs, &found, (on(line - m), on(line)), 1.0)));
    let room = ((end - start) / 5.0).max(240.0);
    let mut from = start + 200.0;
    while found.len() < 6 && from < end {
        let mut views: Vec<(f64, f32, f64)> = (0..)
            .map(|k| from + k as f64 * 20.0)
            .take_while(|m| *m < end && *m < from + room * 0.8)
            .map(|m| {
                let (here, there) = (&nodes[on(m)], &nodes[on(m + 90.0)]);
                let side = if there.fwd.dot(here.right()) > 0.0 { -1.0 } else { 1.0 };
                (here.fwd.dot(there.fwd), side, m)
            })
            .collect();
        views.sort_by(|a, b| a.0.total_cmp(&b.0));
        let best = views.iter().find_map(|(_, side, m)| Some((stand(track, &roofs, &found, (on(*m), on(m + 60.0)), *side)?, *m)));
        from = best.map_or(from + room * 0.8, |(_, m)| m + room * 0.7);
        found.extend(best.map(|b| b.0));
    }
    found
}

/// A free place ahead of the driver at a node, on that side first.
fn stand(track: &Track, roofs: &[(usize, usize)], found: &[Site], (from, ahead): (usize, usize), side: f32) -> Option<Site> {
    let (node, ground) = (&track.nodes[from], &track.ground);
    let covered = |i: usize| roofs.iter().any(|(a, b)| (*a..=*b).contains(&i));
    if !node.road || node.up.y < 0.9 || node.fwd.y.abs() > 0.25 || covered(from) {
        return None;
    }
    let (eye, road) = (node.pos.as_vec3() + Vec3::Y * 2.4, track.nodes[ahead].pos.y as f32);
    let f = node.fwd.as_vec3().with_y(0.0).normalize();
    let r = f.cross(Vec3::Y);
    let places = [58.0f32, 68.0, 50.0, 78.0].into_iter().flat_map(|far| {
        [0.0f32, 14.0, 22.0, 28.0, 34.0, 42.0].into_iter().flat_map(move |out| [side, -side].map(|s| (far, out * s)))
    });
    for (far, out) in places {
        let p = eye + f * far + r * out;
        let face = (eye + f * 12.0 - p).with_y(0.0).normalize();
        let along = Vec3::Y.cross(face);
        let spots = [p - along * 7.5, p, p + along * 7.5];
        if spots.iter().any(|s| ground.away(s.x as f64, s.z as f64) < 8.0)
            || found.iter().any(|s| s.at.xz().distance(p.xz()) < 60.0)
        {
            continue;
        }
        let clear = track.nodes.iter().enumerate().step_by(2).all(|(i, n)| {
            // A cave is a hill around the road.
            let room = n.edge(0).max(n.edge(1)) as f32 + if covered(i) { 25.0 } else { 9.0 };
            let q = n.pos.as_vec3().xz();
            spots.iter().all(|s| s.xz().distance_squared(q) > room * room)
        });
        let foot = high(ground, p);
        let land = spots.iter().map(|s| high(ground, *s)).fold(0.0, f32::max);
        if !clear || land > road + 9.0 || foot < 0.0 && ground.land == Land::Volcano {
            continue;
        }
        let mut low = (road + 3.0).max(land + 4.0);
        let mut blocked = false;
        for t in &ground.things {
            let gap = beside(t.foot.as_vec3().xz(), spots[0].xz(), spots[2].xz()).1;
            if t.kind != Kind::Tree {
                blocked |= gap < t.radius as f32 + 2.5;
            } else if gap < 3.0 {
                // Over the tops of the wood.
                low = low.max((t.foot.y + t.tall) as f32 + 0.3);
            }
        }
        if blocked || low > road + 14.0 {
            continue;
        }
        let at = p.with_y(low + HALF.y);
        let hill = (1..20).any(|k| {
            let q = eye.lerp(at, k as f32 / 20.0);
            high(ground, q) > q.y - 0.4
        });
        let (mut trees, mut walls) = (0, 0);
        for t in &ground.things {
            let tree = t.kind == Kind::Tree;
            let (part, gap) = beside(t.foot.as_vec3().xz(), eye.xz(), at.xz());
            let wide = if tree { 1.6 } else { t.radius as f32 };
            if gap < wide && part < 0.95 && (t.foot.y + t.tall) as f32 > eye.y + (at.y - eye.y) * part {
                if tree {
                    trees += 1;
                } else {
                    walls += 1;
                }
            }
        }
        if !hill && trees < 2 && walls == 0 {
            return Some(Site { at, turn: Quat::from_rotation_y(face.x.atan2(face.z)), foot });
        }
    }
    None
}

/// Everything of the screens but the pictures.
pub fn build(shape: &mut Shape, track: &Track) {
    let steel = on(LinearRgba::rgb(0.36, 0.38, 0.40), Skin::Steel);
    let dark = on(LinearRgba::rgb(0.030, 0.034, 0.040), Skin::Painted);
    let grey = on(LinearRgba::rgb(0.10, 0.11, 0.12), Skin::Painted);
    let coral = on(rgb(0.90, 0.22, 0.14), Skin::Painted);
    let cream = on(rgb(0.90, 0.89, 0.85), Skin::Painted);
    let stone = on(LinearRgba::rgb(0.36, 0.35, 0.33), Skin::Concrete);
    for site in sites(track) {
        let place = Transform::from_translation(site.at).with_rotation(site.turn);
        let v = |x: f32, y: f32, z: f32| place * Vec3::new(x, y, z);
        let block = |shape: &mut Shape, at: [f32; 3], size: [f32; 3], color: LinearRgba| {
            shape.cuboid(place * Transform::from_translation(Vec3::from(at)), Vec3::from(size), color);
        };
        block(shape, [0.0, 0.0, -0.45], [14.5, 8.4, 0.7], dark);
        for s in [-1.0, 1.0] {
            block(shape, [0.0, 4.16 * s, -0.30], [14.9, 0.30, 0.9], grey);
            block(shape, [7.24 * s, 0.0, -0.30], [0.36, 8.02, 0.9], grey);
        }
        block(shape, [0.0, 4.62, -0.30], [14.9, 0.52, 0.34], coral);
        for k in 0..5 {
            block(shape, [-6.0 + k as f32 * 3.0, 4.62, -0.12], [0.9, 0.16, 0.06], cream);
        }

        // The ledge with its rail stays below the picture.
        block(shape, [0.0, -5.05, 0.45], [14.9, 0.10, 1.5], steel);
        block(shape, [0.0, -4.70, -0.45], [14.5, 0.80, 0.3], grey);
        shape.tube(v(-7.4, -4.18, 1.15), v(7.4, -4.18, 1.15), 0.035, steel);
        shape.tube(v(-7.4, -4.60, 1.15), v(7.4, -4.60, 1.15), 0.025, steel);
        for k in 0..7 {
            let x = -7.35 + k as f32 * 2.45;
            shape.tube(v(x, -5.05, 1.15), v(x, -4.18, 1.15), 0.035, steel);
            shape.tube(v(x, -5.10, 1.0), v(x, -5.75, -0.7), 0.045, steel);
        }
        for k in 0..6 {
            let head = Transform::from_xyz(-6.1 + k as f32 * 2.44, -4.72, 0.78).with_rotation(Quat::from_rotation_x(0.7));
            shape.cuboid(place * head, Vec3::new(0.62, 0.34, 0.26), dark);
            shape.cuboid(place * head * Transform::from_xyz(0.0, 0.0, -0.14), Vec3::new(0.52, 0.24, 0.03), cream);
        }

        // Cabinets, their doors and the cables on the back.
        for row in 0..3 {
            for k in 0..7 {
                let (x, y) = (-6.0 + k as f32 * 2.0, -2.65 + row as f32 * 2.65);
                block(shape, [x, y, -0.92], [1.86, 2.45, 0.26], if (k + row) % 2 == 0 { grey } else { dark });
                block(shape, [x, y + 0.75, -1.06], [1.3, 0.34, 0.04], steel);
                block(shape, [x + 0.72, y - 0.3, -1.07], [0.06, 0.36, 0.05], cream);
            }
        }
        for y in [-3.75, -1.32, 1.32, 3.75] {
            shape.tube(v(-7.1, y, -1.18), v(7.1, y, -1.18), 0.08, steel);
        }
        for x in [-5.0, 1.0, 3.05] {
            shape.tube(v(x, -4.6, -1.16), v(x, 3.4, -1.16), 0.035, dark);
        }

        let mut feet = [0.0; 2];
        for (foot, side) in feet.iter_mut().zip([-1.0f32, 1.0]) {
            let middle = v(4.4 * side, 0.0, -1.9);
            let land = high(&track.ground, middle).max(-9.0);
            let wet = land < 0.3;
            let base = if wet { 1.5 } else { land };
            *foot = base - site.at.y;
            let slab = Transform::from_translation(middle.with_y(base - 0.15)).with_rotation(site.turn);
            shape.cuboid(slab, Vec3::new(2.4, 0.9, 2.4), stone);
            if wet {
                for (x, z) in [(-0.8, -0.8), (0.8, -0.8), (0.8, 0.8), (-0.8, 0.8)] {
                    let top = slab * Vec3::new(x, 0.0, z);
                    shape.tube(top.with_y(land - 1.0), top, 0.26, stone);
                }
            }
            truss(shape, &place, 4.4 * side, *foot, steel);
            if !wet {
                let back = v(4.4 * side, 0.0, -5.8);
                shape.tube(back.with_y(high(&track.ground, back) - 0.5), v(4.4 * side, *foot * 0.35, -2.5), 0.08, steel);
            }
        }
        let under = -5.3;
        if site.at.y + under - site.foot.max(1.5) > 2.5 {
            shape.tube(v(-3.8, feet[0] + 0.6, -1.9), v(3.8, under, -1.9), 0.06, steel);
            shape.tube(v(3.8, feet[1] + 0.6, -1.9), v(-3.8, under, -1.9), 0.06, steel);
        }
    }
}

/// A leg of four pipes with a zigzag on every side, up to the top of the picture.
fn truss(shape: &mut Shape, place: &Transform, x: f32, foot: f32, color: LinearRgba) {
    let corners = [(-0.6, -2.5), (0.6, -2.5), (0.6, -1.3), (-0.6, -1.3)];
    let at = |k: usize, y: f32| *place * Vec3::new(x + corners[k % 4].0, y, corners[k % 4].1);
    let top = 3.9;
    let bays = ((top - foot) / 2.3).round().max(2.0) as usize;
    let level = |i: usize| foot + (top - foot) * i as f32 / bays as f32;
    for k in 0..4 {
        shape.tube(at(k, foot), at(k, top), 0.085, color);
        for i in 0..bays {
            let (low, up) = if (i + k) % 2 == 0 { (k, k + 1) } else { (k + 1, k) };
            shape.tube(at(low, level(i)), at(up, level(i + 1)), 0.04, color);
            shape.tube(at(k, level(i + 1)), at(k + 1, level(i + 1)), 0.04, color);
        }
    }
}

#[derive(Component)]
struct Picture;

#[derive(Resource)]
struct Wall {
    led: Handle<Led>,
    mesh: Handle<Mesh>,
    /// The track these are for.
    track: String,
    sites: Vec<Site>,
    roofs: Vec<(usize, usize)>,
    live: f32,
    /// Pictures since the camera began, and whether there is one this frame.
    made: u32,
    on: bool,
}

/// The camera that films for the screens.
#[derive(Component, Default)]
struct Tv {
    shot: Option<Shot>,
    /// Seconds of this shot so far, and how long it gets.
    age: f32,
    long: f32,
    count: u64,
    starts: u32,
    /// Where the car was a frame ago, and the way it goes, with some lag.
    was: Vec3,
    way: Vec3,
}

#[derive(Clone, Copy)]
enum Shot {
    /// It stands there and turns.
    Stands(Vec3),
    /// It flies along behind or ahead of the car, on that side.
    Behind(f32),
    Ahead(f32),
}

/// The words on the picture.
#[derive(Component, Clone, Copy, PartialEq)]
enum Word {
    Live,
    Clock,
    Gap,
    Title,
    Medal,
    Time,
}

#[derive(Component, Clone, Copy)]
enum Panel {
    Dot,
    Gap,
    Wipe,
    Inside,
}

type Words = (Text, TextFont, TextColor, TextLayout, TextShadow);

/// Sizes are a share of the picture, because the scale of the other text follows the window.
fn sized(mut words: Words, share: f32) -> Words {
    words.1.font_size = FontSize::Vh(share);
    words.4.color = Color::NONE;
    words
}

fn set_up(
    mut commands: Commands,
    fonts: Res<Fonts>,
    mut images: ResMut<Assets<Image>>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut leds: ResMut<Assets<Led>>,
) {
    let mut image = Image::new_target_texture(DOTS.x, DOTS.y, TextureFormat::Rgba8UnormSrgb, None);
    image.sampler = ImageSampler::linear();
    let picture = images.add(image);
    let mut shape = Shape::default();
    let corner = |x: f32, y: f32| Vec3::new(x * HALF.x, y * HALF.y, 0.0);
    shape.smooth_quad(
        [corner(-1.0, -1.0), corner(1.0, -1.0), corner(1.0, 1.0), corner(-1.0, 1.0)],
        [Vec3::Z; 4],
        [Vec2::new(0.0, 1.0), Vec2::ONE, Vec2::new(1.0, 0.0), Vec2::ZERO],
        LinearRgba::WHITE,
    );
    commands.insert_resource(Wall {
        led: leds.add(Led { look: Vec4::new(0.0, 1.5, 0.0, 0.0), picture: picture.clone() }),
        mesh: meshes.add(shape.mesh()),
        track: String::new(),
        sites: Vec::new(),
        roofs: Vec::new(),
        live: 0.0,
        made: 0,
        on: false,
    });
    let tv = commands
        .spawn((
            Tv::default(),
            RenderLayers::from_layers(&[0, 1]),
            Camera {
                order: -1,
                is_active: false,
                msaa_writeback: MsaaWriteback::Off,
                clear_color: ClearColorConfig::Custom(Color::BLACK),
                ..default()
            },
            RenderTarget::Image(picture.into()),
            Camera3d::default(),
            NoIndirectDrawing,
            Projection::Perspective(PerspectiveProjection { near: 0.2, far: 220.0, ..default() }),
            Hdr,
            Msaa::Off,
            Tonemapping::TonyMcMapface,
            Exposure { ev100: 10.9 },
            Transform::default(),
        ))
        .id();

    let corner = |left: Val, right: Val, top: Val, bottom: Val| Node {
        position_type: PositionType::Absolute,
        left,
        right,
        top,
        bottom,
        align_items: AlignItems::Center,
        column_gap: vh(3.0),
        padding: UiRect::axes(vh(3.5), vh(1.0)),
        ..default()
    };
    commands.spawn((UiTargetCamera(tv), corner(vh(5.0), auto(), vh(5.0), auto()), BackgroundColor(night(0.7)))).with_children(|p| {
        p.spawn((
            Panel::Dot,
            Node { width: vh(6.0), height: vh(6.0), border_radius: BorderRadius::MAX, ..default() },
            BackgroundColor(Color::NONE),
        ));
        p.spawn((Word::Live, sized(fonts.strong("LIVE", 0.0, INK), 10.0)));
    });
    commands
        .spawn((UiTargetCamera(tv), corner(vh(5.0), auto(), auto(), vh(5.0)), BackgroundColor(night(0.7))))
        .with_children(|p| {
            p.spawn((Word::Clock, sized(fonts.number("0.000", 0.0, INK), 16.0)));
        });
    commands
        .spawn((UiTargetCamera(tv), Panel::Gap, corner(auto(), vh(5.0), auto(), vh(5.0)), BackgroundColor(Color::NONE)))
        .with_children(|p| {
            p.spawn((Word::Gap, sized(fonts.number("", 0.0, INK), 16.0)));
        });
    commands
        .spawn((
            UiTargetCamera(tv),
            Panel::Wipe,
            Node {
                position_type: PositionType::Absolute,
                top: percent(24),
                width: percent(0),
                height: percent(50),
                overflow: Overflow::clip(),
                ..default()
            },
            BackgroundColor(Color::NONE),
            ZIndex(1),
        ))
        .with_children(|p| {
            p.spawn((
                Panel::Inside,
                Node {
                    position_type: PositionType::Absolute,
                    left: vw(0.0),
                    width: vw(100.0),
                    height: percent(100),
                    flex_direction: FlexDirection::Column,
                    align_items: AlignItems::Center,
                    justify_content: JustifyContent::Center,
                    ..default()
                },
                BackgroundColor(Color::NONE),
            ))
            .with_children(|p| {
                p.spawn(Node { column_gap: vh(6.0), ..default() }).with_children(|p| {
                    p.spawn((Word::Title, sized(fonts.strong("", 0.0, INK), 12.0)));
                    p.spawn((Word::Medal, sized(fonts.strong("", 0.0, INK), 12.0)));
                });
                p.spawn((Word::Time, sized(fonts.number("", 0.0, INK), 27.0)));
            });
        });
}

/// Puts the pictures into the frames of the track in view.
fn hang(
    mut commands: Commands,
    now: Res<Now>,
    drive: Option<Res<Drive>>,
    library: Res<Library>,
    mut wall: ResMut<Wall>,
    old: Query<Entity, With<Picture>>,
    // The track that a thread looks at.
    mut work: Local<Option<(String, JoinHandle<(Vec<Site>, Vec<(usize, usize)>)>)>>,
    shot: Option<Res<crate::shot::Shot>>,
) {
    if wall.track == now.track {
        return;
    }
    let Some(entry) = drive.and_then(|d| library.entries[d.index].as_ref()).filter(|e| e.track.id == now.track) else { return };
    if work.as_ref().is_none_or(|w| w.0 != now.track) {
        for e in &old {
            commands.entity(e).despawn();
        }
        wall.track.clear();
        wall.sites.clear();
        let track = entry.track.clone();
        *work = Some((now.track.clone(), crate::threads::spawn(move || (sites(&track), covers(&track)))));
    }
    let Some((_, found)) = work.take_if(|w| w.1.is_finished() || shot.is_some_and(|s| s.waits())) else { return };
    (wall.sites, wall.roofs) = found.join().expect("every track can be looked at");
    wall.track = now.track.clone();
    for site in &wall.sites {
        commands.spawn((
            Picture,
            Mesh3d(wall.mesh.clone()),
            MeshMaterial3d(wall.led.clone()),
            Transform::from_translation(site.at).with_rotation(site.turn),
            RenderLayers::layer(LAYER),
            NotShadowCaster,
        ));
    }
}

fn tint(mut commands: Commands, now: Res<Now>, tv: Query<(Entity, Ref<Tv>)>) {
    for (e, tv) in &tv {
        if (now.is_changed() || tv.is_added()) && !now.track.is_empty() {
            commands.entity(e).insert(now.eyes());
        }
    }
}

fn film(
    time: Res<Time>,
    screen: Res<State<Screen>>,
    now: Res<Now>,
    drive: Option<Res<Drive>>,
    library: Res<Library>,
    settings: Res<Settings>,
    seats: Query<(&Seat, &Seen)>,
    eyes: Query<(&Eye, &Transform), Without<Tv>>,
    mut wall: ResMut<Wall>,
    mut leds: ResMut<Assets<Led>>,
    tv: Single<(&mut Tv, &mut Camera, &mut Transform, &mut Projection)>,
    mut frame: Local<u32>,
) {
    let dt = time.delta_secs();
    *frame = frame.wrapping_add(1);
    let (mut tv, mut camera, mut transform, mut projection) = tv.into_inner();
    let entry = drive.and_then(|d| library.entries[d.index].as_ref()).filter(|e| e.track.id == wall.track);
    let car = seats.single().ok().filter(|_| matches!(screen.get(), Screen::Race | Screen::Replay)).zip(entry);
    let near = settings.graphics().far >= 2
        && car.is_some()
        && eyes.iter().find(|(e, _)| e.0 == 0).is_some_and(|(_, eye)| {
            wall.sites.iter().any(|s| {
                let to = s.at - eye.translation;
                to.length() < REACH && to.dot(*eye.forward()) > 0.0 && to.dot(s.turn * Vec3::Z) < 0.0
            })
        });
    let step = if near && wall.made >= WARM { dt * 3.0 } else { -dt * 4.0 };
    wall.live = if car.is_some() { (wall.live + step).clamp(0.0, 1.0) } else { 0.0 };
    // It films on until the last of the picture is wiped away.
    let filming = near || wall.live > 0.0;
    wall.on = filming && *frame % EVERY == 0;
    wall.made = if filming { wall.made.saturating_add(wall.on as u32) } else { 0 };
    if camera.is_active != wall.on {
        camera.is_active = wall.on;
    }

    // Sun on the wall needs more light against it than the dark.
    let look = Vec4::new(wall.live, (1.85 - 0.13 * now.lamps).clamp(0.9, 1.65), 0.0, 0.0);
    if leds.get(&wall.led).is_some_and(|l| l.look != look)
        && let Some(mut led) = leds.get_mut(&wall.led)
    {
        led.look = look;
    }

    let Some(((seat, seen), entry)) = car.filter(|_| filming) else {
        tv.shot = None;
        return;
    };
    let track = &*entry.track;
    let way = if seen.speed > 4.0 { seen.vel / seen.speed } else { seen.rot * Vec3::NEG_Z };
    let jumped = tv.shot.is_none() || tv.starts != seat.starts || seen.pos.distance(tv.was) > 30.0;
    tv.way = if jumped { way } else { tv.way.lerp(way, 1.0 - (-6.0 * dt).exp()).normalize_or(way) };
    tv.starts = seat.starts;
    tv.was = seen.pos;
    tv.age += dt;
    let lost = match tv.shot {
        Some(Shot::Stands(p)) => tv.age > 0.8 && (p.distance(seen.pos) > 150.0 || !sees(&track.ground, p, seen.pos + Vec3::Y)),
        _ => false,
    };
    if jumped || lost || tv.age > tv.long {
        tv.count += 1;
        let mut dice = fastrand::Rng::with_seed(tv.count);
        tv.age = 0.0;
        tv.long = 3.0 + dice.f32();
        tv.shot = Some(cut(track, &wall.roofs, seen, tv.count, &mut dice));
    }
    let Some(shot) = tv.shot else { return };
    let right = tv.way.cross(Vec3::Y).normalize_or(Vec3::X);
    let (mut eye, fov) = match shot {
        Shot::Stands(p) => (p, (5.0 / p.distance(seen.pos).max(1.0)).atan().to_degrees() * 2.0),
        Shot::Behind(side) => (seen.pos - tv.way * (9.5 - tv.age * 0.6) + right * side * (2.6 + tv.age * 0.9) + Vec3::Y * 3.3, 52.0),
        Shot::Ahead(side) => (seen.pos + tv.way * (8.6 - tv.age * 0.4) + right * side * (3.4 - tv.age * 1.1) + Vec3::Y * 1.5, 46.0),
    };
    eye.y = eye.y.max(high(&track.ground, eye) + 0.9).max(1.2);
    *transform = Transform::from_translation(eye).looking_at(seen.pos + Vec3::Y * 0.5, Vec3::Y);
    if let Projection::Perspective(p) = &mut *projection {
        p.fov = fov.clamp(10.0, 55.0).to_radians();
    }
}

/// The next place to film from: low beside the road, a drone behind, high beside the road, a drone ahead.
fn cut(track: &Track, roofs: &[(usize, usize)], seen: &Seen, count: u64, dice: &mut fastrand::Rng) -> Shot {
    let side = if dice.bool() { 1.0 } else { -1.0 };
    match count % 4 {
        1 => return Shot::Behind(side),
        3 => return Shot::Ahead(side),
        _ => {}
    }
    let car = seen.pos.as_dvec3();
    let nodes = &track.nodes;
    let near = (0..nodes.len()).min_by(|a, b| nodes[*a].pos.distance_squared(car).total_cmp(&nodes[*b].pos.distance_squared(car))).unwrap_or(0);
    let ahead = (seen.speed as f64 * 1.5).clamp(12.0, 95.0);
    let there = (near..nodes.len()).find(|i| nodes[*i].pos.distance(car) > ahead).unwrap_or(near);
    let node = &nodes[there];
    if node.up.y < 0.7 || roofs.iter().any(|(a, b)| *a <= there + 8 && there <= b + 8) {
        return Shot::Behind(side);
    }
    let (out, up) = if count % 4 == 0 { (3.5, 1.5 + dice.f32() * 1.5) } else { (11.0, 9.0 + dice.f32() * 5.0) };
    let right = node.right().as_vec3().with_y(0.0).normalize_or(Vec3::X);
    let spot = [side, -side].into_iter().find_map(|side| {
        let mut p = node.pos.as_vec3() + right * side * (node.edge((side > 0.0) as usize) as f32 + out) + Vec3::Y * up;
        p.y = p.y.max(high(&track.ground, p) + 1.2).max(1.4);
        let road = node.pos.as_vec3() + Vec3::Y;
        (sees(&track.ground, p, seen.pos + Vec3::Y) && sees(&track.ground, p, road)).then_some(p)
    });
    spot.map_or(Shot::Behind(side), Shot::Stands)
}

/// Whether no land is between these two.
fn sees(ground: &Ground, a: Vec3, b: Vec3) -> bool {
    (1..14).all(|k| {
        let q = a.lerp(b, k as f32 / 14.0);
        q.y > high(ground, q) + 0.1
    })
}

/// What the screens tell about the run.
#[derive(Default)]
struct News {
    starts: u32,
    /// Seconds since something happened. Nothing did when there is no title.
    age: f32,
    title: String,
    medal: String,
    time: String,
    good: bool,
    finish: bool,
    gap: Option<i64>,
}

/// Seconds a message stays, and how long it takes to come and go.
const STAYS: f32 = 3.0;
const WIPE: f32 = 0.28;

fn tell(
    time: Res<Time>,
    screen: Res<State<Screen>>,
    drive: Option<Res<Drive>>,
    library: Res<Library>,
    seats: Query<&Seat>,
    wall: Res<Wall>,
    mut happened: MessageReader<Happened>,
    mut news: Local<News>,
    mut words: Query<(&Word, &mut Text, &mut TextColor)>,
    mut panels: Query<(&Panel, &mut Node, &mut BackgroundColor)>,
) {
    let (Some(drive), Ok(seat)) = (drive, seats.single()) else {
        happened.clear();
        return;
    };
    let race = *screen.get() == Screen::Race;
    if news.starts != seat.starts || !seat.race.started {
        *news = News { starts: seat.starts, ..default() };
    }
    news.age += time.delta_secs();
    for Happened(_, event) in happened.read() {
        match *event {
            Event::Checkpoint(i, at) => {
                let before = measure(&drive, &library).filter(|_| race).and_then(|g| g.trace.splits.get(i).copied());
                let gap = before.map(|b| at as i64 - b as i64);
                *news = News {
                    starts: seat.starts,
                    title: format!("CHECKPOINT {}", i + 1),
                    time: clock(at),
                    good: gap.is_none_or(|g| g <= 0),
                    gap,
                    ..default()
                };
            }
            Event::Finish(at) => {
                *news = News { starts: seat.starts, title: "FINISH".into(), time: clock(at), finish: true, gap: news.gap, ..default() };
            }
            _ => {}
        }
    }
    if let Some(outcome) = drive.outcome.as_ref().filter(|_| race && news.finish) {
        news.good = outcome.delta.is_none_or(|d| d < 0);
        news.title = String::from(if news.good { "NEW BEST" } else { "FINISH" });
        news.medal = outcome.medal.map_or(String::new(), |m| format!("{m:?}").to_uppercase());
    }
    if !wall.on {
        return;
    }

    let (gap, ink) = news.gap.map_or((String::new(), INK), |g| (format!("{:+.2}", g as f32 / 1000.0), if g <= 0 { FASTER } else { SLOWER }));
    for (word, mut text, mut color) in &mut words {
        let want = match word {
            Word::Live => String::from(if race { "LIVE" } else { "REPLAY" }),
            Word::Clock => clock(seat.race.finished.unwrap_or(seat.race.time())),
            Word::Gap => gap.clone(),
            Word::Title => news.title.clone(),
            Word::Medal => news.medal.clone(),
            Word::Time => news.time.clone(),
        };
        text.set_if_neq(Text(want));
        color.set_if_neq(TextColor(if *word == Word::Gap { ink } else { INK }));
    }
    let shown = !news.title.is_empty();
    let come = if shown { ease(news.age / WIPE) } else { 0.0 };
    let gone = if shown { ease((news.age - STAYS + WIPE) / WIPE) } else { 1.0 };
    for (panel, mut node, mut back) in &mut panels {
        let color = match panel {
            Panel::Dot => Color::srgba(1.0, 0.12, 0.10, 0.65 + 0.35 * (time.elapsed_secs() * TAU * 0.8).sin()),
            Panel::Gap if !gap.is_empty() => night(0.7),
            Panel::Wipe if news.good => Color::srgb(0.05, 0.52, 0.52),
            Panel::Wipe => Color::srgb(0.90, 0.22, 0.14),
            _ => Color::NONE,
        };
        back.set_if_neq(BackgroundColor(color));
        let mut want = node.clone();
        match panel {
            // Comes in from the left and leaves to the right. The words stand still.
            Panel::Wipe => {
                want.left = percent(gone * 100.0);
                want.width = percent((come - gone).max(0.0) * 100.0);
            }
            Panel::Inside => want.left = vw(-gone * 100.0),
            _ => {}
        }
        node.set_if_neq(want);
    }
}

fn ease(t: f32) -> f32 {
    let t = 1.0 - t.clamp(0.0, 1.0);
    1.0 - t * t * t
}
