//! Overlapping wing-shaped shoulder plates, pointed vambraces and greaves.
use super::reaper::Finish;
use super::*;
use bevy::prelude::Vec3 as V;

fn shoulder(p: &mut Parts, dye: Finish, side: f32, b: f32) {
    for layer in [0., 1.] {
        dye.shell(p, |a, t| {
            let sweep = (t * 1.47).sin();
            let r = (0.116 + 0.021 * layer) * b * (0.19 + 0.86 * sweep);
            let tip = a.sin() * side;
            V::new(
                r * a.sin() + side * (0.026 + 0.036 * t * t),
                0.059 + 0.056 * layer - 0.127 * t * t + 0.084 * t.powi(3) * tip.max(0.)
                    - 0.071 * t * a.cos().abs().powi(5),
                1.18 * r * a.cos(),
            )
        });
    }
}

fn greave(p: &mut Parts, dye: Finish, b: f32) {
    dye.shell(p, |a, t| {
        let r = b * (0.084 + 0.019 * (t * 4.82).sin() + 0.032 * t.powi(5));
        V::new(a.sin() * r, -0.032 - 0.363 * t, a.cos() * r - 0.009)
    });
    for row in [0., 1.] {
        dye.shell(p, |a, t| {
            let ridge = a.cos().max(0.).powi(5);
            let r = b * (0.114 + 0.008 * row - 0.021 * t + 0.008 * (3. * t).sin());
            V::new(
                a.sin() * r,
                0.058 * row - 0.15 * t + ridge * (0.101 - 0.187 * t),
                a.cos() * r + 0.012,
            )
        });
    }
}

pub(super) fn attach(kit: &mut Kit, f: &Figure, hips: Entity, _torso: Entity) {
    if f.look.model != CreatureModel::DarkAngel || f.look.wardrobe != Wardrobe::Native {
        return;
    }
    let dye = Finish::of(f);
    let gear = &f.look.equipment;
    let native = gear.body.is_none() && f.outfit.robe.is_none();
    if native {
        kit.attach(hips, Transform::IDENTITY, "angel-girdle", |p| {
            reaper::belt(p, f, dye)
        });
        reaper::bindings(kit, f, dye);
        kit.drape(
            hips,
            Transform::IDENTITY,
            Drape::Skirt(0.55),
            "angel-sash",
            |p| reaper::sash(p, f, dye),
        );
    }
    let b = f.build;
    let joint = |j| kit.rig.joint(j).expect("angel uses a complete biped rig");
    let limbs = [
        (1., joint(J::ArmL), joint(J::ForeL), joint(J::ShinL)),
        (-1., joint(J::ArmR), joint(J::ForeR), joint(J::ShinR)),
    ];
    for (side, arm, fore, shin) in limbs {
        if native {
            kit.attach(
                arm,
                Transform::IDENTITY,
                &format!("angel-shoulder{side}"),
                |p| shoulder(p, dye, side, b),
            );
            if gear.hands.is_none() {
                kit.attach(
                    fore,
                    Transform::IDENTITY,
                    &format!("angel-vambrace{side}"),
                    |p| {
                        dye.shell(p, |a, t| {
                            let r = b * (0.102 - 0.039 * t + 0.018 * t.powi(4));
                            V::new(
                                a.sin() * r,
                                -0.062 - 0.218 * t
                                    + 0.048 * (1. - t) * (a.sin() * side).max(0.).powi(6),
                                a.cos() * r,
                            )
                        });
                    },
                );
            }
        }
        if reaper::boots(f) {
            kit.attach(
                shin,
                Transform::IDENTITY,
                &format!("angel-greave{side}"),
                |p| greave(p, dye, b),
            );
        }
    }
}

#[test]
fn dungeon_angel_wears_bound_plate_and_a_free_sash() {
    for woman in [false, true] {
        let look = Look::preview_adjusted(CreatureModel::DarkAngel, 7, |v| v.woman = woman);
        let body = HumanoidBody::resolve(&look);
        let f = Figure::resolve(body, &look);
        assert!(!f.has_tabard() && reaper::boots(&f) && f.outfit.skirt.is_none());
        assert!(f.outfit.baldric.is_none());
        assert_eq!(
            matches!(f.outfit.torso_ornament, Some(TorsoOrnament::Harness { .. })),
            !woman
        );
        if woman {
            let mut bodice = Parts::default();
            reaper::cuirass(&mut bodice, &f, Finish::of(&f));
            assert!(bodice
                .gold
                .surface_triangles()
                .flatten()
                .any(|v| v.y < 0.132 && v.z > 0.));
        }
        let mut belt = Parts::default();
        reaper::belt(&mut belt, &f, Finish::of(&f));
        assert!(belt
            .gold
            .surface_triangles()
            .flatten()
            .any(|v| v.z > body.pelvis_radii().z));
        let mut p = Parts::default();
        shoulder(&mut p, Finish::of(&f), 1., f.build);
        assert!(p.gold.surface_triangles().flatten().any(|v| v.x > 0.12));
    }
}
