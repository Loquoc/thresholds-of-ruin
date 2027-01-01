//! Localized posed support for front-only apron panels.
use super::*;
use bevy::mesh::VertexAttributeValues;
use std::collections::BTreeMap;

const GAP: f32 = 0.004;
const PIN_Y: f32 = 0.075;

/// An instance-owned front panel, distinct from a surrounding robe solve.
pub(super) struct Panel {
    pub entity: Entity,
    mesh: Handle<Mesh>,
    rest: Vec<Vec3>,
    rest_normals: Vec<[f32; 3]>,
    triangles: Vec<[usize; 3]>,
    rejected: u64,
}
impl Panel {
    pub fn new(entity: Entity, mesh: Handle<Mesh>, meshes: &Assets<Mesh>) -> Self {
        let source = meshes.get(&mesh).expect("owned apron mesh");
        let VertexAttributeValues::Float32x3(points) = source
            .attribute(Mesh::ATTRIBUTE_POSITION)
            .expect("apron positions")
        else {
            panic!("apron xyz")
        };
        let VertexAttributeValues::Float32x3(normals) = source
            .attribute(Mesh::ATTRIBUTE_NORMAL)
            .expect("apron normals")
        else {
            panic!("apron normal xyz")
        };
        let indices: Vec<_> = source
            .indices()
            .map(|i| i.iter().collect())
            .unwrap_or_else(|| (0..points.len()).collect());
        Self {
            entity,
            mesh,
            rest_normals: normals.clone(),
            rest: points.iter().map(|p| Vec3::from_array(*p)).collect(),
            triangles: indices.as_chunks::<3>().0.to_vec(),
            rejected: 0,
        }
    }
    pub fn rejected(&self) -> u64 {
        self.rejected
    }
    pub fn map_references(
        &mut self,
        entity: &impl Fn(Entity) -> Entity,
        mesh: &mut impl FnMut(&Handle<Mesh>) -> Handle<Mesh>,
    ) {
        self.entity = entity(self.entity);
        self.mesh = mesh(&self.mesh);
    }
}

fn solve(
    base: &[Vec3],
    faces: &[[usize; 3]],
    support: &[[Vec3; 3]],
    reference: &[Vec3],
) -> Result<Vec<Vec3>, &'static str> {
    if base.len() != reference.len() {
        return Err("apron rest topology changed");
    }
    let mut keys = BTreeMap::new();
    let mut xy = Vec::new();
    let mut pinned = Vec::new();
    let mut group = Vec::with_capacity(base.len());
    // Pair from immutable rest, not roundoff-perturbed robe-pose coordinates.
    for (p, rest) in base.iter().zip(reference) {
        let key = [
            if rest.x == 0.0 { 0 } else { rest.x.to_bits() },
            if rest.y == 0.0 { 0 } else { rest.y.to_bits() },
        ];
        let index = *keys.entry(key).or_insert_with(|| {
            let i = xy.len();
            xy.push(p.truncate());
            pinned.push(rest.y >= PIN_Y);
            i
        });
        group.push(index);
    }
    let required = projected_contact::required_shifts(base, faces, support, &xy, &group, GAP);
    // An outward-only slope-limited majorant spreads a local knee demand
    // without averaging below contact, translating the whole apron or moving
    // its waist/hem. Shared XY nodes preserve seams and front/back thickness.
    let smooth = projected_contact::slope_majorant(&xy, &required, 1.25);
    if pinned.iter().zip(&smooth).any(|(pin, d)| *pin && *d > 1e-6) {
        return Err("posed support conflicts with pinned apron waist");
    }
    if smooth.iter().any(|d| !d.is_finite() || *d > 0.25) {
        return Err("apron contact exceeds local shape budget");
    }
    Ok(base
        .iter()
        .enumerate()
        .map(|(i, p)| *p + Vec3::Z * smooth[group[i]])
        .collect())
}

