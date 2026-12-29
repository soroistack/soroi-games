import bevy_pbr::render::{
    forward_io::VertexOutput,
    mesh_view_bindings::{globals, view},
};

@group(constants::MATERIAL_BIND_GROUP) @binding(0) var sky: texture_2d<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(1) var taps: sampler;
@group(constants::MATERIAL_BIND_GROUP) @binding(2) var clouds: texture_2d<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(3) var<uniform> sun: vec4<f32>;
// Towards the sun, and in w how strong the northern lights are. Below a half there is a sun and only stars.
@group(constants::MATERIAL_BIND_GROUP) @binding(4) var<uniform> sun_dir: vec4<f32>;

// How much of the sky is under a lid of clouds, the luck of a flash, how much of the sun gets through.
@group(constants::MATERIAL_BIND_GROUP) @binding(5) var<uniform> over: vec4<f32>;
// Where a flash is, and how bright.
@group(constants::MATERIAL_BIND_GROUP) @binding(6) var<uniform> flash: vec4<f32>;

//#air

// The clouds drift: two pictures of them, each a little further on, take turns.
fn drifting(dir: vec3<f32>) -> vec4<f32> {
    let wind = vec3<f32>(0.80, 0.0, 0.60) * 0.011;
    let t = globals.time / 46.0;
    let high = max(dir.y, 0.0);
    let a = normalize(dir - wind * (fract(t) - 0.5) * 7.0 * high);
    let b = normalize(dir - wind * (fract(t + 0.5) - 0.5) * 7.0 * high);
    return mix(cloud(clouds, taps, b, 0.0), cloud(clouds, taps, a, 0.0), smoothstep(0.0, 1.0, 1.0 - abs(fract(t) - 0.5) * 2.0));
}

// At most four layers.
fn heap(p: vec2<f32>, layers: i32) -> f32 {
    var sum = 0.0;
    var total = 0.0;
    var q = p;
    var size = 0.5;
    for (var i = 0; i < min(layers, 4); i++) {
        sum += blend(q) * size;
        total += size;
        q = vec2<f32>(q.x * 1.62 + q.y * 1.18, q.y * 1.62 - q.x * 1.18) + 5.3;
        size *= 0.52;
    }
    return sum / total;
}

// The bellies of a low lid of clouds: dark folds, thinner places where light comes through.
fn bellies(dir: vec3<f32>, light: vec3<f32>) -> vec3<f32> {
    let p = dir.xz / (max(dir.y, 0.0) + 0.11);
    let t = globals.time;
    let bend = vec2<f32>(blend(p * 0.55 + t * 0.004), blend(p.yx * 0.55 + 9.0 - t * 0.003));
    let a = heap(p * 0.62 + bend * 1.7 + vec2<f32>(t * 0.013, t * 0.007), 3);
    let b = heap(p * 2.1 + bend * 2.3 + vec2<f32>(t * 0.030, t * 0.012), 3);
    let fold = smoothstep(0.26, 0.70, a * 0.72 + b * 0.28);
    let near = smoothstep(0.015, 0.22, dir.y);
    let dark = mix(1.40, 0.38, fold) + (b - 0.45) * 0.62;
    var out = light * mix(1.0, dark, near);
    if flash.w > 0.0 {
        let to = max(dot(normalize(vec3<f32>(dir.x, dir.y * 0.6, dir.z)), flash.xyz), 0.0);
        out += vec3<f32>(0.62, 0.70, 1.0) * flash.w * (pow(to, 5.0) * 2.4 + 0.22) * (0.35 + 0.9 * (1.0 - fold));
    }
    return out;
}

// One bolt from the clouds to the ground, with a few arms.
fn bolt(dir: vec3<f32>) -> f32 {
    let side = vec3<f32>(-flash.z, 0.0, flash.x);
    if dot(dir, flash.xyz) < 0.5 || dir.y < -0.02 { return 0.0; }
    let x = dot(dir, side) / dot(dir, flash.xyz);
    let y = dir.y;
    var way = 0.0;
    var size = 0.075;
    var q = y * 7.0 + over.y;
    for (var i = 0; i < 5; i++) {
        way += (blend(vec2<f32>(q, over.y * 1.7)) - 0.5) * size;
        q *= 2.3;
        size *= 0.52;
    }
    let far = abs(x - way);
    let arm = abs(x - way - (0.24 - y) * 0.7 * (blend(vec2<f32>(y * 19.0, over.y + 4.0)) - 0.2)) + step(0.24, y) + step(y, 0.09);
    let top = smoothstep(0.42, 0.30, y);
    return (exp(-far * 620.0) * 16.0 + exp(-far * 48.0) * 0.8 + exp(-arm * 1100.0) * 6.0) * top;
}

fn blend(p: vec2<f32>) -> f32 {
    let i = floor(p);
    let f = fract(p);
    let u = f * f * (3.0 - 2.0 * f);
    let h = fract(sin(vec4<f32>(dot(i, vec2<f32>(127.1, 311.7)), dot(i + vec2<f32>(1.0, 0.0), vec2<f32>(127.1, 311.7)),
        dot(i + vec2<f32>(0.0, 1.0), vec2<f32>(127.1, 311.7)), dot(i + vec2<f32>(1.0, 1.0), vec2<f32>(127.1, 311.7)))) * 43758.5453);
    return mix(mix(h.x, h.y, u.x), mix(h.z, h.w, u.x), u.y);
}

