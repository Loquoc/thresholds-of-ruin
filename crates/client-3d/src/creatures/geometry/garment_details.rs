//! Portable attached garment details, fitted to the resolved wearer.
use super::ornament_parts::leaf;
use super::*;
use crate::creatures::outfit::{GarmentDetails, HipDecoration};

/// Resolved emission recipes, retained only until the accessory cache lookup.
/// Re-emitting on a cold miss preserves real slits, trim and mesh diagonals.
pub(super) enum PanelSupport {
    Skirt {
        surface: ClothSurface,
        skirt: Box<Skirt>,
        scale: Vec3,
    },
    Peplum {
        surface: ClothSurface,
        color: Vec3,
        trim: Option<Vec3>,
        offset: Vec3,
    },
}

impl PanelSupport {
    fn triangles(self) -> Vec<[Vec3; 3]> {
        let mut mesh = Builder::default();
        let (scale, offset) = match self {
            Self::Skirt {
                surface,
                skirt,
                scale,
            } => {
                skirt_cloth(&mut mesh, surface, *skirt);
                (scale, Vec3::ZERO)
            }
            Self::Peplum {
                surface,
                color,
                trim,
                offset,
            } => {
                draped_cloth(&mut mesh, surface, color, trim);
                (Vec3::ONE, offset)
            }
        };
        mesh.surface_triangles()
            .map(|tri| tri.map(|p| p * scale + offset))
            .collect()
    }
}

// Clip a convex polygon against a linear half-plane, retaining the full 3D
// interpolation. Used for the pattern footprint and exact fold boundaries.
fn clip_panel(poly: &[Vec3], distance: impl Fn(Vec3) -> f32) -> Vec<Vec3> {
    let mut result = Vec::new();
    if poly.is_empty() {
        return result;
    }
    for (a, b) in poly
        .iter()
        .copied()
        .zip(poly.iter().copied().cycle().skip(1))
        .take(poly.len())
    {
        let (da, db) = (distance(a), distance(b));
        if da >= 0.0 {
            result.push(a);
        }
        if (da >= 0.0) != (db >= 0.0) {
            result.push(a.lerp(b, da / (da - db)));
        }
    }
    result
}

fn panel_outline(build: f32) -> [Vec2; 5] {
    [
        Vec2::new(-0.075 * build, 0.0),
        Vec2::new(0.075 * build, 0.0),
        Vec2::new(0.09 * build, -0.4),
        Vec2::new(0.0, -0.44),
        Vec2::new(-0.09 * build, -0.4),
    ]
}

/// Least concave majorant of downward-station/displacement constraints.
/// Unlike a height neighborhood this never imports a lower obstacle at the root.
fn upper_fold(mut points: Vec<Vec2>) -> Vec<Vec2> {
    points.sort_by(|a, b| a.x.total_cmp(&b.x).then(a.y.total_cmp(&b.y)));
    // The same geometric station reconstructed through different triangle
    // diagonals can differ by a few float ulps. Different demands at those
    // almost identical stations must not create a vertical jump in the shell.
    // Raise BOTH ends of each sub-micron group to its maximum: concavity then
    // bounds every original constraint without moving or averaging a peak.
    let mut unique: Vec<Vec2> = Vec::new();
    let mut first = 0;
    while first < points.len() {
        let mut end = first + 1;
        let mut height = points[first].y;
        while end < points.len() && points[end].x - points[first].x <= 1e-6 {
            height = height.max(points[end].y);
            end += 1;
        }
        unique.push(Vec2::new(points[first].x, height));
        if points[end - 1].x != points[first].x {
            unique.push(Vec2::new(points[end - 1].x, height));
        }
        first = end;
    }
    let mut hull: Vec<Vec2> = Vec::new();
    for p in unique {
        while hull.len() >= 2 {
            let a = hull[hull.len() - 2];
            let b = hull[hull.len() - 1];
            if (b - a).perp_dot(p - b) < 0.0 {
                break;
            }
            hull.pop();
        }
        hull.push(p);
    }
    hull
}

pub(super) fn fold_shift(fold: &[Vec2], station: f32) -> f32 {
    for pair in fold.windows(2) {
        if station <= pair[1].x {
            let t = ((station - pair[0].x) / (pair[1].x - pair[0].x)).clamp(0.0, 1.0);
            return pair[0].y + t * (pair[1].y - pair[0].y);
        }
    }
    fold.last().map_or(0.0, |p| p.y)
}

pub(super) fn panel_fold(support: &[[Vec3; 3]], body: HumanoidBody, front: f32) -> Vec<Vec2> {
    let down = Vec3::new(0.0, 1.0, -0.12 * front).normalize();
    let origin = Vec3::new(0.0, 0.04, front * (body.pelvis_radii().z + 0.03));
    pattern_fold(
        support,
        &panel_outline(body.build),
        origin,
        down,
        0.012,
        front,
    )
}

