import bevy_pbr::render::{
    forward_io::{VertexOutput, FragmentOutput},
    mesh_view_bindings::{view, globals},
};

struct Sky {
    sun: vec4<f32>,
    haze: vec4<f32>,
    glow: vec4<f32>,
    weather: vec4<f32>,
}

@group(constants::MATERIAL_BIND_GROUP) @binding(0) var<uniform> sky: Sky;
@group(constants::MATERIAL_BIND_GROUP) @binding(1) var detail: texture_2d<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(2) var tiling: sampler;

@fragment
fn fragment(in: VertexOutput) -> FragmentOutput {
    let ray = normalize(in.world_position.xyz - view.world_position);
    let up = max(ray.y, 0.0);
    let sun = max(dot(ray, sky.sun.xyz), 0.0);

    var color = mix(sky.haze.rgb, vec3(0.30, 0.185, 0.235), smoothstep(0.0, 0.13, up));
    color = mix(color, vec3(0.07, 0.095, 0.17), smoothstep(0.08, 0.45, up));
    color = mix(color, vec3(0.018, 0.035, 0.085), smoothstep(0.35, 1.0, up));

    // Long bands of high dust, lit from below by the low sun.
    let flat_ray = ray.xz / (ray.y + 0.12);
    let a = textureSample(detail, tiling, flat_ray * vec2(0.022, 0.09) + vec2(globals.time * 0.001, 0.0)).r;
    let b = textureSample(detail, tiling, flat_ray * vec2(0.07, 0.31)).g;
    let band = smoothstep(0.5, 0.78, a * 0.75 + b * 0.25) * smoothstep(0.015, 0.09, up) * (1.0 - smoothstep(0.25, 0.6, up));
    let lit = mix(vec3(0.23, 0.115, 0.135), vec3(1.25, 0.55, 0.22), pow(sun, 3.0));
    color = mix(color, lit, band * 0.7);

    // Matches the inscattering of the distance haze at the horizon.
    color += sky.glow.rgb * pow(sun, sky.glow.a) * (1.0 - smoothstep(0.0, 0.3, up));
    color += vec3(1.0, 0.6, 0.3) * pow(sun, 60.0) * 0.6;
    color += vec3(1.0, 0.82, 0.55) * smoothstep(0.99955, 0.99975, sun) * 25.0 * (1.0 - band * 0.7);

    // The Dryline on the horizon: a low brown bank, climbing and flickering as
    // a storm breaks away towards us.
    let strength = sky.weather.z;
    let bearing = dot(normalize(ray.xz + vec2(1e-5, 0.0)), sky.weather.xy);
    let spread = smoothstep(mix(0.25, -0.2, strength), 1.0, bearing);
    let along = atan2(ray.z, ray.x);
    let puff = textureSample(detail, tiling, vec2(along * 0.64 + globals.time * 0.002, ray.y * 2.3)).r;
    let crest = spread * mix(0.055, 0.2, strength) * (0.55 + puff * 0.95);
    let bank = (1.0 - smoothstep(crest * 0.8, crest, up)) * spread;
    let high = clamp(up / max(crest, 0.001), 0.0, 1.0);
    var mass = mix(vec3(0.052, 0.022, 0.035), vec3(0.34, 0.145, 0.065), high * high) * (0.55 + puff);
    let flicker = step(0.93, fract(sin(floor(globals.time * 9.0) * 91.7) * 437.5));
    mass += vec3(0.35, 0.4, 0.8) * flicker * strength * smoothstep(0.6, 0.8, puff);
    color = mix(color, mass, bank * 0.92);
    color *= mix(vec3(1.0), vec3(0.45, 0.30, 0.27), sky.weather.w);

    var out: FragmentOutput;
    out.color = vec4(color, 1.0);
    return out;
}
