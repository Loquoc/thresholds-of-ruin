//! Visible shirt construction details, clipped by actual outer armor coverage.
use super::super::outfit::shirts::ShirtAppearance;
use super::*;

/// A shirt print or collar must not reappear on the outside of armor.
fn visible_at(
    surface: &crate::sdf::Sculpt,
    armor: Option<&crate::sdf::Sculpt>,
    at: Vec2,
) -> Option<Vec3> {
    let point = torso_surface_hit(surface, at.x, at.y, true)?;
    if armor
        .and_then(|outer| torso_surface_hit(outer, at.x, at.y, true))
        .is_some_and(|outer| outer.z > point.z + 0.002)
    {
        return None;
    }
    Some(point + Vec3::Z * 0.004)
}

/// Clothing support is independent of anatomy. Additive unions preserve the
/// original bust extrema while spanning the concave folds beneath them.
/// The caller emits only covered cloth; the unchanged skin remains underneath.
pub(super) fn torso_envelope(
    kind: ShirtAppearance,
    body: HumanoidBody,
    skin: &crate::sdf::Sculpt,
    neckline: Option<NecklineCut>,
) -> crate::sdf::Sculpt {
    use crate::sdf::Shape;
    let mut cloth = skin.clone();
    if let Some(bust) = body.bust {
        bust_underbridge(&mut cloth, &bust, 0.90, 0.002 * body.build, 0.002);
        // A soft tension panel joins the two lower folds. It does not replace
        // the separate upper fullness or change the wearer's anatomy.
        let (left, lr) = bust.mass(-1.0, 0.0);
        let (right, rr) = bust.mass(1.0, 0.0);
        cloth.add(
            Shape::Capsule(left, right, lr.z * 0.55, rr.z * 0.55),
            0.025 * body.build,
        );
    } else if kind == ShirtAppearance::HawaiianShirt {
        // Woven vacation shirts hang straighter than a fitted knit tee.
        // Room is local to the waist and ribs, not the shoulder or neck.
        cloth.add(
            Shape::Ellipsoid(
                Vec3::new(0.0, 0.20, -0.005),
                Vec3::new(
                    0.179 * body.shoulders.max(body.waist) * body.build,
                    0.205,
                    0.127 * body.build,
                ),
            ),
            0.018 * body.build,
        );
    }
    cloth.inflate(0.0025 * body.build);
    // Extra tension/ease belongs below the opening. Above its lowest point
    // retain only a 2.5 mm cloth allowance on the exact skin, so conservative
    // outer-layer fitting cannot turn an exposed neckline into a padded shelf.
    cloth.carve(
        Shape::Beyond(Vec3::Y, neckline.map_or(0.53, |cut| cut.bottom)),
        0.012 * body.build,
    );
    let mut upper = skin.clone();
    upper.inflate(0.0025 * body.build);
    cloth.union(upper, 0.0);
    cloth
}

/// Equipped shirts end at the collarbones, not at the anatomical neck cap.
/// Use this same cut for cloth emission and the reserved support boundary.
pub(super) fn covers(
    body: HumanoidBody,
    bodice: Bodice,
    neckline: Option<NecklineCut>,
    at: Vec3,
) -> bool {
    at.y <= NecklineCut::COLLAR
        && bodice_covers(body, bodice, false, at)
        && !neckline.is_some_and(|cut| cut.open(at))
}

/// Clip the retained layer exactly at the crop. The neckline reserve is
/// conservative rather than using a 3D capsule that could cut away visible
/// scoop cloth. Its allowance is bounded by torso_envelope above the opening.
pub(super) fn retained_support(
    body: HumanoidBody,
    bodice: Bodice,
    envelope: &crate::sdf::Sculpt,
) -> crate::sdf::Sculpt {
    use crate::sdf::Shape;
    let mut support = envelope.clone();
    support.carve(Shape::Beyond(Vec3::Y, NecklineCut::COLLAR), 0.0);
    if let Cover::Crop(Hem::Even) = bodice.cover {
        let bottom = body.bust.map_or(0.27, |bust| bust.fold) - 0.03;
        support.carve(Shape::Beyond(Vec3::NEG_Y, -bottom), 0.0);
    }
    support
}

/// Parameterize the scoop by width instead of height: equal-height samples
/// crowd the high sides and leave a sharp-looking two-segment bottom.
pub(super) fn scoop_binding(cut: NecklineCut) -> Vec<(Vec2, f32)> {
    (0..=32)
        .map(|i| {
            let t = i as f32 / 16.0 - 1.0;
            let x = t * cut.wide;
            let u = ((x.abs() - cut.point) / (cut.wide - cut.point)).max(0.0);
            let y = cut.bottom + (cut.collar - cut.bottom) * u * u;
            (Vec2::new(x, y - 0.0015), 0.006)
        })
        .collect()
}

/// A single thin cloth surface follows the deltoid into a relaxed short
/// sleeve. Unlike the costume cap, it has no separate shoulder ball or thick
/// torus cuff. The anatomy stays untouched underneath.
fn short_sleeve_form(body: HumanoidBody, side: f32, arm_length: f32) -> crate::sdf::Sculpt {
    use crate::sdf::Shape;
    let mut cloth = upper_arm_form(side, body.build, arm_length, body.profile.muscle, 0.94);
    cloth.inflate(0.006 * body.build);
    cloth.carve(
        Shape::Beyond(Vec3::NEG_Y, 0.155 * arm_length),
        0.001 * body.build,
    );
    cloth
}

#[cfg(test)]
pub(super) fn emit_short_sleeve(
    p: &mut Parts,
    kind: ShirtAppearance,
    body: HumanoidBody,
    side: f32,
    arm_length: f32,
) {
    emit_short_sleeve_dyed(p, kind, body, side, arm_length, None);
}

pub(super) fn emit_short_sleeve_dyed(
    p: &mut Parts,
    kind: ShirtAppearance,
    body: HumanoidBody,
    side: f32,
    arm_length: f32,
    finish: Option<tor_protocol::livery::Livery>,
) {
    let build = body.build;
    let cloth = short_sleeve_form(body, side, arm_length);
    let hem = -0.155 * arm_length;
    let dye = crate::props::Finish(finish.unwrap_or_default());
    let color = dye.primary(kind.color(body.woman));
    // The fold is painted. Resolve the arm and print on the grid and
    // let projection refine the cut. Centre the grid on the joint so
    // mirrored sleeves sample the same distances from the arm axis.
    let step = closed_surface_step(0.016 * build);
    let half_width = (0.15 * build / step).ceil() * step;
    cloth.mesh_projected(
        &mut p.matte,
        Vec3::new(-half_width, hem - 0.012 * build, -0.115 * build),
        Vec3::new(half_width, 0.09 * build.max(1.0), 0.115 * build),
        step,
        &|at, _| {
            // Continuous print scale across the torso and shoulder, rather
            // than a plain-colored shoulder pad attached to a floral vest.
            let pigment = if kind == ShirtAppearance::HawaiianShirt {
                Pattern::Floral.paint(color, at + body.shoulder(side))
            } else {
                color
            };
            let folded_hem = if at.y < hem + 0.007 * arm_length {
                0.90
            } else {
                1.0
            };
            pigment * folded_hem * crate::sdf::Sculpt::weave(at)
        },
    );
}

