//! Streams that run down the land, fall over its edges and end in the sea, a lake or a pond. Only for the eye: the land
//! under the wheels knows nothing of them.

use std::collections::HashMap;
use std::f32::consts::TAU;

use bevy::asset::uuid_handle;
use bevy::mesh::MeshVertexBufferLayoutRef;
use bevy::pbr::{MaterialPipeline, MaterialPipelineKey};
use bevy::prelude::*;
use bevy::render::render_resource::{AsBindGroup, RenderPipelineDescriptor, SpecializedMeshPipelineError};
use bevy::shader::ShaderRef;
use tenths_sim::ground::{Kind, Land};
use tenths_sim::track::Track;

use crate::far;
use crate::noise::{fbm2, smoothstep};
use crate::shape::Shape;
use crate::sky::add_shader;

const RIVER_SHADER: Handle<Shader> = uuid_handle!("3c5e7d10-94ab-4e2f-8b61-f20d9a7c46e8");

pub struct RiverPlugin;

impl Plugin for RiverPlugin {
    fn build(&self, app: &mut App) {
        add_shader(app, &RIVER_SHADER, include_str!("river.wesl"), "tenths/river.wesl");
        app.add_plugins(MaterialPlugin::<River>::default());
    }
}

/// Streams, falls, mist and smoke.
#[derive(Asset, AsBindGroup, TypePath, Debug, Clone)]
pub struct River {
    #[texture(0)]
    #[sampler(1)]
    pub air: Handle<Image>,
    #[texture(2)]
    pub clouds: Handle<Image>,
    #[uniform(3)]
    pub sun: LinearRgba,
    #[uniform(4)]
    pub sun_dir: Vec4,
    #[texture(5, dimension = "2d_array")]
    #[sampler(6)]
    pub detail: Handle<Image>,
    /// Haze per metre, then which land it is.
    #[uniform(7)]
    pub look: Vec4,
}

impl Material for River {
    fn fragment_shader() -> ShaderRef {
        RIVER_SHADER.into()
    }

    fn alpha_mode(&self) -> AlphaMode {
        AlphaMode::Blend
    }

    fn enable_shadows() -> bool {
        false
    }

    /// Before the water on the road.
    fn depth_bias(&self) -> f32 {
        90.0
    }

    /// Falls and mist are seen from behind too.
    fn specialize(
        _: &MaterialPipeline,
        descriptor: &mut RenderPipelineDescriptor,
        _: &MeshVertexBufferLayoutRef,
        _: MaterialPipelineKey<Self>,
    ) -> Result<(), SpecializedMeshPipelineError> {
        descriptor.primitive.cull_mode = None;
        Ok(())
    }
}

/// Metres between two points of a stream.
const STEP: f32 = 4.0;
/// One stream may start in each square of this size.
const SPRING: f32 = 36.0;
const BLOCK: f32 = 16.0;
/// How far a stream may cut into the land.
const CUT: f32 = 0.45;

#[derive(Clone, Copy)]
struct Point {
    at: Vec2,
    /// The water is never higher than further up.
    level: f32,
    way: Vec2,
    half: f32,
    /// How far the land drops here for each metre.
    steep: f32,
    sink: f32,
}

struct Pond {
    at: Vec2,
    level: f32,
    /// Metres to the bank, all around.
    rim: Vec<f32>,
}

struct Stream {
    points: Vec<Point>,
    pond: Option<Pond>,
}

#[derive(Clone, Copy)]
struct Spot {
    at: Vec2,
    half: f32,
    sink: f32,
}

#[derive(Default)]
pub struct Rivers {
    water: Vec<Stream>,
    grid: HashMap<(i32, i32), Vec<Spot>>,
}

fn block(p: Vec2) -> (i32, i32) {
    let b = (p / BLOCK).floor();
    (b.x as i32, b.y as i32)
}

fn dice(x: i32, z: i32, seed: u64) -> fastrand::Rng {
    let place = (x as i64 as u64).wrapping_mul(0x9e37_79b9_7f4a_7c15) ^ (z as i64 as u64).wrapping_mul(0xc2b2_ae3d_27d4_eb4f);
    fastrand::Rng::with_seed(place ^ seed.wrapping_mul(0x1656_67b1_9e37_79f9) ^ 0x71_7e_a4)
}

/// The land as water sees it.
struct Slope<'a> {
    track: &'a Track,
    /// What stands on the land, in blocks: place, radius and whether it is a house.
    things: HashMap<(i32, i32), Vec<(Vec2, f32, bool)>>,
    lo: Vec2,
    hi: Vec2,
}

