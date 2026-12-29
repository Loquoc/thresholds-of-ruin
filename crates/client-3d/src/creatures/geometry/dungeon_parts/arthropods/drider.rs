//! A flexible waist overlaps the domed thorax as the arms lead a strike.
//! All eight legs still use the same joint positions as the stance solver.
use super::*;
use bevy::{
    camera::primitives::Aabb,
    mesh::{
        VertexAttributeValues,
        skinning::{SkinnedMesh, SkinnedMeshInverseBindposes},
    },
};

const CARAPACE: V = V::new(0.29, 0.145, 0.128);
const TOBACCO: V = V::new(0.88, 0.553, 0.246);
const DROP: f32 = 0.387;
const BODY_REST: V = V::new(0., -DROP, -0.116);

pub(in super::super) fn spawn(kit: &mut Kit, hips: Entity, l: &Look) {
    let body = kit.joint(J::Body, hips, BODY_REST, "abdomen", |p| {
        abdomen(p, abdomen_radius(Drider, l.v.woman));
        // An arched prosoma, broad enough to enclose the coxae.
        oval(
            &mut p.chitin,
            V::new(0., 0.055, 0.),
            V::new(0.332, 0.285, 0.37),
            CARAPACE,
        );
        for s in [-1., 1.] {
            let at = |x: f32, y, z| V::new(x * s, y, z);
            sweep(
                &mut p.chitin,
                [
                    at(0.135, 0.22, 0.16),
                    at(0.226, 0.161, 0.12),
                    at(0.275, 0.142, -0.104),
                    at(0.21, 0.167, -0.24),
                ],
                [0.05, 0.082, 0.071, 0.023],
                CARAPACE * 1.26,
            );
        }
        if l.wardrobe == Wardrobe::Native {
            escutcheon(p, l);
        }
    });
    spawn_waist(kit, hips, body, l);
    legs(kit, body, l);
}

/// The lower half belongs to the thorax platform, while the upper end
/// stays seated in the pelvis. The existing waist mesh blends between
/// those two frames, so the grounded leg solver can move the thorax
/// without driving rigid waist plates through its ornament.
fn spawn_waist(kit: &mut Kit, hips: Entity, body: Entity, l: &Look) {
    let model = kit.part_prepared("waist plates", |p| waist(p, l), bind_waist);
    let layers: Vec<_> = model
        .parts
        .into_iter()
        .map(|part| {
            let mut layer = kit.commands.spawn((
                Mesh3d(part.mesh),
                MeshMaterial3d(part.material),
                Transform::IDENTITY,
            ));
            if let Some(bounds) = part.bounds {
                // A blend lies inside the union's enclosing sphere even
                // when the platform counters the pelvis's roll and thrust.
                let center = V::from(bounds.center);
                let radius = V::from(bounds.half_extents).length();
                let reach = center
                    .length()
                    .max((center - BODY_REST).length() + BODY_REST.length() + 0.25)
                    + radius;
                layer.insert(Aabb::from_min_max(V::splat(-reach), V::splat(reach)));
            }
            let e = layer.id();
            kit.commands.entity(hips).add_child(e);
            e
        })
        .collect();
    kit.commands.queue(move |world: &mut World| {
        let inverse_bindposes = world
            .get_resource_or_init::<Assets<SkinnedMeshInverseBindposes>>()
            .add(SkinnedMeshInverseBindposes::from(vec![
                Mat4::IDENTITY,
                Mat4::from_translation(-BODY_REST),
            ]));
        for layer in layers {
            world.entity_mut(layer).insert(SkinnedMesh {
                inverse_bindposes: inverse_bindposes.clone(),
                joints: vec![hips, body],
            });
        }
    });
}

fn bind_waist(mesh: &mut Mesh) {
    let Some(VertexAttributeValues::Float32x3(positions)) =
        mesh.attribute(Mesh::ATTRIBUTE_POSITION)
    else {
        return;
    };
    // Keep the flared lower shell rigid against the prosoma, blending
    // across the narrow flexible neck to the pelvis.
    let weights: Vec<_> = positions
        .iter()
        .map(|&[_, y, _]| {
            let upper = ease((y + 0.085) / 0.10);
            [upper, 1.0 - upper, 0.0, 0.0]
        })
        .collect();
    let indices = vec![[0u16, 1, 0, 0]; weights.len()];
    mesh.insert_attribute(
        Mesh::ATTRIBUTE_JOINT_INDEX,
        VertexAttributeValues::Uint16x4(indices),
    );
    mesh.insert_attribute(Mesh::ATTRIBUTE_JOINT_WEIGHT, weights);
}

