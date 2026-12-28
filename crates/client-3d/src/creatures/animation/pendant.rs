//! Bounded contact of rigid pendants, resolved after the authored motion.
//! The ornament remains on its original pivot and arc; body contact only
//! redirects the swing when its end would enter the supporting mass.
use super::*;
use crate::creatures::anatomy::PendantContact;

/// In the mount frame, redirect a colliding direction along a stable
/// escape arc to a non-intersecting point at the original length. Twelve
/// bounded bisection samples suffice; there is no per-frame mesh access.
fn avoid_sphere(rotation: Quat, center: Vec3, obstacle: Vec3, radius: f32) -> Quat {
    let tip = rotation * center;
    if tip.distance_squared(obstacle) >= radius * radius {
        return rotation;
    }
    let length = center.length();
    let distance = obstacle.length();
    if length < 1e-6 || distance < 1e-6 {
        return rotation;
    }
    let direction = tip / length;
    let axis = obstacle / distance;
    // Law of cosines: the boundary is the rim of the obstructed cone.
    let limit = ((distance * distance + length * length - radius * radius)
        / (2. * distance * length))
        .clamp(-1., 1.);
    // Choose a stable escape arc toward the free front of the body.
    // Nearest-point projection around the obstructed cone flips at its axis
    // when a swinging weight crosses from one side of the support to the
    // other. A fixed free direction avoids that discontinuity.
    let forward = Vec3::Z - axis * axis.z;
    let tangent = forward.normalize_or(axis.any_orthonormal_vector());
    let safe_dot = (limit - 0.25).clamp(-1., 1.);
    let safe = axis * safe_dot + tangent * (1. - safe_dot * safe_dot).sqrt();
    let (mut low, mut high) = (0., 1.);
    for _ in 0..12 {
        let t = (low + high) * 0.5;
        let trial = direction.lerp(safe, t).normalize_or(safe);
        if trial.dot(axis) > limit {
            low = t;
        } else {
            high = t;
        }
    }
    let clear = direction.lerp(safe, high).normalize_or(safe);
    (Quat::from_rotation_arc(direction, clear) * rotation).normalize()
}

fn relative_support(p: &Pose, rig: &Rig, contact: PendantContact) -> Vec3 {
    let mount = contact.mount as usize;
    let joint = contact.joint as usize;
    let support = contact.support as usize;
    let mount_at = rig.rest[mount] + p.off[mount];
    let support_at = rig.rest[support] + p.off[support];
    // Both neighboring joints share the same parent; go directly from
    // sibling position into the pendant hinge's local reference frame.
    p.rot[mount].inverse() * (support_at - mount_at) - (rig.rest[joint] + p.off[joint])
}

pub(super) fn fit(p: &mut Pose, rig: &Rig) {
    let Some(contacts) = &rig.pendant_contacts else {
        return;
    };
    for &contact in contacts.iter() {
        let joint = contact.joint as usize;
        let obstacle = relative_support(p, rig, contact);
        p.rot[joint] = avoid_sphere(
            p.rot[joint],
            contact.center,
            obstacle,
            contact.radius + contact.support_radius,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pendant_projection_keeps_clear_arc_and_leaves_free_motion_alone() {
        let center = -Vec3::Y * 0.2;
        let free = Quat::from_rotation_x(-0.7);
        let obstacle = Vec3::new(0., -0.22, 0.01);
        let radius = 0.08;
        assert_eq!(avoid_sphere(free, center, obstacle, radius), free);
        let constrained = avoid_sphere(Quat::IDENTITY, center, obstacle, radius);
        let point = constrained * center;
        assert!((point.length() - center.length()).abs() < 1e-6);
        assert!(point.distance(obstacle) >= radius - 1e-6);
        assert!(constrained.is_normalized());
    }

    #[test]
    fn pendant_weights_clear_bile_demon_shoulders_through_composed_motion() {
        let look = Look::of(CreatureModel::BileDemon, 31);
        let (_, rig, _, _) = crate::creatures::rogue_tests::spawn_one(&look);
        let contacts = rig.pendant_contacts.as_ref().unwrap();
        for mode in 0..6 {
            let mut anim = Anim::new(31, Vec3::ZERO);
            if mode >= 3 {
                anim.preview_death(
                    [
                        DeathMotion::Collapse,
                        DeathMotion::Stagger,
                        DeathMotion::Dramatic,
                    ][mode - 3],
                );
            }
            let mut prior = [None; 2];
            let mut excursion = [0.; 2];
            for tick in 0..=90 {
                let phase = tick as f32 / 90.;
                anim.time = phase * 2.;
                anim.walk = anim.time * TAU;
                anim.speed = if mode == 1 { 0.6 } else { 0. };
                if mode == 2 {
                    anim.action = Some((Move::Strike, phase));
                }
                if mode >= 3 {
                    anim.dead = Some(phase);
                }
                let p = pose(&rig, &mut anim, 0., 1. / 90., false, false);
                for (i, &contact) in contacts.iter().enumerate() {
                    let rotation = p.rot[contact.joint as usize];
                    let obstacle = relative_support(&p, &rig, contact);
                    let point = rotation * contact.center;
                    assert!(rotation.is_normalized(), "mode {mode} tick {tick}");
                    assert!(
                        point.distance(obstacle) >= contact.radius + contact.support_radius - 1e-4,
                        "mode {mode} tick {tick}, contact {i}: {}",
                        point.distance(obstacle)
                    );
                    if let Some(prev) = prior[i] {
                        let angle = rotation.angle_between(prev);
                        assert!(
                            angle < 0.68,
                            "mode {mode} tick {tick}: swing snapped by {angle}"
                        );
                        excursion[i] += angle;
                    }
                    prior[i] = Some(rotation);
                }
            }
            if mode < 3 {
                assert!(
                    excursion.iter().all(|a| *a > 0.07),
                    "mode {mode}: lost swing"
                );
            }
        }
        let mut gear = crate::creatures::outfit::Equipment::default();
        gear.select("helm").unwrap();
        let (_, helmet, _, _) = crate::creatures::rogue_tests::spawn_one(&look.equipped(gear));
        assert!(helmet.pendant_contacts.is_none());
        let standin = rig.clone_standin(|entity| entity);
        assert!(standin.pendant_contacts.is_some());
    }
}
