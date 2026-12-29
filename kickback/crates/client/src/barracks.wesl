import bevy_sprite_render::mesh2d::vertex_output::VertexOutput;

@if(SRGB_OUTPUT)
import bevy_render::color_operations::linear_to_srgb;
@if(OKLAB_OUTPUT)
import bevy_render::color_operations::linear_rgb_to_oklab;

struct Hut {
    // Seconds, 1 for the air in front of the soldier, how far the lamp is on, how far the eye has drifted sideways.
    info: vec4<f32>,
    // The bulb, the angle the lamp swings at, where the soldier stands.
    lamp: vec4<f32>,
}

@group(constants::MATERIAL_BIND_GROUP) @binding(0) var<uniform> hut: Hut;

// The soldier is 50 units high and stands at y 0. The picture shows y from -10 to 64.
const FOOT: f32 = 4.0;
const HORIZON: f32 = 26.0;
// How far the lamp hangs in front of the wall.
const LAMP_Z: f32 = 16.0;
const WARM: vec3<f32> = vec3<f32>(1.0, 0.61, 0.29);
const COLD: vec3<f32> = vec3<f32>(0.3, 0.48, 0.86);
const PANE: vec2<f32> = vec2<f32>(7.0, 43.5);
const PANE_HALF: vec2<f32> = vec2<f32>(6.0, 10.5);
// The way the light falls in through the window.
const FALL: vec2<f32> = vec2<f32>(0.42, -0.907);

struct Surf {
    color: vec3<f32>,
    normal: vec3<f32>,
    // How far it stands out from the wall.
    z: f32,
    gloss: f32,
}

fn hash(p: vec2<f32>) -> f32 {
    var q = fract(p * vec2<f32>(0.1031, 0.1030));
    q += dot(q, q.yx + 33.33);
    return fract((q.x + q.y) * q.x);
}

fn noise(p: vec2<f32>) -> f32 {
    let i = floor(p);
    let f = fract(p);
    let u = f * f * (3.0 - 2.0 * f);
    let low = mix(hash(i), hash(i + vec2<f32>(1.0, 0.0)), u.x);
    let high = mix(hash(i + vec2<f32>(0.0, 1.0)), hash(i + vec2<f32>(1.0, 1.0)), u.x);
    return mix(low, high, u.y);
}

fn box(p: vec2<f32>, c: vec2<f32>, h: vec2<f32>) -> f32 {
    let q = abs(p - c) - h;
    return length(max(q, vec2<f32>(0.0))) + min(max(q.x, q.y), 0.0);
}

// A bar with round ends.
fn bar(p: vec2<f32>, a: vec2<f32>, b: vec2<f32>, r: f32) -> f32 {
    let along = b - a;
    let t = clamp(dot(p - a, along) / dot(along, along), 0.0, 1.0);
    return length(p - a - along * t) - r;
}

fn fill(d: f32) -> f32 {
    return 1.0 - smoothstep(-0.05, 0.06, d);
}

// A box with its edges rounded over by w.
fn face(p: vec2<f32>, c: vec2<f32>, h: vec2<f32>, w: f32) -> vec3<f32> {
    let q = p - c;
    let e = smoothstep(h - vec2<f32>(w), h, abs(q)) * sign(q);
    return normalize(vec3<f32>(e, 0.75));
}

fn over(low: Surf, top: Surf, m: f32) -> Surf {
    return Surf(mix(low.color, top.color, m), mix(low.normal, top.normal, m), mix(low.z, top.z, m), mix(low.gloss, top.gloss, m));
}

// One board out of many across x: its tone, the tilt of its edge, and 0 in the gap beside it.
fn board(x: f32, along: f32, wide: f32, seed: f32) -> vec3<f32> {
    let id = floor(x / wide);
    let f = (x / wide - id) * wide;
    let own = hash(vec2<f32>(id, seed));
    let grain = noise(vec2<f32>(x * 2.6 + own * 90.0 + 0.8 * noise(vec2<f32>(x * 0.5, along * 0.14 + own * 30.0)), along * 0.11 + own * 70.0));
    let fine = noise(vec2<f32>(x * 13.0, along * 0.55 + own * 50.0));
    let edge = min(f, wide - f);
    let gap = smoothstep(0.03, 0.17, edge);
    let tilt = (smoothstep(0.55, 0.1, wide - f) - smoothstep(0.55, 0.1, f)) * 0.8;
    // Two nails hold each board.
    return vec3<f32>((0.62 + 0.5 * own) * (0.62 + 0.55 * grain + 0.22 * fine), tilt, gap);
}

