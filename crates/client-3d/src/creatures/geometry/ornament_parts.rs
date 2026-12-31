//! Sewn torso details fitted from garment recipes, independent of species.
use super::*;
use crate::sdf::Sculpt;

/// Select the collar's cut from the composed neck layer and the wearer's
/// haircut, not the creature species. A hood bib owns the same collar zone.
#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub(super) enum CollarCut {
    #[default]
    Raised,
    NapeClear,
    Covered,
}

impl CollarCut {
    pub(super) fn resolve(look: &Look, outfit: Outfit) -> Self {
        if outfit
            .neck_drape
            .is_some_and(|drape| drape.hood_mount.is_some())
            || look
                .equipment
                .outerwear()
                .is_some_and(|kind| kind.recipe().front_cowl(look.woman()))
        {
            Self::Covered
        } else if hair::nape_hair(look) {
            Self::NapeClear
        } else {
            Self::Raised
        }
    }
}

#[derive(Default)]
pub(super) struct Fit<'a> {
    pub neckline: Option<NecklineCut>,
    pub scarf_tail: Option<&'a FittedStrap>,
    pub collar: CollarCut,
}

/// An open-neck standing collar that belongs to the composed garment. The
/// rounded rear and flared side walls end below the pinned scalp; the exposed
/// surface also contributes to loose-hair contact. Use a single field for both
/// consumers so a different wardrobe never leaves a phantom collider.
pub(super) fn high_collar_support(body: HumanoidBody) -> Sculpt {
    use crate::sdf::Shape::{Beyond, Ellipsoid};
    let width = body.build.clamp(0.85, 1.15);
    let mut collar = Sculpt::default();
    collar
        .add(
            Ellipsoid(
                Vec3::new(0.0, 0.52, -0.018),
                Vec3::new(0.113 * width, 0.062, 0.092),
            ),
            0.0,
        )
        .add(
            Ellipsoid(
                Vec3::new(0.0, 0.574, -0.023),
                Vec3::new(0.102 * width, 0.052, 0.083),
            ),
            0.018,
        )
        // The inner throat stays open, not a solid plug through the neck.
        .carve(
            Ellipsoid(
                Vec3::new(0.0, 0.56, 0.025),
                Vec3::new(0.068 * width, 0.12, 0.080),
            ),
            0.003,
        )
        .carve(Beyond(Vec3::Z, 0.030), 0.003)
        .carve(Beyond(Vec3::NEG_Y, -0.482), 0.004);
    collar
}

/// Seat both shoulder bindings and their metal hardware on the retained
/// torso surface. The recipe can be transferred to another wearer.
fn cross_straps(p: &mut Parts, body: HumanoidBody, shape: &Sculpt, hide: Vec3, metal: Vec3) {
    let leather_surface = atop_ribbon(BODICE_BINDING_CLEARANCE);
    for side in [-1., 1.] {
        let shoulder = Vec2::new(body.shoulder(side).x * 0.68, 0.52);
        let (ring, front_end, back_end) = body.bust.map_or_else(
            || {
                let x = shoulder.x * 0.85;
                (Vec2::new(x, 0.42), 0.35, 0.30)
            },
            |bust| {
                let (c, r) = bust.mass(side, 0.);
                (
                    Vec2::new(c.x + side * r.x * 0.33, c.y + 0.068),
                    c.y,
                    bust.fold + 0.019,
                )
            },
        );
        let strap = [
            (shoulder, 0.021),
            (ring, 0.018),
            (Vec2::new(ring.x, front_end), 0.015),
        ];
        let front = FittedStrap::fit(
            shape,
            &strap,
            true,
            leather_surface,
            StrapEdgePolicy::EndUnsupportedRows,
        );
        front.emit(&mut p.matte, hide * 1.3, true);
        let back = [
            (shoulder, 0.017),
            (Vec2::new(side * 0.088, 0.451), 0.015),
            (Vec2::new(0., 0.371), 0.015),
            (Vec2::new(-side * 0.085, back_end), 0.014),
        ];
        fitted_ribbon(
            &mut p.matte,
            shape,
            &back,
            false,
            // Keep both bindings outside the skin shell. At their crossing
            // the outer binding clears the thickness of the inner one.
            if side < 0. {
                leather_surface
            } else {
                atop_ribbon(leather_surface)
            },
            hide,
        );
        if let Some(mount) = front.at_height(ring.y) {
            p.gold.torus(
                mount.position + mount.normal * 0.002,
                mount.normal,
                0.024,
                0.005,
                14,
                5,
                metal,
            );
        }
    }
}

