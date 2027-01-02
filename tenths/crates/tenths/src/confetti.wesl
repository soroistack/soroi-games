import bevy_pbr::render::{
    mesh_view_bindings::view,
    view_transformations::position_world_to_clip,
};

// The middle of the gate, and the seconds since the shot in w.
@group(constants::MATERIAL_BIND_GROUP) @binding(0) var<uniform> place: vec4<f32>;
// To the right of the gate, and how far its edge is.
@group(constants::MATERIAL_BIND_GROUP) @binding(1) var<uniform> right: vec4<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(2) var<uniform> up: vec4<f32>;
// Confetti, how many fireworks, flames, seed.
@group(constants::MATERIAL_BIND_GROUP) @binding(3) var<uniform> what: vec4<f32>;
// The colour of the medal, and how bright lamps look.
@group(constants::MATERIAL_BIND_GROUP) @binding(4) var<uniform> tint: vec4<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(5) var<uniform> sun: vec4<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(6) var<uniform> sun_dir: vec4<f32>;

@group(constants::MATERIAL_BIND_GROUP) @binding(7) var sky: texture_2d<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(8) var taps: sampler;

//#air

struct Corner {
    @location(0) seed: vec3<f32>,
    // Confetti, spark or flame, and which cannon, firework or side it belongs to.
    @location(1) kind: vec3<f32>,
    @location(2) uv: vec2<f32>,
};

struct Bit {
    @builtin(position) position: vec4<f32>,
    @location(0) uv: vec2<f32>,
    @location(1) color: vec3<f32>,
    @location(2) normal: vec3<f32>,
    @location(3) kind: f32,
};

const DRAG: f32 = 1.9;
const SPARK_DRAG: f32 = 1.7;

fn luck(p: f32) -> f32 { return fract(sin(p * 91.3458) * 47453.5453); }

// How far something gets in this time when the air slows it down, for a speed of 1.
fn reach(t: f32, drag: f32) -> f32 { return (1.0 - exp(-drag * t)) / drag; }

fn spark(centre: vec3<f32>, speed: vec3<f32>, age: f32) -> vec3<f32> {
    let far = reach(age, SPARK_DRAG);
    return centre + speed * far - vec3<f32>(0.0, 6.5, 0.0) * (age - far) / SPARK_DRAG;
}

