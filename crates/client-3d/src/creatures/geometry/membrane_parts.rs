//! Closed stretched skin around a fan of articulated supports.
//! Recipes own landmarks, facing, scallop depth, tension and physical thickness.
use super::*;
use bevy::mesh::VertexAttributeValues;
use std::{cell::OnceCell, collections::HashMap};

pub(super) struct MembraneFan<'a> {
    pub center: Vec3,
    pub rim: &'a [Vec3],
    pub outward: Vec3,
    pub scallop: f32,
    pub camber: f32,
    pub support_bow: f32,
    pub thickness: f32,
}

struct Surface {
    points: Vec<Vec3>,
    triangles: Vec<[usize; 3]>,
    boundary: Vec<usize>,
    normal: Vec3,
}

const RADIAL: usize = 6;
const EDGE: usize = 8;

impl MembraneFan<'_> {
    fn surface(&self) -> Surface {
        assert!(self.rim.len() >= 2);
        let normal = self.outward.normalize_or(Vec3::Y);
        let angular = (self.rim.len() - 1) * EDGE;
        let mut points = vec![self.center];
        let index = |r: usize, j: usize| 1 + (r - 1) * (angular + 1) + j;
        for r in 1..=RADIAL {
            let reach = r as f32 / RADIAL as f32;
            for j in 0..=angular {
                let panel = (j / EDGE).min(self.rim.len() - 2);
                let t = (j - panel * EDGE) as f32 / EDGE as f32;
                let bay = (PI * t).sin().max(0.0);
                let edge = self.rim[panel]
                    .lerp(self.rim[panel + 1], t)
                    .lerp(self.center, self.scallop * bay);
                let bow = 4.0 * reach * (1.0 - reach) * (self.support_bow + self.camber * bay);
                points.push(self.center.lerp(edge, reach) + normal * bow);
            }
        }
        let mut triangles = Vec::new();
        for j in 0..angular {
            triangles.push([0, index(1, j), index(1, j + 1)]);
        }
        for r in 1..RADIAL {
            for j in 0..angular {
                triangles.push([index(r, j), index(r + 1, j), index(r + 1, j + 1)]);
                triangles.push([index(r, j), index(r + 1, j + 1), index(r, j + 1)]);
            }
        }
        let first = triangles[0].map(|i| points[i]);
        let reverse = (first[1] - first[0]).cross(first[2] - first[0]).dot(normal) < 0.0;
        if reverse {
            for tri in &mut triangles {
                tri.swap(1, 2);
            }
        }
        let mut boundary = vec![0];
        boundary.extend((1..=RADIAL).map(|r| index(r, 0)));
        boundary.extend((1..=angular).map(|j| index(RADIAL, j)));
        boundary.extend((1..RADIAL).rev().map(|r| index(r, angular)));
        if reverse {
            boundary.reverse();
        }
        Surface {
            points,
            triangles,
            boundary,
            normal,
        }
    }

    pub(super) fn emit(&self, b: &mut Builder, color: Vec3) {
        self.surface().emit(b, color, self.thickness);
    }
}

impl Surface {
    fn emit(&self, b: &mut Builder, color: Vec3, thickness: f32) {
        let surface = self;
        let half = surface.normal * thickness * 0.5;
        let mut normals = vec![Vec3::ZERO; surface.points.len()];
        for tri in &surface.triangles {
            let p = tri.map(|i| surface.points[i]);
            let n = (p[1] - p[0]).cross(p[2] - p[0]);
            for i in tri {
                normals[*i] += n;
            }
        }
        for n in &mut normals {
            *n = n.normalize_or(surface.normal);
        }
        for tri in &surface.triangles {
            let p = tri.map(|i| surface.points[i] + half);
            let n = tri.map(|i| normals[i]);
            b.tri_smooth(p, n, [color; 3]);
            let back = [tri[0], tri[2], tri[1]];
            b.tri_smooth(
                back.map(|i| surface.points[i] - half),
                back.map(|i| -normals[i]),
                [color * 0.82; 3],
            );
        }
        for k in 0..surface.boundary.len() {
            let a = surface.points[surface.boundary[k]];
            let c = surface.points[surface.boundary[(k + 1) % surface.boundary.len()]];
            b.tri([a + half, a - half, c - half], color * 0.76);
            b.tri([a + half, c - half, c + half], color * 0.76);
        }
    }
}

