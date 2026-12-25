// Procedural surface micro-detail for 3D creatures, equipment, and props.
// Driven by SurfaceParams + optional shared 3D noise texture without requiring
// UV maps or tangent attributes on procedural meshes.
import bevy_pbr::render::{
    pbr_fragment::pbr_input_from_standard_material,
    pbr_functions::{alpha_discard, main_pass_post_lighting_processing},
    forward_io::{VertexOutput, FragmentOutput},
    pbr_types::{PbrInput, STANDARD_MATERIAL_FLAGS_UNLIT_BIT},
};

import bevy_pbr::render::mesh_view_bindings as view_bindings;
@if(!MODEL_COMPACT_LIGHTING)
import bevy_pbr::render::pbr_functions::apply_pbr_lighting;
@if(MODEL_COMPACT_LIGHTING)
import bevy_pbr::render::{clustered_forward as clustering, pbr_lighting as lighting};
@if(MODEL_COMPACT_LIGHTING && DISTANCE_FOG)
import bevy_pbr::render::fog::linear_fog;

@if(MODEL_COMPACT_LIGHTING && !BINDLESS && !VERTEX_UVS_A)
import bevy_pbr::render::{
    mesh_bindings::mesh,
    pbr_bindings,
    pbr_functions::{calculate_view, winding_corrected_front_facing},
    pbr_types::{pbr_input_new, STANDARD_MATERIAL_FLAGS_DOUBLE_SIDED_BIT},
};

struct SurfaceParams {
    // x: SurfaceKind (0=Cloth, 1=Leather, 2=Metal, 3=Wood, 4=Skin, 5=Chitin, 6=Stone, 7=Spectral, 8=Glass, 9=Emissive)
    // y: detail_enabled (0/1)
    // z: baked_noise (0/1), w: compact lighting (0/1)
    kind_and_flags: vec4<u32>,
    // x: noise_scale, y: normal_strength, z: roughness_variation, w: albedo_variation
    detail: vec4<f32>,
    // x: rim_strength, y: wear, z: edge light
    finish: vec4<f32>,
    // x: metallic, y: roughness, z: reflectance, w: SurfaceKind plus half the edge light
    joined: array<vec4<f32>, 12>,
}

@group(constants::MATERIAL_BIND_GROUP) @binding(100) var<uniform> surface: SurfaceParams;
@group(constants::MATERIAL_BIND_GROUP) @binding(101) var surface_noise: texture_3d<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(102) var surface_noise_sampler: sampler;

// The surface at this pixel. A joined mesh wears several.
@if(MODEL_JOINED)
var<private> surface_kind: u32;
@if(MODEL_JOINED)
var<private> edge_strength: f32;
@if(MODEL_JOINED)
fn kind_here() -> u32 { return surface_kind; }
@else
fn kind_here() -> u32 { return surface.kind_and_flags.x; }
@if(MODEL_JOINED)
fn edge_here() -> f32 { return edge_strength; }
@else
fn edge_here() -> f32 { return surface.finish.z; }

@if(MODEL_REST_POSITION)
fn hash3(p: vec3<f32>) -> f32 {
    var q = fract(p * 0.3183099 + vec3<f32>(0.71, 0.113, 0.419));
    q = q * 17.0;
    return fract(q.x * q.y * q.z * (q.x + q.y + q.z));
}

// Evaluate the cubic interpolant and its three partials from one cell.
// The derivative goes to zero along the crossing axis at each cell face.
@if(MODEL_REST_POSITION)
fn sample_noise_and_grad(p: vec3<f32>) -> vec4<f32> {
    if (surface.kind_and_flags.z > 0u) {
        let s = textureSampleLevel(surface_noise, surface_noise_sampler, p / 16.0, 0.0);
        return vec4<f32>(s.r, (s.gba * 2.0 - 1.0) * 3.0);
    }
    let i = floor(p);
    let f = fract(p);
    let u = f * f * (3.0 - 2.0 * f);
    let du = 6.0 * f * (1.0 - f);
    // Lanes are yz = 00, 10, 01, 11 on each x face.
    let left = vec4(hash3(i), hash3(i + vec3(0.0, 1.0, 0.0)),
                    hash3(i + vec3(0.0, 0.0, 1.0)), hash3(i + vec3(0.0, 1.0, 1.0)));
    let right = vec4(hash3(i + vec3(1.0, 0.0, 0.0)), hash3(i + vec3(1.0, 1.0, 0.0)),
                     hash3(i + vec3(1.0, 0.0, 1.0)), hash3(i + vec3(1.0, 1.0, 1.0)));
    let x = mix(left, right, u.x);
    let y = mix(x.xz, x.yw, u.y);
    let slope = right - left;
    let gx = mix(slope.xz, slope.yw, u.y);
    let grad = du * vec3(mix(gx.x, gx.y, u.z), mix(x.y - x.x, x.w - x.z, u.z), y.y - y.x);
    return vec4(mix(y.x, y.y, u.z), grad);
}

