import bevy_pbr::render::{
    forward_io::{Vertex, VertexOutput, decompress_vertex},
    mesh_functions,
    mesh_view_bindings::{globals, view},
    view_transformations::position_world_to_clip,
};

struct Weathering {
    road: vec4<f32>,
    fall: vec4<f32>,
    beam: vec4<f32>,
    wind: vec4<f32>,
    cars: array<vec4<f32>, 12>,
    lamps: array<vec4<f32>, 8>,
};
@group(constants::MATERIAL_BIND_GROUP) @binding(106) var<uniform> now: Weathering;

// The car they look at with its speed in w. How they feel now and a moment ago, and joy about a new best.
@group(constants::MATERIAL_BIND_GROUP) @binding(109) var<uniform> crowd: array<vec4<f32>, 2>;

fn turn_x(p: vec3<f32>, a: f32) -> vec3<f32> {
    let c = cos(a);
    let s = sin(a);
    return vec3<f32>(p.x, p.y * c - p.z * s, p.y * s + p.z * c);
}

fn turn_y(p: vec3<f32>, a: f32) -> vec3<f32> {
    let c = cos(a);
    let s = sin(a);
    return vec3<f32>(p.x * c + p.z * s, p.y, p.z * c - p.x * s);
}

fn turn_z(p: vec3<f32>, a: f32) -> vec3<f32> {
    let c = cos(a);
    let s = sin(a);
    return vec3<f32>(p.x * c - p.y * s, p.x * s + p.y * c, p.z);
}

struct Limb {
    p: vec3<f32>,
    n: vec3<f32>,
};

// One joint: x turns forward, z to the side.
fn bend(l: Limb, at: vec3<f32>, forward: f32, side: f32) -> Limb {
    return Limb(at + turn_x(turn_z(l.p - at, side), forward), turn_x(turn_z(l.n, side), forward));
}

