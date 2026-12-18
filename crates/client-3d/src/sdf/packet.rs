//! Four independent distance queries with the same ordered sculpt steps.
//! Keep component order and divisions identical to differential.rs. The
//! scalar path still handles derivatives, individual queries and row tails.
use super::{Sculpt, Shape, Step};
use bevy::prelude::*;

#[derive(Clone, Copy)]
struct Points {
    x: Vec4,
    y: Vec4,
    z: Vec4,
}

impl Points {
    #[inline]
    fn offset(self, center: Vec3) -> Self {
        Self {
            x: self.x - center.x,
            y: self.y - center.y,
            z: self.z - center.z,
        }
    }

    #[inline]
    fn dot(self, v: Vec3) -> Vec4 {
        self.x * v.x + self.y * v.y + self.z * v.z
    }

    #[inline]
    fn length(self) -> Vec4 {
        (self.x * self.x + self.y * self.y + self.z * self.z).map(f32::sqrt)
    }

    #[inline]
    fn scaled_length(self, radii: Vec3) -> Vec4 {
        Self {
            x: self.x / radii.x,
            y: self.y / radii.y,
            z: self.z / radii.z,
        }
        .length()
    }

    #[inline]
    fn distance(self, shape: Shape) -> Vec4 {
        match shape {
            Shape::Ellipsoid(center, radii) => {
                let p = self.offset(center);
                let k0 = p.scaled_length(radii);
                let k1 = p.scaled_length(radii * radii);
                Vec4::select(
                    k1.cmplt(Vec4::splat(1e-6)),
                    Vec4::splat(-radii.min_element()),
                    k0 * (k0 - 1.0) / k1,
                )
            }
            Shape::Capsule(a, b, ra, rb) => {
                let ab = b - a;
                let length_squared = ab.length_squared();
                if length_squared == 0.0 {
                    return self.offset(a).length() - ra.max(rb);
                }
                let t = (self.offset(a).dot(ab) / length_squared).clamp(Vec4::ZERO, Vec4::ONE);
                let delta = Self {
                    x: self.x - (a.x + ab.x * t),
                    y: self.y - (a.y + ab.y * t),
                    z: self.z - (a.z + ab.z * t),
                };
                delta.length() - (ra + (rb - ra) * t)
            }
            Shape::Torus(center, radii, depth) => {
                let p = self.offset(center);
                let z = p.z / depth;
                let radial = (p.x * p.x + z * z).map(f32::sqrt) - radii.x;
                (radial * radial + p.y * p.y).map(f32::sqrt) - radii.y
            }
            Shape::Beyond(normal, offset) => offset - self.dot(normal),
            Shape::Notch { base, side } => {
                let wall = (self.x.abs() - base.x) * side.x - (self.y - base.y) * side.y;
                wall.max(base.y - self.y).max(base.z - self.z)
            }
        }
    }

    fn evaluate<'a>(self, steps: impl Iterator<Item = &'a Step>) -> Vec4 {
        let empty = Vec4::splat(f32::MAX);
        let mut field = empty;
        for step in steps {
            let (next, k) = match *step {
                Step::Add(shape, k) => (self.distance(shape), k),
                Step::Union(ref child, k) => (self.evaluate(child.steps.iter()), k),
                Step::Carve(shape, k) => {
                    field = -minimum(-field, self.distance(shape), k);
                    continue;
                }
                Step::Inflate(amount) => {
                    field -= amount;
                    continue;
                }
            };
            field = if field == empty {
                next
            } else {
                minimum(field, next, k)
            };
        }
        field
    }
}

// Select the unmodified operand outside the blend. Clamping h alone would
// round through a different expression even where the field is unchanged.
#[inline]
fn minimum(a: Vec4, b: Vec4, k: f32) -> Vec4 {
    if k <= 0.0 {
        return Vec4::new(a.x.min(b.x), a.y.min(b.y), a.z.min(b.z), a.w.min(b.w));
    }
    let diff = b - a;
    let keep = diff.cmpge(Vec4::splat(k));
    if keep.all() {
        return a;
    }
    let replace = (a - b).cmpge(Vec4::splat(k));
    if replace.all() {
        return b;
    }
    let h = (0.5 + 0.5 * diff / k).clamp(Vec4::ZERO, Vec4::ONE);
    let mixed = b + (a - b) * h - k * h * (Vec4::ONE - h);
    Vec4::select(keep, a, Vec4::select(replace, b, mixed))
}

impl Sculpt {
    #[inline]
    pub(super) fn distances(&self, points: [Vec3; 4], near: &[usize]) -> [f32; 4] {
        Points {
            x: Vec4::from_array(points.map(|p| p.x)),
            y: Vec4::from_array(points.map(|p| p.y)),
            z: Vec4::from_array(points.map(|p| p.z)),
        }
        .evaluate(near.iter().map(|&i| &self.steps[i]))
        .to_array()
    }
}

#[cfg(test)]
mod tests {
    use super::super::smooth_min_with_weight;
    use super::*;

