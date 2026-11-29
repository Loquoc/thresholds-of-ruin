//! Shrouded ghosts: an old pilgrim's loose winding cloth and a veiled woman's
//! cross-wrap share one legless rig. Solidity is a material choice.
use super::*;
use crate::creatures::ghost_motion::{Cloth, Flow};
use bevy::render::{
    mesh::{
        skinning::{SkinnedMesh, SkinnedMeshInverseBindposes},
        VertexAttributeValues,
    },
    primitives::Aabb,
};

const MIST: Vec3 = Vec3::new(0.51, 0.73, 0.72);

// Shared bias lines and widths for the same robe in both optical modes.
const BIAS_FOLDS: [(f32, bool); 6] = [
    (0.39, true),
    (0.29, true),
    (0.19, true),
    (0.11, true),
    (0.33, false),
    (0.16, false),
];

fn fold_at(row: usize, t: f32, build: f32) -> (f32, f32) {
    let curve = (PI * t).sin();
    let height = BIAS_FOLDS[row].0 - (0.12 + 0.027 * row as f32) * t - 0.032 * curve;
    (height, (0.026 + 0.008 * curve) * build)
}

fn bias_direction(body: HumanoidBody) -> f32 {
    if body.woman {
        -1.0
    } else {
        1.0
    }
}

/// Raised diagonal linen on the solid body only.
pub(super) fn wraps(p: &mut Parts, body: HumanoidBody, look: &Look, support: &crate::sdf::Sculpt) {
    for (row, &(_, front)) in BIAS_FOLDS.iter().enumerate() {
        let path = std::array::from_fn::<_, 19, _>(|i| {
            let t = i as f32 / 18.0;
            let x = bias_direction(body) * (0.20 - 0.36 * t) * body.build;
            let (y, width) = fold_at(row, t, body.build);
            (Vec2::new(x, y), width)
        });
        let color = look.cloth * if row % 2 == 0 { 1.045 } else { 0.975 };
        fitted_ribbon(
            &mut p.matte,
            support,
            &path,
            front,
            0.014 + row as f32 * 0.002,
            color,
        );
    }
}

/// In blended linen, extra surfaces over the torso leave dark wedges as
/// depth order changes. Carry the very same bias lines in the one exterior
/// surface instead. The strip's raised-looking light edge and soft shadow
/// are pigments; they cannot obscure skin or add a second blend.
pub(super) fn spectral_linen(base: Vec3, body: HumanoidBody, at: Vec3) -> Vec3 {
    let along = (0.20 - bias_direction(body) * at.x / body.build) / 0.36;
    let t = along.clamp(0.0, 1.0);
    let side = ease((0.09 - (along - t).abs()) / 0.09) * ease(at.z.abs() / 0.056);
    let mut lift = 0.0_f32;
    let mut shade = 0.0_f32;
    for (row, &(_, front)) in BIAS_FOLDS.iter().enumerate() {
        if front != (at.z > 0.0) {
            continue;
        }
        let (height, width) = fold_at(row, t, body.build);
        let edge = (at.y - height) / width;
        lift = lift.max((1.0 - (edge - 0.51).abs() / 0.84).max(0.0));
        shade = shade.max((1.0 - (edge + 0.65).abs() / 0.63).max(0.0));
    }
    base.lerp(Vec3::new(0.93, 0.89, 0.78), 0.56) * (1.0 + side * (0.22 * lift - 0.20 * shade))
}

