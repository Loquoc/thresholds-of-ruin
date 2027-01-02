use super::{surface::pigment_edge, *};

/// The actual rider support, shared by sculpt emission and fitted attachments.
fn centaur_torso_support(l: &Look) -> crate::sdf::Sculpt {
    let core = super::anatomy::TorsoCoreProfile::centaur(l);
    let bust = super::anatomy::centaur_bust(l);
    // Sculpted, as the people's torsos are: the waist rising out
    // of the withers into ribs, chest and rounded shoulders.
    use crate::sdf::{Sculpt, Shape::*};
    let mut body = Sculpt::default();
    body.add(
        // The lower human root sits inside the withers instead
        // of hanging out over the horse's breast below the belt.
        Ellipsoid(Vec3::new(0.0, -0.1, -0.055), Vec3::new(0.15, 0.15, 0.12)),
        0.0,
    )
    .add(Ellipsoid(core.waist.0, core.waist.1), 0.06)
    .add(Ellipsoid(core.chest.ribs.0, core.chest.ribs.1), 0.06)
    .add(Ellipsoid(core.chest.upper.0, core.chest.upper.1), 0.14)
    .add(
        Capsule(
            Vec3::new(0.0, 0.5, -0.005),
            Vec3::new(0.0, 0.6, -0.005),
            0.065,
            0.055,
        ),
        0.04,
    );
    // Deltoids belong to the animated arms; the rib/clavicle
    // support stays on the torso without retaining lateral caps.
    if let Some(bust) = bust {
        bust_supports(&mut body, &bust, 0.0);
    } else {
        // The male rider has the same broad continuous chest
        // plane as the bipeds, with no paired forward cups.
        body.add(
            Ellipsoid(Vec3::new(0.0, 0.38, 0.015), Vec3::new(0.185, 0.1, 0.1)),
            0.04,
        )
        .add(
            Ellipsoid(Vec3::new(0.0, 0.17, 0.075), Vec3::new(0.07, 0.09, 0.04)),
            0.04,
        );
    }
    body
}

/// One authored boundary owns both the painted wrap and its sewn edges.
/// Fit is independent of this rider-specific sweetheart style.
#[derive(Clone, Copy)]
struct CentaurChestWrap {
    low: f32,
    high: f32,
    dip: f32,
    apex_x: f32,
}

impl CentaurChestWrap {
    fn new(bust: Bust) -> Self {
        let apex = bust.apex(1.0);
        Self {
            low: bust.fold - 0.05,
            high: apex.y + bust.radii.y * 0.62,
            dip: apex.y - 0.005,
            apex_x: apex.x,
        }
    }

    fn edges(self, x: f32) -> (f32, f32) {
        let t = (x.abs() / self.apex_x).min(1.6);
        let high = if t < 1.0 {
            self.dip + (self.high - self.dip) * (1.0 - (1.0 - t).powi(2))
        } else {
            self.high - (t - 1.0) * 0.06
        };
        (self.low, high)
    }

    fn coverage(self, at: Vec3) -> f32 {
        let (low, high) = self.edges(at.x);
        // Blend the sewn front and straight rear edges over the flank.
        // Feather the pigment at the torso sampling scale; the trim keeps
        // its existing fitted surface and the wrap needs no extra geometry.
        let front = pigment_edge(at.z, 0.0, 0.08);
        let top = 0.41 + (high - 0.41) * front;
        pigment_edge(at.y, low, 0.0085) * (1.0 - pigment_edge(at.y, top, 0.0085))
    }

    #[cfg(test)]
    fn covers(self, at: Vec3) -> bool {
        self.coverage(at) > 0.5
    }

    fn trim(self, support: &crate::sdf::Sculpt, top: bool) -> FittedStrap {
        BoundaryTrimProfile {
            half_width: 0.012,
            support_fraction: 0.94,
            terminal_width_fraction: 0.2,
            taper_start: 0.75,
        }
        .fit(
            support,
            &|x| {
                let (low, high) = self.edges(x);
                if top {
                    high
                } else {
                    low
                }
            },
            true,
            // Reserve the ribbon's full thickness plus a small seam allowance.
            0.011,
        )
    }

    #[cfg(test)]
    fn emit_trim(self, b: &mut Builder, support: &crate::sdf::Sculpt) {
        self.emit_binding(b, support, GILT);
    }

    fn emit_binding(self, b: &mut Builder, support: &crate::sdf::Sculpt, color: Vec3) {
        for top in [true, false] {
            self.trim(support, top).emit(b, color, true);
        }
    }
}

#[cfg(test)]
#[path = "chest_wrap_tests.rs"]
mod chest_wrap_tests;

#[cfg(test)]
fn centaur_waist_belt(b: &mut Builder, support: &crate::sdf::Sculpt) {
    centaur_waist_belt_profile().emit(b, support, LEATHER * 0.72);
}

const CENTAUR_BELT_HEIGHTS: Vec2 = Vec2::new(0.015, 0.055);

fn centaur_harness_path(core: super::anatomy::TorsoCoreProfile) -> [(Vec2, f32); 4] {
    let waist = core.waist_anchor(-0.7);
    [
        (Vec2::new(waist.x, CENTAUR_BELT_HEIGHTS.y - 0.009), 0.026),
        (core.chest_anchor(-0.275) - Vec2::Y * 0.06, 0.026),
        (core.chest_anchor(0.2) + Vec2::Y * 0.07, 0.026),
        (
            Vec2::new(core.chest.upper.1.x * 0.75, core.shoulder.y),
            0.025,
        ),
    ]
}

#[cfg(test)]
#[test]
fn centaur_harness_joins_the_shoulder_and_reaches_the_belt_across_builds() {
    for woman in [false, true] {
        for build in 0..3 {
            let look = Look::with_choice(
                CreatureModel::Centaur,
                17,
                Some(Variant {
                    woman,
                    build,
                    ..default()
                }),
            );
            let path = centaur_harness_path(super::anatomy::TorsoCoreProfile::centaur(&look));
            let support = centaur_torso_support(&look);
            let harness = fitting::FittedShoulderStrap::fit(&support, &path, 0.01);
            let bridge = harness.bridge.as_ref().unwrap_or_else(|| {
                panic!("no supported shoulder turn for woman={woman} build={build}")
            });
            let end = |strap: &FittedStrap| strap.strips.last().unwrap().last().unwrap().clone();
            assert_eq!(&end(&harness.front), bridge.first().unwrap());
            assert_eq!(&end(&harness.back), bridge.last().unwrap());
            for strap in [&harness.front, &harness.back] {
                let belt = strap
                    .at_height(path[0].0.y + 0.003)
                    .expect("strap reaches the belt");
                assert!(
                    (CENTAUR_BELT_HEIGHTS.x..=CENTAUR_BELT_HEIGHTS.y).contains(&belt.position.y)
                );
            }
        }
    }
}

fn centaur_waist_belt_profile() -> radial_parts::RadialBandProfile {
    radial_parts::RadialBandProfile {
        heights: CENTAUR_BELT_HEIGHTS,
        support_to_output_y: 0.0,
        tilt: 0.0,
        clearance: 0.004,
        thickness: 0.003,
        rows: 4,
        sides: 48,
    }
}

/// The rider's native belt ties the chest binding to the leather bracers.
/// Use one support frame for the painted border and the mounted clasp.
fn centaur_waist_belt_dyed(
    p: &mut Parts,
    support: &crate::sdf::Sculpt,
    color: Vec3,
    trim: Option<Vec3>,
) {
    let band = centaur_waist_belt_profile();
    band.emit_edged(&mut p.satin, support, color * 0.72, trim);
    if let Some(trim) = trim {
        let height = (band.heights.x + band.heights.y) * 0.5;
        let surface = band.point(support, height, 0.0, true);
        radial_parts::mounted_oval(
            &mut p.metal,
            surface + Vec3::Z * 0.004,
            Vec3::Z,
            Vec3::new(0.024, 0.014, 0.007),
            trim,
        );
    }
}

#[cfg(test)]
fn centaur_forearm_band(b: &mut Builder, width: f32, muscle: f32) {
    centaur_forearm_band_dyed(b, width, muscle, LEATHER, None);
}

fn centaur_forearm_band_dyed(
    b: &mut Builder,
    width: f32,
    muscle: f32,
    color: Vec3,
    trim: Option<Vec3>,
) {
    let support = forearm_form(width, 1.0, muscle);
    radial_parts::RadialBandProfile {
        heights: Vec2::new(-0.25, -0.13),
        support_to_output_y: 0.0,
        tilt: 0.0,
        clearance: 0.003 * width,
        thickness: 0.003 * width,
        rows: 6,
        sides: 24,
    }
    .emit_edged(b, &support, color, trim);
}

