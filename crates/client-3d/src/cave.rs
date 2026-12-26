//! The cave motif: seamless sculpted rock built from the known solid cells,
//! with crystals, stalagmites and rubble grown from cell identities.
//!
//! Every exposed cell face is subdivided and displaced by a noise field
//! sampled in world space. Neighbouring faces share lattice points, so they
//! displace identically and the rock stays watertight across cells and
//! chunks. Meshes are flat shaded for a faceted, hand-cut look; vertex colour
//! carries ambient occlusion and a separate current/light/memory mask.
use super::lighting::Appearance;
use bevy::{
    asset::uuid_handle,
    mesh::MeshVertexBufferLayoutRef,
    pbr::{
        ExtendedMaterial, MaterialExtension, MaterialExtensionKey, MaterialExtensionPipeline,
        MeshPipelineKey,
    },
    prelude::*,
    render::render_resource::{
        AsBindGroup, FragmentState, RenderPipelineDescriptor, SpecializedMeshPipelineError,
    },
    shader::{ShaderDefVal, ShaderRef},
};
use std::collections::{HashMap, HashSet};

pub const SHADER: Handle<Shader> = uuid_handle!("6b0f3c1e-5d7a-4c2b-9f4e-2a8d1c7e9b30");
pub const CHUNK: i32 = 8;
/// Face subdivisions per cell edge.
const N: i32 = 3;
type FaceGrid = [[Vec3; (N + 1) as usize]; (N + 1) as usize];

#[derive(Clone, Copy)]
struct SurfaceFace {
    cell: IVec3,
    direction: IVec3,
}

pub type CaveMaterial = ExtendedMaterial<StandardMaterial, CaveExtension>;

#[derive(Asset, AsBindGroup, Reflect, Debug, Clone, Default)]
#[bind_group_data(CaveShaderKey)]
pub struct CaveExtension {
    #[uniform(100)]
    pub params: CaveParams,
    /// Baked noise for render profiles that read it instead of hashing per
    /// pixel: lattice values, then whole noise sums with their slopes. Both
    /// stay unset, and unread, otherwise.
    #[texture(101, dimension = "3d")]
    #[sampler(102)]
    pub lattice: Option<Handle<Image>>,
    #[texture(103, dimension = "3d")]
    pub sums: Option<Handle<Image>>,
    /// Bedrock seam distance and three scales of floor grain for baked diffuse lighting.
    #[texture(104)]
    pub stone_gaps: Option<Handle<Image>>,
    /// Rock painted ahead of time, for meshes placed by [`atlas::RockAtlas`].
    #[texture(105)]
    #[sampler(106)]
    pub paint: Option<Handle<Image>>,
    #[texture(107)]
    pub relief: Option<Handle<Image>>,
    /// The lamps near the camera, for painted rock lit at its corners.
    #[texture(108, sample_type = "float", filterable = false, visibility(vertex))]
    pub lamps: Option<Handle<Image>>,
}

/// Ordinary sculpted rock can omit the other 23 surface recipes and their
/// transitions. Every styled or blended surface shares one pipeline per
/// profile, regardless of palette, light level or cutaway state. Under diffuse
/// lighting, which marks a small GPU, that pipeline shades each pixel with one
/// recipe: the blending code alone took a tablet from 26 frames a second to 6.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct CaveShaderKey {
    sculpted_only: bool,
    baked: bool,
    diffuse: bool,
    painted: bool,
}

impl From<&CaveExtension> for CaveShaderKey {
    fn from(extension: &CaveExtension) -> Self {
        let light = extension.params.light;
        let painted = extension.paint.is_some();
        Self {
            // Painted rock runs no recipe, so every surface shares one shader.
            sculpted_only: !painted && light.w == 0.0 && extension.params.mix_meta.x < 0.0,
            baked: light.y > 0.5,
            diffuse: light.z > 0.5,
            painted,
        }
    }
}

impl CaveShaderKey {
    fn specialize_forward(self, defs: &mut Vec<ShaderDefVal>) {
        if self.sculpted_only {
            defs.push("CAVE_SCULPTED_ONLY".into());
        }
        if self.baked {
            defs.push("CAVE_BAKED_NOISE".into());
        }
        if self.diffuse {
            defs.push("CAVE_DIFFUSE".into());
        }
        if self.painted {
            defs.push("CAVE_PAINTED".into());
        }
    }
}

pub(crate) mod atlas;
mod cutaway;
mod ground_relief;
mod landmarks;
mod megalith;
pub mod mix;
mod neighborhood;
mod relief;
#[cfg(test)]
mod tests;
mod uniform;
pub use cutaway::RoofLip;
pub use mix::{BiomeMix, HeroPair, MixKey, MixStyle};
use relief::FaceMarks;
pub use uniform::CaveParams;

fn shadow_fragment(vertex_defs: &[ShaderDefVal]) -> FragmentState {
    // Bevy includes the material bind group and depth emulation flags in the
    // prepass vertex definitions even when the default pipeline has no fragment.
    let mut shader_defs = vertex_defs.to_vec();
    shader_defs.push("CAVE_SHADOW_PASS".into());
    FragmentState {
        shader: SHADER,
        shader_defs,
        ..default()
    }
}

impl MaterialExtension for CaveExtension {
    fn fragment_shader() -> ShaderRef {
        ShaderRef::Handle(SHADER)
    }

    fn prepass_fragment_shader() -> ShaderRef {
        // The camera depth/normal pass must dissolve exactly the same rock as
        // the colour pass, or an invisible ceiling still hides every creature.
        ShaderRef::Handle(SHADER)
    }

    fn specialize(
        _pipeline: &MaterialExtensionPipeline,
        descriptor: &mut RenderPipelineDescriptor,
        _layout: &MeshVertexBufferLayoutRef,
        key: MaterialExtensionKey<Self>,
    ) -> Result<(), SpecializedMeshPipelineError> {
        let prepass = descriptor.vertex.shader_defs.iter().any(|definition| {
            matches!(definition, ShaderDefVal::Bool(name, true) if name == "PREPASS_PIPELINE")
        });
        let depth_only = key.mesh_key.contains(MeshPipelineKey::DEPTH_PREPASS)
            && !key.mesh_key.intersects(
                MeshPipelineKey::NORMAL_PREPASS
                    | MeshPipelineKey::MOTION_VECTOR_PREPASS
                    | MeshPipelineKey::DEFERRED_PREPASS,
            );
        if prepass && depth_only {
            // Opaque shadow views normally omit fragment processing altogether.
            // Run only the presentation cutaway, not the cave's material shader,
            // so the artistic key can enter the opening shown by the camera.
            descriptor.fragment = Some(shadow_fragment(&descriptor.vertex.shader_defs));
        } else if !prepass {
            if let Some(fragment) = descriptor.fragment.as_mut() {
                key.bind_group_data
                    .specialize_forward(&mut fragment.shader_defs);
                if key.bind_group_data.painted {
                    let vertex = &mut descriptor.vertex;
                    key.bind_group_data
                        .specialize_forward(&mut vertex.shader_defs);
                    vertex.shader = SHADER;
                    vertex.entry_point = Some("painted_vertex".into());
                    fragment.entry_point = Some("painted_fragment".into());
                }
                if crate::props::profile_builds() {
                    eprintln!(
                        "3d_cave_pipeline sculpted_only={} baked={} diffuse={} painted={}",
                        key.bind_group_data.sculpted_only,
                        key.bind_group_data.baked,
                        key.bind_group_data.diffuse,
                        key.bind_group_data.painted
                    );
                }
            }
        }
        Ok(())
    }
}

/// One known solid cell, in Bevy space (y up).
#[derive(Clone, Copy, PartialEq)]
pub struct Solid {
    /// Visible now, or only remembered.
    pub seen: bool,
    /// Explicit server illumination; remembered values never emit light.
    pub lit: bool,
    /// Stable identity, so decoration is the same every visit.
    pub key: u64,
}

/// Which crystal colour a cluster grows in.
#[derive(Clone, Copy)]
pub enum Glow {
    Teal,
    Violet,
}

impl Glow {
    pub fn light(self) -> Color {
        match self {
            Glow::Teal => Color::srgb(0.3, 1.0, 0.85),
            Glow::Violet => Color::srgb(0.7, 0.4, 1.0),
        }
    }
}

/// A chunk's built geometry.
pub struct ChunkMeshes {
    /// Default sculpted cave rock mesh (`CaveSurface::Sculpted`).
    pub rock: Option<Mesh>,
    /// Per-surface meshes for styled cells in this chunk (stone masonry, wood
    /// planking, limestone, basalt, grey mist), rendered with their own material
    /// so adjacent rooms never overwrite each other's appearance.
    pub styled_rock: Vec<(CaveSurface, Mesh)>,
    /// Canonical pairwise biome-mixed meshes in this chunk, keyed by `(primary < secondary)`
    /// pair and resolved mix style. Unmixed chunks leave this empty.
    pub mixed_rock: Vec<(MixKey, Mesh)>,
    pub crystals: [Option<Mesh>; 2],
    /// Light sources at crystal clusters.
    pub lights: Vec<(Vec3, Glow)>,
}

pub fn chunk_of(cell: IVec3) -> IVec3 {
    cell.div_euclid(IVec3::splat(CHUNK))
}

/// Architectural or natural rock form derived from `AtmosphereView::form`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum CaveForm {
    #[default]
    Sculpted,
    Coursed,
    Planked,
    Cut,
    Packed,
}

impl CaveForm {
    fn displacement(self) -> f32 {
        match self {
            Self::Sculpted => 1.0,
            Self::Packed => 0.58,
            Self::Cut => 0.50,
            Self::Coursed | Self::Planked => 0.0,
        }
    }
}

/// Visual rock/material palette derived from `AtmosphereView`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum CaveSurface {
    #[default]
    Sculpted,
    Stone,
    Wood,
    Limestone,
    Basalt,
    GreyMist,
    Ancient,
    Threshold,
    Ice,
    Sandstone,
    Granite,
    Metal,
    MineRock,
    Earth,
    Catacomb,
    Sewer,
    Fungal,
    Obsidian,
    Watercourse,
    Rootwork,
    Geode,
    Talus,
    Sinter,
    Megalith,
}

/// Single data-driven visual definition for a [`CaveSurface`], shared by
/// terrain shading (`cave.wesl`), inter-biome seam feathering, architectural
/// props (`props_architecture.rs`), biome-aware fog, and the minimap.
#[derive(Clone, Copy, Debug)]
pub struct SurfaceVisualDef {
    pub wall_a: Vec4,
    pub wall_b: Vec4,
    pub floor_a: Vec4,
    pub floor_b: Vec4,
    pub moss: Vec4,
    pub accent: Vec4,
    pub roughness: f32,
    pub organic_rock: bool,
    pub shader_mode: f32,
    pub boundary_albedo: Vec3,
    pub prop_primary: Vec3,
    pub prop_secondary: Vec3,
    pub prop_highlight: Vec3,
    pub fog_tint: [f32; 3],
    pub minimap_floor: [f32; 3],
    pub minimap_wall: [f32; 3],
}

const VISUAL_DEFS: [SurfaceVisualDef; CaveSurface::COUNT] = [
    // 0: Sculpted
    SurfaceVisualDef {
        wall_a: Vec4::new(0.20, 0.19, 0.26, 0.0),
        wall_b: Vec4::new(0.34, 0.30, 0.36, 1.0),
        floor_a: Vec4::new(0.30, 0.23, 0.17, 0.0),
        floor_b: Vec4::new(0.42, 0.34, 0.25, 1.0),
        moss: Vec4::new(0.16, 0.34, 0.27, 0.22),
        accent: Vec4::new(0.45, 0.95, 0.90, 1.0),
        roughness: 0.88,
        organic_rock: true,
        shader_mode: 0.0,
        boundary_albedo: Vec3::new(0.30, 0.32, 0.38),
        prop_primary: Vec3::new(0.38, 0.39, 0.43),
        prop_secondary: Vec3::new(0.25, 0.26, 0.30),
        prop_highlight: Vec3::new(0.52, 0.53, 0.58),
        fog_tint: [0.020, 0.022, 0.035],
        minimap_floor: [0.58, 0.50, 0.40],
        minimap_wall: [0.30, 0.32, 0.40],
    },
    // 1: Stone
    SurfaceVisualDef {
        wall_a: Vec4::new(0.14, 0.15, 0.18, 0.0),
        wall_b: Vec4::new(0.32, 0.33, 0.37, 1.0),
        floor_a: Vec4::new(0.12, 0.13, 0.15, 0.0),
        floor_b: Vec4::new(0.25, 0.26, 0.29, 1.0),
        moss: Vec4::new(0.12, 0.15, 0.12, 0.0),
        accent: Vec4::new(0.44, 0.46, 0.50, 1.0),
        roughness: 0.84,
        organic_rock: false,
        shader_mode: 1.0,
        boundary_albedo: Vec3::new(0.44, 0.43, 0.45),
        prop_primary: Vec3::new(0.38, 0.39, 0.43),
        prop_secondary: Vec3::new(0.25, 0.26, 0.30),
        prop_highlight: Vec3::new(0.52, 0.53, 0.58),
        fog_tint: [0.022, 0.024, 0.032],
        minimap_floor: [0.56, 0.55, 0.54],
        minimap_wall: [0.34, 0.35, 0.39],
    },
    // 2: Wood
    SurfaceVisualDef {
        wall_a: Vec4::new(0.14, 0.07, 0.028, 0.0),
        wall_b: Vec4::new(0.34, 0.19, 0.075, 1.0),
        floor_a: Vec4::new(0.13, 0.068, 0.026, 0.0),
        floor_b: Vec4::new(0.30, 0.165, 0.062, 1.0),
        moss: Vec4::new(0.12, 0.07, 0.03, 0.0),
        accent: Vec4::new(0.45, 0.28, 0.12, 1.0),
        roughness: 0.68,
        organic_rock: false,
        shader_mode: 2.0,
        boundary_albedo: Vec3::new(0.46, 0.30, 0.17),
        prop_primary: Vec3::new(0.42, 0.27, 0.14),
        prop_secondary: Vec3::new(0.26, 0.16, 0.08),
        prop_highlight: Vec3::new(0.58, 0.40, 0.24),
        fog_tint: [0.028, 0.021, 0.016],
        minimap_floor: [0.64, 0.44, 0.25],
        minimap_wall: [0.40, 0.26, 0.15],
    },
    // 3: Limestone
    SurfaceVisualDef {
        wall_a: Vec4::new(0.26, 0.25, 0.22, 0.0),
        wall_b: Vec4::new(0.50, 0.46, 0.38, 1.0),
        floor_a: Vec4::new(0.20, 0.19, 0.16, 0.0),
        floor_b: Vec4::new(0.37, 0.34, 0.28, 1.0),
        moss: Vec4::new(0.18, 0.24, 0.20, 0.0),
        accent: Vec4::new(0.68, 0.63, 0.52, 1.0),
        roughness: 0.52,
        organic_rock: true,
        shader_mode: 3.0,
        boundary_albedo: Vec3::new(0.72, 0.68, 0.59),
        prop_primary: Vec3::new(0.75, 0.71, 0.62),
        prop_secondary: Vec3::new(0.56, 0.52, 0.45),
        prop_highlight: Vec3::new(0.88, 0.85, 0.77),
        fog_tint: [0.026, 0.026, 0.024],
        minimap_floor: [0.74, 0.69, 0.56],
        minimap_wall: [0.48, 0.45, 0.39],
    },
    // 4: Basalt
    SurfaceVisualDef {
        wall_a: Vec4::new(0.055, 0.058, 0.075, 0.0),
        wall_b: Vec4::new(0.155, 0.155, 0.182, 1.0),
        floor_a: Vec4::new(0.050, 0.052, 0.068, 0.0),
        floor_b: Vec4::new(0.135, 0.138, 0.158, 1.0),
        moss: Vec4::new(0.06, 0.06, 0.08, 0.0),
        accent: Vec4::new(0.52, 0.20, 0.075, 1.0),
        roughness: 0.94,
        organic_rock: true,
        shader_mode: 4.0,
        boundary_albedo: Vec3::new(0.22, 0.21, 0.23),
        prop_primary: Vec3::new(0.21, 0.20, 0.22),
        prop_secondary: Vec3::new(0.13, 0.12, 0.14),
        prop_highlight: Vec3::new(0.34, 0.30, 0.29),
        fog_tint: [0.028, 0.018, 0.022],
        minimap_floor: [0.40, 0.36, 0.38],
        minimap_wall: [0.24, 0.22, 0.26],
    },
    // 5: GreyMist
    SurfaceVisualDef {
        wall_a: Vec4::new(0.26, 0.28, 0.32, 0.45),
        wall_b: Vec4::new(0.40, 0.42, 0.46, 1.0),
        floor_a: Vec4::new(0.22, 0.24, 0.28, 0.0),
        floor_b: Vec4::new(0.34, 0.36, 0.40, 1.0),
        moss: Vec4::new(0.32, 0.34, 0.38, 0.0),
        accent: Vec4::new(0.56, 0.58, 0.62, 1.0),
        roughness: 0.90,
        organic_rock: false,
        shader_mode: 5.0,
        boundary_albedo: Vec3::new(0.55, 0.57, 0.62),
        prop_primary: Vec3::new(0.54, 0.56, 0.59),
        prop_secondary: Vec3::new(0.38, 0.40, 0.44),
        prop_highlight: Vec3::new(0.72, 0.74, 0.78),
        fog_tint: [0.065, 0.072, 0.088],
        minimap_floor: [0.60, 0.62, 0.68],
        minimap_wall: [0.42, 0.44, 0.50],
    },
    // 6: Ancient
    SurfaceVisualDef {
        wall_a: Vec4::new(0.16, 0.12, 0.078, 0.0),
        wall_b: Vec4::new(0.44, 0.35, 0.23, 1.0),
        floor_a: Vec4::new(0.15, 0.125, 0.095, 0.0),
        floor_b: Vec4::new(0.35, 0.29, 0.205, 1.0),
        moss: Vec4::new(0.12, 0.18, 0.13, 0.0),
        accent: Vec4::new(0.54, 0.42, 0.25, 1.0),
        roughness: 0.89,
        organic_rock: false,
        shader_mode: 6.0,
        boundary_albedo: Vec3::new(0.56, 0.52, 0.45),
        prop_primary: Vec3::new(0.54, 0.51, 0.46),
        prop_secondary: Vec3::new(0.37, 0.35, 0.32),
        prop_highlight: Vec3::new(0.68, 0.65, 0.58),
        fog_tint: [0.025, 0.022, 0.020],
        minimap_floor: [0.66, 0.57, 0.42],
        minimap_wall: [0.42, 0.37, 0.30],
    },
    // 7: Threshold
    SurfaceVisualDef {
        wall_a: Vec4::new(0.095, 0.090, 0.125, 0.0),
        wall_b: Vec4::new(0.26, 0.23, 0.25, 1.0),
        floor_a: Vec4::new(0.085, 0.080, 0.108, 0.0),
        floor_b: Vec4::new(0.23, 0.205, 0.215, 1.0),
        moss: Vec4::new(0.18, 0.14, 0.26, 0.0),
        accent: Vec4::new(0.62, 0.42, 0.92, 1.0),
        roughness: 0.86,
        organic_rock: false,
        shader_mode: 7.0,
        boundary_albedo: Vec3::new(0.39, 0.37, 0.44),
        prop_primary: Vec3::new(0.35, 0.34, 0.39),
        prop_secondary: Vec3::new(0.23, 0.22, 0.27),
        prop_highlight: Vec3::new(0.50, 0.48, 0.56),
        fog_tint: [0.026, 0.020, 0.042],
        minimap_floor: [0.48, 0.44, 0.56],
        minimap_wall: [0.30, 0.28, 0.38],
    },
    // 8: Ice
    SurfaceVisualDef {
        wall_a: Vec4::new(0.07, 0.20, 0.34, 0.0),
        wall_b: Vec4::new(0.48, 0.72, 0.86, 1.0),
        floor_a: Vec4::new(0.10, 0.22, 0.34, 0.0),
        floor_b: Vec4::new(0.52, 0.68, 0.78, 1.0),
        moss: Vec4::new(0.76, 0.86, 0.94, 0.0),
        accent: Vec4::new(0.78, 0.96, 1.0, 1.0),
        roughness: 0.24,
        organic_rock: true,
        shader_mode: 8.0,
        boundary_albedo: Vec3::new(0.56, 0.78, 0.94),
        prop_primary: Vec3::new(0.56, 0.79, 0.94),
        prop_secondary: Vec3::new(0.36, 0.58, 0.78),
        prop_highlight: Vec3::new(0.84, 0.94, 0.99),
        fog_tint: [0.022, 0.042, 0.062],
        minimap_floor: [0.58, 0.78, 0.92],
        minimap_wall: [0.34, 0.54, 0.72],
    },
    // 9: Sandstone
    SurfaceVisualDef {
        wall_a: Vec4::new(0.28, 0.11, 0.06, 0.0),
        wall_b: Vec4::new(0.58, 0.34, 0.17, 1.0),
        floor_a: Vec4::new(0.24, 0.12, 0.07, 0.0),
        floor_b: Vec4::new(0.56, 0.39, 0.22, 1.0),
        moss: Vec4::new(0.68, 0.56, 0.38, 0.0),
        accent: Vec4::new(0.42, 0.14, 0.06, 1.0),
        roughness: 0.92,
        organic_rock: true,
        shader_mode: 9.0,
        boundary_albedo: Vec3::new(0.76, 0.47, 0.30),
        prop_primary: Vec3::new(0.74, 0.46, 0.31),
        prop_secondary: Vec3::new(0.54, 0.31, 0.20),
        prop_highlight: Vec3::new(0.86, 0.67, 0.46),
        fog_tint: [0.036, 0.022, 0.016],
        minimap_floor: [0.76, 0.52, 0.34],
        minimap_wall: [0.52, 0.30, 0.18],
    },
    // 10: Granite
    SurfaceVisualDef {
        wall_a: Vec4::new(0.13, 0.15, 0.15, 0.0),
        wall_b: Vec4::new(0.32, 0.34, 0.33, 1.0),
        floor_a: Vec4::new(0.11, 0.13, 0.12, 0.0),
        floor_b: Vec4::new(0.28, 0.30, 0.28, 1.0),
        moss: Vec4::new(0.11, 0.28, 0.11, 0.0),
        accent: Vec4::new(0.66, 0.68, 0.64, 1.0),
        roughness: 0.84,
        organic_rock: false,
        shader_mode: 10.0,
        boundary_albedo: Vec3::new(0.40, 0.46, 0.38),
        prop_primary: Vec3::new(0.37, 0.39, 0.38),
        prop_secondary: Vec3::new(0.25, 0.27, 0.26),
        prop_highlight: Vec3::new(0.24, 0.46, 0.27),
        fog_tint: [0.018, 0.028, 0.024],
        minimap_floor: [0.46, 0.54, 0.45],
        minimap_wall: [0.28, 0.34, 0.30],
    },
    // 11: Metal
    SurfaceVisualDef {
        wall_a: Vec4::new(0.09, 0.10, 0.12, 0.0),
        wall_b: Vec4::new(0.25, 0.26, 0.29, 1.0),
        floor_a: Vec4::new(0.065, 0.075, 0.088, 0.0),
        floor_b: Vec4::new(0.21, 0.22, 0.24, 1.0),
        moss: Vec4::new(0.16, 0.34, 0.28, 0.0),
        accent: Vec4::new(0.44, 0.18, 0.08, 1.0),
        roughness: 0.42,
        organic_rock: false,
        shader_mode: 11.0,
        boundary_albedo: Vec3::new(0.36, 0.38, 0.42),
        prop_primary: Vec3::new(0.28, 0.30, 0.34),
        prop_secondary: Vec3::new(0.18, 0.19, 0.22),
        prop_highlight: Vec3::new(0.52, 0.36, 0.26),
        fog_tint: [0.026, 0.022, 0.024],
        minimap_floor: [0.46, 0.48, 0.52],
        minimap_wall: [0.28, 0.30, 0.36],
    },
    // 12: MineRock (dark excavated rough-hewn bedrock, metallic ore veins, compacted mine earth/gravel)
    SurfaceVisualDef {
        wall_a: Vec4::new(0.085, 0.075, 0.070, 0.0),
        wall_b: Vec4::new(0.24, 0.19, 0.145, 1.0),
        floor_a: Vec4::new(0.11, 0.088, 0.070, 0.0),
        floor_b: Vec4::new(0.26, 0.21, 0.16, 1.0),
        moss: Vec4::new(0.32, 0.20, 0.10, 0.0),
        accent: Vec4::new(0.92, 0.66, 0.24, 1.0),
        roughness: 0.90,
        organic_rock: true,
        shader_mode: 12.0,
        boundary_albedo: Vec3::new(0.28, 0.23, 0.18),
        prop_primary: Vec3::new(0.42, 0.27, 0.15),
        prop_secondary: Vec3::new(0.28, 0.17, 0.09),
        prop_highlight: Vec3::new(0.58, 0.40, 0.22),
        fog_tint: [0.024, 0.020, 0.017],
        minimap_floor: [0.46, 0.38, 0.30],
        minimap_wall: [0.26, 0.22, 0.18],
    },
    // 13: Earth (burrowed dark-loam & packed-clay warren with embedded pebbles & roots)
    SurfaceVisualDef {
        wall_a: Vec4::new(0.095, 0.062, 0.038, 0.0),
        wall_b: Vec4::new(0.25, 0.165, 0.098, 1.0),
        floor_a: Vec4::new(0.090, 0.060, 0.036, 0.0),
        floor_b: Vec4::new(0.22, 0.15, 0.092, 1.0),
        moss: Vec4::new(0.18, 0.22, 0.10, 0.0),
        accent: Vec4::new(0.30, 0.23, 0.16, 1.0),
        roughness: 0.94,
        organic_rock: true,
        shader_mode: 13.0,
        boundary_albedo: Vec3::new(0.28, 0.20, 0.13),
        prop_primary: Vec3::new(0.36, 0.24, 0.14),
        prop_secondary: Vec3::new(0.22, 0.15, 0.09),
        prop_highlight: Vec3::new(0.48, 0.34, 0.20),
        fog_tint: [0.028, 0.022, 0.016],
        minimap_floor: [0.48, 0.36, 0.24],
        minimap_wall: [0.30, 0.22, 0.15],
    },
    // 14: Catacomb (dry bone-chalk tufa walls with tiered ossuary loculi & memorial ledger flagstones)
    SurfaceVisualDef {
        wall_a: Vec4::new(0.22, 0.20, 0.175, 0.0),
        wall_b: Vec4::new(0.44, 0.41, 0.36, 1.0),
        floor_a: Vec4::new(0.18, 0.17, 0.15, 0.0),
        floor_b: Vec4::new(0.36, 0.34, 0.30, 1.0),
        moss: Vec4::new(0.62, 0.58, 0.49, 0.0),
        accent: Vec4::new(0.76, 0.72, 0.62, 1.0),
        roughness: 0.90,
        organic_rock: false,
        shader_mode: 14.0,
        boundary_albedo: Vec3::new(0.46, 0.43, 0.38),
        prop_primary: Vec3::new(0.50, 0.47, 0.41),
        prop_secondary: Vec3::new(0.32, 0.30, 0.26),
        prop_highlight: Vec3::new(0.66, 0.62, 0.54),
        fog_tint: [0.026, 0.025, 0.024],
        minimap_floor: [0.60, 0.57, 0.51],
        minimap_wall: [0.40, 0.38, 0.34],
    },
    // 15: Sewer (damp moss-stained city sewer brickwork, wet drainage channels, iron grates)
    SurfaceVisualDef {
        wall_a: Vec4::new(0.11, 0.145, 0.115, 0.0),
        wall_b: Vec4::new(0.24, 0.27, 0.22, 1.0),
        floor_a: Vec4::new(0.085, 0.115, 0.095, 0.0),
        floor_b: Vec4::new(0.20, 0.23, 0.18, 1.0),
        moss: Vec4::new(0.14, 0.30, 0.13, 0.0),
        accent: Vec4::new(0.24, 0.22, 0.19, 1.0),
        roughness: 0.56,
        organic_rock: false,
        shader_mode: 15.0,
        boundary_albedo: Vec3::new(0.20, 0.25, 0.19),
        prop_primary: Vec3::new(0.28, 0.32, 0.26),
        prop_secondary: Vec3::new(0.16, 0.20, 0.15),
        prop_highlight: Vec3::new(0.42, 0.46, 0.38),
        fog_tint: [0.018, 0.032, 0.022],
        minimap_floor: [0.34, 0.44, 0.34],
        minimap_wall: [0.20, 0.28, 0.21],
    },
    // 16: Fungal (deep damp blue-slate grotto laced with vivid bioluminescent teal & violet mycelium)
    SurfaceVisualDef {
        wall_a: Vec4::new(0.065, 0.095, 0.115, 0.0),
        wall_b: Vec4::new(0.165, 0.215, 0.235, 1.0),
        floor_a: Vec4::new(0.058, 0.082, 0.096, 0.0),
        floor_b: Vec4::new(0.145, 0.185, 0.190, 1.0),
        moss: Vec4::new(0.20, 0.94, 0.78, 0.65),
        accent: Vec4::new(0.76, 0.44, 1.0, 1.0),
        roughness: 0.78,
        organic_rock: true,
        shader_mode: 16.0,
        boundary_albedo: Vec3::new(0.20, 0.32, 0.30),
        prop_primary: Vec3::new(0.24, 0.46, 0.44),
        prop_secondary: Vec3::new(0.14, 0.26, 0.28),
        prop_highlight: Vec3::new(0.40, 0.82, 0.74),
        fog_tint: [0.016, 0.034, 0.036],
        minimap_floor: [0.34, 0.56, 0.52],
        minimap_wall: [0.20, 0.36, 0.35],
    },
    // 17: Obsidian (carved glossy volcanic glass monoliths with luminous ember-violet fractures)
    SurfaceVisualDef {
        wall_a: Vec4::new(0.040, 0.038, 0.058, 0.0),
        wall_b: Vec4::new(0.120, 0.116, 0.168, 1.0),
        floor_a: Vec4::new(0.036, 0.034, 0.052, 0.0),
        floor_b: Vec4::new(0.105, 0.102, 0.148, 1.0),
        moss: Vec4::new(0.64, 0.28, 0.96, 0.48),
        accent: Vec4::new(1.0, 0.48, 0.20, 1.0),
        roughness: 0.26,
        organic_rock: false,
        shader_mode: 17.0,
        boundary_albedo: Vec3::new(0.12, 0.12, 0.16),
        prop_primary: Vec3::new(0.18, 0.17, 0.24),
        prop_secondary: Vec3::new(0.08, 0.08, 0.12),
        prop_highlight: Vec3::new(0.36, 0.34, 0.48),
        fog_tint: [0.022, 0.016, 0.032],
        minimap_floor: [0.28, 0.26, 0.36],
        minimap_wall: [0.16, 0.15, 0.22],
    },
    // Scoured river limestone
    SurfaceVisualDef {
        wall_a: Vec4::new(0.100, 0.190, 0.220, 0.0),
        wall_b: Vec4::new(0.310, 0.480, 0.450, 1.0),
        floor_a: Vec4::new(0.080, 0.152, 0.176, 0.0),
        floor_b: Vec4::new(0.260, 0.403, 0.378, 1.0),
        moss: Vec4::new(0.310, 0.480, 0.450, 0.4),
        accent: Vec4::new(0.530, 0.770, 0.680, 1.0),
        roughness: 0.38,
        organic_rock: true,
        shader_mode: 18.0,
        boundary_albedo: Vec3::new(0.242, 0.374, 0.351),
        prop_primary: Vec3::new(0.310, 0.480, 0.450),
        prop_secondary: Vec3::new(0.100, 0.190, 0.220),
        prop_highlight: Vec3::new(0.530, 0.770, 0.680),
        fog_tint: [0.016, 0.030, 0.035],
        minimap_floor: [0.360, 0.557, 0.522],
        minimap_wall: [0.100, 0.190, 0.220],
    },
    // Root-split undercroft masonry
    SurfaceVisualDef {
        wall_a: Vec4::new(0.160, 0.120, 0.085, 0.0),
        wall_b: Vec4::new(0.400, 0.340, 0.200, 1.0),
        floor_a: Vec4::new(0.128, 0.096, 0.068, 0.0),
        floor_b: Vec4::new(0.336, 0.286, 0.168, 1.0),
        moss: Vec4::new(0.400, 0.340, 0.200, 0.4),
        accent: Vec4::new(0.490, 0.560, 0.270, 1.0),
        roughness: 0.87,
        organic_rock: false,
        shader_mode: 19.0,
        boundary_albedo: Vec3::new(0.312, 0.265, 0.156),
        prop_primary: Vec3::new(0.400, 0.340, 0.200),
        prop_secondary: Vec3::new(0.160, 0.120, 0.085),
        prop_highlight: Vec3::new(0.490, 0.560, 0.270),
        fog_tint: [0.026, 0.019, 0.014],
        minimap_floor: [0.464, 0.394, 0.232],
        minimap_wall: [0.160, 0.120, 0.085],
    },
    // Banded chalcedony and quartz
    SurfaceVisualDef {
        wall_a: Vec4::new(0.160, 0.135, 0.220, 0.0),
        wall_b: Vec4::new(0.390, 0.340, 0.520, 1.0),
        floor_a: Vec4::new(0.128, 0.108, 0.176, 0.0),
        floor_b: Vec4::new(0.328, 0.286, 0.437, 1.0),
        moss: Vec4::new(0.390, 0.340, 0.520, 0.4),
        accent: Vec4::new(0.720, 0.750, 0.890, 1.0),
        roughness: 0.33,
        organic_rock: true,
        shader_mode: 20.0,
        boundary_albedo: Vec3::new(0.304, 0.265, 0.406),
        prop_primary: Vec3::new(0.390, 0.340, 0.520),
        prop_secondary: Vec3::new(0.160, 0.135, 0.220),
        prop_highlight: Vec3::new(0.720, 0.750, 0.890),
        fog_tint: [0.026, 0.022, 0.035],
        minimap_floor: [0.452, 0.394, 0.603],
        minimap_wall: [0.160, 0.135, 0.220],
    },
    // Angular scree and fractured shale
    SurfaceVisualDef {
        wall_a: Vec4::new(0.190, 0.160, 0.140, 0.0),
        wall_b: Vec4::new(0.430, 0.360, 0.280, 1.0),
        floor_a: Vec4::new(0.152, 0.128, 0.112, 0.0),
        floor_b: Vec4::new(0.361, 0.302, 0.235, 1.0),
        moss: Vec4::new(0.430, 0.360, 0.280, 0.4),
        accent: Vec4::new(0.610, 0.510, 0.380, 1.0),
        roughness: 0.94,
        organic_rock: true,
        shader_mode: 21.0,
        boundary_albedo: Vec3::new(0.335, 0.281, 0.218),
        prop_primary: Vec3::new(0.430, 0.360, 0.280),
        prop_secondary: Vec3::new(0.190, 0.160, 0.140),
        prop_highlight: Vec3::new(0.610, 0.510, 0.380),
        fog_tint: [0.030, 0.026, 0.022],
        minimap_floor: [0.499, 0.418, 0.325],
        minimap_wall: [0.190, 0.160, 0.140],
    },
    // Sulfur-rimmed volcanic sinter
    SurfaceVisualDef {
        wall_a: Vec4::new(0.140, 0.150, 0.150, 0.0),
        wall_b: Vec4::new(0.340, 0.320, 0.220, 1.0),
        floor_a: Vec4::new(0.112, 0.120, 0.120, 0.0),
        floor_b: Vec4::new(0.286, 0.269, 0.185, 1.0),
        moss: Vec4::new(0.340, 0.320, 0.220, 0.4),
        accent: Vec4::new(0.830, 0.670, 0.260, 1.0),
        roughness: 0.62,
        organic_rock: true,
        shader_mode: 22.0,
        boundary_albedo: Vec3::new(0.265, 0.250, 0.172),
        prop_primary: Vec3::new(0.340, 0.320, 0.220),
        prop_secondary: Vec3::new(0.140, 0.150, 0.150),
        prop_highlight: Vec3::new(0.830, 0.670, 0.260),
        fog_tint: [0.022, 0.024, 0.024],
        minimap_floor: [0.394, 0.371, 0.255],
        minimap_wall: [0.140, 0.150, 0.150],
    },
    // Megalithic chamber: weathered orthostats, exposed moorland slate, lichen and pale quartz.
    SurfaceVisualDef {
        wall_a: Vec4::new(0.115, 0.148, 0.151, 0.0),
        wall_b: Vec4::new(0.344, 0.314, 0.248, 1.0),
        floor_a: Vec4::new(0.143, 0.165, 0.175, 0.0),
        floor_b: Vec4::new(0.314, 0.269, 0.196, 1.0),
        moss: Vec4::new(0.267, 0.294, 0.143, 0.42),
        accent: Vec4::new(0.657, 0.628, 0.508, 1.0),
        roughness: 0.92,
        organic_rock: false,
        shader_mode: 23.0,
        boundary_albedo: Vec3::new(0.233, 0.246, 0.215),
        prop_primary: Vec3::new(0.314, 0.324, 0.284),
        prop_secondary: Vec3::new(0.135, 0.151, 0.151),
        prop_highlight: Vec3::new(0.591, 0.558, 0.440),
        fog_tint: [0.035, 0.043, 0.040],
        minimap_floor: [0.474, 0.478, 0.397],
        minimap_wall: [0.184, 0.211, 0.194],
    },
];

