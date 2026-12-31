//! Standing balance and defensive reactions. Keep support separate from the
//! upper body so the same flinch works during a stride or a weapon swing.
use super::*;

fn roll(angle: f32) -> Quat {
    Quat::from_rotation_z(angle)
}

fn turn(angle: f32) -> Quat {
    Quat::from_rotation_y(angle)
}

pub(super) const ENTRY_SECONDS: f32 = 0.24;

pub(super) fn relaxed(style: Style) -> bool {
    matches!(
        style,
        Style::Hero
            | Style::Sentinel
            | Style::Scout
            | Style::Caster
            | Style::Common
            | Style::Orc
            | Style::Nymph
            | Style::Vampire
    )
}

/// Counter the raised hip with an angled shoulder line and a lifted chin.
/// Stay above the pelvis so planted feet and the Drider platform keep their
/// solved frames. Held props retain the neutral shoulder frame for aiming;
/// adult warriors can still lift their gaze without moving either grip.
pub(super) fn poise(p: &mut Pose, rig: &Rig, a: &Anim, weight: f32) {
    use CreatureModel::*;
    // Specific adult character profiles retain their own weight and cadence.
    // A heavy Troll uses a slower, smaller shoulder shift than a nimble scout.
    let (turn, tilt, chin, pace) = match rig.model {
        Orc => (0.098, 0.058, 0.067, 0.79),
        Troll => (0.070, 0.042, 0.095, 0.50),
        Giant => (0.106, 0.067, 0.075, 0.64),
        DarkElf => (0.182, 0.074, 0.045, 0.94),
        DarkAngel => (0.108, 0.048, 0.110, 0.73),
        HornedReaper => (0.129, 0.066, 0.084, 0.78),
        Fairy => (0.157, 0.091, 0.048, 1.29),
        Drider => (0.176, 0.069, 0.072, 0.82),
        _ => return,
    };
    if !rig.humanoid.is_some_and(|body| body.woman) {
        return;
    }
    let free = a.both_grips_free(rig);
    // Preserve the airborne Fairy's existing full-body poise rule.
    if !free && rig.model == Fairy {
        return;
    }
    // Match the side change in the shared hip gesture. Shoulders lead the
    // change of focus, then the head settles back toward the viewer.
    let time = a.time + a.seed * 3.7;
    let shift = (time * 0.07 + a.seed).sin();
    let side = 2. * ease((shift + 0.4) / 0.8) - 1.;
    let beat = time * pace;
    let yaw = turn * side * weight;
    let roll = tilt * side * weight;
    let (head_yaw, head_roll) = if free {
        p.r(
            J::Torso,
            Quat::from_rotation_y(yaw * (1. + 0.18 * beat.sin()))
                * Quat::from_rotation_z(-roll)
                * bow(-0.023 * weight),
        );
        // Counter-turn against the moving shoulder line.
        (-yaw * (0.88 + 0.18 * (beat - 0.35).sin()), 0.52 * roll)
    } else {
        // With the torso stationary there is no counter-turn to cancel.
        // Keep the glance small and focused along the actor's heading.
        (0.22 * yaw * (beat - 0.35).sin(), 0.26 * roll)
    };
    p.r(
        J::Head,
        Quat::from_rotation_y(head_yaw)
            * Quat::from_rotation_z(head_roll)
            * bow(-(chin + 0.018 * (beat - 0.45).cos()) * weight),
    );
}

