//! Continuous underfur and staggered closed locks for body coats, caps and cuffs.
use super::super::outfit::Fringe;
use super::*;

fn variation(index: usize) -> f32 {
    ((index as f32 * 2.399_963).sin() * 0.5 + 0.5).clamp(0.0, 1.0)
}

/// Two closed cross-sections and a pointed tip. Frames follow the surface,
/// rather than choosing thickness from a fixed world axis.
struct Lock {
    path: [Vec3; 3],
    normal: Vec3,
    widths: Vec2,
    depth: f32,
    sides: usize,
    colors: [Vec3; 2],
}
/// Trim can keep its deliberately crisp edge. Body locks blend from
/// root to tip with a shared normal field and no additional triangles.
#[derive(Clone, Copy)]
enum LockShading {
    Faceted,
    Combed { center: Vec3, radii: Vec3 },
}

impl Lock {
    const LOW: usize = 1;
    const MID: usize = 9;
    const TIP: usize = 17;

    fn emit(&self, b: &mut Builder) {
        self.emit_shaped(b, |point| point, LockShading::Faceted);
    }

    /// The same closed topology feeds both shading modes. Shape the unique
    /// corners once (including the shoulder sweep), rather than per face.
    fn vertices(&self, shape: impl Fn(Vec3) -> Vec3) -> [Vec3; 18] {
        let direction = (self.path[2] - self.path[0]).normalize();
        let across = direction.cross(self.normal).normalize();
        let normal = across.cross(direction);
        let ring = |at: Vec3, width: f32, i: usize| {
            let angle = i as f32 * TAU / self.sides as f32;
            at + across * angle.cos() * width + normal * angle.sin() * width * self.depth
        };
        let [root, middle, tip] = self.path;
        let mut vertices = [Vec3::ZERO; 18];
        vertices[0] = shape(root);
        vertices[Self::TIP] = shape(tip);
        for i in 0..self.sides {
            vertices[Self::LOW + i] = shape(ring(root, self.widths.x, i));
            vertices[Self::MID + i] = shape(ring(middle, self.widths.y, i));
        }
        vertices
    }

    fn faces(&self) -> impl Iterator<Item = ([usize; 3], bool)> + '_ {
        (0..self.sides).flat_map(|i| {
            let next = (i + 1) % self.sides;
            let (low, low_next) = (Self::LOW + i, Self::LOW + next);
            let (middle, middle_next) = (Self::MID + i, Self::MID + next);
            [
                ([0, low, low_next], false),
                ([low, middle_next, low_next], false),
                ([low, middle, middle_next], false),
                ([middle, Self::TIP, middle_next], true),
            ]
        })
    }

    fn emit_shaped(&self, b: &mut Builder, shape: impl Fn(Vec3) -> Vec3, shading: LockShading) {
        let vertices = self.vertices(&shape);
        let points = |face: [usize; 3]| face.map(|i| vertices[i]);
        match shading {
            LockShading::Faceted => {
                for (face, tip) in self.faces() {
                    b.tri(points(face), self.colors[usize::from(tip)]);
                }
            }
            LockShading::Combed { center, radii } => {
                // Fur shares the lighting of its supporting surface. Pure
                // geometric normals emphasize the bevel of each flattened
                // lock like a shingle; bias toward the curved canopy while
                // retaining a little local relief.
                let epsilon = (self.widths.y * 0.02).max(0.0001);
                let support = self.path.map(|at| {
                    let n = ((at - center) / (radii * radii)).normalize_or(self.normal);
                    let u = n.any_orthonormal_vector();
                    let v = n.cross(u);
                    let root = shape(at);
                    let du = shape(at + u * epsilon) - root;
                    let dv = shape(at + v * epsilon) - root;
                    du.cross(dv).normalize_or(n)
                });
                // Area-weighted normals on the actual shaped vertices give
                // consistent local relief across shared faces, without more
                // triangles or per-lock heap allocations.
                let mut normals = [Vec3::ZERO; 18];
                for (face, _) in self.faces() {
                    let [p, q, r] = points(face);
                    let n = (q - p).cross(r - p);
                    for i in face {
                        normals[i] += n;
                    }
                }
                let station = |i| match i {
                    Self::TIP => 2,
                    Self::MID..Self::TIP => 1,
                    _ => 0,
                };
                let normals: [Vec3; 18] = std::array::from_fn(|i| {
                    let n = support[station(i)];
                    n.lerp(normals[i].normalize_or(n), 0.18).normalize_or(n)
                });
                let pigment = |i| match i {
                    Self::TIP => self.colors[1],
                    Self::MID..Self::TIP => self.colors[0].lerp(self.colors[1], 0.5),
                    _ => self.colors[0],
                };
                for (face, _) in self.faces() {
                    let [p, q, r] = points(face);
                    if (q - p).cross(r - p).length_squared() == 0.0 {
                        continue;
                    }
                    b.tri_smooth([p, q, r], face.map(|i| normals[i]), face.map(pigment));
                }
            }
        }
    }
}