impl Slope<'_> {
    fn high(&self, p: Vec2) -> f32 {
        self.track.ground.high(p.x as f64, p.y as f64) as f32
    }

    fn away(&self, p: Vec2) -> f32 {
        self.track.ground.away(p.x as f64, p.y as f64) as f32
    }

    fn soft(&self, p: Vec2) -> f32 {
        let around: f32 = [Vec2::X, Vec2::NEG_X, Vec2::Y, Vec2::NEG_Y].iter().map(|d| self.high(p + *d * 4.0)).sum();
        (self.high(p) * 2.0 + around) / 6.0
    }

    /// Uphill, as long as it is steep.
    fn up(&self, p: Vec2) -> Vec2 {
        let e = 3.0;
        Vec2::new(self.soft(p + Vec2::X * e) - self.soft(p - Vec2::X * e), self.soft(p + Vec2::Y * e) - self.soft(p - Vec2::Y * e)) / (2.0 * e)
    }

    fn inside(&self, p: Vec2) -> bool {
        p.cmpgt(self.lo + 6.0).all() && p.cmplt(self.hi - 6.0).all()
    }

    /// Metres to the middle of the nearest road.
    fn far(&self, p: Vec2) -> f32 {
        self.track.nodes.iter().step_by(4).map(|n| Vec2::new(n.pos.x as f32, n.pos.z as f32).distance_squared(p)).fold(f32::MAX, f32::min).sqrt()
    }

    /// Whether a road is less than `room` metres away. High bridges do not count.
    fn blocked(&self, p: Vec2, room: f32) -> bool {
        if self.away(p) > room {
            return false;
        }
        let high = self.high(p);
        self.track.nodes.iter().step_by(2).any(|n| {
            let reach = n.half as f32 + room + 3.0;
            Vec2::new(n.pos.x as f32, n.pos.z as f32).distance_squared(p) < reach * reach && (n.pos.y as f32) < high + 3.2
        })
    }

    /// Which way to go around what stands there, and whether that is too late.
    fn shove(&self, p: Vec2, half: f32) -> (Vec2, bool, bool) {
        let (mut push, mut hit, mut house) = (Vec2::ZERO, false, false);
        let (x, z) = block(p);
        for key in (-1..2).flat_map(|i| (-1..2).map(move |j| (x + i, z + j))) {
            for (at, radius, home) in self.things.get(&key).into_iter().flatten() {
                let d = p - *at;
                let far = d.length().max(0.1);
                push += d / far * ((radius + half + 3.0 - far) / 3.0).clamp(0.0, 1.5);
                hit |= far < radius + half;
                house |= *home && far < radius * 1.3 + half;
            }
        }
        (push, hit, house)
    }

    /// Fills the hollow at `p`. None where it would run out or reach a road.
    fn pond(&self, mut p: Vec2) -> Option<Pond> {
        for _ in 0..8 {
            let low = (0..8).map(|i| p + Vec2::from_angle(i as f32 * TAU / 8.0) * 2.0).min_by(|a, b| self.high(*a).total_cmp(&self.high(*b)))?;
            if self.high(low) >= self.high(p) {
                break;
            }
            p = low;
        }
        [0.95, 0.65, 0.4].into_iter().find_map(|deep| {
            let level = self.high(p) + deep;
            let mut rim = Vec::new();
            for i in 0..32 {
                let way = Vec2::from_angle(i as f32 / 32.0 * TAU);
                let far = (1..34).map(|k| k as f32 * 0.7).find(|r| self.high(p + way * *r) > level)?;
                if self.blocked(p + way * far, 6.0) || self.shove(p + way * far * 0.7, 0.5).2 {
                    return None;
                }
                rim.push(far);
            }
            let wide = rim.iter().sum::<f32>() / 32.0;
            // One long arm would look like a spike.
            let round: Vec<f32> = (0..32).map(|i| (rim[(i + 31) % 32] + rim[i] * 2.0 + rim[(i + 1) % 32]) / 4.0).collect();
            (wide > 2.6).then_some(Pond { at: p, level, rim: round })
        })
    }

    /// Follows the water from `p` down. Says also how good it looks from the road.
    fn trace(&self, mut p: Vec2, luck: f32) -> Option<(Stream, f32)> {
        let land = self.track.ground.land;
        let broad = if matches!(land, Land::Canyon | Land::Alps) { 1.25 } else { 1.0 };
        let mut way = -self.up(p).normalize_or(Vec2::from_angle(luck * TAU));
        let mut level = self.high(p);
        let (mut along, mut seen, mut fall, mut hits) = (0.0f32, 0.0f32, 0.0f32, 0.0f32);
        let mut points: Vec<Point> = Vec::new();
        let mut pond = None;
        loop {
            let up = self.up(p);
            let half = broad * (0.95 + 2.3 * smoothstep(0.0, 260.0, along)) * (0.8 + 0.4 * fbm2(p / 9.0, 2)) * smoothstep(-6.0, 12.0, along);
            let high = self.high(p);
            level = level.min(high);
            let steep = (self.high(p - way * 1.5) - self.high(p + way * 1.5)) / 3.0;
            let deep = (0.22 + half * 0.10) * (1.0 - smoothstep(0.35, 0.8, steep));
            points.push(Point { at: p, level, way, half, steep, sink: deep + high - level });
            let away = self.away(p);
            if (8.0..60.0).contains(&away) {
                seen += STEP;
            }
            if steep > 0.75 && (away < 60.0 || self.far(p) < 125.0) {
                fall += steep.min(3.0) * 2.0;
            }
            if level < -0.6 {
                break;
            }
            if !self.inside(p) {
                break;
            }
            if points.len() > 190 {
                return None;
            }

            let (push, hit, house) = self.shove(p, half);
            if house {
                return None;
            }
            hits += hit as i32 as f32;
            let bend = (along / 17.0 + luck * 9.0).sin() * 0.55 + (along / 7.1 + luck * 40.0).sin() * 0.25;
            let calm = 1.0 - smoothstep(0.10, 0.45, up.length());
            let down = -up.normalize_or_zero();
            let mut want = way + down * (0.30 + up.length() * 3.0).min(2.2) + way.perp() * bend * calm + push * 0.7;
            if self.blocked(p, 16.0) {
                let e = 3.0;
                let out = Vec2::new(self.away(p + Vec2::X * e) - self.away(p - Vec2::X * e), self.away(p + Vec2::Y * e) - self.away(p - Vec2::Y * e));
                want += out.normalize_or_zero() * 1.1;
            }
            let step = if steep > 0.45 { STEP * 0.4 } else { STEP };
            let Some(next) = [want, down, way].into_iter().map(|w| w.normalize_or(way)).find(|w| self.high(p + *w * step) < level + CUT) else {
                // No way down: the water stands here.
                pond = Some(self.pond(p)?);
                break;
            };
            way = next;
            p += way * step;
            along += step;
            if self.blocked(p, 6.5 + half) {
                return None;
            }
        }
        let least = if fall > 8.0 { 26.0 } else { 55.0 };
        if along < least || seen + fall * 4.0 < 32.0 {
            return None;
        }
        // Straight pieces of the way, not the corners, say where across is.
        for i in 1..points.len().saturating_sub(1) {
            points[i].way = (points[i + 1].at - points[i - 1].at).normalize_or(points[i].way);
        }
        let end = if pond.is_some() || level < 0.1 { 30.0 } else { 0.0 };
        Some((Stream { points, pond }, seen + fall * 9.0 + along * 0.15 + end - hits * 7.0))
    }
}

