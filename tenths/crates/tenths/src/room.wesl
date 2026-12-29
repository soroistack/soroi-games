import bevy_pbr::render::{
    forward_io::VertexOutput,
    mesh_view_bindings::{globals, view},
};

struct Room {
    // How far the lamps have come on, how bright it all is, 1 for the picture in the floor, 1 for the floor itself.
    light: vec4<f32>,
    // Which way the car is turned (sine, cosine), half its width and half its length.
    car: vec4<f32>,
};

@group(constants::MATERIAL_BIND_GROUP) @binding(0) var<uniform> room: Room;

const STONE = 0; const WOOD = 1; const STEEL = 2; const LAMP = 3; const SEA = 4; const FLOOR = 5; const PLAIN = 6; const PANEL = 7;

fn hash(p: vec2<f32>) -> f32 {
    var q = fract(vec3<f32>(p.xyx) * vec3<f32>(0.1031, 0.1030, 0.0973));
    q += dot(q, q.yzx + 33.33);
    return fract((q.x + q.y) * q.z);
}

fn noise(p: vec2<f32>) -> f32 {
    let i = floor(p);
    let f = fract(p);
    let t = f * f * (3.0 - 2.0 * f);
    let o = vec2<f32>(0.0, 1.0);
    return mix(mix(hash(i), hash(i + o.yx), t.x), mix(hash(i + o.xy), hash(i + 1.0), t.x), t.y);
}

fn fbm(p: vec2<f32>) -> f32 {
    return noise(p) * 0.5 + noise(p * 2.1 + 7.0) * 0.27 + noise(p * 4.3 + 3.0) * 0.15 + noise(p * 9.1) * 0.08;
}

// The lamps come on one after the other, and each one flickers first.
fn lamp(i: f32) -> f32 {
    let t = room.light.x * 1.9 - 0.18 * i;
    if t <= 0.0 { return 0.0; }
    let on = select(1.0, step(0.45, hash(vec2<f32>(floor(t * 26.0), i))) * 0.8, t < 0.30);
    return on * room.light.y;
}

const WARM = vec3<f32>(1.0, 0.80, 0.58);
const COOL = vec3<f32>(0.075, 0.125, 0.24);

// Half as wide as each lamp.
const WIDE = array<f32, 3>(0.20, 0.85, 0.20);

// How much of a lamp a ray that goes up from here meets.
fn lamps_seen(p: vec3<f32>, r: vec3<f32>, soft: f32) -> f32 {
    if r.y <= 0.02 { return 0.0; }
    let hit = p + r * (4.85 - p.y) / r.y;
    var sum = 0.0;
    for (var i = 0; i < 3; i++) {
        let d = abs(hit.x - (f32(i) * 4.2 - 4.2)) - WIDE[i];
        sum += (1.0 - smoothstep(-soft, soft, d)) * lamp(f32(i));
    }
    return sum * smoothstep(-6.0, -5.0, hit.z) * smoothstep(8.5, 7.5, hit.z);
}

// What three long lamps, a wall of light to the right and the evening in the window give to this spot.
fn light_at(p: vec3<f32>, n: vec3<f32>) -> vec3<f32> {
    var sum = 0.0;
    for (var i = 0; i < 3; i++) {
        let x = f32(i) * 4.2 - 4.2;
        let way = vec3<f32>(clamp(p.x, x - WIDE[i], x + WIDE[i]), 4.9, clamp(p.z, -5.5, 8.0)) - p;
        let r = length(way);
        sum += max(dot(n, way / r) + 0.08, 0.0) * clamp(way.y / r + 0.12, 0.0, 1.0) / max(r, 0.4) * lamp(f32(i)) * (0.75 + WIDE[i]);
    }
    let side = vec3<f32>(8.7, 2.2, clamp(p.z, -3.0, 5.0)) - p;
    let s = length(side);
    let panel = max(dot(n, side / s) + 0.1, 0.0) * max(side.x / s, 0.0) / (1.0 + s * 0.6) * lamp(3.0) * 1.3;
    let out_ = vec3<f32>(clamp(p.x, -6.5, 6.5), 2.3, -9.0) - p;
    let w = length(out_);
    let window = max(dot(n, out_ / w) + 0.15, 0.0) * 2.6 / (1.0 + w * w * 0.10);
    return WARM * (sum * 0.95 + panel) + COOL * window + vec3<f32>(0.010, 0.013, 0.020);
}

