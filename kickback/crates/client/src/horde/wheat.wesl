import bevy_sprite_render::mesh2d::{functions as mesh, view_bindings::{view, globals}};

@if(TONEMAP_IN_SHADER)
import bevy_core_pipeline::tonemapping;
@if(SRGB_OUTPUT)
import bevy_render::color_operations::linear_to_srgb;
@if(OKLAB_OUTPUT)
import bevy_render::color_operations::linear_rgb_to_oklab;

struct Wheat {
    // The colour of the sun or moon.
    sun: vec4<f32>,
    // The colour of the open sky, then how hard the wind blows.
    sky: vec4<f32>,
    // What presses it down: x, reach, how flat 0..1.
    spots: array<vec4<f32>, 32>,
}

@group(constants::MATERIAL_BIND_GROUP) @binding(0) var<uniform> wheat: Wheat;

struct Vertex {
    @builtin(instance_index) instance: u32,
    @location(0) position: vec3<f32>,
    // Where the stalk comes out of the ground.
    @location(1) root: vec3<f32>,
    // Luck of the stalk, then how much of the sky this part sees.
    @location(2) tag: vec2<f32>,
    @location(3) color: vec4<f32>,
}

struct Varying {
    @builtin(position) position: vec4<f32>,
    @location(0) color: vec3<f32>,
}

// The same gusts as weather.rs.
fn gust(x: f32, t: f32) -> f32 {
    let roll = sin(t * 0.9 - x * 0.0021) * 0.5 + sin(t * 2.3 - x * 0.0047 + 1.3) * 0.3 + sin(t * 0.31 - x * 0.0008 + 4.0) * 0.4;
    return 0.12 + (0.15 + wheat.sky.w) * (0.75 + 0.45 * roll);
}

@vertex
fn vertex(v: Vertex) -> Varying {
    let world = mesh::get_world_from_local(v.instance);
    let t = globals.time;
    let x = v.root.x;
    let wind = gust(x, t);
    // Waves run over the field, and every stalk nods a little on its own.
    let wave = sin(x * 0.021 - t * 2.1) * 0.5 + sin(x * 0.0083 - t * 1.25) * 0.5;
    var lean = wind * (0.2 + 0.24 * wave) + 0.05 * wind * sin(t * (3.0 + 2.0 * v.tag.x) + v.tag.x * 60.0);
    var tall = 1.0;
    for (var i = 0u; i < 32u; i++) {
        let s = wheat.spots[i];
        let d = (x - s.x) / max(s.y, 1.0);
        if s.z > 0.0 && abs(d) < 1.0 {
            let flat = (1.0 - d * d) * s.z;
            lean = mix(lean, select(-1.42, 1.42, d + 0.1 * (v.tag.x - 0.5) > 0.0), min(flat * 1.5, 1.0));
            if s.z > 0.6 && abs(d) < 0.34 + 0.16 * v.tag.x {
                tall = min(tall, 1.0 - s.z);
            }
        }
    }
    let up = (v.position.xy - v.root.xy) * tall;
    let bend = -lean * (0.45 + 0.55 * clamp(up.y / 44.0, 0.0, 1.2));
    let at = v.root.xy + vec2<f32>(up.x * cos(bend) - up.y * sin(bend), up.x * sin(bend) + up.y * cos(bend));

    var out: Varying;
    out.position = mesh::mesh2d_position_local_to_clip(world, vec4<f32>(at, v.position.z, 1.0));
    // Bent stalks turn their pale side up, so the waves show as light that runs over the field.
    let shine = v.tag.y * (0.34 + 0.5 * clamp(lean * 1.4, 0.0, 1.0));
    out.color = v.color.rgb * (vec3<f32>(0.2) + wheat.sky.rgb * (0.3 + 0.5 * v.tag.y) + wheat.sun.rgb * shine);
    return out;
}

@fragment
fn fragment(in: Varying) -> @location(0) vec4<f32> {
    var color = vec4<f32>(in.color, 1.0);

@if(TONEMAP_IN_SHADER)
    color = tonemapping::tone_mapping(color, view.color_grading);
@if(SRGB_OUTPUT)
    color = vec4(linear_to_srgb(color.rgb), color.a);
@if(OKLAB_OUTPUT)
    color = vec4(linear_rgb_to_oklab(color.rgb), color.a);
    return color;
}