// Taper the lower end and draw three branching bars across the dorsal surface.
// The pigment is sampled on the shell itself so there are no floating bands.
fn abdomen(p: &mut Parts, r: f32) {
    let samples = 0..=44;
    let mut centers = Vec::new();
    let mut widths = Vec::new();
    for i in samples {
        let t = i as f32 / 44.;
        let w = r * (1. - (t * 2. - 1.).powi(2)).max(0.).sqrt() * (0.50 + 0.86 * t);
        centers.push(V::new(
            0.,
            0.2 + (t - 0.5) * 2.02 * r,
            -0.503 - 0.147 * (1. - t).powi(2),
        ));
        widths.push(Vec2::new(w, w * 1.13).max(Vec2::splat(0.004)));
    }
    p.chitin.tube(&centers, &widths, 48, &|dir, _, t| {
        let u = dir.x.abs();
        let bar = t - 0.21 * (u * 3.35).sin();
        let stripe = (bar - 0.33)
            .abs()
            .min((bar - 0.543).abs())
            .min((bar - 0.753).abs());
        let spine = (u - 0.071) * 0.66;
        let border = if dir.z < 0. {
            spine.min(stripe - 0.053 + u * 0.021)
        } else {
            1.
        };
        let light = (0.53 - border * 36.).clamp(0., 1.);
        CARAPACE.lerp(TOBACCO, light) * (0.73 + t * 0.5)
    });
}

fn waist(p: &mut Parts, l: &Look) {
    let path = [
        V::new(0., -0.36, -0.073),
        V::new(0., -0.244, -0.044),
        V::new(0., -0.124, -0.017),
        V::ZERO,
        V::Y * 0.046,
    ];
    let widths = [
        (0.213, 0.19),
        (0.295, 0.242),
        (0.256, 0.197),
        (0.182, 0.145),
        (0.136, 0.093),
    ];
    p.chitin.tube(
        &path,
        &widths.map(|(x, y)| Vec2::new(x, y)),
        24,
        &|d, _, t| {
            let v = t - 0.14 * d.x.abs();
            let edge = (v - 0.68).abs().min((v - 0.57).abs());
            CARAPACE.lerp(l.trim, (1.3 - edge * 46.).clamp(0., 1.))
        },
    );
}

fn escutcheon(p: &mut Parts, l: &Look) {
    let face = |x: f32, y: f32| {
        V::new(
            x,
            y,
            0.415 - 0.47 * (y - 0.009).powi(2) - 1.1 * (y - 0.196).max(0.) - 1.47 * x * x,
        )
    };
    let path = [
        (0.004, -0.239),
        (0.086, -0.138),
        (0.146, -0.021),
        (0.168, 0.121),
        (0.18, 0.236),
        (0.138, 0.299),
    ];
    let line = path.map(|(_, y)| face(0., y) - V::Z * 0.035);
    p.satin.tube(
        &line,
        &path.map(|(x, _)| Vec2::new(x, 0.036)),
        18,
        &|_, _, _| l.cloth,
    );
    for s in [-1., 1.] {
        let edge = path.map(|(x, y)| face(s * x, y) + V::Z * (1.47 * x * x - 0.034));
        sweep(
            &mut p.metal,
            edge,
            [0.004, 0.01, 0.011, 0.01, 0.01, 0.008],
            l.trim,
        );
        for i in 0..4 {
            let f = (i as f32 - 1.5) / 1.5;
            let root = face(s * 0.013, 0.04 + 0.024 * f);
            claw(
                &mut p.gold,
                root,
                face(s * (0.145 - 0.055 * f.abs()), 0.04 + 0.055 * f) + V::Z * 0.017,
                face(s * (0.109 - 0.077 * f.abs()), 0.04 + 0.147 * f) + V::Z * 0.012,
                0.011,
                l.trim,
            );
        }
    }
    for (y, w) in [(0.02, 0.034), (0.077, 0.023)] {
        oval(&mut p.gold, face(0., y), V::new(w, w * 1.4, 0.016), l.trim);
    }
}