@if(MODEL_REST_POSITION)
fn grain(p: vec3<f32>, kind: u32) -> vec4<f32> {
    var sample = sample_noise_and_grad(p);
    if (kind == 0u) {
        let s = sin(p.xz * 3.0);
        let c = cos(p.xz * 3.0);
        sample.x = mix(sample.x, s.x * s.y * 0.5 + 0.5, 0.45);
        sample.y += c.x * s.y * 1.2;
        sample.w += s.x * c.y * 1.2;
    } else if (kind == 5u) {
        let phase = p.y * 1.8 + sample.x * 2.2;
        sample.x = mix(sample.x, sin(phase) * 0.5 + 0.5, 0.35);
        sample.z += cos(phase) * 1.4;
    }
    return sample;
}

// The cavern's reflection cube is painted by a formula of direction alone
// (`cavern_radiance` in surface.rs). Compact figures evaluate the formula, which
// costs less than the probe search and two cube samples it replaces.
// `horizon` is the falloff the cube's blur would have chosen.
@if(MODEL_COMPACT_LIGHTING && ENVIRONMENT_MAP)
fn cavern(up: f32, horizon: f32, back: f32) -> vec3<f32> {
    return vec3(0.021, 0.02275, 0.02975)
        + vec3(0.32, 0.25, 0.19) * (horizon * (0.65 + 0.35 * back))
        + vec3(0.14, 0.18, 0.28) * max(up, 0.0)
        + vec3(0.05, 0.045, 0.04) * max(-up, 0.0);
}

// Every light adds its own diffuse part. They then share one highlight, from
// the direction most of the light comes from: a figure this size on screen
// shows one clear glint, and a second would cost as much as the first.
@if(MODEL_COMPACT_LIGHTING)
fn model_lighting(in: PbrInput) -> vec4<f32> {
    let N = in.N;
    let V = in.V;
    let nv = saturate(dot(N, V));
    let base = in.material.base_color;
    let metal = in.material.metallic;
    let diffuse = base.rgb * (1.0 - metal);
    let reflectance = in.material.reflectance;
    let f0 = mix(0.16 * reflectance * reflectance, base.rgb, metal);
    // Keep narrow highlights from flickering on subpixel triangles.
    let roughness = max(in.material.perceptual_roughness, 0.28);

    var sum = vec3(0.0);
    var toward = vec3(0.0);
    let view_z = (view_bindings::view.view_from_world * in.world_position).z;
    let cluster = clustering::view_fragment_cluster_index(in.frag_coord.xy, view_z, in.is_orthographic);
    let ranges = clustering::unpack_clusterable_object_index_ranges(cluster);
    for (var i = ranges.first_point_light_index_offset; i < ranges.first_spot_light_index_offset; i++) {
        let id = clustering::get_clusterable_object_id(i);
        let to_light = view_bindings::clustered_lights.data[id].position_radius.xyz - in.world_position.xyz;
        let turned = dot(N, to_light);
        let colour = view_bindings::clustered_lights.data[id].color_inverse_square_range;
        let d2 = max(dot(to_light, to_light), 0.0001);
        let factor = d2 * colour.w;
        // Cluster membership is conservative. Skip lights whose range
        // fade or cosine would zero the entire diffuse and specular term.
        if (factor >= 1.0 || turned <= 0.0) { continue; }
        let fade = 1.0 - factor * factor;
        let near = inverseSqrt(d2);
        let part = colour.rgb * (fade * fade * near * near * near * turned);
        sum += part;
        toward += to_light * (near * part.g);
    }
    for (var i = 0u; i < view_bindings::lights.n_directional_lights; i++) {
        let L = view_bindings::lights.directional_lights[i].direction_to_light.xyz;
        let part = view_bindings::lights.directional_lights[i].color.rgb * max(dot(N, L), 0.0);
        sum += part;
        toward += L * part.g;
    }

    // One isotropic GGX lobe. The simple material recipes have no
    // transmission, clear coat or anisotropic layer.
    let L = toward * inverseSqrt(max(dot(toward, toward), 1e-12));
    let h = V + L;
    let H = h * inverseSqrt(max(dot(h, h), 0.00001));
    let nh = saturate(dot(N, H));
    let grazing = 1.0 - saturate(dot(V, H));
    let g2 = grazing * grazing;
    let F = f0 + (vec3(1.0) - f0) * (g2 * g2 * grazing);
    let a = roughness * roughness;
    let d = nh * nh * (a * a - 1.0) + 1.0;
    // Schlick approximation to Smith masking for direct lights.
    let k = (1.0 + roughness) * (1.0 + roughness) * 0.125;
    let visibility = mix(saturate(dot(N, L)), 1.0, k) * mix(nv, 1.0, k);
    let glint = F * (a * a / max(4.0 * visibility * d * d, 0.000001));
    var light = (diffuse + glint) * sum * 0.318309886;

    // Fully rough ambient reflection is flat, whatever the angle.
    let ambient = view_bindings::lights.ambient_color.rgb;
    let glossy = lighting::EnvBRDFApprox(f0, lighting::F_AB(roughness, nv));
    light += (diffuse * 0.45 + glossy * saturate(dot(f0, vec3(16.5)))) * ambient;
    @if(ENVIRONMENT_MAP) {
        let R = reflect(-V, N);
        let level = 1.0 - abs(R.y);
        let bounce = cavern(N.y, 1.0 - abs(N.y), max(-N.z, 0.0));
        let mirrored = cavern(R.y, level * sqrt(level), max(-R.z, 0.0));
        light += (diffuse * bounce + glossy * mirrored) * view_bindings::light_probes.intensity_for_view;
    }
    let exposure = view_bindings::view.exposure;
    let glow = in.material.emissive;
    return vec4(light * exposure + glow.rgb * base.a * mix(1.0, exposure, glow.a), base.a);
}

