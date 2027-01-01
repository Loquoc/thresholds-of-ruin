//! Fitted stitched ornament, independent of the cloth mesh's coarse shading grid.
use super::super::outfit::Motif;
use super::*;

pub(super) fn embroider(b: &mut Builder, surface: &ClothSurface, motif: Motif, color: Vec3) {
    let radius = surface.point(0.65, PI * 0.5, false).xz().length().max(0.1);
    let repeats = ((TAU * radius / 0.14).round() as usize).clamp(8, 24);
    let angle_width = TAU / repeats as f32 * 0.72;
    let height = (0.10 / (surface.length + 0.04)).min(0.32);
    let rows: &[f32] = if surface.length > 0.4 {
        &[0.32, 0.76]
    } else {
        &[0.62]
    };
    let paths = paths(motif);
    for &row in rows {
        for repeat in 0..repeats {
            let center = (repeat as f32 + 0.5) * TAU / repeats as f32;
            let at = |p: Vec2| {
                let q = surface.point(row + p.y * height, center + p.x * angle_width, false);
                q + Vec3::new(q.x, 0.0, q.z).normalize_or(Vec3::Z) * 0.003
            };
            for path in &paths {
                fitted_stitches(b, path, &|p| Some(at(p)), color);
            }
        }
    }
}

/// Sample each motif before projection and break its strokes wherever cloth
/// is absent. This works for a draped sheet or a sculpted torso alike.
pub(super) fn fitted_stitches(
    b: &mut Builder,
    path: &[Vec2],
    project: &impl Fn(Vec2) -> Option<Vec3>,
    color: Vec3,
) {
    StitchProfile::FINE.emit(b, path, project, color);
}

/// Authored thread thickness and sampling budget, independent of its support.
/// Keep fine embroidery and chunky repairs as styles of the same fitted stroke.
#[derive(Clone, Copy, Debug)]
pub(super) struct StitchProfile {
    pub radius: f32,
    pub max_step: f32,
}

impl StitchProfile {
    const FINE: Self = Self {
        radius: 0.0012,
        max_step: 0.025,
    };

    pub fn emit(
        self,
        b: &mut Builder,
        path: &[Vec2],
        project: &impl Fn(Vec2) -> Option<Vec3>,
        color: Vec3,
    ) {
        assert!(
            self.radius.is_finite()
                && self.radius > 0.0
                && self.max_step.is_finite()
                && self.max_step > 0.0,
            "stitch profile dimensions must be finite and positive"
        );
        let Some(last) = path.last() else { return };
        let mut samples = Vec::new();
        for segment in path.windows(2) {
            let steps = (segment[0].distance(segment[1]) / self.max_step)
                .ceil()
                .max(1.0) as usize;
            for step in 0..steps {
                samples.push(segment[0].lerp(segment[1], step as f32 / steps as f32));
            }
        }
        samples.push(*last);
        let mut fitted = Vec::new();
        let flush = |b: &mut Builder, points: &mut Vec<Vec3>| {
            if points.len() >= 2 {
                b.thread(points, self.radius, color);
            }
            points.clear();
        };
        for sample in samples {
            match project(sample) {
                Some(point) => fitted.push(point),
                None => flush(b, &mut fitted),
            }
        }
        flush(b, &mut fitted);
    }
}

/// Fine stitches on the actual garment surface, clipped at its free edges.
pub(super) fn bodice(
    b: &mut Builder,
    form: &crate::sdf::Sculpt,
    build: f32,
    motif: Motif,
    color: Vec3,
    clothed: &impl Fn(Vec3, Vec3) -> bool,
) {
    bodice_traces(
        b,
        form,
        build,
        motif,
        color,
        clothed,
        |center, radius, front| fitting::PlanarTrace::new(form, center, radius, front),
    );
}

