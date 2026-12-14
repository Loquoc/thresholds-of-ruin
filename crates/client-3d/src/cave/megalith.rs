//! Coursed standing stones and flags clipped to the visible voxel face.
//! Layout is world-aligned so one lintel can bridge a cell or chunk boundary.
use super::{hash3, rand, Builder};
use bevy::prelude::*;

pub(super) struct Face {
    origin: Vec3,
    along: Vec3,
    up: Vec3,
    normal: Vec3,
    lower: Vec2,
    dim: Vec3,
    relief: f32,
    floor: bool,
    exposed_ends: [bool; 4],
}

impl Face {
    pub(super) fn new(
        cell: IVec3,
        direction: IVec3,
        dim: Vec3,
        relief: f32,
        ends_here: impl Fn(IVec3) -> bool,
    ) -> Self {
        let normal = direction.as_vec3();
        let floor = direction == IVec3::Y;
        let up = if floor { Vec3::NEG_Z } else { Vec3::Y };
        let along = up.cross(normal);
        let center = cell.as_vec3() + normal * 0.5;
        Self {
            origin: normal * center.dot(normal),
            along,
            up,
            normal,
            lower: Vec2::new(center.dot(along), center.dot(up)) - Vec2::splat(0.5),
            dim,
            relief,
            floor,
            exposed_ends: [-along, along, -up, up].map(|d| ends_here(d.as_ivec3())),
        }
    }

    fn world(&self, p: Vec3) -> Vec3 {
        self.origin + self.along * p.x + self.up * p.y + self.normal * p.z
    }

    // Clip a convex facet in its support plane, retaining depth at the cut.
    // Do not bevel the clip edges: adjacent owners meet on this same plane.
    fn facet(&self, out: &mut Builder, vertices: &[Vec3], color: Vec3) {
        let mut a = [Vec3::ZERO; 12];
        let mut b = a;
        let mut count = vertices.len();
        a[..count].copy_from_slice(vertices);
        for axis in 0..2 {
            for (edge, sign) in [(self.lower[axis], 1.0), (self.lower[axis] + 1.0, -1.0)] {
                let mut next = 0;
                let mut prev = a[count - 1];
                for &point in &a[..count] {
                    let dp = (prev[axis] - edge) * sign;
                    let dq = (point[axis] - edge) * sign;
                    if (dp < 0.0) != (dq < 0.0) {
                        b[next] = prev.lerp(point, dp / (dp - dq));
                        next += 1;
                    }
                    if dq >= 0.0 {
                        b[next] = point;
                        next += 1;
                    }
                    prev = point;
                }
                if next < 3 {
                    return;
                }
                count = next;
                std::mem::swap(&mut a, &mut b);
            }
        }
        let first = self.world(a[0]);
        for i in 1..count - 1 {
            out.tri_colored([first, self.world(a[i]), self.world(a[i + 1])], [color; 3]);
        }
        // At an opening the clipped end must have a return down to the bed.
        // Internal chunk and cell boundaries stay continuous.
        for side in 0..4 {
            if !self.exposed_ends[side] {
                continue;
            }
            let axis = side / 2;
            let edge = self.lower[axis] + (side % 2) as f32;
            for i in 0..count {
                let p = a[i];
                let q = a[(i + 1) % count];
                if (p[axis] - edge).abs() > 0.00001 || (q[axis] - edge).abs() > 0.00001 {
                    continue;
                }
                let foot_p = self.world(p.truncate().extend(-0.035));
                let foot_q = self.world(q.truncate().extend(-0.035));
                let p = self.world(p);
                let q = self.world(q);
                out.tri_colored([q, p, foot_p], [color * 0.70; 3]);
                out.tri_colored([q, foot_p, foot_q], [color * 0.70; 3]);
            }
        }
    }

