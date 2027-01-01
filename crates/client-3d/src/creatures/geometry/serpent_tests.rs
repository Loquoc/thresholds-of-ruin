//! Readable skulls and actual hinged bites on both independently placed snakes.
use super::*;
use crate::creatures::rogue_tests::{animate_look, spawn_one};
use bevy::mesh::VertexAttributeValues;

fn direct_vertices(world: &World, meshes: &Assets<Mesh>, part: Entity) -> Vec<Vec3> {
    let mut out = Vec::new();
    for child in world.get::<Children>(part).unwrap().iter() {
        let Some(mesh) = world.get::<Mesh3d>(child).and_then(|m| meshes.get(&m.0)) else {
            continue;
        };
        let Some(VertexAttributeValues::Float32x3(points)) =
            mesh.attribute(Mesh::ATTRIBUTE_POSITION)
        else {
            panic!("positions");
        };
        let transform = world.get::<Transform>(child).unwrap().compute_affine();
        for point in points {
            let p = transform.transform_point3((*point).into());
            assert!(p.is_finite());
            out.push(p);
        }
    }
    assert!(!out.is_empty());
    out
}

fn direct_bounds(world: &World, meshes: &Assets<Mesh>, part: Entity) -> (Vec3, Vec3) {
    direct_vertices(world, meshes, part).into_iter().fold(
        (Vec3::splat(f32::INFINITY), Vec3::splat(f32::NEG_INFINITY)),
        |(low, high), p| (low.min(p), high.max(p)),
    )
}

/// The continuous trunk is attached in the lift frame. Evaluate the
/// emitted skin with the actual posed bones and inverse bind palette.
fn trunk_skin<'a>(
    world: &'a World,
    rig: &Rig,
    meshes: &'a Assets<Mesh>,
) -> (&'a Mesh, &'a bevy::mesh::skinning::SkinnedMesh) {
    let lift = rig.joint(J::Lift).unwrap();
    world
        .get::<Children>(lift)
        .unwrap()
        .iter()
        .find_map(|child| {
            let skin = world.get::<bevy::mesh::skinning::SkinnedMesh>(child)?;
            if skin.joints.first() != rig.segments.first() {
                return None;
            }
            let mesh = meshes.get(&world.get::<Mesh3d>(child)?.0)?;
            Some((mesh, skin))
        })
        .expect("an emitted articulated trunk surface")
}

fn skin_attributes(mesh: &Mesh) -> (&[[f32; 3]], &[[f32; 4]], &[[u16; 4]]) {
    let positions = mesh
        .attribute(Mesh::ATTRIBUTE_POSITION)
        .unwrap()
        .as_float3()
        .unwrap();
    let Some(VertexAttributeValues::Float32x4(weights)) =
        mesh.attribute(Mesh::ATTRIBUTE_JOINT_WEIGHT)
    else {
        panic!("trunk weights")
    };
    let Some(VertexAttributeValues::Uint16x4(indices)) =
        mesh.attribute(Mesh::ATTRIBUTE_JOINT_INDEX)
    else {
        panic!("trunk indices")
    };
    (positions, weights, indices)
}

fn trunk_vertices(world: &World, rig: &Rig, meshes: &Assets<Mesh>) -> Vec<Vec3> {
    use bevy::mesh::skinning::SkinnedMeshInverseBindposes;
    let (mesh, skin) = trunk_skin(world, rig, meshes);
    let bind = world
        .resource::<Assets<SkinnedMeshInverseBindposes>>()
        .get(&skin.inverse_bindposes)
        .unwrap();
    let palette: Vec<_> = skin
        .joints
        .iter()
        .zip(bind.iter())
        .map(|(joint, inverse)| world.get::<Transform>(*joint).unwrap().to_matrix() * *inverse)
        .collect();
    let (positions, weights, indices) = skin_attributes(mesh);
    positions
        .iter()
        .zip(weights)
        .zip(indices)
        .map(|((position, weights), indices)| {
            weights
                .iter()
                .zip(indices)
                .map(|(&w, &j)| palette[usize::from(j)].transform_point3((*position).into()) * w)
                .sum()
        })
        .collect()
}

fn neck_breadth(world: &World, rig: &Rig, meshes: &Assets<Mesh>) -> f32 {
    use bevy::mesh::skinning::SkinnedMeshInverseBindposes;
    let (mesh, skin) = trunk_skin(world, rig, meshes);
    let bind = world
        .resource::<Assets<SkinnedMeshInverseBindposes>>()
        .get(&skin.inverse_bindposes)
        .unwrap();
    let (positions, weights, indices) = skin_attributes(mesh);
    let (lo, hi) = positions
        .iter()
        .zip(weights)
        .zip(indices)
        .filter(|((_, w), i)| w.iter().zip(*i).any(|(&w, &i)| w > 0.999 && i == 1))
        .map(|((p, _), _)| bind[1].transform_point3((*p).into()).x)
        .fold((f32::INFINITY, f32::NEG_INFINITY), |(lo, hi), x| {
            (lo.min(x), hi.max(x))
        });
    assert!(lo.is_finite() && hi.is_finite());
    hi - lo
}

