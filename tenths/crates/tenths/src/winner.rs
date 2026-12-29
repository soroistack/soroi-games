//! The end of an evening: one stage for everybody, the others are called from the back, then the winner drops in.

mod stage;

use std::f32::consts::PI;

use bevy::camera::visibility::{NoFrustumCulling, RenderLayers};
use bevy::camera::{Exposure, Hdr, MsaaWriteback};
use bevy::light::NotShadowCaster;
use bevy::post_process::bloom::Bloom;
use bevy::post_process::effect_stack::Vignette;
use bevy::prelude::*;
use bevy::render::render_resource::TextureUsages;
use bevy::render::view::{ColorGrading, NoIndirectDrawing, Tonemapping};
use tenths_sim::car::RIDE;
use tenths_sim::track::Track;

use crate::camera::Eye;
use crate::car_model::HUB;
use crate::car_view::{Coated, Kit, PAINT, Stance, assemble};
use crate::game::Screen;
use crate::garage::Garage;
use crate::hud::{DIM, Fonts, INK, Pop, dot, keys, night};
use crate::library::Library;
use crate::noise::smoothstep;
use crate::parts::Holds;
use crate::party::{PLAYERS, Party, Phase, place};
use crate::scenery::covers;
use crate::shape::Shape;
use crate::sound::Loud;
use crate::synth::{Kind, Strike};
use crate::wear::Wear;
use crate::world::Now;

/// When the second, the third and the fourth land on their steps.
const CALLS: [f32; 3] = [2.9, 2.2, 1.5];
/// The drum roll starts here.
pub const DRUM: f32 = 3.6;
/// The winner lands on the top step.
pub const WIN: f32 = 4.9;
/// The keys show from here on.
const HINT: f32 = 6.0;
/// Seconds between two rockets while the cheer is loud, and how long that is.
const ROCKETS: f32 = 0.42;
const LOUD: f32 = 12.0;

pub struct WinnerPlugin;

impl Plugin for WinnerPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(
            Update,
            (
                close.run_if(not(on).and_then(resource_exists::<Show>)),
                open.run_if(on.and_then(not(resource_exists::<Show>))),
                (film, drop_in, light, throw, call, name_steps, sounds).chain().run_if(resource_exists::<Show>),
            )
                .chain(),
        );
    }
}

fn on(screen: Res<State<Screen>>, party: Res<Party>, now: Option<Res<Now>>, library: Res<Library>) -> bool {
    *screen.get() == Screen::Party
        && party.phase == Phase::Results
        && party.finale
        && party.players.iter().any(Option::is_some)
        && now.is_some_and(|n| !n.track.is_empty())
        && library.current().is_some()
}

/// Somebody on the stage.
struct Star {
    player: usize,
    name: String,
    points: u32,
    /// 0 is a winner. Who has the same points has the same rank.
    rank: usize,
    /// The middle of the top of the step, in metres of the stage.
    at: Vec3,
    /// When the car lands.
    lands: f32,
    glow: Handle<StandardMaterial>,
}

/// The winner show while it runs.
#[derive(Resource)]
pub struct Show {
    /// Seconds since it began.
    pub time: f32,
    /// When a car lands for a call, from the last one to the second.
    pub calls: Vec<f32>,
    frame: Transform,
    stars: Vec<Star>,
    /// Where the ground is below the camera, so it never goes into a hill.
    floor: f32,
    eye: Vec3,
    target: Vec3,
    aim: Vec3,
    /// Which words are up.
    said: usize,
    lines: Handle<StandardMaterial>,
    ring: Handle<StandardMaterial>,
    beams: Handle<StandardMaterial>,
    scraps: Vec<Scrap>,
    rocket: f32,
    due: f32,
}

impl Show {
    fn winners(&self) -> impl Iterator<Item = &Star> {
        self.stars.iter().filter(|s| s.rank == 0)
    }

    fn since(&self, at: f32) -> f32 {
        self.time - at
    }
}

/// A bit of paper, or a spark of a rocket.
struct Scrap {
    pos: Vec3,
    vel: Vec3,
    axis: Vec3,
    turn: f32,
    age: f32,
    life: f32,
    size: f32,
    color: LinearRgba,
    spark: bool,
}

/// Goes with the show.
#[derive(Component)]
struct Prop;

#[derive(Component)]
struct Film;

#[derive(Component)]
struct Car(usize);

#[derive(Component)]
struct Crown(usize);

#[derive(Component)]
struct Beam(usize);

/// The light behind each car, in the colour of its player.
#[derive(Component)]
struct Rim(usize);

/// The spot that follows who is called.
#[derive(Component)]
struct Follow;

#[derive(Component)]
struct Paper;

#[derive(Component)]
struct Caption;

#[derive(Component)]
struct Hint;

#[derive(Component)]
struct StepName(usize);

