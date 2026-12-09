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
    asset::weak_handle,
    pbr::{
        ExtendedMaterial, MaterialExtension, MaterialExtensionKey, MaterialExtensionPipeline,
        MeshPipelineKey,
    },
    prelude::*,
    render::{
        mesh::{Indices, MeshVertexBufferLayoutRef, PrimitiveTopology},
        render_asset::RenderAssetUsages,
        render_resource::{
            AsBindGroup, FragmentState, RenderPipelineDescriptor, ShaderDefVal, ShaderRef,
            SpecializedMeshPipelineError,
        },
    },
};
use std::collections::{HashMap, HashSet};

pub const SHADER: Handle<Shader> = weak_handle!("6b0f3c1e-5d7a-4c2b-9f4e-2a8d1c7e9b30");
pub const CHUNK: i32 = 8;
/// Face subdivisions per cell edge.
const N: i32 = 3;

pub type CaveMaterial = ExtendedMaterial<StandardMaterial, CaveExtension>;

#[derive(Asset, AsBindGroup, Reflect, Debug, Clone)]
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
}

mod cutaway;
pub mod mix;
mod relief;
#[cfg(test)]
mod tests;
mod uniform;
pub use cutaway::RoofLip;
pub use mix::{BiomeMix, HeroPair, MixKey, MixStyle};
use relief::FaceMarks;
pub use uniform::CaveParams;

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
            let mut shader_defs = descriptor.vertex.shader_defs.clone();
            shader_defs.push("CAVE_SHADOW_PASS".into());
            descriptor.fragment = Some(FragmentState {
                shader: SHADER,
                shader_defs,
                entry_point: "fragment".into(),
                targets: Vec::new(),
            });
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
}

/// Single data-driven visual definition for a [`CaveSurface`], shared by
/// terrain shading (`cave.wgsl`), inter-biome seam feathering, architectural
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
];

impl CaveSurface {
    pub const COUNT: usize = 18;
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
        let def = self.visual_def();
        let mut params = CaveParams::default();
        params.wall_a = def.wall_a;
        params.wall_b = def.wall_b;
        params.floor_a = def.floor_a;
        params.floor_b = def.floor_b;
        params.moss = def.moss;
        params.accent = def.accent;
        params.light.w = def.shader_mode;
        params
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
    pub relief_faces: u8,
    pub cut_faces: u8,
    marks: [FaceMarks; 6],
    /// Optional per-face biome style overriding the cell's owning style.
    pub face_styles: [Option<CaveStyle>; 6],
}

impl FaceStyle {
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
    /// Per-cell biome style (form, surface, formations, gravity support dir).
    /// Absent cells use `CaveStyle::default()` (sculpted crystal cave).
    pub cell_styles: HashMap<IVec3, CaveStyle>,
    pub face_styles: HashMap<IVec3, FaceStyle>,
    cut_level: Option<i32>,
    pub roof_lips: HashMap<IVec3, RoofLip>,
    /// Solids grouped by chunk coordinate so `build(chunk)` is O(chunk_solids).
    chunk_solids: HashMap<IVec3, Vec<(IVec3, Solid)>>,
    displacement: HashMap<IVec3, Vec3>,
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
        let mut touch = |cell: IVec3| {
            // Faces, occlusion and decoration all look one cell around.
            for dx in -1..=1 {
                for dy in -1..=1 {
                    for dz in -1..=1 {
                        dirty.insert(chunk_of(cell + IVec3::new(dx, dy, dz)));
                    }
                }
            }
        };
        for (cell, solid) in &solids {
            if self.solids.get(cell) != Some(solid) {
                touch(*cell);
            }
        }
        for cell in self.solids.keys() {
            if !solids.contains_key(cell) {
                touch(*cell);
            }
        }
        for (cell, appearance) in &open {
            if self.open.get(cell) != Some(appearance) {
                touch(*cell);
            }
        }
        for cell in self.open.keys() {
            if !open.contains_key(cell) {
                touch(*cell);
            }
        }
        for cell in blocked.symmetric_difference(&self.blocked) {
            touch(*cell);
        }
        let solids_changed = solids.len() != self.solids.len() || !dirty.is_empty();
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

