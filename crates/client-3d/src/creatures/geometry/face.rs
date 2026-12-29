use super::*;

pub(super) fn eyes(p: &mut Parts, accent: Option<Accent>, center: Vec3, spread: f32, size: f32) {
    if let Some(accent) = accent {
        p.accent = Some(accent);
        for side in [-1.0, 1.0] {
            p.glow.blob(
                center + Vec3::X * side * spread,
                Vec3::splat(size),
                0,
                0.0,
                Vec3::ONE,
            );
        }
    } else {
        cartoon_eyes(p, center, spread, size, Vec3::new(0.36, 0.22, 0.11));
    }
}

/// A face of moderate, modelled features: skull and jaw, cheekbones, a nose
/// with a bridge and wings, lidded eyes, brows, lips and ears. Women's faces
/// are softer in the jaw, with finer brows, lashes and fuller lips.
/// A sculpted human head and the mouth it carries.
pub(in crate::creatures) struct FaceShape {
    pub form: crate::sdf::Sculpt,
    /// Some projecting anatomy (such as a hooked nose) overhangs the
    /// underlying face. Mouth, eyes and brows still belong to that plane.
    attachment_plane: Option<crate::sdf::Sculpt>,
    pub mouth_width: f32,
    /// How far the mouth corners lift, and how far one side does.
    pub smile: f32,
    pub smirk: f32,
    /// Front meshing limit follows the anatomical projection of the nose.
    front_bound: f32,
}

impl FaceShape {
    pub(super) fn face_plane(&self) -> &crate::sdf::Sculpt {
        self.attachment_plane.as_ref().unwrap_or(&self.form)
    }
}

/// The face sculpt, static eye and animated lid share one anatomical
/// layout. Other heads retain their established proportions.
#[derive(Clone, Copy)]
pub(super) struct FaceEyeLayout {
    pub center: Vec3,
    pub spread: f32,
    pub size: f32,
}

impl FaceEyeLayout {
    pub(super) fn of(l: &Look) -> Self {
        if l.model == CreatureModel::Goblin {
            Self {
                center: Vec3::new(0., 0.159, 0.088),
                spread: 0.044,
                size: if l.v.woman { 0.0195 } else { 0.0185 },
            }
        } else {
            Self {
                center: Vec3::new(0., 0.16, 0.088),
                spread: 0.038,
                size: if l.v.woman { 0.0158 } else { 0.0145 },
            }
        }
    }

    pub(super) fn at(self, side: f32) -> Vec3 {
        self.center + Vec3::X * side * self.spread
    }
}

fn goblin_face_visible(l: &Look) -> bool {
    l.model == CreatureModel::Goblin && !Outfit::worn(l).head.covers_face()
}

const TROLL_NOSE_CENTER: Vec3 = Vec3::new(0.0, 0.126, 0.122);
const TROLL_NOSE_RADII: Vec3 = Vec3::new(0.034, 0.025, 0.036);

