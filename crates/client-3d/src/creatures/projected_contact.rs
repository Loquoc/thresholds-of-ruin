//! Exact projected contact between rendered cloth triangles.
//! Callers retain ownership of the moved vertices, pins and slope limits.
use super::*;
use std::collections::BTreeMap;

const CELL: f32 = 0.04;

/// Clip an actual support face to one projected cloth face. Interpolated Z is
/// retained: a distant vertex of a crossing knee triangle cannot inflate cloth.
pub(super) fn intersection(support: [Vec3; 3], cloth: [Vec3; 3]) -> impl Iterator<Item = Vec3> {
    // Three clipping edges; even if degenerate or coincident points double
    // at every edge, three initial vertices can yield at most 24 entries.
    // Preserve the old winding, interpolation and point order without
    // allocating a polygon per overlapping triangle pair.
    let mut polygon = [Vec3::ZERO; 24];
    polygon[..3].copy_from_slice(&support);
    let mut len = 3;
    let winding = (cloth[1] - cloth[0])
        .truncate()
        .perp_dot((cloth[2] - cloth[0]).truncate())
        .signum();
    if winding == 0.0 {
        return polygon.into_iter().take(0);
    }
    for edge in 0..3 {
        let a = cloth[edge].truncate();
        let b = cloth[(edge + 1) % 3].truncate();
        let distance = |p: Vec3| (b - a).perp_dot(p.truncate() - a) * winding;
        let mut out = [Vec3::ZERO; 24];
        let mut count = 0;
        for i in 0..len {
            let p = polygon[i];
            let q = polygon[(i + 1) % len];
            let dp = distance(p);
            let dq = distance(q);
            if dp >= 0.0 {
                out[count] = p;
                count += 1;
            }
            if (dp >= 0.0) != (dq >= 0.0) {
                out[count] = p.lerp(q, dp / (dp - dq));
                count += 1;
            }
        }
        polygon = out;
        len = count;
        if len == 0 {
            break;
        }
    }
    polygon.into_iter().take(len)
}
/// The projected plane is invariant during a single cloth-face query.
/// Keep the same arithmetic/order as the scalar depth calculation.
pub(super) struct ContactPlane {
    a: Vec3,
    v: Vec2,
    w: Vec2,
    det: f32,
    dz_b: f32,
    dz_c: f32,
}

impl ContactPlane {
    pub(super) fn new(tri: [Vec3; 3]) -> Option<Self> {
        let [a, b, c] = tri;
        let v = (b - a).truncate();
        let w = (c - a).truncate();
        let det = v.perp_dot(w);
        (det.abs() > 1e-10).then_some(Self {
            a,
            v,
            w,
            det,
            dz_b: b.z - a.z,
            dz_c: c.z - a.z,
        })
    }

    pub(super) fn depth(&self, xy: Vec2) -> f32 {
        let q = xy - self.a.truncate();
        self.a.z
            + q.perp_dot(self.w) / self.det * self.dz_b
            + self.v.perp_dot(q) / self.det * self.dz_c
    }
}

#[derive(Clone, Copy)]
pub(super) struct FaceBounds {
    low: Vec3,
    high: Vec3,
}

impl FaceBounds {
    pub(super) fn new(tri: [Vec3; 3]) -> Self {
        let [a, b, c] = tri;
        Self {
            low: a.min(b).min(c),
            high: a.max(b).max(c),
        }
    }

    pub(super) fn may_contact(self, support: Self, gap: f32) -> bool {
        // A projected support point is a convex combination of its
        // triangle vertices; it cannot exceed the support's max Z.
        // Likewise the cloth plane within its own triangle cannot be
        // shallower than min Z. Leave a conservative rounding allowance.
        const EPS: f32 = 0.00001;
        support.high.x + EPS >= self.low.x
            && self.high.x + EPS >= support.low.x
            && support.high.y + EPS >= self.low.y
            && self.high.y + EPS >= support.low.y
            && support.high.z + gap + EPS >= self.low.z
    }