    pub(super) fn build(&self, out: &mut Builder) {
        if self.floor {
            let first = (self.lower.y / 1.05).floor() as i32;
            for row in first - 1..=first + 2 {
                let y =
                    |r: i32| 1.05 * r as f32 + (rand(hash3(0, r, 0, 17) as u64, 0) - 0.5) * 0.29;
                self.course(out, row, y(row), y(row + 1), 1.72, false);
            }
        } else {
            let first = ((self.lower.y + 0.5) / 2.0).floor() as i32;
            for row in first - 1..=first + 1 {
                let bed = 2.0 * row as f32 - 0.5;
                self.course(out, row * 2, bed, bed + 1.25, 0.94, false);
                self.course(out, row * 2 + 1, bed + 1.25, bed + 2.0, 2.26, true);
            }
        }
    }

    fn course(&self, out: &mut Builder, row: i32, bottom: f32, top: f32, span: f32, cap: bool) {
        if bottom > self.lower.y + 1.12 || top < self.lower.y - 0.12 {
            return;
        }
        let salt = self.origin.dot(self.normal).floor() as i32;
        let offset = rand(hash3(salt, row, 0, 43) as u64, 19);
        let first = (self.lower.x / span - offset).floor() as i32;
        let boundary =
            |i| span * (i as f32 + offset + 0.40 * (rand(hash3(i, row, salt, 3) as u64, 2) - 0.5));
        for slot in first - 1..=first + 2 {
            let left = boundary(slot);
            let right = boundary(slot + 1);
            if right < self.lower.x - 0.12 || left > self.lower.x + 1.12 {
                continue;
            }
            self.stone(
                out,
                Vec2::new(left, bottom),
                Vec2::new(right, top),
                hash3(slot, row, salt, 91) as u64,
                cap,
            );
        }
    }

