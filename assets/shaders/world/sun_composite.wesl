// Over the scene and the storm: the shock on the ground and through the air, the
// mushroom clouds, the target marks and the flash.
import bevy_render::view::View;
import super::sun_common::{sun, sample_noise};

@group(0) @binding(0) var<uniform> view: View;
@group(0) @binding(4) var depth: texture_depth_2d;
@group(0) @binding(5) var scene: texture_2d<f32>;
@group(0) @binding(6) var clouds: texture_2d<f32>;

const DANGER: vec3<f32> = vec3(1.7, 0.09, 0.012);

fn unproject(uv: vec2<f32>, z: f32) -> vec3<f32> {
    let h = view.world_from_clip * vec4(uv * vec2(2.0, -2.0) + vec2(-1.0, 1.0), z, 1.0);
    return h.xyz / h.w;
}

// A ring of half width `half` around radius `at`, soft over `px`.
fn ring(r: f32, at: f32, half: f32, px: f32) -> f32 {
    return 1.0 - smoothstep(half - px, half + px, abs(r - at));
}

// The target: fine rings at the true reach of damage and core, ticks, a ring
// closing onto each and a sweep that completes as the missile lands.
fn mark(color: vec3<f32>, rel: vec2<f32>, fall: f32, px: f32, open: f32) -> vec3<f32> {
    let core = sun.reach.x;
    let full = sun.reach.y;
    let r = length(rel);
    if r > full * 1.8 {
        return color;
    }
    let turn = atan2(rel.x, -rel.y) / 6.2831853 + 0.5;
    let pulse = 0.85 + 0.15 * sin(sun.reach.w * 7.0);
    let fine = max(0.042, px * 0.75);

    let swept = step(turn, fall);
    let outer = ring(r, full, fine * (1.0 + 1.4 * swept), px);
    let inner = ring(r, core, fine, px);
    let at_full = full * (1.0 + 0.7 * (1.0 - fall));
    let closing = max(ring(r, at_full, fine * 0.7, px), ring(r, core * (1.0 + 1.0 * (1.0 - fall)), fine * 0.7, px)) * 0.8;
    // Short ticks just inside the damage ring, longer at the quarters.
    let around = turn * 32.0;
    let off = abs(around - round(around)) * full * 0.196;
    let long = step(abs(turn * 4.0 - round(turn * 4.0)), 0.02);
    let tick = (1.0 - smoothstep(fine - px, fine + px, off)) * step(full - 0.32 - long * 0.55, r) * step(r, full);

    let line = max(max(outer * (0.65 + 0.35 * swept), inner), max(closing, tick));
    // A narrow dark edge keeps the lines apart from bright sand and dust.
    let edge = max(ring(r, full, fine * 3.0, px), max(ring(r, core, fine * 3.0, px), ring(r, at_full, fine * 2.4, px)));
    let within = (1.0 - smoothstep(full - px, full + px, r)) * 0.07 * fall
        + (1.0 - smoothstep(core - px, core + px, r)) * 0.09 * fall;
    var out = mix(color, vec3(0.30, 0.01, 0.0), within * open);
    out = mix(out, vec3(0.02, 0.0, 0.0), edge * 0.6 * open);
    return mix(out, DANGER * pulse, line * open);
}

fn load_depth(p: vec2<i32>) -> f32 {
    let size = vec2<i32>(textureDimensions(depth));
    return textureLoad(depth, clamp(p, vec2(0), size - 1), 0);
}

// Whether something stands out of the ground here: raw depth runs evenly across
// any flat surface, so only bumps differ from the mean of their surroundings.
fn standing(pixel: vec2<i32>, z: f32, r: i32) -> f32 {
    let across = z - 0.5 * (load_depth(pixel - vec2(r, 0)) + load_depth(pixel + vec2(r, 0)));
    let along = z - 0.5 * (load_depth(pixel - vec2(0, r)) + load_depth(pixel + vec2(0, r)));
    return smoothstep(0.003, 0.009, max(across, along) / z);
}

// A dome of condensed air racing out ahead of the fireball, seen edge on.
fn shell(color: vec3<f32>, centre: vec3<f32>, age: f32, origin: vec3<f32>, ray: vec3<f32>, limit: f32) -> vec3<f32> {
    if age < 0.08 || age > 1.3 {
        return color;
    }
    let radius = 1.0 + sun.reach.y * 1.5 * (1.0 - exp(-age * 2.6));
    let along = dot(centre - origin, ray);
    let miss = length(origin + ray * along - centre);
    if miss > radius || along - radius > limit {
        return color;
    }
    let entry = origin + ray * (along - sqrt(radius * radius - miss * miss));
    if entry.y < centre.y {
        return color;
    }
    let edge = pow(miss / radius, 11.0) * (1.0 - smoothstep(0.96, 1.0, miss / radius));
    let torn = 0.5 + sample_noise(entry * 0.16).r;
    let fade = smoothstep(0.08, 0.25, age) * (1.0 - smoothstep(0.5, 1.3, age));
    return mix(color, vec3(0.85, 0.72, 0.62), edge * torn * fade * 0.34);
}