/// Sewn surface details belong to the inner top. Run this phase after
/// the top's seams are emitted, before adding armor, cowls, bibs or wraps.
/// The actual inner tessellation can clear a binding without lifting the
/// embroidery onto any unrelated garment later placed in the same builder.
pub(super) fn emit_inner(
    p: &mut Parts,
    ornament: TorsoOrnament,
    body: HumanoidBody,
    support: &Sculpt,
) {
    let TorsoOrnament::VineScrolls { thread, .. } = ornament else {
        return;
    };
    let emitted: Vec<_> = p.matte.surface_triangles().collect();
    for side in [-1., 1.] {
        let path: Vec<_> = (0..=20)
            .map(|i| {
                let t = i as f32 / 20.;
                (
                    Vec2::new(
                        side * body.build * (0.024 + 0.098 * t + 0.018 * (TAU * t).sin()),
                        0.036 + t * 0.269,
                    ),
                    0.006,
                )
            })
            .collect();
        let mut ribbon = FittedStrap::fit(
            support,
            &path,
            true,
            0.006,
            StrapEdgePolicy::EndUnsupportedRows,
        );
        ribbon.clear_front_surface(&emitted, fitting::RIBBON_LAYER_EASE);
        ribbon.emit(&mut p.gold, thread, true);
    }
}

fn court_collar(p: &mut Parts, color: Vec3, trim: Vec3) {
    for side in [-1., 1.] {
        let at = |i: usize, t: f32| {
            let a = 0.49 + i as f32 * 0.223;
            Vec3::new(
                side * a.sin() * (0.1 + 0.062 * t),
                0.47 + t * (0.105 + 0.039 * a.sin()),
                a.cos() * (0.082 + 0.037 * t),
            )
        };
        for i in 0..12 {
            let q = [at(i, 0.), at(i, 1.), at(i + 1, 1.), at(i + 1, 0.)];
            p.matte.quad_out(q, Vec3::Y * 0.51, color * 0.62);
            p.matte.quad_out(q, Vec3::Y * 0.71, color * 0.77);
            p.gold
                .prism(at(i, 1.), at(i + 1, 1.), 0.006, 0.006, 5, trim, 0.);
        }
    }
}

