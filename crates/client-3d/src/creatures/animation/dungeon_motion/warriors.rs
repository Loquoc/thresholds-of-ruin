//! Additive upper body performances over the shared foot and grip solves.
use super::*;

pub(super) fn animate(p: &mut Pose, rig: &Rig, a: &Anim, c: Beats) {
    use CreatureModel::*;
    let Beats {
        time: t,
        idle,
        wind: w,
        hit: h,
        recover: r,
        dying: d,
        fall: f,
    } = c;
    let yaw = Quat::from_rotation_y;
    let roll = Quat::from_rotation_z;
    // The common resting pose can already own a palm (for example,
    // hands resting on the hip). Blend the secondary idle accent into
    // the unused fraction instead of bending the same chain twice.
    let left = if a.free_grip(rig, GripSide::Left) {
        p.unclaimed_idle(GripSide::Left, idle)
    } else {
        0.
    };
    let right = if a.free_grip(rig, GripSide::Right) {
        p.unclaimed_idle(GripSide::Right, idle)
    } else {
        0.
    };
    match rig.model {
        Giant => {
            // Heave both fists high, then throw the shoulders into a descending blow.
            let sigh = (t * 1.75).sin();
            p.r(
                J::Torso,
                bow(0.075 * sigh * idle - 0.29 * w + 0.32 * h + 0.15 * r - 0.22 * d),
            );
            p.r(
                J::Head,
                yaw(0.21 * idle * (t * 1.2).sin())
                    * bow(0.14 * idle - 0.19 * h + 0.34 * f)
                    * roll(-0.28 * f),
            );
            for (arm, fore, s) in [(J::ArmL, J::ForeL, 1.), (J::ArmR, J::ForeR, -1.)] {
                p.r(
                    arm,
                    roll(s * (0.095 * idle * (1. + sigh) + 0.37 * w + 0.41 * d))
                        * fwd((if s > 0. { 1.5 } else { 0.64 }) * w
                            + (if s > 0. { 0.74 } else { -0.27 }) * h
                            - 0.34 * r),
                );
                p.r(fore, fwd(0.65 * w + 0.33 * d - 0.19 * f));
            }
        }
        DarkElf => {
            // Look over one shoulder, turn edge-on and drive through the point.
            let glance = (t * 1.44).sin().powi(5) * idle;
            let pivot = -0.46 * w + 0.48 * h + 0.22 * r;
            p.r(
                J::Torso,
                yaw(pivot - 0.14 * glance - 0.39 * d) * roll(0.13 * w - 0.16 * h + 0.21 * f),
            );
            p.r(
                J::Head,
                yaw(0.53 * glance - 0.74 * pivot) * bow(0.13 * glance + 0.33 * f),
            );
            p.r(
                J::ArmL,
                roll(0.33 * left + 0.65 * h + 0.6 * r) * bow(0.36 * h),
            );
            p.r(
                J::ForeL,
                fwd(0.53 * left + 1.27 * d + 0.39 * f) * roll(-0.54 * d),
            );
            p.r(J::ArmR, yaw(-0.48 * h) * bow(0.45 * w - 0.16 * h));
        }
        Goblin => {
            // Twitchy lookout, with a low backswing and an upward hook.
            let dart = (t * 4.1).sin() * idle;
            p.r(
                J::Head,
                yaw(0.38 * dart + 0.21 * d)
                    * roll(-0.18 * dart + 0.49 * f)
                    * bow(0.15 * w - 0.28 * h),
            );
            p.r(
                J::Torso,
                roll(0.1 * dart + 0.32 * w - 0.27 * h - 0.14 * r)
                    * bow(0.26 * w - 0.16 * h - 0.4 * d),
            );
            p.r(
                J::ArmR,
                roll(-0.65 * w - 0.21 * h - 0.72 * d) * bow(0.66 * w - 0.37 * h - 0.46 * r),
            );
            p.r(J::ForeR, fwd(0.25 * right + 0.43 * r));
            p.r(
                J::ArmL,
                roll(0.53 * h + 0.97 * d) * fwd(0.42 * w + 0.61 * d),
            );
        }
        Imp => {
            // Rub eager hands together. The off hand chops just ahead of the pick.
            let rub = (t * 11.).sin();
            p.r(
                J::Torso,
                bow(0.11 * idle + 0.28 * h + 0.21 * f) * yaw(0.43 * (h - w) - 0.29 * r),
            );
            p.r(
                J::Head,
                roll(0.19 * idle * (t * 3.).sin() - 0.49 * f) * bow(0.08 * rub * idle - 0.33 * d),
            );
            for (arm, fore, s, k) in [
                (J::ArmL, J::ForeL, 1., left),
                (J::ArmR, J::ForeR, -1., right),
            ] {
                p.r(
                    arm,
                    fwd(k * (0.39 + 0.09 * s * rub)
                        + if s > 0. {
                            1.04 * w - 0.34 * h + 0.36 * r
                        } else {
                            0.51 * w - 0.32 * h
                        })
                        * roll(s * (0.77 * d + 0.21 * f)),
                );
                p.r(
                    fore,
                    roll(-s * (0.49 * k + 0.42 * f)) * fwd(0.68 * k + 0.79 * d),
                );
            }
        }
        Fairy => {
            // Follow a rising palm, then fling both arms wide as the spell blooms.
            let lift = 0.5 + 0.5 * (t * 3.2).sin();
            p.r(
                J::Head,
                yaw(0.35 * left * lift)
                    * roll(0.25 * idle * (t * 2.2).cos() - 0.41 * f)
                    * bow(0.18 * w - 0.24 * h + 0.27 * f),
            );
            p.r(
                J::Torso,
                yaw(-0.51 * w + 0.47 * h + 0.35 * r + 0.46 * d) * bow(-0.19 * h + 0.31 * f),
            );
            for (arm, fore, s, k) in [
                (J::ArmL, J::ForeL, 1., left * lift),
                (J::ArmR, J::ForeR, -1., right * (1. - lift)),
            ] {
                p.r(
                    arm,
                    roll(s * (0.47 * k + 0.91 * h + 0.45 * r + 0.72 * d))
                        * fwd(0.59 * k + 0.72 * w + 0.44 * h),
                );
                p.r(
                    fore,
                    fwd(0.53 * k + 0.56 * w + 0.97 * f) * roll(-s * 0.42 * f),
                );
            }
        }

        DarkAngel => {
            // A slow benediction becomes a diagonal cut behind the leading wing.
            let bless = (0.5 + 0.5 * (t * 1.83).sin()) * left;
            p.r(
                J::Head,
                bow(0.18 * bless - 0.18 * w + 0.39 * f) * yaw(0.31 * w - 0.24 * h),
            );
            p.r(
                J::Torso,
                yaw(-0.35 * w + 0.41 * h + 0.14 * r) * roll(-0.18 * w + 0.17 * h - 0.21 * d),
            );
            p.r(
                J::ArmL,
                roll(0.33 * bless + 0.74 * h + 0.48 * d) * fwd(0.71 * bless + 1.31 * d),
            );
            p.r(J::ForeL, fwd(0.97 * bless + 0.57 * w + 0.67 * f));
            p.r(
                J::ArmR,
                roll(-0.52 * w + 0.18 * h) * fwd(0.57 * w - 0.24 * h - 0.32 * r),
            );
            p.r(J::WingL, yaw(-0.55 * w + 0.42 * h) * roll(-0.41 * d));
            p.r(J::WingR, roll(0.59 * h + 0.24 * r + 0.21 * f));
        }
        HornedReaper => {
            // Shoulders lead the scythe through a horizontal arc.
            let hunt = (t * 1.35).sin() * idle;
            let twist = -0.59 * w + 0.56 * h + 0.29 * r;
            p.r(
                J::Torso,
                yaw(twist + 0.12 * hunt - 0.26 * f) * bow(0.09 * idle + 0.21 * h - 0.32 * d),
            );
            p.r(
                J::Head,
                yaw(-0.7 * twist + 0.24 * hunt) * bow(0.14 * idle - 0.24 * d + 0.37 * f),
            );
            p.r(
                J::ArmR,
                roll(-0.57 * w - 0.29 * h - 0.41 * d) * yaw(-0.44 * w + 0.34 * h + 0.28 * r),
            );
            p.r(J::ForeR, fwd(0.41 * w - 0.2 * h + 0.35 * d));
            p.r(
                J::ArmL,
                fwd(0.36 * left + 0.69 * w - 0.33 * h) * roll(0.48 * h + 0.63 * d),
            );
            p.r(J::ForeL, fwd(0.31 * left + 1.1 * d + 0.41 * f));
        }
        Skeleton => {
            // The elbow and ticking skull trail the rib cage.
            let tick = (3. * (t * 2.6).sin()).tanh();
            p.r(
                J::Head,
                roll(0.27 * idle * tick - 0.37 * w + 0.2 * r + 0.71 * f)
                    * yaw(0.34 * idle * (t * 1.5).cos() - 0.49 * d),
            );
            p.r(
                J::Torso,
                bow(0.12 * idle * tick - 0.26 * w + 0.36 * h + 0.23 * f),
            );
            p.r(
                J::ArmR,
                bow(0.47 * w - 0.32 * h + 0.32 * r) * roll(-0.89 * d),
            );
            p.r(J::ForeR, fwd(0.73 * w - 0.28 * h + 0.56 * r));
            p.r(
                J::ArmL,
                roll(0.33 * left + 0.69 * w + 1.18 * d + 0.28 * f) * bow(0.51 * h),
            );
            p.r(
                J::ForeL,
                fwd(left * (0.53 + 0.22 * tick) + 0.85 * w - 0.43 * r),
            );
        }
        _ => {}
    }
    // Ground-plane splay at rest. Let the fingers lead the shoulder down
    // for the angel, while the reaper falls with its weapon arm flung wide.
    let (open, fold, knee) = match rig.model {
        DarkAngel => (1.03, 0.32, 0.11),
        HornedReaper => (-0.43, -0.86, 0.38),
        Giant => (0.41, -0.37, 0.12),
        Goblin => (-0.65, -0.52, 0.78),
        Fairy => (-0.52, 0.26, 0.64),
        Skeleton => (0.68, -0.79, 0.49),
        DarkElf => (-0.37, 0.18, 0.21),
        Imp => (0.58, 0.21, 0.89),
        _ => return,
    };
    p.r(J::ArmL, roll(open * f));
    p.r(J::ArmR, roll(fold * f));
    p.r(J::LegL, fwd(knee * f));
    p.r(J::ShinL, bow(1.85 * knee * f));
    // Aim the actual blade, not the hand alone. Express the trajectory
    // in chest space, cancelling the elbow's changing frame at the wrist.
    if a.signature_grips[GripSide::Right.index()] && (w + h + r) > 0. {
        let target = match rig.model {
            HornedReaper => {
                yaw(-1.02 * w + 0.65 * h + 0.53 * r) * fwd(0.46 * w + 0.12 * h) * roll(1.39)
            }
            DarkAngel => {
                yaw(-0.56 * w + 0.74 * h + 0.39 * r)
                    * fwd(0.99 * w - 0.34 * h - 0.54 * r)
                    * roll(1.36)
            }
            _ => return,
        };
        let reach = p.rot[J::ArmR as usize] * p.rot[J::ForeR as usize];
        let wrist = &mut p.rot[J::HandR as usize];
        *wrist = wrist.slerp(reach.inverse() * target, (w + h + 0.35 * r).min(1.));
    }
}