    /// Update per-cell biome styles and sparse per-face relief/cut masks,
    /// returning any additional chunks whose meshes need rebuilding.
    pub fn update_styles(
        &mut self,
        cell_styles: HashMap<IVec3, CaveStyle>,
        face_styles: HashMap<IVec3, FaceStyle>,
    ) -> HashSet<IVec3> {
        let mut dirty = HashSet::new();
        for (cell, st) in &cell_styles {
            if self.cell_styles.get(cell) != Some(st) {
                Self::dirty_shared_edges(&mut dirty, *cell);
            }
        }
        for cell in self.cell_styles.keys() {
            if !cell_styles.contains_key(cell) {
                Self::dirty_shared_edges(&mut dirty, *cell);
            }
        }
        for (cell, fs) in &face_styles {
            if self.face_styles.get(cell) != Some(fs) {
                dirty.insert(chunk_of(*cell));
            }
        }
        for cell in self.face_styles.keys() {
            if !face_styles.contains_key(cell) {
                dirty.insert(chunk_of(*cell));
            }
        }
        self.cell_styles = cell_styles;
        self.face_styles = face_styles;
        dirty
    }

    fn solid(&self, cell: IVec3) -> bool {
        self.solids.contains_key(&cell)
    }

    fn dirty_shared_edges(dirty: &mut HashSet<IVec3>, cell: IVec3) {
        let lo = chunk_of(cell - IVec3::ONE);
        let hi = chunk_of(cell + IVec3::ONE);
        for x in lo.x..=hi.x {
            for y in lo.y..=hi.y {
                for z in lo.z..=hi.z {
                    dirty.insert(IVec3::new(x, y, z));
                }
            }
        }
    }

