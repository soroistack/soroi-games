//! A ship that carries the road, and a whale that jumps beside it.

use std::f32::consts::{PI, TAU};

use bevy::camera::visibility::NoFrustumCulling;
use bevy::prelude::*;
use tenths_sim::car::HZ;
use tenths_sim::ground::Land;
use tenths_sim::track::Track;

use crate::fx::{Bits, fountain};
use crate::game::{Drive, Seat, Seen};
use crate::library::Library;
use crate::road::coral;
use crate::shape::{Shape, Skin, on, rgb};
use crate::sound::Loud;
use crate::synth::{self, Strike};

pub struct MovingPlugin;

impl Plugin for MovingPlugin {
    fn build(&self, app: &mut App) {
        app.add_message::<Loud>().add_systems(Update, breach);
    }
}

fn steel() -> LinearRgba {
    on(LinearRgba::rgb(0.36, 0.38, 0.40), Skin::Steel)
}

/// A square beam that leans.
pub fn beam(shape: &mut Shape, from: Vec3, to: Vec3, wide: f32, color: LinearRgba) {
    let way = to - from;
    let turn = Transform::from_translation((from + to) / 2.0).with_rotation(Quat::from_rotation_arc(Vec3::Y, way.normalize()));
    shape.cuboid(turn, Vec3::new(wide * 2.0, way.length(), wide * 1.5), color);
}

/// Metres of road at both ends of the bridge before the ship begins.
const QUAY: f32 = 9.0;

