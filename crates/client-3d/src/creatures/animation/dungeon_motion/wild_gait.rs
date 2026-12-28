//! Travelling gestures for the dungeon beasts. Take the phase from the same
//! stride clock as the stance solver and leave all supporting chains intact.
use super::*;

pub(super) fn animate(p: &mut Pose, rig: &Rig, a: &Anim, weight: f32) {
    use CreatureModel::*;
    let yaw = Quat::from_rotation_y;
    let roll = Quat::from_rotation_z;
    let k = weight;
    let stride = a.walk;
    match rig.model {
        DragonWhelp => {
            // A little wing-assisted bound on each pair of paw strikes.
            // The wrist folds on the upstroke and opens behind the shoulder.
            let beat = stride * quadruped_cadence(rig.style);
            for (side, wing, tip) in [(1., J::WingL, J::WingTipL), (-1., J::WingR, J::WingTipR)] {
                p.r(
                    wing,
                    roll(side * k * (0.18 + 0.47 * beat.sin())) * yaw(side * k * 0.19 * beat.cos()),
                );
                p.r(tip, roll(-side * k * (0.11 + 0.38 * (beat - 0.83).sin())));
            }
            p.r(J::Head, bow(k * (0.13 * (2. * beat - 0.45).sin() - 0.08)));
            p.r(J::Jaw, bow(k * 0.12 * (1. + (2. * beat - 1.12).sin())));
        }
        Unicorn => {
            // Collected trot. Lift through the poll, then reach the muzzle
            // out as the diagonal pair lands. Carry the tail clear of the hocks.
            let beat = stride * quadruped_cadence(rig.style);
            p.r(J::Neck, bow(k * (-0.14 + 0.16 * (2. * beat - 0.37).sin())));
            p.r(J::Snout, bow(k * (0.17 - 0.12 * (2. * beat - 0.97).sin())));
            p.r(
                J::Tail,
                yaw(k * 0.28 * (beat - 0.81).sin()) * bow(k * (-0.26 + 0.09 * (2. * beat).cos())),
            );
        }
        Hellhound => {
            // Each nose follows the opposite leading paw down to the trail.
            let beat = stride * quadruped_cadence(rig.style);
            for (side, head, jaw) in [(1., J::Head, J::Jaw), (-1., J::SecondHead, J::SecondJaw)] {
                p.r(
                    head,
                    bow(k * (0.18 + side * 0.17 * beat.sin()))
                        * yaw(k * 0.12 * (beat - 0.51).cos()),
                );
                p.r(jaw, bow(k * 0.095 * (1. + side * (2. * beat - 0.95).sin())));
            }
        }
        MagicEye => {
            // Cruise on a banking figure eight, gaze level and feelers trailing.
            let bank = k * 0.24 * stride.sin();
            p.o(
                J::Core,
                k * Vec3::new(0.11 * stride.sin(), 0.078 * (2. * stride).sin(), 0.),
            );
            p.r(J::Core, roll(-bank) * bow(k * 0.18));
            p.r(J::Head, bow(-k * 0.15) * roll(bank * 0.72));
            for (i, &(joint, _)) in dungeon::LEGS.iter().enumerate() {
                let angle = i as f32 * TAU / 8.;
                let stream = k * (0.39 + 0.15 * (stride - angle).sin());
                p.r(
                    joint,
                    bow(-stream * angle.sin()) * yaw(stream * angle.cos()),
                );
            }
        }
        Tentacle => {
            // Slow the planted roots nearly to rest, then draw them
            // forward underneath the stalk. Keep the sole on the floor.
            let drag = 0.88 / (TAU * 0.9 * rig.stride.max(0.1));
            p.o(J::Body, -Vec3::Z * drag * stride.sin() * k);
            p.r(J::Body, yaw(0.19 * k * stride.cos()));
            // Contract the base and send a corkscrewing wave up the stalk.
            for (i, joint) in [J::Neck, J::Torso, J::Head, J::Tail]
                .into_iter()
                .enumerate()
            {
                let phase = stride - i as f32 * 1.46;
                p.r(
                    joint,
                    roll(k * 0.29 * phase.cos()) * bow(k * 0.26 * phase.sin()),
                );
            }
        }
        Salamander => {
            // Counter-steer the long neck and flick the final tail segment.
            let steer = k * (stride - 0.34).sin();
            p.r(
                J::Neck,
                yaw(0.21 * steer) * bow(k * 0.09 * (2. * stride).sin()),
            );
            p.r(J::Head, yaw(-0.18 * steer) * roll(0.11 * steer));
            p.r(
                J::TailTip,
                yaw(k * 0.26 * (stride - 2.27).sin()) * bow(k * 0.15 * (2. * stride - 1.6).sin()),
            );
        }
        BileDemon => {
            // Haul on alternate knuckles. The head lurches with each pull,
            // setting the iron balls swinging out of phase with the horns.
            p.r(
                J::Head,
                roll(k * 0.14 * stride.sin()) * bow(k * 0.12 * (2. * stride - 0.67).sin()),
            );
            for (side, joint) in [(1., J::FlailL), (-1., J::FlailR)] {
                p.r(
                    joint,
                    roll(-k * 0.26 * (stride - 0.82).sin())
                        * bow(side * k * 0.22 * (2. * stride - 1.3).sin()),
                );
            }
        }
        MagicColossus => {
            // Index the stone shoulders between two hard stops. The head
            // stays on course as the gauntlets catch up after each stamp.
            let beat = stride * biped_gait(rig.style).cadence;
            let twist = k * 0.24 * (2.35 * beat.sin()).tanh();
            let stamp = k * (2. * beat - 0.54).cos().max(0.).powi(4);
            p.r(J::Torso, yaw(twist) * bow(0.09 * stamp));
            p.r(J::Head, yaw(-twist) * bow(-0.12 * stamp));
            for (side, joint, grip) in [
                (1., J::ArmL, GripSide::Left),
                (-1., J::ArmR, GripSide::Right),
            ] {
                if a.free_grip(rig, grip) {
                    p.r(
                        joint,
                        roll(side * k * 0.13) * bow(side * k * 0.21 * (beat - 0.78).sin()),
                    );
                }
            }
        }
        _ => {}
    }
}

