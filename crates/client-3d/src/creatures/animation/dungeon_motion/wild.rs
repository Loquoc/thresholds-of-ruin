//! Character gestures layered over the planted gaits and contact solves.
use super::*;

pub(super) fn animate(p: &mut Pose, rig: &Rig, a: &Anim, c: Beats) {
    use CreatureModel::*;
    let yaw = Quat::from_rotation_y;
    let roll = Quat::from_rotation_z;
    let Beats {
        idle,
        time,
        wind,
        hit,
        recover,
        fall,
        dying,
        ..
    } = c;
    match rig.model {
        DragonWhelp => {
            // Curious head cock, then flare both wings to brace the fiery exhale.
            let peek = idle * (time * 1.69).sin().powi(5);
            p.r(
                J::Head,
                yaw(0.38 * peek)
                    * bow(-0.27 * wind + 0.18 * hit + 0.36 * fall)
                    * roll(0.22 * peek - 0.43 * fall),
            );
            p.r(
                J::Jaw,
                bow(0.10 * peek.abs() + 0.17 * wind + 0.38 * hit + 0.24 * dying + 0.08 * fall),
            );
            for (side, wing, tip) in [(1., J::WingL, J::WingTipL), (-1., J::WingR, J::WingTipR)] {
                let fan = 0.12 * peek.abs() + 0.54 * wind - 0.29 * hit + 0.16 * recover;
                p.r(
                    wing,
                    roll(side * (fan + 0.32 * dying - 0.37 * fall)) * yaw(side * 0.51 * fall),
                );
                p.r(tip, roll(side * (-0.33 * wind + 0.29 * hit - 0.42 * fall)));
            }
        }
        Unicorn => {
            // A proud toss, horn lowered to skewer, upward flick on withdrawal.
            let toss = idle * (time * 1.88).sin().max(0.).powi(6);
            p.r(
                J::Neck,
                bow(-0.24 * toss - 0.19 * wind + 0.12 * hit - 0.24 * recover - 0.19 * dying)
                    * roll(0.17 * toss - 0.17 * fall),
            );
            p.r(
                J::Snout,
                bow(0.14 * toss + 0.05 * hit - 0.18 * dying + 0.07 * fall),
            );
            p.r(J::Tail, bow(0.32 * wind + 0.23 * toss - 0.25 * fall));
        }
        Hellhound => {
            // One muzzle tracks while the other sniffs, then snap in succession.
            let track = idle * (1.76 * time).cos().powi(3);
            p.r(
                J::Head,
                roll(0.28 * track + 0.61 * fall) * bow(0.22 * track - 0.29 * wind + 0.27 * fall),
            );
            p.r(
                J::Jaw,
                bow(0.18 * track.abs() + 0.29 * wind + 0.17 * recover + 0.23 * fall),
            );
            p.r(
                J::SecondHead,
                roll(-0.21 * track - 0.42 * fall)
                    * bow(-0.18 * track - 0.21 * hit + 0.29 * recover - 0.37 * dying),
            );
            p.r(
                J::SecondJaw,
                bow(0.22 * wind - 0.30 * hit - 0.04 * recover + 0.31 * dying),
            );
        }
        MagicEye => {
            // Saccades stop on target. Tendrils stream back during the thrust.
            let scan = idle * (3. * (time * 1.83).sin()).tanh();
            p.r(
                J::Core,
                yaw(0.31 * scan)
                    * bow(-0.26 * wind + 0.14 * hit - 0.89 * fall)
                    * roll(0.36 * recover + 0.67 * dying),
            );
            p.o(
                J::Core,
                Vec3::Z * (-0.17 * wind + 0.29 * hit - 0.09 * recover),
            );
            p.r(
                J::Head,
                bow(0.23 * scan + 0.26 * wind - 0.14 * hit - 0.35 * fall),
            );
            for (i, &(joint, _)) in dungeon::LEGS.iter().enumerate() {
                let angle = i as f32 * TAU / dungeon::LEGS.len() as f32;
                p.r(
                    joint,
                    roll(angle.cos() * (0.63 * wind - 0.29 * recover))
                        * bow(0.61 * hit - 0.26 * wind + 0.48 * dying * angle.sin()),
                );
            }
        }
        Tentacle => {
            // A lateral ripple runs down the existing forward lash.
            for (i, joint) in [J::Neck, J::Torso, J::Head, J::Tail]
                .into_iter()
                .enumerate()
            {
                let lag = i as f32;
                let feel = idle * (time * 2.6 - lag * 1.2).sin();
                let coil = [0.23, 0.31, -0.37, -0.55][i];
                p.r(
                    joint,
                    roll(
                        0.15 * feel
                            + coil * (wind - 0.61 * recover)
                            + 0.21 * dying * (fall * 12. - lag).sin(),
                    ) * yaw(0.12 * lag * fall),
                );
            }
            p.r(J::Tail, bow(-0.31 * hit + 0.44 * recover));
        }
        Salamander => {
            // Canted stare, twist to wrench the bite free, lash the tail.
            let watch = idle * (time * 1.5).cos().powi(5);
            p.r(
                J::Head,
                roll(0.26 * watch - 0.27 * wind + 0.16 * hit + 0.45 * recover - 0.41 * fall),
            );
            p.r(
                J::Jaw,
                bow(0.12 * watch.abs() + 0.17 * wind + 0.28 * dying + 0.12 * fall),
            );
            p.r(J::Neck, yaw(0.23 * watch - 0.34 * recover + 0.42 * fall));
            p.r(J::TailTip, yaw(-0.48 * hit + 0.42 * recover - 0.87 * fall));
        }
        BileDemon => {
            // The horn chains trail the headbutt and swing through on recoil.
            let sneer = idle * (time * 1.42).sin().powi(3);
            p.r(
                J::Head,
                yaw(0.33 * sneer + 0.23 * wind - 0.17 * hit + 0.41 * fall)
                    * roll(0.17 * sneer - 0.29 * fall)
                    * bow(-0.22 * wind + 0.16 * hit + 0.38 * fall),
            );
            for (side, joint) in [(1., J::FlailL), (-1., J::FlailR)] {
                p.r(
                    joint,
                    bow(side * 0.27 * sneer + 0.44 * hit - 0.72 * recover - 0.42 * dying)
                        * roll(side * (0.24 * wind + 0.28 * fall)),
                );
            }
        }
        MagicColossus => {
            // Mechanical sentry. Head indexes first, breastplate follows.
            let lock = |phase: f32| idle * (3. * (time * 1.21 - phase).sin()).tanh();
            p.r(
                J::Head,
                yaw(0.42 * lock(0.) + 0.29 * wind - 0.19 * hit)
                    * bow(-0.14 * wind + 0.21 * hit + 0.54 * fall * fall),
            );
            p.r(
                J::Torso,
                yaw(0.17 * lock(0.41) - 0.36 * wind + 0.31 * hit)
                    * bow(-0.16 * wind + 0.21 * hit)
                    * roll(0.23 * fall),
            );
            // Raise the free fist as a counterweight to the weapon stroke.
            if a.free_grip(rig, GripSide::Left) {
                p.r(
                    J::ArmL,
                    roll(0.26 * wind + 0.44 * hit + 0.31 * dying) * bow(-0.51 * wind + 0.17 * hit),
                );
                p.r(J::ForeL, bow(-0.39 * wind - 0.24 * recover + 0.23 * fall));
            }
        }
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dungeon_colossus_counterweight_respects_occupied_grips() {
        let (_, rig, _, _) =
            crate::creatures::rogue_tests::spawn_one(&Look::of(CreatureModel::MagicColossus, 7));
        let rest = Beats {
            idle: 0.,
            time: 0.,
            wind: 0.,
            hit: 0.,
            recover: 0.,
            fall: 0.,
            dying: 0.,
        };
        let arm = Quat::from_rotation_z(0.31) * bow(-0.23);
        let fore = bow(0.27);
        let sample = |occupied, beats| {
            let mut a = Anim::new(7, Vec3::ZERO);
            a.held_props = occupied;
            let mut p = Pose::new();
            p.r(J::ArmL, arm);
            p.r(J::ForeL, fore);
            animate(&mut p, &rig, &a, beats);
            p
        };
        for beats in [
            Beats { wind: 1., ..rest },
            Beats { hit: 1., ..rest },
            Beats {
                recover: 1.,
                ..rest
            },
            Beats { dying: 1., ..rest },
            Beats { fall: 1., ..rest },
        ] {
            let free = sample([false, false], beats);
            let right = sample([true, false], beats);
            assert_eq!(free.rot, right.rot);
            assert!(
                free.rot[J::ArmL as usize].angle_between(arm) > 0.01
                    || free.rot[J::ForeL as usize].angle_between(fore) > 0.01
            );
            for occupied in [[false, true], [true, true]] {
                let got = sample(occupied, beats);
                assert_eq!(got.rot[J::ArmL as usize], arm);
                assert_eq!(got.rot[J::ForeL as usize], fore);
                for (i, rotation) in got.rot.iter().enumerate() {
                    if i != J::ArmL as usize && i != J::ForeL as usize {
                        assert_eq!(*rotation, free.rot[i]);
                    }
                }
            }
        }
    }

    #[test]
    fn dungeon_wild_gestures_move_actual_joints_and_settle() {
        use CreatureModel::*;
        for (model, joint) in [
            (DragonWhelp, J::WingL),
            (Unicorn, J::Neck),
            (Hellhound, J::SecondHead),
            (MagicEye, J::Core),
            (Tentacle, J::Tail),
            (Salamander, J::Head),
            (BileDemon, J::Head),
            (MagicColossus, J::Head),
        ] {
            let (_, rig, _, _) = crate::creatures::rogue_tests::spawn_one(&Look::of(model, 7));
            assert!(rig.joint(joint).is_some(), "{model:?}");
            let a = Anim::new(2, Vec3::ZERO);
            let sample = |c| {
                let mut p = Pose::new();
                animate(&mut p, &rig, &a, c);
                p.rot[joint as usize]
            };
            let rest = Beats {
                idle: 0.,
                time: 0.,
                wind: 0.,
                hit: 0.,
                recover: 0.,
                fall: 0.,
                dying: 0.,
            };
            let idle = |time| {
                sample(Beats {
                    idle: 1.,
                    time,
                    ..rest
                })
            };
            assert!(idle(0.).angle_between(idle(0.84)) > 0.025, "{model:?} idle");
            let wind = sample(Beats { wind: 1., ..rest });
            let hit = sample(Beats { hit: 1., ..rest });
            assert!(wind.angle_between(hit) > 0.15, "{model:?} strike");
            let dead = Beats { fall: 1., ..rest };
            assert_eq!(sample(dead), sample(Beats { time: 8., ..dead }));
            assert!(
                sample(dead).angle_between(Quat::IDENTITY) > 0.1,
                "{model:?} death"
            );
        }
    }
}