fn man(p: vec2<f32>) -> f32 {
    let at = p - vec2<f32>(hut.lamp.w, 0.0);
    var d = length(at - vec2<f32>(1.5, 45.5)) - 4.4;
    d = min(d, bar(at, vec2<f32>(-0.5, 37.0), vec2<f32>(-1.0, 25.0), 5.4));
    d = min(d, bar(at, vec2<f32>(-1.5, 22.0), vec2<f32>(-4.0, 2.0), 2.5));
    d = min(d, bar(at, vec2<f32>(1.0, 22.0), vec2<f32>(4.5, 2.0), 2.5));
    return min(d, bar(at, vec2<f32>(3.0, 29.0), vec2<f32>(24.0, 31.0), 1.3));
}

// Where the light that reaches this point of the wall passes height h.
fn toward_lamp(p: vec2<f32>, h: f32) -> vec2<f32> {
    return mix(p, hut.lamp.xy, h / LAMP_Z);
}

fn dim(d: f32, soft: f32, strength: f32) -> f32 {
    return 1.0 - strength * (1.0 - smoothstep(-soft, soft, d));
}

// The share of the lamp that things in the room let through to the wall.
fn wall_shade(p: vec2<f32>) -> f32 {
    let far = toward_lamp(p, 5.0);
    let near = toward_lamp(p, 1.3);
    var s = dim(man(far), 1.5, 0.8);
    s *= dim(box(far, vec2<f32>(60.5, 26.5), vec2<f32>(8.5, 23.0)), 1.6, 0.8);
    s *= dim(box(far, vec2<f32>(43.0, 9.0), vec2<f32>(9.0, 6.0)), 1.6, 0.75);
    s *= dim(box(far, vec2<f32>(43.0, 17.6), vec2<f32>(7.0, 5.0)), 1.2, 0.7);
    s *= dim(box(near, PANE, PANE_HALF + vec2<f32>(1.4)), 0.5, 0.6);
    s *= dim(box(near, vec2<f32>(43.0, 46.3), vec2<f32>(11.6, 8.4)), 0.6, 0.7);
    return s;
}

fn lamp_light(p: vec2<f32>, s: Surf) -> f32 {
    let to = vec3<f32>(hut.lamp.xy, LAMP_Z) - vec3<f32>(p, s.z);
    let d = length(to);
    let dir = to / d;
    // The shade keeps the light off everything above it.
    let axis = vec2<f32>(sin(hut.lamp.z), -cos(hut.lamp.z));
    let cone = 0.035 + smoothstep(-0.02, 0.5, dot(-dir.xy, axis));
    let shine = pow(max(dot(s.normal, normalize(dir + vec3<f32>(0.0, 0.0, 1.0))), 0.0), 26.0) * s.gloss;
    return 3.7 * hut.info.z * cone * (max(dot(s.normal, dir), 0.0) + shine) / (1.0 + d * d / 430.0);
}

fn window_light(p: vec2<f32>, s: Surf) -> f32 {
    let to = vec3<f32>(PANE, 3.0) - vec3<f32>(p, s.z);
    let d = length(to);
    return 0.62 * (0.35 + 0.65 * max(dot(s.normal, to / d), 0.0) + 0.6 * max(-s.normal.x, 0.0)) * exp(-d / 26.0);
}