// The bay in the evening, with an island and its lighthouse.
fn outside(dir: vec3<f32>) -> vec3<f32> {
    let turn = dir.x / max(-dir.z, 0.05);
    let high = dir.y / max(-dir.z, 0.05);
    let up = abs(high);
    let glow = exp(-pow((turn + 0.20) * 1.5, 2.0));
    // The last of the sun lies on the horizon, the night is above it.
    var sky = mix(vec3<f32>(1.0, 0.40, 0.13) * (0.45 + 0.85 * glow), vec3<f32>(0.36, 0.17, 0.20), smoothstep(0.0, 0.042, up));
    sky = mix(sky, vec3<f32>(0.060, 0.105, 0.215), smoothstep(0.022, 0.105, up));
    sky = mix(sky, vec3<f32>(0.022, 0.045, 0.110), smoothstep(0.08, 0.24, up));
    let streak = fbm(vec2<f32>(turn * 3.0 + 4.0, up * 44.0));
    sky = mix(sky, vec3<f32>(0.80, 0.25, 0.16) * (0.30 + glow * 0.9), smoothstep(0.50, 0.80, streak) * smoothstep(0.0, 0.03, up) * (1.0 - smoothstep(0.05, 0.16, up)) * 0.7);
    let stars = hash(floor(vec2<f32>(turn, up) * 420.0));
    sky += vec3<f32>(0.5, 0.6, 0.75) * step(0.9965, stars) * smoothstep(0.10, 0.18, up) * (0.7 + 0.3 * sin(globals.time * 2.0 + stars * 9000.0)) * smoothstep(0.5, 0.1, length(fract(vec2<f32>(turn, up) * 420.0) - 0.5));
    if high < 0.0 {
        let ripple = noise(vec2<f32>(turn * 40.0 / (0.03 + up), 1.6 / (0.012 + up) + globals.time * 0.5));
        let water = sky * mix(0.75, 0.42, smoothstep(0.0, 0.10, up)) + vec3<f32>(0.9, 0.42, 0.16) * smoothstep(0.62, 0.9, ripple) * glow * 0.55 * exp(-up * mix(9.0, 24.0, smoothstep(-2.0, -5.5, view.world_position.z)));
        return water;
    }
    // Woods on the islands, darker the nearer they are.
    let trees = noise(vec2<f32>(turn * 90.0, 1.0)) * 0.006 + noise(vec2<f32>(turn * 210.0, 3.0)) * 0.004;
    let far = 0.012 * smoothstep(0.02, 0.20, turn) * smoothstep(1.4, 0.6, turn) + trees * 0.6 * smoothstep(0.03, 0.12, turn);
    let near = 0.030 * smoothstep(-0.30, -0.62, turn) + trees * 1.8 * smoothstep(-0.30, -0.40, turn);
    sky = mix(sky, vec3<f32>(0.075, 0.070, 0.095), 1.0 - smoothstep(far, far + 0.0015, high));
    sky = mix(sky, vec3<f32>(0.018, 0.022, 0.030), 1.0 - smoothstep(near, near + 0.0015, high));
    let tower = max(abs(turn - 0.33) - 0.0030 + high * 0.02, high - 0.050);
    sky = mix(sky, vec3<f32>(0.05, 0.045, 0.06), 1.0 - smoothstep(0.0, 0.0012, tower));
    let beat = pow(max(cos(globals.time * 1.05), 0.0), 40.0);
    sky += vec3<f32>(1.0, 0.85, 0.55) * beat * (0.0000085 / (pow(turn - 0.33, 2.0) + pow(high - 0.052, 2.0) + 0.0000022));
    return sky;
}