const SHEETS: i32 = 13;

// Curtains of light: sheets that hang from high up, folded, with rays that run along them.
fn curtains(dir: vec3<f32>, dither: f32) -> vec3<f32> {
    if dir.y < 0.03 {
        return vec3<f32>(0.0);
    }
    let t = globals.time;
    var sum = vec3<f32>(0.0);
    for (var i = 0; i < SHEETS; i++) {
        let up = (f32(i) + dither) / f32(SHEETS);
        let high = 1.0 + up * 1.20;
        let p = dir.xz / (dir.y + 0.12) * high;
        let bend = vec2<f32>(blend(p * 0.55 + vec2<f32>(t * 0.030, 3.0)), blend(p * 0.55 + vec2<f32>(7.0, -t * 0.022))) * 2.4;
        let fold = blend(vec2<f32>((p.x + bend.x) * 0.55, (p.y + bend.y) * 2.1 + 5.0));
        let sheet = pow(max(1.0 - abs(fold - 0.5) * 8.5, 0.0), 2.5);
        // Most of the sky is dark between the curtains.
        if sheet < 0.01 { continue; }
        let rays = 0.35 + 0.65 * blend(vec2<f32>((p.x + bend.x) * 9.0 + t * 0.35, (p.y + bend.y) * 2.0));
        let tone = mix(vec3<f32>(0.10, 1.0, 0.52), vec3<f32>(0.42, 0.16, 0.85), smoothstep(0.25, 1.0, up));
        sum += tone * sheet * rays * exp(-up * 1.9);
    }
    let north = 0.45 + 0.55 * smoothstep(-0.7, 0.8, -dir.z);
    return sum * (2.2 / f32(SHEETS)) * smoothstep(0.03, 0.20, dir.y) * north;
}

fn stars(dir: vec3<f32>) -> f32 {
    let p = dir * 210.0;
    let cell = floor(p);
    let luck = fract(sin(dot(cell, vec3<f32>(12.99, 78.23, 37.72))) * 43758.5453);
    let at = fract(p) - 0.5;
    let twinkle = 0.7 + 0.3 * sin(globals.time * (2.0 + luck * 5.0) + luck * 90.0);
    return step(0.9955, luck) * smoothstep(0.34, 0.0, length(at)) * twinkle * smoothstep(0.02, 0.25, dir.y);
}

@fragment
fn fragment(in: VertexOutput) -> @location(0) vec4<f32> {
    let dir = normalize(in.world_position.xyz - view.world_position);
    var colour = air(sky, taps, dir);
    var c = vec4<f32>(0.0, 0.0, 0.0, 1.0);
    if over.x < 0.99 { c = mix(drifting(dir), c, smoothstep(0.55, 1.0, over.x)); }
    let near = max(dot(dir, sun_dir.xyz), 0.0);
    let lid = smoothstep(0.30, 0.95, over.x);
    if sun_dir.w < 0.5 {
        if sun_dir.w > 0.0 {
            colour += vec3<f32>(0.95, 0.93, 1.1) * stars(dir) * over.z * sun_dir.w * smoothstep(0.22, 0.65, dir.y) * smoothstep(0.75, 0.1, near);
        }
        colour += sun.rgb * over.z * smoothstep(0.25, 0.80, c.w) * (smoothstep(0.99993, 0.99997, near) * 60.0 + pow(near, 2200.0) * 2.5);
    } else {
        // The moon, with its dark seas.
        let seas = 0.62 + 0.38 * smoothstep(0.30, 0.62, blend(dir.xy * 95.0 + dir.z * 40.0));
        colour += over.z * vec3<f32>(0.95, 0.97, 1.0) * (smoothstep(0.99985, 0.99988, near) * 1.9 * seas + pow(near, 900.0) * 0.16 + pow(near, 40.0) * 0.035);
        colour += over.z * (stars(dir) * vec3<f32>(0.9, 0.95, 1.1) * 0.9 + curtains(dir, fract(52.9829189 * fract(dot(in.position.xy, vec2<f32>(0.06711056, 0.00583715)))))) * sun_dir.w;
    }
    colour = colour * c.w + c.rgb * mix(1.0, 0.55, lid);
    if lid > 0.0 {
        // The lid closes from its thickest places.
        let p = dir.xz / (max(dir.y, 0.0) + 0.11);
        let part = smoothstep(0.0, 0.35, lid * 1.35 - heap(p * 0.8 + globals.time * 0.01, 2));
        if part > 0.0 { colour = mix(colour, bellies(dir, air(sky, taps, dir)), part); }
    }
    if flash.w > 0.0 {
        colour += vec3<f32>(0.80, 0.86, 1.0) * bolt(dir) * flash.w;
    }
    // Too fine to see, but it hides the steps in a smooth sky.
    let grain = fract(sin(dot(in.position.xy, vec2<f32>(12.9898, 78.233))) * 43758.5453) - 0.5;
    return vec4<f32>(colour * (1.0 + grain * 0.012), 1.0);
}
