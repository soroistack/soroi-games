//! What lies around the track: the land with its trees, houses and rocks, islands and boats where there is a sea, and a
//! grandstand at the start.

use bevy::prelude::*;
use serde::{Deserialize, Serialize};
use tenths_sim::ground::{Kind, Land as Region, Thing};
use tenths_sim::track::Track;

use crate::circuits::{self, Act};
use crate::crew;
use crate::folk::{Folks, Role};
use crate::journeys;
use crate::noise::{fbm2, rows, smoothstep};
use crate::road::{coral, pillar_nodes};
use crate::scenery::{self, balloon, far_tree};
use crate::shape::{Shape, Skin, on, rgb};
use crate::streetlife::{self, Life};
use crate::world::done;
use crate::{cliffs, far, field, flora, places, river, sights, terrain, town, undergrowth};

struct Island {
    at: Vec2,
    radius: f32,
    tall: f32,
    seed: f32,
}

/// A full tree: which one, and whether you ever come near it.
#[derive(Clone, Serialize, Deserialize)]
pub struct Tree {
    pub which: usize,
    pub foot: Vec3,
    pub tall: f32,
    pub turn: f32,
    pub close: bool,
}

#[derive(Default)]
pub struct Land {
    /// The land and the islands. They throw no shadows.
    pub ground: Shape,
    /// The edge of the world.
    pub far: Shape,
    /// Faces of rock on steep ground.
    pub cliffs: Shape,
    /// Streams, falls, mist and smoke.
    pub river: Shape,
    /// Houses, rocks, boats and the grandstand.
    pub things: Shape,
    /// Everybody who watches.
    pub folk: Folks,
    /// Every tree in a few faces.
    pub woods: Shape,
    /// White light in roofs over the road.
    pub glow: Shape,
    /// The lamps over the stands.
    pub heads: Vec<Vec3>,
    pub trees: Vec<Tree>,
    /// Blades and flowers beside the road.
    pub grass: Shape,
    /// Ferns, bushes and tall flowers.
    pub near: Shape,
    /// What moves beside the road.
    pub life: Life,
    /// Where the crowd is.
    pub stands: Vec<Vec3>,
    /// Hubs of the wind turbines and where they face.
    pub rotors: Vec<(Vec3, f32)>,
    /// What moves by itself: a shape, and what each one of it does.
    pub sights: Vec<(Shape, Vec<Act>)>,
    /// How shallow the water is around the track, row by row, with the corner and size of that picture.
    pub chart: Vec<u8>,
    pub chart_at: Vec3,
}

pub const CHART: usize = 1024;

impl Island {
    /// Height of the ground, well below zero out at sea.
    fn high(&self, p: Vec2) -> f32 {
        let d = p - self.at;
        let far = d.length();
        if far > self.radius * 1.9 + 30.0 {
            return -9.0;
        }
        let way = d / far.max(0.01);
        let edge = 0.72 + 0.56 * fbm2(way * 1.3 + self.seed, 3);
        let rough = fbm2(p / 17.0 + self.seed, 4) - 0.5;
        let inside = 1.0 - far / (self.radius * edge);
        if inside < 0.0 {
            // The beach goes on under water.
            return (inside * self.radius * 0.42 + rough * 1.2).clamp(-9.0, 0.0);
        }
        let step = |a: f32, b: f32| smoothstep(a, b, inside + rough * 0.16);
        // On one side cliffs in steps, on the other a slope down to the water.
        let steep = smoothstep(0.40, 0.62, fbm2(way * 1.1 + self.seed * 1.7 + 4.0, 2));
        let cliffs = step(0.02, 0.09) * 0.46 + step(0.20, 0.27) * 0.30 + step(0.45, 0.58) * 0.24;
        let slope = smoothstep(0.0, 0.9, inside).powf(0.8);
        let small = (fbm2(p / 6.0 + self.seed, 3) - 0.5) * 1.6 * smoothstep(0.0, 0.25, inside);
        self.tall * (slope + (cliffs - slope) * steep) * (1.0 + rough * 0.5) + small + inside * 0.8
    }

    fn mesh(&self, shape: &mut Shape, most: usize) {
        let reach = self.radius * 1.36;
        let count = ((reach * 0.95) as usize).clamp(26, most);
        let cell = reach * 2.0 / count as f32;
        let columns = count + 1;
        let place = |i: usize| self.at - reach + Vec2::new((i % columns) as f32, (i / columns) as f32) * cell;
        let high: Vec<f32> = (0..columns * columns).map(|i| self.high(place(i))).collect();
        let points: Vec<_> = (0..columns * columns)
            .map(|i| {
                let p = place(i);
                let e = (cell * 0.5).min(1.2);
                let slope = |d: Vec2| (self.high(p + d) - self.high(p - d)) / (2.0 * e);
                let n = Vec3::new(-slope(Vec2::X * e), 1.0, -slope(Vec2::Y * e)).normalize();
                (Vec3::new(p.x, high[i], p.y), n, on(LinearRgba::BLACK, Skin::Land), Vec2::ZERO)
            })
            .collect();
        // Rows run towards +z, so the faces are turned over to look up.
        let mirrored: Vec<_> = (0..columns).flat_map(|y| (0..columns).rev().map(move |x| y * columns + x)).map(|i| points[i]).collect();
        shape.net(&mirrored, columns, |i| {
            let at = |i: usize| mirrored[i].0.y;
            at(i).max(at(i + 1)).max(at(i + columns)).max(at(i + columns + 1)) > -2.5
        });
    }
}

