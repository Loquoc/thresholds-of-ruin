//! Ground support for articulated rigid parts after the composed gesture.
use super::*;

/// Raise an attached terminal joint along its real neck radius, preserving
/// the link length and its original azimuth. The coordinate frame is local
/// to the parent, and the normal is the ground's up direction in that frame.
fn lift_link(link: Vec3, up: Vec3, raise: f32) -> Vec3 {
    let length = link.length();
    if length <= 1e-6 || raise <= 0.0 {
        return link;
    }
    let height = link.dot(up);
    let Some(tangent) = (link - up * height).try_normalize() else {
        return link;
    };
    let target = (height + raise).min(length);
    up * target + tangent * (length * length - target * target).max(0.0).sqrt()
}

/// Ground support sampled from actual vertices in the posed joint frame.
/// Using the real extrema avoids lifting geometry over empty box corners.
fn height(rig: &Rig, joint: J, rotation: Quat, at: Vec3, up: Vec3) -> f32 {
    let local_up = rotation.inverse() * up;
    rig.ground_support
        .iter()
        .filter(|support| support.joint == joint)
        .flat_map(|support| support.points.iter())
        .map(|point| at.dot(up) + point.dot(local_up))
        .fold(f32::INFINITY, f32::min)
}

pub(super) fn fit_heads(p: &mut Pose, rig: &Rig, fall: f32) {
    if rig.plan != Plan::Quadruped || rig.ground_support.is_empty() || fall <= 0.45 {
        return;
    }
    // The creature is still performing its original fall. Introduce
    // ground support only as its flank approaches the floor, including on
    // the reverse path when revived.
    let weight = ease((fall - 0.45) / 0.55);
    let lift = p.rot[J::Lift as usize];
    let body_rotation = lift * p.rot[J::Body as usize];
    let body_origin =
        p.off[J::Lift as usize] + lift * (rig.rest[J::Body as usize] + p.off[J::Body as usize]);
    let up = body_rotation.inverse() * Vec3::Y;
    for (head, jaw, side) in [(J::Head, J::Jaw, 1.0), (J::SecondHead, J::SecondJaw, -1.0)] {
        if rig.joint(head).is_none() {
            continue;
        }
        let articulated = rig.joint(J::Neck).is_some();
        let (anchor, neck_rotation) = if articulated {
            (
                rig.rest[J::Neck as usize] + p.off[J::Neck as usize],
                p.rot[J::Neck as usize],
            )
        } else {
            // The two short ruffs are fixed to the body; the skull can
            // flex around their thick middle without detaching its root.
            (anatomy::hound_ruff_pivot(side), Quat::IDENTITY)
        };
        let head_local = rig.rest[head as usize] + p.off[head as usize];
        let link = if articulated {
            neck_rotation * head_local
        } else {
            head_local - anchor
        };
        let head_at = anchor + link;
        let head_rotation = neck_rotation * p.rot[head as usize];
        let jaw_at = head_at + head_rotation * (rig.rest[jaw as usize] + p.off[jaw as usize]);
        let jaw_rotation = head_rotation * p.rot[jaw as usize];
        let floor = body_origin.y
            + height(rig, head, head_rotation, head_at, up).min(height(
                rig,
                jaw,
                jaw_rotation,
                jaw_at,
                up,
            ));
        // Allow a small overlap at the point of contact, as for other
        // grounded creatures, so the cheek never appears to hover.
        let raise = (-0.005 - floor).max(0.0) * weight;
        if raise <= 0.0 {
            continue;
        }
        let raised = lift_link(link, up, raise);
        if articulated {
            let correction = Quat::from_rotation_arc(link.normalize(), raised.normalize());
            let previous = p.rot[J::Neck as usize];
            p.rot[J::Neck as usize] = correction * previous;
            // Preserve the authored skull attitude while the supporting
            // neck flexes; this also keeps the jaw hinge and facial timing.
            p.rot[head as usize] =
                previous.inverse() * correction.inverse() * previous * p.rot[head as usize];
        } else {
            p.o(head, raised - link);
        }
    }
}

/// Evaluate height in the posed floor frame with one local direction per
/// part, rather than transforming every cached support vertex.
fn surface_floor(part: &anatomy::JointFloorSupport, frame: Affine3A) -> f32 {
    let normal = Vec3::new(
        frame.matrix3.x_axis.y,
        frame.matrix3.y_axis.y,
        frame.matrix3.z_axis.y,
    );
    frame.translation.y
        + part
            .points
            .iter()
            .map(|point| point.dot(normal))
            .fold(f32::INFINITY, f32::min)
}

/// The actual lowest rigid surface and the supported central mass in the
/// posed floor frame. Cached children are emitted in parent-first order.
struct ArthropodFloor {
    lowest: f32,
    central: f32,
    head: f32,
}

