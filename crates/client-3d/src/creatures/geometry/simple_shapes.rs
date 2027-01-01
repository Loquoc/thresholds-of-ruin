use super::*;

/// Selects the actual surface finish for an articulated stone body.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum StoneFinish {
    Weathered,
    Carved,
}

impl StoneFinish {
    pub(super) fn for_model(model: CreatureModel) -> Self {
        match model {
            CreatureModel::MagicColossus => Self::Carved,
            _ => Self::Weathered,
        }
    }

    pub(super) fn emit(self, p: &mut Parts, center: Vec3, half: Vec3, color: Vec3, key: u64) {
        self.emit_on(p, center, half, color, key, false);
    }

    // The weathered Guardian retains its original material for an
    // equipped upper arm. Carved stone uses the same mineral surface
    // as the rest of its body, even at the fingers and sole.
    pub(super) fn emit_on(
        self,
        p: &mut Parts,
        center: Vec3,
        half: Vec3,
        color: Vec3,
        key: u64,
        weathered_metal: bool,
    ) {
        match self {
            Self::Carved => carved_stone(&mut p.stone, center, half, color, key),
            Self::Weathered => stone(
                if weathered_metal {
                    &mut p.metal
                } else {
                    &mut p.matte
                },
                center,
                half,
                color,
                key,
            ),
        }
    }
}

pub(super) fn carved_stone(b: &mut Builder, center: Vec3, half: Vec3, tint: Vec3, key: u64) {
    b.slab(center, half, Quat::IDENTITY, key, 0.06, &|dir, at| {
        let vein = (at.x * 37. + at.z * 21. + at.y * 53. + key as f32).sin();
        tint * (0.91 + dir.y * 0.09 + vein * 0.056)
    });
}

/// A weathered stone slab: softly bevelled mineral layers, weathering
/// and moss that settles on upward-facing surfaces.
pub(super) fn stone(b: &mut Builder, center: Vec3, half: Vec3, color: Vec3, key: u64) {
    let paint = |dir, at| stone_finish(color, key, dir, at);
    // Broad blocks can carry legible old fractures. Smaller joints retain
    // only the shared stone finish, not dense hairline decoration.
    if half.x < 0.14 || half.y < 0.12 {
        b.slab(center, half, Quat::IDENTITY, key, 0.06, &paint);
        return;
    }
    let mut slab = b.empty_like();
    slab.slab(center, half, Quat::IDENTITY, key, 0.06, &paint);
    // Preserve the original slab triangles and fit the accent separately:
    // no self-support, and no extra allocation for undecorated small blocks.
    let mut wear = b.empty_like();
    let side = if key.is_multiple_of(2) { 1.0 } else { -1.0 };
    stone_fracture(
        &mut wear,
        &slab,
        center,
        Vec3::X,
        Vec3::Z,
        Vec2::new(half.x, half.y),
        side,
        color,
        key,
    );
    if half.z >= 0.12 {
        stone_fracture(
            &mut wear,
            &slab,
            center,
            Vec3::Z,
            Vec3::X * side,
            Vec2::new(half.z, half.y),
            -side,
            color,
            key + 17,
        );
    }
    b.absorb(slab);
    b.absorb(wear);
}

/// Follow a jagged branching seam along a real slab face, in that face's
/// local horizontal/vertical frame. Resample its long chords so the fitted
/// ribbon remains seated on the irregular stone instead of spanning dents.
#[allow(clippy::too_many_arguments)]
fn stone_fracture(
    b: &mut Builder,
    support: &Builder,
    center: Vec3,
    right: Vec3,
    outward: Vec3,
    half: Vec2,
    side: f32,
    color: Vec3,
    key: u64,
) {
    let shift = (rand(key, 17) - 0.5) * 0.12;
    let at = |x: f32, y: f32| Vec2::new(side * (x + shift), y) * half;
    let root = at(0.76, 0.58);
    let split = at(0.57, 0.14);
    let main = [
        root,
        at(0.63, 0.41),
        split,
        at(0.70, -0.06),
        at(0.47, -0.25),
        at(0.39, -0.61),
    ];
    let branch = [split, at(0.81, -0.08), at(0.73, -0.35)];
    let surface = |uv: Vec2| {
        support
            .outer_surface(center + right * uv.x + Vec3::Y * uv.y, outward)
            .map(|point| (point, outward))
    };
    let sample = |path: &[Vec2]| {
        let mut points = vec![path[0]];
        for edge in path.windows(2) {
            let steps = (edge[0].distance(edge[1]) / 0.018).ceil().max(1.0) as usize;
            points.extend((1..=steps).map(|i| edge[0].lerp(edge[1], i as f32 / steps as f32)));
        }
        points
    };
    let width = (half.min_element() * 0.021).clamp(0.002, 0.0045);
    let pigment = color * Vec3::new(0.40, 0.44, 0.47);
    if super::face::try_surface_mark(b, &sample(&main), width, &surface, pigment) {
        super::face::try_surface_mark(b, &sample(&branch), width * 0.63, &surface, pigment);
    }
}