/// Skin weights at the wrist and outer landmark of one radial support, in
/// the order body, arm, hand. Weight can change down a spoke when the
/// membrane stretches between two bones.
#[derive(Clone, Copy)]
pub(super) struct SpokeSkin {
    pub near: Vec3,
    pub far: Vec3,
}

impl SpokeSkin {
    pub(super) const BODY: Vec3 = Vec3::X;
    pub(super) const ARM: Vec3 = Vec3::Y;
    pub(super) const HAND: Vec3 = Vec3::Z;

    pub(super) const fn rigid(joint: Vec3) -> Self {
        Self {
            near: joint,
            far: joint,
        }
    }
}

/// One membrane, not overlapping rigid panels: identical geometric points
/// always carry identical joint weights, including front, back and rim.
/// The sampled surface is built only on a cache miss, and reused for binding.
pub(super) struct ArticulatedFan<'a> {
    fan: MembraneFan<'a>,
    spokes: &'a [SpokeSkin],
    surface: OnceCell<Surface>,
}

impl<'a> ArticulatedFan<'a> {
    pub(super) fn new(fan: MembraneFan<'a>, spokes: &'a [SpokeSkin]) -> Self {
        assert_eq!(fan.rim.len(), spokes.len());
        debug_assert!(spokes.iter().all(|s| [s.near, s.far].into_iter().all(|w| {
            w.is_finite() && w.min_element() >= 0.0 && (w.element_sum() - 1.0).abs() < 1e-5
        })));
        Self {
            fan,
            spokes,
            surface: OnceCell::new(),
        }
    }

    fn surface(&self) -> &Surface {
        self.surface.get_or_init(|| self.fan.surface())
    }

    pub(super) fn emit(&self, builder: &mut Builder, color: Vec3) {
        self.surface().emit(builder, color, self.fan.thickness);
    }

    fn weights(&self) -> Vec<Vec3> {
        let angular = (self.spokes.len() - 1) * EDGE;
        let mut weights = Vec::with_capacity(self.surface().points.len());
        // The fan's center is the articulated wrist. Its position coincides
        // with the hand joint, but its thickness follows the arm, the owner
        // of the fixed inner leading edge.
        weights.push(SpokeSkin::ARM);
        for r in 1..=RADIAL {
            let reach = r as f32 / RADIAL as f32;
            for j in 0..=angular {
                let panel = (j / EDGE).min(self.spokes.len() - 2);
                let t = (j - panel * EDGE) as f32 / EDGE as f32;
                let [a, b] = [self.spokes[panel], self.spokes[panel + 1]];
                let near = a.near.lerp(b.near, t);
                let far = a.far.lerp(b.far, t);
                weights.push(near.lerp(far, reach));
            }
        }
        weights
    }

