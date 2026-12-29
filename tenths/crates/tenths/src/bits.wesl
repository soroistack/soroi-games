import bevy_pbr::render::{
    mesh_view_bindings::view,
    view_transformations::position_world_to_clip,
};

struct Burst {
    // The middle, and the seconds since then.
    centre: vec4<f32>,
    turn: vec4<f32>,
    // Half its size, and what flies: 0 glass, 1 pieces of a part, 2 flakes of paint.
    box: vec4<f32>,
    // How fast it went, and the share of pieces that are there.
    vel: vec4<f32>,
    // A point on the ground, and how hard it was.
    ground: vec4<f32>,
    up: vec4<f32>,
    // The paint of the car, and the luck of this burst.
    paint: vec4<f32>,
    sun: vec4<f32>,
    sun_dir: vec4<f32>,
};

@group(constants::MATERIAL_BIND_GROUP) @binding(0) var<uniform> burst: Burst;
@group(constants::MATERIAL_BIND_GROUP) @binding(1) var sky: texture_2d<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(2) var taps: sampler;

//#air

struct Corner {
    @location(0) seed: vec3<f32>,
    @location(2) uv: vec2<f32>,
};

struct Shard {
    @builtin(position) position: vec4<f32>,
    @location(0) world: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) color: vec3<f32>,
    // 0 glass, 1 dull, 2 bare metal.
    @location(3) kind: f32,
    @location(4) alpha: f32,
};

const PULL = 14.0;

fn luck(p: f32) -> f32 { return fract(sin(p * 91.3458) * 47453.5453); }

fn rotate(q: vec4<f32>, v: vec3<f32>) -> vec3<f32> {
    return v + 2.0 * cross(q.xyz, cross(q.xyz, v) + q.w * v);
}

@vertex
fn vertex(in: Corner) -> Shard {
    let up = burst.up.xyz;
    let age = max(burst.centre.w, 0.0);
    let hard = burst.ground.w;
    let what = burst.box.w;
    let l = luck(in.seed.x * 7.0 + in.seed.y * 131.0 + in.seed.z * 17.0 + burst.paint.w);
    let l1 = luck(l * 13.0 + 1.0);
    let l2 = luck(l * 29.0 + 2.0);
    let l3 = luck(l * 53.0 + 3.0);
    let l4 = luck(l * 71.0 + 4.0);

    // Out to all sides, up, and on with the car. Light ones stay behind.
    let away = normalize(in.seed - 0.5 + vec3<f32>(0.0001));
    let start = burst.centre.xyz + rotate(burst.turn, (in.seed * 2.0 - 1.0) * burst.box.xyz);
    var vel = burst.vel.xyz * mix(0.22, 0.88, l1 * l1) + away * (1.0 + 6.5 * hard * l2) + up * (0.8 + 4.5 * l3 * hard);

    // It flies, bounces a few times and slides until it lies still.
    var high = max(dot(start - burst.ground.xyz, up), 0.01);
    var at = start - up * high;
    var rise = dot(vel, up);
    var along = vel - up * rise;
    var left = age;
    var flies = false;
    for (var i = 0; i < 4; i++) {
        let root = sqrt(rise * rise + 2.0 * PULL * high);
        let land = (rise + root) / PULL;
        if left < land {
            at += along * left;
            high = max(high + rise * left - 0.5 * PULL * left * left, 0.0);
            left = 0.0;
            flies = true;
            break;
        }
        at += along * land;
        left -= land;
        high = 0.0;
        rise = root * 0.34;
        along *= 0.50;
    }
    if !flies {
        at += along * (1.0 - exp(-left * 6.0)) / 6.0;
    }

    var kind = 0.0;
    var size = 0.008 + 0.016 * l4 * l4;
    var color = vec3<f32>(0.50, 0.66, 0.62);
    if what > 0.5 {
        kind = 1.0;
        size = 0.012 + 0.050 * l4 * l4 * l4;
        color = burst.paint.rgb;
        if l2 > 0.45 && what < 1.5 {
            color = vec3<f32>(0.016, 0.017, 0.019);
            size *= 1.5;
        }
        if l3 > 0.88 {
            kind = 2.0;
            size = 0.010 + 0.008 * l4;
            color = vec3<f32>(0.55, 0.54, 0.52);
        }
    }

    // It tumbles in the air and lies flat on the road.
    let spin = (age - left) * mix(9.0, 34.0, l1) + l2 * 6.2832;
    var a = normalize(cross(away, vec3<f32>(0.31, 0.83, 0.46)) + vec3<f32>(0.001));
    var b = cross(away, a);
    let side = a * cos(spin) + b * sin(spin);
    if flies {
        a = away;
        b = side;
    } else {
        a = normalize(side - up * dot(side, up) + vec3<f32>(0.0011, 0.0, 0.0007));
        b = cross(up, a);
    }
    // Never thinner than a dot of the picture, but then you see through it.
    let centre = at + up * (high + 0.006);
    let far = distance(centre, view.world_position);
    let real = size;
    size = max(size, min(far * 0.0013, 0.05));
    let bent = vec2<f32>(luck(l + in.uv.x * 3.0 + in.uv.y * 7.0), luck(l + in.uv.x * 5.0 + in.uv.y * 2.0)) - 0.5;
    let off = ((in.uv - 0.5) * vec2<f32>(1.0, 0.40 + 0.55 * l3) + bent * 0.45) * size;
    let p = centre + a * off.x + b * off.y;

    var out: Shard;
    out.position = position_world_to_clip(p);
    if l4 * 0.999 > burst.vel.w { out.position = vec4<f32>(0.0, 0.0, -2.0, 1.0); }
    out.world = p;
    out.normal = cross(a, b);
    out.color = color * (0.75 + 0.5 * l2);
    out.kind = kind;
    out.alpha = clamp(real / size, 0.25, 1.0);
    return out;
}

@fragment
fn fragment(in: Shard) -> @location(0) vec4<f32> {
    let v = normalize(view.world_position - in.world);
    var n = normalize(in.normal);
    if dot(n, v) < 0.0 { n = -n; }
    let mirror = reflect(-v, n);
    let above = air(sky, taps, vec3<f32>(0.0, 1.0, 0.0));
    let shown = air(sky, taps, normalize(vec3<f32>(mirror.x, abs(mirror.y) + 0.02, mirror.z)));
    let sun = burst.sun.rgb;
    let straight = max(dot(mirror, burst.sun_dir.xyz), 0.0);
    if in.kind < 0.5 {
        // Every crystal flashes when it turns through the sun.
        let c = in.color * above * 0.55 + shown * 0.45 + sun * 5.0 * pow(straight, 70.0);
        return vec4<f32>(c, 0.80 * in.alpha);
    }
    if in.kind > 1.5 {
        return vec4<f32>(in.color * (shown * 1.1 + sun * 1.5 * pow(straight, 30.0)), in.alpha);
    }
    let lit = above * 0.9 + sun * max(dot(n, burst.sun_dir.xyz), 0.0) * 0.35;
    return vec4<f32>(in.color * lit + sun * 0.25 * pow(straight, 40.0), in.alpha);
}