#[test]
fn serpent_is_assembled_and_above_the_floor_before_the_first_update() {
    for model in [CreatureModel::Snake, CreatureModel::Rattlesnake] {
        let (world, rig, _, meshes) = spawn_one(&Look::of(model, 42));
        assert_eq!(rig.segments.len(), SNAKE);
        let transform = |part| world.get::<Transform>(part).unwrap();
        let head = transform(rig.segments[0]);
        let tail = transform(*rig.segments.last().unwrap());
        assert!(
            head.translation.z - tail.translation.z > 1.05,
            "{model:?}: pre-animation body must already be extended"
        );
        for mates in rig.segments.windows(2) {
            let [front, back] = [mates[0], mates[1]];
            let gap = transform(front)
                .translation
                .distance(transform(back).translation);
            assert!(
                (0.065..0.071).contains(&gap),
                "{model:?}: rest band spacing {gap}"
            );
        }
        let low = |part, at: Affine3A| {
            direct_vertices(&world, &meshes, part)
                .into_iter()
                .map(|point| at.transform_point3(point).y)
                .fold(f32::INFINITY, f32::min)
        };
        let (_, skin) = trunk_skin(&world, &rig, &meshes);
        let body_floor = trunk_vertices(&world, &rig, &meshes)
            .iter()
            .map(|p| p.y)
            .fold(f32::INFINITY, f32::min);
        assert!(
            body_floor > -0.015,
            "{model:?}: emitted trunk floor {body_floor}"
        );
        for &band in std::iter::once(&rig.segments[0]).chain(&rig.segments[skin.joints.len()..]) {
            let y = low(band, transform(band).compute_affine());
            assert!(
                y > -0.015,
                "{model:?}: unposed segment sinks below the floor: {y}"
            );
        }
        let jaw = rig.joint(J::Jaw).unwrap();
        let fangs = rig.joint(J::Fangs).unwrap();
        let tongue = rig.joint(J::Snout).unwrap();
        assert!(
            low(fangs, transform(fangs).compute_affine())
                > low(jaw, transform(jaw).compute_affine()),
            "{model:?}: the neutral fangs must start tucked"
        );
        assert!(
            transform(tongue).scale.z < 0.02,
            "{model:?}: first frame should not show a full flick"
        );
    }
}

#[test]
fn serpent_skulls_remain_substantial_beside_the_supporting_neck() {
    for model in [CreatureModel::Snake, CreatureModel::Rattlesnake] {
        for build in 0..3 {
            let look = Look::with_choice(model, 42, Some(Variant { build, ..default() }));
            let (world, rig, _, meshes) = spawn_one(&look);
            let (low, high) = direct_bounds(&world, &meshes, rig.segments[0]);
            let size = high - low;
            let breadth = size.x / neck_breadth(&world, &rig, &meshes);
            assert!(breadth > 1.45 && size.y > 0.18 && size.z > 0.34,
                "{model:?} build={build}: skull must read separately from neck: size={size:?}, breadth ratio={breadth:.3}");
        }
    }
}

#[test]
fn serpent_nostrils_are_recessed_in_the_emitted_skull() {
    use super::test_support::{front_ray_depth, joint_meshes};
    for model in [CreatureModel::Snake, CreatureModel::Rattlesnake] {
        let look = Look::of(model, 42);
        let (world, rig, _, meshes) = spawn_one(&look);
        let scale = super::super::anatomy::SerpentHead::resolve(look.style).scale;
        let mut triangles = Vec::new();
        for part in joint_meshes(&world, &rig, &meshes, rig.segments[0]) {
            let Some(VertexAttributeValues::Float32x3(points)) =
                part.mesh.attribute(Mesh::ATTRIBUTE_POSITION)
            else {
                panic!("skull positions");
            };
            let indices: Vec<_> = part.mesh.indices().unwrap().iter().collect();
            for face in indices.as_chunks::<3>().0 {
                triangles.push(
                    face.map(|i| {
                        part.transform.transform_point3(Vec3::from_array(points[i])) / scale
                    }),
                );
            }
        }
        let front = |x: f32, y: f32| {
            triangles
                .iter()
                .filter_map(|&triangle| front_ray_depth(triangle, Vec2::new(x, y)))
                .max_by(f32::total_cmp)
                .expect("the snout covers the nostril region")
        };
        for side in [-1.0, 1.0] {
            let x = side * 0.032;
            let at = front(x, 0.014);
            // Interpolate the adjoining skin across the curved snout. An
            // outward-facing snout slope can put one edge behind even a
            // recessed nostril, so don't use the lower of the two depths.
            let edges = [front(x - 0.013, 0.014), front(x + 0.013, 0.014)];
            let skin = (edges[0] + edges[1]) * 0.5;
            assert!(
                skin - at > 0.004,
                "{model:?}/{side}: nostril must be inset from the adjoining skin: center={at:.4}, sides={edges:?}, skin={skin:.4}"
            );
        }
    }
}