pub(super) fn emit(
    p: &mut Parts,
    ornament: TorsoOrnament,
    body: HumanoidBody,
    garment: &Sculpt,
    skin: &Sculpt,
    fit: Fit<'_>,
) {
    let Fit {
        neckline,
        scarf_tail,
        collar: collar_cut,
    } = fit;
    let b = body.build;
    let (sh, w) = (body.shoulders * b, body.waist * b);
    match ornament {
        TorsoOrnament::LacedFront { cord } => {
            // The baldric crosses the third tie at the sternum. Seat that tie
            // in the strap's 4 mm of ease, leaving the exposed ties raised.
            // The fourth tie sits across an open bodice. Keep it only
            // on a full-height jerkin.
            let ties = if neckline.is_some() { 3 } else { 4 };
            for k in 0..ties {
                let height = 0.1 + k as f32 * 0.08;
                let rise = if k == 2 { 0.002 } else { 0.012 };
                fitted_ribbon(
                    &mut p.matte,
                    garment,
                    &[
                        (Vec2::new(-0.021 * b, height - 0.014), 0.004),
                        (Vec2::new(0.021 * b, height + 0.014), 0.004),
                    ],
                    true,
                    rise,
                    cord,
                );
            }
        }
        TorsoOrnament::Placket { color } => {
            // The placket rises to the collar, or to a point beneath
            // her plunge.
            let top = neckline.map_or(0.49, |cut| cut.bottom - 0.012);
            let tip = if neckline.is_some() { 0.008 } else { 0.025 * b };
            fitted_panel(
                &mut p.matte,
                skin,
                &[
                    (0.02, 0.025 * b),
                    ((0.02 + top) * 0.5, 0.031 * b),
                    (top, tip),
                ],
                true,
                0.01,
                color,
            );
            fitted_band(&mut p.matte, skin, 0.035, 0.07, 0.006, color * 0.8);
        }
        TorsoOrnament::RivetedVest { strap, rivets } => {
            emit_riveted_vest(p, body, garment, garment, strap, rivets);
        }
        TorsoOrnament::StitchedFront { thread } => {
            for k in 0..3 {
                let height = 0.2 + k as f32 * 0.04;
                embroidery_parts::StitchProfile {
                    radius: 0.005,
                    max_step: 0.01,
                }
                .emit(
                    &mut p.matte,
                    &[Vec2::new(0.015 * b, height), Vec2::new(0.095 * b, height)],
                    &|uv| {
                        torso_surface_hit(garment, uv.x, uv.y, true).map(|at| at + Vec3::Z * 0.006)
                    },
                    thread,
                );
            }
        }
        TorsoOrnament::HighCollar {
            collar,
            pads,
            cravat,
            buttons,
        } => {
            // A stand-up collar framing the head from behind.
            // Plum shoulder pads remain distinct from the dark cape.
            for side in [-1.0f32, 1.0] {
                p.matte.blob(
                    Vec3::new(side * 0.2 * b * body.profile.shoulders, 0.47, 0.0),
                    Vec3::new(0.085, 0.045, 0.09),
                    2,
                    0.0,
                    pads,
                );
            }
            match collar_cut {
                CollarCut::Raised => tube(
                    &mut p.matte,
                    &[
                        Vec3::new(0.0, 0.5, -0.05),
                        Vec3::new(0.0, 0.58, -0.08),
                        Vec3::new(0.0, 0.67, -0.11),
                    ],
                    &[(0.11, 0.085), (0.13, 0.095), (0.155, 0.105)],
                    collar,
                ),
                CollarCut::NapeClear => high_collar_support(body).mesh(
                    &mut p.matte,
                    Vec3::new(-0.145, 0.465, -0.125),
                    Vec3::new(0.145, 0.64, 0.05),
                    0.012,
                    &|_, _| collar,
                ),
                CollarCut::Covered => {}
            }
            // His cravat closes the shirt front; her fitted bodice keeps
            // its open neckline, as on the adult female concept sheet.
            if !body.woman {
                fitted_ribbon(
                    &mut p.matte,
                    garment,
                    &[
                        (Vec2::new(0.0, 0.46), 0.024 * b),
                        (Vec2::new(0.0, 0.36), 0.02 * b),
                        (Vec2::new(0.0, 0.26), 0.012 * b),
                    ],
                    true,
                    0.01,
                    cravat,
                );
            }
            for side in [-1.0f32, 1.0] {
                for k in 0..3 {
                    emit_sewn_stud(
                        &mut p.metal,
                        garment,
                        Vec2::new(side * 0.055, 0.13 + k as f32 * 0.08),
                        0.011,
                        buttons,
                    );
                }
            }
        }

        TorsoOrnament::Corset { metal, gem } => royal_parts::corset(p, body, skin, metal, gem),
        TorsoOrnament::Harness {
            strap: color,
            ring: ring_color,
            shoulder_straps,
        } => {
            // The ring follows the same resolved ribbon as the chest strap.
            for front in [true, false] {
                let path = [
                    (Vec2::new(0.15 * sh, 0.45), 0.026 * b),
                    (Vec2::new(0.05 * b, 0.33), 0.026 * b),
                    (Vec2::new(-0.06 * b, 0.21), 0.026 * b),
                    (Vec2::new(-0.13 * w, 0.05), 0.022 * b),
                ];
                let mut strap = FittedStrap::fit(
                    garment,
                    &path,
                    front,
                    0.016,
                    StrapEdgePolicy::EndUnsupportedRows,
                );
                if let Some(inner) = scarf_tail.filter(|_| front) {
                    strap.clear_front_layer(inner, RIBBON_LAYER_EASE);
                }
                strap.emit(&mut p.satin, color, true);
                if front {
                    if let Some(at) = strap.at_height(0.31) {
                        let dy = (at.rotation * Vec3::Y).y.abs() * 0.03;
                        let ends = [0.31 - dy, 0.31 + dy].map(|height| {
                            let end = strap.at_height(height)?;
                            Some((strap.sample_projected(end.position.truncate())?, end.normal))
                        });
                        if let [Some((a, na)), Some((z, nz))] = ends {
                            let along = (z - a).normalize_or(Vec3::Y);
                            let normal = na + nz;
                            let normal =
                                (normal - along * normal.dot(along)).normalize_or(at.normal);
                            let center = (a + z) * 0.5 + normal * 0.008;
                            let emit = |builder: &mut Builder, center| {
                                builder.torus(center, normal, 0.03, 0.008, 14, 4, ring_color);
                            };
                            let mut ring = Builder::default();
                            emit(&mut ring, center);
                            // Keep the hardware rigid. Its finite footprint can
                            // cross a convex ribbon even when the two chord
                            // endpoints are seated. Translate only its depth
                            // to clear the retained ribbon under that footprint.
                            let mut lift = 0.0f32;
                            for tri in ring.surface_triangles() {
                                for i in 0..=4 {
                                    for j in 0..=4 - i {
                                        let point = tri[0]
                                            + (tri[1] - tri[0]) * (i as f32 / 4.0)
                                            + (tri[2] - tri[0]) * (j as f32 / 4.0);
                                        if let Some(support) =
                                            strap.sample_projected(point.truncate())
                                        {
                                            lift = lift.max(support.z + 0.0005 - point.z);
                                        }
                                    }
                                }
                            }
                            emit(&mut p.metal, center + Vec3::Z * lift);
                        }
                    }
                }
            }
            if let Some(color) = shoulder_straps {
                emit_shoulder_straps(
                    p,
                    body,
                    skin,
                    ShoulderStrapProfile {
                        chest_fraction: 5.0 / 9.0,
                        shoulder_fraction: 0.48,
                        chest_drop: 0.09,
                        half_width: 0.032,
                    },
                    color,
                    None,
                );
            }
        }
        TorsoOrnament::CrossStraps { leather, metal } => {
            cross_straps(p, body, garment, leather, metal);
        }
        TorsoOrnament::StockAndButtons {
            stock,
            buttons,
            belt,
        } => {
            // A stock closes the throat of a closed-front waistcoat. An
            // authored opening owns that area instead; buttons stay on cloth.
            if neckline.is_none() {
                fitted_ribbon(
                    &mut p.matte,
                    skin,
                    &[
                        (Vec2::new(0.0, 0.5), 0.03 * b),
                        (Vec2::new(0.0, 0.43), 0.024 * b),
                        (Vec2::new(0.0, 0.37), 0.012 * b),
                    ],
                    true,
                    0.012,
                    stock,
                );
            }
            let low = 0.12;
            let high = neckline.map_or(0.315, |cut| 0.315_f32.min(cut.bottom - 0.022));
            for k in 0..4 {
                let y = if neckline.is_some() {
                    low + (high - low) * k as f32 / 3.0
                } else {
                    low + k as f32 * 0.065
                };
                let (at, normal) = torso_surface_frame(skin, Vec2::new(0.0, y), true);
                p.metal
                    .blob(at + normal * 0.012, Vec3::splat(0.012), 0, 0.0, buttons);
            }
            fitted_band(&mut p.satin, skin, 0.035, 0.07, 0.008, belt);
        }
        TorsoOrnament::LeafBodice { leaves, pin } => {
            // The sewn leaves follow the composed cloth instead of growing
            // from the underlying skin like free-standing foliage. Fit their
            // three rows under the resolved neckline, leaving the pin clear.
            for k in 0..9 {
                let x = ((k % 3) as f32 - 1.0) * 0.07 * b;
                let top = neckline.map_or(0.37, |cut| {
                    if 0.37 > cut.bottom && x.abs() < cut.edge(0.37) + 0.012 {
                        0.37_f32.min(cut.bottom - 0.006)
                    } else {
                        0.37
                    }
                });
                let spacing = (top - 0.23) * 0.5;
                let y = 0.23 + (k / 3) as f32 * spacing;
                sewn_leaf(
                    &mut p.matte,
                    garment,
                    Vec2::new(x, y),
                    Vec2::new(x * 3.0, -1.0).normalize(),
                    (spacing + 0.01).clamp(0.045, 0.08),
                    0.03 * b,
                    leaves * (0.85 + 0.3 * rand(98, k)),
                );
            }
            // The pin belongs to the composed surface, including an exposed
            // skin opening. Bury its back slightly instead of floating the
            // whole ornament beyond its own depth.
            if let Some(at) = torso_surface_hit(garment, 0.0, 0.1, true) {
                let normal = sculpt_surface_normal(garment, at, Vec3::Z);
                p.metal.blob(
                    at + normal * 0.008,
                    Vec3::new(0.022, 0.03, 0.01),
                    0,
                    0.0,
                    pin,
                );
            }
        }
        TorsoOrnament::VineScrolls {
            thread,
            court_collar: collar,
        } => {
            // The scrolls were sewn before the over-layers. The collar is
            // a separate neck-layer ornament that yields to a hood's cowl.
            if let Some(color) = collar.filter(|_| collar_cut != CollarCut::Covered) {
                court_collar(p, color, thread);
            }
        }
        TorsoOrnament::NeckBandAndDisc { metal } => {
            // The sewn facing frames an open neckline. Carry the gold
            // band down to the disc so it never bridges the opening.
            let y = if neckline.is_some() { 0.07 } else { 0.43 };
            fitted_band(&mut p.metal, skin, y - 0.01, y + 0.01, 0.01, metal);
            let (at, normal) = torso_surface_frame(skin, Vec2::new(0.0, 0.07), true);
            p.metal
                .torus(at + normal * 0.02, normal, 0.03, 0.01, 14, 4, metal);
            p.metal
                .blob(at + normal * 0.022, Vec3::splat(0.02), 0, 0.0, metal * 0.8);
        }
        TorsoOrnament::KnottedSash { sash, scarf } => {
            // A knotted sash binds the torn cloth at the waist.
            fitted_band(&mut p.matte, garment, 0.02, 0.07, 0.01, sash);
            let (at, normal) = torso_surface_frame(garment, Vec2::new(0.05 * b, 0.045), true);
            p.matte.blob(
                at + normal * 0.02,
                Vec3::new(0.03, 0.025, 0.018),
                1,
                0.0,
                sash,
            );
            if let Some(color) = scarf {
                // The cowl of the cloak falls in a long scarf down the front.
                fitted_ribbon(
                    &mut p.matte,
                    garment,
                    &NecklineCut::scarf_path(
                        body,
                        neckline,
                        [
                            (Vec2::new(-0.07 * b, 0.47), 0.04 * b),
                            (Vec2::new(-0.06 * b, 0.32), 0.042 * b),
                            (Vec2::new(-0.05 * b, 0.16), 0.036 * b),
                        ],
                    ),
                    true,
                    0.016,
                    color,
                );
            }
        }
    }
}