pub(super) fn equine_barrel(breadth: f32) -> crate::sdf::Sculpt {
    // One continuous hide over the rib cage, scapulae and haunches. The
    // limbs emerge inside these masses; separate round shoulder patches
    // make every horse, unicorn and centaur look assembled from toys.
    use crate::sdf::{Sculpt, Shape::*};
    let wide = Vec3::new(breadth, 1.0, 1.0);
    let mut barrel = Sculpt::default();
    barrel
        .add(
            Ellipsoid(
                Vec3::new(0.0, -0.015, -0.015),
                Vec3::new(0.215, 0.265, 0.43) * wide,
            ),
            0.0,
        )
        .add(
            Ellipsoid(
                Vec3::new(0.0, -0.055, 0.30),
                Vec3::new(0.18, 0.245, 0.20) * wide,
            ),
            0.075,
        )
        .add(
            Ellipsoid(
                Vec3::new(0.0, 0.025, -0.36),
                Vec3::new(0.225, 0.245, 0.215) * wide,
            ),
            0.075,
        )
        .add(
            Ellipsoid(
                Vec3::new(0.0, 0.18, 0.25),
                Vec3::new(0.105, 0.09, 0.19) * wide,
            ),
            0.06,
        );
    for side in [-1.0f32, 1.0] {
        barrel
            .add(
                Ellipsoid(
                    Vec3::new(side * 0.09 * breadth, -0.10, 0.34),
                    Vec3::new(0.11, 0.18, 0.14) * wide,
                ),
                0.05,
            )
            .add(
                Ellipsoid(
                    Vec3::new(side * 0.11 * breadth, 0.015, 0.29),
                    Vec3::new(0.125, 0.22, 0.17) * wide,
                ),
                0.075,
            )
            .add(
                Ellipsoid(
                    Vec3::new(side * 0.125 * breadth, 0.015, -0.35),
                    Vec3::new(0.14, 0.24, 0.205) * wide,
                ),
                0.075,
            );
    }
    barrel
}

/// The owning head surface and the features seated in it. Keep the
/// anatomical sculpt and cavity evidence together so the mouth-line
/// review can distinguish an existing nostril from new pigment.
pub(super) struct EquineHeadForm {
    skull: crate::sdf::Sculpt,
    eye_frames: [(Vec3, Vec3); 2],
    pub(super) nostrils: super::muzzle_parts::PairedRecess,
}

pub(super) fn equine_head_form(eye_size: f32) -> EquineHeadForm {
    use crate::sdf::{Sculpt, Shape::*};
    let mut skull = Sculpt::default();
    skull
        .add(
            Ellipsoid(Vec3::new(0.0, 0.01, 0.03), Vec3::new(0.093, 0.105, 0.13)),
            0.0,
        )
        .add(
            Ellipsoid(Vec3::new(0.0, -0.018, 0.16), Vec3::new(0.079, 0.072, 0.16)),
            0.03,
        )
        .add(
            Ellipsoid(Vec3::new(0.0, -0.075, 0.16), Vec3::new(0.070, 0.047, 0.15)),
            0.025,
        );
    for side in [-1.0f32, 1.0] {
        skull
            .add(
                Ellipsoid(
                    Vec3::new(side * 0.052, -0.035, 0.03),
                    Vec3::new(0.039, 0.057, 0.077),
                ),
                0.025,
            )
            .add(
                Ellipsoid(
                    Vec3::new(side * 0.061, 0.042, 0.057),
                    Vec3::new(0.027, 0.024, 0.043),
                ),
                0.016,
            );
    }
    skull
        .add(
            Ellipsoid(Vec3::new(0.0, -0.055, 0.29), Vec3::new(0.083, 0.066, 0.095)),
            0.04,
        )
        .add(
            Ellipsoid(Vec3::new(0.0, -0.105, 0.235), Vec3::new(0.067, 0.038, 0.12)),
            0.025,
        );
    let eye_frames = animal_eye_sockets(
        &mut skull,
        Vec3::new(0.0, 0.034, 0.076),
        0.077,
        eye_size,
        Vec3::new(0.92, 0.08, 0.38),
    );
    let nostrils = super::muzzle_parts::PairedRecess::seat(
        &mut skull,
        Vec3::new(0.0, -0.045, 0.46),
        0.043,
        Vec3::new(0.014, 0.019, 0.020),
    );
    EquineHeadForm {
        skull,
        eye_frames,
        nostrils,
    }
}

/// Blue-violet charcoal keeps a black coat readable under ordinary light.
/// The dorsal planes carry a little more pigment value; this is not emission.
pub(super) fn equine_hide(base: Vec3, style: Style, normal: Vec3) -> Vec3 {
    if style == Style::Unicorn {
        let dorsal = (normal.y * 0.5 + 0.5).clamp(0.0, 1.0);
        if base.x > 0.65 {
            // Preserve the ivory topline and shade the lower planes warm.
            base.lerp(Vec3::new(0.75, 0.51, 0.33), 0.31 * (1. - dorsal))
        } else {
            base.lerp(Vec3::new(0.23, 0.25, 0.34), dorsal * 0.3)
        }
    } else {
        base
    }
}

// Shared rest frames used by both the articulated joints and continuous coat.
const EQUINE_NECK_AT: Vec3 = Vec3::new(0.0, 0.12, 0.45);
const EQUINE_SNOUT_AT: Vec3 = Vec3::new(0.0, 0.4, 0.31);
const EQUINE_HEAD_SCALE: f32 = 1.28;

/// One painted coat recipe, sampled in the existing local joint frames.
/// Preserve the individual forequarter bands and pale underside without an
/// abrupt cutoff at the chest, neck or muzzle.
#[derive(Clone, Copy)]
struct QuaggaCoat {
    chestnut: Vec3,
    cream: Vec3,
    pattern: f32,
}

impl QuaggaCoat {
    const DARK_BAND: Vec3 = Vec3::new(0.38, 0.21, 0.11);

    fn bands(self, phase: f32, coverage: f32) -> Vec3 {
        self.cream.lerp(
            Self::DARK_BAND,
            pigment_edge(phase.sin(), 0.25, 0.28) * coverage,
        )
    }

    fn barrel(self, at: Vec3, normal: Vec3) -> Vec3 {
        let pv = self.pattern;
        let phase = at.z * (30.0 + 3.0 * pv)
            + at.y * (4.0 + 2.5 * (pv - 1.5))
            + (at.y * 5.0).sin() * 1.2
            + pv * 1.7;
        let belly = pigment_edge(-normal.y, 0.5, 0.15);
        let chest = pigment_edge(normal.z, 0.55, 0.2) * pigment_edge(at.z, 0.2, 0.10);
        let front = ease((at.z + 0.1) / 0.5);
        self.chestnut
            .lerp(self.bands(phase, 1.0 - chest * 0.55), front)
            .lerp(self.cream, belly)
    }

    fn neck(self, at: Vec3, normal: Vec3) -> Vec3 {
        let throat = pigment_edge(normal.z, 0.7, 0.16) * pigment_edge(0.32 - at.y, 0.0, 0.07);
        let bands = self.bands(at.y * 52.0 + at.z * 12.0, 1.0 - throat * 0.55);
        // At the seated root, sample the same coat in barrel coordinates.
        // Feather into the rising neck's bands beyond the overlap.
        let neck = ease(at.y / 0.16);
        if neck >= 1.0 {
            bands
        } else {
            self.barrel(at + EQUINE_NECK_AT, normal).lerp(bands, neck)
        }
    }

    fn face(self, at: Vec3, normal: Vec3) -> Vec3 {
        let band = self.bands(
            at.z * 30.0 - at.y * 20.0,
            1.0 - pigment_edge(at.z, 0.2, 0.025),
        );
        let nose = pigment_edge(at.z, 0.275, 0.015) * pigment_edge(-at.y, 0.025, 0.012);
        let face = ease((at.z - 0.015) / 0.105);
        let coat = if face >= 1.0 {
            band
        } else {
            self.neck(at * EQUINE_HEAD_SCALE + EQUINE_SNOUT_AT, normal)
                .lerp(band, face)
        };
        coat.lerp(DARK * 3.0, nose)
    }
}