/// The parts that do not need each other are made side by side, so nobody waits long for a track.
pub fn build(track: &Track) -> Land {
    let rivers = river::find(track);
    let net = terrain::Net::new(track, &rivers);
    crate::threads::scope(|scope| {
        let ground = scope.spawn(|| terrain::build(&net));
        let far = scope.spawn(|| far::build(track));
        let cliffs = scope.spawn(|| cliffs::build(track));
        let peaks = scope.spawn(|| crate::crags::peaks(track, &net));
        let river = scope.spawn(|| rivers.mesh(track));
        let plants = scope.spawn(|| undergrowth::grow(track, &rivers, &net));
        let town = scope.spawn(|| {
            let town = places::build(track, &rivers);
            (streetlife::plan(track, &town), town)
        });
        let (mut land, islands) = furnish(track, &net);
        let chart = scope.spawn(move || chart(track, &islands));
        let mut all = done(ground);
        all.add(done(peaks), Transform::IDENTITY);
        all.add(std::mem::replace(&mut land.ground, Shape::default()), Transform::IDENTITY);
        let (life, town) = done(town);
        let plants = done(plants);
        (land.ground, land.far, land.cliffs, land.river, land.life) = (all, done(far), done(cliffs), done(river), life);
        (land.grass, land.near) = (plants.grass, plants.near);
        land.things.add(plants.stones, Transform::IDENTITY);
        land.things.add(town.solid, Transform::IDENTITY);
        land.glow.add(town.glow, Transform::IDENTITY);
        (land.chart, land.chart_at) = done(chart);
        land
    })
}

