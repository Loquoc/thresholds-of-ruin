//! Fitted pieces which are not shoulder capes: strips, apron and closures.
use super::*;
use crate::creatures::outfit::outerwear::{OuterwearAppearance, OuterwearCut};

/// Shared torso-local winding recipe. Attachment consumers select a winding,
/// never reconstruct its slope, station or support clearance independently.
#[derive(Clone, Copy)]
struct WrappingLayout {
    first_height: f32,
    spacing: f32,
    rise: f32,
    half_span: f32,
    build_scale: f32,
    clearance: f32,
    clearance_step: f32,
}
#[derive(Clone, Copy)]
struct WrapWinding {
    height: f32,
    slope: f32,
    half_span: f32,
    build_scale: f32,
    clearance: f32,
    edge_clearance: f32,
}
impl WrappingLayout {
    fn for_body(body: HumanoidBody) -> Self {
        Self {
            first_height: 0.045,
            spacing: 0.041,
            rise: 0.075,
            half_span: 0.23,
            build_scale: body.build,
            clearance: 0.014,
            clearance_step: 0.0005,
        }
    }
    fn winding(self, index: usize) -> WrapWinding {
        WrapWinding {
            height: self.first_height + index as f32 * self.spacing,
            slope: if index.is_multiple_of(2) {
                self.rise
            } else {
                -self.rise
            },
            half_span: self.half_span,
            build_scale: self.build_scale,
            clearance: self.clearance + index as f32 * self.clearance_step,
            // Preserve authored default trim arithmetic while following any
            // shared support-clearance change.
            edge_clearance: 0.018 + (self.clearance - 0.014) + index as f32 * self.clearance_step,
        }
    }
}
impl WrapWinding {
    fn height_at(self, x: f32) -> f32 {
        self.height + self.slope * x / (self.half_span * self.build_scale)
    }
    fn path(self, width: f32) -> Vec<(Vec2, f32)> {
        (0..17)
            .map(|j| {
                let x = (j as f32 / 16.0 * 2.0 - 1.0) * self.half_span * self.build_scale;
                (Vec2::new(x, self.height_at(x)), width * 0.60)
            })
            .collect()
    }
}
fn emit_wrap_winding(
    p: &mut Parts,
    support: &crate::sdf::Sculpt,
    winding: WrapWinding,
    width: f32,
    cloth: Vec3,
    index: usize,
) {
    let path = winding.path(width);
    for front in [true, false] {
        fitting::fitted_ribbon(
            &mut p.matte,
            support,
            &path,
            front,
            winding.clearance,
            cloth * (0.76 + 0.08 * (index % 4) as f32),
        );
        let edge: Vec<_> = path
            .iter()
            .map(|(at, _)| (*at + Vec2::Y * (width * 0.53), 0.0015))
            .collect();
        fitting::fitted_ribbon(
            &mut p.matte,
            support,
            &edge,
            front,
            winding.edge_clearance,
            cloth * 0.52,
        );
    }
}

// Torso-local apron attachment. The lower panel is emitted in the hip frame,
// so its root must include both the torso joint offset and rendered scale.
const APRON_WAIST_LOW: f32 = 0.045;
const APRON_WAIST_HIGH: f32 = 0.069;
const APRON_ROOT_OVERLAP: f32 = 0.040;

pub(super) const APRON_STRAP_CLEARANCE: f32 = 0.022;

fn apron_panel_top(body: HumanoidBody) -> f32 {
    body.torso.y + APRON_WAIST_HIGH * storybook_part(Plan::Biped, J::Torso).y + APRON_ROOT_OVERLAP
}

/// Bib styling owns the lower width; anatomical shoulder span owns the upper mount.
fn apron_shoulder_path(
    core: super::super::anatomy::TorsoCoreProfile,
    bib_width: f32,
    side: f32,
) -> [(Vec2, f32); 2] {
    let shoulder = core.shoulder_seat(side);
    [
        (
            Vec2::new(side * bib_width * 0.43, core.chest.upper.0.y - 0.015),
            0.024,
        ),
        (Vec2::new(shoulder.x * 0.52, shoulder.y - 0.01), 0.024),
    ]
}

/// Connect only fully supported terminal rows. A missing end is not permission
/// to bridge an unrelated lower opening. Exact cloned endpoints keep seams shared.
#[cfg(test)]
fn apron_shoulder_bridge(
    support: &crate::sdf::Sculpt,
    front: &fitting::FittedStrap,
    back: &fitting::FittedStrap,
    top: f32,
) -> Option<Vec<Vec<(Vec3, Vec3)>>> {
    fitting::terminal_shoulder_bridge(support, front, back, top)
}

/// The fitted bib is shared by drawing and the apron-specific buckle rule.
pub(super) struct FittedApronBib(fitting::FittedStrap);

impl FittedApronBib {
    pub fn fit(
        appearance: OuterwearAppearance,
        body: HumanoidBody,
        support: &crate::sdf::Sculpt,
    ) -> Option<Self> {
        let OuterwearCut::Apron { bib_width, .. } = appearance.recipe().cut else {
            return None;
        };
        let width = bib_width * body.build;
        Some(Self(fitting::FittedStrap::fit(
            support,
            &[
                (Vec2::new(0.0, 0.035), width * 0.55),
                (Vec2::new(0.0, 0.22), width * 0.475),
                (Vec2::new(0.0, 0.40), width * 0.5),
            ],
            true,
            0.018,
            fitting::StrapEdgePolicy::EndUnsupportedRows,
        )))
    }

    /// An authored layering rule, not a view-dependent occlusion test. Remove
    /// only the buckle when its whole front footprint is inset in one sewn
    /// bib strip. This intentionally ignores grazing/high-angle exposure.
    pub fn covers_buckle(&self, bounds: &[Vec3]) -> bool {
        const EDGE_MARGIN: f32 = 0.005;
        if bounds.is_empty() || bounds.iter().any(|point| !point.is_finite()) {
            return false;
        }
        let (lo, hi) = bounds.iter().map(|p| p.truncate()).fold(
            (Vec2::splat(f32::INFINITY), Vec2::splat(f32::NEG_INFINITY)),
            |(lo, hi), p| (lo.min(p), hi.max(p)),
        );
        let (lo, hi) = (lo - Vec2::splat(EDGE_MARGIN), hi + Vec2::splat(EDGE_MARGIN));
        // The centered bib path produces horizontal rows. Between adjacent
        // rows its triangulated edges are linear, so their end widths enclose
        // the rectangle without ray sampling or bridging unsupported strips.
        self.0.strips.iter().any(|strip| {
            let mut through = lo.y;
            for pair in strip.windows(2) {
                let [a, b] = pair else { continue };
                let (Some(a0), Some(a1), Some(b0), Some(b1)) =
                    (a.first(), a.last(), b.first(), b.last())
                else {
                    return false;
                };
                let y0 = a0.0.y;
                let y1 = b0.0.y;
                if y1 <= through {
                    continue;
                }
                if y0 > through
                    || y1 <= y0
                    || [*a0, *b0]
                        .into_iter()
                        .zip([*a1, *b1])
                        .any(|((p, _), (q, _))| {
                            let (left, right) = (p.x.min(q.x), p.x.max(q.x));
                            (p.y - q.y).abs() > 1e-6 || left > lo.x || right < hi.x
                        })
                {
                    return false;
                }
                through = y1;
                if through >= hi.y {
                    return true;
                }
            }
            false
        })
    }
}

/// Torso-local decoration. `support` must include every retained shirt and
/// armour layer; fitting against naked anatomy would bury these outer pieces.
#[cfg(test)]
pub(super) fn emit_torso(
    p: &mut Parts,
    appearance: OuterwearAppearance,
    body: HumanoidBody,
    support: &crate::sdf::Sculpt,
) {
    let bib = FittedApronBib::fit(appearance, body, support);
    emit_torso_fitted_dyed(p, appearance, body, support, bib.as_ref(), None);
}