// Dusk over the firs behind the panes.
fn outside(p: vec2<f32>) -> vec3<f32> {
    let q = (p - PANE) / PANE_HALF;
    let x = p.x + hut.info.w * 1.6;
    var c = mix(vec3<f32>(0.34, 0.42, 0.56), vec3<f32>(0.06, 0.13, 0.32), smoothstep(-0.75, 0.9, q.y));
    c += vec3<f32>(0.42, 0.2, 0.08) * exp(-pow((q.y + 0.72) * 4.2, 2.0));
    for (var i = 0; i < 2; i++) {
        let k = f32(i);
        let step = 1.9 + 1.0 * k;
        let id = floor((x + k * 0.7) / step);
        let own = hash(vec2<f32>(id, 3.0 + k));
        let off = abs(x + k * 0.7 - (id + 0.5) * step);
        let top = -0.55 + 0.42 * own - 0.24 * k;
        let tier = 0.13 * fract((q.y + own) * 7.0);
        let tree = smoothstep(0.03, -0.03, q.y - top + (off * 0.62 + tier * off) * (0.62 + 0.3 * own));
        c = mix(c, mix(vec3<f32>(0.075, 0.115, 0.17), vec3<f32>(0.022, 0.034, 0.05), k), tree);
    }
    // Grime in the corners of each pane and one long streak of sky in the glass.
    let grime = noise(p * 1.4) * 0.6 + noise(p * 5.0) * 0.4;
    let corner = smoothstep(0.25, 1.0, max(abs(q.x), abs(q.y)));
    c = mix(c, vec3<f32>(0.1, 0.13, 0.17), corner * grime * 0.7);
    return c + vec3<f32>(0.05, 0.08, 0.13) * smoothstep(0.5, 0.0, abs(q.x * 0.8 + q.y * 0.6 - 0.2));
}

fn steel(p: vec2<f32>, c: vec3<f32>) -> vec3<f32> {
    let wear = noise(p * 2.2) * 0.6 + noise(p * 9.0) * 0.4;
    return mix(c * (0.75 + 0.45 * wear), vec3<f32>(0.11, 0.06, 0.035), smoothstep(0.72, 0.86, wear) * 0.6);
}

