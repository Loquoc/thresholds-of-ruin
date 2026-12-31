//! A resolved head component owns both its cache dependencies and its geometry.
//! Unrelated garments reuse the head; neck adornments cannot inherit an older
//! outfit merely because it selected the same headwear.
use super::super::outfit::{CrownClearance, Earrings, FaceJewelry, HornAdornment, Neck};
use super::*;

#[path = "sentinel_helm.rs"]
mod sentinel_helm;

#[derive(Clone, Copy, Debug)]
struct Finish {
    headwear: Headwear,
    crown_clearance: CrownClearance,
    neck_band: Option<Neck>,
    earrings: Option<Earrings>,
    face_jewelry: Option<FaceJewelry>,
    horn_adornment: Option<HornAdornment>,
    cuirass: bool,
    hood_binding: Option<Vec3>,
    seat_hood_locks: bool,
}

#[derive(Clone, Copy)]
pub(super) struct Recipe {
    finish: Finish,
}

// A separate helmet keeps its issued metal and crest, independent of
// any outfit underneath. An unmarked one retains the workshop defaults.
fn helm_dye(look: &Look) -> tor_protocol::livery::Livery {
    if look.equipment.head.is_some() {
        look.equipment.finishes.head.unwrap_or_default()
    } else {
        look.livery.unwrap_or_default()
    }
}

/// The same authored-face presentation applies to its attached equipment.
pub(super) fn humanoid_presentation(woman: bool) -> Affine3A {
    let size = if woman { 1.1 } else { 1.14 };
    Affine3A::from_translation(Vec3::Y * 0.08)
        * Affine3A::from_scale(Vec3::splat(size))
        * Affine3A::from_translation(Vec3::Y * -0.08)
}

impl Recipe {
    pub(super) fn resolve(look: &Look) -> Self {
        let outfit = Outfit::worn(look);
        let equipped_hood = look
            .equipment
            .outerwear()
            .filter(|kind| *kind == super::outfit::outerwear::OuterwearAppearance::HoodedCloak)
            .filter(|_| matches!(outfit.head, Headwear::Hood { .. }));
        Self {
            finish: Finish {
                headwear: outfit.head,
                crown_clearance: CrownClearance::for_look(look),
                neck_band: outfit.trimmings.neck,
                earrings: outfit
                    .trimmings
                    .earrings
                    .filter(|_| !outfit.head.covers_ears()),
                face_jewelry: outfit
                    .trimmings
                    .face_jewelry
                    .filter(|_| !outfit.head.covers_face()),
                horn_adornment: outfit.trimmings.horn_adornment.filter(|_| {
                    outfit.head.exposes_horn_mounts() && dungeon_parts::horn_mount(look).is_some()
                }),
                cuirass: outfit.outer == Some(Outer::Cuirass),
                hood_binding: equipped_hood
                    .map(|kind| kind.recipe_dyed(look.equipment.finishes.back).trim),
                seat_hood_locks: equipped_hood.is_some(),
            },
        }
    }

    pub(super) fn horn_adornment(&self) -> Option<HornAdornment> {
        self.finish.horn_adornment
    }

    pub(super) fn key(&self, look: &Look) -> String {
        let body = look.body_key.as_deref().unwrap_or(&look.key);
        let mut key = format!("{body}:{:?}", self.finish);
        if let Some(finish) = look.equipment.finishes.head {
            key.push_str(&format!(":gear:{finish:?}"));
        } else if matches!(self.finish.headwear, Headwear::Helm) {
            let dye = helm_dye(look);
            let finish = (dye.primary, dye.metal, dye.trim);
            if finish != (None, None, None) {
                key.push_str(&format!(":helm:{finish:?}"));
            }
        }
        key
    }

