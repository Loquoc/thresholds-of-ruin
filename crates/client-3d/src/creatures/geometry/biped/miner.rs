//! The miner's badge is part of the moving hide panel.
use super::*;
use bevy::prelude::Vec3 as V;

fn panel(p: &mut Parts, f: &Figure) {
    let hide = V::new(0.874, 0.659, 0.397);
    let ink = LEATHER * 0.53;
    let r = f.body.pelvis_radii();
    let at = |u: f32, t: f32| {
        let cut =
            (0.337 - 0.08 * u.abs() - 0.033 * (u * 9.).sin().abs()) * if f.fem { 0.94 } else { 1. };
        V::new(
            u * 0.112 * (1. - 0.66 * t * t),
            0.025 - cut * t,
            r.z + 0.031 + 0.107 * (t * 1.96).sin() + 0.009 * (u * 7.).cos() * t,
        )
    };
    for i in 0..24 {
        let u = i as f32 / 12. - 1.;
        let v = u + 1. / 12.;
        for j in 0..10 {
            let t = j as f32 * 0.1;
            let q = [at(u, t), at(v, t), at(v, t + 0.1), at(u, t + 0.1)];
            p.matte
                .quad_out(q, V::ZERO, hide * (0.91 + 0.073 * (u * 7.).cos()));
            p.matte.quad_out(q, V::Z, hide * 0.62);
        }
    }
    // Trace the handles and beaks on the same folded surface.
    for s in [-1., 1.] {
        let line = |u, t| at(u, t) + V::Z * 0.009;
        for i in 0..9 {
            let handle = |n: f32| line(s * (0.48 - 0.102 * n), 0.245 + 0.035 * n);
            let blade = |n: f32| line(s * (0.23 + 0.048 * n), 0.147 + 0.018 * n + 0.0012 * n * n);
            let n = i as f32;
            p.matte
                .prism(handle(n), handle(n + 1.), 0.007, 0.007, 5, ink, 0.);
            p.matte
                .prism(blade(n), blade(n + 1.), 0.009, 0.009, 5, ink, 0.);
        }
    }
}
pub(super) fn attach(kit: &mut Kit, f: &Figure, hips: Entity) {
    let gear = &f.look.equipment;
    if gear.body.is_none() {
        kit.drape(
            hips,
            Transform::IDENTITY,
            Drape::Skirt(0.335),
            "pick-apron",
            |p| panel(p, f),
        );
    }
    for (side, j) in [(1., J::ForeL), (-1., J::ForeR)] {
        if gear.hands.is_some() || gear.shirt.is_some() || gear.body.is_some() {
            continue;
        }
        let parent = kit.rig.joint(j).expect("miner forearm");
        kit.attach(
            parent,
            Transform::IDENTITY,
            &format!("miner-wrap{side}"),
            |p| {
                for i in 0..3 {
                    let t = i as f32;
                    let c = -V::Y * (0.178 + 0.035 * t) * f.arm_len;
                    let r = (0.069 - 0.006 * t) * f.build;
                    p.matte.prism(
                        c - V::Y * 0.018,
                        c + V::Y * 0.018,
                        r,
                        r + 0.004,
                        14,
                        LEATHER * (0.63 + t * 0.092),
                        0.,
                    );
                    p.gold
                        .blob(c + V::Z * r, V::splat(0.007), 3, 0., f.look.trim);
                }
            },
        );
    }
}
#[test]
fn dungeon_miner_panel_follows_the_wearers_waist() {
    for woman in [false, true] {
        let l = Look::preview_adjusted(CreatureModel::Imp, 7, |v| v.woman = woman);
        let f = Figure::resolve(HumanoidBody::resolve(&l), &l);
        let mut p = Parts::default();
        panel(&mut p, &f);
        let front = f.body.pelvis_radii().z;
        assert!(p
            .matte
            .surface_triangles()
            .flatten()
            .all(|v| v.is_finite() && v.z > front));
        assert_eq!(f.outfit.bodice.cover == Cover::Bikini, woman);
    }
}
