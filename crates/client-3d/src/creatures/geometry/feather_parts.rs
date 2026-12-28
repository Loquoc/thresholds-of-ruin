//! Closed feather vanes shared by wings, armor trim and headwear.
use super::*;

/// Locate a feather's narrow insertion at its actual anatomical surface and
/// sink it into the supporting mass. The free direction remains independent
/// of the cast direction so the visible vane can sweep or flare naturally.
pub(super) fn root_on_support(
    support: &crate::sdf::Sculpt,
    outside: Vec3,
    inward: Vec3,
    embed: f32,
) -> Vec3 {
    debug_assert!(embed > 0.0 && embed.is_finite());
    debug_assert!(inward.is_finite() && inward.length_squared() > 0.0);
    let inward = inward.normalize();
    let root = support.onto(outside, inward) + inward * embed;
    debug_assert!(
        support.distance(root) < 0.0,
        "feather root must lie inside its support"
    );
    root
}

/// Find an interior point along the owning tube, not an offset from its
/// nominal silhouette. Stay away from the end caps, including thin tips.
pub(super) fn root_on_tube(centerline: &[Vec3], preferred: Vec3) -> Vec3 {
    debug_assert!(centerline.len() >= 2);
    centerline
        .windows(2)
        .enumerate()
        .map(|(i, pair)| {
            let edge = pair[1] - pair[0];
            let lo = if i == 0 { 0.08 } else { 0.0 };
            let hi = if i + 2 == centerline.len() { 0.92 } else { 1.0 };
            let t = ((preferred - pair[0]).dot(edge) / edge.length_squared().max(1e-12))
                .clamp(lo, hi);
            pair[0] + t * edge
        })
        .min_by(|a, b| {
            a.distance_squared(preferred)
                .total_cmp(&b.distance_squared(preferred))
        })
        .expect("tube has at least one segment")
}

// Narrow insertion, full vane, then a long taper to a point.
const PROFILE: [(f32, f32); 7] = [
    (0.0, 0.06),
    (0.12, 0.48),
    (0.32, 1.0),
    (0.62, 0.9),
    (0.82, 0.55),
    (0.94, 0.16),
    (1.0, 0.0),
];
const FULL_STEPS: usize = 32;

fn profile_radius(t: f32, width: f32) -> f32 {
    let span = PROFILE.windows(2).find(|s| t <= s[1].0).unwrap();
    let f = ease((t - span[0].0) / (span[1].0 - span[0].0));
    width * (span[0].1 + (span[1].1 - span[0].1) * f)
}

struct VaneRows {
    values: [f32; FULL_STEPS + 1],
    len: usize,
}

impl VaneRows {
    fn uniform() -> Self {
        Self {
            values: std::array::from_fn(|row| row as f32 / FULL_STEPS as f32),
            len: FULL_STEPS + 1,
        }
    }

    fn as_slice(&self) -> &[f32] {
        &self.values[..self.len]
    }
}

/// Preserve the authored profile knots, sampling each curve by its worst
/// linear interpolation error rather than repeating the same 32 rows on every
/// tiny covert and crest. Keep the original uniform rows for striped vanes
/// so neither their authored pigment bands nor their readability change.
/// Large vanes retain the original sampling if the error budget would increase
/// their mesh complexity.
fn vane_rows(width: f32, striped: bool) -> VaneRows {
    if striped {
        return VaneRows::uniform();
    }
    let tolerance = (width * 0.03).clamp(0.000001, 0.001);
    let mut rows = VaneRows {
        values: [0.0; FULL_STEPS + 1],
        len: 1,
    };
    for span in PROFILE.windows(2) {
        let [(start, a), (end, b)] = [span[0], span[1]];
        // The cubic smoothstep has maximum second derivative 6*delta.
        // Error per evenly spaced chord is at most 6*delta/(8*n*n).
        let delta = width * (b - a).abs();
        let n = (0.75 * delta / tolerance).sqrt().ceil().max(1.0) as usize;
        if n > rows.values.len() - rows.len {
            return VaneRows::uniform();
        }
        for k in 1..=n {
            rows.values[rows.len] = if k == n {
                end
            } else {
                start + (end - start) * k as f32 / n as f32
            };
            rows.len += 1;
        }
    }
    rows
}

