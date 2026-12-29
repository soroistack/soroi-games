import bevy_pbr::render::{
    forward_io::VertexOutput,
};

// Everything in the cabin that is alive: the dials, the windscreen with its wipers, and the mirror.
struct Inside {
    // What it is, seconds, how bright the day is, speed as a share.
    how: vec4<f32>,
    // Revs as a share of the limit, km/h, gear, how full the slide is.
    car: vec4<f32>,
    // Roll, pitch, how far the drops have run, which round of the wipers.
    pose: vec4<f32>,
    // How wet the glass is, snow, seconds in this round of the wipers, seconds of a round.
    rain: vec4<f32>,
    // Half width and height of the windscreen.
    glass: vec4<f32>,
    // Middle, size and what it shows.
    dials: array<vec4<f32>, 3>,
    words: array<vec4<f32>, 2>,
    // Height, count, half width and size of the shift lights.
    lamps: vec4<f32>,
    face: vec4<f32>,
    ink: vec4<f32>,
    needle: vec4<f32>,
    // The road behind: left and right edge, height, and whether there is one.
    road: array<vec4<f32>, 12>,
    others: array<vec4<f32>, 3>,
    tints: array<vec4<f32>, 3>,
    sky: vec4<f32>,
    land: vec4<f32>,
};

@group(constants::MATERIAL_BIND_GROUP) @binding(0) var<uniform> it: Inside;

const PI = 3.14159265;
// From the first to the last mark of a dial.
const SWEEP = 4.4;
// Seconds for the wipers to go up and come back, and how far they turn.
const STROKE = 0.95;
const REACH = 1.75;

fn luck(p: vec2<f32>) -> vec3<f32> {
    let q = vec3<f32>(dot(p, vec2<f32>(127.1, 311.7)), dot(p, vec2<f32>(269.5, 183.3)), dot(p, vec2<f32>(419.2, 371.9)));
    return fract(sin(q) * 43758.5453);
}

fn to_line(p: vec2<f32>, a: vec2<f32>, b: vec2<f32>) -> f32 {
    let way = b - a;
    return distance(p, a + way * clamp(dot(p - a, way) / dot(way, way), 0.0, 1.0));
}

// A digit of seven bars, two high and one wide.
fn digit(p: vec2<f32>, n: i32, soft: f32) -> f32 {
    if abs(p.x) > 0.75 || abs(p.y) > 1.2 { return 0.0; }
    var bars = array<i32, 10>(63, 6, 91, 79, 102, 109, 125, 7, 127, 111);
    let on = bars[clamp(n, 0, 9)];
    let w = 0.42;
    let h = 0.86;
    var d = 9.0;
    if (on & 1) != 0 { d = min(d, to_line(p, vec2<f32>(-w, h), vec2<f32>(w, h))); }
    if (on & 2) != 0 { d = min(d, to_line(p, vec2<f32>(w, h), vec2<f32>(w, 0.0))); }
    if (on & 4) != 0 { d = min(d, to_line(p, vec2<f32>(w, 0.0), vec2<f32>(w, -h))); }
    if (on & 8) != 0 { d = min(d, to_line(p, vec2<f32>(-w, -h), vec2<f32>(w, -h))); }
    if (on & 16) != 0 { d = min(d, to_line(p, vec2<f32>(-w, 0.0), vec2<f32>(-w, -h))); }
    if (on & 32) != 0 { d = min(d, to_line(p, vec2<f32>(-w, h), vec2<f32>(-w, 0.0))); }
    if (on & 64) != 0 { d = min(d, to_line(p, vec2<f32>(-w, 0.0), vec2<f32>(w, 0.0))); }
    return 1.0 - smoothstep(0.13, 0.13 + soft, d);
}

fn number(p: vec2<f32>, value: i32, size: f32, foot: f32) -> f32 {
    let q = p / size;
    let soft = foot / size + 0.02;
    if value < 10 { return digit(q, value, soft); }
    if value < 100 { return digit(q + vec2<f32>(0.68, 0.0), value / 10, soft) + digit(q - vec2<f32>(0.68, 0.0), value % 10, soft); }
    return digit(q + vec2<f32>(1.36, 0.0), (value / 100) % 10, soft) + digit(q, (value / 10) % 10, soft) + digit(q - vec2<f32>(1.36, 0.0), value % 10, soft);
}