fn tone(player: usize) -> LinearRgba {
    PLAYERS[player].to_linear()
}

/// Over the road a bit after the start line, where it is level and has no roof. The people look the way the cars go.
fn site(track: &Track) -> Transform {
    let nodes = &track.nodes;
    let roofs = covers(track);
    let level = |i: usize| nodes[i.saturating_sub(18)..(i + 8).min(nodes.len())].iter().all(|n| n.up.y > 0.93 && n.yard.is_none());
    let free = |i: usize| !roofs.iter().any(|r| (r.0.saturating_sub(12)..r.1 + 12).contains(&i));
    let mut way = 0.0;
    let mut spot = track.start.node;
    for i in track.start.node + 1..nodes.len() {
        way += nodes[i].pos.distance(nodes[i - 1].pos);
        if way > 34.0 {
            if spot == track.start.node {
                spot = i;
            }
            if level(i) && free(i) {
                spot = i;
                break;
            }
        }
        if way > 260.0 {
            break;
        }
    }
    let node = &nodes[spot];
    let fwd = node.fwd.as_vec3().with_y(0.0).normalize_or(Vec3::NEG_Z);
    let frame = Transform::from_translation(node.pos.as_vec3()).looking_to(fwd, Vec3::Y);
    // Above the walls of the road and the ground at the corners.
    let mut high = frame.translation.y + 1.3;
    for x in [-stage::WIDE, 0.0, stage::WIDE] {
        for z in [stage::BACK, 0.0, stage::FRONT] {
            let p = frame * Vec3::new(x, 0.0, z);
            high = high.max(track.ground.high(p.x as f64, p.z as f64) as f32 + 0.6);
        }
    }
    frame.with_translation(frame.translation.with_y(high.min(frame.translation.y + 7.0)))
}