fn wall(p: vec2<f32>) -> vec4<f32> {
    let b = board(p.x + 1.7, p.y, 5.6, 1.0);
    var s = Surf(vec3<f32>(0.215, 0.125, 0.07) * b.x * (0.2 + 0.8 * b.z), normalize(vec3<f32>(b.y, 0.0, 1.0)), 0.0, 0.1);
    let nail = vec2<f32>(abs(fract((p.x + 1.7) / 5.6) - 0.5) * 5.6 - 1.5, abs(p.y - 31.0) - 4.6);
    s.color *= 1.0 - 0.75 * fill(length(nail) - 0.2);
    // A rail holds the boards, and a skirting board ends them.
    let r = board(p.y + 200.0, p.x, 2.6, 4.0);
    let wood = vec3<f32>(0.17, 0.095, 0.052);
    s = over(s, Surf(wood * (0.8 + 0.3 * r.x), face(p, vec2<f32>(0.0, 31.0), vec2<f32>(200.0, 1.3), 0.5), 0.8, 0.12), fill(abs(p.y - 31.0) - 1.3));
    s = over(s, Surf(wood * 0.8 * (0.8 + 0.3 * r.x), face(p, vec2<f32>(0.0, 5.4), vec2<f32>(200.0, 1.6), 0.5), 0.8, 0.12), fill(abs(p.y - 5.4) - 1.6));
    // Under the rail and in the corner at the floor it is dark.
    s.color *= 1.0 - 0.55 * smoothstep(2.2, 0.0, 29.7 - p.y) * step(p.y, 29.7);
    var glow = vec3<f32>(0.0);

    // The bunk at the far left.
    let blanket = box(p, vec2<f32>(-37.0, 14.0), vec2<f32>(25.0, 2.6)) - 0.8;
    let fold = noise(vec2<f32>(p.x * 0.7, p.y * 0.35));
    s = over(s, Surf(vec3<f32>(0.08, 0.09, 0.055) * (0.6 + 0.8 * fold), normalize(vec3<f32>(fold - 0.5, smoothstep(13.0, 17.0, p.y), 0.8)), 6.0, 0.0), fill(blanket));
    s = over(s, Surf(vec3<f32>(0.3, 0.29, 0.26), normalize(vec3<f32>(0.2, 0.6, 0.8)), 6.0, 0.0), fill(box(p, vec2<f32>(-19.0, 18.3), vec2<f32>(4.8, 1.0)) - 0.9));
    let post = min(box(p, vec2<f32>(-10.6, 17.0), vec2<f32>(0.85, 14.0)), box(p, vec2<f32>(-37.0, 10.0), vec2<f32>(26.0, 0.9)));
    s = over(s, Surf(steel(p, vec3<f32>(0.07, 0.085, 0.08)), face(p, vec2<f32>(-10.6, 17.0), vec2<f32>(0.85, 14.0), 0.8), 7.0, 0.5), fill(post));

    // The window: its frame, the panes and the cross bars.
    s = over(s, Surf(vec3<f32>(0.2, 0.165, 0.125) * (0.7 + 0.5 * noise(p * vec2<f32>(3.0, 0.7))), face(p, PANE, PANE_HALF + vec2<f32>(1.4), 0.5), 1.3, 0.2), fill(box(p, PANE, PANE_HALF + vec2<f32>(1.4))));
    s = over(s, Surf(vec3<f32>(0.23, 0.19, 0.145), normalize(vec3<f32>(0.0, 0.7, 0.7)), 2.4, 0.2), fill(box(p, vec2<f32>(PANE.x, PANE.y - 12.2), vec2<f32>(8.4, 0.5))));
    let glass = fill(box(p, PANE, PANE_HALF)) * smoothstep(0.32, 0.4, abs(p.x - PANE.x)) * smoothstep(0.32, 0.4, abs(abs(p.y - PANE.y) - 3.5));
    s = over(s, Surf(vec3<f32>(0.0), vec3<f32>(0.0, 0.0, 1.0), 0.0, 0.0), glass);
    glow += outside(p) * glass;

    // The rack: a dark board, two posts with pegs, and the shade of the guns that lie on them.
    let rack = vec2<f32>(43.0, 46.3);
    let panel = board(p.y + 0.9, p.x, 4.2, 8.0);
    var hung = 1.0;
    for (var i = 0; i < 3; i++) {
        let at = toward_lamp(p, 1.0);
        let y = 51.4 - 5.3 * f32(i);
        hung *= dim(min(bar(at, vec2<f32>(34.5, y - 0.6), vec2<f32>(51.0, y), 0.7), bar(at, vec2<f32>(39.5, y - 1.0), vec2<f32>(39.0, y - 3.0), 0.8)), 0.55, 0.7);
    }
    s = over(s, Surf(vec3<f32>(0.125, 0.072, 0.042) * panel.x * (0.3 + 0.7 * panel.z) * hung, face(p, rack, vec2<f32>(11.6, 8.4), 0.5), 1.3, 0.25), fill(box(p, rack, vec2<f32>(11.6, 8.4)) - 0.1));
    let rail = min(box(p, vec2<f32>(37.0, rack.y), vec2<f32>(0.8, 7.6)), box(p, vec2<f32>(48.6, rack.y), vec2<f32>(0.8, 7.6)));
    let side = select(48.6, 37.0, p.x < 43.0);
    s = over(s, Surf(vec3<f32>(0.23, 0.14, 0.078) * (0.7 + 0.5 * noise(p * vec2<f32>(4.0, 0.6))) * mix(1.0, hung, 0.8), face(p, vec2<f32>(side, rack.y), vec2<f32>(0.8, 7.6), 0.4), 2.0, 0.2), fill(rail));

    // The locker stands open: a coat on its rail, a helmet on the shelf, the door swung out to the left.
    let paint = vec3<f32>(0.085, 0.115, 0.095);
    let at = vec2<f32>(62.5, 26.5);
    s = over(s, Surf(steel(p, paint), face(p, at, vec2<f32>(7.5, 23.0), 0.5), 8.0, 0.5), fill(box(p, at, vec2<f32>(7.5, 23.0)) - 0.2));
    let hollow = fill(box(p, vec2<f32>(62.7, 26.8), vec2<f32>(6.5, 21.6)));
    let inside = smoothstep(55.5, 61.0, p.x) * smoothstep(49.5, 44.0, p.y);
    s = over(s, Surf(steel(p, paint) * (0.1 + 0.4 * inside), vec3<f32>(-0.3, 0.0, 0.95), 1.0, 0.0), hollow);
    let long = clamp((40.5 - p.y) / 25.0, 0.0, 1.0);
    let hem = 0.5 * noise(vec2<f32>(p.x * 1.1, 2.0));
    let coat = max(abs(p.x - 62.5) - (2.4 + 1.9 * smoothstep(0.0, 0.14, long) + 0.8 * long), max(p.y - 40.6 + 0.35 * abs(p.x - 62.5), 15.0 + hem - p.y));
    let drape = sin(p.x * 2.6 + 1.2 * noise(vec2<f32>(p.x, p.y * 0.12)));
    let open = smoothstep(0.35, 0.1, abs(p.x - 62.9 - 0.02 * (p.y - 28.0)));
    s = over(s, Surf(vec3<f32>(0.17, 0.145, 0.082) * (0.72 + 0.28 * drape) * (1.0 - 0.6 * open) * (0.45 + 0.55 * inside), normalize(vec3<f32>(drape * 0.6 - 0.2, 0.1, 0.9)), 6.0, 0.0), fill(coat) * hollow);
    let button = length(vec2<f32>(abs(p.x - 62.3) - 1.1, abs(p.y - 30.0 - 4.0 * round((p.y - 30.0) / 4.0)))) - 0.26;
    s = over(s, Surf(vec3<f32>(0.5, 0.34, 0.12), vec3<f32>(-0.4, 0.4, 0.8), 6.5, 1.0), fill(button) * step(24.0, p.y) * step(p.y, 36.0) * hollow);
    s = over(s, Surf(steel(p, paint) * 0.9, vec3<f32>(0.0, 0.5, 0.85), 7.0, 0.4), fill(abs(p.y - 42.6) - 0.35) * hollow);
    let dome = max(length((p - vec2<f32>(62.4, 43.2)) * vec2<f32>(0.86, 1.0)) - 3.3, 42.9 - p.y);
    s = over(s, Surf(vec3<f32>(0.1, 0.115, 0.07) * (0.8 + 0.3 * noise(p * 7.0)), normalize(vec3<f32>((p.x - 62.4) * 0.3, (p.y - 43.2) * 0.3, 0.7)), 6.0, 0.35), fill(dome) * hollow);
    let door = box(p, vec2<f32>(53.8, 26.5 + (p.x - 53.8) * 0.12 * sign(p.y - 26.5) * -1.0), vec2<f32>(1.25, 23.0));
    let vent = fill(abs(abs(p.x - 53.8)) - 0.75) * fill(abs(fract(p.y / 1.1) - 0.5) * 1.1 - 0.2) * step(40.0, p.y) * step(p.y, 46.0);
    s = over(s, Surf(steel(p + vec2<f32>(9.0, 0.0), paint * 1.15) * (1.0 - 0.8 * vent), normalize(vec3<f32>(-0.75, 0.0, 0.66)), 11.0, 0.6), fill(door));

    // The footlocker with the medal case on it.
    let chest = vec2<f32>(43.0, 8.3);
    let lid = board(p.y + 0.4, p.x, 3.3, 11.0);
    s = over(s, Surf(vec3<f32>(0.13, 0.125, 0.07) * lid.x * (0.4 + 0.6 * lid.z), face(p, chest, vec2<f32>(9.0, 5.0), 0.6), 7.0, 0.15), fill(box(p, chest, vec2<f32>(9.0, 5.0)) - 0.2));
    let iron = min(abs(abs(p.x - chest.x) - 7.0) - 0.5, abs(p.y - 10.6) - 0.16);
    s = over(s, Surf(steel(p, vec3<f32>(0.075, 0.075, 0.07)), face(p, chest, vec2<f32>(9.0, 5.0), 0.6), 7.4, 0.8), fill(max(iron, box(p, chest, vec2<f32>(9.0, 5.0)) - 0.25)));
    s = over(s, Surf(vec3<f32>(0.3, 0.2, 0.08), normalize(vec3<f32>(0.1, 0.4, 0.8)), 8.0, 1.0), fill(box(p, vec2<f32>(43.0, 10.2), vec2<f32>(0.7, 0.95))));
    let case_at = vec2<f32>(43.0, 18.2);
    s = over(s, Surf(vec3<f32>(0.2, 0.085, 0.04) * (0.75 + 0.4 * noise(p * vec2<f32>(0.8, 5.0))), face(p, case_at, vec2<f32>(7.0, 4.7), 0.5), 7.5, 0.7), fill(box(p, case_at, vec2<f32>(7.0, 4.7))));
    let felt = box(p, case_at, vec2<f32>(6.2, 3.9));
    s = over(s, Surf(vec3<f32>(0.028, 0.052, 0.045) * (0.8 + 0.4 * hash(floor(p * 9.0))) * (0.45 + 0.55 * smoothstep(0.0, 1.0, -felt)), vec3<f32>(0.0, 0.0, 1.0), 6.5, 0.0), fill(felt));

    // Two boots, side by side.
    for (var i = 0; i < 2; i++) {
        let q = p - vec2<f32>(28.6 + 3.1 * f32(i), 1.4 + 1.1 * f32(i));
        let boot = min(box(q, vec2<f32>(0.0, 4.4), vec2<f32>(1.25, 3.4)) - 0.35, max(length((q - vec2<f32>(1.1, 0.2)) * vec2<f32>(0.62, 1.0)) - 1.9, -q.y));
        let lace = fill(abs(fract(q.y * 1.1) - 0.5) - 0.13) * step(2.0, q.y) * step(q.y, 7.2) * smoothstep(0.2, 0.8, q.x);
        s = over(s, Surf(mix(vec3<f32>(0.045, 0.028, 0.02), vec3<f32>(0.16, 0.12, 0.08), lace) * (0.7 + 0.5 * noise(q * 2.5)), normalize(vec3<f32>(q.x * 0.45, 0.25, 0.7)), 10.0, 0.9), fill(boot));
        s = over(s, Surf(vec3<f32>(0.02), vec3<f32>(0.0, 0.0, 1.0), 10.0, 0.0), fill(box(q, vec2<f32>(1.0, 0.0), vec2<f32>(2.9, 0.3))));
    }

    // The beam under the roof.
    let beam = board(p.y * 1.0 + 3.0, p.x, 9.0, 21.0);
    s = over(s, Surf(wood * 0.9 * beam.x, normalize(vec3<f32>(0.0, -0.8 * smoothstep(63.0, 61.0, p.y), 0.7)), 5.0, 0.0), fill(61.0 - p.y));

    let shade = mix(wall_shade(p), 1.0, smoothstep(2.0, 5.0, s.z));
    var c = s.color * (WARM * lamp_light(p, s) * shade + COLD * window_light(p, s) + vec3<f32>(0.021, 0.026, 0.038)) + glow;
    c += COLD * 0.055 * exp(-max(box(p, PANE, PANE_HALF), 0.0) * 0.2);
    return vec4<f32>(c, 1.0);
}

