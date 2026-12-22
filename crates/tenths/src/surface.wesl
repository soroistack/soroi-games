import bevy_pbr::render::{
    forward_io::{VertexOutput, FragmentOutput},
    mesh_view_bindings::view,
    pbr_fragment::pbr_input_from_standard_material,
    pbr_functions::{alpha_discard, apply_pbr_lighting, main_pass_post_lighting_processing},
};

// x wetness, y haze per metre.
@group(constants::MATERIAL_BIND_GROUP) @binding(100) var<uniform> look: vec4<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(101) var sky: texture_2d<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(102) var taps: sampler;
@group(constants::MATERIAL_BIND_GROUP) @binding(103) var detail: texture_2d_array<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(104) var tiles: sampler;

//#air

struct Detail {
    // Slope of the bumps in the world.
    slope: vec3<f32>,
    tone: f32,
    rough: f32,
};

// Looks up a surface from the sides it faces, so nothing needs unwrapping.
fn surface(layer: i32, p: vec3<f32>, n: vec3<f32>, scale: f32, dx: vec3<f32>, dy: vec3<f32>) -> Detail {
    var w = pow(abs(n), vec3<f32>(8.0));
    w = w / (w.x + w.y + w.z);
    var out: Detail;
    let q = p * scale;
    let gx = dx * scale;
    let gy = dy * scale;
    if w.y > 0.04 {
        let t = textureSampleGrad(detail, tiles, q.xz, layer, gx.xz, gy.xz);
        out.slope += vec3<f32>(t.r - 0.5, 0.0, t.g - 0.5) * w.y;
        out.tone += t.b * w.y;
        out.rough += t.a * w.y;
    }
    if w.x > 0.04 {
        let t = textureSampleGrad(detail, tiles, q.zy, layer, gx.zy, gy.zy);
        out.slope += vec3<f32>(0.0, t.g - 0.5, t.r - 0.5) * w.x;
        out.tone += t.b * w.x;
        out.rough += t.a * w.x;
    }
    if w.z > 0.04 {
        let t = textureSampleGrad(detail, tiles, q.xy, layer, gx.xy, gy.xy);
        out.slope += vec3<f32>(t.r - 0.5, t.g - 0.5, 0.0) * w.z;
        out.tone += t.b * w.z;
        out.rough += t.a * w.z;
    }
    return out;
}