/// Everything that stands on the land, and the islands around it. Those that matter for the water come back too.
fn furnish(track: &Track, net: &terrain::Net) -> (Land, Vec<Island>) {
    let mut dice = fastrand::Rng::with_seed(track.seed ^ 0x15_1a_4d);
    let mut land = Land::default();
    let (mut lo, mut hi) = (Vec2::MAX, Vec2::MIN);
    for n in &track.nodes {
        let p = Vec2::new(n.pos.x as f32, n.pos.z as f32);
        lo = lo.min(p);
        hi = hi.max(p);
    }
    let screens = crate::screens::sites(track);
    let clear = |p: Vec2, room: f32| {
        track.nodes.iter().step_by(3).all(|n| Vec2::new(n.pos.x as f32, n.pos.z as f32).distance(p) > room + (n.half as f32 - 12.0).max(0.0))
            && screens.iter().all(|s| s.at.xz().distance_squared(p) > (room + 9.0).powi(2))
    };
    let ground = &track.ground;
    let region = ground.land;
    let mut count = 0;
    let cold = region == Region::Winter;
    for t in &ground.things {
        match t.kind {
            Kind::Rock => scenery::rock(&mut land.things, region, t),
            Kind::House if matches!(region, Region::City | Region::Metro) => town::building(&mut land.things, &mut land.glow, t),
            Kind::House => scenery::house(&mut land.things, region, t),
            Kind::Lamp => scenery::lamp(&mut land.things, &mut land.glow, t),
            Kind::Sign => scenery::sign(&mut land.things, &mut land.glow, t),
            Kind::Prop(what) => field::prop(&mut land.things, &mut land.glow, region, t, what),
            Kind::Crowd => {
                crowd(&mut land.things, &mut land.folk, t, cold);
                land.stands.push(t.foot.as_vec3());
            }
            Kind::Tree => {
                count += 1;
                // It stands in the land you see, also where that is coarse.
                let foot = t.foot.as_vec3();
                let foot = foot.with_y(foot.y.min(net.high(foot.xz())));
                let turn = t.turn as f32;
                let luck = ((t.foot.x * 12.9898 + t.foot.z * 78.233).sin() * 43758.5453).fract().abs() as f32;
                // Most of what grows in a canyon are cacti.
                let kind = flora::pick(track.seed, region, foot, luck).filter(|_| !matches!(region, Region::Canyon | Region::Gorge) || (turn * 5.3).fract() < 0.45);
                let (which, tall) = match kind {
                    Some((which, high)) => {
                        let tall = t.tall as f32 * high;
                        flora::far(&mut land.woods, which, foot, tall, turn);
                        (which, tall)
                    }
                    None => {
                        far_tree(&mut land.woods, region, &Thing { foot: foot.as_dvec3(), ..*t }, count);
                        if region != Region::Lagoon {
                            continue;
                        }
                        (flora::COUNT + count % 3, t.tall as f32)
                    }
                };
                let close = ground.away(t.foot.x, t.foot.z) < 55.0;
                if close || !clear(foot.xz(), 170.0) {
                    land.trees.push(Tree { which, foot: foot - Vec3::Y * 0.2, tall, turn, close });
                }
            }
        }
    }
    scenery::cover(&mut land.things, &mut land.glow, track);
    // Around the peaks lie clouds, not water.
    let sea = region.sea() && region != Region::Summit;
    let own_sky = matches!(region, Region::Volcano | Region::Blossom | Region::Salt | Region::Summit | Region::Metro | Region::Airfield);
    if !sea && !own_sky && track.base() != "thin-ice" {
        let colors = [[rgb(0.88, 0.26, 0.18), rgb(0.95, 0.92, 0.84)], [rgb(0.12, 0.45, 0.48), rgb(0.95, 0.78, 0.30)], [rgb(0.93, 0.62, 0.20), rgb(0.62, 0.17, 0.20)]];
        for color in colors {
            let p = track.nodes[dice.usize(0..track.nodes.len())].pos.as_vec3();
            let out = Vec2::from_angle(dice.f32() * 6.3) * (90.0 + dice.f32() * 130.0);
            balloon(&mut land.things, p + Vec3::new(out.x, 46.0 + dice.f32() * 45.0, out.y), 17.0, color);
        }
    }

    let water = |p: Vec2, room: f32| {
        (0..8).all(|i| {
            let q = p + Vec2::from_angle(i as f32 * 0.785) * room;
            ground.high(q.x as f64, q.y as f64) < -4.5
        })
    };
    let mut islands: Vec<Island> = Vec::new();
    // Sea stacks and small islands between the road, wooded ones around it, big ones further out.
    for (want, reach, size, tall) in [
        (7, 60.0, (4.0, 8.0), (9.0, 17.0)),
        (15, 120.0, (13.0, 40.0), (6.0, 15.0)),
        (13, 560.0, (60.0, 140.0), (16.0, 52.0)),
    ] {
        let mut made = 0;
        for _ in 0..500 {
            if made == want || !sea || region == Region::Port {
                break;
            }
            let p = lo - reach + (hi - lo + reach * 2.0) * Vec2::new(dice.f32(), dice.f32());
            let radius = size.0 + (size.1 - size.0) * dice.f32().powf(1.3);
            let apart = islands.iter().all(|i| i.at.distance(p) > (radius + i.radius) * 1.15);
            if apart && clear(p, radius * 1.36 + 13.0) && water(p, radius * 1.36) {
                made += 1;
                islands.push(Island { at: p, radius, tall: tall.0 + (tall.1 - tall.0) * dice.f32(), seed: dice.f32() * 90.0 });
            }
        }
    }
    let near = islands.len();
    let middle = (lo + hi) / 2.0;
    for i in 0..if sea { 13 } else { 0 } {
        let a = (i as f32 + dice.f32() * 0.7) / 13.0 * std::f32::consts::TAU;
        let far = 1500.0 + dice.f32() * 500.0;
        let at = middle + Vec2::new(a.cos(), a.sin()) * far;
        if !water(at, 200.0) {
            continue;
        }
        islands.push(Island {
            at,
            radius: 190.0 + dice.f32() * 230.0,
            tall: 55.0 + dice.f32() * 120.0,
            seed: dice.f32() * 90.0,
        });
    }

    let mut meshes: Vec<Shape> = islands.iter().map(|_| Shape::default()).collect();
    rows(&mut meshes, 1, |i, shape| islands[i].mesh(&mut shape[0], if i < near { 70 } else { 44 }));
    for mesh in meshes {
        land.ground.add(mesh, Transform::IDENTITY);
    }
    let mut lighthouse = false;
    let mut turbines = 0;
    for (i, island) in islands.iter().enumerate() {
        if i >= near {
            continue;
        }
        let top = Vec3::new(island.at.x, island.high(island.at), island.at.y);
        if !lighthouse && (18.0..34.0).contains(&island.radius) {
            lighthouse = true;
            tower(&mut land.things, top - Vec3::Y * 0.5);
        }
        if island.radius > 70.0 && turbines < 3 {
            turbines += 1;
            for k in 0..3 {
                let p = island.at + Vec2::from_angle(k as f32 * 2.1 + island.seed) * island.radius * 0.45;
                turbine(&mut land, Vec3::new(p.x, island.high(p) - 1.0, p.y));
            }
        }
        let far_away = !clear(island.at, island.radius + 170.0);
        let count = (island.radius * if far_away { 1.5 } else { 2.2 }) as usize;
        for _ in 0..count {
            let p = island.at + Vec2::from_angle(dice.f32() * 6.3) * dice.f32().sqrt() * island.radius * 0.95;
            let (h, e) = (island.high(p), 1.3);
            let steep = (island.high(p + Vec2::X * e) - h).abs().max((island.high(p + Vec2::Y * e) - h).abs()) / e;
            let wood = fbm2(p / 42.0 + island.seed, 2) > 0.44;
            let open = !(lighthouse && p.distance(island.at) < 7.0) && !(island.radius > 70.0 && steep > 0.8);
            if h < 2.6 || steep > 0.75 || !wood || !open {
                continue;
            }
            let tall = 6.0 + dice.f32().powf(1.4) * 9.0;
            let foot = Vec3::new(p.x, h - 0.3, p.y);
            let turn = dice.f32() * 6.3;
            let which = dice.usize(0..3);
            let (which, tall) = if let Some((which, high)) = flora::pick(track.seed, region, foot, dice.f32()) {
                flora::far(&mut land.woods, which, foot, tall * high, turn);
                (which, tall * high)
            } else {
                let thing = Thing { kind: Kind::Tree, foot: foot.as_dvec3(), radius: 0.3, tall: tall as f64, turn: turn as f64, long: 0.0 };
                far_tree(&mut land.woods, region, &thing, which);
                (flora::COUNT + which, tall)
            };
            if far_away {
                land.trees.push(Tree { which, foot, tall, turn, close: !clear(foot.xz(), 70.0) });
            }
        }
    }
    for _ in 0..if sea { 24 } else { 0 } {
        let p = lo - 90.0 + (hi - lo + 180.0) * Vec2::new(dice.f32(), dice.f32());
        if clear(p, 16.0) && water(p, 9.0) && islands.iter().all(|i| i.at.distance(p) > i.radius * 1.4 + 8.0) {
            boat(&mut land.things, Vec3::new(p.x, 0.0, p.y), dice.f32() * 6.0, if dice.bool() { coral() } else { rgb(0.93, 0.92, 0.88) });
        }
    }
    if region == Region::Port {
        harbour(&mut land.things, &mut dice, track, (lo, hi), &clear, &water);
    }
    if let Some((at, side)) = [1.0f32, -1.0].into_iter().find_map(|side| Some((grandstand(&mut land, &mut dice, track, &clear, side)?, side))) {
        land.stands.push(at);
        if track.laps > 0 {
            circuits::pits(&mut land, track, -side);
        }
    }
    circuits::build(&mut land, track);
    journeys::build(&mut land, track);
    field::build(&mut land, &mut dice, track);
    sights::build(&mut land, track);
    crate::stands::build(&mut land, &mut dice, track);
    fans(&mut land, &mut dice, track);
    crew::posts(&mut land.things, track);
    crate::screens::build(&mut land.things, track);
    islands.truncate(near);
    (land, islands)
}