#[allow(clippy::too_many_arguments)]
pub(super) fn vane(
    b: &mut Builder,
    root: Vec3,
    dir: Vec3,
    len: f32,
    width: f32,
    across: Vec3,
    color: Vec3,
    bars: Option<Vec3>,
) {
    let dir = dir.normalize_or(Vec3::NEG_Z);
    let across =
        (across - dir * across.dot(dir)).normalize_or(dir.cross(Vec3::Y).normalize_or(Vec3::X));
    let normal = dir.cross(across);
    let sampling = vane_rows(width, bars.is_some());
    let samples = sampling.as_slice();
    const SECTION: [(f32, f32); 6] = [
        (-1.0, 0.0),
        (-0.045, 1.0),
        (0.045, 1.0),
        (1.0, 0.0),
        (0.045, -1.0),
        (-0.045, -1.0),
    ];
    let rings: Vec<[Vec3; 6]> = samples
        .iter()
        .map(|&t| {
            let radius = profile_radius(t, width);
            let thickness = radius * 0.12 * (1.0 - 0.35 * t);
            SECTION
                .map(|(x, y)| root + dir * len * t + across * radius * x + normal * thickness * y)
        })
        .collect();
    for row in 0..samples.len() - 1 {
        let t = (samples[row] + samples[row + 1]) * 0.5;
        let inside = root + dir * len * t;
        let pigment = match bars {
            Some(bar) if (t * 9.0).fract() < 0.32 && t > 0.15 => bar,
            _ => color * (1.0 - 0.12 * t),
        };
        for column in 0..SECTION.len() {
            let next = (column + 1) % SECTION.len();
            let pigment = if column == 1 || column == 4 {
                color.lerp(BONE, 0.18) * (1.0 - 0.08 * t)
            } else {
                pigment
            };
            b.quad_out(
                [
                    rings[row][column],
                    rings[row + 1][column],
                    rings[row + 1][next],
                    rings[row][next],
                ],
                inside,
                pigment,
            );
        }
    }
    // Close the inserted shaft. The far end converges to one shared tip, with
    // no terminal cap or tiny open hole when the wing exposes its underside.
    for column in 0..SECTION.len() {
        b.tri_out(
            [
                root,
                rings[0][column],
                rings[0][(column + 1) % SECTION.len()],
            ],
            root + dir,
            color,
        );
    }
}