/// Fit a closed hanging pattern against actual lower-layer triangles. Both
/// native loincloth and ragged apron retain their own pattern and root frame.
fn pattern_fold(
    support: &[[Vec3; 3]],
    outline: &[Vec2],
    origin: Vec3,
    down: Vec3,
    thickness: f32,
    front: f32,
) -> Vec<Vec2> {
    let length = outline.iter().map(|p| -p.y).fold(0.0, f32::max);
    let mut original = Builder::default();
    original.extrude(outline, origin, Vec3::X, down, thickness, Vec3::ONE);
    let mut demands = vec![Vec2::ZERO, Vec2::new(length, 0.0)];
    // Bound the complete closed shell, not only its inner face: the tilted
    // thickness exposes a 1.43mm top rim above that face's projected footprint.
    // At every clipped overlap vertex both depth and pattern station are affine.
    // A concave shift dominating those vertices therefore clears the interior.
    for panel in original.surface_triangles() {
        let [a, b, c] = panel;
        let (u, v) = (b.truncate() - a.truncate(), c.truncate() - a.truncate());
        let det = u.perp_dot(v);
        if det.abs() < 1e-12 {
            continue;
        }
        let low = panel
            .into_iter()
            .fold(Vec3::splat(f32::INFINITY), Vec3::min);
        let high = panel
            .into_iter()
            .fold(Vec3::splat(f32::NEG_INFINITY), Vec3::max);
        for tri in support {
            let support_low = tri
                .iter()
                .copied()
                .fold(Vec3::splat(f32::INFINITY), Vec3::min);
            let support_high = tri
                .iter()
                .copied()
                .fold(Vec3::splat(f32::NEG_INFINITY), Vec3::max);
            if support_high.x < low.x
                || support_low.x > high.x
                || support_high.y < low.y
                || support_low.y > high.y
            {
                continue;
            }
            let mut poly = tri.to_vec();
            for (start, end) in [(a, b), (b, c), (c, a)] {
                poly = clip_panel(&poly, |p| {
                    det.signum()
                        * (end.truncate() - start.truncate())
                            .perp_dot(p.truncate() - start.truncate())
                });
            }
            for p in poly {
                let q = p.truncate() - a.truncate();
                let base = a + (b - a) * (q.perp_dot(v) / det) + (c - a) * (u.perp_dot(q) / det);
                let station = (-(base - origin).dot(down)).clamp(0.0, length);
                demands.push(Vec2::new(
                    station,
                    (front * (p.z - base.z) + 0.001).max(0.0),
                ));
            }
        }
    }
    upper_fold(demands)
}

/// Slice the original closed extrusion at fold stations, then move paired
/// vertices equally. Orthogonal pattern coordinates preserve the authored
/// thickness vector, including its Y component, instead of sampling world Y.
#[allow(clippy::too_many_arguments)]
fn folded_extrusion(
    builder: &mut Builder,
    outline: &[Vec2],
    origin: Vec3,
    down: Vec3,
    thickness: f32,
    color: Vec3,
    front: f32,
    fold: &[Vec2],
) {
    if fold.iter().all(|p| p.y == 0.0) {
        builder.extrude(outline, origin, Vec3::X, down, thickness, color);
        return;
    }
    let mut original = Builder::default();
    original.extrude(outline, origin, Vec3::X, down, thickness, color);
    let station = |p: Vec3| -(p - origin).dot(down);
    for tri in original.surface_triangles() {
        let low = tri
            .iter()
            .map(|p| station(*p))
            .fold(f32::INFINITY, f32::min);
        let high = tri
            .iter()
            .map(|p| station(*p))
            .fold(f32::NEG_INFINITY, f32::max);
        let mut cuts = vec![low];
        cuts.extend(
            fold.iter()
                .map(|p| p.x)
                .filter(|s| *s > low + 1e-7 && *s < high - 1e-7),
        );
        cuts.push(high);
        for range in cuts.windows(2) {
            let mut poly = clip_panel(&tri, |p| station(p) - range[0]);
            poly = clip_panel(&poly, |p| range[1] - station(p));
            for i in 1..poly.len().saturating_sub(1) {
                let shifted = [poly[0], poly[i], poly[i + 1]]
                    .map(|p| p + Vec3::Z * front * fold_shift(fold, station(p)));
                if (shifted[1] - shifted[0])
                    .cross(shifted[2] - shifted[0])
                    .length_squared()
                    > 1e-16
                {
                    builder.tri(shifted, color);
                }
            }
        }
    }
}

pub(super) fn fitted_panel(
    builder: &mut Builder,
    body: HumanoidBody,
    front: f32,
    fold: &[Vec2],
    cloth: Vec3,
    edge: Vec3,
) {
    let b = body.build;
    let down = Vec3::new(0.0, 1.0, -0.12 * front).normalize();
    let origin = Vec3::new(0.0, 0.04, front * (body.pelvis_radii().z + 0.03));
    folded_extrusion(
        builder,
        &panel_outline(b),
        origin,
        down,
        0.012,
        cloth,
        front,
        fold,
    );
    folded_extrusion(
        builder,
        &[
            Vec2::new(-0.088 * b, -0.33),
            Vec2::new(0.088 * b, -0.33),
            Vec2::new(0.09 * b, -0.36),
            Vec2::new(-0.09 * b, -0.36),
        ],
        Vec3::new(0.0, 0.04, front * (body.pelvis_radii().z + 0.037)),
        down,
        0.004,
        edge,
        front,
        fold,
    );
}

#[cfg(test)]
mod panel_fold_tests {
    use super::*;

