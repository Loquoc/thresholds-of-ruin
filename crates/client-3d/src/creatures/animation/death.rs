//! Death timing and the performances that lead into the shared settled poses.
use super::*;

/// A client-only visual choice, made once when a living actor dies.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Deserialize, serde::Serialize)]
#[serde(rename_all = "snake_case")]
pub enum DeathMotion {
    #[default]
    Collapse,
    Stagger,
    Dramatic,
}

impl DeathMotion {
    pub(in crate::creatures) fn choose(percentile: u8) -> Self {
        match percentile {
            0..=4 => Self::Dramatic,
            5..=51 => Self::Collapse,
            _ => Self::Stagger,
        }
    }

    pub(in crate::creatures) fn duration(self) -> f32 {
        match self {
            Self::Collapse => 1.1,
            Self::Stagger => 1.52,
            Self::Dramatic => 3.18,
        }
    }

    /// Negative phases are the old, fixed-length corridor-facing pre-roll.
    pub(in crate::creatures) fn advance(self, phase: f32, dt: f32) -> f32 {
        let facing = (-phase).max(0.0) * Self::Collapse.duration();
        if dt < facing {
            phase + dt / Self::Collapse.duration()
        } else {
            (phase.max(0.0) + (dt - facing) / self.duration()).min(1.0)
        }
    }

    pub(in crate::creatures) fn fall(self, phase: f32) -> f32 {
        let start = match self {
            Self::Collapse => 0.0,
            Self::Stagger => 0.25,
            Self::Dramatic => 0.54,
        };
        ((phase - start) / (1.0 - start)).clamp(0.0, 1.0)
    }

    pub(in crate::creatures) fn beats(self, phase: f32) -> (f32, f32) {
        match self {
            Self::Collapse => (0.0, 0.0),
            Self::Stagger => (envelope(phase, 0.0, 0.12, 0.20, 0.40), 0.0),
            Self::Dramatic => (
                envelope(phase, 0.0, 0.12, 0.18, 0.28),
                envelope(phase, 0.23, 0.37, 0.50, 0.67),
            ),
        }
    }
}

/// Shape visual progress only: variants, timings and corpse ownership stay shared.
pub(super) fn settle(p: &mut Pose, rig: &Rig, anim: &Anim) {
    let fall = anim.death_fall();
    if rig.style.trailing_ghost() {
        if let Some(phase) = anim.dead {
            ghost_descent(p, rig, anim, phase, fall);
            return;
        }
    }
    // A revived actor uses residual fall progress to stand up. Only
    // an actual death should get the Phantom's alternate descent.
    if rig.style != Style::Phantom || anim.dead.is_none() {
        death_pose(p, rig, ease(fall), anim.seed);
        return;
    }

    // The Phantom hangs in the air longer before reaching the shared corpse pose.
    death_pose(p, rig, ease(fall * fall), anim.seed);
    if (0.0..1.0).contains(&fall) {
        let arc = (PI * fall).sin();
        let side = if anim.seed > 5.0 { 1.0 } else { -1.0 };
        p.o(J::Lift, Vec3::new(side * 0.08, 0.23, -0.11) * arc);
    }
}