#[test]
fn dungeon_warriors_have_individual_accents_and_settle() {
    use CreatureModel::*;
    let mut attacks = Vec::new();
    for m in [
        Giant,
        DarkElf,
        Goblin,
        Imp,
        Fairy,
        DarkAngel,
        HornedReaper,
        Skeleton,
    ] {
        let (_, rig, _, _) = crate::creatures::rogue_tests::spawn_one(&Look::of(m, 7));
        let sample = |t, fall, action| {
            let mut p = Pose::new();
            let mut a = Anim::new(7, Vec3::ZERO);
            a.time = t;
            a.fallen = fall;
            a.action = action;
            dungeon_motion(&mut p, &rig, &a);
            [J::Torso, J::Head, J::ArmR, J::ArmL].map(|j| p.rot[j as usize])
        };
        let hit = sample(0., 0., Some((Move::Strike, Move::Strike.impact())));
        assert!(!attacks.contains(&hit), "{m:?}");
        attacks.push(hit);
        assert_ne!(sample(0., 0., None), sample(1., 0., None), "{m:?}");
        assert_ne!(hit, sample(0., 0., Some((Move::Strike, 0.2))), "{m:?}");
        assert_eq!(sample(0., 1., None), sample(2., 1., None), "{m:?}");
    }
}