// A cool light from behind, on the side the key leaves dark. It is not tinted
// by the surface alone: dark hide and iron need the edge most.
fn edge_light(key: f32, facing: f32, base: vec3<f32>) -> vec3<f32> {
    // A narrow band: any wider and it veils the dark surfaces it outlines.
    let band = smoothstep(0.58, 0.96, 1.0 - facing);
    let shaded = 1.0 - key;
    return (vec3(0.03, 0.045, 0.09) + base * vec3(0.45, 0.62, 1.0)) * (band * shaded * edge_here());
}

// The carried torch hangs beside the head it lights. Roll strong light off
// by its brightest channel, so near surfaces keep their hue and their form
// instead of clipping to one flat patch.
fn roll_off(color: vec3<f32>) -> vec3<f32> {
    let peak = max(color.r, max(color.g, color.b));
    if (peak <= 0.8) { return color; }
    let over = peak - 0.8;
    return color * ((0.8 + over / (1.0 + over * 0.9)) / peak);
}

// Strong torchlight turns skin, leather and dyed cloth the same orange. Hold
// each near its own pigment, and keep part of the light's color. Metal shows
// what it reflects, so it takes the light as it comes.
fn hold_pigment(color: vec3<f32>, base: vec3<f32>) -> vec3<f32> {
    if (kind_here() == 2u) { return color; }
    let weights = vec3(0.2126, 0.7152, 0.0722);
    let own = base * (dot(color, weights) / max(dot(base, weights), 0.02));
    return mix(color, own, 0.55);
}

// The tone curve takes some color out of the middle tones a dungeon mostly
// consists of. Give figures theirs back, and leave the rock to its own palette.
fn enrich(color: vec3<f32>) -> vec3<f32> {
    let luma = dot(color, vec3(0.2126, 0.7152, 0.0722));
    return max(mix(vec3(luma), color, 1.12), vec3(0.0));
}

// How far a surface turns to the painter's key: up, left and toward the
// viewer. Room lights come from anywhere, or from everywhere at once, and
// either leaves a figure flat. This one follows the camera, so a body always
// has a lit side, a shaded side and a clear edge between them.
fn key_light(N: vec3<f32>) -> f32 {
    // Unit length already, and a turned camera keeps it so.
    let toward = (view_bindings::view.world_from_view * vec4(-0.7223, 0.6019, 0.3411, 0.0)).xyz;
    return smoothstep(-0.02, 0.50, dot(N, toward));
}

