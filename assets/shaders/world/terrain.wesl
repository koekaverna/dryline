import bevy_pbr::render::{
    forward_io::{VertexOutput, FragmentOutput},
    pbr_fragment::pbr_input_from_standard_material,
    pbr_functions::{apply_pbr_lighting, main_pass_post_lighting_processing},
    mesh_view_bindings::{view, globals, lights},
};
import super::common::{knowledge, fog_of_war};

struct Terrain {
    map_size: vec2<f32>,
    pad: vec2<f32>,
}

@group(constants::MATERIAL_BIND_GROUP) @binding(100) var<uniform> terrain: Terrain;
@group(constants::MATERIAL_BIND_GROUP) @binding(101) var detail: texture_2d<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(102) var tiling: sampler;
@group(constants::MATERIAL_BIND_GROUP) @binding(103) var ripples: texture_2d<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(104) var data: texture_2d<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(105) var clamped: sampler;

// Craters of the Small Sun: x, z, core radius, and the time each will be cold.
struct Craters {
    list: array<vec4<f32>, 16>,
    // How many, and the seconds one takes to cool.
    count: vec4<u32>,
}

@group(constants::MATERIAL_BIND_GROUP) @binding(106) var<uniform> craters: Craters;

struct Scar {
    // How much of the ground is scorched, and how much of that is fused glass.
    scorch: f32,
    melt: f32,
    // Light of its own.
    glow: vec3<f32>,
    // Tilt of the raised lip.
    lip: vec2<f32>,
    // Earth thrown out in rays, pale against the burnt ground.
    ejecta: f32,
}

// What the craters have done to the ground at `p`. Explicit gradients: the
// samples are taken only near a crater.
fn scar(p: vec2<f32>, dx: vec2<f32>, dy: vec2<f32>, time: f32) -> Scar {
    var out = Scar(0.0, 0.0, vec3(0.0), vec2(0.0), 0.0);
    for (var i = 0u; i < craters.count.x; i++) {
        let c = craters.list[i];
        let rel = p - c.xy;
        let dist = length(rel);
        let core = c.z;
        if dist > core * 4.2 {
            continue;
        }
        let heat = clamp((c.w - time) / f32(craters.count.y), 0.0, 1.0);
        let dir = rel / max(dist, 0.001);
        let ragged = textureSampleGrad(detail, tiling, p * 0.11, dx * 0.11, dy * 0.11).r - 0.5;
        // Rays of soot thrown outwards.
        let around = dir * 1.6 + c.xy * 0.37;
        let ray = textureSampleGrad(detail, tiling, around * 0.23, dx * 0.05, dy * 0.05).r;
        let r = (dist + ragged * 1.8) / core;
        let melt = 1.0 - smoothstep(0.98, 1.12, r);
        // A burnt halo, and sharp rays of soot and thrown earth far beyond it.
        let halo = (1.0 - smoothstep(1.1, 2.1, r + ragged * 0.6)) * 0.85;
        let spoke = textureSampleGrad(detail, tiling, dir * 0.86 + c.xy * 0.13 + ragged * 0.02, dx * 0.04, dy * 0.04).r;
        let long = 1.7 + 2.5 * smoothstep(0.42, 0.72, ray);
        let soot = smoothstep(0.5, 0.63, spoke) * (1.0 - smoothstep(long * 0.55, long, r));
        let scorch = max(halo, soot * smoothstep(1.0, 1.15, r));
        let thrown = smoothstep(0.52, 0.66, 1.0 - spoke) * smoothstep(1.05, 1.3, r) * (1.0 - smoothstep(long * 0.6, long * 1.15, r));
        out.ejecta = max(out.ejecta * (1.0 - melt), thrown * (0.6 + 0.8 * ragged));
        // Cooling skin: plates with the melt showing between them.
        let warp = vec2(ragged, ray - 0.5) * 0.18;
        let wide = textureSampleGrad(detail, tiling, p * 0.16 + warp, dx * 0.16, dy * 0.16).b;
        let thin = textureSampleGrad(detail, tiling, p * 0.41 - warp, dx * 0.41, dy * 0.41).b;
        let cracks = max(
            1.0 - smoothstep(0.01, 0.03 + 0.09 * heat, wide),
            (1.0 - smoothstep(0.008, 0.02 + 0.04 * heat, thin)) * 0.7,
        ) * (1.0 - smoothstep(0.9, 1.25, r));
        let flow = 0.8 + 0.2 * sin(time * 1.6 + wide * 17.0 + p.x);
        let hot = mix(vec3(0.45, 0.022, 0.003), vec3(2.6, 0.55, 0.035), smoothstep(0.15, 0.75, heat));
        var glow = hot * cracks * smoothstep(0.0, 0.3, heat) * flow;
        // The pool itself shines while fresh.
        let pool = (1.0 - smoothstep(0.2, 1.0, r)) * smoothstep(0.55, 1.0, heat);
        // Dark rafts of crust drift on it.
        glow += vec3(1.9, 0.42, 0.025) * pool * (0.2 + 0.8 * smoothstep(0.25, 0.6, ragged + 0.5)) * (1.0 - 0.6 * smoothstep(0.03, 0.14, thin));
        glow += vec3(3.0, 1.2, 0.15) * pool * (1.0 - smoothstep(0.01, 0.1, wide));
        glow += hot * 0.09 * melt * heat;
        // Cold, the seams keep a faint sheen of glass.
        glow += vec3(0.0, 0.05, 0.045) * cracks * (1.0 - smoothstep(0.0, 0.25, heat));
        // A newer crater covers an older one.
        out.glow = out.glow * (1.0 - melt) + glow;
        out.scorch = max(out.scorch, scorch);
        out.melt = max(out.melt, melt);
        let ridge = exp(-pow((r - 1.14) / 0.14, 2.0));
        out.lip += dir * (r - 1.14) * ridge * 4.5;
    }
    return out;
}

