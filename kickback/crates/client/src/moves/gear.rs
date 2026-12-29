//! Cloth and gear that hang loose on a living soldier: the coat's skirt, the load on the pack, an antenna, the rifle's sling.
//! Points swing in world space, the parts are children of the rig's root and lie between them.

use std::f32::consts::{FRAC_PI_2, TAU};
use std::ops::Range;

use bevy::prelude::*;
use kickback_sim::WeaponKind;

use super::{Frame, lerp};
use crate::Sim;
use crate::soldier_view::{Shape, SoldierRig, arc, flat, poly, rgb, rrect, side, tone, vgrad};
use crate::weather::{Weather, gust};

pub struct GearPlugin;

impl Plugin for GearPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Startup, make_art).add_systems(Update, swing.after(super::Dressed));
    }
}

const SKIRT_FRONT: usize = 0;
const SKIRT_BACK: usize = 2;
const LOAD: usize = 4;
const ROD: usize = 5;
const SLING: usize = 8;
const POUCHES: usize = 11;
const KNEE: usize = 12;
const CUFF: usize = 13;
const PARTS: usize = 14;
/// Between the parts of the rig: the front skirt lies over the near thigh, the back one behind it.
const DEPTH: [f32; PARTS] = [0.122, 0.121, 0.053, 0.051, 0.048, 0.047, 0.0465, 0.046, 0.135, 0.135, 0.135, 0.126, 0.115, 0.195];
/// The sling while the gun is on the back, behind the torso.
const SLING_BEHIND: f32 = 0.044;

// Which points belong to what.
const FRONT: Range<usize> = 0..2;
const BACK: Range<usize> = 2..4;
const WHIP: Range<usize> = 4..7;
const STRAP: Range<usize> = 7..9;
const LOAD_POINT: usize = 9;
const POUCH_POINT: usize = 10;
const POINTS: usize = 11;

/// Length of one skirt piece per role: a long coat for the red kit, a short jacket for the blue one.
const SKIRT: [f32; 2] = [4.7, 3.4];
const ROD_LINK: f32 = 6.2;
const SLING_LINK: f32 = 5.2;
/// Where the sling is tied to the gun.
const SLING_ENDS: [Vec2; 2] = [vec2(3.5, -1.0), vec2(15.5, -1.2)];

const FALL: f32 = 780.0;

#[derive(Clone, Copy, Default)]
struct Point {
    at: Vec2,
    vel: Vec2,
}

#[derive(Component)]
struct Gear {
    /// Not everyone carries a radio.
    parts: [Option<Entity>; PARTS],
    points: [Point; POINTS],
    /// Where things were tied to the body last frame: both skirts, the rod, the ends of the sling, the load, the pouches.
    pins: [Vec2; 7],
    face: f32,
    awake: bool,
}

#[derive(Resource)]
pub struct GearArt([[Handle<Mesh>; PARTS]; 2]);

/// One loose thing as it lies on a dead man: its mesh and its place.
pub enum Worn {
    /// On the chest: the place from the hips along the spine, and the turn against it.
    Chest(Handle<Mesh>, Vec2, f32),
    /// Along the near thigh or the far one, this far down from the hip.
    Thigh(Handle<Mesh>, usize, Vec2),
}

impl GearArt {
    /// Everything `swing` draws on this soldier that does not depend on the gun, back to front.
    pub fn worn(&self, role: usize, id: u32) -> Vec<Worn> {
        let (art, len) = (&self.0[role], SKIRT[role]);
        let mesh = |i: usize| art[i].clone();
        let mut out = Vec::new();
        if id % 3 == RADIO {
            for i in 0..3 {
                out.push(Worn::Chest(mesh(ROD + i), vec2(-9.3, 10.6 + ROD_LINK * i as f32), std::f32::consts::PI));
            }
        }
        out.push(Worn::Chest(mesh(LOAD), if role == 0 { vec2(-8.0, 13.0) } else { vec2(-7.8, 12.4) }, 0.0));
        for i in 0..2 {
            out.push(Worn::Thigh(mesh(SKIRT_BACK + i), 1, vec2(-2.2, 1.0 - len * i as f32)));
        }
        for i in 0..2 {
            out.push(Worn::Thigh(mesh(SKIRT_FRONT + i), 0, vec2(1.0, 1.0 - len * i as f32)));
        }
        out.push(Worn::Chest(mesh(POUCHES), vec2(3.4, 1.6), 0.0));
        out
    }
}

