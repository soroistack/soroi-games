//! The big moments of a track: a train over the road, a ship that sails by, rocks that fall beside the road, balloons, a
//! storm that breaks. Each comes at a fixed second of the race, so every run sees the same. They are only to look at: no
//! car can feel them, and they keep off the road.

use std::f32::consts::{PI, TAU};
use crate::threads::JoinHandle;

use bevy::light::NotShadowCaster;
use bevy::prelude::*;
use tenths_sim::car::HZ;
use tenths_sim::ground::{Kind as Stands, Land, Thing};
use tenths_sim::track::Track;
use tenths_sim::weather::Bolt;

use crate::fx::{Bits, fountain, smoke, spark};
use crate::game::{Drive, Seat, Seen};
use crate::library::Library;
use crate::moving::beam;
use crate::noise::smoothstep;
use crate::road::coral;
use crate::scenery::{balloon, covers, rock};
use crate::screens::sites;
use crate::shape::{Shape, Skin, on, rgb};
use crate::shot::Shot;
use crate::sound::Loud;
use crate::synth::{Kind, Strike};
use crate::weather::Air;
use crate::world::{Ground, Now, Soil};

pub struct MomentsPlugin;

impl Plugin for MomentsPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Moments>().add_systems(Update, (raise, play).chain());
    }
}

/// Metres from the road up to the rails of a bridge, and from the middle of the bridge to its ends.
const DECK: f32 = 15.0;
const SPAN: f32 = 130.0;
const WAGON: f32 = 12.4;
/// How far from the middle of the road a rock comes to rest.
const REST: f32 = 18.5;
/// How far a ship sails to both sides of its place.
const LANE: f32 = 230.0;
/// Seconds that a lump of lava flies.
const THROW: f32 = 3.6;

#[derive(Clone, Copy, PartialEq, Debug)]
enum Show {
    Train,
    Rocks,
    Ship,
    /// Hot air, or lanterns made of paper.
    Balloons(bool),
    /// Jets with coloured smoke, or geese.
    Flight(bool),
    Fireworks,
    Eruption,
    Storm,
}

/// One thing that happens.
#[derive(Clone, Debug, PartialEq)]
struct Moment {
    show: Show,
    /// Seconds after the start.
    at: f32,
    spot: Vec3,
    way: Vec3,
    /// From where to where each of its pieces goes.
    paths: Vec<[Vec3; 2]>,
}

#[derive(Resource, Default)]
struct Moments {
    track: String,
    ground: Option<AssetId<Ground>>,
    all: Vec<Moment>,
    /// The second of the race at the last frame.
    was: f32,
}

/// Everything built for the moments of the track in view.
#[derive(Component)]
struct Prop;

/// Something that moves: which moment it belongs to, and its number there.
#[derive(Component)]
struct Piece(usize, usize);

/// What suits a land, the best first: early in the race and late in it.
fn wishes(land: Land) -> [&'static [Show]; 2] {
    use Show::*;
    match land {
        Land::Coast => [&[Ship, Flight(false)], &[Balloons(false), Flight(true)]],
        Land::Alps => [&[Train, Flight(false)], &[Rocks, Balloons(false), Flight(true)]],
        Land::Canyon => [&[Rocks, Balloons(false), Flight(true)], &[Train, Balloons(false), Flight(false)]],
        Land::Autumn => [&[Flight(false)], &[Train, Balloons(false), Flight(true)]],
        Land::Winter => [&[Rocks, Flight(false)], &[Train, Flight(true)]],
        Land::City => [&[Train, Flight(true)], &[Fireworks]],
        Land::Metro => [&[Train, Flight(true)], &[Fireworks]],
        Land::Timber => [&[Train, Flight(false)], &[Rocks, Balloons(false), Flight(true)]],
        Land::Gorge => [&[Rocks, Balloons(false), Flight(true)], &[Train, Balloons(false), Flight(false)]],
        // A plane takes off beside the car already.
        Land::Airfield => [&[Balloons(false)], &[Train, Balloons(false)]],
        Land::Lagoon => [&[Ship, Balloons(false), Flight(false)], &[Flight(true)]],
        Land::Port => [&[Ship, Flight(false)], &[Fireworks]],
        Land::Volcano => [&[Eruption, Flight(true)], &[Rocks, Eruption, Flight(false)]],
        Land::Blossom => [&[Train, Flight(false)], &[Balloons(true), Flight(false)]],
        Land::Salt => [&[Balloons(false), Flight(false)], &[Storm, Flight(true)]],
        Land::Summit => [&[Flight(true)], &[Rocks, Balloons(false), Flight(false)]],
    }
}

/// When what happens where. `when` tells how long the auto driver needs to each node.
fn plan(track: &Track, when: &[f32]) -> Vec<Moment> {
    let whole = when.last().copied().unwrap_or(0.0);
    let roofs = covers(track);
    let mut all = Vec::new();
    for (share, wishes) in [0.36, 0.76].into_iter().zip(wishes(track.ground.land)) {
        let off = |i: usize| (when[i] - whole * share).abs();
        let mut ways: Vec<usize> = (track.start.node + 10..when.len()).step_by(4).filter(|&i| off(i) < whole * 0.17).collect();
        ways.sort_by(|&a, &b| off(a).total_cmp(&off(b)));
        let found = wishes.iter().find_map(|&show| {
            // One storm is enough.
            if show == Show::Storm && track.weather.is_some() {
                return None;
            }
            // People are a little slower than the auto driver.
            ways.iter().find_map(|&i| Some(Moment { at: when[i] * 1.07, ..stage(track, &roofs, show, track.on_ring(i))? }))
        });
        all.extend(found);
    }
    all
}

fn high(track: &Track, p: Vec3) -> f32 {
    track.ground.high(p.x as f64, p.z as f64) as f32
}

/// Metres to the edge of the nearest road.
fn away(track: &Track, p: Vec3) -> f32 {
    track.ground.away(p.x as f64, p.z as f64) as f32
}