const TEAL: vec3<f32> = vec3(0.0, 0.85, 0.66);

fn rotate(p: vec2<f32>, c: f32, s: f32) -> vec2<f32> {
    return vec2(c * p.x - s * p.y, s * p.x + c * p.y);
}

// World-space ripple slope and height for one scale of wind ripples.
fn ripple(p: vec2<f32>, angle: f32, size: f32) -> vec3<f32> {
    let c = cos(angle);
    let s = sin(angle);
    let t = textureSample(ripples, tiling, rotate(p, c, s) / size);
    let slope = rotate(t.xy * 2.0 - 1.0, c, -s);
    return vec3(slope, t.z);
}

fn hash22(p: vec2<f32>) -> vec2<f32> {
    var q = fract(vec3(p.xyx) * vec3(0.1031, 0.1030, 0.0973));
    q += dot(q, q.yzx + 33.33);
    return fract((q.xx + q.yz) * q.zy);
}

@fragment
fn fragment(in: VertexOutput, @builtin(front_facing) is_front: bool) -> FragmentOutput {
    var pbr_input = pbr_input_from_standard_material(in, is_front);

    let world = in.world_position.xyz;
    let p = world.xz;
    let geometric = normalize(in.world_normal);
    let rock_field = in.color.r;
    // Steep ground is textured from the side like the cliff walls, or it smears.
    let wall = max(in.color.g, 1.0 - smoothstep(0.5, 0.75, geometric.y));
    let ao = in.color.b;
    let crest = in.color.a;

    let macro_noise = textureSample(detail, tiling, p * 0.0113).r;
    let meso = textureSample(detail, tiling, rotate(p, 0.8, 0.6) * 0.061).rg;
    let fine = textureSample(detail, tiling, p * 0.37);
    let warp = vec2(macro_noise, meso.x) - 0.5;

    // Bedrock mask: a crisp ragged edge with sand blown in tongues across it.
    let drift = textureSample(detail, tiling, vec2(p.x * 0.031 + p.y * 0.011, p.y * 0.093 - p.x * 0.017) + warp * 0.45).r;
    let edge = rock_field - 0.5 + (fine.r - 0.5) * 0.3 + (meso.y - 0.5) * 0.22 - max(drift - 0.56, 0.0) * 1.3;
    let soft = max(fwidth(edge), 0.012);
    // Sand cannot lie on the steep foot of a cliff.
    let talus = (1.0 - smoothstep(0.55, 0.8, geometric.y)) * smoothstep(0.08, 0.3, rock_field);
    let rock = max(smoothstep(-soft, soft, edge), max(in.color.g, talus));

    let k = knowledge(data, clamped, p, warp * 1.3 + (fine.r - 0.5) * 0.4, terrain.map_size);

    // ---- sand ----
    let q = p + warp * 2.2;
    let small = ripple(q, 0.32, 3.1);
    let large = ripple(q + 19.0, 0.62, 12.7);
    let patchy = smoothstep(0.25, 0.7, textureSample(ripples, tiling, p * 0.019).a);
    let flatness = smoothstep(0.55, 0.92, geometric.y);
    // Fresh from the storm the ripples are wiped away.
    let scoured = k.w * (1.0 - rock) * flatness;
    let slope = (small.xy * mix(0.03, 0.24, patchy) + large.xy * 0.17) * flatness * (1.0 - 0.75 * scoured);

    var sand = mix(vec3(0.46, 0.205, 0.058), vec3(0.62, 0.34, 0.12), smoothstep(0.3, 0.7, macro_noise));
    sand = mix(sand, vec3(0.50, 0.185, 0.07), smoothstep(0.52, 0.75, meso.x) * 0.6);
    sand = mix(sand, vec3(0.80, 0.52, 0.22), smoothstep(0.55, 0.95, crest) * 0.55);
    // Heavier dark grains settle in the troughs.
    sand *= mix(0.91, 1.05, small.z * patchy + (1.0 - patchy) * 0.6);
    sand *= 0.93 + fine.r * 0.14;

    // Coarse grains and gravel, lying in streaks.
    let gravel = textureSample(detail, tiling, q * 1.15);
    let strewn = smoothstep(0.45, 0.68, textureSample(detail, tiling, vec2(q.x * 0.09, q.y * 0.19)).r);
    let pebble = step(0.86, gravel.a) * smoothstep(0.12, 0.3, gravel.b);
    sand *= 1.0 - 0.42 * pebble * strewn;
    sand *= 0.9 + textureSample(detail, tiling, p * 2.3).r * 0.2;

    // ---- bedrock ----
    let side = mix(p, vec2(p.x + p.y, world.y * 3.0), wall);
    let crack_wide = textureSample(detail, tiling, side * 0.078 + warp * 0.09);
    let crack_thin = textureSample(detail, tiling, side * 0.47);
    let bends = textureSample(detail, tiling, p * 0.047 + 0.4).r * 3.2 + textureSample(detail, tiling, p * 0.019).g * 4.0;
    let layer = world.y * 3.3 + (bends + fine.r * 0.35) * (1.0 - wall * 0.75);
    let bed = fract(layer);
    let tone = fract(floor(layer) * 0.381 + 0.13);
    var stone = mix(vec3(0.115, 0.062, 0.058), vec3(0.23, 0.128, 0.095), tone);
    stone = mix(stone, vec3(0.33, 0.21, 0.15), step(0.72, tone) * mix(0.2, 0.55, wall));
    // Each bed casts a thin dark seam and catches light on its lip.
    stone *= 1.0 - 0.42 * (1.0 - smoothstep(0.0, 0.13, bed));
    stone *= 1.0 + 0.3 * smoothstep(0.86, 0.99, bed);
    // Pitted grit keeps the flats from looking wet or moulded. Each layer is
    // turned and scaled differently, and they trade places, so none repeats.
    let grit = textureSample(detail, tiling, rotate(side, 0.36, 0.93) * 0.57);
    stone *= 0.86 + textureSample(detail, tiling, rotate(side, 0.82, -0.57) * 0.21).g * 0.24;
    stone *= 0.84 + crack_wide.a * 0.3;
    stone *= 0.66 + grit.r * 0.68;
    stone *= 1.0 - 0.45 * (1.0 - smoothstep(0.03, 0.14, grit.b)) * smoothstep(0.55, 0.75, fine.r);
    let fractured = smoothstep(0.5, 0.66, textureSample(detail, tiling, p * 0.043 + 0.7).r);
    let gap = (1.0 - smoothstep(0.006, 0.035, crack_wide.b)) * mix(0.45, 1.0, fractured);
    let hair = (1.0 - smoothstep(0.01, 0.045, crack_thin.b)) * smoothstep(0.58, 0.72, meso.x);
    stone *= 1.0 - gap * 0.5 - hair * 0.3;
    // Sand lodged in crevices and dusted over the flats.
    let lodged = (1.0 - smoothstep(0.01, 0.1, crack_wide.b)) * fractured * 0.6 + smoothstep(0.58, 0.74, drift) * 0.45;
    stone = mix(stone, sand * 0.85, clamp(lodged, 0.0, 1.0) * (1.0 - wall));

    let e = 0.004;
    let bump = vec2(
        textureSample(detail, tiling, side * 0.078 + warp * 0.09 + vec2(e, 0.0)).b - crack_wide.b,
        textureSample(detail, tiling, side * 0.078 + warp * 0.09 + vec2(0.0, e)).b - crack_wide.b,
    );
    var stone_slope = -clamp(bump * 9.0, vec2(-0.5), vec2(0.5)) * (1.0 - smoothstep(0.05, 0.2, crack_wide.b)) * mix(0.4, 1.0, fractured);

    // The lip of each plateau catches the light.
    stone *= 1.0 + 0.45 * (1.0 - smoothstep(0.015, 0.11, edge)) * (1.0 - wall);

    var albedo = mix(sand, stone, rock);
    // A thin shaded lip makes buildable rock read at a glance.
    albedo *= 1.0 - 0.35 * smoothstep(-0.11, -0.01, edge) * (1.0 - rock);

    var n = geometric;
    let broad = rotate(side, 0.54, 0.84) * 0.23;
    let close = rotate(side, -0.29, 0.96) * 0.61 + 0.37;
    let e_broad = vec2(0.004, 0.0);
    let pit_broad = vec2(
        textureSample(detail, tiling, broad + e_broad).r - textureSample(detail, tiling, broad - e_broad).r,
        textureSample(detail, tiling, broad + e_broad.yx).r - textureSample(detail, tiling, broad - e_broad.yx).r,
    );
    let pit_close = vec2(
        textureSample(detail, tiling, close + e_broad).r - textureSample(detail, tiling, close - e_broad).r,
        textureSample(detail, tiling, close + e_broad.yx).r - textureSample(detail, tiling, close - e_broad.yx).r,
    );
    // Back from the turned texture space, near enough for a bump.
    let trade = smoothstep(0.35, 0.65, meso.x);
    let pit = rotate(pit_broad, 0.54, -0.84) * (0.5 + 1.6 * trade) + rotate(pit_close, -0.29, -0.96) * (1.5 - 1.3 * trade);
    stone_slope -= pit * 1.2 * (1.0 - wall);
    stone_slope += vec2(0.5, 0.32) * (1.0 - smoothstep(0.0, 0.13, bed)) * (1.0 - wall);
    let flat_slope = mix(slope, stone_slope * (1.0 - wall), rock);
    n = normalize(n - vec3(flat_slope.x, 0.0, flat_slope.y));
    if wall > 0.5 {
        let along = normalize(vec3(-geometric.z, 0.0, geometric.x));
        n = normalize(geometric + along * stone_slope.x + vec3(0.0, (smoothstep(0.0, 0.25, bed) - 0.75) * 0.5, 0.0));
    }

    // ---- fulgurite fused into the ground ----
    let charge = smoothstep(0.01, 0.45, k.z) * (1.0 - rock) * smoothstep(0.6, 0.9, geometric.y);
    let vein_uv = p * 0.19 + (vec2(fine.r, fine.g) - 0.5) * 0.09 + warp * 0.2;
    let branch = textureSample(detail, tiling, vein_uv).b;
    let twig = textureSample(detail, tiling, vein_uv * 2.7 + 0.31).b;
    let vein = max(
        1.0 - smoothstep(0.0, 0.035 + charge * 0.03, branch),
        (1.0 - smoothstep(0.0, 0.03, twig)) * 0.6 * smoothstep(0.3, 0.7, meso.x),
    ) * charge;
    albedo = mix(albedo, vec3(0.025, 0.075, 0.065), charge * 0.55 + vein * 0.45);

    // Scoured sand: darker, packed smooth, crusted with glass still cooling.
    albedo = mix(albedo, albedo * vec3(0.44, 0.35, 0.40), smoothstep(0.0, 0.7, scoured));
    // Few long channels where the bolts ran, with short branches off them.
    let run = p * 0.085 + warp * 0.16;
    let trunk = textureSample(detail, tiling, run).b;
    let offshoot = textureSample(detail, tiling, p * 0.23 + warp * 0.12 + 0.37).b;
    let channel = 1.0 - smoothstep(0.008, 0.032, trunk);
    let offcut = (1.0 - smoothstep(0.0, 0.03, offshoot)) * (1.0 - smoothstep(0.03, 0.2, trunk));
    // Only patches of the net are alight, so it reads as branches, not tiles.
    let struck = smoothstep(0.53, 0.66, textureSample(detail, tiling, p * 0.031 + 0.23).r)
        * smoothstep(0.36, 0.56, textureSample(detail, tiling, p * 0.11 + 0.61).r);
    let crust = max(channel, offcut * 0.7) * struck * scoured;

    var mark = Scar(0.0, 0.0, vec3(0.0), vec2(0.0), 0.0);
    let dx = dpdx(p);
    let dy = dpdy(p);
    if craters.count.x > 0u {
        mark = scar(p, dx, dy, globals.time);
        albedo = mix(albedo, albedo * vec3(0.16, 0.13, 0.13), mark.scorch * 0.92);
        albedo = mix(albedo, vec3(0.50, 0.33, 0.20), clamp(mark.ejecta, 0.0, 1.0) * 0.6 * (1.0 - mark.melt));
        albedo = mix(albedo, vec3(0.012, 0.010, 0.013), mark.melt);
        n = normalize(n + vec3(mark.lip.x, 0.0, mark.lip.y) * (1.0 - wall));
    }

    albedo *= mix(1.0, ao, 0.6);
    pbr_input.material.base_color = vec4(albedo, 1.0);
    pbr_input.material.perceptual_roughness = mix(mix(0.93, 0.8, rock), 0.32, max(vein, max(charge * 0.35, scoured * 0.45)));
    pbr_input.material.perceptual_roughness = mix(pbr_input.material.perceptual_roughness, 0.2, mark.melt);
    pbr_input.diffuse_occlusion *= ao;
    pbr_input.N = n;

    var out: FragmentOutput;
    out.color = apply_pbr_lighting(pbr_input);

    // ---- glitter: rare grains that mirror the sun ----
    let grains = p * 26.0;
    let cover = length(fwidth(grains));
    let grain = floor(grains);
    let tilt = hash22(grain) - 0.5;
    let facet = normalize(n + vec3(tilt.x, 0.0, tilt.y) * 1.5);
    let sun = lights.directional_lights[0];
    let half_way = normalize(sun.direction_to_light + normalize(view.world_position - world));
    let dot_shape = 1.0 - smoothstep(0.1, 0.45, distance(fract(grains), vec2(0.5)));
    let glint = pow(max(dot(facet, half_way), 0.0), 900.0) * step(0.55, hash22(grain + 7.0).x) * dot_shape;
    let near = 1.0 - smoothstep(0.8, 2.2, cover);
    out.color = vec4(out.color.rgb + vec3(1.0, 0.78, 0.45) * glint * near * 14.0 * (1.0 - rock) * ao * (1.0 - mark.scorch), out.color.a);

    // ---- glow of the glass ----
    let pulse = 0.75 + 0.25 * sin(globals.time * 1.7 + meso.x * 25.0 + p.x * 0.6);
    let glow = TEAL * (vein * 0.7 + smoothstep(0.0, 0.8, k.z) * 0.07 * (1.0 - rock)) * pulse;
    let ember = mix(vec3(0.0, 0.7, 0.55), vec3(2.2, 0.72, 0.12), smoothstep(0.35, 0.9, k.w));
    out.color = vec4(out.color.rgb + glow * (1.0 + k.w * 1.5) + ember * crust * smoothstep(0.03, 0.4, k.w) * 1.5, out.color.a);

    out.color = vec4(out.color.rgb + mark.glow, out.color.a);

    out.color = main_pass_post_lighting_processing(pbr_input, out.color);
    out.color = vec4(
        fog_of_war(out.color.rgb, world, view.world_position, k, detail, tiling, globals.time),
        out.color.a,
    );
    return out;
}
