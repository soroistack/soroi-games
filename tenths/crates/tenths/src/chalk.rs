//! What the driving school draws on the road: the marks to drive through, the lines, and the view of the coach.

use std::sync::Arc;

use bevy::asset::uuid_handle;
use bevy::camera::CameraUpdateSystems;
use bevy::light::NotShadowCaster;
use bevy::math::DVec3;
use bevy::mesh::MeshVertexBufferLayoutRef;
use bevy::pbr::{MaterialPipeline, MaterialPipelineKey};
use bevy::prelude::*;
use bevy::render::render_resource::{AsBindGroup, RenderPipelineDescriptor, SpecializedMeshPipelineError};
use bevy::shader::ShaderRef;
use tenths_sim::coach;
use tenths_sim::lessons::{Mark, Need};
use tenths_sim::track::{Node, Track};

use crate::camera::Eye;
use crate::game::{Screen, Seat, Seen};
use crate::noise::smoothstep;
use crate::school::{School, Stage};
use crate::shape::Shape;
use crate::sky::add_shader;

const SHADER: Handle<Shader> = uuid_handle!("c41d7a95-2e86-4f3b-b0a7-6d15e8f2937c");

/// Seconds after the finish until the camera leaves the car, and how long it glides.
const LEAVE: f32 = 1.1;
const GLIDE: f32 = 1.8;
/// Seconds the light of a mark flies around.
const BURST: f32 = 1.4;
const FOV: f32 = 42.0;

pub struct ChalkPlugin;

impl Plugin for ChalkPlugin {
    fn build(&self, app: &mut App) {
        add_shader(app, &SHADER, include_str!("chalk.wesl"), "tenths/chalk.wesl");
        app.add_plugins(MaterialPlugin::<Chalk>::default())
            .init_resource::<Laid>()
            .add_systems(Update, (marks, lines, shine, draw).chain().run_if(in_state(Screen::Lesson)))
            .add_systems(PostUpdate, look.before(CameraUpdateSystems).before(TransformSystems::Propagate).run_if(in_state(Screen::Lesson)))
            .add_systems(OnExit(Screen::Lesson), wipe);
    }
}

#[derive(Asset, AsBindGroup, TypePath, Debug, Clone)]
struct Chalk {
    /// What a mark asks for or which line it is, how the mark stands, seconds since then, strength.
    #[uniform(0)]
    how: Vec4,
    /// Half width and half length in metres, how far a line is drawn, its whole length.
    #[uniform(1)]
    size: Vec4,
}

impl Material for Chalk {
    fn fragment_shader() -> ShaderRef {
        SHADER.into()
    }

    fn alpha_mode(&self) -> AlphaMode {
        AlphaMode::Blend
    }

    fn depth_bias(&self) -> f32 {
        300.0
    }

    fn enable_shadows() -> bool {
        false
    }

    /// Seen from both sides, and always a little in front of the road it lies on.
    fn specialize(_: &MaterialPipeline, descriptor: &mut RenderPipelineDescriptor, _: &MeshVertexBufferLayoutRef, _: MaterialPipelineKey<Self>) -> Result<(), SpecializedMeshPipelineError> {
        descriptor.primitive.cull_mode = None;
        if let Some(depth) = &mut descriptor.depth_stencil {
            depth.bias.constant = 60;
            depth.bias.slope_scale = 1.5;
        }
        Ok(())
    }
}

/// What the shader draws. It reads it from the red of the vertex colour.
#[derive(Clone, Copy)]
enum Part {
    Floor = 0,
    Curtain = 1,
    Burst = 2,
    Shards = 3,
    Line = 4,
}

fn part(part: Part, g: f32, b: f32) -> LinearRgba {
    LinearRgba::rgb(part as i32 as f32, g, b)
}

/// How a mark stands. The shader reads the number.
#[derive(Clone, Copy, PartialEq)]
enum State {
    Waiting = 0,
    Next = 1,
    Got = 2,
    Missed = 3,
}

#[derive(Component)]
struct Patch {
    no: usize,
    state: State,
    /// Seconds in this state.
    age: f32,
}

/// The light that flies around when the mark with this number is got.
#[derive(Component)]
struct Spark(usize);

