import bevy_pbr::render::{
    forward_io::VertexOutput,
    mesh_view_bindings::{globals, view},
};

@group(constants::MATERIAL_BIND_GROUP) @binding(0) var<uniform> glow: vec4<f32>;

// Arrows that run forward: a sharp front edge with a tail that fades out behind it.
fn arrows(uv: vec2<f32>) -> f32 {
    let x = abs(uv.x);
    let way = (uv.y + x * 1.7) / 2.0 - globals.time * 2.2;
    let blur = clamp(fwidth(way), 0.001, 1.0);
    let p = fract(way);
    let front = 1.0 - smoothstep(1.0 - blur, 1.0, p);
    let shine = (pow(p, 5.0) * 0.55 + smoothstep(0.86, 0.90, p) * 0.75) * front;
    let sides = 1.0 - smoothstep(0.86, 0.92, x);
    let edge = smoothstep(0.955, 0.97, x) * 0.9;
    return mix(shine, 0.16, smoothstep(0.35, 0.9, blur)) * sides + edge;
}

@fragment
fn fragment(in: VertexOutput) -> @location(0) vec4<f32> {
@if(VERTEX_COLORS)
    let mark = in.color;
@if(!VERTEX_COLORS)
    let mark = vec4<f32>(0.0);
    let ends = smoothstep(0.0, 1.2, in.uv.y) * (1.0 - smoothstep(10.8, 12.0, in.uv.y));
    let pad = arrows(in.uv);
    var light = 0.0;
    var hot = 0.0;
    if mark.r < 0.5 {
        light = pad * ends;
        hot = light * light * 0.35;
    } else if mark.r < 1.5 {
        let wave = 0.75 + 0.25 * sin(in.uv.y * 3.1 - globals.time * 13.8);
        light = pow(1.0 - in.uv.x, 3.0) * 0.32 * wave * ends;
    } else if mark.r < 2.5 {
        let away = normalize(view.world_position - in.world_position.xyz);
        let facing = abs(dot(normalize(in.world_normal), away));
        let t = clamp(mark.g, 0.0, 1.0);
        let lick = sin(in.world_position.y * 41.0 + in.world_position.x * 37.0 + t * 17.0 - globals.time * 61.0);
        let knots = 0.80 + 0.34 * cos(t * 30.0) * (1.0 - t);
        light = smoothstep(0.02, 0.75, facing) * pow(1.0 - t, 1.3) * knots * (0.9 + 0.16 * lick) * 2.2;
        hot = smoothstep(0.10, 0.70, facing) * pow(1.0 - t, 5.0) * 3.5;
    } else {
        let d = clamp(1.0 - length(in.uv), 0.0, 1.0);
        light = d * d * 0.42;
    }
    return vec4<f32>((glow.rgb * light + vec3<f32>(1.0, 0.96, 0.9) * hot) * glow.a, 0.0);
}