/// A small closed leaf sewn against an existing front surface. Sample a
/// bounded longitudinal profile once; its raised, lightly pigmented midrib
/// follows the same support as the two tapered edges. No separate vein mesh
/// or free-standing stem is needed.
fn sewn_leaf(
    builder: &mut Builder,
    support: &Sculpt,
    root: Vec2,
    direction: Vec2,
    length: f32,
    half_width: f32,
    color: Vec3,
) {
    const PROFILE: [(f32, f32); 6] = [
        (0.0, 0.12),
        (0.18, 0.68),
        (0.38, 1.0),
        (0.60, 0.84),
        (0.82, 0.42),
        (1.0, 0.035),
    ];
    let across = Vec2::new(-direction.y, direction.x);
    let mut outer = [[Vec3::ZERO; 3]; PROFILE.len()];
    let mut inner = outer;
    let mut pigment = [[color; 3]; PROFILE.len()];
    for (row, (t, width)) in PROFILE.into_iter().enumerate() {
        for (column, u) in [-1.0_f32, 0.0, 1.0].into_iter().enumerate() {
            let uv = root + direction * length * t + across * half_width * width * u;
            let midrib = (1.0 - u.abs()) * (t * PI).sin();
            let clearance = 0.005 + 0.003 * t + 0.004 * midrib;
            let Some(at) = torso_surface_hit_offset(support, uv.x, uv.y, true, clearance) else {
                // A sewn patch may not invent support across a real gap.
                return;
            };
            let normal = sculpt_surface_normal(support, at, Vec3::Z);
            outer[row][column] = at;
            inner[row][column] = at - normal * 0.0045;
            pigment[row][column] = color * (0.96 + 0.15 * midrib);
        }
    }
    for row in 0..PROFILE.len() - 1 {
        let next = row + 1;
        for col in 0..2 {
            // The path travels down the torso; across points to the right.
            // Winding both top triangles toward +Z retains the shaded midrib.
            builder.tri_colors(
                [outer[row][col], outer[next][col], outer[next][col + 1]],
                [
                    pigment[row][col],
                    pigment[next][col],
                    pigment[next][col + 1],
                ],
            );
            builder.tri_colors(
                [outer[row][col], outer[next][col + 1], outer[row][col + 1]],
                [
                    pigment[row][col],
                    pigment[next][col + 1],
                    pigment[row][col + 1],
                ],
            );
            builder.quad_out(
                [
                    inner[row][col],
                    inner[row][col + 1],
                    inner[next][col + 1],
                    inner[next][col],
                ],
                outer[row][col] + Vec3::Z * 0.01,
                color * 0.80,
            );
        }
        let inside = (outer[row][1] + inner[row][1] + outer[next][1] + inner[next][1]) * 0.25;
        for col in [0, 2] {
            builder.quad_out(
                [
                    outer[row][col],
                    outer[next][col],
                    inner[next][col],
                    inner[row][col],
                ],
                inside,
                color * 0.82,
            );
        }
    }
    for (end, adjacent) in [(0, 1), (PROFILE.len() - 1, PROFILE.len() - 2)] {
        let inside = (outer[adjacent][1] + inner[adjacent][1]) * 0.5;
        for col in 0..2 {
            builder.quad_out(
                [
                    outer[end][col],
                    outer[end][col + 1],
                    inner[end][col + 1],
                    inner[end][col],
                ],
                inside,
                color * 0.82,
            );
        }
    }
}

