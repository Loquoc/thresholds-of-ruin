//! Hand-carved props in the cave's style: chunky faceted forms in a small
//! shared palette of wood, leather, cloth, bone, iron, steel, bronze and gold.
//! Only magical or valuable things carry a glowing accent, in the same teal,
//! violet and amber as the cave's crystals, so every prop belongs to one world.
//!
//! Models are built from code at first use and cached by recipe. Each part
//! owns a mesh, a material and its attachment data.
use bevy::{
    camera::primitives::{Aabb, MeshAabb},
    math::Affine3A,
    mesh::{
        skinning::{SkinnedMesh, SkinnedMeshInverseBindposes},
        Indices, VertexAttributeValues,
    },
    platform::collections::HashMap as MeshMap,
    prelude::*,
};
use std::{
    collections::HashMap,
    f32::consts::TAU,
    sync::{Arc, Mutex},
};

#[path = "props_architecture.rs"]
pub(crate) mod architecture;
#[cfg(test)]
#[path = "props_art_tests.rs"]
mod art_contract_tests;
#[path = "props_item_surfaces.rs"]
mod item_surfaces;
#[path = "props_rogue_supplies.rs"]
mod rogue_supplies;
use tor_client_3d_model::ItemSurface;
mod finish;
#[path = "props_rogue_weapons.rs"]
mod rogue_weapons;
pub(crate) use finish::Finish;
mod contact_shade;
mod shield;
mod tube_path;
mod wearables;

// The shared palette.
const WOOD: Vec3 = Vec3::new(0.45, 0.29, 0.16);
const WOOD_DARK: Vec3 = Vec3::new(0.27, 0.16, 0.09);
const LEATHER: Vec3 = Vec3::new(0.34, 0.2, 0.12);
const CLOTH: Vec3 = Vec3::new(0.86, 0.82, 0.72);
const LINEN: Vec3 = Vec3::new(0.7, 0.6, 0.44);
const TWINE: Vec3 = Vec3::new(0.5, 0.4, 0.26);
const BONE: Vec3 = Vec3::new(0.86, 0.82, 0.7);
const IRON: Vec3 = Vec3::new(0.42, 0.43, 0.47);
const STEEL: Vec3 = Vec3::new(0.72, 0.74, 0.78);
const BRONZE: Vec3 = Vec3::new(0.74, 0.5, 0.26);
const GOLD: Vec3 = Vec3::new(0.95, 0.74, 0.32);
const STONE: Vec3 = Vec3::new(0.47, 0.45, 0.5);
const STONE_DARK: Vec3 = Vec3::new(0.32, 0.3, 0.35);

/// The glowing accent colours, shared with the cave's crystals.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Accent {
    Teal,
    Violet,
    Amber,
    Ember,
    White,
    Abyss,
    Gold,
    Danger,
    Travel,
}

impl Accent {
    fn colors(self) -> (Color, LinearRgba) {
        match self {
            Accent::Teal => (
                Color::srgb(0.35, 0.95, 0.85),
                LinearRgba::rgb(0.4, 2.4, 2.0),
            ),
            Accent::Violet => (Color::srgb(0.75, 0.5, 1.0), LinearRgba::rgb(1.6, 0.7, 2.8)),
            Accent::Amber => (
                Color::srgb(1.0, 0.75, 0.35),
                LinearRgba::rgb(2.8, 1.6, 0.45),
            ),
            Accent::Ember => (Color::srgb(1.0, 0.5, 0.15), LinearRgba::rgb(3.0, 1.0, 0.18)),
            Accent::White => (Color::WHITE, LinearRgba::rgb(3.0, 2.8, 2.4)),
            Accent::Abyss => (Color::srgb(0.3, 0.5, 1.0), LinearRgba::rgb(0.4, 0.9, 2.6)),
            Accent::Gold => (Color::srgb(1.0, 0.8, 0.4), LinearRgba::rgb(2.2, 1.5, 0.5)),
            Accent::Danger => (
                Color::srgb(1.0, 0.3, 0.25),
                LinearRgba::rgb(2.6, 0.35, 0.25),
            ),
            Accent::Travel => (Color::srgb(0.4, 0.9, 1.0), LinearRgba::rgb(0.5, 1.8, 2.4)),
        }
    }

    pub fn light(self) -> Color {
        self.colors().0
    }
}

/// Surface families shared by props and the entire creature cast.
/// Keep broad diffuse colour on cloth, hide and feathers; reserve the tighter
/// highlights for leather and metal so material reads survive gameplay distance.
#[derive(Clone)]
pub struct PropMaterials {
    matte: Handle<StandardMaterial>,
    /// Leather and other surfaces with a soft sheen.
    satin: Handle<StandardMaterial>,
    metal: Handle<StandardMaterial>,
    /// Organic skin and hide.
    skin: Handle<StandardMaterial>,
    /// Wood shafts, handles, staves, and chests.
    wood: Handle<StandardMaterial>,
    /// Insectoid/reptilian carapace and scales.
    chitin: Handle<StandardMaterial>,
    /// Polished steel blades and bright armor.
    steel: Handle<StandardMaterial>,
    /// Gold, brass, and gilded fittings.
    gold: Handle<StandardMaterial>,
    /// Carved stone and bone.
    stone: Handle<StandardMaterial>,
    /// Potion flasks and crystal/glass.
    glass: Handle<StandardMaterial>,
    /// Translucent spectral surfaces, faintly lit from within.
    ghost: Handle<StandardMaterial>,
    /// Sheer fabric: chiffon, gauze and veils, seen through from both sides.
    sheer: Handle<StandardMaterial>,
    /// Every opaque surface above at once, for meshes that say which they mean.
    joined: Handle<StandardMaterial>,
    glow: HashMap<Accent, Handle<StandardMaterial>>,
    /// The same accents nearly put out, for the glow on the dead.
    dim: HashMap<Accent, Handle<StandardMaterial>>,
}

impl PropMaterials {
    /// The polished metal every model's armour and fittings share.
    #[cfg(test)]
    pub fn metal(&self) -> &Handle<StandardMaterial> {
        &self.metal
    }

    /// The gold that jewellery and regalia fittings share.
    #[cfg(test)]
    pub fn gold(&self) -> &Handle<StandardMaterial> {
        &self.gold
    }

    pub fn new(materials: &mut Assets<StandardMaterial>) -> Self {
        let glow = [
            Accent::Teal,
            Accent::Violet,
            Accent::Amber,
            Accent::Ember,
            Accent::White,
            Accent::Abyss,
            Accent::Gold,
            Accent::Danger,
            Accent::Travel,
        ]
        .into_iter()
        .map(|accent| {
            let (base, emissive) = accent.colors();
            let material = materials.add(StandardMaterial {
                base_color: base,
                emissive,
                perceptual_roughness: 0.25,
                ..default()
            });
            (accent, material)
        })
        .collect::<HashMap<_, _>>();
        let dim = glow
            .keys()
            .map(|&accent| {
                let (base, emissive) = accent.colors();
                let material = materials.add(StandardMaterial {
                    base_color: base.darker(0.45),
                    emissive: emissive * 0.05,
                    perceptual_roughness: 0.6,
                    ..default()
                });
                (accent, material)
            })
            .collect();
        Self {
            matte: materials.add(crate::surface::SurfaceRecipe::WOOL.to_standard_material()),
            satin: materials.add(crate::surface::SurfaceRecipe::LEATHER.to_standard_material()),
            metal: materials.add(crate::surface::SurfaceRecipe::FORGED_IRON.to_standard_material()),
            skin: materials.add(crate::surface::SurfaceRecipe::SKIN.to_standard_material()),
            wood: materials.add(crate::surface::SurfaceRecipe::WOOD.to_standard_material()),
            chitin: materials.add(crate::surface::SurfaceRecipe::CHITIN.to_standard_material()),
            steel: materials
                .add(crate::surface::SurfaceRecipe::POLISHED_STEEL.to_standard_material()),
            gold: materials.add(crate::surface::SurfaceRecipe::GOLD.to_standard_material()),
            stone: materials.add(crate::surface::SurfaceRecipe::STONE.to_standard_material()),
            glass: materials.add(crate::surface::SurfaceRecipe::GLASS.to_standard_material()),
            ghost: materials.add(crate::surface::SurfaceRecipe::SPECTRAL.to_standard_material()),
            sheer: materials.add(crate::surface::SurfaceRecipe::SHEER.to_standard_material()),
            joined: materials.add(crate::surface::SurfaceRecipe::WOOL.to_standard_material()),
            glow,
            dim,
        }
    }

    /// The put-out version of a glowing material, if it is one.
    pub fn dim(&self, material: &Handle<StandardMaterial>) -> Option<Handle<StandardMaterial>> {
        let accent = self.glow.iter().find(|(_, h)| *h == material)?.0;
        Some(self.dim[accent].clone())
    }

    /// The lit version of a put-out material, if it is one.
    pub fn undim(&self, material: &Handle<StandardMaterial>) -> Option<Handle<StandardMaterial>> {
        let accent = self.dim.iter().find(|(_, h)| *h == material)?.0;
        Some(self.glow[accent].clone())
    }

    pub fn glow(&self, accent: Accent) -> Handle<StandardMaterial> {
        self.glow[&accent].clone()
    }

    /// The material of a figure whose limbs share one mesh.
    pub(crate) fn joined(&self) -> &Handle<StandardMaterial> {
        &self.joined
    }

    /// The shared handles and recipes used by procedural creature and prop meshes.
    pub(crate) fn model_surfaces(
        &self,
    ) -> [(&Handle<StandardMaterial>, crate::surface::SurfaceRecipe); crate::surface::SURFACES]
    {
        use crate::surface::SurfaceRecipe;
        [
            (&self.matte, SurfaceRecipe::WOOL),
            (&self.satin, SurfaceRecipe::LEATHER),
            (&self.metal, SurfaceRecipe::FORGED_IRON),
            (&self.skin, SurfaceRecipe::SKIN),
            (&self.wood, SurfaceRecipe::WOOD),
            (&self.chitin, SurfaceRecipe::CHITIN),
            (&self.steel, SurfaceRecipe::POLISHED_STEEL),
            (&self.gold, SurfaceRecipe::GOLD),
            (&self.stone, SurfaceRecipe::STONE),
            (&self.glass, SurfaceRecipe::GLASS),
            (&self.ghost, SurfaceRecipe::SPECTRAL),
            (&self.sheer, SurfaceRecipe::SHEER),
        ]
    }

    /// The leather and sheened cloth material.
    #[cfg(test)]
    pub fn satin(&self) -> Handle<StandardMaterial> {
        self.satin.clone()
    }

    /// The translucent material spectral bodies are drawn with.
    #[cfg(test)]
    pub fn ghost(&self) -> Handle<StandardMaterial> {
        self.ghost.clone()
    }
}

/// Fixed terrain models that can be drawn from the player's map memory.
pub(super) enum TerrainProp {
    Object(Kind),
    DoorFrame(crate::cave::CaveSurface),
    DoorLeaf(crate::cave::CaveSurface),
    SecretDoorFrame(crate::cave::CaveSurface),
    SecretDoorLeaf(crate::cave::CaveSurface),
    StairsUp(crate::cave::CaveSurface),
    StairsDown(crate::cave::CaveSurface),
    Trap(Option<tor_protocol::TrapFamily>, crate::cave::CaveSurface),
}

/// Cached geometry shared by live actors and review scenes.
#[derive(Clone, Default)]
pub struct Model {
    pub parts: Vec<ModelPart>,
    /// Rest centre, give and facing for each soft joint.
    pub soft: Vec<(Vec3, f32, f32)>,
    /// Actual surface extrema for contact-aware articulated parts.
    pub(crate) ground_support: Option<Arc<[Vec3]>>,
}

/// Keep attachment data with its mesh. After render extraction the CPU
/// vertices can disappear, but another wearer can still attach this part.
#[derive(Clone)]
pub struct ModelPart {
    pub mesh: Handle<Mesh>,
    pub material: Handle<StandardMaterial>,
    pub bounds: Option<Aabb>,
    pub skinned: bool,
}

impl ModelPart {
    fn bundle(&self, scale: Vec3) -> impl Bundle {
        (
            Mesh3d(self.mesh.clone()),
            MeshMaterial3d(self.material.clone()),
            Transform::from_scale(scale),
        )
    }
}

/// A soft region of a model: flesh that lags and settles as its frame
/// moves. The bone rests at the region's centre; its offset is the give.
#[derive(Component, Clone, Copy, Debug)]
pub(crate) struct SoftBone {
    pub rest: Vec3,
    /// How readily the region gives, 0 holding it rigid.
    pub give: f32,
    /// How much it rises and falls with her breath: a chest does, a seat not.
    pub breath: f32,
    pub offset: Vec3,
    pub velocity: Vec3,
    pub history: Option<SoftSample>,
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct SoftSample {
    pub position: Vec3,
    pub velocity: Vec3,
    /// Zero until two consecutive positions supply a velocity.
    pub interval: f32,
}

/// A soft mass of a model: flesh attached on one side, free on the other.
#[derive(Clone, Copy, Debug)]
pub(crate) struct SoftRegion {
    pub center: Vec3,
    pub radii: Vec3,
    /// Which way along z it faces: 1 forward (a chest), -1 back (a seat).
    /// Its attachment lies on the far side.
    pub facing: f32,
    /// How readily it gives, 0 holding it rigid.
    pub give: f32,
}

/// Bind each vertex partly to the soft regions it lies in: fully at a
/// region's heart, fading to the rigid frame before its attachment, so the
/// region moves without opening a seam.
fn skin(mesh: &mut Mesh, soft: &[SoftRegion]) -> bool {
    let Some(VertexAttributeValues::Float32x3(positions)) =
        mesh.attribute(Mesh::ATTRIBUTE_POSITION)
    else {
        return false;
    };
    // Many material slots miss the soft volumes entirely. Allocate joint
    // attributes only once a vertex is actually influenced.
    let mut weights = Vec::new();
    for (vertex, &p) in positions.iter().enumerate() {
        let p = Vec3::from(p);
        let mut w = [0.0f32; 4];
        for (k, region) in soft.iter().take(3).enumerate() {
            let (center, radii) = (region.center, region.radii);
            let q = (p - center) / (radii * Vec3::new(1.4, 1.5, 1.7));
            let inside = (1.0 - q.length_squared()).max(0.0);
            // The side it is attached by stays with the frame.
            let out = (p.z - center.z) * region.facing;
            let free = ((out + 1.2 * radii.z) / (0.9 * radii.z)).clamp(0.0, 1.0);
            w[k + 1] = inside * inside * free;
        }
        let soft_total: f32 = w[1..].iter().sum();
        if weights.is_empty() {
            if soft_total == 0.0 {
                continue;
            }
            weights.reserve_exact(positions.len());
            weights.resize(vertex, [1., 0., 0., 0.]);
        }
        if soft_total > 1.0 {
            for v in &mut w[1..] {
                *v /= soft_total;
            }
        }
        w[0] = 1.0 - w[1..].iter().sum::<f32>();
        weights.push(w);
    }
    if weights.is_empty() {
        return false;
    }
    mesh.insert_attribute(
        Mesh::ATTRIBUTE_JOINT_INDEX,
        VertexAttributeValues::Uint16x4(vec![[0, 1, 2, 3]; weights.len()]),
    );
    mesh.insert_attribute(Mesh::ATTRIBUTE_JOINT_WEIGHT, weights);
    true
}

impl Model {
    #[cfg(test)]
    pub(crate) fn rigid_for_test(meshes: Vec<(Handle<Mesh>, Handle<StandardMaterial>)>) -> Self {
        Self {
            parts: meshes
                .into_iter()
                .map(|(mesh, material)| ModelPart {
                    mesh,
                    material,
                    bounds: None,
                    skinned: false,
                })
                .collect(),
            soft: Vec::new(),
            ground_support: None,
        }
    }

    fn payload_bytes(&self, meshes: &Assets<Mesh>) -> usize {
        self.parts
            .iter()
            .map(|part| {
                let mesh = meshes.get(&part.mesh).expect("new model mesh");
                mesh.get_vertex_buffer_size() + mesh.get_index_buffer_bytes().map_or(0, <[u8]>::len)
            })
            .sum::<usize>()
            + self
                .ground_support
                .as_ref()
                .map_or(0, |points| points.len() * std::mem::size_of::<Vec3>())
    }

    /// Spawn the model's meshes as children of an entity.
    pub fn attach(&self, parent: &mut ChildSpawnerCommands) {
        self.attach_scaled(parent, Vec3::ONE);
    }

    /// Spawn a model with soft regions under `parent`: a rigid frame at the
    /// mesh proportions, a bone per region beneath it, and the meshes skinned
    /// to them. Returns the bones.
    pub(crate) fn attach_soft(
        &self,
        commands: &mut Commands,
        parent: Entity,
        scale: Vec3,
    ) -> Vec<Entity> {
        let frame = commands.spawn(Transform::from_scale(scale)).id();
        commands.entity(parent).add_child(frame);
        let bones: Vec<Entity> = self
            .soft
            .iter()
            .map(|&(rest, give, facing)| {
                let bone = commands
                    .spawn((
                        Transform::from_translation(rest),
                        SoftBone {
                            rest,
                            give,
                            breath: facing.max(0.0),
                            offset: Vec3::ZERO,
                            velocity: Vec3::ZERO,
                            history: None,
                        },
                    ))
                    .id();
                commands.entity(frame).add_child(bone);
                bone
            })
            .collect();
        // Unused joint slots bind to the frame with no weight.
        let mut joints = vec![frame];
        joints.extend(&bones);
        let mut inverse = vec![Mat4::IDENTITY];
        inverse.extend(
            self.soft
                .iter()
                .map(|&(rest, ..)| Mat4::from_translation(-rest)),
        );
        while joints.len() < 4 {
            joints.push(frame);
            inverse.push(Mat4::IDENTITY);
        }
        let mut skinned = Vec::new();
        for part in &self.parts {
            let mut entity = commands.spawn(part.bundle(scale));
            if let Some(bounds) = part.bounds {
                entity.insert(bounds);
            }
            let id = entity.id();
            commands.entity(parent).add_child(id);
            if part.skinned {
                skinned.push(id);
            }
        }
        commands.queue(move |world: &mut World| {
            let inverse_bindposes = world
                .get_resource_or_init::<Assets<SkinnedMeshInverseBindposes>>()
                .add(SkinnedMeshInverseBindposes::from(inverse));
            for e in skinned {
                if let Ok(mut e) = world.get_entity_mut(e) {
                    e.insert(SkinnedMesh {
                        inverse_bindposes: inverse_bindposes.clone(),
                        joints: joints.clone(),
                    });
                }
            }
        });
        bones
    }

