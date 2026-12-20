//! A single sixteen-count phrase in the prolonged-inactivity rotation.
use super::*;
use std::f32::consts::FRAC_PI_2;

pub(super) const ID: u32 = 3;

pub(super) fn eligible(rig: &Rig, anim: &Anim) -> bool {
    !anim.holding_prop
        && rig.plan == Plan::Biped
        && rig.humanoid.is_some()
        && !rig.style.trailing_ghost()
}

pub(super) fn perform(p: &mut Pose, rig: &Rig, progress: f32, weight: f32) {
    // Leave time for the shared antic envelope to settle at each end.
    let count = (progress * 7.0 - 0.30) / 0.39;
    let phase = PI * count;
    let circle = envelope(count, 11.6, 12.4, 14.6, 15.1);
    let gather = envelope(count, 14.35, 14.95, 15.0, 15.4);
    let land = envelope(count, 15.7, 16.0, 16.05, 16.8);
    let sway = phase.sin() * (0.024 + 0.048 * circle);
    let dip = 0.025 + 0.012 * (phase * 2.0).cos() + 0.075 * gather + 0.05 * land;
    p.o(
        J::Hips,
        Vec3::new(sway, -dip, 0.045 * circle * phase.cos()) * weight,
    );
    let twist = (0.075 + circle * 0.17) * phase.cos() * weight;
    p.r(
        J::Hips,
        Quat::from_rotation_y(twist) * Quat::from_rotation_z(-sway * 1.6 * weight),
    );
    p.r(
        J::Torso,
        Quat::from_rotation_y(-twist * 1.4) * Quat::from_rotation_z(sway * 2.2 * weight),
    );
    p.r(
        J::Head,
        bow((0.035 * (phase * 2.0).sin() + gather * 0.12) * weight),
    );

    for (side, arm, fore, hand, delay) in [
        (-1.0, J::ArmR, J::ForeR, J::HandR, 0.0),
        (1.0, J::ArmL, J::ForeL, J::HandL, 1.0),
    ] {
        let rotations = gesture(
            count - delay,
            side,
            rig.rest[fore as usize].length(),
            rig.rest[hand as usize].length(),
        );
        for (joint, target) in [arm, fore, hand].into_iter().zip(rotations) {
            let current = &mut p.rot[joint as usize];
            *current = current.slerp(target, weight);
        }
    }
    let contacts = biped_rest_contacts(rig);
    fit_biped_support(p, rig, &contacts, weight);
    solve_biped_contacts(p, rig, &contacts, weight);
    // Turn only the presentation root in the air. The next antic starts square.
    let flight = ((count - 15.05) / 0.75).clamp(0.0, 1.0);
    p.o(
        J::Lift,
        Vec3::Y * (0.13 * 4.0 * flight * (1.0 - flight) * weight),
    );
    p.r(
        J::Lift,
        Quat::from_rotation_y(FRAC_PI_2 * ease(flight) * weight),
    );
}

type Arm = [Quat; 3];

fn blend(a: Arm, b: Arm, t: f32) -> Arm {
    std::array::from_fn(|i| a[i].slerp(b[i], ease(t)))
}

// Targets are relative to each shoulder, in arm spans. Bend toward the
// supplied elbow hint and keep the local elbow hinge on X. Interpolating
// joint rotations between contacts keeps elbows bent through the sweeps.
fn reach(target: Vec3, hint: Vec3, upper: f32, lower: f32) -> Arm {
    let distance = target.length() * (upper + lower);
    let axis = target.normalize();
    let along = (upper * upper - lower * lower + distance * distance) / (2.0 * distance);
    let bend = (upper * upper - along * along).max(0.0).sqrt();
    let elbow = axis * along + hint.reject_from_normalized(axis).normalize() * bend;
    let y = -elbow.normalize();
    let x = axis.cross(elbow).normalize();
    let shoulder = Quat::from_mat3(&Mat3::from_cols(x, y, x.cross(y)));
    let flex = bend.atan2(along) + bend.atan2(distance - along);
    [shoulder, fwd(flex), Quat::IDENTITY]
}

