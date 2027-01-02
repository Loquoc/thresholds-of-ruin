//! Resolved body dimensions shared by generation, garment fitting and motion.
//! Existing family recipes resolve linked build silhouettes here. Storybook
//! mesh scales enlarge masses separately from the body's joint landmarks.
use super::{J, Look, Plan, Style, Vec2, Vec3};

/// Canonical uncovered humanoid cranium, before the shared head presentation frame.
/// Sex and build currently vary the face below it, not this skull ellipsoid.
#[derive(Clone, Copy)]
pub(super) struct HumanoidCranium {
    pub center: Vec3,
    pub radii: Vec3,
}

impl HumanoidCranium {
    pub const STANDARD: Self = Self {
        center: Vec3::new(0.0, 0.182, -0.012),
        radii: Vec3::new(0.096, 0.102, 0.102),
    };

    pub fn brow_height(self) -> f32 {
        self.center.y + self.radii.y / 3.0
    }
}

/// The horned reptile recipes share rendered skull and articulated jaw dimensions.
/// Child pivots do not inherit the Storybook scale applied to a parent's mesh.
pub(super) struct ReptileHead {
    pub scale: Vec3,
    pub muzzle: f32,
}

impl ReptileHead {
    pub fn resolve(style: Style) -> Self {
        Self {
            scale: Vec3::splat(if style == Style::Dragon { 1.4 } else { 1.0 }),
            muzzle: if style == Style::Jabberwock {
                1.05
            } else {
                1.0
            },
        }
    }

    pub fn rendered_scale(&self) -> Vec3 {
        self.scale * storybook_part(Plan::Quadruped, J::Head)
    }

    pub fn hinge(&self) -> Vec3 {
        Vec3::new(0.0, -0.02, 0.02) * self.rendered_scale()
    }
}

/// Linked skull, jaw and floor dimensions for the two serpent recipes.
/// Mesh vertices scale about the skull; child pivots use the same dimensions.
pub(super) struct SerpentHead {
    pub scale: Vec3,
}

impl SerpentHead {
    pub fn resolve(style: Style) -> Self {
        Self {
            scale: if style == Style::Rattlesnake {
                Vec3::new(1.65, 1.45, 1.4)
            } else {
                Vec3::new(1.5, 1.45, 1.45)
            },
        }
    }

    pub fn hinge(&self) -> Vec3 {
        Vec3::new(0.0, -0.025, -0.025) * self.scale
    }

    pub fn tongue(&self) -> Vec3 {
        Vec3::new(0.0, -0.022, 0.205) * self.scale - self.hinge()
    }

    pub fn fangs(&self) -> Vec3 {
        Vec3::new(0.0, -0.010, 0.055 + 1.3f32.cos() * 0.11) * self.scale
    }

    pub fn ground(&self, roll: f32) -> f32 {
        // Support envelopes of the closed cranium, muzzle, jaw and brows.
        // Off-centre brows and a side fall need more than an upright jaw bound.
        let (sin, cos) = roll.sin_cos();
        let envelope = |x: f32, y: f32, rx: f32, ry: f32| {
            x.abs() * self.scale.x * sin.abs() - y * self.scale.y * cos
                + ((rx * self.scale.x * sin).powi(2) + (ry * self.scale.y * cos).powi(2)).sqrt()
        };
        envelope(0.0, 0.028, 0.095, 0.083)
            .max(envelope(0.0, 0.005, 0.074, 0.043))
            .max(envelope(0.0, -0.028, 0.076, 0.031))
            .max(envelope(0.06, 0.052, 0.03, 0.025))
            .max(envelope(0.055, 0.002, 0.05, 0.052))
            + 0.008
    }
}

/// Linked landmarks for a compact ground bird. Both the sculpt and support
/// solver use these vectors; changing leg proportions cannot leave the body
/// suspended at an unrelated height.
pub(super) struct BirdBody;

impl BirdBody {
    pub const HIP: Vec3 = Vec3::new(0.14, -0.1, 0.0);
    pub const UPPER: Vec3 = Vec3::new(0.0, -0.28, 0.07);
    pub const LOWER: Vec3 = Vec3::new(0.0, -0.34, -0.05);
    pub const ANKLE_HEIGHT: f32 = 0.04;
    pub const BODY_HEIGHT: f32 = Self::ANKLE_HEIGHT - Self::HIP.y - Self::UPPER.y - Self::LOWER.y;

    pub fn hip(side: f32) -> Vec3 {
        Vec3::new(Self::HIP.x * side, Self::HIP.y, Self::HIP.z)
    }
}

/// Where the head sits on the torso: just above the shoulder line.
pub(super) const NECK_SEAT: f32 = 0.535;

/// Equine fore/hind landmarks shared by the sculpt and both support paths.
/// Compactness comes from the cannon lengths, while the hock keeps its bend.
pub(super) struct EquineBody {
    pub breadth: f32,
}

impl EquineBody {
    pub const HIP_Y: f32 = -0.10;
    pub const ANKLE_HEIGHT: f32 = 0.078;
    pub const BODY_HEIGHT: f32 = Self::ANKLE_HEIGHT - Self::HIP_Y + 0.38 + 0.30;

    pub fn resolve(look: &Look) -> Self {
        Self {
            breadth: [0.96, 1.0, 1.07][look.v.build as usize],
        }
    }

    pub fn hip(&self, side: f32, front: bool) -> Vec3 {
        Vec3::new(
            side * if front { 0.15 } else { 0.16 } * self.breadth,
            Self::HIP_Y,
            if front { 0.32 } else { -0.34 },
        )
    }

    pub fn upper(front: bool) -> Vec3 {
        Vec3::new(0.0, -0.38, if front { 0.03 } else { -0.09 })
    }

    pub fn lower(front: bool) -> Vec3 {
        Vec3::new(0.0, -0.30, if front { 0.025 } else { 0.12 })
    }
}

