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

#[test]
fn miner_pack_straps_fit_composed_torso() {
    for model in [CreatureModel::Imp, CreatureModel::Human] {
        for woman in [false, true] {
            for build in 0..3 {
                for gear in [None, Some("t-shirt"), Some("breastplate")] {
                    let mut look = Look::preview_adjusted(model, 42, |v| {
                        v.woman = woman;
                        v.build = build;
                        v.bust = 4;
                    });
                    if let Some(name) = gear {
                        let mut selected = outfit::Equipment::default();
                        selected.select(name).unwrap();
                        look = look.equipped(selected);
                    }
                    let f = Figure::resolve(HumanoidBody::resolve(&look), &look);
                    let support = f.outerwear_support();
                    for side in [-1., 1.] {
                        assert!(
                            garment_details::sack_strap(f.body, &support, side).is_some(),
                            "{model:?}/{woman}/{build}/{gear:?}/{side}: continuous closed strap"
                        );
                    }
                }
            }
        }
    }
}


#[test]
fn miner_pack_can_be_removed_without_changing_bodice_support() {
    for build in 0..3 {
        let native = Look::preview_adjusted(CreatureModel::Imp, 42, |v| {
            v.woman = true;
            v.build = build;
        });
        let original = Outfit::native(&native);
        assert_eq!(original.bodice.straps, Straps::Halter);
        let mut stripped = native.clone();
        let mut recipe = original;
        recipe.details.back_accessory = None;
        stripped.outfit = Some(recipe);
        let mut restored = stripped.clone();
        restored.outfit = Some(original);
        let geometry = |look: &Look| {
            let figure = Figure::resolve(HumanoidBody::resolve(look), look);
            let mut parts = Parts::default();
            torso_parts(&mut parts, &figure);
            parts.matte
        };
        let on = geometry(&native);
        let off = geometry(&stripped);
        let again = geometry(&restored);
        assert!(on.same_pigments(&off) && off.same_pigments(&again));
        assert!(on.surface_triangles().eq(off.surface_triangles()));
        assert!(on.surface_triangles().eq(again.surface_triangles()));
    }
}


#[test]
fn transferred_bikini_band_changes_the_displayed_front_cut() {
    for model in [CreatureModel::Imp, CreatureModel::Goblin] {
        let donor = Look::preview_adjusted(model, 42, |v| v.woman = true);
        let mut recipe = Outfit::native(&donor);
        recipe.details.back_accessory = None;
        let mut fitted = Look::preview_adjusted(CreatureModel::Human, 42, |v| {
            v.woman = true;
            v.build = 1;
        });
        fitted.outfit = Some(recipe);
        let mut cups = fitted.clone();
        recipe.bodice.bikini_band = None;
        cups.outfit = Some(recipe);
        let geometry = |look: &Look| {
            let figure = Figure::resolve(HumanoidBody::resolve(look), look);
            let mut parts = Parts::default();
            torso_parts(&mut parts, &figure);
            parts.matte
        };
        let band = geometry(&fitted);
        let cups = geometry(&cups);
        let front_triangles = |builder: &Builder| {
            builder
                .surface_triangles()
                .filter(|t| t.iter().all(|p| p.z > 0.03 && (0.15..0.49).contains(&p.y)))
                .count()
        };
        assert!(
            !band.same_pigments(&cups),
            "authored band changes actual torso pigment"
        );
        assert_ne!(
            front_triangles(&band),
            front_triangles(&cups),
            "authored band changes the emitted front bindings"
        );
    }
}