/// Continuous, keyed surface pigment. The slab's existing vertices carry
/// the mineral bands and moss together without a discontinuity. The same
/// weathering applies to large cracked blocks and small undecorated joints.
fn stone_finish(color: Vec3, key: u64, dir: Vec3, at: Vec3) -> Vec3 {
    use super::surface::pigment_edge;
    let seed = key as f32 * 1.7;
    let mineral = (at.x * 12.0 + at.z * 7.0 + seed).sin() * (at.y * 17.0 - at.z * 5.0 - seed).cos();
    let grain = (at.x * 23.0 + seed).sin() * (at.z * 19.0 - seed).cos()
        + (at.y * 29.0 + at.x * 7.0).sin() * 0.6;
    // Broad mottling and a crooked darker seam; keep the same block
    // silhouette and smooth the bands over the existing stone facets.
    let tone = color * (0.91 + 0.10 * mineral + 0.04 * grain);
    let strata = (at.y * 19.0 + at.x * 5.0 + at.z * 3.0 + 0.7 * mineral + seed).sin();
    let seam = 1.0 - pigment_edge(strata.abs(), 0.17, 0.14);
    let stone = tone.lerp(tone * Vec3::new(0.58, 0.65, 0.69), 0.65 * seam);
    let moss = Vec3::new(0.29, 0.43, 0.18) * (0.93 + 0.1 * mineral);
    let upper = pigment_edge(dir.y, 0.26, 0.25) * pigment_edge(grain, 0.48, 0.24);
    let sheltered = 0.65 * pigment_edge(dir.y, -0.25, 0.20) * pigment_edge(grain, 1.02, 0.22);
    stone.lerp(moss, upper.max(sheltered))
}

#[cfg(test)]
mod stone_tests {
    use super::*;

    #[test]
    fn carved_stone_preserves_narrow_slab_support() {
        let color = Vec3::new(0.74, 0.65, 0.51);
        // Structural support, not pigment, must survive the material
        // change. These dimensions span the existing thin armor slabs
        // and small articulated digit and ankle roots.
        for half in [
            Vec3::new(0.026, 0.057, 0.034),
            Vec3::new(0.036, 0.042, 0.062),
            Vec3::new(0.105, 0.045, 0.16),
            Vec3::new(0.085, 0.17, 0.085),
            Vec3::new(0.27, 0.061, 0.18),
        ] {
            for key in [1, 8, 9, 13, 45, 64] {
                let center = Vec3::new(0.02, -0.15, 0.1);
                let mut weathered = Builder::default();
                let mut carved = Builder::default();
                stone(&mut weathered, center, half, color, key);
                carved_stone(&mut carved, center, half, color, key);
                assert!(weathered.surface_triangles().eq(carved.surface_triangles()));
            }
        }
    }

    #[test]
    fn shared_stone_finish_changes_smoothly_without_changing_slab_geometry() {
        let color = Vec3::new(0.62, 0.58, 0.49);
        let mut dark = false;
        let mut mossy = false;
        for key in 1..=13 {
            for ix in -4..=4 {
                for iy in -4..=4 {
                    let at = Vec3::new(ix as f32 * 0.032, iy as f32 * 0.041, 0.12);
                    for dir in [Vec3::Y, Vec3::Z, Vec3::new(0.0, 0.5, 0.866)] {
                        let pigment = stone_finish(color, key, dir, at);
                        assert!(pigment.is_finite() && pigment.min_element() >= 0.0);
                        for axis in [Vec3::X, Vec3::Y, Vec3::Z] {
                            let nearby = stone_finish(color, key, dir, at + axis * 0.0001);
                            assert!(pigment.distance(nearby) < 0.025);
                        }
                        dark |= pigment.length() < color.length() * 0.8;
                        mossy |= pigment.y > pigment.x + 0.06;
                    }
                }
            }
        }
        assert!(dark && mossy, "stone must retain weathering and moss");
        let (center, half) = (Vec3::Y * 0.3, Vec3::new(0.27, 0.27, 0.17));
        let mut base = Builder::default();
        base.slab(center, half, Quat::IDENTITY, 2, 0.06, &|_, _| color);
        let mut weathered = Builder::default();
        stone(&mut weathered, center, half, color, 2);
        let base_count = base.surface_triangles().count();
        assert!(base
            .surface_triangles()
            .eq(weathered.surface_triangles().take(base_count)));
        let total = weathered.surface_triangles().count();
        assert!((base_count + 12..base_count + 200).contains(&total));
        // Thin shoulder bands and small joints cannot carry a legible
        // fracture at play scale: their retained slab is paint-only.
        let mut trim_base = Builder::default();
        let mut trim_weathered = Builder::default();
        let trim_half = Vec3::new(0.32, 0.10, 0.19);
        trim_base.slab(center, trim_half, Quat::IDENTITY, 3, 0.06, &|_, _| color);
        stone(&mut trim_weathered, center, trim_half, color, 3);
        assert!(trim_base
            .surface_triangles()
            .eq(trim_weathered.surface_triangles()));
        // The front seam is fitted to actual emitted stone, not a nominal slab.
        let mut seam = Builder::default();
        stone_fracture(
            &mut seam,
            &base,
            center,
            Vec3::X,
            Vec3::Z,
            Vec2::new(half.x, half.y),
            1.0,
            color,
            2,
        );
        assert!(seam.surface_triangles().count() > 12);
        for point in seam.surface_triangles().flatten() {
            let support = base
                .outer_surface(Vec3::new(point.x, point.y, center.z), Vec3::Z)
                .unwrap();
            assert!((0.001..0.0035).contains(&(point.z - support.z)));
        }
        let mut missing = Builder::default();
        assert!(!super::super::face::try_surface_mark(
            &mut missing,
            &[Vec2::ZERO, Vec2::X],
            0.003,
            &|_| None,
            color,
        ));
        assert!(missing.surface_triangles().next().is_none());
    }
}