pub(in crate::creatures) fn face_shape(l: &Look, nose: bool) -> FaceShape {
    let fem = l.v.woman;
    let projecting_nose = goblin_face_visible(l);
    // The head is sculpted as one surface: cranium and jaw blended,
    // cheekbones and a brow over carved eye sockets, a nose that grows out of
    // the face with its wings, lips with a fitted mouth line, a chin, ears.
    use crate::sdf::{Sculpt, Shape::*};
    // Her nose is finer and narrower, as drawn on the sheets.
    let n = if fem { 0.76 } else { 1.0 };
    let gaunt = matches!(
        l.style,
        Style::Zombie | Style::Vampire | Style::Phantom | Style::Wraith
    );
    let brute = matches!(l.style, Style::Hobgoblin | Style::Orc | Style::Troll);
    // A living woman's face is soft and rounded, as on the concept sheets:
    // full lower cheeks, a small chin and full lips. The undead keep their
    // hollows and the brutes their heavy planes.
    let soft = fem && !gaunt && !brute;
    let reaper = l.model == CreatureModel::HornedReaper && !fem;
    let mut jaw = if fem {
        Vec3::new(0.069, 0.066, 0.075)
    } else {
        [
            Vec3::new(0.078, 0.067, 0.078),
            Vec3::new(0.083, 0.069, 0.08),
            Vec3::new(0.089, 0.07, 0.082),
        ][l.v.build as usize]
    };
    if fem {
        jaw.x *= [0.96, 1.0, 1.06][l.v.build as usize];
    }
    if reaper {
        jaw.x *= 1.14;
        jaw.y *= 1.12;
    } else if gaunt {
        jaw *= Vec3::new(0.87, 1.0, 0.95);
    } else if brute {
        jaw *= Vec3::new(1.12, 0.96, 1.04);
    }
    let mut head = Sculpt::default();
    let mut front_bound = 0.14_f32;
    let cranium = super::super::anatomy::HumanoidCranium::STANDARD;
    head.add(Ellipsoid(cranium.center, cranium.radii), 0.0)
        .add(Ellipsoid(Vec3::new(0.0, 0.112, 0.025), jaw), 0.022)
        .add(
            Ellipsoid(
                // Taller support joins the lower lip to the jaw without changing
                // the chin's forward plane, width, or lower extent.
                Vec3::new(0.0, 0.065, if soft { 0.07 } else { 0.068 }),
                Vec3::new(0.037, 0.031, 0.027)
                    * if reaper {
                        Vec3::new(1.52, 1.44, 1.21)
                    } else if soft {
                        Vec3::new(0.8, 0.88, 0.95)
                    } else if fem {
                        Vec3::splat(0.9)
                    } else {
                        Vec3::ONE
                    },
            ),
            0.024,
        )
        .add(
            Capsule(
                Vec3::new(0.0, 0.02, -0.01),
                Vec3::new(0.0, 0.1, -0.01),
                0.044 * n,
                0.046,
            ),
            0.03,
        );
    for side in [-1.0f32, 1.0] {
        // A broad malar pad flows into the midcheek. A thin raised ridge
        // over an empty lower cheek ages healthy faces at portrait distance.
        head.add(
            Ellipsoid(
                Vec3::new(side * 0.053, if gaunt { 0.135 } else { 0.13 }, 0.055),
                if gaunt {
                    Vec3::new(0.03, 0.022, 0.025)
                } else {
                    Vec3::new(0.032, 0.027, 0.027)
                },
            ),
            if gaunt { 0.024 } else { 0.03 },
        )
        .add(
            Ellipsoid(
                EarAnatomy::default().center(side),
                EarAnatomy::default().radii,
            ),
            0.01,
        );
    }
    if soft {
        // Full, soft cheeks round the face under the cheekbones, instead of
        // a flat front meeting flat sides; held above the jaw line so they
        // never sag into jowls.
        for side in [-1.0f32, 1.0] {
            head.add(
                Ellipsoid(
                    Vec3::new(side * 0.046, 0.108, 0.061),
                    Vec3::new(0.031, 0.027, 0.03),
                ),
                0.03,
            );
        }
    }
    // The brow, heavier on men.
    head.add(
        Ellipsoid(
            Vec3::new(0.0, 0.186, 0.078),
            Vec3::new(0.072, if brute { 0.022 } else { 0.013 }, 0.022)
                * if fem && !brute { 0.9 } else { 1.0 },
        ),
        0.012,
    );
    if projecting_nose {
        front_bound = 0.246;
    } else if l.style == Style::Troll {
        // A broad bulb still gives the troll its recognizable ruddy nose,
        // but the bridge and wings grow out of the sculpted face. The same
        // surface now supports the nostrils, skin pigment and headwear fit.
        front_bound = front_bound.max(TROLL_NOSE_CENTER.z + TROLL_NOSE_RADII.z + 0.012);
        head.add(
            Capsule(
                Vec3::new(0.0, 0.176, 0.092),
                Vec3::new(0.0, 0.137, 0.114),
                0.009,
                0.015,
            ),
            0.014,
        )
        .add(Ellipsoid(TROLL_NOSE_CENTER, TROLL_NOSE_RADII), 0.013);
        for side in [-1.0f32, 1.0] {
            head.add(
                Ellipsoid(
                    Vec3::new(side * 0.025, 0.120, 0.113),
                    Vec3::new(0.017, 0.012, 0.022),
                ),
                0.009,
            )
            .carve(
                Ellipsoid(
                    Vec3::new(side * 0.018, 0.117, 0.146),
                    Vec3::new(0.009, 0.006, 0.012),
                ),
                0.003,
            );
        }
    } else if l.style == Style::Hobgoblin {
        // A low, broad bridge is part of the cheek and brow sculpt, not a
        // separate ball in front of the face. Keep it under the visor.
        head.add(
            Capsule(
                Vec3::new(0.0, 0.176, 0.092),
                Vec3::new(0.0, 0.138, 0.113),
                0.012,
                0.016,
            ),
            0.010,
        )
        .add(
            Ellipsoid(Vec3::new(0.0, 0.131, 0.118), Vec3::new(0.023, 0.016, 0.015)),
            0.008,
        );
        for side in [-1.0f32, 1.0] {
            head.add(
                Ellipsoid(
                    Vec3::new(side * 0.017, 0.125, 0.111),
                    Vec3::new(0.011, 0.008, 0.013),
                ),
                0.008,
            )
            .carve(
                Ellipsoid(
                    Vec3::new(side * 0.014, 0.119, 0.124),
                    Vec3::new(0.005, 0.003, 0.008),
                ),
                0.003,
            );
        }
    } else if nose {
        head.add(
            Capsule(
                Vec3::new(0.0, 0.18, 0.094),
                Vec3::new(0.0, 0.135, 0.118),
                0.009 * n,
                0.014 * n,
            ),
            0.012,
        )
        .add(
            Ellipsoid(
                Vec3::new(0.0, 0.13, 0.117),
                Vec3::new(0.018, 0.015, 0.016) * n,
            ),
            0.008,
        );
        for side in [-1.0f32, 1.0] {
            head.add(
                Ellipsoid(
                    Vec3::new(side * 0.014 * n, 0.126, 0.106),
                    Vec3::splat(0.011 * n),
                ),
                0.006,
            );
        }
    }
    // A shallow perioral plane supports the lips and flows into the chin.
    // Keep its sides inside the cheek planes, including the undead hollows.
    // On a soft face it is wider and shallower, melting into the cheeks so
    // no edge of it shows beside the mouth corners.
    head.add(
        Ellipsoid(
            Vec3::new(0.0, 0.088, 0.071),
            if soft {
                Vec3::new(0.05, 0.028, 0.023)
            } else {
                Vec3::new(if gaunt { 0.035 } else { 0.04 }, 0.028, 0.025)
            },
        ),
        if soft { 0.028 } else { 0.014 },
    );
    // Lip heights exceed the surface-net spacing; narrow carved slits below
    // that spacing produce alternating normals and dark, broken mouth corners.
    let mouth_width = if reaper {
        0.046
    } else if brute {
        0.032
    } else if gaunt {
        0.027
    } else {
        0.03
    };
    let full = if soft {
        1.5
    } else if fem {
        1.25
    } else {
        1.0
    };
    let pout = if reaper {
        0.003
    } else if soft {
        0.0055
    } else {
        0.0
    };
    head.add(
        Ellipsoid(
            Vec3::new(0.0, 0.098, 0.093 + pout * 0.5),
            Vec3::new(mouth_width, 0.0065 * full, 0.007 + pout),
        ),
        0.01,
    )
    .add(
        Ellipsoid(
            Vec3::new(0.0, 0.086, 0.091 + pout),
            Vec3::new(mouth_width * 0.92, 0.007 * full, 0.007 + pout),
        ),
        0.01,
    );
    if soft {
        // The cupid's bow: the upper lip's two peaks either side of the
        // philtrum.
        for side in [-1.0f32, 1.0] {
            head.add(
                Ellipsoid(
                    Vec3::new(side * 0.008, 0.1025, 0.095),
                    Vec3::new(0.009, 0.004, 0.005),
                ),
                0.004,
            );
        }
    }
    // Each kind wears its own expression: adventurers half-smile, soldiers
    // and hobgoblins scowl, vampires smirk to one side, the dead hang slack.
    let (smile, _scowl, smirk) = match l.style {
        Style::Hero | Style::Scout | Style::Caster | Style::Common | Style::Centaur => {
            (0.006, -0.004, 0.0)
        }
        // Fey grin; the medusa smirks like the vampire.
        Style::Leprechaun | Style::Nymph => (0.009, -0.004, 0.0),
        Style::Hobgoblin | Style::Sentinel | Style::Orc | Style::Troll => (-0.004, 0.009, 0.0),
        Style::Vampire | Style::Medusa => (0.0, 0.005, 0.006),
        Style::Phantom | Style::Wraith => (-0.003, 0.004, 0.0),
        Style::Zombie => (-0.006, -0.006, 0.0),
        _ => (0.0, 0.0, 0.0),
    };
    let (smile, smirk) = portrait(l).map_or((smile, smirk), |paint| (paint.smile, 0.0035));
    // The expression follows the continuous lip surface. Its narrow seam is
    // explicit fitted geometry below, independent of the face mesh grid.
    if smile > 0.0 {
        // Cheeks lift with the smile.
        for side in [-1.0f32, 1.0] {
            // On a soft face the lift melts into the full cheek around it.
            head.add(
                Ellipsoid(
                    Vec3::new(side * 0.036, 0.104, 0.082),
                    if soft {
                        Vec3::new(0.009, 0.007, 0.007)
                    } else {
                        Vec3::new(0.012, 0.009, 0.009)
                    },
                ),
                if soft { 0.02 } else { 0.014 },
            );
        }
    }
    for side in [-1.0f32, 1.0] {
        // Broad cheek planes and a defined chin keep the larger storybook
        // head adult. Undead have hollow lower cheeks, not a healthy round
        // face recoloured green; their skull still remains one closed form.
        head.carve(
            Beyond(
                Vec3::new(side * 0.8, 0.0, 0.6),
                if brute {
                    0.113
                } else if soft {
                    0.116
                } else {
                    0.106
                },
            ),
            if soft { 0.028 } else { 0.01 },
        );
        if gaunt {
            // A shallow, tall hollow below the cheekbone reads as a lean
            // facial plane rather than a second round eye socket.
            let hollow = if l.style == Style::Zombie {
                0.026
            } else {
                0.021
            };
            head.carve(
                Ellipsoid(
                    Vec3::new(side * 0.085, 0.105, 0.074),
                    Vec3::new(hollow, 0.037, 0.019),
                ),
                0.015,
            );
        }
        // Eye sockets under the brow.
        let eye = FaceEyeLayout::of(l);
        let radius = if l.model == CreatureModel::Goblin {
            Vec3::new(0.023, 0.017, 0.016) * (eye.size / 0.0158)
        } else {
            Vec3::new(0.023, 0.017, 0.016)
        };
        head.carve(Ellipsoid(eye.at(side).with_z(0.1), radius), 0.01);
    }
    let attachment_plane = projecting_nose.then(|| head.clone());
    if projecting_nose {
        // Join the extended nose after the facial side planes and socket
        // carve. Those planes shape the cheeks, not the protruding nose.
        let width = if fem { 0.90 } else { 1.0 };
        head.add(
            Capsule(
                Vec3::new(0., 0.168, 0.091),
                Vec3::new(0., 0.127, 0.135),
                0.013 * width,
                0.023 * width,
            ),
            0.012,
        )
        .add(
            Capsule(
                Vec3::new(0., 0.127, 0.135),
                Vec3::new(0., 0.106, 0.215),
                0.023 * width,
                0.012 * width,
            ),
            0.010,
        )
        .add(
            Capsule(
                Vec3::new(0., 0.106, 0.215),
                Vec3::new(0., 0.084, 0.210),
                0.012 * width,
                0.0045 * width,
            ),
            0.008,
        );
        for side in [-1., 1.] {
            head.carve(
                Ellipsoid(
                    Vec3::new(side * 0.014 * width, 0.111, 0.149),
                    Vec3::new(0.009, 0.006, 0.014) * width,
                ),
                0.003,
            );
        }
    }
    FaceShape {
        form: head,
        attachment_plane,
        mouth_width,
        smile: if reaper { -0.006 } else { smile },
        smirk: if reaper { 0.001 } else { smirk },
        front_bound,
    }
}

/// Exposed upper canines follow the actual wearer’s lip and lower facial
/// surface. A narrow, short root-to-tip taper reads as a fang rather than
/// an oversized tusk or a point floating through the chin.
fn fitted_upper_canines(
    builder: &mut Builder,
    head: &crate::sdf::Sculpt,
    mouth_width: f32,
    mouth_height: impl Fn(f32) -> f32,
) {
    for side in [-1.0_f32, 1.0] {
        let x = side * mouth_width * 0.55;
        let y = mouth_height(x);
        let at = |height: f32, lift: f32| {
            let (point, normal) = torso_surface_frame(head, Vec2::new(x, height), true);
            point + normal * lift
        };
        tube(
            builder,
            &[
                at(y + 0.001, -0.002),
                at(y - 0.009, 0.003),
                at(y - 0.020, 0.003),
            ],
            &[(0.004, 0.0035), (0.0027, 0.0025), (0.0005, 0.0005)],
            BONE.lerp(Vec3::ONE, 0.24),
        );
    }
}