    pub(super) fn emit(&self, p: &mut Parts, l: &Look, body: HumanoidBody) {
        let style = l.style;
        let fem = body.woman;
        let b = body.build;
        let blocky = style == Style::Guardian;
        let furry = style == Style::Yeti;
        let Finish {
            headwear,
            crown_clearance,
            neck_band,
            earrings,
            face_jewelry,
            horn_adornment,
            cuirass,
            hood_binding,
            seat_hood_locks,
        } = self.finish;
        let neck = if furry { l.cloth } else { l.skin };
        let slim = neck_slim(fem);
        let neck_surface = if blocky || furry {
            &mut p.matte
        } else {
            &mut p.skin
        };
        if blocky || furry || cuirass {
            neck_surface.prism(
                Vec3::Y * -0.03,
                Vec3::Y * 0.08,
                0.06 * b * slim,
                0.052 * b * slim,
                7,
                neck,
                0.0,
            );
        } else {
            biped_neck_on_body(neck_surface, body, neck);
            if let Some(worn) = neck_band {
                accessory_parts::neck_band_on_support(
                    p,
                    worn,
                    b,
                    slim,
                    Some(&face_shape(l, !matches!(style, Style::Hobgoblin | Style::Troll)).form),
                );
            }
        }
        match style {
            Style::Guardian if l.model == CreatureModel::MagicColossus => {
                dungeon_parts::stone_face(p, l)
            }
            Style::Guardian => {
                stone(
                    &mut p.matte,
                    Vec3::Y * 0.15,
                    Vec3::new(0.13, 0.12, 0.13),
                    l.skin,
                    5,
                );
                stone(
                    &mut p.matte,
                    Vec3::new(0.0, 0.2, 0.115),
                    Vec3::new(0.12, 0.03, 0.03),
                    l.skin * 0.8,
                    6,
                );
                stone(
                    &mut p.matte,
                    Vec3::new(0.0, 0.052, 0.11),
                    Vec3::new(0.08, 0.022, 0.03),
                    l.skin * 0.75,
                    7,
                );
                eyes(p, l.eyes, Vec3::new(0.0, 0.15, 0.13), 0.05, 0.022);
                // Seat the expression on the actual chipped stone face.
                // Project before absorbing the mark so it cannot support itself.
                let smile = guardian_smile_mark(&p.matte);
                p.matte.absorb(smile);
            }
            Style::Yeti => {
                p.matte.blob(
                    Vec3::new(0.0, 0.14, 0.0),
                    Vec3::new(0.15, 0.15, 0.14),
                    6,
                    0.06,
                    l.cloth,
                );
                hair_tufts(
                    p,
                    Vec3::new(0.0, 0.24, -0.02),
                    0.12,
                    9,
                    Vec3::new(0.0, -0.4, -1.0),
                    l.cloth,
                    41,
                );
                // One dark ape face joins brow, flat nose and muzzle. The
                // fitted mouth is independent of the surrounding fur shell.
                use crate::sdf::{Sculpt, Shape::Ellipsoid};
                let mut face = Sculpt::default();
                face.add(
                    Ellipsoid(Vec3::new(0.0, 0.12, 0.09), Vec3::new(0.1, 0.1, 0.07)),
                    0.0,
                )
                .add(
                    Ellipsoid(Vec3::new(0.0, 0.175, 0.12), Vec3::new(0.09, 0.025, 0.03)),
                    0.018,
                )
                .add(
                    Ellipsoid(Vec3::new(0.0, 0.069, 0.132), Vec3::new(0.061, 0.035, 0.041)),
                    0.018,
                )
                .add(
                    Ellipsoid(Vec3::new(0.0, 0.119, 0.16), Vec3::new(0.033, 0.019, 0.021)),
                    0.012,
                );
                face.mesh(
                    &mut p.matte,
                    Vec3::new(-0.115, 0.012, 0.012),
                    Vec3::new(0.115, 0.228, 0.195),
                    0.0055,
                    &|at, _| {
                        let muzzle =
                            (1.0 - (at.x / 0.07).powi(2) - ((at.y - 0.069) / 0.045).powi(2))
                                .clamp(0.0, 1.0);
                        l.skin * (1.0 - muzzle * 0.12)
                    },
                );
                let mouth_height = |x: f32| 0.08 + (x / 0.046).powi(2) * 0.006;
                let mouth: [Vec2; 25] = std::array::from_fn(|i| {
                    let x = (i as f32 / 24.0 * 2.0 - 1.0) * 0.046;
                    Vec2::new(x, mouth_height(x))
                });
                surface_stroke(
                    &mut p.matte,
                    &mouth,
                    0.0032,
                    &|at| torso_surface_frame(&face, at, true),
                    l.skin * 0.42,
                );
                for side in [-1.0f32, 1.0] {
                    let (at, normal) =
                        torso_surface_frame(&face, Vec2::new(side * 0.013, 0.114), true);
                    p.matte.blob(
                        at + normal * 0.0012,
                        Vec3::new(0.006, 0.0035, 0.002),
                        0,
                        0.0,
                        l.skin * 0.42,
                    );
                }
                eyes(p, l.eyes, Vec3::new(0.0, 0.15, 0.15), 0.035, 0.016);
                for side in [-1.0f32, 1.0] {
                    p.matte.prism(
                        Vec3::new(side * 0.1, 0.24, 0.0),
                        Vec3::new(side * 0.18, 0.34, -0.06),
                        0.035,
                        0.0,
                        6,
                        BONE,
                        0.0,
                    );
                    let x = side * 0.035;
                    let (root, normal) =
                        torso_surface_frame(&face, Vec2::new(x, mouth_height(x)), true);
                    let root = root - normal * 0.002;
                    p.matte.prism(
                        root,
                        root + Vec3::new(side * 0.005, -0.04, 0.01),
                        0.012,
                        0.0,
                        4,
                        BONE,
                        0.0,
                    );
                }
            }
            _ => {
                // A slightly large head reads well from above.
                p.set_transform(humanoid_presentation(fem));
                if !dungeon_parts::head(p, l, headwear) {
                    human_face(p, l, !matches!(style, Style::Hobgoblin | Style::Troll));
                }
                if shows_hair(l) {
                    hair(p, l, !loose_fall(l));
                }
                // The Giant's authored long beard owns its facial hair.
                if (l.v.beard
                    && l.model != CreatureModel::Giant
                    && matches!(
                        style,
                        Style::Hero
                            | Style::Caster
                            | Style::Scout
                            | Style::Common
                            | Style::Zombie
                            | Style::Ghost
                            | Style::SolidGhost
                    ))
                    || (style == Style::Leprechaun && !fem)
                {
                    short_beard(p, hair_color(l), headwear);
                }
                // What the outfit puts on the head.
                // Headwear can expose the wearer's hair, but cannot supply it.
                // Crests, topknots and serpents remain separate anatomy.
                let has_scalp_hair = grows_scalp_hair(l);
                // Closed head protection must see the actual facial anatomy,
                // including the independently emitted Rogue features.
                let fit_face_before_headwear = headwear.covers_face();
                if fit_face_before_headwear {
                    rogue::head_details(p, l);
                }
                if let Some(recipe) = horn_adornment {
                    dungeon_parts::horn_bands(p, l, recipe);
                }
                if let Some(recipe) = face_jewelry {
                    accessory_parts::face_jewelry(p, recipe);
                }
                let lateral_apertures = (crown_clearance == CrownClearance::LateralHorns
                    && !matches!(headwear, Headwear::Bare | Headwear::HoodDown(_)))
                .then(|| dungeon_parts::lateral_horn_apertures(l, p));
                p.with_local_apertures(
                    lateral_apertures.as_ref().map_or(&[], |a| a.as_slice()),
                    |p| {
                        match headwear {
                            // Permanent crown anatomy owns its volume regardless
                            // of whether the visible piece is issued or decorative.
                            _ if crown_clearance == CrownClearance::PermanentCrown
                                && equipment_headwear::emit_wardrobe_open_crown(p, headwear) => {}
                            Headwear::Equipment(kind) => {
                                equipment_headwear::emit_dyed_for_crown(
                                    p,
                                    kind,
                                    l.equipment.finishes.head,
                                    crown_clearance,
                                );
                                // Covered scalp stays hidden; the selected hairstyle
                                // emerges below the equipment's actual rear opening.
                                equipment_hair(p, l, kind);
                            }
                            Headwear::Helm if crown_clearance == CrownClearance::PermanentCrown => {
                                equipment_headwear::emit_open_native_helm(p, helm_dye(l));
                            }
                            Headwear::Helm => {
                                let mut shell = p.metal.empty_like();
                                native_helm_shell(&mut shell, STEEL);
                                let clearance = headwear_parts::FaceClearance::resolve(p, &shell);
                                if clearance.needed() {
                                    // Fit the entire helmet assembly together: the
                                    // shell, rim, visor, vents and plume share one map.
                                    let mut authored = Parts {
                                        matte: p.matte.empty_like(),
                                        metal: p.metal.empty_like(),
                                        steel: p.steel.empty_like(),
                                        gold: p.gold.empty_like(),
                                        ..default()
                                    };
                                    authored.set_transform(Affine3A::IDENTITY);
                                    native_helm(&mut authored, l, fem);
                                    for (target, source) in [
                                        (&mut p.matte, authored.matte),
                                        (&mut p.metal, authored.metal),
                                        (&mut p.steel, authored.steel),
                                        (&mut p.gold, authored.gold),
                                    ] {
                                        target.absorb_fitted(source, |at| clearance.point(at));
                                    }
                                } else {
                                    native_helm(p, l, fem);
                                }
                                if closed_helm_plait(l) {
                                    braid(p, Vec3::new(0.0, 0.05, -0.12), hair_color(l));
                                }
                            }
                            Headwear::HoodDown(hood) => {
                                {
                                    use crate::sdf::{Sculpt, Shape::*};
                                    let mut cowl = Sculpt::default();
                                    cowl.add(
                                        Ellipsoid(
                                            Vec3::new(0.0, 0.0, -0.12),
                                            Vec3::new(0.12, 0.07, 0.06),
                                        ),
                                        0.0,
                                    );
                                    for side in [-1.0f32, 1.0] {
                                        cowl.add(
                                            Ellipsoid(
                                                Vec3::new(side * 0.1, -0.02, -0.06),
                                                Vec3::new(0.05, 0.05, 0.07),
                                            ),
                                            0.05,
                                        );
                                    }
                                    // The hollow of the hood, open toward the neck.
                                    cowl.carve(
                                        Ellipsoid(
                                            Vec3::new(0.0, 0.03, -0.1),
                                            Vec3::new(0.085, 0.045, 0.04),
                                        ),
                                        0.02,
                                    );
                                    cowl.mesh(
                                        &mut p.matte,
                                        Vec3::new(-0.2, -0.1, -0.22),
                                        Vec3::new(0.2, 0.1, 0.02),
                                        0.007,
                                        &|at, _| hood * 0.95 * crate::sdf::Sculpt::weave(at),
                                    );
                                }
                            }
                            Headwear::Hood {
                                color: hood,
                                pointed,
                            } => {
                                // A deep hood: the shell rounds over the head, a thick
                                // rolled rim frames the face, and the cloth drapes down
                                // the back of the neck onto the shoulders.
                                // One sculpted piece of cloth: a shell rounding over the
                                // head, the face opening cut cleanly with only a soft
                                // thickness at its edge, the cloth falling behind the
                                // neck onto the shoulders.
                                {
                                    use crate::sdf::{Sculpt, Shape::*};
                                    let mut h = Sculpt::default();
                                    h.add(
                                        Ellipsoid(
                                            Vec3::new(0.0, 0.195, -0.035),
                                            Vec3::new(0.138, 0.165, 0.145),
                                        ),
                                        0.0,
                                    )
                                    .add(
                                        Ellipsoid(
                                            Vec3::new(0.0, 0.07, -0.11),
                                            Vec3::new(0.12, 0.13, 0.07),
                                        ),
                                        0.05,
                                    )
                                    .add(
                                        Ellipsoid(
                                            Vec3::new(0.0, -0.03, -0.09),
                                            Vec3::new(0.16, 0.05, 0.09),
                                        ),
                                        0.05,
                                    );
                                    // The face opening, tilted to follow the face.
                                    let opening = Ellipsoid(
                                        Vec3::new(0.0, 0.14, 0.13),
                                        Vec3::new(0.088, 0.13, 0.11),
                                    );
                                    let binding = hood_binding
                                        .map(|trim| (h.clone(), (hood * 0.60).lerp(trim, 0.18)));
                                    h.carve(opening, 0.012)
                                        // The underside around the neck and the front of the shoulders.
                                        .carve(
                                            Ellipsoid(
                                                Vec3::new(0.0, -0.06, 0.1),
                                                Vec3::new(0.2, 0.08, 0.14),
                                            ),
                                            0.02,
                                        );
                                    h.mesh(
                                        &mut p.matte,
                                        Vec3::new(-0.2, -0.1, -0.22),
                                        Vec3::new(0.2, 0.38, 0.14),
                                        0.0065,
                                        &|at, n| {
                                            // The folded binding follows the junction of the face
                                            // cut and the outer cloth. There's nothing to bind
                                            // where the opening extends below the shell.
                                            let cloth = if n.z > 0.6 { hood * 0.88 } else { hood };
                                            let cloth =
                                                binding.as_ref().map_or(cloth, |(shell, edge)| {
                                                    let gap = opening
                                                        .distance(at)
                                                        .abs()
                                                        .max(shell.distance(at).abs());
                                                    cloth.lerp(
                                                        *edge,
                                                        ((0.015 - gap) / 0.008).clamp(0.0, 1.0),
                                                    )
                                                });
                                            cloth * Sculpt::weave(at)
                                        },
                                    );
                                }
                                if has_scalp_hair && (fem || style == Style::Wraith) {
                                    // Locks of hair escape the hood to frame the face.
                                    let c = hair_color(l);
                                    for side in [-1.0f32, 1.0] {
                                        if seat_hood_locks {
                                            // Hide the cut end under the hood and bring the lock
                                            // out through the face opening, below the eyebrow.
                                            lock(
                                                &mut p.matte,
                                                &[
                                                    Vec3::new(side * 0.090, 0.225, 0.028),
                                                    Vec3::new(side * 0.075, 0.164, 0.076),
                                                    Vec3::new(side * 0.085, 0.116, 0.074),
                                                    Vec3::new(side * 0.082, 0.056, 0.061),
                                                ],
                                                0.020,
                                                0.016,
                                                c,
                                            );
                                        } else {
                                            lock(
                                                &mut p.matte,
                                                &[
                                                    Vec3::new(side * 0.075, 0.2, 0.07),
                                                    Vec3::new(side * 0.088, 0.13, 0.07),
                                                    Vec3::new(side * 0.08, 0.05, 0.06),
                                                ],
                                                0.026,
                                                0.016,
                                                c,
                                            );
                                        }
                                    }
                                }
                                // Some hoods end in a long soft point that flops back.
                                if pointed {
                                    tube(
                                        &mut p.matte,
                                        &[
                                            Vec3::new(0.0, 0.3, -0.06),
                                            Vec3::new(0.0, 0.37, -0.14),
                                            Vec3::new(0.0, 0.33, -0.24),
                                            Vec3::new(0.0, 0.22, -0.27),
                                        ],
                                        &[
                                            (0.075, 0.06),
                                            (0.05, 0.045),
                                            (0.03, 0.028),
                                            (0.004, 0.004),
                                        ],
                                        hood * 0.95,
                                    );
                                }
                            }
                            Headwear::WingedHelm { metal, feathers } => {
                                headwear_parts::winged_helm(p, metal, feathers);
                                // The crown is tucked under the cap; a braid emerges
                                // below its rear rim, preserving the wearer's hair color.
                                if closed_helm_plait(l) {
                                    headwear_parts::winged_helm_braid(p, hair_color(l));
                                }
                            }
                            Headwear::Crown { metal, gem } => headwear_parts::crown(p, metal, gem),
                            Headwear::Bare => {}
                            Headwear::FoldedCap(linen) => headwear_parts::folded_cap(p, linen),
                            Headwear::Diadem { metal, trim, broad } => {
                                headwear_parts::diadem(p, metal, trim, broad)
                            }
                            Headwear::Tricorn { color, trim } => {
                                headwear_parts::tricorn(p, color, trim)
                            }
                            Headwear::WitchHat { color, band } => {
                                headwear_parts::witch_hat(p, color, band)
                            }
                            Headwear::Wreath(color) => headwear_parts::wreath(p, color),
                            Headwear::LeafCrown(color) => headwear_parts::leaf_crown(p, color),
                            Headwear::FlowerSprig { leaf, trim } => {
                                headwear_parts::flower_sprig(p, leaf, trim)
                            }
                            Headwear::Circlet { color, gem, broad } => {
                                headwear_parts::circlet(p, color, gem, broad)
                            }
                            Headwear::Veiled { cap, veil } => headwear_parts::veiled(p, cap, veil),
                        }
                    },
                );
                let pinna_mounts =
                    (style == Style::Hobgoblin).then(|| hobgoblin_ears(p, l, headwear));
                if let Some(recipe) = earrings {
                    if let Some(mounts) =
                        pinna_mounts.or_else(|| dungeon_parts::ear_mounts(p, l, headwear))
                    {
                        accessory_parts::earrings_on_mounts(p, recipe, mounts);
                    } else {
                        accessory_parts::earrings(
                            p,
                            recipe,
                            &face_shape(l, !matches!(l.style, Style::Hobgoblin | Style::Troll))
                                .form,
                            EarAnatomy::default(),
                        );
                    }
                }
                match style {
                    Style::Hero => {}
                    Style::Hobgoblin => {
                        hobgoblin_tusks(p, l);
                        if fem {
                            rogue::topknot(p, l, rogue::TopknotStyle::Gathered);
                        } else if rogue::hair_shows(l) {
                            hobgoblin_mohawk(&mut p.matte);
                        }
                    }
                    Style::Vampire => {} // The widow’s peak belongs to scalp hair.
                    _ if !fit_face_before_headwear => rogue::head_details(p, l),
                    _ => {}
                }
            }
        }
    }
}

