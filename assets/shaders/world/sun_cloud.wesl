// The mushroom clouds, raymarched at half resolution, nearest first. Each is a
// rolling ring with a dome on it, a stem drawn up under it and dust running out
// over the ground; noise carried along with the flow gives it its cauliflower.
import bevy_render::view::View;
import super::sun_common::{sun, sample_noise, Cloud};

@group(0) @binding(0) var<uniform> view: View;
@group(0) @binding(4) var depth: texture_depth_2d;

// Smoke, pale dust of the stem, and the ground's own sand for the surge.
const SOOT: vec3<f32> = vec3(0.21, 0.15, 0.115);
const ASH: vec3<f32> = vec3(0.45, 0.36, 0.275);
const DIRT: vec3<f32> = vec3(0.27, 0.165, 0.10);
const SAND: vec3<f32> = vec3(0.40, 0.26, 0.155);
// The low sun, the sky from above and the lit ground from below.
const SUNLIGHT: vec3<f32> = vec3(2.1, 1.42, 0.86);
const SKY: vec3<f32> = vec3(0.16, 0.15, 0.17);
const BOUNCE: vec3<f32> = vec3(0.36, 0.17, 0.07);

// Where in its first step each of four neighbouring rays starts.
fn bayer(p: vec2<u32>) -> f32 {
    let x = p.x % 2u;
    return (f32(x * 2u + (p.y % 2u) * 3u - x * (p.y % 2u) * 4u) + 0.5) / 4.0;
}

fn unproject(uv: vec2<f32>, z: f32) -> vec3<f32> {
    let h = view.world_from_clip * vec4(uv * vec2(2.0, -2.0) + vec2(-1.0, 1.0), z, 1.0);
    return h.xyz / h.w;
}

struct Smoke {
    density: f32,
    // Depth below the billowing surface; negative outside.
    below: f32,
    // 0 in the creases, 1 on the crowns.
    crown: f32,
    albedo: vec3<f32>,
    // Where the noise is read, carried with the flow.
    flow: vec3<f32>,
    // How much of this belongs to the cap, which holds the fire.
    fire: f32,
    // Which way the smooth shape under the billows faces.
    normal: vec3<f32>,
}

struct Billows {
    // How far the surface is pushed out or in, and the finest folds there.
    push: f32,
    crown: f32,
}

// Cauliflower: cell noise at several sizes. `detail` adds finer ones.
fn billows(p: vec3<f32>, detail: u32) -> Billows {
    // The cell noise crowds around 0.68.
    let big = sample_noise(p / 6.0).g - 0.68;
    let mid = sample_noise(p / 2.7 + vec3(0.31, 0.17, 0.53)).g - 0.68;
    var push = big * 3.0 + mid * 1.7;
    var crown = mid + 0.68;
    if detail > 0u {
        let small = sample_noise(p / 1.25 + vec3(0.71, 0.43, 0.13)).g - 0.68;
        push += small * 0.62;
        crown = crown * 0.6 + (small + 0.68) * 0.4;
        if detail > 1u {
            push += (sample_noise(p / 0.62 + vec3(0.19, 0.83, 0.37)).g - 0.68) * 0.2;
        }
    }
    return Billows(push, crown);
}