impl Kit<'_, '_, '_> {
    /// Equine limbs and features share rigid geometry, never pose entities.
    /// Each call supplies just the inputs baked into that mesh.
    fn equine_joint(
        &mut self,
        joint: J,
        parent: Entity,
        at: Vec3,
        key: String,
        build: impl FnOnce(&mut Parts),
    ) -> Entity {
        let source = JointSource::Frequent(format!("creature/equine/{key}"));
        self.shared_joint(joint, parent, at, source, build)
    }
}

/// Sweep a lock from its seated root, fanning out before gravity takes over.
fn crest_wave(root: Vec3, k: u32, side: f32, mare: bool) -> [Vec3; 13] {
    let len = if mare { 0.48 } else { 0.37 } + 0.096 * rand(6, k);
    let sweep = 0.182 + 0.106 * rand(9, k);
    let phase = k as f32 * 0.387;
    std::array::from_fn(|i| {
        let t = i as f32 / 12.;
        let fan = (t * PI * 1.25).min(PI * 0.5).sin();
        root + Vec3::new(
            side * (0.149 + 0.053 * (8.4 * t + phase).sin()) * fan,
            0.108 * (PI * t).sin() - len * t * t + 0.06 * t.powi(6),
            -sweep * t - 0.125 * fan + 0.081 * fan * (9. * t + phase).sin(),
        )
    })
}

/// Horses and their kin; with `centaur`, a rider's torso rises from the withers.
/// One keratin surface with a winding rib, not jewelry wrapped around a cone.
/// The narrow luminous seam rides the same triangulated rib as the solid horn.
fn spiral_horn(p: &mut Parts, root: Vec3, tip: Vec3, ivory: bool) {
    const ROWS: usize = 36;
    const SIDES: usize = 12;
    const TWIST: f32 = TAU * 3.1;
    const RIB: f32 = 0.15;
    let (keratin, highlight) = if ivory {
        (GILT, Vec3::new(1., 0.96, 0.67))
    } else {
        (Vec3::new(0.51, 0.44, 0.63), Vec3::new(0.66, 0.57, 0.78))
    };
    let axis = (tip - root).normalize_or(Vec3::Y);
    let across = Vec3::X.cross(axis).normalize_or(Vec3::Z);
    let side = axis.cross(across);
    let section = |row: usize, col: usize| {
        let t = row as f32 / ROWS as f32;
        let phi = col as f32 * TAU / SIDES as f32;
        let (sin, cos) = (phi + t * TWIST).sin_cos();
        let radial = across * cos + side * sin;
        let around = -across * sin + side * cos;
        let ridge = phi.cos().max(0.0);
        let taper = 0.034 * (1.0 + RIB * ridge.powi(4));
        let radius = taper * (1.0 - t);
        // Use the actual spiral surface normal on both materials. Subdivision
        // does not change the lighting along its edges or the horn's root.
        let dr_dphi = -0.034 * (1.0 - t) * 4.0 * RIB * ridge.powi(3) * phi.sin();
        let rim_tangent = around * radius + radial * dr_dphi;
        let span_tangent = tip - root - radial * taper + around * (TWIST * radius);
        let normal = rim_tangent.cross(span_tangent).normalize_or(radial);
        (root.lerp(tip, t) + radial * radius, normal)
    };
    let rows: [[(Vec3, Vec3); SIDES]; ROWS] =
        std::array::from_fn(|row| std::array::from_fn(|col| section(row, col)));
    let triangle = |b: &mut Builder, vertices: [(Vec3, Vec3); 3], color: Vec3| {
        b.tri_smooth(vertices.map(|v| v.0), vertices.map(|v| v.1), [color; 3]);
    };
    for i in 0..ROWS {
        for j in 0..SIDES {
            let k = (j + 1) % SIDES;
            let ridge = ((j as f32 + 0.5) * TAU / SIDES as f32)
                .cos()
                .max(0.0)
                .powi(4);
            let color = keratin.lerp(highlight, ridge * 0.7);
            let [a, b] = [rows[i][j], rows[i][k]];
            if i + 1 == ROWS {
                triangle(&mut p.satin, [a, b, (tip, axis)], color);
                continue;
            }
            let [c, d] = [rows[i + 1][k], rows[i + 1][j]];
            // Assign each triangle to exactly one material. The two surfaces
            // share boundary vertices and normals, never coincident faces.
            let (surface, pigment) = if j == 0 && (3..28).contains(&i) {
                (&mut p.glow, Vec3::splat(0.38))
            } else {
                (&mut p.satin, color)
            };
            triangle(surface, [a, b, c], pigment);
            triangle(surface, [a, c, d], pigment);
        }
    }
    for j in 0..SIDES {
        p.satin.tri_out(
            [root, rows[0][j].0, rows[0][(j + 1) % SIDES].0],
            root + axis * 0.01,
            keratin,
        );
    }
}

