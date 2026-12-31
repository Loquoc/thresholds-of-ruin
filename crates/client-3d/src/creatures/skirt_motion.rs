//! Pose-following motion for layered hip garments.
//!
//! All layers use the same continuous deformation in hip space. The waist stays
//! attached; the lower sides follow their respective thighs. Long skirts and
//! robes can yield to the posed knees and ankles horizontally, maintaining
//! the cut and attachment without lifting the hem.
use super::animation::publication::within_tolerance;
use super::*;
use bevy::mesh::VertexAttributeValues;

// Only the central strip follows both thighs. Bound each leg's influence
// in scaled hip coordinates once, before the first pose is sampled.
#[derive(Clone, Copy)]
struct LegBounds {
    min: Vec3,
    max: Vec3,
}

impl LegBounds {
    fn displacement(self, root: Vec3, old: Affine3A, new: Affine3A) -> f32 {
        let delta = new.matrix3 - old.matrix3;
        let center = (self.min + self.max) * 0.5 - root;
        let extent = (self.max - self.min) * 0.5;
        // Enclose the transformed box component by component. Translation
        // and rotation may cancel at its center, even for a large panel.
        let shift = delta * center + Vec3::from(new.translation - old.translation);
        (shift.abs() + delta.abs() * extent).length()
    }
}

struct BeltBounds {
    radius: f32,
    published_radius: f32,
    max_weight: f32,
}

/// A paint boundary or normal crease can split one cloth point into several
/// render vertices. Only the rest position drives this panel's deformation,
/// so solve it once and preserve every corner of the original mesh on output.
fn motion_points(points: &[[f32; 3]]) -> (Vec<Vec3>, Option<Box<[u32]>>) {
    let mut slots = bevy::platform::collections::HashMap::with_capacity(points.len() / 2);
    let mut rest = Vec::with_capacity(points.len() / 2);
    let mut corners = Vec::with_capacity(points.len());
    for &point in points {
        let index = *slots.entry(point.map(f32::to_bits)).or_insert_with(|| {
            let index = rest.len() as u32;
            rest.push(Vec3::from_array(point));
            index
        });
        corners.push(index);
    }
    // Keep the four-byte lookup only when the saved twelve-byte positions
    // cover its storage cost.
    if rest.len() == points.len() {
        (rest, None)
    } else if rest.len() * 3 <= points.len() * 2 {
        rest.shrink_to_fit();
        (rest, Some(corners.into_boxed_slice()))
    } else {
        (points.iter().copied().map(Vec3::from_array).collect(), None)
    }
}

/// Where extra forward room extends on a garment. Both cuts retain the
/// existing thigh follow and precompute their weights during construction.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(super) enum FrontEase {
    #[default]
    None,
    /// A local release above the free hem (e.g. a short tunic).
    Upper(f32),
    /// Continuous front ease into the hanging hem, avoiding a transverse
    /// fold across a longer sewn tongue or tabard.
    ThroughHem(f32),
}

impl FrontEase {
    fn weight(self, length: f32, point: Vec3) -> f32 {
        let (amount, through_hem) = match self {
            Self::None => return 0.0,
            Self::Upper(amount) => (amount, false),
            Self::ThroughHem(amount) => (amount, true),
        };
        let t = (0.04 - point.y) / (0.04 + length);
        let front = Vec2::new(point.x * 0.8, point.z)
            .normalize_or_zero()
            .y
            .max(0.0);
        let lower = if through_hem {
            1.0
        } else {
            animation::ease((0.62 - t) / 0.35)
        };
        amount * front.sqrt() * animation::ease((t - 0.045) / 0.095) * lower
    }
}

/// Which part of the wearer's pose owns the cloth below its attachment.
/// A waist-only drape has no thigh pressure, even if another layer does.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum PanelMotion {
    Thigh,
    FreeDrape,
    Relief(LegRelief),
}

#[derive(Clone, Copy)]
pub(super) struct PanelFit {
    pub motion: PanelMotion,
    pub belt: bool,
    pub swing_ease: FrontEase,
    pub shin_mesh_contact: bool,
    pub thigh_mesh_contact: bool,
}

impl PanelFit {
    pub fn thigh(belt: bool, swing_ease: FrontEase) -> Self {
        Self {
            motion: PanelMotion::Thigh,
            belt,
            swing_ease,
            shin_mesh_contact: false,
            thigh_mesh_contact: false,
        }
    }

    pub fn relief(profile: LegRelief, belt: bool) -> Self {
        Self {
            motion: PanelMotion::Relief(profile),
            belt,
            swing_ease: FrontEase::None,
            shin_mesh_contact: false,
            thigh_mesh_contact: false,
        }
    }

    pub fn with_shin_mesh_contact(self, enabled: bool) -> Self {
        Self {
            shin_mesh_contact: enabled,
            ..self
        }
    }

    pub fn with_thigh_mesh_contact(self, enabled: bool) -> Self {
        Self {
            thigh_mesh_contact: enabled,
            ..self
        }
    }

    pub fn belt_drape() -> Self {
        Self {
            motion: PanelMotion::FreeDrape,
            belt: true,
            swing_ease: FrontEase::None,
            shin_mesh_contact: false,
            thigh_mesh_contact: false,
        }
    }
}

/// The waist stays pinned, and the lower drape owns the hem.
fn upper_band_weight(y: f32) -> f32 {
    animation::ease((0.015 - y) / 0.035) * animation::ease((y + 0.15) / 0.06)
}

/// Compact upper-thigh contact uses the same composed limb profiles as
/// shin fit. Neutral proxy overlap is removed to preserve the authored fit.
struct UpperThighContact {
    profiles: std::sync::Arc<super::visual_contact::LimbProfiles>,
    // One precomputed (weight, neutral envelope overlap) per distinct point.
    samples: Vec<(f32, f32)>,
}

impl UpperThighContact {
    fn weight(point: Vec3) -> f32 {
        if point.z <= 0.0 {
            return 0.0;
        }
        upper_band_weight(point.y)
    }

    fn correction(
        &self,
        i: usize,
        point: Vec3,
        forward: &super::visual_contact::ProjectedProfile<'_>,
    ) -> f32 {
        let (weight, neutral) = self.samples[i];
        if weight == 0.0 {
            return 0.0;
        }
        let overlap = forward.forward_exit(point);
        weight * (overlap - neutral).max(0.0)
    }
}

