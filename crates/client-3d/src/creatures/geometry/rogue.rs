//! The Rogue scenario's own monsters, drawn from the maintainer's concept
//! sheets: people-like kinds dressed on the shared humanoid recipe, winged
//! fliers, four-legged beasts and aberrations, and a rooted flytrap.
//!
//! Every recipe composes the same sculpting helpers, joints and Storybook
//! proportions as the rest of the cast. Nothing here decides what the server
//! has not disclosed: a bat is drawn on the wing because it is a bat.
use super::beast_parts::{FangArc, LeafBlade, ShellFinish, ShellPlate};
use super::feather_parts::{root_on_support, vane};
use super::membrane_parts::{ArticulatedFan, MembraneFan, SpokeSkin};
use super::ornament_parts::leaf;
use super::surface::pigment_edge;
use super::*;
use crate::creatures::anatomy::LimbMass;
use crate::sdf::{Sculpt, Shape::*};
use bevy::{
    camera::primitives::Aabb,
    mesh::skinning::{SkinnedMesh, SkinnedMeshInverseBindposes},
};

#[cfg(test)]
mod feather_tests {
    use super::*;

    fn triangles(scale: f32) -> Vec<[Vec3; 3]> {
        let mut parts = Parts::default();
        parts.soften();
        vane(
            &mut parts.matte,
            Vec3::ZERO,
            Vec3::Z,
            0.4 * scale,
            0.06 * scale,
            Vec3::X,
            Vec3::ONE,
            Some(Vec3::splat(0.2)),
        );
        mesh_triangles(parts)
    }

    fn mesh_triangles(parts: Parts) -> Vec<[Vec3; 3]> {
        let mut materials = Assets::<StandardMaterial>::default();
        let mut meshes = Assets::<Mesh>::default();
        let model = parts.finish(
            &mut meshes,
            &crate::props::PropMaterials::new(&mut materials),
        );
        let mesh = meshes.get(&model.parts[0].mesh).unwrap();
        let Some(bevy::mesh::VertexAttributeValues::Float32x3(positions)) =
            mesh.attribute(Mesh::ATTRIBUTE_POSITION)
        else {
            panic!("feather positions")
        };
        let indices: Vec<usize> = mesh.indices().unwrap().iter().collect();
        indices
            .as_chunks::<3>()
            .0
            .iter()
            .map(|t| [t[0], t[1], t[2]].map(|i| Vec3::from(positions[i])))
            .collect()
    }

    #[test]
    fn covert_rows_mirror_with_both_flight_and_folded_wings() {
        use std::collections::BTreeSet;
        for folded in [false, true] {
            let points = |side: f32| {
                let mut parts = Parts::default();
                let (wrist, chord, outward, width) = if folded {
                    (
                        Vec3::new(side * 0.1, 0.1, -0.24),
                        Vec3::new(side * 0.45, -0.55, -0.7),
                        Vec3::X * side,
                        0.042,
                    )
                } else {
                    (
                        Vec3::new(side * 0.3, 0.04, -0.03),
                        Vec3::new(side * 0.15, -0.04, -1.0),
                        Vec3::Y,
                        0.032,
                    )
                };
                covert_rows(&mut parts.matte, wrist, chord, outward, width, BONE);
                mesh_triangles(parts)
                    .iter()
                    .flatten()
                    .map(|v| {
                        let v = *v * Vec3::new(side, 1.0, 1.0);
                        assert!(v.is_finite());
                        v.to_array().map(|x| (x * 100_000.0).round() as i32)
                    })
                    .collect::<BTreeSet<_>>()
            };
            let left = points(1.0);
            assert!(!left.is_empty());
            assert_eq!(
                left,
                points(-1.0),
                "layered feathers follow both mirrored wing frames"
            );
        }
    }

    #[test]
    fn kestrel_coverts_enter_the_actual_feather_bed() {
        for side in [-1.0, 1.0] {
            let wrist = Vec3::new(side * 0.3, 0.04, -0.03);
            let chord = Vec3::new(side * 0.15, -0.04, -1.0).normalize();
            let normal = wrist.normalize().cross(chord).normalize() * side;
            let mut parts = Parts::default();
            kestrel_feather_bed(&mut parts.matte, wrist, BONE);
            let bed = mesh_triangles(parts);

            // Sample both rows over the central wing, clear of the shoulder
            // and wrist. A vertical line through each root must meet the
            // real bed mesh on both sides, not just its nominal bounds.
            for row in 0..2 {
                for k in 1..4 {
                    let t = (k as f32 + row as f32 * 0.5) / 5.0;
                    let [height, depth] = (covert_root(row, k) * 0.032).to_array();
                    let root = wrist * t + normal * height + chord * depth;
                    let mut bottom = f32::INFINITY;
                    let mut top = f32::NEG_INFINITY;
                    for tri in &bed {
                        let [a, b, c] = tri.map(|v| v - root);
                        let project = |v: Vec3| Vec2::new(v.x, v.z);
                        let ab = project(b - a);
                        let ac = project(c - a);
                        let area = ab.perp_dot(ac);
                        if area.abs() < 1e-8 {
                            continue;
                        }
                        let bc = -project(a);
                        let u = bc.perp_dot(ac) / area;
                        let v = ab.perp_dot(bc) / area;
                        if u >= 0.0 && v >= 0.0 && u + v <= 1.0 {
                            let hit = a.y + (b.y - a.y) * u + (c.y - a.y) * v;
                            bottom = bottom.min(hit);
                            top = top.max(hit);
                        }
                    }
                    assert!(
                        bottom <= 0.0 && top >= 0.0,
                        "{side}/{row}/{k}: root must seat in the emitted bed, y interval {bottom}..{top}"
                    );
                }
            }
        }
    }

    #[test]
    fn folded_primary_fans_mirror_across_the_body() {
        use std::collections::BTreeSet;
        let points = |side: f32| {
            let mut parts = Parts::default();
            parts.soften();
            folded_primaries(&mut parts.matte, side, BONE);
            mesh_triangles(parts)
                .iter()
                .flatten()
                .map(|v| {
                    let v = *v * Vec3::new(side, 1.0, 1.0);
                    assert!(v.is_finite());
                    v.to_array().map(|x| (x * 100_000.0).round() as i32)
                })
                .collect::<BTreeSet<_>>()
        };
        let left = points(1.0);
        let right = points(-1.0);
        assert!(!left.is_empty());
        assert!(
            left == right,
            "folded primary fans must reflect across X without changing their Y/Z feather planes; {} points differ",
            left.symmetric_difference(&right).count()
        );
    }

    #[test]
    fn feather_tip_converges_to_a_point_with_a_progressive_taper() {
        let triangles = triangles(1.0);
        let points: Vec<Vec3> = triangles.iter().flatten().copied().collect();
        let tip: Vec<Vec3> = points
            .iter()
            .copied()
            .filter(|v| v.z > 0.4 - 1e-6)
            .collect();
        assert!(!tip.is_empty(), "the feather reaches its authored length");
        let tip_width = tip.iter().map(|v| v.x.abs()).fold(0.0, f32::max);
        assert!(
            tip_width < 1e-5,
            "a quill ends at a point, not a blunt cap: {tip_width}"
        );
        let end_width = points
            .iter()
            .filter(|v| v.z > 0.36)
            .map(|v| v.x.abs())
            .fold(0.0, f32::max);
        let body_width = points.iter().map(|v| v.x.abs()).fold(0.0, f32::max);
        assert!(
            end_width < body_width * 0.35,
            "the final tenth narrows before reaching the point"
        );
    }

    #[test]
    fn feather_thickness_scales_with_its_vane() {
        let thickness = |scale| {
            triangles(scale)
                .iter()
                .flatten()
                .map(|v| v.y.abs() / scale)
                .fold(0.0, f32::max)
        };
        let ordinary = thickness(1.0);
        assert!(ordinary > 0.001, "the feather is a two-sided solid");
        for scale in [0.5, 2.0] {
            assert!(
                (thickness(scale) - ordinary).abs() < 1e-5,
                "small and large feathers retain their thickness proportions"
            );
        }
    }

    #[test]
    fn feather_shell_has_no_open_edges_or_degenerate_faces() {
        use std::collections::HashMap;
        let key = |p: Vec3| p.to_array().map(|x| (x * 1_000_000.0).round() as i32);
        let mut edges = HashMap::new();
        for triangle in triangles(1.0) {
            assert!(
                (triangle[1] - triangle[0])
                    .cross(triangle[2] - triangle[0])
                    .length()
                    > 1e-10
            );
            let ids = triangle.map(key);
            for (a, b) in [(0, 1), (1, 2), (2, 0)] {
                let pair = if ids[a] < ids[b] {
                    (ids[a], ids[b])
                } else {
                    (ids[b], ids[a])
                };
                *edges.entry(pair).or_insert(0) += 1;
            }
        }
        assert!(!edges.is_empty());
        assert!(
            edges.values().all(|&count| count == 2),
            "both faces, root and pointed tip form one closed shell"
        );
    }
}

// ---------------------------------------------------------------------------
// Shared pieces.

/// Where a pointed ear's tip reaches, folded back inside a hood or helm
/// when one covers the head so it never pokes through.
pub(in crate::creatures) fn ear_tip(l: &Look, tip: Vec3) -> Vec3 {
    if super::hooded(l) {
        Vec3::new(tip.x.min(EAR_UNDER_COVER), tip.y, tip.z)
    } else {
        tip
    }
}

/// How far a covered ear reaches to the side: inside the narrowest hood or
/// helm shell (about 0.128 across at the brim).
pub(in crate::creatures) const EAR_UNDER_COVER: f32 = 0.112;

/// A pointed ear rooted in the same lobe as the base skull. Exposed ears
/// share the compact cupped skin; the covered fit remains folded.
fn pointed_ear(p: &mut Parts, look: &Look, side: f32, tip: Vec3, width: f32) {
    let color = look.skin;
    let root = EarAnatomy::default().pointed_root(side);
    let tip = ear_tip(look, tip);
    let tip = Vec3::new(side * tip.x, tip.y, tip.z);
    if !super::hooded(look) {
        super::ear_parts::Pinna {
            root,
            tip,
            bend: Vec3::Y * 0.010,
            outward: Vec3::Z,
            half_width: width,
            depth: width * 0.42,
            thickness: 0.010,
            back_fullness: 0.0,
        }
        .emit_compact(&mut p.matte, color, color * Vec3::new(0.91, 0.67, 0.61));
        return;
    }
    // Keep the previously fitted shape inside closed headwear.
    let mid = root.lerp(tip, 0.45) + Vec3::Y * 0.01;
    let across = (tip - root).cross(Vec3::Z).normalize_or(Vec3::Y);
    let radii = [
        Vec2::new(width, 0.012),
        Vec2::new(width * 0.75, 0.01),
        Vec2::splat(0.002),
    ];
    p.matte
        .tube_framed(&[root, mid, tip], &radii, 8, &|_, _, _| color, Some(across));
    // A darker hollow inside the ear.
    let inner = [
        root + Vec3::X * side * 0.006,
        mid + Vec3::X * side * 0.006,
        tip.lerp(root, 0.2) + Vec3::X * side * 0.006,
    ];
    let radii = [
        Vec2::new(width * 0.55, 0.004),
        Vec2::new(width * 0.4, 0.004),
        Vec2::splat(0.0015),
    ];
    p.matte
        .tube_framed(&inner, &radii, 6, &|_, _, _| color * 0.72, Some(across));
}

#[cfg(test)]
mod pointed_ear_tests {
    use super::*;
    use std::collections::{BTreeMap, BTreeSet};

    #[test]
    fn nymph_anatomy_does_not_emit_removable_leaf_crown() {
        let native = Look::with_choice(
            CreatureModel::Nymph,
            17,
            Some(Variant {
                woman: true,
                ..default()
            }),
        );
        let mut covered = native.clone();
        let mut outfit = Outfit::worn(&native);
        outfit.head = Headwear::Helm;
        covered.outfit = Some(outfit);
        for look in [&native, &covered] {
            let mut actual = Parts::default();
            head_details(&mut actual, look);
            let mut ears = Parts::default();
            for side in [-1.0, 1.0] {
                pointed_ear(&mut ears, look, side, Vec3::new(0.15, 0.24, -0.05), 0.02);
            }
            assert!(ears.matte.surface_triangles().count() > 0);
            // Bare and covered ears intentionally have different topology.
            // Anatomy in either case must emit only those ears, not a crown.
            for (actual, expected) in actual.all_builders().into_iter().zip(ears.all_builders()) {
                assert!(actual.surface_triangles().eq(expected.surface_triangles()));
            }
        }
    }

    #[test]
    fn pointed_ears_are_single_connected_skins_not_separate_inserts() {
        for (tip, width) in [
            (Vec3::new(0.17, 0.215, -0.06), 0.026),
            (Vec3::new(0.24, 0.2, -0.08), 0.030),
            (Vec3::new(0.15, 0.24, -0.05), 0.020),
        ] {
            for side in [-1.0, 1.0] {
                let mut parts = Parts::default();
                let look = Look::of(CreatureModel::Orc, 42);
                pointed_ear(&mut parts, &look, side, tip, width);
                let key = |p: Vec3| p.to_array().map(|v| (v * 100_000.0).round() as i32);
                let faces: Vec<_> = parts.matte.surface_triangles().collect();
                assert!(faces.len() > 40);
                let mut neighbors = BTreeMap::<[i32; 3], Vec<usize>>::new();
                for (index, face) in faces.iter().enumerate() {
                    for &point in face {
                        neighbors.entry(key(point)).or_default().push(index);
                    }
                }
                let mut seen = BTreeSet::new();
                let mut pending = vec![0];
                while let Some(index) = pending.pop() {
                    if seen.insert(index) {
                        for point in faces[index] {
                            pending.extend(neighbors[&key(point)].iter().copied());
                        }
                    }
                }
                assert_eq!(
                    seen.len(),
                    faces.len(),
                    "pointed ear skin contains a separate interior insert: {tip:?}, side {side}"
                );
            }
        }
    }
}

/// A tusk curving up from the lower jaw.
fn tusk(p: &mut Parts, side: f32, height: f32, radius: f32) {
    let root = Vec3::new(side * 0.03, 0.074, 0.088);
    let path = [
        root,
        root + Vec3::new(side * 0.006, height * 0.55, 0.012),
        root + Vec3::new(side * 0.012, height, 0.006),
    ];
    let radii: [(f32, f32); 3] = [
        (radius, radius),
        (radius * 0.75, radius * 0.75),
        (0.002, 0.002),
    ];
    tube(&mut p.matte, &path, &radii, BONE);
}

/// A tied crest can finish in a narrow tail, compact gathered fall, wider
/// loose locks or a woven plait, sharing the fitted scalp and tie geometry.
#[derive(Clone, Copy)]
pub(super) enum TopknotStyle {
    Tied,
    Gathered,
    Wild,
    Braided,
}

impl TopknotStyle {
    fn crest_lanes(self) -> &'static [f32] {
        match self {
            Self::Braided => &[-2.0, -1.0, 0.0, 1.0, 2.0],
            _ => &[-1.0, 0.0, 1.0],
        }
    }
}

/// A shaved scalp with a combed crest, tie, and fitted tail.
pub(super) fn topknot(p: &mut Parts, l: &Look, style: TopknotStyle) {
    if !hair_shows(l) {
        return;
    }
    // Species hair uses the same resolved crown fit as ordinary hairstyles.
    // Only hair is mapped; ears, tusks and the face keep their own geometry.
    hair_envelope::emit(p, l, |p| authored_topknot_crown(p, l, style));
    hair_envelope::emit_refined(p, l, |p| authored_topknot_tail(p, l, style));
}

#[cfg(test)]
fn authored_topknot(p: &mut Parts, l: &Look, style: TopknotStyle) {
    authored_topknot_crown(p, l, style);
    authored_topknot_tail(p, l, style);
}

const TOPKNOT_SCALP_CENTER: Vec3 = Vec3::new(0.0, 0.205, -0.02);
const TOPKNOT_SCALP_RADII: Vec3 = Vec3::new(0.104, 0.093, 0.109);
const TOPKNOT_TIE: Vec3 = Vec3::new(0.0, 0.31, -0.08);
const TOPKNOT_TIE_RADII: Vec3 = Vec3::new(0.04, 0.035, 0.04);

/// Shaved hair has a soft transition into exposed skin, rather than a
/// uniform cap with an abrupt hairline over the forehead and temples.
fn topknot_scalp_pigment(skin: Vec3, hair: Vec3, radial: Vec3) -> Vec3 {
    let stubble = hair.lerp(skin, 0.55);
    skin.lerp(stubble, pigment_edge(radial.y, 0.20, 0.45))
}

fn topknot_scalp(b: &mut Builder, skin: Vec3, hair: Vec3) {
    b.blob_painted(
        TOPKNOT_SCALP_CENTER,
        TOPKNOT_SCALP_RADII,
        2,
        0.0,
        &|radial, _| topknot_scalp_pigment(skin, hair, radial),
    );
}

fn authored_topknot_crown(p: &mut Parts, l: &Look, style: TopknotStyle) {
    let c = hair_color(l);
    topknot_scalp(&mut p.matte, l.skin, c);
    topknot_crest(&mut p.matte, c, style);
    p.matte.blob(TOPKNOT_TIE, TOPKNOT_TIE_RADII, 1, 0.0, c);
    p.matte.torus(
        TOPKNOT_TIE + Vec3::new(0.0, -0.01, -0.025),
        Vec3::new(0.0, 0.4, -1.0).normalize(),
        0.026,
        0.007,
        10,
        4,
        LEATHER * 0.7,
    );
}

fn topknot_crest(b: &mut Builder, c: Vec3, style: TopknotStyle) {
    // Combed locks rise from buried roots and gather into the tie.
    // Both ends are seated in hair, rather than exposed thick tube caps.
    for &lane in style.crest_lanes() {
        let side = lane.abs();
        let x = lane * 0.021;
        hair::scalp_lock(
            b,
            &[
                Vec3::new(x, 0.252 - side * 0.004, 0.047),
                Vec3::new(x, 0.286 - side * 0.004, 0.047),
                Vec3::new(x, 0.312 - side * 0.006, 0.008),
                Vec3::new(x * 0.75, 0.319 - side * 0.005, -0.041),
                TOPKNOT_TIE + Vec3::new(x * 0.32, 0.0, -0.004),
            ],
            &[
                Vec2::new(0.009, 0.006),
                Vec2::new(0.014, 0.011),
                Vec2::new(0.018, 0.017),
                Vec2::new(0.015, 0.012),
                Vec2::new(0.006, 0.006),
            ],
            c * (1.0 + lane * 0.055),
        );
    }
}

fn authored_topknot_tail(p: &mut Parts, l: &Look, style: TopknotStyle) {
    let c = hair_color(l);
    let knot = TOPKNOT_TIE;
    // Number, spread, length and thickness describe the fall, not the
    // wearer. Keep the original tied and wild profiles unchanged.
    let (strands, spacing, fall, width) = match style {
        TopknotStyle::Tied => (1, 0.035, 1.0, 0.034),
        TopknotStyle::Gathered => (3, 0.018, 0.78, 0.026),
        TopknotStyle::Wild => (4, 0.035, 1.0, 0.03),
        TopknotStyle::Braided => {
            // The plait's gathered root enters the existing tie; its tuft
            // ends within the same nape envelope as the loose topknot.
            // Reuse the ordinary woven strands and fitted hair envelope.
            hair::BraidProfile {
                root: knot + Vec3::new(0.0, -0.012, -0.040),
                end: Vec3::new(0.0, 0.125, -0.155),
            }
            .emit(p, c);
            return;
        }
    };
    for k in 0..strands {
        let spread = (k as f32 - (strands - 1) as f32 * 0.5) * spacing;
        lock(
            &mut p.matte,
            &[
                knot + Vec3::new(spread * 0.3, -0.01, -0.035),
                knot + Vec3::new(spread, -0.04 * fall, -0.08),
                knot + Vec3::new(spread * 1.5, -0.13 * fall, -0.1),
                knot + Vec3::new(spread * 1.8, -0.24 * fall, -0.08),
            ],
            width,
            0.022,
            c * (0.92 + 0.1 * k as f32),
        );
    }
}

/// Whether species hair details (such as a topknot) show under the outfit.
/// Removable ornaments belong to the resolved headwear recipe, not anatomy.
pub(in crate::creatures) fn hair_shows(l: &Look) -> bool {
    !super::hooded(l)
}

// ---------------------------------------------------------------------------
// People-like monsters, dressed on the shared humanoid recipe.

/// Head details for the Rogue people, in the face's own coordinates.
pub(super) fn head_details(p: &mut Parts, l: &Look) {
    let fem = l.v.woman;
    match l.style {
        Style::Orc => {
            for side in [-1.0f32, 1.0] {
                pointed_ear(p, l, side, Vec3::new(0.17, 0.215, -0.06), 0.026);
                tusk(p, side, if fem { 0.035 } else { 0.05 }, 0.011);
            }
            topknot(
                p,
                l,
                if fem {
                    TopknotStyle::Wild
                } else {
                    TopknotStyle::Tied
                },
            );
        }
        Style::Troll => {
            for side in [-1.0f32, 1.0] {
                pointed_ear(p, l, side, Vec3::new(0.24, 0.2, -0.08), 0.03);
                tusk(p, side, 0.04, 0.012);
            }
            if l.model != CreatureModel::BileDemon {
                topknot(
                    p,
                    l,
                    if fem {
                        TopknotStyle::Braided
                    } else {
                        TopknotStyle::Wild
                    },
                );
            }
        }
        Style::Leprechaun => {
            for side in [-1.0f32, 1.0] {
                pointed_ear(p, l, side, Vec3::new(0.16, 0.235, -0.04), 0.022);
            }
        }
        Style::Nymph => {
            for side in [-1.0f32, 1.0] {
                pointed_ear(p, l, side, Vec3::new(0.15, 0.24, -0.05), 0.02);
            }
        }
        Style::Medusa => {
            for side in [-1.0f32, 1.0] {
                pointed_ear(p, l, side, Vec3::new(0.14, 0.21, -0.04), 0.02);
            }
            // The serpent-bearing scalp is living skin, not a cap placed
            // over the face. Its darker crown fades into the wearer's own
            // skin colour at the brow, temples and nape.
            medusa_scalp(&mut p.skin, l.skin);
        }
        Style::Phantom => {
            // Hollow shadows under bright eyes.
            for side in [-1.0f32, 1.0] {
                p.matte.blob(
                    Vec3::new(side * 0.038, 0.142, 0.096),
                    Vec3::new(0.02, 0.008, 0.006),
                    0,
                    0.0,
                    l.skin * 0.6,
                );
            }
        }
        _ => {}
    }
}

/// The same anatomical support emits the dark scalp and seats the articulated
/// serpents. Headwear is separate from this surface.
const MEDUSA_SCALP: LimbMass = LimbMass {
    center: Vec3::new(0.0, 0.205, -0.02),
    radii: Vec3::new(0.106, 0.095, 0.11),
};