#[cfg(test)]
pub(super) fn emit(
    p: &mut Parts,
    kind: ShirtAppearance,
    body: HumanoidBody,
    surface: &crate::sdf::Sculpt,
    armor: Option<&crate::sdf::Sculpt>,
) {
    emit_dyed(p, kind, body, surface, armor, None);
}

pub(super) fn emit_dyed(
    p: &mut Parts,
    kind: ShirtAppearance,
    body: HumanoidBody,
    surface: &crate::sdf::Sculpt,
    armor: Option<&crate::sdf::Sculpt>,
    finish: Option<tor_protocol::livery::Livery>,
) {
    // Use the sewn chest patch for the issued crest. Keep the mimic print
    // on unmarked shirts. The same visibility test clips it under armour.
    if kind == ShirtAppearance::TShirt {
        if let Some(dye) = finish.filter(|d| d.emblem.is_some()) {
            let field = crate::props::Finish(dye).primary(kind.color(body.woman));
            let ink = insignia::ink(dye, field);
            insignia::triangles(dye.emblem.unwrap(), |face| {
                let [a, b, c] = face.map(|uv| {
                    visible_at(
                        surface,
                        armor,
                        Vec2::new(0.105 * body.build, 0.405) + uv * (0.042 * body.build),
                    )
                });
                if let [Some(a), Some(b), Some(c)] = [a, b, c] {
                    p.matte.tri([a, b, c].map(|v| v + Vec3::Z * 0.003), ink);
                }
            });
            return;
        }
    }
    let mut depth = 0.0;
    let mut patch = |points: [Vec2; 4], color: Vec3, fold: f32| {
        depth += 0.0003;
        // Small fitted cells follow the curved chest rather than cutting
        // through its center with one flat quad. Occlusion is cell-local.
        let at = |u: f32, v: f32| {
            points[0]
                .lerp(points[1], u)
                .lerp(points[3].lerp(points[2], u), v)
        };
        for row in 0..6 {
            for column in 0..6 {
                let u = column as f32 / 6.0;
                let v = row as f32 / 6.0;
                let fitted = [
                    (u, v),
                    (u + 1.0 / 6.0, v),
                    (u + 1.0 / 6.0, v + 1.0 / 6.0),
                    (u, v + 1.0 / 6.0),
                ]
                .map(|(u, v)| {
                    let turn = fold * (0.2 + 0.8 * (PI * u).sin()) * v;
                    visible_at(surface, armor, at(u, v)).map(|p| p + Vec3::Z * (depth + turn))
                });
                if let [Some(a), Some(b), Some(c), Some(d)] = fitted {
                    p.matte
                        .quad_out([a, b, c, d], (a + b + c + d) * 0.25 - Vec3::Z * 0.02, color);
                }
            }
        }
    };
    match kind {
        ShirtAppearance::TShirt => {
            // Tiny mimic-chest emblem: wood, open dark mouth, teeth and latch.
            let x = 0.105 * body.build;
            let y = 0.405;
            let quad = |left: f32, low: f32, right: f32, high: f32| {
                [
                    Vec2::new(x + left, y + low),
                    Vec2::new(x + right, y + low),
                    Vec2::new(x + right, y + high),
                    Vec2::new(x + left, y + high),
                ]
            };
            patch(
                quad(-0.025, -0.024, 0.025, 0.022),
                Vec3::new(0.27, 0.13, 0.06),
                0.0,
            );
            patch(quad(-0.021, -0.002, 0.021, 0.010), DARK, 0.0);
            patch(
                quad(-0.020, -0.019, 0.020, -0.006),
                Vec3::new(0.60, 0.31, 0.10),
                0.0,
            );
            for dx in [-0.015, -0.005, 0.005, 0.015] {
                patch(quad(dx, 0.005, dx + 0.005, 0.010), CREAM, 0.0);
            }
            patch(quad(-0.003, -0.019, 0.003, -0.010), GILT, 0.0);
        }
        ShirtAppearance::HawaiianShirt => {
            let dye = crate::props::Finish(finish.unwrap_or_default());
            let color = dye.primary(kind.color(body.woman));
            // Buttons run only below the shirt's open collar.
            let neckline = NecklineCut::resolve(kind.neckline(body.woman), body).unwrap();
            let sh = body.shoulders * body.build;
            // Broad, turned camp-collar leaves, with a darker fold line and a
            // lighter underside. Keep their tips beside the opening rather
            // than laying a pair of arbitrary triangles across bare sternum.
            for side in [-1.0, 1.0] {
                let inner = side * neckline.edge(0.48);
                patch(
                    [
                        Vec2::new(side * 0.035 * sh, 0.525),
                        Vec2::new(side * 0.10 * sh, 0.505),
                        Vec2::new(side * 0.15 * sh, 0.425),
                        Vec2::new(inner, 0.465),
                    ],
                    dye.secondary(color) * 0.83,
                    0.004 * body.build,
                );
                patch(
                    [
                        Vec2::new(side * 0.040 * sh, 0.523),
                        Vec2::new(side * 0.10 * sh, 0.500),
                        Vec2::new(side * 0.142 * sh, 0.434),
                        Vec2::new(inner + side * 0.006, 0.465),
                    ],
                    color * 1.14,
                    0.012 * body.build,
                );
            }
            let bottom = if body.woman {
                body.bust.map_or(0.27, |bust| bust.fold) - 0.025
            } else {
                0.045
            };
            let top = neckline.bottom - 0.008;
            if top > bottom {
                // Actual narrow front opening, two sewn edges and contrasting
                // coconut buttons. This makes the loose shirt read as woven
                // button-up clothing instead of a printed bodice.
                patch(
                    [
                        Vec2::new(-0.012 * body.build, bottom),
                        Vec2::new(0.012 * body.build, bottom),
                        Vec2::new(0.012 * body.build, top),
                        Vec2::new(-0.012 * body.build, top),
                    ],
                    color * 0.84,
                    0.0,
                );
                patch(
                    [
                        Vec2::new(-0.009 * body.build, bottom),
                        Vec2::new(0.009 * body.build, bottom),
                        Vec2::new(0.009 * body.build, top),
                        Vec2::new(-0.009 * body.build, top),
                    ],
                    color * 1.06,
                    0.0,
                );
                let count = ((top - bottom) / 0.055).floor() as usize;
                for i in 0..=count {
                    let y = bottom + 0.018 + i as f32 * 0.055;
                    if y >= top - 0.008 {
                        continue;
                    }
                    patch(
                        [
                            Vec2::new(-0.0055, y - 0.0055),
                            Vec2::new(0.0055, y - 0.0055),
                            Vec2::new(0.0055, y + 0.0055),
                            Vec2::new(-0.0055, y + 0.0055),
                        ],
                        dye.trim(Vec3::new(0.48, 0.27, 0.11)),
                        0.0,
                    );
                    patch(
                        [
                            Vec2::new(-0.0015, y - 0.0015),
                            Vec2::new(0.0015, y - 0.0015),
                            Vec2::new(0.0015, y + 0.0015),
                            Vec2::new(-0.0015, y + 0.0015),
                        ],
                        DARK,
                        0.0,
                    );
                }
            }
            if body.woman {
                emit_tie(p, body, surface, armor, color);
            }
        }
    }
}

