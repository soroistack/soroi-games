import bevy_core_pipeline::fullscreen_vertex_shader::FullscreenVertexOutput;
import bevy_render::view::View;

struct Mist {
    // How wet the road is, rain, snow, seconds.
    road: vec4<f32>,
    // Fog per metre, how high it reaches, how much of it is in banks, gloom.
    fog: vec4<f32>,
    // In w how much of the sun gets through.
    sun: vec4<f32>,
    sun_dir: vec4<f32>,
    flash: vec4<f32>,
    // Drops on the lens, how far they have run, speed of the car.
    drops: vec4<f32>,
    wind: vec4<f32>,
    beam: vec4<f32>,
    cars: array<vec4<f32>, 12>,
    lamps: array<vec4<f32>, 8>,
};

@group(0) @binding(0) var picture: texture_2d<f32>;
@group(0) @binding(1) var smooth_: sampler;
@if(MULTISAMPLED) @group(0) @binding(2) var depths: texture_depth_multisampled_2d;
@if(!MULTISAMPLED) @group(0) @binding(2) var depths: texture_depth_2d;
@group(0) @binding(3) var<uniform> mist: Mist;
@group(0) @binding(4) var<uniform> view: View;
@group(0) @binding(5) var sky: texture_2d<f32>;
@group(0) @binding(6) var taps: sampler;
@group(0) @binding(7) var detail: texture_2d_array<f32>;
@group(0) @binding(8) var tiles: sampler;
@group(0) @binding(9) var still: sampler;

//#air

fn luck(p: vec2<f32>) -> vec3<f32> {
    let q = fract(vec3<f32>(p.xyx) * vec3<f32>(0.1031, 0.1030, 0.0973));
    let r = q + dot(q, q.yxz + 33.33);
    return fract((r.xxy + r.yzz) * r.zyx);
}

// uv goes over this view, which may be a part of the picture.
fn seen(uv: vec2<f32>) -> vec4<f32> {
    let size = vec2<f32>(textureDimensions(picture));
    let at = clamp(uv, vec2<f32>(0.001), vec2<f32>(0.999)) * view.viewport.zw + view.viewport.xy;
    return textureSampleLevel(picture, smooth_, at / size, 0.0);
}

fn depth_at(uv: vec2<f32>) -> f32 {
    let at = clamp(uv, vec2<f32>(0.0), vec2<f32>(0.9995)) * view.viewport.zw + view.viewport.xy;
    return textureLoad(depths, vec2<i32>(at), 0);
}

fn place(uv: vec2<f32>, depth: f32) -> vec3<f32> {
    let p = view.world_from_clip * vec4<f32>(uv.x * 2.0 - 1.0, 1.0 - uv.y * 2.0, depth, 1.0);
    return p.xyz / p.w;
}

