import bevy_pbr::render::{
    forward_io::{VertexOutput, FragmentOutput},
    mesh_types::MESH_FLAGS_SHADOW_RECEIVER_BIT,
    mesh_view_bindings::{globals, lights, view},
    pbr_fragment::pbr_input_from_standard_material,
    pbr_functions::{alpha_discard, apply_pbr_lighting, main_pass_post_lighting_processing},
};
@if(VISIBILITY_RANGE_DITHER) import bevy_pbr::render::pbr_functions::visibility_range_dither;

// x wetness, y haze per metre, z which land it is, w how bright lamps look.
@group(constants::MATERIAL_BIND_GROUP) @binding(100) var<uniform> look: vec4<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(101) var sky: texture_2d<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(102) var taps: sampler;
@group(constants::MATERIAL_BIND_GROUP) @binding(103) var detail: texture_2d_array<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(104) var tiles: sampler;

struct Weathering {
    // Film, puddles, how dry the line is, snow.
    road: vec4<f32>,
    // Rain, falling snow, gloom, how bright the lamps are.
    fall: vec4<f32>,
    beam: vec4<f32>,
    wind: vec4<f32>,
    cars: array<vec4<f32>, 12>,
    lamps: array<vec4<f32>, 8>,
};
@group(constants::MATERIAL_BIND_GROUP) @binding(106) var<uniform> now: Weathering;
@group(constants::MATERIAL_BIND_GROUP) @binding(107) var puddles: texture_2d<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(108) var smooth_: sampler;

//#air

fn luck(p: vec2<f32>) -> vec3<f32> {
    let q = fract(vec3<f32>(p.xyx) * vec3<f32>(0.1031, 0.1030, 0.0973));
    let r = q + dot(q, q.yxz + 33.33);
    return fract((r.xxy + r.yzz) * r.zyx);
}

// Four soft pictures in one: wide patches in blue, thin lines in alpha, other patches in red and small ones in green.
// They are never sharp, so the cheap sampler reads them.
fn field(p: vec2<f32>, dx: vec2<f32>, dy: vec2<f32>, size: f32) -> vec4<f32> {
    return textureSampleGrad(detail, smooth_, p * size, 4, dx * size, dy * size);
}

// Rings that raindrops leave on water: the slope in xy, and in z the white of the splash itself.
fn rings(p: vec2<f32>, rain: f32) -> vec3<f32> {
    var out = vec3<f32>(0.0);
    for (var i = 0; i < 2; i++) {
        let q = p * (3.4 + f32(i) * 1.7) + f32(i) * 17.3;
        let cell = floor(q);
        let t = globals.time * 1.7 + luck(cell).x * 9.0;
        let l = luck(cell + floor(t) * 7.31);
        if l.z > rain * 1.15 { continue; }
        let d = fract(q) - 0.5 - (l.xy - 0.5) * 0.5;
        let r = length(d);
        let age = fract(t);
        let wave = sin((r - age * 0.36) * 38.0) * exp(-pow((r - age * 0.36) * 11.0, 2.0));
        out += vec3<f32>(d / max(r, 0.01) * wave * (1.0 - age) * (1.0 - age) * smoothstep(0.5, 0.30, r), 0.0);
        out.z += (1.0 - smoothstep(0.02, 0.09, r)) * exp(-age * 11.0);
    }
    return out;
}

// Two lamps at the nose with a flat upper edge: wide at the car, reaching far along the road, dark above.
fn headlight(i: i32, p: vec3<f32>, n: vec3<f32>) -> f32 {
    let car = now.cars[i * 3];
    if car.w <= 0.0 { return 0.0; }
    let ahead = now.cars[i * 3 + 1].xyz;
    let up = now.cars[i * 3 + 2].xyz;
    let d = p - car.xyz - ahead * 1.9 - up * 0.12;
    let z = dot(d, ahead);
    if z < 0.15 || z > 190.0 { return 0.0; }
    let x = dot(d, cross(ahead, up));
    let y = dot(d, up) / z;
    var sum = 0.0;
    // Where the road climbs ahead, the lamps turn up with it, or a bank would stay black.
    let above = 0.045 + 0.42 * smoothstep(0.55, 0.90, dot(n, up)) * smoothstep(0.55, 0.05, y);
    for (var s = -1.0; s < 2.0; s += 2.0) {
        let a = (x - s * 0.62) / z;
        // The outer side of the road is lit a little higher.
        let edge = smoothstep(0.016, -0.014, y - clamp(a, 0.0, 0.25) * 0.10);
        let wide = 0.36 * exp(-a * a / 0.60) + 0.80 * exp(-a * a / 0.045);
        sum += wide * mix(above, 1.0, edge);
    }
    let near = smoothstep(0.0, 16.0, z + 3.0);
    let far = near / (1.0 + pow(z / 44.0, 2.0)) * smoothstep(190.0, 80.0, z);
    let to = normalize(-d);
    // Far away the light only grazes the road, and an even share of it would lie there like milk.
    let even = mix(0.30, 0.07, smoothstep(22.0, 110.0, z));
    return sum * far * (even + (1.0 - even) * max(dot(n, to), 0.0)) * step(-0.05, dot(n, to)) * car.w;
}

// The red of the tail lamps on whatever is behind the car, so it follows every slope.
fn tail_lamps(i: i32, p: vec3<f32>, n: vec3<f32>) -> f32 {
    let bright = now.cars[i * 3 + 1].w;
    if bright <= 0.0 { return 0.0; }
    let ahead = now.cars[i * 3 + 1].xyz;
    let to = now.cars[i * 3].xyz - ahead * 2.0 + now.cars[i * 3 + 2].xyz * 0.35 - p;
    let far = length(to);
    if far > 9.0 { return 0.0; }
    let faces = max(dot(n, to) / max(far, 0.01) * 0.85 + 0.15, 0.0);
    return bright * 1.3 * faces * smoothstep(-0.1, 0.9, dot(to, ahead)) * smoothstep(9.0, 3.0, far) / (1.0 + far * far * 0.35);
}

fn street(i: i32, p: vec3<f32>, n: vec3<f32>, v: vec3<f32>, wet: f32, rough: f32) -> vec2<f32> {
    let lamp = now.lamps[i];
    if lamp.w <= 0.0 { return vec2<f32>(0.0); }
    let to = lamp.xyz - p;
    let far = length(to);
    if far > 42.0 { return vec2<f32>(0.0); }
    let l = to / far;
    let cone = smoothstep(0.12, 0.85, l.y);
    let lit = max(dot(n, l), 0.0) * cone * 58.0 / (far * far + 14.0) * smoothstep(42.0, 26.0, far);
    if wet < 0.01 { return vec2<f32>(lit, 0.0) * lamp.w; }
    let glint = pow(max(dot(reflect(-v, n), l), 0.0), mix(18.0, 260.0, 1.0 - clamp(rough * 2.2, 0.0, 1.0))) * cone * wet;
    return vec2<f32>(lit, glint) * lamp.w;
}

struct Detail {
    // Slope of the bumps in the world.
    slope: vec3<f32>,
    tone: f32,
    rough: f32,
};

