//! Freeze the pre-extraction foundation and the distinct consumer policies.
use super::*;
use crate::sdf::{Sculpt, Shape, Step};

fn legacy_body(figure: &Figure) -> Sculpt {
    let mut body = torso_shape(figure.body, None, figure.trim_neck);
    if let (None, Some(bust), Some(share)) = (
        figure.look.equipment.shirt,
        figure.body.bust,
        figure.outfit.bodice.support.share(),
    ) {
        bust_underbridge(&mut body, &bust, share, 0.0, 0.0);
    }
    body
}

// Exact operation trees, not sparse distance samples. New operation variants
// require a conscious extension of this oracle.
fn assert_shape(a: Shape, b: Shape) {
    match (a, b) {
        (Shape::Ellipsoid(ac, ar), Shape::Ellipsoid(bc, br)) => assert_eq!((ac, ar), (bc, br)),
        (Shape::Capsule(aa, ab, ar, az), Shape::Capsule(ba, bb, br, bz)) => {
            assert_eq!((aa, ab, ar, az), (ba, bb, br, bz));
        }
        (Shape::Torus(ac, ar, az), Shape::Torus(bc, br, bz)) => {
            assert_eq!((ac, ar, az), (bc, br, bz))
        }
        (Shape::Beyond(an, ad), Shape::Beyond(bn, bd)) => assert_eq!((an, ad), (bn, bd)),
        (Shape::Notch { base: a, side: x }, Shape::Notch { base: b, side: y }) => {
            assert_eq!((a, x), (b, y))
        }
        _ => panic!("shape variant changed"),
    }
}
fn assert_sculpt(a: &Sculpt, b: &Sculpt) {
    assert_eq!(a.steps.len(), b.steps.len(), "operation count");
    for (a, b) in a.steps.iter().zip(&b.steps) {
        match a {
            Step::Add(shape, k) => match b {
                Step::Add(other, q) => {
                    assert_eq!(k, q);
                    assert_shape(*shape, *other);
                }
                _ => panic!("addition changed"),
            },
            Step::Carve(shape, k) => match b {
                Step::Carve(other, q) => {
                    assert_eq!(k, q);
                    assert_shape(*shape, *other);
                }
                _ => panic!("carving changed"),
            },
            Step::Inflate(k) => match b {
                Step::Inflate(q) => assert_eq!(k, q),
                _ => panic!("inflation changed"),
            },
            Step::Union(layer, k) => match b {
                Step::Union(other, q) => {
                    assert_eq!(k, q);
                    assert_sculpt(layer, other);
                }
                _ => panic!("union changed"),
            },
        }
    }
}
fn look(woman: bool, build: u8) -> Look {
    Look::with_choice(
        CreatureModel::Human,
        17,
        Some(Variant {
            woman,
            build,
            hair: 0,
            ..default()
        }),
    )
}

#[test]
fn shared_foundation_preserves_every_native_support_and_shirt_choice() {
    let mut bridged = 0;
    let mut replaced = 0;
    for woman in [false, true] {
        for build in 0..3 {
            for shirt in [
                None,
                Some(outfit::shirts::ShirtAppearance::TShirt),
                Some(outfit::shirts::ShirtAppearance::HawaiianShirt),
            ] {
                let mut look = look(woman, build);
                look.equipment.shirt = shirt;
                let mut figure = Figure::resolve(HumanoidBody::resolve(&look), &look);
                for trim_neck in [false, true] {
                    figure.trim_neck = trim_neck;
                    for support in [
                        outfit::Support::None,
                        outfit::Support::Loose,
                        outfit::Support::Structured,
                    ] {
                        figure.outfit.bodice.support = support;
                        let expected = legacy_body(&figure);
                        assert_sculpt(&figure.body_support(), &expected);
                        assert_sculpt(
                            &figure.inner_torso_support(),
                            figure.shirt_shape.as_ref().unwrap_or(&expected),
                        );
                        let skin = torso_shape(figure.body, None, trim_neck);
                        if shirt.is_none() && woman && support.share().is_some() {
                            assert!(
                                expected.steps.len() > skin.steps.len(),
                                "native bodice fixture must add support"
                            );
                            bridged += 1;
                        } else {
                            assert_sculpt(&expected, &skin);
                        }
                        if shirt.is_some() {
                            assert!(figure.shirt_shape.is_some());
                            replaced += 1;
                        }
                    }
                }
            }
        }
    }
    assert_eq!(bridged, 12);
    assert_eq!(replaced, 72);
}