/// Not everyone carries a radio: one in three, by the number of the soldier.
const RADIO: u32 = 1;

struct Stuff {
    len: f32,
    /// How hard a piece pulls toward the line of the one before it.
    stiff: f32,
    drag: f32,
    damp: f32,
    fall: f32,
}

/// What moves the loose things in one small step.
#[derive(Clone, Copy)]
struct Air {
    h: f32,
    wind: Vec2,
    /// The soldier's own speed. Damping works against it, so a steady run does not shake anything.
    carry: Vec2,
}

impl Air {
    fn push(&self, p: &mut Point, pull: Vec2, drag: f32, damp: f32, fall: f32) {
        p.vel += (pull + (self.wind - p.vel) * drag + (self.carry - p.vel) * damp - Vec2::Y * fall) * self.h;
    }

    /// The speed a point really got after the limits on its place. Capped, as a pose that snaps would fling it.
    fn settle(&self, p: &mut Point, before: Vec2) {
        p.vel = self.carry + ((p.at - before) / self.h - self.carry).clamp_length_max(420.0);
    }
}

/// A chain of stiff pieces from `root`. `shape` keeps a point out of the body.
fn hang(points: &mut [Point], root: Vec2, mut heading: Vec2, stuff: &Stuff, air: Air, shape: impl Fn(Vec2) -> Vec2) {
    let mut from = root;
    for p in points {
        let before = p.at;
        air.push(p, (from + heading * stuff.len - p.at) * stuff.stiff, stuff.drag, stuff.damp, stuff.fall);
        let fit = |v: Vec2| from + (v - from).normalize_or(heading) * stuff.len;
        p.at = fit(shape(fit(p.at + p.vel * air.h)));
        air.settle(p, before);
        heading = (p.at - from).normalize_or(heading);
        from = p.at;
    }
}

/// The sling: three soft links between two ends.
fn droop(points: &mut [Point], ends: [Vec2; 2], air: Air) {
    let before = [points[0].at, points[1].at];
    for p in points.iter_mut() {
        air.push(p, Vec2::ZERO, 0.8, 4.0, FALL);
        p.at += p.vel * air.h;
    }
    let (mut a, mut b) = (points[0].at, points[1].at);
    for _ in 0..4 {
        a = ends[0] + (a - ends[0]).clamp_length_max(SLING_LINK);
        b = ends[1] + (b - ends[1]).clamp_length_max(SLING_LINK);
        let gap = b - a;
        let over = (gap - gap.clamp_length_max(SLING_LINK)) * 0.5;
        a += over;
        b -= over;
    }
    (points[0].at, points[1].at) = (a, b);
    for (p, before) in points.iter_mut().zip(before) {
        air.settle(p, before);
    }
}

/// A heavy thing strapped to `pin`, which moves with `speed`. The straps give by `reach`.
fn jolt(p: &mut Point, pin: Vec2, speed: Vec2, stiff: f32, reach: f32, h: f32) {
    p.vel += ((pin - p.at) * stiff + (speed - p.vel) * 9.0) * h;
    let off = p.at + p.vel * h - pin;
    p.at = pin + off.clamp_length_max(reach);
    if off.length() > reach {
        p.vel = speed;
    }
}