// Looks up a surface from the sides it faces, so nothing needs unwrapping.
fn surface(layer: i32, p: vec3<f32>, n: vec3<f32>, scale: f32, dx: vec3<f32>, dy: vec3<f32>) -> Detail {
    var w = pow(abs(n), vec3<f32>(8.0));
    // Mostly one side is enough.
    w = max(w / (w.x + w.y + w.z) - 0.12, vec3<f32>(0.0));
    w = w / (w.x + w.y + w.z);
    var out: Detail;
    let q = p * scale;
    let gx = dx * scale;
    let gy = dy * scale;
    if w.y > 0.0 {
        let t = textureSampleGrad(detail, tiles, q.xz, layer, gx.xz, gy.xz);
        out.slope += vec3<f32>(t.r - 0.5, 0.0, t.g - 0.5) * w.y;
        out.tone += t.b * w.y;
        out.rough += t.a * w.y;
    }
    if w.x > 0.0 {
        let t = textureSampleGrad(detail, tiles, q.zy, layer, gx.zy, gy.zy);
        out.slope += vec3<f32>(0.0, t.g - 0.5, t.r - 0.5) * w.x;
        out.tone += t.b * w.x;
        out.rough += t.a * w.x;
    }
    if w.z > 0.0 {
        let t = textureSampleGrad(detail, tiles, q.xy, layer, gx.xy, gy.xy);
        out.slope += vec3<f32>(t.r - 0.5, t.g - 0.5, 0.0) * w.z;
        out.tone += t.b * w.z;
        out.rough += t.a * w.z;
    }
    return out;
}

// Cracks: bright where two folds of noise meet.
fn cracks(p: vec2<f32>, dx: vec2<f32>, dy: vec2<f32>, size: f32) -> f32 {
    let a = textureSampleGrad(detail, tiles, p * size, 4, dx * size, dy * size);
    let b = textureSampleGrad(detail, tiles, p.yx * size * 2.3, 4, dx.yx * size * 2.3, dy.yx * size * 2.3);
    let thin = min(abs(a.b - 0.5) * 7.0, abs(b.b - 0.5) * 9.0 + 0.08);
    return 1.0 - smoothstep(0.02, 0.16, thin);
}

// The land has its own program for every kind of land: one for everything would make each pixel five times as slow.
@if(LAND_0) const LAND: i32 = 0;
@if(LAND_1) const LAND: i32 = 1;
@if(LAND_2) const LAND: i32 = 2;
@if(LAND_3) const LAND: i32 = 3;
@if(LAND_4) const LAND: i32 = 4;
@if(LAND_5) const LAND: i32 = 5;
@if(LAND_6) const LAND: i32 = 6;
@if(LAND_7) const LAND: i32 = 7;
@if(LAND_8) const LAND: i32 = 8;
@if(LAND_9) const LAND: i32 = 9;
@if(LAND_10) const LAND: i32 = 10;
@if(LAND_11) const LAND: i32 = 11;
@if(LAND_12) const LAND: i32 = 12;
@if(LAND_13) const LAND: i32 = 13;
@if(LAND_14) const LAND: i32 = 14;
@if(LAND_15) const LAND: i32 = 15;

// How short the grass is. Red under zero marks it.
fn short(mark: f32) -> f32 { return 1.0 - smoothstep(-0.75, -0.30, mark); }

// Lanes of a mower, light and dark.
fn trimmed(p: vec3<f32>, green: vec3<f32>, tone: f32) -> vec3<f32> {
    let lane = smoothstep(-0.12, 0.12, sin((p.x * 0.8 + p.z * 0.6) * 1.35));
    return green * (0.72 + tone * 0.55) * (0.88 + lane * 0.42);
}
//#soil