    #[test]
    fn concave_fold_dominates_peaks_and_keeps_endpoints() {
        let points = vec![
            Vec2::ZERO,
            Vec2::new(0.03, 0.007),
            Vec2::new(0.18, 0.028),
            Vec2::new(0.3, 0.002),
            Vec2::new(0.44, 0.0),
        ];
        let hull = upper_fold(points.clone());
        assert_eq!(hull.first(), points.first());
        assert_eq!(hull.last(), points.last());
        for p in points {
            assert!(fold_shift(&hull, p.x) >= p.y - 1e-7);
        }
        assert!(hull.len() < 5);
    }

    #[test]
    fn coincident_root_constraints_keep_paired_shell_thickness() {
        // Native male rear witness: independently reconstructed top-cap
        // stations used to assign different shifts to the two shell faces.
        let points = vec![
            Vec2::new(0.0, 0.011286167),
            Vec2::new(7.566996e-10, 0.012781171),
            Vec2::new(1.1874363e-8, 0.012781186),
            Vec2::new(0.0059944885, 0.014765007),
            Vec2::new(0.014387629, 0.015496386),
            Vec2::new(0.2285091, 0.021161778),
            Vec2::new(0.44, 0.0),
        ];
        let hull = upper_fold(points.clone());
        assert_eq!(hull[0], Vec2::new(0.0, 0.012781186));
        for p in points {
            assert!(fold_shift(&hull, p.x) >= p.y - 1e-8);
        }
        let down = Vec3::new(0.0, 1.0, 0.12).normalize();
        let outward = -Vec3::X.cross(down);
        let origin = Vec3::new(0.0, 0.04, -0.17);
        let outline = panel_outline(1.0904);
        let mut mesh = Builder::default();
        folded_extrusion(
            &mut mesh,
            &outline,
            origin,
            down,
            0.012,
            Vec3::ONE,
            -1.0,
            &hull,
        );
        let points: Vec<_> = mesh.surface_triangles().flatten().collect();
        for x in [outline[0].x, outline[1].x] {
            let pair = [-1.0, 1.0].map(|sign| {
                let original = origin + Vec3::X * x + outward * (sign * 0.006);
                points
                    .iter()
                    .copied()
                    .find(|p| (p.x - original.x).abs() < 1e-7 && (p.y - original.y).abs() < 1e-7)
                    .expect("both authored root vertices survive")
            });
            assert!(
                (pair[1] - pair[0] - outward * 0.012).length() < 1e-7,
                "numerical root stations must not split paired shell: {pair:?}"
            );
        }
    }

    #[test]
    fn nearby_interior_constraints_are_conservatively_coalesced() {
        let points = vec![
            Vec2::ZERO,
            Vec2::new(0.2, 0.02),
            Vec2::new(0.20000002, 0.03),
            Vec2::new(0.44, 0.0),
        ];
        let hull = upper_fold(points.clone());
        for p in points {
            assert!(fold_shift(&hull, p.x) >= p.y - 1e-8);
        }
        assert_eq!(fold_shift(&hull, 0.2), 0.03);
        assert_eq!(fold_shift(&hull, 0.20000002), 0.03);
    }

    #[test]
    fn clipped_triangle_retains_interpolated_depth() {
        let tri = [
            Vec3::new(-1.0, 0.0, 0.0),
            Vec3::new(1.0, 0.0, 2.0),
            Vec3::new(0.0, 1.0, 1.0),
        ];
        let poly = clip_panel(&tri, |p| p.x);
        assert!(poly.iter().all(|p| p.x >= 0.0));
        assert!(poly
            .iter()
            .any(|p| p.distance(Vec3::new(0.0, 0.0, 1.0)) < 1e-6));
        for p in poly {
            assert!((p.z - p.x - 1.0).abs() < 1e-6);
        }
    }

    #[test]
    fn zero_fold_retains_original_extrusion_bits() {
        let outline = panel_outline(1.0);
        let down = Vec3::new(0.0, 1.0, -0.12).normalize();
        let mut original = Builder::default();
        original.extrude(&outline, Vec3::ZERO, Vec3::X, down, 0.012, Vec3::ONE);
        let mut folded = Builder::default();
        folded_extrusion(
            &mut folded,
            &outline,
            Vec3::ZERO,
            down,
            0.012,
            Vec3::ONE,
            1.0,
            &[Vec2::ZERO, Vec2::new(0.44, 0.0)],
        );
        assert_eq!(
            original.surface_triangles().collect::<Vec<_>>(),
            folded.surface_triangles().collect::<Vec<_>>()
        );
    }
}

/// Custom belt hardware shares the band's output frame and fitted support.
/// An explicit independent pouch takes precedence over the legacy bundled bag.
pub(super) fn emit_belt_static(
    p: &mut Parts,
    outfit: Outfit,
    body: HumanoidBody,
    support: &crate::sdf::Sculpt,
) {
    let Some(HipDecoration::BucklePouch { metal, pouch }) = outfit.details.hip else {
        return;
    };
    let mut at = waist_parts::point(body, support, BELT_CENTER_Y, 0.0, 0.011);
    // A rigid frame spans several waist heights: its lower corners must
    // clear the fuller support too, not just the centre of the belt.
    for x in [-0.045, 0.0, 0.045] {
        for y in [-0.035, 0.0, 0.035] {
            let origin = Vec3::new(x, BELT_CENTER_Y + y, 0.0) - body.torso;
            if let Some(hit) = fitting::surface_ray_hit(support, origin, Vec3::Z, 0.006, 0.7) {
                at.z = at.z.max(hit.z);
            }
        }
    }
    fitting::buckle_frame(
        &mut p.metal,
        at,
        Quat::IDENTITY,
        Vec2::new(0.045, 0.035),
        metal,
    );
    if outfit.pouch.is_none() {
        waist_parts::pouch(&mut p.satin, body, support, pouch);
    }
}