/// A slow transfer between the legs, with smaller movement between breaths.
/// Keep the grip loose and let the elbows lag behind the rib cage.
fn settle(p: &mut Pose, a: &Anim, weight: f32) {
    let phase = a.time * 1.8 + a.seed;
    let breath = phase.sin();
    let follow = (phase - 0.68).sin();
    let shift = (a.time * 0.91 + a.seed * 2.3).sin();
    let load = 0.76 * shift + 0.24 * (a.time * 0.46 + a.seed).cos();
    let shoulder = (0.085 * load + 0.042 * follow) * weight;
    p.o(
        J::Lift,
        Vec3::new(0.052 * load, -0.018 + 0.004 * breath, 0.009 * follow) * weight,
    );
    p.r(J::Hips, turn(-0.085 * load * weight));
    p.r(
        J::Torso,
        turn(0.14 * load * weight) * roll(-0.047 * load * weight) * bow(-0.047 * breath * weight),
    );
    p.r(
        J::Head,
        turn(-0.035 * load * weight) * bow(0.032 * follow * weight),
    );
    p.r(J::ArmL, fwd(-shoulder) * roll(0.055 * weight));
    p.r(J::ArmR, fwd(shoulder) * roll(-0.035 * weight));
    p.r(J::ForeL, fwd((0.085 + 0.065 * follow) * weight));
    p.r(J::ForeR, fwd((0.12 + 0.065 * breath) * weight));
}

#[derive(Default)]
pub(super) struct Reaction {
    impact: f32,
    follow: f32,
    brace: f32,
    catch: f32,
    slip: f32,
    guard: f32,
    step: f32,
    pickup: f32,
}

impl Reaction {
    pub(super) fn sample(a: &Anim) -> Self {
        let mut r = Self::default();
        for t in [a.hurt, a.previous_hurt]
            .into_iter()
            .flatten()
            .filter(|t| *t >= 0.)
        {
            r.impact = r.impact.max(envelope(t, 0., 0.078, 0.078, 0.285));
            r.follow = r.follow.max(envelope(t, 0.025, 0.125, 0.125, 0.335));
            // Let the chest lead. Flex the elbow after the shoulder starts
            // moving, and keep the guard up into the recovery.
            r.brace = r.brace.max(envelope(t, 0.055, 0.175, 0.19, 0.4));
            r.catch = r.catch.max(envelope(t, 0.13, 0.255, 0.255, 0.4));
        }
        for t in [a.dodge, a.previous_dodge]
            .into_iter()
            .flatten()
            .filter(|t| *t >= 0.)
        {
            r.slip = r.slip.max(envelope(t, 0., 0.17, 0.21, 0.45));
            r.guard = r.guard.max(envelope(t, 0.03, 0.21, 0.23, 0.45));
            let (step, pickup) = contact_step(t, 0.018, 0.157, 0.269, 0.435);
            if step > r.step {
                r.step = step;
                r.pickup = pickup;
            }
        }
        r
    }

    // Pitch, turn and roll are shared between the pelvis and chest.
    fn bend(&self, side: f32) -> Vec3 {
        Vec3::new(
            -0.33 * self.impact + 0.12 * self.catch + 0.20 * self.slip,
            side * (0.22 * self.impact - 0.09 * self.catch - 0.39 * self.slip),
            -side * (0.31 * self.slip + 0.075 * self.impact),
        )
    }

    // Give a hand already holding a prop time to release its idle gesture.
    pub(super) fn gesture_release(&self) -> f32 {
        // A second hit can overlap the first recovery. Never reverse the
        // idle pose by subtracting two simultaneous releases.
        (0.68 * self.brace).max(0.55 * self.guard)
    }

    pub(super) fn strength(&self) -> f32 {
        1. - (1. - self.impact)
            * (1. - self.follow)
            * (1. - self.catch)
            * (1. - self.slip)
            * (1. - self.guard)
    }