/// How shallow the water is around the track, with the corner and the size of that picture.
fn chart(track: &Track, islands: &[Island]) -> (Vec<u8>, Vec3) {
    let ground = &track.ground;
    let places = || track.nodes.iter().map(|n| Vec2::new(n.pos.x as f32, n.pos.z as f32));
    let (lo, hi) = (places().fold(Vec2::MAX, Vec2::min), places().fold(Vec2::MIN, Vec2::max));
    let size = (hi - lo).max_element() + 420.0;
    let corner = (lo + hi) / 2.0 - size / 2.0;
    let feet: Vec<Vec2> = pillar_nodes(track)
        .into_iter()
        .map(|i| track.nodes[i].pos)
        .filter(|p| ground.high(p.x, p.z) < 0.5)
        .map(|p| Vec2::new(p.x as f32, p.z as f32))
        .collect();
    let mut chart = vec![0; CHART * CHART];
    rows(&mut chart, CHART, |y, row| {
        for (x, out) in row.iter_mut().enumerate() {
            let p = corner + Vec2::new(x as f32 + 0.5, y as f32 + 0.5) / CHART as f32 * size;
            let ground = islands.iter().map(|i| i.high(p)).fold(ground.high(p.x as f64, p.y as f64) as f32, f32::max);
            let foot = feet.iter().map(|f| f.distance(p)).fold(99.0, f32::min);
            let shore = (1.0 + ground / 9.0).clamp(0.0, 1.0);
            *out = (shore.max((1.0 - (foot - 1.6) / 2.4).clamp(0.0, 0.93)) * 255.0) as u8;
        }
    });
    (chart, corner.extend(size))
}

/// The tower of a wind turbine. Its blades turn, so they are not part of it.
pub fn turbine(land: &mut Land, foot: Vec3) {
    let hub = foot + Vec3::Y * 58.0;
    let white = on(rgb(0.86, 0.87, 0.87), Skin::Painted);
    land.things.lathe(foot, hub, &[(0.0, 2.0), (0.5, 1.45), (1.0, 1.0)], 14, |_| white);
    let nose = Transform::from_translation(hub + Vec3::Y * 0.8).with_rotation(Quat::from_rotation_y(0.5));
    land.things.cuboid(nose, Vec3::new(2.0, 2.0, 6.0), white);
    land.rotors.push((nose * Vec3::new(0.0, 0.0, 3.5), 0.5));
}

/// Three blades around the z axis.
pub fn rotor() -> Mesh {
    let mut shape = Shape::default();
    let white = on(rgb(0.88, 0.89, 0.89), Skin::Painted);
    shape.lathe(Vec3::NEG_Z * 0.8, Vec3::Z * 1.2, &[(0.0, 1.1), (0.6, 1.0), (1.0, 0.1)], 12, |_| white);
    for i in 0..3 {
        let turn = Quat::from_rotation_z(i as f32 * std::f32::consts::TAU / 3.0);
        let v = |x: f32, y: f32, z: f32| turn * Vec3::new(x, y, z);
        let blade = [
            v(-0.35, 0.8, -0.3), v(0.35, 0.8, -0.3), v(0.35, 0.8, 0.3), v(-0.35, 0.8, 0.3),
            v(-0.1, 27.0, -0.05), v(0.12, 27.0, -0.05), v(0.12, 27.0, 0.05), v(-0.1, 27.0, 0.05),
        ];
        let wide = [v(-0.4, 6.0, -0.2), v(1.3, 6.0, -0.2), v(1.3, 6.0, 0.15), v(-0.4, 6.0, 0.15)];
        shape.hexa([blade[3], blade[2], blade[1], blade[0], wide[3], wide[2], wide[1], wide[0]], white);
        shape.hexa([wide[3], wide[2], wide[1], wide[0], blade[7], blade[6], blade[5], blade[4]], white);
    }
    shape.mesh()
}

fn tower(shape: &mut Shape, p: Vec3) {
    let (white, red, black) = (on(rgb(0.90, 0.89, 0.85), Skin::Painted), on(coral(), Skin::Painted), on(rgb(0.13, 0.14, 0.16), Skin::Painted));
    shape.lathe(p - Vec3::Y * 2.0, p + Vec3::Y * 1.2, &[(0.0, 4.2), (1.0, 4.0), (1.0, 0.0)], 24, |_| on(LinearRgba::rgb(0.36, 0.35, 0.33), Skin::Concrete));
    for i in 0..5 {
        let wide = |i: usize| 2.7 - i as f32 * 0.24;
        let low = p + Vec3::Y * (1.2 + i as f32 * 3.7);
        shape.lathe(low, low + Vec3::Y * 3.7, &[(0.0, wide(i)), (1.0, wide(i + 1))], 24, |_| if i % 2 == 0 { white } else { red });
    }
    let deck = p + Vec3::Y * 19.7;
    shape.lathe(deck, deck + Vec3::Y * 0.35, &[(0.0, 1.5), (0.05, 2.3), (0.95, 2.3), (1.0, 0.0)], 24, |_| black);
    for i in 0..14 {
        let a = i as f32 / 14.0 * std::f32::consts::TAU;
        let q = deck + Vec3::new(a.cos() * 2.2, 0.3, a.sin() * 2.2);
        shape.tube(q, q + Vec3::Y * 1.0, 0.035, black);
    }
    shape.lathe(deck, deck + Vec3::Y * 2.5, &[(0.1, 1.05), (1.0, 1.05)], 16, |_| on(LinearRgba::rgb(0.9, 0.75, 0.45), Skin::Painted));
    shape.lathe(deck + Vec3::Y * 2.5, deck + Vec3::Y * 4.4, &[(0.0, 1.55), (0.45, 1.0), (0.8, 0.25), (1.0, 0.04)], 20, |_| red);
}