fn swing(
    mut commands: Commands,
    time: Res<Time>,
    sim: Res<Sim>,
    weather: Res<Weather>,
    art: Res<GearArt>,
    mut rigs: Query<(Entity, &SoldierRig, &Frame, Option<&mut Gear>)>,
    mut parts: Query<&mut Transform>,
) {
    let dt = time.delta_secs().min(0.05);
    let t = time.elapsed_secs();
    for (root, rig, frame, gear) in &mut rigs {
        if !frame.shown {
            if let Some(mut gear) = gear {
                gear.awake = false;
            }
            continue;
        }
        let Some(mut gear) = gear else {
            let radio = rig.id % 3 == RADIO;
            let parts = std::array::from_fn(|i| {
                (radio || !(ROD..SLING).contains(&i)).then(|| {
                    let hidden = Transform::from_xyz(0.0, 0.0, DEPTH[i]).with_scale(Vec3::ZERO);
                    commands.spawn((Mesh2d(art.0[frame.role][i].clone()), MeshMaterial2d(frame.paint[0].clone()), hidden, ChildOf(root))).id()
                })
            });
            commands.entity(root).try_insert(Gear { parts, points: default(), pins: default(), face: frame.face, awake: false });
            continue;
        };
        let gear = &mut *gear;

        let skirt = Stuff { len: SKIRT[frame.role], stiff: 90.0 + 160.0 * frame.prone, drag: 2.6, damp: 3.0, fall: FALL };
        let rod = Stuff { len: ROD_LINK, stiff: 900.0, drag: 2.5, damp: 5.0, fall: 60.0 };
        let mirror = frame.scale.x.signum();
        let turn = Vec2::from_angle(frame.turn);
        let rot = Vec2::from_angle(frame.lean);
        let heading = |v: Vec2| turn.rotate(v * frame.scale).normalize_or(Vec2::NEG_Y);
        let on_body = |x: f32, y: f32| frame.hip + rot.rotate(vec2(x, y));
        let gun_dir = Vec2::from_angle(frame.gun_angle);
        let load_at = if frame.role == 0 { on_body(-8.0, 13.0) } else { on_body(-7.8, 12.4) };
        let pouch_at = on_body(3.4, 1.6);
        let pins = [
            on_body(1.0, 1.2),
            on_body(-3.0, 1.2),
            on_body(-9.3, 10.6),
            frame.gun + gun_dir.rotate(SLING_ENDS[0]),
            frame.gun + gun_dir.rotate(SLING_ENDS[1]),
            load_at,
            pouch_at,
        ]
        .map(|v| frame.world(v));
        let thigh = [0, 1].map(|i| (frame.knees[i] - frame.hips[i]).normalize_or(Vec2::NEG_Y));
        let front_way = heading(Vec2::NEG_Y.lerp(thigh[0], 0.7));
        let back_way = heading(Vec2::from_angle(frame.lean * lerp(0.6, 1.0, frame.prone)).rotate(vec2(-0.12, -1.0)));
        let rod_way = heading(Vec2::from_angle(0.1 + frame.lean * 0.35 + 0.4 * frame.prone).rotate(Vec2::Y));

        if frame.fresh || !gear.awake {
            for (range, pin, way, len) in [(FRONT, pins[0], front_way, skirt.len), (BACK, pins[1], back_way, skirt.len), (WHIP, pins[2], rod_way, rod.len)] {
                for (i, p) in gear.points[range].iter_mut().enumerate() {
                    p.at = pin + way * len * (i + 1) as f32;
                }
            }
            for (i, p) in gear.points[STRAP].iter_mut().enumerate() {
                p.at = pins[3].lerp(pins[4], (i + 1) as f32 / 3.0) - Vec2::Y * 4.0;
            }
            gear.points[LOAD_POINT].at = pins[5];
            gear.points[POUCH_POINT].at = pins[6];
            for p in &mut gear.points {
                p.vel = frame.vel;
            }
            (gear.pins, gear.face, gear.awake) = (pins, mirror, true);
        }
        // The body turns by an instant mirror, so what hangs on it turns the same way and only then swings after.
        if gear.face != mirror {
            gear.face = mirror;
            let flip = |v: &mut Vec2| v.x = 2.0 * frame.origin.x - v.x;
            gear.points.iter_mut().for_each(|p| flip(&mut p.at));
            gear.pins.iter_mut().for_each(flip);
        }

        if dt > 0.0 {
            let steps = (dt * 120.0).ceil();
            let h = dt / steps;
            let blow = vec2(gust(weather.wind, frame.origin.x, t) * 70.0, 16.0 * (t * 4.3 + rig.id as f32).sin());
            let air = Air { h, wind: blow, carry: frame.vel };
            let floor = if frame.grounded && frame.turn == 0.0 { frame.origin.y + 0.9 } else { f32::MIN };
            let up = heading(rot.rotate(Vec2::Y));
            // Each thigh: the hip, the way down it and the way out of its front.
            let legs = [0, 1].map(|i| {
                let down = heading(thigh[i]);
                (frame.world(frame.hips[i]), down, vec2(-down.y, down.x) * mirror)
            });
            let old = gear.pins;
            for k in 1..=steps as usize {
                let pin: [Vec2; 7] = std::array::from_fn(|i| old[i].lerp(pins[i], k as f32 / steps));
                // Never higher than the belt it is sewn to, nor in the ground.
                let below = |v: Vec2, belt: Vec2| {
                    let v = v - up * ((v - belt).dot(up) - 1.0).max(0.0);
                    vec2(v.x, v.y.max(floor))
                };
                hang(&mut gear.points[FRONT], pin[0], front_way, &skirt, air, |v| {
                    let (hip, down, out) = legs[0];
                    let v = if (v - hip).dot(down) > 0.0 { v + out * (-0.4 - (v - hip).dot(out)).max(0.0) } else { v };
                    below(v, pin[0])
                });
                hang(&mut gear.points[BACK], pin[1], back_way, &skirt, air, |v| {
                    let v = legs.iter().fold(v, |v, &(hip, down, out)| if (v - hip).dot(down) > 0.0 { v - out * ((v - hip).dot(out) + 1.4).max(0.0) } else { v });
                    below(v, pin[1])
                });
                if gear.parts[ROD].is_some() {
                    hang(&mut gear.points[WHIP], pin[2], rod_way, &rod, air, |v| v);
                }
                droop(&mut gear.points[STRAP], [pin[3], pin[4]], air);
                jolt(&mut gear.points[LOAD_POINT], pin[5], (pins[5] - old[5]) / dt, 420.0, 2.2, h);
                jolt(&mut gear.points[POUCH_POINT], pin[6], (pins[6] - old[6]) / dt, 300.0, 2.6, h);
            }
            gear.pins = pins;
        }

        let mut place = |i: usize, at: Vec2, angle: f32, scale: Vec2, z: f32| {
            if let Some(e) = gear.parts[i]
                && let Ok(mut tf) = parts.get_mut(e)
            {
                *tf = Transform { translation: at.extend(z), rotation: Quat::from_rotation_z(angle), scale: scale.extend(1.0) };
            }
        };
        for (first, range, pin, len) in [(SKIRT_FRONT, FRONT, pins[0], skirt.len), (SKIRT_BACK, BACK, pins[1], skirt.len), (ROD, WHIP, pins[2], rod.len)] {
            let mut from = frame.local(pin);
            for (i, p) in gear.points[range].iter().enumerate() {
                let to = frame.local(p.at);
                place(first + i, from, bone(to - from), vec2(1.0, from.distance(to) / len), DEPTH[first + i]);
                from = to;
            }
        }
        let slung = sim.0.soldier(rig.id).is_some_and(|s| {
            use WeaponKind::*;
            s.mount.is_none() && matches!(s.held().kind, Rifle | Ak | Aug | Dmr | Sniper | Lmg | Smg | Shotgun)
        });
        let on_back = Vec2::from_angle(-frame.lean).rotate(frame.gun - frame.shoulders[0]).x < -4.0;
        let line = [pins[3], gear.points[STRAP][0].at, gear.points[STRAP][1].at, pins[4]].map(|v| frame.local(v));
        for i in 0..3 {
            let (from, to) = (line[i], line[i + 1]);
            let scale = if slung { vec2(1.0, from.distance(to) / SLING_LINK) } else { Vec2::ZERO };
            place(SLING + i, from, bone(to - from), scale, if on_back { SLING_BEHIND } else { DEPTH[SLING + i] });
        }
        let off = frame.local(gear.points[LOAD_POINT].at) - load_at;
        place(LOAD, load_at + vec2(off.x, off.y.max(-0.6)), frame.lean - off.x * 0.07, Vec2::ONE, DEPTH[LOAD]);
        let off = frame.local(gear.points[POUCH_POINT].at) - pouch_at;
        place(POUCHES, pouch_at + vec2(0.0, off.y.clamp(-0.4, 2.0)), frame.lean * 0.4 + off.x * 0.25, Vec2::ONE, DEPTH[POUCHES]);
        let shin = (frame.ankles[0] - frame.knees[0]).normalize_or(Vec2::NEG_Y);
        let bend = (thigh[0].angle_to(shin).abs() / 1.6).min(1.0);
        place(KNEE, frame.knees[0], bone(thigh[0] + shin), vec2(0.6 + 0.55 * bend, 1.0 - 0.2 * bend), DEPTH[KNEE]);
        // A wide sleeve slips down a raised arm.
        let arm = (frame.hands[0] - frame.elbows[0]).normalize_or(Vec2::X);
        place(CUFF, frame.hands[0] - arm * (3.2 + 1.3 * arm.y.max(0.0)), bone(arm), Vec2::ONE, DEPTH[CUFF]);
    }
}