/// A fist: a palm, four fingers curled under at the knuckles, and a thumb
/// wrapped across. `side` is +1 for the left hand, -1 for the right; `b`
/// scales it with the body.
pub(super) fn fist(p: &mut Parts, at: Vec3, side: f32, b: f32, color: Vec3) {
    fist_surface(&mut p.matte, at, side, b, color);
}

pub(super) fn fist_surface(surface: &mut Builder, at: Vec3, side: f32, b: f32, color: Vec3) {
    // The arm hangs with the palm toward the thigh (toward -side on x):
    // the knuckles run front to back, the fingers curl in toward the body,
    // and the thumb sits at the front, wrapping over them.
    let inward = -side;
    surface.blob(at, Vec3::new(0.03, 0.05, 0.044) * b, 2, 0.0, color);
    for k in 0..4 {
        let z = (1.5 - k as f32) * 0.019 * b;
        let knuckle = at + Vec3::new(side * 0.004, -0.036 * b, z);
        let r = (0.0115 - k as f32 * 0.0008) * b;
        rounded_digit(
            surface,
            &fist_finger_path(knuckle, at, inward, b),
            &[(r, r), (r, r), (r * 0.95, r * 0.95), (r * 0.8, r * 0.8)],
            color * (0.97 - k as f32 * 0.01),
        );
    }
    let base = at + Vec3::new(inward * 0.012, -0.004, 0.03) * b;
    rounded_digit(
        surface,
        &[
            base,
            base + Vec3::new(inward * 0.014, -0.02, 0.016) * b,
            base + Vec3::new(inward * 0.03, -0.032, 0.004) * b,
        ],
        &[
            (0.014 * b, 0.014 * b),
            (0.012 * b, 0.012 * b),
            (0.01 * b, 0.01 * b),
        ],
        color,
    );
}

/// A free hand with separated long fingers: a relaxed casting palm or an
/// undead reaching claw. Held props retain the existing closed grip.
pub(super) fn open_hand(p: &mut Parts, at: Vec3, side: f32, build: f32, color: Vec3, claw: bool) {
    open_hand_surface(&mut p.matte, at, side, build, color, claw);
}

pub(super) fn open_hand_surface(
    surface: &mut Builder,
    at: Vec3,
    side: f32,
    build: f32,
    color: Vec3,
    claw: bool,
) {
    let inward = -side;
    surface.blob(at, Vec3::new(0.027, 0.045, 0.044) * build, 2, 0.0, color);
    for finger in 0..4 {
        let spread = (1.5 - finger as f32) * 0.021;
        let short = [0.012, 0.0, 0.006, 0.023][finger];
        let root = at + open_finger_root(side, spread) * build;
        let radius = (0.011 - finger as f32 * 0.00065) * build;
        rounded_digit(
            surface,
            &[
                root,
                at + Vec3::new(0.0, -0.071 + short * 0.4, spread * 1.15) * build,
                at + Vec3::new(inward * 0.012, -0.103 + short, spread * 1.35) * build,
                at + Vec3::new(
                    inward * if claw { 0.035 } else { 0.018 },
                    -0.112 + short + if claw { 0.012 } else { 0.0 },
                    spread * 1.4,
                ) * build,
            ],
            &[
                (radius, radius),
                (radius, radius),
                (radius * 0.83, radius * 0.83),
                (radius * 0.55, radius * 0.55),
            ],
            color,
        );
    }
    rounded_digit(
        surface,
        &[
            at + Vec3::new(inward * 0.014, 0.0, 0.029) * build,
            at + Vec3::new(inward * 0.027, -0.015, 0.057) * build,
            at + Vec3::new(inward * 0.029, -0.042, 0.069) * build,
        ],
        &[
            (0.014 * build, 0.014 * build),
            (0.012 * build, 0.012 * build),
            (0.008 * build, 0.008 * build),
        ],
        color,
    );
}

/// Roll the last ring into a rounded pad ending at the authored grip or
/// gesture point. Keep the pad within the last segment even on hooked claws.
fn rounded_digit(b: &mut Builder, path: &[Vec3], radii: &[(f32, f32)], color: Vec3) {
    // Four authored knots at most, plus two rings for the cap.
    assert!((2..=4).contains(&path.len()));
    assert_eq!(path.len(), radii.len());
    let last = path.len() - 1;
    let tip = path[last];
    let span = tip - path[last - 1];
    let axis = span.normalize();
    let radius = radii[last];
    let depth = radius.0.max(radius.1).min(span.length() * 0.45);
    let mut centers = [tip; 6];
    let mut sections = [(0.0, 0.0); 6];
    centers[..last].copy_from_slice(&path[..last]);
    sections[..=last].copy_from_slice(radii);
    // A 45-degree ring softens the transition into the zero-radius pole.
    let diagonal = std::f32::consts::FRAC_1_SQRT_2;
    centers[last] = tip - axis * depth;
    centers[last + 1] = tip - axis * depth * (1.0 - diagonal);
    sections[last + 1] = (radius.0 * diagonal, radius.1 * diagonal);
    tube(b, &centers[..=last + 2], &sections[..=last + 2], color);
}