fn open(
    mut commands: Commands,
    (party, garage, library, now): (Res<Party>, Res<Garage>, Res<Library>, Res<Now>),
    fonts: Res<Fonts>,
    pads: Query<&Gamepad>,
    (mut kit, mut meshes, mut coated): (ResMut<Kit>, ResMut<Assets<Mesh>>, ResMut<Assets<Coated>>),
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    let Some(entry) = library.current() else { return };
    let frame = site(&entry.track);
    let mut ranking: Vec<(usize, u32)> = party.players.iter().enumerate().filter_map(|(i, p)| Some((i, p.as_ref()?.points))).collect();
    ranking.sort_by_key(|r| std::cmp::Reverse(r.1));
    let lamp = |materials: &mut Assets<StandardMaterial>| {
        materials.add(StandardMaterial { base_color: Color::BLACK, unlit: true, cull_mode: None, ..default() })
    };
    let stars: Vec<Star> = ranking
        .iter()
        .enumerate()
        .map(|(n, &(player, points))| {
            let rank = ranking.iter().position(|r| r.1 == points).unwrap_or(n);
            Star {
                player,
                name: party.players[player].as_ref().map_or(String::new(), |p| p.name.clone()),
                points,
                rank,
                at: Vec3::new(stage::PLACES[n], stage::HIGH[rank], 0.0),
                lands: if rank == 0 { WIN } else { CALLS[n - 1] },
                glow: lamp(&mut materials),
            }
        })
        .collect();

    let (lines, ring) = (lamp(&mut materials), lamp(&mut materials));
    let beams = materials.add(StandardMaterial { base_color: Color::NONE, unlit: true, cull_mode: None, alpha_mode: AlphaMode::Add, ..default() });
    let paper = materials.add(StandardMaterial { unlit: true, cull_mode: None, alpha_mode: AlphaMode::Blend, ..default() });
    let stone = materials.add(StandardMaterial { perceptual_roughness: 0.34, reflectance: 0.55, ..default() });
    let gold = materials.add(StandardMaterial {
        base_color: Color::srgb(1.0, 0.78, 0.34),
        metallic: 1.0,
        perceptual_roughness: 0.20,
        emissive: LinearRgba::rgb(0.42, 0.22, 0.03),
        cull_mode: None,
        double_sided: true,
        ..default()
    });
    let steps: Vec<(f32, f32)> = stars.iter().map(|s| (s.at.x, s.at.y)).collect();
    commands.spawn((Prop, Mesh3d(meshes.add(stage::solid(&steps).mesh())), MeshMaterial3d(stone), frame));
    commands.spawn((Prop, Mesh3d(meshes.add(stage::lines().mesh())), MeshMaterial3d(lines.clone()), frame, NotShadowCaster));
    commands.spawn((Prop, Mesh3d(meshes.add(stage::ring().mesh())), MeshMaterial3d(ring.clone()), frame, NotShadowCaster));
    let beam = meshes.add(stage::beam().mesh());
    for i in 0..8 {
        commands.spawn((Prop, Beam(i), Mesh3d(beam.clone()), MeshMaterial3d(beams.clone()), frame, NotShadowCaster));
    }
    let crown = meshes.add(stage::crown().mesh());
    for (i, star) in stars.iter().enumerate() {
        commands.spawn((Prop, Mesh3d(meshes.add(stage::edges(star.at.x, star.at.y).mesh())), MeshMaterial3d(star.glow.clone()), frame, NotShadowCaster));
        commands.spawn((
            Prop,
            Rim(i),
            PointLight { color: PLAYERS[star.player], intensity: 0.0, range: 11.0, radius: 0.3, ..default() },
            Transform::from_translation(frame * (star.at + Vec3::new(0.0, 3.1, -2.9))),
        ));
        if star.rank == 0 {
            commands.spawn((Prop, Crown(i), Mesh3d(crown.clone()), MeshMaterial3d(gold.clone()), frame, Visibility::Hidden));
        }
        let (design, livery) = party.look(star.player, &garage);
        let root = commands.spawn((Prop, Car(i), frame, Visibility::Hidden)).id();
        let mut stance = Stance::new(design, livery, Some(PAINT[star.player]));
        stance.wear = Wear::default();
        stance.head = 2.5 + now.lamps;
        assemble(&mut commands, root, stance, 20 + i, 0, (&mut kit, &mut meshes, &mut coated), |_| {});
    }
    commands.spawn((
        Prop,
        Follow,
        SpotLight { color: Color::srgb(1.0, 0.95, 0.88), intensity: 0.0, range: 60.0, inner_angle: 0.17, outer_angle: 0.27, shadow_maps_enabled: true, ..default() },
        frame,
    ));
    let power = power(&now);
    commands.spawn((
        Prop,
        SpotLight { color: Color::srgb(0.80, 0.88, 1.0), intensity: 4.5e6 * power, range: 60.0, inner_angle: 0.35, outer_angle: 0.75, ..default() },
        Transform::from_translation(frame * Vec3::new(7.0, 9.0, 17.0)).looking_at(frame * Vec3::new(0.0, 1.5, 0.0), Vec3::Y),
    ));
    commands.spawn((Prop, Paper, Mesh3d(meshes.add(leaves(&[], frame.translation).mesh())), MeshMaterial3d(paper), NoFrustumCulling, NotShadowCaster));

    let camera = commands
        .spawn((
            (Prop, Film),
            Camera { order: 5, msaa_writeback: MsaaWriteback::Off, ..default() },
            Camera3d { depth_texture_usages: (TextureUsages::RENDER_ATTACHMENT | TextureUsages::TEXTURE_BINDING).into(), ..default() },
            NoIndirectDrawing,
            Projection::Perspective(PerspectiveProjection { near: 0.2, far: 5000.0, fov: 45f32.to_radians(), ..default() }),
            Hdr,
            Msaa::Sample4,
            Tonemapping::TonyMcMapface,
            Exposure { ev100: 10.9 },
            Bloom { intensity: 0.14, ..Bloom::NATURAL },
            Vignette { intensity: 0.34, radius: 0.85, smoothness: 1.6, ..default() },
            RenderLayers::layer(0),
            now.eyes(),
            frame,
        ))
        .id();
    let whole = Node { position_type: PositionType::Absolute, width: percent(100), flex_direction: FlexDirection::Column, align_items: AlignItems::Center, ..default() };
    commands.spawn((
        Prop,
        UiTargetCamera(camera),
        Node { bottom: px(0), height: percent(38), ..whole.clone() },
        BackgroundGradient::from(LinearGradient::to_bottom(vec![ColorStop::percent(night(0.0), 0), ColorStop::percent(night(0.86), 78)])),
    ));
    for (i, star) in stars.iter().enumerate() {
        commands
            .spawn((
                Prop,
                StepName(i),
                UiTargetCamera(camera),
                Node { position_type: PositionType::Absolute, column_gap: px(12), align_items: AlignItems::Baseline, ..default() },
                Visibility::Hidden,
            ))
            .with_children(|p| {
                p.spawn(fonts.strong(&star.name, 25.0, INK));
                p.spawn(fonts.number(star.points.to_string(), 23.0, DIM));
            });
    }
    commands.spawn((Prop, Caption, UiTargetCamera(camera), Node { bottom: px(66), ..whole.clone() }));
    let holds = Holds::of(&pads);
    commands
        .spawn((Prop, Hint, UiTargetCamera(camera), Node { bottom: px(26), ..whole }, Visibility::Hidden))
        .with_children(|p| keys(p, &fonts, &[(holds.name("Enter", "A"), "play again"), (holds.name("Esc", "Start"), "players")]));

    let start = Vec3::new(-15.0, 0.9, 12.0);
    let below = frame * start;
    commands.insert_resource(Show {
        time: 0.0,
        calls: stars.iter().rev().filter(|s| s.rank > 0).map(|s| s.lands).collect(),
        frame,
        stars,
        floor: entry.track.ground.high(below.x as f64, below.z as f64) as f32,
        eye: start,
        target: Vec3::new(4.0, 2.2, -2.0),
        aim: Vec3::ZERO,
        said: 0,
        lines,
        ring,
        beams,
        scraps: Vec::new(),
        rocket: WIN + 0.25,
        due: 0.0,
    });
}

