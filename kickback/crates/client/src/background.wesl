import bevy_sprite_render::mesh2d::{vertex_output::VertexOutput, view_bindings::{view, globals}};

struct Backdrop {
    color: vec4<f32>,
    // kind (0 sky, 1 layer, 2 fire, 3 battle, 4 windows), parallax, haze, seed or ground y
    params: vec4<f32>,
    // how much it is day, night (0..DARKEST) and dawn
    day: vec4<f32>,
}

@group(constants::MATERIAL_BIND_GROUP) @binding(0) var<uniform> material: Backdrop;
// The map's biomes, see Biomes in weather.rs: the share of each biome (autumn, winter, steppe, marsh) in the end,
// middle and centre bands, the band edges, the front, then the weather and the ground in columns across the map.
@group(constants::MATERIAL_BIND_GROUP) @binding(1) var<uniform> biome: array<vec4<f32>, 53>;

// Must match CAM_REF_Y in background.rs.
const CAM_REF_Y: f32 = 200.0;
const SKY_PARALLAX: f32 = 0.03;
const SUN_Y: f32 = 455.0;
// How much higher the sun stands at noon. Must match post.rs.
const DAY_SUN_RISE: f32 = 260.0;
// Must match DARKEST in weather.rs.
const DARKEST: f32 = 0.62;

fn nightness() -> f32 {
    return clamp(material.day.y / DARKEST, 0.0, 1.0);
}

fn hash(p: vec2<f32>) -> f32 {
    var q = fract(p * vec2(0.1031, 0.1030));
    q += dot(q, q.yx + 33.33);
    return fract((q.x + q.y) * q.x);
}

fn noise(p: vec2<f32>) -> f32 {
    let i = floor(p);
    let f = fract(p);
    let u = f * f * (3.0 - 2.0 * f);
    let a = hash(i);
    let b = hash(i + vec2(1.0, 0.0));
    let c = hash(i + vec2(0.0, 1.0));
    let d = hash(i + vec2(1.0, 1.0));
    return mix(mix(a, b, u.x), mix(c, d, u.x), u.y);
}

fn fbm(p: vec2<f32>, octaves: i32) -> f32 {
    var v = 0.0;
    var a = 0.5;
    var q = p;
    for (var i = 0; i < min(octaves, 6); i++) {
        v += a * noise(q);
        q = q * 2.03 + vec2(17.1, 9.2);
        a *= 0.5;
    }
    return v;
}

// Share of each biome at world x. Must match kickback_sim::biome.
fn biomes(x: f32) -> vec4<f32> {
    let e = biome[3];
    let d = min(x, e.w - x);
    let middle = smoothstep(e.x - e.z * 0.5, e.x + e.z * 0.5, d);
    let centre = smoothstep(e.y - e.z * 0.5, e.y + e.z * 0.5, d);
    return mix(mix(biome[0], biome[1], middle), biome[2], centre);
}

// One value at world x from the columns that start at `first`. 5: rain, snow, dust, fog. 29: how wet the ground is,
// fresh snow on it, gloom, wind. Must match COLUMNS in weather.rs.
fn across(x: f32, first: u32) -> vec4<f32> {
    let f = clamp(x / max(biome[4].x, 1.0), 0.0, 22.999);
    let i = u32(f);
    return mix(biome[first + i], biome[first + i + 1u], f - f32(i));
}

