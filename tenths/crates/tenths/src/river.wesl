import bevy_pbr::render::{
    forward_io::VertexOutput,
    mesh_view_bindings::{globals, view},
};

@group(constants::MATERIAL_BIND_GROUP) @binding(0) var sky: texture_2d<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(1) var taps: sampler;
@group(constants::MATERIAL_BIND_GROUP) @binding(2) var clouds: texture_2d<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(3) var<uniform> sun: vec4<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(4) var<uniform> sun_dir: vec4<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(5) var detail: texture_2d_array<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(6) var tiles: sampler;
// Haze per metre, then which land it is.
@group(constants::MATERIAL_BIND_GROUP) @binding(7) var<uniform> look: vec4<f32>;

//#air

// Puffs of mist, or the smoke of a volcano. Green is luck, blue the fire below.
fn spume(what: vec4<f32>, uv: vec2<f32>, light: vec3<f32>, facing: f32, dist: f32) -> vec4<f32> {
    let t = globals.time * mix(1.0, 0.16, what.r);
    let q = uv * mix(0.13, 0.17, what.r) + what.g * vec2<f32>(3.7, 9.1);
    let a = textureSample(detail, tiles, q + vec2<f32>(0.010, -0.035) * t, 4).b;
    let b = textureSample(detail, tiles, q * 2.3 + vec2<f32>(-0.020, -0.060) * t, 4).b;
    let lump = a * 0.65 + b * 0.35;
    let body = 1.0 - smoothstep(0.25, 0.95, length(uv) + (0.5 - lump) * 0.9);
    // Nothing of the square may show at its sides.
    let inside = (1.0 - smoothstep(0.75, 1.0, abs(uv.x))) * (1.0 - smoothstep(0.75, 1.0, abs(uv.y)));
    let mist = body * inside * facing * smoothstep(1.0, 7.0, dist);
    if what.r > 0.1 {
        // Lit from above, dark in the folds.
        let round = clamp(0.45 + uv.y * 0.30 + (lump - 0.5) * 1.5, 0.12, 1.0);
        var smoke = mix(vec3<f32>(0.30, 0.28, 0.27), vec3<f32>(0.10, 0.092, 0.090), what.r) * light * round * 1.5;
        smoke += vec3<f32>(1.5, 0.27, 0.03) * what.b * smoothstep(0.3, -0.9, uv.y) * lump;
        return vec4<f32>(smoke, mist * 0.78);
    }
    return vec4<f32>(light * vec3<f32>(0.80, 0.86, 0.90), mist * 0.36);
}