// `detail`: 0 for shadows, 1 for the eye, 2 adds the finest grain.
fn smoke(c: Cloud, q: vec3<f32>, detail: u32) -> Smoke {
    let age = c.foot.w;
    let cap = c.cap.x;
    let ring = c.cap.y;
    let tube = c.cap.z;
    var out = Smoke(0.0, -9.0, 0.0, SOOT, vec3(0.0), 0.0, vec3(0.0, 1.0, 0.0));
    var rel = q - c.foot.xyz;
    // The wind takes the top first, then tears it.
    let late = max(age - 8.0, 0.0);
    rel -= vec3(0.34, 0.0, 0.12) * late * clamp(rel.y / max(cap, 1.0), 0.0, 1.3);
    let axis = c.axis.xyz;
    let s = dot(rel, axis);
    let radial = rel - axis * s;
    let rho = length(radial);
    let side = normalize(cross(axis, vec3(0.0, 0.0, 1.0)));
    let front = cross(side, axis);
    let plane = vec2(dot(radial, side), dot(radial, front));
    let around = plane / max(rho, 0.001);

    // A high round dome on a flattened underside, and the rim rolling under it.
    let x = rho - ring;
    let y = s - cap;
    let wide = ring + tube;
    let opening = ring / wide;
    let tall = wide * select(mix(1.0, 0.42, min(opening * 1.8, 1.0)), mix(1.0, 0.78, opening), y > 0.0);
    // Fuller in the shoulders than an ellipse.
    let k = pow(vec2(rho / wide, abs(y) / tall), vec2(2.5));
    let dome = (1.0 - pow(k.x + k.y, 0.4)) * wide * mix(1.0, 0.62, opening);
    let rim = tube * 0.86 - length(vec2(x - tube * 0.06, y + tube * 0.12));
    let head = max(dome, rim);

    // The stem, flared at its foot and where it feeds the ring.
    var stem = -9.0;
    let top = cap * c.stem.y;
    if c.stem.x > 0.0 {
        let flare = 1.0 + 1.1 * exp(-max(s, 0.0) / 1.1) + 0.8 * smoothstep(cap - 2.4 * tube, cap, s);
        stem = min(min(c.stem.x * flare - rho, top - s), s + 0.6);
        // A collar of condensed dust part of the way up.
        let collar = c.stem.x * 0.55 * smoothstep(2.0, 3.5, age) - length(vec2(rho - c.stem.x * 1.55, (s - cap * 0.5) * 2.4));
        stem = max(stem, collar);
    }

    // Dust running out low over the ground, thickest at its front.
    let flat = q.xz - c.foot.xz;
    let out_r = length(flat);
    let reach = c.stem.z;
    let h = q.y - c.foot.y;
    let surge = min(c.stem.w * (0.3 + 0.7 * smoothstep(0.35, 0.85, out_r / reach)) - h, reach - out_r);

    if max(max(head, stem), surge) < -1.5 {
        out.below = max(max(head, stem), surge) + 0.5;
        return out;
    }

    var b: Billows;
    let capness = smoothstep(cap - tube * 2.2, cap - tube * 1.1, s);
    if surge > max(head, stem) {
        out.flow = vec3(flat.x * (8.0 / reach), h * 1.3 - age * 0.3, flat.y * (8.0 / reach));
        b = billows(out.flow, detail);
    } else if capness < 0.5 {
        // Up the stem.
        out.flow = vec3(plane.x, s - age * 1.7, plane.y);
        b = billows(out.flow, detail);
    } else {
        // The ring rolls: up through the middle, out, down and under. Two
        // copies of the noise take turns, each turned only a little, so the
        // billows travel without ever being wound into stripes.
        let spin = 1.15 * exp(-age * 0.07) * smoothstep(0.0, 1.2, rho);
        let rise = s - cap;
        let cycle = age / 1.7;
        var push = 0.0;
        var crown = 0.0;
        for (var k = 0u; k < 2u; k++) {
            let phase = fract(cycle + f32(k) * 0.5);
            let weight = 1.0 - abs(phase * 2.0 - 1.0);
            if weight < 0.04 {
                continue;
            }
            let turn = (phase - 0.5) * 1.7 * spin;
            let cs = cos(turn);
            let sn = sin(turn);
            let rolled = vec2(ring + x * cs - rise * sn, x * sn + rise * cs);
            let jump = floor(cycle + f32(k) * 0.5) * 0.37 + f32(k) * 0.51;
            let p = vec3(around.x * rolled.x, rolled.y, around.y * rolled.x) + vec3(jump, jump * 1.7, jump * 2.3) * 3.0;
            if weight > 0.5 || k == 0u {
                out.flow = p;
            }
            let part = billows(p, detail);
            push += part.push * weight;
            crown += (part.crown - 0.68) * weight;
        }
        // Blending flattens noise: give the contrast back.
        let both = 1.0 - abs(fract(cycle) * 2.0 - 1.0);
        let lift = 1.0 / sqrt(both * both + (1.0 - both) * (1.0 - both));
        b = Billows(push * lift, 0.68 + crown * lift);
    }

    let torn = smoothstep(8.0, 19.0, age) * (1.0 - smoothstep(0.5, 0.8, b.crown)) * 2.4;
    // The stem is thin, so it is roughened less.
    let in_head = head + b.push * 0.92 + 0.1 - torn;
    let in_stem = stem + b.push * 0.38 - torn * 0.5;
    let in_surge = surge + b.push * 1.15 - 0.15 - torn * 0.4;
    out.below = max(max(in_head, in_stem), in_surge);
    out.crown = smoothstep(0.38, 0.88, b.crown);
    var weight = 1.0;
    let greyed = smoothstep(2.0, 9.0, age);
    if in_head >= max(in_stem, in_surge) {
        out.albedo = mix(SOOT, ASH, greyed * (0.2 + 0.8 * smoothstep(-tube * 0.4, tube, y)));
        // The dome faces outwards from the middle of the cap, the rim from the ring.
        let core = c.foot.xyz + axis * (cap - wide * 0.15) + (radial / max(rho, 0.001)) * min(rho, ring) * 0.35;
        out.normal = normalize(q - core);
        out.fire = 1.0;
        weight = 1.6;
    } else if in_stem >= in_surge {
        out.albedo = mix(DIRT, ASH, greyed * 0.25 + 0.4 * smoothstep(cap * 0.5, cap, s));
        out.fire = 0.3;
        out.normal = radial / max(rho, 0.001);
    } else {
        out.albedo = mix(DIRT * 0.8, SAND, smoothstep(0.3, 0.9, out_r / reach));
        let away = flat / max(out_r, 0.001);
        out.normal = normalize(vec3(away.x, h / max(c.stem.w, 0.1) * 1.6 - 0.5, away.y));
        weight = 0.4 * (1.0 - 0.5 * smoothstep(2.0, 5.0, age)) * (1.0 - smoothstep(4.0, 9.5, age));
    }
    out.density = c.axis.w * weight * smoothstep(0.0, 0.07, out.below) * smoothstep(-0.1, 0.25, h);
    return out;
}