/// Cloth sleeve bands terminate in uneven tapered pennants. Hands and the
/// forearm remain the same free hand and limb anatomy as other humanoids.
pub(super) fn sleeve(p: &mut Parts, body: HumanoidBody, side: f32, look: &Look) {
    let colors = [look.cloth * 0.89, look.cloth * 1.06];
    let length = if body.woman {
        0.20
    } else {
        0.44 + side * 0.045
    };
    let root_y = if body.woman { -0.12 } else { -0.03 };
    let b = body.build;
    let at = |a: f32, t: f32| {
        let (s, c) = a.sin_cos();
        let nap = 0.5 + 0.5 * (a * 7.0 + side).sin();
        let flare = 0.085 + t * (0.025 + 0.026 * c.abs());
        let cut = length * (0.63 + 0.27 * nap - 0.18 * c);
        Vec3::new(
            s * flare * b + side * t * 0.023,
            root_y - cut * t,
            c * flare * b - t * 0.07,
        )
    };
    for v in 0..11 {
        for k in 0..40 {
            let t0 = v as f32 / 11.0;
            let t1 = (v + 1) as f32 / 11.0;
            let a = k as f32 * TAU / 40.0;
            let b = (k + 1) as f32 * TAU / 40.0;
            p.matte.quad_out(
                [at(a, t0), at(b, t0), at(b, t1), at(a, t1)],
                Vec3::new(0.0, root_y - length * t0, -0.07 * t0),
                colors[usize::from(k % 6 == 0)],
            );
        }
    }
}

/// A torn veil wraps around the back of the crown, keeping the face open.
pub(super) fn veil(kit: &mut Kit, head: Entity, look: &Look) {
    let model = kit.part_prepared(
        "ghost-veil",
        |p| {
            let at = |u: f32, t: f32| {
                let a = (-0.70 + 1.40 * u) * PI;
                let (s, c) = a.sin_cos();
                let hem = 0.54 + 0.14 * (u * 21.0).sin().powi(2) + 0.06 * u;
                let r = 0.063 + 0.141 * ease(t * 5.3) + 0.020 * t;
                Vec3::new(
                    s * r,
                    0.362 + 0.032 * c - t * hem,
                    -c * r - 0.070 - 0.16 * t,
                )
            };
            for i in 0..24 {
                for j in 0..16 {
                    let a = i as f32 / 24.0;
                    let b = (i + 1) as f32 / 24.0;
                    let c = j as f32 / 16.0;
                    let d = (j + 1) as f32 / 16.0;
                    let q = [at(a, c), at(b, c), at(b, d), at(a, d)];
                    cloth(
                        &mut p.matte,
                        q,
                        look.cloth * (0.83 + 0.11 * (a * 32.0).sin()),
                    );
                }
            }
        },
        |mesh| Flow::Veil.bind(mesh),
    );
    hang(kit, head, model, Flow::Veil);
}

fn cloth(b: &mut Builder, q: [Vec3; 4], color: Vec3) {
    // Reuse the same thin sheet in both modes; render either exposed side.
    b.tri([q[0], q[1], q[2]], color);
    b.tri([q[0], q[2], q[3]], color);
    b.tri([q[2], q[1], q[0]], color * 0.90);
    b.tri([q[3], q[2], q[0]], color * 0.90);
}