#[test]
fn shared_foundation_preserves_distinct_outerwear_and_baldric_recipes() {
    for woman in [false, true] {
        for build in [0, 2] {
            for shirt in [None, Some(outfit::shirts::ShirtAppearance::HawaiianShirt)] {
                let mut look = look(woman, build);
                look.equipment.shirt = shirt;
                look.equipment.select("plate-mail").unwrap();
                let mut figure = Figure::resolve(HumanoidBody::resolve(&look), &look);
                // Explicit coexistence witness: outerwear retains every shell,
                // while baldric keeps native plate precedence over the shell.
                let mut shell = Sculpt::default();
                shell.add(
                    Shape::Ellipsoid(Vec3::new(0.0, 0.26, -0.12), Vec3::new(0.24, 0.23, 0.14)),
                    0.0,
                );
                figure.shell_shape = Some(shell);
                figure.native_plate = Some(torso_garment(
                    figure.body,
                    TorsoMaterial::Plate,
                    figure.trim_neck,
                ));
                assert!(figure.equipped_plate.is_some());
                assert!(figure.outfit.baldric.is_some());
                let skin = figure
                    .shirt_shape
                    .clone()
                    .unwrap_or_else(|| legacy_body(&figure));
                let mut outer = skin.clone();
                for layer in [
                    &figure.shell_shape,
                    &figure.native_plate,
                    &figure.equipped_plate,
                ] {
                    outer.union(layer.as_ref().unwrap().clone(), 0.0);
                }
                assert_sculpt(&figure.outerwear_support(), &outer);
                assert!(
                    figure.baldric.get().is_none(),
                    "outerwear must not force strap fitting"
                );
                let mut strap_support =
                    torso_layer_support(&skin, figure.native_plate.as_ref().unwrap());
                strap_support.union(figure.equipped_plate.as_ref().unwrap().clone(), 0.0);
                let expected = fitting::FittedBaldric::resolve(
                    &strap_support,
                    figure.body,
                    figure.outfit.baldric.unwrap(),
                    EMBLEM_FIELD_OFFSET,
                );
                let actual = figure.baldric().unwrap();
                assert_sculpt(&actual.support, &expected.support);
                let mut a = Parts::default();
                let mut b = Parts::default();
                actual.emit_covered(&mut a, figure.equipped_plate.as_ref());
                expected.emit_covered(&mut b, figure.equipped_plate.as_ref());
                for (a, b) in [&a.matte, &a.metal, &a.satin, &a.sheer, &a.ghost, &a.glow]
                    .into_iter()
                    .zip([&b.matte, &b.metal, &b.satin, &b.sheer, &b.ghost, &b.glow])
                {
                    a.assert_same_recipe(b);
                }
            }
        }
    }
}

