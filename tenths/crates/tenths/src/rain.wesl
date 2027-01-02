import bevy_pbr::render::{
    forward_io::VertexOutput,
    mesh_view_bindings::view,
    view_transformations::position_world_to_clip,
};

// Rain, snow, seconds, how bright a flash is.
@group(constants::MATERIAL_BIND_GROUP) @binding(0) var<uniform> how: vec4<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(1) var<uniform> way: vec4<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(2) var<uniform> camera: vec4<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(3) var<uniform> light: vec4<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(4) var<uniform> roofs: array<vec4<f32>, 4>;

@group(constants::MATERIAL_BIND_GROUP) @binding(5) var sky: texture_2d<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(6) var taps: sampler;

//#air

struct Corner {
    @location(0) seed: vec3<f32>,
    @location(2) uv: vec2<f32>,
};

struct Drop {
    @builtin(position) position: vec4<f32>,
    @location(0) uv: vec2<f32>,
    @location(1) alpha: f32,
    @location(2) kind: f32,
    @location(3) glow: vec3<f32>,
};

fn luck(p: f32) -> f32 { return fract(sin(p * 91.3458) * 47453.5453); }

@vertex
fn vertex(in: Corner) -> Drop {
    let snowing = how.y > how.x;
    let eye = view.world_position;
    let l = luck(in.seed.x * 7.0 + in.seed.y * 131.0 + in.seed.z * 17.0);
    let amount = max(how.x, how.y);
    var out: Drop;
    out.position = vec4<f32>(0.0, 0.0, -2.0, 1.0);
    if luck(l * 13.0 + 3.0) > amount * 1.05 { return out; }
    // A small box close by with many of them, and a large one behind it.
    let box = select(vec3<f32>(17.0, 13.0, 17.0), vec3<f32>(46.0, 24.0, 46.0), l > 0.42);
    var fall = way.xyz * (0.82 + 0.36 * luck(l * 31.0));
    let t = how.z;
    var p = in.seed * box + fall * t;
    if snowing {
        p += vec3<f32>(sin(t * 1.3 + l * 40.0), 0.0, cos(t * 1.1 + l * 60.0)) * 0.7;
    }
    p = eye + (fract((p - eye) / box) - 0.5) * box;
    // Ahead there is more to see than behind.
    let move_ = fall - camera.xyz;
    let speed = length(move_);
    let along = move_ / max(speed, 0.1);
    let to = p - eye;
    let far = length(to);
    let side = normalize(cross(along, to / max(far, 0.01)) + vec3<f32>(1e-5));
    var long = 0.0;
    var wide = 0.0;
    var alpha = 0.0;
    if snowing {
        wide = 0.022 + 0.022 * luck(l * 77.0);
        long = wide + speed * 0.0065;
        alpha = 0.85;
    } else {
        // As long as the picture is open, and never thinner than a pixel.
        long = clamp(speed * 0.0125, 0.22, 0.95);
        wide = max(0.007, far * 0.0017);
        alpha = 0.55 * min(0.013 / wide, 1.0);
    }
    alpha *= smoothstep(0.9, 2.2, far) * smoothstep(box.x * 0.5, box.x * 0.32, far);
    for (var i = 0; i < 2; i++) {
        let a = roofs[i * 2];
        if a.w > 0.0 {
            let b = roofs[i * 2 + 1].xyz - a.xyz;
            let k = clamp(dot(p - a.xyz, b) / max(dot(b, b), 1.0), 0.0, 1.0);
            let off = p - a.xyz - b * k;
            alpha *= max(smoothstep(a.w - 1.5, a.w, length(off.xz)), step(9.0, off.y));
        }
    }
    if alpha <= 0.006 { return out; }
    let q = p + side * (in.uv.x - 0.5) * wide + along * (in.uv.y - 0.5) * long;
    out.position = position_world_to_clip(q);
    out.uv = in.uv;
    out.alpha = alpha;
    out.kind = f32(snowing);
    // A drop holds the light of the whole sky.
    let up = air(sky, taps, vec3<f32>(0.0, 1.0, 0.0)) * mix(1.7, 2.6, out.kind) + light.rgb * 0.10 + vec3<f32>(0.10, 0.10, 0.09);
    out.glow = up + how.w * vec3<f32>(0.7, 0.8, 1.1);
    return out;
}

@fragment
fn fragment(in: Drop) -> @location(0) vec4<f32> {
    // A thin one is looked up beside its edge, and must not take light away there.
    let q = clamp(in.uv * 2.0 - 1.0, vec2<f32>(-1.0), vec2<f32>(1.0));
    let ends = 1.0 - q.y * q.y;
    let round = smoothstep(1.0, 0.25, length(q));
    let shape = mix((1.0 - q.x * q.x) * ends, round, in.kind);
    return vec4<f32>(in.glow, in.alpha * shape);
}