    #[test]
    fn blend_endpoints_and_hard_seams_keep_the_scalar_bits() {
        for k in [0.0, 0.001, 0.05] {
            for a in [Vec4::new(0.0, -0.0, 0.25, -1.0), Vec4::splat(0.37)] {
                for b in [
                    -a,
                    a + k,
                    a - k,
                    a + Vec4::new(0.0, k * 0.99, k * 1.01, -k * 0.5),
                ] {
                    let d = minimum(a, b, k);
                    for i in 0..4 {
                        assert_eq!(
                            d[i].to_bits(),
                            smooth_min_with_weight(a[i], b[i], k).0.to_bits()
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn collapsed_capsules_keep_the_larger_cap_and_short_tapers_bound_both_ends() {
        let mut form = Sculpt::default();
        let shape = Shape::Capsule(Vec3::ZERO, Vec3::ZERO, 0.1, 0.2);
        form.add(shape, 0.0);
        let points = [Vec3::ZERO, Vec3::X, Vec3::Y, Vec3::Z];
        let expected = points.map(|p| p.length() - 0.2);
        assert_eq!(points.map(|p| shape.distance(p)), expected);
        assert_eq!(form.distances(points, &[0]), expected);
        let end = Vec3::X * 1e-7;
        let taper = Shape::Capsule(Vec3::ZERO, end, 0.1, 0.2);
        let (lo, hi) = taper.bounds(Vec3::ZERO, end.length()).unwrap();
        assert!((lo..=hi).contains(&taper.distance(end)));
    }

    #[test]
    fn notch_packet_matches_both_slopes_floor_and_back() {
        let mut form = Sculpt::default();
        let shape = Shape::Notch {
            base: Vec3::new(0.02, 0.06, 0.01),
            side: Vec2::new(0.8, 0.6),
        };
        form.add(shape, 0.);
        let points = [
            Vec3::new(-0.18, 0.14, 0.18),
            Vec3::new(0.15, 0.13, 0.09),
            Vec3::new(0., 0.01, 0.2),
            Vec3::new(0., 0.2, -0.1),
        ];
        assert_eq!(
            form.distances(points, &[0]),
            points.map(|p| shape.distance(p))
        );
    }

    #[test]
    fn packets_keep_each_ordered_step_and_stencil_identical_to_scalar_queries() {
        let mut form = Sculpt::default();
        let mut layer = Sculpt::default();
        layer
            .add(
                Shape::Ellipsoid(Vec3::ZERO, Vec3::new(0.08, 0.04, 0.10)),
                0.0,
            )
            .carve(Shape::Beyond(Vec3::Y, 0.01), 0.014);
        form.add(
            Shape::Ellipsoid(Vec3::ZERO, Vec3::new(0.07, 0.3, 0.11)),
            0.0,
        )
        .add(
            Shape::Capsule(Vec3::Y * 0.2, Vec3::X * 0.04, 0.07, 0.025),
            0.028,
        )
        .inflate(0.003)
        .carve(Shape::Torus(Vec3::ZERO, Vec2::new(0.07, 0.03), 0.6), 0.006)
        .union(layer, 0.012)
        .carve(Shape::Beyond(Vec3::new(0.0, 0.6, 0.8), 0.09), 0.0);
        let points = [Vec3::ZERO, Vec3::Y * 0.2, Vec3::X * 0.04, Vec3::Y * 1e-10];
        let all: Vec<_> = (0..form.steps.len()).collect();
        for indices in [
            &all[..],
            &[0, 2, 4],
            &[1, 3, 5],
            &[4],
            &[],
            &[0],
            &[1],
            &[0, 3],
        ] {
            let scalar = |p| form.distance_among(p, indices.iter().map(|&i| &form.steps[i]));
            for row in 0..128 {
                let offset = Vec3::new(0.001, -0.0015, 0.0004) * row as f32;
                let queries = points.map(|p| p + offset);
                assert_eq!(
                    form.distances(queries, indices).map(f32::to_bits),
                    queries.map(scalar).map(f32::to_bits)
                );
                if indices.is_empty() {
                    continue;
                }
                let p = queries[row % 4];
                let slope = |axis: Vec3| scalar(p + axis * 0.0015) - scalar(p - axis * 0.0015);
                let n =
                    Vec3::new(slope(Vec3::X), slope(Vec3::Y), slope(Vec3::Z)).normalize_or(Vec3::Y);
                assert_eq!(
                    form.normal(p, indices).to_array().map(f32::to_bits),
                    n.to_array().map(f32::to_bits)
                );
                let mut occ = 0.0;
                for (h, w) in [(0.008f32, 1.0f32), (0.018, 0.6), (0.035, 0.35)] {
                    occ += (h - scalar(p + n * h)).max(0.0) / h * w;
                }
                assert_eq!(
                    form.occlusion(p, n, indices).to_bits(),
                    (1.0 - occ * 0.32).clamp(0.55, 1.0).to_bits()
                );
            }
        }
    }
}