fn medusa_scalp_pigment(skin: Vec3, radial: Vec3, at: Vec3) -> Vec3 {
    let crown = reptile_dorsal_pigment(skin * Vec3::new(0.37, 0.53, 0.57), at);
    skin.lerp(crown, pigment_edge(radial.y, 0.28, 0.42))
}

fn medusa_scalp(b: &mut Builder, skin: Vec3) {
    b.blob_painted(
        MEDUSA_SCALP.center,
        MEDUSA_SCALP.radii,
        2,
        0.0,
        &|radial, at| medusa_scalp_pigment(skin, radial, at),
    );
}

fn medusa_scalp_root(a: f32) -> Vec3 {
    let x = a.sin() * 0.075;
    let z = a.cos() * 0.07 - 0.03;
    let offset =
        (Vec3::new(x, MEDUSA_SCALP.center.y, z) - MEDUSA_SCALP.center) / MEDUSA_SCALP.radii;
    let surface_y = MEDUSA_SCALP.center.y
        + MEDUSA_SCALP.radii.y * (1.0 - offset.length_squared()).max(0.0).sqrt();
    // Sink the complete circular attachment beneath the curved scalp so a
    // rotating serpent cannot reveal a flat cut end above its support.
    Vec3::new(x, surface_y - 0.028, z)
}

/// Where a point on the face mesh lands in the head joint's frame: the
/// head part's in-mesh enlargement, then its Storybook proportion.
fn head_space(at: Vec3, woman: bool) -> Vec3 {
    let size = if woman { 1.1 } else { 1.14 };
    let enlarged = Vec3::Y * 0.08 + (at - Vec3::Y * 0.08) * size;
    enlarged * super::super::anatomy::storybook_part(Plan::Biped, J::Head)
}

/// One serpent's rooted shape in head-joint coordinates. The front rank
/// keeps the high, outward arc required by the gaze performance. The longer
/// swept side and rear locks can sit lower without crossing the face.
struct SerpentCrownArc {
    root: Vec3,
    path: [Vec3; 4],
    ahead: Vec3,
}

fn medusa_crown_arc(a: f32, length: f32, woman: bool) -> SerpentCrownArc {
    let radial = Vec3::new(a.sin(), 0.0, a.cos());
    let front = radial.z > 0.55;
    let lean = if front { 0.35 } else { 1.0 };
    let out = Vec3::new(radial.x, 0.0, radial.z * lean - 0.4).normalize();
    if !woman || front {
        return SerpentCrownArc {
            root: head_space(medusa_scalp_root(a), woman),
            path: [
                Vec3::ZERO,
                Vec3::Y * length * 0.35 + out * length * 0.1,
                Vec3::Y * length * 0.55 + out * length * 0.45,
                Vec3::Y * length * 0.5 + out * length * 0.8,
            ],
            ahead: (out + Vec3::Y * 0.25).normalize(),
        };
    }

    // Stagger the side and back attachments over the scalp instead of
    // placing every snake on a single raised ring. Inset along the actual
    // ellipsoid normal so the rotating root remains buried in its support.
    let rear = (-radial.z).max(0.0);
    let layer = (1.0 + (3.0 * a).cos()) * 0.5;
    let polar = 0.92 + 0.15 * rear + 0.12 * layer;
    let surface_direction = radial * polar.sin() + Vec3::Y * polar.cos();
    let surface = MEDUSA_SCALP.center + MEDUSA_SCALP.radii * surface_direction;
    let normal = (surface_direction / MEDUSA_SCALP.radii).normalize();
    let root = head_space(surface - normal * 0.026, woman);
    // A continuous fan of soft swept curls, lower toward the nape. The
    // terminal head follows the last curve span, not the old upright arc.
    let crest = 0.24 * (1.0 - layer) - 0.08 * rear;
    let path = [
        Vec3::ZERO,
        (Vec3::Y * 0.17 + out * 0.20) * length,
        (Vec3::Y * crest + out * 0.60) * length,
        (Vec3::Y * (crest - 0.23 - 0.10 * rear) + out * 0.90) * length,
    ];
    SerpentCrownArc {
        root,
        path,
        ahead: (path[3] - path[2]).normalize(),
    }
}

/// Garments and growths hung on the finished humanoid rig.
/// What a kind's body grows beyond the shared human form, whatever it
/// wears: the medusa's serpents for hair.
pub(super) fn biped_features(kit: &mut Kit, l: &Look) {
    if l.style == Style::Medusa {
        if let Some(head) = kit.rig.joint(J::Head) {
            medusa_serpents(kit, l, head);
        }
    }
}

/// Serpents in place of hair: each its own posable piece rooted in the scalp.
fn medusa_serpents(kit: &mut Kit, l: &Look, head: Entity) {
    let fem = l.v.woman;
    let count = 11;
    for k in 0..count {
        let a = (k as f32 + 0.5) / count as f32 * TAU;
        let length = 0.18 + 0.07 * rand(101, k);
        let SerpentCrownArc { root, path, ahead } = medusa_crown_arc(a, length, fem);
        let skin = Vec3::new(0.22, 0.42, 0.24) * (0.85 + 0.3 * rand(102, k));
        let belly = Vec3::new(0.78, 0.74, 0.5);
        let gold = l.trim;
        let model = kit.part(&format!("serpent{k}"), |p| {
            let radii = [
                Vec2::splat(0.018),
                Vec2::splat(0.016),
                Vec2::splat(0.014),
                Vec2::splat(0.012),
            ];
            p.matte.tube(&path, &radii, 8, &|dir, _, _| {
                medusa_serpent_pigment(skin, belly, dir)
            });
            // A gilt band near the root.
            p.metal.torus(
                path[1] * 0.6,
                (path[1] - path[0]).normalize(),
                0.019,
                0.004,
                10,
                3,
                gold,
            );
            medusa_serpent_head(p, path[3], ahead, skin, belly);
            p.accent = Some(Accent::Amber);
        });
        let e = kit
            .commands
            .spawn((Transform::from_translation(root), Visibility::default()))
            .id();
        kit.commands.entity(e).with_children(|p| model.attach(p));
        kit.commands.entity(head).add_child(e);
        kit.rig.segments.push(e);
    }
}

/// Carry the same pale underside through the curling neck and skull,
/// using the anatomical down direction rather than each part's local axis.
fn medusa_serpent_pigment(skin: Vec3, belly: Vec3, normal: Vec3) -> Vec3 {
    skin.lerp(belly, ventral_pigment(normal))
}

/// Fit the terminal skull in its own forward/up frame, rather than attaching
/// an axis-aligned ball and independent mouth to a curling neck.
fn medusa_serpent_head(p: &mut Parts, root: Vec3, ahead: Vec3, skin: Vec3, belly: Vec3) {
    let across = Vec3::Y.cross(ahead).normalize_or(Vec3::X);
    let up = ahead.cross(across);
    let frame = Mat3::from_cols(across, up, ahead);
    p.set_transform(Affine3A::from_mat3_translation(frame, root));
    let exterior = Ellipsoid(Vec3::new(0.0, 0.004, 0.016), Vec3::new(0.020, 0.017, 0.032));
    let mouth = Ellipsoid(
        Vec3::new(0.0, -0.006, 0.043),
        Vec3::new(0.016, 0.005, 0.017),
    );
    let mut head = Sculpt::default();
    head.add(exterior, 0.0).carve(mouth, 0.002);
    head.mesh(
        &mut p.matte,
        Vec3::new(-0.028, -0.022, -0.022),
        Vec3::new(0.028, 0.028, 0.060),
        0.0055,
        &|at, normal| {
            let shade =
                medusa_serpent_pigment(skin, belly, frame * normal) * (0.92 + 0.08 * normal.y);
            shade.lerp(
                Vec3::new(0.55, 0.19, 0.25),
                super::surface::carved_surface_weight(
                    exterior.distance(at),
                    mouth.distance(at),
                    0.002,
                ),
            )
        },
    );
    for side in [-1.0, 1.0] {
        let outward = Vec3::X * side;
        let seat = head.onto(Vec3::new(side * 0.06, 0.012, 0.026), -outward);
        p.glow.blob(
            seat - outward * 0.0014,
            Vec3::splat(0.0055),
            0,
            0.0,
            Vec3::ONE,
        );
    }
    p.set_transform(Affine3A::IDENTITY);
}

#[cfg(test)]
mod medusa_scalp_tests {
    use super::*;

    #[test]
    fn swept_crown_lowers_rear_locks_without_changing_front_gaze_arcs() {
        let scalp = Ellipsoid(MEDUSA_SCALP.center, MEDUSA_SCALP.radii);
        let origin = head_space(Vec3::ZERO, true);
        let scale = head_space(Vec3::ONE, true) - origin;
        let mut front = 0;
        let mut swept = 0;
        for k in 0..11 {
            let a = (k as f32 + 0.5) / 11.0 * TAU;
            let length = 0.18 + 0.07 * rand(101, k);
            let woman = medusa_crown_arc(a, length, true);
            let man = medusa_crown_arc(a, length, false);
            if a.cos() > 0.55 {
                front += 1;
                assert!(woman.root.z > 0.01);
                assert_eq!(woman.path, man.path);
                assert_eq!(woman.ahead, man.ahead);
                assert_eq!(woman.root, head_space(medusa_scalp_root(a), true));
            } else {
                swept += 1;
                assert!(
                    woman.root.z <= 0.01,
                    "a rear lock must not enter the gaze rank"
                );
                assert!(woman.path[3].y < man.path[3].y - 0.05);
                assert!(woman.path[3].with_y(0.0).length() > length * 0.85);
                assert!(woman.ahead.dot((woman.path[3] - woman.path[2]).normalize()) > 0.999);
                // The visible distal neck and skull start outside the
                // actual scalp, rather than curling back through its skin.
                for at in [
                    woman.path[2],
                    woman.path[3],
                    woman.path[3] + woman.ahead * 0.04,
                ] {
                    let on_head = (woman.root + at - origin) / scale;
                    assert!(scalp.distance(on_head) > 0.015, "{k}: {on_head:?}");
                }
            }
            assert_eq!(man.root, head_space(medusa_scalp_root(a), false));
        }
        assert_eq!((front, swept), (4, 7));
    }

    #[test]
    fn scalp_pigment_fades_into_each_skin_without_moving_its_support() {
        for skin_index in 0..5 {
            let look = Look::with_choice(
                CreatureModel::Medusa,
                42,
                Some(Variant {
                    woman: true,
                    skin: skin_index,
                    ..default()
                }),
            );
            let skin = look.skin;
            let sample = |y: f32| {
                let radial = Vec3::new(0.0, y, (1.0 - y * y).max(0.0).sqrt());
                let at = MEDUSA_SCALP.center + radial * MEDUSA_SCALP.radii;
                medusa_scalp_pigment(skin, radial, at)
            };
            assert_eq!(sample(-0.2), skin);
            assert!(sample(1.0).distance(skin) > 0.30);
            assert!(sample(0.28).distance(skin) > 0.04);
            for i in -100..100 {
                let a = sample(i as f32 / 100.0);
                let b = sample((i + 1) as f32 / 100.0);
                assert!(a.is_finite() && a.distance(b) < 0.04);
            }

            // The scalp is the same emitted ellipsoid required by the
            // articulated-root test, not a differently shaped cover.
            let mut original = Builder::default();
            original.blob(
                MEDUSA_SCALP.center,
                MEDUSA_SCALP.radii,
                2,
                0.0,
                Vec3::new(0.2, 0.32, 0.22),
            );
            let mut painted = Builder::default();
            medusa_scalp(&mut painted, skin);
            assert!(original.surface_triangles().eq(painted.surface_triangles()));
            assert!(!original.same_pigments(&painted));
        }
    }

    #[test]
    fn miniature_serpents_have_a_soft_connected_ventral_pigment() {
        let skin = Vec3::new(0.22, 0.42, 0.24);
        let belly = Vec3::new(0.78, 0.74, 0.5);
        let paint = |normal| medusa_serpent_pigment(skin, belly, normal);
        assert_eq!(paint(Vec3::Y), skin);
        assert_eq!(paint(Vec3::X), skin);
        assert!(paint(Vec3::NEG_Y).distance(belly) < 1e-6);
        let at_edge = paint(Vec3::new(0.0, -0.35, 0.93675).normalize());
        assert!(at_edge.distance(skin) > 0.1 && at_edge.distance(belly) > 0.1);
        for i in 0..100 {
            let angle = i as f32 * PI / 100.0;
            let direction = |a: f32| Vec3::new(0.0, a.cos(), a.sin());
            assert!(paint(direction(angle)).distance(paint(direction(angle + 0.001))) < 0.01);
        }
    }
    use crate::creatures::rogue_tests::spawn_one;

    #[test]
    fn serpent_faces_keep_their_visible_eyes_seated_in_every_forward_frame() {
        for ahead in [Vec3::Z, Vec3::X, (Vec3::NEG_Z + Vec3::Y * 0.25).normalize()] {
            let root = Vec3::new(0.02, 0.07, -0.06);
            let across = Vec3::Y.cross(ahead).normalize_or(Vec3::X);
            let up = ahead.cross(across);
            let mut p = Parts::default();
            p.soften();
            medusa_serpent_head(
                &mut p,
                root,
                ahead,
                Vec3::new(0.22, 0.42, 0.24),
                Vec3::new(0.78, 0.74, 0.5),
            );
            for side in [-1.0, 1.0] {
                let outward = across * side;
                let origin = root + up * 0.012 + ahead * 0.026 - outward * 0.060;
                let surface = p
                    .matte
                    .outer_surface(origin, outward)
                    .expect("head eye seat");
                let eye = p.glow.outer_surface(origin, outward).expect("visible eye");
                assert!((0.001..0.008).contains(&(eye - surface).dot(outward)));
                let seat = (surface - root).dot(outward);
                assert!(
                    p.glow.surface_triangles().flatten().any(|at| {
                        let x = (at - root).dot(outward);
                        x > 0.006 && x < seat
                    }),
                    "an eye must enter its support, not simply sit outside it"
                );
            }
        }
    }

    fn crown_contacts(bare: &Look, worn: &Look, case: &str, failures: &mut Vec<String>) {
        use crate::creatures::skirt_contact_tests::{crossing, spawn_fixture, triangles};
        use std::collections::HashSet;
        let key = |tri: [Vec3; 3]| tri.map(|p| (p * 100_000.0).round().as_ivec3().to_array());
        let (mut naked_world, naked_root) = spawn_fixture(bare, 42);
        let (mut world, root) = spawn_fixture(worn, 42);
        let mut naked_schedule = crate::review_script::animation_schedule();
        let mut schedule = crate::review_script::animation_schedule();
        for tick in 0..=14 {
            for (world, root, schedule) in [
                (&mut naked_world, naked_root, &mut naked_schedule),
                (&mut world, root, &mut schedule),
            ] {
                world.resource_mut::<Time>().advance_by(if tick == 0 {
                    std::time::Duration::ZERO
                } else {
                    std::time::Duration::from_millis(50)
                });
                if tick == 6 {
                    world.get_mut::<Anim>(root).unwrap().act(Move::Gaze);
                }
                schedule.run(world);
            }
            if ![2, 14].contains(&tick) {
                continue;
            }
            let faces = |world: &World, root, include_crown: bool| {
                let rig = world.get::<Rig>(root).unwrap();
                let head = rig.joint(J::Head).unwrap();
                let inverse = world
                    .get::<GlobalTransform>(head)
                    .unwrap()
                    .affine()
                    .inverse();
                if include_crown {
                    assert_eq!(
                        rig.segments.len(),
                        11,
                        "permanent serpents cannot be hidden"
                    );
                    rig.segments
                        .iter()
                        .flat_map(|&e| triangles(world, e, inverse))
                        .collect::<Vec<_>>()
                } else {
                    triangles(world, head, inverse)
                }
            };
            let naked: HashSet<_> = faces(&naked_world, naked_root, false)
                .into_iter()
                .map(key)
                .collect();
            let headgear: Vec<_> = faces(&world, root, false)
                .into_iter()
                .filter(|f| !naked.contains(&key(*f)))
                .collect();
            assert!(headgear.len() > 100, "headwear must still render");
            let crown = faces(&world, root, true);
            let naked_crown = faces(&naked_world, naked_root, true);
            assert_eq!(crown.len(), naked_crown.len(), "unchanged serpent topology");
            assert!(
                crown
                    .iter()
                    .zip(naked_crown)
                    .all(|(a, b)| a.iter().zip(b).all(|(a, b)| a.distance_squared(b) < 1e-8)),
                "permanent anatomy motion changed"
            );
            let intersections = headgear
                .iter()
                .map(|a| crown.iter().filter(|b| crossing(*a, **b).is_some()).count())
                .sum::<usize>();
            eprintln!(
                "{case}/{tick}: {intersections} actual intersections, {} added faces",
                headgear.len()
            );
            if intersections != 0 {
                failures.push(format!("{case}/{tick}: {intersections}"));
            }
        }
    }

    #[test]
    fn worn_headgear_clears_the_actual_permanent_serpent_crown() {
        let mut failures = Vec::new();
        for woman in [false, true] {
            for build in 0..3 {
                let bare = Look::with_choice(
                    CreatureModel::Medusa,
                    42,
                    Some(Variant {
                        woman,
                        build,
                        ..default()
                    }),
                );
                for item in [
                    "helm",
                    "visored-helmet",
                    "plumed-helmet",
                    "fedora",
                    "leather-hat",
                    "iron-skull-cap",
                    "hard-hat",
                    "conical-hat",
                    "dented-pot",
                    "crystal-helmet",
                    "etched-helmet",
                    "crested-helmet",
                ] {
                    let mut equipment = Equipment::default();
                    equipment.select(item).unwrap();
                    let worn = bare.clone().equipped(equipment);
                    crown_contacts(
                        &bare,
                        &worn,
                        &format!("{woman}/{build}/{item}"),
                        &mut failures,
                    );
                }
            }
        }
        assert!(failures.is_empty(), "{}", failures.join("\n"));
    }

    #[test]
    fn wardrobe_headwear_clears_the_actual_permanent_serpent_crown() {
        let mut failures = Vec::new();
        for woman in [false, true] {
            for build in 0..3 {
                for wardrobe in Wardrobe::ALL {
                    if wardrobe.recipe_for(woman) != wardrobe {
                        continue;
                    }
                    let worn = Look::with_choice(
                        CreatureModel::Medusa,
                        42,
                        Some(Variant {
                            woman,
                            build,
                            ..default()
                        }),
                    )
                    .dressed(wardrobe);
                    if !matches!(
                        Outfit::worn(&worn).head,
                        Headwear::Tricorn { .. }
                            | Headwear::WitchHat { .. }
                            | Headwear::WingedHelm { .. }
                            | Headwear::Crown { .. }
                            | Headwear::Circlet { .. }
                            | Headwear::Diadem { .. }
                            | Headwear::Wreath(_)
                            | Headwear::LeafCrown(_)
                            | Headwear::FlowerSprig { .. }
                            | Headwear::FoldedCap(_)
                            | Headwear::Veiled { .. }
                    ) {
                        continue;
                    }
                    let mut bare = worn.clone();
                    bare.outfit.as_mut().unwrap().head = Headwear::Bare;
                    crown_contacts(
                        &bare,
                        &worn,
                        &format!("{woman}/{build}/{wardrobe:?}"),
                        &mut failures,
                    );
                }
            }
        }
        assert!(failures.is_empty(), "{}", failures.join("\n"));
    }

    #[test]
    fn medusa_serpent_root_caps_are_inside_their_scalp_support() {
        let scalp = Ellipsoid(MEDUSA_SCALP.center, MEDUSA_SCALP.radii);
        for woman in [false, true] {
            for build in 0..3 {
                let look = Look::with_choice(
                    CreatureModel::Medusa,
                    42,
                    Some(Variant {
                        woman,
                        build,
                        ..default()
                    }),
                );
                let (world, rig, _, _) = spawn_one(&look);
                assert_eq!(rig.segments.len(), 11);
                let origin = head_space(Vec3::ZERO, woman);
                let scale = head_space(Vec3::ONE, woman) - origin;
                for segment in rig.segments {
                    let root = world.get::<Transform>(segment).unwrap().translation;
                    // A serpent can rotate about its root. Sample its full
                    // circular cap radius in the head frame, then convert to
                    // the actual authored scalp coordinates.
                    for latitude in 0..=8 {
                        let polar = latitude as f32 * PI / 8.0;
                        for longitude in 0..16 {
                            let azimuth = longitude as f32 * TAU / 16.0;
                            let radial = Vec3::new(
                                polar.sin() * azimuth.cos(),
                                polar.cos(),
                                polar.sin() * azimuth.sin(),
                            );
                            let cap = (root + radial * 0.018 - origin) / scale;
                            assert!(
                                scalp.distance(cap) < 0.0,
                                "serpent cap extends outside scalp: {cap:?}"
                            );
                        }
                    }
                }
            }
        }
    }
}

// ---------------------------------------------------------------------------
// Fliers: always on the wing.

/// Height of a flier's body above the floor, before its overall scale.
pub(in crate::creatures) const FLIGHT: f32 = 1.6;

/// Tensioned skin around the anatomical supports, with curved free edges and
/// real thickness. Explicit facing keeps the same material outside both wings.
pub(super) fn membrane(b: &mut Builder, center: Vec3, rim: &[Vec3], outward: Vec3, color: Vec3) {
    membrane_fan(center, rim, outward).emit(b, color);
}

fn membrane_fan(center: Vec3, rim: &[Vec3], outward: Vec3) -> MembraneFan<'_> {
    let reach = rim.iter().map(|p| p.distance(center)).fold(0.0, f32::max);
    MembraneFan {
        center,
        rim,
        outward,
        scallop: 0.16,
        camber: -reach * 0.027,
        support_bow: reach * 0.018,
        thickness: (reach * 0.009).clamp(0.003, 0.008),
    }
}

/// A membranous wing's authored bone and surface landmarks in their neutral
/// joint frames. Both folded Dragon and flying Bat use one connected skin
/// instead of separately closed arm/hand sheets at a moving wrist.
struct WingMembrane {
    root: Vec3,
    wrist: Vec3,
    fingers: [Vec3; 4],
    trail: Vec3,
    flank: Option<Vec3>,
    outward: Vec3,
    pigment: Vec3,
}