pub(super) fn upper(p: &mut Parts, bend: V, gold: V) {
    sweep(
        &mut p.chitin,
        [V::ZERO, bend * 0.28, bend * 0.54, bend * 0.88, bend],
        [0.103, 0.122, 0.111, 0.076, 0.071],
        CARAPACE,
    );
    let axis = bend.normalize();
    for (t, r) in [(0.42, 0.116), (0.79, 0.092)] {
        p.chitin
            .torus(bend * t, axis, r, 0.009, 14, 5, CARAPACE * 0.68);
    }
    oval(&mut p.chitin, bend, V::splat(0.096), CARAPACE * 0.86);
    p.metal.torus(bend * 0.93, axis, 0.094, 0.017, 16, 5, gold);
}

pub(super) fn lower(p: &mut Parts, foot: V) {
    let arc = |t: f32| foot * t + V::X * foot.x.signum() * (0.036 * (t * TAU * 0.5).sin());
    let pieces = [
        (0., 0.071),
        (0.08, 0.096),
        (0.22, 0.101),
        (0.32, 0.086),
        (0.4, 0.088),
        (0.434, 0.063),
        (0.52, 0.074),
        (0.61, 0.066),
        (0.697, 0.06),
        (0.72, 0.05),
        (0.813, 0.042),
        (0.93, 0.019),
        (1., 0.003),
    ];
    p.chitin.tube(
        &pieces.map(|(t, _)| arc(t)),
        &pieces.map(|(_, r)| Vec2::splat(r)),
        16,
        &|d, _, t| {
            let offset = t + 0.036 * (d.z * 4.5).cos();
            let stripe = (offset - 0.33).abs().min((offset - 0.657).abs());
            CARAPACE.lerp(TOBACCO, (1.8 - stripe * 20.).clamp(0., 1.)) * (1.14 - t * 0.41)
        },
    );
}