impl CaveSurface {
    pub const COUNT: usize = 24;
    pub const ALL: [Self; Self::COUNT] = [
        Self::Sculpted,
        Self::Stone,
        Self::Wood,
        Self::Limestone,
        Self::Basalt,
        Self::GreyMist,
        Self::Ancient,
        Self::Threshold,
        Self::Ice,
        Self::Sandstone,
        Self::Granite,
        Self::Metal,
        Self::MineRock,
        Self::Earth,
        Self::Catacomb,
        Self::Sewer,
        Self::Fungal,
        Self::Obsidian,
        Self::Watercourse,
        Self::Rootwork,
        Self::Geode,
        Self::Talus,
        Self::Sinter,
        Self::Megalith,
    ];

    pub const fn index(self) -> usize {
        match self {
            Self::Sculpted => 0,
            Self::Stone => 1,
            Self::Wood => 2,
            Self::Limestone => 3,
            Self::Basalt => 4,
            Self::GreyMist => 5,
            Self::Ancient => 6,
            Self::Threshold => 7,
            Self::Ice => 8,
            Self::Sandstone => 9,
            Self::Granite => 10,
            Self::Metal => 11,
            Self::MineRock => 12,
            Self::Earth => 13,
            Self::Catacomb => 14,
            Self::Sewer => 15,
            Self::Fungal => 16,
            Self::Watercourse => 18,
            Self::Rootwork => 19,
            Self::Geode => 20,
            Self::Talus => 21,
            Self::Sinter => 22,
            Self::Megalith => 23,
            Self::Obsidian => 17,
        }
    }

    pub const fn visual_def(self) -> &'static SurfaceVisualDef {
        &VISUAL_DEFS[self.index()]
    }

    pub const fn roughness(self) -> f32 {
        self.visual_def().roughness
    }

    pub const fn is_organic_rock(self) -> bool {
        self.visual_def().organic_rock
    }

    /// Representative mid-tone albedo used for soft per-vertex color feathering
    /// across inter-biome floor and wall seams.
    pub const fn boundary_albedo(self) -> Vec3 {
        self.visual_def().boundary_albedo
    }

    /// Shader uniform `CaveParams` for this surface material.
    /// `light.w` encodes the procedural shader mode.
    pub fn cave_params(self) -> CaveParams {
        CaveParams::for_surface(self)
    }
}

/// Subtle color-grade modifier derived from `AtmosphereView::tone`, letting
/// scenario authors tint any biome zone without needing a separate shader mode.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum CaveTone {
    #[default]
    Neutral,
    Warm,
    Ochre,
    Frost,
    Moss,
    Rust,
    Violet,
}

impl CaveTone {
    fn from_atmosphere(tone: Option<&str>, surface: CaveSurface) -> Self {
        match tone {
            Some("warm" | "amber" | "gold") => Self::Warm,
            Some("ochre" | "sand" | "terracotta") if surface != CaveSurface::Sandstone => {
                Self::Ochre
            }
            Some("frost" | "ice" | "blue") if surface != CaveSurface::Ice => Self::Frost,
            Some("moss" | "emerald" | "jade") if surface != CaveSurface::Granite => Self::Moss,
            Some("rust" | "crimson" | "sienna") if surface != CaveSurface::Basalt => Self::Rust,
            Some("violet" | "amethyst" | "dusk") if surface != CaveSurface::Threshold => {
                Self::Violet
            }
            _ => Self::Neutral,
        }
    }

    fn tint(self) -> Vec3 {
        match self {
            Self::Neutral => Vec3::ONE,
            Self::Warm => Vec3::new(1.08, 1.01, 0.90),
            Self::Ochre => Vec3::new(1.10, 0.97, 0.84),
            Self::Frost => Vec3::new(0.88, 0.98, 1.12),
            Self::Moss => Vec3::new(0.90, 1.08, 0.92),
            Self::Rust => Vec3::new(1.12, 0.92, 0.85),
            Self::Violet => Vec3::new(0.96, 0.90, 1.12),
        }
    }
}

/// Orthogonal surface finish modifier derived from `AtmosphereView::finish`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum CaveFinish {
    #[default]
    Default,
    Matte,
    Damp,
    Worn,
    Painted,
    Frosted,
}

impl CaveFinish {
    fn from_atmosphere(finish: Option<&str>) -> Self {
        match finish {
            Some(f) if f.starts_with("finish.matte") => Self::Matte,
            Some(f) if f.starts_with("finish.damp") => Self::Damp,
            Some(f) if f.starts_with("finish.worn") => Self::Worn,
            Some(f) if f.starts_with("finish.painted") => Self::Painted,
            Some(f) if f.starts_with("finish.frosted") => Self::Frosted,
            _ => Self::Default,
        }
    }

    pub const fn roughness_delta(self) -> f32 {
        match self {
            Self::Default | Self::Worn => 0.0,
            Self::Matte => 0.08,
            Self::Damp => -0.22,
            Self::Painted => -0.10,
            Self::Frosted => -0.26,
        }
    }

    pub const fn tint(self) -> Vec3 {
        match self {
            Self::Damp => Vec3::new(0.92, 0.94, 0.97),
            Self::Frosted => Vec3::new(0.94, 1.00, 1.06),
            _ => Vec3::ONE,
        }
    }
}

/// Orthogonal environmental overlay derived from `AtmosphereView::effect`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum CaveEffect {
    #[default]
    None,
    Haze,
    Dust,
    Embers,
    Chill,
}

impl CaveEffect {
    fn from_atmosphere(effect: Option<&str>) -> Self {
        match effect {
            Some(e) if e.starts_with("effect.haze") => Self::Haze,
            Some(e) if e.starts_with("effect.dust") => Self::Dust,
            Some(e) if e.starts_with("effect.embers") => Self::Embers,
            Some(e) if e.starts_with("effect.chill") => Self::Chill,
            _ => Self::None,
        }
    }

    pub const fn haze_strength(self) -> f32 {
        match self {
            Self::Haze => 0.42,
            Self::Dust => 0.16,
            Self::Chill => 0.14,
            Self::None | Self::Embers => 0.0,
        }
    }

    pub const fn tint(self) -> Vec3 {
        match self {
            Self::Embers => Vec3::new(1.06, 0.96, 0.90),
            Self::Chill => Vec3::new(0.92, 0.98, 1.06),
            Self::Dust => Vec3::new(1.02, 1.00, 0.95),
            Self::None | Self::Haze => Vec3::ONE,
        }
    }
}

/// Orthogonal exposure/ambient fill derived from `AtmosphereView::exposure`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum CaveExposure {
    #[default]
    Enclosed,
    Sheltered,
    Open,
}

impl CaveExposure {
    fn from_atmosphere(exposure: Option<&str>) -> Self {
        match exposure {
            Some(e) if e.starts_with("exposure.open") => Self::Open,
            Some(e) if e.starts_with("exposure.sheltered") => Self::Sheltered,
            _ => Self::Enclosed,
        }
    }

    pub const fn lift(self) -> f32 {
        match self {
            Self::Enclosed => 1.0,
            Self::Sheltered => 1.05,
            Self::Open => 1.12,
        }
    }
}

/// Area-level cave rendering style derived from `AtmosphereView`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CaveStyle {
    pub form: CaveForm,
    pub surface: CaveSurface,
    pub tone: CaveTone,
    pub finish: CaveFinish,
    pub effect: CaveEffect,
    pub exposure: CaveExposure,
    /// Whether cell-seeded crystal/spire/rubble formations grow on support faces.
    pub formations: bool,
    /// Outward support face normal in Bevy coordinates (`+Y` for standard `[0,0,-1]` gravity).
    pub support_dir: IVec3,
    /// Optional pairwise biome mix composited onto this cell/face.
    pub mix: Option<BiomeMix>,
}

impl Default for CaveStyle {
    fn default() -> Self {
        Self {
            form: CaveForm::Sculpted,
            surface: CaveSurface::Sculpted,
            tone: CaveTone::Neutral,
            finish: CaveFinish::Default,
            effect: CaveEffect::None,
            exposure: CaveExposure::Enclosed,
            formations: true,
            support_dir: IVec3::Y,
            mix: None,
        }
    }
}

impl CaveStyle {
    fn edge_limit(&self) -> f32 {
        let primary = self.form.displacement();
        match self.mix {
            Some(m) => primary + (m.secondary_form.displacement() - primary) * m.weight,
            None => primary,
        }
    }

    fn share(self, surface: CaveSurface) -> f32 {
        let fraction = |s| if s == surface { 1.0 } else { 0.0 };
        let host = fraction(self.surface);
        self.mix.map_or(host, |m| {
            host + (fraction(m.secondary_surface) - host) * m.weight
        })
    }

    fn deposit_share(self, surface: CaveSurface) -> f32 {
        if surface == CaveSurface::Basalt && self.share(CaveSurface::Metal) == 0.0 {
            return 0.0;
        }
        self.share(surface)
    }

    pub fn from_atmosphere(atmosphere: Option<&tor_protocol::AtmosphereView>) -> Self {
        let Some(atmo) = atmosphere else {
            return Self::default();
        };
        let parse_form = |f: Option<&str>| match f {
            Some(f) if f.starts_with("shell.coursed") => CaveForm::Coursed,
            Some(f) if f.starts_with("shell.planked") => CaveForm::Planked,
            Some(f) if f.starts_with("shell.cut") => CaveForm::Cut,
            Some(f) if f.starts_with("shell.packed") => CaveForm::Packed,
            _ => CaveForm::Sculpted,
        };
        let parse_surface = |s: Option<&str>, f: CaveForm| match s {
            Some(s) if s == "stone.ashlar" || s.starts_with("stone.ashlar.") => {
                CaveSurface::Ancient
            }
            Some(s) if s.starts_with("stone.ruin_slate") => CaveSurface::Threshold,
            Some(s) if s.starts_with("stone.sewer_brick") => CaveSurface::Sewer,
            Some(s) if s.starts_with("stone.fungal") => CaveSurface::Fungal,
            Some("stone.waterworn") => CaveSurface::Watercourse,
            Some("earth.rootbound") => CaveSurface::Rootwork,
            Some("stone.geode") => CaveSurface::Geode,
            Some("stone.talus") => CaveSurface::Talus,
            Some("stone.sinter") => CaveSurface::Sinter,
            Some("stone.megalith") => CaveSurface::Megalith,
            Some(s) if s.starts_with("stone.obsidian") => CaveSurface::Obsidian,
            Some(s) if s.starts_with("stone.limestone") && f == CaveForm::Coursed => {
                CaveSurface::Catacomb
            }
            Some(s) if s.starts_with("stone.limestone") => CaveSurface::Limestone,
            Some(s) if s.starts_with("stone.basalt") => CaveSurface::Basalt,
            Some(s) if s.starts_with("stone.sandstone") => CaveSurface::Sandstone,
            Some(s) if s.starts_with("earth") => CaveSurface::Earth,
            Some(s) if s.starts_with("stone.granite") => CaveSurface::Granite,
            Some(s) if s.starts_with("ice") => CaveSurface::Ice,
            Some(s) if s.starts_with("metal") => CaveSurface::Metal,
            Some(s) if s.starts_with("wood") => CaveSurface::Wood,
            Some(s) if s.starts_with("stone") && f == CaveForm::Cut => CaveSurface::MineRock,
            Some(s) if s.starts_with("stone") && f != CaveForm::Sculpted => CaveSurface::Stone,
            _ => CaveSurface::Sculpted,
        };
        let form = parse_form(atmo.form.as_deref());
        let effect = CaveEffect::from_atmosphere(atmo.effect.as_deref());
        let finish = CaveFinish::from_atmosphere(atmo.finish.as_deref());
        let exposure = CaveExposure::from_atmosphere(atmo.exposure.as_deref());
        let generic_grey_mist = (effect == CaveEffect::Haze
            || atmo.tone.as_deref() == Some("grey"))
            && matches!(atmo.surface.as_deref(), None | Some("stone"));
        let surface = if generic_grey_mist {
            CaveSurface::GreyMist
        } else {
            parse_surface(atmo.surface.as_deref(), form)
        };
        let tone = CaveTone::from_atmosphere(atmo.tone.as_deref(), surface);
        let formations = atmo
            .decorations
            .iter()
            .any(|r| matches!(r.pattern.as_str(), "formation.crystal" | "formation.spire"));
        // Convert observer-frame TOR gravity `(x, south, up)` to Bevy support normal `(x, up, south)`.
        let support_dir = match atmo.gravity {
            Some([0, 0, 0]) => IVec3::ZERO,
            Some([gx, gy, gz]) => IVec3::new(-i32::from(gx), -i32::from(gz), -i32::from(gy)),
            None => IVec3::Y,
        };
        let mix = atmo.mix.as_ref().map(|m| {
            let sec_form = parse_form(m.secondary_form.as_deref());
            let sec_surface = parse_surface(Some(m.secondary_surface.as_str()), sec_form);
            let style = match m.style.as_deref() {
                Some("ruined") => MixStyle::Ruined,
                Some("encrusted") => MixStyle::Encrusted,
                Some("veined") => MixStyle::Veined,
                Some("layered") => MixStyle::Layered,
                _ => MixStyle::Auto,
            };
            BiomeMix::new(sec_surface, sec_form, f32::from(m.weight) / 100.0).with_style(style)
        });
        Self {
            form,
            surface,
            tone,
            finish,
            effect,
            exposure,
            formations,
            support_dir,
            mix,
        }
    }

    pub fn tint(self) -> Vec3 {
        self.tone.tint() * self.finish.tint() * self.effect.tint() * self.exposure.lift()
    }

    pub fn with_mix(mut self, mix: BiomeMix) -> Self {
        self.mix = Some(mix);
        self
    }

    /// Pick one physical prop material per cell. Sampling in canonical order
    /// keeps a reversed mix identical and avoids a row of props changing at 50%.
    fn landmark_style(mut self, seed: u64) -> Self {
        if let (Some(mixture), Some((key, weight))) = (self.mix, mix::resolve_style_mix(self)) {
            let surface = if rand(seed, 1171) < weight {
                key.secondary
            } else {
                key.primary
            };
            if surface == mixture.secondary_surface {
                self.surface = surface;
                self.form = mixture.secondary_form;
            }
        }
        self.mix = None;
        self
    }

    /// Dominant surface for props/icons that pick a single biome.
    pub fn dominant_surface(self) -> CaveSurface {
        match self.mix {
            Some(mix) if mix.weight > 0.5 => mix.secondary_surface,
            _ => self.surface,
        }
    }

    /// Fog tint linearly blended by mix weight when a biome mix is active.
    pub fn blended_fog_tint(self) -> [f32; 3] {
        let a = self.surface.visual_def().fog_tint;
        match self.mix {
            Some(mix) if mix.weight > 0.001 => {
                mix::lerp_rgb(a, mix.secondary_surface.visual_def().fog_tint, mix.weight)
            }
            _ => a,
        }
    }

    /// Minimap floor color linearly blended by mix weight when a biome mix is active.
    pub fn blended_minimap_floor(self) -> [f32; 3] {
        let a = self.surface.visual_def().minimap_floor;
        match self.mix {
            Some(mix) if mix.weight > 0.001 => mix::lerp_rgb(
                a,
                mix.secondary_surface.visual_def().minimap_floor,
                mix.weight,
            ),
            _ => a,
        }
    }

    /// Minimap wall color linearly blended by mix weight when a biome mix is active.
    pub fn blended_minimap_wall(self) -> [f32; 3] {
        let a = self.surface.visual_def().minimap_wall;
        match self.mix {
            Some(mix) if mix.weight > 0.001 => mix::lerp_rgb(
                a,
                mix.secondary_surface.visual_def().minimap_wall,
                mix.weight,
            ),
            _ => a,
        }
    }
}

/// Sparse per-cell face flags for procedural relief (`relief.ribs`), flat-cut
/// faces (`shell.cut`), surface marks, and server-assigned per-face biome
/// styles on shared dividing walls, indexed by TOR observer face bit (`0..6`).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct FaceStyle {
    /// Wall faces the server disclosed independently of an adjacent open cell.
    pub disclosed_faces: u8,
    pub relief_faces: u8,
    pub cut_faces: u8,
    marks: [FaceMarks; 6],
    /// Optional per-face biome style overriding the cell's owning style.
    pub face_styles: [Option<CaveStyle>; 6],
}

impl FaceStyle {
    pub(super) fn retain_faces(&mut self, mask: u8) {
        self.disclosed_faces &= mask;
        self.relief_faces &= mask;
        self.cut_faces &= mask;
        for i in 0..6 {
            if mask & (1 << i) == 0 {
                self.face_styles[i] = None;
                self.marks[i] = Default::default();
            }
        }
    }

    #[allow(dead_code)]
    pub fn set_resolved(
        &mut self,
        face: u8,
        resolved: &tor_client_common::atmosphere::ResolvedFace<'_>,
    ) {
        self.set_resolved_parts(face, resolved.form, &resolved.marks);
    }

    pub fn set_resolved_parts(&mut self, face: u8, form: Option<&str>, marks: &[&str]) {
        let bit = 1 << face;
        if form == Some("shell.cut") {
            self.cut_faces |= bit;
        }
        for &mark in marks {
            if mark == "relief.ribs" || mark.starts_with("relief.ribs.") {
                self.relief_faces |= bit;
            } else {
                self.marks[usize::from(face)].add(mark);
            }
        }
    }

    pub fn set_face_style(&mut self, face: u8, style: CaveStyle) {
        if let Some(slot) = self.face_styles.get_mut(usize::from(face)) {
            *slot = Some(style);
        }
    }
}

fn bevy_dir_to_tor_face(d: IVec3) -> Option<u8> {
    match d {
        IVec3::NEG_X => Some(0),
        IVec3::X => Some(1),
        IVec3::NEG_Z => Some(2),
        IVec3::Z => Some(3),
        IVec3::NEG_Y => Some(4),
        IVec3::Y => Some(5),
        _ => None,
    }
}

/// The cave as the window currently knows it.
#[derive(Default)]
pub struct CaveWorld {
    pub solids: HashMap<IVec3, Solid>,
    /// Known open cells: decoration only grows where one stands above rock.
    pub open: HashMap<IVec3, Appearance>,
    /// Open cells holding stairs, doors or items, kept clear of decoration.
    pub blocked: HashSet<IVec3>,
    /// Cells whose floor was levelled for an item when first seen. They stay
    /// level after the item leaves: loot comes and goes every few turns, and
    /// each change would remesh the rock around it.
    item_pins: HashSet<IVec3>,
    /// Per-cell biome style (form, surface, formations, gravity support dir).
    /// Absent cells use `CaveStyle::default()` (sculpted crystal cave).
    pub cell_styles: HashMap<IVec3, CaveStyle>,
    pub face_styles: HashMap<IVec3, FaceStyle>,
    cut_level: Option<i32>,
    pub roof_lips: HashMap<IVec3, RoofLip>,
    /// Solids grouped by chunk coordinate so `build(chunk)` is O(chunk_solids).
    chunk_solids: HashMap<IVec3, Vec<(IVec3, Solid)>>,
    displacement: HashMap<IVec3, Vec3>,
    edges: neighborhood::EdgeCache,
    floor_pins: neighborhood::FloorPins,
}