#[test]
fn dungeon_blades_sweep_through_contact() {
    for m in [CreatureModel::DarkAngel, CreatureModel::HornedReaper] {
        let (_, rig, _, _) = crate::creatures::rogue_tests::spawn_one(&Look::of(m, 7));
        let mut a = Anim::new(7, Vec3::ZERO);
        a.signature_grips[GripSide::Right.index()] = true;
        for (phase, side) in [(0.21, -1.), (Move::Strike.impact(), 1.)] {
            a.action = Some((Move::Strike, phase));
            let mut p = Pose::new();
            dungeon_motion(&mut p, &rig, &a);
            let axis = p.rot[J::ArmR as usize]
                * p.rot[J::ForeR as usize]
                * p.rot[J::HandR as usize]
                * Vec3::Z;
            assert!(axis.x * side > 0.24, "{m:?} {phase} {axis:?}");
        }
    }
}

#[test]
fn warrior_idle_accents_yield_to_prior_hand_gestures_without_changing_actions() {
    let look = Look::with_choice(
        CreatureModel::DarkElf,
        42,
        Some(Variant {
            woman: true,
            ..default()
        }),
    );
    let (_, rig, _, _) = crate::creatures::rogue_tests::spawn_one(&look);
    let a = Anim::new(42, Vec3::ZERO);
    let idle_beats = Beats {
        time: 1.25,
        idle: 1.,
        wind: 0.,
        hit: 0.,
        recover: 0.,
        dying: 0.,
        fall: 0.,
    };
    let sample = |claim, beats| {
        let mut pose = Pose::new();
        pose.claim_idle_hand(GripSide::Left, claim);
        animate(&mut pose, &rig, &a, beats);
        pose
    };
    let free = sample(0., idle_beats);
    let half = sample(0.5, idle_beats);
    let owned = sample(1., idle_beats);
    for j in [J::ArmL, J::ForeL] {
        let i = j as usize;
        let full = free.rot[i].angle_between(owned.rot[i]);
        assert!(full > 0.2);
        assert!((half.rot[i].angle_between(owned.rot[i]) - full * 0.5).abs() < 0.001);
    }
    for j in [
        J::ArmR,
        J::ForeR,
        J::HandR,
        J::Head,
        J::Torso,
        J::LegL,
        J::LegR,
    ] {
        assert_eq!(owned.rot[j as usize], free.rot[j as usize]);
    }
    let action = Beats {
        idle: 0.,
        wind: 0.8,
        hit: 0.5,
        recover: 0.3,
        ..idle_beats
    };
    assert_eq!(sample(0., action).rot, sample(1., action).rot);
    // This is the actual earlier pose, not just an artificial claim.
    let mut posed = Pose::new();
    idle(&mut posed, &rig, 4., 0.7, 1., &a);
    assert!(posed.idle_hand_claim[GripSide::Left.index()] > 0.99);
    assert_eq!(posed.idle_hand_claim[GripSide::Right.index()], 0.);
    let mut busy = Anim::new(42, Vec3::ZERO);
    busy.held_props[GripSide::Left.index()] = true;
    let mut posed = Pose::new();
    idle(&mut posed, &rig, 4., 0.7, 1., &busy);
    assert_eq!(posed.idle_hand_claim, [0.; 2]);
}