#[test]
fn serpent_lower_jaws_are_separate_full_length_mouth_surfaces() {
    for model in [CreatureModel::Snake, CreatureModel::Rattlesnake] {
        let (world, rig, _, meshes) = spawn_one(&Look::of(model, 42));
        let jaw = rig
            .joint(J::Jaw)
            .expect("a biting snake needs a separate hinged lower jaw");
        assert!(world
            .get::<Children>(rig.segments[0])
            .unwrap()
            .contains(&jaw));
        let (low, high) = direct_bounds(&world, &meshes, jaw);
        let size = high - low;
        assert!(
            size.x > 0.19 && size.y > 0.035 && size.z > 0.28,
            "{model:?}: lower jaw must supply the broad lower mouth: {size:?}"
        );
    }
}

#[test]
fn serpent_jaw_continues_the_skin_and_ventral_strip_without_losing_the_palate() {
    for model in [CreatureModel::Snake, CreatureModel::Rattlesnake] {
        let look = Look::of(model, 42);
        let (world, rig, _, meshes) = spawn_one(&look);
        let jaw = rig.joint(J::Jaw).unwrap();
        let mut samples = [0; 3];
        // The mesh stores linearized pigments with a scalar occlusion shade.
        // Compare their normalized linear color, not the authored sRGB values.
        let pigment = |rgb: Vec3| {
            let linear = Color::srgb(rgb.x, rgb.y, rgb.z).to_linear();
            Vec3::new(linear.red, linear.green, linear.blue).normalize_or_zero()
        };
        let skin = pigment(look.skin);
        let trim = pigment(look.trim);
        let palate = pigment(Vec3::new(0.48, 0.10, 0.14));
        for child in world.get::<Children>(jaw).unwrap().iter() {
            let Some(mesh) = world.get::<Mesh3d>(child).and_then(|m| meshes.get(&m.0)) else {
                continue;
            };
            let Some(VertexAttributeValues::Float32x3(normals)) =
                mesh.attribute(Mesh::ATTRIBUTE_NORMAL)
            else {
                panic!("jaw normals");
            };
            let Some(VertexAttributeValues::Float32x4(colors)) =
                mesh.attribute(Mesh::ATTRIBUTE_COLOR)
            else {
                panic!("jaw colors");
            };
            for (normal, color) in normals.iter().zip(colors) {
                let up = normal[1];
                let color = Vec3::new(color[0], color[1], color[2]).normalize_or_zero();
                if up.abs() < 0.10 {
                    samples[0] += 1;
                    assert!(
                        color.distance(skin) < color.distance(trim),
                        "{model:?}: pale band remains on the side-facing jaw"
                    );
                } else if up < -0.85 {
                    samples[1] += 1;
                    assert!(
                        color.distance(trim) < 0.03,
                        "{model:?}: pale ventral scales lost under jaw"
                    );
                } else if up > 0.97 && color.distance(palate) < 0.03 {
                    samples[2] += 1;
                }
            }
        }
        assert!(
            samples.into_iter().all(|count| count > 10),
            "{model:?}: insufficient emitted side, ventral or palate witnesses: {samples:?}"
        );
    }
}

#[test]
fn serpent_bites_gape_in_preparation_close_at_impact_and_keep_the_root() {
    for model in [CreatureModel::Snake, CreatureModel::Rattlesnake] {
        let (mut app, root) = animate_look(Look::of(model, 42), 12, |_| Vec3::ZERO);
        let jaw = app
            .world()
            .get::<Rig>(root)
            .unwrap()
            .joint(J::Jaw)
            .expect("hinged bite");
        let angle = |app: &App| {
            app.world()
                .get::<Transform>(jaw)
                .unwrap()
                .rotation
                .angle_between(Quat::IDENTITY)
        };
        assert!(angle(&app) < 0.12, "closed resting mouth");
        let motion = if model == CreatureModel::Snake {
            Move::Strike
        } else {
            Move::Bite(Accent::Teal)
        };
        for (phase, open) in [(motion.impact() - 0.10, true), (motion.impact(), false)] {
            app.world_mut().get_mut::<Anim>(root).unwrap().action =
                Some((motion, phase - 0.016 / motion.duration()));
            app.update();
            let gape = angle(&app);
            assert!(
                if open { gape > 0.65 } else { gape < 0.20 },
                "{model:?} phase={phase}: gape={gape}"
            );
            assert!(
                app.world()
                    .get::<Transform>(root)
                    .unwrap()
                    .translation
                    .length()
                    < 1e-6
            );
        }
    }
}

