//! Belt-hung bolt case and ragged goblin hides.
use super::*;
use bevy::prelude::Vec3 as V;

fn bolts(p: &mut Parts, r: V, hide: V, metal: V) {
    let rim = V::new(r.x + 0.047, 0.039, -0.079);
    let axis = V::new(-0.14, 1., -0.47).normalize();
    let base = rim - axis * 0.26;
    p.matte.prism(base, rim, 0.047, 0.07, 14, hide, 0.);
    for t in [0.06, 0.72, 0.98] {
        p.gold.torus(
            base.lerp(rim, t),
            axis,
            0.047 + 0.023 * t,
            0.006,
            16,
            4,
            metal,
        );
    }
    for i in 0..5 {
        let angle = i as f32 * TAU / 5.;
        let start = rim + V::new(angle.cos(), 0., angle.sin()) * 0.039 - axis * 0.035;
        let tip = start + axis * (0.14 + 0.014 * (i % 3) as f32);
        p.matte.prism(start, tip, 0.007, 0.007, 7, hide * 1.7, 0.);
        for side in [-1., 1.] {
            let n = V::X * side * 0.011;
            p.matte.prism(
                tip - axis * 0.055,
                tip + n,
                0.004,
                0.011,
                5,
                BONE * 0.85,
                0.,
            );
        }
    }
}

fn tails(p: &mut Parts, r: V, cloth: V) {
    for s in [-1., 1.] {
        let sample = |i: usize, j: usize| {
            let u = i as f32 / 12. - 1.;
            let t = j as f32 / 6.;
            let fold = (u * 12.).cos();
            V::new(
                u * 0.118 * (1. - 0.32 * t),
                0.023 - t * (0.361 - 0.082 * u.abs() + 0.023 * fold),
                s * (r.z + 0.044 + 0.092 * (t * 2.).sin() + 0.01 * fold * t - 0.019 * u * u),
            )
        };
        for i in 0..24 {
            for j in 0..6 {
                p.matte.quad_out(
                    [
                        sample(i, j),
                        sample(i + 1, j),
                        sample(i + 1, j + 1),
                        sample(i, j + 1),
                    ],
                    V::ZERO,
                    cloth * (0.93 + 0.09 * (i as f32).cos()),
                );
            }
        }
    }
}

pub(super) fn attach(kit: &mut Kit, f: &Figure, hips: Entity) {
    let gear = &f.look.equipment;
    if gear.body.is_some() {
        return;
    }
    let dye = f.look.livery.unwrap_or_default();
    let hide = dye.leather.map_or(LEATHER * 0.65, insignia::rgb);
    let metal = dye.trim.map_or(GILT, insignia::rgb);
    let elf = f.look.model == CreatureModel::DarkElf;
    let r = f.body.pelvis_radii();
    if elf {
        if gear.back.is_none() {
            kit.attach(hips, Transform::IDENTITY, "bolt-case", |p| {
                bolts(p, r, hide, metal)
            });
        }
    } else {
        let cloth = dye
            .primary
            .map_or(V::new(0.56, 0.245, 0.114), insignia::rgb);
        kit.drape(
            hips,
            Transform::IDENTITY,
            Drape::Skirt(0.36),
            "torn-hide",
            |p| tails(p, r, cloth),
        );
    }
}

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
            let r = f.body.pelvis_radii();
            if model == CreatureModel::DarkElf {
                bolts(&mut p, r, LEATHER, GILT)
            } else {
                tails(&mut p, r, LEATHER)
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
