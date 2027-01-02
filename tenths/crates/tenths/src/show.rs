//! The seven seconds before the first start on a track: four short shots of the people, the road, the car and the crew.
//! Any key ends it.

use bevy::prelude::*;
use tenths_sim::track::Track;

use crate::noise::smoothstep;

/// Seconds.
pub const SHOW: f32 = 7.0;

/// When each shot begins.
const CUTS: [f32; 4] = [0.0, 1.9, 3.7, 5.3];

pub fn skipped(keys: &ButtonInput<KeyCode>, pads: &Query<&Gamepad>) -> bool {
    keys.any_just_pressed([KeyCode::Enter, KeyCode::NumpadEnter, KeyCode::Space, KeyCode::KeyW, KeyCode::ArrowUp, KeyCode::KeyA, KeyCode::KeyD, KeyCode::KeyS])
        || pads.iter().any(|p| p.any_just_pressed([GamepadButton::South, GamepadButton::East, GamepadButton::West, GamepadButton::RightTrigger2, GamepadButton::Start]))
}

/// The camera at this second of the show, and how wide it looks. The crowd is at the stand, if there is one.
pub fn film(t: f32, track: &Track, stand: Option<Vec3>) -> (Transform, f32) {
    let start = &track.start;
    let (p, f, r) = (start.pos.as_vec3(), start.fwd.as_vec3(), start.right().as_vec3());
    let half = start.half as f32;
    let side = stand.map_or(1.0, |s| if (s - p).dot(r) > 0.0 { 1.0 } else { -1.0 });
    let shot = CUTS.iter().rposition(|c| t >= *c).unwrap_or(0);
    let from = CUTS[shot];
    let to = CUTS.get(shot + 1).copied().unwrap_or(SHOW);
    let k = (t - from) / (to - from);
    let glide = k * 0.75 + smoothstep(0.0, 1.0, k) * 0.25;
    let v = |x: f32, y: f32, z: f32| p + r * side * x + Vec3::Y * y + f * z;
    let (eye, at, fov) = match (shot, stand) {
        // Along the faces in the stand.
        (0, Some(stand)) => {
            let middle = stand - p;
            let along = middle.dot(f);
            let row = v(middle.dot(r) * side - 2.2, middle.y + 0.7, along + 5.0 - 9.0 * glide);
            (v(half - 3.4, 2.6 + 0.5 * glide, along - 7.0 + 5.0 * glide), row, 34.0)
        }
        // Down onto the road ahead.
        (0, None) => (v(-half * 0.3, 15.0 - 5.0 * glide, -26.0 + 6.0 * glide), v(0.0, 1.0, 30.0), 50.0),
        (1, _) => (v(-half - 5.0 + 5.0 * glide, 9.5 - 3.6 * glide, -15.0 + 3.0 * glide), v(1.0 * side, 1.5, 16.0 + 4.0 * glide), 52.0),
        // Low beside the car while they work on it.
        (2, _) => (v(-4.3 + 0.2 * glide, 0.75, -4.8 + 2.4 * glide), v(-0.2, 0.72, 0.7), 40.0),
        // From ahead when everybody leaves it.
        _ => (v(-0.9 + 0.5 * glide, 0.95 + 0.35 * glide, 14.5 - 4.5 * glide), v(0.0, 0.85, 0.0), 32.0),
    };
    let floor = track.ground.high(eye.x as f64, eye.z as f64) as f32 + 0.6;
    let eye = eye.with_y(eye.y.max(floor).max(1.0));
    (Transform::from_translation(eye).looking_at(at, Vec3::Y), fov)
}
