import bevy_pbr::render::{
    forward_io::{Vertex, VertexOutput, FragmentOutput, decompress_vertex},
    mesh_functions,
    mesh_view_bindings::view,
    view_transformations::position_world_to_clip,
    pbr_fragment::pbr_input_from_standard_material,
    pbr_functions::{apply_pbr_lighting, main_pass_post_lighting_processing},
    pbr_types::PbrInput,
};

//#livery

struct Car {
    to_car: mat4x4<f32>,
    // Metres driven, how bright lamps look, metres for each frame, seconds.
    drive: vec4<f32>,
    // What the wheels throw up, and how much of it is on the car.
    dust: vec4<f32>,
    // Snow, water, how bright the sun is, and the height of a floor that mirrors, or -999.
    cover: vec4<f32>,
    // Head lamps, tail lamps, brake lamps, how hot the brakes are.
    lights: vec4<f32>,
    // The colour of the head lamps, and how hot the pipes are.
    beam: vec4<f32>,
    // How far the spokes are gone in front and, in z, at the back. In the garage new paint has come as far back as y.
    // How much light comes up from a boost pad.
    more: vec4<f32>,
    // Windscreen, left, right and rear window: cracks, and gone from 1.
    panes: vec4<f32>,
    // Broken head lamps, how battered all of it is, and 1 without a front bumper, 2 without a rear one, 3 without both.
    hurt: vec4<f32>,
    // Knocks: the place on the car and how hard.
    knocks: array<vec4<f32>, 8>,
    // Three other cars: where the head lamps are and how bright, where they go, their colour.
    others: array<vec4<f32>, 9>,
    paint: Paint,
    // The paint before that.
    was: Paint,
};

@group(constants::MATERIAL_BIND_GROUP) @binding(100) var<uniform> car: Car;
@group(constants::MATERIAL_BIND_GROUP) @binding(101) var detail: texture_2d<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(102) var smooth_: sampler;
@group(constants::MATERIAL_BIND_GROUP) @binding(103) var digits: texture_2d<f32>;

var<private> look: Paint;

const PAINT = 0; const CARBON = 1; const TRIM = 2; const RUBBER = 3; const METAL = 4; const CHROME = 5; const CLOTH = 6;
const HEAD = 7; const TAIL = 8; const BRAKE = 9; const DISC = 10; const RIM = 11; const HELMET = 12; const SCREEN = 13;
const PIPE = 14; const GRILLE = 15; const GLASS = 16; const LENS = 17; const VEIL = 18; const RED = 19;

fn wave(x: f32) -> f32 {
    let i = floor(x);
    let t = fract(x);
    return mix(hash(vec3<f32>(i, 7.0, 3.0)).x, hash(vec3<f32>(i + 1.0, 7.0, 3.0)).x, t * t * (3.0 - 2.0 * t));
}

// How far outside a digit this spot is. The box of one is 1 high and 0.62 wide.
fn digit(n: f32, q: vec2<f32>) -> f32 {
    if n < 0.0 { return 1.0; }
    let edge = clamp(q, vec2<f32>(-0.38, -0.62), vec2<f32>(0.38, 0.62));
    let uv = vec2<f32>((n + 0.5 + edge.x / 0.80) / 10.0, 0.5 - edge.y / 1.28);
    return (textureSampleLevel(digits, smooth_, uv, 0.0).r - 0.5) * 0.5 + length(q - edge);
}

fn number(q: vec2<f32>) -> f32 {
    let n = look.number;
    if n.x < 0.0 { return digit(n.y, q); }
    return min(digit(n.x, q + vec2<f32>(0.33, 0.0)), digit(n.y, q - vec2<f32>(0.33, 0.0)));
}

// Where metal goes in a crash: in from the side of the knock, with sharp folds, a flat middle and a lip around it.
fn give(p: vec3<f32>) -> vec3<f32> {
    var sum = vec3<f32>(0.0);
    for (var i = 0; i < 8; i++) {
        let k = car.knocks[i];
        if k.w <= 0.0 { continue; }
        let r = length((p - k.xyz) * vec3<f32>(0.85, 1.05, 0.80)) / (0.30 + 0.55 * k.w);
        if r > 1.35 { continue; }
        let side = vec3<f32>(smoothstep(0.50, 0.85, abs(k.x)), smoothstep(0.35, 0.60, k.y), smoothstep(1.25, 1.75, abs(k.z)));
        let way = -normalize(side * vec3<f32>(sign(k.x), 1.0, sign(k.z)) + vec3<f32>(0.0, 0.02, 0.0));
        let q = p * vec3<f32>(6.5, 8.0, 5.5) + k.xyz * 3.7;
        let fold = abs(noise(q) * 2.0 - 1.0);
        let fine = abs(noise(q * 2.7 + 5.0) * 2.0 - 1.0);
        let flat_ = 1.0 - smoothstep(0.30, 1.0, r);
        let lip = smoothstep(0.78, 1.02, r) * (1.0 - smoothstep(1.02, 1.35, r));
        let deep = k.w * mix(0.10, 0.19, side.z);
        sum += way * deep * (flat_ * (0.62 + 0.60 * fold + 0.16 * fine) - lip * 0.13);
        sum.y += (fold - 0.5) * 0.030 * k.w * flat_;
    }
    // The tyres need their room.
    let tyre = length(vec2<f32>(abs(p.z) - 1.3, p.y + 0.14));
    return sum * (1.0 - 0.80 * (1.0 - smoothstep(0.38, 0.62, tyre)) * smoothstep(0.50, 0.62, abs(p.x)));
}

// How much a spot goes with the metal: the skin all the way, what is deep inside or belongs to the driver not at all.
fn gives(what: i32, p: vec3<f32>, red: f32) -> f32 {
    if what == PAINT || what == GLASS { return 1.0; }
    if what == RUBBER || what == METAL || what == CLOTH || what == DISC || what == HELMET || what == SCREEN || what == VEIL { return 0.0; }
    let out = max(smoothstep(0.42, 0.58, abs(p.x)), smoothstep(0.42, 0.58, abs(p.z) * 0.6));
    // The dark under the skin goes deeper, or it would come through.
    return out * select(1.0, 1.35, what == TRIM && red < 0.004);
}