pub(super) const HIP_SCALE: Vec3 = Vec3::new(1.10, 1.0, 1.08);
pub(super) const LIMB_SCALE: Vec3 = Vec3::new(1.12, 1.0, 1.12);
pub(super) const FOOT_SCALE: Vec3 = Vec3::new(1.22, 1.0, 1.22);
/// Storybook scale of the visible biped grip, shared with contact targets.
pub(super) const HAND_SCALE: f32 = 1.22;

/// Correlated silhouette changes around the unchanged average build. These
/// ratios describe one existing build choice, not independent random knobs.
#[derive(Clone, Copy)]
pub(super) struct BuildProfile {
    pub width: f32,
    pub shoulders: f32,
    pub waist: f32,
    pub hips: f32,
    pub muscle: f32,
}

impl BuildProfile {
    fn resolve(style: Style, build: u8) -> Self {
        // Stone and fur have deliberately separate mass/construction recipes.
        let i = if matches!(style, Style::Guardian | Style::Yeti) {
            1
        } else {
            build as usize
        };
        Self {
            width: [0.94, 1.0, 1.07][build as usize],
            shoulders: [0.94, 1.0, 1.08][i],
            waist: [0.92, 1.0, 1.04][i],
            hips: [0.96, 1.0, 1.07][i],
            muscle: [0.94, 1.0, 1.08][i],
        }
    }
}

pub(super) fn storybook_part(plan: Plan, joint: J) -> Vec3 {
    match joint {
        J::Head => match plan {
            Plan::Bird => Vec3::new(1.25, 1.16, 1.25),
            Plan::Quadruped => Vec3::new(1.18, 1.12, 1.18),
            _ => Vec3::new(1.18, 1.15, 1.16),
        },
        J::Torso | J::Hips => HIP_SCALE,
        J::Body => Vec3::new(1.12, 1.0, 1.10),
        J::ArmL | J::ArmR | J::ForeL | J::ForeR => LIMB_SCALE,
        J::LegL | J::LegR | J::ShinL | J::ShinR => LIMB_SCALE,
        J::FootL | J::FootR => FOOT_SCALE,
        J::FL | J::FR | J::BL | J::BR | J::FLs | J::FRs | J::BLs | J::BRs => {
            Vec3::new(1.16, 1.0, 1.16)
        }
        J::Neck => Vec3::new(1.08, 1.0, 1.08),
        _ => Vec3::ONE,
    }
}

/// Shared limits of the Salamander's articulated back. Garment fitting
/// consumes these same motion amplitudes to reserve the swept tail opening.
pub(super) mod salamander_motion {
    pub const CHEST_BREATH: f32 = 0.021;
    pub const CHEST_HIT: f32 = 0.169;
    pub const CHEST_GATHER: f32 = 0.163;
    pub const CHEST_YAW: f32 = 0.13;
    pub const TAIL_IDLE: f32 = 0.197;
    pub const TAIL_TRAVEL: f32 = 0.26;
    pub const TAIL_GATHER: f32 = 0.34;
    pub const TAIL_HIT: f32 = 0.29;
    pub const CHEST_PITCH_LIMIT: f32 = CHEST_BREATH
        + if CHEST_HIT > CHEST_GATHER {
            CHEST_HIT
        } else {
            CHEST_GATHER
        };
    pub const TAIL_YAW_LIMIT: f32 = TAIL_IDLE
        + TAIL_TRAVEL
        + if TAIL_GATHER > TAIL_HIT {
            TAIL_GATHER
        } else {
            TAIL_HIT
        };
}

/// Compact support samples of a rendered rigid part in its joint frame.
#[derive(Clone)]
pub(super) struct JointFloorSupport {
    pub joint: J,
    /// Parent joint index in the authored rigid hierarchy.
    pub parent: Option<usize>,
    pub points: Vec<Vec3>,
}

/// The middle of the hound's short, shared ruff-to-skull attachment.
pub(super) fn hound_ruff_pivot(side: f32) -> Vec3 {
    Vec3::new(side * 0.135, 0.163, 0.34)
}

/// A rigid suspended ornament and a spherical support, with the mount and
/// support joints sharing a local parent frame. Definitions come from the
/// emitted anatomy and accessory recipe rather than animation magic numbers.
#[derive(Clone, Copy)]
pub(super) struct PendantContact {
    pub joint: J,
    pub mount: J,
    pub support: J,
    pub center: Vec3,
    pub radius: f32,
    pub support_radius: f32,
}

pub(super) const BILE_SHOULDER_RADIUS: f32 = 0.191;
pub(super) const HORN_WEIGHT_DROP: f32 = 0.218;
pub(super) const HORN_WEIGHT_SPIKE_TIP: f32 = 0.117;

/// One connected anatomical mass, shared by sculpting and garment contact.
#[derive(Clone, Copy)]
pub(super) struct LimbMass {
    pub center: Vec3,
    pub radii: Vec3,
}

impl LimbMass {
    /// Conservative positive level of the ellipsoid's approximate distance.
    pub fn level_radii(self, margin: f32) -> Vec3 {
        self.radii * (1.0 + margin / self.radii.min_element())
    }
}

/// The Aquator's broad outer haunch is also its support when lying on a flank.
pub(super) fn aquator_haunch(side: f32) -> LimbMass {
    LimbMass {
        center: Vec3::new(side * 0.245, -0.035, -0.22),
        radii: Vec3::new(0.17, 0.18, 0.22),
    }
}

/// Four broad masses establish upper attachment, muscle, distal taper and knee.
#[derive(Clone, Copy)]
pub(super) struct LimbContour {
    pub masses: [LimbMass; 4],
    pub blend: f32,
}

impl LimbContour {
    pub fn margin(self) -> f32 {
        self.blend * (self.masses.len() - 1) as f32 * 0.25
    }
}