pub(super) struct Panel {
    entity: Entity,
    mesh: Handle<Mesh>,
    scale: Vec3,
    rest: Vec<Vec3>,
    corners: Option<Box<[u32]>>,
    rest_radius: f32,
    published_radius: f32,
    normals: Vec<[f32; 3]>,
    last: Option<[Affine3A; 4]>,
    relief_last: Option<ReliefLegs>,
    motion: PanelMotion,
    belt: Option<BeltBounds>,
    thighs: [Option<LegBounds>; 2],
    front_swing: Option<Vec<f32>>,
    wants_thigh_profiles: bool,
    upper_thigh: Option<UpperThighContact>,
    radial_thigh: Option<std::sync::Arc<super::visual_contact::LimbProfiles>>,
    wants_shin_profiles: bool,
    shin_profiles: Option<std::sync::Arc<super::visual_contact::LimbProfiles>>,
}
impl Panel {
    pub fn new(entity: Entity, mesh: Handle<Mesh>, scale: Vec3, meshes: &Assets<Mesh>) -> Self {
        let source = meshes.get(&mesh).expect("owned hip garment");
        let Some(VertexAttributeValues::Float32x3(points)) =
            source.attribute(Mesh::ATTRIBUTE_POSITION)
        else {
            panic!("garment xyz");
        };
        let Some(VertexAttributeValues::Float32x3(normals)) =
            source.attribute(Mesh::ATTRIBUTE_NORMAL)
        else {
            panic!("garment normals");
        };
        let (rest, corners) = motion_points(points);
        let mut thighs: [Option<LegBounds>; 2] = [None; 2];
        for &point in &rest {
            let rest = point * scale;
            if rest.y >= 0.0 {
                continue;
            }
            let side = thigh_blend(rest.x);
            for (bounds, weight) in thighs.iter_mut().zip([side, 1.0 - side]) {
                if weight > 0.0 {
                    let b = bounds.get_or_insert(LegBounds {
                        min: rest,
                        max: rest,
                    });
                    b.min = b.min.min(rest);
                    b.max = b.max.max(rest);
                }
            }
        }
        Self {
            entity,
            mesh,
            scale,
            rest,
            corners,
            rest_radius: radius(points, scale),
            published_radius: 0.0,
            normals: normals.clone(),
            last: None,
            relief_last: None,
            motion: PanelMotion::Thigh,
            belt: None,
            thighs,
            front_swing: None,
            wants_thigh_profiles: false,
            upper_thigh: None,
            radial_thigh: None,
            wants_shin_profiles: false,
            shin_profiles: None,
        }
    }
    fn rest_vertices(&self) -> impl ExactSizeIterator<Item = Vec3> + '_ {
        let count = self
            .corners
            .as_ref()
            .map_or(self.rest.len(), |indices| indices.len());
        (0..count).map(|i| {
            self.rest[self
                .corners
                .as_ref()
                .map_or(i, |indices| indices[i] as usize)]
        })
    }

    fn within_tolerance(&self, mesh: &Mesh, points: &[[f32; 3]], tolerance: f32) -> bool {
        let Some(corners) = &self.corners else {
            return within_tolerance(mesh, self.scale, points, tolerance);
        };
        let Some(VertexAttributeValues::Float32x3(current)) =
            mesh.attribute(Mesh::ATTRIBUTE_POSITION)
        else {
            return false;
        };
        current.len() == corners.len()
            && current.iter().zip(corners.iter()).all(|(&old, &i)| {
                let delta = Vec3::from_array(old) - Vec3::from_array(points[i as usize]);
                (delta * self.scale).length_squared() <= tolerance * tolerance
            })
    }

    fn render_points(&self, points: Vec<[f32; 3]>) -> Vec<[f32; 3]> {
        match &self.corners {
            Some(corners) => corners.iter().map(|&i| points[i as usize]).collect(),
            None => points,
        }
    }

    pub fn with_motion(mut self, motion: PanelMotion) -> Self {
        self.motion = motion;
        self
    }

    pub fn leg_relief(&self) -> Option<LegRelief> {
        match self.motion {
            PanelMotion::Relief(profile) => Some(profile),
            _ => None,
        }
    }

    pub fn with_shin_profile_dependency(mut self, enabled: bool) -> Self {
        self.wants_shin_profiles = enabled;
        self
    }

    pub fn with_thigh_profile_dependency(mut self, enabled: bool) -> Self {
        self.wants_thigh_profiles = enabled;
        self
    }

    pub fn wants_thigh_profiles(&self) -> bool {
        self.wants_thigh_profiles
    }

    pub fn attach_thigh_profiles(
        &mut self,
        profiles: &std::sync::Arc<super::visual_contact::LimbProfiles>,
        roots: [Vec3; 2],
    ) {
        if !self.wants_thigh_profiles() {
            return;
        }
        if self.leg_relief().is_some() {
            self.radial_thigh = Some(profiles.clone());
            return;
        }
        let frames = roots.map(|root| Affine3A::from_translation(-root));
        let forward = super::visual_contact::ProjectedProfile::new(profiles, frames);
        let samples = self
            .rest
            .iter()
            .map(|&p| {
                let p = p * self.scale;
                let weight = UpperThighContact::weight(p);
                let overlap = if weight > 0.0 {
                    forward.forward_exit(p)
                } else {
                    0.0
                };
                (weight, overlap)
            })
            .collect();
        self.upper_thigh = Some(UpperThighContact {
            profiles: profiles.clone(),
            samples,
        });
    }

    pub fn has_radial_thigh_contact(&self) -> bool {
        self.radial_thigh.is_some()
    }

    pub fn wants_shin_profiles(&self) -> bool {
        self.wants_shin_profiles
    }

    pub fn has_shin_contact(&self) -> bool {
        self.shin_profiles.is_some() || self.leg_relief().is_some_and(LegRelief::has_knee_contact)
    }

    pub fn attach_shin_profiles(
        &mut self,
        profiles: &std::sync::Arc<super::visual_contact::LimbProfiles>,
    ) {
        if self.wants_shin_profiles() {
            self.shin_profiles = Some(profiles.clone());
        }
    }

    #[cfg(test)]
    pub fn has_shin_profiles(&self) -> bool {
        self.shin_profiles
            .as_ref()
            .is_some_and(|profiles| profiles.iter().all(|p| !p.is_empty()))
    }

    /// A separate front overlay sees its retained skirts in their displayed
    /// poses, independent of their motion profile. Do not use unrelated
    /// accessories or the overlay itself as contact supports.
    pub(super) fn append_retained_contact(
        &self,
        layers: &[Entity],
        overlay: Entity,
        frame: &impl Fn(Entity) -> Option<Affine3A>,
        to_overlay: Affine3A,
        meshes: &Assets<Mesh>,
        faces: &mut Vec<[Vec3; 3]>,
    ) {
        if self.entity == overlay || !layers.contains(&self.entity) {
            return;
        }
        if let (Some(at), Some(mesh)) = (frame(self.entity), meshes.get(&self.mesh)) {
            let to_overlay = to_overlay * at * Affine3A::from_scale(self.scale);
            super::visual_contact::append_mesh_faces(
                mesh,
                |point| to_overlay.transform_point3(point),
                faces,
            );
        }
    }

    pub fn with_belt_anchor(mut self, follow_belt: bool) -> Self {
        self.belt = follow_belt.then(|| {
            let mut radius_sq = 0.0_f32;
            let mut max_weight = 0.0_f32;
            for &p in &self.rest {
                let weight = belt_attachment(p.y);
                if weight > 0.0 {
                    radius_sq = radius_sq.max((p * self.scale).length_squared());
                    max_weight = max_weight.max(weight);
                }
            }
            BeltBounds {
                radius: radius_sq.sqrt(),
                published_radius: radius_sq.sqrt(),
                max_weight,
            }
        });
        self
    }
    pub fn with_front_swing(mut self, kind: Drape, ease: FrontEase) -> Self {
        let Drape::Skirt(length) = kind else {
            return self;
        };
        if ease != FrontEase::None {
            self.front_swing = Some(
                self.rest
                    .iter()
                    .map(|point| ease.weight(length, *point))
                    .collect(),
            );
        }
        self
    }
    // The two leg influences and belt anchor blend with fixed weights.
    // Vertical lift only contracts the change. A bound on their largest
    // displacement therefore covers the whole panel in hip space.
    fn can_reuse(
        &self,
        roots: [Vec3; 2],
        legs: [Affine3A; 2],
        torso: Affine3A,
        frame: Affine3A,
        tolerance: f32,
    ) -> bool {
        let Some([old_frame, left, right, anchor]) = self.last else {
            return false;
        };
        if self.motion != PanelMotion::Thigh {
            if self.relief_last.is_some() {
                return false;
            }
            // Neutral knees need no cloth correction, but an anchored seam
            // may still move relative to the drape. Only its weighted radius
            // contributes to the local displacement bound.
            return self.belt.as_ref().is_none_or(|belt| {
                let old_relative = old_frame.inverse() * anchor;
                let relative = frame.inverse() * torso;
                displacement(old_relative, relative, belt.radius) * belt.max_weight
                    < tolerance * 0.99
            });
        }
        let legs_changed = [left, right] != legs;
        if legs_changed
            && self.front_swing.is_some()
            && [left, right, legs[0], legs[1]]
                .iter()
                .any(|leg| leg.transform_vector3(Vec3::NEG_Y).z > 0.04)
        {
            return false;
        }
        // The knee correction depends only on the legs. A stationary
        // raised knee therefore contributes no motion to the panel.
        let mut change = 0.0_f32;
        if legs_changed {
            for (i, old) in [left, right].into_iter().enumerate() {
                if let Some(bounds) = self.thighs[i] {
                    change = change.max(bounds.displacement(roots[i], old, legs[i]));
                }
            }
        }
        if let Some(contact) = self.upper_thigh.as_ref().filter(|_| legs_changed) {
            if change >= tolerance * matrix_bound(frame.matrix3) {
                return false;
            }
            // Only the preselected upper-band points need a contact query.
            // Their additional change can be bounded separately from the
            // ordinary thigh deformation and the belt interpolation.
            let old = [left, right];
            let prior = super::visual_contact::ProjectedProfile::new(
                &contact.profiles,
                old.map(|leg| leg.inverse()),
            );
            let forward = super::visual_contact::ProjectedProfile::new(
                &contact.profiles,
                legs.map(|leg| leg.inverse()),
            );
            let mut extra = 0.0_f32;
            for (i, (&point, &(weight, _))) in self.rest.iter().zip(&contact.samples).enumerate() {
                if weight == 0.0 {
                    continue;
                }
                let rest = point * self.scale;
                let before = contact.correction(i, follow(rest, roots, old), &prior);
                let after = contact.correction(i, follow(rest, roots, legs), &forward);
                extra = extra.max((after - before).abs());
            }
            change += extra;
        }
        // Bound the free hem and attached seam separately. Only the seam
        // can see belt sway, and its lever arm is usually much shorter.
        let rotation = matrix_bound(frame.matrix3 - old_frame.matrix3);
        let mut bound = change + rotation * self.published_radius;
        if let Some(belt) = &self.belt {
            let sway = displacement(anchor, torso, belt.radius);
            let seam = change + (sway - change).max(0.0) * belt.max_weight;
            bound = bound.max(seam + rotation * belt.published_radius);
        }
        let translation = (frame.translation - old_frame.translation).length();
        (bound + translation) * matrix_bound(frame.matrix3.inverse()) < tolerance * 0.99
    }

    #[cfg(test)]
    pub(super) fn follows_belt(&self, entity: Entity) -> bool {
        self.entity == entity && self.belt.is_some()
    }

    #[cfg(test)]
    pub fn last_relief(&self) -> Option<ReliefLegs> {
        self.relief_last
    }
    pub fn fitted(&self) -> bool {
        self.last.is_some()
    }
    pub fn invalidate(&mut self) {
        self.last = None;
        self.relief_last = None;
    }
    pub fn map_references(
        &mut self,
        entity: &impl Fn(Entity) -> Entity,
        mesh: &mut impl FnMut(&Handle<Mesh>) -> Handle<Mesh>,
    ) {
        self.entity = entity(self.entity);
        self.mesh = mesh(&self.mesh);
        self.invalidate();
    }
}

fn belt_attachment(y: f32) -> f32 {
    animation::ease((y + 0.025) / 0.072)
}

fn thigh_blend(x: f32) -> f32 {
    animation::ease((x + 0.04) / 0.08)
}

fn follow(point: Vec3, roots: [Vec3; 2], legs: [Affine3A; 2]) -> Vec3 {
    let weight = animation::ease(-point.y / 0.08);
    if weight == 0.0 {
        return point;
    }
    // Only vertices in the narrow strip between the thighs need both legs.
    let side = thigh_blend(point.x);
    let posed = |i: usize| legs[i].transform_point3(point - roots[i]);
    let thigh = if side == 0.0 {
        posed(1)
    } else if side == 1.0 {
        posed(0)
    } else {
        posed(1).lerp(posed(0), side)
    };
    let mut moved = point.lerp(thigh, weight);
    // The thigh may lift the free hem, not drag the upper attachment through
    // the fixed belt. Retain horizontal clearance while easing vertical lift
    // in only below the attachment region. Downward drape remains free.
    if moved.y > point.y {
        moved.y = point.y + (moved.y - point.y) * animation::ease((-0.04 - point.y) / 0.08);
    }
    moved
}

/// Leg landmarks in hip coordinates; rows between knee and ankle follow
/// the shin's sweep instead of applying the thigh's full rotation.
#[derive(Clone, Copy, PartialEq)]
pub(super) struct ReliefLegs {
    pub upper_strength: f32,
    pub knee_y: f32,
    pub ankle_y: f32,
    pub knee: [Vec3; 2],
    pub ankle: [Vec3; 2],
    /// This pose's contact frames and independent settling strength.
    pub shin: Option<ShinPose>,
}

/// Geometric contact is not a leg-pressure profile. It can settle even
/// when a standing figure had no travel pressure at the death cue.
#[derive(Clone, Copy, PartialEq)]
pub(super) struct ShinPose {
    pub frames: [Affine3A; 2],
    pub strength: f32,
}

impl ShinPose {
    fn blend(self, point: Vec3, corrected: Vec3) -> Vec3 {
        // Preserve the established live-pose solution bit for bit.
        if self.strength == 1.0 {
            corrected
        } else {
            point.lerp(corrected, self.strength)
        }
    }
}

impl ReliefLegs {
    const PRESSURE_THRESHOLD: f32 = 0.012;

    /// Carry the last travel shape briefly into a fall; the feet can lose
    /// their locks at the death cue, but the sewn layers should not snap shut.
    pub fn settling(self, dt: f32, frames: Option<[Affine3A; 2]>) -> Option<Self> {
        let remain = (-dt * 24.0).exp();
        let shin = self.shin.zip(frames).and_then(|(old, frames)| {
            let strength = old.strength * remain;
            // At this point less than one twentieth of the outward
            // correction remains. Keep the original pressure cutoff.
            (strength > 0.05).then_some(ShinPose { frames, strength })
        });
        let settled = Self {
            upper_strength: self.upper_strength * remain,
            knee: self.knee.map(|d| d * remain),
            ankle: self.ankle.map(|d| d * remain),
            shin,
            ..self
        };
        (settled.upper_strength > 0.05
            || settled.shin.is_some()
            || settled
                .knee
                .into_iter()
                .chain(settled.ankle)
                .any(|d| d.with_y(0.0).length_squared() > Self::PRESSURE_THRESHOLD.powi(2)))
        .then_some(settled)
    }
}

/// A conservative local-space cop and wing envelope derived from the
/// same geometry used for the rendered plate. Only long armored relief
/// panels acquire this dependency.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct KneeContact {
    pub cop: (Vec3, Vec3),
    pub wing: (Vec3, Vec3),
    pub margin: f32,
}

impl KneeContact {
    /// Return the far intersection of an outward ray with a posed ellipsoid.
    /// A point already beyond it needs no displacement. A point on the
    /// inner side of the plate must escape the visible outer surface.
    fn exit(point: Vec3, out: Vec3, center: Vec3, radii: Vec3, frame: Affine3A) -> f32 {
        let from = (frame.transform_point3(point) - center) / radii;
        let dir = frame.transform_vector3(out) / radii;
        let a = dir.length_squared();
        let b = from.dot(dir);
        let c = from.length_squared() - 1.0;
        let discriminant = b * b - a * c;
        if a <= 1e-12 || discriminant <= 0.0 {
            return 0.0;
        }
        ((-b + discriminant.sqrt()) / a).max(0.0)
    }