impl WingMembrane {
    fn spawn(&self, kit: &mut Kit, body: Entity, arm: Entity, hand: Entity, tag: &str) {
        let mut rim: Vec<_> = self.fingers.iter().map(|&tip| self.wrist + tip).collect();
        let mut spokes = vec![SpokeSkin::rigid(SpokeSkin::HAND); self.fingers.len()];
        rim.push(self.trail);
        spokes.push(SpokeSkin::rigid(SpokeSkin::ARM));
        if let Some(flank) = self.flank {
            // The inner skin stretches between wrist and body. Its flank
            // anchor must not follow the arm around the shoulder.
            rim.push(flank);
            spokes.push(SpokeSkin {
                near: SpokeSkin::ARM,
                far: SpokeSkin::BODY,
            });
        }
        rim.push(Vec3::ZERO);
        spokes.push(SpokeSkin::rigid(SpokeSkin::ARM));

        let fan = ArticulatedFan::new(membrane_fan(self.wrist, &rim, self.outward), &spokes);
        let model = kit.part_prepared(
            &format!("wing-membrane{tag}"),
            |p| fan.emit(&mut p.matte, self.pigment),
            |mesh| fan.bind(mesh),
        );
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
                    // The body/arm rotate about the shoulder, the hand about
                    // the wrist. Any blend lies inside their bounding spheres,
                    // even when the wing is folded to its extreme pose.
                    let center = Vec3::from(bounds.center);
                    let half = Vec3::from(bounds.half_extents).length();
                    let reach = ((center - self.wrist).length() + self.wrist.length())
                        .max(center.length())
                        + half;
                    layer.insert(Aabb::from_min_max(Vec3::splat(-reach), Vec3::splat(reach)));
                }
                let e = layer.id();
                kit.commands.entity(arm).add_child(e);
                e
            })
            .collect();
        let root = self.root;
        let wrist = self.wrist;
        kit.commands.queue(move |world: &mut World| {
            let inverse_bindposes = world
                .get_resource_or_init::<Assets<SkinnedMeshInverseBindposes>>()
                .add(SkinnedMeshInverseBindposes::from(vec![
                    Mat4::from_translation(root),
                    Mat4::IDENTITY,
                    Mat4::from_translation(-wrist),
                ]));
            for e in layers {
                world.entity_mut(e).insert(SkinnedMesh {
                    inverse_bindposes: inverse_bindposes.clone(),
                    joints: vec![body, arm, hand],
                });
            }
        });
    }
}

fn covert_root(row: usize, feather: usize) -> Vec2 {
    let t = (feather as f32 + row as f32 * 0.5) / 5.0;
    let bow = (PI * t).sin();
    // Stagger overlapping vanes without lifting their insertions out of the bed.
    Vec2::new(
        0.44 - row as f32 * 0.23 + 0.15 * bow + (feather as f32 - 2.0) * 0.12,
        row as f32 * 1.35 - 0.6 + 0.6 * bow - 0.45,
    )
}

/// Short overlapping feathers bridge the arm into its longer secondaries.
/// The recipes provide the wing plane and bed depth; the staggered layout is shared.
fn covert_rows(b: &mut Builder, wrist: Vec3, chord: Vec3, outward: Vec3, width: f32, color: Vec3) {
    let span = wrist.normalize_or(Vec3::X);
    let chord = chord.normalize_or(Vec3::NEG_Z);
    let mut normal = span.cross(chord).normalize_or(outward);
    if normal.dot(outward) < 0.0 {
        normal = -normal;
    }
    for row in 0..2 {
        for k in 0..5 {
            let t = (k as f32 + row as f32 * 0.5) / 5.0;
            let bow = (PI * t).sin();
            let [height, depth] = covert_root(row, k).to_array();
            let root = wrist * t + normal * width * height + chord * width * depth;
            vane(
                b,
                root,
                chord + span * (0.3 * (t - 0.5)),
                width * (3.1 + row as f32 * 0.5 + 0.3 * bow),
                width,
                span,
                color * (0.96 + 0.03 * (k % 2) as f32),
                None,
            );
        }
    }
}

/// A bat or a kestrel: a small body held aloft, wings spread to beat.
pub(super) fn flier(kit: &mut Kit, lift: Entity, look: &Look) {
    let l = look.clone();
    let bat = l.style == Style::Bat;
    kit.rig.girth = 0.12;
    let body = kit.joint(J::Body, lift, Vec3::Y * FLIGHT, "body", |p| {
        if bat {
            let chest = l.trim;
            p.matte.blob_painted(
                Vec3::ZERO,
                Vec3::new(0.12, 0.125, 0.17),
                3,
                0.04,
                &|dir, _| {
                    if dir.z > 0.25 && dir.y < 0.55 {
                        chest
                    } else {
                        l.skin * (0.92 + 0.08 * dir.y)
                    }
                },
            );
            // A ruff of fur at the shoulders.
            hair_tufts(
                p,
                Vec3::new(0.0, 0.06, 0.08),
                0.1,
                12,
                Vec3::new(0.0, -0.3, -1.0),
                l.skin * 1.08,
                53,
            );
        } else {
            let (back, breast) = (l.skin, l.cloth);
            p.matte.blob_painted(
                Vec3::ZERO,
                Vec3::new(0.1, 0.11, 0.19),
                3,
                0.0,
                &|dir, at| {
                    let spot = ((at.x * 70.0).sin() * (at.z * 60.0 + at.y * 20.0).cos()) > 0.72;
                    if dir.y < 0.35 && dir.z > -0.6 {
                        if spot {
                            DARK * 3.0
                        } else {
                            breast
                        }
                    } else if ((at.z * 40.0).sin()) > 0.82 {
                        back * 0.45
                    } else {
                        back
                    }
                },
            );
        }
    });
    let neck = kit.joint(J::Neck, body, Vec3::new(0.0, 0.06, 0.14), "neck", |p| {
        p.matte.blob_painted(
            Vec3::new(0.0, 0.02, 0.0),
            Vec3::new(0.07, 0.065, 0.07),
            1,
            0.0,
            &|dir, _| {
                if bat {
                    l.skin
                } else {
                    kestrel_throat_pigment(l.trim, l.skin, l.cloth, dir)
                }
            },
        );
    });
    let head = kit.joint(J::Head, neck, Vec3::new(0.0, 0.07, 0.05), "head", |p| {
        if bat {
            bat_head(p, &l);
        } else {
            kestrel_head(p, &l);
        }
    });
    if bat {
        kit.joint(J::Jaw, head, Vec3::new(0.0, -0.019, 0.048), "jaw", |p| {
            p.matte.blob(
                Vec3::new(0.0, -0.013, 0.038),
                Vec3::new(0.037, 0.020, 0.052),
                2,
                0.0,
                l.skin * 0.78,
            );
            p.matte.blob(
                Vec3::new(0.0, 0.003, 0.042),
                Vec3::new(0.024, 0.007, 0.036),
                2,
                0.0,
                Vec3::new(0.24, 0.09, 0.09),
            );
        });
    }
    for (side, wing, tip, leg, shin) in [
        (1.0f32, J::WingL, J::WingTipL, J::LegL, J::ShinL),
        (-1.0, J::WingR, J::WingTipR, J::LegR, J::ShinR),
    ] {
        let tag = if side > 0.0 { "l" } else { "r" };
        let root = Vec3::new(side * 0.08, 0.05, 0.05);
        let wrist = Vec3::new(side * 0.3, 0.04, -0.03);
        let fingers = bat_fingers(side);
        let arm = kit.joint(wing, body, root, &format!("wing{tag}"), |p| {
            if bat {
                bat_arm(p, &l, wrist);
            } else {
                kestrel_arm(p, &l, side, wrist);
            }
        });
        let hand = kit.joint(tip, arm, wrist, &format!("tip{tag}"), |p| {
            if bat {
                bat_hand(p, &l, side, fingers);
            } else {
                kestrel_hand(p, &l, side);
            }
        });
        if bat {
            WingMembrane {
                root,
                wrist,
                fingers,
                trail: Vec3::new(side * 0.06, -0.04, -0.26),
                // This body-local seat is inside the generated torso's
                // rounded flank; the inner sheet stays anchored as the
                // shoulder beats and the wrist flexes independently.
                flank: Some(Vec3::new(side * 0.065, -0.02, -0.11) - root),
                outward: Vec3::Y,
                pigment: l.cloth,
            }
            .spawn(kit, body, arm, hand, tag);
        }
        // Small legs trail beneath, clawed or taloned.
        let thigh = kit.joint(
            leg,
            body,
            Vec3::new(side * 0.05, -0.08, -0.08),
            &format!("leg{tag}"),
            |p| {
                let c = if bat { l.skin * 0.8 } else { l.cloth * 0.9 };
                p.matte.blob(
                    Vec3::new(0.0, -0.02, 0.0),
                    Vec3::new(0.035, 0.05, 0.04),
                    1,
                    0.0,
                    c,
                );
            },
        );
        kit.joint(
            shin,
            thigh,
            Vec3::new(0.0, -0.05, -0.02),
            &format!("shin{tag}"),
            |p| {
                let c = if bat {
                    l.skin * 0.55
                } else {
                    Vec3::new(0.95, 0.72, 0.2)
                };
                tube(
                    &mut p.matte,
                    &[Vec3::ZERO, Vec3::new(0.0, -0.06, -0.05)],
                    &[(0.011, 0.011), (0.009, 0.009)],
                    c,
                );
                for k in -1i32..=1 {
                    let toe = Vec3::new(
                        k as f32 * 0.015,
                        -0.085,
                        -0.04 + 0.02 * (1 - k.abs()) as f32,
                    );
                    p.matte.prism(
                        Vec3::new(0.0, -0.06, -0.05),
                        toe,
                        0.006,
                        0.0015,
                        4,
                        DARK * 2.0,
                        0.0,
                    );
                }
            },
        );
    }
    if !bat {
        // A banded fan of tail feathers.
        let tail = l.trim;
        kit.joint(J::Tail, body, Vec3::new(0.0, 0.0, -0.17), "tail", |p| {
            for k in 0..9 {
                let a = (k as f32 - 4.0) * 0.07;
                let dir = Vec3::new(a, -0.05, -1.0).normalize();
                vane(
                    &mut p.matte,
                    Vec3::new(a * 0.1, 0.0, 0.0),
                    dir,
                    0.26,
                    0.03,
                    Vec3::X,
                    tail * (0.92 + 0.08 * rand(103, k)),
                    Some(DARK * 2.5),
                );
            }
        });
    }
}

fn bat_head(p: &mut Parts, l: &Look) {
    let mut skull = Sculpt::default();
    skull
        .add(
            Ellipsoid(Vec3::new(0.0, 0.04, 0.0), Vec3::new(0.085, 0.08, 0.085)),
            0.0,
        )
        .add(
            Ellipsoid(Vec3::new(0.0, 0.02, 0.08), Vec3::new(0.046, 0.031, 0.07)),
            0.03,
        );
    let frames = animal_eye_sockets(
        &mut skull,
        Vec3::new(0.0, 0.06, 0.06),
        0.045,
        0.017,
        Vec3::new(0.6, 0.12, 0.79),
    );
    let fur = l.skin;
    skull.mesh(
        &mut p.matte,
        Vec3::new(-0.11, -0.06, -0.1),
        Vec3::new(0.11, 0.14, 0.17),
        0.005,
        &|at, _| fur.lerp(fur * 0.7, pigment_edge(at.z, 0.11, 0.016)),
    );
    p.matte.blob(
        Vec3::new(0.0, 0.025, 0.15),
        Vec3::new(0.016, 0.012, 0.012),
        0,
        0.0,
        DARK * 1.5,
    );
    animal_eyes(p, frames, 0.017, Vec3::new(0.62, 0.36, 0.12), fur, None);
    // Tall ears, broad at the root, pink within.
    for side in [-1.0f32, 1.0] {
        let root = Vec3::new(side * 0.05, 0.09, -0.01);
        super::ear_parts::Pinna {
            root,
            tip: Vec3::new(side * 0.12, 0.29, -0.04),
            bend: Vec3::ZERO,
            outward: Vec3::Z,
            half_width: 0.068,
            depth: 0.024,
            thickness: 0.008,
            back_fullness: 0.0,
        }
        .emit(&mut p.matte, fur, Vec3::new(0.86, 0.5, 0.46));
        // A small fang.
        p.matte.prism(
            Vec3::new(side * 0.016, -0.005, 0.135),
            Vec3::new(side * 0.017, -0.03, 0.138),
            0.005,
            0.0,
            3,
            BONE,
            0.0,
        );
    }
}

const KESTREL_CHEEK: Vec3 = Vec3::new(0.95, 0.92, 0.86);

fn kestrel_throat_pigment(cap: Vec3, back: Vec3, breast: Vec3, normal: Vec3) -> Vec3 {
    // Continue the pale face into the breast without a colored band at the
    // neck joint. Behind it the crown color gives way to the rufous shoulders.
    let upper = pigment_edge(normal.y, 0.0, 0.56);
    let front = pigment_edge(normal.z, -0.05, 0.48);
    back.lerp(cap, upper)
        .lerp(breast.lerp(KESTREL_CHEEK, upper), front)
}

#[cfg(test)]
#[test]
fn kestrel_throat_connects_the_cheek_and_breast_without_recoloring_the_nape() {
    let cap = Vec3::new(0.37, 0.46, 0.55);
    let back = Vec3::new(0.7, 0.34, 0.17);
    let breast = Vec3::new(0.88, 0.77, 0.61);
    let paint = |y, z| kestrel_throat_pigment(cap, back, breast, Vec3::new(0.0, y, z).normalize());
    assert_eq!(paint(1.0, 1.0), KESTREL_CHEEK);
    assert_eq!(paint(-1.0, 1.0), breast);
    assert_eq!(paint(1.0, -1.0), cap);
    assert_eq!(paint(-1.0, -1.0), back);
}

fn kestrel_face_pigment(cap: Vec3, cheek: Vec3, at: Vec3, normal: Vec3) -> Vec3 {
    let crown = pigment_edge(normal.y, 0.25, 0.19).max(pigment_edge(-at.z, 0.03, 0.017));
    // The moustache tapers down and back from the eye on each cheek.
    // Weight it by lateral exposure so it never crosses the throat.
    let from_center = at.y - 0.030;
    let height = from_center / 0.034;
    let width = 0.016 + 0.006 * height.clamp(-1.0, 1.0);
    let stripe = Vec2::new((at.z - 0.043 - from_center * 0.46) / width, height);
    let moustache = (1.0 - pigment_edge(stripe.length_squared(), 0.86, 0.38))
        * pigment_edge(at.x.abs(), 0.035, 0.010);
    cheek.lerp(cap, crown).lerp(DARK * 2.5, moustache)
}

#[cfg(test)]
#[test]
fn kestrel_moustache_tapers_on_each_cheek_and_stays_off_the_throat() {
    let cap = Vec3::new(0.37, 0.46, 0.55);
    let cheek = Vec3::ONE;
    for side in [-1.0, 1.0] {
        let shade = |y, z| kestrel_face_pigment(cap, cheek, Vec3::new(side * 0.06, y, z), Vec3::X);
        assert_eq!(shade(0.024, 0.040), DARK * 2.5);
        assert_eq!(shade(-0.033, 0.025), cheek);
        let border = shade(0.060, 0.057);
        assert!(
            (0.1..0.8).contains(&border.x),
            "must retain a graded stripe rim: {border}"
        );
    }
    assert_eq!(
        kestrel_face_pigment(cap, cheek, Vec3::new(0.0, 0.010, 0.025), Vec3::Z),
        cheek
    );
    assert_eq!(
        kestrel_face_pigment(cap, cheek, Vec3::new(0.0, 0.090, 0.025), Vec3::Y),
        cap
    );
}

fn kestrel_head(p: &mut Parts, l: &Look) {
    let mut skull = Sculpt::default();
    skull.add(
        Ellipsoid(Vec3::new(0.0, 0.04, 0.0), Vec3::new(0.075, 0.072, 0.08)),
        0.0,
    );
    let frames = animal_eye_sockets(
        &mut skull,
        Vec3::new(0.0, 0.055, 0.04),
        0.05,
        0.019,
        Vec3::new(0.82, 0.1, 0.56),
    );
    let (cap, cheek) = (l.trim, KESTREL_CHEEK);
    skull.mesh(
        &mut p.matte,
        Vec3::new(-0.1, -0.05, -0.1),
        Vec3::new(0.1, 0.13, 0.11),
        0.0045,
        &|at, normal| kestrel_face_pigment(cap, cheek, at, normal),
    );
    p.matte.blob(
        Vec3::new(0.0, 0.04, 0.075),
        Vec3::new(0.029, 0.023, 0.022),
        1,
        0.0,
        Vec3::new(0.96, 0.76, 0.22),
    );
    super::raptor_parts::HookedBeak {
        root: Vec3::new(0.0, 0.018, 0.087),
        length: 0.085,
        half_width: 0.032,
        depth: 0.046,
        hook: 0.038,
    }
    .emit(
        &mut p.matte,
        Vec3::new(0.22, 0.24, 0.28),
        Vec3::new(0.30, 0.31, 0.34),
    );
    animal_eyes(
        p,
        frames,
        0.019,
        DARK * 2.0,
        Vec3::new(0.96, 0.76, 0.22),
        None,
    );
}

/// The bat's arm: its bony forearm supports the continuous membrane.
fn bat_arm(p: &mut Parts, l: &Look, wrist: Vec3) {
    let bone = l.skin * 0.7;
    tube(
        &mut p.matte,
        &[Vec3::ZERO, wrist * 0.5 + Vec3::Y * 0.02, wrist],
        &[(0.030, 0.030), (0.023, 0.023), (0.020, 0.020)],
        bone,
    );
}

fn bat_fingers(side: f32) -> [Vec3; 4] {
    [
        Vec3::new(side * 0.36, 0.06, 0.03),
        Vec3::new(side * 0.4, -0.02, -0.15),
        Vec3::new(side * 0.28, -0.03, -0.3),
        Vec3::new(side * 0.12, -0.03, -0.34),
    ]
}

/// The bat's hand: long fingers fan from the wrist and anchor the skin.
fn bat_hand(p: &mut Parts, l: &Look, side: f32, tips: [Vec3; 4]) {
    let bone = l.skin * 0.7;
    for tip in tips {
        tube(
            &mut p.matte,
            &[Vec3::ZERO, tip * 0.55 + Vec3::Y * 0.012, tip],
            &[(0.016, 0.016), (0.012, 0.012), (0.005, 0.005)],
            bone,
        );
    }
    // The thumb's hooked claw.
    p.matte.prism(
        Vec3::new(side * 0.01, 0.01, 0.01),
        Vec3::new(side * 0.02, 0.0, 0.05),
        0.008,
        0.0,
        4,
        DARK * 2.0,
        0.0,
    );
}

/// The curved trailing edge of the arm supports the overlapping coverts.
fn kestrel_feather_bed(b: &mut Builder, wrist: Vec3, back: Vec3) {
    b.tube_framed(
        &[
            Vec3::new(0.0, 0.0, -0.018),
            wrist * 0.5 + Vec3::new(0.0, 0.008, -0.021),
            wrist,
        ],
        &[
            Vec2::new(0.049, 0.027),
            Vec2::new(0.062, 0.024),
            Vec2::new(0.031, 0.018),
        ],
        8,
        &|_, at, _| {
            if ((at.x * 55.0).sin() * (at.z * 70.0).cos()) > 0.7 {
                DARK * 3.0
            } else {
                back
            }
        },
        Some(Vec3::Z),
    );
}

/// The kestrel's arm: rufous spotted coverts over a row of secondaries.
fn kestrel_arm(p: &mut Parts, l: &Look, side: f32, wrist: Vec3) {
    let back = l.skin;
    kestrel_feather_bed(&mut p.matte, wrist, back);
    covert_rows(
        &mut p.matte,
        wrist,
        Vec3::new(side * 0.15, -0.04, -1.0),
        Vec3::Y,
        0.032,
        back,
    );
    for k in 0..6 {
        let t = (k as f32 + 0.5) / 6.0;
        let root = wrist * t + Vec3::new(0.0, 0.0, -0.03);
        vane(
            &mut p.matte,
            root,
            Vec3::new(side * 0.15, -0.04, -1.0),
            0.14,
            0.035,
            Vec3::X,
            back * 0.85,
            Some(DARK * 3.0),
        );
    }
}

/// The kestrel's hand: long dark primaries fanning out from the wrist.
fn kestrel_hand(p: &mut Parts, l: &Look, side: f32) {
    for k in 0..7 {
        let a = k as f32 / 6.0;
        let dir = Vec3::new(side * (1.0 - a * 0.55), -0.03, 0.15 - a * 1.1).normalize();
        let across = dir.cross(Vec3::Y).normalize_or(Vec3::X);
        vane(
            &mut p.matte,
            Vec3::new(0.0, 0.0, -0.01 * k as f32),
            dir,
            0.22 + 0.04 * (1.0 - (a - 0.3).abs()),
            0.032,
            across,
            Vec3::new(0.3, 0.24, 0.2).lerp(l.skin, 0.25 * a),
            Some(l.cloth * 0.8),
        );
    }
}

// ---------------------------------------------------------------------------
// Four-legged beasts and aberrations. They keep the equine joint layout so
// the shared support solver walks them, with their own leg lengths and feet.

#[derive(Clone, Copy, PartialEq)]
enum Foot {
    /// An eagle's foot: three toes forward, one back, hooked claws.
    Talon,
    /// A lion's soft paw.
    Paw,
    /// A reptile's splayed toes and long dark claws.
    Claw,
    /// Webbed toes tipped with rust.
    Webbed,
    /// A broad stump with blunt nails.
    Stump,
}

#[derive(Clone, Copy)]
struct Leg {
    hip: Vec3,
    upper: f32,
    lower: f32,
    /// Radii at the hip, the knee and the ankle.
    radii: [f32; 3],
    foot: Foot,
    /// Explicit elbow/knee and wrist/ankle vectors for a bent limb recipe.
    /// None preserves the straight grounded families' established construction.
    bent: Option<[Vec3; 2]>,
    role: LimbRole,
}

impl Leg {
    fn segments(self, side: f32) -> [Vec3; 2] {
        self.bent
            .unwrap_or([Vec3::Y * -self.upper, Vec3::new(0.0, -self.lower, ANKLE_Z)])
            .map(|v| Vec3::new(v.x * side, v.y, v.z))
    }
}

/// Height of the body joint, and the depth of each foot below its ankle.
struct Stance {
    body: f32,
    depth: f32,
    front: Leg,
    back: Leg,
}

const ANKLE_Z: f32 = 0.02;