pub fn find(track: &Track) -> Rivers {
    let ground = &track.ground;
    let want = match ground.land {
        Land::Alps => 4,
        Land::Coast | Land::Autumn | Land::Winter | Land::Timber => 3,
        Land::Lagoon => 2,
        Land::Canyon | Land::Gorge => 1,
        Land::City | Land::Metro | Land::Airfield | Land::Port | Land::Volcano | Land::Blossom | Land::Salt | Land::Summit => 0,
    };
    let mut rivers = Rivers::default();
    if want == 0 {
        return rivers;
    }
    let (lo, size) = ground.area();
    let (lo, hi) = (lo.as_vec2(), (lo + size).as_vec2());
    let mut things: HashMap<(i32, i32), Vec<(Vec2, f32, bool)>> = HashMap::new();
    for t in &ground.things {
        let at = Vec2::new(t.foot.x as f32, t.foot.z as f32);
        things.entry(block(at)).or_default().push((at, t.radius as f32, t.kind == Kind::House));
    }
    let slope = Slope { track, things, lo, hi };

    let mut found: Vec<(f32, Stream)> = Vec::new();
    let (from, to) = ((lo / SPRING).floor(), (hi / SPRING).ceil());
    for z in from.y as i32..to.y as i32 {
        for x in from.x as i32..to.x as i32 {
            let mut dice = dice(x, z, track.seed);
            let p = (Vec2::new(x as f32, z as f32) + Vec2::new(dice.f32(), dice.f32())) * SPRING;
            let luck = dice.f32();
            let high = slope.high(p);
            if !slope.inside(p) || high < 4.0 {
                continue;
            }
            let far = slope.far(p);
            let edge = high - slope.high(p - slope.up(p).normalize_or_zero() * 20.0) > 7.0;
            if far > 165.0 || far < if edge { 34.0 } else { 58.0 } {
                continue;
            }
            if let Some((stream, looks)) = slope.trace(p, luck) {
                found.push((looks, stream));
            }
        }
    }
    found.sort_by(|a, b| b.0.total_cmp(&a.0));
    for (_, stream) in found {
        let apart = |a: &Point| rivers.water.iter().flat_map(|w| &w.points).all(|b| a.at.distance_squared(b.at) > 900.0);
        if rivers.water.len() == want || !stream.points.iter().all(apart) {
            continue;
        }
        rivers.water.push(stream);
    }

    let mut spots: Vec<Spot> = Vec::new();
    for stream in &rivers.water {
        for pair in stream.points.windows(2) {
            let (a, b) = (&pair[0], &pair[1]);
            spots.push(Spot { at: a.at, half: a.half, sink: a.sink });
            spots.push(Spot { at: (a.at + b.at) / 2.0, half: (a.half + b.half) / 2.0, sink: (a.sink + b.sink) / 2.0 });
        }
        if let Some(pond) = &stream.pond {
            spots.push(Spot { at: pond.at, half: pond.rim.iter().copied().fold(f32::MAX, f32::min) * 0.8, sink: 0.45 });
        }
    }
    for spot in spots {
        let reach = spot.half + BANK;
        let (a, b) = (block(spot.at - reach), block(spot.at + reach));
        for key in (a.0..=b.0).flat_map(|x| (a.1..=b.1).map(move |z| (x, z))) {
            rivers.grid.entry(key).or_default().push(spot);
        }
    }
    rivers
}

