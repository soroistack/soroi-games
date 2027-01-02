import bevy_ui_render::ui_vertex_output::UiVertexOutput;

@group(1) @binding(0) var picture: texture_2d<f32>;
@group(1) @binding(1) var taps: sampler;

// A little sharper, because the picture is stretched. It never goes past the colours around the spot.
@fragment
fn fragment(in: UiVertexOutput) -> @location(0) vec4<f32> {
    let step = 1.0 / vec2<f32>(textureDimensions(picture));
    let here = textureSampleLevel(picture, taps, in.uv, 0.0).rgb;
    let a = textureSampleLevel(picture, taps, in.uv + vec2<f32>(step.x, 0.0), 0.0).rgb;
    let b = textureSampleLevel(picture, taps, in.uv - vec2<f32>(step.x, 0.0), 0.0).rgb;
    let c = textureSampleLevel(picture, taps, in.uv + vec2<f32>(0.0, step.y), 0.0).rgb;
    let d = textureSampleLevel(picture, taps, in.uv - vec2<f32>(0.0, step.y), 0.0).rgb;
    let low = min(here, min(min(a, b), min(c, d)));
    let high = max(here, max(max(a, b), max(c, d)));
    let sharp = here + (here * 4.0 - a - b - c - d) * 0.16;
    return vec4<f32>(clamp(sharp, low, high), 1.0);
}