/// Sets the scene at a node, if there is room for it.
fn stage(track: &Track, roofs: &[(usize, usize)], show: Show, i: usize) -> Option<Moment> {
    let n = &track.nodes[i];
    let at = n.pos.as_vec3();
    let ahead = n.fwd.as_vec3().with_y(0.0).normalize_or(Vec3::NEG_Z);
    let right = ahead.cross(Vec3::Y);
    let mut dice = fastrand::Rng::with_seed(track.seed ^ ((i as u64) << 8) ^ 0x5110);
    let moment = |spot: Vec3, way: Vec3, paths: Vec<[Vec3; 2]>| Moment { show, at: 0.0, spot, way, paths };
    match show {
        Show::Train => crossing(track, roofs, i).then(|| moment(at + Vec3::Y * DECK, right, Vec::new())),
        Show::Rocks => [1.0f32, -1.0].into_iter().find_map(|side| {
            // The land has to rise beside the road, and no other road may lie in the way.
            let line = |along: f32, out: f32| {
                let p = at + ahead * along + right * side * out;
                p.with_y(high(track, p))
            };
            let top = [66.0f32, 58.0, 50.0, 42.0].into_iter().find(|&out| {
                [-20.0f32, 0.0, 20.0].iter().all(|&along| line(along, out).y > at.y + 9.0)
                    && (0..=8).all(|k| {
                        let out = REST + (out - REST) * k as f32 / 8.0;
                        [-24.0f32, 0.0, 24.0].iter().all(|&along| away(track, line(along, out)) > 7.0)
                    })
            })?;
            let paths = (0..11)
                .map(|k| {
                    let along = (k as f32 - 5.0) * 4.2 + dice.f32() * 2.0 - 1.0;
                    [line(along * 0.7, top - dice.f32() * 6.0), line(along, REST + 0.5 + dice.f32() * 5.0)]
                })
                .collect();
            Some(moment(at, right * -side, paths))
        }),
        Show::Ship => {
            let lane = |side: f32, out: f32| {
                (-12..=12).all(|k| {
                    let p = at + right * side * out + ahead * k as f32 * (LANE + 60.0) / 12.0;
                    high(track, p) < -1.0 && away(track, p) > 24.0
                })
            };
            let (side, out) = (4..15).flat_map(|k| [(1.0f32, k as f32 * 20.0), (-1.0, k as f32 * 20.0)]).find(|&(side, out)| lane(side, out))?;
            Some(moment((at + right * side * out + ahead * 15.0).with_y(0.0), ahead, Vec::new()))
        }
        Show::Balloons(paper) => {
            let (room, count) = if paper { (6.0, 12) } else { (13.0, 7) };
            let mut paths: Vec<[Vec3; 2]> = Vec::new();
            for _ in 0..160 {
                let side = if dice.bool() { 1.0 } else { -1.0 };
                let p = at + ahead * (dice.f32() * 190.0 - 10.0) + right * side * (26.0 + dice.f32() * 85.0);
                let foot = p.with_y(high(track, p));
                let free = |q: Vec3, r: f32| foot.xz().distance(q.xz()) > r;
                if paths.len() < count
                    && foot.y > 0.6
                    && away(track, foot) > room
                    && paths.iter().all(|q| free(q[0], room * 1.7))
                    && track.ground.things.iter().all(|t| free(t.foot.as_vec3(), room * 0.7 + t.radius as f32))
                {
                    paths.push([foot, foot + Vec3::Y * (60.0 + dice.f32() * 45.0)]);
                }
            }
            (paths.len() >= 4).then(|| moment(at, (right + ahead * 0.4).normalize(), paths))
        }
        Show::Flight(jets) => {
            let way = (right * 0.8 + ahead * 0.6).normalize();
            let middle = at + ahead * 90.0;
            let (half, over) = if jets { (24, 34.0) } else { (12, 17.0) };
            let top = (-half..=half).map(|k| high(track, middle + way * k as f32 * 20.0)).fold(at.y, f32::max);
            Some(moment(middle.with_y(top + over), way, Vec::new()))
        }
        Show::Fireworks => {
            let paths = (0..14)
                .map(|k| {
                    let side = if k % 2 == 0 { 1.0 } else { -1.0 };
                    let foot = at + ahead * (90.0 + dice.f32() * 120.0) + right * side * (45.0 + dice.f32() * 70.0);
                    let foot = foot.with_y(high(track, foot).max(0.0));
                    [foot, foot.with_y(foot.y.max(at.y) + 48.0 + dice.f32() * 36.0) + right * (dice.f32() * 20.0 - 10.0)]
                })
                .collect();
            Some(moment(at, ahead, paths))
        }
        Show::Eruption => {
            let vents = (1..7).flat_map(|a| (3..8).flat_map(move |o| [(a, o as f32), (a, -(o as f32))]));
            let vent = vents
                .map(|(a, out)| at + ahead * a as f32 * 30.0 + right * out * 20.0)
                .filter(|&p| away(track, p) > 40.0)
                .map(|p| p.with_y(high(track, p)))
                .max_by(|a, b| a.y.total_cmp(&b.y))?;
            let paths: Vec<[Vec3; 2]> = (0..60)
                .map(|_| vent + (Vec2::from_angle(dice.f32() * TAU) * (24.0 + dice.f32() * 50.0)).extend(0.0).xzy())
                .filter(|&p| away(track, p) > 12.0)
                .map(|p| [vent, p.with_y(high(track, p))])
                .take(16)
                .collect();
            Some(moment(vent, ahead, paths))
        }
        Show::Storm => Some(moment(at, ahead, Vec::new())),
    }
}