    fn clearance(self, point: Vec3, frames: [Affine3A; 2]) -> Vec3 {
        let out = point.with_y(0.).normalize_or_zero();
        if out == Vec3::ZERO {
            return point;
        }
        let mut depth = 0.0_f32;
        for (i, frame) in frames.into_iter().enumerate() {
            let wing_center = self.wing.0 * Vec3::new(if i == 0 { 1. } else { -1. }, 1., 1.);
            for (center, radii) in [self.cop, (wing_center, self.wing.1)] {
                depth = depth.max(Self::exit(point, out, center, radii, frame));
            }
        }
        if depth > 0.0 {
            point + out * (depth + self.margin)
        } else {
            point
        }
    }
}

/// How a long garment yields around its posed knees and shins.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct LegRelief {
    seam: f32,
    upper_span: f32,
    upper_gain: f32,
    lower_gain: f32,
    hem_gain: f32,
    follow_at_rest: bool,
    knee_contact: Option<KneeContact>,
}

impl LegRelief {
    // A shroud hangs from its high waist but must also release the
    // upper thigh: a stiff yoke below the waistband cuts through a
    // forward leg before the knee has reached the free hem.
    pub const SHROUD: Self = Self {
        seam: -0.020,
        upper_span: 0.120,
        upper_gain: 1.10,
        lower_gain: 1.04,
        hem_gain: 1.04,
        follow_at_rest: false,
        knee_contact: None,
    };
    pub const FITTED: Self = Self {
        seam: 0.012,
        upper_span: 0.115,
        upper_gain: 1.22,
        lower_gain: 1.10,
        hem_gain: 1.10,
        follow_at_rest: false,
        knee_contact: None,
    };

    // Narrow, closed skirts meet the knees even in a relaxed stance.
    pub const CLOSE: Self = Self {
        follow_at_rest: true,
        ..Self::FITTED
    };

    /// A close upper panel with a deliberately open lower front.
    /// Give the thighs the same clearance as a closed skirt, but avoid
    /// dragging the whole split hem forward with each shin.
    pub const CLOSE_SPLIT: Self = Self::CLOSE.with_hem_yield(0.60);

    pub fn with_knee_contact(self, knee_contact: KneeContact) -> Self {
        Self {
            knee_contact: Some(knee_contact),
            ..self
        }
    }

    pub fn has_knee_contact(self) -> bool {
        self.knee_contact.is_some()
    }

    pub fn pose_weight(self, travel: f32) -> f32 {
        if self.follow_at_rest {
            1.0
        } else {
            travel
        }
    }

    /// A cutaway can leave its lower fronts open to the shin rather than
    /// pushing the whole hem outward with each long step.
    pub const fn with_hem_yield(self, gain: f32) -> Self {
        Self {
            hem_gain: gain,
            ..self
        }
    }

    fn clearance(self, point: Vec3, legs: ReliefLegs) -> Vec3 {
        let out = point.with_y(0.0).normalize_or_zero();
        let shin = animation::ease((legs.knee_y - point.y) / (legs.knee_y - legs.ankle_y));
        let pressure = [0, 1].map(|i| {
            let delta = legs.knee[i].lerp(legs.ankle[i], shin);
            (out.dot(delta) - ReliefLegs::PRESSURE_THRESHOLD).clamp(0.0, 0.22)
        });
        // Upper cloth yields to the near leg; the free hem yields to either
        // shin. Keep the existing fold, cut edge and sewn trim at one height.
        let hanging = animation::ease((-0.035 - point.y) / 0.30);
        let upper = animation::ease((-self.seam - point.y) / self.upper_span) * (1.0 - hanging);
        let side = animation::ease((out.x + 0.125) / 0.25);
        let near = pressure[0] * side + pressure[1] * (1.0 - side);
        // The slit frees the lower hem, not the covered knee. Resolve its
        // reduced drag over the actual knee-to-ankle span rather than
        // attenuating the whole hanging panel as soon as it leaves the waist.
        let lower_gain = self.lower_gain + (self.hem_gain - self.lower_gain) * shin;
        let moved = point
            + out
                * (pressure[0].max(pressure[1]) * hanging * lower_gain
                    + near * upper * self.upper_gain);
        if let (Some(contact), Some(shin)) = (self.knee_contact, legs.shin) {
            shin.blend(moved, contact.clearance(moved, shin.frames))
        } else {
            moved
        }
    }
}

/// Translate all radial cloth layers by the change in their underlying
/// support, rather than clamping their separate surfaces to the same radius.
fn radial_upper_clearance(
    authored: Vec3,
    worn: Vec3,
    neutral: &super::visual_contact::ProjectedProfile<'_>,
    posed: &super::visual_contact::ProjectedProfile<'_>,
    strength: f32,
) -> Vec3 {
    let weight = upper_band_weight(authored.y) * strength;
    let out = authored.with_y(0.0).normalize_or_zero();
    if weight == 0.0 || out == Vec3::ZERO {
        return worn;
    }
    let before = neutral.radial_exit(authored.y, out);
    if before <= 0.0 {
        return worn;
    }
    let after = posed.radial_exit(authored.y, out);
    let support = (after - before).max(0.0) * weight;
    let existing = (worn - authored).dot(out);
    worn + out * (support - existing).max(0.0)
}

fn radius(points: &[[f32; 3]], scale: Vec3) -> f32 {
    points
        .iter()
        .map(|p| (Vec3::from_array(*p) * scale).length_squared())
        .fold(0.0, f32::max)
        .sqrt()
}

// The largest absolute row sum of MᵀM bounds its largest eigenvalue.
// This gives unit stretch for rigid frames and still covers nonuniform scale.
fn matrix_bound(matrix: bevy::math::Mat3A) -> f32 {
    let gram = matrix.transpose() * matrix;
    (gram.x_axis.abs() + gram.y_axis.abs() + gram.z_axis.abs())
        .max_element()
        .sqrt()
}

fn displacement(old: Affine3A, new: Affine3A, radius: f32) -> f32 {
    (new.translation - old.translation).length() + matrix_bound(new.matrix3 - old.matrix3) * radius
}

pub(super) enum Fit {
    Published,
    Reused,
    Bounded,
}

