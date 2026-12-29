//! Strokes of an engineer. Both clips start as the blade hits, so each stroke of the sim restarts them.

use crate::anim::{Clip, Frame};

const fn frame(hip: [f32; 2], lean: f32, gun: [f32; 2], gun_angle: f32) -> Frame {
    Frame { hip, lean, head: lean * 0.5, ankles: [[7.0, 1.5], [-6.0, 1.5]], boots: [0.0, -0.15], hands: [[0.0; 2]; 2], gun, gun_angle, item: 0 }
}

/// Into the earth, up with a full blade, over the lip and back.
pub const DIG: Clip = Clip {
    looped: false,
    stride: 0.0,
    frames: &[
        frame([1.0, 17.5], -0.5, [4.0, -3.0], -1.15),
        frame([0.5, 18.5], -0.42, [2.5, -4.0], -0.95),
        frame([-0.5, 21.0], -0.2, [2.0, -6.0], -0.35),
        frame([-1.5, 22.5], 0.02, [1.0, -5.0], 0.4),
        frame([-1.0, 22.5], -0.04, [0.0, -3.5], 0.15),
        frame([0.0, 21.0], -0.22, [1.0, -1.5], -0.6),
        frame([1.0, 18.0], -0.46, [3.5, -2.0], -1.1),
    ],
};

/// A knock with the flat of the blade.
pub const KNOCK: Clip = Clip {
    looped: false,
    stride: 0.0,
    frames: &[
        frame([0.5, 19.0], -0.34, [3.0, -5.0], -0.7),
        frame([0.0, 19.6], -0.28, [2.0, -4.5], -0.45),
        frame([-0.8, 20.8], -0.12, [0.0, -2.5], 0.35),
        frame([-1.0, 21.0], -0.08, [-1.0, -1.5], 0.7),
        frame([0.2, 19.6], -0.28, [2.0, -4.0], -0.45),
    ],
};