@fragment
fn fragment(in: VertexOutput, @builtin(front_facing) is_front: bool) -> FragmentOutput {
    var pbr = pbr_input_from_standard_material(in, is_front);
    pbr.material.base_color = alpha_discard(pbr.material.flags, pbr.material.alpha_cutoff, pbr.material.base_color);
    let p = in.world_position.xyz;
    let n = pbr.N;
    let dx = dpdx(p);
    let dy = dpdy(p);
@if(VERTEX_COLORS)
    let kind = i32(round(in.color.a * 10.0));
@if(VERTEX_COLORS)
    let tint = in.color.rgb;
@if(!VERTEX_COLORS)
    let kind = 10;
@if(!VERTEX_COLORS)
    let tint = pbr.material.base_color.rgb;

    var colour = pbr.material.base_color.rgb;
    var rough = pbr.material.perceptual_roughness;
    var metal = pbr.material.metallic;
    var slope = vec3<f32>(0.0);
    let wide = textureSampleGrad(detail, tiles, p.xz * 0.013, 4, dx.xz * 0.013, dy.xz * 0.013);

    if kind <= 1 {
        // Asphalt, and paint on it that has worn off in places.
        let d = surface(0, p, n, 1.05, dx, dy);
        let close = textureSampleGrad(detail, tiles, p.xz * 0.061, 4, dx.xz * 0.061, dy.xz * 0.061);
        let across = abs(in.uv.x);
        let lane = exp(-pow((across - 2.0) / 0.75, 2.0));
        colour = tint * (0.45 + d.tone * 1.25) * (0.80 + wide.b * 0.40) * (1.0 - lane * 0.30);
        rough = 0.90 - d.rough * 0.16 - lane * 0.10;
        // Cracks filled with tar.
        let tar = close.a * smoothstep(0.68, 0.90, wide.b);
        colour = mix(colour, tint * 0.36, tar * 0.6);
        rough = mix(rough, 0.68, tar);
        slope = d.slope * 0.22 * (1.0 - tar * 0.7);
        if kind == 1 {
            let worn = smoothstep(0.16, 0.42, d.tone * 0.55 + close.b * 0.45 - lane * 0.10);
            colour = mix(colour * 0.35, tint * (0.80 + d.tone * 0.35), worn);
            rough = mix(rough, 0.58, worn);
            slope *= 1.0 - worn * 0.55;
        }
        // Water darkens the road, then stands in its low places.
        let flat_up = smoothstep(0.90, 0.99, n.y);
        let damp = look.x * mix(0.35, 1.0, smoothstep(0.30, 0.60, wide.b)) * flat_up;
        let pool = smoothstep(1.02, 1.16, look.x * 0.62 + (1.0 - close.b) * 0.55 + (0.5 - d.tone) * 0.10) * flat_up;
        colour *= 1.0 - damp * 0.45;
        rough = mix(rough, 0.36, damp * 0.85);
        colour *= 1.0 - pool * 0.45;
        rough = mix(rough, 0.07, pool);
        slope *= (1.0 - damp * 0.45) * (1.0 - pool);
    } else if kind == 2 {
        // Concrete with rain marks and a joint every few metres.
        let d = surface(1, p, n, 0.17, dx, dy);
        let run = textureSampleGrad(detail, tiles, vec2<f32>(p.x + p.z, p.y * 0.05) * 0.21, 4,
            vec2<f32>(dx.x + dx.z, dx.y * 0.05) * 0.21, vec2<f32>(dy.x + dy.z, dy.y * 0.05) * 0.21);
        let side = 1.0 - abs(n.y);
        colour = tint * (0.45 + d.tone * 1.1) * (0.85 + wide.b * 0.3) * (1.0 - side * smoothstep(0.45, 0.8, run.b) * 0.35);
        if in.uv.y > 0.0 {
            let joint = abs(fract(in.uv.y / 6.0) - 0.5) * 6.0;
            colour *= 1.0 - 0.55 * (1.0 - smoothstep(0.02, 0.07, joint));
        }
        // Dark and green where the sea reaches.
        let tide = 1.0 - smoothstep(0.7, 2.0, p.y + run.b);
        colour = mix(colour, vec3<f32>(0.035, 0.045, 0.030), tide * 0.85);
        rough = mix(0.82 + (d.rough - 0.5) * 0.2, 0.45, tide);
        slope = d.slope * 0.35;
    } else if kind == 4 {
        // Land: beach, limestone and grass, by height and steepness.
        let r = surface(2, p, n, 0.075, dx, dy);
        let g = surface(3, p, n, 0.16, dx, dy);
        let far = surface(2, p, n, 0.021, dx, dy);
        let layer = textureSampleGrad(detail, tiles, vec2<f32>(p.y * 0.045 + wide.b * 0.15, 0.3), 4,
            vec2<f32>(dx.y * 0.045, 0.0), vec2<f32>(dy.y * 0.045, 0.0)).b;
        var stone = mix(vec3<f32>(0.29, 0.25, 0.20), vec3<f32>(0.47, 0.43, 0.36), smoothstep(0.3, 0.7, layer));
        stone *= (0.35 + r.tone * 1.25) * (0.55 + far.tone * 0.9);
        var green = mix(vec3<f32>(0.055, 0.085, 0.022), vec3<f32>(0.13, 0.135, 0.045), wide.b);
        green = mix(green, vec3<f32>(0.035, 0.065, 0.022), smoothstep(0.5, 0.75, far.tone));
        green *= 0.45 + g.tone * 1.1;
        let sand = vec3<f32>(0.42, 0.35, 0.25) * (0.75 + g.tone * 0.4);
        let grown = smoothstep(0.70, 0.84, n.y + (r.tone - 0.5) * 0.30 + (wide.b - 0.5) * 0.15);
        colour = mix(stone, green, grown);
        slope = mix(r.slope * 2.2 + far.slope * 1.2, g.slope * 1.1, grown);
        let beach = (1.0 - smoothstep(1.0, 2.2, p.y + (wide.b - 0.5) * 2.0)) * smoothstep(0.75, 0.9, n.y);
        colour = mix(colour, sand, beach);
        rough = 0.92;
        // Wet up to where the waves reach.
        let soaked = 1.0 - smoothstep(0.35, 0.95, p.y + (r.tone - 0.5) * 0.7);
        colour *= 1.0 - soaked * 0.62;
        rough = mix(rough, 0.35, soaked);
    } else if kind == 5 {
        rough = 0.42;
        colour = tint * (0.9 + wide.b * 0.2);
    } else if kind == 6 {
        let d = surface(1, p, n, 0.6, dx, dy);
        metal = 0.9;
        rough = 0.30 + d.tone * 0.25;
    } else if kind == 7 {
        // Leaves: lit softly from all sides, and glowing a little against the sun.
        rough = 0.8;
        colour *= 0.75 + wide.b * 0.6;
    }

    pbr.material.base_color = vec4<f32>(colour, pbr.material.base_color.a);
    pbr.material.perceptual_roughness = clamp(rough, 0.05, 1.0);
    pbr.material.metallic = metal;
    slope -= n * dot(slope, n);
    // Bumps smaller than a pixel are gone from the picture already; this fades what is left.
    let dist = distance(view.world_position, p);
    pbr.N = normalize(n - slope * 2.0 * (1.0 / (1.0 + dist * 0.012)));
    // The sky does not reach under a bridge.
    pbr.diffuse_occlusion *= mix(0.42, 1.0, smoothstep(-0.9, 0.35, n.y));
    pbr.specular_occlusion *= mix(0.35, 1.0, smoothstep(-0.7, 0.3, n.y));

    var out: FragmentOutput;
    out.color = apply_pbr_lighting(pbr);
    out.color = vec4<f32>(haze(sky, taps, out.color.rgb, p - view.world_position, look.y), out.color.a);
    out.color = main_pass_post_lighting_processing(pbr, out.color);
    return out;
}