/// Lower tusks seat against the actual lip and cheek support. The
/// authored site and scale express the wearer's anatomy; the same sweep
/// carries each rooted tooth rather than adding a free-floating claw.
pub(super) fn fitted_lower_tusks(
    b: &mut Builder,
    head: &crate::sdf::Sculpt,
    site: Vec2,
    scale: f32,
) {
    for side in [-1.0f32, 1.0] {
        let (seat, normal) = torso_surface_frame(head, Vec2::new(side * site.x, site.y), true);
        let root = seat - normal * (0.004 * scale);
        tube(
            b,
            &[
                root,
                seat + Vec3::new(side * 0.003, 0.013, 0.006) * scale,
                seat + Vec3::new(side * 0.002, 0.026, 0.008) * scale,
                seat + Vec3::new(-side * 0.002, 0.036, 0.005) * scale,
            ],
            &[
                (0.008 * scale, 0.007 * scale),
                (0.007 * scale, 0.006 * scale),
                (0.0045 * scale, 0.004 * scale),
                (0.0007 * scale, 0.0007 * scale),
            ],
            BONE,
        );
    }
}

/// A feathered mark in the head's face plane. The mesh supplies the actual
/// skin surface; the recipe describes only the pigment's location, shape
/// and tilt. This avoids floating pieces on different jaw or cheek builds.
fn face_patch(at: Vec2, center: Vec2, radii: Vec2, shear: f32) -> f32 {
    let d = at - center;
    let span = Vec2::new(d.x - shear * d.y, d.y) / radii;
    1.0 - super::surface::pigment_edge(span.length_squared(), 0.85, 0.40)
}

fn weathered_brow(at: Vec3, normal: Vec3) -> f32 {
    use super::surface::pigment_edge;
    // A thin angled mark on the same forehead surface as the rest of the
    // skin. Facing limits the pigment to the temple rather than the scalp.
    face_patch(
        at.truncate(),
        Vec2::new(-0.058, 0.199),
        Vec2::new(0.015, 0.029),
        0.50,
    ) * pigment_edge(normal.z, 0.23, 0.17)
}

fn troll_nose_pigment(at: Vec3) -> f32 {
    face_patch(
        at.truncate(),
        TROLL_NOSE_CENTER.truncate(),
        Vec2::new(0.042, 0.035),
        0.0,
    ) * super::surface::pigment_edge(at.z, 0.119, 0.021)
}

fn leprechaun_blush(at: Vec3, normal: Vec3) -> f32 {
    let face = Vec2::new(at.x.abs(), at.y);
    face_patch(face, Vec2::new(0.060, 0.125), Vec2::new(0.023, 0.018), 0.20)
        * super::surface::pigment_edge(normal.z, 0.23, 0.17)
}

fn medusa_scale_markings(at: Vec3, normal: Vec3) -> f32 {
    use super::surface::pigment_edge;
    let face = Vec2::new(at.x.abs(), at.y);
    // Short staggered scales taper down the temple, with a softer edge
    // than a separate flat piece. Side-facing cheek skin is included,
    // but not the back of the head or the ear's rear surface.
    let pattern = (0..6).fold(0.0f32, |mask, k| {
        mask.max(face_patch(
            face,
            Vec2::new(0.074 + 0.006 * (k % 2) as f32, 0.202 - 0.018 * k as f32),
            Vec2::new(0.010, 0.0075),
            -0.22,
        ))
    });
    pattern * pigment_edge(at.z, 0.025, 0.02) * pigment_edge(normal.z, 0.05, 0.20)
}

#[cfg(test)]
#[test]
fn zombie_brow_mark_is_angled_local_and_front_facing() {
    let center = Vec3::new(-0.058, 0.199, 0.085);
    assert_eq!(weathered_brow(center, Vec3::Z), 1.0);
    assert_eq!(weathered_brow(center, Vec3::NEG_Z), 0.0);
    assert_eq!(weathered_brow(center + Vec3::X * 0.116, Vec3::Z), 0.0);
    assert!(
        weathered_brow(center + Vec3::new(0.010, 0.020, 0.0), Vec3::Z)
            > weathered_brow(center + Vec3::new(-0.010, 0.020, 0.0), Vec3::Z)
    );
    assert!((0.1..0.9).contains(&weathered_brow(center + Vec3::X * 0.014, Vec3::Z)));
}

#[cfg(test)]
#[test]
fn facial_pigment_marks_follow_the_front_surface_without_back_bleed() {
    for side in [-1.0f32, 1.0] {
        let cheek = Vec3::new(side * 0.060, 0.125, 0.085);
        let temple = Vec3::new(side * 0.074, 0.202, 0.055);
        assert_eq!(leprechaun_blush(cheek, Vec3::Z), 1.0);
        assert_eq!(leprechaun_blush(cheek, -Vec3::Z), 0.0);
        assert!((0.1..0.9).contains(&leprechaun_blush(cheek + Vec3::X * side * 0.021, Vec3::Z,)));
        assert_eq!(leprechaun_blush(Vec3::new(0.0, 0.125, 0.085), Vec3::Z), 0.0);
        assert!(medusa_scale_markings(temple, Vec3::Z) > 0.9);
        assert_eq!(medusa_scale_markings(temple.with_z(-0.055), -Vec3::Z), 0.0);
        assert_eq!(
            medusa_scale_markings(Vec3::new(0.0, 0.202, 0.085), Vec3::Z),
            0.0
        );
    }
}

/// Pigment and expression belong to the wearer. Changing armor or livery
/// leaves the eye opening, lip line and brow fit unchanged.
#[derive(Clone, Copy)]
struct Portrait {
    lip: Vec3,
    shadow: Vec3,
    smile: f32,
    arch: f32,
}

fn portrait(l: &Look) -> Option<Portrait> {
    if !l.v.woman {
        return None;
    }
    use CreatureModel::*;
    let (lip, shadow, smile, arch) = match l.model {
        Vampire => (
            Vec3::new(0.41, 0.033, 0.095),
            Vec3::new(0.20, 0.105, 0.22),
            0.004,
            0.006,
        ),
        Giant => (
            Vec3::new(0.56, 0.107, 0.093),
            Vec3::new(0.31, 0.103, 0.051),
            0.003,
            0.004,
        ),
        Fairy => (
            Vec3::new(0.81, 0.19, 0.174),
            Vec3::new(0.24, 0.31, 0.096),
            0.006,
            0.003,
        ),
        DarkElf => (
            Vec3::new(0.34, 0.067, 0.109),
            Vec3::new(0.145, 0.077, 0.12),
            -0.001,
            0.008,
        ),
        Drider => (
            Vec3::new(0.46, 0.059, 0.084),
            Vec3::new(0.25, 0.063, 0.055),
            0.002,
            0.006,
        ),
        DarkAngel => (
            Vec3::new(0.30, 0.038, 0.124),
            Vec3::new(0.107, 0.038, 0.14),
            0.,
            0.007,
        ),
        HornedReaper => (
            Vec3::new(0.26, 0.019, 0.035),
            Vec3::new(0.16, 0.012, 0.016),
            0.001,
            0.009,
        ),
        _ => return None,
    };
    Some(Portrait {
        lip,
        shadow,
        smile,
        arch,
    })
}