fn gesture(t: f32, side: f32, upper: f32, lower: f32) -> Arm {
    let forward = |roll: f32| {
        [
            fwd(1.48),
            fwd(0.15) * Quat::from_rotation_y(roll * 0.7),
            Quat::from_rotation_y(roll * 0.3),
        ]
    };
    let palm = side * FRAC_PI_2;
    if t < 2.0 {
        return blend(
            [
                Quat::from_rotation_z(side * 0.16),
                fwd(0.25),
                Quat::IDENTITY,
            ],
            forward(-palm),
            t / 0.88,
        );
    }
    if t < 4.0 {
        return forward(palm * (2.0 * ease((t - 2.0) / 0.8) - 1.0));
    }
    let touch = |x: f32, y, z, hint: Vec3| reach(Vec3::new(side * x, y, z), hint, upper, lower);
    let shoulder = || touch(-0.53, -0.10, 0.30 - side * 0.055, Vec3::new(0.0, -1.0, 0.7));
    if t < 6.0 {
        return blend(forward(palm), shoulder(), (t - 4.0) / 0.9);
    }
    let outside = Vec3::new(side, 0.0, 0.5);
    let head = || touch(-0.10, 0.34, 0.0, outside);
    if t < 8.0 {
        return blend(shoulder(), head(), (t - 6.0) / 0.95);
    }
    let waist = || touch(-0.46, -0.72, 0.35, outside);
    if t < 10.0 {
        return blend(head(), waist(), (t - 8.0) / 0.95);
    }
    let hip = touch(-0.015, -0.83, -0.17, Vec3::new(side, 0.0, -0.7));
    blend(waist(), hip, (t - 10.0) / 0.95)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::creatures::rogue_tests::{animate_look, spawn_one};

    fn dancer() -> Look {
        Look::with_choice(CreatureModel::Human, 7, None).dressed(Wardrobe::Commoner)
    }

    #[test]
    fn macarena_joins_only_the_humanoid_rotation_after_client_inactivity() {
        let (mut app, root) = animate_look(dancer(), 1, |_| Vec3::ZERO);
        let mut anim = app.world_mut().get_mut::<Anim>(root).unwrap();
        anim.seed = 0.0;
        // No preview override. Fourth round, both arms outstretched.
        anim.time = 36.0 + 1.30 + 1.94 * 0.39;
        let arm = app
            .world()
            .get::<Rig>(root)
            .unwrap()
            .joint(J::ArmR)
            .unwrap();
        for (inactive, dancing) in [
            (BORED_AFTER - 0.1, false),
            (BORED_AFTER + 4.0, true),
            (0.0, false),
        ] {
            app.world_mut().insert_resource(Boredom(inactive));
            app.update();
            let forward = app.world().get::<Transform>(arm).unwrap().rotation * Vec3::NEG_Y;
            assert_eq!(forward.z > 0.95, dancing, "{inactive}: {forward:?}");
        }
        let rig = app.world().get::<Rig>(root).unwrap();
        let mut armed = Anim::new(7, Vec3::ZERO);
        armed.seed = 0.0;
        armed.time = 38.0;
        armed.holding_prop = true;
        assert_eq!(antic(&armed, rig).1, 0);
        let (_, rig, _, _) = spawn_one(&Look::with_choice(CreatureModel::Quagga, 7, None));
        let mut anim = Anim::new(7, Vec3::ZERO);
        anim.seed = 0.0;
        for round in 0..12 {
            anim.time = 12.0 * round as f32 + 3.0;
            assert_eq!(antic(&anim, &rig).1, round % 3);
        }
    }

    #[test]
    fn a_prop_in_either_hand_excludes_the_open_palm_dance() {
        let (mut app, root) = animate_look(dancer(), 1, |_| Vec3::ZERO);
        let hands = GripSide::ALL.map(|side| {
            app.world()
                .get::<Rig>(root)
                .unwrap()
                .joint(side.joint())
                .unwrap()
        });
        let prop = app.world_mut().spawn_empty().id();
        app.init_resource::<crate::Game>();
        app.insert_resource(Boredom(BORED_AFTER + 4.0));
        for occupied in [
            [false, false],
            [true, false],
            [false, true],
            [true, true],
            [false, false],
        ] {
            let mut game = app.world_mut().resource_mut::<crate::Game>();
            game.held.clear();
            for (hand, occupied) in hands.into_iter().zip(occupied) {
                if occupied {
                    game.held.insert(
                        hand,
                        (
                            (
                                crate::ItemModel::Dagger,
                                tor_client_3d_model::ItemSurface::Neutral,
                            ),
                            prop,
                        ),
                    );
                }
            }
            app.update();
            let anim = app.world().get::<Anim>(root).unwrap();
            assert_eq!(anim.holding_prop, occupied.into_iter().any(|held| held));
            assert_eq!(
                eligible(app.world().get::<Rig>(root).unwrap(), anim),
                occupied == [false, false]
            );
        }
    }

    #[test]
    fn macarena_alternates_reaches_flips_and_contacts() {
        for side in [-1.0, 1.0] {
            let sample = |count: f32| {
                let [arm, fore, hand] = gesture(count, side, 0.3, 0.28);
                let wrist = arm * (Vec3::NEG_Y * 0.3 + fore * Vec3::NEG_Y * 0.28);
                (wrist, arm * fore * hand * (Vec3::X * -side))
            };
            let (down, palm) = sample(1.0);
            assert!(down.z > 0.56 && palm.y < -0.98);
            let (up, palm) = sample(3.0);
            assert!(up.distance(down) < 0.001 && palm.y > 0.98);
            let shoulder = sample(5.0).0;
            assert!(side * shoulder.x < -0.28 && shoulder.y.abs() < 0.08);
            assert!(sample(7.0).0.y > 0.17);
            let waist = sample(9.0).0;
            assert!(side * waist.x < -0.20 && waist.y < -0.35 && waist.z > 0.15);
            let hip = sample(11.0).0;
            assert!(hip.x.abs() < 0.08 && hip.y < -0.40 && hip.z < -0.06);
        }
    }

    #[test]
    fn leprechaun_toss_blends_into_the_dance_without_reversing_the_wrist() {
        let (_, rig, _, _) = spawn_one(&Look::of(CreatureModel::Leprechaun, 7));
        for hz in [30, 60, 120] {
            for seed in [7, 11, 23, 42] {
                let mut anim = Anim::new(seed, Vec3::ZERO);
                anim.antic = Some(ID);
                let mut last = None;
                for frame in 0..=9 * hz {
                    anim.time = frame as f32 / hz as f32;
                    let hand = pose(&rig, &mut anim, 1.0, 0.0, false, false).rot[J::HandR as usize];
                    if let Some(previous) = last {
                        let speed = hand.angle_between(previous) * hz as f32;
                        assert!(
                            speed < 9.0,
                            "seed {seed} at {hz} Hz, frame {frame}: {speed} rad/s"
                        );
                    }
                    last = Some(hand);
                }
            }
        }
    }

    #[test]
    fn macarena_is_continuous_through_entry_hop_and_exit() {
        let (_, rig, _, _) = spawn_one(&dancer());
        let mut anim = Anim::new(7, Vec3::ZERO);
        anim.antic = Some(ID);
        let mut last: Option<Pose> = None;
        let mut height = 0.0_f32;
        for frame in 0..=540 {
            anim.time = frame as f32 / 60.0;
            let p = pose(&rig, &mut anim, 1.0, 0.0, false, false);
            height = height.max(p.off[J::Lift as usize].y);
            if let Some(prev) = last {
                for (i, q) in p.rot.iter().enumerate() {
                    let angle = q.angle_between(prev.rot[i]);
                    assert!(angle < 0.30, "frame {frame}, joint {i}: {angle}");
                    assert!(p.off[i].distance(prev.off[i]) < 0.04);
                }
            }
            if frame == 480 {
                let rest = pose(&rig, &mut anim, 0.0, 0.0, false, false);
                assert_eq!(p.rot, rest.rot);
                assert_eq!(p.off, rest.off);
            }
            last = Some(p);
        }
        assert!(height > 0.08);
    }
}