/// The hull of a boat, nine metres long. Its bow is at -z.
pub fn hull(shape: &mut Shape, t: &Transform, rim: LinearRgba) {
    let hull = on(rgb(0.93, 0.93, 0.91), Skin::Painted);
    let ribs = 12;
    let rib = |k: usize| -> Vec<Vec3> {
        let s = k as f32 / ribs as f32;
        let z = 4.2 - s * 9.6;
        let wide = 1.55 * (1.0 - (s * 1.02).powf(2.6)).max(0.0).sqrt() * (0.78 + 0.22 * (s * 3.0).min(1.0));
        let deck = 0.95 + s * s * 0.5;
        [(1.0, deck), (0.93, 0.45), (0.62, -0.1), (0.0, -0.45), (-0.62, -0.1), (-0.93, 0.45), (-1.0, deck)]
            .into_iter()
            .map(|(x, y)| *t * Vec3::new(x * wide, y, z))
            .collect()
    };
    let stern = rib(0);
    for i in 1..6 {
        shape.triangle([stern[0], stern[i + 1], stern[i]], hull);
    }
    for k in 0..ribs {
        let (a, b) = (rib(k), rib(k + 1));
        for i in 0..6 {
            shape.quad([a[i], a[i + 1], b[i + 1], b[i]], if i == 0 || i == 5 { rim } else { hull });
        }
        shape.quad([a[6], a[0], b[0], b[6]], on(rgb(0.62, 0.45, 0.30), Skin::Painted));
    }
}

fn boat(shape: &mut Shape, p: Vec3, turn: f32, sail: LinearRgba) {
    let t = Transform::from_translation(p).with_rotation(Quat::from_rotation_y(turn) * Quat::from_rotation_z(0.10));
    hull(shape, &t, on(coral(), Skin::Painted));
    shape.tube(t * Vec3::new(0.0, 0.8, 0.4), t * Vec3::new(0.0, 13.0, 0.4), 0.07, on(rgb(0.8, 0.8, 0.8), Skin::Steel));
    // Sails full of wind.
    for (foot, clew, head) in [((0.0, 1.9, 0.5), (-0.9, 1.9, 4.4), (0.0, 12.6, 0.5)), ((-0.7, 1.7, 0.2), (0.0, 1.5, -5.0), (0.0, 11.4, 0.2))] {
        let [foot, clew, head] = [foot, clew, head].map(|(x, y, z)| Vec3::new(x, y, z));
        let at = |u: f32, v: f32| {
            let p = foot.lerp(clew, u * (1.0 - v)).lerp(foot.lerp(head, v) + (clew - foot) * u * (1.0 - v), 1.0);
            t * (p + Vec3::NEG_X * (u * (1.0 - u) + v * (1.0 - v)) * 1.1)
        };
        for i in 0..5 {
            for j in 0..6 {
                let (u, v, d, e) = (i as f32 / 5.0, j as f32 / 6.0, 0.2, 1.0 / 6.0);
                let q = [at(u, v), at(u + d, v), at(u + d, v + e), at(u, v + e)];
                let cloth = on(sail, Skin::Painted);
                shape.quad(q, cloth);
                shape.quad([q[3], q[2], q[1], q[0]], cloth);
            }
        }
    }
}

/// People behind a fence who look at the road.
fn crowd(shape: &mut Shape, folk: &mut Folks, t: &Thing, cold: bool) {
    let mut dice = fastrand::Rng::with_seed((t.foot.x * 91.0) as i64 as u64 ^ (t.foot.z * 57.0) as i64 as u64);
    let to = Vec3::new((t.turn as f32).sin(), 0.0, (t.turn as f32).cos());
    let along = to.cross(Vec3::Y);
    let foot = t.foot.as_vec3();
    let steel = on(LinearRgba::rgb(0.40, 0.42, 0.44), Skin::Steel);
    let front = foot + to * 1.1;
    shape.tube(front - along * 1.9 + Vec3::Y * 1.05, front + along * 1.9 + Vec3::Y * 1.05, 0.045, steel);
    let cloth = on(FLAGS[dice.usize(0..FLAGS.len())][0], Skin::Painted);
    let turn = Transform::from_translation(front + Vec3::Y * 0.55).looking_to(to, Vec3::Y);
    shape.cuboid(turn, Vec3::new(3.7, 0.72, 0.05), cloth);
    for x in [-1.9f32, 0.0, 1.9] {
        shape.tube(front + along * x - Vec3::Y * 0.4, front + along * x + Vec3::Y * 1.05, 0.04, steel);
    }
    let wave = dice.f32();
    for row in 0..2 {
        for i in 0..5 {
            if dice.f32() < 0.12 {
                continue;
            }
            let x = -1.55 + i as f32 * 0.76 + dice.f32() * 0.25 + row as f32 * 0.2;
            folk.person(&mut dice, foot + along * x + to * (0.45 - row as f32 * 0.95), to, wave + i as f32 * 0.04, Role::Stands, cold, false);
        }
    }
}

/// A flag on a pole.
pub fn flag(shape: &mut Shape, foot: Vec3, high: f32, way: Vec3, colors: [LinearRgba; 2]) {
    shape.tube(foot, foot + Vec3::Y * high, 0.045, on(LinearRgba::rgb(0.40, 0.42, 0.44), Skin::Steel));
    let (long, tall) = (2.6f32, 1.5f32);
    let count = 9;
    let phase = foot.x * 1.7 + foot.z;
    let n = way.cross(Vec3::Y);
    for band in 0..2 {
        for k in 0..count {
            let v = |i: usize, y: f32| foot + way * (i as f32 / count as f32 * long + 0.05) + Vec3::Y * (high - 0.1 - y * tall);
            let (a, b) = (band as f32 / 2.0, (band + 1) as f32 / 2.0);
            let q = [v(k, b), v(k + 1, b), v(k + 1, a), v(k, a)];
            let uv = |i: usize| Vec2::new(i as f32 / count as f32 * long, phase);
            let uvs = [uv(k), uv(k + 1), uv(k + 1), uv(k)];
            let color = on(colors[band], Skin::Flag);
            // Both sides bend the same way, so the normal of the back is that of the front.
            shape.smooth_quad(q, [n; 4], uvs, color);
            shape.smooth_quad([q[3], q[2], q[1], q[0]], [n; 4], [uvs[3], uvs[2], uvs[1], uvs[0]], color);
        }
    }
}

