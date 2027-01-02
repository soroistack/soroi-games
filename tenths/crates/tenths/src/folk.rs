//! People. One body with joints that the shader moves (sway.wesl), for the crowd in one mesh and for crew and marshals
//! one by one.

use std::collections::HashMap;

use bevy::asset::RenderAssetUsages;
use bevy::mesh::{Indices, PrimitiveTopology};
use bevy::prelude::*;

use crate::shape::{Shape, Skin, on, rgb};

/// The joints, as in sway.wesl.
#[derive(Clone, Copy)]
enum Joint {
    Chest = 0,
    Head = 1,
    Arm = 2,
    Hand = 3,
    Thigh = 4,
    Shin = 5,
    /// Held in the right hand.
    Held = 6,
    Cloth = 7,
    Phone = 8,
    Umbrella = 9,
    /// The lamp of the phone, on when it is dark.
    Torch = 10,
}

#[derive(Clone, Copy, PartialEq)]
pub enum Role {
    Stands = 0,
    Sits = 1,
    /// Waves a flag of their own.
    Fan = 2,
    /// Crew and marshals: the tag of the mesh says what they do.
    Works = 3,
    /// Stands, and has an umbrella for the rain.
    Covered = 4,
}

#[derive(Clone, Copy)]
pub enum Dress {
    Visitor { cold: bool },
    Crew,
    Marshal,
}

#[derive(Default)]
struct Body {
    pos: Vec<[f32; 3]>,
    normal: Vec<[f32; 3]>,
    color: Vec<[f32; 4]>,
    uv: Vec<[f32; 2]>,
    /// Where the feet stand, and which way the person looks.
    root: Vec<[f32; 4]>,
    index: Vec<u32>,
}

impl Body {
    fn mesh(self) -> Mesh {
        Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::RENDER_WORLD)
            .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, self.pos)
            .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, self.normal)
            .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, self.color)
            .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, self.uv)
            .with_inserted_attribute(Mesh::ATTRIBUTE_TANGENT, self.root)
            .with_inserted_indices(Indices::U32(self.index))
    }
}

/// Seconds of life differ, and so does the height: both come from the luck.
fn tall(luck: f32) -> f32 {
    0.92 + 0.16 * luck
}

/// Everybody around a track, in squares, each close up and from far away.
#[derive(Default)]
pub struct Folks(HashMap<(i32, i32), [Body; 2]>);

const SQUARE: f32 = 36.0;

impl Folks {
    pub fn person(&mut self, dice: &mut fastrand::Rng, feet: Vec3, to: Vec3, along: f32, role: Role, cold: bool, roof: bool) {
        let role = match dice.f32() {
            d if role == Role::Stands && d < 0.09 => Role::Fan,
            d if !roof && d > 0.76 => Role::Covered,
            _ => role,
        };
        let yaw = f32::atan2(-to.x, -to.z) + (dice.f32() - 0.5) * 0.35;
        let luck = dice.f32() * 0.98;
        let look = dice.u64(..);
        let bodies = self.0.entry(((feet.x / SQUARE).floor() as i32, (feet.z / SQUARE).floor() as i32)).or_default();
        for (body, fine) in bodies.iter_mut().zip([true, false]).filter(|one| !one.1 || !cfg!(target_arch = "wasm32")) {
            put(body, look, feet, yaw, luck, along.rem_euclid(1.0).min(0.99), role, Dress::Visitor { cold }, None, fine);
        }
    }

    pub fn meshes(self) -> Vec<[Mesh; 2]> {
        self.0.into_values().map(|bodies| bodies.map(Body::mesh)).collect()
    }
}

/// Somebody who moves on their own.
pub fn worker(seed: u64, dress: Dress, flag: Option<Flag>) -> Mesh {
    let mut body = Body::default();
    put(&mut body, seed, Vec3::ZERO, 0.0, 0.5, 0.0, Role::Works, dress, flag, true);
    body.mesh()
}

#[derive(Clone, Copy, PartialEq)]
pub enum Flag {
    Checkers,
    Plain(LinearRgba),
}