    fn cells(self) -> impl Iterator<Item = (i32, i32)> {
        let x0 = (self.low.x / CELL).floor() as i32;
        let x1 = (self.high.x / CELL).floor() as i32;
        let y0 = (self.low.y / CELL).floor() as i32;
        let y1 = (self.high.y / CELL).floor() as i32;
        (x0..=x1).flat_map(move |x| (y0..=y1).map(move |y| (x, y)))
    }
}
pub(super) fn slope_majorant(xy: &[Vec2], required: &[f32], slope: f32) -> Vec<f32> {
    // Zero-demand nodes can never improve the outward-only maximum (it
    // starts at zero). Most nearly separated cloth layers have very few
    // active contacts, so avoid distance calculations for every pair.
    let active: Vec<_> = xy.iter().zip(required).filter(|(_, d)| **d > 0.0).collect();
    xy.iter()
        .map(|point| {
            active
                .iter()
                .map(|(q, d)| **d - slope * point.distance(**q))
                .fold(0.0, f32::max)
        })
        .collect()
}
/// Positive Z displacement needed at each shared output node to clear the
/// retained support. Inputs are already in one projection frame; callers
/// may share indices between front and back surfaces to preserve thickness.
pub(super) fn required_shifts(
    base: &[Vec3],
    faces: &[[usize; 3]],
    support: &[[Vec3; 3]],
    xy: &[Vec2],
    group: &[usize],
    gap: f32,
) -> Vec<f32> {
    if xy.is_empty() || support.is_empty() {
        return vec![0.0; xy.len()];
    }
    // A support that cannot reach the whole garment's conservative bounds
    // cannot reach any constituent cloth face either. Reject it before
    // indexing, and enumerate only the cells shared with the outer grid.
    let outer = FaceBounds {
        low: base
            .iter()
            .copied()
            .fold(Vec3::splat(f32::INFINITY), Vec3::min),
        high: base
            .iter()
            .copied()
            .fold(Vec3::splat(f32::NEG_INFINITY), Vec3::max),
    };
    let low = (outer.low.truncate() / CELL).floor().as_ivec2();
    let high = (outer.high.truncate() / CELL).floor().as_ivec2();
    let support_bounds: Vec<_> = support.iter().copied().map(FaceBounds::new).collect();
    let mut bins: BTreeMap<(i32, i32), Vec<usize>> = BTreeMap::new();
    for (i, bounds) in support_bounds.iter().copied().enumerate() {
        if !outer.may_contact(bounds, gap) {
            continue;
        }
        let lo = (bounds.low.truncate() / CELL).floor().as_ivec2().max(low);
        let hi = (bounds.high.truncate() / CELL).floor().as_ivec2().min(high);
        for x in lo.x..=hi.x {
            for y in lo.y..=hi.y {
                bins.entry((x, y)).or_default().push(i);
            }
        }
    }
    let mut required = vec![0.0f32; xy.len()];
    // A support can occupy several cells shared by one cloth face. Use
    // the current face index as a visit stamp: no candidate sorting or
    // duplicate intersection, and no clearing a support-sized buffer per
    // cloth face. The positive maximum is independent of visit order.
    let mut visited = vec![usize::MAX; support.len()];
    for (face_index, face) in faces.iter().enumerate() {
        let tri = face.map(|i| base[i]);
        let Some(plane) = ContactPlane::new(tri) else {
            continue;
        };
        let bounds = FaceBounds::new(tri);
        let mut shift = 0.0f32;
        for cell in bounds.cells() {
            if let Some(indices) = bins.get(&cell) {
                for &index in indices {
                    if visited[index] == face_index {
                        continue;
                    }
                    visited[index] = face_index;
                    if !bounds.may_contact(support_bounds[index], gap) {
                        continue;
                    }
                    for p in intersection(support[index], tri) {
                        shift = shift.max(p.z + gap - plane.depth(p.truncate()));
                    }
                }
            }
        }
        if shift > 0.0 {
            for i in face {
                required[group[*i]] = required[group[*i]].max(shift);
            }
        }
    }
    required
}

#[cfg(test)]
mod tests {
    use super::*;