fn arthropod_floor(p: &Pose, rig: &Rig) -> ArthropodFloor {
    let lift = J::Lift as usize;
    let mut frames = [Affine3A::IDENTITY; JOINTS];
    frames[lift] = Affine3A::from_rotation_translation(p.rot[lift], p.off[lift]);
    let mut floor = ArthropodFloor {
        lowest: f32::INFINITY,
        central: f32::INFINITY,
        head: f32::INFINITY,
    };
    for part in &rig.ground_support {
        let joint = part.joint as usize;
        let parent = part.parent.unwrap_or(lift);
        let frame = frames[parent]
            * Affine3A::from_rotation_translation(p.rot[joint], rig.rest[joint] + p.off[joint]);
        frames[joint] = frame;
        let height = surface_floor(part, frame);
        floor.lowest = floor.lowest.min(height);
        if matches!(part.joint, J::Body | J::Tail) {
            floor.central = floor.central.min(height);
        } else if part.joint == J::Head {
            floor.head = height;
        }
    }
    floor
}

/// Fold articulated appendages away from the central support plane, using
/// the real surfaces and parent frames. A side-fallen rear platform should
/// rest on its abdomen, not remain propped on an extended walking leg.
fn relax_platform_limbs(p: &mut Pose, rig: &Rig, goal: f32, weight: f32) {
    let lift = J::Lift as usize;
    let mut frames = [Affine3A::IDENTITY; JOINTS];
    frames[lift] = Affine3A::from_rotation_translation(p.rot[lift], p.off[lift]);
    for part in &rig.ground_support {
        let joint = part.joint as usize;
        let parent = frames[part.parent.unwrap_or(lift)];
        let mut transform =
            Transform::from_translation(rig.rest[joint] + p.off[joint]).with_rotation(p.rot[joint]);
        let leg = dungeon::LEGS
            .iter()
            .any(|&(hip, knee)| part.joint == hip || part.joint == knee);
        let arm = GripSide::ALL
            .iter()
            .any(|side| side.arm_chain().contains(&part.joint));
        if leg || arm {
            relax_radial(part, parent, &mut transform, goal, weight);
            p.rot[joint] = transform.rotation;
        }
        frames[joint] = parent * transform.compute_affine();
    }
}

/// Rest a rigid arthropod on its actual surface throughout the tumble.
/// If the forward head is propping up the abdomen, incline the whole
/// assembly as it settles, rather than sinking or dislocating the head.
pub(super) fn fit_arthropod_floor(p: &mut Pose, rig: &Rig, fall: f32) {
    let platform = rig.plan == Plan::Biped && rig.joint(J::Crawl0).is_some();
    if (rig.plan != Plan::Arthropod && !platform) || fall <= 0.0 {
        return;
    }
    let lift = J::Lift as usize;
    let mut floor = arthropod_floor(p, rig);
    if !floor.lowest.is_finite() {
        return;
    }
    let settle = ease((fall - 0.55) / 0.45);
    if platform && floor.central.is_finite() && settle > 0.0 {
        relax_platform_limbs(p, rig, floor.central - 0.025, settle);
        floor = arthropod_floor(p, rig);
    }
    let gap = (floor.central - floor.lowest).max(0.0);
    let incline = ease((gap - 0.06) / 0.06) * settle;
    if !platform && incline > 0.0 && floor.head.is_finite() {
        // Test a modest incline against all rigid support surfaces. A
        // longer antenna or wing can otherwise become a new fulcrum.
        // Fit the minimum of the local three-sample support curve instead
        // of snapping between a set of discrete terminal attitudes.
        let original = p.rot[lift];
        let step = 0.18 * incline;
        let loss = |f: &ArthropodFloor| f.central - f.lowest;
        let low = loss(&floor);
        p.rot[lift] = Quat::from_rotation_x(-step) * original;
        let mid = loss(&arthropod_floor(p, rig));
        p.rot[lift] = Quat::from_rotation_x(-2.0 * step) * original;
        let high = loss(&arthropod_floor(p, rig));
        let curvature = low - 2.0 * mid + high;
        let index = if curvature > 1e-5 {
            (1.0 + 0.5 * (low - high) / curvature).clamp(0.0, 2.0)
        } else if high < low {
            2.0
        } else {
            0.0
        };
        p.rot[lift] = Quat::from_rotation_x(-step * index) * original;
        let tilted = arthropod_floor(p, rig);
        if loss(&tilted) < low {
            floor = tilted;
        } else {
            p.rot[lift] = original;
        }
    }
    // Contact is one-sided while the creature is actively tumbling:
    // acquire it as the pose leaves the standing gait, then do not
    // pull a genuinely airborne body down against its natural path.
    let correction = -0.005 - floor.lowest;
    let weight = if correction > 0.0 {
        ease(fall / 0.09)
    } else {
        settle
    };
    p.off[lift].y += correction * weight;
}