fn close(mut commands: Commands, props: Query<Entity, With<Prop>>, mut eyes: Query<&mut Camera, With<Eye>>) {
    for e in &props {
        commands.entity(e).despawn();
    }
    for mut camera in &mut eyes {
        camera.is_active = true;
    }
    commands.remove_resource::<Show>();
}

/// How strong the lamps of the stage must be against the light of the day.
fn power(now: &Now) -> f32 {
    1.0 - 0.62 * smoothstep(2.0, 6.0, now.lamps)
}

/// One camera takes the place of all the others.
fn film(
    time: Res<Time>,
    now: Res<Now>,
    library: Res<Library>,
    mut show: ResMut<Show>,
    mut eyes: Query<&mut Camera, With<Eye>>,
    film: Single<(&mut Transform, &mut ColorGrading), With<Film>>,
) {
    for mut camera in &mut eyes {
        if camera.is_active {
            camera.is_active = false;
        }
    }
    let show = &mut *show;
    // The first frame after the race can take long.
    let dt = time.delta_secs().min(0.05);
    show.time += dt;
    let t = show.time;
    let middle = if show.stars.len() > 3 { 1.6 } else { 0.0 };
    let called = show.stars.iter().filter(|s| s.rank > 0 && s.lands - 0.3 <= t).last();
    if t < CALLS[2] {
        let k = smoothstep(0.0, CALLS[2], t);
        show.eye = Vec3::new(-15.0, 0.9, 12.0).lerp(Vec3::new(middle - 5.0, 1.7, 18.0), k);
        show.target = Vec3::new(4.0, 2.2, -2.0).lerp(Vec3::new(middle, 2.6, 0.0), k);
    } else {
        let (eye, target, quick) = if t < DRUM {
            let (at, high) = called.map_or((middle, 1.0), |s| (s.at.x, s.at.y));
            (Vec3::new(middle + at * 0.25 - 1.5, 2.1, 17.0), Vec3::new(middle * 0.5 + at * 0.45, high * 0.4 + 1.9, 0.0), 3.0)
        } else if t < WIN {
            (Vec3::new(-0.8, 1.5, 13.0), Vec3::new(0.0, 3.4, 0.0), 1.8)
        } else {
            let turn = (show.since(WIN) * 0.17).sin() * 0.52;
            let far = 14.0 + middle * 1.2 + 2.6 * smoothstep(0.0, 7.0, show.since(WIN));
            (Vec3::new(turn.sin() * far, 2.9 + 0.5 * turn, turn.cos() * far), Vec3::new(middle * 0.8, 2.35, 0.0), 1.7)
        };
        let ease = 1.0 - (-quick * dt).exp();
        show.eye = show.eye.lerp(eye, ease);
        show.target = show.target.lerp(target, ease);
    }
    let landed = show.stars.iter().map(|s| show.since(s.lands)).filter(|t| *t >= 0.0).min_by(f32::total_cmp);
    let hit = landed.map_or(0.0, |t| (-7.0 * t).exp()) * if t >= WIN { 0.016 } else { 0.006 };
    let (mut transform, mut grading) = film.into_inner();
    let mut eye = show.frame * show.eye;
    if let Some(entry) = library.current() {
        let ground = entry.track.ground.high(eye.x as f64, eye.z as f64) as f32;
        show.floor += (ground - show.floor) * (1.0 - (-6.0 * dt).exp());
        eye.y = eye.y.max(ground.max(show.floor) + 0.8);
    }
    *transform = Transform::from_translation(eye).looking_at(show.frame * show.target, Vec3::Y);
    transform.rotate_local_x((t * 71.0).sin() * hit);
    transform.rotate_local_z((t * 53.0).sin() * hit * 0.6);
    // By day the world goes darker, so the lamps of the stage can shine.
    let dark = 1.25 * (1.0 - smoothstep(2.0, 6.0, now.lamps));
    grading.global.exposure = now.eyes().0.global.exposure - dark * smoothstep(0.0, 1.2, t);
}

