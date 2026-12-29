//! The one material of every model: panelled, chipped, dusty paint over the shared textures.
//!
//! Vertex data written by `tools/blender/kit.py`:
//! uv = position on the face in units, plus 8 * a per-face random number;
//! uv_b = face size in units (x < 0 on chamfers, 0 where there are no panel edges),
//! or (decal kind, digit slot) on decals;
//! color = (occlusion, shade, sand, (material + exhaust heat) / 16).

import bevy_pbr::render::{
    forward_io::{VertexOutput, FragmentOutput},
    pbr_fragment::pbr_input_from_standard_material,
    pbr_functions::{apply_pbr_lighting, main_pass_post_lighting_processing},
    mesh_view_bindings::globals,
    mesh_functions::get_tag,
};

struct Palette {
    /// Linear colour and metalness per material, in `kit.MATERIALS` order.
    color: array<vec4<f32>, 13>,
    roughness: array<vec4<f32>, 13>,
    /// x = faction row.
    faction: vec4<u32>,
}

@group(constants::MATERIAL_BIND_GROUP) @binding(100) var<uniform> palette: Palette;
@group(constants::MATERIAL_BIND_GROUP) @binding(101) var surface_map: texture_2d<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(102) var grime_map: texture_2d<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(103) var trim_map: texture_2d<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(104) var decal_map: texture_2d<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(105) var tiling: sampler;

const ACCENT = 1u;
const METAL_DARK = 2u;
const METAL_BARE = 3u;
const RUBBER = 4u;
const GLASS = 5u;
const LAMP = 6u;
const STONE = 7u;
const DECAL = 8u;
const BEACON = 10u;
const HULL = 11u;
const FROST = 12u;

const SAND = vec3(0.36, 0.215, 0.105);
const BARE = vec3(0.42, 0.40, 0.37);
const CREAM = vec3(0.72, 0.68, 0.56);
const INK = vec3(0.012, 0.011, 0.012);

fn hash(p: vec2<f32>) -> f32 {
    let q = fract(p * vec2(0.1031, 0.1137));
    let r = q + dot(q, q.yx + 33.33);
    return fract((r.x + r.y) * r.x * 17.0);
}

struct Panel {
    /// Tangent-space tilt, occlusion and chip likelihood from seams, bolts and welds.
    tilt: vec2<f32>,
    ao: f32,
    chip: f32,
    tone: f32,
}

/// Seams, rivet rows and weld beads of a face `size` units large, at `p` on it.
fn panel(p: vec2<f32>, dx: vec2<f32>, dy: vec2<f32>, size: vec2<f32>, seed: f32, upright: bool) -> Panel {
    var out = Panel(vec2(0.0), 1.0, 0.0, 1.0);
    // Large faces split into plates.
    let count = max(ceil(size / 0.34 - 0.25), vec2(1.0));
    let cell = size / count;
    let index = min(floor(p / cell), count - 1.0);
    let q = p - index * cell;
    out.tone = 0.91 + 0.18 * hash(index + vec2(seed, seed * 1.7));

    let side = min(q, cell - q);
    let inward = select(vec2(-1.0), vec2(1.0), q < cell * 0.5);
    let across = side.x < side.y;
    let d = select(side.y, side.x, across);
    let along = select(q.x, q.y, across);
    let dir = select(vec2(0.0, inward.y), vec2(inward.x, 0.0), across);
    let run = select(vec2(1.0, 0.0), vec2(0.0, 1.0), across);
    let strip = vec2(along * 2.2 + seed, clamp(d / 0.08, 0.004, 0.996) * 0.5);
    let edge = textureSampleGrad(trim_map, tiling, strip, dx * 2.2, dy * 2.2);
    // A weld runs along the foot of upright plates.
    let welded = upright && index.y == 0.0 && hash(vec2(seed, 3.1)) > 0.35;
    let bead = (p.y - 0.022) / 0.018;
    let weld = textureSampleGrad(trim_map, tiling, vec2(p.x * 3.0, 0.75 + clamp(bead, -0.98, 0.98) * 0.248),
        dx * 3.0, dy * 3.0);
    if d < 0.08 {
        let n = edge.xy * 2.0 - 1.0;
        out.tilt = dir * n.y + run * n.x;
        out.ao = edge.z;
        out.chip = edge.w;
    }
    if welded && abs(bead) < 1.0 {
        out.tilt += (weld.xy * 2.0 - 1.0) * vec2(1.0, 1.0);
        out.ao *= weld.z;
    }
    // Rivets along the edges of roomy plates.
    if min(cell.x, cell.y) > 0.12 && hash(index * 3.0 + vec2(seed, 9.0)) > 0.3 {
        let spacing = 0.062;
        let r = vec2((fract(along / spacing) - 0.5) * spacing, d - 0.034);
        let radius = 0.0078;
        let len = length(r);
        if len < radius * 1.5 && along > 0.025 && along < select(cell.x, cell.y, across) - 0.025 {
            let dome = r / radius;
            if len < radius {
                out.tilt += (run * dome.x + dir * dome.y) * 0.85;
                out.chip = max(out.chip, 0.45);
            } else {
                out.ao *= 0.55 + 0.45 * smoothstep(radius, radius * 1.5, len);
            }
        }
    }
    return out;
}