// Front straps join a sternum clasp, the two back straps cross between the
// shoulder blades. Project every course onto the actual clothing support.
pub(in crate::creatures::geometry) fn drider_harness(
    p: &mut Parts,
    body: HumanoidBody,
    form: &crate::sdf::Sculpt,
    hide: V,
    gold: V,
) {
    if let Some(bust) = body.bust {
        // Follow the fitted cup and fold on each side. The paired cuirass
        // plates taper to the belt around an open, almond-shaped inset.
        let w = body.build * body.shoulders;
        let clasp = bust.fold + 0.038;
        // The harness is an outer layer over the bound bodice, not a
        // second ribbon at the same depth. Its piping also sits above
        // the leather that supports it.
        let leather_surface = atop_ribbon(BODICE_BINDING_CLEARANCE);
        let piping_surface = atop_ribbon(leather_surface);
        let mut clasp_mount = None;
        for side in [-1., 1.] {
            let (c, r) = bust.mass(side, 0.);
            let point = |x: f32, y| Vec2::new(side * w * x, y);
            let peak = Vec2::new(c.x + side * 0.32 * r.x, c.y + r.y * 0.38);
            let top = point(0.095, 0.501);
            let strap = [(top, 0.018), (point(0.108, 0.412), 0.016), (peak, 0.027)];
            fitted_ribbon(&mut p.satin, form, &strap, true, leather_surface, hide);
            let back = [
                (top, 0.018),
                (point(0.064, 0.393), 0.017),
                (point(0., 0.315), 0.023),
            ];
            fitted_ribbon(&mut p.satin, form, &back, false, leather_surface, hide);
            let waist = |fraction: f32, y| Vec2::new(side * body.waist * body.build * fraction, y);
            let plate = [
                (point(0.138, c.y), 0.027),
                (point(0.119, bust.fold), 0.042),
                (waist(0.118, bust.fold * 0.63), 0.022),
                (waist(0.103, 0.066), 0.024),
                (point(0.048, 0.014), 0.027),
            ];
            for front in [false, true] {
                fitted_ribbon(&mut p.satin, form, &plate, front, leather_surface, hide);
            }
            let piping = [
                (Vec2::new(0., clasp), 0.009),
                (Vec2::new(c.x * 0.71, bust.fold + 0.012), 0.007),
                (waist(0.094, bust.fold * 0.63), 0.006),
                (waist(0.078, 0.067), 0.005),
                (point(0.024, 0.019), 0.003),
            ];
            fitted_ribbon(&mut p.gold, form, &piping, true, piping_surface, gold);
            let thorn = [
                (Vec2::new(0., clasp), 0.012),
                (Vec2::new(c.x, c.y - 0.48 * r.y), 0.008),
                (peak, 0.004),
            ];
            let thorn = FittedStrap::fit(
                form,
                &thorn,
                true,
                piping_surface,
                StrapEdgePolicy::EndUnsupportedRows,
            );
            thorn.emit(&mut p.gold, gold, true);
            // Hardware belongs to the actual sewn path and its local
            // normal. A fixed forward ray floats on rounded cups.
            if let Some(mount) = thorn.at_height(peak.y) {
                p.gold.torus(
                    mount.position + mount.normal * 0.002,
                    mount.normal,
                    0.018,
                    0.005,
                    12,
                    5,
                    gold,
                );
            }
            clasp_mount = clasp_mount.or_else(|| thorn.at_height(clasp));
        }
        if let Some(mount) = clasp_mount {
            let rotation = Quat::from_rotation_arc(V::Z, mount.normal);
            let setting = |b: &mut Builder, depth: f32, radii: V, pigment: V| {
                b.blob_shaped(
                    V::ZERO,
                    radii,
                    7,
                    0.0,
                    |at| mount.position + mount.normal * depth + rotation * at,
                    &|_, _| pigment,
                );
            };
            setting(&mut p.gold, 0.007, V::new(0.03, 0.041, 0.016), gold);
            setting(
                &mut p.satin,
                0.019,
                V::new(0.02, 0.03, 0.012),
                V::new(0.76, 0.09, 0.04),
            );
        }
        return;
    }
    let w = body.build * body.shoulders;
    for front in [true, false] {
        let point = |x: f32, y: f32| Vec2::new(w * x, y);
        for s in [-1., 1.] {
            let back = [
                point(0.135 * s, 0.49),
                point(0., 0.31),
                point(-0.128 * s, 0.15),
            ];
            let chest = [
                point(0.128 * s, 0.49),
                point(0.096 * s, 0.34),
                point(0.155 * s, 0.222),
            ];
            let path = if front { chest } else { back };
            fitted_ribbon(
                &mut p.satin,
                form,
                &path.map(|uv| (uv, 0.024)),
                front,
                0.009,
                hide,
            );
            if front {
                let anchor = path[1];
                if let Some(at) = torso_surface_hit(form, anchor.x, anchor.y, true) {
                    p.gold
                        .torus(at + V::Z * 0.016, V::Z, 0.024, 0.006, 14, 5, gold);
                }
            }
        }
        if front {
            let y = 0.34;
            let x = 0.096;
            let band = [point(-x, y), point(0., y - 0.01), point(x, y)];
            fitted_ribbon(
                &mut p.satin,
                form,
                &band.map(|uv| (uv, 0.016)),
                true,
                0.009,
                hide,
            );
        } else if let Some(at) = torso_surface_hit(form, 0., 0.31, false) {
            p.gold
                .torus(at - V::Z * 0.015, V::Z, 0.034, 0.007, 16, 5, gold);
        }
    }
}

#[test]
fn dungeon_drider_thorax_overlaps_waist_and_coxae() {
    let mut parts = Parts::default();
    let look = Look::of(Drider, 7);
    waist(&mut parts, &look);
    let inside = |v: V| ((v - V::Y * 0.055) / V::new(0.332, 0.285, 0.37)).length() < 1.;
    for (_, _, _, leg) in dungeon::legs(Drider) {
        assert!(inside(leg.root));
    }
    let offset = V::new(0., DROP, 0.116);
    for side in [-1., 1.] {
        assert!(parts
            .chitin
            .surface_triangles()
            .flatten()
            .any(|v| v.x * side > 0.14 && inside(v + offset)));
    }
}

#[test]
fn dungeon_drider_plates_frame_open_waist() {
    let look = Look::preview_adjusted(Drider, 7, |v| v.woman = true);
    let body = HumanoidBody::resolve(&look);
    let form = torso_shape(body, None, false);
    let mut p = Parts::default();
    drider_harness(&mut p, body, &form, CARAPACE, TOBACCO);
    for side in [-1., 1.] {
        assert!(p
            .satin
            .surface_triangles()
            .flatten()
            .any(|v| v.z > 0. && v.x * side > 0.055 && (0.07..0.126).contains(&v.y)));
    }
    assert!(p
        .satin
        .surface_triangles()
        .flatten()
        .all(|v| v.is_finite() && (!(0.08..0.115).contains(&v.y) || v.x.abs() > 0.019)));
}