/// Whether a bridge for trains fits over the road here.
fn crossing(track: &Track, roofs: &[(usize, usize)], i: usize) -> bool {
    let n = &track.nodes[i];
    let along = |k: usize| if track.laps > 0 { k.abs_diff(i).min(track.round().saturating_sub(k.abs_diff(i))) } else { k.abs_diff(i) };
    if n.up.y < 0.97 || n.fwd.y.abs() > 0.12 || along(track.start.node) < 60 {
        return false;
    }
    if roofs.iter().any(|r| (r.0.saturating_sub(24)..r.1 + 24).contains(&i)) {
        return false;
    }
    let spot = n.pos.as_vec3() + Vec3::Y * DECK;
    let ahead = n.fwd.as_vec3().with_y(0.0).normalize();
    let way = ahead.cross(Vec3::Y);
    // Beside the bridge, or beyond its ends.
    let clear = |p: Vec3, wide: f32| (p - spot).dot(way).abs() > SPAN + 24.0 || (p - spot).dot(ahead).abs() > wide;
    let roads = track.nodes.iter().enumerate().all(|(k, m)| {
        let p = m.pos.as_vec3();
        // A car that flies or drives on its head needs all the air there is.
        let calm = along(k) > 70 || m.road && m.up.y > 0.8;
        calm && (along(k) < 30 || clear(p, 17.0) || p.y < spot.y - 13.0)
    });
    roads
        && track.ground.things.iter().all(|t| clear(t.foot.as_vec3(), 6.0 + t.radius as f32) || (t.foot.y + t.tall) as f32 + 3.0 < spot.y)
        && sites(track).iter().all(|s| clear(s.at, 20.0))
        && [-1.0f32, 1.0].into_iter().all(|s| away(track, spot + way * s * (SPAN + 8.0)) > 12.0)
}

impl Moment {
    /// Where a piece is `t` seconds after the moment. None when it is not there.
    fn place(&self, no: usize, t: f32) -> Option<Transform> {
        let level = Transform::from_translation(self.spot).looking_to(self.way, Vec3::Y);
        match self.show {
            Show::Train => {
                let s = t * 21.0 - 24.0 - no as f32 * WAGON;
                (s.abs() < SPAN + 8.0).then(|| level.with_translation(self.spot + self.way * s))
            }
            Show::Rocks => {
                let [from, to] = *self.paths.get(no)?;
                let late = no as f32 * 0.19 - 2.6;
                let u = ((t - late) / 3.3).clamp(0.0, 1.0);
                let go = u * u * (3.0 - 2.0 * u);
                let hop = (go * PI * 4.0).sin().abs() * 2.4 * (1.0 - u);
                let flat = from.lerp(to, go);
                let roll = go * from.distance(to) / size(no);
                let axis = Vec3::Y.cross(self.way).normalize_or(Vec3::X);
                Some(Transform::from_translation(flat + Vec3::Y * (hop + size(no) * 0.35)).with_rotation(Quat::from_axis_angle(axis, roll) * Quat::from_rotation_y(no as f32)))
            }
            Show::Ship => Some(level.with_translation(self.spot + self.way * (t * 11.0).clamp(-LANE, LANE))),
            Show::Balloons(paper) => {
                let [from, to] = *self.paths.get(no)?;
                let most = to.y - from.y;
                let s = (t + 6.0 - no as f32 * 0.7).max(0.0);
                let speed = if paper { 2.6 } else { 3.8 };
                // Slow to leave the ground, and slow again at the top.
                let climb = most * (1.0 - (-speed * s * (s / (s + 2.0)) / most).exp());
                let low = if paper { 1.0 } else { 3.7 };
                Some(Transform::from_translation(from + Vec3::Y * (low + climb) + self.way * climb * 0.45).with_rotation(Quat::from_rotation_y(s * 0.05 + no as f32)))
            }
            Show::Flight(jets) => {
                let (count, speed, gap, reach) = if jets { (JETS, 78.0, 11.0, 620.0) } else { (GEESE, 17.0, 2.7, 230.0) };
                let bird = no % count;
                let (row, side) = (bird.div_ceil(2) as f32, if bird % 2 == 0 { 1.0 } else { -1.0 });
                let s = t * speed - row * gap * 0.9;
                if s.abs() > reach {
                    return None;
                }
                let right = self.way.cross(Vec3::Y);
                let bob = if jets { 0.0 } else { (t * 1.3 + bird as f32 * 1.7).sin() * 0.5 };
                let mut place = level.with_translation(self.spot + self.way * s + right * side * row * gap + Vec3::Y * bob);
                if no >= count {
                    let beat = (t * 8.5 + bird as f32 * 0.9).sin();
                    place.scale.y = if beat.abs() < 0.05 { 0.05 } else { beat };
                }
                Some(place)
            }
            Show::Eruption => {
                let [from, to] = *self.paths.get(no)?;
                let u = (t - (no / 6) as f32 * 2.4 - no as f32 * 0.09) / THROW;
                let p = from.lerp(to, u.min(1.0)) + Vec3::Y * (150.0 * u * (1.0 - u)).max(0.0);
                (u > 0.0).then(|| Transform::from_translation(p).with_rotation(Quat::from_rotation_x(u.min(1.0) * 9.0)))
            }
            Show::Fireworks | Show::Storm => None,
        }
    }

    /// When which sound comes from where.
    fn sounds(&self) -> Vec<(f32, Kind, f32, Vec3)> {
        let here = self.spot;
        match self.show {
            Show::Train => vec![(-3.6, Kind::Horn, 0.55, here), (-2.7, Kind::Horn, 0.45, here), (-1.2, Kind::Thunder(160.0), 0.35, here)],
            Show::Rocks => {
                let mut all: Vec<_> = (0..self.paths.len()).map(|k| (k as f32 * 0.19 - 0.6 + (k % 3) as f32 * 0.35, Kind::Thud, 0.75, self.paths[k][1])).collect();
                all.push((-2.4, Kind::Thunder(220.0), 0.5, here));
                all
            }
            Show::Ship => vec![(-3.0, Kind::Horn, 0.8, here), (-1.3, Kind::Horn, 0.8, here)],
            Show::Balloons(true) => Vec::new(),
            Show::Balloons(false) => self.paths.iter().enumerate().map(|(k, p)| (k as f32 * 0.7 - 5.6, Kind::Whoosh, 0.45, p[0])).collect(),
            Show::Flight(true) => vec![(-0.9, Kind::Whoosh, 0.9, here), (-0.5, Kind::Thunder(120.0), 0.5, here)],
            Show::Flight(false) => Vec::new(),
            Show::Fireworks => self.paths.iter().enumerate().map(|(k, p)| (burst(k), Kind::Blast, 0.4, p[1])).collect(),
            Show::Eruption => (0..3).flat_map(|k| [(k as f32 * 2.4, Kind::Thunder(260.0), 0.8, here), (k as f32 * 2.4, Kind::Blast, 0.35, here)]).collect(),
            Show::Storm => Vec::new(),
        }
    }