@fragment
fn fragment(in: VertexOutput, @builtin(front_facing) is_front: bool) -> FragmentOutput {
    // WebGPU allows derivatives only in uniform control flow, so they are all taken
    // here, before any branch; everything below samples with explicit gradients.
    let uv_dx = dpdx(in.uv);
    let uv_dy = dpdy(in.uv);
    let uvb_dx = dpdx(in.uv_b);
    let uvb_dy = dpdy(in.uv_b);
    let dp1 = dpdx(in.world_position.xyz);
    let dp2 = dpdy(in.world_position.xyz);
    var pbr_input = pbr_input_from_standard_material(in, is_front);
    let tag = get_tag(in.instance_index);
    let damaged = (tag & 128u) != 0u;
    let load = f32((tag >> 8u) & 3u);
    // Lights and hot glass the game switches, on the Crucible and its missile.
    let driven = (tag & (1u << 22u)) != 0u;
    let lamp_level = f32((tag >> 10u) & 63u) / 63.0;
    let beacon_level = f32((tag >> 16u) & 63u) / 63.0;
    let heat_level = f32((tag >> 23u) & 63u) / 63.0;
    // A unit on its way into sight or out of it is see-through.
    let presence = select(1.0, lamp_level, (tag & (1u << 30u)) != 0u);

    let code = in.color.a * 16.0;
    var material = u32(floor(code));
    let heat = clamp((fract(code) - 0.05) / 0.9, 0.0, 1.0);
    let ao = in.color.r;
    var shade = in.color.g;
    let decal = material == DECAL;
    if decal {
        material = u32(round(shade * 16.0));
        shade = 0.95;
    }

    // Face coordinates; on decals `uv` addresses the atlas, so use world position instead.
    let world = in.world_position.xyz;
    let block = floor(in.uv / 8.0);
    let seed = hash(block + vec2(f32(material), 1.0));
    var local = in.uv - block * 8.0;
    var local_dx = uv_dx;
    var local_dy = uv_dy;
    // A marking on a wrapped skin says where on it it lies.
    let wrapped = decal && in.uv_b.x < -0.5;
    if wrapped {
        let around = -in.uv_b.x - 1.0;
        local = vec2(around - 8.0 * floor(around / 8.0), in.uv_b.y);
        local_dx = vec2(-uvb_dx.x, uvb_dx.y);
        local_dy = vec2(-uvb_dy.x, uvb_dy.y);
        shade = 0.9;
    } else if decal {
        local = world.xz + world.yy;
        local_dx = dp1.xz + dp1.yy;
        local_dy = dp2.xz + dp2.yy;
    }
    let size = select(in.uv_b, vec2(0.0), decal);
    let chamfer = size.x < 0.0;
    let upright = abs(in.world_normal.y) < 0.45;

    let grain = local * 2.3 + vec2(seed * 7.0, seed * 13.0);
    let surface = textureSampleGrad(surface_map, tiling, grain, local_dx * 2.3, local_dy * 2.3);
    let grime = textureSampleGrad(grime_map, tiling, grain * 0.61, local_dx * 1.4, local_dy * 1.4);
    let sandy = textureSampleGrad(grime_map, tiling, local * 3.1 + seed, local_dx * 3.1, local_dy * 3.1);
    let streaks = textureSampleGrad(grime_map, tiling, local * vec2(2.0, 0.55) + seed,
        local_dx * vec2(2.0, 0.55), local_dy * vec2(2.0, 0.55)).g;
    let blotch = textureSampleGrad(grime_map, tiling, local * 0.9 + vec2(seed, seed * 5.0),
        local_dx * 0.9, local_dy * 0.9);

    var plates = Panel(vec2(0.0), 1.0, 0.0, 1.0);
    let panelled = panel(local, local_dx, local_dy, max(size, vec2(0.001)), floor(seed * 61.0), upright);
    let painted = material <= ACCENT || material == 9u;
    let metal = material == METAL_DARK || material == METAL_BARE;
    if size.x > 0.0 && (painted || metal) {
        plates = panelled;
    }

    var color = palette.color[material].rgb;
    var metallic = palette.color[material].a;
    var roughness = palette.roughness[material].x;
    var tilt = (surface.xy * 2.0 - 1.0) * select(0.55, 1.0, painted || metal) + plates.tilt;
    var glow = vec3(0.0);

    if material == GLASS {
        // Shade carries how hot the glass is: dark thick roots, bright thin tips. Slow
        // noise breaks up flat pools, with a dark crust floating on them.
        let cloud = smoothstep(0.36, 0.68, sandy.a + (surface.b - 0.5) * 0.5);
        let core = smoothstep(0.45, 0.75, shade);
        let hot = clamp(shade * mix(0.2 + 1.1 * cloud, 1.15, core), 0.0, 1.0);
        let vein = smoothstep(0.66, 0.78, blotch.a + (sandy.b - 0.5) * 0.7);
        let pulse = 0.5 + 0.5 * sin(world.y * 14.0 + (world.x + world.z) * 5.0 - globals.time * 2.0);
        let teal = vec3(0.0, 0.8, 0.6);
        let power = 0.34 + 0.18 * load;
        glow = teal * (0.001 + hot * hot * 0.22 + vein * (0.012 + hot * 0.3) + pulse * hot * 0.05
            ) * power + vec3(0.35, 1.0, 0.85) * pow(hot, 4.0) * 2.6;
        color = mix(vec3(0.001, 0.01, 0.014), color * 0.25, hot);
        // Glass the game drives is a pad or a nozzle throat: black until it burns.
        if driven {
            let mottle = 0.55 + 0.9 * sandy.a;
            glow = (vec3(1.0, 0.16, 0.006) * heat_level * heat_level * 3.0
                + vec3(1.0, 0.62, 0.22) * pow(heat_level, 6.0) * 5.0) * mottle * shade * 2.0;
            color = vec3(0.012, 0.009, 0.007);
            roughness = 0.85;
        }
    } else if material == LAMP {
        glow = color * palette.roughness[material].y * select(1.0, lamp_level, driven);
        color *= 0.2;
    } else if material == BEACON {
        // A starved silo trades its red beacons for amber ones.
        if driven && (tag & (1u << 29u)) != 0u {
            color = vec3(1.0, 0.36, 0.0);
        }
        glow = color * palette.roughness[material].y * beacon_level;
        color *= 0.25;
    } else if material == HULL || material == FROST {
        // A painted skin in unrolled coordinates: `s` round the body, `h` up from the nozzle.
        let s = local.x;
        let h = local.y;
        let width = abs(local_dx) + abs(local_dy) + vec2(0.0005);
        let cell = vec2(0.26 * 1.0472, 0.21);
        let at = vec2(s, h) / cell;
        let away = abs(at - round(at)) * cell;
        // Butt seams between skin panels, fading before they would shimmer.
        let line = (1.0 - smoothstep(vec2(0.0012), vec2(0.0012) + width, away))
            * clamp(vec2(0.004) / width, vec2(0.0), vec2(1.0));
        let seam = max(line.x, line.y);
        // A rivet row on each side of the ring seams and along the long ones.
        let ring = vec2((fract(s / 0.022) - 0.5) * 0.022, away.y - 0.011);
        let long = vec2(away.x - 0.011, (fract(h / 0.022) - 0.5) * 0.022);
        let rivet = select(long, ring, length(ring) < length(long));
        let near = clamp(0.005 / max(width.x, width.y), 0.0, 1.0);
        let dot_ = (1.0 - smoothstep(0.0024, 0.0045, length(rivet))) * near;
        let tone = hash(floor(at) + vec2(3.0, 7.0));
        color *= shade * (0.87 + 0.2 * tone) * mix(0.84, 1.0, grime.r) * (0.95 + 0.1 * blotch.a);
        color *= (1.0 - 0.55 * seam) * (1.0 - 0.28 * dot_);
        roughness += (surface.b - 0.5) * 0.22 + (tone - 0.5) * 0.1 + (1.0 - grime.r) * 0.2;
        tilt = (surface.xy * 2.0 - 1.0) * 0.14 + rivet / 0.0045 * dot_ * 0.6
            + vec2(0.0, sin(h * 31.0 + tone * 6.0) * 0.015);
        // Scuffs show primer; soot licks up from the engine and runs below the joints.
        let scuff = smoothstep(0.72, 0.86, surface.a + (blotch.a - 0.62) * 0.6);
        color = mix(color, vec3(0.09, 0.085, 0.08), scuff * 0.55);
        let soot = smoothstep(0.95, 0.2, h + (blotch.a - 0.5) * 0.5) * (0.45 + 0.55 * streaks);
        let runs = streaks * smoothstep(0.1, 0.0, fract(-h / 0.42)) * 0.35;
        color = mix(color, vec3(0.03, 0.026, 0.022), clamp(soot * 0.65 + runs, 0.0, 0.8));
        roughness = mix(roughness, 0.8, soot);
        if material == FROST && driven && lamp_level > 0.0 {
            // Ice gathers in bands on the cold tank, ragged at the edges, and thins
            // to a speckle between them.
            let ragged = (sandy.a - 0.5) * 0.22 + (surface.b - 0.5) * 0.1;
            let bands = max(
                smoothstep(0.22, 0.04, abs(h - 1.82 + ragged)),
                max(smoothstep(0.17, 0.04, abs(h - 2.28 + ragged)), 0.5 * blotch.a));
            // Broken up into patches, with paint showing through even where it is thickest.
            let patchy = (sandy.b - 0.5) * 1.1 + (blotch.a - 0.5) * 0.9 - 0.25 * streaks;
            let cover = 0.9 * smoothstep(0.3, 0.95, bands * lamp_level * 1.1 + patchy);
            // Meltwater darkens the paint in runs below the ice.
            color *= 1.0 - (0.18 + 0.45 * streaks) * lamp_level * (1.0 - cover);
            color = mix(color, vec3(0.55, 0.74, 1.0) * (0.75 + 0.6 * surface.b), cover);
            // Crystals that catch the light.
            color += vec3(0.5) * cover * smoothstep(0.62, 0.8, surface.a);
            roughness = mix(roughness, 0.62 + 0.3 * sandy.b, cover);
            tilt = mix(tilt, (vec2(sandy.b, surface.b) - 0.5) * 0.8, cover);
        }
    } else {
        color *= shade * plates.tone;
        roughness += (surface.b - 0.5) * 0.45;
        // Dirt pooled in broad patches.
        color *= mix(0.72, 1.0, grime.r) * (0.92 + 0.16 * blotch.a);

        // Chipped and scratched paint shows dark primer, then bare steel.
        if painted || metal {
            // Mostly along edges, with a few worn patches and calm paint between.
            var wear = surface.a * 0.8 + (blotch.a - 0.62) * 1.1 + plates.chip * 0.5;
            if material == ACCENT {
                wear -= 0.12;
            }
            if chamfer {
                wear += 0.28 + (sandy.b - 0.5) * 1.3;
                color *= 1.22;
            }
            if damaged {
                wear += 0.3;
            }
            let primer = smoothstep(0.5, 0.58, wear);
            let bare = smoothstep(0.66, 0.74, wear);
            if painted {
                color = mix(color, color * 0.3 + vec3(0.02, 0.012, 0.008), primer);
                color = mix(color, BARE, bare);
                metallic = mix(metallic, 0.85, bare);
                roughness = mix(roughness, 0.34, bare);
            } else {
                color = mix(color, BARE * 0.8, bare * 0.55);
                roughness = mix(roughness, 0.25, bare);
            }
        }
    }

    if decal {
        var kind = u32(round(max(in.uv_b.x, 0.0)));
        if wrapped {
            kind = u32(floor((-in.uv_b.x - 1.0) / 8.0));
        }
        var uv = in.uv;
        if kind == 1u {
            var number = tag & 127u;
            if in.uv_b.y < 0.5 {
                number /= 10u;
            }
            number %= 10u;
            uv += vec2(f32(number % 8u), f32(number / 8u)) / 8.0;
        } else if kind == 2u {
            uv.x += f32(palette.faction.x) / 8.0;
        }
        let ink = textureSampleGrad(decal_map, tiling, uv, uv_dx, uv_dy);
        // Contrasting ink on the paint below; cream inside emblems and stripes.
        let under = dot(palette.color[material].rgb, vec3(0.2126, 0.7152, 0.0722));
        var light = select(CREAM, INK, under > 0.22);
        light = mix(light, CREAM, ink.g);
        let fade = 1.0 - smoothstep(0.5, 0.7, surface.a + (blotch.a - 0.5) * 0.9);
        if kind == 3u {
            // Hazard paint: yellow and black for every army, over the whole cell.
            let yellow = vec3(0.75, 0.47, 0.015) * (0.8 + 0.4 * blotch.a);
            color = mix(color, mix(yellow, INK, ink.b), max(ink.g, ink.b) * fade);
        } else {
            color = mix(color, palette.color[ACCENT].rgb * 1.1, ink.g * fade);
            color = mix(color, INK, ink.b * fade);
            color = mix(color, light, ink.r * fade);
        }
    }

    var occlusion = ao * plates.ao;
    if material != GLASS && material != LAMP {
        // Oil and rain streaks down upright faces.
        if upright && material != RUBBER && material != STONE && material < HULL {
            let oil = streaks * smoothstep(0.35, 0.75, blotch.a + seed * 0.25);
            color = mix(color, color * 0.35 + vec3(0.012, 0.008, 0.004), oil);
            roughness = mix(roughness, 0.25, oil * 0.8);
        }
        // Straw, blue, then soot toward the hot end of an exhaust.
        if heat > 0.0 {
            let h = clamp(heat * 1.5 + (blotch.a - 0.5) * 0.8, 0.0, 1.0);
            color = mix(color, vec3(0.24, 0.12, 0.035), smoothstep(0.05, 0.3, h) * 0.8);
            color = mix(color, vec3(0.035, 0.045, 0.16), smoothstep(0.3, 0.55, h) * 0.85);
            color = mix(color, vec3(0.008), smoothstep(0.6, 0.85, h));
        }
        if damaged {
            // Soot in big patches, with a few small cracks still glowing inside them.
            let burn = smoothstep(0.42, 0.56, blotch.a + (surface.b - 0.5) * 0.5);
            color *= mix(0.55, 0.05, burn);
            metallic *= 1.0 - burn;
            roughness = mix(roughness, 0.92, burn);
            let crack = 1.0 - smoothstep(0.012, 0.05, abs(sandy.a - 0.5 + (surface.b - 0.5) * 0.25));
            let ember = crack * burn * smoothstep(0.6, 0.75, blotch.a + (seed - 0.5) * 0.3);
            let flicker = 0.55 + 0.45 * sin(globals.time * 7.0 + seed * 40.0 + local.x * 30.0);
            glow += vec3(2.2, 0.42, 0.04) * ember * flicker;
        }
        // Sand packed low down and into crevices, thicker on ledges.
        let ledge = clamp(in.world_normal.y, 0.0, 1.0);
        // Running gear sheds most of it, so links and lugs stay dark and their motion reads.
        let shed = select(0.0, 0.22, material == RUBBER);
        let load_of_sand = in.color.b * (0.75 + 0.45 * ledge) + (1.0 - ao) * 0.25 - shed;
        let drift = (sandy.b - 0.5) * 0.3 + (blotch.a - 0.5) * 0.8;
        let sand = smoothstep(0.6, 0.9, load_of_sand + drift) * select(0.9, 0.5, damaged);
        color = mix(color, SAND * (0.8 + 0.4 * sandy.b), sand);
        metallic *= 1.0 - sand;
        roughness = mix(roughness, 1.0, sand);
        tilt = mix(tilt, (vec2(sandy.b, surface.b) - 0.5) * 1.2, sand);
    }

    // Cotangent frame from screen derivatives, so meshes need no tangents.
    let duv1 = local_dx;
    let duv2 = local_dy;
    let normal = normalize(pbr_input.world_normal);
    let dp2perp = cross(dp2, normal);
    let dp1perp = cross(normal, dp1);
    let t = dp2perp * duv1.x + dp1perp * duv2.x;
    let b = dp2perp * duv1.y + dp1perp * duv2.y;
    let longest = max(dot(t, t), dot(b, b));
    if longest > 0.0 && !decal {
        let scale = inverseSqrt(longest);
        pbr_input.N = normalize(t * scale * tilt.x + b * scale * tilt.y + normal);
    }

    pbr_input.material.base_color = vec4(color, 1.0);
    pbr_input.material.metallic = clamp(metallic, 0.0, 1.0);
    pbr_input.material.perceptual_roughness = clamp(roughness, 0.06, 1.0);
    pbr_input.diffuse_occlusion *= vec3(occlusion);
    pbr_input.specular_occlusion *= occlusion;

    var out: FragmentOutput;
    out.color = apply_pbr_lighting(pbr_input);
    out.color = vec4(out.color.rgb + glow, 1.0);
    out.color = main_pass_post_lighting_processing(pbr_input, out.color);
    out.color.a = presence;
    return out;
}