#[derive(Component, Clone, Copy, PartialEq)]
enum Line {
    Better,
    Own,
    /// Everything the teacher drove so far.
    Trail,
}

/// When the lines have to be laid again.
#[derive(Clone, Copy, PartialEq)]
struct Key {
    class: usize,
    stage: Stage,
    runs: u32,
    stretch: Option<(usize, usize)>,
    paths: [bool; 2],
}

#[derive(Resource, Default)]
struct Laid {
    /// The class whose marks lie on the road.
    class: Option<usize>,
    lines: Option<Key>,
    /// The points the coach's camera shows, and from which side.
    view: Option<(Vec<Vec3>, f32)>,
    /// The line of the teacher, and how far along it the car is.
    trail: Vec<Dot>,
    along: usize,
    starts: u32,
}

fn wipe(mut commands: Commands, mut laid: ResMut<Laid>, old: Query<Entity, Or<(With<Patch>, With<Spark>, With<Line>)>>) {
    *laid = Laid::default();
    for e in &old {
        commands.entity(e).despawn();
    }
}

/// A place on the road between two nodes, and what is up there.
fn place(track: &Track, node: f64, side: f64, high: f64) -> (DVec3, DVec3) {
    let last = track.nodes.len() - 1;
    let node = node.clamp(0.0, last as f64);
    let i = (node as usize).min(last - 1);
    let (a, b, t) = (&track.nodes[i], &track.nodes[i + 1], node - i as f64);
    (a.at(side, high).lerp(b.at(side, high), t), a.frame(side).0.lerp(b.frame(side).0, t).normalize_or(DVec3::Y))
}

/// The rows of a patch: which node, and metres from its middle along the road.
fn rows(track: &Track, mark: &Mark, long: f64) -> Vec<(f64, f64)> {
    let count = (long * 2.0).ceil().max(4.0) as usize;
    let mut rows: Vec<(f64, f64)> = Vec::with_capacity(count + 1);
    let mut far = 0.0;
    let mut before = None;
    for i in 0..=count {
        let node = mark.node as f64 + long * (2.0 * i as f64 / count as f64 - 1.0);
        let p = place(track, node, mark.side, 0.0).0;
        far += before.map_or(0.0, |b: DVec3| b.distance(p));
        before = Some(p);
        rows.push((node, far));
    }
    rows.iter_mut().for_each(|r| r.1 -= far / 2.0);
    rows
}

/// A piece of the road's surface, with metres from the middle of the mark as places for the shader.
fn sheet(track: &Track, rows: &[(f64, f64)], mark: &Mark, from: f64, to: f64, high: f64, kind: Part) -> Shape {
    const COLUMNS: usize = 13;
    let mut shape = Shape::default();
    let mut points = Vec::with_capacity(rows.len() * COLUMNS);
    for &(node, far) in rows {
        for x in 0..COLUMNS {
            let side = from + (to - from) * x as f64 / (COLUMNS - 1) as f64;
            let (p, up) = place(track, node, side, high);
            points.push((p.as_vec3(), up.as_vec3(), part(kind, 0.0, 0.0), Vec2::new((side - mark.side) as f32, far as f32)));
        }
    }
    shape.net(&points, COLUMNS, |_| true);
    shape
}

/// The patch with low curtains of light around it.
fn patch(track: &Track, mark: &Mark) -> (Shape, Vec2) {
    let rows = rows(track, mark, mark.long);
    let long = rows[rows.len() - 1].1 as f32;
    let (left, right) = (mark.side - mark.wide, mark.side + mark.wide);
    let mut shape = sheet(track, &rows, mark, left, right, 0.035, Part::Floor);
    let color = part(Part::Curtain, 0.0, 0.0);
    let mut veil = |a: (f64, f64), b: (f64, f64), along: [f64; 2]| {
        let at = |(node, side): (f64, f64), high: f64| place(track, node, side, high).0.as_vec3();
        let p = [at(a, 0.03), at(b, 0.03), at(b, 1.3), at(a, 1.3)];
        let n = (p[1] - p[0]).cross(p[3] - p[0]).normalize_or(Vec3::Y);
        let [s, e] = along.map(|v| v as f32);
        shape.smooth_quad(p, [n; 4], [Vec2::new(0.0, s), Vec2::new(0.0, e), Vec2::new(1.0, e), Vec2::new(1.0, s)], color);
    };
    for pair in rows.windows(2) {
        for side in [left, right] {
            veil((pair[0].0, side), (pair[1].0, side), [pair[0].1, pair[1].1]);
        }
    }
    let across = 8;
    for node in [rows[0].0, rows[rows.len() - 1].0] {
        for i in 0..across {
            let [a, b] = [i, i + 1].map(|i| left + (right - left) * i as f64 / across as f64);
            veil((node, a), (node, b), [a, b]);
        }
    }
    (shape, Vec2::new(mark.wide as f32, long))
}