    /// Art-directed mesh proportions without changing the rig's joint lengths.
    pub(crate) fn attach_scaled(&self, parent: &mut ChildSpawnerCommands, scale: Vec3) {
        for part in &self.parts {
            let mut entity = parent.spawn(part.bundle(scale));
            if let Some(bounds) = part.bounds {
                entity.insert(bounds);
            }
        }
    }
}

/// Sample the support function at the face, edge and corner directions
/// of a subdivided cube. Keep the real vertices, not empty box corners.
/// Contact can then query any posed normal without retaining a source mesh.
fn surface_extrema(points: impl Iterator<Item = Vec3>) -> Arc<[Vec3]> {
    let mut directions = Vec::with_capacity(98);
    for x in -2i32..=2 {
        for y in -2i32..=2 {
            for z in -2i32..=2 {
                if x.abs().max(y.abs()).max(z.abs()) == 2 {
                    directions.push((
                        Vec3::new(x as f32, y as f32, z as f32),
                        f32::NEG_INFINITY,
                        Vec3::ZERO,
                    ));
                }
            }
        }
    }
    for point in points {
        for (direction, best, vertex) in &mut directions {
            let support = point.dot(*direction);
            if support > *best {
                *best = support;
                *vertex = point;
            }
        }
    }
    let mut samples = Vec::with_capacity(directions.len());
    for (_, best, point) in directions {
        if best.is_finite() && !samples.contains(&point) {
            samples.push(point);
        }
    }
    samples.into()
}

/// A model under construction.
#[derive(Default)]
pub(crate) struct Parts {
    pub matte: Builder,
    pub satin: Builder,
    pub metal: Builder,
    pub skin: Builder,
    pub wood: Builder,
    pub chitin: Builder,
    pub steel: Builder,
    pub gold: Builder,
    pub stone: Builder,
    pub glass: Builder,
    pub glow: Builder,
    /// Seen through: drawn with the translucent spectral material.
    pub ghost: Builder,
    /// Sheer fabric, seen through from both sides.
    pub sheer: Builder,
    pub accent: Option<Accent>,
    /// Soft regions shared by the parts they influence.
    pub soft: Vec<SoftRegion>,
    /// Retain compact actual support samples only for contact-aware parts.
    pub(crate) study_ground_support: bool,
}

/// Visit the vertices of a triangle clipped to an axial strip. Linear
/// support extrema in the strip occur at these retained vertices or at
/// edge/plane crossings, not merely at the original triangle vertices.
pub(crate) fn for_each_strip_vertex(
    triangle: [Vec3; 3],
    coordinate: impl Fn(Vec3) -> f32,
    low: f32,
    high: f32,
    mut visit: impl FnMut(Vec3),
) {
    let coordinates = triangle.map(&coordinate);
    for i in 0..3 {
        let a = triangle[i];
        let b = triangle[(i + 1) % 3];
        let ca = coordinates[i];
        let cb = coordinates[(i + 1) % 3];
        if (low..=high).contains(&ca) {
            visit(a);
        }
        for plane in [low, high] {
            if (ca < plane && cb > plane) || (ca > plane && cb < plane) {
                visit(a.lerp(b, (plane - ca) / (cb - ca)));
            }
        }
    }
}

impl Parts {
    #[cfg(test)]
    pub(crate) fn finish(self, meshes: &mut Assets<Mesh>, materials: &PropMaterials) -> Model {
        self.finish_prepared(meshes, materials, |_| {})
    }

    fn finish_prepared(
        mut self,
        meshes: &mut Assets<Mesh>,
        materials: &PropMaterials,
        prepare_mesh: impl Fn(&mut Mesh),
    ) -> Model {
        self.shade_contacts();
        let mut model = Model::default();
        let soft = self.soft;
        model.soft = soft
            .iter()
            .take(3)
            .map(|r| (r.center, r.give, r.facing))
            .collect();
        let mut add = |mesh: Option<Mesh>, material: Handle<StandardMaterial>| {
            if let Some(mut mesh) = mesh {
                let skinned = !soft.is_empty() && skin(&mut mesh, &soft);
                prepare_mesh(&mut mesh);
                model.parts.push(ModelPart {
                    bounds: mesh.get_aabb(),
                    mesh: meshes.add(mesh),
                    material,
                    skinned,
                });
            }
        };
        for (builder, material) in [
            (self.matte, &materials.matte),
            (self.satin, &materials.satin),
            (self.metal, &materials.metal),
            (self.skin, &materials.skin),
            (self.wood, &materials.wood),
            (self.chitin, &materials.chitin),
            (self.steel, &materials.steel),
            (self.gold, &materials.gold),
            (self.stone, &materials.stone),
            (self.glass, &materials.glass),
            (self.ghost, &materials.ghost),
            (self.sheer, &materials.sheer),
        ] {
            add(builder.finish(), material.clone());
        }
        if let Some(accent) = self.accent {
            add(self.glow.finish(), materials.glow(accent));
        }
        if !model.parts.iter().any(|part| part.skinned) {
            model.soft.clear();
        }
        if self.study_ground_support {
            model.ground_support = Some(surface_extrema(
                model
                    .parts
                    .iter()
                    .filter_map(|part| {
                        let mesh = meshes.get(&part.mesh)?;
                        match mesh.attribute(Mesh::ATTRIBUTE_POSITION)? {
                            VertexAttributeValues::Float32x3(points) => Some(points.as_slice()),
                            _ => None,
                        }
                    })
                    .flatten()
                    .copied()
                    .map(Vec3::from),
            ));
        }
        model
    }

    /// Bake how the solids of this part shade each other. Light passes
    /// through glass, spirits and sheer cloth, and glow makes its own.
    fn shade_contacts(&mut self) {
        contact_shade::shade(&mut [
            &mut self.matte,
            &mut self.satin,
            &mut self.metal,
            &mut self.skin,
            &mut self.wood,
            &mut self.chitin,
            &mut self.steel,
            &mut self.gold,
            &mut self.stone,
        ]);
    }

    #[cfg(test)]
    pub(crate) fn all_builders(&self) -> [&Builder; 13] {
        [
            &self.matte,
            &self.satin,
            &self.metal,
            &self.skin,
            &self.wood,
            &self.chitin,
            &self.steel,
            &self.gold,
            &self.stone,
            &self.glass,
            &self.glow,
            &self.ghost,
            &self.sheer,
        ]
    }

    fn all_builders_mut(&mut self) -> [&mut Builder; 13] {
        [
            &mut self.matte,
            &mut self.satin,
            &mut self.metal,
            &mut self.skin,
            &mut self.wood,
            &mut self.chitin,
            &mut self.steel,
            &mut self.gold,
            &mut self.stone,
            &mut self.glass,
            &mut self.glow,
            &mut self.ghost,
            &mut self.sheer,
        ]
    }

    fn opaque_builders_mut(&mut self) -> [&mut Builder; 11] {
        [
            &mut self.matte,
            &mut self.satin,
            &mut self.metal,
            &mut self.skin,
            &mut self.wood,
            &mut self.chitin,
            &mut self.steel,
            &mut self.gold,
            &mut self.stone,
            &mut self.glass,
            &mut self.sheer,
        ]
    }

    pub(crate) fn creature(surfaces: Option<crate::sdf::SurfaceCache>) -> Self {
        let mut parts = Self::default();
        parts.soften();
        if let Some(cache) = surfaces {
            for builder in parts.all_builders_mut() {
                builder.surfaces = Some(cache.clone());
            }
        }
        parts
    }

    /// Curves of loose items shade as curves. Creases stay sharp, and an item
    /// is small on screen, so its rounds take a modest step up in detail.
    fn round(&mut self) {
        for builder in self.all_builders_mut() {
            builder.res = (8, 14);
            builder.smooth = true;
        }
    }

    /// Soft, finely tessellated shading for organic forms.
    pub(crate) fn soften(&mut self) {
        for b in self.all_builders_mut() {
            b.res = (9, 16);
            b.sides_mul = 2;
            b.smooth = true;
        }
    }

    pub(crate) fn set_transform(&mut self, xf: Affine3A) {
        for b in self.all_builders_mut() {
            b.xf = xf;
        }
    }

    /// Reserve local volumes only within a newly emitted attachment. Existing
    /// anatomy and earlier layers remain untouched, including materials.
    pub(crate) fn with_local_apertures(
        &mut self,
        apertures: &[Vec<(Vec3, f32)>],
        emit: impl FnOnce(&mut Self),
    ) {
        if apertures.is_empty() {
            emit(self);
            return;
        }
        let starts = self.all_builders_mut().map(|b| (b.positions.len(), b.xf));
        emit(self);
        for (builder, (start, frame)) in self.all_builders_mut().into_iter().zip(starts) {
            if builder.positions.len() == start {
                continue;
            }
            // Transform the local half spaces once per material into the
            // stored attachment frame. Retain the actual authored face fit.
            let normal_frame = frame.matrix3.inverse().transpose();
            let translation = Vec3::from(frame.translation);
            let mut surface = builder.empty_like();
            surface.positions = builder.positions.split_off(start);
            surface.normals = builder.normals.split_off(start);
            surface.colors = builder.colors.split_off(start);
            surface.shades = builder.shades.split_off(start);
            for aperture in apertures {
                let planes: Vec<_> = aperture
                    .iter()
                    .map(|(normal, offset)| {
                        let n = normal_frame.mul_vec3(*normal);
                        (n, offset + n.dot(translation))
                    })
                    .collect();
                surface = surface.subtract_convex(&planes);
            }
            builder.contacts.clear();
            builder.settled = false;
            builder.absorb(surface);
        }
    }

    /// Move every opaque surface into the translucent spectral layer; glowing
    /// eyes and accents stay solid so they still read through the body.
    pub(crate) fn ghostify(&mut self) {
        let mut absorbed = Vec::new();
        for b in self.opaque_builders_mut() {
            absorbed.push(std::mem::take(b));
        }
        for b in absorbed {
            self.ghost.absorb(b);
        }
    }
}

// Live models are retained regardless of size. These limits apply only to
// unused models kept warm for reuse; the count also bounds empty model keys.
const WARM_PAYLOAD_LIMIT: usize = 128 * 1024 * 1024;
const WARM_MODEL_LIMIT: usize = 1024;

// During a parallel loading burst each generator needs its own mesh IDs.
// Hand one copy of a frequent recipe to its peer, never a worker-local ID.
struct MeshTransfer {
    model: Model,
    meshes: Vec<Mesh>,
    bytes: usize,
}

type RecipeSlot = Arc<Mutex<Option<MeshTransfer>>>;

#[derive(Default)]
pub(crate) struct WorkerSources {
    slots: Mutex<HashMap<String, RecipeSlot>>,
    bytes: Mutex<usize>,
}

impl WorkerSources {
    fn slot(&self, key: &str) -> Option<RecipeSlot> {
        let mut slots = self.slots.lock().unwrap();
        if let Some(slot) = slots.get(key) {
            return Some(slot.clone());
        }
        if slots.len() >= WARM_MODEL_LIMIT / 4 {
            return None;
        }
        Some(slots.entry(key.to_owned()).or_default().clone())
    }

    fn offer(&self, model: &Model, meshes: &Assets<Mesh>, bytes: usize) -> Option<MeshTransfer> {
        {
            let mut used = self.bytes.lock().unwrap();
            if bytes > WARM_PAYLOAD_LIMIT / 4 - *used {
                return None;
            }
            *used += bytes;
        }
        let mut model = model.clone();
        let meshes = model
            .parts
            .iter_mut()
            .map(|part| {
                let handle = std::mem::take(&mut part.mesh);
                meshes.get(&handle).expect("new shared mesh").clone()
            })
            .collect();
        Some(MeshTransfer {
            model,
            meshes,
            bytes,
        })
    }
}

struct CachedModel {
    model: Model,
    payload_bytes: usize,
    last_used: u64,
    shared_source: bool,
}

impl CachedModel {
    fn is_live(&self) -> bool {
        // Parts::finish creates a unique strong handle for each mesh. The
        // cache owns one clone; entities and queued spawns own the others.
        // Render extraction retains mesh IDs/data, not another handle clone.
        self.model.parts.iter().any(|part| match &part.mesh {
            Handle::Strong(owner) => Arc::strong_count(owner) > 1,
            Handle::Uuid(..) => false,
        })
    }
}

#[derive(Clone, Copy, Default, PartialEq, Eq)]
struct CacheUsage {
    live_models: usize,
    live_payload_bytes: usize,
    warm_models: usize,
    warm_payload_bytes: usize,
    evicted_models: usize,
}

/// Reuses live models and a bounded set of recently used idle models.
#[derive(Resource)]
pub struct PropLibrary {
    pub materials: PropMaterials,
    worker: bool,
    pub(crate) worker_sources: Option<Arc<WorkerSources>>,
    pub(crate) surfaces: Option<crate::sdf::SurfaceCache>,
    cache: HashMap<String, CachedModel>,
    ascent_heights: HashMap<crate::cave::CaveSurface, f32>,
    payload_bytes: usize,
    clock: u64,
    evicted_models: usize,
    last_report: Option<CacheUsage>,
}

/// Optional local startup profiling; read the environment once for the process.
pub(crate) fn profile_builds() -> bool {
    static ENABLED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ENABLED
        .get_or_init(|| std::env::var_os("TOR_3D_PROFILE_BUILD").is_some_and(|value| value == "1"))
}

impl PropLibrary {
    /// A part's recipe and slot identify its geometry across workers.
    /// Mesh IDs alone are local to a single asset collection.
    pub(crate) fn part_recipes(&self) -> impl Iterator<Item = (AssetId<Mesh>, (&str, usize))> {
        self.cache.iter().flat_map(|(key, entry)| {
            entry
                .model
                .parts
                .iter()
                .enumerate()
                .map(move |(slot, part)| (part.mesh.id(), (key.as_str(), slot)))
        })
    }

    /// Transfer only cached parts referenced by a prepared rig. Worker-local
    /// asset IDs never become IDs in the render world's asset collections.
    pub(crate) fn prepared_models(
        &self,
        used: &std::collections::HashSet<bevy::asset::AssetId<Mesh>>,
    ) -> Vec<(String, Model)> {
        self.cache
            .iter()
            .filter(|(_, entry)| {
                entry
                    .model
                    .parts
                    .iter()
                    .any(|part| used.contains(&part.mesh.id()))
            })
            .map(|(key, entry)| (key.clone(), entry.model.clone()))
            .collect()
    }

    pub(crate) fn import_prepared(
        &mut self,
        meshes: &mut Assets<Mesh>,
        models: Vec<(String, Model)>,
        payloads: Vec<(bevy::asset::AssetId<Mesh>, Mesh)>,
    ) -> HashMap<bevy::asset::AssetId<Mesh>, Handle<Mesh>> {
        let mut mapped = HashMap::new();
        for (key, model) in &models {
            if let Some(cached) = self.cache.get_mut(key) {
                self.clock += 1;
                cached.last_used = self.clock;
                if profile_builds() && key.starts_with("rigid-batch/") {
                    eprintln!("3d_rigid_batch_reuse bytes={}", cached.payload_bytes);
                }
                assert_eq!(model.parts.len(), cached.model.parts.len());
                for (source, target) in model.parts.iter().zip(&cached.model.parts) {
                    mapped.insert(source.mesh.id(), target.mesh.clone());
                }
            }
        }
        for (id, mesh) in payloads {
            mapped.entry(id).or_insert_with(|| meshes.add(mesh));
        }
        for (key, mut model) in models {
            if self.cache.contains_key(&key) {
                continue;
            }
            for part in &mut model.parts {
                part.mesh = mapped[&part.mesh.id()].clone();
            }
            let payload_bytes = model.payload_bytes(meshes);
            self.clock += 1;
            self.payload_bytes += payload_bytes;
            self.cache.insert(
                key,
                CachedModel {
                    model,
                    payload_bytes,
                    last_used: self.clock,
                    shared_source: false,
                },
            );
        }
        self.trim();
        mapped
    }

    /// Workers have no AssetServer to collect dropped handles. Keep only the
    /// bounded source cache; instance-owned payloads have already been exported.
    pub(crate) fn collect_worker_meshes(&mut self, meshes: &mut Assets<Mesh>) {
        self.trim();
        let retained: std::collections::HashSet<_> = self
            .cache
            .values()
            .flat_map(|entry| entry.model.parts.iter().map(|part| part.mesh.id()))
            .collect();
        let obsolete: Vec<_> = meshes.ids().filter(|id| !retained.contains(id)).collect();
        for id in obsolete {
            meshes.remove(id);
        }
    }

    pub fn new(materials: PropMaterials) -> Self {
        Self {
            materials,
            worker: false,
            worker_sources: None,
            surfaces: None,
            cache: HashMap::new(),
            ascent_heights: HashMap::new(),
            payload_bytes: 0,
            clock: 0,
            evicted_models: 0,
            last_report: None,
        }
    }

    pub(crate) fn worker(materials: PropMaterials) -> Self {
        Self {
            worker: true,
            surfaces: Some(default()),
            ..Self::new(materials)
        }
    }

    pub(crate) fn get(
        &mut self,
        key: String,
        meshes: &mut Assets<Mesh>,
        build: impl FnOnce() -> Parts,
    ) -> Model {
        self.get_prepared(key, meshes, build, |_| {})
    }

    /// Decorate generated mesh buffers once, before they enter the shared cache.
    /// The preparation belongs to the supplied cache key.
    pub(crate) fn get_prepared(
        &mut self,
        key: String,
        meshes: &mut Assets<Mesh>,
        build: impl FnOnce() -> Parts,
        prepare_mesh: impl Fn(&mut Mesh),
    ) -> Model {
        self.get_prepared_with_meshes(key, meshes, |_| build(), prepare_mesh)
    }

    /// A dependent attachment may inspect retained source geometry only on
    /// a cold cache miss. A warm cache returns before invoking this callback.
    pub(crate) fn get_prepared_with_meshes(
        &mut self,
        key: String,
        meshes: &mut Assets<Mesh>,
        build: impl FnOnce(&mut Assets<Mesh>) -> Parts,
        prepare_mesh: impl Fn(&mut Mesh),
    ) -> Model {
        self.get_source(key, meshes, build, prepare_mesh, false)
    }

