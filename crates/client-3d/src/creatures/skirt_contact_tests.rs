//! Exact native short-skirt/tasset pose diagnostics using emitted triangle crossings.
use super::*;
use bevy::mesh::VertexAttributeValues;
use std::time::Duration;
pub(super) fn triangles(world: &World, entity: Entity, inverse: Affine3A) -> Vec<[Vec3; 3]> {
    let meshes = world.resource::<Assets<Mesh>>();
    world
        .get::<Children>(entity)
        .unwrap()
        .iter()
        .flat_map(|child| {
            let Some(handle) = world.get::<Mesh3d>(child) else {
                return Vec::new();
            };
            let mesh = meshes.get(&handle.0).unwrap();
            let Some(VertexAttributeValues::Float32x3(points)) =
                mesh.attribute(Mesh::ATTRIBUTE_POSITION)
            else {
                panic!("rendered points")
            };
            let frame = inverse * world.get::<GlobalTransform>(child).unwrap().affine();
            let indices: Vec<_> = mesh
                .indices()
                .map(|i| i.iter().collect())
                .unwrap_or_else(|| (0..points.len()).collect());
            indices
                .as_chunks::<3>()
                .0
                .iter()
                .map(|tri| {
                    std::array::from_fn(|i| {
                        frame.transform_point3(Vec3::from_array(points[tri[i]]))
                    })
                })
                .collect::<Vec<_>>()
        })
        .collect()
}
// Independent vertical ray oracle, not production collision queries.
fn fixture(chain: bool) -> (World, Entity) {
    let mut equipment = Equipment::default();
    if chain {
        equipment.select("chain-mail").unwrap();
    }
    let look = Look::preview_adjusted(CreatureModel::Human, 22, |v| {
        *v = Variant {
            woman: true,
            build: 0,
            bust: 2,
            figure: 2,
            ..default()
        };
    })
    .composed(Wardrobe::Native, equipment)
    .unwrap();
    spawn_fixture(&look, 22)
}

pub(super) fn spawn_fixture(look: &Look, seed: u64) -> (World, Entity) {
    let (mut world, rig, _, meshes) = rogue_tests::spawn_one(look);
    let root = world
        .get::<ChildOf>(rig.joint(J::Lift).unwrap())
        .unwrap()
        .parent();
    let at = Vec3::new(0.0, -0.5, 0.0);
    let mut anim = Anim::new(seed, at);
    anim.yaw = 0.0;
    anim.target_yaw = Some(0.0);
    *world.get_mut::<Transform>(root).unwrap() = Transform::from_translation(at);
    world.entity_mut(root).insert((rig, anim));
    world.insert_resource(meshes);
    world.insert_resource(Time::<()>::default());
    (world, root)
}

fn edge_hit(a: Vec3, b: Vec3, tri: [Vec3; 3]) -> Option<Vec3> {
    let d = b - a;
    let e1 = tri[1] - tri[0];
    let e2 = tri[2] - tri[0];
    let h = d.cross(e2);
    let det = e1.dot(h);
    if det.abs() < 1e-10 {
        return None;
    }
    let s = a - tri[0];
    let u = s.dot(h) / det;
    let q = s.cross(e1);
    let v = d.dot(q) / det;
    let t = e2.dot(q) / det;
    (u > 1e-5 && v > 1e-5 && u + v < 0.99999 && t > 1e-5 && t < 0.99999).then_some(a + d * t)
}
pub(super) fn crossing(a: [Vec3; 3], b: [Vec3; 3]) -> Option<Vec3> {
    let bounds = |t: [Vec3; 3]| {
        (
            t.into_iter().fold(Vec3::splat(f32::INFINITY), Vec3::min),
            t.into_iter()
                .fold(Vec3::splat(f32::NEG_INFINITY), Vec3::max),
        )
    };
    let (al, ah) = bounds(a);
    let (bl, bh) = bounds(b);
    if ah.cmplt(bl).any() || bh.cmplt(al).any() {
        return None;
    }
    (0..3).find_map(|i| {
        edge_hit(a[i], a[(i + 1) % 3], b).or_else(|| edge_hit(b[i], b[(i + 1) % 3], a))
    })
}
pub(super) fn front_depth(mesh: &[[Vec3; 3]], x: f32, y: f32) -> Option<f32> {
    mesh.iter()
        .filter_map(|&tri| {
            let hit = edge_hit(Vec3::new(x, y, -1.0), Vec3::new(x, y, 1.0), tri)?;
            Some(hit.z)
        })
        .reduce(f32::max)
}

#[derive(Debug, Default)]
struct UpperCoverage {
    // [rest or motion][left or right]
    body: [[usize; 2]; 2],
    cloth: [[usize; 2]; 2],
}

struct SkirtSweep {
    peak: f32,
    worst: (usize, f32, f32),
    sampled_body: usize,
    coverage: UpperCoverage,
}

fn long_skirt_knee_sweep(
    look: &Look,
    seed: u64,
    ticks: &[usize],
    heights: &[i32],
    skirt_layer: usize,
) -> SkirtSweep {
    let (mut world, root) = spawn_fixture(look, seed);
    let mut advance = crate::review_script::animation_schedule();
    let mut velocity = Vec3::ZERO;
    let mut peak = 0.0_f32;
    let mut sampled_body = 0;
    let mut worst = (0, 0.0, 0.0);
    let mut coverage = UpperCoverage::default();
    for tick in 0..=27 {
        world.resource_mut::<Time>().advance_by(if tick == 0 {
            Duration::ZERO
        } else {
            Duration::from_millis(20)
        });
        world.get_mut::<Transform>(root).unwrap().translation += velocity / 50.0;
        advance.run(&mut world);
        match tick {
            2 => velocity = Vec3::Z * 1.15,
            18 => velocity = Vec3::new(0.95, 0.0, 0.3),
            _ => {}
        }
        if !ticks.contains(&tick) {
            continue;
        }
        let rig = world.get::<Rig>(root).unwrap();
        let inverse = world
            .get::<GlobalTransform>(rig.joint(J::Hips).unwrap())
            .unwrap()
            .affine()
            .inverse();
        let body: Vec<_> = [J::LegL, J::LegR, J::ShinL, J::ShinR]
            .into_iter()
            .flat_map(|j| triangles(&world, rig.joint(j).unwrap(), inverse))
            .collect();
        let cloth = triangles(&world, rig.skirt_layers[skirt_layer], inverse);
        assert!(body.len() > 100);
        assert!(cloth.len() > 100);
        // Do not sample the deliberate center split or the boots below
        // the hem. Measure the forward leg against the actual front panel.
        for xi in [-15_i32, -12, -9, 9, 12, 15] {
            for &yi in heights {
                let x = xi as f32 * 0.01 + 0.0003;
                let y = yi as f32 * 0.01 + 0.0004;
                let Some(leg) = front_depth(&body, x, y) else {
                    continue;
                };
                // The upper front of a long skirt is closed on both
                // sides; sample inside its side seam and well above
                // the split. A missing cloth ray is a failure, not a
                // way to reduce the measured penetration.
                let upper = yi >= -13 && xi.abs() <= 12;
                let phase = usize::from(tick > 2);
                let side = usize::from(xi > 0);
                if upper {
                    coverage.body[phase][side] += 1;
                }
                let Some(skirt) = front_depth(&cloth, x, y).filter(|z| *z > 0.0) else {
                    continue; // Lower openings can be authored.
                };
                if upper {
                    coverage.cloth[phase][side] += 1;
                }
                sampled_body += 1;
                if leg - skirt > peak {
                    peak = leg - skirt;
                    worst = (tick, x, y);
                }
            }
        }
    }
    SkirtSweep {
        peak,
        worst,
        sampled_body,
        coverage,
    }
}