// A bank of cloud on its way: a dark shelf over the sky with rain hanging under it and lightning inside. It stands far
// off at first and slides overhead with its front.
fn storm_front(c: vec3<f32>, rel: vec2<f32>, cam_x: f32, y: f32) -> vec3<f32> {
    let strong = biome[4].z;
    if strong <= 0.0 {
        return c;
    }
    let t = globals.time;
    let edge = (biome[4].y - cam_x) * 0.18;
    let ragged = 300.0 * (fbm(vec2(y / 190.0, t * 0.02 + 5.0), 3) - 0.5) + 0.35 * (y - 420.0);
    let into = edge + ragged - rel.x;
    let cover = smoothstep(-90.0, 130.0, into) * (1.0 - smoothstep(1500.0, 2700.0, into)) * strong;
    if cover <= 0.0 {
        return c;
    }
    let n = fbm(vec2((rel.x - edge) / 330.0, y / 120.0 - t * 0.015), 4);
    let light = 0.10 + 0.34 * material.day.x + 0.05 * material.day.z;
    // Lit from the front along its lip, black in its belly.
    let lip = 1.0 - smoothstep(0.0, 260.0, into);
    let cloud = vec3(0.62, 0.72, 0.88) * light * (0.45 + 0.75 * n + 0.6 * lip) + vec3(0.55, 0.66, 0.9) * biome[4].w * (0.2 + n) * 0.8;
    let shelf = smoothstep(330.0, 440.0, y + 120.0 * (n - 0.5));
    // Under the shelf hangs what falls from it, in slanted veils.
    let veil = (0.45 + 0.4 * noise(vec2((rel.x - y * 0.25) / 60.0, 2.0))) * (1.0 - shelf);
    return mix(mix(c, mix(c, cloud, 0.7), cover * veil), cloud, cover * shelf * 0.88);
}

fn luma(c: vec3<f32>) -> f32 {
    return dot(c, vec3(0.2126, 0.7152, 0.0722));
}

// The dusk light of each biome: cold and pale over snow, dusty ochre over the steppe, grey green over the marsh.
fn biome_light(c: vec3<f32>, b: vec4<f32>) -> vec3<f32> {
    let l = luma(c);
    let winter = mix(c, l * vec3(0.8, 0.92, 1.3), 0.6) * 1.15;
    let steppe = c * vec3(1.15, 1.0, 0.68) + vec3(0.045, 0.028, 0.008);
    let marsh = mix(c, l * vec3(0.9, 1.05, 0.88), 0.45) * 0.95;
    return c + b.y * (winter - c) + b.z * (steppe - c) + b.w * (marsh - c);
}

// Where a point at backdrop height `y` with parallax `p` is, relative to the camera.
fn local_y(rel_y: f32, cam_y: f32, p: f32) -> f32 {
    return rel_y + CAM_REF_Y + p * (cam_y - CAM_REF_Y);
}

fn sun_rel(cam_y: f32) -> vec2<f32> {
    let half_width = 1.0 / view.clip_from_view[0][0];
    return vec2(0.3 * half_width, SUN_Y + DAY_SUN_RISE * (material.day.x + 0.55 * nightness()) - CAM_REF_Y - SKY_PARALLAX * (cam_y - CAM_REF_Y));
}