// The glow of hot gas by temperature, black body in spirit.
fn glow(t: f32) -> vec3<f32> {
    var c = vec3(0.45, 0.018, 0.0) * smoothstep(0.12, 0.34, t);
    c = mix(c, vec3(2.0, 0.26, 0.008), smoothstep(0.34, 0.55, t));
    c = mix(c, vec3(6.0, 1.7, 0.12), smoothstep(0.55, 0.8, t));
    c = mix(c, vec3(9.0, 5.5, 1.8), smoothstep(0.8, 1.05, t));
    return mix(c, vec3(16.0, 14.0, 11.0), smoothstep(1.1, 1.4, t));
}

// Under the storm the day is dim and violet.
fn gloom(q: vec3<f32>) -> vec3<f32> {
    if sun.storm.z <= 0.0 {
        return vec3(1.0);
    }
    let under = 1.0 - smoothstep(0.8, 1.05, length(q.xz - sun.storm.xy) / sun.storm.z);
    return mix(vec3(1.0), vec3(0.34, 0.29, 0.36), under);
}

// Where a ray passes the ball that holds a cloud; nothing when near > far.
fn bounds(c: Cloud, origin: vec3<f32>, ray: vec3<f32>) -> vec2<f32> {
    let centre = c.foot.xyz + vec3(0.0, 2.5, 0.0) + c.axis.xyz * 2.5;
    let radius = max(c.stem.z + 1.5, 9.5) + max(c.foot.w - 8.0, 0.0) * 0.4;
    let o = origin - centre;
    let b = dot(o, ray);
    let disc = b * b - dot(o, o) + radius * radius;
    if disc <= 0.0 {
        return vec2(1.0, 0.0);
    }
    var near = max(-b - sqrt(disc), 0.0);
    var far = -b + sqrt(disc);
    // And between the ground and just over the dome.
    let ry = select(ray.y, 1e-4, abs(ray.y) < 1e-4);
    let y0 = (c.foot.y - 1.0 - origin.y) / ry;
    let y1 = (c.foot.y + c.cap.x + c.cap.z * 2.0 + 1.0 - origin.y) / ry;
    near = max(near, min(y0, y1));
    far = min(far, max(y0, y1));
    return vec2(near, far);
}

struct Ray {
    color: vec3<f32>,
    clear: f32,
    // Distance of the first smoke met.
    hit: f32,
}

