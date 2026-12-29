//! The boost pads: a steel frame in the road with sunken lamps that light up one after the other, the way you drive. Also
//! the other soft light that is added on top, the fire behind a car and its shine on the road.

use bevy::asset::uuid_handle;
use bevy::prelude::*;
use bevy::render::render_resource::AsBindGroup;
use bevy::shader::ShaderRef;
use tenths_sim::track::{PAD_HALF, PAD_LEN, Spot};

use crate::game::{Seat, Seen};
use crate::road::{cream, dark, steel};
use crate::shape::{Shape, Skin, on, rgb};
use crate::sky::add_shader;

const SHADER: Handle<Shader> = uuid_handle!("8b0f5d3e-3f0b-4f0e-9d55-0a6c1be7f1d2");

pub struct BoostPlugin;

impl Plugin for BoostPlugin {
    fn build(&self, app: &mut App) {
        add_shader(app, &SHADER, include_str!("boost.wesl"), "tenths/boost.wesl");
        app.add_plugins(MaterialPlugin::<Glow>::default()).add_systems(PostUpdate, press);
    }
}

/// The alpha of the colour is how strong it burns.
#[derive(Asset, AsBindGroup, TypePath, Debug, Clone)]
pub struct Glow {
    #[uniform(0)]
    pub color: LinearRgba,
    /// Cars that light up the lamps of a pad around them: the place, and how much.
    #[uniform(1)]
    cars: [Vec4; 4],
}

impl Glow {
    pub fn new(color: LinearRgba) -> Glow {
        Glow { color, cars: default() }
    }
}

/// The light of the pads. No checkpoint and no sign has this colour.
#[derive(Resource)]
pub struct Pads(pub Handle<Glow>);

pub fn amber() -> LinearRgba {
    rgb(1.0, 0.42, 0.06)
}

fn press(pads: Option<Res<Pads>>, cars: Query<(&Seat, &Seen)>, mut glows: ResMut<Assets<Glow>>, mut was: Local<bool>) {
    let mut near = [Vec4::ZERO; 4];
    for ((seat, seen), to) in cars.iter().filter(|(s, _)| s.race.car.boost > 0.0).zip(&mut near) {
        *to = seen.pos.extend((seat.race.car.boost as f32 * 2.0).min(1.0));
    }
    let any = near[0].w > 0.0;
    if (any || *was)
        && let Some(mut glow) = pads.and_then(|p| glows.get_mut(&p.0))
    {
        glow.cars = near;
    }
    *was = any;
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
    Halo = 1,
    Fire = 2,
    Pool = 3,
}

fn mark(kind: Kind, along: f32) -> LinearRgba {
    LinearRgba::rgb(kind as i32 as f32, along, 0.0)
}

/// Metres from one sunken lamp to the next, how wide its channel is, and how far its ends lie behind its tip for each
/// metre to the side. The shader has the same numbers.
const STEP: f32 = 2.2;
const WIDE: f32 = 1.05;
const LEAN: f32 = 0.45;
/// Half the size of the glare around a lamp, at most.
const HALO: f32 = 2.2;
/// Lamps along each side.
const EDGE: usize = 7;

/// What stands in the road and what shines in it.
pub fn pad(solid: &mut Shape, light: &mut Shape, pad: &Spot) {
    let (p, f, r, u) = (pad.pos.as_vec3(), pad.fwd.as_vec3(), pad.right().as_vec3(), pad.up.as_vec3());
    let (w, len) = (PAD_HALF as f32, PAD_LEN as f32);
    let at = |x: f32, z: f32, high: f32| p + r * x + f * (z - len / 2.0) + u * high;
    let turn = Mat3::from_cols(r, u, -f);
    let place = |x: f32, z: f32, high: f32| Transform { translation: at(x, z, high), rotation: Quat::from_mat3(&turn), ..default() };
    light.smooth_quad(
        [at(-w, 0.0, 0.032), at(w, 0.0, 0.032), at(w, len, 0.032), at(-w, len, 0.032)],
        [u; 4],
        [Vec2::new(-w, 0.0), Vec2::new(w, 0.0), Vec2::new(w, len), Vec2::new(-w, len)],
        mark(Kind::Pad, 0.0),
    );
    let top = 0.046;
    // As rough and dark as the road, so neither the sun nor a wet sky drowns the lamps.
    let iron = |shade: f32| on(LinearRgba::rgb(shade, shade * 1.02, shade * 1.06), Skin::Marking);
    solid.quad([at(-w, 0.0, 0.022), at(w, 0.0, 0.022), at(w, len, 0.022), at(-w, len, 0.022)], iron(0.004));
    let mut plate = |c: [(f32, f32); 4]| solid.quad(c.map(|(x, z)| at(x, z, top)), iron(0.034));
    // Steel between the channels, cut off by the frame.
    let edge = |x: f32, s: f32| (x, (s - LEAN * x.abs()).clamp(0.0, len));
    for k in -1..7 {
        let (from, to) = (k as f32 * STEP + WIDE * LEAN.hypot(1.0), (k + 1) as f32 * STEP);
        for i in 0..14 {
            let (a, b) = (i as f32 * 0.5 - w, i as f32 * 0.5 + 0.5 - w);
            plate([edge(a, from), edge(b, from), edge(b, to), edge(a, to)]);
        }
    }
    // The frame: a low ramp all around with a painted line on it.
    let (out, high) = (0.42, 0.075);
    let ring = |by: f32, high: f32| [at(-w - by, -by, high), at(w + by, -by, high), at(w + by, len + by, high), at(-w - by, len + by, high)];
    let (inner, crest, line, foot) = (ring(0.0, 0.03), ring(0.0, high), ring(0.20, high), ring(out, -0.02));
    for i in 0..4 {
        let j = (i + 1) % 4;
        solid.quad([crest[i], crest[j], inner[j], inner[i]], steel());
        solid.quad([line[i], line[j], crest[j], crest[i]], cream());
        solid.quad([foot[i], foot[j], line[j], line[i]], steel());
    }
    for k in 0..EDGE {
        let z = 0.5 + k as f32 * (len - 1.0) / (EDGE - 1) as f32;
        for x in [-w - 0.21, w + 0.21] {
            solid.cuboid(place(x, z, 0.075), Vec3::new(0.26, 0.05, 0.42), dark());
            light.cuboid(place(x, z, 0.085), Vec3::new(0.15, 0.05, 0.30), mark(Kind::Halo, z).with_blue(1.0));
            let (big, up) = (HALO, 0.20);
            let corner = |a: f32, b: f32| at(x + a * big, z, up + b * big);
            light.smooth_quad([corner(-1.0, -1.0), corner(1.0, -1.0), corner(1.0, 1.0), corner(-1.0, 1.0)], [-f; 4], [Vec2::NEG_ONE, Vec2::new(1.0, -1.0), Vec2::ONE, Vec2::new(-1.0, 1.0)], mark(Kind::Halo, z));
        }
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