/// A limb contour shared by the sculpt and its fitting proxies.
/// Ordinary limbs retain the tapered core and belly; authored contours use masses.
#[derive(Clone, Copy)]
pub(super) struct LimbShape {
    pub length: f32,
    pub radius_top: f32,
    pub radius_bottom: f32,
    pub belly: Vec3,
    pub belly_center: Vec3,
    pub contour: Option<LimbContour>,
}

impl LimbShape {
    pub const BELLY_BLEND: f32 = 0.03;

    pub fn new(length: f32, radius_top: f32, radius_bottom: f32, belly: f32, forward: f32) -> Self {
        Self {
            length,
            radius_top,
            radius_bottom,
            belly: Vec3::new(belly, length * 0.32, belly * 1.05),
            belly_center: Vec3::new(0.0, -length * 0.35, forward),
            contour: None,
        }
    }

    fn with_thigh_contour(mut self, build: f32, muscle: f32) -> Self {
        let length = self.length;
        self.contour = Some(LimbContour {
            masses: [
                LimbMass {
                    center: Vec3::new(0.0, -length * 0.06, -0.002),
                    radii: Vec3::new(0.080 * build, length * 0.24, 0.090 * build),
                },
                LimbMass {
                    center: Vec3::new(0.0, -length * 0.35, 0.008),
                    radii: Vec3::new(
                        0.092 * build * muscle,
                        length * 0.45,
                        0.087 * build * muscle,
                    ),
                },
                LimbMass {
                    center: Vec3::new(0.0, -length * 0.66, 0.0),
                    radii: Vec3::new(0.074 * build, length * 0.36, 0.061 * build),
                },
                LimbMass {
                    center: Vec3::new(0.0, -length * 0.965, 0.008),
                    radii: Vec3::new(0.054 * build, length * 0.17, 0.052 * build),
                },
            ],
            blend: 0.012,
        });
        self
    }

    pub fn mesh_bounds(self, padding: f32) -> (Vec3, Vec3) {
        if let Some(contour) = self.contour {
            let mut low = Vec3::splat(f32::INFINITY);
            let mut high = Vec3::splat(f32::NEG_INFINITY);
            for mass in contour.masses {
                let radii = mass.level_radii(contour.margin()) + Vec3::splat(padding);
                low = low.min(mass.center - radii);
                high = high.max(mass.center + radii);
            }
            (low, high)
        } else {
            // The belly is offset and need not be circular. A radius around the
            // limb axis can clip its back even when the old voxel phase hides
            // that clipping. Bound both component fields before adding padding.
            let blend = if self.belly.x > 0.0 {
                Self::BELLY_BLEND * 0.25
            } else {
                0.0
            };
            let top = Vec3::splat(self.radius_top + blend);
            let bottom = Vec3::splat(self.radius_bottom + blend);
            let end = Vec3::NEG_Y * self.length;
            let mut low = (-top).min(end - bottom);
            let mut high = top.max(end + bottom);
            if self.belly.x > 0.0 {
                // Smooth min can grow the union by blend. Scaling the
                // ellipsoid by its smallest radius conservatively encloses it.
                let radii = self.belly * (1.0 + blend / self.belly.min_element());
                low = low.min(self.belly_center - radii);
                high = high.max(self.belly_center + radii);
            }
            (low - Vec3::splat(padding), high + Vec3::splat(padding))
        }
    }
}

/// A constructed shoe last in ankle-local coordinates. Shaft height belongs to
/// BootShape; this last preserves the common supporting sole height.
#[derive(Clone, Copy)]
pub(super) struct BootLast {
    pub build: f32,
    pub heeled: bool,
}

#[derive(Clone, Copy)]
pub(super) struct BootSection {
    pub z: f32,
    pub width: f32,
    pub bottom: f32,
    pub top: f32,
    pub height: f32,
}

impl BootLast {
    pub const FLOOR: f32 = -0.077;

    pub fn sections(self) -> [BootSection; 7] {
        let z = [-0.075, -0.055, 0.0, 0.065, 0.12, 0.17, 0.195];
        let width = [0.006, 0.047, 0.055, 0.062, 0.060, 0.045, 0.006];
        let height = [0.014, 0.062, 0.080, 0.068, 0.038, 0.030, 0.012];
        let bottom = if self.heeled {
            [-0.038, -0.038, -0.032, -0.044, -0.077, -0.077, -0.073]
        } else {
            [-0.074, -0.077, -0.077, -0.077, -0.077, -0.075, -0.071]
        };
        std::array::from_fn(|i| BootSection {
            z: z[i] * self.build,
            width: width[i] * self.build * if self.heeled { 0.95 } else { 1.0 },
            bottom: bottom[i],
            top: bottom[i] + 0.012,
            height: height[i],
        })
    }

    /// Conservative contact ellipsoids cover the constructed sole, counter and
    /// heel; bare feet continue to use their anatomical envelope.
    pub fn contacts(self) -> [(Vec3, Vec3); 3] {
        let b = self.build;
        [
            (
                Vec3::new(0.0, -0.015, -0.028 * b),
                Vec3::new(0.09 * b, 0.09, 0.095 * b),
            ),
            (
                Vec3::new(0.0, -0.020, 0.055 * b),
                Vec3::new(0.10 * b, 0.10, 0.14 * b),
            ),
            (
                Vec3::new(0.0, -0.040, 0.143 * b),
                Vec3::new(0.09 * b, 0.065, 0.075 * b),
            ),
        ]
    }
}

/// Standard boot dimensions are a fitted outfit choice, separate from anatomy.
#[derive(Clone, Copy)]
pub(super) struct BootShape {
    pub top: f32,
    pub bottom: f32,
    pub radius_top: f32,
    pub radius_bottom: f32,
    pub cuff_radius: f32,
    pub cuff_thickness: f32,
    // Existing point-sampling envelope, distinct from the authored shaft.
    pub sample_radius_top: f32,
    pub sample_radius_bottom: f32,
}