/// How far the wet ground goes beside the water.
const BANK: f32 = 3.0;

impl Rivers {
    fn near(&self, x: f32, z: f32) -> impl Iterator<Item = (f32, Spot)> {
        let p = Vec2::new(x, z);
        self.grid.get(&block(p)).into_iter().flatten().map(move |s| (s.at.distance(p), *s))
    }

    /// How far the drawn ground sinks here. The wheels do not know.
    pub fn bed(&self, x: f32, z: f32) -> f32 {
        self.near(x, z).map(|(d, s)| s.sink * (1.0 - smoothstep(s.half * 0.5, s.half + 1.0, d))).fold(0.0, f32::max).min(0.8)
    }

    /// How wet the ground is, 1 at the water.
    pub fn wet(&self, x: f32, z: f32) -> f32 {
        self.near(x, z).map(|(d, s)| 1.0 - smoothstep(s.half, s.half + BANK, d)).fold(0.0, f32::max)
    }

    /// Places on the water, close enough together that the land around all of it can be drawn finely.
    pub fn line(&self) -> impl Iterator<Item = Vec2> {
        self.water.iter().flat_map(|w| w.points.iter().step_by(3).map(|p| p.at).chain(w.pond.as_ref().map(|p| p.at)))
    }

    /// Red is how steep and white it is, green the depth, blue 1 on a pool or the layer of a fall. Alpha tells water (0),
    /// falls (1) and mist (2) apart. On mist red is how dark the smoke is and blue how much fire is under it.
    pub fn mesh(&self, track: &Track) -> Shape {
        let mut shape = Shape::default();
        let high = |p: Vec2| track.ground.high(p.x as f64, p.y as f64) as f32;
        for (i, stream) in self.water.iter().enumerate() {
            let falls = falls(&stream.points);
            ribbon(&mut shape, &stream.points, &falls, &high);
            for (k, (from, to)) in falls.iter().enumerate() {
                let mut dice = dice(i as i32, k as i32, track.seed ^ 0xfa_11);
                fall(&mut shape, &mut dice, &stream.points[*from..=*to], &high);
            }
            if let Some(pond) = &stream.pond {
                let rim = |k: usize| pond.rim[k % 32] + 0.5;
                disc(&mut shape, pond.at, 32, &rim, &|p, _| (pond.level, LinearRgba::new(0.0, pond.level - high(p) + 0.3, 1.0, 0.0)));
            }
        }
        if let Some(crater) = far::crater(track) {
            plume(&mut shape, crater, track);
        }
        shape
    }
}

