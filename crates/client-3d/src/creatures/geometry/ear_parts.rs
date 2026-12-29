//! A cupped pinna, with the inner pigment on its actual skin instead of
//! an independent insert. This shared profile can be fitted to differently
//! proportioned skulls without a separate shape or material algorithm.
use super::surface::pigment_edge;
use super::*;

const ROWS: usize = 8;
const COLS: usize = 8;

#[derive(Clone, Copy)]
pub(super) struct Pinna {
    pub root: Vec3,
    pub tip: Vec3,
    /// Offset of the swept centerline at its midpoint; the sewn root and tip
    /// stay fixed. A zero offset retains the straight animal-ear profile.
    pub bend: Vec3,
    pub outward: Vec3,
    pub half_width: f32,
    pub depth: f32,
    pub thickness: f32,
    /// Additional convex back depth for a fleshy pinna. Zero retains the
    /// thinner sheet used by smaller ears; positive depth tapers the rim
    /// and tip while the back rounds into the skull.
    pub back_fullness: f32,
}

impl Pinna {
    fn basis(self) -> (Vec3, Vec3) {
        let axis = (self.tip - self.root).normalize_or(Vec3::Y);
        let across = axis.cross(self.outward).normalize_or(Vec3::X);
        (across, across.cross(axis).normalize_or(self.outward))
    }

    fn point(self, t: f32, u: f32, front: bool) -> Vec3 {
        let (across, outward) = self.basis();
        // A broad, rounded lower lobe narrows to a small rounded tip.
        let envelope = (1.0 - t).powf(0.55) * (0.45 + 0.85 * (PI * t).sin());
        let width = 0.002 + (self.half_width - 0.002) * envelope;
        let depth = self.depth * (PI * t).sin().max(0.0).powf(0.7) * (1.0 - u * u);
        let side = if self.back_fullness > 0.0 {
            // Thickness follows the same tapered envelope as the rim.
            // A rounded back supports the cupped front without giving the
            // ear a blunt slab edge or another intersecting shell.
            let across_round = (1.0 - u * u).max(0.0).sqrt();
            let thickness = 0.003 + (self.thickness - 0.003) * envelope
                * (0.25 + 0.75 * across_round);
            if front {
                0.5 * thickness
            } else {
                -0.5 * thickness - self.back_fullness * envelope * across_round
            }
        } else if front {
            0.5 * self.thickness
        } else {
            -0.5 * self.thickness
        };
        let center = self.root.lerp(self.tip, t);
        let center = if self.bend == Vec3::ZERO {
            center
        } else {
            center + self.bend * (4.0 * t * (1.0 - t))
        };
        center + across * (width * u) + outward * (side - depth)
    }

    fn normal(self, t: f32, u: f32, front: bool) -> Vec3 {
        let delta = 0.001;
        let tangent =
            self.point((t + delta).min(1.0), u, front) - self.point((t - delta).max(0.0), u, front);
        let lateral = self.point(t, (u + delta).min(1.0), front)
            - self.point(t, (u - delta).max(-1.0), front);
        let normal = lateral.cross(tangent).normalize_or(self.basis().1);
        if front {
            normal
        } else {
            -normal
        }
    }

    fn color(self, t: f32, u: f32, front: bool, outer: Vec3, inner: Vec3) -> Vec3 {
        if !front {
            return outer * (0.86 + 0.14 * t);
        }
        let interior = pigment_edge(1.0 - u.abs(), 0.18, 0.095)
            * pigment_edge(t, 0.10, 0.07)
            * pigment_edge(1.0 - t, 0.065, 0.035);
        outer.lerp(inner * (0.77 + 0.23 * t), interior)
    }

    /// A front-facing piercing at a sampled lower rim of the full pinna.
    /// Its position follows the same swept skin profile, including an
    /// alternate under-hat bend. Both coordinates land on emitted grid nodes.
    pub(super) fn lower_lobe(self) -> EarAttachment {
        let (across, _) = self.basis();
        // Mirror the lower side of the rim, not the numerical column.
        let u = -0.75 * across.y.signum();
        EarAttachment {
            surface: self.point(0.375, u, true),
            outward: Vec3::Z,
            hoop_axis: Vec3::Z,
            hoop_standoff: 0.35,
        }
    }