// Sky gradient plus the sun's glow, without clouds. Layers mix toward this for haze.
fn sky_haze(rel: vec2<f32>, cam_y: f32) -> vec3<f32> {
    let y = local_y(rel.y, cam_y, SKY_PARALLAX);
    let t = clamp((y - 190.0) / 560.0, 0.0, 1.0);
    var c = mix(vec3(0.5, 0.16, 0.05), vec3(0.28, 0.09, 0.04), smoothstep(0.0, 0.16, t));
    c = mix(c, vec3(0.085, 0.06, 0.06), smoothstep(0.1, 0.42, t));
    c = mix(c, vec3(0.022, 0.045, 0.058), smoothstep(0.35, 0.75, t));
    c = mix(c, vec3(0.006, 0.016, 0.03), smoothstep(0.7, 1.0, t));
    c = mix(c, vec3(0.002, 0.007, 0.016), smoothstep(750.0, 1500.0, y));
    c = mix(c, vec3(0.1, 0.04, 0.022), smoothstep(200.0, 40.0, y));
    let d = (rel - sun_rel(cam_y)) * vec2(1.0, 1.7);
    let r = length(d);
    c += vec3(1.0, 0.5, 0.18) * 0.42 * exp(-r / 70.0);
    c += vec3(0.9, 0.36, 0.1) * 0.22 * exp(-r / 260.0);
    c += vec3(0.6, 0.2, 0.06) * 0.12 * exp(-abs(d.y) / 90.0) * exp(-abs(d.x) / 1400.0);
    if material.day.x > 0.0 {
        // Noon: pale blue haze on the horizon, deep blue overhead, a small white glow round the sun.
        var noon = mix(vec3(0.7, 0.84, 1.0), vec3(0.32, 0.58, 1.0), smoothstep(0.0, 0.45, t));
        noon = mix(noon, vec3(0.14, 0.34, 0.85), smoothstep(0.4, 1.0, t));
        noon = mix(noon, vec3(0.08, 0.22, 0.65), smoothstep(750.0, 1500.0, y));
        noon = mix(noon, vec3(0.44, 0.52, 0.58), smoothstep(200.0, 40.0, y));
        noon += vec3(1.0, 0.96, 0.86) * (0.6 * exp(-r / 60.0) + 0.2 * exp(-r / 320.0));
        c = mix(c, noon, material.day.x);
    }
    if material.day.z > 0.0 {
        // Dawn: a rose horizon under lilac and slate blue, with a pale gold sun.
        var dawn = mix(vec3(0.62, 0.27, 0.2), vec3(0.42, 0.2, 0.24), smoothstep(0.0, 0.2, t));
        dawn = mix(dawn, vec3(0.17, 0.14, 0.27), smoothstep(0.15, 0.5, t));
        dawn = mix(dawn, vec3(0.055, 0.09, 0.2), smoothstep(0.45, 0.85, t));
        dawn = mix(dawn, vec3(0.02, 0.045, 0.12), smoothstep(750.0, 1500.0, y));
        dawn = mix(dawn, vec3(0.2, 0.12, 0.13), smoothstep(200.0, 40.0, y));
        dawn += vec3(1.0, 0.62, 0.34) * 0.45 * exp(-r / 85.0) + vec3(0.9, 0.42, 0.32) * 0.2 * exp(-r / 340.0);
        c = mix(c, dawn, material.day.z);
    }
    let night = nightness();
    if night > 0.0 {
        // Midnight: moonlit blue, with the glow of the burning town low on the horizon.
        var dark = mix(vec3(0.05, 0.062, 0.085), vec3(0.028, 0.05, 0.088), smoothstep(0.0, 0.25, t));
        dark = mix(dark, vec3(0.013, 0.027, 0.06), smoothstep(0.2, 0.7, t));
        dark = mix(dark, vec3(0.004, 0.01, 0.028), smoothstep(700.0, 1500.0, y));
        dark = mix(dark, vec3(0.018, 0.022, 0.032), smoothstep(200.0, 40.0, y));
        dark += vec3(0.5, 0.17, 0.05) * 0.3 * exp(-max(y - 215.0, 0.0) / 60.0) * (0.55 + 0.45 * sin(rel.x * 0.0021 + 1.0));
        dark += vec3(0.42, 0.56, 0.85) * (0.13 * exp(-r / 60.0) + 0.075 * exp(-r / 380.0));
        c = mix(c, dark, night);
    }
    return c;
}

// The stars: one per grid cell at most, a few bright ones that twinkle.
fn stars(p: vec2<f32>) -> f32 {
    let q = p / 17.0;
    let cell = floor(q);
    let h = hash(cell + 11.7);
    if h < 0.86 {
        return 0.0;
    }
    let off = vec2(hash(cell + 1.9), hash(cell + 5.3)) * 0.7 + 0.15;
    let big = smoothstep(0.985, 1.0, h);
    let twinkle = 0.75 + 0.25 * sin(globals.time * (1.5 + 3.0 * h) + h * 90.0);
    return smoothstep(0.055 + 0.07 * big, 0.0, length(fract(q) - off)) * (0.25 + 0.75 * big) * twinkle;
}