pub(super) fn quadruped(kit: &mut Kit, lift: Entity, look: &Look, centaur: bool) {
    let l = look.clone();
    let style = l.style;
    let quagga = style == Style::Quagga;
    let ivory = l.model == CreatureModel::Unicorn;
    let mare = ivory && l.v.woman;
    let mane = if style == Style::Unicorn {
        l.cloth
    } else {
        l.trim
    };
    // All four unposed soles meet the floor; movement crouches this linked
    // rest height rather than inheriting unrelated horse-length dimensions.
    let equine = super::anatomy::EquineBody::resolve(&l);
    let body_height = super::anatomy::EquineBody::BODY_HEIGHT;
    kit.rig.ankle_floor = super::anatomy::EquineBody::ANKLE_HEIGHT;
    kit.rig.legs = (super::anatomy::EquineBody::upper(true).length()
        + super::anatomy::EquineBody::lower(true).length())
        / 0.84;
    // Shorter supports take shorter distance steps at the same travel speed.
    kit.rig.stride = kit.rig.stride.max(0.85 / kit.rig.legs);
    kit.rig.girth = 0.32 * equine.breadth;
    // A quagga's coat: chestnut behind, cream and brown stripes over the
    // forequarters, neck and face, a pale belly. Painted, not banded.
    let pattern = QuaggaCoat {
        chestnut: l.skin,
        cream: l.cloth,
        pattern: f32::from(l.v.pattern),
    };
    let coat = |dir: Vec3, at: Vec3| -> Vec3 {
        if quagga {
            pattern.barrel(at, dir)
        } else {
            equine_hide(l.skin, style, dir)
        }
    };
    let build_barrel = |p: &mut Parts| {
        let barrel = equine_barrel(equine.breadth);
        let low = Vec3::new(-0.37, -0.38, -0.65);
        let high = Vec3::new(0.37, 0.34, 0.62);
        let paint = |at, normal| coat(normal, at);
        // Project the smooth hide back to the sculpt, refining curved
        // areas locally. Stripes still need dense pigment samples.
        if quagga {
            barrel.mesh(&mut p.matte, low, high, 0.012, &paint);
        } else {
            barrel.mesh_projected(&mut p.matte, low, high, 0.0195, &paint);
        }
    };
    let body_at = Vec3::new(0.0, body_height, 0.0);
    let body = if quagga {
        // Keep individually painted stripes out of the high-reuse cache.
        kit.joint(J::Body, lift, body_at, "body", build_barrel)
    } else {
        // Neither the rider nor the mane affects the underlying coat.
        let key = format!("{style:?}:{:?}:{:?}/body", equine.breadth, l.skin);
        kit.equine_joint(J::Body, lift, body_at, key, build_barrel)
    };
    let neck_at = EQUINE_NECK_AT;
    if centaur {
        // The rider's exposed skin is stored in l.cloth. Dye only the
        // wrap, harness and spear pennon, never the skin or equine coat.
        let dye = crate::props::Finish(l.livery.unwrap_or_default());
        let rider_trim = l.v.woman.then(|| dye.trim(GILT * 0.78));
        let torso = kit.joint(J::Torso, body, Vec3::new(0.0, 0.15, 0.42), "torso", |p| {
            // One torso rising out of the withers: waist, ribs, chest.
            let core = super::anatomy::TorsoCoreProfile::centaur(&l);
            // Her chest is fitted to the rider's own rib cage, as a biped's is.
            let bust = super::anatomy::centaur_bust(&l);
            let wrap = bust.map(|chest| (CentaurChestWrap::new(chest), chest));
            if let Some(bust) = bust {
                for side in [-1.0f32, 1.0] {
                    let (center, radii) = bust.mass(side, 0.0);
                    p.soft.push(crate::props::SoftRegion {
                        center,
                        radii,
                        facing: 1.0,
                        give: 0.45 * (0.5 + 0.6 * bust.volume),
                    });
                }
            }
            let body_shape = {
                let body = centaur_torso_support(&l);
                body.mesh(
                    &mut p.matte,
                    Vec3::new(-0.34, -0.3, -0.22),
                    Vec3::new(0.34, 0.64, 0.27),
                    0.0085,
                    &|at, normal| {
                        // The wrapped leather follows the sculpted chest and
                        // waist, preserving the figure instead of a rigid tube.
                        if at.y < 0.035 {
                            // The coat transition is concealed by the belt;
                            // any overlap below it belongs to the equine body.
                            l.skin
                        } else if let Some((wrap, chest)) = wrap.as_ref() {
                            let leather =
                                dye.primary(LEATHER) * fitted_cloth_value(chest, at, normal);
                            l.cloth.lerp(leather, wrap.coverage(at))
                        } else {
                            l.cloth
                        }
                    },
                );
                body
            };
            if let Some((wrap, _)) = wrap {
                wrap.emit_binding(&mut p.matte, &body_shape, dye.trim(GILT));
            }
            let path = centaur_harness_path(core);
            let harness = fitting::FittedShoulderStrap::fit(&body_shape, &path, 0.01);
            harness.emit(&mut p.satin, dye.primary(LEATHER * 0.72));
            // The clasp rides on the same fitted leather as the shoulder turn.
            if let Some(mount) = harness.front.at_height(path[2].0.y) {
                p.metal.blob(
                    mount.position + mount.normal * 0.008,
                    Vec3::splat(0.018),
                    0,
                    0.0,
                    dye.trim(Vec3::new(0.74, 0.5, 0.26)),
                );
            }
            centaur_waist_belt_dyed(p, &body_shape, dye.leather(LEATHER), rider_trim);
        });
        kit.joint(J::Head, torso, Vec3::Y * 0.6, "head", |p| {
            // The rider's face and hair are a person's; men wear full beards.
            let rider = Look {
                skin: l.cloth,
                ..l.clone()
            };
            biped_neck(&mut p.skin, 1.0, neck_slim(rider.v.woman), l.cloth);
            p.set_transform(
                Affine3A::from_translation(Vec3::Y * 0.08)
                    * Affine3A::from_scale(Vec3::splat(1.1))
                    * Affine3A::from_translation(Vec3::Y * -0.08),
            );
            human_face(p, &rider, true);
            let headwear = l.equipment.headwear();
            if let Some(kind) = headwear {
                equipment_headwear::emit_dyed(p, kind, l.equipment.finishes.head);
                equipment_hair(p, &rider, kind);
            } else {
                hair(p, &rider, true);
            }
            if !rider.v.woman {
                short_beard(
                    p,
                    hair_color(&rider),
                    headwear.map_or(Headwear::Bare, Headwear::Equipment),
                );
            }
        });
        let arms = super::anatomy::RiderArms::resolve(&l);
        for (side, arm, fore, hand) in [
            (1.0f32, J::ArmL, J::ForeL, J::HandL),
            (-1.0, J::ArmR, J::ForeR, J::HandR),
        ] {
            let tag = if side > 0.0 { "l" } else { "r" };
            let upper = kit.joint(
                arm,
                torso,
                super::anatomy::TorsoCoreProfile::centaur(&l).shoulder_seat(side),
                &format!("arm{tag}"),
                |p| {
                    organic_upper_arm(
                        &mut p.matte,
                        side,
                        arms.width,
                        1.0,
                        arms.muscle,
                        true,
                        l.cloth,
                    );
                },
            );
            let lower = kit.joint(fore, upper, Vec3::Y * -0.3, &format!("fore{tag}"), |p| {
                organic_forearm(&mut p.matte, arms.width, 1.0, arms.muscle, true, l.cloth);
                centaur_forearm_band_dyed(
                    &mut p.satin,
                    arms.width,
                    arms.muscle,
                    dye.secondary(LEATHER),
                    rider_trim,
                );
                if let Some(gloves) = l.equipment.hands {
                    equipment_gloves::emit_cuff(
                        p,
                        (gloves, l.equipment.finishes.hands),
                        Vec3::Y * -0.3,
                        arms.width,
                        1.0,
                    );
                    equipment_gloves::emit_hand(
                        p,
                        (gloves, l.equipment.finishes.hands),
                        Vec3::Y * -0.3,
                        side,
                        arms.width,
                        false,
                        false,
                    );
                } else {
                    fist(p, Vec3::Y * -0.3, side, arms.width, l.cloth);
                }
            });
            let grip = kit
                .commands
                .spawn((
                    Transform::from_translation(Vec3::Y * -0.31),
                    Visibility::default(),
                ))
                .id();
            kit.commands.entity(lower).add_child(grip);
            kit.rig.joints[hand as usize] = Some(grip);
            // Without its rest offset the grip would be posed at the elbow.
            kit.rig.rest[hand as usize] = Vec3::Y * -0.31;
        }
        let hand = kit.rig.joint(J::HandR).unwrap();
        let spear = kit
            .commands
            .spawn((
                Transform::default(),
                Visibility::default(),
                AuthoredCentaurSpear,
            ))
            .id();
        kit.commands.entity(hand).add_child(spear);
        kit.rig.joints[J::CentaurSpear as usize] = Some(spear);
        kit.rig.authored_grips[GripSide::Right.index()] = true;
        kit.attach(
            spear,
            Transform::from_rotation(Quat::from_rotation_x(FRAC_PI_2)),
            "spear",
            |p| {
                p.wood
                    .prism(Vec3::Y * -0.7, Vec3::Y * 0.9, 0.02, 0.02, 6, WOOD, 0.0);
                p.satin.prism(
                    Vec3::Y * 0.78,
                    Vec3::Y * 0.9,
                    0.024,
                    0.024,
                    6,
                    dye.leather(LEATHER),
                    0.0,
                );
                p.steel
                    .prism(Vec3::Y * 0.9, Vec3::Y * 1.14, 0.045, 0.0, 4, STEEL, 0.0);
                p.matte.prism(
                    Vec3::Y * 0.86,
                    Vec3::new(0.05, 0.7, 0.0),
                    0.012,
                    0.0,
                    3,
                    dye.primary(Vec3::new(0.6, 0.15, 0.1)),
                    0.0,
                );
            },
        );
    } else {
        let coat = if quagga { l.cloth } else { l.skin };
        // Only the Quagga's overlapping paint depends on its barrel pattern
        // and chestnut shade. Cache those baked inputs, not the pose/build.
        let joint_paint = quagga.then_some((l.v.pattern, l.skin));
        let key = format!("{style:?}:{coat:?}:{mane:?}:{mare}:{joint_paint:?}/neck");
        let neck = kit.equine_joint(J::Neck, body, neck_at, key, |p| {
            let top = Vec3::new(0.0, 0.36, 0.3);
            let neck_coat = |at, normal| {
                if quagga {
                    pattern.neck(at, normal)
                } else {
                    equine_hide(l.skin, style, normal)
                }
            };
            // The crest, throat and root form one angled neck. Its broad
            // root continues into the chest, covering the articulated join.
            use crate::sdf::{Sculpt, Shape::*};
            let mut neck_shape = Sculpt::default();
            neck_shape
                .add(
                    Ellipsoid(Vec3::new(0.0, -0.045, -0.06), Vec3::new(0.125, 0.18, 0.165)),
                    0.0,
                )
                .add(
                    Ellipsoid(Vec3::new(0.0, 0.1, 0.065), Vec3::new(0.112, 0.19, 0.15)),
                    0.055,
                )
                .add(
                    Ellipsoid(Vec3::new(0.0, 0.245, 0.19), Vec3::new(0.085, 0.15, 0.12)),
                    0.045,
                )
                .add(Ellipsoid(top, Vec3::new(0.074, 0.095, 0.09)), 0.035);
            neck_shape.mesh(
                &mut p.matte,
                Vec3::new(-0.17, -0.25, -0.25),
                Vec3::new(0.17, 0.49, 0.42),
                0.009,
                &neck_coat,
            );
            // The mane: locks along the crest. A unicorn's falls long and
            // sweeps to one side; a quagga's stands up in a short brush.
            let locks = if ivory {
                32
            } else if style == Style::Unicorn {
                20
            } else {
                18
            };
            for k in 0..locks {
                let t = k as f32 / (locks - 1) as f32;
                // Along the crest, the top of the arched neck.
                let crest = Vec3::new(0.0, 0.06 + t * 0.36, -0.16 + t * 0.4);
                let root = neck_shape.onto(crest - Vec3::Z * 0.18, Vec3::Z);
                let shade = mane * (0.8 + 0.35 * rand(5, k));
                if style == Style::Unicorn {
                    let side = if k % 3 == 0 { -1.0 } else { 1.0 };
                    if ivory {
                        let path = crest_wave(root, k, side, mare);
                        let r = 0.044 + 0.021 * rand(6, k);
                        hair::lock(&mut p.satin, &path, r, r * 0.69, shade.lerp(BONE, 0.45));
                        hair::lock(
                            &mut p.matte,
                            &path.map(|at| at + Vec3::X * side * r * 0.37),
                            r * 0.47,
                            r * 0.4,
                            shade * 1.08,
                        );
                        continue;
                    }
                    let len = 0.26 + 0.12 * rand(6, k);
                    let curl = 0.03 * (k as f32 * 1.3).sin();
                    // Each lock lifts off the crest, then falls close along the neck.
                    let path = [
                        root,
                        root + Vec3::new(side * 0.03, 0.05, -0.05),
                        root + Vec3::new(side * 0.08, 0.0, -0.09),
                        root + Vec3::new(side * 0.1 + curl, -len * 0.55, -0.1 + 0.05 * rand(7, k)),
                        root + Vec3::new(side * 0.09 - curl + 0.02 * rand(8, k), -len, -0.06),
                    ];
                    let r = 0.03 + 0.012 * rand(9, k);
                    p.matte.tube_framed_gradient(
                        &path,
                        &[
                            Vec2::new(r, r * 0.7),
                            Vec2::new(r * 1.1, r * 0.8),
                            Vec2::new(r, r * 0.7),
                            Vec2::new(r * 0.6, r * 0.5),
                            Vec2::splat(0.003),
                        ],
                        10,
                        [shade; 2],
                        Vec3::X,
                    );
                } else {
                    let path = [
                        root,
                        root + Vec3::new(0.0, 0.06, -0.035),
                        root + Vec3::new(0.0, 0.1, -0.06),
                    ];
                    p.matte.tube_framed_gradient(
                        &path,
                        &[
                            Vec2::new(0.016, 0.03),
                            Vec2::new(0.014, 0.026),
                            Vec2::new(0.002, 0.004),
                        ],
                        10,
                        [shade; 2],
                        Vec3::X,
                    );
                }
            }
        });
        let key = format!(
            "{style:?}:{coat:?}:{mane:?}:{ivory}:{joint_paint:?}:{:?}:{:?}/head",
            l.skin, l.eyes
        );
        let snout_at = EQUINE_SNOUT_AT;
        kit.equine_joint(J::Snout, neck, snout_at, key, |p| {
            // A touch larger than life, as the renders draw it.
            p.set_transform(Affine3A::from_scale(Vec3::splat(EQUINE_HEAD_SCALE)));
            let eye_size = if ivory { 0.023 } else { 0.018 };
            let EquineHeadForm {
                skull,
                eye_frames,
                nostrils,
            } = equine_head_form(eye_size);
            let lip = super::muzzle_parts::LipCrease::closed(
                Vec2::new(0.21, -0.087),
                Vec2::new(0.37, -0.101),
                0.007,
            );
            skull.mesh(
                &mut p.matte,
                Vec3::new(-0.14, -0.17, -0.12),
                Vec3::new(0.14, 0.15, 0.405),
                0.006,
                &|at, normal| {
                    let color = if quagga {
                        pattern.face(at, normal)
                    } else {
                        let color = equine_hide(l.skin, style, normal);
                        if ivory {
                            let velvet = super::surface::pigment_edge(at.z, 0.288, 0.05);
                            color.lerp(Vec3::new(0.65, 0.436, 0.319), velvet * 0.72)
                        } else if at.z > 0.275 && at.y < -0.025 {
                            color * 0.88
                        } else {
                            color
                        }
                    };
                    color
                        .lerp(DARK, 0.65 * lip.coverage(at))
                        .lerp(DARK, nostrils.coverage(at))
                },
            );
            for side in [-1.0f32, 1.0] {
                // Leaf-shaped ears, cupped forward, darker inside.
                let base = Vec3::new(side * 0.045, 0.08, -0.01);
                super::ear_parts::Pinna {
                    root: base,
                    tip: base + Vec3::new(side * 0.02, 0.14, -0.03),
                    bend: Vec3::ZERO,
                    outward: Vec3::Z,
                    half_width: 0.036,
                    depth: 0.012,
                    thickness: 0.010,
                    back_fullness: 0.0,
                }
                .emit(&mut p.matte, l.skin, l.skin * 0.55);
            }
            if ivory {
                // Swept locks from the poll run between the ear and eye.
                for side in [-1.0_f32, 1.] {
                    for i in 0..5 {
                        let t = i as f32 / 4.;
                        let path = [
                            Vec3::new(0., 0.088, 0.012),
                            Vec3::new(side * 0.032, 0.145, 0.046 - t * 0.065),
                            Vec3::new(side * 0.079, 0.103, 0.077 - t * 0.092),
                            Vec3::new(side * 0.119, 0.059, -0.022 - t * 0.1),
                            Vec3::new(side * 0.141, 0.105 - 0.176 * t, -0.132 - t * 0.132),
                        ];
                        hair::lock(&mut p.satin, &path, 0.026, 0.022, mane * (0.92 + 0.19 * t));
                    }
                }
            }
            // The forelock spills over the brow.
            hair_tufts(
                p,
                Vec3::new(0.0, 0.1, 0.0),
                0.05,
                5,
                Vec3::new(0.0, -0.3, 1.0),
                mane,
                11,
            );
            super::bird::animal_eyes_with_profile(
                p,
                eye_frames,
                eye_size,
                Vec3::new(0.44, 0.24, 0.09),
                l.skin,
                l.eyes,
                super::bird::AnimalEyeProfile::EQUINE,
            );
            if style == Style::Unicorn {
                p.accent = Some(if ivory { Accent::Gold } else { Accent::Violet });
                spiral_horn(
                    p,
                    Vec3::new(0.0, 0.09, 0.07),
                    Vec3::new(0.0, 0.4, 0.28),
                    ivory,
                );
                hair_tufts(
                    p,
                    Vec3::new(0.0, -0.12, 0.27),
                    0.025,
                    4,
                    Vec3::new(0.0, -1.0, -0.2),
                    l.cloth,
                    61,
                );
            }
        });
    }
    let key = format!("{style:?}:{:?}:{mane:?}:{mare}/tail", l.skin);
    let tail_at = Vec3::new(0.0, 0.1, -0.50);
    kit.equine_joint(J::Tail, body, tail_at, key, |p| {
        tube(
            &mut p.matte,
            &[
                Vec3::ZERO,
                Vec3::new(0.0, -0.06, -0.06),
                Vec3::new(0.0, -0.14, -0.09),
            ],
            &[(0.05, 0.05), (0.04, 0.042), (0.03, 0.03)],
            l.skin,
        );
        // A flowing switch of hair: strands that fan and curl.
        if ivory {
            for k in 0..24 {
                let a = k as f32 * 2.4;
                let path: [Vec3; 13] = std::array::from_fn(|i| {
                    let t = i as f32 / 12.;
                    let fan = t.sqrt();
                    Vec3::new(
                        0.134 * a.sin() * fan + 0.086 * (7. * t + a.cos()).sin() * fan,
                        -0.017 - t * (if mare { 0.764 } else { 0.704 })
                            + 0.115 * (t * TAU).sin()
                            + t * (0.079 * a.cos() + 0.103 * t.powi(9)),
                        -0.029 - 0.655 * fan
                            + fan * (0.122 * a.cos() + 0.106 * (TAU * t * 1.5 + a.sin()).sin()),
                    )
                });
                hair::lock(
                    &mut p.satin,
                    &path,
                    0.067,
                    0.048,
                    mane * (0.82 + 0.27 * rand(13, k)),
                );
            }
            return;
        }
        let strands = if style == Style::Unicorn { 12 } else { 9 };
        for k in 0..strands {
            let a = (k as f32 - (strands - 1) as f32 * 0.5) * 0.11;
            let sway = (k as f32 * 1.7).sin() * 0.03;
            let shade = mane * (0.8 + 0.4 * rand(13, k));
            p.matte.tube_framed_gradient(
                &[
                    Vec3::new(0.0, -0.1, -0.08),
                    Vec3::new(a * 0.12, -0.26, -0.15),
                    Vec3::new(a * 0.25 + sway, -0.42, -0.16),
                    Vec3::new(a * 0.32 + sway, -0.56, -0.12),
                ],
                &[
                    Vec2::splat(0.034),
                    Vec2::new(0.034, 0.03),
                    Vec2::new(0.024, 0.02),
                    Vec2::splat(0.002),
                ],
                10,
                [shade; 2],
                Vec3::X,
            );
        }
    });
    let legs = [
        (J::FL, J::FLs, J::HoofFL, equine.hip(1.0, true), true),
        (J::FR, J::FRs, J::HoofFR, equine.hip(-1.0, true), true),
        (J::BL, J::BLs, J::HoofBL, equine.hip(1.0, false), false),
        (J::BR, J::BRs, J::HoofBR, equine.hip(-1.0, false), false),
    ];
    for (thigh, shin, hoof, at, front) in legs {
        let leg_color = if quagga { l.cloth } else { l.skin };
        let upper_at = super::anatomy::EquineBody::upper(front);
        let ankle_at = super::anatomy::EquineBody::lower(front);
        let upper_end = Vec2::new(0.05, 0.058);
        let lower_root = Vec2::new(0.05, 0.056);
        let upper_scale = storybook_part(kit.rig.plan, thigh);
        let lower_scale = storybook_part(kit.rig.plan, shin);
        // A pivot-centered cover contains both scaled end rings as the lower
        // leg turns. Size it from those rings, not the larger muscle above.
        let joint_radius = (upper_end.max_element() * upper_scale.max_element())
            .max(lower_root.max_element() * lower_scale.max_element())
            + 0.0015;
        let joint_radii = Vec3::splat(joint_radius) / upper_scale;
        let root_overlap = lower_root.min_element() * 0.25;
        let key = format!("{front}:{:?}:{upper_scale:?}:{joint_radii:?}/leg", l.skin);
        let upper = kit.equine_joint(thigh, body, at, key, |p| {
            // A muscled upper leg tapering to a bony knee.
            let (top, mid) = if front { (0.125, 0.092) } else { (0.15, 0.11) };
            let path = [
                Vec3::Y * 0.13,
                upper_at * 0.28 + Vec3::new(0.0, 0.0, if front { 0.005 } else { -0.025 }),
                upper_at * 0.76,
                upper_at,
            ]
            .map(|p| p / upper_scale);
            tube(
                &mut p.matte,
                &path,
                &[
                    (top * 0.6, top * 0.8),
                    (mid * 0.82, mid),
                    (0.056, 0.064),
                    (upper_end.x, upper_end.y),
                ],
                l.skin,
            );
            // Enough rings keep the small cover inside its silhouette margin.
            // The original offset knee/hock landmark remains visible below.
            p.matte.with_blob_resolution((18, 32), |surface| {
                surface.blob(upper_at / upper_scale, joint_radii, 1, 0.0, l.skin);
            });
            p.matte.blob(
                upper_at / upper_scale,
                Vec3::new(0.048, 0.054, 0.05),
                1,
                0.0,
                l.skin,
            );
        });
        let key = format!("{front}:{:?}:{leg_color:?}:{lower_scale:?}/shin", l.skin);
        let lower = kit.equine_joint(shin, upper, upper_at, key, |p| {
            // Keep the hidden overlap separate: tube paint uses arc length,
            // so inserting it into the cannon would shift the stocking fade.
            p.matte.tube(
                &[Vec3::Y * root_overlap, Vec3::ZERO],
                &[lower_root * 0.85, lower_root],
                12,
                &|_, _, _| l.skin,
            );
            // The stocking fades into the cannon bone instead of ending in
            // a hard sleeve. The fetlock and forward pastern carry the hoof.
            let radii = [
                lower_root,
                Vec2::new(0.035, 0.041),
                Vec2::new(0.043, 0.051),
                Vec2::new(0.038, 0.045),
                Vec2::new(0.045, 0.05),
            ];
            p.matte.tube(
                &[
                    Vec3::ZERO,
                    ankle_at * 0.48 / lower_scale,
                    ankle_at * 0.81 / lower_scale,
                    ankle_at * 0.94 / lower_scale,
                    ankle_at / lower_scale,
                ],
                &radii,
                12,
                &|_, _, t| l.skin.lerp(leg_color, ease((t - 0.08) / 0.28)),
            );
        });
        kit.equine_joint(hoof, lower, ankle_at, "hoof".into(), |p| {
            equine_parts::hoof(&mut p.chitin, DARK * 2.4);
        });
    }
}