#[allow(clippy::too_many_arguments)]
pub(super) fn place(
    panels: &mut [Panel],
    roots: [Vec3; 2],
    legs: [Affine3A; 2],
    torso_delta: Affine3A,
    relief: Option<ReliefLegs>,
    frame: impl Fn(Entity) -> Option<Affine3A>,
    meshes: &mut Assets<Mesh>,
    tolerance: f32,
) -> Fit {
    if tolerance > 0.0
        && relief.is_none()
        && panels.iter().all(|panel| {
            frame(panel.entity)
                .is_some_and(|at| panel.can_reuse(roots, legs, torso_delta, at, tolerance))
        })
    {
        return Fit::Bounded;
    }
    let mut pending = Vec::new();
    let mut publish = tolerance == 0.0;
    for panel in panels {
        let Some(transform) = frame(panel.entity) else {
            continue;
        };
        let anchor = if panel.belt.is_some() {
            torso_delta
        } else {
            Affine3A::IDENTITY
        };
        let relief = relief.filter(|_| panel.leg_relief().is_some());
        let radial = panel
            .radial_thigh
            .as_ref()
            .zip(relief)
            .filter(|(_, r)| r.upper_strength > 0.0);
        let key = if panel.motion != PanelMotion::Thigh && radial.is_none() {
            // A free relief panel restores its authored geometry after
            // travel. An anchored one also tracks its drape and torso frame.
            let frame = if relief.is_some() || panel.belt.is_some() {
                transform
            } else {
                Affine3A::IDENTITY
            };
            [frame, Affine3A::IDENTITY, Affine3A::IDENTITY, anchor]
        } else {
            [transform, legs[0], legs[1], anchor]
        };
        if panel.last == Some(key) && panel.relief_last == relief {
            continue;
        }
        let inverse = (transform * Affine3A::from_scale(panel.scale)).inverse();
        let [left_swing, right_swing] = panel.front_swing.as_ref().map_or([0.0; 2], |_| {
            legs.map(|leg| {
                let forward = leg.transform_vector3(Vec3::NEG_Y).z;
                animation::ease((forward - 0.04) / 0.43)
            })
        });
        let swing_weights = panel
            .front_swing
            .as_ref()
            .filter(|_| left_swing != 0.0 || right_swing != 0.0);
        let thigh_contact = panel.upper_thigh.as_ref().map(|contact| {
            (
                contact,
                super::visual_contact::ProjectedProfile::new(
                    &contact.profiles,
                    legs.map(|leg| leg.inverse()),
                ),
            )
        });
        let radial = radial.map(|(profiles, relief)| {
            (
                relief.upper_strength,
                super::visual_contact::ProjectedProfile::new(
                    profiles,
                    roots.map(|root| Affine3A::from_translation(-root)),
                ),
                super::visual_contact::ProjectedProfile::new(
                    profiles,
                    legs.map(|leg| leg.inverse()),
                ),
            )
        });
        let points: Vec<_> = panel
            .rest
            .iter()
            .enumerate()
            .map(|(i, p)| {
                let rest = *p * panel.scale;
                let mut worn = match (panel.motion, relief) {
                    (PanelMotion::Thigh, _) => follow(rest, roots, legs),
                    (PanelMotion::Relief(profile), Some(relief)) => {
                        let point = profile.clearance(transform.transform_point3(rest), relief);
                        match (&panel.shin_profiles, relief.shin) {
                            (Some(profiles), Some(shin)) => shin.blend(
                                point,
                                super::visual_contact::shin_clearance(point, profiles, shin.frames),
                            ),
                            _ => point,
                        }
                    }
                    _ if panel.belt.is_some() => transform.transform_point3(rest),
                    _ => return p.to_array(),
                };
                if let Some((strength, neutral, posed)) = &radial {
                    let authored = transform.transform_point3(rest);
                    worn = radial_upper_clearance(authored, worn, neutral, posed, *strength);
                }
                if let Some(weights) = swing_weights {
                    let side = thigh_blend(rest.x);
                    let swing = right_swing + (left_swing - right_swing) * side;
                    worn.z += weights[i] * swing;
                    // Keep room between successive rows when both knees rise.
                    // Otherwise the free hem can fold over the pinned yoke.
                    if panel.belt.is_some() && rest.y < -0.04 {
                        let excess = (worn.y - (rest.y + (-0.04 - rest.y) * 0.48)).max(0.0);
                        worn.y -= excess;
                        // Slide down the raised thigh rather than cutting
                        // vertically through it as the wearer crouches.
                        worn.z += excess * swing;
                    }
                }
                if let Some((contact, forward)) = &thigh_contact {
                    worn.z += contact.correction(i, worn, forward);
                }
                if panel.belt.is_some() {
                    let attach = belt_attachment(p.y);
                    worn = worn.lerp(anchor.transform_point3(rest), attach);
                }
                inverse.transform_point3(worn).to_array()
            })
            .collect();
        // Defer mutable asset access (and therefore GPU upload) until one
        // layer needs a visible correction. All layers share the decision.
        if !publish
            && !meshes
                .get(&panel.mesh)
                .is_some_and(|mesh| panel.within_tolerance(mesh, &points, tolerance))
        {
            publish = true;
        }
        pending.push((panel, key, relief, points));
    }
    if !publish {
        return Fit::Reused;
    }
    for (panel, key, relief, points) in pending {
        let Some(mut mesh) = meshes.get_mut(&panel.mesh) else {
            continue;
        };
        let rest = points
            .iter()
            .zip(&panel.rest)
            .all(|(p, r)| Vec3::from_array(*p).distance_squared(*r) < 1e-14);
        if rest {
            panel.published_radius = panel.rest_radius;
            if let Some(belt) = &mut panel.belt {
                belt.published_radius = belt.radius;
            }
            mesh.insert_attribute(
                Mesh::ATTRIBUTE_POSITION,
                panel
                    .rest_vertices()
                    .map(|p| p.to_array())
                    .collect::<Vec<_>>(),
            );
            mesh.insert_attribute(Mesh::ATTRIBUTE_NORMAL, panel.normals.clone());
        } else {
            panel.published_radius = if let Some(belt) = &mut panel.belt {
                // Measure both radii in one pass over the mesh we publish.
                // Attachment always comes from the original vertex height.
                let mut all = 0.0_f32;
                let mut seam = 0.0_f32;
                for (point, rest) in points.iter().zip(&panel.rest) {
                    let r2 = (Vec3::from_array(*point) * panel.scale).length_squared();
                    all = all.max(r2);
                    if belt_attachment(rest.y) > 0.0 {
                        seam = seam.max(r2);
                    }
                }
                belt.published_radius = seam.sqrt();
                all.sqrt()
            } else {
                radius(&points, panel.scale)
            };
            mesh.insert_attribute(Mesh::ATTRIBUTE_POSITION, panel.render_points(points));
            mesh.compute_area_weighted_normals();
        }
        panel.last = Some(key);
        panel.relief_last = relief;
    }
    Fit::Published
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn radial_upper_contact_republishes_for_changed_thigh_frames() {
        let look = Look::preview_adjusted(CreatureModel::Human, 42, |v| {
            v.woman = true;
            v.build = 2;
        })
        .dressed(Wardrobe::Maiden);
        let (_, mut rig, _, mut meshes) = rogue_tests::spawn_one(&look);
        let roots = [rig.rest[J::LegL as usize], rig.rest[J::LegR as usize]];
        let still = Affine3A::IDENTITY;
        let neutral = roots.map(Affine3A::from_translation);
        let posed = [
            Affine3A::from_rotation_translation(Quat::from_rotation_x(-0.65), roots[0]),
            neutral[1],
        ];
        let relief = ReliefLegs {
            upper_strength: 1.0,
            knee_y: -0.35,
            ankle_y: -0.68,
            knee: [Vec3::ZERO; 2],
            ankle: [Vec3::ZERO; 2],
            shin: None,
        };
        let panel = rig
            .hip_garments
            .iter_mut()
            .find(|p| p.has_radial_thigh_contact())
            .expect("actual fitted skirt's composed thigh support");
        let fit = |panel: &mut Panel, meshes: &mut Assets<Mesh>, frames, tolerance| {
            place(
                std::slice::from_mut(panel),
                roots,
                frames,
                still,
                Some(relief),
                |_| Some(still),
                meshes,
                tolerance,
            )
        };
        fit(panel, &mut meshes, neutral, 0.0);
        let before = positions(&meshes, &panel.mesh);
        assert!(
            matches!(fit(panel, &mut meshes, posed, 0.001), Fit::Published),
            "different upper contact even with identical pressure landmarks"
        );
        let after = positions(&meshes, &panel.mesh);
        assert!(before
            .iter()
            .zip(&after)
            .any(|(a, b)| Vec3::from_array(*a).distance(Vec3::from_array(*b)) > 0.001));
        assert!(matches!(fit(panel, &mut meshes, posed, 0.001), Fit::Reused));
        panel.invalidate();
        fit(panel, &mut meshes, posed, 0.0);
        assert_eq!(
            positions(&meshes, &panel.mesh),
            after,
            "fresh and paced fit agree"
        );
    }

    #[test]
    fn radial_upper_contact_preserves_authored_layer_gap_and_releases_on_settle() {
        let look = Look::preview_adjusted(CreatureModel::Human, 42, |v| {
            v.woman = true;
            v.build = 2;
        })
        .dressed(Wardrobe::Maiden);
        let (_, rig, _, _) = rogue_tests::spawn_one(&look);
        let roots = [rig.rest[J::LegL as usize], rig.rest[J::LegR as usize]];
        let profiles = rig
            .hip_garments
            .iter()
            .find_map(|panel| panel.radial_thigh.as_ref())
            .expect("composed thigh support");
        let neutral = super::super::visual_contact::ProjectedProfile::new(
            profiles,
            roots.map(|root| Affine3A::from_translation(-root)),
        );
        let posed = super::super::visual_contact::ProjectedProfile::new(
            profiles,
            [
                Affine3A::from_rotation_translation(Quat::from_rotation_x(-0.65), roots[0])
                    .inverse(),
                Affine3A::from_translation(-roots[1]),
            ],
        );
        let mut changed = 0;
        for row in -12..=2 {
            for angle in (0..360).step_by(5) {
                let (sin, cos) = (angle as f32).to_radians().sin_cos();
                let ray = Vec3::new(cos, 0.0, sin);
                let inner = ray * 0.18 + Vec3::Y * (row as f32 * 0.01);
                let outer = inner + ray * 0.015;
                let fit = |p, strength| radial_upper_clearance(p, p, &neutral, &posed, strength);
                let a = fit(inner, 1.0);
                let b = fit(outer, 1.0);
                assert!((b - a - ray * 0.015).length() < 1e-5);
                assert_eq!(fit(inner, 0.0), inner);
                assert_eq!(
                    radial_upper_clearance(inner, inner, &neutral, &neutral, 1.0),
                    inner
                );
                assert!(fit(inner, 0.5).distance(inner.lerp(a, 0.5)) < 1e-5);
                changed += usize::from(a.distance(inner) > 0.001);
            }
        }
        assert!(changed > 10, "exercise real contact");
    }

    #[test]
    fn painted_crease_fits_each_rest_point_once_and_preserves_split_vertices() {
        let mut meshes = Assets::<Mesh>::default();
        let a = [0.0, 0.03, 0.12];
        let b = [0.09, -0.22, 0.12];
        let c = [-0.09, -0.22, 0.12];
        let d = [0.15, -0.11, 0.01];
        let colors = [[1., 0., 0., 1.]; 3]
            .into_iter()
            .chain([[0., 0., 1., 1.]; 3])
            .collect::<Vec<[f32; 4]>>();
        let original = vec![a, c, b, a, b, d];
        let mut mesh = Mesh::new(bevy::mesh::PrimitiveTopology::TriangleList, default())
            .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, original.clone())
            .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, colors.clone())
            .with_inserted_indices(bevy::mesh::Indices::U16(vec![0, 1, 2, 3, 4, 5]));
        mesh.compute_area_weighted_normals();
        let handle = meshes.add(mesh);
        let mut panel = Panel::new(Entity::PLACEHOLDER, handle.clone(), Vec3::ONE, &meshes)
            .with_belt_anchor(true)
            .with_front_swing(Drape::Skirt(0.4), FrontEase::Upper(0.06));
        let still = Affine3A::IDENTITY;
        let fit = place(
            std::slice::from_mut(&mut panel),
            [Vec3::ZERO; 2],
            [Affine3A::from_rotation_x(-0.4), still],
            Affine3A::from_rotation_z(0.08),
            None,
            |_| Some(still),
            &mut meshes,
            0.0,
        );
        assert!(matches!(fit, Fit::Published));
        let shown = positions(&meshes, &handle);
        assert_ne!(shown, original);
        assert_eq!(shown[0], shown[3]);
        assert_eq!(shown[2], shown[4]);
        let mesh = meshes.get(&handle).unwrap();
        assert!(matches!(mesh.attribute(Mesh::ATTRIBUTE_COLOR),
            Some(VertexAttributeValues::Float32x4(values)) if *values == colors));
        assert!(matches!(mesh.attribute(Mesh::ATTRIBUTE_NORMAL),
            Some(VertexAttributeValues::Float32x3(values)) if values[0] != values[3]));
        assert_eq!(panel.rest.len(), 4, "fit once per distinct rest position");
    }

    #[test]
    fn through_hem_front_ease_keeps_the_tabard_tongue_continuous() {
        let upper = FrontEase::Upper(0.12);
        let continuous = FrontEase::ThroughHem(0.12);
        let front = |y| Vec3::new(0.04, y, 0.23);
        assert_eq!(continuous.weight(0.26, front(0.05)), 0.0);
        assert_eq!(continuous.weight(0.26, Vec3::new(0.04, -0.12, -0.23)), 0.0);
        assert_eq!(
            continuous.weight(0.26, front(-0.04)),
            upper.weight(0.26, front(-0.04))
        );
        assert_eq!(upper.weight(0.26, front(-0.26)), 0.0);
        assert_eq!(
            continuous.weight(0.26, front(-0.12)),
            continuous.weight(0.26, front(-0.35))
        );
    }

    #[test]
    fn static_knee_swing_can_reuse_a_panel_but_a_moving_knee_needs_a_fit() {
        let mut meshes = Assets::<Mesh>::default();
        let mut panel = Panel::new(
            Entity::PLACEHOLDER,
            meshes.add(Mesh::from(Cuboid::default())),
            Vec3::ONE,
            &meshes,
        )
        .with_front_swing(Drape::Skirt(0.8), FrontEase::Upper(0.1));
        let still = Affine3A::IDENTITY;
        let raised = Affine3A::from_quat(Quat::from_rotation_x(-0.4));
        panel.last = Some([still, raised, still, still]);
        panel.published_radius = panel.rest_radius;
        let fits = |leg| panel.can_reuse([Vec3::ZERO; 2], [leg, still], still, still, 0.0015);
        assert!(fits(raised));
        assert!(!fits(Affine3A::from_quat(Quat::from_rotation_x(-0.4001))));
    }

    #[test]
    fn torso_sway_only_needs_the_attached_waist_radius() {
        let mut meshes = Assets::<Mesh>::default();
        let points = [[0.10, 0.05, 0.0], [-0.12, 0.01, 0.0], [0.0, -0.9, 0.0]];
        let mesh = Mesh::new(bevy::mesh::PrimitiveTopology::TriangleList, default())
            .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, points.to_vec())
            .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, vec![[0., 0., 1.]; 3]);
        let mut panel = Panel::new(Entity::PLACEHOLDER, meshes.add(mesh), Vec3::ONE, &meshes)
            .with_belt_anchor(true);
        let still = Affine3A::IDENTITY;
        panel.last = Some([still; 4]);
        panel.published_radius = panel.rest_radius;
        let fits = |angle| {
            panel.can_reuse(
                [Vec3::ZERO; 2],
                [still; 2],
                Affine3A::from_quat(Quat::from_rotation_z(angle)),
                still,
                0.0015,
            )
        };
        assert!(fits(0.009), "torso rotation cannot move the free hem");
        assert!(!fits(0.02), "the attached seam exceeds the tolerance");
        // The hem sees the largest frame motion, but none of the belt sway.
        let sway = Affine3A::from_rotation_z(0.009);
        let drape = Affine3A::from_rotation_z(-0.001);
        assert!(panel.can_reuse([Vec3::ZERO; 2], [still; 2], sway, drape, 0.0015));
        assert!(!panel.can_reuse([Vec3::ZERO; 2], [still; 2], sway, drape, 0.0008));
    }

    #[test]
    fn thigh_bounds_include_the_blended_strip_but_exclude_the_opposite_hem() {
        let mut meshes = Assets::<Mesh>::default();
        let mesh = Mesh::new(bevy::mesh::PrimitiveTopology::TriangleList, default())
            .with_inserted_attribute(
                Mesh::ATTRIBUTE_POSITION,
                vec![[-0.1, -0.9, 0.], [0.1, -0.1, 0.], [-0.01, -0.3, 0.]],
            )
            .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, vec![[0., 0., 1.]; 3]);
        let mut panel = Panel::new(Entity::PLACEHOLDER, meshes.add(mesh), Vec3::ONE, &meshes);
        let still = Affine3A::IDENTITY;
        panel.last = Some([still; 4]);
        panel.published_radius = panel.rest_radius;
        let turn = Affine3A::from_quat(Quat::from_rotation_x(0.004));
        let fits = |legs, limit| panel.can_reuse([Vec3::ZERO; 2], legs, still, still, limit);
        assert!(fits([turn, still], 0.0015));
        assert!(!fits([turn, still], 0.0008));
        assert!(!fits([still, turn], 0.0015));
    }

    #[test]
    fn partially_attached_seam_can_reuse_small_belt_translations() {
        let mut meshes = Assets::<Mesh>::default();
        let mesh = Mesh::new(bevy::mesh::PrimitiveTopology::TriangleList, default())
            .with_inserted_attribute(
                Mesh::ATTRIBUTE_POSITION,
                vec![[-0.1, 0., 0.], [0.1, 0., 0.], [0., -0.5, 0.]],
            )
            .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, vec![[0., 0., 1.]; 3]);
        let mut panel = Panel::new(Entity::PLACEHOLDER, meshes.add(mesh), Vec3::ONE, &meshes)
            .with_belt_anchor(true);
        let still = Affine3A::IDENTITY;
        panel.last = Some([still; 4]);
        panel.published_radius = panel.rest_radius;
        for shift in [0.004, 0.008] {
            let torso = Affine3A::from_translation(Vec3::X * shift);
            assert_eq!(
                panel.can_reuse([Vec3::ZERO; 2], [still; 2], torso, still, 0.0015),
                belt_attachment(0.) * shift < 0.0015
            );
        }
    }

    #[test]
    fn relief_and_belt_anchor_publish_independent_torso_and_leg_motion() {
        let original = vec![[0.1, 0.057, 0.12], [-0.1, 0.057, 0.12], [0.0, -0.5, 0.17]];
        let neutral = Affine3A::IDENTITY;
        let relief = ReliefLegs {
            upper_strength: 0.0,
            knee_y: -0.35,
            ankle_y: -0.68,
            knee: [Vec3::Z * 0.13; 2],
            ankle: [Vec3::Z * 0.09; 2],
            shin: None,
        };
        for anchored in [true, false] {
            let mut meshes = Assets::<Mesh>::default();
            let mesh = Mesh::new(bevy::mesh::PrimitiveTopology::TriangleList, default())
                .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, original.clone())
                .with_inserted_indices(bevy::mesh::Indices::U16(vec![0, 1, 2]));
            let mut mesh = mesh;
            mesh.compute_area_weighted_normals();
            let handle = meshes.add(mesh);
            let mut panel = Panel::new(Entity::PLACEHOLDER, handle.clone(), Vec3::ONE, &meshes)
                .with_belt_anchor(anchored);
            panel.motion = PanelMotion::Relief(LegRelief::FITTED);
            let fit = |panel: &mut Panel, meshes: &mut Assets<Mesh>, shift, relief, tolerance| {
                place(
                    std::slice::from_mut(panel),
                    [Vec3::ZERO; 2],
                    [neutral; 2],
                    Affine3A::from_translation(Vec3::X * shift),
                    relief,
                    |_| Some(neutral),
                    meshes,
                    tolerance,
                )
            };
            // Prime the real publication path, rather than forcing every
            // later fit. Moving only the torso used to be skipped at rest.
            assert!(matches!(
                fit(&mut panel, &mut meshes, 0.0, None, 0.0),
                Fit::Published
            ));
            assert!(matches!(
                fit(&mut panel, &mut meshes, 0.0003, None, 0.0015),
                Fit::Bounded
            ));
            let result = fit(&mut panel, &mut meshes, 0.02, None, 0.0015);
            let points = positions(&meshes, &handle);
            if anchored {
                assert!(matches!(result, Fit::Published));
                assert!((points[0][0] - 0.12).abs() < 1e-6);
            } else {
                assert!(matches!(result, Fit::Bounded));
                assert_eq!(points, original);
            }
            assert_eq!(points[2], original[2]);

            // With unchanged active relief, only the torso moves again.
            fit(&mut panel, &mut meshes, 0.02, Some(relief), 0.0015);
            let first = positions(&meshes, &handle);
            let result = fit(&mut panel, &mut meshes, 0.04, Some(relief), 0.0015);
            let second = positions(&meshes, &handle);
            assert!(first[2][2] > original[2][2] + 0.02);
            assert_eq!(first[2], second[2], "torso cannot move the free hem");
            if anchored {
                assert!(matches!(result, Fit::Published));
                assert!((second[0][0] - first[0][0] - 0.02).abs() < 1e-6);
            } else {
                assert_eq!(first, second);
            }
            fit(&mut panel, &mut meshes, 0.0, None, 0.0015);
            assert_eq!(positions(&meshes, &handle), original);
        }
    }

    #[test]
    fn free_drape_follows_its_belt_without_borrowing_other_layers_knee_pressure() {
        let original = vec![[0.1, 0.057, 0.12], [-0.1, 0.057, 0.12], [0.0, -0.5, 0.17]];
        let mut meshes = Assets::<Mesh>::default();
        let mut mesh = Mesh::new(bevy::mesh::PrimitiveTopology::TriangleList, default())
            .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, original.clone())
            .with_inserted_indices(bevy::mesh::Indices::U16(vec![0, 1, 2]));
        mesh.compute_area_weighted_normals();
        let handle = meshes.add(mesh);
        let mut panel = Panel::new(Entity::PLACEHOLDER, handle.clone(), Vec3::ONE, &meshes)
            .with_motion(PanelMotion::FreeDrape)
            .with_belt_anchor(true);
        let still = Affine3A::IDENTITY;
        let pressure = ReliefLegs {
            upper_strength: 0.0,
            knee_y: -0.35,
            ankle_y: -0.68,
            knee: [Vec3::Z * 0.2; 2],
            ankle: [Vec3::Z * 0.12; 2],
            shin: None,
        };
        let fit = |panel: &mut Panel, meshes: &mut Assets<Mesh>, shift, relief, tolerance| {
            place(
                std::slice::from_mut(panel),
                [Vec3::ZERO; 2],
                [Affine3A::from_rotation_x(0.5); 2],
                Affine3A::from_translation(Vec3::X * shift),
                relief,
                |_| Some(still),
                meshes,
                tolerance,
            )
        };
        assert!(matches!(
            fit(&mut panel, &mut meshes, 0.0, None, 0.0),
            Fit::Published
        ));
        assert_eq!(positions(&meshes, &handle), original);
        assert!(matches!(
            fit(&mut panel, &mut meshes, 0.0003, None, 0.0015),
            Fit::Bounded
        ));
        assert!(matches!(
            fit(&mut panel, &mut meshes, 0.02, Some(pressure), 0.0015),
            Fit::Published
        ));
        let points = positions(&meshes, &handle);
        assert!((points[0][0] - 0.12).abs() < 1e-6);
        assert_eq!(
            points[2], original[2],
            "other relief must not move the free hem"
        );
        assert!(panel.last_relief().is_none());
        fit(&mut panel, &mut meshes, 0.0, None, 0.0015);
        assert_eq!(positions(&meshes, &handle), original);
    }

    #[test]
    fn ordinary_skirts_can_follow_belts_independent_of_lower_motion() {
        for (wardrobe, motion) in [
            (Wardrobe::Commoner, PanelMotion::Thigh),
            (Wardrobe::Courtier, PanelMotion::Relief(LegRelief::CLOSE)),
            (
                Wardrobe::Maiden,
                PanelMotion::Relief(LegRelief::CLOSE_SPLIT),
            ),
        ] {
            let look = Look::with_choice(
                CreatureModel::Human,
                42,
                Some(Variant {
                    woman: true,
                    ..default()
                }),
            )
            .dressed(wardrobe);
            let (_, rig, _, _) = rogue_tests::spawn_one(&look);
            assert!(
                rig.hip_garments
                    .iter()
                    .any(|panel| { panel.motion == motion && panel.belt.is_some() }),
                "{wardrobe:?} needs {motion:?} under its fitted belt"
            );
        }
    }

    #[test]
    fn independent_tassets_share_the_pressure_of_the_retained_long_skirt() {
        for (model, wardrobe, profile) in [
            (CreatureModel::Human, Wardrobe::Courtier, LegRelief::CLOSE),
            (CreatureModel::Medusa, Wardrobe::Native, LegRelief::FITTED),
        ] {
            let mut equipment = Equipment::default();
            equipment.select("plate-mail").unwrap();
            let look = Look::with_choice(
                model,
                42,
                Some(Variant {
                    woman: true,
                    ..default()
                }),
            )
            .dressed(wardrobe)
            .equipped(equipment);
            let (_, rig, _, _) = rogue_tests::spawn_one(&look);
            assert!(
                rig.skirt_layers.len() >= 2,
                "preserve the original skirt under armour"
            );
            let shared = rig
                .hip_garments
                .iter()
                .find(|panel| panel.entity == rig.skirt_layers[0])
                .and_then(Panel::leg_relief)
                .expect("outer relief");
            assert!(
                shared.has_knee_contact(),
                "{model:?}: the stack has knee armor"
            );
            assert_eq!(
                LegRelief {
                    knee_contact: None,
                    ..shared
                },
                profile,
                "{model:?}: retain the authored common pressure profile"
            );
            for (index, &layer) in rig.skirt_layers[..2].iter().enumerate() {
                let panel = rig
                    .hip_garments
                    .iter()
                    .find(|panel| panel.entity == layer)
                    .expect("moving layer");
                assert_eq!(
                    panel.motion,
                    PanelMotion::Relief(shared),
                    "{model:?}: every directly stacked layer must follow the same relief, including posed armor contact"
                );
                assert_eq!(
                    panel.belt.is_some(),
                    index == 0,
                    "{model:?}: the tasset owns its belt, not the retained skirt"
                );
            }
        }
    }

    #[test]
    fn ordinary_relief_skirts_can_follow_belts_without_reanchoring_custom_seams() {
        for woman in [false, true] {
            let variant = Variant { woman, ..default() };
            let (_, ordinary, _, _) = rogue_tests::spawn_one(&Look::with_choice(
                CreatureModel::Medusa,
                42,
                Some(variant),
            ));
            let fitted: Vec<_> = ordinary
                .hip_garments
                .iter()
                .filter(|panel| panel.leg_relief().is_some())
                .collect();
            assert!(!fitted.is_empty());
            assert!(fitted.iter().all(|panel| panel.belt.is_some()));
        }
        for look in [
            Look::of(CreatureModel::Wraith, 42),
            Look::with_choice(
                CreatureModel::Human,
                42,
                Some(Variant {
                    woman: true,
                    ..default()
                }),
            )
            .dressed(Wardrobe::SylvanDuelist),
        ] {
            let (_, custom, _, _) = rogue_tests::spawn_one(&look);
            let panels: Vec<_> = custom
                .hip_garments
                .iter()
                .filter(|panel| panel.leg_relief().is_some())
                .collect();
            assert!(!panels.is_empty());
            assert!(panels.iter().all(|panel| panel.belt.is_none()));
        }
    }

    #[test]
    fn motion_bound_is_tight_for_rigid_frames_and_conservative_for_scaled_frames() {
        use bevy::math::Mat3A;
        let rotation = Mat3A::from_quat(Quat::from_rotation_y(0.72));
        assert!((matrix_bound(rotation) - 1.0).abs() < 1e-5);
        let stretch = Mat3A::from_diagonal(Vec3::new(1.4, 0.7, 1.1));
        for m in [
            rotation - Mat3A::IDENTITY,
            stretch * rotation,
            rotation * stretch,
        ] {
            for direction in [Vec3::X, Vec3::Y, Vec3::Z, Vec3::ONE.normalize()] {
                assert!((m * direction).length() <= matrix_bound(m) + 1e-6);
            }
        }
    }

    fn look() -> Look {
        Look::preview_adjusted(CreatureModel::Human, 22, |v| {
            *v = Variant {
                woman: true,
                build: 0,
                bust: 2,
                figure: 2,
                ..default()
            };
        })
        .composed(Wardrobe::Native, Equipment::default())
        .unwrap()
    }
    fn positions(meshes: &Assets<Mesh>, handle: &Handle<Mesh>) -> Vec<[f32; 3]> {
        let Some(VertexAttributeValues::Float32x3(points)) = meshes
            .get(handle)
            .unwrap()
            .attribute(Mesh::ATTRIBUTE_POSITION)
        else {
            panic!("positions");
        };
        points.clone()
    }
    #[test]
    fn close_skirts_follow_bent_knees_even_at_rest() {
        let profile = LegRelief::CLOSE;
        let weight = profile.pose_weight(0.0);
        let legs = ReliefLegs {
            upper_strength: 0.0,
            knee_y: -0.35,
            ankle_y: -0.68,
            knee: [Vec3::Z * 0.129 * weight, Vec3::Z * 0.089 * weight],
            ankle: [Vec3::Z * 0.04 * weight; 2],
            shin: None,
        };
        let knee = Vec3::new(0.08, -0.35, 0.13);
        assert!(profile.clearance(knee, legs).z > knee.z + 0.08);
        let waist = Vec3::new(0.08, 0.0, 0.13);
        assert_eq!(profile.clearance(waist, legs), waist);
        assert_eq!(LegRelief::SHROUD.pose_weight(0.0), 0.0);
        assert_eq!(LegRelief::FITTED.pose_weight(0.5), 0.5);
    }

    #[test]
    fn shin_contact_settles_from_idle_in_current_pose() {
        let before = [Affine3A::IDENTITY; 2];
        let now = [Affine3A::from_translation(Vec3::new(0.0, 0.0, 0.12)); 2];
        let idle = ReliefLegs {
            upper_strength: 0.0,
            knee_y: -0.35,
            ankle_y: -0.68,
            knee: [Vec3::ZERO; 2],
            ankle: [Vec3::ZERO; 2],
            shin: Some(ShinPose {
                frames: before,
                strength: 1.0,
            }),
        };
        let first = idle
            .settling(0.02, Some(now))
            .expect("decay even without stride pressure");
        let first_shin = first.shin.unwrap();
        assert_eq!(
            first_shin.frames, now,
            "never carry a stale stride frame into a fall"
        );
        assert!(first_shin.strength > 0.0 && first_shin.strength < 1.0);
        let second = first.settling(0.02, Some(now)).unwrap();
        assert!(second.shin.unwrap().strength < first_shin.strength);
        assert!(second.settling(0.16, Some(now)).is_none());
    }

    #[test]
    fn wraith_shroud_shares_pressure_without_lifting_or_moving_the_waist() {
        let neutral = ReliefLegs {
            upper_strength: 0.0,
            knee_y: -0.35,
            ankle_y: -0.68,
            knee: [Vec3::ZERO; 2],
            ankle: [Vec3::ZERO; 2],
            shin: None,
        };
        let stepping = ReliefLegs {
            knee: [Vec3::new(0.0, 0.05, 0.18), Vec3::NEG_Z * 0.12],
            ankle: [Vec3::Z * 0.24, Vec3::NEG_Z * 0.11],
            ..neutral
        };
        let waist = Vec3::new(0.12, 0.04, 0.13);
        let knee = Vec3::new(0.12, -0.28, 0.15);
        let seam = Vec3::new(0.07, -0.64, 0.19);
        assert_eq!(LegRelief::SHROUD.clearance(waist, stepping), waist);
        assert_eq!(LegRelief::SHROUD.clearance(knee, neutral), knee);
        assert!(LegRelief::SHROUD.clearance(knee, stepping).z > knee.z + 0.06);
        assert!(LegRelief::SHROUD.clearance(seam, stepping).z > seam.z + 0.09);
        assert_eq!(LegRelief::SHROUD.clearance(knee, stepping).y, knee.y);
        assert_eq!(LegRelief::SHROUD.clearance(seam, stepping).y, seam.y);
        let settling = stepping
            .settling(0.02, None)
            .expect("the first fall frame retains relief");
        assert!(LegRelief::SHROUD.clearance(seam, settling).z > seam.z);
        assert!(
            LegRelief::SHROUD.clearance(seam, settling).z
                < LegRelief::SHROUD.clearance(seam, stepping).z
        );
        assert!(
            stepping.settling(0.16, None).is_none(),
            "rest geometry resumes once pressure clears"
        );
        let fringe_root = seam + Vec3::new(0.006, -0.009, 0.005);
        assert!(
            (LegRelief::SHROUD.clearance(fringe_root, stepping)
                - LegRelief::SHROUD.clearance(seam, stepping))
            .length()
                < 0.025,
            "neighboring layers must still overlap where their meshes meet"
        );
    }

    #[test]
    fn native_wraith_skirt_and_tatter_strip_are_the_only_shroud_owners() {
        for model in [CreatureModel::Wraith, CreatureModel::Phantom] {
            let (_, rig, _, _) = rogue_tests::spawn_one(&Look::of(model, 42));
            let owners = rig
                .hip_garments
                .iter()
                .filter(|panel| panel.leg_relief().is_some())
                .map(|panel| panel.entity)
                .collect::<std::collections::HashSet<_>>();
            if model == CreatureModel::Wraith {
                assert_eq!(owners.len(), 2);
                let lengths = rig
                    .drapes
                    .iter()
                    .filter_map(|(entity, drape)| match drape {
                        Drape::Skirt(length) if owners.contains(entity) => Some(*length),
                        _ => None,
                    })
                    .collect::<Vec<_>>();
                assert_eq!(lengths.len(), 2);
                assert_eq!(
                    lengths[0], lengths[1],
                    "the skirt and its ragged edge must sway together"
                );
                assert!(owners
                    .iter()
                    .all(|entity| rig.skirt_layers.contains(entity)));
            } else {
                assert!(
                    owners.is_empty(),
                    "the Phantom's translucent layers are unchanged"
                );
            }
        }
    }

    #[test]
    fn upper_attachment_does_not_rise_through_fixed_belt() {
        let roots = [Vec3::new(0.1, -0.02, 0.0), Vec3::new(-0.1, -0.02, 0.0)];
        let legs = [
            Affine3A::from_rotation_translation(Quat::from_rotation_x(-0.6), roots[0]),
            Affine3A::from_rotation_translation(Quat::from_rotation_x(0.6), roots[1]),
        ];
        for y in [-0.04, -0.02, 0.0, 0.02, 0.04] {
            for x in [-0.18, 0.18] {
                let point = Vec3::new(x, y, 0.13);
                if y >= 0.0 {
                    assert_eq!(
                        follow(point, roots, legs),
                        point,
                        "upper attachment slides away from belt"
                    );
                }
                assert!(
                    follow(point, roots, legs).y <= y + 1e-6,
                    "upper attachment lifted at {point:?}"
                );
            }
        }
    }

    #[test]
    fn single_leg_shortcuts_match_the_continuous_blend_at_seams() {
        let roots = [Vec3::X * 0.1, Vec3::NEG_X * 0.1];
        let legs = [
            Affine3A::from_rotation_translation(Quat::from_rotation_x(0.7), roots[0]),
            Affine3A::from_rotation_translation(Quat::from_rotation_x(-0.5), roots[1]),
        ];
        for x in [-0.2, -0.04, -0.039, 0., 0.039, 0.04, 0.2] {
            for y in [0.03, 0., -0.04, -0.079, -0.08, -0.12, -0.5] {
                let p = Vec3::new(x, y, 0.12);
                let side = animation::ease((x + 0.04) / 0.08);
                let left = legs[0].transform_point3(p - roots[0]);
                let right = legs[1].transform_point3(p - roots[1]);
                let mut expected = p.lerp(right.lerp(left, side), animation::ease(-y / 0.08));
                if expected.y > y {
                    expected.y = y + (expected.y - y) * animation::ease((-0.04 - y) / 0.08);
                }
                assert_eq!(follow(p, roots, legs), expected);
            }
        }
    }

    #[test]
    fn pinned_waist_and_same_side_layer_thickness_survive_motion() {
        let roots = [Vec3::new(0.1, -0.02, 0.0), Vec3::new(-0.1, -0.02, 0.0)];
        let legs = [
            Affine3A::from_rotation_translation(Quat::from_rotation_x(0.7), roots[0]),
            Affine3A::from_rotation_translation(Quat::from_rotation_x(-0.5), roots[1]),
        ];
        for x in [-0.2, -0.02, 0.0, 0.02, 0.2] {
            let p = Vec3::new(x, 0.04, 0.12);
            assert_eq!(follow(p, roots, legs), p);
        }
        for x in [-0.2, 0.2] {
            let inner = Vec3::new(x, -0.12, 0.12);
            let outer = inner + Vec3::Z * 0.007;
            let a = follow(inner, roots, legs);
            let b = follow(outer, roots, legs);
            assert!((a.distance(b) - 0.007).abs() < 1e-6);
            assert!(a.distance(inner) > 0.02);
        }
    }
    #[test]
    fn long_garments_and_aprons_keep_their_existing_motion_owners() {
        let princess = Look::preview_adjusted(CreatureModel::Human, 22, |v| v.woman = true)
            .dressed(Wardrobe::RoyalPrincess);
        let (_, rig, _, _) = rogue_tests::spawn_one(&princess);
        assert!(!rig.skirt_layers.is_empty());
        assert!(rig.hip_garments.is_empty());
        let arcanist = Look::preview_adjusted(CreatureModel::RedMage, 22, |v| v.woman = true)
            .dressed(Wardrobe::Native);
        let (_, rig, _, _) = rogue_tests::spawn_one(&arcanist);
        assert!(
            rig.robe.is_some(),
            "bestiary Red Arcanist retains its fitted robe"
        );
        assert!(rig.hip_garments.is_empty());
        let mut equipment = Equipment::default();
        equipment.select("apron").unwrap();
        let apron = look().composed(Wardrobe::Native, equipment).unwrap();
        let (_, rig, _, meshes) = rogue_tests::spawn_one(&apron);
        assert!(!rig.aprons.is_empty());
        let overlay = rig.aprons[0].entity;
        assert!(rig.hip_garments.iter().all(|p| p.entity != overlay));
        let retained = rig
            .hip_garments
            .iter()
            .find(|p| rig.skirt_layers.contains(&p.entity) && p.motion == PanelMotion::Thigh)
            .expect("the apron must preserve the inner short tunic's own thigh motion");
        let mut faces = Vec::new();
        retained.append_retained_contact(
            &rig.skirt_layers,
            overlay,
            &|_| Some(Affine3A::IDENTITY),
            Affine3A::IDENTITY,
            &meshes,
            &mut faces,
        );
        let count = faces.len();
        assert!(count > 100, "actual retained private mesh supplies contact");
        // Missing ownership and a self-reference must not publish any faces.
        for (layers, overlay) in [(&[][..], overlay), (&rig.skirt_layers[..], retained.entity)] {
            retained.append_retained_contact(
                layers,
                overlay,
                &|_| Some(Affine3A::IDENTITY),
                Affine3A::IDENTITY,
                &meshes,
                &mut faces,
            );
        }
        assert_eq!(faces.len(), count);
    }

    #[test]
    fn separately_fitted_hip_decorations_are_not_left_on_a_rigid_baseline() {
        for model in [CreatureModel::Orc, CreatureModel::Troll] {
            let look =
                Look::preview_adjusted(model, 22, |v| v.woman = true).dressed(Wardrobe::Native);
            let (_, rig, _, _) = rogue_tests::spawn_one(&look);
            assert!(!rig.skirt_layers.is_empty());
            assert!(
                rig.hip_garments.is_empty(),
                "{model:?} hip decorations still use their original retained surface"
            );
        }
    }

    #[test]
    fn idle_distance_budget_keeps_panels_together_and_rejoins_full_motion() {
        check_idle_panels(34.);
    }

    #[test]
    fn mid_range_idle_panels_reuse_meshes_and_rejoin_motion() {
        check_idle_panels(14.);
    }

    #[test]
    fn nearby_idle_panels_check_every_pose_and_reuse_only_tiny_changes() {
        check_idle_panels(8.5);
    }

    #[test]
    fn small_idle_panels_follow_the_rendered_viewport() {
        check_panels(8.5, Some(540), true);
        check_panels(8.5, Some(900), false);
    }

    fn check_idle_panels(distance: f32) {
        check_panels(distance, None, distance > 10.);
    }

    fn paced_actor(
        look: Look,
        distance: f32,
        viewport_height: Option<u32>,
        pace: bool,
    ) -> (App, Entity, Entity) {
        use crate::render_profile::RenderProfile;
        let (mut app, root) = rogue_tests::animate_look(look, 2, |_| Vec3::ZERO);
        app.init_resource::<animation::MotionProfile>();
        app.insert_resource(RenderProfile {
            pace_hips: pace,
            ..RenderProfile::full()
        });
        let world = app.world_mut();
        let mut view = Camera::default();
        if let Some(height) = viewport_height {
            view.viewport = Some(bevy::camera::Viewport {
                physical_size: UVec2::new(16 * height / 9, height),
                ..default()
            });
            view.computed.clip_from_view = Projection::default().get_clip_from_view();
        }
        let camera = world
            .spawn((
                Camera3d::default(),
                view,
                GlobalTransform::from_xyz(0., 0., distance),
            ))
            .id();
        let label = world.spawn_empty().id();
        let ring = world.spawn_empty().id();
        world.entity_mut(root).insert(crate::ActorBody {
            appearance: crate::creatures::BodyAppearance::new(CreatureModel::Human, None, None),
            appearance_key: String::new(),
            wearing: default(),
            hostile: false,
            goal: Vec3::ZERO,
            walk: default(),
            own: false,
            label,
            ring,
            name: String::new(),
            height: 1.8,
        });
        (app, root, camera)
    }

    fn check_panels(distance: f32, viewport_height: Option<u32>, stagger: bool) {
        let (mut paced, actor, camera) = paced_actor(look(), distance, viewport_height, true);
        let (mut reference, other, _) = paced_actor(look(), distance, viewport_height, false);
        assert!(
            paced
                .world()
                .get::<Rig>(actor)
                .unwrap()
                .hip_garments
                .iter()
                .any(|panel| panel.upper_thigh.is_some()),
            "exercise the composed short-tunic contact path in the budget oracle"
        );
        // Evaluate every original vertex independently in the full-rate
        // reference, including both sides of painted and hard-normal seams.
        for panel in &mut reference
            .world_mut()
            .get_mut::<Rig>(other)
            .unwrap()
            .hip_garments
        {
            let dense = panel.rest_vertices().collect();
            panel.rest = dense;
            if let Some(corners) = panel.corners.take() {
                if let Some(weights) = &mut panel.front_swing {
                    *weights = corners.iter().map(|&i| weights[i as usize]).collect();
                }
                if let Some(contact) = &mut panel.upper_thigh {
                    contact.samples = corners
                        .iter()
                        .map(|&i| contact.samples[i as usize])
                        .collect();
                }
            }
        }
        let points = |app: &App, actor| {
            let world = app.world();
            let meshes = world.resource::<Assets<Mesh>>();
            world
                .get::<Rig>(actor)
                .unwrap()
                .hip_garments
                .iter()
                .flat_map(|panel| positions(meshes, &panel.mesh))
                .collect::<Vec<_>>()
        };
        let mut skipped = 0;
        let mut deferred = 0;
        let mut player_reuses = 0;
        let mut bounded = 0;
        let mut peak = 0.0_f32;
        for step in 0..96 {
            for (app, id) in [(&mut paced, actor), (&mut reference, other)] {
                if step == 60 {
                    app.world_mut()
                        .get_mut::<Anim>(id)
                        .unwrap()
                        .snap(Vec3::ZERO);
                }
                if step >= 80 {
                    app.world_mut()
                        .get_mut::<Transform>(id)
                        .unwrap()
                        .translation
                        .z += 0.03;
                }
                app.update();
            }
            let profile = paced.world().resource::<animation::MotionProfile>();
            assert_eq!(profile.hip_wearers, 1);
            let shown = points(&paced, actor);
            let full = points(&reference, other);
            assert!(!shown.is_empty());
            assert_eq!(shown.len(), full.len());
            deferred += usize::from(profile.hip_fits == 0);
            let player = (71..80).contains(&step);
            let nearby = !stagger || player;
            if player {
                player_reuses += profile.hip_reuses;
            }
            if nearby {
                assert_eq!(profile.hip_fits, 1, "nearby poses must never be skipped");
            }
            bounded += profile.hip_bound_reuses;
            if profile.hip_bound_reuses > 0 {
                assert_eq!(profile.hip_reuses, 1);
            }
            if nearby || profile.hip_bound_reuses > 0 {
                let garments = &paced.world().get::<Rig>(actor).unwrap().hip_garments;
                let scales = garments
                    .iter()
                    .flat_map(|p| std::iter::repeat_n(p.scale, p.rest_vertices().len()));
                let limit = if nearby { 0.0015 } else { 0.003 };
                for ((a, b), scale) in shown.iter().zip(&full).zip(scales) {
                    assert!(
                        ((Vec3::from_array(*a) - Vec3::from_array(*b)) * scale).length() <= limit
                    );
                }
            }
            if profile.hip_fits == 0 || profile.hip_reuses > 0 {
                assert!(
                    (1..60).contains(&step) || (player && viewport_height.is_some() && step > 71),
                    "skipped frame {step}"
                );
                skipped += 1;
                for (a, b) in shown.iter().zip(full) {
                    peak = peak.max(Vec3::from_array(*a).distance(Vec3::from_array(b)));
                }
            } else {
                assert_eq!(shown, full, "all layers must catch up together");
            }
            if step == 60 {
                *paced
                    .world_mut()
                    .get_mut::<GlobalTransform>(camera)
                    .unwrap() = GlobalTransform::IDENTITY;
            }
            if step == 70 {
                *paced
                    .world_mut()
                    .get_mut::<GlobalTransform>(camera)
                    .unwrap() = GlobalTransform::from_xyz(0., 0., 34.);
                paced
                    .world_mut()
                    .get_mut::<crate::ActorBody>(actor)
                    .unwrap()
                    .own = true;
            }
            if step == 79 {
                paced
                    .world_mut()
                    .get_mut::<crate::ActorBody>(actor)
                    .unwrap()
                    .own = false;
            }
        }
        assert_eq!(
            player_reuses > 0,
            viewport_height.is_some(),
            "only reuse player panels with a measured projection"
        );
        // The three-frame cadence alone skips at most 40 frames here.
        // Subpixel changes on a scheduled fit should also reuse the mesh.
        assert!(bounded > 0, "idle fits still evaluate every vertex");
        assert_eq!(deferred > 0, stagger, "{deferred} deferred fits");
        if !stagger {
            assert!(skipped > 0, "no nearby reuse");
        } else {
            assert!(skipped > 40, "only skipped {skipped} idle frames");
        }
        assert!(peak < 0.01, "idle panel drift {peak}");
    }

    #[test]
    fn paced_armored_skirts_keep_layer_order_and_catch_up_near_the_player() {
        use crate::creatures::skirt_contact_tests::front_depth;
        let mut equipment = Equipment::default();
        equipment.select("plate-mail").unwrap();
        let look = Look::with_choice(
            CreatureModel::Human,
            42,
            Some(Variant {
                woman: true,
                ..default()
            }),
        )
        .dressed(Wardrobe::Courtier)
        .equipped(equipment);
        let (mut paced, actor, camera) = paced_actor(look.clone(), 34.0, None, true);
        let (mut full, other, _) = paced_actor(look, 34.0, None, false);
        let shapes =
            |app: &App, root: Entity| {
                let world = app.world();
                let rig = world.get::<Rig>(root).unwrap();
                let meshes = world.resource::<Assets<Mesh>>();
                let mut layers = [Vec::new(), Vec::new()];
                for (index, &entity) in rig.skirt_layers[..2].iter().enumerate() {
                    let at = world.get::<Transform>(entity).unwrap().compute_affine();
                    for panel in rig.hip_garments.iter().filter(|p| p.entity == entity) {
                        let frame = at * Affine3A::from_scale(panel.scale);
                        let mesh = meshes.get(&panel.mesh).unwrap();
                        let points = positions(meshes, &panel.mesh);
                        let indices: Vec<_> = mesh.indices().unwrap().iter().collect();
                        layers[index].extend(
                            indices.as_chunks::<3>().0.iter().map(|tri| {
                                tri.map(|i| frame.transform_point3(Vec3::from(points[i])))
                            }),
                        );
                    }
                    assert!(!layers[index].is_empty());
                }
                layers
            };
        let mut deferred = 0;
        let mut samples = 0;
        for step in 0..80 {
            if step == 62 {
                *paced
                    .world_mut()
                    .get_mut::<GlobalTransform>(camera)
                    .unwrap() = GlobalTransform::IDENTITY;
            }
            for (app, id) in [(&mut paced, actor), (&mut full, other)] {
                if !(30..70).contains(&step) {
                    app.world_mut()
                        .get_mut::<Transform>(id)
                        .unwrap()
                        .translation
                        .z += 0.022;
                }
                app.update();
            }
            let profile = paced.world().resource::<animation::MotionProfile>();
            deferred += usize::from(profile.hip_fits == 0);
            if ![8, 16, 29, 42, 60, 63, 72, 79].contains(&step) {
                continue;
            }
            let shown = shapes(&paced, actor);
            let reference = shapes(&full, other);
            for xi in [-15, -12, -9, 9, 12, 15] {
                for yi in [-16, -12, -8, -4] {
                    let x = xi as f32 * 0.01 + 0.0003;
                    let y = yi as f32 * 0.01 + 0.0004;
                    let depth = |layers: &[Vec<[Vec3; 3]>; 2]| {
                        let outside = front_depth(&layers[0], x, y).filter(|z| *z > 0.0)?;
                        let inside = front_depth(&layers[1], x, y).filter(|z| *z > 0.0)?;
                        Some(outside - inside)
                    };
                    if let (Some(shown), Some(full)) = (depth(&shown), depth(&reference)) {
                        samples += 1;
                        assert!(
                            shown >= -0.015,
                            "paced inner panel crosses armour at {step}/{x}/{y}: {shown:.3}"
                        );
                        if step >= 62 {
                            assert!(
                                (shown - full).abs() < 0.004,
                                "nearby layered gap must catch up to full rate at {step}"
                            );
                        }
                    }
                }
            }
        }
        assert!(deferred > 0, "exercise distant idle deferral");
        assert!(samples >= 60, "exercise real overlapping faces");
    }

    #[test]
    fn private_panel_templates_stay_off_the_gpu() {
        use bevy::asset::RenderAssetUsages;
        let (_, rig, _, meshes) = rogue_tests::spawn_one(&look());
        assert!(!rig.hip_garments.is_empty());
        for panel in &rig.hip_garments {
            let worn = meshes.get(&panel.mesh).unwrap();
            assert!(worn
                .asset_usage
                .contains(RenderAssetUsages::MAIN_WORLD | RenderAssetUsages::RENDER_WORLD));
            let (_, template) = meshes.iter().find(|(id, mesh)| {
                *id != panel.mesh.id()
                    && mesh.count_vertices() == panel.rest_vertices().len()
                    && matches!(mesh.attribute(Mesh::ATTRIBUTE_POSITION),
                        Some(VertexAttributeValues::Float32x3(points)) if points.iter().zip(panel.rest_vertices())
                            .all(|(p, rest)| Vec3::from_array(*p) == rest))
            }).expect("retained garment template");
            assert_eq!(template.asset_usage, RenderAssetUsages::MAIN_WORLD);
        }
    }

    #[test]
    fn deformed_normals_follow_fine_hip_panels_and_seams() {
        let (_, mut rig, _, mut meshes) = rogue_tests::spawn_one(&look());
        let roots = [rig.rest[J::LegL as usize], rig.rest[J::LegR as usize]];
        let moving = [
            Affine3A::from_rotation_translation(Quat::from_rotation_x(0.6), roots[0]),
            Affine3A::from_rotation_translation(Quat::from_rotation_x(-0.4), roots[1]),
        ];
        place(
            &mut rig.hip_garments,
            roots,
            moving,
            Affine3A::IDENTITY,
            None,
            |_| Some(Affine3A::IDENTITY),
            &mut meshes,
            0.0,
        );
        super::super::animation::publication::assert_deformed_normals(
            rig.hip_garments.iter().filter_map(|panel| {
                let mesh = meshes.get(&panel.mesh).unwrap();
                let points = positions(&meshes, &panel.mesh);
                points
                    .iter()
                    .zip(panel.rest_vertices())
                    .any(|(p, r)| Vec3::from_array(*p).distance_squared(r) >= 1e-14)
                    .then_some(mesh)
            }),
        );
    }

    #[test]
    fn instances_own_meshes_and_restore_immutable_rest_after_reset() {
        let look = look();
        let (mut world, mut rig, mut library, mut meshes) = rogue_tests::spawn_one(&look);
        assert!(!rig.hip_garments.is_empty());
        let topology: Vec<Vec<usize>> = rig
            .hip_garments
            .iter()
            .map(|panel| {
                meshes
                    .get(&panel.mesh)
                    .unwrap()
                    .indices()
                    .unwrap()
                    .iter()
                    .collect()
            })
            .collect();
        let material_ids = |rig: &Rig, world: &World| {
            rig.hip_garments
                .iter()
                .flat_map(|panel| {
                    world
                        .get::<Children>(panel.entity)
                        .unwrap()
                        .iter()
                        .map(|child| {
                            world
                                .get::<MeshMaterial3d<StandardMaterial>>(child)
                                .unwrap()
                                .0
                                .id()
                        })
                })
                .collect::<Vec<_>>()
        };
        let materials = material_ids(&rig, &world);
        let before: std::collections::HashMap<_, _> = meshes
            .iter()
            .filter_map(|(id, mesh)| {
                let VertexAttributeValues::Float32x3(p) =
                    mesh.attribute(Mesh::ATTRIBUTE_POSITION)?
                else {
                    return None;
                };
                Some((id, p.clone()))
            })
            .collect();
        let parent = world.spawn(Transform::default()).id();
        let mut queue = bevy::ecs::world::CommandQueue::default();
        let other = spawn(
            &mut Commands::new(&mut queue, &world),
            &mut library,
            &mut meshes,
            parent,
            &look,
        );
        queue.apply(&mut world);
        assert_eq!(
            material_ids(&other, &world),
            materials,
            "materials remain shared between private geometry owners"
        );
        assert_eq!(other.hip_garments.len(), rig.hip_garments.len());
        for (a, b) in rig.hip_garments.iter().zip(&other.hip_garments) {
            assert_eq!(
                positions(&meshes, &a.mesh),
                positions(&meshes, &b.mesh),
                "ownership must not change emitted geometry"
            );
        }
        for panel in &other.hip_garments {
            assert!(rig
                .hip_garments
                .iter()
                .all(|first| first.mesh.id() != panel.mesh.id()));
        }
        let roots = [rig.rest[J::LegL as usize], rig.rest[J::LegR as usize]];
        let neutral = roots.map(Affine3A::from_translation);
        let moving = [
            Affine3A::from_rotation_translation(Quat::from_rotation_x(0.6), roots[0]),
            Affine3A::from_rotation_translation(Quat::from_rotation_x(-0.4), roots[1]),
        ];
        place(
            &mut rig.hip_garments,
            roots,
            moving,
            Affine3A::IDENTITY,
            None,
            |_| Some(Affine3A::IDENTITY),
            &mut meshes,
            0.0,
        );
        assert!(rig
            .hip_garments
            .iter()
            .any(|panel| positions(&meshes, &panel.mesh) != before[&panel.mesh.id()]));
        for (id, points) in &before {
            if !rig.hip_garments.iter().any(|panel| panel.mesh.id() == *id) {
                let VertexAttributeValues::Float32x3(after) = meshes
                    .get(*id)
                    .unwrap()
                    .attribute(Mesh::ATTRIBUTE_POSITION)
                    .unwrap()
                else {
                    panic!();
                };
                assert_eq!(after, points, "cached and unrelated meshes stay immutable");
            }
        }
        for (panel, expected) in rig.hip_garments.iter().zip(&topology) {
            assert_eq!(
                meshes
                    .get(&panel.mesh)
                    .unwrap()
                    .attribute(crate::surface::REST_POSITION)
                    .and_then(VertexAttributeValues::as_float3),
                Some(before[&panel.mesh.id()].as_slice()),
                "the fitted panel moves without sliding its pattern"
            );
            assert_eq!(
                &meshes
                    .get(&panel.mesh)
                    .unwrap()
                    .indices()
                    .unwrap()
                    .iter()
                    .collect::<Vec<_>>(),
                expected,
                "motion does not remove faces or introduce openings"
            );
        }
        rig.reset_presentation();
        assert!(rig.hip_garments.iter().all(|panel| panel.last.is_none()));
        place(
            &mut rig.hip_garments,
            roots,
            neutral,
            Affine3A::IDENTITY,
            None,
            |_| Some(Affine3A::IDENTITY),
            &mut meshes,
            0.0,
        );
        for panel in &rig.hip_garments {
            assert_eq!(positions(&meshes, &panel.mesh), before[&panel.mesh.id()]);
            let Some(VertexAttributeValues::Float32x3(normals)) = meshes
                .get(&panel.mesh)
                .unwrap()
                .attribute(Mesh::ATTRIBUTE_NORMAL)
            else {
                panic!("normals");
            };
            assert_eq!(normals, &panel.normals);
        }
        // Scene preload remaps every private handle and invalidates its pose key.
        let old: Vec<_> = rig.hip_garments.iter().map(|p| p.mesh.id()).collect();
        rig.map_render_references(
            |e| e,
            |h| {
                let mesh = meshes.get(h).unwrap().clone();
                meshes.add(mesh)
            },
        );
        for panel in &rig.hip_garments {
            assert!(!old.contains(&panel.mesh.id()));
            assert!(panel.last.is_none());
        }
    }
}