/// A chunk sees the last published cache plus its own newly sampled points.
/// Neighbouring tasks can sample a shared edge independently and agree exactly.
#[derive(Default)]
struct ChunkScratch {
    blocked: bool,
    samples: HashMap<IVec3, Vec3>,
    edges: HashMap<IVec3, (f32, Vec3)>,
}

const DIRS: [IVec3; 6] = [
    IVec3::X,
    IVec3::NEG_X,
    IVec3::Y,
    IVec3::NEG_Y,
    IVec3::Z,
    IVec3::NEG_Z,
];
const SIDES: [IVec3; 4] = [IVec3::X, IVec3::NEG_X, IVec3::Z, IVec3::NEG_Z];

impl CaveWorld {
    /// Replace the known cave, returning the chunks whose meshes changed.
    pub fn update(
        &mut self,
        solids: HashMap<IVec3, Solid>,
        open: HashMap<IVec3, Appearance>,
        blocked: HashSet<IVec3>,
    ) -> HashSet<IVec3> {
        let mut dirty = HashSet::new();
        let mut solids_changed = false;
        neighborhood::changed_cells(&self.solids, &solids, |cell, values| {
            solids_changed = true;
            match values {
                // Only this solid's own faces and lights read seen/lit.
                Some((old, new)) if old.key == new.key => {
                    dirty.insert(chunk_of(cell));
                }
                _ => neighborhood::geometry_change(&mut dirty, &mut self.edges, cell),
            }
        });
        neighborhood::changed_cells(&self.open, &open, |cell, values| {
            if values.is_some() {
                // Open coverage is sampled by adjacent supports and walls.
                dirty.insert(chunk_of(cell));
                for d in DIRS {
                    let owner = cell + d;
                    if solids.contains_key(&owner) {
                        dirty.insert(chunk_of(owner));
                    }
                }
            } else {
                neighborhood::geometry_change(&mut dirty, &mut self.edges, cell);
            }
        });
        if self.blocked != blocked || self.edges.0.len() > solids.len().saturating_mul(32).max(4096)
        {
            self.edges.0.clear();
        }
        self.floor_pins.update(&mut dirty, &self.blocked, &blocked);
        self.solids = solids;
        self.open = open;
        self.blocked = blocked;
        if solids_changed {
            self.chunk_solids.clear();
            for (&cell, &solid) in &self.solids {
                self.chunk_solids
                    .entry(chunk_of(cell))
                    .or_default()
                    .push((cell, solid));
            }
        }
        // Keep the lattice displacement cache bounded across level changes.
        let max_disp = self.solids.len().saturating_mul(32).max(4096);
        if self.displacement.len() > max_disp {
            self.displacement.clear();
        }
        dirty
    }

    /// The cells among `items` to keep level and clear of decoration. A cell
    /// disclosed together with its item is levelled in the same rebuild, and
    /// so is one where something grows. Anywhere else later loot simply lies
    /// on the floor as it is.
    pub fn pin_items(&mut self, items: impl IntoIterator<Item = IVec3>) -> &HashSet<IVec3> {
        for cell in items {
            if self.item_pins.contains(&cell) {
                continue;
            }
            let grows = || {
                let below = cell - IVec3::Y;
                self.effective_face_style(below, IVec3::Y)
                    .is_none_or(|style| style.formations)
                    || self
                        .face_styles
                        .get(&below)
                        .is_some_and(|faces| faces.marks[5].crystal_glow().is_some())
            };
            if !self.open.contains_key(&cell) || grows() {
                self.item_pins.insert(cell);
            }
        }
        &self.item_pins
    }

    /// Update per-cell biome styles and sparse per-face relief/cut masks,
    /// returning any additional chunks whose meshes need rebuilding.
    pub fn update_styles(
        &mut self,
        cell_styles: HashMap<IVec3, CaveStyle>,
        face_styles: HashMap<IVec3, FaceStyle>,
    ) -> HashSet<IVec3> {
        let mut dirty = HashSet::new();
        neighborhood::changed_styles(&mut dirty, &mut self.edges, &self.cell_styles, &cell_styles);
        neighborhood::changed_styles(&mut dirty, &mut self.edges, &self.face_styles, &face_styles);
        self.cell_styles = cell_styles;
        self.face_styles = face_styles;
        dirty
    }

    fn solid(&self, cell: IVec3) -> bool {
        self.solids.contains_key(&cell)
    }

    /// All solids meeting at this edge/corner use the least displaced form.
    /// A cave against masonry therefore meets the straight mortar line exactly.
    fn edge_displacement(&self, cell: IVec3, lattice: IVec3, style: CaveStyle) -> f32 {
        // The cut face and its exposed neighbour share geometry here, even
        // though only the exposed face has an interpolated material mask.
        let mut amount = style.edge_limit();
        if amount == 0.0 || (self.cell_styles.is_empty() && self.face_styles.is_empty()) {
            return amount;
        }
        // A component is ±1 only on a boundary plane, 0 between them.
        let edge = (lattice - cell * (2 * N)) / N;
        let lo = edge.min(IVec3::ZERO);
        let hi = edge.max(IVec3::ZERO);
        for x in lo.x..=hi.x {
            for y in lo.y..=hi.y {
                for z in lo.z..=hi.z {
                    let at = cell + IVec3::new(x, y, z);
                    if !self.solid(at) {
                        continue;
                    }
                    if let Some(style) = self.cell_styles.get(&at) {
                        amount = amount.min(style.edge_limit());
                    }
                    if let Some(fs) = self.face_styles.get(&at) {
                        // A worked floor's deposits add height separately. Keep
                        // its shared joints on the support grid even when the
                        // secondary material is sculpted. Inspect every incident
                        // cell so the adjoining wall and cutaway agree too.
                        if lattice.y == at.y * (2 * N) + N
                            && (fs.cut_faces & (1 << 5) != 0 || fs.marks[5].has_surface_marks())
                            && self.open.contains_key(&(at + IVec3::Y))
                        {
                            if let Some(floor) = fs.face_styles[5]
                                .as_ref()
                                .or_else(|| self.cell_styles.get(&at))
                                .filter(|floor| floor.support_dir == IVec3::Y)
                            {
                                amount = amount.min(floor.form.displacement());
                                if amount == 0.0 {
                                    return 0.0;
                                }
                            }
                        }
                        for face_style in fs.face_styles.iter().flatten() {
                            amount = amount.min(face_style.edge_limit());
                        }
                    }
                }
            }
        }
        amount
    }

    /// Watertight organic corner rounding and wall-floor coving computed purely
    /// from the lattice coordinate and solid occupancy so every face sharing
    /// `lattice` moves identically across cells and chunks.
    fn organic_blend(&self, lattice: IVec3) -> Vec3 {
        let s = 2 * N;
        let axis_cells = |v: i32| -> (i32, i32) {
            let shifted = v + N;
            if shifted.rem_euclid(s) == 0 {
                let hi = shifted.div_euclid(s);
                (hi - 1, hi)
            } else {
                let c = shifted.div_euclid(s);
                (c, c)
            }
        };
        let (x0, x1) = axis_cells(lattice.x);
        let (y0, y1) = axis_cells(lattice.y);
        let (z0, z1) = axis_cells(lattice.z);
        // Never deform vertices touching a door, stair, or portal cell.
        for x in x0..=x1 {
            for y in y0..=y1 {
                for z in z0..=z1 {
                    let c = IVec3::new(x, y, z);
                    if !self.solid(c) && self.blocked.contains(&c) {
                        return Vec3::ZERO;
                    }
                }
            }
        }
        let lat_pos = lattice.as_vec3() / (s as f32);
        let mut offset = Vec3::ZERO;
        // 1. Vertical edge / corner (touches 4 horizontal cells): round convex
        //    90-degree rock corners inward with natural height-varied taper and
        //    curve concave room corners outward.
        if x0 != x1 && z0 != z1 {
            // Evaluate horizontal occupancy at y0 and y1; when both layers are
            // identical (mid-wall) or one layer is the floor/wall transition,
            // use the layer that actually has a vertical wall corner so corners
            // round smoothly without creating overhanging ledges at top edges.
            let corner_at = |y_layer: i32| -> (u32, Vec3) {
                let mut n = 0u32;
                let mut open = Vec3::ZERO;
                for x in x0..=x1 {
                    for z in z0..=z1 {
                        let c = IVec3::new(x, y_layer, z);
                        if self.solid(c) {
                            n += 1;
                        } else {
                            open += Vec3::new(x as f32 - lat_pos.x, 0.0, z as f32 - lat_pos.z);
                        }
                    }
                }
                (n, open.normalize_or_zero())
            };
            let (solid_n, dir, multi_story) = {
                let (n1, d1) = corner_at(y1);
                let (n0, d0) = if y0 != y1 { corner_at(y0) } else { (n1, d1) };
                if y0 != y1 && (n1 == 0 || n1 == 4) {
                    (n0, d0, false)
                } else {
                    (n1, d1, n0 == n1)
                }
            };
            let h_wave = if multi_story {
                (lat_pos.y * 2.4 + (x0 as f32 * 1.7 + z0 as f32 * 2.3)).sin()
            } else {
                0.0
            };
            if solid_n == 1 {
                // Strong convex bevel + gentle vertical undulation on full walls
                // so pillars and wall spurs read as sculpted rock rather than cubes.
                offset -= dir * (0.165 + 0.025 * h_wave);
            } else if solid_n == 3 {
                offset += dir * (0.145 + 0.020 * h_wave);
            }
        }
        // 2. Concave wall-floor and wall-ceiling junctions: cove the base edge
        //    outward so cavern walls flow out of the floor, and arch overhead
        //    wall-ceiling junctions gently inward.
        if y0 != y1 && ((x0 != x1) ^ (z0 != z1)) {
            let mut lower_solid = 0u32;
            let mut upper_solid = 0u32;
            let mut open_horiz = Vec3::ZERO;
            let mut upper_open_horiz = Vec3::ZERO;
            for x in x0..=x1 {
                for z in z0..=z1 {
                    if self.solid(IVec3::new(x, y0, z)) {
                        lower_solid += 1;
                    } else {
                        upper_open_horiz +=
                            Vec3::new(x as f32 - lat_pos.x, 0.0, z as f32 - lat_pos.z);
                    }
                    if self.solid(IVec3::new(x, y1, z)) {
                        upper_solid += 1;
                    } else {
                        open_horiz += Vec3::new(x as f32 - lat_pos.x, 0.0, z as f32 - lat_pos.z);
                    }
                }
            }
            if lower_solid == 2 && upper_solid == 1 {
                offset += open_horiz.normalize_or_zero() * 0.115 + Vec3::Y * 0.048;
            } else if lower_solid == 1 && upper_solid == 2 {
                offset += upper_open_horiz.normalize_or_zero() * 0.095 - Vec3::Y * 0.040;
            }
        }
        offset
    }

    /// Watertight architectural corner chamfer and subtle wall-base plinth flare
    /// for worked masonry/planked forms (`displacement == 0.0`), breaking up
    /// razor-sharp 90-degree cube silhouettes without disturbing doors, stairs,
    /// or mixed-form boundaries.
    fn architectural_bevel(&self, lattice: IVec3) -> Vec3 {
        let s = 2 * N;
        let axis_cells = |v: i32| -> (i32, i32) {
            let shifted = v + N;
            if shifted.rem_euclid(s) == 0 {
                let hi = shifted.div_euclid(s);
                (hi - 1, hi)
            } else {
                let c = shifted.div_euclid(s);
                (c, c)
            }
        };
        let (x0, x1) = axis_cells(lattice.x);
        let (y0, y1) = axis_cells(lattice.y);
        let (z0, z1) = axis_cells(lattice.z);
        // Keep doors/stairs/portals and mixed-form boundaries exact.
        let mut borders_open = false;
        for x in x0..=x1 {
            for y in y0..=y1 {
                for z in z0..=z1 {
                    let c = IVec3::new(x, y, z);
                    if !self.solid(c) {
                        borders_open |= self.open.contains_key(&c);
                        if self.blocked.contains(&c) {
                            return Vec3::ZERO;
                        }
                    } else {
                        if let Some(st) = self.cell_styles.get(&c) {
                            if st.form.displacement() > 0.0 {
                                return Vec3::ZERO;
                            }
                        }
                        if let Some(fs) = self.face_styles.get(&c) {
                            if fs
                                .face_styles
                                .iter()
                                .flatten()
                                .any(|st| st.form.displacement() > 0.0)
                            {
                                return Vec3::ZERO;
                            }
                        }
                    }
                }
            }
        }
        // Only chamfer a corner where open space actually exposes the stone.
        if !borders_open {
            return Vec3::ZERO;
        }
        let lat_pos = lattice.as_vec3() / (s as f32);
        let mut offset = Vec3::ZERO;
        // 1. Chamfer exposed convex vertical corners of pillars, spurs, and walls.
        if x0 != x1 && z0 != z1 {
            let corner_at = |y_layer: i32| -> (u32, Vec3) {
                let mut n = 0u32;
                let mut open = Vec3::ZERO;
                for x in x0..=x1 {
                    for z in z0..=z1 {
                        let c = IVec3::new(x, y_layer, z);
                        if self.solid(c) {
                            n += 1;
                        } else {
                            open += Vec3::new(x as f32 - lat_pos.x, 0.0, z as f32 - lat_pos.z);
                        }
                    }
                }
                (n, open.normalize_or_zero())
            };
            let (solid_n, dir) = {
                let (n1, d1) = corner_at(y1);
                if y0 != y1 && (n1 == 0 || n1 == 4) {
                    corner_at(y0)
                } else {
                    (n1, d1)
                }
            };
            if solid_n == 1 {
                offset -= dir * 0.068;
            }
        }
        // 2. Subtle outward plinth flare at wall-floor junctions (purely horizontal
        //    so floor elevation stays exact).
        if y0 != y1 && ((x0 != x1) ^ (z0 != z1)) {
            let mut lower_solid = 0u32;
            let mut upper_solid = 0u32;
            let mut open_horiz = Vec3::ZERO;
            for x in x0..=x1 {
                for z in z0..=z1 {
                    if self.solid(IVec3::new(x, y0, z)) {
                        lower_solid += 1;
                    }
                    if self.solid(IVec3::new(x, y1, z)) {
                        upper_solid += 1;
                    } else {
                        open_horiz += Vec3::new(x as f32 - lat_pos.x, 0.0, z as f32 - lat_pos.z);
                    }
                }
            }
            if lower_solid == 2 && upper_solid == 1 {
                offset += open_horiz.normalize_or_zero() * 0.036;
            }
        }
        offset
    }

    /// Lattice-only lateral wobble applied to open floor vertices sitting on a
    /// seam between two different floor biomes (away from walls, doors, and
    /// stairs). Depending solely on `lattice` guarantees both adjoining biomes
    /// share the exact displaced vertex with zero cracks, breaking up straight
    /// grid-aligned floor transitions.
    fn floor_biome_wobble(&self, lattice: IVec3, pin: f32) -> Vec3 {
        let s = 2 * N;
        if (lattice.y + N).rem_euclid(s) != 0 {
            return Vec3::ZERO;
        }
        // Only apply on cell-edge vertices (where x or z sits on a half-cell seam).
        let on_x = (lattice.x + N).rem_euclid(s) == 0;
        let on_z = (lattice.z + N).rem_euclid(s) == 0;
        if !on_x && !on_z {
            return Vec3::ZERO;
        }
        if pin < 0.99 {
            return Vec3::ZERO;
        }
        let fy = (lattice.y - N).div_euclid(s);
        let xs: [i32; 2] = if on_x {
            let x = (lattice.x - N).div_euclid(s);
            [x, x + 1]
        } else {
            let x = (lattice.x as f32 / s as f32).round() as i32;
            [x, x]
        };
        let zs: [i32; 2] = if on_z {
            let z = (lattice.z - N).div_euclid(s);
            [z, z + 1]
        } else {
            let z = (lattice.z as f32 / s as f32).round() as i32;
            [z, z]
        };
        let mut first_surface: Option<CaveSurface> = None;
        let mut mixed = false;
        for &x in &xs {
            for &z in &zs {
                let floor_cell = IVec3::new(x, fy, z);
                let above = IVec3::new(x, fy + 1, z);
                // Keep floor edges pinned wherever a wall or blocked cell sits above.
                if self.solids.contains_key(&above) || self.blocked.contains(&above) {
                    return Vec3::ZERO;
                }
                if let Some(st) = self.effective_face_style(floor_cell, IVec3::Y) {
                    // Keep worked masonry/planked edges crisp; wobble natural-to-natural rock seams.
                    if st.form.displacement() <= 0.0 {
                        return Vec3::ZERO;
                    }
                    let surf = st.surface;
                    if let Some(prev) = first_surface {
                        if prev != surf {
                            mixed = true;
                        }
                    } else {
                        first_surface = Some(surf);
                    }
                }
            }
        }
        if !mixed {
            return Vec3::ZERO;
        }
        let hx = (hash3(lattice.x, lattice.y, lattice.z, 701) & 0xffff) as f32 / 65535.0;
        let hz = (hash3(lattice.x, lattice.y, lattice.z, 919) & 0xffff) as f32 / 65535.0;
        Vec3::new(
            if on_x { (hx - 0.5) * 0.24 } else { 0.0 },
            0.0,
            if on_z { (hz - 0.5) * 0.24 } else { 0.0 },
        )
    }

    /// Resolve the effective `CaveStyle` on face `d` of `cell`, honoring
    /// per-face dividing-wall and sub-region floor style overrides.
    fn effective_face_style(&self, cell: IVec3, d: IVec3) -> Option<CaveStyle> {
        if !self.solids.contains_key(&cell) {
            return None;
        }
        if let Some(f) = bevy_dir_to_tor_face(d) {
            if let Some(st) = self
                .face_styles
                .get(&cell)
                .and_then(|fs| fs.face_styles[usize::from(f)])
            {
                return Some(st);
            }
        }
        Some(self.cell_styles.get(&cell).copied().unwrap_or_default())
    }

    /// Resolve the effective `CaveSurface` on face `d` of `cell`, honoring
    /// per-face dividing-wall style overrides.
    fn effective_face_surface(&self, cell: IVec3, d: IVec3) -> Option<CaveSurface> {
        self.effective_face_style(cell, d).map(|st| st.surface)
    }

    /// Cosmetic floor height offset at world `(x, z)` above solid cell `floor_cell`,
    /// shared by terrain meshing, actors, and ground items.
    pub fn floor_y_offset(&self, world_x: f32, world_z: f32, floor_cell: IVec3) -> f32 {
        let Some(style) = self.effective_face_style(floor_cell, IVec3::Y) else {
            return 0.0;
        };
        let amount = style.form.displacement();
        let s = 2 * N;
        let lattice = IVec3::new(
            (world_x * s as f32).round() as i32,
            floor_cell.y * s + N,
            (world_z * s as f32).round() as i32,
        );
        let pin = self.floor_pins.scale(lattice);
        if pin <= 0.0 {
            return 0.0;
        }
        let p = Vec3::new(world_x, floor_cell.y as f32 + 0.5, world_z);
        let terrain = if amount > 0.0 {
            displacement(p).y * amount
        } else {
            0.0
        };
        let flag = if self
            .face_styles
            .get(&floor_cell)
            .is_some_and(|fs| fs.cut_faces & (1 << 5) != 0 || fs.marks[5].has_surface_marks())
            || style.support_dir != IVec3::Y
        {
            0.0
        } else {
            ground_relief::flag_height(style, floor_cell, p)
        };
        let flag_pin = if flag > 0.0 {
            self.floor_pins.scale(floor_cell * (2 * N) + IVec3::Y * N)
        } else {
            0.0
        };
        (terrain + self.floor_relief(style, floor_cell, p)) * pin + flag * flag_pin
    }

    fn floor_relief(&self, style: CaveStyle, cell: IVec3, p: Vec3) -> f32 {
        // Authored floor relief already defines its own surface and clearance.
        if style.support_dir != IVec3::Y {
            return 0.0;
        }
        if let Some(fs) = self.face_styles.get(&cell) {
            if fs.cut_faces & (1 << 5) != 0 || fs.marks[5].has_surface_marks() {
                // Loose sediment and fractured rock can interrupt a worked floor.
                return [
                    CaveSurface::Geode,
                    CaveSurface::Talus,
                    CaveSurface::Sandstone,
                    CaveSurface::Basalt,
                    CaveSurface::Obsidian,
                ]
                .into_iter()
                .filter(|&surface| fs.marks[5].admits_deposit(surface))
                .map(|surface| {
                    let share = style.deposit_share(surface);
                    if share == 0.0 {
                        return 0.0;
                    }
                    ground_relief::interpolate(cell, p.x, p.z, |i, j| {
                        self.deposit_knot(cell, i, j, surface, share)
                    })
                })
                .sum();
            }
        }
        let lift = |surface| ground_relief::lift(surface, cell, p.x, p.z);
        let host = lift(style.surface);
        let relief = style.mix.map_or(host, |m| {
            let bed = host + (lift(m.secondary_surface) - host) * m.weight;
            use CaveSurface::{Basalt, Limestone};
            if matches!(
                (style.surface, m.secondary_surface),
                (Basalt, Limestone) | (Limestone, Basalt)
            ) {
                let strength = (4.0 * m.weight * (1.0 - m.weight)).sqrt();
                bed + strength * ground_relief::basalt_dike(cell, p.x, p.z)
            } else {
                bed
            }
        });
        let mut relief = relief;
        for surface in [
            CaveSurface::Sinter,
            CaveSurface::Earth,
            CaveSurface::Geode,
            CaveSurface::Talus,
            CaveSurface::Sandstone,
            CaveSurface::Basalt,
            CaveSurface::Obsidian,
        ] {
            let share = style.deposit_share(surface);
            if share > 0.0 {
                relief += ground_relief::interpolate(cell, p.x, p.z, |i, j| {
                    self.deposit_knot(cell, i, j, surface, share)
                });
            }
        }
        // The wet stripe in the sewer material follows world Z = 4k.
        if cell.z.rem_euclid(4) != 0 {
            return relief;
        }
        let share = |s: CaveStyle| s.share(CaveSurface::Sewer);
        let here = share(style);
        if here <= 0.0 {
            return relief;
        }
        let depth = ground_relief::interpolate(cell, p.x, p.z, |i, j| {
            if j == 0 || j == N {
                return 0.0;
            }
            let mut wet = here;
            if i == 0 || i == N {
                // A shared edge sinks only as far as both exposed beds allow.
                let adj = cell + if i == 0 { IVec3::NEG_X } else { IVec3::X };
                if !self.open.contains_key(&(adj + IVec3::Y))
                    || self.face_styles.get(&adj).is_some_and(|f| {
                        f.cut_faces & (1 << 5) != 0 || f.marks[5].has_surface_marks()
                    })
                {
                    return 0.0;
                }
                let Some(other) = self.effective_face_style(adj, IVec3::Y) else {
                    return 0.0;
                };
                if other.support_dir != IVec3::Y {
                    return 0.0;
                }
                wet = wet.min(share(other));
            }
            0.24 * wet
        });
        relief - depth
    }

    fn deposit_knot(
        &self,
        cell: IVec3,
        i: i32,
        j: i32,
        surface: CaveSurface,
        mut share: f32,
    ) -> f32 {
        // All floors sharing a knot use the smallest local deposit.
        // The rim tapers away where it meets a wall or an authored floor.
        let neighbour = |k| {
            if k == 0 {
                -1
            } else if k == N {
                1
            } else {
                0
            }
        };
        let dx = neighbour(i);
        let dz = neighbour(j);
        for x in i32::min(0, dx)..=i32::max(0, dx) {
            for z in i32::min(0, dz)..=i32::max(0, dz) {
                if x == 0 && z == 0 {
                    continue;
                }
                let tile = cell + IVec3::new(x, 0, z);
                if !self.open.contains_key(&(tile + IVec3::Y))
                    || self.face_styles.get(&tile).is_some_and(|f| {
                        (f.cut_faces & (1 << 5) != 0 || f.marks[5].has_surface_marks())
                            && !f.marks[5].admits_deposit(surface)
                    })
                {
                    return 0.0;
                }
                let Some(other) = self.effective_face_style(tile, IVec3::Y) else {
                    return 0.0;
                };
                if other.support_dir != IVec3::Y {
                    return 0.0;
                }
                share = share.min(other.deposit_share(surface));
            }
        }
        let x = cell.x as f32 - 0.5 + i as f32 / N as f32;
        let z = cell.z as f32 - 0.5 + j as f32 / N as f32;
        share
            * match surface {
                CaveSurface::Basalt => ground_relief::forge_fold(x, z),
                CaveSurface::Earth => ground_relief::clay_rill(x, z),
                CaveSurface::Geode => ground_relief::geode_socket(x, z),
                CaveSurface::Talus => ground_relief::scree_lobe(x, z),
                CaveSurface::Sandstone => ground_relief::sand_bank(x, z),
                CaveSurface::Obsidian => ground_relief::obsidian_flake(x, z),
                CaveSurface::Sinter => ground_relief::sinter_shelf(x, z),
                _ => 0.0,
            }
    }

    /// Displacement at a lattice point, identical for every face sharing it.
    fn displaced(&self, lattice: IVec3, scratch: &mut ChunkScratch) -> Vec3 {
        let p = lattice.as_vec3() / (2.0 * N as f32);
        let d = self.displacement.get(&lattice).copied().unwrap_or_else(|| {
            *scratch
                .samples
                .entry(lattice)
                .or_insert_with(|| displacement(p))
        });
        p + d
    }

    fn edge_position(
        &self,
        cell: IVec3,
        lattice: IVec3,
        style: CaveStyle,
        pin: f32,
        scratch: &mut ChunkScratch,
    ) -> Vec3 {
        let limit = style.edge_limit();
        if let Some(&(_, position)) = self
            .edges
            .0
            .get(&lattice)
            .or_else(|| scratch.edges.get(&lattice))
            .filter(|(cached, _)| *cached == limit)
        {
            return position;
        }
        let flat = lattice.as_vec3() / (2.0 * N as f32);
        let amount = self.edge_displacement(cell, lattice, style);
        let mut pos = if amount > 0.0 {
            let mut organic = flat + displacement(flat) + self.organic_blend(lattice);
            if pin < 1.0 {
                organic.y = flat.y + (organic.y - flat.y) * pin;
            }
            flat.lerp(organic, amount)
        } else {
            flat + self.architectural_bevel(lattice)
        };
        pos += self.floor_biome_wobble(lattice, pin);
        scratch.edges.insert(lattice, (limit, pos));
        pos
    }

    fn keep_samples(&mut self, scratch: ChunkScratch) {
        self.displacement.extend(scratch.samples);
        self.edges.0.extend(scratch.edges);
    }

    pub fn build(&mut self, chunk: IVec3) -> ChunkMeshes {
        let mut scratch = ChunkScratch::default();
        let meshes = self.build_geometry(chunk, &mut scratch);
        self.keep_samples(scratch);
        meshes
    }

    /// Keep mesh generation on the shared compute pool. Publish in input order
    /// on the caller and bound temporary meshes even on a full scene change.
    pub(super) fn build_chunks(
        &mut self,
        chunks: &[IVec3],
        publish: impl FnMut(IVec3, ChunkMeshes),
    ) {
        if chunks.is_empty() {
            return;
        }
        let pool = bevy::tasks::ComputeTaskPool::get_or_init(bevy::tasks::TaskPool::default);
        self.build_on(pool, chunks, publish);
    }

    fn build_on(
        &mut self,
        pool: &bevy::tasks::TaskPool,
        chunks: &[IVec3],
        mut publish: impl FnMut(IVec3, ChunkMeshes),
    ) {
        let width = pool.thread_num().clamp(1, 8);
        for batch in chunks.chunks(width) {
            if let &[chunk] = batch {
                publish(chunk, self.build(chunk));
                continue;
            }
            let world = &*self;
            // The scene cannot advance until this batch is published. Give
            // its thread one chunk and avoid borrowing unrelated global jobs
            // that could keep it busy long after every mesh has finished.
            let results = pool.scope_with_executor(false, None, |scope| {
                let build = |chunk| async move {
                    let mut scratch = ChunkScratch::default();
                    let meshes = world.build_geometry(chunk, &mut scratch);
                    (chunk, meshes, scratch)
                };
                scope.spawn_on_scope(build(batch[0]));
                for &chunk in &batch[1..] {
                    scope.spawn(build(chunk));
                }
            });
            for (chunk, meshes, scratch) in results {
                self.keep_samples(scratch);
                publish(chunk, meshes);
            }
        }
    }