/// The stitched root of a hanging panel, sampled once along the fitted
/// waist. Pattern features between columns interpolate the same root.
fn belt_panel_roots(
    body: HumanoidBody,
    waist_support: &crate::sdf::Sculpt,
    side: f32,
    half_angle: f32,
) -> [Vec3; 25] {
    std::array::from_fn(|i| {
        let u = i as f32 / 12. - 1.;
        let angle = if side > 0. {
            u * half_angle
        } else {
            PI - u * half_angle
        };
        waist_parts::point(body, waist_support, BELT_BOTTOM_Y + 0.003, angle, 0.007)
    })
}

fn interpolate_panel_root(roots: &[Vec3; 25], u: f32) -> Vec3 {
    let column = (u.clamp(-1., 1.) + 1.) * 12.;
    let i = (column.floor() as usize).min(23);
    roots[i].lerp(roots[i + 1], column - i as f32)
}

/// Two folded, tapered hides stitched to the actual belt rather than a
/// nominal pelvis radius. Preserve the irregular hem and narrow silhouette.
pub(super) fn hide_tails(
    p: &mut Parts,
    body: HumanoidBody,
    waist_support: &crate::sdf::Sculpt,
    cloth: Vec3,
    sides: outfit::BeltPanelSides,
) {
    for (side, retained) in [(-1., sides.rear()), (1., sides.front())] {
        if !retained {
            continue;
        }
        let roots = belt_panel_roots(body, waist_support, side, 0.62);
        let sample = |i: usize, j: usize| {
            let u = i as f32 / 12. - 1.;
            let t = j as f32 / 6.;
            let fold = (u * 12.).cos();
            let root = roots[i];
            Vec3::new(
                root.x * (1. - 0.32 * t),
                root.y - t * (0.361 - 0.082 * u.abs() + 0.023 * fold),
                root.z + side * (0.082 * (t * 2.).sin() + 0.01 * fold * t),
            )
        };
        for i in 0..24 {
            for j in 0..6 {
                p.matte.quad_out(
                    [
                        sample(i, j),
                        sample(i + 1, j),
                        sample(i + 1, j + 1),
                        sample(i, j + 1),
                    ],
                    Vec3::ZERO,
                    cloth * (0.93 + 0.09 * (i as f32).cos()),
                );
            }
        }
    }
}

/// The miner insignia is drawn over the same folded surface as its apron.
/// Root fit and badge placement therefore cannot drift apart.
pub(super) fn pick_apron(
    p: &mut Parts,
    body: HumanoidBody,
    waist_support: &crate::sdf::Sculpt,
    hide: Vec3,
    ink: Vec3,
) {
    let roots = belt_panel_roots(body, waist_support, 1., 0.9);
    let at = |u: f32, t: f32| {
        let cut = (0.337 - 0.08 * u.abs() - 0.033 * (u * 9.).sin().abs())
            * if body.woman { 0.94 } else { 1. };
        let root = interpolate_panel_root(&roots, u);
        Vec3::new(
            root.x * (1. - 0.66 * t * t),
            root.y - cut * t,
            root.z + 0.103 * (t * 1.96).sin() + 0.009 * (u * 7.).cos() * t,
        )
    };
    for i in 0..24 {
        let u = i as f32 / 12. - 1.;
        let v = u + 1. / 12.;
        for j in 0..10 {
            let t = j as f32 * 0.1;
            let q = [at(u, t), at(v, t), at(v, t + 0.1), at(u, t + 0.1)];
            p.matte
                .quad_out(q, Vec3::ZERO, hide * (0.91 + 0.073 * (u * 7.).cos()));
            p.matte.quad_out(q, Vec3::Z, hide * 0.62);
        }
    }
    // Trace handles and beaks on the same parameterized surface.
    for s in [-1., 1.] {
        let line = |u, t| at(u, t) + Vec3::Z * 0.009;
        for i in 0..9 {
            let handle = |n: f32| line(s * (0.48 - 0.102 * n), 0.245 + 0.035 * n);
            let blade = |n: f32| line(s * (0.23 + 0.048 * n), 0.147 + 0.018 * n + 0.0012 * n * n);
            let n = i as f32;
            p.matte
                .prism(handle(n), handle(n + 1.), 0.007, 0.007, 5, ink, 0.);
            p.matte
                .prism(blade(n), blade(n + 1.), 0.009, 0.009, 5, ink, 0.);
        }
    }
}

/// The strap loop lies on the composed torso and closes around its flank.
pub(super) fn sack_strap(
    body: HumanoidBody,
    support: &crate::sdf::Sculpt,
    side: f32,
) -> Option<FittedShoulderLoop> {
    let core = super::super::anatomy::TorsoCoreProfile::biped(body);
    let shoulder = core.shoulder_seat(side);
    let width = 0.018 * body.build;
    let path = [
        (Vec2::new(side * core.waist.1.x * 0.78, 0.155), width),
        (Vec2::new(side * core.chest.upper.1.x * 0.77, 0.33), width),
        (Vec2::new(shoulder.x * 0.70, shoulder.y - 0.01), width),
    ];
    FittedShoulderLoop::fit(support, &path, 0.014, side)
}

