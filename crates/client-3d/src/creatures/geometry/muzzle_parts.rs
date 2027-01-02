//! Recessed paired features on sculpted faces and muzzles. The same
//! cavity field owns the inset geometry and its pigment, not a dark blob
//! sitting in front of the anatomy.
use super::{surface::pigment_edge, *};
use crate::sdf::{Sculpt, Shape::Ellipsoid};

#[derive(Clone, Copy)]
enum Facing {
    Forward,
    Upward,
}

impl Facing {
    fn outward(self) -> Vec3 {
        match self {
            Self::Forward => Vec3::Z,
            Self::Upward => Vec3::Y,
        }
    }

    fn radial_depth(self, radii: Vec3) -> f32 {
        match self {
            Self::Forward => radii.z,
            Self::Upward => radii.y,
        }
    }

    fn coordinates(self, q: Vec3) -> (f32, f32) {
        match self {
            Self::Forward => (-q.z, q.xy().length()),
            Self::Upward => (-q.y, q.xz().length()),
        }
    }
}

pub(super) struct PairedRecess {
    centers: [Vec3; 2],
    radii: Vec3,
    facing: Facing,
}

impl PairedRecess {
    /// Cast from in front of the face toward its actual surface. Radii are
    /// measured in the same local XYZ frame as the sculpt.
    pub(super) fn seat(skull: &mut Sculpt, hint: Vec3, spread: f32, radii: Vec3) -> Self {
        Self::seat_facing(skull, hint, spread, radii, Facing::Forward)
    }

    /// Dorsal nostrils are cut into the upper snout with the same bounded
    /// pigment field, rather than sitting on its surface.
    pub(super) fn seat_above(skull: &mut Sculpt, hint: Vec3, spread: f32, radii: Vec3) -> Self {
        Self::seat_facing(skull, hint, spread, radii, Facing::Upward)
    }

    fn seat_facing(
        skull: &mut Sculpt,
        hint: Vec3,
        spread: f32,
        radii: Vec3,
        facing: Facing,
    ) -> Self {
        let outward = facing.outward();
        let depth = facing.radial_depth(radii);
        let centers = [-1.0, 1.0].map(|side| {
            skull.onto(hint + Vec3::X * (side * spread), -outward) + outward * depth * 0.2
        });
        for center in centers {
            skull.carve(Ellipsoid(center, radii), depth * 0.15);
        }
        Self {
            centers,
            radii,
            facing,
        }
    }

    pub(super) fn coverage(&self, at: Vec3) -> f32 {
        self.centers
            .iter()
            .map(|&center| {
                let q = (at - center) / self.radii;
                let (depth, lateral) = self.facing.coordinates(q);
                // Deep cavity is darkest; the rim blends into the coat and
                // the bounded field cannot darken the back of the muzzle.
                pigment_edge(depth, 0.22, 0.18)
                    * pigment_edge(1.0 - lateral, 0.0, 0.14)
                    * pigment_edge(1.35 - depth, 0.0, 0.13)
            })
            .fold(0.0, f32::max)
    }
}

/// A closed lip seam follows the lower muzzle from the cheek's mouth
/// corner to the rounded front. It is a soft, bounded pigment field on
/// the owning surface, not a floating strip or a second jaw.
#[derive(Clone, Copy)]
pub(super) struct LipCrease {
    corner: Vec2,
    front: Vec2,
    half_width: f32,
}

impl LipCrease {
    /// The points use (forward distance, height) in snout-local units.
    pub(super) fn closed(corner: Vec2, front: Vec2, half_width: f32) -> Self {
        debug_assert!(front.x > corner.x && half_width > 0.0);
        Self {
            corner,
            front,
            half_width,
        }
    }

    pub(super) fn coverage(self, at: Vec3) -> f32 {
        let t = ((at.z - self.corner.x) / (self.front.x - self.corner.x)).clamp(0.0, 1.0);
        let y = self.corner.y + (self.front.y - self.corner.y) * t;
        let corner = pigment_edge(
            at.z,
            self.corner.x + self.half_width * 2.0,
            self.half_width * 2.0,
        );
        let line = 1.0 - pigment_edge((at.y - y).abs(), self.half_width, self.half_width * 0.70);
        corner * line
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn upward_recesses_share_the_same_bounded_pigment_field() {
        let mut skull = Sculpt::default();
        skull.add(
            Ellipsoid(Vec3::new(0.0, -0.05, 0.29), Vec3::new(0.083, 0.066, 0.095)),
            0.0,
        );
        let hint = Vec3::new(0.043, 0.20, 0.29);
        let before = skull.onto(hint, Vec3::NEG_Y);
        let pair = PairedRecess::seat_above(
            &mut skull,
            hint.with_x(0.0),
            hint.x,
            Vec3::new(0.014, 0.019, 0.020),
        );
        let after = skull.onto(hint, Vec3::NEG_Y);
        assert!((before.y - after.y) > 0.008);
        assert!(pair.coverage(after) > 0.8);
        assert!(pair.coverage(after.with_x(0.0)) < 0.01);
        assert!(pair.coverage(after - Vec3::Y * 0.1) < 0.01);
    }

    #[test]
    fn recessed_nostrils_displace_the_muzzle_skin_and_darkening_stays_local() {
        let mut skull = Sculpt::default();
        skull.add(
            Ellipsoid(Vec3::new(0.0, -0.05, 0.29), Vec3::new(0.083, 0.066, 0.095)),
            0.0,
        );
        let hint = Vec3::new(0.043, -0.045, 0.46);
        let before = skull.onto(hint, Vec3::NEG_Z);
        let pair = PairedRecess::seat(
            &mut skull,
            hint.with_x(0.0),
            hint.x,
            Vec3::new(0.014, 0.019, 0.020),
        );
        let after = skull.onto(hint, Vec3::NEG_Z);
        assert!((before.z - after.z) > 0.008, "a genuine recessed nostril");
        assert!(pair.coverage(after) > 0.8, "recess inherits dark pigment");
        assert!(pair.coverage(after.with_x(0.0)) < 0.01);
        assert!(pair.coverage(after - Vec3::Z * 0.1) < 0.01);
    }

    #[test]
    fn closed_lip_crease_tapers_at_corner_and_stays_within_its_height() {
        let seam = LipCrease::closed(Vec2::new(0.21, -0.087), Vec2::new(0.37, -0.101), 0.007);
        let at = Vec3::new(0.063, -0.094, 0.29);
        assert!(seam.coverage(at) > 0.9);
        assert_eq!(seam.coverage(at.with_z(0.19)), 0.0);
        assert_eq!(seam.coverage(at + Vec3::Y * 0.025), 0.0);
        assert_eq!(seam.coverage(at - Vec3::Y * 0.025), 0.0);
        assert_eq!(seam.coverage(at), seam.coverage(at.with_x(-at.x)));
    }
}
