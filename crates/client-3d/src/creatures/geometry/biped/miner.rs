//! Miner outfit geometry contracts.
use super::*;

#[test]
fn dungeon_miner_panel_follows_the_wearers_waist() {
    for woman in [false, true] {
        let l = Look::preview_adjusted(CreatureModel::Imp, 7, |v| v.woman = woman);
        let f = Figure::resolve(HumanoidBody::resolve(&l), &l);
        let mut p = Parts::default();
        let Some(outfit::HipDecoration::PickApron { hide, ink }) = f.outfit.details.hip else {
            panic!("native apron");
        };
        garment_details::pick_apron(&mut p, f.body, &f.waist_support, hide, ink);
        // The raw builder uses five sides per badge prism. The composed
        // model doubles that tessellation; its separate mesh test is 2400.
        assert_eq!(p.matte.surface_triangles().count(), 960 + 36 * 5 * 4);
        assert!(
            p.matte
                .surface_triangles()
                .flatten()
                .all(|v| v.is_finite() && v.z > 0.)
        );
        assert_eq!(f.outfit.bodice.cover == Cover::Bikini, woman);
    }
}