/// Existing trim locks retain their original frame and silhouette.
fn lock(b: &mut Builder, root: Vec3, direction: Vec3, size: Vec2, colors: [Vec3; 2]) {
    let direction = direction.normalize_or(Vec3::NEG_Y);
    let across = direction.cross(Vec3::Y).normalize_or(Vec3::X);
    let normal = across.cross(direction).normalize();
    Lock {
        path: [
            root,
            root + direction * size.x * 0.42 + normal * size.y * 0.35,
            root + direction * size.x,
        ],
        normal,
        widths: Vec2::new(size.y, size.y * 0.8),
        depth: 0.45,
        sides: 5,
        colors,
    }
    .emit(b);
}

/// A continuous undercoat with overlapping, combed surface locks. Dimensions
/// belong to the body recipe; density follows lock length, with bounded counts.
/// This component can cover a torso, limb or other ellipsoidal body mass.
#[derive(Clone, Copy)]
pub(super) struct Coat {
    pub center: Vec3,
    pub radii: Vec3,
    pub length: f32,
    pub flow: Vec3,
    pub color: Vec3,
    pub seed: u64,
}
impl Coat {
    /// Joint-local limbs hang along -Y. Resolve their coat from the actual
    /// attachment reach, with a small overlap beyond each end for bent poses.
    pub(super) fn hanging_limb(
        reach: f32,
        girth: Vec2,
        length: f32,
        color: Vec3,
        seed: u64,
    ) -> Self {
        Self {
            center: Vec3::NEG_Y * (reach * 0.5),
            radii: Vec3::new(girth.x, reach * 0.58, girth.y),
            length,
            flow: Vec3::NEG_Y,
            color,
            seed,
        }
    }
    fn locks(&self) -> impl Iterator<Item = Lock> + '_ {
        let rows = (self.radii.y * 2.0 / (self.length * 0.85))
            .ceil()
            .clamp(2.0, 16.0) as u32;
        let girth = TAU * ((self.radii.x.powi(2) + self.radii.z.powi(2)) * 0.5).sqrt();
        (0..rows).flat_map(move |row| {
            let latitude = (row as f32 + 0.5) * PI / rows as f32;
            let count = (girth * latitude.sin() / (self.length * 0.62))
                .ceil()
                .clamp(4.0, 48.0) as u32;
            (0..count).map(move |column| {
                let noise = rand(self.seed, row * 64 + column);
                let latitude = latitude
                    + (rand(self.seed, row * 64 + column + 2048) - 0.5) * PI / rows as f32 * 0.6;
                let angle = (column as f32 + row as f32 * 0.43 + noise * 0.24) * TAU / count as f32;
                let unit = Vec3::new(
                    latitude.sin() * angle.cos(),
                    latitude.cos(),
                    latitude.sin() * angle.sin(),
                );
                let normal = (unit / self.radii).normalize();
                let tangent = (self.flow - normal * self.flow.dot(normal))
                    .normalize_or(normal.any_orthonormal_vector());
                let length = self.length * (0.88 + noise * 0.24);
                // Project the crest and tip back to the body. Fur follows its
                // curve instead of forming straight spikes at each latitude.
                let at = |distance: f32, lift: f32| {
                    let destination = (unit + tangent * distance / self.radii).normalize();
                    let destination_normal = (destination / self.radii).normalize();
                    self.center + destination * self.radii + destination_normal * lift
                };
                let width = length * (0.30 + noise * 0.06);
                let loft = (width * 0.45).min(self.radii.min_element() * 0.09);
                Lock {
                    path: [
                        self.center + unit * self.radii * 0.94,
                        at(length * 0.43, loft * 0.35),
                        at(length, loft),
                    ],
                    normal,
                    widths: Vec2::new(width * 0.58, width),
                    depth: (loft * 0.6 / width).min(0.22),
                    sides: 8,
                    colors: [
                        self.color * (0.84 + noise * 0.12),
                        self.color * (0.96 + noise * 0.06),
                    ],
                }
            })
        })
    }

    pub(super) fn emit(self, p: &mut Parts) {
        self.emit_shaped(p, |point| point);
    }

    // Reshape the backing and every lock together. The upper back broadens
    // into the neck rather than adding a separate collar across the chest.
    pub(super) fn emit_shoulder_sweep(self, p: &mut Parts) {
        self.emit_shaped(p, |point| {
            let local = point - self.center;
            let t = ((local.y / self.radii.y - 0.04) / 0.65).clamp(0.0, 1.0);
            let sweep = t * t * (3.0 - 2.0 * t);
            let depth = if local.z < 0.0 { 0.28 } else { -0.12 };
            self.center
                + Vec3::new(
                    local.x * (1.0 + sweep * 0.34),
                    local.y,
                    local.z * (1.0 + sweep * depth) - sweep * self.radii.z * 0.20,
                )
        });
    }

    fn emit_shaped(self, p: &mut Parts, shape: impl Fn(Vec3) -> Vec3) {
        assert!(
            self.radii.is_finite()
                && self.radii.min_element() > 0.0
                && self.center.is_finite()
                && self.length.is_finite()
                && self.length > 0.0
                && self.flow.is_finite()
                && self.flow.length_squared() > 0.0,
            "fur coat needs finite dimensions and a nonzero comb direction"
        );
        // The denser undercoat keeps embedded roots inside the faceted surface.
        // Restore the caller's resolution: neighboring pieces own their detail.
        let resolution = p.matte.res;
        p.matte.res = (12, 24);
        p.matte
            .blob_shaped(self.center, self.radii, self.seed, 0.0, &shape, &|_, _| {
                self.color * 0.88
            });
        p.matte.res = resolution;
        for lock in self.locks() {
            lock.emit_shaped(
                &mut p.matte,
                &shape,
                LockShading::Combed {
                    center: self.center,
                    radii: self.radii,
                },
            );
        }
    }
}

