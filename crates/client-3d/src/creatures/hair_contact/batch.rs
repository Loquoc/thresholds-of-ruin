//! Combine adjacent private locks before the worker exports a live rig.
//! Each lock keeps its own controls, constraints and publication threshold.
use super::*;

impl HairRig {
    pub(in crate::creatures) fn batch(&mut self, world: &mut World, meshes: &mut Assets<Mesh>) {
        // spawn creates one child per lock in solver order, with the same
        // local scale and conservative bounds under the same head frame.
        let Some(children) = world.get::<Children>(self.entity) else {
            return;
        };
        let nodes: Vec<_> = children.iter().collect();
        assert_eq!(nodes.len(), self.meshes.len());
        let mut start = 0;
        while start < nodes.len() {
            let first = &self.meshes[start];
            if !first.deforming {
                start += 1;
                continue;
            }
            let material = |entity| {
                world
                    .get::<MeshMaterial3d<StandardMaterial>>(entity)
                    .unwrap()
                    .0
                    .id()
            };
            let key = material(nodes[start]);
            let mut end = start + 1;
            while end < nodes.len() && self.meshes[end].deforming && material(nodes[end]) == key {
                end += 1;
            }
            if end - start > 1 {
                let handle = first.handle.clone();
                let mut merged = meshes.get(&handle).unwrap().clone();
                for lock in &self.meshes[start + 1..end] {
                    let next = meshes.get(&lock.handle).unwrap();
                    assert!(merged
                        .attributes()
                        .map(|(a, _)| a.id)
                        .eq(next.attributes().map(|(a, _)| a.id)));
                    merged.merge(next).expect("matching hair vertex layouts");
                }
                if crate::props::profile_builds() {
                    eprintln!("3d_hair_batch locks={}", end - start);
                }
                *meshes.get_mut(&handle).unwrap() = merged;
                for (lock, &entity) in self.meshes[start + 1..end]
                    .iter_mut()
                    .zip(&nodes[start + 1..end])
                {
                    debug_assert_eq!(world.get::<Mesh3d>(entity).unwrap().0, lock.handle);
                    world.despawn(entity);
                    lock.handle = handle.clone();
                }
            }
            start = end;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn batched_locks_match_separate_motion_normals_and_reuse() {
        let look = super::super::tests::long_haired_woman();
        let spawn = || crate::creatures::rogue_tests::spawn_one(&look);
        let (_, mut reference, _, mut originals) = spawn();
        let (mut world, mut live, _, mut combined) = spawn();
        let hair = live.hair.as_mut().unwrap();
        hair.batch(&mut world, &mut combined);
        let separate = reference.hair.as_mut().unwrap();
        let rest = hair.rest_frame.unwrap();
        for (angle, detail) in [
            (0.2, ContactDetail::Surface),
            (0.19, ContactDetail::Distant),
            (0.19001, ContactDetail::Distant),
            (-0.18, ContactDetail::Chains),
        ] {
            let frame = rest * Affine3A::from_rotation_x(angle);
            let update = |state: &mut HairRig, meshes: &mut Assets<Mesh>| {
                let solved = solve(state, frame, 0.06, false, detail).unwrap();
                apply(solved, meshes, detail)
            };
            assert_eq!(
                update(hair, &mut combined),
                update(separate, &mut originals)
            );
            let mut start = 0;
            for group in hair.meshes.chunk_by(|a, b| a.handle == b.handle) {
                let mesh = combined.get(&group[0].handle).unwrap();
                let locks = &separate.meshes[start..start + group.len()];
                start += group.len();
                let mut offset = 0;
                let mut expected_indices = Vec::new();
                let mut colors = Vec::new();
                for lock in locks {
                    let original = originals.get(&lock.handle).unwrap();
                    expected_indices.extend(original.indices().unwrap().iter().map(|i| i + offset));
                    offset += original.count_vertices();
                    colors.extend_from_slice(
                        original
                            .attribute(Mesh::ATTRIBUTE_COLOR)
                            .unwrap()
                            .get_bytes(),
                    );
                }
                assert!(mesh.indices().unwrap().iter().eq(expected_indices));
                assert_eq!(
                    mesh.attribute(Mesh::ATTRIBUTE_COLOR).unwrap().get_bytes(),
                    colors
                );
                for attr in [
                    Mesh::ATTRIBUTE_POSITION,
                    Mesh::ATTRIBUTE_NORMAL,
                    crate::surface::REST_POSITION,
                ] {
                    if !group[0].deforming {
                        continue;
                    }
                    let actual = mesh.attribute(attr).unwrap().as_float3().unwrap();
                    let expected = locks.iter().flat_map(|lock| {
                        originals
                            .get(&lock.handle)
                            .unwrap()
                            .attribute(attr)
                            .unwrap()
                            .as_float3()
                            .unwrap()
                    });
                    assert!(actual.iter().eq(expected), "{detail:?} {}", attr.name);
                }
            }
        }
    }
}