/// The cars come down on their steps, and the crown over the best one.
fn drop_in(
    show: Res<Show>,
    mut cars: Query<(&Car, &mut Transform, &mut Stance, &mut Visibility), Without<Crown>>,
    mut crowns: Query<(&Crown, &mut Transform, &mut Visibility)>,
) {
    for (car, mut place, mut stance, mut visible) in &mut cars {
        let star = &show.stars[car.0];
        let best = star.rank == 0;
        let t = show.since(star.lands);
        let (from, fall) = if best { (9.0, 0.50) } else { (4.5, 0.32) };
        visible.set_if_neq(if t > -fall { Visibility::Inherited } else { Visibility::Hidden });
        if t <= -fall {
            continue;
        }
        let up = if t < 0.0 {
            let gone = 1.0 + t / fall;
            from * (1.0 - gone * gone)
        } else {
            (if best { 0.42 } else { 0.20 }) * (t * 8.0).sin().abs() * (-4.2 * t).exp()
        };
        let turn = if best { -0.75 + show.since(WIN).max(0.0) * 0.34 } else { -star.at.x.signum() * 0.55 + (show.time * 0.5 + star.at.x).sin() * 0.10 };
        // The top of the step lies on it.
        let at = star.at + Vec3::Y * (0.06 + RIDE as f32 + up);
        *place = show.frame * Transform::from_translation(at).with_rotation(Quat::from_rotation_y(PI + turn));
        let settled = t.max(0.0);
        let dip = if t < 0.0 { 0.0 } else { (-5.0 * settled).exp() * (settled * 13.0).cos() };
        stance.lean = Vec3::new(0.0, dip * 0.012, -dip * 0.075);
        stance.drops = [-HUB + (up * 0.3).min(0.07); 4];
        stance.steer = 0.22;
    }
    for (crown, mut place, mut visible) in &mut crowns {
        let t = show.since(WIN + 0.55);
        visible.set_if_neq(if t > 0.0 { Visibility::Inherited } else { Visibility::Hidden });
        let grow = (t / 0.5).clamp(0.0, 1.0);
        let size = 1.12 * (1.0 + 2.7 * (grow - 1.0).powi(3) + 1.7 * (grow - 1.0).powi(2));
        let at = show.stars[crown.0].at + Vec3::Y * (1.62 + 1.6 * (1.0 - grow).powi(2) + (t * 1.7).sin() * 0.06);
        let turn = Quat::from_rotation_y(t * 0.8 + 6.0 * (1.0 - grow)) * Quat::from_rotation_z(0.10);
        *place = show.frame * Transform::from_translation(at).with_rotation(turn).with_scale(Vec3::splat(size.max(0.01)));
    }
}

fn light(
    now: Res<Now>,
    time: Res<Time>,
    mut show: ResMut<Show>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut beams: Query<(&Beam, &mut Transform), Without<Follow>>,
    mut rims: Query<(&Rim, &mut PointLight)>,
    follow: Single<(&mut Transform, &mut SpotLight), With<Follow>>,
) {
    let show = &mut *show;
    let t = show.time;
    let power = power(&now);
    // The picture is darker by day, so what shines has to shine more.
    let shine = 1.0 + 0.9 * (power - 0.38) / 0.62;
    let mut paint = |handle: &Handle<StandardMaterial>, color: LinearRgba, alpha: f32| {
        if let Some(mut material) = materials.get_mut(handle) {
            material.base_color = color.with_alpha(alpha).into();
        }
    };
    let flash = |at: f32| if t < at { 0.0 } else { (-3.2 * (t - at)).exp() };
    for star in &show.stars {
        let on = smoothstep(star.lands - 0.04, star.lands + 0.10, t);
        paint(&star.glow, tone(star.player) * (shine * (0.05 + on * 1.7 + flash(star.lands) * 3.0)), 1.0);
    }
    // More winners take turns with the big lights.
    let best: Vec<LinearRgba> = show.winners().map(|s| tone(s.player)).collect();
    let n = (show.since(WIN).max(0.0) / 1.6) as usize % best.len();
    let winner = best[n];
    let last = show.stars.iter().filter(|s| s.rank > 0 && s.lands <= t).last();
    let white = LinearRgba::rgb(0.75, 0.86, 1.0);
    let lines = if t >= WIN {
        winner * (1.1 + 0.35 * (t * 2.2).sin() + 3.0 * flash(WIN))
    } else if t >= DRUM {
        // Beats that come quicker and quicker.
        white * (0.08 + 1.1 * ((t - DRUM + 0.6).powi(2) * 7.0).sin().max(0.0).powi(3))
    } else {
        last.map_or(white * 0.16, |s| tone(s.player) * (0.35 + 1.8 * flash(s.lands)))
    };
    paint(&show.lines, lines * shine, 1.0);
    let on = smoothstep(WIN - 0.02, WIN + 0.12, t);
    paint(&show.ring, winner.mix(&LinearRgba::WHITE, 0.25) * (shine * (0.03 + on * 2.2 + 5.0 * flash(WIN))), 1.0);
    let columns = if t >= WIN { 0.62 + 1.3 * flash(WIN) } else if t >= DRUM { 0.05 } else { 0.18 * smoothstep(0.2, 1.4, t) };
    paint(&show.beams, if t >= WIN { winner.mix(&white, 0.45) } else { white }, columns * shine);
    for (Beam(i), mut place) in &mut beams {
        let side = *i as f32 - 3.5;
        // Straight up at first, then they open like a fan and sway.
        let open = 0.25 + 0.75 * smoothstep(WIN, WIN + 1.4, t);
        let sway = (t * 0.6 + *i as f32 * 1.9).sin() * 0.16 * open;
        let tilt = Quat::from_rotation_z(-side * 0.105 * open + sway) * Quat::from_rotation_x(-0.10 + (t * 0.43 + side).sin() * 0.07);
        *place = show.frame * Transform::from_xyz(side * 3.3, 0.0, -5.2).with_rotation(tilt);
    }
    for (rim, mut lamp) in &mut rims {
        let star = &show.stars[rim.0];
        lamp.intensity = 6.0e5 * power * (smoothstep(star.lands - 0.3, star.lands, t) + 1.4 * flash(star.lands));
    }
    // While the drum rolls the spot looks for the winner.
    let (aim, bright) = if t >= WIN - 0.45 {
        // Wide enough for one step, so it goes from one winner to the next.
        (show.winners().nth(n).map_or(Vec3::ZERO, |s| s.at), 1.0)
    } else if t >= DRUM {
        (Vec3::new(((t - DRUM) * 6.5).sin() * 6.5, 1.2, 0.0), 0.55)
    } else {
        let next = show.stars.iter().filter(|s| s.rank > 0 && s.lands - 0.35 <= t).last();
        next.map_or((Vec3::new(0.0, 1.0, 0.0), 0.0), |s| (s.at, 0.9))
    };
    show.aim = show.aim.lerp(aim, 1.0 - (-11.0 * time.delta_secs().min(0.05)).exp());
    let (mut place, mut spot) = follow.into_inner();
    *place = Transform::from_translation(show.frame * Vec3::new(-5.5, 12.0, 12.5)).looking_at(show.frame * (show.aim + Vec3::Y * 0.6), Vec3::Y);
    spot.intensity = 2.4e7 * power * bright;
}

