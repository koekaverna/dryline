// Lays the storm over the finished scene and lets it work on what it touches:
// gloom, streaming sand, bolts on the ground, rim light and settling dust.
import bevy_render::view::View;
import super::storm_common::{storm, footprint, sample_noise};

@group(0) @binding(0) var<uniform> view: View;
@group(0) @binding(4) var depth: texture_depth_2d;
@group(0) @binding(5) var scene: texture_2d<f32>;
@group(0) @binding(6) var march: texture_2d<f32>;
@group(0) @binding(7) var data: texture_2d<f32>;
@group(0) @binding(8) var clamped: sampler;

fn unproject(uv: vec2<f32>, z: f32) -> vec3<f32> {
    let h = view.world_from_clip * vec4(uv * vec2(2.0, -2.0) + vec2(-1.0, 1.0), z, 1.0);
    return h.xyz / h.w;
}

// Distance along the view axis, up to a constant factor; huge for the sky.
fn away(z: f32) -> f32 {
    return 1.0 / max(z, 1e-6);
}

fn load_away(p: vec2<i32>) -> f32 {
    let size = vec2<i32>(textureDimensions(depth));
    return away(textureLoad(depth, clamp(p, vec2(0), size - 1), 0));
}

// The half resolution march. The tent weighs odd and even rays alike, which
// cancels their dither, and silhouettes are kept from bleeding.
fn body(pixel: vec2<i32>, mine: f32) -> vec4<f32> {
    let size = vec2<i32>(textureDimensions(march));
    let at = vec2<f32>(pixel) * 0.5 - 0.25;
    let first = vec2<i32>(floor(at)) - 1;
    let f = fract(at);
    let wx = vec4(1.0 - f.x, 2.0 - f.x, 1.0 + f.x, f.x);
    let wy = vec4(1.0 - f.y, 2.0 - f.y, 1.0 + f.y, f.y);
    var sum = vec4(0.0);
    var total = 0.0;
    for (var y = 0; y < 4; y++) {
        for (var x = 0; x < 4; x++) {
            let half = clamp(first + vec2(x, y), vec2(0), size - 1);
            let other = load_away(half * 2 + 1);
            let weight = wx[x] * wy[y] / (1.0 + abs(other - mine) / mine * 30.0) + 1e-6;
            sum += textureLoad(march, half, 0) * weight;
            total += weight;
        }
    }
    return sum / total;
}

fn load_depth(p: vec2<i32>) -> f32 {
    let size = vec2<i32>(textureDimensions(depth));
    return textureLoad(depth, clamp(p, vec2(0), size - 1), 0);
}

// Whether something stands out of its surroundings here. Raw depth runs evenly
// across any flat surface, so only bumps (units, rocks) differ from the mean.
fn standing(pixel: vec2<i32>, z: f32, r: i32) -> f32 {
    let across = z - 0.5 * (load_depth(pixel - vec2(r, 0)) + load_depth(pixel + vec2(r, 0)));
    let along = z - 0.5 * (load_depth(pixel - vec2(0, r)) + load_depth(pixel + vec2(0, r)));
    return smoothstep(0.004, 0.012, max(across, along) / z);
}

// How brightly the bolts light the ground or air above `p`.
fn struck(p: vec2<f32>) -> f32 {
    let spread = storm.radius * 0.3;
    var flash = 0.0;
    for (var i = 0u; i < 8u; i++) {
        let f = storm.flashes[i];
        let off = p - f.xz;
        flash = max(flash, f.w / (1.0 + dot(off, off) / (spread * spread) * 3.0));
    }
    return flash;
}

fn screen(p: vec3<f32>, size: vec2<f32>) -> vec3<f32> {
    let c = view.clip_from_world * vec4(p, 1.0);
    return vec3((c.xy / c.w * vec2(0.5, -0.5) + 0.5) * size, c.w);
}

