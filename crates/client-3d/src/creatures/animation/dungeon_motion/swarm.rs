use super::*;

// The ground creatures have already solved their feet against the weight
// transfer. Keep the performance above that platform until contact breaks.
pub(super) fn animate(p: &mut Pose, rig: &Rig, a: &Anim, c: Beats) {
    use CreatureModel::*;
    let Beats {
        time: t,
        idle,
        wind,
        hit,
        recover,
        fall,
        dying,
        ..
    } = c;
    let yaw = Quat::from_rotation_y;
    let roll = Quat::from_rotation_z;
    match rig.model {
        Drider => {
            // Inspect a strand, draw it back, then cast across the body.
            let inspect = idle * (0.5 + 0.5 * (t * 1.61).sin()).powi(3);
            let twist = 0.31 * inspect - 0.48 * wind + 0.37 * hit + 0.16 * recover;
            p.r(
                J::Torso,
                yaw(twist) * bow(-0.15 * wind + 0.23 * hit + 0.29 * dying) * roll(-0.18 * fall),
            );
            p.r(
                J::Head,
                yaw(-0.74 * twist)
                    * roll(0.25 * inspect - 0.31 * fall)
                    * bow(0.16 * inspect - 0.12 * hit + 0.37 * dying),
            );
            if a.both_grips_free(rig) {
                p.r(
                    J::ArmL,
                    roll(0.28 * inspect + 0.93 * wind + 0.35 * recover)
                        * fwd(0.71 * inspect + 1.28 * hit),
                );
                p.r(J::ForeL, fwd(1.42 * inspect + 0.81 * wind + 0.23 * hit));
                p.r(J::ArmR, roll(-0.56 * wind - 0.83 * hit) * fwd(0.79 * wind));
                p.r(J::ForeR, fwd(0.42 * inspect + 0.62 * wind));
            }
            return;
        }
        Spider | Beetle | Fly | Firefly => (),
        _ => return,
    }
    let gape = match rig.model {
        Spider => {
            // Freeze, cant the eyes toward prey, snap and tug sideways.
            let watch = idle * (t * 2.2).sin().powi(7);
            p.r(
                J::Head,
                roll(0.42 * watch - 0.21 * wind + 0.34 * recover)
                    * yaw(-0.32 * recover)
                    * bow(-0.27 * wind + 0.24 * hit + 0.53 * fall),
            );
            p.o(J::Head, Vec3::Z * (0.071 * hit - 0.032 * wind));
            0.23 * watch.abs() + 0.21 * wind - 0.13 * hit + 0.33 * recover + 0.18 * dying
        }
        Beetle => {
            // Ratchet the pincers while sniffing, scoop up under the target.
            let clack = idle * (t * 1.9).cos().max(0.).powi(4);
            p.r(
                J::Head,
                bow(0.23 * clack + 0.39 * wind - 0.94 * hit - 0.33 * recover - 0.33 * fall)
                    * roll(0.27 * dying),
            );
            p.o(J::Head, Vec3::Y * (0.083 * hit - 0.033 * wind));
            0.37 * clack * (t * 9.).sin().abs() - 0.19 * wind + 0.17 * hit + 0.39 * fall
        }
        Fly => {
            // Rub the front feet, bank out and dart straight back in.
            let rub = idle * (0.5 + 0.5 * (t * 3.).sin());
            let dart = idle * (t * 4.).sin().powi(5);
            p.o(
                J::Body,
                Vec3::new(
                    0.105 * dart - 0.18 * wind,
                    0.055 * wind,
                    0.19 * hit - 0.12 * wind,
                ),
            );
            p.r(
                J::Body,
                roll(-0.23 * dart + 0.44 * wind - 0.24 * hit + 0.23 * dying * (fall * 29.).sin()),
            );
            for (_, hip, knee, leg) in dungeon::legs(Fly).take(2) {
                p.r(hip, yaw(-leg.side * 0.72 * rub));
                p.r(
                    knee,
                    roll(-leg.side * 0.43 * rub)
                        * fwd((0.48 + leg.side * 0.15 * (t * 25.).sin()) * rub + 0.58 * hit),
                );
            }
            p.r(
                J::Head,
                yaw(0.38 * dart) * bow(0.29 * rub - 0.43 * hit + 0.26 * fall),
            );
            0.09 * rub + 0.19 * hit + 0.14 * dying
        }
        Firefly => {
            // Present the lantern, then swing the abdomen under the thorax.
            let glow = idle * (0.5 + 0.5 * (t * 2.36).sin()).powi(2);
            p.r(
                J::Tail,
                bow(0.74 * glow + 0.72 * wind - 0.92 * hit - 0.37 * fall) * yaw(0.32 * recover),
            );
            p.o(J::Body, Vec3::Y * (0.126 * glow + 0.15 * wind - 0.1 * hit));
            p.r(
                J::Body,
                bow(0.22 * glow + 0.31 * wind - 0.49 * hit) * roll(-0.42 * recover - 0.32 * dying),
            );
            p.r(
                J::Head,
                bow(-0.31 * glow + 0.28 * hit - 0.23 * fall) * roll(0.24 * glow),
            );
            for (wing, side) in [(J::WingTipL, 1.), (J::WingTipR, -1.)] {
                p.r(wing, yaw(side * (0.28 * glow - 0.42 * wind + 0.69 * fall)));
            }
            0.11 * glow - 0.27 * wind + 0.25 * hit
        }
        _ => unreachable!(),
    };
    for (j, side) in [(J::MandibleL, 1.), (J::MandibleR, -1.)] {
        p.r(j, yaw(side * gape));
    }
    // A wave of contractions runs down the legs as the creature rolls.
    if dying > 0. {
        let rate = match rig.model {
            Fly => 38.,
            Spider => 22.,
            Beetle => 11.,
            _ => 7.,
        };
        for (i, _, knee, leg) in dungeon::legs(rig.model) {
            p.r(
                knee,
                roll(leg.side * 0.36 * dying * (fall * rate - i as f32 * 0.77).sin()),
            );
        }
    }
}

#[cfg(test)]
#[test]
fn dungeon_swarm_performs_above_planted_feet_and_settles() {
    use CreatureModel::*;
    for model in [Drider, Spider, Beetle, Fly, Firefly] {
        let (_, rig, _, _) = crate::creatures::rogue_tests::spawn_one(&Look::of(model, 7));
        let a = Anim::new(7, Vec3::ZERO);
        let sample = |time, idle, hit, fall| {
            let mut p = Pose::new();
            animate(
                &mut p,
                &rig,
                &a,
                Beats {
                    time,
                    idle,
                    wind: 0.,
                    hit,
                    recover: 0.,
                    fall,
                    dying: 0.,
                },
            );
            p
        };
        let idle = sample(0.57, 1., 0., 0.);
        let strike = sample(0.57, 0., 1., 0.);
        let end = sample(0.57, 0., 0., 1.);
        assert_ne!(
            idle.rot[J::Head as usize],
            strike.rot[J::Head as usize],
            "{model:?}"
        );
        assert_ne!(
            strike.rot[J::Head as usize],
            end.rot[J::Head as usize],
            "{model:?}"
        );
        assert_eq!(end.rot, sample(9., 0., 0., 1.).rot);
        if !dungeon::airborne(model) {
            for j in [J::Body, J::Hips, J::Crawl0, J::Knee0] {
                assert_eq!(strike.rot[j as usize], Quat::IDENTITY);
                assert_eq!(strike.off[j as usize], Vec3::ZERO);
            }
        }
    }
}
