// Cave rock: stratified slate walls with mineral flecks; umber floors with
// gravel, damp patches and faintly glowing moss. Known rock that obscures the
// character's view is drawn as a capped cross section.
#ifdef PREPASS_PIPELINE
#import bevy_pbr::prepass_io::VertexOutput
#ifndef CAVE_SHADOW_PASS
#import bevy_pbr::prepass_io::FragmentOutput
#ifdef MOTION_VECTOR_PREPASS
#import bevy_pbr::pbr_prepass_functions::calculate_motion_vector
#endif
#endif
#else
#import bevy_pbr::{
    pbr_fragment::pbr_input_from_standard_material,
    pbr_functions::{alpha_discard, apply_pbr_lighting, main_pass_post_lighting_processing},
    forward_io::{VertexOutput, FragmentOutput},
    mesh_view_bindings as view_bindings,
    clustered_forward as clustering,
    shadows,
    pbr_types::PbrInput,
}
#endif

struct CaveParams {
    player: vec4<f32>,
    camera: vec4<f32>,
    wall_a: vec4<f32>,
    wall_b: vec4<f32>,
    floor_a: vec4<f32>,
    floor_b: vec4<f32>,
    moss: vec4<f32>,
    accent: vec4<f32>,
    light: vec4<f32>,
    cut_origin: vec4<i32>,
    cut_columns: array<vec4<u32>, 32>,
    wall_a2: vec4<f32>,
    wall_b2: vec4<f32>,
    floor_a2: vec4<f32>,
    floor_b2: vec4<f32>,
    moss2: vec4<f32>,
    accent2: vec4<f32>,
    mix_meta: vec4<f32>,
}

@group(2) @binding(100) var<uniform> cave: CaveParams;
// The render profile's two rock switches travel in `cave.light`: `y` above a
// half reads surface noise from the baked textures below instead of hashing it
// for every pixel, and `z` above a half lights the rock as a matte surface.
//
// Lattice values of `hash`, one texel per cell, repeating every 32 cells.
@group(2) @binding(101) var cave_lattice: texture_3d<f32>;
@group(2) @binding(102) var cave_noise_sampler: sampler;
// r: four octaves of noise repeating every 16 units; gba: its slope / 3.
@group(2) @binding(103) var cave_sums: texture_3d<f32>;

fn baked_noise() -> bool {
    return cave.light.y > 0.5;
}

fn hash(p: vec3<f32>) -> f32 {
    var q = fract(p * 0.3183099 + vec3<f32>(0.71, 0.113, 0.419));
    q = q * 17.0;
    return fract(q.x * q.y * q.z * (q.x + q.y + q.z));
}

fn vnoise_hashed(p: vec3<f32>) -> f32 {
    let i = floor(p);
    let f = fract(p);
    let u = f * f * (3.0 - 2.0 * f);
    return mix(
        mix(mix(hash(i + vec3(0.0, 0.0, 0.0)), hash(i + vec3(1.0, 0.0, 0.0)), u.x),
            mix(hash(i + vec3(0.0, 1.0, 0.0)), hash(i + vec3(1.0, 1.0, 0.0)), u.x), u.y),
        mix(mix(hash(i + vec3(0.0, 0.0, 1.0)), hash(i + vec3(1.0, 0.0, 1.0)), u.x),
            mix(hash(i + vec3(0.0, 1.0, 1.0)), hash(i + vec3(1.0, 1.0, 1.0)), u.x), u.y),
        u.z);
}

fn vnoise(p: vec3<f32>) -> f32 {
    if (baked_noise()) {
        let i = floor(p);
        let f = fract(p);
        let u = f * f * (3.0 - 2.0 * f);
        // One filtered read between lattice texels equals the eight-corner mix.
        return textureSampleLevel(cave_lattice, cave_noise_sampler, (i + u + vec3(0.5)) / 32.0, 0.0).r;
    }
    return vnoise_hashed(p);
}

fn fbm(p: vec3<f32>) -> f32 {
    if (baked_noise()) {
        return textureSampleLevel(cave_sums, cave_noise_sampler, p / 16.0, 0.0).r;
    }
    // Runtime-opaque trip count (always 4 since camera.w >= 0) keeps DXC from
    // unrolling 4 octaves x 8 hashes at every fbm call site in the 18-biome shader.
    let octaves = select(4, 1, cave.camera.w < -1.0);
    var sum = 0.0;
    var amp = 0.5;
    var q = p;
    for (var i: i32 = 0; i < octaves; i = i + 1) {
        sum += amp * vnoise_hashed(q);
        q = q * 2.07 + vec3(13.7, 7.1, 3.3);
        amp *= 0.5;
    }
    return sum;
}

// Row-major visibility mask. The CPU traces the actual camera to disclosed
// floor, actor and feature targets. Every triangle of a cell uses that cell's
// single mask bit, so colour, depth and shadows share a closed, stable cut.
fn cut_column(cell: vec2<i32>) -> bool {
    let tile = cell - cave.cut_origin.xy;
    if (any(tile < vec2<i32>(0)) || any(tile >= vec2<i32>(64))) {
        return false;
    }
    let word = u32(tile.y) * 2u + u32(tile.x) / 32u;
    return (cave.cut_columns[word / 4u][word % 4u] & (1u << (u32(tile.x) % 32u))) != 0u;
}

fn discard_cutaway(in: VertexOutput) {
    let wp = in.world_position.xyz;
    if (cave.cut_origin.w < 0) {
        // Offline art scenes carry a camera and its focus without a disclosure
        // map. Their unbroken foreground cut also runs in the light pass.
        if (wp.y <= cave.player.w + 0.45) { return; }
        let v = wp - cave.player.xyz;
        let to_cam = normalize(cave.camera.xyz - cave.player.xyz);
        let ahead = dot(v.xz, normalize(to_cam.xz));
        let t = dot(v, to_cam);
        let radius = cave.camera.w + max(t, 0.0) * 0.12;
        if (ahead > 1.0 || (ahead > 0.35 && t > -0.3 && length(v - to_cam * t) < radius)) { discard; }
        return;
    }
#ifdef VERTEX_UVS_A
    // x fraction: 0 exterior, .25 solid cap, .5 normally buried side. The
    // z fraction on a buried side encodes +X, -X, +Z, -Z in that order.
    let tile_f = floor(in.uv + vec2(0.015625));
    let owner = vec2<i32>(tile_f);
    let tag = in.uv - tile_f;
    let clipped = cut_column(owner);
    let height = f32(cave.cut_origin.z) - 0.15;
    if (tag.x > 0.375) {
        var sides = array<vec2<i32>, 4>(vec2<i32>(1,0), vec2<i32>(-1,0), vec2<i32>(0,1), vec2<i32>(0,-1));
        let neighbour = owner + sides[clamp(i32(round(tag.y * 8.0)), 0, 3)];
        if (clipped || wp.y <= height || !cut_column(neighbour)) { discard; }
    } else if (tag.x > 0.125) {
        if (!clipped) { discard; }
    } else if (clipped && wp.y > height) {
        discard;
    }
#endif
}

#ifdef PREPASS_PIPELINE
#ifdef CAVE_SHADOW_PASS
#ifdef UNCLIPPED_DEPTH_ORTHO_EMULATION

@fragment
fn fragment(in: VertexOutput) -> @builtin(frag_depth) f32 {
    discard_cutaway(in);
    return in.unclipped_depth;
}
#else
@fragment
fn fragment(in: VertexOutput) {
    discard_cutaway(in);
}
#endif
#else
@fragment
fn fragment(
    in: VertexOutput,
    @builtin(front_facing) is_front: bool,
) -> FragmentOutput {
    var out: FragmentOutput;
    discard_cutaway(in);
#ifdef NORMAL_PREPASS
    out.normal = vec4(normalize(in.world_normal) * 0.5 + vec3(0.5), 1.0);
#endif
#ifdef MOTION_VECTOR_PREPASS
    out.motion_vector = calculate_motion_vector(in.world_position, in.previous_world_position);
#endif
#ifdef UNCLIPPED_DEPTH_ORTHO_EMULATION
    out.frag_depth = in.unclipped_depth;
#endif
    return out;
}
#endif
#else
// Ambient, clustered point lights and directional lights on a matte surface,
// for GPUs that cannot afford the full model: no highlights, and shadows only
// from directional lights that cast them.
fn diffuse_lighting(in: PbrInput) -> vec4<f32> {
    let N = in.N;
    let P = in.world_position.xyz;
    var light = view_bindings::lights.ambient_color.rgb;
    let view_z = dot(vec4<f32>(
        view_bindings::view.view_from_world[0].z,
        view_bindings::view.view_from_world[1].z,
        view_bindings::view.view_from_world[2].z,
        view_bindings::view.view_from_world[3].z
    ), in.world_position);
    let cluster = clustering::fragment_cluster_index(in.frag_coord.xy, view_z, in.is_orthographic);
    var ranges = clustering::unpack_clusterable_object_index_ranges(cluster);
    for (var i: u32 = ranges.first_point_light_index_offset;
            i < ranges.first_spot_light_index_offset;
            i = i + 1u) {
        let id = clustering::get_clusterable_object_id(i);
        let to_light = view_bindings::clusterable_objects.data[id].position_radius.xyz - P;
        let colour = view_bindings::clusterable_objects.data[id].color_inverse_square_range;
        let distance_square = max(dot(to_light, to_light), 0.0001);
        let factor = distance_square * colour.w;
        let smooth_factor = saturate(1.0 - factor * factor);
        let facing = saturate(dot(N, to_light * inverseSqrt(distance_square)));
        light += colour.rgb * (smooth_factor * smooth_factor / distance_square * facing * 0.318309886);
    }
    let suns = view_bindings::lights.n_directional_lights;
    for (var i: u32 = 0u; i < suns; i = i + 1u) {
        var facing = saturate(dot(N, view_bindings::lights.directional_lights[i].direction_to_light.xyz));
        // Bit 1 marks a directional light whose shadows are enabled.
        if ((view_bindings::lights.directional_lights[i].flags & 1u) != 0u) {
            facing *= shadows::fetch_directional_shadow(i, in.world_position, in.world_normal, view_z);
        }
        light += view_bindings::lights.directional_lights[i].color.rgb * (facing * 0.318309886);
    }
    let lit = in.material.base_color.rgb * light + in.material.emissive.rgb;
    return vec4(lit * view_bindings::view.exposure, 1.0);
}

struct SurfacePalette {
    wall_a: vec4<f32>,
    wall_b: vec4<f32>,
    floor_a: vec4<f32>,
    floor_b: vec4<f32>,
    moss: vec4<f32>,
    accent: vec4<f32>,
}

struct SurfaceSample {
    color: vec3<f32>,
    fleck: f32,
    moss: f32,
    wet: f32,
    detail_grad: vec3<f32>,
    roughness_override: f32,
    reflectance_override: f32,
}