fn put(body: &mut Body, look: u64, feet: Vec3, yaw: f32, luck: f32, along: f32, role: Role, dress: Dress, flag: Option<Flag>, fine: bool) {
    let mut dice = fastrand::Rng::with_seed(look);
    let turn = Quat::from_rotation_y(yaw);
    let size = tall(luck);
    for (joint, shape) in model(&mut dice, role, dress, flag, has_phone(role, luck), fine) {
        let base = body.pos.len() as u32;
        let (pos, normal, color, index) = shape.take();
        for ((p, n), c) in pos.into_iter().zip(normal).zip(color) {
            body.pos.push((feet + turn * Vec3::from(p) * size).to_array());
            body.normal.push((turn * Vec3::from(n)).to_array());
            body.color.push(c);
            body.uv.push([role as i32 as f32 + along, joint as i32 as f32 + luck]);
            body.root.push([feet.x, feet.y, feet.z, yaw]);
        }
        body.index.extend(index.into_iter().map(|i| i + base));
    }
}

/// Who films or waves a light, as in sway.wesl.
fn has_phone(role: Role, luck: f32) -> bool {
    matches!(role, Role::Stands | Role::Sits) && matches!(((luck * 7.31).fract() * 7.0) as i32, 3 | 5)
}

/// Standing straight with the arms down, looking to -z, feet on the ground.
fn model(dice: &mut fastrand::Rng, role: Role, dress: Dress, flag: Option<Flag>, phone: bool, fine: bool) -> Vec<(Joint, Shape)> {
    let folk = |c: LinearRgba| on(c, Skin::Folk);
    let cloths = [
        rgb(0.80, 0.25, 0.17), rgb(0.92, 0.90, 0.85), rgb(0.16, 0.26, 0.42), rgb(0.88, 0.66, 0.27), rgb(0.16, 0.17, 0.19), rgb(0.20, 0.46, 0.44),
        rgb(0.74, 0.47, 0.50), rgb(0.44, 0.48, 0.36), rgb(0.60, 0.63, 0.66), rgb(0.46, 0.22, 0.24), rgb(0.95, 0.94, 0.91), rgb(0.44, 0.55, 0.66),
        rgb(0.30, 0.32, 0.35), rgb(0.72, 0.64, 0.52), rgb(0.88, 0.87, 0.84), rgb(0.24, 0.30, 0.28),
    ];
    let skin = folk([rgb(0.92, 0.74, 0.62), rgb(0.86, 0.66, 0.53), rgb(0.72, 0.51, 0.38), rgb(0.48, 0.32, 0.23), rgb(0.94, 0.78, 0.68)][dice.usize(0..5)]);
    let hair = folk([rgb(0.10, 0.08, 0.06), rgb(0.26, 0.17, 0.10), rgb(0.44, 0.30, 0.16), rgb(0.76, 0.61, 0.38), rgb(0.58, 0.57, 0.55), rgb(0.50, 0.22, 0.11)][dice.usize(0..6)]);
    let any = |dice: &mut fastrand::Rng| folk(cloths[dice.usize(0..cloths.len())]);
    let (mut shirt, mut legs, mut sleeve, mut hat) = (any(dice), folk([rgb(0.17, 0.22, 0.33), rgb(0.12, 0.12, 0.14), rgb(0.50, 0.44, 0.35), rgb(0.30, 0.38, 0.50), rgb(0.24, 0.25, 0.26)][dice.usize(0..5)]), skin, None);
    let mut shoes = folk([rgb(0.88, 0.87, 0.84), rgb(0.10, 0.10, 0.11), rgb(0.35, 0.22, 0.14)][dice.usize(0..3)]);
    let long_hair = dice.f32() < 0.42;
    let wide = 0.92 + dice.f32() * 0.24;
    let mut stripe = None;
    match dress {
        Dress::Visitor { cold } => {
            if cold || dice.f32() < 0.45 {
                sleeve = shirt;
            }
            if cold || dice.f32() < 0.34 {
                hat = Some((any(dice), !cold));
            }
            if dice.f32() < 0.22 {
                stripe = Some(any(dice));
            }
        }
        Dress::Crew => {
            (shirt, legs, sleeve) = (folk(rgb(0.10, 0.12, 0.15)), folk(rgb(0.10, 0.12, 0.15)), folk(rgb(0.10, 0.12, 0.15)));
            stripe = Some(folk(rgb(0.92, 0.26, 0.16)));
            shoes = folk(rgb(0.10, 0.10, 0.11));
            hat = Some((folk(rgb(0.92, 0.26, 0.16)), false));
        }
        Dress::Marshal => {
            (shirt, legs, sleeve) = (folk(rgb(0.98, 0.42, 0.08)), folk(rgb(0.98, 0.42, 0.08)), folk(rgb(0.98, 0.42, 0.08)));
            stripe = Some(folk(rgb(0.93, 0.93, 0.80)));
            hat = Some((folk(rgb(0.95, 0.95, 0.92)), true));
        }
    }
    let around = if fine { 9 } else { 5 };
    // A round thing pressed flat from the front to the back.
    let round = |low: Vec3, high: Vec3, rings: &[(f32, f32)], flat: f32, count: usize, color: &dyn Fn(usize) -> LinearRgba| {
        let mut shape = Shape::default();
        shape.lathe(Vec3::ZERO, high - low, rings, count, color);
        let mut out = Shape::default();
        out.add_flat(shape, low, Vec3::new(1.0, 1.0, flat));
        out
    };
    let mut parts = Vec::new();

    let w = wide;
    let chest: &[(f32, f32)] = if fine {
        &[(0.0, 0.03), (0.02, 0.150), (0.10, 0.152), (0.30, 0.138), (0.46, 0.150), (0.4601, 0.150), (0.66, 0.184), (0.6601, 0.184), (0.80, 0.188), (0.90, 0.150), (0.96, 0.092), (1.0, 0.055)]
    } else {
        &[(0.0, 0.15), (0.45, 0.158), (0.80, 0.195), (1.0, 0.05)]
    };
    let rings: Vec<(f32, f32)> = chest.iter().map(|(t, r)| (*t, r * w)).collect();
    parts.push((Joint::Chest, round(Vec3::Y * 0.86, Vec3::Y * 1.47, &rings, 0.64, around + 1, &|k| match stripe {
        Some(c) if fine && (k == 5 || k == 6) => c,
        _ => shirt,
    })));
    if fine {
        parts.push((Joint::Chest, round(Vec3::Y * 1.42, Vec3::Y * 1.55, &[(0.0, 0.052), (1.0, 0.048)], 1.0, 7, &|_| skin)));
    }

    let head: &[(f32, f32)] = if fine {
        &[(0.0, 0.015), (0.08, 0.052), (0.30, 0.080), (0.55, 0.092), (0.80, 0.080), (0.95, 0.042), (1.0, 0.005)]
    } else {
        &[(0.0, 0.03), (0.4, 0.088), (0.8, 0.08), (1.0, 0.01)]
    };
    parts.push((Joint::Head, round(Vec3::new(0.0, 1.505, -0.012), Vec3::new(0.0, 1.735, -0.012), head, 1.12, around, &|_| skin)));
    if fine {
        let mut face = Shape::default();
        let at = |x: f32, y: f32, z: f32| Transform::from_xyz(x, y, z);
        face.cuboid(at(0.0, 1.615, -0.119).with_rotation(Quat::from_rotation_x(0.22)), Vec3::new(0.022, 0.042, 0.026), skin);
        let dark = folk(rgb(0.09, 0.07, 0.07));
        let glasses = matches!(dress, Dress::Visitor { cold: false }) && dice.f32() < 0.35;
        for s in [-1.0f32, 1.0] {
            let size = if glasses { Vec3::new(0.052, 0.030, 0.012) } else { Vec3::new(0.020, 0.013, 0.010) };
            face.cuboid(at(s * 0.033, 1.638, -0.103).with_rotation(Quat::from_rotation_y(-s * 0.30)), size, dark);
            face.cuboid(at(s * 0.034, 1.659, -0.103).with_rotation(Quat::from_rotation_y(-s * 0.30)), Vec3::new(0.032, 0.007, 0.010), hair);
            face.cuboid(at(s * 0.093, 1.622, 0.0), Vec3::new(0.018, 0.045, 0.030), skin);
        }
        // An open mouth, because they shout.
        face.cuboid(at(0.0, 1.567, -0.092), Vec3::new(0.036, 0.013, 0.012), folk(rgb(0.42, 0.13, 0.12)));
        parts.push((Joint::Head, face));
    }
    let (low, back) = if long_hair { (1.45, 0.030) } else { (1.575, 0.018) };
    let top = hat.map_or(hair, |h| h.0);
    parts.push((Joint::Head, round(Vec3::new(0.0, low, back), Vec3::new(0.0, 1.725, back), &[(0.0, 0.050), (0.35, 0.088), (0.75, 0.094), (1.0, 0.03)], 1.0, around, &|_| hair)));
    parts.push((Joint::Head, round(Vec3::new(0.0, 1.668, 0.0), Vec3::new(0.0, 1.775, 0.004), &[(0.0, 0.103), (0.45, 0.101), (0.85, 0.062), (1.0, 0.004)], 1.14, around, &|_| top)));
    if let Some((color, true)) = hat
        && fine
    {
        let mut peak = Shape::default();
        peak.cuboid(Transform::from_xyz(0.0, 1.682, -0.145).with_rotation(Quat::from_rotation_x(-0.18)), Vec3::new(0.150, 0.012, 0.105), color);
        parts.push((Joint::Head, peak));
    }

    let six = if fine { 7 } else { 4 };
    for s in [-1.0f32, 1.0] {
        let shoulder = Vec3::new(0.200 * s, 1.40, 0.0);
        parts.push((Joint::Arm, round(shoulder - Vec3::Y * 0.325, shoulder + Vec3::Y * 0.062, if fine { &[(0.0, 0.0), (0.05, 0.030), (0.12, 0.042), (0.55, 0.049), (0.80, 0.060), (0.93, 0.050), (1.0, 0.0)] } else { &[(0.0, 0.041), (0.8, 0.058), (1.0, 0.01)] }, 1.0, six, &|_| shirt)));
        let hand = shoulder - Vec3::Y * 0.60;
        let gloves = if matches!(dress, Dress::Visitor { .. }) { skin } else { shoes };
        let mut fist = Shape::default();
        if fine {
            // Three fingers wide and one thumb.
            fist.cuboid(Transform::from_translation(hand + Vec3::new(0.0, 0.052, 0.0)), Vec3::new(0.030, 0.085, 0.072), gloves);
            fist.cuboid(Transform::from_translation(hand + Vec3::new(0.0, -0.010, 0.004)), Vec3::new(0.022, 0.060, 0.060), gloves);
            fist.cuboid(Transform::from_translation(hand + Vec3::new(-0.012 * s, 0.040, -0.044)).with_rotation(Quat::from_rotation_x(0.5)), Vec3::new(0.020, 0.058, 0.020), gloves);
        }
        parts.push((Joint::Hand, fist));
        parts.push((Joint::Hand, round(hand + Vec3::Y * 0.075, shoulder - Vec3::Y * 0.255, if fine { &[(0.0, 0.026), (0.12, 0.028), (0.1201, 0.034), (0.75, 0.044), (0.92, 0.036), (1.0, 0.0)] } else { &[(0.0, 0.034), (1.0, 0.043)] }, 1.0, six, &|k| if fine && k < 2 { gloves } else { sleeve })));
        let hip = Vec3::new(0.088 * s * w, 0.92, 0.0);
        let knee = hip.with_y(0.48);
        parts.push((Joint::Thigh, round(knee - Vec3::Y * 0.05, hip + Vec3::Y * 0.04, if fine { &[(0.0, 0.0), (0.05, 0.040), (0.12, 0.057), (0.6, 0.076), (0.9, 0.084), (1.0, 0.03)] } else { &[(0.0, 0.055), (1.0, 0.084)] }, 1.0, six, &|_| legs)));
        parts.push((Joint::Shin, round(hip.with_y(0.06), knee + Vec3::Y * 0.05, if fine { &[(0.0, 0.048), (0.55, 0.058), (0.85, 0.056), (0.95, 0.040), (1.0, 0.0)] } else { &[(0.0, 0.048), (1.0, 0.055)] }, 1.0, six, &|_| legs)));
        if fine {
            let mut shoe = Shape::default();
            let (x, w) = (hip.x, 0.043);
            let v = |sx: f32, y: f32, z: f32| Vec3::new(x + sx * w, y, z);
            shoe.hexa([v(-0.9, 0.0, 0.085), v(0.9, 0.0, 0.085), v(0.75, 0.0, -0.175), v(-0.75, 0.0, -0.175), v(-0.8, 0.105, 0.070), v(0.8, 0.105, 0.070), v(0.6, 0.045, -0.160), v(-0.6, 0.045, -0.160)], shoes);
            parts.push((Joint::Shin, shoe));
        }
    }
    if phone {
        let hand = Vec3::new(0.200, 0.80, 0.0);
        let mut body = Shape::default();
        body.cuboid(Transform::from_translation(hand - Vec3::Y * 0.05), Vec3::new(0.078, 0.150, 0.012), folk(rgb(0.09, 0.09, 0.10)));
        parts.push((Joint::Phone, body));
        let mut torch = Shape::default();
        torch.lathe(hand - Vec3::Y * 0.17, hand - Vec3::Y * 0.09, &[(0.0, 0.0), (0.5, 0.040), (1.0, 0.0)], 4, |_| folk(LinearRgba::rgb(1.0, 0.93, 0.80)));
        parts.push((Joint::Torch, torch));
    }
    if role == Role::Covered {
        let (grip, tip) = (Vec3::new(0.19, 1.22, -0.36), Vec3::new(0.10, 2.10, -0.10));
        let mut cover = Shape::default();
        cover.tube(grip, tip, 0.011, folk(rgb(0.30, 0.32, 0.35)));
        let colors = [any(dice), any(dice)];
        let panels = if fine { 8 } else { 6 };
        let turn = Quat::from_rotation_arc(Vec3::Y, (tip - grip).normalize());
        let rings: &[(f32, f32)] = if fine { &[(0.0, 0.0), (0.34, -0.06), (0.60, -0.23)] } else { &[(0.0, 0.0), (0.58, -0.21)] };
        for i in 0..panels {
            let v = |i: usize, (r, y): (f32, f32)| {
                let a = i as f32 / panels as f32 * std::f32::consts::TAU;
                tip + turn * Vec3::new(a.cos() * r, y, -a.sin() * r)
            };
            for pair in rings.windows(2) {
                let q = [v(i, pair[1]), v(i + 1, pair[1]), v(i + 1, pair[0]), v(i, pair[0])];
                cover.quad(q, colors[i % 2]);
                cover.quad([q[3], q[2], q[1], q[0]], folk(colors[i % 2] * 0.5));
            }
        }
        parts.push((Joint::Umbrella, cover));
    }
    let flag = flag.or((role == Role::Fan).then(|| Flag::Plain(cloths[dice.usize(0..7)])));
    if let Some(flag) = flag {
        // The stick goes on from the hand, so it stands up when the arm does.
        let hand = Vec3::new(0.200, 0.86, 0.0);
        let long = if role == Role::Works { 1.35 } else { 1.0 };
        let mut stick = Shape::default();
        stick.lathe(hand + Vec3::Y * 0.14, hand - Vec3::Y * long, &[(0.0, 0.013), (1.0, 0.011)], 5, |_| folk(rgb(0.80, 0.78, 0.72)));
        parts.push((Joint::Held, stick));
        let (across, down) = if role == Role::Works { (1.05, 0.78) } else { (0.72, 0.48) };
        let (columns, rows) = if fine { (8, 6) } else { (3, 2) };
        let mut cloth = Shape::default();
        for x in 0..columns {
            for y in 0..rows {
                let color = match flag {
                    Flag::Checkers => {
                        let light = if (x + y) % 2 == 0 { 0.90 } else { 0.05 };
                        LinearRgba::rgb(light, light, light)
                    }
                    Flag::Plain(c) => c,
                };
                let v = |x: usize, y: usize| hand + Vec3::new(0.0, -long + y as f32 / rows as f32 * down, x as f32 / columns as f32 * across);
                let q = [v(x, y), v(x + 1, y), v(x + 1, y + 1), v(x, y + 1)];
                cloth.quad(q, folk(color));
                cloth.quad([q[3], q[2], q[1], q[0]], folk(color));
            }
        }
        parts.push((Joint::Cloth, cloth));
    }
    parts
}

/// What a worker does, for the shader.
#[derive(Clone, Copy, PartialEq)]
pub enum Pose {
    Stand = 0,
    Walk = 1,
    Kneel = 2,
    Wave = 3,
    /// Holds something over somebody else.
    Hold = 4,
    Cheer = 5,
    /// Pushes or pulls with both hands, walking.
    Push = 6,
    /// The flag up and still.
    Show = 7,
    /// Walks with something held up.
    Carry = 8,
}

pub fn tag(pose: Pose, phase: f32, much: f32) -> u32 {
    let turn = (phase / std::f32::consts::TAU).rem_euclid(1.0);
    pose as u32 | ((turn * 255.0) as u32) << 4 | ((much.clamp(0.0, 1.0) * 255.0) as u32) << 12
}