    pub(super) fn emit(self, b: &mut Builder, outer: Vec3, inner: Vec3) {
        self.emit_grid(b, outer, inner, ROWS, COLS);
    }

    /// Smaller exposed ears use the same supported skin at a lower sampling
    /// density, retaining its cup and closed rim without hidden inserts.
    pub(super) fn emit_compact(self, b: &mut Builder, outer: Vec3, inner: Vec3) {
        self.emit_grid(b, outer, inner, 6, 6);
    }

    fn emit_grid(self, b: &mut Builder, outer: Vec3, inner: Vec3, rows: usize, cols: usize) {
        debug_assert!(self.root.is_finite() && self.tip.is_finite());
        debug_assert!(
            self.half_width > 0.002
                && self.thickness > 0.0
                && self.depth >= 0.0
                && self.back_fullness >= 0.0
        );
        let sample = |row: usize, col: usize, front| {
            (
                row as f32 / rows as f32,
                2.0 * col as f32 / cols as f32 - 1.0,
                front,
            )
        };
        for front in [true, false] {
            for row in 0..rows {
                for col in 0..cols {
                    let q = [
                        sample(row, col, front),
                        sample(row, col + 1, front),
                        sample(row + 1, col + 1, front),
                        sample(row + 1, col, front),
                    ];
                    let triangles = if front {
                        [[0, 1, 2], [0, 2, 3]]
                    } else {
                        [[0, 2, 1], [0, 3, 2]]
                    };
                    for tri in triangles {
                        let nodes = tri.map(|i| q[i]);
                        b.tri_smooth(
                            nodes.map(|(t, u, f)| self.point(t, u, f)),
                            nodes.map(|(t, u, f)| self.normal(t, u, f)),
                            nodes.map(|(t, u, f)| self.color(t, u, f, outer, inner)),
                        );
                    }
                }
            }
        }
        // Close the single shell around its perimeter. Interior pigment and
        // rim share the same vertices; no coincident ear-insert surfaces.
        let boundary: Vec<_> = (0..=cols)
            .map(|col| (0, col))
            .chain((1..=rows).map(|row| (row, cols)))
            .chain((0..cols).rev().map(|col| (rows, col)))
            .chain((1..rows).rev().map(|row| (row, 0)))
            .collect();
        for k in 0..boundary.len() {
            let (r1, c1) = boundary[k];
            let (r2, c2) = boundary[(k + 1) % boundary.len()];
            let (t1, u1, _) = sample(r1, c1, true);
            let (t2, u2, _) = sample(r2, c2, true);
            let [a, b1, c, d] = [
                self.point(t1, u1, true),
                self.point(t1, u1, false),
                self.point(t2, u2, false),
                self.point(t2, u2, true),
            ];
            b.tri([a, b1, c], outer * 0.92);
            b.tri([a, c, d], outer * 0.92);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy::mesh::VertexAttributeValues;
    use std::collections::BTreeMap;

    fn example(side: f32, height: f32, width: f32) -> Pinna {
        let root = Vec3::new(side * 0.05, 0.09, -0.01);
        Pinna {
            root,
            tip: root + Vec3::new(side * 0.07, height, -0.03),
            bend: Vec3::ZERO,
            outward: Vec3::Z,
            half_width: width,
            depth: width * 0.35,
            thickness: 0.007,
            back_fullness: 0.0,
        }
    }

    #[test]
    fn fleshy_pinna_rounds_its_back_and_tapers_the_tip() {
        let sheet = example(1.0, 0.14, 0.04);
        let fleshy = Pinna {
            thickness: 0.024,
            back_fullness: 0.040,
            ..sheet
        };
        let outward = fleshy.basis().1;
        let thickness = |t, u| {
            (fleshy.point(t, u, true) - fleshy.point(t, u, false)).dot(outward)
        };
        assert!(thickness(0.35, 0.0) > 0.050);
        assert!(thickness(0.35, 1.0) < 0.010);
        assert!((thickness(1.0, 0.0) - 0.003).abs() < 1e-6);
        assert!(thickness(0.86, 0.0) < thickness(0.35, 0.0));
        for t in [0.0, 0.25, 0.5, 0.75, 1.0] {
            for u in [-1.0, 0.0, 1.0] {
                assert!(thickness(t, u) > 0.0);
            }
        }
    }

    #[test]
    fn cup_and_pigment_share_a_mirrored_closed_surface() {
        let fur = Vec3::new(0.62, 0.29, 0.14);
        let lining = Vec3::new(0.94, 0.52, 0.41);
        for (height, width, bend) in [
            (0.20, 0.068, Vec3::ZERO),
            (0.14, 0.036, Vec3::ZERO),
            (0.14, 0.036, Vec3::new(0.004, -0.010, 0.012)),
        ] {
            let straight = example(1.0, height, width);
            let right = Pinna { bend, ..straight };
            let left = Pinna {
                bend: bend * Vec3::new(-1.0, 1.0, 1.0),
                ..example(-1.0, height, width)
            };
            for t in [0.0, 1.0] {
                for u in [-1.0, 0.0, 1.0] {
                    assert_eq!(right.point(t, u, true), straight.point(t, u, true));
                }
            }
            assert!(
                (right.point(0.5, 0.0, true) - straight.point(0.5, 0.0, true)).distance(bend)
                    < 1e-6
            );
            for front in [false, true] {
                for row in 0..=ROWS {
                    for col in 0..=COLS {
                        let t = row as f32 / ROWS as f32;
                        let u = 2.0 * col as f32 / COLS as f32 - 1.0;
                        let a = right.point(t, u, front);
                        let b = left.point(t, -u, front);
                        assert!((a * Vec3::new(-1.0, 1.0, 1.0)).distance(b) < 1e-5);
                    }
                }
            }
            let outward = right.basis().1;
            let center = right.point(0.5, 0.0, true);
            let rim = right.point(0.5, 1.0, true);
            assert!(
                (rim - center).dot(outward) > width * 0.3,
                "real concave cup"
            );
            assert_eq!(right.color(0.5, 1.0, true, fur, lining), fur);
            assert!(right.color(0.5, 0.0, true, fur, lining).distance(fur) > 0.2);
            for (pinna, compact) in [right, left]
                .into_iter()
                .flat_map(|pinna| [false, true].map(|compact| (pinna, compact)))
            {
                let mut parts = Parts::default();
                if compact {
                    pinna.emit_compact(&mut parts.matte, fur, lining);
                    assert_eq!(parts.matte.surface_triangles().count(), 192);
                } else {
                    pinna.emit(&mut parts.matte, fur, lining);
                    assert_eq!(parts.matte.surface_triangles().count(), 320);
                }
                let mut meshes = Assets::<Mesh>::default();
                let mut materials = Assets::<StandardMaterial>::default();
                let model = parts.finish(
                    &mut meshes,
                    &crate::props::PropMaterials::new(&mut materials),
                );
                assert_eq!(model.parts.len(), 1);
                let mesh = meshes.get(&model.parts[0].mesh).unwrap();
                let Some(VertexAttributeValues::Float32x3(points)) =
                    mesh.attribute(Mesh::ATTRIBUTE_POSITION)
                else {
                    panic!("pinna positions")
                };
                let indices: Vec<_> = mesh.indices().unwrap().iter().collect();
                let key = |v: [f32; 3]| v.map(|x| (x * 1_000_000.0).round() as i32);
                let mut edges = BTreeMap::new();
                let mut volume = 0.0;
                for t in indices.as_chunks::<3>().0 {
                    let p = t.map(|i| Vec3::from(points[i]));
                    volume += p[0].dot(p[1].cross(p[2])) / 6.0;
                    let [a, b, c] = t.map(|i| key(points[i]));
                    for (a, b) in [(a, b), (b, c), (c, a)] {
                        let (pair, sign) = if a < b { ((a, b), 1) } else { ((b, a), -1) };
                        let v = edges.entry(pair).or_insert((0, 0));
                        v.0 += 1;
                        v.1 += sign;
                    }
                }
                assert!(volume > 0.0, "positive closed thickness");
                assert!(edges.values().all(|v| *v == (2, 0)), "one closed shell");
            }
        }
    }
}
