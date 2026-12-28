//! Travelling poses, layered after the shared planted-foot solve.
use super::*;

pub(super) fn animate(p: &mut Pose, rig: &Rig, a: &Anim, k: f32) {
    use CreatureModel::*;
    let yaw = Quat::from_rotation_y;
    let roll = Quat::from_rotation_z;
    let phase = a.walk * travel_gait(rig).cadence;
    let lead = phase.cos() * k;
    let sway = phase.sin() * k;
    let step = (2. * phase).sin() * k;
    let free = |side| if a.free_grip(rig, side) { k } else { 0. };
    match rig.model {
        Giant => {
            // Shoulders take the load first. The hands hang behind and
            // catch up as the next heel lands.
            p.r(J::Torso, yaw(0.14 * lead) * bow(0.072 * step));
            p.r(J::Head, yaw(-0.12 * lead) * bow(-0.061 * step));
            for (arm, fore, s) in [(J::ArmL, J::ForeL, 1.), (J::ArmR, J::ForeR, -1.)] {
                p.r(
                    arm,
                    roll(s * (0.21 * k + 0.04 * step)) * bow(s * 0.16 * sway),
                );
                p.r(fore, fwd(0.22 * k + s * 0.13 * lead));
            }
        }
        Goblin => {
            // Low, shuffling scamper. Elbows cocked outside the knees.
            p.r(
                J::Torso,
                roll(-0.145 * sway) * yaw(0.12 * lead) * bow(0.18 * k),
            );
            p.r(
                J::Head,
                roll(0.12 * sway) * bow(-0.21 * k) * yaw(-0.14 * lead),
            );
            p.r(J::ArmL, roll(0.49 * k + 0.17 * sway));
            p.r(J::ArmR, roll(-0.32 * k + 0.12 * sway));
            p.r(J::ForeL, fwd(0.72 * k + 0.18 * lead));
            p.r(J::ForeR, fwd(0.36 * k - 0.17 * lead));
        }
        Imp => {
            // Quick bounding steps with alternating jabs of the elbows.
            p.r(J::Torso, bow(0.13 * k + 0.1 * step) * yaw(0.21 * lead));
            p.r(J::Head, bow(-0.13 * k - 0.09 * step) * roll(0.16 * lead));
            p.r(J::ForeL, fwd(0.8 * k + 0.38 * sway));
            p.r(J::ForeR, fwd(0.8 * k - 0.38 * sway));
            p.r(J::HandL, roll(0.4 * free(GripSide::Left)));
        }
        DarkElf => {
            // Quiet tracking. Face the target while keeping a low guard.
            p.r(J::Torso, yaw(-0.26 * k + 0.055 * lead) * bow(0.16 * k));
            p.r(J::Head, yaw(0.26 * k - 0.13 * lead) * fwd(0.15 * k));
            p.r(J::ArmL, roll(0.33 * k + 0.12 * sway) * bow(0.26 * k));
            p.r(J::ArmR, fwd(0.36 * k - 0.1 * lead));
            p.r(J::ForeR, fwd(0.38 * k + 0.07 * sway));
        }
        HornedReaper => {
            // Prowl behind the pole. The free claw rises with each step.
            p.r(
                J::Torso,
                yaw(0.15 * lead) * roll(-0.095 * sway) * bow(0.15 * k),
            );
            p.r(
                J::Head,
                yaw(-0.21 * lead) * roll(0.08 * sway) * bow(-0.07 * k + 0.085 * step),
            );
            p.r(J::ArmL, roll(0.31 * k - 0.13 * sway) * fwd(0.26 * k));
            p.r(J::ForeL, fwd(0.32 * k + 0.25 * lead));
            p.r(J::ForeR, fwd(0.095 * step));
        }
        Skeleton => {
            // The skull catches up in two ticks. Hands trail loose wrists.
            let tick = (3. * phase.sin()).tanh() * k;
            p.r(J::Torso, roll(0.12 * tick) * bow(0.06 * step));
            p.r(J::Head, roll(-0.21 * lead) * yaw(0.21 * tick));
            p.r(J::ForeL, fwd(0.39 * k + 0.31 * sway));
            p.r(J::ForeR, fwd(0.39 * k - 0.31 * sway));
            p.r(J::HandR, bow(0.2 * step));
        }
        Fairy | DarkAngel => {
            // Time-based lift continues between movement updates. Blend out
            // the solved stride so the feet trail instead of pedalling.
            let fairy = rig.model == Fairy;
            let t = a.time + a.seed * 2.3;
            let beat = t * if fairy { 12.9 } else { 4.72 };
            let bank = (t * if fairy { 3.5 } else { 1.83 }).sin();
            let height = if fairy {
                0.12 + 0.055 * beat.sin() + 0.053 * bank
            } else {
                0.085 + 0.056 * beat.sin()
            };
            // The observed root already travels between elevations. Add
            // wingbeat bob only, banking into ascent and braking on descent.
            let flare = 4. * k * (1. - k);
            p.o(J::Lift, Vec3::Y * k * height);
            p.r(J::Torso, fwd(0.23 * k * a.climb + 0.2 * flare));
            p.r(J::Head, bow(0.15 * k * a.climb + 0.11 * flare));
            p.r(
                J::Torso,
                bow(k * if fairy { 0.35 } else { 0.22 }) * roll(0.13 * k * bank),
            );
            p.r(J::Head, fwd(0.22 * k) * roll(-0.11 * k * bank));
            for (leg, shin, foot, arm, wing, tip, s) in [
                (
                    J::LegL,
                    J::ShinL,
                    J::FootL,
                    J::ArmL,
                    J::WingL,
                    J::WingTipL,
                    1.,
                ),
                (
                    J::LegR,
                    J::ShinR,
                    J::FootR,
                    J::ArmR,
                    J::WingR,
                    J::WingTipR,
                    -1.,
                ),
            ] {
                let tuck = if fairy {
                    0.62 + 0.36 * s + 0.16 * bank
                } else {
                    0.38 - 0.19 * s + 0.11 * beat.sin()
                };
                for (joint, target) in [
                    (leg, bow(0.26 - 0.14 * s) * roll(s * 0.11)),
                    (shin, bow(tuck)),
                    (foot, bow(0.36)),
                ] {
                    let i = joint as usize;
                    p.rot[i] = p.rot[i].slerp(target, k);
                    p.off[i] *= 1. - k;
                }
                // The Fairy's separate hindwings sweep behind the arms.
                // Carry the arms forward instead of trailing into that stroke,
                // while preserving the existing action-weight ownership.
                let carry = if fairy {
                    // The folded wings are still moving as the feet settle.
                    // Bring the arms into clearance before full lift, and
                    // relinquish that clearance only as the wings fold.
                    // Easing the occupancy keeps both endpoints continuous.
                    let clearance = ease(1. - (1. - a.flight).powi(5)) * (1. - a.death_fall());
                    roll(s * clearance * (0.54 + 0.12 * bank)) * fwd(0.57 * clearance)
                } else {
                    roll(s * k * 0.34) * bow(0.29 * k)
                };
                p.r(
                    arm,
                    Quat::IDENTITY.slerp(
                        carry,
                        a.action
                            .map_or(1., |(_, t)| 1. - envelope(t, 0., 0.21, 0.79, 1.)),
                    ),
                );
                let (spread, stroke) = if fairy { (0.19, 0.36) } else { (0.79, 0.52) };
                p.r(
                    wing,
                    roll(s * (k * (spread + stroke * beat.cos()) + 0.31 * flare))
                        * yaw(s * k * 0.26 * beat.sin()),
                );
                p.r(
                    tip,
                    roll(
                        s * k
                            * if fairy {
                                0.19 + 0.33 * (beat - 0.72).cos()
                            } else {
                                -0.31 + 0.33 * (beat - 0.92).cos()
                            },
                    ),
                );
            }
        }
        _ => {}
    }
    // Carry the pole outboard of the horns and let the greatsword trail
    // behind the wing stroke. Cancel the moving elbow frame at the wrist.
    if matches!(rig.model, HornedReaper | DarkAngel) {
        let k = k * a
            .action
            .map_or(1., |(_, t)| 1. - envelope(t, 0., 0.21, 0.79, 1.));
        for (side, arm, fore, hand, sign) in [
            (GripSide::Right, J::ArmR, J::ForeR, J::HandR, 1.),
            (GripSide::Left, J::ArmL, J::ForeL, J::HandL, -1.),
        ] {
            if !a.signature_grips[side.index()] {
                continue;
            }
            let target = if rig.model == HornedReaper {
                roll(sign * 0.28) * fwd(1.37 + 0.06 * step) * roll(sign * 1.38)
            } else {
                roll(-sign * 0.18) * bow(2.48 + 0.09 * step) * roll(sign * 1.38)
            };
            let parent = p.rot[arm as usize] * p.rot[fore as usize];
            let wrist = &mut p.rot[hand as usize];
            *wrist = wrist.slerp(parent.inverse() * target, k);
        }
    }
}

