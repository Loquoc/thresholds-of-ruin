// Cave rock: stratified slate walls with mineral flecks; umber floors with
// gravel, damp patches and faintly glowing moss. Known rock that obscures the
// character's view is drawn as a capped cross section.
@if(PREPASS_PIPELINE)
import bevy_pbr::prepass::io::VertexOutput;
@if(PREPASS_PIPELINE && !CAVE_SHADOW_PASS)
import bevy_pbr::prepass::io::FragmentOutput;
@if(PREPASS_PIPELINE && !CAVE_SHADOW_PASS && MOTION_VECTOR_PREPASS)
import bevy_pbr::render::pbr_prepass_functions::calculate_motion_vector;

@if(!PREPASS_PIPELINE && !CAVE_PAINT)
import bevy_pbr::render::{
    pbr_fragment::pbr_input_from_standard_material,
    pbr_functions::{alpha_discard, main_pass_post_lighting_processing},
    forward_io::{VertexOutput, FragmentOutput},
    mesh_view_bindings as view_bindings,
};
@if(!PREPASS_PIPELINE && !CAVE_DIFFUSE && !CAVE_PAINT)
import bevy_pbr::render::pbr_functions::apply_pbr_lighting;
@if(!PREPASS_PIPELINE && CAVE_DIFFUSE && !CAVE_PAINT)
import bevy_pbr::render::{
    clustered_forward as clustering,
    shadows,
    pbr_types::PbrInput,
};
@if(!PREPASS_PIPELINE && CAVE_PAINTED)
import tor_client_3d::lamps::lamplight;
@if(!PREPASS_PIPELINE && CAVE_PAINTED)
import bevy_pbr::render::{
    fog::linear_fog,
    forward_io::{Vertex, decompress_vertex},
    mesh_functions,
    pbr_types::pbr_input_new,
    view_transformations::position_world_to_clip,
};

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
    echo: vec4<f32>,
}

@group(constants::MATERIAL_BIND_GROUP) @binding(100) var<uniform> cave: CaveParams;
// CaveShaderKey selects the profile once for the entire forward pipeline.
// Lattice values of `hash`, one texel per cell, repeating every 32 cells.
@if(CAVE_BAKED_NOISE)
@group(constants::MATERIAL_BIND_GROUP) @binding(101) var cave_lattice: texture_3d<f32>;
@if(CAVE_BAKED_NOISE)
@group(constants::MATERIAL_BIND_GROUP) @binding(102) var cave_noise_sampler: sampler;
// r: four octaves of noise repeating every 16 units; gba: its slope / 3.
@if(CAVE_BAKED_NOISE)
@group(constants::MATERIAL_BIND_GROUP) @binding(103) var cave_sums: texture_3d<f32>;

// Only the diffuse baked path trades the nine-site search for a
// filtered gap. Other stone recipes still need their exact site or tint.
@if(CAVE_BAKED_NOISE && CAVE_DIFFUSE)
@group(constants::MATERIAL_BIND_GROUP) @binding(104) var stone_gaps: texture_2d<f32>;

@if(CAVE_BAKED_NOISE && CAVE_DIFFUSE)
fn bedrock_gap(p: vec2<f32>) -> f32 {
    return textureSampleLevel(stone_gaps, cave_noise_sampler, p / 8.0, 0.0).r * 0.125;
}

@if(!CAVE_BAKED_NOISE || !CAVE_DIFFUSE)
fn bedrock_gap(p: vec2<f32>) -> f32 {
    return stone_cells(p).y;
}

// Each face's finished color, and its bumped normal with how much it glows.
@if(CAVE_PAINTED)
@group(constants::MATERIAL_BIND_GROUP) @binding(105) var rock_paint: texture_2d<f32>;
@if(CAVE_PAINTED)
@group(constants::MATERIAL_BIND_GROUP) @binding(106) var rock_paint_sampler: sampler;
@if(CAVE_PAINTED)
@group(constants::MATERIAL_BIND_GROUP) @binding(107) var rock_relief: texture_2d<f32>;

fn hash(p: vec3<f32>) -> f32 {
    var q = fract(p * 0.3183099 + vec3<f32>(0.71, 0.113, 0.419));
    q = q * 17.0;
    return fract(q.x * q.y * q.z * (q.x + q.y + q.z));
}

struct StoneCell {
    distances_and_tint: vec3<f32>,
    offset: vec2<f32>,
}

// Offset from the nearest jittered site also gives each crystal cavity its center.
fn nearest_stone(p: vec2<f32>) -> StoneCell {
    let base = floor(p);
    // Rank squared distances. Only the winning pair needs square roots,
    // and only the closest site supplies the tint and cavity center.
    // The two jitter hashes share the same x and y. Only z differs.
    let qz = fract(vec2<f32>(2.0, 5.0) * 0.3183099 + 0.419) * 17.0;
    var nearest_sq = 64.0;
    var next_sq = 64.0;
    var closest = base;
    var offset = vec2(0.0);
    for (var y = -1; y <= 1; y++) {
        for (var x = -1; x <= 1; x++) {
            let cell = base + vec2<f32>(f32(x), f32(y));
            let q = fract(cell * 0.3183099 + vec2(0.71, 0.113)) * 17.0;
            let jitter = fract(q.x * q.y * qz * (q.x + q.y + qz));
            let site = cell + 0.14 + 0.72 * jitter;
            let delta = p - site;
            let d2 = dot(delta, delta);
            let closer = d2 < nearest_sq;
            closest = select(closest, cell, closer);
            offset = select(offset, delta, closer);
            next_sq = min(next_sq, max(nearest_sq, d2));
            nearest_sq = min(nearest_sq, d2);
        }
    }
    let nearest = sqrt(nearest_sq);
    let gap = sqrt(next_sq) - nearest;
    return StoneCell(vec3(nearest, gap, hash(vec3(closest, 9.0))), offset);
}

fn stone_cells(p: vec2<f32>) -> vec3<f32> {
    return nearest_stone(p).distances_and_tint;
}

@if(CAVE_BAKED_NOISE)
fn vnoise(p: vec3<f32>) -> f32 {
    let i = floor(p);
    let f = fract(p);
    let u = f * f * (3.0 - 2.0 * f);
    // One filtered read between lattice texels equals the eight-corner mix.
    return textureSampleLevel(cave_lattice, cave_noise_sampler, (i + u + vec3(0.5)) / 32.0, 0.0).r;
}

