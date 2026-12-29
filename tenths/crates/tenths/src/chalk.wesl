import bevy_pbr::render::{
    forward_io::VertexOutput,
    mesh_view_bindings::{globals, view},
};

// What it asks for or which line it is, how it stands, seconds since that, strength.
@group(constants::MATERIAL_BIND_GROUP) @binding(0) var<uniform> how: vec4<f32>;
// Half width and half length in metres, how far a line is drawn, and its whole length.
@group(constants::MATERIAL_BIND_GROUP) @binding(1) var<uniform> size: vec4<f32>;

const TAU: f32 = 6.2831853;

fn dice(n: f32) -> f32 {
    return fract(sin(n * 127.1 + 3.7) * 43758.5453);
}

// Bands that turn into an even tone when they get too thin to see.
fn bands(v: f32, share: f32, blur: f32) -> f32 {
    let b = clamp(blur, 0.01, 0.5);
    let d = abs(fract(v) - 0.5);
    return mix(1.0 - smoothstep(share * 0.5 - b, share * 0.5 + b, d), share, smoothstep(0.3, 0.8, blur));
}

fn stroke(p: vec2<f32>, a: vec2<f32>, b: vec2<f32>, wide: f32, blur: f32) -> f32 {
    let along = clamp(dot(p - a, b - a) / dot(b - a, b - a), 0.0, 1.0);
    return 1.0 - smoothstep(wide - blur, wide + blur, length(p - a - (b - a) * along));
}

fn paint(need: f32) -> vec3<f32> {
    if need < 0.5 {
        return vec3<f32>(0.05, 0.72, 1.0);
    } else if need < 1.5 {
        return vec3<f32>(1.0, 0.15, 0.03);
    } else if need < 2.5 {
        return vec3<f32>(1.0, 0.50, 0.03);
    }
    return vec3<f32>(0.62, 0.36, 1.0);
}

// Each task has its own shape: arrows, warning stripes, a swirl, target rings.
fn figure(need: f32, p: vec2<f32>, px: f32) -> f32 {
    let t = globals.time;
    let q = p / size.xy;
    let r = length(q);
    let less = min(size.x, size.y);
    if need < 0.5 {
        return bands((p.y + abs(p.x) * 0.8) / 2.6 - t * 1.5, 0.42, px / 2.0);
    } else if need < 1.5 {
        return bands((p.y + p.x) / 1.9, 0.5, px / 1.5);
    } else if need < 2.5 {
        let turn = atan2(q.y, q.x) / TAU;
        return bands(turn * 3.0 + r * 1.3 - t * 0.7, 0.45, px * 1.6 / less) * smoothstep(0.10, 0.25, r) * (1.0 - smoothstep(0.9, 1.0, r));
    }
    let eye = 1.0 - smoothstep(0.13, 0.17, r);
    return max(bands(r * 3.0 + t * 0.6, 0.38, px * 3.0 / less) * (1.0 - smoothstep(0.95, 1.02, r)), eye);
}

fn floor_light(uv: vec2<f32>, px: f32) -> vec4<f32> {
    let p = clamp(uv, -size.xy, size.xy);
    let inside = min(size.x - abs(p.x), size.y - abs(p.y));
    let wide = max(0.20, px * 1.3);
    let frame = 1.0 - smoothstep(wide - px, wide + px, inside);
    let s = min(size.x, size.y) * 0.62;
    let q = p / s;
    let soft = clamp(px / s, 0.02, 0.4);
    if how.y > 2.5 {
        let cross = max(stroke(q, vec2<f32>(-0.6, -0.6), vec2<f32>(0.6, 0.6), 0.10, soft), stroke(q, vec2<f32>(-0.6, 0.6), vec2<f32>(0.6, -0.6), 0.10, soft));
        let dashes = bands((p.x + p.y) / 1.6, 0.55, px / 1.6);
        return vec4<f32>(0.42, 0.20, 0.18, clamp(frame * dashes * 0.50 + cross * 0.42, 0.0, 0.6));
    } else if how.y > 1.5 {
        let flash = exp(-how.z * 3.0);
        let tick = max(stroke(q, vec2<f32>(-0.6, 0.0), vec2<f32>(-0.15, -0.5), 0.12, soft), stroke(q, vec2<f32>(-0.15, -0.5), vec2<f32>(0.7, 0.6), 0.12, soft));
        let color = mix(vec3<f32>(0.08, 0.75, 0.28), vec3<f32>(0.75, 1.0, 0.82), flash);
        return vec4<f32>(color * (0.8 + flash * 0.5), clamp(0.05 + frame * 0.40 + tick * 0.60 + flash * 0.30, 0.0, 0.95));
    }
    let beat = 0.5 + 0.5 * sin(globals.time * 5.5);
    let awake = how.y;
    let fig = figure(how.x, p, px);
    let light = 0.75 + awake * (0.35 + 0.55 * beat);
    let alpha = (0.10 + frame * 0.85 + fig * 0.60) * (0.62 + awake * (0.28 + 0.10 * beat));
    let color = mix(paint(how.x), vec3<f32>(1.0), frame * 0.25 * awake);
    return vec4<f32>(color * light, clamp(alpha, 0.0, 0.95));
}

fn curtain(uv: vec2<f32>) -> vec4<f32> {
    let h = clamp(uv.x, 0.0, 1.0);
    let rays = 0.72 + 0.28 * sin(uv.y * 2.7 - globals.time * 3.0);
    let veil = pow(1.0 - h, 2.2) * rays;
    if how.y > 2.5 {
        return vec4<f32>(0.42, 0.20, 0.18, veil * 0.08);
    } else if how.y > 1.5 {
        let flash = exp(-how.z * 2.2);
        return vec4<f32>(mix(vec3<f32>(0.08, 0.75, 0.28), vec3<f32>(0.8, 1.0, 0.85), flash) * (0.8 + flash * 0.4), veil * (0.10 + flash * 0.25));
    }
    let beat = 0.5 + 0.5 * sin(globals.time * 5.5);
    return vec4<f32>(paint(how.x) * (0.9 + how.y * 0.4), veil * (0.22 + how.y * (0.16 + 0.14 * beat)));
}