    /// A small family of reusable parts spans many distinct appearances.
    /// Only the generator prioritizes these sources over one-off recipes.
    pub(crate) fn get_shared(
        &mut self,
        key: String,
        meshes: &mut Assets<Mesh>,
        build: impl FnOnce() -> Parts,
    ) -> Model {
        self.get_source(key, meshes, |_| build(), |_| {}, self.worker)
    }

    fn get_source(
        &mut self,
        key: String,
        meshes: &mut Assets<Mesh>,
        build: impl FnOnce(&mut Assets<Mesh>) -> Parts,
        prepare_mesh: impl Fn(&mut Mesh),
        shared_source: bool,
    ) -> Model {
        self.clock += 1;
        if let Some(entry) = self.cache.get_mut(&key) {
            entry.last_used = self.clock;
            return entry.model.clone();
        }
        // Lock just this recipe during generation. Unrelated parts can be
        // built concurrently. A failed generator leaves an empty slot.
        let sources = self.worker_sources.as_ref().filter(|_| shared_source);
        let slot = sources.and_then(|pool| pool.slot(&key));
        let mut pending = slot.as_ref().map(|slot| {
            slot.lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner)
        });
        if let Some(mut transfer) = pending.as_deref_mut().and_then(Option::take) {
            *sources.unwrap().bytes.lock().unwrap() -= transfer.bytes;
            for (part, mesh) in transfer.model.parts.iter_mut().zip(transfer.meshes) {
                part.mesh = meshes.add(mesh);
            }
            return self.remember(key, transfer.model, transfer.bytes, shared_source);
        }
        let started = profile_builds().then(std::time::Instant::now);
        if started.is_some() {
            eprintln!("3d_model_build_begin key={key:?}");
        }
        let parts = build(meshes);
        let parts_ms = started.map(|time| time.elapsed().as_secs_f64() * 1000.0);
        let model = parts.finish_prepared(meshes, &self.materials, prepare_mesh);
        // Measure while the newly added meshes are still in main-world Assets.
        // RENDER_WORLD-only meshes leave that collection after extraction.
        let payload_bytes = model.payload_bytes(meshes);
        if let Some(started) = started {
            let total_ms = started.elapsed().as_secs_f64() * 1000.0;
            eprintln!(
                "3d_model_build key={key:?} ms={total_ms:.3} parts_ms={:.3} finish_ms={:.3} cache={}",
                parts_ms.unwrap_or(0.0),
                total_ms - parts_ms.unwrap_or(0.0),
                self.cache.len() + 1,
            );
        }
        if let (Some(pool), Some(ref mut slot)) = (sources, pending) {
            **slot = pool.offer(&model, meshes, payload_bytes);
        }
        self.remember(key, model, payload_bytes, shared_source)
    }

    fn remember(
        &mut self,
        key: String,
        model: Model,
        payload_bytes: usize,
        shared_source: bool,
    ) -> Model {
        self.cache.insert(
            key,
            CachedModel {
                model: model.clone(),
                payload_bytes,
                last_used: self.clock,
                shared_source,
            },
        );
        self.payload_bytes += payload_bytes;
        // Below these total bounds the idle subset cannot exceed its budget.
        // Avoid scanning the growing cache on every ordinary startup insertion.
        if self.payload_bytes > self.warm_limit() || self.cache.len() > WARM_MODEL_LIMIT {
            self.trim();
        }
        model
    }

    fn warm_limit(&self) -> usize {
        WARM_PAYLOAD_LIMIT.saturating_sub(self.surfaces.as_ref().map_or(0, |cache| cache.bytes()))
    }

    fn trim(&mut self) -> CacheUsage {
        let limit = self.warm_limit();
        self.clock += 1;
        let mut usage = CacheUsage {
            evicted_models: self.evicted_models,
            ..default()
        };
        for entry in self.cache.values_mut() {
            if entry.is_live() {
                // A long-lived actor enters the warm cache as recently used
                // when it disappears, rather than retaining its spawn age.
                entry.last_used = self.clock;
                usage.live_models += 1;
                usage.live_payload_bytes += entry.payload_bytes;
            } else {
                usage.warm_models += 1;
                usage.warm_payload_bytes += entry.payload_bytes;
            }
        }
        if usage.warm_payload_bytes > limit || usage.warm_models > WARM_MODEL_LIMIT {
            let mut idle: Vec<_> = self
                .cache
                .iter()
                .filter(|(_, entry)| entry.last_used != self.clock)
                .map(|(key, entry)| (key, entry, false))
                .collect();
            idle.sort_unstable_by_key(|&(key, entry, _)| (entry.last_used, key));
            // Finished shared parts keep their quarter of the original budget.
            // Charge unpainted surfaces against ordinary idle entries first.
            if self.worker {
                let mut remaining = WARM_PAYLOAD_LIMIT / 4;
                for (_, entry, protected) in idle
                    .iter_mut()
                    .rev()
                    .filter(|(_, e, _)| e.shared_source)
                    .take(WARM_MODEL_LIMIT / 4)
                {
                    if entry.payload_bytes <= remaining {
                        remaining -= entry.payload_bytes;
                        *protected = true;
                    }
                }
            }
            // Clone keys only for entries we actually evict.
            let mut victims = Vec::new();
            for (key, entry, protected) in idle {
                if usage.warm_payload_bytes <= limit && usage.warm_models <= WARM_MODEL_LIMIT {
                    break;
                }
                if !protected {
                    victims.push(key.clone());
                    usage.warm_models -= 1;
                    usage.warm_payload_bytes -= entry.payload_bytes;
                }
            }
            for key in victims {
                let entry = self.cache.remove(&key).expect("selected idle model");
                self.payload_bytes -= entry.payload_bytes;
                self.evicted_models += 1;
                // Dropping handles lets Bevy release unused render assets.
                // Never remove an asset directly while an entity may own it.
            }
        }
        usage.evicted_models = self.evicted_models;
        usage
    }

    /// Build a resolved cosmetic recipe; names never select geometry.
    pub fn item(&mut self, kind: Kind, meshes: &mut Assets<Mesh>) -> Model {
        self.get(format!("item:{kind:?}"), meshes, move || {
            build_item(kind, "neutral")
        })
    }

    /// Ground-only silhouettes. Held/equipped recipes retain their physical size.
    /// The resolved appearance selects geometry, never name, value or hidden traits.
    pub fn ground_item(&mut self, kind: Kind, meshes: &mut Assets<Mesh>) -> Model {
        match kind {
            Kind::Potion
            | Kind::Wand
            | Kind::Staff
            | Kind::Amulet
            | Kind::Bandage
            | Kind::Ration
            | Kind::Fruit
            | Kind::Torch => self.get(format!("ground-item:{kind:?}"), meshes, move || {
                rogue_supplies::ground(kind).expect("supported ground supply")
            }),
            Kind::Coins | Kind::Ring | Kind::Scroll => {
                self.get(format!("ground-item:{kind:?}"), meshes, move || {
                    ground_item_parts(kind)
                })
            }
            _ => self.item(kind, meshes),
        }
    }

    /// Bounded public appearance is part of the cache key; identity and labels are not.
    pub fn item_surface(
        &mut self,
        kind: Kind,
        surface: ItemSurface,
        meshes: &mut Assets<Mesh>,
    ) -> Model {
        if surface == ItemSurface::Neutral {
            return self.item(kind, meshes);
        }
        self.get(format!("item:{kind:?}:{surface:?}"), meshes, move || {
            surface_parts(kind, surface)
        })
    }

    pub fn ground_item_surface(
        &mut self,
        kind: Kind,
        surface: ItemSurface,
        meshes: &mut Assets<Mesh>,
    ) -> Model {
        // Public surface recipes use the same local frame in either placement.
        // Only neutral supplies use the special ground silhouettes above.
        if surface == ItemSurface::Neutral {
            self.ground_item(kind, meshes)
        } else {
            self.item_surface(kind, surface, meshes)
        }
    }

    pub(super) fn ascent_height(&self, surface: crate::cave::CaveSurface) -> f32 {
        self.ascent_heights
            .get(&surface)
            .copied()
            .unwrap_or_default()
    }

    pub(super) fn terrain(
        &mut self,
        kind: TerrainProp,
        remembered: bool,
        meshes: &mut Assets<Mesh>,
    ) -> Model {
        use TerrainProp::*;
        let key = match kind {
            Object(kind) => format!("item:{kind:?}"),
            DoorFrame(surface) => format!("door-frame:{surface:?}"),
            DoorLeaf(surface) => format!("door-leaf:{surface:?}"),
            SecretDoorFrame(surface) => format!("secret-door-frame:{surface:?}"),
            SecretDoorLeaf(surface) => format!("secret-door-leaf:{surface:?}"),
            StairsUp(surface) => format!("stairs-up:{surface:?}"),
            StairsDown(surface) => format!("stairs-down:{surface:?}"),
            Trap(family, surface) => format!("trap:{family:?}:{surface:?}"),
        };
        let mut ascent = None;
        let build = || match kind {
            Object(kind) => build_item(kind, "neutral"),
            DoorFrame(surface) => architecture::door_frame(surface),
            DoorLeaf(surface) => architecture::door_leaf(surface),
            SecretDoorFrame(surface) => architecture::secret_door_frame(surface),
            SecretDoorLeaf(surface) => architecture::secret_door_leaf(surface),
            StairsUp(surface) => {
                let parts = architecture::stairs_up(surface);
                // A cell-centred vertical ray is invariant under the four stair orientations.
                let height = [
                    &parts.stone,
                    &parts.satin,
                    &parts.metal,
                    &parts.wood,
                    &parts.glass,
                    &parts.steel,
                    &parts.matte,
                ]
                .into_iter()
                .filter_map(|part| part.outer_surface(Vec3::NEG_Y, Vec3::Y))
                .map(|hit| hit.y)
                .fold(0.0, f32::max);
                ascent = Some((surface, height));
                parts
            }
            StairsDown(surface) => architecture::stairs_down(surface),
            Trap(family, surface) => trap(family, surface),
        };
        let model = if !remembered {
            self.get(key, meshes, build)
        } else {
            // Reuse the bounded model cache. Ordinary CPU mesh data is discarded
            // after upload, so build the gray variant before its first extraction.
            self.get_prepared(format!("memory:{key}"), meshes, build, |mesh| {
                if let Some(VertexAttributeValues::Float32x4(colors)) =
                    mesh.attribute_mut(Mesh::ATTRIBUTE_COLOR)
                {
                    for [r, g, b, _] in colors {
                        let gray = *r * 0.2126 + *g * 0.7152 + *b * 0.0722;
                        *r = gray;
                        *g = gray;
                        *b = gray;
                    }
                }
            })
        };
        if let Some((surface, height)) = ascent {
            self.ascent_heights.insert(surface, height);
        }
        model
    }

    pub fn glint(&mut self, meshes: &mut Assets<Mesh>) -> Model {
        self.get("glint".into(), meshes, || {
            let mut p = Parts {
                accent: Some(Accent::White),
                ..default()
            };
            p.glow.cuboid(
                Vec3::ZERO,
                Vec3::new(0.05, 0.004, 0.004),
                Quat::IDENTITY,
                Vec3::ONE,
            );
            p.glow.cuboid(
                Vec3::ZERO,
                Vec3::new(0.004, 0.05, 0.004),
                Quat::IDENTITY,
                Vec3::ONE,
            );
            p.glow.cuboid(
                Vec3::ZERO,
                Vec3::new(0.004, 0.004, 0.05),
                Quat::IDENTITY,
                Vec3::ONE,
            );
            p
        })
    }

    /// A frame of light around a floor cell, for the cursor.
    pub fn selection(&mut self, accent: Accent, meshes: &mut Assets<Mesh>) -> Model {
        self.get(format!("select:{accent:?}"), meshes, move || {
            let mut p = Parts {
                accent: Some(accent),
                ..default()
            };
            for (center, half) in [
                (Vec3::new(0.0, 0.0, 0.46), Vec3::new(0.5, 0.012, 0.035)),
                (Vec3::new(0.0, 0.0, -0.46), Vec3::new(0.5, 0.012, 0.035)),
                (Vec3::new(0.46, 0.0, 0.0), Vec3::new(0.035, 0.012, 0.43)),
                (Vec3::new(-0.46, 0.0, 0.0), Vec3::new(0.035, 0.012, 0.43)),
            ] {
                p.glow.cuboid(center, half, Quat::IDENTITY, Vec3::ONE);
            }
            p
        })
    }
}

/// Sweep after actor despawns even when no new model is requested.
pub(crate) fn maintain_cache(
    time: Res<Time<Real>>,
    mut library: ResMut<PropLibrary>,
    mut next_sweep: Local<f64>,
) {
    let now = time.elapsed_secs_f64();
    if now < *next_sweep {
        return;
    }
    *next_sweep = now + 1.0;
    let usage = library.trim();
    if profile_builds() && library.last_report != Some(usage) {
        eprintln!(
            "3d_model_cache live={} live_bytes={} warm={} warm_bytes={} evicted={} warm_limit_bytes={} warm_limit_models={}",
            usage.live_models,
            usage.live_payload_bytes,
            usage.warm_models,
            usage.warm_payload_bytes,
            usage.evicted_models,
            WARM_PAYLOAD_LIMIT,
            WARM_MODEL_LIMIT,
        );
        library.last_report = Some(usage);
    }
}

#[path = "props_armor.rs"]
mod armor;

pub use tor_client_3d_model::ItemModel as Kind;

/// Authored in prop-local coordinates, also used to emit the handle shaft.
const SWORD_HANDLE_START: Vec3 = Vec3::new(-0.235, 0.03, 0.0);
const SWORD_HANDLE_END: Vec3 = Vec3::new(-0.4, 0.03, 0.0);

fn sword_scale(kind: Kind) -> Option<f32> {
    match kind {
        Kind::Greatsword => Some(1.0),
        Kind::ShortSword => Some(0.62),
        _ => None,
    }
}

/// Prop-local frame: origin at the handle's midpoint, +X toward the blade.
/// Missing metadata remains explicit; other item recipes are not sword grips.
fn sword_handle_frame(kind: Kind) -> Option<Transform> {
    sword_scale(kind).map(|scale| {
        Transform::from_translation((SWORD_HANDLE_START + SWORD_HANDLE_END) * (0.5 * scale))
    })
}

// The flanged mace rests at an angle on the floor. Its wrapped grip is a
// segment of the same shaft, not a translation guessed from the model bounds.
const MACE_SHAFT_START: Vec3 = Vec3::new(-0.34, 0.028, 0.0);
const MACE_SHAFT_END: Vec3 = Vec3::new(0.26, 0.072, 0.0);
const MACE_GRIP_RANGE: (f32, f32) = (0.04, 0.27);

fn mace_handle_frame(kind: Kind) -> Option<Transform> {
    (kind == Kind::Mace).then(|| {
        let (low, high) = MACE_GRIP_RANGE;
        let center = MACE_SHAFT_START.lerp(MACE_SHAFT_END, (low + high) * 0.5);
        let direction = (MACE_SHAFT_END - MACE_SHAFT_START).normalize();
        Transform::from_translation(center)
            .with_rotation(Quat::from_rotation_arc(Vec3::X, direction))
    })
}

/// Shared hand-local presentation for live and preview consumers. The target
/// is the existing hand convention, not yet an anatomy-resolved grasp frame.
/// Parent hand scale is unchanged; no additional item scaling is introduced.
pub(crate) fn held_transform(kind: Kind) -> Transform {
    held_transform_for(kind, crate::creatures::GripSide::Right)
}

pub(crate) fn held_transform_for(kind: Kind, side: crate::creatures::GripSide) -> Transform {
    let sign = match side {
        crate::creatures::GripSide::Right => 1.0,
        crate::creatures::GripSide::Left => -1.0,
    };
    // Mirrored palm axes with a proper rotation, not a negative mesh scale.
    // Both grips keep the authored weapon shaft aimed along local +Z.
    let rotation = Quat::from_rotation_y(-std::f32::consts::FRAC_PI_2)
        * Quat::from_rotation_x(sign * std::f32::consts::FRAC_PI_2);
    let rotation = if kind == Kind::Crossbow {
        Quat::from_rotation_z(std::f32::consts::FRAC_PI_2) * rotation
    } else {
        rotation
    };
    if let Some(handle) = sword_handle_frame(kind)
        .or_else(|| mace_handle_frame(kind))
        .or_else(|| rogue_weapons::grip_frame(kind))
        .or_else(|| rogue_supplies::grip_frame(kind))
    {
        let grasp = Vec3::new(sign * -0.03, -0.02, 0.0);
        // Align the whole authored handle frame with the hand. This also
        // removes any floor-rest tilt without modifying the ground recipe.
        let rotation = rotation * handle.rotation.inverse();
        Transform::from_rotation(rotation).with_translation(grasp - rotation * handle.translation)
    } else {
        // Preserve existing non-sword presentation until its recipe declares
        // a handle frame; do not invent anatomy or an item grip here.
        Transform::from_rotation(rotation).with_translation(Vec3::new(0.0, -0.02, 0.29))
    }
}

pub(crate) fn hash(text: &str) -> u64 {
    text.bytes().fold(1469598103934665603u64, |h, b| {
        (h ^ u64::from(b)).wrapping_mul(1099511628211)
    })
}

/// A magical colour for things that vary by name.
fn accent_for(name: &str) -> Accent {
    [Accent::Teal, Accent::Violet, Accent::Amber, Accent::Ember][(hash(name) % 4) as usize]
}

fn build_item(kind: Kind, name: &str) -> Parts {
    build_finished(kind, name, Finish::default())
}

