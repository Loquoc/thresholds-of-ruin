//! Native crawling anatomy and the articulated colossus shell.
use super::*;
use bevy::prelude::Vec3 as V;

pub(super) fn bile(kit: &mut Kit, lift: Entity, f: &Figure) {
    let l = &f.look;
    let skin = l.skin;
    let belly = skin.lerp(V::new(1., 0.75, 0.40), 0.38);
    let breadth = 1.;
    // Low supporting folds ride the hips so the chest can heave independently.
    let hips = kit.joint(J::Hips, lift, V::Y * 0.25, "seat", |p| {
        for i in 0..3 {
            let t = i as f32;
            p.skin.blob(
                V::new(0., -0.094 + t * 0.076, -0.091),
                V::new((0.42 + t * 0.016) * breadth, 0.159, 0.411),
                10,
                0.,
                skin * (0.68 + t * 0.075),
            );
        }
        p.skin.blob(
            V::new(0., -0.038, 0.098),
            V::new(0.406 * breadth, 0.21, 0.364),
            10,
            0.,
            belly * 0.88,
        );
    });
    let torso = kit.joint(J::Torso, hips, V::Y * 0.077, "torso", |p| {
        if l.wardrobe != Wardrobe::Native
            || l.equipment.shirt.is_some()
            || l.equipment.body.is_some()
            || l.equipment.back.is_some()
        {
            fitted(p, f);
            return;
        }
        p.skin.blob(
            V::new(0., 0.16, -0.062),
            V::new(0.428 * breadth, 0.362, 0.38),
            10,
            0.,
            skin,
        );
        p.skin.blob(
            V::new(0., 0.015, 0.154),
            V::new(0.415 * breadth, 0.307, 0.355),
            12,
            0.,
            belly,
        );
        for s in [-1., 1.] {
            p.skin.blob(
                V::new(s * 0.14, 0.274, 0.145),
                V::new(0.214, 0.122, 0.159),
                9,
                0.,
                skin * 1.05,
            );
            for k in 0..12 {
                let t = k as f32;
                let x = 0.43 + 0.38 * (t * 1.68 + s).cos();
                let y = 0.31 * (t * 3.89 + s).sin() + 0.12;
                let z = (1. - x * x - y * y).max(0.).sqrt();
                let spot = V::new(
                    s * 0.413 * breadth * x,
                    0.015 + 0.307 * y,
                    0.154 + 0.355 * z,
                );
                p.skin.blob(
                    spot,
                    V::splat(0.013 + 0.008 * (t * 2.6).sin()),
                    5,
                    0.,
                    skin.lerp(belly, 0.47),
                );
            }
        }
        for k in 0..8 {
            let a = k as f32 * 0.236;
            p.skin.blob(
                V::new(0., 0.145 + 0.36 * a.sin(), -0.059 - 0.377 * a.cos()),
                V::splat(0.043),
                6,
                0.,
                skin * 0.82,
            );
        }
    });
    let recipe = kit.head_recipe;
    let head = kit.joint(J::Head, torso, V::new(0., 0.335, 0.263), "head", |p| {
        recipe.emit(p, l, f.body)
    });
    expression::attach(kit, head, l, f.body.woman, f.outfit.head);
    dungeon_parts::horn_weights(kit, head, l);
    for (s, arm, fore, hand) in [
        (1., J::ArmL, J::ForeL, J::HandL),
        (-1., J::ArmR, J::ForeR, J::HandR),
    ] {
        let v = |x, y, z| V::new(s * x, y, z);
        let upper = kit.joint(
            arm,
            torso,
            v(0.331 * breadth, 0.285, 0.023),
            if s > 0. { "deltoid-l" } else { "deltoid-r" },
            |p| {
                p.skin.blob(
                    V::ZERO,
                    V::splat(crate::creatures::anatomy::BILE_SHOULDER_RADIUS),
                    9,
                    0.,
                    skin,
                );
                p.skin.blob(
                    v(0.096, -0.131, 0.024),
                    V::new(0.15, 0.198, 0.166),
                    9,
                    0.,
                    skin,
                );
            },
        );
        let lower = kit.joint(fore, upper, v(0.144, -0.243, 0.053), "elbow", |p| {
            let wrist = V::new(0., -0.247, 0.133);
            p.skin
                .blob(wrist * 0.32, V::new(0.142, 0.187, 0.156), 9, 0., skin);
            p.matte.prism(
                wrist * 0.45,
                wrist,
                0.149,
                0.116,
                12,
                f.look.cloth * 0.56,
                0.,
            );
            for (h, r) in [(0.46, 0.145), (0.96, 0.116)] {
                p.gold
                    .torus(wrist * h, wrist.normalize(), r, 0.015, 12, 5, GILT * 0.76);
            }
            for d in [V::X, -V::X, V::new(0., 0.47, 0.88)] {
                let at = wrist * 0.69 + d * 0.124;
                p.gold.prism(at, at + d * 0.083, 0.038, 0.001, 6, GILT, 0.);
            }
        });
        let grip = kit.joint(
            hand,
            lower,
            V::new(0., -0.247, 0.133),
            if s > 0. { "knuckles-l" } else { "knuckles-r" },
            |p| {
                if let Some(glove) = l.equipment.hands {
                    equipment_gloves::emit_hand(
                        p,
                        (glove, l.equipment.finishes.hands),
                        V::new(0., 0.025, 0.037),
                        s,
                        2.22,
                        false,
                        true,
                    );
                    return;
                }
                p.skin
                    .blob(V::Z * 0.035, V::new(0.161, 0.117, 0.155), 8, 0., skin);
                for k in 0..4 {
                    let x = (k as f32 - 1.5) * 0.081;
                    let tip = V::new(x, -0.049, 0.158 - x.abs() * 0.37);
                    p.skin.blob(tip, V::new(0.049, 0.07, 0.096), 7, 0., skin);
                    p.chitin.prism(
                        tip + V::Z * 0.058,
                        tip + V::new(0., -0.068, 0.136),
                        0.038,
                        0.004,
                        7,
                        V::new(0.17, 0.088, 0.052),
                        0.,
                    );
                }
            },
        );
        if s > 0. {
            shield::mount(kit, grip, s, l);
        }
    }
}

