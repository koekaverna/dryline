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
@group(constants::MATERIAL_BIND_GROUP) @binding(104) var data: texture_2d<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(105) var clamped: sampler;

const TEAL: vec3<f32> = vec3(0.0, 0.82, 0.66);

// Cracks frozen at some depth behind the surface: they shift against it as the
// view turns, which is what makes the body read as solid glass.
fn inner(world: vec3<f32>, v: vec3<f32>, depth: f32, scale: f32) -> f32 {
    let p = world - v * depth;
    let uv = vec2(p.x + p.z * 0.63, p.y * 1.3 - p.z * 0.8 + p.x * 0.27) * scale;
    return 1.0 - smoothstep(0.0, 0.038, textureSample(detail, tiling, uv).b);
}

@fragment
fn fragment(in: VertexOutput, @builtin(front_facing) is_front: bool) -> FragmentOutput {
    var pbr_input = pbr_input_from_standard_material(in, is_front);
    let world = in.world_position.xyz;
    let tip = in.color.a;
    let thick = in.color.r;
    let v = normalize(view.world_position - world);
    let n = normalize(in.world_normal);
    let facing = abs(dot(n, v));
    let rim = pow(1.0 - facing, 3.0);

    pbr_input.material.base_color = vec4(0.0006, 0.007, 0.011, 1.0);

    var out: FragmentOutput;
    out.color = apply_pbr_lighting(pbr_input);

    let sun = lights.directional_lights[0].direction_to_light;
    // What shows through: sand below, sky above, and the sun caught inside.
    let bent = refract(-v, n, 0.67);
    let through = mix(vec3(0.075, 0.028, 0.008), vec3(0.004, 0.04, 0.07), smoothstep(-0.4, 0.3, bent.y));
    let caught = pow(max(dot(bent, sun), 0.0), 6.0) * vec3(1.3, 0.75, 0.3);
    let glint = pow(max(dot(reflect(-v, n), sun), 0.0), 60.0) * vec3(1.0, 0.75, 0.45) * 1.2;
    // Only a little of the mirrored sky and sand, or the body turns milky.
    var color = out.color.rgb * 0.28 + (through * 0.5 + caught * 0.6) * facing * thick + glint * 0.5 + vec3(0.006, 0.05, 0.06) * rim;

    let k = knowledge(data, clamped, world.xz, vec2(0.0), terrain.map_size);
    // Light trapped in the body: a core along each branch and veins around it.
    let veins = inner(world, v, 0.035, 0.7) + inner(world, v, 0.11, 1.5) * 0.45;
    // The thin ends are nearly all light, the thick stem nearly all depth.
    let core = pow(facing, 3.0) * (1.0 - thick) * (1.0 - thick);
    let pulse = pow(0.5 + 0.5 * sin(world.y * 7.0 - globals.time * 2.6 + world.x * 1.3 + world.z * 2.1), 4.0);
    var light = TEAL * (core * 0.45 + veins * (1.7 + pulse * 2.0) + pulse * 0.06 + rim * 0.12)
        + vec3(0.2, 1.0, 0.78) * pow(smoothstep(0.55, 1.0, tip), 2.0) * 1.3;
    // Brighter in shade, and fiercely so while the storm feeds it; fresh from
    // the storm it is still amber-hot and cools back to teal.
    let shade = 1.0 - max(dot(n, sun), 0.0);
    let charged = k.w;
    let hot = vec3(2.4, 1.05, 0.3) * (core * 0.5 + veins) * smoothstep(0.45, 0.95, charged) * 0.55;
    light = light * (0.8 + 0.5 * shade + 1.5 * charged) + hot;
    color += light;

    out.color = vec4(color, 1.0);
    out.color = main_pass_post_lighting_processing(pbr_input, out.color);
    out.color = vec4(
        fog_of_war(out.color.rgb, world, view.world_position, k, detail, tiling, globals.time),
        1.0,
    );
    return out;
}