@fragment
fn fragment(in: VertexOutput) -> @location(0) vec4<f32> {
    let to_eye = view.world_position - in.world_position.xyz;
    let dist = length(to_eye);
    let v = to_eye / dist;
    let t = globals.time;
    let land = i32(round(look.y));
    let up = air(sky, taps, vec3<f32>(0.0, 1.0, 0.0));
    let light = up * 0.9 + sun.rgb * max(sun_dir.y, 0.06) * 0.42;
@if(VERTEX_COLORS)
    let what = in.color;
@if(!VERTEX_COLORS)
    let what = vec4<f32>(0.0);
    let kind = i32(round(what.a));
    let x = in.uv.x;
    let y = in.uv.y;
    let edge = abs(x);
    let frozen = f32(land == 4);

    if kind == 2 {
        let facing = smoothstep(0.12, 0.55, abs(dot(normalize(in.world_normal), v)));
        let c = spume(what, in.uv, light, facing, dist);
        return vec4<f32>(haze(sky, taps, c.rgb, -to_eye, look.x), c.a);
    }

    if kind == 1 {
        // Green is how far down, blue the layer. Each set of streaks falls at its own speed.
        let shift = what.b * 0.37;
        let wide = textureSample(detail, tiles, vec2<f32>(x * 0.16 + shift, y * 0.016 - t * 0.17), 4).b;
        let thin = textureSample(detail, tiles, vec2<f32>(x * 0.55 + shift, y * 0.024 - t * 0.34 * (1.0 - frozen)), 4).b;
        let fine = textureSample(detail, tiles, vec2<f32>(x * 1.30 - shift, y * 0.055 - t * 0.71 * (1.0 - frozen)), 5).b;
        let streak = smoothstep(0.34, 0.68, wide * 0.35 + thin * 0.40 + fine * 0.30);
        // Clear where it bends over the edge, white soon after.
        let white = clamp(streak * 0.75 + smoothstep(0.0, 0.40, what.g) * 0.42, 0.0, 1.0);
        let torn = 1.0 - smoothstep(0.55, 0.98, edge + (0.5 - thin) * 0.85 + (0.5 - fine) * 0.25);
        // It breaks up into spray on its way.
        let gaps = mix(1.0, smoothstep(0.30, 0.58, wide * 0.5 + thin * 0.5), what.g * 0.55 + what.b * 0.25);
        let clear = mix(vec3<f32>(0.045, 0.16, 0.17), vec3<f32>(0.16, 0.34, 0.42), frozen);
        var colour = mix(clear, vec3<f32>(0.84, 0.91, 0.94), white) * light;
        // Sun that shines through from behind.
        colour += sun.rgb * pow(max(dot(-v, sun_dir.xyz), 0.0), 4.0) * 0.16 * streak;
        let alpha = torn * gaps * mix(0.55, 0.94, white) * mix(0.95, 0.70, what.b);
        return vec4<f32>(haze(sky, taps, colour, -to_eye, look.x), alpha);
    }

    // Pools move by themselves, streams along their bed.
    let still = step(0.5, what.b);
    let world = in.world_position.xz;
    let flow = vec2<f32>(x * 2.1, y);
    let q1 = mix(flow - vec2<f32>(0.0, t * 0.9), world + vec2<f32>(0.21, 0.13) * t, still);
    let q2 = mix(flow - vec2<f32>(t * 0.12, t * 1.7), world.yx + vec2<f32>(-0.11, 0.17) * t, still);
    let a = textureSample(detail, tiles, q1 / 5.3, 5);
    let b = textureSample(detail, tiles, q2.yx / 2.3, 5);
    // Waves that stand still behind stones.
    let stones = textureSample(detail, tiles, flow / 3.1, 5);
    let rush = what.r * (1.0 - still);

    // Which way the water runs, from how its length grows over the picture.
    let px = dpdx(in.world_position.xyz);
    let pz = dpdy(in.world_position.xyz);
    let grow = pz.zx * vec2<f32>(-1.0, 1.0) * dpdx(y) + px.zx * vec2<f32>(1.0, -1.0) * dpdy(y);
    let along = mix(grow / max(length(grow), 1e-6), vec2<f32>(0.0, 1.0), still);
    let across = vec2<f32>(along.y, -along.x);
    let near = exp(-dist * 0.035);
    let ripple = (a.rg - 0.5) * mix(0.10, 0.34, near) * mix(1.0, 0.45, still)
        + (b.gr - 0.5) * 0.30 * near * mix(1.0, 0.35, still)
        + (stones.rg - 0.5) * near * (0.12 + rush * 0.45) * (1.0 - still);
    let slope = across * ripple.x + along * ripple.y;
    let n = normalize(vec3<f32>(-slope.x, 1.0, -slope.y));

    var r = reflect(-v, n);
    r.y = abs(r.y) + 0.02;
    r = normalize(r);
    let cover = mix(cloud(clouds, taps, r, 2.0), vec4<f32>(0.0, 0.0, 0.0, 1.0), smoothstep(0.35, 0.9, sun.a));
    let mirrored = air(sky, taps, r) * cover.w + cover.rgb;
    let fresnel = (0.025 + 0.90 * pow(1.0 - max(dot(n, v), 0.0), 5.0)) * (1.0 - rush * 0.45);

    var tone = vec3<f32>(0.045, 0.100, 0.070);
    if land == 1 {
        tone = vec3<f32>(0.050, 0.215, 0.215);
    } else if land == 2 || land == 6 {
        tone = vec3<f32>(0.022, 0.300, 0.285);
    } else if land == 3 {
        tone = vec3<f32>(0.060, 0.075, 0.038);
    } else if land == 4 {
        tone = vec3<f32>(0.012, 0.034, 0.048);
    }
    let deep = max(what.g, 0.0);
    // Clear at the bank, its own colour where it is deep.
    let murk = 0.86 * (1.0 - exp(-deep * 2.6));
    let speck = a.b * 0.5 + b.b * 0.5;
    let patches = textureSample(detail, tiles, vec2<f32>(flow.x * 0.11, (y - t * 1.2) * 0.031), 4).b;
    let bank = smoothstep(0.66, 0.97, edge) * (1.0 - still * 0.55);
    let churn = still * what.r;
    let foam = clamp(
        smoothstep(0.56, 0.74, speck * 0.75 + bank * 0.26 + rush * 0.30 + churn * 0.42)
        + smoothstep(0.62, 0.78, patches * 0.7 + stones.b * 0.35) * (1.0 - still) * (0.25 + rush * 0.75), 0.0, 1.0);

    let shown = 1.0 - (1.0 - murk) * (1.0 - fresnel);
    var colour = mix(tone * light * 1.35 * murk, mirrored, fresnel) / max(shown, 0.02);
    let h = normalize(v + sun_dir.xyz);
    let glint = pow(max(dot(n, h), 0.0), 380.0) * 6.0;
    colour += sun.rgb * glint * smoothstep(-0.02, 0.05, sun_dir.y);
    var alpha = clamp(shown + glint * 0.5, 0.0, 1.0);
    colour = mix(colour, light * 0.88, foam * 0.85);
    alpha = mix(alpha, 0.92, foam * 0.85);

    if frozen > 0.5 {
        // Ice grows in from the banks and leaves a dark lane where the water runs.
        let floe = textureSample(detail, tiles, world / 11.0, 4).b;
        let ice = smoothstep(0.50, 0.56, edge + (floe - 0.5) * 0.9 + still * 0.22 - rush * 0.35);
        let crack = 1.0 - smoothstep(0.0, 0.03, abs(floe - 0.5));
        let frost = mix(vec3<f32>(0.34, 0.50, 0.60), vec3<f32>(0.70, 0.78, 0.86), smoothstep(0.4, 0.7, floe + bank * 0.3)) * (1.0 - crack * 0.35);
        colour = mix(colour, mix(frost * light, mirrored, fresnel * 0.5), ice);
        alpha = mix(alpha, 0.93, ice);
    }

    // A ragged line of water, not a cut.
    alpha *= 1.0 - smoothstep(0.86, 1.0, edge + (speck - 0.5) * 0.16);
    return vec4<f32>(haze(sky, taps, colour, -to_eye, look.x), alpha);
}