/// Relax a radial appendage toward the floor without translating its root.
/// Seek the first attitude that no longer props the central body up. Use
/// the actual outline to judge contact, including the curved tip.
fn relax_radial(
    part: &anatomy::JointFloorSupport,
    core: Affine3A,
    pose: &mut Transform,
    goal: f32,
    weight: f32,
) {
    let start = *pose;
    let initial = surface_floor(part, core * start.compute_affine());
    if initial >= goal {
        return;
    }
    let up = Vec3::new(
        core.matrix3.x_axis.y,
        core.matrix3.y_axis.y,
        core.matrix3.z_axis.y,
    )
    .normalize_or(Vec3::Y);
    let Some(tip) = part
        .points
        .iter()
        .max_by(|a, b| a.length_squared().total_cmp(&b.length_squared()))
    else {
        return;
    };
    let direction = (start.rotation * *tip).normalize_or(Vec3::Z);
    let tangent = |v: Vec3| v - up * v.dot(up);
    let horizontal = tangent(direction)
        .try_normalize()
        .or_else(|| tangent(start.translation).try_normalize())
        .unwrap_or_else(|| up.any_orthonormal_vector());
    // Permit a little upward curl where a bulb or curved end is lower than
    // its centerline. The real surface, not the nominal axis, decides how
    // much of this rotation is necessary.
    let destination = (horizontal + 0.45 * up).normalize();
    let end = Quat::from_rotation_arc(direction, destination) * start.rotation;
    let at = |t: f32| {
        let mut trial = start;
        trial.rotation = start.rotation.slerp(end, t);
        surface_floor(part, core * trial.compute_affine())
    };
    if at(1.0) <= initial {
        return;
    }
    let mut low = 0.0;
    let mut high = 1.0;
    if at(1.0) >= goal {
        for _ in 0..8 {
            let mid = (low + high) * 0.5;
            if at(mid) >= goal {
                high = mid;
            } else {
                low = mid;
            }
        }
    }
    pose.rotation = start.rotation.slerp(end, high * weight);
}

/// Keep a supported floater's entire rigid assembly above its local floor.
/// The core and head carry the central mass; its other opted-in direct
/// children are radial appendages that relax at the end of the fall.
pub(super) fn fit_floater_core(
    rig: &Rig,
    joints: &mut Query<&mut Transform, Without<Rig>>,
    fall: f32,
) {
    if rig.ground_support.is_empty() {
        return;
    }
    let (Some(lift), Some(core)) = (rig.joint(J::Lift), rig.joint(J::Core)) else {
        return;
    };
    let (Ok(lift_pose), Ok(core_pose)) = (joints.get(lift), joints.get(core)) else {
        return;
    };
    let lift_frame = lift_pose.compute_affine();
    let core_frame = lift_frame * core_pose.compute_affine();
    let fixed = |joint| matches!(joint, J::Core | J::Head);
    let part_frame = |joints: &Query<&mut Transform, Without<Rig>>, joint| {
        if joint == J::Core {
            Some(core_frame)
        } else {
            rig.joint(joint)
                .and_then(|entity| joints.get(entity).ok())
                .map(|pose| core_frame * pose.compute_affine())
        }
    };
    let weight = ease((fall - 0.40) / 0.60);
    if weight > 0.0 {
        let body_floor = rig
            .ground_support
            .iter()
            .filter(|part| fixed(part.joint))
            .filter_map(|part| Some(surface_floor(part, part_frame(joints, part.joint)?)))
            .fold(f32::INFINITY, f32::min);
        if body_floor.is_finite() {
            // Stalks may support the body's weight a little, but cannot
            // hold the orb several inches above the ground at rest.
            let goal = body_floor - 0.025 * rig.scale;
            for part in rig.ground_support.iter().filter(|part| !fixed(part.joint)) {
                if let Some(child) = rig.joint(part.joint) {
                    if let Ok(mut pose) = joints.get_mut(child) {
                        relax_radial(part, core_frame, &mut pose, goal, weight);
                    }
                }
            }
        }
    }
    let lowest = rig
        .ground_support
        .iter()
        .filter_map(|part| Some(surface_floor(part, part_frame(joints, part.joint)?)))
        .fold(f32::INFINITY, f32::min);
    if !lowest.is_finite() {
        return;
    }
    let correction = -0.005 * rig.scale - lowest;
    // A live floater never loses its authored height. During a late fall it
    // can also descend until the relaxed assembly rests on the surface.
    let raise = correction.max(0.0) + correction.min(0.0) * weight;
    if raise != 0.0 {
        let correction = lift_frame.inverse().transform_vector3(Vec3::Y * raise);
        if let Ok(mut pose) = joints.get_mut(core) {
            pose.translation += correction;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lifted_link_preserves_length_and_horizontal_direction() {
        let link = Vec3::new(0.10, -0.03, 0.14);
        let raised = lift_link(link, Vec3::Y, 0.08);
        assert!((raised.length() - link.length()).abs() < 1e-6);
        assert!((raised.y - link.y - 0.08).abs() < 1e-6);
        assert!(
            raised
                .with_y(0.0)
                .normalize()
                .dot(link.with_y(0.0).normalize())
                > 0.9999
        );
    }
}
