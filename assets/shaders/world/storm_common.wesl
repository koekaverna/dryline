// What the storm passes share: the frame's numbers and the shape of the dust.

struct Storm {
    center: vec2<f32>,
    heading: vec2<f32>,
    sun: vec4<f32>,
    // x: distance to the point the camera looks at, y: how far to open the view,
    // z: the looked-at point is inside, w: the storm is near.
    view: vec4<f32>,
    map_size: vec2<f32>,
    radius: f32,
    height: f32,
    intensity: f32,
    time: f32,
    residue: f32,
    steps: u32,
    flashes: array<vec4<f32>, 8>,
}

@group(0) @binding(1) var<uniform> storm: Storm;
@group(0) @binding(2) var noise: texture_3d<f32>;
@group(0) @binding(3) var tiling: sampler;

fn sample_noise(p: vec3<f32>) -> vec2<f32> {
    return textureSampleLevel(noise, tiling, p, 0.0).rg;
}

struct Dust {
    density: f32,
    // Signed depth below the billowing surface; negative outside.
    depth: f32,
    // 0 in the creases between billows, 1 on their crowns.
    crown: f32,
}

// A weather front, in units of the radius: `along` its heading and `across` it.
// A shelf of billows rides a gently bent line near the leading edge, a lower
// torn wake drags behind and ragged tails trail off the ends. The dense dust
// stays inside the damage circle; only thin wisps leave it.
fn dust(q: vec3<f32>, fine: bool) -> Dust {
    let radius = storm.radius;
    let rel = q.xz - storm.center;
    let along = dot(rel, storm.heading) / radius;
    let across = (rel.x * storm.heading.y - rel.y * storm.heading.x) / radius;
    let r = length(vec2(along, across));
    let side = abs(across);
    if r > 1.8 || q.y > storm.height * 1.3 {
        return Dust(0.0, -max((r - 1.75) * radius, q.y - storm.height * 1.25), 0.0);
    }
    let h = q.y / storm.height;

    // Billows churn upwards and roll out over the leading edge.
    var p = vec3(rel.x, q.y * 1.25 - storm.time * 1.2, rel.y);
    p -= vec3(storm.heading.x, 0.0, storm.heading.y) * storm.time * 1.1;
    let big = sample_noise(p / (radius * 1.1)).g;
    let mid = sample_noise(p / (radius * 0.45) + vec3(0.31, 0.17, 0.53)).g;
    // The cell noise crowds around 0.68; centred, the billows go both ways.
    var push = (big - 0.68) * 1.5 + (mid - 0.68) * 0.9;
    var crown = mid;
    if fine {
        let small = sample_noise(p / (radius * 0.17) + vec3(0.71, 0.43, 0.13)).g;
        push += (small - 0.68) * 0.4;
        crown = mid * 0.65 + small * 0.35;
    }

    // The crest line bends back a little towards the ends and leans forward
    // with height. Billows swell and hollow its faces.
    let ridge = 0.5 - 0.08 * across * across + 0.24 * smoothstep(0.1, 0.75, h);
    let back = ridge - along - push * 0.3 * smoothstep(0.08, 0.35, h);
    // Uneven towers along the line, not a dome.
    let tower = sample_noise(vec3(across * 0.85 + 0.2, storm.time * 0.012, 0.37)).r;
    let ends = 1.0 - 0.35 * smoothstep(0.7, 1.1, side);
    let crest = (0.7 + 0.5 * smoothstep(0.3, 0.7, tower)) * ends;
    // A narrow wall on a low blanket of dust, not a filled circle.
    let wall = smoothstep(-0.1, 0.02, back) * (1.0 - smoothstep(0.16, 0.44, back));
    let wake = smoothstep(0.3, 0.6, back);
    // Behind the crest lower billows roll on to the far edge.
    let roll = sample_noise(vec3(along * 0.9 + 0.3, storm.time * 0.02, across * 0.9)).r;
    let top = storm.height * max(crest * wall, mix(0.2, 0.17 + 0.3 * smoothstep(0.35, 0.72, roll), wake));

    // The foot stays where it hurts; higher up the billows bite deep inwards.
    let bite = clamp(push * 0.12, -0.05, 0.04) + min(push * 0.55 - 0.1, 0.0) * smoothstep(0.08, 0.4, h);
    let body = min((0.99 - r + bite) * radius, top - q.y + push * storm.height * mix(0.55, 0.24, wake));

    // Wisps: tails drawn back from the ends, and shreds behind.
    let tail = min(
        min(1.72 - side, side - 0.6),
        0.34 * (1.9 - side) - abs(along - (0.44 - 0.9 * (side - 0.82)) - push * 0.14),
    );
    let shred = min(1.4 - r, min(-along - 0.4, 0.75 - side));
    let wisp = min(max(tail, shred) * radius, storm.height * (0.3 + 0.35 * push) - q.y);

    var density = smoothstep(-radius * 0.004, radius * 0.022, body);
    var below = body;
    // The wake is torn into streaks; the front is solid.
    if wake > 0.0 || body < 0.0 {
        let flow = sample_noise(vec3(along * 0.3 + storm.time * 0.035, q.y / radius * 0.7, across * 1.15 + push * 0.08)).r;
        let torn = smoothstep(0.36, 0.66, flow);
        density *= mix(1.0, 0.2 + 0.65 * torn, wake);
        let thin = smoothstep(0.0, radius * 0.07, wisp) * torn * select(0.14, 0.55, tail > shred);
        if thin > density {
            density = thin;
            crown = torn;
        }
        below = max(below, wisp);
    }
    // A bed of dust over the whole damage circle: whatever the billows do,
    // no clear ground shows inside it.
    let bed = min((0.98 - r) * radius, max(storm.height * 0.22, 2.6) * (1.0 + push * 0.3) - q.y);
    if bed > 0.0 {
        let clot = sample_noise(p / (radius * 0.33) + vec3(0.13, 0.57, 0.29)).r;
        let fill = smoothstep(0.0, 1.0, bed) * (0.22 + 0.5 * smoothstep(0.3, 0.75, clot));
        if fill > density {
            density = fill;
            crown = clot;
        }
        below = max(below, bed);
    }
    return Dust(density * smoothstep(0.0, 0.5, storm.intensity), below, crown);
}

// How much of the ground at `p` lies under the storm: the damage circle, its
// edge frayed by about a tile.
fn footprint(p: vec2<f32>) -> f32 {
    let ragged = (sample_noise(vec3(p * 0.06, storm.time * 0.045)).r - 0.5) * 2.4;
    let r = length(p - storm.center) + ragged;
    return (1.0 - smoothstep(storm.radius - 1.5, storm.radius + 1.5, r)) * smoothstep(0.0, 0.6, storm.intensity);
}