impl BootShape {
    pub fn fitted(build: f32, top: f32) -> Self {
        Self {
            top,
            bottom: -0.42,
            radius_top: 0.073 * build,
            radius_bottom: 0.064 * build,
            cuff_radius: 0.075 * build,
            cuff_thickness: 0.016,
            sample_radius_top: 0.078 * build,
            sample_radius_bottom: 0.067 * build,
        }
    }
}

/// Humanoid arms on an equine rider retain their joint reach while sharing
/// the same correlated width and muscle profile as other organic bodies.
#[derive(Clone, Copy)]
pub(super) struct RiderArms {
    pub width: f32,
    pub muscle: f32,
    pub reach: f32,
}

impl RiderArms {
    pub fn resolve(look: &Look) -> Self {
        let mut profile = BuildProfile::resolve(look.style, look.v.build);
        if !look.v.woman {
            profile.muscle *= match look.model {
                super::CreatureModel::HornedReaper => 1.24,
                super::CreatureModel::DarkAngel => 1.12,
                _ => 1.,
            };
        }
        Self {
            width: profile.width * if look.v.woman { 0.9 } else { 1.0 },
            muscle: profile.muscle,
            reach: if look.v.woman { 0.215 } else { 0.24 } * profile.shoulders,
        }
    }
}

/// Resolved once per biped. Outfit palettes, coverage and motion choices stay
/// in their recipes; changing those does not require reconstructing anatomy.
#[derive(Clone, Copy)]
pub(super) struct HumanoidBody {
    /// A skeletal wearer has its own load-bearing surface, not flesh
    /// disguised by a particular costume.
    pub skeletal: bool,
    pub woman: bool,
    pub build: f32,
    pub profile: BuildProfile,
    pub shoulders: f32,
    pub waist: f32,
    pub hips_width: f32,
    pub arm_length: f32,
    pub hips: Vec3,
    pub torso: Vec3,
    pub head: Vec3,
    pub hand: Vec3,
    pub thigh: LimbShape,
    pub shin: LimbShape,
    /// Existing rounded terminal-foot primitives, in ankle-local coordinates.
    /// Stone feet and furry claw additions keep their family recipes; this
    /// does not define arbitrary footwear or armor compatibility.
    pub feet: [(Vec3, Vec3); 3],
    /// A woman's chest, fitted to this rib cage; garments cut from it.
    pub bust: Option<Bust>,
}

/// How a chest's volume sits on the rib cage. Contour is independent of
/// volume, root spacing and build: the same volume can be broad and shallow
/// or narrow and projected.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum BustContour {
    /// Balanced upper slope and lower fullness.
    Round,
    /// A wide footprint with modest forward projection and open sternum.
    Broad,
    /// A narrower footprint with more forward projection.
    Projected,
    /// Weight sits lower: a long upper slope above a fuller lower contour.
    Relaxed,
    /// A fuller upper contour above the same attachment.
    UpperFull,
    /// A gently tapering cone, wide-set, with little upper fullness.
    Tapered,
}

/// Shape factors a contour applies to any volume.
struct ContourShape {
    /// Lower mass width and depth.
    width: f32,
    depth: f32,
    /// How far the fullest point sits below its usual height, in fold drops.
    low: f32,
    /// Fullness of the upper slope, 0 a straight ramp to 1 well rounded.
    upper: f32,
    /// Root spacing and attachment footprint.
    spacing: f32,
    footprint: f32,
}

impl BustContour {
    pub const FAMILIES: [Self; 6] = [
        Self::Round,
        Self::Broad,
        Self::Projected,
        Self::Relaxed,
        Self::UpperFull,
        Self::Tapered,
    ];

    fn shape(self) -> ContourShape {
        let (width, depth, low, upper, spacing, footprint) = match self {
            Self::Round => (1.0, 1.0, 0.0, 0.5, 1.0, 1.0),
            Self::Broad => (1.12, 0.66, 0.1, 0.3, 1.1, 1.3),
            Self::Projected => (0.82, 1.32, 0.0, 0.45, 0.95, 0.84),
            Self::Relaxed => (1.06, 0.86, 1.5, 0.1, 1.05, 1.06),
            Self::UpperFull => (1.0, 1.04, -0.8, 1.25, 1.0, 1.0),
            Self::Tapered => (0.88, 0.95, 0.3, 0.1, 1.1, 1.1),
        };
        ContourShape {
            width,
            depth,
            low,
            upper,
            spacing,
            footprint,
        }
    }
}

/// A kind's typical chest: individuals vary about it.
#[derive(Clone, Copy, Debug)]
pub(crate) struct BustProfile {
    /// 0 very small to 1 very large.
    pub volume: f32,
    pub contour: BustContour,
}

impl BustProfile {
    pub fn of(style: Style) -> Self {
        use BustContour::*;
        let (volume, contour) = match style {
            Style::Vampire => (0.58, UpperFull),
            Style::Nymph => (0.62, UpperFull),
            Style::Medusa => (0.6, Projected),
            Style::Centaur => (0.55, Projected),
            Style::Orc => (0.68, Broad),
            Style::Troll => (0.72, Relaxed),
            Style::Hobgoblin => (0.42, Broad),
            Style::Zombie => (0.36, Relaxed),
            Style::Leprechaun => (0.3, Tapered),
            Style::Phantom | Style::Wraith => (0.46, Relaxed),
            _ => (0.46, Round),
        };
        Self { volume, contour }
    }
}