pub(super) fn girdle(p: &mut Parts, l: &Look) {
    p.accent = Some(Accent::Violet);
    stone(
        &mut p.stone,
        V::ZERO,
        V::new(0.206, 0.093, 0.141),
        l.skin * 0.78,
        1,
    );
    for s in [-1., 1.] {
        let a = V::new(s * 0.21, 0.077, 0.141);
        let b = V::new(0., -0.06, 0.165);
        p.gold.prism(a, b, 0.029, 0.039, 5, GILT, 0.);
        p.glow.prism(
            a + V::Z * 0.026,
            b + V::Z * 0.032,
            0.007,
            0.008,
            5,
            V::ONE,
            0.,
        );
    }
    p.gold.prism(
        V::Z * 0.16,
        V::new(0., -0.28, 0.18),
        0.083,
        0.041,
        5,
        GILT * 0.62,
        0.,
    );
}

pub(super) fn mantle(p: &mut Parts, l: &Look) {
    p.accent = Some(Accent::Violet);
    for i in 0..5 {
        let t = i as f32;
        let at = V::Y * (0.071 + t * 0.109);
        let r = V::new(0.167 + 0.035 * t, 0.061, 0.121 + t * 0.013);
        stone(&mut p.stone, at, r, l.skin * (0.74 + 0.083 * t), i);
        if i == 1 || i == 3 {
            p.glow.prism(
                at - V::Y * 0.06 - V::X * r.x,
                at - V::Y * 0.06 + V::X * r.x,
                0.013,
                0.013,
                5,
                V::ONE,
                0.,
            );
        }
    }
}