fn dashboard(p: vec2<f32>, foot: f32) -> vec3<f32> {
    let day = 0.35 + 0.65 * it.how.z;
    var color = it.face.rgb * day;
    let ink = it.ink.rgb * day;
    let red = vec3<f32>(1.0, 0.06, 0.02);
    for (var i = 0; i < 3; i++) {
        let dial = it.dials[i];
        let what = i32(dial.w + 0.5);
        if what == 0 { continue; }
        let q = p - dial.xy;
        let r = dial.z;
        if what == 5 {
            // A bar of small lamps for the revs.
            if abs(q.x) > r || abs(q.y) > 0.75 { continue; }
            let share = q.x / r * 0.5 + 0.5;
            let cells = share * 26.0;
            let gap = smoothstep(0.10, 0.10 + foot * 13.0 / r + 0.02, 0.5 - abs(fract(cells) - 0.5));
            let hot = share > 0.86;
            let on = floor(cells) / 26.0 < it.car.x * 0.95;
            let tone = select(ink, red, hot);
            color = mix(color, tone * select(0.10, 1.2, on), gap);
            continue;
        }
        let far = length(q);
        if far > r * 1.09 { continue; }
        // A bright ring around a face that is a little darker than the board.
        let ring = smoothstep(r - foot, r + foot, far) * (1.0 - smoothstep(r * 1.07 - foot, r * 1.07 + foot, far));
        color = mix(color, it.face.rgb * 0.45 * day, 1.0 - smoothstep(r - foot, r + foot, far));
        color = mix(color, vec3<f32>(0.42) * it.face.w * day + 0.02, ring);
        if far > r { continue; }
        if what == 4 {
            // The horizon stays level while the car leans.
            let s = sin(it.pose.x);
            let c = cos(it.pose.x);
            let level = vec2<f32>(q.x * c - q.y * s, q.y * c + q.x * s) / r;
            let up = level.y + clamp(it.pose.y, -1.2, 1.2) * 0.75;
            color = mix(vec3<f32>(0.16, 0.075, 0.025), vec3<f32>(0.05, 0.22, 0.50), smoothstep(-0.02, 0.02, up)) * day;
            color = mix(color, ink, 1.0 - smoothstep(0.012, 0.03 + foot / r, abs(up)));
            let rung = abs(fract(up * 5.0 + 0.5) - 0.5) / 5.0;
            color = mix(color, ink, (1.0 - smoothstep(0.006, 0.02 + foot / r, rung)) * step(abs(level.x), 0.24) * step(abs(up), 0.62));
            let wings = min(to_line(q / r, vec2<f32>(-0.52, 0.0), vec2<f32>(-0.18, 0.0)), min(to_line(q / r, vec2<f32>(0.52, 0.0), vec2<f32>(0.18, 0.0)), length(q / r)));
            color = mix(color, it.needle.rgb, 1.0 - smoothstep(0.035, 0.05 + foot / r, wings));
            continue;
        }
        let angle = atan2(q.x, q.y);
        let share = angle / SWEEP + 0.5;
        if what == 3 {
            // The revs as a ring that turns bright near the limit.
            let band = smoothstep(r * 0.62 - foot, r * 0.62 + foot, far) * (1.0 - smoothstep(r * 0.88 - foot, r * 0.88 + foot, far)) * step(0.0, share) * step(share, 1.0);
            let on = share < it.car.x;
            let full = smoothstep(0.92, 1.0, it.car.x);
            color = mix(color, mix(it.needle.rgb, vec3<f32>(0.10, 0.95, 0.75) * 1.6, full) * select(0.10, 1.0, on), band);
            continue;
        }
        let marks = select(10.0, 12.0, what == 2);
        let cell = share * marks;
        let off = abs(fract(cell + 0.5) - 0.5) / marks * SWEEP * far;
        let half_ = abs(fract(cell * 2.0 + 0.5) - 0.5) / marks * 0.5 * SWEEP * far;
        let within = step(-0.004, share) * step(share, 1.004);
        let long = (1.0 - smoothstep(r * 0.018, r * 0.018 + foot, off)) * step(r * 0.76, far) * step(far, r * 0.94);
        let short = (1.0 - smoothstep(r * 0.010, r * 0.010 + foot, half_)) * step(r * 0.86, far) * step(far, r * 0.94);
        color = mix(color, ink, max(long, short) * within);
        if what == 1 {
            color = mix(color, red * day, step(0.88, share) * step(share, 1.0) * step(r * 0.95, far));
        }
        let shown = select(it.how.w, it.car.x * 0.92, what == 1);
        let at = (clamp(shown, 0.0, 1.03) - 0.5) * SWEEP;
        let way = vec2<f32>(sin(at), cos(at));
        let along = dot(q, way);
        let across = abs(q.x * way.y - q.y * way.x);
        let thick = r * 0.045 * (1.0 - 0.6 * clamp(along / r, 0.0, 1.0));
        let hand = (1.0 - smoothstep(thick, thick + foot, across)) * step(-r * 0.20, along) * step(along, r * 0.84);
        color = mix(color, it.needle.rgb * (0.55 + 0.45 * it.how.z) * 1.2, hand);
        color = mix(color, vec3<f32>(0.03), 1.0 - smoothstep(r * 0.11, r * 0.11 + foot, far));
    }
    for (var i = 0; i < 2; i++) {
        let word = it.words[i];
        if word.w < 0.5 { continue; }
        let value = select(i32(it.car.y + 0.5), i32(it.car.z + 0.5), word.w < 1.5);
        color = mix(color, ink * 1.25, clamp(number(p - word.xy, value, word.z, foot), 0.0, 1.0));
    }
    // One lamp after the other, and all of them flash when it is time for the next gear.
    let count = max(it.lamps.y, 1.0);
    let row = (p.x / it.lamps.z * 0.5 + 0.5) * count;
    let n = floor(row);
    if n >= 0.0 && n < count {
        let middle = vec2<f32>(((n + 0.5) / count * 2.0 - 1.0) * it.lamps.z, it.lamps.x);
        let d = distance(p, middle);
        let size = it.lamps.w;
        let step_ = n / count;
        var tone = mix(vec3<f32>(0.05, 1.0, 0.20), vec3<f32>(1.0, 0.55, 0.03), smoothstep(0.30, 0.45, step_));
        tone = mix(tone, red, smoothstep(0.62, 0.72, max(step_, 1.0 - min(count - 1.0, 1.0))));
        let last = it.car.x > 0.955;
        let on = select(it.car.x > 0.70 + 0.25 * step_, fract(it.how.y * 9.0) > 0.45, last);
        color = mix(color, tone * select(0.05, 3.2, on), 1.0 - smoothstep(size, size + foot, d));
        color += tone * select(0.0, 0.30, on) * exp(-max(d - size, 0.0) / size * 1.6);
    }
    return color;
}

