//! Recessed paired nostrils in a forward-facing sculpted muzzle. The same
//! cavity field owns the inset geometry and its pigment, not a dark blob
//! sitting in front of the nose.
use super::{surface::pigment_edge, *};
use crate::sdf::{Sculpt, Shape::Ellipsoid};

pub(super) struct NostrilPair {
    centers: [Vec3; 2],
    radii: Vec3,
}

impl NostrilPair {
    /// Cast from in front of the muzzle toward its actual surface. Radii are
    /// measured in the same snout-local XYZ frame as the sculpt.
    pub(super) fn seat(skull: &mut Sculpt, hint: Vec3, spread: f32, radii: Vec3) -> Self {
        let centers = [-1.0, 1.0].map(|side| {
            skull.onto(hint + Vec3::X * (side * spread), Vec3::NEG_Z) + Vec3::Z * radii.z * 0.2
        });
        for center in centers {
            skull.carve(Ellipsoid(center, radii), radii.z * 0.15);
        }
        Self { centers, radii }
    }

    pub(super) fn coverage(&self, at: Vec3) -> f32 {
        self.centers
            .iter()
            .map(|&center| {
                let q = (at - center) / self.radii;
                let depth = -q.z;
                // Deep cavity is darkest; the rim blends into the coat and
                // the bounded field cannot darken the back of the muzzle.
                pigment_edge(depth, 0.22, 0.18)
                    * pigment_edge(1.0 - q.xy().length(), 0.0, 0.14)
                    * pigment_edge(1.35 - depth, 0.0, 0.13)
            })
            .fold(0.0, f32::max)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn recessed_nostrils_displace_the_muzzle_skin_and_darkening_stays_local() {
        let mut skull = Sculpt::default();
        skull.add(
            Ellipsoid(Vec3::new(0.0, -0.05, 0.29), Vec3::new(0.083, 0.066, 0.095)),
            0.0,
        );
        let hint = Vec3::new(0.043, -0.045, 0.46);
        let before = skull.onto(hint, Vec3::NEG_Z);
        let pair = NostrilPair::seat(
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
}