/// A flat, pointed leaf from `root` along `dir`, broad a third of the way out.
/// Shared by sewn foliage, crowns and plant models.
pub(super) fn leaf(b: &mut Builder, root: Vec3, dir: Vec3, len: f32, width: f32, color: Vec3) {
    let dir = dir.normalize_or(Vec3::NEG_Y);
    let across = dir.cross(Vec3::Y).normalize_or(Vec3::X);
    let bend = across.cross(dir).normalize_or(Vec3::Z) * len * 0.08;
    let path = [
        root,
        root + dir * len * 0.3 + bend * 0.5,
        root + dir * len * 0.7 + bend,
        root + dir * len + bend * 0.6,
    ];
    let radii = [
        Vec2::new(width * 0.25, 0.004),
        Vec2::new(width, 0.005),
        Vec2::new(width * 0.65, 0.004),
        Vec2::splat(0.0015),
    ];
    b.tube_framed(
        &path,
        &radii,
        6,
        &|_, _, t| color * (0.88 + 0.24 * (t * PI).sin()),
        Some(across),
    );
}

/// Shoulder support may bridge a layer edge; hardware still seats on the
/// actual garment, never on the smoothed shoulder-only envelope.
pub(super) fn emit_riveted_vest(
    p: &mut Parts,
    body: HumanoidBody,
    garment: &Sculpt,
    shoulders: &Sculpt,
    strap: Vec3,
    rivets: Vec3,
) {
    // A riveted leather vest on shoulder straps.
    emit_shoulder_straps(
        p,
        body,
        shoulders,
        ShoulderStrapProfile {
            chest_fraction: 11.0 / 18.0,
            shoulder_fraction: 0.52,
            chest_drop: 0.10,
            half_width: 0.030,
        },
        strap,
        Some(garment),
    );
    for k in 0..3 {
        emit_sewn_stud(
            &mut p.metal,
            garment,
            Vec2::new(-0.1 + k as f32 * 0.1, 0.16),
            0.012,
            rivets,
        );
    }
}

