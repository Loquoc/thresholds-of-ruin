//! Native crawling anatomy and the articulated colossus shell.
use super::static_drape::StaticDrape;
use super::*;
use crate::creatures::outfit::outerwear::DrapeCut;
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
    let upper_material = forearm_plan::ArmMaterial::resolve(l, &f.outfit, false);
    let lower_material = forearm_plan::ArmMaterial::resolve(l, &f.outfit, true);
    let arm_covering = equipment_outerwear::ArmCovering::resolve(l, &f.outfit);
    const HAND_BUILD: f32 = 2.22;
    for (s, arm, fore, hand) in [
        (1., J::ArmL, J::ForeL, J::HandL),
        (-1., J::ArmR, J::ForeR, J::HandR),
    ] {
        let v = |x, y, z| V::new(s * x, y, z);
        let elbow = v(0.144, -0.243, 0.053);
        let upper = kit.joint(
            arm,
            torso,
            v(0.331 * breadth, 0.285, 0.023),
            if s > 0. { "deltoid-l" } else { "deltoid-r" },
            |p| {
                let (surface, color) = upper_material.surface(p);
                surface.blob(
                    V::ZERO,
                    V::splat(crate::creatures::anatomy::BILE_SHOULDER_RADIUS),
                    9,
                    0.,
                    color,
                );
                surface.blob(
                    v(0.096, -0.131, 0.024),
                    V::new(0.15, 0.198, 0.166),
                    9,
                    0.,
                    color,
                );
                if let Some(covering) = arm_covering {
                    covering.emit_along(p, elbow, HAND_BUILD, true);
                }
            },
        );
        let wrist = V::new(0., -0.247, 0.133);
        let lower = kit.joint(fore, upper, elbow, "elbow", |p| {
            let (surface, color) = lower_material.surface(p);
            surface.blob(wrist * 0.32, V::new(0.142, 0.187, 0.156), 9, 0., color);
            // The limb must reach its hand even when the decorative bracer
            // is replaced. Fit every outer layer to this continuous surface.
            tube(
                surface,
                &[wrist * 0.35, wrist * 0.70, wrist],
                &[(0.132, 0.135), (0.123, 0.126), (0.106, 0.109)],
                color,
            );
            if let Some(covering) = arm_covering {
                covering.emit_along(p, wrist, HAND_BUILD, false);
            } else if let Some(glove) = l.equipment.hands {
                equipment_gloves::emit_cuff_along(
                    p,
                    (glove, l.equipment.finishes.hands),
                    wrist,
                    -wrist,
                    HAND_BUILD,
                    wrist.length() / 0.3,
                );
            } else if let Some(outfit::ForearmBindings::Leather {
                cut: outfit::LeatherBindingCut::SpikedBracer,
                leather,
                metal,
            }) = f.outfit.details.forearm_bindings
            {
                forearm_plan::spiked_bracer(p, wrist, HAND_BUILD, leather, metal);
            }
        });
        let grip = kit.joint(
            hand,
            lower,
            wrist,
            if s > 0. { "knuckles-l" } else { "knuckles-r" },
            |p| {
                if let Some(glove) = l.equipment.hands {
                    equipment_gloves::emit_hand(
                        p,
                        (glove, l.equipment.finishes.hands),
                        V::new(0., 0.025, 0.037),
                        s,
                        HAND_BUILD,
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
    carved_stone(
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
        carved_stone(&mut p.stone, at, r, l.skin * (0.74 + 0.083 * t), i);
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
    if let Some(drape) = StaticDrape::resolve(f) {
        drape.emit(p, bile_drape_grid(drape.cut));
    }
}

/// Fit the common drape pattern over the broad, low back. The yoke and
/// maximum hem height are the existing anatomical envelope, not a garment
/// substitution; the selected cut owns the shorter hem and fuller folds.
fn bile_drape_grid(cut: DrapeCut) -> [[V; 13]; 25] {
    std::array::from_fn(|column| {
        let u = column as f32 / 12. - 1.;
        let a = u * 1.27;
        let (angle, length) = StaticDrape::section(cut, u);
        let fullness = StaticDrape::fullness(cut);
        std::array::from_fn(|row| {
            let t = row as f32 / 12. * length;
            // Keep the shoulder attachment fixed and let folds and width
            // fan out only below it, above the crawler's seat plane.
            let pin_fold = (12. * a).cos();
            let fold = pin_fold * (1. - t) + (angle * cut.folds as f32).cos() * t;
            let r = 0.251
                + 0.25 * (t * 2.24).sin()
                + 0.018 * fold
                + (0.071 + 0.25 * (fullness - 1.)) * t;
            V::new(r * a.sin(), 0.39 - 0.615 * t, -0.035 - r * a.cos())
        })
    })
}

#[cfg(test)]
fn bile_drape(look: &Look) -> (Vec<[V; 3]>, bool) {
    let f = Figure::resolve(HumanoidBody::resolve(look), look);
    let drape = StaticDrape::resolve(&f).unwrap();
    let mut p = Parts::default();
    drape.emit(&mut p, bile_drape_grid(drape.cut));
    let satin = p.satin.surface_triangles().next().is_some();
    (
        p.matte
            .surface_triangles()
            .chain(p.satin.surface_triangles())
            .collect(),
        satin,
    )
}

#[test]
fn biledemon_drapes_preserve_authored_cut_surface_and_yoke() {
    let look = Look::of(CreatureModel::BileDemon, 42);
    let fit = |name| {
        let mut l = look.clone();
        l.equipment.select(name).unwrap();
        let f = Figure::resolve(HumanoidBody::resolve(&l), &l);
        let cut = StaticDrape::resolve(&f).unwrap().cut;
        let grid = bile_drape_grid(cut);
        let (tris, satin) = bile_drape(&l);
        assert_eq!(tris.len(), 24 * 12 * 2);
        assert!(tris.iter().flatten().all(|v| v.is_finite()));
        let low = tris
            .iter()
            .flatten()
            .map(|p| p.y)
            .fold(f32::INFINITY, f32::min);
        let width = tris.iter().flatten().map(|p| p.x.abs()).fold(0., f32::max);
        (grid.map(|column| column[0]), low, width, satin)
    };
    let (short_pin, short_low, _, short_satin) = fit("coarse-mantelet");
    let (hood_pin, hood_low, hood_width, hood_satin) = fit("hooded-cloak");
    let (opera_pin, opera_low, opera_width, opera_satin) = fit("opera-cloak");
    assert_eq!(short_pin, hood_pin);
    assert_eq!(hood_pin, opera_pin);
    assert!(short_low > hood_low + 0.22 && short_low > opera_low + 0.22);
    assert!(opera_width > hood_width + 0.05);
    assert!(!short_satin && !hood_satin && opera_satin);
}

#[test]
fn biledemon_drapes_clear_the_floor_in_travel_and_strike() {
    use crate::creatures::skirt_contact_tests::spawn_fixture;
    use std::time::Duration;
    for name in [
        "coarse-mantelet",
        "hooded-cloak",
        "opera-cloak",
        "tattered-cape",
        "ornamental-cope",
    ] {
        for woman in [false, true] {
            let mut look = Look::preview_adjusted(CreatureModel::BileDemon, 42, |v| {
                v.woman = woman;
                v.build = if woman { 0 } else { 2 };
            });
            look.equipment.select(name).unwrap();
            let (cloth, _) = bile_drape(&look);
            let (mut world, root) = spawn_fixture(&look, 42);
            let mut advance = crate::review_script::animation_schedule();
            for tick in 1..=43 {
                world
                    .resource_mut::<Time>()
                    .advance_by(Duration::from_millis(20));
                if tick < 24 {
                    world.get_mut::<Transform>(root).unwrap().translation += V::Z * 0.8 / 50.;
                }
                if tick == 26 {
                    world.get_mut::<Anim>(root).unwrap().action = Some((Move::Strike, 0.));
                }
                advance.run(&mut world);
                if ![1, 14, 24, 38, 43].contains(&tick) {
                    continue;
                }
                let rig = world.get::<Rig>(root).unwrap();
                let frame = world
                    .get::<GlobalTransform>(rig.joint(J::Torso).unwrap())
                    .unwrap()
                    .affine()
                    * Affine3A::from_scale(storybook_part(rig.plan, J::Torso));
                let low = cloth
                    .iter()
                    .flatten()
                    .map(|v| frame.transform_point3(*v).y)
                    .fold(f32::INFINITY, f32::min);
                assert!(
                    low >= -0.51,
                    "{name} woman={woman} tick={tick} hem y={low:.3}"
                );
            }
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

#[cfg(test)]
#[test]
fn colossus_carved_body_finish_does_not_inherit_guardian_moss() {
    use crate::creatures::rogue_tests::spawn_one;
    use bevy::mesh::VertexAttributeValues;

    let moss_witness = |model, build| {
        let mut look = Look::preview_adjusted(model, 42, |v| v.build = build);
        // The same warm sandstone isolates the finishing rule from the
        // individual pigment chosen for the two animated constructs.
        look.skin = V::new(0.74, 0.65, 0.51);
        let (world, rig, _, meshes) = spawn_one(&look);
        let mut totals = [(0, 0); 5];
        for (pair, joint) in [J::ArmL, J::ArmR, J::FootL, J::FootR, J::Hips]
            .into_iter()
            .enumerate()
        {
            let mut stack = vec![rig.joint(joint).expect("articulated limb")];
            while let Some(entity) = stack.pop() {
                if let Some(mesh) = world.get::<Mesh3d>(entity).and_then(|m| meshes.get(&m.0)) {
                    let Some(VertexAttributeValues::Float32x4(colors)) =
                        mesh.attribute(Mesh::ATTRIBUTE_COLOR)
                    else {
                        panic!("missing stone color");
                    };
                    for &[r, g, b, _] in colors {
                        totals[pair].0 += 1;
                        totals[pair].1 += usize::from(g > r + 0.01 && g > b + 0.01);
                    }
                }
                if let Some(children) = world.get::<Children>(entity) {
                    stack.extend(children.iter());
                }
            }
        }
        assert!(
            totals.iter().all(|(count, _)| *count > 100),
            "{model:?}: {totals:?}"
        );
        totals
    };
    let mut defects = Vec::new();
    for build in 0..3 {
        let guardian = moss_witness(CreatureModel::Guardian, build);
        assert!(
            guardian.iter().any(|(_, moss)| *moss > 0),
            "weathered guardian control: {guardian:?}"
        );
        let colossus = moss_witness(CreatureModel::MagicColossus, build);
        if colossus.iter().any(|(_, moss)| *moss > 0) {
            defects.push((build, colossus));
        }
    }
    assert!(
        defects.is_empty(),
        "the carved colossus has weathered green limb pigments: {defects:?}"
    );
}
