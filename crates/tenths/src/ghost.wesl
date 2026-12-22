import bevy_pbr::render::{
    forward_io::VertexOutput,
    mesh_view_bindings::{globals, view},
};

@group(constants::MATERIAL_BIND_GROUP) @binding(0) var<uniform> colour: vec4<f32>;

// A car of light: bright where its surface turns away, with fine lines that wander over it.
@fragment
fn fragment(in: VertexOutput) -> @location(0) vec4<f32> {
    let to_eye = normalize(view.world_position - in.world_position.xyz);
    let edge = 1.0 - abs(dot(normalize(in.world_normal), to_eye));
    let line = 0.82 + 0.18 * sin(in.world_position.y * 95.0 - globals.time * 5.0);
    let a = clamp((0.10 + 0.95 * pow(edge, 2.2)) * line, 0.0, 1.0) * colour.a;
    return vec4<f32>(colour.rgb * (0.55 + edge * 1.4), a);
}
