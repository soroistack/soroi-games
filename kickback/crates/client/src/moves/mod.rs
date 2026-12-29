//! What makes a soldier alive on top of the clips: feet on the ground, reactions, faces, care for the wounded, loose gear.
//! `soldier_view` asks the pure parts (feet, react, gesture, care, ground, toll, flow) while it builds the pose.
//! Faces and gear are drawn after it from the `Frame` it leaves on each rig.

use bevy::prelude::*;

use crate::soldier_view::SoldierMaterial;

pub mod care;
pub mod face;
pub mod feet;
pub mod flow;
pub mod gear;
pub mod gesture;
pub mod ground;
pub mod react;
pub mod toll;

/// Runs after the soldiers have their pose of this frame.
#[derive(SystemSet, Clone, PartialEq, Eq, Hash, Debug)]
pub struct Dressed;

/// The pose of this frame in the space of the rig's root entity: feet at (0, 0), facing +X, y up. The root mirrors it.
/// Children of the root use these numbers as they are. It sits on the rig's root next to `SoldierRig`.
#[derive(Component, Clone, Default)]
pub struct Frame {
    /// False while the soldier is hidden. Nothing else is then up to date.
    pub shown: bool,
    /// First frame after a spawn or a jump in place: loose things start at rest.
    pub fresh: bool,
    /// +1 when the root draws the soldier facing right, -1 left.
    pub face: f32,
    /// Where the root's (0, 0) is in the world, the root's turn (rolls) and its scale (x carries the mirror).
    pub origin: Vec2,
    pub turn: f32,
    pub scale: Vec2,
    pub vel: Vec2,
    pub grounded: bool,
    /// 0..1.
    pub prone: f32,
    /// The head stands on the neck point. A head turned over the shoulder has `head_back` true: its mesh x is mirrored.
    pub neck: Vec2,
    pub head_angle: f32,
    pub head_back: bool,
    /// The torso stands on the hip point, turned by `lean` (0 upright, negative forward).
    pub hip: Vec2,
    pub lean: f32,
    /// Index 0 is the near limb (drawn in front), 1 the far one.
    pub shoulders: [Vec2; 2],
    pub elbows: [Vec2; 2],
    pub hands: [Vec2; 2],
    pub hips: [Vec2; 2],
    pub knees: [Vec2; 2],
    pub ankles: [Vec2; 2],
    pub gun: Vec2,
    pub gun_angle: f32,
    /// World angle of the aim, before the mirror.
    pub aim: f32,
    /// Seconds since the last own shot.
    pub shot_age: f32,
    /// 0..1, how much bullets passing by press on this soldier right now.
    pub fear: f32,
    /// Counts breaths, a whole number is the moment one goes out.
    pub breath: f32,
    /// 0..1, how cold he is and how wet his clothes are.
    pub cold: f32,
    pub wet: f32,
    /// 0 for the red kit (shemagh), 1 for the blue kit (helmet).
    pub role: usize,
    /// This soldier's own lit and shaded materials, with its mud, wet cloth and lights.
    pub paint: [Handle<SoldierMaterial>; 2],
}

impl Frame {
    /// A point of the rig in the world.
    pub fn world(&self, v: Vec2) -> Vec2 {
        self.origin + Vec2::from_angle(self.turn).rotate(v * self.scale)
    }

    /// A point of the world in the rig.
    pub fn local(&self, v: Vec2) -> Vec2 {
        Vec2::from_angle(-self.turn).rotate(v - self.origin) / self.scale
    }
}

pub struct MovesPlugin;

impl Plugin for MovesPlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins((face::FacePlugin, gear::GearPlugin, care::CarePlugin, toll::TollPlugin));
    }
}

/// What the ground and the weather add to the pose, in the space of the rig.
#[derive(Default, Clone, Copy)]
pub struct Posture {
    pub hip: Vec2,
    pub lean: f32,
    pub head: f32,
    pub shoulder: Vec2,
    pub gun: Vec2,
    pub gun_angle: f32,
    /// The free hand goes to this spot from the feet, with this weight.
    pub hand: Option<(Vec2, f32)>,
}

impl std::ops::Add for Posture {
    type Output = Posture;

    fn add(self, b: Posture) -> Posture {
        let hand = match (self.hand, b.hand) {
            (Some(x), Some(y)) => Some(if x.1 > y.1 { x } else { y }),
            (x, y) => x.or(y),
        };
        Posture {
            hip: self.hip + b.hip,
            lean: self.lean + b.lean,
            head: self.head + b.head,
            shoulder: self.shoulder + b.shoulder,
            gun: self.gun + b.gun,
            gun_angle: self.gun_angle + b.gun_angle,
            hand,
        }
    }
}

fn lerp(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

fn smooth(x: f32) -> f32 {
    let x = x.clamp(0.0, 1.0);
    x * x * (3.0 - 2.0 * x)
}

/// 0 outside `a..b`, rising to 1 in the middle and back.
fn bump(t: f32, a: f32, b: f32) -> f32 {
    let u = ((t - a) / (b - a)).clamp(0.0, 1.0);
    (u * std::f32::consts::PI).sin().powi(2)
}