/// One woman's chest, in torso coordinates before the Storybook part scale,
/// for her right side (+x); the left mirrors it. Each side is one form
/// attached across the rib cage: a broad base, an upper slope from high on
/// the chest wall and a lower fullness, never a ball set on the chest.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Bust {
    pub contour: BustContour,
    /// 0 very small to about 1.15 very large.
    pub volume: f32,
    /// Centre of each side's attachment across the chest wall.
    pub root: f32,
    /// Half-width of that attachment.
    pub footprint: f32,
    /// Where the upper slope leaves the chest wall, and the fold beneath.
    pub top: f32,
    pub fold: f32,
    /// The lower fullness: centre and radii.
    pub center: Vec3,
    pub radii: Vec3,
    /// Radius of the upper slope where it leaves the chest wall, and the
    /// centre it leaves from, set just inside the wall.
    pub slope: f32,
    pub slope_start: Vec3,
    /// Linear radius scales of the resolved side volumes, left then right.
    /// The cube roots are invariant for this body; coverage, pigment and
    /// fitting queries should not recompute them at every point.
    side_radius_scales: [f32; 2],
    /// The chest it is fitted to.
    pub wall: ChestWall,
}

/// The rib cage and upper chest a form is fitted to: the two supports of a
/// torso sculpt, as centre and radii. Any torso recipe can describe its own.
#[derive(Clone, Copy, Debug)]
pub(crate) struct ChestWall {
    pub ribs: (Vec3, Vec3),
    pub upper: (Vec3, Vec3),
}

impl ChestWall {
    /// A biped's, for shoulders already scaled by build.
    pub fn biped(build: f32, sh: f32) -> Self {
        Self {
            ribs: (
                Vec3::new(0.0, 0.29, -0.014),
                Vec3::new(0.183 * sh, 0.175, 0.119 * build),
            ),
            upper: (
                Vec3::new(0.0, 0.385, -0.047 * build),
                Vec3::new(0.18 * sh, 0.125, 0.09 * build),
            ),
        }
    }

    /// How far forward the bare chest lies at a point across it.
    pub fn front(&self, x: f32, y: f32) -> f32 {
        let ellipse = |(c, r): (Vec3, Vec3)| {
            let t = ((x - c.x) / r.x).powi(2) + ((y - c.y) / r.y).powi(2);
            c.z + r.z * (1.0 - t.min(1.0)).sqrt()
        };
        ellipse(self.ribs).max(ellipse(self.upper))
    }
}

/// Bare torso primitives and attachment landmarks, before presentation scaling.
/// Clothing chooses its own paths and coverage; the anatomy owns their dimensions.
#[derive(Clone, Copy, Debug)]
pub(super) struct TorsoCoreProfile {
    pub waist: (Vec3, Vec3),
    pub chest: ChestWall,
    /// Arm seat, not the lateral edge of a garment or the moving deltoid.
    pub shoulder: Vec3,
}

impl TorsoCoreProfile {
    pub fn biped(body: HumanoidBody) -> Self {
        let b = body.build;
        let sh = body.shoulders * b;
        let w = body.waist * b;
        let mut chest = ChestWall::biped(b, sh);
        // The torso's rib envelope can follow a wider waist. The Bust keeps
        // its original ChestWall based on shoulders alone; do not broaden it.
        chest.ribs.1.x = 0.183 * sh.max(w);
        Self {
            waist: (
                Vec3::new(0.0, 0.075, -0.004),
                Vec3::new(0.15 * w, 0.115, 0.108 * b),
            ),
            chest,
            shoulder: Vec3::new(0.25 * sh, 0.5, 0.0),
        }
    }

    pub fn centaur(look: &Look) -> Self {
        let w = if look.v.woman { 0.88 } else { 1.0 };
        Self {
            waist: (Vec3::new(0.0, 0.1, 0.0), Vec3::new(0.15 * w, 0.14, 0.12)),
            chest: ChestWall {
                ribs: (Vec3::new(0.0, 0.3, 0.005), Vec3::new(0.2 * w, 0.17, 0.13)),
                upper: (Vec3::new(0.0, 0.44, -0.01), Vec3::new(0.2 * w, 0.1, 0.11)),
            },
            shoulder: Vec3::new(RiderArms::resolve(look).reach, 0.48, 0.0),
        }
    }

    /// Upper chest station, shared with the actual torso support primitive.
    /// Necklace recipes own the drop from this collarbone-height landmark.
    pub fn upper_chest_anchor(self) -> Vec3 {
        self.chest.upper.0 + Vec3::Y * self.chest.upper.1.y
    }

    pub fn shoulder_seat(self, side: f32) -> Vec3 {
        Vec3::new(side * self.shoulder.x, self.shoulder.y, self.shoulder.z)
    }

    /// Pattern-plane anchors. Depth is fitted to the actual clothing support,
    /// including asymmetric bust contours, rather than a generic chest plane.
    pub fn chest_anchor(self, lateral: f32) -> Vec2 {
        self.chest.ribs.0.truncate() + Vec2::X * (lateral * self.chest.ribs.1.x)
    }

    pub fn waist_anchor(self, lateral: f32) -> Vec2 {
        self.waist.0.truncate() + Vec2::X * (lateral * self.waist.1.x)
    }
}

/// The front of a biped's bare chest at a point across it.
pub(crate) fn chest_wall(build: f32, sh: f32, x: f32, y: f32) -> f32 {
    ChestWall::biped(build, sh).front(x, y)
}