#[cfg(test)]
mod quagga_coat_tests {
    use super::*;

    #[test]
    fn quagga_coat_matches_at_the_rest_joint_overlaps() {
        for pattern in 0..4 {
            let coat = QuaggaCoat {
                chestnut: Vec3::new(0.6, 0.3, 0.12),
                cream: Vec3::new(0.9, 0.83, 0.65),
                pattern: pattern as f32,
            };
            let mut max_neck = 0.0_f32;
            let mut max_face = 0.0_f32;
            for side in [-1.0, 1.0] {
                let normal = Vec3::X * side;
                // Root of the angled neck and rear of the muzzle lie
                // inside their adjacent parent sculpt in the rest pose.
                for (y, z) in [(-0.09, -0.10), (-0.055, -0.085), (-0.025, -0.07)] {
                    let neck = Vec3::new(side * 0.10, y, z);
                    let barrel = neck + EQUINE_NECK_AT;
                    max_neck = max_neck.max(
                        coat.neck(neck, normal)
                            .distance(coat.barrel(barrel, normal)),
                    );
                }
                for (y, z) in [(0.0, -0.04), (-0.03, -0.02), (0.035, 0.0)] {
                    let head = Vec3::new(side * 0.075, y, z);
                    let neck = head * EQUINE_HEAD_SCALE + EQUINE_SNOUT_AT;
                    max_face =
                        max_face.max(coat.face(head, normal).distance(coat.neck(neck, normal)));
                }
            }
            assert!(
                max_neck < 0.02 && max_face < 0.02,
                "pattern {pattern}: cross-joint pigment discontinuity {max_neck:.3}/{max_face:.3}"
            );
        }
    }