    /// Smoke, dust and sparks between two frames.
    fn stir(&self, was: f32, t: f32, bits: &mut Bits) {
        let step = t - was;
        let often = |rate: f32| {
            let many = rate * step;
            many as usize + (fastrand::f32() < many.fract()) as usize
        };
        let any = |r: f32| (Vec3::new(fastrand::f32(), fastrand::f32(), fastrand::f32()) - 0.5) * 2.0 * r;
        match self.show {
            Show::Train => {
                if let Some(first) = self.place(0, t) {
                    for _ in 0..often(16.0) {
                        smoke(bits, first * Vec3::new(0.0, 5.3, -4.4), self.way * 9.0 + Vec3::Y * 5.0 + any(0.8), (0.9, 5.0), 2.8, LinearRgba::new(0.82, 0.83, 0.85, 0.50));
                    }
                }
            }
            Show::Rocks => {
                for no in 0..self.paths.len() {
                    let (Some(a), Some(b)) = (self.place(no, was), self.place(no, t)) else { continue };
                    if a.translation.distance_squared(b.translation) > 1e-4 {
                        for _ in 0..often(9.0) {
                            smoke(bits, b.translation + any(0.8), Vec3::Y * 1.4 + any(1.2), (1.0, 5.5), 2.4, LinearRgba::new(0.50, 0.46, 0.42, 0.42));
                        }
                    }
                }
            }
            Show::Ship if t.abs() < LANE / 11.0 => {
                let bow = self.place(0, t).map_or(self.spot, |p| p * Vec3::new(0.0, 0.4, -43.0));
                fountain(bits, bow, 4.0, 3.0, often(14.0));
            }
            Show::Balloons(false) => {
                for no in 0..self.paths.len() {
                    // The burner, in short bursts while it climbs.
                    let on = (t * 0.55 + no as f32 * 0.37).fract() < 0.35 && t > -7.0 && t < 14.0;
                    if on && let Some(p) = self.place(no, t) {
                        for _ in 0..often(26.0) {
                            spark(bits, p.translation - Vec3::Y * 1.6 + any(0.12), Vec3::Y * 9.0 + any(0.7), 0.42, 0.26, LinearRgba::new(9.0, 3.8, 0.9, 1.0));
                        }
                    }
                }
            }
            Show::Flight(true) => {
                let inks = [rgb(0.95, 0.96, 0.98), rgb(0.20, 0.50, 0.95), rgb(0.95, 0.30, 0.22), rgb(0.20, 0.50, 0.95), rgb(0.95, 0.30, 0.22)];
                for (no, ink) in inks.iter().enumerate() {
                    if t.abs() < 6.0 && let Some(p) = self.place(no, t) {
                        for _ in 0..often(15.0) {
                            smoke(bits, p * Vec3::new(0.0, 0.0, 6.0 + fastrand::f32() * 5.0), any(0.5), (1.4, 6.0), 4.2, ink.with_alpha(0.62));
                        }
                    }
                }
            }
            Show::Fireworks => {
                for (k, &[from, to]) in self.paths.iter().enumerate() {
                    let left = burst(k) - t;
                    if (0.0..1.3).contains(&left) {
                        for _ in 0..often(55.0) {
                            spark(bits, from.lerp(to, 1.0 - left / 1.3), any(1.5) - Vec3::Y * 4.0, 0.16, 0.5, LinearRgba::new(6.0, 3.6, 1.4, 1.0));
                        }
                    }
                    if was < burst(k) && t >= burst(k) {
                        let ink = [LinearRgba::rgb(8.0, 1.2, 0.8), LinearRgba::rgb(1.0, 5.0, 8.0), LinearRgba::rgb(8.0, 5.4, 1.2), LinearRgba::rgb(5.6, 1.6, 8.0), LinearRgba::rgb(1.6, 7.0, 2.4)][k % 5];
                        for _ in 0..90 {
                            let out = any(1.0).normalize_or(Vec3::Y);
                            spark(bits, to, out * (26.0 + fastrand::f32() * 7.0), 0.34, 1.3 + fastrand::f32() * 0.8, ink);
                        }
                    }
                }
            }
            Show::Eruption => {
                if (-2.0..16.0).contains(&t) {
                    for _ in 0..often(7.0) {
                        smoke(bits, self.spot + any(3.0), Vec3::Y * 26.0 + self.way * 4.0 + any(4.0), (7.0, 34.0), 6.0, LinearRgba::new(0.10, 0.085, 0.08, 0.66));
                    }
                }
                if (0.0..8.0).contains(&t) {
                    let strong = 1.0 - (t % 2.4) / 2.4;
                    for _ in 0..often(130.0 * strong) {
                        let out = any(1.0).with_y(0.0) * 15.0 + Vec3::Y * (24.0 + fastrand::f32() * 26.0 * strong);
                        spark(bits, self.spot + any(1.6), out, 0.55, 2.4, LinearRgba::new(11.0, 2.8, 0.45, 1.0));
                    }
                }
            }
            _ => {}
        }
    }