/// Stone facial marks use the same surface-fitted graphic as slab fractures,
/// rather than assuming that the nominal front plane survived bevels and wear.
fn guardian_smile_mark(support: &Builder) -> Builder {
    let path: [Vec2; 25] = std::array::from_fn(|i| {
        let u = i as f32 / 24.0 * 2.0 - 1.0;
        Vec2::new(u * 0.052, 0.085 + u * u * 0.01)
    });
    let mut mark = support.empty_like();
    super::face::try_surface_mark(
        &mut mark,
        &path,
        0.003,
        &|at| {
            support
                .outer_surface(at.extend(0.0), Vec3::Z)
                .map(|point| (point, Vec3::Z))
        },
        DARK * 2.0,
    );
    mark
}

#[cfg(test)]
mod stone_face_tests {
    use super::*;

    #[test]
    fn guardian_smile_follows_chipped_face_instead_of_nominal_plane() {
        let look = Look::of(CreatureModel::Guardian, 42);
        let mut support = Builder::default();
        stone(
            &mut support,
            Vec3::Y * 0.15,
            Vec3::new(0.13, 0.12, 0.13),
            look.skin,
            5,
        );
        stone(
            &mut support,
            Vec3::new(0.0, 0.052, 0.11),
            Vec3::new(0.08, 0.022, 0.03),
            look.skin * 0.75,
            7,
        );
        let mark = guardian_smile_mark(&support);
        assert_eq!(mark.surface_triangles().count(), 48);
        let mut nominal_gap: f32 = 0.0;
        for point in mark.surface_triangles().flatten() {
            let actual = support.outer_surface(point.with_z(0.0), Vec3::Z).unwrap();
            assert!((0.001..0.004).contains(&(point.z - actual.z)));
            nominal_gap = nominal_gap.max(0.1325 - actual.z);
        }
        assert!(nominal_gap > 0.004, "old plane clearance: {nominal_gap}");
        let unsupported = guardian_smile_mark(&Builder::default());
        assert_eq!(unsupported.surface_triangles().count(), 0);
    }
}

fn hobgoblin_ears(p: &mut Parts, look: &Look, headwear: Headwear) -> [Option<EarAttachment>; 2] {
    let skin = look.skin;
    // Scalp coverage belongs to the crest. It does not tell the ears whether
    // the hat closes around them or leaves a side opening beneath the brim.
    let folded = headwear.covers_ears();
    let under_hat = matches!(headwear, Headwear::Equipment(_)) && !folded;
    [-1.0f32, 1.0].map(|side| {
        let to_side = |v: Vec3| Vec3::new(v.x * side, v.y, v.z);
        if folded {
            // Preserve the previously verified tucked-ear clearance.
            let folded = Vec3::new(rogue::EAR_UNDER_COVER, 0.23, -0.05);
            p.matte.prism(
                to_side(Vec3::new(0.075, 0.17, 0.0)),
                to_side(folded),
                0.035,
                0.0,
                5,
                skin,
                0.0,
            );
            return None;
        }
        // The same continuous cupped pinna used by other creatures can
        // follow the curved side opening of a hat. Its midpoint preserves
        // the original sweep beneath the brim; folded ears stay unchanged.
        let root = Vec3::new(0.081, 0.174, -0.002);
        let (midpoint, tip) = if under_hat {
            (
                Vec3::new(0.153, 0.166, 0.012),
                Vec3::new(0.228, 0.188, -0.010),
            )
        } else {
            (
                Vec3::new(0.153, 0.193, -0.016),
                Vec3::new(0.228, 0.236, -0.046),
            )
        };
        let pinna = super::ear_parts::Pinna {
            root: to_side(root),
            tip: to_side(tip),
            bend: to_side(midpoint - root.lerp(tip, 0.5)),
            outward: Vec3::Z,
            half_width: 0.032,
            depth: 0.013,
            thickness: 0.014,
            back_fullness: 0.0,
        };
        pinna.emit(&mut p.matte, skin, skin * Vec3::new(0.91, 0.67, 0.61));
        Some(pinna.lower_lobe())
    })
}

fn hobgoblin_tusks(p: &mut Parts, look: &Look) {
    let face = face_shape(look, false).form;
    fitted_lower_tusks(&mut p.matte, &face, Vec2::new(0.030, 0.087), 1.0);
}

fn hobgoblin_mohawk(b: &mut Builder) {
    use super::super::anatomy::HumanoidCranium;
    let skull = HumanoidCranium::STANDARD;
    let root_at = |z: f32| {
        let axial = (z - skull.center.z) / skull.radii.z;
        let y = skull.center.y + skull.radii.y * (1.0_f32 - axial * axial).max(0.0).sqrt();
        Vec3::new(0.0, y - 0.008, z)
    };
    // A continuous ridge follows the scalp. Each swept section starts inside
    // the skull, so the rear no longer reads as a floating row of spikes.
    let roots: [Vec3; 7] = std::array::from_fn(|i| root_at(0.066 - 0.025 * i as f32));
    tube(b, &roots, &[(0.016, 0.011); 7], DARK * 3.0);
    for (i, root) in roots.into_iter().enumerate() {
        let height = [0.039, 0.050, 0.055, 0.051, 0.043, 0.036, 0.030][i];
        tube(
            b,
            &[
                root,
                root + Vec3::new(0.003, height * 0.56, -0.008),
                root + Vec3::new(0.001, height, -0.027),
            ],
            &[(0.017, 0.022), (0.011, 0.015), (0.001, 0.003)],
            DARK * 3.0,
        );
    }
}

/// Emit the complete closed native helmet in the caller's head frame.
fn native_helm(p: &mut Parts, l: &Look, fem: bool) {
    let dye = helm_dye(l);
    let face = dye.metal.map_or(STEEL, insignia::metal);
    let trim = dye.trim.map_or(HELM_RIM, insignia::rgb);
    let mut helm_shell = p.metal.empty_like();
    native_helm_shell(&mut helm_shell, face);
    if let (true, Some(primary), Some(_)) = (fem, dye.primary, dye.metal) {
        sentinel_helm::dress(p, dye, insignia::rgb(primary));
    } else {
        // Retain shell-only support; visor, face and plume are not fit surfaces.
        // The visor: a dark slit, a raised ridge down the face, breathing holes.
        p.matte.cuboid(
            Vec3::new(0.0, 0.17, 0.128),
            Vec3::new(0.095, 0.011, 0.02),
            Quat::IDENTITY,
            DARK,
        );
        insignia::plate(p, dye.metal).cuboid(
            Vec3::new(0.0, 0.12, 0.138),
            Vec3::new(0.01, 0.06, 0.012),
            Quat::IDENTITY,
            face * 1.1,
        );
        for side in [-1.0f32, 1.0] {
            for k in 0..3 {
                p.matte.blob(
                    Vec3::new(side * 0.05, 0.085 + k as f32 * 0.02, 0.124),
                    Vec3::splat(0.006),
                    0,
                    0.0,
                    DARK,
                );
            }
        }
        // A plume of the house colour sweeping back from the crest.
        for k in 0..6 {
            let spread = (k as f32 - 2.5) * 0.012;
            let base = Vec3::new(spread, 0.33, 0.03);
            tube(
                &mut p.matte,
                &[
                    base,
                    base + Vec3::new(0.0, 0.09, -0.04),
                    base + Vec3::new(spread, 0.1, -0.16),
                    base + Vec3::new(spread * 2.0, 0.02, -0.26),
                ],
                &[
                    (0.016, 0.022),
                    (0.018, 0.026),
                    (0.013, 0.018),
                    (0.002, 0.002),
                ],
                dye.primary.map_or(l.cloth, insignia::rgb) * (0.9 + 0.04 * k as f32),
            );
        }
    }
    let surface = insignia::plate(p, dye.metal);
    native_helm_rim(surface, &helm_shell, trim);
    surface.absorb(helm_shell);
}

const NATIVE_HELM_OPENING: f32 = 0.04;

fn native_helm_shell(b: &mut Builder, face: Vec3) {
    tube(
        b,
        &[
            Vec3::Y * NATIVE_HELM_OPENING,
            Vec3::Y * 0.14,
            Vec3::Y * 0.26,
            Vec3::Y * 0.31,
        ],
        &[(0.128, 0.132), (0.136, 0.14), (0.13, 0.134), (0.11, 0.112)],
        face,
    );
    b.blob(Vec3::Y * 0.3, Vec3::new(0.11, 0.05, 0.112), 0, 0.0, face);
}

const HELM_RIM: Vec3 = Vec3::new(0.8, 0.62, 0.3);

fn native_helm_rim(b: &mut Builder, shell: &Builder, color: Vec3) {
    let profile = radial_parts::RoundedBandProfile {
        height: NATIVE_HELM_OPENING + 0.014,
        half_height: 0.014,
        clearance: 0.0017,
        radial_half: 0.00565,
        sides: 40,
        sections: 8,
    };
    let Some(rim) = profile.resolve(
        |y, angle, gap| {
            let origin = Vec3::Y * y;
            let out = Vec3::new(angle.sin(), 0.0, angle.cos());
            shell.outer_surface(origin, out).map(|hit| hit + out * gap)
        },
        color,
    ) else {
        return;
    };
    for triangle in rim.surface_triangles() {
        b.tri(triangle, color);
    }
}

#[cfg(test)]
mod wearer_hair_tests {
    use super::*;
    use bevy::mesh::VertexAttributeValues;

