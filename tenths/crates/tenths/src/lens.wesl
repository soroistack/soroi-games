import bevy_core_pipeline::fullscreen_vertex_shader::FullscreenVertexOutput;

struct Lens {
    world_back: mat4x4<f32>,
    car_back: mat4x4<f32>,
    to_car: mat4x4<f32>,
    // x metres to what is sharp, y how much the rest blurs, z the near plane, w how far down the car reaches.
    focus: vec4<f32>,
    hot: vec4<f32>,
    time: vec4<f32>,
};

@group(0) @binding(0) var picture: texture_2d<f32>;
@group(0) @binding(1) var taps: sampler;
@if(MULTISAMPLED) @group(0) @binding(2) var depths: texture_depth_multisampled_2d;
@if(!MULTISAMPLED) @group(0) @binding(2) var depths: texture_depth_2d;
@group(0) @binding(3) var<uniform> lens: Lens;
@group(0) @binding(4) var still: sampler;

// Two passes: the first takes a few spots far apart, the second fills what lies between them. Together they are as smooth
// as one pass with many times more.
@if(FILL) const TAPS: i32 = 5;
@if(!FILL) const TAPS: i32 = 9;
@if(FILL) const SHARE: f32 = 0.13;
@if(!FILL) const SHARE: f32 = 1.0;

struct Spot {
    // How far it moved, and how wide it blurs, in shares of the picture's height.
    way: vec2<f32>,
    wide: f32,
    dist: f32,
    car: f32,
};

fn spot(uv: vec2<f32>, size: vec2<f32>) -> Spot {
    let depth = textureLoad(depths, vec2<i32>(clamp(uv, vec2<f32>(0.0), vec2<f32>(0.9999)) * size), 0);
    let clip = vec4<f32>(uv.x * 2.0 - 1.0, 1.0 - uv.y * 2.0, depth, 1.0);
    let own = lens.to_car * clip;
    var out: Spot;
    let back = lens.world_back * clip;
    var was = back.xy / max(back.w, 1e-4);
    // The box around the car. What is in it moves with it.
    let p = own.xyz / max(own.w, 1e-6);
    if depth > 0.0 && all(abs(p.xz) < vec2<f32>(1.15, 2.75)) && p.y < 1.3 {
        // The road under the wheels does not move with the car.
        let own_back = lens.car_back * clip;
        let low = lens.focus.w + p.x * lens.time.z + p.z * lens.time.w;
        out.car = smoothstep(low + 0.015, low + 0.055, p.y);
        was = mix(was, own_back.xy / max(own_back.w, 1e-4), out.car);
    }
    out.way = clamp((was - clip.xy) * vec2<f32>(0.5, -0.5), vec2<f32>(-0.09), vec2<f32>(0.09));
    out.dist = lens.focus.z / max(depth, 1e-6);
    // The whole length of the car is sharp.
    let off = max(abs(out.dist - lens.focus.x) - 1.6, 0.0);
    out.wide = min(lens.focus.y * off / max(out.dist, 0.1), 0.022);
    return out;
}

@fragment
fn fragment(in: FullscreenVertexOutput) -> @location(0) vec4<f32> {
    let size = vec2<f32>(textureDimensions(picture));
    var uv = in.uv;
@if(!FILL) {
    let off = (uv - lens.hot.xy) * vec2<f32>(size.x / size.y, 1.0) / lens.hot.z;
    let heat = exp(-dot(off, off) * 1.6);
    let depth = textureLoad(depths, vec2<i32>(uv * size), 0);
    if heat > 0.03 && spot(uv, size).car < 0.5 && lens.time.y > 0.5 && depth * lens.time.y < lens.focus.z {
        let t = lens.time.x;
        let bend = vec2<f32>(sin(off.y * 34.0 + t * 31.0 + sin(off.x * 21.0 - t * 17.0) * 1.6), cos(off.x * 27.0 - t * 23.0 + sin(off.y * 24.0 + t * 19.0) * 1.8));
        uv += bend * heat * lens.hot.w;
    }
}
    let sharp = textureSampleLevel(picture, taps, uv, 0.0);
    let here = spot(uv, size);
    let aspect = size.x / size.y;
    let long = length(here.way * vec2<f32>(aspect, 1.0)) * size.y;
    let wide = here.wide * size.y;
@if(FILL)
    let least = 5.0;
@if(!FILL)
    let least = 0.8;
    if long < least && wide < least {
        return sharp;
    }
    let mixed = fract(52.9829189 * fract(dot(in.position.xy, vec2<f32>(0.06711056, 0.00583715))));
    let dice = mix(0.5, mixed, 0.6);
    var sum = sharp;
    var total = 1.0;
    for (var i = 0; i < TAPS; i++) {
        let t = (f32(i) + dice) / f32(TAPS);
        let turn = (f32(i) + dice) * 2.3999632;
        let disc = vec2<f32>(cos(turn) / aspect, sin(turn)) * sqrt(t) * here.wide * mix(1.0, SHARE, 0.75);
        // The order along the way is mixed, so it does not go hand in hand with the disc.
        let along = (fract((f32(i) * 3.0 + dice) / f32(TAPS)) - 0.5) * SHARE;
        let at = uv + here.way * along + disc;
        // Most spots lie behind or beside, and need no more than how far away they are.
        let depth = textureLoad(depths, vec2<i32>(clamp(at, vec2<f32>(0.0), vec2<f32>(0.9999)) * size), 0);
        let front = lens.focus.z / max(depth, 1e-6) < here.dist * 0.96 - 0.3;
        var w = 1.0;
        // Something sharp in front does not bleed into what is behind it.
        if front || (here.car < 0.5 && abs(lens.focus.z / max(depth, 1e-6) - lens.focus.x) < 5.0) {
            let there = spot(at, size);
            let reach = length((at - uv) * vec2<f32>(aspect, 1.0));
            let smear = max(there.wide, length(there.way * vec2<f32>(aspect, 1.0)) * 0.5);
            w = select(1.0, clamp(smear / max(reach, 1e-5), 0.0, 1.0), front) * select(1.0, 0.0, here.car < 0.5 && there.car > 0.5);
        }
        sum += min(textureSampleLevel(picture, taps, at, 0.0), vec4<f32>(24.0)) * w;
        total += w;
    }
    return sum / total;
}