fn stance(style: Style) -> Stance {
    let leg = |x: f32, z: f32, upper: f32, lower: f32, radii: [f32; 3], foot: Foot| Leg {
        hip: Vec3::new(x, 0.0, z),
        upper,
        lower,
        radii,
        foot,
        bent: None,
        role: LimbRole::Support,
    };
    let mut s = match style {
        // Storybook beasts stand on short, heavy legs under big bodies.
        Style::Griffin => Stance {
            body: 0.62,
            depth: 0.07,
            front: Leg {
                bent: Some([Vec3::new(0.0, -0.22, -0.025), Vec3::new(0.0, -0.18, 0.045)]),
                ..leg(0.17, 0.33, 0.22, 0.18, [0.135, 0.075, 0.06], Foot::Talon)
            },
            back: Leg {
                bent: Some([Vec3::new(0.0, -0.23, 0.08), Vec3::new(0.0, -0.19, -0.06)]),
                ..leg(0.18, -0.34, 0.23, 0.19, [0.17, 0.095, 0.075], Foot::Paw)
            },
        },
        Style::Dragon => Stance {
            body: 0.60,
            depth: 0.06,
            front: Leg {
                bent: Some([
                    Vec3::new(0.04, -0.22, -0.05),
                    Vec3::new(-0.015, -0.18, 0.08),
                ]),
                ..leg(0.20, 0.29, 0.22, 0.18, [0.15, 0.095, 0.08], Foot::Claw)
            },
            back: Leg {
                bent: Some([
                    Vec3::new(0.035, -0.24, 0.13),
                    Vec3::new(-0.02, -0.19, -0.10),
                ]),
                ..leg(0.22, -0.34, 0.24, 0.19, [0.185, 0.105, 0.085], Foot::Claw)
            },
        },
        Style::Jabberwock => Stance {
            body: 0.62,
            depth: 0.06,
            front: Leg {
                hip: Vec3::new(0.24, 0.48, 0.19),
                bent: Some([
                    Vec3::new(0.035, -0.30, -0.11),
                    Vec3::new(0.025, -0.31, 0.24),
                ]),
                role: LimbRole::Grasp,
                ..leg(0.24, 0.19, 0.30, 0.31, [0.145, 0.085, 0.065], Foot::Claw)
            },
            back: Leg {
                bent: Some([Vec3::new(0.0, -0.28, 0.18), Vec3::new(0.0, -0.28, -0.16)]),
                ..leg(0.19, -0.28, 0.28, 0.28, [0.19, 0.10, 0.075], Foot::Claw)
            },
        },
        Style::Aquator => Stance {
            body: 0.42,
            depth: 0.05,
            front: Leg {
                bent: Some([Vec3::new(0.10, -0.16, -0.05), Vec3::new(0.045, -0.15, 0.08)]),
                ..leg(0.235, 0.20, 0.16, 0.15, [0.12, 0.075, 0.06], Foot::Webbed)
            },
            back: Leg {
                bent: Some([
                    Vec3::new(0.13, -0.13, 0.12),
                    Vec3::new(-0.025, -0.17, -0.08),
                ]),
                ..leg(0.245, -0.22, 0.13, 0.17, [0.17, 0.085, 0.065], Foot::Webbed)
            },
        },
        _ => Stance {
            body: 0.38,
            depth: 0.06,
            front: Leg {
                bent: Some([
                    Vec3::new(0.11, -0.115, -0.05),
                    Vec3::new(0.035, -0.125, 0.055),
                ]),
                ..leg(0.22, 0.20, 0.115, 0.125, [0.125, 0.085, 0.075], Foot::Stump)
            },
            back: Leg {
                bent: Some([
                    Vec3::new(0.11, -0.115, 0.05),
                    Vec3::new(0.035, -0.125, -0.025),
                ]),
                ..leg(0.22, -0.22, 0.115, 0.125, [0.135, 0.09, 0.075], Foot::Stump)
            },
        },
    };
    // Each hip sits where its sole meets the floor beneath the body joint.
    for l in [&mut s.front, &mut s.back] {
        if l.role == LimbRole::Support {
            let segments = l.segments(1.0);
            l.hip.y = -segments[0].y - segments[1].y + s.depth - s.body;
        }
    }
    s
}

/// A four-legged Rogue beast on its own body, head, tail and feet.
pub(super) fn beast(kit: &mut Kit, lift: Entity, look: &Look) {
    let l = look.clone();
    let style = l.style;
    let mut s = stance(style);
    let hound = l.model == CreatureModel::Hellhound;
    if hound {
        s.front.foot = Foot::Paw;
    }
    kit.rig.limb_roles = [s.front.role, s.front.role, s.back.role, s.back.role];
    kit.rig.ankle_floor = s.depth + 0.008;
    let support = if s.front.role == LimbRole::Support {
        s.front
    } else {
        s.back
    };
    kit.rig.legs = (support.upper + support.lower) / 0.84;
    // Shorter legs take shorter strides: a horse's reach at 0.85 cycles a
    // cell, scaled to these legs, so planted feet stay within reach.
    kit.rig.stride = kit.rig.stride.max(0.85 / kit.rig.legs);
    kit.rig.girth = match style {
        Style::Aquator => 0.33,
        Style::Xeroc => 0.36,
        Style::Dragon => 0.43,
        Style::Griffin => 0.30,
        Style::Jabberwock => 0.32,
        _ => 0.24,
    };
    let body = kit.joint(J::Body, lift, Vec3::Y * s.body, "body", |p| match style {
        Style::Griffin => griffin_body(p, &l),
        Style::Dragon => dragon_body(p, &l),
        Style::Jabberwock => jabberwock_body(p, &l),
        Style::Aquator => aquator_body(p, &l),
        _ => xeroc_body(p, &l),
    });
    if hound {
        dungeon_parts::hound(kit, body, &l);
    } else {
        let (neck_at, head_at) = match style {
            Style::Griffin => (Vec3::new(0.0, 0.13, 0.36), Vec3::new(0.0, 0.27, 0.14)),
            Style::Dragon => (Vec3::new(0.0, 0.14, 0.40), Vec3::new(0.0, 0.34, 0.20)),
            Style::Jabberwock => (Vec3::new(0.0, 0.50, 0.20), Vec3::new(0.0, 0.34, 0.20)),
            Style::Aquator => (Vec3::new(0.0, 0.06, 0.3), Vec3::new(0.0, 0.02, 0.06)),
            _ => (Vec3::new(0.0, 0.0, 0.34), Vec3::new(0.0, 0.02, 0.06)),
        };
        let neck = kit.joint(J::Neck, body, neck_at, "neck", |p| match style {
            Style::Griffin => griffin_neck(p, &l, head_at),
            Style::Dragon | Style::Jabberwock => scaled_neck(p, &l, head_at),
            _ => {}
        });
        let head = kit.joint(J::Head, neck, head_at, "head", |p| {
            if matches!(style, Style::Dragon | Style::Jabberwock) {
                p.set_transform(Affine3A::from_scale(ReptileHead::resolve(style).scale));
            }
            match style {
                Style::Griffin => griffin_head(p, &l),
                Style::Dragon => dragon_head(p, &l),
                Style::Jabberwock => jabberwock_head(p, &l),
                Style::Aquator => aquator_head(p, &l),
                _ => xeroc_head(p, &l),
            }
        });
        if style == Style::Griffin {
            let hinge = Vec3::new(0.0, 0.028, 0.108);
            kit.joint(J::Jaw, head, hinge, "lower beak", |p| {
                griffin_beak().emit_lower(&mut p.matte, Vec3::new(0.20, 0.17, 0.13), hinge);
            });
        } else if matches!(
            style,
            Style::Dragon | Style::Jabberwock | Style::Xeroc | Style::Aquator
        ) {
            let jaw_at = match style {
                Style::Xeroc => Vec3::new(0.0, -0.02, 0.0),
                Style::Aquator => Vec3::new(0.0, -0.02, 0.02),
                _ => ReptileHead::resolve(style).hinge(),
            };
            kit.joint(J::Jaw, head, jaw_at, "jaw", |p| beast_jaw(p, &l));
        }
        if style == Style::Aquator {
            aquator_tendrils(kit, &l, head);
        }
    }
    if style != Style::Xeroc {
        kit.joint(J::Tail, body, tail_root(style), "tail", |p| {
            beast_tail(p, &l)
        });
    }
    if !hound && matches!(style, Style::Griffin | Style::Dragon) {
        for (side, wing, tip) in [
            (1.0f32, J::WingL, J::WingTipL),
            (-1.0, J::WingR, J::WingTipR),
        ] {
            folded_wing(kit, &l, body, side, wing, tip);
        }
    }
    let legs = [
        (J::FL, J::FLs, J::HoofFL, 1.0f32, true, "fl"),
        (J::FR, J::FRs, J::HoofFR, -1.0, true, "fr"),
        (J::BL, J::BLs, J::HoofBL, 1.0, false, "bl"),
        (J::BR, J::BRs, J::HoofBR, -1.0, false, "br"),
    ];
    for (thigh, shin, foot, side, front, tag) in legs {
        let leg = if front { s.front } else { s.back };
        let [upper_vector, lower_vector] = leg.segments(side);
        let hip = Vec3::new(side * leg.hip.x, leg.hip.y, leg.hip.z);
        let (upper_color, lower_color) = leg_colors(&l, front);
        let upper = kit.joint(thigh, body, hip, &format!("leg{tag}"), |p| {
            let [r0, r1, _] = leg.radii;
            if leg.bent.is_some() {
                profiled_segment(&mut p.matte, upper_vector, r0, r0 * 1.08, r1, upper_color);
                return;
            }
            p.matte.tube(
                &[
                    Vec3::Y * leg.upper * 0.35,
                    Vec3::new(0.0, -leg.upper * 0.3, 0.012),
                    Vec3::Y * -leg.upper,
                ],
                &[
                    Vec2::splat(r0),
                    Vec2::new(r0 * 0.82, r0 * 0.9),
                    Vec2::splat(r1),
                ],
                12,
                &|_, _, _| upper_color,
            );
            p.matte.blob(
                Vec3::Y * -leg.upper,
                Vec3::splat(r1 * 1.12),
                1,
                0.0,
                upper_color,
            );
        });
        let lower = kit.joint(shin, upper, upper_vector, &format!("shin{tag}"), |p| {
            let [_, r1, r2] = leg.radii;
            if leg.bent.is_some() {
                profiled_segment(&mut p.matte, lower_vector, r1, r1 * 1.15, r2, lower_color);
                return;
            }
            p.matte.tube(
                &[
                    Vec3::ZERO,
                    Vec3::new(0.0, -leg.lower * 0.5, 0.008),
                    Vec3::new(0.0, -leg.lower, ANKLE_Z),
                ],
                &[
                    Vec2::splat(r1),
                    Vec2::splat((r1 + r2) * 0.5),
                    Vec2::splat(r2),
                ],
                12,
                &|_, _, t| upper_color.lerp(lower_color, ease(t * 2.0)),
            );
        });
        kit.joint(foot, lower, lower_vector, &format!("foot{tag}"), |p| {
            if leg.role == LimbRole::Grasp {
                claw_palm(&mut p.matte, side, 0.11, 0.105, lower_color, DARK * 2.2);
            } else {
                beast_foot(p, &l, leg.foot, s.depth, leg.radii[2], lower_color);
            }
        });
    }
}

/// A connected muscular segment around an authored bone vector. The broad
/// proximal belly narrows into a small joint instead of a cylindrical post.
fn profiled_segment(b: &mut Builder, end: Vec3, root: f32, belly: f32, joint: f32, color: Vec3) {
    let core_path = [-0.16, 0.08, 0.34, 0.72, 1.04].map(|t| end * t);
    let core_radii = [
        Vec2::new(root * 0.72, root * 0.68),
        Vec2::new(root, root * 0.9),
        Vec2::new(belly, belly * 0.86),
        Vec2::new(joint * 1.35, joint * 1.2),
        Vec2::new(joint, joint),
    ];
    let axis = end.normalize_or(Vec3::NEG_Y);
    let mut path = Vec::with_capacity(13);
    let mut radii = Vec::with_capacity(13);
    // Flesh terminates in shallow elliptical domes. When a bent joint exposes
    // either end, it reveals a rounded surface instead of a flat tube disk.
    // Keep the authored muscle/joint rings and all rig landmarks unchanged.
    for (center, radius) in profile_cap(core_path[0], -axis, core_radii[0], root * 0.55)
        .into_iter()
        .rev()
    {
        path.push(center);
        radii.push(radius);
    }
    path.extend(core_path);
    radii.extend(core_radii);
    for (center, radius) in profile_cap(core_path[4], axis, core_radii[4], joint * 0.55) {
        path.push(center);
        radii.push(radius);
    }
    // This muscle profile has uniform pigment. Keep the authored rings
    // and curvature tolerance, without extra samples for a paint map.
    b.tube_framed_gradient(&path, &radii, 16, [color; 2], Vec3::X);
}

/// A hanging, opposable claw hand: broad palm, four separate curved fingers,
/// and a thumb opposing them. Width and palm length are recipe dimensions.
fn claw_palm(b: &mut Builder, side: f32, width: f32, length: f32, skin: Vec3, claw: Vec3) {
    b.blob(
        Vec3::new(0.0, -length * 0.65, 0.0),
        Vec3::new(width, length * 0.9, width * 0.48),
        3,
        0.0,
        skin,
    );
    for finger in 0..4 {
        let across = (finger as f32 - 1.5) / 1.5;
        let x = across * width * 0.72;
        let reach = length * (1.15 - across.abs() * 0.12);
        let root = Vec3::new(x, -length * 1.15, 0.008);
        let knuckle = root + Vec3::new(across * width * 0.16, -reach * 0.56, 0.025);
        let tip = root + Vec3::new(across * width * 0.22, -reach, 0.055);
        tube(
            b,
            &[root, knuckle, tip],
            &[(0.028, 0.026), (0.025, 0.023), (0.016, 0.017)],
            skin,
        );
        tube(
            b,
            &[
                tip,
                tip + Vec3::new(0.0, -0.032, 0.036),
                tip + Vec3::new(0.0, -0.028, 0.075),
            ],
            &[(0.019, 0.018), (0.013, 0.012), (0.001, 0.001)],
            claw,
        );
    }
    let root = Vec3::new(-side * width * 0.8, -length * 0.45, 0.0);
    let middle = root + Vec3::new(-side * width * 0.65, -length * 0.45, 0.03);
    let tip = root + Vec3::new(-side * width * 0.55, -length * 0.95, 0.065);
    tube(
        b,
        &[root, middle, tip],
        &[(0.036, 0.032), (0.029, 0.027), (0.018, 0.018)],
        skin,
    );
    tube(
        b,
        &[
            tip,
            tip + Vec3::new(side * 0.02, -0.02, 0.032),
            tip + Vec3::new(side * 0.052, -0.012, 0.055),
        ],
        &[(0.021, 0.019), (0.012, 0.011), (0.001, 0.001)],
        claw,
    );
}

fn tail_root(style: Style) -> Vec3 {
    match style {
        Style::Griffin => Vec3::new(0.0, 0.1, -0.52),
        Style::Dragon => Vec3::new(0.0, 0.04, -0.56),
        Style::Jabberwock => Vec3::new(0.0, -0.02, -0.46),
        _ => Vec3::new(0.0, 0.02, -0.38),
    }
}

fn leg_colors(l: &Look, front: bool) -> (Vec3, Vec3) {
    if l.model == CreatureModel::Hellhound {
        return (l.skin, l.skin.lerp(l.cloth, 0.76));
    }
    match l.style {
        // Eagle forelegs: feathered above, yellow-brown scaly shanks below.
        Style::Griffin if front => (l.cloth, Vec3::new(0.62, 0.46, 0.2)),
        Style::Xeroc => (l.skin, l.skin),
        _ => (l.skin, l.skin * 0.92),
    }
}

/// Feet below the ankle pivot, toes forward, the sole at `-depth`.
fn beast_foot(p: &mut Parts, l: &Look, foot: Foot, depth: f32, ankle: f32, color: Vec3) {
    let claw = DARK * 2.2;
    let sole = -depth;
    match foot {
        Foot::Talon => {
            grounded_pad(
                &mut p.matte,
                depth,
                Vec2::new(ankle * 1.2, ankle * 1.15),
                color,
            );
            for (x, z) in [
                (-0.075f32, 0.105f32),
                (0.0, 0.13),
                (0.075, 0.105),
                (0.0, -0.08),
            ] {
                let tip = Vec3::new(x, sole + 0.012, z);
                tube(
                    &mut p.matte,
                    &[Vec3::Y * sole * 0.6, tip * 0.6 + Vec3::Y * sole * 0.4, tip],
                    &[(0.022, 0.02), (0.017, 0.015), (0.013, 0.012)],
                    color,
                );
                let out = Vec3::new(x, 0.0, z).normalize_or(Vec3::Z);
                tube(
                    &mut p.matte,
                    &[
                        tip,
                        tip + out * 0.03 + Vec3::Y * 0.004,
                        tip + out * 0.045 - Vec3::Y * 0.014,
                    ],
                    &[(0.01, 0.01), (0.007, 0.007), (0.001, 0.001)],
                    claw,
                );
            }
        }
        Foot::Paw => {
            p.matte.blob(
                Vec3::new(0.0, sole * 0.55, 0.03),
                Vec3::new(0.068, depth * 0.55, 0.085),
                2,
                0.0,
                color,
            );
            for k in 0..4 {
                let x = (k as f32 - 1.5) * 0.03;
                let toe = Vec3::new(x, sole + 0.02, 0.1 - (x.abs() * 0.5));
                p.matte
                    .blob(toe, Vec3::new(0.02, 0.02, 0.024), 0, 0.0, color * 0.95);
                p.matte.prism(
                    toe + Vec3::Z * 0.015,
                    toe + Vec3::new(0.0, -0.012, 0.035),
                    0.006,
                    0.0,
                    4,
                    claw,
                    0.0,
                );
            }
        }
        Foot::Claw => {
            grounded_pad(
                &mut p.matte,
                depth,
                Vec2::new(ankle * 1.4, ankle * 1.55),
                color,
            );
            let root = Vec3::new(0.0, sole + 0.033, 0.025);
            for k in 0..4 {
                let a = (k as f32 - 1.5) * 0.50;
                let tip = Vec3::new(a.sin() * 0.145, sole + 0.018, a.cos() * 0.145 + 0.03);
                let start = root + Vec3::X * (k as f32 - 1.5) * 0.018;
                tube(
                    &mut p.matte,
                    &[start, start.lerp(tip, 0.55) + Vec3::Y * 0.012, tip],
                    &[(0.033, 0.025), (0.026, 0.020), (0.019, 0.016)],
                    color * (0.95 + 0.03 * k as f32),
                );
                let out = (tip - start).with_y(0.0).normalize_or(Vec3::Z);
                tube(
                    &mut p.matte,
                    &[
                        tip,
                        tip + out * 0.035 + Vec3::Y * 0.004,
                        tip + out * 0.055 - Vec3::Y * 0.018,
                    ],
                    &[(0.015, 0.013), (0.009, 0.008), (0.001, 0.001)],
                    claw,
                );
            }
        }
        Foot::Webbed => {
            // A broad low palm carries the web, rather than four thin toes
            // sprouting from a narrow ankle. The fan remains below the ankle.
            grounded_pad(&mut p.matte, depth, Vec2::new(0.115, 0.10), color);
            let root = Vec3::new(0.0, sole + 0.022, 0.025);
            let toes: Vec<_> = (0..4)
                .map(|k| {
                    let a = (k as f32 - 1.5) * 0.49;
                    Vec3::new(a.sin() * 0.18, sole + 0.014, a.cos() * 0.18 + 0.025)
                })
                .collect();
            for (k, tip) in toes.iter().enumerate() {
                tube(
                    &mut p.matte,
                    &[
                        root + Vec3::X * (k as f32 - 1.5) * 0.025,
                        root.lerp(*tip, 0.55) + Vec3::Y * 0.012,
                        *tip,
                    ],
                    &[(0.028, 0.022), (0.024, 0.018), (0.016, 0.014)],
                    color * (0.95 + 0.03 * k as f32),
                );
                p.matte.blob(
                    *tip + Vec3::Z * 0.012,
                    Vec3::new(0.021, 0.014, 0.026),
                    1,
                    0.0,
                    l.trim,
                );
            }
            membrane(
                &mut p.matte,
                root - Vec3::Y * 0.01,
                &toes,
                Vec3::Y,
                l.skin * 0.6,
            );
        }
        Foot::Stump => {
            grounded_pad(&mut p.matte, depth, Vec2::new(0.125, 0.115), color);
            for k in 0..3 {
                let x = (k as f32 - 1.0) * 0.075;
                p.matte.blob(
                    Vec3::new(x, sole + 0.022, 0.13 - x.abs() * 0.25),
                    Vec3::new(0.039, 0.022, 0.045),
                    1,
                    0.0,
                    BONE * 0.85,
                );
            }
        }
    }
}

/// A low load-bearing palm/sole shared by webbed and blunt crawling feet.
/// Its bottom ring is planar at the foot's authored ground-contact depth.
fn grounded_pad(b: &mut Builder, depth: f32, extent: Vec2, color: Vec3) {
    b.tube(
        &[
            Vec3::new(0.0, 0.0, 0.025),
            Vec3::new(0.0, -depth * 0.6, 0.025),
            Vec3::new(0.0, -depth, 0.025),
        ],
        &[extent * 0.55, extent, extent * 0.96],
        16,
        &|_, _, _| color,
    );
}

/// A row of dorsal spines or frills from `from` to `to`, shortening at both ends.
fn spines(b: &mut Builder, from: Vec3, to: Vec3, count: u32, height: f32, color: Vec3) {
    supported_spines(b, from, to, count, height, color, &Some);
}

/// Keep one spine shape recipe while letting its owning surface resolve seats.
#[allow(clippy::too_many_arguments)]
fn supported_spines(
    b: &mut Builder,
    from: Vec3,
    to: Vec3,
    count: u32,
    height: f32,
    color: Vec3,
    seat: &impl Fn(Vec3) -> Option<Vec3>,
) {
    for k in 0..count {
        let t = (k as f32 + 0.5) / count as f32;
        let Some(root) = seat(from.lerp(to, t)) else {
            continue;
        };
        let h = height * (0.4 + 0.6 * (t * PI).sin());
        let back = (from - to).normalize_or(Vec3::NEG_Z);
        b.tube_framed(
            &[
                root,
                root + Vec3::Y * h * 0.6 - back * h * 0.15,
                root + Vec3::Y * h - back * h * 0.45,
            ],
            &[
                Vec2::new(h * 0.42, 0.012),
                Vec2::new(h * 0.25, 0.008),
                Vec2::splat(0.002),
            ],
            6,
            &|_, _, t| color * (1.0 - 0.2 * t),
            Some(back),
        );
    }
}

/// A dorsal attachment sits in its own emitted skin, not in a nominal
/// skeleton line or a previously composited unrelated mesh.
fn surface_attachment(
    support: &Builder,
    at: Vec3,
    outward: Vec3,
    embed: f32,
) -> Option<Vec3> {
    let outward = outward.normalize();
    support
        .outer_surface(at - outward, outward)
        .map(|hit| hit - outward * embed)
}

fn dorsal_root(support: &Builder, at: Vec3, embed: f32) -> Option<Vec3> {
    surface_attachment(support, at, Vec3::Y, embed)
}

/// Subtle mottling in local skin coordinates, shared by scaled anatomy.
fn reptile_dorsal_pigment(base: Vec3, at: Vec3) -> Vec3 {
    let cell = (at.x * 61.0).sin() * (at.y * 57.0 + at.z * 43.0).cos();
    base * (0.93 + 0.08 * cell)
}