    fn hair_faces(
        model: CreatureModel,
        woman: bool,
        headwear: Option<&str>,
        in_region: impl Fn(Vec3) -> bool,
    ) -> usize {
        head_faces(
            model,
            woman,
            headwear,
            |wearer| {
                if model == CreatureModel::Hobgoblin && !woman {
                    DARK * 3.0
                } else {
                    hair_color(wearer)
                }
            },
            |face| face.into_iter().all(&in_region),
        )
    }

    fn head_faces(
        model: CreatureModel,
        woman: bool,
        headwear: Option<&str>,
        pigment: impl Fn(&Look) -> Vec3,
        in_region: impl Fn([Vec3; 3]) -> bool,
    ) -> usize {
        head_faces_for_style(model, woman, 3, headwear, pigment, in_region)
    }

    fn head_faces_for_style(
        model: CreatureModel,
        woman: bool,
        hair: u8,
        headwear: Option<&str>,
        pigment: impl Fn(&Look) -> Vec3,
        in_region: impl Fn([Vec3; 3]) -> bool,
    ) -> usize {
        let wearer = Look::with_choice(
            model,
            17,
            Some(Variant {
                woman,
                hair,
                hair_tone: 1,
                ..default()
            }),
        );
        let mut outfit = Outfit::native(&wearer);
        outfit.head = Headwear::Bare;
        let mut wearer = wearer;
        wearer.outfit = Some(outfit);
        if let Some(item) = headwear {
            let mut kit = super::super::super::outfit::Equipment::default();
            kit.select(item).unwrap();
            wearer = wearer.equipped(kit);
        }
        let mut head = Parts::default();
        let body = HumanoidBody::resolve(&wearer);
        Recipe::resolve(&wearer).emit(&mut head, &wearer, body);
        let mut meshes = Assets::<Mesh>::default();
        let mut materials = Assets::<StandardMaterial>::default();
        let materials = crate::props::PropMaterials::new(&mut materials);
        let [r, g, b] = pigment(&wearer).to_array();
        let pigment = Color::srgb(r, g, b).to_linear();
        let pigment = Vec3::new(pigment.red, pigment.green, pigment.blue);
        let part = head.finish(&mut meshes, &materials);
        let mesh = meshes.get(&part.parts[0].mesh).unwrap();
        let Some(VertexAttributeValues::Float32x4(paint)) = mesh.attribute(Mesh::ATTRIBUTE_COLOR)
        else {
            panic!("head mesh must retain painted vertices");
        };
        assert!(paint.len() > 100, "positive head mesh");
        let Some(VertexAttributeValues::Float32x3(points)) =
            mesh.attribute(Mesh::ATTRIBUTE_POSITION)
        else {
            panic!("head mesh must retain positions");
        };
        let indices: Vec<_> = mesh.indices().unwrap().iter().collect();
        indices
            .as_chunks::<3>()
            .0
            .iter()
            .filter(|triangle| {
                in_region(triangle.map(|i| Vec3::from_array(points[i])))
                    && triangle.iter().all(|&i| {
                        Vec3::new(paint[i][0], paint[i][1], paint[i][2]).distance(pigment) < 1e-6
                    })
            })
            .count()
    }

    fn assert_no_added_scalp_hair(item: &str) {
        for model in [
            CreatureModel::Troll,
            CreatureModel::Orc,
            CreatureModel::Medusa,
        ] {
            // These closed recipes cover the native crests, which are not scalp
            // hair. The headwear must not replace them with a human hairstyle.
            let equipped = hair_faces(model, true, Some(item), |_| true);
            assert_eq!(equipped, 0, "{model:?}/{item}");
        }
    }

    #[test]
    fn vampire_fitted_hairline_follows_the_wearers_scalp_cover() {
        for woman in [false, true] {
            let peak = |cover| {
                head_faces(
                    CreatureModel::Vampire,
                    woman,
                    cover,
                    |wearer| hair_color(wearer) * 0.9,
                    |tri| {
                        tri.iter().all(|p| {
                            p.x.abs() < 0.045 && (0.205..0.26).contains(&p.y) && p.z > 0.06
                        })
                    },
                )
            };
            assert!(peak(None) > 0, "native forehead hairline: {woman}");
            for cover in ["helm", "hooded-cloak"] {
                assert_eq!(peak(Some(cover)), 0, "covered hairline: {woman}/{cover}");
            }
        }
    }

    #[test]
    fn vampire_forehead_detail_does_not_survive_closed_scalp_coverage() {
        let mut offenders = Vec::new();
        for woman in [false, true] {
            // Isolate the removed cone from other dark face details, such as
            // the female eyelash. The old needle's tip is an exact vertex.
            let size = if woman { 1.1 } else { 1.14 };
            let pivot = Vec3::Y * 0.08;
            let tip = pivot + (Vec3::new(0.0, 0.18, 0.11) - pivot) * size;
            let has_tip = |tri: [Vec3; 3]| tri.iter().any(|p| p.distance(tip) < 1e-5);
            // Sensitivity control using the former primitive and the same
            // head transform. Without the tip the broad pigment test also
            // counted legitimate dark eyelash geometry.
            let mut reference = Parts::default();
            reference.set_transform(
                Affine3A::from_translation(pivot)
                    * Affine3A::from_scale(Vec3::splat(size))
                    * Affine3A::from_translation(-pivot),
            );
            reference.matte.prism(
                Vec3::new(0.0, 0.25, 0.07),
                Vec3::new(0.0, 0.18, 0.11),
                0.03,
                0.0,
                4,
                DARK,
                0.0,
            );
            // surface_triangles exposes the current recipe frame; return to
            // identity to compare the actual scaled vertex with head_faces.
            reference.set_transform(Affine3A::IDENTITY);
            assert!(reference.matte.surface_triangles().any(has_tip));
            for item in ["helm", "hooded-cloak"] {
                let count =
                    head_faces(CreatureModel::Vampire, woman, Some(item), |_| DARK, has_tip);
                if count != 0 {
                    offenders.push((woman, item, count));
                }
            }
        }
        assert!(
            offenders.is_empty(),
            "covered forehead retains legacy scalp peak: {offenders:?}"
        );
    }

    #[test]
    fn hobgoblin_crests_follow_the_wearers_scalp_cover() {
        let crest =
            |woman, cover| hair_faces(CreatureModel::Hobgoblin, woman, cover, |p| p.y > 0.26);
        let mut covered = Vec::new();
        for woman in [false, true] {
            let uncovered = crest(woman, None);
            assert!(
                uncovered > 0,
                "bare head retains its authored crest: {woman}"
            );
            assert_eq!(crest(woman, Some("robe")), uncovered, "lowered hood");
            for item in ["helm", "hooded-cloak"] {
                let count = crest(woman, Some(item));
                if count != 0 {
                    covered.push((woman, item, count));
                }
            }
        }
        assert!(
            covered.is_empty(),
            "crest leaks through closed headwear: {covered:?}"
        );
    }

    #[test]
    fn hobgoblin_ears_have_room_when_the_scalp_is_uncovered() {
        for woman in [false, true] {
            let far_ear = |cover| {
                head_faces(
                    CreatureModel::Hobgoblin,
                    woman,
                    cover,
                    |look| look.skin,
                    |face| face.into_iter().any(|p| p.x.abs() > 0.17),
                )
            };
            let bare = far_ear(None);
            assert!(bare > 0);
            assert_eq!(far_ear(Some("robe")), bare);
            assert_eq!(far_ear(Some("helm")), 0);
            assert_eq!(far_ear(Some("hooded-cloak")), 0);
        }
    }

    #[test]
    fn open_equipment_hats_keep_the_hobgoblin_ear_silhouette_without_its_crest() {
        let open_headwear = [
            "fedora",
            "leather-hat",
            "iron-skull-cap",
            "hard-hat",
            "conical-hat",
            "dented-pot",
        ];
        for woman in [false, true] {
            let outside_head = |cover| {
                head_faces(
                    CreatureModel::Hobgoblin,
                    woman,
                    cover,
                    |look| look.skin,
                    |face| face.into_iter().any(|p| p.x.abs() > 0.17),
                )
            };
            assert!(outside_head(None) > 0);
            for item in open_headwear {
                assert_eq!(
                    hair_faces(CreatureModel::Hobgoblin, woman, Some(item), |p| p.y > 0.26),
                    0,
                    "{item} covers the crest"
                );
                assert!(
                    outside_head(Some(item)) > 0,
                    "{item} must leave the ear silhouette exposed (woman={woman})"
                );
            }
        }
    }

    #[test]
    fn uncovered_hobgoblin_ears_have_a_real_cupped_front() {
        let look = Look::with_choice(CreatureModel::Hobgoblin, 17, None);
        let mut bare = Parts::default();
        hobgoblin_ears(&mut bare, &look, Headwear::Bare);
        for side in [-1.0, 1.0] {
            let root = Vec3::new(side * 0.081, 0.174, -0.002);
            let tip = Vec3::new(side * 0.228, 0.236, -0.046);
            let axis = (tip - root).normalize();
            let across = axis.cross(Vec3::Z).normalize();
            let front = across.cross(axis).normalize();
            let center = root.lerp(tip, 0.5);
            // Scan the whole cross-section so a swept centerline is not
            // mistaken for a missing surface. Start behind the ear, then
            // take the front-most hit at each lateral sample.
            let heights: Vec<_> = (-24..=24)
                .filter_map(|i| {
                    bare.matte
                        .outer_surface(center + across * (i as f32 * 0.0015) - front * 0.12, front)
                        .map(|point| point.dot(front))
                })
                .collect();
            let n = heights.len();
            assert!(n > 15, "actual ear section must be broad enough");
            let recess = (heights[n / 4] + heights[n * 3 / 4]) * 0.5 - heights[n / 2];
            assert!(
                recess > 0.001,
                "the exposed pinna is convex or flat rather than cupped: {side}, {recess}"
            );
        }
    }