fn bodice_traces(
    b: &mut Builder,
    form: &crate::sdf::Sculpt,
    build: f32,
    motif: Motif,
    color: Vec3,
    clothed: &impl Fn(Vec3, Vec3) -> bool,
    trace: impl Fn(Vec2, f32, bool) -> fitting::PlanarTrace,
) {
    let paths = paths(motif);
    // Each sampled stroke lies between authored control points, so its
    // largest pattern-plane distance from the tile center bounds all rays.
    // The original projection still owns every point and unsupported gap.
    let radius = paths
        .iter()
        .flatten()
        .map(|uv| Vec2::new(uv.x * 0.105 * build, uv.y * 0.125).length())
        .fold(0.0_f32, f32::max)
        + 1e-6;
    let field = |p| form.distance(p);
    for front in [true, false] {
        let outward = if front { Vec3::Z } else { Vec3::NEG_Z };
        for row in 0..4 {
            for column in -3..=3 {
                let center = Vec2::new(column as f32 * 0.105 * build, 0.08 + row as f32 * 0.125);
                let tile = trace(center, radius, front);
                let project = |uv: Vec2| {
                    let x = (column as f32 + uv.x) * 0.105 * build;
                    let y = 0.08 + (row as f32 + uv.y) * 0.125;
                    let surface = tile.hit(&field, Vec2::new(x, y), f32::NEG_INFINITY)?;
                    let normal = sculpt_surface_normal(form, surface, outward);
                    // End before turning round the silhouette. Give thread a
                    // small cloth margin at necklines, armholes and crop edges.
                    if normal.dot(outward) < 0.35
                        || [
                            Vec3::ZERO,
                            Vec3::X * 0.003,
                            Vec3::NEG_X * 0.003,
                            Vec3::Y * 0.003,
                            Vec3::NEG_Y * 0.003,
                        ]
                        .iter()
                        .any(|offset| !clothed(surface + *offset, normal))
                    {
                        return None;
                    }
                    Some(surface + normal * 0.003)
                };
                for path in &paths {
                    fitted_stitches(b, path, &project, color);
                }
            }
        }
    }
}

fn paths(motif: Motif) -> Vec<Vec<Vec2>> {
    let circle = |center: Vec2, radius: f32| {
        (0..=24)
            .map(|i| {
                let angle = i as f32 / 24.0 * TAU;
                center + Vec2::new(angle.cos(), angle.sin()) * radius
            })
            .collect::<Vec<_>>()
    };
    let line = |a: (f32, f32), b: (f32, f32)| vec![Vec2::new(a.0, a.1), Vec2::new(b.0, b.1)];
    match motif {
        Motif::Leaf => {
            let mut result = vec![line((0.0, -0.4), (0.0, 0.4))];
            for side in [-1.0, 1.0] {
                result.push(
                    (0..=16)
                        .map(|i| {
                            let t = i as f32 / 16.0;
                            Vec2::new(side * (PI * t).sin() * 0.27, -0.38 + 0.76 * t)
                        })
                        .collect(),
                );
                for y in [-0.2, 0.0, 0.2] {
                    result.push(line((0.0, y + 0.11), (side * 0.20, y - 0.05)));
                }
            }
            result
        }
        Motif::Sun => {
            let mut result = vec![circle(Vec2::ZERO, 0.17)];
            for i in 0..8 {
                let angle = i as f32 / 8.0 * TAU;
                let direction = Vec2::new(angle.cos(), angle.sin());
                result.push(vec![direction * 0.24, direction * 0.40]);
            }
            result
        }
        Motif::Lily => vec![
            line((0.0, -0.4), (0.0, 0.4)),
            line((-0.25, 0.12), (0.25, 0.12)),
            circle(Vec2::new(-0.14, -0.10), 0.13),
            circle(Vec2::new(0.14, -0.10), 0.13),
        ],
        Motif::Knot => vec![vec![
            Vec2::new(0.0, -0.36),
            Vec2::new(0.32, 0.0),
            Vec2::new(0.0, 0.36),
            Vec2::new(-0.32, 0.0),
            Vec2::new(0.0, -0.36),
        ]],
        Motif::Bone => {
            let mut result = vec![line((0.0, -0.27), (0.0, 0.27))];
            for x in [-0.065, 0.065] {
                for y in [-0.27, 0.27] {
                    result.push(circle(Vec2::new(x, y), 0.065));
                }
            }
            result
        }
        Motif::Scroll => vec![
            (0..=32)
                .map(|i| {
                    let v = i as f32 / 32.0 * 0.8 - 0.4;
                    Vec2::new((v * 10.0).sin() * 0.16, v)
                })
                .collect(),
            circle(Vec2::new(0.15, 0.18), 0.10),
        ],
    }
}

#[cfg(test)]
mod profile_tests {
    use super::*;

    fn legacy(
        b: &mut Builder,
        path: &[Vec2],
        project: &impl Fn(Vec2) -> Option<Vec3>,
        color: Vec3,
    ) {
        let Some(last) = path.last() else { return };
        let mut samples = Vec::new();
        for segment in path.windows(2) {
            let steps = (segment[0].distance(segment[1]) / 0.025).ceil().max(1.0) as usize;
            for step in 0..steps {
                samples.push(segment[0].lerp(segment[1], step as f32 / steps as f32));
            }
        }
        samples.push(*last);
        let mut fitted = Vec::new();
        let flush = |b: &mut Builder, points: &mut Vec<Vec3>| {
            if points.len() >= 2 {
                // Preserve the historical mapped-pigment emitter as the
                // reference; the current uniform tube deliberately differs.
                b.tube(
                    points,
                    &vec![Vec2::splat(0.0012); points.len()],
                    10,
                    &|_, _, _| color,
                );
            }
            points.clear();
        };
        for sample in samples {
            match project(sample) {
                Some(point) => fitted.push(point),
                None => flush(b, &mut fitted),
            }
        }
        flush(b, &mut fitted);
    }