/// Reptile skin and ventral bands share the same soft pigment transition on
/// each anatomical surface. Keep the pigment coordinate independent of
/// whether the part is horizontal (tail) or upright (breast/neck).
fn reptile_pigment(base: Vec3, belly: Vec3, at: Vec3, along: f32, ventral: f32) -> Vec3 {
    let hide = reptile_dorsal_pigment(base, at);
    let band = ((along * 38.0).sin() * 0.5 + 0.5).powi(4);
    hide.lerp(belly * (0.92 + 0.08 * band), ventral)
}

fn ventral_pigment(normal: Vec3) -> f32 {
    pigment_edge(-normal.y, 0.35, 0.16)
}

fn scaled(base: Vec3, belly: Vec3, at: Vec3, normal: Vec3) -> Vec3 {
    reptile_pigment(base, belly, at, at.z, ventral_pigment(normal))
}

/// An upright chest has a breast stripe as well as the underside of the
/// abdomen. Merge the two fields rather than switch to a flat paint patch.
fn jabberwock_breast(base: Vec3, belly: Vec3, at: Vec3, normal: Vec3) -> Vec3 {
    let stripe = pigment_edge(normal.z, 0.35, 0.16)
        * pigment_edge(at.z, 0.0, 0.045)
        * pigment_edge(-at.x.abs(), -0.18, 0.05);
    reptile_pigment(
        base,
        belly,
        at,
        at.y + at.z * 0.35,
        stripe.max(ventral_pigment(normal)),
    )
}

fn reptile_neck_pigment(base: Vec3, belly: Vec3, at: Vec3, normal: Vec3, axis: Vec3) -> Vec3 {
    let front = pigment_edge(normal.z, 0.45, 0.16);
    let below = pigment_edge(-normal.y, 0.5, 0.16);
    reptile_pigment(base, belly, at, at.dot(axis), front.max(below))
}

#[cfg(test)]
mod reptile_pigment_tests {
    use super::*;

    const GREEN: Vec3 = Vec3::new(0.25, 0.50, 0.23);
    const CREAM: Vec3 = Vec3::new(0.88, 0.74, 0.46);

    #[test]
    fn breast_stripe_has_soft_margins_and_a_visible_colored_center() {
        let color = |x: f32| jabberwock_breast(GREEN, CREAM, Vec3::new(x, 0.35, 0.3), Vec3::Z);
        let center = color(0.0);
        let flank = color(0.26);
        assert!(center.distance(CREAM) < 0.11);
        assert!(flank.distance(GREEN) < 0.12);
        assert!(center.distance(flank) > 0.40);
        let middle = color(0.18);
        assert!(middle.distance(GREEN) > 0.12 && middle.distance(CREAM) > 0.12);
        for i in 10..26 {
            let x = i as f32 * 0.01;
            assert!(color(x).distance(color(x + 0.01)) < 0.16, "edge at {x}");
            assert!(color(-x).is_finite());
        }
    }

    #[test]
    fn belly_and_neck_blend_without_erasing_dorsal_color() {
        let at = Vec3::new(0.025, 0.11, 0.2);
        let neck = |z: f32| {
            let n = Vec3::new((1.0 - z * z).max(0.0).sqrt(), 0.0, z);
            reptile_neck_pigment(GREEN, CREAM, at, n, Vec3::Y)
        };
        let side = neck(0.0);
        let front = neck(1.0);
        assert!(side.distance(GREEN) < 0.12 && front.distance(CREAM) < 0.11);
        for i in 0..99 {
            let z = i as f32 * 0.01;
            assert!(neck(z).distance(neck(z + 0.01)) < 0.06);
        }
        let lower = |y: f32| {
            let normal = Vec3::new((1.0 - y * y).max(0.0).sqrt(), y, 0.0);
            scaled(GREEN, CREAM, at, normal)
        };
        assert!(lower(-1.0).distance(CREAM) < 0.11);
        assert!(lower(1.0).distance(GREEN) < 0.12);
        assert!(lower(-0.34).distance(lower(-0.36)) < 0.1);
    }
}

fn griffin_body(p: &mut Parts, l: &Look) {
    let hound = l.model == CreatureModel::Hellhound;
    // Tuck up behind the ribs, leaving the two shoulder insertions intact.
    let waist = if hound {
        if l.v.woman {
            0.167
        } else {
            0.193
        }
    } else {
        0.255
    };
    let mut torso = Sculpt::default();
    torso
        .add(
            Ellipsoid(
                Vec3::new(0.0, if hound { 0.046 } else { -0.01 }, -0.05),
                Vec3::new(0.24, waist, 0.43),
            ),
            0.0,
        )
        .add(
            Ellipsoid(Vec3::new(0.0, 0.03, 0.3), Vec3::new(0.265, 0.29, 0.24)),
            0.08,
        )
        .add(
            Ellipsoid(Vec3::new(0.0, 0.02, -0.38), Vec3::new(0.255, 0.26, 0.23)),
            0.07,
        );
    // Feathered shoulders continue into the upper forelegs, concealing their
    // insertion inside the breast instead of presenting separate capped posts.
    for side in [-1.0, 1.0] {
        torso.add(
            Ellipsoid(
                Vec3::new(side * 0.17, -0.10, 0.31),
                Vec3::new(0.14, 0.19, 0.16),
            ),
            0.055,
        );
    }
    let (lion, feathers) = (l.skin, l.cloth);
    torso.mesh(
        &mut p.matte,
        Vec3::new(-0.33, -0.32, -0.66),
        Vec3::new(0.33, 0.35, 0.58),
        0.012,
        &|at, normal| {
            // Feathers cover the eagle forequarters; the lion begins behind.
            if hound {
                let saddle = ease((normal.y + 0.12) * 1.2);
                let brindle = (at.z * 57. + 4. * at.y.sin()).sin();
                return lion.lerp(feathers, 0.36 * saddle) * (1.04 + 0.07 * brindle);
            }
            let front = ease((at.z - 0.05) / 0.25);
            let scallop = 0.9 + 0.1 * ((at.z * 46.0).sin() * (at.x * 40.0).cos()).abs();
            let belly = if normal.y < -0.4 { 1.06 } else { 1.0 };
            lion.lerp(feathers * scallop, front) * belly
        },
    );
    if hound {
        return;
    }
    // Long breast feathers where the eagle meets the lion.
    for k in 0..14 {
        let a = (k as f32 / 13.0 - 0.5) * 2.4;
        let root = Vec3::new(a.sin() * 0.2, -0.02 + a.cos() * 0.1, 0.24 + a.cos() * 0.08);
        let out = Vec3::new(a.sin() * 0.4, 0.0, -0.4).normalize();
        feather(
            p,
            root,
            out,
            0.14,
            0.05,
            l.cloth * (0.86 + 0.2 * rand(104, k)),
        );
    }
}

fn dragon_body(p: &mut Parts, l: &Look) {
    let mut torso = Sculpt::default();
    torso
        .add(
            Ellipsoid(Vec3::new(0.0, -0.015, -0.05), Vec3::new(0.285, 0.285, 0.46)),
            0.0,
        )
        .add(
            Ellipsoid(Vec3::new(0.0, 0.025, 0.29), Vec3::new(0.26, 0.28, 0.24)),
            0.08,
        )
        .add(
            Ellipsoid(Vec3::new(0.0, 0.015, -0.37), Vec3::new(0.27, 0.28, 0.24)),
            0.08,
        );
    for side in [-1.0, 1.0] {
        torso
            .add(
                Ellipsoid(
                    Vec3::new(side * 0.20, -0.09, 0.29),
                    Vec3::new(0.17, 0.22, 0.20),
                ),
                0.055,
            )
            .add(
                Ellipsoid(
                    Vec3::new(side * 0.18, -0.08, -0.34),
                    Vec3::new(0.19, 0.24, 0.24),
                ),
                0.055,
            );
    }
    let (red, belly) = (l.skin, l.cloth);
    let mut support = p.chitin.empty_like();
    torso.mesh(
        &mut support,
        Vec3::new(-0.43, -0.37, -0.68),
        Vec3::new(0.43, 0.36, 0.59),
        0.012,
        &|at, normal| scaled(red, belly, at, normal),
    );
    supported_spines(
        &mut p.stone,
        Vec3::new(0.0, 0.27, 0.40),
        Vec3::new(0.0, 0.25, -0.55),
        9,
        0.1,
        l.cloth * 0.9,
        &|at| dorsal_root(&support, at, 0.008),
    );
    p.chitin.absorb(support);
}

fn jabberwock_body(p: &mut Parts, l: &Look) {
    // A low, weight-bearing pelvis carries a tapering abdomen and high chest.
    // Scapulae overlap the free arm roots; haunches overlap the bent hind legs.
    let mut torso = Sculpt::default();
    torso
        .add(
            Ellipsoid(Vec3::new(0.0, 0.015, -0.27), Vec3::new(0.25, 0.26, 0.30)),
            0.0,
        )
        .add(
            Capsule(
                Vec3::new(0.0, 0.07, -0.19),
                Vec3::new(0.0, 0.35, 0.12),
                0.18,
                0.23,
            ),
            0.08,
        )
        .add(
            Ellipsoid(Vec3::new(0.0, 0.39, 0.16), Vec3::new(0.27, 0.28, 0.25)),
            0.08,
        );
    for side in [-1.0, 1.0] {
        torso
            .add(
                Ellipsoid(
                    Vec3::new(side * 0.20, 0.41, 0.14),
                    Vec3::new(0.15, 0.20, 0.20),
                ),
                0.055,
            )
            .add(
                Ellipsoid(
                    Vec3::new(side * 0.15, -0.025, -0.27),
                    Vec3::new(0.17, 0.22, 0.24),
                ),
                0.055,
            );
    }
    let (green, belly) = (l.skin, l.cloth);
    let mut support = p.matte.empty_like();
    torso.mesh(
        &mut support,
        Vec3::new(-0.39, -0.29, -0.62),
        Vec3::new(0.39, 0.72, 0.49),
        0.012,
        &|at, normal| jabberwock_breast(green, belly, at, normal),
    );
    // Orange frills along the spine, and scale-feathers at the shoulders.
    let mut crest = p.matte.empty_like();
    supported_spines(
        &mut crest,
        Vec3::new(0.0, 0.64, 0.12),
        Vec3::new(0.0, 0.2, -0.5),
        10,
        0.12,
        l.trim,
        &|at| dorsal_root(&support, at, 0.008),
    );
    // The shoulder frills mount to the same emitted torso as the dorsal
    // crest. Keep the support isolated until the complete crest is built.
    for side in [-1.0f32, 1.0] {
        for k in 0..5 {
            let preferred = Vec3::new(side * 0.27, 0.51 - k as f32 * 0.05, 0.18 - k as f32 * 0.04);
            let Some(root) = surface_attachment(&support, preferred, Vec3::X * side, 0.008) else {
                continue;
            };
            leaf(
                &mut crest,
                root,
                Vec3::new(side * 0.6, -0.3, -0.7),
                0.1,
                0.04,
                l.trim * (0.85 + 0.25 * rand(105, k)),
            );
        }
    }
    p.matte.absorb(support);
    p.matte.absorb(crest);
}

fn aquator_hide(teal: Vec3, cream: Vec3, rust: Vec3, at: Vec3, normal: Vec3) -> Vec3 {
    let underside = pigment_edge(-normal.y, 0.3, 0.16);
    let breast = pigment_edge(normal.z, 0.5, 0.16) * pigment_edge(-at.y, -0.05, 0.035);
    // The rust field belongs to the skin, not its paler underside.
    let spot = (at.x * 23.0 + 1.3).sin() * (at.z * 19.0).cos() * (at.y * 17.0 + 0.7).sin();
    let skin = (teal * (0.92 + 0.1 * normal.y)).lerp(rust * 0.95, pigment_edge(spot, 0.42, 0.12));
    skin.lerp(cream, underside.max(breast))
}

#[cfg(test)]
mod aquator_pigment_tests {
    use super::*;

    #[test]
    fn skin_pigment_fades_across_breast_and_flank_without_losing_the_palette() {
        let teal = Vec3::new(0.1, 0.6, 0.65);
        let cream = Vec3::new(0.9, 0.85, 0.65);
        let rust = Vec3::new(0.95, 0.28, 0.12);
        let shade = |at, normal| aquator_hide(teal, cream, rust, at, normal);

        // A shoulder crossing the old hard breast boundary cannot jump
        // directly from cream to teal across adjacent pigment samples.
        let normal = Vec3::Z;
        let below = shade(Vec3::new(0.0, 0.049, 0.12), normal);
        let above = shade(Vec3::new(0.0, 0.051, 0.12), normal);
        assert!(above.distance(below) < 0.09);
        assert_eq!(shade(Vec3::new(0.0, -0.16, 0.0), Vec3::NEG_Y), cream);

        assert_eq!(pigment_edge(0.0, 0.42, 0.12), 0.0);
        assert_eq!(pigment_edge(1.0, 0.42, 0.12), 1.0);
        assert!((pigment_edge(0.42, 0.42, 0.12) - 0.5).abs() < 0.0001);
        assert!((pigment_edge(0.43, 0.42, 0.12) - pigment_edge(0.41, 0.42, 0.12)).abs() < 0.14);
    }
}

fn aquator_body(p: &mut Parts, l: &Look) {
    // A compact amphibian ribcage narrows between the shoulder girdle and
    // powerful lateral haunches. Limb roots overlap these connected masses.
    let mut torso = Sculpt::default();
    torso
        .add(
            Ellipsoid(Vec3::new(0.0, 0.025, -0.02), Vec3::new(0.30, 0.21, 0.36)),
            0.0,
        )
        .add(
            Ellipsoid(Vec3::new(0.0, -0.06, 0.19), Vec3::new(0.27, 0.15, 0.20)),
            0.06,
        );
    for side in [-1.0, 1.0] {
        let haunch = super::anatomy::aquator_haunch(side);
        torso
            .add(
                Ellipsoid(
                    Vec3::new(side * 0.235, -0.035, 0.18),
                    Vec3::new(0.13, 0.15, 0.18),
                ),
                0.045,
            )
            .add(Ellipsoid(haunch.center, haunch.radii), 0.055);
    }
    let (teal, cream, rust) = (l.skin, l.cloth, l.trim);
    torso.mesh(
        &mut p.matte,
        Vec3::new(-0.48, -0.27, -0.47),
        Vec3::new(0.48, 0.30, 0.44),
        0.012,
        &|at, normal| aquator_hide(teal, cream, rust, at, normal),
    );
    // A crest of flexible dorsal gills.
    for k in 0..7 {
        let z = 0.12 - k as f32 * 0.07;
        let root = torso.onto(Vec3::new(0.0, 0.5, z), Vec3::NEG_Y) - Vec3::Y * 0.006;
        let h = 0.14 - (k as f32 - 2.0).abs() * 0.012;
        p.matte.tube_framed(
            &[
                root,
                root + Vec3::new(0.0, h * 0.6, -0.03),
                root + Vec3::new(0.0, h, -0.09),
            ],
            &[
                Vec2::new(0.035, 0.008),
                Vec2::new(0.03, 0.006),
                Vec2::splat(0.002),
            ],
            6,
            &|_, _, t| rust.lerp(rust * 0.55, t),
            Some(Vec3::Z),
        );
    }
}

fn xeroc_shell_finish(look: &Look, key: u64) -> ShellFinish {
    // The rigid scutes are slightly deeper than the soft flesh. A muted
    // warm bevel retains a rocky edge without washing out the mauve crown.
    let crown = look.skin * 0.88;
    ShellFinish {
        crown,
        rim: crown.lerp(look.cloth, 0.22),
        key,
    }
}

fn xeroc_body(p: &mut Parts, l: &Look) {
    // The connected under-shell supports a few overlapping, thick scutes.
    // Pigment alone cannot establish the silhouette of an armored creature.
    let mut shell = Sculpt::default();
    shell
        .add(
            Ellipsoid(Vec3::new(0.0, 0.08, -0.02), Vec3::new(0.34, 0.2, 0.4)),
            0.0,
        )
        .carve(Beyond(Vec3::NEG_Y, 0.02), 0.02);
    let plate = l.skin;
    shell.mesh(
        &mut p.matte,
        Vec3::new(-0.4, -0.05, -0.46),
        Vec3::new(0.4, 0.32, 0.46),
        0.011,
        &|_, _| plate * 0.63,
    );
    for row in 0..3 {
        let z = 0.2 - row as f32 * 0.22;
        let length = (z + 0.02) / 0.4;
        let cross = (1.0 - length * length).sqrt();
        for (column, angle) in [-0.86f32, 0.0, 0.86].into_iter().enumerate() {
            ShellPlate::on_ellipsoid(
                Vec3::new(0.0, 0.08, -0.02),
                Vec3::new(0.34, 0.2, 0.4),
                Vec3::new(cross * angle.sin(), cross * angle.cos(), length),
                Vec2::new(if angle == 0.0 { 0.17 } else { 0.15 }, 0.18),
                0.035,
                0.018,
            )
            .emit(
                &mut p.matte,
                xeroc_shell_finish(l, row as u64 * 3 + column as u64),
            );
        }
    }
    p.matte.blob(
        Vec3::new(0.0, -0.03, 0.0),
        Vec3::new(0.27, 0.1, 0.32),
        2,
        0.0,
        l.cloth,
    );
}

fn griffin_neck(p: &mut Parts, l: &Look, head: Vec3) {
    let mut neck = Sculpt::default();
    neck.add(
        Ellipsoid(Vec3::new(0.0, -0.055, -0.055), Vec3::new(0.20, 0.18, 0.20)),
        0.0,
    )
    .add(Ellipsoid(head * 0.38, Vec3::new(0.17, 0.17, 0.175)), 0.065)
    .add(Ellipsoid(head * 0.84, Vec3::new(0.125, 0.14, 0.145)), 0.05);
    neck.mesh(
        &mut p.matte,
        Vec3::new(-0.26, -0.25, -0.28),
        Vec3::new(0.26, 0.43, 0.36),
        0.01,
        &|_, _| l.cloth,
    );
    for row in 0..3 {
        let t = 0.12 + row as f32 * 0.30;
        for k in 0..9 {
            let a = (k as f32 + row as f32 * 0.5) / 9.0 * TAU;
            let radial = Vec3::new(a.sin(), 0.0, a.cos());
            let root = root_on_support(&neck, head * t + radial * 0.45, -radial, 0.008);
            let down = (Vec3::NEG_Y + radial * 0.5).normalize();
            vane(
                &mut p.matte,
                root,
                down,
                0.16,
                0.070,
                Vec3::new(a.cos(), 0.0, -a.sin()),
                l.cloth * (0.88 + 0.10 * rand(106, k + row * 9)),
                None,
            );
        }
    }
}

fn scaled_neck(p: &mut Parts, l: &Look, head: Vec3) {
    let shape = ReptileHead::resolve(l.style);
    let lobes = [
        (
            Vec3::new(0.0, -0.055, -0.055),
            Vec3::new(0.16, 0.16, 0.17) * shape.scale,
        ),
        (head * 0.36, Vec3::new(0.125, 0.145, 0.14) * shape.scale),
        (head * 0.85, Vec3::new(0.09, 0.12, 0.10) * shape.scale),
    ];
    let mut neck = Sculpt::default();
    let mut low = Vec3::splat(f32::INFINITY);
    let mut high = Vec3::splat(f32::NEG_INFINITY);
    for (center, radii) in lobes {
        neck.add(Ellipsoid(center, radii), 0.055);
        low = low.min(center - radii - Vec3::splat(0.05));
        high = high.max(center + radii + Vec3::splat(0.05));
    }
    let axis = head.normalize_or(Vec3::Y);
    neck.mesh(&mut p.matte, low, high, 0.01, &|at, normal| {
        reptile_neck_pigment(l.skin, l.cloth, at, normal, axis)
    });
    let crest = if l.style == Style::Jabberwock {
        l.trim
    } else {
        l.cloth * 0.9
    };
    for k in 0..6 {
        let t = (k as f32 + 0.5) / 6.0;
        let root = neck.onto(head * t + Vec3::NEG_Z * 0.5, Vec3::Z);
        spines(
            &mut p.matte,
            root,
            root + Vec3::new(0.0, 0.01, -0.02),
            1,
            0.08,
            crest,
        );
    }
}

fn griffin_beak() -> super::raptor_parts::HookedBeak {
    super::raptor_parts::HookedBeak {
        root: Vec3::new(0.0, 0.045, 0.14),
        length: 0.175,
        half_width: 0.068,
        depth: 0.085,
        hook: 0.065,
    }
}

fn griffin_head_pigment(cream: Vec3, crown: Vec3, at: Vec3, normal: Vec3) -> Vec3 {
    // Let the crown follow the skull into the crest, with a shorter brow
    // on the beak side. The cere remains a distinct patch at the beak root.
    let crown_edge = 0.61 + 0.13 * pigment_edge(at.z, 0.04, 0.075);
    let cap = pigment_edge(normal.y, crown_edge, 0.19);
    let cere = pigment_edge(at.z, 0.13, 0.012) * pigment_edge(-at.y, -0.125, 0.012);
    cream
        .lerp(crown, cap)
        .lerp(Vec3::new(0.93, 0.67, 0.18), cere)
}

fn griffin_head(p: &mut Parts, l: &Look) {
    let mut skull = Sculpt::default();
    skull
        .add(
            Ellipsoid(Vec3::new(0.0, 0.065, -0.005), Vec3::new(0.15, 0.14, 0.15)),
            0.0,
        )
        .add(
            Ellipsoid(Vec3::new(0.0, -0.005, 0.035), Vec3::new(0.13, 0.085, 0.125)),
            0.045,
        )
        .add(
            Ellipsoid(Vec3::new(0.0, 0.16, 0.07), Vec3::new(0.125, 0.032, 0.075)),
            0.025,
        )
        .add(
            Ellipsoid(Vec3::new(0.0, 0.075, 0.13), Vec3::new(0.083, 0.05, 0.06)),
            0.025,
        );
    let frames = animal_eye_sockets(
        &mut skull,
        Vec3::new(0.0, 0.115, 0.08),
        0.11,
        0.028,
        Vec3::new(0.78, 0.16, 0.62),
    );
    let (cream, crown) = (l.cloth, l.skin);
    skull.mesh(
        &mut p.matte,
        Vec3::new(-0.20, -0.115, -0.19),
        Vec3::new(0.20, 0.24, 0.215),
        0.007,
        &|at, normal| griffin_head_pigment(cream, crown, at, normal),
    );
    griffin_beak().emit_upper(&mut p.matte, Vec3::new(0.14, 0.12, 0.10));
    animal_eyes(p, frames, 0.028, Vec3::new(0.85, 0.55, 0.12), cream, None);
    // Raised, swept groups follow the skull arc rather than one flat crown plane.
    for k in 0..5 {
        let u = (k as f32 - 2.0) / 2.0;
        let root = root_on_support(
            &skull,
            Vec3::new(u * 0.10, 0.32, -0.05 - u.abs() * 0.025),
            Vec3::NEG_Y,
            0.012,
        );
        vane(
            &mut p.matte,
            root,
            Vec3::new(u * 0.28, 0.85 - u.abs() * 0.25, -1.0),
            0.17,
            0.052,
            Vec3::new(1.0, -u * 0.4, 0.0),
            crown * (0.9 + 0.1 * rand(107, k)),
            None,
        );
    }
}

