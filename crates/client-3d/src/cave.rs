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
mod relief;
#[cfg(test)]
mod tests;
mod uniform;
pub use cutaway::RoofLip;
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
            Self::Packed => 0.35,
            Self::Cut => 0.2,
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
}

impl CaveSurface {
    pub const COUNT: usize = 12;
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
        }
    }

    pub const fn roughness(self) -> f32 {
        match self {
            Self::Sculpted => 0.88,
            Self::Stone => 0.84,
            Self::Wood => 0.68,
            Self::Limestone => 0.52,
            Self::Basalt => 0.94,
            Self::GreyMist => 0.90,
            Self::Ancient => 0.89,
            Self::Threshold => 0.86,
            Self::Ice => 0.24,
            Self::Sandstone => 0.92,
            Self::Granite => 0.84,
            Self::Metal => 0.42,
        }
    }

    /// Shader uniform `CaveParams` for this surface material.
    /// `light.w` encodes the procedural shader mode.
    pub fn cave_params(self) -> CaveParams {
        let mut params = CaveParams::default();
        let (wall_a, wall_b, floor_a, floor_b, moss, accent, mode) = match self {
            Self::Sculpted => (
                params.wall_a,
                params.wall_b,
                params.floor_a,
                params.floor_b,
                params.moss,
                params.accent,
                0.0,
            ),
            Self::Stone => (
                Vec4::new(0.14, 0.15, 0.18, 1.0),
                Vec4::new(0.32, 0.33, 0.37, 1.0),
                Vec4::new(0.12, 0.13, 0.15, 1.0),
                Vec4::new(0.25, 0.26, 0.29, 1.0),
                Vec4::new(0.12, 0.15, 0.12, 0.0),
                Vec4::new(0.44, 0.46, 0.50, 1.0),
                1.0,
            ),
            Self::Wood => (
                Vec4::new(0.14, 0.07, 0.028, 1.0),
                Vec4::new(0.34, 0.19, 0.075, 1.0),
                Vec4::new(0.13, 0.068, 0.026, 1.0),
                Vec4::new(0.30, 0.165, 0.062, 1.0),
                Vec4::new(0.12, 0.07, 0.03, 0.0),
                Vec4::new(0.45, 0.28, 0.12, 1.0),
                2.0,
            ),
            Self::Limestone => (
                Vec4::new(0.26, 0.25, 0.22, 1.0),
                Vec4::new(0.50, 0.46, 0.38, 1.0),
                Vec4::new(0.20, 0.19, 0.16, 1.0),
                Vec4::new(0.37, 0.34, 0.28, 1.0),
                Vec4::new(0.18, 0.24, 0.20, 0.0),
                Vec4::new(0.68, 0.63, 0.52, 1.0),
                3.0,
            ),
            Self::Basalt => (
                Vec4::new(0.045, 0.05, 0.068, 1.0),
                Vec4::new(0.135, 0.138, 0.165, 1.0),
                Vec4::new(0.04, 0.044, 0.058, 1.0),
                Vec4::new(0.12, 0.122, 0.142, 1.0),
                Vec4::new(0.06, 0.06, 0.08, 0.0),
                Vec4::new(0.52, 0.20, 0.075, 1.0),
                4.0,
            ),
            Self::GreyMist => (
                Vec4::new(0.26, 0.28, 0.32, 1.0),
                Vec4::new(0.40, 0.42, 0.46, 1.0),
                Vec4::new(0.22, 0.24, 0.28, 1.0),
                Vec4::new(0.34, 0.36, 0.40, 1.0),
                Vec4::new(0.32, 0.34, 0.38, 0.0),
                Vec4::new(0.56, 0.58, 0.62, 1.0),
                5.0,
            ),
            Self::Ancient => (
                Vec4::new(0.16, 0.12, 0.078, 1.0),
                Vec4::new(0.44, 0.35, 0.23, 1.0),
                Vec4::new(0.15, 0.125, 0.095, 1.0),
                Vec4::new(0.35, 0.29, 0.205, 1.0),
                Vec4::new(0.12, 0.18, 0.13, 0.0),
                Vec4::new(0.54, 0.42, 0.25, 1.0),
                6.0,
            ),
            Self::Threshold => (
                Vec4::new(0.085, 0.082, 0.115, 1.0),
                Vec4::new(0.25, 0.22, 0.24, 1.0),
                Vec4::new(0.075, 0.072, 0.098, 1.0),
                Vec4::new(0.22, 0.195, 0.205, 1.0),
                Vec4::new(0.18, 0.14, 0.26, 0.0),
                Vec4::new(0.62, 0.42, 0.92, 1.0),
                7.0,
            ),
            Self::Ice => (
                Vec4::new(0.07, 0.20, 0.34, 1.0),
                Vec4::new(0.48, 0.72, 0.86, 1.0),
                Vec4::new(0.10, 0.22, 0.34, 1.0),
                Vec4::new(0.52, 0.68, 0.78, 1.0),
                Vec4::new(0.76, 0.86, 0.94, 0.0),
                Vec4::new(0.78, 0.96, 1.0, 1.0),
                8.0,
            ),
            Self::Sandstone => (
                Vec4::new(0.28, 0.11, 0.06, 1.0),
                Vec4::new(0.58, 0.34, 0.17, 1.0),
                Vec4::new(0.24, 0.12, 0.07, 1.0),
                Vec4::new(0.56, 0.39, 0.22, 1.0),
                Vec4::new(0.68, 0.56, 0.38, 0.0),
                Vec4::new(0.42, 0.14, 0.06, 1.0),
                9.0,
            ),
            Self::Granite => (
                Vec4::new(0.13, 0.15, 0.15, 1.0),
                Vec4::new(0.32, 0.34, 0.33, 1.0),
                Vec4::new(0.11, 0.13, 0.12, 1.0),
                Vec4::new(0.28, 0.30, 0.28, 1.0),
                Vec4::new(0.11, 0.28, 0.11, 0.0),
                Vec4::new(0.66, 0.68, 0.64, 1.0),
                10.0,
            ),
            Self::Metal => (
                Vec4::new(0.08, 0.09, 0.11, 1.0),
                Vec4::new(0.24, 0.25, 0.28, 1.0),
                Vec4::new(0.05, 0.06, 0.07, 1.0),
                Vec4::new(0.20, 0.21, 0.23, 1.0),
                Vec4::new(0.16, 0.34, 0.28, 0.0),
                Vec4::new(0.44, 0.18, 0.08, 1.0),
                11.0,
            ),
        };
        params.wall_a = wall_a;
        params.wall_b = wall_b;
        params.floor_a = floor_a;
        params.floor_b = floor_b;
        params.moss = moss;
        params.accent = accent;
        params.light.w = mode;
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

/// Area-level cave rendering style derived from `AtmosphereView`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CaveStyle {
    pub form: CaveForm,
    pub surface: CaveSurface,
    pub tone: CaveTone,
    /// Whether cell-seeded crystal/spire/rubble formations grow on support faces.
    pub formations: bool,
    /// Outward support face normal in Bevy coordinates (`+Y` for standard `[0,0,-1]` gravity).
    pub support_dir: IVec3,
}