pub(super) fn emit_torso_fitted_dyed(
    p: &mut Parts,
    appearance: OuterwearAppearance,
    body: HumanoidBody,
    support: &crate::sdf::Sculpt,
    bib: Option<&FittedApronBib>,
    finish: Option<tor_protocol::livery::Livery>,
) {
    let layout = WrappingLayout::for_body(body);
    let r = appearance.recipe_dyed(finish);
    match r.cut {
        OuterwearCut::Robe => emit_robe_torso(p, body, support, r.cloth, r.trim),
        OuterwearCut::Wraps { bands, width } => {
            for i in 0..bands {
                emit_wrap_winding(
                    p,
                    support,
                    layout.winding(i as usize),
                    width,
                    r.cloth,
                    i as usize,
                );
            }
            for sign in [-1.0, 1.0] {
                fitting::fitted_ribbon(
                    &mut p.matte,
                    support,
                    &[
                        (Vec2::new(-sign * 0.13 * body.build, 0.12), 0.023),
                        (Vec2::new(sign * 0.16 * body.build, 0.48), 0.023),
                    ],
                    true,
                    0.024,
                    r.cloth * 1.05,
                );
            }
        }
        OuterwearCut::Apron { bib_width, .. } => {
            let width = bib_width * body.build;
            bib.expect("apron has a fitted bib")
                .0
                .emit(&mut p.matte, r.cloth, true);
            let core = super::super::anatomy::TorsoCoreProfile::biped(body);
            for side in [-1.0, 1.0] {
                let path = apron_shoulder_path(core, width, side);
                fitting::FittedShoulderStrap::fit(support, &path, APRON_STRAP_CLEARANCE)
                    .emit(&mut p.matte, r.cloth * 0.88);
            }
            fitting::fitted_band(
                &mut p.matte,
                support,
                APRON_WAIST_LOW,
                APRON_WAIST_HIGH,
                0.024,
                r.cloth * 0.9,
            );
        }
        OuterwearCut::Drape(_) => return emit_cloak_harness_dyed(p, body, support, false, finish),
    }
    // The open wrap has its own bound lapels. Crossing the opening
    // with the gathered front would cover both the V and its facing.
    if r.front_cowl(body.woman) {
        for layer in 0..3 {
            let path: Vec<_> = (0..17)
                .map(|i| {
                    let u = i as f32 / 16.0 * 2.0 - 1.0;
                    (
                        Vec2::new(
                            u * 0.18 * body.build,
                            0.405 + 0.070 * u.abs() + 0.018 * layer as f32,
                        ),
                        0.025,
                    )
                })
                .collect();
            fitting::fitted_ribbon(
                &mut p.matte,
                support,
                &path,
                true,
                0.024 + layer as f32 * 0.004,
                r.cloth * (0.88 + 0.06 * layer as f32),
            );
        }
    }
}

#[cfg(test)]
pub(super) fn emit_cloak_harness(
    p: &mut Parts,
    body: HumanoidBody,
    support: &crate::sdf::Sculpt,
    has_harness: bool,
) {
    emit_cloak_harness_dyed(p, body, support, has_harness, None);
}

pub(super) fn emit_cloak_harness_dyed(
    p: &mut Parts,
    body: HumanoidBody,
    support: &crate::sdf::Sculpt,
    has_harness: bool,
    finish: Option<tor_protocol::livery::Livery>,
) {
    let core = super::super::anatomy::TorsoCoreProfile::biped(body);
    let dye = crate::props::Finish(finish.unwrap_or_default());
    let gold = dye.trim(Vec3::new(0.86, 0.61, 0.24));
    for side in [-1.0, 1.0] {
        let anchor = crate::creatures::cloak::high_back::clasp(body, side);
        cloak_medallion(&mut p.metal, anchor, gold);
        if has_harness {
            continue;
        }
        let path = fitting::ShoulderStrapProfile {
            chest_fraction: 0.74,
            shoulder_fraction: 0.52,
            chest_drop: 0.15,
            half_width: 0.013,
        }
        .path(core, side);
        let strap =
            fitting::FittedShoulderStrap::fit(support, &path, fitting::RIBBON_THICKNESS + 0.002);
        strap.emit(&mut p.satin, dye.leather(LEATHER));
        if let Some(seat) = strap.front.at_height(0.425) {
            fitting::buckle_frame(
                &mut p.metal,
                seat.position + seat.normal * 0.003,
                seat.rotation,
                Vec2::new(0.018, 0.022),
                gold,
            );
        }
    }
}

/// The cloth pins are already in scaled torso space. Construct the circular
/// relief there and undo the scale once when attaching it to the torso mesh.
fn cloak_medallion(metal: &mut Builder, anchor: Vec3, gold: Vec3) {
    use super::super::anatomy::HIP_SCALE;
    let at = anchor - Vec3::Z * 0.008;
    let inside = (at + Vec3::Z * 0.004) / HIP_SCALE;
    let back = (at + Vec3::Z * 0.014) / HIP_SCALE;
    let boss = (at - Vec3::Z * 0.007) / HIP_SCALE;
    let ring = |i: usize| {
        let (sin, cos) = (i as f32 * TAU / 16.0).sin_cos();
        let radial = Vec3::new(cos, sin, 0.0);
        // Eight stamped rays share the rim vertices and need no overlay mesh.
        let radius = if i & 1 == 0 { 0.020 } else { 0.012 };
        [
            (at + radial * 0.022 + Vec3::Z * 0.014) / HIP_SCALE,
            (at + radial * 0.024) / HIP_SCALE,
            (at + radial * radius - Vec3::Z * 0.003) / HIP_SCALE,
        ]
    };
    for i in 0..16 {
        let [base, rim, ray] = ring(i);
        let [next_base, next_rim, next_ray] = ring((i + 1) % 16);
        metal.tri_out([back, base, next_base], inside, gold * 0.6);
        metal.quad_out([base, next_base, next_rim, rim], inside, gold);
        metal.quad_out([rim, next_rim, next_ray, ray], inside, gold * 0.62);
        metal.tri_out([ray, next_ray, boss], inside, gold);
    }
}

/// The support remains untouched: this is an additional cloth shell, including
/// shoulders and back, rather than a replacement colour on the existing shell.
fn emit_robe_torso(
    p: &mut Parts,
    body: HumanoidBody,
    support: &crate::sdf::Sculpt,
    cloth: Vec3,
    trim: Vec3,
) {
    use crate::sdf::Shape::Beyond;
    let mut shell = torso_garment(body, TorsoMaterial::Cloth, false);
    shell.union(support.clone(), 0.0);
    shell.inflate(0.018);
    shell.carve(Beyond(Vec3::NEG_Y, 0.005), 0.0);
    shell.carve(Beyond(Vec3::Y, 0.535), 0.005);
    let cut = NecklineCut::resolve(
        if body.woman {
            Neckline::WRAP
        } else {
            Neckline::SPLIT
        },
        body,
    )
    .expect("robe has an authored open neckline");
    let opening = cut.opening(body, 0.535, if body.woman { 0.024 } else { 0.012 });
    shell.carve(opening, 0.004);
    let span = 0.48 * body.build.max(1.0);
    shell.mesh(
        &mut p.matte,
        Vec3::new(-span, -0.02, -span),
        Vec3::new(span, 0.56, span),
        0.006,
        &|at, _| {
            let dye = if body.woman {
                // Paint directly on the cut surface. A flat ribbon on the
                // underlayer can disappear into the shell or span the V.
                let edge = opening.distance(at);
                let wrap = (cut.bottom - at.y) / (cut.bottom - 0.18);
                let overlap = at.z > 0.0
                    && (0.0..=1.0).contains(&wrap)
                    && (at.x - wrap * 0.11 * body.build).abs() < 0.014;
                if (0.16..0.207).contains(&at.y) {
                    if (0.17..0.198).contains(&at.y) {
                        cloth * 0.54
                    } else {
                        trim * 0.8
                    }
                } else if edge < 0.019 || overlap {
                    trim * 0.85
                } else if edge < 0.036 {
                    cloth * 0.60
                } else {
                    cloth
                }
            } else {
                cloth
            };
            dye * crate::sdf::Sculpt::weave(at)
        },
    );
    if body.woman {
        return;
    }
    // Retain the narrow sewn binding on the split collar.
    for side in [-1.0, 1.0] {
        let path = [
            (Vec2::new(side * cut.wide, cut.collar - 0.015), 0.009),
            (Vec2::new(side * cut.point, cut.bottom), 0.009),
        ];
        fitting::fitted_ribbon(&mut p.matte, support, &path, true, 0.027, trim * 0.65);
    }
}

/// Attachment seam shared with the dynamic robe waist bridge. Unscaled torso
/// coordinates, before the caller applies HIP_SCALE and the torso joint pose.
pub(super) fn robe_waist_seam(body: HumanoidBody, support: &crate::sdf::Sculpt) -> Vec<Vec3> {
    let mut shell = torso_garment(body, TorsoMaterial::Cloth, false);
    shell.union(support.clone(), 0.0);
    shell.inflate(0.018);
    (0..48)
        .map(|column| {
            let angle = column as f32 / 48.0 * TAU;
            let out = Vec3::new(angle.sin(), 0.0, angle.cos());
            fitting::surface_ray_hit(&shell, Vec3::Y * 0.16, out, -0.002, 0.65)
                .expect("robe torso has a continuous waist seam")
        })
        .collect()
}

/// Overlay after all arm/armour geometry, before gloves. `length` is the actual
/// segment length in local meters, NOT the anatomy arm-length multiplier.
/// The joint is the origin and the segment runs down -Y. All Parts builders
/// must retain the same transforms used for the underlying segment. Existing
/// surfaces are sampled completely before emission to avoid self-inflation.
#[cfg(test)]
pub(super) fn emit_robe_sleeve(
    p: &mut Parts,
    appearance: OuterwearAppearance,
    length: f32,
    build: f32,
    upper: bool,
) {
    emit_robe_sleeve_dyed(p, appearance, length, build, upper, None);
}