#[test]
fn drider_outer_harness_clears_the_bound_crop_and_keeps_its_clasp() {
    for build in 0..3 {
        for size in 0..5 {
            let look = Look::with_choice(
                Drider,
                42,
                Some(Variant {
                    woman: true,
                    build,
                    bust: size,
                    ..default()
                }),
            );
            let body = HumanoidBody::resolve(&look);
            let bust = body.bust.unwrap();
            let form = torso_shape(body, None, false);
            let mut parts = Parts::default();
            drider_harness(&mut parts, body, &form, CARAPACE, TOBACCO);
            let satin = parts.satin.surface_triangles().flatten().collect::<Vec<_>>();

            // Both straps pass across the cropped bodice's bound lower
            // edge. Their back surfaces must still clear that inner layer.
            for side in [-1.0, 1.0] {
                let crossing = satin.iter().filter(|p| {
                    p.z > 0.0 && p.x * side > 0.035
                        && (bust.fold - 0.072..bust.fold - 0.018).contains(&p.y)
                });
                let mut count = 0;
                for &p in crossing {
                    count += 1;
                    assert!(
                        form.distance(p) > BODICE_BINDING_CLEARANCE - 0.001,
                        "build {build}, bust {size}, side {side}: overlay intersects binding at {p:?}"
                    );
                }
                assert!(count > 12, "missing crossing witness");
            }

            // The central oval remains mounted on the actual fitted
            // clasp path, rather than disappearing on a narrow bust.
            let clasp = bust.fold + 0.038;
            let center = torso_surface_hit(&form, 0.0, clasp, true).unwrap();
            let ruby = satin.iter().filter(|p| {
                p.x.abs() < 0.022 && (p.y - clasp).abs() < 0.035 && p.z > center.z + 0.015
            }).count();
            assert!(ruby > 60, "build {build}, bust {size}: clasp lost its mount");
        }
    }
}

#[cfg(test)]
mod articulation_tests {
    use super::*;
    use crate::creatures::geometry::test_support::{front_ray_depth, joint_meshes};
    use crate::creatures::rogue_tests::animate_look;
    use crate::surface::SurfaceRecipe;

    fn actor_frame(world: &World, root: Entity, mut entity: Entity) -> Mat4 {
        let mut frame = Mat4::IDENTITY;
        while entity != root {
            frame = world.get::<Transform>(entity).unwrap().to_matrix() * frame;
            entity = world.get::<ChildOf>(entity).unwrap().parent();
        }
        frame
    }

    /// Use the emitted joint-owned mesh and its actual skinning palette when
    /// present, rather than a proxy ellipsoid or an independently posed tube.
    fn material_triangles(
        world: &World,
        root: Entity,
        joint: J,
        recipe: SurfaceRecipe,
        output_frame: Mat4,
    ) -> Vec<[Vec3; 3]> {
        let rig = world.get::<Rig>(root).unwrap();
        let meshes = world.resource::<Assets<Mesh>>();
        let materials = world.resource::<Assets<StandardMaterial>>();
        let owner = rig.joint(joint).unwrap();
        let mut output = Vec::new();
        for part in joint_meshes(world, rig, meshes, owner) {
            let material = materials
                .get(
                    &world
                        .get::<MeshMaterial3d<StandardMaterial>>(part.entity)
                        .unwrap()
                        .0,
                )
                .unwrap();
            if material.perceptual_roughness != recipe.perceptual_roughness
                || material.metallic != recipe.metallic
            {
                continue;
            }
            let positions = part
                .mesh
                .attribute(Mesh::ATTRIBUTE_POSITION)
                .unwrap()
                .as_float3()
                .unwrap();
            let points: Vec<Vec3> = if let Some(skin) = world.get::<SkinnedMesh>(part.entity) {
                let bindings = world.resource::<Assets<SkinnedMeshInverseBindposes>>();
                let bind = bindings.get(&skin.inverse_bindposes).unwrap();
                let palette: Vec<_> = skin
                    .joints
                    .iter()
                    .zip(bind.iter())
                    .map(|(&joint, &inverse)| {
                        output_frame * actor_frame(world, root, joint) * inverse
                    })
                    .collect();
                let Some(VertexAttributeValues::Uint16x4(indices)) =
                    part.mesh.attribute(Mesh::ATTRIBUTE_JOINT_INDEX)
                else {
                    panic!("skin indices");
                };
                let Some(VertexAttributeValues::Float32x4(weights)) =
                    part.mesh.attribute(Mesh::ATTRIBUTE_JOINT_WEIGHT)
                else {
                    panic!("skin weights");
                };
                positions
                    .iter()
                    .zip(indices)
                    .zip(weights)
                    .map(|((&point, indices), weights)| {
                        indices
                            .iter()
                            .zip(weights)
                            .map(|(&i, &w)| {
                                palette[i as usize].transform_point3(Vec3::from_array(point)) * w
                            })
                            .sum()
                    })
                    .collect()
            } else {
                let pose = output_frame * actor_frame(world, root, part.entity);
                positions
                    .iter()
                    .map(|&p| pose.transform_point3(Vec3::from_array(p)))
                    .collect()
            };
            let indices: Vec<_> = part.mesh.indices().unwrap().iter().collect();
            output.extend(
                indices
                    .as_chunks::<3>()
                    .0
                    .iter()
                    .map(|i| i.map(|n| points[n])),
            );
        }
        assert!(!output.is_empty(), "actual {joint:?} material witness");
        output
    }

