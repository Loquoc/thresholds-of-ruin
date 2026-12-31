//! Ranger outfit geometry contracts.
use super::*;

#[test]
fn dungeon_ranger_cuts_and_hardware() {
    for model in [CreatureModel::DarkElf, CreatureModel::Goblin] {
        for woman in [true, false] {
            let l = Look::preview_adjusted(model, 7, |v| v.woman = woman);
            let o = Outfit::worn(&l);
            assert_eq!(o.baldric.is_some(), !woman);
            assert_eq!(
                o.skirt.unwrap().center_panel.is_some(),
                woman && model == CreatureModel::DarkElf
            );
            let f = Figure::resolve(HumanoidBody::resolve(&l), &l);
            let mut p = Parts::default();
            if let Some(ornament @ TorsoOrnament::CrossStraps { .. }) = o.torso_ornament {
                ornament_parts::emit(
                    &mut p,
                    ornament,
                    f.body,
                    &f.outerwear_support(),
                    &f.body_support(),
                    ornament_parts::Fit::default(),
                );
            }
            assert_eq!(p.gold.surface_triangles().next().is_some(), woman);
            if woman {
                for side in [-1., 1.] {
                    assert!(
                        p.matte
                            .surface_triangles()
                            .flatten()
                            .any(|v| v.x * side > 0.045
                                && v.y > 0.406
                                && v.y < 0.46
                                && v.z < -0.04),
                        "missing back strap on {side} for {model:?}"
                    );
                }
            }
            if model == CreatureModel::DarkElf {
                waist_parts::rear_belt(
                    &mut p,
                    f.body,
                    &f.waist_support,
                    o.details.rear_belt.expect("native belt case"),
                )
            } else {
                garment_details::hide_tails(
                    &mut p,
                    f.body,
                    &f.waist_support,
                    LEATHER,
                    outfit::BeltPanelSides::Both,
                )
            }
            assert!(p.matte.surface_triangles().count() > 30);
            assert!(p.matte.surface_triangles().flatten().all(|v| v.is_finite()));
        }
    }
}

#[test]
fn ranger_harness_clears_binding_and_retains_both_mounted_rings() {
    for model in [CreatureModel::DarkElf, CreatureModel::Goblin] {
        for build in 0..3 {
            for bust in 0..5 {
                let look = Look::preview_adjusted(model, 42, |v| {
                    v.woman = true;
                    v.build = build;
                    v.bust = bust;
                });
                let f = Figure::resolve(HumanoidBody::resolve(&look), &look);
                let support = f.outerwear_support();
                let mut p = Parts::default();
                let ornament = f.outfit.torso_ornament.expect("native harness");
                assert!(matches!(ornament, TorsoOrnament::CrossStraps { .. }));
                ornament_parts::emit(
                    &mut p,
                    ornament,
                    f.body,
                    &support,
                    &f.body_support(),
                    ornament_parts::Fit::default(),
                );
                for side in [-1., 1.] {
                    // Each fitted ring must survive across the curved chest
                    // and remain near the supporting strap, not a planar ray.
                    let ring: Vec<_> = p
                        .gold
                        .surface_triangles()
                        .flatten()
                        .filter(|v| v.x * side > 0.02)
                        .collect();
                    assert!(
                        ring.len() > 200,
                        "{model:?}, {build}, {bust}, {side}: missing ring"
                    );
                    assert!(ring.iter().all(|v| support.distance(*v) > -0.002));
                    assert!(ring.iter().any(|v| support.distance(*v) < 0.023));
                }
                let mut count = 0;
                for v in p.matte.surface_triangles().flatten() {
                    count += 1;
                    assert!(
                        support.distance(v) > BODICE_BINDING_CLEARANCE - 0.002,
                        "{model:?}, {build}, {bust}: strap penetrates bound bodice at {v:?}"
                    );
                }
                assert!(count > 600);
            }
        }
    }
}