    fn build_geometry(&self, chunk: IVec3, scratch: &mut ChunkScratch) -> ChunkMeshes {
        let cells = self
            .chunk_solids
            .get(&chunk)
            .map(Vec::as_slice)
            .unwrap_or_default();
        scratch.blocked = self.floor_pins.near(chunk);
        let mut builders =
            std::array::from_fn::<Builder, { CaveSurface::COUNT }, _>(|_| Builder::default());
        let mut mixed_builders: HashMap<MixKey, Builder> = HashMap::new();
        let mut crystals = [Builder::default(), Builder::default()];
        let mut lights = Vec::new();
        let mut cap_edges = Vec::new();
        for &(cell, solid) in cells {
            let cell_style = self.cell_styles.get(&cell).copied().unwrap_or_default();
            let tint = cell_style.tint();
            let appearance = Appearance::terrain(solid.seen, solid.lit);
            cap_edges.clear();
            let mut calcite_bed = None;
            let mut dressed_bed = None;
            let level = self.cut_level;
            for d in DIRS {
                let buried = self.solid(cell + d);
                if buried && (d.y != 0 || !level.is_some_and(|y| cell.y >= y)) {
                    continue;
                }
                let face_override_style = (!buried)
                    .then(|| bevy_dir_to_tor_face(d))
                    .flatten()
                    .and_then(|f| {
                        self.face_styles
                            .get(&cell)
                            .and_then(|fs| fs.face_styles[usize::from(f)])
                    });
                let effective_style = face_override_style.unwrap_or(cell_style);
                let active_mix = (!buried)
                    .then(|| mix::resolve_style_mix(effective_style))
                    .flatten()
                    .filter(|(_, w)| *w > 0.001 && *w < 0.999);
                let face_rock = if let Some((mix_key, w)) = active_mix {
                    let b = mixed_builders.entry(mix_key).or_insert_with(Builder::mixed);
                    b.default_mix_uv = [w, 0.5];
                    b
                } else {
                    &mut builders[effective_style.dominant_surface().index()]
                };
                let observed = self.open.contains_key(&(cell + d));
                face_rock.owner = if buried {
                    cutaway::owner(cell, Some(d))
                } else if observed
                    || self.face_styles.get(&cell).is_some_and(|fs| {
                        bevy_dir_to_tor_face(d)
                            .is_some_and(|face| fs.disclosed_faces & (1 << face) != 0)
                    })
                {
                    cutaway::owner(cell, None)
                } else {
                    cutaway::inferred_owner(cell)
                };
                // A floor is seen from the open square it supports. A known
                // wall also takes that face's chart state where available.
                face_rock.coverage = self.open.get(&(cell + d)).copied().unwrap_or(appearance);
                let first = face_rock.positions.len();
                self.face_with_blocked(
                    face_rock,
                    SurfaceFace { cell, direction: d },
                    effective_style.tint(),
                    effective_style,
                    scratch,
                    if d == IVec3::Y
                        && active_mix.is_some_and(|(key, _)| {
                            landmarks::Intrusion::at(key) == Some(landmarks::Intrusion::Calcite)
                        })
                    {
                        Some(calcite_bed.insert(FaceGrid::default()))
                    } else {
                        None
                    },
                );
                if let Some((key, _)) = active_mix {
                    if d == IVec3::Y
                        && matches!(key.hero, HeroPair::MegalithEarth | HeroPair::MegalithIce)
                    {
                        dressed_bed = Some((key, first..face_rock.positions.len()));
                    }
                }
                if level == Some(cell.y) && d.y == 0 {
                    let start = cap_edges.len();
                    cutaway::slice_edges(
                        &face_rock.positions[first..],
                        cell.y as f32 - 0.15,
                        &mut cap_edges,
                    );
                    if observed
                        && !buried
                        && (effective_style.surface == CaveSurface::Megalith
                            || effective_style
                                .mix
                                .is_some_and(|m| m.secondary_surface == CaveSurface::Megalith))
                    {
                        megalith::close_cut_at_slab_ends(&mut cap_edges, start, cell, d);
                    }
                }
            }
            let rock = &mut builders[cell_style.dominant_surface().index()];
            rock.coverage = appearance;
            cutaway::cap(rock, cell, &cap_edges, tint * 0.56);
            rock.owner = cutaway::owner(cell, None);
            if cell_style.formations && cell_style.support_dir != IVec3::ZERO {
                let above = cell + cell_style.support_dir;
                if let Some(&open) = self
                    .open
                    .get(&above)
                    .filter(|_| !self.solid(above) && !self.blocked.contains(&above))
                {
                    rock.coverage = open;
                    self.decorate(rock, &mut crystals, &mut lights, cell, solid, tint);
                }
            } else if cell_style.support_dir != IVec3::ZERO {
                let above = cell + cell_style.support_dir;
                let crystal_glow = bevy_dir_to_tor_face(cell_style.support_dir)
                    .and_then(|f| {
                        self.face_styles
                            .get(&cell)
                            .map(|fs| fs.marks[usize::from(f)])
                    })
                    .and_then(FaceMarks::crystal_glow);
                if let Some(glow) = crystal_glow {
                    if let Some(&open) = self
                        .open
                        .get(&above)
                        .filter(|_| !self.solid(above) && !self.blocked.contains(&above))
                    {
                        rock.coverage = open;
                        self.decorate_face_crystals(
                            rock,
                            &mut crystals,
                            &mut lights,
                            cell,
                            solid,
                            cell_style.form.displacement(),
                            glow,
                        );
                    }
                }
            }
            // Overlapping inter-biome transition doodads (floor & wall seams)
            // and subtle wall-hugging micro-scatter for styled biomes.
            self.decorate_biome_boundaries(&mut builders, cell, solid, appearance);
            self.decorate_biome_mix_features(
                &mut builders,
                cell,
                solid,
                appearance,
                calcite_bed.as_ref(),
                dressed_bed.map_or(&[][..], |(key, range)| {
                    &mixed_builders[&key].positions[range]
                }),
            );
            if cell_style.support_dir == IVec3::Y {
                let above = cell + IVec3::Y;
                if let Some(&open) = self
                    .open
                    .get(&above)
                    .filter(|_| !self.solid(above) && !self.blocked.contains(&above))
                {
                    let floor_style = self
                        .effective_face_style(cell, IVec3::Y)
                        .unwrap_or(cell_style)
                        .landmark_style(solid.key);
                    let rock = &mut builders[floor_style.surface.index()];
                    rock.coverage = open;
                    rock.owner = cutaway::owner(cell, None);
                    self.decorate_biome_wall_features(rock, cell, solid, floor_style);
                }
            }
        }
        for (&cell, lip) in self
            .roof_lips
            .iter()
            .filter(|(at, _)| chunk_of(**at) == chunk)
        {
            lip.mesh(cell, &mut builders[lip.surface.index()]);
        }
        let mut finished: [Option<Mesh>; CaveSurface::COUNT] = std::array::from_fn(|i| {
            let surface = CaveSurface::ALL[i];
            let builder = std::mem::take(&mut builders[i]);
            if builder.positions.is_empty() {
                None
            } else if surface.is_organic_rock() {
                builder.finish_smoothed(0.62)
            } else {
                builder.finish()
            }
        });
        let rock = finished[CaveSurface::Sculpted.index()].take();
        let mut styled_rock = Vec::new();
        for surface in CaveSurface::ALL {
            if surface == CaveSurface::Sculpted {
                continue;
            }
            if let Some(mesh) = finished[surface.index()].take() {
                styled_rock.push((surface, mesh));
            }
        }
        let mut mixed_keys: Vec<MixKey> = mixed_builders.keys().copied().collect();
        mixed_keys.sort();
        let mut mixed_rock = Vec::with_capacity(mixed_keys.len());
        for key in mixed_keys {
            if let Some(builder) = mixed_builders.remove(&key) {
                if builder.positions.is_empty() {
                    continue;
                }
                let mesh = if key.is_organic_rock() {
                    builder.finish_smoothed(0.60)
                } else {
                    builder.finish()
                };
                if let Some(mesh) = mesh {
                    mixed_rock.push((key, mesh));
                }
            }
        }
        ChunkMeshes {
            rock,
            styled_rock,
            mixed_rock,
            crystals: crystals.map(Builder::finish_crystals),
            lights,
        }
    }

    /// Canonical secondary weight in `0.0..=1.0` for `cell`'s face `d` relative
    /// to `key`. Returns `Some(0.0)` for pure `key.primary`, `Some(1.0)` for
    /// pure `key.secondary`, and `Some(w)` for matching mixed cells.
    fn face_canonical_weight(&self, cell: IVec3, d: IVec3, key: MixKey) -> Option<f32> {
        let style = self.effective_face_style(cell, d)?;
        if let Some((nb_key, w)) = mix::resolve_style_mix(style) {
            if nb_key == key {
                return Some(w);
            }
            // Allow matching on the same surface pair even if hint differs.
            if nb_key.primary == key.primary && nb_key.secondary == key.secondary {
                return Some(w);
            }
            return None;
        }
        if style.surface == key.primary {
            Some(0.0)
        } else if style.surface == key.secondary {
            Some(1.0)
        } else {
            None
        }
    }

    /// Whether two adjacent faces belong to the same smooth biome-mix gradient,
    /// in which case hard-seam boundary slabs/quoins should be suppressed.
    fn shares_smooth_mix_gradient(&self, cell: IVec3, nb: IVec3, d: IVec3) -> bool {
        let (Some(a), Some(b)) = (
            self.effective_face_style(cell, d),
            self.effective_face_style(nb, d),
        ) else {
            return false;
        };
        let mix_a = mix::resolve_style_mix(a).filter(|(_, w)| *w > 0.001 && *w < 0.999);
        let mix_b = mix::resolve_style_mix(b).filter(|(_, w)| *w > 0.001 && *w < 0.999);
        match (mix_a, mix_b) {
            (Some((ka, wa)), Some((kb, wb))) => {
                ka.primary == kb.primary && ka.secondary == kb.secondary && (wa - wb).abs() <= 0.55
            }
            (Some((ka, wa)), None) => {
                (b.surface == ka.primary && wa <= 0.55)
                    || (b.surface == ka.secondary && (1.0 - wa) <= 0.55)
            }
            (None, Some((kb, wb))) => {
                (a.surface == kb.primary && wb <= 0.55)
                    || (a.surface == kb.secondary && (1.0 - wb) <= 0.55)
            }
            (None, None) => false,
        }
    }

    #[cfg(test)]
    fn face(&mut self, out: &mut Builder, cell: IVec3, d: IVec3, dim: Vec3, style: CaveStyle) {
        let has_blocked = !self.blocked.is_empty();
        self.face_with_blocked(
            out,
            SurfaceFace { cell, direction: d },
            dim,
            style,
            &mut ChunkScratch {
                blocked: has_blocked,
                ..default()
            },
            None,
        );
    }

    fn face_with_blocked(
        &self,
        out: &mut Builder,
        surface_face: SurfaceFace,
        dim: Vec3,
        style: CaveStyle,
        scratch: &mut ChunkScratch,
        save_grid: Option<&mut FaceGrid>,
    ) {
        let SurfaceFace { cell, direction: d } = surface_face;
        let u = if d.y != 0 { IVec3::X } else { IVec3::Y };
        let v = d.cross(u);
        // Lattice units are 1/(2N) of a cell, so cell edges land on integers.
        let s = 2 * N;
        let center = cell * s + d * N;
        let mut grid = [[Vec3::ZERO; (N + 1) as usize]; (N + 1) as usize];
        let mut shade = [[1.0f32; (N + 1) as usize]; (N + 1) as usize];
        let mut edge_tint = [[Vec3::ONE; (N + 1) as usize]; (N + 1) as usize];
        let mut mix_uv_grid = [[[0.0f32, 0.5f32]; (N + 1) as usize]; (N + 1) as usize];
        let front = cell + d;
        // A cut through contiguous rock exposes its common interior interface.
        // Both cells must slice the same triangles, even across material/chunk
        // boundaries. Exterior decoration belongs only on actual exposed faces.
        let buried = self.solid(front);
        let face_style = self
            .face_styles
            .get(&cell)
            .filter(|_| !buried)
            .copied()
            .unwrap_or_default();
        let face = bevy_dir_to_tor_face(d).expect("cardinal cave face");
        let face_bit = 1u8 << face;
        let has_ribs = (face_style.relief_faces & face_bit) != 0;
        let marks = face_style.marks[usize::from(face)];
        let is_cut = (face_style.cut_faces & face_bit) != 0;
        let normal = d.as_vec3();
        let nave_wall = if d.y == 0
            && !buried
            && !is_cut
            && self.open.contains_key(&front)
            && style.form == CaveForm::Coursed
        {
            style.share(CaveSurface::GreyMist)
        } else {
            0.0
        };
        let wall_quartz = if d.y == 0 && !buried && self.open.contains_key(&front) {
            style.share(CaveSurface::Geode)
        } else {
            0.0
        };
        let active_mix = (!buried)
            .then(|| mix::resolve_style_mix(style))
            .flatten()
            .filter(|(_, w)| *w > 0.001 && *w < 0.999);
        // Compute 4 corner weights averaged across neighboring faces sharing the same canonical pair.
        let corner_weights = if let Some((mix_key, cell_w)) = active_mix {
            let mut cw = [[cell_w; 2]; 2];
            for (ci, su) in [(-u), u].into_iter().enumerate() {
                for (cj, sv) in [(-v), v].into_iter().enumerate() {
                    let mut sum = cell_w;
                    let mut count = 1.0f32;
                    for offset in [su, sv, su + sv] {
                        let nb = cell + offset;
                        if self.solid(nb) && !self.solid(nb + d) {
                            if let Some(nw) = self.face_canonical_weight(nb, d, mix_key) {
                                sum += nw;
                                count += 1.0;
                            }
                        }
                    }
                    cw[ci][cj] = sum / count;
                }
            }
            Some((mix_key, cw))
        } else {
            None
        };
        let (disp_primary, disp_secondary) =
            if let (Some(bm), Some((mix_key, _))) = (style.mix, active_mix) {
                if style.surface == mix_key.primary {
                    (style.form.displacement(), bm.secondary_form.displacement())
                } else {
                    (bm.secondary_form.displacement(), style.form.displacement())
                }
            } else {
                let mut fd = style.form.displacement();
                if buried {
                    let adjacent = self.cell_styles.get(&front).copied().unwrap_or_default();
                    fd = fd.min(adjacent.form.displacement());
                }
                (fd, fd)
            };
        let lighting = neighborhood::FaceLighting::new(self, cell, d, u, v, style.surface, buried);
        for i in 0..=N {
            for j in 0..=N {
                let lattice = center + u * (2 * i - N) + v * (2 * j - N);
                let flat = lattice.as_vec3() / (2.0 * N as f32);
                let interior = i > 0 && i < N && j > 0 && j < N;
                let form_disp = if let Some((mix_key, cw)) = corner_weights {
                    let tu = i as f32 / N as f32;
                    let tv = j as f32 / N as f32;
                    let w0 = cw[0][0] + (cw[1][0] - cw[0][0]) * tu;
                    let w1 = cw[0][1] + (cw[1][1] - cw[0][1]) * tu;
                    let v_w = (w0 + (w1 - w0) * tv).clamp(0.0, 1.0);
                    let cell_h = if style.support_dir != IVec3::ZERO {
                        let rel = (flat - cell.as_vec3()).dot(style.support_dir.as_vec3());
                        (rel + 0.5).clamp(0.0, 1.0)
                    } else {
                        0.5
                    };
                    mix_uv_grid[i as usize][j as usize] = [v_w, cell_h];
                    let cov = mix::vertex_mix_coverage(mix_key, v_w, flat, style.support_dir);
                    disp_primary + (disp_secondary - disp_primary) * cov
                } else {
                    disp_primary
                };
                let on_floor_plane = (lattice.y + N).rem_euclid(2 * N) == 0;
                let pin = if on_floor_plane && scratch.blocked {
                    self.floor_pins.scale(lattice)
                } else {
                    1.0
                };
                // Face interiors touch just one boundary plane. They have
                // no corner rounding, architectural bevel or seam wobble.
                let mut pos = if !interior {
                    self.edge_position(cell, lattice, style, pin, scratch)
                } else if is_cut {
                    flat.lerp(self.displaced(lattice, scratch), 0.2)
                } else if form_disp > 0.0 {
                    let mut organic = self.displaced(lattice, scratch);
                    if pin < 1.0 {
                        organic.y = flat.y + (organic.y - flat.y) * pin;
                    }
                    flat.lerp(organic, form_disp)
                } else {
                    flat
                };
                if interior && !is_cut && has_ribs {
                    let phase = (i as f32 / N as f32) * std::f32::consts::TAU;
                    pos += normal * (0.06 * phase.sin());
                }
                if nave_wall > 0.0 {
                    let edge = |k, axis: IVec3| {
                        if k == 0 {
                            -axis
                        } else if k == N {
                            axis
                        } else {
                            IVec3::ZERO
                        }
                    };
                    let du = edge(i, u);
                    let dv = edge(j, v);
                    let mut share = nave_wall;
                    for neighbor in [du, dv, du + dv] {
                        if neighbor == IVec3::ZERO {
                            continue;
                        }
                        let adjacent = cell + neighbor;
                        if !self.open.contains_key(&(adjacent + d))
                            || self.solid(adjacent + d)
                            || self
                                .face_styles
                                .get(&adjacent)
                                .is_some_and(|fs| fs.cut_faces & face_bit != 0)
                        {
                            share = 0.0;
                            break;
                        }
                        let other = self
                            .effective_face_style(adjacent, d)
                            .filter(|s| s.form == CaveForm::Coursed)
                            .map_or(0.0, |s| s.share(CaveSurface::GreyMist));
                        share = share.min(other);
                    }
                    let along = if d.x == 0 { flat.x } else { flat.z };
                    let bedding = (flat.y * 3.8 + 0.59 * (along * 1.19).sin()).sin();
                    let fracture = perlin(flat * 1.76, 661);
                    let wear = 0.069 * bedding
                        + 0.16 * fracture
                        + 0.045 * (1.81 * along - flat.y * 1.24).cos();
                    pos += normal * (wear * share);
                }
                if interior && wall_quartz > 0.0 {
                    let u = if d.x == 0 { flat.x } else { flat.z };
                    pos -= normal * (wall_quartz * wall_quartz_depth(Vec2::new(u, flat.y)));
                }
                if (interior
                    || style.deposit_share(CaveSurface::Basalt) > 0.0
                    || style.share(CaveSurface::Obsidian) > 0.0
                    || style.share(CaveSurface::Sandstone) > 0.0
                    || style.share(CaveSurface::Talus) > 0.0
                    || style.share(CaveSurface::Sinter) > 0.0
                    || style.share(CaveSurface::Earth) > 0.0
                    || style.share(CaveSurface::Geode) > 0.0
                    || (cell.z.rem_euclid(4) == 0
                        && (style.surface == CaveSurface::Sewer
                            || style
                                .mix
                                .is_some_and(|m| m.secondary_surface == CaveSurface::Sewer))))
                    && !buried
                    && (!is_cut
                        || (style.deposit_share(CaveSurface::Basalt) > 0.0
                            && marks.admits_deposit(CaveSurface::Basalt))
                        || (style.share(CaveSurface::Obsidian) > 0.0
                            && marks.admits_deposit(CaveSurface::Obsidian))
                        || (style.share(CaveSurface::Sandstone) > 0.0
                            && marks.admits_deposit(CaveSurface::Sandstone))
                        || ((style.share(CaveSurface::Geode) > 0.0
                            || style.share(CaveSurface::Talus) > 0.0)
                            && marks.has_only_loose_minerals()))
                    && d == IVec3::Y
                    && style.support_dir == d
                    && self.open.contains_key(&front)
                {
                    pos.y += self.floor_relief(style, cell, flat) * pin;
                }
                grid[i as usize][j as usize] = pos;
                // Corner occlusion from the cells beside the one in front.
                let lu = (2 * i - N) as f32 / N as f32;
                let lv = (2 * j - N) as f32 / N as f32;
                (
                    shade[i as usize][j as usize],
                    edge_tint[i as usize][j as usize],
                ) = lighting.sample(lu, lv);
            }
        }
        if let Some(bed) = save_grid {
            *bed = grid;
        }
        let first_stone_vertex = out.positions.len();
        if !buried && !is_cut && d.y >= 0 && self.open.contains_key(&front) {
            let stone_share = |s: CaveStyle| {
                let base = f32::from(u8::from(s.surface == CaveSurface::Megalith));
                match s.mix {
                    Some(m) => {
                        base * (1.0 - m.weight)
                            + f32::from(u8::from(m.secondary_surface == CaveSurface::Megalith))
                                * m.weight
                    }
                    None => base,
                }
            };
            let share = stone_share(style);
            if share > 0.0 {
                // Clip a mixed stone at full depth on both sides of a cell boundary.
                // Scaling before clipping changes where a chipped shoulder meets the bed.
                let depth_scale = if corner_weights.is_some() && out.track_mix_uv {
                    1.0
                } else {
                    share
                };
                let relief = if self.blocked.contains(&front) {
                    depth_scale * 0.33
                } else {
                    depth_scale
                };
                let stones = megalith::Face::new(cell, d, dim * shade[1][1], relief, |offset| {
                    let adjacent = cell + offset;
                    !self.solid(adjacent)
                        || self.solid(adjacent + d)
                        || self
                            .effective_face_style(adjacent, d)
                            .is_none_or(|neighbor| {
                                (stone_share(neighbor) - share).abs() > 0.001
                                    && !(style.mix.is_some()
                                        && neighbor.mix.is_some()
                                        && self.shares_smooth_mix_gradient(cell, adjacent, d))
                            })
                });
                stones.build(out);
                if let Some((key, weights)) = corner_weights.filter(|_| out.track_mix_uv) {
                    // Carry the same neighboring blend weights across the raised stones as the bed.
                    for (p, uv) in out.positions[first_stone_vertex..]
                        .iter_mut()
                        .zip(&mut out.mix_uvs[first_stone_vertex..])
                    {
                        let local = Vec3::from_array(*p) - cell.as_vec3();
                        let tu = (local.dot(u.as_vec3()) + 0.5).clamp(0.0, 1.0);
                        let tv = (local.dot(v.as_vec3()) + 0.5).clamp(0.0, 1.0);
                        let w0 = weights[0][0] + (weights[1][0] - weights[0][0]) * tu;
                        let w1 = weights[0][1] + (weights[1][1] - weights[0][1]) * tu;
                        let weight = w0 + (w1 - w0) * tv;
                        *uv = [
                            weight,
                            (local.dot(style.support_dir.as_vec3()) + 0.5).clamp(0.0, 1.0),
                        ];
                        let projected = local.dot(normal) - 0.5;
                        if projected > 0.0 {
                            let at_vertex = if key.secondary == CaveSurface::Megalith {
                                weight
                            } else {
                                1.0 - weight
                            };
                            *p = (Vec3::from_array(*p) + normal * (projected * (at_vertex - 1.0)))
                                .to_array();
                        }
                    }
                    for (tri, normals) in out.positions[first_stone_vertex..]
                        .as_chunks::<3>()
                        .0
                        .iter()
                        .zip(out.normals[first_stone_vertex..].as_chunks_mut::<3>().0)
                    {
                        let a = Vec3::from_array(tri[0]);
                        let b = Vec3::from_array(tri[1]);
                        let c = Vec3::from_array(tri[2]);
                        normals.fill((b - a).cross(c - a).normalize_or_zero().to_array());
                    }
                }
                // The continuous shell behind the dressed stones is visible in deep joints.
                for row in &mut shade {
                    for value in row {
                        *value *= 1.0 - 0.62 * share;
                    }
                }
            }
        }
        if !buried
            && !is_cut
            && d.y >= 0
            && style.support_dir == IVec3::Y
            && self.open.contains_key(&front)
            && !self.blocked.contains(&front)
        {
            let host = f32::from(u8::from(style.surface == CaveSurface::Rootwork));
            let share = style.mix.map_or(host, |m| {
                host + (f32::from(u8::from(m.secondary_surface == CaveSurface::Rootwork)) - host)
                    * m.weight
            });
            if share > 0.0 {
                let bed = if style.surface == CaveSurface::Rootwork {
                    style
                        .mix
                        .filter(|m| m.weight > 0.0)
                        .map_or(style.surface, |m| m.secondary_surface)
                } else {
                    style.surface
                };
                let stones = first_stone_vertex..out.positions.len();
                ground_relief::roots(
                    out,
                    &grid,
                    stones,
                    surface_face,
                    share,
                    bed,
                    dim * shade[1][1],
                );
            }
        }
        if !buried
            && !is_cut
            && !marks.has_surface_marks()
            && style.support_dir == IVec3::Y
            && d == IVec3::Y
            && self.open.contains_key(&front)
        {
            let pin = if scratch.blocked {
                self.floor_pins.scale(center)
            } else {
                1.0
            };
            if pin > 0.5 {
                ground_relief::quartz_rim(
                    out,
                    &grid,
                    style.share(CaveSurface::Geode),
                    dim * shade[1][1],
                );
            }
            ground_relief::flag_mesh(
                out,
                &grid,
                &mix_uv_grid,
                style,
                cell,
                pin,
                dim * shade[1][1],
            );
        }
        // A disclosed face can carry an explicit mark even when its neighbouring
        // cell is outside the observation. Buried faces have no marks above.
        if marks.has_surface_marks()
            && (self.open.contains_key(&front) || face_style.disclosed_faces & face_bit != 0)
        {
            let seed = self.solids[&cell].key ^ (u64::from(face) << 56);
            // Seat larger calcite deposits against a real wall. A one-cell
            // throat bounded on both sides gets the shallow floor treatment.
            let footwall = if d == style.support_dir && marks.has_stalagmite() {
                DIRS.into_iter().find(|side| {
                    side.dot(d) == 0 && self.solid(front + *side) && !self.solid(front - *side)
                })
            } else {
                None
            };
            let clearance = if self.blocked.contains(&front) {
                0.0
            } else if footwall.is_some() {
                0.32
            } else if d == style.support_dir {
                0.020
            } else if d == -style.support_dir {
                0.29
            } else {
                0.075
            };
            let vertical = footwall.unwrap_or(style.support_dir);
            let up_uv = Vec2::new(u.dot(vertical) as f32, v.dot(vertical) as f32);
            let up_uv = if up_uv == Vec2::ZERO { Vec2::Y } else { up_uv };
            marks.mesh(
                out,
                &grid,
                &shade,
                &edge_tint,
                dim,
                normal,
                up_uv,
                style.share(CaveSurface::MineRock) > 0.0,
                seed,
                clearance,
            );
            return;
        }
        for i in 0..N as usize {
            for j in 0..N as usize {
                let (a, b, c, e) = (
                    grid[i][j],
                    grid[i + 1][j],
                    grid[i + 1][j + 1],
                    grid[i][j + 1],
                );
                let (sa, sb, sc, se) = (
                    dim * shade[i][j] * edge_tint[i][j],
                    dim * shade[i + 1][j] * edge_tint[i + 1][j],
                    dim * shade[i + 1][j + 1] * edge_tint[i + 1][j + 1],
                    dim * shade[i][j + 1] * edge_tint[i][j + 1],
                );
                let (ma, mb, mc, me) = (
                    mix_uv_grid[i][j],
                    mix_uv_grid[i + 1][j],
                    mix_uv_grid[i + 1][j + 1],
                    mix_uv_grid[i][j + 1],
                );
                // Opposite normals reverse the face's v axis. Flip the local
                // diagonal on one side to preserve its world-space diagonal.
                if buried && d.x + d.z < 0 {
                    out.tri_colored_mixed([a, b, e], [sa, sb, se], [ma, mb, me]);
                    out.tri_colored_mixed([b, c, e], [sb, sc, se], [mb, mc, me]);
                } else {
                    out.tri_colored_mixed([a, b, c], [sa, sb, sc], [ma, mb, mc]);
                    out.tri_colored_mixed([a, c, e], [sa, sc, se], [ma, mc, me]);
                }
            }
        }
    }

