//! The true form needs a substantial maw and sculpted shell, rather than a
//! small turtle head in front of a smooth, painted dome.
use super::*;
use crate::creatures::rogue_tests::{points_under, spawn_one};
use crate::sdf::Shape::Ellipsoid;
use bevy::mesh::VertexAttributeValues;
use std::collections::{BTreeMap, BTreeSet};

fn bounds(points: &[Vec3]) -> (Vec3, Vec3) {
    assert!(!points.is_empty());
    points.iter().fold(
        (Vec3::splat(f32::INFINITY), Vec3::splat(f32::NEG_INFINITY)),
        |(low, high), p| (low.min(*p), high.max(*p)),
    )
}

// Only the joint's directly attached mesh children: a head's lower jaw remains
// an independent articulated part, and the body query excludes its limbs.
type PaintedFace = ([Vec3; 3], [Vec3; 3]);

fn direct_faces(world: &World, meshes: &Assets<Mesh>, joint: Entity) -> Vec<PaintedFace> {
    let mut faces = Vec::new();
    for child in world.get::<Children>(joint).unwrap().iter() {
        let Some(mesh) = world.get::<Mesh3d>(child).and_then(|m| meshes.get(&m.0)) else {
            continue;
        };
        let Some(VertexAttributeValues::Float32x3(points)) =
            mesh.attribute(Mesh::ATTRIBUTE_POSITION)
        else {
            panic!("positions");
        };
        let Some(VertexAttributeValues::Float32x4(colors)) = mesh.attribute(Mesh::ATTRIBUTE_COLOR)
        else {
            panic!("pigments");
        };
        let transform = world.get::<Transform>(child).unwrap().compute_affine();
        let indices: Vec<_> = mesh.indices().unwrap().iter().collect();
        for tri in indices.as_chunks::<3>().0 {
            faces.push((
                tri.map(|i| transform.transform_point3(Vec3::from_array(points[i]))),
                tri.map(|i| Vec3::from_array(colors[i][..3].try_into().unwrap())),
            ));
        }
    }
    faces
}

fn painted_faces(
    world: &World,
    meshes: &Assets<Mesh>,
    joint: Entity,
    pigment: Vec3,
) -> Vec<[Vec3; 3]> {
    let c = Color::srgb(pigment.x, pigment.y, pigment.z).to_linear();
    let target = Vec3::new(c.red, c.green, c.blue);
    direct_faces(world, meshes, joint)
        .into_iter()
        .filter_map(|(face, pigments)| {
            pigments
                .iter()
                .all(|c| c.distance(target) < 1e-5)
                .then_some(face)
        })
        .collect()
}