// Marches one cloud into what is already there.
fn march(c: Cloud, origin: vec3<f32>, ray: vec3<f32>, limit: f32, jitter: f32, so_far: Ray) -> Ray {
    var out = so_far;
    let span = bounds(c, origin, ray);
    let near = span.x;
    let far = min(span.y, limit);
    if far <= near || c.axis.w <= 0.0 {
        return out;
    }
    let steps = sun.steps.x;
    let base = max((far - near) / f32(steps) * 1.4, 0.24);
    var t = near + base * jitter;
    // The last place seen to be clear air.
    var outside = near;
    let age = c.foot.w;
    let heat = c.cap.w;
    let toward = sun.light.xyz;
    for (var i = 0u; i < steps && t < far; i++) {
        var q = origin + ray * t;
        var d = smoke(c, q, 2u);
        if d.density <= 0.003 {
            outside = t;
            t += max(base, -d.below * 0.55);
            continue;
        }
        if outside > 0.0 && t - outside > 0.05 {
            // Find the skin itself: whole steps would leave it grainy.
            var inside = t;
            for (var k = 0u; k < 4u; k++) {
                let half = (outside + inside) * 0.5;
                if smoke(c, origin + ray * half, 1u).density > 0.003 {
                    inside = half;
                } else {
                    outside = half;
                }
            }
            t = inside + 0.1;
            q = origin + ray * t;
            d = smoke(c, q, 2u);
        }
        outside = -1.0;
        let alpha = 1.0 - exp(-d.density * min(base, far - t));
        if alpha > 0.003 {
            out.hit = min(out.hit, t);
            // How deep the smoke lies towards the sun, near by for the billows and
            // further off for the whole form. Depths change gently, so the light
            // rolls over the billows; densities would cut it into patches.
            var lit = 1.0 - smoothstep(-0.32, 0.5, smoke(c, q + toward * 0.42, 1u).below);
            if sun.steps.y > 2u {
                lit *= 0.4 + 0.6 * (1.0 - smoothstep(-0.5, 1.1, smoke(c, q + toward * 1.25, 0u).below));
            }
            // Light that scattered more than once still arrives, weakly.
            lit = 0.07 + 0.93 * lit;
            let open_sky = smoke(c, q + vec3(0.0, 0.9, 0.0), 1u).below;
            let sky = 1.0 - 0.55 * smoothstep(-0.3, 0.9, open_sky);
            let crease = 0.46 + 0.68 * d.crown;
            let height = clamp((q.y - c.foot.y) / 7.0, 0.0, 1.0);
            var shade = d.albedo * crease * (SUNLIGHT * lit * (0.62 + 0.5 * d.crown)
                + SKY * sky * (0.55 + 0.45 * height)
                + BOUNCE * mix(0.45, 1.0, min(d.fire * 3.0, 1.0)) * (1.0 - height) * (1.0 - 0.5 * sky));
            // The cap's underside is in its own shade, which draws its outline.
            if d.fire >= 1.0 {
                let under = dot(q - c.foot.xyz, c.axis.xyz) - c.cap.x;
                shade *= 0.5 + 0.5 * smoothstep(-c.cap.z, c.cap.z * 0.5, under);
            }
            // Light on the whole form, so it is a solid body and not a blot.
            shade *= 0.5 + 0.95 * smoothstep(-0.4, 0.9, dot(d.normal, toward));
            // Smoke with fire behind it is brown; pale grey over orange reads pink.
            shade *= mix(vec3(1.0), vec3(0.92, 0.74, 0.58), smoothstep(0.15, 0.45, heat) * min(d.fire * 3.0, 1.0));
            shade *= gloom(q);
            // Fire: the whole ball at first, then what shows between the folds.
            if heat > 0.0 && d.fire > 0.0 {
                let vent = sample_noise(d.flow / 4.2 + vec3(0.0, age * 0.04, 0.0)).r * 0.65
                    + sample_noise(d.flow / 1.7).r * 0.35;
                let buried = smoothstep(0.0, 1.5, d.below);
                // Hot gas wells up between cool folds of smoke.
                let folds = smoothstep(0.45, 0.66, vent + (1.0 - d.crown) * 0.16);
                var temp = heat * d.fire * (0.08 + 1.1 * folds + 0.16 * buried + 0.7 * smoothstep(1.6, 0.15, age));
                // Once the ball has opened, fire shows only deep in the creases
                // and under the cap: the lit top and the rim are smoke.
                let opened = smoothstep(1.4, 3.8, age);
                let under = 1.0 - smoothstep(-0.35, 0.45, d.normal.y);
                let crease = (1.0 - smoothstep(0.35, 0.95, d.crown)) * smoothstep(0.05, 0.6, d.below);
                temp *= mix(1.0, max(under, crease), opened);
                temp = min(temp, mix(1.6, 0.68, opened));
                shade = shade * (1.0 - smoothstep(0.3, 0.9, temp)) + glow(temp);
                // The glow from within reddens the smoke in the folds.
                shade += vec3(0.12, 0.012, 0.001) * heat * d.fire * crease * max(under, 0.3);
            }
            out.color += shade * alpha * out.clear;
            out.clear *= 1.0 - alpha;
            if out.clear < 0.02 {
                out.clear = 0.0;
                return out;
            }
        }
        t += base;
    }
    return out;
}

