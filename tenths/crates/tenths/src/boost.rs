//! Soft light that is added on top: boost pads, the fire behind a car and its shine on the road.

use bevy::asset::uuid_handle;
use bevy::prelude::*;
use bevy::render::render_resource::AsBindGroup;
use bevy::shader::ShaderRef;
use tenths_sim::track::{PAD_HALF, PAD_LEN, Spot};

use crate::shape::Shape;
use crate::sky::add_shader;

const SHADER: Handle<Shader> = uuid_handle!("8b0f5d3e-3f0b-4f0e-9d55-0a6c1be7f1d2");

pub struct BoostPlugin;

impl Plugin for BoostPlugin {
    fn build(&self, app: &mut App) {
        add_shader(app, &SHADER, include_str!("boost.wesl"), "tenths/boost.wesl");
        app.add_plugins(MaterialPlugin::<Glow>::default());
    }
}

/// The alpha of the colour is how strong it burns.
#[derive(Asset, AsBindGroup, TypePath, Debug, Clone)]
pub struct Glow {
    #[uniform(0)]
    pub color: LinearRgba,
}

impl Material for Glow {
    fn fragment_shader() -> ShaderRef {
        SHADER.into()
    }

    fn alpha_mode(&self) -> AlphaMode {
        AlphaMode::Add
    }

    fn enable_shadows() -> bool {
        false
    }
}

/// What the shader draws. It reads it from the red of the vertex colour.
#[derive(Clone, Copy)]
enum Kind {
    Pad = 0,
    Curtain = 1,
    Fire = 2,
    Pool = 3,
}

fn mark(kind: Kind, along: f32) -> LinearRgba {
    LinearRgba::rgb(kind as i32 as f32, along, 0.0)
}

pub fn pad(shape: &mut Shape, pad: &Spot) {
    let (p, f, r, u) = (pad.pos.as_vec3(), pad.fwd.as_vec3(), pad.right().as_vec3(), pad.up.as_vec3());
    let (w, len) = (PAD_HALF as f32, PAD_LEN as f32);
    let at = |x: f32, z: f32, high: f32| p + r * x + f * (z - len / 2.0) + u * high;
    shape.smooth_quad(
        [at(-w, 0.0, 0.034), at(w, 0.0, 0.034), at(w, len, 0.034), at(-w, len, 0.034)],
        [u; 4],
        [Vec2::new(-1.0, 0.0), Vec2::new(1.0, 0.0), Vec2::new(1.0, len), Vec2::new(-1.0, len)],
        mark(Kind::Pad, 0.0),
    );
    for x in [-w, w] {
        let q = [at(x, 0.0, 0.03), at(x, len, 0.03), at(x, len, 0.95), at(x, 0.0, 0.95)];
        let uv = [Vec2::ZERO, Vec2::new(0.0, len), Vec2::new(1.0, len), Vec2::new(1.0, 0.0)];
        shape.smooth_quad(q, [r; 4], uv, mark(Kind::Curtain, 0.0));
        shape.smooth_quad([q[3], q[2], q[1], q[0]], [r; 4], [uv[3], uv[2], uv[1], uv[0]], mark(Kind::Curtain, 0.0));
    }
}

/// One metre of fire towards +z.
pub fn fire() -> Mesh {
    let mut shape = Shape::default();
    let rings = [(0.0, 0.050), (0.06, 0.072), (0.16, 0.084), (0.30, 0.076), (0.48, 0.056), (0.68, 0.034), (0.86, 0.015), (1.0, 0.002)];
    shape.lathe(Vec3::ZERO, Vec3::Z, &rings, 20, |k| mark(Kind::Fire, rings[k].0));
    shape.mesh()
}

/// The shine of the fire on the road, two metres wide and long.
pub fn pool() -> Mesh {
    let mut shape = Shape::default();
    let corner = |x: f32, z: f32| Vec3::new(x, 0.0, z);
    shape.smooth_quad(
        [corner(-1.0, 1.0), corner(1.0, 1.0), corner(1.0, -1.0), corner(-1.0, -1.0)],
        [Vec3::Y; 4],
        [Vec2::new(-1.0, 1.0), Vec2::ONE, Vec2::new(1.0, -1.0), Vec2::NEG_ONE],
        mark(Kind::Pool, 0.0),
    );
    shape.mesh()
}