fn ground(p: vec2<f32>) -> vec3<f32> {
    // Boards that run toward the eye.
    let k = (HORIZON - FOOT) / (HORIZON - p.y);
    let x = (p.x + hut.info.w * (1.0 - k) - 8.0) * k + 8.0;
    let deep = 60.0 * (1.0 - k);
    let b = board(x + 60.0, deep * 1.6, 5.2, 31.0);
    let ends = smoothstep(0.0, 0.03, abs(fract(deep / 40.0 + hash(vec2<f32>(floor((x + 60.0) / 5.2), 6.0))) - 0.5) - 0.004);
    let color = vec3<f32>(0.19, 0.118, 0.07) * b.x * (0.25 + 0.75 * b.z * ends);
    let smooth_wood = 0.5 + 0.5 * noise(vec2<f32>(x * 1.5, deep * 0.2));

    let pool = (p - vec2<f32>(hut.lamp.x - 2.0, -2.5)) / vec2<f32>(34.0, 11.0);
    var lit = 1.55 * hut.info.z * exp(-dot(pool, pool));
    let at = p - vec2<f32>(hut.lamp.w, 0.0);
    // Each man and thing stands in its own shade. The lamp hangs to the right, so the long shade falls to the left.
    let long = (at + vec2<f32>(13.0, 0.9)) / vec2<f32>(17.0, 2.2);
    let feet = (at + vec2<f32>(0.0, 0.5)) / vec2<f32>(9.0, 1.5);
    lit *= 1.0 - 0.62 * exp(-dot(long, long) * 1.3);
    var dark = 1.0 - 0.8 * exp(-dot(feet, feet) * 1.4);
    let boots = (p - vec2<f32>(31.0, 1.2)) / vec2<f32>(5.0, 1.1);
    dark *= 1.0 - 0.75 * exp(-dot(boots, boots) * 1.4);
    dark *= dim(box(p, vec2<f32>(42.0, 3.2), vec2<f32>(9.5, 0.6)), 1.5, 0.8);
    dark *= dim(box(p, vec2<f32>(60.0, 3.2), vec2<f32>(9.0, 0.7)), 1.7, 0.85);
    dark *= dim(box(p, vec2<f32>(-37.0, 3.6), vec2<f32>(27.0, 1.8)), 2.0, 0.9);
    dark *= 1.0 - 0.6 * smoothstep(1.7, 0.0, FOOT - p.y);

    // The window on the floor, pane by pane, and its long mirror picture in the worn wood.
    let q = vec2<f32>((p.x - 28.0 + (p.y + 2.6) * 0.9) / 7.0, (p.y + 2.6) / 3.3);
    let panes = smoothstep(1.06, 0.9, max(abs(q.x), abs(q.y))) * smoothstep(0.02, 0.13, abs(q.x)) * smoothstep(0.02, 0.13, abs(abs(q.y) - 0.34));
    let mirror = exp(-pow((p.x - PANE.x) / 6.5, 2.0)) * smoothstep(FOOT, -2.0, p.y) * smooth_wood;
    let cold = COLD * (0.5 * panes + 0.1);
    return color * (WARM * lit + cold + vec3<f32>(0.018, 0.022, 0.032)) * dark + COLD * mirror * 0.075 * dark + WARM * lit * dark * smooth_wood * 0.03;
}