/// The wave over the road around a mark, and the shards over it.
fn spark(track: &Track, mark: &Mark) -> Shape {
    const FAR: f64 = 14.0;
    let near = &track.nodes[mark.node];
    let next = &track.nodes[if mark.node + 1 < track.nodes.len() { mark.node + 1 } else { mark.node - 1 }];
    let long = FAR / near.pos.distance(next.pos).max(0.5);
    let (from, to) = ((mark.side - FAR).max(-near.edge(0)), (mark.side + FAR).min(near.edge(1)));
    let mut shape = sheet(track, &rows(track, mark, long), mark, from, to, 0.05, Part::Burst);
    let (up, right) = near.frame(mark.side);
    let (up, right) = (up.as_vec3(), right.as_vec3());
    let (middle, fwd) = (near.at(mark.side, 0.0).as_vec3(), up.cross(right));
    let count = 26;
    for pipe in 0..3 {
        let r = 0.6 + pipe as f32 * 0.6;
        for i in 0..count {
            let [a, b] = [i, i + 1].map(|i| i as f32 / count as f32);
            let [p, q] = [a, b].map(|v| {
                let (s, c) = (v * std::f32::consts::TAU).sin_cos();
                (right * c + fwd * s) * r
            });
            shape.smooth_quad(
                [middle + p, middle + q, middle + q + up * 6.0, middle + p + up * 6.0],
                [p / r, q / r, q / r, p / r],
                [Vec2::new(a, 0.0), Vec2::new(b, 0.0), Vec2::new(b, 1.0), Vec2::new(a, 1.0)],
                part(Part::Shards, pipe as f32, 0.0),
            );
        }
    }
    shape
}

fn marks(
    mut commands: Commands,
    school: Res<School>,
    mut laid: ResMut<Laid>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut chalks: ResMut<Assets<Chalk>>,
    old: Query<Entity, Or<(With<Patch>, With<Spark>)>>,
) {
    let class = school.class.as_ref().map(|c| Arc::as_ptr(c) as usize);
    if laid.class == class {
        return;
    }
    laid.class = class;
    for e in &old {
        commands.entity(e).despawn();
    }
    let Some(class) = &school.class else { return };
    for (no, mark) in class.marks.iter().enumerate() {
        let need = match mark.need {
            Need::Pass => 0.0,
            Need::Brake => 1.0,
            Need::Slide => 2.0,
            Need::Land => 3.0,
        };
        let (shape, size) = patch(&class.track, mark);
        let chalk = MeshMaterial3d(chalks.add(Chalk { how: Vec4::new(need, 0.0, 0.0, 1.0), size: size.extend(0.0).extend(0.0) }));
        commands.spawn((Patch { no, state: State::Waiting, age: 0.0 }, Mesh3d(meshes.add(shape.mesh())), chalk.clone(), NotShadowCaster));
        commands.spawn((Spark(no), Mesh3d(meshes.add(spark(&class.track, mark).mesh())), chalk, Visibility::Hidden, NotShadowCaster));
    }
}

