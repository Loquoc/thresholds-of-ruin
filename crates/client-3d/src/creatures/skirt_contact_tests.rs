//! Exact native short-skirt/tasset pose diagnostics using emitted triangle crossings.
use super::*;
use bevy::mesh::VertexAttributeValues;
use std::time::Duration;
fn triangles(world: &World, entity: Entity, inverse: Affine3A) -> Vec<[Vec3; 3]> {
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

fn spawn_fixture(look: &Look, seed: u64) -> (World, Entity) {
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
fn crossing(a: [Vec3; 3], b: [Vec3; 3]) -> Option<Vec3> {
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
fn front_depth(mesh: &[[Vec3; 3]], x: f32, y: f32) -> Option<f32> {
    mesh.iter()
        .filter_map(|&tri| {
            let hit = edge_hit(Vec3::new(x, y, -1.0), Vec3::new(x, y, 1.0), tri)?;
            Some(hit.z)
        })
        .reduce(f32::max)
}

#[test]
fn native_medusa_skirt_clears_the_knee_sweep() {
    let mut failures = Vec::new();
    for build in [0, 2] {
        let look = Look::preview_adjusted(CreatureModel::Medusa, 7, |v| {
            v.woman = true;
            v.build = build;
        });
        let (mut world, root) = spawn_fixture(&look, 7);
        let mut advance = crate::review_script::animation_schedule();
        let mut velocity = Vec3::ZERO;
        let mut peak = 0.0_f32;
        let mut sampled_body = 0;
        let mut worst = (0, 0.0, 0.0);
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
            if ![12, 16, 18, 22, 27].contains(&tick) {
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
            assert!(body.len() > 100);
            assert!(cloth.len() > 100);
            // Do not sample the deliberate center split or the boots below
            // the hem. Measure the forward leg against the actual front panel.
            for xi in [-15, -12, -9, 9, 12, 15] {
                for yi in [-38, -33, -28, -23] {
                    let x = xi as f32 * 0.01 + 0.0003;
                    let y = yi as f32 * 0.01 + 0.0004;
                    let Some(leg) = front_depth(&body, x, y) else {
                        continue;
                    };
                    let Some(skirt) = front_depth(&cloth, x, y).filter(|z| *z > 0.0) else {
                        continue; // Some opening is authored at the seam.
                    };
                    sampled_body += 1;
                    if leg - skirt > peak {
                        peak = leg - skirt;
                        worst = (tick, x, y);
                    }
                }
            }
        }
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
fn native_short_skirt_and_tassets_do_not_cross_actual_thigh_faces() {
    let mut failures = Vec::new();
    for chain in [false, true] {
        let (mut world, root) = fixture(chain);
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
        let mut velocity = Vec3::ZERO;
        for tick in 0..=53 {
            world.resource_mut::<Time>().advance_by(if tick == 0 {
                Duration::ZERO
            } else {
                Duration::from_millis(20)
            });
            if tick > 0 {
                world.get_mut::<Transform>(root).unwrap().translation += velocity / 50.0;
            }
            advance.run(&mut world);
            match tick {
                1 => velocity = Vec3::Z * 0.5,
                21 => velocity = Vec3::ZERO,
                45 => {
                    world.get_mut::<Anim>(root).unwrap().act(Move::Strike);
                    world.entity_mut(root).insert(PoseRefresh);
                }
                _ => {}
            }
            refresh.run(&mut world);
            let Some(pose_index) = [0, 20, 53].iter().position(|&t| t == tick) else {
                continue;
            };
            let rig = world.get::<Rig>(root).unwrap();
            for (j, expected) in [J::Hips, J::LegL, J::LegR]
                .into_iter()
                .zip(EXPECTED[usize::from(chain)][pose_index])
            {
                let matrix = world
                    .get::<GlobalTransform>(rig.joint(j).unwrap())
                    .unwrap()
                    .to_matrix()
                    .to_cols_array();
                assert!(
                    matrix
                        .iter()
                        .zip(expected)
                        .all(|(a, b)| (*a - f32::from_bits(b)).abs() < 1e-5),
                    "native pose parity chain={chain} tick={tick} joint={j:?} actual={matrix:?}"
                );
            }
            let inverse = world
                .get::<GlobalTransform>(rig.joint(J::Hips).unwrap())
                .unwrap()
                .affine()
                .inverse();
            let body: Vec<_> = [J::LegL, J::LegR]
                .into_iter()
                .flat_map(|j| triangles(&world, rig.joint(j).unwrap(), inverse))
                .collect();
            assert!(body.len() > 100, "actual emitted thighs");
            let layers = if chain { 2 } else { 1 };
            assert!(rig.skirt_layers.len() >= layers);
            for (layer, &entity) in rig.skirt_layers.iter().take(layers).enumerate() {
                let cloth = triangles(&world, entity, inverse);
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
        }
    }
    assert!(failures.is_empty(),"actual skirt triangles cross actual thigh faces below waistband, not empty authored slits: {failures:?}");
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

// Exact captured matrices from armor-join-audit/{plain,chain-only} at0/20/53.
const EXPECTED: [[[[u32; 16]; 3]; 3]; 2] = [
    [
        [
            [
                1060197192, 0, 0, 0, 0, 1060197192, 0, 0, 0, 0, 1060197192, 0, 0, 1042404880, 0,
                1065353216,
            ],
            [
                1060197192, 0, 0, 0, 0, 1060197192, 0, 0, 0, 0, 1060197192, 0, 1032604474,
                1041475185, 0, 1065353216,
            ],
            [
                1060197192, 0, 0, 0, 0, 1060197192, 0, 0, 0, 0, 1060197192, 0, 3180088122,
                1041475185, 0, 1065353216,
            ],
        ],
        [
            [
                1060194748, 3142570258, 3160597572, 0, 998435183, 1060176158, 1026152121, 0,
                1012883190, 3173654869, 1060174025, 0, 0, 1038088640, 1044549469, 1065353216,
            ],
            [
                1060194250, 1006589755, 3160222979, 0, 3153968586, 1060196386, 992536976, 0,
                1012769457, 3139369648, 1060194904, 0, 1032591817, 1036190524, 1044401908,
                1065353216,
            ],
            [
                1060194749, 3145736802, 3160390344, 0, 3146113136, 1058356008, 3200224740, 0,
                1012851501, 1052741154, 1058353565, 0, 3180096913, 1036274706, 1044585725,
                1065353216,
            ],
        ],
        [
            [
                1060193979, 1015377373, 0, 0, 3162845286, 1060173072, 1026171219, 0, 981468128,
                3173651783, 1060176280, 0, 997726192, 1041971488, 1043108711, 1065353216,
            ],
            [
                1060196573, 1004834765, 986414195, 0, 3149923361, 1059322667, 3196514475, 0,
                3146121754, 1049029914, 1059323085, 0, 1033153670, 1041151820, 1043052963,
                1065353216,
            ],
            [
                1060196922, 3146948976, 986073770, 0, 999926023, 1059952520, 3188765648, 0,
                3121933469, 1041282466, 1059952763, 0, 3179533842, 1040935624, 1043052963,
                1065353216,
            ],
        ],
    ],
    [
        [
            [
                1060197192, 0, 0, 0, 0, 1060197192, 0, 0, 0, 0, 1060197192, 0, 0, 1042404880, 0,
                1065353216,
            ],
            [
                1060197192, 0, 0, 0, 0, 1060197192, 0, 0, 0, 0, 1060197192, 0, 1032604474,
                1041475185, 0, 1065353216,
            ],
            [
                1060197192, 0, 0, 0, 0, 1060197192, 0, 0, 0, 0, 1060197192, 0, 3180088122,
                1041475185, 0, 1065353216,
            ],
        ],
        [
            [
                1060194748, 3142570258, 3160597572, 0, 998435183, 1060176158, 1026152121, 0,
                1012883190, 3173654869, 1060174025, 0, 0, 1038088640, 1044549469, 1065353216,
            ],
            [
                1060194250, 1006589755, 3160222979, 0, 3153968586, 1060196386, 992536976, 0,
                1012769457, 3139369648, 1060194904, 0, 1032591817, 1036190524, 1044401908,
                1065353216,
            ],
            [
                1060194749, 3145736802, 3160390344, 0, 3146113136, 1058356008, 3200224740, 0,
                1012851501, 1052741154, 1058353565, 0, 3180096913, 1036274706, 1044585725,
                1065353216,
            ],
        ],
        [
            [
                1060193979, 1015377373, 0, 0, 3162845286, 1060173072, 1026171219, 0, 981468128,
                3173651783, 1060176280, 0, 997726192, 1041971488, 1043108711, 1065353216,
            ],
            [
                1060196573, 1004834765, 986414195, 0, 3149923361, 1059322667, 3196514475, 0,
                3146121754, 1049029914, 1059323085, 0, 1033153670, 1041151820, 1043052963,
                1065353216,
            ],
            [
                1060196922, 3146948976, 986073770, 0, 999926023, 1059952520, 3188765648, 0,
                3121933469, 1041282466, 1059952763, 0, 3179533842, 1040935624, 1043052963,
                1065353216,
            ],
        ],
    ],
];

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
fn native_wraith_shroud_covers_upper_leg_during_travel() {
    for (woman, build) in [false, true]
        .into_iter()
        .flat_map(|woman| [0, 1, 2].map(|build| (woman, build)))
    {
        let look = Look::preview_adjusted(CreatureModel::Wraith, 42, |v| {
            v.woman = woman;
            v.hair = 2;
            v.build = build;
        });
        let (mut world, root) = spawn_fixture(&look, 42);
        let mut advance = crate::review_script::animation_schedule();
        let mut peaks = [0.0_f32; 2];
        let mut samples = [0; 2];
        let mut worst = [(0, 0.0, 0.0); 2];
        for tick in 0..=50 {
            world.resource_mut::<Time>().advance_by(if tick == 0 {
                Duration::ZERO
            } else {
                Duration::from_millis(20)
            });
            if tick > 1 {
                world.get_mut::<Transform>(root).unwrap().translation += Vec3::Z * 0.85 / 50.0;
            }
            advance.run(&mut world);
            if ![0, 10, 14, 20, 25, 32, 38, 45, 50].contains(&tick) {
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
            // Sample only below the waist and above the torn hem, across each
            // front thigh. Measure the emitted geometry in hip coordinates.
            for xi in [-16, -13, -10, -7, 7, 10, 13, 16] {
                for yi in [-5, -8, -12, -16, -20, -24, -28, -32, -36] {
                    let x = xi as f32 * 0.01 + 0.0003;
                    let y = yi as f32 * 0.01 + 0.0004;
                    let Some(leg) = front_depth(&body, x, y) else {
                        continue;
                    };
                    let Some(skirt) = front_depth(&cloth, x, y).filter(|z| *z > 0.0) else {
                        continue;
                    };
                    let band = usize::from(yi < -16);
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
        // scene units just under the belt. Limit both bands independently,
        // without requiring a particular cloth silhouette or pixel match.
        assert!(
            peaks.iter().all(|&peak| peak <= 0.015),
            "woman={woman} build={build} peaks={peaks:?} worst={worst:?} samples={samples:?}"
        );
    }
}