    #[test]
    fn open_equipment_hats_clear_emitted_hobgoblin_ears() {
        use equipment_headwear::HeadwearKind;

        fn pierces(from: Vec3, to: Vec3, [a, b, c]: [Vec3; 3]) -> bool {
            let (edge, e1, e2) = (to - from, b - a, c - a);
            let cross = edge.cross(e2);
            let det = e1.dot(cross);
            if det.abs() < 1e-10 {
                return false;
            }
            let origin = from - a;
            let u = origin.dot(cross) / det;
            let q = origin.cross(e1);
            let v = edge.dot(q) / det;
            let t = e2.dot(q) / det;
            u >= 0.0 && v >= 0.0 && u + v <= 1.0 && (0.0..=1.0).contains(&t)
        }

        fn intersects(a: [Vec3; 3], b: [Vec3; 3]) -> bool {
            let near = (0..3).all(|axis| {
                let bounds = |tri: [Vec3; 3]| {
                    let [p, q, r] = tri.map(|v| v[axis]);
                    (p.min(q).min(r), p.max(q).max(r))
                };
                let ((alo, ahi), (blo, bhi)) = (bounds(a), bounds(b));
                alo <= bhi && blo <= ahi
            });
            near && (0..3).any(|i| {
                let next = (i + 1) % 3;
                pierces(a[i], a[next], b) || pierces(b[i], b[next], a)
            })
        }

        let look = Look::with_choice(CreatureModel::Hobgoblin, 17, None);
        let mut bare = Parts::default();
        hobgoblin_ears(&mut bare, &look, Headwear::Bare);
        for kind in HeadwearKind::ALL
            .into_iter()
            .filter(|kind| !kind.covers_ears())
        {
            let mut hat = Parts::default();
            equipment_headwear::emit(&mut hat, kind);
            let hat: Vec<_> = [&hat.matte, &hat.metal, &hat.satin, &hat.gold, &hat.sheer]
                .into_iter()
                .flat_map(Builder::surface_triangles)
                .collect();
            assert!(!hat.is_empty(), "real fitted {kind:?} geometry");
            if kind == HeadwearKind::Fedora {
                assert!(
                    bare.matte
                        .surface_triangles()
                        .any(|ear| hat.iter().any(|h| intersects(ear, *h))),
                    "unchanged bare sweep must actually collide through the fedora"
                );
            }
            let mut fitted = Parts::default();
            hobgoblin_ears(&mut fitted, &look, Headwear::Equipment(kind));
            let ears: Vec<_> = fitted.matte.surface_triangles().collect();
            assert!(ears.iter().flatten().any(|v| v.x.abs() > 0.20));
            let blocked = ears
                .into_iter()
                .filter(|ear| hat.iter().any(|h| intersects(*ear, *h)))
                .count();
            assert_eq!(
                blocked, 0,
                "{kind:?} cuts the fitted ear on {blocked} triangles"
            );
        }
    }

    #[test]
    fn dark_elf_gathered_hair_keeps_the_ears_and_headwear_independent() {
        for style in 0..5 {
            let wearer = Look::preview_adjusted(CreatureModel::DarkElf, 17, |v| {
                v.woman = true;
                v.hair = style;
            });
            assert!(matches!(hair_style(&wearer), 1..=3));
            assert!(shows_hair(&wearer));
            assert!(!loose_fall(&wearer));
            let mut p = Parts::default();
            hair(&mut p, &wearer, true);
            assert!(p.matte.surface_triangles().count() > 0);
            // The pointed ears extend laterally beyond the gathered crown.
            assert!(
                p.matte
                    .surface_triangles()
                    .flatten()
                    .all(|v| v.x.abs() < 0.21)
            );
        }
        let model = CreatureModel::DarkElf;
        let rear = |p: Vec3| p.y < 0.0 && p.z < -0.10;
        assert!(hair_faces(model, true, None, rear) > 0);
        assert!(hair_faces(model, true, Some("helm"), rear) > 0);
        let crown = |cover| {
            head_faces(
                model,
                true,
                cover,
                |wearer| hair_color(wearer) * 0.9,
                |tri| tri.iter().all(|p| p.y > 0.24),
            )
        };
        assert!(crown(None) > 0);
        assert_eq!(crown(Some("helm")), 0);
        assert_eq!(crown(Some("hooded-cloak")), 0);
        // The established bald male identity must not acquire hair from gear.
        for cover in [None, Some("helm"), Some("hooded-cloak")] {
            assert_eq!(hair_faces(model, false, cover, rear), 0);
        }
    }

    #[test]
    fn closed_helm_plait_requires_a_long_cut_not_a_short_cut_or_bun() {
        for model in [
            CreatureModel::Human,
            CreatureModel::DarkElf,
            CreatureModel::Vampire,
        ] {
            for hair in 0..5 {
                let wearer = Look::preview_adjusted(model, 17, |v| {
                    v.woman = true;
                    v.hair = hair;
                });
                let retained =
                    head_faces_for_style(model, true, hair, Some("helm"), hair_color, |tri| {
                        tri.iter().all(|p| p.y < 0.0 && p.z < -0.10)
                    });
                assert_eq!(
                    retained > 0,
                    matches!(hair_style(&wearer), 0 | 1 | 3),
                    "{model:?}/{hair}: false or missing tail"
                );
            }
        }
    }

    #[test]
    fn steel_helm_braids_require_hair_on_the_wearer() {
        assert!(hair_faces(CreatureModel::Troll, true, None, |_| true) > 0);
        assert!(
            hair_faces(CreatureModel::Human, true, Some("helm"), |p| p.y < 0.0
                && p.z < -0.10)
                > 0
        );
        assert_no_added_scalp_hair("helm");
    }

    #[test]
    fn raised_hood_locks_require_hair_on_the_wearer() {
        for (model, woman) in [(CreatureModel::Human, true), (CreatureModel::Wraith, false)] {
            assert!(
                hair_faces(model, woman, Some("hooded-cloak"), |p| p.x.abs() > 0.055
                    && p.y < 0.14
                    && p.z > 0.045)
                    > 0,
                "{model:?}"
            );
        }
        assert_no_added_scalp_hair("hooded-cloak");
    }
}

#[cfg(test)]
mod study_hood_tests {
    use super::*;

    #[test]
    fn study_hood_binding_sits_on_the_hood_shell() {
        let mut look = Look::with_choice(
            CreatureModel::RedMage,
            22,
            Some(Variant {
                woman: true,
                build: 2,
                hair: 2,
                bust: 3,
                ..default()
            }),
        );
        look.equipment.select("hooded-cloak").unwrap();
        let body = HumanoidBody::resolve(&look);
        let with_binding = Recipe::resolve(&look);
        assert!(with_binding.finish.hood_binding.is_some());
        let mut unbound = with_binding;
        unbound.finish.hood_binding = None;
        let (mut base, mut bound) = (Parts::default(), Parts::default());
        unbound.emit(&mut base, &look, body);
        with_binding.emit(&mut bound, &look, body);

        assert!(
            base.matte
                .surface_triangles()
                .eq(bound.matte.surface_triangles()),
            "a sewn face binding should follow the existing hood shell, not add a floating rim"
        );
        let mut meshes = Assets::<Mesh>::default();
        let mut materials = Assets::<StandardMaterial>::default();
        let materials = crate::props::PropMaterials::new(&mut materials);
        let base_model = base.finish(&mut meshes, &materials);
        let bound_model = bound.finish(&mut meshes, &materials);
        fn colors(mesh: &Mesh) -> &[[f32; 4]] {
            use bevy::mesh::VertexAttributeValues;
            let Some(VertexAttributeValues::Float32x4(paint)) =
                mesh.attribute(Mesh::ATTRIBUTE_COLOR)
            else {
                panic!("hood vertices carry cloth colors");
            };
            paint
        }
        let base_paint = colors(meshes.get(&base_model.parts[0].mesh).unwrap());
        let bound_paint = colors(meshes.get(&bound_model.parts[0].mesh).unwrap());
        assert_ne!(
            base_paint, bound_paint,
            "the fitted binding still colors the cloth"
        );
    }

    #[test]
    fn equipped_hood_locks_emerge_below_the_outer_brow() {
        use bevy::mesh::VertexAttributeValues;
        let mut look = Look::with_choice(
            CreatureModel::RedMage,
            22,
            Some(Variant {
                woman: true,
                build: 2,
                hair: 2,
                bust: 3,
                ..default()
            }),
        );
        look.equipment.select("hooded-cloak").unwrap();
        let body = HumanoidBody::resolve(&look);
        let mut head = Parts::default();
        Recipe::resolve(&look).emit(&mut head, &look, body);

        // A head-local ray through the exposed root cap at the outer eyebrow
        // on the stock model. Preserve the side lock, not its visible cut end.
        let origin = Vec3::new(0.067, 0.197, 0.4);
        let ray = Vec3::NEG_Z;
        let foremost = [&head.skin, &head.matte]
            .into_iter()
            .filter_map(|surface| surface.inner_surface(origin, ray))
            .max_by(|a, b| a.z.total_cmp(&b.z))
            .expect("head under brow");
        let mut meshes = Assets::<Mesh>::default();
        let mut materials = Assets::<StandardMaterial>::default();
        let materials = crate::props::PropMaterials::new(&mut materials);
        let head = head.finish(&mut meshes, &materials);
        let mesh = meshes.get(&head.parts[0].mesh).unwrap();
        let Some(VertexAttributeValues::Float32x3(points)) =
            mesh.attribute(Mesh::ATTRIBUTE_POSITION)
        else {
            panic!("head positions");
        };
        let Some(VertexAttributeValues::Float32x4(colors)) = mesh.attribute(Mesh::ATTRIBUTE_COLOR)
        else {
            panic!("head pigments");
        };
        let [r, g, b] = hair_color(&look).to_array();
        let hair = Color::srgb(r, g, b).to_linear();
        let color = Vec3::new(hair.red, hair.green, hair.blue);
        let mut locks = Builder::default();
        let indices: Vec<_> = mesh.indices().unwrap().iter().collect();
        for tri in indices.as_chunks::<3>().0 {
            if tri.iter().all(|&i| {
                Vec3::from_array(colors[i][..3].try_into().unwrap()).distance(color) < 1e-6
            }) {
                locks.tri(tri.map(|i| Vec3::from_array(points[i])), color);
            }
        }
        assert!(!locks.is_empty(), "retain the side locks");
        let lock = locks.inner_surface(origin, ray);
        assert!(
            lock.is_none_or(|hit| foremost.z > hit.z + 0.001),
            "lock's exposed cap obscures the brow: head {foremost:?}, lock {lock:?}"
        );
    }