pub(super) fn human_face(p: &mut Parts, l: &Look, nose: bool) {
    let fem = l.v.woman;
    let face = l.skin;
    let gaunt = matches!(
        l.style,
        Style::Zombie | Style::Vampire | Style::Phantom | Style::Wraith
    );
    let shape = face_shape(l, nose);
    let head = &shape.form;
    let face_plane = shape.face_plane();
    let (mouth_width, smile, smirk, front_bound) =
        (shape.mouth_width, shape.smile, shape.smirk, shape.front_bound);
    let mouth_height = |x: f32| {
        let span = (x.abs() / mouth_width).min(1.0);
        0.091 + (0.001 + smile) * span.powi(2) + smirk * (x / mouth_width).clamp(0.0, 1.0)
    };
    // Women's lips are full and rose-coloured, their cheeks warmly flushed;
    // the undead keep a cold, dark mouth either way.
    let paint = portrait(l);
    let lips = if let Some(paint) = paint {
        paint.lip.lerp(face, 0.12)
    } else if gaunt {
        (face * 0.6).lerp(Vec3::new(0.42, 0.18, 0.3), if fem { 0.3 } else { 0.12 })
    } else if fem {
        (face * 0.78).lerp(Vec3::new(0.78, 0.3, 0.36), 0.5)
    } else {
        (face * 0.8).lerp(Vec3::new(0.72, 0.36, 0.36), 0.15)
    };
    let flush = if gaunt {
        face * 0.96
    } else {
        face.lerp(Vec3::new(0.88, 0.45, 0.44), if fem { 0.2 } else { 0.05 })
    };
    // Keep the sculpt and lids on the same skin finish. The eye pigments
    // and hair stay in their own mesh, including during distance reduction.
    head.mesh(
        &mut p.skin,
        Vec3::new(-0.125, 0.0, -0.13)
            .min(EarAnatomy::default().center(-1.0) - EarAnatomy::default().radii),
        Vec3::new(0.125, 0.3, front_bound)
            .max(EarAnatomy::default().center(1.0) + EarAnatomy::default().radii),
        0.0055,
        &|at, normal| {
            let mouth_y = mouth_height(at.x);
            let front = ((at.z - 0.075) / 0.015).clamp(0.0, 1.0);
            let lip =
                (1.2 - (at.x / (mouth_width + 0.002)).powi(2) - ((at.y - mouth_y) / 0.016).powi(2))
                    .clamp(0.0, 1.0)
                    * front;
            // Lip pigment belongs to the mouth support, not a feature
            // occluding it in a front projection.
            let lip = if lip > 0.0 && shape.attachment_plane.is_some() {
                lip * (1.0 - super::surface::pigment_edge(face_plane.distance(at), 0.006, 0.004))
            } else {
                lip
            };
            let cheek = (1.0 - Vec2::new(at.x.abs() - 0.055, at.y - 0.122).length() / 0.03)
                .clamp(0.0, 1.0)
                * f32::from(u8::from(at.z > 0.05));
            let mottle = 1.0
                + 0.008
                    * ((at.x * 173.0).sin() * (at.y * 151.0).cos()
                        + (at.z * 197.0 + at.x * 61.0).sin() * 0.5);
            let warm = ((1.0 - Vec2::new(at.x, at.y - 0.13).length() / 0.02).clamp(0.0, 1.0)
                * f32::from(u8::from(at.z > 0.1)))
            .max(
                (1.0 - (at.x.abs() - EarAnatomy::default().center.x).abs()
                    / (EarAnatomy::default().radii.x + 0.001))
                    .clamp(0.0, 1.0)
                    * f32::from(u8::from(
                        (at.y - EarAnatomy::default().center.y).abs()
                            < EarAnatomy::default().radii.y,
                    ))
                    * 0.6,
            );
            let skin = face.lerp(flush, cheek.max(warm * 0.6));
            let base = if let Some(paint) = paint {
                // Follow the outer eye corner up toward the temple and fade
                // into the cheek before the ear. Keep the far side unpainted.
                let x = at.x.abs() - 0.048;
                let y = at.y - 0.169 - 0.27 * x;
                let shade = (1. - (x / 0.039).powi(2) - (y / 0.021).powi(2)).clamp(0., 1.) * front;
                let base = skin.lerp(paint.shadow, shade * 0.68);
                let lower = ((mouth_y - at.y) / 0.007).clamp(0., 1.);
                let tint = lips * (0.85 + 0.29 * lower);
                base.lerp(tint, (1.6 * lip).min(1.))
            } else {
                skin.lerp(lips, lip)
            };
            let base = match l.style {
                Style::Zombie => base.lerp(
                    Vec3::new(0.32, 0.15, 0.12),
                    weathered_brow(at, normal) * 0.78,
                ),
                Style::Leprechaun => base.lerp(
                    face.lerp(Vec3::new(0.85, 0.42, 0.38), 0.58),
                    leprechaun_blush(at, normal),
                ),
                Style::Medusa => base.lerp(
                    face * Vec3::new(0.70, 0.79, 0.65),
                    medusa_scale_markings(at, normal) * 0.86,
                ),
                Style::Troll => base.lerp(
                    face.lerp(Vec3::new(0.82, 0.36, 0.28), 0.74),
                    troll_nose_pigment(at),
                ),
                _ => base,
            };
            base * mottle
        },
    );
    if l.style.trailing_ghost() && !fem {
        // Subtle age lines on the study's old pilgrim, seated on his face.
        for side in [-1.0, 1.0] {
            let under_eye = [
                Vec2::new(side * 0.037, 0.169),
                Vec2::new(side * 0.052, 0.164),
                Vec2::new(side * 0.069, 0.166),
                Vec2::new(side * 0.079, 0.170),
            ];
            surface_stroke(
                &mut p.skin,
                &under_eye,
                0.0015,
                &|at| torso_surface_frame(face_plane, at, true),
                face * 0.79,
            );
        }
    }
    let slack = l.style == Style::Zombie;
    let mouth_path: [Vec2; 25] = std::array::from_fn(|i| {
        let u = i as f32 / 24.0 * 2.0 - 1.0;
        if slack {
            Vec2::new(0.004 + u * 0.018, 0.089)
        } else {
            let x = u * mouth_width;
            Vec2::new(x, mouth_height(x))
        }
    });
    surface_stroke(
        &mut p.skin,
        &mouth_path,
        if slack {
            0.009
        } else if l.model == CreatureModel::HornedReaper && !fem {
            0.0034
        } else if fem {
            0.00155
        } else {
            0.0014
        },
        &|at| torso_surface_frame(face_plane, at, true),
        if slack { DARK * 2.0 } else { lips * 0.6 },
    );
    if l.style == Style::Vampire || (l.model == CreatureModel::HornedReaper && !fem) {
        fitted_upper_canines(&mut p.matte, face_plane, mouth_width, mouth_height);
    }
    if goblin_face_visible(l) {
        fitted_lower_tusks(
            &mut p.matte,
            face_plane,
            Vec2::new(mouth_width * 0.90, 0.081),
            0.90,
        );
    }
    let iris = [
        Vec3::new(0.36, 0.22, 0.11),
        Vec3::new(0.2, 0.12, 0.07),
        Vec3::new(0.45, 0.4, 0.18),
        Vec3::new(0.25, 0.45, 0.25),
        Vec3::new(0.25, 0.4, 0.62),
    ][((l.v.pattern + l.v.skin) % 5) as usize];
    // Her eyes are a little larger, as on the concept sheets. Eyes that glow
    // keep their lids and lashes, the light held in the iris.
    let eye = FaceEyeLayout::of(l);
    if l.model != CreatureModel::Goblin || !Outfit::worn(l).head.covers_eyes() {
        soft_eyes(
            p,
            eye.center,
            eye.spread,
            eye.size,
            if l.model == CreatureModel::Goblin {
                Vec3::new(0.44, 0.28, 0.08)
            } else {
                iris
            },
            l,
            face_plane,
        );
    }
    if !expression::animated(l) {
        face_brows(p, l, face_plane);
    }
}

pub(super) fn face_brows(p: &mut Parts, l: &Look, head: &crate::sdf::Sculpt) {
    for side in [-1.0f32, 1.0] {
        single_brow(p, l, head, side);
    }
}
pub(super) fn single_brow(p: &mut Parts, l: &Look, head: &crate::sdf::Sculpt, side: f32) {
    let brow = if l.model == CreatureModel::Goblin {
        l.skin * 0.36
    } else {
        hair_color(l) * if portrait(l).is_some() { 0.50 } else { 0.85 }
    };
    let profile = brow_profile(l, side);
    if l.v.woman || l.style == Style::Hobgoblin || l.model == CreatureModel::Goblin {
        fitted_brow(&mut p.matte, head, &profile, brow);
        return;
    }
    let points: Vec<Vec3> = profile.iter().map(|(at, _)| *at).collect();
    let radii: Vec<(f32, f32)> = profile.iter().map(|(_, r)| *r).collect();
    tube(&mut p.matte, &points, &radii, brow);
}