    /// What it is made of: each shape with the numbers of the pieces that look like it.
    fn shapes(&self, track: &Track) -> Vec<(Shape, Vec<usize>)> {
        let of = |build: &dyn Fn(&mut Shape)| {
            let mut shape = Shape::default();
            build(&mut shape);
            shape
        };
        match self.show {
            Show::Train => {
                let modern = track.ground.land == Land::City;
                vec![(of(&|s| if modern { tram(s, true) } else { engine(s) }), vec![0]), (of(&|s| if modern { tram(s, false) } else { wagon(s) }), (1..7).collect())]
            }
            Show::Rocks => (0..self.paths.len())
                .map(|no| {
                    let (r, tall) = (size(no) as f64 / 1.15, size(no) as f64 * 1.2);
                    let one = Thing { kind: Stands::Rock, foot: (Vec3::NEG_Y * tall as f32 * 0.22).as_dvec3(), radius: r, tall, turn: no as f64, long: 0.0 };
                    (of(&|s| rock(s, Land::Canyon, &one)), vec![no])
                })
                .collect(),
            Show::Ship => vec![(of(&ship), vec![0])],
            Show::Balloons(true) => {
                let mut dice = fastrand::Rng::with_seed(7);
                let mut shape = Shape::default();
                for _ in 0..8 {
                    lantern(&mut shape, Vec3::new(dice.f32() * 11.0 - 5.5, dice.f32() * 9.0, dice.f32() * 11.0 - 5.5), 0.8 + dice.f32() * 0.5);
                }
                vec![(shape, (0..self.paths.len()).collect())]
            }
            Show::Balloons(false) => {
                let white = rgb(0.94, 0.92, 0.86);
                [[coral(), white], [rgb(0.10, 0.45, 0.62), rgb(0.97, 0.78, 0.25)], [rgb(0.22, 0.52, 0.32), white]]
                    .into_iter()
                    .enumerate()
                    .map(|(k, colors)| (of(&|s| balloon(s, Vec3::ZERO, 13.0, colors)), (k..self.paths.len()).step_by(3).collect()))
                    .collect()
            }
            Show::Flight(true) => vec![(of(&jet), (0..JETS).collect())],
            Show::Flight(false) => vec![(of(&goose), (0..GEESE).collect()), (of(&wings), (GEESE..GEESE * 2).collect())],
            Show::Eruption => vec![(of(&|s| s.lathe(Vec3::NEG_Y * 1.1, Vec3::Y * 1.1, &[(0.0, 0.0), (0.15, 0.7), (0.5, 1.1), (0.85, 0.75), (1.0, 0.0)], 7, |_| LinearRgba::WHITE)), (0..self.paths.len()).collect())],
            Show::Fireworks | Show::Storm => Vec::new(),
        }
    }
}

const JETS: usize = 5;
const GEESE: usize = 9;

/// How big a rock is, from its middle.
fn size(no: usize) -> f32 {
    [1.5, 0.9, 1.9, 1.1, 0.7, 1.4][no % 6]
}

/// When a firework opens.
fn burst(k: usize) -> f32 {
    -2.0 + k as f32 * 0.95 + (k % 3) as f32 * 0.22
}

/// How dark a storm makes the sky at a second of the race, and its lightning. It breaks at `at`, first in direction `yaw`.
pub fn storm((at, yaw): (f64, f64), second: f64) -> (f64, [Bolt; 6]) {
    let t = (second - at) as f32;
    let dark = 0.84 * smoothstep(-8.0, -1.0, t) * (1.0 - smoothstep(13.0, 22.0, t));
    let bolts = [(0.0, 0.2, 320.0), (1.6, -0.6, 900.0), (3.7, 0.5, 520.0), (6.1, 1.6, 1300.0), (8.2, -0.3, 700.0), (11.6, 2.4, 1900.0)];
    (dark as f64, std::array::from_fn(|k| Bolt { at: at + bolts[k].0, yaw: yaw + bolts[k].1, far: bolts[k].2, seed: k as u64 * 137 + 41 }))
}

/// Builds the moments of the track that has come into view.
fn raise(
    mut commands: Commands,
    (now, soil, library, drive): (Res<Now>, Option<Res<Soil>>, Res<Library>, Option<Res<Drive>>),
    (mut own, mut air): (ResMut<Moments>, ResMut<Air>),
    // The track that a thread makes a plan for.
    (mut work, shot): (Local<Option<(String, JoinHandle<Vec<Moment>>)>>, Option<Res<Shot>>),
    old: Query<Entity, With<Prop>>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    let (Some(soil), Some(drive)) = (soil, drive) else { return };
    let Some(entry) = library.entries[drive.index].as_ref() else { return };
    let track = &*entry.track;
    let ground = soil.painted();
    // The land is built on a thread of its own, so it can come later.
    if now.track != track.id || own.track == track.id && own.ground == Some(ground.id()) {
        return;
    }
    let known = own.track == track.id;
    let starts = !known && work.as_ref().is_none_or(|w| w.0 != track.id);
    if known || starts {
        for e in &old {
            commands.entity(e).despawn();
        }
    }
    if starts {
        let (course, when) = (entry.track.clone(), entry.pilot.when.clone());
        *work = Some((track.id.clone(), crate::threads::spawn(move || plan(&course, &when))));
        *own = Moments::default();
        air.front = None;
    }
    if work.as_ref().is_some_and(|w| !w.1.is_finished()) && !shot.is_some_and(|s| s.waits()) {
        return;
    }
    let all = match work.take() {
        Some((_, plan)) => plan.join().expect("every track gets its moments"),
        None => own.all.clone(),
    };
    air.front = all.iter().find(|m| m.show == Show::Storm).map(|m| (m.at as f64, m.way.z.atan2(m.way.x) as f64));
    let hot = materials.add(StandardMaterial { base_color: Color::BLACK, emissive: LinearRgba::rgb(13.0, 3.0, 0.45), ..default() });
    for (i, moment) in all.iter().enumerate() {
        info!("{}: {:?} after {:.1} s", track.name, moment.show, moment.at);
        if moment.show == Show::Train {
            commands.spawn((Prop, Mesh3d(meshes.add(bridge(track, moment).mesh())), MeshMaterial3d(ground.clone()), Transform::default()));
        }
        for (shape, numbers) in moment.shapes(track) {
            let mesh = meshes.add(shape.mesh());
            for no in numbers {
                let mut one = commands.spawn((Prop, Piece(i, no), Mesh3d(mesh.clone()), Transform::default(), Visibility::Hidden));
                if moment.show == Show::Eruption {
                    one.insert(MeshMaterial3d(hot.clone()));
                } else {
                    one.insert(MeshMaterial3d(ground.clone()));
                }
                if !matches!(moment.show, Show::Train | Show::Rocks | Show::Balloons(false)) {
                    one.insert(NotShadowCaster);
                }
            }
        }
    }
    *own = Moments { track: track.id.clone(), ground: Some(ground.id()), all, was: 0.0 };
}

