import bevy_pbr::render::{
    forward_io::VertexOutput,
    mesh_view_bindings::{globals, lights, view},
    shadows::fetch_directional_shadow,
};

@group(constants::MATERIAL_BIND_GROUP) @binding(0) var sky: texture_2d<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(1) var taps: sampler;
@group(constants::MATERIAL_BIND_GROUP) @binding(2) var clouds: texture_2d<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(3) var<uniform> sun: vec4<f32>;
// Towards the sun. In w what it is: 0 water, 1 lava, 2 clouds.
@group(constants::MATERIAL_BIND_GROUP) @binding(4) var<uniform> sun_dir: vec4<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(5) var<uniform> deep: vec4<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(6) var<uniform> shallow: vec4<f32>;
// Where the depth picture lies: corner and size in metres. Then haze per metre.
@group(constants::MATERIAL_BIND_GROUP) @binding(7) var<uniform> chart_at: vec4<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(8) var detail: texture_2d_array<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(9) var tiles: sampler;
// 1 on the shore, 0 where the water is deep.
@group(constants::MATERIAL_BIND_GROUP) @binding(10) var chart: texture_2d<f32>;

//#air

fn wave(p: vec2<f32>, size: f32, drift: vec2<f32>, dx: vec2<f32>, dy: vec2<f32>) -> vec4<f32> {
    let t = textureSampleGrad(detail, tiles, (p + drift * globals.time) / size, 5, dx / size, dy / size);
    return vec4<f32>(t.rg - 0.5, t.b, 0.0);
}

// Rafts of black crust that drift, with fire in the cracks between them.
fn lava(p: vec2<f32>, shore: f32, dist: f32) -> vec3<f32> {
    let t = globals.time;
    let push = textureSample(detail, tiles, (p + vec2<f32>(t * 0.8, 0.0)) / 90.0, 4).rg - 0.5;
    let q = p + push * 7.0 + vec2<f32>(t * 0.45, t * 0.22);
    let a = textureSample(detail, tiles, q / 47.0, 4).b;
    let b = textureSample(detail, tiles, q.yx / 19.0, 4).b;
    let c = textureSample(detail, tiles, q / 7.0, 2).b;
    let seam = min(abs(a - 0.5) * 5.0, abs(b - 0.5) * 7.0 + 0.10);
    let close = exp(-dist * 0.004);
    let crack = 1.0 - smoothstep(0.02, 0.15 + shore * 0.22, seam + (c - 0.5) * 0.10);
    let pulse = 0.75 + 0.25 * sin(t * 0.9 + a * 30.0);
    // Open pools here and there, and always along the shore.
    let pool = smoothstep(0.60, 0.78, a * 0.55 + b * 0.35 + shore * 0.45);
    let heat = clamp(crack * mix(0.55, 1.0, close) + pool * (0.45 + c * 0.6), 0.0, 1.3) * pulse;
    let crust = vec3<f32>(0.020, 0.013, 0.012) * (0.5 + c);
    return crust + vec3<f32>(3.6, 0.52, 0.045) * heat + vec3<f32>(1.6, 1.0, 0.20) * pow(min(heat, 1.0), 4.0);
}