    /// Lower the barrel as the animal pulls back or ducks sideways.
    /// Return the contact weight for the existing gait solver so a stride
    /// or lunge can take over without a second pass over the legs.
    pub(super) fn brace_beast(&self, p: &mut Pose, rig: &Rig, a: &Anim, resting: f32) -> f32 {
        if resting == 0. || a.quiet || rig.plan != Plan::Quadruped {
            return 0.;
        }
        let load = self.strength();
        if load == 0. {
            return 0.;
        }
        let side = if a.seed > 5. { 1. } else { -1. };
        let shift = Vec3::new(
            side * (0.22 * self.slip + 0.025 * self.follow),
            -0.105 * self.impact - 0.045 * self.follow - 0.13 * self.slip,
            -0.15 * self.impact + 0.045 * self.catch - 0.04 * self.guard,
        );
        p.o(J::Lift, shift * (rig.legs * resting));
        p.r(
            J::Body,
            roll(-side * 0.09 * self.slip * resting)
                * bow((-0.044 * self.impact + 0.036 * self.catch) * resting),
        );
        // Seat the feet before the barrel travels appreciably. Blending
        // at the same rate lets each hoof follow half the shift halfway in.
        resting * ease(3. * load)
    }

    /// A hit drives the chest back, then the head and forearms catch up.
    /// A dodge turns one shoulder away while the opposite arm comes up.
    pub(super) fn apply(&self, p: &mut Pose, rig: &Rig, a: &Anim, standing: f32) {
        let side = if a.seed > 5.0 { 1.0 } else { -1.0 };
        let grounded =
            rig.plan == Plan::Biped && !rig.style.trailing_ghost() && !a.quiet && standing > 0.;
        if grounded {
            self.standing(p, rig, a, standing, side);
        }
        if self.strength() == 0. {
            return;
        }
        let live = 1. - a.death_fall();
        let hit = self.impact * live;
        let lag = self.follow * live;
        let catch = self.catch * live;
        let slip = self.slip * live;
        let guard = self.guard * live;
        let [lean, twist, tilt] = (self.bend(side) * live).to_array();
        if matches!(rig.plan, Plan::Biped | Plan::Centaur) && !rig.style.trailing_ghost() {
            // The pelvis has already taken part of the bend while standing.
            let chest = if grounded { 1. - 0.56 * standing } else { 1. };
            p.r(
                J::Torso,
                turn(twist * chest) * roll(tilt * chest) * bow(lean * chest),
            );
            p.r(
                J::Head,
                turn(-0.65 * twist)
                    * roll(-0.13 * side * guard)
                    * bow(-0.24 * lag + 0.13 * catch - 0.14 * guard),
            );
            for (arm, fore, sign) in [(J::ArmL, J::ForeL, 1.), (J::ArmR, J::ForeR, -1.)] {
                let leading = sign * side;
                p.r(
                    arm,
                    fwd(0.27 * lag + (0.12 - 0.43 * leading) * slip)
                        * roll(sign * (0.24 * lag + 0.19 * guard)),
                );
                p.r(
                    fore,
                    fwd(0.46 * self.brace * live + (0.53 - 0.23 * leading) * guard),
                );
            }
        } else if rig.plan == Plan::Rooted {
            p.r(J::Torso, turn(twist) * roll(tilt) * bow(lean));
            p.r(J::Head, bow(-0.25 * lag + 0.12 * catch));
        } else if matches!(rig.plan, Plan::Bird | Plan::Quadruped) && !rig.style.flies() {
            p.r(J::Neck, turn(twist) * roll(tilt) * bow(lean));
            p.r(
                J::Head,
                bow(-0.28 * lag + 0.14 * catch) * turn(-0.45 * twist),
            );
            p.r(J::Tail, turn(side * (0.4 * guard - 0.21 * lag)));
        } else {
            p.o(
                J::Lift,
                Vec3::new(side * 0.28 * slip, 0., -0.08 * hit - 0.05 * slip),
            );
            p.r(J::Lift, bow(-0.28 * hit) * roll(-side * 0.25 * slip));
            p.r(J::Head, bow(-0.30 * lag));
            p.r(J::Neck, bow(-0.24 * hit));
        }
    }