#[test]
fn serpent_neck_leads_the_snap_and_keeps_the_full_bite_reach() {
    for (model, motion) in [
        (CreatureModel::Snake, Move::Strike),
        (CreatureModel::Rattlesnake, Move::Bite(Accent::Teal)),
    ] {
        let (mut app, root) = animate_look(Look::of(model, 42), 12, |_| Vec3::ZERO);
        let rig = app.world().get::<Rig>(root).unwrap();
        let head = rig.segments[0];
        let jaw = rig.joint(J::Jaw).unwrap();
        let mut sample = |seconds: f32| {
            let phase = motion.impact() + (seconds - 0.016) / motion.duration();
            app.world_mut().get_mut::<Anim>(root).unwrap().action = Some((motion, phase));
            app.update();
            let world = app.world();
            (
                world.get::<Transform>(head).unwrap().translation,
                world
                    .get::<Transform>(jaw)
                    .unwrap()
                    .rotation
                    .angle_between(Quat::IDENTITY),
            )
        };
        let (coil, open) = sample(-0.10);
        let (lead, warning) = sample(-0.06);
        let (contact, shut) = sample(0.0);
        assert!(open > 0.8 && warning > 0.7 && shut < 0.02);
        assert!(lead.z > coil.z + 0.08 && contact.z > 0.83);
        for hz in [25., 30., 60.] {
            let step = 1. / hz;
            for offset in [0., 0.25, 0.5, 0.75] {
                let mut t = -0.12 + offset * step;
                let mut prior = sample(t).0;
                while t < 0.0 {
                    t += step;
                    let next = sample(t).0;
                    assert!(
                        next.distance(prior) < step * 5.4,
                        "{model:?} at {hz} Hz: {prior:?} to {next:?}"
                    );
                    prior = next;
                }
            }
        }
    }
}

#[test]
fn serpent_fangs_fold_inside_the_closed_mouth_and_extend_with_the_bite() {
    for model in [CreatureModel::Snake, CreatureModel::Rattlesnake] {
        let (mut app, root) = animate_look(Look::of(model, 42), 12, |_| Vec3::ZERO);
        let rig = app.world().get::<Rig>(root).unwrap();
        let fangs = rig.joint(J::Fangs).expect("folding upper fangs");
        let head = rig.segments[0];
        let jaw = rig.joint(J::Jaw).unwrap();
        let motion = Move::Bite(Accent::Teal);
        for (phase, extended) in [
            (None, false),
            (Some(motion.impact() - 0.10), true),
            (Some(motion.impact()), false),
        ] {
            app.world_mut().get_mut::<Anim>(root).unwrap().action =
                phase.map(|t| (motion, t - 0.016 / motion.duration()));
            app.update();
            let rotation = app.world().get::<Transform>(fangs).unwrap().rotation;
            let angle = rotation.angle_between(Quat::IDENTITY);
            assert!(
                if extended { angle < 0.12 } else { angle > 1.4 },
                "{model:?}: folded/extended fangs angle={angle}"
            );
            if !extended {
                let world = app.world();
                let meshes = world.resource::<Assets<Mesh>>();
                let fang_transform = world.get::<Transform>(fangs).unwrap().compute_affine();
                let jaw_transform = world.get::<Transform>(jaw).unwrap().compute_affine();
                let low = |part, transform: Affine3A| {
                    direct_vertices(world, meshes, part)
                        .into_iter()
                        .map(|p| transform.transform_point3(p).y)
                        .fold(f32::INFINITY, f32::min)
                };
                assert!(
                    low(fangs, fang_transform) > low(jaw, jaw_transform),
                    "{model:?}: folded fangs must fit above the lower jaw exterior"
                );
                assert!(world.get::<Children>(head).unwrap().contains(&fangs));
            }
        }
    }
}

#[test]
fn serpent_emitted_heads_and_jaws_clear_the_floor_at_rest_bite_and_side_fall() {
    for model in [CreatureModel::Snake, CreatureModel::Rattlesnake] {
        let (mut app, root) = animate_look(Look::of(model, 42), 12, |_| Vec3::ZERO);
        for state in 0..4 {
            {
                let mut anim = app.world_mut().get_mut::<Anim>(root).unwrap();
                let motion = Move::Bite(Accent::Teal);
                anim.action = match state {
                    1 => Some((motion, motion.impact() - 0.10 - 0.016 / motion.duration())),
                    2 => Some((motion, motion.impact() - 0.016 / motion.duration())),
                    _ => None,
                };
                anim.dead = (state == 3).then_some(1.0);
            }
            app.update();
            let world = app.world();
            let rig = world.get::<Rig>(root).unwrap();
            let meshes = world.resource::<Assets<Mesh>>();
            let head = rig.segments[0];
            let head_transform = world.get::<Transform>(head).unwrap().compute_affine();
            for part in [
                head,
                rig.joint(J::Jaw).unwrap(),
                rig.joint(J::Fangs).unwrap(),
            ] {
                let transform = if part == head {
                    head_transform
                } else {
                    head_transform * world.get::<Transform>(part).unwrap().compute_affine()
                };
                let low = direct_vertices(world, meshes, part)
                    .into_iter()
                    .map(|p| transform.transform_point3(p).y)
                    .fold(f32::INFINITY, f32::min);
                assert!(
                    low >= -0.015,
                    "{model:?} state={state} part={part:?}: emitted mouth penetrates floor y={low}"
                );
            }
        }
    }
}