pub const FLAGS: [[LinearRgba; 2]; 4] = [
    [LinearRgba::rgb(0.78, 0.040, 0.018), LinearRgba::rgb(0.80, 0.78, 0.72)],
    [LinearRgba::rgb(0.015, 0.22, 0.24), LinearRgba::rgb(0.85, 0.52, 0.06)],
    [LinearRgba::rgb(0.03, 0.08, 0.24), LinearRgba::rgb(0.80, 0.78, 0.72)],
    [LinearRgba::rgb(0.85, 0.52, 0.06), LinearRgba::rgb(0.03, 0.032, 0.036)],
];

/// People behind a fence wherever there is something to see: jumps, loops and gates.
fn fans(land: &mut Land, dice: &mut fastrand::Rng, track: &Track) {
    let nodes = &track.nodes;
    let ground = &track.ground;
    let cold = ground.land == Region::Winter;
    let mut spots: Vec<usize> = Vec::new();
    for (i, pair) in nodes.windows(2).enumerate() {
        if pair[0].road != pair[1].road {
            spots.push(if pair[1].road { i + 8 } else { i.saturating_sub(8) });
        }
        if pair[0].up.y > 0.35 && pair[1].up.y <= 0.35 {
            spots.extend([i.saturating_sub(16), i]);
        }
    }
    spots.extend(track.gates.iter().map(|g| g.node.saturating_sub(12)));
    spots.extend((60..nodes.len()).step_by(90));
    for spot in spots {
        if land.stands.len() > 20 {
            break;
        }
        let n = &nodes[spot.min(nodes.len() - 1)];
        let (r, f) = (n.right().as_vec3().with_y(0.0).normalize_or(Vec3::X), n.fwd.as_vec3().with_y(0.0).normalize_or(Vec3::Z));
        let middle = n.pos.as_vec3();
        if land.stands.iter().any(|s| s.distance(middle) < 62.0) {
            continue;
        }
        'side: for side in [1.0f32, -1.0] {
            for out in [n.half as f32 + 5.0, n.half as f32 + 10.0, n.half as f32 + 16.0] {
                let long = 9.0;
                let at = |along: f32, back: f32| {
                    let p = middle + r * side * (out + back) + f * along;
                    p.with_y(ground.high(p.x as f64, p.z as f64) as f32)
                };
                let fits = [-long, -long / 2.0, 0.0, long / 2.0, long].into_iter().all(|along| {
                    [0.0, 2.0, 4.0].into_iter().all(|back| {
                        let p = at(along, back);
                        let level = p.y - at(0.0, 0.0).y;
                        p.y > 0.8 && level.abs() < 2.6 && (-9.0..4.0).contains(&(p.y - middle.y)) && ground.away(p.x as f64, p.z as f64) > 4.2
                    })
                });
                let (c, room) = (at(0.0, 2.0), long + 3.0);
                let free = ground.things.iter().all(|t| {
                    let d = t.foot.as_vec3() - c;
                    let (along, back) = (d.dot(f).abs(), d.dot(r).abs());
                    let wide = if t.kind == Kind::Tree { 0.4 } else { t.radius as f32 };
                    along > room + wide || back > 3.4 + wide
                });
                if !fits || !free {
                    continue;
                }
                let banner = FLAGS[dice.usize(0..4)];
                // A fence with cloth on it that says who they are for.
                let posts = 9;
                for k in 0..posts {
                    let t = |k: usize| -long + k as f32 / (posts - 1) as f32 * long * 2.0;
                    let p = at(t(k), 0.0);
                    land.things.tube(p - Vec3::Y * 0.4, p + Vec3::Y * 1.15, 0.045, on(LinearRgba::rgb(0.40, 0.42, 0.44), Skin::Steel));
                    if k + 1 < posts {
                        let q = at(t(k + 1), 0.0);
                        let (low, high) = (Vec3::Y * 0.12, Vec3::Y * 1.02);
                        let c = [p + low, q + low, q + high, p + high];
                        let color = on(banner[k % 2], Skin::Painted);
                        land.things.quad(c, color);
                        land.things.quad([c[3], c[2], c[1], c[0]], color);
                    }
                }
                for row in 0..3 {
                    for k in 0..19 {
                        if dice.f32() < 0.18 + row as f32 * 0.14 {
                            continue;
                        }
                        let along = -long + 0.4 + (k as f32 + dice.f32() * 0.6) * 0.92;
                        let p = at(along, 0.65 + row as f32 * 0.85 + dice.f32() * 0.3);
                        land.folk.person(dice, p, (middle - p).with_y(0.0), along / long * 0.5 + 0.5, Role::Stands, cold, false);
                    }
                }
                for along in [-long - 0.6, long + 0.6] {
                    let p = at(along, 1.2);
                    flag(&mut land.things, p - Vec3::Y * 0.5, 6.0 + dice.f32() * 1.5, (f + r * 0.35).normalize(), FLAGS[dice.usize(0..4)]);
                }
                land.stands.push(c);
                break 'side;
            }
        }
    }
}

