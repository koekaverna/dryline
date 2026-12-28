// The body of the storm, raymarched at half resolution.
import bevy_render::view::View;
import super::storm_common::{storm, dust, sample_noise};

@group(0) @binding(0) var<uniform> view: View;
@group(0) @binding(4) var depth: texture_depth_2d;

// Heavy brown, rust and violet-grey; the sun only catches the upper edges.
const FOOT: vec3<f32> = vec3(0.012, 0.0065, 0.009);
const MID: vec3<f32> = vec3(0.064, 0.026, 0.016);
const HIGH: vec3<f32> = vec3(0.066, 0.029, 0.025);
const SUNLIGHT: vec3<f32> = vec3(0.09, 0.032, 0.014);

// Where in its first step each of four neighbouring rays starts.
fn bayer(p: vec2<u32>) -> f32 {
    let x = p.x % 2u;
    return (f32(x * 2u + (p.y % 2u) * 3u - x * (p.y % 2u) * 4u) + 0.5) / 4.0;
}

fn unproject(uv: vec2<f32>, z: f32) -> vec3<f32> {
    let h = view.world_from_clip * vec4(uv * vec2(2.0, -2.0) + vec2(-1.0, 1.0), z, 1.0);
    return h.xyz / h.w;
}

// Light from the bolts scattered around `q`: the strongest wins, or they burn white.
fn charge(q: vec3<f32>) -> f32 {
    let reach = storm.radius * 0.2;
    var glow = 0.0;
    for (var i = 0u; i < 8u; i++) {
        let flash = storm.flashes[i];
        let away = q - flash.xyz;
        glow = max(glow, flash.w / (1.0 + dot(away, away) / (reach * reach) * 2.5));
    }
    return glow;
}

// Around a camera that is in the dust: torn, racing clots instead of a solid,
// thicker towards the edges of the screen so that sight is short there.
fn murk(q: vec3<f32>, edge: f32) -> vec2<f32> {
    let along = dot(q.xz, storm.heading);
    let across = q.x * storm.heading.y - q.z * storm.heading.x;
    let p = vec3(along * 0.035 - storm.time * 0.55, q.y * 0.11, across * 0.1);
    let clot = smoothstep(0.34, 0.72, sample_noise(p).r * 0.62 + sample_noise(p * 2.7 + 0.43).r * 0.38);
    return vec2(mix(0.011, 0.066, edge * edge) * (0.2 + 2.3 * clot), clot);
}

