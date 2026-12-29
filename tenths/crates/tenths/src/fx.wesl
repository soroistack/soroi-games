import bevy_pbr::render::{
    forward_io::VertexOutput,
    mesh_view_bindings::view,
};

@group(constants::MATERIAL_BIND_GROUP) @binding(0) var sky: texture_2d<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(1) var taps: sampler;
@group(constants::MATERIAL_BIND_GROUP) @binding(2) var puffs: texture_2d<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(3) var<uniform> sun: vec4<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(4) var<uniform> cars: array<vec4<f32>, 12>;

//#air

// 0 at the body of a car and inside it, 1 half a step away from it.
fn off_cars(p: vec3<f32>) -> f32 {
    var out = 1.0;
    for (var i = 0; i < 4; i++) {
        if cars[i * 3].w <= 0.0 { continue; }
        let d = p - cars[i * 3].xyz;
        let ahead = cars[i * 3 + 1].xyz;
        let up = cars[i * 3 + 2].xyz;
        let q = abs(vec3<f32>(dot(d, cross(ahead, up)), dot(d, up) - 0.08, dot(d, ahead))) - vec3<f32>(0.92, 0.50, 2.10);
        out = min(out, smoothstep(0.0, 0.42, length(max(q, vec3<f32>(0.0)))));
    }
    return out;
}

// The normal holds where the light comes from on the flat picture. Its z tells what this is: 0 smoke, 1 light, -1 paper
// with its share of the sun in x. Smoke has in z also how many kilometres it is over its road.
@fragment
fn fragment(in: VertexOutput) -> @location(0) vec4<f32> {
    let light = in.world_normal;
@if(VERTEX_COLORS)
    let tint = in.color;
@if(!VERTEX_COLORS)
    let tint = vec4<f32>(1.0);
    if light.z > 0.5 {
        let across = max(1.0 - abs(in.uv.x * 2.0 - 1.0), 0.0);
        let along = 1.0 - abs(in.uv.y * 2.0 - 1.0);
        return vec4<f32>(tint.rgb, tint.a * across * smoothstep(0.0, 0.5, along));
    }
    let up = air(sky, taps, vec3<f32>(0.0, 1.0, 0.0));
    let to = in.world_position.xyz - view.world_position;
    // Close to the eye it thins out, so it never hides the clock or the road.
    let near = smoothstep(1.2, 3.6, length(to));
    if light.z < -0.5 {
        return vec4<f32>(tint.rgb * (up * 0.9 + sun.rgb * light.x * 0.35), tint.a * near);
    }
    let t = textureSample(puffs, taps, in.uv);
    let side = 0.5 + (t.r - 0.5) * light.x * 1.6 + (t.g - 0.5) * light.y * 1.6;
    let lit = up * (0.85 + t.g * 0.4) + sun.rgb * max(side, 0.15) * 0.40;
    let above = smoothstep(0.03, 0.42, light.z / max(length(light.xy), 0.01) * 1000.0);
@if(VERTEX_UVS_B)
    let wall = smoothstep(0.02, 0.45, max(in.uv_b.x, in.uv_b.y));
@if(!VERTEX_UVS_B)
    let wall = 1.0;
    return vec4<f32>(tint.rgb * lit, t.a * tint.a * near * above * wall * off_cars(in.world_position.xyz));
}