fn play(
    seats: Query<(&Seat, &Seen)>,
    mut own: ResMut<Moments>,
    mut pieces: Query<(&Piece, &mut Transform, &mut Visibility)>,
    mut bits: ResMut<Bits>,
    mut loud: MessageWriter<Loud>,
) {
    let Some((_, seen)) = seats.iter().min_by_key(|(s, _)| s.no) else { return };
    let now = (seen.tick / HZ as f64) as f32;
    let was = std::mem::replace(&mut own.was, now);
    for (Piece(which, no), mut place, mut shown) in &mut pieces {
        let to = own.all.get(*which).and_then(|m| m.place(*no, now - m.at));
        shown.set_if_neq(if to.is_some() { Visibility::Inherited } else { Visibility::Hidden });
        if let Some(to) = to {
            place.set_if_neq(to);
        }
    }
    // A jump in a replay throws nothing into the air.
    if now <= was || now - was > 0.4 {
        return;
    }
    for moment in &own.all {
        let (from, t) = (was - moment.at, now - moment.at);
        if t.abs() > 45.0 {
            continue;
        }
        moment.stir(from, t, &mut bits);
        for (at, kind, strong, place) in moment.sounds() {
            if from < at && t >= at {
                let to = place - seen.pos;
                let far = to.length();
                loud.write(Loud(Strike { kind, loud: strong / (1.0 + far / 160.0), wait: far / 340.0, pan: (seen.rot * Vec3::X).dot(to.normalize_or_zero()) * 0.8 }));
            }
        }
    }
}

fn painted(r: f32, g: f32, b: f32) -> LinearRgba {
    on(rgb(r, g, b), Skin::Painted)
}

fn dark() -> LinearRgba {
    painted(0.10, 0.11, 0.12)
}

fn glass() -> LinearRgba {
    on(rgb(0.12, 0.18, 0.23), Skin::Steel)
}

/// A bridge that goes into a tunnel at both ends, so the train comes from somewhere.
fn bridge(track: &Track, moment: &Moment) -> Shape {
    let mut shape = Shape::default();
    let turn = Transform::from_translation(moment.spot).looking_to(moment.way, Vec3::Y);
    let v = |x: f32, y: f32, along: f32| turn * Vec3::new(x, y, -along);
    let stone = on(LinearRgba::rgb(0.40, 0.37, 0.33), Skin::Concrete);
    let steel = on(LinearRgba::rgb(0.36, 0.38, 0.40), Skin::Steel);
    let mut block = |x: f32, y: f32, along: f32, size: Vec3, color: LinearRgba| shape.cuboid(turn * Transform::from_xyz(x, y, -along), size, color);
    block(0.0, -1.05, 0.0, Vec3::new(6.4, 1.5, SPAN * 2.0), stone);
    for side in [-1.0f32, 1.0] {
        block(side * 0.75, -0.18, 0.0, Vec3::new(0.12, 0.24, SPAN * 2.0), steel);
        block(side * 3.1, 0.25, 0.0, Vec3::new(0.35, 1.1, SPAN * 2.0), stone);
        // The mouth of the tunnel, in a tower that stands on the land.
        let along = side * (SPAN + 8.0);
        let low = high(track, v(0.0, 0.0, along)).min(moment.spot.y - 4.0) - 3.0 - moment.spot.y;
        block(0.0, (low + 9.0) / 2.0, along, Vec3::new(12.0, 9.0 - low, 16.0), stone);
        block(0.0, 9.3, along, Vec3::new(13.4, 1.0, 17.4), stone);
        block(0.0, 2.9, side * (SPAN - 0.05), Vec3::new(5.4, 6.2, 0.3), dark());
    }
    let mut struts = Vec::new();
    for k in 1..=(SPAN / 26.0) as i32 - 1 {
        for along in [-26.0 * k as f32, 26.0 * k as f32] {
            let foot = v(0.0, 0.0, along);
            if away(track, foot) < 5.0 {
                continue;
            }
            let low = high(track, foot).min(moment.spot.y - 3.0) - 3.0 - moment.spot.y;
            block(0.0, (low - 1.8) / 2.0, along, Vec3::new(4.0, -1.8 - low, 3.0), stone);
            struts.extend([-9.0f32, 9.0].map(|to| (v(0.0, -8.0, along), v(0.0, -1.7, along + to))));
        }
    }
    for (from, to) in struts {
        beam(&mut shape, from, to, 0.7, stone);
    }
    shape
}

fn bogies(shape: &mut Shape) {
    for z in [-3.6f32, 3.6] {
        shape.cuboid(Transform::from_xyz(0.0, 0.5, z), Vec3::new(2.1, 0.8, 2.8), dark());
    }
}