#[test]
fn settled_serpents_keep_a_level_skull_and_connected_spine() {
    let mut failures = Vec::new();
    for model in [CreatureModel::Snake, CreatureModel::Rattlesnake] {
        for (build, seed) in [(0, 42), (1, 43), (2, 44)] {
            let look = Look::with_choice(model, seed, Some(Variant { build, ..default() }));
            let (mut app, root) = animate_look(look, 12, |_| Vec3::ZERO);
            app.world_mut().get_mut::<Anim>(root).unwrap().dead = Some(1.0);
            app.update();
            let world = app.world();
            let rig = world.get::<Rig>(root).unwrap();
            let transform = |part| world.get::<Transform>(part).unwrap();
            let head = transform(rig.segments[0]);
            let pitch = (head.rotation * Vec3::Z).y.abs();
            let gaps: Vec<_> = rig
                .segments
                .windows(2)
                .map(|pair| {
                    transform(pair[0])
                        .translation
                        .distance(transform(pair[1]).translation)
                })
                .collect();
            if pitch > 0.10 || gaps.iter().any(|gap| !(0.065..0.071).contains(gap)) {
                failures.push(format!("{model:?} build={build}: skull pitch={pitch:.3}, first link={:.5}, max link={:.5}", gaps[0], gaps.iter().copied().fold(0.0, f32::max)));
            }
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

#[test]
fn raised_serpents_enter_and_leave_a_bite_without_resetting_the_neck() {
    // Quiet suppresses incidental rearing, but not a rattlesnake's warning.
    // The ordinary snake is sampled near the top of its separate idle rear.
    for (model, quiet) in [
        (CreatureModel::Rattlesnake, true),
        (CreatureModel::Snake, false),
    ] {
        let (mut app, actor) = animate_look(Look::of(model, 49), 12, |_| Vec3::ZERO);
        {
            let mut anim = app.world_mut().get_mut::<Anim>(actor).unwrap();
            anim.seed = 0.0;
            anim.time = 4.70;
            anim.quiet = quiet;
        }
        let head = app.world().get::<Rig>(actor).unwrap().segments[0];
        let at = |app: &App| app.world().get::<Transform>(head).unwrap().translation;
        app.update();
        let ready = at(&app);
        app.world_mut()
            .get_mut::<Anim>(actor)
            .unwrap()
            .act(Move::Strike);
        app.update();
        let start = at(&app);
        assert!(
            (start.y - ready.y).abs() < 0.060,
            "{model:?} head snaps on bite entry: {ready:?} to {start:?}"
        );
        let mut last = start;
        let mut front: f32 = last.z;
        for frame in 0..54 {
            let was_active = app.world().get::<Anim>(actor).unwrap().action.is_some();
            app.update();
            let at_now = at(&app);
            front = front.max(at_now.z);
            let active = app.world().get::<Anim>(actor).unwrap().action.is_some();
            if was_active && !active {
                assert!(
                    (at_now.y - last.y).abs() < 0.060,
                    "{model:?} head snaps on bite exit: {last:?} to {at_now:?}"
                );
            }
            assert!(at_now.is_finite(), "{model:?} at {frame}");
            last = at_now;
        }
        assert!(front > 0.80, "{model:?} still lunges into the bite");
        assert!(last.y > 0.14, "{model:?} resumes its raised rest shape");
    }
}

#[test]
fn serpent_bite_straightens_both_bends_without_dragging_the_tail() {
    for style in [Style::Snake, Style::Rattlesnake] {
        let warning = f32::from(u8::from(style == Style::Rattlesnake));
        let points = |gather: f32, strike: f32| {
            SnakeLivePath {
                neck_lift: (0.24_f32 * gather + 0.13 * strike).max(SNAKE_WARNING_LIFT * warning),
                warning,
                gather,
                strike,
                ..default()
            }
            .points(style, SNAKE)
            .collect::<Vec<_>>()
        };
        let coil = points(1., 0.);
        let hit = points(0., 1.);
        assert!(coil[6].x * coil[14].x < -0.01, "opposing bends");
        assert!(hit[0].z - coil[0].z > 0.32);
        assert!(hit[SNAKE - 1].distance(coil[SNAKE - 1]) < 0.12);
        for step in 0..=20 {
            let t = step as f32 / 20.;
            let spine = points(1. - t, t);
            for pair in spine.windows(2) {
                assert!((pair[0].distance(pair[1]) - 0.068).abs() < 1e-5);
            }
        }
    }
}

#[test]
fn rattlesnake_default_rest_has_an_extended_body_with_a_raised_head_and_rattle() {
    for quiet in [false, true] {
        for build in 0..3 {
            let look = Look::with_choice(
                CreatureModel::Rattlesnake,
                42,
                Some(Variant { build, ..default() }),
            );
            let (mut app, root) = animate_look(look, 12, |_| Vec3::ZERO);
            app.world_mut().get_mut::<Anim>(root).unwrap().quiet = quiet;
            app.update();
            let world = app.world();
            let rig = world.get::<Rig>(root).unwrap();
            let points: Vec<_> = rig
                .segments
                .iter()
                .map(|e| world.get::<Transform>(*e).unwrap().translation)
                .collect();
            let head = points[0];
            let tail = points[points.len() - 1];
            assert!(head.with_y(0.0).distance(tail.with_y(0.0))>0.85,
                "build={build} quiet={quiet}: default rest curls the body into a coil: head={head:?},tail={tail:?}");
            for segment in points.windows(2) {
                assert!(
                    (0.045..0.078).contains(&segment[0].distance(segment[1])),
                    "extended segments must remain connected"
                );
            }
            assert!(
                head.y > points[10].y + 0.09,
                "head stays raised over the extended body"
            );
            assert!(tail.y > points[14].y + 0.04, "warning rattle stays lifted");
        }
    }
}

#[test]
fn raised_snake_does_not_snap_down_at_the_start_of_death() {
    for motion in [
        DeathMotion::Collapse,
        DeathMotion::Stagger,
        DeathMotion::Dramatic,
    ] {
        let (mut app, actor) = animate_look(Look::of(CreatureModel::Snake, 23), 12, |_| Vec3::ZERO);
        {
            let mut anim = app.world_mut().get_mut::<Anim>(actor).unwrap();
            anim.seed = 0.0;
            anim.time = 4.72;
        }
        let head = app.world().get::<Rig>(actor).unwrap().segments[0];
        let at = |app: &App| app.world().get::<Transform>(head).unwrap().translation;
        app.update();
        let ready = at(&app);
        assert!(ready.y > 0.24, "fixture must begin raised: {ready:?}");
        app.world_mut()
            .get_mut::<Anim>(actor)
            .unwrap()
            .preview_death(motion);
        app.update();
        let entry = at(&app);
        assert!(
            (entry.y - ready.y).abs() < 0.05,
            "{motion:?}: raised head snapped at death entry: {ready:?} to {entry:?}"
        );
        let mut prior = entry;
        for _ in 0..8 {
            app.update();
            let head = at(&app);
            assert!(
                (head.y - prior.y).abs() < 0.05,
                "{motion:?}: abrupt neck step from {prior:?} to {head:?}"
            );
            prior = head;
        }
        for _ in 0..200 {
            app.update();
        }
        let settled = at(&app);
        assert!(settled.y < ready.y - 0.06);
        assert_eq!(app.world().get::<Anim>(actor).unwrap().dead, Some(1.0));
    }
}

#[test]
fn serpents_retract_the_tongue_while_biting_and_resume_tasting() {
    let bite = Move::for_ability("rogue.venomous_bite", None);
    for model in [CreatureModel::Snake, CreatureModel::Rattlesnake] {
        let (mut app, root) = animate_look(Look::of(model, 42), 2, |_| Vec3::ZERO);
        let rig = app.world().get::<Rig>(root).unwrap();
        let tongue = rig.joint(J::Snout).unwrap();
        let mut sample = |action| {
            let mut anim = app.world_mut().get_mut::<Anim>(root).unwrap();
            // Start the taste clock near its peak for every sample. The
            // tongue must yield to the bite even when the idle clocks align.
            anim.time = (1.0 + (0.03 - anim.seed).rem_euclid(1.0)) / 0.45;
            anim.action = action;
            app.update();
            app.world().get::<Transform>(tongue).unwrap().scale.z
        };
        assert!(sample(None) > 0.70, "{model:?}: resting taste setup");
        for phase in [bite.impact() - 0.08, bite.impact(), bite.impact() + 0.15] {
            let extension = sample(Some((bite, phase)));
            assert!(
                extension < 0.02,
                "{model:?}: tongue extended during bite at {phase}: {extension}"
            );
        }
        assert!(sample(None) > 0.70, "{model:?}: tasting after recovery");
    }
}

#[test]
fn rattlesnake_releases_an_interrupted_bite_into_the_fall() {
    let bite = Move::for_ability("rogue.venomous_bite", None);
    for (motion, face_corridor) in [
        (DeathMotion::Collapse, false),
        (DeathMotion::Stagger, false),
        (DeathMotion::Dramatic, false),
        (DeathMotion::Collapse, true),
    ] {
        let (mut app, root) =
            animate_look(Look::of(CreatureModel::Rattlesnake, 42), 12, |_| Vec3::ZERO);
        app.world_mut().get_mut::<Anim>(root).unwrap().act(bite);
        for _ in 0..16 {
            app.update();
        }
        let rig = app.world().get::<Rig>(root).unwrap();
        let (head, tail) = (rig.segments[0], *rig.segments.last().unwrap());
        let at =
            |app: &App| [head, tail].map(|e| app.world().get::<Transform>(e).unwrap().translation);
        let mut prior = at(&app);
        assert!(prior[0].z > 0.81, "fixture must begin at bite contact");
        app.world_mut()
            .get_mut::<Anim>(root)
            .unwrap()
            .start_death(motion, face_corridor);
        for step in 0..28 {
            app.update();
            let points = at(&app);
            for (old, new) in prior.into_iter().zip(points) {
                assert!(
                    old.distance(new) < 0.052,
                    "{motion:?} facing={face_corridor} step {step}: {old:?} snapped to {new:?}"
                );
            }
            prior = points;
        }
        for _ in 0..230 {
            app.update();
        }
        assert_eq!(app.world().get::<Anim>(root).unwrap().dead, Some(1.0));
        assert!(
            (at(&app)[0].y - snake_ground_height(0, 2.6, Style::Rattlesnake)).abs() < 1.0e-6,
            "interrupted bite must settle at the normal rolled head height"
        );
    }
}

#[test]
fn rattlesnake_warning_rattle_winds_down_instead_of_snapping_straight_on_death() {
    let look = Look::of(CreatureModel::Rattlesnake, 42);
    let tail = |app: &App, root: Entity| {
        let world = app.world();
        let rig = world.get::<Rig>(root).unwrap();
        let [before, tip] = rig.segments.last_chunk::<2>().unwrap();
        let before = world.get::<Transform>(*before).unwrap();
        let tip = world.get::<Transform>(*tip).unwrap();
        // Compare the rattle relative to its visible tail, not the tail's
        // separate tilt as the snake lowers the raised warning pose.
        let along = (before.translation - tip.translation).normalize();
        Quat::from_rotation_arc(Vec3::Z, along).inverse() * tip.rotation
    };
    for motion in [
        DeathMotion::Collapse,
        DeathMotion::Stagger,
        DeathMotion::Dramatic,
    ] {
        let (mut living, live) = animate_look(look.clone(), 12, |_| Vec3::ZERO);
        let (mut falling, dead) = animate_look(look.clone(), 12, |_| Vec3::ZERO);
        let (mut quiet, silent) = animate_look(look.clone(), 12, |_| Vec3::ZERO);
        for (app, root) in [
            (&mut living, live),
            (&mut falling, dead),
            (&mut quiet, silent),
        ] {
            // Start in the middle of a visible rattle swing, not at the
            // neutral crossing where an abrupt stop would be unobservable.
            app.world_mut().get_mut::<Anim>(root).unwrap().time = 0.32;
        }
        quiet.world_mut().get_mut::<Anim>(silent).unwrap().quiet = true;
        for (app, root) in [(&mut falling, dead), (&mut quiet, silent)] {
            app.world_mut()
                .get_mut::<Anim>(root)
                .unwrap()
                .preview_death(motion);
        }
        living.update();
        falling.update();
        quiet.update();
        let expected = tail(&living, live);
        assert!(
            expected.angle_between(tail(&quiet, silent)) > 0.14,
            "fixture must witness active warning movement"
        );
        let snap = expected.angle_between(tail(&falling, dead));
        assert!(
            snap < 0.050,
            "{motion:?}: warning rattle snapped {snap:.3} radians at death"
        );
        for _ in 0..44 {
            falling.update();
            quiet.update();
        }
        assert!(
            tail(&falling, dead).angle_between(tail(&quiet, silent)) < 0.006,
            "the warning motion must fade back to the authored fall"
        );
    }
}

/// A continuous skin can cross every articulated band without exposing the
/// overlapping ellipsoid ends. The warning rattle remains separate.
#[test]
fn serpent_trunk_is_one_connected_articulated_skin() {
    use bevy::mesh::skinning::{SkinnedMesh, SkinnedMeshInverseBindposes};

    for model in [CreatureModel::Snake, CreatureModel::Rattlesnake] {
        let (mut world, rig, _, meshes) = spawn_one(&Look::of(model, 42));
        let count = if model == CreatureModel::Rattlesnake {
            SNAKE - 3
        } else {
            SNAKE
        };
        let mut query = world.query::<(&Mesh3d, &SkinnedMesh)>();
        let skins: Vec<_> = query
            .iter(&world)
            .filter(|(_, skin)| skin.joints.as_slice() == &rig.segments[..count])
            .collect();
        let rigid_bands: usize = rig.segments[1..count]
            .iter()
            .map(|&joint| {
                world.get::<Children>(joint).map_or(0, |children| {
                    children
                        .iter()
                        .filter(|entity| world.get::<Mesh3d>(*entity).is_some())
                        .count()
                })
            })
            .sum();
        assert_eq!(
            (skins.len(), rigid_bands),
            (1, 0),
            "{model:?}: trunk must draw as one articulated skin, not independently overlapping bands"
        );
        let (handle, skin) = skins[0];
        let mesh = meshes.get(&handle.0).unwrap();
        for &joint in &rig.segments[1..count] {
            assert!(world
                .get::<crate::picking::AuthoredPickBounds>(joint)
                .is_some());
            assert!(world.get::<bevy::camera::primitives::Aabb>(joint).is_some());
        }
        // Check an oriented, watertight connected skin rather than just a
        // single mesh handle containing unrelated closed pieces.
        let positions = mesh
            .attribute(Mesh::ATTRIBUTE_POSITION)
            .unwrap()
            .as_float3()
            .unwrap();
        let key = |p: [f32; 3]| p.map(|x| (x * 1_000_000.0).round() as i32);
        let mut edges = std::collections::BTreeMap::new();
        let mut neighbors =
            std::collections::BTreeMap::<[i32; 3], std::collections::BTreeSet<[i32; 3]>>::new();
        let corners: Vec<_> = mesh.indices().unwrap().iter().collect();
        for face in corners.as_chunks::<3>().0 {
            let [a, b, c] = face.map(|i| key(positions[i]));
            for (a, b) in [(a, b), (b, c), (c, a)] {
                neighbors.entry(a).or_default().insert(b);
                neighbors.entry(b).or_default().insert(a);
                let (pair, sign) = if a < b { ((a, b), 1) } else { ((b, a), -1) };
                let entry = edges.entry(pair).or_insert((0, 0));
                entry.0 += 1;
                entry.1 += sign;
            }
        }
        assert!(
            edges.values().all(|v| *v == (2, 0)),
            "{model:?}: closed and oriented trunk"
        );
        let mut stack = vec![*neighbors.keys().next().unwrap()];
        let mut visited = std::collections::BTreeSet::new();
        while let Some(p) = stack.pop() {
            if visited.insert(p) {
                stack.extend(neighbors[&p].iter().copied());
            }
        }
        assert_eq!(
            visited.len(),
            neighbors.len(),
            "{model:?}: one connected trunk"
        );
        let bindposes = world.resource::<Assets<SkinnedMeshInverseBindposes>>();
        let bind = bindposes.get(&skin.inverse_bindposes).unwrap();
        assert_eq!(bind.len(), count);
        let Some(VertexAttributeValues::Float32x4(weights)) =
            mesh.attribute(Mesh::ATTRIBUTE_JOINT_WEIGHT)
        else {
            panic!("trunk skin weights");
        };
        let Some(VertexAttributeValues::Uint16x4(indices)) =
            mesh.attribute(Mesh::ATTRIBUTE_JOINT_INDEX)
        else {
            panic!("trunk skin indices");
        };
        assert_eq!(weights.len(), indices.len());
        assert!(weights.iter().zip(indices).all(|(w, i)| {
            w.iter().all(|v| v.is_finite() && *v >= 0.0)
                && (w.iter().sum::<f32>() - 1.0).abs() < 1e-5
                && i.iter().all(|&j| usize::from(j) < count)
        }));
        for joint in 0..count {
            assert!(
                weights.iter().zip(indices).any(|(w, i)| w
                    .iter()
                    .zip(i)
                    .any(|(&w, &i)| { usize::from(i) == joint && w >= 0.99 })),
                "{model:?}: missing actual fixed section for joint {joint}"
            );
        }
    }
}

#[test]
fn serpent_continuous_skin_clears_floor_during_live_and_death_poses() {
    use crate::creatures::animation::DeathMotion;
    for (model, motion) in [
        (CreatureModel::Snake, Move::Strike),
        (CreatureModel::Rattlesnake, Move::Bite(Accent::Teal)),
    ] {
        let (mut app, root) = animate_look(Look::of(model, 42), 12, |_| Vec3::ZERO);
        let check = |app: &App, label: &str| {
            let world = app.world();
            let points = trunk_vertices(
                world,
                world.get::<Rig>(root).unwrap(),
                world.resource::<Assets<Mesh>>(),
            );
            assert!(points.len() > 1000 && points.iter().all(|p| p.is_finite()));
            let floor = points.iter().map(|p| p.y).fold(f32::INFINITY, f32::min);
            assert!(
                floor >= -0.015,
                "{model:?} {label}: trunk penetrates floor: {floor:.4}"
            );
        };
        check(&app, "rest");
        // Exercise the real walking wave, including a change in heading,
        // rather than evaluating only static animation-clock samples.
        for step in 0..48 {
            let t = step as f32 * 0.035;
            app.world_mut()
                .get_mut::<Transform>(root)
                .unwrap()
                .translation = Vec3::new(t.min(0.8), 0.0, (t - 0.8).max(0.0));
            app.update();
            check(&app, "slither");
        }
        for _ in 0..24 {
            app.update();
        }
        for phase in [
            0.12,
            0.22,
            motion.impact() - 0.10,
            motion.impact(),
            0.8,
            0.95,
        ] {
            app.world_mut().get_mut::<Anim>(root).unwrap().action =
                Some((motion, phase - 0.016 / motion.duration()));
            app.update();
            check(&app, "bite");
        }
        for death in [
            DeathMotion::Collapse,
            DeathMotion::Stagger,
            DeathMotion::Dramatic,
        ] {
            app.world_mut()
                .get_mut::<Anim>(root)
                .unwrap()
                .preview_death(death);
            for step in 0..=16 {
                app.world_mut().get_mut::<Anim>(root).unwrap().dead =
                    Some((step as f32 / 16.0 - 0.016 / death.duration()).max(0.0));
                app.update();
                check(&app, &format!("{death:?} step {step}"));
            }
        }
    }
}
