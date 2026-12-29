import bevy_pbr::render::{
    forward_io::VertexOutput,
    mesh_view_bindings::view,
};

@group(constants::MATERIAL_BIND_GROUP) @binding(0) var sky: texture_2d<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(1) var taps: sampler;
@group(constants::MATERIAL_BIND_GROUP) @binding(2) var<uniform> sun: vec4<f32>;
// Where the sun is. In w 1 is smoke and 0 is light.
@group(constants::MATERIAL_BIND_GROUP) @binding(3) var<uniform> look: vec4<f32>;

//#air

fn dice(p: vec3<f32>) -> f32 {
    let q = fract(p * vec3<f32>(0.1031, 0.1030, 0.0973));
    let r = q + dot(q, q.yzx + 33.33);
    return fract((r.x + r.y) * r.z);
}

fn knots(p: vec3<f32>) -> f32 {
    let i = floor(p);
    let f = smoothstep(vec3<f32>(0.0), vec3<f32>(1.0), p - i);
    let o = vec2<f32>(0.0, 1.0);
    let low = mix(mix(dice(i), dice(i + o.yxx), f.x), mix(dice(i + o.xyx), dice(i + o.yyx), f.x), f.y);
    let high = mix(mix(dice(i + o.xxy), dice(i + o.yxy), f.x), mix(dice(i + o.xyy), dice(i + o.yyy), f.x), f.y);
    return mix(low, high, f.z);
}

// Balls and tubes that are thick in the middle and gone at the rim. The x of the picture place turns that on for light,
// the y makes every puff of smoke a different one.
@fragment
fn fragment(in: VertexOutput) -> @location(0) vec4<f32> {
@if(VERTEX_COLORS)
    let tint = in.color;
@if(!VERTEX_COLORS)
    let tint = vec4<f32>(1.0);
    let to = view.world_position - in.world_position.xyz;
    let far = length(to);
    let normal = normalize(in.world_normal);
    let facing = dot(normal, to / far);
    // Close to the eye it thins out, so nothing hides the road.
    let near = smoothstep(0.8, 3.4, far);
    if look.w < 0.5 {
        let soft = mix(1.0, facing * facing, in.uv.x);
        return vec4<f32>(tint.rgb * (tint.a * soft * near), 0.0);
    }
    let place = normal * 1.9 + in.uv.y * 37.0;
    let lump = knots(place) * 0.65 + knots(place * 2.3) * 0.35;
    let thick = smoothstep(0.0, 0.42, facing - 0.62 * (1.0 - lump));
    let side = 0.5 + 0.5 * dot(normal, look.xyz);
    let up = air(sky, taps, vec3<f32>(0.0, 1.0, 0.0));
    let lit = up * (0.45 + 0.25 * normal.y + 0.6 * lump) + sun.rgb * (side * side * 0.45);
    return vec4<f32>(tint.rgb * lit, tint.a * thick * near);
}