/// A sampled support surface for a rigid back-mounted volume. The inner
/// face follows the wearer, while its rear remains a rounded authored shell.
struct BackMountedVolume {
    center: Vec2,
    radii: Vec2,
    depth: f32,
    back: [[f32; 9]; 9],
}

impl BackMountedVolume {
    fn fit(support: &crate::sdf::Sculpt, center: Vec2, radii: Vec2, depth: f32) -> Self {
        let back = std::array::from_fn(|row| {
            let y = center.y + (row as f32 / 4. - 1.) * radii.y;
            // At the neck or hem a bag can overhang the torso. Keep the last
            // real supported height along the actual back instead of inventing
            // a ray hit or assigning a species-specific neckline limit.
            let y = if torso_surface_hit(support, center.x, y, false).is_some() {
                y
            } else {
                let (mut inside, mut outside) = (center.y, y);
                for _ in 0..10 {
                    let mid = (inside + outside) * 0.5;
                    if torso_surface_hit(support, center.x, mid, false).is_some() {
                        inside = mid;
                    } else {
                        outside = mid;
                    }
                }
                inside
            };
            let middle = torso_surface(support, center.x, y, false).z;
            std::array::from_fn(|column| {
                let x = center.x + (column as f32 / 4. - 1.) * radii.x;
                torso_surface(support, x, y, false)
                    .z
                    .min(middle + depth * 0.25)
            })
        });
        Self {
            center,
            radii,
            depth,
            back,
        }
    }

    fn point(&self, at: Vec2, unit_depth: f32) -> Vec3 {
        let uv =
            ((at - self.center) / self.radii + Vec2::ONE).clamp(Vec2::ZERO, Vec2::splat(2.)) * 4.;
        let ix = (uv.x.floor() as usize).min(7);
        let iy = (uv.y.floor() as usize).min(7);
        let x = uv.x - ix as f32;
        let y = uv.y - iy as f32;
        let [a, b] =
            [iy, iy + 1].map(|row| self.back[row][ix] * (1. - x) + self.back[row][ix + 1] * x);
        let z = a * (1. - y) + b * y;
        // Compress only the broad inner shell by the thickness of its back
        // pad; the visible side and outer shell retain depth and curvature.
        let relief = unit_depth * if unit_depth > 0. { 0.009 } else { self.depth };
        at.extend(z + relief)
    }
}

/// A portable sack mounted to the actual retained back rather than a
/// creature-specific transform. All sewn details follow its fitted volume.
pub(super) fn back_accessory(
    p: &mut Parts,
    body: HumanoidBody,
    support: &crate::sdf::Sculpt,
    accessory: outfit::BackAccessory,
) {
    let outfit::BackAccessory::MinerSack {
        leather,
        stitch,
        metal,
    } = accessory;
    let center = Vec2::new(0., 0.255);
    let radii = Vec2::new(body.shoulder(1.).x * 0.76, 0.270);
    let fitted = BackMountedVolume::fit(support, center, radii, 0.175 * body.build);
    p.matte.blob_shaped(
        center.extend(0.),
        radii.extend(1.),
        7,
        0.,
        |at| fitted.point(at.truncate(), at.z),
        &|_, _| leather,
    );
    // The stitched seam follows the exact same folded outer surface.
    for i in 0..11 {
        let a = (i as f32 - 5.) * 0.171;
        let at = center + Vec2::Y * radii.y * a.sin();
        let seam = fitted.point(at, -a.cos()) - Vec3::Z * 0.002;
        let half = Vec3::X * radii.x * 0.074;
        p.matte
            .prism(seam - half, seam + half, 0.005, 0.005, 5, stitch, 0.);
    }
    // The cinch sits on the gathered upper leather rather than floating.
    let collar = fitted.point(center + Vec2::Y * radii.y * 0.82, -0.42);
    let neck = radii.x * 0.40;
    p.matte.blob(
        collar,
        Vec3::new(neck, radii.y * 0.16, neck),
        3,
        0.,
        leather * 1.12,
    );
    p.metal
        .torus(collar, Vec3::Y, neck * 0.94, 0.010, 15, 5, metal);
    for side in [-1., 1.] {
        if let Some(loop_) = sack_strap(body, support, side) {
            loop_.emit(&mut p.matte, leather * 0.62);
        }
    }
}