    #[test]
    fn painted_bands_have_readable_cores_and_continuous_margins() {
        let coat = QuaggaCoat {
            chestnut: Vec3::new(0.6, 0.3, 0.12),
            cream: Vec3::new(0.9, 0.83, 0.65),
            pattern: 2.0,
        };
        assert_eq!(coat.bands(PI / 2.0, 1.0), QuaggaCoat::DARK_BAND);
        assert_eq!(coat.bands(-PI / 2.0, 1.0), coat.cream);
        assert_eq!(
            coat.barrel(Vec3::new(0.0, 0.1, -0.5), Vec3::X),
            coat.chestnut
        );
        assert_eq!(coat.barrel(Vec3::new(0.0, -0.3, 0.4), -Vec3::Y), coat.cream);

        let continuity = |a: Vec3, b: Vec3| {
            assert!(a.distance(b) < 0.02, "paint jumps: {a:?}, {b:?}");
        };
        let face_edge = Vec3::Z * (0.35f32.asin() / 30.0);
        continuity(
            coat.face(face_edge - Vec3::Z * 0.0001, Vec3::X),
            coat.face(face_edge + Vec3::Z * 0.0001, Vec3::X),
        );
        let nose = Vec3::new(0.0, -0.06, 0.275);
        continuity(
            coat.face(nose - Vec3::Z * 0.0001, Vec3::X),
            coat.face(nose + Vec3::Z * 0.0001, Vec3::X),
        );
        let normal = |z: f32| Vec3::new((1.0 - z * z).sqrt(), 0.0, z);
        let neck = Vec3::new(0.0, 0.16, 0.12);
        continuity(
            coat.neck(neck, normal(0.6999)),
            coat.neck(neck, normal(0.7001)),
        );
        let chest = Vec3::new(0.0, 0.10, 0.30);
        continuity(
            coat.barrel(chest, normal(0.4499)),
            coat.barrel(chest, normal(0.4501)),
        );
        assert!(
            coat.barrel(chest, Vec3::X).distance(
                QuaggaCoat {
                    pattern: 0.0,
                    ..coat
                }
                .barrel(chest, Vec3::X)
            ) > 0.02
        );
    }
}