/// An old steam engine that looks to -Z.
fn engine(shape: &mut Shape) {
    let green = painted(0.08, 0.27, 0.19);
    let brass = painted(0.86, 0.64, 0.24);
    let red = on(coral(), Skin::Painted);
    for z in [-4.1f32, -1.9, 0.3, 2.5] {
        for side in [-1.0f32, 1.0] {
            shape.lathe(Vec3::new(side * 0.75, 0.75, z), Vec3::new(side * 1.05, 0.75, z), &[(0.0, 0.0), (0.0, 0.85), (1.0, 0.80), (1.0, 0.0)], 14, |_| red);
        }
    }
    shape.cuboid(Transform::from_xyz(0.0, 1.45, 0.0), Vec3::new(2.5, 0.4, 11.0), dark());
    shape.lathe(Vec3::new(0.0, 2.8, 2.2), Vec3::new(0.0, 2.8, -5.4), &[(0.0, 1.2), (0.3, 1.2), (0.3, 1.25), (0.33, 1.25), (0.33, 1.2), (0.9, 1.2), (0.9, 1.26), (1.0, 1.1), (1.0, 0.0)], 18, |k| if k == 3 || k == 6 { brass } else { green });
    shape.lathe(Vec3::new(0.0, 3.7, -4.4), Vec3::new(0.0, 5.3, -4.4), &[(0.0, 0.38), (0.7, 0.34), (0.8, 0.52), (1.0, 0.52), (1.0, 0.2)], 12, |_| dark());
    shape.lathe(Vec3::new(0.0, 3.8, -1.6), Vec3::new(0.0, 4.6, -1.6), &[(0.0, 0.5), (0.6, 0.5), (1.0, 0.0)], 12, |_| brass);
    shape.cuboid(Transform::from_xyz(0.0, 3.1, 3.9), Vec3::new(2.8, 3.0, 3.2), green);
    shape.cuboid(Transform::from_xyz(0.0, 3.7, 3.7), Vec3::new(2.88, 1.1, 1.9), glass());
    shape.cuboid(Transform::from_xyz(0.0, 4.75, 3.9), Vec3::new(3.2, 0.2, 4.0), dark());
    shape.cuboid(Transform::from_xyz(0.0, 1.0, -5.7), Vec3::new(2.6, 0.7, 0.4), red);
    shape.lathe(Vec3::new(0.0, 3.0, -5.3), Vec3::new(0.0, 3.0, -5.8), &[(0.0, 0.3), (1.0, 0.34), (1.0, 0.0)], 12, |k| if k == 0 { brass } else { painted(1.0, 0.96, 0.82) });
}

fn wagon(shape: &mut Shape) {
    let (red, cream) = (on(coral(), Skin::Painted), painted(0.93, 0.88, 0.76));
    bogies(shape);
    shape.cuboid(Transform::from_xyz(0.0, 1.9, 0.0), Vec3::new(2.8, 1.8, 11.4), red);
    shape.cuboid(Transform::from_xyz(0.0, 3.4, 0.0), Vec3::new(2.78, 1.2, 11.38), cream);
    for k in 0..6 {
        shape.cuboid(Transform::from_xyz(0.0, 3.35, k as f32 * 1.75 - 4.375), Vec3::new(2.86, 0.8, 1.25), glass());
    }
    shape.cuboid(Transform::from_xyz(0.0, 4.12, 0.0), Vec3::new(3.0, 0.24, 11.6), dark());
    shape.cuboid(Transform::from_xyz(0.0, 4.35, 0.0), Vec3::new(1.7, 0.24, 11.0), dark());
}

/// A city train. The first one has a slanted front.
fn tram(shape: &mut Shape, front: bool) {
    let (white, blue) = (painted(0.90, 0.91, 0.92), painted(0.12, 0.42, 0.72));
    bogies(shape);
    let nose = if front { 2.0 } else { 0.0 };
    let v = |x: f32, y: f32, z: f32| Vec3::new(x, y, z);
    let h = 1.45;
    shape.hexa([v(-h, 0.9, 5.8), v(h, 0.9, 5.8), v(h, 0.9, -5.8), v(-h, 0.9, -5.8), v(-h, 4.2, 5.8), v(h, 4.2, 5.8), v(h, 4.2, -5.8 + nose), v(-h, 4.2, -5.8 + nose)], white);
    shape.cuboid(Transform::from_xyz(0.0, 3.0, nose * 0.6), Vec3::new(2.96, 1.1, 11.0 - nose * 1.4), glass());
    shape.cuboid(Transform::from_xyz(0.0, 1.5, 0.1), Vec3::new(2.96, 0.35, 11.2), blue);
    if front {
        shape.quad([v(-1.2, 2.2, -5.12), v(-1.2, 3.8, -4.15), v(1.2, 3.8, -4.15), v(1.2, 2.2, -5.12)], glass());
    }
}

/// A white ship of ninety metres that floats at y 0 and looks to -Z.
fn ship(shape: &mut Shape) {
    let (white, navy, red) = (painted(0.94, 0.93, 0.90), painted(0.07, 0.16, 0.30), on(coral(), Skin::Painted));
    // From the bow: how far along, how wide and how high the side is.
    let ribs = [(-45.0, 0.3, 11.5), (-39.0, 3.2, 10.8), (-30.0, 6.0, 10.0), (-18.0, 7.8, 9.2), (30.0, 8.0, 9.0), (41.0, 7.2, 9.0), (45.0, 6.2, 9.0)];
    for pair in ribs.windows(2) {
        let ((az, aw, ah), (bz, bw, bh)) = (pair[0], pair[1]);
        for (low, high, thin, color) in [(-3.0f32, 0.7f32, 0.80f32, red), (0.7, 6.0, 0.92, navy), (6.0, 99.0, 1.0, white)] {
            let next = if high > 5.0 { 1.0 } else { 0.92 };
            for side in [-1.0f32, 1.0] {
                let a = [Vec3::new(side * aw * thin, low, az), Vec3::new(side * aw * next, high.min(ah), az)];
                let b = [Vec3::new(side * bw * thin, low, bz), Vec3::new(side * bw * next, high.min(bh), bz)];
                shape.quad(if side > 0.0 { [b[0], a[0], a[1], b[1]] } else { [a[0], b[0], b[1], a[1]] }, color);
            }
        }
        shape.quad([Vec3::new(-bw, bh - 0.6, bz), Vec3::new(bw, bh - 0.6, bz), Vec3::new(aw, ah - 0.6, az), Vec3::new(-aw, ah - 0.6, az)], painted(0.52, 0.40, 0.28));
    }
    shape.quad([Vec3::new(-5.0, -3.0, 45.0), Vec3::new(5.0, -3.0, 45.0), Vec3::new(6.2, 9.0, 45.0), Vec3::new(-6.2, 9.0, 45.0)], navy);
    for k in 0..4 {
        let k = k as f32;
        let (y, long, wide) = (10.0 + k * 2.9, 58.0 - k * 7.0, 13.6 - k * 1.2);
        shape.cuboid(Transform::from_xyz(0.0, y, 6.0 + k), Vec3::new(wide, 2.9, long), white);
        shape.cuboid(Transform::from_xyz(0.0, y + 0.2, 6.0 + k), Vec3::new(wide + 0.12, 1.1, long - 3.0), glass());
        for i in 0..14 {
            let z = 6.0 + k + (i as f32 / 13.0 - 0.5) * (long - 4.0);
            shape.cuboid(Transform::from_xyz(0.0, y + 0.2, z), Vec3::new(wide + 0.2, 1.2, 0.5), white);
        }
        shape.cuboid(Transform::from_xyz(0.0, y + 1.5, 6.0 + k), Vec3::new(wide + 1.0, 0.16, long + 1.4), white);
    }
    // The bridge looks over the bow.
    shape.cuboid(Transform::from_xyz(0.0, 21.6, -9.0), Vec3::new(17.0, 2.6, 5.0), white);
    shape.cuboid(Transform::from_xyz(0.0, 21.9, -9.1), Vec3::new(17.1, 1.0, 5.0), glass());
    for z in [6.0f32, 17.0] {
        shape.lathe(Vec3::new(0.0, 21.0, z), Vec3::new(0.0, 29.0, z + 1.6), &[(0.0, 2.3), (0.55, 2.0), (0.55, 2.05), (0.82, 1.9), (0.82, 1.92), (1.0, 1.8), (1.0, 0.0)], 18, |k| if k == 2 || k == 3 { white } else { red });
    }
    shape.tube(Vec3::new(0.0, 22.0, -7.0), Vec3::new(0.0, 32.0, -6.0), 0.18, white);
}

