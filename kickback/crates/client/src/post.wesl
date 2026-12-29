import bevy_core_pipeline::fullscreen_vertex_shader::FullscreenVertexOutput;

struct PostSettings {
    time: f32,
    damage: f32,
    dead: f32,
    low_health: f32,
    hit_dir: vec2<f32>,
    smoke: f32,
    cinematic: f32,
    sun: vec2<f32>,
    aspect: f32,
    pinned: f32,
    snap: f32,
    day: f32,
    night: f32,
    dawn: f32,
    arrive: f32,
    film: f32,
    shadows: vec4<f32>,
    highlights: vec4<f32>,
    heat: array<vec4<f32>, 4>,
    haze: array<vec4<f32>, 6>,
    line: array<vec4<f32>, 32>,
}

@group(0) @binding(0) var screen: texture_2d<f32>;
@group(0) @binding(1) var screen_sampler: sampler;
@group(0) @binding(2) var<uniform> settings: PostSettings;

const SHADOW_TINT: vec3<f32> = vec3(-0.034, 0.002, 0.044);
const HIGHLIGHT_TINT: vec3<f32> = vec3(0.045, 0.014, -0.036);

fn hash(p: vec2<f32>) -> f32 {
    var q = fract(p * vec2(0.1031, 0.1030));
    q += dot(q, q.yx + 33.33);
    return fract((q.x + q.y) * q.x);
}

fn noise(p: vec2<f32>) -> f32 {
    let i = floor(p);
    let f = fract(p);
    let u = f * f * (3.0 - 2.0 * f);
    return mix(mix(hash(i), hash(i + vec2(1.0, 0.0)), u.x), mix(hash(i + vec2(0.0, 1.0)), hash(i + vec2(1.0, 1.0)), u.x), u.y);
}

fn luma(c: vec3<f32>) -> f32 {
    return dot(c, vec3(0.2126, 0.7152, 0.0722));
}

// Smooths the steps on hard edges: finds which way an edge runs from the brightness round the pixel and blurs along it.
// In place of several samples a pixel, which cost far more on small GPUs.
fn smooth_edges(uv: vec2<f32>, texel: vec2<f32>) -> vec3<f32> {
    let mid = tame(uv);
    let nw = edge_luma(tame(uv + vec2(-0.75, -0.75) * texel));
    let ne = edge_luma(tame(uv + vec2(0.75, -0.75) * texel));
    let sw = edge_luma(tame(uv + vec2(-0.75, 0.75) * texel));
    let se = edge_luma(tame(uv + vec2(0.75, 0.75) * texel));
    let m = edge_luma(mid);
    let lo = min(m, min(min(nw, ne), min(sw, se)));
    let hi = max(m, max(max(nw, ne), max(sw, se)));
    if hi - lo < max(0.03, hi * 0.11) {
        return mid;
    }
    var dir = vec2((sw + se) - (nw + ne), (nw + sw) - (ne + se));
    let scale = 1.0 / (min(abs(dir.x), abs(dir.y)) + max((nw + ne + sw + se) * 0.03, 0.008));
    dir = clamp(dir * scale, vec2(-6.0), vec2(6.0)) * texel;
    let near = 0.5 * (tame(uv - dir / 6.0) + tame(uv + dir / 6.0));
    let far = near * 0.5 + 0.25 * (tame(uv - dir * 0.5) + tame(uv + dir * 0.5));
    let l = edge_luma(far);
    return select(far, near, l < lo || l > hi);
}

// The picture is not tone mapped yet, so a lamp is far over 1. This brings every colour under 1 to compare and mix them.
fn tame(uv: vec2<f32>) -> vec3<f32> {
    let c = max(textureSampleLevel(screen, screen_sampler, uv, 0.0).rgb, vec3(0.0));
    return c / (1.0 + c);
}

// Close to how bright the eye finds it, so edges in the dark count too.
fn edge_luma(c: vec3<f32>) -> f32 {
    return sqrt(max(luma(c), 0.0));
}

fn line_point(k: u32) -> vec2<f32> {
    let pair = settings.line[k / 2u];
    return select(pair.xy, pair.zw, (k & 1u) == 1u);
}