/// From where to where the water falls: first and last point.
fn falls(points: &[Point]) -> Vec<(usize, usize)> {
    let mut list = Vec::new();
    let mut i = 0;
    while i < points.len() {
        let long = points[i..].iter().take_while(|p| p.steep > 0.7).count();
        if long > 0 {
            let (from, to) = (i.saturating_sub(1), (i + long).min(points.len() - 1));
            if points[from].level - points[to].level > 3.0 {
                list.push((from, to));
            }
        }
        i += long.max(1);
    }
    list
}

fn ribbon(shape: &mut Shape, points: &[Point], falls: &[(usize, usize)], high: &dyn Fn(Vec2) -> f32) {
    const COLUMNS: usize = 7;
    let mut net = Vec::new();
    let mut along = 0.0;
    for (i, p) in points.iter().enumerate() {
        if i > 0 {
            along += p.at.distance(points[i - 1].at);
        }
        // Thin at the spring and where it runs out.
        let left = points.len() - 1 - i;
        let end = smoothstep(-1.0, 3.0, left as f32);
        for c in 0..COLUMNS {
            let x = c as f32 / (COLUMNS - 1) as f32 * 2.0 - 1.0;
            let at = p.at + p.way.perp() * x * p.half * 1.12;
            let ground = high(at);
            // Nearly level from bank to bank, but never deep in the land or in the air.
            let y = (ground + (p.level - ground) * 0.6).clamp(ground - 0.5, ground + 0.12) + 0.03;
            let deep = (p.sink + 0.05) * (1.0 - x * x * 0.9) * end;
            net.push((Vec3::new(at.x, y, at.y), Vec3::Y, LinearRgba::new(smoothstep(0.08, 0.7, p.steep), deep, 0.0, 0.0), Vec2::new(x, along)));
        }
    }
    shape.net(&net, COLUMNS, |i| !falls.iter().any(|(from, to)| (*from..*to).contains(&(i / COLUMNS))));
}

fn fall(shape: &mut Shape, dice: &mut fastrand::Rng, points: &[Point], high: &dyn Fn(Vec2) -> f32) {
    const COLUMNS: usize = 9;
    let (lip, foot) = (points[0], points[points.len() - 1]);
    let drop = lip.level - foot.level;
    let long: f32 = points.windows(2).map(|p| p[0].at.distance(p[1].at)).sum::<f32>().max(1.0);
    // The place and the direction after `far` metres.
    let place = |mut far: f32| {
        for p in points.windows(2) {
            let piece = p[0].at.distance(p[1].at);
            if far <= piece {
                let t = far / piece.max(0.01);
                return (p[0].at.lerp(p[1].at, t), p[0].way.lerp(p[1].way, t).normalize_or(p[0].way));
            }
            far -= piece;
        }
        (foot.at, foot.way)
    };
    let rows = ((drop / 1.1) as usize).clamp(7, 30);
    // How far over the rock it may stand, so that it is a good metre away from it.
    let most = 1.2 * (1.0 + (drop / long) * (drop / long)).sqrt();
    for (layer, share) in [(0.0, 0.4), (1.0, 1.0)] {
        let mut net = Vec::new();
        let mut run = dice.f32() * 20.0;
        let mut before: Option<Vec3> = None;
        for k in 0..=rows {
            let t = k as f32 / rows as f32;
            let (at, way) = place(t * long);
            // Thrown over the edge, it falls faster and faster.
            let hang = lip.level - drop * t * t;
            let half = lip.half * (0.85 + 0.45 * t) * (1.0 - layer * 0.22) * (0.9 + 0.2 * fbm2(Vec2::new(t * 5.0, layer * 7.0 + lip.at.x), 2));
            let mut middle = Vec3::ZERO;
            for c in 0..COLUMNS {
                let x = c as f32 / (COLUMNS - 1) as f32 * 2.0 - 1.0;
                let p = at + way.perp() * x * half;
                let rock = high(p);
                let y = hang.clamp(rock + 0.12, rock + 0.12 + most * share * (1.0 - x * x * 0.45));
                let v = Vec3::new(p.x, y, p.y);
                if c == COLUMNS / 2 {
                    middle = v;
                    run += before.map_or(0.0, |b| b.distance(v));
                }
                net.push((v, Vec3::new(way.x, 0.3, way.y).normalize(), LinearRgba::new(1.0, t, layer, 1.0), Vec2::new(x, run)));
            }
            before = Some(middle);
            // The whole row is as far along as its middle.
            let row = net.len() - COLUMNS;
            net[row..].iter_mut().for_each(|v| v.3.y = run);
        }
        shape.net(&net, COLUMNS, |_| true);
    }

    let way = foot.way;
    let pool = (foot.half * 1.35 + drop * 0.10).min(6.5);
    let turn = dice.f32() * 9.0;
    let rim = |k: usize| pool * (0.8 + 0.4 * fbm2(Vec2::from_angle(k as f32 / 20.0 * TAU) + turn, 2));
    disc(shape, foot.at + way * pool * 0.35, 20, &rim, &|p, out| (high(p) + 0.07, LinearRgba::new(1.0 - out * 0.8, 0.5 * (1.0 - out), 1.0, 0.0)));

    for _ in 0..(4 + (drop / 4.0) as usize).min(9) {
        let size = (2.2 + drop * 0.26).min(9.0) * (0.7 + dice.f32() * 0.6);
        let at = foot.at + way * (0.4 + dice.f32() * 2.8) + way.perp() * (dice.f32() - 0.5) * foot.half * 3.0;
        let face = Vec2::from_angle((dice.f32() - 0.5) * 1.8).rotate(way);
        card(shape, Vec3::new(at.x, high(at) + size * 0.32, at.y), face, Vec2::new(size, size * 0.8), LinearRgba::new(0.0, dice.f32(), 0.0, 2.0));
    }
}