impl Default for CaveStyle {
    fn default() -> Self {
        Self {
            form: CaveForm::Sculpted,
            surface: CaveSurface::Sculpted,
            tone: CaveTone::Neutral,
            formations: true,
            support_dir: IVec3::Y,
        }
    }
}

impl CaveStyle {
    pub fn from_atmosphere(atmosphere: Option<&tor_protocol::AtmosphereView>) -> Self {
        let Some(atmo) = atmosphere else {
            return Self::default();
        };
        let form = match atmo.form.as_deref() {
            Some(f) if f.starts_with("shell.coursed") => CaveForm::Coursed,
            Some(f) if f.starts_with("shell.planked") => CaveForm::Planked,
            Some(f) if f.starts_with("shell.cut") => CaveForm::Cut,
            Some(f) if f.starts_with("shell.packed") => CaveForm::Packed,
            _ => CaveForm::Sculpted,
        };
        let surface = if atmo
            .effect
            .as_deref()
            .is_some_and(|e| e.starts_with("effect.haze"))
            || atmo.tone.as_deref() == Some("grey")
        {
            CaveSurface::GreyMist
        } else {
            match atmo.surface.as_deref() {
                Some("stone.ashlar") => CaveSurface::Ancient,
                Some(s) if s.starts_with("stone.ruin_slate") => CaveSurface::Threshold,
                Some(s) if s.starts_with("stone.limestone") => CaveSurface::Limestone,
                Some(s) if s.starts_with("stone.basalt") => CaveSurface::Basalt,
                Some(s) if s.starts_with("stone.sandstone") || s.starts_with("earth.sand") => {
                    CaveSurface::Sandstone
                }
                Some(s) if s.starts_with("stone.granite") => CaveSurface::Granite,
                Some(s) if s.starts_with("ice") => CaveSurface::Ice,
                Some(s) if s.starts_with("metal") => CaveSurface::Metal,
                Some(s) if s.starts_with("wood") => CaveSurface::Wood,
                Some(s) if s.starts_with("stone") && form != CaveForm::Sculpted => {
                    CaveSurface::Stone
                }
                _ => CaveSurface::Sculpted,
            }
        };
        let tone = CaveTone::from_atmosphere(atmo.tone.as_deref(), surface);
        let formations = atmo.decorations.iter().any(|r| {
            matches!(
                r.pattern.as_str(),
                "formation.crystal" | "formation.spire" | "formation.rubble"
            )
        });
        // Convert observer-frame TOR gravity `(x, south, up)` to Bevy support normal `(x, up, south)`.
        let support_dir = match atmo.gravity {
            Some([0, 0, 0]) => IVec3::ZERO,
            Some([gx, gy, gz]) => IVec3::new(-i32::from(gx), -i32::from(gz), -i32::from(gy)),
            None => IVec3::Y,
        };
        Self {
            form,
            surface,
            tone,
            formations,
            support_dir,
        }
    }