fn build_finished(kind: Kind, name: &str, dye: Finish) -> Parts {
    let mut p = Parts::default();
    p.round();
    match kind {
        Kind::Stairs => return architecture::stairs_down(crate::cave::CaveSurface::Stone),
        Kind::Placeholder => p.matte.blob(
            Vec3::Y * 0.16,
            Vec3::new(0.22, 0.16, 0.22),
            0,
            0.0,
            Vec3::new(0.38, 0.6, 0.68),
        ),
        Kind::LongSword
        | Kind::Dagger
        | Kind::Scythe
        | Kind::Crossbow
        | Kind::Shortbow
        | Kind::Arrow
        | Kind::Spear
        | Kind::Dart
        | Kind::Shuriken => {
            assert!(rogue_weapons::append(kind, &mut p, dye));
        }
        Kind::Staff | Kind::Fruit | Kind::Torch => {
            return rogue_supplies::ground(kind).expect("supported supply")
        }
        Kind::Shield => return shield::on_ground(None),
        Kind::Mace => mace(&mut p, dye),
        Kind::Greatsword | Kind::ShortSword => sword(&mut p, sword_scale(kind).unwrap(), dye),
        Kind::LeatherArmor
        | Kind::StuddedLeather
        | Kind::RingMail
        | Kind::ScaleMail
        | Kind::ChainMail
        | Kind::SplintMail
        | Kind::BandedMail
        | Kind::PlateMail => armor::append(&mut p, kind, dye),
        Kind::Bandage => bandage(&mut p),
        Kind::Ration => ration(&mut p),
        Kind::Corpse => corpse(&mut p, name),
        Kind::Seal => seal(&mut p),
        Kind::Coins => coins(&mut p, name),
        Kind::Tablet => tablet(&mut p),
        Kind::Potion => potion(&mut p, name),
        Kind::Ring => ring(&mut p),
        Kind::Amulet => amulet(&mut p),
        Kind::Scroll => scroll(&mut p),
        Kind::Spellbook => spellbook(&mut p, dye),
        Kind::Wand => wand(&mut p),
        Kind::Gem => gem(&mut p, name),
        Kind::Pick => pick(&mut p, dye),
        Kind::Pouch => pouch(&mut p, dye),
    }
    p
}

/// A flanged mace lying on the floor, its head propping up the haft.
fn mace(p: &mut Parts, dye: Finish) {
    let a = MACE_SHAFT_START;
    let b = MACE_SHAFT_END;
    let at = |t: f32| a.lerp(b, t);
    let axis = (b - a).normalize();
    p.wood.prism(at(0.05), at(0.72), 0.024, 0.027, 6, WOOD, 0.0);
    p.satin.prism(
        at(MACE_GRIP_RANGE.0),
        at(MACE_GRIP_RANGE.1),
        0.031,
        0.031,
        6,
        dye.leather(LEATHER),
        0.5,
    );
    for t in [0.08, 0.15, 0.22] {
        p.wood.prism(
            at(t),
            at(t + 0.025),
            0.034,
            0.034,
            6,
            dye.primary(WOOD_DARK),
            0.5,
        );
    }
    p.metal
        .prism(at(0.0), at(0.05), 0.036, 0.03, 6, dye.trim(IRON), 0.0);
    p.metal
        .prism(at(0.7), at(0.93), 0.05, 0.046, 6, dye.metal(IRON), 0.0);
    p.metal
        .prism(at(0.93), at(1.0), 0.032, 0.0, 6, dye.metal(IRON), 0.0);
    let (e1, e2) = basis(axis);
    for k in 0..6 {
        let angle = (k as f32 + 0.5) * TAU / 6.0;
        let radial = e1 * angle.cos() + e2 * angle.sin();
        p.steel.extrude(
            &[
                Vec2::new(-0.075, 0.03),
                Vec2::new(0.075, 0.03),
                Vec2::new(0.05, 0.088),
                Vec2::new(-0.035, 0.092),
            ],
            at(0.815),
            axis,
            radial,
            0.011,
            STEEL,
        );
    }
}

/// A sword lying flat: fullered blade, bronze crossguard, wrapped grip.
fn sword(p: &mut Parts, scale: f32, dye: Finish) {
    p.set_transform(Affine3A::from_scale(Vec3::splat(scale)));
    let y = 0.024;
    p.steel.extrude(
        &[
            Vec2::new(-0.2, -0.04),
            Vec2::new(0.36, -0.034),
            Vec2::new(0.48, 0.0),
            Vec2::new(0.36, 0.034),
            Vec2::new(-0.2, 0.04),
        ],
        Vec3::new(0.0, y, 0.0),
        Vec3::X,
        Vec3::NEG_Z,
        0.018,
        STEEL,
    );
    p.metal.cuboid(
        Vec3::new(0.06, y + 0.0095, 0.0),
        Vec3::new(0.25, 0.0015, 0.009),
        Quat::IDENTITY,
        IRON,
    );
    p.metal.cuboid(
        Vec3::new(-0.215, 0.032, 0.0),
        Vec3::new(0.02, 0.026, 0.12),
        Quat::IDENTITY,
        dye.metal(BRONZE),
    );
    p.metal.blob(
        Vec3::new(-0.215, 0.032, 0.13),
        Vec3::splat(0.026),
        0,
        0.0,
        dye.trim(BRONZE),
    );
    p.metal.blob(
        Vec3::new(-0.215, 0.032, -0.13),
        Vec3::splat(0.026),
        0,
        0.0,
        dye.trim(BRONZE),
    );
    p.matte.prism(
        SWORD_HANDLE_START,
        SWORD_HANDLE_END,
        0.022,
        0.022,
        6,
        dye.leather(LEATHER),
        0.0,
    );
    for x in [-0.27, -0.32, -0.37] {
        p.matte.prism(
            Vec3::new(x, 0.03, 0.0),
            Vec3::new(x - 0.012, 0.03, 0.0),
            0.026,
            0.026,
            6,
            dye.primary(WOOD_DARK),
            0.5,
        );
    }
    p.metal.blob(
        Vec3::new(-0.425, 0.034, 0.0),
        Vec3::splat(0.034),
        7,
        0.15,
        dye.trim(BRONZE),
    );
}

/// A pressure plate sunk in the floor. Unknown traps show only a warning
/// rim; a known family adds the mechanism it springs.
fn trap(family: Option<tor_protocol::TrapFamily>, surface: crate::cave::CaveSurface) -> Parts {
    use tor_protocol::TrapFamily as F;
    let accent = match family {
        None | Some(F::Mysterious) => Accent::Amber,
        Some(F::Teleport) => Accent::Violet,
        Some(F::SleepingGas | F::PoisonDart) => Accent::Teal,
        Some(F::TrapDoor) => Accent::Abyss,
        Some(F::Rust | F::Arrow | F::BearTrap) => Accent::Ember,
    };
    let mut p = Parts {
        accent: Some(accent),
        ..default()
    };
    architecture::add_trap_plate(&mut p, surface);
    // A thin glowing seam round the plate.
    for (center, half) in [
        (Vec3::new(0.0, 0.026, 0.31), Vec3::new(0.32, 0.004, 0.012)),
        (Vec3::new(0.0, 0.026, -0.31), Vec3::new(0.32, 0.004, 0.012)),
        (Vec3::new(0.31, 0.026, 0.0), Vec3::new(0.012, 0.004, 0.3)),
        (Vec3::new(-0.31, 0.026, 0.0), Vec3::new(0.012, 0.004, 0.3)),
    ] {
        p.glow.cuboid(center, half, Quat::IDENTITY, Vec3::ONE);
    }
    match family {
        Some(F::BearTrap) => {
            for k in 0..8 {
                let x = -0.21 + k as f32 * 0.06;
                for z in [-0.08, 0.08] {
                    p.metal.prism(
                        Vec3::new(x, 0.024, z),
                        Vec3::new(x, 0.07, z * 0.6),
                        0.014,
                        0.002,
                        4,
                        STEEL,
                        0.0,
                    );
                }
            }
        }
        Some(F::Arrow | F::PoisonDart) => {
            for x in [-0.12, 0.0, 0.12] {
                p.matte.cuboid(
                    Vec3::new(x, 0.026, 0.0),
                    Vec3::new(0.012, 0.003, 0.16),
                    Quat::IDENTITY,
                    STONE_DARK * 0.5,
                );
            }
        }
        Some(F::TrapDoor) => {
            p.matte.cuboid(
                Vec3::Y * 0.027,
                Vec3::new(0.24, 0.004, 0.24),
                Quat::IDENTITY,
                WOOD_DARK,
            );
        }
        Some(F::Rust) => {
            p.matte.blob(
                Vec3::Y * 0.03,
                Vec3::new(0.16, 0.02, 0.12),
                3,
                0.3,
                BRONZE * 0.6,
            );
        }
        Some(F::SleepingGas | F::Teleport | F::Mysterious) | None => {
            p.metal
                .torus(Vec3::Y * 0.028, Vec3::Y, 0.11, 0.012, 16, 4, BRONZE);
        }
    }
    p
}

/// A rolled bandage with its loose end trailing across the floor.
fn bandage(p: &mut Parts) {
    let r = 0.06;
    p.matte.prism(
        Vec3::new(0.0, r, -0.065),
        Vec3::new(0.0, r, 0.065),
        r,
        r,
        10,
        CLOTH,
        0.0,
    );
    p.matte.prism(
        Vec3::new(0.0, r, -0.067),
        Vec3::new(0.0, r, 0.067),
        0.022,
        0.022,
        8,
        LINEN,
        0.0,
    );
    p.matte.cuboid(
        Vec3::new(0.12, 0.009, 0.0),
        Vec3::new(0.08, 0.008, 0.056),
        Quat::from_rotation_y(0.12),
        CLOTH,
    );
    p.matte.cuboid(
        Vec3::new(0.27, 0.009, 0.035),
        Vec3::new(0.08, 0.008, 0.053),
        Quat::from_rotation_y(0.38),
        CLOTH * 0.95,
    );
}

/// A cloth-wrapped ration tied with twine, a hard biscuit propped beside it.
fn ration(p: &mut Parts) {
    let turn = Quat::from_rotation_y(0.2);
    p.matte.cuboid(
        Vec3::new(0.0, 0.06, 0.0),
        Vec3::new(0.14, 0.06, 0.09),
        turn,
        LINEN,
    );
    p.matte.cuboid(
        Vec3::new(0.0, 0.06, 0.0),
        Vec3::new(0.143, 0.062, 0.01),
        turn,
        TWINE,
    );
    p.matte.cuboid(
        Vec3::new(0.0, 0.06, 0.0),
        Vec3::new(0.01, 0.062, 0.093),
        turn,
        TWINE,
    );
    p.matte.blob(
        Vec3::new(0.0, 0.126, 0.0),
        Vec3::new(0.025, 0.016, 0.025),
        3,
        0.2,
        TWINE,
    );
    p.matte.cuboid(
        Vec3::new(0.05, 0.03, 0.16),
        Vec3::new(0.08, 0.016, 0.05),
        Quat::from_rotation_y(-0.4) * Quat::from_rotation_x(0.35),
        Vec3::new(0.78, 0.6, 0.36),
    );
}

/// What a fallen creature leaves: a slumped heap, a skull and a bone.
fn corpse(p: &mut Parts, name: &str) {
    let key = hash(name);
    let tint = crate::creature_tint(name).lerp(Vec3::new(0.12, 0.1, 0.1), 0.55);
    p.matte.blob(
        Vec3::new(0.0, 0.06, 0.0),
        Vec3::new(0.32, 0.1, 0.22),
        key,
        0.25,
        tint,
    );
    p.matte.blob(
        Vec3::new(0.14, 0.05, 0.1),
        Vec3::new(0.18, 0.08, 0.14),
        key ^ 7,
        0.3,
        tint * 0.8,
    );
    p.matte.blob(
        Vec3::new(-0.3, 0.07, 0.05),
        Vec3::new(0.07, 0.065, 0.075),
        key ^ 3,
        0.08,
        BONE,
    );
    p.matte.blob(
        Vec3::new(-0.36, 0.075, 0.03),
        Vec3::splat(0.016),
        0,
        0.0,
        Vec3::splat(0.05),
    );
    p.matte.blob(
        Vec3::new(-0.36, 0.075, 0.08),
        Vec3::splat(0.016),
        0,
        0.0,
        Vec3::splat(0.05),
    );
    p.matte.prism(
        Vec3::new(0.18, 0.018, -0.2),
        Vec3::new(0.42, 0.018, -0.06),
        0.014,
        0.014,
        5,
        BONE,
        0.0,
    );
    p.matte.blob(
        Vec3::new(0.18, 0.02, -0.2),
        Vec3::splat(0.024),
        1,
        0.1,
        BONE,
    );
    p.matte.blob(
        Vec3::new(0.42, 0.02, -0.06),
        Vec3::splat(0.024),
        2,
        0.1,
        BONE,
    );
}

/// A gold medallion stamped with a sunburst that glows like dawn.
fn seal(p: &mut Parts) {
    p.accent = Some(Accent::Amber);
    p.metal.prism(
        Vec3::ZERO,
        Vec3::new(0.0, 0.03, 0.0),
        0.13,
        0.13,
        16,
        GOLD,
        0.0,
    );
    p.metal
        .torus(Vec3::new(0.0, 0.03, 0.0), Vec3::Y, 0.12, 0.012, 16, 4, GOLD);
    for k in 0..8 {
        let a = k as f32 * TAU / 8.0;
        let dir = Vec3::new(a.cos(), 0.0, a.sin());
        p.glow.cuboid(
            dir * 0.065 + Vec3::Y * 0.033,
            Vec3::new(0.025, 0.003, 0.006),
            Quat::from_rotation_y(-a),
            Vec3::ONE,
        );
    }
    p.glow.blob(
        Vec3::new(0.0, 0.04, 0.0),
        Vec3::new(0.035, 0.018, 0.035),
        5,
        0.0,
        Vec3::ONE,
    );
}

/// A small stack of struck tokens in the metal they are named for.
fn coins(p: &mut Parts, name: &str) {
    let n = name.to_ascii_lowercase();
    let (metal, slot) = if n.contains("copper") {
        (Vec3::new(0.78, 0.45, 0.27), &mut p.gold)
    } else if n.contains("silver") {
        (Vec3::new(0.82, 0.84, 0.88), &mut p.steel)
    } else if n.contains("iron") {
        (IRON, &mut p.metal)
    } else {
        (GOLD, &mut p.gold)
    };
    let key = hash(name);
    for k in 0..4 {
        let jitter = Vec3::new(rand(key, k) - 0.5, 0.0, rand(key, k + 9) - 0.5) * 0.02;
        let base = Vec3::new(0.0, k as f32 * 0.013, 0.0) + jitter;
        slot.prism(base, base + Vec3::Y * 0.012, 0.055, 0.055, 12, metal, 0.0);
        slot.prism(
            base + Vec3::Y * 0.012,
            base + Vec3::Y * 0.014,
            0.022,
            0.022,
            8,
            metal * 0.75,
            0.0,
        );
    }
    let lean = Vec3::new(0.09, 0.0, 0.05);
    slot.prism(
        lean + Vec3::new(0.0, 0.05, 0.0),
        lean + Vec3::new(0.012, 0.05, 0.0),
        0.05,
        0.05,
        12,
        metal,
        0.0,
    );
}

/// Apply the public appearance (such as ash or birch) to the correctly
/// finished prop, keeping the material identifying the item independent.
fn surface_parts(kind: Kind, surface: ItemSurface) -> Parts {
    if kind == Kind::Shield {
        return shield::on_ground(surface.finish());
    }
    let dye = Finish(surface.finish().unwrap_or_default());
    if let (Kind::RingMail, Some(look)) = (kind, surface.wearable()) {
        // The palette's generic armor fallback also carries named apparel.
        return wearables::folded(look, dye);
    }
    let mut parts = rogue_supplies::finished(kind, dye).unwrap_or_else(|| match kind {
        Kind::Ring | Kind::Scroll | Kind::Coins => ground_item_parts(kind),
        _ => build_finished(kind, "neutral", dye),
    });
    item_surfaces::apply(&mut parts, kind, surface.base());
    if kind == Kind::Ring {
        // Keep gemstone or ivory bands identifiable. Apply the enamel inlay
        // after the appearance pass, on the band's existing material.
        if let Some(color) = dye.0.primary.or(dye.0.trim) {
            let band = if parts.satin.positions.is_empty() {
                &mut parts.metal
            } else {
                &mut parts.satin
            };
            let normal = Vec3::new(0.0, 0.94, 0.34).normalize();
            band.torus(
                Vec3::Y * 0.066 + normal * 0.026,
                normal,
                0.087,
                0.005,
                12,
                4,
                crate::creatures::insignia::rgb(color),
            );
        }
    }
    parts
}

/// Illustrative piles do not encode an exact coin count. Exact quantities
/// belong to the disclosed on-demand label, not the number of decorative tokens.
fn ground_item_parts(kind: Kind) -> Parts {
    let mut p = Parts::default();
    match kind {
        Kind::Coins => {
            // Warm faces and darker edges read without relying on a glint frame.
            for (x, z, height, radius) in [
                (-0.045, -0.035, 0.0, 0.10),
                (-0.04, -0.035, 0.033, 0.10),
                (-0.045, -0.03, 0.066, 0.10),
                (-0.035, -0.03, 0.099, 0.095),
                (-0.18, 0.095, 0.0, 0.085),
            ] {
                let base = Vec3::new(x, height + 0.005, z);
                p.metal.prism(
                    base,
                    base + Vec3::Y * 0.029,
                    radius,
                    radius,
                    12,
                    GOLD * 0.72,
                    0.0,
                );
                p.metal.prism(
                    base + Vec3::Y * 0.026,
                    base + Vec3::Y * 0.033,
                    radius * 0.88,
                    radius * 0.88,
                    12,
                    GOLD * 1.10,
                    0.0,
                );
                p.metal.torus(
                    base + Vec3::Y * 0.034,
                    Vec3::Y,
                    radius * 0.72,
                    0.006,
                    12,
                    4,
                    GOLD * 0.87,
                );
            }
            // A broad leaning face is visible from the normal steep play camera.
            let face = Vec3::new(0.12, 0.084, 0.055);
            let normal = Vec3::new(0.3, 0.5, 0.81).normalize();
            p.metal.prism(
                face - normal * 0.015,
                face + normal * 0.015,
                0.095,
                0.095,
                12,
                GOLD * 0.76,
                0.0,
            );
            p.metal.prism(
                face + normal * 0.015,
                face + normal * 0.020,
                0.083,
                0.083,
                12,
                GOLD * 1.10,
                0.0,
            );
            p.metal.torus(
                face + normal * 0.021,
                normal,
                0.064,
                0.006,
                12,
                4,
                GOLD * 0.85,
            );
        }
        Kind::Ring => {
            // A thick faceted band; no colour or glow implying magical identity.
            let normal = Vec3::new(0.0, 0.94, 0.34).normalize();
            let at = Vec3::new(0.0, 0.066, 0.0);
            p.metal.torus(at, normal, 0.087, 0.026, 12, 5, GOLD * 0.83);
            p.metal.torus(
                at + normal * 0.020,
                normal,
                0.087,
                0.007,
                12,
                4,
                GOLD * 1.12,
            );
        }
        Kind::Scroll => {
            let parchment = Vec3::new(0.87, 0.78, 0.57);
            p.matte.prism(
                Vec3::new(0.0, 0.067, -0.16),
                Vec3::new(0.0, 0.067, 0.16),
                0.065,
                0.065,
                10,
                parchment,
                0.0,
            );
            for z in [-0.163, 0.163] {
                p.matte.prism(
                    Vec3::new(0.0, 0.067, z),
                    Vec3::new(0.0, 0.067, z + z.signum() * 0.002),
                    0.047,
                    0.047,
                    10,
                    parchment * 0.48,
                    0.0,
                );
                p.matte.torus(
                    Vec3::new(0.0, 0.067, z + z.signum() * 0.003),
                    Vec3::Z,
                    0.052,
                    0.011,
                    10,
                    4,
                    parchment * 1.1,
                );
            }
            // A cloth tie, not the old magical emission, gives a readable midpoint.
            p.matte.prism(
                Vec3::new(0.0, 0.067, -0.028),
                Vec3::new(0.0, 0.067, 0.028),
                0.069,
                0.069,
                10,
                Vec3::new(0.40, 0.13, 0.10),
                0.0,
            );
        }
        _ => return build_item(kind, "neutral"),
    }
    p
}