// The lamp: its cord, the enamel shade and the bulb under it. rgb with how much it covers.
fn lamp_body(p: vec2<f32>) -> vec4<f32> {
    let turn = vec2<f32>(cos(hut.lamp.z), sin(hut.lamp.z));
    let r = p - hut.lamp.xy;
    let q = vec2<f32>(r.x * turn.x + r.y * turn.y, r.y * turn.x - r.x * turn.y);
    var out = vec4<f32>(0.012, 0.011, 0.01, fill(abs(q.x) - 0.17) * step(3.0, q.y));
    let wide = mix(6.2, 1.1, pow(clamp(q.y / 3.9, 0.0, 1.0), 0.72));
    let shade = fill(max(abs(q.x) - wide, max(-q.y, q.y - 3.9)));
    let round = q.x / wide;
    let enamel = vec3<f32>(0.035, 0.085, 0.065) * (0.45 + 0.8 * smoothstep(0.9, -0.5, round)) + COLD * 0.16 * smoothstep(-0.55, -0.95, round) + vec3<f32>(0.1) * exp(-pow((round + 0.35) * 7.0, 2.0));
    out = mix(out, vec4<f32>(enamel, 1.0), shade);
    out = mix(out, vec4<f32>(0.03, 0.03, 0.028, 1.0), fill(box(q, vec2<f32>(0.0, 4.4), vec2<f32>(0.75, 0.8)) - 0.15));
    let mouth = fill((length(q * vec2<f32>(1.0, 7.0)) - 6.2) * 0.4);
    out = mix(out, vec4<f32>(vec3<f32>(1.0, 0.72, 0.42) * (0.12 + 1.3 * hut.info.z * exp(-abs(q.x) * 0.22)), 1.0), mouth);
    let bulb = fill(length((q + vec2<f32>(0.0, 0.7)) * vec2<f32>(1.0, 0.85)) - 1.15);
    return mix(out, vec4<f32>(vec3<f32>(0.2, 0.17, 0.12) + vec3<f32>(3.2, 2.5, 1.6) * hut.info.z, 1.0), bulb);
}