/// The turn that lays a mesh that hangs along -Y in the direction `d`.
fn bone(d: Vec2) -> f32 {
    d.to_angle() + FRAC_PI_2
}

/// One piece of a skirt. The upper one has no outline at its lower edge, so the two read as one cloth.
fn flap(c: LinearRgba, top: f32, bottom: f32, len: f32, edge: Option<f32>) -> Shape {
    let mut s = Shape::default();
    let ink = tone(c, 0.28);
    if let Some(torn) = edge {
        let cut = [(-top, 0.7), (top, 0.7), (bottom, -len), (bottom * 0.3, -len - torn), (-bottom * 0.25, -len + torn * 0.5), (-bottom, -len - torn * 0.6)];
        s.inked(&poly(&cut), side(c, bottom));
        s.fill(&poly(&[(-bottom * 0.95, -len + 1.0), (bottom * 0.95, -len + 1.0), (bottom * 0.95, -len + 0.6), (-bottom * 0.95, -len + 0.6)]), flat(tone(c, 0.6)));
    } else {
        s.fill(&poly(&[(-top - 0.4, 0.4), (top + 0.4, 0.4), (bottom + 0.4, -len - 0.5), (-bottom - 0.4, -len - 0.5)]), flat(ink));
        s.fill(&poly(&[(-top, 0.4), (top, 0.4), (bottom, -len - 0.5), (-bottom, -len - 0.5)]), side(c, bottom));
    }
    for x in [-0.35, 0.3] {
        s.fill(&poly(&[(top * x - 0.12, 0.0), (top * x + 0.12, 0.0), (bottom * x + 0.3, -len + 1.0), (bottom * x - 0.3, -len + 1.0)]), flat(tone(c, 0.62)));
    }
    s
}