impl Bust {
    /// Fit her chest to a chest wall, for shoulders before build scaling.
    pub fn resolve(
        style: Style,
        v: super::Variant,
        build: f32,
        shoulders: f32,
        wall: ChestWall,
    ) -> Self {
        let profile = BustProfile::of(style);
        let contour = match v.bust_form.checked_sub(3) {
            None => profile.contour,
            Some(k) => BustContour::FAMILIES[k as usize % BustContour::FAMILIES.len()],
        };
        let volume = (profile.volume + (v.bust as f32 - 2.0) * 0.2).clamp(0.03, 1.2);
        let s = contour.shape();
        let b = build;
        let sh = shoulders * build;
        // Larger volumes carry their weight lower on the same rib cage.
        let drop = 0.012 + 0.02 * volume;
        let fold = 0.292 - drop * (0.6 + s.low).max(0.15);
        let r = (0.044 + 0.05 * volume) * b;
        let mut radii = Vec3::new(r * s.width, r * 0.92, r * s.depth);
        let projection = (0.033 + 0.082 * volume) * b * s.depth.sqrt();
        let fullest = fold + radii.y * 0.95;
        let root = 0.074 * sh * s.spacing;
        // The fullness turns slightly outward, following the rib cage, but
        // never overhangs its side: a broad form spreads across the chest.
        let x = root + 0.25 * projection;
        radii.x = radii.x.min(wall.ribs.1.x * 0.92 - x);
        let center = Vec3::new(x, fullest, wall.front(x, fullest) + projection - radii.z);
        let lean = match v.bust_lean {
            1 => [1.05, 0.95],
            2 => [0.95, 1.05],
            _ => [1.0, 1.0],
        };
        let top = 0.445;
        let slope = (0.012 + 0.022 * s.upper) * b * (0.7 + 0.6 * volume);
        let start = Vec2::new(root * 0.92, top - 0.02);
        Self {
            contour,
            volume,
            root,
            footprint: (0.068 + 0.026 * volume) * b * s.footprint,
            top,
            fold,
            center,
            radii,
            slope,
            slope_start: start.extend(wall.front(start.x, start.y) - slope * 0.75),
            side_radius_scales: lean.map(f32::cbrt),
            wall,
        }
    }

    /// The lower fullness of one side (-1 left, 1 right), grown outward.
    pub fn mass(&self, side: f32, grow: f32) -> (Vec3, Vec3) {
        let c = self.center;
        let radii = self.radii * self.side_radius_scales[usize::from(side > 0.0)];
        // A fuller side sits a little lower, its front kept on the same wall.
        let y = c.y - (radii.y - self.radii.y);
        let z = c.z + (radii.z - self.radii.z) * 0.5;
        (Vec3::new(side * c.x, y, z), radii + Vec3::splat(grow))
    }

    /// The fullest, most forward point of one side.
    pub fn apex(&self, side: f32) -> Vec3 {
        let (c, r) = self.mass(side, 0.0);
        c + Vec3::Z * r.z
    }
}

/// A centaur woman's chest, fitted to the rider's own rib cage.
pub(super) fn centaur_bust(look: &Look) -> Option<Bust> {
    look.v.woman.then(|| {
        let wall = TorsoCoreProfile::centaur(look).chest;
        Bust::resolve(Style::Centaur, look.v, 1.0, wall.ribs.1.x / 0.183, wall)
    })
}

impl HumanoidBody {
    pub fn resolve(look: &Look) -> Self {
        let profile = BuildProfile::resolve(look.style, look.v.build);
        let build = match look.style {
            _ if look.model == super::CreatureModel::Giant => 1.22,
            _ if look.model == super::CreatureModel::Imp => 1.14,
            _ if look.model == super::CreatureModel::Goblin => 0.88,
            _ if look.model == super::CreatureModel::HornedReaper => 1.16,
            Style::Guardian => 1.4,
            Style::Yeti => 1.45,
            Style::Hobgoblin => 1.08,
            Style::Zombie => 0.92,
            Style::Vampire => 0.9,
            Style::Caster | Style::Scout => 0.92,
            Style::Orc => 1.16,
            Style::Troll => 1.26,
            Style::Leprechaun | Style::Nymph | Style::Medusa => 0.95,
            Style::Phantom | Style::Wraith => 0.9,
            _ => 1.0,
        } * profile.width;
        let (shoulders, waist, hips_width): (f32, f32, f32) = if look.v.woman {
            // Her own figure narrows the waist against fuller hips, or not.
            // Her kind leans the roll toward its typical figure.
            let lean: i8 = match look.style {
                Style::Nymph | Style::Vampire | Style::Medusa => 1,
                Style::Orc | Style::Troll | Style::Hobgoblin => -1,
                _ => 0,
            };
            let f = (look.v.figure.min(2) as i8 + lean).clamp(0, 2) as usize;
            (
                0.9,
                0.75 * [1.08, 1.0, 0.91][f],
                1.12 * [0.96, 1.0, 1.03][f],
            )
        } else {
            (1.04, 0.94, 1.0)
        };
        // Study proportions belong to the wearer. Belts, leg roots and the
        // shirt support all need the same frame even after changing outfits.
        use super::CreatureModel::{DarkAngel, DarkElf, Drider, Fairy, Giant, HornedReaper};
        let (waist, hips_width, shoulders) = if look.v.woman {
            match look.model {
                Giant => (waist * 0.93, hips_width * 1.075, shoulders * 1.05),
                HornedReaper => (waist * 0.89, hips_width * 1.09, shoulders * 1.04),
                DarkAngel | DarkElf => (waist * 0.88, hips_width * 1.065, shoulders),
                Fairy => (waist * 0.9, hips_width * 1.045, shoulders * 0.98),
                Drider => (waist * 0.91, hips_width, shoulders),
                _ => (waist, hips_width, shoulders),
            }
        } else {
            match look.model {
                HornedReaper => (waist * 0.91, hips_width, shoulders * 1.13),
                DarkAngel => (waist * 0.9, hips_width, shoulders * 1.085),
                _ => (waist, hips_width, shoulders),
            }
        };
        // Pelvic breadth places the femurs; it does not multiply muscle volume.
        // Lean, sturdy and muscular thighs follow their own build profile so a
        // feminine pelvis does not inflate the whole upper leg.
        let thigh_belly = 0.092 * build * profile.muscle;
        let (shoulders, waist, hips_width) = (
            shoulders * profile.shoulders,
            waist * profile.waist,
            hips_width * profile.hips,
        );
        let arm_length = match look.style {
            _ if matches!(
                look.model,
                super::CreatureModel::Giant | super::CreatureModel::Imp
            ) =>
            {
                1.15
            }
            Style::Yeti => 1.25,
            // Trolls' long arms hang to their knees.
            Style::Troll => 1.18,
            _ => 1.0,
        };
        let organic_legs = look.v.woman && !matches!(look.style, Style::Guardian | Style::Yeti);
        Self {
            skeletal: look.model == super::CreatureModel::Skeleton,
            woman: look.v.woman,
            build,
            profile,
            shoulders,
            waist,
            hips_width,
            arm_length,
            hips: Vec3::Y
                * if look.model == super::CreatureModel::Drider {
                    0.797
                } else {
                    0.95
                },
            torso: Vec3::Y * 0.06,
            // The head sits close on the shoulders on a short neck, as on
            // the concept sheets, not raised on a stalk.
            head: Vec3::Y * NECK_SEAT,
            hand: Vec3::Y
                * if look.style == Style::Guardian {
                    -0.38
                } else {
                    -0.31 * arm_length
                },
            // A restrained upper-leg transition flows from the pelvis into
            // the shared muscle taper and a clearly narrower knee.
            thigh: {
                let shape = LimbShape::new(
                    0.44,
                    0.088 * build * if look.v.woman { 1.02 } else { 1.0 },
                    0.06 * build,
                    thigh_belly,
                    0.008,
                );
                if organic_legs {
                    shape.with_thigh_contour(build, profile.muscle)
                } else {
                    shape
                }
            },
            shin: if look.v.woman {
                LimbShape::new(
                    0.4,
                    (if organic_legs { 0.056 } else { 0.062 }) * build,
                    0.042 * build,
                    0.07 * build,
                    -0.016,
                )
            } else {
                LimbShape::new(0.4, 0.062 * build, 0.048 * build, 0.068 * build, -0.014)
            },
            feet: [
                (
                    Vec3::new(0.0, -0.025, 0.05 * build),
                    Vec3::new(0.062, 0.042, 0.11) * build,
                ),
                (
                    Vec3::new(0.0, -0.04, 0.13 * build),
                    Vec3::new(0.058, 0.03, 0.055) * build,
                ),
                (
                    Vec3::new(0.0, -0.068, 0.06 * build),
                    Vec3::new(0.064, 0.008, 0.13) * build,
                ),
            ],
            bust: (look.v.woman && !matches!(look.style, Style::Guardian | Style::Yeti)).then(
                || {
                    Bust::resolve(
                        look.style,
                        look.v,
                        build,
                        shoulders,
                        ChestWall::biped(build, shoulders * build),
                    )
                },
            ),
        }
    }