// The half resolution march, weighted by depth so smoke does not bleed off units.
fn upsample(pixel: vec2<i32>, z: f32) -> vec4<f32> {
    let size = vec2<i32>(textureDimensions(clouds));
    let at = vec2<f32>(pixel) * 0.5 - 0.25;
    let first = vec2<i32>(floor(at - 0.5));
    var sum = vec4(0.0);
    var total = 0.0;
    for (var y = 0; y < 3; y++) {
        for (var x = 0; x < 3; x++) {
            let half = clamp(first + vec2(x, y), vec2(0), size - 1);
            let off = abs(vec2<f32>(first + vec2(x, y)) - at);
            let tent = max(vec2(1.6) - off, vec2(0.0));
            let other = load_depth(half * 2 + 1);
            let weight = tent.x * tent.y / (1.0 + abs(other - z) / max(z, 1e-6) * 40.0) + 1e-6;
            sum += textureLoad(clouds, half, 0) * weight;
            total += weight;
        }
    }
    return sum / total;
}

// The ground shock racing out from a burst.
fn shock(color: vec3<f32>, p: vec2<f32>, rel: vec2<f32>, age: f32) -> vec3<f32> {
    if age > 1.4 {
        return color;
    }
    let front = 1.0 + sun.reach.y * 1.9 * (1.0 - exp(-age * 3.2));
    let grain = sample_noise(vec3(p * 0.13, age * 0.6)).r - 0.5;
    let r = length(rel) + grain * 2.6;
    let fade = 1.0 - smoothstep(0.45, 1.4, age);
    let lip = exp(-pow((r - front) / (0.45 + age * 0.8), 2.0));
    let behind = smoothstep(front - 5.0, front - 0.5, r) * (1.0 - smoothstep(front - 0.5, front, r));
    var out = mix(color, vec3(0.16, 0.07, 0.035), behind * fade * 0.55);
    out = mix(out, vec3(0.72, 0.40, 0.17) * (0.7 + 0.9 * (grain + 0.5)), lip * fade * 0.9);
    return out + vec3(2.2, 0.9, 0.22) * lip * exp(-age * 7.0);
}

@fragment
fn fragment(@builtin(position) pos: vec4<f32>) -> @location(0) vec4<f32> {
    let pixel = vec2<i32>(pos.xy);
    let size = vec2<f32>(textureDimensions(depth));
    let uv = pos.xy / size;
    var color = textureLoad(scene, pixel, 0).rgb;
    let z = textureLoad(depth, pixel, 0);
    let origin = view.world_position;
    let ray = normalize(unproject(uv, 1.0) - origin);
    var limit = 1e5;
    var world = vec3(0.0);
    var px = 0.0;
    if z > 0.0 {
        world = unproject(uv, z);
        limit = distance(world, origin);
        // About a pixel and a half on the ground.
        px = limit * 1.1 / size.y;
        for (var i = 0u; i < sun.count.y; i++) {
            color = shock(color, world.xz, world.xz - sun.shocks[i].xy, sun.shocks[i].z);
        }
    }
    var cloud = vec4(0.0);
    if sun.count.z > 0u {
        cloud = upsample(pixel, z);
        color = color * (1.0 - cloud.a) + cloud.rgb;
    }
    if z > 0.0 && sun.count.x > 0u {
        // Units and walls are left clear of the mark.
        let step = max(i32(size.y / 70.0), 2);
        let open = (1.0 - 0.8 * max(standing(pixel, z, step), standing(pixel, z, step * 2))) * (1.0 - cloud.a * 0.6);
        for (var i = 0u; i < sun.count.x; i++) {
            color = mark(color, world.xz - sun.marks[i].xy, sun.marks[i].z, px, open);
        }
    }
    for (var i = 0u; i < sun.count.y; i++) {
        let centre = sun.clouds[i].foot;
        color = shell(color, centre.xyz, centre.w, origin, ray, limit);
    }
    // Warm, never white, and it lifts the dark more than it burns the light.
    color += vec3(0.19, 0.105, 0.042) * sun.reach.z;
    return vec4(color, 1.0);
}