    fn stone(&self, out: &mut Builder, lo: Vec2, hi: Vec2, seed: u64, cap: bool) {
        let size = hi - lo;
        let r = |i| rand(seed, i);
        let base_depth = if self.floor {
            0.040 + 0.032 * r(2)
        } else if cap {
            0.23 + 0.078 * r(2)
        } else {
            0.145 + 0.133 * r(2)
        };
        let depth = base_depth * self.relief;
        let gap = if self.floor { 0.010 } else { 0.019 };
        let half = size * 0.5 - Vec2::splat(gap);
        let center = (hi + lo) * 0.5;
        // Unequal corners give each fracture a long arris and a short broken end.
        let outline = [
            Vec2::new(-0.95 + 0.26 * r(3), -1.0),
            Vec2::new(0.73 + 0.22 * r(4), -1.0),
            Vec2::new(1.0, -0.64 - 0.30 * r(5)),
            Vec2::new(1.0, 0.58 + 0.36 * r(6)),
            Vec2::new(0.64 + 0.28 * r(7), 1.0),
            Vec2::new(-0.57 - 0.37 * r(8), 1.0),
            Vec2::new(-1.0, 0.66 + 0.24 * r(9)),
            Vec2::new(-1.0, -0.65 - 0.28 * r(10)),
        ];
        let mut heel = [Vec3::ZERO; 8];
        let mut face = heel;
        let mut shoulder = heel;
        let tint = self.dim
            * (0.73 + 0.33 * r(11))
            * Vec3::new(0.93 + 0.14 * r(12), 0.98, 0.91 + 0.16 * r(14));
        for (i, p) in outline.into_iter().enumerate() {
            let bevel = if self.floor { 0.045 } else { 0.10 };
            let corner = bevel * (0.50 + 0.93 * r(20 + i as u32));
            let position = |q: Vec2| {
                let mut a = center + q;
                // A shared, shallow wave breaks the bed line without opening gaps.
                if self.floor {
                    // Lean the two ends independently. Neighbors in a course
                    // share the same rake at their joint, including across cells.
                    let rake = 0.109 * (1.17 * a.x + 1.33 * center.y).sin();
                    a.x += rake * q.y / half.y;
                    a.y += 0.065 * (1.27 * a.x + 0.61 * a.y).sin();
                } else {
                    a.y += 0.057 * (a.x * 1.79 + a.y * 0.62).sin();
                    a.x += 0.045 * (a.y * 2.10).sin();
                }
                a
            };
            heel[i] = position(p * half).extend(-0.035);
            shoulder[i] = position(p * (half - Vec2::splat(corner * 0.32)))
                .extend(depth * (0.38 + 0.30 * r(30 + i as u32)));
            face[i] = position(p * (half - Vec2::splat(corner)))
                .extend(depth * (0.79 + 0.19 * r(40 + i as u32)));
        }
        let middle = face.iter().copied().sum::<Vec3>() / 8.0
            + Vec3::new(
                (r(16) - 0.5) * half.x * 0.57,
                (r(19) - 0.5) * half.y * 0.68,
                depth * 0.11,
            );
        let split = self.floor && r(72) < 0.43;
        let chipped = self.floor && r(81) < 0.60;
        let cupped = if self.floor {
            !split && !chipped && r(91) < 0.34
        } else {
            !cap && r(17) > 0.70
        };
        let middle = if self.floor && cupped {
            middle
                + Vec3::new(
                    (r(113) - 0.5) * half.x * 0.43,
                    (r(114) - 0.5) * half.y * 0.32,
                    0.0,
                )
        } else {
            middle
        };
        let cup_depth = if self.floor {
            depth * 0.70
        } else {
            0.07 * self.relief
        };
        let mut rim = [Vec3::ZERO; 8];
        let mut groove = rim;
        let mut lip = rim;
        if cupped {
            // A pecked cup, with a partial ring worn shallow at one end.
            let radius = (0.11 + 0.095 * r(18)).min(half.min_element() * 0.54);
            let rotation = -2.03 + (r(92) - 0.5) * 0.20;
            let worn_end = (r(21) * 8.0) as usize;
            for i in 0..8 {
                // Distribute peck marks around the cup independently of the
                // slab's long edges and its four pairs of clipped corners.
                let angle = rotation + i as f32 * std::f32::consts::FRAC_PI_4;
                let radial = Vec2::new(angle.cos(), angle.sin() * 0.93)
                    * radius
                    * (0.94 + 0.12 * r(96 + i as u32));
                rim[i] = middle + radial.extend(0.0);
                let sector = (i + 8 - worn_end) % 8;
                let worn = sector == 7 || sector <= usize::from(self.floor) * 2;
                groove[i] =
                    middle + (radial * 0.81).extend(if worn { 0.0 } else { -0.47 * cup_depth });
                let lip_radius = if self.floor {
                    0.68 + 0.09 * r(104 + i as u32)
                } else {
                    0.53
                };
                lip[i] = middle + (radial * lip_radius).extend(0.0);
            }
        }
        // A split flag has two shallow shelves dropping to a shared fracture.
        // Both shelves taper into the same outer arris at the ends of the split.
        let fracture = if split {
            let start = (r(73) * 8.0) as usize % 8;
            let end = (start + 4) % 8;
            let tangent = (face[end] - face[start]).truncate().normalize_or_zero();
            let across = Vec2::new(tangent.y, -tangent.x).extend(0.0);
            let right = middle + across * (0.024 + 0.019 * r(74));
            let left = middle - across * (0.035 + 0.021 * r(75)) - Vec3::Z * depth * 0.18;
            let valley = middle - Vec3::Z * depth * 0.72;
            self.facet(out, &[face[start], right, valley], tint * 0.61);
            self.facet(out, &[right, face[end], valley], tint * 0.70);
            self.facet(out, &[face[end], left, valley], tint * 0.81);
            self.facet(out, &[left, face[start], valley], tint * 0.74);
            Some((start, right, left))
        } else {
            None
        };
        // Frost sometimes prises a flake out of one long arris of a paving slab.
        let chipped_edge = chipped.then(|| 2 * ((r(82) * 4.0) as usize % 4));
        for i in 0..8 {
            let j = (i + 1) % 8;
            self.facet(
                out,
                &[heel[i], heel[j], shoulder[j], shoulder[i]],
                tint * 0.57,
            );
            if chipped_edge == Some(i) {
                let top =
                    fracture.map_or(
                        middle,
                        |(start, right, left)| {
                            if (i + 8 - start) % 8 < 4 {
                                right
                            } else {
                                left
                            }
                        },
                    );
                let begin = 0.10 + 0.17 * r(83);
                let end = 0.66 + 0.23 * r(84);
                let a = face[i].lerp(face[j], begin);
                let b = face[i].lerp(face[j], end);
                let ridge = a.lerp(top, 0.34 + 0.18 * r(85));
                let tip = b.lerp(top, 0.15 + 0.15 * r(86));
                let down = |p: Vec3, fraction| p.truncate().extend(depth * fraction);
                let bed = down(ridge, 0.23);
                let toe = down(tip, 0.34);
                let edge_a = down(a, 0.20);
                let edge_b = down(b, 0.27);
                let bevel_a = shoulder[i].lerp(shoulder[j], begin);
                let bevel_b = shoulder[i].lerp(shoulder[j], end);
                // Continue the shallow break through the bevel to the outer edge.
                self.facet(out, &[shoulder[i], bevel_a, a, face[i]], tint * 0.85);
                self.facet(out, &[bevel_a, bevel_b, edge_b, edge_a], tint * 0.73);
                self.facet(out, &[bevel_b, shoulder[j], face[j], b], tint * 0.87);
                self.facet(out, &[bevel_a, edge_a, a], tint * 0.65);
                self.facet(out, &[bevel_b, b, edge_b], tint * 0.68);
                self.facet(out, &[face[i], a, ridge], tint);
                self.facet(out, &[face[i], ridge, top], tint);
                self.facet(out, &[ridge, tip, top], tint);
                self.facet(out, &[tip, face[j], top], tint);
                self.facet(out, &[tip, b, face[j]], tint);
                // Two low fracture planes meet beneath the intact stone lip.
                self.facet(out, &[edge_a, edge_b, toe], tint * 0.77);
                self.facet(out, &[edge_a, toe, bed], tint * 0.84);
                self.facet(out, &[a, edge_a, bed, ridge], tint * 0.69);
                self.facet(out, &[ridge, bed, toe, tip], tint * 0.60);
                self.facet(out, &[tip, toe, edge_b, b], tint * 0.73);
                continue;
            }
            self.facet(
                out,
                &[shoulder[i], shoulder[j], face[j], face[i]],
                tint * (0.78 + 0.14 * r(50 + i as u32)),
            );
            if cupped {
                self.facet(out, &[face[i], face[j], rim[j], rim[i]], tint);
                self.facet(out, &[rim[i], rim[j], groove[j], groove[i]], tint * 0.81);
                self.facet(out, &[groove[i], groove[j], lip[j], lip[i]], tint * 0.90);
                self.facet(
                    out,
                    &[lip[i], lip[j], middle - Vec3::Z * cup_depth],
                    tint * if self.floor {
                        0.74 + 0.10 * r(116 + i as u32)
                    } else {
                        0.61
                    },
                );
            } else if let Some((start, right, left)) = fracture {
                let shelf = if (i + 8 - start) % 8 < 4 { right } else { left };
                self.facet(out, &[face[i], face[j], shelf], tint);
            } else {
                self.facet(out, &[face[i], face[j], middle], tint);
            }
        }
    }
}