/// A standing stone tablet with runes that glow in the cave's teal.
fn tablet(p: &mut Parts) {
    p.accent = Some(Accent::Teal);
    p.stone.cuboid(
        Vec3::new(0.0, 0.03, 0.0),
        Vec3::new(0.25, 0.03, 0.09),
        Quat::IDENTITY,
        STONE_DARK,
    );
    let lean =
        Affine3A::from_translation(Vec3::new(0.0, 0.06, 0.0)) * Affine3A::from_rotation_x(-0.08);
    p.set_transform(lean);
    let mut outline = vec![
        Vec2::new(-0.19, 0.0),
        Vec2::new(0.19, 0.0),
        Vec2::new(0.19, 0.4),
    ];
    for k in 1..8 {
        let a = k as f32 / 8.0 * std::f32::consts::PI;
        outline.push(Vec2::new(0.19 * a.cos(), 0.4 + 0.19 * a.sin()));
    }
    outline.push(Vec2::new(-0.19, 0.4));
    p.stone
        .extrude(&outline, Vec3::ZERO, Vec3::X, Vec3::Y, 0.08, STONE);
    let key = 41;
    for row in 0..4 {
        for col in 0..3 {
            let center = Vec3::new(-0.1 + col as f32 * 0.1, 0.1 + row as f32 * 0.1, 0.042);
            let r = |i: u32| rand(key, row * 10 + col * 3 + i);
            p.glow.cuboid(
                center,
                Vec3::new(0.03, 0.004, 0.003),
                Quat::from_rotation_z(r(0) * 1.2 - 0.6),
                Vec3::ONE,
            );
            p.glow.cuboid(
                center + Vec3::new(r(1) * 0.02 - 0.01, 0.015, 0.0),
                Vec3::new(0.004, 0.018, 0.003),
                Quat::from_rotation_z(r(2) * 0.8 - 0.4),
                Vec3::ONE,
            );
        }
    }
    p.glow.torus(
        Vec3::new(0.0, 0.52, 0.042),
        Vec3::Z,
        0.045,
        0.006,
        12,
        3,
        Vec3::ONE,
    );
}

/// A stoppered flask whose contents glow.
fn potion(p: &mut Parts, name: &str) {
    p.accent = Some(accent_for(name));
    p.glow.blob(
        Vec3::new(0.0, 0.085, 0.0),
        Vec3::new(0.08, 0.085, 0.08),
        0,
        0.0,
        Vec3::ONE,
    );
    p.glass.prism(
        Vec3::new(0.0, 0.15, 0.0),
        Vec3::new(0.0, 0.22, 0.0),
        0.028,
        0.024,
        8,
        Vec3::new(0.2, 0.24, 0.26),
        0.0,
    );
    p.wood.prism(
        Vec3::new(0.0, 0.215, 0.0),
        Vec3::new(0.0, 0.25, 0.0),
        0.03,
        0.032,
        8,
        WOOD,
        0.0,
    );
    p.metal.torus(
        Vec3::new(0.0, 0.16, 0.0),
        Vec3::Y,
        0.03,
        0.006,
        8,
        3,
        BRONZE,
    );
}

fn ring(p: &mut Parts) {
    p.accent = Some(Accent::Violet);
    p.gold.torus(
        Vec3::new(0.0, 0.014, 0.0),
        Vec3::Y,
        0.05,
        0.014,
        14,
        5,
        GOLD,
    );
    p.glow.blob(
        Vec3::new(0.055, 0.032, 0.0),
        Vec3::splat(0.022),
        0,
        0.0,
        Vec3::ONE,
    );
}

fn amulet(p: &mut Parts) {
    p.accent = Some(Accent::Teal);
    p.gold.torus(
        Vec3::new(-0.04, 0.006, 0.0),
        Vec3::Y,
        0.12,
        0.006,
        18,
        3,
        GOLD,
    );
    p.gold.prism(
        Vec3::new(0.1, 0.0, 0.0),
        Vec3::new(0.1, 0.016, 0.0),
        0.045,
        0.045,
        10,
        GOLD,
        0.0,
    );
    p.glow.blob(
        Vec3::new(0.1, 0.022, 0.0),
        Vec3::new(0.022, 0.012, 0.022),
        0,
        0.0,
        Vec3::ONE,
    );
}

fn scroll(p: &mut Parts) {
    p.accent = Some(Accent::Ember);
    p.matte.prism(
        Vec3::new(0.0, 0.035, -0.12),
        Vec3::new(0.0, 0.035, 0.12),
        0.035,
        0.035,
        9,
        Vec3::new(0.88, 0.8, 0.6),
        0.0,
    );
    p.wood.prism(
        Vec3::new(0.0, 0.035, -0.14),
        Vec3::new(0.0, 0.035, -0.12),
        0.02,
        0.02,
        6,
        WOOD_DARK,
        0.0,
    );
    p.wood.prism(
        Vec3::new(0.0, 0.035, 0.12),
        Vec3::new(0.0, 0.035, 0.14),
        0.02,
        0.02,
        6,
        WOOD_DARK,
        0.0,
    );
    p.glow.blob(
        Vec3::new(0.0, 0.07, 0.0),
        Vec3::new(0.022, 0.01, 0.022),
        2,
        0.1,
        Vec3::ONE,
    );
}

fn spellbook(p: &mut Parts, dye: Finish) {
    p.accent = Some(Accent::Violet);
    p.satin.cuboid(
        Vec3::new(0.0, 0.045, 0.0),
        Vec3::new(0.12, 0.045, 0.16),
        Quat::from_rotation_y(0.15),
        dye.primary(Vec3::new(0.36, 0.13, 0.2)),
    );
    p.matte.cuboid(
        Vec3::new(0.012, 0.045, 0.0),
        Vec3::new(0.115, 0.036, 0.152),
        Quat::from_rotation_y(0.15),
        Vec3::new(0.9, 0.85, 0.7),
    );
    p.glow.torus(
        Vec3::new(0.0, 0.092, 0.0),
        Vec3::Y,
        0.055,
        0.007,
        12,
        3,
        Vec3::ONE,
    );
    p.metal.cuboid(
        Vec3::new(0.125, 0.045, 0.02),
        Vec3::new(0.01, 0.02, 0.03),
        Quat::from_rotation_y(0.15),
        dye.trim(BRONZE),
    );
}

fn wand(p: &mut Parts) {
    *p = rogue_supplies::ground(Kind::Wand).expect("wand recipe");
}

fn gem(p: &mut Parts, name: &str) {
    p.accent = Some(accent_for(name));
    p.glow.prism(
        Vec3::new(0.0, 0.0, 0.0),
        Vec3::new(0.0, 0.05, 0.0),
        0.0,
        0.05,
        6,
        Vec3::ONE,
        0.0,
    );
    p.glow.prism(
        Vec3::new(0.0, 0.05, 0.0),
        Vec3::new(0.0, 0.08, 0.0),
        0.05,
        0.0,
        6,
        Vec3::ONE,
        0.0,
    );
}

fn pick(p: &mut Parts, dye: Finish) {
    p.matte.prism(
        Vec3::new(-0.3, 0.025, 0.0),
        Vec3::new(0.2, 0.03, 0.0),
        0.022,
        0.024,
        6,
        WOOD,
        0.0,
    );
    p.metal.cuboid(
        Vec3::new(0.2, 0.04, 0.0),
        Vec3::new(0.035, 0.035, 0.035),
        Quat::IDENTITY,
        dye.trim(IRON),
    );
    p.metal.prism(
        Vec3::new(0.2, 0.04, 0.03),
        Vec3::new(0.2, 0.03, 0.2),
        0.03,
        0.0,
        5,
        IRON,
        0.0,
    );
    p.metal.prism(
        Vec3::new(0.2, 0.04, -0.03),
        Vec3::new(0.2, 0.03, -0.17),
        0.028,
        0.006,
        5,
        IRON,
        0.0,
    );
}

fn pouch(p: &mut Parts, dye: Finish) {
    p.matte.blob(
        Vec3::new(0.0, 0.07, 0.0),
        Vec3::new(0.1, 0.075, 0.09),
        13,
        0.12,
        dye.leather(LEATHER),
    );
    p.matte.prism(
        Vec3::new(0.0, 0.13, 0.0),
        Vec3::new(0.0, 0.17, 0.0),
        0.04,
        0.05,
        7,
        dye.leather(LEATHER) * 0.85,
        0.0,
    );
    p.matte.torus(
        Vec3::new(0.0, 0.135, 0.0),
        Vec3::Y,
        0.042,
        0.008,
        10,
        3,
        dye.primary(TWINE),
    );
}

pub(crate) fn basis(axis: Vec3) -> (Vec3, Vec3) {
    let helper = if axis.y.abs() < 0.9 { Vec3::Y } else { Vec3::X };
    let e1 = axis.cross(helper).normalize();
    (e1, axis.cross(e1))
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

enum TubePaint<'a> {
    Mapped(&'a dyn Fn(Vec3, Vec3, f32) -> Vec3),
    Linear([Vec3; 2]),
}

impl TubePaint<'_> {
    fn at(&self, direction: Vec3, point: Vec3, fraction: f32) -> Vec3 {
        match self {
            Self::Mapped(paint) => paint(direction, point, fraction),
            Self::Linear([start, end]) => start.lerp(*end, fraction),
        }
    }
}

enum TubeStyle {
    Closed,
    OpenStart,
    Thread { radius: f32 },
}

// Keep the original frame at every retained ring. Only uniform thread can
// omit intermediate rings without losing paint or changing a tapered tip.
fn next_thread_ring(rings: &[Vec<(Vec3, Vec3)>], first: usize, radius: f32) -> usize {
    let limit = (radius * 0.125).min(0.00015);
    let start = &rings[first];
    // A small search window bounds the work even on a tightly folded seam.
    for end in (first + 2..=(first + 4).min(rings.len() - 1)).rev() {
        let finish = &rings[end];
        if start[0].0.distance_squared(finish[0].0) > 0.010_f32.powi(2) {
            continue;
        }
        // Check every vertex around the circumference. A nearly straight
        // centerline can still have a sharp change of tangent at a corner.
        if (first + 1..end).all(|i| {
            let t = (i - first) as f32 / (end - first) as f32;
            rings[i].iter().enumerate().all(|(k, &(point, _))| {
                let a = start[k].0;
                let b = finish[k].0;
                a.distance_squared(b) <= 0.010_f32.powi(2)
                    && point.distance_squared(a.lerp(b, t)) <= limit * limit
            })
        }) {
            return end;
        }
    }
    first + 1
}

/// A fitted vertex and the inverse-transpose local derivative that maps
/// its authored normals. Central differences retain the original fitting
/// convention, including for maps that are not globally affine.
fn fitted_sample(at: Vec3, fit: &impl Fn(Vec3) -> Vec3) -> (Vec3, Mat3) {
    let h = 0.0001;
    let derivative = |axis| (fit(at + axis * h) - fit(at - axis * h)) / (2.0 * h);
    let jacobian = Mat3::from_cols(
        derivative(Vec3::X),
        derivative(Vec3::Y),
        derivative(Vec3::Z),
    );
    (fit(at), jacobian.inverse().transpose())
}

/// Triangles with artist-authored sRGB per-vertex colour.
/// Convert to Bevy's linear PBR colour space only when uploading the mesh.
pub(crate) struct Builder {
    pub(crate) surfaces: Option<crate::sdf::SurfaceCache>,
    positions: Vec<[f32; 3]>,
    normals: Vec<[f32; 3]>,
    colors: Vec<[f32; 4]>,
    /// Baked sculpt occlusion, applied after decoding the sRGB pigment.
    shades: Vec<f32>,
    /// Baked shade from other surfaces nearby, one where nothing is close.
    /// Empty until the finished part is shaded.
    contacts: Vec<f32>,
    xf: Affine3A,
    /// Latitude and longitude steps of a blob.
    pub res: (usize, usize),
    /// Multiplies the sides of every prism, for rounder limbs.
    pub sides_mul: usize,
    /// Soft shading: normals averaged across gentle angles, creases kept.
    pub smooth: bool,
    /// The averaging above has been done for the triangles held now.
    settled: bool,
}

impl Default for Builder {
    fn default() -> Self {
        Self {
            surfaces: None,
            positions: Vec::new(),
            normals: Vec::new(),
            colors: Vec::new(),
            shades: Vec::new(),
            contacts: Vec::new(),
            xf: Affine3A::IDENTITY,
            res: (5, 8),
            sides_mul: 1,
            smooth: false,
            settled: false,
        }
    }
}

/// Forward ray intersection with a triangle represented by its first
/// vertex and two edges. Prepared contact meshes and direct queries use
/// the same shared-edge tolerance.
#[inline]
pub(crate) fn triangle_ray_distance(
    start: Vec3,
    ray: Vec3,
    root: Vec3,
    edge1: Vec3,
    edge2: Vec3,
) -> Option<f32> {
    let cross = ray.cross(edge2);
    let determinant = edge1.dot(cross);
    if determinant.abs() < 1e-10 {
        return None;
    }
    let offset = start - root;
    let u = offset.dot(cross) / determinant;
    let q = offset.cross(edge1);
    let v = ray.dot(q) / determinant;
    if u < -1e-5 || v < -1e-5 || u + v > 1.00001 {
        return None;
    }
    let distance = edge2.dot(q) / determinant;
    (distance >= 0.0).then_some(distance)
}

impl Builder {
    /// Exact construction witness for behavior-preserving recipe migrations.
    #[cfg(test)]
    pub(crate) fn assert_same_recipe(&self, other: &Self) {
        self.assert_same_recipe_after(0, other);
    }

    #[cfg(test)]
    pub(crate) fn assert_same_recipe_after(&self, prefix_triangles: usize, other: &Self) {
        let skip = 3 * prefix_triangles;
        assert_eq!(self.positions[skip..], other.positions, "positions");
        assert_eq!(self.normals[skip..], other.normals, "normals");
        assert_eq!(self.colors[skip..], other.colors, "colors");
        assert_eq!(self.shades[skip..], other.shades, "shading");
        self.assert_same_recipe_settings(other);
    }

    #[cfg(test)]
    pub(crate) fn assert_preserves_recipe_prefix(&self, prefix: &Self) {
        let end = prefix.positions.len();
        assert_eq!(self.positions[..end], prefix.positions, "prefix positions");
        assert_eq!(self.normals[..end], prefix.normals, "prefix normals");
        assert_eq!(self.colors[..end], prefix.colors, "prefix colors");
        assert_eq!(self.shades[..end], prefix.shades, "prefix shading");
        self.assert_same_recipe_settings(prefix);
    }

    #[cfg(test)]
    fn assert_same_recipe_settings(&self, other: &Self) {
        assert_eq!(self.xf, other.xf, "recipe frame");
        assert_eq!(self.res, other.res, "blob resolution");
        assert_eq!(self.sides_mul, other.sides_mul, "radial resolution");
        assert_eq!(self.smooth, other.smooth, "smooth normals");
    }

    #[cfg(test)]
    pub(crate) fn same_pigments(&self, other: &Self) -> bool {
        self.colors == other.colors
    }