fn lantern(shape: &mut Shape, at: Vec3, size: f32) {
    let paper = on(rgb(1.0, 0.56, 0.17), Skin::Paper);
    shape.lathe(at, at + Vec3::Y * 1.5 * size, &[(0.0, 0.42 * size), (0.45, 0.62 * size), (0.85, 0.55 * size), (1.0, 0.0)], 9, |_| paper);
    shape.lathe(at - Vec3::Y * 0.08, at, &[(0.0, 0.0), (0.0, 0.44 * size), (1.0, 0.44 * size)], 9, |_| painted(0.25, 0.13, 0.08));
}

/// A thin plate that can be seen from both sides.
fn plate(shape: &mut Shape, [a, b, c]: [Vec3; 3], color: LinearRgba) {
    shape.triangle([a, b, c], color);
    shape.triangle([a, c, b], color);
}

fn jet(shape: &mut Shape) {
    let (white, blue) = (painted(0.93, 0.94, 0.95), painted(0.10, 0.30, 0.66));
    shape.lathe(Vec3::new(0.0, 0.0, 5.6), Vec3::new(0.0, 0.0, -7.0), &[(0.0, 0.0), (0.0, 0.55), (0.12, 0.85), (0.55, 0.95), (0.80, 0.62), (0.94, 0.26), (1.0, 0.0)], 14, |_| white);
    shape.lathe(Vec3::new(0.0, 0.72, 0.6), Vec3::new(0.0, 0.52, -4.6), &[(0.0, 0.0), (0.25, 0.42), (0.7, 0.48), (1.0, 0.0)], 10, |_| glass());
    for side in [-1.0f32, 1.0] {
        let v = |x: f32, y: f32, z: f32| Vec3::new(x * side, y, z);
        plate(shape, [v(0.7, -0.1, -2.6), v(0.7, -0.1, 3.4), v(5.4, -0.1, 3.6)], blue);
        plate(shape, [v(0.7, -0.1, -2.6), v(5.4, -0.1, 3.6), v(5.4, -0.1, 2.4)], blue);
        plate(shape, [v(0.4, 0.1, 3.6), v(0.4, 0.1, 5.8), v(2.7, 0.1, 5.9)], white);
    }
    plate(shape, [Vec3::new(0.0, 0.6, 2.2), Vec3::new(0.0, 0.6, 5.6), Vec3::new(0.0, 3.3, 5.9)], blue);
}

fn goose(shape: &mut Shape) {
    let (grey, black) = (painted(0.46, 0.41, 0.36), painted(0.06, 0.06, 0.06));
    shape.lathe(Vec3::new(0.0, 0.0, 0.95), Vec3::new(0.0, 0.0, -0.75), &[(0.0, 0.0), (0.12, 0.10), (0.45, 0.27), (0.8, 0.22), (1.0, 0.09)], 10, |_| grey);
    shape.lathe(Vec3::new(0.0, 0.0, -0.7), Vec3::new(0.0, 0.12, -1.75), &[(0.0, 0.10), (0.75, 0.065), (0.82, 0.11), (0.93, 0.10), (1.0, 0.0)], 8, |_| black);
}

/// Wings at the top of their beat. A scale of -1 brings them to the bottom of it.
fn wings(shape: &mut Shape) {
    let (grey, black) = (painted(0.40, 0.35, 0.31), painted(0.10, 0.09, 0.09));
    for side in [-1.0f32, 1.0] {
        let v = |x: f32, y: f32, z: f32| Vec3::new(x * side, y, z);
        plate(shape, [v(0.1, 0.05, -0.35), v(0.1, 0.05, 0.35), v(1.1, 0.50, 0.25)], grey);
        plate(shape, [v(0.1, 0.05, -0.35), v(1.1, 0.50, 0.25), v(1.1, 0.50, -0.45)], grey);
        plate(shape, [v(1.1, 0.50, -0.45), v(1.1, 0.50, 0.25), v(2.2, 0.85, 0.20)], black);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_track_has_moments_that_keep_off_the_road() {
        for index in [1, 2, 7, 9, 12] {
            let track = tenths_sim::tracks::build(index);
            let when: Vec<f32> = (0..track.nodes.len()).map(|i| i as f32 / 35.0).collect();
            let all = plan(&track, &when);
            assert_eq!(all.len(), 2, "{}", track.name);
            assert_eq!(all, plan(&track, &when), "{}", track.name);
            for moment in all.iter().filter(|m| m.show == Show::Rocks) {
                assert!(moment.paths.iter().flatten().all(|p| away(&track, *p) > 4.0), "{}", track.name);
            }
        }
    }
}