    /// All solids meeting at this edge/corner use the least displaced form.
    /// A cave against masonry therefore meets the straight mortar line exactly.
    fn edge_displacement(&self, cell: IVec3, lattice: IVec3, mut amount: f32) -> f32 {
        if self.cell_styles.is_empty() && self.face_styles.is_empty() {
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
                        amount = amount.min(style.form.displacement());
                    }
                    if let Some(fs) = self.face_styles.get(&at) {
                        for face_style in fs.face_styles.iter().flatten() {
                            amount = amount.min(face_style.form.displacement());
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
        for x in x0..=x1 {
            for y in y0..=y1 {
                for z in z0..=z1 {
                    let c = IVec3::new(x, y, z);
                    if !self.solid(c) {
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

    /// Smooth lattice-only floor undulation scale in `0.0..=1.0`, pinning
    /// vertical floor displacement to `0.0` at any lattice vertex within 1 cell
    /// of a blocked cell (doors/stairs). Depending solely on `lattice` guarantees
    /// adjacent floor cells share identical heights with zero hairline seams.
    fn floor_undulation_scale(&self, lattice: IVec3) -> f32 {
        if self.blocked.is_empty() {
            return 1.0;
        }
        let p = lattice.as_vec3() / (2.0 * N as f32);
        let cx = p.x.round() as i32;
        let cy = (p.y + 0.5).floor() as i32;
        let cz = p.z.round() as i32;
        let mut min_dist_sq = f32::INFINITY;
        for dx in -2..=2 {
            for dz in -2..=2 {
                let c = IVec3::new(cx + dx, cy, cz + dz);
                if self.blocked.contains(&c) {
                    let d = Vec2::new(p.x - c.x as f32, p.z - c.z as f32).length_squared();
                    min_dist_sq = min_dist_sq.min(d);
                }
            }
        }
        if !min_dist_sq.is_finite() {
            return 1.0;
        }
        // Flat across the blocked cell and its immediate rim (r <= 0.85),
        // smoothly blending to full undulation by r = 1.65.
        let dist = min_dist_sq.sqrt();
        ((dist - 0.85) / 0.80).clamp(0.0, 1.0)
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

    /// Soft per-vertex RGB color feathering toward an adjacent biome's mid-tone
    /// albedo across shared floor and wall seams, reducing harsh value/hue jumps.
    #[allow(clippy::too_many_arguments)]
    fn boundary_vertex_tint(
        &self,
        cell: IVec3,
        d: IVec3,
        u: IVec3,
        v: IVec3,
        lu: f32,
        lv: f32,
        own_surface: CaveSurface,
    ) -> Vec3 {
        let own = own_surface.boundary_albedo().max(Vec3::splat(0.08));
        let mut accum = Vec3::ZERO;
        let mut weight_sum = 0.0f32;
        for (coord, axis) in [(lu, u), (lv, v)] {
            if coord.abs() < 0.05 {
                continue;
            }
            let dir = if coord > 0.0 { axis } else { -axis };
            let nb = cell + dir;
            if self.solid(nb + d) {
                continue;
            }
            let Some(nb_surface) = self.effective_face_surface(nb, d) else {
                continue;
            };
            if nb_surface == own_surface {
                continue;
            }
            // Smooth ramp over the outer half of the cell toward the shared seam.
            let t = ((coord.abs() - 0.20) / 0.80).clamp(0.0, 1.0);
            let w = t * t * (3.0 - 2.0 * t);
            if w > 0.0 {
                let ratio = (nb_surface.boundary_albedo() / own)
                    .clamp(Vec3::splat(0.68), Vec3::splat(1.38));
                accum += Vec3::ONE.lerp(ratio, 0.46 * w) * w;
                weight_sum += w;
            }
        }
        if weight_sum > 0.0 {
            accum / weight_sum
        } else {
            Vec3::ONE
        }
    }

    /// Cosmetic floor height offset at world `(x, z)` above solid cell `floor_cell`,
    /// shared by terrain meshing, actors, and ground items.
    pub fn floor_y_offset(&self, world_x: f32, world_z: f32, floor_cell: IVec3) -> f32 {
        let style = self
            .effective_face_style(floor_cell, IVec3::Y)
            .unwrap_or_default();
        let amount = style.form.displacement();
        if amount <= 0.0 {
            return 0.0;
        }
        let s = 2 * N;
        let lattice = IVec3::new(
            (world_x * s as f32).round() as i32,
            floor_cell.y * s + N,
            (world_z * s as f32).round() as i32,
        );
        let pin = self.floor_undulation_scale(lattice);
        if pin <= 0.0 {
            return 0.0;
        }
        let p = Vec3::new(world_x, floor_cell.y as f32 + 0.5, world_z);
        displacement(p).y * amount * pin
    }

    /// Displacement at a lattice point, identical for every face sharing it.
    fn displaced(&mut self, lattice: IVec3) -> Vec3 {
        let p = lattice.as_vec3() / (2.0 * N as f32);
        let d = *self
            .displacement
            .entry(lattice)
            .or_insert_with(|| displacement(p));
        p + d
    }

    pub fn build(&mut self, chunk: IVec3) -> ChunkMeshes {
        let cells: Vec<(IVec3, Solid)> = self.chunk_solids.get(&chunk).cloned().unwrap_or_default();
        // Fast-path check: if no blocked cell lies within 2 cells of this chunk,
        // `floor_undulation_scale` is guaranteed to be 1.0 everywhere in the chunk.
        let chunk_min = chunk * CHUNK - IVec3::splat(2);
        let chunk_max = (chunk + IVec3::ONE) * CHUNK + IVec3::splat(2);
        let chunk_has_nearby_blocked = !self.blocked.is_empty()
            && self.blocked.iter().any(|b| {
                b.x >= chunk_min.x
                    && b.x <= chunk_max.x
                    && b.y >= chunk_min.y
                    && b.y <= chunk_max.y
                    && b.z >= chunk_min.z
                    && b.z <= chunk_max.z
            });
        let mut builders =
            std::array::from_fn::<Builder, { CaveSurface::COUNT }, _>(|_| Builder::default());
        let mut mixed_builders: HashMap<MixKey, Builder> = HashMap::new();
        let mut crystals = [Builder::default(), Builder::default()];
        let mut lights = Vec::new();
        let mut cap_edges = Vec::new();
        for (cell, solid) in cells {
            let cell_style = self.cell_styles.get(&cell).copied().unwrap_or_default();
            let tint = cell_style.tint();
            let appearance = Appearance::terrain(solid.seen, solid.lit);
            cap_edges.clear();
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
                } else if observed {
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
                    cell,
                    d,
                    effective_style.tint(),
                    effective_style,
                    chunk_has_nearby_blocked,
                );
                if level == Some(cell.y) && d.y == 0 {
                    cutaway::slice_edges(
                        &face_rock.positions[first..],
                        cell.y as f32 - 0.15,
                        &mut cap_edges,
                    );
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
            self.decorate_biome_mix_features(&mut builders, cell, solid, appearance);
            if !cell_style.formations && cell_style.support_dir == IVec3::Y {
                let above = cell + IVec3::Y;
                if let Some(&open) = self
                    .open
                    .get(&above)
                    .filter(|_| !self.solid(above) && !self.blocked.contains(&above))
                {
                    let floor_style = self
                        .effective_face_style(cell, IVec3::Y)
                        .unwrap_or(cell_style);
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
            crystals: crystals.map(Builder::finish),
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
        self.face_with_blocked(out, cell, d, dim, style, has_blocked);
    }

    fn face_with_blocked(
        &mut self,
        out: &mut Builder,
        cell: IVec3,
        d: IVec3,
        dim: Vec3,
        style: CaveStyle,
        chunk_has_nearby_blocked: bool,
    ) {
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
        let is_cut = (face_style.cut_faces & face_bit) != 0;
        let normal = d.as_vec3();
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
                let amount = if interior || form_disp == 0.0 {
                    form_disp
                } else {
                    self.edge_displacement(cell, lattice, form_disp)
                };
                let on_floor_plane = (lattice.y + N).rem_euclid(2 * N) == 0;
                let pin = if on_floor_plane && chunk_has_nearby_blocked {
                    self.floor_undulation_scale(lattice)
                } else {
                    1.0
                };
                let mut pos = if amount > 0.0 {
                    let mut organic = self.displaced(lattice) + self.organic_blend(lattice);
                    // Smoothly pin vertical floor undulation around doors/stairs
                    // using a lattice-only falloff so adjacent cells stay watertight.
                    if pin < 1.0 && on_floor_plane {
                        organic.y = flat.y + (organic.y - flat.y) * pin;
                    }
                    flat.lerp(organic, amount)
                } else {
                    flat + self.architectural_bevel(lattice)
                };
                pos += self.floor_biome_wobble(lattice, pin);
                if interior {
                    if is_cut {
                        let organic = self.displaced(lattice);
                        pos = flat.lerp(organic, 0.2);
                    } else if has_ribs {
                        let phase = (i as f32 / N as f32) * std::f32::consts::TAU;
                        pos += normal * (0.06 * phase.sin());
                    }
                }
                grid[i as usize][j as usize] = pos;
                // Corner occlusion from the cells beside the one in front.
                let lu = (2 * i - N) as f32 / N as f32;
                let lv = (2 * j - N) as f32 / N as f32;
                let su = if lu > 0.0 { u } else { -u };
                let sv = if lv > 0.0 { v } else { -v };
                let (wu, wv) = (lu.abs().powi(2), lv.abs().powi(2));
                let occ = f32::from(u8::from(self.solid(front + su))) * wu
                    + f32::from(u8::from(self.solid(front + sv))) * wv
                    + f32::from(u8::from(self.solid(front + su + sv))) * wu * wv * 0.6;
                shade[i as usize][j as usize] = (1.0 - 0.42 * occ).max(0.35);
                if !buried {
                    edge_tint[i as usize][j as usize] =
                        self.boundary_vertex_tint(cell, d, u, v, lu, lv, style.surface);
                }
            }
        }
        let marks = face_style.marks[usize::from(face)];
        if marks.has_surface_marks() && self.open.contains_key(&front) {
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
                out, &grid, &shade, &edge_tint, dim, normal, up_uv, seed, clearance,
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
        &mut self,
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
                    let slab_count = if rand(seed, 5) < 0.65 { 2u32 } else { 1u32 };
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
                    let chip_count = if rand(seed, 55) < 0.55 { 2u32 } else { 1u32 };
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
                let Some(nb_wall_surf) = self.effective_face_surface(nb, d) else {
                    continue;
                };
                if nb_wall_surf == own_wall_surf || self.shares_smooth_mix_gradient(cell, nb, d) {
                    continue;
                }
                let rock = &mut builders[own_wall_surf.index()];
                rock.coverage = cov;
                rock.owner = cutaway::owner(cell, None);
                let across = tangent * side_sign as f32;
                let seam_base = cell.as_vec3() + normal * 0.5 + across * 0.5;
                let seed = solid
                    .key
                    .wrapping_add(((d_idx as u64) * 3 + (side_sign + 2) as u64) * 0x517c_c1b7);
                for k in 0..3u32 {
                    let y_off = -0.32 + k as f32 * 0.32 + (rand(seed, 10 + k) - 0.5) * 0.06;
                    let half_y = 0.105 + rand(seed, 20 + k) * 0.035;
                    let y_world = seam_base.y + y_off;
                    if cut_y.is_some_and(|cy| y_world + half_y > cy - 0.04) {
                        continue;
                    }
                    let parity = ((cell.x + cell.z + k as i32) & 1) == 0;
                    let reach = if parity { 0.12 } else { 0.03 };
                    let half_a = if parity { 0.15 } else { 0.10 };
                    let half_n = if own_wall_surf.is_organic_rock() {
                        0.08 + rand(seed, 30 + k) * 0.045
                    } else {
                        0.065 + rand(seed, 30 + k) * 0.025
                    };
                    let center = Vec3::new(seam_base.x, y_world, seam_base.z)
                        + across * reach
                        + normal * (half_n * 0.40);
                    wall_quoin(
                        rock, center, normal, across, half_n, half_a, half_y, wall_dim,
                    );
                }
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
            let cluster_count = if cell_roll < 0.22 * strength {
                2u32
            } else {
                1u32
            };

            match key.hero {
                HeroPair::StoneEarth | HeroPair::SewerEarth => {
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
                HeroPair::BasaltIce | HeroPair::MetalIce | HeroPair::ObsidianIce => {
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
                HeroPair::WoodEarth => {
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
                HeroPair::LimestoneBasalt | HeroPair::FungalStone => {
                    // Jagged dark basalt dike fins or luminous fungal shelf outcrops protruding from walls.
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
                        if key.hero == HeroPair::FungalStone {
                            // Wide thin bioluminescent shelf-fungus cap jutting horizontally.
                            wall_quoin(
                                rock,
                                base + normal * (depth * 0.6),
                                normal,
                                tangent,
                                depth * 1.1,
                                width * 1.4,
                                0.026,
                                dim * 1.12,
                            );
                        } else {
                            frost_wedge(
                                rock,
                                base,
                                normal,
                                tangent,
                                depth,
                                width,
                                len_y,
                                dim * 0.90,
                            );
                        }
                    }
                }
                HeroPair::SewerStone => {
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
                        let floor_roll = rand(seed, 5);
                        if floor_roll > 0.55 * strength + 0.12 {
                            return;
                        }
                        let is_cluster = floor_roll < 0.22 * strength;
                        let floor_y = cell.y as f32 + 0.5;
                        match key.hero {
                            HeroPair::StoneEarth
                            | HeroPair::AncientSand
                            | HeroPair::SewerEarth
                            | HeroPair::SewerStone => {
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
                            HeroPair::LimestoneBasalt | HeroPair::FungalStone => {
                                // Jagged dark volcanic basalt rock clusters or luminous fungal mounds.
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
                            HeroPair::None => {
                                let rock = &mut builders[base_surf.index()];
                                rock.coverage = open_cov;
                                rock.owner = cutaway::owner(cell, None);
                                let ox = (rand(seed, 121) - 0.5) * 0.64;
                                let oz = (rand(seed, 122) - 0.5) * 0.64;
                                let mut pos =
                                    Vec3::new(cell.x as f32 + ox, floor_y, cell.z as f32 + oz);
                                pos.y += self.floor_y_offset(pos.x, pos.z, cell);
                                pebble(
                                    rock,
                                    pos,
                                    0.030 + rand(seed, 123) * 0.028,
                                    seed.wrapping_add(300),
                                    dim * 0.92,
                                );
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
        let narrow_corridor = self.solid(cell + IVec3::Y - side);
        let roll = rand(solid.key, 401);
        let floor_at = |pos: Vec3| -> Vec3 {
            Vec3::new(
                pos.x,
                cell.y as f32 + 0.5 + self.floor_y_offset(pos.x, pos.z, cell),
                pos.z,
            )
        };

        // 1. Primary biome-tailored 3D wall-foot feature (suppressed in 1-cell throats).
        if !narrow_corridor && roll < 0.62 {
            let along = (rand(solid.key, 450) - 0.5) * 0.44;
            let anchor = floor_at(top + toward * 0.36 + across * along);
            match (style.surface, style.form) {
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
                        rock.owner = cutaway::owner(cell + side, None);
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

        // 1b. Rare (~4.5%) signature focal details per biome along open room walls.
        let rare_roll = rand(solid.key, 955);
        if rare_roll < 0.045 && !self.solid(cell + IVec3::Y - side) {
            let max_h = self
                .cut_level
                .filter(|&lvl| cell.y + 1 >= lvl)
                .map_or(0.72, |lvl| ((lvl as f32 - 0.15) - top.y - 0.04).max(0.18));
            let rare_along = (rand(solid.key, 956) - 0.5) * 0.44;
            let focal_at = floor_at(top + toward * 0.41 + across * (rare_along * 0.25));
            match style.surface {
                CaveSurface::Stone
                | CaveSurface::Ancient
                | CaveSurface::Catacomb
                | CaveSurface::Threshold => {
                    // Rare: stepped carved shrine / relic plinth with crowning capstone.
                    oriented_box(
                        rock,
                        focal_at + Vec3::Y * 0.05,
                        toward,
                        across,
                        0.10,
                        0.22,
                        0.05,
                        dim * 0.88,
                    );
                    oriented_box(
                        rock,
                        focal_at + Vec3::Y * 0.17,
                        toward,
                        across,
                        0.075,
                        0.15,
                        0.08,
                        dim * 0.96,
                    );
                    oriented_box(
                        rock,
                        focal_at + Vec3::Y * 0.27,
                        toward,
                        across,
                        0.095,
                        0.19,
                        0.028,
                        dim * 1.08,
                    );
                }
                CaveSurface::Ice => {
                    // Rare: twin crystalline glacial spire shards.
                    frost_wedge(
                        rock,
                        focal_at + Vec3::Y * 0.22,
                        -toward,
                        across,
                        0.08,
                        0.095,
                        0.42f32.min(max_h),
                        dim * 1.12,
                    );
                    frost_wedge(
                        rock,
                        focal_at + across * 0.11 + Vec3::Y * 0.15,
                        -toward,
                        across,
                        0.06,
                        0.07,
                        0.28f32.min(max_h),
                        dim * 1.04,
                    );
                }
                CaveSurface::Metal => {
                    // Rare: heavy riveted furnace grate buttress.
                    oriented_box(
                        rock,
                        focal_at + Vec3::Y * 0.18,
                        toward,
                        across,
                        0.06,
                        0.24,
                        0.18,
                        dim * 0.72,
                    );
                    for bar in -1i32..=1 {
                        oriented_box(
                            rock,
                            focal_at + Vec3::Y * 0.18 - toward * 0.035
                                + across * (bar as f32 * 0.07),
                            toward,
                            across,
                            0.018,
                            0.016,
                            0.15,
                            dim * 1.15,
                        );
                    }
                }
                CaveSurface::MineRock | CaveSurface::Wood => {
                    // Rare: stacked timber shoring crib.
                    for tier in 0..3u32 {
                        oriented_box(
                            rock,
                            focal_at + Vec3::Y * (0.035 + tier as f32 * 0.072),
                            toward,
                            across,
                            0.065,
                            0.22 - tier as f32 * 0.025,
                            0.032,
                            dim * (0.82 + tier as f32 * 0.06),
                        );
                    }
                }
                CaveSurface::Basalt
                | CaveSurface::Limestone
                | CaveSurface::Sandstone
                | CaveSurface::Granite
                | CaveSurface::Earth => {
                    // Rare: prominent sculpted stalagmite/spire cluster.
                    let h = (0.36 + rand(solid.key, 960) * 0.24).min(max_h);
                    stalagmite(
                        rock,
                        focal_at - Vec3::Y * 0.02,
                        h,
                        0.11,
                        solid.key.wrapping_add(970),
                        dim * 0.96,
                    );
                }
                _ => {}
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
    d.y *= 0.32 + 0.68 * (plane * 4.0).min(1.0);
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
        let count = self.positions.len() as u32;
        let mut mesh = Mesh::new(
            PrimitiveTopology::TriangleList,
            RenderAssetUsages::RENDER_WORLD,
        )
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, self.positions)
        .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, self.normals)
        .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, self.colors)
        .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, self.owners)
        .with_inserted_indices(Indices::U32((0..count).collect()));
        // Always emit ATTRIBUTE_UV_1 so unmixed and mixed cave meshes share one
        // GPU pipeline layout (avoiding a duplicate full cave.wgsl compile).
        let mix_uvs = if self.track_mix_uv && !self.mix_uvs.is_empty() {
            self.mix_uvs
        } else {
            vec![[0.0f32, 0.5]; count as usize]
        };
        mesh.insert_attribute(Mesh::ATTRIBUTE_UV_1, mix_uvs);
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
        for k in 0..5 {
            let a = k as f32 * std::f32::consts::TAU / 5.0;
            rings[seg][k] = pts[seg] + (e1 * a.cos() + e2 * a.sin()) * radii[seg];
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

fn fbm(p: Vec3, seed: u32) -> f32 {
    perlin(p, seed) + 0.5 * perlin(p * 2.03 + Vec3::splat(17.1), seed + 1)
}