    /// Retained triangles in this builder's current recipe frame. Consumers
    /// can bound complete emitted surfaces rather than resampling a proxy.
    pub(crate) fn surface_triangles(&self) -> impl Iterator<Item = [Vec3; 3]> + '_ {
        let inverse = self.xf.inverse();
        self.positions
            .as_chunks::<3>()
            .0
            .iter()
            .map(move |tri| tri.map(|p| inverse.transform_point3(Vec3::from_array(p))))
    }

    /// Farthest forward ray intersection with existing triangles, expressed in
    /// this builder's current recipe coordinates. Includes all surface layers.
    pub(crate) fn outer_surface(&self, origin: Vec3, direction: Vec3) -> Option<Vec3> {
        self.ray_surface(origin, direction, true)
    }

    /// First cavity wall from an interior ray, excluding farther decorative
    /// brims, handles and the outer face of a lined shell.
    #[cfg(test)]
    pub(crate) fn inner_surface(&self, origin: Vec3, direction: Vec3) -> Option<Vec3> {
        self.ray_surface(origin, direction, false)
    }

    fn ray_surface(&self, origin: Vec3, direction: Vec3, outer: bool) -> Option<Vec3> {
        let start = self.xf.transform_point3(origin);
        let ray = self.xf.transform_vector3(direction);
        let mut farthest: Option<f32> = None;
        for triangle in self.positions.as_chunks::<3>().0 {
            let a = Vec3::from_array(triangle[0]);
            let edge1 = Vec3::from_array(triangle[1]) - a;
            let edge2 = Vec3::from_array(triangle[2]) - a;
            if let Some(distance) = triangle_ray_distance(start, ray, a, edge1, edge2) {
                farthest = Some(farthest.map_or(distance, |old| {
                    if outer {
                        old.max(distance)
                    } else {
                        old.min(distance)
                    }
                }));
            }
        }
        farthest.map(|distance| origin + direction * distance)
    }

    /// Whether nothing has been built yet.
    #[cfg(test)]
    pub(crate) fn is_empty(&self) -> bool {
        self.positions.is_empty()
    }

    /// The box enclosing everything built so far.
    pub(crate) fn bounds(&self) -> (Vec3, Vec3) {
        self.positions.iter().fold(
            (Vec3::splat(f32::INFINITY), Vec3::splat(f32::NEG_INFINITY)),
            |(low, high), p| {
                let p = Vec3::from_array(*p);
                (low.min(p), high.max(p))
            },
        )
    }

    /// Give only geometry emitted in this scope a vertex alpha. Shared material
    /// settings and previously emitted surfaces retain their existing opacity.
    pub(crate) fn with_opacity(&mut self, opacity: f32, emit: impl FnOnce(&mut Self)) {
        assert!(opacity.is_finite() && (0.0..=1.0).contains(&opacity));
        let first = self.colors.len();
        emit(self);
        for color in &mut self.colors[first..] {
            color[3] *= opacity;
        }
    }

    /// Isolate a new attachment surface without changing the current recipe's
    /// frame, detail or shading settings. Its triangles can be absorbed intact.
    pub(crate) fn empty_like(&self) -> Self {
        Self {
            surfaces: self.surfaces.clone(),
            xf: self.xf,
            res: self.res,
            sides_mul: self.sides_mul,
            smooth: self.smooth,
            ..Self::default()
        }
    }

    /// Take over another builder's finished triangles.
    pub(crate) fn absorb(&mut self, other: Builder) {
        self.positions.extend(other.positions);
        self.normals.extend(other.normals);
        self.colors.extend(other.colors);
        self.shades.extend(other.shades);
        self.smooth |= other.smooth;
    }

    /// Refine selected coarse triangles before a nonlinear fit, preserving
    /// their source surface and interpolating all vertex attributes. Short
    /// shared edges stay intact; a fixed depth cap bounds malformed inputs.
    /// Callers must select both sides of edges in the nonlinear region:
    /// this is local refinement, not a general watertight remesher.
    pub(crate) fn refine_for_fit(
        self,
        max_edge: f32,
        selected: impl Fn([Vec3; 3]) -> bool,
    ) -> Self {
        assert!(max_edge.is_finite() && max_edge > 0.0);
        #[derive(Clone, Copy)]
        struct Vertex {
            at: Vec3,
            normal: Vec3,
            color: Vec4,
            shade: f32,
        }
        let mut result = Self {
            surfaces: self.surfaces,
            xf: self.xf,
            res: self.res,
            sides_mul: self.sides_mul,
            smooth: self.smooth,
            ..Self::default()
        };
        for offset in (0..self.positions.len()).step_by(3) {
            let source = std::array::from_fn(|i| Vertex {
                at: Vec3::from_array(self.positions[offset + i]),
                normal: Vec3::from_array(self.normals[offset + i]),
                color: Vec4::from_array(self.colors[offset + i]),
                shade: self.shades[offset + i],
            });
            let mut pending = vec![(source, 0u8)];
            while let Some((tri, depth)) = pending.pop() {
                let edges = [(0, 1, 2), (1, 2, 0), (2, 0, 1)];
                let &(a, b, c) = edges
                    .iter()
                    .max_by(|(a, b, _), (c, d, _)| {
                        tri[*a]
                            .at
                            .distance_squared(tri[*b].at)
                            .total_cmp(&tri[*c].at.distance_squared(tri[*d].at))
                    })
                    .unwrap();
                if depth < 12
                    && selected(tri.map(|v| v.at))
                    && tri[a].at.distance_squared(tri[b].at) > max_edge * max_edge
                {
                    let middle = Vertex {
                        at: tri[a].at.lerp(tri[b].at, 0.5),
                        normal: tri[a]
                            .normal
                            .lerp(tri[b].normal, 0.5)
                            .normalize_or(tri[a].normal),
                        color: tri[a].color.lerp(tri[b].color, 0.5),
                        shade: (tri[a].shade + tri[b].shade) * 0.5,
                    };
                    pending.push(([middle, tri[b], tri[c]], depth + 1));
                    pending.push(([tri[a], middle, tri[c]], depth + 1));
                } else {
                    for v in tri {
                        result.positions.push(v.at.to_array());
                        result.normals.push(v.normal.to_array());
                        result.colors.push(v.color.to_array());
                        result.shades.push(v.shade);
                    }
                }
            }
        }
        result
    }

    /// Cut an aperture defined by the intersection of convex half spaces.
    /// Planes are in the builder's stored coordinates, with the interior
    /// satisfying normal.dot(point) <= offset. Clipping is exact on each
    /// plane and interpolates every corner attribute; no voxel remeshing or
    /// arbitrary whole-triangle deletion is needed at the opening.
    pub(crate) fn subtract_convex(mut self, planes: &[(Vec3, f32)]) -> Self {
        #[derive(Clone, Copy)]
        struct Vertex {
            at: Vec3,
            normal: Vec3,
            color: Vec4,
            shade: f32,
        }
        impl Vertex {
            fn interpolate(self, other: Self, t: f32) -> Self {
                Self {
                    at: self.at.lerp(other.at, t),
                    normal: self.normal.lerp(other.normal, t).normalize_or(self.normal),
                    color: self.color.lerp(other.color, t),
                    shade: self.shade + (other.shade - self.shade) * t,
                }
            }
        }
        let mut result = self.empty_like();
        let mut emit = |polygon: &[Vertex], clipped: bool| {
            for pair in polygon.get(1..).unwrap_or_default().windows(2) {
                if clipped
                    && (pair[0].at - polygon[0].at)
                        .cross(pair[1].at - polygon[0].at)
                        .length_squared()
                        <= 1e-24
                {
                    continue;
                }
                for v in [polygon[0], pair[0], pair[1]] {
                    result.positions.push(v.at.to_array());
                    result.normals.push(v.normal.to_array());
                    result.colors.push(v.color.to_array());
                    result.shades.push(v.shade);
                }
            }
        };
        for offset in (0..self.positions.len()).step_by(3) {
            let vertices: [Vertex; 3] = std::array::from_fn(|i| Vertex {
                at: Vec3::from_array(self.positions[offset + i]),
                normal: Vec3::from_array(self.normals[offset + i]),
                color: Vec4::from_array(self.colors[offset + i]),
                shade: self.shades[offset + i],
            });
            // Most triangles lie entirely outside at least one plane. Keep
            // their exact corner order and attributes without allocating.
            if planes
                .iter()
                .any(|(n, d)| vertices.iter().all(|v| n.dot(v.at) >= *d))
            {
                emit(&vertices, false);
                continue;
            }
            let mut inside = vertices.to_vec();
            for &(n, d) in planes {
                if inside.len() < 3 {
                    break;
                }
                let mut next = Vec::with_capacity(inside.len() + 1);
                let mut outside = Vec::with_capacity(inside.len() + 1);
                for (&a, &b) in inside.iter().zip(inside.iter().cycle().skip(1)) {
                    let da = n.dot(a.at) - d;
                    let db = n.dot(b.at) - d;
                    if da <= 0.0 {
                        next.push(a);
                    } else {
                        outside.push(a);
                    }
                    if (da < 0.0 && db > 0.0) || (da > 0.0 && db < 0.0) {
                        let cut = a.interpolate(b, da / (da - db));
                        next.push(cut);
                        outside.push(cut);
                    } else if da == 0.0 {
                        outside.push(a);
                    }
                }
                emit(&outside, true);
                inside = next;
            }
        }
        // Retain the builder's settings and invalidate any derived mesh state.
        self.positions = result.positions;
        self.normals = result.normals;
        self.colors = result.colors;
        self.shades = result.shades;
        self.contacts.clear();
        self.settled = false;
        self
    }

    /// Append recipe-local triangles through a smooth fitting map, preserving
    /// authored smooth normals and this builder's enclosing attachment frame.
    pub(crate) fn absorb_fitted(&mut self, other: Builder, fit: impl Fn(Vec3) -> Vec3) {
        self.absorb_fit_samples(other, |at| fitted_sample(at, &fit));
    }

    /// Use the same fit for all corners at an exactly shared position. A
    /// nonlinear map may be expensive; only its point and normal transform
    /// are cached, never the corner normal, pigment or shading.
    pub(crate) fn absorb_fitted_cached(&mut self, other: Builder, fit: impl Fn(Vec3) -> Vec3) {
        let mut samples: MeshMap<[u32; 3], (Vec3, Mat3)> = MeshMap::default();
        self.absorb_fit_samples(other, |at| {
            *samples
                .entry(at.to_array().map(f32::to_bits))
                .or_insert_with(|| fitted_sample(at, &fit))
        });
    }

    fn absorb_fit_samples(
        &mut self,
        other: Builder,
        mut sample: impl FnMut(Vec3) -> (Vec3, Mat3),
    ) {
        let frame = self.xf;
        let normal_frame = frame.matrix3.inverse().transpose();
        let count = other.positions.len() / 3 * 3;
        self.positions.reserve(count);
        self.normals.reserve(count);
        self.colors.reserve(count);
        self.shades.reserve(count);
        for i in 0..count {
            let (position, normal_fit) = sample(Vec3::from_array(other.positions[i]));
            let normal = (normal_fit * Vec3::from_array(other.normals[i])).normalize();
            self.positions.push(frame.transform_point3(position).to_array());
            self.normals
                .push((normal_frame * normal).normalize_or(Vec3::Y).to_array());
            self.colors.push(other.colors[i]);
            self.shades.push(other.shades[i]);
        }
        self.smooth |= other.smooth;
    }

    /// Average each vertex's normal with those of coincident vertices whose
    /// faces meet at a gentle angle, so curves shade softly and creases stay.
    fn soften(&mut self) {
        let key = |p: [f32; 3]| {
            (
                (p[0] * 2000.0).round() as i32,
                (p[1] * 2000.0).round() as i32,
                (p[2] * 2000.0).round() as i32,
            )
        };
        // One link per triangle corner replaces a separate allocation per
        // position. Prepend in reverse so traversal keeps the original order.
        let count = self.positions.len();
        let mut heads = MeshMap::with_capacity(count / 6);
        let mut next = vec![count; count];
        for (i, p) in self.positions.iter().enumerate().rev() {
            if let Some(previous) = heads.insert(key(*p), i) {
                next[i] = previous;
            }
        }
        let crease = 0.55;
        let mut members = Vec::with_capacity(8);
        let mut softened: Vec<([u32; 3], [f32; 3])> = Vec::with_capacity(8);
        for &head in heads.values() {
            // Copy just this group's inputs before overwriting its normals.
            members.clear();
            let mut corner = head;
            while corner != count {
                members.push((corner, Vec3::from_array(self.normals[corner])));
                corner = next[corner];
            }
            softened.clear();
            for &(i, own) in &members {
                let bits = own.to_array().map(f32::to_bits);
                if let Some((_, normal)) = softened.iter().find(|(input, _)| *input == bits) {
                    self.normals[i] = *normal;
                    continue;
                }
                // Repeated triangle corners have identical input normals.
                // Retain the original ordered sum for each distinct input;
                // weighting duplicates would change float accumulation.
                let sum: Vec3 = members
                    .iter()
                    .map(|&(_, face)| face)
                    .filter(|n| n.dot(own) > crease)
                    .sum();
                let normal = sum.normalize_or(own).to_array();
                softened.push((bits, normal));
                self.normals[i] = normal;
            }
        }
    }

    /// A triangle with its own vertex normals, for sculpted surfaces.
    pub(crate) fn tri_smooth(&mut self, p: [Vec3; 3], n: [Vec3; 3], colors: [Vec3; 3]) {
        self.tri_smooth_shaded(p, n, colors, [1.0; 3]);
    }

    /// Keep artist-authored pigment separate from a linear occlusion factor.
    pub(crate) fn tri_smooth_shaded(
        &mut self,
        p: [Vec3; 3],
        n: [Vec3; 3],
        colors: [Vec3; 3],
        shades: [f32; 3],
    ) {
        let normal = self.xf.matrix3.inverse().transpose();
        for k in 0..3 {
            let v = self.xf.transform_point3(p[k]);
            let m = (normal * n[k]).normalize_or(Vec3::Y);
            self.positions.push(v.to_array());
            self.normals.push(m.to_array());
            self.colors
                .push([colors[k].x, colors[k].y, colors[k].z, 1.0]);
            self.shades.push(shades[k]);
        }
    }

    pub(crate) fn tri(&mut self, p: [Vec3; 3], color: Vec3) {
        self.tri_colors(p, [color; 3]);
    }

    /// A flat triangle with independently authored vertex pigments.
    pub(crate) fn tri_colors(&mut self, p: [Vec3; 3], colors: [Vec3; 3]) {
        let p = p.map(|v| self.xf.transform_point3(v));
        let n = (p[1] - p[0]).cross(p[2] - p[0]).normalize_or_zero();
        if n == Vec3::ZERO {
            return;
        }
        for (v, c) in p.into_iter().zip(colors) {
            self.positions.push(v.to_array());
            self.normals.push(n.to_array());
            self.colors.push([c.x, c.y, c.z, 1.0]);
            self.shades.push(1.0);
        }
    }

    /// A triangle wound to face away from a point inside its solid.
    pub(crate) fn tri_out(&mut self, mut p: [Vec3; 3], inside: Vec3, color: Vec3) {
        let n = (p[1] - p[0]).cross(p[2] - p[0]);
        let centroid = (p[0] + p[1] + p[2]) / 3.0;
        if n.dot(centroid - inside) < 0.0 {
            p.swap(1, 2);
        }
        self.tri(p, color);
    }

    pub(crate) fn quad_out(&mut self, q: [Vec3; 4], inside: Vec3, color: Vec3) {
        self.tri_out([q[0], q[1], q[2]], inside, color);
        self.tri_out([q[0], q[2], q[3]], inside, color);
    }

    /// A many-sided prism (or cone, at a zero radius) from a to b.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn prism(
        &mut self,
        a: Vec3,
        b: Vec3,
        r0: f32,
        r1: f32,
        sides: usize,
        color: Vec3,
        phase: f32,
    ) {
        let sides = (sides * self.sides_mul).min(32);
        let axis = (b - a).normalize_or_zero();
        if axis == Vec3::ZERO {
            return;
        }
        let (e1, e2) = basis(axis);
        let ring = |c: Vec3, r: f32| -> Vec<Vec3> {
            (0..sides)
                .map(|k| {
                    let t = (k as f32 + phase) * TAU / sides as f32;
                    c + (e1 * t.cos() + e2 * t.sin()) * r
                })
                .collect()
        };
        let (ra, rb) = (ring(a, r0), ring(b, r1));
        let mid = (a + b) * 0.5;
        for k in 0..sides {
            let n = (k + 1) % sides;
            if r0 > 0.0 || r1 > 0.0 {
                if r0 == 0.0 {
                    self.tri_out([a, rb[k], rb[n]], mid, color);
                } else if r1 == 0.0 {
                    self.tri_out([ra[k], ra[n], b], mid, color);
                } else {
                    self.quad_out([ra[k], ra[n], rb[n], rb[k]], mid, color);
                }
            }
            if r0 > 0.0 {
                self.tri_out([a, ra[k], ra[n]], mid, color);
            }
            if r1 > 0.0 {
                self.tri_out([b, rb[k], rb[n]], mid, color);
            }
        }
    }

    pub(crate) fn cuboid(&mut self, center: Vec3, half: Vec3, rot: Quat, color: Vec3) {
        let c = |x: f32, y: f32, z: f32| center + rot * (half * Vec3::new(x, y, z));
        let faces = [
            [
                c(1., -1., -1.),
                c(1., 1., -1.),
                c(1., 1., 1.),
                c(1., -1., 1.),
            ],
            [
                c(-1., -1., -1.),
                c(-1., -1., 1.),
                c(-1., 1., 1.),
                c(-1., 1., -1.),
            ],
            [
                c(-1., 1., -1.),
                c(-1., 1., 1.),
                c(1., 1., 1.),
                c(1., 1., -1.),
            ],
            [
                c(-1., -1., -1.),
                c(1., -1., -1.),
                c(1., -1., 1.),
                c(-1., -1., 1.),
            ],
            [
                c(-1., -1., 1.),
                c(1., -1., 1.),
                c(1., 1., 1.),
                c(-1., 1., 1.),
            ],
            [
                c(-1., -1., -1.),
                c(-1., 1., -1.),
                c(1., 1., -1.),
                c(1., -1., -1.),
            ],
        ];
        for q in faces {
            self.quad_out(q, center, color);
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub(crate) fn torus(
        &mut self,
        center: Vec3,
        axis: Vec3,
        major: f32,
        minor: f32,
        segs: usize,
        sides: usize,
        color: Vec3,
    ) {
        let (e1, e2) = basis(axis);
        let point = |i: usize, j: usize| {
            let u = i as f32 * TAU / segs as f32;
            let v = j as f32 * TAU / sides as f32;
            let radial = e1 * u.cos() + e2 * u.sin();
            center + radial * major + (radial * v.cos() + axis * v.sin()) * minor
        };
        for i in 0..segs {
            let u = (i as f32 + 0.5) * TAU / segs as f32;
            let inside = center + (e1 * u.cos() + e2 * u.sin()) * major;
            for j in 0..sides {
                self.quad_out(
                    [
                        point(i, j),
                        point(i + 1, j),
                        point(i + 1, j + 1),
                        point(i, j + 1),
                    ],
                    inside,
                    color,
                );
            }
        }
    }

    /// A slab of stone or plate: a box with softly rounded edges and corners
    /// (a superellipsoid), flat across its faces. `chip` roughens the
    /// surface for weathered stone; `paint` gets the outward direction and
    /// the point, as for a painted blob.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn slab(
        &mut self,
        center: Vec3,
        half: Vec3,
        rot: Quat,
        key: u64,
        chip: f32,
        paint: &dyn Fn(Vec3, Vec3) -> Vec3,
    ) {
        let (lat, lon) = (12usize, 16usize);
        // Smaller exponents square the shape off; 0.22 leaves a soft bevel.
        let squareness = 0.22;
        let shape = |v: f32| v.signum() * v.abs().powf(squareness);
        let dir = |i: usize, j: usize| {
            let t = i as f32 / lat as f32 * std::f32::consts::PI;
            let p = (j % lon) as f32 / lon as f32 * TAU + TAU / (lon as f32 * 2.0);
            Vec3::new(t.sin() * p.cos(), t.cos(), t.sin() * p.sin())
        };
        let point = |i: usize, j: usize| {
            let d = dir(i, j);
            let wear = if i == 0 || i == lat {
                1.0
            } else {
                1.0 - rand(key, (i * lon + j % lon) as u32) * chip
            };
            center + rot * (Vec3::new(shape(d.x), shape(d.y), shape(d.z)) * half * wear)
        };
        let face = |b: &mut Self, idx: [(usize, usize); 3]| {
            let mut ps = idx.map(|(i, j)| point(i, j));
            let mut cs = idx.map(|(i, j)| paint(rot * dir(i, j), point(i, j)));
            let n = (ps[1] - ps[0]).cross(ps[2] - ps[0]);
            let centroid = (ps[0] + ps[1] + ps[2]) / 3.0;
            if n.dot(centroid - center) < 0.0 {
                ps.swap(1, 2);
                cs.swap(1, 2);
            }
            b.tri_colors(ps, cs);
        };
        for i in 0..lat {
            for j in 0..lon {
                let q = [(i, j), (i + 1, j), (i + 1, j + 1), (i, j + 1)];
                if i == 0 {
                    face(self, [q[0], q[1], q[2]]);
                } else if i == lat - 1 {
                    face(self, [q[0], q[1], q[3]]);
                } else {
                    face(self, [q[0], q[1], q[2]]);
                    face(self, [q[0], q[2], q[3]]);
                }
            }
        }
    }

    /// Scope ellipsoid sampling to the detail of one attachment, without
    /// changing how neighboring parts are tessellated or shaded.
    pub(crate) fn with_blob_resolution(
        &mut self,
        resolution: (usize, usize),
        emit: impl FnOnce(&mut Self),
    ) {
        assert!(resolution.0 >= 2 && resolution.1 >= 3);
        let previous = std::mem::replace(&mut self.res, resolution);
        emit(self);
        self.res = previous;
    }

    /// A lumpy low-poly ellipsoid.
    pub(crate) fn blob(&mut self, center: Vec3, radii: Vec3, key: u64, jitter: f32, color: Vec3) {
        self.blob_painted(center, radii, key, jitter, &|_, _| color);
    }

    /// A blob whose colour is painted per vertex: `paint` gets the unit
    /// direction from the centre and the point, and returns the colour.
    pub(crate) fn blob_painted(
        &mut self,
        center: Vec3,
        radii: Vec3,
        key: u64,
        jitter: f32,
        paint: &dyn Fn(Vec3, Vec3) -> Vec3,
    ) {
        self.blob_shaped(center, radii, key, jitter, |point| point, paint);
    }

    /// Deform the solid's points before calculating flat normals. A continuous,
    /// orientation-preserving map keeps duplicate edge points coincident.
    pub(crate) fn blob_shaped(
        &mut self,
        center: Vec3,
        radii: Vec3,
        key: u64,
        jitter: f32,
        shape: impl Fn(Vec3) -> Vec3,
        paint: &dyn Fn(Vec3, Vec3) -> Vec3,
    ) {
        let (lat, lon) = self.res;
        let dir = |i: usize, j: usize| {
            let t = i as f32 / lat as f32 * std::f32::consts::PI;
            let p = (j % lon) as f32 / lon as f32 * TAU;
            Vec3::new(t.sin() * p.cos(), t.cos(), t.sin() * p.sin())
        };
        let point = |i: usize, j: usize| {
            let wobble = if i == 0 || i == lat {
                1.0
            } else {
                1.0 + (rand(key, (i * lon + j % lon) as u32) - 0.5) * jitter
            };
            center + dir(i, j) * radii * wobble
        };
        let face = |b: &mut Self, idx: [(usize, usize); 3]| {
            let mut ps = idx.map(|(i, j)| point(i, j));
            let mut cs = idx.map(|(i, j)| paint(dir(i, j), point(i, j)));
            let n = (ps[1] - ps[0]).cross(ps[2] - ps[0]);
            let centroid = (ps[0] + ps[1] + ps[2]) / 3.0;
            if n.dot(centroid - center) < 0.0 {
                ps.swap(1, 2);
                cs.swap(1, 2);
            }
            b.tri_colors(ps.map(&shape), cs);
        };
        for i in 0..lat {
            for j in 0..lon {
                let q = [(i, j), (i + 1, j), (i + 1, j + 1), (i, j + 1)];
                if i == 0 {
                    face(self, [q[0], q[1], q[2]]);
                } else if i == lat - 1 {
                    face(self, [q[0], q[1], q[3]]);
                } else {
                    face(self, [q[0], q[1], q[2]]);
                    face(self, [q[0], q[2], q[3]]);
                }
            }
        }
    }

    /// A continuous tube swept along a path: each ring has its own
    /// elliptical radii (across x, across z), so necks, limbs and tails
    /// taper smoothly. `paint` gets the ring's outward direction, the point
    /// and how far along the path it lies (0 to 1).
    pub(crate) fn tube(
        &mut self,
        path: &[Vec3],
        radii: &[Vec2],
        sides: usize,
        paint: &dyn Fn(Vec3, Vec3, f32) -> Vec3,
    ) {
        self.tube_framed(path, radii, sides, paint, None);
    }

    /// The centerline of a painted tube, sampled with the same detail policy
    /// as its emitted rings. Attachments can use its interior without
    /// maintaining a second spline or guessing the tube's shape.
    pub(crate) fn tube_centerline(&self, path: &[Vec3], radii: &[Vec2]) -> Vec<Vec3> {
        tube_path::sample(path, radii, self.smooth, true)
            .into_iter()
            .map(|sample| sample.center)
            .collect()
    }

    /// Uniform pigment needs only the geometric curvature samples. Keep
    /// the same default carried frame as a painted tube.
    pub(crate) fn tube_uniform(
        &mut self,
        path: &[Vec3],
        radii: &[Vec2],
        sides: usize,
        color: Vec3,
    ) {
        self.tube_ends(
            path,
            radii,
            sides,
            TubePaint::Linear([color; 2]),
            None,
            TubeStyle::Closed,
        );
    }

    /// A tube whose first radius (across) starts along `across` rather than
    /// the world's x axis, for flat shapes that must lie a particular way.
    pub(crate) fn tube_framed(
        &mut self,
        path: &[Vec3],
        radii: &[Vec2],
        sides: usize,
        paint: &dyn Fn(Vec3, Vec3, f32) -> Vec3,
        across: Option<Vec3>,
    ) {
        self.tube_ends(
            path,
            radii,
            sides,
            TubePaint::Mapped(paint),
            across,
            TubeStyle::Closed,
        );
    }

    /// A closed tube with a pigment ramp along its length. Only geometric
    /// curvature requires extra rings; vertex interpolation carries the ramp.
    pub(crate) fn tube_framed_gradient(
        &mut self,
        path: &[Vec3],
        radii: &[Vec2],
        sides: usize,
        colors: [Vec3; 2],
        across: Vec3,
    ) {
        self.tube_ends(
            path,
            radii,
            sides,
            TubePaint::Linear(colors),
            Some(across),
            TubeStyle::Closed,
        );
    }

    /// A hollow garment crown's mouth must not be capped through its wearer.
    pub(crate) fn tube_open_start(
        &mut self,
        path: &[Vec3],
        radii: &[Vec2],
        sides: usize,
        paint: &dyn Fn(Vec3, Vec3, f32) -> Vec3,
    ) {
        self.tube_ends(
            path,
            radii,
            sides,
            TubePaint::Mapped(paint),
            None,
            TubeStyle::OpenStart,
        );
    }

    /// One uninterrupted stroke of fitted embroidery. Never cross a gap
    /// between strokes or move a vertex away from the fitted thread.
    pub(crate) fn thread(&mut self, path: &[Vec3], radius: f32, color: Vec3) {
        self.tube_ends(
            path,
            &vec![Vec2::splat(radius); path.len()],
            10,
            TubePaint::Mapped(&|_, _, _| color),
            None,
            TubeStyle::Thread { radius },
        );
    }

    fn tube_ends(
        &mut self,
        path: &[Vec3],
        radii: &[Vec2],
        sides: usize,
        paint: TubePaint<'_>,
        across: Option<Vec3>,
        style: TubeStyle,
    ) {
        if path.len() < 2 {
            return;
        }
        let sampled = tube_path::sample(
            path,
            radii,
            self.smooth,
            matches!(paint, TubePaint::Mapped(_)),
        );
        let n = sampled.len();
        let radius = radii
            .iter()
            .map(|r| r.max_element())
            .fold(0.0_f32, f32::max);
        let sides = tube_path::sides(sides, self.sides_mul, radius, self.smooth);
        let tangent = |i: usize| sampled[i].tangent;
        // Frames carried along the path so the rings never twist.
        let mut frames = Vec::with_capacity(n);
        let t0 = tangent(0);
        let start = across.unwrap_or(Vec3::X);
        let mut e1 = (start - t0 * start.dot(t0)).normalize_or_zero();
        if e1 == Vec3::ZERO {
            e1 = basis(t0).0;
        }
        for i in 0..n {
            let t = tangent(i);
            e1 = (e1 - t * e1.dot(t)).normalize_or(basis(t).0);
            frames.push((e1, t.cross(e1)));
        }
        let length: Vec<f32> = sampled
            .windows(2)
            .scan(0.0, |acc, w| {
                *acc += (w[1].center - w[0].center).length();
                Some(*acc)
            })
            .collect();
        let total = length.last().copied().unwrap_or(1.0).max(1e-4);
        let along = |i: usize| if i == 0 { 0.0 } else { length[i - 1] / total };
        // Adjacent triangles reuse each ring vertex and its pigment.
        let ring: Vec<Vec<(Vec3, Vec3)>> = (0..n)
            .map(|i| {
                let (a, b) = frames[i];
                let t = along(i);
                (0..sides)
                    .map(|k| {
                        let ang = k as f32 * TAU / sides as f32;
                        let dir = a * ang.cos() + b * ang.sin();
                        let at = sampled[i].center
                            + a * ang.cos() * sampled[i].radius.x
                            + b * ang.sin() * sampled[i].radius.y;
                        (at, paint.at(dir, at, t))
                    })
                    .collect()
            })
            .collect();
        let mut i = 0;
        while i + 1 < n {
            let next = match style {
                TubeStyle::Thread { radius } => next_thread_ring(&ring, i, radius),
                _ => i + 1,
            };
            let inside = (sampled[i].center + sampled[next].center) * 0.5;
            for k in 0..sides {
                let m = (k + 1) % sides;
                let quad = [(i, k), (next, k), (next, m), (i, m)];
                for tri in [[quad[0], quad[1], quad[2]], [quad[0], quad[2], quad[3]]] {
                    let mut ps = tri.map(|(r, c)| ring[r][c].0);
                    let mut cs = tri.map(|(r, c)| ring[r][c].1);
                    let normal = (ps[1] - ps[0]).cross(ps[2] - ps[0]);
                    if normal.dot((ps[0] + ps[1] + ps[2]) / 3.0 - inside) < 0.0 {
                        ps.swap(1, 2);
                        cs.swap(1, 2);
                    }
                    self.tri_colors(ps, cs);
                }
            }
            i = next;
        }
        // Close the ends.
        for (i, outward) in [(0, -tangent(0)), (n - 1, tangent(n - 1))] {
            if sampled[i].radius.x <= 0.0 || (i == 0 && matches!(style, TubeStyle::OpenStart)) {
                continue;
            }
            let center = sampled[i].center;
            let color = paint.at(outward, center, along(i));
            for k in 0..sides {
                let m = (k + 1) % sides;
                let mut ps = [center, ring[i][k].0, ring[i][m].0];
                if (ps[1] - ps[0]).cross(ps[2] - ps[0]).dot(outward) < 0.0 {
                    ps.swap(1, 2);
                }
                self.tri_colors(ps, [color; 3]);
            }
        }
    }

    /// A flat outline given thickness, in the plane of ex and ey.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn extrude(
        &mut self,
        outline: &[Vec2],
        origin: Vec3,
        ex: Vec3,
        ey: Vec3,
        thickness: f32,
        color: Vec3,
    ) {
        let mut outline = outline.to_vec();
        let area: f32 = outline
            .iter()
            .zip(outline.iter().cycle().skip(1))
            .map(|(a, b)| a.x * b.y - b.x * a.y)
            .sum();
        if area < 0.0 {
            outline.reverse();
        }
        let n = ex.cross(ey).normalize();
        let center2 = outline.iter().copied().sum::<Vec2>() / outline.len() as f32;
        let at = |v: Vec2, z: f32| origin + ex * v.x + ey * v.y + n * z;
        let h = thickness * 0.5;
        let count = outline.len();
        for k in 0..count {
            let (a, b) = (outline[k], outline[(k + 1) % count]);
            self.tri([at(center2, h), at(a, h), at(b, h)], color);
            self.tri([at(center2, -h), at(b, -h), at(a, -h)], color);
            let edge = b - a;
            let outward = ex * edge.y - ey * edge.x;
            let q = [at(a, h), at(a, -h), at(b, -h), at(b, h)];
            let inside = (q[0] + q[1] + q[2] + q[3]) * 0.25 - outward;
            self.quad_out(q, inside, color);
        }
    }

    /// Average the normals once, whether shading or finishing asks first.
    fn settle_normals(&mut self) {
        if self.smooth && !self.settled {
            self.soften();
        }
        self.settled = true;
    }

    fn finish(mut self) -> Option<Mesh> {
        if self.positions.is_empty() {
            return None;
        }
        let started = profile_builds().then(std::time::Instant::now);
        self.settle_normals();
        let soften_ms = started.map(|time| time.elapsed().as_secs_f64() * 1000.0);
        // Palette constants and their painted variations are sRGB, just like
        // Color::srgb on StandardMaterial. Vertex colours bypass that material
        // conversion, so decode them here before linear lighting/interpolation.
        // Eye glints use overbright white (1.5/1.6): preserve the linear excess
        // above display white. Apply sculpt occlusion in linear space, rather
        // than darkening pigment before gamma decoding. Alpha and material
        // emissive HDR stay unchanged.
        for (color, shade) in self.colors.iter_mut().zip(&self.shades) {
            let rgb = Vec3::new(color[0], color[1], color[2]);
            let display = rgb.min(Vec3::ONE);
            let excess = rgb - display;
            let linear = Color::srgb(display.x, display.y, display.z).to_linear();
            *color = [
                (linear.red + excess.x) * shade,
                (linear.green + excess.y) * shade,
                (linear.blue + excess.z) * shade,
                color[3],
            ];
        }
        for (color, contact) in self.colors.iter_mut().zip(&self.contacts) {
            // Opacity never exceeds one, so a value above it marks a solid
            // part and says how its light is hidden or gathered.
            color[3] = 3.0 - contact;
        }
        let color_done_ms = started.map(|time| time.elapsed().as_secs_f64() * 1000.0);
        // Share only complete, bit-identical final vertices. Position alone
        // cannot identify a vertex: creases and painted edges need distinct
        // normals or colours even when they occupy the same point.
        let count = self.positions.len();
        let mut unique: MeshMap<[u32; 10], u32> = MeshMap::with_capacity(count / 5);
        let mut indices = Vec::with_capacity(count);
        let mut unique_count = 0usize;
        for i in 0..count {
            let position = self.positions[i];
            let normal = self.normals[i];
            let color = self.colors[i];
            let bits = [
                position[0].to_bits(),
                position[1].to_bits(),
                position[2].to_bits(),
                normal[0].to_bits(),
                normal[1].to_bits(),
                normal[2].to_bits(),
                color[0].to_bits(),
                color[1].to_bits(),
                color[2].to_bits(),
                color[3].to_bits(),
            ];
            let index = *unique.entry(bits).or_insert_with(|| {
                let index = unique_count as u32;
                // First occurrences retain their original order. Compact in
                // place; this slot never reaches ahead of the read cursor.
                self.positions[unique_count] = position;
                self.normals[unique_count] = normal;
                self.colors[unique_count] = color;
                unique_count += 1;
                index
            });
            indices.push(index);
        }
        drop(unique);
        self.positions.truncate(unique_count);
        self.normals.truncate(unique_count);
        self.colors.truncate(unique_count);
        self.positions.shrink_to_fit();
        self.normals.shrink_to_fit();
        self.colors.shrink_to_fit();
        // First occurrences are numbered densely from zero. Choose the width
        // after sharing vertices, even when the triangle stream itself is long.
        let indices = compact_indices(indices, unique_count);
        let reuse_ms = started
            .map(|time| time.elapsed().as_secs_f64() * 1000.0 - color_done_ms.unwrap_or(0.0));
        let mesh = crate::graphics::painted_triangles(self.positions, self.normals, self.colors)
            .with_inserted_indices(indices);
        if let Some(started) = started {
            let total_ms = started.elapsed().as_secs_f64() * 1000.0;
            eprintln!(
                "3d_mesh_finish vertices={count} unique_vertices={unique_count} smooth={} ms={total_ms:.3} soften_ms={:.3} reuse_ms={:.3} color_mesh_ms={:.3} index_bytes={}",
                self.smooth,
                soften_ms.unwrap_or(0.0),
                reuse_ms.unwrap_or(0.0),
                total_ms - soften_ms.unwrap_or(0.0) - reuse_ms.unwrap_or(0.0),
                mesh.get_index_buffer_bytes().unwrap().len(),
            );
        }
        Some(mesh)
    }
}

