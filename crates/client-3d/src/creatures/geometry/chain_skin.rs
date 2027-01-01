//! A closed, continuous tube for a chain of independent posed joints.
//! Ring positions, pigment coordinates and skin weights share one sample grid.
use super::*;
use bevy::mesh::{
    skinning::{SkinnedMesh, SkinnedMeshInverseBindposes},
    VertexAttributeValues,
};
use std::collections::HashMap;

const SIDES: usize = 20;
const SUBDIVISIONS: usize = 4;

#[derive(Clone, Copy)]
struct Sample {
    position: Vec3,
    normal: Vec3,
    pigment: Vec3,
    joints: [u16; 4],
    weights: [f32; 4],
}

pub(super) struct ChainSkin {
    rings: Vec<[Sample; SIDES]>,
    ends: [Sample; 2],
    inverse_bindposes: Vec<Mat4>,
}

impl ChainSkin {
    /// Build in the common parent frame. Positive joint Z faces into the
    /// chain's preceding link. End extensions stay rigid to their terminal
    /// bone and can be shaped to meet a separate head or tail attachment.
    pub(super) fn new(
        frames: &[Transform],
        radii: &[Vec2],
        end_length: f32,
        end_radius: Vec2,
        paint: impl Fn(f32, Vec2) -> Vec3,
    ) -> Self {
        assert!(frames.len() >= 2 && frames.len() == radii.len());
        let mut rings = Vec::with_capacity((frames.len() - 1) * SUBDIVISIONS + 2);
        let mut spine = 0.0;
        let make_ring =
            |center: Vec3, rotation: Quat, radius: Vec2, spine: f32, a: usize, b: usize, t: f32| {
                std::array::from_fn(|side| {
                    let angle = side as f32 * TAU / SIDES as f32;
                    let radial = Vec2::new(angle.cos(), angle.sin());
                    let normal = (radial / radius).normalize_or(Vec2::Y);
                    Sample {
                        position: center + rotation * (radial * radius).extend(0.0),
                        normal: rotation * normal.extend(0.0),
                        pigment: paint(spine, Vec2::new(radial.x, normal.y)),
                        joints: [a as u16, b as u16, 0, 0],
                        weights: [1.0 - t, t, 0.0, 0.0],
                    }
                })
            };
        for i in 0..frames.len() - 1 {
            let a = frames[i];
            let b = frames[i + 1];
            let length = a.translation.distance(b.translation);
            for row in 0..SUBDIVISIONS {
                let t = row as f32 / SUBDIVISIONS as f32;
                rings.push(make_ring(
                    a.translation.lerp(b.translation, t),
                    a.rotation.slerp(b.rotation, t),
                    radii[i].lerp(radii[i + 1], t),
                    spine + length * t,
                    i,
                    i + 1,
                    t,
                ));
            }
            spine += length;
        }
        let last = frames.len() - 1;
        let end = frames[last];
        rings.push(make_ring(
            end.translation,
            end.rotation,
            radii[last],
            spine,
            last,
            last,
            0.0,
        ));
        let tip = end.translation - end.rotation * Vec3::Z * end_length;
        rings.push(make_ring(
            tip,
            end.rotation,
            end_radius,
            spine + end_length,
            last,
            last,
            0.0,
        ));
        let cap = |i: usize, position: Vec3, normal: Vec3, pigment: Vec3| Sample {
            position,
            normal,
            pigment,
            joints: [i as u16, i as u16, 0, 0],
            weights: [1.0, 0.0, 0.0, 0.0],
        };
        Self {
            ends: [
                cap(
                    0,
                    frames[0].translation,
                    frames[0].rotation * Vec3::Z,
                    paint(0.0, Vec2::ZERO),
                ),
                cap(
                    last,
                    tip,
                    end.rotation * Vec3::NEG_Z,
                    paint(spine + end_length, Vec2::ZERO),
                ),
            ],
            rings,
            inverse_bindposes: frames.iter().map(|f| f.to_matrix().inverse()).collect(),
        }
    }

