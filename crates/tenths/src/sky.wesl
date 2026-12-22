import bevy_pbr::render::{
    forward_io::VertexOutput,
    mesh_view_bindings::view,
};

@group(constants::MATERIAL_BIND_GROUP) @binding(0) var sky: texture_2d<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(1) var taps: sampler;
@group(constants::MATERIAL_BIND_GROUP) @binding(2) var clouds: texture_2d<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(3) var<uniform> sun: vec4<f32>;
// Towards the sun.
@group(constants::MATERIAL_BIND_GROUP) @binding(4) var<uniform> sun_dir: vec4<f32>;

//#air

@fragment
fn fragment(in: VertexOutput) -> @location(0) vec4<f32> {
    let dir = normalize(in.world_position.xyz - view.world_position);
    var colour = air(sky, taps, dir);
    let near = max(dot(dir, sun_dir.xyz), 0.0);
    colour += sun.rgb * (smoothstep(0.99993, 0.99997, near) * 60.0 + pow(near, 2200.0) * 2.5);
    let c = cloud(clouds, taps, dir, 0.0);
    colour = colour * c.w + c.rgb;
    // Too fine to see, but it hides the steps in a smooth sky.
    let grain = fract(sin(dot(in.position.xy, vec2<f32>(12.9898, 78.233))) * 43758.5453) - 0.5;
    return vec4<f32>(colour * (1.0 + grain * 0.012), 1.0);
}