fn beam(p: vec2<f32>) -> f32 {
    let r = p - PANE;
    let along = dot(r, FALL);
    let across = dot(r, vec2<f32>(-FALL.y, FALL.x));
    // The cross bars cut the light in two and leave thin streaks.
    let streak = 0.72 + 0.28 * noise(vec2<f32>(across * 0.9, hut.info.x * 0.06)) - 0.4 * exp(-pow(across * 0.9, 2.0)) * exp(-max(along, 0.0) * 0.05);
    return smoothstep(10.2, 6.4, abs(across)) * smoothstep(-6.0, 6.0, along) * exp(-max(along, 0.0) / 42.0) * smoothstep(-9.0, 2.0, p.y) * streak;
}

fn cone(p: vec2<f32>) -> f32 {
    let r = p - hut.lamp.xy;
    let axis = vec2<f32>(sin(hut.lamp.z), -cos(hut.lamp.z));
    let along = dot(r, axis);
    let across = abs(r.x * axis.y - r.y * axis.x);
    return smoothstep(-0.5, 2.0, along) * smoothstep(1.0, 0.35, across / (6.0 + max(along, 0.0) * 0.62)) * exp(-max(along, 0.0) / 24.0) * hut.info.z;
}

// Dust that drifts through the light. The nearer layers are larger and move more with the eye.
fn dust(p: vec2<f32>) -> f32 {
    var sum = 0.0;
    for (var i = 0; i < 3; i++) {
        let k = f32(i);
        let size = 3.4 + 2.3 * k;
        let t = hut.info.x;
        let q = (p + vec2<f32>(hut.info.w * (2.0 + k) - t * (0.28 + 0.1 * k) + sin(t * 0.21 + k * 2.0) * 1.4, t * (0.16 + 0.07 * k) + cos(t * 0.17 + k) * 0.9)) / size;
        let id = floor(q);
        let own = vec2<f32>(hash(id + k * 19.0), hash(id.yx + 41.0 + k * 7.0));
        let spot = 0.2 + 0.6 * own + 0.12 * vec2<f32>(sin(t * (0.5 + own.y) + own.x * 6.3), cos(t * (0.4 + own.x) + own.y * 6.3));
        let r = 0.09 + 0.1 * own.x + 0.07 * k;
        sum += smoothstep(r, 0.0, length(fract(q) - spot) * size) * (0.4 + 0.6 * sin(t * 0.8 + own.y * 40.0)) * step(0.35, own.y) * (1.0 - 0.22 * k);
    }
    return max(sum, 0.0);
}