/// A shallow tapered brow band. Fit every edge to the forehead, rather than
/// floating a wider tube above it or burying its sides in a curved temple.
pub(super) fn fitted_brow(
    b: &mut Builder,
    head: &crate::sdf::Sculpt,
    profile: &[(Vec3, (f32, f32))],
    color: Vec3,
) {
    let mut path = Vec::new();
    for pair in profile.windows(2) {
        for row in 0..4 {
            let t = row as f32 / 4.0;
            path.push((
                pair[0].0.truncate().lerp(pair[1].0.truncate(), t),
                Vec2::from(pair[0].1).lerp(Vec2::from(pair[1].1), t),
            ));
        }
    }
    let Some(&(end, radii)) = profile.last() else {
        return;
    };
    path.push((end.truncate(), Vec2::from(radii)));
    let mut grid = Vec::with_capacity(path.len() * 5);
    for (i, &(at, radii)) in path.iter().enumerate() {
        let tangent = (path[(i + 1).min(path.len() - 1)].0 - path[i.saturating_sub(1)].0)
            .normalize_or(Vec2::X);
        let across = Vec2::new(-tangent.y, tangent.x);
        for column in 0..=4 {
            let v = column as f32 * 0.5 - 1.0;
            let (surface, normal) = torso_surface_frame(head, at + across * radii.x * v, true);
            grid.push([
                surface + normal * 0.0014,
                surface + normal * (0.002 + radii.y * (1.0 - v * v)),
            ]);
        }
    }
    for row in 0..path.len() - 1 {
        for column in 0..4 {
            let q = [
                grid[row * 5 + column],
                grid[(row + 1) * 5 + column],
                grid[(row + 1) * 5 + column + 1],
                grid[row * 5 + column + 1],
            ];
            let center = q.iter().flatten().copied().sum::<Vec3>() * 0.125;
            let outward = q
                .iter()
                .map(|pair| pair[1] - pair[0])
                .sum::<Vec3>()
                .normalize_or(Vec3::Z);
            b.quad_out(q.map(|pair| pair[1]), center - outward * 0.01, color);
            b.quad_out(q.map(|pair| pair[0]), center + outward * 0.01, color);
            if column == 0 {
                b.quad_out([q[0][0], q[1][0], q[1][1], q[0][1]], center, color);
            }
            if column == 3 {
                b.quad_out([q[3][0], q[2][0], q[2][1], q[3][1]], center, color);
            }
            if row == 0 {
                b.quad_out([q[0][0], q[3][0], q[3][1], q[0][1]], center, color);
            }
            if row + 2 == path.len() {
                b.quad_out([q[1][0], q[2][0], q[2][1], q[1][1]], center, color);
            }
        }
    }
}

/// One eyebrow on `side`: points along it from the inner end to the outer
/// and its half-width and half-thickness at each. Adult female brows have a
/// substantial inner third, a controlled arch and a fine outer taper. Species
/// expressions lower the inner end; actual forehead fitting supplies depth.
pub(in crate::creatures) fn brow_profile(l: &Look, side: f32) -> Vec<(Vec3, (f32, f32))> {
    let fem = l.v.woman;
    if l.model == CreatureModel::Goblin {
        let (width, height) = if fem { (0.0055, 0.003) } else { (0.0075, 0.004) };
        return vec![
            (Vec3::new(side * 0.020, 0.185, 0.10), (width * 0.72, height)),
            (Vec3::new(side * 0.043, 0.196, 0.095), (width, height)),
            (Vec3::new(side * 0.073, 0.187, 0.083), (width * 0.25, height * 0.5)),
        ];
    }
    let scowl = match l.style {
        Style::Hobgoblin | Style::Sentinel | Style::Orc | Style::Troll => 0.009,
        Style::Vampire | Style::Medusa | Style::Wraith => 0.005,
        Style::Zombie => -0.004,
        _ => -0.002,
    } * if fem { 0.6 } else { 1.0 };
    if fem {
        const INNER: Vec2 = Vec2::new(0.017, 0.192);
        const PEAK: Vec2 = Vec2::new(0.051, 0.197);
        const OUTER: Vec2 = Vec2::new(0.068, 0.191);
        // Portrait lift both lowers the inner end and raises the peak.
        // Budget their combined rise against the authored brow span, so
        // a stronger expression does not turn into a sharply pointed arch.
        const INNER_SHARE: f32 = 0.78;
        const PEAK_SHARE: f32 = 0.47;
        const MAX_ARCH_SLOPE: f32 = 0.215;
        let rise = PEAK.y - INNER.y + scowl;
        let remaining_rise = ((OUTER.x - INNER.x) * MAX_ARCH_SLOPE - rise).max(0.0);
        let lift = portrait(l).map_or(0., |paint| paint.arch)
            .min(remaining_rise / (INNER_SHARE + PEAK_SHARE));
        let scowl = scowl + lift * INNER_SHARE;
        let (w, h) = (0.0048, 0.0025);
        vec![
            (
                Vec3::new(side * INNER.x, INNER.y - scowl, 0.101),
                (w * 0.65, h * 0.65),
            ),
            (Vec3::new(side * 0.033, 0.196 - scowl * 0.3, 0.1), (w, h)),
            (
                Vec3::new(side * PEAK.x, PEAK.y + lift * PEAK_SHARE, 0.097),
                (w * 0.85, h * 0.85),
            ),
            (
                Vec3::new(side * OUTER.x, OUTER.y + scowl * 0.2, 0.089),
                (w * 0.25, h * 0.25),
            ),
        ]
    } else {
        let (w, h) = if l.style == Style::Hobgoblin {
            (0.0065, 0.0035)
        } else {
            (0.009, 0.006)
        };
        vec![
            (Vec3::new(side * 0.018, 0.187 - scowl, 0.101), (w, h)),
            (Vec3::new(side * 0.042, 0.197 - scowl * 0.3, 0.099), (w, h)),
            (
                Vec3::new(side * 0.066, 0.189 + scowl * 0.3, 0.09),
                (w * 0.6, h * 0.6),
            ),
        ]
    }
}

/// A small, closed surface accent with a tapered cross-section. Project each
/// edge independently so a mouth stays seated on the actual lip curvature.
/// Explicit geometry resolves the seam without a sub-grid carved cavity.
pub(super) fn surface_stroke(
    b: &mut Builder,
    path: &[Vec2],
    half_width: f32,
    surface: &dyn Fn(Vec2) -> (Vec3, Vec3),
    color: Vec3,
) {
    let _ = fitted_stroke(b, path, half_width, &|at| Some(surface(at)), color, true);
}

/// An opaque, thin graphic on the surface itself rather than a raised closed
/// ornament. Fit the whole path before emitting it; missing support leaves
/// no detached fragment. Both variants use the same edge projection.
pub(super) fn try_surface_mark(
    b: &mut Builder,
    path: &[Vec2],
    half_width: f32,
    surface: &dyn Fn(Vec2) -> Option<(Vec3, Vec3)>,
    color: Vec3,
) -> bool {
    fitted_stroke(b, path, half_width, surface, color, false)
}

fn fitted_stroke(
    b: &mut Builder,
    path: &[Vec2],
    half_width: f32,
    surface: &dyn Fn(Vec2) -> Option<(Vec3, Vec3)>,
    color: Vec3,
    closed: bool,
) -> bool {
    if path.len() < 2 {
        return false;
    }
    // Wide accents, such as a slack open mouth, need samples across the lip
    // bulge as well as along the expression curve. Narrow seams stay one cell.
    let across_steps = if closed {
        ((2.0 * half_width / 0.004).ceil() as usize).clamp(1, 5)
    } else {
        1
    };
    let stride = across_steps + 1;
    let mut grid = Vec::with_capacity(path.len() * stride);
    for (i, &at) in path.iter().enumerate() {
        let tangent =
            (path[(i + 1).min(path.len() - 1)] - path[i.saturating_sub(1)]).normalize_or(Vec2::X);
        let across = Vec2::new(-tangent.y, tangent.x);
        let u = i as f32 / (path.len() - 1) as f32 * 2.0 - 1.0;
        let width = half_width * (1.0 - u * u).max(0.0).sqrt().max(0.08);
        for j in 0..=across_steps {
            let v = j as f32 / across_steps as f32 * 2.0 - 1.0;
            let Some((point, normal)) = surface(at + across * (width * v)) else {
                return false;
            };
            // The small normal clearance covers local chord error on a
            // curved or coarsely sampled underlying surface.
            grid.push([point + normal * 0.0018, point + normal * (0.0018 + 0.0007)]);
        }
    }
    for i in 0..path.len() - 1 {
        for j in 0..across_steps {
            let q = [
                grid[i * stride + j],
                grid[(i + 1) * stride + j],
                grid[(i + 1) * stride + j + 1],
                grid[i * stride + j + 1],
            ];
            let center = q.iter().flatten().copied().sum::<Vec3>() * 0.125;
            let outward = q
                .iter()
                .map(|pair| pair[1] - pair[0])
                .sum::<Vec3>()
                .normalize_or(Vec3::Z);
            // Use the actual surface normal for front/back winding even if
            // the four fitted corners are not perfectly coplanar.
            b.quad_out(q.map(|pair| pair[1]), center - outward * 0.01, color);
            if !closed {
                continue;
            }
            b.quad_out(q.map(|pair| pair[0]), center + outward * 0.01, color);
            if j == 0 {
                b.quad_out([q[0][0], q[1][0], q[1][1], q[0][1]], center, color);
            }
            if j + 1 == across_steps {
                b.quad_out([q[3][0], q[2][0], q[2][1], q[3][1]], center, color);
            }
            if i == 0 {
                b.quad_out([q[0][0], q[3][0], q[3][1], q[0][1]], center, color);
            }
            if i + 2 == path.len() {
                b.quad_out([q[1][0], q[2][0], q[2][1], q[1][1]], center, color);
            }
        }
    }
    true
}