@vertex
fn vertex(packed: Vertex) -> VertexOutput {
    let v = decompress_vertex(packed, packed.instance_index);
    let place = mesh_functions::get_world_from_local(packed.instance_index);
    var out: VertexOutput;
    var p = v.position;
    var n = v.normal;
@if(VERTEX_COLORS) {
    if car.hurt.z > 0.0 {
        let much = gives(i32(round(v.color.a * 32.0)), p, v.color.r);
        if much > 0.0 {
            let by = give(p) * much;
            if dot(by, by) > 1e-7 {
                // The new way it faces, from two steps along the metal.
                let e = 0.018;
                let s = normalize(cross(n, select(vec3<f32>(0.0, 1.0, 0.0), vec3<f32>(1.0, 0.0, 0.0), abs(n.y) > 0.9)));
                let t = cross(n, s);
                let a = s * e + give(p + s * e) * much - by;
                let b = t * e + give(p + t * e) * much - by;
                n = normalize(cross(a, b) + n * 1e-6);
                p += by;
            }
        }
    }
}
    let world = mesh_functions::mesh_position_local_to_world(place, vec4<f32>(p, 1.0));
    out.world_position = world;
    out.position = position_world_to_clip(world.xyz);
@if(VERTEX_NORMALS)
    out.world_normal = mesh_functions::mesh_normal_local_to_world(n, packed.instance_index);
@if(VERTEX_UVS_A)
    out.uv = v.uv;
@if(VERTEX_UVS_B)
    out.uv_b = v.uv_b;
@if(VERTEX_TANGENTS)
    out.world_tangent = mesh_functions::mesh_tangent_local_to_world(place, v.tangent, packed.instance_index);
@if(VERTEX_COLORS)
    out.color = v.color;
@if(VERTEX_OUTPUT_INSTANCE_INDEX)
    out.instance_index = packed.instance_index;
@if(VISIBILITY_RANGE_DITHER)
    out.visibility_range_dither = mesh_functions::get_visibility_range_dither_level(packed.instance_index, place[3]);
    return out;
}

// How deep the tread is cut: x along the tyre, y across it. `s` goes from -1 to 1 across, `a` around in turns.
fn tread(s: f32, a: f32, half_: f32, w: f32) -> vec2<f32> {
    let x = abs(s) * half_;
    if half_ > 0.195 {
        // A slick with a row of small wells that show how worn it is.
        let q = vec2<f32>(x - half_ * 0.45, (fract(a * 14.0) - 0.5) * 0.1616);
        return vec2<f32>(0.0, 1.0 - smoothstep(0.0045 - w, 0.0045 + w, length(q)));
    }
    if abs(half_ - 0.150) < 0.002 {
        // Blocks for gravel, one row beside the other.
        let u = s * 2.5 + 0.5;
        let odd = abs(floor(u)) % 2.0;
        let v = fract(a * 38.0 + odd * 0.5) - 0.5;
        let beside = (0.5 - abs(fract(u) - 0.5)) * half_ * 0.4;
        let before = (0.5 - abs(v)) * 0.0595;
        return vec2<f32>(1.0 - smoothstep(0.0045 - w, 0.0045 + w, beside), 1.0 - smoothstep(0.0065 - w, 0.0065 + w, before));
    }
    // Three grooves around it, and cuts that lean out to the shoulders.
    let rib = min(x, abs(x - half_ * 0.40));
    let v = fract(a * 54.0 + abs(s) * 1.7) - 0.5;
    let cut = (0.5 - abs(v)) * 0.0419;
    let out = smoothstep(0.42, 0.46, abs(s));
    return vec2<f32>(1.0 - smoothstep(0.0035 - w, 0.0035 + w, rib), (1.0 - smoothstep(0.0026 - w, 0.0026 + w, cut)) * out);
}

// Small lamps behind ribbed plastic. From far away it is 1 on the whole.
fn cells(p: vec3<f32>, size: f32) -> f32 {
    let q = fract(p.xy / size) - 0.5;
    let w = length(fwidth(p.xy)) / size;
    return mix(0.45 + 1.69 * exp(-9.0 * dot(q, q)), 1.0, smoothstep(0.25, 0.90, w));
}

// Where the two wipers of a windscreen have been.
fn wiped(p: vec3<f32>) -> f32 {
    var clean = 0.0;
    for (var i = 0; i < 2; i++) {
        let q = vec2<f32>(p.x - select(0.06, -0.42, i == 0), (p.z - look.top.w - 0.12) * 1.12);
        let r = length(q);
        let a = atan2(q.y, q.x);
        let arc = smoothstep(0.10, 0.12, r) * (1.0 - smoothstep(0.455, 0.470, r));
        clean = max(clean, arc * smoothstep(0.14, 0.18, a) * (1.0 - smoothstep(2.30, 2.36, a)));
    }
    return clean;
}

// Cracks around the place where a pane was hit: how milky it is here. The place is 0, and it grows with the damage.
fn star(q: vec2<f32>, much: f32, l: f32) -> f32 {
    let r = length(q);
    let turn = atan2(q.y, q.x) / 6.2831853;
    let w = 0.0011 + fwidth(q.x) + fwidth(q.y);
    let reach = 1.0 - smoothstep(0.55, 1.0, r / (0.10 + 1.05 * much) + 0.25 * noise(vec3<f32>(q * 9.0, l)));
    // Straight lines out with small bends, and rings that are broken off between them.
    let x = turn * 13.0 + (noise(vec3<f32>(q * 7.0, l + 4.0)) - 0.5) * 0.9;
    let ray = (0.5 - abs(fract(x) - 0.5)) * r * 0.483;
    let y = r * 9.0 + noise(vec3<f32>(floor(x) * 3.1, l, 2.0)) * 1.7;
    let ring = abs(fract(y) - 0.5) / 9.0;
    let there = step(0.40, hash(vec3<f32>(floor(x), floor(y), l)).x);
    let lines = max(1.0 - smoothstep(w * 0.5, w * 1.6, ray), (1.0 - smoothstep(w * 0.4, w * 1.3, ring)) * there * 0.8);
    let crushed = (1.0 - smoothstep(0.02, 0.05 + 0.10 * much, r)) * (0.45 + 0.5 * noise(vec3<f32>(q * 160.0, l)));
    return clamp(max(lines * reach * smoothstep(0.0, 0.05, much), crushed * smoothstep(0.05, 0.25, much)), 0.0, 1.0);
}

