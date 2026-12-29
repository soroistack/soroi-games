import bevy_pbr::render::{
    forward_io::VertexOutput,
    mesh_view_bindings::{globals, view},
};

// How much of it is live, how bright it is.
@group(constants::MATERIAL_BIND_GROUP) @binding(0) var<uniform> look: vec4<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(1) var picture: texture_2d<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(2) var taps: sampler;

const CORAL = vec3<f32>(0.787, 0.040, 0.018);
const CREAM = vec3<f32>(0.787, 0.768, 0.694);
const TEAL = vec3<f32>(0.004, 0.233, 0.233);
const WIDE = 1.772;

fn luck(p: vec2<f32>) -> f32 { return fract(sin(dot(p, vec2<f32>(12.9898, 78.233))) * 43758.5453); }

// Stripes: duty is the share that is filled, soft the size of a pixel.
fn band(v: f32, duty: f32, soft: f32) -> f32 {
    let s = clamp(soft, 0.001, 0.25);
    return 1.0 - smoothstep(duty * 0.5 - s, duty * 0.5 + s, abs(fract(v) - 0.5));
}

// How far along the arrow that runs to the right this place is.
fn arrow(p: vec2<f32>) -> f32 { return p.x + abs(p.y) * 0.9; }

fn scene(n: i32, p: vec2<f32>, soft: f32) -> vec3<f32> {
    let t = globals.time;
    if n == 0 {
        return mix(CORAL, CREAM, band(arrow(p) / 0.62 - t * 0.9, 0.42, soft / 0.62));
    }
    if n == 1 {
        let v = (p.x - p.y * 0.75) / 0.9 + t * 0.55;
        return mix(mix(TEAL, CREAM, band(v, 0.34, soft / 0.9)), CORAL, band(v + 0.5, 0.16, soft / 0.9));
    }
    let v = arrow(p) / 1.25 - t * 0.6;
    return mix(mix(CREAM, CORAL, band(v, 0.5, soft / 1.25)), TEAL, band(v + 0.5, 0.12, soft / 1.25));
}

// 1 where an arrow that runs over the wall has been, at that share of its way.
fn passed(p: vec2<f32>, share: f32, soft: f32) -> f32 {
    let edge = mix(-0.95, 1.40, share) - arrow(p);
    return smoothstep(-soft, soft, edge);
}

@fragment
fn fragment(in: VertexOutput) -> @location(0) vec4<f32> {
    let foot = max(fwidth(in.uv), vec2<f32>(1e-5));
    // From close by you see every lamp. Before they get smaller than the pixels the wall is smooth.
    let lamps = vec2<f32>(320.0, 180.0);
    let size = foot * lamps;
    let close = 1.0 - smoothstep(0.22, 0.50, max(size.x, size.y));
    let at = mix(in.uv, (floor(in.uv * lamps) + 0.5) / lamps, close);
    let p = vec2<f32>((at.x - 0.5) * WIDE, at.y - 0.5);
    let soft = max(foot.x * WIDE, foot.y) + 0.001;

    let turn = globals.time / 3.6;
    let n = i32(floor(turn)) % 3;
    var color = mix(scene(n, p, soft), scene((n + 1) % 3, p, soft), passed(p, smoothstep(0.84, 1.0, fract(turn)), soft));
    if look.x > 0.0 {
        var sum = vec3<f32>(0.0);
        for (var y = -1; y < 2; y++) {
            for (var x = -1; x < 2; x++) {
                sum += textureSampleLevel(picture, taps, at + vec2<f32>(f32(x), f32(y)) * foot * 0.33, 0.0).rgb;
            }
        }
        sum /= 9.0;
        // The picture has been through the film curve once, which takes colour out.
        let grey = dot(sum, vec3<f32>(0.2126, 0.7152, 0.0722));
        let shown = max(mix(vec3<f32>(grey), sum, 1.28), vec3<f32>(0.0)) * 1.12;
        color = mix(color, shown, passed(p, look.x, soft));
    }

    let cell = abs(fract(in.uv * lamps) - 0.5);
    let lamp = 1.0 - smoothstep(0.26, 0.46, max(cell.x, cell.y));
    color *= mix(1.0, lamp * 1.9, close);

    // No two panels are quite the same, and between them there is a gap.
    let panels = in.uv * vec2<f32>(16.0, 9.0);
    let one = floor(panels);
    color *= 0.95 + 0.10 * luck(one);
    color *= mix(vec3<f32>(1.0), vec3<f32>(1.03, 1.0, 0.96), luck(one + 7.0));
    let wide = max(foot.x * 16.0, foot.y * 9.0);
    let seam = 0.5 - abs(fract(panels) - 0.5);
    let gap = 1.0 - smoothstep(0.008, 0.008 + wide, min(seam.x, seam.y));
    color *= 1.0 - 0.55 * gap * min(0.016 / wide, 1.0);

    let away = normalize(view.world_position - in.world_position.xyz);
    let facing = clamp(dot(normalize(in.world_normal), away), 0.0, 1.0);
    let bright = look.y * mix(0.70, 1.0, smoothstep(0.1, 0.8, facing));
    // The black of the wall is not quite black by day.
    return vec4<f32>(color * bright + 0.010 * look.y, 1.0);
}