fn ghost_descent(p: &mut Pose, rig: &Rig, anim: &Anim, phase: f32, fall: f32) {
    let side = if anim.seed > 5.0 { 1.0 } else { -1.0 };
    // Keep the train from sweeping sideways on the first frame, and meet
    // the same settled corpse used when discovering a body or reviving it.
    death_pose(p, rig, ease(fall * fall), anim.seed);
    let (brace, flourish) = anim.death_motion.beats(phase);
    let recoil = if anim.death_motion == DeathMotion::Collapse {
        envelope(phase, 0.0, 0.25, 0.34, 0.72)
    } else {
        0.0
    };
    let hang = envelope(fall, 0.0, 0.47, 0.60, 1.0);
    p.o(
        J::Lift,
        Vec3::new(
            side * (0.23 * brace + 0.16 * flourish),
            0.13 * hang + 0.12 * brace + 0.43 * flourish,
            -0.16 * recoil - 0.07 * brace + 0.10 * flourish,
        ),
    );
    p.r(
        J::Torso,
        bow(0.36 * recoil + 0.17 * brace - 0.29 * flourish)
            * Quat::from_rotation_z(-side * (0.32 * brace + 0.23 * flourish)),
    );
    p.r(J::Head, bow(0.22 * recoil - 0.24 * flourish));
    for (arm, fore, hand) in [(J::ArmL, J::ForeL, 1.0), (J::ArmR, J::ForeR, -1.0)] {
        let lead = f32::from(u8::from(side == hand));
        p.r(
            arm,
            fwd(0.35 * recoil + 0.34 * brace * lead + 0.44 * flourish)
                * Quat::from_rotation_z(
                    hand * (-0.23 * recoil + (0.33 + 0.26 * lead) * brace + 1.10 * flourish),
                ),
        );
        p.r(fore, fwd(0.48 * recoil + 0.19 * brace + 0.32 * flourish));
    }
    // A glide or an interrupted gesture supplies the first frame. This is
    // pose transfer only; the cancelled action itself never resumes.
    if let Some(entry) = anim.death_entry {
        let elapsed = phase.max(0.0) * anim.death_motion.duration();
        let release = ease(elapsed / 0.32);
        if release < 1.0 {
            let mut live = Pose::new();
            let breath = (entry.started_at * 1.8 + anim.seed).sin();
            biped_pose(
                &mut live,
                rig,
                0.0,
                anim.walk,
                breath,
                entry.action,
                anim.carriage,
                anim.hands(rig),
            );
            ghost_hover(
                &mut live,
                entry.started_at,
                anim.seed,
                entry.speed,
                entry.ghost_bank,
                ghost_arms_free(entry.action.map(|(motion, _)| motion)),
            );
            p.death_entry_authored = true;
            let lift = J::Lift as usize;
            p.off[lift] = live.off[lift].lerp(p.off[lift], release);
            p.rot[lift] = live.rot[lift].slerp(p.rot[lift], release);
            for joint in [
                J::Torso,
                J::Head,
                J::ArmL,
                J::ArmR,
                J::ForeL,
                J::ForeR,
                J::HandL,
                J::HandR,
            ] {
                let joint = joint as usize;
                p.rot[joint] = live.rot[joint].slerp(p.rot[joint], release);
            }
        }
    }
}