/// Shows how each mark stands.
fn shine(
    time: Res<Time>,
    school: Res<School>,
    mut patches: Query<(&mut Patch, &MeshMaterial3d<Chalk>)>,
    mut sparks: Query<(&Spark, &mut Visibility)>,
    mut chalks: ResMut<Assets<Chalk>>,
) {
    let next = school.judge.as_ref().and_then(|j| j.hits.iter().position(|h| h.is_none()));
    for (mut patch, material) in &mut patches {
        let hit = school.judge.as_ref().and_then(|j| j.hits.get(patch.no).copied().flatten());
        let state = match hit {
            Some(true) => State::Got,
            Some(false) => State::Missed,
            None if next == Some(patch.no) => State::Next,
            None => State::Waiting,
        };
        let fresh = patch.state != state;
        let flying = patch.state == State::Got && patch.age < 3.0;
        patch.age = if fresh { 0.0 } else { patch.age + time.delta_secs() };
        patch.state = state;
        if (fresh || flying)
            && let Some(mut chalk) = chalks.get_mut(&material.0)
        {
            chalk.how.y = state as i32 as f32;
            chalk.how.z = patch.age;
        }
        if let Some((_, mut seen)) = sparks.iter_mut().find(|(s, _)| s.0 == patch.no) {
            let want = if state == State::Got && patch.age < BURST { Visibility::Inherited } else { Visibility::Hidden };
            seen.set_if_neq(want);
        }
    }
}

/// One point of a line.
#[derive(Clone, Copy)]
struct Dot {
    pos: Vec3,
    up: Vec3,
    gas: bool,
    brake: bool,
    /// Metres from the start of the line.
    far: f32,
    /// The car was put back here, so nothing leads to it.
    cut: bool,
}

/// Metres along the surface from the middle to the car.
fn side(n: &Node, pos: DVec3) -> f64 {
    if n.dish == [0.0; 2] {
        return (pos - n.pos).dot(n.right());
    }
    let (left, right) = (-n.edge(0), n.edge(1));
    let at = |i: usize| left + (right - left) * i as f64 / 80.0;
    let near = (0..=80).map(at).min_by(|a, b| n.at(*a, 0.4).distance_squared(pos).total_cmp(&n.at(*b, 0.4).distance_squared(pos))).unwrap_or(0.0);
    // The rest between two of the places.
    let (_, out) = n.frame(near);
    near + (pos - n.at(near, 0.4)).dot(out).clamp(-0.3, 0.3)
}

/// Lays the path of a car down on the road. In a jump it stays in the air.
fn path(track: &Track, steps: &[coach::Step], gap: f64) -> Vec<Dot> {
    let nodes = &track.nodes;
    let near = |pos: DVec3, from: usize, to: usize| (from..to).min_by(|&a, &b| nodes[a].pos.distance_squared(pos).total_cmp(&nodes[b].pos.distance_squared(pos))).unwrap_or(0);
    let mut dots: Vec<Dot> = Vec::new();
    let mut node = None;
    let mut before: Option<DVec3> = None;
    for step in steps {
        let gone = before.map_or(gap, |b| b.distance(step.pos));
        if gone < gap {
            continue;
        }
        let cut = before.is_none() || gone > gap + 6.0;
        before = Some(step.pos);
        let i = match node.filter(|_| !cut) {
            Some(i) => near(step.pos, usize::saturating_sub(i, 6), (i + 10).min(nodes.len())),
            None => near(step.pos, 0, nodes.len()),
        };
        node = Some(i);
        let k = if (step.pos - nodes[i].pos).dot(nodes[i].fwd) < 0.0 { i.saturating_sub(1) } else { i }.min(nodes.len() - 2);
        let (a, b) = (&nodes[k], &nodes[k + 1]);
        let way = b.pos - a.pos;
        let t = ((step.pos - a.pos).dot(way) / way.length_squared().max(0.001)).clamp(0.0, 1.0);
        let side = side(a, step.pos).lerp(side(b, step.pos), t);
        let (mut pos, up) = place(track, k as f64 + t, side, 0.05);
        let off = side < -a.edge(0) - 0.3 || side > a.edge(1) + 0.3;
        if !a.road || off || (step.pos - pos).dot(up) > 1.3 {
            pos = step.pos - up * 0.35;
        }
        let pos = pos.as_vec3();
        let far = dots.last().map_or(0.0, |d| d.far + if cut { 0.0 } else { d.pos.distance(pos) });
        dots.push(Dot { pos, up: up.as_vec3(), gas: step.gas, brake: step.brake, far, cut });
    }
    dots
}

/// The steps of a drive between two nodes.
fn stretch(drive: &coach::Drive, from: usize, to: usize) -> &[coach::Step] {
    let end = drive.steps.len();
    let at = |node: usize| drive.when.get(node).copied().unwrap_or(end).min(end);
    let from = at(from);
    &drive.steps[from..at(to).max(from)]
}

