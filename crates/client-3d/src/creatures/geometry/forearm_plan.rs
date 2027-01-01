//! The native biped lower-arm recipe, selected before any support geometry.
//! This is a bounded composition plan, not a general occlusion solver. Open
//! sleeves, scallops and translucent drapes retain all their existing pieces.
use super::*;
use crate::creatures::outfit::{
    outerwear::OuterwearAppearance, ForearmBindings, LeatherBindingCut,
};

#[derive(Clone, Copy, Debug, PartialEq)]
enum Surface {
    Stone(Vec3, StoneFinish),
    Bare(Vec3),
    Bone(Vec3),
    Sleeve(Vec3),
    Metal(Vec3),
    NoOrganicBase,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum BellMaterial {
    Matte,
    Metal,
    Sheer,
}

/// Each fitted variant names its support rather than inferring it from color.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Cuff {
    AuthoredBell {
        color: Vec3,
        trim: Vec3,
        scale: f32,
        material: BellMaterial,
    },
    EasedSleeve(Vec3),
    FittedBindings(ForearmBindings),
    RetainedMetal(Vec3),
    FittedMetal {
        color: Vec3,
        finish: Option<tor_protocol::livery::Metal>,
    },
}

/// Support is a fitting dependency, not a claim that the bracelet is visible.
#[derive(Clone, Copy, Debug, PartialEq)]
enum BraceletSupport {
    Forearm,
    ForearmAndCuff,
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct Bracelet {
    color: Vec3,
    support: BraceletSupport,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Plan {
    surface: Surface,
    cuff: Option<Cuff>,
    bracelet: Option<Bracelet>,
    fur: Option<Vec3>,
    outer_sleeve: Option<OuterwearAppearance>,
    glove: Option<equipment_gloves::GloveAppearance>,
    glove_finish: Option<tor_protocol::livery::Livery>,
    back_finish: Option<tor_protocol::livery::Livery>,
}

/// Material for a resolved arm region on a body whose anatomy is not the
/// ordinary humanoid sculpt. Outer sleeves are separate fitted garments.
#[derive(Clone, Copy)]
pub(super) enum ArmMaterial {
    Skin(Vec3),
    Cloth(Vec3),
    Metal(Vec3, Option<tor_protocol::livery::Metal>),
}

impl ArmMaterial {
    pub(super) fn resolve(look: &Look, outfit: &Outfit, forearm: bool) -> Self {
        if outfit.arms == Arms::Plate {
            let finish = armor_parts::limb_finish(look).metal;
            return Self::Metal(finish.map_or(STEEL, insignia::metal), finish);
        }
        let bare = if forearm {
            outfit.arms.forearm_bare()
        } else {
            outfit.arms.bare()
        };
        if bare {
            Self::Skin(look.skin)
        } else {
            Self::Cloth(if forearm {
                outfit.forearm(look.skin)
            } else {
                outfit.sleeve(look.skin)
            })
        }
    }

    pub(super) fn surface(self, p: &mut Parts) -> (&mut Builder, Vec3) {
        match self {
            Self::Skin(color) => (&mut p.skin, color),
            Self::Cloth(color) => (&mut p.matte, color),
            Self::Metal(color, finish) => (insignia::plate(p, finish), color),
        }
    }
}

impl Plan {
    /// Both forearm occurrences use this recipe in their own existing frame.
    /// No body shape, mesh, ray query or mutable construction state is needed.
    pub fn resolve(look: &Look, outfit: &Outfit) -> Self {
        if look.style == Style::Guardian {
            return Self {
                surface: Surface::Stone(look.skin, StoneFinish::for_model(look.model)),
                cuff: None,
                bracelet: None,
                fur: None,
                outer_sleeve: None,
                glove: None,
                glove_finish: None,
                back_finish: None,
            };
        }
        let metal = outfit.arms == Arms::Plate;
        let furry = look.style == Style::Yeti;
        let styled = match outfit.arms {
            Arms::Styled(sleeve) => Some(sleeve),
            _ => None,
        };
        let surface = if metal {
            Surface::Metal(
                armor_parts::limb_finish(look)
                    .metal
                    .map_or(STEEL, insignia::metal),
            )
        } else if furry {
            Surface::NoOrganicBase
        } else if outfit.arms.forearm_bare()
        {
            let color = outfit.forearm(look.skin);
            if look.model == CreatureModel::Skeleton {
                Surface::Bone(color)
            } else {
                Surface::Bare(color)
            }
        } else {
            Surface::Sleeve(outfit.forearm(look.skin))
        };
        let mut bracelet_support = BraceletSupport::ForearmAndCuff;
        let cuff = if let Some(s) =
            styled.filter(|s| matches!(s.cut, SleeveCut::Bell | SleeveCut::Gauntlet))
        {
            let color = s.flare.unwrap_or(s.color);
            Some(Cuff::AuthoredBell {
                color,
                trim: color * 0.8,
                scale: 1.15,
                material: if s.cut == SleeveCut::Gauntlet {
                    BellMaterial::Sheer
                } else {
                    BellMaterial::Matte
                },
            })
        } else if let Some(robe) = outfit.robe {
            // A loose equipment robe does not become the seat of jewelry worn
            // on a bare arm. Styled bells, plate and fur keep their old policy.
            if matches!(surface, Surface::Bare(_))
                && look.equipment.outerwear() == Some(OuterwearAppearance::Robe)
            {
                bracelet_support = BraceletSupport::Forearm;
            }
            Some(Cuff::AuthoredBell {
                color: outfit.sleeve(look.skin),
                trim: robe.trim,
                scale: 1.0,
                material: if metal {
                    BellMaterial::Metal
                } else {
                    BellMaterial::Matte
                },
            })
        } else if let Some(bindings) = outfit.details.forearm_bindings.filter(|_| {
            matches!(surface, Surface::Bare(_))
                && look.equipment.hands.is_none()
                && !look
                    .equipment
                    .outerwear()
                    .is_some_and(OuterwearAppearance::has_sleeves)
        }) {
            Some(Cuff::FittedBindings(bindings))
        } else {
            outfit.cuffs.map(|wear| match wear {
                CuffWear::Soft(color) => Cuff::EasedSleeve(color),
                CuffWear::Metal(color) if metal => Cuff::RetainedMetal(color),
                CuffWear::Metal(color) => Cuff::FittedMetal {
                    color,
                    finish: look.livery.and_then(|dye| dye.metal),
                },
            })
        };
        // A foliage cuff has its own fitted wrist seat. Reuse the single
        // bracelet construction instead of stacking a second coincident
        // band; an independent bracelet returns when the cuff is covered.
        let bracelet_color = match cuff {
            Some(Cuff::FittedBindings(ForearmBindings::LeafFan { trim, .. })) => {
                // Seat the fastening on the continuous wrist itself; the
                // roots of the leaves tuck beneath this band. Sampling the
                // raised leaf tips as sleeve support can reject the ring.
                bracelet_support = BraceletSupport::Forearm;
                Some(trim)
            }
            _ => outfit.trimmings.bracelets,
        };
        Self {
            surface,
            cuff,
            bracelet: bracelet_color.map(|color| Bracelet {
                color,
                support: bracelet_support,
            }),
            fur: furry.then_some(look.cloth),
            outer_sleeve: look.equipment.outerwear(),
            glove: look.equipment.hands,
            glove_finish: look.equipment.finishes.hands,
            back_finish: look.equipment.finishes.back,
        }
    }

    /// Elbow wings, foliage fans and seeded fur give each forearm a
    /// different surface, so they must keep independent cache identities.
    pub(super) fn is_sided(self) -> bool {
        matches!(self.surface, Surface::Metal(_))
            || self.fur.is_some()
            || matches!(
                self.cuff,
                Some(Cuff::FittedBindings(ForearmBindings::LeafFan { .. }))
            )
    }

    fn glove_under_cloth_bell(self) -> bool {
        self.glove.is_some()
            && matches!(
                self.surface,
                Surface::Bare(_) | Surface::Bone(_) | Surface::Sleeve(_)
            )
            && matches!(
                self.cuff,
                Some(Cuff::AuthoredBell {
                    material: BellMaterial::Matte,
                    ..
                })
            )
            && self.bracelet.is_none()
            && self.fur.is_none()
            && self.outer_sleeve.is_none()
    }

    /// Reuse the resolved forearm across clothing changes. A cloak can
    /// change where a glove seats under a bell, even without a sleeve.
    /// Preserve that decision before dropping the non-rendering back slot.
    pub(super) fn source(mut self, body: HumanoidBody, part: &str) -> JointSource {
        let under_bell = self.glove_under_cloth_bell();
        if !self
            .outer_sleeve
            .is_some_and(OuterwearAppearance::has_sleeves)
        {
            self.outer_sleeve = None;
            self.back_finish = None;
        }
        let shape = [body.build, body.arm_length, body.profile.muscle].map(f32::to_bits);
        let wrist = self.glove.map(|_| body.hand.to_array().map(f32::to_bits));
        let key = format!("creature/forearm/{shape:x?}/{wrist:x?}/{under_bell}/{self:?}/{part}");
        if self.glove.is_none() && !matches!(self.surface, Surface::Bare(_) | Surface::Bone(_)) {
            JointSource::Frequent(key)
        } else {
            JointSource::Ordinary(key)
        }
    }

    /// Material batching remains downstream of these selected relationships:
    /// bracelet fits the selected support; outer sleeve fits retained pieces
    /// plus fur. An ordinary opaque bell covers a forearm-fitted glove cuff;
    /// other layer combinations retain complete-arm glove support. A valid
    /// bracelet may remain hidden. Fit rejection is not a visibility decision.
    pub fn emit(self, p: &mut Parts, body: HumanoidBody, side: f32) {
        let b = body.build;
        let length = body.arm_length;
        let glove_under_cloth_bell = self.glove_under_cloth_bell();
        match self.surface {
            Surface::Stone(skin, finish) => {
                finish.emit(
                    p,
                    Vec3::Y * -0.15,
                    Vec3::new(0.075, 0.15, 0.075),
                    skin * 0.9,
                    9,
                );
                finish.emit(
                    p,
                    Vec3::Y * -0.34,
                    Vec3::new(0.105, 0.085, 0.105),
                    skin,
                    10,
                );
                return;
            }
            Surface::Metal(color) => {
                p.metal.blob(
                    Vec3::new(0.0, 0.0, -0.01),
                    Vec3::new(0.07, 0.065, 0.07),
                    2,
                    0.0,
                    color * 1.05,
                );
                p.metal.blob(
                    Vec3::new(side * 0.055, 0.0, -0.01),
                    Vec3::new(0.012, 0.05, 0.045),
                    2,
                    0.0,
                    color,
                );
                p.metal
                    .blob(Vec3::ZERO, Vec3::splat(0.058 * b), 2, 0.0, color);
                metal_forearm(&mut p.metal, b, length, body.profile.muscle, color);
            }
            Surface::Bone(color) => {
                dungeon_parts::bone(p, body.hand, 0.017, true, color);
            }
            Surface::Bare(color) => {
                organic_forearm(&mut p.matte, b, length, body.profile.muscle, true, color)
            }
            Surface::Sleeve(color) => {
                organic_forearm(&mut p.matte, b, length, body.profile.muscle, false, color)
            }
            Surface::NoOrganicBase => {}
        }
        let mut bracelet = self.bracelet.and_then(|request| {
            (request.support == BraceletSupport::Forearm)
                .then(|| accessory_parts::resolve_bracelet(p, request.color, b, length))
                .flatten()
        });
        // A cloth bell is the outer layer, not a shape the glove must copy.
        // Excluded jewelry/fur/wrappers keep their existing fit dependencies.
        if let Some(glove) = self.glove.filter(|_| glove_under_cloth_bell) {
            equipment_gloves::emit_cuff(p, (glove, self.glove_finish), body.hand, b, length);
        }
        match self.cuff {
            Some(Cuff::AuthoredBell {
                color,
                trim,
                scale,
                material,
            }) => {
                let m = match material {
                    BellMaterial::Matte => &mut p.matte,
                    BellMaterial::Metal => &mut p.metal,
                    BellMaterial::Sheer => &mut p.sheer,
                };
                biped_cuff(m, b * scale, length, body.profile.muscle, true, color, trim);
            }
            Some(Cuff::EasedSleeve(color)) => biped_cuff(
                &mut p.matte,
                b,
                length,
                body.profile.muscle,
                false,
                color,
                color * 0.86,
            ),
            Some(Cuff::FittedBindings(bindings)) => match bindings {
                ForearmBindings::Leather {
                    cut: LeatherBindingCut::ThreeBands,
                    leather,
                    metal,
                } => {
                    fitted_leather_bands(p, body, leather, metal);
                }
                ForearmBindings::Leather {
                    cut: LeatherBindingCut::StuddedBracer,
                    leather,
                    metal,
                } => {
                    fitted_studded_bracer(p, body, leather, metal);
                }
                ForearmBindings::Leather {
                    cut: LeatherBindingCut::SpikedBracer,
                    leather,
                    metal,
                } => {
                    spiked_bracer(p, body.hand, b, leather, metal);
                }
                ForearmBindings::LeafFan { leaf, trim } => {
                    foliage_parts::forearm_fan(p, side, b, length, leaf, trim);
                }
            },
            Some(Cuff::RetainedMetal(color)) => metal_forearm_cuff(&mut p.metal, b, length, color),
            Some(Cuff::FittedMetal { color, finish }) => {
                if let Some(shell) = fitted_forearm_cuff(&p.matte, b, length, color) {
                    insignia::plate(p, finish).absorb_fitted(shell, |at| at);
                }
            }
            None => {}
        }
        if let Some(request) = self.bracelet {
            if request.support == BraceletSupport::ForearmAndCuff {
                bracelet = accessory_parts::resolve_bracelet(p, request.color, b, length);
            }
            if let Some(ring) = bracelet {
                accessory_parts::emit_bracelet(p, ring, request.color);
            }
        }
        if let Some(color) = self.fur {
            fur_parts::Coat::hanging_limb(
                body.hand.length(),
                Vec2::splat(0.085 * b),
                0.095 * length,
                color,
                43 + side as u64,
            )
            .emit(p);
        }
        if let Some(outerwear) = self.outer_sleeve {
            equipment_outerwear::emit_robe_sleeve_dyed(
                p,
                outerwear,
                0.26 * length,
                b,
                false,
                self.back_finish,
            );
        }
        if let Some(glove) = self.glove.filter(|_| !glove_under_cloth_bell) {
            equipment_gloves::emit_cuff(p, (glove, self.glove_finish), body.hand, b, length);
        }
    }
}

/// Fit all three independently to the same emitted forearm surface. No
/// runtime contact work and no solid disk through the wrist.
fn fitted_leather_bands(p: &mut Parts, body: HumanoidBody, leather: Vec3, metal: Vec3) {
    let mut bands = Vec::with_capacity(3);
    for i in 0..3 {
        let center = -(0.169 + 0.036 * i as f32) * body.arm_length;
        let half = 0.012 * body.arm_length;
        let profile = radial_parts::LimbShellProfile {
            heights: Vec2::new(center + half, center - half),
            clearance: 0.0012 * body.build,
            thickness: 0.0032 * body.build,
            rows: 3,
            sides: 16,
        };
        let shell = profile.resolve(
            &|height, angle| {
                let origin = Vec3::Y * height;
                let out = Vec3::new(angle.sin(), 0., angle.cos());
                p.matte
                    .outer_surface(origin, out)
                    .map(|point| (point - origin).length())
            },
            leather,
            leather * 0.85,
            true,
        );
        if let Some(shell) = shell {
            bands.push((center, shell));
        }
    }
    for (center, band) in bands {
        if let Some(front) = band.outer_surface(Vec3::Y * center, Vec3::Z) {
            let radius = 0.0045 * body.build;
            p.gold.blob(
                front + Vec3::Z * radius * 0.35,
                Vec3::splat(radius),
                3,
                0.,
                metal,
            );
        }
        p.matte.absorb_fitted(band, |at| at);
    }
}

/// A detached spiked bracer has its own outfit slot. The wrist-to-elbow
/// frame is shared by nonvertical arms and ordinary humanoids; fit against
/// the retained forearm rather than using a species-specific radius.
pub(super) fn spiked_bracer(
    p: &mut Parts,
    wrist: Vec3,
    build: f32,
    leather: Vec3,
    metal: Vec3,
) {
    let Some(axis) = (-wrist).try_normalize() else {
        return;
    };
    let frame = Quat::from_rotation_arc(Vec3::Y, axis);
    p.set_transform(Affine3A::from_rotation_translation(frame, wrist));
    let length = wrist.length();
    let profile = radial_parts::LimbShellProfile {
        heights: Vec2::new(length * 0.08, length * 0.55),
        clearance: 0.002 * build,
        thickness: 0.006 * build,
        rows: 4,
        sides: 14,
    };
    let shell = profile.resolve(
        &|height, angle| {
            let out = Vec3::new(angle.sin(), 0., angle.cos());
            radial_parts::outermost_layer_radius(
                &[&p.skin, &p.matte, &p.metal, &p.satin],
                Vec3::Y * height,
                out,
            )
        },
        leather,
        metal * 0.76,
        true,
    );
    if let Some(shell) = shell {
        let origin = Vec3::Y * (length * 0.31);
        for direction in [Vec3::X, Vec3::NEG_X, Vec3::Z] {
            if let Some(at) = shell.outer_surface(origin, direction) {
                p.gold.prism(
                    at - direction * (0.004 * build),
                    at + direction * (0.037 * build),
                    0.017 * build,
                    0.001 * build,
                    6,
                    metal,
                    0.0,
                );
            }
        }
        p.matte.absorb_fitted(shell, |at| at);
    }
    p.set_transform(Affine3A::IDENTITY);
}

/// The continuous leather vambrace is its own support for the crossed
/// bindings and end studs. Fit all layers in the same forearm frame.
fn fitted_studded_bracer(p: &mut Parts, body: HumanoidBody, leather: Vec3, metal: Vec3) {
    let radius = |surface: &Builder, height, angle: f32| {
        let origin = Vec3::Y * height;
        let direction = Vec3::new(angle.sin(), 0., angle.cos());
        surface
            .outer_surface(origin, direction)
            .map(|point| (point - origin).length())
    };
    let length = body.arm_length;
    let build = body.build;
    let shell = radial_parts::LimbShellProfile {
        heights: Vec2::new(-0.048, -0.252) * length,
        clearance: 0.0015 * build,
        thickness: 0.006 * build,
        rows: 5,
        sides: 14,
    };
    let Some(mut bracer) = shell.resolve(
        &|height, angle| radius(&p.matte, height, angle),
        leather,
        leather * 0.85,
        true,
    ) else {
        return;
    };
    // Both diagonal bands fit the leather sleeve. The second fits over the
    // first at the crossings; neither depends on an independently placed solid.
    for (center, slope, studs) in [
        (0.065, 0., true),
        (0.148, 0.026, false),
        (0.148, -0.026, false),
        (0.235, 0., true),
    ] {
        let profile = radial_parts::LimbShellProfile {
            heights: Vec2::new(-center + 0.012, -center - 0.012) * length,
            clearance: 0.0008 * build,
            thickness: 0.004 * build,
            rows: 2,
            sides: 14,
        };
        let Some(band) = profile.resolve_sloped(
            &|height, angle| radius(&bracer, height, angle),
            leather * 1.56,
            leather * 1.32,
            true,
            slope * length,
        ) else {
            continue;
        };
        if studs {
            let origin = Vec3::Y * (-center * length);
            for i in 0..8 {
                let angle = i as f32 * TAU / 8.;
                let direction = Vec3::new(angle.sin(), 0., angle.cos());
                if let Some(at) = band.outer_surface(origin, direction) {
                    let stud = 0.006 * build;
                    p.gold.blob(
                        at + direction * stud * 0.35,
                        Vec3::splat(stud),
                        2,
                        0.,
                        metal,
                    );
                }
            }
        }
        bracer.absorb_fitted(band, |at| at);
    }
    p.matte.absorb_fitted(bracer, |at| at);
}

#[cfg(test)]
#[path = "forearm_plan_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "bracelet_support_tests.rs"]
mod bracelet_support_tests;