// Two waves of light that run out over the road.
fn burst(uv: vec2<f32>, px: f32) -> vec4<f32> {
    let age = how.z;
    let r = length(uv);
    let front = 1.0 + 12.0 * (1.0 - exp(-age * 2.6));
    let wide = 0.30 + age * 0.7 + px;
    let first = (r - front) / wide;
    let second = (r - front * 0.62) / wide;
    let light = exp(-first * first) + exp(-second * second) * 0.45;
    let gone = 1.0 - smoothstep(0.6, 1.3, age);
    return vec4<f32>(vec3<f32>(0.55, 1.0, 0.70) * 1.5, clamp(light * gone * 0.85, 0.0, 0.9));
}

// Shards that fly up around the middle and fall again. The mesh is three pipes, six metres high.
fn shards(uv: vec2<f32>, pipe: f32) -> vec4<f32> {
    let age = how.z;
    let count = 13.0;
    let cell = floor(uv.x * count);
    let luck = dice(cell + pipe * 31.0);
    let more = dice(cell + pipe * 57.0 + 9.0);
    let high = (5.5 + luck * 4.5) * age - 5.2 * age * age;
    let across = (fract(uv.x * count) - 0.5) * TAU * (0.6 + pipe * 0.6) / count;
    let big = (0.6 + more * 0.6) * (1.0 - smoothstep(0.8, 1.35, age));
    let d = abs(across) / (0.10 * big + 0.001) + abs(uv.y * 6.0 - high) / (0.34 * big + 0.001);
    let shard = 1.0 - smoothstep(0.75, 1.0, d);
    let twinkle = 0.75 + 0.25 * sin(age * 40.0 + luck * TAU);
    let color = mix(vec3<f32>(0.25, 1.0, 0.50), vec3<f32>(1.0, 0.95, 0.65), step(0.6, more));
    return vec4<f32>(color * (1.0 + shard * 0.9), clamp(shard * twinkle * step(0.001, big), 0.0, 0.95));
}

fn line(uv: vec2<f32>, gas: f32, brake: f32, px: vec2<f32>) -> vec4<f32> {
    let x = min(abs(uv.x), 1.0);
    let m = uv.y;
    let own = how.x > 0.5 && how.x < 1.5;
    let bx = clamp(px.x, 0.02, 0.4);
    let core_at = select(0.64, 0.40, own);
    let core = 1.0 - smoothstep(core_at - bx, core_at + bx, x);
    let rim = 1.0 - smoothstep(core_at + 0.18, core_at + 0.36, x);
    let shown = 1.0 - smoothstep(size.z - 0.8, size.z, m);
    let ends = smoothstep(0.0, 1.5, m) * (1.0 - smoothstep(size.w - 1.5, size.w, m));
    let dark = vec3<f32>(0.010, 0.012, 0.022);
    if own {
        let dash = bands(m / 2.2, 0.62, px.y / 2.2);
        let color = mix(dark, vec3<f32>(0.80, 0.72, 1.0) * 1.05, core);
        return vec4<f32>(color, rim * dash * shown * ends * mix(0.55, 0.95, core) * how.w);
    }
    let coast = vec3<f32>(1.0, 0.86, 0.38);
    let color = mix(mix(coast, vec3<f32>(0.05, 0.82, 0.22), clamp(gas, 0.0, 1.0)), vec3<f32>(1.0, 0.10, 0.05), clamp(brake, 0.0, 1.0));
    // Arrow heads run forward. Where the teacher brakes, bars lie across the line instead.
    let heads = bands((m + x * 0.75) / 5.0 - globals.time * 1.3, 0.16, px.y / 5.0);
    let bars = bands(m / 1.3, 0.40, px.y / 1.3);
    let marks = mix(heads, bars * 0.7, clamp(brake, 0.0, 1.0));
    let tip = exp(-max(size.z - m, 0.0) * 0.5) * step(size.z, size.w);
    let light = mix(color, vec3<f32>(1.0), clamp(marks * 0.75 + tip * 0.8, 0.0, 0.9)) * (0.95 + marks * 0.35 + tip * 0.9);
    return vec4<f32>(mix(dark, light, core), rim * shown * ends * mix(0.55, 0.94, core) * how.w);
}

// The red of the vertex colour says which part it is.
@fragment
fn fragment(in: VertexOutput) -> @location(0) vec4<f32> {
@if(VERTEX_COLORS)
    let part = in.color;
@if(!VERTEX_COLORS)
    let part = vec4<f32>(0.0);
    let px = clamp(fwidth(in.uv), vec2<f32>(0.0005), vec2<f32>(4.0));
    let most = max(px.x, px.y);
    // Light that stands up in front of the eye would cover the whole picture.
    let clear = vec4<f32>(1.0, 1.0, 1.0, smoothstep(5.0, 14.0, distance(in.world_position.xyz, view.world_position)));
    if part.r < 0.5 {
        return floor_light(in.uv, most);
    } else if part.r < 1.5 {
        return curtain(in.uv) * clear;
    } else if part.r < 2.5 {
        return burst(in.uv, most);
    } else if part.r < 3.5 {
        return shards(in.uv, part.g) * clear;
    }
    return line(in.uv, part.g, part.b, px);
}