pub(super) fn emit_robe_sleeve_dyed(
    p: &mut Parts,
    appearance: OuterwearAppearance,
    length: f32,
    build: f32,
    upper: bool,
    finish: Option<tor_protocol::livery::Livery>,
) {
    if appearance == OuterwearAppearance::MummyWrapping && length > 0.0 {
        emit_arm_wraps(p, length, build, upper, finish);
        return;
    }
    if appearance != OuterwearAppearance::Robe || length <= 0.0 {
        return;
    }
    let r = appearance.recipe_dyed(finish);
    fitted_robe_sleeve(p, length, build, upper, r.cloth, r.trim);
}

/// The resolved sleeve cut travels with the outerwear. Both ordinary
/// and angled limbs use the same fitted sleeve or winding construction.
#[derive(Clone, Copy)]
pub(super) enum ArmCovering {
    Robe(outfit::FittedRobe),
    Wraps(Option<tor_protocol::livery::Livery>),
}

impl ArmCovering {
    pub(super) fn resolve(look: &Look, outfit: &Outfit) -> Option<Self> {
        if look.equipment.outerwear() == Some(OuterwearAppearance::MummyWrapping) {
            Some(Self::Wraps(look.equipment.finishes.back))
        } else {
            outfit.robe.map(Self::Robe)
        }
    }

    /// Fit in the actual joint-to-joint frame, retaining underlying anatomy
    /// and independent armor or cloth.
    pub(super) fn emit_along(self, p: &mut Parts, limb: Vec3, build: f32, upper: bool) {
        let Some(axis) = limb.try_normalize() else {
            return;
        };
        let frame = Quat::from_rotation_arc(Vec3::NEG_Y, axis);
        p.set_transform(Affine3A::from_quat(frame));
        match self {
            Self::Robe(robe) => {
                fitted_robe_sleeve(p, limb.length(), build, upper, robe.color, robe.trim);
            }
            Self::Wraps(finish) => emit_arm_wraps(p, limb.length(), build, upper, finish),
        }
        p.set_transform(Affine3A::IDENTITY);
    }
}

/// Substrates that can remain beneath a fitted sleeve or winding.
fn arm_support(p: &Parts) -> [&Builder; 9] {
    [
        &p.skin, &p.matte, &p.satin, &p.metal, &p.steel, &p.gold,
        &p.glow, &p.ghost, &p.sheer,
    ]
}

/// Conservative radial envelope of retained triangles over each axial strip.
/// A clipped triangle's maximum radius occurs at a vertex or where an edge
/// crosses either strip boundary. Both bounding cloth rings reserve that
/// radius, so even an unsampled or narrow protrusion is covered.
fn sleeve_support<const ROWS: usize>(
    triangles: impl Iterator<Item = [Vec3; 3]>,
    top: f32,
    bottom: f32,
) -> [f32; ROWS] {
    let mut support = [0.0f32; ROWS];
    let step = (top - bottom) / ROWS as f32;
    let row_of = |y: f32| (((top - y) / step).floor() as usize).min(ROWS - 1);
    for triangle in triangles {
        let low = triangle.iter().map(|p| p.y).fold(f32::INFINITY, f32::min);
        let high = triangle.iter().map(|p| p.y).fold(f32::NEG_INFINITY, f32::max);
        if high < bottom || low > top {
            continue;
        }
        let first = row_of(high);
        let last = row_of(low);
        for (row, radius) in support.iter_mut().enumerate().take(last + 1).skip(first) {
            let hi = top - row as f32 * step;
            let lo = hi - step;
            let mut radius_squared = 0.0f32;
            let mut include = |point: Vec3| {
                radius_squared = radius_squared.max(point.x * point.x + point.z * point.z);
            };
            for (a, b) in triangle.into_iter().zip(triangle.into_iter().cycle().skip(1)) {
                if (lo..=hi).contains(&a.y) {
                    include(a);
                }
                for y in [lo, hi] {
                    if (a.y < y && b.y > y) || (a.y > y && b.y < y) {
                        include(a.lerp(b, (y - a.y) / (b.y - a.y)));
                    }
                }
            }
            *radius = radius.max(radius_squared.sqrt());
        }
    }
    support
}

fn fitted_robe_sleeve(
    p: &mut Parts,
    length: f32,
    build: f32,
    upper: bool,
    cloth: Vec3,
    trim: Vec3,
) {
    const ROWS: usize = 32;
    const SIDES: usize = 32;
    // Cover the positive-y shoulder dome, not just the arm below its joint.
    // Forearm cloth overlaps above the elbow so bending cannot open a seam.
    let top = if upper { 0.10 * build } else { 0.035 * build };
    let height = |t: f32| top - (length + top) * t;
    let support = sleeve_support::<ROWS>(
        arm_support(p).into_iter().flat_map(Builder::surface_triangles),
        top,
        -length,
    );
    let rings: Vec<_> = (0..=ROWS)
        .map(|row| {
            let t = row as f32 / ROWS as f32;
            let neighbor = support[row.saturating_sub(1).min(ROWS - 1)]
                .max(support[row.min(ROWS - 1)]);
            let y = height(t);
            let loose = if upper && y > 0.0 {
                0.085 * build * (1.0 - (y / top).powi(2)).max(0.0).sqrt()
            } else if upper {
                0.076 * build
            } else {
                (0.072 + 0.058 * t.powi(2)) * build
            };
            let radius = (neighbor + 0.016).max(loose);
            std::array::from_fn::<_, SIDES, _>(|col| {
                let a = col as f32 / SIDES as f32 * TAU;
                // Folds only add ease. The trough never invades retained armour.
                let fold = (1.0 + (a * 8.0).cos()) * 0.003 * t;
                Vec3::new(a.sin() * (radius + fold), y, a.cos() * (radius + fold))
            })
        })
        .collect();
    for row in 0..ROWS {
        for col in 0..SIDES {
            let next = (col + 1) % SIDES;
            let q = [
                rings[row][col],
                rings[row][next],
                rings[row + 1][next],
                rings[row + 1][col],
            ];
            let inside = Vec3::Y * height((row as f32 + 0.5) / ROWS as f32);
            let color = if !upper && row >= ROWS - 2 {
                trim * 0.78
            } else {
                cloth
            };
            p.matte.quad_out(q, inside, color);
            // The entire sleeve is lined and open-ended, not a solid cone
            // occluding the wrist or a few coloured rods suggesting a cuff.
            let inner = q.map(|v| v - Vec3::new(v.x, 0.0, v.z).normalize_or(Vec3::Z) * 0.005);
            p.matte.quad_out(
                inner,
                inside + Vec3::new(q[0].x, 0.0, q[0].z) * 3.0,
                cloth * 0.70,
            );
        }
    }
    if upper {
        let center = Vec3::Y * top;
        for col in 0..SIDES {
            p.matte.tri_out(
                [center, rings[0][col], rings[0][(col + 1) % SIDES]],
                center - Vec3::Y,
                cloth,
            );
        }
    }
    for row in [0, ROWS] {
        for col in 0..SIDES {
            let next = (col + 1) % SIDES;
            let a = rings[row][col];
            let b = rings[row][next];
            let inward = |v: Vec3| v - Vec3::new(v.x, 0.0, v.z).normalize_or(Vec3::Z) * 0.005;
            p.matte.quad_out(
                [a, b, inward(b), inward(a)],
                Vec3::Y * if row == 0 { -length } else { 0.0 },
                if upper || row == 0 {
                    cloth
                } else {
                    trim * 0.78
                },
            );
        }
    }
}

/// Separate overlapping windings over the retained arm mesh. Compute every
/// contact before emitting anything so the wraps never fit to themselves.
fn emit_arm_wraps(
    p: &mut Parts,
    length: f32,
    build: f32,
    upper: bool,
    finish: Option<tor_protocol::livery::Livery>,
) {
    let recipe = OuterwearAppearance::MummyWrapping.recipe_dyed(finish);
    let bands = if upper { 5 } else { 7 };
    const SIDES: usize = 48;
    let first = if upper { 0.07 } else { 0.01 };
    let pitch = (length - first) / bands as f32;
    let support = fitting::RadialSurface::new(
        arm_support(p).into_iter().flat_map(Builder::surface_triangles),
    );
    let layers: Vec<[[Vec3; SIDES + 1]; 2]> = (0..bands)
        .map(|band| {
            std::array::from_fn(|edge| {
                std::array::from_fn(|col| {
                    let a = col as f32 / SIDES as f32 * TAU;
                    let y =
                        -first - pitch * band as f32 - edge as f32 * pitch * 0.92 + 0.009 * a.sin();
                    let origin = Vec3::Y * y;
                    let out = Vec3::new(a.sin(), 0.0, a.cos());
                    let mut radius = 0.04 * build;
                    for dy in [-0.008, 0.0, 0.008] {
                        if let Some(hit) = support.radius(y + dy, out) {
                            radius = radius.max(hit);
                        }
                    }
                    origin + out * (radius + 0.009)
                })
            })
        })
        .collect();
    for (band, rings) in layers.iter().enumerate() {
        for col in 0..SIDES {
            let q = [
                rings[0][col],
                rings[0][col + 1],
                rings[1][col + 1],
                rings[1][col],
            ];
            p.matte.quad_out(
                q,
                Vec3::Y * q[0].y,
                recipe.cloth * (0.78 + 0.07 * (band % 4) as f32),
            );
        }
        let path = &rings[1];
        p.matte.tube(
            path,
            &vec![Vec2::splat(0.0015); path.len()],
            4,
            &|_, _, _| recipe.cloth * 0.54,
        );
    }
}

