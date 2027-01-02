import bevy_pbr::render::{
    forward_io::VertexOutput,
    mesh_view_bindings::{globals, view},
};

//#livery

@group(constants::MATERIAL_BIND_GROUP) @binding(0) var<uniform> colour: vec4<f32>;
// x is how it is drawn: 0 a shell of light, 1 tinted glass, 2 stripes.
@group(constants::MATERIAL_BIND_GROUP) @binding(1) var<uniform> look: vec4<f32>;

@group(constants::MATERIAL_BIND_GROUP) @binding(2) var<uniform> paint: Paint;
// Your head lamps: where they are and how bright, where they go, their colour.
@group(constants::MATERIAL_BIND_GROUP) @binding(3) var<uniform> lamps: array<vec4<f32>, 3>;

@fragment
fn fragment(in: VertexOutput) -> @location(0) vec4<f32> {
    let away = view.world_position - in.world_position.xyz;
    let edge = 1.0 - abs(dot(normalize(in.world_normal), normalize(away)));
    var a = 0.0;
    var light = 0.55 + edge * 1.4;
    if look.x < 0.5 {
        let line = 0.82 + 0.18 * sin(in.world_position.y * 95.0 - globals.time * 5.0);
        a = (0.10 + 0.95 * pow(edge, 2.2)) * line;
    } else if look.x < 1.5 {
        // Light from above lies on it like on glass.
        let shine = pow(max(normalize(in.world_normal).y, 0.0), 6.0);
        a = 0.26 + 0.70 * pow(edge, 3.0) + shine * 0.12;
        light = 0.40 + edge * 1.0 + shine * 0.7;
    } else {
        let way = fract(in.world_position.y * 9.0 - globals.time * 0.25);
        let soft = max(fwidth(in.world_position.y * 9.0), 0.02);
        let stripe = smoothstep(0.0, soft, way) * (1.0 - smoothstep(0.42, 0.42 + soft, way));
        a = mix(0.05, 0.42, stripe) + 0.6 * pow(edge, 3.0);
    }
    var tone = colour.rgb;
@if(VERTEX_UVS_A && VERTEX_UVS_B) {
    if look.y > 0.5 && in.uv.x >= 1.0 {
        // The colours of the car it is the ghost of, seen through its light.
        let how = pattern(i32(paint.second.w), vec3<f32>(in.uv_b, in.uv.y), abs(normalize(in.world_normal).y));
        let own = mix(paint.main.rgb, paint.second.rgb, max(how.x, how.y));
        tone = mix(tone, own * 1.8 * max(max(tone.r, tone.g), tone.b), 0.42);
        a += how.x * 0.16;
    }
}
    let lit = caught(lamps[0], lamps[1].xyz, in.world_position.xyz, normalize(in.world_normal));
    a += min(lit * 0.25, 0.35);
    return vec4<f32>(tone * light + (tone + 0.25) * lamps[2].rgb * lit * 1.6, clamp(a, 0.0, 1.0) * colour.a * clamp((length(away) - 4.0) / 6.0, 0.0, 1.0));
}