/// A round surface: rings from the middle to the rim. `look` gives height and colour of a place, 0 in the middle to 1.
fn disc(shape: &mut Shape, at: Vec2, count: usize, rim: &dyn Fn(usize) -> f32, look: &dyn Fn(Vec2, f32) -> (f32, LinearRgba)) {
    let mut net = Vec::new();
    for out in [0.0, 0.35, 0.65, 0.88, 1.0] {
        for i in 0..=count {
            let k = i % count;
            let p = at + Vec2::from_angle(k as f32 / count as f32 * TAU) * rim(k) * out;
            let (y, color) = look(p, out);
            net.push((Vec3::new(p.x, y, p.y), Vec3::Y, color, Vec2::new(out, i as f32 / count as f32)));
        }
    }
    shape.net(&net, count + 1, |_| true);
}

/// A soft puff that looks towards `face`.
fn card(shape: &mut Shape, at: Vec3, face: Vec2, size: Vec2, color: LinearRgba) {
    let n = Vec3::new(face.x, 0.0, face.y);
    let (right, up) = (Vec3::Y.cross(n) * size.x / 2.0, Vec3::Y * size.y / 2.0);
    let uv = [Vec2::new(-1.0, -1.0), Vec2::new(1.0, -1.0), Vec2::ONE, Vec2::new(-1.0, 1.0)];
    shape.smooth_quad(uv.map(|c| at + right * c.x + up * c.y), [n; 4], uv, color);
}

/// The smoke of the big volcano, a stack of puffs that leans with the wind.
fn plume(shape: &mut Shape, crater: Vec3, track: &Track) {
    let mut dice = dice(0, 0, track.seed ^ 0x54_0c_e0);
    let start = track.nodes[0].pos.as_vec3();
    let face = (start - crater).xz().normalize_or(Vec2::Y);
    let lean = face.perp() * if dice.bool() { 1.0 } else { -1.0 };
    const PUFFS: usize = 22;
    for i in 0..PUFFS {
        let t = i as f32 / (PUFFS - 1) as f32;
        let wide = 110.0 + 430.0 * t.powf(0.8) + dice.f32() * 60.0;
        let side = lean * (620.0 * t.powf(1.7) + (dice.f32() - 0.5) * wide * 0.35) + face * (dice.f32() - 0.5) * 60.0;
        let at = crater + Vec3::new(side.x, 20.0 + 620.0 * t.powf(0.75), side.y);
        card(shape, at, face, Vec2::new(wide, wide * 0.85), LinearRgba::new(1.0 - t * 0.45, dice.f32(), (1.0 - t * 5.0).max(0.0), 2.0));
    }
}