// A drawn contour: the lit side darkens as it turns out of sight, where the
// rim light does not reach. It parts an arm from the body behind it.
fn contour(key: f32, facing: f32) -> f32 {
    let inked = 1.0 - smoothstep(0.08, 0.46, facing);
    return 1.0 - 0.62 * inked * key;
}

// Weigh the light a room gives by that key: warm on lit planes, cool violet in
// shadow. Skin glows red through its shadows instead.
// The key fades where the room is already bright, as beside the torch.
fn form(key: f32, lit: vec3<f32>) -> vec3<f32> {
    var shade = vec3(0.52, 0.49, 0.72);
    if (kind_here() == 4u) { shade = vec3(0.80, 0.46, 0.48); }
    // Metal is made of reflections; a painted shadow would only dull it.
    if (kind_here() == 2u) { shade = vec3(0.70, 0.72, 0.86); }
    let bright = max(lit.r, max(lit.g, lit.b));
    let full = vec3(1.0) + vec3(1.45, 1.38, 1.22) / (1.0 + 3.0 * bright * bright);
    return mix(shade, full, key);
}

// Only embroidered cloth has a texture to look up. Every other compact surface
// is a few numbers and its painted vertices, so read just those.
@if(MODEL_COMPACT_LIGHTING && !BINDLESS && !VERTEX_UVS_A)
fn surface_input(in: VertexOutput, is_front: bool) -> PbrInput {
    var input = pbr_input_new();
    input.frag_coord = in.position;
    input.world_position = in.world_position;
    input.world_normal = in.world_normal;
    input.V = calculate_view(in.world_position, false);
    input.N = normalize(in.world_normal);
    input.material.flags = pbr_bindings::material.flags;
    if ((input.material.flags & STANDARD_MATERIAL_FLAGS_DOUBLE_SIDED_BIT) != 0u
        && !winding_corrected_front_facing(mesh[in.instance_index].flags, is_front)) {
        input.N = -input.N;
    }
    input.material.base_color = pbr_bindings::material.base_color;
    @if(VERTEX_COLORS)
    input.material.base_color *= in.color;
    input.material.emissive = pbr_bindings::material.emissive;
    input.material.metallic = pbr_bindings::material.metallic;
    input.material.perceptual_roughness = pbr_bindings::material.perceptual_roughness;
    input.material.reflectance = pbr_bindings::material.reflectance;
    input.material.alpha_cutoff = pbr_bindings::material.alpha_cutoff;
    return input;
}
@else
fn surface_input(in: VertexOutput, is_front: bool) -> PbrInput {
    return pbr_input_from_standard_material(in, is_front);
}