#[test]
fn native_vest_rounding_reaches_the_actual_torso_without_moving_rivets() {
    for woman in [false, true] {
        for build in 0..3 {
            let look = Look::with_choice(
                CreatureModel::Hobgoblin,
                22,
                Some(Variant {
                    woman,
                    build,
                    ..default()
                }),
            );
            let body = HumanoidBody::resolve(&look);
            let figure = Figure::resolve(body, &look);
            let inner = figure.inner_torso_support();
            let shell = figure.shell_shape.as_ref().expect("native vest shell");
            // Freeze the original consumer policy as a comparison, not the new
            // smooth union or new fitting helper as an expected-value oracle.
            let hard = torso_layer_support(&inner, shell);
            let mut old = Parts::default();
            ornament_parts::emit(
                &mut old,
                figure.outfit.torso_ornament.unwrap(),
                body,
                &hard,
                &inner,
                ornament_parts::Fit::default(),
            );
            let mut actual = Parts::default();
            torso_parts(&mut actual, &figure);
            for side in [-1.0, 1.0] {
                let x = side * 0.11 * body.build;
                let ray = Vec3::new(x, 0.444, 0.0);
                let a = actual
                    .satin
                    .outer_surface(ray, Vec3::Z)
                    .expect("actual shoulder over bib edge");
                let b = old
                    .satin
                    .outer_surface(ray, Vec3::Z)
                    .expect("original shoulder witness");
                assert!(a.z > b.z + 1e-5, "woman {woman} build {build}: actual torso still contains the hard layer crease ({a:?} versus {b:?})");
            }
            // Select genuinely inactive support by field separation, not a
            // guessed height. The extra 3 mm covers both sides of the normal
            // estimator's 1.5 mm stencil. Their surface equations are unchanged,
            // but the ray marcher can take different steps before reaching them.
            let triangles: Vec<_> = actual.satin.surface_triangles().collect();
            let stable: Vec<_> = old
                .satin
                .surface_triangles()
                .filter(|tri| {
                    tri.iter()
                        .all(|&point| (inner.distance(point) - shell.distance(point)).abs() > 0.024)
                })
                .collect();
            assert!(
                !stable.is_empty(),
                "positive unchanged-field shoulder fixture"
            );
            // Use the project's existing one-millimeter physical geometry
            // allowance, not bit equality or a field residual mislabelled as
            // physical distance. Measured inactive-region differences are
            // at most 0.458 mm across these six figures.
            for tri in stable {
                assert!(triangles.iter().any(|candidate| {
                    tri.iter().all(|point| candidate.iter().any(|other| point.distance(*other) <= 0.001))
                }), "woman {woman} build {build}: shoulder face outside the blend changed by more than one millimeter: {tri:?}");
            }
            let metal: Vec<_> = actual.metal.surface_triangles().collect();
            for tri in old.metal.surface_triangles() {
                assert!(
                    metal.contains(&tri),
                    "rivets must retain original layer support"
                );
            }
        }
    }
}

#[test]
fn closed_leather_vest_preserves_profile_and_seam_with_fewer_triangles() {
    use bevy::mesh::VertexAttributeValues;

    for woman in [false, true] {
        for build in 0..3 {
            let mut look = Look::with_choice(
                CreatureModel::Hobgoblin,
                22,
                Some(Variant {
                    woman,
                    build,
                    ..default()
                }),
            );
            // The female native vest now has an opening. This test still
            // measures the original closed-shell optimization on both bodies.
            let mut closed = Outfit::native(&look);
            closed.bodice.cut = Neckline::Closed;
            if let Some(Outer::Shell {
                ref mut opening, ..
            }) = closed.outer
            {
                *opening = ShellOpening::Closed;
            }
            look.outfit = Some(closed);
            let body = HumanoidBody::resolve(&look);
            let mut figure = Figure::resolve(body, &look);
            // Keep the native shell and its peplum. Isolate the satin surface
            // from the straps and belt that would intercept the profile rays.
            figure.outfit.torso_ornament = None;
            figure.outfit.belt = false;
            let Some(Outer::Shell {
                top,
                peplum: Some(_),
                ..
            }) = figure.outfit.outer
            else {
                panic!("expected the native leather vest");
            };
            let mut actual = Parts::default();
            torso_parts(&mut actual, &figure);

            // Freeze the original grid independently of the production step.
            let mut reference = Builder::default();
            figure.shell_shape.as_ref().unwrap().mesh(
                &mut reference,
                Vec3::new(-0.36, -0.03, -0.2) * body.build.max(1.0),
                Vec3::new(0.36, top + 0.03, 0.22) * body.build.max(1.0),
                0.0075,
                &|_, _| Vec3::ONE,
            );
            let before = reference.surface_triangles().count();
            let after = actual.satin.surface_triangles().count();
            assert!(
                after > 0 && after * 5 <= before * 4,
                "woman {woman} build {build}: {after} vest triangles vs {before}"
            );
            for y in [0.07, 0.18, 0.27, 0.34, 0.40] {
                let origin = Vec3::Y * y;
                for i in 0..12 {
                    let (x, z) = (i as f32 * std::f32::consts::TAU / 12.0).sin_cos();
                    let direction = Vec3::new(x, 0.0, z);
                    let expected = reference
                        .outer_surface(origin, direction)
                        .expect("reference vest");
                    let hit = actual
                        .satin
                        .outer_surface(origin, direction)
                        .expect("emitted vest");
                    assert!(
                        hit.distance(expected) <= 0.001,
                        "woman {woman} build {build}: vest profile changed from {expected:?} to {hit:?}"
                    );
                }
            }

            // The narrow center seam is vertex-painted. Check contrast against
            // the adjacent leather in each band below the chest after upload conversion.
            let shell = Parts {
                satin: actual.satin,
                ..default()
            };
            let mut meshes = Assets::default();
            let palette = crate::props::PropMaterials::new(&mut Assets::default());
            let model = shell.finish(&mut meshes, &palette);
            let mesh = meshes.get(&model.parts[0].mesh).unwrap();
            let Some(VertexAttributeValues::Float32x3(positions)) =
                mesh.attribute(Mesh::ATTRIBUTE_POSITION)
            else {
                panic!("vest positions");
            };
            let Some(VertexAttributeValues::Float32x4(colors)) =
                mesh.attribute(Mesh::ATTRIBUTE_COLOR)
            else {
                panic!("vest colors");
            };
            for y in [0.09, 0.12, 0.15, 0.18, 0.21] {
                let mut seam = f32::INFINITY;
                let mut leather = 0.0_f32;
                for (&[x, height, z], color) in positions.iter().zip(colors) {
                    if z > 0.0 && (height - y).abs() < 0.015 {
                        if x.abs() < 0.006 {
                            seam = seam.min(color[0]);
                        } else if x.abs() < 0.03 {
                            leather = leather.max(color[0]);
                        }
                    }
                }
                assert!(
                    seam < 0.75 * leather,
                    "woman {woman} build {build}: missing front seam at {y} ({seam} vs {leather})"
                );
            }
        }
    }
}