    pub(super) fn emit(&self, builder: &mut Builder) {
        let mut tri = |samples: [Sample; 3]| {
            builder.tri_smooth(
                samples.map(|v| v.position),
                samples.map(|v| v.normal),
                samples.map(|v| v.pigment),
            );
        };
        for pair in self.rings.windows(2) {
            for side in 0..SIDES {
                let next = (side + 1) % SIDES;
                let (a, b, c, d) = (pair[0][side], pair[1][side], pair[1][next], pair[0][next]);
                tri([a, b, c]);
                tri([a, c, d]);
            }
        }
        // The distinct caps are buried in the neighboring head/attachment or
        // taper to the end of the tail. Match the identical ring weights.
        for side in 0..SIDES {
            let next = (side + 1) % SIDES;
            let mut a = self.rings[0][side];
            let mut b = self.rings[0][next];
            a.normal = self.ends[0].normal;
            b.normal = self.ends[0].normal;
            tri([self.ends[0], a, b]);
            let ring = self.rings.last().unwrap();
            a = ring[side];
            b = ring[next];
            a.normal = self.ends[1].normal;
            b.normal = self.ends[1].normal;
            tri([self.ends[1], b, a]);
        }
    }

    pub(super) fn bind(&self, mesh: &mut Mesh) {
        let key = |p: Vec3| p.to_array().map(|x| if x == 0.0 { 0 } else { x.to_bits() });
        let mut samples = HashMap::with_capacity(self.rings.len() * SIDES + 2);
        for sample in self.rings.iter().flatten().chain(&self.ends) {
            let old = samples.insert(key(sample.position), (sample.joints, sample.weights));
            debug_assert!(old.is_none_or(|prior| prior == (sample.joints, sample.weights)));
        }
        let Some(VertexAttributeValues::Float32x3(positions)) =
            mesh.attribute(Mesh::ATTRIBUTE_POSITION)
        else {
            panic!("chain positions")
        };
        let (indices, weights): (Vec<_>, Vec<_>) =
            positions.iter().map(|p| samples[&key((*p).into())]).unzip();
        mesh.insert_attribute(
            Mesh::ATTRIBUTE_JOINT_INDEX,
            VertexAttributeValues::Uint16x4(indices),
        );
        mesh.insert_attribute(Mesh::ATTRIBUTE_JOINT_WEIGHT, weights);
    }

    /// Bind the same cached geometry to the particular actor's skeleton.
    /// A conservative parent-local bound includes every possible centerline.
    pub(super) fn attach(
        &self,
        kit: &mut Kit,
        parent: Entity,
        joints: &[Entity],
        model: Model,
        reach: f32,
    ) {
        use bevy::camera::{primitives::Aabb, visibility::DynamicSkinnedMeshBounds};
        let mut entities = Vec::new();
        for part in model.parts {
            let entity = kit
                .commands
                .spawn((
                    Mesh3d(part.mesh),
                    MeshMaterial3d(part.material),
                    Transform::IDENTITY,
                    DynamicSkinnedMeshBounds,
                    Aabb::from_min_max(Vec3::splat(-reach), Vec3::splat(reach)),
                ))
                .id();
            kit.commands.entity(parent).add_child(entity);
            entities.push(entity);
        }
        let binds = self.inverse_bindposes.clone();
        let joints = joints.to_vec();
        kit.commands.queue(move |world: &mut World| {
            let inverse_bindposes = world
                .get_resource_or_init::<Assets<SkinnedMeshInverseBindposes>>()
                .add(SkinnedMeshInverseBindposes::from(binds));
            for entity in entities {
                world.entity_mut(entity).insert(SkinnedMesh {
                    inverse_bindposes: inverse_bindposes.clone(),
                    joints: joints.clone(),
                });
            }
        });
    }
}
