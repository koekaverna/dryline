// Fog of war shared by everything that lies on the ground.
// Data texture: R visible now, G ever explored, B fulgurite last seen,
// A how freshly the storm went over.

fn knowledge(
    data: texture_2d<f32>,
    data_sampler: sampler,
    p: vec2<f32>,
    warp: vec2<f32>,
    map_size: vec2<f32>,
) -> vec4<f32> {
    let k = textureSample(data, data_sampler, (p + warp) / map_size);
    // Beyond the edge the desert is neither mapped nor hidden: it fades to remembered ground.
    let beyond = smoothstep(1.0, 24.0, distance(p, clamp(p, vec2(0.0), map_size)) + warp.x * 4.0);
    return vec4(mix(k.r, 0.7, beyond), mix(k.g, 1.0, beyond), k.b * (1.0 - beyond), k.a * (1.0 - beyond));
}

fn fog_of_war(
    color: vec3<f32>,
    world: vec3<f32>,
    camera: vec3<f32>,
    k: vec4<f32>,
    detail: texture_2d<f32>,
    detail_sampler: sampler,
    time: f32,
) -> vec3<f32> {
    // The veil hangs above the ground: sample it where the view ray crosses that layer.
    let v = normalize(camera - world);
    let q = world.xz + v.xz / max(v.y, 0.25) * (2.4 - world.y);
    let slow = textureSample(detail, detail_sampler, q * 0.019 + vec2(time * 0.0035, time * 0.0012)).r;
    let fast = textureSample(detail, detail_sampler, q * 0.058 + vec2(-time * 0.006, slow * 0.45)).r;
    // Long streaks combed out by the wind.
    let streak = textureSample(detail, detail_sampler, vec2(q.x * 0.014 - time * 0.004 + fast * 0.2, q.y * 0.085 + slow * 0.5)).g;
    let billow = smoothstep(0.25, 0.8, slow * 0.45 + fast * 0.3 + streak * 0.25);

    let luma = dot(color, vec3(0.2126, 0.7152, 0.0722));
    let remembered = mix(color, vec3(luma) * vec3(0.82, 0.9, 1.12), 0.6) * 0.48;
    let seen = mix(remembered, color, smoothstep(0.1, 0.9, k.x));

    let veil = mix(vec3(0.088, 0.056, 0.068), vec3(0.205, 0.132, 0.112), billow);
    let known = smoothstep(0.04, 0.96, k.y + (fast - 0.5) * 1.3 * (1.0 - abs(k.y * 2.0 - 1.0)));
    return mix(veil, seen, known);
}