// Water has less than full alpha, see surface.wesl. Its surface mirrors the picture above the far shore, drawn out in
// streaks by the waves. Below the line the picture bends, and bright things over the water glow down into it.
fn mirror(lin: vec3<f32>, uv: vec2<f32>, wet: f32) -> vec3<f32> {
    let f = clamp(uv.x, 0.0, 1.0) * 63.0;
    let k = min(u32(f), 62u);
    let line = mix(line_point(k), line_point(k + 1u), f - f32(k));
    let t = settings.time;
    let x = uv.x * settings.aspect;
    if uv.y < line.x {
        let deep = max(line.x - line.y, 1e-4);
        let p = clamp((line.x - uv.y) / deep, 0.0, 1.0);
        let away = p / (1.12 - p);
        let wave = noise(vec2(x * 34.0 * (0.6 + p), away * 6.0 - t * 1.1)) - 0.5;
        let small = noise(vec2(x * 90.0, away * 15.0 + t * 1.9)) - 0.5;
        let shove = (wave * 0.014 + small * 0.006) * (1.25 - p);
        // One unit of the surface shows many of what stands behind it.
        let up = (1.0 - p) * deep * 7.0;
        var sum = vec3(0.0);
        for (var i = 0; i < 4; i++) {
            let s = f32(i) - 1.5;
            let y = line.y - up * (1.0 + 0.3 * s) - deep * (0.15 + wave * 1.6);
            sum += tame(vec2(uv.x + shove * (1.0 + 0.25 * s), max(y, 0.004)));
        }
        let shown = sum * 0.25;
        return mix(lin, shown / (1.0 - min(shown, vec3(0.97))), wet);
    }
    let down = uv.y - line.x;
    let bend = vec2(noise(vec2(x * 26.0, uv.y * 60.0 - t * 0.9)) - 0.5, noise(vec2(x * 21.0 + 7.0, uv.y * 48.0 + t * 0.7)) - 0.5);
    let behind = tame(uv + bend * vec2(0.0042, 0.003) * smoothstep(0.0, 0.012, down));
    let y = line.x - down * 2.4 + bend.y * 0.03;
    let above = tame(vec2(uv.x + bend.x * 0.02, max(y, 0.004))) * 0.5 + tame(vec2(uv.x - bend.x * 0.03, max(y - 0.02, 0.004))) * 0.5;
    let glow = above / (1.0 - min(above, vec3(0.95)));
    return behind / (1.0 - min(behind, vec3(0.99))) + glow * vec3(0.5, 0.62, 0.66) * wet * wet * 0.42;
}

