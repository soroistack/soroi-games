import bevy_pbr::render::{
    forward_io::VertexOutput,
    mesh_view_bindings::{globals, view},
};

@group(constants::MATERIAL_BIND_GROUP) @binding(0) var<uniform> deep: vec4<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(1) var<uniform> shallow: vec4<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(2) var<uniform> horizon: vec4<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(3) var<uniform> zenith: vec4<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(4) var<uniform> sun: vec4<f32>;
// Towards the sun.
@group(constants::MATERIAL_BIND_GROUP) @binding(5) var<uniform> sun_dir: vec4<f32>;

fn hash(p: vec2<f32>) -> f32 {
    let q = fract(vec3<f32>(p.x, p.y, p.x) * 0.1031);
    let r = q + dot(q, q.yzx + 33.33);
    return fract((r.x + r.y) * r.z);
}

// Height of a smooth random surface (x) and its slope (yz).
fn swell(p: vec2<f32>) -> vec3<f32> {
    let i = floor(p);
    let f = p - i;
    let u = f * f * (3.0 - 2.0 * f);
    let du = 6.0 * f * (1.0 - f);
    let a = hash(i);
    let b = hash(i + vec2<f32>(1.0, 0.0));
    let c = hash(i + vec2<f32>(0.0, 1.0));
    let d = hash(i + vec2<f32>(1.0, 1.0));
    let k = a - b - c + d;
    return vec3<f32>(
        a + (b - a) * u.x + (c - a) * u.y + k * u.x * u.y,
        du * vec2<f32>(b - a + k * u.y, c - a + k * u.x),
    );
}

@fragment
fn fragment(in: VertexOutput) -> @location(0) vec4<f32> {
    let p = in.world_position.xz;
    let to_eye = view.world_position - in.world_position.xyz;
    let dist = length(to_eye);
    let v = to_eye / dist;
    let t = globals.time;

    let big = swell(p * 0.035 + vec2<f32>(t * 0.12, t * 0.05));
    let mid = swell(p * 0.16 + vec2<f32>(-t * 0.25, t * 0.32));
    let small = swell(p * 0.62 + vec2<f32>(t * 0.7, -t * 0.4));
    // Waves smaller than a pixel only make noise, so they fade out with the distance.
    let near = exp(-dist * 0.006);
    let slope = big.yz * 0.10 + mid.yz * 0.13 * exp(-dist * 0.0022) + small.yz * 0.10 * near;
    let n = normalize(vec3<f32>(-slope.x, 1.0, -slope.y));

    let height = big.x * 0.6 + mid.x * 0.4;
    var colour = mix(deep.rgb, shallow.rgb, smoothstep(0.25, 0.85, height) * 0.7);
    let r = reflect(-v, n);
    let sky = mix(horizon.rgb, zenith.rgb, pow(max(r.y, 0.0), 0.55));
    let fresnel = 0.03 + 0.97 * pow(1.0 - max(dot(n, v), 0.0), 5.0);
    colour = mix(colour, sky, clamp(fresnel, 0.0, 0.85));
    // Small caps on the highest ripples.
    colour += vec3<f32>(0.16) * smoothstep(0.84, 0.98, mid.x * 0.5 + small.x * 0.5) * near;
    let glint = pow(max(dot(r, sun_dir.xyz), 0.0), 220.0);
    colour += sun.rgb * glint * 1.8;

    let haze = 1.0 - exp(-pow(dist * 0.00125, 2.0));
    return vec4<f32>(mix(colour, horizon.rgb, haze), 1.0);
}