    /// Floor dressing: crystal clusters and stalagmites against walls,
    /// rubble anywhere. Chosen by the cell's identity, never by chance.
    fn decorate(
        &self,
        rock: &mut Builder,
        crystals: &mut [Builder; 2],
        lights: &mut Vec<(Vec3, Glow)>,
        cell: IVec3,
        solid: Solid,
        dim: Vec3,
    ) {
        let r = |i: u32| rand(solid.key, i);
        let top = cell.as_vec3() + Vec3::Y * 0.5;
        let surface = |p: Vec3| p + displacement(p);
        let walls: Vec<IVec3> = SIDES
            .into_iter()
            .filter(|s| self.solid(cell + IVec3::Y + *s))
            .collect();
        let roll = r(0);
        if let Some(&side) = walls.get((r(1) * walls.len() as f32) as usize) {
            let toward = side.as_vec3();
            let across = Vec3::new(toward.z, 0.0, -toward.x);
            if roll < 0.14 {
                let lit = solid.seen && solid.lit && rock.coverage == Appearance::Lit;
                let glow = if r(2) < 0.6 { Glow::Teal } else { Glow::Violet };
                let base = surface(top + toward * 0.33 + across * (r(3) - 0.5) * 0.5);
                let count = 3 + (r(4) * 4.0) as u32;
                let original = rock.coverage;
                if !lit && original == Appearance::Lit {
                    rock.coverage = Appearance::Unlit;
                }

                for k in 0..count {
                    let spread = across * (rand(solid.key, 10 + k) - 0.5) * 0.36
                        + toward * rand(solid.key, 20 + k) * 0.08;
                    let lean = (Vec3::Y * 1.6 - toward * (0.4 + rand(solid.key, 30 + k))
                        + across * (rand(solid.key, 40 + k) - 0.5) * 0.9)
                        .normalize();
                    let length =
                        0.3 + rand(solid.key, 50 + k) * 0.6 * if k == 0 { 1.4 } else { 1.0 };
                    let radius = 0.045 + rand(solid.key, 60 + k) * 0.05;
                    crystal(
                        if lit {
                            &mut crystals[glow as usize]
                        } else {
                            rock
                        },
                        base + spread - Vec3::Y * 0.04,
                        lean,
                        length,
                        radius,
                    );
                }
                if lit {
                    lights.push((base + Vec3::Y * 0.35 - toward * 0.15, glow));
                }
                rock.coverage = original;
            } else if roll < 0.28 {
                let height = 0.3 + r(5) * 0.6;
                let base = surface(top + toward * 0.3 + across * (r(6) - 0.5) * 0.4);
                stalagmite(
                    rock,
                    base - Vec3::Y * 0.03,
                    height,
                    0.13 + r(7) * 0.1,
                    solid.key,
                    dim,
                );
            } else if roll < 0.52 && !self.solid(cell + IVec3::Y - side) {
                let base = surface(top + toward * 0.34 + across * (r(6) - 0.5) * 0.42);
                let rx = 0.14 + r(5) * 0.10;
                let ry = 0.10 + r(7) * 0.10;
                let rz = 0.12 + r(11) * 0.08;
                angular_boulder(
                    rock,
                    base - Vec3::Y * 0.02,
                    rx,
                    ry,
                    rz,
                    solid.key.wrapping_add(19),
                    dim * 0.92,
                );
            }
        }
        if r(8) < 0.4 {
            let count = 2 + (r(9) * 4.0) as u32;
            for k in 0..count {
                let at = top
                    + Vec3::new(
                        rand(solid.key, 70 + k) - 0.5,
                        0.0,
                        rand(solid.key, 80 + k) - 0.5,
                    ) * 0.85;
                let size = 0.025 + rand(solid.key, 90 + k).powi(2) * 0.07;
                pebble(
                    rock,
                    surface(at),
                    size,
                    solid.key.wrapping_add(u64::from(k)),
                    dim,
                );
            }
        }
    }

    /// Overlapping 3D transition doodads straddling inter-biome floor and wall
    /// boundaries so adjoining biomes interlock physically rather than stopping
    /// at a hard tile seam.
    fn decorate_biome_boundaries(
        &self,
        builders: &mut [Builder; CaveSurface::COUNT],
        cell: IVec3,
        solid: Solid,
        appearance: Appearance,
    ) {
        // 1. Floor-to-floor inter-biome straddling slabs & spilled pebbles.
        let above = cell + IVec3::Y;
        if let Some(&open_cov) = self
            .open
            .get(&above)
            .filter(|_| !self.solid(above) && !self.blocked.contains(&above))
        {
            if let Some(own_floor_style) = self.effective_face_style(cell, IVec3::Y) {
                let own_floor_surf = own_floor_style.surface;
                let dim = own_floor_style.tint();
                let rock = &mut builders[own_floor_surf.index()];
                rock.coverage = open_cov;
                rock.owner = cutaway::owner(cell, None);
                for (dir_idx, dir) in SIDES.into_iter().enumerate() {
                    let nb = cell + dir;
                    let nb_above = nb + IVec3::Y;
                    if !self.solid(nb) || self.solid(nb_above) || self.blocked.contains(&nb_above) {
                        continue;
                    }
                    let Some(nb_surf) = self.effective_face_surface(nb, IVec3::Y) else {
                        continue;
                    };
                    if nb_surf == own_floor_surf
                        || self.shares_smooth_mix_gradient(cell, nb, IVec3::Y)
                    {
                        continue;
                    }
                    let fwd = dir.as_vec3();
                    let across = Vec3::new(fwd.z, 0.0, -fwd.x);
                    let seam_mid = cell.as_vec3() + Vec3::Y * 0.5 + fwd * 0.5;
                    let seed = solid.key.wrapping_add((dir_idx as u64 + 1) * 0x9e37_79b9);

                    // 1-2 low beveled straddling slabs/tongues crossing onto the neighbor side.
                    let slab_count = u32::from(rand(seed, 5) < 0.64);
                    for k in 0..slab_count {
                        let s_along = (rand(seed, 10 + k) - 0.5) * 0.60;
                        let reach = if own_floor_surf.is_organic_rock() {
                            0.04 + rand(seed, 20 + k) * 0.14
                        } else {
                            0.02 + rand(seed, 20 + k) * 0.10
                        };
                        let half_fwd = 0.10 + rand(seed, 30 + k) * 0.08;
                        let half_across = 0.12 + rand(seed, 40 + k) * 0.09;
                        let height = match own_floor_surf {
                            CaveSurface::Metal | CaveSurface::Wood => 0.016,
                            CaveSurface::Sandstone | CaveSurface::Limestone => {
                                0.016 + rand(seed, 50 + k) * 0.014
                            }
                            _ => 0.018 + rand(seed, 50 + k) * 0.016,
                        };
                        let mut center = seam_mid + across * s_along + fwd * reach;
                        center.y =
                            cell.y as f32 + 0.5 + self.floor_y_offset(center.x, center.z, cell);
                        boundary_slab(
                            rock,
                            center,
                            fwd,
                            across,
                            half_fwd,
                            half_across,
                            height,
                            seed.wrapping_add(u64::from(k) * 31),
                            dim,
                        );
                    }
                    // 1-2 small biome chips/pebbles spilled across the seam onto the neighbor floor.
                    let chip_count = u32::from(rand(seed, 55) < 0.48);
                    for k in 0..chip_count {
                        let s_along = (rand(seed, 60 + k) - 0.5) * 0.72;
                        let spill = 0.10 + rand(seed, 70 + k) * 0.24;
                        let mut at = seam_mid + across * s_along + fwd * spill;
                        at.y = cell.y as f32 + 0.5 + self.floor_y_offset(at.x, at.z, nb);
                        let size = 0.024 + rand(seed, 80 + k).powi(2) * 0.036;
                        pebble(rock, at, size, seed.wrapping_add(100 + u64::from(k)), dim);
                    }
                }
            }
        }

        // 2. Wall-to-wall vertical inter-biome interlocking rock ledges / masonry quoins.
        let cut_y = self
            .cut_level
            .filter(|&lvl| cell.y >= lvl)
            .map(|lvl| lvl as f32 - 0.15);
        for (d_idx, d) in SIDES.into_iter().enumerate() {
            let front = cell + d;
            // Suppress protruding boundary quoins in 1-cell corridors or blocked
            // doorway/stair/item cells so narrow passages stay uncluttered.
            if self.solid(front) || self.solid(front + d) || self.blocked.contains(&front) {
                continue;
            }
            let Some(&cov) = self.open.get(&front) else {
                continue;
            };
            let Some(own_wall_style) = self.effective_face_style(cell, d) else {
                continue;
            };
            let own_wall_surf = own_wall_style.surface;
            let wall_dim = own_wall_style.tint();
            let normal = d.as_vec3();
            let tangent = Vec3::Y.cross(normal);
            let tangent_i = IVec3::new(tangent.x.round() as i32, 0, tangent.z.round() as i32);
            for side_sign in [-1i32, 1i32] {
                let nb = cell + tangent_i * side_sign;
                if !self.solid(nb) || self.solid(nb + d) {
                    continue;
                }
                let Some(neighbor) = self.effective_face_style(nb, d) else {
                    continue;
                };
                let Some((key, _)) = MixKey::canonical(
                    own_wall_surf,
                    own_wall_style.form,
                    neighbor.surface,
                    neighbor.form,
                    0.5,
                    MixStyle::Auto,
                ) else {
                    continue;
                };
                if self.shares_smooth_mix_gradient(cell, nb, d) {
                    continue;
                }
                // Both cells choose the same seam and height; each owns only its
                // own material, coverage and cutaway triangles.
                let seed = solid
                    .key
                    .min(self.solids[&nb].key)
                    .wrapping_add((d_idx as u64 + 1) * 0x517c_c1b7);
                let center = cell.as_vec3()
                    + normal * 0.5
                    + tangent * (side_sign as f32 * 0.5)
                    + Vec3::Y * ((rand(seed, 17) - 0.5) * 0.40);
                if cut_y.is_some_and(|limit| center.y + 0.20 > limit - 0.04) {
                    continue;
                }
                let base = if key.overburden_is_secondary {
                    key.primary
                } else {
                    key.secondary
                };
                let rock = &mut builders[own_wall_surf.index()];
                rock.coverage = cov;
                rock.owner = cutaway::owner(cell, None);
                landmarks::contact(
                    rock,
                    key,
                    own_wall_surf == base,
                    center,
                    normal,
                    seed,
                    wall_dim,
                );
            }
        }
        let _ = appearance;
    }