// How long ago a wiper on this foot went over the place, and in y how close its rubber is now.
fn wiped(p: vec2<f32>, foot: vec2<f32>, long: f32) -> vec2<f32> {
    let d = p - foot;
    let r = length(d);
    let angle = atan2(d.y, d.x);
    let phase = min(it.rain.z / STROKE, 1.0);
    let now = 0.03 + REACH * (0.5 - 0.5 * cos(phase * 2.0 * PI));
    let near = abs(angle - now) * r + max(r - long, 0.0) + max(0.09 - r, 0.0);
    if r > long || r < 0.09 || angle < 0.03 || angle > 0.03 + REACH { return vec2<f32>(9.0, near); }
    let c = acos(clamp(1.0 - 2.0 * (angle - 0.03) / REACH, -1.0, 1.0)) / (2.0 * PI);
    var up = it.rain.z - c * STROKE;
    var down = it.rain.z - (1.0 - c) * STROKE;
    if up < 0.0 { up += it.rain.w; }
    if down < 0.0 { down += it.rain.w; }
    return vec2<f32>(min(up, down), near);
}

fn windscreen(p: vec2<f32>, foot: f32) -> vec4<f32> {
    let long = min(0.50, it.glass.y * 0.92);
    let a = wiped(p, vec2<f32>(-it.glass.x * 0.80, -0.01), long);
    let b = wiped(p, vec2<f32>(it.glass.x * 0.04, -0.01), long);
    let since = min(a.x, b.x);
    let wet = it.rain.x;
    let light = mix(vec3<f32>(0.05, 0.055, 0.07), vec3<f32>(0.62, 0.66, 0.70), it.how.z);
    var out = vec4<f32>(0.0);
    if wet > 0.01 {
        let many = wet * clamp(since * 1.15, 0.0, 1.0);
        let snows = it.rain.y > 0.5;
        // Water lies on the glass like a thin veil where no wiper gets.
        out = vec4<f32>(light, 0.07 * wet * smoothstep(0.2, 3.0, since));
        for (var i = 0; i < 3; i++) {
            let size = 0.016 + 0.013 * f32(i);
            // The large ones run up the glass, driven by the wind.
            var q = p;
            if i == 2 { q.y -= it.pose.z; }
            q.x += f32(i) * 3.7;
            let stretch = select(1.0, 0.55, i == 2);
            let g = vec2<f32>(q.x, q.y * stretch) / size;
            let cell = floor(g);
            let l = luck(cell + vec2<f32>(it.pose.w * 17.0 + f32(i) * 5.0, 0.0));
            if l.z > many * (0.55 - 0.12 * f32(i)) { continue; }
            let d = fract(g) - 0.5 - (l.xy - 0.5) * 0.45;
            let r = length(d) / (0.13 + 0.20 * l.x);
            let within = 1.0 - smoothstep(1.0 - min(foot / size * 4.0, 0.7), 1.0, r);
            if within <= 0.0 { continue; }
            // A drop shows the world upside down: the sky at its foot.
            let turned = mix(light * 1.25, light * 0.18, smoothstep(-0.25, 0.25, d.y));
            let tone = select(turned, light * 1.5, snows);
            let alpha = within * select(0.42, 0.85, snows);
            out = vec4<f32>(mix(out.rgb, tone, alpha), max(out.a, alpha));
        }
    }
    let near = min(a.y, b.y);
    let blade = 1.0 - smoothstep(0.007, 0.007 + foot, near);
    return mix(out, vec4<f32>(0.006, 0.006, 0.007, 1.0), blade);
}

