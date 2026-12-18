//! A dropped shield keeps its fitted artwork and rests face up on its handle.
use super::*;
use tor_protocol::livery::Livery;

pub(super) fn on_ground(mark: Option<Livery>) -> Parts {
    let mut parts = Parts::default();
    crate::creatures::shield_mesh(&mut parts, mark);
    // Worn +Z becomes ground +Y. Measure the back of the actual grip once
    // per cached finish so the straps cannot sink into the floor.
    let mut builders = parts.all_builders_mut();
    let back = builders
        .iter()
        .flat_map(|b| &b.positions)
        .map(|v| v[2])
        .fold(f32::INFINITY, f32::min);
    for builder in &mut builders {
        for point in &mut builder.positions {
            let [x, y, z] = *point;
            *point = [x, z - back, -y];
        }
        for normal in &mut builder.normals {
            let [x, y, z] = *normal;
            *normal = [x, z, -y];
        }
    }
    parts
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dropped_shield_livery_keeps_every_worn_surface_and_rests_on_the_floor() {
        for mark in std::iter::once(None).chain(Livery::PRESETS.map(|(_, mark)| Some(mark))) {
            let mut worn = Parts::default();
            crate::creatures::shield_mesh(&mut worn, mark);
            let dropped = on_ground(mark);
            let mut low = f32::INFINITY;
            let mut high = f32::NEG_INFINITY;
            for (a, b) in worn.all_builders().into_iter().zip(dropped.all_builders()) {
                assert_eq!(a.colors, b.colors);
                assert_eq!(a.positions.len(), b.positions.len());
                for (source, target) in a.positions.iter().zip(&b.positions) {
                    assert_eq!([source[0], -source[1]], [target[0], target[2]]);
                    low = low.min(target[1]);
                    high = high.max(target[1]);
                }
                for (source, target) in a.normals.iter().zip(&b.normals) {
                    assert_eq!([source[0], source[2], -source[1]], *target);
                }
            }
            assert_eq!(low, 0.);
            assert!(high > 0. && high.is_finite());
        }
    }

    #[test]
    fn shield_livery_cache_reuses_the_finish_without_recoloring_captured_gear() {
        let mut materials = Assets::default();
        let mut meshes = Assets::default();
        let mut library = PropLibrary::new(PropMaterials::new(&mut materials));
        let ids = |m: Model| m.parts.iter().map(|p| p.mesh.id()).collect::<Vec<_>>();
        let crimson = ItemSurface::Shield(Livery::CRIMSON);
        let royal = ItemSurface::Shield(Livery::ROYAL);
        let first = ids(library.ground_item_surface(Kind::Shield, crimson, &mut meshes));
        assert!(!first.is_empty());
        assert_ne!(
            first,
            ids(library.ground_item_surface(Kind::Shield, royal, &mut meshes))
        );
        assert_ne!(first, ids(library.ground_item(Kind::Shield, &mut meshes)));
        assert_eq!(
            first,
            ids(library.item_surface(Kind::Shield, crimson, &mut meshes))
        );
    }
}
