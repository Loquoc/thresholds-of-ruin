//! Publish evaluated poses without changing their values, clocks or ownership.
//! Keep the whole Transform: composition owns scale, not the animation pose.
use bevy::mesh::VertexAttributeValues;
use bevy::prelude::*;

pub(in crate::creatures) const DISTANT_TOLERANCE: f32 = 0.003;

// Compare against the last published vertices so small changes accumulate.
// The caller supplies the maximum displacement in scaled mesh space.
pub(in crate::creatures) fn within_tolerance(
    mesh: &Mesh,
    scale: Vec3,
    points: &[[f32; 3]],
    tolerance: f32,
) -> bool {
    let Some(VertexAttributeValues::Float32x3(current)) = mesh.attribute(Mesh::ATTRIBUTE_POSITION)
    else {
        return false;
    };
    points_within_tolerance(current, scale, points, tolerance)
}

pub(in crate::creatures) fn points_within_tolerance(
    current: &[[f32; 3]],
    scale: Vec3,
    points: &[[f32; 3]],
    tolerance: f32,
) -> bool {
    current.len() == points.len()
        && current.iter().zip(points).all(|(a, b)| {
            ((Vec3::from_array(*a) - Vec3::from_array(*b)) * scale).length_squared()
                <= tolerance * tolerance
        })
}

pub(super) fn joint(transform: &mut Mut<Transform>, translation: Vec3, rotation: Quat) {
    let next = Transform {
        translation,
        rotation,
        ..**transform
    };
    transform.set_if_neq(next);
}

pub(in crate::creatures) fn rotation(transform: &mut Mut<Transform>, rotation: Quat) {
    let next = Transform {
        rotation,
        ..**transform
    };
    transform.set_if_neq(next);
}

/// Check the published shading against the oriented surface at each index.
/// Coincident vertices on opposite sides of a crease must stay independent.
#[cfg(test)]
pub(in crate::creatures) fn assert_deformed_normals<'a>(meshes: impl Iterator<Item = &'a Mesh>) {
    let mut tiny = 0;
    let mut creases = 0;
    for mesh in meshes {
        let positions = mesh
            .attribute(Mesh::ATTRIBUTE_POSITION)
            .unwrap()
            .as_float3()
            .unwrap();
        let normals = mesh
            .attribute(Mesh::ATTRIBUTE_NORMAL)
            .unwrap()
            .as_float3()
            .unwrap();
        assert_eq!(positions.len(), normals.len());
        let mut areas = vec![Vec3::ZERO; positions.len()];
        let mut small = vec![true; positions.len()];
        let indices: Vec<_> = mesh.indices().unwrap().iter().collect();
        for &[a, b, c] in indices.as_chunks::<3>().0 {
            let [x, y, z] = [a, b, c].map(|i| Vec3::from_array(positions[i]));
            let face = (y - x).cross(z - x);
            for (i, u, v) in [(a, y - x, z - x), (b, x - y, z - y), (c, x - z, y - z)] {
                areas[i] += face;
                // Bevy's angle weighting skips a corner below this threshold.
                small[i] &= u.length_squared() * v.length_squared() <= f32::EPSILON;
            }
        }
        let mut by_position = std::collections::HashMap::new();
        for (i, area) in areas.into_iter().enumerate() {
            let normal = Vec3::from_array(normals[i]);
            assert!(normal.is_finite());
            let Some(expected) = area.try_normalize() else {
                continue;
            };
            tiny += usize::from(small[i]);
            assert!(
                normal.is_normalized(),
                "vertex {i} has normal {normal:?}, tiny={}",
                small[i]
            );
            assert!(normal.dot(expected) > 0.999, "wrong normal at {i}");
            if let Some(other) = by_position.insert(positions[i].map(f32::to_bits), normal) {
                creases += usize::from(normal.dot(other) < 0.95);
            }
        }
    }
    assert!(tiny > 0, "fixture must exercise fine triangles");
    assert!(creases > 0, "fixture must exercise split normals");
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tracked(initial: Transform) -> (World, Entity) {
        let mut world = World::new();
        let entity = world.spawn(initial).id();
        world.increment_change_tick();
        world.clear_trackers();
        (world, entity)
    }

    #[test]
    fn identical_joint_pose_does_not_mark_transform_changed() {
        let initial = Transform::from_xyz(0.1, 2.0, -0.4)
            .with_rotation(Quat::from_rotation_y(0.37))
            .with_scale(Vec3::new(0.7, 1.3, 0.9));
        let (mut world, entity) = tracked(initial);
        let mut transform = world.get_mut::<Transform>(entity).unwrap();
        assert!(!transform.is_changed());
        joint(&mut transform, initial.translation, initial.rotation);
        assert_eq!(*transform, initial);
        assert!(
            !transform.is_changed(),
            "unchanged pose must not dirty its hierarchy"
        );
    }

    #[test]
    fn identical_drape_rotation_does_not_mark_transform_changed() {
        let initial = Transform::from_xyz(1.0, 2.0, 3.0)
            .with_rotation(Quat::from_rotation_x(0.4))
            .with_scale(Vec3::splat(1.7));
        let (mut world, entity) = tracked(initial);
        let mut transform = world.get_mut::<Transform>(entity).unwrap();
        rotation(&mut transform, initial.rotation);
        assert_eq!(*transform, initial);
        assert!(!transform.is_changed());
    }

    #[test]
    fn tiny_real_joint_change_is_published_exactly_without_touching_scale() {
        let initial = Transform::from_scale(Vec3::new(0.7, 1.3, 0.9));
        let (mut world, entity) = tracked(initial);
        let mut transform = world.get_mut::<Transform>(entity).unwrap();
        let translation = Vec3::new(1e-8, 0.0, 0.0);
        let rotation = Quat::from_rotation_x(1e-8);
        joint(&mut transform, translation, rotation);
        assert!(transform.is_changed());
        assert_eq!(transform.translation, translation);
        assert_eq!(transform.rotation, rotation);
        assert_eq!(transform.scale, initial.scale);
    }

    #[test]
    fn drape_rotation_preserves_translation_and_scale() {
        let initial = Transform::from_xyz(1.0, 2.0, 3.0).with_scale(Vec3::splat(0.3));
        let (mut world, entity) = tracked(initial);
        let mut transform = world.get_mut::<Transform>(entity).unwrap();
        let expected = Quat::from_rotation_z(-0.2);
        rotation(&mut transform, expected);
        assert!(transform.is_changed());
        assert_eq!(transform.rotation, expected);
        assert_eq!(transform.translation, initial.translation);
        assert_eq!(transform.scale, initial.scale);
    }
}
