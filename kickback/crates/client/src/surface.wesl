import bevy_sprite_render::mesh2d::{functions as mesh, view_bindings::globals};

// Rain, day, wind, and how much the fire and lamps near the water may tint it.
@group(constants::MATERIAL_BIND_GROUP) @binding(0) var<uniform> air: vec4<f32>;

struct Vertex {
    @builtin(instance_index) instance: u32,
    @location(0) position: vec3<f32>,
    // The sky it mirrors.
    @location(1) sky: vec3<f32>,
    // x: 0 at the water line in front, 1 at the far shore. y: how far under the line.
    @location(2) place: vec2<f32>,
    // Mud, foam, depth to the bed, and how much there is of it at the shore.
    @location(3) water: vec4<f32>,
}

struct Varying {
    @builtin(position) position: vec4<f32>,
    @location(0) at: vec2<f32>,
    @location(1) sky: vec3<f32>,
    @location(2) place: vec2<f32>,
    @location(3) water: vec4<f32>,
}

const CLEAR_TOP: vec3<f32> = vec3(0.008, 0.014, 0.017);
const CLEAR_DEEP: vec3<f32> = vec3(0.004, 0.008, 0.01);
const MUD_TOP: vec3<f32> = vec3(0.06, 0.045, 0.026);
const MUD_DEEP: vec3<f32> = vec3(0.034, 0.025, 0.015);

@vertex
fn vertex(v: Vertex) -> Varying {
    var out: Varying;
    let world = mesh::get_world_from_local(v.instance);
    out.position = mesh::mesh2d_position_local_to_clip(world, vec4<f32>(v.position, 1.0));
    out.at = v.position.xy;
    out.sky = v.sky;
    out.place = v.place;
    out.water = v.water;
    return out;
}

fn hash(p: vec2<f32>) -> f32 {
    var q = fract(p * vec2(0.1031, 0.1030));
    q += dot(q, q.yx + 33.33);
    return fract((q.x + q.y) * q.x);
}

fn noise(p: vec2<f32>) -> f32 {
    let i = floor(p);
    let f = fract(p);
    let u = f * f * (3.0 - 2.0 * f);
    return mix(mix(hash(i), hash(i + vec2(1.0, 0.0)), u.x), mix(hash(i + vec2(0.0, 1.0)), hash(i + vec2(1.0, 1.0)), u.x), u.y);
}

// The body of the water at this depth, before any light on it.
fn body(depth: f32, in: Varying) -> vec3<f32> {
    let k = 1.0 - exp(-max(depth, 0.0) / 26.0);
    return mix(mix(CLEAR_TOP, CLEAR_DEEP, k), mix(MUD_TOP, MUD_DEEP, k), in.water.x);
}

// Rings of rain on a surface seen flat: one drop in each cell, at its own time.
fn rings(p: vec2<f32>, t: f32) -> f32 {
    let cell = floor(p);
    let seed = hash(cell + 3.1);
    let age = fract(t * 1.1 + seed);
    let round = floor(t * 1.1 + seed);
    let middle = 0.3 + 0.4 * vec2(hash(cell + round), hash(cell - round));
    let d = length((fract(p) - middle) * vec2(1.0, 1.0));
    return smoothstep(0.07, 0.0, abs(d - age * 0.3)) * (1.0 - age);
}