fn between(from: f32, to: f32) -> f32 {
    from + (to - from) * fastrand::f32()
}

fn anywhere() -> Vec3 {
    Vec3::new(between(-1.0, 1.0), between(-1.0, 1.0), between(-1.0, 1.0)).normalize_or(Vec3::Y)
}

/// Paper from two cannons and then from above, and rockets behind the stage.
fn throw(
    time: Res<Time>,
    mut show: ResMut<Show>,
    camera: Single<&Transform, With<Film>>,
    paper: Single<&Mesh3d, With<Paper>>,
    mut meshes: ResMut<Assets<Mesh>>,
) {
    let show = &mut *show;
    let dt = time.delta_secs().min(0.05);
    let t = show.since(WIN);
    if t < 0.0 {
        return;
    }
    let best: Vec<LinearRgba> = show.winners().map(|s| tone(s.player)).collect();
    let own = best[fastrand::usize(0..best.len())];
    let colors = [own, own, LinearRgba::rgb(0.95, 0.93, 0.88), LinearRgba::rgb(1.0, 0.62, 0.12), own.mix(&LinearRgba::WHITE, 0.4)];
    let frame = show.frame;
    let leaf = |pos: Vec3, vel: Vec3, life: f32| Scrap {
        pos: frame * pos,
        vel: frame.rotation * vel,
        axis: anywhere(),
        turn: between(0.0, 6.0),
        age: 0.0,
        life,
        size: between(0.10, 0.17),
        color: colors[fastrand::usize(0..colors.len())],
        spark: false,
    };
    // Two shots, the second one smaller.
    for (at, count) in [(0.0, 170), (1.9, 80)] {
        if t >= at && t - dt < at {
            for side in [-1.0f32, 1.0] {
                for _ in 0..count {
                    let from = Vec3::new(side * between(9.4, 10.0), 0.4, between(3.2, 4.0));
                    let vel = Vec3::new(-side * between(1.0, 17.0), between(9.0, 27.0), between(-7.0, 2.5));
                    show.scraps.push(leaf(from, vel, between(3.5, 6.0)));
                }
            }
        }
    }
    show.due += dt * if t < LOUD { 26.0 } else { 9.0 };
    while show.due > 1.0 {
        show.due -= 1.0;
        let from = Vec3::new(between(-12.0, 12.0), 11.0, between(-4.0, 6.0));
        show.scraps.push(leaf(from, Vec3::new(between(-1.0, 1.0), -1.5, 0.0), between(4.5, 6.5)));
    }
    if show.time >= show.rocket {
        show.rocket = show.time + if t < LOUD { ROCKETS } else { 1.7 } * between(0.7, 1.3);
        let side = if fastrand::bool() { 1.0 } else { -1.0 };
        let at = frame * Vec3::new(side * between(5.0, 31.0), between(12.0, 23.0), between(-44.0, -28.0));
        let color = PLAYERS[fastrand::usize(0..PLAYERS.len())].to_linear().mix(&own, 0.35);
        let wide = between(11.0, 18.0);
        for i in 0..84 {
            // Most of them make a ball, the rest fill it.
            let quick = if i % 4 == 0 { between(0.3, 0.8) } else { between(0.92, 1.06) };
            show.scraps.push(Scrap {
                pos: at,
                vel: anywhere() * wide * quick,
                axis: Vec3::Y,
                turn: fastrand::f32(),
                age: 0.0,
                life: between(1.0, 1.9),
                size: between(0.13, 0.22),
                color: if i % 4 == 0 { LinearRgba::rgb(5.0, 4.4, 3.4) } else { color * 5.5 },
                spark: true,
            });
        }
    }
    for scrap in &mut show.scraps {
        scrap.age += dt;
        let (drag, fall) = if scrap.spark { (1.5, 4.5) } else { (1.9, 4.2) };
        scrap.vel -= (scrap.vel * drag + Vec3::Y * fall) * dt;
        let flutter = if scrap.spark { 0.0 } else { (scrap.age * 4.0 + scrap.turn).sin() * smoothstep(0.6, 1.6, scrap.age) * 1.1 };
        scrap.pos += (scrap.vel + frame.rotation * Vec3::new(flutter, 0.0, 0.0)) * dt;
    }
    let floor = frame.translation.y;
    show.scraps.retain(|s| s.age < s.life && (s.spark || s.pos.y > floor - 1.0));
    // One mesh for all of them.
    let _ = meshes.insert(&paper.0, leaves(&show.scraps, camera.translation).mesh());
}