/// The authored globe follows the local socket plane. All visible pigments
/// share its surface and the same piecewise-linear almond boundary.
pub(super) struct EyeSurface<'a> {
    pub(super) head: &'a crate::sdf::Sculpt,
    pub(super) at: Vec3,
    pub(super) slope: Vec2,
    pub(super) size: f32,
    pub(super) side: f32,
    opening: EyeOpening,
}

#[derive(Clone, Copy)]
pub(super) enum EyeOpening {
    Almond,
    Swept,
    Squint,
    Alert,
}

impl EyeOpening {
    pub(super) fn for_look(l: &Look) -> Self {
        if l.model == CreatureModel::Goblin {
            Self::Alert
        } else if portrait(l).is_some() {
            Self::Swept
        } else if l.style == Style::Hobgoblin {
            Self::Squint
        } else {
            Self::Almond
        }
    }

    /// Pigment is part of the authored opening, not a separate approximation
    /// of the lid geometry. The lower lid retains its skin tint.
    pub(super) fn lid_pigment(self, face: Vec3, upper: bool) -> Vec3 {
        if !upper {
            face * 0.98
        } else if matches!(self, Self::Swept) {
            face * 0.56
        } else {
            face.lerp(Vec3::new(0.55, 0.36, 0.42), 0.12)
        }
    }

    fn arch(self) -> Vec2 {
        match self {
            Self::Swept => Vec2::new(-0.375, 0.49),
            Self::Almond => Vec2::new(-0.39, 0.58),
            Self::Squint => Vec2::new(-0.30, 0.43),
            Self::Alert => Vec2::new(-0.45, 0.63),
        }
    }

    fn slant(self) -> f32 {
        match self {
            Self::Swept => 0.28,
            Self::Almond => 0.10,
            Self::Squint => 0.18,
            Self::Alert => 0.16,
        }
    }
}

impl<'a> EyeSurface<'a> {
    pub(super) fn fitted(
        head: &'a crate::sdf::Sculpt,
        at: Vec3,
        size: f32,
        side: f32,
        l: &Look,
    ) -> Self {
        Self::new(head, at, size, side, EyeOpening::for_look(l))
    }

    pub(super) const COLUMNS: usize = 32;

    fn new(
        head: &'a crate::sdf::Sculpt,
        at: Vec3,
        size: f32,
        side: f32,
        opening: EyeOpening,
    ) -> Self {
        let center = torso_surface(head, at.x, at.y, true);
        let e = size * 0.7;
        let depth = |x, y| torso_surface(head, x, y, true).z;
        let slope = Vec2::new(
            (depth(at.x + e, at.y) - depth(at.x - e, at.y)) / (2.0 * e),
            (depth(at.x, at.y + e) - depth(at.x, at.y - e)) / (2.0 * e),
        )
        .clamp(Vec2::splat(-0.7), Vec2::splat(0.7));
        Self {
            head,
            at: center + Vec3::Z * 0.0012,
            slope,
            size,
            side,
            opening,
        }
    }

    pub(super) fn half_width(&self) -> f32 {
        self.size * 1.35
    }

    pub(super) fn opening(&self, x: f32) -> (f32, f32) {
        // Interpolate the actual white-mesh boundary, rather than clipping a
        // disc against a slightly different analytic curve between columns.
        let column = ((x - self.at.x) / self.half_width() + 1.0) * 0.5 * Self::COLUMNS as f32;
        let left = column.floor().clamp(0.0, (Self::COLUMNS - 1) as f32);
        let t = (column - left).clamp(0.0, 1.0);
        let bounds = |column: f32| {
            let u = column / Self::COLUMNS as f32 * 2.0 - 1.0;
            let tilt = self.tilt(u);
            (self.opening.arch() * (1.0 - u * u) + Vec2::splat(tilt)) * self.size
                + Vec2::splat(self.at.y)
        };
        bounds(left).lerp(bounds(left + 1.0), t).into()
    }

    fn tilt(&self, u: f32) -> f32 {
        self.side * u * self.opening.slant()
    }

    pub(super) fn point(&self, xy: Vec2, offset: f32) -> Vec3 {
        let delta = xy - self.at.truncate();
        let u = delta.x / self.half_width();
        let v = (delta.y - self.tilt(u) * self.size) / (self.size * 0.9);
        let globe = self.at.z
            + self.slope.dot(delta)
            + self.size * 0.5 * (1.0 - u * u - v * v).max(0.0).sqrt();
        let skin = torso_surface(self.head, xy.x, xy.y, true).z;
        Vec3::new(xy.x, xy.y, globe.max(skin + 0.0008) + offset)
    }
}

/// Close a sampled surface with a shallow back and side walls. The grid runs
/// along rows, with `columns + 1` points across each row.
pub(super) fn closed_eye_grid(b: &mut Builder, grid: &[[Vec3; 2]], columns: usize, color: Vec3) {
    let stride = columns + 1;
    let rows = grid.len() / stride;
    for row in 0..rows - 1 {
        for column in 0..columns {
            let q = [
                grid[row * stride + column],
                grid[(row + 1) * stride + column],
                grid[(row + 1) * stride + column + 1],
                grid[row * stride + column + 1],
            ];
            let center = q.iter().flatten().copied().sum::<Vec3>() * 0.125;
            b.quad_out(q.map(|p| p[1]), center - Vec3::Z * 0.01, color);
            b.quad_out(q.map(|p| p[0]), center + Vec3::Z * 0.01, color);
            if column == 0 {
                b.quad_out([q[0][0], q[1][0], q[1][1], q[0][1]], center, color);
            }
            if column + 1 == columns {
                b.quad_out([q[3][0], q[2][0], q[2][1], q[3][1]], center, color);
            }
            if row == 0 {
                b.quad_out([q[0][0], q[3][0], q[3][1], q[0][1]], center, color);
            }
            if row + 2 == rows {
                b.quad_out([q[1][0], q[2][0], q[2][1], q[1][1]], center, color);
            }
        }
    }
}

/// Paint a white or elliptical disc on the globe, clipping every layer to the
/// emitted opening. Shared column breaks keep the tessellated edges aligned.
pub(super) fn eye_patch(
    b: &mut Builder,
    eye: &EyeSurface,
    disc: Option<(Vec2, f32)>,
    offset: f32,
    color: Vec3,
) {
    let radius = disc.map_or(eye.half_width(), |(r, _)| r.x);
    let mut xs = vec![-radius, radius];
    for column in 0..=EyeSurface::COLUMNS {
        let x = (column as f32 / EyeSurface::COLUMNS as f32 * 2.0 - 1.0) * eye.half_width();
        if x > -radius && x < radius {
            xs.push(x);
        }
    }
    xs.sort_by(f32::total_cmp);
    xs.dedup_by(|a, b| (*a - *b).abs() < 1e-7);
    let mut grid = Vec::with_capacity(xs.len() * 9);
    for x in xs {
        let (mut low, mut high) = eye.opening(eye.at.x + x);
        if let Some((r, y)) = disc {
            let extent = r.y * (1.0 - (x / r.x).powi(2)).max(0.0).sqrt();
            low = low.max(eye.at.y + y - extent);
            high = high.min(eye.at.y + y + extent);
        }
        for row in 0..=8 {
            let y = low + (high - low) * row as f32 / 8.0;
            let point = eye.point(Vec2::new(eye.at.x + x, y), offset);
            grid.push([point - Vec3::Z * 0.00025, point]);
        }
    }
    closed_eye_grid(b, &grid, 8, color);
}