pub(super) fn spawn(
    kit: &mut Kit,
    details: GarmentDetails,
    body: HumanoidBody,
    hips: Entity,
    waist_support: &crate::sdf::Sculpt,
    support: Vec<PanelSupport>,
) {
    let b = body.build;
    let pelvis = body.pelvis_radii();
    match details.hip {
        Some(HipDecoration::Loincloth {
            cloth: red,
            edge,
            ring,
        }) => {
            // Support reconstruction and fitting run only on this cached mesh's miss.
            kit.drape(
                hips,
                Transform::IDENTITY,
                Drape::Skirt(0.4),
                "loincloth",
                |p| {
                    let support: Vec<_> = support
                        .into_iter()
                        .flat_map(PanelSupport::triangles)
                        .collect();
                    let folds = [1.0, -1.0].map(|front| panel_fold(&support, body, front));
                    for (front, fold) in [1.0, -1.0].into_iter().zip(&folds) {
                        fitted_panel(&mut p.matte, body, front, fold, red, edge);
                    }
                    let original_lower = original_ring_contact(body);
                    let down = Vec3::new(0.0, 1.0, -0.12).normalize();
                    let station =
                        -(original_lower - Vec3::new(0.0, 0.04, pelvis.z + 0.03)).dot(down);
                    let lower = original_lower + Vec3::Z * fold_shift(&folds[0], station);
                    if let Some(mount) = loincloth_ring_mount(body, waist_support, lower) {
                        p.metal
                            .torus(mount.center, mount.normal, 0.035, 0.01, 14, 4, ring);
                        if let Some([belt, tube]) = mount.hanger {
                            // Sewn leather tab meets the actual belt and loops into
                            // the upper tube. The ring itself remains rigid.
                            let along = (tube - belt).normalize();
                            let length = belt.distance(tube);
                            p.satin.extrude(
                                &[
                                    Vec2::new(-0.014, -0.003),
                                    Vec2::new(0.014, -0.003),
                                    Vec2::new(0.010, length + 0.004),
                                    Vec2::new(-0.010, length + 0.004),
                                ],
                                belt,
                                Vec3::X,
                                along,
                                0.006,
                                edge,
                            );
                        }
                    } else {
                        // A failed fit is visible and diagnosable, never a floating substitute.
                        warn!("Loincloth ring fit rejected for build {b}, lower={lower:?}");
                    }
                },
            );
        }

        Some(HipDecoration::RaggedApron { cloth: kilt, apron }) => {
            // Ragged strips of the kilt and a hanging leather apron.
            kit.drape(hips, Transform::IDENTITY, Drape::Skirt(0.3), "rags", |p| {
                tatters(
                    &mut p.matte,
                    Vec3::Y * -0.16,
                    Vec2::new(pelvis.x * 1.15, pelvis.z * 1.15),
                    16,
                    0.14,
                    0.03,
                    kilt,
                    11,
                );
                let mut support: Vec<_> = support
                    .into_iter()
                    .flat_map(PanelSupport::triangles)
                    .collect();
                // The same-drape tatters are real lower cloth too.
                support.extend(p.matte.surface_triangles());
                // Catch the top under the belt below its buckle. Keep the
                // worn lower edge at the original height as the root rises.
                let root = (BELT_BOTTOM_Y + BELT_CENTER_Y) * 0.5;
                let hem = -0.29 - root;
                let outline = [
                    Vec2::new(-0.08 * b, 0.0),
                    Vec2::new(0.08 * b, 0.0),
                    Vec2::new(0.072 * b, hem + 0.065),
                    Vec2::new(0.028 * b, hem + 0.018),
                    Vec2::new(-0.045 * b, hem),
                    Vec2::new(-0.069 * b, hem + 0.023),
                ];
                let origin = Vec3::new(0.0, root, pelvis.z + 0.035);
                let down = Vec3::new(0.0, 1.0, -0.1).normalize();
                let fold = pattern_fold(&support, &outline, origin, down, 0.012, 1.0);
                folded_extrusion(
                    &mut p.satin,
                    &outline,
                    origin,
                    down,
                    0.012,
                    apron,
                    1.0,
                    &fold,
                );
            });
        }
        Some(HipDecoration::Leaves { cloth: green, trim }) => {
            // Two layers of long leaves over the short skirt.
            kit.drape(
                hips,
                Transform::IDENTITY,
                Drape::Skirt(0.25),
                "leaves",
                |p| {
                    // Each leaf is pinned to the sculpted hips it hangs from.
                    let form = super::pelvis_shape(body);
                    for layer in 0..2 {
                        let count = 13 + layer * 3;
                        for k in 0..count {
                            let a = (k as f32 + layer as f32 * 0.5) / count as f32 * TAU;
                            let out = Vec3::new(a.sin(), 0.0, a.cos());
                            let root =
                                super::pelvis_surface(&form, 0.04 - layer as f32 * 0.09, out)
                                    + out * 0.006;
                            let dir = (Vec3::NEG_Y + out * 0.35).normalize();
                            let shade = 0.8 + 0.35 * rand(99, k + layer * 40);
                            leaf(
                                &mut p.matte,
                                root,
                                dir,
                                0.16 + 0.05 * rand(100, k),
                                0.045,
                                green.lerp(trim, 0.25 * layer as f32) * shade,
                            );
                        }
                    }
                },
            );
        }
        Some(HipDecoration::TornHem { length, cloth }) => {
            // Torn hems below the robe-skirt, and rags from the sleeves.
            let hem = Vec2::new(
                (0.208 + length * 0.045) * b * body.hips_width,
                (0.208 + length * 0.045) * 0.74 * b,
            );
            let build = |p: &mut Parts| {
                tatters(
                    &mut p.matte,
                    Vec3::Y * (0.06 - length),
                    hem,
                    22,
                    0.24,
                    0.035,
                    cloth,
                    21,
                );
            };
            if kit.rig.style == Style::Wraith {
                let tatters = kit.hip_garment(
                    hips,
                    Drape::Skirt(length),
                    "tatters",
                    Vec3::ONE,
                    skirt_motion::PanelFit::relief(skirt_motion::LegRelief::SHROUD, false)
                        .with_shin_mesh_contact(true),
                    build,
                );
                kit.rig.skirt_layers.push(tatters);
            } else {
                kit.drape(
                    hips,
                    Transform::IDENTITY,
                    Drape::Skirt(length + 0.24),
                    "tatters",
                    build,
                );
            }
        }
        Some(HipDecoration::HideTails { cloth, sides }) => {
            kit.drape_scaled(
                hips,
                Transform::IDENTITY,
                Drape::Skirt(0.36),
                "hide-tails",
                storybook_part(kit.rig.plan, J::Hips),
                |p| hide_tails(p, body, waist_support, cloth, sides),
            );
        }
        Some(HipDecoration::PickApron { hide, ink }) => {
            kit.drape_scaled(
                hips,
                Transform::IDENTITY,
                Drape::Skirt(0.335),
                "pick-apron",
                storybook_part(kit.rig.plan, J::Hips),
                |p| pick_apron(p, body, waist_support, hide, ink),
            );
        }
        Some(HipDecoration::TunicTatters { .. } | HipDecoration::BucklePouch { .. }) | None => {}
    }
    if let Some(trim) = details.shoulder_discs {
        // Bronze discs on the shoulders.
        for (grip, side) in [(GripSide::Left, 1.0f32), (GripSide::Right, -1.0)] {
            kit.fitted_arm_part(grip, &format!("disc{side}"), |p, support| {
                ornament_parts::fitted_shoulder_disc(p, support, side, b, trim);
            });
        }
    }

    if let Some(sleeve) = details.sleeve_tatters {
        for (fore, side) in [(J::ForeL, 1.0f32), (J::ForeR, -1.0)] {
            if let Some(joint) = kit.rig.joint(fore) {
                kit.attach(joint, Transform::IDENTITY, &format!("rags{side}"), |p| {
                    tatters(
                        &mut p.matte,
                        Vec3::Y * -0.06,
                        Vec2::new(0.055 * b, 0.055 * b),
                        6,
                        0.16,
                        0.024,
                        sleeve,
                        31 + side as u32,
                    );
                });
            }
        }
    }
}

