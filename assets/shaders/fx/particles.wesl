// Every particle, decal and beam in one instanced draw with premultiplied
// blending: `additive` slides each instance from opaque smoke to pure light.
import bevy_render::view::View;

struct Sun {
    // xyz: direction towards the sun.
    direction: vec4<f32>,
    light: vec4<f32>,
    ambient: vec4<f32>,
};

@group(0) @binding(0) var<uniform> view: View;
@group(0) @binding(1) var<uniform> sun: Sun;

// Keep in step with `Shape` in particles/mod.rs.
const GLOW: u32 = 0u;
const SMOKE: u32 = 1u;
const STREAK: u32 = 2u;
const BOLT: u32 = 3u;
const SHARD: u32 = 4u;
const FLASH: u32 = 5u;
const RING: u32 = 6u;
const SCORCH: u32 = 7u;
const POOL: u32 = 8u;
const CHIP: u32 = 9u;
const TRAIL: u32 = 10u;

struct Instance {
    @location(0) pos_size: vec4<f32>,
    @location(1) axis_rot: vec4<f32>,
    @location(2) color: vec4<f32>,
    // shape, additive, ground height, softness
    @location(3) params: vec4<f32>,
};

struct VertexOut {
    @builtin(position) clip: vec4<f32>,
    @location(0) uv: vec2<f32>,
    @location(1) color: vec4<f32>,
    @location(2) world: vec3<f32>,
    @location(3) @interpolate(flat) params: vec4<f32>,
    @location(4) @interpolate(flat) seed: f32,
    // Half length of a bolt segment, in widths.
    @location(5) @interpolate(flat) extent: f32,
    // Cosine and sine of a billboard's turn, to bring its normals to the screen.
    @location(6) @interpolate(flat) turn: vec2<f32>,
};

@vertex
fn vertex(@builtin(vertex_index) index: u32, i: Instance) -> VertexOut {
    var corners = array<vec2<f32>, 6>(
        vec2(-1.0, -1.0), vec2(1.0, -1.0), vec2(1.0, 1.0),
        vec2(-1.0, -1.0), vec2(1.0, 1.0), vec2(-1.0, 1.0),
    );
    let uv = corners[index];
    let shape = u32(i.params.x);
    let centre = i.pos_size.xyz;
    let size = i.pos_size.w;
    let to_eye = normalize(view.world_position - centre);
    var world: vec3<f32>;
    var pull = 0.0;
    var reach = 0.0;
    if shape == STREAK || shape == BOLT || shape == TRAIL {
        // `axis` is the half length; the quad turns about it to face the camera.
        let axis = i.axis_rot.xyz;
        let side = normalize(cross(axis, to_eye) + vec3(0.0, 1e-5, 0.0));
        // Bolts overrun their ends by one width so that joints stay round.
        let half = max(length(axis), 1e-4);
        let over = select(0.0, size, shape == BOLT);
        reach = (half + over) / half;
        world = centre + axis * uv.x * reach + side * uv.y * size;
        pull = size;
    } else if shape >= RING && shape <= POOL {
        // `axis` is the surface normal of a decal lying on the ground.
        let n = normalize(i.axis_rot.xyz);
        let t = normalize(cross(n, vec3(sin(i.axis_rot.w), 0.0, cos(i.axis_rot.w))));
        let b = cross(n, t);
        world = centre + (t * uv.x + b * uv.y) * size;
        pull = 0.12;
    } else {
        let c = cos(i.axis_rot.w);
        let s = sin(i.axis_rot.w);
        let r = vec2(uv.x * c - uv.y * s, uv.x * s + uv.y * c);
        let right = view.world_from_view[0].xyz;
        let up = view.world_from_view[1].xyz;
        world = centre + (right * r.x + up * r.y) * size;
        pull = size;
    }

    var out: VertexOut;
    out.clip = view.clip_from_world * vec4(world, 1.0);
    // Depth is taken from a point nearer the camera so puffs are not sliced by
    // the ground; the height fade in the fragment shader grounds them instead.
    let pulled = view.clip_from_world * vec4(world + to_eye * pull, 1.0);
    out.clip.z = pulled.z / pulled.w * out.clip.w;
    out.uv = uv;
    if shape == BOLT {
        // Position along and across the segment, in widths.
        let half = length(i.axis_rot.xyz) / max(size, 1e-4);
        out.uv = vec2(uv.x * (half + 1.0), uv.y);
    }
    out.extent = select(0.0, length(i.axis_rot.xyz) / max(size, 1e-4), shape == BOLT);
    out.color = i.color;
    out.world = world;
    out.turn = vec2(cos(i.axis_rot.w), sin(i.axis_rot.w));
    // Smoke the camera is inside of thins away instead of filling the screen.
    if shape == SMOKE {
        out.color.a *= smoothstep(1.0, 5.0, distance(view.world_position, centre) - size);
    }
    out.params = i.params;
    out.seed = fract(i.axis_rot.w * 0.1591 + i.params.z * 7.13 + f32(shape) * 0.37);
    return out;
}

