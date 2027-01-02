import bevy_pbr::render::{
    forward_io::VertexOutput,
    mesh_view_bindings::{globals, view},
};

@group(constants::MATERIAL_BIND_GROUP) @binding(0) var sky: texture_2d<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(1) var taps: sampler;
@group(constants::MATERIAL_BIND_GROUP) @binding(2) var clouds: texture_2d<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(3) var<uniform> sun: vec4<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(4) var<uniform> sun_dir: vec4<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(5) var detail: texture_2d_array<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(6) var tiles: sampler;

//#air

// Water on the road, and what falls over its sides. Red tells them apart; green is the depth or the edge of a fall.
@fragment
fn fragment(in: VertexOutput) -> @location(0) vec4<f32> {
    let to_eye = view.world_position - in.world_position.xyz;
    let v = normalize(to_eye);
    let t = globals.time;
    let up = air(sky, taps, vec3<f32>(0.0, 1.0, 0.0));
    let light = up * 0.9 + sun.rgb * max(sun_dir.y, 0.06) * 0.42;
@if(VERTEX_COLORS)
    let what = in.color;
@if(!VERTEX_COLORS)
    let what = vec4<f32>(0.0);
    if what.r > 0.5 {
        let a = textureSample(detail, tiles, vec2<f32>(in.uv.x * 0.36, in.uv.y * 0.05 + t * 0.62), 5).b;
        let b = textureSample(detail, tiles, vec2<f32>(in.uv.x * 1.05 + 0.3, in.uv.y * 0.13 + t * 1.15), 5).b;
        let streak = smoothstep(0.34, 0.74, a * 0.55 + b * 0.5 + what.b * 0.16);
        let alpha = (0.30 + streak * 0.66) * smoothstep(0.0, 0.35, what.g) * (1.0 - smoothstep(0.90, 1.0, what.b) * 0.6);
        return vec4<f32>(mix(vec3<f32>(0.10, 0.36, 0.38), vec3<f32>(0.86, 0.94, 0.95), streak) * light, alpha);
    }
    let q = in.world_position.xz;
    let a = textureSample(detail, tiles, (q + vec2<f32>(0.7, 0.4) * t) / 6.1, 5);
    let b = textureSample(detail, tiles, (q.yx + vec2<f32>(-0.5, 0.8) * t) / 2.7, 5);
    let near = exp(-length(to_eye) * 0.045);
    let slope = (a.rg - 0.5) * mix(0.14, 0.42, near) + (b.gr - 0.5) * 0.34 * near;
    let n = normalize(vec3<f32>(-slope.x, 1.0, -slope.y));
    var r = reflect(-v, n);
    r.y = abs(r.y) + 0.02;
    r = normalize(r);
    let cover = mix(cloud(clouds, taps, r, 2.0), vec4<f32>(0.0, 0.0, 0.0, 1.0), smoothstep(0.35, 0.9, sun.a));
    let mirrored = air(sky, taps, r) * cover.w + cover.rgb;
    let fresnel = 0.03 + 0.97 * pow(1.0 - max(dot(n, v), 0.0), 5.0);
    let deep = what.g;
    // It hides what is under it, so the wheels stand in it and not behind it. The road shows through where it is shallow.
    let water = mix(vec3<f32>(0.085, 0.31, 0.30), vec3<f32>(0.015, 0.17, 0.20), smoothstep(0.1, 1.1, deep));
    let body = mix(vec3<f32>(0.05, 0.075, 0.075), water, smoothstep(0.0, 0.35, deep) * 0.85) * light * 1.25;
    let h = normalize(v + sun_dir.xyz);
    let glint = pow(max(dot(n, h), 0.0), 420.0) * 7.0;
    // Foam where it gets shallow, and lines of it where the water runs.
    let foam = smoothstep(0.55, 0.75, b.b * 0.5 + a.b * 0.5 + (1.0 - smoothstep(0.0, 0.30, deep)) * 0.42);
    var colour = mix(body, mirrored, fresnel) + sun.rgb * glint;
    colour = mix(colour, light * 0.9, foam * 0.75);
    return vec4<f32>(colour, smoothstep(0.0, 0.07, deep));
}