// The picture that a flat wet road gives back, and in w how sure it is. What the ray does not find on the screen
// stays the sky that is there.
fn mirrored(uv: vec2<f32>, p: vec3<f32>, depth: f32, dice: f32) -> vec4<f32> {
    let px = 1.0 / view.viewport.zw;
    let dx = vec2<f32>(px.x * 2.0, 0.0);
    let dy = vec2<f32>(0.0, px.y * 2.0);
    // On a flat road the depth changes evenly over the picture, so the closer one of two neighbours is on it too.
    let a = depth_at(uv + dx);
    let b = depth_at(uv - dx);
    let c = depth_at(uv + dy);
    let d = depth_at(uv - dy);
    var side: vec3<f32>;
    var down: vec3<f32>;
    if abs(a - depth) < abs(b - depth) { side = place(uv + dx, a) - p; } else { side = p - place(uv - dx, b); }
    if abs(c - depth) < abs(d - depth) { down = place(uv + dy, c) - p; } else { down = p - place(uv - dy, d); }
    var n = normalize(cross(down, side));
    n *= sign(dot(n, view.world_position - p));
    if n.y < 0.75 { return vec4<f32>(0.0); }
    let start = distance(p, view.world_position);
    let near = exp(-start * 0.035);
    // Small unevenness pulls the picture into streaks, rain breaks it up. Far away nobody sees it.
    if near > 0.03 {
        let blur_ = log2(max(start, 1.0) * 0.5) + 1.0;
        let fine = textureSampleLevel(detail, tiles, p.xz * 0.35, 0, blur_).rg - 0.5;
        let wave = textureSampleLevel(detail, tiles, p.xz * 0.21 + mist.road.w * vec2<f32>(0.11, 0.07), 5, blur_).rg - 0.5;
        n = normalize(n + vec3<f32>(fine.x, 0.0, fine.y) * 0.020 * near + vec3<f32>(wave.x, 0.0, wave.y) * (0.012 + 0.055 * mist.road.y) * near);
    }
    let v = normalize(p - view.world_position);
    var r = reflect(v, n);
    r.y = max(r.y, 0.01);
    r = normalize(r);
    var t = 0.15 + 0.02 * start;
    var step = 0.22 + 0.030 * start;
    t += step * dice * 0.5;
    var last = 0.0;
    var hit = false;
    var above = false;
    var at = vec2<f32>(0.0);
    let from_ = view.clip_from_world * vec4<f32>(p, 1.0);
    let way = view.clip_from_world * vec4<f32>(r, 0.0);
    for (var i = 0; i < 14; i++) {
        let clip = from_ + way * t;
        at = vec2<f32>(clip.x / clip.w * 0.5 + 0.5, 0.5 - clip.y / clip.w * 0.5);
        if clip.w < 0.1 || any(at < vec2<f32>(0.0)) || any(at > vec2<f32>(1.0)) {
            above = at.y < 0.0;
            break;
        }
        // Depth is the near plane over the distance.
        let wall = 0.2 / max(depth_at(at), 1e-6);
        let over = clip.w - wall;
        if over > 0.0 && over < step * 2.2 + 0.6 {
            hit = true;
            break;
        }
        last = t;
        t += step;
        step *= 1.46;
    }
    if !hit {
        if !above || r.y >= 0.34 { return vec4<f32>(0.0); }
        // Low over the land the sky is seldom free. A long lens does not see what stands there, so it is guessed as dark.
        return vec4<f32>(air(sky, taps, r) * 0.38, smoothstep(0.34, 0.06, r.y) * 0.9);
    }
    var low = last;
    var high = t;
    for (var i = 0; i < 5; i++) {
        let half = (low + high) * 0.5;
        let clip = from_ + way * half;
        at = vec2<f32>(clip.x / clip.w * 0.5 + 0.5, 0.5 - clip.y / clip.w * 0.5);
        if clip.w > 0.2 / max(depth_at(at), 1e-6) { high = half; } else { low = half; }
    }
    let edge = smoothstep(0.0, 0.07, at.x) * smoothstep(1.0, 0.93, at.x) * smoothstep(0.0, 0.05, at.y);
    let blur = min(high * 0.0012, 0.012);
    let there = (seen(at).rgb * 2.0 + seen(at + vec2<f32>(0.0, blur)).rgb + seen(at - vec2<f32>(0.0, blur)).rgb) * 0.25;
    return vec4<f32>(min(there, vec3<f32>(14.0)), edge);
}

// Light that a lamp leaves in the fog between the eye and `far`.
fn halo(lamp: vec3<f32>, eye: vec3<f32>, dir: vec3<f32>, far: f32) -> f32 {
    let q = eye - lamp;
    let b = dot(dir, q);
    let s = 1.0 / sqrt(max(dot(q, q) - b * b, 0.02));
    // The angle between both ends of the way, as seen from the lamp.
    return s * atan2(far * s, 1.0 + (far + b) * b * s * s);
}