pub(super) fn eye_lid(b: &mut Builder, eye: &EyeSurface, upper: bool, color: Vec3) {
    let mut grid = Vec::with_capacity((EyeSurface::COLUMNS + 1) * 5);
    for row in 0..=EyeSurface::COLUMNS {
        let u = row as f32 / EyeSurface::COLUMNS as f32 * 2.0 - 1.0;
        let x = eye.at.x + eye.half_width() * u;
        let (low, high) = eye.opening(x);
        let inner = eye.point(Vec2::new(x, if upper { high } else { low }), 0.0002);
        let outer_xy = eye.at.truncate()
            + Vec2::new(
                eye.size * 1.6 * u,
                eye.size
                    * (eye.tilt(u)
                        + if upper { 0.98 } else { -0.9 } * (1.0 - u * u).max(0.0).sqrt()),
            );
        let outer = torso_surface(eye.head, outer_xy.x, outer_xy.y, true) + Vec3::Z * 0.0012;
        // The lower lid is a shallow fold into the cheek, not a rigid rim
        // suspended above it. Retain the shared opening edge, but follow
        // the sculpt as its projection tapers toward the outer attachment.
        let inner_clearance = if upper {
            0.0
        } else {
            inner.z - torso_surface(eye.head, inner.x, inner.y, true).z
        };
        for column in 0..=4 {
            let v = column as f32 / 4.0;
            let point = if upper || column == 0 || column == 4 {
                inner.lerp(outer, v) + Vec3::Z * (0.001 * (v * PI).sin())
            } else {
                let xy = inner.truncate().lerp(outer.truncate(), v);
                let skin = torso_surface(eye.head, xy.x, xy.y, true);
                let clearance = inner_clearance * (1.0 - v).powi(2) + 0.0012 * v;
                Vec3::new(xy.x, xy.y, skin.z + clearance)
            };
            grid.push([point - Vec3::Z * 0.0007, point]);
        }
    }
    closed_eye_grid(b, &grid, 4, color);
}

const IRIS_RIM: Vec3 = Vec3::new(0.20, 0.14, 0.13);

#[derive(Clone, Copy)]
struct EyePigment {
    iris: Vec3,
    sclera: Vec3,
}

fn fitted_eye(
    p: &mut Parts,
    eye: &EyeSurface,
    pigment: EyePigment,
    pupil: Vec2,
    face: Vec3,
    glow: Option<Accent>,
    lashes: bool,
) {
    eye_patch(
        &mut p.matte,
        eye,
        None,
        0.0,
        if glow.is_some() {
            face * 0.3
        } else {
            pigment.sclera
        },
    );
    // A dark rim sets the iris off from the white at any distance.
    eye_patch(
        &mut p.matte,
        eye,
        Some((Vec2::splat(eye.size * 0.80), -eye.size * 0.04)),
        0.00025,
        IRIS_RIM,
    );
    eye_patch(
        if glow.is_some() {
            &mut p.glow
        } else {
            &mut p.matte
        },
        eye,
        Some((Vec2::splat(eye.size * 0.7), -eye.size * 0.04)),
        0.0005,
        if glow.is_some() { Vec3::ONE } else { pigment.iris },
    );
    eye_patch(
        &mut p.matte,
        eye,
        Some((pupil, -eye.size * 0.04)),
        0.001,
        DARK,
    );
    for upper in [true, false] {
        eye_lid(&mut p.skin, eye, upper, eye.opening.lid_pigment(face, upper));
    }
    let mut line = Vec::new();
    let mut radii = Vec::new();
    for k in 0..=EyeSurface::COLUMNS {
        let u = k as f32 / EyeSurface::COLUMNS as f32 * 2.0 - 1.0;
        let x = eye.at.x + eye.half_width() * u;
        line.push(eye.point(Vec2::new(x, eye.opening(x).1), 0.0016));
        let radius = eye.size * (0.04 + 0.085 * (1.0 - u * u)) * if lashes { 1.0 } else { 0.70 };
        radii.push((radius, radius));
    }
    tube(&mut p.matte, &line, &radii, DARK);
    if matches!(eye.opening, EyeOpening::Swept) {
        let x = eye.at.x + eye.side * eye.half_width();
        let y = eye.opening(x).1;
        let wing = [0., 0.25, 0.5, 0.75, 1.].map(|u: f32| {
            Vec2::new(
                x + eye.side * eye.size * 0.74 * u,
                y + eye.size * (0.28 * u + 0.34 * u * u),
            )
        });
        surface_stroke(
            &mut p.matte,
            &wing,
            0.0023,
            &|at| torso_surface_frame(eye.head, at, true),
            DARK,
        );
    }
    if lashes {
        for u in [0.65, 0.88, 1.0] {
            let x = eye.at.x + eye.side * eye.half_width() * u;
            let root = eye.point(Vec2::new(x, eye.opening(x).1), 0.0016);
            p.matte.prism(
                root,
                root + Vec3::new(eye.side * eye.size * 0.22, eye.size * 0.18, 0.0005),
                eye.size * 0.035,
                0.0,
                3,
                DARK,
                0.0,
            );
        }
    }
    let glint_xy = eye.at.truncate() + Vec2::new(-0.18, 0.1) * eye.size;
    p.matte.blob(
        eye.point(glint_xy, 0.0015),
        Vec3::splat(eye.size * 0.12),
        0,
        0.0,
        Vec3::splat(1.6),
    );
}

/// Fitted eyes seat their lids and pigment in the same opening. Other faces
/// keep their established construction; any glow stays restricted to the iris.
pub(super) fn soft_eyes(
    p: &mut Parts,
    center: Vec3,
    spread: f32,
    size: f32,
    iris: Vec3,
    l: &Look,
    head: &crate::sdf::Sculpt,
) {
    let (face, lashes, glow) = (l.skin, l.v.woman, l.eyes);
    if glow.is_some() {
        p.accent = glow;
    }
    for side in [-1.0f32, 1.0] {
        let at = center + Vec3::X * side * spread;
        if lashes || l.style == Style::Hobgoblin || l.model == CreatureModel::Goblin {
            let pupil = if l.style == Style::Medusa {
                Vec2::new(0.26, 0.43)
            } else {
                Vec2::splat(0.3)
            } * size;
            fitted_eye(
                p,
                &EyeSurface::fitted(head, at, size, side, l),
                EyePigment {
                    iris,
                    sclera: if l.model == CreatureModel::Goblin {
                        Vec3::new(0.97, 0.87, 0.54)
                    } else {
                        Vec3::new(0.82, 0.81, 0.76)
                    },
                },
                pupil,
                face,
                glow,
                lashes,
            );
            continue;
        }
        p.matte.blob(
            at,
            Vec3::new(size * 1.35, size * 0.68, size * 0.65),
            0,
            0.0,
            if glow.is_some() {
                face * 0.3
            } else {
                Vec3::new(0.82, 0.81, 0.76)
            },
        );
        let iris_builder = if glow.is_some() {
            &mut p.glow
        } else {
            &mut p.matte
        };
        iris_builder.blob(
            at + Vec3::new(0.0, -size * 0.05, size * 0.5),
            Vec3::new(size * 0.7, size * 0.65, size * 0.3),
            0,
            0.0,
            if glow.is_some() { Vec3::ONE } else { iris },
        );
        p.matte.blob(
            at + Vec3::new(0.0, -size * 0.05, size * 0.68),
            Vec3::new(size * 0.32, size * 0.43, size * 0.18),
            0,
            0.0,
            DARK,
        );
        p.matte.blob(
            at + Vec3::new(size * 0.3, size * 0.3, size * 0.85),
            Vec3::splat(size * 0.12),
            0,
            0.0,
            Vec3::splat(1.6),
        );
        p.skin.blob(
            at + Vec3::new(0.0, size * 0.7, size * 0.1),
            Vec3::new(size * 1.45, size * 0.36, size * 0.7),
            1,
            0.0,
            face * 0.98,
        );
        tube(
            &mut p.matte,
            &[
                at + Vec3::new(-size * 1.35, size * 0.42, size * 0.62),
                at + Vec3::new(0.0, size * 0.66, size * 0.86),
                at + Vec3::new(size * 1.35, size * 0.42, size * 0.62),
            ],
            &[(0.0022, 0.0022), (0.0028, 0.0028), (0.0022, 0.0022)],
            DARK * 2.0,
        );
    }
}

/// A headwear clearance ray can hit the skin, eye pigment or brow.
#[cfg(test)]
pub(super) fn face_support(look: &Look) -> Builder {
    let mut parts = Parts::default();
    human_face(&mut parts, look, true);
    parts.skin.absorb(parts.matte);
    parts.skin
}

#[cfg(test)]
mod hobgoblin_portrait_tests {
    use super::*;