    /// The socket belongs to the anatomy, not the size of its current glove.
    pub fn grip_scale(self) -> f32 {
        if self.skeletal { 1.0 } else { HAND_SCALE }
    }

    pub fn pelvis_radii(self) -> Vec3 {
        // Her seat is rounder, front to back.
        let depth = if self.woman { 0.14 } else { 0.13 };
        Vec3::new(0.17 * self.hips_width, 0.12, depth) * self.build
    }

    pub fn leg_root(self, side: f32) -> Vec3 {
        Vec3::new(side * 0.095 * self.build * self.hips_width, -0.02, 0.0)
    }

    pub fn shoulder(self, side: f32) -> Vec3 {
        TorsoCoreProfile::biped(self).shoulder_seat(side)
    }

    pub fn elbow(self) -> Vec3 {
        Vec3::Y * -0.3 * self.arm_length
    }

    pub fn knee(self) -> Vec3 {
        Vec3::Y * -self.thigh.length
    }

    pub fn ankle(self) -> Vec3 {
        Vec3::Y * -self.shin.length
    }
}

#[cfg(test)]
mod torso_core_tests {
    use super::super::{CreatureModel, Variant};
    use super::*;
    use bevy::prelude::default;

    fn reference_mass(bust: &Bust, volumes: [f32; 2], side: f32, grow: f32) -> (Vec3, Vec3) {
        let r = bust.radii * volumes[usize::from(side > 0.0)].cbrt();
        let c = bust.center;
        (
            Vec3::new(
                side * c.x,
                c.y - (r.y - bust.radii.y),
                c.z + (r.z - bust.radii.z) * 0.5,
            ),
            r + Vec3::splat(grow),
        )
    }