@if(CAVE_BAKED_NOISE)
fn fbm(p: vec3<f32>) -> f32 {
    return textureSampleLevel(cave_sums, cave_noise_sampler, p / 16.0, 0.0).r;
}
@if(!CAVE_BAKED_NOISE)
fn vnoise(p: vec3<f32>) -> f32 {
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

@if(!CAVE_BAKED_NOISE)
fn fbm(p: vec3<f32>) -> f32 {
    // Runtime-opaque trip count (always 4 since camera.w >= 0) keeps DXC from
    // unrolling 4 octaves x 8 hashes at every fbm call site in the terrain shader.
    let octaves = select(4, 1, cave.camera.w < -1.0);
    var sum = 0.0;
    var amp = 0.5;
    var q = p;
    for (var i: i32 = 0; i < octaves; i = i + 1) {
        sum += amp * vnoise(q);
        q = q * 2.07 + vec3(13.7, 7.1, 3.3);
        amp *= 0.5;
    }
    return sum;
}

// Keep the projected grain continuous across sloping floors. Offset
// successive levels so deposits do not line up down a shaft.
@if(CAVE_BAKED_NOISE && CAVE_DIFFUSE)
fn floor_grain(wp: vec3<f32>) -> vec3<f32> {
    let uv = (wp.xz + wp.y * vec2(0.37, -0.61)) / 8.0;
    return textureSampleLevel(stone_gaps, cave_noise_sampler, uv, 0.0).gba;
}

@if(!CAVE_BAKED_NOISE || !CAVE_DIFFUSE)
fn floor_grain(wp: vec3<f32>) -> vec3<f32> {
    return vec3(vnoise(wp * 16.0), vnoise(wp * 10.5), vnoise(wp * 7.5));
}

// Rock mix, ochre tint and broad shading. Pair filtered octaves
// in separate channels, leaving the 3D moisture and seam fields intact.
@if(CAVE_BAKED_NOISE && CAVE_DIFFUSE)
fn floor_color_fields(wp: vec3<f32>) -> vec3<f32> {
    let uv = (wp.xz + wp.y * vec2(-0.43, 0.27)) / 80.0;
    let mid = textureSampleLevel(stone_gaps, cave_noise_sampler, uv, 0.0).gba;
    let broad = textureSampleLevel(stone_gaps, cave_noise_sampler, uv * 0.5 + vec2(0.31, 0.57), 0.0).gba;
    // Approximate the four-octave mean of 0.469 and its contrast.
    return 0.07 + 0.54 * vec3(mid.x, broad.y, broad.z) + 0.26 * vec3(mid.y, mid.z, broad.x);
}

@if(!CAVE_BAKED_NOISE || !CAVE_DIFFUSE)
fn floor_color_fields(wp: vec3<f32>) -> vec3<f32> {
    return vec3(fbm(wp * 1.5), fbm(wp * 0.6 + vec3(5.0, 0.0, 2.0)), fbm(wp * 0.3 + vec3(11.0)));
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

@if(!CAVE_PAINT)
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
    @if(VERTEX_UVS_A) {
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
    }
}

@if(PREPASS_PIPELINE && CAVE_SHADOW_PASS && UNCLIPPED_DEPTH_ORTHO_EMULATION)
@fragment
fn fragment(in: VertexOutput) -> @builtin(frag_depth) f32 {
    discard_cutaway(in);
    return in.unclipped_depth;
}

@if(PREPASS_PIPELINE && CAVE_SHADOW_PASS && !UNCLIPPED_DEPTH_ORTHO_EMULATION)
@fragment
fn fragment(in: VertexOutput) {
    discard_cutaway(in);
}

@if(PREPASS_PIPELINE && !CAVE_SHADOW_PASS)
@fragment
fn fragment(
    in: VertexOutput,
    @builtin(front_facing) is_front: bool,
) -> FragmentOutput {
    var out: FragmentOutput;
    discard_cutaway(in);
    @if(NORMAL_PREPASS)
    out.normal = vec4(normalize(in.world_normal) * 0.5 + vec3(0.5), 1.0);
    @if(MOTION_VECTOR_PREPASS)
    out.motion_vector = calculate_motion_vector(in.world_position, in.previous_world_position);
    @if(UNCLIPPED_DEPTH_ORTHO_EMULATION)
    out.frag_depth = in.unclipped_depth;
    return out;
}

@if(!PREPASS_PIPELINE && CAVE_DIFFUSE && !CAVE_PAINT)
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
    let cluster = clustering::view_fragment_cluster_index(in.frag_coord.xy, view_z, in.is_orthographic);
    var ranges = clustering::unpack_clusterable_object_index_ranges(cluster);
    for (var i: u32 = ranges.first_point_light_index_offset;
            i < ranges.first_spot_light_index_offset;
            i = i + 1u) {
        let id = clustering::get_clusterable_object_id(i);
        let to_light = view_bindings::clustered_lights.data[id].position_radius.xyz - P;
        let colour = view_bindings::clustered_lights.data[id].color_inverse_square_range;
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
            facing *= shadows::fetch_directional_shadow(i, in.world_position, in.world_normal, view_z, in.frag_coord.xy);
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
    contact_height: f32,
    exposed_root: f32,
    root_slope: vec3<f32>,
}

// Latewood lines curve around a knot instead of crossing it. A sparse group
// of boards exposes the darker heart; most retain a quieter straight grain.
fn timber_figure(uv: vec2<f32>, board: vec3<f32>, warp: f32) -> vec2<f32> {
    let center = vec2(0.15 + 0.70 * hash(board + vec3(5.0, 2.0, 0.0)),
        0.14 + 0.72 * hash(board + vec3(2.0, 9.0, 0.0)));
    let knots = smoothstep(0.74, 0.91, hash(board + vec3(13.0, 0.0, 0.0)));
    let along = (uv.x - center.x) * 2.30;
    let across = (uv.y - center.y) * 1.12 + along * (warp - 0.5) * 0.32;
    let radius = length(vec2(along, across));
    let near = 1.0 - smoothstep(0.13, 0.83, radius);
    let sweep = across / (0.18 + radius) * near * 0.34 * knots;
    let waviness = 0.085 * sin(uv.x * 4.9 + board.z) + (warp - 0.5) * 0.19;
    let phase = (uv.y + waviness + sweep) * (21.0 + 6.0 * center.x) + 0.78 * sin(uv.x * 3.3 + board.x);
    let variation = 0.48 + 0.52 * hash(board + vec3(11.7, 2.4, 3.6));
    let latewood = smoothstep(0.36, 0.94, sin(phase)) * variation;
    let heart = knots * (1.0 - smoothstep(0.021, 0.100, radius)) * (0.85 + 0.15 * warp);
    return vec2(latewood, heart);
}

// Derivative of a rounded bark ridge. The crown and buried edge are level.
fn root_shoulder(offset: f32, radius: f32) -> f32 {
    let t = clamp(abs(offset) / max(radius, 0.0001), 0.0, 1.0);
    return -sign(offset) * 6.0 * t * (1.0 - t);
}

// Ambient contact in the narrow hollow where bark meets soil or masonry.
fn root_contact(distance_ratio: f32) -> f32 {
    return smoothstep(0.42, 0.92, distance_ratio) * (1.0 - smoothstep(0.92, 1.83, distance_ratio));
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
    var contact_height = -1.0;
    var exposed_root = 0.0;
    var root_slope = vec3(0.0);

    switch (mode) {
    @if(!CAVE_SCULPTED_ONLY)
    case 18: {
        // Dark flowing thread, a pale gravel bar and an undercut high-water shelf.
        let meander = sin(wp.z * 0.87 + sin(wp.z * 0.31)) * 0.82;
        let bank = abs(sin(wp.x * 0.60 + meander)) + (macro_var - 0.5) * 0.21;
        let pool = 1.0 - smoothstep(0.26, 0.56, bank);
        let eddy = fbm(wp * vec3(0.93, 1.0, 1.35));
        let grain_bar = smoothstep(0.29, 0.65, eddy);
        let abrasion = vnoise(wp * vec3(14.0, 2.0, 11.0));
        let pebble = stone_cells(wp.xz * vec2(5.7, 9.6) + vec2(eddy * 1.65, meander * 0.58 + abrasion * 0.29));
        let pebble_radius = 0.09 + 0.35 * pebble.z;
        let cobble = (1.0 - smoothstep(pebble_radius * 0.60, pebble_radius, pebble.x))
            * grain_bar * smoothstep(0.16, 0.48, pebble.z);
        let silt = mix(vec3(0.12, 0.135, 0.125), pal.floor_b.rgb, 0.24 + 0.49 * eddy);
        // Coarse stones gather in lenticular bars at the shoulder of the
        // channel. Bare reaches retain a smoother blue-grey silt apron.
        let shoal = smoothstep(0.26,0.51,bank) * (1.0-smoothstep(0.73,1.04,bank))
            * smoothstep(0.30,0.63,eddy);
        let grains = cobble * (0.17 + 0.83*shoal);
        let scoured = silt*(0.72+0.30*eddy) + vec3(0.046,0.043,0.028)*shoal;
        let worn_stone = mix(vec3(0.10,0.135,0.13),vec3(0.36,0.35,0.29),abrasion*0.51+pebble.z*0.43);
        let bar = mix(scoured, worn_stone*(0.77+0.31*(1.0-smoothstep(0.028,pebble_radius,pebble.x))),grains);
        let phase = wp.z * 21.0 + wp.x * 2.7 + eddy * 8.1 + meander * 3.4;
        let crest = pow(0.5 + 0.5 * sin(phase), 13.0)
            * smoothstep(0.39, 0.60, vnoise(wp * vec3(4.1, 1.0, 2.7)));
        let stream = mix(vec3(0.025, 0.105, 0.13), vec3(0.072, 0.20, 0.19), eddy);
        ground = mix(bar, stream + crest * (0.86 - pool * 0.59) * vec3(0.18, 0.25, 0.23), pool);
        let u = select(wp.x,wp.z,abs(n.x)>0.5);
        let scour = fbm(vec3(u*1.15,wp.y*0.74,9.4));
        let level = fract(wp.y*0.74 + macro_var*0.32 + scour*0.33 + 0.08*sin(u*2.6));
        wall = mix(pal.wall_b.rgb * 0.63, pal.wall_a.rgb, smoothstep(0.20, 0.44, level));
        let dark_lip = (1.0-smoothstep(0.022,0.10,abs(level-0.28))) * smoothstep(0.31,0.63,scour);
        let waterline = (1.0-smoothstep(0.008,0.044,abs(level-0.405))) * smoothstep(0.29,0.63,scour);
        wall = wall * (1.0-0.29*dark_lip) + vec3(0.14,0.16,0.13)*waterline;
        let grain = vnoise(wp * 10.0);
        wall *= 0.74 + 0.50 * grain;
        ground *= 0.74 + 0.30 * grain + 0.15 * pool;
        detail_grad = vec3(pebble.z - 0.5, grain - 0.5, pebble.x - 0.5) * (1.0 - pool * floor_w);
        wet = pool * floor_w;
        roughness_override = mix(0.81, 0.16, wet);
        contact_height = mix(0.26 + 0.44 * (1.0 - level), 0.22 + 0.56 * pool + 0.10 * cobble, floor_w);
    }
    @if(!CAVE_SCULPTED_ONLY)
    case 19: {
        let u = select(wp.x, wp.z, abs(n.x) > 0.5);
        let rise = wp.y * 3.2 + 0.18 * macro_var;
        let course = floor(rise);
        let brick = u * 1.63 + hash(vec3(course, 4.0, 7.0)) + 0.09 * macro_var;
        let joints = min(min(fract(brick), 1.0 - fract(brick)), min(fract(rise), 1.0 - fract(rise)));
        let block = hash(vec3(floor(brick), course, 6.0));
        wall = mix(vec3(0.065, 0.055, 0.045), mix(pal.wall_a.rgb, pal.wall_b.rgb, block), smoothstep(0.017, 0.085, joints));
        let bark_grain = vnoise(wp * vec3(15.0, 5.0, 15.0));
        let winding = u * 1.05 + 0.35 * sin(wp.y * 2.1 + u * 1.4)
            + 0.45 * vnoise(vec3(u * 1.1, wp.y * 1.2, 3.1));
        let trunk = abs(fract(winding) - 0.5);
        let branch = abs(fract(winding + 0.40 * pow(abs(sin(wp.y * 1.6 + floor(winding))), 1.6)) - 0.5);
        let bark = min(trunk, branch * 2.7);
        let ridge = 1.0 - smoothstep(0.007, 0.044, bark);
        wall *= 1.0 - 0.32 * root_contact(bark / 0.054);
        wall = mix(wall, mix(vec3(0.095, 0.050, 0.027), vec3(0.33, 0.20, 0.095), ridge * (0.55 + 0.45 * macro_var)), 0.78 * (1.0 - smoothstep(0.030, 0.054, bark)));
        let moss_patch = smoothstep(0.48, 0.70, fbm(wp * 1.5));
        let loam = vnoise(wp * vec3(20.0, 1.0, 14.0));
        // Each root crown sends runners into the surrounding loam. Their
        // directions change between trees; the bark rolls back into the soil.
        let crown = nearest_stone(wp.xz*0.56 + vec2(0.17,0.27));
        let seed = crown.distances_and_tint.z;
        let angle = seed*6.2831853;
        let axis = vec2(cos(angle),sin(angle));
        let t = dot(crown.offset,axis);
        let lateral = dot(crown.offset,vec2(-axis.y,axis.x));
        let curve = 0.070*sin(t*8.4+angle) + t*(seed-0.5)*0.24;
        let lane = lateral-curve;
        let fork_distance = lane + pow(max(t+0.13,0.0),1.3)*(0.52+0.42*seed);
        let twig_distance = lane - max(t-0.045,0.0)*(0.66-0.22*seed);
        let section = min(abs(lane),min(abs(fork_distance)*1.37,abs(twig_distance)*2.1));
        let width = (0.032 + 0.019*seed)*(1.0-smoothstep(-0.13,0.53,t)*0.75);
        let shoulder = smoothstep(-0.47,-0.23,t)*(1.0-smoothstep(0.30,0.52,t));
        let emerge = shoulder*smoothstep(0.012,0.13,crown.distances_and_tint.y)
            * (0.65+0.35*macro_var);
        let main_root = 1.0-smoothstep(0.002,width,section);
        let bank = (1.0-smoothstep(width*0.63,width+0.022,section))*emerge;
        let rootlet = main_root*emerge;
        // Loam shows through the broken paving around the thick end of a
        // runner. The pocket narrows into the root as it clears the slab.
        let socket = length(vec2((lane + 0.014 * (loam - 0.5)) / 0.12,
            (t + 0.23) / 0.18));
        let earth = (1.0-smoothstep(0.52,1.04,socket + 0.17*(bark_grain-0.5)))
            * smoothstep(0.008,0.075,crown.distances_and_tint.y);
        exposed_root = max(bank, earth) * floor_w;
        ground = mix(pal.floor_a.rgb*(0.48+0.49*loam),vec3(0.11,0.155,0.060)*(0.67+loam*0.56),moss_patch);
        ground = mix(ground,ground*0.48,bank);
        ground *= 1.0 - 0.38 * root_contact(section / width) * emerge;
        ground = mix(ground,mix(vec3(0.105,0.064,0.030),vec3(0.39,0.25,0.125),main_root*(0.58+0.40*loam)),rootlet);
        wall *= 0.78 + 0.34 * bark_grain;
        contact_height = mix(0.22 + 0.16 * block + 0.52 * ridge,
            0.23 + 0.28 * moss_patch + 0.36 * rootlet, floor_w);
        // Use the cross-section of the strand that supplied the bark color.
        // Its narrower forks taper in height along with their painted width.
        let wall_fork = branch * 2.7 < trunk;
        let limb_phase = wp.y * 1.6 + floor(winding);
        let limb = sin(limb_phase);
        let limb_offset = 0.40 * pow(abs(limb), 1.6);
        let wall_offset = fract(winding + select(0.0, limb_offset, wall_fork)) - 0.5;
        let turn = cos(wp.y * 2.1 + u * 1.4);
        let side = select(vec3(1.0, 0.0, 0.0), vec3(0.0, 0.0, 1.0), abs(n.x) > 0.5);
        let fork_turn = 1.024 * pow(abs(limb), 0.6) * sign(limb) * cos(limb_phase);
        let wall_across = normalize(side * (1.05 + 0.49 * turn)
            + vec3(0.0, 0.735 * turn + select(0.0, fork_turn, wall_fork), 0.0));
        let wall_slope = wall_across * root_shoulder(wall_offset, select(0.054, 0.020, wall_fork));

        let runner_fork = abs(fork_distance) * 1.37 < abs(lane);
        let runner_tip = abs(twig_distance) * 2.1 < min(abs(lane), abs(fork_distance) * 1.37);
        let offset = select(select(lane, fork_distance, runner_fork), twig_distance, runner_tip);
        let radius = width / select(select(1.0, 1.37, runner_fork), 2.1, runner_tip);
        let turn_rate = 0.588 * cos(t * 8.4 + angle) + (seed - 0.5) * 0.24;
        let fork_rate = 1.3 * pow(max(t + 0.13, 0.0), 0.3) * (0.52 + 0.42 * seed);
        let rate = select(select(0.0, fork_rate, runner_fork),
            select(0.0, -(0.66 - 0.22 * seed), t > 0.045), runner_tip);
        let across = normalize(vec2(-axis.y, axis.x) + axis * (rate - turn_rate));
        let runner_slope = across * root_shoulder(offset, radius) * emerge;
        root_slope = mix(wall_slope * 0.86, vec3(runner_slope.x, 0.0, runner_slope.y), floor_w);
        detail_grad = vec3(loam - 0.5, 0.0, bark_grain - 0.5) * floor_w;
    }
    @if(!CAVE_SCULPTED_ONLY)
    case 20: {
        let u = select(wp.x, wp.z, abs(n.x) > abs(n.z));
        let uv = select(vec2(u, wp.y), wp.xz, floor_w > 0.55);
        // Weathering cuts a ragged opening across each seam. Exposed faces are
        // discontinuous and vary in size with the surrounding rock.
        let host = fbm(wp * 2.3);
        let chip = vnoise(wp * 10.0);
        let offset = vec2(host - 0.5, vnoise(wp * 2.1 + 3.1) - 0.5);
        let cell = nearest_stone(vec2(uv.x + uv.y * 0.40, uv.y) * vec2(0.76, 1.12) + offset * 0.76);
        let nodule = cell.distances_and_tint;
        var radius: f32;
        var reveal: f32;
        // Quartz grows inward from the rind. Unequal prisms point into a dark
        // hollow; each has two planes and a tapered, lighter termination.
        let count = 7.0 + floor(nodule.z * 6.0);
        // Weathering distorts the shell, but a crystal grows on straight planes.
        var crystal_offset: vec2<f32>;
        if (floor_w > 0.55) {
            // The walking surface follows this pocket through tile and material boundaries.
            let tile = floor(wp.xz * 0.5 + 0.5);
            let h = sin(dot(tile,vec2(2.73,-4.13)));
            let k = cos(dot(tile,vec2(3.11,1.85)));
            let yield_factor = clamp(0.82+0.75*sin(dot(tile,vec2(1.47,3.17))+1.0),0.0,1.0);
            let q = wp.xz - tile*2.0 - vec2(0.060+0.34*h,-0.105+0.27*k);
            let local = vec2(q.x+0.43*k*q.y,q.y*(1.35+0.30*h));
            let scale = 0.32+0.16*k+0.035*sin(q.x*8.0+h);
            crystal_offset = 0.223 * local / scale;
            radius = length(crystal_offset);
            let cut = (0.73+0.40*h-(local.x-0.36*local.y)/scale)*3.5;
            reveal = (1.0-smoothstep(0.225,0.287,radius))*clamp(cut,0.0,1.0)*yield_factor;
        } else {
            // The cleaved opening matches wall_quartz_depth on the mine wall mesh.
            let tile = floor(uv + 0.5);
            let field = sin(dot(tile,vec2(2.15,-1.71))+1.1);
            let lean = cos(dot(tile,vec2(1.37,3.81))+0.2);
            let local = uv-tile-vec2(0.14*field,0.11*lean);
            let across = local.x+0.38*lean*local.y;
            let up = local.y-0.31*lean*local.x;
            let span = 0.33+0.05*field;
            let edge = max(max(abs(across)/span,abs(up)/0.24),abs(across+up)/0.37);
            crystal_offset = vec2(across/span,up/0.24)*0.223;
            radius = edge*0.223;
            reveal = (1.0-smoothstep(0.84,1.07,edge))*clamp((field+0.28)*1.5,0.0,1.0);
        }
        let angle = atan2(crystal_offset.y,crystal_offset.x+0.00001);
        let sector = fract(angle*0.15915494+nodule.z)*count;
        let seed = hash(vec3(floor(sector),nodule.z*31.0,1.8));
        let radial = length(crystal_offset);
        let pitch = hash(vec3(floor(sector),nodule.z*17.0,5.3))-0.5;
        let side = (fract(sector)-0.5)*radial*6.2831853/count + (0.18-radial)*pitch*0.42;
        let foot = 0.062 + 0.068*seed;
        let crown = clamp((radial-foot)/(0.028+0.026*seed),0.0,1.0);
        let width = (0.012+0.018*(0.5+pitch)) * crown;
        let prism = (1.0-smoothstep(width,width+0.004,abs(side))) * smoothstep(0.0,0.22,crown);
        let facet = select(0.31,0.79,side > width*0.12);
        let tip = prism*(1.0-crown);
        let deep = mix(vec3(0.079,0.038,0.115),vec3(0.22,0.115,0.27),chip);
        let crystal = mix(vec3(0.17,0.074,0.24),vec3(0.54,0.38,0.67),
            facet*(0.35+0.65*seed)) + tip*vec3(0.21,0.19,0.22);
        let core = mix(deep*mix(0.62,1.0,smoothstep(0.02,0.17,radial)),crystal,prism);
        let section = radius + 0.034 * (chip - 0.5);
        let shell = 1.0 - smoothstep(0.018, 0.039, abs(section - 0.223));
        let rind = mix(vec3(0.21, 0.17, 0.21), vec3(0.61, 0.52, 0.51), shell);
        let zoning = 0.5+0.5*cos(section*182.0 + host*3.5);
        let banded_rind = mix(rind*0.77,rind*1.16,zoning);
        let growth = smoothstep(0.18,0.66,chip + 0.14*sin(radius*69.0+seed*15.0));
        var pocket = mix(core * (0.77+0.23*growth) + prism*tip*vec3(0.12,0.11,0.16),
            banded_rind, smoothstep(0.18, 0.212, section));
        if (floor_w > 0.55) {
            // A broken band of pale quartz catches the light on the near lip.
            // The opposite side exposes host rock; the hollow stays dark between points.
            let growth_side = smoothstep(-0.12,0.14,dot(crystal_offset,vec2(0.75,-0.66)) + 0.04*(chip-0.5));
            let broken_rind = mix(vec3(0.17,0.14,0.16),banded_rind,growth_side*0.70);
            // Cleaved quartz faces grow inward from a fractured rim. The pale
            // termination cuts obliquely across a darker violet prism.
            let blade = clamp(side / max(width, 0.001), -1.0, 1.0);
            let termination = 1.0 - smoothstep(0.40, 0.82, crown + blade * 0.18);
            let lit_plane = smoothstep(-0.25, -0.08, blade + pitch * 0.35);
            let quartz_face = mix(vec3(0.16, 0.070, 0.235), vec3(0.63, 0.39, 0.82),
                lit_plane * (0.55 + 0.45 * seed));
            let quartz_tip = mix(quartz_face, vec3(0.79, 0.63, 0.90), termination * 0.85);
            let hollow = deep * (0.51 + 0.24 * growth);
            let points = mix(hollow, quartz_tip, prism);
            pocket = mix(points, broken_rind, smoothstep(0.182, 0.226, section));
        }
        if (floor_w <= 0.55) {
            // The upper rock lip shades the back. A partial quartz rind survives below it.
            let bright_edge = smoothstep(0.08,0.20,-crystal_offset.y+chip*0.05);
            let rind_chip = mix(vec3(0.16,0.14,0.17),banded_rind,bright_edge*0.58);
            pocket = mix(core*(0.60+0.36*growth),rind_chip,smoothstep(0.175,0.217,section));
        }
        let matrix = mix(vec3(0.105, 0.10, 0.13), vec3(0.27, 0.26, 0.30), host)
            * (0.78 + chip * 0.34);
        wall = mix(matrix, pocket, reveal);
        ground = mix(matrix * (0.74 + 0.16 * macro_var), pocket, reveal * 0.94);
        let across = normalize(vec2(-crystal_offset.y, crystal_offset.x) + vec2(0.0001));
        let floor_grad = vec3(across.x, 0.0, across.y);
        let wall_grad = select(vec3(across.x, across.y, 0.0), vec3(0.0, across.y, across.x), abs(n.x) > abs(n.z));
        detail_grad = mix(wall_grad, floor_grad, floor_w) * sign(side) * prism * reveal * 2.1;
        if (floor_w > 0.55) {
            // Narrow facets have steeper sides, turning the torch reflection
            // across the prism as the player passes the pocket.
            detail_grad += floor_grad * sign(side) * prism * reveal * 1.9;
        }
        fleck = reveal * tip * smoothstep(0.55, 0.88, seed);
        roughness_override = mix(0.85, 0.23, reveal * prism);
        contact_height = 0.22 + 0.27 * host + 0.45 * reveal;
    }
    @if(!CAVE_SCULPTED_ONLY)
    case 21: {
        let u = select(wp.x, wp.z, abs(n.x) > 0.5);
        let grit = vnoise(wp * 12.0);
        let fault = stone_cells(vec2(u * 1.25 - wp.y * 0.47, wp.y * 4.4 + u * 0.98) + (macro_var - 0.5) * 0.44);
        // Only open joints cast a dark groove; pressure-welded beds read across
        // the face as continuous shale. This prevents an all-over masonry grid.
        let shear = smoothstep(0.36,0.69,fbm(vec3(u*0.80,wp.y*1.66,4.53)));
        let mouth = (1.0-smoothstep(0.018,0.15,fault.y))*shear;
        let bed = 0.5+0.5*sin((wp.y+u*0.31)*6.8+macro_var*5.2);
        wall = mix(pal.wall_a.rgb,pal.wall_b.rgb,0.15+fault.z*0.38+bed*0.32) * (1.0-0.48*mouth);
        let cleavage = fract(wp.y*6.8 + u*1.75 + 1.86*macro_var + fault.z*0.58);
        let break_face = smoothstep(0.27,0.69,fault.z)*smoothstep(0.08,0.34,fault.y)*(0.40+0.56*shear);
        let split = (1.0-smoothstep(0.025,0.112,abs(cleavage-0.38))) * break_face;
        let ledge = (1.0-smoothstep(0.03,0.22,abs(cleavage-0.53))) * break_face;
        wall *= (0.72 + 0.43 * grit) * (0.93 + 0.13 * fault.z) * (1.0-0.36*split);
        wall += vec3(0.084,0.081,0.073)*ledge;
        let wall_grad = vec3(fault.z - 0.5, grit - 0.5, 0.5 - fault.z) * 2.0;
        detail_grad = wall_grad;
        contact_height = 0.25 + fault.z * 0.45;
        if (floor_w > 0.0) {
            // Broken slate settles in two size classes. Individual clipped shards
            // leave fines between them; smaller chips sometimes lie on larger faces.
            let fines = fbm(wp * vec3(0.94, 0.71, 1.47) + vec3(2.3, 0.9, 3.1));
            let apron = vnoise(vec3(wp.x * 0.47 + wp.z * 0.19, wp.z * 0.65 - wp.x * 0.21, 6.31));
            let sorting = clamp(0.46 + (0.58 - fines) * 1.60 + (0.50 - apron) * 0.53, 0.08, 0.97);
            let slope = vec2(wp.x * 1.61 + wp.z * 0.67, wp.z * 1.61 - wp.x * 0.67);
            ground = pal.floor_b.rgb * (0.46 + 0.16 * fines + 0.23 * grit);
            var talus_grad = vec3(0.0);
            var talus_height = 0.20 + 0.10 * fines;
            for (var layer = 0; layer < 2; layer++) {
                let small = layer == 1;
                let uv = select(slope, vec2(slope.y * 1.54 + slope.x * 0.46,
                    -slope.x * 1.54 + slope.y * 0.46) + vec2(9.48, 4.12), small);
                let site = floor(uv);
                let size = hash(vec3(site, 5.32));
                let tint = hash(vec3(site, 7.12));
                let burial = hash(vec3(site, 0.79));
                let abundance = smoothstep(-0.16, 0.13, sorting - burial + select(0.24, -0.05, small));
                let angle = (hash(vec3(site, 1.73)) - 0.5) * 2.6;
                let rotation = mat2x2<f32>(vec2(cos(angle), sin(angle)), vec2(-sin(angle), cos(angle)));
                // Each site owns its silhouette. Contain the corners inside the
                // site so a partly buried shard cannot be sliced by a repeat edge.
                let center = vec2(0.5) + 0.10 * (vec2(tint, burial) - 0.5);
                let radii = vec2(0.30 + 0.12 * size, 0.13 + 0.12 * hash(vec3(site, 3.63)));
                let q = (rotation * (fract(uv) - center)) / radii;
                let profile = max(max(abs(q.x), abs(q.y + q.x * (tint - 0.5) * 0.43)),
                    max(dot(q, vec2(0.74, 0.67)) - 0.04, dot(q, vec2(-0.72, -0.76)) + 0.11 * size));
                let edge = profile + (grit - 0.5) * 0.025;
                let boundary = 0.44 + 0.55 * abundance;
                let cover = (1.0 - smoothstep(boundary - 0.025, boundary + 0.025, edge)) * abundance;
                let bevel = smoothstep(boundary - 0.24, boundary - 0.055, edge);
                let dark_side = smoothstep(-0.32, 0.57, q.y - 0.40 * q.x);
                let slate = mix(vec3(0.049, 0.061, 0.078), vec3(0.272, 0.265, 0.235), tint);
                let face = slate * (0.85 + grit * 0.17 + q.x * (size - 0.5) * 0.19);
                let fractured = face * (1.0 - 0.48 * dark_side * bevel)
                    + vec3(0.087, 0.077, 0.066) * bevel * (1.0 - dark_side);
                ground = mix(ground, fractured, cover);
                let tilt = vec3(sin(angle), 0.0, cos(angle)) * (0.24 + 1.25 * bevel) * (dark_side - 0.5);
                talus_grad = mix(talus_grad, tilt, cover);
                talus_height = mix(talus_height, 0.42 + 0.28 * size - 0.11 * bevel, cover);
            }
            detail_grad = mix(wall_grad, talus_grad, floor_w);
            contact_height = mix(contact_height, talus_height, floor_w);
        }
    }
    @if(!CAVE_SCULPTED_ONLY)
    case 22: {
        // Shelves form around connected pools. The wet iron-stained apron lies
        // below the cream lip; exposed outer crust dries to granular chalk.
        // The mineral lip and waterline follow the relief sampled by sinter_shelf.
        let waterline = 0.464 + 0.14 * sin(1.3 * wp.x + 0.75 * sin(1.43 * wp.z))
            + 0.102 * cos(1.84 * wp.z + 0.49 * sin(2.1 * wp.x)) + 0.020 * sin(3.2 * wp.x + 4.0 * wp.z);
        let field = mix(fbm(wp * vec3(0.82, 1.6, 0.94)), waterline, floor_w);
        let pores = vnoise(wp * 15.6);
        let level = field + (pores - 0.5) * 0.014;
        let wet_pool = 1.0 - smoothstep(0.385, 0.439, level);
        let shelf = smoothstep(0.405, 0.505, level);
        let lip = (1.0 - smoothstep(0.002, 0.021, abs(level - 0.447)))
            + 0.49 * (1.0 - smoothstep(0.002, 0.015, abs(level - 0.515)));
        let stain = mix(vec3(0.24, 0.115, 0.058), vec3(0.45, 0.28, 0.13), macro_var);
        let crust = mix(stain, mix(vec3(0.48, 0.39, 0.27), vec3(0.70, 0.61, 0.43), pores), shelf);
        let water = mix(vec3(0.025, 0.084, 0.089), vec3(0.095, 0.24, 0.205),
            smoothstep(0.28, 0.41, field));
        ground = mix(crust, water, wet_pool) + lip * vec3(0.26, 0.235, 0.174);
        wall = mix(pal.wall_a.rgb, crust, 0.42 + 0.36 * shelf) + lip * vec3(0.15, 0.14, 0.10);
        wall *= 0.77 + 0.35 * pores;
        let u = select(wp.x,wp.z,abs(n.x)>0.5);
        let flow = fbm(vec3(u*1.48,wp.y*0.58,5.9));
        let apron = smoothstep(0.34,0.62,flow);
        let terrace = fract(wp.y*3.38 - flow*2.9 - 0.22*sin(u*3.4+field*5.3));
        let rim = (1.0-smoothstep(0.037,0.15,abs(terrace-0.72))) * apron;
        let underside = (1.0-smoothstep(0.04,0.22,abs(terrace-0.52))) * apron;
        wall = mix(wall,vec3(0.57,0.49,0.33),rim*0.74) * (1.0-underside*0.32);
        detail_grad = vec3(pores - 0.5, lip * 1.5, 0.5 - pores) * (1.0 - wet_pool)
            + vec3(0.0,(rim-underside)*1.75*(1.0-floor_w),0.0);
        // Mineral pigment follows the broken cup rims in the floor mesh.
        if (floor_w > 0.0 && waterline > 0.49) {
            let tile = floor(wp.xz / 1.4);
            let center = wp.xz - (tile + vec2(0.5)) * 1.4;
            let h = sin(dot(tile, vec2(2.24, 3.61)) + 0.8);
            let k = sin(dot(tile, vec2(-4.08, 1.37)) - 0.4);
            let local = center - vec2(0.17 * h, 0.16 * k);
            let skew = 0.36 * sin(dot(tile, vec2(1.15, -0.88)) + 0.8);
            let radius = (0.29 + 0.075 * h) * (1.0 + 0.09 * sin(9.0 * local.y + 3.0 * h)
                + 0.035 * cos(11.0 * local.x - 2.0 * k));
            let radial = vec2(local.x + skew * local.y, 1.26 * local.y);
            let edge = length(radial) - radius;
            let dry = floor_w * smoothstep(0.49, 0.55, waterline)
                * (1.0 - smoothstep(0.58, 0.695, max(abs(center.x), abs(center.y))));
            let spill = smoothstep(-0.18, 0.05, dot(local, vec2(h,k)));
            let crest = (1.0 - smoothstep(0.012, 0.105, abs(edge))) * spill;
            let hollow = 1.0 - smoothstep(-0.16, -0.016, edge);
            let undercut = (1.0 - smoothstep(0.012, 0.048, abs(edge - 0.066))) * spill;
            ground *= 1.0 - dry * (0.29 * hollow + 0.31 * undercut);
            ground = mix(ground, vec3(0.76, 0.65, 0.47) * (0.90 + 0.16 * pores), 0.72 * dry * crest);
            let flank = (radial / max(length(radial), 0.01)) * (hollow - crest) * dry;
            detail_grad += vec3(flank.x, 0.0, flank.y) * 0.85;
        }
        wet = wet_pool * floor_w;
        roughness_override = mix(0.86, 0.18, wet);
        contact_height = 0.20 + wet_pool * 0.45 + lip * 0.38 + 0.10 * macro_var;
    }

    @if(!CAVE_SCULPTED_ONLY)
    case 23: {
        // The outer faces, chipped shoulders, cup marks and open beds are mesh
        // geometry. Mineral grain crosses the fracture faces at the same scale.
        let skin = fbm(wp * 1.92 + vec3(1.7, 6.2, 4.1));
        let grains = vnoise(wp * 18.4 + vec3(0.38 * skin));
        let bedding = dot(wp, vec3(0.65, 1.82, -0.41)) + 0.72 * skin;
        let vein = 1.0 - smoothstep(0.012, 0.062, abs(fract(bedding) - 0.53));
        let quartz = vein * smoothstep(0.52, 0.74, fbm(wp * 1.44 + vec3(7.8)));
        let streaks = fbm(wp * vec3(3.1, 0.69, 3.1) + vec3(3.7));
        let patina = fbm(wp * 0.83 + vec3(2.4, 1.3, 5.1));
        let colony = smoothstep(0.49, 0.67, patina + (grains - 0.5) * 0.14);
        let rust = smoothstep(0.54, 0.76, streaks) * (1.0 - colony);
        let rock = mix(pal.wall_a.rgb * 0.78, pal.wall_b.rgb * 1.15, skin);
        wall = rock * (0.76 + 0.31 * grains + 0.11 * streaks);
        wall = mix(wall, vec3(0.38, 0.238, 0.142), rust * 0.39);
        wall = mix(wall, pal.accent.rgb * 1.19, quartz * 0.63);
        let lichen = mix(pal.moss.rgb * 0.65, vec3(0.32,0.35,0.19), grains);
        wall = mix(wall, lichen, colony * (0.48 + 0.27 * grains));
        let polish = smoothstep(0.32, 0.68, skin);
        ground = mix(pal.floor_a.rgb * 0.77, pal.floor_b.rgb, skin) * (0.90 + 0.13 * grains);
        ground = mix(ground, pal.accent.rgb, quartz * 0.36);
        ground = mix(ground, lichen * 0.85, colony * 0.33);
        detail_grad += vec3(grains - 0.5, skin - 0.5, 0.5 - grains) * 0.57;
        roughness_override = mix(0.91, 0.72, polish * floor_w);
        if (floor_w > 0.0) {
            // Weathering plucks shallow flakes from exposed mineral beds. The
            // faces between those beds retain their broad, burnished surface.
            let grain_axis = normalize(vec2(0.91, 0.40));
            let cross_axis = vec2(-grain_axis.y, grain_axis.x);
            let plane = vec2(dot(wp.xz, grain_axis) * 3.4, dot(wp.xz, cross_axis) * 5.7);
            let sample_at = plane + vec2(skin * 0.48, patina * 0.63);
            let flake = nearest_stone(sample_at);
            let q = flake.offset;
            let habit = hash(vec3(floor(sample_at - q), 4.7));
            let size = 0.13 + 0.32 * habit;
            let skew = 0.65 * (habit - 0.5);
            let flank = abs(q.x) + 0.47 * abs(q.y);
            let end = abs(q.y + skew * q.x) * (1.11 + 0.78 * habit);
            let distance = max(flank, end) / size;
            let layer = dot(wp.xz, vec2(0.61, 1.29)) + 0.94 * skin + patina * 0.47;
            let exposure = 1.0 - smoothstep(0.07, 0.25, abs(fract(layer) - 0.46));
            let bed_wear = smoothstep(0.33, 0.56, patina + 0.13 * (grains - 0.5))
                * smoothstep(0.18, 0.52, flake.distances_and_tint.z);
            let weathering = bed_wear * (0.22 + 0.78 * exposure);
            let pit = (1.0 - smoothstep(0.46, 1.0, distance)) * weathering;
            let rim = smoothstep(0.42, 0.70, distance) * (1.0 - smoothstep(0.82, 1.08, distance));
            let face = select(vec2(sign(q.x), 0.47 * sign(q.y)),
                              sign(q.y + skew * q.x) * vec2(skew, 1.0) * (1.11 + 0.78 * habit), end > flank);
            let across = normalize(face.x * 3.4 * grain_axis + face.y * 5.7 * cross_axis + vec2(0.00001));
            ground *= 1.0 - pit * (0.58 + 0.17 * grains);
            ground += pal.accent.rgb * (0.16 * rim * weathering);
            detail_grad += vec3(across.x, 0.0, across.y) * rim * weathering * floor_w * 5.2;
            roughness_override = mix(roughness_override, 0.95, pit * floor_w);
        }
        contact_height = 0.31 + 0.28 * skin + 0.18 * quartz + 0.08 * grains;
    }


    @if(!CAVE_SCULPTED_ONLY)
    case 15: {
        // City sewer: damp moss-stained coursed sewer brick walls with algae
        // tide-lines and weeping seepage, plus wet mossy flagstones and dark
        // reflective drainage channels underfoot.
        let u_axis = select(vec3(1.0, 0.0, 0.0), vec3(0.0, 0.0, 1.0), abs(n.x) > 0.5);
        let broad = fbm(wp * 0.70 + vec3(3.1, 1.9, 6.4));
        let grime = vnoise(wp * 15.0);
        // Soil follows the actual sewer masonry. The stone recipe uses a
        // different course height, stagger, tile size and weathering field.
        var wall_height = 0.0;
        var floor_height = 0.0;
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
            wall_height = mix(0.03, mix(0.18, 0.92, brick_id), mortar);
            var brick = mix(pal.wall_a.rgb, pal.wall_b.rgb, 0.20 + 0.65 * brick_id) * (0.86 + 0.24 * grime);
            // Horizontal algae tide-line & vertical weeping seepage streaks from mortar.
            let waterline = cave.player.w + 0.44 + (broad - 0.5) * 0.22;
            let tide = 1.0 - smoothstep(waterline - 0.32, waterline + 0.16, wp.y);
            let streak = smoothstep(0.52, 0.80, fbm(vec3(u * 3.8, wp.y * 0.45, 7.2)));
            let algae = clamp(tide * (0.55 + 0.45 * broad) + streak * 0.35 * tide, 0.0, 0.90);
            brick = mix(brick, pal.moss.rgb * (0.65 + 0.45 * grime), algae * 0.72);
            let mortar_col = mix(pal.wall_a.rgb * 0.22, pal.moss.rgb * 0.42, algae);
            wall = mix(mortar_col, brick, mortar);
            wall *= 1.0 - 0.22 * tide;
            let tide_mark = 1.0 - smoothstep(0.014, 0.069,
                abs(wp.y - waterline + (grime - 0.5) * 0.045));
            let salts = tide_mark * smoothstep(0.33, 0.68, broad + 0.09 * brick_id);
            wall = mix(wall, mix(wall * 1.14, vec3(0.36, 0.32, 0.21), 0.58), salts * 0.73);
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
            floor_height = mix(0.03, mix(0.18, 0.92, slab_id), joint);
            var slab = mix(pal.floor_a.rgb, pal.floor_b.rgb, 0.22 + 0.62 * slab_id) * (0.86 + 0.24 * grime);
            // Wet algae, standing sewer runoff puddles, and a dark central drainage gutter + floor grate.
            let puddle = smoothstep(0.47, 0.71, fbm(wp * 0.85 + vec3(9.1, 0.0, 3.4)) + 0.036 * (1.0 - joint));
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
            let current = vnoise(vec3(wp.x * 1.5, wp.z * 6.3, 2.6));
            let streak = abs(fract(wp.z * 10.0 + current * 0.75 + 0.10 * sin(wp.x * 4.0)) - 0.5);
            let glint = (1.0 - smoothstep(0.026, 0.094, streak)) * smoothstep(0.50, 0.74, current);
            let water_col = vec3(0.035, 0.068, 0.048) * (0.85 + 0.30 * grime)
                + vec3(0.076, 0.091, 0.065) * glint;
            let silt = (1.0 - smoothstep(0.018, 0.15, abs(gutter_d - (0.27 + 0.08 * current))))
                * smoothstep(0.35, 0.68, broad + (grime - 0.5) * 0.18);
            ground = mix(ground, water_col, in_gutter * 0.88);
            ground = mix(ground, vec3(0.21, 0.18, 0.082) * (0.70 + 0.44 * grime), silt * 0.78);
            ground = mix(ground, vec3(0.16, 0.17, 0.16), grate_bar * 0.88);
            ground *= 1.0 - 0.30 * puddle * (1.0 - in_gutter);
            wet = max(0.12 + 0.52 * puddle, in_gutter * 0.90 * (1.0 - grate_bar));
            let bx = select(0.0, select(-1.0, 1.0, fx < 0.5), min(fx, 1.0 - fx) < 0.09);
            let bz = select(0.0, select(-1.0, 1.0, fz < 0.5), min(fz, 1.0 - fz) < 0.09);
            detail_grad += vec3(bx, 0.0, bz + kerb_edge * 1.4) * 1.25 * floor_w;
            let floor_rough = mix(mix(0.87, 0.34, puddle), 0.18, in_gutter * (1.0 - grate_bar));
            roughness_override = select(floor_rough, mix(roughness_override, floor_rough, floor_w), roughness_override >= 0.0);
            reflectance_override = mix(mix(0.32, 0.56, puddle), 0.72, in_gutter);
        }
        contact_height = mix(wall_height, floor_height, floor_w);
    }
    @if(!CAVE_SCULPTED_ONLY)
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
            let wall_bloom = smoothstep(0.35,0.67,fbm(wp*vec3(0.58,1.42,0.58)+vec3(9.73)));
            wall = mix(wall, glow_col * 0.81, clamp(myc_net*(0.20 + 0.61*wall_bloom) + spore_dot * 0.66, 0.0, 0.87));
            fleck = clamp(myc_net * (0.19+0.49*wall_bloom) + spore_dot * 0.85, 0.0, 1.0);
            detail_grad += vec3((grit - 0.5) * 1.1, (strata - 0.5) * 1.5, (grit - 0.5) * 1.1) * (1.0 - floor_w);
            roughness_override = mix(0.84, 0.52, myc_net);
        }
        if (floor_w > 0.0) {
            let humus = fbm(wp * 0.80 + vec3(7.1, 0.0, 4.9));
            ground = mix(pal.floor_a.rgb, pal.floor_b.rgb, smoothstep(0.20, 0.80, humus)) * (0.86 + 0.24 * grit);
            let ring = smoothstep(0.48, 0.72, fbm(wp * 1.05 + vec3(2.5, 0.0, 9.7)));
            moss = clamp(ring * 0.65 + myc_net * 0.80 + spore_dot * 0.75, 0.0, 1.0);
            let glow_hue = mix(pal.moss.rgb * 0.65, pal.accent.rgb * 0.75, spore_dot);
            let bed = nearest_stone(wp.xz * 0.79 + vec2(coarse*0.27,humus*0.40));
            let radius = length(bed.offset);
            let colony = smoothstep(0.38,0.73,bed.distances_and_tint.z)
                * (1.0-smoothstep(0.26,0.53,radius));
            // Mycelial cords fork along damp substrate, with a few pale knots.
            // The growth front is directional and its tips fade independently.
            let turn = bed.distances_and_tint.z*6.2831853;
            let forward = vec2(cos(turn),sin(turn));
            let t = dot(bed.offset,forward);
            let side = dot(bed.offset,vec2(-forward.y,forward.x));
            let cord = side - 0.048*sin(t*9.5+turn) - 0.035*(humus-0.5);
            let fork = cord - max(t+0.057,0.0)*(0.46+0.18*humus);
            let twig = cord + max(t-0.038,0.0)*(0.57+0.20*humus);
            let lengthwise = smoothstep(-0.26,-0.12,t)*(1.0-smoothstep(0.20,0.43,t));
            let filaments = min(abs(cord),min(abs(fork)*1.57,abs(twig)*2.10));
            // Fine hyphae split off the two outer cords. A short returning
            // thread links the trunk back into the fan where the soil is damp.
            let site = bed.distances_and_tint.z;
            let left_run = max(t - (0.018 + 0.075 * site), 0.0);
            let right_run = max(t - (0.09 - 0.067 * site), 0.0);
            let left_tip = fork - left_run * (0.41 + 0.18 * sin(t * 8.1 + turn));
            let right_tip = twig + right_run * (0.48 + 0.23 * cos(t * 6.6 + turn));
            let link = mix(cord, fork, smoothstep(-0.018, 0.29, t));
            let tip_radius = mix(0.014, 0.006, smoothstep(0.05, 0.36, t));
            let offshoot = max((1.0 - smoothstep(0.002, tip_radius, abs(left_tip))) * smoothstep(0.0, 0.035, left_run),
                               (1.0 - smoothstep(0.002, tip_radius, abs(right_tip))) * smoothstep(0.0, 0.035, right_run));
            let bridge = (1.0 - smoothstep(0.001, tip_radius * 0.82, abs(link)))
                * smoothstep(0.0, 0.07, t) * (1.0 - smoothstep(0.22, 0.31, t));
            let fibres = max(offshoot, bridge * 0.76) * colony * lengthwise;
            let fan = (1.0-smoothstep(0.007,0.032,filaments))*lengthwise*colony;
            let heart = (1.0-smoothstep(0.014,0.050,length(vec2(cord,t+0.051))))*colony;
            ground = mix(ground, glow_hue, moss * (0.22 + 0.29*colony));
            // Dark decomposing litter gathers inside the expanding colony.
            ground = mix(ground, vec3(0.081,0.052,0.076), colony*(0.37+0.24*grit));
            let on_fork = abs(fork) * 1.57 < abs(cord);
            let on_twig = abs(twig) * 2.10 < min(abs(cord), abs(fork) * 1.57);
            let offset = select(select(cord, fork, on_fork), twig, on_twig);
            let width = 0.032 / select(select(1.0, 1.57, on_fork), 2.10, on_twig);
            let turn_rate = 0.456 * cos(t * 9.5 + turn)
                + select(select(0.0, 0.46 + 0.18 * humus, on_fork), -(0.57 + 0.20 * humus), on_twig);
            let across = normalize(vec2(-forward.y, forward.x) - turn_rate * forward);
            detail_grad += vec3(across.x, 0.0, across.y) * root_shoulder(offset, width)
                * lengthwise * colony * floor_w * 5.2;
            ground *= 1.0 - 0.33 * root_contact(abs(offset) / width) * colony * lengthwise;
            ground = mix(ground, vec3(0.34, 0.38, 0.33), fibres * 0.87);
            ground = mix(ground, mix(vec3(0.37,0.48,0.36),vec3(0.48,0.36,0.50),humus),fan*0.92);
            ground += vec3(0.059,0.10,0.09)*heart;
            fleck = max(fleck,0.49*fan + 0.52*heart);
            wet = smoothstep(0.55, 0.78, humus) * 0.42;
            detail_grad += vec3((grit - 0.5) * 0.9, 0.0, (humus - 0.5) * 0.9) * floor_w;
            let floor_rough = mix(0.84, 0.46, wet);
            roughness_override = select(floor_rough, mix(roughness_override, floor_rough, floor_w), roughness_override >= 0.0);
        }
    }
    @if(!CAVE_SCULPTED_ONLY)
    case 17: {
        // Carved obsidian sanctum: razor-crisp glossy volcanic-glass monoliths,
        // conchoidal glass fracture arcs, and hairline ember-violet mineral fissures.
        let u_axis = select(vec3(1.0, 0.0, 0.0), vec3(0.0, 0.0, 1.0), abs(n.x) > 0.5);
        let glass_var = fbm(wp * 1.15 + vec3(2.7, 4.1, 7.3));
        // Broad nested fracture arcs survive the distance at which grit disappears.
        var glass_joint = 1.0;
        var joint_wear = 0.0;
        let fracture_origin = floor(wp * 0.82);
        let shard = fract(wp * 0.82) - vec3(hash(fracture_origin), 0.12, 0.27);
        let conch = 0.5 + 0.5 * cos(length(shard * vec3(1.0, 1.8, 1.0)) * 31.0 + glass_var * 2.2);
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
            glass_joint = joint;
            joint_wear = 1.0 - smoothstep(0.04, 0.30, min(min(fu,1.0-fu),min(fv,1.0-fv)));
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
            contact_height = max(0.0, mix(0.12, 0.36 + 0.20 * slab_id + 0.24 * conch, joint) - 0.15 * fissure);
        }
        if (floor_w > 0.0) {
            let tile = 0.85;
            let fx = fract(wp.x / tile);
            let fz = fract(wp.z / tile);
            let joint = smoothstep(0.0, 0.026, fx) * smoothstep(0.0, 0.026, 1.0 - fx)
                * smoothstep(0.0, 0.026, fz) * smoothstep(0.0, 0.026, 1.0 - fz);
            glass_joint = mix(glass_joint, joint, floor_w);
            joint_wear = mix(joint_wear, 1.0 - smoothstep(0.04, 0.33, min(min(fx,1.0-fx),min(fz,1.0-fz))), floor_w);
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
            let glass_height = mix(0.12, 0.36 + 0.20 * slab_id + 0.24 * conch, joint) - 0.15 * fissure;
            contact_height = mix(contact_height, max(0.0, glass_height), floor_w);
        }
        let cut_u = select(wp.x, wp.z, abs(n.x) > abs(n.z));
        let cut = mix(vec2(cut_u, wp.y), wp.xz, floor_w);
        let bulb = nearest_stone(vec2(cut.x + cut.y * 0.31, cut.y) * vec2(1.19, 1.42));
        let seed = bulb.distances_and_tint.z;
        let turn = seed * 6.28;
        let rotate = mat2x2<f32>(vec2(cos(turn), sin(turn)), vec2(-sin(turn), cos(turn)));
        let q = rotate * bulb.offset;
        // A chip removes a curved flake. Light catches the broken lip and a
        // single arrest line on its face; growth and size vary along worn joints.
        let weather = vnoise(wp * 1.45 + vec3(3.6, 7.1, 1.8));
        let front = q.x + 0.35 * q.y + q.y * q.y * (1.9 + seed);
        let size = 0.10 + 0.14 * seed + 0.07 * weather;
        let contour = max(length(q * vec2(0.93,1.54)), (0.03 - front) * 1.85);
        let scar = (1.0 - smoothstep(size - 0.025, size, contour)) * glass_joint
            * smoothstep(0.51, 0.76, seed) * smoothstep(0.47, 0.80, weather + joint_wear * 0.31);
        let lip = smoothstep(size - 0.054, size - 0.014, contour) * smoothstep(-0.07, 0.15, front);
        let run = length(vec2(q.x + 0.10 + 0.09 * seed, q.y * (1.19 + 0.39 * seed)));
        let arrest = (1.0 - smoothstep(0.004, 0.018, abs(run - 0.13 - 0.10 * seed)))
            * smoothstep(0.37, 0.71, weather);
        let facet = smoothstep(-0.12, 0.16, front) * (0.50 + 0.50 * seed);
        let shell_color = mix(vec3(0.037,0.030,0.056),vec3(0.105,0.095,0.139),facet)
            + vec3(0.15,0.16,0.18) * lip + vec3(0.076,0.069,0.083) * arrest;
        wall = mix(wall, shell_color, scar);
        ground = mix(ground, shell_color, scar);
        roughness_override = mix(roughness_override, 0.16 + 0.18 * lip, scar);
        if (floor_w > 0.0) {
            // Match the floor mesh's broad conchoidal hollow. Arrest lines
            // terminate where the shell pinches down to its point of impact.
            let cell = floor(wp.xz * 0.5 + 0.5);
            let turn = sin(dot(cell, vec2(2.71, 4.17)));
            let offset = sin(dot(cell, vec2(4.61, -1.73)));
            let qf = wp.xz - 2.0 * cell - vec2(0.15 * offset, -0.08 + 0.12 * turn);
            let axis = vec2(sin(turn * 2.9), cos(turn * 2.9));
            let along = dot(qf, axis);
            let across = qf.x * axis.y - qf.y * axis.x;
            let radial = length(vec2(along, 1.20416 * across)) / (0.78 + 0.13 * offset);
            let strength = clamp(0.75 + sin(dot(cell, vec2(3.1, 1.4))), 0.0, 1.0);
            let exposed = strength * clamp((along + 0.15 - 0.85 * abs(across)) * 4.0, 0.0, 1.0)
                * (1.0 - smoothstep(0.95, 1.0, radial)) * floor_w;
            let step_line = (1.0 - smoothstep(0.008, 0.038, abs(radial - 0.70))) * 0.68
                + 1.0 - smoothstep(0.012, 0.050, abs(radial - 0.95));
            let fracture_color = mix(vec3(0.018, 0.022, 0.039), vec3(0.090, 0.071, 0.102), radial)
                + vec3(0.13, 0.15, 0.16) * step_line;
            ground = mix(ground, fracture_color, exposed * 0.88);
            roughness_override = mix(roughness_override, 0.21, exposed);
            contact_height -= 0.16 * exposed * clamp((1.0 - radial) * 4.5, 0.0, 1.0);
        }

    }
    @if(!CAVE_SCULPTED_ONLY)
    case 12: {
        // Excavated mine rock & timber workings: dark pickaxe-scarred bedrock,
        // glinting copper/pyrite ore veins, compacted mine dirt & gravel, and
        // weathered wooden rail sleepers with twin iron mine-cart rails.
        let coarse = fbm(wp * 0.75 + vec3(2.9, 1.3, 6.7));
        let grit = vnoise(wp * 18.0);
        if (floor_w < 1.0) {
            let face_u = select(wp.x, wp.z, abs(n.x) > abs(n.z));
            let strata = fbm(vec3(wp.x * 0.9, wp.y * 1.8, wp.z * 0.9) + vec3(4.2, 0.8, 7.1));
            // A worked face retains short, staggered cuts from a pick, with a
            // bright chipped edge beside the shadow inside each successful blow.
            let row = floor(wp.y * 4.7);
            let marks = vec2(face_u * 3.42 + hash(vec3(row, 1.63, 4.1)), wp.y * 4.7);
            let mark_id = hash(vec3(floor(marks), 7.16));
            let cut = fract(marks) - 0.5;
            let rake = cut.y + cut.x * (0.44 + 0.56 * mark_id);
            let length_mask = (1.0 - smoothstep(0.13, 0.36, abs(cut.x))) * smoothstep(0.40, 0.77, mark_id);
            let pick_scar = (1.0 - smoothstep(0.035, 0.12, abs(rake))) * length_mask;
            let pick_lip = (1.0 - smoothstep(0.015, 0.078, abs(rake - 0.11))) * length_mask;
            let fissure_d = abs(fbm(wp * 2.5 + vec3(6.0, 2.0, 9.0)) - 0.5);
            let fissure = smoothstep(0.042, 0.006, fissure_d);
            // Metallic gold/copper/pyrite ore veins snaking through dark bedrock.
            // Sulfide pods follow inclined lodes, interrupted by barren host.
            let lode = wp.y * 1.38 + face_u * 0.52 + strata * 0.83;
            let vein_d = abs(fract(lode) - 0.5);
            let vein_mask = smoothstep(0.32, 0.63, vnoise(vec3(face_u * 1.28 + wp.y * 0.36, floor(lode), 5.16)));
            let growth = vnoise(wp * 10.3 + vec3(4.0, 1.3, 6.2));
            let ore_vein = (1.0 - smoothstep(0.009, 0.022 + 0.065 * growth, vein_d)) * vein_mask;
            let ore_glint = (1.0 - smoothstep(0.025, 0.10, vein_d)) * smoothstep(0.59, 0.81, growth) * vein_mask;
            wall = mix(pal.wall_a.rgb, pal.wall_b.rgb, smoothstep(0.16, 0.84, strata));
            wall = mix(wall, pal.moss.rgb, smoothstep(0.54, 0.80, coarse) * 0.34);
            wall *= (0.82 + 0.28 * grit) * (1.0 - 0.56 * fissure) * (1.0 - 0.46 * pick_scar);
            wall += vec3(0.063, 0.054, 0.043) * pick_lip;
            wall = mix(wall, pal.accent.rgb, clamp(ore_vein * 0.78 + ore_glint * 0.62, 0.0, 0.88));
            fleck = max(ore_vein * 0.60, ore_glint * 0.90);
            let pick_slope = (pick_lip - pick_scar) * 1.65;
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
            // Weathered spoil beside the track breaks into pale gangue and
            // occasional brassy sulfide faces where fine dust has worn away.
            let spoil = nearest_stone(wp.xz * vec2(5.4, 6.9) + vec2(earth_var * 0.53, coarse * 0.36));
            let shard = max(abs(spoil.offset.x + 0.41 * spoil.offset.y),
                abs(spoil.offset.y - 0.24 * spoil.offset.x) * 1.36);
            let exposed_chip = (1.0 - smoothstep(0.10, 0.20 + 0.09 * spoil.distances_and_tint.z, shard))
                * gravel_patch * (1.0 - fine_dust * 0.75);
            let ore = smoothstep(0.73, 0.94, spoil.distances_and_tint.z);
            let face = mix(vec3(0.30, 0.27, 0.23), vec3(0.44, 0.31, 0.13), ore)
                * (0.76 + 0.24 * select(0.0, 1.0, spoil.offset.x > 0.0));
            ground = mix(ground, face, exposed_chip * 0.89);
            ground *= 0.88 + 0.22 * grit;
            // Weathered wooden cross-ties & twin iron mine-cart rails running along X (near z = 3.0 / mod 6).
            let track_z = fract((wp.z + 3.0) / 6.0) * 6.0 - 3.0;
            let in_bed = smoothstep(0.56, 0.42, abs(track_z));
            let sleeper = floor(wp.x * 2.1);
            let age = hash(vec3(sleeper, 8.39, 2.17));
            let tie_phase = fract(wp.x * 2.1 + (age - 0.5) * 0.047);
            let tie_wood = smoothstep(0.08, 0.14, tie_phase) * smoothstep(0.42, 0.36, tie_phase)
                * (1.0 - smoothstep(0.37 + age * 0.045, 0.41 + age * 0.045, abs(track_z)));
            let tie_dust = smoothstep(0.58, 0.82, fbm(wp * 1.4 + vec3(3.0, 0.0, 7.0)));
            let tie_vis = tie_wood * (1.0 - tie_dust * 0.55);
            let rail_d = abs(abs(track_z) - 0.28);
            let rail = smoothstep(0.036, 0.016, rail_d) * (1.0 - tie_dust * 0.35);
            let ballast = spoil.distances_and_tint;
            let broken = (1.0 - smoothstep(0.12, 0.39, ballast.x)) * smoothstep(0.09, 0.38, ballast.z);
            let chip = mix(vec3(0.086, 0.077, 0.069), vec3(0.28, 0.26, 0.22), ballast.z);
            ground = mix(ground * (1.0 - 0.22 * in_bed), chip, broken * in_bed * 0.87);
            let grain = vnoise(vec3(wp.x * 32.0, age * 5.0, wp.z * 4.1));
            let wood_col = mix(vec3(0.115, 0.073, 0.049), vec3(0.31, 0.20, 0.12), age) * (0.67 + 0.56 * grain);
            let worn_head = 1.0 - smoothstep(0.008, 0.030, rail_d);
            let iron_col = mix(vec3(0.14, 0.095, 0.075), vec3(0.39, 0.37, 0.33),
                worn_head * (0.73 + 0.27 * grit));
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
    @if(!CAVE_SCULPTED_ONLY)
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
            let clay_bed = fract(wp.y * 0.91 + 0.32 * strata + 0.11 * soil);
            let exposure = smoothstep(0.27, 0.61, soil + 0.12 * strata);
            let horizon = smoothstep(0.14, 0.38, clay_bed) * (1.0 - smoothstep(0.59, 0.75, clay_bed));
            let silt = (1.0 - smoothstep(0.022, 0.11, abs(clay_bed - 0.51))) * exposure;
            wall *= mix(vec3(0.76, 0.77, 0.80), vec3(1.23, 1.04, 0.87), horizon * exposure);
            wall = mix(wall, vec3(0.40, 0.25, 0.133) * (0.66 + 0.48 * clump), silt * 0.53);
            wall *= (0.84 + 0.28 * grit) * (0.91 + 0.16 * gouge);
            // A few fibres are exposed where the clay bank has broken away.
            // They emerge at bedding height and taper back into the finer root web.
            let along = select(wp.x, wp.z, abs(n.x) > abs(n.z));
            let band = floor(wp.y * 0.91 + 0.32 * strata + 0.11 * soil);
            let run = along / 1.34 + hash(vec3(band, 3.7, 9.1));
            let site = hash(vec3(floor(run), band, 7.4));
            let age = hash(vec3(floor(run), band, 5.8));
            let reach = 0.28 + 0.41 * age;
            let t = (0.66 + 0.23 * site) - clay_bed;
            let hand = select(-1.0, 1.0, site > 0.5);
            let curl = 5.2 + 4.3 * site;
            let curve = 0.072 * sin(t * curl + age * 6.28) + hand * 0.19 * t;
            let lane = (fract(run) - 0.30 - 0.40 * site) * 1.34 - curve;
            let split = reach * (0.28 + 0.21 * site);
            let fork = lane - hand * max(t - split, 0.0) * (0.43 + 0.32 * site);
            let branch = age > 0.32 && abs(fork) * 1.8 < abs(lane);
            let offset = select(lane, fork, branch);
            let width = (0.040 + 0.017 * site) * (1.0 - 0.74 * smoothstep(0.05, reach, t))
                * select(1.0, 0.56, branch);
            let reveal = smoothstep(-0.03, 0.07, t) * (1.0 - smoothstep(0.75 * reach, reach, t))
                * smoothstep(0.18, 0.42, site);
            let section = abs(offset) / width;
            let bark = (1.0 - smoothstep(0.60, 1.06, section)) * reveal;
            wall *= 1.0 - 0.36 * root_contact(section) * reveal;
            wall = mix(wall, mix(vec3(0.13, 0.071, 0.032), vec3(0.29, 0.17, 0.078),
                0.70 * (1.0 - smoothstep(0.0, 0.90, section)) + 0.30 * clump), bark);
            let side = select(vec3(1.0, 0.0, 0.0), vec3(0.0, 0.0, 1.0), abs(n.x) > abs(n.z));
            let turn = 0.072 * curl * cos(t * curl + age * 6.28) + hand * 0.19
                + select(0.0, hand * (0.43 + 0.32 * site), branch && t > split);
            root_slope = normalize(side + vec3(0.0, 0.91 * turn, 0.0))
                * root_shoulder(offset, width) * reveal * (1.0 - floor_w);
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
            let clay = stone_cells(wp.xz * vec2(2.3, 2.8) + vec2(soil * 0.43, strata * 0.27));
            let drying = smoothstep(0.39, 0.65, soil) * (1.0 - damp_clay);
            // The same winding bed displaces the walking surface in ground_relief::clay_rill.
            let axis = wp.x + 0.5 + 0.34 * sin(0.93 * wp.z) + 0.27 * sin(1.41 * wp.z + 0.53 * wp.x)
                + 0.29 * wp.z;
            let lane = (fract(axis / 3.3 + 0.5) - 0.5) * 3.3;
            let channel = 1.0 - smoothstep(0.10, 0.50, abs(lane) + (clump - 0.5) * 0.085);
            let bank = (1.0 - smoothstep(0.08, 0.43, abs(lane - 0.55)))
                * (0.71 + 0.29 * cos(1.25 * wp.z - 0.65 * wp.x));
            ground *= mix(vec3(1.0), vec3(0.63, 0.66, 0.70), channel);
            ground *= 1.0 + 0.17 * bank;
            let crack_edge = clay.y + (clump - 0.5) * 0.045;
            let crack = (1.0 - smoothstep(0.016, 0.075, crack_edge)) * drying * (1.0 - 0.90 * channel);
            let curled = (1.0 - smoothstep(0.015, 0.083, abs(crack_edge - 0.105))) * drying * (1.0 - channel);
            ground *= (1.0 - 0.28 * damp_clay) * (1.0 - 0.64 * crack);
            ground = mix(ground, pal.floor_b.rgb * 1.23, curled * 0.31);
            let pebble_col = mix(pal.floor_b.rgb * 1.22, pal.accent.rgb, 0.48);
            ground = mix(ground, pebble_col, pebbles * 0.34);
            ground = mix(ground, pal.moss.rgb * 1.15, straw * 0.32);
            ground *= 0.86 + 0.26 * grit;
            detail_grad += vec3((clump - 0.5) * 1.15 + pebbles * 0.65, 0.0, (grit - 0.5) * 1.15 + pebbles * 0.65) * floor_w;
            let floor_rough = mix(0.95, 0.74, damp_clay * 0.55);
            roughness_override = select(floor_rough, mix(roughness_override, floor_rough, floor_w), roughness_override >= 0.0);
        }
    }
    @if(!CAVE_SCULPTED_ONLY)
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
            let jamb = length(vec2(fu, max(arch_y, 0.0) * 1.13)) - (0.272 + 0.049 * bay_hash);
            let edge = max(jamb, -0.30 - fv);
            let opening = (1.0 - smoothstep(-0.011, 0.005, edge)) * has_loculus;
            let rim_bevel = (1.0 - smoothstep(0.008, 0.060, abs(edge - 0.030))) * has_loculus;
            let sill = (1.0 - smoothstep(0.012, 0.040, abs(fv + 0.335)))
                * (1.0 - smoothstep(0.29, 0.36, abs(fu))) * has_loculus;
            // Subtle stacked pale ossuary bone-ends nestled in the lower half of dark alcoves.
            let shelf = (fv + 0.31) * 5.9;
            let sockets = vec2((fu + 0.35) * 5.30 + floor(shelf) * 0.39 + bay_hash, shelf);
            let remains = hash(vec3(floor(sockets) + vec2(col, row), 11.3));
            let q = fract(sockets) - vec2(0.5 + (remains - 0.5) * 0.17, 0.46);
            let crown = 1.0 - smoothstep(0.83, 1.04, length((q - vec2(0.0, 0.045)) * vec2(2.8, 3.1)));
            let jaw = (1.0 - smoothstep(0.14, 0.21, abs(q.x)))
                * (1.0 - smoothstep(0.08, 0.15, abs(q.y + 0.22)));
            let orbit = 1.0 - smoothstep(0.065, 0.13, length(vec2(abs(q.x) - 0.14, q.y + 0.01)));
            let bone_pile = max(crown * (1.0 - 0.90 * orbit), jaw)
                * (1.0 - smoothstep(-0.075, 0.04, fv)) * smoothstep(0.09, 0.40, remains) * opening;
            // Pale tufa stone surround with subtle block joints.
            let joint_u = smoothstep(0.0, 0.024, 0.5 - abs(fu));
            let joint_v = smoothstep(0.0, 0.032, 0.5 - abs(fv));
            let tufa = mix(pal.wall_a.rgb, pal.wall_b.rgb, 0.25 + 0.55 * dust) * (0.90 + 0.18 * grain);
            var surround = mix(pal.wall_a.rgb * 0.42, tufa, joint_u * joint_v);
            surround *= 1.0 + 0.32 * rim_bevel + 0.21 * sill;
            surround *= 1.0 - 0.25 * (1.0 - smoothstep(0.004, 0.019, abs(edge))) * has_loculus;
            // Faint votive candle soot smudge just above each alcove arch.
            let soot = smoothstep(0.18, 0.02, length(vec2(fu * 1.4, (fv - 0.34) * 2.2))) * has_loculus;
            surround *= 1.0 - 0.32 * soot;
            let recess_dark = pal.wall_a.rgb * 0.16;
            var alcove_fill = mix(recess_dark, mix(pal.accent.rgb, vec3(0.59, 0.50, 0.34), 0.30)
                * (0.74 + 0.26 * smoothstep(-0.22, 0.27, q.y)), bone_pile * 0.85);
            // Some niches still hold a single closed stone casket.
            if (bay_hash > 0.76) {
                let span = abs(fu + 0.032 * (bay_hash - 0.5));
                let lid = -0.16 + 0.035 * (1.0 - smoothstep(0.16, 0.28, span));
                let cover = (1.0 - smoothstep(0.245, 0.28, span))
                    * smoothstep(-0.29, -0.267, fv) * (1.0 - smoothstep(lid, lid + 0.012, fv));
                let chamfer = smoothstep(lid - 0.035, lid - 0.006, fv);
                alcove_fill = mix(recess_dark, tufa * (0.50 + 0.48 * chamfer), cover);
            }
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
            let crest = coord - vec2(0.45 + 0.13 * slab_val, 0.55 + 0.12 * slab_val);
            let side = select(-1.0, 1.0, slab_val > 0.62);
            let q = vec2(crest.x - side * 0.24 * crest.y, crest.y);
            let stem = (1.0 - smoothstep(0.005, 0.014, abs(q.x)))
                * (1.0 - smoothstep(0.12, 0.16, abs(q.y)));
            let signed_leaf = q.y - 0.75 * abs(q.x) - select(-0.043, 0.025, q.x > 0.0);
            let leaf = (1.0 - smoothstep(0.007, 0.024, abs(signed_leaf)))
                * (1.0 - smoothstep(0.045, 0.082, abs(q.x)));
            let inscription = max(stem, leaf) * is_ledger * smoothstep(0.45, 0.78, slab_val)
                * smoothstep(0.27, 0.64, dust + grain * 0.23);
            slab *= 1.0 - 0.36 * max(ledger_groove, inscription);
            slab += vec3(0.037, 0.031, 0.023) * inscription * smoothstep(-0.04, 0.04, q.x);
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
    @if(!CAVE_SCULPTED_ONLY)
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
            // Pressure faults meet at changing angles. Snow bridges interrupt
            // their rims while trapped blue ice stays visible below the break.
            let shear = vec2(wp.x*0.59 + wp.z*0.19, wp.z*0.47 - wp.x*0.17);
            let bend = vec2(ice_field-0.5, strata-0.5)*0.22;
            let plate = nearest_stone(shear+bend);
            let edge = plate.distances_and_tint.y;
            let side = plate.distances_and_tint.z;
            let snowbank = vnoise(vec3(wp.x*0.73+wp.z*0.24,wp.z*0.56-wp.x*0.21,7.61));
            let clear = smoothstep(0.30,0.65,snowbank + (ice_field-0.5)*0.46)
                * (1.0-0.54*snow);
            let opening = 0.014 + 0.025*clear + 0.011*ice_field;
            let depth = (1.0-smoothstep(opening*0.19,opening,edge))*clear;
            let glint = (1.0-smoothstep(0.004,0.014,abs(edge-opening)))
                * clear * smoothstep(0.18,0.67,side);
            let buried = (1.0-smoothstep(opening,opening+0.068,edge))*clear;
            ground = mix(ground,vec3(0.73,0.89,0.92),crack*(0.19+0.35*clear));
            let ice_blue = mix(vec3(0.025,0.13,0.20),vec3(0.18,0.34,0.41),ice_field);
            ground = mix(ground,ice_blue,0.33*buried);
            ground = mix(ground,vec3(0.014,0.054,0.095),depth*0.95);
            ground += vec3(0.28,0.42,0.46)*glint;
            let across = normalize(plate.offset+vec2(0.001));
            detail_grad += vec3(across.x,0.0,across.y) * (glint-depth)*2.10*floor_w;
            wet = (1.0-snow)*0.85*(1.0-depth*0.50);
            let floor_rough = mix(0.14, 0.82, snow);
            let floor_refl = mix(0.74, 0.30, snow);
            roughness_override = select(floor_rough, mix(roughness_override, floor_rough, floor_w), roughness_override >= 0.0);
            reflectance_override = select(floor_refl, mix(reflectance_override, floor_refl, floor_w), reflectance_override >= 0.0);
        }
    }
    @if(!CAVE_SCULPTED_ONLY)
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
            let face_u = select(wp.x, wp.z, abs(n.x) > abs(n.z));
            let bed = wp.y * 1.62 + warp * 0.93;
            let dip = hash(vec3(floor(bed), 4.39, 3.08));
            let crossbed = fract(wp.y * 9.2 + face_u * (dip * 4.9 - 1.2) + warp * 2.1);
            let lamina = (1.0 - smoothstep(0.05, 0.23, crossbed))
                * smoothstep(0.08, 0.26, fract(bed)) * (1.0 - smoothstep(0.69, 0.90, fract(bed)))
                * smoothstep(0.29, 0.57, warp);
            wall *= 1.0 - 0.26 * lamina;
            wall = mix(wall, pal.accent.rgb * 0.70, 0.16 * lamina);
            wall *= 0.88 + 0.22 * grain;
            let strata_slope = cos(y_strata) * 0.9 + cos(y_strata * 2.3 + 1.4) * 0.45;
            detail_grad += vec3(0.0, strata_slope, 0.0) * 1.15 * (1.0 - floor_w);
            roughness_override = 0.92;
        }
        if (floor_w > 0.0) {
            let drift_mask = smoothstep(0.32, 0.64, fbm(wp * 0.65 + vec3(9.0, 0.0, 3.0)) + (macro_var - 0.5) * 0.25);
            let wind = vec2(wp.x * 0.73 + wp.z * 0.43, wp.z * 0.73 - wp.x * 0.43);
            let wake = vnoise(vec3(wind.x * 1.54, wind.y * 0.68, 9.15));
            let ripple_phase = wind.x * 28.0 + 4.7 * wake + 1.26 * sin(wind.y * 1.9 + 1.82 * warp);
            let lee = fract(ripple_phase * 0.15915494);
            let windward = smoothstep(0.08, 0.81, lee) * (1.0 - smoothstep(0.81, 0.99, lee));
            let slip_face = smoothstep(0.76, 0.86, lee) * (1.0 - smoothstep(0.89, 0.99, lee));
            let ripple = windward * (0.52 + 0.48 * grain);
            let bedding = abs(fract(wind.y * 2.2 + warp * 1.02 + wake * 0.31) - 0.5);
            let iron_lamina = (1.0 - smoothstep(0.016, 0.068, bedding)) * smoothstep(0.33, 0.71, wake);
            let bedrock = mix(pal.floor_a.rgb, pal.wall_b.rgb * 0.82, fbm(wp * 1.2)) * (1.0 - 0.35 * iron_lamina);
            let sand = mix(pal.floor_b.rgb * 0.83, pal.moss.rgb * 0.90, ripple * 0.59 + 0.14);
            ground = mix(bedrock, sand, drift_mask) * (0.90 + 0.18 * grain);
            ground *= 1.0 - 0.20 * slip_face * drift_mask;
            let crack_d = abs(fbm(wp * vec3(1.5, 0.0, 1.5) + vec3(2.0, 0.0, 8.0)) - 0.5);
            let crack_seg = smoothstep(0.50, 0.76, fbm(wp * vec3(1.1, 0.0, 1.1) + vec3(13.0, 0.0, 5.0)));
            let crack = smoothstep(0.016, 0.003, crack_d) * crack_seg * (1.0 - drift_mask * 0.9);
            ground *= 1.0 - 0.38 * crack;
            let ripple_slope = cos(ripple_phase) * drift_mask;
            detail_grad += vec3(ripple_slope * 0.85, 0.0, ripple_slope * 0.50) * 1.45 * floor_w;
            roughness_override = mix(0.90, 0.95, drift_mask);
        }
    }
    @if(!CAVE_SCULPTED_ONLY)
    case 10: {
        // Overgrown mossy granite barrow/crypt: coarse speckled granite blocks
        // (quartz/feldspar/biotite grain) with lush emerald moss in joints.
        let face_u = select(wp.x, wp.z, abs(n.x) > abs(n.z));
        let u_axis = select(vec3(1.0, 0.0, 0.0), vec3(0.0, 0.0, 1.0), abs(n.x) > abs(n.z));
        let speckle_hi = smoothstep(0.76, 0.92, vnoise(wp * 26.0));
        let speckle_lo = smoothstep(0.76, 0.92, vnoise(wp * 24.0 + vec3(7.3, 2.1, 4.9)));
        let moss_zone = fbm(wp * 0.65 + vec3(5.2, 1.4, 8.3)) + (macro_var - 0.5) * 0.30;
        let grain_uv = mix(vec2(face_u, wp.y), wp.xz, floor_w) * 5.7;
        let inclusion = nearest_stone(grain_uv + vec2(0.19, 0.43));
        let grain_id = inclusion.distances_and_tint.z;
        let orientation = grain_id * 5.4;
        let crystal_axes = mat2x2<f32>(vec2(cos(orientation), sin(orientation)),
            vec2(-sin(orientation), cos(orientation)));
        let grain_local = crystal_axes * inclusion.offset;
        let section = max(abs(grain_local.x) * 0.67, abs(grain_local.y + 0.21 * grain_local.x) * 1.62);
        let coarse_grain = vnoise(wp * vec3(1.43, 1.10, 1.63) + vec3(8.1, 4.7, 3.2));
        let feldspar = (1.0 - smoothstep(0.073, 0.11 + 0.071 * coarse_grain, section))
            * smoothstep(0.34, 0.70, grain_id) * (0.44 + 0.56 * smoothstep(0.30, 0.66, coarse_grain));
        let biotite = (1.0 - smoothstep(0.042, 0.099, section)) * (1.0 - smoothstep(0.17, 0.40, grain_id));
        let mineral = mix(vec3(0.46, 0.28, 0.23), vec3(0.71, 0.63, 0.55), grain_id);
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
            stone = mix(stone, mineral, 0.80 * feldspar);
            stone *= (1.0 - 0.32 * speckle_lo) * (1.0 - 0.63 * biotite);
            let bevel = 0.86 + 0.14 * smoothstep(0.015, 0.075, dist);
            let mortar = pal.wall_a.rgb * 0.32;
            wall = mix(mortar, stone * bevel, joint);
            let base_damp = smoothstep(cave.player.w + 0.85, cave.player.w - 0.05, wp.y);
            let colony = smoothstep(0.35, 0.63, moss_zone + base_damp * 0.10);
            let wall_moss = colony * smoothstep(0.46, 0.72, moss_zone + (1.0 - joint) * 0.35 + base_damp * 0.25);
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
            slab = mix(slab, mineral, 0.84 * feldspar);
            slab *= (1.0 - 0.28 * speckle_lo) * (1.0 - 0.61 * biotite);
            ground = mix(pal.floor_a.rgb * 0.36, slab, joint);
            let colony = smoothstep(0.35, 0.63, moss_zone);
            let floor_moss = colony * smoothstep(0.50, 0.77, moss_zone + (1.0 - joint) * 0.42)
                * (0.57 + 0.43 * (1.0 - smoothstep(0.04, 0.27, dist)));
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
    @if(!CAVE_SCULPTED_ONLY)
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
            let pin = vec2(fu - select(0.09, 0.91, fu > 0.5),
                (fv - select(0.12, 0.88, fv > 0.5)) * (plate_h / plate_w));
            let radius = length(pin);
            let rivet = 1.0 - smoothstep(0.025, 0.044, radius);
            let collar = 1.0 - smoothstep(0.039, 0.062, radius);
            let edge_near = 1.0 - smoothstep(0.02, 0.16, min(min(fu, 1.0 - fu), min(fv, 1.0 - fv)));
            let lower_stud = vec2(abs(pin.x), fv - 0.88);
            let tail = clamp(-lower_stud.y / (0.16 + 0.28 * plate_tone), 0.0, 1.0);
            let rust_width = 0.036 * (1.0 - tail) + 0.009;
            let stain = (1.0 - smoothstep(rust_width * 0.42, rust_width + 0.008, lower_stud.x))
                * (1.0 - tail) * (1.0 - smoothstep(0.01, 0.06, lower_stud.y));
            let rust = max(smoothstep(0.56, 0.78, patina_n + edge_near * 0.25),
                stain * smoothstep(0.35, 0.68, patina_n + 0.13 * plate_tone));
            let verdigris = smoothstep(0.66, 0.84, fbm(wp * 1.8 + vec3(15.0, 4.0, 2.0))) * (1.0 - rust);
            iron = mix(iron, pal.accent.rgb, rust * 0.62);
            iron = mix(iron, pal.moss.rgb, verdigris * 0.45);
            // The head stands proud of its darker punched collar. Keeping rust
            // below the fastener leaves a worn cap where the light can catch.
            iron *= 1.0 - 0.44 * collar;
            let crown = smoothstep(-0.023, 0.020, pin.y - 0.56 * pin.x);
            let stud_metal = mix(iron * 0.93, iron * 1.49 + vec3(0.085, 0.083, 0.074), crown);
            iron = mix(iron, stud_metal, rivet);
            wall = mix(pal.wall_a.rgb * 0.22, iron, seam);
            let bu = select(0.0, select(-1.0, 1.0, fu < 0.5), min(fu, 1.0 - fu) < 0.05);
            let bv = select(0.0, select(-1.0, 1.0, fv < 0.5), min(fv, 1.0 - fv) < 0.065);
            let dome = pin / 0.043 * rivet;
            detail_grad += (u_axis * (bu * 1.50 - dome.x) + vec3(0.0, 1.0, 0.0) * (bv * 1.50 - dome.y))
                * (1.0 - floor_w);
            roughness_override = mix(0.92, mix(0.38, 0.86, max(rust, verdigris)), seam);
            reflectance_override = mix(0.30, mix(0.74, 0.34, max(rust, verdigris)), seam);
            // Meltwater collects at the actual seam and rust pits around each stud.
            contact_height = mix(0.10, 0.46 + plate_tone * 0.16 - rust * 0.22, seam) + 0.26 * rivet;
        }
        if (floor_w > 0.0) {
            let deck = (wp.xz + vec2(0.5)) / 0.90;
            let fx = fract(deck.x);
            let fz = fract(deck.y);
            let seam = smoothstep(0.0, 0.032, fx) * smoothstep(0.0, 0.032, 1.0 - fx)
                * smoothstep(0.0, 0.032, fz) * smoothstep(0.0, 0.032, 1.0 - fz);
            // Raised diamond-tread pattern on forged deck plates.
            // Individual pressed lugs alternate direction; each has a worn
            // crown and one shaded shoulder, with unraised deck between lugs.
            let stamps = wp.xz / vec2(0.26, 0.21);
            let lug_id = floor(stamps);
            let reverse = select(-1.0, 1.0, fract((lug_id.x + lug_id.y) * 0.5) > 0.25);
            let direction = vec2(0.84, reverse * 0.54);
            let across = vec2(-direction.y, direction.x);
            let q = (fract(stamps) - vec2(0.5)) * vec2(0.26, 0.21);
            let slope = dot(q, across) / 0.028;
            let outline = abs(dot(q, direction)) / 0.109 + abs(slope);
            let tread = (1.0 - smoothstep(0.55, 1.07, outline)) * seam;
            let plate_tone = hash(vec3(floor(deck.x), 2.0, floor(deck.y)));
            var deck_col = mix(pal.floor_a.rgb, pal.floor_b.rgb, 0.30 + 0.50 * plate_tone);
            deck_col *= 0.89 + 0.31 * tread;
            deck_col += vec3(0.051, 0.056, 0.058) * tread * smoothstep(-0.46, 0.24, slope);
            let rust = smoothstep(0.58, 0.80, patina_n);
            deck_col = mix(deck_col, pal.accent.rgb, rust * 0.52);
            ground = mix(pal.floor_a.rgb * 0.22, deck_col, seam);
            let deck_height = mix(0.10, 0.38 + 0.21 * plate_tone + 0.18 * tread - 0.13 * rust, seam);
            contact_height = mix(contact_height, deck_height, floor_w);
            let bx = select(0.0, select(-1.0, 1.0, fx < 0.5), min(fx, 1.0 - fx) < 0.055);
            let bz = select(0.0, select(-1.0, 1.0, fz < 0.5), min(fz, 1.0 - fz) < 0.055);
            let lug_grad = across * sign(slope) * (1.0 - smoothstep(0.83, 1.12, outline))
                * smoothstep(0.10, 0.54, outline) * seam;
            detail_grad += vec3(bx * 1.25 + lug_grad.x, 0.0, bz * 1.25 + lug_grad.y) * floor_w;
            let floor_rough = mix(0.92, mix(0.40, 0.84, rust), seam);
            let floor_refl = mix(0.30, mix(0.72, 0.34, rust), seam);
            roughness_override = select(floor_rough, mix(roughness_override, floor_rough, floor_w), roughness_override >= 0.0);
            reflectance_override = select(floor_refl, mix(reflectance_override, floor_refl, floor_w), reflectance_override >= 0.0);
        }
    }
    @if(!CAVE_SCULPTED_ONLY)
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
            // Purplish slate cleaves along planar sheets. Only the fresh, angled
            // cut faces catch a cool highlight across the otherwise dark block.
            let site = hash(block_id + vec3(2.4, 11.8, 4.0));
            let t = coords.x - (0.19 + 0.53 * block_value);
            let reach = 1.0 - smoothstep(0.11, 0.22 + 0.18 * warmth, abs(t));
            let slope = (warmth - 0.42) * 0.94;
            let cleavage = coords.y - (0.19 + 0.58 * site) - t * slope
                + max(0.0, t - 0.03) * (site - 0.52) + (grain - 0.5) * 0.029;
            let width = (0.008 + 0.026 * site) * reach;
            let flake = (1.0 - smoothstep(width * 0.48, width + 0.006, abs(cleavage)))
                * reach * smoothstep(0.44, 0.78, site) * joint_mask;
            let fresh = mix(wall * 1.08, pal.accent.rgb * 0.76, 0.23);
            wall = mix(wall, mix(wall * 0.52, fresh, smoothstep(-0.002, width, cleavage)), flake);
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
            // Cleaved plates split from a single chipped shoulder. A short
            // mineral lip catches light where the rest of the fault darkens.
            let along_fault = coord.x - (0.17 + 0.65 * slab_val);
            let reach = 1.0 - smoothstep(0.065, 0.23 + 0.22 * slab_warm, abs(along_fault));
            let trend = (slab_warm - 0.52) * 1.65;
            let fault = coord.y - (0.22 + 0.54 * slab_warm) - along_fault * trend
                + max(0.0, along_fault - 0.035) * (slab_val - 0.37) * 0.78 + (grain - 0.5) * 0.036;
            let opening = (0.009 + 0.020 * slab_val) * reach;
            let lip = (1.0 - smoothstep(opening * 0.55, opening + 0.006, abs(fault)))
                * reach * smoothstep(0.49, 0.77, slab_val) * joint;
            let facet = mix(slab * 1.09, pal.accent.rgb * 0.65, 0.30);
            slab = mix(slab, mix(slab * 0.54, facet, smoothstep(-0.002, opening, fault)), lip);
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
    @if(!CAVE_SCULPTED_ONLY)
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
            // The mason drafted a smooth perimeter before dressing the raised
            // centre. Surviving pick marks break up across individual blocks.
            let boss = smoothstep(0.043 + 0.018 * grain, 0.085 + 0.030 * grain, distance);
            let tool = fract(face_u * 9.7 + wp.y * (2.3 + 2.0 * warmth) + 0.23 * grain);
            let picks = (1.0 - smoothstep(0.045, 0.16, min(tool, 1.0 - tool)))
                * smoothstep(0.40, 0.70, vnoise(wp * 3.5 + vec3(block_value * 8.0))) * boss;
            stone *= chisel * (0.90 + 0.16 * grain) * (1.0 - 0.22 * pit)
                * (1.08 - 0.10 * boss - 0.21 * picks);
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
            // Pale silt dries just inside the paver lip in broken crescents.
            let film = smoothstep(0.38, 0.71, weather + (grain - 0.5) * 0.38);
            let along_lip = (coord.x - (0.22 + 0.55 * slab_warm)) / (0.19 + 0.18 * slab_val);
            let crescent = max(0.0, 1.0 - along_lip * along_lip);
            let lip = select(coord.y, 1.0 - coord.y, slab_warm > 0.43);
            let sediment = (0.018 + 0.090 * crescent) * (0.60 + 0.64 * grain);
            let silt_line = (1.0 - smoothstep(0.012, 0.062, abs(lip - sediment)))
                * crescent * film * smoothstep(0.22, 0.57, slab_val);
            slab *= (0.94 + 0.12 * fine) * (1.0 - 0.34 * hairline);
            slab = mix(slab, mix(slab * 1.18, vec3(0.56, 0.50, 0.37), 0.40), silt_line * 0.67);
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
    @if(!CAVE_SCULPTED_ONLY)
    case 1, 5: {
        // Coursed stone masonry (Haunted Chapel, Rogue dungeon, Grey Nave).
        let u_axis = select(vec3(1.0, 0.0, 0.0), vec3(0.0, 0.0, 1.0), abs(n.x) > 0.5);
        let broad = fbm(wp * 0.65 + vec3(5.3, 2.1, 8.7));
        if (floor_w < 1.0) {
            let u = select(wp.x, wp.z, abs(n.x) > 0.5);
            let course_h = 0.25;
            let block_w = 0.50;
            // The bedding follows long, uneven quarry fractures. Distort the
            // shared coordinates before locating a block so its neighbors fit.
            let subsidence = vnoise(vec3(u * 0.91, wp.y * 1.40, 8.7)) - 0.5;
            let rubble = vnoise(vec3(u * 3.0, wp.y * 2.6, 4.3)) - 0.5;
            let bed_y = wp.y + 0.145 * subsidence + 0.055 * rubble;
            let row = floor(bed_y / course_h);
            let stagger = (row - floor(row * 0.5) * 2.0) * (block_w * 0.5)
                + (hash(vec3(row, 4.1, 0.0)) - 0.5) * 0.21;
            let bed_u = u + stagger + 0.096 * sin(2.7 * u + 4.6 * row)
                + (bed_y - (row + 0.5) * course_h) * 0.18;
            let col = floor(bed_u / block_w);
            let fu = fract(bed_u / block_w);
            let fv = fract(bed_y / course_h);
            let edge_wobble = (vnoise(wp * 14.0) - 0.5) * 0.025;
            let mortar_u = smoothstep(0.0, 0.048, fu + edge_wobble) * smoothstep(0.0, 0.048, 1.0 - fu - edge_wobble);
            let mortar_v = smoothstep(0.0, 0.075, fv + edge_wobble) * smoothstep(0.0, 0.075, 1.0 - fv - edge_wobble);
            let block_mask = mortar_u * mortar_v;
            let block_id = vec3(col, row, select(floor(wp.z + 0.5), floor(wp.x + 0.5), abs(n.x) > 0.5));
            let block_tone = hash(block_id);
            let block_tint = hash(block_id + vec3(11.0, 3.0, 7.0));
            let grain = 0.88 + 0.22 * vnoise(wp * 16.0);
            let pit = smoothstep(0.78, 0.92, vnoise(wp * 24.0 + vec3(9.0)));
            let bevel = 0.92 + 0.12 * smoothstep(0.74, 0.92, fv) - 0.10 * smoothstep(0.24, 0.08, fv);
            let corner = vec2(select(fu, 1.0 - fu, block_tint > 0.5),
                select(fv, 1.0 - fv, block_tone > 0.5));
            let flaw = corner.x * 1.6 + corner.y * 0.86 + (grain - 1.0) * 0.55;
            let spall = (1.0 - smoothstep(0.16, 0.235, flaw)) * smoothstep(0.46, 0.77, block_tone);
            var stone = mix(pal.wall_a.rgb, pal.wall_b.rgb, block_tone) * grain * bevel * (1.0 - 0.22 * pit);
            // Subtle cool-slate vs warm-weathered block tint variety.
            stone *= mix(vec3(0.94, 0.96, 1.04), vec3(1.05, 1.01, 0.94), block_tint);
            let cut_face = mix(pal.wall_a.rgb * 0.45, stone * 1.18, smoothstep(0.055, 0.17, flaw));
            stone = mix(stone, cut_face, spall);
            // A broken face has a broad plane above an angled flake scar.
            let rake = fv - (0.17 + 0.36 * block_tone)
                - (fu - 0.5) * (0.55 - 1.15 * block_tint) + 0.095 * (grain - 1.0);
            let flaked = smoothstep(0.38, 0.79, block_tint) * block_mask;
            stone *= 1.0 - flaked * 0.24 * (1.0 - smoothstep(-0.045, 0.025, rake));
            detail_grad += vec3(0.0, 1.0, 0.0) * flaked
                * (1.0 - smoothstep(0.016, 0.085, abs(rake))) * (1.0 - floor_w);
            let foot_damp = smoothstep(cave.player.w + 0.42, cave.player.w - 0.02, wp.y);
            let foot_grime = 1.0 - 0.24 * foot_damp * (0.6 + 0.4 * broad);
            let mortar = pal.wall_a.rgb * 0.28;
            wall = mix(mortar, stone * foot_grime, block_mask);
            // Use the visible chipped block face for material contacts as well.
            contact_height = mix(0.03, (0.25 + 0.63 * block_tone) * (1.0 - 0.44 * spall), block_mask);
            // Faint damp lichen/moss creeping into lower wall mortar joints.
            let joint_moss = (1.0 - block_mask) * foot_damp * smoothstep(0.45, 0.78, broad);
            wall = mix(wall, vec3(0.14, 0.18, 0.13), joint_moss * 0.35);
            let bu = select(0.0, select(-1.0, 1.0, fu < 0.5), min(fu, 1.0 - fu) < 0.09);
            let bv = select(0.0, select(-1.0, 1.0, fv < 0.5), min(fv, 1.0 - fv) < 0.13);
            detail_grad += (u_axis * bu + vec3(0.0, 1.0, 0.0) * bv) * 1.45 * (1.0 - floor_w);
            roughness_override = mix(0.96, 0.80, block_mask);
            // Moisture wicks up a block from the open bed and climbs higher
            // at its head joints. A thin mineral crust follows the drying edge.
            let seep = vnoise(vec3(u * 0.87, row * 0.41, 6.9));
            let source = smoothstep(0.24, 0.58, seep + 0.17 * (block_tone - 0.5));
            let toe = 1.0 - smoothstep(0.02, 0.29, min(fu, 1.0 - fu));
            let wet_line = 0.11 + source * (0.23 + 0.16 * toe)
                + 0.075 * sin(7.1 * fu + block_tint * 6.28) + 0.22 * (grain - 1.0);
            let edge = fv - wet_line;
            let lower_wall = 1.0 - smoothstep(0.35, 1.50, wp.y - cave.player.w);
            let deposit = source * block_mask * select(0.32, 1.0, mode == 5)
                * (0.15 + 0.85 * lower_wall);
            let damp = (1.0 - smoothstep(-0.035, 0.018, edge)) * deposit;
            let crystals = vnoise(vec3(u * 5.8, row * 2.7, 3.8)) + 0.20 * (block_tint - 0.5);
            let crust = (1.0 - smoothstep(0.018, 0.095, abs(edge))) * deposit
                * smoothstep(0.31, 0.58, crystals)
                * smoothstep(0.22, 0.47, broad + 0.51 * (grain - 1.0));
            wall *= vec3(1.0) - vec3(0.60, 0.51, 0.44) * damp;
            wall = mix(wall, mix(stone * 1.68, vec3(0.63, 0.61, 0.53), 0.53), crust * 0.92);
            detail_grad += vec3(0.0, -sign(edge), 0.0) * crust * (1.0 - floor_w) * 2.4;
            roughness_override = mix(roughness_override, 0.63, damp);

        }
        if (floor_w > 0.0) {
            let tile = select(0.50, 0.81, mode == 5);
            let span = select(tile, 1.38, mode == 5);
            let tz = floor(wp.z / tile);
            let stagger = (tz - floor(tz * 0.5) * 2.0) * (span * 0.5);
            let tx = floor((wp.x + stagger) / span);
            let fx = fract((wp.x + stagger) / span);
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
            // Local delamination along a selected flagstone edge reveals a
            // thin brighter facet above its shadow. Intact pavers stay smooth.
            let lip = select(fx, 1.0 - fx, slab_tint > 0.5);
            let end = select(fz, 1.0 - fz, slab_tone > 0.5);
            let cut = lip + end * (0.33 + 0.27 * slab_tint) + (broad - 0.5) * 0.16 + (grain - 1.0) * 0.17;
            let loss = 0.12 + 0.12 * slab_tone;
            let chipped_area = (1.0 - smoothstep(loss - 0.032, loss + 0.021, cut))
                * smoothstep(0.45, 0.78, slab_tone);
            let light_edge = smoothstep(loss - 0.086, loss - 0.026, cut);
            slab = mix(slab, mix(pal.floor_a.rgb * 0.42, slab * 1.16, light_edge), chipped_area);
            slab *= mix(vec3(0.95, 0.97, 1.03), vec3(1.04, 1.01, 0.95), slab_tint);
            if (mode == 5) {
                // Only selected ledger stones have a carved rim and headstone
                // device. The actual slab coordinates keep both inside its joint.
                let selected = smoothstep(0.48,0.74,slab_tint);
                let patina = smoothstep(0.30,0.67,broad + (grain-1.0)*0.20);
                let edge = min(vec2(fx,fz),1.0-vec2(fx,fz))*vec2(span,tile);
                let inset = min(edge.x,edge.y)+(broad-0.48)*0.018;
                let rim = 1.0-smoothstep(0.005,0.018,abs(inset-0.086));
                let head = vec2((fx-0.28)*span,(fz-0.50)*tile);
                let diamond = abs(head.x) + abs(head.y)*0.79;
                let device = (1.0-smoothstep(0.004,0.014,abs(diamond-0.083))) * smoothstep(0.60,0.80,slab_tone);
                let engraving = (rim + device) * selected * (0.22+patina*0.78);
                slab = mix(slab,slab*vec3(0.49,0.61,0.65),selected*(0.34+patina*0.32));
                slab *= 1.0-engraving*0.62;
                slab += vec3(0.080,0.085,0.080) * selected * patina
                    * (1.0-smoothstep(0.004,0.016,abs(inset-0.107)));
                contact_height = 0.04 + (0.42+0.29*slab_tone-engraving*0.17)*joint;
            }
            let mortar = pal.floor_a.rgb * 0.34;
            ground = mix(mortar, slab, joint);
            let bx = select(0.0, select(-1.0, 1.0, fx < 0.5), min(fx, 1.0 - fx) < 0.08);
            let bz = select(0.0, select(-1.0, 1.0, fz < 0.5), min(fz, 1.0 - fz) < 0.08);
            detail_grad += vec3(bx, 0.0, bz) * 1.15 * floor_w;
            let floor_rough = mix(0.96, mix(0.84, 0.68, smoothstep(0.35, 0.72, broad)), joint);
            roughness_override = select(floor_rough, mix(roughness_override, floor_rough, floor_w), roughness_override >= 0.0);
        }
        if (mode == 5) {
            if (floor_w < 1.0) {
                let bay = fract(dot(wp,u_axis) / 2.30) - 0.5;
                let rise = fract((wp.y + 0.51) / 2.36);
                let crown = 0.255 + 0.127 * (1.0 - pow(min(abs(bay) / 0.385, 1.0), 1.35));
                let opening = select(abs(abs(bay)-0.385), abs(rise-crown),
                    rise > 0.255 && abs(bay) < 0.385);
                let worn = 0.49 + 0.42 * broad;
                let hollow = (1.0-smoothstep(0.009,0.028,opening)) * worn;
                let lip = (1.0-smoothstep(0.009,0.021,abs(opening-0.035))) * worn;
                let below = (1.0-smoothstep(0.35,0.42,abs(bay))) * (1.0-smoothstep(crown-0.02,crown+0.01,rise));
                wall = wall * (1.0 - 0.52*hollow - 0.16*below)
                    + vec3(0.082,0.095,0.100) * lip;
                detail_grad += (u_axis * sign(bay) + vec3(0.0,0.85,0.0)) * (lip-hollow) * 1.8;
            }
        }
    }
    @if(!CAVE_SCULPTED_ONLY)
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
            let figure = timber_figure(vec2(fu, fv), plank_id, warp);
            let grain = 1.0 - figure.x;
            let fine_fiber = vnoise(vec3(u * 6.0, wp.y * 38.0, 0.0));
            let knot = figure.y;
            // Subtle forged nail pegs near butt joints.
            let nail_x = min(abs(fu - 0.055), abs(fu - 0.945));
            let nail_y = min(abs(fv - 0.28), abs(fv - 0.72));
            let nail = smoothstep(0.018, 0.008, length(vec2(nail_x * 2.5, nail_y * 0.55)));
            var wood = mix(pal.wall_a.rgb, pal.wall_b.rgb, plank_tone)
                * (0.82 + 0.22 * grain + 0.08 * fine_fiber);
            wood *= mix(vec3(0.92, 0.95, 1.00), vec3(1.08, 1.00, 0.90), plank_warm);
            wood *= mix(vec3(1.0), vec3(0.78, 0.64, 0.56), figure.x * 0.67);
            wood *= 1.0 - 0.53 * knot;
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
            let figure = timber_figure(vec2(fx, fz), board_id, warp);
            let grain = 1.0 - figure.x;
            let fine_fiber = vnoise(vec3(wp.x * 5.0, 0.0, wp.z * 36.0));
            let wear = fbm(wp * 0.7 + vec3(2.0, 0.0, 9.0));
            let nail_x = min(abs(fx - 0.05), abs(fx - 0.95));
            let nail_z = min(abs(fz - 0.28), abs(fz - 0.72));
            let nail = smoothstep(0.018, 0.008, length(vec2(nail_x * 2.8, nail_z * 0.55)));
            var wood = mix(pal.floor_a.rgb, pal.floor_b.rgb, board_tone)
                * (0.82 + 0.22 * grain + 0.08 * fine_fiber);
            wood *= mix(vec3(0.93, 0.96, 1.01), vec3(1.07, 1.00, 0.91), board_warm);
            wood *= mix(vec3(1.0), vec3(0.77, 0.61, 0.50), figure.x * (0.84 - 0.32 * wear));
            wood *= (0.90 + 0.19 * wear) * (1.0 - 0.48 * figure.y);
            wood = mix(wood, vec3(0.05, 0.045, 0.04), nail * 0.75);
            let seam = pal.floor_a.rgb * 0.26;
            ground = mix(seam, wood, board_mask);
            wet = (0.16 + 0.18 * smoothstep(0.35, 0.75, wear)) * board_mask;
            let bz = select(0.0, select(-1.0, 1.0, fz < 0.5), min(fz, 1.0 - fz) < 0.09);
            let bx = select(0.0, select(-1.0, 1.0, fx < 0.5), min(fx, 1.0 - fx) < 0.03);
            // Drying cups wide boards across the grain. An occasional board
            // crowns instead, with twist strongest towards its unsecured ends.
            let across = fz * 2.0 - 1.0;
            let along = fx * 2.0 - 1.0;
            let cup = mix(1.1, 2.8, board_warm) * select(1.0, -0.72, board_tone < 0.27);
            let twist = (board_tone - 0.5) * along * 1.4;
            let board_slope = (cup * across + twist) * board_mask;
            detail_grad += vec3(bx, 0.0, bz + (grain - 0.5) * 0.30) * 1.15 * floor_w;
            detail_grad.z += board_slope * floor_w;
            let floor_rough = mix(0.92, 0.50 + 0.18 * (1.0 - grain), board_mask);
            roughness_override = select(floor_rough, mix(roughness_override, floor_rough, floor_w), roughness_override >= 0.0);
        }
    }
    @if(!CAVE_SCULPTED_ONLY)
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
            let catchment = vec2(0.41 * wp.x + 0.21 * wp.z, 0.59 * wp.z - 0.11 * wp.x);
            let terrace_field = 0.35 * vnoise(vec3(catchment, 3.62))
                + 0.46 * vnoise(wp * 0.36 + vec3(19.0, 1.0, 7.0)) + 0.12;
            let pool = smoothstep(0.44, 0.62, terrace_field);
            // Stepped travertine rim rings around damp pools.
            let rim_wave = fract(terrace_field * 6.2);
            let pore = vnoise(wp * 12.9);
            let width = 0.042 + 0.067 * pore;
            let rim_crest = 1.0 - smoothstep(width * 0.36, width, abs(rim_wave - 0.38));
            let grit = smoothstep(0.72, 0.88, vnoise(wp * 11.0)) * (1.0 - pool * 0.7);
            // Short, organically segmented karst dissolution crevices (no looping isolines).
            let crack_d = abs(fbm(wp * vec3(1.6, 0.0, 1.6) + vec3(5.0, 0.0, 2.0)) - 0.5);
            let crack_seg = smoothstep(0.54, 0.78, fbm(wp * vec3(1.1, 0.0, 1.1) + vec3(17.0, 0.0, 9.0)));
            let fissure = smoothstep(0.015, 0.002, crack_d) * crack_seg * (1.0 - pool * 0.85);
            ground = mix(pal.floor_a.rgb, pal.floor_b.rgb, smoothstep(0.22, 0.78, broad));
            // Rimstone has a chalky upper lip and a shadow on the pool side.
            // Its edge disappears where dry sediment has filled a basin.
            let bank = smoothstep(0.38, 0.59, broad) * (0.65 + 0.35 * strata_warp);
            let edge = rim_crest * bank;
            let toe = (1.0 - smoothstep(0.014, 0.082, abs(rim_wave - 0.49))) * bank;
            ground *= 1.0 - 0.29 * toe;
            ground = mix(ground, mix(pal.accent.rgb, vec3(0.64, 0.61, 0.47), 0.52), edge * 0.64);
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
            let rim_slope = sign(rim_wave - 0.38) * (edge + toe) * 1.9;
            detail_grad += vec3(rim_slope * 0.6, 0.0, -rim_slope * 0.6) * 0.85 * floor_w;
            let floor_rough = mix(0.76, 0.18, wet);
            roughness_override = select(floor_rough, mix(roughness_override, floor_rough, floor_w), roughness_override >= 0.0);
            let floor_refl = mix(0.32, 0.64, wet);
            reflectance_override = select(floor_refl, mix(reflectance_override, floor_refl, floor_w), reflectance_override >= 0.0);
        }
    }
    @if(!CAVE_SCULPTED_ONLY)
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
            contact_height = 0.40 + 0.34 * broad - 0.29 * crack - 0.11 * col_joint;
        }
        if (floor_w > 0.0) {
            // Patchy domain-warped pahoehoe lava lobes blended with cooled
            // vesicular basalt plates (no uniform diagonal zebra striping).
            let warp_x = fbm(wp * 0.85 + vec3(1.7, 0.0, 4.3));
            let warp_z = fbm(wp * 0.85 + vec3(9.4, 0.0, 2.1));
            // Irregular flow fronts pass through the room continuously. Ropy
            // folds survive in compressed stretches and break into clinker downstream.
            let flow = vec2(wp.x * 0.43 + wp.z * 0.28, wp.z * 0.41 - wp.x * 0.29);
            let bend = vnoise(vec3(flow * 0.85, 5.61));
            let crossflow = flow.y + (bend - 0.5) * 1.64 + 0.24 * sin(flow.x * 1.7 + warp_x * 2.0);
            let radial = crossflow * 32.0 + warp_z * 3.1;
            let rope_raw = sin(radial) * 0.5 + 0.5;
            let compression = vnoise(vec3(flow.x * 1.35, flow.y * 1.88, 2.11));
            let flow_mask = smoothstep(0.42, 0.69, compression + 0.14 * (warp_z - 0.5));
            let rope = mix(0.34 + 0.36 * warp_z, 0.28 + 0.43 * rope_raw, flow_mask);
            let trough = (1.0 - smoothstep(0.02, 0.27, rope_raw)) * flow_mask;
            // Segmented basalt cooling fractures.
            let crack_n = abs(fbm(wp * vec3(2.3, 0.0, 2.3) + vec3(8.0, 0.0, 3.0)) - 0.5);
            let crack_seg = smoothstep(0.42, 0.72, fbm(wp * vec3(1.2, 0.0, 1.2) + vec3(21.0, 0.0, 13.0)));
            let crack = smoothstep(0.028, 0.004, crack_n) * crack_seg;
            ground = mix(pal.floor_a.rgb, pal.floor_b.rgb, rope);
            // The leading face of a pressure fold catches the light; the
            // trailing fold is matte and undercut. Keep clear runs between lobes.
            let fold = smoothstep(0.34, 0.76, rope_raw) * flow_mask;
            let lip = smoothstep(0.16, 0.48, rope_raw) * (1.0 - smoothstep(0.56, 0.80, rope_raw))
                * smoothstep(-0.08, 0.56, cos(radial)) * flow_mask;
            let joints = stone_cells(vec2(flow.x * 2.3, flow.y * 2.7) + vec2(warp_x, warp_z) * 0.39);
            let clinker = (1.0 - smoothstep(0.014, 0.060, joints.y)) * (1.0 - flow_mask)
                * smoothstep(0.26, 0.63, warp_z);
            ground *= (1.0 - 0.24 * trough) * (1.0 - 0.48 * max(crack, clinker)) * (0.84 + 0.22 * pits);
            ground = mix(ground, ground * vec3(1.14, 1.22, 1.28) + vec3(0.025, 0.032, 0.039), fold * 0.80);
            ground += vec3(0.030, 0.033, 0.039) * lip;
            // Powdery pale-grey volcanic ash settling in troughs and cracks.
            let ash_patch = smoothstep(0.52, 0.76, fbm(wp * 0.9 + vec3(12.0, 0.0, 5.0)));
            let ash = ash_patch * (0.28 + 0.72 * max(trough, crack));
            ground = mix(ground, vec3(0.24, 0.24, 0.25), ash * 0.52);
            // Sparse oxidized iron-sienna crust along fractured ridges.
            let rust = smoothstep(0.64, 0.82, fbm(wp * 1.6 + vec3(3.0, 0.0, 11.0))) * (1.0 - ash);
            ground = mix(ground, pal.accent.rgb, rust * 0.42);
            let rope_slope = cos(radial) * flow_mask;
            let crease = vec3(-0.58, 0.0, 0.81) * rope_slope * 0.87;
            detail_grad += (crease + vec3(pits - 0.5, 0.0, pits - 0.5) * 0.58) * floor_w;
            // Glassy cooled-lava sheen on rope crests, ultra-matte ash in crevices.
            let crest_glint = smoothstep(0.58, 0.92, rope_raw) * flow_mask * (1.0 - ash) * (1.0 - rust);
            let lava_height = 0.35 + 0.32 * rope + 0.16 * warp_z - 0.26 * max(trough, crack);
            contact_height = mix(contact_height, lava_height, floor_w);
            let floor_rough = mix(0.92, 0.42, crest_glint);
            let floor_refl = mix(0.28, 0.58, crest_glint);
            roughness_override = select(floor_rough, mix(roughness_override, floor_rough, floor_w), roughness_override >= 0.0);
            reflectance_override = select(floor_refl, mix(reflectance_override, floor_refl, floor_w), reflectance_override >= 0.0);
        }
    }
    default: {
        // Short quartz seams in the sculpted bedrock are exposed along sheared
        // faces and disappear under moss and loose deposits.
        let weather = vnoise(wp * 1.54 + vec3(7.2, 3.1, 6.4));
        let exposed = smoothstep(0.39, 0.65, weather);
        var fissure = 0.0;
        var quartz = 0.0;
        // Both terms vanish under sediment. Skip the warp samples and
        // joint search together on these sheltered patches.
        if (exposed > 0.0) {
            let face_u = select(wp.x, wp.z, abs(n.x) > abs(n.z));
            let cut = mix(vec2(face_u, wp.y), wp.xz, floor_w);
            let warp = vec2(vnoise(wp * 0.86), vnoise(wp * 0.91 + 4.3));
            let gap = bedrock_gap(cut * vec2(0.72, 0.88) + (warp - 0.5) * 0.57);
            fissure = (1.0 - smoothstep(0.012, 0.070, gap)) * exposed;
            // Both sides of a vein share its mineral supply. The nearest
            // stone's tint jumps at the joint, right where the vein peaks.
            let mineral = smoothstep(0.51, 0.73, mix(weather, warp.x, 0.36));
            quartz = (1.0 - smoothstep(0.004, 0.078, gap)) * mineral * exposed;
        }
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
            wall *= (0.61 + 0.29 * broad) * (1.0 - 0.60 * fissure);
            wall = mix(wall, vec3(0.61, 0.60, 0.56), quartz * (0.66 + 0.32 * strata));
            detail_grad += vec3(0.0, cos(strata_phase) * 0.8, 0.0) * (1.0 - floor_w);
        }
        if (floor_w > 0.0) {
            let fields = floor_color_fields(wp);
            let rock_mix = fields.x;
            let grain = floor_grain(wp);
            let fine_grit = grain.x;
            ground = mix(pal.floor_a.rgb, pal.floor_b.rgb, rock_mix);
            // Subtle cool slate vs warm ochre earth patches so the cavern floor feels layered.
            ground *= mix(vec3(0.91, 0.93, 1.00), vec3(1.06, 0.98, 0.90), fields.y);
            let loose = smoothstep(0.42, 0.66, fbm(wp * 0.9 + vec3(3.0, 0.0, 8.0)));
            let gravel = smoothstep(0.72, 0.86, grain.y) * loose;
            ground = mix(ground, ground * 1.32 + vec3(0.025), gravel * 0.52);
            ground *= 0.90 + 0.18 * fine_grit;
            // Natural segmented rock fractures with tapered ends rather than closed loops.
            let crack_warp = rock_mix * 0.04;
            let plates = abs(fbm(wp * vec3(1.15, 0.0, 1.15) + vec3(0.0, 2.0, 0.0)) - 0.5) + crack_warp * 0.35;
            let crack_seg = smoothstep(0.48, 0.74, vnoise(wp * 0.85 + vec3(4.0, 0.0, 13.0)));
            let crack = smoothstep(0.022, 0.003, plates) * (1.0 - loose) * crack_seg;
            ground *= 1.0 - 0.48 * crack;
            ground *= 0.84 + 0.32 * fields.z;
            // Damp rock carries a thin stain between denser tufts. Growth
            // collects in sheltered cracks and breaks around loose gravel.
            let damp = smoothstep(0.525, 0.655, fbm(wp * 0.8 + vec3(7.3, 1.1, 4.2)));
            let colony = grain.z;
            let shelter = 0.16 * max(crack, fissure) - 0.22 * gravel;
            let tuft = smoothstep(0.36, 0.61, mix(colony, fine_grit, 0.46) + shelter);
            moss = damp * (0.19 + 0.81 * tuft);
            let moss_hue = pal.moss.rgb * (0.66 + 0.54 * fine_grit);
            ground = mix(ground, moss_hue, moss);
            ground *= (0.53 + 0.32 * rock_mix) * (1.0 - 0.58 * fissure * (1.0 - 0.78 * loose));
            let vein = quartz * (1.0 - 0.87 * moss) * (1.0 - 0.64 * loose);
            ground = mix(ground, vec3(0.48, 0.46, 0.40), vein * (0.55 + 0.40 * fine_grit));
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
        contact_height,
        exposed_root,
        root_slope,
    );
}