/// Both native recipes share the same finite-width surface construction. This
/// keeps their selected garment/skin support and their own style parameters.
fn emit_shoulder_straps(
    parts: &mut Parts,
    body: HumanoidBody,
    support: &Sculpt,
    profile: ShoulderStrapProfile,
    color: Vec3,
    lower_support: Option<&Sculpt>,
) {
    let core = super::super::anatomy::TorsoCoreProfile::biped(body);
    for side in [-1.0, 1.0] {
        let path = profile.path(core, side);
        let mut fitted = FittedShoulderStrap::fit(support, &path, 0.014);
        if let Some(garment) = lower_support {
            fitted.seat_lower(support, garment, path[0].0.y, profile.chest_drop / 3.0);
        }
        fitted.emit(&mut parts.satin, color);
    }
}

/// A shoulder ornament whose dome and rim belong to one local attachment.
pub(super) fn shoulder_disc(p: &mut Parts, side: f32, b: f32, trim: Vec3) {
    let center = Vec3::new(side * 0.01, 0.03, 0.0) * b;
    let radii = Vec3::new(0.06, 0.03, 0.065) * b;
    p.metal.blob(center, radii, 1, 0.0, trim * 0.85);
    // One frame for both pieces: the ring crowns the dome, rather than
    // cutting diagonally through it. Its lower half seats into the metal.
    p.metal.torus(
        center + Vec3::Y * (radii.y * 0.5),
        Vec3::Y,
        radii.x.min(radii.z) * 0.82,
        radii.y * 0.2,
        24,
        4,
        trim,
    );
}