    /// Called before the mesh enters the shared cache. Associate each skin
    /// sample with the exact positions used by the triangle emitter: vertex
    /// deduplication can preserve different normals/colors at the same point
    /// but must not move one side of the thickness independently.
    pub(super) fn bind(&self, mesh: &mut Mesh) {
        let surface = self.surface();
        let half = surface.normal * self.fan.thickness * 0.5;
        let key = |point: Vec3| {
            point
                .to_array()
                .map(|x| if x == 0.0 { 0 } else { x.to_bits() })
        };
        let mut weights_by_point = HashMap::with_capacity(surface.points.len() * 2);
        for (&point, weight) in surface.points.iter().zip(self.weights()) {
            for point in [point + half, point - half] {
                let previous = weights_by_point.insert(key(point), weight);
                debug_assert!(previous.is_none_or(|w| w.distance(weight) < 1e-5));
            }
        }
        let Some(VertexAttributeValues::Float32x3(positions)) =
            mesh.attribute(Mesh::ATTRIBUTE_POSITION)
        else {
            panic!("membrane position buffer");
        };
        let indices = vec![[0u16, 1, 2, 0]; positions.len()];
        let weights: Vec<_> = positions
            .iter()
            .map(|&p| {
                let w = weights_by_point[&key(Vec3::from(p))];
                [w.x, w.y, w.z, 0.0]
            })
            .collect();
        mesh.insert_attribute(
            Mesh::ATTRIBUTE_JOINT_INDEX,
            VertexAttributeValues::Uint16x4(indices),
        );
        mesh.insert_attribute(Mesh::ATTRIBUTE_JOINT_WEIGHT, weights);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn membrane_fan_keeps_support_anchors_and_curves_the_free_edge() {
        let rim = [
            Vec3::new(0.6, 0.0, 0.1),
            Vec3::new(0.5, 0.0, -0.25),
            Vec3::new(0.2, 0.0, -0.4),
        ];
        let fan = MembraneFan {
            center: Vec3::ZERO,
            rim: &rim,
            outward: Vec3::Y,
            scallop: 0.16,
            camber: -0.018,
            support_bow: 0.01,
            thickness: 0.006,
        };
        let surface = fan.surface();
        let stride = (rim.len() - 1) * EDGE + 1;
        let outside = 1 + (RADIAL - 1) * stride;
        for (k, anchor) in rim.iter().enumerate() {
            assert!(
                surface.points[outside + k * EDGE].distance(*anchor) < 1e-6,
                "finger anchor moved"
            );
        }
        let middle = surface.points[outside + EDGE / 2];
        assert!(
            middle.length() < rim[0].lerp(rim[1], 0.5).length() - 0.04,
            "free edge should scallop inward"
        );
        assert!(
            surface.points.iter().any(|p| p.y < -0.005),
            "skin has shallow tension between bowed supports"
        );
    }

    #[test]
    fn articulated_samples_follow_their_bone_landmarks() {
        let rim = [
            Vec3::new(0.6, 0.0, 0.1),
            Vec3::new(0.5, 0.0, -0.25),
            Vec3::new(0.2, 0.0, -0.4),
        ];
        let spokes = [
            SpokeSkin::rigid(SpokeSkin::HAND),
            SpokeSkin::rigid(SpokeSkin::ARM),
            SpokeSkin {
                near: SpokeSkin::ARM,
                far: SpokeSkin::BODY,
            },
        ];
        let fan = ArticulatedFan::new(
            MembraneFan {
                center: Vec3::ZERO,
                rim: &rim,
                outward: Vec3::Y,
                scallop: 0.16,
                camber: -0.018,
                support_bow: 0.01,
                thickness: 0.006,
            },
            &spokes,
        );
        let w = fan.weights();
        let stride = (rim.len() - 1) * EDGE + 1;
        let outside = 1 + (RADIAL - 1) * stride;
        assert_eq!(w[0], SpokeSkin::ARM);
        for (i, s) in spokes.iter().enumerate() {
            assert_eq!(w[outside + i * EDGE], s.far);
        }
        assert_eq!(
            w[outside + EDGE / 2],
            (SpokeSkin::HAND + SpokeSkin::ARM) * 0.5
        );
        assert_eq!(
            w[1 + (RADIAL / 2 - 1) * stride + 2 * EDGE],
            (SpokeSkin::ARM + SpokeSkin::BODY) * 0.5
        );
    }

    #[test]
    fn membrane_fan_mirrors_geometry_while_preserving_outer_facing() {
        let rim = [
            Vec3::new(0.02, 0.10, -0.46),
            Vec3::new(0.07, -0.14, -0.60),
            Vec3::new(0.13, -0.32, -0.50),
            Vec3::new(0.17, -0.42, -0.26),
        ];
        let make = |rim: &[Vec3], normal| {
            MembraneFan {
                center: Vec3::ZERO,
                rim,
                outward: normal,
                scallop: 0.16,
                camber: -0.018,
                support_bow: 0.01,
                thickness: 0.006,
            }
            .surface()
        };
        let right = make(&rim, Vec3::X);
        let mirrored = rim.map(|p| p * Vec3::new(-1.0, 1.0, 1.0));
        let left = make(&mirrored, Vec3::NEG_X);
        assert_eq!(right.points.len(), left.points.len());
        for (a, b) in right.points.iter().zip(&left.points) {
            assert!((*a * Vec3::new(-1.0, 1.0, 1.0)).distance(*b) < 1e-6);
        }
        for surface in [right, left] {
            for tri in surface.triangles {
                let p = tri.map(|i| surface.points[i]);
                assert!(
                    (p[1] - p[0]).cross(p[2] - p[0]).dot(surface.normal) > 0.0,
                    "outer skin normal reversed"
                );
            }
        }
    }
}