// How much of the sun the cloud lets through to the ground at `p`.
fn shadow(c: Cloud, p: vec3<f32>) -> f32 {
    let toward = sun.light.xyz;
    let span = bounds(c, p, toward);
    if span.y <= span.x || c.axis.w <= 0.0 {
        return 1.0;
    }
    let step = (span.y - span.x) / 8.0;
    var tau = 0.0;
    for (var i = 0u; i < 8u; i++) {
        tau += smoke(c, p + toward * (span.x + step * (f32(i) + 0.5)), 0u).density * step;
    }
    return exp(-tau * 0.7);
}

// What a storm standing in front of the smoke leaves of it.
fn veiled(origin: vec3<f32>, ray: vec3<f32>, hit: f32) -> f32 {
    let radius = sun.storm.z;
    if radius <= 0.0 {
        return 1.0;
    }
    var dusty = 0.0;
    let step = hit / 10.0;
    for (var i = 0u; i < 10u; i++) {
        let q = origin + ray * step * (f32(i) + 0.5);
        let r = length(q.xz - sun.storm.xy) / radius;
        // The wall stands near the rim; the middle is open air.
        let wall = smoothstep(0.55, 0.75, r) * (1.0 - smoothstep(0.92, 1.05, r));
        let thick = max(wall, 0.12 * (1.0 - smoothstep(0.9, 1.05, r)));
        dusty += thick * (1.0 - smoothstep(0.35, 0.8, q.y / sun.storm.w)) * step;
    }
    return exp(-dusty * 0.22);
}

@fragment
fn fragment(@builtin(position) pos: vec4<f32>) -> @location(0) vec4<f32> {
    if sun.count.z == 0u {
        return vec4(0.0);
    }
    let size = vec2<i32>(textureDimensions(depth));
    let pixel = min(vec2<i32>(pos.xy) * 2 + 1, size - 1);
    let uv = (vec2<f32>(pixel) + 0.5) / vec2<f32>(size);
    let z = textureLoad(depth, pixel, 0);
    let origin = view.world_position;
    let ray = normalize(unproject(uv, 1.0) - origin);
    var limit = 1e5;
    if z > 0.0 {
        limit = distance(unproject(uv, z), origin);
    }
    var out = Ray(vec3(0.0), 1.0, 1e5);
    for (var i = 0u; i < sun.count.z && out.clear > 0.0; i++) {
        out = march(sun.clouds[i], origin, ray, limit, bayer(vec2<u32>(pos.xy)), out);
    }
    if out.hit < 1e5 {
        let seen = veiled(origin, ray, out.hit);
        out.color *= seen;
        out.clear = 1.0 - (1.0 - out.clear) * seen;
    }
    // The shadow it throws darkens what lies behind.
    if z > 0.0 && out.clear > 0.05 {
        let ground = origin + ray * limit;
        var shade = 1.0;
        for (var i = 0u; i < sun.count.z; i++) {
            shade *= shadow(sun.clouds[i], ground);
        }
        out.clear *= 0.45 + 0.55 * shade;
    }
    return vec4(out.color, 1.0 - out.clear);
}