/// Four elliptical cap rings extending from an authored profile endpoint
/// to a pole. The adjoining tube supplies the full-radius endpoint ring.
/// Emit in reverse for a start cap. The shared shoulder/hip or stalk pivot
/// stays at the original ring rather than moving with its rounded end.
pub(super) fn profile_cap(
    center: Vec3,
    outward: Vec3,
    radius: Vec2,
    depth: f32,
) -> [(Vec3, Vec2); 4] {
    std::array::from_fn(|i| {
        let angle = (i + 1) as f32 * FRAC_PI_2 / 4.0;
        (
            center + outward * depth * angle.sin(),
            radius * angle.cos().max(0.0),
        )
    })
}

/// Tufts of hair or fur: `count` tapered strands rising from around a
/// crown at `center`, swept along `sweep` and drooping at the tips. The
/// same strands make a fringe, a mane or a beard.
pub(super) fn hair_tufts(
    p: &mut Parts,
    center: Vec3,
    radius: f32,
    count: u32,
    sweep: Vec3,
    color: Vec3,
    seed: u64,
) {
    let sweep = sweep.normalize_or(Vec3::Z);
    for k in 0..count {
        let a = k as f32 / count as f32 * TAU + rand(seed, k) * 0.5;
        let root = center
            + Vec3::new(
                a.cos() * radius * 0.7,
                rand(seed, k + 50) * 0.02,
                a.sin() * radius * 0.7,
            );
        let out = (Vec3::new(a.cos(), 0.1, a.sin()) * 0.6 + sweep).normalize();
        let length = radius * (0.7 + rand(seed, k + 100) * 0.4);
        let w = radius * (0.36 + rand(seed, k + 150) * 0.1);
        // Each lock lies along the head, lifting a little before it falls.
        let pigment = color * (0.92 + rand(seed, k + 200) * 0.16);
        p.matte.tube_framed_gradient(
            &[
                root,
                root + out * length * 0.5 + Vec3::Y * length * 0.05,
                root + out * length - Vec3::Y * length * 0.45,
            ],
            &[
                Vec2::new(w, w * 0.6),
                Vec2::new(w * 0.8, w * 0.5),
                Vec2::splat(0.003),
            ],
            10,
            [pigment; 2],
            Vec3::X,
        );
    }
}

/// A smooth tube of one colour through `path` with elliptical `radii`.
pub(super) fn tube(b: &mut Builder, path: &[Vec3], radii: &[(f32, f32)], color: Vec3) {
    // Most authored limbs, digits and feather ridges have short paths. Keep
    // this representation-only conversion bounded on the stack; long paths
    // retain the existing heap conversion without changing sampling policy.
    const INLINE_RADII: usize = 32;
    if radii.len() <= INLINE_RADII {
        let mut converted = [Vec2::ZERO; INLINE_RADII];
        for (out, &(x, z)) in converted.iter_mut().zip(radii) {
            *out = Vec2::new(x, z);
        }
        b.tube_uniform(path, &converted[..radii.len()], 10, color);
        return;
    }
    let radii: Vec<Vec2> = radii.iter().map(|(x, z)| Vec2::new(*x, *z)).collect();
    b.tube_uniform(path, &radii, 10, color);
}

/// A soft leaf-shaped feather from `root`, curving outward along `out`
/// and drooping as it goes; flat, broad in the middle, pointed at the tip.
pub(super) fn feather(p: &mut Parts, root: Vec3, out: Vec3, length: f32, width: f32, color: Vec3) {
    let down = Vec3::NEG_Y;
    let path = [
        root,
        root + out * length * 0.22 + down * length * 0.25,
        root + out * length * 0.34 + down * length * 0.6,
        root + out * length * 0.38 + down * length,
    ];
    let w = width * 0.5;
    let radii = [
        Vec2::new(w * 0.4, 0.006),
        Vec2::new(w, 0.01),
        Vec2::new(w * 0.62, 0.007),
        Vec2::new(0.002, 0.002),
    ];
    p.matte
        .tube_framed_gradient(&path, &radii, 6, [color, color * 0.82], Vec3::X);
}

/// Eyes with whites, a coloured iris, a pupil and a catchlight, set a
/// little forward of `center` on either side.
pub(super) fn cartoon_eyes(p: &mut Parts, center: Vec3, spread: f32, size: f32, iris: Vec3) {
    for side in [-1.0f32, 1.0] {
        let at = center + Vec3::X * side * spread;
        p.matte.blob(
            at,
            Vec3::new(size * 1.55, size * 1.75, size * 1.0),
            0,
            0.0,
            Vec3::new(0.95, 0.94, 0.9),
        );
        p.matte.blob(
            at + Vec3::new(0.0, 0.0, size * 0.62),
            Vec3::new(size * 1.0, size * 1.1, size * 0.5),
            0,
            0.0,
            iris,
        );
        p.matte.blob(
            at + Vec3::new(0.0, 0.0, size * 0.92),
            Vec3::new(size * 0.55, size * 0.62, size * 0.25),
            0,
            0.0,
            DARK,
        );
        p.matte.blob(
            at + Vec3::new(size * 0.35, size * 0.42, size * 1.05),
            Vec3::splat(size * 0.22),
            0,
            0.0,
            Vec3::splat(1.6),
        );
    }
}