fn sky(rel: vec2<f32>, cam: vec2<f32>) -> vec3<f32> {
    let t = globals.time;
    let y = local_y(rel.y, cam.y, SKY_PARALLAX);
    let x = rel.x + 0.05 * cam.x;
    var c = sky_haze(rel, cam.y);

    let sun = rel - sun_rel(cam.y);
    let disc = smoothstep(28.0, 22.0, length(sun));
    let night = nightness();
    if night > 0.0 {
        c += vec3(0.7, 0.8, 1.0) * stars(vec2(x, y)) * smoothstep(330.0, 620.0, y) * night;
        // The moon has grey seas and a shaded limb.
        let m = sun / 28.0;
        let seas = 0.62 + 0.38 * smoothstep(0.3, 0.62, fbm(m * 1.7 + 3.0, 3));
        let limb = sqrt(max(1.0 - dot(m, m), 0.0));
        c = mix(c, vec3(0.8, 0.88, 1.0) * seas * (0.45 + 0.75 * limb), smoothstep(28.5, 27.0, length(sun)) * night);
    }
    let sun_color = mix(mix(vec3(1.0, 0.62, 0.3) * 0.85, vec3(1.0, 0.97, 0.9) * 3.0, material.day.x), vec3(1.25, 0.85, 0.6), material.day.z);
    c = mix(c, sun_color, disc * 0.85 * (1.0 - night));

    // Smoke streaks low across the sun.
    // Noise is the costly part; skip it where the result cannot show.
    if abs(y - 330.0) < 320.0 {
        let streak = fbm(vec2(x / 1500.0 + t * 0.006, y / 26.0), 2);
        let streak_a = smoothstep(0.5, 0.78, streak) * exp(-abs(y - 330.0) / 70.0);
        c = mix(c, c * 0.55 + vec3(0.03, 0.012, 0.008), streak_a * 0.7);
    }

    let slot = floor(t / 1.7);
    // Fires far off: dark columns of smoke that climb and lean with the wind, then thin out.
    for (var k = 0; k < 6; k++) {
        let s = slot - f32(k);
        let age = t - (s + 0.6 * hash(vec2(s, 9.7))) * 1.7;
        let up = y - 290.0;
        if hash(vec2(s, 4.1)) > 0.45 && age > 0.0 && up > 0.0 {
            let rise = 40.0 + age * 26.0;
            let cx = (hash(vec2(s, 2.3)) - 0.5) * 3600.0 + up * 0.4 + sin(up * 0.03 + s) * 6.0;
            // It comes out of the haze of the horizon as wide as the fire.
            let w = 24.0 + up * 0.26;
            let body = (1.0 - smoothstep(w * 0.5, w, abs(x - cx))) * smoothstep(0.0, 80.0, up) * (1.0 - smoothstep(rise * 0.6, rise, up)) * exp(-age / 8.0);
            if body > 0.0 {
                let puff = 0.55 + 0.45 * fbm(vec2(x / 38.0, (y - t * 14.0) / 38.0), 2);
                c = mix(c, mix(vec3(0.08, 0.065, 0.06), vec3(0.24, 0.23, 0.22), material.day.x), body * puff * 0.5);
            }
        }
    }

    // Cloud and smoke bands, lit from below near the sun.
    let band = smoothstep(260.0, 420.0, y) * (1.0 - smoothstep(820.0, 1150.0, y));
    let lit = clamp(exp(-length(sun) / 520.0) * 1.2 + (1.0 - smoothstep(300.0, 650.0, y)) * 0.35, 0.0, 1.0);
    if band > 0.0 {
        let cp = vec2(x / 850.0 + t * 0.004, y / 120.0);
        let warp = noise(cp * vec2(0.6, 1.0) + vec2(t * 0.002, 3.7)) * 0.5;
        let n = fbm(cp + vec2(warp * 1.4, warp * 0.3), 3);
        let dens = smoothstep(0.46, 0.78, n) * band;
        if dens > 0.0 {
            let underside = smoothstep(0.55, 0.4, noise(cp + vec2(0.0, 0.08)) * 0.75);
            let dusk_cloud = mix(vec3(0.03, 0.03, 0.038), vec3(0.62, 0.23, 0.08), lit * (0.45 + 0.55 * underside));
            let noon_cloud = mix(vec3(0.4, 0.43, 0.48), vec3(0.92, 0.92, 0.94), 0.3 + 0.7 * underside);
            // At dawn the undersides catch rose, at night only the edges near the moon turn silver.
            let dawn_cloud = mix(vec3(0.09, 0.08, 0.14), vec3(0.72, 0.36, 0.33), lit * (0.4 + 0.6 * underside));
            let night_cloud = mix(vec3(0.012, 0.018, 0.032), vec3(0.17, 0.22, 0.33), exp(-length(sun) / 260.0) * (0.35 + 0.65 * underside));
            let cloud = mix(mix(mix(dusk_cloud, noon_cloud, material.day.x), dawn_cloud, material.day.z), night_cloud, night);
            c = mix(c, cloud, dens * 0.8);
        }
    }

    c = storm_front(c, rel, cam.x, y);

    // Dust specks drifting in the light.
    let dp = (rel + cam * 0.5 + vec2(t * 11.0, sin(t * 0.4) * 5.0)) / 19.0;
    let cell = floor(dp);
    let off = vec2(hash(cell), hash(cell + 7.3)) * 0.8 + 0.1;
    let speck = smoothstep(0.09, 0.0, length(fract(dp) - off)) * step(0.94, hash(cell + 3.1));
    c += vec3(0.55, 0.36, 0.22) * speck * 0.07 * (0.4 + lit) * (1.0 - night);
    return biome_light(c, biomes(cam.x + rel.x));
}