fn eval_surface(
    mode: i32,
    pal: SurfacePalette,
    wp: vec3<f32>,
    n: vec3<f32>,
    floor_w: f32,
    macro_var: f32,
) -> SurfaceSample {
    var wall = vec3(0.0);
    var ground = vec3(0.0);
    var fleck = 0.0;
    var moss = 0.0;
    var wet = 0.0;
    var detail_grad = vec3(0.0);
    var roughness_override = -1.0;
    var reflectance_override = -1.0;

    switch (mode) {
    case 15: {
        // City sewer: damp moss-stained coursed sewer brick walls with algae
        // tide-lines and weeping seepage, plus wet mossy flagstones and dark
        // reflective drainage channels underfoot.
        let u_axis = select(vec3(1.0, 0.0, 0.0), vec3(0.0, 0.0, 1.0), abs(n.x) > 0.5);
        let broad = fbm(wp * 0.70 + vec3(3.1, 1.9, 6.4));
        let grime = vnoise(wp * 15.0);
        if (floor_w < 1.0) {
            let u = select(wp.x, wp.z, abs(n.x) > 0.5);
            let course_h = 0.22;
            let block_w = 0.44;
            let row = floor(wp.y / course_h);
            let stagger = (row - floor(row * 0.5) * 2.0) * (block_w * 0.5);
            let col = floor((u + stagger) / block_w);
            let fu = fract((u + stagger) / block_w);
            let fv = fract(wp.y / course_h);
            let wobble = (vnoise(wp * 16.0) - 0.5) * 0.024;
            let mortar = smoothstep(0.0, 0.055, fu + wobble) * smoothstep(0.0, 0.055, 1.0 - fu - wobble)
                * smoothstep(0.0, 0.085, fv + wobble) * smoothstep(0.0, 0.085, 1.0 - fv - wobble);
            let brick_id = hash(vec3(col, row, 15.0));
            var brick = mix(pal.wall_a.rgb, pal.wall_b.rgb, 0.20 + 0.65 * brick_id) * (0.86 + 0.24 * grime);
            // Horizontal algae tide-line & vertical weeping seepage streaks from mortar.
            let tide = smoothstep(cave.player.w + 0.72, cave.player.w + 0.04, wp.y);
            let streak = smoothstep(0.52, 0.80, fbm(vec3(u * 3.8, wp.y * 0.45, 7.2)));
            let algae = clamp(tide * (0.55 + 0.45 * broad) + streak * 0.35 * tide, 0.0, 0.90);
            brick = mix(brick, pal.moss.rgb * (0.65 + 0.45 * grime), algae * 0.72);
            let mortar_col = mix(pal.wall_a.rgb * 0.22, pal.moss.rgb * 0.42, algae);
            wall = mix(mortar_col, brick, mortar);
            wall *= 1.0 - 0.22 * tide;
            let bu = select(0.0, select(-1.0, 1.0, fu < 0.5), min(fu, 1.0 - fu) < 0.09);
            let bv = select(0.0, select(-1.0, 1.0, fv < 0.5), min(fv, 1.0 - fv) < 0.13);
            detail_grad += (u_axis * bu + vec3(0.0, 1.0, 0.0) * bv) * 1.50 * (1.0 - floor_w);
            roughness_override = mix(0.86, mix(0.68, 0.34, tide), mortar);
            reflectance_override = mix(0.32, 0.58, tide);
        }
        if (floor_w > 0.0) {
            let tile = 0.52;
            let tz = floor(wp.z / tile);
            let stagger = (tz - floor(tz * 0.5) * 2.0) * (tile * 0.5);
            let fx = fract((wp.x + stagger) / tile);
            let fz = fract(wp.z / tile);
            let joint = smoothstep(0.0, 0.055, fx) * smoothstep(0.0, 0.055, 1.0 - fx)
                * smoothstep(0.0, 0.055, fz) * smoothstep(0.0, 0.055, 1.0 - fz);
            let slab_id = hash(vec3(floor((wp.x + stagger) / tile), 15.0, tz));
            var slab = mix(pal.floor_a.rgb, pal.floor_b.rgb, 0.22 + 0.62 * slab_id) * (0.86 + 0.24 * grime);
            // Wet algae, standing sewer runoff puddles, and a dark central drainage gutter + floor grate.
            let puddle = smoothstep(0.40, 0.66, fbm(wp * 0.85 + vec3(9.1, 0.0, 3.4)));
            let gutter_d = abs(fract((wp.z + 2.0) / 4.0) * 4.0 - 2.0);
            let in_gutter = smoothstep(0.30, 0.22, gutter_d);
            let kerb_edge = smoothstep(0.38, 0.30, gutter_d) * (1.0 - in_gutter);
            let grate_cell = smoothstep(0.32, 0.26, abs(fract(wp.x / 3.0) * 3.0 - 1.5)) * in_gutter;
            let grate_bar = smoothstep(0.32, 0.46, abs(fract(wp.x * 9.0) - 0.5)) * grate_cell;
            let moss_joint = (1.0 - joint) * smoothstep(0.30, 0.70, broad);
            slab = mix(slab, pal.moss.rgb * 0.74, smoothstep(0.46, 0.78, broad) * 0.46);
            let mortar_col = mix(pal.floor_a.rgb * 0.22, pal.moss.rgb * 0.58, moss_joint);
            ground = mix(mortar_col, slab, joint);
            ground *= 1.0 + 0.10 * kerb_edge;
            // Murky dark-green water channel inside the gutter, crossed by dark iron grate bars.
            let water_col = vec3(0.035, 0.068, 0.048) * (0.85 + 0.30 * grime);
            ground = mix(ground, water_col, in_gutter * 0.88);
            ground = mix(ground, vec3(0.16, 0.17, 0.16), grate_bar * 0.88);
            ground *= 1.0 - 0.30 * puddle * (1.0 - in_gutter);
            wet = clamp(max(0.28 + 0.60 * puddle, in_gutter * 0.94 * (1.0 - grate_bar)), 0.0, 0.96);
            let bx = select(0.0, select(-1.0, 1.0, fx < 0.5), min(fx, 1.0 - fx) < 0.09);
            let bz = select(0.0, select(-1.0, 1.0, fz < 0.5), min(fz, 1.0 - fz) < 0.09);
            detail_grad += vec3(bx, 0.0, bz + kerb_edge * 1.4) * 1.25 * floor_w;
            let floor_rough = mix(mix(0.84, 0.22, puddle), 0.14, in_gutter * (1.0 - grate_bar));
            roughness_override = select(floor_rough, mix(roughness_override, floor_rough, floor_w), roughness_override >= 0.0);
            reflectance_override = mix(0.38, 0.78, max(puddle, in_gutter));
        }
    }
    case 16: {
        // Bioluminescent fungal grotto: damp slate-limestone laced with glowing
        // teal & violet mycelium networks and luminous spore-ring patches.
        let coarse = fbm(wp * 0.78 + vec3(4.2, 1.7, 8.1));
        let grit = vnoise(wp * 16.0);
        let myc_d = abs(fbm(wp * 2.2 + vec3(6.3, 2.7, 11.4)) - 0.5);
        let myc_net = smoothstep(0.036, 0.006, myc_d) * smoothstep(0.34, 0.72, coarse);
        let spore_dot = smoothstep(0.82, 0.94, vnoise(wp * 11.0 + vec3(3.0, 7.0, 2.0))) * smoothstep(0.42, 0.74, coarse);
        if (floor_w < 1.0) {
            let strata = fbm(vec3(wp.x * 0.85, wp.y * 1.9, wp.z * 0.85) + vec3(2.1, 5.3, 9.0));
            wall = mix(pal.wall_a.rgb, pal.wall_b.rgb, smoothstep(0.18, 0.82, strata));
            wall *= 0.85 + 0.26 * grit;
            let glow_col = mix(pal.moss.rgb, pal.accent.rgb, smoothstep(0.45, 0.75, fbm(wp * 0.6 + vec3(13.0))));
            wall = mix(wall, glow_col * 0.78, clamp(myc_net * 0.72 + spore_dot * 0.58, 0.0, 0.88));
            fleck = clamp(myc_net * 0.70 + spore_dot * 0.85, 0.0, 1.0);
            detail_grad += vec3((grit - 0.5) * 1.1, (strata - 0.5) * 1.5, (grit - 0.5) * 1.1) * (1.0 - floor_w);
            roughness_override = mix(0.84, 0.52, myc_net);
        }
        if (floor_w > 0.0) {
            let humus = fbm(wp * 0.80 + vec3(7.1, 0.0, 4.9));
            ground = mix(pal.floor_a.rgb, pal.floor_b.rgb, smoothstep(0.20, 0.80, humus)) * (0.86 + 0.24 * grit);
            let ring = smoothstep(0.48, 0.72, fbm(wp * 1.05 + vec3(2.5, 0.0, 9.7)));
            moss = clamp(ring * 0.65 + myc_net * 0.80 + spore_dot * 0.75, 0.0, 1.0);
            let glow_hue = mix(pal.moss.rgb * 0.65, pal.accent.rgb * 0.75, spore_dot);
            ground = mix(ground, glow_hue, moss * 0.55);
            wet = smoothstep(0.55, 0.78, humus) * 0.42;
            detail_grad += vec3((grit - 0.5) * 0.9, 0.0, (humus - 0.5) * 0.9) * floor_w;
            let floor_rough = mix(0.84, 0.46, wet);
            roughness_override = select(floor_rough, mix(roughness_override, floor_rough, floor_w), roughness_override >= 0.0);
        }
    }
    case 17: {
        // Carved obsidian sanctum: razor-crisp glossy volcanic-glass monoliths,
        // conchoidal glass fracture arcs, and hairline ember-violet mineral fissures.
        let u_axis = select(vec3(1.0, 0.0, 0.0), vec3(0.0, 0.0, 1.0), abs(n.x) > 0.5);
        let glass_var = fbm(wp * 1.15 + vec3(2.7, 4.1, 7.3));
        let conch = sin(fbm(wp * 3.2) * 14.0) * 0.5 + 0.5;
        let fissure_d = abs(fbm(wp * 2.4 + vec3(9.0, 3.0, 5.0)) - 0.5);
        let fissure = smoothstep(0.022, 0.003, fissure_d) * smoothstep(0.54, 0.80, glass_var);
        if (floor_w < 1.0) {
            let u = select(wp.x, wp.z, abs(n.x) > 0.5);
            let course_h = 0.75;
            let block_w = 1.40;
            let row = floor((wp.y + 0.5) / course_h);
            let along = u / block_w + hash(vec3(row, 17.0, 0.0)) * 0.5;
            let fu = fract(along);
            let fv = fract((wp.y + 0.5) / course_h);
            let joint = smoothstep(0.0, 0.022, fu) * smoothstep(0.0, 0.022, 1.0 - fu)
                * smoothstep(0.0, 0.032, fv) * smoothstep(0.0, 0.032, 1.0 - fv);
            let slab_id = hash(vec3(floor(along), row, 17.0));
            var glass = mix(pal.wall_a.rgb, pal.wall_b.rgb, 0.25 + 0.65 * slab_id) * (0.90 + 0.20 * conch);
            let vein_col = mix(pal.moss.rgb, pal.accent.rgb, smoothstep(0.45, 0.78, conch));
            glass = mix(glass, vein_col, fissure * 0.82);
            wall = mix(pal.wall_a.rgb * 0.22, glass, joint);
            fleck = fissure * 0.90;
            let bu = select(0.0, select(-1.0, 1.0, fu < 0.5), min(fu, 1.0 - fu) < 0.045);
            let bv = select(0.0, select(-1.0, 1.0, fv < 0.5), min(fv, 1.0 - fv) < 0.065);
            detail_grad += (u_axis * bu + vec3(0.0, 1.0, 0.0) * bv) * 1.40 * (1.0 - floor_w);
            roughness_override = mix(0.60, 0.22 + 0.12 * (1.0 - conch), joint);
            reflectance_override = mix(0.35, 0.78, joint);
        }
        if (floor_w > 0.0) {
            let tile = 0.85;
            let fx = fract(wp.x / tile);
            let fz = fract(wp.z / tile);
            let joint = smoothstep(0.0, 0.026, fx) * smoothstep(0.0, 0.026, 1.0 - fx)
                * smoothstep(0.0, 0.026, fz) * smoothstep(0.0, 0.026, 1.0 - fz);
            let slab_id = hash(vec3(floor(wp.x / tile), 17.0, floor(wp.z / tile)));
            var slab = mix(pal.floor_a.rgb, pal.floor_b.rgb, 0.22 + 0.64 * slab_id) * (0.90 + 0.18 * conch);
            slab = mix(slab, pal.moss.rgb, fissure * 0.72);
            ground = mix(pal.floor_a.rgb * 0.24, slab, joint);
            moss = fissure * 0.65;
            wet = 0.35 * joint;
            let bx = select(0.0, select(-1.0, 1.0, fx < 0.5), min(fx, 1.0 - fx) < 0.05);
            let bz = select(0.0, select(-1.0, 1.0, fz < 0.5), min(fz, 1.0 - fz) < 0.05);
            detail_grad += vec3(bx, 0.0, bz) * 1.10 * floor_w;
            let floor_rough = mix(0.58, 0.24, joint);
            roughness_override = select(floor_rough, mix(roughness_override, floor_rough, floor_w), roughness_override >= 0.0);
            reflectance_override = mix(0.38, 0.76, joint);
        }
    }
    case 12: {
        // Excavated mine rock & timber workings: dark pickaxe-scarred bedrock,
        // glinting copper/pyrite ore veins, compacted mine dirt & gravel, and
        // weathered wooden rail sleepers with twin iron mine-cart rails.
        let coarse = fbm(wp * 0.75 + vec3(2.9, 1.3, 6.7));
        let grit = vnoise(wp * 18.0);
        if (floor_w < 1.0) {
            let face_u = select(wp.x, wp.z, abs(n.x) > abs(n.z));
            let strata = fbm(vec3(wp.x * 0.9, wp.y * 1.8, wp.z * 0.9) + vec3(4.2, 0.8, 7.1));
            let pick_phase = face_u * 13.0 + wp.y * 9.5 + strata * 3.8;
            let pick_scar = smoothstep(0.76, 0.96, sin(pick_phase) * 0.5 + 0.5)
                * smoothstep(0.30, 0.70, fbm(wp * 1.8 + vec3(11.0, 3.0, 2.0)));
            let fissure_d = abs(fbm(wp * 2.5 + vec3(6.0, 2.0, 9.0)) - 0.5);
            let fissure = smoothstep(0.042, 0.006, fissure_d);
            // Metallic gold/copper/pyrite ore veins snaking through dark bedrock.
            let vein_d = abs(fbm(wp * 2.1 + vec3(15.0, 5.0, 3.0)) - 0.5);
            let vein_mask = smoothstep(0.44, 0.76, fbm(wp * 0.9 + vec3(1.0, 8.0, 12.0)));
            let ore_vein = smoothstep(0.025, 0.004, vein_d) * vein_mask;
            let ore_glint = smoothstep(0.84, 0.96, vnoise(wp * 26.0)) * vein_mask;
            wall = mix(pal.wall_a.rgb, pal.wall_b.rgb, smoothstep(0.16, 0.84, strata));
            wall = mix(wall, pal.moss.rgb, smoothstep(0.54, 0.80, coarse) * 0.34);
            wall *= (0.82 + 0.28 * grit) * (1.0 - 0.56 * fissure) * (1.0 + 0.16 * pick_scar);
            wall = mix(wall, pal.accent.rgb, clamp(ore_vein * 0.78 + ore_glint * 0.62, 0.0, 0.88));
            fleck = max(ore_vein * 0.60, ore_glint * 0.90);
            let pick_slope = cos(pick_phase) * 0.75;
            detail_grad += vec3(pick_slope, (strata - 0.5) * 1.6, pick_slope) * (1.0 - floor_w);
            roughness_override = mix(0.92, 0.28, clamp(ore_vein + ore_glint, 0.0, 1.0));
            reflectance_override = mix(0.28, 0.76, clamp(ore_vein + ore_glint, 0.0, 1.0));
        }
        if (floor_w > 0.0) {
            // Compacted mine dirt, crushed rock gravel, and narrow-gauge mine-cart track.
            let earth_var = fbm(wp * 0.65 + vec3(8.0, 0.0, 3.0));
            let gravel_patch = smoothstep(0.36, 0.68, fbm(wp * 1.3 + vec3(2.0, 0.0, 11.0)));
            let pebbles = smoothstep(0.66, 0.85, vnoise(wp * 14.0)) * gravel_patch;
            let fine_dust = smoothstep(0.50, 0.78, fbm(wp * 0.85 + vec3(14.0, 0.0, 6.0)));
            ground = mix(pal.floor_a.rgb, pal.floor_b.rgb, smoothstep(0.20, 0.80, earth_var));
            ground = mix(ground, pal.floor_b.rgb * 1.28 + vec3(0.02), pebbles * 0.58);
            ground = mix(ground, pal.moss.rgb * 0.76, fine_dust * 0.26);
            ground *= 0.88 + 0.22 * grit;
            // Weathered wooden cross-ties & twin iron mine-cart rails running along X (near z = 3.0 / mod 6).
            let track_z = fract((wp.z + 3.0) / 6.0) * 6.0 - 3.0;
            let in_bed = smoothstep(0.56, 0.42, abs(track_z));
            let tie_phase = fract(wp.x * 2.1);
            let tie_wood = smoothstep(0.08, 0.14, tie_phase) * smoothstep(0.42, 0.36, tie_phase)
                * smoothstep(0.46, 0.38, abs(track_z));
            let tie_dust = smoothstep(0.58, 0.82, fbm(wp * 1.4 + vec3(3.0, 0.0, 7.0)));
            let tie_vis = tie_wood * (1.0 - tie_dust * 0.55);
            let rail_d = abs(abs(track_z) - 0.28);
            let rail = smoothstep(0.036, 0.016, rail_d) * (1.0 - tie_dust * 0.35);
            // Darken ballast gravel slightly under the track bed.
            ground *= 1.0 - 0.14 * in_bed;
            let wood_col = vec3(0.24, 0.15, 0.08) * (0.85 + 0.30 * vnoise(wp * 18.0));
            let iron_col = vec3(0.32, 0.30, 0.28) * (0.90 + 0.20 * grit);
            ground = mix(ground, wood_col, tie_vis * 0.88);
            ground = mix(ground, iron_col, rail * 0.94);
            let rail_grad_z = select(0.0, select(-1.0, 1.0, abs(track_z) > 0.28), rail_d < 0.045) * sign(track_z);
            detail_grad += vec3((grit - 0.5) * 1.0 + pebbles * 0.6, 0.0, (earth_var - 0.5) * 0.8 + rail_grad_z * 1.8) * floor_w;
            let floor_rough = mix(mix(0.94, 0.82, tie_vis), 0.30, rail);
            let floor_refl = mix(0.28, 0.72, rail);
            roughness_override = select(floor_rough, mix(roughness_override, floor_rough, floor_w), roughness_override >= 0.0);
            reflectance_override = select(floor_refl, mix(reflectance_override, floor_refl, floor_w), reflectance_override >= 0.0);
        }
    }
    case 13: {
        // Burrowed earthen warren: dark-loam & packed-clay subterranean soil,
        // layered clay strata, small warm soil pebbles, dark fibrous root webs,
        // and trampled dirt floor.
        let soil = fbm(wp * 0.85 + vec3(5.3, 1.7, 9.2));
        let strata = fbm(vec3(wp.x * 0.65, wp.y * 2.1, wp.z * 0.65) + vec3(1.9, 6.4, 3.1));
        let clump = vnoise(wp * 11.5);
        let grit = vnoise(wp * 26.0);
        if (floor_w < 1.0) {
            let root_d = abs(fbm(vec3(wp.x * 2.4, wp.y * 1.1, wp.z * 2.4) + vec3(3.0, 7.0, 1.0)) - 0.5);
            let root_web = smoothstep(0.034, 0.006, root_d) * smoothstep(0.34, 0.72, soil);
            let pebble = smoothstep(0.80, 0.90, vnoise(wp * 13.5 + vec3(2.0, 4.0, 8.0)));
            let gouge = sin((wp.x + wp.z) * 14.0 + wp.y * 4.5 + soil * 4.0) * 0.5 + 0.5;
            wall = mix(pal.wall_a.rgb, pal.wall_b.rgb, smoothstep(0.16, 0.84, soil * 0.55 + strata * 0.30 + clump * 0.15));
            let pebble_col = mix(pal.wall_b.rgb * 1.18, pal.accent.rgb, 0.55);
            wall = mix(wall, pebble_col, pebble * 0.36);
            wall = mix(wall, vec3(0.06, 0.038, 0.022), root_web * 0.78);
            wall *= (0.84 + 0.28 * grit) * (0.91 + 0.16 * gouge);
            // Subtle earthy dampness near floor base.
            let base_damp = smoothstep(cave.player.w + 0.45, cave.player.w - 0.05, wp.y);
            wall *= 1.0 - 0.24 * base_damp;
            detail_grad += vec3((clump - 0.5) * 1.45 + pebble * 0.65, (strata - 0.5) * 1.25, (clump - 0.5) * 1.45) * (1.0 - floor_w);
            roughness_override = mix(0.96, 0.80, pebble);
        }
        if (floor_w > 0.0) {
            let damp_clay = smoothstep(0.48, 0.78, fbm(wp * 0.65 + vec3(11.0, 0.0, 4.0)));
            let pebbles = smoothstep(0.80, 0.90, vnoise(wp * 14.0 + vec3(3.0, 0.0, 9.0)));
            let straw = smoothstep(0.84, 0.95, vnoise(wp * 21.0 + vec3(7.0, 0.0, 2.0))) * (1.0 - damp_clay);
            ground = mix(pal.floor_a.rgb, pal.floor_b.rgb, smoothstep(0.18, 0.82, soil * 0.72 + clump * 0.28));
            ground *= 1.0 - 0.26 * damp_clay;
            let pebble_col = mix(pal.floor_b.rgb * 1.22, pal.accent.rgb, 0.48);
            ground = mix(ground, pebble_col, pebbles * 0.34);
            ground = mix(ground, pal.moss.rgb * 1.15, straw * 0.32);
            ground *= 0.86 + 0.26 * grit;
            detail_grad += vec3((clump - 0.5) * 1.15 + pebbles * 0.65, 0.0, (grit - 0.5) * 1.15 + pebbles * 0.65) * floor_w;
            let floor_rough = mix(0.95, 0.74, damp_clay * 0.55);
            roughness_override = select(floor_rough, mix(roughness_override, floor_rough, floor_w), roughness_override >= 0.0);
        }
    }
    case 14: {
        // Ancient ossuary catacombs: dry pale bone-chalk tufa walls carved with
        // tiered arched burial loculi (alcoves) holding stacked ossuary silhouettes,
        // and worn crypt flagstones & memorial ledger-stones on the floor.
        let face_u = select(wp.x, wp.z, abs(n.x) > abs(n.z));
        let u_axis = select(vec3(1.0, 0.0, 0.0), vec3(0.0, 0.0, 1.0), abs(n.x) > abs(n.z));
        let dust = fbm(wp * 0.85 + vec3(4.1, 2.3, 6.9));
        let grain = vnoise(wp * 16.0);
        if (floor_w < 1.0) {
            // Tiered burial loculi bays (0.95m wide x 0.62m high stacked shelves).
            let bay_w = 0.95;
            let bay_h = 0.62;
            let col = floor((face_u + 0.475) / bay_w);
            let row = floor((wp.y + 0.50) / bay_h);
            let fu = fract((face_u + 0.475) / bay_w) - 0.5;
            let fv = fract((wp.y + 0.50) / bay_h) - 0.5;
            let bay_hash = hash(vec3(col, row, 19.0));
            // Arched loculus opening inside each bay (skip some bays for sealed stone plaques).
            let has_loculus = step(0.22, bay_hash);
            let arch_y = fv - 0.04;
            let in_rect = step(abs(fu), 0.32) * step(-0.32, fv) * step(fv, 0.04);
            let in_arch = step(0.04, fv) * step(length(vec2(fu / 0.32, arch_y / 0.28)), 1.0);
            let opening = clamp(in_rect + in_arch, 0.0, 1.0) * has_loculus;
            let rim_d = max(abs(fu) - 0.32, max(fv - 0.30, -0.32 - fv));
            let rim_bevel = smoothstep(0.08, 0.01, abs(rim_d)) * has_loculus;
            // Subtle stacked pale ossuary bone-ends nestled in the lower half of dark alcoves.
            let bone_row = sin(fu * 34.0 + bay_hash * 6.0) * sin(fv * 42.0) * 0.5 + 0.5;
            let bone_pile = smoothstep(0.56, 0.84, bone_row) * smoothstep(0.04, -0.18, fv) * opening;
            // Pale tufa stone surround with subtle block joints.
            let joint_u = smoothstep(0.0, 0.024, 0.5 - abs(fu));
            let joint_v = smoothstep(0.0, 0.032, 0.5 - abs(fv));
            let tufa = mix(pal.wall_a.rgb, pal.wall_b.rgb, 0.25 + 0.55 * dust) * (0.90 + 0.18 * grain);
            var surround = mix(pal.wall_a.rgb * 0.42, tufa, joint_u * joint_v);
            surround *= 1.0 + 0.14 * rim_bevel;
            // Faint votive candle soot smudge just above each alcove arch.
            let soot = smoothstep(0.18, 0.02, length(vec2(fu * 1.4, (fv - 0.34) * 2.2))) * has_loculus;
            surround *= 1.0 - 0.32 * soot;
            let recess_dark = pal.wall_a.rgb * 0.16;
            let alcove_fill = mix(recess_dark, pal.accent.rgb * 0.78, bone_pile * 0.68);
            wall = mix(surround, alcove_fill, opening * 0.92);
            let bu = select(0.0, select(-1.0, 1.0, fu < 0.0), abs(abs(fu) - 0.32) < 0.055) * has_loculus;
            let bv = select(0.0, select(-1.0, 1.0, fv < 0.0), abs(abs(fv) - 0.30) < 0.065) * has_loculus;
            detail_grad += (u_axis * bu + vec3(0.0, 1.0, 0.0) * bv) * 1.65 * (1.0 - floor_w);
            roughness_override = 0.92;
        }
        if (floor_w > 0.0) {
            // Ancient worn crypt flagstones & recessed memorial ledger-stones.
            let paving = (wp.xz + vec2(0.5)) / vec2(1.05, 0.80);
            let lane = floor(paving.y);
            let along = paving.x + 0.5 * (lane - 2.0 * floor(lane / 2.0));
            let coord = fract(vec2(along, paving.y));
            let edges = min(coord, vec2(1.0) - coord) * vec2(1.05, 0.80);
            let dist = min(edges.x, edges.y) + (grain - 0.5) * 0.022;
            let joint = smoothstep(0.004, 0.030, dist);
            let slab_id = vec3(floor(along), lane, 23.0);
            let slab_val = hash(slab_id);
            var slab = mix(pal.floor_a.rgb, pal.floor_b.rgb, 0.22 + 0.58 * slab_val) * (0.90 + 0.18 * grain);
            // Occasional memorial ledger-stone inner border groove.
            let is_ledger = step(0.62, hash(slab_id + vec3(7.0, 2.0, 11.0)));
            let inner_d = abs(min(edges.x, edges.y) - 0.11);
            let ledger_groove = smoothstep(0.018, 0.004, inner_d) * is_ledger * joint;
            slab *= 1.0 - 0.36 * ledger_groove;
            // Dusty bone-chalk powder settling in mortar joints.
            let chalk_dust = smoothstep(0.45, 0.78, dust);
            let mortar = mix(pal.floor_a.rgb * 0.36, pal.moss.rgb * 0.58, chalk_dust * 0.55);
            ground = mix(mortar, slab, joint);
            ground = mix(ground, pal.moss.rgb * 0.88, chalk_dust * 0.16);
            let bx = select(0.0, select(-1.0, 1.0, coord.x < 0.5), min(coord.x, 1.0 - coord.x) < 0.055);
            let bz = select(0.0, select(-1.0, 1.0, coord.y < 0.5), min(coord.y, 1.0 - coord.y) < 0.065);
            detail_grad += vec3(bx, 0.0, bz) * 1.25 * floor_w;
            roughness_override = 0.90;
        }
    }
    case 8: {
        // Glacial ice cavern: translucent-feeling arctic blue-cyan ice strata,
        // hairline thermal fractures, glossy frozen pools, and matte snow rime.
        let strata = fbm(vec3(wp.x * 0.6, wp.y * 1.4, wp.z * 0.6) + vec3(2.3, 1.1, 7.4));
        let crystal_sparkle = smoothstep(0.91, 0.985, vnoise(wp * 24.0));
        if (floor_w < 1.0) {
            let depth_wave = sin(wp.y * 6.5 + strata * 5.0) * 0.5 + 0.5;
            let rime = smoothstep(0.56, 0.78, fbm(wp * 1.1 + vec3(8.0, 3.0, 2.0)) + (macro_var - 0.5) * 0.25);
            let crack_d = abs(fbm(wp * 2.5 + vec3(4.0, 2.0, 9.0)) - 0.5);
            let crack = smoothstep(0.025, 0.003, crack_d) * smoothstep(0.42, 0.72, strata);
            wall = mix(pal.wall_a.rgb, pal.wall_b.rgb, smoothstep(0.18, 0.82, depth_wave * 0.7 + strata * 0.3));
            // Bright icy fractures and matte white rime frosting.
            wall = mix(wall, pal.accent.rgb * 1.05, crack * 0.55);
            wall = mix(wall, pal.moss.rgb, rime * 0.62);
            fleck = crystal_sparkle * (1.0 - rime * 0.5);
            wall = mix(wall, pal.accent.rgb * 1.15, fleck * 0.45);
            let wave_slope = cos(wp.y * 6.5 + strata * 5.0);
            detail_grad += vec3(0.0, wave_slope * 0.9, 0.0) * (1.0 - floor_w);
            roughness_override = mix(0.18, 0.78, rime);
            reflectance_override = mix(0.70, 0.32, rime);
        }
        if (floor_w > 0.0) {
            let ice_field = fbm(wp * 0.75 + vec3(11.0, 0.0, 5.0));
            let snow = smoothstep(0.48, 0.74, fbm(wp * 0.95 + vec3(3.0, 0.0, 14.0)) + (macro_var - 0.5) * 0.28);
            // Segmented glacial stress fractures (no closed contour loops).
            let crack_d = abs(fbm(wp * vec3(2.2, 0.0, 2.2) + vec3(6.0, 0.0, 1.0)) - 0.5);
            let crack_seg = smoothstep(0.52, 0.78, fbm(wp * vec3(1.2, 0.0, 1.2) + vec3(19.0, 0.0, 7.0)));
            let crack = smoothstep(0.018, 0.002, crack_d) * crack_seg * (1.0 - snow * 0.85);
            ground = mix(pal.floor_a.rgb, pal.floor_b.rgb, smoothstep(0.2, 0.8, ice_field));
            ground = mix(ground, pal.accent.rgb, crack * 0.50);
            ground = mix(ground, pal.moss.rgb, snow * 0.72);
            ground = mix(ground, pal.accent.rgb * 1.15, crystal_sparkle * 0.32);
            wet = (1.0 - snow) * 0.85;
            let floor_rough = mix(0.14, 0.82, snow);
            let floor_refl = mix(0.74, 0.30, snow);
            roughness_override = select(floor_rough, mix(roughness_override, floor_rough, floor_w), roughness_override >= 0.0);
            reflectance_override = select(floor_refl, mix(reflectance_override, floor_refl, floor_w), reflectance_override >= 0.0);
        }
    }
    case 9: {
        // Red canyon sandstone: dramatic warped Navajo sedimentary strata
        // (terracotta, ochre, cream, ironstone) and wind-rippled desert sand.
        let warp = fbm(wp * 0.55 + vec3(4.1, 0.8, 6.2));
        let grain = vnoise(wp * 16.0);
        if (floor_w < 1.0) {
            let y_strata = wp.y * 7.2 + warp * 3.8 + (macro_var - 0.5) * 1.4;
            let band_a = sin(y_strata) * 0.5 + 0.5;
            let band_b = sin(y_strata * 2.3 + 1.4) * 0.5 + 0.5;
            let cream_vein = smoothstep(0.84, 0.96, sin(y_strata * 1.5 + 0.6) * 0.5 + 0.5);
            let iron_band = smoothstep(0.82, 0.95, sin(y_strata * 0.85 + 2.8) * 0.5 + 0.5);
            wall = mix(pal.wall_a.rgb, pal.wall_b.rgb, smoothstep(0.15, 0.85, band_a * 0.65 + band_b * 0.35));
            wall = mix(wall, pal.moss.rgb, cream_vein * 0.45);
            wall = mix(wall, pal.accent.rgb, iron_band * 0.48);
            wall *= 0.88 + 0.22 * grain;
            let strata_slope = cos(y_strata) * 0.9 + cos(y_strata * 2.3 + 1.4) * 0.45;
            detail_grad += vec3(0.0, strata_slope, 0.0) * 1.15 * (1.0 - floor_w);
            roughness_override = 0.92;
        }
        if (floor_w > 0.0) {
            let drift_mask = smoothstep(0.32, 0.64, fbm(wp * 0.65 + vec3(9.0, 0.0, 3.0)) + (macro_var - 0.5) * 0.25);
            let ripple_phase = (wp.x * 11.0 + wp.z * 6.5) + fbm(wp * 1.4) * 3.2;
            let ripple = sin(ripple_phase) * 0.5 + 0.5;
            let bedrock = mix(pal.floor_a.rgb, pal.wall_b.rgb * 0.82, fbm(wp * 1.2));
            let sand = mix(pal.floor_b.rgb * 0.80, pal.moss.rgb * 0.96, ripple * 0.78 + 0.12);
            ground = mix(bedrock, sand, drift_mask) * (0.90 + 0.18 * grain);
            let crack_d = abs(fbm(wp * vec3(1.5, 0.0, 1.5) + vec3(2.0, 0.0, 8.0)) - 0.5);
            let crack_seg = smoothstep(0.50, 0.76, fbm(wp * vec3(1.1, 0.0, 1.1) + vec3(13.0, 0.0, 5.0)));
            let crack = smoothstep(0.016, 0.003, crack_d) * crack_seg * (1.0 - drift_mask * 0.9);
            ground *= 1.0 - 0.38 * crack;
            let ripple_slope = cos(ripple_phase) * drift_mask;
            detail_grad += vec3(ripple_slope * 0.85, 0.0, ripple_slope * 0.50) * 1.45 * floor_w;
            roughness_override = mix(0.90, 0.95, drift_mask);
        }
    }
    case 10: {
        // Overgrown mossy granite barrow/crypt: coarse speckled granite blocks
        // (quartz/feldspar/biotite grain) with lush emerald moss in joints.
        let face_u = select(wp.x, wp.z, abs(n.x) > abs(n.z));
        let u_axis = select(vec3(1.0, 0.0, 0.0), vec3(0.0, 0.0, 1.0), abs(n.x) > abs(n.z));
        let speckle_hi = smoothstep(0.76, 0.92, vnoise(wp * 26.0));
        let speckle_lo = smoothstep(0.76, 0.92, vnoise(wp * 24.0 + vec3(7.3, 2.1, 4.9)));
        let moss_zone = fbm(wp * 0.65 + vec3(5.2, 1.4, 8.3)) + (macro_var - 0.5) * 0.30;
        if (floor_w < 1.0) {
            let course_h = 0.54;
            let block_w = 1.15;
            let row = floor((wp.y + 0.5) / course_h);
            let along = face_u / block_w + hash(vec3(row, 9.0, 0.0)) * 0.7;
            let coords = vec2(fract(along), fract((wp.y + 0.5) / course_h));
            let edge = min(coords, vec2(1.0) - coords) * vec2(block_w, course_h);
            let wobble = (vnoise(wp * 9.0) - 0.5) * 0.030;
            let dist = min(edge.x, edge.y) + wobble;
            let joint = smoothstep(0.004, 0.030, dist);
            let block_val = hash(vec3(floor(along), row, 2.0));
            var stone = mix(pal.wall_a.rgb, pal.wall_b.rgb, 0.20 + 0.65 * block_val);
            // Salt-and-pepper granite mineral speckle.
            stone = mix(stone, pal.accent.rgb, speckle_hi * 0.26);
            stone *= 1.0 - 0.32 * speckle_lo;
            let bevel = 0.86 + 0.14 * smoothstep(0.015, 0.075, dist);
            let mortar = pal.wall_a.rgb * 0.32;
            wall = mix(mortar, stone * bevel, joint);
            let base_damp = smoothstep(cave.player.w + 0.85, cave.player.w - 0.05, wp.y);
            let wall_moss = smoothstep(0.46, 0.72, moss_zone + (1.0 - joint) * 0.35 + base_damp * 0.25);
            wall = mix(wall, pal.moss.rgb * (0.75 + 0.5 * vnoise(wp * 11.0)), wall_moss * 0.72);
            let bu = select(0.0, select(-1.0, 1.0, coords.x < 0.5), min(coords.x, 1.0 - coords.x) < 0.055);
            let bv = select(0.0, select(-1.0, 1.0, coords.y < 0.5), min(coords.y, 1.0 - coords.y) < 0.08);
            detail_grad += (u_axis * bu + vec3(0.0, 1.0, 0.0) * bv) * 1.40 * (1.0 - floor_w);
            roughness_override = mix(0.82, 0.94, wall_moss);
        }
        if (floor_w > 0.0) {
            let paving = (wp.xz + vec2(0.5)) / vec2(0.95, 0.85);
            let lane = floor(paving.y);
            let along = paving.x + 0.5 * (lane - 2.0 * floor(lane / 2.0));
            let coord = fract(vec2(along, paving.y));
            let edges = min(coord, vec2(1.0) - coord) * vec2(0.95, 0.85);
            let dist = min(edges.x, edges.y) + (vnoise(wp * 8.0) - 0.5) * 0.025;
            let joint = smoothstep(0.003, 0.032, dist);
            var slab = mix(pal.floor_a.rgb, pal.floor_b.rgb, 0.22 + 0.58 * hash(vec3(floor(along), lane, 4.0)));
            slab = mix(slab, pal.accent.rgb, speckle_hi * 0.22);
            slab *= 1.0 - 0.28 * speckle_lo;
            ground = mix(pal.floor_a.rgb * 0.36, slab, joint);
            let floor_moss = smoothstep(0.45, 0.72, moss_zone + (1.0 - joint) * 0.42);
            ground = mix(ground, pal.moss.rgb * (0.75 + 0.5 * vnoise(wp * 10.0)), floor_moss * 0.78);
            wet = smoothstep(0.55, 0.76, fbm(wp * 0.5 + vec3(14.0, 0.0, 2.0))) * (1.0 - floor_moss) * 0.55;
            ground *= 1.0 - 0.20 * wet;
            let bx = select(0.0, select(-1.0, 1.0, coord.x < 0.5), min(coord.x, 1.0 - coord.x) < 0.06);
            let bz = select(0.0, select(-1.0, 1.0, coord.y < 0.5), min(coord.y, 1.0 - coord.y) < 0.06);
            detail_grad += vec3(bx, 0.0, bz) * 1.25 * floor_w;
            let floor_rough = mix(0.80, 0.94, floor_moss);
            roughness_override = select(floor_rough, mix(roughness_override, floor_rough, floor_w), roughness_override >= 0.0);
        }
    }
    case 11: {
        // Forged ironworks vault: riveted dark-iron wall plates with brushed
        // steel sheen, oxidized rust/verdigris patina, and tread-plate decking.
        let face_u = select(wp.x, wp.z, abs(n.x) > abs(n.z));
        let u_axis = select(vec3(1.0, 0.0, 0.0), vec3(0.0, 0.0, 1.0), abs(n.x) > abs(n.z));
        let patina_n = fbm(wp * 1.3 + vec3(6.2, 2.1, 4.8)) + (macro_var - 0.5) * 0.25;
        if (floor_w < 1.0) {
            let plate_w = 0.95;
            let plate_h = 0.65;
            let col = floor(face_u / plate_w);
            let row = floor((wp.y + 0.5) / plate_h);
            let fu = fract(face_u / plate_w);
            let fv = fract((wp.y + 0.5) / plate_h);
            let seam = smoothstep(0.0, 0.028, fu) * smoothstep(0.0, 0.028, 1.0 - fu)
                * smoothstep(0.0, 0.038, fv) * smoothstep(0.0, 0.038, 1.0 - fv);
            let brushed = vnoise(vec3(face_u * 26.0, wp.y * 4.5, 0.0));
            let plate_tone = hash(vec3(col, row, 7.0));
            var iron = mix(pal.wall_a.rgb, pal.wall_b.rgb, 0.25 + 0.55 * plate_tone) * (0.86 + 0.24 * brushed);
            // Corner rivet studs inside each iron plate.
            let rx = min(abs(fu - 0.09), abs(fu - 0.91));
            let ry = min(abs(fv - 0.12), abs(fv - 0.88));
            let rivet = smoothstep(0.034, 0.014, length(vec2(rx, ry * 0.72)));
            iron = mix(iron, iron * 1.42 + vec3(0.03), rivet);
            let edge_near = 1.0 - smoothstep(0.02, 0.16, min(min(fu, 1.0 - fu), min(fv, 1.0 - fv)));
            let rust = smoothstep(0.56, 0.78, patina_n + edge_near * 0.25);
            let verdigris = smoothstep(0.66, 0.84, fbm(wp * 1.8 + vec3(15.0, 4.0, 2.0))) * (1.0 - rust);
            iron = mix(iron, pal.accent.rgb, rust * 0.62);
            iron = mix(iron, pal.moss.rgb, verdigris * 0.45);
            wall = mix(pal.wall_a.rgb * 0.22, iron, seam);
            let bu = select(0.0, select(-1.0, 1.0, fu < 0.5), min(fu, 1.0 - fu) < 0.05);
            let bv = select(0.0, select(-1.0, 1.0, fv < 0.5), min(fv, 1.0 - fv) < 0.065);
            detail_grad += (u_axis * bu + vec3(0.0, 1.0, 0.0) * bv) * 1.50 * (1.0 - floor_w);
            roughness_override = mix(0.92, mix(0.38, 0.86, max(rust, verdigris)), seam);
            reflectance_override = mix(0.30, mix(0.74, 0.34, max(rust, verdigris)), seam);
        }
        if (floor_w > 0.0) {
            let deck = (wp.xz + vec2(0.5)) / 0.90;
            let fx = fract(deck.x);
            let fz = fract(deck.y);
            let seam = smoothstep(0.0, 0.032, fx) * smoothstep(0.0, 0.032, 1.0 - fx)
                * smoothstep(0.0, 0.032, fz) * smoothstep(0.0, 0.032, 1.0 - fz);
            // Raised diamond-tread pattern on forged deck plates.
            let tx = abs(fract(wp.x * 7.5 + wp.z * 7.5) - 0.5);
            let tz = abs(fract(wp.x * 7.5 - wp.z * 7.5) - 0.5);
            let tread = smoothstep(0.18, 0.08, min(tx, tz)) * seam;
            let plate_tone = hash(vec3(floor(deck.x), 2.0, floor(deck.y)));
            var deck_col = mix(pal.floor_a.rgb, pal.floor_b.rgb, 0.30 + 0.50 * plate_tone);
            deck_col *= 0.92 + 0.24 * tread;
            let rust = smoothstep(0.58, 0.80, patina_n);
            deck_col = mix(deck_col, pal.accent.rgb, rust * 0.52);
            ground = mix(pal.floor_a.rgb * 0.22, deck_col, seam);
            let bx = select(0.0, select(-1.0, 1.0, fx < 0.5), min(fx, 1.0 - fx) < 0.055);
            let bz = select(0.0, select(-1.0, 1.0, fz < 0.5), min(fz, 1.0 - fz) < 0.055);
            detail_grad += vec3(bx + (tread - 0.5) * 0.4, 0.0, bz + (tread - 0.5) * 0.4) * 1.25 * floor_w;
            let floor_rough = mix(0.92, mix(0.40, 0.84, rust), seam);
            let floor_refl = mix(0.30, mix(0.72, 0.34, rust), seam);
            roughness_override = select(floor_rough, mix(roughness_override, floor_rough, floor_w), roughness_override >= 0.0);
            reflectance_override = select(floor_refl, mix(reflectance_override, floor_refl, floor_w), reflectance_override >= 0.0);
        }
    }
    case 7: {
        // Monumental threshold ruin slate (inspired by the loading-screen worked
        // stone): heavy weathered charcoal-slate ashlar with chipped edges,
        // stepped base plinth, fractured flagstones, dusty violet crevices, and
        // subtle crystalline amethyst mineral glints.
        let face_u = select(wp.x, wp.z, abs(n.x) > abs(n.z));
        let u_axis = select(vec3(1.0, 0.0, 0.0), vec3(0.0, 0.0, 1.0), abs(n.x) > abs(n.z));
        let grain = vnoise(wp * 7.5);
        let fine = vnoise(wp * 20.0);
        let weather = fbm(wp * 0.85 + vec3(6.1, 2.3, 4.7));
        let base_mist = smoothstep(cave.player.w + 0.50, cave.player.w - 0.05, wp.y);
        if (floor_w < 1.0) {
            let course_h = 0.62;
            let block_w = 1.45;
            let course = (wp.y + 0.5) / course_h;
            let row = floor(course);
            let along = face_u / block_w + hash(vec3(row, 11.0, 0.0)) * 0.75;
            let coords = vec2(fract(along), fract(course));
            let edge = min(coords, vec2(1.0) - coords) * vec2(block_w, course_h);
            // Rugged chipped edges on ancient monumental ashlar blocks.
            let chip = (grain - 0.5) * 0.036 + (fine - 0.5) * 0.018;
            let distance = min(edge.x, edge.y) + chip;
            let block_id = vec3(floor(along), row, 5.0);
            let block_value = hash(block_id);
            let warmth = hash(block_id + vec3(13.0, 7.0, 2.0));
            var stone = mix(pal.wall_a.rgb, pal.wall_b.rgb, 0.16 + 0.72 * block_value);
            // Cool indigo-slate vs warm weathered taupe-slate blocks.
            stone *= mix(vec3(0.92, 0.94, 1.08), vec3(1.08, 1.00, 0.92), warmth);
            let pit = smoothstep(0.72, 0.90, vnoise(wp * 16.0 + vec3(2.4)));
            let fissure_n = abs(fbm(wp * 2.2 + vec3(3.0, 1.0, 9.0)) - 0.5);
            let fissure = smoothstep(0.028, 0.004, fissure_n) * smoothstep(0.45, 0.74, weather);
            stone *= (0.86 + 0.22 * grain) * (1.0 - 0.28 * pit) * (1.0 - 0.42 * fissure);
            // Stepped base plinth ledge and crisp course bevels.
            let plinth_band = smoothstep(0.28, 0.20, abs(wp.y - (cave.player.w + 0.26)));
            let bevel_lit = 0.92 + 0.14 * smoothstep(0.82, 0.96, coords.y)
                - 0.12 * smoothstep(0.18, 0.04, coords.y)
                + 0.08 * plinth_band;
            let edge_bevel = 0.78 + 0.22 * smoothstep(0.010, 0.072, distance);
            let joint_mask = smoothstep(0.004, 0.028, distance);
            let mortar = pal.wall_a.rgb * 0.26;
            wall = mix(mortar, stone * bevel_lit * edge_bevel, joint_mask);
            // Subtle cool violet-slate ruin mist settling in joints near floor base.
            wall = mix(wall, pal.moss.rgb * 0.85, base_mist * (1.0 - joint_mask * 0.65) * 0.36);
            // Sparse crystalline amethyst micro-flecks catching light in dark slate.
            fleck = smoothstep(0.93, 0.985, vnoise(wp * 19.0)) * joint_mask;
            wall = mix(wall, pal.accent.rgb, fleck * 0.42);
            let bu = select(0.0, select(-1.0, 1.0, coords.x < 0.5), min(coords.x, 1.0 - coords.x) < 0.055);
            let bv = select(0.0, select(-1.0, 1.0, coords.y < 0.5), min(coords.y, 1.0 - coords.y) < 0.08);
            detail_grad += (u_axis * bu + vec3(0.0, 1.0, 0.0) * bv) * 1.55 * (1.0 - floor_w);
            roughness_override = mix(0.96, 0.78 + 0.12 * pit, joint_mask);
        }
        if (floor_w > 0.0) {
            let paving = (wp.xz + vec2(0.5)) / vec2(1.15, 0.85);
            let lane = floor(paving.y);
            let along = paving.x + 0.5 * (lane - 2.0 * floor(lane / 2.0));
            let coord = fract(vec2(along, paving.y));
            let edges = min(coord, vec2(1.0) - coord) * vec2(1.15, 0.85);
            let edge_dist = min(edges.x, edges.y) + (grain - 0.5) * 0.026 + (fine - 0.5) * 0.012;
            let joint = smoothstep(0.003, 0.032, edge_dist);
            let slab_id = vec3(floor(along), lane, 17.0);
            let slab_val = hash(slab_id);
            let slab_warm = hash(slab_id + vec3(11.0, 3.0, 19.0));
            var slab = mix(pal.floor_a.rgb, pal.floor_b.rgb, 0.20 + 0.60 * slab_val + 0.16 * grain);
            slab *= mix(vec3(0.91, 0.93, 1.08), vec3(1.08, 1.00, 0.92), slab_warm);
            // Segmented angular slab fractures + worn torch-catching slab centers.
            let crack_d = abs(fbm(wp * vec3(1.9, 0.0, 1.9) + vec3(7.0, 0.0, 3.0)) - 0.5);
            let crack_seg = smoothstep(0.46, 0.76, fbm(wp * vec3(1.2, 0.0, 1.2) + vec3(15.0, 0.0, 6.0)));
            let hairline = smoothstep(0.018, 0.003, crack_d) * crack_seg;
            slab *= (0.90 + 0.18 * fine) * (1.0 - 0.44 * hairline);
            let bevel = 0.84 + 0.16 * smoothstep(0.014, 0.070, edge_dist);
            let mortar = pal.floor_a.rgb * 0.30;
            ground = mix(mortar, slab * bevel, joint);
            // Dusty violet mist settling in recessed flagstone joints.
            ground = mix(ground, pal.moss.rgb * 0.80, (1.0 - joint) * 0.32);
            let bx = select(0.0, select(-1.0, 1.0, coord.x < 0.5), min(coord.x, 1.0 - coord.x) < 0.05);
            let bz = select(0.0, select(-1.0, 1.0, coord.y < 0.5), min(coord.y, 1.0 - coord.y) < 0.06);
            detail_grad += vec3(bx, 0.0, bz) * 1.40 * floor_w;
            let floor_rough = mix(0.96, mix(0.80, 0.58, smoothstep(0.32, 0.72, weather)), joint);
            roughness_override = select(floor_rough, mix(roughness_override, floor_rough, floor_w), roughness_override >= 0.0);
        }
    }
    case 6: {
        // Ancient dressed ashlar blocks and worn cistern paving.
        // World-space bed joints continue cleanly across mesh chunks.
        let face_u = select(wp.x, wp.z, abs(n.x) > abs(n.z));
        let u_axis = select(vec3(1.0, 0.0, 0.0), vec3(0.0, 0.0, 1.0), abs(n.x) > abs(n.z));
        let grain = vnoise(wp * 6.0);
        let fine = vnoise(wp * 18.0);
        let weather = fbm(wp * 0.75 + vec3(4.2, 1.7, 8.9));
        let base_damp = smoothstep(cave.player.w + 0.55, cave.player.w - 0.05, wp.y);
        if (floor_w < 1.0) {
            let course_h = 0.82;
            let block_w = 1.9;
            let course = (wp.y + 0.5) / course_h;
            let row = floor(course);
            let along = face_u / block_w + hash(vec3(row, 7.0, 0.0)) * 0.8;
            let coords = vec2(fract(along), fract(course));
            let edge = min(coords, vec2(1.0) - coords) * vec2(block_w, course_h);
            let chip = (grain - 0.5) * 0.026 + (fine - 0.5) * 0.012;
            let distance = min(edge.x, edge.y) + chip;
            let block_id = vec3(floor(along), row, 3.0);
            let block_value = hash(block_id);
            let warmth = hash(block_id + vec3(19.0, 5.0, 11.0));
            // Subtle warm sandstone vs cool weathered limestone block variation.
            var stone = mix(pal.wall_a.rgb, pal.wall_b.rgb, 0.18 + 0.68 * block_value);
            stone *= mix(vec3(0.95, 0.97, 1.03), vec3(1.05, 1.00, 0.93), warmth);
            // Dressed chisel-band grain + weathered pitting.
            let chisel = 0.95 + 0.08 * sin(face_u * 26.0 + wp.y * 6.0 + grain * 4.0);
            let pit = smoothstep(0.76, 0.90, vnoise(wp * 14.0 + vec3(3.1)));
            stone *= chisel * (0.90 + 0.16 * grain) * (1.0 - 0.22 * pit);
            // Soft upper bevel highlight and lower bevel shadow on each course.
            let bevel_lit = 0.94 + 0.11 * smoothstep(0.84, 0.96, coords.y)
                - 0.10 * smoothstep(0.16, 0.04, coords.y);
            let edge_bevel = 0.84 + 0.16 * smoothstep(0.012, 0.075, distance);
            let joint_mask = smoothstep(0.004, 0.026, distance);
            // Cistern waterline dampness and mineral silt near wall feet.
            let silt = base_damp * (0.55 + 0.45 * weather);
            let mortar = pal.wall_a.rgb * 0.36;
            wall = mix(mortar, stone * bevel_lit * edge_bevel, joint_mask);
            wall *= 1.0 - 0.26 * silt;
            wall = mix(wall, pal.moss.rgb * 0.75, silt * smoothstep(0.55, 0.82, weather) * 0.32);
            // Bevel normal along ashlar mortar joints.
            let du = (smoothstep(0.0, 0.055, coords.x) - smoothstep(0.945, 1.0, coords.x)) - 0.0;
            let dv = (smoothstep(0.0, 0.08, coords.y) - smoothstep(0.92, 1.0, coords.y)) - 0.0;
            let bevel_u = select(0.0, select(-1.0, 1.0, coords.x < 0.5), min(coords.x, 1.0 - coords.x) < 0.045);
            let bevel_v = select(0.0, select(-1.0, 1.0, coords.y < 0.5), min(coords.y, 1.0 - coords.y) < 0.065);
            detail_grad += (u_axis * bevel_u * (1.0 - abs(du) * 0.15) + vec3(0.0, 1.0, 0.0) * bevel_v * (1.0 - abs(dv) * 0.15)) * 1.35 * (1.0 - floor_w);
            roughness_override = mix(0.96, mix(0.84, 0.56, silt * 0.65), joint_mask);
        }
        if (floor_w > 0.0) {
            let paving = (wp.xz + vec2(0.5)) / vec2(1.45, 1.05);
            let lane = floor(paving.y);
            let along = paving.x + 0.5 * (lane - 2.0 * floor(lane / 2.0));
            let coord = fract(vec2(along, paving.y));
            let edges = min(coord, vec2(1.0) - coord) * vec2(1.45, 1.05);
            let edge_dist = min(edges.x, edges.y) + (grain - 0.5) * 0.015;
            let joint = smoothstep(0.002, 0.026, edge_dist);
            let slab_id = vec3(floor(along), lane, 13.0);
            let slab_val = hash(slab_id);
            let slab_warm = hash(slab_id + vec3(7.0, 23.0, 2.0));
            var slab = mix(pal.floor_a.rgb, pal.floor_b.rgb, 0.22 + 0.54 * slab_val + 0.16 * grain);
            slab *= mix(vec3(0.94, 0.97, 1.02), vec3(1.05, 1.00, 0.93), slab_warm);
            // Subtle worn foot-traffic sheen and occasional hairline slab fractures.
            let wear = smoothstep(0.32, 0.72, weather);
            let crack_field = abs(fbm(wp * vec3(1.6, 0.0, 1.6) + vec3(2.3, 0.0, 7.1)) - 0.5);
            let hairline = smoothstep(0.012, 0.002, crack_field) * smoothstep(0.55, 0.78, hash(slab_id + vec3(1.0, 0.0, 9.0)));
            slab *= (0.94 + 0.12 * fine) * (1.0 - 0.34 * hairline);
            let bevel = 0.90 + 0.10 * smoothstep(0.015, 0.065, edge_dist);
            let mortar = pal.floor_a.rgb * 0.44;
            ground = mix(mortar, slab * bevel, joint);
            wet = smoothstep(0.58, 0.78, fbm(wp * 0.55 + vec3(14.0, 0.0, 5.0))) * joint * 0.55;
            ground *= 1.0 - 0.16 * wet;
            let bx = select(0.0, select(-1.0, 1.0, coord.x < 0.5), min(coord.x, 1.0 - coord.x) < 0.035);
            let bz = select(0.0, select(-1.0, 1.0, coord.y < 0.5), min(coord.y, 1.0 - coord.y) < 0.045);
            detail_grad += vec3(bx, 0.0, bz) * 1.15 * floor_w;
            let floor_rough = mix(0.96, mix(0.84, 0.66, wear * 0.6), joint);
            roughness_override = select(floor_rough, mix(roughness_override, floor_rough, floor_w), roughness_override >= 0.0);
        }
    }
    case 1, 5: {
        // Coursed stone masonry (Haunted Chapel, Rogue dungeon, Grey Nave).
        let u_axis = select(vec3(1.0, 0.0, 0.0), vec3(0.0, 0.0, 1.0), abs(n.x) > 0.5);
        let broad = fbm(wp * 0.65 + vec3(5.3, 2.1, 8.7));
        if (floor_w < 1.0) {
            let u = select(wp.x, wp.z, abs(n.x) > 0.5);
            let course_h = 0.25;
            let block_w = 0.50;
            let row = floor(wp.y / course_h);
            let stagger = (row - floor(row * 0.5) * 2.0) * (block_w * 0.5)
                + (hash(vec3(row, 4.1, 0.0)) - 0.5) * 0.08;
            let col = floor((u + stagger) / block_w);
            let fu = fract((u + stagger) / block_w);
            let fv = fract(wp.y / course_h);
            let edge_wobble = (vnoise(wp * 14.0) - 0.5) * 0.025;
            let mortar_u = smoothstep(0.0, 0.048, fu + edge_wobble) * smoothstep(0.0, 0.048, 1.0 - fu - edge_wobble);
            let mortar_v = smoothstep(0.0, 0.075, fv + edge_wobble) * smoothstep(0.0, 0.075, 1.0 - fv - edge_wobble);
            let block_mask = mortar_u * mortar_v;
            let block_id = vec3(col, row, floor(wp.x + wp.z) * 0.25);
            let block_tone = hash(block_id);
            let block_tint = hash(block_id + vec3(11.0, 3.0, 7.0));
            let grain = 0.88 + 0.22 * vnoise(wp * 16.0);
            let pit = smoothstep(0.78, 0.92, vnoise(wp * 24.0 + vec3(9.0)));
            let bevel = 0.92 + 0.12 * smoothstep(0.74, 0.92, fv) - 0.10 * smoothstep(0.24, 0.08, fv);
            var stone = mix(pal.wall_a.rgb, pal.wall_b.rgb, block_tone) * grain * bevel * (1.0 - 0.22 * pit);
            // Subtle cool-slate vs warm-weathered block tint variety.
            stone *= mix(vec3(0.94, 0.96, 1.04), vec3(1.05, 1.01, 0.94), block_tint);
            let foot_damp = smoothstep(cave.player.w + 0.42, cave.player.w - 0.02, wp.y);
            let foot_grime = 1.0 - 0.24 * foot_damp * (0.6 + 0.4 * broad);
            let mortar = pal.wall_a.rgb * 0.28;
            wall = mix(mortar, stone * foot_grime, block_mask);
            // Faint damp lichen/moss creeping into lower wall mortar joints.
            let joint_moss = (1.0 - block_mask) * foot_damp * smoothstep(0.45, 0.78, broad);
            wall = mix(wall, vec3(0.14, 0.18, 0.13), joint_moss * 0.35);
            let bu = select(0.0, select(-1.0, 1.0, fu < 0.5), min(fu, 1.0 - fu) < 0.09);
            let bv = select(0.0, select(-1.0, 1.0, fv < 0.5), min(fv, 1.0 - fv) < 0.13);
            detail_grad += (u_axis * bu + vec3(0.0, 1.0, 0.0) * bv) * 1.45 * (1.0 - floor_w);
            roughness_override = mix(0.96, 0.80, block_mask);
        }
        if (floor_w > 0.0) {
            let tile = 0.50;
            let tz = floor(wp.z / tile);
            let stagger = (tz - floor(tz * 0.5) * 2.0) * (tile * 0.5);
            let tx = floor((wp.x + stagger) / tile);
            let fx = fract((wp.x + stagger) / tile);
            let fz = fract(wp.z / tile);
            let wobble = (vnoise(wp * 13.0) - 0.5) * 0.02;
            let joint = smoothstep(0.0, 0.048, fx + wobble) * smoothstep(0.0, 0.048, 1.0 - fx - wobble)
                * smoothstep(0.0, 0.048, fz + wobble) * smoothstep(0.0, 0.048, 1.0 - fz - wobble);
            let slab_id = vec3(tx, 3.0, tz);
            let slab_tone = hash(slab_id);
            let slab_tint = hash(slab_id + vec3(5.0, 1.0, 17.0));
            let grain = 0.89 + 0.20 * vnoise(wp * 14.0);
            let wear = 0.90 + 0.18 * broad;
            let crack_v = abs(fbm(wp * vec3(2.2, 0.0, 2.2) + vec3(4.0, 0.0, 1.0)) - 0.5);
            let cracked = smoothstep(0.015, 0.002, crack_v) * smoothstep(0.68, 0.85, hash(slab_id + vec3(9.0, 0.0, 2.0)));
            var slab = mix(pal.floor_a.rgb, pal.floor_b.rgb, slab_tone) * grain * wear * (1.0 - 0.36 * cracked);
            slab *= mix(vec3(0.95, 0.97, 1.03), vec3(1.04, 1.01, 0.95), slab_tint);
            let mortar = pal.floor_a.rgb * 0.34;
            ground = mix(mortar, slab, joint);
            let bx = select(0.0, select(-1.0, 1.0, fx < 0.5), min(fx, 1.0 - fx) < 0.08);
            let bz = select(0.0, select(-1.0, 1.0, fz < 0.5), min(fz, 1.0 - fz) < 0.08);
            detail_grad += vec3(bx, 0.0, bz) * 1.15 * floor_w;
            let floor_rough = mix(0.96, mix(0.84, 0.68, smoothstep(0.35, 0.72, broad)), joint);
            roughness_override = select(floor_rough, mix(roughness_override, floor_rough, floor_w), roughness_override >= 0.0);
        }
    }
    case 2: {
        // Planked timber walls and wide waxed floorboards (Haunted Chapel Vestry).
        let u_axis = select(vec3(1.0, 0.0, 0.0), vec3(0.0, 0.0, 1.0), abs(n.x) > 0.5);
        if (floor_w < 1.0) {
            let u = select(wp.x, wp.z, abs(n.x) > 0.5);
            let plank_h = 0.25;
            let plank_len = 1.25;
            let row = floor(wp.y / plank_h);
            let offset = hash(vec3(row, 1.7, 3.1)) * plank_len;
            let col = floor((u + offset) / plank_len);
            let fu = fract((u + offset) / plank_len);
            let fv = fract(wp.y / plank_h);
            let seam_v = smoothstep(0.0, 0.065, fv) * smoothstep(0.0, 0.065, 1.0 - fv);
            let seam_u = smoothstep(0.0, 0.018, fu) * smoothstep(0.0, 0.018, 1.0 - fu);
            let plank_mask = seam_v * seam_u;
            let plank_id = vec3(col, row, 7.3);
            let plank_tone = hash(plank_id);
            let plank_warm = hash(plank_id + vec3(3.0, 11.0, 1.0));
            // Cathedral wood grain + occasional dark knot.
            let warp = fbm(vec3(u * 1.4, wp.y * 8.5, plank_tone * 7.0));
            let grain = sin(wp.y * 48.0 + warp * 6.5) * 0.5 + 0.5;
            let fine_fiber = vnoise(vec3(u * 6.0, wp.y * 38.0, 0.0));
            let knot_u = hash(plank_id + vec3(5.0, 2.0, 0.0)) * 0.6 + 0.2;
            let knot_v = hash(plank_id + vec3(2.0, 9.0, 0.0)) * 0.5 + 0.25;
            let knot_d = length(vec2((fu - knot_u) * 3.8, (fv - knot_v) * 1.3));
            let knot = smoothstep(0.20, 0.05, knot_d) * step(0.62, hash(plank_id + vec3(13.0, 0.0, 0.0)));
            // Subtle forged nail pegs near butt joints.
            let nail_x = min(abs(fu - 0.055), abs(fu - 0.945));
            let nail_y = min(abs(fv - 0.28), abs(fv - 0.72));
            let nail = smoothstep(0.018, 0.008, length(vec2(nail_x * 2.5, nail_y * 0.55)));
            var wood = mix(pal.wall_a.rgb, pal.wall_b.rgb, plank_tone)
                * (0.82 + 0.22 * grain + 0.08 * fine_fiber);
            wood *= mix(vec3(0.92, 0.95, 1.00), vec3(1.08, 1.00, 0.90), plank_warm);
            wood *= 1.0 - 0.42 * knot;
            wood = mix(wood, vec3(0.05, 0.045, 0.04), nail * 0.80);
            let baseboard = 1.0 - 0.20 * smoothstep(cave.player.w + 0.28, cave.player.w, wp.y);
            let seam = pal.wall_a.rgb * 0.24;
            wall = mix(seam, wood * baseboard, plank_mask);
            let bv = select(0.0, select(-1.0, 1.0, fv < 0.5), min(fv, 1.0 - fv) < 0.10);
            let bu = select(0.0, select(-1.0, 1.0, fu < 0.5), min(fu, 1.0 - fu) < 0.03);
            detail_grad += (u_axis * bu + vec3(0.0, 1.0, 0.0) * (bv + (grain - 0.5) * 0.35)) * 1.25 * (1.0 - floor_w);
            roughness_override = mix(0.92, 0.64 + 0.14 * (1.0 - grain), plank_mask);
        }
        if (floor_w > 0.0) {
            let plank_w = 0.25;
            let plank_len = 1.40;
            let board = floor(wp.z / plank_w);
            let offset = hash(vec3(board, 5.1, 2.3)) * plank_len;
            let col = floor((wp.x + offset) / plank_len);
            let fx = fract((wp.x + offset) / plank_len);
            let fz = fract(wp.z / plank_w);
            let seam_z = smoothstep(0.0, 0.06, fz) * smoothstep(0.0, 0.06, 1.0 - fz);
            let seam_x = smoothstep(0.0, 0.018, fx) * smoothstep(0.0, 0.018, 1.0 - fx);
            let board_mask = seam_z * seam_x;
            let board_id = vec3(col, 2.0, board);
            let board_tone = hash(board_id);
            let board_warm = hash(board_id + vec3(7.0, 4.0, 13.0));
            let warp = fbm(vec3(wp.x * 1.2, board_tone * 5.0, wp.z * 9.5));
            let grain = sin(wp.z * 44.0 + warp * 6.0) * 0.5 + 0.5;
            let fine_fiber = vnoise(vec3(wp.x * 5.0, 0.0, wp.z * 36.0));
            let wear = fbm(wp * 0.7 + vec3(2.0, 0.0, 9.0));
            let nail_x = min(abs(fx - 0.05), abs(fx - 0.95));
            let nail_z = min(abs(fz - 0.28), abs(fz - 0.72));
            let nail = smoothstep(0.018, 0.008, length(vec2(nail_x * 2.8, nail_z * 0.55)));
            var wood = mix(pal.floor_a.rgb, pal.floor_b.rgb, board_tone)
                * (0.82 + 0.22 * grain + 0.08 * fine_fiber);
            wood *= mix(vec3(0.93, 0.96, 1.01), vec3(1.07, 1.00, 0.91), board_warm);
            wood *= 0.92 + 0.16 * wear;
            wood = mix(wood, vec3(0.05, 0.045, 0.04), nail * 0.75);
            let seam = pal.floor_a.rgb * 0.26;
            ground = mix(seam, wood, board_mask);
            wet = (0.16 + 0.18 * smoothstep(0.35, 0.75, wear)) * board_mask;
            let bz = select(0.0, select(-1.0, 1.0, fz < 0.5), min(fz, 1.0 - fz) < 0.09);
            let bx = select(0.0, select(-1.0, 1.0, fx < 0.5), min(fx, 1.0 - fx) < 0.03);
            detail_grad += vec3(bx, 0.0, bz + (grain - 0.5) * 0.30) * 1.15 * floor_w;
            let floor_rough = mix(0.92, 0.50 + 0.18 * (1.0 - grain), board_mask);
            roughness_override = select(floor_rough, mix(roughness_override, floor_rough, floor_w), roughness_override >= 0.0);
        }
    }
    case 3: {
        // Natural karst limestone cave: fluted flowstone ribs, warm calcite mineral
        // veins, travertine rimstone floor terraces, dissolution crevices, damp sheen.
        let strata_warp = fbm(wp * 0.55 + vec3(3.1, 0.7, 5.4));
        if (floor_w < 1.0) {
            let broad = fbm(wp * 0.5);
            let flute_phase = (wp.x + wp.z) * 8.5 + fbm(wp * 1.1) * 3.8;
            let flutes = sin(flute_phase) * 0.5 + 0.5;
            let bands = sin(wp.y * 8.2 + strata_warp * 3.4) * 0.5 + 0.5;
            let fine_vein = smoothstep(0.86, 0.97, sin(wp.y * 19.0 + strata_warp * 6.0) * 0.5 + 0.5);
            let crevice = smoothstep(0.38, 0.16, fbm(wp * 2.8 + vec3(7.0, 2.0, 4.0)));
            wall = mix(pal.wall_a.rgb, pal.wall_b.rgb, smoothstep(0.22, 0.78, broad));
            // Cool limestone shadow crevices vs warm fluted calcite ridges.
            wall *= 0.80 + 0.26 * flutes;
            wall = mix(wall, wall * vec3(0.76, 0.80, 0.86), crevice * 0.55);
            wall = mix(wall, pal.accent.rgb, (smoothstep(0.80, 0.96, bands) * 0.30 + fine_vein * 0.24));
            // Damp mineral seepage sheen near wall base and along flutes.
            let wall_damp = smoothstep(0.45, 0.75, flutes) * (0.45 + 0.55 * smoothstep(cave.player.w + 1.2, cave.player.w, wp.y));
            let flute_slope = cos(flute_phase);
            detail_grad += vec3(flute_slope * 0.7, cos(wp.y * 8.2 + strata_warp * 3.4) * 0.45, flute_slope * 0.7) * 1.1 * (1.0 - floor_w);
            roughness_override = mix(0.68, 0.36, wall_damp);
            reflectance_override = mix(0.36, 0.56, wall_damp);
        }
        if (floor_w > 0.0) {
            // Travertine rimstone terraces + calcite grit + dissolution cracks + wet pools.
            let broad = fbm(wp * 0.9 + vec3(2.0, 0.0, 6.0));
            let terrace_field = fbm(wp * 0.55 + vec3(19.0, 1.0, 7.0));
            let pool = smoothstep(0.44, 0.62, terrace_field);
            // Stepped travertine rim rings around damp pools.
            let rim_wave = fract(terrace_field * 7.5);
            let rim_crest = smoothstep(0.0, 0.16, rim_wave) * smoothstep(0.42, 0.18, rim_wave)
                * smoothstep(0.28, 0.55, terrace_field);
            let grit = smoothstep(0.72, 0.88, vnoise(wp * 11.0)) * (1.0 - pool * 0.7);
            // Short, organically segmented karst dissolution crevices (no looping isolines).
            let crack_d = abs(fbm(wp * vec3(1.6, 0.0, 1.6) + vec3(5.0, 0.0, 2.0)) - 0.5);
            let crack_seg = smoothstep(0.54, 0.78, fbm(wp * vec3(1.1, 0.0, 1.1) + vec3(17.0, 0.0, 9.0)));
            let fissure = smoothstep(0.015, 0.002, crack_d) * crack_seg * (1.0 - pool * 0.85);
            ground = mix(pal.floor_a.rgb, pal.floor_b.rgb, smoothstep(0.22, 0.78, broad));
            ground = mix(ground, pal.accent.rgb, rim_crest * 0.24);
            ground = mix(ground, ground * 1.24 + vec3(0.02), grit * 0.42);
            ground *= 1.0 - 0.34 * fissure;
            // Modulate pool wetness by orthogonal finish roughness delta so damp
            // karst caves glisten while worn/dry catacomb limestone stays chalky.
            let damp_factor = select(0.16, 1.0, pal.floor_a.w < -0.01);
            wet = pool * damp_factor;
            ground = mix(ground, ground * vec3(0.72, 0.78, 0.82), wet * 0.65);
            // Tiny calcite mineral sparkle on dry travertine rims.
            let calcite_glint = smoothstep(0.92, 0.98, vnoise(wp * 22.0)) * (1.0 - wet * 0.5);
            ground = mix(ground, pal.accent.rgb * 1.15, calcite_glint * 0.25);
            let rim_slope = cos(terrace_field * 7.5 * 6.28318);
            detail_grad += vec3(rim_slope * 0.6, 0.0, -rim_slope * 0.6) * 0.85 * floor_w;
            let floor_rough = mix(0.76, 0.18, wet);
            roughness_override = select(floor_rough, mix(roughness_override, floor_rough, floor_w), roughness_override >= 0.0);
            let floor_refl = mix(0.32, 0.64, wet);
            reflectance_override = select(floor_refl, mix(reflectance_override, floor_refl, floor_w), reflectance_override >= 0.0);
        }
    }
    case 4: {
        // Cooled volcanic tube: vesicular charcoal basalt, cooling fractures,
        // layered pahoehoe ropy floor folds with glassy crests, streaky iron-oxide rust,
        // and powdery pale volcanic ash in crevices.
        let pits = vnoise(wp * 22.0);
        if (floor_w < 1.0) {
            let broad = fbm(wp * 0.65);
            wall = mix(pal.wall_a.rgb, pal.wall_b.rgb, smoothstep(0.2, 0.8, broad));
            // Polygonal cooling cracks & subtle vertical columnar joint hints.
            let crack_n = abs(fbm(wp * 2.4 + vec3(4.0, 1.0, 7.0)) - 0.5);
            let crack = smoothstep(0.045, 0.008, crack_n);
            let col_u = select(wp.x, wp.z, abs(n.x) > abs(n.z));
            let col_joint = smoothstep(0.06, 0.01, abs(fract(col_u * 2.1 + fbm(wp * 0.6) * 0.25) - 0.5));
            let pore = smoothstep(0.74, 0.90, pits);
            wall *= (1.0 - 0.52 * crack) * (1.0 - 0.24 * col_joint) * (1.0 - 0.20 * pore);
            // Streaky iron-oxide rust crust hugging cracks and vertical drips (not soft blobs).
            let streak_n = fbm(vec3(wp.x * 2.4, wp.y * 0.85, wp.z * 2.4) + vec3(9.0, 2.0, 5.0));
            let rust = smoothstep(0.58, 0.76, streak_n) * (0.35 + 0.65 * smoothstep(0.09, 0.015, crack_n));
            wall = mix(wall, pal.accent.rgb * (0.85 + 0.30 * pits), rust * 0.58);
            // Faint glassy obsidian sheen on unweathered dark basalt facets.
            let glassy = (1.0 - rust) * (1.0 - crack) * smoothstep(0.52, 0.82, broad);
            detail_grad += vec3((pits - 0.5) * 1.4, (broad - 0.5) * 0.8, (pits - 0.5) * 1.4) * (1.0 - floor_w);
            roughness_override = mix(0.92, 0.56, glassy * 0.65);
            reflectance_override = mix(0.32, 0.52, glassy * 0.65);
        }
        if (floor_w > 0.0) {
            // Patchy domain-warped pahoehoe lava lobes blended with cooled
            // vesicular basalt plates (no uniform diagonal zebra striping).
            let warp_x = fbm(wp * 0.85 + vec3(1.7, 0.0, 4.3));
            let warp_z = fbm(wp * 0.85 + vec3(9.4, 0.0, 2.1));
            let swirl_coord = vec2(wp.x + (warp_x - 0.5) * 2.2, wp.z + (warp_z - 0.5) * 2.2);
            let radial = length(swirl_coord * 0.45) * 9.0 + warp_x * 4.5;
            let rope_raw = sin(radial) * 0.5 + 0.5;
            let flow_mask = smoothstep(0.36, 0.68, fbm(wp * 0.55 + vec3(5.0, 0.0, 11.0)));
            let rope = mix(0.45 + 0.35 * warp_z, pow(rope_raw, 0.75), flow_mask);
            let trough = smoothstep(0.30, 0.06, rope_raw) * flow_mask;
            // Segmented basalt cooling fractures.
            let crack_n = abs(fbm(wp * vec3(2.3, 0.0, 2.3) + vec3(8.0, 0.0, 3.0)) - 0.5);
            let crack_seg = smoothstep(0.42, 0.72, fbm(wp * vec3(1.2, 0.0, 1.2) + vec3(21.0, 0.0, 13.0)));
            let crack = smoothstep(0.028, 0.004, crack_n) * crack_seg;
            ground = mix(pal.floor_a.rgb, pal.floor_b.rgb, rope);
            ground *= (1.0 - 0.28 * trough) * (1.0 - 0.46 * crack) * (0.88 + 0.22 * pits);
            // Powdery pale-grey volcanic ash settling in troughs and cracks.
            let ash_patch = smoothstep(0.52, 0.76, fbm(wp * 0.9 + vec3(12.0, 0.0, 5.0)));
            let ash = ash_patch * (0.28 + 0.72 * max(trough, crack));
            ground = mix(ground, vec3(0.24, 0.24, 0.25), ash * 0.52);
            // Sparse oxidized iron-sienna crust along fractured ridges.
            let rust = smoothstep(0.64, 0.82, fbm(wp * 1.6 + vec3(3.0, 0.0, 11.0))) * (1.0 - ash);
            ground = mix(ground, pal.accent.rgb, rust * 0.42);
            let rope_slope = cos(radial) * flow_mask;
            detail_grad += vec3(rope_slope * 0.70 + (pits - 0.5) * 0.6, 0.0, rope_slope * 0.55 + (pits - 0.5) * 0.6) * 1.35 * floor_w;
            // Glassy cooled-lava sheen on rope crests, ultra-matte ash in crevices.
            let crest_glint = smoothstep(0.58, 0.92, rope_raw) * flow_mask * (1.0 - ash) * (1.0 - rust);
            let floor_rough = mix(0.92, 0.42, crest_glint);
            let floor_refl = mix(0.28, 0.58, crest_glint);
            roughness_override = select(floor_rough, mix(roughness_override, floor_rough, floor_w), roughness_override >= 0.0);
            reflectance_override = select(floor_refl, mix(reflectance_override, floor_refl, floor_w), reflectance_override >= 0.0);
        }
    }
    default: {
        // Default sculpted crystal cave (mode == 0).
        if (floor_w < 1.0) {
            let broad = fbm(wp * 0.45);
            let strata_phase = wp.y * 8.5 + fbm(wp * 0.7) * 6.0;
            let strata = sin(strata_phase) * 0.5 + 0.5;
            wall = mix(pal.wall_a.rgb, pal.wall_b.rgb, smoothstep(0.28, 0.72, broad));
            wall *= 0.78 + 0.30 * strata;
            let crevice = smoothstep(0.44, 0.18, fbm(wp * 3.1 + vec3(5.0)));
            wall *= 1.0 - 0.48 * crevice;
            fleck = smoothstep(0.89, 0.96, vnoise(wp * 17.0));
            wall = mix(wall, pal.accent.rgb, fleck * 0.55 * (1.0 - floor_w));
            detail_grad += vec3(0.0, cos(strata_phase) * 0.8, 0.0) * (1.0 - floor_w);
        }
        if (floor_w > 0.0) {
            let rock_mix = fbm(wp * 1.5);
            let fine_grit = vnoise(wp * 16.0);
            ground = mix(pal.floor_a.rgb, pal.floor_b.rgb, rock_mix);
            // Subtle cool slate vs warm ochre earth patches so the cavern floor feels layered.
            ground *= mix(vec3(0.91, 0.93, 1.00), vec3(1.06, 0.98, 0.90), fbm(wp * 0.6 + vec3(5.0, 0.0, 2.0)));
            let loose = smoothstep(0.42, 0.66, fbm(wp * 0.9 + vec3(3.0, 0.0, 8.0)));
            let gravel = smoothstep(0.72, 0.86, vnoise(wp * 10.5)) * loose;
            ground = mix(ground, ground * 1.32 + vec3(0.025), gravel * 0.52);
            ground *= 0.90 + 0.18 * fine_grit;
            // Natural segmented rock fractures with tapered ends rather than closed loops.
            let crack_warp = fbm(wp * 1.9 + vec3(1.5, 0.0, 4.2)) * 0.04;
            let plates = abs(fbm(wp * vec3(1.15, 0.0, 1.15) + vec3(0.0, 2.0, 0.0)) - 0.5) + crack_warp * 0.35;
            let crack_seg = smoothstep(0.48, 0.74, vnoise(wp * 0.85 + vec3(4.0, 0.0, 13.0)));
            let crack = smoothstep(0.022, 0.003, plates) * (1.0 - loose) * crack_seg;
            ground *= 1.0 - 0.48 * crack;
            ground *= 0.84 + 0.32 * fbm(wp * 0.3 + vec3(11.0));
            moss = smoothstep(0.55, 0.68, fbm(wp * 0.8 + vec3(7.3, 1.1, 4.2)));
            let moss_hue = mix(pal.moss.rgb * 0.72, pal.moss.rgb * 1.25, vnoise(wp * 7.5));
            ground = mix(ground, moss_hue, moss);
            wet = smoothstep(0.6, 0.68, fbm(wp * 0.55 + vec3(31.0, 2.0, 9.0))) * (1.0 - moss);
            ground *= 1.0 - 0.38 * wet;
            detail_grad += vec3((fine_grit - 0.5) * 0.85 + gravel * 0.5, 0.0, (rock_mix - 0.5) * 0.85 + gravel * 0.5) * floor_w;
        }
    }
    }

    return SurfaceSample(
        mix(wall, ground, floor_w),
        fleck,
        moss,
        wet,
        detail_grad,
        roughness_override,
        reflectance_override,
    );
}