/// A ship that lies still under the bridge of the harbour and carries it: the hull, two houses beside the lanes, a bridge
/// above them and a funnel.
pub fn ferry(road: &mut Shape, track: &Track) {
    let nodes = &track.nodes;
    let Some(from) = nodes.iter().position(|n| n.span > 0.0) else { return };
    let to = from + nodes[from..].iter().take_while(|n| n.span > 0.0).count() - 1;
    let (a, b) = (&nodes[from], &nodes[to]);
    let middle = (a.pos + b.pos).as_vec3() / 2.0;
    let size = Vec3::new(a.half.max(b.half) as f32 * 2.0, 0.0, a.pos.distance(b.pos) as f32 - 2.0 * QUAY);
    let mut hull = Shape::default();
    let shape = &mut hull;
    let white = on(rgb(0.93, 0.92, 0.88), Skin::Painted);
    let navy = on(rgb(0.07, 0.16, 0.27), Skin::Painted);
    let red = on(coral(), Skin::Painted);
    let glass = on(rgb(0.12, 0.18, 0.23), Skin::Steel);
    let top = size.y / 2.0;
    let (half, long) = (size.x / 2.0, size.z / 2.0);
    let sea = -middle.y - 2.0;
    // The hull: wider in the middle, with rounded shoulders where the ramps are.
    let wide = half + 6.5;
    let outline = [(-wide, -long + 5.0), (-wide + 5.0, -long), (wide - 5.0, -long), (wide, -long + 5.0), (wide, long - 5.0), (wide - 5.0, long), (-wide + 5.0, long), (-wide, long - 5.0)];
    for (low, high, shrink, color) in [(sea, -5.6, 0.90, red), (-5.6, -1.4, 1.0, navy), (-1.4, top - 0.02, 1.0, white)] {
        for i in 0..8 {
            let ((x0, z0), (x1, z1)) = (outline[i], outline[(i + 1) % 8]);
            shape.quad([Vec3::new(x1 * shrink, low, z1 * shrink), Vec3::new(x0 * shrink, low, z0 * shrink), Vec3::new(x0, high, z0), Vec3::new(x1, high, z1)], color);
        }
    }
    for s in [-1.0f32, 1.0] {
        let fan = [(half * s, -long), (wide * s - 5.0 * s, -long), (wide * s, -long + 5.0), (wide * s, long - 5.0), (wide * s - 5.0 * s, long), (half * s, long)];
        for i in 1..5 {
            let t = [fan[0], fan[i], fan[i + 1]].map(|(x, z)| Vec3::new(x, top - 0.02, z));
            shape.triangle(if s > 0.0 { t } else { [t[0], t[2], t[1]] }, white);
            shape.triangle(if s < 0.0 { t } else { [t[0], t[2], t[1]] }, white);
        }
    }
    for s in [-1.0f32, 1.0] {
        let x = s * (half + 2.9);
        let slab = |shape: &mut Shape, y: f32, z: f32, size: Vec3, color: LinearRgba| shape.cuboid(Transform::from_xyz(x, top + y, z), size, color);
        slab(shape, 1.6, 0.0, Vec3::new(4.4, 3.2, 31.0), white);
        slab(shape, 1.75, 0.0, Vec3::new(4.46, 0.9, 28.0), glass);
        slab(shape, 4.4, 0.0, Vec3::new(3.6, 2.4, 25.0), white);
        slab(shape, 4.6, 0.0, Vec3::new(3.66, 0.9, 22.0), glass);
        for k in 0..12 {
            slab(shape, 1.75, k as f32 * 2.4 - 13.2, Vec3::new(4.5, 0.95, 0.5), white);
            slab(shape, 4.6, k as f32 * 2.0 - 11.0, Vec3::new(3.7, 0.95, 0.4), white);
        }
        slab(shape, 3.3, 0.0, Vec3::new(5.4, 0.16, 33.0), navy);
        slab(shape, 5.75, 0.0, Vec3::new(4.8, 0.16, 27.0), navy);
        // Boats under covers.
        for z in [-8.0f32, 0.0] {
            shape.lathe(Vec3::new(x + s * 2.6, top + 6.6, z - 2.6), Vec3::new(x + s * 2.6, top + 6.6, z + 2.6), &[(0.0, 0.0), (0.12, 0.72), (0.5, 0.95), (0.88, 0.72), (1.0, 0.0)], 12, |_| red);
        }
        for k in 0..17 {
            let z = k as f32 * 2.0 - 16.0;
            shape.tube(Vec3::new(x + s * 2.6, top + 3.4, z), Vec3::new(x + s * 2.6, top + 4.4, z), 0.03, steel());
        }
        shape.tube(Vec3::new(x + s * 2.6, top + 4.4, -16.0), Vec3::new(x + s * 2.6, top + 4.4, 16.0), 0.04, steel());
    }
    // The bridge spans the lanes high enough for the longest jump.
    let high = top + 11.6;
    for s in [-1.0f32, 1.0] {
        for z in [5.0f32, 9.5] {
            beam(shape, Vec3::new(s * (half + 2.9), top + 5.0, z), Vec3::new(s * (half + 1.6), high, z), 0.35, white);
        }
    }
    shape.cuboid(Transform::from_xyz(0.0, high + 1.4, 7.2), Vec3::new(size.x + 8.0, 2.8, 6.4), white);
    shape.cuboid(Transform::from_xyz(0.0, high + 1.75, 7.2), Vec3::new(size.x + 8.1, 1.1, 6.5), glass);
    for k in 0..15 {
        shape.cuboid(Transform::from_xyz(k as f32 * 1.95 - 13.65, high + 1.75, 7.2), Vec3::new(0.22, 1.15, 6.56), white);
    }
    shape.cuboid(Transform::from_xyz(0.0, high + 2.95, 7.2), Vec3::new(size.x + 9.0, 0.3, 7.4), navy);
    for s in [-1.0f32, 1.0] {
        let foot = Vec3::new(s * 7.0, high + 3.0, 8.0);
        shape.lathe(foot, foot + Vec3::new(0.0, 5.0, 0.9), &[(0.0, 1.35), (0.55, 1.2), (0.55, 1.22), (0.8, 1.15), (0.8, 1.17), (1.0, 1.1), (1.0, 0.0)], 18, |k| if k == 2 || k == 3 { white } else { red });
    }
    shape.tube(Vec3::new(0.0, high + 3.0, 6.0), Vec3::new(0.0, high + 10.0, 6.0), 0.12, steel());
    shape.tube(Vec3::new(-2.4, high + 7.6, 6.0), Vec3::new(2.4, high + 7.6, 6.0), 0.07, steel());
    road.add(hull, Transform::from_translation(middle).looking_to(a.fwd.as_vec3(), Vec3::Y));
}

/// The whale waits under the gap of a jump over the sea, and comes up so that a car flies through under it.
#[derive(Component)]
pub struct Whale {
    /// The road over it, and which way it leaps.
    pub over: Vec3,
    pub side: Vec3,
    pub node: usize,
    /// The step it came up at.
    since: Option<f64>,
}

/// Seconds from the water to the water.
const LEAP: f32 = 4.4;
const LONG: f32 = 23.0;
/// Metres from where it comes up to where it goes down.
const REACH: f32 = 62.0;

impl Whale {
    /// Where one waits on this track, if it does.
    pub fn of(track: &Track) -> Option<Whale> {
        if track.ground.land != Land::Lagoon {
            return None;
        }
        let node = track.nodes.iter().position(|n| !n.road)?;
        let gap = track.nodes[node..].iter().take_while(|n| !n.road).count();
        let n = &track.nodes[node + gap / 2];
        Some(Whale { over: n.pos.as_vec3(), side: n.right().as_vec3().with_y(0.0).normalize(), node: node + gap / 2, since: None })
    }