#[cfg(test)]
mod waist_belt_tests {
    use super::*;
    #[test]
    fn dungeon_ivory_coat_and_horn_keep_their_highlights() {
        let ivory = Look::of(CreatureModel::Unicorn, 7);
        let shade = |n| equine_hide(ivory.skin, ivory.style, n);
        assert!(shade(Vec3::Y).x > shade(Vec3::NEG_Y).x);
        let mut p = Parts::default();
        spiral_horn(&mut p, Vec3::ZERO, Vec3::Y, true);
        assert_eq!(p.glow.surface_triangles().count(), 50);
        assert_eq!(
            p.satin.surface_triangles().count() + p.glow.surface_triangles().count(),
            36 * 12 * 2
        );
    }

    #[test]
    fn dungeon_crest_waves_are_seated_and_taper_down_both_sides() {
        for k in 0..32 {
            for side in [-1., 1.] {
                let root = Vec3::Y;
                let mare = crest_wave(root, k, side, true);
                let stallion = crest_wave(root, k, side, false);
                assert_eq!(mare[0], root);
                assert!(mare[12].y < stallion[12].y);
                assert!(mare[12].z < -0.19);
                assert!(mare.iter().all(|at| at.is_finite() && at.x * side >= 0.));
            }
        }
    }

    #[test]
    fn centaur_forearm_band_respects_small_detail_mesh_budget() {
        let mut band = Builder::default();
        centaur_forearm_band(&mut band, 1.0, 1.0);
        let triangles = band.surface_triangles().count();
        assert!(triangles <= 768, "small forearm band budget: {triangles}");
    }

    #[test]
    fn centaur_forearm_band_has_clearance_caps_and_adapts_to_build() {
        let mut widths = [[0.0f32; 3]; 2];
        for (sex, woman) in [false, true].into_iter().enumerate() {
            for build in 0..3 {
                let look = Look::with_choice(
                    CreatureModel::Centaur,
                    17,
                    Some(Variant {
                        woman,
                        build,
                        ..default()
                    }),
                );
                let arms = super::super::super::anatomy::RiderArms::resolve(&look);
                let support = forearm_form(arms.width, 1.0, arms.muscle);
                let mut band = Builder::default();
                centaur_forearm_band(&mut band, arms.width, arms.muscle);
                let mut edges = std::collections::BTreeMap::new();
                let mut lo = f32::INFINITY;
                let mut hi = f32::NEG_INFINITY;
                for tri in band.surface_triangles() {
                    for at in [
                        tri[0],
                        tri[1],
                        tri[2],
                        (tri[0] + tri[1]) * 0.5,
                        (tri[1] + tri[2]) * 0.5,
                        (tri[2] + tri[0]) * 0.5,
                        (tri[0] + tri[1] + tri[2]) / 3.0,
                    ] {
                        let field = support.distance(at);
                        assert!(
                            field >= 0.0015 * arms.width && field <= 0.007 * arms.width,
                            "forearm clearance {field} at {at:?}"
                        );
                        widths[sex][build as usize] = widths[sex][build as usize].max(at.x.abs());
                        lo = lo.min(at.y);
                        hi = hi.max(at.y);
                    }
                    for i in 0..3 {
                        let mut edge = [
                            tri[i].to_array().map(f32::to_bits),
                            tri[(i + 1) % 3].to_array().map(f32::to_bits),
                        ];
                        edge.sort();
                        *edges.entry(edge).or_insert(0usize) += 1;
                    }
                }
                assert!((lo + 0.25).abs() < 1e-6 && (hi + 0.13).abs() < 1e-6);
                assert!(
                    edges.values().all(|n| *n == 2),
                    "band seam and cap rings are closed"
                );
            }
        }
        for (male, female) in widths[0].iter().zip(&widths[1]) {
            assert!(female < male, "preserve smaller female radial scale");
        }
        assert!(
            widths[0][0] < widths[0][2] && widths[1][0] < widths[1][2],
            "build affects actual fitted bands"
        );
    }

    #[test]
    fn centaur_glove_cuffs_continue_to_clear_fitted_forearm_bands() {
        for woman in [false, true] {
            for build in 0..3 {
                let look = Look::with_choice(
                    CreatureModel::Centaur,
                    17,
                    Some(Variant {
                        woman,
                        build,
                        ..default()
                    }),
                );
                let arms = super::super::super::anatomy::RiderArms::resolve(&look);
                for gloves in equipment_gloves::GloveAppearance::ALL {
                    let mut p = Parts::default();
                    organic_forearm(&mut p.matte, arms.width, 1.0, arms.muscle, true, Vec3::ONE);
                    centaur_forearm_band(&mut p.satin, arms.width, arms.muscle);
                    let mut samples = Vec::new();
                    // Padded gloves deliberately stop at wrist + 0.075; probe
                    // their actual overlap, not the absent old gauntlet length.
                    let heights = if gloves == equipment_gloves::GloveAppearance::Padded {
                        [-0.245, -0.235, -0.230]
                    } else {
                        [-0.245, -0.225, -0.205]
                    };
                    for y in heights {
                        for i in 0..24 {
                            let a = (i as f32 + 0.37) * TAU / 24.0;
                            let out = Vec3::new(a.sin(), 0.0, a.cos());
                            let origin = Vec3::Y * y;
                            let band = p.satin.outer_surface(origin, out).expect("band support");
                            samples.push((origin, out, band));
                        }
                    }
                    let before = p.matte.surface_triangles().count();
                    equipment_gloves::emit_cuff(&mut p, gloves, Vec3::Y * -0.3, arms.width, 1.0);
                    let mut cuff_only = Builder::default();
                    for triangle in p.matte.surface_triangles().skip(before) {
                        cuff_only.tri(triangle, Vec3::ONE);
                    }
                    let mut inner_min = f32::INFINITY;
                    let mut inner_max = f32::NEG_INFINITY;
                    for (origin, out, band) in samples {
                        let cuff = cuff_only
                            .inner_surface(origin, out)
                            .expect("actual inner wall of overlapping glove cuff");
                        inner_min = inner_min.min((cuff - band).dot(out));
                        inner_max = inner_max.max((cuff - band).dot(out));
                        assert!(
                            (cuff - band).dot(out) > 0.001 * arms.width,
                            "{gloves:?} woman={woman} build={build}: inner cuff wall must remain outside band"
                        );
                    }
                    eprintln!("glove inner wall {gloves:?} woman={woman} build={build} gap_min={inner_min:.6} max={inner_max:.6}");
                }
            }
        }
    }

    #[test]
    fn centaur_glove_cuff_lips_fit_without_excessive_layer_gap() {
        for woman in [false, true] {
            for build in 0..3 {
                let look = Look::with_choice(
                    CreatureModel::Centaur,
                    17,
                    Some(Variant {
                        woman,
                        build,
                        ..default()
                    }),
                );
                let arms = super::super::super::anatomy::RiderArms::resolve(&look);
                for gloves in equipment_gloves::GloveAppearance::ALL {
                    let mut p = Parts::default();
                    organic_forearm(&mut p.matte, arms.width, 1.0, arms.muscle, true, Vec3::ONE);
                    centaur_forearm_band(&mut p.satin, arms.width, arms.muscle);
                    let mut samples = Vec::new();
                    let lip = match gloves {
                        equipment_gloves::GloveAppearance::Old => 0.105,
                        equipment_gloves::GloveAppearance::Padded => 0.075,
                        equipment_gloves::GloveAppearance::Riding => 0.120,
                        equipment_gloves::GloveAppearance::Fencing => 0.140,
                    };
                    for y in [-0.3 + lip - 0.012, -0.3 + lip - 0.004] {
                        for i in 0..24 {
                            let a = (i as f32 + 0.37) * TAU / 24.0;
                            let out = Vec3::new(a.sin(), 0.0, a.cos());
                            let origin = Vec3::Y * y;
                            let band = p.satin.outer_surface(origin, out).expect("band support");
                            samples.push((origin, out, band));
                        }
                    }
                    let before = p.matte.surface_triangles().count();
                    equipment_gloves::emit_cuff(&mut p, gloves, Vec3::Y * -0.3, arms.width, 1.0);
                    let mut cuff_only = Builder::default();
                    for triangle in p.matte.surface_triangles().skip(before) {
                        cuff_only.tri(triangle, Vec3::ONE);
                    }
                    let mut inner_min = f32::INFINITY;
                    let mut inner_max = f32::NEG_INFINITY;
                    for (origin, out, band) in samples {
                        let cuff = cuff_only
                            .inner_surface(origin, out)
                            .expect("actual inner wall of overlapping glove cuff");
                        inner_min = inner_min.min((cuff - band).dot(out));
                        inner_max = inner_max.max((cuff - band).dot(out));
                        assert!(
                            (cuff - band).dot(out) > 0.001 * arms.width,
                            "{gloves:?} woman={woman} build={build}: inner cuff wall must remain outside band"
                        );
                    }
                    assert!(
                        inner_max <= 0.012 * arms.width,
                        "{gloves:?} woman={woman} build={build} excessive lip gap={inner_max}"
                    );
                    eprintln!("glove lip inner wall {gloves:?} woman={woman} build={build} gap_min={inner_min:.6} max={inner_max:.6}");
                }
            }
        }
    }