    #[test]
    fn drider_flexible_waist_does_not_obscure_the_prosomal_escutcheon() {
        use crate::creatures::Move;
        let mut failures = Vec::new();
        for woman in [false, true] {
            for build in 0..3 {
                let look = Look::preview_adjusted(Drider, 42, |v| {
                    v.woman = woman;
                    v.build = build;
                });
                let (mut app, root) = animate_look(look, 4, |_| Vec3::ZERO);
                for phase in [
                    None,
                    Some(0.10),
                    Some(0.25),
                    Some(Move::Strike.impact()),
                    Some(0.54),
                    Some(0.68),
                    Some(0.78),
                    Some(0.90),
                ] {
                    app.world_mut().get_mut::<Anim>(root).unwrap().action =
                        phase.map(|t| (Move::Strike, t - 0.016 / Move::Strike.duration()));
                    app.update();
                    let world = app.world();
                    let rig = world.get::<Rig>(root).unwrap();
                    let body = actor_frame(world, root, rig.joint(J::Body).unwrap()).inverse();
                    let waist =
                        material_triangles(world, root, J::Hips, SurfaceRecipe::CHITIN, body);
                    // The lower skin must remain embedded on both sides
                    // of the domed thorax, not merely retreat from the badge.
                    let inside = |v: Vec3| {
                        ((v - Vec3::Y * 0.055) / Vec3::new(0.332, 0.285, 0.37)).length_squared()
                            < 1.
                    };
                    for side in [-1., 1.] {
                        assert!(
                            waist
                                .iter()
                                .flatten()
                                .any(|&v| v.x * side > 0.14 && inside(v)),
                            "lower waist remains seated on the thorax: {woman}/{build}/{phase:?}/{side}"
                        );
                    }
                    let plate =
                        material_triangles(world, root, J::Body, SurfaceRecipe::LEATHER, body);
                    let (min_y, max_y) = plate
                        .iter()
                        .flatten()
                        .fold((f32::INFINITY, f32::NEG_INFINITY), |(lo, hi), p| {
                            (lo.min(p.y), hi.max(p.y))
                        });
                    let mut max_depth = 0.0_f32;
                    let mut pierced = 0;
                    let mut samples = 0;
                    for fraction in [0.25, 0.4, 0.55, 0.7, 0.85] {
                        for x in [-0.075, -0.035, 0., 0.035, 0.075] {
                            let at = Vec2::new(x, min_y + fraction * (max_y - min_y));
                            let Some(front) = plate
                                .iter()
                                .filter_map(|&t| front_ray_depth(t, at))
                                .max_by(f32::total_cmp)
                            else {
                                continue;
                            };
                            samples += 1;
                            if let Some(overlap) = waist
                                .iter()
                                .filter_map(|&t| front_ray_depth(t, at))
                                .max_by(f32::total_cmp)
                            {
                                let depth = overlap - front;
                                max_depth = max_depth.max(depth);
                                pierced += usize::from(depth > 0.012);
                            }
                        }
                    }
                    println!(
                        "drider waist/escutcheon {woman}/{build}/{phase:?}: {pierced}/{samples} samples obscured; max {max_depth:.4}"
                    );
                    assert!(samples >= 15, "the plate retains its appreciable surface");
                    if pierced > 0 {
                        failures.push((woman, build, phase, pierced, max_depth));
                    }
                }
            }
        }
        assert!(
            failures.is_empty(),
            "waist crosses the outer face: {failures:?}"
        );
    }
}