// Light of one stretch of a bolt, between two points on screen.
fn channel(pixel: vec2<f32>, a: vec3<f32>, b: vec3<f32>, height: f32, width: f32) -> f32 {
    if a.z <= 0.0 || b.z <= 0.0 {
        return 0.0;
    }
    let along = b.xy - a.xy;
    let s = clamp(dot(pixel - a.xy, along) / max(dot(along, along), 1.0), 0.0, 1.0);
    let dist = distance(pixel, a.xy + along * s) * 1080.0 / height;
    let core = 1.0 - smoothstep(0.3 * width, 1.6 * width, dist);
    return core + 0.3 * width / (1.0 + dist * dist * 0.05);
}

// The forked channel of the two brightest strikes, drawn as jagged lines on screen.
fn bolts(pixel: vec2<f32>, size: vec2<f32>) -> f32 {
    var light = 0.0;
    // Newest first: only a fresh strike shows its channel.
    for (var i = 0u; i < 2u; i++) {
        let f = storm.flashes[i];
        if f.w < 0.7 {
            continue;
        }
        let top = vec3(f.x, max(storm.height * 0.95, f.y * 1.4), f.z);
        let ground = vec3(f.x, 0.5, f.z);
        var last = screen(top, size);
        for (var k = 1; k <= 14; k++) {
            let down = f32(k) / 14.0;
            // A wandering path with a fine tremble on it.
            let wander = sample_noise(vec3(f.x * 0.137 + down * 0.9, f.z * 0.119, down * 0.7)).rg;
            let jag = sample_noise(vec3(f.x * 0.137 + down * 4.1, f.z * 0.119, down * 3.3)).r;
            let jig = sample_noise(vec3(f.z * 0.173 + 0.5, down * 5.3, f.x * 0.091)).r;
            // Little of it in depth, which on screen would fold the path back on itself.
            let bend = vec3(wander.r - 0.5, 0.0, (wander.g - 0.5) * 0.2) * 6.0 + vec3(jag - 0.5, 0.0, (jig - 0.5) * 0.2) * 1.6;
            let p = mix(top, ground, down) + bend * (1.0 - down * down * down);
            let to = screen(p, size);
            light = max(light, f.w * channel(pixel, last, to, size.y, 1.0));
            // Branches fork to opposite sides, falling, and die in the air.
            if k == 5 || k == 9 {
                let side = select(-1.0, 1.0, k == 5);
                let out = screen(p + vec3(side * (2.0 + jig * 3.0), -2.5, (jag - 0.5) * 3.0), size);
                let kink = vec2(to.y - out.y, out.x - to.x) * (jig - 0.5) * 0.5;
                let bent = mix(to, out, 0.45) + vec3(kink, 0.0);
                light = max(light, f.w * max(channel(pixel, to, bent, size.y, 0.55), channel(pixel, bent, out, size.y, 0.3)));
            }
            last = to;
        }
    }
    return light;
}

// Long thin clots of sand, 0 to 1.
fn streaks(along: f32, across: f32, lift: f32) -> f32 {
    let a = sample_noise(vec3(along, lift, across)).r;
    let b = sample_noise(vec3(along * 2.3 + 0.37, lift * 2.0, across * 2.0 + 0.61)).r;
    let c = sample_noise(vec3(along * 5.1 + 0.13, lift * 3.0, across * 4.3 + 0.29)).r;
    let v = smoothstep(0.42, 0.85, a * 0.5 + b * 0.3 + c * 0.2);
    return v * (0.6 + 0.8 * c);
}