    fn standing(&self, p: &mut Pose, rig: &Rig, a: &Anim, weight: f32, side: f32) {
        let relaxed = relaxed(rig.style);
        let reaction = self.strength();
        let support = if relaxed { weight } else { weight * reaction };
        if support == 0. {
            return;
        }
        // The generated pose starts upright with straight knees. Bring the
        // bend in continuously, even for a jump cued on the first tick.
        let entry = if relaxed {
            ease(a.time / ENTRY_SECONDS)
        } else {
            1.
        };
        let load = entry * entry;
        if relaxed {
            settle(p, a, weight * load);
            if entry < 1. {
                let hips = &mut p.rot[J::Hips as usize];
                *hips = Quat::IDENTITY.slerp(*hips, load);
            }
        }
        if reaction > 0. {
            // The reaction solves a supported crouch or side step even
            // without locomotion. Let fitted garments follow those legs;
            // an ordinary relaxed stance alone does not claim this support.
            p.posed_leg_support = true;
            let [pitch, yaw, tilt] = (self.bend(side) * (0.56 * weight)).to_array();
            p.r(J::Hips, turn(yaw) * roll(tilt) * bow(pitch));
        }
        let mut contacts = biped_rest_contacts(rig);
        let lead = usize::from(side < 0.);
        let stride = if rig.robe.is_some() { 0.14 } else { 0.25 };
        contacts[lead] += Vec3::new(
            side * stride * self.step,
            0.066 * self.pickup,
            -0.045 * self.step,
        );
        let sink = 0.036 * self.follow + 0.015 * self.catch + 0.073 * self.slip;
        p.o(
            J::Lift,
            Vec3::new(
                side * stride * 0.77 * self.slip,
                -sink,
                -0.052 * self.impact - 0.032 * self.slip,
            ) * weight,
        );
        fit_biped_support(p, rig, &contacts, support * support * load.max(reaction));
        solve_legs(p, rig, &contacts, support, 0.001 * load);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::creatures::rogue_tests::spawn_one;

    #[test]
    fn beasts_load_their_support_limbs_without_planting_grasping_claws() {
        for model in [
            CreatureModel::Quagga,
            CreatureModel::BlackUnicorn,
            CreatureModel::Griffin,
            CreatureModel::Dragon,
            CreatureModel::Aquator,
            CreatureModel::Xeroc,
            CreatureModel::Jabberwock,
        ] {
            let (_, rig, _, _) = spawn_one(&Look::of(model, 42));
            for seed in [2., 8.] {
                let mut a = Anim::new(42, Vec3::ZERO);
                a.seed = seed;
                a.time = 1.;
                let feet = walk_legs(&rig, &a);
                for dodge in [false, true] {
                    a.hurt = (!dodge).then_some(0.078);
                    a.dodge = dodge.then_some(0.2);
                    let p = pose(&rig, &mut a, 0., 0., true, false);
                    let shift = p.off[J::Lift as usize] / rig.legs;
                    assert!(shift.y < -0.09);
                    if dodge {
                        assert!(shift.x.abs() > 0.19);
                        assert_eq!(shift.x > 0., seed > 5.);
                    } else {
                        assert!(shift.z < -0.12);
                    }
                    for leg in feet.into_iter().flatten() {
                        let ankle = posed_ankle(&p, &rig, leg);
                        let target = leg.rest.with_y(leg.floor);
                        assert!(
                            ankle.distance(target) < 0.005,
                            "{model:?} {:?} {ankle:?} {target:?}",
                            leg.foot
                        );
                        let sole = sole_parent(&p, leg.body, leg.thigh, leg.shin)
                            * p.rot[leg.foot as usize];
                        assert!((sole * Vec3::Y).distance(Vec3::Y) < 0.001);
                    }
                    if model == CreatureModel::Jabberwock {
                        assert!(feet[0].is_none() && feet[1].is_none());
                        assert_eq!(p.rot[J::HoofFL as usize], Quat::IDENTITY);
                    }
                }
            }
        }
    }

    #[test]
    fn standing_reactions_keep_the_support_sole_flat_across_frame_rates() {
        for model in [
            CreatureModel::Human,
            CreatureModel::Sentinel,
            CreatureModel::Scout,
        ] {
            let (_, rig, _, _) = spawn_one(&Look::of(model, 18));
            for hz in [30, 60, 120] {
                for seed in [2., 8.] {
                    let mut a = Anim::new(18, Vec3::ZERO);
                    a.seed = seed;
                    let feet = walk_legs(&rig, &a);
                    let fixed = usize::from(seed > 5.);
                    let rest = biped_rest_contacts(&rig);
                    let mut lifted = false;
                    let mut landed = false;
                    for frame in 0..=hz {
                        let now = frame as f32 / hz as f32;
                        a.time = now;
                        a.hurt = (now < 0.4).then_some(now);
                        a.dodge = (0.5..0.95).contains(&now).then_some(now - 0.5);
                        let p = pose(&rig, &mut a, 0., 1. / hz as f32, true, false);
                        for i in 0..2 {
                            let leg = feet[i].unwrap();
                            let ankle = posed_ankle(&p, &rig, leg);
                            let sole = sole_parent(&p, leg.body, leg.thigh, leg.shin)
                                * p.rot[leg.foot as usize];
                            assert!((sole * Vec3::Y).distance(Vec3::Y) < 0.001);
                            if i == fixed || !(0.5..0.95).contains(&now) {
                                assert!(
                                    ankle.distance(rest[i]) < 0.002,
                                    "{model:?} {hz} {now} {ankle:?}"
                                );
                            } else {
                                lifted |= ankle.y > rest[i].y + 0.035;
                                landed |= ankle.distance(rest[i]) > 0.17
                                    && (ankle.y - rest[i].y).abs() < 0.002;
                            }
                        }
                    }
                    assert!(lifted && landed);
                }
            }
        }
    }

    #[test]
    fn repeated_hits_keep_the_brace_behind_the_shoulder_and_idle_weight_positive() {
        let mut a = Anim::new(18, Vec3::ZERO);
        a.hurt = Some(0.05);
        let onset = Reaction::sample(&a);
        assert!(onset.impact > onset.follow && onset.follow > 0.);
        assert_eq!(onset.brace, 0.);
        for hz in [30, 60, 120] {
            for tick in 0..hz {
                let time = tick as f32 / hz as f32;
                a.previous_hurt = Some(time);
                a.hurt = Some(time - 0.13);
                let r = Reaction::sample(&a);
                assert!((0.0..=1.0).contains(&r.gesture_release()));
                if (0.17..0.19).contains(&time) {
                    assert!(r.brace > 0.98 && r.brace > r.follow);
                }
                if time >= 0.54 {
                    assert_eq!(r.gesture_release(), 0.);
                }
            }
        }
    }

    #[test]
    fn overlapping_reactions_preserve_the_pose_and_free_an_airborne_jump() {
        let (_, rig, _, _) = spawn_one(&Look::of(CreatureModel::Human, 18));
        let mut a = Anim::new(18, Vec3::ZERO);
        let sample = |anim: &mut Anim| pose(&rig, anim, 0., 0., false, false);
        let rest = sample(&mut a);
        a.hit(0.25);
        a.miss(0.4);
        let waiting = sample(&mut a);
        assert_eq!(rest.off, waiting.off);
        assert_eq!(rest.rot, waiting.rot);
        a.hurt = Some(0.08);
        a.dodge = Some(0.19);
        let struck = sample(&mut a);
        a.hit(0.);
        a.miss(0.05);
        let repeated = sample(&mut a);
        assert_eq!(struck.off, repeated.off);
        assert_eq!(struck.rot, repeated.rot);
        a.action = Some((Move::Jump, 0.5));
        let jumping = sample(&mut a);
        a.previous_hurt = None;
        a.previous_dodge = None;
        let plain = sample(&mut a);
        assert_eq!(jumping.off, plain.off);
        for j in [J::Lift, J::LegL, J::LegR, J::FootL, J::FootR] {
            assert_eq!(jumping.rot[j as usize], plain.rot[j as usize]);
        }
        assert_ne!(jumping.rot[J::Torso as usize], plain.rot[J::Torso as usize]);
    }

    #[test]
    fn shared_poise_preserves_occupied_grips_and_planted_body() {
        use CreatureModel::*;
        for model in [
            Giant,
            DarkAngel,
            HornedReaper,
            Fairy,
            DarkElf,
            Drider,
            Orc,
            Troll,
        ] {
            let l = Look::preview_adjusted(model, 7, |v| v.woman = true);
            let (_, rig, _, _) = crate::creatures::rogue_tests::spawn_one(&l);
            let sample = |time, occupied, weight| {
                let mut a = Anim::new(2, Vec3::ZERO);
                a.seed = 1.;
                a.time = time;
                a.held_props = occupied;
                let mut p = Pose::new();
                poise(&mut p, &rig, &a, weight);
                p
            };
            let first = sample(0., [false; 2], 1.);
            let later = sample(1., [false; 2], 1.);
            for (i, &q) in first.rot.iter().enumerate() {
                assert_eq!(first.off[i], Vec3::ZERO);
                if i == J::Torso as usize || i == J::Head as usize {
                    assert_ne!(q, later.rot[i], "{model:?}");
                    assert!(q.is_normalized());
                } else {
                    assert_eq!(q, Quat::IDENTITY);
                }
            }
            for held in [[false; 2], [false, true], [true, false], [true; 2]] {
                assert_eq!(sample(0., held, 0.).rot, Pose::new().rot);
                if held == [false; 2] {
                    continue;
                }
                for time in [0., 1., 3., 8.] {
                    for weight in [0.25, 0.5, 1.] {
                        let held_pose = sample(time, held, weight);
                        for (i, &q) in held_pose.rot.iter().enumerate() {
                            assert_eq!(held_pose.off[i], Vec3::ZERO);
                            if i == J::Head as usize && model != Fairy {
                                assert_ne!(q, Quat::IDENTITY, "{model:?}");
                                assert!(q.is_normalized());
                                assert!(q.angle_between(Quat::IDENTITY) < 0.16 * weight + 0.001);
                                assert!((q * Vec3::Z).y > 0.0);
                            } else {
                                assert_eq!(q, Quat::IDENTITY, "{model:?}");
                            }
                        }
                    }
                }
            }

            let male = Look::preview_adjusted(model, 7, |v| v.woman = false);
            let (_, male_rig, _, _) = crate::creatures::rogue_tests::spawn_one(&male);
            for held in [[false; 2], [false, true], [true, false], [true; 2]] {
                let mut a = Anim::new(2, Vec3::ZERO);
                a.held_props = held;
                let mut p = Pose::new();
                poise(&mut p, &male_rig, &a, 1.);
                assert_eq!(p.rot, Pose::new().rot, "{model:?}");
                assert_eq!(p.off, Pose::new().off, "{model:?}");
            }
        }
    }

    #[test]
    fn unprofiled_figures_keep_their_native_stance() {
        for model in [
            CreatureModel::Goblin,
            CreatureModel::Imp,
            CreatureModel::Leprechaun,
            CreatureModel::BileDemon,
            CreatureModel::Guardian,
        ] {
            let look = Look::preview_adjusted(model, 7, |v| v.woman = true);
            let (_, rig, _, _) = spawn_one(&look);
            let mut a = Anim::new(2, Vec3::ZERO);
            a.time = 3.;
            let mut p = Pose::new();
            poise(&mut p, &rig, &a, 1.);
            assert_eq!(p.rot, Pose::new().rot, "{model:?}");
            assert_eq!(p.off, Pose::new().off, "{model:?}");
        }
    }
}