/// Two cell-centred cutaway fans leave a wedge between them wherever a stone
/// projects beyond their shared corner. Give each fan the short return edge
/// from the wall bed to the stone's actual cross-section at that corner.
pub(super) fn close_cut_at_slab_ends(
    edges: &mut Vec<[Vec3; 2]>,
    start: usize,
    cell: IVec3,
    d: IVec3,
) {
    let normal = d.as_vec3();
    let along = Vec3::Y.cross(normal);
    let mut returns = [None, None];
    for &p in edges[start..].iter().flatten() {
        let local = p - cell.as_vec3();
        let x = local.dot(along);
        let projection = local.dot(normal) - 0.5;
        if (x.abs() - 0.5).abs() < 0.00001 && projection > 0.001 {
            let end = &mut returns[usize::from(x > 0.0)];
            if end.is_none_or(|(depth, _)| projection > depth) {
                *end = Some((projection, p));
            }
        }
    }
    for (depth, p) in returns.into_iter().flatten() {
        edges.push([p - normal * depth, p]);
    }
}

#[cfg(test)]
mod flag_tests {
    use super::*;

    #[test]
    fn raked_flag_ends_fit_the_neighbor_on_both_sides_of_the_course() {
        let face = Face::new(IVec3::X, IVec3::Y, Vec3::ONE, 1.0, |_| false);
        let edge = |lo: f32, hi: f32, seed, z: f32| {
            let mut mesh = Builder::default();
            face.stone(
                &mut mesh,
                Vec2::new(lo, -0.48),
                Vec2::new(hi, 0.48),
                seed,
                false,
            );
            mesh.positions
                .as_chunks::<3>()
                .0
                .iter()
                .flat_map(|tri| {
                    (0..3).filter_map(move |i| {
                        let (a, b) = (tri[i], tri[(i + 1) % 3]);
                        if (a[1] - 0.465).abs() > 0.001
                            || (b[1] - 0.465).abs() > 0.001
                            || (a[2] < z) == (b[2] < z)
                        {
                            return None;
                        }
                        Some(a[0] + (b[0] - a[0]) * (z - a[2]) / (b[2] - a[2]))
                    })
                })
                .min_by(|a, b| (a - 1.0).abs().total_cmp(&(b - 1.0).abs()))
                .unwrap()
        };
        let mut ends = Vec::new();
        for z in [-0.2, 0.2] {
            let left = edge(0.18, 1.0, 17, z);
            let right = edge(1.0, 1.85, 39, z);
            assert!(
                (0.008..0.040).contains(&(right - left)),
                "open bed at {z}: {left} to {right}"
            );
            ends.push(left);
        }
        assert!(
            (ends[1] - ends[0]).abs() > 0.07,
            "square end joint: {ends:?}"
        );
    }