#[cfg(test)]
#[test]
fn griffin_crown_and_cere_feather_without_losing_their_core_colors() {
    let cream = Vec3::new(0.87, 0.80, 0.65);
    let crown = Vec3::new(0.66, 0.38, 0.17);
    let cere = Vec3::new(0.93, 0.67, 0.18);
    assert_eq!(
        griffin_head_pigment(cream, crown, Vec3::ZERO, Vec3::X),
        cream
    );
    assert_eq!(
        griffin_head_pigment(cream, crown, Vec3::ZERO, Vec3::Y),
        crown
    );
    assert_eq!(
        griffin_head_pigment(cream, crown, Vec3::new(0.0, 0.08, 0.17), Vec3::Z),
        cere
    );
    let crown_border = |y: f32| {
        let n = Vec3::new((1.0 - y * y).sqrt(), y, 0.0);
        griffin_head_pigment(cream, crown, Vec3::ZERO, n)
    };
    let cere_border = |z| griffin_head_pigment(cream, crown, Vec3::new(0.0, 0.08, z), Vec3::Z);
    for (a, b) in [
        (crown_border(0.64), crown_border(0.66)),
        (cere_border(0.129), cere_border(0.131)),
    ] {
        assert!(
            (0.01..0.09).contains(&a.distance(b)),
            "abrupt or flat border: {a}/{b}"
        );
    }
}

/// Horned reptile skulls share a snout, brow and teeth; the jaw is its own joint.
fn reptile_skull(p: &mut Parts, l: &Look, length: f32) -> Sculpt {
    let mut skull = Sculpt::default();
    skull
        .add(
            Ellipsoid(Vec3::new(0.0, 0.05, 0.0), Vec3::new(0.1, 0.09, 0.11)),
            0.0,
        )
        .add(
            Ellipsoid(
                Vec3::new(0.0, 0.03, 0.15 * length),
                Vec3::new(0.07, 0.055, 0.13 * length),
            ),
            0.05,
        );
    for side in [-1.0f32, 1.0] {
        skull.add(
            Ellipsoid(
                Vec3::new(side * 0.055, 0.11, 0.06),
                Vec3::new(0.035, 0.02, 0.05),
            ),
            0.02,
        );
    }
    let frames = animal_eye_sockets(
        &mut skull,
        Vec3::new(0.0, 0.09, 0.07),
        0.06,
        0.019,
        Vec3::new(0.85, 0.2, 0.48),
    );
    let nostrils = super::muzzle_parts::PairedRecess::seat_above(
        &mut skull,
        Vec3::new(0.0, 0.20, 0.245 * length),
        0.025,
        Vec3::new(0.011, 0.014, 0.015),
    );
    let (skin, belly) = (l.skin, l.cloth);
    skull.mesh(
        &mut p.matte,
        Vec3::new(-0.14, -0.06, -0.14),
        Vec3::new(0.14, 0.17, 0.3 * length + 0.04),
        0.005,
        &|at, normal| scaled(skin, belly, at, normal).lerp(DARK, nostrils.coverage(at)),
    );
    for side in [-1.0f32, 1.0] {
        // Teeth along the upper jaw.
        for k in 0..4 {
            let z = 0.08 + k as f32 * 0.045 * length;
            p.matte.prism(
                Vec3::new(side * 0.05, -0.0, z),
                Vec3::new(side * 0.048, -0.035, z + 0.005),
                0.009,
                0.0,
                3,
                BONE,
                0.0,
            );
        }
    }
    animal_eyes(p, frames, 0.019, Vec3::new(0.95, 0.7, 0.12), skin, None);
    skull
}

// The jaw shares the shortened muzzle and the adult rig's hinge. The
// enlarged cranium and eye sockets are local to the juvenile form.
fn whelp_head(p: &mut Parts, l: &Look) {
    let mut skull = Sculpt::default();
    skull
        .add(
            Ellipsoid(Vec3::new(0., 0.083, -0.015), Vec3::new(0.152, 0.144, 0.144)),
            0.,
        )
        .add(
            Ellipsoid(Vec3::new(0., 0.035, 0.136), Vec3::new(0.097, 0.062, 0.092)),
            0.034,
        );
    let size = if l.v.woman { 0.058 } else { 0.054 };
    let eyes = animal_eye_sockets(
        &mut skull,
        Vec3::new(0., 0.113, 0.075),
        0.087,
        size,
        Vec3::new(0.73, 0.09, 0.78),
    );
    let nostrils = super::muzzle_parts::PairedRecess::seat_above(
        &mut skull,
        Vec3::new(0., 0.20, 0.19),
        0.032,
        Vec3::new(0.012, 0.015, 0.016),
    );
    skull.mesh(
        &mut p.matte,
        Vec3::new(-0.18, -0.084, -0.18),
        Vec3::new(0.18, 0.25, 0.25),
        0.006,
        &|at, normal| {
            let hide = scaled(l.skin, l.cloth, at, normal);
            // Warm gold freckles are part of the cheek surface.
            let cheek = Vec2::new(at.z, at.y);
            let mut shade = hide.lerp(l.cloth, 0.84 * pigment_edge(-at.y, -0.013, 0.013));
            if at.x.abs() > 0.063 {
                for (z, y, r) in [
                    (0.064, 0.048, 0.014),
                    (0.087, 0.029, 0.011),
                    (0.105, 0.045, 0.009),
                    (0.047, 0.026, 0.009),
                ] {
                    let mask = pigment_edge(-cheek.distance(Vec2::new(z, y)), -r, 0.004);
                    shade = shade.lerp(Vec3::new(1., 0.62, 0.093), mask);
                }
            }
            shade.lerp(DARK, nostrils.coverage(at))
        },
    );
    animal_eyes(p, eyes, size, Vec3::new(1., 0.65, 0.035), l.skin, None);
    for side in [-1.0f32, 1.] {
        let v = |x: f32, y, z| Vec3::new(side * x, y, z);
        // The scalloped cheek fan shares its roots and tips with the three
        // ear rays. The amber membrane bows slightly towards the viewer.
        let ray = |i: f32, t: f32| {
            v(
                0.099 + 0.119 * t,
                0.122 - 0.044 * i + (0.071 - 0.059 * i) * t + 0.014 * (PI * t).sin(),
                -0.003 - 0.151 * t,
            )
        };
        for row in 0..2 {
            let point = |i: usize, k: usize| {
                let u = i as f32 / 8.;
                let t = k as f32 / 5.;
                let bend = (PI * u).sin() * t;
                ray(row as f32 + u, t - 0.238 * bend) + v(0.009 * bend, 0., 0.)
            };
            for i in 0..8 {
                for k in 0..5 {
                    let face = [
                        point(i, k),
                        point(i + 1, k),
                        point(i + 1, k + 1),
                        point(i, k + 1),
                    ];
                    let pigment = l.skin.lerp(l.cloth, 0.24 + 0.103 * k as f32);
                    p.satin.quad_out(face, Vec3::ZERO, pigment);
                    p.satin.quad_out(face, v(0.45, 0.07, 0.2), pigment * 0.81);
                }
            }
        }
        // Swept ivory horns on males, a shorter coral crown on females.
        let horn = if l.v.woman {
            l.skin.lerp(l.trim, 0.53)
        } else {
            BONE
        };
        let reach = if l.v.woman { 0.13 } else { 0.23 };
        tube(
            &mut p.stone,
            &[
                v(0.077, 0.165, -0.023),
                v(0.12, 0.204, -reach * 0.44),
                v(0.16, 0.217, -reach * 0.82),
                v(0.17, 0.276, -reach),
            ],
            &[(0.05, 0.046), (0.037, 0.036), (0.02, 0.019), (0.001, 0.001)],
            horn,
        );
        tube(
            &mut p.matte,
            &[
                v(0.04, 0.154, 0.114),
                v(0.093, 0.174, 0.087),
                v(0.147, 0.186, 0.041),
                v(0.198, 0.178, -0.038),
            ],
            &[
                (0.018, 0.015),
                (0.029, 0.025),
                (0.015, 0.013),
                (0.001, 0.001),
            ],
            l.skin * 0.82,
        );
        for i in 0..3 {
            let t = i as f32;
            tube(
                &mut p.matte,
                &std::array::from_fn::<_, 6, _>(|k| ray(t, k as f32 / 5.)),
                &[
                    (0.037, 0.032),
                    (0.032, 0.029),
                    (0.026, 0.018),
                    (0.018, 0.013),
                    (0.01, 0.008),
                    (0.001, 0.001),
                ],
                l.trim.lerp(l.skin, 0.26 * t),
            );
        }
    }
}

fn dragon_head(p: &mut Parts, l: &Look) {
    if l.model == CreatureModel::DragonWhelp {
        return whelp_head(p, l);
    }
    reptile_skull(p, l, ReptileHead::resolve(l.style).muzzle);
    let horn = Vec3::new(0.36, 0.24, 0.16);
    for side in [-1.0f32, 1.0] {
        tube(
            &mut p.stone,
            &[
                Vec3::new(side * 0.06, 0.11, -0.03),
                Vec3::new(side * 0.1, 0.17, -0.12),
                Vec3::new(side * 0.12, 0.2, -0.24),
                Vec3::new(side * 0.11, 0.25, -0.31),
            ],
            &[(0.03, 0.03), (0.024, 0.024), (0.014, 0.014), (0.002, 0.002)],
            horn,
        );
        // Cheek spikes fanning back from the jaw.
        for k in 0..3 {
            let root = Vec3::new(side * 0.085, 0.04 - k as f32 * 0.025, -0.02);
            p.stone.prism(
                root,
                root + Vec3::new(side * 0.06, 0.01, -0.07),
                0.016,
                0.0,
                4,
                l.cloth * 0.9,
                0.0,
            );
        }
    }
}

fn jabberwock_head(p: &mut Parts, l: &Look) {
    // A compact predatory skull under swept, branching horns. The long neck,
    // rather than an elongated crocodile muzzle, carries the head silhouette.
    let skull = reptile_skull(p, l, ReptileHead::resolve(l.style).muzzle);
    let antler = Vec3::new(0.4, 0.26, 0.16);
    for side in [-1.0f32, 1.0] {
        // Branching antler-horns.
        let base = Vec3::new(side * 0.06, 0.12, -0.03);
        let fork = base + Vec3::new(side * 0.085, 0.08, -0.14);
        tube(
            &mut p.stone,
            &[base, fork, fork + Vec3::new(side * 0.075, 0.07, -0.16)],
            &[(0.041, 0.037), (0.029, 0.026), (0.003, 0.003)],
            antler,
        );
        tube(
            &mut p.stone,
            &[
                fork,
                fork + Vec3::new(side * 0.09, -0.01, -0.015),
                fork + Vec3::new(side * 0.15, 0.035, -0.055),
            ],
            &[(0.024, 0.022), (0.017, 0.016), (0.002, 0.002)],
            antler,
        );
        // An orange frill around the face.
        for k in 0..6 {
            let a = k as f32 / 5.0;
            let outside = Vec3::new(side * 0.25, 0.12 - a * 0.14, 0.02 - a * 0.04);
            let root = root_on_support(&skull, outside, Vec3::NEG_X * side, 0.008);
            leaf(
                &mut p.chitin,
                root,
                Vec3::new(side * 0.8, 0.2 - a * 0.6, -0.5),
                0.1,
                0.04,
                l.trim * (0.85 + 0.3 * rand(108, k)),
            );
        }
    }
    // Two buck teeth jutting from the snout.
    for side in [-1.0f32, 1.0] {
        p.matte.prism(
            Vec3::new(side * 0.025, 0.0, 0.27),
            Vec3::new(side * 0.03, -0.07, 0.29),
            0.014,
            0.0,
            4,
            BONE,
            0.0,
        );
    }
}

fn aquator_head(p: &mut Parts, l: &Look) {
    // Cheeks and eye hoods belong to the skull rather than separate spheres
    // perched on a shallow muzzle pad. Keep the species' quiet dark eyes.
    let mut skull = Sculpt::default();
    skull.add(
        Ellipsoid(Vec3::new(0.0, 0.035, 0.015), Vec3::new(0.27, 0.15, 0.18)),
        0.0,
    );
    for side in [-1.0, 1.0] {
        skull
            .add(
                Ellipsoid(
                    Vec3::new(side * 0.19, -0.005, 0.06),
                    Vec3::new(0.105, 0.11, 0.15),
                ),
                0.04,
            )
            .add(
                Ellipsoid(
                    Vec3::new(side * 0.18, 0.13, 0.025),
                    Vec3::new(0.1, 0.085, 0.105),
                ),
                0.035,
            );
    }
    skull.carve(
        Ellipsoid(
            Vec3::new(0.0, -0.055, 0.175),
            Vec3::new(0.235, 0.055, 0.115),
        ),
        0.012,
    );
    let frames = animal_eye_sockets(
        &mut skull,
        Vec3::new(0.0, 0.135, 0.04),
        0.18,
        0.036,
        Vec3::new(0.2, 0.55, 0.85),
    );
    let (teal, cream) = (l.skin, l.cloth);
    skull.mesh(
        &mut p.matte,
        Vec3::new(-0.34, -0.14, -0.20),
        Vec3::new(0.34, 0.24, 0.25),
        0.008,
        &|at, normal| {
            let throat = pigment_edge(-normal.y, 0.2, 0.16)
                * pigment_edge(-at.y, 0.035, 0.02)
                * pigment_edge(at.z, 0.0, 0.025);
            teal.lerp(cream, throat)
        },
    );
    animal_eyes(p, frames, 0.036, Vec3::new(0.045, 0.055, 0.04), teal, None);
}

fn xeroc_head(p: &mut Parts, l: &Look) {
    // A hooded maw: substantial cheeks around a deep open mouth, with eyes
    // seated on the upper corners instead of a small turtle face.
    let exterior = Ellipsoid(Vec3::new(0.0, 0.07, 0.0), Vec3::new(0.265, 0.21, 0.205));
    let cavity = Ellipsoid(Vec3::new(0.0, -0.015, 0.16), Vec3::new(0.215, 0.185, 0.19));
    let lip_feather = 0.015;
    let mut skull = Sculpt::default();
    skull.add(exterior, 0.0).carve(cavity, lip_feather);
    let frames = animal_eye_sockets(
        &mut skull,
        Vec3::new(0.0, 0.185, 0.09),
        0.195,
        0.036,
        Vec3::new(0.5, 0.7, 0.5),
    );
    let (plate, mouth) = (l.skin, l.trim);
    skull.mesh(
        &mut p.matte,
        Vec3::new(-0.29, -0.16, -0.22),
        Vec3::new(0.29, 0.3, 0.23),
        0.008,
        &|at, _| {
            plate.lerp(
                mouth,
                super::surface::carved_surface_weight(
                    exterior.distance(at),
                    cavity.distance(at),
                    lip_feather,
                ),
            )
        },
    );
    FangArc {
        frame: Transform::from_xyz(0.0, -0.025, 0.09),
        half_width: 0.225,
        rise: 0.21,
        depth: 0.095,
        growth: Vec3::new(0.0, -1.0, 0.2),
        length: 0.07,
        radius: 0.016,
        count: 11,
    }
    .emit(&mut p.matte, BONE);
    for (i, angle) in [-0.65f32, 0.0, 0.65].into_iter().enumerate() {
        ShellPlate::on_ellipsoid(
            Vec3::new(0.0, 0.07, 0.0),
            Vec3::new(0.265, 0.21, 0.205),
            Vec3::new(angle.sin(), angle.cos(), -0.15),
            Vec2::new(0.115, 0.135),
            0.025,
            0.012,
        )
        .emit_seated(&mut p.matte, &skull, xeroc_shell_finish(l, 9 + i as u64));
    }
    animal_eyes(p, frames, 0.036, Vec3::new(0.96, 0.78, 0.12), plate, None);
}

/// A lower jaw on its own joint, opened by bites, breath and gaping idles.
fn beast_jaw(p: &mut Parts, l: &Look) {
    let (skin, belly, mouth) = (l.skin, l.cloth, l.trim);
    match l.style {
        Style::Xeroc => {
            p.matte.blob(
                Vec3::new(0.0, -0.085, 0.08),
                Vec3::new(0.235, 0.075, 0.175),
                2,
                0.0,
                skin * 0.9,
            );
            p.matte.blob(
                Vec3::new(0.0, -0.035, 0.1),
                Vec3::new(0.2, 0.035, 0.14),
                1,
                0.0,
                mouth,
            );
            FangArc {
                frame: Transform::from_xyz(0.0, -0.005, 0.08),
                half_width: 0.205,
                rise: -0.012,
                depth: 0.13,
                growth: Vec3::Y,
                length: 0.065,
                radius: 0.014,
                count: 9,
            }
            .emit(&mut p.matte, BONE);
        }
        Style::Aquator => {
            p.matte.blob(
                Vec3::new(0.0, -0.045, 0.075),
                Vec3::new(0.24, 0.065, 0.155),
                2,
                0.0,
                belly,
            );
            p.matte.blob(
                Vec3::new(0.0, -0.012, 0.12),
                Vec3::new(0.205, 0.018, 0.115),
                1,
                0.0,
                Vec3::new(0.72, 0.38, 0.38),
            );
        }
        _ => {
            let shape = ReptileHead::resolve(l.style);
            p.set_transform(Affine3A::from_scale(shape.rendered_scale()));
            if l.model == CreatureModel::DragonWhelp {
                // A rounded, pale chin carries through to the cream throat.
                // Keep the central tongue inside the lip as the hinge opens.
                let mut chin = Sculpt::default();
                chin.add(
                    Ellipsoid(Vec3::new(0., 0.004, 0.032), Vec3::new(0.101, 0.047, 0.089)),
                    0.,
                )
                .add(
                    Ellipsoid(Vec3::new(0., 0.006, 0.119), Vec3::new(0.084, 0.038, 0.086)),
                    0.025,
                );
                chin.mesh(
                    &mut p.matte,
                    Vec3::new(-0.12, -0.057, -0.073),
                    Vec3::new(0.12, 0.067, 0.222),
                    0.007,
                    &|at, normal| {
                        belly.lerp(
                            Vec3::new(0.52, 0.147, 0.092),
                            pigment_edge(normal.y, 0.57, 0.15) * pigment_edge(at.y, 0.012, 0.008),
                        )
                    },
                );
                return;
            }
            let length = shape.muzzle;
            p.matte.tube(
                &[
                    Vec3::new(0.0, -0.01, -0.02),
                    Vec3::new(0.0, -0.02, 0.14 * length),
                    Vec3::new(0.0, -0.01, 0.26 * length),
                ],
                &[
                    Vec2::new(0.0875, 0.035),
                    Vec2::new(0.075, 0.03),
                    Vec2::new(0.04375, 0.02),
                ],
                10,
                &|dir, _, _| if dir.y < 0.0 { belly } else { skin },
            );
            p.matte.blob(
                Vec3::new(0.0, 0.005, 0.12 * length),
                Vec3::new(0.056, 0.012, 0.1 * length),
                1,
                0.0,
                Vec3::new(0.74, 0.3, 0.32),
            );
            for side in [-1.0f32, 1.0] {
                for k in 0..4 {
                    let z = (0.07 + k as f32 * 0.045) * length;
                    p.matte.prism(
                        Vec3::new(side * 0.045, 0.0, z),
                        Vec3::new(side * 0.043, 0.03, z),
                        0.008,
                        0.0,
                        3,
                        BONE,
                        0.0,
                    );
                }
            }
        }
    }
}

fn crested_tail_path(style: Style) -> [Vec3; 5] {
    if style == Style::Jabberwock {
        [
            Vec3::ZERO,
            Vec3::new(0.0, -0.18, -0.35),
            Vec3::new(0.06, -0.32, -0.72),
            Vec3::new(0.15, -0.30, -1.10),
            Vec3::new(0.23, -0.18, -1.30),
        ]
    } else {
        [
            Vec3::ZERO,
            Vec3::new(0.0, -0.1, -0.35),
            Vec3::new(0.0, -0.2, -0.7),
            Vec3::new(0.06, -0.14, -1.0),
            Vec3::new(0.12, -0.04, -1.2),
        ]
    }
}

fn beast_tail(p: &mut Parts, l: &Look) {
    if l.model == CreatureModel::Hellhound {
        // The wolf's brush tapers to a point, unlike a griffin's lion tuft.
        tube(
            &mut p.matte,
            &[
                Vec3::ZERO,
                Vec3::new(0., -0.065, -0.183),
                Vec3::new(0., -0.26, -0.43),
                Vec3::new(0., -0.41, -0.62),
                Vec3::new(0., -0.41, -0.79),
            ],
            &[
                (0.079, 0.086),
                (0.086, 0.095),
                (0.096, 0.113),
                (0.067, 0.072),
                (0.002, 0.002),
            ],
            l.skin * 0.72,
        );
        return;
    }
    match l.style {
        Style::Griffin => {
            tube(
                &mut p.matte,
                &[
                    Vec3::ZERO,
                    Vec3::new(0.0, -0.2, -0.2),
                    Vec3::new(0.0, -0.32, -0.45),
                    Vec3::new(0.0, -0.18, -0.68),
                ],
                &[(0.05, 0.05), (0.04, 0.04), (0.032, 0.032), (0.03, 0.03)],
                l.skin,
            );
            p.matte.blob(
                Vec3::new(0.0, -0.14, -0.74),
                Vec3::new(0.08, 0.1, 0.1),
                3,
                0.15,
                l.cloth,
            );
            hair_tufts(
                p,
                Vec3::new(0.0, -0.14, -0.74),
                0.09,
                10,
                Vec3::new(0.0, 0.4, -1.0),
                l.cloth,
                109,
            );
        }
        Style::Dragon | Style::Jabberwock => {
            let path = crested_tail_path(l.style);
            let (skin, belly) = (l.skin, l.cloth);
            let mut support = p.matte.empty_like();
            support.tube(
                &path,
                &[
                    Vec2::splat(0.14),
                    Vec2::splat(0.11),
                    Vec2::splat(0.075),
                    Vec2::splat(0.04),
                    Vec2::splat(0.008),
                ],
                12,
                &|dir, at, _| scaled(skin, belly, at, dir),
            );
            let crest = if l.style == Style::Jabberwock {
                l.trim
            } else {
                l.cloth * 0.9
            };
            let mut crest_mesh = p.matte.empty_like();
            for pair in path.windows(2) {
                supported_spines(
                    &mut crest_mesh,
                    pair[0] + Vec3::Y * 0.1,
                    pair[1] + Vec3::Y * 0.06,
                    3,
                    0.08,
                    crest,
                    &|at| dorsal_root(&support, at, 0.002),
                );
            }
            p.matte.absorb(support);
            p.matte.absorb(crest_mesh);
            if l.style == Style::Dragon {
                // A spade at the tip.
                p.matte.extrude(
                    &[
                        Vec2::new(0.0, 0.0),
                        Vec2::new(0.07, -0.06),
                        Vec2::new(0.0, -0.16),
                        Vec2::new(-0.07, -0.06),
                    ],
                    path[4],
                    Vec3::X,
                    Vec3::Z,
                    0.02,
                    l.trim,
                );
            }
        }
        _ => {
            // A short tapering amphibian tail.
            tube(
                &mut p.matte,
                &[
                    Vec3::ZERO,
                    Vec3::new(0.0, -0.04, -0.14),
                    Vec3::new(0.0, -0.08, -0.26),
                ],
                &[(0.12, 0.09), (0.07, 0.05), (0.01, 0.01)],
                l.skin,
            );
        }
    }
}