// Integer hash: a float one breaks into visible blocks at large coordinates.
fn hash(p: vec2<f32>) -> f32 {
    let q = vec2<u32>(vec2<i32>(p));
    var h = (q.x * 1597334673u) ^ (q.y * 3812015801u);
    h = (h ^ (h >> 15u)) * 2246822519u;
    return f32((h ^ (h >> 13u)) >> 8u) / 16777216.0;
}

fn noise(p: vec2<f32>) -> f32 {
    let i = floor(p);
    let f = fract(p);
    let u = f * f * (3.0 - 2.0 * f);
    return mix(
        mix(hash(i), hash(i + vec2(1.0, 0.0)), u.x),
        mix(hash(i + vec2(0.0, 1.0)), hash(i + vec2(1.0, 1.0)), u.x),
        u.y,
    );
}

// Value noise with its slope: x is the value, yz the gradient.
fn noise_d(p: vec2<f32>) -> vec3<f32> {
    let i = floor(p);
    let f = fract(p);
    let u = f * f * (3.0 - 2.0 * f);
    let du = 6.0 * f * (1.0 - f);
    let a = hash(i);
    let b = hash(i + vec2(1.0, 0.0));
    let c = hash(i + vec2(0.0, 1.0));
    let d = hash(i + vec2(1.0, 1.0));
    let k = a - b - c + d;
    return vec3(
        a + (b - a) * u.x + (c - a) * u.y + k * u.x * u.y,
        du * vec2(b - a + k * u.y, c - a + k * u.x),
    );
}