pub(super) fn perform(p: &mut Pose, rig: &Rig, anim: &Anim, phase: f32) {
    if rig.style.trailing_ghost() {
        return;
    }
    if rig.style == Style::Wraith {
        wraith_fall(p, anim.hands(rig), anim.death_motion, phase);
        return;
    }
    let side = if anim.seed > 5.0 { 1.0 } else { -1.0 };
    if anim.death_motion == DeathMotion::Collapse && rig.plan == Plan::Biped {
        heavy_biped_collapse(p, rig.style, phase, side);
    }
    let (brace, flourish) = anim.death_motion.beats(phase);
    if brace == 0.0 && flourish == 0.0 {
        return;
    }
    let wobble = (phase * 42.0).sin() * flourish;
    let tilt = |angle| Quat::from_rotation_z(side * angle);
    let splay = |side: f32, angle| Quat::from_rotation_z(side * angle);
    if rig.style == Style::Phantom {
        // Drift away from the blow instead of clutching the chest.
        p.o(
            J::Lift,
            Vec3::new(side * 0.16 * flourish, 0.08 * brace + 0.28 * flourish, 0.0),
        );
        p.r(J::Torso, bow(-0.18 * brace) * tilt(0.23 * flourish));
        for (arm, fore, handed) in [(J::ArmL, J::ForeL, 1.0), (J::ArmR, J::ForeR, -1.0)] {
            p.r(
                arm,
                splay(handed, 0.20 * brace + 0.92 * flourish) * fwd(-0.31 * brace),
            );
            p.r(fore, fwd(0.22 * brace + 0.49 * flourish));
        }
        return;
    }
    match rig.plan {
        Plan::Biped => {
            // Buckle and grab at the chest. In the theatrical follow-up,
            // one arm flies up as the other trails before the grounded fall.
            p.r(
                J::Torso,
                bow(0.32 * brace - 0.24 * flourish) * tilt(0.16 * flourish + 0.09 * wobble),
            );
            p.r(
                J::Head,
                bow(0.14 * brace - 0.28 * flourish) * tilt(0.12 * wobble),
            );
            for (arm, fore, handed) in [(J::ArmL, J::ForeL, 1.0), (J::ArmR, J::ForeR, -1.0)] {
                let (throw, spread, bend) = if handed == side {
                    (0.48, 1.95, 0.52)
                } else {
                    (0.78, 0.62, 0.70)
                };
                p.r(
                    arm,
                    fwd(0.64 * brace + throw * flourish)
                        * splay(handed, -0.28 * brace + spread * flourish),
                );
                p.r(fore, fwd(0.95 * brace + bend * flourish));
            }
        }
        Plan::Bird if rig.style.flies() => {
            // One failed wing stroke, or several emphatic corrections.
            let beat = (phase * 68.0).sin() * flourish;
            p.r(J::WingL, splay(1.0, 0.66 * brace + 0.58 * beat));
            p.r(J::WingR, splay(-1.0, 0.28 * brace + 0.58 * beat));
            p.r(J::Lift, tilt(0.27 * brace + 0.30 * wobble));
            p.o(J::Lift, Vec3::Y * (0.05 * brace + 0.12 * flourish));
            p.r(J::Neck, bow(0.28 * brace - 0.26 * flourish));
        }
        Plan::Bird => {
            p.r(
                J::Neck,
                bow(0.42 * brace - 0.34 * flourish) * tilt(0.24 * wobble),
            );
            p.r(
                J::Head,
                bow(-0.22 * brace + 0.19 * flourish) * tilt(-0.16 * wobble),
            );
            p.r(J::Body, tilt(0.045 * brace + 0.07 * wobble));
            if anim.death_motion == DeathMotion::Dramatic {
                // A flightless bird can recoil and lose its balance without
                // abandoning its supported feet during the performance.
                grounded_brace(p, rig, anim, phase, side);
            }
        }
        Plan::Quadruped | Plan::Centaur => {
            if anim.death_motion == DeathMotion::Dramatic {
                grounded_brace(p, rig, anim, phase, side);
            }
            p.r(
                J::Neck,
                bow(0.36 * brace - 0.37 * flourish) * tilt(0.13 * wobble),
            );
            p.r(
                J::Head,
                bow(-0.17 * brace + 0.16 * flourish) * tilt(-0.14 * wobble),
            );
            p.r(J::Jaw, bow(0.47 * flourish));
            p.r(
                J::Tail,
                Quat::from_rotation_y(side * (0.28 * brace - 0.42 * wobble)),
            );
            if rig.plan == Plan::Centaur {
                p.r(J::Torso, bow(0.29 * brace - 0.20 * flourish));
                p.r(J::ArmL, fwd(0.55 * brace) * splay(1.0, 0.98 * flourish));
                p.r(J::ArmR, fwd(0.40 * brace) * splay(-1.0, 0.83 * flourish));
            } else if matches!(rig.style, Style::Dragon | Style::Griffin) {
                p.r(J::WingL, splay(-1.0, 0.77 * flourish));
                p.r(J::WingR, splay(1.0, 0.77 * flourish));
            }
        }
        Plan::Rooted => {
            p.r(J::Neck, tilt(0.39 * brace - 0.46 * flourish));
            p.r(
                J::Torso,
                bow(-0.18 * brace + 0.35 * flourish) * tilt(0.16 * wobble),
            );
            p.r(J::Jaw, bow(0.18 * brace + 0.68 * flourish));
        }
        Plan::Serpent => {
            // The head rise travels down the segmented body in place_segments.
            p.o(J::Lift, Vec3::X * side * (0.09 * brace + 0.11 * wobble));
        }
        Plan::Floater => {
            p.o(
                J::Lift,
                Vec3::new(
                    side * (0.16 * brace + 0.24 * wobble),
                    0.10 * brace + 0.33 * flourish,
                    0.0,
                ),
            );
            p.r(
                J::Lift,
                tilt(0.15 * brace + 0.45 * wobble) * Quat::from_rotation_y(side * 0.64 * flourish),
            );
        }
        Plan::Arthropod | Plan::Marker => {
            p.r(J::Lift, tilt(0.23 * brace + 0.29 * wobble));
            p.o(J::Lift, Vec3::Y * (0.04 * brace + 0.20 * flourish));
        }
    }
}

/// The rare fall starts with a backward recoil and a failed sideways
/// recovery. Keep the supported feet, paws and hooves down as weight shifts;
/// unsupported grasping limbs and wings retain their own motion.
fn grounded_brace(p: &mut Pose, rig: &Rig, anim: &Anim, phase: f32, side: f32) {
    let recoil = envelope(phase, 0.02, 0.13, 0.17, 0.29);
    let falter = envelope(phase, 0.23, 0.40, 0.54, 0.68);
    let load = recoil.max(falter);
    if load == 0.0 {
        return;
    }
    // Leave the shared rolling fall in charge of the final pose.
    let release = 1.0 - ease(anim.death_motion.fall(phase) / 0.25);
    p.o(
        J::Lift,
        Vec3::new(
            side * 0.26 * falter,
            -0.17 * recoil - 0.23 * falter,
            -0.15 * recoil + 0.09 * falter,
        ) * rig.legs
            * release,
    );
    p.r(
        J::Body,
        bow((-0.055 * recoil + 0.085 * falter) * release)
            * Quat::from_rotation_z(-side * 0.09 * falter * release),
    );
    for leg in walk_legs(rig, anim).into_iter().flatten() {
        beast_limb(
            p,
            leg.thigh,
            leg.shin,
            leg.foot,
            rig.rest[leg.body as usize],
            rig.rest[leg.thigh as usize],
            rig.rest[leg.shin as usize],
            rig.rest[leg.foot as usize],
            leg.rest.with_y(leg.floor),
            leg.bend,
            ease(load * 6.0) * release,
        );
    }
}