fn ribbon(dots: &[Dot], half: f32) -> Option<Mesh> {
    let across: Vec<Vec3> = (0..dots.len())
        .map(|i| {
            let (a, b) = (i.saturating_sub(1), (i + 1).min(dots.len() - 1));
            let a = if dots[i].cut { i } else { a };
            let b = if dots[b].cut { i } else { b };
            (dots[b].pos - dots[a].pos).cross(dots[i].up).normalize_or_zero() * half
        })
        .collect();
    let mut shape = Shape::default();
    for i in 1..dots.len() {
        let (a, b) = (&dots[i - 1], &dots[i]);
        if b.cut {
            continue;
        }
        let from = shape.count();
        for (d, out) in [(a, across[i - 1]), (b, across[i])] {
            let color = part(Part::Line, d.gas as i32 as f32, d.brake as i32 as f32);
            shape.vertex(d.pos - out, d.up, color, Vec2::new(-1.0, d.far));
            shape.vertex(d.pos + out, d.up, color, Vec2::new(1.0, d.far));
        }
        shape.face([from, from + 1, from + 3, from + 2]);
    }
    shape.some_mesh()
}

fn lines(
    mut commands: Commands,
    school: Res<School>,
    mut laid: ResMut<Laid>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut chalks: ResMut<Assets<Chalk>>,
    old: Query<Entity, With<Line>>,
) {
    let key = school.class.as_ref().map(|c| Key {
        class: Arc::as_ptr(c) as usize,
        stage: school.stage,
        runs: school.runs,
        stretch: school.advice.as_ref().map(|a| (a.from, a.to)),
        paths: [school.teacher.is_some(), school.mine.is_some()],
    });
    if laid.lines == key {
        return;
    }
    laid.lines = key;
    laid.view = None;
    laid.trail.clear();
    laid.along = 0;
    for e in &old {
        commands.entity(e).despawn();
    }
    let (Some(class), Some(teacher)) = (&school.class, &school.teacher) else { return };
    let track = &class.track;
    let mut lay = |line: Line, dots: &[Dot], half: f32, strength: f32| {
        let Some(mesh) = ribbon(dots, half) else { return };
        let long = dots[dots.len() - 1].far;
        let shown = if line == Line::Own || school.stage == Stage::Drive { long + 10.0 } else { 0.0 };
        let chalk = Chalk { how: Vec4::new(line as i32 as f32, 0.0, 0.0, strength), size: Vec4::new(0.0, 0.0, shown, long) };
        commands.spawn((line, Mesh3d(meshes.add(mesh)), MeshMaterial3d(chalks.add(chalk)), NotShadowCaster));
    };
    if school.stage == Stage::Watch {
        let dots = path(track, &teacher.steps, 0.9);
        lay(Line::Trail, &dots, 0.42, 0.45);
        laid.trail = dots;
        return;
    }
    let Some(advice) = &school.advice else { return };
    let better = path(track, stretch(teacher, advice.from, advice.to), 0.5);
    if school.stage == Stage::Drive {
        lay(Line::Better, &better, 0.42, 0.60);
        return;
    }
    // From up there everything looks thinner.
    lay(Line::Better, &better, 0.62, 1.0);
    let mut points: Vec<Vec3> = better.iter().map(|d| d.pos).collect();
    if let Some(mine) = &school.mine {
        let own = path(track, stretch(mine, advice.from, advice.to), 0.5);
        lay(Line::Own, &own, 0.56, 1.0);
        points.extend(own.iter().map(|d| d.pos));
    }
    if better.len() > 1 {
        let points: Vec<Vec3> = points.into_iter().step_by(3).collect();
        let way = better[better.len() - 1].pos - better[0].pos;
        let behind = (-way.x).atan2(-way.z);
        let middle = middle(&points);
        // The first side from which no hill is in the way.
        let hidden = |angle: f32| -> f32 {
            let eye = middle + out(angle) * fit(&points, middle, out(angle), 16.0 / 9.0);
            (1..12).map(|k| middle.lerp(eye, k as f32 / 12.0)).map(|p| (track.ground.high(p.x as f64, p.z as f64) as f32 + 1.0 - p.y).max(0.0)).sum()
        };
        let sides = [0.6, -0.6, 1.1, -1.1, 1.7, -1.7, 2.4, -2.4].map(|a: f32| behind + a);
        let angle = sides.into_iter().min_by(|a, b| hidden(*a).total_cmp(&hidden(*b))).unwrap_or(behind);
        laid.view = Some((points, angle));
    }
}

