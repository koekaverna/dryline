// What the Small Sun's passes share: the frame's numbers, see `small_sun/mod.rs`.

struct Cloud {
    // Foot on the crater, age in seconds.
    foot: vec4<f32>,
    // Leaning axis, opacity per tile.
    axis: vec4<f32>,
    // Height, radius and cross-section of the rolling ring, heat.
    cap: vec4<f32>,
    // Stem radius and how far it is drawn up, surge reach and height.
    stem: vec4<f32>,
}

struct Sun {
    marks: array<vec4<f32>, 2>,
    shocks: array<vec4<f32>, 2>,
    clouds: array<Cloud, 2>,
    // x, z, radius, height; no radius, no storm.
    storm: vec4<f32>,
    light: vec4<f32>,
    // Core radius, damage radius, flash, time.
    reach: vec4<f32>,
    // Marks, shocks, clouds.
    count: vec4<u32>,
    // March steps, shadow steps.
    steps: vec4<u32>,
}

@group(0) @binding(1) var<uniform> sun: Sun;
@group(0) @binding(2) var noise: texture_3d<f32>;
@group(0) @binding(3) var tiling: sampler;

fn sample_noise(p: vec3<f32>) -> vec2<f32> {
    return textureSampleLevel(noise, tiling, p, 0.0).rg;
}