/// Echo the Wraith's resolved drain gesture before the fall takes its arms.
/// Keep hips, knees, ankles and lift on the normal grounded curve: the
/// moving shroud still needs the leg pressures already transferred to it.
fn wraith_fall(p: &mut Pose, hands: HandAvailability, motion: DeathMotion, phase: f32) {
    let (brace, flourish) = motion.beats(phase);
    let (reach, draw) = match motion {
        DeathMotion::Collapse => (0.46 * envelope(phase, 0.0, 0.24, 0.38, 0.72), 0.0),
        DeathMotion::Stagger => (0.74 * brace, 0.16 * brace),
        DeathMotion::Dramatic => (0.34 * brace, 0.60 * brace),
    };
    if reach == 0.0 && draw == 0.0 && flourish == 0.0 {
        return;
    }
    rogue::drain_gesture(p, hands, reach, draw);
    p.r(J::Head, bow(0.28 * reach + 0.16 * draw - 0.22 * flourish));
    if flourish > 0.0 {
        p.r(
            J::ArmL,
            fwd(1.05 * flourish) * Quat::from_rotation_z(1.53 * flourish),
        );
        p.r(
            J::ArmR,
            fwd(0.49 * flourish) * Quat::from_rotation_z(-0.80 * flourish),
        );
        p.r(J::ForeL, fwd(0.88 * flourish));
        p.r(J::ForeR, fwd(0.40 * flourish));
    }
}