    #[test]
    fn compact_embroidery_keeps_fitted_thread_surfaces_and_openings() {
        let surface = ClothSurface::new(
            SkirtCut::straight(Vec2::splat(0.21), Vec2::splat(0.39)),
            0.86,
            12,
            0.18,
            0,
        )
        .with_hem(Hem::Points {
            count: 4,
            depth: 0.28,
        });
        for motif in [
            Motif::Leaf,
            Motif::Sun,
            Motif::Lily,
            Motif::Knot,
            Motif::Bone,
            Motif::Scroll,
        ] {
            let mut before = 0;
            let mut after = 0;
            for path in paths(motif) {
                let project = |p: Vec2| {
                    // A gap in the projected stroke must remain a gap.
                    (p.y.abs() > 0.035)
                        .then(|| surface.point(0.76 + 0.11 * p.y, 0.79 + 0.30 * p.x, false))
                };
                let mut original = Builder::default();
                let mut compact = Builder::default();
                original.smooth = true;
                compact.smooth = true;
                legacy(&mut original, &path, &project, Vec3::X);
                fitted_stitches(&mut compact, &path, &project, Vec3::X);
                let old: Vec<_> = original.surface_triangles().collect();
                let new: Vec<_> = compact.surface_triangles().collect();
                before += old.len();
                after += new.len();
                // The end disks and their centers are independent of wall spacing.
                let caps = |tris: &[[Vec3; 3]]| {
                    tris.iter()
                        .filter(|tri| {
                            // Both spokes are radii, unlike a wall triangle
                            // whose circumferential edge is a shorter chord.
                            (tri[0].distance(tri[1]) - 0.0012).abs() < 1e-6
                                && (tri[0].distance(tri[2]) - 0.0012).abs() < 1e-6
                        })
                        .copied()
                        .collect::<Vec<_>>()
                };
                assert_eq!(caps(&old), caps(&new));
                let corners: std::collections::HashSet<_> = old
                    .iter()
                    .flatten()
                    .map(|v| v.to_array().map(f32::to_bits))
                    .collect();
                assert!(new
                    .iter()
                    .flatten()
                    .all(|v| corners.contains(&v.to_array().map(f32::to_bits))));
                for p in old.iter().flatten() {
                    assert!(
                        new.iter()
                            .any(|&[a, b, c]| [(a, b), (b, c), (c, a)].into_iter().any(
                                |(a, b)| {
                                    let d = b - a;
                                    let t = ((*p - a).dot(d) / d.length_squared().max(1e-20))
                                        .clamp(0.0, 1.0);
                                    p.distance_squared(a + d * t) <= 0.000151_f32.powi(2)
                                }
                            )),
                        "lost a thread vertex on {motif:?} at {p:?}"
                    );
                }
            }
            assert!(after > 0 && after <= before);
            if matches!(motif, Motif::Leaf) {
                assert!(
                    after * 4 <= before * 3,
                    "leaf triangles {before} -> {after}"
                );
            }
        }
    }

    #[test]
    fn stitch_profiles_reject_invalid_dimensions_before_projection() {
        for invalid in [0.0, -0.1, f32::NAN, f32::INFINITY] {
            for profile in [
                StitchProfile {
                    radius: invalid,
                    max_step: 0.01,
                },
                StitchProfile {
                    radius: 0.005,
                    max_step: invalid,
                },
            ] {
                assert!(std::panic::catch_unwind(|| {
                    profile.emit(
                        &mut Builder::default(),
                        &[Vec2::ZERO, Vec2::ONE],
                        &|_| None,
                        Vec3::ONE,
                    );
                })
                .is_err());
            }
        }
    }