    #[test]
    fn centaur_forearm_band_follows_emitted_skin_without_large_gaps() {
        let mut worst = f32::NEG_INFINITY;
        for woman in [false, true] {
            for build in 0..3 {
                let look = Look::with_choice(
                    CreatureModel::Centaur,
                    17,
                    Some(Variant {
                        woman,
                        build,
                        ..default()
                    }),
                );
                let arms = super::super::super::anatomy::RiderArms::resolve(&look);
                let mut skin = Builder::default();
                organic_forearm(&mut skin, arms.width, 1.0, arms.muscle, true, Vec3::ONE);
                let mut band = Builder::default();
                centaur_forearm_band(&mut band, arms.width, arms.muscle);
                assert!(!skin.is_empty() && !band.is_empty());
                let mut minimum = f32::INFINITY;
                let mut maximum = f32::NEG_INFINITY;
                for y in [-0.24, -0.22, -0.20, -0.18, -0.16, -0.14] {
                    for i in 0..48 {
                        let a = (i as f32 + 0.37) * TAU / 48.0;
                        let out = Vec3::new(a.sin(), 0.0, a.cos());
                        let origin = Vec3::Y * y;
                        let bare = skin
                            .outer_surface(origin, out)
                            .expect("actual forearm skin");
                        let worn = band
                            .outer_surface(origin, out)
                            .expect("actual band circumference");
                        let gap = (worn - bare).dot(out);
                        minimum = minimum.min(gap);
                        maximum = maximum.max(gap);
                    }
                }
                eprintln!("forearm band woman={woman} build={build} width={} muscle={} gap_min={minimum:.6} max={maximum:.6}",arms.width,arms.muscle);
                worst = worst.max(maximum);
            }
        }
        assert!(
            worst <= 0.010,
            "forearm band must stay within10mm of actual emitted skin: {worst}"
        );
    }

    #[test]
    fn centaur_native_trim_preserves_band_geometry_and_mounts_the_clasp() {
        use bevy::mesh::VertexAttributeValues;
        let mut materials = Assets::<StandardMaterial>::default();
        let materials = crate::props::PropMaterials::new(&mut materials);
        let mut meshes = Assets::<Mesh>::default();
        for build in 0..3 {
            let look = Look::with_choice(
                CreatureModel::Centaur,
                17,
                Some(Variant {
                    woman: true,
                    build,
                    ..default()
                }),
            );
            let support = centaur_torso_support(&look);
            let mut plain = Parts::default();
            centaur_waist_belt_dyed(&mut plain, &support, LEATHER, None);
            let mut styled = Parts::default();
            centaur_waist_belt_dyed(&mut styled, &support, LEATHER, Some(GILT));
            assert!(plain.metal.is_empty());
            assert!(plain
                .satin
                .surface_triangles()
                .eq(styled.satin.surface_triangles()));
            let middle = Vec3::Y * ((CENTAUR_BELT_HEIGHTS.x + CENTAUR_BELT_HEIGHTS.y) * 0.5);
            let band = styled.satin.outer_surface(middle, Vec3::Z).unwrap();
            let points: Vec<_> = styled.metal.surface_triangles().flatten().collect();
            assert!(!points.is_empty());
            let near = points.iter().map(|p| p.z).fold(f32::INFINITY, f32::min);
            let far = points.iter().map(|p| p.z).fold(f32::NEG_INFINITY, f32::max);
            assert!(
                near <= band.z && far > band.z + 0.006,
                "clasp seated against rendered band"
            );
            assert!(points.iter().all(|p| support.distance(*p) > 0.0
                && (CENTAUR_BELT_HEIGHTS.x..=CENTAUR_BELT_HEIGHTS.y).contains(&p.y)));
            let plain = plain.finish(&mut meshes, &materials);
            let styled = styled.finish(&mut meshes, &materials);
            let colors = |model: &crate::props::Model| {
                let satin = model
                    .parts
                    .iter()
                    .find(|part| part.material == materials.satin())
                    .unwrap();
                let Some(VertexAttributeValues::Float32x4(colors)) = meshes
                    .get(&satin.mesh)
                    .unwrap()
                    .attribute(Mesh::ATTRIBUTE_COLOR)
                else {
                    panic!("band pigment")
                };
                colors.clone()
            };
            let (plain, styled) = (colors(&plain), colors(&styled));
            assert_eq!(plain.len(), styled.len(), "no added band geometry");
            assert!(
                plain.iter().zip(&styled).any(|(a, b)| a != b),
                "visible edging"
            );
            assert!(
                plain.iter().zip(&styled).any(|(a, b)| a == b),
                "retained leather field"
            );
        }
    }

    #[test]
    fn centaur_belt_mesh_clearance_and_authored_height_follow_actual_anatomy() {
        let mut width = [0.0f32; 2];
        for (sex, woman) in [false, true].into_iter().enumerate() {
            for build in 0..3 {
                let look = Look::with_choice(
                    CreatureModel::Centaur,
                    17,
                    Some(Variant {
                        woman,
                        build,
                        ..default()
                    }),
                );
                let support = centaur_torso_support(&look);
                let mut belt = Builder::default();
                centaur_waist_belt(&mut belt, &support);
                let mut low = f32::INFINITY;
                let mut high = f32::NEG_INFINITY;
                for tri in belt.surface_triangles() {
                    for at in [
                        tri[0],
                        tri[1],
                        tri[2],
                        (tri[0] + tri[1]) * 0.5,
                        (tri[1] + tri[2]) * 0.5,
                        (tri[2] + tri[0]) * 0.5,
                        (tri[0] + tri[1] + tri[2]) / 3.0,
                    ] {
                        let clearance = support.distance(at);
                        assert!(
                            (0.002..=0.0085).contains(&clearance),
                            "woman={woman} build={build} clearance={clearance} at={at:?}"
                        );
                        low = low.min(at.y);
                        high = high.max(at.y);
                        width[sex] = width[sex].max(at.x.abs());
                    }
                }
                assert!((low - 0.015).abs() < 1e-6 && (high - 0.055).abs() < 1e-6);
            }
        }
        assert!(
            width[1] < width[0] - 0.003,
            "female support's narrower waist must remain distinct"
        );
    }

    #[test]
    fn centaur_waist_belt_stays_close_to_actual_support() {
        let mut worst = f32::NEG_INFINITY;
        for woman in [false, true] {
            for build in 0..3 {
                let look = Look::with_choice(
                    CreatureModel::Centaur,
                    17,
                    Some(Variant {
                        woman,
                        build,
                        ..default()
                    }),
                );
                let support = centaur_torso_support(&look);
                let mut belt = Builder::default();
                centaur_waist_belt(&mut belt, &support);
                assert!(!belt.is_empty(), "positive emitted belt fixture");
                let mut maximum = f32::NEG_INFINITY;
                let mut minimum = f32::INFINITY;
                for y in [0.02, 0.035, 0.05] {
                    for i in 0..48 {
                        let angle = (i as f32 + 0.37) * TAU / 48.0;
                        let out = Vec3::new(angle.sin(), 0.0, angle.cos());
                        let center = Vec3::Y * y;
                        assert!(support.distance(center) < 0.0);
                        let (mut lo, mut hi) = (0.0, 0.4);
                        assert!(support.distance(center + out * hi) > 0.0);
                        for _ in 0..30 {
                            let mid = (lo + hi) * 0.5;
                            if support.distance(center + out * mid) > 0.0 {
                                hi = mid;
                            } else {
                                lo = mid;
                            }
                        }
                        let at = belt
                            .outer_surface(center, out)
                            .expect("closed belt circumference");
                        let gap = at.dot(out) - (lo + hi) * 0.5;
                        maximum = maximum.max(gap);
                        minimum = minimum.min(gap);
                    }
                }
                eprintln!("centaur belt woman={woman} build={build} radial_gap_min={minimum:.6} max={maximum:.6}");
                worst = worst.max(maximum);
            }
        }
        assert!(
            worst <= 0.012,
            "fitted belt must not float more than12mm from actual support: {worst}"
        );
    }
}