fn fog(colour: vec3<f32>, p: vec3<f32>, far: f32, dir: vec3<f32>, dice: f32) -> vec3<f32> {
    let eye = view.world_position;
    let thick = mist.fog.x;
    // Thinner the higher it is, worked out over the whole way.
    let rise = dir.y * far / mist.fog.y;
    var deep = thick * far * select((1.0 - exp(-clamp(rise, -3.0, 40.0))) / rise, 1.0, abs(rise) < 0.001);
    if mist.fog.z > 0.0 {
        // Banks that drift: look into a few places on the way.
        let reach = min(far, 170.0);
        var sum = 0.0;
        for (var i = 0; i < 6; i++) {
            let q = eye + dir * reach * (f32(i) + dice) / 6.0 + mist.wind.xyz * mist.road.w * 6.0;
            let a = textureSampleLevel(detail, tiles, q.xz * 0.0052 + q.y * 0.004, 4, 0.0).b;
            let b = textureSampleLevel(detail, tiles, q.zx * 0.021 + q.y * 0.02 + mist.road.w * 0.004, 4, 0.0).b;
            sum += smoothstep(0.36, 0.66, a * 0.72 + b * 0.28);
        }
        deep *= mix(1.0, 0.12 + 2.0 * sum / 6.0, mist.fog.z * smoothstep(5.0, 30.0, far));
    }
    let left = exp(-deep);
    let level = normalize(vec3<f32>(dir.x, max(dir.y, 0.06), dir.z));
    var light = air(sky, taps, level) * 1.10 + air(sky, taps, vec3<f32>(0.0, 1.0, 0.0)) * 0.18;
    light += mist.sun.rgb * pow(max(dot(dir, mist.sun_dir.xyz), 0.0), 6.0) * mix(0.10, 0.34, mist.sun.w) + vec3<f32>(0.60, 0.68, 0.95) * mist.flash.w * 0.35;
    var out = mix(light, colour, left);
    // Lamps make the wet air glow around them.
    var glow = vec3<f32>(0.0);
    for (var i = 0; i < 6; i++) {
        let lamp = mist.lamps[i];
        if lamp.w > 0.0 { glow += vec3<f32>(1.0, 0.82, 0.58) * halo(lamp.xyz, eye, dir, far) * lamp.w; }
    }
    out += glow * min(thick * 26.0, 0.30);
    if mist.cars[0].w > 0.0 {
        // The beams of the first car, a few steps along the way.
        let ahead = mist.cars[1].xyz;
        let up = mist.cars[2].xyz;
        let right = cross(ahead, up);
        let reach = min(far, 60.0) / 5.0;
        var sum = 0.0;
        for (var i = 0; i < 5; i++) {
            let q = eye + dir * reach * (f32(i) + dice) - mist.cars[0].xyz - ahead * 1.9 - up * 0.1;
            let z = dot(q, ahead);
            if z > 0.1 {
                let x = dot(q, right);
                let y = dot(q, up);
                let w = 0.9 + z * 0.22;
                sum += exp(-x * x / (w * w) - y * y / (0.03 + z * z * 0.006)) / (1.0 + z * z * 0.006);
            }
        }
        out += mist.beam.rgb * sum * reach * min(thick * 7.0, 0.05) * mist.cars[0].w;
    }
    return out;
}