    #[test]
    fn troll_nose_is_a_connected_broad_sculpt_with_local_pigment() {
        for woman in [false, true] {
            for build in 0..3 {
                let look = Look::with_choice(
                    CreatureModel::Troll,
                    31,
                    Some(Variant {
                        woman,
                        build,
                        ..default()
                    }),
                );
                let shape = face_shape(&look, false);
                let (tip, _) = torso_surface_frame(&shape.form, Vec2::new(0.0, 0.13), true);
                let (bridge, _) = torso_surface_frame(&shape.form, Vec2::new(0.0, 0.148), true);
                assert!((0.148..0.166).contains(&tip.z), "tip: {tip:?}");
                assert!(bridge.z > 0.113, "bridge: {bridge:?}");
                assert!(shape.front_bound > tip.z + 0.0055);
                assert!(shape.form.distance(Vec3::new(0.0, 0.143, 0.103)) < 0.0);
                assert!(troll_nose_pigment(tip) > 0.9);
                assert_eq!(troll_nose_pigment(Vec3::new(0.075, 0.13, 0.06)), 0.0);
            }
        }
    }

    #[test]
    fn dungeon_portraits_lift_both_outer_corners_and_keep_the_iris_visible() {
        use CreatureModel::*;
        for model in [
            Giant,
            Fairy,
            Drider,
            DarkAngel,
            DarkElf,
            HornedReaper,
            Vampire,
        ] {
            let l = Look::preview_adjusted(model, 7, |v| v.woman = true);
            assert!(portrait(&l).is_some());
            assert!(portrait(&Look::preview_adjusted(model, 7, |v| v.woman = false)).is_none());
            let head = face_shape(&l, true).form;
            for side in [-1., 1.] {
                let eye = EyeSurface::new(
                    &head,
                    Vec3::new(side * 0.038, 0.16, 0.088),
                    0.0158,
                    side,
                    EyeOpening::Swept,
                );
                let (bottom, top) = eye.opening(eye.at.x);
                assert!(bottom < eye.at.y - 0.3 * eye.size && top > eye.at.y + 0.3 * eye.size);
                let dx = side * eye.half_width();
                assert!(eye.opening(eye.at.x + dx).1 > eye.opening(eye.at.x - dx).1);
            }
        }
    }

    #[test]
    fn hobgoblin_nose_is_part_of_the_face_and_below_the_helm_front() {
        for woman in [false, true] {
            for build in 0..3 {
                let wearer = Look::with_choice(
                    CreatureModel::Hobgoblin,
                    17,
                    Some(Variant {
                        woman,
                        build,
                        ..default()
                    }),
                );
                let head = face_shape(&wearer, false).form;
                for (y, minimum) in [(0.147, 0.112), (0.132, 0.122)] {
                    let (surface, _) = torso_surface_frame(&head, Vec2::new(0.0, y), true);
                    assert!(
                        (minimum..=0.139).contains(&surface.z),
                        "sculpted bridge/tip must project through the face but not beyond the visor: {surface:?}/{woman}/{build}"
                    );
                }
            }
        }
    }
}

#[cfg(test)]
mod fitted_canine_tests {
    use super::*;

    #[test]
    fn goblin_hook_and_tusks_follow_shared_anatomy_and_headwear_coverage() {
        for woman in [false, true] {
            for build in 0..3 {
                let look = Look::with_choice(
                    CreatureModel::Goblin,
                    42,
                    Some(Variant { woman, build, ..default() }),
                );
                let shape = face_shape(&look, true);
                assert!(shape.form.distance(Vec3::new(0., 0.145, 0.117)) < 0.);
                assert!(shape.form.distance(Vec3::new(0., 0.117, 0.174)) < 0.);
                let (tip, _) = torso_surface_frame(&shape.form, Vec2::new(0., 0.106), true);
                assert!((0.205..0.24).contains(&tip.z), "{woman}/{build}: {tip:?}");
                assert!(shape.front_bound > tip.z + 0.0055);
                let actual_mouth = torso_surface(shape.face_plane(), 0., 0.091, true);
                let occluding_nose = torso_surface(&shape.form, 0., 0.091, true);
                assert!(actual_mouth.z < 0.13 && occluding_nose.z > 0.19);
                let mouth_path = [-shape.mouth_width, 0., shape.mouth_width].map(|x| Vec2::new(x, 0.091));
                let mut seam = Builder::default();
                surface_stroke(
                    &mut seam,
                    &mouth_path,
                    0.00155,
                    &|at| torso_surface_frame(shape.face_plane(), at, true),
                    DARK,
                );
                assert!(seam.surface_triangles().flatten().all(|v| v.z < 0.14));
                let mut teeth = Builder::default();
                fitted_lower_tusks(
                    &mut teeth, shape.face_plane(), Vec2::new(shape.mouth_width * 0.90, 0.081), 0.90,
                );
                let samples: Vec<_> = teeth.surface_triangles().flatten().collect();
                for side in [-1., 1.] {
                    let vertices: Vec<_> = samples.iter().copied().filter(|v| v.x * side > 0.).collect();
                    assert!(vertices.iter().any(|v| shape.form.distance(*v) < 0.), "tusk root");
                    assert!(vertices.iter().any(|v| shape.form.distance(*v) > 0.001), "tusk tip");
                }
                for name in ["fedora", "plumed-helmet", "visored-helmet", "helm"] {
                    let mut gear = Equipment::default();
                    gear.select(name).unwrap();
                    let worn = look.clone().equipped(gear);
                    let covered = Outfit::worn(&worn).head.covers_face();
                    let worn_shape = face_shape(&worn, true);
                    let (current, _) = torso_surface_frame(&worn_shape.form, Vec2::new(0., 0.106), true);
                    if covered {
                        assert!(current.z < 0.15 && !goblin_face_visible(&worn),
                            "{name}: extended nose must yield to lower face guard");
                    } else {
                        assert_eq!(current, tip, "{name}: retain actual nose");
                    }
                }
            }
        }
    }

    #[test]
    fn upper_canines_remain_short_and_seated_across_vampire_faces() {
        for woman in [false, true] {
            for build in 0..3 {
                let look = Look::with_choice(
                    CreatureModel::Vampire,
                    42,
                    Some(Variant {
                        woman,
                        build,
                        ..default()
                    }),
                );
                let shape = face_shape(&look, true);
                let mouth = |x: f32| {
                    let span = (x.abs() / shape.mouth_width).min(1.0);
                    0.091
                        + (0.001 + shape.smile) * span.powi(2)
                        + shape.smirk * (x / shape.mouth_width).clamp(0.0, 1.0)
                };
                let mut teeth = Builder::default();
                fitted_upper_canines(&mut teeth, &shape.form, shape.mouth_width, mouth);
                let tris: Vec<_> = teeth.surface_triangles().collect();
                assert!((20..=500).contains(&tris.len()));
                for side in [-1.0_f32, 1.0] {
                    let vertices: Vec<_> = tris
                        .iter()
                        .flatten()
                        .copied()
                        .filter(|v| v.x * side > 0.0)
                        .collect();
                    assert!(!vertices.is_empty());
                    let min = vertices
                        .iter()
                        .fold(Vec3::splat(f32::INFINITY), |a, p| a.min(*p));
                    let max = vertices
                        .iter()
                        .fold(Vec3::splat(f32::NEG_INFINITY), |a, p| a.max(*p));
                    assert!(
                        (0.017..0.028).contains(&(max.y - min.y)),
                        "{woman}/{build}: canine height {}",
                        max.y - min.y
                    );
                    assert!(
                        vertices.iter().any(|v| shape.form.distance(*v) < 0.0),
                        "root not seated"
                    );
                    assert!(
                        vertices.iter().any(|v| shape.form.distance(*v) > 0.001),
                        "fang wholly hidden"
                    );
                    assert!(
                        vertices.iter().all(|v| shape.form.distance(*v) < 0.010),
                        "floating tooth"
                    );
                }
            }
        }
    }
}

#[test]
fn dungeon_reaper_fangs_stay_at_the_corners_of_the_closed_mouth() {
    for build in 0..3 {
        let l = Look::preview_adjusted(CreatureModel::HornedReaper, 7, |v| {
            v.woman = false;
            v.build = build;
        });
        let face = face_shape(&l, true);
        assert!(face.smile < 0. && face.mouth_width < 0.05);
        let mut p = Parts::default();
        human_face(&mut p, &l, true);
        let teeth: Vec<_> = p
            .matte
            .surface_triangles()
            .flatten()
            .filter(|v| v.z > 0.08 && v.y > 0.058 && v.y < 0.098)
            .collect();
        for side in [-1., 1.] {
            assert!(teeth
                .iter()
                .any(|v| v.x * side > 0.02 && v.x * side < 0.033));
        }
        assert!(teeth.iter().all(|v| v.x.abs() > 0.013));
    }
}
