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

fn vnoise(p: vec3<f32>) -> f32 {
    let i = floor(p);
    let f = fract(p);
    let u = f * f * (3.0 - 2.0 * f);
    if (baked_noise()) {
        // One filtered read between lattice texels equals the eight-corner mix.
        return textureSampleLevel(cave_lattice, cave_noise_sampler, (i + u + vec3(0.5)) / 32.0, 0.0).r;
    }
    return mix(
        mix(mix(hash(i + vec3(0.0, 0.0, 0.0)), hash(i + vec3(1.0, 0.0, 0.0)), u.x),
            mix(hash(i + vec3(0.0, 1.0, 0.0)), hash(i + vec3(1.0, 1.0, 0.0)), u.x), u.y),
        mix(mix(hash(i + vec3(0.0, 0.0, 1.0)), hash(i + vec3(1.0, 0.0, 1.0)), u.x),
            mix(hash(i + vec3(0.0, 1.0, 1.0)), hash(i + vec3(1.0, 1.0, 1.0)), u.x), u.y),
        u.z);
}

fn fbm(p: vec3<f32>) -> f32 {
    if (baked_noise()) {
        return textureSampleLevel(cave_sums, cave_noise_sampler, p / 16.0, 0.0).r;
    }
    var sum = 0.0;
    var amp = 0.5;
    var q = p;
    for (var i = 0; i < 4; i++) {
        sum += amp * vnoise(q);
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
    // Most rock is pure wall or pure floor; each is shaded only where it shows.
    var wall = vec3(0.0);
    var ground = vec3(0.0);
    var fleck = 0.0;
    var moss = 0.0;
    var wet = 0.0;

    if (mode == 6) {
        // Broad ashlar courses and worn paving share a stone palette. Position
        // the bed joints in world space so they continue across mesh chunks.
        let face_u = select(wp.x, wp.z, abs(n.x) > abs(n.z));
        let grain = vnoise(wp * 5.0);
        if (floor_w < 1.0) {
            let course = (wp.y + 0.5) / 0.82;
            let row = floor(course);
            let along = face_u / 1.9 + hash(vec3(row, 7.0, 0.0)) * 0.8;
            let coords = vec2(fract(along), fract(course));
            let edge = min(coords, vec2(1.0) - coords) * vec2(1.9, 0.82);
            let distance = min(edge.x, edge.y) + (grain - 0.5) * 0.024;
            let block_value = hash(vec3(floor(along), row, 3.0));
            let stone = mix(cave.wall_a.rgb, cave.wall_b.rgb, 0.20 + 0.65 * block_value);
            let bevel = 0.86 + 0.14 * smoothstep(0.012, 0.07, distance);
            wall = mix(cave.wall_a.rgb * 0.48, stone * bevel,
                       smoothstep(0.003, 0.023, distance)) * (0.92 + 0.15 * grain);
        }
        if (floor_w > 0.0) {
            let paving = (wp.xz + vec2(0.5)) / vec2(1.45, 1.05);
            let lane = floor(paving.y);
            let along = paving.x + 0.5 * (lane - 2.0 * floor(lane / 2.0));
            let coord = fract(vec2(along, paving.y));
            let edges = min(coord, vec2(1.0) - coord) * vec2(1.45, 1.05);
            let joint = smoothstep(0.0, 0.024, min(edges.x, edges.y) + (grain - 0.5) * 0.012);
            let slab = mix(cave.floor_a.rgb, cave.floor_b.rgb,
                           0.26 + 0.46 * hash(vec3(floor(along), lane, 13.0)) + 0.17 * grain);
            ground = mix(cave.floor_a.rgb * 0.54, slab, joint);
        }
    } else if (mode == 1 || mode == 5) {
        // Coursed ashlar stone masonry (Haunted Chapel, Rogue dungeon, Grey Nave).
        if (floor_w < 1.0) {
            let u = select(wp.x, wp.z, abs(n.x) > 0.5);
            let course_h = 0.25;
            let block_w = 0.50;
            let row = floor(wp.y / course_h);
            let stagger = (row - floor(row * 0.5) * 2.0) * (block_w * 0.5);
            let col = floor((u + stagger) / block_w);
            let fu = fract((u + stagger) / block_w);
            let fv = fract(wp.y / course_h);
            let mortar_u = smoothstep(0.0, 0.045, fu) * smoothstep(0.0, 0.045, 1.0 - fu);
            let mortar_v = smoothstep(0.0, 0.075, fv) * smoothstep(0.0, 0.075, 1.0 - fv);
            let block_mask = mortar_u * mortar_v;
            let block_tone = hash(vec3(col, row, floor(wp.x + wp.z) * 0.25));
            let grain = 0.92 + 0.14 * vnoise(wp * 16.0);
            let bevel = 0.94 + 0.10 * smoothstep(0.75, 0.92, fv) - 0.08 * smoothstep(0.22, 0.08, fv);
            let stone = mix(cave.wall_a.rgb, cave.wall_b.rgb, block_tone) * grain * bevel;
            let foot_grime = 1.0 - 0.18 * smoothstep(cave.player.w + 0.35, cave.player.w, wp.y);
            let mortar = cave.wall_a.rgb * 0.30;
            wall = mix(mortar, stone * foot_grime, block_mask);
        }
        if (floor_w > 0.0) {
            let tile = 0.50;
            let tz = floor(wp.z / tile);
            let stagger = (tz - floor(tz * 0.5) * 2.0) * (tile * 0.5);
            let tx = floor((wp.x + stagger) / tile);
            let fx = fract((wp.x + stagger) / tile);
            let fz = fract(wp.z / tile);
            let joint = smoothstep(0.0, 0.045, fx) * smoothstep(0.0, 0.045, 1.0 - fx)
                * smoothstep(0.0, 0.045, fz) * smoothstep(0.0, 0.045, 1.0 - fz);
            let slab_tone = hash(vec3(tx, 3.0, tz));
            let grain = 0.92 + 0.14 * vnoise(wp * 12.0);
            let wear = 0.94 + 0.12 * fbm(wp * 0.8);
            let slab = mix(cave.floor_a.rgb, cave.floor_b.rgb, slab_tone) * grain * wear;
            let mortar = cave.floor_a.rgb * 0.38;
            ground = mix(mortar, slab, joint);
        }
    } else if (mode == 2) {
        // Planked timber walls and wide floorboards (Haunted Chapel Vestry).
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
            let plank_tone = hash(vec3(col, row, 7.3));
            let grain = sin(wp.y * 44.0 + fbm(vec3(u * 1.4, wp.y * 9.0, 0.0)) * 5.0) * 0.5 + 0.5;
            let wood = mix(cave.wall_a.rgb, cave.wall_b.rgb, plank_tone) * (0.86 + 0.22 * grain);
            let seam = cave.wall_a.rgb * 0.30;
            wall = mix(seam, wood, plank_mask);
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
            let board_tone = hash(vec3(col, 2.0, board));
            let grain = sin(wp.z * 42.0 + fbm(vec3(wp.x * 1.2, 0.0, wp.z * 10.0)) * 5.0) * 0.5 + 0.5;
            let wood = mix(cave.floor_a.rgb, cave.floor_b.rgb, board_tone) * (0.86 + 0.22 * grain);
            let seam = cave.floor_a.rgb * 0.32;
            ground = mix(seam, wood, board_mask);
            wet = 0.20 * board_mask;
        }
    } else if (mode == 3) {
        // Natural limestone cave: pale fluted flowstone ribs, thin mineral bands, damp sheen.
        if (floor_w < 1.0) {
            let broad = fbm(wp * 0.5);
            let flutes = sin((wp.x + wp.z) * 10.0 + fbm(wp * 1.2) * 3.5) * 0.5 + 0.5;
            let bands = sin(wp.y * 7.5 + fbm(wp * 0.6) * 2.0) * 0.5 + 0.5;
            wall = mix(cave.wall_a.rgb, cave.wall_b.rgb, smoothstep(0.25, 0.75, broad));
            wall *= 0.84 + 0.22 * flutes;
            wall = mix(wall, cave.accent.rgb, smoothstep(0.84, 0.96, bands) * 0.32);
        }
        if (floor_w > 0.0) {
            let broad = fbm(wp * 1.4);
            ground = mix(cave.floor_a.rgb, cave.floor_b.rgb, broad);
            wet = smoothstep(0.42, 0.62, fbm(wp * 0.65 + vec3(19.0, 1.0, 7.0)));
            ground *= 1.0 - 0.22 * wet;
        }
    } else if (mode == 4) {
        // Cooled volcanic tube: matte charcoal basalt, ropy floor folds, sparse rust stains.
        if (floor_w < 1.0) {
            let broad = fbm(wp * 0.6);
            wall = mix(cave.wall_a.rgb, cave.wall_b.rgb, broad);
            let crack = 1.0 - smoothstep(0.18, 0.42, fbm(wp * 3.2 + vec3(4.0)));
            wall *= 1.0 - 0.40 * crack;
            let rust = smoothstep(0.68, 0.82, fbm(wp * 1.6 + vec3(9.0, 2.0, 5.0)));
            wall = mix(wall, cave.accent.rgb, rust * 0.45);
        }
        if (floor_w > 0.0) {
            let folds = sin((wp.x * 7.0 + wp.z * 5.0) + fbm(wp * 1.8) * 4.5) * 0.5 + 0.5;
            ground = mix(cave.floor_a.rgb, cave.floor_b.rgb, folds);
            let rust = smoothstep(0.72, 0.86, fbm(wp * 1.5 + vec3(3.0, 0.0, 11.0)));
            ground = mix(ground, cave.accent.rgb, rust * 0.40);
        }
    } else {
        // Default sculpted crystal cave (mode == 0).
        if (floor_w < 1.0) {
            let broad = fbm(wp * 0.45);
            let strata = sin(wp.y * 8.5 + fbm(wp * 0.7) * 6.0) * 0.5 + 0.5;
            wall = mix(cave.wall_a.rgb, cave.wall_b.rgb, smoothstep(0.3, 0.7, broad));
            wall *= 0.8 + 0.28 * strata;
            let crevice = smoothstep(0.45, 0.2, fbm(wp * 3.1 + vec3(5.0)));
            wall *= 1.0 - 0.45 * crevice;
            fleck = smoothstep(0.9, 0.96, vnoise(wp * 17.0));
            wall = mix(wall, cave.accent.rgb, fleck * 0.5 * (1.0 - floor_w));
        }
        if (floor_w > 0.0) {
            ground = mix(cave.floor_a.rgb, cave.floor_b.rgb, fbm(wp * 1.7));
            let loose = smoothstep(0.45, 0.65, fbm(wp * 0.9 + vec3(3.0, 0.0, 8.0)));
            let gravel = smoothstep(0.8, 0.86, vnoise(wp * 9.0)) * loose;
            ground = mix(ground, ground * 1.35 + vec3(0.03), gravel * 0.45);
            let plates = abs(fbm(wp * vec3(1.1, 0.0, 1.1) + vec3(0.0, 2.0, 0.0)) - 0.5);
            let crack = smoothstep(0.016, 0.0, plates) * (1.0 - loose)
                * smoothstep(0.35, 0.6, vnoise(wp * 0.7 + vec3(4.0)));
            ground *= 1.0 - 0.45 * crack;
            ground *= 0.85 + 0.3 * fbm(wp * 0.3 + vec3(11.0));
            moss = smoothstep(0.56, 0.68, fbm(wp * 0.8 + vec3(7.3, 1.1, 4.2)));
            ground = mix(ground, cave.moss.rgb * (0.8 + 0.4 * vnoise(wp * 9.0)), moss);
            wet = smoothstep(0.6, 0.68, fbm(wp * 0.55 + vec3(31.0, 2.0, 9.0))) * (1.0 - moss);
            ground *= 1.0 - 0.38 * wet;
        }
    }

    var color = mix(wall, ground, floor_w);
#ifdef VERTEX_UVS_A
    let cap_tag = in.uv.x - floor(in.uv.x + 0.015625);
    if (cave.cut_origin.w >= 0 && cap_tag > 0.125 && cap_tag < 0.375) {
        // A sliced wall has a solid stone cross-section, distinct from the
        // walkable floor beside it even on carved paving or wet rock.
        color = mix(cave.wall_a.rgb, cave.wall_b.rgb, vnoise(wp * 3.0)) * 0.48;
        wet = 0.0;
        moss = 0.0;
        fleck = 0.0;
    }
#endif
    if (mode == 5) {
        // Ethereal pale grey mist softens outlines without hiding geometry.
        let mist = 0.26 + 0.16 * smoothstep(cave.player.w, cave.player.w + 1.6, wp.y);
        color = mix(color, vec3(0.60, 0.63, 0.68), mist);
    }
    // Tops of walls cut off above the body read as dark cross-sections.
    let cut_top = floor_w * smoothstep(cave.player.w + 1.5, cave.player.w + 1.7, wp.y);
    color = mix(color, vec3(0.025, 0.024, 0.035), cut_top);

    // RGB is geometric occlusion; alpha separately encodes the chart state:
    // 0 remembered, 0.5 perceived without light, 1 physically illuminated.
    let coverage = pbr_input.material.base_color.a;
    let lit = select(0.0, 1.0, coverage > 0.75);
    let shade = pbr_input.material.base_color.rgb;
    pbr_input.material.base_color = vec4(color * shade, 1.0);
    // Let chalk, dressed stone and dry basalt respond differently to the
    // same lamp. Wet patches still use the cave's existing specular response.
    let dry_roughness = select(0.88, pbr_input.material.perceptual_roughness,
                               mode == 3 || mode == 4 || mode == 6);
    pbr_input.material.perceptual_roughness = mix(dry_roughness, 0.22, wet * floor_w);
    pbr_input.material.reflectance = vec3(mix(0.3, 0.6, wet * floor_w));
    let glow = cave.moss.rgb * cave.moss.w * moss * floor_w
        + cave.accent.rgb * fleck * 0.25 * (1.0 - floor_w);
    let room = color * shade * mix(vec3(0.64, 0.76, 0.95), vec3(1.0, 0.9, 0.78), lit) * cave.light.x;
    pbr_input.material.emissive = vec4((glow * shade * lit + room) * (1.0 - cut_top), 1.0);

    if (coverage < 0.25) {
        // Map memory has texture and shape, but cannot pick up a moving
        // torch, cast a colorful reflection or masquerade as current sight.
        let gray = dot(color * shade, vec3(0.2126, 0.7152, 0.0722));
        let value = gray * (0.16 + 0.17 * floor_w);
        var remembered: FragmentOutput;
        remembered.color = main_pass_post_lighting_processing(pbr_input, vec4(vec3(value), 1.0));
        return remembered;
    }

    // Bump the facets with fine grain so torchlight rakes across the rock.
    var grad = vec3(0.0);
    if (baked_noise()) {
        // The baked slope is per unit of noise; the grain is four times finer.
        let slope = textureSampleLevel(cave_sums, cave_noise_sampler, wp * 0.25, 0.0).gba;
        grad = (slope * 2.0 - 1.0) * 12.0;
    } else {
        let e = 0.03;
        let h0 = fbm(wp * 4.0);
        grad = vec3(fbm((wp + vec3(e, 0.0, 0.0)) * 4.0) - h0,
                    fbm((wp + vec3(0.0, e, 0.0)) * 4.0) - h0,
                    fbm((wp + vec3(0.0, 0.0, e)) * 4.0) - h0) / e;
    }
    let tangent_grad = grad - pbr_input.N * dot(grad, pbr_input.N);
    let bump_scale = select(mix(0.05, 0.03, floor_w), 0.014, mode == 1 || mode == 2 || mode == 5 || mode == 6);
    pbr_input.N = normalize(pbr_input.N - tangent_grad * bump_scale);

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