pub(super) fn rim(p: &mut Parts, fringe: Fringe, center: Vec3, radii: Vec2, scale: f32) {
    rim_profile(p, fringe, center, radii, scale, &|y, angle, padding| {
        Vec3::new(
            angle.sin() * (radii.x + padding),
            y,
            angle.cos() * (radii.y + padding),
        )
    });
}

/// Authored elliptical rims and fitted boot rims share the same fur recipe.
pub(super) fn rim_profile(
    p: &mut Parts,
    fringe: Fringe,
    center: Vec3,
    radii: Vec2,
    scale: f32,
    profile: &dyn Fn(f32, f32, f32) -> Vec3,
) -> usize {
    // Dense underfur hides the roots without filling a cuff's opening.
    let path: Vec<_> = (0..=48)
        .map(|i| {
            let a = i as f32 * TAU / 48.0;
            center + profile(-0.012 * scale, a, 0.0)
        })
        .collect();
    tube(
        &mut p.matte,
        &path,
        &vec![(0.008 * scale, 0.012 * scale); path.len()],
        fringe.color * 0.9,
    );
    let undercoat_end = p.matte.surface_triangles().count();
    for row in 0..4 {
        for k in 0..64 {
            let sample = row * 64 + k;
            let noise = variation(sample);
            let angle = (k as f32 + row as f32 * 0.37 + noise * 0.28) * TAU / 64.0;
            let out = Vec3::new(angle.sin(), 0.0, angle.cos());
            let tangent = Vec3::new(out.z, 0.0, -out.x);
            let root = center
                + profile(
                    -(row as f32 * 0.018 + noise * 0.009) * scale,
                    angle,
                    0.006 * scale,
                );
            let length = fringe.length * scale * (0.34 + noise * 0.48);
            let width = radii.min_element() * (0.048 + noise * 0.024);
            lock(
                &mut p.matte,
                root,
                out * 0.32 - Vec3::Y + tangent * (noise - 0.5) * 0.45,
                Vec2::new(length, width),
                [
                    fringe.color * (0.82 + noise * 0.18),
                    fringe.color.lerp(fringe.accent, 0.16 + noise * 0.24),
                ],
            );
        }
    }
    undercoat_end
}