struct Skin {
    color: vec3<f32>,
    // 1 where the paint is that of a number plate or a digit, which never sparkles.
    flat_: f32,
};

fn painted(p: vec3<f32>, n: vec3<f32>) -> Skin {
    let main = look.main.rgb;
    let second = look.second.rgb;
    let how = pattern(i32(look.second.w), p, abs(n.y));
    var out: Skin;
    out.color = mix(mix(main, second, how.x), second, how.y);
    out.flat_ = 0.0;
    if look.number.y < 0.0 { return out; }
    let door = look.door;
    let top = look.top;
    // The same number reads right on both sides.
    var q = vec2<f32>((p.z - door.x) * -sign(p.x), p.y - door.y) / door.z;
    if abs(n.y) > 0.62 {
        q = vec2<f32>(p.x - top.x, top.y - p.z) / top.z;
        if top.z <= 0.0 { return out; }
    }
    if max(abs(q.x), abs(q.y)) > 1.3 { return out; }
    let plate = i32(look.rim.w);
    let chalk = vec3<f32>(0.80, 0.78, 0.72);
    let ink = vec3<f32>(0.012, 0.013, 0.016);
    var figure = chalk;
    let d = number(q);
    if plate == 1 {
        let on = inside(length(q) - 0.84);
        out.color = mix(out.color, mix(ink, chalk, inside(length(q) - 0.79)), on);
        out.flat_ = on;
        figure = ink;
    } else if plate == 2 {
        let b = abs(q + vec2<f32>(q.y * 0.18, 0.0)) - vec2<f32>(0.86, 0.66);
        let on = inside(max(b.x, b.y));
        out.color = mix(out.color, ink, on);
        out.flat_ = on;
    } else {
        // Without a plate a dark edge keeps it readable on every colour.
        let edge = inside(d - 0.055);
        out.color = mix(out.color, ink, edge);
        out.flat_ = edge;
    }
    out.color = mix(out.color, figure, inside(d));
    return out;
}

fn turned(rgb: vec3<f32>, a: f32) -> vec3<f32> {
    let k = vec3<f32>(0.57735);
    return max(rgb * cos(a) + cross(k, rgb) * sin(a) + k * dot(k, rgb) * (1.0 - cos(a)), vec3<f32>(0.0));
}

fn unlit(pbr: PbrInput, color: vec3<f32>) -> FragmentOutput {
    var out: FragmentOutput;
    out.color = main_pass_post_lighting_processing(pbr, vec4<f32>(color, 1.0));
    out.color.a = 1.0;
    return out;
}