fn layer(rel: vec2<f32>, cam: vec2<f32>) -> vec3<f32> {
    let t = globals.time;
    let p = material.params.y;
    let haze = material.params.z;
    let ground = material.params.w;
    let y = local_y(rel.y, cam.y, p);
    let x = rel.x + p * cam.x;
    let grain = 0.82 + 0.27 * noise(vec2(x / 70.0, y / 30.0));
    let b = biomes(cam.x + rel.x);
    // Snowy ranges are paler, the steppe browner, the marsh greener.
    let tint = vec3(1.0) + b.y * (vec3(1.35, 1.5, 1.8) - 1.0) + b.z * (vec3(1.5, 1.15, 0.8) - 1.0) + b.w * (vec3(0.95, 1.25, 1.0) - 1.0);
    // By day the ranges show their olive and brown instead of a dusk silhouette.
    var base = material.color.rgb * grain * tint * (1.0 + material.day.x * vec3(5.5, 7.5, 5.5)) * mix(vec3(1.0), vec3(0.45, 0.7, 1.0), nightness());
    let sky = biome_light(sky_haze(rel, cam.y), b);
    // Snow on the peaks of the far ranges, lit by the dusk.
    let snowline = 400.0 + 45.0 * fbm(vec2(x / 260.0, 3.0), 2);
    if b.y > 0.0 && p < 0.1 && y > snowline {
        let snow = mix(mix(vec3(0.24, 0.2, 0.24), sky * 1.6, 0.35), vec3(0.75, 0.8, 0.86), material.day.x * 0.7) * (0.8 + 0.25 * noise(vec2(x / 14.0, y / 40.0)));
        base = mix(base, snow, b.y * smoothstep(snowline, snowline + 6.0, y));
    }
    var mist = 0.0;
    if y < ground + 110.0 {
        let drift = fbm(vec2(x / 380.0 + t * 0.012, y / 60.0), 2);
        mist = (1.0 - smoothstep(ground - 20.0, ground + 110.0, y)) * (0.45 + 0.55 * drift) * (1.0 + 0.8 * b.w);
    }
    // Fog, snow and dust in the air hide the far ranges more.
    let fall = across(cam.x + rel.x, 5u);
    let thick = clamp(fall.w * 0.7 + fall.x * 0.2 + fall.y * 0.4 + fall.z * 0.4 + b.z * 0.08, 0.0, 1.0);
    let f = haze + (1.0 - haze) * clamp(0.35 * mist + thick * (1.0 - p), 0.0, 1.0);
    return mix(base, sky, f);
}

// Distance from `p` to the segment from `a` to `b`.
fn segment(p: vec2<f32>, a: vec2<f32>, b: vec2<f32>) -> f32 {
    let ab = b - a;
    let h = clamp(dot(p - a, ab) / max(dot(ab, ab), 1e-4), 0.0, 1.0);
    return length(p - a - ab * h);
}

// Lit windows in the far town. Some flicker like candles, and some go dark for a while.
fn windows(rel: vec2<f32>, cam: vec2<f32>) -> vec4<f32> {
    let p = material.params.y;
    let id = floor(vec2(rel.x + p * cam.x, local_y(rel.y, cam.y, p)) / vec2(9.0, 14.0));
    let h = hash(id + 3.0);
    let t = globals.time;
    let candle = 0.75 + 0.25 * noise(vec2(t * (2.0 + 6.0 * h), h * 90.0));
    let awake = smoothstep(0.12, 0.2, hash(vec2(h * 71.0, floor(t / 23.0 + h * 9.0))));
    let color = mix(vec3(1.0, 0.5, 0.16), vec3(1.0, 0.72, 0.4), hash(id + 9.0));
    let lit = max(nightness(), 0.75 * (1.0 - material.day.x) * (1.0 - 0.5 * material.day.z));
    return vec4(color * (0.35 + 0.55 * h), candle * awake * lit * 0.85 * smoothstep(0.0, 0.3, p));
}