    #[test]
    fn study_hood_binding_is_a_head_cache_dependency() {
        let mut base = Look::of(CreatureModel::Human, 17);
        let kind = super::super::super::outfit::outerwear::OuterwearAppearance::HoodedCloak;
        let mut outfit = Outfit::native(&base);
        outfit.head = Headwear::Hood {
            color: kind.recipe().cloth,
            pointed: false,
        };
        base.outfit = Some(outfit);
        let native = Recipe::resolve(&base);
        let mut equipment = super::super::super::outfit::Equipment::default();
        equipment.select(kind.name()).unwrap();
        let equipped = base.clone().equipped(equipment);
        let study = Recipe::resolve(&equipped);
        assert_eq!(native.finish.headwear, study.finish.headwear);
        assert_eq!(native.finish.hood_binding, None);
        assert_eq!(study.finish.hood_binding, Some(kind.recipe().trim));
        assert_ne!(native.key(&base), study.key(&equipped));
    }
}

#[cfg(test)]
mod earring_tests {
    use super::*;

    // Index count measures emitted triangles; final vertex deduplication is not additive.
    fn mesh_index_count(parts: Parts) -> usize {
        let mut materials = Assets::<StandardMaterial>::default();
        let mut meshes = Assets::<Mesh>::default();
        let model = parts.finish(
            &mut meshes,
            &crate::props::PropMaterials::new(&mut materials),
        );
        model
            .parts
            .iter()
            .map(|part| meshes.get(&part.mesh).unwrap().indices().unwrap().len())
            .sum()
    }

    fn head_count(look: &Look) -> usize {
        let mut parts = Parts::default();
        Recipe::resolve(look).emit(&mut parts, look, HumanoidBody::resolve(look));
        mesh_index_count(parts)
    }