/// A single curving vapor column goes all the way from the waist to its
/// taper. No filled pelvis, separate leg shapes or feet are beneath it.
pub(super) fn train(kit: &mut Kit, hips: Entity, body: HumanoidBody, look: &Look) {
    let flowing = kit.part_prepared(
        "ghost-train",
        |p| {
            let sweep = if body.woman { -1.0 } else { 1.0 };
            let center = |t: f32| {
                Vec3::new(
                    sweep * 0.32 * (t * 7.1).sin() * t,
                    0.096 - t * 1.12 + 0.25 * t.powi(5),
                    -0.43 * t.powi(2) - 0.25 * t.powi(4),
                )
            };
            let surface = |a: f32, t: f32| {
                let (s, c) = a.sin_cos();
                let fold = 1.0 + 0.11 * (a * 7.0 + t * 11.0).sin();
                let width = (0.15 * body.build * body.hips_width + 0.135 * t)
                    * (1.0 - t).powf(if body.woman { 0.76 } else { 0.94 });
                center(t) + Vec3::new(s * width * fold, 0.027 * c * t, c * width * fold * 0.73)
            };
            for row in 0..30 {
                let t = row as f32 / 30.0;
                let next = (row + 1) as f32 / 30.0;
                for i in 0..44 {
                    let a = i as f32 * TAU / 44.0;
                    let b = (i + 1) as f32 * TAU / 44.0;
                    let tint = look.cloth.lerp(MIST, ease(t * 1.65))
                        * (0.91 + 0.08 * (a * 7.0 + t * 11.0).cos());
                    p.matte.quad_out(
                        [
                            surface(a, t),
                            surface(b, t),
                            surface(b, next),
                            surface(a, next),
                        ],
                        center((t + next) * 0.5),
                        tint,
                    );
                }
            }
            // Torn strips peel off the same waist and flow with the train.
            // Start high and overlap the bodice rather than floating below it.
            for k in 0..7 {
                let a = k as f32 * TAU / 7.0;
                let length = 0.62 + 0.31 * rand(27, k);
                let start = if k % 2 == 0 { 0.02 } else { 0.19 };
                let at = |u: f32, across: f32| {
                    let t = start + u * (length - start);
                    let angle = a + t * (1.25 + 0.28 * (k as f32).sin());
                    let away = Vec3::new(angle.sin(), 0.11, angle.cos());
                    let w = 0.115 * (1.0 - u).powf(0.76);
                    surface(angle + across * w * 5.0, t)
                        + away * (0.016 + (PI * u * 0.83).sin() * (0.12 + 0.06 * (a * 2.0).sin()))
                };
                for i in 0..20 {
                    let t = i as f32 / 20.0;
                    let n = (i + 1) as f32 / 20.0;
                    let fade = ease(t);
                    cloth(
                        &mut p.matte,
                        [at(t, -1.0), at(t, 1.0), at(n, 1.0), at(n, -1.0)],
                        look.cloth.lerp(look.trim, fade) * (1.02 + 0.09 * (i as f32).sin()),
                    );
                }
            }
        },
        |mesh| {
            Flow::Train.bind(mesh);
            if look.style != Style::Ghost {
                return;
            }
            let Some(VertexAttributeValues::Float32x3(points)) =
                mesh.attribute(Mesh::ATTRIBUTE_POSITION)
            else {
                return;
            };
            let fade: Vec<_> = points
                .iter()
                .map(|p| 0.16 + 0.84 * ease((p[1] + 0.75) / 0.70))
                .collect();
            if let Some(VertexAttributeValues::Float32x4(colors)) =
                mesh.attribute_mut(Mesh::ATTRIBUTE_COLOR)
            {
                for (c, a) in colors.iter_mut().zip(fade) {
                    c[3] = a;
                }
            }
        },
    );
    hang(kit, hips, flowing, Flow::Train);
}

