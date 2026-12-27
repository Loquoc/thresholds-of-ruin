//! Digitigrade support and the counter-rotating head of a hunting monitor.
use super::*;
use crate::creatures::anatomy::salamander_motion as limits;

pub(super) fn animate(p: &mut Pose, rig: &Rig, a: &Anim, gather: f32, hit: f32) {
    let fall = a.death_fall();
    let live = 1. - fall;
    let time = a.time + a.seed * 2.3;
    let travel = (a.speed * 4.).clamp(0., 1.) * live;
    let step = a.walk.sin() * travel;
    let breath = (time * 2.39).sin() * live;
    let yaw = Quat::from_rotation_y;
    // Replace the humanoid layers while keeping the root fall and recoil.
    let shift = Vec3::new(
        0.037 * step,
        0.016 * (a.walk * 2.).cos() * travel - 0.057 * gather - 0.024 * hit,
        0.129 * hit - 0.041 * gather,
    );
    let hips = J::Hips as usize;
    if a.dead.is_none() && a.action.is_none() && fall == 0. {
        p.off[J::Lift as usize].y = 0.;
    }
    p.off[hips] = shift;
    p.rot[hips] = Quat::IDENTITY;
    let chest =
        limits::CHEST_BREATH * breath + limits::CHEST_HIT * hit - limits::CHEST_GATHER * gather;
    p.rot[J::Torso as usize] = yaw(limits::CHEST_YAW * step) * bow(chest);
    p.off[J::Torso as usize] = Vec3::ZERO;
    let glance = 0.136 * (time * 1.32).sin() * (live - travel) * (1. - hit);
    p.rot[J::Neck as usize] = yaw(glance - 0.081 * step) * bow(-chest * 0.53 - 0.11 * gather);
    p.rot[J::Head as usize] = yaw(0.58 * glance - 0.049 * step)
        * bow(0.041 * (time * 2.1).sin() * live - 0.47 * chest - 0.148 * hit);
    p.rot[J::Jaw as usize] = bow(0.026 * live + 0.016 * breath + 0.4 * gather + 0.092 * hit);
    for (side, upper, lower, foot, arm, fore, hand) in [
        (1., J::BL, J::BLs, J::HoofBL, J::ArmL, J::ForeL, J::HandL),
        (-1., J::BR, J::BRs, J::HoofBR, J::ArmR, J::ForeR, J::HandR),
    ] {
        let phase = a.walk / TAU + if side > 0. { 0. } else { 0.5 };
        let (z, y) = beast_step(phase, 0.57, 0.57 / rig.stride, 0.097);
        let thigh = rig.rest[lower as usize];
        let shin = rig.rest[foot as usize];
        // The heel stays raised. Solve to its moving hinge, then cancel both
        // rotations below the hinge so the long toes remain flat in support.
        let target = thigh + shin + Vec3::new(0., y, z) * travel - shift;
        let axis = target.normalize_or(Vec3::NEG_Y);
        let distance = target
            .length()
            .clamp(0.09, thigh.length() + shin.length() - 0.001);
        let along = (thigh.length_squared() - shin.length_squared() + distance * distance)
            / (2. * distance);
        let pole = Vec3::new(side * 0.33, 0., 1.);
        let bend = (pole - axis * axis.dot(pole)).normalize_or(Vec3::Z);
        let knee = axis * along + bend * (thigh.length_squared() - along * along).max(0.).sqrt();
        let q = Quat::from_rotation_arc(thigh.normalize(), knee.normalize());
        let r = Quat::from_rotation_arc(shin.normalize(), (axis * distance - knee).normalize());
        p.rot[upper as usize] = q;
        p.rot[lower as usize] = q.inverse() * r;
        p.rot[foot as usize] = r.inverse() * bow(0.64 * y * travel);
        if side > 0. && rig.shield.is_some() {
            // Lead with the shield rim. Cancel the elbow arc at the wrist so
            // the face stays toward the attacker throughout the weight shift.
            let guard = bow(-0.24 * live + 0.39 * fall - 0.23 * gather);
            let elbow = bow(-0.08 * live - 0.09 * hit);
            p.rot[arm as usize] = guard;
            p.rot[fore as usize] = elbow;
            p.rot[hand as usize] = (guard * elbow).inverse() * yaw(0.18 * live);
            continue;
        }
        p.rot[arm as usize] = bow(0.243 * step * side + 0.14 * gather - 0.72 * hit + 0.46 * fall);
        p.rot[fore as usize] =
            bow(-0.097 * step * side + 0.031 * breath - 0.245 * gather + 0.41 * hit);
        p.rot[hand as usize] = bow(0.046 * breath + 0.39 * hit);
    }
}

#[test]
fn dungeon_salamander_toes_remain_level_and_planted_through_support() {
    let (_, rig, _, _) =
        crate::creatures::rogue_tests::spawn_one(&Look::of(CreatureModel::Salamander, 7));
    let mut a = Anim::new(2, Vec3::ZERO);
    a.speed = 0.45;
    for i in 0..=11 {
        a.walk = i as f32 * 0.05 * TAU;
        let mut p = Pose::new();
        animate(&mut p, &rig, &a, 0., 0.);
        let mut pos = Vec3::ZERO;
        let mut q = Quat::IDENTITY;
        for j in [J::Hips, J::BL, J::BLs, J::HoofBL] {
            pos += q * (rig.rest[j as usize] + p.off[j as usize]);
            q *= p.rot[j as usize];
        }
        assert!((pos.y - 0.287).abs() < 0.001 && (q * Vec3::Y - Vec3::Y).length() < 0.001);
    }
}
