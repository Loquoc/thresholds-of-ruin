// Procedural surface micro-detail for 3D creatures, equipment, and props.
// Driven by SurfaceParams + optional shared 3D noise texture without requiring
// UV maps or tangent attributes on procedural meshes.
import bevy_pbr::render::{
    pbr_fragment::pbr_input_from_standard_material,
    pbr_functions::{alpha_discard, main_pass_post_lighting_processing},
    forward_io::{VertexOutput, FragmentOutput},
    pbr_types::{PbrInput, STANDARD_MATERIAL_FLAGS_UNLIT_BIT},
};

@if(!MODEL_COMPACT_LIGHTING)
import bevy_pbr::render::pbr_functions::apply_pbr_lighting;
@if(MODEL_COMPACT_LIGHTING)
import bevy_pbr::render::{
    clustered_forward as clustering,
    mesh_view_bindings as view_bindings,
    pbr_ambient::ambient_light,
};
@if(MODEL_COMPACT_LIGHTING && ENVIRONMENT_MAP)
import bevy_pbr::light_probe::environment_map;
@if(MODEL_COMPACT_LIGHTING && ENVIRONMENT_MAP)
import bevy_pbr::render::pbr_lighting as lighting;

struct SurfaceParams {
    // x: SurfaceKind (0=Cloth, 1=Leather, 2=Metal, 3=Wood, 4=Skin, 5=Chitin, 6=Stone, 7=Spectral, 8=Glass, 9=Emissive)
    // y: detail_enabled (0/1)
    // z: baked_noise (0/1), w: compact lighting (0/1)
    kind_and_flags: vec4<u32>,
    // x: noise_scale, y: normal_strength, z: roughness_variation, w: albedo_variation
    detail: vec4<f32>,
    // x: rim_strength, y: wear
    finish: vec4<f32>,
}

@group(constants::MATERIAL_BIND_GROUP) @binding(100) var<uniform> surface: SurfaceParams;
@group(constants::MATERIAL_BIND_GROUP) @binding(101) var surface_noise: texture_3d<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(102) var surface_noise_sampler: sampler;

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

// Direct lights share a single isotropic GGX lobe. The simple material
// recipes have no transmission, clear coat or anisotropic layer.
@if(MODEL_COMPACT_LIGHTING)
fn direct_model_light(N: vec3<f32>, V: vec3<f32>, L: vec3<f32>, nv: f32,
                      diffuse: vec3<f32>, f0: vec3<f32>, a2: f32, k: f32) -> vec3<f32> {
    let nl = saturate(dot(N, L));
    let h = V + L;
    let H = h * inverseSqrt(max(dot(h, h), 0.00001));
    let nh = saturate(dot(N, H));
    let grazing = 1.0 - saturate(dot(V, H));
    let g2 = grazing * grazing;
    let F = f0 + (vec3(1.0) - f0) * (g2 * g2 * grazing);
    let d = nh * nh * (a2 - 1.0) + 1.0;
    // Schlick approximation to Smith masking for direct lights.
    let visibility = mix(nl, 1.0, k) * mix(nv, 1.0, k);
    let specular = a2 / max(4.0 * visibility * d * d, 0.000001);
    return (diffuse + F * specular) * (nl * 0.318309886);
}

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
    let a = roughness * roughness;
    let k = (1.0 + roughness) * (1.0 + roughness) * 0.125;
    var light = ambient_light(in.world_position, N, V, nv, diffuse, f0, roughness, vec3(1.0));
    let view_z = (view_bindings::view.view_from_world * in.world_position).z;
    let cluster = clustering::view_fragment_cluster_index(in.frag_coord.xy, view_z, in.is_orthographic);
    var ranges = clustering::unpack_clusterable_object_index_ranges(cluster);
    for (var i = ranges.first_point_light_index_offset; i < ranges.first_spot_light_index_offset; i++) {
        let id = clustering::get_clusterable_object_id(i);
        let to_light = view_bindings::clustered_lights.data[id].position_radius.xyz - in.world_position.xyz;
        let colour = view_bindings::clustered_lights.data[id].color_inverse_square_range;
        let d2 = max(dot(to_light, to_light), 0.0001);
        let factor = d2 * colour.w;
        // Cluster membership is conservative. Skip lights whose range
        // fade or cosine would zero the entire diffuse and specular term.
        if (factor >= 1.0 || dot(N, to_light) <= 0.0) { continue; }
        let fade = 1.0 - factor * factor;
        let L = to_light * inverseSqrt(d2);
        light += colour.rgb * (fade * fade / d2) * direct_model_light(N, V, L, nv, diffuse, f0, a * a, k);
    }
    for (var i = 0u; i < view_bindings::lights.n_directional_lights; i++) {
        let L = view_bindings::lights.directional_lights[i].direction_to_light.xyz;
        if (dot(N, L) <= 0.0) { continue; }
        light += view_bindings::lights.directional_lights[i].color.rgb * direct_model_light(N, V, L, nv, diffuse, f0, a * a, k);
    }
    @if(ENVIRONMENT_MAP) {
        var layer: lighting::LayerLightingInput;
        layer.N = N;
        layer.NdotV = nv;
        layer.R = reflect(-V, N);
        layer.perceptual_roughness = roughness;
        layer.roughness = a;
        let bounce = environment_map::compute_radiances(layer, &ranges, in.world_position.xyz, false);
        light += diffuse * bounce.irradiance + bounce.radiance * lighting::EnvBRDFApprox(f0, lighting::F_AB(roughness, nv));
    }
    let exposure = view_bindings::view.exposure;
    let glow = in.material.emissive;
    return vec4(light * exposure + glow.rgb * base.a * mix(1.0, exposure, glow.a), base.a);
}

@fragment
fn fragment(
    in: VertexOutput,
    @if(MODEL_REST_POSITION)
    @location(8) rest_position: vec3<f32>,
    @builtin(front_facing) is_front: bool,
) -> FragmentOutput {
    var pbr_input: PbrInput = pbr_input_from_standard_material(in, is_front);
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
    } else {
        out.color = pbr_input.material.base_color;
    }
    out.color = main_pass_post_lighting_processing(pbr_input, out.color);
    return out;
}