@fragment
fn fragment(in: VertexOut) -> @location(0) vec4<f32> {
    let shape = u32(in.params.x);
    let additive = in.params.y;
    let uv = in.uv;
    let r = length(uv);
    var rgb = in.color.rgb;
    var mask = 0.0;

    if shape == GLOW || shape == POOL {
        let f = saturate(1.0 - r);
        mask = f * f;
    } else if shape == SMOKE {
        // Three octaves of billows; their slope bends the normal of a ball.
        let p = uv * 1.6 + in.seed * 37.0;
        let low = noise_d(p);
        let mid = noise_d(p * 2.3 + vec2(5.2, 1.3));
        let fine = noise_d(p * 5.1 + vec2(1.7, 9.2));
        let n = low.x * 0.55 + mid.x * 0.3 + fine.x * 0.15;
        let slope = low.yz * 0.55 + mid.yz * (0.3 * 2.3) + fine.yz * (0.15 * 5.1);
        // The second factor keeps the noise from reaching the corners of the quad.
        mask = smoothstep(0.0, 0.5, 1.0 - r - (n - 0.5) * 1.25) * smoothstep(1.0, 0.8, r);
        let flat_xy = clamp(uv * 0.85 - slope * 0.3, vec2(-1.0), vec2(1.0));
        let z = sqrt(max(1.0 - dot(flat_xy, flat_xy), 0.08));
        let xy = vec2(flat_xy.x * in.turn.x - flat_xy.y * in.turn.y, flat_xy.x * in.turn.y + flat_xy.y * in.turn.x);
        let normal = normalize(
            view.world_from_view[0].xyz * xy.x
            + view.world_from_view[1].xyz * xy.y
            + view.world_from_view[2].xyz * z);
        // Fire: emission with dark folds, or it reads as flat pastel.
        let fire = step(1.0, max(rgb.r, rgb.g));
        let churn = 0.3 + 2.0 * smoothstep(0.25, 0.8, mid.x) * (1.2 - r);
        // Sunlit on one side, in its own shadow on the other, darker in the
        // creases; thin edges let a low sun through.
        let towards = dot(normal, sun.direction.xyz);
        let sky = sun.ambient.rgb * (0.8 + 0.3 * normal.y);
        let through = (1.0 - mask) * saturate(dot(normalize(in.world - view.world_position), sun.direction.xyz)) * 0.5;
        let lit = (sky + sun.light.rgb * (smoothstep(-0.3, 0.95, towards) + through)) * (0.68 + 0.64 * n);
        rgb *= mix(mix(lit, vec3(1.0), additive), vec3(churn, churn * churn * 0.8, churn * churn * 0.6), fire);
    } else if shape == TRAIL {
        // Soft across, unbroken along; the grain is fixed in the world.
        let across = saturate(1.0 - uv.y * uv.y);
        let grain = noise(in.world.xz * 7.0 + vec2(in.world.y * 5.0, 0.0));
        mask = across * across * (0.65 + 0.7 * grain);
        rgb *= sun.ambient.rgb + sun.light.rgb * (0.55 + 0.25 * uv.y);
    } else if shape == STREAK {
        // Hot head at +x, fading tail.
        let along = smoothstep(-1.0, 0.7, uv.x) * smoothstep(1.0, 0.75, uv.x);
        let across = saturate(1.0 - abs(uv.y));
        mask = along * across * across;
        rgb += vec3(pow(across, 6.0) * along) * max(rgb.r, max(rgb.g, rgb.b)) * 0.5;
    } else if shape == BOLT {
        let across = saturate(1.0 - length(vec2(max(abs(uv.x) - in.extent, 0.0), uv.y)));
        let core = smoothstep(0.65, 0.92, across);
        mask = across * across * across * 0.5 + core * 0.8;
        rgb += vec3(core) * max(rgb.r, max(rgb.g, rgb.b)) * 0.6;
    } else if shape == SHARD {
        let d = abs(uv.x) * 2.4 + abs(uv.y);
        let glint = max(0.0, 1.0 - abs(uv.x) * 14.0) * max(0.0, 1.0 - abs(uv.y))
            + max(0.0, 1.0 - abs(uv.y) * 14.0) * max(0.0, 1.0 - abs(uv.x));
        mask = saturate(smoothstep(1.0, 0.7, d) + glint * 0.6);
    } else if shape == FLASH {
        let angle = atan2(uv.y, uv.x);
        let spikes = 0.35 + 0.65 * pow(abs(sin(angle * 3.0 + in.seed * 6.0)), 3.0)
            * (0.6 + 0.4 * sin(angle * 7.0 + in.seed * 20.0));
        let core = saturate(1.0 - r * 2.2);
        mask = saturate(core * core * 2.0 + saturate(1.0 - r / max(spikes, 0.05)));
    } else if shape == RING {
        let n = noise(uv * 4.0 + in.seed * 11.0);
        mask = saturate(1.0 - abs(r - 0.82 - (n - 0.5) * 0.12) / 0.16) * step(r, 1.0);
    } else if shape == SCORCH {
        let p = uv * 2.3 + in.seed * 53.0;
        let n = noise(p) * 0.6 + noise(p * 3.1) * 0.4;
        mask = smoothstep(0.0, 0.35, 1.0 - r - (n - 0.45) * 0.7) * smoothstep(1.0, 0.8, r);
        mask *= 0.65 + 0.35 * noise(p * 6.0);
    } else {
        // CHIP: a small solid piece of debris, no two the same shape.
        let lump = noise(uv * 2.2 + in.seed * 91.0);
        mask = smoothstep(0.95, 0.75, length(uv * vec2(1.0, 1.7)) + (lump - 0.5) * 0.8);
    }

    // Soft contact with the ground for everything that stands up from it.
    let softness = in.params.w;
    if softness > 0.0 {
        mask *= smoothstep(-softness, softness, in.world.y - in.params.z);
    }

    let a = saturate(in.color.a * mask);
    return vec4(rgb * a, a * (1.0 - additive));
}