/// Only these cuts have an independently animated piece below the waist.
pub(super) fn lower_length(appearance: OuterwearAppearance) -> Option<f32> {
    match appearance.recipe().cut {
        OuterwearCut::Apron { length, .. } => Some(length),
        OuterwearCut::Wraps { .. } => Some(0.39),
        _ => None,
    }
}

// Least slope-limited majorant: preserve every support depth while easing the
// abrupt end of a retained tunic into a hanging cloth panel.
fn apron_depth_envelope(depths: &[f32], step: f32) -> Vec<f32> {
    (0..depths.len())
        .map(|i| {
            depths
                .iter()
                .enumerate()
                .map(|(j, z)| z - 0.35 * step * i.abs_diff(j) as f32)
                .fold(f32::NEG_INFINITY, f32::max)
        })
        .collect()
}

/// Hips-local hanging pieces. `clearance` contains the resolved outermost
/// hip half-width and front depth. `support` contains the actual retained skirt
/// and neutral robe outer surfaces in the same unscaled hip-joint frame. Fit
/// each height to the local envelope rather than extending belt depth downward.
/// Attach using the normal skirt drape binding, synchronized with skirt layers.
#[cfg(test)]
pub(super) fn emit_lower(
    p: &mut Parts,
    appearance: OuterwearAppearance,
    body: HumanoidBody,
    clearance: Vec2,
    support: &[Vec3],
    torso_support: &crate::sdf::Sculpt,
) {
    emit_lower_dyed(p, appearance, body, clearance, support, torso_support, None);
}