/// Closed horizontal trim uses a periodic frame without coincident end caps.
pub(super) fn closed_ring(b: &mut Builder, points: &[Vec3], width: f32, color: Vec3) {
    // Callers supply the closing sample. Reuse the first frame exactly instead
    // of generating two caps and inconsistent one-sided endpoint tangents.
    let count = points.len() - 1;
    assert!(count >= 3 && points[0].distance(points[count]) < 0.00001);
    let vertex = |i: usize, j: usize| {
        let i = i % count;
        let tangent = (points[(i + 1) % count] - points[(i + count - 1) % count]).normalize();
        let across = Vec3::Y.cross(tangent).normalize();
        let up = across.cross(tangent).normalize();
        let angle = (j % 10) as f32 * TAU / 10.0;
        let normal = across * angle.cos() + up * angle.sin();
        (points[i] + normal * width, normal)
    };
    for i in 0..count {
        for j in 0..10 {
            let q = [
                vertex(i, j),
                vertex(i + 1, j),
                vertex(i + 1, j + 1),
                vertex(i, j + 1),
            ];
            for ids in [[0, 1, 2], [0, 2, 3]] {
                b.tri_smooth(ids.map(|k| q[k].0), ids.map(|k| q[k].1), [color; 3]);
            }
        }
    }
}

/// A brim is an annulus around a head opening, never a flattened solid
/// ellipsoid through the scalp. Its outer width is independent of crown fit.
pub(super) fn annular_brim(
    b: &mut Builder,
    y: f32,
    inner: Vec2,
    outer: Vec2,
    forward: f32,
    color: Vec3,
) {
    let point = |col: usize, outside: bool, top: bool| {
        let a = col as f32 * TAU / 64.0;
        let radius = if outside { outer } else { inner };
        Vec3::new(
            a.sin() * radius.x,
            y + if top { 0.006 } else { -0.006 },
            a.cos() * radius.y - 0.012 + if outside { forward } else { 0.0 },
        )
    };
    for col in 0..64 {
        for top in [false, true] {
            let q = [
                point(col, false, top),
                point(col, true, top),
                point(col + 1, true, top),
                point(col + 1, false, top),
            ];
            b.quad_out(q, Vec3::Y * (y + if top { -0.02 } else { 0.02 }), color);
        }
        for outside in [false, true] {
            let q = [
                point(col, outside, false),
                point(col + 1, outside, false),
                point(col + 1, outside, true),
                point(col, outside, true),
            ];
            let center = Vec3::new(0.0, y, -0.012);
            b.quad_out(
                q,
                if outside {
                    center
                } else {
                    q[0] + q[2] - center
                },
                color,
            );
        }
    }
}

fn fist_finger_path(knuckle: Vec3, at: Vec3, inward: f32, build: f32) -> [Vec3; 4] {
    [
        fist_finger_root(knuckle, at, build),
        knuckle + Vec3::new(inward * 0.018, -0.022, 0.0) * build,
        knuckle + Vec3::new(inward * 0.036, -0.012, 0.0) * build,
        knuckle + Vec3::new(inward * 0.036, 0.008, 0.0) * build,
    ]
}

fn fist_finger_root(knuckle: Vec3, at: Vec3, build: f32) -> Vec3 {
    at + seated_finger_root(knuckle - at, 0.014 * build, 0.5)
}

/// Seat only the proximal cap in the narrowing palm. Distal controls belong
/// to the pose recipe, so a shared fit adjustment never relocates a grip.
fn seated_finger_root(authored: Vec3, lift: f32, spread: f32) -> Vec3 {
    Vec3::new(authored.x, authored.y + lift, authored.z * spread)
}

fn open_finger_root(side: f32, spread: f32) -> Vec3 {
    // Begin inside the palm rather than on its narrowing lower edge. Only
    // the proximal root moves: the separated fingers keep their authored
    // knuckles, lengths and relaxed/clawed tips, and held-prop grips are separate.
    seated_finger_root(Vec3::new(side * 0.003, -0.034, spread), 0.012, 0.7)
}

#[cfg(test)]
mod hand_root_tests {
    use super::*;

    #[test]
    fn rounded_digit_keeps_terminal_extent_and_valid_triangles() {
        for smooth in [false, true] {
            for build in [0.7, 1.0, 1.4] {
                for axis in [Vec3::X, Vec3::NEG_Y, Vec3::new(1.0, -2.0, 3.0).normalize()] {
                    let tip = axis * 0.04 * build;
                    let radius = 0.008 * build;
                    let mut part = Parts::default();
                    part.matte.smooth = smooth;
                    rounded_digit(
                        &mut part.matte,
                        &[Vec3::ZERO, tip],
                        &[(radius, radius), (radius, radius)],
                        Vec3::ONE,
                    );
                    let triangles: Vec<_> = part.matte.surface_triangles().collect();
                    assert!(!triangles.is_empty());
                    let mut pole_found = false;
                    let mut rounded_ring_found = false;
                    for triangle in triangles {
                        assert!(
                            (triangle[1] - triangle[0])
                                .cross(triangle[2] - triangle[0])
                                .length()
                                > 1e-10
                        );
                        for point in triangle {
                            assert!(point.is_finite());
                            let along = (point - tip).dot(axis);
                            assert!(along <= 1e-6, "rounding must not lengthen the digit");
                            pole_found |= point.distance(tip) < 1e-6;
                            let radial = (point - axis * point.dot(axis)).length();
                            rounded_ring_found |= along < -radius * 0.1
                                && along > -radius * 0.5
                                && radial > radius * 0.5
                                && radial < radius * 0.9;
                        }
                    }
                    assert!(pole_found && rounded_ring_found);
                }
            }
        }
    }