    pub fn tint(self) -> Vec3 {
        self.tone.tint()
    }
}

/// Sparse per-cell face flags for procedural relief (`relief.ribs`,
/// `relief.incised`) and flat-cut faces (`shell.cut`), indexed by TOR observer
/// face bit (`0..6`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct FaceStyle {
    pub relief_faces: u8,
    pub incised_faces: u8,
    pub cut_faces: u8,
    marks: [FaceMarks; 6],
}

impl FaceStyle {
    pub fn set_resolved(
        &mut self,
        face: u8,
        resolved: &tor_client_common::atmosphere::ResolvedFace<'_>,
    ) {
        let bit = 1 << face;
        if resolved.form == Some("shell.cut") {
            self.cut_faces |= bit;
        }
        for &mark in &resolved.marks {
            if mark == "relief.ribs" || mark.starts_with("relief.ribs.") {
                self.relief_faces |= bit;
            } else {
                self.marks[usize::from(face)].add(mark);
            }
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
        self.solids = solids;
        self.open = open;
        self.blocked = blocked;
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
        if self.cell_styles.is_empty() {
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
                    if let Some(style) = self.cell_styles.get(&at).filter(|_| self.solid(at)) {
                        amount = amount.min(style.form.displacement());
                    }
                }
            }
        }
        amount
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
        let cells: Vec<(IVec3, Solid)> = self
            .solids
            .iter()
            .filter(|(c, _)| chunk_of(**c) == chunk)
            .map(|(c, s)| (*c, *s))
            .collect();
        let mut builders =
            std::array::from_fn::<Builder, { CaveSurface::COUNT }, _>(|_| Builder::default());
        let mut crystals = [Builder::default(), Builder::default()];
        let mut lights = Vec::new();
        for (cell, solid) in cells {
            let cell_style = self.cell_styles.get(&cell).copied().unwrap_or_default();
            let rock = &mut builders[cell_style.surface.index()];
            let tint = cell_style.tint();
            let appearance = Appearance::terrain(solid.seen, solid.lit);
            let mut cap_edges = Vec::new();
            let level = self.cut_level;
            for d in DIRS {
                let buried = self.solid(cell + d);
                if buried && (d.y != 0 || !level.is_some_and(|y| cell.y >= y)) {
                    continue;
                }
                rock.owner = cutaway::owner(cell, if buried { Some(d) } else { None });
                // A floor is seen from the open square it supports. A known
                // wall also takes that face's chart state where available.
                rock.coverage = self.open.get(&(cell + d)).copied().unwrap_or(appearance);
                let first = rock.positions.len();
                self.face(rock, cell, d, tint, cell_style);
                if level == Some(cell.y) && d.y == 0 {
                    cutaway::slice_edges(
                        &rock.positions[first..],
                        cell.y as f32 - 0.15,
                        &mut cap_edges,
                    );
                }
            }
            rock.coverage = appearance;
            cutaway::cap(rock, cell, &cap_edges);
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
        }
        for (&cell, lip) in self
            .roof_lips
            .iter()
            .filter(|(at, _)| chunk_of(**at) == chunk)
        {
            lip.mesh(cell, &mut builders[lip.surface.index()]);
        }
        let mut finished = builders.map(Builder::finish);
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
        ChunkMeshes {
            rock,
            styled_rock,
            crystals: crystals.map(Builder::finish),
            lights,
        }
    }

    fn face(&mut self, out: &mut Builder, cell: IVec3, d: IVec3, dim: Vec3, style: CaveStyle) {
        let u = if d.y != 0 { IVec3::X } else { IVec3::Y };
        let v = d.cross(u);
        // Lattice units are 1/(2N) of a cell, so cell edges land on integers.
        let s = 2 * N;
        let center = cell * s + d * N;
        let mut grid = [[Vec3::ZERO; (N + 1) as usize]; (N + 1) as usize];
        let mut shade = [[1.0f32; (N + 1) as usize]; (N + 1) as usize];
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
        let has_incised = (face_style.incised_faces & face_bit) != 0;
        let is_cut = (face_style.cut_faces & face_bit) != 0;
        let normal = d.as_vec3();
        let mut form_disp = style.form.displacement();
        if buried {
            let adjacent = self.cell_styles.get(&front).copied().unwrap_or_default();
            form_disp = form_disp.min(adjacent.form.displacement());
        }
        for i in 0..=N {
            for j in 0..=N {
                let lattice = center + u * (2 * i - N) + v * (2 * j - N);
                let flat = lattice.as_vec3() / (2.0 * N as f32);
                let interior = i > 0 && i < N && j > 0 && j < N;
                let amount = if interior || form_disp == 0.0 {
                    form_disp
                } else {
                    self.edge_displacement(cell, lattice, form_disp)
                };
                let mut pos = if amount > 0.0 {
                    let organic = self.displaced(lattice);
                    flat.lerp(organic, amount)
                } else {
                    flat
                };
                let mut extra_shade = 1.0f32;
                if interior {
                    if is_cut {
                        let organic = self.displaced(lattice);
                        pos = flat.lerp(organic, 0.2);
                    } else if has_ribs {
                        let phase = (i as f32 / N as f32) * std::f32::consts::TAU;
                        pos += normal * (0.06 * phase.sin());
                    } else if has_incised {
                        // Crisp recessed floor border inlay (`relief.incised`).
                        pos -= normal * 0.032;
                        extra_shade = 0.78;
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
                shade[i as usize][j as usize] = ((1.0 - 0.42 * occ).max(0.35)) * extra_shade;
            }
        }
        let marks = face_style.marks[usize::from(face)];
        if marks.has_surface_marks() {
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
            marks.mesh(out, &grid, &shade, dim, normal, up_uv, seed, clearance);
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
                    shade[i][j],
                    shade[i + 1][j],
                    shade[i + 1][j + 1],
                    shade[i][j + 1],
                );
                // Opposite normals reverse the face's v axis. Flip the local
                // diagonal on one side to preserve its world-space diagonal.
                if buried && d.x + d.z < 0 {
                    out.tri_shaded([a, b, e], [sa, sb, se], dim);
                    out.tri_shaded([b, c, e], [sb, sc, se], dim);
                } else {
                    out.tri_shaded([a, b, c], [sa, sb, sc], dim);
                    out.tri_shaded([a, c, e], [sa, sc, se], dim);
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
/// so they stay walkable while walls bulge and twist.
fn displacement(p: Vec3) -> Vec3 {
    let low = Vec3::new(fbm(p * 0.85, 11), fbm(p * 0.85, 23), fbm(p * 0.85, 37)) * 0.26;
    let high = Vec3::new(
        perlin(p * 2.7, 41),
        perlin(p * 2.7, 53),
        perlin(p * 2.7, 67),
    ) * 0.075;
    let mut d = low + high;
    let plane = ((p.y - p.y.floor()) - 0.5).abs();
    d.y *= 0.12 + 0.88 * (plane * 4.0).min(1.0);
    d
}

struct Builder {
    coverage: Appearance,
    owner: [f32; 2],
    owners: Vec<[f32; 2]>,
    positions: Vec<[f32; 3]>,
    normals: Vec<[f32; 3]>,
    colors: Vec<[f32; 4]>,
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
        }
    }
}

impl Builder {
    fn tri_shaded(&mut self, p: [Vec3; 3], shade: [f32; 3], dim: Vec3) {
        self.tri_colored(p, shade.map(|value| dim * value));
    }

    fn tri_colored(&mut self, p: [Vec3; 3], tint: [Vec3; 3]) {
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
        if self.positions.is_empty() {
            return None;
        }
        let count = self.positions.len() as u32;
        Some(
            Mesh::new(
                PrimitiveTopology::TriangleList,
                RenderAssetUsages::RENDER_WORLD,
            )
            .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, self.positions)
            .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, self.normals)
            .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, self.colors)
            .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, self.owners)
            .with_inserted_indices(Indices::U32((0..count).collect())),
        )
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