@fragment
fn fragment(
    in: VertexOutput,
    @if(MODEL_REST_POSITION)
    @location(8) rest_position: vec3<f32>,
    @if(MODEL_JOINED)
    @location(8) @interpolate(flat) joined_surface: u32,
    @builtin(front_facing) is_front: bool,
) -> FragmentOutput {
    var pbr_input = surface_input(in, is_front);
    @if(MODEL_JOINED) {
        let worn = surface.joined[joined_surface];
        pbr_input.material.metallic = worn.x;
        pbr_input.material.perceptual_roughness = worn.y;
        pbr_input.material.reflectance = vec3(worn.z);
        surface_kind = u32(worn.w);
        edge_strength = fract(worn.w) * 2.0;
    }
    @if(VERTEX_COLORS) {
        // Opacity ends at one. Solid parts store three less their baked contact
        // shade there, and the pigment stays exactly as painted.
        if (in.color.a > 1.0) {
            let base = pbr_input.material.base_color;
            pbr_input.material.base_color = vec4(base.rgb * (3.0 - in.color.a), base.a / in.color.a);
        }
    }
    let lit = (pbr_input.material.flags & STANDARD_MATERIAL_FLAGS_UNLIT_BIT) == 0u;

    @if(MODEL_REST_POSITION) {
        // Evaluate derivatives before any non-uniform branches. Track the pixel
        // footprint in noise cells, including stretched wood and brushed metal.
        let kind = surface.kind_and_flags.x;
        var stretch = vec3(1.0);
        if (kind == 3u) {
            stretch = vec3(2.2, 0.35, 2.2);
        } else if (kind == 2u) {
            stretch = vec3(1.4, 0.7, 1.4);
        }
        let dx = dpdx(in.world_position.xyz);
        let dy = dpdy(in.world_position.xyz);
        let local_x = dpdx(rest_position) * stretch;
        let local_y = dpdy(rest_position) * stretch;
        let footprint = max(length(local_x), length(local_y)) * surface.detail.x;
        let weight = 1.0 - smoothstep(0.4, 1.0, footprint);
        if (lit) {
            if (weight > 0.0) {
                let ng = grain(rest_position * stretch * surface.detail.x, kind);
                // Recover the world tangent gradient from the two screen-space
                // slopes, including skinning and cloth deformation. Limit spikes
                // at grazing angles and across degenerate triangles.
                let r1 = cross(dy, pbr_input.N);
                let r2 = cross(pbr_input.N, dx);
                let det = dot(dx, r1);
                let g = r1 * dot(ng.yzw, local_x) + r2 * dot(ng.yzw, local_y);
                let divisor = max(max(abs(det), length(g) * 0.25), 1e-16);
                let tangent_grad = g * (sign(det) / divisor);
                pbr_input.N = normalize(pbr_input.N - tangent_grad * (surface.detail.y * 0.12 * weight));

                let centered = (ng.x - 0.5) * 2.0 * weight;
                let wear_bias = max(0.0, centered) * 0.08 * surface.finish.y;
                pbr_input.material.perceptual_roughness = clamp(
                    pbr_input.material.perceptual_roughness + centered * surface.detail.z + wear_bias,
                    0.05, 1.0,
                );
                pbr_input.material.base_color = vec4<f32>(
                    clamp(pbr_input.material.base_color.rgb * (1.0 + centered * surface.detail.w), vec3(0.0), vec3(1.0)),
                    pbr_input.material.base_color.a,
                );
            }

            let ndotv = saturate(dot(pbr_input.N, pbr_input.V));
            let rim = pow(1.0 - ndotv, 3.2) * surface.finish.x;
            if (kind == 7u) {
                pbr_input.material.emissive += vec4<f32>(pbr_input.material.base_color.rgb * rim * 1.5, 0.0);
            } else if (kind == 0u) {
                // Soft velvety fuzz sheen on cloth at grazing angles.
                let sheen = pow(1.0 - ndotv, 2.2) * surface.finish.x * 0.35;
                pbr_input.material.emissive += vec4<f32>(pbr_input.material.base_color.rgb * sheen, 0.0);
            } else if (kind == 4u) {
                // Soft organic wrap scatter on skin at grazing angles.
                let wrap = pow(1.0 - ndotv, 2.5) * surface.finish.x * 0.45;
                pbr_input.material.emissive += vec4<f32>(pbr_input.material.base_color.rgb * wrap, 0.0);
            } else {
                pbr_input.material.emissive += vec4<f32>(pbr_input.material.base_color.rgb * rim * 0.25, 0.0);
            }
        }
    }

    pbr_input.material.base_color = alpha_discard(
        pbr_input.material.flags,
        pbr_input.material.alpha_cutoff,
        pbr_input.material.base_color,
    );

    var out: FragmentOutput;
    // Match the standard forward pass. Undisclosed light must not tint
    // our client's intentionally unlit silhouettes.
    if (lit) {
        @if(MODEL_COMPACT_LIGHTING)
        out.color = model_lighting(pbr_input);
        @else
        out.color = apply_pbr_lighting(pbr_input);
        let glow = pbr_input.material.emissive.rgb;
        if (max(glow.r, max(glow.g, glow.b)) < 0.25) {
            let held = hold_pigment(out.color.rgb, pbr_input.material.base_color.rgb);
            let key = key_light(pbr_input.N);
            let facing = saturate(dot(pbr_input.N, pbr_input.V));
            out.color = vec4(
                enrich(roll_off(held * form(key, held) * contour(key, facing))) + edge_light(key, facing, pbr_input.material.base_color.rgb) * out.color.a,
                out.color.a,
            );
        }
    } else {
        out.color = pbr_input.material.base_color;
    }
    // The compact view is always fogged by distance alone, so it skips the
    // general path's choice of falloff and its light scattered in the fog.
    @if(MODEL_COMPACT_LIGHTING && DISTANCE_FOG && !TONEMAP_IN_SHADER && !PREMULTIPLY_ALPHA)
    out.color = linear_fog(view_bindings::fog, out.color, distance(in.world_position.xyz, view_bindings::view.world_position.xyz), vec3(0.0));
    @else
    out.color = main_pass_post_lighting_processing(pbr_input, out.color);
    return out;
}