@vertex
fn vertex(in: Corner) -> Bit {
    var out: Bit;
    // Out of the picture, unless there is something to show.
    out.position = vec4<f32>(0.0, 0.0, -2.0, 1.0);
    out.uv = in.uv;
    out.color = vec3<f32>(0.0);
    out.normal = vec3<f32>(0.0, 1.0, 0.0);
    out.kind = in.kind.x;
    let t = place.w;
    let ahead = cross(up.xyz, right.xyz);
    let l = luck(in.seed.x * 7.0 + in.seed.y * 31.0 + in.seed.z * 17.0 + what.w);
    let m = luck(l * 13.0 + 3.0);
    let group = in.kind.y;
    let corner = in.uv - 0.5;

    if in.kind.x < 0.5 {
        // Three pairs of cannons, one after the other down the road.
        let pair = floor(group * 0.5);
        let side = (group - pair * 2.0) * 2.0 - 1.0;
        let age = t - pair * 0.14 - l * 0.10;
        if what.x < 0.5 || age <= 0.0 { return out; }
        let start = place.xyz + right.xyz * side * (right.w + 2.0) + up.xyz + ahead * pair * 14.0;
        let speed = right.xyz * -side * (3.0 + 24.0 * in.seed.x) + up.xyz * (14.0 + 18.0 * in.seed.y) + ahead * (in.seed.z - 0.35) * 26.0;
        let far = reach(age, DRAG);
        var p = start + speed * far - vec3<f32>(0.0, 1.5 + 1.2 * m, 0.0) * (age - far);
        p += vec3<f32>(sin(age * 2.1 + l * 40.0), 0.0, cos(age * 1.7 + m * 60.0)) * 0.35 * min(age, 1.0);
        let high = dot(p - place.xyz, up.xyz);
        let size = smoothstep(0.0, 0.06, age) * (1.0 - smoothstep(7.5, 9.5, age)) * smoothstep(0.02, 0.30, high) * smoothstep(0.6, 1.4, distance(p, view.world_position));
        if size <= 0.0 { return out; }
        let yaw = l * 6.28 + age * (m * 5.0 - 2.5);
        let roll = m * 6.28 + age * (5.0 + 6.0 * l);
        let across = vec3<f32>(cos(yaw), 0.0, sin(yaw));
        let along = vec3<f32>(-sin(yaw) * cos(roll), sin(roll), cos(yaw) * cos(roll));
        out.position = position_world_to_clip(p + (across * corner.x * 0.14 + along * corner.y * 0.22) * size);
        out.normal = cross(across, along);
        let pick = luck(m * 29.0 + 1.0);
        out.color = tint.rgb;
        if pick > 0.45 { out.color = mix(tint.rgb, vec3<f32>(0.9), 0.55); }
        if pick > 0.70 { out.color = vec3<f32>(0.85, 0.85, 0.82); }
        if pick > 0.86 { out.color = vec3<f32>(0.85, 0.09, 0.05); }
        return out;
    }

    if in.kind.x < 1.5 {
        if group >= what.y { return out; }
        let a = luck(group * 3.7 + what.w);
        let b = luck(group * 5.3 + what.w + 0.5);
        // They take turns on both sides, behind the gate: the camera looks back at it from ahead.
        let side = select(-1.0, 1.0, fract(group * 0.5) > 0.25);
        let ground = place.xyz + right.xyz * side * (6.0 + 16.0 * a) - ahead * (4.0 + 22.0 * b);
        let centre = ground + vec3<f32>(0.0, 17.0 + 10.0 * luck(a * 9.0 + 2.0), 0.0);
        let age = t - 0.65 - group * 0.55 - 0.15 * a;
        var head = centre;
        var tail = centre;
        var bright = 0.0;
        if age < 0.0 {
            // A few of its sparks are the rocket on its way up.
            let k = 1.0 + age / 0.55 - in.seed.x * 0.22;
            if in.seed.z > 0.12 || k <= 0.0 { return out; }
            let before = max(k - 0.06, 0.0);
            head = mix(ground, centre, 1.0 - (1.0 - k) * (1.0 - k));
            tail = mix(ground, centre, 1.0 - (1.0 - before) * (1.0 - before));
            bright = 0.7 * (1.0 - in.seed.x);
        } else {
            let life = 1.5 + 0.7 * m;
            if age >= life { return out; }
            let z = in.seed.x * 2.0 - 1.0;
            let turn = in.seed.y * 6.2831853;
            let level = sqrt(max(1.0 - z * z, 0.0));
            let speed = vec3<f32>(cos(turn) * level, z, sin(turn) * level) * (0.72 + 0.28 * in.seed.z) * 21.0;
            head = spark(centre, speed, age);
            tail = spark(centre, speed, max(age - 0.07 - 0.16 * age, 0.0));
            let glitter = mix(1.0, 0.55 + 0.45 * sin(age * 46.0 + l * 50.0), smoothstep(0.4, 1.0, age));
            bright = exp(-age * 1.2) * (1.0 - smoothstep(0.7, 1.0, age / life)) * glitter * 1.6;
        }
        let to = head - view.world_position;
        let far = length(to);
        let along = normalize(head - tail + vec3<f32>(0.0, 1e-4, 0.0));
        let across = normalize(cross(along, to / max(far, 0.01)) + vec3<f32>(1e-5));
        let wide = max(0.16, far * 0.0030);
        out.position = position_world_to_clip(mix(tail, head, in.uv.y) + along * corner.y * wide + across * corner.x * wide);
        let color = select(tint.rgb, mix(tint.rgb, vec3<f32>(1.0, 0.86, 0.66), 0.65), fract(group * 0.5) > 0.25);
        out.color = color * bright * (2.0 + 0.75 * tint.w);
        return out;
    }

    let life = 0.20 + 0.14 * in.seed.y;
    let k = (t - in.seed.x * 0.38) / life;
    if what.z < 0.5 || k <= 0.0 || k >= 1.0 { return out; }
    let side = group * 2.0 - 1.0;
    let sway = vec2<f32>(sin(l * 40.0 + t * 19.0), cos(m * 40.0 + t * 23.0)) * 0.24 * k;
    let p = place.xyz + right.xyz * (side * (right.w + 2.7) + sway.x) + ahead * sway.y + up.xyz * (0.25 + k * (1.25 - 0.25 * k) * (2.6 + 2.4 * in.seed.z));
    let size = mix(0.45, 1.25, k) * (0.8 + 0.4 * m) * (1.0 - 0.45 * k * k);
    out.position = position_world_to_clip(p + view.world_from_view[0].xyz * corner.x * size + view.world_from_view[1].xyz * corner.y * size * 1.4);
    out.color = mix(vec3<f32>(1.0, 0.62, 0.24), vec3<f32>(1.0, 0.17, 0.03), smoothstep(0.1, 0.8, k)) * smoothstep(0.0, 0.12, k) * (1.0 - k) * (0.9 + 0.16 * tint.w);
    return out;
}

@fragment
fn fragment(in: Bit) -> @location(0) vec4<f32> {
    if in.kind < 0.5 {
        let n = normalize(in.normal);
        let light = air(sky, taps, vec3<f32>(0.0, 1.0, 0.0)) * 0.9 + sun.rgb * (0.10 + 0.32 * abs(dot(n, sun_dir.xyz))) + vec3<f32>(0.05) * tint.w;
        return vec4<f32>(in.color * light, 1.0);
    }
    // A thin one is looked up beside its edge, and must not take light away there.
    let q = clamp(in.uv * 2.0 - 1.0, vec2<f32>(-1.0), vec2<f32>(1.0));
    if in.kind < 1.5 {
        let across = 1.0 - q.x * q.x;
        let ends = 1.0 - pow(abs(q.y), 6.0);
        return vec4<f32>(in.color * across * across * ends * (0.15 + 0.85 * in.uv.y * in.uv.y), 0.0);
    }
    let d = clamp(1.0 - length(q), 0.0, 1.0);
    return vec4<f32>(in.color * d * d * (3.0 - 2.0 * d), 0.0);
}