    /// The path of its nose, `t` from 0 at the water to 1 back in it.
    fn path(&self, t: f32) -> Vec3 {
        let x = (t - 0.5) * REACH;
        let top = self.over.y + 13.0;
        let y = top - (t - 0.5).powi(2) * 4.0 * (top + 1.0);
        self.over.with_y(0.0) + self.side * x + Vec3::Y * y
    }

    fn mesh(&self, t: f32) -> Mesh {
        let mut shape = Shape::default();
        let back = on(LinearRgba::rgb(0.022, 0.030, 0.040), Skin::Hide);
        let belly = on(LinearRgba::rgb(0.72, 0.73, 0.70), Skin::Hide);
        // Along the body from the nose: how high the back is, how low the belly, and how wide.
        let body = [
            (0.0, 0.12, 0.42, 0.42), (0.025, 0.46, 1.10, 1.02), (0.09, 0.75, 1.45, 1.35), (0.18, 1.10, 1.85, 1.75), (0.30, 1.40, 1.85, 1.90),
            (0.42, 1.50, 1.55, 1.75), (0.54, 1.30, 1.15, 1.40), (0.66, 0.95, 0.80, 0.98), (0.78, 0.62, 0.52, 0.60), (0.88, 0.40, 0.34, 0.34), (0.96, 0.24, 0.20, 0.22),
        ];
        let speed = 1.0 / (REACH * 1.2);
        let big = LONG / 17.0;
        let roll = (t - 0.35) * 1.5;
        let frame = |s: f32| {
            let u = t - s * LONG * speed;
            // Under water it goes straight down.
            let p = self.path(u);
            let ahead = (self.path(u + 0.01) - self.path(u - 0.01)).normalize();
            let across = ahead.cross(Vec3::Y).normalize_or(Vec3::X);
            let up = across.cross(ahead);
            let (up, across) = (up * roll.cos() + across * roll.sin(), across * roll.cos() - up * roll.sin());
            (p, ahead, across, up)
        };
        let count = 32;
        let points: Vec<_> = body
            .iter()
            .flat_map(|&(s, high, low, wide)| {
                let (high, low, wide) = (high * big, low * big, wide * big);
                let (p, ahead, across, up) = frame(s);
                (0..=count).map(move |i| {
                    let a = -(i as f32) / count as f32 * TAU;
                    let (c, h) = (a.sin(), a.cos());
                    let at = p + across * c * wide + up * if h > 0.0 { h * high } else { h * low };
                    let color = if h < -0.25 { belly } else { back };
                    (at, (across * c / wide + up * h / if h > 0.0 { high } else { low } + ahead * (0.12 - s) * 0.2).normalize_or(up), color.with_alpha(back.alpha), Vec2::new(s, c))
                })
            })
            .collect();
        shape.net(&points, count + 1, |_| true);
        // A blade that is thick in front, sweeps back and ends round. `side` keeps its faces outside.
        let mut fin = |root: Vec3, (out, ahead, up): (Vec3, Vec3, Vec3), side: f32, long: f32, chord: f32, sweep: f32, droop: f32| {
            let (rows, ring) = (12, 12);
            let mut points = Vec::new();
            for i in 0..=rows {
                let t = i as f32 / rows as f32;
                // Knobs along the front edge.
                let w = chord * (1.0 - t * 0.55) * (1.0 - t.powi(5)).max(0.0).sqrt();
                let middle = root + (out * t + (up * droop - ahead * sweep) * t * t) * long * big;
                for j in 0..=ring {
                    let a = side * j as f32 / ring as f32 * TAU;
                    let knob = if a.cos() > 0.9 { 1.0 + 0.10 * (t * 30.0).sin() } else { 1.0 };
                    let at = middle + (ahead * a.cos() * w * knob + up * a.sin() * w * 0.17) * big;
                    let color = if a.sin() < -0.05 { belly * 0.9 } else { back };
                    points.push((at, (ahead * a.cos() * 0.25 + up * a.sin()).normalize(), color.with_alpha(back.alpha), Vec2::new(0.9, 0.0)));
                }
            }
            shape.net(&points, ring + 1, |_| true);
        };
        for side in [-1.0f32, 1.0] {
            let (p, ahead, across, up) = frame(0.27);
            let flap = 0.25 + 0.5 * (t * PI * 3.0).sin();
            let out = (across * side * flap.cos() + up * flap.sin() - ahead * 0.35).normalize();
            let high = (up * flap.cos() - across * side * flap.sin()).normalize();
            fin(p + (across * side * 1.4 - up * 0.8) * big, (out, ahead, high), side, 5.6, 0.85, 0.30, -0.10);
            let (p, ahead, across, up) = frame(0.96);
            fin(p, (across * side, ahead, up), side, 3.4, 0.80, 0.50, 0.12 + 0.25 * (t * PI * 4.0).cos());
        }
        for side in [-1.0f32, 1.0] {
            let (p, ahead, across, up) = frame(0.175);
            let eye = p + (across * side * 1.66 - up * 0.42 + ahead * 0.1) * big;
            let out = (across * side - up * 0.2).normalize();
            shape.lathe(eye - out * 0.3, eye + out * 0.16, &[(0.0, 0.42), (0.6, 0.40), (1.0, 0.16), (1.0, 0.0)], 14, |_| on(LinearRgba::rgb(0.10, 0.11, 0.12), Skin::Hide));
            shape.lathe(eye, eye + out * 0.24, &[(0.0, 0.22), (0.7, 0.18), (1.0, 0.0)], 12, |_| on(LinearRgba::rgb(0.004, 0.004, 0.005), Skin::Painted));
        }
        shape.mesh()
    }
}