/// Like the tailored veil, use one skin for every layer and its sheet.
/// Bevy's prepared-rig loader already remaps skin links and bind poses.
fn hang(kit: &mut Kit, parent: Entity, model: Model, flow: Flow) {
    let [mid, hem] = flow.pivots();
    let mut next = parent;
    let links = [Vec3::ZERO, mid, hem - mid].map(|offset| {
        let e = kit
            .commands
            .spawn((Transform::from_translation(offset), Visibility::Inherited))
            .id();
        kit.commands.entity(next).add_child(e);
        next = e;
        e
    });
    let layers: Vec<_> = model
        .0
        .into_iter()
        .zip(model.2)
        .map(|((mesh, material), bounds)| {
            let mut layer =
                kit.commands
                    .spawn((Mesh3d(mesh), MeshMaterial3d(material), Transform::IDENTITY));
            if let Some(bounds) = bounds {
                let center = Vec3::from(bounds.center);
                let half = Vec3::from(bounds.half_extents) + Vec3::splat(0.40);
                layer.insert(Aabb::from_min_max(center - half, center + half));
            }
            let e = layer.id();
            kit.commands.entity(links[0]).add_child(e);
            e
        })
        .collect();
    kit.commands.queue(move |world: &mut World| {
        let inverse_bindposes = world
            .get_resource_or_init::<Assets<SkinnedMeshInverseBindposes>>()
            .add(SkinnedMeshInverseBindposes::from(vec![
                Mat4::IDENTITY,
                Mat4::from_translation(-mid),
                Mat4::from_translation(-hem),
            ]));
        for e in layers {
            world.entity_mut(e).insert(SkinnedMesh {
                inverse_bindposes: inverse_bindposes.clone(),
                joints: links.to_vec(),
            });
        }
    });
    kit.rig.ghost_cloth.push(Cloth { links, flow });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::creatures::rogue_tests::{animate_look, spawn_one};

    fn look(model: CreatureModel, woman: bool) -> Look {
        Look::with_choice(model, 42, Some(Variant { woman, ..default() }))
    }

    #[test]
    fn ghost_variants_use_matching_legless_geometry_and_distinct_optics() {
        for woman in [false, true] {
            let inspect = |model| {
                let (world, rig, library, meshes) = spawn_one(&look(model, woman));
                for j in [J::LegL, J::LegR, J::ShinL, J::ShinR, J::FootL, J::FootR] {
                    assert!(rig.joint(j).is_none(), "a ghost never creates {j:?}");
                }
                for j in [J::Head, J::HandL, J::HandR] {
                    assert!(rig.joint(j).is_some(), "keep upper-body animation sockets");
                }
                let train = rig
                    .ghost_cloth
                    .iter()
                    .find(|p| p.flow == Flow::Train)
                    .unwrap();
                let mesh_part = world
                    .get::<Children>(train.links[0])
                    .unwrap()
                    .iter()
                    .find(|&e| world.get::<Mesh3d>(e).is_some())
                    .unwrap();
                let material = &world
                    .get::<MeshMaterial3d<StandardMaterial>>(mesh_part)
                    .unwrap()
                    .0;
                assert_eq!(
                    *material == library.materials.ghost(),
                    model == CreatureModel::Ghost
                );
                let mesh = meshes
                    .get(&world.get::<Mesh3d>(mesh_part).unwrap().0)
                    .unwrap();
                let Some(VertexAttributeValues::Float32x3(points)) =
                    mesh.attribute(Mesh::ATTRIBUTE_POSITION)
                else {
                    panic!("train vertices")
                };
                let Some(VertexAttributeValues::Float32x4(colors)) =
                    mesh.attribute(Mesh::ATTRIBUTE_COLOR)
                else {
                    panic!("train colors")
                };
                assert!(points.iter().any(|p| p[1] > 0.07), "train joins at waist");
                assert!(
                    points.iter().any(|p| p[1] < -0.5 && p[2] < -0.56),
                    "train trails"
                );
                if model == CreatureModel::Ghost {
                    assert!(points
                        .iter()
                        .zip(colors)
                        .any(|(p, c)| p[2] < -0.57 && c[3] < 0.25));
                } else {
                    assert!(colors.iter().all(|c| c[3] == 1.0));
                }
                points.clone()
            };
            // Conversion can remap vertex order when it combines material
            // batches, so compare occupied positions, not renderer indices.
            let points = |model| {
                let mut result = inspect(model);
                result.sort_unstable_by_key(|p| p.map(f32::to_bits));
                result
            };
            assert_eq!(
                points(CreatureModel::Ghost),
                points(CreatureModel::SolidGhost)
            );
        }
    }

    #[test]
    fn ghost_glides_without_feet_and_keeps_its_action_joints() {
        let (mut app, root) = animate_look(look(CreatureModel::Ghost, true), 18, |i| {
            Vec3::Z * 0.021 * i as f32
        });
        let pose = |app: &App, joint| {
            let rig = app.world().get::<Rig>(root).unwrap();
            *app.world()
                .get::<Transform>(rig.joint(joint).unwrap())
                .unwrap()
        };
        let rig = app.world().get::<Rig>(root).unwrap();
        let hover = pose(&app, J::Lift).translation.y / rig.scale;
        assert!((0.06..0.14).contains(&hover), "unscaled lift: {hover}");
        assert!(app
            .world()
            .get::<Anim>(root)
            .unwrap()
            .contacts
            .rig
            .is_none());
        let hand = pose(&app, J::ArmR).rotation;
        app.world_mut()
            .get_mut::<Anim>(root)
            .unwrap()
            .act(Move::Strike);
        for _ in 0..13 {
            app.update();
        }
        assert!(hand.angle_between(pose(&app, J::ArmR).rotation) > 0.25);
    }

    #[test]
    fn ghost_cloth_keeps_anchors_and_releases_the_hem_after_a_gliding_turn() {
        let (mut app, root) = animate_look(look(CreatureModel::Ghost, true), 18, |_| Vec3::ZERO);
        let rig = app.world().get::<Rig>(root).unwrap();
        assert_eq!(
            rig.ghost_cloth.len(),
            2,
            "train and veil each have an attachment"
        );
        let links: Vec<_> = rig.ghost_cloth.iter().map(|piece| piece.links).collect();
        let actual = |app: &App, entity| *app.world().get::<Transform>(entity).unwrap();
        let apply = |app: &App, links: [Entity; 3], p: Vec3, w: [f32; 4]| {
            let world = app.world();
            let attached = world
                .get::<Children>(links[0])
                .unwrap()
                .iter()
                .find_map(|e| world.get::<SkinnedMesh>(e))
                .expect("real mesh skin");
            assert_eq!(attached.joints, links);
            let inverse = world
                .resource::<Assets<SkinnedMeshInverseBindposes>>()
                .get(&attached.inverse_bindposes)
                .unwrap();
            let mid = actual(app, links[1]).compute_matrix();
            let tip = mid * actual(app, links[2]).compute_matrix();
            [Mat4::IDENTITY, mid, tip]
                .into_iter()
                .zip(w)
                .zip(inverse.iter())
                .map(|((at, weight), bind)| (at * *bind).transform_point3(p) * weight)
                .sum::<Vec3>()
        };
        let initial = links
            .iter()
            .map(|x| actual(&app, x[2]).rotation)
            .collect::<Vec<_>>();
        for frame in 1..=45 {
            let p = if frame <= 22 {
                Vec3::Z * frame as f32 * 0.024
            } else {
                Vec3::Z * 22.0 * 0.024 + Vec3::X * (frame - 22) as f32 * 0.022
            };
            app.world_mut()
                .get_mut::<Transform>(root)
                .unwrap()
                .translation = p;
            app.update();
        }
        let peak = links
            .iter()
            .map(|x| actual(&app, x[2]).rotation)
            .collect::<Vec<_>>();
        for (initial, peak) in initial.into_iter().zip(&peak) {
            assert!(
                initial.angle_between(*peak) > 0.12,
                "free hem must follow travel"
            );
        }
        for (i, [fixed, middle, tip]) in links.iter().copied().enumerate() {
            let world = app.world();
            let mesh = world
                .get::<Children>(fixed)
                .unwrap()
                .iter()
                .find_map(|e| world.get::<Mesh3d>(e))
                .unwrap();
            let mesh = world.resource::<Assets<Mesh>>().get(&mesh.0).unwrap();
            let Some(VertexAttributeValues::Float32x3(points)) =
                mesh.attribute(Mesh::ATTRIBUTE_POSITION)
            else {
                panic!("cloth positions")
            };
            let Some(VertexAttributeValues::Float32x4(weights)) =
                mesh.attribute(Mesh::ATTRIBUTE_JOINT_WEIGHT)
            else {
                panic!("cloth weights")
            };
            assert!(weights
                .iter()
                .all(|w| (w.iter().sum::<f32>() - 1.0).abs() < 1e-6));
            let anchor = weights
                .iter()
                .position(|w| *w == [1.0, 0.0, 0.0, 0.0])
                .unwrap();
            let hem = weights.iter().position(|w| w[2] > 0.98).unwrap();
            let pose = |k| {
                apply(
                    &app,
                    [fixed, middle, tip],
                    Vec3::from_array(points[k]),
                    weights[k],
                )
            };
            assert!(pose(anchor).abs_diff_eq(Vec3::from_array(points[anchor]), 1e-6));
            assert!(
                pose(hem).distance(Vec3::from_array(points[hem]))
                    > if i == 0 { 0.12 } else { 0.055 }
            );
        }
        let mut previous = peak.clone();
        for _ in 0..83 {
            app.update();
            for (piece, old) in links.iter().zip(&mut previous) {
                let current = actual(&app, piece[2]).rotation;
                assert!(
                    old.angle_between(current) < 0.055,
                    "the hem must not snap at the stop"
                );
                *old = current;
            }
        }
        assert!(
            previous
                .into_iter()
                .all(|rotation| rotation.angle_between(Quat::IDENTITY) < 0.11),
            "the hem settles to its idle drift rather than retaining travel lean"
        );
    }

    #[test]
    fn spectral_linen_emits_a_single_exterior_across_the_front_wraps() {
        for woman in [false, true] {
            let (world, rig, library, meshes) = spawn_one(&look(CreatureModel::Ghost, woman));
            let torso = rig.joint(J::Torso).unwrap();
            let layers: Vec<_> = world
                .get::<Children>(torso)
                .unwrap()
                .iter()
                .filter_map(|e| {
                    Some((
                        world.get::<Mesh3d>(e)?,
                        world.get::<MeshMaterial3d<StandardMaterial>>(e)?,
                    ))
                })
                .collect();
            assert_eq!(
                layers.len(),
                1,
                "the ghost torso must have authored exterior"
            );
            assert_eq!(layers[0].1 .0, library.materials.ghost());
            let mesh = meshes.get(&layers[0].0 .0).unwrap();
            let Some(VertexAttributeValues::Float32x3(points)) =
                mesh.attribute(Mesh::ATTRIBUTE_POSITION)
            else {
                panic!("torso positions")
            };
            let vertices: Vec<_> = mesh.indices().unwrap().iter().collect();
            let triangles: Vec<_> = vertices
                .as_chunks::<3>()
                .0
                .iter()
                .map(|tri| tri.map(|i| Vec3::from_array(points[i])))
                .collect();

            // Look through the real emitted wrap, orthographic in torso space.
            // Ignore the rear surface and count distinct front intersections.
            let mut checked = 0;
            let mut doubled = 0;
            for x in [-0.103, -0.071, -0.039, 0.008, 0.047, 0.078, 0.110] {
                for y in [0.081, 0.124, 0.162, 0.214, 0.251, 0.289, 0.322, 0.366] {
                    let mut depths: Vec<f32> = triangles
                        .iter()
                        .filter_map(|&[a, b, c]| {
                            let u = (b - a).truncate();
                            let v = (c - a).truncate();
                            let relative = Vec2::new(x, y) - a.truncate();
                            let det = u.perp_dot(v);
                            if det.abs() < 1e-8 {
                                return None;
                            }
                            let a_weight = relative.perp_dot(v) / det;
                            let b_weight = u.perp_dot(relative) / det;
                            if a_weight < 0.0 || b_weight < 0.0 || a_weight + b_weight > 1.0 {
                                return None;
                            }
                            let z = a.z + (b.z - a.z) * a_weight + (c.z - a.z) * b_weight;
                            (z > 0.025).then_some(z)
                        })
                        .collect();
                    depths.sort_unstable_by(f32::total_cmp);
                    depths.dedup_by(|a, b| (*a - *b).abs() < 0.003);
                    checked += usize::from(!depths.is_empty());
                    doubled += usize::from(depths.len() > 1);
                }
            }
            assert!(checked >= 42, "fixture missed the torso: {checked} rays");
            assert_eq!(
                doubled, 0,
                "{woman}: folds blend more than once on {doubled} rays"
            );
        }
    }
}