    #[test]
    fn thumb_rounding_stays_bounded_on_bent_paths() {
        for smooth in [false, true] {
            for side in [-1.0, 1.0] {
                for build in [0.7, 1.0, 1.4] {
                    let path = [
                        Vec3::new(-side * 0.014, 0.0, 0.029) * build,
                        Vec3::new(-side * 0.027, -0.015, 0.057) * build,
                        Vec3::new(-side * 0.029, -0.042, 0.069) * build,
                    ];
                    let tip = path[2];
                    let axis = (tip - path[1]).normalize();
                    let mut digit = Parts::default();
                    digit.matte.smooth = smooth;
                    rounded_digit(
                        &mut digit.matte,
                        &path,
                        &[
                            (0.014 * build, 0.014 * build),
                            (0.012 * build, 0.012 * build),
                            (0.008 * build, 0.008 * build),
                        ],
                        Vec3::ONE,
                    );
                    for triangle in digit.matte.surface_triangles() {
                        assert!(
                            (triangle[1] - triangle[0])
                                .cross(triangle[2] - triangle[0])
                                .length()
                                > 1e-10
                        );
                        for point in triangle {
                            assert!(point.is_finite());
                            assert!(
                                (point - tip).dot(axis) <= 1e-6,
                                "thumb exceeds authored terminal plane"
                            );
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn open_thumb_tip_is_rounded_without_extending_authored_length() {
        for smooth in [false, true] {
            for side in [-1.0, 1.0] {
                for build in [0.7, 1.0, 1.4] {
                    let tip = Vec3::new(-side * 0.029, -0.042, 0.069) * build;
                    let previous = Vec3::new(-side * 0.027, -0.015, 0.057) * build;
                    let axis = (tip - previous).normalize();
                    let mut hand = Parts::default();
                    hand.matte.smooth = smooth;
                    open_hand(&mut hand, Vec3::ZERO, side, build, Vec3::ONE, false);
                    let planar = hand
                        .matte
                        .surface_triangles()
                        .filter(|triangle| {
                            triangle.iter().any(|point| point.distance(tip) < 1e-6)
                                && triangle
                                    .iter()
                                    .all(|point| (*point - tip).dot(axis).abs() < 1e-6)
                                && (triangle[1] - triangle[0])
                                    .cross(triangle[2] - triangle[0])
                                    .length()
                                    > 1e-8
                        })
                        .count();
                    assert_eq!(planar, 0, "thumb tip must not end in a flat cut disk");
                }
            }
        }
    }

    fn assert_rounded_tip(hand: &Builder, previous: Vec3, tip: Vec3) {
        let axis = (tip - previous).normalize();
        let mut count = 0;
        for triangle in hand.surface_triangles() {
            if triangle.iter().any(|p| p.distance(tip) < 1e-6) {
                let normal = (triangle[1] - triangle[0])
                    .cross(triangle[2] - triangle[0])
                    .normalize();
                let slope = normal.dot(axis);
                assert!(
                    (0.6..0.999).contains(&slope),
                    "flat or inverted tip at {tip:?}: {slope}"
                );
                count += 1;
            }
        }
        assert!(count >= 6, "missing fingertip fan at {tip:?}");
    }

    #[test]
    fn fist_finger_caps_are_embedded_without_moving_the_grip() {
        for smooth in [false, true] {
            for side in [-1.0, 1.0] {
                for build in [0.7, 1.0, 1.4] {
                    let at = Vec3::new(0.1, 0.2, -0.1);
                    let mut palm = Parts::default();
                    palm.matte.smooth = smooth;
                    palm.matte
                        .blob(at, Vec3::new(0.03, 0.05, 0.044) * build, 2, 0.0, Vec3::ONE);
                    let prefix = palm.matte.surface_triangles().count();
                    let mut hand = Parts::default();
                    hand.matte.smooth = smooth;
                    fist(&mut hand, at, side, build, Vec3::ONE);
                    let thumb = at + Vec3::new(-side * 0.012, -0.004, 0.03) * build;
                    assert_rounded_tip(
                        &hand.matte,
                        thumb + Vec3::new(-side * 0.014, -0.02, 0.016) * build,
                        thumb + Vec3::new(-side * 0.03, -0.032, 0.004) * build,
                    );
                    assert_eq!(
                        hand.matte
                            .surface_triangles()
                            .take(prefix)
                            .collect::<Vec<_>>(),
                        palm.matte.surface_triangles().collect::<Vec<_>>(),
                        "palm geometry remains unchanged"
                    );
                    for finger in 0..4 {
                        let knuckle = at
                            + Vec3::new(
                                side * 0.004,
                                -0.036 * build,
                                (1.5 - finger as f32) * 0.019 * build,
                            );
                        let path = fist_finger_path(knuckle, at, -side, build);
                        for (actual, expected) in path[1..].iter().zip([
                            Vec3::new(-side * 0.018, -0.022, 0.0),
                            Vec3::new(-side * 0.036, -0.012, 0.0),
                            Vec3::new(-side * 0.036, 0.008, 0.0),
                        ]) {
                            assert!(
                                actual.distance(knuckle + expected * build) < 1e-6,
                                "all authored curled grip controls stay fixed"
                            );
                        }
                        let root = path[0];
                        let caps: Vec<_> = hand
                            .matte
                            .surface_triangles()
                            .skip(prefix)
                            .filter(|triangle| {
                                triangle.iter().any(|point| point.distance(root) < 1e-6)
                            })
                            .flatten()
                            .collect();
                        assert!(caps.len() >= 30);
                        for point in caps {
                            let ray = point - at;
                            let surface = palm
                                .matte
                                .outer_surface(at, ray.normalize())
                                .expect("palm surface");
                            assert!(point.distance(at) < surface.distance(at) - 0.0005 * build,
                                "fist finger {finger} smooth {smooth} build {build}: root cap protrudes {} mm",
                                (point.distance(at)-surface.distance(at))*1000.0);
                        }
                        let tip = knuckle + Vec3::new(-side * 0.036, 0.008, 0.0) * build;
                        assert_rounded_tip(&hand.matte, path[2], tip);
                        assert!(
                            hand.matte
                                .surface_triangles()
                                .flatten()
                                .any(|point| point.distance(tip) < 1e-6),
                            "curled grip endpoint must not move"
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn open_hand_preserves_authored_fingertips_and_uniform_scaling() {
        for side in [-1.0, 1.0] {
            for claw in [false, true] {
                let mut unit = Parts::default();
                open_hand(&mut unit, Vec3::ZERO, side, 1.0, Vec3::ONE, claw);
                let expected: Vec<_> = unit.matte.surface_triangles().flatten().collect();
                for build in [0.7, 1.0, 1.4] {
                    let at = Vec3::new(0.1, 0.2, -0.1);
                    let mut hand = Parts::default();
                    open_hand(&mut hand, at, side, build, Vec3::ONE, claw);
                    let points: Vec<_> = hand.matte.surface_triangles().flatten().collect();
                    assert_eq!(points.len(), expected.len());
                    for (actual, unit) in points.iter().zip(&expected) {
                        assert!((*actual - (at + *unit * build)).length() < 1e-6);
                    }
                    for (finger, short) in [0.012, 0.0, 0.006, 0.023].into_iter().enumerate() {
                        let tip = at
                            + Vec3::new(
                                -side * if claw { 0.035 } else { 0.018 },
                                -0.112 + short + if claw { 0.012 } else { 0.0 },
                                (1.5 - finger as f32) * 0.021 * 1.4,
                            ) * build;
                        let previous = at
                            + Vec3::new(
                                -side * 0.012,
                                -0.103 + short,
                                (1.5 - finger as f32) * 0.021 * 1.35,
                            ) * build;
                        assert_rounded_tip(&hand.matte, previous, tip);
                        assert!(
                            points.iter().any(|point| point.distance(tip) < 1e-6),
                            "authored fingertip cap center is unchanged"
                        );
                    }
                    let thumb_tip = at + Vec3::new(-side * 0.029, -0.042, 0.069) * build;
                    assert!(points.iter().any(|point| point.distance(thumb_tip) < 1e-6));
                }
            }
        }
    }

    #[test]
    fn open_finger_caps_are_embedded_in_the_emitted_palm() {
        for smooth in [false, true] {
            for side in [-1.0, 1.0] {
                for build in [0.7, 1.0, 1.4] {
                    for claw in [false, true] {
                        let at = Vec3::new(0.1, 0.2, -0.1);
                        let mut palm = Parts::default();
                        palm.matte.smooth = smooth;
                        palm.matte.blob(
                            at,
                            Vec3::new(0.027, 0.045, 0.044) * build,
                            2,
                            0.0,
                            Vec3::ONE,
                        );
                        let prefix = palm.matte.surface_triangles().count();
                        let mut hand = Parts::default();
                        hand.matte.smooth = smooth;
                        open_hand(&mut hand, at, side, build, Vec3::ONE, claw);
                        for finger in 0..4 {
                            let root =
                                at + open_finger_root(side, (1.5 - finger as f32) * 0.021) * build;
                            let caps: Vec<_> = hand
                                .matte
                                .surface_triangles()
                                .skip(prefix)
                                .filter(|triangle| {
                                    triangle.iter().any(|point| point.distance(root) < 1e-6)
                                })
                                .flatten()
                                .collect();
                            assert!(caps.len() >= 30, "find actual capped finger root");
                            for point in caps {
                                let ray = point - at;
                                let surface = palm
                                    .matte
                                    .outer_surface(at, ray.normalize())
                                    .expect("palm surface");
                                assert!(point.distance(at) < surface.distance(at) - 0.0005 * build,
                                    "finger {finger}, smooth {smooth}, side {side}, build {build}: root cap protrudes by {} mm",
                                    (point.distance(at)-surface.distance(at))*1000.0);
                            }
                        }
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tube_radii_tests {
    use super::*;
    fn heap_tube(b: &mut Builder, path: &[Vec3], radii: &[(f32, f32)], color: Vec3) {
        let radii: Vec<Vec2> = radii.iter().map(|(x, z)| Vec2::new(*x, *z)).collect();
        b.tube_uniform(path, &radii, 10, color);
    }

    fn fixture(n: usize) -> (Vec<Vec3>, Vec<(f32, f32)>) {
        let path = (0..n)
            .map(|i| {
                Vec3::new(
                    (i as f32 * 0.2).sin() * 0.02,
                    i as f32 * 0.03,
                    (i as f32 * 0.15).cos() * 0.01,
                )
            })
            .collect();
        let radii = (0..n)
            .map(|i| {
                let r = if i + 1 == n {
                    0.0
                } else {
                    0.015 + i as f32 * 0.0001
                };
                (r, r * 0.7)
            })
            .collect();
        (path, radii)
    }
    #[test]
    fn inline_and_heap_conversions_preserve_tube_recipe() {
        for n in [0, 1, 2, 4, 17, 31, 32, 33, 64] {
            let (path, radii) = fixture(n);
            for smooth in [false, true] {
                for sides_mul in [1, 2] {
                    let mut actual = Builder::default();
                    actual.smooth = smooth;
                    actual.sides_mul = sides_mul;
                    let mut expected = Builder::default();
                    expected.smooth = smooth;
                    expected.sides_mul = sides_mul;
                    tube(&mut actual, &path, &radii, Vec3::new(0.2, 0.3, 0.4));
                    heap_tube(&mut expected, &path, &radii, Vec3::new(0.2, 0.3, 0.4));
                    actual.assert_same_recipe(&expected);
                    let bits = |b: &Builder| {
                        b.surface_triangles()
                            .flatten()
                            .map(|p| p.to_array().map(f32::to_bits))
                            .collect::<Vec<_>>()
                    };
                    assert_eq!(bits(&actual), bits(&expected));
                }
            }
        }
    }
    #[test]
    #[ignore = "manual tube recipe construction benchmark, not final mesh or GPU timing"]
    fn measure_inline_radius_conversion() {
        use std::{hint::black_box, time::Instant};
        for n in [4, 17, 33] {
            let (path, radii) = fixture(n);
            type Emit = fn(&mut Builder, &[Vec3], &[(f32, f32)], Vec3);
            let measure = |emit: Emit| {
                let start = Instant::now();
                for _ in 0..200 {
                    let mut b = Builder::default();
                    emit(
                        black_box(&mut b),
                        black_box(&path),
                        black_box(&radii),
                        Vec3::ONE,
                    );
                    black_box(b);
                }
                start.elapsed().as_nanos()
            };
            for round in 0..10 {
                let (old, new) = if round % 2 == 0 {
                    (measure(heap_tube), measure(tube))
                } else {
                    let new = measure(tube);
                    (measure(heap_tube), new)
                };
                println!("tube n={n} round={round} original_ns={old} resolved_ns={new}");
            }
        }
    }
}

/// A faceted crystal with a narrow luminous tip. All three sections share
/// the same axis and station rings; only the exterior root needs a closing
/// cap. A material boundary is not a second physical surface.
pub(super) fn ice_shard(p: &mut Parts, root: Vec3, tip: Vec3, width: f32, color: Vec3) {
    let axis = (tip - root).normalize_or_zero();
    if axis == Vec3::ZERO || !width.is_finite() || width <= 0.0 {
        return;
    }
    const SIDES: usize = 6;
    let (across, forward) = crate::props::basis(axis);
    let ring = |center: Vec3, radius: f32| -> [Vec3; SIDES] {
        std::array::from_fn(|k| {
            let angle = k as f32 * TAU / SIDES as f32;
            let (sin, cos) = angle.sin_cos();
            center + (across * cos + forward * sin) * radius
        })
    };
    let shoulder = root.lerp(tip, 0.68);
    let cap = root.lerp(tip, 0.90);
    let low = ring(root, width * 0.55);
    let middle = ring(shoulder, width);
    let high = ring(cap, width * 0.30);
    let lower_inside = (root + shoulder) * 0.5;
    let upper_inside = (shoulder + cap) * 0.5;
    let cap_inside = (cap + tip) * 0.5;
    for k in 0..SIDES {
        let next = (k + 1) % SIDES;
        p.satin.quad_out(
            [low[k], low[next], middle[next], middle[k]],
            lower_inside,
            color,
        );
        p.satin
            .tri_out([root, low[k], low[next]], lower_inside, color);
    }
    for k in 0..SIDES {
        let next = (k + 1) % SIDES;
        p.satin.quad_out(
            [middle[k], middle[next], high[next], high[k]],
            upper_inside,
            color * 1.15,
        );
    }
    for k in 0..SIDES {
        let next = (k + 1) % SIDES;
        p.glow
            .tri_out([high[k], high[next], tip], cap_inside, Vec3::ONE);
    }
}

#[cfg(test)]
mod crystal_tests {
    use super::*;
    use std::collections::BTreeMap;

    #[test]
    fn glowing_crystal_has_one_closed_skin_without_internal_caps() {
        for direction in [Vec3::Y, Vec3::X, Vec3::new(0.2, 0.7, -0.5).normalize()] {
            let mut parts = Parts::default();
            let root = Vec3::new(0.2, -0.1, 0.04);
            let tip = root + direction * 0.4;
            ice_shard(&mut parts, root, tip, 0.06, Vec3::new(0.2, 0.5, 0.7));
            let body = parts.satin.surface_triangles();
            let cap = parts.glow.surface_triangles();
            let triangles: Vec<_> = body.chain(cap).collect();
            // Six facets across two frusta, one pointed cap, one root cap.
            // Internal coplanar closure triangles never face the viewer.
            assert_eq!(
                triangles.len(),
                36,
                "a crystal retains only its outer surface"
            );
            let key = |v: Vec3| v.to_array().map(|x| (x * 100_000.0).round() as i32);
            let mut edges = BTreeMap::new();
            let mut volume = 0.0;
            for face in triangles {
                assert!(face.into_iter().all(Vec3::is_finite));
                volume += face[0].dot(face[1].cross(face[2])) / 6.0;
                let [a, b, c] = face.map(key);
                for (a, b) in [(a, b), (b, c), (c, a)] {
                    let (pair, sign) = if a < b { ((a, b), 1) } else { ((b, a), -1) };
                    let v = edges.entry(pair).or_insert((0, 0));
                    v.0 += 1;
                    v.1 += sign;
                }
            }
            assert!(volume > 0.0);
            assert!(
                edges.values().all(|v| *v == (2, 0)),
                "one closed skin across both materials"
            );
        }
    }
}
