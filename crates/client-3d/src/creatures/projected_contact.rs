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
    // Only support cells inside the outer projection can contribute.
    let low = base
        .iter()
        .fold(Vec2::splat(f32::INFINITY), |a, p| a.min(p.truncate()));
    let high = base
        .iter()
        .fold(Vec2::splat(f32::NEG_INFINITY), |a, p| a.max(p.truncate()));
    let low = (low / CELL).floor().as_ivec2();
    let high = (high / CELL).floor().as_ivec2();
    let support_bounds: Vec<_> = support.iter().copied().map(FaceBounds::new).collect();
    let mut bins: BTreeMap<(i32, i32), Vec<usize>> = BTreeMap::new();
    for (i, bounds) in support_bounds.iter().copied().enumerate() {
        for cell in bounds
            .cells()
            .filter(|&(x, y)| x >= low.x && x <= high.x && y >= low.y && y <= high.y)
        {
            bins.entry(cell).or_default().push(i);
        }
    }
    let mut required = vec![0.0f32; xy.len()];
    let mut candidates = Vec::new();
    for face in faces {
        let tri = face.map(|i| base[i]);
        let Some(plane) = ContactPlane::new(tri) else {
            continue;
        };
        let bounds = FaceBounds::new(tri);
        candidates.clear();
        for cell in bounds.cells() {
            if let Some(v) = bins.get(&cell) {
                candidates.extend(v.iter().copied());
            }
        }
        candidates.sort_unstable();
        candidates.dedup();
        let mut shift = 0.0f32;
        for &index in &candidates {
            if !bounds.may_contact(support_bounds[index], gap) {
                continue;
            }
            for p in intersection(support[index], tri) {
                shift = shift.max(p.z + gap - plane.depth(p.truncate()));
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