    #[test]
    fn all_wardrobe_headwear_preserves_the_actual_lateral_horns() {
        use std::collections::HashSet;
        for model in [CreatureModel::HornedReaper, CreatureModel::BileDemon] {
            for woman in [false, true] {
                for build in 0..3 {
                    let base = Look::preview_adjusted(model, 42, |v| {
                        v.woman = woman;
                        v.build = build;
                    });
                    // Some models (including Bile Demon) have one authored
                    // body; preview resolution must not manufacture a second.
                    if base.woman() != woman {
                        continue;
                    }
                    let emit = |look: &Look, recipe: Recipe| {
                        let mut p = Parts::creature(None);
                        recipe.emit(&mut p, look, HumanoidBody::resolve(look));
                        p
                    };
                    let mut bare = base.clone();
                    let mut outfit = Outfit::worn(&bare);
                    outfit.head = Headwear::Bare;
                    bare.outfit = Some(outfit);
                    let bare = emit(&bare, Recipe::resolve(&bare));
                    let horns = |p: &Parts| {
                        p.chitin
                            .surface_triangles()
                            .flatten()
                            .filter(|v| v.x.abs() > 0.17)
                            .map(|p| p.to_array().map(f32::to_bits))
                            .collect::<HashSet<_>>()
                    };
                    let wanted = horns(&bare);
                    assert!(!wanted.is_empty());
                    let mut helm = base.clone();
                    let mut outfit = Outfit::worn(&helm);
                    outfit.head = Headwear::Helm;
                    helm.outfit = Some(outfit);
                    let worn: Vec<_> = std::iter::once(helm)
                        .chain(
                            Wardrobe::ALL
                                .into_iter()
                                .filter(|w| w.recipe_for(woman) == *w)
                                .map(|w| base.clone().dressed(w)),
                        )
                        .collect();
                    for look in worn {
                        let recipe = Recipe::resolve(&look);
                        let headwear = recipe.finish.headwear;
                        let result = emit(&look, recipe);
                        assert_eq!(
                            horns(&result),
                            wanted,
                            "{model:?}/{woman}/{build}/{headwear:?}"
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn leaf_crown_is_single_replaceable_headwear_owner() {
        for woman in [false, true] {
            let native = Look::with_choice(
                CreatureModel::Nymph,
                17,
                Some(Variant { woman, ..default() }),
            );
            assert!(matches!(Outfit::worn(&native).head, Headwear::LeafCrown(_)));
            let royal = native.clone().dressed(Wardrobe::RoyalPrincess);
            if woman {
                assert!(matches!(Outfit::worn(&royal).head, Headwear::Crown { .. }));
            }
            let mut bare = native.clone();
            let mut outfit = Outfit::worn(&bare);
            outfit.head = Headwear::Bare;
            bare.outfit = Some(outfit);
            let mut leaves = Parts::default();
            headwear_parts::leaf_crown(&mut leaves, native.cloth);
            assert_eq!(
                head_count(&native) - head_count(&bare),
                mesh_index_count(leaves)
            );
            assert_ne!(
                Recipe::resolve(&native).key(&native),
                Recipe::resolve(&bare).key(&bare)
            );
            assert_ne!(
                Recipe::resolve(&native).key(&native),
                Recipe::resolve(&royal).key(&royal)
            );
        }
    }

    #[test]
    fn fairy_flower_sprig_is_fitted_replaceable_and_transferable() {
        use crate::creatures::geometry::test_support::triangle_distance;
        for woman in [false, true] {
            for build in 0..3 {
                let native = Look::preview_adjusted(CreatureModel::Fairy, 42, |v| {
                    v.woman = woman;
                    v.build = build;
                    v.hair = build + 1;
                });
                let recipe = Outfit::worn(&native).head;
                assert!(matches!(recipe, Headwear::FlowerSprig { .. }));
                assert!(recipe.exposes_scalp() && !recipe.covers_ears() && !recipe.covers_face());

                // Compare actual emitted head triangles under the same
                // presentation, not the nominal joint-space anchor.
                let emit = |look: &Look| {
                    let mut p = Parts::default();
                    Recipe::resolve(look).emit(&mut p, look, HumanoidBody::resolve(look));
                    p
                };
                for base in [
                    native.clone(),
                    Look::preview_adjusted(CreatureModel::Human, 42, |v| {
                        v.woman = woman;
                        v.build = build;
                        v.hair = build + 1;
                    }),
                ] {
                    let mut bare = base.clone();
                    let mut outfit = Outfit::native(&base);
                    outfit.head = Headwear::Bare;
                    bare.outfit = Some(outfit);
                    let mut dressed = bare.clone();
                    outfit.head = recipe;
                    dressed.outfit = Some(outfit);
                    let bare_parts = emit(&bare);
                    let dressed_parts = emit(&dressed);
                    let leaves: Vec<_> = dressed_parts.satin.surface_triangles().collect();
                    let bare_leaves = bare_parts.satin.surface_triangles().count();
                    assert!(leaves.len() >= bare_leaves + 400, "visible leaf and petal fan");
                    let surface: Vec<_> = [&bare_parts.skin, &bare_parts.matte]
                        .into_iter()
                        .flat_map(Builder::surface_triangles)
                        .collect();
                    let min = leaves[bare_leaves..]
                        .iter()
                        .take(8)
                        .flatten()
                        .map(|&v| {
                            surface.iter().map(|&tri| triangle_distance(v, tri))
                                .fold(f32::INFINITY, f32::min)
                        })
                        .fold(f32::INFINITY, f32::min);
                    assert!(min < 0.012, "sprig must touch the worn head: {min}");
                    assert_ne!(
                        Recipe::resolve(&bare).key(&bare),
                        Recipe::resolve(&dressed).key(&dressed)
                    );
                }

                let mut equipment = Equipment::default();
                equipment.select("helm").unwrap();
                let covered = native.clone().equipped(equipment);
                assert_eq!(Outfit::worn(&covered).head, Headwear::Helm);
                let restored = covered.equipped(Equipment::default());
                assert_eq!(
                    Recipe::resolve(&native).key(&native),
                    Recipe::resolve(&restored).key(&restored)
                );
                let commoner = native.clone().dressed(Wardrobe::Commoner);
                assert_ne!(Outfit::worn(&commoner).head, recipe);
            }
        }
    }

    #[test]
    fn native_earrings_have_one_outfit_owner_in_actual_meshes() {
        for model in [CreatureModel::Nymph, CreatureModel::Medusa] {
            let native = Look::with_choice(
                model,
                17,
                Some(Variant {
                    woman: true,
                    ..default()
                }),
            );
            let mut anatomy = Parts::default();
            rogue::head_details(&mut anatomy, &native);
            let metal_only = Parts {
                metal: anatomy.metal,
                ..default()
            };
            assert_eq!(
                mesh_index_count(metal_only),
                0,
                "{model:?}: anatomy must not emit outfit jewelry"
            );
            for look in [
                native.clone(),
                native.clone().dressed(Wardrobe::RoyalPrincess),
                native.clone().dressed(Wardrobe::SylvanDuelist),
            ] {
                let mut outfit = Outfit::worn(&look);
                let selected = outfit.trimmings.earrings.expect("selected pair");
                let mut pair = Parts::default();
                accessory_parts::earrings(
                    &mut pair,
                    selected,
                    &face_shape(
                        &look,
                        !matches!(look.style, Style::Hobgoblin | Style::Troll),
                    )
                    .form,
                    EarAnatomy::default(),
                );
                let pair_indices = mesh_index_count(pair);
                assert!(pair_indices > 0);
                outfit.trimmings.earrings = None;
                let mut bare = look.clone();
                bare.outfit = Some(outfit);
                assert_eq!(
                    head_count(&look) - head_count(&bare),
                    pair_indices,
                    "{model:?}: exactly one selected pair"
                );
                assert_ne!(
                    Recipe::resolve(&look).key(&look),
                    Recipe::resolve(&bare).key(&bare)
                );
            }
            let man = Look::with_choice(
                model,
                17,
                Some(Variant {
                    woman: false,
                    ..default()
                }),
            );
            assert!(Outfit::worn(&man).trimmings.earrings.is_none());
        }
    }

    #[test]
    fn face_jewelry_follows_the_outfit_and_face_coverage() {
        let base = Look::with_choice(CreatureModel::BileDemon, 17, None);
        let mut bare = base.clone();
        let mut outfit = Outfit::native(&bare);
        let jewelry = outfit.trimmings.face_jewelry.expect("native nose ring");
        outfit.trimmings.face_jewelry = None;
        bare.outfit = Some(outfit);

        assert_eq!(Recipe::resolve(&base).finish.face_jewelry, Some(jewelry));
        assert_ne!(
            Recipe::resolve(&base).key(&base),
            Recipe::resolve(&bare).key(&bare)
        );
        assert!(head_count(&base) > head_count(&bare));
        for (name, closed) in [
            ("helm", true),
            ("visored-helmet", true),
            ("fedora", false),
            ("plumed-helmet", false),
        ] {
            let mut gear = super::super::super::outfit::Equipment::default();
            gear.select(name).unwrap();
            let worn = base.clone().equipped(gear);
            let control = bare.clone().equipped(gear);
            assert_eq!(
                Recipe::resolve(&worn).finish.face_jewelry,
                (!closed).then_some(jewelry)
            );
            if closed {
                assert_eq!(
                    Recipe::resolve(&worn).key(&worn),
                    Recipe::resolve(&control).key(&control)
                );
                assert_eq!(head_count(&worn), head_count(&control));
            } else {
                assert!(head_count(&worn) > head_count(&control));
            }
            assert!(!super::super::super::outfit::Composition::head_slot_changes_body(&worn));
            let restored = worn.equipped(super::super::super::outfit::Equipment::default());
            assert_eq!(
                Recipe::resolve(&restored).finish.face_jewelry,
                Some(jewelry)
            );
        }
    }

    #[test]
    fn dungeon_horn_adornment_follows_outfit_and_mount_coverage() {
        use crate::creatures::rogue_tests::spawn_one;
        for woman in [false, true] {
            let base = Look::preview_adjusted(CreatureModel::BileDemon, 31, |v| v.woman = woman);
            let native = Recipe::resolve(&base);
            let decoration = native.horn_adornment().expect("native horn ornaments");
            let mut without = base.clone();
            let mut outfit = Outfit::native(&without);
            outfit.trimmings.horn_adornment = None;
            without.outfit = Some(outfit);
            assert!(head_count(&base) > head_count(&without));
            assert_ne!(native.key(&base), Recipe::resolve(&without).key(&without));
            let (world, rig, _, _) = spawn_one(&base);
            for joint in [J::FlailL, J::FlailR] {
                assert_eq!(
                    world
                        .get::<ChildOf>(rig.joint(joint).unwrap())
                        .unwrap()
                        .parent(),
                    rig.joint(J::Head).unwrap()
                );
            }
            // Anatomy alone does not create an animated accessory.
            for look in [without.clone(), base.clone().dressed(Wardrobe::Commoner)] {
                assert!(Recipe::resolve(&look).horn_adornment().is_none());
                let (_, rig, _, _) = spawn_one(&look);
                assert!(rig.joint(J::FlailL).is_none() && rig.joint(J::FlailR).is_none());
            }
            for name in ["helm", "fedora", "plumed-helmet"] {
                let mut gear = Equipment::default();
                gear.select(name).unwrap();
                let worn = base.clone().equipped(gear);
                let control = without.clone().equipped(gear);
                assert!(Recipe::resolve(&worn).horn_adornment().is_none());
                assert_eq!(head_count(&worn), head_count(&control));
                let (_, rig, _, _) = spawn_one(&worn);
                assert!(rig.joint(J::FlailL).is_none() && rig.joint(J::FlailR).is_none());
                assert!(!super::super::super::outfit::Composition::head_slot_changes_body(&worn));
                let restored = worn.equipped(Equipment::default());
                assert_eq!(
                    Recipe::resolve(&restored).horn_adornment(),
                    Some(decoration)
                );
            }
            let mut incompatible = Look::preview_adjusted(CreatureModel::Goblin, 31, |_| {});
            let mut outfit = Outfit::native(&incompatible);
            outfit.trimmings.horn_adornment = Some(decoration);
            incompatible.outfit = Some(outfit);
            assert!(Recipe::resolve(&incompatible).horn_adornment().is_none());
        }
    }

    #[test]
    fn diadem_and_reaper_hoops_obey_their_resolved_outfit_slots() {
        for woman in [false, true] {
            let angel = Look::preview_adjusted(CreatureModel::DarkAngel, 31, |v| v.woman = woman);
            let native = Recipe::resolve(&angel);
            assert!(
                matches!(native.finish.headwear, Headwear::Diadem { broad, .. } if broad != woman)
            );
            let commoner = angel.clone().dressed(Wardrobe::Commoner);
            assert_eq!(Recipe::resolve(&commoner).finish.headwear, Headwear::Bare);
            assert_ne!(
                native.key(&angel),
                Recipe::resolve(&commoner).key(&commoner)
            );
            assert!(head_count(&angel) > head_count(&commoner));
            let mut gear = Equipment::default();
            gear.select("fedora").unwrap();
            let equipped = angel.clone().equipped(gear);
            assert!(matches!(
                Recipe::resolve(&equipped).finish.headwear,
                Headwear::Equipment(_)
            ));
            let restored = equipped.equipped(Equipment::default());
            assert_eq!(
                native.key(&angel),
                Recipe::resolve(&restored).key(&restored)
            );
        }

        let reaper = Look::preview_adjusted(CreatureModel::HornedReaper, 31, |v| v.woman = true);
        let native = Recipe::resolve(&reaper);
        let hoops = native.finish.earrings.expect("native hoop recipe");
        let commoner = reaper.clone().dressed(Wardrobe::Commoner);
        assert!(Recipe::resolve(&commoner).finish.earrings.is_none());
        assert!(head_count(&reaper) > head_count(&commoner));
        for (name, covered) in [("helm", true), ("fedora", false)] {
            let mut gear = Equipment::default();
            gear.select(name).unwrap();
            let equipped = reaper.clone().equipped(gear);
            assert_eq!(
                Recipe::resolve(&equipped).finish.earrings,
                (!covered).then_some(hoops)
            );
            let restored = equipped.equipped(Equipment::default());
            assert_eq!(
                native.key(&reaper),
                Recipe::resolve(&restored).key(&restored)
            );
        }
    }

    #[test]
    fn dungeon_native_head_adornments_follow_outfit_ownership() {
        for species in [
            CreatureModel::Goblin,
            CreatureModel::Drider,
            CreatureModel::Imp,
        ] {
            let base = Look::preview_adjusted(species, 31, |_| {});
            let native = Recipe::resolve(&base);
            let jewelry = native.finish.earrings.expect("native ear hoops");
            assert!(matches!(jewelry, Earrings::SizedHoops { .. }));
            let commoner = base.clone().dressed(Wardrobe::Commoner);
            assert!(Recipe::resolve(&commoner).finish.earrings.is_none());
            assert_ne!(native.key(&base), Recipe::resolve(&commoner).key(&commoner));
            if species == CreatureModel::Goblin {
                assert!(matches!(native.finish.headwear, Headwear::FoldedCap(_)));
                assert_eq!(Recipe::resolve(&commoner).finish.headwear, Headwear::Bare);
                let mut control = base.clone();
                let mut outfit = Outfit::native(&control);
                outfit.head = Headwear::Bare;
                control.outfit = Some(outfit);
                assert_ne!(native.key(&base), Recipe::resolve(&control).key(&control));
                assert!(head_count(&base) > head_count(&control));
            }
            let restored = commoner.dressed(Wardrobe::Native);
            assert_eq!(Recipe::resolve(&restored).key(&restored), native.key(&base));
            for (name, covered) in [("helm", true), ("plumed-helmet", true), ("fedora", false)] {
                let mut equipment = Equipment::default();
                equipment.select(name).unwrap();
                let worn = base.clone().equipped(equipment);
                assert_eq!(
                    Recipe::resolve(&worn).finish.earrings,
                    (!covered).then_some(jewelry)
                );
                let restored = worn.equipped(Equipment::default());
                assert_eq!(Recipe::resolve(&restored).key(&restored), native.key(&base));
            }
        }
    }

    #[test]
    fn hobgoblin_earrings_attach_to_exposed_pinnae_not_human_cheeks() {
        // Supply a wardrobe hoop even before native jewelry is selected.
        // The same resolved accessory must follow the real ear under an
        // open hat, and disappear with a helmet that folds the ears.
        let recipe = Earrings::SizedHoops {
            metal: GILT * 0.8,
            radius: 0.018,
            thickness: 0.0035,
            front_facing: true,
        };
        for build in 0..3 {
            let base = Look::preview_adjusted(CreatureModel::Hobgoblin, 42, |v| {
                v.woman = true;
                v.build = build;
            });
            for (item, covered) in [
                (None, false),
                (Some("fedora"), false),
                (Some("helm"), true),
                (Some("plumed-helmet"), true),
            ] {
                // The open-face plumed helmet still folds and covers the ears.
                if item == Some("plumed-helmet") && build != 1 {
                    continue;
                }
                let mut gear = super::super::super::outfit::Equipment::default();
                if let Some(item) = item {
                    gear.select(item).unwrap();
                }
                let mut with = base.clone();
                let mut outfit = Outfit::native(&with);
                outfit.trimmings.earrings = Some(recipe);
                with.outfit = Some(outfit);
                let with = with.equipped(gear);
                let mut without = base.clone();
                let mut outfit = Outfit::native(&without);
                outfit.trimmings.earrings = None;
                without.outfit = Some(outfit);
                let without = without.equipped(gear);
                let emit = |look: &Look| {
                    let mut parts = Parts::default();
                    Recipe::resolve(look).emit(&mut parts, look, HumanoidBody::resolve(look));
                    parts
                };
                let worn = emit(&with);
                let bare = emit(&without);
                let key = |tri: [Vec3; 3]| tri.map(|at| at.to_array().map(f32::to_bits));
                let existing: std::collections::HashSet<_> =
                    bare.gold.surface_triangles().map(key).collect();
                let added: Vec<_> = worn
                    .gold
                    .surface_triangles()
                    .filter(|tri| !existing.contains(&key(*tri)))
                    .flatten()
                    .collect();
                let headwear = Outfit::worn(&with).head;
                assert_eq!(headwear.covers_ears(), covered);
                if covered {
                    assert!(added.is_empty(), "closed headwear must omit the pair");
                    continue;
                }
                let mut ears = Parts::default();
                hobgoblin_ears(&mut ears, &with, headwear);
                for side in [-1.0, 1.0] {
                    let points: Vec<_> = added.iter().filter(|at| side * at.x > 0.0).collect();
                    assert!(!points.is_empty(), "missing hoop: {build}/{item:?}/{side}");
                    let lo = points
                        .iter()
                        .map(|at| at.x * side)
                        .fold(f32::INFINITY, f32::min);
                    let hi = points
                        .iter()
                        .map(|at| at.x * side)
                        .fold(f32::NEG_INFINITY, f32::max);
                    let top = points
                        .iter()
                        .map(|at| at.y)
                        .fold(f32::NEG_INFINITY, f32::max);
                    let x = side * (lo + hi) * 0.5;
                    eprintln!("build={build} item={item:?} side={side} hoop x={x:.4} top={top:.4}");
                    assert!(x.abs() > 0.135, "hoop attached to a generic human cheek");
                    let surface = ears
                        .matte
                        .outer_surface(Vec3::new(x, top - 0.0035, -0.12), Vec3::Z)
                        .expect("hoop top must enter the emitted pinna");
                    assert!(
                        points.iter().any(|at| at.distance(surface) < 0.006),
                        "hoop floats away from actual ear: {build}/{item:?}/{side}"
                    );
                }
            }
        }
    }

    #[test]
    fn earring_recipe_kind_and_material_are_head_cache_inputs() {
        let base = Look::with_choice(
            CreatureModel::Nymph,
            17,
            Some(Variant {
                woman: true,
                ..default()
            }),
        );
        let mut keys = std::collections::HashSet::new();
        for earrings in [
            None,
            Some(Earrings::Drops { metal: Vec3::ONE }),
            Some(Earrings::Drops {
                metal: Vec3::splat(0.5),
            }),
            Some(Earrings::Hoops { metal: Vec3::ONE }),
            Some(Earrings::GemDrops {
                metal: Vec3::ONE,
                gem: Vec3::X,
            }),
            Some(Earrings::GemDrops {
                metal: Vec3::ONE,
                gem: Vec3::Y,
            }),
        ] {
            let mut look = base.clone();
            let mut outfit = Outfit::native(&look);
            outfit.trimmings.earrings = earrings;
            look.outfit = Some(outfit);
            assert!(keys.insert(Recipe::resolve(&look).key(&look)));
        }
    }
}

#[cfg(test)]
mod native_helm_rim_tests {
    use super::*;
    #[test]
    fn native_helm_rim_upper_edge_clears_actual_shell() {
        let mut shell = Parts::default().metal;
        native_helm_shell(&mut shell, STEEL);
        let mut rim = shell.empty_like();
        native_helm_rim(&mut rim, &shell, HELM_RIM);
        let tris: Vec<_> = rim.surface_triangles().collect();
        let top = tris
            .iter()
            .flatten()
            .map(|p| p.y)
            .fold(f32::NEG_INFINITY, f32::max);
        let mut count = 0;
        let (mut min, mut max) = (f32::INFINITY, f32::NEG_INFINITY);
        let mut worst = Vec3::ZERO;
        for p in tris.iter().flatten().filter(|p| (p.y - top).abs() < 1e-6) {
            let origin = Vec3::Y * p.y;
            let out = (*p - origin).normalize();
            let hit = shell
                .outer_surface(origin, out)
                .expect("upper rim requires shell support");
            let gap = (*p - hit).dot(out);
            if gap < min {
                min = gap;
                worst = *p;
            }
            max = max.max(gap);
            count += 1;
        }
        eprintln!(
            "native helm actual upper-edge witnesses={count} min={min} max={max} worst={worst:?}"
        );
        assert!(count >= 18);
        assert!(
            min >= 0.0,
            "gold upper edge intersects shell: min={min} worst={worst:?}"
        );
        assert!(
            max <= 0.018,
            "gold upper edge stands off too far: max={max}"
        );
    }
}

#[cfg(test)]
mod native_helm_rim_controls {
    use super::*;

    #[test]
    fn closed_helmets_clear_the_actual_lower_face() {
        for species in [
            CreatureModel::Human,
            CreatureModel::Orc,
            CreatureModel::Troll,
        ] {
            for woman in [false, true] {
                for build in 0..3 {
                    let look = Look::with_choice(
                        species,
                        42,
                        Some(Variant {
                            woman,
                            build,
                            ..default()
                        }),
                    );
                    let mut face = Parts::default();
                    human_face(&mut face, &look, look.style != Style::Troll);
                    rogue::head_details(&mut face, &look);
                    for helmet in ["helm", "visored-helmet", "helm:royal"] {
                        let mut equipment = Equipment::default();
                        if helmet == "helm:royal" {
                            equipment
                                .select_finished("helm", Some(tor_protocol::livery::Livery::ROYAL))
                                .unwrap();
                        } else {
                            equipment.select(helmet).unwrap();
                        }
                        let look = look.clone().equipped(equipment);
                        let mut worn = Parts::default();
                        Recipe::resolve(&look).emit(&mut worn, &look, HumanoidBody::resolve(&look));
                        if helmet == "helm:royal" {
                            // The dyed female folded visor and ordinary plated
                            // shell use the actual polished steel material.
                            assert!(worn.steel.surface_triangles().next().is_some());
                        }
                        for x in [-0.026, 0.0, 0.026] {
                            for y in [0.108, 0.12, 0.132, 0.137] {
                                let origin = Vec3::new(x, y, -0.25);
                                let skin = [&face.skin, &face.matte]
                                    .into_iter()
                                    .filter_map(|part| part.outer_surface(origin, Vec3::Z))
                                    .map(|at| at.z)
                                    .fold(0.0f32, f32::max);
                                let metal = [&worn.metal, &worn.steel, &worn.gold]
                                    .into_iter()
                                    .filter_map(|part| part.outer_surface(origin, Vec3::Z))
                                    .map(|at| at.z)
                                    .reduce(f32::max)
                                    .expect("closed lower face plate");
                                assert!(
                                    metal > skin + 0.001,
                                    "{species:?} {woman} build {build} {helmet} at {x},{y}: plate {metal}, face {skin}"
                                );
                            }
                        }
                    }
                }
            }
        }
    }
    #[test]
    fn dungeon_closed_helmets_clear_retained_face_geometry() {
        for species in [CreatureModel::BileDemon, CreatureModel::Goblin] {
            let look = Look::preview_adjusted(species, 31, |_| {});
            for helmet in ["helm", "visored-helmet"] {
                let mut equipment = Equipment::default();
                equipment.select(helmet).unwrap();
                let equipped = look.clone().equipped(equipment);
                // Test the anatomy retained by this actual equipment, not
                // the uncovered face dressed in an unrelated headwear enum.
                let mut face = Parts::default();
                dungeon_parts::head(&mut face, &equipped, Outfit::worn(&equipped).head);
                human_face(&mut face, &equipped, equipped.style != Style::Troll);
                rogue::head_details(&mut face, &equipped);
                let mut worn = Parts::default();
                Recipe::resolve(&equipped).emit(
                    &mut worn,
                    &equipped,
                    HumanoidBody::resolve(&equipped),
                );
                for x in [-0.025, 0.0, 0.025] {
                    for y in [0.105, 0.12, 0.132] {
                        let origin = Vec3::new(x, y, -0.25);
                        let face_z = [&face.skin, &face.matte]
                            .into_iter()
                            .filter_map(|part| part.outer_surface(origin, Vec3::Z))
                            .map(|at| at.z)
                            .fold(0.0_f32, f32::max);
                        let helmet_z = [&worn.metal, &worn.steel, &worn.gold]
                            .into_iter()
                            .filter_map(|part| part.outer_surface(origin, Vec3::Z))
                            .map(|at| at.z)
                            .reduce(f32::max)
                            .expect("closed face plate");
                        assert!(
                            helmet_z > face_z + 0.001,
                            "{species:?} {helmet} ({x},{y}): helmet {helmet_z}, face {face_z}"
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn native_helm_shell_recipe_is_unchanged() {
        let mut actual = Parts::default().metal;
        let mut expected = actual.empty_like();
        native_helm_shell(&mut actual, STEEL);
        tube(
            &mut expected,
            &[
                Vec3::Y * 0.04,
                Vec3::Y * 0.14,
                Vec3::Y * 0.26,
                Vec3::Y * 0.31,
            ],
            &[(0.128, 0.132), (0.136, 0.14), (0.13, 0.134), (0.11, 0.112)],
            STEEL,
        );
        expected.blob(Vec3::Y * 0.3, Vec3::new(0.11, 0.05, 0.112), 0, 0.0, STEEL);
        actual.assert_same_recipe(&expected);
    }
    #[test]
    fn native_helm_rim_is_supported_with_bounded_relief() {
        let mut shell = Parts::default().metal;
        native_helm_shell(&mut shell, STEEL);
        let mut rim = shell.empty_like();
        native_helm_rim(&mut rim, &shell, HELM_RIM);
        let triangles: Vec<_> = rim.surface_triangles().collect();
        assert_eq!(
            triangles.len(),
            640,
            "complete closed-band topology required"
        );
        let key = |p: Vec3| p.to_array().map(|v| (v * 1e7).round() as i64);
        let mut edges = std::collections::BTreeMap::new();
        for tri in &triangles {
            for (a, b) in [(tri[0], tri[1]), (tri[1], tri[2]), (tri[2], tri[0])] {
                let (a, b) = (key(a), key(b));
                assert_ne!(a, b, "degenerate rim edge");
                let (pair, sign) = if a < b { ((a, b), 1) } else { ((b, a), -1) };
                let count = edges.entry(pair).or_insert((0usize, 0i32));
                count.0 += 1;
                count.1 += sign;
            }
        }
        assert!(
            edges
                .values()
                .all(|&(count, winding)| count == 2 && winding == 0),
            "rim must be closed with consistently wound shared edges"
        );
        let (mut min_gap, mut max_gap) = (f32::INFINITY, f32::NEG_INFINITY);
        let mut worst = Vec3::ZERO;
        let mut samples = 0usize;
        for tri in triangles {
            for point in [
                tri[0],
                tri[1],
                tri[2],
                (tri[0] + tri[1]) * 0.5,
                (tri[1] + tri[2]) * 0.5,
                (tri[2] + tri[0]) * 0.5,
                (tri[0] + tri[1] + tri[2]) / 3.0,
            ] {
                assert!(point.is_finite());
                assert!((0.04 - 1e-6..=0.068 + 1e-6).contains(&point.y));
                let origin = Vec3::Y * point.y;
                let outward = (point - origin).normalize();
                let support = shell
                    .outer_surface(origin, outward)
                    .expect("supported full band");
                let gap = (point - support).dot(outward);
                if gap < min_gap {
                    min_gap = gap;
                    worst = point;
                }
                max_gap = max_gap.max(gap);
                samples += 1;
            }
        }
        eprintln!("whole-band samples={samples} min={min_gap} max={max_gap} worst={worst:?}");
        assert!(
            min_gap >= 0.0009,
            "rim minimum relief {min_gap} at {worst:?}"
        );
        assert!(max_gap <= 0.0131, "rim maximum relief {max_gap}");
    }
}