fn griffin_wing_chord(side: f32) -> Vec3 {
    Vec3::new(side * 0.45, -0.55, -0.7)
}

/// The Griffin's feathered arm is broad enough to hold the overlapping coverts,
/// including when the roar exposes its back. Its wrist landmark is unchanged.
fn griffin_feather_bed(b: &mut Builder, wrist: Vec3, chord: Vec3, cream: Vec3, teal: Vec3) {
    let span = wrist.normalize();
    let across = (chord - span * span.dot(chord)).normalize();
    b.tube_framed_gradient(
        &[
            -span * 0.018 + across * 0.012,
            wrist * 0.40 + across * 0.015,
            wrist * 0.76 + across * 0.014,
            wrist + span * 0.012,
        ],
        &[
            Vec2::new(0.049, 0.031),
            Vec2::new(0.065, 0.039),
            Vec2::new(0.064, 0.036),
            Vec2::new(0.034, 0.026),
        ],
        10,
        [cream, cream.lerp(teal, 0.22)],
        across,
    );
}

#[cfg(test)]
#[test]
fn griffin_wing_coverts_are_seated_in_the_rendered_bed() {
    for side in [-1.0, 1.0] {
        let wrist = Vec3::new(side * 0.1, 0.1, -0.24);
        let chord = griffin_wing_chord(side).normalize();
        let normal = wrist.normalize().cross(chord).normalize() * -side;
        let mut bed = Parts::default();
        bed.soften();
        griffin_feather_bed(&mut bed.matte, wrist, chord, BONE, Vec3::Y);
        for row in 0..2 {
            for k in 1..4 {
                let t = (k as f32 + row as f32 * 0.5) / 5.0;
                let [height, depth] = (covert_root(row, k) * 0.042).to_array();
                let root = wrist * t + normal * height + chord * depth;
                for direction in [-normal, normal] {
                    let surface = bed
                        .matte
                        .inner_surface(root + direction, -direction)
                        .expect("the real arm crosses the insertion");
                    assert!(
                        (surface - root).dot(direction) > 0.0,
                        "{side}/{row}/{k}: feather root is outside its bed"
                    );
                }
            }
        }
    }
}

/// A wing folded along the back; its tip rides on its own joint at the wrist.
fn folded_wing(kit: &mut Kit, l: &Look, body: Entity, side: f32, wing: J, tip: J) {
    let dragon = l.style == Style::Dragon;
    let root = Vec3::new(side * 0.15, 0.21, 0.2);
    let wrist = if dragon {
        Vec3::new(side * 0.06, 0.34, -0.2)
    } else {
        Vec3::new(side * 0.1, 0.1, -0.24)
    };
    let trail = Vec3::new(side * 0.19, -0.12, -0.05);
    let tag = if side > 0.0 { "l" } else { "r" };
    let skin = if l.model == CreatureModel::DragonWhelp {
        l.skin.lerp(l.cloth, 0.52)
    } else {
        l.trim
    };
    let (bone, coverts, quills) = (l.skin, l.cloth, l.trim);
    let arm = kit.joint(wing, body, root, &format!("wing{tag}"), |p| {
        if dragon {
            tube(
                &mut p.matte,
                &[Vec3::ZERO, wrist * 0.5 + Vec3::X * side * 0.03, wrist],
                &[(0.045, 0.045), (0.035, 0.035), (0.03, 0.03)],
                bone,
            );
            p.matte.prism(
                wrist,
                wrist + Vec3::new(0.0, 0.08, 0.04),
                0.018,
                0.0,
                4,
                BONE,
                0.0,
            );
        } else {
            let chord = griffin_wing_chord(side);
            griffin_feather_bed(&mut p.matte, wrist, chord, coverts, quills);
            covert_rows(&mut p.matte, wrist, chord, Vec3::X * side, 0.042, coverts);
            for k in 0..6 {
                let t = (k as f32 + 0.5) / 6.0;
                let r = wrist * t + Vec3::X * side * 0.03;
                vane(
                    &mut p.matte,
                    r,
                    chord,
                    0.28,
                    0.07,
                    Vec3::new(0.0, 0.6, -0.8).normalize(),
                    coverts.lerp(quills, 0.12),
                    None,
                );
            }
        }
    });
    let tips = [
        Vec3::new(side * 0.02, 0.1, -0.46),
        Vec3::new(side * 0.07, -0.14, -0.6),
        Vec3::new(side * 0.13, -0.32, -0.5),
        Vec3::new(side * 0.17, -0.42, -0.26),
    ];
    let hand = kit.joint(tip, arm, wrist, &format!("tip{tag}"), |p| {
        if dragon {
            for t in tips {
                tube(
                    &mut p.matte,
                    &[Vec3::ZERO, t * 0.6, t],
                    &[(0.022, 0.022), (0.016, 0.016), (0.005, 0.005)],
                    bone,
                );
            }
        } else {
            folded_primaries(&mut p.matte, side, quills);
        }
    });
    if dragon {
        WingMembrane {
            root,
            wrist,
            fingers: tips,
            trail,
            flank: None,
            outward: Vec3::X * side,
            pigment: skin,
        }
        .spawn(kit, body, arm, hand, tag);
    }
}

/// Primaries lie back along the flank, overlapping like shingles.
fn folded_primaries(b: &mut Builder, side: f32, quills: Vec3) {
    for k in 0..9 {
        let a = k as f32 / 8.0;
        let dir = Vec3::new(side * (0.18 + 0.2 * a), -0.12 - 0.35 * a, -1.0).normalize();
        let across = Vec3::new(0.0, 1.0, 0.25).normalize();
        vane(
            b,
            Vec3::new(side * 0.01 * k as f32, -0.025 * k as f32, 0.0),
            dir,
            0.58 - 0.16 * a,
            0.075,
            across,
            quills * (0.9 + 0.15 * rand(110, k)),
            None,
        );
    }
}

// The terminal crust grows away from the final knuckle. Its nodules share
// a continuous core rather than reading as beads suspended off the tendril.
const AQUATOR_TIP_AXIS: Vec3 = Vec3::new(0.0, -0.8, 0.6);

fn aquator_tip_sculpt(at: Vec3) -> Sculpt {
    let axis = AQUATOR_TIP_AXIS;
    let across = Vec3::X;
    let radial = axis.cross(across);
    let point = |t: f32| at + axis * t;
    let mut tip = Sculpt::default();
    tip.add(Capsule(point(-0.008), point(0.043), 0.012, 0.027), 0.0)
        .add(Capsule(point(0.043), point(0.091), 0.027, 0.013), 0.006);
    for k in 0..7 {
        let t = k as f32 / 6.0;
        let a = k as f32 * 2.4;
        let off = (across * a.cos() + radial * a.sin()) * (0.012 + 0.010 * (PI * t).sin());
        let center = point(0.022 + 0.058 * t) + off;
        tip.add(
            Ellipsoid(center, Vec3::splat(0.012 + 0.007 * (PI * t).sin())),
            0.005,
        );
    }
    tip
}

fn aquator_tendril_tip(b: &mut Builder, at: Vec3, teal: Vec3, rust: Vec3) {
    aquator_tip_sculpt(at).mesh(
        b,
        at + Vec3::new(-0.062, -0.128, -0.036),
        at + Vec3::new(0.062, 0.042, 0.095),
        0.0055,
        &|point, normal| {
            let along = (point - at).dot(AQUATOR_TIP_AXIS);
            let crust = pigment_edge(along, 0.018, 0.012);
            let mineral = rust * (0.91 + 0.16 * pigment_edge(normal.y, 0.15, 0.45));
            teal.lerp(mineral, crust)
        },
    );
}

#[cfg(test)]
#[test]
fn aquator_tendril_crust_stays_joined_to_its_root() {
    let at = Vec3::new(0.0, -0.05, 0.07);
    let tip = aquator_tip_sculpt(at);
    for i in -1..=10 {
        assert!(tip.distance(at + AQUATOR_TIP_AXIS * (i as f32 * 0.008)) < 0.0);
    }
    assert!(tip.distance(at + AQUATOR_TIP_AXIS * 0.13) > 0.0);
    let mut mesh = Builder::default();
    aquator_tendril_tip(&mut mesh, at, Vec3::Y, Vec3::X);
    let triangles = mesh.surface_triangles().count();
    assert!(
        (200..2_250).contains(&triangles),
        "{triangles} crust triangles"
    );
}

/// Two long sensing tendrils hang from the aquator's cheeks, each a chain of
/// posable segments ending in a knobbly, rust-encrusted tip.
fn aquator_tendrils(kit: &mut Kit, l: &Look, head: Entity) {
    const STEP: Vec3 = Vec3::new(0.0, -0.05, 0.07);
    for side in [-1.0f32, 1.0] {
        let mut parent = head;
        let mut at = Vec3::new(side * 0.19, 0.0, 0.1);
        for k in 0..4 {
            let last = k == 3;
            let (teal, rust) = (l.skin, l.trim);
            let r = 0.026 - k as f32 * 0.003;
            let model = kit.part(&format!("tendril{k}"), |p| {
                tube(
                    &mut p.matte,
                    &[Vec3::ZERO, STEP * 0.5, STEP],
                    &[(r, r), (r * 0.95, r * 0.95), (r * 0.9, r * 0.9)],
                    teal,
                );
                p.matte.blob(Vec3::ZERO, Vec3::splat(r * 1.1), 0, 0.0, teal);
                if last {
                    aquator_tendril_tip(&mut p.matte, STEP, teal, rust);
                }
            });
            let e = kit
                .commands
                .spawn((Transform::from_translation(at), Visibility::default()))
                .id();
            kit.commands.entity(e).with_children(|p| model.attach(p));
            kit.commands.entity(parent).add_child(e);
            kit.rig.segments.push(e);
            parent = e;
            at = STEP;
        }
    }
}

// ---------------------------------------------------------------------------
// The Venus flytrap: rooted, with a two-jointed stem and a snapping trap.

pub(super) fn flytrap(kit: &mut Kit, lift: Entity, look: &Look) {
    let l = look.clone();
    kit.rig.girth = 0.3;
    let base = kit.joint(J::Body, lift, Vec3::ZERO, "base", |p| {
        // Roots spread over the floor beneath a rosette of broad leaves.
        let soil = Vec3::new(0.32, 0.22, 0.14);
        p.matte.blob(
            Vec3::new(0.0, 0.02, 0.0),
            Vec3::new(0.26, 0.05, 0.26),
            3,
            0.3,
            soil,
        );
        for k in 0..9 {
            let a = k as f32 / 9.0 * TAU + rand(112, k) * 0.4;
            let out = Vec3::new(a.sin(), 0.0, a.cos());
            tube(
                &mut p.matte,
                &[
                    out * 0.06 + Vec3::Y * 0.04,
                    out * 0.2 + Vec3::Y * 0.02,
                    out * 0.34 + Vec3::Y * 0.01,
                ],
                &[(0.022, 0.022), (0.014, 0.014), (0.004, 0.004)],
                Vec3::new(0.44, 0.3, 0.2),
            );
        }
        for (count, length, width, rise) in [(8, 0.48, 0.16, 0.25), (5, 0.35, 0.13, 0.65)] {
            for k in 0..count {
                let a = (k as f32 + 0.5) / count as f32 * TAU + if count == 5 { 0.3 } else { 0.0 };
                let out = Vec3::new(a.sin(), 0.0, a.cos());
                LeafBlade {
                    root: out * 0.035 + Vec3::Y * 0.065,
                    direction: out + Vec3::Y * rise,
                    length,
                    half_width: width,
                    arch: 0.20,
                    droop: 0.14,
                    color: l.skin * (0.92 + 0.16 * rand(114, k)),
                    edge: l.cloth * 0.70,
                }
                .emit(&mut p.matte);
            }
        }
    });
    let lower = kit.joint(J::Neck, base, Vec3::Y * 0.08, "stem", |p| {
        stem(p, &l, Vec3::new(0.0, 0.38, 0.04), 0.085, false);
    });
    let upper = kit.joint(J::Torso, lower, Vec3::new(0.0, 0.38, 0.04), "stalk", |p| {
        stem(p, &l, Vec3::new(0.0, 0.34, 0.1), 0.06, true);
    });
    let trap = kit.joint(J::Head, upper, Vec3::new(0.0, 0.34, 0.1), "trap", |p| {
        trap_lobe(p, &l, 1.0);
    });
    kit.joint(J::Jaw, trap, Vec3::ZERO, "lobe", |p| trap_lobe(p, &l, -1.0));
}

fn stem(p: &mut Parts, l: &Look, top: Vec3, root_radius: f32, cap_root: bool) {
    let middle = top * 0.5 + Vec3::Z * 0.02;
    let hinge_radius = Vec2::splat(0.06);
    let mut path = Vec::with_capacity(7);
    let mut radii = Vec::with_capacity(7);
    // Both articulating ends have a rounded profile with their full-radius
    // ring at the same pivot. The cap overlaps its partner through a bend;
    // no separate bulb or flat tube face needs to sit outside the stalk.
    if cap_root {
        for (center, radius) in profile_cap(Vec3::ZERO, -middle.normalize(), hinge_radius, 0.06)
            .into_iter()
            .rev()
        {
            path.push(center);
            radii.push(radius);
        }
    }
    path.extend([Vec3::ZERO, middle, top]);
    radii.extend([Vec2::splat(root_radius), Vec2::splat(0.076), hinge_radius]);
    if !cap_root {
        for (center, radius) in profile_cap(top, (top - middle).normalize(), hinge_radius, 0.06) {
            path.push(center);
            radii.push(radius);
        }
    }
    let pigment = l.skin * 0.94;
    p.matte
        .tube_framed_gradient(&path, &radii, 14, [pigment; 2], Vec3::X);
    // Small leaves sprout from the stem.
    for side in [-1.0f32, 1.0] {
        LeafBlade {
            root: top * 0.45,
            direction: Vec3::new(side, 0.6, 0.2),
            length: 0.19,
            half_width: 0.065,
            arch: 0.16,
            droop: 0.05,
            color: l.skin * 0.95,
            edge: l.cloth * 0.65,
        }
        .emit(&mut p.matte);
    }
}

/// One lobe of the trap: `up` 1 for the upper lobe, -1 for the lower.
fn trap_lobe(p: &mut Parts, l: &Look, up: f32) {
    // Each lobe is half a shell hinged at the back, opening forward.
    let mut lobe = Sculpt::default();
    lobe.add(
        Ellipsoid(Vec3::new(0.0, 0.0, 0.24), Vec3::new(0.28, 0.17, 0.27)),
        0.0,
    )
    .carve(Beyond(Vec3::NEG_Y * up, 0.0), 0.0)
    .carve(
        Ellipsoid(
            Vec3::new(0.0, -0.005 * up, 0.25),
            Vec3::new(0.245, 0.135, 0.235),
        ),
        0.01,
    );
    let (green, red) = (l.skin, l.cloth);
    lobe.mesh(
        &mut p.matte,
        Vec3::new(-0.31, -0.19, -0.05),
        Vec3::new(0.31, 0.19, 0.54),
        0.009,
        &|at, normal| {
            let inside = normal.y * up < -0.2 && (at.y * up) < 0.14;
            if inside {
                red
            } else {
                super::beast_parts::veined_leaf_pigment(green, at.x / 0.28, (at.z + 0.03) / 0.54)
            }
        },
    );
    // Teeth along the rim interlock when the trap closes.
    FangArc {
        frame: Transform::from_xyz(0.0, 0.0, 0.24).with_rotation(Quat::from_rotation_x(PI * 0.5)),
        half_width: 0.28,
        rise: 0.27,
        depth: 0.0,
        growth: Vec3::Z * up,
        length: 0.12,
        radius: 0.012,
        count: 15,
    }
    .emit_offset(&mut p.matte, l.trim, if up > 0.0 { 0.0 } else { 0.09 });
}

#[cfg(test)]
mod limb_parts_tests {
    use super::*;

    #[test]
    fn dungeon_hound_waist_tucks_up_between_paired_legs() {
        let mut floors = Vec::new();
        for woman in [false, true] {
            let mut look = Look::of(CreatureModel::Hellhound, 42);
            look.v.woman = woman;
            let mut parts = Parts::default();
            griffin_body(&mut parts, &look);
            let low = |z: f32| {
                parts
                    .matte
                    .surface_triangles()
                    .flatten()
                    .filter(|at| (at.z - z).abs() < 0.02)
                    .map(|at| at.y)
                    .fold(f32::INFINITY, f32::min)
            };
            assert!(low(-0.05).is_finite() && low(-0.05) > low(0.31) + 0.06);
            floors.push(low(-0.05));
        }
        assert!(floors[1] > floors[0]);
    }

    #[test]
    fn dungeon_whelp_muzzle_and_horns_have_juvenile_proportions() {
        for woman in [false, true] {
            let mut look = Look::of(CreatureModel::DragonWhelp, 42);
            look.v.woman = woman;
            let mut head = Parts::default();
            dragon_head(&mut head, &look);
            let front = head
                .matte
                .surface_triangles()
                .flatten()
                .map(|v| v.z)
                .fold(0_f32, f32::max);
            let rear = head
                .stone
                .surface_triangles()
                .flatten()
                .map(|v| v.z)
                .fold(0_f32, f32::min);
            assert!((0.21..0.25).contains(&front), "{front}");
            for side in [-1., 1.] {
                let y = |dx: f32| {
                    head.matte
                        .outer_surface(Vec3::new(0.032 * side + dx, -0.2, 0.19), Vec3::Y)
                        .unwrap()
                        .y
                };
                assert!(
                    0.5 * (y(0.016) + y(-0.016)) - y(0.) > 0.002,
                    "whelp nostril lost its rim"
                );
            }
            assert!(
                head.satin
                    .surface_triangles()
                    .flatten()
                    .any(|at| at.x.abs() > 0.205 && at.z < -0.12),
                "cheek fan absent"
            );
            assert_eq!(rear < -0.18, !woman, "{rear}");
        }
    }

    #[test]
    fn crested_tail_spines_overlap_their_own_tapered_skin() {
        for model in [CreatureModel::Dragon, CreatureModel::Jabberwock] {
            let look = Look::of(model, 42);
            let path = crested_tail_path(look.style);
            let mut support = Builder::default();
            support.tube(
                &path,
                &[0.14, 0.11, 0.075, 0.04, 0.008].map(Vec2::splat),
                12,
                &|_, _, _| Vec3::ONE,
            );
            let skin_count = support.surface_triangles().count();
            let mut parts = Parts::default();
            beast_tail(&mut parts, &look);
            let mut one = Builder::default();
            spines(&mut one, Vec3::ZERO, Vec3::NEG_Z, 1, 0.08, Vec3::ONE);
            let spine_count = one.surface_triangles().count();
            let faces: Vec<_> = parts
                .matte
                .surface_triangles()
                .skip(skin_count)
                .take(spine_count * 12)
                .collect();
            assert_eq!(faces.len(), spine_count * 12);
            for (index, spine) in faces.chunks_exact(spine_count).enumerate() {
                let mut minimum = f32::INFINITY;
                let mut maximum = f32::NEG_INFINITY;
                for at in spine.iter().flatten() {
                    let origin = Vec3::new(at.x, -1.0, at.z);
                    if let Some(hit) = support.outer_surface(origin, Vec3::Y) {
                        minimum = minimum.min(at.y - hit.y);
                        maximum = maximum.max(at.y - hit.y);
                    }
                }
                assert!(
                    maximum > 0.02,
                    "{model:?} spine {index} must remain visibly exposed: {maximum}"
                );
                assert!(
                    minimum <= 0.001,
                    "{model:?} spine {index} floats above actual tail: {minimum}"
                );
            }
        }
    }

    #[test]
    fn reptile_torso_spines_overlap_the_actual_dorsal_surface() {
        let mut failures = Vec::new();
        for model in [CreatureModel::Dragon, CreatureModel::Jabberwock] {
            let look = Look::of(model, 42);
            let mut parts = Parts::default();
            let mut sample = Builder::default();
            let count = if model == CreatureModel::Dragon {
                dragon_body(&mut parts, &look);
                9
            } else {
                jabberwock_body(&mut parts, &look);
                10
            };
            spines(&mut sample, Vec3::ZERO, Vec3::NEG_Z, 1, 0.10, Vec3::ONE);
            let spine_count = sample.surface_triangles().count();
            let (support, crest): (Builder, Vec<_>) = if model == CreatureModel::Dragon {
                (parts.chitin, parts.stone.surface_triangles().collect())
            } else {
                // The authored torso prefix precedes its ten crest spines
                // and ten shoulder leaves, all in the same material.
                let mut leaf_mesh = Builder::default();
                leaf(
                    &mut leaf_mesh,
                    Vec3::ZERO,
                    Vec3::new(0.6, -0.3, -0.7),
                    0.1,
                    0.04,
                    Vec3::ONE,
                );
                let leaf_count = leaf_mesh.surface_triangles().count();
                let faces: Vec<_> = parts.matte.surface_triangles().collect();
                let prefix = faces.len() - (count * spine_count + 10 * leaf_count);
                let mut support = Builder::default();
                for &face in &faces[..prefix] {
                    support.tri(face, Vec3::ONE);
                }
                (
                    support,
                    faces[prefix..prefix + count * spine_count].to_vec(),
                )
            };
            assert_eq!(crest.len(), count * spine_count);
            for (index, spine) in crest.chunks_exact(spine_count).enumerate() {
                let mut minimum = f32::INFINITY;
                let mut maximum = f32::NEG_INFINITY;
                for &at in spine.iter().flatten() {
                    if let Some(hit) = support.outer_surface(Vec3::new(at.x, -2.0, at.z), Vec3::Y) {
                        minimum = minimum.min(at.y - hit.y);
                        maximum = maximum.max(at.y - hit.y);
                    }
                }
                if !(maximum > 0.02 && minimum <= 0.001) {
                    failures.push(format!(
                        "{model:?} spine {index}: gap {minimum:.4}, exposure {maximum:.4}"
                    ));
                }
            }
        }
        assert!(failures.is_empty(), "{}", failures.join("\n"));
    }