@fragment
fn fragment(@builtin(position) pos: vec4<f32>) -> @location(0) vec4<f32> {
    let pixel = vec2<i32>(pos.xy);
    let size = vec2<f32>(textureDimensions(depth));
    let uv = pos.xy / size;
    var color = textureLoad(scene, pixel, 0).rgb;
    let z = textureLoad(depth, pixel, 0);
    let mine = away(z);
    let origin = view.world_position;
    let ray = normalize(unproject(uv, 1.0) - origin);
    // Lights of their own (glass, fire, tracers) push through the gloom.
    let shining = smoothstep(1.2, 2.6, max(color.r, max(color.g, color.b)));
    // Glass stands up like a unit but must not be brightened like one.
    let glassy = smoothstep(1.5, 2.6, color.g / max(color.r, 0.01)) * step(color.b, color.g);
    let t = storm.time;
    var reach = 1e5;
    // How much this pixel is a unit or building to be read through the dust.
    var solid = 0.0;
    var outline = 0.0;
    var unit = color;

    if z > 0.0 {
        let world = unproject(uv, z);
        reach = distance(world, origin);
        let under = footprint(world.xz);
        let shift = storm.sun.xz / storm.sun.y * max(storm.height * 0.4 - world.y, 0.0);
        let cast_shade = footprint(world.xz + shift);
        let gloom = max(under * 0.55, cast_shade * 0.6);
        // What stands on the ground keeps its light and stays clear of the sand.
        var lift = 0.0;
        if under > 0.02 {
            let step = max(i32(size.y / 70.0), 2);
            lift = max(standing(pixel, z, step), standing(pixel, z, step * 2));
        }
        // Under the storm the sand turns dark and violet grey; units stay pale
        // and cool against it.
        let luma = dot(color, vec3(0.3, 0.55, 0.15));
        let dim = mix(color * vec3(0.62, 0.48, 0.46), luma * vec3(0.30, 0.25, 0.33), under);
        color = mix(color, dim, max(under, gloom) * (1.0 - shining) * (1.0 - lift));
        color = mix(color, color * vec3(1.85, 1.95, 2.3) + vec3(0.032, 0.042, 0.068), lift * under * (1.0 - shining) * (1.0 - glassy));
        unit = color;
        solid = lift * under * (1.0 - glassy * 0.7);

        // Sand racing along the ground: in towards the front outside, downwind inside.
        if storm.intensity > 0.0 {
            let rel = world.xz - storm.center;
            let dist = length(rel);
            let r = dist / storm.radius;
            let inflow = (1.0 - smoothstep(1.2, 2.3, r)) * smoothstep(0.7, 1.1, r);
            let inside = 1.0 - smoothstep(0.8, 1.15, r);
            var sand = 0.0;
            if inflow > 0.0 {
                let turn = atan2(rel.y, rel.x) / 6.2831853;
                sand = streaks(dist * 0.028 + t * 0.21, turn * 24.0, t * 0.03) * inflow;
            }
            if inside > 0.0 {
                let along = dot(rel, storm.heading);
                let across = rel.x * storm.heading.y - rel.y * storm.heading.x;
                sand = max(sand, streaks(along * 0.03 - t * 0.42, across * 0.2, t * 0.05) * inside);
            }
            let tone = mix(vec3(0.62, 0.30, 0.11), vec3(0.15, 0.095, 0.11), smoothstep(0.1, 0.5, gloom));
            color = mix(color, tone, sand * storm.intensity * (1.0 - smoothstep(0.6, 3.5, world.y - 1.0) * 0.6) * 0.62 * (1.0 - shining) * (1.0 - lift));
        }

        // Bolts light the ground.
        let flash = struck(world.xz) * max(under, 0.08);
        color += (color * 3.5 + vec3(0.035)) * vec3(0.6, 0.7, 1.0) * flash;

        // A cool rim on whatever stands up in the gloom keeps it readable.
        if under > 0.02 {
            let step = max(i32(size.y / 720.0), 1);
            let behind = max(
                max(load_away(pixel + vec2(step, 0)), load_away(pixel - vec2(step, 0))),
                max(load_away(pixel + vec2(0, -step)), load_away(pixel + vec2(0, step))),
            );
            let silhouette = smoothstep(0.012, 0.03, (behind - mine) / mine);
            outline = silhouette * under;
            color += vec3(0.55, 0.78, 1.0) * outline * 0.3;
        }

        // Dust settling over scoured ground.
        if storm.residue > 0.0 {
            let tile = world.xz / storm.map_size;
            let known = textureSampleLevel(data, clamped, tile, 0.0);
            let scour = known.a * known.g * (1.0 - under);
            if scour > 0.004 {
                // Long low veils, drawn out along the storm's path.
                let along = dot(world.xz, storm.heading);
                let across = world.x * storm.heading.y - world.z * storm.heading.x;
                let bend = sample_noise(vec3(along * 0.02, across * 0.03, 0.2)).r * 0.16;
                let a = sample_noise(vec3(along * 0.007 - t * 0.012, across * 0.07 + bend, t * 0.006)).r;
                let b = sample_noise(vec3(along * 0.018 - t * 0.03 + 0.4, across * 0.17 + bend, 0.5)).r;
                let cloud = smoothstep(0.5, 0.82, a * 0.65 + b * 0.35) * 0.8;
                color = mix(color, vec3(0.42, 0.21, 0.10), smoothstep(0.0, 0.6, scour) * cloud * 0.75 * (1.0 - shining) * (1.0 - 0.8 * standing(pixel, z, max(i32(size.y / 70.0), 2))));
            }
        }
    }

    // In the storm: sand across the screen, and the edges drown.
    let inside = storm.view.z;
    if inside > 0.0 {
        let side = vec2(-storm.heading.y, storm.heading.x);
        for (var k = 0; k < 2; k++) {
            let at = storm.view.x * (0.5 + f32(k) * 0.28);
            if at < reach {
                let p = origin + ray * at;
                let gust = streaks(
                    dot(p.xz, storm.heading) * 0.045 - t * (0.9 + f32(k) * 0.3),
                    dot(p.xz, side) * 0.3,
                    p.y * 0.3 + f32(k) * 0.4,
                );
                color = mix(color, vec3(0.16, 0.09, 0.095), gust * inside * 0.3 * (1.0 - shining));
            }
        }
        let edge = length((uv - 0.5) * vec2(2.0, 2.1));
        // Thick banks of dust drifting through the edges of the view.
        let border = smoothstep(0.22, 0.95, edge);
        for (var k = 0; k < 2; k++) {
            let at = storm.view.x * (0.62 + f32(k) * 0.24);
            if at < reach && border > 0.0 {
                let p = origin + ray * at;
                let drift = vec3(
                    dot(p.xz, storm.heading) * 0.012 - t * (0.11 + f32(k) * 0.05),
                    p.y * 0.05 + f32(k) * 0.37,
                    dot(p.xz, side) * 0.019,
                );
                let n = sample_noise(drift).r * 0.65 + sample_noise(drift * 2.9).r * 0.35;
                let bank = smoothstep(0.38, 0.6, n) * border * inside * (1.0 - solid * 0.6);
                var tone = mix(vec3(0.014, 0.008, 0.018), vec3(0.14, 0.085, 0.09), smoothstep(0.46, 0.72, n));
                tone += vec3(0.55, 0.62, 1.1) * struck(p.xz) * smoothstep(0.4, 0.75, n);
                color = mix(color, tone, bank * 0.88 * (1.0 - shining));
            }
        }
        let churn = sample_noise(vec3(uv.x * 1.6 - t * 0.21, uv.y * 2.6, t * 0.11)).r;
        let drown = inside * smoothstep(0.6, 1.3, edge + (churn - 0.5) * 0.9);
        color = mix(color, vec3(0.030, 0.017, 0.028), drown * 0.7 * (1.0 - shining));
    }

    var dust = body(pixel, mine);
    // Only a bolt burns through the body of the storm; glass does not.
    dust *= 1.0 - smoothstep(7.0, 14.0, max(color.r, max(color.g, color.b))) * 0.5;
    var result = color * (1.0 - dust.a) + dust.rgb;
    // The dust stays thick; what the player commands is picked out of it by
    // contrast and a warm rim.
    if inside > 0.0 {
        result = mix(result, unit, solid * inside * 0.7);
        result += vec3(0.55, 0.78, 1.0) * outline * inside * 0.35;
    }
    result += vec3(0.75, 0.82, 1.0) * bolts(pos.xy, size) * 3.0 * storm.intensity;
    return vec4(result, 1.0);
}