#[test]
fn dungeon_walkers_hold_support_and_fliers_tuck() {
    use CreatureModel::*;
    for m in [
        Giant,
        Goblin,
        Imp,
        DarkElf,
        HornedReaper,
        Skeleton,
        Fairy,
        DarkAngel,
    ] {
        let (_, rig, _, _) = crate::creatures::rogue_tests::spawn_one(&Look::of(m, 7));
        let sample = |phase: f32| {
            let mut a = Anim::new(7, Vec3::ZERO);
            a.time = phase;
            a.walk = phase;
            let mut p = Pose::new();
            animate(&mut p, &rig, &a, 1.);
            p
        };
        let p = sample(0.);
        assert_ne!(
            p.rot[J::Torso as usize],
            sample(1.).rot[J::Torso as usize],
            "{m:?}"
        );
        if matches!(m, Fairy | DarkAngel) {
            assert!((0.0..0.24).contains(&p.off[J::Lift as usize].y));
            assert_ne!(p.rot[J::WingL as usize], sample(1.).rot[J::WingL as usize]);
        } else {
            for (leg, shin, foot) in BIPED_LEGS {
                for j in [leg, shin, foot] {
                    assert_eq!(p.rot[j as usize], Quat::IDENTITY);
                }
            }
        }
    }
}