// The surface from the line in front to the far shore, seen at a flat angle.
fn plane(in: Varying) -> vec4<f32> {
    let t = globals.time;
    let p = in.place.x;
    // Distance over the water. It runs together toward the far shore.
    let away = p / (1.12 - p);
    let along = in.at.x * (0.011 + 0.017 * p);
    let slow = noise(vec2(along - t * (0.24 + 0.3 * air.z), away * 1.7 + t * 0.21));
    let quick = noise(vec2(along * 3.1 - t * 0.7, away * 5.2 - t * 0.46));
    let fine = noise(vec2(along * 7.0 + t * 0.9, away * 11.0 + t * 0.8));
    let n = slow * 0.5 + quick * 0.33 + fine * 0.17;
    let facing = mix(0.36, 0.92, smoothstep(0.0, 0.85, p));
    var c = mix(body(4.0, in), in.sky * 0.62, facing * (0.55 + 0.75 * (n - 0.35)));
    // Troughs show the dark water, crests a hard glint of sky.
    c *= 0.74 + 0.6 * smoothstep(0.25, 0.7, n);
    c += in.sky * 0.75 * smoothstep(0.6, 0.72, n) * (0.35 + 0.65 * p);
    if air.x > 0.02 {
        let near = rings(vec2(in.at.x * 0.075, away * 2.6), t) + rings(vec2(in.at.x * 0.12 + 7.0, away * 4.1 + 3.0), t * 1.2);
        c += in.sky * near * 0.8 * min(air.x * 1.6, 1.0) * (1.0 - 0.6 * p);
    }
    // Foam drifts in rags, and thins out into lace.
    let rag = noise(vec2(in.at.x * 0.045 - t * 0.1, away * 3.4)) * 0.6 + noise(vec2(in.at.x * 0.13, away * 8.0 + t * 0.2)) * 0.4;
    let froth = smoothstep(1.0 - in.water.y * 0.85, 1.2 - in.water.y * 0.7, rag + 0.12) * min(in.water.y * 2.0, 1.0) * (1.0 - 0.75 * p);
    c = mix(c, in.sky * 0.8 + 0.075, froth * 0.85);
    // Haze over the far water.
    c = mix(c, in.sky * 0.5, smoothstep(0.7, 1.0, p) * 0.5);
    let wet = facing * (0.62 + 0.3 * n) * (1.0 - froth) * in.water.w;
    return vec4(c, 1.0 - wet * 0.9);
}

// The cut through the water, below the line.
fn volume(in: Varying) -> vec3<f32> {
    let t = globals.time;
    let d = in.place.y;
    var c = body(d, in);
    // Slow clouds of silt drift through it.
    let cloud = noise(vec2(in.at.x * 0.012 - t * 0.09, in.at.y * 0.03 + t * 0.02)) * 0.6 + noise(vec2(in.at.x * 0.035 - t * 0.12, in.at.y * 0.07)) * 0.4;
    c *= 0.72 + 0.56 * cloud;
    return c;
}

fn froth(in: Varying) -> f32 {
    let t = globals.time;
    let thick = 1.8 + 5.0 * in.water.y;
    let rag = noise(vec2(in.at.x * 0.17 - t * 0.5, in.place.y * 0.35 + t * 0.4)) * 0.65 + noise(vec2(in.at.x * 0.45, in.place.y * 0.6 - t * 0.6)) * 0.35;
    return smoothstep(0.0, 0.35, in.water.y * 1.5 - in.place.y / thick * (0.55 + 0.9 * rag) + 0.1) * smoothstep(0.01, 0.12, in.water.y);
}

// Who is in the water shows through it, less the deeper he is.
fn veil(in: Varying) -> vec4<f32> {
    let t = globals.time;
    let d = in.place.y;
    let shallow = clamp(in.water.z / 20.0, 0.0, 1.0) * in.water.w;
    let thick = 0.25 + 0.55 * in.water.x;
    var a = clamp(thick, 0.0, 0.9) * shallow;
    var c = body(d, in);
    let f = froth(in) * in.water.w;
    c = mix(c, in.sky * 1.0 + 0.07, f);
    a = max(a, f * 0.9);
    // The line itself catches the sky.
    let line = smoothstep(1.7, 0.3, d) * shallow;
    let glint = 0.55 + 0.45 * noise(vec2(in.at.x * 0.05 + t * 0.6, t * 0.35));
    c = mix(c, in.sky * 1.15 * glint + 0.012, line * 0.85);
    a = max(a, line * 0.62);
    return vec4(c, a);
}

@fragment
fn fragment(in: Varying) -> @location(0) vec4<f32> {
@if(BACK)
    if in.place.y <= 0.0 {
        return plane(in);
    }
@if(BACK)
    return vec4(volume(in), 1.0 - 0.6 * exp(-in.place.y / 40.0) * in.water.w);
@if(MASK)
    // Only the alpha gets written. The screen pass mirrors and bends the picture by it.
    return vec4(0.0, 0.0, 0.0, 1.0 - 0.72 * (0.25 + 0.75 * exp(-in.place.y / 34.0)) * in.water.w);
@if(!BACK && !MASK)
    return veil(in);
}