    #[test]
    fn resolved_bust_radius_scales_preserve_exact_mass_and_growth() {
        for model in [
            CreatureModel::Human,
            CreatureModel::Nymph,
            CreatureModel::DarkElf,
            CreatureModel::DarkAngel,
            CreatureModel::Drider,
        ] {
            for build in 0..3 {
                for lean in 0..3 {
                    let volumes = match lean {
                        1 => [1.05, 0.95],
                        2 => [0.95, 1.05],
                        _ => [1.0, 1.0],
                    };
                    for form in 0..8 {
                        let look = Look::with_choice(
                            model,
                            42,
                            Some(Variant {
                                woman: true,
                                build,
                                bust_lean: lean,
                                bust_form: form,
                                ..default()
                            }),
                        );
                        let bust = HumanoidBody::resolve(&look).bust.unwrap();
                        for side in [-1.0, -0.5, 0.0, 0.5, 1.0] {
                            for grow in [-0.01, 0.0, 0.015, 0.04] {
                                assert_eq!(
                                    bust.mass(side, grow),
                                    reference_mass(&bust, volumes, side, grow)
                                );
                            }
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn profile_repeated_resolved_side_mass_queries() {
        if !crate::props::profile_builds() {
            return;
        }
        use std::{hint::black_box, time::Instant};
        let look = Look::with_choice(
            CreatureModel::DarkElf,
            42,
            Some(Variant {
                woman: true,
                bust_lean: 1,
                ..default()
            }),
        );
        let bust = HumanoidBody::resolve(&look).bust.unwrap();
        let volumes = [1.05, 0.95];
        let run = |cached: bool| {
            let start = Instant::now();
            for i in 0..500_000 {
                let side = black_box(if i & 1 == 0 { -1.0 } else { 1.0 });
                let grow = black_box((i % 5) as f32 * 0.005);
                let bust = black_box(&bust);
                let mass = if cached {
                    bust.mass(side, grow)
                } else {
                    reference_mass(bust, black_box(volumes), side, grow)
                };
                black_box(mass);
            }
            start.elapsed().as_secs_f64() * 1000.0
        };
        for i in 0..5 {
            let (reference, prepared) = if i & 1 == 0 {
                (run(false), run(true))
            } else {
                let prepared = run(true);
                (run(false), prepared)
            };
            println!("side_mass_profile reference_ms={reference:.3} prepared_ms={prepared:.3}");
        }
    }

    #[test]
    fn torso_core_landmarks_track_real_body_dimensions_and_keep_dimorphism() {
        for model in [
            CreatureModel::Human,
            CreatureModel::Nymph,
            CreatureModel::Centaur,
        ] {
            for woman in [false, true] {
                for build in 0..=2 {
                    let look = Look::with_choice(
                        model,
                        17,
                        Some(Variant {
                            woman,
                            build,
                            ..default()
                        }),
                    );
                    let body = HumanoidBody::resolve(&look);
                    let core = if model == CreatureModel::Centaur {
                        TorsoCoreProfile::centaur(&look)
                    } else {
                        TorsoCoreProfile::biped(body)
                    };
                    assert!(core.shoulder.x > core.waist.1.x);
                    assert!(core.shoulder.y > core.chest.ribs.0.y);
                    assert!(core.chest.ribs.0.y > core.waist.0.y);
                    assert_eq!(core.shoulder_seat(-1.0).x, -core.shoulder_seat(1.0).x);
                    assert_eq!(core.waist_anchor(0.0), core.waist.0.truncate());
                    assert_eq!(core.chest_anchor(1.0).x, core.chest.ribs.1.x);
                    if model == CreatureModel::Centaur {
                        assert_eq!(core.shoulder.x, RiderArms::resolve(&look).reach);
                        assert!((core.waist.1.x - if woman { 0.132 } else { 0.15 }).abs() < 1e-6);
                        if let Some(bust) = centaur_bust(&look) {
                            assert_eq!(bust.wall.ribs, core.chest.ribs);
                            assert_eq!(bust.wall.upper, core.chest.upper);
                        }
                    } else {
                        assert_eq!(core.shoulder_seat(1.0), body.shoulder(1.0));
                        assert!((core.waist.1.x - 0.15 * body.waist * body.build).abs() < 1e-6);
                        let sculpt = super::super::geometry::torso_shape(body, None, true);
                        // The actual emitted support contains the waist and rib
                        // centers supplied by this profile, in the same frame.
                        assert!(sculpt.distance(core.waist.0) < -0.05);
                        assert!(sculpt.distance(core.chest.ribs.0) < -0.05);
                    }
                }
            }
        }
    }

    #[test]
    fn torso_core_wide_waist_does_not_redefine_the_bust_wall() {
        let look = Look::with_choice(
            CreatureModel::Human,
            17,
            Some(Variant {
                woman: true,
                ..default()
            }),
        );
        let mut body = HumanoidBody::resolve(&look);
        let original_bust = body.bust.unwrap();
        body.waist = body.shoulders * 1.4;
        let core = TorsoCoreProfile::biped(body);
        assert!(core.chest.ribs.1.x > original_bust.wall.ribs.1.x);
        assert_eq!(body.bust.unwrap().wall.ribs, original_bust.wall.ribs);
        assert_eq!(body.bust.unwrap().apex(1.0), original_bust.apex(1.0));
        assert_eq!(body.bust.unwrap().apex(-1.0), original_bust.apex(-1.0));
    }

    #[test]
    fn torso_core_dimension_changes_move_actual_outer_surfaces_and_anchors() {
        let look = Look::with_choice(
            CreatureModel::Human,
            17,
            Some(Variant {
                woman: false,
                ..default()
            }),
        );
        let base = HumanoidBody::resolve(&look);
        let sample = |body: HumanoidBody, y: f32| {
            let shape = super::super::geometry::torso_shape(body, None, true);
            super::super::geometry::surface_ray_hit(&shape, Vec3::Y * y, Vec3::X, 0.0, 0.45)
                .expect("actual torso has lateral support")
                .x
        };
        let original = TorsoCoreProfile::biped(base);
        let mut wider_waist = base;
        wider_waist.waist *= 1.4;
        let waist = TorsoCoreProfile::biped(wider_waist);
        assert!(waist.waist_anchor(1.0).x > original.waist_anchor(1.0).x + 0.04);
        assert!(sample(wider_waist, waist.waist.0.y) > sample(base, waist.waist.0.y) + 0.03);
        let mut wider_chest = base;
        wider_chest.shoulders *= 1.4;
        let chest = TorsoCoreProfile::biped(wider_chest);
        assert!(chest.shoulder_seat(1.0).x > original.shoulder_seat(1.0).x + 0.08);
        assert!(
            sample(wider_chest, chest.chest.ribs.0.y) > sample(base, chest.chest.ribs.0.y) + 0.04
        );
    }

    #[test]
    fn torso_core_pattern_landmarks_move_with_the_owned_primitives() {
        let look = Look::with_choice(CreatureModel::Human, 17, None);
        let mut core = TorsoCoreProfile::biped(HumanoidBody::resolve(&look));
        let waist = core.waist_anchor(-0.7);
        let chest = core.chest_anchor(0.2);
        core.waist.0 += Vec3::new(0.01, 0.03, 0.0);
        core.waist.1.x *= 2.0;
        core.chest.ribs.0.y += 0.04;
        core.chest.ribs.1.x *= 1.5;
        assert!((core.waist_anchor(-0.7).x - (waist.x * 2.0 + 0.01)).abs() < 1e-6);
        assert!((core.waist_anchor(-0.7).y - waist.y - 0.03).abs() < 1e-6);
        assert!((core.chest_anchor(0.2).x - chest.x * 1.5).abs() < 1e-6);
        assert!((core.chest_anchor(0.2).y - chest.y - 0.04).abs() < 1e-6);
    }
}