#[test]
fn dungeon_travelling_blades_clear_the_face_and_floor() {
    use CreatureModel::*;
    for model in [HornedReaper, DarkAngel] {
        let (_, rig, _, _) = crate::creatures::rogue_tests::spawn_one(&Look::of(model, 7));
        let mut a = Anim::new(7, Vec3::ZERO);
        a.signature_grips[GripSide::Right.index()] = true;
        a.set_flight(model == DarkAngel, true);
        a.speed = 0.32;
        for i in 0..32 {
            a.walk = i as f32 * TAU / 32.;
            a.time = a.walk;
            let mut p = Pose::new();
            dungeon_motion(&mut p, &rig, &a);
            let axis = p.rot[J::ArmR as usize]
                * p.rot[J::ForeR as usize]
                * p.rot[J::HandR as usize]
                * Vec3::Z;
            if model == HornedReaper {
                assert!(axis.x < -0.2 && axis.y > 0.86);
            } else {
                assert!(axis.z < -0.68 && axis.y > -0.74);
            }
        }
    }
}

#[test]
fn dungeon_flight_hover_survives_a_pause_and_lands_without_horizontal_speed() {
    for m in [CreatureModel::DarkAngel, CreatureModel::Fairy] {
        let (_, rig, _, _) = crate::creatures::rogue_tests::spawn_one(&Look::of(m, 7));
        let mut a = Anim::new(7, Vec3::ZERO);
        let tuck = |a: &Anim| {
            let mut p = Pose::new();
            dungeon_motion(&mut p, &rig, a);
            p.rot[J::ShinL as usize].angle_between(Quat::IDENTITY)
        };
        a.speed = 0.8;
        assert!(tuck(&a) < 0.001);
        a.speed = 0.;
        a.set_flight(true, false);
        a.advance_flight(0.1, 0.3, false);
        assert!(a.climb > 0. && a.flight > 0. && a.flight < 1.);
        a.advance_flight(1., 0., false);
        assert!(tuck(&a) > 0.18);
        a.set_flight(false, false);
        a.advance_flight(0.1, -0.3, false);
        assert!(a.climb < 0. && a.flight > 0.);
        a.advance_flight(1., 0., false);
        assert!(tuck(&a) < 0.001);
    }
}