@fragment
fn fragment(@builtin(position) pos: vec4<f32>) -> @location(0) vec4<f32> {
    let size = vec2<i32>(textureDimensions(depth));
    let pixel = min(vec2<i32>(pos.xy) * 2 + 1, size - 1);
    let uv = (vec2<f32>(pixel) + 0.5) / vec2<f32>(size);
    let z = textureLoad(depth, pixel, 0);
    let origin = view.world_position;
    let ray = normalize(unproject(uv, 1.0) - origin);

    // The cylinder and slab that hold all the dust.
    let reach = storm.radius * 1.8;
    let o = origin.xz - storm.center;
    let a = max(dot(ray.xz, ray.xz), 1e-6);
    let b = dot(o, ray.xz);
    let disc = b * b - a * (dot(o, o) - reach * reach);
    if disc <= 0.0 || storm.intensity <= 0.0 {
        return vec4(0.0);
    }
    var near = max((-b - sqrt(disc)) / a, 0.0);
    var far = (-b + sqrt(disc)) / a;
    let ry = select(ray.y, 1e-4, abs(ray.y) < 1e-4);
    let y0 = (-0.5 - origin.y) / ry;
    let y1 = (storm.height * 1.3 - origin.y) / ry;
    near = max(near, min(y0, y1));
    far = min(far, max(y0, y1));
    if z > 0.0 {
        far = min(far, distance(unproject(uv, z), origin));
    }
    if far <= near {
        return vec4(0.0);
    }

    // The player's view is opened in front of the camera when it is in the dust,
    // least in the middle of the screen: short sight towards the edges.
    let edge = smoothstep(0.3, 1.3, length((uv - 0.5) * vec2(2.0, 2.2)));
    let focus = storm.view.x;

    let base = storm.radius * mix(0.05, 0.03, smoothstep(40.0, 70.0, f32(storm.steps)));
    var t = near + base * bayer(vec2<u32>(pos.xy)) * 1.3;
    var color = vec3(0.0);
    var clear = 1.0;
    let toward_sun = storm.sun.xyz;
    let forward = pow(max(dot(ray, toward_sun), 0.0), 3.0);

    for (var i = 0u; i < storm.steps && t < far; i++) {
        let q = origin + ray * t;
        let d = dust(q, true);
        if d.density <= 0.004 {
            t += max(base * 1.5, -d.depth * 0.7);
            continue;
        }
        let torn = storm.view.y * (1.0 - smoothstep(focus * 1.25, focus * 2.1, t));
        var density = d.density;
        var clot = 0.0;
        if torn > 0.0 {
            let m = murk(q, edge);
            density = mix(density, m.x * min(density * 3.0, 1.0), torn);
            clot = m.y;
        }
        density *= smoothstep(2.0, 9.0, t);

        let stride = base * (1.0 + (1.0 - clear) * 1.3 + torn) + t * 0.0025;
        // The last step stops at the ground, or its length would draw contour lines.
        let alpha = 1.0 - exp(-density * min(stride, far - t) * 2.4);
        if alpha > 0.0005 {
            let y = clamp(q.y / storm.height, 0.0, 1.0);
            let glow = charge(q);
            var shade = vec3(0.0);
            var crown = clot;
            if torn < 0.999 {
                // Two probes towards the sun give the billows their relief.
                let s1 = dust(q + toward_sun * storm.radius * 0.055, false).density;
                let s2 = dust(q + toward_sun * storm.radius * 0.17, false).density;
                let lit = exp(-(s1 * 1.7 + s2 * 1.6));
                let buried = smoothstep(0.0, storm.radius * 0.22, d.depth);
                // Grain finer than the shape, so the faces never look airbrushed.
                let grain = sample_noise(vec3(q.x, q.y * 1.4 - storm.time * 1.2, q.z) / (storm.radius * 0.17)).g;
                crown = mix(d.crown, smoothstep(0.2, 0.85, d.crown), 0.7) * (0.93 + 0.14 * grain);

                shade = mix(FOOT, MID, smoothstep(0.03, 0.42, y));
                shade = mix(shade, HIGH, smoothstep(0.42, 0.92, y));
                // A third probe up and out finds the creases, so the shaded face
                // and the foot keep their billows without any sun.
                let out_dir = normalize(q.xz - storm.center + vec2(0.001, 0.0));
                let probe = dust(q + vec3(out_dir.x, 1.1, out_dir.y) * storm.radius * 0.07, true);
                let open_sky = 1.0 - smoothstep(-storm.radius * 0.07, storm.radius * 0.09, probe.depth);
                shade *= (0.35 + 1.0 * crown) * (0.34 + 1.15 * open_sky * open_sky) * mix(1.0, 0.6, buried);
                // Amber spilling over the upper shoulders, and sand light below.
                shade += vec3(0.05, 0.02, 0.012) * open_sky * open_sky * crown * crown * smoothstep(0.14, 0.75, y);
                shade += vec3(0.03, 0.01, 0.004) * crown * open_sky * (1.0 - smoothstep(0.08, 0.4, y));
                // A flat dark base along the whole length.
                shade *= 0.45 + 0.55 * smoothstep(0.05, 0.28, y);
                shade = mix(vec3(0.052, 0.027, 0.028) * (0.6 + 0.8 * crown), shade, smoothstep(0.1, 0.7, d.density));
                let high = smoothstep(0.12, 0.82, y);
                // The crest catches what is left of the day all along the front.
                shade += vec3(0.042, 0.018, 0.011) * smoothstep(0.42, 0.7, y) * open_sky * crown * smoothstep(0.1, 0.7, d.density);
                shade += SUNLIGHT * lit * lit * high * high * (0.1 + 1.55 * crown) * (1.0 + forward * 0.6);

                // Restless charge deep in the foot.
                let spark = sample_noise(q / (storm.radius * 0.7) + vec3(0.0, storm.time * 0.4, 0.0)).r;
                shade += vec3(0.085, 0.045, 0.16) * smoothstep(0.66, 0.86, spark) * crown * (1.0 - smoothstep(0.08, 0.4, y))
                    * (0.6 + 0.4 * sin(storm.time * 9.0 + q.x));
                crown = mix(crown, clot, torn);
            }
            // Around the camera no sun reaches in.
            shade = mix(shade, mix(vec3(0.020, 0.007, 0.018), vec3(0.17, 0.062, 0.026), clot), torn);
            // Bolts light whole billows.
            shade += vec3(0.75, 0.8, 1.8) * glow * glow * glow * (0.03 + 3.0 * crown * crown) * mix(1.0, 0.55, torn);

            color += shade * alpha * clear;
            clear *= 1.0 - alpha;
            if clear < 0.02 {
                clear = 0.0;
                break;
            }
        }
        t += stride;
    }
    return vec4(color, 1.0 - clear);
}