@fragment
fn fragment(in: VertexOutput, @builtin(front_facing) is_front: bool) -> FragmentOutput {
@if(VISIBILITY_RANGE_DITHER)
    visibility_range_dither(in.position, in.visibility_range_dither);
    var pbr = pbr_input_from_standard_material(in, is_front);
    pbr.material.base_color = alpha_discard(pbr.material.flags, pbr.material.alpha_cutoff, pbr.material.base_color);
    let p = in.world_position.xyz;
    let n = pbr.N;
    let dx = dpdx(p);
    let dy = dpdy(p);
    let ux = dpdx(in.uv);
    let uy = dpdy(in.uv);
@if(SOIL)
    let kind = 4;
@if(VERTEX_COLORS && !SOIL)
    let kind = i32(round(in.color.a * 10.0));
@if(VERTEX_COLORS)
    let tint = in.color.rgb;
@if(!VERTEX_COLORS && !SOIL)
    let kind = 10;
@if(!VERTEX_COLORS)
    let tint = pbr.material.base_color.rgb;

    var colour = pbr.material.base_color.rgb;
    var rough = pbr.material.perceptual_roughness;
    var metal = pbr.material.metallic;
    var slope = vec3<f32>(0.0);
    let wide = field(p.xz, dx.xz, dy.xz, 0.013);
    let to_eye = normalize(view.world_position - p);
    var burns = vec3<f32>(0.0);
    // How much of the sky a crown or a crack takes away.
    var shut = 0.0;
    // Water on it, as a film and in puddles.
    var film = 0.0;
    var pool = 0.0;
    // What it mirrors of what stands right over it.
    var bare = 0.02;
    let volcano = look.z > 7.5 && look.z < 8.5;

@if(!SOIL)
    // The floor of an open field: no puddles lie there and nobody knows its edges.
    let open_field = kind >= 26 && kind <= 29;
@if(!SOIL)
    if kind <= 1 || kind == 12 || kind == 22 || open_field {
        // Asphalt, and paint on it that has worn off in places.
        let close = field(p.xz, dx.xz, dy.xz, 0.061);
        let away = distance(view.world_position, p);
        // Dips, the line of the tyres, and how near the land comes to the edge.
        let place = vec2<f32>(in.uv.x / 32.0 + 0.5, in.uv.y / f32(textureDimensions(puddles).y));
        var ground = textureSampleLevel(puddles, smooth_, place, 0.0).rgb;
        if open_field { ground = vec3<f32>(0.0); }
        // The grain moves about with the wide patches, so its small picture never shows.
        let d = surface(0, p + vec3<f32>(wide.r - 0.5, 0.0, wide.b - 0.5) * 2.0, n, 1.05, dx, dy);
        // Rubber where everybody drives, in streaks that run the way you go.
        let long = vec2<f32>(0.24, 0.015);
        let streak = textureSampleGrad(detail, smooth_, in.uv * long, 4, ux * long, uy * long);
        let off_lane = (abs(in.uv.x) - 2.0) / 0.75;
        let lane = exp(-off_lane * off_lane) * select(1.0, 0.0, kind == 27 || kind == 28);
        let rubber = clamp((ground.g * 0.85 + lane * 0.30) * (0.45 + streak.b * 1.10) + smoothstep(0.62, 0.85, streak.g) * 0.16, 0.0, 1.0);
        colour = tint * (0.48 + d.tone * 1.18) * (0.80 + wide.b * 0.26 + streak.r * 0.14) * (1.0 - rubber * 0.40);
        // Dry tar stays dull when the sun stands low ahead, else the road is white where you look for it.
        rough = 0.94 - d.rough * 0.10 - rubber * 0.10;
        pbr.material.reflectance *= 0.45;
        // Cracks filled with tar.
        var tar = close.a * smoothstep(0.64, 0.86, wide.b);
        if kind == 0 || kind == 26 {
            // Squares that were mended, and a joint every 24 metres.
            let soft = 0.02 + away * 0.0016;
            let size = vec2<f32>(4.7, 19.0);
            let lot = in.uv / size + vec2<f32>(0.5, 0.0);
            let l = luck(floor(lot));
            let q = abs(fract(lot) - 0.5) * size - vec2<f32>(0.6 + l.x * 0.9, 1.4 + l.y * 4.0) + (close.g - 0.5) * 0.25;
            let gap = max(q.x, q.y);
            let there = step(0.86, l.z);
            let mended = there * (1.0 - smoothstep(-soft, soft, gap));
            let joint = abs(fract(in.uv.y / 24.0) - 0.5) * 24.0;
            let seam = 1.0 - smoothstep(0.03, 0.06 + soft, joint);
            colour *= 1.0 - mended * (0.08 + l.x * 0.14) * exp(-away * 0.010);
            tar = max(tar, seam * exp(-away * 0.020));
        }
        if kind == 27 {
            // Slabs of concrete, each cast on another day, with oil on some.
            let lot = in.uv / 6.0;
            let l = luck(floor(lot) + 3.0);
            let q = abs(fract(lot) - 0.5) * 6.0;
            let seam = 1.0 - smoothstep(0.03, 0.07 + away * 0.0018, 3.0 - max(q.x, q.y));
            let oil = smoothstep(0.62, 0.80, close.g * 0.7 + l.y * 0.3);
            colour *= (0.86 + l.x * 0.26) * (1.0 - oil * 0.30);
            tar = max(tar * 0.5, seam * exp(-away * 0.010));
        }
        if kind == 28 {
            // Stones in rows, and darker bands that cut the square into fields.
            let row = floor(in.uv.y / 0.42);
            let lot = vec2<f32>(in.uv.x / 0.74 + 0.5 * fract(row * 0.5) * 2.0, in.uv.y / 0.42);
            let l = luck(floor(lot) + 11.0);
            let q = abs(fract(lot) - 0.5) * vec2<f32>(0.74, 0.42);
            let near = exp(-away * 0.045);
            let seam = (1.0 - smoothstep(0.008, 0.030 + away * 0.0020, min(0.37 - q.x, 0.21 - q.y))) * near;
            let band = abs(fract(in.uv / 9.0) - 0.5) * 9.0;
            let dark = 1.0 - smoothstep(0.30, 0.34 + away * 0.0020, 4.5 - max(band.x, band.y));
            colour *= (1.0 + (l.x - 0.5) * 0.34 * near) * (1.0 - dark * 0.42) * (1.0 - seam * 0.55);
            tar *= 0.3;
        }
        colour = mix(colour, tint * 0.36, tar * 0.6);
        rough = mix(rough, 0.78, tar);
        slope = d.slope * 0.22 * (1.0 - tar * 0.7);
        if kind == 1 || kind == 22 || kind == 29 {
            if kind == 22 {
                let way = (in.uv.y + abs(in.uv.x) * 0.75) / 5.2;
                let soft = clamp(fwidth(way) * 1.2, 0.004, 0.3);
                let arrow = smoothstep(0.5 - soft, 0.5 + soft, abs(fract(way) - 0.5) * 2.0);
                colour = mix(vec3<f32>(0.030), vec3<f32>(0.74, 0.42, 0.028), arrow) * (0.72 + d.tone * 0.5);
            }
            let worn = smoothstep(0.16, 0.42, d.tone * 0.55 + close.b * 0.45 - rubber * 0.12);
            colour = select(mix(colour * 0.35, tint * (0.80 + d.tone * 0.35), worn), mix(vec3<f32>(0.05), colour, 0.45 + worn * 0.55), kind == 22);
            rough = mix(rough, 0.58, worn);
            slope *= 1.0 - worn * 0.55;
        }
        // The land creeps over the edge, so the road does not end in a line.
        let dust = smoothstep(0.30, 0.72, ground.b * 1.05 + (close.g - 0.5) * 0.55 + (d.tone - 0.5) * 0.35 + (streak.b - 0.5) * 0.30)
            * smoothstep(0.02, 0.20, ground.b) * (1.0 - rubber * 0.6);
        colour = mix(colour, trodden(i32(round(look.z))) * (0.52 + d.tone * 0.92), dust * 0.85);
        rough = mix(rough, 0.94, dust);
        // Water darkens the road, then stands in its dips. Tyres dry their line first.
        let flat_up = smoothstep(0.80, 0.97, n.y);
        let open = smoothstep(-0.1, 0.4, n.y);
        let gone = now.road.z * clamp(ground.g * (0.72 + d.tone * 0.5), 0.0, 1.0);
        let thin = now.road.x * mix(mix(0.55, 1.0, now.road.x), 1.0, smoothstep(0.30, 0.60, wide.b)) * (1.0 - 0.94 * gone);
        film = max(thin, f32(kind == 12)) * open;
        let dip = ground.r + (0.5 - close.b) * 0.16 + (0.5 - d.tone) * 0.05;
        pool = smoothstep(0.0, 0.10, dip - (1.0 - 0.55 * now.road.y)) * (1.0 - 0.5 * gone) * step(0.01, now.road.y);
        pool = max(pool, f32(kind == 12) * smoothstep(1.02, 1.16, 0.74 + (1.0 - close.b) * 0.55 + (0.5 - d.tone) * 0.10)) * flat_up;
        colour *= mix(1.0, 0.50, film);
        rough = mix(rough, 0.24 + d.tone * 0.10, film * 0.92);
        colour *= 1.0 - pool * 0.50;
        rough = mix(rough, 0.05, pool);
        slope *= (1.0 - film * 0.62) * (1.0 - pool);
        if now.fall.x > 0.02 && film > 0.05 {
            let near = smoothstep(22.0, 7.0, distance(view.world_position, p));
            if near > 0.0 {
                let ring = rings(p.xz, now.fall.x);
                slope += vec3<f32>(ring.x, 0.0, ring.y) * (0.05 * film + 0.17 * pool) * near;
                burns += vec3<f32>(ring.z * near * 0.16 * film) * (0.25 + 0.75 * air(sky, taps, vec3<f32>(0.0, 1.0, 0.0)));
            }
        }
        // Snow stays between the tracks.
        let lies = now.road.w * (1.0 - 0.85 * gone) * open;
        if lies > 0.0 {
            let on = smoothstep(0.0, 0.30, lies * 1.18 - (1.0 - close.b) * 0.55 - (1.0 - d.tone) * 0.35 + 0.02);
            colour = mix(colour, vec3<f32>(0.66, 0.71, 0.78) * (0.80 + d.tone * 0.3), on * 0.92);
            rough = mix(rough, 0.86, on);
        }
    } else if kind == 11 {
        // Ice: a hard shine on top, cracks at three depths under it, and snow that the wind left.
        let q = p.xz;
        let into = to_eye.xz / max(to_eye.y, 0.25);
        let top = cracks(q, dx.xz, dy.xz, 0.021);
        let mid = cracks(q - into * 0.35 + 7.0, dx.xz, dy.xz, 0.034);
        let deep = field(q - into * 0.9, dx.xz, dy.xz, 0.045);
        let low = 1.0 - smoothstep(0.02, 0.16, abs(deep.r - 0.5) * 7.0);
        let cloudy = deep.b;
        colour = mix(vec3<f32>(0.010, 0.060, 0.095), vec3<f32>(0.045, 0.20, 0.25), smoothstep(0.3, 0.75, cloudy));
        colour += vec3<f32>(0.10, 0.26, 0.30) * low * 0.35 + vec3<f32>(0.22, 0.42, 0.46) * mid * 0.5;
        colour = mix(colour, vec3<f32>(0.62, 0.76, 0.82), top * 0.55);
        let d = surface(3, p, n, 0.30, dx, dy);
        let edge = smoothstep(0.62, 1.0, abs(in.uv.x) / (tint.r * 20.0));
        let drift = smoothstep(0.60, 0.74, wide.b * 0.55 + d.tone * 0.35 + edge * 0.32);
        colour = mix(colour, vec3<f32>(0.70, 0.76, 0.84) * (0.8 + d.tone * 0.3), drift);
        // Blades and tyres have made it dull in fine lines.
        let long = vec2<f32>(0.9, 0.012);
        let worn = textureSampleGrad(detail, smooth_, in.uv * long, 4, ux * long, uy * long).b;
        rough = mix(0.045 + worn * 0.13, 0.85, drift);
        slope = d.slope * mix(0.05, 0.8, drift);
    } else if kind == 13 {
        // Panels of a deck: hexagons with light in the seams that runs the way you go.
        let q = vec2<f32>(in.uv.x, in.uv.y) / 2.2;
        let r = vec2<f32>(1.0, 1.7320508);
        let a = (q / r - floor(q / r)) * r - r * 0.5;
        let q2 = q - r * 0.5;
        let b = (q2 / r - floor(q2 / r)) * r - r * 0.5;
        let g = select(b, a, dot(a, a) < dot(b, b));
        let hex = max(abs(g.x), dot(abs(g), normalize(r)));
        let soft = clamp(fwidth(in.uv.y) * 0.6, 0.004, 0.25);
        let seam = smoothstep(0.455 - soft, 0.475 + soft * 0.3, hex);
        let cell = q - g;
        let luck = fract(sin(dot(floor(cell * 2.0 + 0.5), vec2<f32>(12.99, 78.23))) * 43758.5);
        let d = surface(1, p, n, 0.45, dx, dy);
        colour = vec3<f32>(0.028, 0.032, 0.040) * (0.55 + luck * 0.6 + d.tone * 0.5);
        rough = 0.26 + luck * 0.16 + d.tone * 0.1;
        metal = 0.45;
        let run = pow(fract(in.uv.y * 0.022 - globals.time * 1.1), 7.0);
        let half_w = tint.r * 20.0;
        let side = smoothstep(half_w - 1.1, half_w - 0.75, abs(in.uv.x));
        let glow = select(vec3<f32>(0.03, 0.75, 1.0), vec3<f32>(1.0, 0.24, 0.03), volcano);
        let far = exp(-distance(view.world_position, p) * 0.008);
        burns = glow * (seam * (0.10 + run * 1.7) * far + side * (0.55 + run * 1.6)) * (0.45 + look.w * 0.12);
    } else if kind == 14 {
        // The side of a bowl. uv.x goes from the floor to the lip.
        let d = surface(1, p, n, 0.22, dx, dy);
        let winter = look.z > 3.5 && look.z < 4.5;
        let t = in.uv.x;
        let soft = clamp(fwidth(t) * 1.2, 0.002, 0.2);
        let base = select(select(vec3<f32>(0.40, 0.385, 0.35), vec3<f32>(0.052, 0.054, 0.060), volcano), vec3<f32>(0.60, 0.69, 0.80), winter);
        colour = base * (0.62 + d.tone * 0.62) * (0.85 + wide.b * 0.3);
        rough = select(0.62, 0.34, winter) + d.tone * 0.15;
        slope = d.slope * 0.35;
        // Joints between the plates.
        let joint = abs(fract(in.uv.y / 4.5) - 0.5) * 4.5;
        colour *= 1.0 - 0.5 * (1.0 - smoothstep(0.02, 0.06 + soft, joint)) * f32(!winter);
        let bands = smoothstep(0.30 - soft, 0.30 + soft, t) * (1.0 - smoothstep(0.345 - soft, 0.345 + soft, t))
            + smoothstep(0.60 - soft, 0.60 + soft, t) * (1.0 - smoothstep(0.645 - soft, 0.645 + soft, t));
        let slant = fract(in.uv.y / 3.4 + t * 2.0);
        let chevron = smoothstep(0.84 - soft, 0.84 + soft, t) * smoothstep(0.48, 0.52, slant);
        let worn = smoothstep(0.20, 0.42, d.tone);
        colour = mix(colour, tint, clamp(bands + chevron, 0.0, 1.0) * mix(0.55, 1.0, worn));
        rough = mix(rough, 0.42, clamp(bands + chevron, 0.0, 1.0));
        // Rubber where everybody rides.
        colour *= 1.0 - 0.38 * exp(-pow((t - 0.47) / 0.10, 2.0)) * smoothstep(0.25, 0.75, d.tone * 0.4 + wide.b * 0.6);
    } else if kind == 23 {
        rough = 0.08;
        colour = tint;
        let home = fract(sin(dot(floor(p / vec3<f32>(5.0, 2.2, 5.0)), vec3<f32>(12.99, 37.7, 78.23))) * 43758.5);
        burns = vec3<f32>(1.0, 0.52, 0.17) * step(0.38, home) * smoothstep(4.5, 6.0, look.w) * 1.7;
    } else if kind == 16 {
        let d = surface(1, p - vec3<f32>(0.0, globals.time * 0.0, 0.0), n, 0.35, dx, dy);
        let pale = smoothstep(0.15, 0.5, tint.g);
        // Long folds in the throat, and old scratches and shells on the dark back.
        let fold = abs(fract(in.uv.y * 9.0) - 0.5) * 2.0;
        let throat = pale * smoothstep(0.52, 0.42, in.uv.x) * smoothstep(0.01, 0.05, in.uv.x);
        colour = tint * (0.70 + d.tone * 0.45) * mix(1.0, 0.16 + 0.84 * smoothstep(0.06, 0.45, fold), throat);
        colour = mix(colour, vec3<f32>(0.30, 0.31, 0.30), smoothstep(0.66, 0.80, d.tone * 0.6 + wide.b * 0.4) * (1.0 - pale) * 0.6);
        slope = d.slope * 0.35;
        rough = 0.24 + d.tone * 0.22;
        // The bright water lights it from below.
        burns = colour * vec3<f32>(0.24, 0.42, 0.45) * max(0.35 - n.y, 0.0) * 0.55;
    } else if kind == 3 {
        let d = surface(3, p, n, 0.35, dx, dy);
        colour = tint * (0.82 + d.tone * 0.3);
        rough = 0.88;
        slope = d.slope * 0.8;
    } else if kind == 2 {
        // Concrete with rain marks and a joint every few metres.
        let d = surface(1, p, n, 0.17, dx, dy);
        let run = textureSampleGrad(detail, smooth_, vec2<f32>(p.x + p.z, p.y * 0.05) * 0.21, 4,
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
    } else if kind == 17 || kind == 18 {
        rough = 0.85;
        colour = tint;
        // Light comes through the cloth.
        burns = tint * f32(kind == 18) * 0.05;
        // The lamp of a phone, see folk.rs.
        if kind == 17 && in.uv.y >= 10.0 { burns = tint * 9.0; }
    } else if kind == 25 {
        // Road without tar. Red says what it is: 0 dirt, 1 gravel, 2 short grass.
        let land = i32(round(look.z));
        let near = 1.0 - smoothstep(110.0, 170.0, distance(view.world_position, p));
        let close = field(p.xz, dx.xz, dy.xz, 0.061);
        let shift = vec3<f32>(wide.r - 0.5, 0.0, wide.b - 0.5) * 4.0;
        var earth = vec3<f32>(0.225, 0.150, 0.088);
        var stones = vec3<f32>(0.330, 0.300, 0.255);
        var green = vec3<f32>(0.075, 0.150, 0.028);
        if land == 2 || land == 14 {
            earth = vec3<f32>(0.430, 0.175, 0.080);
            stones = vec3<f32>(0.520, 0.300, 0.190);
            green = vec3<f32>(0.230, 0.200, 0.070);
        } else if land == 3 {
            earth = vec3<f32>(0.180, 0.112, 0.060);
            green = vec3<f32>(0.120, 0.135, 0.030);
        } else if land == 4 {
            earth = vec3<f32>(0.440, 0.450, 0.470);
            stones = vec3<f32>(0.520, 0.545, 0.590);
            green = vec3<f32>(0.700, 0.745, 0.810);
        } else if land == 6 {
            earth = vec3<f32>(0.480, 0.375, 0.235);
            stones = vec3<f32>(0.640, 0.560, 0.420);
        } else if land == 8 {
            earth = vec3<f32>(0.085, 0.066, 0.060);
            stones = vec3<f32>(0.120, 0.098, 0.092);
            green = vec3<f32>(0.085, 0.062, 0.050);
        } else if land == 10 {
            earth = vec3<f32>(0.600, 0.530, 0.480);
            stones = vec3<f32>(0.700, 0.650, 0.610);
            green = vec3<f32>(0.660, 0.610, 0.570);
        }
        if tint.r > 1.5 {
            var g = Detail(vec3<f32>(0.0), 0.5, 0.5);
            if near > 0.0 {
                g = surface(3, p + shift, n, 0.21, dx, dy);
                g.tone = mix(0.5, g.tone, near);
                g.slope *= near;
            }
            // Light and dark lanes from the mower, along the road.
            let mown = 0.84 + 0.30 * smoothstep(-0.12, 0.12, sin(in.uv.x * 1.35));
            colour = green * (0.50 + g.tone * 0.85) * (0.82 + close.b * 0.36) * mown;
            slope = g.slope * 0.55;
            rough = 0.93;
        } else {
            let size = mix(0.30, 0.44, tint.r);
            var g = Detail(vec3<f32>(0.0), 0.46, 0.4);
            if near > 0.0 {
                g = surface(7, p + shift, n, size, dx, dy);
                g.tone = mix(0.46, g.tone, near);
                g.slope *= near;
            }
            // Grooves that wheels have drawn along the way, long and never quite straight.
            let across = in.uv.x + (close.b - 0.5) * 0.7;
            let long = vec2<f32>(0.21, 0.0085);
            let groove = textureSampleGrad(detail, smooth_, vec2<f32>(across, in.uv.y) * long, 4, ux * long, uy * long);
            let drawn = groove.g * 0.65 + groove.b * 0.35;
            // Wheels press lanes into it and leave loose stones between them and at the rim.
            let line = in.uv.x + (wide.b - 0.5) * 3.4;
            let lane = abs(fract(line / 3.6) - 0.5) * 3.6;
            let off = (lane - 0.82) / 0.36;
            // On an open field only the best way is worn.
            let used = select(exp(-pow(in.uv.x / 6.5, 4.0)), 1.0, tint.b > 0.0);
            let rut = exp(-off * off) * smoothstep(0.28, 0.55, close.b * 0.5 + wide.b * 0.5) * used;
            let base = mix(earth, stones, clamp(tint.r * 0.75 + (g.tone - 0.5) * 0.5, 0.0, 1.0));
            colour = base * (0.46 + g.tone * 0.92 + (close.b - 0.5) * 0.24) * (0.70 + drawn * 0.60) * (1.0 - rut * 0.26);
            slope = g.slope * (1.0 - rut * 0.6) * mix(0.75, 1.15, tint.r);
            if tint.g > 0.5 {
                // The floor of a lake that is gone: clay that has dried in plates and curls up at their edges.
                let bend = field(p.xz, dx.xz, dy.xz, 0.09).br - 0.5;
                let q = p.xz / 1.7 + bend * 1.6;
                let six = vec2<f32>(1.0, 1.7320508);
                let a = (q / six - floor(q / six)) * six - six * 0.5;
                let q2 = q - six * 0.5;
                let b = (q2 / six - floor(q2 / six)) * six - six * 0.5;
                let c = abs(select(b, a, dot(a, a) < dot(b, b)));
                let gap = smoothstep(0.40, 0.49, max(c.x, dot(c, six * 0.5)) + (g.tone - 0.5) * 0.08) * exp(-distance(view.world_position, p) * 0.018);
                colour = mix(colour * 1.35 + vec3<f32>(0.05, 0.05, 0.045), colour * 0.40, gap * (1.0 - rut * 0.7));
            }
            // At the rim it is the same dirt as beside it.
            let rim = smoothstep(-2.6, -0.2, abs(in.uv.x) - tint.b * 20.0 + (close.g - 0.5) * 2.6) * step(0.001, tint.b);
            colour = mix(colour, trodden(land) * (0.52 + g.tone * 0.92), rim * 0.75);
            rough = 0.94;
        }
    } else if kind == 24 {
        // Folds in the paper, and a flame in the middle.
        let fold = 0.72 + 0.28 * abs(sin(p.y * 24.0));
        let middle = clamp(dot(n, to_eye), 0.0, 1.0);
        colour = tint * 0.4;
        rough = 0.9;
        burns = tint * fold * (0.55 + 1.25 * middle * middle) * (0.45 + look.w * 0.16);
    } else if kind == 19 {
        // Folds, doors at the ends, scratches and rust.
        let side = 1.0 - abs(n.y);
        let along = dot(p.xz, vec2<f32>(-n.z, n.x));
        let sharp = clamp(1.0 - fwidth(along) * 2.4, 0.0, 1.0) * side;
        let wave = sin(along * 22.4);
        let d = surface(1, p, n, 0.33, dx, dy);
        colour = tint * (0.80 + d.tone * 0.4) * (1.0 + wave * 0.13 * sharp);
        let layer = abs(fract(p.y / 2.6 - 0.02) - 0.5);
        colour *= 1.0 - 0.72 * smoothstep(0.470, 0.488, layer) * side;
        colour = mix(colour, vec3<f32>(0.13, 0.050, 0.022), smoothstep(0.62, 0.78, d.tone * 0.6 + wide.b * 0.35 + (1.0 - side) * 0.10) * 0.8);
        rough = 0.55;
        slope = vec3<f32>(-n.z, 0.0, n.x) * cos(along * 22.4) * 0.30 * sharp;
    } else if kind == 20 {
        rough = 0.9;
        colour = tint * (0.45 + in.uv.x * 0.85) * (0.75 + wide.b * 0.6);
    } else if kind == 21 {
        // Ice that is old and thick: blue in its hollows, white where air is caught.
        let d = surface(2, p, n, 0.11, dx, dy);
        let e = surface(1, p, n, 0.42, dx, dy);
        let hollow = smoothstep(0.30, 0.72, d.tone);
        colour = mix(vec3<f32>(0.018, 0.15, 0.27), vec3<f32>(0.42, 0.66, 0.78), hollow) * (0.7 + e.tone * 0.6);
        let rim = pow(1.0 - max(dot(n, to_eye), 0.0), 3.0);
        // Light that has come a long way through it: strong in the thin places, gone in the thick ones.
        let thin = smoothstep(0.30, 0.78, wide.b * 0.6 + d.tone * 0.4);
        burns = vec3<f32>(0.008, 0.085, 0.145) * (0.12 + thin * 1.1 + rim * 0.9);
        rough = mix(0.10, 0.42, hollow);
        slope = d.slope * 0.9 + e.slope * 0.25;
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
        // The simple trees have no picture of leaves.
        if in.uv.x == 0.0 && in.uv.y == 0.0 {
            let leaf = surface(3, p, n, 0.42, dx, dy);
            colour *= 0.35 + leaf.tone * 1.3;
            slope = leaf.slope * 1.4;
        }
        if look.z > 3.5 && look.z < 4.5 {
            colour = mix(colour, vec3<f32>(0.62, 0.67, 0.74), smoothstep(0.35, 0.75, n.y + (wide.b - 0.5) * 0.5) * 0.85);
        }
    } else if kind == 8 {
        // The front of a tower: rows of windows, some with somebody still at work.
        let along = dot(p.xz, vec2<f32>(-n.z, n.x));
        let spot = vec2<f32>(along / 2.7, p.y / 3.3);
        let cell = floor(spot);
        let q = fract(spot);
        let luck = fract(sin(dot(cell, vec2<f32>(12.99, 78.23)) + tint.r * 91.0) * 43758.5);
        let soft = clamp(fwidth(spot) * 1.5, vec2<f32>(0.01), vec2<f32>(0.5));
        let frame = smoothstep(vec2<f32>(0.12, 0.16) - soft, vec2<f32>(0.12, 0.16) + soft, q)
            * (1.0 - smoothstep(vec2<f32>(0.88, 0.86) - soft, vec2<f32>(0.88, 0.86) + soft, q));
        let pane = frame.x * frame.y * smoothstep(0.9, 0.6, abs(n.y));
        let wall = surface(1, p, n, 0.3, dx, dy);
        colour = mix(tint * (0.6 + wall.tone * 0.8), vec3<f32>(0.020, 0.030, 0.040), pane);
        rough = mix(0.75, 0.10, pane);
        let warm = mix(vec3<f32>(1.0, 0.62, 0.28), vec3<f32>(0.75, 0.88, 1.0), step(0.86, fract(luck * 7.0)));
        let on = step(0.62, luck) * (0.4 + 0.6 * fract(luck * 13.0)) * smoothstep(2.0, 6.0, look.w);
        pbr.material.emissive = vec4<f32>(warm * pane * on * 1.1, 0.0);
    } else if kind == 9 {
        // Roofs: rows of tiles, or snow.
        let wall = surface(1, p, n, 0.5, dx, dy);
        let tiled = abs(fract(p.y * 3.2) - 0.5) * 2.0;
        colour = tint * (0.55 + wall.tone * 0.9) * (0.75 + 0.25 * smoothstep(0.0, 0.35, tiled));
        rough = 0.8;
        if look.z > 3.5 && look.z < 4.5 {
            colour = mix(colour, vec3<f32>(0.72, 0.77, 0.84) * (0.85 + wall.tone * 0.2), smoothstep(0.35, 0.55, n.y));
        }
    }

@if(SOIL)
    {
        let land = LAND;
        if land < 9 || land > 11 {
            let s = soil(p, n, dx, dy, tint, in.uv, wide, to_eye);
            colour = s.colour;
            slope = s.slope;
            rough = s.rough;
            burns = s.burns;
            shut = s.shut;
        } else {
            // Land: beach, limestone and grass, by height and steepness.
            // Small things are only looked up where you can see them.
            let near = 1.0 - smoothstep(110.0, 160.0, distance(view.world_position, p));
            var r = Detail(vec3<f32>(0.0), 0.5, 0.5);
            var g = r;
            if near > 0.0 && n.y < 0.985 {
                r = surface(select(2, 6, land == 11), p, n, select(0.075, 0.145, land == 11), dx, dy);
                r.tone = mix(0.5, r.tone, near);
                r.slope *= near;
            }
            if near > 0.0 && n.y > 0.45 {
                g = surface(3, p + vec3<f32>(wide.r - 0.5, 0.0, wide.b - 0.5) * 5.0, n, 0.16, dx, dy);
                g.tone = mix(0.5, g.tone, near);
                g.slope *= near;
            }
            let far = surface(select(2, 6, land == 11), p, n, select(0.021, 0.034, land == 11), dx, dy);
            let layer = textureSampleGrad(detail, smooth_, vec2<f32>(p.y * 0.045 + wide.b * 0.15, 0.3), 4,
                vec2<f32>(dx.y * 0.045, 0.0), vec2<f32>(dy.y * 0.045, 0.0)).b;
            let broad = field(p.xz, dx.xz, dy.xz, 0.0031).b;
            // Dark and light layers of the stone, then two tones of what grows and a darker one in between.
            var stones = array<vec3<f32>, 2>(vec3<f32>(0.29, 0.25, 0.20), vec3<f32>(0.47, 0.43, 0.36));
            var plants = array<vec3<f32>, 3>(vec3<f32>(0.055, 0.085, 0.022), vec3<f32>(0.13, 0.135, 0.045), vec3<f32>(0.035, 0.065, 0.022));
            var sand = vec3<f32>(0.42, 0.35, 0.25);
            if land == 9 {
                stones = array<vec3<f32>, 2>(vec3<f32>(0.135, 0.130, 0.115), vec3<f32>(0.27, 0.255, 0.225));
                plants = array<vec3<f32>, 3>(vec3<f32>(0.052, 0.105, 0.022), vec3<f32>(0.120, 0.170, 0.038), vec3<f32>(0.030, 0.070, 0.022));
            } else if land == 10 {
                stones = array<vec3<f32>, 2>(vec3<f32>(0.22, 0.165, 0.165), vec3<f32>(0.40, 0.32, 0.30));
                plants = array<vec3<f32>, 3>(vec3<f32>(0.50, 0.45, 0.42), vec3<f32>(0.60, 0.56, 0.53), vec3<f32>(0.40, 0.34, 0.32));
            } else if land == 11 {
                stones = array<vec3<f32>, 2>(vec3<f32>(0.135, 0.135, 0.145), vec3<f32>(0.33, 0.32, 0.315));
                plants = array<vec3<f32>, 3>(vec3<f32>(0.058, 0.098, 0.022), vec3<f32>(0.135, 0.150, 0.045), vec3<f32>(0.040, 0.068, 0.022));
            }
            var stone = mix(stones[0], stones[1], smoothstep(0.3, 0.7, layer));
            stone *= (0.35 + r.tone * 1.25) * (0.55 + far.tone * 0.9);
            if land == 11 {
                // What rain has left on it, and the dark of its cracks.
                let run = textureSampleGrad(detail, smooth_, vec2<f32>((p.x - p.z) * 0.09, p.y * 0.007), 4,
                    vec2<f32>((dx.x - dx.z) * 0.09, dx.y * 0.007), vec2<f32>((dy.x - dy.z) * 0.09, dy.y * 0.007)).b;
                stone *= 1.0 - 0.42 * smoothstep(0.52, 0.72, run) * (1.0 - n.y);
                stone *= 1.0 - 0.55 * select(0.0, in.uv.x, in.uv.y > 0.1 && in.uv.y < 0.4);
            }
            var green = mix(plants[0], plants[1], smoothstep(0.2, 0.8, wide.b * 0.6 + broad * 0.4));
            green = mix(green, plants[2], smoothstep(0.5, 0.75, far.tone));
            // Snow is even, grass is not.
            green *= mix(0.45 + g.tone * 1.1, 0.88 + g.tone * 0.22, f32(land == 10));
            var grown = smoothstep(0.70, 0.84, n.y + (r.tone - 0.5) * 0.30 + (wide.b - 0.5) * 0.15);
            if land == 11 {
                // Snow on the tops and in the lee, grass on the shoulders.
                let white = smoothstep(84.0, 106.0, p.y + (wide.b - 0.5) * 50.0 + (far.tone - 0.5) * 24.0)
                    * smoothstep(0.50, 0.70, n.y + (r.tone - 0.5) * 0.25);
                green = mix(green, vec3<f32>(0.78, 0.82, 0.88) * (0.90 + g.tone * 0.18), white);
                grown = max(grown, white);
            }
            // How far it is from the floor of a terrace, up to a half.
            let rise = abs(fract(p.y / 3.2 + 0.5) - 0.5);
            if land == 9 {
                // Dry stone walls hold the terraces. Moss grows in them.
                let edge = smoothstep(0.06, 0.16, rise) * (1.0 - smoothstep(0.90, 0.985, n.y));
                grown = min(grown, 1.0 - edge * 0.92);
                let course = abs(fract(p.y / 0.42 + (wide.b - 0.5) * 0.6) - 0.5) * 2.0;
                stone *= 1.0 - 0.5 * smoothstep(0.78, 0.95, course) * near;
                stone = mix(stone, vec3<f32>(0.050, 0.075, 0.022) * (0.5 + r.tone), smoothstep(0.48, 0.66, wide.b * 0.6 + r.tone * 0.4) * 0.7);
                // Petals that the wind left.
                green = mix(green, vec3<f32>(0.72, 0.38, 0.46), smoothstep(0.60, 0.72, g.tone) * smoothstep(0.48, 0.62, wide.b) * near * 0.55);
            }
            sand *= 0.75 + g.tone * 0.4;
            // Gravel along the road, thrown out by the wheels.
            let by = beside(tint.r, wide.b, broad, g.tone);
            let worn = 1.0 - smoothstep(0.6, 3.6, by.x);
            let gravel = smoothstep(0.35, 0.75, worn + (g.tone - 0.5) * 0.7 + (wide.b - 0.5) * 0.4);
            let pebbles = mix(mix(vec3<f32>(0.25, 0.23, 0.20), sand, 0.25) * (0.35 + g.tone * 1.2), vec3<f32>(0.56, 0.54, 0.52) * (0.7 + g.tone * 0.5), f32(land == 10));
            var packed = trodden(land);
            packed *= (0.55 + g.tone * 0.75) * (1.0 - by.z * 0.38);
            green = mix(green, packed, by.y);
            green = mix(green, pebbles, gravel * 0.85);
            // Short grass that a car can cut across.
            green = mix(green, trimmed(p, plants[1], g.tone), short(tint.r));
            colour = mix(stone, green, grown);
            slope = mix(r.slope * 1.8 + far.slope * 1.2, g.slope * 1.1, grown);
            let beach = (1.0 - smoothstep(1.0, 2.2, p.y + (wide.b - 0.5) * 2.0)) * smoothstep(0.75, 0.9, n.y);
            colour = mix(colour, sand, beach * f32(land == 9));
            rough = 0.92;
            let away = distance(view.world_position, p);
            // Water that stands on the land, and small waves in it.
            var lies = 0.0;
            if land == 9 {
                // Some terraces are flooded, with young rice in rows.
                let still = smoothstep(0.540, 0.552, broad * 0.5 + wide.b * 0.5) * (1.0 - smoothstep(0.045, 0.070, rise))
                    * smoothstep(0.984, 0.994, n.y) * (1.0 - by.y) * smoothstep(1.4, 1.8, p.y);
                let row = abs(fract(dot(p.xz, vec2<f32>(0.8, 0.6)) / 0.55) - 0.5) * 2.0;
                let shoots = smoothstep(0.55, 0.90, row) * smoothstep(0.35, 0.60, g.tone) * exp(-away * 0.030);
                colour = mix(colour, mix(vec3<f32>(0.030, 0.034, 0.026), vec3<f32>(0.090, 0.200, 0.030), shoots * 0.8), still);
                lies = still * (1.0 - shoots * 0.8);
                bare = mix(0.02, 0.05, lies);
            }
            if land == 10 {
                let lake = (1.0 - smoothstep(1.45, 1.90, p.y)) * smoothstep(0.970, 0.995, n.y);
                // Salt dries in plates with six sides, and pushes up along their edges.
                let bend = field(p.xz, dx.xz, dy.xz, 0.09).br - 0.5;
                let q = p.xz / 2.4 + bend * 0.9;
                let six = vec2<f32>(1.0, 1.7320508);
                let a = (q / six - floor(q / six)) * six - six * 0.5;
                let q2 = q - six * 0.5;
                let b = (q2 / six - floor(q2 / six)) * six - six * 0.5;
                let c = abs(select(b, a, dot(a, a) < dot(b, b)));
                let ridge = smoothstep(0.42, 0.495, max(c.x, dot(c, six * 0.5)) + (g.tone - 0.5) * 0.06) * exp(-away * 0.028);
                lies = lake * (1.0 - smoothstep(0.60, 0.78, broad * 0.5 + wide.b * 0.5)) * (1.0 - ridge * 0.70) * (1.0 - by.y * 0.8);
                let salt = vec3<f32>(0.74, 0.73, 0.75) * (0.80 + g.tone * 0.24 + (wide.b - 0.5) * 0.20) * (1.0 + ridge * 0.14);
                // The film takes light away from the salt, so the sky in it shows.
                colour = mix(colour, salt * (1.0 - lies * 0.52), lake);
                rough = mix(rough, 0.72, lake);
                slope *= 1.0 - lake * 0.70;
                bare = mix(0.02, 0.16, lies);
                pbr.material.reflectance = mix(pbr.material.reflectance, vec3<f32>(1.0), lies);
            }
            if lies > 0.0 {
                let at = p.xz * 0.13 + globals.time * vec2<f32>(0.040, 0.025);
                let wave = textureSampleGrad(detail, tiles, at, 5, dx.xz * 0.13, dy.xz * 0.13).rg - 0.5;
                slope = mix(slope, vec3<f32>(wave.x, 0.0, wave.y) * 0.022 * exp(-away * 0.020), lies);
                rough = mix(rough, 0.05, lies);
                // On other land the mirror picture is only made while something else is wet too.
                film = lies * select(step(0.02, now.road.x), 1.0, land == 10);
                pool = film;
            }
            // Wet up to where the waves reach.
            let soaked = 1.0 - smoothstep(0.35, 0.95, p.y + (r.tone - 0.5) * 0.7);
            colour *= 1.0 - soaked * 0.62 * f32(land == 9);
            rough = mix(rough, 0.35, soaked * f32(land == 9));
        }
    }

    if volcano {
        // Far peaks have no shadow, so the low sun must not cut them out in white.
        let lost = 0.95 * smoothstep(90.0, 320.0, distance(view.world_position, p));
        colour *= 1.0 - lost * 0.55;
        pbr.material.reflectance *= 1.0 - lost;
        // Light from the lava comes from below.
        burns += colour * vec3<f32>(1.0, 0.26, 0.05) * exp(-max(p.y, 0.0) * 0.050) * (0.95 - n.y * 0.80) * 1.5;
    }
    if kind > 1 && kind != 12 && kind != 22 && !(kind >= 26 && kind <= 29) {
        // Everything else gets wet and white too.
        let up = clamp(n.y * 1.2, 0.0, 1.0);
        if now.road.x > 0.0 && kind != 11 && kind != 3 && !(look.z > 3.5 && look.z < 4.5) {
            let soak = now.road.x * (0.35 + 0.65 * up) * (1.0 - now.road.z * 0.5) * step(0.01, now.fall.z);
            colour *= 1.0 - 0.34 * soak;
            rough = mix(rough, 0.42, soak * 0.55);
        }
        if now.road.w > 0.0 && kind != 11 && kind != 8 {
            let fleck = textureSampleGrad(detail, tiles, p.xz * 0.21, 3, dx.xz * 0.21, dy.xz * 0.21).b;
            let on = smoothstep(0.0, 0.35, now.road.w * 1.25 * smoothstep(0.25, 0.85, n.y) - (1.0 - wide.b) * 0.45 - fleck * 0.45 + 0.08);
            colour = mix(colour, vec3<f32>(0.70, 0.75, 0.82), on * 0.94);
            rough = mix(rough, 0.88, on);
        }
    }
    if any(burns > vec3<f32>(0.0)) {
        pbr.material.emissive += vec4<f32>(burns, 0.0);
    }
    pbr.material.base_color = vec4<f32>(colour, pbr.material.base_color.a);
    pbr.material.perceptual_roughness = clamp(rough, 0.05, 1.0);
    pbr.material.metallic = metal;
    slope -= n * dot(slope, n);
    // Bumps smaller than a pixel are gone from the picture already; this fades what is left.
    let dist = distance(view.world_position, p);
    pbr.N = normalize(n - slope * 2.0 * (1.0 / (1.0 + dist * 0.012)));
    // The sky does not reach under a bridge.
    pbr.diffuse_occlusion *= mix(0.42, 1.0, smoothstep(-0.9, 0.35, n.y)) * (1.0 - shut);
    pbr.specular_occlusion *= mix(0.35, 1.0, smoothstep(-0.7, 0.3, n.y));

    // What looks away from the sun gets no light from it, so nobody has to look for its shadow.
    if dot(pbr.N, lights.directional_lights[0].direction_to_light) <= 0.0 {
        pbr.flags &= ~MESH_FLAGS_SHADOW_RECEIVER_BIT;
    }

    var out: FragmentOutput;
    out.color = apply_pbr_lighting(pbr);
    // By day a car has its lamps on under a roof.
    if now.fall.w + now.cars[0].w + now.cars[3].w + now.cars[6].w + now.cars[9].w > 0.0 {
        let wet = max(film * 0.55, pool);
        let bright = colour * (1.0 - 0.35 * wet) / 0.32;
        var beam = 0.0;
        for (var i = 0; i < 4; i++) {
            beam += headlight(i, p, pbr.N);
        }
        beam *= now.beam.w / (1.0 + 0.55 * beam);
        var lamp = vec2<f32>(0.0);
        // The bright steps throw the light back at the people from all around.
        let faces = select(pbr.N, normalize(pbr.N + vec3<f32>(0.0, 0.9, 0.0)), kind == 17 || kind == 18);
        // The nearest come first.
        for (var i = 0; i < 8; i++) {
            if now.lamps[i].w <= 0.0 { break; }
            lamp += street(i, p, faces, to_eye, wet, pbr.material.perceptual_roughness);
        }
        let warm = vec3<f32>(1.0, 0.84, 0.62);
        out.color = vec4<f32>(out.color.rgb + bright * (now.beam.rgb * beam * (3.0 - 1.4 * wet) + warm * lamp.x * 0.26) + warm * lamp.y * 0.55, out.color.a);
    }
    if now.cars[1].w + now.cars[4].w + now.cars[7].w + now.cars[10].w > 0.0 {
        var red = 0.0;
        for (var i = 0; i < 4; i++) {
            red += tail_lamps(i, p, pbr.N);
        }
        out.color = vec4<f32>(out.color.rgb + colour / 0.32 * vec3<f32>(1.0, 0.03, 0.015) * red, out.color.a);
    }
    var thick = look.y;
    if look.z > 10.5 && p.y < 15.0 {
        // Whatever stands in the sea of clouds goes under in it softly.
        let foot = sqrt(length(dx.xz) * length(dy.xz)) + 0.01;
        let reach = 2.5 + 12.0 * billows(detail, tiles, p.xz, globals.time, foot);
        let gone = 1.0 - smoothstep(0.0, 1.0, p.y / reach);
        if gone > 0.0 {
            // The light as the sky counts it, see `Now`.
            let sun = lights.directional_lights[0].color.rgb * view.exposure / 1.948;
            let white = overcast(sky, taps, detail, tiles, p.xz, to_eye, sun, lights.directional_lights[0].direction_to_light, globals.time, foot);
            out.color = vec4<f32>(mix(out.color.rgb, white, gone), out.color.a);
            thick *= mix(1.0, 0.55, gone);
        }
    }
    out.color = vec4<f32>(out.color.rgb * passing(p), out.color.a);
    out.color = vec4<f32>(haze(sky, taps, out.color.rgb, p - view.world_position, thick), out.color.a);
    out.color = main_pass_post_lighting_processing(pbr, out.color);
    if film > 0.02 {
        // What is left out here comes back as the mirror picture in `mist.wesl`.
        let facing = clamp(dot(pbr.N, to_eye), 0.0, 1.0);
        let mirror = bare + (1.0 - bare) * pow(1.0 - facing, 5.0);
        out.color.a = 1.0 - clamp(mirror * mix(film * 0.55, 1.0, pool), 0.0, 0.96);
    }
    return out;
}
