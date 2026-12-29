import bevy_sprite_render::mesh2d::functions as mesh;

// Shapes of torn smoke, made in smoke.rs. r: how thick it is, gb: which way its surface faces, a: fine grain.
@group(constants::MATERIAL_BIND_GROUP) @binding(0) var shapes: texture_2d<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(1) var shapes_sampler: sampler;

struct Vertex {
    @builtin(instance_index) instance: u32,
    @location(0) position: vec3<f32>,
    // Which way its light comes from in the space of the shape, then how hot it is.
    @location(1) light: vec3<f32>,
    @location(2) uv: vec2<f32>,
    // Smoke thinner than x is gone. It is full from x + y on. z: how high it is over the ground.
    @location(3) torn: vec4<f32>,
    @location(4) color: vec4<f32>,
}

struct Varying {
    @builtin(position) position: vec4<f32>,
    @location(0) light: vec3<f32>,
    @location(1) uv: vec2<f32>,
    @location(2) torn: vec3<f32>,
    @location(3) color: vec4<f32>,
}

@vertex
fn vertex(v: Vertex) -> Varying {
    var out: Varying;
    let world = mesh::get_world_from_local(v.instance);
    out.position = mesh::mesh2d_position_local_to_clip(world, vec4<f32>(v.position, 1.0));
    out.light = v.light;
    out.uv = v.uv;
    out.torn = v.torn.xyz;
    out.color = v.color;
    return out;
}

@fragment
fn fragment(in: Varying) -> @location(0) vec4<f32> {
    // Soft smoke has wide folds only.
    let shape = textureSampleBias(shapes, shapes_sampler, in.uv, smoothstep(0.42, 0.62, in.torn.y) * 2.2);
    let body = smoothstep(in.torn.x, in.torn.x + in.torn.y, shape.r) * smoothstep(-7.0, 12.0, in.torn.z);
    let facing = shape.gb * 2.0 - 1.0;
    // Thick smoke keeps its own shade, thin edges let the light through.
    // Soft smoke has no hard relief.
    let lit = 0.78 + mix(0.85, 0.5, smoothstep(0.42, 0.62, in.torn.y)) * dot(facing, in.light.xy) + 0.35 * (shape.a - 0.5) + 0.22 * (1.0 - shape.r) * length(in.light.xy);
    let a = body * in.color.a;
    let rgb = in.color.rgb * max(lit, 0.22);

    // Fire burns in the folds and goes out from the edge in: white, yellow, orange, a last deep red.
    let heat = in.light.z;
    let temp = heat * (0.45 + 0.95 * shape.a) + (shape.r - 0.72) * min(heat, 1.0) * 0.9;
    var fire = mix(vec3(0.55, 0.05, 0.01), vec3(2.6, 0.62, 0.07), smoothstep(0.3, 0.52, temp));
    fire = mix(fire, vec3(6.0, 3.0, 0.8), smoothstep(0.6, 0.86, temp));
    fire = mix(fire, vec3(12.0, 9.5, 6.0), smoothstep(1.0, 1.35, temp));
    let burns = smoothstep(0.16, 0.3, temp) * body;
    return vec4<f32>(rgb * a * (1.0 - burns * 0.85) + fire * burns, max(a * (1.0 - 0.3 * burns), burns * 0.35));
}
