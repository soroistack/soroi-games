import bevy_pbr::render::{
    forward_io::VertexOutput,
    mesh_view_bindings::{globals, lights, view},
};

@group(constants::MATERIAL_BIND_GROUP) @binding(0) var<uniform> glow: vec4<f32>;
// Cars on a pad or just off it: the place, and how much they press.
@group(constants::MATERIAL_BIND_GROUP) @binding(1) var<uniform> cars: array<vec4<f32>, 4>;

// The same as in boost.rs.
const STEP = 2.2;
const WIDE = 1.05;
const LEAN = 0.45;
const DEEP = 0.26;
const HALO = 2.2;

// How bright a lamp is, this many metres into the pad: one after the other, the way you drive.
fn turn_of(along: f32) -> f32 {
    let since = fract(globals.time * 1.5 - along / 12.0);
    return 0.34 + 1.25 * exp(-4.0 * since) * smoothstep(0.0, 0.05, since);
}

// Lamps near a car burn as bright as they can.
fn pressed(p: vec3<f32>) -> f32 {
    var most = 0.0;
    for (var i = 0; i < 4; i++) {
        let to = p - cars[i].xyz;
        most = max(most, cars[i].w * exp(-dot(to, to) / 30.0));
    }
    return most;
}

fn day(n: vec3<f32>) -> vec3<f32> {
    let sun = lights.directional_lights[0];
    return sun.color.rgb * view.exposure * (0.05 + 0.25 * max(dot(n, sun.direction_to_light), 0.0));
}

// Looks down into the steel through the holes in the road. d says where the eye looks: right, up, along. The result is
// light and heat. In each channel stands a strip of glass that leans towards whoever comes.
fn channels(at: vec2<f32>, d: vec3<f32>, soft: f32) -> vec2<f32> {
    let side = select(-1.0, 1.0, at.x > 0.0);
    let long = sqrt(1.0 + LEAN * LEAN);
    let s = at.y + LEAN * abs(at.x);
    let k = floor(s / STEP);
    let q = (s - k * STEP) / long;
    let dq = (d.z + LEAN * side * d.x) / long;
    var t = DEEP / -d.y;
    if q + dq * t < 0.0 || q + dq * t > WIDE { t = (select(0.0, WIDE, dq > 0.0) - q) / dq; }
    let on = turn_of(k * STEP) * step(q, WIDE);
    let foot = 0.38;
    let back = 0.60;
    let high = DEEP;
    let glass = (DEEP * back + (foot - q) * high) / (dq * high - d.y * back);
    let up = (DEEP + d.y * glass) / high;
    if glass > 0.0 && glass <= t && up > 0.0 && up < 1.0 {
        let across = abs(at.x + d.x * glass);
        let ribs = mix(0.45 + 0.55 * smoothstep(0.03, 0.08, abs(fract(across * 2.0) - 0.5) * 0.5), 0.88, smoothstep(0.05, 0.3, soft));
        // The top is what shows from far away.
        let bright = smoothstep(0.0, 0.25, up) * (0.55 + 0.75 * up);
        return vec2<f32>(0.10 + 1.10 * bright, 0.24 * bright * bright) * ribs * on;
    }
    let to = vec2<f32>(q + dq * t - foot, (DEEP + d.y * t) - 0.10);
    return vec2<f32>(0.16 / (1.0 + dot(to, to) / 0.012), 0.0) * on;
}

// The last four say how the place, and where it is on the pad, change from pixel to pixel.
fn sunken(in: VertexOutput, px: vec3<f32>, py: vec3<f32>, u: vec2<f32>, v: vec2<f32>) -> vec3<f32> {
    let p = in.world_position.xyz;
    let n = normalize(in.world_normal);
    // The picture counts down, so what turns around in it has the other sign.
    let round = sign(dot(cross(px, py), n));
    let across = cross(py, n) * round;
    let down = cross(n, px) * round;
    let right = normalize(across * u.x + down * v.x);
    let along = normalize(across * u.y + down * v.y);
    let look = normalize(p - view.world_position);
    let d = vec3<f32>(dot(look, right), min(dot(look, n), -0.01), dot(look, along));
    let wide = abs(u) + abs(v);
    let soft = clamp(max(wide.x, wide.y), 0.0, 1.0);
    let lit = channels(in.uv, d, soft);
    let more = 1.0 + 2.2 * pressed(p);
    return ((glow.rgb * lit.x + vec3<f32>(1.0, 0.70, 0.34) * lit.y) * more) * glow.a + day(n) * 0.05;
}

@fragment
fn fragment(in: VertexOutput) -> @location(0) vec4<f32> {
@if(VERTEX_COLORS)
    let mark = in.color;
@if(!VERTEX_COLORS)
    let mark = vec4<f32>(0.0);
    let px = dpdx(in.world_position.xyz);
    let py = dpdy(in.world_position.xyz);
    let u = dpdx(in.uv);
    let v = dpdy(in.uv);
    if mark.r < 0.5 { return vec4<f32>(sunken(in, px, py, u, v), 0.0); }
    var light = 0.0;
    var hot = 0.0;
    if mark.r < 1.5 {
        let on = turn_of(mark.g) * (1.0 + 1.5 * pressed(in.world_position.xyz));
        if mark.b > 0.5 {
            light = 1.6 * on;
            hot = 1.2 * on;
        } else {
            // What the eye makes of a lamp far away. Close by there is only the lamp.
            let away = distance(view.world_position, in.world_position.xyz);
            let d = clamp(1.0 - length(in.uv) * HALO / clamp(away * 0.018, 0.3, HALO), 0.0, 1.0);
            light = (d * d * 0.5 + pow(d, 5.0) * 3.5) * on * smoothstep(5.0, 24.0, away);
            hot = pow(d, 16.0) * 1.2 * on * smoothstep(5.0, 24.0, away);
        }
    } else if mark.r < 2.5 {
        let away = normalize(view.world_position - in.world_position.xyz);
        let facing = abs(dot(normalize(in.world_normal), away));
        let t = clamp(mark.g, 0.0, 1.0);
        let lick = sin(in.world_position.y * 41.0 + in.world_position.x * 37.0 + t * 17.0 - globals.time * 61.0);
        let knots = 0.80 + 0.34 * cos(t * 30.0) * (1.0 - t);
        light = smoothstep(0.02, 0.75, facing) * pow(1.0 - t, 1.3) * knots * (0.9 + 0.16 * lick) * 2.2;
        hot = smoothstep(0.10, 0.70, facing) * pow(1.0 - t, 5.0) * 3.5;
    } else {
        let d = clamp(1.0 - length(in.uv), 0.0, 1.0);
        light = d * d * 0.15;
    }
    return vec4<f32>((glow.rgb * light + vec3<f32>(1.0, 0.96, 0.9) * hot) * glow.a, 0.0);
}