// Somebody of flesh and bone, see folk.rs. Everything is a pure function of the time, the luck of the person and what
// the car does, so a thousand of them cost the processor nothing.
fn person(at: vec3<f32>, normal: vec3<f32>, uv: vec2<f32>, root: vec4<f32>, place: mat4x4<f32>, tag: u32) -> Limb {
    let joint = i32(floor(uv.y + 0.001));
    let luck = clamp(uv.y - f32(joint), 0.0, 1.0);
    let role = i32(floor(uv.x));
    let along = fract(uv.x);
    let tall = 0.92 + 0.16 * luck;
    let t = globals.time;
    var l = Limb(turn_y(at - root.xyz, -root.w) / tall, turn_y(normal, -root.w));
    let side = select(-1.0, 1.0, l.p.x > 0.0);
    let foot = (place * vec4<f32>(root.xyz, 1.0)).xyz;

    // Where the car is, seen by this person.
    let to = crowd[0].xyz - foot;
    let far = length(to);
    let here = turn_y(transpose(mat3x3<f32>(place[0].xyz, place[1].xyz, place[2].xyz)) * to, -root.w);
    var look = atan2(-here.x, -here.z) * smoothstep(210.0, 120.0, far);
    look = clamp(look, -1.9, 1.9) * smoothstep(3.1, 2.4, abs(look));
    let nod = clamp(here.y / max(far, 1.0), -0.5, 0.5);

    // Up to 1 they clap and wave, above it they jump.
    let l2 = fract(luck * 7.31);
    let l3 = fract(luck * 23.7);
    let feel = mix(crowd[1].x, crowd[1].y, l2) * smoothstep(190.0, 90.0, far + 60.0 * l3);
    let close = smoothstep(70.0 - 25.0 * l2, 16.0, far) * smoothstep(5.0, 24.0, crowd[0].w);
    let joy = max(max(close * 0.95, feel), crowd[1].z * (0.8 + 0.5 * l3));
    let ripple = pow(max(sin(t * 1.05 - along * 6.2832), 0.0), 12.0) * smoothstep(0.75, 0.2, joy);
    let up = clamp(smoothstep(0.22 + 0.45 * l3, 0.42 + 0.45 * l3, joy) + f32(role == 1) * ripple, 0.0, 1.0);

    var raise = vec2<f32>(0.06 * sin(t * 0.8 + luck * 40.0));
    var spread = vec2<f32>(0.10);
    var elbow = vec2<f32>(0.22);
    var thigh = vec2<f32>(0.0);
    var shin = vec2<f32>(0.0);
    var drop = 0.0;
    var hop = 0.0;
    var lean = 0.02 * sin(t * 0.7 + luck * 30.0);
    var twist = look * 0.42;
    var head = look * 0.50;
    let sway = sin(t * 1.1 + luck * 50.0);

    if role == 3 {
        let pose = i32(tag & 15u);
        let phase = f32((tag >> 4u) & 255u) / 255.0 * 6.2831853;
        let much = f32((tag >> 12u) & 255u) / 255.0;
        let step = vec2<f32>(sin(phase), -sin(phase));
        if pose == 1 || pose == 6 || pose == 8 {
            thigh = step * 0.75 * much;
            shin = -max(vec2<f32>(-cos(phase), cos(phase)), vec2<f32>(0.0)) * 1.15 * much - 0.08;
            lean = -0.16 * much;
            drop = 0.035 * much * abs(sin(phase));
            raise = -step * 0.8 * much;
            elbow = vec2<f32>(0.9 * much);
            twist = step.x * 0.14;
            head = 0.0;
            if pose == 8 {
                raise.y = 1.55;
                elbow.y = 0.75;
                spread.y = 0.0;
                twist = 0.0;
            }
            if pose == 6 {
                raise = vec2<f32>(0.75);
                elbow = vec2<f32>(0.35);
                spread = vec2<f32>(0.02);
            }
        } else if pose == 2 {
            // One knee on the ground, both hands at the wheel. The gun shakes.
            thigh = vec2<f32>(1.5708, 0.0);
            shin = vec2<f32>(-1.5708, -1.5708);
            drop = 0.45;
            lean = -0.30;
            let work = sin(t * 38.0) * 0.012 * much;
            raise = vec2<f32>(1.0 + work, 1.15 - work) + 0.10 * sin(t * 2.3);
            elbow = vec2<f32>(0.55);
            spread = vec2<f32>(-0.10);
            twist = 0.0;
            head = 0.25 * sin(t * 1.7);
        } else if pose == 3 {
            raise = vec2<f32>(0.2, 2.35 + 0.30 * sin(t * 8.5));
            spread = vec2<f32>(0.12, 0.25 + 0.75 * sin(t * 4.25) * much);
            elbow = vec2<f32>(0.4, 0.15);
            hop = abs(sin(t * 4.25)) * 0.05 * much;
        } else if pose == 4 {
            raise = vec2<f32>(0.1, 1.55);
            elbow = vec2<f32>(0.2, 0.75);
            spread = vec2<f32>(0.08, 0.0);
            twist = 0.0;
        } else if pose == 5 {
            raise = vec2<f32>(2.75) + 0.25 * sin(t * 9.0 + vec2<f32>(0.0, 1.0));
            spread = vec2<f32>(0.35);
            hop = abs(sin(t * 6.0)) * 0.16;
        } else if pose == 7 {
            raise = vec2<f32>(0.15, 2.85);
            spread = vec2<f32>(0.10, 0.10);
            elbow = vec2<f32>(0.4, 0.05);
        }
    } else {
        // Hands on the hips, arms crossed, or in the pockets, until something happens.
        if l3 < 0.25 {
            spread = vec2<f32>(0.62);
            elbow = vec2<f32>(0.5);
            raise = vec2<f32>(-0.25);
        } else if l3 < 0.5 {
            raise = vec2<f32>(0.55, 0.62);
            elbow = vec2<f32>(1.15, 1.35);
            spread = vec2<f32>(-0.18);
        }
        let seated = f32(role == 1) * (1.0 - up);
        thigh = vec2<f32>(1.45 * seated);
        shin = vec2<f32>(-1.45 * seated);
        drop = 0.44 * (1.0 - cos(1.45 * seated));
        if role == 1 {
            raise = mix(vec2<f32>(0.62) + 0.05 * sway, raise, up);
            elbow = mix(vec2<f32>(0.55), elbow, up);
            spread = mix(vec2<f32>(0.04), spread, up);
        }
        lean += -0.05 * seated;
        // Everybody has their own way to cheer.
        let act = i32(floor(l2 * 7.0));
        let beat = t * (5.6 + 1.4 * luck) + luck * 60.0;
        var a = vec2<f32>(2.75) + 0.28 * sin(beat * 1.5 + vec2<f32>(0.0, 0.7));
        var s = vec2<f32>(0.32) + 0.20 * sin(beat);
        var e = vec2<f32>(0.20);
        if act == 1 || act == 2 {
            let clap = 0.5 + 0.5 * sin(beat * 2.6);
            a = vec2<f32>(1.25 + 0.5 * f32(act - 1));
            s = vec2<f32>(-0.30 + 0.24 * clap);
            e = vec2<f32>(0.62);
        } else if act == 3 {
            a = vec2<f32>(0.3, 2.45 + 0.50 * sin(beat * 1.4));
            s = vec2<f32>(0.15, 0.10);
            e = vec2<f32>(0.7, 0.55);
        } else if act == 4 {
            a = vec2<f32>(2.85, 0.2);
            s = vec2<f32>(0.10 + 0.45 * sin(beat * 1.2), 0.12);
        } else if act == 5 {
            // Films it all with a phone.
            a = vec2<f32>(1.45, 1.50) + nod;
            s = vec2<f32>(-0.16);
            e = vec2<f32>(0.62);
        }
        if role == 2 {
            a = vec2<f32>(0.4, 2.60 + 0.20 * sin(beat));
            s = vec2<f32>(0.2, 0.10 + 0.55 * sin(beat * 0.8));
            e = vec2<f32>(0.3, 0.10);
        }
        let show = max(up, 0.72 * f32(role == 2));
        raise = mix(raise, a, show);
        spread = mix(spread, s, show);
        elbow = mix(elbow, e, show);
        hop = max(sin(beat * 1.3), 0.0) * 0.17 * smoothstep(0.62, 1.0, joy + l2 * 0.25) * up * f32(act != 5);
        lean += -0.07 * up * sin(beat * 0.65);
    }

    // At night they hold up the lamps of their phones and sway with them, all as one.
    let torch = now.fall.w * f32(role < 2 && (i32(floor(l2 * 7.0)) == 3 || i32(floor(l2 * 7.0)) == 5));
    if torch > 0.0 {
        let calm = torch * (1.0 - 0.7 * up);
        raise.y = mix(raise.y, 2.65, calm);
        elbow.y = mix(elbow.y, 0.12, calm);
        spread.y = mix(spread.y, 0.12 + 0.24 * sin(t * 1.9 - along * 5.0 + luck), calm);
    }
    let rain = smoothstep(0.02, 0.25, now.fall.x) * f32(role == 4);
    raise.y = mix(raise.y, 0.55, rain);
    elbow.y = mix(elbow.y, 1.55, rain);
    spread.y = mix(spread.y, 0.0, rain);
    hop *= 1.0 - 0.75 * rain;

    // What is not in use has no size.
    if joint == 8 && l2 * 7.0 < 5.0 && torch < 0.5 { l.p = vec3<f32>(0.2, 0.8, 0.0); }
    if joint == 9 { l.p = mix(vec3<f32>(0.15, 1.1, -0.1), l.p, rain); }
    if joint == 10 {
        let middle = vec3<f32>(0.2, 0.67, 0.0);
        // Far away it would be smaller than a dot.
        l.p = middle + (l.p - middle) * torch * clamp(distance(view.world_position, foot) * 0.045, 0.7, 2.6);
    }

    if joint == 1 {
        let neck = vec3<f32>(0.0, 1.50, 0.0);
        l.p = neck + turn_y(turn_x(l.p - neck, nod * 0.8 + 0.06 * sway), head);
        l.n = turn_y(turn_x(l.n, nod * 0.8 + 0.06 * sway), head);
    } else if joint == 2 || joint == 3 || (joint >= 6 && joint != 9) {
        let i = select(0, 1, side > 0.0 || joint >= 6);
        let s = select(-1.0, 1.0, i == 1);
        let shoulder = vec3<f32>(0.20 * s, 1.40, 0.0);
        if joint == 7 {
            // The cloth hangs and blows away from its stick.
            let out = l.p.z;
            let wave = sin(out * 7.0 - t * 9.0 + luck * 20.0 + l.p.y * 2.0);
            l.p.x += wave * 0.13 * min(out * 1.6, 1.0);
            l.n = normalize(l.n + vec3<f32>(0.0, 0.0, cos(out * 7.0 - t * 9.0 + luck * 20.0) * 0.55 * l.n.x));
            l.p.y += out * out * 0.10;
            // To the side, so the road sees it.
            let stick = vec3<f32>(0.2, 0.0, 0.0);
            let open = select(0.5 + 0.9 * l2, 1.3, role == 3);
            l.p = stick + turn_y(l.p - stick, open);
            l.n = turn_y(l.n, open);
        }
        if joint != 2 {
            l = bend(l, shoulder - vec3<f32>(0.0, 0.29, 0.0), elbow[i], 0.0);
        }
        l = bend(l, shoulder, raise[i], spread[i] * s);
    } else if joint == 4 || joint == 5 {
        let i = select(0, 1, side > 0.0);
        let hip = vec3<f32>(0.088 * side, 0.92, 0.0);
        if joint == 5 {
            l = bend(l, vec3<f32>(hip.x, 0.48, 0.0), shin[i], 0.0);
        }
        l = bend(l, hip, thigh[i], 0.0);
    }
    if joint != 4 && joint != 5 {
        let hip = vec3<f32>(0.0, 0.92, 0.0);
        l = Limb(hip + turn_y(turn_x(l.p - hip, lean), twist), turn_y(turn_x(l.n, lean), twist));
    }
    l.p.y += hop - drop;
    let model = root.xyz + turn_y(l.p * tall, root.w);
    return Limb((place * vec4<f32>(model, 1.0)).xyz, normalize((place * vec4<f32>(turn_y(l.n, root.w), 0.0)).xyz));
}