fn mirror(p: vec2<f32>, foot: f32) -> vec3<f32> {
    let day = it.how.z;
    var color = mix(it.land.rgb, it.sky.rgb, smoothstep(-0.10, 0.02, p.y));
    if p.y < 0.0 {
        color = mix(it.sky.rgb, it.land.rgb, clamp(-p.y * 3.0, 0.0, 1.0));
    }
    // From far to near, so the nearest piece of the road lies on top.
    for (var i = 10; i >= 0; i--) {
        let near = it.road[i];
        let far = it.road[i + 1];
        if near.w < 0.5 || far.w < 0.5 { continue; }
        let high = far.z - near.z;
        if abs(high) < 1e-4 { continue; }
        let t = (p.y - near.z) / high;
        if t < 0.0 || t > 1.0 { continue; }
        // Wider where it is close, as things are.
        let left = mix(near.x, far.x, t);
        let right = mix(near.y, far.y, t);
        let on = smoothstep(left - foot, left + foot, p.x) * (1.0 - smoothstep(right - foot, right + foot, p.x));
        let side = (p.x - left) / max(right - left, 1e-3);
        let edge = step(0.94, abs(side * 2.0 - 1.0));
        color = mix(color, mix(vec3<f32>(0.075, 0.078, 0.085), vec3<f32>(0.62), edge) * (0.12 + 0.88 * day), on);
    }
    for (var i = 0; i < 3; i++) {
        let car = it.others[i];
        if car.z <= 0.0 { continue; }
        let q = (p - car.xy) / car.zw;
        let body = max(abs(q.x), abs(q.y));
        let on = 1.0 - smoothstep(1.0 - foot / car.z, 1.0 + foot / car.z, body);
        color = mix(color, it.tints[i].rgb * (0.35 + 0.65 * step(q.y, 0.1)), on * 0.9);
        let lamp = max(1.0 - length((vec2<f32>(abs(q.x) - 0.68, q.y + 0.1)) * vec2<f32>(5.0, 4.0)), 0.0);
        color += vec3<f32>(1.0, 0.95, 0.85) * lamp * on * 2.0;
    }
    return color * 0.85;
}

@fragment
fn fragment(in: VertexOutput) -> @location(0) vec4<f32> {
    let step_ = fwidth(in.uv);
    let foot = max(max(step_.x, step_.y), 1e-5);
    if it.how.x < 0.5 {
        return vec4<f32>(dashboard(in.uv, foot), 1.0);
    }
    if it.how.x < 1.5 {
        return windscreen(in.uv, foot);
    }
    return vec4<f32>(mirror(in.uv, foot), 1.0);
}
