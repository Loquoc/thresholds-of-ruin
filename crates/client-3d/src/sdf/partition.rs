//! Split painted surface triangles at a binary coverage boundary. Positions
//! remain on the original triangle; the two sides share geometric cut points
//! but sample pigments just inside their own region.
use bevy::prelude::*;

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Vertex {
    pub position: Vec3,
    pub normal: Vec3,
    pub shade: f32,
    pub sample: Vec3,
}
impl Vertex {
    fn between(self, other: Self, t: f32) -> Self {
        let position = self.position.lerp(other.position, t);
        Self {
            position,
            sample: position,
            normal: self.normal.lerp(other.normal, t).normalize_or(self.normal),
            shade: self.shade + (other.shade - self.shade) * t,
        }
    }
}

pub(super) fn split(
    tri: [Vertex; 3],
    labels: [bool; 3],
    region: &dyn Fn(Vec3) -> bool,
    keep: Option<bool>,
) -> Option<Vec<[Vertex; 3]>> {
    // Probe all seven positions to catch boundaries that turn inside a face.
    // Most faces are uniform and need no interpolated normals or shades.
    let points: [Vec3; 3] =
        std::array::from_fn(|i| tri[i].position.lerp(tri[(i + 1) % 3].position, 0.5));
    let mid_labels = points.map(region);
    let center_label = region(points[0].lerp(tri[2].position, 1.0 / 3.0));
    if labels == [center_label; 3] && mid_labels == labels {
        return None;
    }

    let mid: [Vertex; 3] = std::array::from_fn(|i| tri[i].between(tri[(i + 1) % 3], 0.5));
    let center = mid[0].between(tri[2], 1.0 / 3.0);
    let mut result = Vec::with_capacity(12);
    for i in 0..3 {
        let j = (i + 1) % 3;
        clip(
            [tri[i], mid[i], center],
            [labels[i], mid_labels[i], center_label],
            region,
            keep,
            &mut result,
        );
        clip(
            [mid[i], tri[j], center],
            [mid_labels[i], labels[j], center_label],
            region,
            keep,
            &mut result,
        );
    }
    Some(result)
}

// Keep the original edge direction throughout bisection. Reversing the
// interpolation can round a sample onto the other side of a narrow seam.
fn crossing(a: Vertex, b: Vertex, start: bool, region: &dyn Fn(Vec3) -> bool) -> [Vertex; 2] {
    let (mut lo, mut hi) = (0.0, 1.0);
    for _ in 0..20 {
        let t = (lo + hi) * 0.5;
        if region(a.position.lerp(b.position, t)) == start {
            lo = t;
        } else {
            hi = t;
        }
    }
    let cut = a.between(b, (lo + hi) * 0.5);
    [false, true].map(|side| Vertex {
        sample: a
            .position
            .lerp(b.position, if start == side { lo } else { hi }),
        ..cut
    })
}

fn clip(
    tri: [Vertex; 3],
    labels: [bool; 3],
    region: &dyn Fn(Vec3) -> bool,
    keep: Option<bool>,
    output: &mut Vec<[Vertex; 3]>,
) {
    if labels == [labels[0]; 3] {
        if keep.is_none_or(|side| side == labels[0]) {
            output.push(tri);
        }
        return;
    }
    let cuts: [_; 3] = std::array::from_fn(|i| {
        let j = (i + 1) % 3;
        (labels[i] != labels[j]).then(|| crossing(tri[i], tri[j], labels[i], region))
    });
    for side in [false, true] {
        if keep.is_some_and(|wanted| wanted != side) {
            continue;
        }
        // Each side contains one or two original corners and two cuts.
        let mut polygon = [tri[0]; 4];
        let mut len = 0;
        for i in 0..3 {
            if labels[i] == side {
                polygon[len] = tri[i];
                len += 1;
            }
            if let Some(pair) = cuts[i] {
                polygon[len] = pair[usize::from(side)];
                len += 1;
            }
        }
        for i in 1..len - 1 {
            let face = [polygon[0], polygon[i], polygon[i + 1]];
            if (face[1].position - face[0].position)
                .cross(face[2].position - face[0].position)
                .length_squared()
                > 1e-20
            {
                output.push(face);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn split_both(region: &dyn Fn(Vec3) -> bool) -> Option<Vec<[Vertex; 3]>> {
        let tri = triangle();
        split(tri, tri.map(|v| region(v.position)), region, None)
    }

    #[test]
    fn keeping_one_side_preserves_order_and_both_pigment_samples() {
        let tri = triangle();
        let region = |p: Vec3| p.x + 0.3 * p.y < 0.43;
        let labels = tri.map(|v| region(v.position));
        let all = split_both(&region).unwrap();
        for keep in [false, true] {
            let expected: Vec<_> = all
                .iter()
                .copied()
                .filter(|f| region(f[0].sample) == keep)
                .collect();
            let actual = split(tri, labels, &region, Some(keep)).unwrap();
            assert_eq!(actual, expected);
        }
    }

    fn triangle() -> [Vertex; 3] {
        [Vec3::ZERO, Vec3::X, Vec3::Y].map(|position| Vertex {
            position,
            sample: position,
            normal: Vec3::Z,
            shade: 0.8,
        })
    }
    #[test]
    fn each_crossing_is_located_once_for_both_pigments() {
        // Only the center lies inside, so every one of the six subtriangles
        // has two crossing edges. Each directed crossing takes 20 probes.
        let calls = std::cell::Cell::new(0);
        let region = |p: Vec3| {
            calls.set(calls.get() + 1);
            p.distance(Vec3::new(1.0 / 3.0, 1.0 / 3.0, 0.0)) < 0.1
        };
        let faces = split_both(&region).unwrap();
        assert_eq!(faces.len(), 18);
        assert!(
            calls.get() <= 7 + 6 * 2 * 20,
            "{} coverage probes",
            calls.get()
        );
    }

    #[test]
    fn coverage_split_preserves_area_winding_normals_and_region_pigments() {
        let region = |p: Vec3| p.x + p.y * 0.3 < 0.43;
        let faces = split_both(&region).unwrap();
        let mut area = 0.0;
        for face in faces {
            let normal =
                (face[1].position - face[0].position).cross(face[2].position - face[0].position);
            assert!(normal.z > 0.0);
            area += normal.length() * 0.5;
            let label = region(face[0].sample);
            for v in face {
                assert_eq!(region(v.sample), label);
                assert!((v.normal.length() - 1.0).abs() < 1e-6);
                assert!((v.shade - 0.8).abs() < 1e-6);
                assert!((v.position - v.sample).length() < 2e-6);
            }
        }
        assert!(
            (area - 0.5).abs() < 1e-6,
            "no missing or overlapping surface"
        );
        assert!(split_both(&|_| true).is_none());
    }
    #[test]
    fn coverage_split_detects_a_region_inside_matching_corners() {
        let region = |p: Vec3| p.distance(Vec3::new(1.0 / 3.0, 1.0 / 3.0, 0.0)) < 0.2;
        let faces = split_both(&region).unwrap();
        assert!(faces.iter().any(|f| region(f[0].sample)));
        assert!(faces.iter().any(|f| !region(f[0].sample)));
    }
}
