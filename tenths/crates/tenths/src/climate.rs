//! The air of each land: how far you see, how warm the light is and how rich the colours are.

use bevy::prelude::*;
use tenths_sim::ground::Land;

use crate::sky::{ALPINE, ASH, BREEZE, DESERT, DUSK, EMBER, FIRST_LIGHT, FROST, HARVEST, LANTERN, MIRROR, NEON, PINES, SILVER, SUMMIT, TRADE};

pub struct Climate {
    /// Times the haze of the hour.
    pub haze: f32,
    /// Added to the temperature of the picture.
    pub warm: f32,
    /// Times the saturation of the picture.
    pub rich: f32,
    /// Times the colour of the sun.
    pub sun: Vec3,
}

/// The light each land is known by, one of the `MOODS`.
pub fn usual(land: Land) -> usize {
    match land {
        Land::Coast => BREEZE,
        Land::Alps => ALPINE,
        Land::Canyon => DESERT,
        Land::Autumn => HARVEST,
        Land::Winter => FROST,
        Land::City => DUSK,
        Land::Lagoon => TRADE,
        Land::Port => SILVER,
        Land::Volcano => ASH,
        Land::Blossom => LANTERN,
        Land::Salt => MIRROR,
        Land::Summit => SUMMIT,
        Land::Metro => NEON,
        Land::Timber => PINES,
        Land::Gorge => EMBER,
        Land::Airfield => FIRST_LIGHT,
    }
}

pub fn climate(land: Land) -> Climate {
    let (haze, warm, rich, sun) = match land {
        Land::Coast => (0.85, 0.0, 1.02, Vec3::new(1.0, 1.0, 1.0)),
        Land::Alps => (0.62, -0.005, 1.03, Vec3::new(1.0, 1.0, 1.03)),
        Land::Canyon => (0.90, 0.014, 1.05, Vec3::new(1.05, 1.0, 0.93)),
        Land::Autumn => (1.12, 0.012, 1.05, Vec3::new(1.05, 0.99, 0.90)),
        Land::Winter => (0.80, -0.008, 0.95, Vec3::new(0.97, 1.0, 1.06)),
        Land::City => (1.15, 0.0, 0.97, Vec3::new(1.0, 1.0, 0.98)),
        Land::Lagoon => (0.70, 0.003, 1.08, Vec3::new(1.03, 1.02, 0.98)),
        Land::Port => (1.20, -0.003, 0.94, Vec3::new(0.99, 1.0, 1.01)),
        // The circuits and the long tracks have skies of their own.
        Land::Blossom | Land::Salt | Land::Summit | Land::Metro | Land::Timber | Land::Gorge | Land::Airfield => (1.0, 0.0, 1.0, Vec3::ONE),
        Land::Volcano => (1.0, 0.008, 0.98, Vec3::new(1.03, 0.99, 0.94)),
    };
    Climate { haze, warm, rich, sun }
}

impl Climate {
    pub fn tint(&self, sun: LinearRgba) -> LinearRgba {
        LinearRgba::new(sun.red * self.sun.x, sun.green * self.sun.y, sun.blue * self.sun.z, sun.alpha)
    }
}