pub(super) fn place(
    panels: &mut [Panel],
    robe: Option<&super::robe::RobeRig>,
    support: &[visual_contact::PosedTriangles],
    inner: &[super::skirt_motion::Panel],
    skirt_layers: &[Entity],
    frame: impl Fn(Entity) -> Option<Affine3A>,
    meshes: &mut Assets<Mesh>,
) {
    for panel in panels {
        let Some(transform) = frame(panel.entity) else {
            continue;
        };
        let inverse = transform.inverse();
        let mut posed: Vec<_> = support
            .iter()
            .flat_map(|part| {
                let xf = inverse * part.transform;
                part.triangles
                    .iter()
                    .map(move |tri| tri.map(|p| xf.transform_point3(p)))
            })
            .collect();
        // The hip fit has already published its rendered points. Add the
        // inner garment contact before borrowing the independent apron mesh.
        for garment in inner {
            garment.append_retained_contact(
                skirt_layers,
                panel.entity,
                &frame,
                inverse,
                meshes,
                &mut posed,
            );
        }
        let Some(mut mesh) = meshes.get_mut(&panel.mesh) else {
            continue;
        };
        // Contact always starts from the robe-only fit or immutable rest, never
        // from the last rendered knee displacement. Read through AssetMut until
        // a change actually needs publishing.
        let overlay = robe.and_then(|robe| robe.overlay_baseline(&panel.mesh));
        let baseline = overlay.unwrap_or(&panel.rest);
        let solved = match solve(baseline, &panel.triangles, &posed, &panel.rest) {
            Ok(points) => Some(points),
            Err(reason) => {
                panel.rejected += 1;
                warn!("apron contact rejected: {reason}");
                None
            }
        };
        let points = solved.as_deref().unwrap_or(baseline);
        if let Some(VertexAttributeValues::Float32x3(current)) =
            mesh.attribute(Mesh::ATTRIBUTE_POSITION)
        {
            if current
                .iter()
                .copied()
                .map(Vec3::from_array)
                .eq(points.iter().copied())
            {
                continue;
            }
        }
        mesh.insert_attribute(
            Mesh::ATTRIBUTE_POSITION,
            points.iter().map(|p| p.to_array()).collect::<Vec<_>>(),
        );
        if overlay.is_none() && points == baseline {
            mesh.insert_attribute(Mesh::ATTRIBUTE_NORMAL, panel.rest_normals.clone());
        } else {
            mesh.compute_smooth_normals();
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::creatures::*;
    use bevy::mesh::VertexAttributeValues;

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
    fn depth(triangle: [Vec3; 3], xy: Vec2) -> Option<f32> {
        let [a, b, c] = triangle;
        let v = b.truncate() - a.truncate();
        let w = c.truncate() - a.truncate();
        let q = xy - a.truncate();
        let d = v.perp_dot(w);
        if d.abs() < 1e-10 {
            return None;
        }
        let u = q.perp_dot(w) / d;
        let t = v.perp_dot(q) / d;
        (u >= -1e-5 && t >= -1e-5 && u + t <= 1.00001)
            .then_some(a.z + u * (b.z - a.z) + t * (c.z - a.z))
    }
    fn fixture() -> (World, Entity) {
        let mut equipment = Equipment::default();
        equipment.select("apron").unwrap();
        equipment.select("hawaiian-shirt").unwrap();
        let look = Look::preview_adjusted(CreatureModel::Human, 22, |v| {
            *v = Variant {
                woman: false,
                build: 2,
                bust: 2,
                figure: 2,
                ..default()
            };
        })
        .composed(Wardrobe::Native, equipment)
        .unwrap();
        let (mut world, rig, _, meshes) = rogue_tests::spawn_one(&look);
        let root = world
            .get::<ChildOf>(rig.joint(J::Lift).unwrap())
            .unwrap()
            .parent();
        let at = Vec3::new(0.0, -0.5, 0.0);
        let mut anim = Anim::new(22, at);
        anim.yaw = 0.0;
        anim.target_yaw = Some(0.0);
        *world.get_mut::<Transform>(root).unwrap() = Transform::from_translation(at);
        world.entity_mut(root).insert((rig, anim));
        world.insert_resource(meshes);
        world.insert_resource(Time::<()>::default());
        (world, root)
    }
    #[test]
    fn native_apron_clears_rendered_knees_at_review_ticks_20_and_53() {
        let (world, root) = fixture();
        let (mut control, control_root) = fixture();
        assert!(!world.get::<Rig>(root).unwrap().aprons.is_empty());
        let mut rig = control.get_mut::<Rig>(control_root).unwrap();
        assert!(!rig.aprons.is_empty());
        rig.aprons.clear();
        let mut results = Vec::new();
        crate::creatures::skirt_contact_tests::paired_walk_strike_poses(
            (world, root),
            (control, control_root),
            "apron",
            |world, root, tick| {
                if ![20, 53].contains(&tick) {
                    return;
                }
                let rig = world.get::<Rig>(root).unwrap();
                let panel = rig.skirt_layers[0];
                let inverse = world
                    .get::<GlobalTransform>(panel)
                    .unwrap()
                    .affine()
                    .inverse();
                let cloth = triangles(world, panel, inverse);
                let mut worst = f32::NEG_INFINITY;
                let mut count = 0;
                for joint in [J::LegL, J::LegR, J::ShinL, J::ShinR] {
                    for tri in triangles(world, rig.joint(joint).unwrap(), inverse) {
                        for i in 0..=4 {
                            for j in 0..=4 - i {
                                let u = i as f32 / 4.0;
                                let v = j as f32 / 4.0;
                                let p = tri[0] * (1.0 - u - v) + tri[1] * u + tri[2] * v;
                                if let Some(z) = cloth
                                    .iter()
                                    .filter_map(|t| depth(*t, p.truncate()))
                                    .reduce(f32::min)
                                {
                                    count += 1;
                                    worst = worst.max(p.z - z);
                                }
                            }
                        }
                    }
                }
                assert!(count > 500, "positive actual knee overlap fixture");
                results.push((tick, worst, count));
            },
        );
        assert_eq!(results.len(), 2);
        assert!(results.iter().all(|(_,gap,_)| *gap<=-0.003),"rendered knee must remain behind apron back face with3mm directional clearance: {results:?}");
    }
    #[test]
    fn apron_follows_actual_retained_skirt_faces_through_walk_and_strike() {
        use crate::creatures::skirt_contact_tests::{paired_walk_strike_poses, spawn_fixture};
        let mut failures = Vec::new();
        let cases = [
            (CreatureModel::Human, Wardrobe::Maiden, true),
            (CreatureModel::Human, Wardrobe::Sarong, true),
            (CreatureModel::Human, Wardrobe::Tavern, true),
            (CreatureModel::Human, Wardrobe::Juliet, true),
            (CreatureModel::Human, Wardrobe::Pirate, true),
            (CreatureModel::Human, Wardrobe::Native, false),
            (CreatureModel::Human, Wardrobe::Native, true),
            (CreatureModel::Vampire, Wardrobe::Native, false),
            (CreatureModel::Vampire, Wardrobe::Native, true),
        ];
        for (model, wardrobe, woman) in cases {
            let mut equipment = Equipment::default();
            equipment.select("apron").unwrap();
            let look = Look::with_choice(
                model,
                42,
                Some(Variant {
                    woman,
                    build: 2,
                    ..default()
                }),
            )
            .dressed(wardrobe)
            .equipped(equipment);
            let (world, root) = spawn_fixture(&look, 42);
            let (mut control, control_root) = spawn_fixture(&look, 42);
            let mut control_rig = control.get_mut::<Rig>(control_root).unwrap();
            control_rig.aprons.clear();
            control_rig.hip_garments.clear();
            let mut samples = Vec::new();
            paired_walk_strike_poses(
                (world, root),
                (control, control_root),
                "apron over skirt",
                |world, root, tick| {
                    let rig = world.get::<Rig>(root).unwrap();
                    assert!(
                        !rig.hip_garments.is_empty(),
                        "actual inner cloth has a motion owner"
                    );
                    if wardrobe != Wardrobe::Native {
                        assert!(rig.hip_garments.iter().any(|p| p.leg_relief().is_some()));
                    }
                    let panel = rig.aprons[0].entity;
                    let inverse = world
                        .get::<GlobalTransform>(panel)
                        .unwrap()
                        .affine()
                        .inverse();
                    let apron = triangles(world, panel, inverse);
                    let inner: Vec<_> = rig
                        .skirt_layers
                        .iter()
                        .copied()
                        .filter(|e| *e != panel)
                        .flat_map(|e| triangles(world, e, inverse))
                        .collect();
                    assert!(inner.len() > 100);
                    let mut worst = f32::NEG_INFINITY;
                    let mut overlap = 0;
                    for tri in inner {
                        for point in [tri[0], tri[1], tri[2], (tri[0] + tri[1] + tri[2]) / 3.0] {
                            // The upper sewn attachment has its own static fit.
                            if point.y >= super::PIN_Y {
                                continue;
                            }
                            if let Some(back) = apron
                                .iter()
                                .filter_map(|face| depth(*face, point.truncate()))
                                .reduce(f32::min)
                            {
                                overlap += 1;
                                worst = worst.max(point.z - back);
                            }
                        }
                    }
                    assert!(overlap > 100, "{wardrobe:?}: actual inner cloth overlap");
                    samples.push((tick, worst, rig.aprons[0].rejected(), overlap));
                },
            );
            if !samples
                .iter()
                .all(|(_, gap, rejected, _)| *gap <= -0.003 && *rejected == 0)
            {
                failures.push(format!("{model:?}/{wardrobe:?}/{woman}: {samples:?}"));
            }
        }
        assert!(failures.is_empty(), "{}", failures.join("\n"));
    }

    #[test]
    fn fitted_apron_pins_and_retained_skirt_contact_survive_turning_recovery() {
        use crate::creatures::skirt_contact_tests::spawn_fixture;
        use std::time::Duration;
        let mut failures = Vec::new();
        for (wardrobe, build) in [
            Wardrobe::SylvanDuelist,
            Wardrobe::RoyalPrincess,
            Wardrobe::RoyalBride,
        ]
        .into_iter()
        .flat_map(|wardrobe| (0..3).map(move |build| (wardrobe, build)))
        .chain([(Wardrobe::Maiden, 2), (Wardrobe::Pirate, 2)])
        {
            let mut look = Look::preview_adjusted(CreatureModel::Human, 42, |v| {
                v.woman = true;
                v.build = build;
                v.hair = 2;
                v.bust = 1;
                v.figure = 1;
                v.pattern = 1;
            })
            .dressed(wardrobe);
            look.equipment.select("apron").unwrap();
            let (mut world, root) = spawn_fixture(&look, 42);
            let mut advance = crate::review_script::animation_schedule();
            let mut previous_rejections = 0;
            let mut worst = f32::NEG_INFINITY;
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
                    72.. => Vec3::X * 1.45,
                    _ => Vec3::ZERO,
                };
                world.get_mut::<Transform>(root).unwrap().translation +=
                    velocity * dt.as_secs_f32();
                if tick == 38 {
                    world.get_mut::<Anim>(root).unwrap().act(Move::Strike);
                }
                advance.run(&mut world);
                let rig = world.get::<Rig>(root).unwrap();
                let apron = &rig.aprons[0];
                let rejected = apron.rejected();
                previous_rejections = rejected;
                if ![0, 20, 38, 70, 76, 78, 81, 84, 88, 90].contains(&tick) {
                    continue;
                }
                let inverse = world
                    .get::<GlobalTransform>(apron.entity)
                    .unwrap()
                    .affine()
                    .inverse();
                let meshes = world.resource::<Assets<Mesh>>();
                let mesh = meshes.get(&apron.mesh).unwrap();
                let VertexAttributeValues::Float32x3(vertices) =
                    mesh.attribute(Mesh::ATTRIBUTE_POSITION).unwrap()
                else {
                    panic!("actual apron vertices");
                };
                for (&point, rest) in vertices.iter().zip(&apron.rest) {
                    if rest.y >= super::PIN_Y {
                        assert_eq!(
                            Vec3::from_array(point),
                            *rest,
                            "the authored waist is pinned"
                        );
                    }
                }
                let outer = triangles(&world, apron.entity, inverse);
                if tick == 0 {
                    let torso = triangles(&world, rig.joint(J::Torso).unwrap(), inverse);
                    let mut root_gap = f32::NEG_INFINITY;
                    let mut root_samples = 0;
                    for x in [-0.04, 0.0, 0.04] {
                        for y in [0.075, 0.085, 0.095] {
                            let at = Vec2::new(x, y);
                            if let (Some(front), Some(back)) = (
                                torso
                                    .iter()
                                    .filter_map(|face| depth(*face, at))
                                    .reduce(f32::max),
                                outer
                                    .iter()
                                    .filter_map(|face| depth(*face, at))
                                    .reduce(f32::min),
                            ) {
                                root_samples += 1;
                                root_gap = root_gap.max(back - front);
                            }
                        }
                    }
                    eprintln!(
                        "{wardrobe:?}/{build}: root gap={root_gap:.4} samples={root_samples}"
                    );
                }
                let inner: Vec<_> = rig
                    .skirt_layers
                    .iter()
                    .copied()
                    .filter(|&entity| entity != apron.entity)
                    .flat_map(|entity| triangles(&world, entity, inverse))
                    .collect();
                assert!(inner.len() > 100 && outer.len() > 100);
                for tri in inner {
                    for point in [tri[0], tri[1], tri[2], (tri[0] + tri[1] + tri[2]) / 3.0] {
                        if point.y >= super::PIN_Y {
                            continue;
                        }
                        if let Some(back) = outer
                            .iter()
                            .filter_map(|face| depth(*face, point.truncate()))
                            .reduce(f32::min)
                        {
                            samples += 1;
                            worst = worst.max(point.z - back);
                        }
                    }
                }
            }
            eprintln!("{wardrobe:?}/{build}: rejected={previous_rejections} peak={worst:.4} samples={samples}");
            assert!(samples > 500, "exercise actual overlapping skirt faces");
            if previous_rejections != 0 || worst > -0.003 {
                failures.push((wardrobe, build, previous_rejections, worst));
            }
        }
        assert!(failures.is_empty(), "{failures:?}");
    }

    #[test]
    fn bounded_face_clipping_and_sparse_majorant_match_the_dense_oracles() {
        fn reference_clip(mut polygon: Vec<Vec3>, cloth: [Vec3; 3]) -> Vec<Vec3> {
            let winding = (cloth[1] - cloth[0])
                .truncate()
                .perp_dot((cloth[2] - cloth[0]).truncate())
                .signum();
            if winding == 0.0 {
                return Vec::new();
            }
            for edge in 0..3 {
                let a = cloth[edge].truncate();
                let b = cloth[(edge + 1) % 3].truncate();
                let distance = |p: Vec3| (b - a).perp_dot(p.truncate() - a) * winding;
                let mut out = Vec::new();
                for i in 0..polygon.len() {
                    let p = polygon[i];
                    let q = polygon[(i + 1) % polygon.len()];
                    let dp = distance(p);
                    let dq = distance(q);
                    if dp >= 0.0 {
                        out.push(p);
                    }
                    if (dp >= 0.0) != (dq >= 0.0) {
                        out.push(p.lerp(q, dp / (dp - dq)));
                    }
                }
                polygon = out;
                if polygon.is_empty() {
                    break;
                }
            }
            polygon
        }
        let mut state = 0x42u32;
        let mut component = || {
            state = state.wrapping_mul(1664525).wrapping_add(1013904223);
            ((state >> 24) as f32 - 128.0) / 128.0
        };
        for _ in 0..1024 {
            let support = std::array::from_fn(|_| Vec3::new(component(), component(), component()));
            let cloth = std::array::from_fn(|_| Vec3::new(component(), component(), component()));
            let expected = reference_clip(support.to_vec(), cloth);
            let actual: Vec<_> = super::projected_contact::intersection(support, cloth).collect();
            assert_eq!(actual, expected);
        }
        // Exact vertices on the clip edges and degenerate faces matter as
        // much as random triangles, especially for shared garment seams.
        let shape = [Vec3::ZERO, Vec3::X, Vec3::Y];
        for cloth in [shape, [shape[0], shape[2], shape[1]], [Vec3::ZERO; 3]] {
            assert_eq!(
                super::projected_contact::intersection(shape, cloth).collect::<Vec<_>>(),
                reference_clip(shape.to_vec(), cloth),
            );
        }
        let xy: Vec<_> = (0..48)
            .map(|i| Vec2::new(i as f32 * 0.007, (i % 7) as f32 * 0.022))
            .collect();
        for stride in [1, 3, 19, 100] {
            let required: Vec<_> = (0..xy.len())
                .map(|i| {
                    if i % stride == 0 {
                        (i % 5) as f32 * 0.02
                    } else {
                        0.0
                    }
                })
                .collect();
            let expected: Vec<_> = xy
                .iter()
                .map(|p| {
                    xy.iter()
                        .zip(&required)
                        .map(|(q, d)| d - 1.25 * p.distance(*q))
                        .fold(0.0_f32, f32::max)
                })
                .collect();
            assert_eq!(super::projected_contact::slope_majorant(&xy, &required, 1.25), expected);
        }
    }

    #[test]
    fn face_bounds_only_cull_noncontributing_support_and_plane_depth_stays_exact() {
        fn reference_depth(tri: [Vec3; 3], xy: Vec2) -> Option<f32> {
            let [a, b, c] = tri;
            let v = (b - a).truncate();
            let w = (c - a).truncate();
            let q = xy - a.truncate();
            let d = v.perp_dot(w);
            (d.abs() > 1e-10)
                .then(|| a.z + q.perp_dot(w) / d * (b.z - a.z) + v.perp_dot(q) / d * (c.z - a.z))
        }
        let mut state = 0x8772u32;
        let mut component = || {
            state = state.wrapping_mul(1664525).wrapping_add(1013904223);
            ((state >> 24) as f32 - 128.0) / 128.0
        };
        let mut culled = 0;
        let mut contributing = 0;
        for _ in 0..4096 {
            let support = std::array::from_fn(|_| Vec3::new(component(), component(), component()));
            let cloth = std::array::from_fn(|_| Vec3::new(component(), component(), component()));
            let Some(plane) = super::projected_contact::ContactPlane::new(cloth) else {
                continue;
            };
            let mut shift = 0.0_f32;
            for point in super::projected_contact::intersection(support, cloth) {
                let expected = reference_depth(cloth, point.truncate()).unwrap();
                assert_eq!(plane.depth(point.truncate()), expected);
                shift = shift.max(point.z + super::GAP - expected);
            }
            if !super::projected_contact::FaceBounds::new(cloth).may_contact(super::projected_contact::FaceBounds::new(support), super::GAP) {
                culled += 1;
                assert_eq!(shift, 0.0, "nonconservative contact bound");
            }
            contributing += usize::from(shift > 0.0);
        }
        assert!(
            culled > 100 && contributing > 100,
            "both branches exercised"
        );
    }

    #[test]
    fn face_interior_support_preserves_duplicates_back_thickness_and_pins() {
        let base = vec![
            Vec3::new(-0.1, -0.2, 0.2),
            Vec3::new(0.1, -0.2, 0.2),
            Vec3::new(0.1, -0.4, 0.2),
            Vec3::new(-0.1, -0.4, 0.2),
            Vec3::new(-0.1, -0.2, 0.196),
            Vec3::new(0.1, -0.2, 0.196),
            Vec3::new(0.1, -0.4, 0.196),
            Vec3::new(-0.1, -0.4, 0.196),
            Vec3::new(-0.1, -0.2, 0.2),
            Vec3::new(0.0, 0.12, 0.2),
        ];
        let faces = [[0, 1, 2], [0, 2, 3], [4, 6, 5], [4, 7, 6]];
        // A triangle wholly inside the cloth face, missed by corner-only rays.
        let obstacle = [[
            Vec3::new(-0.03, -0.31, 0.245),
            Vec3::new(-0.01, -0.31, 0.245),
            Vec3::new(-0.02, -0.33, 0.245),
        ]];
        let result = super::solve(&base, &faces, &obstacle, &base).unwrap();
        for (a, b) in base.iter().zip(&result) {
            assert_eq!(a.truncate(), b.truncate());
            assert!(b.z >= a.z);
        }
        assert_eq!(
            result[0], result[8],
            "duplicate render corners move together"
        );
        for i in 0..4 {
            assert!(((result[i].z - result[i + 4].z) - 0.004).abs() < 1e-6);
        }
        assert_eq!(result[9], base[9], "waist pin never moves");
        for point in obstacle[0] {
            let back = faces[2..]
                .iter()
                .filter_map(|f| depth(f.map(|i| result[i]), point.truncate()))
                .reduce(f32::min)
                .unwrap();
            assert!(
                back >= 0.2489,
                "independent back-face depth at interior support"
            );
        }
        assert_eq!(
            super::solve(&base, &faces, &[], &base).unwrap(),
            base,
            "no accumulated previous-frame displacement"
        );
        let pinned = [
            Vec3::new(-0.1, 0.1, 0.2),
            Vec3::new(0.1, 0.1, 0.2),
            Vec3::new(0.0, 0.2, 0.2),
        ];
        assert!(
            super::solve(
                &pinned,
                &[[0, 1, 2]],
                &[pinned.map(|p| p + Vec3::Z * 0.01)],
                &pinned
            )
            .is_err(),
            "pin conflict must reject rather than move attachment"
        );
        assert!(
            super::solve(&base, &faces, &[obstacle[0].map(|p| p + Vec3::Z)], &base).is_err(),
            "unbounded shape demand must reject"
        );
    }

    #[test]
    fn stable_apron_contact_skips_mesh_uploads_and_restores_removed_support_once() {
        use bevy::asset::{AssetEvent, AssetPlugin};

        for model in [CreatureModel::Human, CreatureModel::Mage] {
            let mut equipment = Equipment::default();
            equipment.select("apron").unwrap();
            let look = Look::of(model, 22).equipped(equipment);
            let (_, mut rig, _, meshes) = rogue_tests::spawn_one(&look);
            let mut app = App::new();
            app.add_plugins((MinimalPlugins, AssetPlugin::default()))
                .init_asset::<Mesh>()
                .insert_resource(meshes);
            let panel = &rig.aprons[0];
            let handle = panel.mesh.clone();
            let mesh = app.world().resource::<Assets<Mesh>>().get(&handle).unwrap();
            let Some(VertexAttributeValues::Float32x3(points)) =
                mesh.attribute(Mesh::ATTRIBUTE_POSITION)
            else {
                panic!("apron positions");
            };
            let z = panel
                .triangles
                .iter()
                .filter_map(|face| {
                    depth(
                        face.map(|i| Vec3::from_array(points[i])),
                        Vec2::new(0.0, -0.3),
                    )
                })
                .reduce(f32::max)
                .expect("inside apron");
            let support = [visual_contact::PosedTriangles::new(
                std::sync::Arc::new(vec![[
                    Vec3::new(-0.015, -0.30, z + 0.025),
                    Vec3::new(0.015, -0.30, z + 0.025),
                    Vec3::new(0.0, -0.33, z + 0.025),
                ]]),
                Affine3A::IDENTITY,
            )];
            app.update();
            let mut present = |supports: &[visual_contact::PosedTriangles]| {
                {
                    let mut meshes = app.world_mut().resource_mut::<Assets<Mesh>>();
                    super::place(
                        &mut rig.aprons,
                        rig.robe.as_ref(),
                        supports,
                        &[],
                        &[],
                        |_| Some(Affine3A::IDENTITY),
                        &mut meshes,
                    );
                }
                app.update();
                app.world_mut()
                    .resource_mut::<Messages<AssetEvent<Mesh>>>()
                    .drain()
                    .filter(
                        |event| matches!(event, AssetEvent::Modified { id } if *id == handle.id()),
                    )
                    .count()
            };
            assert!(present(&support) > 0, "{model:?} new knee contact");
            assert_eq!(present(&support), 0, "{model:?} stable supported panel");
            assert_eq!(present(&[]), 1, "{model:?} once back to baseline");
            assert_eq!(present(&[]), 0, "{model:?} stable baseline");
            assert_eq!(rig.aprons[0].rejected, 0);
        }
    }

    #[test]
    fn warmed_native_aprons_have_private_meshes_and_contact_does_not_mutate_neighbor() {
        use bevy::asset::RenderAssetUsages;
        let mut equipment = Equipment::default();
        equipment.select("apron").unwrap();
        let look = Look::of(CreatureModel::Human, 22).equipped(equipment);
        let (mut world, mut first, mut library, mut meshes) = rogue_tests::spawn_one(&look);
        let parent = world.spawn(Transform::default()).id();
        let mut queue = bevy::ecs::world::CommandQueue::default();
        let second = spawn(
            &mut Commands::new(&mut queue, &world),
            &mut library,
            &mut meshes,
            parent,
            &look,
        );
        queue.apply(&mut world);
        assert!(first.robe.is_none() && second.robe.is_none());
        assert_eq!(first.aprons.len(), 1);
        assert_eq!(second.aprons.len(), 1);
        let a = &first.aprons[0];
        let b = &second.aprons[0];
        assert_ne!(a.mesh, b.mesh);
        let neighbor = b.rest.clone();
        let baseline = a.rest.clone();
        let entity = a.entity;
        assert!(meshes
            .get(&a.mesh)
            .unwrap()
            .asset_usage
            .contains(RenderAssetUsages::MAIN_WORLD));
        assert!(meshes
            .get(&b.mesh)
            .unwrap()
            .asset_usage
            .contains(RenderAssetUsages::MAIN_WORLD));
        let support = visual_contact::PosedTriangles::new(
            std::sync::Arc::new(vec![[
                Vec3::new(-0.05, -0.3, 0.36),
                Vec3::new(0.05, -0.3, 0.36),
                Vec3::new(0.0, -0.4, 0.36),
            ]]),
            Affine3A::IDENTITY,
        );
        super::place(
            &mut first.aprons,
            None,
            std::slice::from_ref(&support),
            &[],
            &[],
            |e| (e == entity).then_some(Affine3A::IDENTITY),
            &mut meshes,
        );
        let points = |meshes: &Assets<Mesh>, handle: &Handle<Mesh>| {
            let VertexAttributeValues::Float32x3(p) = meshes
                .get(handle)
                .unwrap()
                .attribute(Mesh::ATTRIBUTE_POSITION)
                .unwrap()
            else {
                panic!("xyz")
            };
            p.iter().map(|p| Vec3::from_array(*p)).collect::<Vec<_>>()
        };
        assert_eq!(points(&meshes, &second.aprons[0].mesh), neighbor);
        assert_ne!(
            points(&meshes, &first.aprons[0].mesh),
            baseline,
            "fixture actually deforms first wearer"
        );
        let first_pose = points(&meshes, &first.aprons[0].mesh);
        super::place(
            &mut first.aprons,
            None,
            std::slice::from_ref(&support),
            &[],
            &[],
            |e| (e == entity).then_some(Affine3A::IDENTITY),
            &mut meshes,
        );
        assert_eq!(
            points(&meshes, &first.aprons[0].mesh),
            first_pose,
            "repeated identical pose has no accumulation"
        );
        super::place(
            &mut first.aprons,
            None,
            std::slice::from_ref(&support),
            &[],
            &[],
            |e| (e == entity).then_some(Affine3A::from_translation(Vec3::NEG_Z * 0.03)),
            &mut meshes,
        );
        assert_ne!(
            points(&meshes, &first.aprons[0].mesh),
            first_pose,
            "drape frame change is observed with unchanged leg geometry"
        );
        super::place(
            &mut first.aprons,
            None,
            &[],
            &[],
            &[],
            |e| (e == entity).then_some(Affine3A::IDENTITY),
            &mut meshes,
        );
        assert_eq!(
            points(&meshes, &first.aprons[0].mesh),
            baseline,
            "rest restored when support leaves"
        );
        assert_eq!(points(&meshes, &second.aprons[0].mesh), neighbor);
        assert_eq!(first.aprons[0].rejected, 0);
    }
    #[test]
    fn robe_cached_pose_restores_baseline_and_rotated_pairs_keep_thickness() {
        let mut equipment = Equipment::default();
        equipment.select("apron").unwrap();
        let look = Look::of(CreatureModel::Mage, 22).equipped(equipment);
        let (_world, mut rig, _, mut meshes) = rogue_tests::spawn_one(&look);
        assert_eq!(rig.aprons.len(), 1);
        let entity = rig.aprons[0].entity;
        let handle = rig.aprons[0].mesh.clone();
        let frame = Affine3A::from_rotation_translation(
            Quat::from_euler(EulerRot::XYZ, 0.09, 0.17, -0.04),
            Vec3::ZERO,
        );
        let pose = |rig: &mut Rig, meshes: &mut Assets<Mesh>| {
            let robe = rig.robe.as_mut().unwrap();
            robe.update_layer_transforms(&|e| (e == entity).then_some(frame));
            crate::creatures::robe::place(
                robe,
                &rig.rest,
                &[Quat::IDENTITY; JOINTS],
                &[Vec3::ZERO; JOINTS],
                meshes,
            );
        };
        let points = |meshes: &Assets<Mesh>| {
            let VertexAttributeValues::Float32x3(p) = meshes
                .get(&handle)
                .unwrap()
                .attribute(Mesh::ATTRIBUTE_POSITION)
                .unwrap()
            else {
                panic!("xyz")
            };
            p.iter().map(|p| Vec3::from_array(*p)).collect::<Vec<_>>()
        };
        pose(&mut rig, &mut meshes);
        let baseline = points(&meshes);
        let z = rig.aprons[0]
            .triangles
            .iter()
            .filter_map(|f| depth(f.map(|i| baseline[i]), Vec2::new(0.0, -0.3)))
            .reduce(f32::max)
            .expect("fixture inside apron");
        let support = visual_contact::PosedTriangles::new(
            std::sync::Arc::new(vec![[
                Vec3::new(-0.015, -0.30, z + 0.025),
                Vec3::new(0.015, -0.30, z + 0.025),
                Vec3::new(0.0, -0.33, z + 0.025),
            ]
            .map(|p| frame.transform_point3(p))]),
            Affine3A::IDENTITY,
        );
        super::place(
            &mut rig.aprons,
            rig.robe.as_ref(),
            std::slice::from_ref(&support),
            &[],
            &[],
            |e| (e == entity).then_some(frame),
            &mut meshes,
        );
        let deformed = points(&meshes);
        assert_ne!(deformed, baseline);
        assert_eq!(rig.aprons[0].rejected, 0);
        let mut groups = std::collections::BTreeMap::<[u32; 2], Vec<usize>>::new();
        for (i, p) in rig.aprons[0].rest.iter().enumerate() {
            groups
                .entry([p.x.to_bits(), p.y.to_bits()])
                .or_default()
                .push(i);
        }
        let mut pairs = 0;
        let mut perturbed = 0;
        for indices in groups.values() {
            for &i in indices {
                for &j in indices {
                    if (rig.aprons[0].rest[i].z - rig.aprons[0].rest[j].z).abs() < 0.003 {
                        continue;
                    }
                    pairs += 1;
                    perturbed += usize::from(baseline[i].truncate() != baseline[j].truncate());
                    assert!(
                        (deformed[i] - baseline[i]).distance(deformed[j] - baseline[j]) < 1e-6,
                        "paired cloth sides use the same displacement after rotated robe roundtrip"
                    );
                }
            }
        }
        assert!(
            pairs > 100 && perturbed > 0,
            "exercise actual front/back roundoff, not only synthetic coincident nodes"
        );
        pose(&mut rig, &mut meshes);
        assert_eq!(
            points(&meshes),
            deformed,
            "unchanged robe pose really exercised its cache-hit path"
        );
        super::place(
            &mut rig.aprons,
            rig.robe.as_ref(),
            &[],
            &[],
            &[],
            |e| (e == entity).then_some(frame),
            &mut meshes,
        );
        assert_eq!(
            points(&meshes),
            baseline,
            "removed knee support restores robe-only baseline, not stale apron output"
        );
        let VertexAttributeValues::Float32x3(actual_normals) = meshes
            .get(&handle)
            .unwrap()
            .attribute(Mesh::ATTRIBUTE_NORMAL)
            .unwrap()
        else {
            panic!("normals")
        };
        assert!(actual_normals
            .iter()
            .all(|n| Vec3::from_array(*n).is_finite()));
    }
}