#[test]
fn knee_contact_ray_exit_tracks_the_full_posed_shin_frame() {
    let pose = Affine3A::from_rotation_translation(
        Quat::from_rotation_y(0.55) * Quat::from_rotation_x(0.31),
        Vec3::new(0.12, -0.34, 0.18),
    );
    let center = Vec3::new(0., 0., 0.03);
    let radii = Vec3::new(0.07, 0.07, 0.06);
    let world_center = pose.transform_point3(center);
    let direction = pose.transform_vector3(Vec3::Z);
    let point = world_center - direction * 0.1;
    let distance = KneeContact::exit(point, direction, center, radii, pose.inverse());
    assert!((distance - 0.16).abs() < 1e-5);
    let outside = world_center + direction * 0.08;
    assert_eq!(
        KneeContact::exit(outside, direction, center, radii, pose.inverse()),
        0.
    );
    let beside = world_center + pose.transform_vector3(Vec3::X) * 0.2;
    assert_eq!(
        KneeContact::exit(beside, direction, center, radii, pose.inverse()),
        0.
    );
}

#[test]
fn split_hem_yield_releases_below_the_knee_not_at_the_waist() {
    let legs = ReliefLegs {
        upper_strength: 0.0,
        knee_y: -0.35,
        ankle_y: -0.68,
        knee: [Vec3::Z * 0.18; 2],
        ankle: [Vec3::Z * 0.18; 2],
        shin: None,
    };
    let closed = LegRelief::CLOSE;
    let split = LegRelief::CLOSE_SPLIT;
    // The upper body, waist and supported knee all use the same relief.
    for y in [0.0, -0.12, legs.knee_y] {
        let point = Vec3::new(0.12, y, 0.18);
        assert_eq!(closed.clearance(point, legs), split.clearance(point, legs));
    }
    // The cut retains its freedom at the ankle and changes continuously
    // across the shin instead of following a whole-panel gain.
    let correction = |profile: LegRelief, y| {
        let point = Vec3::new(0.12, y, 0.18);
        profile.clearance(point, legs).distance(point)
    };
    let heel = correction(split, legs.ankle_y);
    assert!(heel < correction(closed, legs.ankle_y) * 0.65);
    let mut previous = correction(split, legs.knee_y);
    for i in 1..=100 {
        let y = legs.knee_y + (legs.ankle_y - legs.knee_y) * i as f32 / 100.0;
        let displacement = correction(split, y);
        assert!((displacement - previous).abs() < 0.005);
        previous = displacement;
    }
}