pub(super) fn cap(p: &mut Parts, fringe: Fringe, center: Vec3, radii: Vec2, scale: f32) {
    let height = 0.035 * scale;
    p.matte.blob(
        center,
        Vec3::new(radii.x, height, radii.y),
        71,
        0.0,
        fringe.color * 0.88,
    );
    // Tufts grow from the dome and comb outward into the hanging edge.
    for row in 0..5 {
        let radial = (row as f32 + 0.2) / 5.0;
        let count = 8 + row * 12;
        for k in 0..count {
            let noise = variation(row * 61 + k);
            let a = (k as f32 + row as f32 * 0.43) * TAU / count as f32;
            let out = Vec3::new(a.sin(), 0.0, a.cos());
            let root = center
                + Vec3::new(
                    out.x * radii.x * radial,
                    height * (1.0 - radial * radial).sqrt(),
                    out.z * radii.y * radial,
                );
            lock(
                &mut p.matte,
                root,
                out - Vec3::Y * (0.15 + radial * 0.35),
                Vec2::new(
                    (0.025 + noise * 0.025) * scale,
                    (0.004 + noise * 0.003) * scale,
                ),
                [
                    fringe.color * (0.85 + noise * 0.15),
                    fringe.color.lerp(fringe.accent, 0.20 + noise * 0.25),
                ],
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn body_coat_shades_join_continuously_at_each_lock_ring() {
        use bevy::mesh::VertexAttributeValues;
        let coat = Coat {
            center: Vec3::new(0.4, -0.2, 0.7),
            radii: Vec3::new(0.24, 0.30, 0.19),
            length: 0.1,
            flow: Vec3::NEG_Y,
            color: Vec3::new(0.88, 0.92, 0.96),
            seed: 17,
        };
        let lock = coat.locks().next().unwrap();
        let mut witness = Parts::default();
        lock.emit(&mut witness.matte);
        // The upper ring is shared by the lock's body and taper triangles.
        let point = witness.matte.surface_triangles().nth(2).unwrap()[1];
        let mut parts = Parts::creature(None);
        coat.emit(&mut parts);
        let mut meshes = Assets::<Mesh>::default();
        let mut materials = Assets::<StandardMaterial>::default();
        let model = parts.finish(
            &mut meshes,
            &crate::props::PropMaterials::new(&mut materials),
        );
        let mut corners = Vec::new();
        for part in &model.parts {
            let mesh = meshes.get(&part.mesh).unwrap();
            let VertexAttributeValues::Float32x3(positions) =
                mesh.attribute(Mesh::ATTRIBUTE_POSITION).unwrap()
            else {
                panic!("positions")
            };
            let VertexAttributeValues::Float32x3(normals) =
                mesh.attribute(Mesh::ATTRIBUTE_NORMAL).unwrap()
            else {
                panic!("normals")
            };
            let VertexAttributeValues::Float32x4(colors) =
                mesh.attribute(Mesh::ATTRIBUTE_COLOR).unwrap()
            else {
                panic!("colors")
            };
            for ((p, n), color) in positions.iter().zip(normals).zip(colors) {
                if Vec3::from(*p).distance(point) < 1e-6 {
                    corners.push((Vec3::from(*n), *color));
                }
            }
        }
        assert!(!corners.is_empty(), "the emitted lock ring must be present");
        let (normal, color) = corners[0];
        let canopy = ((point - coat.center) / (coat.radii * coat.radii)).normalize();
        assert!(
            normal.dot(canopy) > 0.8,
            "body lock shades like a separate hard plate"
        );
        for (other, pigment) in corners {
            assert_eq!(
                pigment, color,
                "a ring vertex changes pigment across a face boundary"
            );
            assert!(
                normal.dot(other) > 0.99,
                "a ring vertex changes illumination across a face boundary"
            );
        }
    }

    #[test]
    fn combed_lock_shading_preserves_exact_closed_geometry() {
        let coat = Coat {
            center: Vec3::new(0.4, -0.2, 0.7),
            radii: Vec3::new(0.24, 0.30, 0.19),
            length: 0.1,
            flow: Vec3::NEG_Y,
            color: Vec3::ONE,
            seed: 17,
        };
        for lock in coat.locks().take(12) {
            // A nonuniform surface sweep must still preserve triangle order.
            let shape = |p: Vec3| p * Vec3::new(1.17, 1.0, 0.86) + Vec3::Z * p.y * 0.08;
            let mut flat = Parts::default();
            lock.emit_shaped(&mut flat.matte, shape, LockShading::Faceted);
            let mut soft = Parts::default();
            lock.emit_shaped(
                &mut soft.matte,
                shape,
                LockShading::Combed {
                    center: coat.center,
                    radii: coat.radii,
                },
            );
            assert!(flat
                .matte
                .surface_triangles()
                .eq(soft.matte.surface_triangles()));
            assert!(!flat.matte.same_pigments(&soft.matte));
            assert_closed(soft);
        }
    }

    #[test]
    fn surface_coats_embed_roots_and_comb_tips_over_every_side() {
        for radii in [
            Vec3::new(0.3, 0.34, 0.24),
            Vec3::new(0.1, 0.16, 0.1),
            Vec3::new(0.06, 0.2, 0.08),
        ] {
            for flow in [
                Vec3::X,
                Vec3::Y,
                Vec3::Z,
                Vec3::NEG_X,
                Vec3::NEG_Y,
                Vec3::NEG_Z,
            ] {
                let coat = Coat {
                    center: Vec3::new(0.4, -0.2, 0.7),
                    radii,
                    length: 0.1,
                    flow,
                    color: Vec3::ONE,
                    seed: 17,
                };
                let locks: Vec<_> = coat.locks().collect();
                assert!(!locks.is_empty() && locks.len() <= 16 * 48);
                let mut sides = [false; 6];
                for lock in locks {
                    let root = (lock.path[0] - coat.center) / radii;
                    let tip = (lock.path[2] - coat.center) / radii;
                    assert!(
                        root.length() > 0.9 && root.length() < 1.0,
                        "roots must overlap the undercoat"
                    );
                    assert!(
                        tip.length() > 1.0 && tip.length() < 1.15,
                        "tips follow the curved surface instead of projecting spikes"
                    );
                    let normal = (root / radii).normalize();
                    let tangent = flow - normal * flow.dot(normal);
                    assert!(
                        (lock.path[2] - lock.path[0]).dot(tangent) > 0.0,
                        "fur follows the authored comb direction"
                    );
                    for (axis, sign) in [(0, root.x), (1, root.y), (2, root.z)] {
                        sides[axis * 2 + usize::from(sign > 0.0)] = true;
                    }
                    assert!(lock.path.iter().all(|p| p.is_finite()));
                }
                assert!(
                    sides.into_iter().all(|covered| covered),
                    "surface coverage includes back and flanks"
                );
            }
        }
    }

    #[test]
    fn hanging_coats_cover_both_ends_of_short_and_long_limbs() {
        for reach in [0.2, 0.3, 0.3875, 0.44] {
            let coat = Coat::hanging_limb(reach, Vec2::new(0.085, 0.08), 0.12, Vec3::ONE, 4);
            assert!(coat.center.y + coat.radii.y > 0.0);
            assert!(coat.center.y - coat.radii.y < -reach);
            let roots: Vec<_> = coat.locks().map(|lock| lock.path[0].y).collect();
            assert!(
                roots.iter().any(|y| *y > -reach * 0.1),
                "coat reaches the proximal joint"
            );
            assert!(
                roots.iter().any(|y| *y < -reach * 0.9),
                "coat reaches the distal joint"
            );
        }
    }

    #[test]
    fn resized_surface_coats_scale_the_complete_lock_path() {
        let coat = Coat {
            center: Vec3::new(0.1, 0.2, -0.3),
            radii: Vec3::new(0.1, 0.18, 0.08),
            length: 0.09,
            flow: Vec3::NEG_Y,
            color: Vec3::ONE,
            seed: 4,
        };
        let original: Vec<_> = coat.locks().collect();
        for scale in [0.5, 2.0] {
            let resized = Coat {
                center: coat.center * scale,
                radii: coat.radii * scale,
                length: coat.length * scale,
                ..coat
            };
            let resized: Vec<_> = resized.locks().collect();
            assert_eq!(
                original.len(),
                resized.len(),
                "resizing preserves detail density"
            );
            for (before, after) in original.iter().zip(resized) {
                for (index, (before, after)) in before.path.iter().zip(after.path).enumerate() {
                    assert!(
                        after.distance(*before * scale) < 1e-5,
                        "resized fur must scale the entire path: scale={scale} section={index}"
                    );
                }
                assert!(after.widths.distance(before.widths * scale) < 1e-5);
            }
        }
    }

    #[test]
    fn swept_coat_broadens_the_upper_back_without_an_extra_shell() {
        let coat = Coat {
            center: Vec3::Y * 0.28,
            radii: Vec3::new(0.3, 0.34, 0.24),
            length: 0.20,
            flow: Vec3::NEG_Y,
            color: Vec3::ONE,
            seed: 31,
        };
        let mut plain = Parts::default();
        let mut swept = Parts::default();
        coat.emit(&mut plain);
        coat.emit_shoulder_sweep(&mut swept);
        assert_eq!(swept.matte.res, plain.matte.res);
        let before: Vec<_> = plain.matte.surface_triangles().collect();
        let after: Vec<_> = swept.matte.surface_triangles().collect();
        assert_eq!(before.len(), after.len());
        let mut broader_back = false;
        let mut retained_base = false;
        for (a, b) in before.iter().flatten().zip(after.iter().flatten()) {
            assert!(b.is_finite());
            if a.y < 0.20 {
                assert!(a.distance(*b) < 1e-6);
                retained_base = true;
            }
            if a.y > 0.48 && a.z < -0.1 {
                broader_back |= b.z < a.z - 0.06 && b.x.abs() > a.x.abs() + 0.025;
            }
        }
        assert!(broader_back && retained_base);
        assert_closed(swept);
    }

    #[test]
    fn coat_emission_is_closed_bounded_and_restores_neighbor_detail() {
        let coat = Coat {
            center: Vec3::ZERO,
            radii: Vec3::new(0.1, 0.18, 0.08),
            length: 0.09,
            flow: Vec3::NEG_Y,
            color: Vec3::ONE,
            seed: 4,
        };
        let mut parts = Parts::default();
        let resolution = parts.matte.res;
        coat.emit(&mut parts);
        assert_eq!(parts.matte.res, resolution);
        assert_closed(parts);
    }

    #[test]
    #[should_panic(expected = "fur coat needs finite dimensions")]
    fn coat_rejects_zero_radius_before_emitting_geometry() {
        Coat {
            center: Vec3::ZERO,
            radii: Vec3::new(0.0, 0.2, 0.1),
            length: 0.1,
            flow: Vec3::NEG_Y,
            color: Vec3::ONE,
            seed: 0,
        }
        .emit(&mut Parts::default());
    }

    #[test]
    fn fur_locks_are_closed_with_outward_facing_triangles() {
        for direction in [Vec3::NEG_Y, Vec3::new(1.0, -0.3, 0.4)] {
            let mut parts = Parts::default();
            lock(
                &mut parts.matte,
                Vec3::ZERO,
                direction,
                Vec2::new(0.08, 0.008),
                [Vec3::ONE; 2],
            );
            assert_closed(parts);
        }
    }
    fn assert_closed(parts: Parts) {
        let mut meshes = Assets::<Mesh>::default();
        let mut materials = Assets::<StandardMaterial>::default();
        let model = parts.finish(
            &mut meshes,
            &crate::props::PropMaterials::new(&mut materials),
        );
        let mut volume = 0.0;
        let mut edges = std::collections::HashMap::new();
        for part in &model.parts {
            let mesh = meshes.get(&part.mesh).unwrap();
            let bevy::mesh::VertexAttributeValues::Float32x3(positions) =
                mesh.attribute(Mesh::ATTRIBUTE_POSITION).unwrap()
            else {
                panic!("positions")
            };
            let indices: Vec<_> = mesh.indices().unwrap().iter().collect();
            for triangle in indices.as_chunks::<3>().0 {
                let points = triangle.map(|i| Vec3::from(positions[i]));
                volume += points[0].dot(points[1].cross(points[2])) / 6.0;
                let keys = points.map(|p| p.to_array().map(|v| (v * 1e7).round() as i32));
                for i in 0..3 {
                    let a = keys[i];
                    let b = keys[(i + 1) % 3];
                    let (key, sign) = if a < b { ((a, b), 1) } else { ((b, a), -1) };
                    let entry = edges.entry(key).or_insert((0, 0));
                    entry.0 += 1;
                    entry.1 += sign;
                }
            }
        }
        assert!(
            volume > 1e-7,
            "outward winding gives positive volume, got {volume}"
        );
        assert!(
            edges
                .values()
                .all(|&(count, balance)| count == 2 && balance == 0),
            "each closed edge needs two oppositely directed faces"
        );
    }
}