    #[test]
    fn intact_flags_sometimes_have_a_closed_worn_cup() {
        let face = Face::new(IVec3::ZERO, IVec3::Y, Vec3::ONE, 1.0, |_| false);
        let mut cups = 0;
        for seed in 0..128 {
            let mut mesh = Builder::default();
            face.stone(
                &mut mesh,
                Vec2::splat(-0.49),
                Vec2::splat(0.49),
                seed,
                false,
            );
            // Find a low interior point shared by all eight walls of a bowl.
            let cupped = mesh.positions.iter().any(|&p| {
                if p[0].abs().max(p[2].abs()) >= 0.22 || p[1] > 0.537 {
                    return false;
                }
                mesh.positions
                    .as_chunks::<3>()
                    .0
                    .iter()
                    .filter(|tri| {
                        tri.contains(&p) && tri.iter().filter(|q| q[1] > p[1] + 0.018).count() == 2
                    })
                    .count()
                    == 8
            });
            cups += usize::from(cupped);
        }
        assert!(
            (5..45).contains(&cups),
            "found {cups} recessed cups in 128 flags"
        );
    }

    #[test]
    fn weathered_flags_have_broad_low_flakes_inside_the_outer_bevel() {
        let face = Face::new(IVec3::ZERO, IVec3::Y, Vec3::ONE, 1.0, |_| false);
        let mut weathered = 0;
        for seed in 0..64 {
            let mut mesh = Builder::default();
            face.stone(
                &mut mesh,
                Vec2::splat(-0.49),
                Vec2::splat(0.49),
                seed,
                false,
            );
            let flake = mesh.positions.iter().any(|p| {
                let inset = p[0].abs().max(p[2].abs());
                (0.22..0.37).contains(&inset) && (0.505..0.525).contains(&p[1])
            });
            weathered += usize::from(flake);
        }
        assert!(
            (12..54).contains(&weathered),
            "found broad low spalls on {weathered}/64 flags"
        );
    }

    #[test]
    fn megalith_flags_mix_whole_slabs_with_recessed_interior_fractures() {
        let face = Face::new(IVec3::ZERO, IVec3::Y, Vec3::ONE, 1.0, |_| false);
        let mut broken = 0;
        for seed in 0..32 {
            let mut mesh = Builder::default();
            face.stone(
                &mut mesh,
                Vec2::splat(-0.49),
                Vec2::splat(0.49),
                seed,
                false,
            );
            let fracture = mesh.positions.iter().zip(&mesh.normals).any(|(p, n)| {
                p[0].abs() < 0.25 && p[2].abs() < 0.25 && p[1] > 0.5 && (0.20..0.85).contains(&n[1])
            });
            broken += usize::from(fracture);
        }
        assert!(
            (5..27).contains(&broken),
            "{broken} of 32 flags have an interior fracture"
        );
    }
}
