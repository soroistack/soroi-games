import bevy_pbr::render::{
    forward_io::VertexOutput,
    mesh_view_bindings::view,
};

@group(constants::MATERIAL_BIND_GROUP) @binding(0) var sky: texture_2d<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(1) var taps: sampler;
@group(constants::MATERIAL_BIND_GROUP) @binding(2) var puffs: texture_2d<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(3) var<uniform> sun: vec4<f32>;

//#air

// The normal holds where the light comes from on the flat picture. Its z tells what this is: 0 smoke, 1 light.
@fragment
fn fragment(in: VertexOutput) -> @location(0) vec4<f32> {
    let light = in.world_normal;
@if(VERTEX_COLORS)
    let tint = in.color;
@if(!VERTEX_COLORS)
    let tint = vec4<f32>(1.0);
    if light.z > 0.5 {
        let across = 1.0 - abs(in.uv.x * 2.0 - 1.0);
        let along = 1.0 - abs(in.uv.y * 2.0 - 1.0);
        return vec4<f32>(tint.rgb, tint.a * across * smoothstep(0.0, 0.5, along));
    }
    let t = textureSample(puffs, taps, in.uv);
    let side = 0.5 + (t.r - 0.5) * light.x * 2.2 + (t.g - 0.5) * light.y * 2.2;
    let up = air(sky, taps, vec3<f32>(0.0, 1.0, 0.0));
    let lit = up * (0.75 + t.g * 0.5) + sun.rgb * max(side, 0.05) * 0.40;
    let to = in.world_position.xyz - view.world_position;
    // Close to the eye it thins out, so it never hides the clock or the road.
    let near = smoothstep(1.2, 3.6, length(to));
    return vec4<f32>(tint.rgb * lit, t.a * tint.a * near);
}
