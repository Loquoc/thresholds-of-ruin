//! Long weapons over a supporting rear body must not sweep through it.
use super::*;

pub(super) fn animate(p: &mut Pose, rig: &Rig, a: &Anim) {
    let platform = match rig.model {
        CreatureModel::Drider => J::Hips,
        CreatureModel::Centaur => J::Body,
        _ => return,
    };
    if a.dead.is_some() {
        return;
    }
    let centaur = rig.model == CreatureModel::Centaur;
    let support = p.rot[J::Lift as usize] * p.rot[platform as usize] * p.rot[J::Torso as usize];
    for side in GripSide::ALL {
        if !a.signature_grips[side.index()] || (centaur && side == GripSide::Right) {
            continue;
        }
        let [arm, fore, hand] = side.arm_chain();
        let sign = if side == GripSide::Right { 1. } else { -1. };
        // On the centaur the authored natural strike retains its original
        // right-hand carriage. Only the passive disclosed offhand is fitted.
        // Drider carries both poles upright, leading with the actual striking
        // side at the existing contact time.
        let reach = if centaur {
            0.0
        } else {
            a.action.map_or(0., |(action, t)| {
                let active = match action {
                    Move::Strike | Move::Thrust | Move::Combo(false) => GripSide::Right,
                    Move::Combo(true) => GripSide::Left,
                    _ => return 0.,
                };
                if side == active {
                    let impact = action.impact();
                    envelope(t, 0., impact, impact, 1.)
                } else {
                    0.
                }
            })
        };
        let weight = a.action.map_or(1., |(action, t)| {
            if matches!(action, Move::Strike | Move::Thrust | Move::Combo(_))
                || (rig.plan == Plan::Biped && action.invocation().is_some())
            {
                1.
            } else {
                1. - envelope(t, 0., 0.21, 0.79, 1.)
            }
        });
        if centaur {
            let carry = Quat::from_rotation_z(sign * 0.16) * fwd(1.57);
            let parent = support * p.rot[arm as usize] * p.rot[fore as usize];
            let wrist = &mut p.rot[hand as usize];
            *wrist = wrist.slerp(parent.inverse() * carry, weight);
        } else {
            // A long shaft needs room along its entire length, not just at
            // the palm. The spider platform moves independently of the
            // twisted torso; keep the wrist outboard in the platform frame.
            // Scale the reach from the composed arm chain, and solve the
            // elbow on the outer side rather than dislocating the hand.
            let shoulder = rig.rest[arm as usize] + p.off[arm as usize];
            let length = rig.rest[fore as usize].length() + rig.rest[hand as usize].length();
            let outward = Vec3::X * (support * shoulder).x.signum();
            let offset =
                outward * 0.60 + Vec3::Y * (-0.43 + 0.25 * reach) + Vec3::Z * (0.24 + 0.39 * reach);
            let wrist = shoulder + support.inverse() * (offset * length);
            let shaft =
                (-outward * 0.24 + Vec3::Y * (1. - 0.44 * reach) + Vec3::Z * (0.06 + 0.92 * reach))
                    .normalize();
            let palm = Quat::from_rotation_arc(Vec3::Z, shaft);
            reach_hand(
                p,
                rig,
                side,
                wrist,
                support.inverse() * (outward + Vec3::NEG_Y * 0.28),
                support.inverse() * palm,
                weight,
            );
        }
    }
}