    // Exhaustive narrow-phase reference; deliberately no grid, cell clipping,
    // bounds rejection, or candidate deduplication. The test exercises only
    // the search/selection optimization, not a second geometry implementation.
    fn exhaustive(
        base: &[Vec3],
        faces: &[[usize; 3]],
        support: &[[Vec3; 3]],
        count: usize,
        group: &[usize],
        gap: f32,
    ) -> Vec<f32> {
        let mut required = vec![0.0f32; count];
        for face in faces {
            let tri = face.map(|index| base[index]);
            let Some(plane) = ContactPlane::new(tri) else {
                continue;
            };
            let mut shift = 0.0f32;
            for &other in support {
                for p in intersection(other, tri) {
                    shift = shift.max(p.z + gap - plane.depth(p.truncate()));
                }
            }
            if shift > 0.0 {
                for &index in face {
                    required[group[index]] = required[group[index]].max(shift);
                }
            }
        }
        required
    }

    #[test]
    fn projected_candidates_match_exhaustive_faces_and_shared_nodes() {
        // Deterministic non-axis-aligned faces, both windings, crossing cell
        // boundaries on both sides of zero. Include a face spanning several
        // cells, fully behind/front/disjoint supports, shared groups, and
        // degenerate projections in addition to the randomized cloud.
        let mut state = 19u32;
        let mut next = || {
            state = state.wrapping_mul(1664525).wrapping_add(1013904223);
            (state >> 8) as f32 / ((1u32 << 24) as f32)
        };
        let mut positive_cases = 0;
        let mut clear_cases = 0;
        for case in 0..80 {
            let mut base = Vec::new();
            let mut faces = Vec::new();
            let mut xy = Vec::new();
            let mut group = Vec::new();
            for i in 0..15 {
                let x = (next() - 0.5) * 0.30;
                let y = (next() - 0.5) * 0.42;
                let z = next() * 0.08;
                let width = if i % 4 == 0 {
                    0.08
                } else {
                    0.015 + next() * 0.03
                };
                let height = 0.017 + next() * 0.07;
                let mut tri = [
                    Vec3::new(x, y, z),
                    Vec3::new(x + width, y - 0.014, z + 0.013),
                    Vec3::new(x - 0.009, y + height, z - 0.009),
                ];
                if i % 3 == 0 {
                    tri.swap(1, 2);
                }
                if i == 14 {
                    tri[2] = tri[1];
                }
                let start = base.len();
                faces.push([start, start + 1, start + 2]);
                // Share output group coordinates across two separate surface
                // faces (like an apron front/back seam). Geometry can differ.
                for (j, v) in tri.into_iter().enumerate() {
                    let slot = if i >= 10 {
                        (i - 10) * 3 + j
                    } else {
                        xy.push(v.truncate());
                        xy.len() - 1
                    };
                    group.push(slot);
                    base.push(v);
                }
            }
            let mut support = Vec::new();
            let z_offset = if case % 4 == 0 { -0.17 } else { 0.0 };
            for i in 0..35 {
                let x = (next() - 0.5) * 0.40;
                let y = (next() - 0.5) * 0.50;
                let z = next() * 0.15 + z_offset - 0.04;
                let width = if i % 7 == 0 {
                    0.16
                } else {
                    0.01 + next() * 0.055
                };
                let mut tri = [
                    Vec3::new(x, y, z),
                    Vec3::new(x + width, y - 0.006, z - 0.025),
                    Vec3::new(x - 0.013, y + 0.06, z + 0.037),
                ];
                if i % 2 == 0 {
                    tri.swap(1, 2);
                }
                support.push(tri);
            }
            // A broad face partly outside the entire apron projection; the
            // intersection can contribute even when no support vertex is
            // contained in any cloth triangle.
            support.push([
                Vec3::new(-0.4, -0.04, z_offset + 0.07),
                Vec3::new(0.4, -0.04, z_offset + 0.08),
                Vec3::new(0.0, 0.22, z_offset + 0.12),
            ]);
            let gap = 0.004;
            let expected = exhaustive(&base, &faces, &support, xy.len(), &group, gap);
            let actual = required_shifts(&base, &faces, &support, &xy, &group, gap);
            assert_eq!(
                actual.iter().map(|x| x.to_bits()).collect::<Vec<_>>(),
                expected.iter().map(|x| x.to_bits()).collect::<Vec<_>>(),
                "case {case}"
            );
            positive_cases += usize::from(expected.iter().any(|&d| d > 0.0));
            clear_cases += usize::from(expected.iter().all(|&d| d == 0.0));
        }
        assert!(
            positive_cases > 40 && clear_cases >= 15,
            "positive={positive_cases}, clear={clear_cases}"
        );
    }
}