@if(!CAVE_SCULPTED_ONLY && !CAVE_DIFFUSE)
fn surface_height(mode: i32, wp: vec3<f32>, n: vec3<f32>, floor_w: f32) -> f32 {
    let face_u = select(wp.x, wp.z, abs(n.x) > 0.5);
    switch (mode) {
    case 1, 5: {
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
    case 6, 7, 14: {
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


// Advect a broad bank and fold a finer density field through it. Both
// passes sample the same volume, including where a wall meets the floor.
@if(CAVE_DIFFUSE && !CAVE_SCULPTED_ONLY)
struct PickedRecipe {
    sample: SurfaceSample,
    /// The secondary rock of a mixed material.
    second: bool,
}

@if(CAVE_DIFFUSE && !CAVE_SCULPTED_ONLY)
fn pick_recipe(
    wp: vec3<f32>,
    n: vec3<f32>,
    floor_w: f32,
    mix_uv: vec2<f32>,
    cross_section: bool,
) -> PickedRecipe {
    var picked: PickedRecipe;
    var recipe = i32(round(cave.light.w));
    var pal = SurfacePalette(
        cave.wall_a,
        cave.wall_b,
        cave.floor_a,
        cave.floor_b,
        cave.moss,
        cave.accent,
    );
    var rim = 0.0;
    if (cave.mix_meta.x >= 0.0) {
        let share = clamp(mix_uv.x, 0.0, 1.0);
        // Zero at either end, where the neighbouring cell is one rock.
        let blend = 4.0 * share * (1.0 - share);
        // The covering material gathers low on a wall.
        let settle = (0.5 - clamp(mix_uv.y, 0.0, 1.0)) * (1.0 - floor_w) * sign(cave.mix_meta.z);
        let ragged = fbm(wp * 1.7 + vec3(3.7, 0.4, 9.1)) - 0.5;
        let contact = share - 0.5 + blend * (1.1 * ragged + 0.16 * settle);
        if (contact > 0.0) {
            recipe = i32(round(cave.mix_meta.x));
            pal = SurfacePalette(
                cave.wall_a2,
                cave.wall_b2,
                cave.floor_a2,
                cave.floor_b2,
                cave.moss2,
                cave.accent2,
            );
            picked.second = true;
        }
        rim = blend * (1.0 - smoothstep(0.0, 0.07, abs(contact)));
    }
    if (!cross_section) {
        // Modes 0 through 7 have no room-scale weathering.
        var macro_var = 0.5;
        if (recipe >= 8) {
            macro_var = fbm(wp * 0.18 + vec3(3.7, 0.4, 9.1));
        }
        picked.sample = eval_surface(recipe, pal, wp, n, floor_w, macro_var);
        picked.sample.color *= 1.0 - 0.34 * rim;
    }
    return picked;
}

// Caps, crystals, timber and roots are told apart by the owner tag, not by
// the recipe, and replace some or all of its channels.
fn dress_tagged(
    sample: SurfaceSample,
    tag: vec2<f32>,
    wp: vec3<f32>,
    n: vec3<f32>,
    cross_section: bool,
) -> SurfaceSample {
    var color = sample.color;
    var fleck = sample.fleck;
    var moss = sample.moss;
    var wet = sample.wet;
    var root_slope = sample.root_slope;
    var detail_grad = sample.detail_grad;
    var roughness_override = sample.roughness_override;
    var reflectance_override = sample.reflectance_override;
    let cap_tag = tag.x;
    let inferred_tag = tag.y;
    let relief_tag = inferred_tag > 0.125 && inferred_tag < 0.375;
    let is_bark = cap_tag < 0.03125 && relief_tag;
    if (cap_tag >= 0.03125 && cap_tag <= 0.125 && relief_tag) {
        // Flat prism normals carry the cleaved faces through the torch lighting.
        let tip = smoothstep(0.22, 0.85, n.y);
        color = mix(vec3(0.24, 0.105, 0.33), vec3(0.55, 0.36, 0.67), tip);
        roughness_override = 0.32;
        reflectance_override = 0.52;
        detail_grad = vec3(0.0);
        root_slope = vec3(0.0);
        wet = 0.0;
        moss = 0.0;
        fleck = 0.0;
    }
    if (cap_tag <= 0.125 && inferred_tag > 0.62501) {
        let iron = inferred_tag > 0.90625;
        let cover = clamp((inferred_tag - 0.625) * 4.0, 0.0, 1.0);
        let lengthwise = smoothstep(0.012, 0.050, cap_tag);
        let upright = vec3(wp.x * 25.0, wp.y * 1.5, wp.z * 25.0);
        let rail = vec3((wp.x + wp.z) * 1.8, wp.y * 27.0, (wp.x - wp.z) * 3.0);
        let fibres = vnoise(mix(upright, rail, lengthwise));
        let wood = mix(vec3(0.12, 0.070, 0.039), vec3(0.34, 0.22, 0.126), fibres);
        color = mix(color, select(wood, vec3(0.16, 0.17, 0.18), iron), cover);
        fleck *= 1.0 - cover;
        wet *= 1.0 - cover;
        moss *= 1.0 - cover;
        detail_grad *= 1.0 - cover;
        root_slope *= 1.0 - cover;
        roughness_override = mix(select(0.88, roughness_override, roughness_override >= 0.0), select(0.88, 0.56, iron), cover);
        reflectance_override = mix(select(0.30, reflectance_override, reflectance_override >= 0.0), select(0.24, 0.6, iron), cover);
    }
    if (is_bark) {
        let grain = vnoise(wp * 10.0 + vec3(5.7,2.3,1.9));
        let fibre = vnoise(wp * vec3(24.0, 6.0, 18.0));
        color = mix(vec3(0.075,0.043,0.024),vec3(0.29,0.19,0.105),0.64*grain+0.36*fibre);
        fleck = 0.0;
        wet = 0.0;
        moss = 0.0;
        detail_grad = vec3(0.0);
        root_slope = vec3(0.0);
        roughness_override = 0.89;
        reflectance_override = 0.27;
    }
    if (cross_section) {
        root_slope = vec3(0.0);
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
    var dressed = sample;
    dressed.color = color;
    dressed.fleck = fleck;
    dressed.moss = moss;
    dressed.wet = wet;
    dressed.root_slope = root_slope;
    dressed.detail_grad = detail_grad;
    dressed.roughness_override = roughness_override;
    dressed.reflectance_override = reflectance_override;
    return dressed;
}

fn grounded(wp: vec3<f32>, floor_w: f32) -> f32 {
    // Per-cell ground-contact occlusion at wall-floor junctions so pits,
    // balconies, and multi-level rooms ground cleanly independent of player elevation.
    let local_floor_y = floor(wp.y + 0.5) - 0.5;
    let ground_contact = smoothstep(local_floor_y + 0.36, local_floor_y - 0.04, wp.y) * (1.0 - floor_w);
    return 1.0 - 0.18 * ground_contact;
}

// The facets carry fine grain plus the recipe's own mortar bevels, plank seams,
// lava ridges and flowstone flutes, so torchlight rakes across every surface.
fn bumped(mode: i32, floor_w: f32, grain: vec3<f32>, detail_grad: vec3<f32>) -> vec3<f32> {
    let bump_scale = select(mix(0.05, 0.03, floor_w), 0.016,
                            mode == 1 || mode == 2 || mode == 5 || mode == 6 || mode == 7 || mode == 10 || mode == 11);
    return grain * bump_scale + detail_grad * 0.14;
}

struct Dab {
    @builtin(position) clip: vec4<f32>,
    @location(0) world: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) owner: vec2<f32>,
    @location(3) mix_uv: vec2<f32>,
}

struct Paint {
    /// rgb: color; a: one where a mixed material shows its second rock.
    @location(0) color: vec4<f32>,
    /// rgb: bumped normal; a: moss on floors, mineral flecks on walls.
    @location(1) relief: vec4<f32>,
}

@if(CAVE_PAINT)
@vertex
fn paint_vertex(
    @location(0) at: vec2<f32>,
    @location(1) world: vec3<f32>,
    @location(2) normal: vec3<f32>,
    @location(3) owner: vec2<f32>,
    @location(4) mix_uv: vec2<f32>,
) -> Dab {
    return Dab(vec4(at, 0.0, 1.0), world, normal, owner, mix_uv);
}

// Everything about a rock face that neither light, camera nor cutaway changes.
@if(CAVE_PAINT)
@fragment
fn paint_fragment(in: Dab) -> Paint {
    let wp = in.world;
    let n = normalize(in.normal);
    let floor_w = smoothstep(0.55, 0.85, n.y);
    let tag = in.owner - floor(in.owner + vec2(0.015625));
    let is_cap = tag.x > 0.125 && tag.x < 0.375;
    let is_inferred = tag.x <= 0.125 && tag.y > 0.375 && tag.y < 0.5625;
    let cross_section = is_cap || is_inferred;
    let picked = pick_recipe(wp, n, floor_w, in.mix_uv, cross_section);
    var sample = picked.sample;
    sample.color *= grounded(wp, floor_w);
    sample = dress_tagged(sample, tag, wp, n, cross_section);
    let mode = i32(round(cave.light.w));
    let grain_slope = textureSampleLevel(cave_sums, cave_noise_sampler, wp * 0.25, 0.0).gba;
    let slope = bumped(mode, floor_w, (grain_slope * 2.0 - 1.0) * 12.0, sample.detail_grad)
        + sample.root_slope;
    let bent = normalize(n - (slope - n * dot(slope, n)));
    let glow = mix(sample.fleck, sample.moss, floor_w);
    return Paint(
        vec4(sample.color, select(0.0, 1.0, picked.second)),
        vec4(bent * 0.5 + 0.5, glow),
    );
}

// Light, haze and the cutaway change slowly enough to work out at the corners
// of these small triangles. A small GPU then only reads the paint and weighs it
// per pixel, and without a discard it can skip rock hidden behind nearer rock.
@if(!PREPASS_PIPELINE && CAVE_PAINTED)
struct PaintedRock {
    @builtin(position) position: vec4<f32>,
    /// xy: place on the shared texture; z: mist; w: distance from the eye.
    @location(0) place: vec4<f32>,
    /// Shade, with a the light and memory mask.
    @location(1) shade: vec4<f32>,
    /// xyz: normal; w: height.
    @location(2) normal: vec4<f32>,
    /// See `Lamplight` in lamps.wesl.
    @location(3) glow: vec3<f32>,
    @location(4) toward: vec3<f32>,
}

@if(!PREPASS_PIPELINE && CAVE_PAINTED)
@group(constants::MATERIAL_BIND_GROUP) @binding(108) var rock_lamps: texture_2d<f32>;

// Every triangle lies wholly above or wholly below the cut, so all three of
// its corners agree. See `split_at` in atlas.rs and discard_cutaway above.
@if(!PREPASS_PIPELINE && CAVE_PAINTED)
fn cut_away(uv: vec2<f32>, above: bool) -> bool {
    if (cave.cut_origin.w < 0) { return false; }
    let tile_f = floor(uv + vec2(0.015625));
    let owner = vec2<i32>(tile_f);
    let tag = uv - tile_f;
    let clipped = cut_column(owner);
    if (tag.x > 0.375) {
        var sides = array<vec2<i32>, 4>(vec2<i32>(1,0), vec2<i32>(-1,0), vec2<i32>(0,1), vec2<i32>(0,-1));
        let neighbour = owner + sides[clamp(i32(round(tag.y * 8.0)), 0, 3)];
        return clipped || !above || !cut_column(neighbour);
    }
    if (tag.x > 0.125) { return !clipped; }
    return clipped && above;
}

@if(!PREPASS_PIPELINE && CAVE_PAINTED)
@vertex
fn painted_vertex(input: Vertex) -> PaintedRock {
    var out: PaintedRock;
    let v = decompress_vertex(input, input.instance_index);
    // The placer adds two to the first coordinate of rock above the cut.
    let above = v.uv_b.x > 1.5;
    if (cut_away(v.uv, above)) {
        // Three equal corners cover no pixel.
        out.position = vec4(2.0, 2.0, 2.0, 1.0);
        return out;
    }
    let world_from_local = mesh_functions::get_world_from_local(input.instance_index);
    let wp = mesh_functions::mesh_position_local_to_world(world_from_local, vec4<f32>(v.position, 1.0)).xyz;
    let n = normalize(mesh_functions::mesh_normal_local_to_world(v.normal, input.instance_index));
    out.position = position_world_to_clip(wp);
    out.shade = v.color;
    out.normal = vec4(n, wp.y);

    let mode = i32(round(cave.light.w));
    let haze_strength = select(cave.wall_a.w, max(cave.wall_a.w, 0.45), mode == 5);
    var mist = 0.0;
    if (haze_strength > 0.01) {
        let wisp = fbm(wp * 0.9 + vec3(3.0, 1.5, 6.0));
        mist = clamp(haze_strength * (0.55 + 0.35 * smoothstep(cave.player.w, cave.player.w + 1.6, wp.y) + 0.18 * wisp), 0.0, 0.58);
    }
    out.place = vec4(v.uv_b.x - select(0.0, 2.0, above), v.uv_b.y, mist,
        distance(wp, view_bindings::view.world_position.xyz));

    // Remembered rock keeps no lamplight.
    if (v.color.a >= 0.25) {
        let lamps = lamplight(rock_lamps, wp);
        out.glow = lamps.glow;
        out.toward = lamps.toward;
    }
    return out;
}

// The recipe has already run on this face's square of the shared texture. Add
// only what changes from frame to frame: haze, cut wall tops, light and fog.
@if(!PREPASS_PIPELINE && CAVE_PAINTED)
@fragment
fn painted_fragment(in: PaintedRock) -> FragmentOutput {
    let n = in.normal.xyz;
    let floor_w = smoothstep(0.55, 0.85, n.y);
    let paint = textureSampleLevel(rock_paint, rock_paint_sampler, in.place.xy, 0.0);
    let relief = textureSampleLevel(rock_relief, rock_paint_sampler, in.place.xy, 0.0);
    // No normal is all zeros: this face found no room and shows plain rock.
    let bare = dot(relief.rgb, vec3(1.0)) < 0.1;
    let plain = mix(mix(cave.wall_a.rgb, cave.wall_b.rgb, 0.5),
        mix(cave.floor_a.rgb, cave.floor_b.rgb, 0.5), floor_w);
    var color = mix(select(paint.rgb, plain, bare), vec3(0.58, 0.62, 0.69), in.place.z);
    let cut_top = floor_w * smoothstep(cave.player.w + 1.5, cave.player.w + 1.7, in.normal.w);
    let cap_dark = mix(vec3(0.022, 0.021, 0.028), cave.wall_a.rgb * 0.14, 0.45);
    color = mix(color, cap_dark, cut_top);
    let N = normalize(mix(select(relief.rgb * 2.0 - 1.0, n, bare), n, cut_top));

    let coverage = in.shade.a;
    let lit = select(0.0, 1.0, coverage > 0.75);
    let shade = in.shade.rgb;
    var shown: vec3<f32>;
    if (coverage < 0.25) {
        let gray = dot(color * shade, vec3(0.2126, 0.7152, 0.0722));
        let facing = 0.55 + 0.45 * saturate(dot(n, normalize(vec3(-0.35, 0.80, 0.48))));
        shown = vec3(0.84, 0.97, 1.20) * ((0.030 + 0.30 * gray) * facing);
    } else {
        let second = paint.a > 0.5;
        let moss = select(cave.moss, cave.moss2, second);
        let accent = select(cave.accent, cave.accent2, second);
        let mineral = relief.a * (moss.rgb * moss.w * floor_w + accent.rgb * 0.25 * (1.0 - floor_w));
        let room = max(color, vec3(0.055)) * shade
            * mix(vec3(0.64, 0.76, 0.95), vec3(1.0, 0.9, 0.78), lit) * cave.light.x;
        var light = view_bindings::lights.ambient_color.rgb
            + in.glow * saturate(dot(N, in.toward));
        let suns = view_bindings::lights.n_directional_lights;
        for (var i: u32 = 0u; i < suns; i = i + 1u) {
            light += view_bindings::lights.directional_lights[i].color.rgb
                * (saturate(dot(N, view_bindings::lights.directional_lights[i].direction_to_light.xyz)) * 0.318309886);
        }
        shown = (color * shade * light + (mineral * shade * lit + room) * (1.0 - cut_top))
            * view_bindings::view.exposure;
        shown = select(shown * vec3(1.05, 1.12, 1.20), shown, lit > 0.5);
    }
    var out: FragmentOutput;
    out.color = vec4(shown, 1.0);
    // The dungeon's fog is linear, and none of its light scatters.
    @if(DISTANCE_FOG)
    out.color = linear_fog(view_bindings::fog, out.color, in.place.w, vec3(0.0));
    // Tone mapping, where the picture has no later pass for it.
    out.color = main_pass_post_lighting_processing(pbr_input_new(), out.color);
    return out;
}

@if(!PREPASS_PIPELINE && !CAVE_PAINT)
fn echo_mist(p: vec3<f32>) -> vec2<f32> {
    let flow = p * vec3(0.78, 1.12, 0.86) - view_bindings::globals.time * vec3(0.21, 0.14, -0.07);
    let bend = fbm(flow * 0.82 + vec3(4.3, 1.9, 6.1));
    let fold = fbm(flow * 1.84 + bend * vec3(2.9, -2.4, 1.7));
    let bank = smoothstep(0.29, 0.64, bend + 0.45 * (fold - 0.46));
    let wisp = 1.0 - smoothstep(0.018, 0.14, abs(fold - 0.46));
    return vec2(bank, wisp);
}

@if(!PREPASS_PIPELINE && !CAVE_PAINT && !CAVE_PAINTED)
@fragment
fn fragment(
    in: VertexOutput,
    @builtin(front_facing) is_front: bool,
) -> FragmentOutput {
    var pbr_input = pbr_input_from_standard_material(in, is_front);
    let wp = in.world_position.xyz + cave.echo.xyz;
    let n = normalize(in.world_normal);

    discard_cutaway(in);
    if (cave.echo.w < 0.0) {
        let density = echo_mist(wp);
        var veil: FragmentOutput;
        veil.color = vec4(vec3(0.26, 0.33, 0.38), -cave.echo.w * density.x * density.y);
        return veil;
    }

    let floor_w = smoothstep(0.55, 0.85, n.y);
    let mode = i32(round(cave.light.w));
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
    // Caps and inferred skirts replace every surface channel below.
    // General biome contacts still need uniform derivatives across edges.
    var tag = vec2(0.0);
    @if(VERTEX_UVS_A) {
        tag = in.uv - floor(in.uv + vec2(0.015625));
    }
    let is_cap = cave.cut_origin.w >= 0 && tag.x > 0.125 && tag.x < 0.375;
    let is_inferred = tag.x <= 0.125 && tag.y > 0.375 && tag.y < 0.5625;
    let cross_section = is_cap || is_inferred;
    var sample: SurfaceSample;
    @if(CAVE_SCULPTED_ONLY) {
        // Mode zero uses neither a secondary palette nor macro weathering.
        if (!cross_section) {
            sample = eval_surface(0, pal_a, wp, n, floor_w, 0.5);
        }
    }
    // A small GPU pays for a blend in every pixel of every styled room, even
    // where nothing meets: both samples and the contact stay live throughout.
    // Give each pixel one recipe and let the two rocks interlock instead.
    @if(CAVE_DIFFUSE && !CAVE_SCULPTED_ONLY) {
        var share = vec2(0.0);
        @if(VERTEX_UVS_B) {
            share = in.uv_b;
        }
        let picked = pick_recipe(wp, n, floor_w, share, cross_section);
        sample = picked.sample;
        if (picked.second) {
            active_moss_pal = cave.moss2;
            active_accent_pal = cave.accent2;
        }
    }
    @if(!CAVE_DIFFUSE && !CAVE_SCULPTED_ONLY) {
        var pass_count = 1;
        var first_mode = mode;
        var first_pal = pal_a;
        var mix_w = 0.0;
        var cell_h = 0.5;
        var mode_b = mode;
        var pal_b = pal_a;
        @if(VERTEX_UVS_B)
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
        // Modes 0 through 7 have no room-scale weathering. Always compute it
        // for mixed pixels since the deposit itself can use this field.
        var macro_var = 0.5;
        if (pass_count > 1 || first_mode >= 8) {
            macro_var = fbm(wp * 0.18 + vec3(3.7, 0.4, 9.1));
        }
        // Keep a single call site to eval_surface / surface_height inside a
        // runtime-bounded 1-or-2-pass loop so DXC does not duplicate the full terrain
        // shader body into two giant inlined copies.
        sample = SurfaceSample(vec3(0.0), 0.0, 0.0, 0.0, vec3(0.0), -1.0, -1.0, -1.0, 0.0, vec3(0.0));
        var sample_b = SurfaceSample(vec3(0.0), 0.0, 0.0, 0.0, vec3(0.0), -1.0, -1.0, -1.0, 0.0, vec3(0.0));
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
                // Preserve the shaped deposit at low weights (quartz in its socket,
                // runoff in its bed) before exposing its surrounding host material.
                cur_h = cur_sample.contact_height;
                if (cur_h < 0.0) {
                    cur_h = surface_height(cur_mode, wp, n, floor_w);
                }
            }
            if (pass_i == 0) {
                sample = cur_sample;
                h_a = cur_h;
            } else {
                sample_b = cur_sample;
                h_b = cur_h;
            }
        }
        @if(VERTEX_UVS_B) {
            var contact_height = 0.0;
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
                var sand_lee = 0.0;
                var sand_crest = 0.0;
                // Follow the physical contact between the two materials at room scale.
                switch i32(round(cave.mix_meta.w)) {
                case 4: { // Windrows accumulate in patches across ruined paving.
                    if (floor_w > 0.0) {
                        let wind = dot(wp.xz, vec2(0.86, 0.51));
                        let crosswind = dot(wp.xz, vec2(-0.51, 0.86));
                        let bend = vnoise(vec3(wind * 1.6, crosswind * 2.4, 3.8));
                        let phase = fract(wind * 2.9 + bend * 0.91 + 0.23 * sin(crosswind * 3.6));
                        let pocket = smoothstep(0.26, 0.69, bend) * floor_w
                            * smoothstep(0.035, 0.32, over_w) * (1.0 - smoothstep(0.76, 1.0, over_w));
                        let grit = vnoise(vec3(wp.xz * 25.0, 6.9));
                        let lee = phase + 0.10 * (grit - 0.5);
                        sand_crest = smoothstep(0.44, 0.69, lee) * (1.0 - smoothstep(0.70, 0.80, lee)) * pocket;
                        sand_lee = smoothstep(0.71, 0.78, lee) * (1.0 - smoothstep(0.79, 0.89, lee)) * pocket;
                        grav_bias += (0.42 * sand_crest - 0.20 * sand_lee) + (grit - 0.50) * 0.21 * pocket;
                    }
                }
                case 11: { // Sewer outfall: shallow braided channels cut the bank.
                    grav_bias += 0.20 * cos(wp.x * 3.4 + sin(wp.z * 2.1) + wp.y * 0.6);
                }
                case 12: { // Roots run down joints and split as they reach the footing.
                    // Gather roots in patches spanning several blocks. Bark ridges in
                    // contact_height trace through the gaps between each patch.
                    grav_bias += (macro_var - 0.5) * 0.65;
                }
                case 13: { // Quartz follows discontinuous vugs in the excavated face.
                    grav_bias += 0.36 * (fbm(wp * vec3(1.9, 2.8, 1.9)) - 0.48);
                }
                case 14: { // Oblique slip planes break up the toe of a scree fan.
                    grav_bias += 0.21 * (fract(wp.y * 2.7 + wp.x * 0.8 - wp.z * 0.6) - 0.5);
                }
                case 16, 17, 18: {
                    // Recesses around the actual projecting flags receive deposits before
                    // their crowns. Sample the same bed in either material order.
                    let axis = select(select(vec3(0.0, 0.0, sign(n.z)), vec3(sign(n.x), 0.0, 0.0),
                        abs(n.x) > abs(n.z)), vec3(0.0, 1.0, 0.0), floor_w > 0.5);
                    let lift = fract(dot(wp, axis) + 0.75) - 0.25;
                    let hollow = 1.0 - smoothstep(0.008, 0.125, lift);
                    let pair = i32(round(cave.mix_meta.w));
                    if (pair == 16) {
                        // Ice pools in communicating lows in the bed. A pocket can spill
                        // over a chipped shoulder, while the adjacent crown stays bare.
                        let bed_field = vnoise(wp * vec3(0.94, 1.48, 0.79) + vec3(4.3, 1.8, 8.1));
                        let pocket = smoothstep(0.28, 0.70, bed_field + (macro_var - 0.48) * 0.53);
                        let grain = vnoise(wp * 7.0 + vec3(1.7, 3.8, 6.2));
                        let spill = smoothstep(0.40, 0.68, pocket + (grain - 0.5) * 0.19);
                        grav_bias += (hollow - 0.48) * 0.68 + (spill - 0.46) * 0.43;
                    } else if (pair == 17) {
                        let lee = fbm(wp * vec3(0.88, 1.35, 0.57) + vec3(4.6, 1.3, 2.7));
                        grav_bias += (hollow - 0.48) * 0.75 + (lee - 0.46) * 0.88;
                        // A bank climbs the wall as clay fills the room. The broken
                        // shoulders catch soil higher than the exposed stone beside them.
                        let bank_top = mix(0.045, 0.52, over_w) + (lee - 0.46) * 0.49
                            + (hollow - 0.5) * 0.09;
                        let above_bank = smoothstep(bank_top - 0.070, bank_top + 0.12, wall_elev);
                        let exposed = 1.0 - smoothstep(0.81, 1.0, over_w);
                        grav_bias += (1.0 - floor_w) * exposed * mix(0.28, -0.94, above_bank);
                    } else {
                        let root = select(sample.exposed_root, sample_b.exposed_root, overburden_is_b);
                        grav_bias += (hollow - 0.52) * 0.50 + (macro_var - 0.48) * 0.54 + root * 0.24;
                    }
                }
                case 15: { // Terraces around a melt pocket form nested scallops.
                    grav_bias += 0.40 * (macro_var - 0.5);
                }
                default: {}
                }
                // Map over_w (0..1) into height offset so 0 -> pure base, 1 -> pure overburden.
                let over_bias = (over_w * 2.0 - 1.0) * 0.88 + grav_bias;
                var diff = (over_h + over_bias) - base_h;
                if (((mode == 11 && mode_b == 4) || (mode == 4 && mode_b == 11)) && floor_w > 0.0) {
                    // Basalt floods the lower plates first, leaving connected areas of
                    // iron with a readable tread. The flow crosses plate joints obliquely.
                    let iron_is_b = mode_b == 11;
                    let iron = select(1.0 - mix_w, mix_w, iron_is_b);
                    let deck = (wp.xz + vec2(0.5)) / 0.90;
                    let plate = floor(deck);
                    let level = hash(vec3(plate, 7.83));
                    // Match the broad pressure folds in ground_relief::forge_fold.
                    let bend = 1.1 + 0.55 * sin(0.7 * wp.x + 0.8 * wp.z) + 0.32 * cos(0.44 * wp.x - 0.88 * wp.z);
                    let front = sin(2.15 * wp.x - 1.39 * wp.z + bend);
                    let margin = (iron - 0.5) * 1.75 + 0.48 * front + 0.64 * (level - 0.5)
                        + 0.14 * (vnoise(vec3(wp.xz * 5.1, 3.93)) - 0.5);
                    let contact = select(-margin, margin, iron_is_b == overburden_is_b);
                    diff = mix(diff, contact, floor_w * smoothstep(0.0, 0.10, min(iron, 1.0 - iron)));
                }
                let edge = select(0.062, 0.036, style_code == 0);
                var over_mask = smoothstep(-edge, edge, diff);
                if (i32(round(cave.mix_meta.w)) == 5) {
                    // A basalt dike follows a steep plane through both floor and wall.
                    // Pinch its ends and split a smaller offshoot from the same sill.
                    let strike = wp.x * 0.39 - wp.z * 0.57 + wp.y * 0.66;
                    let along = wp.x * 0.57 + wp.z * 0.39 + wp.y * 0.21;
                    let bend = vnoise(wp * 1.07 + vec3(2.4, 6.0, 1.9));
                    // Anchor the floor strike to the undisplaced bed used by basalt_dike.
                    let bed_y = floor(wp.y) + 0.5;
                    let floor_along = wp.x * 0.57 + wp.z * 0.39 + bed_y * 0.21;
                    let floor_lane = wp.x * 0.39 - wp.z * 0.57 + bed_y * 0.66
                        + 0.075 * sin(floor_along * 2.1) + 0.035 * sin(floor_along * 4.7 + bed_y * 0.69);
                    let lane = mix(strike + (bend - 0.5) * 0.25, floor_lane, floor_w);
                    let phase = fract(lane) - 0.5;
                    let reach = vnoise(vec3(along * 0.92, floor(lane), 8.1));
                    let width = (0.040 + 0.14 * over_w) * smoothstep(0.20, 0.64, reach);
                    let split = max(0.0, reach - 0.43) * 0.42;
                    let distance = min(abs(phase), abs(phase - split) * 2.15);
                    let onset = smoothstep(0.045, 0.24, over_w) * smoothstep(0.002, 0.023, width);
                    let dike = 1.0 - smoothstep(width * 0.62, width + 0.007, distance);
                    let exposure = smoothstep(-0.52, 0.52, sin(floor_along * 4.3 + floor(floor_lane) * 1.7));
                    over_mask = max(over_mask, dike * onset * mix(1.0, 0.28 + 0.72 * exposure, floor_w));
                }
                var b_mask = select(1.0 - over_mask, over_mask, overburden_is_b);
                if (i32(round(cave.mix_meta.w)) == 14 && floor_w > 0.0) {
                    // Fragments emerge crown first while the mine grit between them stays exposed.
                    // The talus sample already carries the irregular outline and tilt of each plate.
                    let slate_is_b = mode_b == 21;
                    let weight = select(1.0 - mix_w, mix_w, slate_is_b);
                    let plate_height = select(h_a, h_b, slate_is_b);
                    let burial = mix(0.64, 0.33, smoothstep(0.03, 0.48, weight));
                    let crown = smoothstep(burial - 0.055, burial + 0.035, plate_height)
                        * smoothstep(0.015, 0.13, weight) * floor_w;
                    b_mask = select(min(b_mask, 1.0 - crown), max(b_mask, crown), slate_is_b);
                }
                var broken_end = 0.0;
                var end_grain = 0.0;
                var undercut = 0.0;
                if (floor_w > 0.0 && ((mode == 2 && mode_b == 15) || (mode == 15 && mode_b == 2))) {
                    // Expose the paving under individual split board ends. Reuse the
                    // timber coordinates so each break stops at its board's long edges.
                    let row = floor(wp.z / 0.25);
                    let stagger = hash(vec3(row, 5.1, 2.3)) * 1.40;
                    let board_u = (wp.x + stagger) / 1.40;
                    let board = vec3(floor(board_u), 2.0, row);
                    let site = hash(board + vec3(0.7, 8.1, 4.2));
                    let sign_u = select(-1.0, 1.0, hash(board) > 0.5);
                    let from_end = select(1.0 - fract(board_u), fract(board_u), sign_u > 0.0) * 1.40;
                    let v = fract(wp.z / 0.25);
                    let masonry = select(1.0 - mix_w, mix_w, mode_b == 15);
                    let reach = smoothstep(0.035, 0.35, masonry) * (1.0 - smoothstep(0.67, 0.98, masonry))
                        * smoothstep(0.32, 0.82, site) * floor_w;
                    let split = vnoise(vec3(v * 5.5, row, board.x)) + 0.42 * abs(v * 2.0 - 1.0);
                    let offset = from_end - (0.08 + 0.32 * split) * reach;
                    let intact = smoothstep(-0.008, 0.008, offset);
                    let brick_mask = select(1.0 - b_mask, b_mask, mode_b == 15);
                    // A split can uncover more paving, but cannot put isolated strips
                    // of timber back onto an already continuous masonry face.
                    let visible = smoothstep(0.025, 0.20, reach) * (1.0 - brick_mask);
                    let exposed = brick_mask + (1.0 - intact) * visible;
                    b_mask = select(1.0 - exposed, exposed, mode_b == 15);
                    end_grain = (1.0 - smoothstep(0.004, 0.027, abs(offset - 0.016))) * visible;
                    undercut = (1.0 - smoothstep(0.005, 0.043, abs(offset + 0.018))) * visible;
                    broken_end = sign_u * end_grain;
                }
                let stone_roots = i32(round(cave.mix_meta.w)) == 12;
                let monument_roots = i32(round(cave.mix_meta.w)) == 18;
                if ((stone_roots || monument_roots) && floor_w > 0.0) {
                    // A runner crosses the stone/soil line before the loam around it.
                    // Carry the same tapered footprint through both material orders.
                    let root_is_b = mode_b == 19;
                    let weight = select(1.0 - mix_w, mix_w, root_is_b);
                    let bank = select(sample.exposed_root, sample_b.exposed_root, root_is_b);
                    let reach = smoothstep(0.035, 0.43, weight);
                    let bark = smoothstep(0.13 + 0.48 * (1.0 - reach), 0.87, bank) * reach;
                    b_mask = select(min(b_mask, 1.0 - bark), max(b_mask, bark), root_is_b);
                }
                // Contact rim: darkened dust/AO crease & subtle bevel kick where overburden meets stone/rock.
                let rim = smoothstep(edge * 3.2, 0.0, abs(diff)) * (1.0 - abs(2.0 * over_mask - 1.0));
                let rim_dark = 1.0 - 0.30 * rim;
                sample.color = mix(sample.color, sample_b.color, b_mask) * rim_dark;
                // A small amount of an intrusive material appears first along a connected
                // feature. A broad height threshold alone hides 14-28% contacts on Rogue floors.
                let sandy = over_mask;
                sample.color *= 1.0 + (0.18 * sand_crest - 0.38 * sand_lee) * sandy;
                sample.root_slope = mix(sample.root_slope, sample_b.root_slope, b_mask);
                var deposit_grad = vec3(0.86, 0.0, 0.51) * (sand_crest * 0.48 - sand_lee * 2.1) * sandy;
                sample.color = mix(sample.color, vec3(0.39, 0.238, 0.114), end_grain * 0.87);
                sample.color *= 1.0 - 0.85 * undercut;
                deposit_grad.x += 3.8 * broken_end;
                let wall_axis = select(vec3(1.0, 0.0, 0.0), vec3(0.0, 0.0, 1.0), abs(n.x) > abs(n.z));
                // The clay contact carries exposed forks in the terrain mesh.
                if (stone_roots || monument_roots) {
                    let root_weight = select(1.0 - mix_w, mix_w, mode_b == 19);
                    let plane = mix(vec2(dot(wp,wall_axis),wp.y),wp.xz,floor_w);
                    // A fan enters from a single knot, forks twice, then tapers into soil.
                    // Stagger and rotate each footprint so a straight corridor has gaps.
                    let pavers = stone_roots && floor_w > 0.60;
                    let p = select(vec2(plane.x * 0.46 + plane.y * 0.13, plane.y * 0.57), plane / 2.50, pavers);
                    let id = floor(p);
                    let h = hash(vec3(id,8.3));
                    let local = fract(p)-vec2(0.45 + 0.10*h,0.50);
                    let angle = (hash(vec3(id,3.7))-0.5)*2.4;
                    let rotation = mat2x2<f32>(vec2(cos(angle), sin(angle)), vec2(-sin(angle), cos(angle)));
                    var q = rotation * local;
                    if (pavers) {
                        // The first visible growth emerges at the horizontal mortar joint.
                        // Both possible anchors sit on the stone floor's half-unit courses.
                        let anchor = id * 2.50 + vec2(1.0 + 0.4 * h, select(1.0, 1.5, h > 0.5));
                        q = rotation * ((plane - anchor) * 0.72) + vec2(0.071 * sin(h * 5.6), -0.40);
                    }
                    let t = clamp(q.y + 0.40,0.0,0.80);
                    let center = 0.071*sin(t*8.0+h*5.6) + t*(h-0.5)*0.19;
                    let fork = max(t-0.26,0.0);
                    let stem=q.x-center;
                    let branch=stem-fork*(0.35+0.30*h);
                    let twig=stem+max(t-0.42,0.0)*0.60;
                    let d=min(abs(stem),min(abs(branch)*1.48,abs(twig)*2.21));
                    let w=(0.035+root_weight*0.034)*(1.0-t)*smoothstep(-0.40,-0.29,q.y)
                        * select(1.0, 0.72, pavers);
                    let footprint = select(length(local), length(q), pavers);
                    let tips=(1.0-smoothstep(0.29,0.43,footprint))*smoothstep(0.027,0.18,root_weight)
                        *(1.0-smoothstep(0.56,0.98,root_weight));
                    let clump = select(1.0, smoothstep(0.20, 0.60, h), stone_roots);
                    // Fine tips emerge from cracks on the stony side. Farther into the
                    // bank the larger root fans already occupy the same ground.
                    let stony_side = select(1.0, 1.0-smoothstep(0.18,0.53,root_weight), pavers);
                    let cover=(1.0-smoothstep(w*0.67,w+0.003,d))*tips*clump*stony_side;
                    let ridge=(1.0-smoothstep(0.001,w+0.002,d));
                    let bark=mix(vec3(0.063,0.037,0.022),vec3(0.34,0.22,0.105),ridge*(0.72+0.24*vnoise(wp*12.0)));
                    let contact = root_contact(d / max(w, 0.001)) * tips * clump * stony_side;
                    sample.color *= 1.0 - 0.32 * contact;
                    sample.color=mix(sample.color,bark * select(1.0, 0.76 + 0.12*h, pavers),cover);
                    let on_fork = abs(branch) * 1.48 < abs(stem);
                    let on_twig = abs(twig) * 2.21 < min(abs(stem), abs(branch) * 1.48);
                    let offset = select(select(stem, branch, on_fork), twig, on_twig);
                    let radius = w / select(select(1.0, 1.48, on_fork), 2.21, on_twig);
                    let turn = 0.568 * cos(t * 8.0 + h * 5.6) + (h - 0.5) * 0.19;
                    let fork_turn = select(0.0, 0.35 + 0.30 * h, t > 0.26);
                    let tip_turn = select(0.0, -0.60, t > 0.42);
                    let dq = vec2(1.0, -(turn + select(select(0.0, fork_turn, on_fork), tip_turn, on_twig)));
                    let uv = transpose(rotation) * dq;
                    let across = normalize(select(vec2(0.46 * uv.x, 0.13 * uv.x + 0.57 * uv.y), uv, pavers));
                    let fan_axis = mix(wall_axis * across.x + vec3(0.0, across.y, 0.0),
                        vec3(across.x, 0.0, across.y), floor_w);
                    sample.root_slope = mix(sample.root_slope, fan_axis * root_shoulder(offset, radius), cover);
                }
                if ((mode == 3 && mode_b == 9) || (mode == 9 && mode_b == 3)) {
                    let lime_weight = select(1.0 - mix_w,mix_w,mode_b==3);
                    let plane=mix(vec2(dot(wp,wall_axis),wp.y),wp.xz,floor_w);
                    let warp=vnoise(vec3(plane*1.5,2.43));
                    let bed=plane.y*1.18+plane.x*0.28+warp*0.42;
                    let reach=smoothstep(0.025,0.18,lime_weight)*(1.0-smoothstep(0.53,0.98,lime_weight));
                    let seep=fbm(vec3(plane*vec2(1.8,0.80),7.24));
                    let wet_patch=smoothstep(0.47,0.65,seep)*reach;
                    let thickness=(0.065+0.20*lime_weight)*(0.40+1.7*wet_patch);
                    let section=abs(fract(bed)-0.5);
                    let apron=(1.0-smoothstep(thickness*0.55,thickness,section))*wet_patch;
                    let ribs=0.5+0.5*cos(section*90.0+warp*6.1);
                    let calcite=mix(vec3(0.38,0.37,0.30),vec3(0.72,0.70,0.57),ribs*(0.72+warp*0.20));
                    // Wall seepage bands spread into shallow pools and broken chalk
                    // lips on the floor, where the same parallel ribs would read as a stamp.
                    let catchment = wp.xz * vec2(0.64, 0.82) + vec2(warp * 0.43, warp * 0.27);
                    let bank = vnoise(vec3(catchment, 3.84)) + 0.21 * vnoise(vec3(wp.xz * 2.3, 8.51));
                    let grain = vnoise(wp * 15.0);
                    let lip = (1.0 - smoothstep(0.008, 0.058, abs(bank - 0.59)))
                        * smoothstep(0.28, 0.58, seep) * reach;
                    let pool = smoothstep(0.52, 0.66, bank) * wet_patch;
                    let crust = mix(sample.color, vec3(0.57, 0.50, 0.36), 0.49 + 0.17 * grain);
                    let floor_color = mix(sample.color * (1.0 - 0.19 * pool), crust, lip);
                    sample.color = mix(mix(sample.color, calcite, apron), floor_color, floor_w);
                    deposit_grad = mix(vec3(0.0, 1.0, 0.0) * apron * (ribs - 0.5) * 2.8,
                        vec3(0.38, 0.0, 0.72) * sign(bank - 0.59) * lip, floor_w);
                }
                sample.fleck = mix(sample.fleck, sample_b.fleck, b_mask);
                sample.moss = mix(sample.moss, sample_b.moss, b_mask);
                sample.wet = mix(sample.wet, sample_b.wet, b_mask);
                sample.detail_grad = mix(sample.detail_grad, sample_b.detail_grad, b_mask)
                    + deposit_grad;
                // A shallow step under the covering material, in world-space units.
                contact_height = select(1.0 - b_mask, b_mask, overburden_is_b) * 0.019;
                let ra = select(0.88, sample.roughness_override, sample.roughness_override >= 0.0);
                let rb = select(0.88, sample_b.roughness_override, sample_b.roughness_override >= 0.0);
                sample.roughness_override = mix(ra, rb, b_mask);
                let fa = select(0.30, sample.reflectance_override, sample.reflectance_override >= 0.0);
                let fb = select(0.30, sample_b.reflectance_override, sample_b.reflectance_override >= 0.0);
                sample.reflectance_override = mix(fa, fb, b_mask);
                active_moss_pal = mix(cave.moss, cave.moss2, b_mask);
                active_accent_pal = mix(cave.accent, cave.accent2, b_mask);
                if (i32(round(cave.mix_meta.w)) == 8) {
                    // Damp travels along a bed joint before it trickles down or spreads
                    // into the low edge of a flagstone. Dry patches keep the host visible.
                    let reach = smoothstep(0.025, 0.20, over_w) * (1.0 - smoothstep(0.76, 0.995, over_w));
                    let site = vnoise(wp * vec3(0.76, 0.53, 0.76) + vec3(7.1, 9.8, 3.5));
                    let wet_site = smoothstep(0.34, 0.66, site);
                    let grit = vnoise(wp * 11.0 + vec3(5.4));
                    let joint = 1.0 - smoothstep(0.045, 0.20, base_h);
                    var seep = 0.0;
                    if (floor_w < 0.5) {
                        let host_mode = select(mode_b, mode, overburden_is_b);
                        let height = select(select(0.82, 0.62, host_mode == 14), 0.25, host_mode == 1);
                        let course = (wp.y + select(0.50, 0.0, host_mode == 1)) / height;
                        let u = dot(wp, wall_axis);
                        let span = floor(course * 0.5);
                        let along = u * 1.63 + hash(vec3(span, 6.2, 3.5));
                        let outlet = hash(vec3(floor(along), span, 6.3));
                        let down = (1.0 - fract(course * 0.5)) * 2.0 * height;
                        let travelled = down / (0.10 + 0.34 * outlet);
                        let center = 0.21 + 0.55 * outlet + down * (outlet - 0.5) * 0.3;
                        let width = 0.021 + 0.095 * (1.0 - clamp(travelled, 0.0, 1.0));
                        let runoff = (1.0 - smoothstep(width * 0.39, width + 0.017,
                            abs(fract(along) - center + (grit - 0.5) * 0.034)))
                            * (1.0 - smoothstep(0.64, 1.0, travelled));
                        let mortar = min(fract(course), 1.0 - fract(course)) * height;
                        let fringe = 1.0 - smoothstep(0.007, 0.026 + 0.045 * grit, mortar);
                        seep = max(runoff, max(0.69 * fringe, 0.60 * joint))
                            * (1.0 - smoothstep(0.22, 0.95, wall_elev));
                    } else {
                        let pool = vnoise(vec3(wp.x * 1.2 + wp.z * 0.51, wp.z * 1.87, 4.75));
                        let edge = pool + (grit - 0.5) * 0.083;
                        seep = smoothstep(0.46, 0.72, edge) * (0.30 + 0.70 * joint)
                            + 0.33 * smoothstep(0.64, 0.81, edge);
                    }
                    let stain = clamp(seep * wet_site * reach, 0.0, 1.0);
                    let algae = mix(vec3(0.066, 0.101, 0.054), vec3(0.18, 0.215, 0.098), grit);
                    sample.color = mix(sample.color, mix(sample.color * vec3(0.49, 0.61, 0.47), algae, 0.62), stain);
                    sample.wet = max(sample.wet, stain * 0.45);
                    sample.roughness_override = mix(sample.roughness_override, 0.43, stain);
                }
            }
            // The draw-wide material flag keeps derivatives uniform across pixels.
            // Endpoints still participate wherever a blend can cross a pixel quad.
            if (cave.mix_meta.x >= 0.0) {
                let dx = dpdx(wp);
                let dy = dpdy(wp);
                let tx = cross(dy, n);
                let ty = cross(n, dx);
                let area = dot(dx, tx);
                let slope = (tx * dpdx(contact_height) + ty * dpdy(contact_height))
                    * (sign(area) / max(abs(area), 0.0000001));
                sample.detail_grad += slope * (1.0 / 0.14) / (1.0 + length(slope) / 0.65)
                    * select(0.0, 1.0, pass_count > 1);
            }
        }
    }
    sample.color *= grounded(wp, floor_w);
    @if(VERTEX_UVS_A) {
        sample = dress_tagged(sample, tag, wp, n, cross_section);
    }
    var color = sample.color;
    let fleck = sample.fleck;
    let moss = sample.moss;
    var wet = sample.wet;
    let root_slope = sample.root_slope;
    var detail_grad = sample.detail_grad;
    var roughness_override = sample.roughness_override;
    var reflectance_override = sample.reflectance_override;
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
        // Lift dark biomes by a constant instead of clamping them: a clamp
        // turned nearly every rock into the same flat slab, brighter than the
        // room in sight. A fixed light from above keeps the shape readable.
        let gray = dot(color * shade, vec3(0.2126, 0.7152, 0.0722));
        let facing = 0.55 + 0.45 * saturate(dot(pbr_input.N, normalize(vec3(-0.35, 0.80, 0.48))));
        let value = (0.030 + 0.30 * gray) * facing;
        var remembered: FragmentOutput;
        remembered.color = main_pass_post_lighting_processing(
            pbr_input, vec4(vec3(0.84, 0.97, 1.20) * value, 1.0));
        return remembered;
    }

    // Bump the facets with fine grain plus biome-specific structural detail
    // (mortar bevels, plank seams, ropy lava ridges, flowstone flutes) so
    // torchlight rakes convincingly across every surface.
    var grad = vec3(0.0);
    @if(CAVE_BAKED_NOISE) {
        // The baked slope is per unit of noise; the grain is four times finer.
        let grain_slope = textureSampleLevel(cave_sums, cave_noise_sampler, wp * 0.25, 0.0).gba;
        grad = (grain_slope * 2.0 - 1.0) * 12.0;
    }
    @else
    if (lit > 0.5 && length(wp - cave.camera.xyz) <= 14.0) {
        let e = 0.03;
        let h0 = fbm(wp * 4.0);
        grad = vec3(fbm((wp + vec3(e, 0.0, 0.0)) * 4.0) - h0,
                    fbm((wp + vec3(0.0, e, 0.0)) * 4.0) - h0,
                    fbm((wp + vec3(0.0, 0.0, e)) * 4.0) - h0) / e;
    }
    let combined_grad = bumped(mode, floor_w, grad, detail_grad) + root_slope * (1.0 - cut_top);
    let tangent_grad = combined_grad - pbr_input.N * dot(combined_grad, pbr_input.N);
    pbr_input.N = normalize(pbr_input.N - tangent_grad);
    if (cave.echo.w > 0.0) {
        // Keep the source pigment, mortar, weathering and relief under a cool
        // wash. Channel sight has its own soft illumination on the other plane.
        let pigment = color * shade;
        let grey = dot(pigment, vec3(0.2126, 0.7152, 0.0722));
        let raking = 0.78 + 0.41 * dot(pbr_input.N, normalize(vec3(-0.48, 0.80, 0.36)));
        let silver = mix(grey * vec3(0.82, 1.01, 1.14), pigment, 0.36);
        var image: FragmentOutput;
        let density = echo_mist(wp);
        let scatter = vec3(0.061, 0.078, 0.091) * density.x * density.y;
        image.color = vec4(silver * raking + vec3(0.015, 0.023, 0.029) + scatter,
                           cave.echo.w * (0.49 + 0.67 * density.x));
        return image;
    }

    pbr_input.material.base_color = alpha_discard(
        pbr_input.material.flags,
        pbr_input.material.alpha_cutoff,
        pbr_input.material.base_color,
    );
    var out: FragmentOutput;
    @if(CAVE_DIFFUSE)
    out.color = diffuse_lighting(pbr_input);
    @else
    out.color = apply_pbr_lighting(pbr_input);
    if (lit < 0.5) {
        // A disclosed dark cell should read close to torchlight at play
        // distance. This is camera fill, not another in-world light source.
        out.color = vec4(out.color.rgb * vec3(1.05, 1.12, 1.20), out.color.a);
    }
    out.color = main_pass_post_lighting_processing(pbr_input, out.color);
    return out;
}