fn leaves(scraps: &[Scrap], eye: Vec3) -> Shape {
    let mut shape = Shape::default();
    if scraps.is_empty() {
        // The renderer wants at least one face.
        shape.quad([eye - Vec3::Y * 50.0; 4], LinearRgba::NONE);
    }
    for s in scraps {
        let t = s.age / s.life;
        let (x, y, color) = if s.spark {
            let along = s.vel.normalize_or(Vec3::Y);
            let across = along.cross(s.pos - eye).normalize_or(Vec3::X);
            // They twinkle before they go out.
            let blink = if t > 0.55 { 0.45 + 0.55 * (s.age * 38.0 + s.turn * 40.0).sin() } else { 1.0 };
            (across * s.size * 0.5, along * (s.size * 0.5 + s.vel.length() * 0.045), s.color.with_alpha(((1.0 - t) * 1.6).min(1.0) * blink.max(0.0)))
        } else {
            let turn = Quat::from_axis_angle(s.axis, s.turn + s.age * 9.0);
            let (x, y) = (turn * s.axis.any_orthonormal_vector(), s.axis);
            let facing = x.cross(y).dot((eye - s.pos).normalize_or(Vec3::Z)).abs();
            let color = s.color * (0.55 + 1.15 * facing);
            (x * s.size * 0.5, y * s.size * 0.85, color.with_alpha(((1.0 - t) * 5.0).min(1.0)))
        };
        shape.smooth_quad([s.pos - x - y, s.pos + x - y, s.pos + x + y, s.pos - x + y], [Vec3::Y; 4], [Vec2::ZERO; 4], color);
    }
    shape
}

fn points(n: u32) -> String {
    if n == 1 { "1 point".into() } else { format!("{n} points") }
}

/// "Alex", "Alex and Sam" or "Alex, Sam and Emma".
fn together(names: &[&str]) -> String {
    match names {
        [] => String::new(),
        [one] => one.to_string(),
        [first @ .., last] => format!("{} and {last}", first.join(", ")),
    }
}