/// Close a curved feather from authored cross sections. All sections share
/// one cyclic edge order; the final one converges to a single tip. Derive
/// the winding once from the insertion, so a hooked or notched vane cannot
/// flip individual faces halfway along its shaft. Interpolate the authored
/// pigment along each face instead of introducing bands at every sample.
pub(super) fn closed_vane_rings<const SIDES: usize>(
    b: &mut Builder,
    rings: &[[Vec3; SIDES]],
    spine: impl Fn(usize) -> Vec3,
    pigment: impl Fn(usize, usize) -> Vec3,
) {
    debug_assert!(rings.len() > 2 && SIDES >= 3);
    let root = spine(0);
    let area = (0..SIDES)
        .map(|i| (rings[0][i] - root).cross(rings[0][(i + 1) % SIDES] - root))
        .sum::<Vec3>();
    let orientation = area.dot(spine(1) - root);
    debug_assert!(orientation.is_finite() && orientation != 0.0);
    let tip = rings.last().unwrap();
    debug_assert!(tip.iter().all(|p| *p == tip[0]));
    let mut triangle = |mut points: [Vec3; 3], mut colors: [Vec3; 3]| {
        if orientation < 0.0 {
            points.swap(1, 2);
            colors.swap(1, 2);
        }
        b.tri_colors(points, colors);
    };
    for row in 0..rings.len() - 1 {
        for face in 0..SIDES {
            let next = (face + 1) % SIDES;
            let a = rings[row];
            let z = rings[row + 1];
            let ca = pigment(row, face);
            let cz = pigment(row + 1, face);
            triangle([a[face], a[next], z[next]], [ca, ca, cz]);
            triangle([a[face], z[next], z[face]], [ca, cz, cz]);
        }
    }
    // The insertion closes against the direction of travel. The common
    // tip is already closed by the last nondegenerate strip triangles.
    for face in 0..SIDES {
        triangle(
            [root, rings[0][(face + 1) % SIDES], rings[0][face]],
            [pigment(0, face); 3],
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sdf::{Sculpt, Shape::Ellipsoid};

    #[test]
    fn unstriped_vanes_keep_profile_knots_with_a_bounded_silhouette_error() {
        for width in [0.010, 0.032, 0.070] {
            let samples = vane_rows(width, false);
            let rows = samples.as_slice();
            assert!(rows.len() < FULL_STEPS + 1);
            for (knot, _) in PROFILE {
                assert!(rows.contains(&knot), "profile knot {knot}");
            }
            let tolerance = (width * 0.03).min(0.001);
            for interval in rows.windows(2) {
                let a = profile_radius(interval[0], width);
                let b = profile_radius(interval[1], width);
                for k in 0..=32 {
                    let f = k as f32 / 32.0;
                    let t = interval[0] + (interval[1] - interval[0]) * f;
                    assert!(
                        (profile_radius(t, width) - (a + (b - a) * f)).abs() <= tolerance + 1e-6
                    );
                }
            }
            let mut part = Parts::default();
            vane(
                &mut part.matte,
                Vec3::ZERO,
                Vec3::Z,
                width * 4.0,
                width,
                Vec3::X,
                Vec3::ONE,
                None,
            );
            let triangles: Vec<_> = part.matte.surface_triangles().collect();
            // Check the emitted skin, not just the sampling plan.
            for &t in rows {
                let z = width * 4.0 * t;
                let actual = triangles
                    .iter()
                    .flatten()
                    .filter(|p| (p.z - z).abs() < 1e-6)
                    .map(|p| p.x.abs())
                    .fold(0.0, f32::max);
                assert!((actual - profile_radius(t, width)).abs() < 1e-6);
            }
            assert!(triangles.len() < FULL_STEPS * 12);
            let mut edges = std::collections::BTreeMap::new();
            for triangle in triangles {
                let key = triangle.map(|p| p.to_array().map(|x| (x * 1_000_000.0).round() as i32));
                for (a, b) in [(key[0], key[1]), (key[1], key[2]), (key[2], key[0])] {
                    let (pair, sign) = if a < b { ((a, b), 1) } else { ((b, a), -1) };
                    let e = edges.entry(pair).or_insert((0, 0));
                    e.0 += 1;
                    e.1 += sign;
                }
            }
            assert!(
                edges.values().all(|e| *e == (2, 0)),
                "adaptive vane stays closed"
            );
        }
        let banded = vane_rows(0.032, true);
        for (row, &t) in banded.as_slice().iter().enumerate() {
            assert_eq!(t, row as f32 / FULL_STEPS as f32);
        }
    }

    #[test]
    fn feather_seats_follow_a_sculpted_support_from_multiple_faces() {
        let mut support = Sculpt::default();
        support.add(
            Ellipsoid(Vec3::new(0.0, 0.03, 0.0), Vec3::new(0.11, 0.14, 0.18)),
            0.0,
        );
        for outward in [Vec3::Y, Vec3::X, Vec3::NEG_X, Vec3::NEG_Z] {
            let root = root_on_support(&support, Vec3::Y * 0.03 + outward * 0.4, -outward, 0.008);
            assert!(support.distance(root) < -0.003);
            assert!(support.distance(root + outward * 0.025) > 0.0);
        }
    }
}