/// A straight piece along -Y, a little longer than `len` so the joints close.
fn strip(c: LinearRgba, top: f32, bottom: f32, len: f32) -> Shape {
    let mut s = Shape::default();
    s.fill(&poly(&[(-top, 0.25), (top, 0.25), (bottom, -len - 0.25), (-bottom, -len - 0.25)]), side(c, top));
    s
}

fn make_art(mut commands: Commands, mut meshes: ResMut<Assets<Mesh>>) {
    let leather = rgb(0.13, 0.11, 0.08);
    let steel = rgb(0.13, 0.13, 0.14);
    // The cloth, trousers and vest of the two kits in `soldier_view`.
    let kits = [
        (rgb(0.46, 0.40, 0.27), rgb(0.24, 0.21, 0.17), rgb(0.29, 0.24, 0.16)),
        (rgb(0.27, 0.34, 0.45), rgb(0.17, 0.21, 0.29), rgb(0.14, 0.16, 0.20)),
    ];
    let mut role = 0;
    let art = kits.map(|(cloth, trousers, vest)| {
        let red = role == 0;
        let len = SKIRT[role];
        role += 1;
        let torn = if red { 0.5 } else { 0.0 };
        let coat = tone(cloth, 0.9);
        let tail = tone(cloth, 0.72);

        let mut load = Shape::default();
        if red {
            // A blanket rolled up across the pack, seen from its end.
            let wool = rgb(0.38, 0.31, 0.21);
            load.inked(&arc(Vec2::ZERO, 2.6, 0.0, TAU, 16), vgrad(wool, -2.6, 2.6));
            for (r, c) in [(1.9, 0.55), (1.5, 1.0), (0.9, 0.55), (0.5, 0.95)] {
                load.fill(&arc(vec2(0.15, -0.1), r, 0.0, TAU, 12), flat(tone(wool, c)));
            }
            load.fill(&rrect(-0.4, -2.8, 0.4, -1.2, 0.1), flat(leather));
        } else {
            // A flat pouch with a lid.
            load.inked(&rrect(-3.0, -1.9, 2.8, 1.5, 0.7), vgrad(tone(vest, 1.25), -1.9, 1.5));
            load.inked(&rrect(-3.2, 0.1, 3.0, 1.8, 0.7), vgrad(tone(vest, 1.6), 0.1, 1.8));
            load.fill(&rrect(-0.5, -0.8, 0.5, 0.8, 0.1), flat(leather));
        }

        let mut pouches = Shape::default();
        pouches.fill(&rrect(-1.9, -0.5, 2.1, 0.5, 0.2), flat(leather));
        if red {
            // Two egg grenades on the belt.
            let iron = rgb(0.2, 0.23, 0.15);
            for (x, y) in [(1.2, -2.4), (-1.1, -2.7)] {
                let egg: Vec<Vec2> = arc(Vec2::ZERO, 1.0, 0.0, TAU, 12).iter().map(|p| vec2(x, y) + *p * vec2(1.25, 1.6)).collect();
                pouches.inked(&egg, |p| tone(iron, 0.8 + 0.4 * ((p.x - x) / 1.25).clamp(-0.5, 1.0)));
                pouches.fill(&rrect(x - 0.45, y + 1.4, x + 0.45, -0.3, 0.1), flat(steel));
            }
        } else {
            pouches.inked(&rrect(-1.9, -3.9, 0.5, -0.2, 0.4), vgrad(tone(vest, 1.4), -3.9, -0.2));
            pouches.fill(&rrect(-1.9, -1.6, 0.5, -1.2, 0.1), flat(tone(vest, 0.6)));
            pouches.inked(&rrect(0.9, -3.5, 2.3, -0.3, 0.3), side(rgb(0.42, 0.44, 0.46), 2.0));
        }

        // The cloth that bunches up behind a bent knee.
        let mut knee = Shape::default();
        knee.fill(&poly(&[(-0.3, 2.3), (-2.8, 1.8), (-3.7, 0.2), (-3.0, -1.7), (-0.3, -2.1)]), vgrad(tone(trousers, 0.92), -2.1, 2.3));
        for (y, to) in [(1.0, 0.7), (-0.6, -0.2)] {
            knee.fill(&poly(&[(-3.3, y + 0.25), (-0.5, to), (-3.3, y - 0.25)]), flat(tone(trousers, 0.45)));
        }

        let mut cuff = Shape::default();
        let (wide, long) = if red { (2.2, 1.9) } else { (1.9, 1.4) };
        cuff.inked(&poly(&[(-1.7, 0.3), (1.7, 0.3), (wide, -long), (-wide, -long)]), side(tone(cloth, 0.86), wide));
        cuff.fill(&rrect(-wide, -long, wide, -long + 0.5, 0.1), flat(tone(cloth, 0.5)));

        let webbing = if red { rgb(0.25, 0.16, 0.09) } else { rgb(0.13, 0.14, 0.15) };
        let sling = strip(webbing, 0.55, 0.55, SLING_LINK);
        let mut foot = strip(steel, 0.5, 0.45, ROD_LINK);
        foot.inked(&rrect(-0.8, -1.8, 0.8, 0.6, 0.2), flat(steel));
        [
            flap(coat, 2.9, 3.2, len, None),
            flap(coat, 3.2, 3.5, len, Some(torn)),
            flap(tail, 2.5, 2.7, len, None),
            flap(tail, 2.7, 3.0, len, Some(torn)),
            load,
            foot,
            strip(steel, 0.45, 0.38, ROD_LINK),
            strip(steel, 0.38, 0.3, ROD_LINK),
            sling.clone(),
            sling.clone(),
            sling,
            pouches,
            knee,
            cuff,
        ]
        .map(|shape| meshes.add(shape.mesh()))
    });
    commands.insert_resource(GearArt(art));
}