@fragment
fn fragment(in: VertexOutput, @builtin(front_facing) is_front: bool) -> FragmentOutput {
    var pbr = pbr_input_from_standard_material(in, is_front);
@if(VERTEX_COLORS)
    let tag = in.color;
@if(!VERTEX_COLORS)
    let tag = vec4<f32>(0.0);
@if(VERTEX_UVS_A)
    let uv = in.uv;
@if(!VERTEX_UVS_A)
    let uv = vec2<f32>(0.0);
@if(VERTEX_UVS_B)
    let xy = in.uv_b;
@if(!VERTEX_UVS_B)
    let xy = vec2<f32>(0.0);
    var what = i32(round(tag.a * 32.0));
    // Deep inside there is only the dark.
    if what == TRIM && tag.r < 0.004 { return unlit(pbr, vec3<f32>(0.0)); }
    let p = vec3<f32>(xy, uv.y);
    look = car.paint;
    if p.z > car.more.y { look = car.was; }
    let studio = look.door.w > 0.5;
    // Tyres and rims come with half the width of the tyre in their map.
    let wheel = uv.x > 0.35 && uv.x < 0.60;
    let wide = uv.x - 0.30;
    let high = length(p.yz);
    // From the world to the place of this mesh on the car. A part that came off lies turned on the road.
    var to_part = mat3x3<f32>(car.to_car[0].xyz, car.to_car[1].xyz, car.to_car[2].xyz);
@if(VERTEX_OUTPUT_INSTANCE_INDEX) {
    if car.cover.w < -900.0 {
        let place = mesh_functions::get_world_from_local(in.instance_index);
        to_part = transpose(mat3x3<f32>(place[0].xyz, place[1].xyz, place[2].xyz));
    }
}
    // Head lamps: the left or the right one, how broken it is.
    let broken = select(0.0, select(car.hurt.x, car.hurt.y, p.x > 0.0), p.z < -1.0);
    let no_front = car.hurt.w % 2.0 > 0.5;
    let no_rear = car.hurt.w > 1.5;

    var world = in.world_position.xyz;
    var n = pbr.N;
    var eye = view.world_position;
    // A car in the floor is lit like the one that stands on it, seen from under the floor.
    let floor_ = car.cover.w;
    if floor_ > -900.0 {
        world.y = 2.0 * floor_ - world.y;
        eye.y = 2.0 * floor_ - eye.y;
        n.y = -n.y;
        pbr.world_position = vec4<f32>(world, 1.0);
        pbr.V = normalize(eye - world);
        if dot(n, pbr.V) < 0.0 { n = -n; }
        pbr.world_normal = n;
    }
    let away = eye - world;
    let dist = length(away);
    let v = away / dist;

    var color = tag.rgb;
    var rough = 0.5;
    var metal = 0.0;
    var coat = 0.0;
    var coat_rough = 0.05;
    var shine = 0.5;
    var glow = vec3<f32>(0.0);
    var alpha = 1.0;
    var shade = 1.0;
    var bare = 0.0;
    var mirrors = 0.0;
    var flakes = 0.0;
    var flake = vec3<f32>(0.0);

    // The map of the skin: how it leans, how dark it is, and whether there is paint, trim or nothing at all.
    var map = vec4<f32>(0.5, 0.5, 1.0, 1.0);
    let at = vec2<f32>(uv.x - 1.0, (uv.y - look.number.z) * look.number.w);
    let dx = dpdx(at);
    let dy = dpdy(at);
    let skin = uv.x >= 1.0;
    if skin {
        map = textureSampleGrad(detail, smooth_, at, dx * 0.7, dy * 0.7);
        if what == PAINT && !is_front && floor_ < -900.0 {
            // The metal seen from the seat: a thin coat of the same paint, with no shine.
            if map.a < 0.25 { discard; }
            what = CLOTH;
            color = mix(vec3<f32>(0.028, 0.029, 0.032), look.main.rgb, 0.16);
            map = vec4<f32>(0.5, 0.5, 1.0, 1.0);
        }
        let px = dpdx(world);
        let py = dpdy(world);
        let a = cross(py, n);
        let b = cross(n, px);
        let tu = a * dx.x + b * dy.x;
        let tv = a * dx.y + b * dy.y;
        let flip = sign(dot(px, a)) * select(1.0, -1.0, floor_ > -900.0);
        let lean = (map.xy - 0.5) * 2.4;
        n = normalize(n + (normalize(tu + 1e-9) * lean.x + normalize(tv + 1e-9) * lean.y) * abs(flip));
        shade = map.b;
    }

    // How strong knocks were around here, and the lines they left.
    var knock = 0.0;
    for (var i = 0; i < 8; i++) {
        let k = car.knocks[i];
        if k.w > 0.0 {
            let d = (p - k.xyz) * vec3<f32>(0.75, 1.25, 0.60);
            knock = max(knock, k.w * (1.0 - smoothstep(0.05, 0.30 + 0.45 * k.w, length(d))));
        }
    }
    // The shadow still has the old shape, so it is asked where the metal was before.
    if car.hurt.z > 0.0 && floor_ < -900.0 {
        let was = transpose(to_part) * (give(p) * gives(i32(round(tag.a * 32.0)), p, tag.r));
        pbr.world_position = vec4<f32>(world - was * 1.08, 1.0);
    }

    if what == PAINT || what == RIM || what == HELMET {
        if what == PAINT && map.a < 0.25 { discard; }
        let finish = i32(look.main.w);
        var skin_: Skin;
        let local = normalize(to_part * n);
        if what == PAINT {
            skin_ = painted(p, local);
            color = skin_.color * tag.rgb;
        } else if what == RIM {
            color = look.rim.rgb * tag.rgb;
        } else {
            color = select(look.second.rgb, look.main.rgb, tag.r > 0.5);
        }
        mirrors = 1.0;
        coat = 1.0;
        rough = 0.42;
        metal = 0.05;
        let facing = clamp(dot(n, v), 0.0, 1.0);
        if what == RIM {
            metal = 0.85;
            rough = 0.30;
            coat = 0.6;
        } else if finish == 1 {
            metal = 0.62;
            rough = 0.36;
            flakes = 1.0;
            color *= 1.25;
        } else if finish == 2 {
            coat = 0.0;
            rough = 0.56;
            shine = 0.35;
            mirrors = 0.0;
        } else if finish == 3 {
            // Pearl: another colour where you look along it.
            metal = 0.45;
            rough = 0.34;
            flakes = 0.6;
            let turn = pow(1.0 - facing, 1.3);
            color = mix(color, turned(color, 1.5) * 1.15 + 0.02, turn) + vec3<f32>(0.03, 0.035, 0.04) * facing;
        } else if finish == 4 {
            // Candy: colour over silver, deeper at a slant.
            metal = 0.95;
            rough = 0.24;
            flakes = 0.5;
            color = pow(max(color, vec3<f32>(0.004)), vec3<f32>(0.62 + 0.55 * (1.0 - facing)));
        } else if finish == 5 {
            // Polished: a mirror with a breath of colour.
            metal = 1.0;
            rough = 0.10;
            coat = 0.0;
            color = mix(vec3<f32>(0.80), normalize(color + 0.02) * 1.2, 0.42);
            mirrors = 0.6;
        }
        if skin_.flat_ > 0.0 {
            metal *= 1.0 - skin_.flat_;
            flakes *= 1.0 - skin_.flat_;
        }
        // Trim and rubber around the glass.
        let trim = 1.0 - smoothstep(0.74, 0.86, map.a);
        color = mix(color, vec3<f32>(0.011, 0.012, 0.013), trim);
        metal *= 1.0 - trim;
        coat *= 1.0 - trim * 0.75;
        rough = mix(rough, 0.45, trim);
        flakes *= 1.0 - trim;

        if what == PAINT && knock > 0.02 {
            // Short lines along the car, or across it on the nose and the tail.
            let ahead = abs(local.z) > 0.75;
            let along = select(p.z, p.x, ahead);
            let across = select(p.y, p.x, abs(local.y) > 0.6 && !ahead) + along * 0.07;
            let fine = noise(vec3<f32>(across * 260.0, along * 5.0, 1.0)) * 0.6 + noise(vec3<f32>(across * 90.0, along * 3.0, 4.0)) * 0.6;
            let line = smoothstep(1.02 - knock * 0.62, 1.10 - knock * 0.55, fine);
            let chip = smoothstep(0.90 - knock * 0.34, 0.94 - knock * 0.34, noise(p * 38.0) * 0.55 + noise(p * 90.0) * 0.45);
            // Along sharp folds it cracks off down to the metal.
            let fold = p * vec3<f32>(13.0, 16.0, 11.0);
            let crease = abs(noise(fold) * 2.0 - 1.0);
            let split = (1.0 - smoothstep(0.02, 0.05 + 0.11 * knock, crease + noise(p * 85.0) * 0.06)) * smoothstep(0.35, 0.80, knock);
            bare = clamp(max(max(line, chip * knock), split), 0.0, 1.0);
            let deep = smoothstep(0.55, 0.95, bare * knock * 1.4);
            color = mix(color, mix(vec3<f32>(0.42, 0.41, 0.39), vec3<f32>(0.30, 0.29, 0.28), deep), bare);
            metal = mix(metal, deep * 0.8, bare);
            rough = mix(rough, 0.46, bare);
            coat *= 1.0 - bare;
            // Small creases between the big folds.
            let e = 0.01;
            let slant = vec3<f32>(
                abs(noise(fold + vec3<f32>(e * 13.0, 0.0, 0.0)) * 2.0 - 1.0) - crease,
                abs(noise(fold + vec3<f32>(0.0, e * 16.0, 0.0)) * 2.0 - 1.0) - crease,
                abs(noise(fold + vec3<f32>(0.0, 0.0, e * 11.0)) * 2.0 - 1.0) - crease,
            ) / e;
            n = normalize(n - transpose(to_part) * slant * 0.022 * smoothstep(0.15, 0.9, knock));
        }
        // Flakes smaller than a dot of the picture would only flicker.
        let near = flakes * (1.0 - smoothstep(0.5, 1.6, 520.0 * length(fwidth(p)))) * (1.0 - bare);
        if near > 0.0 {
            flake = (hash(floor(p * 520.0)) - 0.5) * 0.17 * near;
            n = normalize(n + flake);
        }
    } else if what == CARBON {
        // Twill: threads that go over two and under two.
        let q = select(vec2<f32>(p.x, p.z), vec2<f32>(p.y, p.z), abs(dot(n, transpose(car.to_car)[0].xyz)) > 0.6) / 0.0085;
        let c = floor(q);
        let over = (((c.x + c.y) % 4.0) + 4.0) % 4.0 < 2.0;
        let seen = 1.0 - smoothstep(0.25, 0.9, fwidth(q.x) + fwidth(q.y));
        let thread = select(fract(q.y), fract(q.x), over) - 0.5;
        color = vec3<f32>(0.020, 0.021, 0.023) * mix(1.0, select(0.55, 1.7, over), seen);
        n = normalize(n + (transpose(car.to_car) * vec4<f32>(select(vec3<f32>(0.0, 0.0, thread), vec3<f32>(thread, thread, 0.0), over), 0.0)).xyz * 0.35 * seen);
        rough = 0.48;
        coat = 0.20;
        shine = 0.35;
        mirrors = 0.25;
    } else if what == TRIM {
        rough = 0.62;
        // The darkest ones are deep inside.
        shine = select(0.4, 0.05, tag.r < 0.004);
    } else if what == RUBBER {
        rough = 0.88;
        shine = 0.25;
        if wheel {
            let w = length(fwidth(p)) * 0.6 + 0.0003;
            let near = 1.0 - smoothstep(0.004, 0.014, w);
            let turn = atan2(p.z, p.y) / 6.2831853;
            let around = vec3<f32>(0.0, -p.z, p.y) / max(high, 0.01);
            // What turns fast runs together, only the grooves around it stay.
            let still = 1.0 - smoothstep(0.015, 0.060, car.drive.z);
            if high > 0.3445 {
                let s = p.x / wide;
                let e = 0.0016;
                let here = tread(s, turn, wide, w);
                let beside = tread(s + e / wide, turn, wide, w);
                let before = tread(s, turn + e / 2.262, wide, w);
                let cut = mix(0.16, here.y, still * near);
                let deep = max(here.x * near, cut);
                let slant = vec3<f32>(max(beside.x, beside.y * still) - max(here.x, here.y * still), 0.0, 0.0) + around * (max(before.x, before.y) - max(here.x, here.y)) * still;
                n = normalize(n + transpose(to_part) * slant * 0.55 * near);
                // The road rubs the top of the blocks grey.
                color = mix(vec3<f32>(0.030, 0.030, 0.031), vec3<f32>(0.0025), deep);
                shade = 1.0 - 0.75 * deep;
                rough = 0.94;
            } else {
                // The side has a satin skin, with fine ribs where it meets the kerbs.
                let ribs = smoothstep(0.318, 0.322, high) * (1.0 - smoothstep(0.334, 0.338, high));
                let a = turn * 6.2831853 * 90.0;
                n = normalize(n + transpose(to_part) * around * sin(a) * 0.38 * ribs * near * still);
                color = vec3<f32>(0.017, 0.017, 0.018) * (1.0 - 0.30 * ribs);
                rough = 0.70;
                shine = 0.35;
            }
        }
    } else if what == METAL {
        rough = 0.34;
        metal = 0.9;
    } else if what == CHROME {
        rough = 0.08;
        metal = 1.0;
    } else if what == CLOTH {
        rough = 0.92;
        shine = 0.2;
        let q = p * 420.0;
        color *= 0.85 + 0.3 * abs(sin(q.x + q.z) * sin(q.y + q.z)) * (1.0 - smoothstep(1.0, 4.0, dist));
    } else if what == HEAD {
        color = vec3<f32>(mix(0.7, 0.05, smoothstep(0.3, 0.7, broken)));
        // Hottest where it looks straight at you.
        let at_you = pow(clamp(dot(n, v), 0.0, 1.0), 4.0);
        glow = car.beam.rgb * car.lights.x * tag.r * (0.60 + 0.70 * at_you) * (1.0 - smoothstep(0.55, 0.70, broken));
        // A loose plug flickers.
        if broken > 0.3 { glow *= 0.15 + 0.85 * step(0.45, hash(vec3<f32>(floor(car.drive.w * 21.0), 1.0, sign(p.x))).x); }
        if no_front { glow = vec3<f32>(0.0); }
    } else if what == RED {
        color = vec3<f32>(0.24, 0.004, 0.003);
        rough = 0.12;
    } else if what == TAIL {
        let lit = cells(p, 0.016);
        color = vec3<f32>(0.30, 0.006, 0.004) * lit;
        glow = select(vec3<f32>(1.0, 0.030, 0.014) * (car.lights.y + car.lights.z) * lit, vec3<f32>(0.0), no_rear);
        rough = 0.15;
    } else if what == BRAKE {
        let lit = cells(p, 0.023);
        color = vec3<f32>(0.16, 0.004, 0.003) * lit;
        glow = select(vec3<f32>(1.0, 0.030, 0.014) * car.lights.z * lit, vec3<f32>(0.0), no_rear);
        rough = 0.15;
    } else if what == DISC {
        rough = 0.32;
        metal = 0.85;
        let ring = smoothstep(0.09, 0.16, length(vec2<f32>(p.y, p.z)));
        let rings = 0.86 + 0.14 * sin(length(vec2<f32>(p.y, p.z)) * 1500.0) * (1.0 - smoothstep(1.5, 4.0, dist));
        color *= rings;
        // Drilled in four rows that curve.
        if p.x > 0.055 && dist < 14.0 {
            var hole = 1.0;
            for (var k = 0; k < 4; k++) {
                let r = 0.123 + f32(k) * 0.0195;
                let a = fract(atan2(p.z, p.y) / 6.2831853 * 12.0 - f32(k) * 0.3375) - 0.5;
                hole = min(hole, length(vec2<f32>(high - r, a * 0.5236 * r)));
            }
            let w = length(fwidth(p)) * 0.6 + 0.0003;
            let there = (1.0 - smoothstep(0.0050 - w, 0.0050 + w, hole)) * (1.0 - smoothstep(0.003, 0.010, w)) * (1.0 - smoothstep(0.015, 0.060, car.drive.z));
            color *= 1.0 - 0.95 * there;
            metal *= 1.0 - there;
            shade = 1.0 - 0.8 * there;
        }
        let heat = car.lights.w * ring;
        glow = vec3<f32>(1.0, 0.13 + 0.25 * heat * heat, 0.015 + 0.10 * heat * heat * heat) * heat * heat * 15.0;
    } else if what == SCREEN {
        rough = 0.2;
        glow = tag.rgb * (0.35 + car.drive.y * 0.05);
    } else if what == PIPE {
        rough = 0.7;
        metal = 0.4;
        color = vec3<f32>(0.012);
        glow = vec3<f32>(1.0, 0.20, 0.03) * car.beam.w * car.beam.w * 3.0;
    } else if what == GRILLE {
        // A honeycomb with the dark behind it.
        let q = p.xy / 0.021;
        let r = vec2<f32>(1.0, 1.7320508);
        let a = (fract(q / r + 0.5) - 0.5) * r;
        let b = (fract(q / r) - 0.5) * r;
        let g = select(b, a, dot(a, a) < dot(b, b));
        let hex = max(abs(g.x), dot(abs(g), vec2<f32>(0.5, 0.8660254)));
        let w = fwidth(q.x) + fwidth(q.y);
        let web = mix(smoothstep(0.40 - w, 0.40 + w, hex), 0.4, smoothstep(0.35, 1.0, w));
        color = mix(vec3<f32>(0.0025), vec3<f32>(0.085, 0.087, 0.092), web);
        shade = 0.25 + 0.75 * web;
        rough = 0.40;
        metal = 0.55 * web;
    } else if what == GLASS {
        color = vec3<f32>(0.004, 0.006, 0.007);
        rough = 0.03;
        shine = 0.6;
        mirrors = 1.0;
        if map.a > 0.5 { discard; }
        alpha = mix(0.46, 0.90, pow(1.0 - clamp(abs(dot(n, v)), 0.0, 1.0), 3.0));
        // A darker strip over the windscreen.
        alpha = max(alpha, 0.80 * smoothstep(0.55, 0.92, map.b));
        shade = 1.0;
        if car.hurt.z > 0.0 {
            let beside = abs((to_part * n).x) > 0.62;
            let ahead = p.z < 0.45;
            let ends = select(car.panes.w, car.panes.x, ahead);
            let much = select(ends, select(car.panes.y, car.panes.z, p.x > 0.0), beside);
            if much >= 1.0 && map.a < 0.10 + 0.25 * noise(p * 34.0) { discard; }
            let hit = select(select(vec2<f32>(-0.16, 1.22), vec2<f32>(0.23, -0.52), ahead), vec2<f32>(-0.08, 0.36), beside);
            let q = select(p.xz, p.zy, beside) - hit;
            let l = select(select(3.0, 1.0, ahead), select(5.0, 7.0, p.x > 0.0), beside);
            // Pieces between the cracks fall out one by one.
            let cell = floor(q * 13.0 + noise(vec3<f32>(q * 6.0, l)) * 1.6);
            if hash(vec3<f32>(cell, l)).x < (much - 0.72) * 2.4 { discard; }
            let milk = max(star(q, much, l), star(q + vec2<f32>(0.34, 0.11), max(much - 0.40, 0.0) * 0.9, l + 9.0));
            color = mix(color, vec3<f32>(0.62, 0.67, 0.66), milk);
            alpha = max(alpha, milk * 0.92);
            rough = mix(rough, 0.45, milk);
        }
    } else if what == LENS {
        if p.z < -1.0 && (broken > 0.72 || no_front) { discard; }
        let crack = (1.0 - smoothstep(0.0, 0.09, abs(noise(p * 46.0) * 2.0 - 1.0))) * smoothstep(0.12, 0.45, broken);
        // Pressed glass: upright flutes in front, a net of small prisms at the back.
        let pressed = (1.0 - smoothstep(3.0, 9.0, dist)) * 0.10 * step(1.0, abs(p.z));
        n = normalize(n + transpose(to_part) * vec3<f32>(sin(p.x * 430.0), sin(p.y * 430.0) * step(0.2, tag.r), 0.0) * pressed);
        color = vec3<f32>(0.01) + tag.rgb * 0.3 + 0.5 * crack;
        rough = 0.03;
        shine = 0.6;
        mirrors = 1.0;
        alpha = mix(0.10, 0.75, pow(1.0 - clamp(abs(dot(n, v)), 0.0, 1.0), 3.0)) + tag.r * 0.35 + 0.5 * crack;
    } else if what == VEIL {
        rough = 0.34;
        metal = 0.75;
        color = look.rim.rgb * tag.g;
        alpha = tag.r * select(car.more.x, car.more.z, (car.to_car * vec4<f32>(world, 1.0)).z > 0.0);
        if alpha < 0.004 { discard; }
    }

    if studio && (what == PAINT || what == RIM) { glow += vec3<f32>(1.0, 0.86, 0.66) * 5.0 * (1.0 - smoothstep(0.0, 0.035, abs(p.z - car.more.y))); }

    let clear = what == GLASS || what == LENS || what == VEIL;
    // Dust and mud: thrown back and up by the wheels, sucked onto the tail, speckled.
    let inside_ = what == CLOTH || what == SCREEN || what == HELMET || what == PIPE;
    if !inside_ {
        var fan = 0.0;
        for (var i = 0; i < select(2i, 0i, wheel); i++) {
            let c = vec2<f32>(select(1.3, -1.3, i == 0), -0.14);
            let q = vec2<f32>(p.z, p.y) - c;
            let r = length(q);
            // Behind the wheel, up to its height and a little over.
            fan = max(fan, smoothstep(1.25, 0.36, r) * smoothstep(-0.25, 0.35, q.x) * smoothstep(0.42, -0.05, q.y));
        }
        var low = 1.0 - smoothstep(-0.40, 0.02, p.y);
        // A wheel gets it all around: thick on the side of the tyre, while the road keeps the tread clean.
        if wheel { low = select(mix(0.45, 0.85, smoothstep(0.18, 0.30, high)), 0.30, high > 0.3445); }
        let tail = smoothstep(1.75, 2.15, p.z) * 0.34;
        let nose = smoothstep(-1.75, -2.25, p.z) * 0.38;
        // It settles on what looks up, and stays in the gaps between the panels.
        let settled = 0.10 + 0.10 * clamp(n.y, 0.0, 1.0) + 0.45 * (1.0 - map.b) * f32(what == PAINT) + 0.30 * f32(what == GLASS);
        let where_ = clamp(max(max(fan * 1.1, low * 0.85), max(tail, nose)) + settled, 0.0, 1.0);
        // Black dust from the brakes lies deep in the rims.
        if wheel && what != RUBBER { color *= 1.0 - 0.55 * min(car.dust.a * 1.6, 1.0) * (1.0 - smoothstep(0.10, 0.23, high)); }
        if car.dust.a * where_ > 0.012 {
            let grain = hash(floor(p * 170.0)).x;
            let soft = noise(p * vec3<f32>(5.0, 9.0, 3.2)) * 0.6 + noise(p * vec3<f32>(14.0, 23.0, 7.0)) * 0.4;
            let streak = noise(vec3<f32>(p.x * 24.0, p.y * 34.0, p.z * 2.6));
            var dirt = car.dust.a * where_ * (0.45 + 0.75 * soft) * (0.75 + 0.45 * grain) * (0.72 + 0.5 * streak) * 1.35;
            if car.dust.a > 0.12 {
                let spots = smoothstep(0.86, 0.90, noise(p * 46.0 + 3.0) + where_ * 0.22);
                dirt = max(dirt, spots * smoothstep(0.12, 0.6, car.dust.a) * (0.25 + where_));
            }
            // The tail is what you look at all the time, so its paint always shows above the bumper.
            let back = f32(!wheel) * smoothstep(1.35, 1.90, p.z) * smoothstep(-0.34, -0.06, p.y);
            dirt = min(dirt, 0.82) * (1.0 - 0.45 * back);
            if what == RUBBER { dirt *= 0.70; }
            if what == GLASS && p.z < 0.45 && abs((to_part * n).x) < 0.62 {
                // The wipers leave two clean arcs.
                dirt *= 0.70 * (1.0 - 0.92 * wiped(p));
            } else if clear {
                dirt *= 0.35;
            }
            color = mix(color, car.dust.rgb * (0.75 + 0.35 * soft), dirt);
            rough = mix(rough, 0.94, dirt);
            metal *= 1.0 - dirt;
            coat *= 1.0 - dirt;
            mirrors *= 1.0 - dirt;
            glow *= 1.0 - dirt * 0.35;
            alpha = max(alpha, dirt * 0.9);
        }

        // Snow sticks where the air is calm: in the arches, on the tail, along the sills and on ledges.
        let snow = car.cover.x;
        if snow > 0.01 && !clear {
            let up = clamp(n.y, 0.0, 1.0);
            let calm = max(max(fan * 1.15, low * 0.9), max(tail * 1.25, up * smoothstep(0.5, 1.7, p.z) * 0.62)) + 0.08 * up;
            let lumps = noise(p * vec3<f32>(9.0, 15.0, 6.0)) * 0.55 + noise(p * vec3<f32>(28.0, 40.0, 19.0)) * 0.30 + noise(p * 85.0) * 0.15;
            let thick = snow * calm * 1.7 - lumps;
            let on = smoothstep(-0.06, 0.10, thick) * select(1.0, 0.5, what == RUBBER);
            if on > 0.0 {
                color = mix(color, vec3<f32>(0.83, 0.88, 0.95), on);
                rough = mix(rough, 0.80, on);
                metal *= 1.0 - on;
                coat *= 1.0 - on;
                mirrors *= 1.0 - on;
                glow *= 1.0 - on * 0.7;
                let bump = (hash(floor(p * 120.0)) - 0.5) * 0.35 + (vec3<f32>(lumps) - 0.5) * vec3<f32>(0.5, 0.9, 0.5);
                n = normalize(n + bump * on * 0.8);
                shade *= 1.0 - 0.35 * (1.0 - smoothstep(0.0, 0.10, thick)) * on;
            }
        }
        // Water stands in drops on paint and glass.
        let wet = car.cover.y;
        if wet > 0.05 && (coat > 0.2 || clear) && dist < 9.0 {
            let run = p * vec3<f32>(62.0, 62.0, 62.0) + vec3<f32>(0.0, 0.0, 0.0);
            let c = floor(run);
            let h = hash(c + 11.0);
            let o = run - c - 0.5 - (h - 0.5) * 0.5;
            let r = 0.13 + 0.22 * h.x;
            let d = length(o);
            let bead = step(h.y, wet * 0.62) * (1.0 - smoothstep(r * 0.8, r, d)) * (1.0 - smoothstep(4.0, 9.0, dist));
            n = normalize(n + (transpose(car.to_car) * vec4<f32>(o / r, 0.0)).xyz * 0.75 * bead);
            rough = mix(rough, 0.05, bead);
            // The wind pushes others back over the roof and the glass.
            let lane = vec2<f32>(floor(p.x * 34.0), floor(p.y * 9.0));
            let k = hash(vec3<f32>(lane, 5.0));
            let s = p.z * 7.0 - car.drive.x * 0.055 * (0.5 + k.x) - car.drive.w * 0.22 + k.y * 9.0;
            let l = hash(vec3<f32>(lane, floor(s)));
            let q = vec2<f32>(fract(p.x * 34.0) - 0.5 + (l.x - 0.5) * 0.4, fract(s) - 0.7);
            let head = 1.0 - smoothstep(0.16, 0.24, length(q * vec2<f32>(1.0, 1.5)));
            let tail = (1.0 - smoothstep(0.05, 0.13, abs(q.x))) * smoothstep(-0.65, 0.0, q.y) * step(q.y, 0.0) * 0.7;
            let runs = max(head, tail) * step(l.y, wet * 0.55) * smoothstep(0.25, 0.7, n.y) * (1.0 - smoothstep(5.0, 9.0, dist));
            n = normalize(n + (transpose(car.to_car) * vec4<f32>(q.x * 4.0, 0.0, q.y * 2.0, 0.0)).xyz * 0.6 * runs);
            rough = mix(rough, 0.05, runs);
        }
    }

    // What passes by lies on the paint: trees and walls to the sides, lines on the road, lamps above.
    let r = (car.to_car * vec4<f32>(reflect(-v, n), 0.0)).xyz;
    let bright = 0.03 + 0.55 * pow(1.0 - clamp(dot(n, v), 0.0, 1.0), 3.0);
    var passing = vec3<f32>(0.0);
    if !studio && mirrors > 0.0 {
        let soft = 0.5 + car.drive.z;
        let side = min(8.0 / max(abs(r.x), 0.02), 70.0);
        let along = car.drive.x - p.z - r.z * side + select(0.0, 531.0, r.x > 0.0);
        let skyline = -0.5 + 5.0 * wave(along * 0.10) + 3.5 * wave(along * 0.31) * smoothstep(3.0, 0.5, soft);
        let hidden = 1.0 - smoothstep(-1.2 - soft, 1.2 + soft, p.y + r.y * side - skyline);
        pbr.specular_occlusion *= 1.0 - 0.72 * hidden * smoothstep(-0.25, 0.0, r.y) * mirrors;
        if r.y < -0.03 {
            let down = (p.y + 0.47) / -r.y;
            let x = abs(p.x + r.x * down);
            let s = abs(fract((car.drive.x - p.z - r.z * down) / 9.0) - 0.5) * 9.0;
            let dash = (1.0 - smoothstep(1.4, 1.4 + soft, s)) * (1.0 - smoothstep(0.08, 0.30, abs(x - 2.6)));
            passing = vec3<f32>(0.32) * dash * exp(-down * 0.12) * min(view.exposure * 1.0e4, 1.0);
        } else if r.y > 0.10 {
            let up = (6.5 - p.y) / r.y;
            let s = abs(fract((car.drive.x - p.z - r.z * up) / 28.0) - 0.5) * 28.0;
            let bar = (1.0 - smoothstep(0.25, 0.5 + soft, s)) * (1.0 - smoothstep(2.0, 4.0, abs(p.x + r.x * up)));
            passing = vec3<f32>(1.0, 0.86, 0.66) * bar * car.drive.y * 0.35 / (0.6 + soft);
        }
        passing *= bright * mirrors;
    }

    pbr.N = n;
    // The clear coat lies smooth over the flakes. Close by it has the faint waves of a sprayed one.
    let sprayed = vec3<f32>(sin(p.y * 310.0 + sin(p.z * 190.0)), sin(p.z * 290.0 + sin(p.x * 230.0)), sin(p.x * 330.0 + sin(p.y * 170.0)));
    let waves = 0.004 * (1.0 - smoothstep(2.0, 6.0, dist)) * f32(what == PAINT);
    pbr.clearcoat_N = normalize(n - flake + transpose(to_part) * sprayed * waves);
    pbr.material.base_color = vec4<f32>(color, 1.0);
    pbr.material.perceptual_roughness = clamp(rough, 0.03, 1.0);
    pbr.material.metallic = metal;
    pbr.material.reflectance = vec3<f32>(shine);
    pbr.material.clearcoat = coat;
    pbr.material.clearcoat_perceptual_roughness = coat_rough;
    // Less sky reaches the sides close to the road, and none the inside.
    var deep = select(mix(0.45, 1.0, smoothstep(-0.42, 0.10, p.y)), 1.0, studio);
    if wheel {
        // The upper half stands in the dark of the arch, when there is one.
        let up = (car.to_car * vec4<f32>(world, 1.0)).y;
        deep = 1.0 - 0.60 * smoothstep(-0.10, 0.16, up) * step(-5.0, look.top.w);
        shade = min(shade, 1.0) * mix(0.55, 1.0, smoothstep(0.02, 0.10, abs(p.x)));
    }
    pbr.diffuse_occlusion *= deep * shade;
    pbr.specular_occlusion *= shade * select(1.0, 0.25, what == CLOTH || what == SCREEN);

    var out: FragmentOutput;
    var lit = apply_pbr_lighting(pbr);
    if !inside_ {
        for (var i = 0; i < 3; i++) {
            let one = caught(car.others[i * 3], car.others[i * 3 + 1].xyz, world, n);
            if one <= 0.0 { continue; }
            // Tail lamps throw the light back like a cat's eye.
            let back = select(color * 9.0 + 0.10, vec3<f32>(9.0, 0.35, 0.2), what == TAIL || what == RED);
            lit = vec4<f32>(lit.rgb + back * car.others[i * 3 + 2].rgb * one, lit.a);
        }
    }
    if car.more.w > 0.01 {
        let under = clamp(0.62 - 0.55 * n.y, 0.0, 1.0) * mix(1.0, 0.25, smoothstep(-0.3, 0.7, p.y));
        let rim = pow(1.0 - clamp(dot(n, v), 0.0, 1.0), 3.0) * 0.5;
        lit = vec4<f32>(lit.rgb + vec3<f32>(1.0, 0.50, 0.14) * (color * 2.2 + 0.05 + mirrors * 0.25) * (under + rim) * car.more.w, lit.a);
    }
    if clear && what != VEIL {
        // Only what it mirrors is as bright as ever.
        out.color = vec4<f32>(lit.rgb + passing + glow, alpha);
    } else if what == VEIL {
        out.color = vec4<f32>(lit.rgb * alpha, alpha);
    } else {
        out.color = vec4<f32>(lit.rgb + passing + glow, 1.0);
    }
    if floor_ > -900.0 { out.color = vec4<f32>(out.color.rgb * exp(-0.75 * max(world.y - floor_, 0.0)), out.color.a); }
    out.color = main_pass_post_lighting_processing(pbr, out.color);
    out.color.a = alpha;
    return out;
}