// Flat layers of limestone, laid without much order.
fn stone(q: vec2<f32>) -> vec4<f32> {
    let row = floor(q.y / 0.145 + 0.35 * noise(vec2<f32>(q.x * 0.35, 1.0)));
    let y = fract(q.y / 0.145 + 0.35 * noise(vec2<f32>(q.x * 0.35, 1.0)));
    let wide = 0.45 + 0.55 * hash(vec2<f32>(row, 5.0));
    let x = q.x / wide + hash(vec2<f32>(row, 9.0)) * 7.0;
    let one = vec2<f32>(floor(x), row);
    let e = min(min(fract(x), 1.0 - fract(x)) * wide, min(y, 1.0 - y) * 0.145);
    let joint = smoothstep(0.004, 0.017, e + (noise(q * 26.0) - 0.5) * 0.010);
    let tone = 0.62 + 0.55 * hash(one + 3.0);
    let grain = 0.72 + 0.56 * fbm(q * vec2<f32>(5.0, 17.0) + hash(one) * 40.0);
    let warm = hash(one + 17.0);
    return vec4<f32>(mix(vec3<f32>(0.36, 0.34, 0.30), vec3<f32>(0.40, 0.33, 0.24), warm) * tone * grain * mix(0.22, 1.0, joint), joint);
}

fn box(q: vec2<f32>, half_: vec2<f32>, r: f32) -> f32 {
    let d = abs(q) - half_ + r;
    return length(max(d, vec2<f32>(0.0))) + min(max(d.x, d.y), 0.0) - r;
}

