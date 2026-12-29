//! Read one joint's rendered geometry, including its owned soft-skin frames.
use crate::creatures::Rig;
use bevy::{math::Affine3A, prelude::*};
use std::collections::HashSet;

pub(super) struct JointMesh<'a> {
    pub mesh: &'a Mesh,
    pub entity: Entity,
    pub transform: Affine3A,
}

pub(super) fn joint_meshes<'a>(
    world: &World,
    rig: &Rig,
    meshes: &'a Assets<Mesh>,
    joint: Entity,
) -> Vec<JointMesh<'a>> {
    // Attachment frames belong to this joint; other animated joints and drapes
    // own separate surfaces and must not fill a missing patch in this one.
    let boundaries: HashSet<_> = rig
        .joints
        .iter()
        .flatten()
        .copied()
        .chain(rig.drapes.iter().map(|(entity, _)| *entity))
        .collect();
    let mut pending = vec![(joint, Affine3A::IDENTITY)];
    let mut output = Vec::new();
    while let Some((parent, frame)) = pending.pop() {
        let Some(children) = world.get::<Children>(parent) else {
            continue;
        };
        for child in children.iter() {
            if boundaries.contains(&child) {
                continue;
            }
            let transform = frame
                * world
                    .get::<Transform>(child)
                    .map_or(Affine3A::IDENTITY, Transform::compute_affine);
            if let Some(mesh) = world.get::<Mesh3d>(child).and_then(|m| meshes.get(&m.0)) {
                output.push(JointMesh {
                    mesh,
                    entity: child,
                    transform,
                });
            }
            pending.push((child, transform));
        }
    }
    output
}

/// A front ray through an actual emitted triangle, not its analytic recipe.
/// Return the interpolated depth at the projected XY point, if covered.
pub(in crate::creatures) fn front_ray_depth(triangle: [Vec3; 3], at: Vec2) -> Option<f32> {
    let [a, b, c] = triangle.map(Vec3::truncate);
    if at.cmplt(a.min(b).min(c) - Vec2::splat(1e-7)).any()
        || at.cmpgt(a.max(b).max(c) + Vec2::splat(1e-7)).any()
    {
        return None;
    }
    let cross = |a: Vec2, b: Vec2| a.x * b.y - a.y * b.x;
    let d = cross(b - a, c - a);
    if d.abs() < 1e-12 {
        return None;
    }
    let v = cross(at - a, c - a) / d;
    let w = cross(b - a, at - a) / d;
    (v >= -1e-5 && w >= -1e-5 && v + w <= 1.00001)
        .then_some(triangle[0].z * (1.0 - v - w) + triangle[1].z * v + triangle[2].z * w)
}

fn segment_distance(p: Vec3, a: Vec3, b: Vec3) -> f32 {
    let edge = b - a;
    let length = edge.length_squared();
    if length <= 1e-18 {
        p.distance(a)
    } else {
        p.distance(a + edge * ((p - a).dot(edge) / length).clamp(0.0, 1.0))
    }
}

/// Independent closest-point distance to an actual emitted triangle.
pub(in crate::creatures) fn triangle_distance(p: Vec3, tri: [Vec3; 3]) -> f32 {
    let [a, b, c] = tri;
    let n = (b - a).cross(c - a);
    let edges = [(a, b), (b, c), (c, a)];
    if n.length_squared() > 1e-18 {
        let q = p - n * (p - a).dot(n) / n.length_squared();
        if edges
            .iter()
            .all(|&(u, v)| (v - u).cross(q - u).dot(n) >= -1e-14)
        {
            return p.distance(q);
        }
    }
    edges
        .into_iter()
        .map(|(a, b)| segment_distance(p, a, b))
        .fold(f32::INFINITY, f32::min)
}