@fragment
fn fragment(in: VertexOutput) -> @location(0) vec4<f32> {
    let p = in.world_position.xz;
    let to_eye = view.world_position - in.world_position.xyz;
    let dist = length(to_eye);
    let v = to_eye / dist;
    if sun_dir.w > 1.5 {
        let foot = sqrt(length(dpdx(p)) * length(dpdy(p)));
        let white = overcast(sky, taps, detail, tiles, p, v, sun.rgb, sun_dir.xyz, globals.time, foot);
        return vec4<f32>(haze(sky, taps, white, -to_eye, chart_at.w * 0.55), 1.0);
    }
    if sun_dir.w > 0.5 {
        let place = (p - chart_at.xy) / chart_at.z;
        let shore = textureSampleLevel(chart, taps, place, 0.0).r;
        return vec4<f32>(haze(sky, taps, lava(p, shore, dist), -to_eye, chart_at.w), 1.0);
    }

    let dx = dpdx(p);
    let dy = dpdy(p);
    // Gusts: wide places where the water is rough beside others where it lies calm.
    let four = textureSampleLevel(detail, tiles, (p + globals.time * vec2<f32>(4.0, 2.0)) / 1700.0, 4, 1.0);
    let gust = 0.62 + 0.76 * smoothstep(0.30, 0.70, four.b * 0.6 + four.g * 0.4);
    let a = wave(p, 190.0, vec2<f32>(3.2, 1.4), dx, dy);
    let b = wave(p.yx, 67.0, vec2<f32>(1.1, 2.3), dx.yx, dy.yx);
    // The small waves are only looked up where they are larger than a pixel.
    var c = vec4<f32>(0.0, 0.0, 0.5, 0.0);
    var d = c;
    if dist < 900.0 { c = mix(c, wave(p, 23.0, vec2<f32>(-1.3, 1.2), dx, dy), smoothstep(900.0, 600.0, dist)); }
    if dist < 320.0 { d = mix(d, wave(p.yx, 7.3, vec2<f32>(0.9, -0.7), dx.yx, dy.yx), smoothstep(320.0, 200.0, dist)); }
    let near = exp(-dist * 0.010);
    var slope = gust * (a.xy * 0.34 + b.yx * 0.34 + c.xy * 0.30 * exp(-dist * 0.0030) + d.yx * 0.26 * near);
    let n = normalize(vec3<f32>(-slope.x, 1.0, -slope.y));

    // How far below the surface the ground is, near land.
    let uv = (p - chart_at.xy) / chart_at.z;
    var shore = textureSampleLevel(chart, taps, uv, 0.0).r;
    shore *= f32(all(uv > vec2<f32>(0.0)) && all(uv < vec2<f32>(1.0)));

    let view_z = dot(vec4<f32>(
        view.view_from_world[0].z,
        view.view_from_world[1].z,
        view.view_from_world[2].z,
        view.view_from_world[3].z
    ), in.world_position);
    var lit = 1.0;
    if -view_z < 130.0 && sun_dir.y > 0.0 {
        lit = fetch_directional_shadow(0u, in.world_position, vec3<f32>(0.0, 1.0, 0.0), view_z, in.position.xy);
        lit = mix(lit, 1.0, smoothstep(100.0, 130.0, -view_z));
    }

    let up = air(sky, taps, vec3<f32>(0.0, 1.0, 0.0));
    let light = up * 0.9 + sun.rgb * max(sun_dir.y, 0.06) * 0.42 * mix(0.35, 1.0, lit);
    let crest = a.z * 0.45 + b.z * 0.35 + c.z * 0.20;
    var body = mix(deep.rgb, shallow.rgb, smoothstep(0.40, 0.85, crest) * 0.35 + smoothstep(0.25, 0.95, shore) * 0.85);
    // Sun that shines through the tops of the waves.
    let through = pow(max(dot(-v, normalize(sun_dir.xyz + n * 0.35)), 0.0), 3.0) * smoothstep(0.45, 0.9, crest);
    body = body * light * 1.6 + shallow.rgb * sun.rgb * through * 0.5 * lit;

    var r = reflect(-v, n);
    r.y = sqrt(r.y * r.y + 0.008);
    r = normalize(r);
    let blur = clamp(dist * 0.004, 2.5, 5.0);
    // Under a lid of clouds the sky itself holds their light.
    let cover = mix(cloud(clouds, taps, r, blur), vec4<f32>(0.0, 0.0, 0.0, 1.0), smoothstep(0.35, 0.9, sun.a));
    // The small ripples blur what the water mirrors.
    let mirrored = mix(air(sky, taps, r) * cover.w + cover.rgb, up, 0.30);
    let facing = max(dot(n, v), 0.0);
    // Rough water far away never shows a perfect mirror.
    let fresnel = 0.02 + 0.98 * pow(1.0 - facing, 5.0) * mix(1.0, 0.62, clamp(dist / 900.0, 0.0, 1.0));
    var colour = mix(body, mirrored, fresnel);

    // The path of the sun on the water: many small mirrors, wider the further away.
    let h = normalize(v + sun_dir.xyz);
    let spread = mix(0.010, 0.030, clamp(dist / 700.0, 0.0, 1.0));
    let off = 1.0 - dot(n, h) * dot(n, h);
    let twinkle = mix(0.12, 1.8, smoothstep(0.52, 0.80, c.z * 0.5 + d.z * 0.5));
    let glint = exp(-off / spread) / spread * mix(0.45, twinkle, exp(-dist * 0.0035));
    let bend = 0.02 + 0.98 * pow(1.0 - max(dot(h, v), 0.0), 5.0);
    colour += sun.rgb * min(glint * bend * 0.14, 3.5) * lit * smoothstep(-0.02, 0.05, sun_dir.y);

    // Foam: on steep crests, and rolling in lines onto the shore.
    let speck = c.z * 0.5 + d.z * 0.5;
    let caps = gust * smoothstep(0.70, 0.86, crest + (speck - 0.5) * 0.35) * near;
    let roll = sin(shore * 34.0 + globals.time * 1.1 + b.z * 5.0) * 0.5 + 0.5;
    let surf = smoothstep(0.55, 0.98, shore) * smoothstep(0.35, 0.9, roll * 0.6 + speck * 0.6)
        + smoothstep(0.90, 0.99, shore) * smoothstep(0.30, 0.55, speck);
    colour = mix(colour, light * 0.85 * (0.6 + speck * 0.5), clamp(caps * 0.6 + surf, 0.0, 0.92));

    return vec4<f32>(haze(sky, taps, colour, -to_eye, chart_at.w), 1.0);
}