/// Select the width from the addressable vertices, not the number of corners.
pub(crate) fn compact_indices(indices: Vec<u32>, vertices: usize) -> Indices {
    if vertices <= usize::from(u16::MAX) + 1 {
        debug_assert!(indices.iter().all(|&i| (i as usize) < vertices));
        Indices::U16(indices.into_iter().map(|index| index as u16).collect())
    } else {
        Indices::U32(indices)
    }
}

#[cfg(test)]
mod scoped_opacity_tests {
    use super::*;

    #[test]
    fn smoothing_preserves_ordered_corner_weights_and_crease_boundaries() {
        let mut b = Builder::default();
        // Interleave groups, straddle rounding boundaries, and include a
        // high-valence fan with repeated normals and a hard back face.
        for i in 0..137 {
            let x = [-0.00026, -0.00024, 0.00024, 0.00026, 0.00051][i % 5];
            let n = match i % 7 {
                0 => Vec3::NEG_Y,
                1 | 2 => Vec3::Y,
                3 => Vec3::new(0.835_164_67, 0.55, 0.0),
                _ => Vec3::new((i as f32).sin(), 1.0, 0.3).normalize(),
            };
            b.positions.push([x, 0.0, 0.0]);
            b.normals.push(n.to_array());
        }
        b.positions.push([0.0, 0.0, 1.0]);
        b.normals.push(Vec3::ZERO.to_array());
        let original = b.normals.clone();
        b.soften();
        let key = |p: [f32; 3]| p.map(|v| (v * 2000.0).round() as i32);
        for (i, &normal) in original.iter().enumerate() {
            let own = Vec3::from_array(normal);
            let sum: Vec3 = b
                .positions
                .iter()
                .zip(&original)
                .filter(|(p, _)| key(**p) == key(b.positions[i]))
                .map(|(_, n)| Vec3::from_array(*n))
                .filter(|n| n.dot(own) > 0.55)
                .sum();
            assert_eq!(
                b.normals[i].map(f32::to_bits),
                sum.normalize_or(own).to_array().map(f32::to_bits),
                "corner {i}"
            );
        }
    }