#[test]
fn sleeveless_vest_covers_native_lower_rib_foundation() {
    for woman in [false, true] {
        for build in 0..3 {
            let look = Look::with_choice(
                CreatureModel::Hobgoblin,
                22,
                Some(Variant {
                    woman,
                    build,
                    ..default()
                }),
            );
            let body = HumanoidBody::resolve(&look);
            let figure = Figure::resolve(body, &look);
            let foundation = legacy_body(&figure);
            let shell = outfit_shell(body, &figure.outfit, false).unwrap();
            for y in 0..21 {
                for k in 0..21 {
                    let a = (60.0 + k as f32 * 1.5).to_radians();
                    for side in [-1.0, 1.0] {
                        let dir = Vec3::new(side * a.sin(), 0.0, a.cos());
                        if let Some(p) = surface_ray_hit(
                            &foundation,
                            Vec3::new(0.0, 0.26 + y as f32 * 0.006, 0.0),
                            dir,
                            0.0,
                            0.45,
                        ) {
                            assert!(
                                shell.distance(p) < -0.002,
                                "{woman} {build}: lower rib foundation outside shell at {p:?}: {}",
                                shell.distance(p)
                            );
                        }
                    }
                }
            }
        }
    }
}

#[test]
fn closed_cloth_shell_encloses_the_supported_native_bodice() {
    for model in [
        CreatureModel::Vampire,
        CreatureModel::Wraith,
        CreatureModel::Leprechaun,
    ] {
        for build in 0..3 {
            for bust in 0..5 {
                let look = Look::preview_adjusted(model, 42, |v| {
                    v.woman = true;
                    v.build = build;
                    v.bust = bust;
                });
                let body = HumanoidBody::resolve(&look);
                let figure = Figure::resolve(body, &look);
                let foundation = figure.body_support();
                let mut outfit = figure.outfit;
                // The coverage guarantee belongs to the fitted shell, not
                // to a specific ornamental neckline. Close the intentional
                // cut before measuring the underlying material clearance.
                let Some(Outer::Shell {
                    ref mut opening,
                    leather: false,
                    sleeveless: false,
                    ..
                }) = outfit.outer
                else {
                    panic!("expected a full cloth shell");
                };
                *opening = ShellOpening::Closed;
                let shell = outfit_shell(body, &outfit, true).unwrap();
                for y in 0..19 {
                    for angle in 0..19 {
                        let a = (angle as f32 * 5.0).to_radians();
                        let dir = Vec3::new(a.sin(), 0.0, a.cos());
                        let point = surface_ray_hit(
                            &foundation,
                            Vec3::Y * (0.22 + y as f32 * 0.01),
                            dir,
                            0.0,
                            0.5,
                        )
                        .expect("body surface");
                        assert!(
                            shell.distance(point) < -0.002,
                            "{model:?} build {build} bust {bust}: covered foundation escapes at {point:?}, distance {}",
                            shell.distance(point)
                        );
                    }
                }
            }
        }
    }
}