/// Let the heavier bipeds lose their knees before the shoulders come down.
/// The downhill leg provides the last bit of support; the other leg folds
/// more sharply. Rejoin the shared corpse pose before the body settles.
fn heavy_biped_collapse(p: &mut Pose, style: Style, phase: f32, side: f32) {
    let character = match style {
        Style::Yeti => 1.0,
        Style::Troll => 0.82,
        _ => return,
    };
    let fold = character * envelope(phase, 0.0, 0.35, 0.51, 0.89);
    if fold == 0.0 {
        return;
    }
    let (support, loose) = if side > 0.0 {
        (BIPED_LEGS[1], BIPED_LEGS[0])
    } else {
        (BIPED_LEGS[0], BIPED_LEGS[1])
    };
    for ((thigh, shin, foot), reach, bend) in [(support, 0.18, 0.36), (loose, 0.43, 0.92)] {
        p.r(thigh, fwd(reach * fold));
        p.r(shin, fwd(-bend * fold));
        p.r(foot, fwd((bend - reach) * 0.55 * fold));
    }
    p.o(J::Lift, Vec3::NEG_Y * (0.045 * fold));
    p.r(J::Torso, bow(0.20 * fold));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dramatic_grounded_actors_shift_weight_without_moving_their_support() {
        use crate::creatures::rogue_tests::spawn_one;

        for model in [
            CreatureModel::Emu,
            CreatureModel::Xeroc,
            CreatureModel::Quagga,
            CreatureModel::Griffin,
            CreatureModel::Jabberwock,
            CreatureModel::BlackUnicorn,
            CreatureModel::Dragon,
            CreatureModel::Centaur,
        ] {
            let (_, rig, _, _) = spawn_one(&Look::of(model, 42));
            let mut anim = Anim::new(42, Vec3::ZERO);
            for side_seed in [2.0, 8.0] {
                anim.seed = side_seed;
                anim.death_motion = DeathMotion::Dramatic;
                for phase in [0.13, 0.42, 0.54] {
                    anim.dead = Some(phase);
                    let p = pose(&rig, &mut anim, 0.0, 0.0, false, false);
                    let shift = p.off[J::Lift as usize] / rig.legs;
                    if phase < 0.2 {
                        assert!(shift.z < -0.13, "{model:?} must recoil");
                    } else {
                        assert!(
                            shift.x.abs() > 0.22 && shift.y < -0.2,
                            "{model:?} must stagger"
                        );
                        assert_eq!(shift.x > 0.0, side_seed > 5.0);
                    }
                    for leg in walk_legs(&rig, &anim).into_iter().flatten() {
                        let ankle = posed_ankle(&p, &rig, leg);
                        let target = leg.rest.with_y(leg.floor);
                        assert!(
                            ankle.distance(target) < 0.005,
                            "{model:?}/{phase} {:?}: {ankle:?} vs {target:?}",
                            leg.foot
                        );
                        let sole = sole_parent(&p, leg.body, leg.thigh, leg.shin)
                            * p.rot[leg.foot as usize];
                        assert!((sole * Vec3::Y).distance(Vec3::Y) < 0.001);
                    }
                }
                anim.dead = Some(1.0);
                let finished = pose(&rig, &mut anim, 0.0, 0.0, false, false);
                anim.death_motion = DeathMotion::Collapse;
                let control = pose(&rig, &mut anim, 0.0, 0.0, false, false);
                assert_eq!(finished.rot, control.rot);
                assert_eq!(finished.off, control.off);
            }
        }
    }

    #[test]
    fn flight_wait_is_in_seconds_for_every_death_motion() {
        for motion in [
            DeathMotion::Collapse,
            DeathMotion::Stagger,
            DeathMotion::Dramatic,
        ] {
            for corridor in [false, true] {
                let mut anim = Anim::new(7, Vec3::ZERO);
                assert!(anim.die(corridor, 0.5));
                let initial = anim.dead.unwrap();
                let ordinary = if corridor { -0.35 } else { 0.0 };
                let arrival = motion.advance(initial, 0.5);
                assert!((arrival - ordinary).abs() < 1e-6, "{motion:?}: {arrival}");
                let long_frame = motion.advance(initial, 1.0);
                let expected = motion.advance(ordinary, 0.5);
                assert!((long_frame - expected).abs() < 1e-6);
            }
        }
    }

    #[test]
    fn death_selection_weights_and_lengths_are_explicit() {
        use DeathMotion::*;
        let mut counts = [0; 3];
        for roll in 0..100 {
            counts[match DeathMotion::choose(roll) {
                Collapse => 0,
                Stagger => 1,
                Dramatic => 2,
            }] += 1;
        }
        assert_eq!(counts, [47, 48, 5]);
        assert!(Dramatic.duration() > Stagger.duration() * 2.0);
        assert!(Stagger.duration() > Collapse.duration());
        for motion in [Collapse, Stagger, Dramatic] {
            let before_facing = motion.advance(-0.35, 0.3);
            assert!(before_facing < 0.0);
            assert_eq!(motion.fall(before_facing), 0.0);
            let at = motion.advance(before_facing, 0.085 + motion.duration() * 0.5);
            assert!((at - 0.5).abs() < 1e-5);
            assert!(motion.advance(at, motion.duration() * 0.49) < 1.0);
            assert_eq!(motion.advance(at, motion.duration() * 0.51), 1.0);
            assert_eq!(motion.fall(1.0), 1.0);
            assert_eq!(motion.beats(1.0), (0.0, 0.0));
        }
        assert_eq!(Collapse.beats(0.42), (0.0, 0.0));
        assert_eq!(Stagger.beats(0.42), (0.0, 0.0));
        assert!(Dramatic.beats(0.42).1 > 0.9);
    }

    #[test]
    fn dramatic_ground_bird_braces_both_feet_before_the_shared_fall() {
        use crate::creatures::rogue_tests::spawn_one;

        for build in [0, 1, 2] {
            let look = Look::preview_adjusted(CreatureModel::Emu, 42, |v| v.build = build);
            let (_, rig, _, _) = spawn_one(&look);
            for seed in [2.0, 7.0] {
                let mut anim = Anim::new(42, Vec3::ZERO);
                anim.seed = seed;
                anim.preview_death(DeathMotion::Dramatic);
                for phase in [0.13, 0.40] {
                    anim.dead = Some(phase);
                    let performance = pose(&rig, &mut anim, 0.0, 0.0, false, false);
                    assert!(
                        performance.off[J::Lift as usize].y < -0.10,
                        "ground bird needs a visible recoil/falter: {build}/{seed}/{phase}"
                    );
                    let [Some(left), Some(right), ..] = walk_legs(&rig, &anim) else {
                        panic!("ground bird needs both support limbs");
                    };
                    for leg in [left, right] {
                        let actual = posed_ankle(&performance, &rig, leg);
                        let planted = leg.rest.with_y(leg.floor);
                        assert!(
                            actual.distance(planted) < 0.005,
                            "{build}/{seed}/{phase}: ankle must stay planted {actual:?} vs {planted:?}"
                        );
                        let sole = sole_parent(&performance, leg.body, leg.thigh, leg.shin)
                            * performance.rot[leg.foot as usize];
                        assert!((sole * Vec3::Y).distance(Vec3::Y) < 0.001);
                    }
                }
                // Sample the handoff to the shared fall at finer than a
                // normal 50Hz frame. Feet cease being planted, but should
                // not pop between the supported and falling poses.
                let feet: Vec<_> = walk_legs(&rig, &anim).into_iter().flatten().collect();
                let mut previous: Option<Vec<_>> = None;
                for step in 100..=128 {
                    anim.dead = Some(step as f32 / 200.0);
                    let performance = pose(&rig, &mut anim, 0.0, 0.0, false, false);
                    let samples: Vec<_> = feet
                        .iter()
                        .map(|leg| {
                            let sole = sole_parent(&performance, leg.body, leg.thigh, leg.shin)
                                * performance.rot[leg.foot as usize];
                            (posed_ankle(&performance, &rig, *leg), sole)
                        })
                        .collect();
                    if let Some(previous) = previous.as_ref() {
                        for ((point, sole), (old_point, old_sole)) in samples.iter().zip(previous) {
                            assert!(
                                point.distance(*old_point) < 0.06,
                                "ankle pop at phase {}",
                                step as f32 / 200.0
                            );
                            assert!(
                                sole.angle_between(*old_sole) < 0.25,
                                "sole flick at phase {}",
                                step as f32 / 200.0
                            );
                        }
                    }
                    previous = Some(samples);
                }
                anim.dead = Some(1.0);
                let settled = pose(&rig, &mut anim, 0.0, 0.0, false, false);
                let mut ordinary = Anim::new(42, Vec3::ZERO);
                ordinary.seed = seed;
                ordinary.preview_death(DeathMotion::Collapse);
                ordinary.dead = Some(1.0);
                let expected = pose(&rig, &mut ordinary, 0.0, 0.0, false, false);
                assert_eq!(settled.rot, expected.rot);
                assert_eq!(settled.off, expected.off);
            }
        }
    }

    #[test]
    fn heavy_bipeds_fold_the_loose_knee_without_losing_the_shared_corpse_pose() {
        use crate::creatures::rogue_tests::{points_under, spawn_one};

        for model in [
            CreatureModel::Yeti,
            CreatureModel::Troll,
            CreatureModel::Orc,
        ] {
            for build in 0..3 {
                let look = Look::with_choice(model, 42, Some(Variant { build, ..default() }));
                let (world, rig, _, meshes) = spawn_one(&look);
                let sole_points = BIPED_LEGS.map(|(_, _, foot)| {
                    let points = points_under(&world, &meshes, rig.joint(foot).unwrap());
                    assert!(!points.is_empty());
                    points
                });
                let lowest = |pose: &Pose| {
                    BIPED_LEGS
                        .into_iter()
                        .enumerate()
                        .map(|(leg, (thigh, knee, foot))| {
                            let frame = [J::Lift, J::Hips, thigh, knee, foot].into_iter().fold(
                                Affine3A::IDENTITY,
                                |frame, joint| {
                                    let i = joint as usize;
                                    let at = pose.off[i]
                                        + if joint == J::Lift {
                                            Vec3::ZERO
                                        } else {
                                            rig.rest[i]
                                        };
                                    frame * Affine3A::from_rotation_translation(pose.rot[i], at)
                                },
                            );
                            sole_points[leg]
                                .iter()
                                .map(|&point| frame.transform_point3(point).y)
                                .fold(f32::INFINITY, f32::min)
                        })
                        .fold(f32::INFINITY, f32::min)
                };
                for seed in [2.0, 7.0] {
                    for phase in [0.0, 0.20, 0.35, 0.48, 0.62, 0.76, 0.9, 1.0] {
                        let mut anim = Anim::new(42, Vec3::ZERO);
                        anim.seed = seed;
                        anim.preview_death(DeathMotion::Collapse);
                        anim.dead = Some(phase);
                        let mut ordinary = Pose::new();
                        biped_pose(
                            &mut ordinary,
                            &rig,
                            0.0,
                            0.0,
                            0.0,
                            None,
                            anim.carriage,
                            anim.hands(&rig),
                        );
                        death_pose(&mut ordinary, &rig, ease(phase), seed);
                        let shaped = pose(&rig, &mut anim, 0.0, 0.0, false, false);
                        if model == CreatureModel::Orc || phase == 0.0 || phase >= 0.9 {
                            assert_eq!(ordinary.off, shaped.off);
                            assert_eq!(ordinary.rot, shaped.rot);
                            continue;
                        }
                        let (base, actual) = (lowest(&ordinary), lowest(&shaped));
                        assert!(
                            actual >= base.min(0.0) - 0.04,
                            "{model:?} build {build} seed {seed} at {phase}: sole sinks from {base} to {actual}"
                        );
                        if phase == 0.48 {
                            let [left, right] = [J::ShinL, J::ShinR].map(|joint| {
                                shaped.rot[joint as usize]
                                    .angle_between(ordinary.rot[joint as usize])
                            });
                            let (support, loose) = if seed > 5.0 {
                                (right, left)
                            } else {
                                (left, right)
                            };
                            assert!(
                                loose > support + 0.35,
                                "{model:?} did not fold the loose knee first"
                            );
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn trailing_ghosts_keep_their_hover_on_entry_and_fall_in_three_distinct_beats() {
        use crate::creatures::rogue_tests::spawn_one;
        use DeathMotion::*;

        for model in [CreatureModel::Ghost, CreatureModel::SolidGhost] {
            for woman in [false, true] {
                let look = Look::with_choice(model, 42, Some(Variant { woman, ..default() }));
                let (_, rig, _, _) = spawn_one(&look);
                let lift = J::Lift as usize;
                let mut anim = Anim::new(42, Vec3::ZERO);
                anim.quiet = true;
                anim.time = 1.15;
                anim.speed = 0.38;
                anim.ghost_bank = 0.60;
                let live = pose(&rig, &mut anim, 0.0, 0.0, false, false);
                let corpse = pose(&rig, &mut Anim::corpse(42), 0.0, 0.0, false, false);
                let mut peaks = [Vec3::ZERO; 3];

                for (i, (motion, beat)) in [(Collapse, 0.30), (Stagger, 0.17), (Dramatic, 0.39)]
                    .into_iter()
                    .enumerate()
                {
                    anim.preview_death(motion);
                    let entry = pose(&rig, &mut anim, 0.0, 0.0, false, false);
                    assert!(
                        (entry.off[lift].y - live.off[lift].y).abs() < 0.005,
                        "{model:?}/{woman}/{motion:?}: a glide must not drop at the cue"
                    );
                    assert!(
                        entry.rot[J::Torso as usize].angle_between(live.rot[J::Torso as usize])
                            < 0.01,
                        "{model:?}/{woman}/{motion:?}: the current bank must continue into the fall"
                    );
                    assert!(
                        entry.rot[J::ArmL as usize].angle_between(live.rot[J::ArmL as usize])
                            < 0.10,
                        "{model:?}/{woman}/{motion:?}: the trailing arm must not snap to rest"
                    );
                    anim.dead = Some(beat);
                    let mid = pose(&rig, &mut anim, 0.0, 0.0, false, false);
                    peaks[i] = mid.off[lift];
                    anim.dead = Some(1.0);
                    let settled = pose(&rig, &mut anim, 0.0, 0.0, false, false);
                    assert_eq!(settled.off, corpse.off, "{model:?}/{woman}/{motion:?}");
                    assert_eq!(settled.rot, corpse.rot, "{model:?}/{woman}/{motion:?}");
                    anim.dead = None;
                }

                anim.action = Some((Move::Strike, 0.43));
                let action = pose(&rig, &mut anim, 0.0, 0.0, false, false);
                anim.preview_death(Stagger);
                let interrupted = pose(&rig, &mut anim, 0.0, 0.0, false, false);
                for joint in [J::Torso, J::ArmL, J::ArmR, J::ForeR] {
                    let i = joint as usize;
                    assert!(
                        interrupted.rot[i].angle_between(action.rot[i]) < 0.01,
                        "{model:?}/{woman}/{joint:?}: an in-flight gesture must release smoothly"
                    );
                }
                assert!(anim.action.is_none());

                assert!(peaks[0].z < -0.07, "collapse gives ground");
                assert!(peaks[1].x.abs() > 0.13, "stagger veers to the side");
                assert!(peaks[2].y > 0.35, "dramatic death rises before falling");
            }
        }
    }

    #[test]
    fn phantom_drifts_before_settling_without_changing_other_bipeds() {
        use crate::creatures::rogue_tests::spawn_one;

        for model in [CreatureModel::Phantom, CreatureModel::Wraith] {
            let (_, rig, _, _) = spawn_one(&Look::of(model, 42));
            let lift = J::Lift as usize;
            for seed in [2.0, 7.0] {
                for (motion, midway) in [
                    (DeathMotion::Collapse, 0.52),
                    (DeathMotion::Stagger, 0.64),
                    (DeathMotion::Dramatic, 0.78),
                ] {
                    let mut anim = Anim::new(42, Vec3::ZERO);
                    anim.seed = seed;
                    anim.preview_death(motion);

                    for phase in [-0.2, 0.0, midway, 1.0] {
                        anim.dead = Some(phase);
                        let mut ordinary = Pose::new();
                        biped_pose(
                            &mut ordinary,
                            &rig,
                            0.0,
                            0.0,
                            0.0,
                            None,
                            anim.carriage,
                            anim.hands(&rig),
                        );
                        death_pose(&mut ordinary, &rig, ease(motion.fall(phase)), seed);
                        let actual = pose(&rig, &mut anim, 0.0, 0.0, false, false);
                        if phase == midway && model == CreatureModel::Phantom {
                            assert!(
                                actual.off[lift].y > ordinary.off[lift].y + 0.12,
                                "{motion:?}/{seed}: Phantom needs to drift visibly above the ordinary fall"
                            );
                            assert!(
                                actual.rot[lift].angle_between(Quat::IDENTITY)
                                    < ordinary.rot[lift].angle_between(Quat::IDENTITY) - 0.25,
                                "{motion:?}/{seed}: Phantom should not tip as suddenly as a biped"
                            );
                        } else {
                            assert_eq!(actual.off[lift], ordinary.off[lift]);
                            assert_eq!(actual.rot[lift], ordinary.rot[lift]);
                            if phase == 1.0 {
                                assert_eq!(actual.off, ordinary.off);
                                assert_eq!(actual.rot, ordinary.rot);
                            }
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn phantom_revival_uses_ordinary_recovery_curve() {
        use crate::creatures::rogue_tests::spawn_one;

        let (_, rig, _, _) = spawn_one(&Look::of(CreatureModel::Phantom, 42));
        let mut anim = Anim::corpse(42);
        anim.dead = None;
        anim.quiet = true;
        let breath = (anim.time * 1.8 + anim.seed).sin();

        for remaining in [1.0, 0.85, 0.5, 0.15] {
            anim.fallen = remaining;
            let mut expected = Pose::new();
            biped_pose(
                &mut expected,
                &rig,
                0.0,
                0.0,
                breath,
                None,
                anim.carriage,
                anim.hands(&rig),
            );
            death_pose(&mut expected, &rig, ease(remaining), anim.seed);
            let actual = pose(&rig, &mut anim, 0.0, 0.0, false, false);
            assert_eq!(actual.off, expected.off, "ordinary recovery at {remaining}");
            assert_eq!(actual.rot, expected.rot, "ordinary recovery at {remaining}");
        }
    }

    #[test]
    fn wraith_death_reaches_with_the_free_hand_without_reposing_the_shroud() {
        use crate::creatures::rogue_tests::spawn_one;

        for woman in [false, true] {
            let look = Look::with_choice(
                CreatureModel::Wraith,
                42,
                Some(Variant {
                    build: 1,
                    woman,
                    ..default()
                }),
            );
            let (_, rig, _, _) = spawn_one(&look);
            for seed in [2.0, 7.0] {
                for (motion, phase) in [
                    (DeathMotion::Collapse, 0.34),
                    (DeathMotion::Stagger, 0.16),
                    (DeathMotion::Dramatic, 0.42),
                ] {
                    let mut anim = Anim::new(42, Vec3::ZERO);
                    anim.seed = seed;
                    anim.preview_death(motion);
                    for phase in [-0.2, phase, 1.0] {
                        anim.dead = Some(phase);
                        let mut ordinary = Pose::new();
                        biped_pose(
                            &mut ordinary,
                            &rig,
                            0.0,
                            0.0,
                            0.0,
                            None,
                            anim.carriage,
                            anim.hands(&rig),
                        );
                        death_pose(&mut ordinary, &rig, ease(motion.fall(phase)), seed);
                        let actual = pose(&rig, &mut anim, 0.0, 0.0, false, false);
                        for joint in [
                            J::Lift,
                            J::Hips,
                            J::LegL,
                            J::LegR,
                            J::ShinL,
                            J::ShinR,
                            J::FootL,
                            J::FootR,
                        ] {
                            let i = joint as usize;
                            assert_eq!(actual.off[i], ordinary.off[i], "{motion:?}/{joint:?}");
                            assert_eq!(actual.rot[i], ordinary.rot[i], "{motion:?}/{joint:?}");
                        }
                        if phase <= 0.0 || phase == 1.0 {
                            assert_eq!(actual.off, ordinary.off);
                            assert_eq!(actual.rot, ordinary.rot);
                            continue;
                        }
                        let changes = |joint: J| {
                            let i = joint as usize;
                            actual.rot[i].angle_between(ordinary.rot[i])
                        };
                        assert!(
                            changes(J::ArmL) > 0.4,
                            "{motion:?}/{seed}: Wraith should reach or flare with its free arm"
                        );
                        if motion != DeathMotion::Dramatic {
                            assert!(
                                changes(J::ArmL) > changes(J::ArmR) + 0.18,
                                "{motion:?}/{seed}: free arm must lead the fall"
                            );
                        } else {
                            assert!(changes(J::ArmR) > 0.6, "dramatic fall opens both arms");
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn duplicate_live_death_cue_does_not_reroll_or_restart() {
        let mut anim = Anim::new(21, Vec3::ZERO);
        anim.act(Move::Strike);
        assert!(anim.die(true, 0.0));
        assert_eq!(anim.dead, Some(-0.35));
        assert!(anim.action.is_none());
        let chosen = anim.death_motion;
        anim.dead = Some(0.55);
        assert!(!anim.die(true, 0.0));
        assert_eq!(anim.death_motion, chosen);
        assert_eq!(anim.dead, Some(0.55));
        anim.preview_death(DeathMotion::Dramatic);
        assert!(
            anim.death_linger()
                >= 0.35 * DeathMotion::Collapse.duration() + DeathMotion::Dramatic.duration()
        );
        let corpse = Anim::corpse(21);
        assert_eq!(corpse.death_fall(), 1.0);
        assert_eq!(corpse.death_linger(), 2.0);
    }
}