fn surface_height(mode: i32, wp: vec3<f32>, n: vec3<f32>, floor_w: f32) -> f32 {
    let face_u = select(wp.x, wp.z, abs(n.x) > 0.5);
    switch (mode) {
    case 1, 5, 15: {
        // Pixel-aligned with eval_surface(mode == 1): coursed stone blocks & flagstones.
        if (floor_w < 0.5) {
            let course_h = 0.25;
            let block_w = 0.50;
            let row = floor(wp.y / course_h);
            let stagger = (row - floor(row * 0.5) * 2.0) * (block_w * 0.5)
                + (hash(vec3(row, 4.1, 0.0)) - 0.5) * 0.08;
            let col = floor((face_u + stagger) / block_w);
            let fu = fract((face_u + stagger) / block_w);
            let fv = fract(wp.y / course_h);
            let wobble = (vnoise(wp * 14.0) - 0.5) * 0.025;
            let mortar = smoothstep(0.0, 0.055, fu + wobble) * smoothstep(0.0, 0.055, 1.0 - fu - wobble)
                * smoothstep(0.0, 0.085, fv + wobble) * smoothstep(0.0, 0.085, 1.0 - fv - wobble);
            let block_id = hash(vec3(col, row, floor(wp.x + wp.z) * 0.25 + 1.3));
            let chip = fbm(wp * 4.5 + vec3(block_id * 7.0, 1.3, 3.7));
            let block_h = mix(0.12, 0.94, pow(block_id, 0.85)) * (0.78 + 0.28 * chip);
            return mix(0.03, clamp(block_h, 0.08, 0.98), mortar);
        } else {
            let tile = 0.50;
            let tz = floor(wp.z / tile);
            let stagger = (tz - floor(tz * 0.5) * 2.0) * (tile * 0.5);
            let tx = floor((wp.x + stagger) / tile);
            let fx = fract((wp.x + stagger) / tile);
            let fz = fract(wp.z / tile);
            let wobble = (vnoise(wp * 13.0) - 0.5) * 0.02;
            let mortar = smoothstep(0.0, 0.055, fx + wobble) * smoothstep(0.0, 0.055, 1.0 - fx - wobble)
                * smoothstep(0.0, 0.055, fz + wobble) * smoothstep(0.0, 0.055, 1.0 - fz - wobble);
            let slab_id = hash(vec3(tx, 3.0, tz));
            let chip = fbm(wp * 4.2 + vec3(slab_id * 9.0, 0.0, 2.7));
            let slab_h = mix(0.10, 0.94, pow(slab_id, 0.88)) * (0.76 + 0.30 * chip);
            return mix(0.03, clamp(slab_h, 0.08, 0.98), mortar);
        }
    }
    case 6, 7, 14, 17: {
        // Pixel-aligned with eval_surface(mode == 6): monumental ashlar & cistern paving.
        if (floor_w < 0.5) {
            let course_h = 0.82;
            let block_w = 1.9;
            let course = (wp.y + 0.5) / course_h;
            let row = floor(course);
            let along = face_u / block_w + hash(vec3(row, 7.0, 0.0)) * 0.8;
            let coords = vec2(fract(along), fract(course));
            let edge = min(coords, vec2(1.0) - coords) * vec2(block_w, course_h);
            let mortar = smoothstep(0.006, 0.038, min(edge.x, edge.y));
            let block_id = hash(vec3(floor(along), row, 3.0));
            let chip = fbm(wp * 3.2 + vec3(block_id * 5.0, 2.1, 4.3));
            let block_h = mix(0.14, 0.94, block_id) * (0.76 + 0.30 * chip);
            return mix(0.04, clamp(block_h, 0.08, 0.98), mortar);
        } else {
            let paving = (wp.xz + vec2(0.5)) / vec2(1.45, 1.05);
            let lane = floor(paving.y);
            let along = paving.x + 0.5 * (lane - 2.0 * floor(lane / 2.0));
            let coord = fract(vec2(along, paving.y));
            let edges = min(coord, vec2(1.0) - coord) * vec2(1.45, 1.05);
            let mortar = smoothstep(0.005, 0.035, min(edges.x, edges.y));
            let slab_id = hash(vec3(floor(along), lane, 13.0));
            let chip = fbm(wp * 3.4 + vec3(slab_id * 6.0, 0.0, 1.9));
            let slab_h = mix(0.12, 0.94, slab_id) * (0.76 + 0.30 * chip);
            return mix(0.04, clamp(slab_h, 0.08, 0.98), mortar);
        }
    }
    case 2: {
        // Pixel-aligned with eval_surface(mode == 2): staggered timber planks & floorboards.
        if (floor_w < 0.5) {
            let plank_h = 0.25;
            let plank_len = 1.25;
            let row = floor(wp.y / plank_h);
            let offset = hash(vec3(row, 1.7, 3.1)) * plank_len;
            let col = floor((face_u + offset) / plank_len);
            let fu = fract((face_u + offset) / plank_len);
            let fv = fract(wp.y / plank_h);
            let seam = smoothstep(0.0, 0.075, fv) * smoothstep(0.0, 0.075, 1.0 - fv)
                * smoothstep(0.0, 0.024, fu) * smoothstep(0.0, 0.024, 1.0 - fu);
            let plank_id = hash(vec3(col, row, 7.3));
            let splinter = fbm(vec3(face_u * 1.4, wp.y * 5.2, plank_id * 5.0));
            let board_h = mix(0.14, 0.93, plank_id) * (0.72 + 0.36 * splinter);
            return mix(0.04, clamp(board_h, 0.08, 0.97), seam);
        } else {
            let plank_w = 0.25;
            let plank_len = 1.40;
            let board = floor(wp.z / plank_w);
            let offset = hash(vec3(board, 5.1, 2.3)) * plank_len;
            let col = floor((wp.x + offset) / plank_len);
            let fx = fract((wp.x + offset) / plank_len);
            let fz = fract(wp.z / plank_w);
            let seam = smoothstep(0.0, 0.07, fz) * smoothstep(0.0, 0.07, 1.0 - fz)
                * smoothstep(0.0, 0.024, fx) * smoothstep(0.0, 0.024, 1.0 - fx);
            let board_id = hash(vec3(col, 2.0, board));
            let splinter = fbm(vec3(wp.x * 1.3, board_id * 5.0, wp.z * 5.2));
            let board_h = mix(0.14, 0.93, board_id) * (0.72 + 0.36 * splinter);
            return mix(0.04, clamp(board_h, 0.08, 0.97), seam);
        }
    }
    case 11: {
        // Riveted iron plating: crisp plate seams & raised rivets.
        let pu = select(face_u * 1.15, wp.x * 1.15, floor_w > 0.5);
        let pv = select(wp.y * 1.65, wp.z * 1.15, floor_w > 0.5);
        let fu = fract(pu);
        let fv = fract(pv);
        let seam = smoothstep(0.0, 0.05, fu) * smoothstep(1.0, 0.95, fu)
            * smoothstep(0.0, 0.06, fv) * smoothstep(1.0, 0.94, fv);
        let plate_id = hash(vec3(floor(pu), floor(pv), 11.0));
        let wear = fbm(wp * 3.0 + vec3(plate_id * 4.0, 1.0, 2.0));
        return mix(0.06, clamp(mix(0.32, 0.90, plate_id) * (0.82 + 0.24 * wear), 0.12, 0.96), seam);
    }
    case 9: {
        // Wind-rippled sandstone dunes & stratified desert rock.
        let ripple = sin(wp.x * 8.5 + wp.z * 4.5 + fbm(wp * 1.8) * 4.2) * 0.5 + 0.5;
        let drift = fbm(wp * 0.95 + vec3(4.2, 1.1, 7.8));
        return clamp(0.16 + 0.64 * drift + 0.20 * ripple, 0.05, 0.98);
    }
    case 16: {
        // Fungal mycelium: creeping organic tendrils and bulbous spore clusters.
        let net = 1.0 - smoothstep(0.0, 0.09, abs(fbm(wp * 2.1 + vec3(6.3, 2.7, 11.4)) - 0.5));
        let mound = fbm(wp * 1.2 + vec3(3.1, 1.4, 7.9));
        return clamp(0.14 + 0.56 * mound + 0.30 * net, 0.05, 0.98);
    }
    case 13: {
        // Packed earth/dirt: soft organic mounding with clod texture.
        let mound = fbm(wp * 1.15 + vec3(2.3, 0.7, 5.1));
        let clod = vnoise(wp * 7.0);
        return clamp(0.16 + 0.70 * mound + 0.14 * clod, 0.05, 0.98);
    }
    case 8: {
        // Ice: crystalline crust ridges and frost wedges.
        let crust = pow(fbm(wp * 1.65 + vec3(4.1, 2.2, 8.3)), 1.20);
        let facet = vnoise(wp * 9.5);
        return clamp(0.14 + 0.72 * crust + 0.16 * facet, 0.05, 0.98);
    }
    default: {}
    }
    // Natural rock (basalt, limestone, granite, sculpted): stratified ridge height.
    let strata = fbm(vec3(wp.x * 1.05, wp.y * 2.1, wp.z * 1.05) + vec3(1.7, 3.1, 6.2));
    let grit = vnoise(wp * 7.5);
    return clamp(0.16 + 0.68 * strata + 0.16 * grit, 0.05, 0.98);
}