/// A flat ribbon of cloth hanging from `top`, its end torn to a ragged point.
#[allow(clippy::too_many_arguments)]
fn strip(
    b: &mut Builder,
    top: Vec3,
    out: Vec3,
    across: Vec3,
    length: f32,
    width: f32,
    color: Vec3,
    seed: u32,
) {
    let flare = out.with_y(0.0).normalize_or(Vec3::Z);
    let sway = across * (rand(91, seed) - 0.5) * 0.04;
    let path = [
        top,
        top + Vec3::NEG_Y * length * 0.35 + flare * length * 0.08,
        top + Vec3::NEG_Y * length * 0.72 + flare * length * 0.14 + sway * 0.5,
        top + Vec3::NEG_Y * length + flare * length * 0.17 + sway,
    ];
    let ragged = 0.35 + 0.4 * rand(92, seed);
    let radii = [
        Vec2::new(width, 0.006),
        Vec2::new(width * 0.95, 0.006),
        Vec2::new(width * ragged, 0.005),
        Vec2::splat(0.002),
    ];
    b.tube_framed(
        &path,
        &radii,
        6,
        &|_, _, t| color * (1.0 - 0.22 * t),
        Some(across),
    );
}

/// A ring of torn hanging strips around an elliptical hem.
#[allow(clippy::too_many_arguments)]
fn tatters(
    b: &mut Builder,
    center: Vec3,
    radius: Vec2,
    count: u32,
    length: f32,
    width: f32,
    color: Vec3,
    seed: u32,
) {
    for k in 0..count {
        let a = (k as f32 + rand(93, seed + k) * 0.4) / count as f32 * TAU;
        let out = Vec3::new(a.sin(), 0.0, a.cos());
        let top = center + Vec3::new(a.sin() * radius.x, 0.0, a.cos() * radius.y);
        let across = Vec3::new(a.cos(), 0.0, -a.sin());
        let long = length * (0.55 + 0.6 * rand(94, seed + k));
        let shade = 0.82 + 0.3 * rand(95, seed + k);
        strip(b, top, out, across, long, width, color * shade, seed + k);
    }
}

/// Rigid hardware joins the fitted cloth to its actual waist support. Solve
/// for a diameter, not an arbitrary chord that would stretch the ring or leave
/// either end hanging in space. The tube stands 0.5mm off both contact anchors.
fn original_ring_contact(body: HumanoidBody) -> Vec3 {
    let cloth_normal = Vec3::new(0.0, 0.12, 1.0).normalize();
    Vec3::new(0.0, 0.025, body.pelvis_radii().z + 0.03 + 0.015 * 0.12) + cloth_normal * 0.006
}

struct RingMount {
    center: Vec3,
    normal: Vec3,
    hanger: Option<[Vec3; 2]>,
}