    #[test]
    fn jabberwock_frills_attach_to_their_own_surface_and_remain_exposed() {
        let look = Look::of(CreatureModel::Jabberwock, 42);
        let mut leaf_mesh = Builder::default();
        leaf(
            &mut leaf_mesh,
            Vec3::ZERO,
            Vec3::new(0.6, -0.3, -0.7),
            0.1,
            0.04,
            Vec3::ONE,
        );
        let leaf_count = leaf_mesh.surface_triangles().count();
        let mut sample = Builder::default();
        spines(&mut sample, Vec3::ZERO, Vec3::NEG_Z, 1, 0.10, Vec3::ONE);
        let spine_count = sample.surface_triangles().count();
        let mut body = Parts::default();
        jabberwock_body(&mut body, &look);
        let faces: Vec<_> = body.matte.surface_triangles().collect();
        let prefix = faces.len() - 10 * (spine_count + leaf_count);
        let mut torso = Builder::default();
        for &face in &faces[..prefix] {
            torso.tri(face, Vec3::ONE);
        }
        let shoulders = &faces[faces.len() - 10 * leaf_count..];
        let mut skull = Parts::default();
        reptile_skull(&mut skull, &look, ReptileHead::resolve(look.style).muzzle);
        let mut head = Parts::default();
        jabberwock_head(&mut head, &look);
        let frills: Vec<_> = head.chitin.surface_triangles().collect();
        assert_eq!(frills.len(), 12 * leaf_count);
        let mut failures = Vec::new();
        for (name, surface, ornament) in [
            ("shoulder", &torso, shoulders),
            ("head", &skull.matte, frills.as_slice()),
        ] {
            let total = ornament.len() / leaf_count;
            for (index, piece) in ornament.chunks_exact(leaf_count).enumerate() {
                let side = if index < total / 2 { -1.0 } else { 1.0 };
                let mut minimum = f32::INFINITY;
                let mut maximum = f32::NEG_INFINITY;
                let mut seen = std::collections::HashSet::new();
                for &at in piece.iter().flatten() {
                    if !seen.insert(at.to_array().map(f32::to_bits)) {
                        continue;
                    }
                    if let Some(hit) =
                        surface.outer_surface(Vec3::new(-side * 2.0, at.y, at.z), Vec3::X * side)
                    {
                        let gap = (at.x - hit.x) * side;
                        minimum = minimum.min(gap);
                        maximum = maximum.max(gap);
                    }
                }
                if !(minimum <= 0.002 && maximum >= 0.025) {
                    failures.push(format!(
                        "{name} frill {index}: root {minimum:.4}, exposed {maximum:.4}"
                    ));
                }
            }
        }
        assert!(
            failures.is_empty(),
            "{}",
            failures.join("\n")
        );
    }

    #[test]
    fn torso_crest_support_ignores_unrelated_meshes() {
        for model in [CreatureModel::Dragon, CreatureModel::Jabberwock] {
            let look = Look::of(model, 42);
            let emit = |parts: &mut Parts| {
                if model == CreatureModel::Dragon {
                    dragon_body(parts, &look);
                } else {
                    jabberwock_body(parts, &look);
                }
            };
            let mut clean = Parts::default();
            emit(&mut clean);
            let mut composed = Parts::default();
            for builder in [
                &mut composed.matte,
                &mut composed.chitin,
                &mut composed.stone,
            ] {
                builder.blob(Vec3::new(0.0, 0.8, -0.2), Vec3::ONE, 2, 0.0, Vec3::X);
            }
            let prefixes = [&composed.matte, &composed.chitin, &composed.stone]
                .map(|builder| builder.surface_triangles().count());
            emit(&mut composed);
            for ((actual, expected), prefix) in [&composed.matte, &composed.chitin, &composed.stone]
                .into_iter()
                .zip([&clean.matte, &clean.chitin, &clean.stone])
                .zip(prefixes)
            {
                actual.assert_same_recipe_after(prefix, expected);
            }
        }
    }

    #[test]
    fn tail_crest_support_ignores_unrelated_meshes() {
        for model in [CreatureModel::Dragon, CreatureModel::Jabberwock] {
            let look = Look::of(model, 42);
            let mut clean = Parts::default();
            beast_tail(&mut clean, &look);
            let mut composed = Parts::default();
            composed
                .matte
                .blob(Vec3::new(0.0, 0.8, -0.6), Vec3::ONE, 2, 0.0, Vec3::X);
            let prefix = composed.matte.surface_triangles().count();
            beast_tail(&mut composed, &look);
            composed
                .matte
                .assert_same_recipe_after(prefix, &clean.matte);
        }
    }

    #[test]
    fn unchanged_spine_seats_preserve_the_original_shape_recipe() {
        let from = Vec3::new(0.1, 0.2, -0.3);
        let to = Vec3::new(-0.2, -0.1, -0.8);
        for count in [1, 3, 7] {
            let mut actual = Builder::default();
            spines(&mut actual, from, to, count, 0.08, Vec3::X);
            let mut original = Builder::default();
            for k in 0..count {
                let t = (k as f32 + 0.5) / count as f32;
                let root = from.lerp(to, t);
                let h = 0.08 * (0.4 + 0.6 * (t * PI).sin());
                let back = (from - to).normalize_or(Vec3::NEG_Z);
                original.tube_framed(
                    &[
                        root,
                        root + Vec3::Y * h * 0.6 - back * h * 0.15,
                        root + Vec3::Y * h - back * h * 0.45,
                    ],
                    &[
                        Vec2::new(h * 0.42, 0.012),
                        Vec2::new(h * 0.25, 0.008),
                        Vec2::splat(0.002),
                    ],
                    6,
                    &|_, _, t| Vec3::X * (1.0 - 0.2 * t),
                    Some(back),
                );
            }
            actual.assert_same_recipe(&original);
        }
    }

    #[test]
    fn reptile_nostrils_are_recessed_in_the_actual_snout() {
        for model in [CreatureModel::Dragon, CreatureModel::Jabberwock] {
            let look = Look::of(model, 42);
            let length = ReptileHead::resolve(look.style).muzzle;
            let mut parts = Parts::default();
            let skull = reptile_skull(&mut parts, &look, length);
            for side in [-1.0, 1.0] {
                // The tapering nose has room for a complete rim just
                // behind its tip; avoid shooting a ray beyond the snout.
                let at = Vec3::new(side * 0.025, 0.2, 0.245 * length);
                // The local muzzle's shoulder provides independent rim
                // witnesses; a raised pigment blob cannot count as a hole.
                let field_height = |dx: f32| skull.onto(at + Vec3::X * dx, Vec3::NEG_Y).y;
                let mesh_height = |dx: f32| {
                    parts
                        .matte
                        .outer_surface(Vec3::new(at.x + dx, -0.2, at.z), Vec3::Y)
                        .expect("actual muzzle surface")
                        .y
                };
                let recess = |height: &dyn Fn(f32) -> f32| {
                    (height(-0.015) + height(0.015)) * 0.5 - height(0.0)
                };
                assert!(
                    recess(&field_height) > 0.004 && recess(&mesh_height) > 0.002,
                    "{model:?} nostril {side} is not recessed in field and mesh: {}/{}",
                    recess(&field_height),
                    recess(&mesh_height)
                );
            }
        }
    }

    fn vertices(parts: Parts) -> Vec<Vec3> {
        let mut materials = Assets::<StandardMaterial>::default();
        let mut meshes = Assets::<Mesh>::default();
        let model = parts.finish(
            &mut meshes,
            &crate::props::PropMaterials::new(&mut materials),
        );
        let mut points = Vec::new();
        for part in &model.parts {
            let Some(bevy::mesh::VertexAttributeValues::Float32x3(positions)) = meshes
                .get(&part.mesh)
                .unwrap()
                .attribute(Mesh::ATTRIBUTE_POSITION)
            else {
                panic!("limb mesh positions")
            };
            points.extend(positions.iter().copied().map(Vec3::from));
        }
        assert!(!points.is_empty() && points.iter().all(|p| p.is_finite()));
        points
    }

    #[test]
    fn profiled_segments_keep_muscle_and_joint_landmarks_on_oblique_bones() {
        for end in [Vec3::new(0.0, -0.4, 0.0), Vec3::new(0.06, -0.3, 0.22)] {
            let mut parts = Parts::default();
            profiled_segment(&mut parts.matte, end, 0.15, 0.18, 0.065, Vec3::ONE);
            let points = vertices(parts);
            let axis = end.normalize();
            let length = end.length();
            let mut belly = 0.0f32;
            let mut distal = 0.0f32;
            let mut distal_count = 0;
            let mut reaches_joint = false;
            for p in points {
                let t = p.dot(axis) / length;
                let radius = (p - axis * p.dot(axis)).length();
                if (0.15..0.5).contains(&t) {
                    belly = belly.max(radius);
                }
                if t > 0.9 {
                    distal = distal.max(radius);
                    distal_count += 1;
                }
                reaches_joint |= t >= 1.0;
            }
            assert!(
                reaches_joint && distal_count >= 8,
                "missing joint envelope for {end:?}"
            );
            assert!(
                belly > distal * 1.6 && distal > 0.04,
                "muscle must taper into a real joint: end={end:?}, belly={belly}, distal={distal}"
            );
        }
    }

    #[test]
    fn grasping_palm_dimensions_and_opposed_thumb_transfer_between_sizes() {
        let bounds = |width, length, side| {
            let mut parts = Parts::default();
            claw_palm(
                &mut parts.matte,
                side,
                width,
                length,
                Vec3::ONE,
                Vec3::splat(0.2),
            );
            vertices(parts).iter().fold(
                (Vec3::splat(f32::INFINITY), Vec3::splat(f32::NEG_INFINITY)),
                |(low, high), p| (low.min(*p), high.max(*p)),
            )
        };
        let (small_low, small_high) = bounds(0.07, 0.08, 1.0);
        let (large_low, large_high) = bounds(0.13, 0.14, 1.0);
        let (mirror_low, mirror_high) = bounds(0.13, 0.14, -1.0);
        assert!(large_high.x - large_low.x > (small_high.x - small_low.x) * 1.4);
        assert!(-large_low.y > -small_low.y * 1.3);
        assert!(
            large_high.z > 0.10 && large_low.y < -0.25,
            "hanging curled fingers: {large_low:?}..{large_high:?}"
        );
        assert!((large_low.x + mirror_high.x).abs() < 0.005 && (large_high.x + mirror_low.x).abs() < 0.005, "opposed thumbs mirror across the palm: left={large_low:?}..{large_high:?}, right={mirror_low:?}..{mirror_high:?}");
    }
}

#[cfg(test)]
mod topknot_fit_tests {
    use super::*;

    #[test]
    fn shaved_scalp_retains_the_crown_and_fades_to_skin_without_new_geometry() {
        for (model, woman) in [
            (CreatureModel::Hobgoblin, true),
            (CreatureModel::Orc, true),
            (CreatureModel::Orc, false),
            (CreatureModel::Troll, true),
            (CreatureModel::Troll, false),
        ] {
            let look = Look::with_choice(model, 42, Some(Variant { woman, ..default() }));
            let hair = hair_color(&look);
            let crown = hair.lerp(look.skin, 0.55);
            let at = |y: f32| {
                topknot_scalp_pigment(
                    look.skin,
                    hair,
                    Vec3::new((1.0 - y * y).sqrt(), y, 0.0),
                )
            };
            assert_eq!(at(-1.0), look.skin);
            assert!(at(1.0).distance(crown) < 1e-6);
            assert!(at(-0.1).distance(look.skin) < at(0.3).distance(look.skin));
            assert!(at(0.3).distance(look.skin) < crown.distance(look.skin));
            let mut old = Builder::default();
            old.blob(TOPKNOT_SCALP_CENTER, TOPKNOT_SCALP_RADII, 2, 0.0, crown);
            let mut fitted = Builder::default();
            topknot_scalp(&mut fitted, look.skin, hair);
            assert_eq!(
                old.surface_triangles().collect::<Vec<_>>(),
                fitted.surface_triangles().collect::<Vec<_>>(),
                "{model:?}: pigment must not change the hair silhouette"
            );
        }
    }

    #[test]
    fn topknot_crest_cap_fans_are_buried_at_both_ends() {
        for (style, lanes) in [(TopknotStyle::Gathered, 3), (TopknotStyle::Braided, 5)] {
            let mut crest = Builder::default();
            topknot_crest(&mut crest, Vec3::ONE, style);
            let mut fans = std::collections::HashMap::<[u32; 3], Vec<Vec3>>::new();
            for [a, b, c] in crest.surface_triangles() {
                fans.entry(a.to_array().map(f32::to_bits))
                    .or_default()
                    .extend([a, b, c]);
            }
            let mut scalp_caps = 0;
            let mut tie_caps = 0;
            for points in fans.values().filter(|points| points.len() >= 24) {
                let center = points[0];
                let (envelope_center, envelope_radii) = if center.z > 0.0 {
                    scalp_caps += 1;
                    (TOPKNOT_SCALP_CENTER, TOPKNOT_SCALP_RADII)
                } else {
                    tie_caps += 1;
                    (TOPKNOT_TIE, TOPKNOT_TIE_RADII)
                };
                for point in points {
                    let extent = ((*point - envelope_center) / envelope_radii).length();
                    assert!(
                        extent < 0.95,
                        "exposed crest cap: {point:?}, extent {extent:.3}"
                    );
                }
            }
            assert_eq!((scalp_caps, tie_caps), (lanes, lanes));
        }
    }

    #[test]
    fn braided_crest_enters_its_tie_and_keeps_the_nape_envelope() {
        let look = Look::with_choice(
            CreatureModel::Troll,
            42,
            Some(Variant {
                woman: true,
                ..default()
            }),
        );
        let mut wild = Parts::default();
        authored_topknot_tail(&mut wild, &look, TopknotStyle::Wild);
        let mut braided = Parts::default();
        authored_topknot_tail(&mut braided, &look, TopknotStyle::Braided);
        let tie = Ellipsoid(TOPKNOT_TIE, TOPKNOT_TIE_RADII);
        let points: Vec<_> = braided.matte.surface_triangles().flatten().collect();
        assert!(points.iter().any(|&p| tie.distance(p) < -0.001));
        assert!(points.iter().any(|&p| p.y < 0.12 && tie.distance(p) > 0.10));
        let (wild_low, _) = wild.matte.bounds();
        let (braided_low, _) = braided.matte.bounds();
        assert!(braided_low.y >= wild_low.y - 0.015);
        assert!(braided_low.z >= wild_low.z - 0.025);
    }

    #[test]
    fn topknot_refinement_matches_shared_transition_edges() {
        let look = Look::with_choice(CreatureModel::Orc, 42, None).dressed(Wardrobe::Juliet);
        let fit = hair_envelope::HairEnvelope::for_look(&look).unwrap();
        let a = Vec3::new(-0.03, 0.16, -0.20);
        let b = Vec3::new(0.03, 0.28, -0.08);
        let edge = b - a;
        let samples = |third: Vec3, reverse| {
            let mut source = Builder::default();
            source.tri(
                if reverse {
                    [b, a, third]
                } else {
                    [a, b, third]
                },
                Vec3::ONE,
            );
            let source =
                source.refine_for_fit(0.01, |tri| tri.iter().any(|p| p.y > fit.transition()));
            let mut shared = std::collections::BTreeSet::new();
            for tri in source.surface_triangles() {
                if tri.iter().any(|p| p.y > fit.transition()) {
                    assert!(
                        (tri[0] - tri[1])
                            .length()
                            .max((tri[1] - tri[2]).length())
                            .max((tri[2] - tri[0]).length())
                            <= 0.010001,
                        "depth cap must not stop ordinary refinement early"
                    );
                }
                for p in tri {
                    let t = (p - a).dot(edge) / edge.length_squared();
                    if (0.0..=1.000001).contains(&t) && (a + edge * t).distance(p) < 1e-6 {
                        let p = fit.fit(p);
                        shared.insert((
                            (p.x * 1e6).round() as i32,
                            (p.y * 1e6).round() as i32,
                            (p.z * 1e6).round() as i32,
                        ));
                    }
                }
            }
            shared
        };
        let first = samples(Vec3::new(-0.10, 0.30, -0.01), false);
        let second = samples(Vec3::new(0.20, 0.10, -0.05), true);
        assert!(first.len() > 8);
        assert_eq!(
            first, second,
            "adjacent covered triangles must share fitted edge samples"
        );
    }

    #[test]
    fn topknot_coverage_suppresses_the_complete_recipe_not_just_the_crest() {
        for (model, woman, style) in [
            (CreatureModel::Orc, false, TopknotStyle::Tied),
            (CreatureModel::Troll, true, TopknotStyle::Braided),
            (CreatureModel::Hobgoblin, true, TopknotStyle::Gathered),
        ] {
            let native = Look::with_choice(model, 42, Some(Variant { woman, ..default() }));
            let mut original = Parts::default();
            topknot(&mut original, &native, style);
            assert!(original.matte.surface_triangles().count() > 0);
            for item in ["helm", "fedora", "iron-skull-cap", "hooded-cloak"] {
                let mut gear = Equipment::default();
                gear.select(item).unwrap();
                let equipped = native.clone().equipped(gear);
                assert!(!hair_shows(&equipped), "{item}");
                let mut covered = Parts::default();
                topknot(&mut covered, &equipped, style);
                assert_eq!(
                    covered.matte.surface_triangles().count(),
                    0,
                    "{model:?}/{item}"
                );
                let mut restored = Parts::default();
                topknot(
                    &mut restored,
                    &equipped.equipped(Equipment::default()),
                    style,
                );
                original.matte.assert_same_recipe(&restored.matte);
            }
        }
    }

    #[test]
    fn topknot_fitting_preserves_exposed_tail_and_bare_recipe() {
        for (model, woman, style) in [
            (CreatureModel::Orc, false, TopknotStyle::Tied),
            (CreatureModel::Orc, true, TopknotStyle::Wild),
            (CreatureModel::Troll, false, TopknotStyle::Wild),
            (CreatureModel::Troll, true, TopknotStyle::Braided),
            (CreatureModel::Hobgoblin, true, TopknotStyle::Gathered),
        ] {
            let native = Look::with_choice(model, 42, Some(Variant { woman, ..default() }));
            let mut original = Parts::default();
            authored_topknot(&mut original, &native, style);
            let mut bare = Parts::default();
            topknot(&mut bare, &native, style);
            original.matte.assert_same_recipe(&bare.matte);
            for wardrobe in [Wardrobe::Pirate, Wardrobe::Witch, Wardrobe::Juliet] {
                let dressed = native.clone().dressed(wardrobe);
                let envelope = hair_envelope::HairEnvelope::for_look(&dressed).unwrap();
                let mut fitted = Parts::default();
                topknot(&mut fitted, &dressed, style);
                let raw: Vec<_> = original.matte.surface_triangles().collect();
                let actual: Vec<_> = fitted.matte.surface_triangles().collect();
                eprintln!(
                    "{model:?}/{woman}/{wardrobe:?}: raw={} fitted={}",
                    raw.len(),
                    actual.len()
                );
                assert!(actual.len() >= raw.len());
                assert!(actual.len() < raw.len() * 20, "bounded local refinement");
                let key = |p: &Vec3| {
                    (
                        (p.x * 1e7).round() as i32,
                        (p.y * 1e7).round() as i32,
                        (p.z * 1e7).round() as i32,
                    )
                };
                let points: std::collections::BTreeSet<_> =
                    actual.iter().flatten().map(key).collect();
                assert!(actual.iter().flatten().all(|p| p.is_finite()));
                let mut retained = 0;
                for a in raw.iter().flatten() {
                    if a.y <= envelope.transition() {
                        assert!(points.contains(&key(a)), "exposed tail must stay authored");
                        retained += 1;
                    }
                }
                assert!(retained > 30);
                let mut restored = Parts::default();
                topknot(&mut restored, &dressed.dressed(Wardrobe::Native), style);
                original.matte.assert_same_recipe(&restored.matte);
                let mut meshes = Assets::<Mesh>::default();
                let mut materials = Assets::<StandardMaterial>::default();
                let model = fitted.finish(
                    &mut meshes,
                    &crate::props::PropMaterials::new(&mut materials),
                );
                assert!(!model.parts.is_empty());
                for part in &model.parts {
                    let mesh = meshes.get(&part.mesh).unwrap();
                    let Some(bevy::mesh::VertexAttributeValues::Float32x3(normals)) =
                        mesh.attribute(Mesh::ATTRIBUTE_NORMAL)
                    else {
                        panic!("hair normals");
                    };
                    assert!(normals.iter().all(|n| {
                        let n = Vec3::from_array(*n);
                        n.is_finite() && (n.length() - 1.0).abs() < 0.001
                    }));
                }
            }
        }
    }

    #[test]
    fn species_topknots_clear_resolved_hat_lining() {
        for (model, woman, style) in [
            (CreatureModel::Orc, false, TopknotStyle::Tied),
            (CreatureModel::Orc, true, TopknotStyle::Wild),
            (CreatureModel::Troll, false, TopknotStyle::Wild),
            (CreatureModel::Troll, true, TopknotStyle::Braided),
            (CreatureModel::Hobgoblin, true, TopknotStyle::Gathered),
        ] {
            for (wardrobe, profile) in [
                (Wardrobe::Pirate, crown_parts::CrownProfile::tricorn()),
                (Wardrobe::Witch, crown_parts::CrownProfile::witch_hat()),
                (Wardrobe::Juliet, crown_parts::CrownProfile::veiled()),
            ] {
                let look = Look::with_choice(model, 42, Some(Variant { woman, ..default() }))
                    .dressed(wardrobe);
                assert!(hair_shows(&look));
                let mut shell = Builder::default();
                profile.emit(&mut shell, Vec3::ONE);
                for smooth in [false, true] {
                    let mut p = Parts::default();
                    if smooth {
                        p.soften();
                    }
                    topknot(&mut p, &look, style);
                    let center = profile.cranium.center;
                    let mut witnesses = 0;
                    for tri in p.matte.surface_triangles() {
                        for at in [
                            tri[0],
                            (tri[0] + tri[1]) * 0.5,
                            (tri[0] + tri[1] + tri[2]) / 3.0,
                        ] {
                            if at.y < profile.opening + 0.002 {
                                continue;
                            }
                            let wall = shell
                                .inner_surface(center, (at - center).normalize())
                                .expect("actual hat lining");
                            assert!(at.distance(center)+0.001 < wall.distance(center),
                                "{model:?}/{woman}/{wardrobe:?}/{smooth}: topknot crosses crown at {at:?}; fitted triangle={tri:?}");
                            witnesses += 1;
                        }
                    }
                    assert!(witnesses > 30, "nonempty covered topknot witnesses");
                }
            }
        }
    }
}