@fragment
fn fragment(in: VertexOutput) -> @location(0) vec4<f32> {
    let p = in.world_position.xy;
    let shaft = beam(p);
    let warm_air = cone(p);
    var color: vec4<f32>;
    if (hut.info.y > 0.5) {
        let near_bulb = length((p - hut.lamp.xy) * vec2<f32>(0.8, 1.0));
        let motes = dust(p);
        let light = COLD * shaft * (0.085 + 0.9 * motes) + WARM * (warm_air * (0.04 + 0.7 * motes) + hut.info.z * (0.26 * exp(-near_bulb * 0.42) + 0.075 * exp(-near_bulb * 0.09)));
        // The corners fall off to black. This one layer both darkens and adds light.
        let corner = (p - vec2<f32>(22.0, 28.0)) / vec2<f32>(76.0, 47.0);
        let dark = 0.72 * smoothstep(0.35, 1.5, dot(corner, corner));
        let a = clamp(max(dark, max(light.r, max(light.g, light.b))), 0.001, 1.0);
        color = vec4<f32>(light / a, a);
    } else {
        var c: vec3<f32>;
        if (p.y > FOOT) {
            c = wall(p).rgb;
        } else {
            c = ground(p);
            // The boots and the feet of the furniture stand on the floor in front of the wall.
            let low = wall(p);
            let stands = min(min(box(p, vec2<f32>(43.0, 6.0), vec2<f32>(9.1, 2.8)), box(p, vec2<f32>(62.5, 8.0), vec2<f32>(7.6, 4.6))), min(box(p, vec2<f32>(53.8, 8.0), vec2<f32>(1.25, 4.6)), box(p, vec2<f32>(-10.6, 8.0), vec2<f32>(0.85, 5.0))));
            var feet = fill(stands);
            for (var i = 0; i < 2; i++) {
                let q = p - vec2<f32>(28.6 + 3.1 * f32(i), 1.4 + 1.1 * f32(i));
                feet = max(feet, fill(min(max(length((q - vec2<f32>(1.1, 0.2)) * vec2<f32>(0.62, 1.0)) - 1.9, -q.y - 0.3), box(q, vec2<f32>(0.0, 4.4), vec2<f32>(1.6, 3.7)))));
            }
            c = mix(c, low.rgb, feet);
        }
        c += COLD * shaft * 0.045 + WARM * warm_air * 0.05;
        let l = lamp_body(p);
        c = mix(c, l.rgb, l.a);
        c = vec3<f32>(1.0) - exp(-c * 1.35);
        // Breaks up the bands in the dark parts.
        color = vec4<f32>(max(c + (hash(p * 91.7 + fract(hut.info.x) * 17.0) - 0.5) * 0.0035, vec3<f32>(0.0)), 1.0);
    }

@if(SRGB_OUTPUT)
    color = vec4(linear_to_srgb(color.rgb), color.a);
@if(OKLAB_OUTPUT)
    color = vec4(linear_rgb_to_oklab(color.rgb), color.a);
    return color;
}