pub(super) fn emit_lower_dyed(
    p: &mut Parts,
    appearance: OuterwearAppearance,
    body: HumanoidBody,
    clearance: Vec2,
    support: &[Vec3],
    torso_support: &crate::sdf::Sculpt,
    finish: Option<tor_protocol::livery::Livery>,
) {
    emit_lower_recipe(
        p,
        appearance.recipe_dyed(finish),
        body,
        clearance,
        support,
        torso_support,
        WrappingLayout::for_body(body),
    );
}
#[cfg(test)]
fn emit_lower_with_layout(
    p: &mut Parts,
    appearance: OuterwearAppearance,
    body: HumanoidBody,
    clearance: Vec2,
    support: &[Vec3],
    torso_support: &crate::sdf::Sculpt,
    layout: WrappingLayout,
) {
    emit_lower_recipe(
        p,
        appearance.recipe(),
        body,
        clearance,
        support,
        torso_support,
        layout,
    );
}
fn emit_lower_recipe(
    p: &mut Parts,
    r: outfit::outerwear::OuterwearRecipe,
    body: HumanoidBody,
    clearance: Vec2,
    support: &[Vec3],
    torso_support: &crate::sdf::Sculpt,
    layout: WrappingLayout,
) {
    let winding = layout.winding(1);
    let (width, length, pocket) = match r.cut {
        OuterwearCut::Apron { length, pocket, .. } => (clearance.x * 1.40, length, pocket),
        OuterwearCut::Wraps { .. } => (0.055 * body.build, 0.39, false),
        _ => return,
    };
    let wraps = matches!(r.cut, OuterwearCut::Wraps { .. });
    let torso_scale = storybook_part(Plan::Biped, J::Torso);
    // Match the second emitted winding, not the pelvis clearance ellipse.
    let mut root_support = torso_support.clone();
    root_support.inflate(winding.clearance);
    let fitted_root = if let OuterwearCut::Wraps { width, .. } = r.cut {
        Some(fitting::FittedStrap::fit(
            torso_support,
            &winding.path(width),
            true,
            winding.clearance,
            fitting::StrapEdgePolicy::EndUnsupportedRows,
        ))
    } else {
        None
    };
    // Preserve the authored hem and pocket proportions. Only the upper edge
    // extends to overlap the actual torso-bound waistband/bib; translating the
    // entire panel would shorten it and move its established floor clearance.
    let top = apron_panel_top(body);
    let height = top - (0.045 - length);
    let centers: &[f32] = if wraps { &[-0.10, 0.075] } else { &[0.0] };
    // A conservative height neighborhood covers the retained mesh's row
    // spacing and the apron panel between its own row vertices. Keep the
    // envelope across the whole panel width so a turn does not expose a fold.
    let depths: Vec<f32> = (0..=20)
        .map(|row| {
            let y = top - height * row as f32 / 20.0;
            support
                .iter()
                .filter(|p| (p.y - y).abs() <= 0.065)
                .map(|p| p.z)
                .fold(clearance.y, f32::max)
        })
        .collect();
    let depths = apron_depth_envelope(&depths, height / 20.0);
    for &center in centers {
        // A fully unsupported seam is absent; partially supported edges fit
        // inward to the selected winding footprint instead of deleting a panel.
        let supported_root = |x: f32| {
            fitted_root
                .as_ref()
                .and_then(|patch| patch.sample_projected(Vec2::new(x, winding.height_at(x))))
        };
        let center_x = center * body.build / torso_scale.x;
        if wraps && supported_root(center_x).is_none() {
            continue;
        }
        let fitted_root_x = |desired: f32| {
            if !wraps || supported_root(desired).is_some() {
                return desired;
            }
            let mut inside = center_x;
            let mut outside = desired;
            for _ in 0..16 {
                let x = (inside + outside) * 0.5;
                if supported_root(x).is_some() {
                    inside = x;
                } else {
                    outside = x;
                }
            }
            inside
        };
        let left_root = fitted_root_x((center * body.build - width * 0.5) / torso_scale.x);
        let right_root = fitted_root_x((center * body.build + width * 0.5) / torso_scale.x);
        let point = |u: f32, t: f32| {
            let row = (t * 20.0).floor() as usize;
            let front = depths[row.min(20)].max(depths[(row + 1).min(20)]);
            let mut at = Vec3::new(
                center * body.build + u * width * 0.5 * (1.0 + 0.20 * t),
                top - height * t
                    - if wraps {
                        0.025 * u.abs() * t.powi(5)
                    } else {
                        0.0
                    },
                front + 0.035 + 0.025 * t + (u * PI * 4.0).cos() * 0.009 * t,
            );
            if wraps {
                let desired_x = (center * body.build + u * width * 0.5) / torso_scale.x;
                let root_x = left_root + (right_root - left_root) * ((u + 1.0) * 0.5);
                let release = (t / 0.05).clamp(0.0, 1.0);
                let release = release * release * (3.0 - 2.0 * release);
                at.x += (root_x - desired_x) * torso_scale.x * (1.0 - release);
                let root_y = winding.height_at(root_x);
                let root_height = body.torso.y + root_y * torso_scale.y;
                at.y += (root_height - top) * (1.0 - t);
                let blend = ((root_height - at.y - 0.012) / 0.070).clamp(0.0, 1.0);
                if blend < 1.0 {
                    if let Some(hit) = torso_surface_hit(
                        &root_support,
                        at.x / torso_scale.x,
                        (at.y - body.torso.y) / torso_scale.y,
                        true,
                    ) {
                        // First follow the real winding through its cloth
                        // thickness, then ease out over the retained skirt.
                        let sampled = fitted_root.as_ref().and_then(|patch| {
                            patch.sample_projected(Vec2::new(
                                at.x / torso_scale.x,
                                (at.y - body.torso.y) / torso_scale.y,
                            ))
                        });
                        let seam = sampled.or_else(|| {
                            let patch = fitted_root.as_ref()?;
                            let x = at.x / torso_scale.x;
                            let target_y = (at.y - body.torso.y) / torso_scale.y;
                            let mut supported_y = winding.height_at(x);
                            let mut boundary = patch.sample_projected(Vec2::new(x, supported_y))?;
                            let mut absent_y = target_y;
                            // Continue the facet-to-support offset from the exact
                            // patch boundary, then decay it through the drape blend.
                            for _ in 0..16 {
                                let y = (supported_y + absent_y) * 0.5;
                                if let Some(sample) = patch.sample_projected(Vec2::new(x, y)) {
                                    supported_y = y;
                                    boundary = sample;
                                } else {
                                    absent_y = y;
                                }
                            }
                            let underlying =
                                torso_surface_hit(&root_support, x, supported_y, true)?;
                            Some(hit + Vec3::Z * (boundary.z - underlying.z))
                        });
                        let sewn_z = seam.unwrap_or(hit).z * torso_scale.z + 0.001;
                        let ease = blend * blend * (3.0 - 2.0 * blend);
                        at.z = sewn_z + (at.z - sewn_z) * ease;
                    }
                }
            }
            at
        };
        let mut row_stations: Vec<f32> = (0..=20).map(|row| row as f32 / 20.0).collect();
        if wraps {
            // Only refine the sewn root, retaining every authored downstream row.
            row_stations.extend((1..10).map(|row| row as f32 / 200.0));
            row_stations.sort_by(f32::total_cmp);
        }
        for pair in row_stations.windows(2) {
            let [t0, t1] = [pair[0], pair[1]];
            for column in 0..20 {
                let u0 = column as f32 / 10.0 - 1.0;
                let u1 = (column + 1) as f32 / 10.0 - 1.0;
                let q = [point(u0, t0), point(u1, t0), point(u1, t1), point(u0, t1)];
                let color = if pocket && (0.44..0.72).contains(&t0) && u0.abs() < 0.5 {
                    r.cloth * 0.86
                } else {
                    r.cloth
                };
                // A hanging panel is not star-shaped about the hip origin.
                // Explicit front/back references cannot invert at a support step.
                let middle = q.iter().copied().sum::<Vec3>() * 0.25;
                p.matte.quad_out(q, middle - Vec3::Z, color);
                p.matte.quad_out(
                    q.map(|v| v - Vec3::Z * 0.004),
                    middle + Vec3::Z,
                    color * 0.8,
                );
            }
        }
        if pocket {
            // Raised open pocket lip, rather than just a painted rectangle.
            let path: Vec<_> = (0..11)
                .map(|i| point(i as f32 / 10.0 - 0.5, 0.44) + Vec3::Z * 0.007)
                .collect();
            p.matte.tube(
                &path,
                &vec![Vec2::splat(0.003); path.len()],
                5,
                &|_, _, _| r.cloth * 0.72,
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cloak_buckles_leave_the_shirt_visible_between_separate_straps() {
        for woman in [false, true] {
            let body = wearer(woman);
            let support = torso_shape(body, Some(TorsoMaterial::Leather), true);
            for appearance in OuterwearAppearance::ALL {
                if !matches!(appearance.recipe().cut, OuterwearCut::Drape(_)) {
                    continue;
                }
                let mut parts = Parts::default();
                emit_torso(&mut parts, appearance, body, &support);
                assert!(
                    parts.matte.is_empty(),
                    "{appearance:?} retained a collar or cowl"
                );
                assert!(
                    parts
                        .satin
                        .surface_triangles()
                        .flatten()
                        .all(|v| v.x.abs() > 0.07 * body.build),
                    "{appearance:?} obscures the shirt"
                );
                for side in [-1.0, 1.0] {
                    let x = body.shoulder(side).x * 0.52;
                    let chest = Vec3::new(x, 0.425, 0.0);
                    let leather = parts
                        .satin
                        .outer_surface(chest, Vec3::Z)
                        .expect("vertical strap");
                    assert!(
                        (support.distance(leather) - 0.009).abs() < 0.002,
                        "{appearance:?} strap fit"
                    );
                    assert!(
                        parts
                            .metal
                            .surface_triangles()
                            .flatten()
                            .any(|v| v.distance(leather) < 0.016),
                        "{appearance:?} buckle must sit on its strap"
                    );
                    let shoulder = parts
                        .satin
                        .outer_surface(chest, Vec3::Y)
                        .expect("strap must turn over shoulder");
                    assert!(
                        support.distance(shoulder) < 0.014,
                        "{appearance:?} bulky shoulder"
                    );
                    let scale = super::super::super::anatomy::HIP_SCALE;
                    let anchor = crate::creatures::cloak::high_back::clasp(body, side);
                    for offset in [Vec3::ZERO, Vec3::X * 0.020, Vec3::Y * 0.020] {
                        let stud = parts
                            .metal
                            .outer_surface((anchor + offset) / scale, Vec3::NEG_Z)
                            .expect("round clasp on each cloth pin")
                            * scale;
                        assert!(
                            (0.007..0.020).contains(&(anchor.z - stud.z)),
                            "{appearance:?} clasp fit"
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn existing_harness_keeps_clasps_without_another_pair_of_straps() {
        let body = wearer(false);
        let support = torso_shape(body, None, true);
        let mut parts = Parts::default();
        emit_cloak_harness(&mut parts, body, &support, true);
        assert!(parts.satin.is_empty());
        assert!(!parts.metal.is_empty());
        assert!(parts
            .metal
            .surface_triangles()
            .flatten()
            .all(|v| v.z < -0.10));
    }

    #[test]
    fn apron_buckle_rule_retains_near_edge_and_interrupted_coverage() {
        let body = HumanoidBody::resolve(&Look::with_choice(
            CreatureModel::Human,
            7,
            Some(Variant {
                woman: true,
                ..default()
            }),
        ));
        let support = torso_shape(body, None, true);
        let mut bib = FittedApronBib::fit(OuterwearAppearance::Apron, body, &support).unwrap();
        let centered = [Vec3::new(-0.04, 0.20, 0.30), Vec3::new(0.04, 0.30, 0.35)];
        assert!(bib.covers_buckle(&centered));
        let edge = [centered[0], Vec3::new(0.19, 0.30, 0.35)];
        assert!(!bib.covers_buckle(&edge));
        let mut strip = bib.0.strips.pop().unwrap();
        let gap = strip.iter().position(|row| row[0].0.y > 0.25).unwrap();
        let upper = strip.split_off(gap + 1);
        strip.truncate(gap);
        bib.0.strips = vec![strip, upper];
        assert!(!bib.covers_buckle(&centered));
    }

    #[test]
    fn default_wrapping_preserves_both_complete_tail_panels() {
        for woman in [false, true] {
            for build in 0..3 {
                let body = HumanoidBody::resolve(&Look::with_choice(
                    CreatureModel::Human,
                    22,
                    Some(Variant {
                        woman,
                        build,
                        ..default()
                    }),
                ));
                let support = torso_garment(body, TorsoMaterial::Cloth, false);
                let mut lower = Parts::default();
                emit_lower_with_layout(
                    &mut lower,
                    OuterwearAppearance::MummyWrapping,
                    body,
                    Vec2::splat(0.2),
                    &[],
                    &support,
                    WrappingLayout::for_body(body),
                );
                assert_eq!(
                    lower.matte.surface_triangles().count(),
                    2 * 29 * 20 * 4,
                    "default tail lost: woman={woman} build={build}"
                );
            }
        }
    }

    #[test]
    fn unsupported_selected_winding_does_not_invent_tail_attachment() {
        for woman in [false, true] {
            let body = HumanoidBody::resolve(&Look::with_choice(
                CreatureModel::Human,
                22,
                Some(Variant { woman, ..default() }),
            ));
            let support = torso_garment(body, TorsoMaterial::Cloth, false);
            let mut layout = WrappingLayout::for_body(body);
            layout.first_height = 10.0;
            let mut lower = Parts::default();
            emit_lower_with_layout(
                &mut lower,
                OuterwearAppearance::MummyWrapping,
                body,
                Vec2::splat(0.2),
                &[],
                &support,
                layout,
            );
            assert_eq!(lower.matte.surface_triangles().count(), 0);
        }
    }

    #[test]
    fn selected_winding_parameters_move_actual_tail_attachment() {
        let mut failures = Vec::new();
        for woman in [false, true] {
            for build in 0..3 {
                let look = Look::with_choice(
                    CreatureModel::Human,
                    22,
                    Some(Variant {
                        woman,
                        build,
                        ..default()
                    }),
                );
                let body = HumanoidBody::resolve(&look);
                let support = torso_garment(body, TorsoMaterial::Cloth, false);
                let scale = storybook_part(Plan::Biped, J::Torso);
                let belt = crate::creatures::robe::belt_on(body, BELT_CENTER_Y, &support);
                let default_layout = WrappingLayout::for_body(body);
                for mutation in 0..6 {
                    let mut layout = default_layout;
                    match mutation {
                        0 => layout.first_height += 0.06,
                        1 => layout.rise = -0.04,
                        2 => layout.half_span *= 0.75,
                        3 => layout.clearance += 0.012,
                        4 => layout.spacing += 0.035,
                        _ => layout.clearance_step += 0.012,
                    }
                    let winding = layout.winding(1);
                    let recipe = OuterwearAppearance::MummyWrapping.recipe();
                    let OuterwearCut::Wraps { width, .. } = recipe.cut else {
                        unreachable!()
                    };
                    let mut upper = Parts::default();
                    upper.set_transform(Affine3A::from_scale_rotation_translation(
                        scale,
                        Quat::IDENTITY,
                        body.torso,
                    ));
                    emit_wrap_winding(&mut upper, &support, winding, width, recipe.cloth, 1);
                    upper.set_transform(Affine3A::IDENTITY);
                    let mut lower = Parts::default();
                    emit_lower_with_layout(
                        &mut lower,
                        OuterwearAppearance::MummyWrapping,
                        body,
                        Vec2::new(belt.x * scale.x, belt.y * scale.z),
                        &[],
                        &support,
                        layout,
                    );
                    for (center, u) in [-0.10, 0.075]
                        .into_iter()
                        .flat_map(|center| [-0.8, 0.0, 0.8].map(|u| (center, u)))
                    {
                        let x = (center + u * 0.055 * 0.5) * body.build;
                        let root = body.torso.y + winding.height_at(x / scale.x) * scale.y;
                        let mut contacts = 0;
                        let mut gaps = Vec::new();
                        for sample in 0..=15 {
                            let ray = Vec3::new(x, root - sample as f32 * 0.001, 0.0);
                            if let (Some(a), Some(b)) = (
                                upper.matte.outer_surface(ray, Vec3::Z),
                                lower.matte.outer_surface(ray, Vec3::Z),
                            ) {
                                gaps.push((sample, a.z - b.z));
                                if (a.z - b.z).abs() <= 0.004 {
                                    contacts += 1;
                                }
                            }
                        }
                        for pair in gaps.windows(2) {
                            assert!((pair[0].1 - pair[1].1).abs() < 0.004,
                                "discontinuous emitted root seam: woman={woman} build={build} mutation={mutation} gaps={gaps:?}");
                        }
                        if contacts < 5 {
                            let detail = format!("woman={woman} build={build} mutation={mutation} center={center} u={u} contacts={contacts} gaps={gaps:?}");
                            eprintln!("selected winding attachment diagnostic: {detail}");
                            failures.push(detail);
                        }
                    }
                }
            }
        }
        assert!(
            failures.is_empty(),
            "selected winding contact failures: {failures:?}"
        );
    }

    #[test]
    fn shared_winding_defaults_preserve_emitted_band_geometry() {
        fn legacy(
            p: &mut Parts,
            support: &crate::sdf::Sculpt,
            body: HumanoidBody,
            bands: usize,
            width: f32,
            cloth: Vec3,
        ) {
            for i in 0..bands {
                let y = 0.045 + i as f32 * 0.041;
                let slope = if i % 2 == 0 { 0.075 } else { -0.075 };
                for front in [true, false] {
                    let path: Vec<_> = (0..17)
                        .map(|j| {
                            let x = (j as f32 / 16.0 * 2.0 - 1.0) * 0.23 * body.build;
                            (
                                Vec2::new(x, y + slope * x / (0.23 * body.build)),
                                width * 0.60,
                            )
                        })
                        .collect();
                    fitting::fitted_ribbon(
                        &mut p.matte,
                        support,
                        &path,
                        front,
                        0.014 + i as f32 * 0.0005,
                        cloth * (0.76 + 0.08 * (i % 4) as f32),
                    );
                    let edge: Vec<_> = path
                        .iter()
                        .map(|(at, _)| (*at + Vec2::Y * (width * 0.53), 0.0015))
                        .collect();
                    fitting::fitted_ribbon(
                        &mut p.matte,
                        support,
                        &edge,
                        front,
                        0.018 + i as f32 * 0.0005,
                        cloth * 0.52,
                    );
                }
            }
        }
        for woman in [false, true] {
            for build in 0..3 {
                let body = HumanoidBody::resolve(&Look::with_choice(
                    CreatureModel::Human,
                    22,
                    Some(Variant {
                        woman,
                        build,
                        ..default()
                    }),
                ));
                let support = torso_garment(body, TorsoMaterial::Cloth, false);
                let recipe = OuterwearAppearance::MummyWrapping.recipe();
                let OuterwearCut::Wraps { bands, width } = recipe.cut else {
                    unreachable!()
                };
                let mut old = Parts::default();
                legacy(
                    &mut old,
                    &support,
                    body,
                    bands as usize,
                    width,
                    recipe.cloth,
                );
                let mut new = Parts::default();
                let layout = WrappingLayout::for_body(body);
                for i in 0..bands {
                    emit_wrap_winding(
                        &mut new,
                        &support,
                        layout.winding(i as usize),
                        width,
                        recipe.cloth,
                        i as usize,
                    );
                }
                let old: Vec<_> = old.matte.surface_triangles().collect();
                let new: Vec<_> = new.matte.surface_triangles().collect();
                assert_eq!(old.len(), new.len());
                for (a, b) in old.iter().flatten().zip(new.iter().flatten()) {
                    assert!(
                        (*a - *b).length() < 0.000001,
                        "default wrapping geometry changed"
                    );
                }
            }
        }
    }

    #[test]
    fn mummy_tail_roots_contact_emitted_torso_wrappings() {
        for (woman, layer_ease) in [(false, 0.0), (true, 0.0), (false, 0.04), (true, 0.04)] {
            for build in 0..3 {
                let look = Look::with_choice(
                    CreatureModel::Human,
                    22,
                    Some(Variant {
                        woman,
                        build,
                        ..default()
                    }),
                );
                let body = HumanoidBody::resolve(&look);
                let mut support = torso_garment(body, TorsoMaterial::Cloth, false);
                support.inflate(layer_ease);
                let scale = storybook_part(Plan::Biped, J::Torso);
                let belt = crate::creatures::robe::belt_on(body, BELT_CENTER_Y, &support);
                let mut upper = Parts::default();
                upper.set_transform(Affine3A::from_scale_rotation_translation(
                    scale,
                    Quat::IDENTITY,
                    body.torso,
                ));
                emit_torso(
                    &mut upper,
                    OuterwearAppearance::MummyWrapping,
                    body,
                    &support,
                );
                // Compare both actual emitted surfaces in one hip frame.
                upper.set_transform(Affine3A::IDENTITY);
                let mut lower = Parts::default();
                emit_lower(
                    &mut lower,
                    OuterwearAppearance::MummyWrapping,
                    body,
                    Vec2::new(belt.x * scale.x, belt.y * scale.z),
                    &[],
                    &support,
                );
                for center in [-0.10, 0.075] {
                    let x = center * body.build;
                    let mut upper_hits = 0;
                    let mut contacts = 0;
                    for row in 0..=100 {
                        let y = body.torso.y + 0.025 + row as f32 * 0.001;
                        let ray = Vec3::new(x, y, 0.0);
                        if let Some(a) = upper.matte.outer_surface(ray, Vec3::Z) {
                            upper_hits += 1;
                            if let Some(b) = lower.matte.outer_surface(ray, Vec3::Z) {
                                if (a.z - b.z).abs() <= 0.004 {
                                    contacts += 1;
                                }
                            }
                        }
                    }
                    assert!(upper_hits >= 5, "fixture must intersect actual torso bands");
                    assert!(
                        contacts >= 5,
                        "tail root must overlap emitted torso bands in height AND depth: woman {woman}, build {build}, center {center}, layer ease {layer_ease}, contacts {contacts}"
                    );
                }
                let low = lower.matte.bounds().0;
                assert!(
                    (low.y - (0.045 - 0.39 - 0.025)).abs() < 0.0001,
                    "attachment change preserves authored torn hem clearance"
                );
            }
        }
    }

    #[test]
    fn apron_shared_shoulder_preserves_legacy_fit_and_emission() {
        for (model, woman) in [CreatureModel::Human, CreatureModel::Orc]
            .into_iter()
            .flat_map(|model| [false, true].map(|woman| (model, woman)))
        {
            for build in 0..3 {
                let look = Look::with_choice(
                    model,
                    7,
                    Some(Variant {
                        woman,
                        build,
                        ..default()
                    }),
                );
                let body = HumanoidBody::resolve(&look);
                let core = super::super::super::anatomy::TorsoCoreProfile::biped(body);
                for material in [
                    None,
                    Some(TorsoMaterial::Leather),
                    Some(TorsoMaterial::Plate),
                ] {
                    let support = torso_shape(body, material, true);
                    for side in [-1.0, 1.0] {
                        let path = apron_shoulder_path(core, 0.2 * body.build, side);
                        let mut p = Parts::default();
                        let r = OuterwearAppearance::Apron.recipe();
                        let support = &support;
                        let front = fitting::FittedStrap::fit(
                            support,
                            &path,
                            true,
                            APRON_STRAP_CLEARANCE,
                            fitting::StrapEdgePolicy::EndUnsupportedRows,
                        );
                        let back = fitting::FittedStrap::fit(
                            support,
                            &path,
                            false,
                            APRON_STRAP_CLEARANCE,
                            fitting::StrapEdgePolicy::EndUnsupportedRows,
                        );
                        let mut grown = support.clone();
                        grown.inflate(APRON_STRAP_CLEARANCE);
                        let bridge = apron_shoulder_bridge(&grown, &front, &back, path[1].0.y);
                        if bridge.is_some() {
                            front.emit_joined_terminal(&mut p.matte, r.cloth * 0.88);
                            back.emit_joined_terminal(&mut p.matte, r.cloth * 0.88);
                        } else {
                            front.emit(&mut p.matte, r.cloth * 0.88, true);
                            back.emit(&mut p.matte, r.cloth * 0.88, true);
                        }
                        if let Some(rows) = bridge {
                            fitting::emit_ribbon_strip(
                                &mut p.matte,
                                &rows,
                                Vec3::Y,
                                r.cloth * 0.88,
                                false,
                            );
                        }
                        let mut shared = Builder::default();
                        fitting::FittedShoulderStrap::fit(support, &path, APRON_STRAP_CLEARANCE)
                            .emit(&mut shared, r.cloth * 0.88);
                        p.matte.assert_same_recipe(&shared);
                    }
                }
            }
        }
    }
    #[test]
    fn apron_shoulder_recipe_tracks_anatomy_and_keeps_bib_style_separate() {
        let body = wearer(true);
        let core = super::super::super::anatomy::TorsoCoreProfile::biped(body);
        let original = apron_shoulder_path(core, 0.2, 1.0);
        let mut moved = core;
        moved.shoulder += Vec3::new(0.04, 0.05, 0.0);
        moved.chest.upper.0.y += 0.03;
        let changed = apron_shoulder_path(moved, 0.2, 1.0);
        assert!(changed[1].0.x > original[1].0.x + 0.02);
        assert!((changed[1].0.y - original[1].0.y - 0.05).abs() < 1e-6);
        assert!((changed[0].0.y - original[0].0.y - 0.03).abs() < 1e-6);
        assert_eq!(changed[0].0.x, original[0].0.x);
        let wider_bib = apron_shoulder_path(core, 0.25, 1.0);
        assert!(wider_bib[0].0.x > original[0].0.x);
        assert_eq!(wider_bib[1], original[1]);
        let left = apron_shoulder_path(core, 0.2, -1.0);
        for i in 0..2 {
            assert_eq!(left[i].0.x, -original[i].0.x);
            assert_eq!(left[i].0.y, original[i].0.y);
        }
    }

    #[test]
    fn apron_shoulder_bridge_reuses_end_rows_and_rejects_missing_ends() {
        for woman in [false, true] {
            let body = wearer(woman);
            let core = super::super::super::anatomy::TorsoCoreProfile::biped(body);
            let path = apron_shoulder_path(core, 0.2 * body.build, 1.0);
            let support = torso_shape(body, Some(TorsoMaterial::Leather), true);
            let front = fitting::FittedStrap::fit(
                &support,
                &path,
                true,
                0.022,
                fitting::StrapEdgePolicy::EndUnsupportedRows,
            );
            let back = fitting::FittedStrap::fit(
                &support,
                &path,
                false,
                0.022,
                fitting::StrapEdgePolicy::EndUnsupportedRows,
            );
            let mut grown = support.clone();
            grown.inflate(APRON_STRAP_CLEARANCE);
            let bridge = apron_shoulder_bridge(&grown, &front, &back, path[1].0.y)
                .expect("supported bridge");
            assert_eq!(
                bridge.first().unwrap(),
                front.strips.last().unwrap().last().unwrap()
            );
            assert_eq!(
                bridge.last().unwrap(),
                back.strips.last().unwrap().last().unwrap()
            );
            assert!(bridge
                .iter()
                .flatten()
                .all(|(at, _)| at.is_finite() && grown.distance(*at).abs() < 0.002));
            assert!(apron_shoulder_bridge(&grown, &front, &back, path[1].0.y + 0.05).is_none());
            let missing = fitting::FittedStrap::fit(
                &support,
                &[],
                false,
                0.022,
                fitting::StrapEdgePolicy::EndUnsupportedRows,
            );
            assert!(apron_shoulder_bridge(&grown, &front, &missing, path[1].0.y).is_none());
        }
    }

    #[test]
    fn apron_straps_cover_the_actual_shoulder_top_instead_of_ending_as_tabs() {
        for woman in [false, true] {
            for build in 0..3 {
                let look = Look::with_choice(
                    CreatureModel::Human,
                    7,
                    Some(Variant {
                        woman,
                        build,
                        ..default()
                    }),
                );
                let body = HumanoidBody::resolve(&look);
                let support = torso_shape(body, Some(TorsoMaterial::Leather), true);
                let mut parts = Parts::default();
                emit_torso(&mut parts, OuterwearAppearance::Apron, body, &support);
                assert!(
                    parts
                        .matte
                        .outer_surface(Vec3::new(0.0, 0.45, 0.0), Vec3::Y)
                        .is_none(),
                    "the neck opening must remain clear"
                );
                for side in [-1.0, 1.0] {
                    let origin = Vec3::new(body.shoulder(side).x * 0.52, 0.40, 0.0);
                    let actual = parts.matte.outer_surface(origin, Vec3::Y).expect(
                        "apron needs continuous cloth over the shoulder, not separate tabs",
                    );
                    assert!(
                        support.distance(actual) > 0.012 && support.distance(actual) < 0.03,
                        "shoulder strap must fit its actual layered support"
                    );
                }
            }
        }
    }

    #[test]
    fn apron_panel_overlaps_actual_torso_waistband_on_body_and_robe_variants() {
        for woman in [false, true] {
            for build in 0..3 {
                for model in [CreatureModel::Human, CreatureModel::Mage] {
                    let look = Look::with_choice(
                        model,
                        7,
                        Some(Variant {
                            woman,
                            build,
                            ..default()
                        }),
                    );
                    let body = HumanoidBody::resolve(&look);
                    let support = torso_garment(body, TorsoMaterial::Cloth, false);
                    let retained = if model == CreatureModel::Mage {
                        crate::creatures::robe::neutral_outer_envelope(look.v.shade, body)
                    } else {
                        Vec::new()
                    };
                    let clearance = Vec2::new(0.25, 0.30);
                    let mut upper = Parts::default();
                    upper.set_transform(Affine3A::from_scale_rotation_translation(
                        storybook_part(Plan::Biped, J::Torso),
                        Quat::IDENTITY,
                        body.torso,
                    ));
                    emit_torso(&mut upper, OuterwearAppearance::Apron, body, &support);
                    let mut lower = Parts::default();
                    emit_lower(
                        &mut lower,
                        OuterwearAppearance::Apron,
                        body,
                        clearance,
                        &retained,
                        &support,
                    );
                    let (low, high) = lower.matte.bounds();
                    // Independent world-space witness of the actual band. The
                    // old hip-local .045 root missed this entire overlap.
                    let band_y = body.torso.y + 0.057;
                    for x in [-0.04, 0.0, 0.04] {
                        let ray = Vec3::new(x, band_y, 0.0);
                        assert!(
                            upper.matte.outer_surface(ray, Vec3::Z).is_some(),
                            "fixture must hit the emitted waistband"
                        );
                        assert!(
                            lower.matte.outer_surface(ray, Vec3::Z).is_some(),
                            "hanging panel overlaps waistband: {model:?}, woman {woman}, build {build}"
                        );
                        for y in [0.055, 0.075, 0.095] {
                            assert!(
                                lower
                                    .matte
                                    .outer_surface(Vec3::new(x, y, 0.0), Vec3::Z)
                                    .is_some(),
                                "no exposed underdress between bib and panel"
                            );
                        }
                    }
                    assert!(
                        high.y >= body.torso.y + 0.10,
                        "reserve overlap for independently moving torso and skirt drape"
                    );
                    let length = lower_length(OuterwearAppearance::Apron).unwrap();
                    assert!(
                        (low.y - (0.045 - length)).abs() < 0.0001,
                        "raising root does not move established hem/floor clearance"
                    );
                    assert!(low.z > clearance.y, "retained-layer clearance is preserved");
                }
            }
        }
    }

    #[test]
    fn apron_tunic_end_depths_keep_clearance_without_a_horizontal_shelf() {
        let support = [0.34, 0.34, 0.34, 0.20, 0.20, 0.20];
        let depth = apron_depth_envelope(&support, 0.03);
        for (actual, required) in depth.iter().zip(support) {
            assert!(*actual >= required);
        }
        for pair in depth.windows(2) {
            assert!((pair[1] - pair[0]).abs() <= 0.010501);
        }
        assert_eq!(apron_depth_envelope(&[0.2; 6], 0.03), vec![0.2; 6]);
    }

    fn wearer(woman: bool) -> HumanoidBody {
        HumanoidBody::resolve(&Look::with_choice(
            CreatureModel::Human,
            7,
            Some(Variant { woman, ..default() }),
        ))
    }
    #[test]
    fn sleeve_support_reserves_unsampled_protrusions_and_clipped_edges() {
        let triangles = [
            [
                Vec3::new(0.09, 0.35, 0.03),
                Vec3::new(0.07, 0.30, 0.02),
                Vec3::new(0.08, 0.32, 0.04)
            ],
            [
                Vec3::new(0.20, 1.20, 0.0),
                Vec3::new(0.0, -0.20, 0.0),
                Vec3::new(0.0, -0.20, 0.02)
            ],
        ];
        let support = sleeve_support::<4>(triangles.into_iter(), 1.0, 0.0);
        // Dense barycentric witnesses, including geometry outside the sleeve,
        // must fit the correct axial strip, without reserving its entire mesh.
        for triangle in triangles {
            for u in 0..=100 {
                for v in 0..=100 - u {
                    let u = u as f32 / 100.0;
                    let v = v as f32 / 100.0;
                    let point = triangle[0] * (1.0 - u - v) + triangle[1] * u + triangle[2] * v;
                    if (0.0..=1.0).contains(&point.y) {
                        let row = (((1.0 - point.y) * 4.0).floor() as usize).min(3);
                        assert!(point.x.hypot(point.z) <= support[row] + 1e-6);
                    }
                }
            }
        }
        assert!(support[0] < 0.18 && support[3] < 0.08);
    }

    #[test]
    fn robe_upper_sleeve_covers_positive_shoulder_dome_and_overlaps_elbow() {
        let mut p = Parts::default();
        p.metal.blob(
            Vec3::new(0.0, 0.015, 0.0),
            Vec3::new(0.07, 0.065, 0.07),
            1,
            0.0,
            STEEL,
        );
        let before = p.metal.bounds();
        emit_robe_sleeve(&mut p, OuterwearAppearance::Robe, 0.31, 1.0, true);
        assert_eq!(p.metal.bounds(), before);
        let top = p
            .matte
            .outer_surface(Vec3::new(0.0, 0.015, 0.0), Vec3::Y)
            .unwrap();
        assert!(top.y >= 0.099, "closed cloth cap above existing deltoid");
        assert!(
            p.matte.bounds().0.y <= -0.309,
            "upper sleeve crosses the .30 elbow joint"
        );
    }

    #[test]
    fn prepared_radial_support_matches_direct_rays_on_layered_limbs() {
        for limb in [Vec3::NEG_Y, Vec3::new(0.22, -0.87, 0.41).normalize()] {
            let mut p = Parts::default();
            p.skin.blob(Vec3::ZERO, Vec3::splat(0.065), 12, 0.0, Vec3::ONE);
            let wrist = limb * 0.26;
            p.skin.tube(
                &[Vec3::ZERO, wrist * 0.43, wrist],
                &[Vec2::splat(0.065), Vec2::new(0.07, 0.055), Vec2::splat(0.04)],
                20,
                &|_, _, _| Vec3::ONE,
            );
            p.metal.prism(limb * 0.04, limb * 0.23, 0.085, 0.057, 12, STEEL, 0.0);
            p.set_transform(Affine3A::from_quat(Quat::from_rotation_arc(Vec3::NEG_Y, limb)));
            let support = fitting::RadialSurface::new(
                arm_support(&p).into_iter().flat_map(Builder::surface_triangles),
            );
            for row in 0..=60 {
                let y = 0.04 - row as f32 * 0.005;
                for col in 0..48 {
                    let a = col as f32 / 48.0 * TAU;
                    let out = Vec3::new(a.sin(), 0.0, a.cos());
                    let origin = Vec3::Y * y;
                    let reference = arm_support(&p)
                        .into_iter()
                        .filter_map(|builder| builder.outer_surface(origin, out))
                        .map(|hit| (hit - origin).dot(out))
                        .reduce(f32::max);
                    let candidate = support.radius(y, out);
                    match (reference, candidate) {
                        (Some(a), Some(b)) => assert!((a - b).abs() < 0.00002),
                        (None, None) => {},
                        pair => panic!("radial query differs at {y} {out:?}: {pair:?}"),
                    }
                }
            }
        }
    }

    #[test]
    fn mummy_forearm_windings_cover_retained_surface_without_replacing_it() {
        let mut p = Parts::default();
        p.metal
            .prism(Vec3::ZERO, Vec3::Y * -0.26, 0.05, 0.04, 12, STEEL, 0.0);
        let before = p.metal.bounds();
        emit_robe_sleeve(&mut p, OuterwearAppearance::MummyWrapping, 0.26, 1.0, false);
        assert_eq!(p.metal.bounds(), before);
        assert!(!p.matte.is_empty());
        let (low, high) = p.matte.bounds();
        assert!(low.y < -0.23 && high.y > -0.03);
        assert!(high.x > 0.05, "windings remain above retained arm armor");
    }

    #[test]
    fn apron_is_front_only_and_reserves_the_supplied_outer_layer() {
        for woman in [false, true] {
            let body = wearer(woman);
            let clearance = Vec2::new(0.25, 0.30);
            let mut p = Parts::default();
            emit_lower(
                &mut p,
                OuterwearAppearance::Apron,
                body,
                clearance,
                &[],
                &torso_garment(body, TorsoMaterial::Cloth, false),
            );
            assert!(!p.matte.is_empty());
            let (lo, hi) = p.matte.bounds();
            assert!(lo.is_finite() && hi.is_finite());
            assert!(lo.z > clearance.y, "apron clears retained hip layers");
            assert!(lo.y < -0.49 && hi.y > 0.04, "full knee-length panel");
            let mut cape = Parts::default();
            emit_lower(
                &mut cape,
                OuterwearAppearance::OperaCloak,
                body,
                clearance,
                &[],
                &torso_garment(body, TorsoMaterial::Cloth, false),
            );
            assert!(
                cape.matte.is_empty(),
                "capes use the shoulder drape, not apron geometry"
            );
        }
    }
    #[test]
    fn hanging_equipment_is_a_dedicated_synchronized_skirt_drape() {
        use crate::creatures::outfit::Equipment;
        use crate::creatures::rogue_tests::spawn_one;
        for name in ["apron", "mummy-wrapping"] {
            let base = Look::with_choice(
                CreatureModel::Human,
                17,
                Some(Variant {
                    woman: true,
                    ..default()
                }),
            )
            .dressed(Wardrobe::RoyalPrincess);
            let (_, native, _, _) = spawn_one(&base);
            let mut equipment = Equipment::default();
            equipment.select(name).unwrap();
            let (_, worn, _, _) = spawn_one(&base.equipped(equipment));
            assert_eq!(
                worn.skirt_layers.len(),
                native.skirt_layers.len() + 1,
                "{name}: retained layers plus independent equipment drape"
            );
            assert_eq!(
                worn.drapes
                    .iter()
                    .filter(|(entity, kind)| worn.skirt_layers.contains(entity)
                        && matches!(kind, Drape::Skirt(_)))
                    .count(),
                worn.skirt_layers.len()
            );
        }
    }

    #[test]
    fn apron_and_wrap_tails_clear_retained_flared_skirt_at_each_height() {
        for appearance in [
            OuterwearAppearance::Apron,
            OuterwearAppearance::MummyWrapping,
        ] {
            let body = wearer(true);
            let support: Vec<_> = (0..=64)
                .map(|row| {
                    let t = row as f32 / 64.0;
                    Vec3::new(0.0, 0.045 - 0.6 * t, 0.20 + 0.32 * t)
                })
                .collect();
            let mut p = Parts::default();
            emit_lower(
                &mut p,
                appearance,
                body,
                Vec2::new(0.25, 0.20),
                &support,
                &torso_garment(body, TorsoMaterial::Cloth, false),
            );
            let length = lower_length(appearance).unwrap();
            let x = if appearance == OuterwearAppearance::MummyWrapping {
                -0.10 * body.build
            } else {
                0.0
            };
            for t in [0.2, 0.5, 0.9] {
                let y = 0.045 - length * t;
                let hit = p
                    .matte
                    .outer_surface(Vec3::new(x, y, 0.0), Vec3::Z)
                    .expect("hanging front panel");
                let expected_front = 0.20 + 0.32 * (0.045 - y) / 0.6;
                assert!(
                    hit.z > expected_front + 0.025,
                    "{appearance:?}: {hit:?} must clear retained flare {expected_front}"
                );
            }
        }
    }

    #[test]
    fn wrappers_and_aprons_fit_both_adult_torso_shapes() {
        for woman in [false, true] {
            let body = wearer(woman);
            let mut support = torso_shape(body, Some(TorsoMaterial::Leather), false);
            support.inflate(0.025);
            for kind in [
                OuterwearAppearance::MummyWrapping,
                OuterwearAppearance::Apron,
                OuterwearAppearance::Robe,
            ] {
                let mut p = Parts::default();
                emit_torso(&mut p, kind, body, &support);
                assert!(!p.matte.is_empty());
                let (lo, hi) = p.matte.bounds();
                assert!(lo.is_finite() && hi.is_finite());
                assert!(hi.y > 0.36 && lo.y < 0.10);
            }
        }
    }
    #[test]
    fn robe_sleeve_clears_existing_armour_and_forms_a_real_bell() {
        let mut p = Parts::default();
        p.metal
            .prism(Vec3::ZERO, Vec3::Y * -0.26, 0.085, 0.065, 12, STEEL, 0.0);
        let before = p.metal.bounds();
        emit_robe_sleeve(&mut p, OuterwearAppearance::Robe, 0.26, 1.0, false);
        assert_eq!(p.metal.bounds(), before, "underlying armour remains intact");
        for y in [-0.025, -0.13, -0.245] {
            let origin = Vec3::Y * y;
            for direction in [Vec3::X, Vec3::NEG_X, Vec3::Z, Vec3::NEG_Z] {
                let armour = p.metal.outer_surface(origin, direction).unwrap();
                let cloth = p.matte.outer_surface(origin, direction).unwrap();
                assert!((cloth - origin).length() > (armour - origin).length() + 0.009);
            }
        }
        let elbow = p.matte.outer_surface(Vec3::Y * -0.01, Vec3::X).unwrap().x;
        let wrist = p.matte.outer_surface(Vec3::Y * -0.25, Vec3::X).unwrap().x;
        assert!(
            wrist > elbow + 0.015,
            "bell cuff widens rather than repainting plate"
        );
        let mut other = Parts::default();
        emit_robe_sleeve(&mut other, OuterwearAppearance::Apron, 0.26, 1.0, false);
        assert!(other.matte.is_empty());
    }
}