/// Seat the same dome and rim together on the outer deltoid. A transformed
/// crown preserves the ornament's own proportions and its contact normal.
pub(super) fn fitted_shoulder_disc(
    p: &mut Parts,
    support: &Builder,
    side: f32,
    b: f32,
    trim: Vec3,
) {
    let normal = Vec3::new(side * 0.6, 0.8, 0.).normalize();
    let Some(seat) = support.outer_surface(Vec3::ZERO, normal) else {
        return;
    };
    let centered = Vec3::new(side * 0.01, 0.03, 0.) * b;
    let mut ornament = Parts::default();
    shoulder_disc(&mut ornament, side, b, trim);
    let rotation = Quat::from_rotation_arc(Vec3::Y, normal);
    let center = seat + normal * (0.010 * b);
    p.metal
        .absorb_fitted(ornament.metal, |at| center + rotation * (at - centered));
}

#[cfg(test)]
mod shoulder_disc_tests {
    use super::*;

    #[test]
    fn shoulder_disc_scales_its_entire_attachment_not_only_its_dome() {
        for side in [-1.0, 1.0] {
            let mut base = Parts::default();
            shoulder_disc(&mut base, side, 1.0, Vec3::ONE);
            let reference: Vec<_> = base.metal.surface_triangles().flatten().collect();
            for build in [0.7, 1.4] {
                let mut scaled = Parts::default();
                shoulder_disc(&mut scaled, side, build, Vec3::ONE);
                let points: Vec<_> = scaled.metal.surface_triangles().flatten().collect();
                assert_eq!(points.len(), reference.len());
                for (point, expected) in points.into_iter().zip(&reference) {
                    assert!(
                        (point / build).distance(*expected) < 0.000001,
                        "entire ornament must share wearer scale"
                    );
                }
            }
        }
    }