/// Lines grow: the better one from its start, the one of the teacher behind the car.
fn draw(school: Res<School>, mut laid: ResMut<Laid>, seats: Query<(&Seat, &Seen)>, lines: Query<(&Line, &MeshMaterial3d<Chalk>)>, mut chalks: ResMut<Assets<Chalk>>) {
    let laid = &mut *laid;
    for (line, material) in &lines {
        let shown = match line {
            Line::Better if school.stage == Stage::Done => {
                let Some(chalk) = chalks.get(&material.0) else { continue };
                if chalk.size.z > chalk.size.w {
                    continue;
                }
                (chalk.size.w + 2.0) * smoothstep(0.0, 1.2, school.since - LEAVE - GLIDE * 0.6)
            }
            Line::Trail => {
                let Ok((seat, seen)) = seats.single() else { continue };
                if laid.starts != seat.starts {
                    laid.starts = seat.starts;
                    laid.along = 0;
                }
                let ahead = laid.trail.iter().enumerate().skip(laid.along).take(60);
                let Some((i, dot)) = ahead.min_by(|a, b| a.1.pos.distance_squared(seen.pos).total_cmp(&b.1.pos.distance_squared(seen.pos))) else { continue };
                laid.along = i;
                dot.far - 2.0
            }
            _ => continue,
        };
        if let Some(mut chalk) = chalks.get_mut(&material.0) {
            chalk.size.z = shown;
        }
    }
}

/// From the middle to the camera of the coach.
fn out(angle: f32) -> Vec3 {
    Quat::from_rotation_y(angle) * Vec3::new(0.0, 0.70, 0.71).normalize()
}

fn middle(points: &[Vec3]) -> Vec3 {
    let (low, high) = points.iter().fold((Vec3::MAX, Vec3::MIN), |(l, h), p| (l.min(*p), h.max(*p)));
    (low + high) / 2.0
}

/// How far away the camera has to be to see all points in the right part of the picture.
fn fit(points: &[Vec3], middle: Vec3, out: Vec3, aspect: f32) -> f32 {
    let right = Vec3::Y.cross(out).normalize();
    let up = out.cross(right);
    let tall = (FOV.to_radians() / 2.0).tan();
    let need = |p: &Vec3| {
        let d = *p - middle;
        d.dot(out) + (d.dot(right).abs() / (tall * aspect * 0.46)).max(d.dot(up).abs() / (tall * 0.70))
    };
    points.iter().map(need).fold(0.0, f32::max).clamp(24.0, 260.0)
}

/// After the finish the camera leaves the car and looks down on the stretch the coach talks about.
fn look(school: Res<School>, laid: Res<Laid>, mut eyes: Query<(&mut Transform, &mut Projection), With<Eye>>) {
    let part = smoothstep(0.0, 1.0, (school.since - LEAVE) / GLIDE);
    let (Some((points, angle)), Some(class)) = (&laid.view, &school.class) else { return };
    if school.stage != Stage::Done || part <= 0.0 {
        return;
    }
    let Ok((mut transform, mut projection)) = eyes.single_mut() else { return };
    let Projection::Perspective(lens) = &mut *projection else { return };
    let out = out(angle + 0.30 * ((school.since - LEAVE) * 0.09).sin());
    let middle = middle(points);
    let over = |p: Vec3, more: f32| p.with_y(p.y.max(class.track.ground.high(p.x as f64, p.z as f64) as f32 + more));
    let eye = over(middle + out * fit(points, middle, out, lens.aspect_ratio), 4.0);
    let mut there = Transform::from_translation(eye).looking_at(middle, Vec3::Y);
    // The page of the coach covers the left, so the lines go to the right.
    there.rotate_local_y((0.40 * lens.aspect_ratio * (FOV.to_radians() / 2.0).tan()).atan());
    transform.translation = over(transform.translation.lerp(there.translation, part), 1.0);
    transform.rotation = transform.rotation.slerp(there.rotation, part);
    lens.fov = lens.fov.lerp(FOV.to_radians(), part);
}