/// Brings the whale up in time for the first car that comes.
fn breach(
    seats: Query<(&Seat, &Seen)>,
    drive: Option<Res<Drive>>,
    library: Res<Library>,
    mut whales: Query<(&mut Whale, &Mesh3d, &mut Visibility)>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut bits: ResMut<Bits>,
    mut loud: MessageWriter<Loud>,
) {
    let Ok((mut whale, mesh, mut shown)) = whales.single_mut() else { return };
    let Some(track) = drive.and_then(|d| library.entries[d.index].as_ref().map(|e| e.track.clone())) else { return };
    let Some(tick) = seats.iter().min_by_key(|(s, _)| s.no).map(|(_, seen)| seen.tick) else { return };
    let second = HZ as f64;
    if whale.since.is_some_and(|since| tick < since || tick > since + LEAP as f64 * second * 2.0) {
        whale.since = None;
    }
    if whale.since.is_none() {
        // It is over the road when the car is, so it starts that much earlier.
        let early = LEAP * 0.66;
        let nodes = &track.nodes[whale.node.saturating_sub(300)..whale.node];
        let comes = seats.iter().any(|(_, seen)| {
            let near = nodes.iter().enumerate().map(|(i, n)| (i, n.pos.as_vec3().distance_squared(seen.pos))).min_by(|a, b| a.1.total_cmp(&b.1));
            near.is_some_and(|(i, d)| {
                let left: f32 = nodes[i..].windows(2).map(|w| w[0].pos.distance(w[1].pos) as f32).sum();
                d < 300.0 && i > 0 && seen.speed > 12.0 && left < seen.speed * early
            })
        });
        if comes {
            whale.since = Some(tick);
        }
    }
    let Some(since) = whale.since else {
        shown.set_if_neq(Visibility::Hidden);
        return;
    };
    let t = ((tick - since) / second) as f32 / LEAP;
    let tail = LONG / (REACH * 1.2);
    if t > 1.0 + tail + 0.1 {
        shown.set_if_neq(Visibility::Hidden);
        return;
    }
    if *shown == Visibility::Hidden {
        *shown = Visibility::Inherited;
        loud.write(Loud(Strike { kind: synth::Kind::Splash, loud: 1.0, wait: 0.15, pan: 0.0 }));
        loud.write(Loud(Strike { kind: synth::Kind::Call, loud: 0.8, wait: 0.5, pan: 0.0 }));
        loud.write(Loud(Strike { kind: synth::Kind::Splash, loud: 1.0, wait: LEAP * 0.98, pan: 0.0 }));
    }
    let _ = meshes.insert(mesh.0.id(), whale.mesh(t));
    // White water where it breaks the surface, and what runs off its back.
    for (at, from, to) in [(0.02, -0.02, 0.16 + tail), (0.98, 0.93, 1.0 + tail)] {
        if (from..to).contains(&t) {
            fountain(&mut bits, whale.path(at).with_y(0.3), 5.5, 17.0, 6);
        }
    }
    if (0.05..1.0).contains(&t) {
        for k in 0..3 {
            let p = whale.path(t - (k as f32 + fastrand::f32()) / 3.0 * tail);
            if p.y > 1.0 {
                fountain(&mut bits, p - Vec3::Y, 1.6, 1.0, 1);
            }
        }
    }
}

/// The whale, spawned with the land's own material.
pub fn spawn(commands: &mut Commands, track: &Track, whale: &Handle<Mesh>, material: impl Bundle, mark: impl Bundle) {
    if let Some(one) = Whale::of(track) {
        commands.spawn((mark, one, Mesh3d(whale.clone()), material, Transform::default(), Visibility::Hidden, NoFrustumCulling));
    }
}