#[test]
fn native_medusa_skirt_clears_the_knee_sweep() {
    let mut failures = Vec::new();
    for build in [0, 2] {
        let look = Look::preview_adjusted(CreatureModel::Medusa, 7, |v| {
            v.woman = true;
            v.build = build;
        });
        let SkirtSweep {
            peak,
            worst,
            sampled_body,
            ..
        } = long_skirt_knee_sweep(&look, 7, &[12, 16, 18, 22, 27], &[-38, -33, -28, -23], 0);
        assert!(sampled_body >= 65, "no useful body and cloth samples");
        if peak > 0.045 {
            failures.push(format!(
                "build={build} knee penetration {peak:.3} at {worst:?}"
            ));
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

#[test]
fn courtier_close_skirt_covers_upper_legs_at_rest_and_through_a_step() {
    let mut failures = Vec::new();
    for woman in [false, true] {
        for build in [0, 2] {
            let look = Look::with_choice(
                CreatureModel::Human,
                42,
                Some(Variant {
                    woman,
                    build,
                    ..default()
                }),
            )
            .dressed(Wardrobe::Courtier);
            let SkirtSweep {
                peak,
                worst,
                sampled_body,
                ..
            } = long_skirt_knee_sweep(
                &look,
                42,
                &[0, 2, 12, 16, 18, 22, 27],
                &[-38, -33, -28, -23, -18, -13, -8],
                0,
            );
            assert!(sampled_body >= 80, "exercise rest and walking upper legs");
            if peak > 0.03 {
                failures.push(format!(
                    "Courtier woman={woman} build={build}: leg penetration {peak:.3} at {worst:?}"
                ));
            }
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

#[test]
fn long_front_panels_clear_the_upper_legs_across_clothing_recipes() {
    let mut failures = Vec::new();
    for wardrobe in [
        Wardrobe::Maiden,
        Wardrobe::Sarong,
        Wardrobe::Tavern,
        Wardrobe::Juliet,
        Wardrobe::Pirate,
    ] {
        for woman in [false, true] {
            for build in [0, 1, 2] {
                let look = Look::with_choice(
                    CreatureModel::Human,
                    42,
                    Some(Variant {
                        woman,
                        build,
                        ..default()
                    }),
                )
                .dressed(wardrobe);
                let ticks = &[0, 2, 12, 16, 18, 22, 27];
                // Measure the closed upper panel, not the intentional slit
                // or the exposed leg beyond the shorter hem.
                let heights = &[-18, -13, -8];
                let SkirtSweep {
                    peak,
                    worst,
                    sampled_body,
                    coverage,
                } = long_skirt_knee_sweep(&look, 42, ticks, heights, 0);
                assert!(sampled_body >= 24, "exercise {wardrobe:?} upper front");
                assert!(
                    coverage.body.iter().flatten().all(|hits| *hits > 0),
                    "exercise both sides at rest and in motion: {coverage:?}"
                );
                if coverage.body != coverage.cloth {
                    failures.push(format!(
                        "{wardrobe:?} woman={woman} build={build}: missing upper cloth {coverage:?}"
                    ));
                }
                if peak > 0.03 {
                    failures.push(format!(
                        "{wardrobe:?} woman={woman} build={build}: leg penetration {peak:.3} at {worst:?}"
                    ));
                }
                // A positive control on the full-length split recipe detects
                // the old free-drape penetration without relying on pixels.
                if wardrobe == Wardrobe::Maiden && woman && build == 2 {
                    let mut free = look.clone();
                    free.outfit
                        .as_mut()
                        .unwrap()
                        .skirt
                        .as_mut()
                        .unwrap()
                        .leg_relief = None;
                    free.refresh_clothing_key();
                    let SkirtSweep {
                        peak: old_peak,
                        sampled_body: old_samples,
                        ..
                    } = long_skirt_knee_sweep(&free, 42, ticks, heights, 0);
                    assert!(
                        old_samples >= 24 && old_peak > 0.03,
                        "free drape must reproduce the old intrusion: {old_peak:.3}"
                    );
                }
            }
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

#[test]
fn front_overlay_retains_the_inner_skirts_upper_leg_clearance() {
    let mut failures = Vec::new();
    for wardrobe in [
        Wardrobe::Maiden,
        Wardrobe::Sarong,
        Wardrobe::Tavern,
        Wardrobe::Juliet,
        Wardrobe::Pirate,
    ] {
        for woman in [false, true] {
            let mut equipment = Equipment::default();
            equipment.select("apron").unwrap();
            let look = Look::with_choice(
                CreatureModel::Human,
                42,
                Some(Variant {
                    woman,
                    build: 2,
                    ..default()
                }),
            )
            .dressed(wardrobe)
            .equipped(equipment);
            let SkirtSweep {
                peak,
                worst,
                coverage,
                sampled_body,
            } = long_skirt_knee_sweep(&look, 42, &[0, 2, 12, 16, 18, 22, 27], &[-18, -13, -8], 1);
            assert!(sampled_body >= 24 && coverage.body.iter().flatten().all(|hits| *hits > 0));
            if peak > 0.03 || coverage.body != coverage.cloth {
                failures.push(format!(
                    "{wardrobe:?} woman={woman}: depth={peak:.3} at {worst:?}, {coverage:?}"
                ));
            }
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

#[test]
fn long_relief_skirt_clears_its_independent_tassets_during_a_step() {
    for (model, wardrobe) in [
        (CreatureModel::Human, Wardrobe::Courtier),
        (CreatureModel::Medusa, Wardrobe::Native),
    ] {
        let mut equipment = Equipment::default();
        equipment.select("plate-mail").unwrap();
        let look = Look::with_choice(
            model,
            42,
            Some(Variant {
                woman: true,
                ..default()
            }),
        )
        .dressed(wardrobe)
        .equipped(equipment);
        let (mut world, root) = spawn_fixture(&look, 42);
        let mut advance = crate::review_script::animation_schedule();
        let mut velocity = Vec3::ZERO;
        let mut samples = 0;
        let mut peak = 0.0_f32;
        let mut worst = (0, 0.0, 0.0);
        for tick in 0..=117 {
            world.resource_mut::<Time>().advance_by(if tick == 0 {
                Duration::ZERO
            } else {
                Duration::from_millis(20)
            });
            world.get_mut::<Transform>(root).unwrap().translation += velocity / 50.0;
            advance.run(&mut world);
            match tick {
                2 => velocity = Vec3::Z * 1.15,
                18 => velocity = Vec3::new(0.95, 0.0, 0.3),
                32 => velocity = Vec3::ZERO,
                58 => world
                    .get_mut::<Anim>(root)
                    .unwrap()
                    .preview_death(DeathMotion::Dramatic),
                _ => {}
            }
            if ![0, 8, 12, 16, 22, 27, 48, 117].contains(&tick) {
                continue;
            }
            let rig = world.get::<Rig>(root).unwrap();
            assert!(rig.skirt_layers.len() >= 2);
            let inverse = world
                .get::<GlobalTransform>(rig.joint(J::Hips).unwrap())
                .unwrap()
                .affine()
                .inverse();
            let outside = triangles(&world, rig.skirt_layers[0], inverse);
            let inside = triangles(&world, rig.skirt_layers[1], inverse);
            for xi in [-15, -12, -9, 9, 12, 15] {
                for yi in [-16, -12, -8, -4] {
                    let x = xi as f32 * 0.01 + 0.0003;
                    let y = yi as f32 * 0.01 + 0.0004;
                    if let (Some(outer), Some(inner)) = (
                        front_depth(&outside, x, y).filter(|z| *z > 0.0),
                        front_depth(&inside, x, y).filter(|z| *z > 0.0),
                    ) {
                        samples += 1;
                        if inner - outer > peak {
                            peak = inner - outer;
                            worst = (tick, x, y);
                        }
                    }
                }
            }
        }
        assert!(samples >= 60, "{model:?}: exercise actual overlap");
        assert!(
            peak < 0.015,
            "{model:?}: inner skirt stands through armour {peak:.3} at {worst:?}"
        );
    }
}

/// Compare the actual captured walk/strike poses against an independent rig
/// with the garment solver disabled. A cloth collision test must not freeze
/// another subsystem's historical transform output.
pub(super) fn paired_walk_strike_poses(
    (mut world, root): (World, Entity),
    (mut control, control_root): (World, Entity),
    context: &str,
    mut inspect: impl FnMut(&World, Entity, usize),
) {
    let mut advance = [
        crate::review_script::animation_schedule(),
        crate::review_script::animation_schedule(),
    ];
    let mut refresh = std::array::from_fn::<_, 2, _>(|_| {
        let mut schedule = Schedule::default();
        schedule.add_systems(
            (
                refresh_pose,
                bevy::transform::systems::mark_dirty_trees,
                bevy::transform::systems::sync_simple_transforms,
                bevy::transform::systems::propagate_parent_transforms,
            )
                .chain(),
        );
        schedule
    });
    let mut velocity = Vec3::ZERO;
    let mut resting_leg = None;
    for tick in 0..=53 {
        for (i, (w, actor)) in [(&mut world, root), (&mut control, control_root)]
            .into_iter()
            .enumerate()
        {
            w.resource_mut::<Time>().advance_by(if tick == 0 {
                Duration::ZERO
            } else {
                Duration::from_millis(20)
            });
            if tick > 0 {
                w.get_mut::<Transform>(actor).unwrap().translation += velocity / 50.0;
            }
            advance[i].run(w);
            if tick == 45 {
                w.get_mut::<Anim>(actor).unwrap().act(Move::Strike);
                w.entity_mut(actor).insert(PoseRefresh);
            }
            refresh[i].run(w);
        }
        match tick {
            1 => velocity = Vec3::Z * 0.5,
            21 => velocity = Vec3::ZERO,
            _ => {}
        }
        if ![0, 20, 53].contains(&tick) {
            continue;
        }
        let rig = world.get::<Rig>(root).unwrap();
        let control_rig = control.get::<Rig>(control_root).unwrap();
        let leg = control
            .get::<GlobalTransform>(control_rig.joint(J::LegL).unwrap())
            .unwrap()
            .to_matrix()
            .to_cols_array();
        if tick == 0 {
            resting_leg = Some(leg);
        } else {
            // Inherited hip/leg rotations count as motion too; exclude
            // translation, which our fixture advances even without gait.
            assert!(
                leg[..12]
                    .iter()
                    .zip(&resting_leg.unwrap()[..12])
                    .any(|(a, b)| (a - b).abs() > 0.001),
                "the control must actually change its leg orientation"
            );
        }
        for j in [J::Hips, J::LegL, J::LegR, J::ShinL, J::ShinR] {
            let expected = control
                .get::<GlobalTransform>(control_rig.joint(j).unwrap())
                .unwrap()
                .to_matrix()
                .to_cols_array();
            let matrix = world
                .get::<GlobalTransform>(rig.joint(j).unwrap())
                .unwrap()
                .to_matrix()
                .to_cols_array();
            assert!(
                matrix
                    .iter()
                    .zip(expected)
                    .all(|(a, b)| (*a - b).abs() < 1e-5),
                "native pose parity {context} tick={tick} joint={j:?} actual={matrix:?}"
            );
        }
        inspect(&world, root, tick);
    }
}

#[test]
fn native_short_skirt_and_tassets_do_not_cross_actual_thigh_faces() {
    let mut failures = Vec::new();
    for chain in [false, true] {
        let (world, root) = fixture(chain);
        // Independent live control: identical creature, motion and inputs,
        // but no hip-panel solver. This tests pose ownership without freezing
        // historical animation or engine matrices.
        let (mut control, control_root) = fixture(chain);
        assert!(!world.get::<Rig>(root).unwrap().hip_garments.is_empty());
        let mut control_rig = control.get_mut::<Rig>(control_root).unwrap();
        assert!(!control_rig.hip_garments.is_empty());
        control_rig.hip_garments.clear();
        paired_walk_strike_poses(
            (world, root),
            (control, control_root),
            "short skirt",
            |world, root, tick| {
                let rig = world.get::<Rig>(root).unwrap();
                let inverse = world
                    .get::<GlobalTransform>(rig.joint(J::Hips).unwrap())
                    .unwrap()
                    .affine()
                    .inverse();
                let body: Vec<_> = [J::LegL, J::LegR]
                    .into_iter()
                    .flat_map(|j| triangles(world, rig.joint(j).unwrap(), inverse))
                    .collect();
                assert!(body.len() > 100, "actual emitted thighs");
                let layers = if chain { 2 } else { 1 };
                assert!(rig.skirt_layers.len() >= layers);
                for (layer, &entity) in rig.skirt_layers.iter().take(layers).enumerate() {
                    let cloth = triangles(world, entity, inverse);
                    assert!(cloth.len() > 100, "actual emitted skirt faces");
                    let mut hits = Vec::new();
                    for (i, &face) in cloth.iter().enumerate() {
                        for (j, &support) in body.iter().enumerate() {
                            if let Some(p) = crossing(face, support).filter(|p| p.y < -0.055) {
                                hits.push((i, j, p));
                            }
                        }
                    }
                    println!(
                        "skirt crossings chain={chain} tick={tick} layer={layer} count={} first={:?}",
                        hits.len(),
                        &hits[..hits.len().min(6)]
                    );
                    if !hits.is_empty() {
                        failures.push((chain, tick, layer, hits.len()));
                    }
                }
            },
        );
    }
    assert!(failures.is_empty(),"actual skirt triangles cross actual thigh faces below waistband, not empty authored slits: {failures:?}");
}

#[test]
fn articulated_tassets_clear_emitted_thighs_and_retained_skirt_layers() {
    let mut failures = Vec::new();
    for model in [CreatureModel::Giant, CreatureModel::Human] {
        let mut look = Look::preview_adjusted(model, 42, |body| {
            body.woman = true;
            body.build = 2;
        });
        look.equipment.select("plate-mail").unwrap();
        let (mut world, root) = spawn_fixture(&look, 42);
        let mut advance = crate::review_script::animation_schedule();
        for tick in 0..=38 {
            world.resource_mut::<Time>().advance_by(if tick == 0 {
                Duration::ZERO
            } else {
                Duration::from_millis(20)
            });
            if (1..=24).contains(&tick) {
                world.get_mut::<Transform>(root).unwrap().translation += Vec3::Z * 0.8 / 50.;
            }
            if tick == 26 {
                world.get_mut::<Anim>(root).unwrap().act(Move::Strike);
            }
            advance.run(&mut world);
            if ![0, 13, 38].contains(&tick) {
                continue;
            }
            let rig = world.get::<Rig>(root).unwrap();
            let hips = world
                .get::<GlobalTransform>(rig.joint(J::Hips).unwrap())
                .unwrap()
                .affine()
                .inverse();
            let thighs: Vec<_> = [J::LegL, J::LegR]
                .into_iter()
                .flat_map(|j| triangles(&world, rig.joint(j).unwrap(), hips))
                .collect();
            let layers: Vec<_> = rig
                .skirt_layers
                .iter()
                .map(|&entity| triangles(&world, entity, hips))
                .collect();
            assert!(!layers.is_empty() && thighs.len() > 100 && layers[0].len() > 100);
            let outer = &layers[0];
            let hits = |support: &[[Vec3; 3]]| {
                outer
                    .iter()
                    .flat_map(|&face| {
                        support.iter().filter_map(move |&other| {
                            crossing(face, other).filter(|p| p.y < -0.055)
                        })
                    })
                    .collect::<Vec<_>>()
            };
            let body = hits(&thighs);
            let retained: Vec<_> = layers[1..].iter().flatten().copied().collect();
            let layers_hit = hits(&retained);
            eprintln!("{model:?} tick={tick} layers={} thigh hits={} under hits={} first body={:?} first under={:?}", layers.len(), body.len(), layers_hit.len(), &body[..body.len().min(4)], &layers_hit[..layers_hit.len().min(4)]);
            if !body.is_empty() || !layers_hit.is_empty() {
                failures.push((model, tick, body.len(), layers_hit.len()));
            }
        }
    }
    assert!(failures.is_empty(), "articulated outer tasset crosses the actual plate thighs or retained underlayers: {failures:?}");
}

#[test]
fn paired_gown_lining_clears_sturdy_bare_thighs_at_rest() {
    let mut equipment = Equipment::default();
    equipment.select("cloak").unwrap();
    let look = Look::with_choice(
        CreatureModel::Nymph,
        7,
        Some(Variant {
            woman: true,
            build: 2,
            bust: 4,
            ..default()
        }),
    )
    .dressed(Wardrobe::RoyalPrincess)
    .equipped(equipment);
    let (mut world, rig, _, meshes) = rogue_tests::spawn_one(&look);
    world.insert_resource(meshes);
    let mut update = Schedule::default();
    update.add_systems(
        (
            bevy::transform::systems::mark_dirty_trees,
            bevy::transform::systems::sync_simple_transforms,
            bevy::transform::systems::propagate_parent_transforms,
        )
            .chain(),
    );
    update.run(&mut world);
    let hips = world
        .get::<GlobalTransform>(rig.joint(J::Hips).unwrap())
        .unwrap()
        .affine()
        .inverse();
    assert_eq!(rig.skirt_layers.len(), 2);
    // Only the neutral upper-thigh transition is owned by this fit.
    // Use actual emitted triangles, not the fitter's distance field.
    const LOW: f32 = -0.145;
    const HIGH: f32 = -0.070;
    let in_band =
        |face: &[Vec3; 3]| face.iter().any(|p| p.y >= LOW) && face.iter().any(|p| p.y <= HIGH);
    let lining: Vec<_> = triangles(&world, rig.skirt_layers[1], hips)
        .into_iter()
        .filter(in_band)
        .collect();
    assert!(!lining.is_empty(), "the side wall must be present");
    for leg in [J::LegL, J::LegR] {
        let thigh: Vec<_> = triangles(&world, rig.joint(leg).unwrap(), hips)
            .into_iter()
            .filter(in_band)
            .collect();
        assert!(!thigh.is_empty(), "the upper thigh must be present");
        for &cloth in &lining {
            for &skin in &thigh {
                assert!(
                    crossing(cloth, skin).is_none_or(|p| !(LOW..=HIGH).contains(&p.y)),
                    "resting lining crosses the sculpted thigh {leg:?}"
                );
            }
        }
    }
}

#[test]
fn composed_rogue_garter_clears_the_resting_skirt() {
    // Fresh caches make this single pigment difference a reliable way to
    // identify the accessory inside the shared thigh mesh.
    let compose = |pigment| {
        let mut look = Look::with_choice(
            CreatureModel::Human,
            7,
            Some(Variant {
                woman: true,
                build: 2,
                figure: 1,
                bust: 2,
                ..default()
            }),
        )
        .dressed(Wardrobe::Rogue);
        if let Some(color) = pigment {
            look.outfit
                .as_mut()
                .unwrap()
                .trimmings
                .garter
                .as_mut()
                .unwrap()
                .color = color;
        }
        let (mut world, rig, _, meshes) = rogue_tests::spawn_one(&look);
        let root = world
            .get::<ChildOf>(rig.joint(J::Lift).unwrap())
            .unwrap()
            .parent();
        let at = Vec3::new(0.0, -0.5, 0.0);
        let mut anim = Anim::new(7, at);
        anim.yaw = 0.0;
        anim.target_yaw = Some(0.0);
        *world.get_mut::<Transform>(root).unwrap() = Transform::from_translation(at);
        world.entity_mut(root).insert((rig, anim));
        world.insert_resource(meshes);
        world.insert_resource(Time::<()>::default());
        crate::review_script::animation_schedule().run(&mut world);
        let rig = world.get::<Rig>(root).unwrap();
        assert_eq!(rig.skirt_layers.len(), 1);
        let hip = world
            .get::<GlobalTransform>(rig.joint(J::Hips).unwrap())
            .unwrap()
            .affine()
            .inverse();
        let thigh = rig.joint(J::LegL).unwrap();
        let assets = world.resource::<Assets<Mesh>>();
        let colors: Vec<[[f32; 4]; 3]> = world
            .get::<Children>(thigh)
            .unwrap()
            .iter()
            .flat_map(|child| {
                let Some(handle) = world.get::<Mesh3d>(child) else {
                    return Vec::new();
                };
                let mesh = assets.get(&handle.0).unwrap();
                let Some(VertexAttributeValues::Float32x4(c)) =
                    mesh.attribute(Mesh::ATTRIBUTE_COLOR)
                else {
                    panic!("expected authored thigh colors")
                };
                let indices: Vec<_> = mesh
                    .indices()
                    .map(|i| i.iter().collect())
                    .unwrap_or_else(|| (0..c.len()).collect());
                indices
                    .as_chunks::<3>()
                    .0
                    .iter()
                    .map(|f| [c[f[0]], c[f[1]], c[f[2]]])
                    .collect::<Vec<_>>()
            })
            .collect();
        let leg = triangles(&world, thigh, hip);
        assert_eq!(leg.len(), colors.len());
        (leg, colors, triangles(&world, rig.skirt_layers[0], hip))
    };
    let (leg, colors, skirt) = compose(None);
    let (recolored_leg, recolored_colors, recolored_skirt) =
        compose(Some(Vec3::new(0.13, 0.61, 0.29)));
    assert_eq!(leg, recolored_leg, "pigment must not affect the leg mesh");
    assert_eq!(skirt, recolored_skirt, "pigment must not affect the skirt");
    assert_eq!(colors.len(), recolored_colors.len());
    let garter: Vec<_> = leg
        .into_iter()
        .zip(colors.into_iter().zip(recolored_colors))
        .filter_map(|(face, (a, b))| (a != b).then_some(face))
        .collect();
    assert!(garter.len() > 384, "band and tie must be present");
    let bounds = |face: [Vec3; 3]| {
        (
            face[0].min(face[1]).min(face[2]),
            face[0].max(face[1]).max(face[2]),
        )
    };
    let skirt: Vec<_> = skirt.into_iter().map(|tri| (bounds(tri), tri)).collect();
    for face in garter {
        let (lo, hi) = bounds(face);
        for &((skirt_lo, skirt_hi), panel) in &skirt {
            if lo.cmple(skirt_hi).all() && skirt_lo.cmple(hi).all() {
                assert!(
                    crossing(face, panel).is_none(),
                    "Rogue garter crosses the resting skirt"
                );
            }
        }
    }
}

#[test]
fn quagga_fore_and_hind_hoof_surfaces_clear_at_a_slow_walk() {
    let look = Look::of(CreatureModel::Quagga, 17);
    let (mut world, rig, _, meshes) = rogue_tests::spawn_one(&look);
    let root = world
        .get::<ChildOf>(rig.joint(J::Lift).unwrap())
        .unwrap()
        .parent();
    let mut anim = Anim::new(17, Vec3::ZERO);
    anim.yaw = 0.0;
    anim.target_yaw = Some(0.0);
    world.entity_mut(root).insert((rig, anim));
    world.insert_resource(meshes);
    world.insert_resource(Time::<()>::default());
    let mut frame = crate::review_script::animation_schedule();
    let mut failures = Vec::new();
    for tick in 1..=62 {
        world
            .resource_mut::<Time>()
            .advance_by(Duration::from_millis(20));
        if (5..=55).contains(&tick) {
            world.get_mut::<Transform>(root).unwrap().translation.z += 0.65 / 50.0;
        }
        frame.run(&mut world);
        let rig = world.get::<Rig>(root).unwrap();
        for (front, back) in [(J::HoofFL, J::HoofBL), (J::HoofFR, J::HoofBR)] {
            let fore = triangles(&world, rig.joint(front).unwrap(), Affine3A::IDENTITY);
            let hind = triangles(&world, rig.joint(back).unwrap(), Affine3A::IDENTITY);
            assert!(fore.len() > 8 && hind.len() > 8);
            let contacts = fore
                .iter()
                .flat_map(|&f| hind.iter().filter_map(move |&h| crossing(f, h)))
                .count();
            if contacts > 0 {
                failures.push((tick, front, back, contacts));
            }
        }
    }
    assert!(failures.is_empty(), "same-side hooves cross: {failures:?}");
}

#[test]
fn leprechaun_cutaway_clears_thighs_behind_the_opening() {
    let mut failures = Vec::new();
    for (woman, build) in [(false, 2), (true, 1)] {
        let look = Look::with_choice(
            CreatureModel::Leprechaun,
            42,
            Some(Variant {
                woman,
                build,
                ..default()
            }),
        );
        let (mut world, rig, _, meshes) = rogue_tests::spawn_one(&look);
        let root = world
            .get::<ChildOf>(rig.joint(J::Lift).unwrap())
            .unwrap()
            .parent();
        let at = Vec3::new(0.0, -0.5, 0.0);
        let mut anim = Anim::new(42, at);
        anim.yaw = 0.0;
        anim.target_yaw = Some(0.0);
        *world.get_mut::<Transform>(root).unwrap() = Transform::from_translation(at);
        world.entity_mut(root).insert((rig, anim));
        world.insert_resource(meshes);
        world.insert_resource(Time::<()>::default());
        let mut advance = crate::review_script::animation_schedule();
        let mut refresh = Schedule::default();
        refresh.add_systems(
            (
                refresh_pose,
                bevy::transform::systems::mark_dirty_trees,
                bevy::transform::systems::sync_simple_transforms,
                bevy::transform::systems::propagate_parent_transforms,
            )
                .chain(),
        );
        for tick in 0..=65 {
            world.resource_mut::<Time>().advance_by(if tick == 0 {
                Duration::ZERO
            } else {
                Duration::from_millis(20)
            });
            if (3..=28).contains(&tick) {
                world.get_mut::<Transform>(root).unwrap().translation.z += 0.7 / 50.0;
            }
            advance.run(&mut world);
            if tick == 40 {
                world.get_mut::<Anim>(root).unwrap().act(Move::Heavy);
                world.entity_mut(root).insert(PoseRefresh);
            }
            if ![0, 18, 65].contains(&tick) {
                continue;
            }
            refresh.run(&mut world);
            let rig = world.get::<Rig>(root).unwrap();
            let hip = world
                .get::<GlobalTransform>(rig.joint(J::Hips).unwrap())
                .unwrap()
                .affine()
                .inverse();
            let body: Vec<_> = [J::LegL, J::LegR]
                .into_iter()
                .flat_map(|j| triangles(&world, rig.joint(j).unwrap(), hip))
                .collect();
            assert!(body.len() > 100);
            let skirt = triangles(&world, rig.skirt_layers[0], hip);
            let mut hits = Vec::new();
            for face in skirt {
                for &thigh in &body {
                    if let Some(p) = crossing(face, thigh)
                        .filter(|p| p.y < -0.035 && p.z > 0.0 && p.x.abs() > 0.065)
                    {
                        hits.push(p);
                    }
                }
            }
            if !hits.is_empty() {
                failures.push(format!(
                    "woman={woman} build={build} tick={tick}: {} crossings near {:?}",
                    hits.len(),
                    hits[0]
                ));
            }
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

#[test]
fn wraith_shroud_covers_legs_and_boot_shafts_during_travel() {
    let mut failures = Vec::new();
    for (woman, build, riding) in [false, true].into_iter().flat_map(|woman| {
        [0, 1, 2]
            .into_iter()
            .flat_map(move |build| [false, true].map(|riding| (woman, build, riding)))
    }) {
        let mut look = Look::preview_adjusted(CreatureModel::Wraith, 42, |v| {
            v.woman = woman;
            v.hair = 2;
            v.build = build;
        });
        if riding {
            look.equipment.select("riding-boots").unwrap();
        }
        let (mut world, root) = spawn_fixture(&look, 42);
        let rig = world.get::<Rig>(root).unwrap();
        assert!(
            rig.skirt_layers.len() >= 2,
            "retain the shroud and its torn hem"
        );
        let profiles: Vec<_> = rig
            .hip_garments
            .iter()
            .filter_map(skirt_motion::Panel::leg_relief)
            .collect();
        assert!(profiles.len() >= 2, "both layers retain articulated relief");
        assert!(
            rig.hip_garments
                .iter()
                .filter(|panel| panel.leg_relief().is_some())
                .all(skirt_motion::Panel::has_shin_profiles),
            "both layers use the composed shin profiles"
        );
        let mut advance = crate::review_script::animation_schedule();
        let mut peaks = [0.0_f32; 3];
        let mut samples = [0; 3];
        let mut worst = [(0, 0.0, 0.0); 3];
        for tick in 0..=50 {
            world.resource_mut::<Time>().advance_by(if tick == 0 {
                Duration::ZERO
            } else {
                Duration::from_millis(20)
            });
            if tick > 0 {
                world.get_mut::<Transform>(root).unwrap().translation += Vec3::Z * 0.85 / 50.0;
            }
            advance.run(&mut world);
            if ![0, 8, 10, 12, 14, 16, 18, 20, 25, 32, 38, 45, 50].contains(&tick) {
                continue;
            }
            let rig = world.get::<Rig>(root).unwrap();
            let inverse = world
                .get::<GlobalTransform>(rig.joint(J::Hips).unwrap())
                .unwrap()
                .affine()
                .inverse();
            let body: Vec<_> = [J::LegL, J::LegR, J::ShinL, J::ShinR]
                .into_iter()
                .flat_map(|j| triangles(&world, rig.joint(j).unwrap(), inverse))
                .collect();
            let cloth = triangles(&world, rig.skirt_layers[0], inverse);
            assert!(body.len() > 100 && cloth.len() > 100);
            // Sample all three covered bands, including the upper boot
            // shaft. A tear with no front surface deliberately exposes
            // part of the boot; do not require cloth there.
            for xi in [-16, -13, -10, -7, 7, 10, 13, 16] {
                for yi in [
                    -5, -8, -12, -16, -20, -24, -28, -32, -36, -39, -42, -45, -48, -51, -54, -57,
                    -60, -63, -66, -69, -72,
                ] {
                    let x = xi as f32 * 0.01 + 0.0003;
                    let y = yi as f32 * 0.01 + 0.0004;
                    let Some(leg) = front_depth(&body, x, y) else {
                        continue;
                    };
                    let Some(skirt) = front_depth(&cloth, x, y).filter(|z| *z > 0.0) else {
                        continue;
                    };
                    let band = usize::from(yi < -16) + usize::from(yi < -36);
                    samples[band] += 1;
                    if leg - skirt > peaks[band] {
                        peaks[band] = leg - skirt;
                        worst[band] = (tick, x, y);
                    }
                }
            }
        }
        assert!(samples.iter().all(|&n| n > 50));
        // The original shroud lets the thigh protrude by 0.023–0.033
        // scene units just under the belt. Limit each band independently,
        // without requiring a particular cloth silhouette or pixel match.
        if peaks.iter().any(|&peak| peak > 0.015) {
            failures.push(format!(
                "woman={woman} build={build} riding={riding} peaks={peaks:?} worst={worst:?} samples={samples:?}"
            ));
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

fn closed_shroud_depth(world: &World, root: Entity) -> (f32, (i32, f32, f32), usize) {
    let mut peak = 0.0_f32;
    let mut worst = (0, 0.0, 0.0);
    let mut samples = 0;
    let rig = world.get::<Rig>(root).unwrap();
    let inverse = world
        .get::<GlobalTransform>(rig.joint(J::Hips).unwrap())
        .unwrap()
        .affine()
        .inverse();
    let body: Vec<_> = [J::LegL, J::LegR]
        .into_iter()
        .flat_map(|j| triangles(world, rig.joint(j).unwrap(), inverse))
        .collect();
    let cloth = triangles(world, rig.skirt_layers[0], inverse);
    assert!(body.len() > 100 && cloth.len() > 100);
    // Actual rendered surfaces, from front and oblique side
    // directions. The closed upper skirt is distinct from
    // intentionally ragged holes below the knee.
    for angle in [-90_i32, -45, 0, 45, 90] {
        let rot = Quat::from_rotation_y((angle as f32).to_radians());
        let rotate = |faces: &[[Vec3; 3]]| {
            faces
                .iter()
                .map(|face| face.map(|p| rot * p))
                .collect::<Vec<_>>()
        };
        let body = rotate(&body);
        let cloth = rotate(&cloth);
        for xi in [-18, -15, -12, -9, -6, -3, 3, 6, 9, 12, 15, 18] {
            for yi in [-7, -10, -13, -16, -19, -22, -25, -28, -31] {
                let x = xi as f32 * 0.01 + 0.0003;
                let y = yi as f32 * 0.01 + 0.0004;
                let Some(leg) = front_depth(&body, x, y).filter(|z| *z > 0.) else {
                    continue;
                };
                let Some(skirt) = front_depth(&cloth, x, y).filter(|z| *z > 0.) else {
                    continue;
                };
                samples += 1;
                let protrusion = leg - skirt;
                if protrusion > peak {
                    peak = protrusion;
                    worst = (angle, x, y);
                }
            }
        }
    }
    (peak, worst, samples)
}

#[test]
fn closed_shroud_covers_actual_thighs_during_idle_antics() {
    let mut failures = Vec::new();
    for woman in [false, true] {
        for build in 0..3 {
            for gag in [0, 1] {
                let look = Look::preview_adjusted(CreatureModel::Wraith, 42, |v| {
                    v.woman = woman;
                    v.build = build;
                    v.hair = 2;
                });
                let (mut world, root) = spawn_fixture(&look, 42);
                world.get_mut::<Anim>(root).unwrap().antic = Some(gag);
                let mut advance = crate::review_script::animation_schedule();
                let mut peak = 0.0_f32;
                let mut rest = 0.0_f32;
                let mut worst = (0, 0, 0.0, 0.0);
                let mut samples = 0;
                for tick in 0..=168 {
                    world.resource_mut::<Time>().advance_by(if tick == 0 {
                        Duration::ZERO
                    } else {
                        Duration::from_millis(50)
                    });
                    advance.run(&mut world);
                    if ![10, 24, 29, 34, 50, 80, 110, 146, 153, 160, 168].contains(&tick) {
                        continue;
                    }
                    let (depth, (angle, x, y), count) = closed_shroud_depth(&world, root);
                    samples += count;
                    if tick < 20 {
                        rest = rest.max(depth);
                    } else if depth > peak {
                        peak = depth;
                        worst = (tick, angle, x, y);
                    }
                }
                assert!(samples > 500);
                println!("woman={woman} build={build} gag={gag} rest={rest:.4} peak={peak:.4} worst={worst:?} samples={samples}");
                if peak > 0.015_f32.max(rest + 0.004) {
                    failures.push(format!("woman={woman} build={build} gag={gag}: rest={rest:.4}, peak={peak:.4}, worst={worst:?}"));
                }
            }
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

#[test]
fn closed_shroud_covers_actual_thighs_during_stationary_reactions() {
    let mut failures = Vec::new();
    let mut fixtures = Vec::new();
    for woman in [false, true] {
        for build in 0..3 {
            for dodge in [false, true] {
                fixtures.push((woman, build, dodge, 42));
            }
        }
    }
    // Keep the strongest original witness's appearance but reverse its
    // animation seed, exercising the opposite leading foot.
    fixtures.push((true, 1, true, 17));
    for (woman, build, dodge, seed) in fixtures {
        let look = Look::preview_adjusted(CreatureModel::Wraith, 42, |v| {
            v.woman = woman;
            v.build = build;
            v.hair = 2;
        });
        let (mut world, root) = spawn_fixture(&look, seed);
        let mut advance = crate::review_script::animation_schedule();
        let mut peak = 0.0_f32;
        let mut worst = (0, 0, 0.0, 0.0);
        let mut samples = 0;
        let mut rest = 0.0_f32;
        for tick in 0..=42 {
            world.resource_mut::<Time>().advance_by(if tick == 0 {
                Duration::ZERO
            } else {
                Duration::from_millis(20)
            });
            if tick == 12 {
                let mut anim = world.get_mut::<Anim>(root).unwrap();
                if dodge {
                    anim.miss(0.0);
                } else {
                    anim.hit(0.0);
                }
            }
            advance.run(&mut world);
            let handoff = woman && build == 1 && dodge && (30..=38).contains(&tick);
            if !handoff && ![8, 14, 17, 20, 22, 25, 30, 34, 41].contains(&tick) {
                continue;
            }
            let (depth, (angle, x, y), count) = closed_shroud_depth(&world, root);
            samples += count;
            if tick < 12 {
                rest = rest.max(depth);
            } else if depth > peak {
                peak = depth;
                worst = (tick, angle, x, y);
            }
        }
        assert!(samples > 500);
        println!("woman={woman} build={build} dodge={dodge} seed={seed} rest={rest:.4} peak={peak:.4} worst={worst:?} samples={samples}");
        if peak > 0.015_f32.max(rest + 0.004) {
            failures.push(format!("woman={woman} build={build} dodge={dodge} seed={seed}: rest={rest:.4}, peak={peak:.4}, worst={worst:?}"));
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

#[test]
fn wraith_shin_relief_tracks_current_pose_while_settling_from_stride_or_idle() {
    for moving in [false, true] {
        let look = Look::preview_adjusted(CreatureModel::Wraith, 42, |v| {
            v.woman = true;
            v.hair = 2;
            v.build = 0;
        });
        let (mut world, root) = spawn_fixture(&look, 42);
        let mut advance = crate::review_script::animation_schedule();
        let mut strength = 1.0_f32;
        for tick in 0..=28 {
            world.resource_mut::<Time>().advance_by(if tick == 0 {
                Duration::ZERO
            } else {
                Duration::from_millis(20)
            });
            if moving && (1..15).contains(&tick) {
                world.get_mut::<Transform>(root).unwrap().translation += Vec3::Z * 0.85 / 50.0;
            }
            if tick == 15 {
                world
                    .get_mut::<Anim>(root)
                    .unwrap()
                    .preview_death(DeathMotion::Collapse);
            }
            advance.run(&mut world);
            let rig = world.get::<Rig>(root).unwrap();
            let contact = rig.hip_relief.and_then(|relief| relief.shin);
            if tick == 0 {
                // The held zero-time schedule intentionally publishes no pose.
                assert!(contact.is_none());
            } else if tick < 15 {
                assert_eq!(contact.expect("live cloth contact").strength, 1.0);
            } else if let Some(shin) = contact {
                assert!(
                    shin.strength < strength,
                    "contact decay must advance each pose"
                );
                strength = shin.strength;
                let hip = world
                    .get::<GlobalTransform>(rig.joint(J::Hips).unwrap())
                    .unwrap()
                    .affine();
                for (frame, joint) in shin.frames.into_iter().zip([J::ShinL, J::ShinR]) {
                    let actual = world
                        .get::<GlobalTransform>(rig.joint(joint).unwrap())
                        .unwrap()
                        .affine()
                        .inverse()
                        * hip;
                    for p in [Vec3::ZERO, Vec3::X, Vec3::Y, Vec3::Z] {
                        assert!(
                            frame
                                .transform_point3(p)
                                .distance(actual.transform_point3(p))
                                < 1e-4,
                            "moving={moving} tick={tick} contact must track the actual posed shin"
                        );
                    }
                }
            } else {
                assert!(tick > 15, "idle and stride retain a brief settling contact");
                strength = 0.0;
            }
        }
        assert_eq!(
            strength, 0.0,
            "contact fully settles rather than retaining a ghost pose"
        );
    }
}

#[test]
fn armored_long_medusa_skirt_clears_the_actual_knee_cop_through_a_turn() {
    for build in 0..3 {
        let native = Look::preview_adjusted(CreatureModel::Medusa, 7, |v| {
            v.woman = true;
            v.build = build;
        });
        for plate in [false, true] {
            let mut look = native.clone();
            if plate {
                look.equipment.select("plate-mail").unwrap();
            }
            let sweep = long_skirt_knee_sweep(
                &look,
                7,
                &[0, 2, 12, 16, 18, 22, 27],
                &[-38, -33, -28, -23, -18, -13, -8],
                usize::from(plate),
            );
            assert!(
                sweep.sampled_body >= 250,
                "real front mesh overlap sample coverage"
            );
            assert!(
                sweep.peak <= if plate { 0.008 } else { 0.001 },
                "build={build} plate={plate}: penetration {:.4} at {:?}",
                sweep.peak,
                sweep.worst
            );
            for phase in 0..2 {
                for side in 0..2 {
                    assert!(sweep.coverage.body[phase][side] > 0);
                    assert_eq!(
                        sweep.coverage.cloth[phase][side], sweep.coverage.body[phase][side],
                        "upper closed skirt panel must not vanish"
                    );
                }
            }
        }
    }
}

#[test]
fn leather_armor_apron_clears_retained_skirt_faces() {
    let mut failures = Vec::new();
    for (model, seed, build) in [
        (CreatureModel::DarkElf, 42, 1),
        (CreatureModel::Nymph, 17, 0),
        (CreatureModel::Hobgoblin, 42, 2),
    ] {
        let mut look = Look::preview_adjusted(model, seed, |body| {
            body.woman = true;
            body.build = build;
        });
        for item in ["leather", "hooded-cloak", "riding-boots"] {
            look.equipment.select(item).unwrap();
        }
        let (mut world, root) = spawn_fixture(&look, seed);
        let mut advance = crate::review_script::animation_schedule();
        for tick in 0..=38 {
            world.resource_mut::<Time>().advance_by(if tick == 0 {
                Duration::ZERO
            } else {
                Duration::from_millis(20)
            });
            if (1..=24).contains(&tick) {
                world.get_mut::<Transform>(root).unwrap().translation += Vec3::Z * 0.8 / 50.;
            }
            if tick == 26 {
                world.get_mut::<Anim>(root).unwrap().act(Move::Strike);
            }
            advance.run(&mut world);
            if ![0, 13, 38].contains(&tick) {
                continue;
            }
            let rig = world.get::<Rig>(root).unwrap();
            let hips = world
                .get::<GlobalTransform>(rig.joint(J::Hips).unwrap())
                .unwrap()
                .affine()
                .inverse();
            let layers: Vec<_> = rig
                .skirt_layers
                .iter()
                .map(|&entity| triangles(&world, entity, hips))
                .collect();
            assert!(layers.len() >= 2 && layers[0].len() > 100);
            let under: Vec<_> = layers[1..].iter().flatten().copied().collect();
            let hits: Vec<_> = layers[0]
                .iter()
                .flat_map(|&face| under.iter().filter_map(move |&other| crossing(face, other)))
                .collect();
            let free_hits: Vec<_> = hits.iter().filter(|p| p.y < -0.055).collect();
            eprintln!(
                "{model:?} tick={tick} layers={} crossings={} free={} sample={:?}",
                layers.len(),
                hits.len(),
                free_hits.len(),
                &hits[..hits.len().min(8)]
            );
            if !free_hits.is_empty() {
                failures.push((model, tick, free_hits.len()));
            }
        }
    }
    assert!(
        failures.is_empty(),
        "leather armor aprons cross retained skirt faces below the waistband: {failures:?}"
    );
}

#[test]
fn fitted_skirt_keeps_thigh_clearance_when_strike_interrupts_travel() {
    let mut failures = Vec::new();
    for (build, moving, action) in [
        (0, true, Move::Strike),
        (1, true, Move::Strike),
        (2, true, Move::Strike),
        (1, false, Move::Strike),
        (1, false, Move::Gaze),
    ] {
        let look = Look::preview_adjusted(CreatureModel::Medusa, 7, |v| {
            v.woman = true;
            v.build = build;
        });
        let (mut world, root) = spawn_fixture(&look, 7);
        let mut advance = crate::review_script::animation_schedule();
        let mut peak = 0.0_f32;
        let mut worst = (0, 0.0, 0.0);
        let mut samples = 0;
        for tick in 0..=34 {
            world.resource_mut::<Time>().advance_by(if tick == 0 {
                Duration::ZERO
            } else {
                Duration::from_millis(20)
            });
            if moving && (1..16).contains(&tick) {
                world.get_mut::<Transform>(root).unwrap().translation += Vec3::Z * 0.6 / 50.;
            }
            if tick == 18 {
                world.get_mut::<Anim>(root).unwrap().act(action);
            }
            advance.run(&mut world);
            if ![0, 10, 18, 22, 26, 28, 30, 32, 34].contains(&tick) {
                continue;
            }
            let rig = world.get::<Rig>(root).unwrap();
            let inverse = world
                .get::<GlobalTransform>(rig.joint(J::Hips).unwrap())
                .unwrap()
                .affine()
                .inverse();
            let body: Vec<_> = [J::LegL, J::LegR, J::ShinL, J::ShinR]
                .into_iter()
                .flat_map(|j| triangles(&world, rig.joint(j).unwrap(), inverse))
                .collect();
            let cloth = triangles(&world, rig.skirt_layers[0], inverse);
            assert!(body.len() > 100 && cloth.len() > 100);
            let mut pose_peak = 0.0_f32;
            for xi in [-15_i32, -12, -9, -6, 6, 9, 12, 15] {
                for yi in [-38, -35, -32, -29, -26, -23, -20, -17, -14, -11, -8] {
                    let x = xi as f32 * 0.01 + 0.0003;
                    let y = yi as f32 * 0.01 + 0.0004;
                    let Some(leg) = front_depth(&body, x, y) else {
                        continue;
                    };
                    let Some(skirt) = front_depth(&cloth, x, y).filter(|z| *z > 0.0) else {
                        continue;
                    };
                    samples += 1;
                    pose_peak = pose_peak.max(leg - skirt);
                    if leg - skirt > peak {
                        peak = leg - skirt;
                        worst = (tick, x, y);
                    }
                }
            }
            let pressure = rig.hip_relief.map(|relief| relief.knee);
            eprintln!(
                "build={build} moving={moving} action={action:?} tick={tick} net penetration={pose_peak:.4} pressure={pressure:?}"
            );
        }
        assert!(samples >= 200, "exercise the actual covered thigh and knee");
        if peak > 0.015 {
            failures.push(format!("build={build} moving={moving} action={action:?}: penetration {peak:.4} at {worst:?}"));
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

#[test]
fn closed_armored_skirt_clears_covered_thigh_during_strike() {
    let mut failures = Vec::new();
    for (model, wardrobe) in [
        (CreatureModel::Sentinel, Wardrobe::Native),
        (CreatureModel::Human, Wardrobe::Knight),
    ] {
        for (woman, build, moving) in [
            (true, 0, true),
            (true, 1, true),
            (true, 2, true),
            (true, 1, false),
            (false, 1, true),
        ] {
            let look = Look::preview_adjusted(model, 42, |v| {
                v.woman = woman;
                v.build = build;
            })
            .dressed(wardrobe);
            let (mut world, root) = spawn_fixture(&look, 42);
            let mut advance = crate::review_script::animation_schedule();
            for tick in 0..=34 {
                world.resource_mut::<Time>().advance_by(if tick == 0 {
                    Duration::ZERO
                } else {
                    Duration::from_millis(20)
                });
                if moving && (1..16).contains(&tick) {
                    world.get_mut::<Transform>(root).unwrap().translation += Vec3::Z * 0.6 / 50.;
                }
                if tick == 18 {
                    world.get_mut::<Anim>(root).unwrap().act(Move::Strike);
                }
                advance.run(&mut world);
                if ![0, 10, 18, 22, 26, 28, 30, 32, 34].contains(&tick) {
                    continue;
                }
                let rig = world.get::<Rig>(root).unwrap();
                let inverse = world
                    .get::<GlobalTransform>(rig.joint(J::Hips).unwrap())
                    .unwrap()
                    .affine()
                    .inverse();
                let body: Vec<_> = [J::LegL, J::LegR]
                    .into_iter()
                    .flat_map(|j| triangles(&world, rig.joint(j).unwrap(), inverse))
                    .collect();
                let cloth = triangles(&world, rig.skirt_layers[0], inverse);
                assert!(body.len() > 100 && cloth.len() > 100);
                // Actual triangle crossings distinguish a pierced garment from
                // a ray hitting only its back after the free hem swings aside.
                let hits: Vec<_> = cloth
                    .iter()
                    .flat_map(|&face| {
                        body.iter()
                            .filter_map(move |&support| crossing(face, support))
                    })
                    .filter(|p| p.y < -0.035 && p.z > 0.0)
                    .collect();
                eprintln!("{model:?} woman={woman} build={build} moving={moving} tick={tick} crossings={} examples={:?}", hits.len(), &hits[..hits.len().min(5)]);
                if !hits.is_empty() {
                    failures.push(format!("{model:?} woman={woman} build={build} moving={moving} tick={tick}: {} crossings at {:?}", hits.len(), hits[0]));
                }
            }
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

#[test]
fn short_apron_inner_skirts_keep_actual_thigh_clearance() {
    let mut failures = Vec::new();
    // A closed native tunic has a real lower surface, not an intentional
    // thigh opening. Equip the apron independently over the same tunic.
    for model in [CreatureModel::Vampire, CreatureModel::Human] {
        for build in 0..3 {
            for apron in [false, true] {
                let mut look = Look::preview_adjusted(model, 42, |v| {
                    v.woman = false;
                    v.build = build;
                });
                if apron {
                    look.equipment.select("apron").unwrap();
                }
                let SkirtSweep {
                    peak,
                    worst,
                    sampled_body,
                    coverage,
                } = long_skirt_knee_sweep(
                    &look,
                    42,
                    &[0, 2, 12, 16, 18, 22, 27],
                    &[-18, -13, -8],
                    usize::from(apron),
                );
                assert!(
                    sampled_body >= 24 && coverage.body.iter().flatten().all(|hits| *hits > 0),
                    "{model:?}/{build}/{apron}: exercise actual upper legs on both sides"
                );
                eprintln!("{model:?}/{build}/{apron} peak={peak:.4} {worst:?} samples={sampled_body} {coverage:?}");
                // The Human tunic has a shorter, intentionally mobile hem;
                // an absent low ray is not necessarily an intersection.
                let closed = model == CreatureModel::Vampire;
                if peak > 0.03 || (closed && coverage.body != coverage.cloth) {
                    failures.push(format!(
                        "{model:?}/{build}/{apron}: penetration={peak:.4} {worst:?} {coverage:?}"
                    ));
                }
            }
        }
    }
    assert!(
        failures.is_empty(),
        "closed inner skirts must cover actual upper thighs: {failures:?}"
    );
}

#[test]
fn short_tunic_upper_thigh_contact_during_walk() {
    let mut failures = Vec::new();
    let cases = [CreatureModel::Vampire, CreatureModel::Human]
        .into_iter()
        .flat_map(|model| (0..3).map(move |build| (model, build, false)))
        .chain([
            (CreatureModel::Vampire, 1, true),
            (CreatureModel::Human, 2, true),
        ]);
    for (model, build, apron) in cases {
        let mut look = Look::preview_adjusted(model, 42, |v| {
            v.woman = false;
            v.build = build;
            v.bust = 1;
            v.figure = 1;
            v.pattern = 1;
        });
        if apron {
            look.equipment.select("apron").unwrap();
        }
        let (mut world, root) = spawn_fixture(&look, 42);
        let mut advance = crate::review_script::animation_schedule();
        for tick in 0..=16 {
            world.resource_mut::<Time>().advance_by(if tick == 0 {
                Duration::ZERO
            } else {
                Duration::from_millis(50)
            });
            if tick >= 5 {
                world.get_mut::<Transform>(root).unwrap().translation += Vec3::Z * 0.6 / 20.0;
            }
            advance.run(&mut world);
            if ![2, 6, 8, 10, 12, 14, 16].contains(&tick) {
                continue;
            }
            let rig = world.get::<Rig>(root).unwrap();
            let hips = rig.joint(J::Hips).unwrap();
            let inverse = world
                .get::<GlobalTransform>(hips)
                .unwrap()
                .affine()
                .inverse();
            let body: Vec<_> = [J::LegL, J::LegR]
                .into_iter()
                .flat_map(|j| triangles(&world, rig.joint(j).unwrap(), inverse))
                .collect();
            let cloth = triangles(&world, rig.skirt_layers[usize::from(apron)], inverse);
            assert!(body.len() > 100 && cloth.len() > 100);
            let mut peak = 0.0_f32;
            let mut worst = Vec3::ZERO;
            let mut samples = 0;
            // Sample above the free hem, towards the hip joint where
            // the thigh starts rotating beneath the pinned upper ring.
            for xi in (-17_i32..=17).filter(|x| x.abs() >= 5) {
                for yi in -10..=3 {
                    let (x, y) = (xi as f32 * 0.01 + 0.0003, yi as f32 * 0.01 + 0.0004);
                    let Some(leg) = front_depth(&body, x, y) else {
                        continue;
                    };
                    let Some(skirt) = front_depth(&cloth, x, y).filter(|z| *z > 0.0) else {
                        continue;
                    };
                    samples += 1;
                    if leg - skirt > peak {
                        peak = leg - skirt;
                        worst = Vec3::new(x, y, leg);
                    }
                }
            }
            eprintln!("{model:?}/{build}/{apron} t={tick}: {samples} peak={peak:.4} at {worst:?}");
            assert!(samples >= 200, "exercise actual covered upper thighs");
            if apron {
                assert_eq!(
                    rig.aprons[0].rejected(),
                    0,
                    "outer apron contact must remain satisfiable"
                );
                // Same upper-band pose, actual retained skirt and outer
                // apron back faces (rather than the trouser envelope).
                let outer = triangles(&world, rig.aprons[0].entity, inverse);
                let mut overlap = 0;
                let mut outer_gap = f32::INFINITY;
                for xi in -8..=8 {
                    for yi in -10..=3 {
                        let (x, y) = (xi as f32 * 0.01 + 0.0003, yi as f32 * 0.01 + 0.0004);
                        let Some(inner) = front_depth(&cloth, x, y).filter(|z| *z > 0.0) else {
                            continue;
                        };
                        let Some(back) = outer
                            .iter()
                            .filter_map(|&tri| {
                                edge_hit(Vec3::new(x, y, -1.0), Vec3::new(x, y, 1.0), tri)
                                    .map(|p| p.z)
                            })
                            .reduce(f32::min)
                        else {
                            continue;
                        };
                        outer_gap = outer_gap.min(back - inner);
                        overlap += 1;
                    }
                }
                assert!(
                    overlap >= 24 && outer_gap >= -0.003,
                    "{model:?}/{build} tick={tick}: outer apron gap={outer_gap} overlaps={overlap}"
                );
            }
            if peak > 0.012 {
                failures.push(format!(
                    "{model:?}/{build}/{apron} tick={tick}: {peak:.4} at {worst:?}"
                ));
            }
        }
    }
    assert!(
        failures.is_empty(),
        "upper tunic thigh penetration: {failures:?}"
    );
}

/// The long fitted skirt must follow actual lateral leg displacement, not
/// just a straight-ahead walk. A fast 90-degree restart is also a normal
/// gameplay move, independently of whether an attack preceded the stop.
#[test]
fn fitted_long_skirts_clear_actual_legs_during_turning_restart() {
    let mut failures = Vec::new();
    let ordinary = [Wardrobe::Maiden, Wardrobe::Tavern, Wardrobe::Juliet]
        .into_iter()
        .flat_map(|wardrobe| (0..3).map(move |build| (wardrobe, build, false, 1.0)));
    let recovery = (0..3).flat_map(|build| {
        [-1.0, 1.0].map(move |direction| (Wardrobe::Maiden, build, true, direction))
    });
    for (wardrobe, build, attack, direction) in ordinary.chain(recovery) {
        for with_apron in [false, true] {
            let mut equipment = Equipment::default();
            if with_apron {
                equipment.select("apron").unwrap();
            }
            let look = Look::preview_adjusted(CreatureModel::Human, 42, |variant| {
                variant.woman = true;
                variant.build = build;
                variant.hair = 2;
                variant.bust = 1;
                variant.figure = 1;
                variant.pattern = 1;
            })
            .dressed(wardrobe)
            .equipped(equipment);
            let (mut world, root) = spawn_fixture(&look, 42);
            let mut advance = crate::review_script::animation_schedule();
            let mut peak = 0.0_f32;
            let mut worst = (0, 0.0, 0.0);
            let mut samples = 0;
            for tick in 0..=90 {
                let dt = Duration::from_secs_f64(1.0 / 60.0);
                world.resource_mut::<Time>().advance_by(if tick == 0 {
                    Duration::ZERO
                } else {
                    dt
                });
                let velocity = match tick {
                    2..=37 => Vec3::Z * 1.45,
                    72.. => Vec3::X * (1.45 * direction),
                    _ => Vec3::ZERO,
                };
                world.get_mut::<Transform>(root).unwrap().translation +=
                    velocity * dt.as_secs_f32();
                if attack && tick == 45 {
                    world.get_mut::<Anim>(root).unwrap().act(Move::Strike);
                }
                advance.run(&mut world);
                if !(74..=90).contains(&tick) || tick % 2 != 0 {
                    continue;
                }
                let rig = world.get::<Rig>(root).unwrap();
                let inverse = world
                    .get::<GlobalTransform>(rig.joint(J::Hips).unwrap())
                    .unwrap()
                    .affine()
                    .inverse();
                let body: Vec<_> = [J::LegL, J::LegR, J::ShinL, J::ShinR]
                    .into_iter()
                    .flat_map(|j| triangles(&world, rig.joint(j).unwrap(), inverse))
                    .collect();
                let layer = usize::from(with_apron);
                assert!(rig.skirt_layers.len() > layer);
                let cloth = triangles(&world, rig.skirt_layers[layer], inverse);
                assert!(body.len() > 100 && cloth.len() > 100);
                // Ray casting is independent of the authored relief solver.
                // Scan the closed side/front shoulder of each leg; skip
                // the central lower split and the free hem where fabric is
                // not intended to enclose the foot.
                for degrees in [-85_i32, -70, -55, -40, -25, 25, 40, 55, 70, 85] {
                    let angle = (degrees as f32).to_radians();
                    let direction = Vec3::new(angle.sin(), 0.0, angle.cos());
                    for row in -40_i32..=-4 {
                        let y = row as f32 * 0.01 + 0.0007;
                        let at = Vec3::Y * y;
                        let max_depth = |mesh: &[[Vec3; 3]]| {
                            mesh.iter()
                                .filter_map(|&tri| {
                                    let hit = edge_hit(at, at + direction, tri)?;
                                    Some((hit - at).dot(direction))
                                })
                                .reduce(f32::max)
                        };
                        if let (Some(leg), Some(skirt)) = (max_depth(&body), max_depth(&cloth)) {
                            samples += 1;
                            if leg - skirt > peak {
                                peak = leg - skirt;
                                worst = (tick, degrees as f32, y);
                            }
                        }
                    }
                }
            }
            println!("{wardrobe:?}/{build}/{with_apron}/attack={attack}/direction={direction}: {samples} samples, peak={peak:.3} at {worst:?}");
            assert!(samples > 100, "must witness actual covered body");
            if peak > 0.03 {
                failures.push(format!("{wardrobe:?}/{build}/{with_apron}/attack={attack}/direction={direction}: {peak:.3} at {worst:?}"));
            }
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

/// Check the covered upper skirt on every affected cut, including the
/// rear seam. This samples the real mesh, not the pressure approximation.
#[test]
fn surrounding_skirt_upper_band_clears_actual_legs_during_turning() {
    let mut failures = Vec::new();
    for (model, wardrobe, build) in [
        (CreatureModel::Human, Wardrobe::Maiden),
        (CreatureModel::Human, Wardrobe::Sarong),
        (CreatureModel::Human, Wardrobe::Pirate),
        (CreatureModel::Vampire, Wardrobe::Native),
        (CreatureModel::Human, Wardrobe::SylvanDuelist),
        (CreatureModel::Human, Wardrobe::Tavern),
        (CreatureModel::Human, Wardrobe::Juliet),
    ]
    .into_iter()
    .flat_map(|(model, wardrobe)| (0..3).map(move |build| (model, wardrobe, build)))
    {
        for apron in [false, true] {
            let mut look = Look::preview_adjusted(model, 42, |v| {
                v.woman = true;
                v.build = build;
                v.hair = 2;
                v.bust = 1;
                v.figure = 1;
                v.pattern = 1;
            })
            .dressed(wardrobe);
            if apron {
                look.equipment.select("apron").unwrap();
            }
            let (mut world, root) = spawn_fixture(&look, 42);
            let mut advance = crate::review_script::animation_schedule();
            let mut best = (0.0_f32, 0, 0, 0_i32);
            let mut count = 0;
            let mut missing = 0;
            for tick in 0..=90 {
                let dt = Duration::from_secs_f64(1.0 / 60.0);
                world.resource_mut::<Time>().advance_by(if tick == 0 {
                    Duration::ZERO
                } else {
                    dt
                });
                let velocity = match tick {
                    2..=37 => Vec3::Z * 1.45,
                    72.. => Vec3::X * 1.45,
                    _ => Vec3::ZERO,
                };
                world.get_mut::<Transform>(root).unwrap().translation +=
                    velocity * dt.as_secs_f32();
                if tick == 45 {
                    world.get_mut::<Anim>(root).unwrap().act(Move::Strike);
                }
                advance.run(&mut world);
                if ![0, 70, 76, 78, 81, 84, 88, 90].contains(&tick) {
                    continue;
                }
                let rig = world.get::<Rig>(root).unwrap();
                let inverse = world
                    .get::<GlobalTransform>(rig.joint(J::Hips).unwrap())
                    .unwrap()
                    .affine()
                    .inverse();
                let body: Vec<_> = [J::LegL, J::LegR]
                    .into_iter()
                    .flat_map(|j| triangles(&world, rig.joint(j).unwrap(), inverse))
                    .collect();
                let cloth = triangles(&world, rig.skirt_layers[usize::from(apron)], inverse);
                assert!(body.len() > 100 && cloth.len() > 100);
                // Avoid front cut edges and deliberately open lower hems.
                // At these upper-band heights all recipes retain material.
                for degrees in (15..360).step_by(15).filter(|d| *d < 345) {
                    let angle = (degrees as f32).to_radians();
                    let direction = Vec3::new(angle.sin(), 0.0, angle.cos());
                    for row in -10_i32..=-3 {
                        let y = row as f32 * 0.01 + 0.0007;
                        let origin = Vec3::Y * y;
                        let extent = |mesh: &[[Vec3; 3]]| {
                            mesh.iter()
                                .filter_map(|&tri| edge_hit(origin, origin + direction, tri))
                                .map(|p| (p - origin).dot(direction))
                                .reduce(f32::max)
                        };
                        if let Some(leg) = extent(&body) {
                            if let Some(skirt) = extent(&cloth) {
                                count += 1;
                                if leg - skirt > best.0 {
                                    best = (leg - skirt, tick, degrees, row);
                                }
                            } else {
                                missing += 1;
                            }
                        }
                    }
                }
            }
            eprintln!("{model:?}/{wardrobe:?}/{build}/apron={apron}: covered={count}, missing={missing}, peak={best:?}");
            assert!(count > 600, "must witness closed upper-band geometry");
            assert!(missing * 5 < count, "covered band must not disappear");
            // First diagnose missing rays for actual authoring, not assume
            // they are holes. Report only rays where the actual cloth lies
            // behind the posed body.
            if best.0 > 0.012 {
                failures.push((model, wardrobe, build, apron, best));
            }
        }
    }
    assert!(failures.is_empty(), "upper-band breakthrough: {failures:?}");
}