#[cfg(test)]
#[test]
fn dungeon_crawler_keeps_the_knuckles_at_the_seat_plane() {
    use crate::creatures::rogue_tests::spawn_one;
    let look = Look::of(CreatureModel::BileDemon, 7);
    let (_, rig, _, _) = spawn_one(&look);
    assert!(rig.joint(J::LegL).is_none());
    for chain in [[J::ArmL, J::ForeL, J::HandL], [J::ArmR, J::ForeR, J::HandR]] {
        let at = [J::Hips, J::Torso]
            .into_iter()
            .chain(chain)
            .map(|j| rig.rest[j as usize])
            .sum::<V>();
        assert!((at.y - 0.12).abs() < 0.01 && at.x.abs() > 0.44);
    }
    let mut gear = crate::creatures::outfit::Equipment::default();
    for item in ["t-shirt", "leather", "hooded-cloak"] {
        gear.select(item).unwrap();
    }
    let (_, dressed, _, _) = spawn_one(&look.equipped(gear));
    assert!(dressed.joint(J::LegL).is_none());
    assert_eq!(dressed.rest[J::HandR as usize], rig.rest[J::HandR as usize]);
}

/// Fit all garment layers at once so a shirt and its armour retain their
/// separation. The low seat is wider and deeper than the shoulder line.
fn fitted(p: &mut Parts, f: &Figure) {
    torso_parts(p, f);
    let fit = |at: V| {
        let girth = 1. - 0.43 * ((at.y - 0.12) / 0.58).powi(2).min(1.);
        V::new(
            at.x * 1.69 * girth,
            at.y * 1.04 - 0.184,
            at.z * 2.48 * girth + 0.066,
        )
    };
    for surface in [
        &mut p.matte,
        &mut p.satin,
        &mut p.metal,
        &mut p.skin,
        &mut p.wood,
        &mut p.chitin,
        &mut p.steel,
        &mut p.gold,
        &mut p.stone,
        &mut p.glass,
        &mut p.glow,
        &mut p.ghost,
        &mut p.sheer,
    ] {
        let source = std::mem::take(surface);
        surface.absorb_fitted(source, fit);
    }
    let Some(cloak) = f.outfit.cloak else { return };
    let recipe = f
        .look
        .equipment
        .outerwear()
        .map(|kind| kind.recipe_dyed(f.look.equipment.finishes.back));
    let cloth = recipe.map_or(cloak.exterior, |r| r.cloth);
    let trim = recipe.map_or(GILT, |r| r.trim);
    // A short mantle rides over the rounded back and ends above the floor.
    let at = |i: usize, k: usize| {
        let t = k as f32 / 12.;
        let a = (i as f32 / 24. - 0.5) * 2.54;
        let r = 0.251 + 0.25 * (t * 2.24).sin() + 0.018 * (12. * a).cos() + 0.071 * t;
        V::new(r * a.sin(), 0.39 - 0.615 * t, -0.035 - r * a.cos())
    };
    for i in 0..24 {
        for k in 0..12 {
            let points = [at(i, k), at(i + 1, k), at(i + 1, k + 1), at(i, k + 1)];
            p.matte.quad_out(
                points,
                V::ZERO,
                if k == 11 || i == 0 || i == 23 {
                    trim
                } else {
                    cloth
                },
            );
        }
    }
}
#[cfg(test)]
#[test]
fn dungeon_colossus_has_a_low_cap_instead_of_a_separate_skull() {
    let mut p = Parts::default();
    dungeon_parts::stone_face(&mut p, &Look::of(CreatureModel::MagicColossus, 7));
    let crown = p.stone.outer_surface(V::ZERO, V::Y).expect("cap");
    assert!(crown.y > 0.04 && crown.y < 0.12);
    assert!(p.glow.outer_surface(V::ZERO, V::Z).is_none());
}