/// Gather the cropped front into a small wrapped knot, with folded hanging
/// ends. Project every sample, including the backs of the tails, so these
/// details cannot cut through the abdomen as its proportions change.
fn emit_tie(
    p: &mut Parts,
    body: HumanoidBody,
    surface: &crate::sdf::Sculpt,
    armor: Option<&crate::sdf::Sculpt>,
    color: Vec3,
) {
    let b = body.build;
    let hem = body.bust.map_or(0.27, |bust| bust.fold) - 0.03;
    let mut triangles = Vec::new();
    let mut panel = |points: [Vec3; 4], tint: f32| {
        let fitted = [points[0], points[3], points[2], points[1]].map(|at| {
            visible_at(surface, None, at.truncate()).map(|support| support + Vec3::Z * at.z)
        });
        if let [Some(a), Some(b), Some(c), Some(d)] = fitted {
            // Keep the known outward parameter winding. The spindle poles
            // and tail tips collapse one triangle; omit it rather than using
            // a zero normal to infer the orientation of its surviving neighbor.
            for triangle in [[a, b, c], [a, c, d]] {
                if (triangle[1] - triangle[0])
                    .cross(triangle[2] - triangle[0])
                    .length_squared()
                    > 1e-16
                {
                    triangles.push((triangle, color * tint));
                }
            }
        }
    };
    // Wrapped spindle: narrow at the two gathered entrances, thick at the
    // middle. Its back meets the shirt while the front has real relief.
    let knot = |u: f32, v: f32| {
        let angle = v * 2.0 * PI;
        let radius = (PI * u).sin().max(0.0);
        Vec3::new(
            (u - 0.5) * 0.044 * b,
            hem + 0.004 + angle.sin() * radius * 0.013 * b,
            // Cancel the decal offset: the gathered back sits only 1 mm
            // off cloth, while its front stands 29 mm proud at unit build.
            (0.015 + angle.cos() * radius * 0.014) * b - 0.004,
        )
    };
    for row in 0..8 {
        for column in 0..12 {
            let u = row as f32 / 8.0;
            let v = column as f32 / 12.0;
            panel(
                [
                    knot(u, v),
                    knot(u, v + 1.0 / 12.0),
                    knot(u + 1.0 / 8.0, v + 1.0 / 12.0),
                    knot(u + 1.0 / 8.0, v),
                ],
                if row == 3 || row == 4 { 0.92 } else { 1.08 },
            );
        }
    }
    for side in [-1.0, 1.0] {
        let tail = |u: f32, v: f32| {
            let angle = v * 2.0 * PI;
            let width = (0.006 + 0.013 * (PI * u).sin()) * (1.0 - u) * b;
            let across = angle.cos();
            Vec3::new(
                side * (0.012 + 0.030 * u) * b + across * width,
                hem + 0.003 - 0.061 * u,
                (0.006
                    + 0.010 * (1.0 - across.abs()) * (1.0 - u)
                    + 0.0015 * angle.sin() * (1.0 - u))
                    * b,
            )
        };
        for row in 0..10 {
            for column in 0..8 {
                let u = row as f32 / 10.0;
                let v = column as f32 / 8.0;
                panel(
                    [
                        tail(u, v),
                        tail(u + 0.1, v),
                        tail(u + 0.1, v + 0.125),
                        tail(u, v + 0.125),
                    ],
                    if column < 4 { 1.10 } else { 0.86 },
                );
            }
        }
    }
    if armor.is_some_and(|cover| {
        layer_coverage::WholeDetailCoverage::front().hides_components(
            cover,
            triangles.iter().map(|(triangle, _)| triangle.as_slice()),
        )
    }) {
        return;
    }
    for (triangle, color) in triangles {
        p.matte.tri(triangle, color);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn test_envelope(
        kind: ShirtAppearance,
        body: HumanoidBody,
        skin: &crate::sdf::Sculpt,
    ) -> crate::sdf::Sculpt {
        let look = Look::of(CreatureModel::Human, 7);
        let bodice = kind.compose(Outfit::native(&look), body.woman).bodice;
        torso_envelope(kind, body, skin, NecklineCut::resolve(bodice.cut, body))
    }

    // Attachment projection intentionally accepts an exterior residual of up
    // to 0.2 mm. A tighter physical-clearance witness must solve the root,
    // rather than treating that approximate attachment point as the surface.
    fn precise_front_hit(form: &crate::sdf::Sculpt, x: f32, y: f32) -> Vec3 {
        let coarse = torso_surface_hit(form, x, y, true).unwrap();
        let mut half = 0.001;
        let (mut inside, mut outside) = loop {
            let inside = coarse - Vec3::Z * half;
            let outside = coarse + Vec3::Z * half;
            if form.distance(inside) <= 0.0 && form.distance(outside) > 0.0 {
                break (inside, outside);
            }
            half *= 2.0;
            assert!(
                half <= 0.032,
                "could not bracket front support surface near {coarse:?}"
            );
        };
        for _ in 0..24 {
            let middle = (inside + outside) * 0.5;
            if form.distance(middle) <= 0.0 {
                inside = middle;
            } else {
                outside = middle;
            }
        }
        let point = (inside + outside) * 0.5;
        assert!(
            form.distance(point).abs() < 0.000001,
            "independent surface root must be accurate to one micron"
        );
        point
    }

    // Human's native Hero outfit includes a cowl and shoulder baldric.
    // Bare-skin witnesses must omit those independent accessories rather than
    // mistake their triangles for shirt cloth or enlarged anatomy.
    fn without_independent_torso_accessories(mut look: Look) -> Look {
        let mut outfit = Outfit::native(&look);
        assert!(
            outfit.neck_drape.is_some(),
            "fixture must expose the retained accessory"
        );
        outfit.neck_drape = None;
        outfit.baldric = None;
        look.outfit = Some(outfit);
        look
    }

    #[test]
    fn native_cowl_is_the_retained_occluder_at_upper_torso_witnesses() {
        use super::super::{biped::Figure, test_support};
        use crate::creatures::rogue_tests::spawn_one;
        use bevy::mesh::VertexAttributeValues;
        for (woman, kind, origin) in [
            (false, ShirtAppearance::TShirt, Vec3::new(0.0, 0.536, 0.0)),
            (
                true,
                ShirtAppearance::HawaiianShirt,
                // The retained fold now ends beside the open V.
                Vec3::new(-0.091, 0.49, 0.0),
            ),
        ] {
            let mut look = Look::with_choice(
                CreatureModel::Human,
                7,
                Some(Variant { woman, ..default() }),
            );
            look.equipment.shirt = Some(kind);
            let body = HumanoidBody::resolve(&look);
            let figure = Figure::resolve(body, &look);
            let cowl = figure
                .outfit
                .neck_drape
                .expect("shirt must retain independent cowl");
            let mut expected = Parts::default();
            expected.set_transform(Affine3A::from_translation(Vec3::new(0.0, 0.515, -0.012)));
            draped_cloth(
                &mut expected.matte,
                ClothSurface::new(
                    SkirtCut::straight(
                        Vec2::new(0.087, 0.078) * body.build,
                        Vec2::new(0.15, 0.118) * body.build,
                    ),
                    0.045,
                    8,
                    -0.025,
                    u64::from(look.v.pattern),
                ),
                cowl.color,
                None,
            );
            expected.set_transform(Affine3A::IDENTITY);
            let cowl_hit = expected
                .matte
                .outer_surface(origin, Vec3::Z)
                .expect("cowl crosses failing ray");
            let mut expected_meshes = Assets::<Mesh>::default();
            let mut materials = Assets::<StandardMaterial>::default();
            let throat = Vec3::new(-0.025, 0.49, 0.0);
            let closed = expected.matte.outer_surface(throat, Vec3::Z).unwrap();
            let expected_model = expected.finish(
                &mut expected_meshes,
                &crate::props::PropMaterials::new(&mut materials),
            );
            let expected_mesh = expected_meshes.get(&expected_model.parts[0].mesh).unwrap();
            let Some(VertexAttributeValues::Float32x3(points)) =
                expected_mesh.attribute(Mesh::ATTRIBUTE_POSITION)
            else {
                panic!("cowl points");
            };
            let indices: Vec<_> = expected_mesh.indices().unwrap().iter().collect();
            let expected_faces: Vec<[Vec3; 3]> = indices
                .as_chunks::<3>()
                .0
                .iter()
                .map(|face| face.map(|i| Vec3::from_array(points[i])))
                .collect();
            let (world, rig, _, meshes) = spawn_one(&look);
            let mut actual = Parts::default();
            let mut identified_cowl_hit = false;
            for surface in test_support::joint_meshes(
                &world,
                &rig,
                &meshes,
                rig.joints[J::Torso as usize].unwrap(),
            ) {
                let Some(VertexAttributeValues::Float32x3(points)) =
                    surface.mesh.attribute(Mesh::ATTRIBUTE_POSITION)
                else {
                    panic!("torso points");
                };
                let indices: Vec<_> = surface.mesh.indices().unwrap().iter().collect();
                for face in indices.as_chunks::<3>().0 {
                    let points = face.map(|i| {
                        surface
                            .transform
                            .transform_point3(Vec3::from_array(points[i]))
                            / crate::creatures::anatomy::HIP_SCALE
                    });
                    actual.matte.tri(points, Vec3::ONE);
                    let mut triangle = Parts::default();
                    triangle.matte.tri(points, Vec3::ONE);
                    if triangle
                        .matte
                        .outer_surface(origin, Vec3::Z)
                        .is_some_and(|hit| hit.distance(cowl_hit) < 0.000001)
                    {
                        identified_cowl_hit |= expected_faces.iter().any(|expected| {
                            points
                                .iter()
                                .zip(expected)
                                .all(|(a, b)| a.distance(*b) < 0.000001)
                        });
                    }
                }
            }
            assert!(
                identified_cowl_hit,
                "actual ray triangle must match independently emitted matte cowl geometry"
            );
            if woman {
                // At the former center witness the shirt opening must now
                // be in front of the body and clear of the old cowl.
                let open = actual.matte.outer_surface(throat, Vec3::Z).unwrap();
                assert!(
                    open.z < closed.z - 0.002,
                    "cowl still spans the throat: {open:?} vs {closed:?}"
                );
            }
            let actual_hit = actual.matte.outer_surface(origin, Vec3::Z).unwrap();
            assert!(actual_hit.distance(cowl_hit) < 0.000001,
                "retained cowl, not invented shirt cloth, owns this hit: {actual_hit:?}, {cowl_hit:?}");
        }
    }

    #[test]
    fn actual_shirts_do_not_add_a_ring_around_the_exposed_neck() {
        use super::super::{biped::Figure, test_support};
        use crate::creatures::rogue_tests::spawn_one;
        use bevy::mesh::VertexAttributeValues;
        for woman in [false, true] {
            for kind in ShirtAppearance::ALL {
                let mut look = Look::with_choice(
                    CreatureModel::Human,
                    7,
                    Some(Variant { woman, ..default() }),
                );
                look.equipment.shirt = Some(kind);
                let look = without_independent_torso_accessories(look);
                let body = HumanoidBody::resolve(&look);
                let figure = Figure::resolve(body, &look);
                let skin = torso_shape(body, None, figure.trim_neck);
                let mut original = Parts::default();
                skin.mesh(
                    &mut original.matte,
                    Vec3::new(-0.38, -0.06, -0.21) * body.build.max(1.0),
                    Vec3::new(0.38, 0.64, 0.24) * body.build.max(1.0),
                    0.0085,
                    &|_, _| look.skin,
                );
                let (world, rig, _, meshes) = spawn_one(&look);
                let mut actual = Parts::default();
                for surface in test_support::joint_meshes(
                    &world,
                    &rig,
                    &meshes,
                    rig.joints[J::Torso as usize].unwrap(),
                ) {
                    let Some(VertexAttributeValues::Float32x3(points)) =
                        surface.mesh.attribute(Mesh::ATTRIBUTE_POSITION)
                    else {
                        panic!("torso positions");
                    };
                    let indices: Vec<_> = surface.mesh.indices().unwrap().iter().collect();
                    for tri in indices.as_chunks::<3>().0 {
                        // joint_meshes includes the rendered torso proportions;
                        // compare against the recipe-space skin on both sides.
                        actual.matte.tri(
                            std::array::from_fn(|i| {
                                surface
                                    .transform
                                    .transform_point3(Vec3::from_array(points[tri[i]]))
                                    / crate::creatures::anatomy::HIP_SCALE
                            }),
                            Vec3::ONE,
                        );
                    }
                }
                // Exercise the old fitted-band height and the neck-root shell
                // on front, back and sides, not only the open front predicate.
                for y in [0.536, 0.544, 0.550, 0.565] {
                    for direction in [Vec3::Z, Vec3::NEG_Z, Vec3::X, Vec3::NEG_X] {
                        let origin = Vec3::Y * y;
                        let before = original.matte.outer_surface(origin, direction).unwrap();
                        let after = actual.matte.outer_surface(origin, direction).unwrap();
                        assert!(before.distance(after) < 0.0002,
                            "{kind:?}, woman={woman}: shirt-colored band/shell enlarged exposed neck at {y}: {before:?} -> {after:?}");
                    }
                    assert!(
                        figure.shirt_support.as_ref().unwrap().distance(Vec3::Y * y)
                            >= y - NecklineCut::COLLAR - 0.000001,
                        "outer-layer support must also stop at the shirt collar"
                    );
                }
                let cut = NecklineCut::resolve(figure.outfit.bodice.cut, body);
                let shoulder = Vec3::new(0.16 * body.shoulders * body.build, 0.525, -0.02);
                assert!(
                    covers(body, figure.outfit.bodice, cut, shoulder),
                    "the repair must retain the shoulder cloth below the collar"
                );
                assert!(!covers(
                    body,
                    figure.outfit.bodice,
                    cut,
                    shoulder + Vec3::Y * 0.006
                ));
            }
        }
    }

    #[test]
    fn emitted_neckline_and_shoulders_are_retained_without_an_inflated_opening() {
        use bevy::mesh::VertexAttributeValues;
        for woman in [false, true] {
            let look = Look::with_choice(
                CreatureModel::Human,
                7,
                Some(Variant { woman, ..default() }),
            );
            let body = HumanoidBody::resolve(&look);
            let skin = torso_shape(body, None, true);
            for kind in ShirtAppearance::ALL {
                let bodice = kind.compose(Outfit::native(&look), woman).bodice;
                let cut = NecklineCut::resolve(bodice.cut, body).unwrap();
                let envelope = torso_envelope(kind, body, &skin, Some(cut));
                let support = retained_support(body, bodice, &envelope);
                let mut actual = Parts::default();
                envelope.mesh_region(
                    &mut actual.matte,
                    Vec3::new(-0.38, -0.06, -0.21) * body.build.max(1.0),
                    Vec3::new(0.38, 0.64, 0.28) * body.build.max(1.0),
                    0.0085,
                    &|_, _| Vec3::ONE,
                    &|at| covers(body, bodice, Some(cut), at),
                    true,
                );
                for fraction in [0.25, 0.50, 0.75] {
                    let y = cut.bottom + (cut.collar - cut.bottom) * fraction;
                    for x in [0.0, cut.edge(y) * 0.5] {
                        assert!(actual.matte.outer_surface(Vec3::new(x, y, 0.0), Vec3::Z).is_none(),
                            "no invented cloth across exposed neckline: {kind:?}, woman={woman}, {x}/{y}");
                        let reserved = precise_front_hit(&support, x, y);
                        assert!(skin.distance(reserved) <= 0.0026 * body.build,
                            "neckline reserve exceeds 2.5 mm skin allowance (0.1 mm numerical tolerance): {kind:?}, woman={woman}");
                    }
                }
                let mut meshes = Assets::<Mesh>::default();
                let mut materials = Assets::<StandardMaterial>::default();
                let model = actual.finish(
                    &mut meshes,
                    &crate::props::PropMaterials::new(&mut materials),
                );
                let mut neckline_vertices = 0;
                let mut shoulder_vertices = 0;
                for part in &model.parts {
                    let Some(VertexAttributeValues::Float32x3(points)) = meshes
                        .get(&part.mesh)
                        .unwrap()
                        .attribute(Mesh::ATTRIBUTE_POSITION)
                    else {
                        panic!("cloth positions");
                    };
                    for point in points {
                        let at = Vec3::from_array(*point);
                        assert!(
                            at.y <= NecklineCut::COLLAR + 0.000001,
                            "shirt mesh leaked above its exact collar boundary: {at:?}"
                        );
                        if at.z > 0.0 && at.y > cut.bottom + 0.008 {
                            assert!(
                                support.distance(at) <= 0.0045,
                                "retained support lost emitted neckline/shoulder cloth at {at:?}"
                            );
                            if (at.x.abs() - cut.edge(at.y)).abs() < 0.02 {
                                neckline_vertices += 1;
                            }
                            if at.x.abs() > 0.13 * body.shoulders * body.build && at.y > 0.46 {
                                shoulder_vertices += 1;
                            }
                        }
                    }
                }
                assert!(neckline_vertices > 10 && shoulder_vertices > 10,
                    "positive coverage witnesses must exercise both edges: {neckline_vertices}/{shoulder_vertices}");
            }
        }
    }

    #[test]
    fn cropped_shirt_preserves_rendered_bare_skin_and_reserves_only_retained_cloth() {
        use super::super::{biped::Figure, test_support};
        use crate::creatures::rogue_tests::spawn_one;
        use bevy::mesh::VertexAttributeValues;
        let mut equipment = Equipment::default();
        equipment.select("hawaiian-shirt").unwrap();
        let look = Look::with_choice(
            CreatureModel::Human,
            7,
            Some(Variant {
                woman: true,
                ..default()
            }),
        )
        .equipped(equipment);
        let look = without_independent_torso_accessories(look);
        let body = HumanoidBody::resolve(&look);
        let figure = Figure::resolve(body, &look);
        let skin = torso_shape(body, None, figure.trim_neck);
        let mut reference = Parts::default();
        skin.mesh(
            &mut reference.matte,
            Vec3::new(-0.38, -0.06, -0.21) * body.build.max(1.0),
            Vec3::new(0.38, 0.64, 0.24) * body.build.max(1.0),
            0.0085,
            &|_, _| look.skin,
        );
        let (world, rig, _, meshes) = spawn_one(&look);
        let torso = rig.joints[J::Torso as usize].unwrap();
        let mut rendered = Parts::default();
        for surface in test_support::joint_meshes(&world, &rig, &meshes, torso) {
            let Some(VertexAttributeValues::Float32x3(points)) =
                surface.mesh.attribute(Mesh::ATTRIBUTE_POSITION)
            else {
                panic!("torso positions");
            };
            let indices: Vec<_> = surface.mesh.indices().unwrap().iter().collect();
            for tri in indices.as_chunks::<3>().0 {
                // Undo only the known torso display scale; retain all owned
                // child-frame transforms before comparing recipe-space skin.
                rendered.matte.tri(
                    std::array::from_fn(|i| {
                        surface
                            .transform
                            .transform_point3(Vec3::from_array(points[tri[i]]))
                            / crate::creatures::anatomy::HIP_SCALE
                    }),
                    Vec3::ONE,
                );
            }
        }
        for x in [-0.025, 0.0, 0.025] {
            for y in [0.12, 0.16, 0.49] {
                let origin = Vec3::new(x, y, 0.0);
                let before = reference.matte.outer_surface(origin, Vec3::Z).unwrap();
                let after = rendered.matte.outer_surface(origin, Vec3::Z).unwrap();
                assert!(
                    before.distance(after) < 0.0002,
                    "shirt must not reshape exposed crop/neckline skin: {before:?} -> {after:?}"
                );
            }
        }
        let envelope = figure.shirt_shape.as_ref().unwrap();
        let retained = figure.shirt_support.as_ref().unwrap();
        assert!(
            retained.distance(Vec3::new(0.0, 0.12, 0.0)) > 0.03,
            "invisible cropped abdomen cannot inflate outer-layer fitting"
        );
        let bust = body.bust.unwrap();
        for side in [-1.0, 1.0] {
            let x = bust.apex(side).x;
            let at = torso_surface_hit(envelope, x, bust.fold + 0.015, true).unwrap();
            assert!(
                retained.distance(at).abs() < 0.002,
                "visible lower-bust cloth must remain in retained support"
            );
            assert!(
                figure.waist_support.distance(at) < 0.002,
                "layer fitting must see the actual rendered shirt envelope"
            );
        }
    }

    #[test]
    fn independent_cloth_bridges_lower_folds_without_flattening_the_body() {
        let body = HumanoidBody::resolve(&Look::with_choice(
            CreatureModel::Human,
            7,
            Some(Variant {
                woman: true,
                ..default()
            }),
        ));
        let skin = torso_shape(body, None, false);
        let bust = body.bust.unwrap();
        let mut old = skin.clone();
        bust_underbridge(&mut old, &bust, 0.55, 0.0, 0.0);
        for kind in ShirtAppearance::ALL {
            let cloth = test_envelope(kind, body, &skin);
            let mut bridged = 0.0f32;
            for side in [-1.0, 1.0] {
                let apex = bust.apex(side);
                let actual_skin = torso_surface_hit(&skin, apex.x, apex.y, true).unwrap();
                let fitted = torso_surface_hit(&cloth, apex.x, apex.y, true).unwrap();
                assert!(fitted.z >= actual_skin.z, "cloth cannot flatten the wearer");
                assert!(
                    fitted.z - actual_skin.z < 0.035 * body.build,
                    "soft fitted fullness must not become a rigid chest plate"
                );
                for offset in [-0.025, -0.010, 0.005, 0.020, 0.035] {
                    let y = bust.fold + offset;
                    let before = torso_surface_hit(&old, apex.x, y, true).unwrap();
                    let after = torso_surface_hit(&cloth, apex.x, y, true).unwrap();
                    bridged = bridged.max(after.z - before.z);
                    assert!(
                        after.z - before.z < 0.065 * body.build,
                        "bounded cloth stand-off, not inflated anatomy"
                    );
                }
            }
            assert!(
                bridged > 0.006 * body.build,
                "must bridge the old under-fold, not just add a thin skin coating: {bridged}"
            );
            let waist_skin = torso_surface_hit(&skin, 0.0, 0.12, true).unwrap();
            let waist_cloth = torso_surface_hit(&cloth, 0.0, 0.12, true).unwrap();
            assert!(
                waist_cloth.z - waist_skin.z < 0.015 * body.build,
                "retain a fitted feminine waist"
            );
        }
    }

    #[test]
    fn woven_male_shirt_has_bounded_ease_and_armor_keeps_its_original_support() {
        use super::super::biped::Figure;
        let base = Look::with_choice(
            CreatureModel::Human,
            7,
            Some(Variant {
                woman: false,
                ..default()
            }),
        );
        let body = HumanoidBody::resolve(&base);
        let skin = torso_shape(body, None, false);
        let tee = test_envelope(ShirtAppearance::TShirt, body, &skin);
        let woven = test_envelope(ShirtAppearance::HawaiianShirt, body, &skin);
        let mut extra = 0.0f32;
        for y in [0.08, 0.12, 0.16, 0.20] {
            let tight = torso_surface_hit(&tee, 0.0, y, true).unwrap();
            let loose = torso_surface_hit(&woven, 0.0, y, true).unwrap();
            extra = extra.max(loose.z - tight.z);
            assert!(loose.z - tight.z < 0.035 * body.build);
        }
        assert!(
            extra > 0.004 * body.build,
            "woven waist must have real ease: {extra}"
        );
        let figures: Vec<_> = ShirtAppearance::ALL
            .into_iter()
            .map(|kind| {
                let mut equipment = Equipment::default();
                equipment.select(kind.name()).unwrap();
                equipment.select("plate-mail").unwrap();
                Figure::resolve(body, &base.clone().equipped(equipment))
            })
            .collect();
        let retained_skin = torso_shape(body, None, figures[1].trim_neck);
        for x in [-0.18, -0.09, 0.0, 0.09, 0.18] {
            for y in [0.08, 0.20, 0.35, 0.48] {
                for z in [-0.12, 0.0, 0.12, 0.20] {
                    let at = Vec3::new(x, y, z);
                    assert_eq!(
                        figures[0].equipped_plate.as_ref().unwrap().distance(at),
                        figures[1].equipped_plate.as_ref().unwrap().distance(at),
                        "inner shirt choice cannot reshape plate armor"
                    );
                    assert_eq!(
                        figures[1].shirt_shape.as_ref().unwrap().distance(at),
                        retained_skin.distance(at),
                        "hidden relaxed envelope must not participate in armor fitting"
                    );
                }
            }
        }
    }

    #[test]
    fn scoop_binding_has_a_joined_round_bottom_and_narrow_knit_edge() {
        let body = HumanoidBody::resolve(&Look::with_choice(
            CreatureModel::Human,
            7,
            Some(Variant {
                woman: true,
                ..default()
            }),
        ));
        let cut = NecklineCut::resolve(
            Neckline::Scoop {
                depth: 0.28,
                width: 0.18,
            },
            body,
        )
        .unwrap();
        let path = scoop_binding(cut);
        assert_eq!(path.len(), 33);
        assert_eq!(
            path[16].0.x, 0.0,
            "one shared bottom, not two separated binding tips"
        );
        assert!(path.iter().all(|(_, width)| *width <= 0.006));
        let near = path[17].0 - path[16].0;
        assert!(
            near.y.abs() < near.x * 0.20,
            "bottom tangent must be almost horizontal"
        );
        for pair in path.windows(2) {
            assert!(pair[1].0.x > pair[0].0.x);
            assert!(pair[0].0.distance(pair[1].0) < 0.025);
        }
    }

    #[test]
    fn ordinary_shirt_sleeve_is_thin_continuous_cloth_not_a_padded_cap() {
        for woman in [false, true] {
            let body = HumanoidBody::resolve(&Look::with_choice(
                CreatureModel::Human,
                7,
                Some(Variant { woman, ..default() }),
            ));
            for side in [-1.0, 1.0] {
                let mut p = Parts::default();
                emit_short_sleeve(&mut p, ShirtAppearance::TShirt, body, side, body.arm_length);
                let skin =
                    upper_arm_form(side, body.build, body.arm_length, body.profile.muscle, 0.94);
                for y in [-0.018, -0.065, -0.11, -0.145] {
                    for direction in [Vec3::X * side, Vec3::Z, Vec3::NEG_Z] {
                        let hit = p
                            .matte
                            .outer_surface(Vec3::Y * (y * body.arm_length), direction)
                            .expect("continuous sleeve over the upper arm");
                        let ease = skin.distance(hit);
                        assert!(
                            ease > 0.001 * body.build && ease < 0.013 * body.build,
                            "thin cloth clearance, not padded sphere: {woman} {side} {y} {ease}"
                        );
                    }
                }
                assert!(
                    p.matte
                        .outer_surface(Vec3::Y * (-0.18 * body.arm_length), Vec3::X * side)
                        .is_none(),
                    "short sleeve leaves lower upper-arm exposed"
                );
                assert!(p.metal.is_empty());
            }
        }
    }

    #[test]
    fn short_sleeve_keeps_its_hem_and_triangle_budget_across_body_scales() {
        use CreatureModel::*;
        for model in [Vampire, Zombie, Nymph, Human, Hobgoblin, Orc, Troll] {
            for build in 0..=2 {
                let body = HumanoidBody::resolve(&Look::with_choice(
                    model,
                    7,
                    Some(Variant { build, ..default() }),
                ));
                for side in [-1.0, 1.0] {
                    let mut parts = Parts::default();
                    emit_short_sleeve(
                        &mut parts,
                        ShirtAppearance::HawaiianShirt,
                        body,
                        side,
                        body.arm_length,
                    );
                    let triangles = parts.matte.surface_triangles().count();
                    let hem = -0.155 * body.arm_length;
                    let cap = parts
                        .matte
                        .outer_surface(Vec3::Y * (-0.11 * body.arm_length), Vec3::NEG_Y)
                        .expect("closed cut at the hem");
                    assert!(
                        (cap.y - hem).abs() < 0.001,
                        "{model:?} build {build} side {side}: {cap:?} vs {hem}"
                    );
                    assert!(parts
                        .matte
                        .surface_triangles()
                        .flatten()
                        .all(|p| p.y >= hem - 0.001));
                    // A failed projection retries with a much finer mesh.
                    // Both sleeves are also queried on every cloak pose.
                    assert!(
                        triangles < 20_000,
                        "{model:?} build {build} side {side}: {triangles} triangles"
                    );
                }
            }
        }
    }

    #[test]
    fn tropical_sleeves_carry_petals_and_leaves_instead_of_plain_shoulder_pads() {
        use bevy::mesh::VertexAttributeValues;
        let body = HumanoidBody::resolve(&Look::of(CreatureModel::Human, 7));
        let mut p = Parts::default();
        emit_short_sleeve(
            &mut p,
            ShirtAppearance::HawaiianShirt,
            body,
            1.0,
            body.arm_length,
        );
        let mut materials = Assets::<StandardMaterial>::default();
        let materials = crate::props::PropMaterials::new(&mut materials);
        let mut meshes = Assets::<Mesh>::default();
        let model = p.finish(&mut meshes, &materials);
        let mut leaves = 0;
        let mut petals = 0;
        for part in &model.parts {
            let Some(VertexAttributeValues::Float32x4(colors)) = meshes
                .get(&part.mesh)
                .unwrap()
                .attribute(Mesh::ATTRIBUTE_COLOR)
            else {
                panic!("sleeve vertex colors");
            };
            for color in colors {
                if color[1] > color[0] * 1.2 {
                    leaves += 1;
                }
                if color[0] > 0.5 && color[0] > color[1] * 2.0 {
                    petals += 1;
                }
            }
        }
        assert!(
            leaves > 10 && petals > 10,
            "readable floral sleeve colors: {leaves} leaves, {petals} petals"
        );
    }

    #[test]
    fn partially_covered_tie_remains_whole() {
        use bevy::mesh::VertexAttributeValues;
        let body = HumanoidBody::resolve(&Look::with_choice(
            CreatureModel::Human,
            7,
            Some(Variant {
                woman: true,
                ..default()
            }),
        ));
        let skin = torso_shape(body, None, false);
        let shirt = test_envelope(ShirtAppearance::HawaiianShirt, body, &skin);
        let mut armor = shirt.clone();
        armor.inflate(0.06);
        armor.carve(crate::sdf::Shape::Beyond(Vec3::NEG_X, 0.0), 0.0);
        let count = |armor: Option<&crate::sdf::Sculpt>| {
            let mut p = Parts::default();
            emit_tie(&mut p, body, &shirt, armor, Vec3::ONE);
            let mut materials = Assets::<StandardMaterial>::default();
            let materials = crate::props::PropMaterials::new(&mut materials);
            let mut meshes = Assets::<Mesh>::default();
            p.finish(&mut meshes, &materials)
                .parts
                .iter()
                .map(|part| {
                    let Some(VertexAttributeValues::Float32x3(points)) = meshes
                        .get(&part.mesh)
                        .unwrap()
                        .attribute(Mesh::ATTRIBUTE_POSITION)
                    else {
                        panic!("tie positions")
                    };
                    points.len()
                })
                .sum::<usize>()
        };
        let whole = count(None);
        assert!(whole > 100, "positive complete tie fixture");
        assert_eq!(
            count(Some(&armor)),
            whole,
            "partial armor must retain whole knot and tails"
        );
        let mut hole = shirt.clone();
        hole.inflate(0.06);
        let hem = body.bust.unwrap().fold - 0.03;
        hole.carve(
            crate::sdf::Shape::Capsule(
                Vec3::new(0.003, hem + 0.004, -1.0),
                Vec3::new(0.003, hem + 0.004, 1.0),
                0.0001,
                0.0001,
            ),
            0.0,
        );
        assert_eq!(count(Some(&hole)), whole, "tiny hole retains complete tie");
    }

    #[test]
    fn gathered_tie_has_volume_folded_tails_and_clearance() {
        use bevy::mesh::VertexAttributeValues;
        for seed in [7, 19, 41] {
            let body = HumanoidBody::resolve(&Look::with_choice(
                CreatureModel::Human,
                seed,
                Some(Variant {
                    woman: true,
                    ..default()
                }),
            ));
            let skin = torso_shape(body, None, false);
            let shirt = test_envelope(ShirtAppearance::HawaiianShirt, body, &skin);
            let hem = body.bust.unwrap().fold - 0.03;
            let mut p = Parts::default();
            emit_tie(&mut p, body, &shirt, None, Vec3::ONE);
            let center = p
                .matte
                .outer_surface(Vec3::new(0.0, hem + 0.004, 0.0), Vec3::Z)
                .expect("solid gathered knot at cropped hem");
            let under = precise_front_hit(&shirt, 0.0, hem + 0.004);
            assert!(
                center.z - under.z > 0.027 * body.build,
                "knot must project beyond a flat applied patch"
            );
            for side in [-1.0, 1.0] {
                let y = hem + 0.003 - 0.061 * 0.5;
                let x = side * 0.027 * body.build;
                let ridge = p
                    .matte
                    .outer_surface(Vec3::new(x, y, 0.0), Vec3::Z)
                    .expect("folded tail center");
                let edge_x = x + 0.008 * body.build;
                let edge = p
                    .matte
                    .outer_surface(Vec3::new(edge_x, y, 0.0), Vec3::Z)
                    .expect("folded tail edge");
                let relief = ridge.z - precise_front_hit(&shirt, x, y).z;
                let edge_relief = edge.z - precise_front_hit(&shirt, edge_x, y).z;
                assert!(
                    relief > edge_relief + 0.002 * body.build,
                    "tail must fold across its width rather than remain flat"
                );
            }
            let mut materials = Assets::<StandardMaterial>::default();
            let materials = crate::props::PropMaterials::new(&mut materials);
            let mut meshes = Assets::<Mesh>::default();
            let model = p.finish(&mut meshes, &materials);
            let mut attachment = f32::INFINITY;
            let mut low = f32::INFINITY;
            let mut high = f32::NEG_INFINITY;
            for part in &model.parts {
                let mesh = meshes.get(&part.mesh).unwrap();
                let Some(VertexAttributeValues::Float32x3(points)) =
                    mesh.attribute(Mesh::ATTRIBUTE_POSITION)
                else {
                    panic!("tie positions")
                };
                let Some(VertexAttributeValues::Float32x3(normals)) =
                    mesh.attribute(Mesh::ATTRIBUTE_NORMAL)
                else {
                    panic!("tie normals")
                };
                let mut pole_samples = 0;
                for (point, normal) in points.iter().zip(normals) {
                    let at = Vec3::from_array(*point);
                    let normal = Vec3::from_array(*normal);
                    assert!(normal.is_finite() && normal.length_squared() > 0.9);
                    if (at.x.abs() - 0.022 * body.build).abs() < 0.000001
                        && (at.y - hem - 0.004).abs() < 0.000001
                    {
                        assert!(normal.x * at.x > 0.0, "spindle pole must face outward");
                        pole_samples += 1;
                    }
                }
                assert!(
                    pole_samples >= 12,
                    "both knot ends must survive triangulation"
                );
                let indices: Vec<_> = mesh.indices().unwrap().iter().collect();
                for face in indices.as_chunks::<3>().0 {
                    let center = face
                        .iter()
                        .map(|&i| Vec3::from_array(points[i]))
                        .sum::<Vec3>()
                        / 3.0;
                    assert!(
                        skin.distance(center) > 0.0,
                        "tie triangle cuts the abdomen at {center:?}"
                    );
                }
                for point in points {
                    let at = Vec3::from_array(*point);
                    if at.x.abs() < 0.000001 && (at.y - hem - 0.004).abs() < 0.000001 {
                        attachment = attachment.min(at.z - under.z);
                    }
                    low = low.min(at.y);
                    high = high.max(at.y);
                    assert!(
                        skin.distance(at) > 0.0,
                        "tie penetrates bare abdomen at {at:?}"
                    );
                    assert!(
                        at.x.abs() < 0.060 * body.build,
                        "tie must leave abdomen exposed"
                    );
                }
            }
            assert!(
                attachment > 0.0 && attachment < 0.0013 * body.build,
                "gathered back must meet the shirt within its 1 mm sewing allowance: {attachment}"
            );
            assert!(low < hem - 0.05 && low >= hem - 0.059);
            assert!(high > hem + 0.01 && high < hem + 0.025);
            let mut armor = shirt.clone();
            armor.inflate(0.06);
            let mut hidden = Parts::default();
            emit_tie(&mut hidden, body, &shirt, Some(&armor), Vec3::ONE);
            assert!(
                hidden.matte.is_empty(),
                "tie must not appear on enclosing armor"
            );
        }
    }

    #[test]
    fn camp_collar_has_fold_relief_and_remains_hidden_under_armor() {
        for woman in [false, true] {
            let body = HumanoidBody::resolve(&Look::with_choice(
                CreatureModel::Human,
                7,
                Some(Variant { woman, ..default() }),
            ));
            let shirt = torso_shape(body, None, false);
            let mut p = Parts::default();
            emit(&mut p, ShirtAppearance::HawaiianShirt, body, &shirt, None);
            let neckline = NecklineCut::resolve(
                Neckline::Plunge {
                    depth: if woman { 0.65 } else { 0.15 },
                    width: if woman { 0.16 } else { 0.12 },
                    wrap: false,
                },
                body,
            )
            .unwrap();
            for (index, side) in [-1.0, 1.0].into_iter().enumerate() {
                let sh = body.shoulders * body.build;
                let corners = [
                    Vec2::new(side * 0.040 * sh, 0.523),
                    Vec2::new(side * 0.10 * sh, 0.500),
                    Vec2::new(side * 0.142 * sh, 0.434),
                    Vec2::new(side * (neckline.edge(0.48) + 0.006), 0.465),
                ];
                // Witness the interior of an emitted triangle, not a fixed
                // chest point which lies outside the female collar leaf.
                // Evaluate its three supporting torso points independently so
                // chest curvature cannot masquerade as a raised cloth fold.
                let samples = [(0.5, 0.5), (2.0 / 3.0, 0.5), (2.0 / 3.0, 2.0 / 3.0)];
                let mut under = Vec3::ZERO;
                let mut expected_turn = 0.0;
                for (u, v) in samples {
                    let at = corners[0]
                        .lerp(corners[1], u)
                        .lerp(corners[3].lerp(corners[2], u), v);
                    under += torso_surface_hit(&shirt, at.x, at.y, true)
                        .expect("collar triangle must have torso support")
                        / 3.0;
                    expected_turn += 0.012 * body.build * (0.2 + 0.8 * (PI * u).sin()) * v / 3.0;
                }
                let origin = Vec3::new(under.x, under.y, 0.0);
                let leaf = p
                    .matte
                    .outer_surface(origin, Vec3::Z)
                    .expect("interior of folded collar triangle");
                // The emission offset alone (0.004 plus patch layering) is
                // insufficient: removing the actual fold must fail this test.
                let base_offset = 0.004 + (index + 1) as f32 * 0.0006;
                let observed_turn = leaf.z - under.z - base_offset;
                assert!(expected_turn > 0.005 * body.build);
                assert!(
                    (observed_turn - expected_turn).abs() < 0.00002,
                    "woman={woman}, side={side}: actual fold {observed_turn}, expected {expected_turn}"
                );
            }
            let mut armor = shirt.clone();
            armor.inflate(0.05);
            let mut covered = Parts::default();
            emit(
                &mut covered,
                ShirtAppearance::HawaiianShirt,
                body,
                &shirt,
                Some(&armor),
            );
            assert!(
                covered.matte.is_empty(),
                "collar/buttons cannot be projected on top of enclosing armor"
            );
        }
    }

    #[test]
    fn replacing_inner_shirt_does_not_replace_plate_shoulder_geometry() {
        use crate::creatures::rogue_tests::spawn_one;
        use bevy::mesh::VertexAttributeValues;
        let arm_points = |shirt: ShirtAppearance| {
            let mut equipment = Equipment::default();
            equipment.select(shirt.name()).unwrap();
            equipment.select("plate-mail").unwrap();
            let look = Look::of(CreatureModel::Human, 7).equipped(equipment);
            let (world, rig, _, meshes) = spawn_one(&look);
            let joint = rig.joints[J::ArmL as usize].unwrap();
            super::super::test_support::joint_meshes(&world, &rig, &meshes, joint)
                .into_iter()
                .flat_map(|surface| {
                    let Some(VertexAttributeValues::Float32x3(points)) =
                        surface.mesh.attribute(Mesh::ATTRIBUTE_POSITION)
                    else {
                        panic!("arm positions");
                    };
                    points
                        .iter()
                        .map(|p| {
                            surface
                                .transform
                                .transform_point3(Vec3::from_array(*p))
                                .to_array()
                        })
                        .collect::<Vec<_>>()
                })
                .collect::<Vec<_>>()
        };
        let tee = arm_points(ShirtAppearance::TShirt);
        let floral = arm_points(ShirtAppearance::HawaiianShirt);
        assert!(!tee.is_empty());
        assert_eq!(
            tee, floral,
            "armor pauldrons own the arm silhouette over either shirt"
        );
    }

    #[test]
    fn short_sleeved_shirts_cover_shoulders_beyond_their_neckline() {
        for woman in [false, true] {
            for shirt in ShirtAppearance::ALL {
                let mut look = Look::with_choice(
                    CreatureModel::Human,
                    7,
                    Some(Variant { woman, ..default() }),
                );
                look.equipment.shirt = Some(shirt);
                let body = HumanoidBody::resolve(&look);
                let figure = super::super::biped::Figure::resolve(body, &look);
                assert!(figure.bare_arms, "short sleeves retain exposed lower arms");
                assert!(!figure.bare_shoulders());
                let cut = NecklineCut::resolve(figure.outfit.bodice.cut, body).unwrap();
                let at = Vec3::new(cut.edge(0.525) + 0.025, 0.525, 0.09);
                assert!(!cut.open(at));
                assert!(bodice_covers(
                    body,
                    figure.outfit.bodice,
                    figure.bare_shoulders(),
                    at
                ));
            }
        }
    }

    #[test]
    fn actual_outer_armor_hides_shirt_prints_but_an_open_cloak_does_not() {
        let body = HumanoidBody::resolve(&Look::of(CreatureModel::Human, 7));
        let shirt = torso_shape(body, None, false);
        let mut armor = shirt.clone();
        armor.inflate(0.03);
        let at = Vec2::new(0.04, 0.35);
        assert!(visible_at(&shirt, None, at).is_some());
        assert!(visible_at(&shirt, Some(&armor), at).is_none());
    }
}