#[test]
fn xeroc_true_form_has_a_large_fanged_maw_and_substantial_lower_jaw() {
    let mut failures = Vec::new();
    for build in 0..3 {
        let look = Look::with_choice(
            CreatureModel::Xeroc,
            42,
            Some(Variant { build, ..default() }),
        );
        let (world, rig, _, meshes) = spawn_one(&look);
        let head = rig.joint(J::Head).unwrap();
        let jaw = rig.joint(J::Jaw).unwrap();
        let (low, high) = bounds(&points_under(&world, &meshes, head));
        let (jaw_low, jaw_high) = bounds(&points_under(&world, &meshes, jaw));
        let fangs: Vec<_> = painted_faces(&world, &meshes, head, BONE)
            .into_iter()
            .flatten()
            .collect();
        let (fang_low, fang_high) = bounds(&fangs);
        let size = high - low;
        let jaw_size = jaw_high - jaw_low;
        let fang_size = fang_high - fang_low;
        if size.x < 0.48
            || size.y < 0.32
            || size.y / size.x < 0.62
            || jaw_size.x < size.x * 0.72
            || jaw_size.y < 0.09
            || fang_size.x < 0.35
            || fang_size.y < 0.09
        {
            failures.push(format!(
                "build={build}: head={size:?}, jaw={jaw_size:?}, upper fang arch={fang_size:?}"
            ));
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

#[test]
fn xeroc_lower_fangs_emerge_above_the_mouth_pad_across_the_lip() {
    let look = Look::of(CreatureModel::Xeroc, 42);
    let (world, rig, _, meshes) = spawn_one(&look);
    let points: Vec<_> = painted_faces(&world, &meshes, rig.joint(J::Jaw).unwrap(), BONE)
        .into_iter()
        .flatten()
        .filter(|p| p.y > 0.025)
        .collect();
    assert!(
        !points.is_empty(),
        "lower fangs are buried in the mouth pad"
    );
    let (low, high) = bounds(&points);
    assert!(
        high.x - low.x > 0.32,
        "exposed fangs must span the lip, not one central tooth"
    );
}

fn connected_faces(faces: &[PaintedFace]) -> Vec<Vec<PaintedFace>> {
    let key = |p: Vec3| p.to_array().map(|v| (v * 100_000.0).round() as i32);
    let mut at_vertex: BTreeMap<[i32; 3], Vec<usize>> = BTreeMap::new();
    for (i, (tri, _)) in faces.iter().enumerate() {
        for p in tri {
            at_vertex.entry(key(*p)).or_default().push(i);
        }
    }
    let mut seen = BTreeSet::new();
    let mut groups = Vec::new();
    for start in 0..faces.len() {
        if !seen.insert(start) {
            continue;
        }
        let mut pending = vec![start];
        let mut component = Vec::new();
        while let Some(i) = pending.pop() {
            component.push(faces[i]);
            for p in faces[i].0 {
                for next in &at_vertex[&key(p)] {
                    if seen.insert(*next) {
                        pending.push(*next);
                    }
                }
            }
        }
        groups.push(component);
    }
    groups
}

#[test]
fn xeroc_shell_has_broad_raised_overlapping_armor_masses() {
    let look = Look::of(CreatureModel::Xeroc, 42);
    let (world, rig, _, meshes) = spawn_one(&look);
    // Identify physical scutes by connected geometry, not by a single
    // exact pigment; a painted dome still cannot satisfy this contract.
    let faces = direct_faces(&world, &meshes, rig.joint(J::Body).unwrap());
    assert!(
        !faces.is_empty(),
        "Xeroc needs physical shell plates, not painted seams"
    );
    let mut broad = 0;
    let mut left = 0;
    let mut right = 0;
    let mut graded = 0;
    for component in connected_faces(&faces) {
        let points: Vec<_> = component.iter().flat_map(|f| f.0).collect();
        let brightness = component
            .iter()
            .flat_map(|f| f.1)
            .fold((f32::INFINITY, 0.0_f32), |(low, high), c| {
                (low.min(c.length()), high.max(c.length()))
            });
        let (low, high) = bounds(&points);
        let size = high - low;
        // Exclude the much larger connected shell support and underside.
        // Each scute remains a low raised, broad armor mass.
        if size.x.max(size.z) >= 0.12
            && size.x.max(size.z) < 0.50
            && size.y >= 0.012
            && (low.y + high.y) * 0.5 > 0.025
        {
            broad += 1;
            graded += usize::from(brightness.1 - brightness.0 > 0.025);
            left += usize::from((low.x + high.x) * 0.5 < -0.03);
            right += usize::from((low.x + high.x) * 0.5 > 0.03);
        }
    }
    assert!(
        broad >= 5 && left >= 2 && right >= 2,
        "shell plates must cover both shoulders and flanks: broad={broad}, left/right={left}/{right}"
    );
    assert_eq!(
        graded, broad,
        "raised scutes need a visible rim-to-crown pigment gradient"
    );
}

#[test]
fn xeroc_forehead_scute_rims_follow_the_curved_skull_instead_of_floating() {
    let look = Look::of(CreatureModel::Xeroc, 42);
    let (world, rig, _, meshes) = spawn_one(&look);
    let faces = direct_faces(&world, &meshes, rig.joint(J::Head).unwrap());
    let proportion = storybook_part(Plan::Quadruped, J::Head);
    // Scutes are broad closed raised components, not a pigment constant.
    // Filter the independent component geometry rather than teeth or eyes.
    let plates: Vec<_> = connected_faces(&faces)
        .into_iter()
        .filter(|component| {
            let points: Vec<_> = component
                .iter()
                .flat_map(|f| f.0)
                .map(|p| p / proportion)
                .collect();
            let (low, high) = bounds(&points);
            let size = high - low;
            size.x.max(size.z) > 0.12 && size.x.max(size.z) < 0.40 && size.y > 0.01 && low.y > 0.04
        })
        .collect();
    assert_eq!(plates.len(), 3, "forehead retains three physical scutes");
    for plate in &plates {
        let (low, high) = plate
            .iter()
            .flat_map(|f| f.1)
            .fold((f32::INFINITY, 0.0_f32), |(low, high), c| {
                (low.min(c.length()), high.max(c.length()))
            });
        assert!(
            high - low > 0.025,
            "seated scute needs raised material relief"
        );
    }
    let skull = Ellipsoid(Vec3::new(0.0, 0.07, 0.0), Vec3::new(0.265, 0.21, 0.205));
    // Test the front rims, not their raised crowns (which are behind the
    // brow). An open scute should not appear to float above the face.
    let forward_rims: Vec<_> = plates
        .into_iter()
        .flatten()
        .flat_map(|face| face.0)
        .map(|p| p / proportion)
        .filter(|p| p.z > 0.045 && p.y > 0.14)
        .collect();
    assert!(!forward_rims.is_empty(), "the scutes still shade the brow");
    let gap = forward_rims
        .iter()
        .map(|&p| skull.distance(p))
        .fold(0.0, f32::max);
    assert!(
        gap < 0.02,
        "front scute rim floats {gap:.3} above the skull"
    );
}

#[test]
fn xeroc_mouth_pigment_follows_the_carved_interior_not_the_outer_cheeks() {
    let look = Look::of(CreatureModel::Xeroc, 42);
    let (world, rig, _, meshes) = spawn_one(&look);
    let head = rig.joint(J::Head).unwrap();
    let proportion = storybook_part(Plan::Quadruped, J::Head);
    // Independent witness of the authored exterior and cavity. The outer
    // cheek samples deliberately exclude the smooth lip junction.
    let exterior = Ellipsoid(Vec3::new(0.0, 0.07, 0.0), Vec3::new(0.265, 0.21, 0.205));
    let cavity = Ellipsoid(Vec3::new(0.0, -0.015, 0.16), Vec3::new(0.215, 0.185, 0.19));
    let pigment = |rgb: Vec3| {
        let linear = Color::srgb(rgb.x, rgb.y, rgb.z).to_linear();
        Vec3::new(linear.red, linear.green, linear.blue).normalize_or_zero()
    };
    let skin = pigment(look.skin);
    let mouth = pigment(look.trim);
    let mut samples = [0; 2];
    let mut painted_mouth = [0; 2];
    for child in world.get::<Children>(head).unwrap().iter() {
        let Some(mesh) = world.get::<Mesh3d>(child).and_then(|m| meshes.get(&m.0)) else {
            continue;
        };
        let Some(VertexAttributeValues::Float32x3(points)) =
            mesh.attribute(Mesh::ATTRIBUTE_POSITION)
        else {
            panic!("head points")
        };
        let Some(VertexAttributeValues::Float32x4(colors)) = mesh.attribute(Mesh::ATTRIBUTE_COLOR)
        else {
            panic!("head pigments")
        };
        let transform = world.get::<Transform>(child).unwrap().compute_affine();
        for (&point, &color) in points.iter().zip(colors) {
            let p = transform.transform_point3(Vec3::from_array(point)) / proportion;
            let color = Vec3::new(color[0], color[1], color[2]).normalize_or_zero();
            let ds = color.distance(skin);
            let dm = color.distance(mouth);
            if ds.min(dm) > 0.08 {
                continue; // Separate eyes, teeth and scute geometry.
            }
            let outer = exterior.distance(p);
            let inner = cavity.distance(p);
            let band = if outer.abs() < 0.012
                && inner > 0.018
                && p.x.abs() > 0.14
                && p.z > 0.0
                && p.y < 0.16
            {
                0
            } else if outer < -0.035 && inner.abs() < 0.013 {
                1
            } else {
                continue;
            };
            samples[band] += 1;
            painted_mouth[band] += usize::from(dm < ds);
        }
    }
    assert!(
        samples.iter().all(|&n| n > 20),
        "insufficient emitted cheek/cavity samples: {samples:?}"
    );
    eprintln!("shell/cavity samples={samples:?}, red={painted_mouth:?}");
    assert_eq!(
        painted_mouth[0], 0,
        "mouth pigment leaks onto the exterior cheek"
    );
    assert!(
        painted_mouth[1] * 4 >= samples[1] * 3,
        "deep mouth must retain its inner color"
    );
}
