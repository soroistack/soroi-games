import bevy_sprite_render::mesh2d::{vertex_output::VertexOutput, view_bindings::view};

@if(TONEMAP_IN_SHADER)
import bevy_core_pipeline::tonemapping;
@if(SRGB_OUTPUT)
import bevy_render::color_operations::linear_to_srgb;
@if(OKLAB_OUTPUT)
import bevy_render::color_operations::linear_rgb_to_oklab;

struct Paint {
    tint: vec4<f32>,
    wet: vec4<f32>,
    // The sun or the moon with how dark the night is, the open sky, then the two nearest lights: (x, y, radius, 0) and the colour of each.
    lights: array<vec4<f32>, 6>,
    // How much snow lies on him, how much of him is gone, where his feet are. Then the colour of his side with its strength.
    more: array<vec4<f32>, 2>,
}

@group(constants::MATERIAL_BIND_GROUP) @binding(0) var<uniform> paint: Paint;

const SUN_DIR: vec2<f32> = vec2<f32>(0.62, 0.78);
const SKY_DIR: vec2<f32> = vec2<f32>(-0.45, 0.89);
// Caked mud on the uniform.
const MUD: vec3<f32> = vec3<f32>(0.075, 0.053, 0.032);
const SNOW: vec3<f32> = vec3<f32>(0.62, 0.68, 0.78);

fn hash(p: vec2<f32>) -> f32 {
    return fract(sin(dot(p, vec2<f32>(12.9898, 78.233))) * 43758.5453);
}

@fragment
fn fragment(in: VertexOutput) -> @location(0) vec4<f32> {
    // A body that goes away does it grain by grain, as nothing here is see-through.
    if paint.more[0].y > 0.0 && hash(floor(in.position.xy)) < paint.more[0].y {
        discard;
    }
    // Mesh edges carry an outward normal, inner points face the camera, so the edge weight
    // fades in from each outline. Rotated and mirrored parts get it in world space.
    let n = in.world_normal.xy;
    let edge = smoothstep(0.6, 1.0, length(n));
    let dir = n / max(length(n), 1e-4);
    let sky = paint.lights[1].rgb;
    var rim = paint.lights[0].rgb * pow(max(dot(dir, SUN_DIR), 0.0), 2.0) * 0.34 + sky * max(dot(dir, SKY_DIR), 0.0) * 0.16;
    var lit = 0.0;
    // A flash draws a bright line along the side of the body that faces it.
    for (var i = 0u; i < 2u; i++) {
        let l = paint.lights[2u + i * 2u];
        let to = l.xy - in.world_position.xy;
        let d = length(to);
        let near = clamp(1.0 - d / max(l.z, 1.0), 0.0, 1.0);
        rim += paint.lights[3u + i * 2u].rgb * near * near * pow(max(dot(dir, to / max(d, 1.0)), 0.0), 1.5) * 0.3;
        lit = max(lit, near * min(dot(paint.lights[3u + i * 2u].rgb, vec3<f32>(0.33)), 1.0));
    }
    // The night layer over the scene darkens soldiers too. This gives back most of it away from lights, so they stand out from the ground.
    let lift = 1.0 + 2.4 * paint.lights[0].w * (1.0 - lit);
    // The colour of his side lies on what looks up: head, shoulders, back. Round every limb it would draw a skeleton.
    rim += paint.more[1].rgb * paint.more[1].w * pow(max(dir.y, 0.0), 3.0) * (1.0 - 0.5 * lit) / lift;
    // Mud and wet cloth reach up to a ragged line, not a ruled one. The mud is blotchy.
    let p = in.world_position.xy;
    // Counted from his feet, or the blots would crawl over him while he walks.
    let q = p - paint.more[0].zw;
    let ragged = sin(q.x * 1.7) * 1.2 + sin(q.x * 0.6 + 1.3) * 0.8;
    let muddy = smoothstep(paint.wet.y + 1.0, paint.wet.y - 1.0, p.y + ragged);
    let soaked = smoothstep(paint.wet.z + 1.5, paint.wet.z - 1.5, p.y + ragged * 0.5) * paint.wet.w;
    let damp = max(paint.wet.x, soaked);
    let blot = hash(floor(q * 0.7));
    // Metal has no alpha: it shines where it faces between the sun and the eye, and takes less mud. Up to half of the
    // alpha is the share of the barrel's heat that glows there.
    let metal = step(in.color.a, 0.75);
    let round = normalize(in.world_normal + vec3<f32>(0.0, 0.0, 1e-3));
    let shine = pow(max(dot(round, normalize(vec3<f32>(SUN_DIR, 0.8))), 0.0), 14.0) * metal;
    let heat = max(in.color.a * 2.0 * metal * paint.lights[1].w - 0.22, 0.0);
    let glow = vec3<f32>(3.4 * heat, 1.5 * heat * heat, 0.35 * heat * heat * heat) * (1.0 + 2.0 * paint.lights[0].w);
    let polish = in.color.rgb * (1.0 - 0.3 * damp) + (paint.lights[0].rgb * 0.3 + sky * 0.35) * shine;
    let cloth = mix(polish, MUD, muddy * (0.65 + 0.3 * blot) * (1.0 - 0.5 * metal)) * lift + glow;
    // Snow settles on whatever looks up, and a few flakes hang on the cloth.
    let settled = smoothstep(0.35, 0.8, max(dir.y, 0.0) * edge + 0.3 * (blot - 0.5));
    let flakes = step(0.94, hash(floor(q * 1.4) + 7.0));
    let snowy = clamp(settled * paint.more[0].x * 1.3 + flakes * paint.more[0].x * 0.7, 0.0, 0.9) * (1.0 - 0.7 * soaked);
    let coat = mix(cloth, SNOW * lift, snowy);
    let sheen = sky * max(dot(dir, SKY_DIR), 0.0) * 0.35 * damp;
    // The far limbs are shaded darker. Mud on them keeps most of its colour, or it reads as clean dark cloth.
    let shade = mix(paint.tint.rgb, vec3<f32>(1.0), muddy * 0.55);
    var color = vec4<f32>(coat * shade + (rim * lift * (1.0 - 0.6 * muddy) + sheen) * edge * paint.tint.a, 1.0);

@if(TONEMAP_IN_SHADER)
    color = tonemapping::tone_mapping(color, view.color_grading);
@if(SRGB_OUTPUT)
    color = vec4(linear_to_srgb(color.rgb), color.a);
@if(OKLAB_OUTPUT)
    color = vec4(linear_rgb_to_oklab(color.rgb), color.a);
    return color;
}