@fragment
fn fragment(in: VertexOutput) -> @location(0) vec4<f32> {
@if(VERTEX_COLORS)
    let tag = in.color;
@if(!VERTEX_COLORS)
    let tag = vec4<f32>(0.0);
    let what = i32(round(tag.a * 32.0));
    var p = in.world_position.xyz;
    var n = normalize(in.world_normal);
    var eye = view.world_position;
    let under = room.light.z > 0.5;
    if under {
        p.y = -p.y;
        n.y = -n.y;
        eye.y = -eye.y;
    }
    let v = normalize(eye - p);
    if dot(n, v) < 0.0 { n = -n; }

    var color = vec3<f32>(0.0);
    var alpha = 1.0;
    if what == LAMP {
        let on = lamp(tag.r * 8.0);
        color = mix(vec3<f32>(0.05), vec3<f32>(1.0, 0.86, 0.68) * 9.0, on);
    } else if what == PANEL {
        let cell = abs(fract(vec2<f32>(p.z, p.y) / vec2<f32>(1.6, 1.3)) - 0.5);
        let frame = smoothstep(0.485, 0.475, max(cell.x, cell.y));
        color = vec3<f32>(1.0, 0.85, 0.66) * mix(0.05, 1.9, frame) * lamp(3.0) + 0.01;
    } else if what == SEA {
        color = outside(-v);
        // The panes mirror the lamps a little.
        color += WARM * 0.16 * lamps_seen(p, reflect(-v, vec3<f32>(0.0, 0.0, 1.0)), 0.05);
    } else if what == FLOOR {
        let q = p.xz;
        let r = length(q);
        let turned = vec2<f32>(q.x * room.car.y - q.y * room.car.x, q.x * room.car.x + q.y * room.car.y);
        // The car keeps the light from the floor below it, most of all where its tyres stand.
        let body = box(turned, room.car.zw, 0.35);
        let tyre = box(abs(turned) - vec2<f32>(0.82, 1.3), vec2<f32>(0.13, 0.20), 0.06);
        var shade = mix(0.10, 1.0, smoothstep(-0.45, 0.85, body));
        shade *= mix(0.25, 1.0, smoothstep(-0.05, 0.10, tyre));
        let wear = fbm(q * 1.3 + 3.0);
        let fine = fbm(q * 9.0);
        var base = vec3<f32>(0.050, 0.049, 0.048) * (0.65 + 0.7 * wear) * (0.85 + 0.3 * fine);
        // Slabs with a thin gap.
        let slab = abs(fract(q / 3.0) - 0.5) * 3.0;
        let gap = smoothstep(1.488, 1.497, max(slab.x, slab.y)) * step(2.75, r);
        base *= 1.0 - 0.75 * gap;
        var glow = vec3<f32>(0.0);
        var gloss = mix(0.30, 0.62, smoothstep(0.35, 0.65, wear)) * (1.0 - gap);
        if r < 2.75 {
            // The table the car turns on is a stopwatch: a hundred marks, and each tenth one is longer.
            base = vec3<f32>(0.020, 0.021, 0.023) * (0.9 + 0.2 * noise(vec2<f32>(r * 90.0, 1.0)));
            gloss = 0.60;
            let turn = atan2(turned.x, -turned.y) / 6.2831853 * 100.0;
            let i = round(turn);
            let off = abs(turn - i) / 100.0 * 6.2831853 * r;
            let tenth = abs(i % 10.0) < 0.5;
            let w = fwidth(r) + 0.001;
            let mark = (1.0 - smoothstep(0.006, 0.006 + w, off - select(0.0, 0.008, tenth))) * smoothstep(select(2.50, 2.34, tenth) - w, select(2.50, 2.34, tenth), r) * (1.0 - smoothstep(2.60, 2.60 + w, r));
            base = mix(base, select(vec3<f32>(0.36, 0.35, 0.33), vec3<f32>(0.70, 0.12, 0.06), tenth), mark);
            gloss *= 1.0 - mark * 0.6;
        }
        let ring = 1.0 - smoothstep(0.010, 0.020 + fwidth(r), abs(r - 2.78));
        glow += vec3<f32>(1.0, 0.62, 0.34) * ring * 2.4 * room.light.y * smoothstep(0.5, 1.0, room.light.x);
        shade += 0.0;
        let halo = exp(-abs(r - 2.78) * 7.0) * 0.16 * room.light.y * smoothstep(0.5, 1.0, room.light.x);
        color = base * (light_at(p, n) * shade + vec3<f32>(1.0, 0.62, 0.34) * halo * 3.0) + glow;
        let slant = 1.0 - clamp(dot(n, v), 0.0, 1.0);
        let mirror = (0.10 + 0.90 * pow(slant, 4.0)) * gloss * (1.0 - 0.8 * ring);
        alpha = 1.0 - mirror;
        // Far off the floor sinks into the picture of the room.
        return vec4<f32>(color, alpha);
    } else {
        var base = tag.rgb;
        var shine = 0.0;
        if what == STONE {
            let q = select(p.xy, p.zy, abs(n.x) > 0.5);
            let s = stone(q);
            base = s.rgb;
            // Edges of the stones catch the light from above.
            shine = 0.0;
        } else if what == WOOD {
            let q = vec2<f32>(p.x, p.z);
            let plank = floor(q.x / 0.19);
            let e = abs(fract(q.x / 0.19) - 0.5);
            base = vec3<f32>(0.115, 0.075, 0.045) * (0.6 + 0.7 * hash(vec2<f32>(plank, 2.0))) * (0.7 + 0.6 * fbm(vec2<f32>(q.x * 30.0, q.y * 1.7 + plank * 5.0)));
            base *= mix(0.25, 1.0, smoothstep(0.495, 0.46, e));
        } else if what == STEEL {
            base = tag.rgb;
            shine = 0.35;
        } else {
            shine = 0.15;
        }
        let corner = smoothstep(-0.1, 0.9, p.y) * 0.45 + 0.55;
        color = base * light_at(p, n) * corner;
        if shine > 0.0 {
            // Long glints of the lamps on edges and round things.
            color += WARM * shine * 0.5 * lamps_seen(p, reflect(-v, n), 0.4);
        }
    }
    if under { color *= exp(-0.42 * p.y); }
    return vec4<f32>(color, alpha);
}