    /// Weight-scaled 3D structural features for mixed-biome cells (broken
    /// protruding stone blocks, frost wedges, splintered timber beams, and
    /// fallen rubble). Peaks in the 20%–80% mix band and fades to zero at
    /// pure single-biome cells.
    fn decorate_biome_mix_features(
        &self,
        builders: &mut [Builder; CaveSurface::COUNT],
        cell: IVec3,
        solid: Solid,
        appearance: Appearance,
        calcite_bed: Option<&FaceGrid>,
        dressed_bed: &[[f32; 3]],
    ) {
        let cut_y = self
            .cut_level
            .filter(|&lvl| cell.y >= lvl)
            .map(|lvl| lvl as f32 - 0.15);

        // 1. Mixed wall faces: protruding broken blocks / ice wedges / splintered beams.
        for (d_idx, d) in SIDES.into_iter().enumerate() {
            let front = cell + d;
            if self.solid(front) || self.blocked.contains(&front) {
                continue;
            }
            let Some(&cov) = self.open.get(&front) else {
                continue;
            };
            let Some(style) = self.effective_face_style(cell, d) else {
                continue;
            };
            let Some((key, w)) = mix::resolve_style_mix(style) else {
                continue;
            };
            let strength = 4.0 * w * (1.0 - w);
            if strength < 0.20 {
                continue;
            }
            let (base_surf, over_surf) = if key.overburden_is_secondary {
                (key.primary, key.secondary)
            } else {
                (key.secondary, key.primary)
            };
            let dim = style.tint();
            let normal = d.as_vec3();
            let tangent = Vec3::Y.cross(normal);
            let face_center = cell.as_vec3() + normal * 0.5;
            let seed = solid.key.wrapping_add((d_idx as u64 + 1) * 0x6c8e_9cf5);
            // Sparse organic cell gating so features cluster naturally instead of marching 1-per-tile.
            let cell_roll = rand(seed, 3);
            if cell_roll > 0.58 * strength + 0.14 {
                continue;
            }
            if let Some(intrusion) = landmarks::Intrusion::at(key) {
                if !self.solid(front + d) && cut_y.is_none_or(|limit| face_center.y + 0.37 < limit)
                {
                    let rock = &mut builders[intrusion.material().index()];
                    rock.coverage = cov;
                    rock.owner = cutaway::owner(cell, None);
                    intrusion.wall(rock, face_center, normal, seed, dim);
                }
                continue;
            }
            let cluster_count = if cell_roll < 0.22 * strength {
                2u32
            } else {
                1u32
            };

            // A shared footprint lets both materials meet in relief. Limit its
            // projection to open spaces and suppress it above the cut plane.
            if cell_roll < 0.22 * strength
                && !self.solid(front + d)
                && cut_y.is_none_or(|limit| face_center.y + 0.18 < limit)
            {
                for (surface, substrate) in [(base_surf, true), (over_surf, false)] {
                    let rock = &mut builders[surface.index()];
                    rock.coverage = cov;
                    rock.owner = cutaway::owner(cell, None);
                    landmarks::contact(rock, key, substrate, face_center, normal, seed, dim);
                }
            }

            match key.hero {
                HeroPair::StoneEarth | HeroPair::SewerEarth | HeroPair::MineFall => {
                    // Protruding broken/chipped ashlar or sewer bricks emerging through dirt in organic clusters.
                    let rock = &mut builders[base_surf.index()];
                    rock.coverage = cov;
                    rock.owner = cutaway::owner(cell, None);
                    for k in 0..cluster_count {
                        let y_off = -0.28 + k as f32 * 0.26 + (rand(seed, 10 + k) - 0.5) * 0.24;
                        let half_y = 0.065 + rand(seed, 20 + k) * 0.055;
                        let y_world = face_center.y + y_off;
                        if cut_y.is_some_and(|cy| y_world + half_y > cy - 0.04) {
                            continue;
                        }
                        let t_off = (rand(seed, 30 + k) - 0.5) * 0.62;
                        let half_a = 0.09 + rand(seed, 40 + k) * 0.11;
                        let half_n = 0.036 + rand(seed, 50 + k) * 0.048 * strength;
                        let center = Vec3::new(face_center.x, y_world, face_center.z)
                            + tangent * t_off
                            + normal * (half_n * 0.42);
                        wall_quoin(
                            rock,
                            center,
                            normal,
                            tangent,
                            half_n,
                            half_a,
                            half_y,
                            dim * 0.96,
                        );
                    }
                }
                HeroPair::BasaltIce
                | HeroPair::MetalIce
                | HeroPair::ObsidianIce
                | HeroPair::ThawVent => {
                    // Tapered crystalline frost wedges/icicle shards clinging to walls (no boxy cubes).
                    let rock = &mut builders[over_surf.index()];
                    rock.coverage = cov;
                    rock.owner = cutaway::owner(cell, None);
                    for k in 0..cluster_count {
                        let y_off = -0.26 + k as f32 * 0.28 + (rand(seed, 60 + k) - 0.5) * 0.24;
                        let len_y = 0.16 + rand(seed, 70 + k) * 0.18;
                        let y_world = face_center.y + y_off;
                        if cut_y.is_some_and(|cy| y_world + len_y * 0.5 > cy - 0.04) {
                            continue;
                        }
                        let t_off = (rand(seed, 80 + k) - 0.5) * 0.62;
                        let width = 0.065 + rand(seed, 90 + k) * 0.065;
                        let depth = 0.045 + rand(seed, 100 + k) * 0.045 * strength;
                        let base = Vec3::new(face_center.x, y_world, face_center.z)
                            + tangent * t_off
                            + normal * 0.01;
                        frost_wedge(rock, base, normal, tangent, depth, width, len_y, dim * 1.06);
                    }
                }
                HeroPair::WoodEarth | HeroPair::RootedStone => {
                    // Broken timber beam ends & splintered slats jutting from packed dirt.
                    let rock = &mut builders[base_surf.index()];
                    rock.coverage = cov;
                    rock.owner = cutaway::owner(cell, None);
                    for k in 0..cluster_count {
                        let y_off = -0.24 + k as f32 * 0.30 + (rand(seed, 110 + k) - 0.5) * 0.22;
                        let half_y = 0.032 + rand(seed, 120 + k) * 0.024;
                        let y_world = face_center.y + y_off;
                        if cut_y.is_some_and(|cy| y_world + half_y > cy - 0.04) {
                            continue;
                        }
                        let t_off = (rand(seed, 130 + k) - 0.5) * 0.56;
                        let half_a = 0.13 + rand(seed, 140 + k) * 0.12;
                        let half_n = 0.032 + rand(seed, 150 + k) * 0.036 * strength;
                        let center = Vec3::new(face_center.x, y_world, face_center.z)
                            + tangent * t_off
                            + normal * (half_n * 0.44);
                        wall_quoin(
                            rock,
                            center,
                            normal,
                            tangent,
                            half_n,
                            half_a,
                            half_y,
                            dim * 0.90,
                        );
                    }
                }
                HeroPair::AncientSand => {
                    // Monumental weathered ashlar ledges protruding from wind-drifted sandstone.
                    let rock = &mut builders[base_surf.index()];
                    rock.coverage = cov;
                    rock.owner = cutaway::owner(cell, None);
                    for k in 0..cluster_count {
                        let y_off = -0.20 + k as f32 * 0.32 + (rand(seed, 170 + k) - 0.5) * 0.20;
                        let half_y = 0.085 + rand(seed, 180 + k) * 0.05;
                        let y_world = face_center.y + y_off;
                        if cut_y.is_some_and(|cy| y_world + half_y > cy - 0.04) {
                            continue;
                        }
                        let t_off = (rand(seed, 190 + k) - 0.5) * 0.52;
                        let half_a = 0.15 + rand(seed, 200 + k) * 0.11;
                        let half_n = 0.042 + rand(seed, 210 + k) * 0.045 * strength;
                        let center = Vec3::new(face_center.x, y_world, face_center.z)
                            + tangent * t_off
                            + normal * (half_n * 0.42);
                        wall_quoin(
                            rock,
                            center,
                            normal,
                            tangent,
                            half_n,
                            half_a,
                            half_y,
                            dim * 0.98,
                        );
                    }
                }
                HeroPair::FungalStone => {
                    if self.solid(front + d) {
                        continue;
                    }
                    let rock = &mut builders[over_surf.index()];
                    rock.coverage = cov;
                    rock.owner = cutaway::owner(cell, None);
                    let side = (rand(seed, 240) - 0.5) * 0.32;
                    for tier in 0..cluster_count {
                        let y = -0.24 + rand(seed, 220) * 0.21 + tier as f32 * 0.12;
                        let root =
                            face_center + Vec3::Y * y + tangent * (side + tier as f32 * 0.07)
                                - normal * 0.035;
                        if cut_y.is_none_or(|limit| root.y + 0.05 < limit) {
                            fungal_bracket(
                                rock,
                                root,
                                normal,
                                (0.17 + rand(seed, 250) * 0.08) / (1.0 + tier as f32 * 0.45),
                                seed.wrapping_add(u64::from(tier)),
                                dim,
                            );
                        }
                    }
                }
                HeroPair::LimestoneBasalt | HeroPair::MineGeode => {
                    // Jagged dike fins and crystalline outcrops protrude from the wall.
                    let rock = &mut builders[over_surf.index()];
                    rock.coverage = cov;
                    rock.owner = cutaway::owner(cell, None);
                    for k in 0..cluster_count {
                        let y_off = -0.22 + k as f32 * 0.28 + (rand(seed, 220 + k) - 0.5) * 0.24;
                        let len_y = 0.18 + rand(seed, 230 + k) * 0.20;
                        let y_world = face_center.y + y_off;
                        if cut_y.is_some_and(|cy| y_world + len_y * 0.5 > cy - 0.04) {
                            continue;
                        }
                        let t_off = (rand(seed, 240 + k) - 0.5) * 0.58;
                        let width = 0.07 + rand(seed, 250 + k) * 0.06;
                        let depth = 0.045 + rand(seed, 260 + k) * 0.05 * strength;
                        let base = Vec3::new(face_center.x, y_world, face_center.z)
                            + tangent * t_off
                            + normal * 0.01;
                        frost_wedge(rock, base, normal, tangent, depth, width, len_y, dim * 0.90);
                    }
                }
                HeroPair::SewerStone | HeroPair::SewerOutfall => {
                    // Weeping mossy sewer kerb & stained stone quoins.
                    let rock = &mut builders[over_surf.index()];
                    rock.coverage = cov;
                    rock.owner = cutaway::owner(cell, None);
                    for k in 0..cluster_count {
                        let y_off = -0.34 + k as f32 * 0.22 + (rand(seed, 270 + k) - 0.5) * 0.14;
                        let half_y = 0.06 + rand(seed, 280 + k) * 0.035;
                        let y_world = face_center.y + y_off;
                        if cut_y.is_some_and(|cy| y_world + half_y > cy - 0.04) {
                            continue;
                        }
                        let t_off = (rand(seed, 290 + k) - 0.5) * 0.56;
                        let half_a = 0.12 + rand(seed, 300 + k) * 0.08;
                        let half_n = 0.036 + rand(seed, 310 + k) * 0.03 * strength;
                        let center = Vec3::new(face_center.x, y_world, face_center.z)
                            + tangent * t_off
                            + normal * (half_n * 0.42);
                        wall_quoin(
                            rock,
                            center,
                            normal,
                            tangent,
                            half_n,
                            half_a,
                            half_y,
                            dim * 0.92,
                        );
                    }
                }
                // The paired wall deposit owns both sides of the broken socket.
                HeroPair::MegalithIce | HeroPair::MegalithEarth | HeroPair::MegalithRoots => {}
                HeroPair::None => {
                    // Generic pair: subtle protruding outcrop of the base material.
                    if rand(seed, 160) < 0.50 * strength {
                        let rock = &mut builders[base_surf.index()];
                        rock.coverage = cov;
                        rock.owner = cutaway::owner(cell, None);
                        let y_off = -0.22 + (rand(seed, 161) - 0.5) * 0.24;
                        let half_y = 0.07 + rand(seed, 162) * 0.03;
                        let y_world = face_center.y + y_off;
                        if !cut_y.is_some_and(|cy| y_world + half_y > cy - 0.04) {
                            let t_off = (rand(seed, 163) - 0.5) * 0.50;
                            let half_a = 0.10 + rand(seed, 164) * 0.06;
                            let half_n = 0.035 + rand(seed, 165) * 0.025 * strength;
                            let center = Vec3::new(face_center.x, y_world, face_center.z)
                                + tangent * t_off
                                + normal * (half_n * 0.40);
                            wall_quoin(
                                rock,
                                center,
                                normal,
                                tangent,
                                half_n,
                                half_a,
                                half_y,
                                dim * 0.94,
                            );
                        }
                    }
                }
            }
        }

        // 2. Mixed floor faces: sparse clustered broken flagstones, jagged basalt ridges,
        // splintered planks, frost crusts, and drifted rubble (breaking 1-per-tile regularity).
        let above = cell + IVec3::Y;
        if let Some(&open_cov) = self
            .open
            .get(&above)
            .filter(|_| !self.solid(above) && !self.blocked.contains(&above))
        {
            if let Some(style) = self.effective_face_style(cell, IVec3::Y) {
                if let Some((key, w)) = mix::resolve_style_mix(style) {
                    let strength = 4.0 * w * (1.0 - w);
                    if strength >= 0.20 {
                        let (base_surf, over_surf) = if key.overburden_is_secondary {
                            (key.primary, key.secondary)
                        } else {
                            (key.secondary, key.primary)
                        };
                        let dim = style.tint();
                        let seed = solid.key.wrapping_add(0x3a91_d4b7);
                        if key.hero == HeroPair::MineFall {
                            if let Some(side) = SIDES
                                .into_iter()
                                .find(|&side| self.solid(above + side) && !self.solid(above - side))
                            {
                                let normal = side.as_vec3();
                                let along = normal.x * cell.z as f32 + normal.z * cell.x as f32;
                                let fall = (along * 1.73 + 0.8 * (along * 0.57).sin() + 1.0).sin();
                                let abundance = style.share(CaveSurface::Talus);
                                if fall + 1.6 * abundance > 0.50 {
                                    let slate = &mut builders[CaveSurface::Talus.index()];
                                    slate.coverage = open_cov;
                                    slate.owner = cutaway::owner(cell, None);
                                    let mut foot = cell.as_vec3() + Vec3::Y * 0.5 + normal * 0.35;
                                    foot.y += self.floor_y_offset(foot.x, foot.z, cell);
                                    landmarks::scree_bank(
                                        slate, foot, -normal, abundance, seed, dim,
                                    );
                                    return;
                                }
                            }
                        }
                        let floor_roll = rand(seed, 5);
                        if floor_roll > 0.55 * strength + 0.12 {
                            return;
                        }
                        let is_cluster = floor_roll < 0.22 * strength;
                        let floor_y = cell.y as f32 + 0.5;
                        if let Some(intrusion) = landmarks::Intrusion::at(key) {
                            let rock = &mut builders[intrusion.material().index()];
                            rock.coverage = open_cov;
                            rock.owner = cutaway::owner(cell, None);
                            let mut pos = Vec3::new(
                                cell.x as f32 + (rand(seed, 10) - 0.5) * 0.34,
                                floor_y,
                                cell.z as f32 + (rand(seed, 11) - 0.5) * 0.34,
                            );
                            if intrusion == landmarks::Intrusion::Root {
                                pos.y += self.floor_y_offset(pos.x, pos.z, cell);
                            }
                            intrusion.floor(rock, pos, seed, dim, |p| {
                                if let Some(grid) = calcite_bed {
                                    // Map the whole rim through the same triangles as the rock,
                                    // including their horizontal displacement on sculpted floors.
                                    let uv = Vec2::new(p.x - cell.x as f32, cell.z as f32 - p.z)
                                        + Vec2::splat(0.5);
                                    ground_relief::grid_sample(grid, uv) + Vec3::Y * (p.y - floor_y)
                                } else {
                                    p + Vec3::Y * self.floor_y_offset(p.x, p.z, cell)
                                }
                            });
                            return;
                        }
                        match key.hero {
                            HeroPair::AncientSand => {
                                // A course of squared paving catches windblown sand on its lee side.
                                if floor_roll > 0.18 * strength + 0.025 {
                                    return;
                                }
                                let angle = 0.42 + (rand(seed, 30) - 0.5) * 0.83;
                                let wind = Vec3::new(angle.cos(), 0.0, angle.sin());
                                let lateral = Vec3::new(-wind.z, 0.0, wind.x);
                                let origin = cell.as_vec3()
                                    + Vec3::Y * 0.5
                                    + wind * ((rand(seed, 10) - 0.5) * 0.13)
                                    + lateral * ((rand(seed, 20) - 0.5) * 0.23);
                                let floor_at = |mut at: Vec3| {
                                    at.y = floor_y + self.floor_y_offset(at.x, at.z, cell);
                                    at
                                };
                                let stone = &mut builders[base_surf.index()];
                                stone.coverage = open_cov;
                                stone.owner = cutaway::owner(cell, None);
                                buried_ashlar(stone, origin, wind, lateral, seed, dim, floor_at);
                                let sand = &mut builders[over_surf.index()];
                                sand.coverage = open_cov;
                                sand.owner = cutaway::owner(cell, None);
                                sand_drift(sand, origin, wind, lateral, seed, dim, floor_at);
                            }
                            HeroPair::StoneEarth | HeroPair::SewerEarth | HeroPair::SewerStone => {
                                // Clustered half-buried broken stone/sewer flagstones + rubble chips.
                                let rock = &mut builders[base_surf.index()];
                                rock.coverage = open_cov;
                                rock.owner = cutaway::owner(cell, None);
                                let cx = (rand(seed, 10) - 0.5) * 0.64;
                                let cz = (rand(seed, 20) - 0.5) * 0.64;
                                let slabs = if is_cluster { 2u32 } else { 1u32 };
                                for k in 0..slabs {
                                    let ox = cx
                                        + if k == 0 {
                                            0.0
                                        } else {
                                            (rand(seed, 12 + k) - 0.5) * 0.34
                                        };
                                    let oz = cz
                                        + if k == 0 {
                                            0.0
                                        } else {
                                            (rand(seed, 22 + k) - 0.5) * 0.34
                                        };
                                    let mut pos =
                                        Vec3::new(cell.x as f32 + ox, floor_y, cell.z as f32 + oz);
                                    pos.y += self.floor_y_offset(pos.x, pos.z, cell);
                                    let angle = rand(seed, 30 + k) * std::f32::consts::TAU;
                                    let fwd = Vec3::new(angle.cos(), 0.0, angle.sin());
                                    let across = Vec3::new(-fwd.z, 0.0, fwd.x);
                                    let scale = if k == 0 { 1.15 } else { 0.62 };
                                    boundary_slab(
                                        rock,
                                        pos,
                                        fwd,
                                        across,
                                        (0.09 + rand(seed, 40 + k) * 0.11) * scale,
                                        (0.08 + rand(seed, 50 + k) * 0.09) * scale,
                                        0.018 + rand(seed, 60 + k) * 0.020,
                                        seed.wrapping_add(u64::from(k) + 10),
                                        dim * 0.95,
                                    );
                                }
                                let chips = if is_cluster { 3u32 } else { 1u32 };
                                for k in 0..chips {
                                    let ox = cx + (rand(seed, 70 + k) - 0.5) * 0.52;
                                    let oz = cz + (rand(seed, 80 + k) - 0.5) * 0.52;
                                    let mut pos =
                                        Vec3::new(cell.x as f32 + ox, floor_y, cell.z as f32 + oz);
                                    pos.y += self.floor_y_offset(pos.x, pos.z, cell);
                                    pebble(
                                        rock,
                                        pos,
                                        0.024 + rand(seed, 90 + k) * 0.036,
                                        seed.wrapping_add(u64::from(k) + 200),
                                        dim * 0.90,
                                    );
                                }
                            }
                            HeroPair::BasaltIce | HeroPair::ObsidianIce => {
                                // Dark jagged basalt/obsidian boulders poking through ice + occasional frost plates.
                                let over_w = if key.overburden_is_secondary {
                                    w
                                } else {
                                    1.0 - w
                                };
                                if over_w > 0.45 {
                                    let rock = &mut builders[base_surf.index()];
                                    rock.coverage = open_cov;
                                    rock.owner = cutaway::owner(cell, None);
                                    let ox = (rand(seed, 10) - 0.5) * 0.62;
                                    let oz = (rand(seed, 20) - 0.5) * 0.62;
                                    let mut pos = Vec3::new(
                                        cell.x as f32 + ox,
                                        floor_y - 0.015,
                                        cell.z as f32 + oz,
                                    );
                                    pos.y += self.floor_y_offset(pos.x, pos.z, cell);
                                    let s = 0.07 + rand(seed, 35) * 0.07;
                                    angular_boulder(
                                        rock,
                                        pos,
                                        s * 1.25,
                                        s * 0.58,
                                        s * 1.05,
                                        seed.wrapping_add(41),
                                        dim * 0.92,
                                    );
                                } else {
                                    let rock = &mut builders[over_surf.index()];
                                    rock.coverage = open_cov;
                                    rock.owner = cutaway::owner(cell, None);
                                    let ox = (rand(seed, 10) - 0.5) * 0.60;
                                    let oz = (rand(seed, 20) - 0.5) * 0.60;
                                    let mut pos =
                                        Vec3::new(cell.x as f32 + ox, floor_y, cell.z as f32 + oz);
                                    pos.y += self.floor_y_offset(pos.x, pos.z, cell);
                                    let angle = rand(seed, 30) * std::f32::consts::TAU;
                                    let fwd = Vec3::new(angle.cos(), 0.0, angle.sin());
                                    let across = Vec3::new(-fwd.z, 0.0, fwd.x);
                                    boundary_slab(
                                        rock,
                                        pos,
                                        fwd,
                                        across,
                                        0.12 + rand(seed, 40) * 0.10,
                                        0.08 + rand(seed, 50) * 0.07,
                                        0.014 + rand(seed, 60) * 0.010,
                                        seed.wrapping_add(20),
                                        dim * 1.06,
                                    );
                                }
                            }
                            HeroPair::MetalIce => {
                                // Low irregular frost crusts on riveted metal floor.
                                let rock = &mut builders[over_surf.index()];
                                rock.coverage = open_cov;
                                rock.owner = cutaway::owner(cell, None);
                                let ox = (rand(seed, 10) - 0.5) * 0.62;
                                let oz = (rand(seed, 20) - 0.5) * 0.62;
                                let mut pos =
                                    Vec3::new(cell.x as f32 + ox, floor_y, cell.z as f32 + oz);
                                pos.y += self.floor_y_offset(pos.x, pos.z, cell);
                                let angle = rand(seed, 30) * std::f32::consts::TAU;
                                let fwd = Vec3::new(angle.cos(), 0.0, angle.sin());
                                let across = Vec3::new(-fwd.z, 0.0, fwd.x);
                                boundary_slab(
                                    rock,
                                    pos,
                                    fwd,
                                    across,
                                    0.12 + rand(seed, 40) * 0.11,
                                    0.09 + rand(seed, 50) * 0.08,
                                    0.014 + rand(seed, 60) * 0.012,
                                    seed.wrapping_add(25),
                                    dim * 1.06,
                                );
                            }
                            HeroPair::FungalStone => {
                                if floor_roll > 0.21 * strength + 0.03 {
                                    return;
                                }
                                let rock = &mut builders[over_surf.index()];
                                rock.coverage = open_cov;
                                rock.owner = cutaway::owner(cell, None);
                                let mut root = Vec3::new(
                                    cell.x as f32 + (rand(seed, 10) - 0.5) * 0.38,
                                    floor_y,
                                    cell.z as f32 + (rand(seed, 20) - 0.5) * 0.38,
                                );
                                root.y += self.floor_y_offset(root.x, root.z, cell);
                                let angle = rand(seed, 30) * std::f32::consts::TAU;
                                let mature_radius = 0.14 + 0.045 * rand(seed, 35);
                                let count = if rand(seed, 36) < 0.35 { 3 } else { 2 };
                                for cap in 0..count {
                                    let turn = angle + cap as f32 * 2.3;
                                    let direction = Vec3::new(turn.cos(), 0.0, turn.sin());
                                    let size = mature_radius / (1.0 + cap as f32 * 0.52);
                                    let foot = root + direction * (0.026 * cap as f32);
                                    fungal_cup(
                                        rock,
                                        foot,
                                        direction,
                                        size,
                                        seed.wrapping_add(cap),
                                        dim,
                                    );
                                }
                            }
                            HeroPair::LimestoneBasalt => {
                                // Jagged dark volcanic basalt rock clusters.
                                let rock = &mut builders[over_surf.index()];
                                rock.coverage = open_cov;
                                rock.owner = cutaway::owner(cell, None);
                                let count = if is_cluster { 2u32 } else { 1u32 };
                                for k in 0..count {
                                    let ox = (rand(seed, 10 + k) - 0.5) * 0.64;
                                    let oz = (rand(seed, 20 + k) - 0.5) * 0.64;
                                    let mut pos = Vec3::new(
                                        cell.x as f32 + ox,
                                        floor_y - 0.015,
                                        cell.z as f32 + oz,
                                    );
                                    pos.y += self.floor_y_offset(pos.x, pos.z, cell);
                                    let s = 0.065 + rand(seed, 35 + k) * 0.065;
                                    angular_boulder(
                                        rock,
                                        pos,
                                        s * 1.2,
                                        s * 0.52,
                                        s * 0.95,
                                        seed.wrapping_add(u64::from(k) + 61),
                                        dim * 0.94,
                                    );
                                }
                            }
                            HeroPair::WoodEarth => {
                                // Clustered splintered plank stubs aligned roughly along floorboards.
                                let rock = &mut builders[base_surf.index()];
                                rock.coverage = open_cov;
                                rock.owner = cutaway::owner(cell, None);
                                let count = if is_cluster { 2u32 } else { 1u32 };
                                for k in 0..count {
                                    let ox = (rand(seed, 10 + k) - 0.5) * 0.62;
                                    let oz = (rand(seed, 20 + k) - 0.5) * 0.62;
                                    let mut pos =
                                        Vec3::new(cell.x as f32 + ox, floor_y, cell.z as f32 + oz);
                                    pos.y += self.floor_y_offset(pos.x, pos.z, cell);
                                    let angle = (rand(seed, 30 + k) - 0.5) * 0.35;
                                    let fwd = Vec3::new(angle.cos(), 0.0, angle.sin());
                                    let across = Vec3::new(-fwd.z, 0.0, fwd.x);
                                    boundary_slab(
                                        rock,
                                        pos,
                                        fwd,
                                        across,
                                        0.15 + rand(seed, 40 + k) * 0.14,
                                        0.042 + rand(seed, 50 + k) * 0.028,
                                        0.015 + rand(seed, 60 + k) * 0.008,
                                        seed.wrapping_add(u64::from(k) + 30),
                                        dim * 0.88,
                                    );
                                }
                            }
                            pair @ (HeroPair::SewerOutfall
                            | HeroPair::RootedStone
                            | HeroPair::MineGeode
                            | HeroPair::MineFall
                            | HeroPair::ThawVent
                            | HeroPair::MegalithIce
                            | HeroPair::MegalithEarth
                            | HeroPair::MegalithRoots) => {
                                // Reserve one of the two diagonals in each four-cell patch.
                                // Its orientation varies across the floor. This leaves breaks
                                // in both directions, including across patch and chunk edges.
                                let patch =
                                    hash3(cell.x.div_euclid(2), cell.y, cell.z.div_euclid(2), 47);
                                let diagonal = (cell.x ^ cell.z) & 1;
                                let eligible = diagonal == (patch & 1) as i32;
                                // Half the cells can host a site, so give those cells both
                                // shares of the original chance. The mix still sets abundance.
                                if !eligible || floor_roll > 2.0 * (0.09 + 0.23 * strength) {
                                    return;
                                }
                                let direction = |step| {
                                    let nb = cell + step;
                                    if self.open.contains_key(&(nb + IVec3::Y)) {
                                        self.face_canonical_weight(nb, IVec3::Y, key).unwrap_or(w)
                                    } else {
                                        w
                                    }
                                };
                                let gradient = Vec3::new(
                                    direction(IVec3::X) - direction(-IVec3::X),
                                    0.0,
                                    direction(IVec3::Z) - direction(-IVec3::Z),
                                );
                                let angle = rand(seed, 12) * std::f32::consts::TAU;
                                // The fine tail runs from the deposit out over the host.
                                let runout = if gradient.length_squared() > 0.0025 {
                                    gradient.normalize()
                                        * if key.overburden_is_secondary {
                                            -1.0
                                        } else {
                                            1.0
                                        }
                                } else {
                                    Vec3::new(angle.cos(), 0.0, angle.sin())
                                };
                                let mut at = cell.as_vec3()
                                    + Vec3::new(
                                        (rand(seed, 10) - 0.5) * 0.24,
                                        0.5,
                                        (rand(seed, 11) - 0.5) * 0.24,
                                    );
                                at.y = floor_y + self.floor_y_offset(at.x, at.z, cell);
                                for (surface, substrate) in [(base_surf, true), (over_surf, false)]
                                {
                                    let rock = &mut builders[surface.index()];
                                    rock.coverage = open_cov;
                                    rock.owner = cutaway::owner(cell, None);
                                    landmarks::floor_deposit(
                                        rock,
                                        pair,
                                        substrate,
                                        style.share(over_surf),
                                        dressed_bed,
                                        at,
                                        runout,
                                        seed,
                                        dim,
                                    );
                                }
                            }
                            HeroPair::None => {
                                use mix::ResolvedMixStyle::*;
                                let rock = &mut builders[over_surf.index()];
                                rock.coverage = open_cov;
                                rock.owner = cutaway::owner(cell, None);
                                let mut pos = Vec3::new(
                                    cell.x as f32 + (rand(seed, 121) - 0.5) * 0.51,
                                    floor_y,
                                    cell.z as f32 + (rand(seed, 122) - 0.5) * 0.51,
                                );
                                pos.y += self.floor_y_offset(pos.x, pos.z, cell);
                                let angle = rand(seed, 124) * std::f32::consts::TAU;
                                let along = Vec3::new(angle.cos(), 0.0, angle.sin());
                                let across = Vec3::Y.cross(along);
                                match key.resolved_style {
                                    Ruined => boundary_slab(
                                        rock, pos, along, across, 0.14, 0.082, 0.026, seed, dim,
                                    ),
                                    Encrusted => {
                                        for i in 0..3 {
                                            let t = i as f32 * 0.049;
                                            angular_boulder(
                                                rock,
                                                pos + along * t,
                                                0.062 - t * 0.21,
                                                0.040 - t * 0.15,
                                                0.049,
                                                seed.wrapping_add(i),
                                                dim * (1.0 - t),
                                            );
                                        }
                                    }
                                    Veined => {
                                        for i in 0..3 {
                                            let t = i as f32 * 0.057;
                                            boundary_slab(
                                                rock,
                                                pos + along * t + across * (t * t),
                                                along,
                                                across,
                                                0.049,
                                                0.022 - t * 0.10,
                                                0.018,
                                                seed.wrapping_add(i),
                                                dim * 1.09,
                                            );
                                        }
                                    }
                                    Layered => {
                                        boundary_slab(
                                            rock,
                                            pos,
                                            along,
                                            across,
                                            0.16,
                                            0.085,
                                            0.024,
                                            seed,
                                            dim * 0.92,
                                        );
                                        boundary_slab(
                                            rock,
                                            pos + along * 0.025 + Vec3::Y * 0.023,
                                            along,
                                            across,
                                            0.11,
                                            0.072,
                                            0.018,
                                            seed.wrapping_add(1),
                                            dim * 1.03,
                                        );
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
        let _ = appearance;
    }

    /// Biome-specific 3D wall-hugging formations, architectural trim, and
    /// tasteful micro-scatter so every styled biome has distinct physical depth
    /// while keeping walkable room centers and 1-cell corridors clear.
    fn decorate_biome_wall_features(
        &self,
        rock: &mut Builder,
        cell: IVec3,
        solid: Solid,
        style: CaveStyle,
    ) {
        let dim = style.tint();
        let walls: Vec<IVec3> = SIDES
            .into_iter()
            .filter(|s| self.solid(cell + IVec3::Y + *s))
            .collect();
        let Some(&side) = walls.get((rand(solid.key, 402) * walls.len() as f32) as usize) else {
            return;
        };
        let toward = side.as_vec3();
        let across = Vec3::new(toward.z, 0.0, -toward.x);
        let top = cell.as_vec3() + Vec3::Y * 0.5;
        let max_h = self
            .cut_level
            .map(|lvl| (lvl as f32 - 0.18 - top.y).clamp(0.14, 0.72))
            .unwrap_or(0.72);
        let open_cell = cell + IVec3::Y;
        let narrow_corridor = self.solid(open_cell - side)
            || (style.surface == CaveSurface::Megalith
                && [IVec3::X, IVec3::Z]
                    .iter()
                    .any(|&axis| self.solid(open_cell + axis) && self.solid(open_cell - axis)));
        let roll = rand(solid.key, 401);
        let floor_at = |pos: Vec3| -> Vec3 {
            Vec3::new(
                pos.x,
                cell.y as f32 + 0.5 + self.floor_y_offset(pos.x, pos.z, cell),
                pos.z,
            )
        };

        if style.surface == CaveSurface::Rootwork
            && rand(solid.key, 1863) < 0.43
            && self.open.contains_key(&open_cell)
        {
            let clearance = if self.solid(open_cell + side + IVec3::Y)
                && self.open.contains_key(&(open_cell + IVec3::Y))
            {
                1.59
            } else {
                max_h.min(0.55)
            };
            let anchor = floor_at(top);
            let old_owner = rock.owner;
            rock.owner = cutaway::owner(open_cell + side, None);
            ground_relief::buttress(rock, anchor, toward, solid.key, clearance, dim);
            rock.owner = old_owner;
        }
        let tier = landmarks::frequency(solid.key);
        if !narrow_corridor {
            if let Some(tier) = tier {
                let along = (rand(solid.key, 956) - 0.5) * 0.12;
                let anchor = floor_at(top + toward * 0.38 + across * along);
                let tall_wall =
                    self.solid(cell + 2 * IVec3::Y + side) && !self.solid(cell + 2 * IVec3::Y);
                let clearance = if tall_wall && tier == landmarks::Frequency::Rare {
                    self.cut_level.map_or(1.26, |level| {
                        (level as f32 - 0.20 - anchor.y).clamp(0.14, 1.26)
                    })
                } else {
                    max_h
                };
                landmarks::draw(rock, style, tier, anchor, toward, clearance, solid.key, dim);
            }
        }

        if style.formations {
            return;
        }

        // 1. Primary biome-tailored 3D wall-foot feature (suppressed in 1-cell throats).
        if !narrow_corridor && tier.is_none() && roll < 0.62 {
            let along = (rand(solid.key, 450) - 0.5) * 0.44;
            let anchor = floor_at(top + toward * 0.36 + across * along);
            match (style.surface, style.form) {
                (
                    surface @ (CaveSurface::Watercourse
                    | CaveSurface::Rootwork
                    | CaveSurface::Geode
                    | CaveSurface::Talus
                    | CaveSurface::Sinter),
                    _,
                ) => {
                    biome_deposit(rock, surface, anchor, toward, max_h, solid.key, dim);
                }
                (CaveSurface::Limestone, CaveForm::Sculpted) => {
                    if roll < 0.34 {
                        // Fluted calcite stalagmite pair hugging the wall.
                        let h = (0.26 + rand(solid.key, 451) * 0.34).min(max_h);
                        stalagmite(
                            rock,
                            anchor - Vec3::Y * 0.02,
                            h,
                            0.10 + rand(solid.key, 452) * 0.06,
                            solid.key.wrapping_add(501),
                            dim * Vec3::new(1.06, 1.04, 0.98),
                        );
                        if rand(solid.key, 453) < 0.6 {
                            let side_at = floor_at(
                                top + toward * 0.39
                                    + across
                                        * (along + 0.16 * (if along < 0.0 { 1.0 } else { -1.0 })),
                            );
                            stalagmite(
                                rock,
                                side_at - Vec3::Y * 0.02,
                                (h * 0.62).min(max_h),
                                0.075,
                                solid.key.wrapping_add(502),
                                dim * Vec3::new(1.04, 1.01, 0.96),
                            );
                        }
                    } else {
                        // Stepped travertine rimstone shelf / flowstone buttress.
                        boundary_slab(
                            rock,
                            anchor + Vec3::Y * 0.01,
                            toward,
                            across,
                            0.14,
                            0.22,
                            0.065 + rand(solid.key, 454) * 0.04,
                            solid.key.wrapping_add(503),
                            dim * Vec3::new(1.08, 1.05, 0.98),
                        );
                    }
                }
                (CaveSurface::Basalt, _) => {
                    if roll < 0.42 {
                        // Clustered 3D hexagonal stepped basalt columns.
                        let count = 3 + (rand(solid.key, 455) * 2.0) as u32;
                        for k in 0..count {
                            let off_a = (k as f32 - (count as f32 - 1.0) * 0.5) * 0.14
                                + (rand(solid.key, 460 + k) - 0.5) * 0.04;
                            let off_t = 0.34 + rand(solid.key, 470 + k) * 0.11;
                            let pos =
                                floor_at(top + toward * off_t + across * (along * 0.5 + off_a));
                            let h = (0.16 + rand(solid.key, 480 + k) * 0.36).min(max_h);
                            let r = 0.068 + rand(solid.key, 490 + k) * 0.026;
                            let shade = 0.84 + rand(solid.key, 495 + k) * 0.24;
                            hex_column(rock, pos - Vec3::Y * 0.02, h, r, dim * shade);
                        }
                    } else {
                        // Angular volcanic scoria boulder.
                        angular_boulder(
                            rock,
                            anchor - Vec3::Y * 0.02,
                            0.15,
                            0.12,
                            0.13,
                            solid.key.wrapping_add(504),
                            dim * 0.85,
                        );
                    }
                }
                (CaveSurface::Ice, _) => {
                    if roll < 0.38 {
                        // Faceted non-glowing glacial ice shard cluster.
                        let count = 2 + (rand(solid.key, 455) * 2.0) as u32;
                        for k in 0..count {
                            let pos = floor_at(
                                top + toward * (0.35 + rand(solid.key, 460 + k) * 0.08)
                                    + across * (along + (k as f32 - 0.5) * 0.12),
                            );
                            let lean = (Vec3::Y * 1.5
                                - toward * (0.28 + rand(solid.key, 470 + k) * 0.45)
                                + across * (rand(solid.key, 480 + k) - 0.5) * 0.55)
                                .normalize();
                            let len = (0.22 + rand(solid.key, 490 + k) * 0.28).min(max_h);
                            ice_shard(
                                rock,
                                pos - Vec3::Y * 0.02,
                                lean,
                                len,
                                0.048 + rand(solid.key, 495 + k) * 0.025,
                                dim * Vec3::new(1.12, 1.24, 1.34),
                            );
                        }
                    } else {
                        // Sculpted snowdrift bank nestled along the ice wall.
                        boundary_slab(
                            rock,
                            anchor,
                            toward,
                            across,
                            0.16,
                            0.28,
                            0.055 + rand(solid.key, 456) * 0.04,
                            solid.key.wrapping_add(505),
                            dim * Vec3::new(1.15, 1.22, 1.30),
                        );
                    }
                }
                (CaveSurface::Earth, _) => {
                    // warren.rough: burrowed earthen clod mounds, creeping root tangles,
                    // and paired rough-hewn wooden brace stakes driven into the soil.
                    if roll < 0.28 {
                        root_tendril(
                            rock,
                            anchor,
                            toward,
                            across,
                            (0.46 + rand(solid.key, 457) * 0.24).min(max_h),
                            0.036,
                            solid.key.wrapping_add(506),
                            dim * Vec3::new(0.68, 0.50, 0.30),
                        );
                        if rand(solid.key, 458) < 0.6 {
                            let anchor2 = floor_at(
                                top + toward * 0.38
                                    + across * (along + if along < 0.0 { 0.16 } else { -0.16 }),
                            );
                            root_tendril(
                                rock,
                                anchor2,
                                toward,
                                across,
                                (0.34 + rand(solid.key, 459) * 0.20).min(max_h),
                                0.026,
                                solid.key.wrapping_add(511),
                                dim * Vec3::new(0.62, 0.44, 0.26),
                            );
                        }
                    } else if roll < 0.46 {
                        let h = (0.38 + rand(solid.key, 458) * 0.24).min(max_h);
                        let stake_pos = floor_at(top + toward * 0.40 + across * along);
                        oriented_box(
                            rock,
                            stake_pos + Vec3::Y * (h * 0.5 - 0.02),
                            toward,
                            across,
                            0.044,
                            0.048,
                            h * 0.5,
                            dim * Vec3::new(0.86, 0.60, 0.34),
                        );
                        if rand(solid.key, 459) < 0.6 {
                            let companion = floor_at(
                                top + toward * 0.41
                                    + across * (along + if along < 0.0 { 0.13 } else { -0.13 }),
                            );
                            let h2 = (h * 0.68).min(max_h);
                            oriented_box(
                                rock,
                                companion + Vec3::Y * (h2 * 0.5 - 0.02),
                                toward,
                                across,
                                0.036,
                                0.038,
                                h2 * 0.5,
                                dim * Vec3::new(0.76, 0.52, 0.28),
                            );
                        }
                    } else {
                        // Burrowed clay clod & cobble mound.
                        angular_boulder(
                            rock,
                            anchor - Vec3::Y * 0.02,
                            0.18,
                            0.11,
                            0.16,
                            solid.key.wrapping_add(507),
                            dim * Vec3::new(0.92, 0.78, 0.64),
                        );
                    }
                }
                (CaveSurface::Sandstone, _) => {
                    // cave.sandstone: stratified flat-topped canyon rock slabs & wind banks.
                    if roll < 0.36 {
                        boundary_slab(
                            rock,
                            anchor,
                            toward,
                            across,
                            0.16,
                            0.26,
                            0.085 + rand(solid.key, 459) * 0.055,
                            solid.key.wrapping_add(508),
                            dim * Vec3::new(1.04, 0.94, 0.84),
                        );
                        if rand(solid.key, 460) < 0.55 {
                            boundary_slab(
                                rock,
                                anchor + Vec3::Y * 0.08 + toward * 0.04,
                                toward,
                                across,
                                0.11,
                                0.17,
                                0.055,
                                solid.key.wrapping_add(509),
                                dim * Vec3::new(1.10, 0.98, 0.86),
                            );
                        }
                    } else {
                        angular_boulder(
                            rock,
                            anchor - Vec3::Y * 0.02,
                            0.16,
                            0.12,
                            0.14,
                            solid.key.wrapping_add(510),
                            dim * 0.95,
                        );
                    }
                }
                (CaveSurface::MineRock, _) => {
                    // mine.timber: full-height heavy 3D timber shoring bents (owned by the
                    // backing wall column so tall uncut back walls show full-height beams
                    // while front cutaway walls clip cleanly at cut_y) + ore rubble heaps.
                    let wood_tint = Vec3::new(1.55, 1.02, 0.54);
                    let iron_tint = Vec3::new(0.45, 0.44, 0.48);
                    let wall_is_tall = self.solid(cell + side + IVec3::Y * 2);
                    if roll < 0.48 {
                        let prev_owner = rock.owner;
                        let backing = cutaway::owner(cell + side, None);
                        rock.owner = cutaway::timber(backing, 1.0, false);
                        let post_h = if wall_is_tall { 1.65 } else { max_h };
                        let post_at = floor_at(top + toward * 0.40 + across * (along * 0.35));
                        // Heavy vertical mine shoring timber post.
                        oriented_box(
                            rock,
                            post_at + Vec3::Y * (post_h * 0.5 - 0.02),
                            toward,
                            across,
                            0.082,
                            0.088,
                            post_h * 0.5,
                            wood_tint,
                        );
                        rock.owner = cutaway::iron(backing);
                        // Dark forged-iron strap collar near post mid-height.
                        oriented_box(
                            rock,
                            post_at + Vec3::Y * (post_h * 0.45),
                            toward,
                            across,
                            0.090,
                            0.096,
                            0.040,
                            iron_tint,
                        );
                        rock.owner = cutaway::timber(backing, 1.0, true);
                        // Timber base sleeper shoe.
                        oriented_box(
                            rock,
                            post_at + Vec3::Y * 0.038 - toward * 0.038,
                            toward,
                            across,
                            0.115,
                            0.14,
                            0.044,
                            wood_tint * 0.80,
                        );
                        // Horizontal wall-lagging rail tie along wall base.
                        oriented_box(
                            rock,
                            floor_at(top + toward * 0.43) + Vec3::Y * 0.11,
                            toward,
                            across,
                            0.042,
                            0.42,
                            0.048,
                            wood_tint * 0.88,
                        );
                        // Upper horizontal timber collar beam on tall uncut walls.
                        if wall_is_tall {
                            oriented_box(
                                rock,
                                floor_at(top + toward * 0.41) + Vec3::Y * 1.48,
                                toward,
                                across,
                                0.088,
                                0.48,
                                0.082,
                                wood_tint * 0.94,
                            );
                        }
                        rock.owner = prev_owner;
                    } else {
                        // Excavated ore & broken mine rock heap.
                        for k in 0..3u32 {
                            let pos = floor_at(
                                top + toward * (0.32 + rand(solid.key, 462 + k) * 0.10)
                                    + across * (along + (k as f32 - 1.0) * 0.13),
                            );
                            angular_boulder(
                                rock,
                                pos - Vec3::Y * 0.02,
                                0.11 + rand(solid.key, 470 + k) * 0.05,
                                0.085 + rand(solid.key, 475 + k) * 0.05,
                                0.11,
                                solid.key.wrapping_add(520 + u64::from(k)),
                                dim * (0.90 + rand(solid.key, 480 + k) * 0.28),
                            );
                        }
                    }
                }
                (CaveSurface::Wood, _) => {
                    // room.timber: 3D vertical timber pilasters & baseboard skirting ledges.
                    if roll < 0.36 {
                        let post_h = (0.58 + rand(solid.key, 461) * 0.10).min(max_h);
                        let post_at = floor_at(top + toward * 0.44 + across * (along * 0.4));
                        oriented_box(
                            rock,
                            post_at + Vec3::Y * (post_h * 0.5 - 0.01),
                            toward,
                            across,
                            0.052,
                            0.068,
                            post_h * 0.5,
                            dim * 0.84,
                        );
                        // Moulded timber plinth block at post foot.
                        oriented_box(
                            rock,
                            post_at + Vec3::Y * 0.045 - toward * 0.018,
                            toward,
                            across,
                            0.072,
                            0.092,
                            0.05,
                            dim * 0.76,
                        );
                    } else {
                        // Low wainscot skirting / baseboard ledge along wall.
                        let base_at = floor_at(top + toward * 0.44 + across * (along * 0.25));
                        oriented_box(
                            rock,
                            base_at + Vec3::Y * 0.042,
                            toward,
                            across,
                            0.055,
                            0.30,
                            0.048,
                            dim * 0.82,
                        );
                    }
                }
                (CaveSurface::Metal, _) => {
                    // forge.ironworks: 3D riveted iron stanchion ribs, floor conduits, and slag.
                    if roll < 0.36 {
                        let rib_h = (0.56 + rand(solid.key, 461) * 0.10).min(max_h);
                        let rib_at = floor_at(top + toward * 0.44 + across * (along * 0.4));
                        oriented_box(
                            rock,
                            rib_at + Vec3::Y * (rib_h * 0.5 - 0.01),
                            toward,
                            across,
                            0.055,
                            0.052,
                            rib_h * 0.5,
                            dim * 0.88,
                        );
                        // Angled iron foot gusset.
                        oriented_box(
                            rock,
                            rib_at + Vec3::Y * 0.055 - toward * 0.045,
                            toward,
                            across,
                            0.085,
                            0.075,
                            0.055,
                            dim * 0.78,
                        );
                    } else {
                        // Low floor-level iron conduit pipe & bolt flange.
                        let pipe_at = floor_at(top + toward * 0.42);
                        oriented_box(
                            rock,
                            pipe_at + Vec3::Y * 0.048,
                            toward,
                            across,
                            0.052,
                            0.38,
                            0.046,
                            dim * 0.82,
                        );
                        oriented_box(
                            rock,
                            pipe_at + Vec3::Y * 0.052 + across * (along * 0.5),
                            toward,
                            across,
                            0.068,
                            0.045,
                            0.062,
                            dim * 1.08,
                        );
                    }
                }
                (CaveSurface::Granite, _) => {
                    // crypt.granite: 3D gnarled roots climbing walls + moss-draped fallen plinth blocks.
                    if roll < 0.38 {
                        root_tendril(
                            rock,
                            anchor,
                            toward,
                            across,
                            (0.46 + rand(solid.key, 462) * 0.22).min(max_h),
                            0.036,
                            solid.key.wrapping_add(530),
                            Vec3::new(0.56, 0.44, 0.28),
                        );
                    } else {
                        let block_at = floor_at(top + toward * 0.40 + across * along);
                        oriented_box(
                            rock,
                            block_at + Vec3::Y * 0.055,
                            toward,
                            across,
                            0.095,
                            0.18,
                            0.062,
                            dim * Vec3::new(0.86, 0.96, 0.84),
                        );
                    }
                }
                (CaveSurface::Ancient, _) => {
                    // dungeon.ancient_blocks: stepped carved plinth ledges & broken ashlar blocks.
                    if roll < 0.34 {
                        let plinth_at = floor_at(top + toward * 0.43 + across * (along * 0.35));
                        oriented_box(
                            rock,
                            plinth_at + Vec3::Y * 0.048,
                            toward,
                            across,
                            0.078,
                            0.26,
                            0.052,
                            dim * 0.94,
                        );
                        oriented_box(
                            rock,
                            plinth_at + Vec3::Y * 0.11 + toward * 0.025,
                            toward,
                            across,
                            0.055,
                            0.18,
                            0.036,
                            dim * 1.04,
                        );
                    } else {
                        column_drum(
                            rock,
                            anchor - Vec3::Y * 0.01,
                            0.11 + rand(solid.key, 463) * 0.03,
                            (0.14 + rand(solid.key, 464) * 0.14).min(max_h),
                            dim * 0.96,
                        );
                    }
                }
                (CaveSurface::Threshold, _) => {
                    // dungeon.threshold_ruin: stepped slate plinths & tapered obelisk stubs.
                    if roll < 0.34 {
                        let h = (0.28 + rand(solid.key, 465) * 0.24).min(max_h);
                        column_drum(
                            rock,
                            anchor - Vec3::Y * 0.01,
                            0.095,
                            h,
                            dim * Vec3::new(0.92, 0.94, 1.04),
                        );
                    } else {
                        let plinth_at = floor_at(top + toward * 0.43 + across * (along * 0.35));
                        oriented_box(
                            rock,
                            plinth_at + Vec3::Y * 0.045,
                            toward,
                            across,
                            0.075,
                            0.24,
                            0.048,
                            dim * 0.90,
                        );
                    }
                }
                (CaveSurface::GreyMist, _) => {
                    // hall.misty: weathered broken column drums & low stone cairns.
                    if roll < 0.34 {
                        column_drum(
                            rock,
                            anchor - Vec3::Y * 0.01,
                            0.105,
                            (0.16 + rand(solid.key, 466) * 0.18).min(max_h),
                            dim * 0.94,
                        );
                    } else {
                        angular_boulder(
                            rock,
                            anchor - Vec3::Y * 0.015,
                            0.12,
                            0.09,
                            0.11,
                            solid.key.wrapping_add(540),
                            dim * 0.92,
                        );
                    }
                }
                (CaveSurface::Catacomb, _) => {
                    // catacomb.stone: stone sarcophagus/ossuary bier ledges, reliquary urn
                    // pedestals, and carved memorial stone steles.
                    if roll < 0.28 {
                        let ledge_at = floor_at(top + toward * 0.42 + across * (along * 0.25));
                        // Stepped burial bier / ossuary plinth.
                        oriented_box(
                            rock,
                            ledge_at + Vec3::Y * 0.065,
                            toward,
                            across,
                            0.095,
                            0.32,
                            0.068,
                            dim * 0.92,
                        );
                        oriented_box(
                            rock,
                            ledge_at + Vec3::Y * 0.155 + toward * 0.015,
                            toward,
                            across,
                            0.072,
                            0.26,
                            0.030,
                            dim * 1.06,
                        );
                    } else if roll < 0.46 {
                        // Stepped octagonal reliquary urn / ossuary pedestal.
                        let urn_at = floor_at(top + toward * 0.39 + across * along);
                        column_drum(rock, urn_at - Vec3::Y * 0.01, 0.095, 0.11, dim * 0.88);
                        column_drum(rock, urn_at + Vec3::Y * 0.10, 0.068, 0.14, dim * 1.06);
                    } else {
                        let stele_h = (0.28 + rand(solid.key, 467) * 0.18).min(max_h);
                        let stele_at = floor_at(top + toward * 0.42 + across * along);
                        oriented_box(
                            rock,
                            stele_at + Vec3::Y * (stele_h * 0.5),
                            toward,
                            across,
                            0.044,
                            0.125,
                            stele_h * 0.5,
                            dim * 1.04,
                        );
                    }
                }
                (CaveSurface::Sewer, _) => {
                    // civic.sewer: mossy brick drainage kerbs, uncommon iron drain grates,
                    // and rare projecting stone sluice spouts.
                    let rarity = rand(solid.key, 901);
                    if rarity < 0.05 {
                        // Rare: projecting stone sluice spout & recessed basin kerb.
                        let spout_at = floor_at(top + toward * 0.41 + across * (along * 0.25));
                        oriented_box(
                            rock,
                            spout_at + Vec3::Y * 0.26,
                            toward,
                            across,
                            0.11,
                            0.14,
                            0.055,
                            dim * Vec3::new(0.82, 0.94, 0.80),
                        );
                        oriented_box(
                            rock,
                            spout_at + Vec3::Y * 0.045 - toward * 0.04,
                            toward,
                            across,
                            0.12,
                            0.22,
                            0.045,
                            dim * Vec3::new(0.68, 0.84, 0.66),
                        );
                    } else if rarity < 0.20 {
                        // Uncommon: recessed iron drainage grate frame with cross-bars at wall foot.
                        let grate_at = floor_at(top + toward * 0.44 + across * (along * 0.35));
                        let iron_dim = dim * Vec3::new(0.45, 0.48, 0.44);
                        oriented_box(
                            rock,
                            grate_at + Vec3::Y * 0.14,
                            toward,
                            across,
                            0.036,
                            0.20,
                            0.14,
                            iron_dim,
                        );
                        for bar in -1i32..=1 {
                            oriented_box(
                                rock,
                                grate_at + Vec3::Y * 0.14 - toward * 0.025
                                    + across * (bar as f32 * 0.06),
                                toward,
                                across,
                                0.016,
                                0.014,
                                0.12,
                                iron_dim * 1.25,
                            );
                        }
                    } else {
                        // Common: low mossy brick kerb along wall foot.
                        let kerb_at = floor_at(top + toward * 0.44 + across * (along * 0.3));
                        oriented_box(
                            rock,
                            kerb_at + Vec3::Y * 0.045,
                            toward,
                            across,
                            0.068,
                            0.26,
                            0.048,
                            dim * Vec3::new(0.84, 0.96, 0.82),
                        );
                    }
                }
                (CaveSurface::Fungal, _) => {
                    // cavern.limestone.fungal: bioluminescent shelf-fungi clusters & rare giant mushroom spires.
                    let rarity = rand(solid.key, 902);
                    if rarity < 0.06 {
                        // Rare: giant luminous mushroom spire (tall stalk + broad stepped domed cap).
                        let shroom_at = floor_at(top + toward * 0.36 + across * (along * 0.3));
                        let stalk_h = (0.28 + rand(solid.key, 910) * 0.16).min(max_h * 0.7);
                        column_drum(
                            rock,
                            shroom_at - Vec3::Y * 0.01,
                            0.042,
                            stalk_h,
                            dim * Vec3::new(0.75, 0.95, 0.90),
                        );
                        column_drum(
                            rock,
                            shroom_at + Vec3::Y * (stalk_h - 0.02),
                            0.15,
                            0.055,
                            dim * Vec3::new(0.45, 1.35, 1.22),
                        );
                        column_drum(
                            rock,
                            shroom_at + Vec3::Y * (stalk_h + 0.025),
                            0.095,
                            0.038,
                            dim * Vec3::new(0.72, 1.15, 1.45),
                        );
                    } else if rarity < 0.24 {
                        // Uncommon: tiered luminous shelf-fungi fans stepping up the wall foot.
                        for tier in 0..3u32 {
                            let h = 0.09 + tier as f32 * 0.11;
                            let fan_at = floor_at(
                                top + toward * 0.43
                                    + across * (along * 0.35 + (tier as f32 - 1.0) * 0.07),
                            );
                            let rad = 0.095 - tier as f32 * 0.016;
                            column_drum(
                                rock,
                                fan_at + Vec3::Y * h,
                                rad,
                                0.026,
                                dim * Vec3::new(0.48, 1.28, 1.18),
                            );
                        }
                    } else {
                        // Common: small mossy spore cluster mound.
                        let mound_at = floor_at(top + toward * 0.40 + across * along);
                        column_drum(
                            rock,
                            mound_at - Vec3::Y * 0.01,
                            0.075,
                            0.048,
                            dim * Vec3::new(0.62, 1.12, 1.02),
                        );
                    }
                }
                (CaveSurface::Obsidian, _) => {
                    // ruin.obsidian_sanctum: sharp volcanic glass shards, uncommon faceted obelisks,
                    // and rare fractured monoliths.
                    let rarity = rand(solid.key, 903);
                    if rarity < 0.06 {
                        // Rare: tall twin-stepped faceted obsidian monolith.
                        let mono_h = (0.48 + rand(solid.key, 920) * 0.20).min(max_h);
                        let mono_at = floor_at(top + toward * 0.40 + across * (along * 0.28));
                        oriented_box(
                            rock,
                            mono_at + Vec3::Y * (mono_h * 0.5 - 0.01),
                            toward,
                            across,
                            0.075,
                            0.088,
                            mono_h * 0.5,
                            dim * Vec3::new(0.85, 0.82, 1.08),
                        );
                        oriented_box(
                            rock,
                            mono_at + Vec3::Y * 0.045,
                            toward,
                            across,
                            0.115,
                            0.135,
                            0.048,
                            dim * Vec3::new(0.72, 0.70, 0.92),
                        );
                    } else if rarity < 0.22 {
                        // Uncommon: faceted obsidian shard prism leaning against the wall.
                        let shard_at = floor_at(top + toward * 0.42 + across * along);
                        frost_wedge(
                            rock,
                            shard_at + Vec3::Y * 0.18,
                            -toward,
                            across,
                            0.085,
                            0.11,
                            0.36,
                            dim * Vec3::new(0.88, 0.86, 1.12),
                        );
                    } else {
                        // Common: low angular volcanic glass fragments.
                        angular_boulder(
                            rock,
                            anchor - Vec3::Y * 0.015,
                            0.085,
                            0.065,
                            0.075,
                            solid.key.wrapping_add(580),
                            dim * Vec3::new(0.84, 0.84, 1.04),
                        );
                    }
                }
                _ => {
                    // dungeon.stone / hall.archway / hall.stone: buttress pilasters & stepped kerb plinths.
                    if roll < 0.32 {
                        let pil_h = (0.54 + rand(solid.key, 468) * 0.12).min(max_h);
                        let pil_at = floor_at(top + toward * 0.44 + across * (along * 0.35));
                        oriented_box(
                            rock,
                            pil_at + Vec3::Y * (pil_h * 0.5 - 0.01),
                            toward,
                            across,
                            0.058,
                            0.085,
                            pil_h * 0.5,
                            dim * 0.92,
                        );
                        oriented_box(
                            rock,
                            pil_at + Vec3::Y * 0.048 - toward * 0.02,
                            toward,
                            across,
                            0.082,
                            0.115,
                            0.052,
                            dim * 0.85,
                        );
                    } else {
                        let kerb_at = floor_at(top + toward * 0.43 + across * (along * 0.3));
                        oriented_box(
                            rock,
                            kerb_at + Vec3::Y * 0.042,
                            toward,
                            across,
                            0.072,
                            0.24,
                            0.046,
                            dim * 0.88,
                        );
                    }
                }
            }
        }

        // 2. Subtle wall-hugging floor micro-scatter (small pebbles/stone chips).
        if rand(solid.key, 405) < 0.36 {
            let count = 2 + (rand(solid.key, 403) * 2.0) as u32;
            for k in 0..count {
                let at = floor_at(
                    top + toward * (0.28 + rand(solid.key, 410 + k) * 0.16)
                        + across * ((rand(solid.key, 420 + k) - 0.5) * 0.68),
                );
                let size = 0.026 + rand(solid.key, 430 + k).powi(2) * 0.038;
                pebble(
                    rock,
                    at,
                    size,
                    solid.key.wrapping_add(440 + u64::from(k)),
                    dim,
                );
            }
        }
    }

    /// Face-driven crystal clusters (`formation.amethyst` -> violet,
    /// `formation.ice_spire` -> glacial cyan) nestled against wall feet.
    #[allow(clippy::too_many_arguments)]
    fn decorate_face_crystals(
        &self,
        rock: &mut Builder,
        crystals: &mut [Builder; 2],
        lights: &mut Vec<(Vec3, Glow)>,
        cell: IVec3,
        solid: Solid,
        form_disp: f32,
        glow: Glow,
    ) {
        let walls: Vec<IVec3> = SIDES
            .into_iter()
            .filter(|s| self.solid(cell + IVec3::Y + *s))
            .collect();
        let r = |i: u32| rand(solid.key, 600 + i);
        let Some(&side) = walls.get((r(0) * walls.len() as f32) as usize) else {
            return;
        };
        let top = cell.as_vec3() + Vec3::Y * 0.5;
        let surface = |p: Vec3| p + displacement(p) * form_disp;
        let toward = side.as_vec3();
        let across = Vec3::new(toward.z, 0.0, -toward.x);
        let lit = solid.seen && solid.lit && rock.coverage == Appearance::Lit;
        let base = surface(top + toward * 0.34 + across * (r(1) - 0.5) * 0.44);
        let count = 3 + (r(2) * 4.0) as u32;
        let original = rock.coverage;
        if !lit && original == Appearance::Lit {
            rock.coverage = Appearance::Unlit;
        }
        for k in 0..count {
            let spread = across * (rand(solid.key, 610 + k) - 0.5) * 0.34
                + toward * rand(solid.key, 620 + k) * 0.08;
            let lean = (Vec3::Y * 1.65 - toward * (0.35 + rand(solid.key, 630 + k) * 0.75)
                + across * (rand(solid.key, 640 + k) - 0.5) * 0.85)
                .normalize();
            let length = 0.28 + rand(solid.key, 650 + k) * 0.52 * if k == 0 { 1.35 } else { 1.0 };
            let radius = 0.042 + rand(solid.key, 660 + k) * 0.048;
            crystal(
                if lit {
                    &mut crystals[glow as usize]
                } else {
                    rock
                },
                base + spread - Vec3::Y * 0.03,
                lean,
                length,
                radius,
            );
        }
        if lit {
            lights.push((base + Vec3::Y * 0.35 - toward * 0.14, glow));
        }
        rock.coverage = original;
    }
}

/// A smooth vector noise field, gentle vertically near floors and ceilings
/// so they stay walkable while giving natural cave floors subtle organic
/// undulation (`±0.09` units) and letting walls bulge and twist.
fn displacement(p: Vec3) -> Vec3 {
    let low = Vec3::new(fbm(p * 0.85, 11), fbm(p * 0.85, 23), fbm(p * 0.85, 37)) * 0.26;
    let high = Vec3::new(
        perlin(p * 2.7, 41),
        perlin(p * 2.7, 53),
        perlin(p * 2.7, 67),
    ) * 0.075;
    let mut d = low + high;
    let plane = ((p.y - p.y.floor()) - 0.5).abs();
    d.y *= 0.65 + 0.35 * (plane * 4.0).min(1.0);
    d
}

struct Builder {
    coverage: Appearance,
    owner: [f32; 2],
    owners: Vec<[f32; 2]>,
    positions: Vec<[f32; 3]>,
    normals: Vec<[f32; 3]>,
    colors: Vec<[f32; 4]>,
    track_mix_uv: bool,
    default_mix_uv: [f32; 2],
    mix_uvs: Vec<[f32; 2]>,
}

impl Default for Builder {
    fn default() -> Self {
        Self {
            coverage: Appearance::Lit,
            owner: [0.0; 2],
            owners: Vec::new(),
            positions: Vec::new(),
            normals: Vec::new(),
            colors: Vec::new(),
            track_mix_uv: false,
            default_mix_uv: [0.0, 0.5],
            mix_uvs: Vec::new(),
        }
    }
}

impl Builder {
    fn mixed() -> Self {
        Self {
            track_mix_uv: true,
            ..Self::default()
        }
    }

    fn tri_shaded(&mut self, p: [Vec3; 3], shade: [f32; 3], dim: Vec3) {
        self.tri_colored(p, shade.map(|value| dim * value));
    }

    fn tri_colored(&mut self, p: [Vec3; 3], tint: [Vec3; 3]) {
        let uv = self.default_mix_uv;
        self.tri_colored_mixed(p, tint, [uv; 3]);
    }

    fn tri_colored_mixed(&mut self, p: [Vec3; 3], tint: [Vec3; 3], mix_uv: [[f32; 2]; 3]) {
        let n = (p[1] - p[0]).cross(p[2] - p[0]).normalize_or_zero();
        if n == Vec3::ZERO {
            return;
        }
        for k in 0..3 {
            self.owners.push(self.owner);
            self.positions.push(p[k].to_array());
            self.normals.push(n.to_array());
            let c = tint[k];
            let coverage = match self.coverage {
                Appearance::Lit => 1.0,
                Appearance::Unlit => 0.5,
                Appearance::Remembered | Appearance::Undisclosed => 0.0,
            };
            self.colors.push([c.x, c.y, c.z, coverage]);
            if self.track_mix_uv {
                self.mix_uvs.push(mix_uv[k]);
            }
        }
    }

    /// A triangle wound to face away from a point inside its solid.
    fn tri_out(&mut self, mut p: [Vec3; 3], inside: Vec3, dim: Vec3) {
        let n = (p[1] - p[0]).cross(p[2] - p[0]);
        if n.dot(p[0] - inside) < 0.0 {
            p.swap(1, 2);
        }
        self.tri_shaded(p, [1.0; 3], dim);
    }

    // Emissive StandardMaterial uses neither rock cutaway owners nor biome weights.
    fn finish_crystals(self) -> Option<Mesh> {
        (!self.positions.is_empty())
            .then(|| crate::graphics::painted_triangles(self.positions, self.normals, self.colors))
    }

    fn finish(self) -> Option<Mesh> {
        self.finish_smoothed(0.0)
    }

    /// Build the mesh, optionally blending each exterior rock vertex's flat
    /// face normal toward the averaged normal of coincident vertices so
    /// sculpted caverns read as continuous organic rock rather than cubes.
    fn finish_smoothed(mut self, smooth_weight: f32) -> Option<Mesh> {
        if self.positions.is_empty() {
            return None;
        }
        if smooth_weight > 0.0 {
            let quant = |p: [f32; 3]| -> IVec3 {
                IVec3::new(
                    (p[0] * 2000.0).round() as i32,
                    (p[1] * 2000.0).round() as i32,
                    (p[2] * 2000.0).round() as i32,
                )
            };
            let mut accum: HashMap<IVec3, Vec3> = HashMap::with_capacity(self.positions.len() / 2);
            for ((&p, &n), &owner) in self.positions.iter().zip(&self.normals).zip(&self.owners) {
                // Keep cutaway cross-section caps crisp.
                let tag = owner[0] - (owner[0] + 0.015625).floor();
                if tag > 0.125 {
                    continue;
                }
                *accum.entry(quant(p)).or_insert(Vec3::ZERO) += Vec3::from_array(n);
            }
            for ((&p, n), &owner) in self
                .positions
                .iter()
                .zip(&mut self.normals)
                .zip(&self.owners)
            {
                let tag = owner[0] - (owner[0] + 0.015625).floor();
                if tag > 0.125 {
                    continue;
                }
                if let Some(&sum) = accum.get(&quant(p)) {
                    let avg = sum.normalize_or_zero();
                    let flat = Vec3::from_array(*n);
                    if avg != Vec3::ZERO && avg.dot(flat) > 0.15 {
                        *n = flat.lerp(avg, smooth_weight).normalize().to_array();
                    }
                }
            }
        }
        // Every triangle already owns three consecutive corners. Drawing them
        // directly avoids allocating and uploading an identity index buffer.
        let count = self.positions.len();
        let mut mesh =
            crate::graphics::painted_triangles(self.positions, self.normals, self.colors)
                .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, self.owners);
        // Always emit ATTRIBUTE_UV_1 so unmixed and mixed cave meshes share one
        // GPU pipeline layout (avoiding a duplicate full cave.wesl compile).
        let mix_uvs = if self.track_mix_uv && !self.mix_uvs.is_empty() {
            self.mix_uvs
        } else {
            vec![[0.0f32, 0.5]; count]
        };
        mesh.insert_attribute(Mesh::ATTRIBUTE_UV_1, mix_uvs);
        // Keep full precision through smoothing and preserve both UV channels for cutaways and blends.
        mesh.compress_normals().expect("rock normals are float3");
        Some(mesh)
    }
}

fn basis(axis: Vec3) -> (Vec3, Vec3) {
    let helper = if axis.y.abs() < 0.9 { Vec3::Y } else { Vec3::X };
    let e1 = axis.cross(helper).normalize();
    (e1, axis.cross(e1))
}

/// A six-sided crystal with a faceted point, its root buried in the floor.
fn crystal(out: &mut Builder, base: Vec3, axis: Vec3, length: f32, radius: f32) {
    let (e1, e2) = basis(axis);
    let ring = |at: f32, r: f32| -> Vec<Vec3> {
        (0..6)
            .map(|k| {
                let a = k as f32 * std::f32::consts::TAU / 6.0;
                base + axis * at + (e1 * a.cos() + e2 * a.sin()) * r
            })
            .collect()
    };
    let low = ring(0.0, radius * 0.85);
    let high = ring(length * 0.72, radius);
    let tip = base + axis * length;
    let inside = base + axis * length * 0.4;
    for k in 0..6 {
        let n = (k + 1) % 6;
        out.tri_out([low[k], low[n], high[n]], inside, Vec3::ONE);
        out.tri_out([low[k], high[n], high[k]], inside, Vec3::ONE);
        out.tri_out([high[k], high[n], tip], inside, Vec3::ONE);
    }
}

/// A knobbly cone of rock rising from the floor.
fn stalagmite(out: &mut Builder, base: Vec3, height: f32, radius: f32, key: u64, dim: Vec3) {
    const SIDES: usize = 7;
    let levels = [(0.0, 1.0), (0.35, 0.68), (0.7, 0.36), (0.9, 0.14)];
    let rings: Vec<Vec<Vec3>> = levels
        .iter()
        .enumerate()
        .map(|(l, (h, r))| {
            (0..SIDES)
                .map(|k| {
                    let a = (k as f32 + rand(key, 200 + l as u32) * 0.5) * std::f32::consts::TAU
                        / SIDES as f32;
                    let wobble = 0.75 + rand(key, 300 + (l * SIDES + k) as u32) * 0.5;
                    base + Vec3::new(a.cos(), 0.0, a.sin()) * radius * r * wobble
                        + Vec3::Y * height * h
                })
                .collect()
        })
        .collect();
    let tip = base + Vec3::Y * height;
    for l in 0..rings.len() - 1 {
        let inside = base + Vec3::Y * height * (levels[l].0 + levels[l + 1].0) * 0.5;
        for k in 0..SIDES {
            let n = (k + 1) % SIDES;
            out.tri_out([rings[l][k], rings[l][n], rings[l + 1][n]], inside, dim);
            out.tri_out([rings[l][k], rings[l + 1][n], rings[l + 1][k]], inside, dim);
        }
    }
    let last = rings.last().unwrap();
    for k in 0..SIDES {
        out.tri_out(
            [last[k], last[(k + 1) % SIDES], tip],
            base + Vec3::Y * height * 0.85,
            dim,
        );
    }
}

/// A squat, irregular stone.
/// Low beveled 6-sided straddling slab/tongue used to interlock two floor biomes.
#[allow(clippy::too_many_arguments)]
fn boundary_slab(
    out: &mut Builder,
    center: Vec3,
    fwd: Vec3,
    across: Vec3,
    half_fwd: f32,
    half_across: f32,
    height: f32,
    seed: u64,
    dim: Vec3,
) {
    let mut base_pts = [Vec3::ZERO; 6];
    let mut top_pts = [Vec3::ZERO; 6];
    for i in 0..6 {
        let a = i as f32 * std::f32::consts::TAU / 6.0;
        let jitter = 0.78 + rand(seed, i as u32) * 0.38;
        let offset =
            fwd * (a.cos() * half_fwd * jitter) + across * (a.sin() * half_across * jitter);
        base_pts[i] = center + offset - Vec3::Y * 0.014;
        top_pts[i] = center + offset * 0.74 + Vec3::Y * height;
    }
    let top_center = center + Vec3::Y * (height * 1.12);
    let inside = center - Vec3::Y * 0.02;
    for i in 0..6 {
        let next = (i + 1) % 6;
        out.tri_out(
            [base_pts[i], base_pts[next], top_pts[next]],
            inside,
            dim * 0.82,
        );
        out.tri_out([base_pts[i], top_pts[next], top_pts[i]], inside, dim * 0.86);
        out.tri_out([top_pts[i], top_pts[next], top_center], inside, dim * 0.96);
    }
}

/// Protruding wall quoin / interlocking rock ledge straddling a vertical biome seam.
#[allow(clippy::too_many_arguments)]
fn wall_quoin(
    out: &mut Builder,
    center: Vec3,
    normal: Vec3,
    across: Vec3,
    half_n: f32,
    half_a: f32,
    half_y: f32,
    dim: Vec3,
) {
    let n = normal * half_n;
    let a = across * half_a;
    let y = Vec3::Y * half_y;
    let fa = across * (half_a * 0.86);
    let fy = Vec3::Y * (half_y * 0.86);
    let b00 = center - n - a - y;
    let b10 = center - n + a - y;
    let b11 = center - n + a + y;
    let b01 = center - n - a + y;
    let f00 = center + n - fa - fy;
    let f10 = center + n + fa - fy;
    let f11 = center + n + fa + fy;
    let f01 = center + n - fa + fy;
    let inside = center - n * 0.5;
    out.tri_out([f00, f10, f11], inside, dim * 0.95);
    out.tri_out([f00, f11, f01], inside, dim * 0.95);
    out.tri_out([b01, f01, f11], inside, dim * 1.02);
    out.tri_out([b01, f11, b11], inside, dim * 1.02);
    out.tri_out([b00, b10, f10], inside, dim * 0.72);
    out.tri_out([b00, f10, f00], inside, dim * 0.72);
    out.tri_out([b00, f00, f01], inside, dim * 0.82);
    out.tri_out([b00, f01, b01], inside, dim * 0.82);
    out.tri_out([b10, b11, f11], inside, dim * 0.82);
    out.tri_out([b10, f11, f10], inside, dim * 0.82);
}

/// Recess a cleaved quartz pocket on the interior knots of an exposed wall.
fn wall_quartz_depth(uv: Vec2) -> f32 {
    let tile = (uv + Vec2::splat(0.5)).floor();
    let seed = (tile.dot(Vec2::new(2.15, -1.71)) + 1.1).sin();
    let lean = (tile.dot(Vec2::new(1.37, 3.81)) + 0.2).cos();
    let local = uv - tile - Vec2::new(0.14 * seed, 0.11 * lean);
    let across = local.x + 0.38 * lean * local.y;
    let up = local.y - 0.31 * lean * local.x;
    let radius = (across.abs() / (0.33 + 0.05 * seed))
        .max(up.abs() / 0.24)
        .max((across + up).abs() / 0.37);
    let exposed = ((seed + 0.28) * 1.5).clamp(0.0, 1.0);
    0.23 * exposed * (1.0 - radius * radius).max(0.0)
}

/// A soft funnel rises from a common colony base. The rolled margin separates
/// the dark interior from the ribbed underside even at the gameplay camera.
fn fungal_cup(out: &mut Builder, foot: Vec3, lean: Vec3, radius: f32, seed: u64, dim: Vec3) {
    let axis = Vec3::Y;
    let shoulder = foot + (axis * 0.85 + lean * 0.45) * radius;
    let center = foot + (axis * 1.5 + lean * 0.80) * radius;
    let throat = shoulder + (axis * 0.16 + lean * 0.12) * radius;
    let inside = shoulder + axis * (radius * 0.07);
    let ring = |i: u32| {
        let k = i % 11;
        let angle = k as f32 * std::f32::consts::TAU / 11.0;
        let radial = lean * angle.cos() + axis.cross(lean) * angle.sin();
        let spread = radial * radius * (0.91 + 0.13 * rand(seed, 780 + k));
        let rim =
            center + spread + axis * radius * (0.17 * (angle * 3.0).sin() - 0.27 * angle.cos());
        let outer = rim - axis * (radius * 0.13);
        let inner = rim - spread * 0.18 - axis * (radius * 0.025);
        (
            foot + radial * radius * 0.20 - axis * 0.019,
            shoulder + radial * radius * 0.22,
            outer,
            rim,
            inner,
        )
    };
    for i in 0..11 {
        let (a, b, c, d, e) = ring(i);
        let (f, g, h, j, k) = ring(i + 1);
        let gill = dim * Vec3::new(0.62, 0.85, 0.73) * (0.77 + 0.23 * (i % 2) as f32);
        let margin = dim * Vec3::new(1.16, 1.43, 1.12);
        out.tri_out([a, f, g], inside, gill);
        out.tri_out([a, g, b], inside, gill);
        out.tri_out([b, g, h], inside, gill);
        out.tri_out([b, h, c], inside, gill);
        out.tri_out([c, h, j], inside, margin);
        out.tri_out([c, j, d], inside, margin);
        out.tri_out([d, j, k], inside, margin);
        out.tri_out([d, k, e], inside, margin);
        // Winding faces the opening; its center sits below the wavy margin.
        out.tri_out(
            [throat, e, k],
            throat - axis * radius,
            dim * Vec3::new(0.38, 0.64, 0.57),
        );
    }
}

/// A bracket grows outward from its attachment. The rounded leading edge curls
/// down under a pale growth margin; the underside recedes into the stone.
fn fungal_bracket(out: &mut Builder, root: Vec3, normal: Vec3, radius: f32, seed: u64, dim: Vec3) {
    let tangent = Vec3::Y.cross(normal);
    let crown = root + normal * (radius * 0.32) + Vec3::Y * (radius * 0.19);
    let underside = root - Vec3::Y * (radius * 0.09);
    let inside = root + normal * (radius * 0.21);
    let edge = |i: u32| {
        let angle = std::f32::consts::PI * i as f32 / 7.0;
        let direction = tangent * angle.cos() + normal * (angle.sin() * 0.91);
        let offset = direction * (radius * (0.90 + rand(seed, 733 + i) * 0.15));
        let rim = root + offset + Vec3::Y * (radius * (0.01 + rand(seed, 743 + i) * 0.07));
        (
            rim - offset * 0.15 + Vec3::Y * radius * 0.09,
            rim,
            rim - offset * 0.06 - Vec3::Y * radius * 0.09,
        )
    };
    for i in 0..7 {
        let (a, b, c) = edge(i);
        let (d, e, f) = edge(i + 1);
        out.tri_out([crown, a, d], inside, dim * Vec3::new(0.67, 1.09, 0.98));
        out.tri_out([a, b, e], inside, dim * Vec3::new(1.18, 1.42, 1.23));
        out.tri_out([a, e, d], inside, dim * Vec3::new(1.18, 1.42, 1.23));
        out.tri_out([b, c, f], inside, dim * 0.82);
        out.tri_out([b, f, e], inside, dim * 0.82);
        out.tri_out([underside, c, f], inside, dim * 0.65);
    }
}

fn buried_ashlar(
    stone: &mut Builder,
    origin: Vec3,
    wind: Vec3,
    lateral: Vec3,
    seed: u64,
    dim: Vec3,
    floor_at: impl Fn(Vec3) -> Vec3,
) {
    // Only the windward shoulder and one chipped corner clear the sand.
    let width = 0.16 + 0.085 * rand(seed, 40);
    let depth = 0.11 + 0.09 * rand(seed, 41);
    let rise = 0.036 + 0.027 * rand(seed, 42);
    let chip = 0.28 + 0.48 * rand(seed, 43);
    let corners = [
        (-1.0, -0.82),
        (-0.82, -1.0),
        (0.23, -0.88),
        (0.19, chip),
        (-0.34, 1.0),
        (-0.98, 0.91),
    ];
    let shoulder = |(u, v): (f32, f32)| {
        let bed = floor_at(origin + wind * (u * depth) + lateral * (v * width));
        bed + Vec3::Y * (rise * (-u - v * 0.14) - 0.011)
    };
    let middle = shoulder((-0.40, 0.0));
    let inside = middle - Vec3::Y * 0.05;
    for i in 0..corners.len() {
        let a = shoulder(corners[i]);
        let b = shoulder(corners[(i + 1) % corners.len()]);
        stone.tri_out([a, b, middle], inside, dim * 0.97);
        let bottom = Vec3::Y * (rise + 0.045);
        stone.tri_out([a, a - bottom, b], inside, dim * 0.82);
        stone.tri_out([b, a - bottom, b - bottom], inside, dim * 0.82);
    }
}

/// A narrow windward lip and a longer lee slope follow the warped floor. Both
/// ends of the crest taper back into the floor alongside the exposed ashlar.
fn sand_drift(
    out: &mut Builder,
    origin: Vec3,
    wind: Vec3,
    lateral: Vec3,
    seed: u64,
    dim: Vec3,
    floor_at: impl Fn(Vec3) -> Vec3,
) {
    let width = 0.15 + 0.114 * rand(seed, 771);
    let height = 0.048 + 0.033 * rand(seed, 772);
    let lee = 0.19 + 0.125 * rand(seed, 773);
    let section = |i: u32| {
        let t = i as f32 / 3.0 - 1.0;
        let fullness = 1.0 - t * t;
        let base = origin + lateral * (t * width);
        let crest = base + wind * (-0.013 + 0.053 * t * t + (rand(seed, 774) - 0.5) * 0.068 * t);
        [
            floor_at(crest - wind * (0.028 + 0.035 * fullness)) - Vec3::Y * 0.012,
            floor_at(crest) + Vec3::Y * (height * fullness - 0.009),
            floor_at(crest + wind * lee * (0.14 + 0.86 * fullness)) - Vec3::Y * 0.009,
        ]
    };
    for i in 0..6 {
        let a = section(i);
        let b = section(i + 1);
        let inside = (a[1] + b[1]) * 0.5 - Vec3::Y * 0.18;
        for (j, tint) in [(0, dim * 0.89), (1, dim * 1.04)] {
            out.tri_out([a[j], b[j], a[j + 1]], inside, tint);
            out.tri_out([a[j + 1], b[j], b[j + 1]], inside, tint);
        }
    }
}

/// Tapered crystalline frost wedge / jagged rock dike fin anchored into a wall face.
#[allow(clippy::too_many_arguments)]
fn frost_wedge(
    out: &mut Builder,
    center: Vec3,
    normal: Vec3,
    across: Vec3,
    depth: f32,
    width: f32,
    height: f32,
    dim: Vec3,
) {
    let half_w = width * 0.5;
    let half_h = height * 0.5;
    let back = center - normal * (depth * 0.35);
    let left = back - across * half_w;
    let right = back + across * half_w;
    let top = back + Vec3::Y * half_h + normal * (depth * 0.25);
    let bottom = back - Vec3::Y * half_h + normal * (depth * 0.15);
    let ridge_hi = center + normal * depth + Vec3::Y * (half_h * 0.28);
    let ridge_lo = center + normal * (depth * 0.78) - Vec3::Y * (half_h * 0.32);
    let inside = back;
    // Upper faceted crystal faces
    out.tri_out([top, left, ridge_hi], inside, dim * 1.06);
    out.tri_out([top, ridge_hi, right], inside, dim * 1.02);
    // Mid-ridge flanks
    out.tri_out([left, ridge_lo, ridge_hi], inside, dim * 0.90);
    out.tri_out([right, ridge_hi, ridge_lo], inside, dim * 0.86);
    // Lower tapered point
    out.tri_out([bottom, ridge_lo, left], inside, dim * 0.78);
    out.tri_out([bottom, right, ridge_lo], inside, dim * 0.74);
}

fn pebble(out: &mut Builder, at: Vec3, size: f32, key: u64, dim: Vec3) {
    let turn = Quat::from_rotation_y(rand(key, 400) * std::f32::consts::TAU);
    let j = |i: u32| 0.7 + rand(key, 410 + i) * 0.6;
    let center = at + Vec3::Y * size * 0.25;
    let points = [
        Vec3::X * j(0),
        Vec3::NEG_X * j(1),
        Vec3::Z * j(2),
        Vec3::NEG_Z * j(3),
        Vec3::Y * 0.6 * j(4),
        Vec3::NEG_Y * 0.3,
    ]
    .map(|p| center + turn * (p * size));
    let faces = [
        (0, 2, 4),
        (2, 1, 4),
        (1, 3, 4),
        (3, 0, 4),
        (2, 0, 5),
        (1, 2, 5),
        (3, 1, 5),
        (0, 3, 5),
    ];
    for (a, b, c) in faces {
        out.tri_out([points[a], points[b], points[c]], center, dim);
    }
}

/// Six-sided prismatic basalt column with a slightly beveled flat top.
fn hex_column(out: &mut Builder, base: Vec3, height: f32, radius: f32, dim: Vec3) {
    let mut bot = [Vec3::ZERO; 6];
    let mut mid = [Vec3::ZERO; 6];
    let mut top = [Vec3::ZERO; 6];
    for i in 0..6 {
        let a = i as f32 * std::f32::consts::TAU / 6.0 + 0.26;
        let dir = Vec3::new(a.cos(), 0.0, a.sin());
        bot[i] = base + dir * radius;
        mid[i] = base + dir * (radius * 0.96) + Vec3::Y * (height * 0.88);
        top[i] = base + dir * (radius * 0.78) + Vec3::Y * height;
    }
    let cap = base + Vec3::Y * (height * 1.01);
    let inside = base + Vec3::Y * (height * 0.45);
    for i in 0..6 {
        let n = (i + 1) % 6;
        out.tri_out([bot[i], bot[n], mid[n]], inside, dim * 0.86);
        out.tri_out([bot[i], mid[n], mid[i]], inside, dim * 0.86);
        out.tri_out([mid[i], mid[n], top[n]], inside, dim * 1.02);
        out.tri_out([mid[i], top[n], top[i]], inside, dim * 1.02);
        out.tri_out([top[i], top[n], cap], inside, dim * 1.12);
    }
}

/// Faceted non-glowing glacial ice shard prism.
fn ice_shard(out: &mut Builder, base: Vec3, axis: Vec3, length: f32, radius: f32, dim: Vec3) {
    let (e1, e2) = basis(axis);
    let ring = |at: f32, r: f32| -> [Vec3; 5] {
        std::array::from_fn(|k| {
            let a = k as f32 * std::f32::consts::TAU / 5.0;
            base + axis * at + (e1 * a.cos() + e2 * a.sin()) * r
        })
    };
    let low = ring(0.0, radius);
    let high = ring(length * 0.68, radius * 0.82);
    let tip = base + axis * length;
    let inside = base + axis * (length * 0.35);
    for k in 0..5 {
        let n = (k + 1) % 5;
        out.tri_out([low[k], low[n], high[n]], inside, dim * 0.90);
        out.tri_out([low[k], high[n], high[k]], inside, dim * 0.90);
        out.tri_out([high[k], high[n], tip], inside, dim * 1.08);
    }
}

/// Deposits sit against room walls. At an exposed contact the same material
/// leaves lower fragments carried onto the other surface.
fn biome_deposit(
    out: &mut Builder,
    surface: CaveSurface,
    pos: Vec3,
    toward: Vec3,
    height: f32,
    seed: u64,
    dim: Vec3,
) {
    let across = Vec3::new(toward.z, 0.0, -toward.x);
    let buried = pos - Vec3::Y * 0.012;
    match surface {
        CaveSurface::Watercourse => {
            for k in 0..6 {
                let size = 0.037 + 0.045 * rand(seed, 113 + k);
                let at = buried + across * (rand(seed, 91 + k) - 0.5) * 0.32
                    - toward * rand(seed, 101 + k) * 0.11;
                angular_boulder(
                    out,
                    at,
                    size * 1.32,
                    size * 0.49,
                    size * 0.86,
                    seed.wrapping_add(k.into()),
                    dim * (0.78 + rand(seed, 121 + k) * 0.40),
                );
            }
        }
        CaveSurface::Rootwork => {
            let h = height * (0.70 + 0.25 * rand(seed, 114));
            let bark = dim * Vec3::new(1.08, 0.80, 0.58);
            root_tendril(out, buried, toward, across, h, 0.045, seed, bark);
            root_tendril(
                out,
                buried + across * 0.073,
                (toward - across * 0.58).normalize(),
                across,
                h * 0.55,
                0.025,
                seed.wrapping_add(29),
                bark * 0.86,
            );
        }
        CaveSurface::Geode => {
            let h = height.min(0.40);
            angular_boulder(out, buried, 0.131, h * 0.33, 0.109, seed, dim * 0.78);
            for k in 0..5 {
                let angle = k as f32 * 2.40 + rand(seed, 115);
                let radial = across * angle.cos() + toward * angle.sin();
                let axis = (Vec3::Y + radial * (0.2 + 0.65 * rand(seed, 81 + k))).normalize();
                ice_shard(
                    out,
                    buried + radial * 0.055 + Vec3::Y * h * 0.17,
                    axis,
                    h * (0.43 + 0.48 * rand(seed, 71 + k)),
                    0.028 + 0.014 * rand(seed, 61 + k),
                    dim * Vec3::new(1.17, 0.95, 1.28),
                );
            }
        }
        CaveSurface::Talus => {
            // The coarse head of the slide is banked against the wall. Smaller
            // plates tumble out from it; isolated floor scatter stays ankle-high.
            let bank = height > 0.20;
            let spread = if bank { 0.44 } else { 0.27 };
            let mound = if bank { 0.30 } else { height * 0.73 };
            for k in 0u32..7 {
                let t = k as f32 / 6.0;
                let jitter = rand(seed, 131 + k);
                let drift = across * ((t - 0.47) * spread + (jitter - 0.5) * 0.065);
                let at = buried + drift - toward * (0.04 + t * t * 0.17);
                let radius = (if bank { 0.175 } else { 0.104 }) * (1.0 - 0.52 * t);
                angular_boulder(
                    out,
                    at,
                    radius * 1.30,
                    mound * (1.0 - 0.71 * t) * (0.76 + 0.24 * jitter),
                    radius,
                    seed.wrapping_add(k.into()),
                    dim * (0.68 + 0.34 * jitter),
                );
            }
            if bank {
                let seat = buried - across * 0.13 + Vec3::Y * mound * 0.58;
                angular_boulder(
                    out,
                    seat,
                    0.143,
                    mound * 0.63,
                    0.095,
                    seed.wrapping_add(22),
                    dim * 0.89,
                );
            }
        }
        CaveSurface::Sinter => {
            // The raised lip surrounds an actual recessed, dark vent interior.
            let h = height.min(0.83) * (0.60 + 0.20 * rand(seed, 84));
            let ring = |i: usize, radius: f32, y: f32| {
                let a = (i % 10) as f32 * std::f32::consts::TAU / 10.0;
                let jitter = 0.85 + 0.22 * rand(seed, 80 + (i % 10) as u32);
                buried
                    + (toward * a.cos() * 0.78 + across * a.sin()) * radius * jitter
                    + Vec3::Y * y * jitter
            };
            for i in 0..10 {
                let j = i + 1;
                let inside = buried + Vec3::Y * h * 0.28;
                let foot = ring(i, 0.16, 0.0);
                let lip = ring(i, 0.072, h);
                let next_lip = ring(j, 0.072, h);
                out.tri_out([foot, ring(j, 0.16, 0.0), next_lip], inside, dim);
                out.tri_out([foot, next_lip, lip], inside, dim * 1.12);
                let throat = ring(i, 0.048, h * 0.77);
                let next_throat = ring(j, 0.048, h * 0.77);
                let backing = ring(i, 0.11, h * 0.48);
                out.tri_out([lip, next_lip, next_throat], backing, dim * 1.18);
                out.tri_out([lip, next_throat, throat], backing, dim * 1.18);
                out.tri_out(
                    [throat, next_throat, buried + Vec3::Y * 0.014],
                    backing,
                    dim * 0.43,
                );
            }
        }
        _ => {}
    }
}

/// Multi-faceted irregular boulder/outcrop seated into the floor.
fn angular_boulder(out: &mut Builder, base: Vec3, rx: f32, ry: f32, rz: f32, seed: u64, dim: Vec3) {
    let turn = Quat::from_rotation_y(rand(seed, 0) * std::f32::consts::TAU);
    let mut ring0 = [Vec3::ZERO; 6];
    let mut ring1 = [Vec3::ZERO; 6];
    for i in 0..6 {
        let a = i as f32 * std::f32::consts::TAU / 6.0 + (rand(seed, 10 + i as u32) - 0.5) * 0.35;
        let j0 = 0.78 + rand(seed, 20 + i as u32) * 0.40;
        let j1 = 0.52 + rand(seed, 30 + i as u32) * 0.32;
        let p0 = Vec3::new(a.cos() * rx * j0, 0.0, a.sin() * rz * j0);
        let p1 = Vec3::new(
            a.cos() * rx * j1,
            ry * (0.68 + rand(seed, 40 + i as u32) * 0.32),
            a.sin() * rz * j1,
        );
        ring0[i] = base + turn * p0;
        ring1[i] = base + turn * p1;
    }
    let crown = base + Vec3::Y * (ry * 1.08);
    let inside = base + Vec3::Y * (ry * 0.35);
    for i in 0..6 {
        let n = (i + 1) % 6;
        out.tri_out([ring0[i], ring0[n], ring1[n]], inside, dim * 0.85);
        out.tri_out([ring0[i], ring1[n], ring1[i]], inside, dim * 0.85);
        out.tri_out([ring1[i], ring1[n], crown], inside, dim * 1.06);
    }
}

/// Oriented 3D architectural prism (plinth, pilaster, beam, iron stanchion, conduit).
#[allow(clippy::too_many_arguments)]
fn oriented_box(
    out: &mut Builder,
    center: Vec3,
    fwd: Vec3,
    across: Vec3,
    half_fwd: f32,
    half_across: f32,
    half_y: f32,
    dim: Vec3,
) {
    let f = fwd * half_fwd;
    let a = across * half_across;
    let y = Vec3::Y * half_y;
    let b00 = center - f - a - y;
    let b10 = center - f + a - y;
    let b11 = center + f + a - y;
    let b01 = center + f - a - y;
    let t00 = center - f - a + y;
    let t10 = center - f + a + y;
    let t11 = center + f + a + y;
    let t01 = center + f - a + y;
    for (quad, shade) in [
        ([b00, b10, t10, t00], 1.00),
        ([b10, b11, t11, t10], 0.90),
        ([b11, b01, t01, t11], 0.82),
        ([b01, b00, t00, t01], 0.90),
        ([t00, t10, t11, t01], 1.08),
    ] {
        out.tri_out([quad[0], quad[1], quad[2]], center, dim * shade);
        out.tri_out([quad[0], quad[2], quad[3]], center, dim * shade);
    }
}

/// Octagonal stone column drum or broken pillar stub.
fn column_drum(out: &mut Builder, base: Vec3, radius: f32, height: f32, dim: Vec3) {
    let mut bot = [Vec3::ZERO; 8];
    let mut top = [Vec3::ZERO; 8];
    for i in 0..8 {
        let a = (i as f32 + 0.5) * std::f32::consts::TAU / 8.0;
        let dir = Vec3::new(a.cos(), 0.0, a.sin());
        bot[i] = base + dir * radius;
        top[i] = base + dir * (radius * 0.92) + Vec3::Y * height;
    }
    let cap = base + Vec3::Y * (height * 1.015);
    let inside = base + Vec3::Y * (height * 0.45);
    for i in 0..8 {
        let n = (i + 1) % 8;
        out.tri_out([bot[i], bot[n], top[n]], inside, dim * 0.92);
        out.tri_out([bot[i], top[n], top[i]], inside, dim * 0.92);
        out.tri_out([top[i], top[n], cap], inside, dim * 1.08);
    }
}

/// Three-segment curved gnarled root tendril climbing down a wall onto the floor.
#[allow(clippy::too_many_arguments)]
fn root_tendril(
    out: &mut Builder,
    base: Vec3,
    toward: Vec3,
    across: Vec3,
    height: f32,
    radius: f32,
    seed: u64,
    dim: Vec3,
) {
    let s0 = (rand(seed, 1) - 0.5) * 0.14;
    let s1 = (rand(seed, 2) - 0.5) * 0.16;
    let pts = [
        base + toward * 0.10 + across * s0 + Vec3::Y * height,
        base + toward * 0.07 + across * s1 + Vec3::Y * (height * 0.52),
        base + toward * 0.01 - across * (s0 * 0.5) + Vec3::Y * 0.07,
        base - toward * 0.14 + across * (s1 * 0.8) + Vec3::Y * 0.012,
    ];
    let radii = [radius * 0.65, radius, radius * 1.05, radius * 0.45];
    let mut rings = [[Vec3::ZERO; 5]; 4];
    for seg in 0..4 {
        let dir = if seg == 0 {
            (pts[1] - pts[0]).normalize_or_zero()
        } else if seg == 3 {
            (pts[3] - pts[2]).normalize_or_zero()
        } else {
            (pts[seg + 1] - pts[seg - 1]).normalize_or_zero()
        };
        let (e1, e2) = basis(if dir == Vec3::ZERO { Vec3::Y } else { dir });
        for (k, vertex) in rings[seg].iter_mut().enumerate() {
            let a = k as f32 * std::f32::consts::TAU / 5.0;
            *vertex = pts[seg] + (e1 * a.cos() + e2 * a.sin()) * radii[seg];
        }
    }
    for seg in 0..3 {
        let inside = (pts[seg] + pts[seg + 1]) * 0.5;
        let shade = 0.82 + seg as f32 * 0.08;
        for k in 0..5 {
            let n = (k + 1) % 5;
            out.tri_out(
                [rings[seg][k], rings[seg][n], rings[seg + 1][n]],
                inside,
                dim * shade,
            );
            out.tri_out(
                [rings[seg][k], rings[seg + 1][n], rings[seg + 1][k]],
                inside,
                dim * shade,
            );
        }
    }
}

pub fn rand(key: u64, i: u32) -> f32 {
    let mut h = key ^ u64::from(i).wrapping_mul(0x9e37_79b9_7f4a_7c15);
    h ^= h >> 30;
    h = h.wrapping_mul(0xbf58_476d_1ce4_e5b9);
    h ^= h >> 27;
    h = h.wrapping_mul(0x94d0_49bb_1331_11eb);
    h ^= h >> 31;
    (h >> 40) as f32 / (1u64 << 24) as f32
}

fn hash3(x: i32, y: i32, z: i32, seed: u32) -> u32 {
    let mut h = (x as u32).wrapping_mul(0x8da6_b343)
        ^ (y as u32).wrapping_mul(0xd816_3841)
        ^ (z as u32).wrapping_mul(0xcb1a_b31f)
        ^ seed.wrapping_mul(0x9e37_79b9);
    h ^= h >> 15;
    h = h.wrapping_mul(0x2c1b_3c6d);
    h ^= h >> 12;
    h = h.wrapping_mul(0x297a_2d39);
    h ^ (h >> 15)
}

fn gradient(h: u32) -> Vec3 {
    const G: [Vec3; 12] = [
        Vec3::new(1.0, 1.0, 0.0),
        Vec3::new(-1.0, 1.0, 0.0),
        Vec3::new(1.0, -1.0, 0.0),
        Vec3::new(-1.0, -1.0, 0.0),
        Vec3::new(1.0, 0.0, 1.0),
        Vec3::new(-1.0, 0.0, 1.0),
        Vec3::new(1.0, 0.0, -1.0),
        Vec3::new(-1.0, 0.0, -1.0),
        Vec3::new(0.0, 1.0, 1.0),
        Vec3::new(0.0, -1.0, 1.0),
        Vec3::new(0.0, 1.0, -1.0),
        Vec3::new(0.0, -1.0, -1.0),
    ];
    G[(h % 12) as usize]
}

/// Classic gradient noise, roughly in -1..1.
fn perlin(p: Vec3, seed: u32) -> f32 {
    let i = p.floor();
    let f = p - i;
    let (x, y, z) = (i.x as i32, i.y as i32, i.z as i32);
    let fade = f * f * f * (f * (f * 6.0 - 15.0) + 10.0);
    let corner = |dx: i32, dy: i32, dz: i32| {
        gradient(hash3(x + dx, y + dy, z + dz, seed))
            .dot(f - Vec3::new(dx as f32, dy as f32, dz as f32))
    };
    let lerp = |a: f32, b: f32, t: f32| a + (b - a) * t;
    let x00 = lerp(corner(0, 0, 0), corner(1, 0, 0), fade.x);
    let x10 = lerp(corner(0, 1, 0), corner(1, 1, 0), fade.x);
    let x01 = lerp(corner(0, 0, 1), corner(1, 0, 1), fade.x);
    let x11 = lerp(corner(0, 1, 1), corner(1, 1, 1), fade.x);
    lerp(lerp(x00, x10, fade.y), lerp(x01, x11, fade.y), fade.z)
}

pub(crate) fn fbm(p: Vec3, seed: u32) -> f32 {
    perlin(p, seed) + 0.5 * perlin(p * 2.03 + Vec3::splat(17.1), seed + 1)
}