#[test]
fn dungeon_wild_gaits_follow_distance_and_release_support() {
    use CreatureModel::*;
    for (model, joint) in [
        (DragonWhelp, J::WingL),
        (Unicorn, J::Neck),
        (Hellhound, J::SecondHead),
        (MagicEye, J::Core),
        (Tentacle, J::Tail),
        (Salamander, J::TailTip),
        (BileDemon, J::FlailL),
        (MagicColossus, J::Torso),
    ] {
        let (_, rig, _, _) = crate::creatures::rogue_tests::spawn_one(&Look::of(model, 7));
        assert!(rig.joint(joint).is_some(), "{model:?}");
        let sample = |walk, k| {
            let mut a = Anim::new(7, Vec3::ZERO);
            a.walk = walk;
            let mut p = Pose::new();
            animate(&mut p, &rig, &a, k);
            for j in [
                J::Lift,
                J::Hips,
                J::FootL,
                J::FootR,
                J::HandL,
                J::HandR,
                J::HoofFL,
                J::HoofFR,
                J::HoofBL,
                J::HoofBR,
            ] {
                assert_eq!(p.rot[j as usize], Quat::IDENTITY);
                assert_eq!(p.off[j as usize], Vec3::ZERO);
            }
            p.rot[joint as usize]
        };
        assert_eq!(sample(1., 0.), Quat::IDENTITY);
        let start = sample(0., 1.);
        assert!(
            (1..=12).any(|n| start.angle_between(sample(n as f32 * 0.5, 1.)) > 0.09),
            "{model:?}"
        );
    }
}

#[test]
fn dungeon_quadrupeds_pick_up_different_steps_at_a_jog() {
    use CreatureModel::*;
    let rhythms = [Hellhound, Unicorn, DragonWhelp].map(|m| {
        let (_, rig, _, _) = crate::creatures::rogue_tests::spawn_one(&Look::of(m, 7));
        let (trot, clearance) = quadruped_step(&rig, 0.28);
        assert!(clearance > 0.);
        trot
    });
    assert!(rhythms[0] < rhythms[1] && rhythms[1] < rhythms[2]);
}