    #[test]
    fn upload_uses_the_smallest_lossless_index_width_after_vertex_sharing() {
        for distinct in [65_537usize, 65_536, 3] {
            let mut b = Builder::default();
            let count = 65_538;
            for i in 0..count {
                b.positions.push([(i % distinct) as f32, 0., 0.]);
                b.normals.push(Vec3::Y.to_array());
                b.colors.push([1.; 4]);
                b.shades.push(1.);
            }
            let mesh = b.finish().unwrap();
            let indices = mesh.indices().unwrap();
            assert_eq!(mesh.count_vertices(), distinct);
            assert!(indices.iter().eq((0..count).map(|i| i % distinct)));
            let width = if distinct > 65_536 { 4 } else { 2 };
            assert_eq!(mesh.get_index_buffer_bytes().unwrap().len(), count * width);
        }
    }

    #[test]
    fn glass_opacity_preserves_other_geometry_and_survives_mesh_upload() {
        let mut b = Builder::default();
        let triangle = [Vec3::ZERO, Vec3::X, Vec3::Y];
        b.tri(triangle, Vec3::ONE);
        b.with_opacity(0.25, |b| b.tri(triangle.map(|v| v + Vec3::Z), Vec3::ONE));
        b.tri(triangle.map(|v| v + Vec3::Z * 2.0), Vec3::ONE);
        let mesh = b.finish().unwrap();
        let Some(bevy::mesh::VertexAttributeValues::Float32x4(colors)) =
            mesh.attribute(Mesh::ATTRIBUTE_COLOR)
        else {
            panic!("vertex colors missing")
        };
        assert_eq!(colors.iter().filter(|c| c[3] == 0.25).count(), 3);
        assert_eq!(colors.iter().filter(|c| c[3] == 1.0).count(), 6);
    }
}

#[cfg(test)]
pub(crate) mod fitted_builder_contract_tests {
    use super::*;

    #[test]
    fn axial_strip_reserves_crossings_even_without_contained_corners() {
        let triangle = [
            Vec3::new(-2., 0., 0.),
            Vec3::new(2., 4., 0.),
            Vec3::new(2., 0., 4.),
        ];
        let mut retained = Vec::new();
        for_each_strip_vertex(
            triangle,
            |p| p.x,
            -1.,
            1.,
            |point| {
                retained.push(point);
            },
        );
        assert_eq!(retained.len(), 4);
        let expected = [
            Vec3::new(-1., 1., 0.),
            Vec3::new(1., 3., 0.),
            Vec3::new(1., 0., 3.),
            Vec3::new(-1., 0., 1.),
        ];
        assert!(expected.iter().all(|p| retained.contains(p)));
        for_each_strip_vertex(
            triangle,
            |p| p.x,
            3.,
            4.,
            |_| {
                panic!("disjoint strip has no vertices");
            },
        );
    }

    #[test]
    fn scoped_apertures_preserve_earlier_layers_and_transform_local_planes() {
        let mut parts = Parts::default();
        let frame = Affine3A::from_scale_rotation_translation(
            Vec3::new(1.25, 0.85, 1.4),
            Quat::from_rotation_z(0.47),
            Vec3::new(0.2, -0.3, 0.4),
        );
        parts.set_transform(frame);
        let tri = [Vec3::ZERO, Vec3::X * 4., Vec3::Y * 4.];
        parts.matte.tri(tri, Vec3::X);
        parts.skin.tri(tri, Vec3::Y);
        let anatomy = parts.skin.positions.clone();
        let prefix = parts.matte.positions.clone();
        let aperture = vec![
            (Vec3::NEG_X, -1.),
            (Vec3::X, 2.),
            (Vec3::NEG_Y, -0.5),
            (Vec3::Y, 1.5),
        ];
        parts.with_local_apertures(&[aperture], |p| {
            p.matte.tri(tri, Vec3::Z);
            p.gold.tri(tri, Vec3::ONE);
        });
        assert_eq!(parts.skin.positions, anatomy);
        assert_eq!(&parts.matte.positions[..3], prefix.as_slice());
        for (part, start) in [(&parts.matte, 1), (&parts.gold, 0)] {
            let area: f32 = part
                .surface_triangles()
                .skip(start)
                // surface_triangles already returns local recipe coordinates.
                .map(|[a, b, c]| (b - a).cross(c - a).z * 0.5)
                .sum();
            assert!((area - 7.).abs() < 1e-4, "{area}");
        }
    }

    #[test]
    fn convex_aperture_preserves_area_orientation_and_corner_attributes() {
        // The triangle has area eight; the wholly enclosed unit rectangle
        // removes one. Affine corner attributes must survive every cut.
        let source = Builder {
            positions: vec![[0., 0., 0.], [4., 0., 0.], [0., 4., 0.]],
            normals: vec![Vec3::Z.to_array(); 3],
            colors: vec![
                [0., 0., 0.3, 0.25],
                [1., 0., 0.3, 0.75],
                [0., 1., 0.3, 0.25],
            ],
            shades: vec![0.2, 0.6, 1.0],
            ..Default::default()
        };
        let planes = [
            (Vec3::NEG_X, -1.),
            (Vec3::X, 2.),
            (Vec3::NEG_Y, -0.5),
            (Vec3::Y, 1.5),
        ];
        let cut = source.subtract_convex(&planes);
        let mut area = 0.;
        for tri in cut.surface_triangles() {
            let cross = (tri[1] - tri[0]).cross(tri[2] - tri[0]);
            assert!(cross.z > 0.);
            area += cross.z * 0.5;
            assert!(
                planes
                    .iter()
                    .any(|(n, d)| tri.iter().all(|p| n.dot(*p) >= *d - 1e-6))
            );
        }
        assert!((area - 7.0).abs() < 1e-5);
        for i in 0..cut.positions.len() {
            let [x, y, _] = cut.positions[i];
            let expected = Vec4::new(x / 4., y / 4., 0.3, 0.25 + x / 8.);
            assert!(Vec4::from_array(cut.colors[i]).abs_diff_eq(expected, 1e-6));
            assert!((cut.shades[i] - (0.2 + x / 10. + y / 5.)).abs() < 1e-6);
            assert_eq!(cut.normals[i], Vec3::Z.to_array());
        }
    }

    #[test]
    fn fit_refinement_preserves_source_surface_and_vertex_attributes() {
        let mut source = Builder::default();
        source.with_opacity(0.35, |b| {
            b.tri_smooth_shaded(
                [Vec3::ZERO, Vec3::X, Vec3::Y],
                [Vec3::Z; 3],
                [Vec3::X, Vec3::Y, Vec3::Z],
                [0.2, 0.4, 0.6],
            )
        });
        let refined = source.refine_for_fit(0.25, |_| true);
        assert!(refined.positions.len() > 3 && refined.positions.len() < 500);
        let mut area = 0.0;
        for tri in refined.positions.as_chunks::<3>().0 {
            let [a, b, c] = [tri[0], tri[1], tri[2]].map(Vec3::from_array);
            for edge in [(a, b), (b, c), (c, a)] {
                assert!(edge.0.distance(edge.1) <= 0.250001);
            }
            area += (b - a).cross(c - a).length() * 0.5;
        }
        assert!((area - 0.5).abs() < 1e-6);
        for i in 0..refined.positions.len() {
            let at = Vec3::from_array(refined.positions[i]);
            let color = Vec4::from_array(refined.colors[i]);
            assert!(at.z.abs() < 1e-7 && at.x >= 0.0 && at.y >= 0.0 && at.x + at.y <= 1.000001);
            assert!(
                color
                    .truncate()
                    .distance(Vec3::new(1.0 - at.x - at.y, at.x, at.y))
                    < 1e-6
            );
            assert!((color.w - 0.35).abs() < 1e-7);
            assert!((refined.shades[i] - (0.2 + 0.2 * at.x + 0.4 * at.y)).abs() < 1e-6);
            assert!(Vec3::from_array(refined.normals[i]).distance(Vec3::Z) < 1e-6);
        }
        let mut unselected = Builder::default();
        unselected.tri([Vec3::ZERO, Vec3::X, Vec3::Y], Vec3::ONE);
        let expected = unselected.positions.clone();
        assert_eq!(
            unselected.refine_for_fit(0.01, |_| false).positions,
            expected
        );
    }

    // Independent reference path: the pre-optimization triangle append.
    pub(crate) fn fitted_append_reference(target: &mut Builder, source: Builder, fit: impl Fn(Vec3) -> Vec3) {
        for i in (0..source.positions.len()).step_by(3) {
            let positions = std::array::from_fn(|k| Vec3::from_array(source.positions[i + k]));
            let normals = std::array::from_fn(|k| {
                let at = positions[k];
                let h = 0.0001;
                let derivative = |axis| (fit(at + axis * h) - fit(at - axis * h)) / (2.0 * h);
                let jacobian = Mat3::from_cols(
                    derivative(Vec3::X),
                    derivative(Vec3::Y),
                    derivative(Vec3::Z),
                );
                (jacobian.inverse().transpose() * Vec3::from_array(source.normals[i + k]))
                    .normalize()
            });
            target.tri_smooth_shaded(
                positions.map(&fit),
                normals,
                std::array::from_fn(|k| Vec4::from_array(source.colors[i + k]).truncate()),
                std::array::from_fn(|k| source.shades[i + k]),
            );
            let end = target.colors.len();
            for k in 0..3 {
                target.colors[end - 3 + k][3] = source.colors[i + k][3];
            }
        }
        target.smooth |= source.smooth;
    }

    fn fit_fixture() -> Builder {
        let mut source = Builder::default();
        source.with_opacity(0.43, |b| {
            b.blob(Vec3::Y * 0.1, Vec3::new(0.29, 0.41, 0.17), 18, 0.0, Vec3::X);
            b.torus(Vec3::Y * 0.1, Vec3::Y, 0.30, 0.025, 64, 8, Vec3::Z);
        });
        for (i, shade) in source.shades.iter_mut().enumerate() {
            *shade = 0.2 + 0.8 * (i % 17) as f32 / 16.0;
        }
        source
    }

    fn fit_target() -> Builder {
        let mut target = Builder::default();
        target.tri([Vec3::ZERO, Vec3::X, Vec3::Y], Vec3::ONE);
        target.xf = Affine3A::from_scale_rotation_translation(
            Vec3::new(1.1, 0.8, 1.3),
            Quat::from_rotation_y(0.44),
            Vec3::new(0.3, 0.6, -0.2),
        );
        target
    }

    fn nonlinear_fit(at: Vec3) -> Vec3 {
        let a = at.x.atan2(at.z);
        let radius = Vec2::new(at.x, at.z).length();
        let change = 0.12 * (a.cos() * at.y.sin() + at.y * at.y).abs();
        at + Vec3::new(a.sin(), 0.0, a.cos()) * change * radius
    }

    #[test]
    fn fitted_corner_samples_match_reference_even_with_different_normals() {
        for cached in [false, true] {
            let mut reference = fit_target();
            fitted_append_reference(&mut reference, fit_fixture(), nonlinear_fit);
            let mut fitted = fit_target();
            if cached {
                fitted.absorb_fitted_cached(fit_fixture(), nonlinear_fit);
            } else {
                fitted.absorb_fitted(fit_fixture(), nonlinear_fit);
            }
            assert_eq!(fitted.positions, reference.positions);
            assert_eq!(fitted.normals, reference.normals);
            assert_eq!(fitted.colors, reference.colors);
            assert_eq!(fitted.shades, reference.shades);
            assert_eq!(fitted.smooth, reference.smooth);
        }
    }

    #[test]
    #[ignore = "manual model-construction benchmark"]
    fn compare_fitted_corner_construction() {
        for nonlinear in [false, true] {
            let fit = |p: Vec3| {
                if nonlinear {
                    nonlinear_fit(p)
                } else {
                    p * Vec3::new(1.2, 0.8, 1.4)
                }
            };
            let mut times = [Vec::new(), Vec::new(), Vec::new()];
            for rep in 0..9 {
                for offset in 0..3 {
                    let mode = (rep + offset) % 3;
                    let source = fit_fixture();
                    let mut target = fit_target();
                    let started = std::time::Instant::now();
                    match mode {
                        0 => fitted_append_reference(&mut target, source, fit),
                        1 => target.absorb_fitted(source, fit),
                        _ => target.absorb_fitted_cached(source, fit),
                    }
                    times[mode].push(started.elapsed().as_micros());
                    std::hint::black_box(target);
                }
            }
            for (name, values) in ["reference", "direct", "cached"].into_iter().zip(&mut times) {
                values.sort_unstable();
                println!("nonlinear={nonlinear} mode={name} median_us={} range={values:?}", values[4]);
            }
        }
    }

    #[test]
    fn fitted_append_preserves_existing_geometry_alpha_shade_and_attachment_frame() {
        let mut target = Builder::default();
        target.tri([Vec3::ZERO, Vec3::X, Vec3::Y], Vec3::ONE);
        let previous = target.positions.clone();
        target.xf = Affine3A::from_rotation_translation(
            Quat::from_rotation_y(std::f32::consts::FRAC_PI_2),
            Vec3::new(3.0, 4.0, 5.0),
        );
        let mut source = Builder::default();
        source.with_opacity(0.35, |b| {
            b.tri_smooth_shaded(
                [Vec3::ZERO, Vec3::X, Vec3::new(0.0, 1.0, 1.0)],
                [Vec3::new(0.0, -1.0, 1.0).normalize(); 3],
                [Vec3::ONE; 3],
                [0.25, 0.5, 0.75],
            );
        });
        target.absorb_fitted(source, |p| p * Vec3::new(2.0, 3.0, 4.0));
        assert_eq!(&target.positions[..3], previous);
        for (i, expected) in [
            Vec3::new(3.0, 4.0, 5.0),
            Vec3::new(3.0, 4.0, 3.0),
            Vec3::new(7.0, 7.0, 5.0),
        ]
        .into_iter()
        .enumerate()
        {
            assert!(Vec3::from_array(target.positions[i + 3]).distance(expected) < 0.0001);
            assert!(
                Vec3::from_array(target.normals[i + 3]).distance(Vec3::new(0.6, -0.8, 0.0))
                    < 0.0005
            );
            assert!((target.colors[i + 3][3] - 0.35).abs() < 0.0001);
        }
        assert_eq!(&target.shades[3..], &[0.25, 0.5, 0.75]);
    }

    #[test]
    fn tube_paints_each_ring_vertex_and_cap_once() {
        let path = [Vec3::ZERO, Vec3::Y * 0.25, Vec3::Y];
        let sides = 8;
        let calls = std::cell::Cell::new(0);
        let mut tube = Builder::default();
        tube.tube(&path, &[Vec2::splat(0.5); 3], sides, &|dir, at, along| {
            calls.set(calls.get() + 1);
            Vec3::new(0.5 + 0.5 * dir.x, 0.5 + at.z, along)
        });
        assert_eq!(calls.get(), path.len() * sides + 2);
        let wall = 6 * sides * (path.len() - 1);
        assert_eq!(tube.colors.len(), wall + 6 * sides);
        for (i, &[x, y, z]) in tube.positions.iter().enumerate() {
            // The flat end disks use the center pigment, even at the rim.
            let expected = if i < wall {
                [0.5 + x, 0.5 + z, y, 1.0]
            } else {
                [0.5, 0.5, y, 1.0]
            };
            assert_eq!(tube.colors[i], expected);
        }
    }

    #[test]
    fn open_start_tube_retains_walls_and_tip_without_a_disk_across_the_mouth() {
        let mut tube = Builder::default();
        tube.tube_open_start(
            &[Vec3::ZERO, Vec3::Y],
            &[Vec2::splat(0.2); 2],
            16,
            &|_, _, _| Vec3::ONE,
        );
        assert!(tube.inner_surface(Vec3::Y * -0.1, Vec3::Y).unwrap().y > 0.99);
        assert!(tube.inner_surface(Vec3::Y * 0.5, Vec3::X).unwrap().x > 0.19);
        let mut closed = Builder::default();
        closed.tube(
            &[Vec3::ZERO, Vec3::Y],
            &[Vec2::splat(0.2); 2],
            16,
            &|_, _, _| Vec3::ONE,
        );
        assert!(
            closed
                .inner_surface(Vec3::Y * -0.1, Vec3::Y)
                .unwrap()
                .y
                .abs()
                < 0.0001
        );
    }
}

#[cfg(test)]
mod isolated_builder_tests {
    use super::*;

    #[test]
    fn isolated_builder_preserves_recipe_settings_and_absorbs_exact_attributes() {
        for smooth in [false, true] {
            let make = || {
                let mut b = Builder {
                    xf: Affine3A::from_scale_rotation_translation(
                        Vec3::new(1.2, 0.8, 1.1),
                        Quat::from_rotation_y(0.4),
                        Vec3::new(0.2, 0.1, -0.3),
                    ),
                    res: (7, 12),
                    sides_mul: 3,
                    smooth,
                    ..default()
                };
                b.tri([Vec3::ZERO, Vec3::X, Vec3::Y], Vec3::ONE);
                b
            };
            let emit = |b: &mut Builder| {
                b.with_opacity(0.4, |b| {
                    b.tri_smooth_shaded(
                        [Vec3::X, Vec3::Y, Vec3::Z],
                        [Vec3::Z; 3],
                        [Vec3::X, Vec3::Y, Vec3::Z],
                        [0.3, 0.6, 0.9],
                    );
                    b.blob(Vec3::Y * 0.2, Vec3::splat(0.04), 4, 0.0, Vec3::ONE);
                    b.tube(
                        &[Vec3::ZERO, Vec3::Y * 0.2],
                        &[Vec2::splat(0.01); 2],
                        8,
                        &|_, _, _| Vec3::ONE,
                    );
                });
            };
            let mut expected = make();
            emit(&mut expected);
            let mut actual = make();
            let mut isolated = actual.empty_like();
            assert!(isolated.is_empty());
            isolated.assert_same_recipe_settings(&actual);
            emit(&mut isolated);
            actual.absorb(isolated);
            actual.assert_same_recipe(&expected);
        }
    }
}