#[test]
fn shell_side_clipping_begins_only_above_the_shared_armhole_landmark() {
    for woman in [false, true] {
        for build in 0..3 {
            for model in [
                CreatureModel::Hobgoblin,
                CreatureModel::Orc,
                CreatureModel::Scout,
                CreatureModel::Human,
            ] {
                let look = Look::with_choice(
                    model,
                    22,
                    Some(Variant {
                        woman,
                        build,
                        ..default()
                    }),
                );
                let body = HumanoidBody::resolve(&look);
                let outfit = Outfit::worn(&look);
                let Some(Outer::Shell { top, underbust, .. }) = outfit.outer else {
                    continue;
                };
                let actual = outfit_shell(body, &outfit, false).unwrap();
                let low = shell_top(body, top, underbust) <= ARMPIT;
                let side_cuts = actual
                    .steps
                    .iter()
                    .filter(|s| matches!(s,Step::Carve(Shape::Beyond(n,_),_) if n.x.abs()>0.99))
                    .count();
                assert_eq!(
                    side_cuts,
                    if low { 0 } else { 2 },
                    "{model:?} {woman} {build}"
                );
                if low {
                    let mut full = outfit;
                    if let Some(Outer::Shell {
                        ref mut sleeveless, ..
                    }) = full.outer
                    {
                        *sleeveless = false;
                    }
                    assert_sculpt(&actual, &outfit_shell(body, &full, false).unwrap());
                }
            }
        }
    }
}

#[test]
fn ranger_baldric_sits_close_to_the_outside_of_its_support() {
    for woman in [false, true] {
        for armor in [None, Some("leather"), Some("breastplate")] {
            let mut look = Look::with_choice(
                CreatureModel::Human,
                7,
                Some(Variant {
                    woman,
                    bust: 3,
                    ..default()
                }),
            )
            .dressed(Wardrobe::Ranger);
            if let Some(armor) = armor {
                look.equipment.select(armor).unwrap();
            }
            let figure = Figure::resolve(HumanoidBody::resolve(&look), &look);
            let support = figure.outerwear_support();
            let mut parts = Parts::default();
            figure.baldric().unwrap().emit(&mut parts);
            // Cover lower waist, torso, and upper chest. Use the emitted
            // triangle faces (including the inner face), not fitted path
            // vertices that are necessarily on their own inflated surface.
            let mut sampled = 0;
            let mut min_gap = f32::INFINITY;
            let mut max_gap = f32::NEG_INFINITY;
            for tri in parts.satin.surface_triangles() {
                let centre = (tri[0] + tri[1] + tri[2]) / 3.0;
                if centre.z > 0.0 && (0.12..=0.44).contains(&centre.y) {
                    sampled += 1;
                    let gap = support.distance(centre);
                    min_gap = min_gap.min(gap);
                    max_gap = max_gap.max(gap);
                }
            }
            assert!(sampled > 200);
            assert!(min_gap >= 0.001, "baldric intersects support: {min_gap:.5}");
            assert!(
                max_gap <= 0.012,
                "baldric stands off from retained torso: woman={woman} armor={armor:?}, max={max_gap:.5}"
            );
        }
    }
}