/// A crane over a quay. Its arm reaches out to -z, and the box hangs that far out.
pub fn crane(shape: &mut Shape, turn: Transform, paint: LinearRgba, reach: f32) {
    let bar = |shape: &mut Shape, a: Vec3, b: Vec3, wide: f32| {
        let way = b - a;
        let at = Transform::from_translation((a + b) / 2.0).with_rotation(Quat::from_rotation_arc(Vec3::Y, way.normalize()));
        shape.cuboid(turn * at, Vec3::new(wide, way.length(), wide), paint);
    };
    let v = Vec3::new;
    for x in [-9.0f32, 9.0] {
        bar(shape, v(x, -1.0, -8.0), v(x, 38.0, -8.0), 1.5);
        bar(shape, v(x, -1.0, 12.0), v(x, 38.0, 12.0), 1.5);
        bar(shape, v(x, 14.0, -8.0), v(x, 14.0, 12.0), 1.2);
        bar(shape, v(x, 14.0, 12.0), v(x, 38.0, -8.0), 0.7);
        bar(shape, v(x * 0.45, 38.0, 24.0), v(x * 0.45, 40.0, -52.0), 1.4);
        bar(shape, v(x, 38.0, -8.0), v(0.0, 60.0, -5.0), 1.0);
        bar(shape, v(x, 38.0, 12.0), v(0.0, 60.0, -5.0), 0.8);
    }
    for z in [-8.0f32, 12.0] {
        bar(shape, v(-9.0, 14.0, z), v(9.0, 14.0, z), 1.2);
        bar(shape, v(-9.0, 37.0, z), v(9.0, 37.0, z), 1.4);
    }
    for z in [-30.0f32, -50.0, 22.0] {
        bar(shape, v(0.0, 60.0, -5.0), v(0.0, 39.5, z), 0.35);
    }
    shape.cuboid(turn * Transform::from_xyz(0.0, 41.0, 17.0), v(7.0, 5.0, 9.0), on(rgb(0.88, 0.87, 0.82), Skin::Painted));
    shape.cuboid(turn * Transform::from_xyz(0.0, 36.5, reach), v(5.0, 2.4, 3.0), on(rgb(0.16, 0.18, 0.21), Skin::Painted));
    for x in [-2.0f32, 2.0] {
        shape.tube(turn * v(x, 36.0, reach), turn * v(x, 22.0, reach), 0.07, on(rgb(0.1, 0.1, 0.1), Skin::Steel));
    }
    shape.cuboid(turn * Transform::from_xyz(0.0, 20.7, reach).with_rotation(Quat::from_rotation_y(0.0)), v(12.0, 2.5, 2.4), on(rgb(0.80, 0.52, 0.14), Skin::Folded));
}

/// Ships at the quay and the cranes that empty them.
fn harbour(shape: &mut Shape, dice: &mut fastrand::Rng, track: &Track, (lo, hi): (Vec2, Vec2), clear: &dyn Fn(Vec2, f32) -> bool, water: &dyn Fn(Vec2, f32) -> bool) {
    let high = |p: Vec2| track.ground.high(p.x as f64, p.y as f64) as f32;
    let mut cranes: Vec<Vec2> = Vec::new();
    let mut ships: Vec<Vec2> = Vec::new();
    for _ in 0..4000 {
        let p = lo - 170.0 + (hi - lo + 340.0) * Vec2::new(dice.f32(), dice.f32());
        if high(p) < 1.0 || !clear(p, 34.0) || cranes.iter().any(|c| c.distance(p) < 58.0) || cranes.len() > 8 {
            continue;
        }
        // The edge of the quay is straight, so the way to deep water is the way out.
        let Some(way) = (0..16).map(|i| Vec2::from_angle(i as f32 * 0.3927)).find(|w| high(p + *w * 16.0) < -4.0 && high(p + *w * 9.0) > 0.5 && high(p + *w * 90.0) < -4.0) else {
            continue;
        };
        cranes.push(p);
        let turn = Transform::from_translation(Vec3::new(p.x, high(p), p.y)).looking_to(Vec3::new(way.x, 0.0, way.y), Vec3::Y);
        let paint = on([coral(), rgb(0.16, 0.34, 0.48), rgb(0.90, 0.88, 0.82)][cranes.len() % 3], Skin::Painted);
        let reach = -20.0 - dice.f32() * 25.0;
        crane(shape, turn, paint, reach);
        let berth = p + way * 42.0;
        if ships.len() < 3 && water(berth, 30.0) && clear(berth, 78.0) && ships.iter().all(|s| s.distance(berth) > 175.0) {
            ships.push(berth);
            ship(shape, dice, Transform::from_xyz(berth.x, 0.0, berth.y).looking_to(Vec3::new(-way.y, 0.0, way.x), Vec3::Y));
        }
    }
}

/// A container ship, 150 metres long.
fn ship(shape: &mut Shape, dice: &mut fastrand::Rng, turn: Transform) {
    let hull = [on(rgb(0.10, 0.22, 0.34), Skin::Painted), on(rgb(0.52, 0.13, 0.10), Skin::Painted)];
    let white = on(rgb(0.90, 0.89, 0.85), Skin::Painted);
    // From the bow back: how wide it is there, above and at the water.
    let ribs = [(-78.0f32, 0.6f32, 0.2f32), (-68.0, 7.0, 3.0), (-54.0, 12.5, 9.5), (-36.0, 14.0, 13.5), (58.0, 14.0, 13.5), (72.0, 13.0, 9.0)];
    let line = |(z, wide, low): (f32, f32, f32), s: f32| {
        [turn * Vec3::new(low * s, -2.0, z), turn * Vec3::new((low + (wide - low) * 0.3) * s, 1.6, z), turn * Vec3::new(wide * s, 11.0 + (-z - 40.0).max(0.0) * 0.09, z)]
    };
    for s in [-1.0f32, 1.0] {
        for pair in ribs.windows(2) {
            let (a, b) = (line(pair[0], s), line(pair[1], s));
            for (k, color) in [hull[1], hull[0]].into_iter().enumerate() {
                let q = [a[k], b[k], b[k + 1], a[k + 1]];
                shape.quad(if s < 0.0 { q } else { [q[1], q[0], q[3], q[2]] }, color);
            }
        }
    }
    let (a, b) = (line(ribs[5], -1.0), line(ribs[5], 1.0));
    shape.quad([a[0], b[0], b[2], a[2]], hull[0]);
    shape.cuboid(turn * Transform::from_xyz(0.0, 10.0, 4.0), Vec3::new(26.5, 1.0, 134.0), on(rgb(0.36, 0.20, 0.16), Skin::Painted));
    let paints = [rgb(0.66, 0.20, 0.13), rgb(0.13, 0.32, 0.45), rgb(0.80, 0.52, 0.14), rgb(0.72, 0.71, 0.67), rgb(0.16, 0.38, 0.30)];
    for bay in 0..8 {
        let z = -48.0 + bay as f32 * 12.9 + if bay > 5 { 15.0 } else { 0.0 };
        for row in 0..9 {
            for level in 0..dice.i32(2..6) {
                let at = turn * Transform::from_xyz(row as f32 * 2.55 - 10.2, 11.9 + level as f32 * 2.6, z).with_rotation(Quat::from_rotation_y(std::f32::consts::FRAC_PI_2));
                shape.cuboid(at, Vec3::new(12.1, 2.55, 2.42), on(paints[dice.usize(0..5)], Skin::Folded));
            }
        }
    }
    shape.cuboid(turn * Transform::from_xyz(0.0, 23.0, 35.5), Vec3::new(24.0, 25.0, 9.0), on(rgb(0.90, 0.89, 0.85), Skin::Windows));
    shape.cuboid(turn * Transform::from_xyz(0.0, 36.5, 35.0), Vec3::new(30.0, 2.8, 7.0), white);
    shape.cuboid(turn * Transform::from_xyz(0.0, 38.0, 35.0), Vec3::new(30.6, 0.4, 7.6), hull[1]);
    shape.lathe(turn * Vec3::new(0.0, 20.0, 47.0), turn * Vec3::new(0.0, 40.0, 48.0), &[(0.0, 3.2), (0.7, 2.8), (0.7, 2.85), (1.0, 2.6), (1.0, 0.0)], 16, |k| if k > 1 { hull[0] } else { white });
}