    #[test]
    fn fine_stitch_profile_preserves_the_existing_emitter() {
        let paths = [
            vec![],
            vec![Vec2::ZERO],
            vec![Vec2::new(-0.3, 0.0), Vec2::new(0.3, 0.0)],
            vec![
                Vec2::new(-0.2, -0.1),
                Vec2::new(0.04, 0.14),
                Vec2::new(0.26, -0.03),
            ],
        ];
        for smooth in [false, true] {
            for hole in [false, true] {
                for path in &paths {
                    let project = |uv: Vec2| {
                        (!hole || uv.x.abs() >= 0.08).then_some(Vec3::new(
                            uv.x,
                            uv.y,
                            uv.x * uv.x * 0.3,
                        ))
                    };
                    let mut expected = Builder::default();
                    expected.smooth = smooth;
                    let mut actual = Builder::default();
                    actual.smooth = smooth;
                    legacy(&mut expected, path, &project, Vec3::new(0.8, 0.2, 0.1));
                    fitted_stitches(&mut actual, path, &project, Vec3::new(0.8, 0.2, 0.1));
                    actual.assert_same_recipe(&expected);
                }
            }
        }
    }

    #[test]
    fn chunky_stitch_profile_retains_its_radius_and_breaks_at_openings() {
        let profile = StitchProfile {
            radius: 0.005,
            max_step: 0.01,
        };
        for smooth in [false, true] {
            let mut actual = Builder::default();
            actual.smooth = smooth;
            profile.emit(
                &mut actual,
                &[Vec2::new(-0.3, 0.0), Vec2::new(0.3, 0.0)],
                &|uv| (uv.x.abs() >= 0.08).then_some(uv.extend(0.0)),
                Vec3::ONE,
            );
            let points: Vec<_> = actual.surface_triangles().flatten().collect();
            assert!(points.iter().any(|p| p.x < -0.1) && points.iter().any(|p| p.x > 0.1));
            assert!(
                points.iter().all(|p| p.x.abs() > 0.075),
                "unsupported opening stays open"
            );
            let radius = points
                .iter()
                .map(|p| p.y.abs().max(p.z.abs()))
                .fold(0.0_f32, f32::max);
            assert!(
                (0.0049..=0.0051).contains(&radius),
                "chunky style is not silently fine thread"
            );
        }
    }
}

#[cfg(test)]
mod trace_tests {
    use super::*;

    #[test]
    fn fitted_embroidery_traces_match_uncached_meshes_on_real_bodices() {
        use std::{
            hint::black_box,
            time::{Duration, Instant},
        };
        let mut reference_time = Duration::ZERO;
        let mut traced_time = Duration::ZERO;
        let mut faces = 0;
        for (model, wardrobe) in [
            (CreatureModel::Human, Wardrobe::SylvanDuelist),
            (CreatureModel::Nymph, Wardrobe::Cleric),
            (CreatureModel::Human, Wardrobe::Bard),
        ] {
            for build in 0..3 {
                let look = Look::with_choice(
                    model,
                    42,
                    Some(Variant {
                        woman: true,
                        build,
                        ..default()
                    }),
                )
                .dressed(wardrobe);
                let body = HumanoidBody::resolve(&look);
                let outfit = Outfit::worn(&look);
                let Pattern::Brocade { motif, .. } = outfit.bodice.pattern else {
                    panic!("authored embroidery motif")
                };
                let form = torso_shape(body, None, true);
                let cut = NecklineCut::resolve(outfit.bodice.cut, body);
                let covered = |at, _| {
                    bodice_covers(body, outfit.bodice, true, at)
                        && !cut.is_some_and(|cut| cut.open(at))
                };
                let mut reference = Builder::default();
                let mut traced = Builder::default();
                let start = Instant::now();
                bodice_traces(
                    &mut reference,
                    &form,
                    body.build,
                    motif,
                    Vec3::X,
                    &covered,
                    fitting::PlanarTrace::reference,
                );
                reference_time += start.elapsed();
                let start = Instant::now();
                bodice(&mut traced, &form, body.build, motif, Vec3::X, &covered);
                traced_time += start.elapsed();
                let triangles = |builder: &Builder| {
                    builder
                        .surface_triangles()
                        .map(|tri| tri.map(|p| p.to_array().map(f32::to_bits)))
                        .collect::<Vec<_>>()
                };
                let a = black_box(triangles(&reference));
                let b = black_box(triangles(&traced));
                assert!(
                    !a.is_empty(),
                    "{model:?}/{wardrobe:?}/{build}: actual thread"
                );
                assert_eq!(
                    a.len(),
                    b.len(),
                    "{model:?}/{wardrobe:?}/{build}: preserve stroke topology"
                );
                assert!(
                    a.iter().zip(&b).all(|(a, b)| a == b),
                    "{model:?}/{wardrobe:?}/{build}: preserve exact stroke positions"
                );
                faces += a.len();
            }
        }
        eprintln!("nine bodice embroidery fixtures: {faces} exact faces, reference={reference_time:?} trace={traced_time:?}");
    }
}