// Moves what is alive: the crowd, flags, leaves and grass. The kind is in the alpha of the colour.
@vertex
fn vertex(packed: Vertex) -> VertexOutput {
    let v = decompress_vertex(packed, packed.instance_index);
    let place = mesh_functions::get_world_from_local(packed.instance_index);
    var out: VertexOutput;
    var n = mesh_functions::mesh_normal_local_to_world(v.normal, packed.instance_index);
    var p = mesh_functions::mesh_position_local_to_world(place, vec4<f32>(v.position, 1.0)).xyz;
@if(VERTEX_COLORS) {
    let kind = i32(round(v.color.a * 10.0));
    let t = globals.time;
    if kind == 17 {
@if(VERTEX_TANGENTS) {
        let who = person(v.position, v.normal, v.uv, v.tangent, place, mesh_functions::get_tag(packed.instance_index));
        p = who.p;
        n = who.n;
    }
    } else if kind == 18 {
        // uv.x is how far from the pole.
        let far = v.uv.x;
        let turn = far * 2.3 - t * 6.5 + v.uv.y;
        let deep = min(far * 0.16, 0.26);
        p += n * (sin(turn) * deep + sin(turn * 0.43 + 1.3) * deep * 0.8);
        p.y -= far * far * 0.018 * (1.0 + sin(t * 1.7 + v.uv.y));
        let along = normalize(cross(n, vec3<f32>(0.0, 1.0, 0.0)) + vec3<f32>(0.0001));
        n = normalize(n - along * cos(turn) * 0.42);
    } else if kind == 7 && (v.uv.x != 0.0 || v.uv.y != 0.0) {
        let tall = length(place[1].xyz);
        let gust = sin(t * 0.9 + place[3].x * 0.05 + place[3].z * 0.03) + 0.45 * sin(t * 2.3 + place[3].x * 0.31);
        let bend = v.position.y * v.position.y * tall * 0.020;
        p.x += gust * bend;
        p.z += gust * bend * 0.55;
        // A crown leans with the wind, the high parts most, and shakes in gusts.
        let push = now.wind.xz * (1.0 + 0.45 * gust + 0.25 * sin(t * 6.3 + p.x * 0.7 + p.z * 0.5));
        p.x += push.x * bend * 2.6;
        p.z += push.y * bend * 2.6;
        p.y += sin(t * 4.1 + dot(v.position, vec3<f32>(31.0, 17.0, 23.0))) * 0.0035 * tall * smoothstep(0.02, 0.25, length(v.position.xz));
    } else if kind == 20 {
        let gust = sin(t * 1.9 + p.x * 0.14 + p.z * 0.09) + 0.5 * sin(t * 3.7 + p.x * 0.8 - p.z * 0.6);
        p.x += gust * 0.10 * v.uv.x;
        p.z += gust * 0.06 * v.uv.x;
        // Waves run over the grass the way the wind goes.
        let wave = 0.65 + 0.35 * sin(dot(p.xz, now.wind.xz) * 0.35 - t * 5.0);
        p.x += now.wind.x * wave * 0.42 * v.uv.x;
        p.z += now.wind.z * wave * 0.42 * v.uv.x;
        // Far plants sink into the ground one by one, so the meadow has no edge that runs along with you. Shape::root in
        // shape.rs packs the height over the ground and the luck of the plant into uv.y. Below zero it is a large one.
        let plant = floor(abs(v.uv.y) / 4.0);
        let end = now.wind.w * select(1.0, 1.44, v.uv.y < 0.0) * (0.52 + 0.48 * plant / 15.0);
        let gone = smoothstep(end * 0.80, end, distance(view.world_position, p));
        p.y -= (abs(v.uv.y) - plant * 4.0 + 0.10) * gone;
    } else if kind == 4 && v.uv.y > 0.1 && v.uv.y < 0.4 {
        // Faces of rock draw back into the slope before they end.
        p -= n * 3.2 * smoothstep(now.wind.w * 2.35, now.wind.w * 3.25, distance(view.world_position, p));
    }
}
    out.world_position = vec4<f32>(p, 1.0);
    out.position = position_world_to_clip(p);
@if(VERTEX_NORMALS)
    out.world_normal = n;
@if(VERTEX_UVS_A)
    out.uv = v.uv;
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