/// Seats full of people on one side of the start, on their own piles. Returns where they are, or None without room.
fn grandstand(land: &mut Land, dice: &mut fastrand::Rng, track: &Track, clear: &dyn Fn(Vec2, f32) -> bool, side: f32) -> Option<Vec3> {
    let shape = &mut land.things;
    let start = &track.start;
    let (p, f, r) = (start.pos.as_vec3() + start.fwd.as_vec3() * 14.0, start.fwd.as_vec3(), start.right().as_vec3());
    let long = 34.0;
    let wider = start.half as f32 - 8.0;
    let v = |x: f32, y: f32, z: f32| p + r * side * (x + wider) + Vec3::Y * y + f * z;
    // The road at the start itself is always close; anything else there means there is no room.
    let room = [-15.0, 0.0, 15.0].into_iter().all(|along| clear(v(21.0, 0.0, along).xz(), 11.0));
    if !room {
        return None;
    }
    let grey = on(LinearRgba::rgb(0.36, 0.35, 0.33), Skin::Concrete);
    let dark = on(rgb(0.16, 0.18, 0.21), Skin::Painted);
    let steel = on(LinearRgba::rgb(0.40, 0.42, 0.44), Skin::Steel);
    let turn = Transform::from_translation(Vec3::ZERO).looking_to(f, Vec3::Y).rotation;
    let slab = |shape: &mut Shape, at: Vec3, size: Vec3, color: LinearRgba| {
        shape.cuboid(Transform::from_translation(at).with_rotation(turn), size, color);
    };
    let rows = 8;
    for row in 0..rows {
        let (x, y) = (12.0 + row as f32 * 1.15, -0.6 + row as f32 * 0.62);
        slab(shape, v(x, y / 2.0 - 0.6, 0.0), Vec3::new(1.15, y + 1.2, long), grey);
        slab(shape, v(x + 0.25, y + 0.22, 0.0), Vec3::new(0.45, 0.08, long - 0.6), on(coral(), Skin::Painted));
        let seats = (long / 0.72) as usize;
        for s in 0..seats {
            if dice.f32() < 0.22 {
                continue;
            }
            let z = -long / 2.0 + 0.6 + s as f32 * 0.70 + dice.f32() * 0.12;
            land.folk.person(dice, v(x + 0.10, y + 0.02, z), -r * side, z / long + 0.5, Role::Sits, track.ground.land == Region::Winter, true);
        }
    }
    let (back, high) = (12.0 + rows as f32 * 1.15, rows as f32 * 0.62);
    slab(shape, v(back + 0.1, high / 2.0 + 0.4, 0.0), Vec3::new(0.18, high + 3.0, long), dark);
    for i in 0..5 {
        let z = -long / 2.0 + 0.8 + i as f32 * (long - 1.6) / 4.0;
        shape.tube(v(back, -1.0, z), v(back, high + 4.6, z), 0.14, steel);
        shape.tube(v(back, high + 4.6, z), v(back - 8.5, high + 5.6, z), 0.11, steel);
        shape.tube(v(back, high + 2.4, z), v(back - 4.0, high + 5.0, z), 0.07, steel);
        for x in [13.0, back - 1.0] {
            let foot = v(x, 0.0, z);
            shape.lathe(Vec3::new(foot.x, -3.0, foot.z), foot, &[(0.0, 0.6), (1.0, 0.6)], 12, |_| grey);
        }
    }
    let (a, b) = (v(back + 0.6, high + 4.75, 0.0), v(back - 9.0, high + 5.85, 0.0));
    let half = f * long / 2.0;
    for (up, color) in [(0.0, dark), (0.14, on(rgb(0.90, 0.89, 0.85), Skin::Painted))] {
        let q = [a - half, a + half, b + half, b - half].map(|p| p + Vec3::Y * up);
        shape.quad(q, color);
        shape.quad([q[3], q[2], q[1], q[0]], color);
    }
    for i in 0..5 {
        let z = -long / 2.0 + 0.8 + i as f32 * (long - 1.6) / 4.0;
        flag(shape, v(back - 8.4, high + 5.7, z), 3.6, f, FLAGS[i % 4]);
    }
    for z in [-11.5, 0.0, 11.5] {
        let at = v(back - 7.9, high + 5.45, z);
        slab(shape, at, Vec3::new(0.34, 0.12, 5.2), steel);
        slab(&mut land.glow, at - Vec3::Y * 0.08, Vec3::new(0.24, 0.05, 5.0), LinearRgba::WHITE);
        land.heads.push(at);
    }
    Some(v(back - 4.0, high / 2.0, 0.0))
}
