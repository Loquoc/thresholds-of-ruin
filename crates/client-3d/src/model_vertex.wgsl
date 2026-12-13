// Detailed forward pass only. Keep the standard Bevy forward_io outputs at
// their original locations and carry one more interpolant for surface detail.
#import bevy_pbr::{
    forward_io::Vertex,
    mesh_functions,
    skinning,
    view_transformations::position_world_to_clip,
}

struct ModelVertexOutput {
    @builtin(position) position: vec4<f32>,
    @location(0) world_position: vec4<f32>,
    @location(1) world_normal: vec3<f32>,
#ifdef VERTEX_UVS_A
    @location(2) uv: vec2<f32>,
#endif
#ifdef VERTEX_UVS_B
    @location(3) uv_b: vec2<f32>,
#endif
#ifdef VERTEX_TANGENTS
    @location(4) world_tangent: vec4<f32>,
#endif
#ifdef VERTEX_COLORS
    @location(5) color: vec4<f32>,
#endif
#ifdef VERTEX_OUTPUT_INSTANCE_INDEX
    @location(6) @interpolate(flat) instance_index: u32,
#endif
#ifdef VISIBILITY_RANGE_DITHER
    @location(7) @interpolate(flat) visibility_range_dither: i32,
#endif
    @location(8) rest_position: vec3<f32>,
}

@vertex
fn vertex(
    v: Vertex,
#ifdef MODEL_CPU_REST_POSITION
    @location(8) rest_position: vec3<f32>,
#endif
) -> ModelVertexOutput {
    var out: ModelVertexOutput;
#ifdef MODEL_CPU_REST_POSITION
    out.rest_position = rest_position;
#else
    out.rest_position = v.position;
#endif

    // Match the prepass transforms, including the skin's inverse-transpose normal.
#ifdef SKINNED
    let world_from_local = skinning::skin_model(v.joint_indices, v.joint_weights, v.instance_index);
    out.world_normal = skinning::skin_normals(world_from_local, v.normal);
#else
    let world_from_local = mesh_functions::get_world_from_local(v.instance_index);
    out.world_normal = mesh_functions::mesh_normal_local_to_world(v.normal, v.instance_index);
#endif
    out.world_position = mesh_functions::mesh_position_local_to_world(world_from_local, vec4<f32>(v.position, 1.0));
    out.position = position_world_to_clip(out.world_position.xyz);
#ifdef VERTEX_UVS_A
    out.uv = v.uv;
#endif
#ifdef VERTEX_UVS_B
    out.uv_b = v.uv_b;
#endif
#ifdef VERTEX_TANGENTS
    out.world_tangent = mesh_functions::mesh_tangent_local_to_world(world_from_local, v.tangent, v.instance_index);
#endif
#ifdef VERTEX_COLORS
    out.color = v.color;
#endif
#ifdef VERTEX_OUTPUT_INSTANCE_INDEX
    out.instance_index = v.instance_index;
#endif
#ifdef VISIBILITY_RANGE_DITHER
    let mesh_world = mesh_functions::get_world_from_local(v.instance_index);
    out.visibility_range_dither = mesh_functions::get_visibility_range_dither_level(v.instance_index, mesh_world[3]);
#endif
    return out;
}