/// The big words: who is called now, and in the end who won.
fn call(
    mut commands: Commands,
    fonts: Res<Fonts>,
    mut show: ResMut<Show>,
    caption: Single<Entity, With<Caption>>,
    mut hint: Single<&mut Visibility, With<Hint>>,
) {
    let t = show.time;
    hint.set_if_neq(if t > HINT { Visibility::Inherited } else { Visibility::Hidden });
    let called = show.stars.iter().rposition(|s| s.rank > 0).map(|_| show.stars.iter().enumerate().filter(|(_, s)| s.rank > 0 && s.lands <= t).last().map_or(0, |s| s.0));
    let now = if t >= WIN {
        9
    } else if t >= DRUM {
        8
    } else {
        called.unwrap_or(0)
    };
    if now == show.said {
        return;
    }
    show.said = now;
    let winners: Vec<&Star> = show.winners().collect();
    let names: Vec<&str> = winners.iter().map(|s| s.name.as_str()).collect();
    let column = Node { flex_direction: FlexDirection::Column, align_items: AlignItems::Center, row_gap: px(4), ..default() };
    commands.entity(*caption).despawn_children().with_children(|p| match now {
        8 => {
            let words = if winners.len() > 1 { "And the winners are" } else { "And the winner is" };
            p.spawn((Node { margin: px(34).bottom(), ..default() }, fonts.strong(words, 54.0, INK)));
        }
        9 => {
            let words = format!("{} {} the evening", together(&names), if names.len() > 1 { "win" } else { "wins" });
            // Long names still have to fit on one line.
            let size = (2350.0 / words.chars().count() as f32).min(96.0);
            let score = points(winners[0].points);
            let small = match show.stars.iter().find(|s| s.rank > 0) {
                _ if names.len() > 1 => format!("{score} each"),
                Some(next) => format!("{score}, {} more than {}", winners[0].points - next.points, next.name),
                None => score,
            };
            p.spawn((column, Pop(0.0))).with_children(|p| {
                p.spawn(fonts.strong(words, size, INK));
                p.spawn(fonts.label(small, 30.0, DIM));
            });
        }
        _ => {
            let star = &show.stars[now];
            p.spawn((column, Pop(0.0))).with_children(|p| {
                p.spawn(Node { align_items: AlignItems::Center, column_gap: px(22), ..default() }).with_children(|p| {
                    p.spawn(dot(PLAYERS[star.player], 44.0));
                    p.spawn(fonts.strong(&star.name, 88.0, INK));
                });
                p.spawn(fonts.label(format!("{} with {}", place(star.rank), points(star.points)), 30.0, DIM));
            });
        }
    });
}

/// A thud for every car that lands, a drum roll that hurries, and a fanfare for the winner.
fn sounds(show: Res<Show>, mut loud: MessageWriter<Loud>, mut was: Local<f32>) {
    let from = if show.time < *was { 0.0 } else { *was };
    *was = show.time;
    let now = |at: f32| from < at && at <= show.time;
    let mut strike = |kind: Kind, how: f32, wait: f32, pan: f32| {
        loud.write(Loud(Strike { kind, loud: how, wait, pan }));
    };
    for (i, &at) in show.calls.iter().enumerate() {
        if now(at) {
            strike(Kind::Thud, 0.9, 0.0, 0.0);
            strike(Kind::Pluck([392.0, 440.0, 523.3][i % 3]), 0.6, 0.05, 0.0);
        }
    }
    if now(DRUM) {
        let mut at = 0.0;
        while at < WIN - DRUM - 0.12 {
            let near = at / (WIN - DRUM);
            strike(Kind::Thud, 0.25 + 0.45 * near, at, 0.0);
            at += 0.13 - 0.07 * near;
        }
    }
    if now(WIN) {
        strike(Kind::Blast, 0.35, 0.0, 0.0);
        for (i, pitch) in [523.3, 659.3, 784.0, 1046.5].into_iter().enumerate() {
            strike(Kind::Bell(pitch), 0.45, 0.12 * i as f32, i as f32 * 0.4 - 0.6);
        }
        for pitch in [523.3, 659.3, 784.0, 1046.5, 1318.5] {
            strike(Kind::Bell(pitch), 0.34, 0.72, 0.0);
        }
    }
}

/// Name and points stand on the front of every step.
fn name_steps(
    show: Res<Show>,
    scale: Res<UiScale>,
    film: Single<(&Camera, &Transform), With<Film>>,
    mut names: Query<(&StepName, &ComputedNode, &mut Node, &mut Visibility)>,
) {
    let (camera, view) = *film;
    for (name, size, mut node, mut visible) in &mut names {
        let star = &show.stars[name.0];
        let front = show.frame * star.at.with_y((star.at.y - 0.42).max(star.at.y / 2.0)).with_z(stage::STEP.y / 2.0);
        let at = camera.world_to_viewport(&GlobalTransform::from(*view), front).ok().filter(|_| show.time > star.lands);
        visible.set_if_neq(if at.is_some() { Visibility::Inherited } else { Visibility::Hidden });
        if let Some(at) = at {
            let at = at / scale.0;
            let size = size.size() * size.inverse_scale_factor() / scale.0;
            node.left = px(at.x - size.x / 2.0);
            node.top = px(at.y - size.y / 2.0);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::together;

    #[test]
    fn a_tie_names_everybody() {
        assert_eq!(together(&["Alex"]), "Alex");
        assert_eq!(together(&["Alex", "Sam", "Emma"]), "Alex, Sam and Emma");
    }
}