fn loincloth_ring_mount(
    body: HumanoidBody,
    waist: &crate::sdf::Sculpt,
    lower: Vec3,
) -> Option<RingMount> {
    let scale = storybook_part(Plan::Biped, J::Torso);
    let upper = |height: f32| {
        // Query in torso-local coordinates, then restore the actual joint offset.
        let unscaled_height = body.torso.y + (height - body.torso.y) / scale.y;
        let point = waist_parts::point(body, waist, unscaled_height, 0.0, 0.003);
        (point - body.torso) * scale + body.torso
    };
    // The belt band owns its supported height interval. A thicker equipped
    // torso may require a lower contact than the native garment, but the
    // ring must still bridge the same two actual surfaces at its fixed radius.
    let belt_height = |height: f32| body.torso.y + (height - body.torso.y) * scale.y;
    let mut low = belt_height(BELT_BOTTOM_Y);
    let mut high = belt_height(BELT_TOP_Y);
    if upper(low).distance(lower) > 0.07 {
        // When an outer garment pushes the cloth farther from the belt than
        // the diameter, a fitted leather hanger bridges the extra distance.
        // Its root is on the actual belt, not on an offset from the body.
        return ring_with_hanger(lower, upper(belt_height(BELT_CENTER_Y)));
    }
    if upper(high).distance(lower) < 0.07 {
        return None;
    }
    for _ in 0..24 {
        let middle = (low + high) * 0.5;
        if upper(middle).distance(lower) < 0.07 {
            low = middle;
        } else {
            high = middle;
        }
    }
    debug!(
        "Loincloth ring fitted: lower={lower:?}, upper={:?}",
        upper((low + high) * 0.5)
    );
    let (center, normal) = ring_from_diameter(lower, upper((low + high) * 0.5))?;
    Some(RingMount {
        center,
        normal,
        hanger: None,
    })
}

fn ring_with_hanger(lower: Vec3, belt: Vec3) -> Option<RingMount> {
    let direction = (belt - lower).try_normalize()?;
    if belt.distance(lower) <= 0.07 {
        return None;
    }
    let upper = lower + direction * 0.07;
    let (center, normal) = ring_from_diameter(lower, upper)?;
    Some(RingMount {
        center,
        normal,
        hanger: Some([belt, upper + normal * 0.0105]),
    })
}

fn ring_from_diameter(lower: Vec3, upper: Vec3) -> Option<(Vec3, Vec3)> {
    let span = upper - lower;
    if (span.length() - 0.07).abs() > 1e-5 {
        return None;
    }
    let normal = Vec3::X.cross(span).try_normalize()?;
    Some(((lower + upper) * 0.5 + normal * 0.0105, normal))
}

#[cfg(test)]
mod loincloth_ring_tests {
    use super::*;

    #[test]
    fn ring_diameter_preserves_radius_and_supported_endpoints() {
        let lower = Vec3::new(0.0, 0.025, 0.2);
        let direction = Vec3::new(0.0, 0.9, -0.4).normalize();
        let upper = lower + direction * 0.07;
        let (center, axis) = ring_from_diameter(lower, upper).unwrap();
        let contact_center = center - axis * 0.0105;
        assert!((contact_center.distance(lower) - 0.035).abs() < 1e-6);
        assert!((contact_center.distance(upper) - 0.035).abs() < 1e-6);
        assert!(axis.dot(direction).abs() < 1e-6);
        assert!((axis.length() - 1.0).abs() < 1e-6);
    }

    #[test]
    fn leather_hanger_bridges_extra_span_without_resizing_the_ring() {
        let lower = Vec3::new(0.0, 0.025, 0.24);
        let belt = Vec3::new(0.0, 0.07, 0.15);
        let mount = ring_with_hanger(lower, belt).unwrap();
        let [root, tube] = mount.hanger.unwrap();
        assert_eq!(root, belt);
        assert!((tube.distance(mount.center) - 0.035).abs() < 1e-6);
        assert!((tube.distance(lower + mount.normal * 0.0105) - 0.07).abs() < 1e-6);
        assert!(ring_with_hanger(lower, lower + Vec3::Y * 0.04).is_none());
    }

    #[test]
    fn ring_diameter_rejects_unsupported_span_without_resizing() {
        assert!(ring_from_diameter(Vec3::ZERO, Vec3::Y * 0.09).is_none());
    }
}

#[cfg(test)]
mod custom_buckle_tests {
    use super::*;

    #[test]
    fn custom_buckle_respects_explicit_pouch_and_waist_support() {
        for model in [CreatureModel::Human, CreatureModel::Orc] {
            for woman in [false, true] {
                for build in [0, 2] {
                    let look = Look::with_choice(
                        model,
                        42,
                        Some(Variant {
                            woman,
                            build,
                            ..default()
                        }),
                    );
                    let body = HumanoidBody::resolve(&look);
                    let mut outfit = Outfit::native(&look);
                    outfit.details.hip = Some(HipDecoration::BucklePouch {
                        metal: Vec3::ONE,
                        pouch: Vec3::new(0.1, 0.9, 0.3),
                    });
                    outfit.pouch = None;
                    let support = torso_shape(body, Some(TorsoMaterial::Leather), false);
                    let mut bundled = Parts::default();
                    emit_belt_static(&mut bundled, outfit, body, &support);
                    assert!(!bundled.satin.is_empty(), "bundled pouch positive control");
                    assert!(!bundled.metal.is_empty());
                    for point in bundled.metal.surface_triangles().flatten() {
                        assert!(
                            support.distance(point - body.torso) > -0.001,
                            "custom buckle penetrates support: {point:?}"
                        );
                    }
                    outfit.pouch = Some(super::super::super::outfit::Pouch {
                        color: Vec3::new(0.8, 0.2, 0.7),
                    });
                    let mut explicit = Parts::default();
                    emit_belt_static(&mut explicit, outfit, body, &support);
                    assert!(
                        explicit.satin.is_empty(),
                        "independent pouch suppresses bundled duplicate"
                    );
                    bundled.metal.assert_same_recipe(&explicit.metal);
                }
            }
        }
    }
}