@fragment
fn fragment(in: FullscreenVertexOutput) -> @location(0) vec4<f32> {
    let size = vec2<f32>(textureDimensions(screen));
    let c = in.uv - 0.5;
    let edge = length(c * vec2(size.x / size.y, 1.0));

    let texel = 1.0 / size;
    var uv = in.uv;
    // Ultra: the air over a fresh blast shimmers.
    if settings.cinematic > 0.5 {
        var shove = vec2(0.0);
        for (var i = 0; i < 4; i++) {
            let h = settings.heat[i];
            if h.w > 0.0 {
                let d = length((in.uv - h.xy) * vec2(settings.aspect, 1.0));
                let w = h.w * h.w * (1.0 - smoothstep(0.0, h.z, d));
                let q = in.uv * vec2(settings.aspect, 1.0) * 38.0 + vec2(0.0, settings.time * 2.6);
                shove += w * (vec2(noise(q), noise(q + 17.0)) - 0.5);
            }
        }
        uv += shove * 0.012;
    }
    // Air over fires and hot barrels wobbles as it rises. All zero on Low.
    for (var i = 0; i < 6; i++) {
        let h = settings.haze[i];
        if h.w <= 0.0 {
            break;
        }
        let off = (in.uv - h.xy) * vec2(settings.aspect, 1.0);
        let w = h.w * (1.0 - smoothstep(0.0, h.z, length(off * vec2(1.0, 0.45))));
        if w > 0.0 {
            let q = in.uv * vec2(settings.aspect, 1.0) * vec2(70.0, 46.0) + vec2(0.0, settings.time * 5.0);
            uv += w * (vec2(noise(q), noise(q + 17.0)) - 0.5) * vec2(0.0045, 0.0022);
        }
    }
    // A blast's shock wave: a ring that bends the picture as it races out. Must match HEAT_SECONDS in post.rs.
    for (var i = 0; i < 4; i++) {
        let h = settings.heat[i];
        let secs = (1.0 - h.w) * 3.0;
        if h.w > 0.0 && secs < 0.7 {
            let off = (in.uv - h.xy) * vec2(settings.aspect, 1.0);
            let d = length(off);
            let ring = h.z * 3.5 * sqrt(secs / 0.7);
            let width = h.z * 0.35;
            let band = exp(-pow((d - ring) / width, 2.0)) * (1.0 - secs / 0.7);
            uv -= off / max(d, 1e-4) * band * 0.022 * vec2(1.0 / settings.aspect, 1.0);
        }
    }

    // A bullet snapping past jolts the picture inward for an instant.
    uv = 0.5 + (uv - 0.5) * (1.0 - settings.snap * 0.006);

    // Three taps: red and blue pulled apart toward the edges, more on a hit or a near miss.
    let ca = c * dot(c, c) * (0.002 + settings.damage * 0.03 + settings.snap * 0.03 + settings.cinematic * 0.004);
    var lin = smooth_edges(uv, texel);
    if dot(ca, ca) > dot(texel, texel) * 0.09 {
        let raw = tame(uv);
        lin.r += tame(uv - ca).r - raw.r;
        lin.b += tame(uv + ca).b - raw.b;
    }
    lin = clamp(lin, vec3(0.0), vec3(0.995));
    lin /= 1.0 - lin;

    let wet = 1.0 - textureSampleLevel(screen, screen_sampler, uv, 0.0).a;
    if wet > 0.01 {
        lin = mirror(lin, uv, wet);
    }

    // Pinned down: the edges blur, so the eye stays on the middle.
    if settings.pinned > 0.01 {
        // Only the far corners: the enemy he fires at stands near the side of the picture.
        let r = settings.pinned * 0.0045 * smoothstep(0.78, 1.08, edge);
        var sum = lin;
        for (var i = 0; i < 6; i++) {
            let a = f32(i) * 1.047 + 0.5;
            sum += textureSample(screen, screen_sampler, uv + vec2(cos(a), sin(a)) * r * vec2(size.y / size.x, 1.0)).rgb;
        }
        lin = sum / 7.0;
    }

    if settings.cinematic > 0.5 {
        // Sharpen: push away from the four neighbours, so a 4K frame reads crisp.
        let n = textureSample(screen, screen_sampler, uv + vec2(texel.x, 0.0)).rgb + textureSample(screen, screen_sampler, uv - vec2(texel.x, 0.0)).rgb
            + textureSample(screen, screen_sampler, uv + vec2(0.0, texel.y)).rgb + textureSample(screen, screen_sampler, uv - vec2(0.0, texel.y)).rgb;
        lin = max(lin + (lin - n * 0.25) * 0.45, vec3(0.0));

        // God rays: march toward the sun and gather the bright sky. Walls, soldiers and smoke block it,
        // so shafts fall between houses, through windows and round the smoke.
        let to_sun = settings.sun - in.uv;
        let steps = 20;
        let step = to_sun / f32(steps) * 0.95;
        let jitter = hash(in.position.xy + settings.time) ;
        var p = in.uv + step * jitter;
        var weight = 1.0;
        var rays = vec3(0.0);
        for (var i = 0; i < steps; i++) {
            p += step;
            let s = textureSampleLevel(screen, screen_sampler, clamp(p, vec2(0.0), vec2(1.0)), 0.0).rgb;
            rays += s * smoothstep(0.18, 0.7, luma(s)) * weight;
            weight *= 0.918;
        }
        rays /= f32(steps);
        let toward = 1.0 - smoothstep(0.0, 1.3, length(to_sun * vec2(settings.aspect, 1.0)));
        // By day the whole sky is bright, so the shafts are faint and white.
        let shafts = rays * mix(vec3(1.15, 0.72, 0.42), vec3(0.9, 0.9, 0.85), settings.day) * (0.55 + 1.1 * toward) * (1.0 - 0.75 * settings.day);
        lin += shafts;

        // Anamorphic streaks: bright points smear sideways in a thin blue line, like a cinema lens.
        var streak = vec3(0.0);
        for (var i = 1; i <= 8; i++) {
            let o = vec2(f32(i) * 0.0045, 0.0);
            let a = textureSampleLevel(screen, screen_sampler, uv + o, 0.0).rgb;
            let b = textureSampleLevel(screen, screen_sampler, uv - o, 0.0).rgb;
            let fall = pow(1.0 - f32(i) / 9.0, 2.0);
            streak += (max(a - 0.72, vec3(0.0)) + max(b - 0.72, vec3(0.0))) * fall;
        }
        lin += luma(streak) * vec3(0.35, 0.55, 1.2) * 0.5;

        // Lens dirt lights up where the light is strongest.
        let dp = in.uv * vec2(settings.aspect, 1.0);
        let dirt = smoothstep(0.55, 0.85, noise(dp * 7.0)) * 0.6 + smoothstep(0.62, 0.9, noise(dp * 19.0 + 4.0)) * 0.4;
        lin += dirt * (shafts * 1.6 + luma(streak) * vec3(0.6, 0.5, 0.4) * 0.5);
    }

    // Inside smoke: drifting grey closes in from the edges, so the soldier and what is near stay clear.
    if settings.smoke > 0.01 {
        let p = in.uv * vec2(size.x / size.y, 1.0) * 3.5;
        let drift = noise(p + vec2(settings.time * 0.18, settings.time * 0.05)) * 0.6 + noise(p * 2.3 - vec2(settings.time * 0.11, 0.0)) * 0.4;
        let thick = settings.smoke * smoothstep(0.08, 0.7, edge) * (0.3 + 0.4 * drift);
        lin = mix(lin, vec3(0.2, 0.2, 0.19) * (0.8 + 0.4 * drift), thick);
    }

    // Grade in gamma space: teal shadows, warm highlights, a soft S-curve.
    var col = pow(max(lin, vec3(0.0)), vec3(1.0 / 2.2));
    let tone = luma(col);
    let night = settings.night / 0.62;
    let dusk = 1.0 - max(0.7 * settings.day, max(0.55 * settings.dawn, night));
    // The dusk opens its shadows, so men stand out from the ground they cross.
    let low = clamp((dusk - 0.3) / 0.7, 0.0, 1.0);
    col *= 1.0 + 0.3 * low * smoothstep(0.02, 0.12, tone) * (1.0 - smoothstep(0.22, 0.55, tone));
    // Each time of day has its own grade: cool moonlight with neutral lamps, rose and lilac at dawn.
    col += vec3(-0.02, 0.0, 0.03) * smoothstep(0.0, 0.08, tone) * (1.0 - smoothstep(0.1, 0.45, tone)) * night;
    col += (vec3(0.016, -0.004, 0.022) * (1.0 - smoothstep(0.15, 0.6, tone)) + vec3(0.02, 0.004, -0.008) * smoothstep(0.4, 0.9, tone)) * smoothstep(0.0, 0.1, tone) * settings.dawn;
    col += (SHADOW_TINT * smoothstep(0.0, 0.1, tone) * (1.0 - smoothstep(0.1, 0.5, tone)) + HIGHLIGHT_TINT * smoothstep(0.4, 0.9, tone)) * dusk;
    // Every battlefield has its own film stock, see mood() in post.rs.
    col += (settings.shadows.rgb * smoothstep(0.0, 0.08, tone) * (1.0 - smoothstep(0.12, 0.5, tone)) + settings.highlights.rgb * smoothstep(0.35, 0.85, tone));
    col = mix(col, col * col * (3.0 - 2.0 * col), settings.shadows.w);
    col = mix(vec3(luma(col)), col, settings.highlights.w - settings.dead * 0.92 - settings.low_health * 0.5);
    col *= 1.0 - settings.dead * 0.18;

    let vignette = smoothstep(0.55, 1.12, edge);
    col *= 1.0 - vignette * (0.26 - settings.day * 0.14 - settings.dawn * 0.06 + settings.dead * 0.3);
    // The red is strongest on the side the shot came from.
    let toward = c * vec2(size.x / size.y, -1.0);
    let side = pow(max(dot(normalize(toward + vec2(1e-4)), settings.hit_dir), 0.0), 2.0);
    let blood = smoothstep(0.75, 1.1, edge) * settings.damage * 0.3 + smoothstep(0.4, 0.95, edge) * settings.damage * side * 0.7;
    // Near death the edges throb with the heartbeat.
    let beat = pow(0.5 + 0.5 * sin(settings.time * 7.5), 6.0);
    // The red stains the picture instead of covering it, so an enemy at the edge still shows.
    let stain = min(blood + smoothstep(0.55, 1.1, edge) * settings.low_health * (0.25 + 0.35 * beat), 0.85);
    col = mix(col, vec3(luma(col) * 1.1 + 0.07, col.g * 0.3, col.b * 0.3), stain);

    // Pinned down by near misses: the colour drains toward the edges.
    col = mix(col, vec3(luma(col)), settings.pinned * (0.1 + 0.5 * smoothstep(0.35, 0.95, edge)));

    // A replay film: deep shade, clean light on the middle, and the colour of the sides drained.
    if settings.film > 0.001 {
        let l = luma(col);
        let rim = smoothstep(0.35, 1.0, length(c * vec2(1.25, 1.5)));
        let curve = col * col * (3.0 - 2.0 * col);
        var cine = mix(col, curve, 0.35);
        cine += vec3(-0.012, 0.002, 0.018) * smoothstep(0.0, 0.08, l) * (1.0 - smoothstep(0.1, 0.45, l)) + vec3(0.03, 0.012, -0.02) * smoothstep(0.4, 0.9, l);
        cine = mix(cine, vec3(luma(cine)), 0.35 * rim) * (1.06 - 0.5 * rim);
        col = mix(col, cine, settings.film);
    }

    // A new life opens from black.
    col *= 1.0 - settings.arrive * settings.arrive;

    // Grain is stronger in the mid tones, like film.
    let frame = floor(settings.time * 24.0);
    let grain = hash(in.position.xy + frame * vec2(37.0, 17.0)) - 0.5;
    let l = luma(col);
    col += grain * 0.028 * (1.0 - abs(l - 0.45) * 1.4);

    return vec4(pow(clamp(col, vec3(0.0), vec3(1.0)), vec3(2.2)), 1.0);
}