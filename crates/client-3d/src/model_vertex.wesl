// Detailed and joined figures. Keep the standard Bevy forward_io outputs at
// their original locations and carry one more: the point where surface detail is
// sampled, or the surface that a joined mesh gives each vertex.
import bevy_pbr::render::{
    forward_io::{Vertex, decompress_vertex},
    mesh_bindings,
    mesh_functions,
    skinning,
    view_transformations::position_world_to_clip,
};

struct ModelVertexOutput {
    @builtin(position) position: vec4<f32>,
    @location(0) world_position: vec4<f32>,
    @location(1) world_normal: vec3<f32>,
    @if(VERTEX_UVS_A)
    @location(2) uv: vec2<f32>,
    @if(VERTEX_UVS_B)
    @location(3) uv_b: vec2<f32>,
    @if(VERTEX_TANGENTS)
    @location(4) world_tangent: vec4<f32>,
    @if(VERTEX_COLORS)
    @location(5) color: vec4<f32>,
    @if(VERTEX_OUTPUT_INSTANCE_INDEX)
    @location(6) @interpolate(flat) instance_index: u32,
    @if(VISIBILITY_RANGE_DITHER)
    @location(7) @interpolate(flat) visibility_range_dither: i32,
    @if(MODEL_JOINED)
    @location(8) @interpolate(flat) joined_surface: u32,
    @if(!MODEL_JOINED)
    @location(8) rest_position: vec3<f32>,
}

@vertex
fn vertex(
    input: Vertex,
    @if(MODEL_CPU_REST_POSITION)
    @location(8) rest_position: vec3<f32>,
) -> ModelVertexOutput {
    var out: ModelVertexOutput;
    // Rest detail and lighting both need the original object-space values.
    // Read the instance index directly from the input, as in Bevy's DX12 path.
    let v = decompress_vertex(input, input.instance_index);
    @if(MODEL_CPU_REST_POSITION)
    out.rest_position = rest_position;
    @if(!MODEL_CPU_REST_POSITION && !MODEL_JOINED)
    out.rest_position = v.position;
    // A rigid vertex has one joint. See tell_surfaces in rigid.rs.
    @if(MODEL_JOINED)
    out.joined_surface = v.joint_indices.y;

    // Match the prepass transforms, including the skin's inverse-transpose normal.
    @if(MODEL_JOINED && SKINS_USE_UNIFORM_BUFFERS)
    let world_from_local = skinning::joint_matrices.data[v.joint_indices.x];
    @if(MODEL_JOINED && !SKINS_USE_UNIFORM_BUFFERS)
    let world_from_local = skinning::joint_matrices[mesh_bindings::mesh[input.instance_index].current_skin_index + v.joint_indices.x];
    @if(SKINNED && !MODEL_JOINED)
    let world_from_local = skinning::skin_model(v.joint_indices, v.joint_weights, input.instance_index);
    @if(!SKINNED)
    let world_from_local = mesh_functions::get_world_from_local(input.instance_index);
    @if(SKINNED)
    out.world_normal = skinning::skin_normals(world_from_local, v.normal);
    @else
    out.world_normal = mesh_functions::mesh_normal_local_to_world(v.normal, input.instance_index);
    out.world_position = mesh_functions::mesh_position_local_to_world(world_from_local, vec4<f32>(v.position, 1.0));
    out.position = position_world_to_clip(out.world_position.xyz);
    @if(VERTEX_UVS_A)
    out.uv = v.uv;
    @if(VERTEX_UVS_B)
    out.uv_b = v.uv_b;
    @if(VERTEX_TANGENTS)
    out.world_tangent = mesh_functions::mesh_tangent_local_to_world(world_from_local, v.tangent, input.instance_index);
    @if(VERTEX_COLORS)
    out.color = v.color;
    @if(VERTEX_OUTPUT_INSTANCE_INDEX)
    out.instance_index = input.instance_index;
    @if(VISIBILITY_RANGE_DITHER) {
        let mesh_world = mesh_functions::get_world_from_local(input.instance_index);
        out.visibility_range_dither = mesh_functions::get_visibility_range_dither_level(input.instance_index, mesh_world[3]);
    }
    return out;
}