// Drops on the glass of the camera. The middle stays clean, and speed drives them to the edge.
fn drops(uv: vec2<f32>) -> vec3<f32> {
    let amount = mist.drops.x;
    let aspect = view.viewport.z / view.viewport.w;
    let q = (uv - vec2<f32>(0.5, 0.52)) * vec2<f32>(aspect, 1.0);
    let far = length(q);
    let place = smoothstep(0.34, 0.95, far);
    if amount <= 0.01 || place <= 0.0 { return vec3<f32>(0.0); }
    let t = mist.road.w;
    var bend = vec2<f32>(0.0);
    var on = 0.0;
    // Some sit still and dry up: few large ones, more small ones.
    for (var i = 0; i < 2; i++) {
        let g = q * (6.5 + f32(i) * 12.0) + f32(i) * 7.7;
        let cell = floor(g);
        let l = luck(cell);
        let pace = 0.16 + l.y * 0.16;
        let age = fract(t * pace + l.z);
        let m = luck(cell + floor(t * pace + l.z) * 3.1);
        if m.z > amount * place * (0.34 + 0.12 * f32(i)) { continue; }
        var d = fract(g) - 0.5 - (m.xy - 0.5) * 0.5;
        d += vec2<f32>(sin(d.y * 19.0 + l.x * 9.0), sin(d.x * 17.0 + l.y * 9.0)) * 0.018;
        let size = (0.07 + 0.17 * m.x * m.x) * (1.0 - age * age) * smoothstep(0.0, 0.02, age);
        let r = length(d * vec2<f32>(1.0, 0.86)) / max(size, 0.001);
        let within = smoothstep(1.0, 0.55, r);
        bend -= d * within * (0.9 / (6.5 + f32(i) * 12.0));
        on = max(on, within * smoothstep(0.2, 1.0, r));
    }
    // Others run outward, faster when the car is fast.
    let turn = atan2(q.y, q.x) * 11.0;
    let lane = floor(turn);
    let l = luck(vec2<f32>(lane, 3.0));
    let along = log(max(far, 0.05)) * 2.2 - (mist.drops.y * 0.020 + t * 0.16) * (0.55 + l.x * 0.6) + l.y * 7.0;
    let k = luck(vec2<f32>(lane, floor(along)));
    if k.z < amount * 0.62 {
        let long = 1.0 + min(mist.drops.z * 0.05, 2.5);
        let d = vec2<f32>((fract(turn) - 0.5 + (k.x - 0.5) * 0.4) * far / 11.0, (fract(along) - 0.5) * far / 2.2);
        let within = smoothstep(1.0, 0.45, length(d * vec2<f32>(1.0, 1.0 / long)) / (0.008 + 0.010 * k.y)) * place;
        let out = q / max(far, 0.01);
        bend -= (vec2<f32>(-out.y, out.x) * d.x + out * d.y / long) * within * 2.4;
        on = max(on, within * 0.5);
    }
    return vec3<f32>(bend / vec2<f32>(aspect, 1.0), on);
}

@fragment
fn fragment(in: FullscreenVertexOutput) -> @location(0) vec4<f32> {
    let glass = drops(in.uv);
    let uv = in.uv + glass.xy;
    let first = seen(uv);
    var colour = first.rgb;
    let depth = depth_at(uv);
    let dice = fract(52.9829189 * fract(dot(in.position.xy, vec2<f32>(0.06711056, 0.00583715))));
    // Straight below the eye a road mirrors next to nothing.
    let share = (1.0 - first.a) * smoothstep(0.025, 0.07, 1.0 - first.a);
    let ray = normalize(place(uv, 0.5) - view.world_position);
    var far = 3000.0;
    var p = view.world_position + ray * far;
    if depth > 0.0 {
        p = place(uv, depth);
        far = distance(p, view.world_position);
    }
    if share > 0.004 && mist.road.x > 0.02 && depth > 0.0 && far < 260.0 {
        let there = mirrored(uv, p, depth, dice);
        if there.a > 0.0 {
            // Where the road shows less sky than there is, taking all of it away would leave a black hole.
            colour = max(colour + (there.rgb - air(sky, taps, normalize(reflect(ray, vec3<f32>(0.0, 1.0, 0.0))))) * share * there.a, colour * (1.0 - share * there.a) + there.rgb * share * there.a * 0.8);
        }
    }
    if mist.fog.x > 0.0 {
        colour = fog(colour, p, far, ray, dice);
    }
    colour *= 1.0 - glass.z * 0.16;
    return vec4<f32>(colour, 1.0);
}