// A bird: two wings that beat, glide and beat again.
fn bird(p: vec2<f32>, seed: f32) -> f32 {
    let t = globals.time;
    let beat = sin(t * (7.0 + 2.0 * seed) + seed * 40.0) * smoothstep(-0.4, 0.5, sin(t * 0.9 + seed * 20.0));
    let q = vec2(abs(p.x), p.y);
    let wing = segment(q, vec2(0.0, 0.0), vec2(3.2, 1.0 + 1.9 * beat));
    let tip = segment(q, vec2(3.2, 1.0 + 1.9 * beat), vec2(6.0, 0.2 + 3.0 * beat));
    return smoothstep(1.0, 0.35, min(wing, tip));
}

fn fire(uv: vec2<f32>) -> vec4<f32> {
    let t = globals.time;
    let seed = material.params.w;
    let x = uv.x - 0.5;
    let y = 1.0 - uv.y;

    let flicker = 0.7 + 0.3 * noise(vec2(t * 7.0, seed)) + 0.15 * noise(vec2(t * 19.0, seed + 4.0));
    let core = vec2(x * 7.0, (y - 0.05) * 22.0);
    let glow = exp(-dot(core, core) * 1.6) * flicker;
    let halo = exp(-length(vec2(x * 4.5, (y - 0.05) * 9.0)) * 2.2) * flicker;

    let wind = 0.1 * pow(y, 1.5);
    // As wide as the fire at its foot, which comes out of the haze behind the ridge.
    let width = 0.13 + 0.17 * y;
    let sx = (x - wind) / width;
    let n = fbm(vec2(sx * 0.8 + seed, y * 3.2 - t * 0.12), 4);
    let column = exp(-sx * sx * 2.2) * smoothstep(0.02, 0.3, y) * (1.0 - smoothstep(0.5, 1.0, y));
    let smoke = clamp(column * smoothstep(0.22, 0.6, n) * 1.2, 0.0, 0.7);
    let smoke_col = mix(vec3(0.06, 0.05, 0.048), vec3(0.5, 0.16, 0.04) * flicker, exp(-y * 16.0));

    let light = vec3(4.0, 1.3, 0.3) * glow + vec3(0.9, 0.28, 0.06) * halo * 0.5;
    let a = clamp(smoke + glow * 0.9 + halo * 0.25, 0.0, 1.0);
    return vec4((smoke_col * smoke + light) / max(a, 0.001), a);
}

// Must match the parallax of the ridge the far fights sit on in background.rs.
const BATTLE_PARALLAX: f32 = 0.12;
const FIGHT_EVERY: f32 = 1400.0;