@fragment
fn fragment(
    in: VertexOutput,
    @builtin(front_facing) is_front: bool,
) -> FragmentOutput {
    var pbr_input = pbr_input_from_standard_material(in, is_front);
    let wp = in.world_position.xyz;
    let n = normalize(in.world_normal);

    discard_cutaway(in);

    let floor_w = smoothstep(0.55, 0.85, n.y);
    let mode = i32(round(cave.light.w));
    // Low-frequency macro room variation so large chambers shift naturally
    // between damper/more eroded zones and drier/cleaner areas.
    let macro_var = fbm(wp * 0.18 + vec3(3.7, 0.4, 9.1));
    // Most rock is pure wall or pure floor; each is shaded only where it shows.
    let pal_a = SurfacePalette(
        cave.wall_a,
        cave.wall_b,
        cave.floor_a,
        cave.floor_b,
        cave.moss,
        cave.accent,
    );
    var active_moss_pal = cave.moss;
    var active_accent_pal = cave.accent;
    var pass_count = 1;
    var first_mode = mode;
    var first_pal = pal_a;
    var mix_w = 0.0;
    var cell_h = 0.5;
    var mode_b = mode;
    var pal_b = pal_a;
#ifdef VERTEX_UVS_B
    if (cave.mix_meta.x >= 0.0) {
        mix_w = clamp(in.uv_b.x, 0.0, 1.0);
        cell_h = clamp(in.uv_b.y, 0.0, 1.0);
        if (mix_w > 0.001) {
            mode_b = i32(round(cave.mix_meta.x));
            pal_b = SurfacePalette(
                cave.wall_a2,
                cave.wall_b2,
                cave.floor_a2,
                cave.floor_b2,
                cave.moss2,
                cave.accent2,
            );
            if (mix_w >= 0.999) {
                first_mode = mode_b;
                first_pal = pal_b;
                active_moss_pal = cave.moss2;
                active_accent_pal = cave.accent2;
            } else {
                pass_count = 2;
            }
        }
    }
#endif
    // Keep a single call site to eval_surface / surface_height inside a
    // runtime-bounded 1-or-2-pass loop so DXC does not duplicate the 18-biome
    // shader body into two giant inlined copies.
    var sample = SurfaceSample(vec3(0.0), 0.0, 0.0, 0.0, vec3(0.0), -1.0, -1.0);
    var sample_b = SurfaceSample(vec3(0.0), 0.0, 0.0, 0.0, vec3(0.0), -1.0, -1.0);
    var h_a = 0.5;
    var h_b = 0.5;
    for (var pass_i: i32 = 0; pass_i < pass_count; pass_i = pass_i + 1) {
        var cur_mode = first_mode;
        var cur_pal = first_pal;
        if (pass_i > 0) {
            cur_mode = mode_b;
            cur_pal = pal_b;
        }
        let cur_sample = eval_surface(cur_mode, cur_pal, wp, n, floor_w, macro_var);
        var cur_h = 0.5;
        if (pass_count > 1) {
            cur_h = surface_height(cur_mode, wp, n, floor_w);
        }
        if (pass_i == 0) {
            sample = cur_sample;
            h_a = cur_h;
        } else {
            sample_b = cur_sample;
            h_b = cur_h;
        }
    }
#ifdef VERTEX_UVS_B
    if (pass_count > 1) {
        let style_code = i32(round(cave.mix_meta.y));
        let overburden_is_b = cave.mix_meta.z > 0.0;
        let over_w = select(1.0 - mix_w, mix_w, overburden_is_b);
        let base_h = select(h_b, h_a, overburden_is_b);
        let over_h = select(h_a, h_b, overburden_is_b);
        var grav_bias = 0.0;
        // Continuous multi-cell elevation above the local floor level.
        let wall_elev = clamp((wp.y - cave.player.w) * 0.5, 0.0, 1.0);
        if (style_code == 0 || style_code == 3) {
            // Ruined / Layered: dirt or sand piles deeper at the wall foot and thins higher up.
            grav_bias = ((0.45 - wall_elev) * 0.34 + (0.5 - cell_h) * 0.10) * (1.0 - floor_w);
        } else if (style_code == 1) {
            // Encrusted: centered crevice attraction so low weights trace cracks/seams
            // while high weights still let proud rock ridges poke through.
            grav_bias = (0.45 - wall_elev) * 0.14 * (1.0 - floor_w) + (0.5 - base_h) * 0.34;
        } else if (style_code == 2) {
            // Veined: angled geological dikes and mineral strata interlacing both rocks.
            let dike = fbm(vec3(wp.x * 0.65 + wp.y * 0.55, wp.y * 2.1, wp.z * 0.65 - wp.y * 0.45));
            grav_bias = (dike - 0.5) * 0.56;
        }
        // Map over_w (0..1) into height offset so 0 -> pure base, 1 -> pure overburden.
        let over_bias = (over_w * 2.0 - 1.0) * 0.88 + grav_bias;
        let diff = (over_h + over_bias) - base_h;
        let edge = select(0.062, 0.036, style_code == 0);
        let over_mask = smoothstep(-edge, edge, diff);
        let b_mask = select(1.0 - over_mask, over_mask, overburden_is_b);
        // Contact rim: darkened dust/AO crease & subtle bevel kick where overburden meets stone/rock.
        let rim = smoothstep(edge * 3.2, 0.0, abs(diff)) * (1.0 - abs(2.0 * over_mask - 1.0));
        let rim_dark = 1.0 - 0.30 * rim;
        sample.color = mix(sample.color, sample_b.color, b_mask) * rim_dark;
        sample.fleck = mix(sample.fleck, sample_b.fleck, b_mask);
        sample.moss = mix(sample.moss, sample_b.moss, b_mask);
        sample.wet = mix(sample.wet, sample_b.wet, b_mask);
        sample.detail_grad = mix(sample.detail_grad, sample_b.detail_grad, b_mask)
            + vec3(0.18 * rim, 0.58 * rim, 0.18 * rim);
        let ra = select(0.88, sample.roughness_override, sample.roughness_override >= 0.0);
        let rb = select(0.88, sample_b.roughness_override, sample_b.roughness_override >= 0.0);
        sample.roughness_override = mix(ra, rb, b_mask);
        let fa = select(0.30, sample.reflectance_override, sample.reflectance_override >= 0.0);
        let fb = select(0.30, sample_b.reflectance_override, sample_b.reflectance_override >= 0.0);
        sample.reflectance_override = mix(fa, fb, b_mask);
        active_moss_pal = mix(cave.moss, cave.moss2, b_mask);
        active_accent_pal = mix(cave.accent, cave.accent2, b_mask);
    }
#endif
    var color = sample.color;
    var fleck = sample.fleck;
    var moss = sample.moss;
    var wet = sample.wet;
    var detail_grad = sample.detail_grad;
    var roughness_override = sample.roughness_override;
    var reflectance_override = sample.reflectance_override;
    // Per-cell ground-contact occlusion at wall-floor junctions so pits,
    // balconies, and multi-level rooms ground cleanly independent of player elevation.
    let local_floor_y = floor(wp.y + 0.5) - 0.5;
    let ground_contact = smoothstep(local_floor_y + 0.36, local_floor_y - 0.04, wp.y) * (1.0 - floor_w);
    color *= 1.0 - 0.18 * ground_contact;
#ifdef VERTEX_UVS_A
    let cap_tag = in.uv.x - floor(in.uv.x + 0.015625);
    let inferred_tag = in.uv.y - floor(in.uv.y + 0.015625);
    let is_cap = cave.cut_origin.w >= 0 && cap_tag > 0.125 && cap_tag < 0.375;
    let is_inferred = cap_tag <= 0.125 && inferred_tag > 0.375;
    if (is_cap || is_inferred) {
        // Sliced cutaway caps and unobserved/inferred exterior skirts (e.g. the
        // vertical drop-off below a floor slab) render as neutral solid
        // cross-section rock rather than decorated interior walls.
        let cap_strata = fbm(wp * 2.4 + vec3(3.1, 0.0, 5.7));
        let cap_grain = vnoise(wp * 11.0);
        color = mix(cave.wall_a.rgb, cave.wall_b.rgb, cap_strata) * (0.36 + 0.16 * cap_grain);
        wet = 0.0;
        moss = 0.0;
        fleck = 0.0;
        detail_grad = vec3((cap_grain - 0.5) * 0.45, 0.0, (cap_strata - 0.5) * 0.45);
        roughness_override = 0.90;
        reflectance_override = 0.28;
    }
#endif
    let haze_strength = select(cave.wall_a.w, max(cave.wall_a.w, 0.45), mode == 5);
    if (haze_strength > 0.01) {
        // Orthogonal mist overlay softens outlines without erasing underlying material identity.
        let wisp = fbm(wp * 0.9 + vec3(3.0, 1.5, 6.0));
        let mist = haze_strength * (0.55 + 0.35 * smoothstep(cave.player.w, cave.player.w + 1.6, wp.y) + 0.18 * wisp);
        color = mix(color, vec3(0.58, 0.62, 0.69), clamp(mist, 0.0, 0.58));
    }
    // Tops of walls cut off above the body read as matte biome-harmonized dark cross-sections.
    let cut_top = floor_w * smoothstep(cave.player.w + 1.5, cave.player.w + 1.7, wp.y);
    let cap_dark = mix(vec3(0.022, 0.021, 0.028), cave.wall_a.rgb * 0.14, 0.45);
    color = mix(color, cap_dark, cut_top);
    detail_grad *= 1.0 - cut_top;
    wet *= 1.0 - cut_top;
    if (cut_top > 0.01) {
        roughness_override = select(
            mix(0.88, 0.95, cut_top),
            mix(roughness_override, 0.95, cut_top),
            roughness_override >= 0.0,
        );
        reflectance_override = select(
            mix(0.30, 0.20, cut_top),
            mix(reflectance_override, 0.20, cut_top),
            reflectance_override >= 0.0,
        );
    }

    // RGB is geometric occlusion; alpha separately encodes the chart state:
    // 0 remembered, 0.5 perceived without light, 1 physically illuminated.
    let coverage = pbr_input.material.base_color.a;
    let lit = select(0.0, 1.0, coverage > 0.75);
    let shade = pbr_input.material.base_color.rgb;
    pbr_input.material.base_color = vec4(color * shade, 1.0);
    // Let chalk, dressed stone, waxed timber and cooled basalt respond differently
    // to the same lamp. Wet patches still use the cave's existing specular response.
    let base_dry = select(0.88, pbr_input.material.perceptual_roughness,
                          mode == 3 || mode == 4 || mode >= 6);
    let dry_roughness = clamp(
        select(base_dry, roughness_override, roughness_override >= 0.0) + cave.floor_a.w,
        0.14,
        0.98,
    );
    pbr_input.material.perceptual_roughness = mix(dry_roughness, 0.20, wet * floor_w);
    let base_refl = select(0.3, reflectance_override, reflectance_override >= 0.0);
    pbr_input.material.reflectance = vec3(mix(base_refl, 0.62, wet * floor_w));
    let glow = active_moss_pal.rgb * active_moss_pal.w * moss * floor_w
        + active_accent_pal.rgb * fleck * 0.25 * (1.0 - floor_w);
    // Maintain a subtle luminance floor so dark biomes (Basalt, Metal, Threshold)
    // stay readable in shadow without crushing into pure black.
    let legible_color = max(color, vec3(0.055));
    let room = legible_color * shade * mix(vec3(0.64, 0.76, 0.95), vec3(1.0, 0.9, 0.78), lit) * cave.light.x;
    pbr_input.material.emissive = vec4((glow * shade * lit + room) * (1.0 - cut_top), 1.0);

    if (coverage < 0.25) {
        // Map memory has texture and shape, but cannot pick up a moving
        // torch, cast a colorful reflection or masquerade as current sight.
        // Floor the luminance so dark biomes remain clearly legible in memory.
        let gray = max(dot(color * shade, vec3(0.2126, 0.7152, 0.0722)), 0.24);
        let value = gray * (0.20 + 0.20 * floor_w);
        var remembered: FragmentOutput;
        remembered.color = main_pass_post_lighting_processing(pbr_input, vec4(vec3(value), 1.0));
        return remembered;
    }

    // Bump the facets with fine grain plus biome-specific structural detail
    // (mortar bevels, plank seams, ropy lava ridges, flowstone flutes) so
    // torchlight rakes convincingly across every surface.
    var grad = vec3(0.0);
    if (baked_noise()) {
        // The baked slope is per unit of noise; the grain is four times finer.
        let slope = textureSampleLevel(cave_sums, cave_noise_sampler, wp * 0.25, 0.0).gba;
        grad = (slope * 2.0 - 1.0) * 12.0;
    } else if (lit > 0.5 && length(wp - cave.camera.xyz) <= 14.0) {
        let e = 0.03;
        let h0 = fbm(wp * 4.0);
        grad = vec3(fbm((wp + vec3(e, 0.0, 0.0)) * 4.0) - h0,
                    fbm((wp + vec3(0.0, e, 0.0)) * 4.0) - h0,
                    fbm((wp + vec3(0.0, 0.0, e)) * 4.0) - h0) / e;
    }
    let bump_scale = select(mix(0.05, 0.03, floor_w), 0.016,
                            mode == 1 || mode == 2 || mode == 5 || mode == 6 || mode == 7 || mode == 10 || mode == 11);
    let combined_grad = grad * bump_scale + detail_grad * 0.14;
    let tangent_grad = combined_grad - pbr_input.N * dot(combined_grad, pbr_input.N);
    pbr_input.N = normalize(pbr_input.N - tangent_grad);

    pbr_input.material.base_color = alpha_discard(pbr_input.material, pbr_input.material.base_color);
    var out: FragmentOutput;
    if (cave.light.z > 0.5) {
        out.color = diffuse_lighting(pbr_input);
    } else {
        out.color = apply_pbr_lighting(pbr_input);
    }
    if (lit < 0.5) {
        // A disclosed dark cell should read close to torchlight at play
        // distance. This is camera fill, not another in-world light source.
        out.color = vec4(out.color.rgb * vec3(1.05, 1.12, 1.20), out.color.a);
    }
    out.color = main_pass_post_lighting_processing(pbr_input, out.color);
    return out;
}
#endif