    #[test]
    fn shoulder_rim_stays_above_its_dome_equator() {
        for side in [-1.0, 1.0] {
            for build in [0.7, 1.0, 1.4] {
                let mut dome = Parts::default();
                dome.metal.blob(
                    Vec3::new(side * 0.01, 0.03, 0.0) * build,
                    Vec3::new(0.06, 0.03, 0.065) * build,
                    1,
                    0.0,
                    Vec3::ONE * 0.85,
                );
                let prefix = dome.metal.surface_triangles().count();
                let mut actual = Parts::default();
                shoulder_disc(&mut actual, side, build, Vec3::ONE);
                let rim: Vec<_> = actual
                    .metal
                    .surface_triangles()
                    .skip(prefix)
                    .flatten()
                    .collect();
                assert!(!rim.is_empty());
                assert!(
                    rim.iter().all(|p| p.y > 0.034 * build),
                    "rim must not slice through opposite sides of the dome"
                );
            }
        }
    }
    #[test]
    fn shoulder_rim_crown_is_visible_and_its_underside_seats_in_emitted_dome() {
        for side in [-1.0, 1.0] {
            for build in [0.7, 1.0, 1.4] {
                let center = Vec3::new(side * 0.01, 0.03, 0.0) * build;
                let mut dome = Parts::default();
                dome.metal.blob(
                    center,
                    Vec3::new(0.06, 0.03, 0.065) * build,
                    1,
                    0.0,
                    Vec3::ONE,
                );
                let prefix = dome.metal.surface_triangles().count();
                let mut actual = Parts::default();
                shoulder_disc(&mut actual, side, build, Vec3::ONE);
                let mut crowns = 0;
                let mut seats = 0;
                for point in actual.metal.surface_triangles().skip(prefix).flatten() {
                    let relative_y = (point.y - center.y) / build;
                    if (relative_y - 0.021).abs() > 0.000001
                        && (relative_y - 0.009).abs() > 0.000001
                    {
                        continue;
                    }
                    let surface = dome
                        .metal
                        .inner_surface(point.with_y(center.y + 0.1 * build), Vec3::NEG_Y)
                        .expect("ring crosses actual dome footprint");
                    if relative_y > 0.015 {
                        crowns += 1;
                        assert!(
                            point.y > surface.y + 0.0005 * build,
                            "raised crown stays visible around the whole dome"
                        );
                    } else {
                        seats += 1;
                        assert!(
                            point.y < surface.y - 0.0005 * build,
                            "rim underside must overlap the dome rather than float"
                        );
                    }
                }
                assert!(crowns >= 24 && seats >= 24);
            }
        }
    }
}

#[cfg(test)]
mod hardware_tests {
    use super::*;
    use crate::sdf::Shape;

    fn body() -> HumanoidBody {
        HumanoidBody::resolve(&Look::with_choice(CreatureModel::Human, 42, None))
    }

    fn ornaments() -> [TorsoOrnament; 3] {
        [
            TorsoOrnament::LeafBodice {
                leaves: Vec3::ONE,
                pin: Vec3::ONE,
            },
            TorsoOrnament::RivetedVest {
                strap: Vec3::ONE,
                rivets: Vec3::ONE,
            },
            TorsoOrnament::HighCollar {
                collar: Vec3::ONE,
                pads: Vec3::ONE,
                cravat: Vec3::ONE,
                buttons: Vec3::ONE,
            },
        ]
    }

    #[test]
    fn sewn_hardware_requires_its_garment_support() {
        for ornament in ornaments() {
            let mut parts = Parts::default();
            let empty = Sculpt::default();
            emit(&mut parts, ornament, body(), &empty, &empty, Fit::default());
            assert_eq!(
                parts.metal.surface_triangles().count(),
                0,
                "unsupported sewn hardware must not be emitted"
            );
        }
    }

    #[test]
    fn rivets_keep_supported_stations_without_fallback_neighbors() {
        let mut support = Sculpt::default();
        support.add(
            Shape::Ellipsoid(Vec3::new(0.0, 0.16, 0.0), Vec3::new(0.04, 0.025, 0.12)),
            0.0,
        );
        let mut parts = Parts::default();
        emit(
            &mut parts,
            ornaments()[1],
            body(),
            &support,
            &support,
            Fit::default(),
        );
        let points: Vec<_> = parts.metal.surface_triangles().flatten().collect();
        assert!(!points.is_empty(), "supported center rivet survives");
        assert!(
            points.iter().all(|p| p.x.abs() < 0.02),
            "unsupported outer rivets are not relocated to guessed points"
        );
    }
}

/// Sewn hardware belongs at its authored station, not a guessed point or
/// a different garment edge when that station lacks support.
fn emit_sewn_stud(builder: &mut Builder, support: &Sculpt, at: Vec2, radius: f32, color: Vec3) {
    if let Some(center) = torso_surface_hit(support, at.x, at.y, true) {
        builder.blob(center, Vec3::splat(radius), 0, 0.0, color);
    }
}