// A war going on far away: tracers traded across a ridge, and hits that leave smoke. Light adds up, smoke covers.
fn battle(rel: vec2<f32>, cam: vec2<f32>) -> vec4<f32> {
    let t = globals.time;
    let x = rel.x + BATTLE_PARALLAX * cam.x;
    let y = local_y(rel.y, cam.y, BATTLE_PARALLAX);
    var light = vec3(0.0);
    var dark = 0.0;

    if y < 420.0 {
        let cell = floor(x / FIGHT_EVERY);
        for (var k = -1; k <= 1; k++) {
            let c = cell + f32(k);
            let a = vec2(c * FIGHT_EVERY + 200.0 + 300.0 * hash(vec2(c, 1.0)), 262.0 + 40.0 * hash(vec2(c, 2.0)));
            let b = vec2(a.x + 350.0 + 300.0 * hash(vec2(c, 3.0)), 262.0 + 40.0 * hash(vec2(c, 4.0)));
            if abs(x - (a.x + b.x) * 0.5) > 700.0 {
                continue;
            }
            // Fire comes in bursts of a few seconds, then a lull.
            let burst = floor(t / 3.0 + hash(vec2(c, 5.0)));
            if hash(vec2(c, burst)) > 0.35 {
                for (var n = 0; n < 5; n++) {
                    let nf = f32(n);
                    let run = t * 0.9 + hash(vec2(c, nf + 10.0));
                    let s = fract(run);
                    if hash(vec2(c * 7.0 + nf, floor(run))) < 0.4 {
                        continue;
                    }
                    // Odd rounds go the other way.
                    let src = select(a, b, n % 2 == 1);
                    let dst = select(b, a, n % 2 == 1);
                    let arc = vec2(0.0, sin(s * 3.14159) * (10.0 + 20.0 * hash(vec2(c, nf + 20.0))));
                    let head = mix(src, dst, s) + arc;
                    let tail = mix(src, dst, max(s - 0.03, 0.0)) + vec2(0.0, sin(max(s - 0.03, 0.0) * 3.14159) * arc.y / max(sin(s * 3.14159), 0.01));
                    let d = segment(vec2(x, y), tail, head);
                    // Dull and thin: a bright one looks like a bullet of the real fight.
                    light += vec3(0.24, 0.1, 0.05) * exp(-d * d * 2.5);
                    // The muzzle flashes as the round leaves.
                    let m = length(vec2(x, y) - src);
                    light += vec3(1.0, 0.7, 0.35) * exp(-m / 3.0) * smoothstep(0.04, 0.0, s) * 0.6;
                }
            }
            // A heavier hit now and then: a flash, then smoke that climbs and spreads.
            let slot = floor(t / 4.5 + hash(vec2(c, 6.0)));
            for (var j = 0; j < 2; j++) {
                let sl = slot - f32(j);
                if hash(vec2(c, sl + 30.0)) < 0.5 {
                    continue;
                }
                let age = t - (sl - hash(vec2(c, 6.0))) * 4.5;
                let at = mix(a, b, hash(vec2(c, sl + 40.0)));
                let o = vec2(x, y) - at;
                light += vec3(1.0, 0.55, 0.2) * exp(-length(o * vec2(0.6, 1.0)) / 12.0) * exp(-age * 6.0) * 3.0;
                let up = o.y - age * 9.0;
                let r = 6.0 + age * 4.0;
                let puff = exp(-dot(vec2(o.x - up * 0.25, up), vec2(o.x - up * 0.25, up)) / (r * r)) * exp(-age / 3.0);
                dark = max(dark, puff * (0.5 + 0.5 * noise(vec2(x, y - t * 9.0) / 7.0)) * 0.7);
            }
        }
    }

    // A flock of crows drifts over when the shooting far off lets it.
    let flight = floor(t / 27.0);
    if hash(vec2(flight, 95.0)) > 0.3 && nightness() < 0.6 {
        let half_width = 1.0 / view.clip_from_view[0][0];
        let age = t - flight * 27.0;
        let lead = vec2(age * 88.0 - half_width - 160.0, 330.0 + 130.0 * hash(vec2(flight, 96.0)) + 12.0 * sin(age * 0.5));
        let o = vec2(rel.x, y) - lead;
        if abs(o.x) < 190.0 && abs(o.y) < 70.0 {
            for (var k = 0; k < 11; k++) {
                let h = hash(vec2(f32(k), flight));
                let g = hash(vec2(f32(k) + 20.0, flight));
                let place = vec2(-170.0 * h + 60.0, 90.0 * (g - 0.5)) + vec2(9.0 * sin(t * 0.7 + 30.0 * h), 7.0 * sin(t * 1.1 + 30.0 * g));
                dark = max(dark, bird((o - place) / (0.75 + 0.5 * g), h) * 0.85);
            }
        }
    }

    let a = clamp(dark + max(light.r, max(light.g, light.b)), 0.0, 1.0);
    let smoke = vec3(0.025, 0.02, 0.022);
    return vec4((smoke * dark + light) / max(a, 0.001), a);
}

@fragment
fn fragment(in: VertexOutput) -> @location(0) vec4<f32> {
    let cam = view.world_position.xy;
    let rel = in.world_position.xy - cam;
    let kind = material.params.x;
    if kind > 3.5 {
        return windows(rel, cam);
    }
    if kind > 2.5 {
        return battle(rel, cam);
    }
    if kind > 1.5 {
        return fire(in.uv);
    }
    var c: vec3<f32>;
    if kind > 0.5 {
        c = layer(rel, cam);
    } else {
        c = sky(rel, cam);
    }
    c += (hash(in.position.xy) - 0.5) / 255.0;
    return vec4(c, 1.0);
}