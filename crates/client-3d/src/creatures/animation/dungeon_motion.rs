use super::*;
mod gait;
mod swarm;
mod swarm_gait;
mod warriors;
mod wild;
mod wild_gait;

#[derive(Clone, Copy)]
struct Beats {
    time: f32,
    idle: f32,
    wind: f32,
    hit: f32,
    recover: f32,
    dying: f32,
    fall: f32,
}

fn carry_weapon(p: &mut Pose, rig: &Rig, a: &Anim, travel: f32) {
    use CreatureModel::*;
    let m = rig.model;
    // Carry the pole upright and the greatsword point down, easing back
    // into the authored attack. The grip itself stays locked to the palm.
    if matches!(m, HornedReaper | DarkAngel) && a.dead.is_none() {
        let weight = a
            .action
            .map_or(1., |(_, t)| 1. - envelope(t, 0., 0.21, 0.79, 1.))
            * (1. - 0.28 * travel);
        for (side, arm, fore, hand, sign) in [
            (GripSide::Right, J::ArmR, J::ForeR, J::HandR, 1.),
            (GripSide::Left, J::ArmL, J::ForeL, J::HandL, -1.),
        ] {
            if !a.signature_grips[side.index()] {
                continue;
            }
            let pole = m == HornedReaper;
            let targets = [
                (
                    arm,
                    Quat::from_rotation_z(-sign * if pole { 0.48 } else { 0.28 }) * fwd(0.09),
                ),
                (fore, fwd(if pole { 1.32 } else { 0.37 })),
                (
                    hand,
                    if pole {
                        Quat::from_rotation_y(-sign * 0.52)
                            * fwd(0.16)
                            * Quat::from_rotation_z(1.45)
                    } else {
                        Quat::from_rotation_z(sign * 0.24) * bow(1.58) * Quat::from_rotation_z(1.38)
                    },
                ),
            ];
            for (joint, q) in targets {
                let r = &mut p.rot[joint as usize];
                *r = r.slerp(q, weight);
            }
        }
    }
}

/// Counter the raised hip with an angled shoulder line and a lifted chin.
/// Stay above the pelvis so planted feet and the Drider platform keep their
/// solved frames. Held props retain the neutral shoulder frame for aiming;
/// adult warriors can still lift their gaze without moving either grip.
pub(super) fn poise(p: &mut Pose, rig: &Rig, a: &Anim, weight: f32) {
    use CreatureModel::*;
    let (turn, tilt, chin, pace) = match rig.model {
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

/// Secondary joints follow the same time, distance and fall clocks as the
/// primary rig. Hold the final pose when the death clock settles.
pub(super) fn dungeon_motion(p: &mut Pose, rig: &Rig, a: &Anim) {
    use CreatureModel::*;
    let m = rig.model;
    let fall = a.death_fall();
    let live = 1. - fall;
    let time = a.time + a.seed * 2.3;
    let flight = ease(a.flight);
    let flare = 4. * flight * (1. - flight);
    let (gather, reach) = a
        .action
        .filter(|(mv, _)| mv.offensive())
        .map_or((0., 0.), |(mv, t)| {
            if matches!(m, Tentacle | BileDemon | Salamander) {
                // Uncoil across most of the anticipation, keeping contact on
                // the same gameplay tick as a short weapon strike.
                let impact = mv.impact();
                let start = impact * 0.37;
                (
                    envelope(t, 0., start, start, impact),
                    envelope(t, start, impact, impact + 0.06, 1.),
                )
            } else {
                rogue::reach_timing(mv, t)
            }
        });
    let hit = reach * live;
    let gather = gather * live;
    let travel = (a.speed * 4.).clamp(0., 1.) * live;
    let sway = (time * 1.74).sin() * live;
    carry_weapon(p, rig, a, travel);
    // Give heavy bodies a broad base between strides. Lower the pelvis
    // by the lost vertical reach and counter-rotate each ankle. Release
    // the stance as locomotion or action support takes over.
    if matches!(m, Giant | HornedReaper | MagicColossus | DarkAngel) && a.dead.is_none() {
        let rest = (1. - ease(travel))
            * live
            * a.action
                .map_or(1., |(_, t)| 1. - envelope(t, 0., 0.17, 0.86, 1.));
        let spread = rest
            * match m {
                Giant => 0.178,
                HornedReaper => 0.207,
                DarkAngel => 0.157,
                _ => 0.137,
            };
        p.o(J::Hips, -Vec3::Y * 0.84 * (1. - spread.cos()));
        for (leg, foot, sign) in [(J::LegL, J::FootL, 1.), (J::LegR, J::FootR, -1.)] {
            p.r(leg, Quat::from_rotation_z(sign * spread));
            p.r(
                foot,
                Quat::from_rotation_z(-sign * spread) * Quat::from_rotation_y(sign * spread * 0.61),
            );
        }
    }
    match m {
        Beetle | Spider | Drider | Firefly | Fly => {
            let air = dungeon::airborne(m);
            let walk = travel;
            // Transfer weight onto the supporting tripod (or tetrapod).
            // Solve the legs in body space so the transfer doesn't drag the toes.
            let shift = Vec3::new(
                0.026 * a.walk.sin() * walk,
                0.018 * (a.walk * 2.).cos() * walk - 0.031 * gather,
                0.12 * hit - 0.039 * gather,
            );
            let lean = bow(-0.09 * gather + 0.081 * hit)
                * Quat::from_rotation_z(0.041 * walk * a.walk.sin());
            if m == Drider {
                // The humanoid pelvis is animated above the spider platform.
                // Cancel its bob and roll on the lower half only.
                let lift = J::Lift as usize;
                let hips = J::Hips as usize;
                let body = J::Body as usize;
                let q = p.rot[lift] * p.rot[hips];
                let origin = p.off[lift] + p.rot[lift] * (rig.rest[hips] + p.off[hips]);
                let target = Vec3::new(0., 0.41, rig.rest[body].z) + shift;
                p.o(
                    J::Body,
                    (q.inverse() * (target - origin) - rig.rest[body]) * live,
                );
                p.r(J::Body, Quat::IDENTITY.slerp(q.inverse() * lean, live));
            } else if air {
                p.o(J::Body, shift * (1. - flight));
                p.r(J::Body, Quat::IDENTITY.slerp(lean, 1. - flight));
            } else {
                p.o(J::Body, shift);
                p.r(J::Body, lean);
            }
            if m != Drider {
                let gape = 0.09 + 0.047 * (time * 3.67).sin() * live + 0.47 * gather - 0.115 * hit;
                for (j, side) in [(J::MandibleL, 1.), (J::MandibleR, -1.)] {
                    p.r(
                        j,
                        Quat::from_rotation_y(side * gape)
                            * bow(0.09 * gather - 0.065 * hit + 0.27 * fall),
                    );
                }
            }
            for (i, hip, knee, leg) in dungeon::legs(m) {
                let side = leg.side;
                let phase = a.walk / TAU + 0.5 * ((i / 2 + i % 2) % 2) as f32;
                let folded = {
                    let fold = 0.39 + 0.074 * (time * 5. + i as f32).sin() * live;
                    (
                        Quat::from_rotation_z(-side * fold),
                        bow(fold * 0.53) * Quat::from_rotation_z(side * fold),
                    )
                };
                let (mut upper, mut lower) = {
                    let swing = swarm_gait::swing(m, i, phase, rig.stride) * walk;
                    let target = lean.inverse() * (leg.root + leg.bend + leg.foot + swing - shift)
                        - leg.root;
                    let axis = target.normalize_or(Vec3::NEG_Y);
                    let distance = target.length().clamp(
                        (leg.bend.length() - leg.foot.length()).abs() + 0.001,
                        leg.bend.length() + leg.foot.length() - 0.001,
                    );
                    let along = (leg.bend.length_squared() - leg.foot.length_squared()
                        + distance * distance)
                        / (2. * distance);
                    let arch = (leg.bend - axis * leg.bend.dot(axis)).normalize_or(Vec3::Y);
                    let apex = axis * along
                        + arch * (leg.bend.length_squared() - along * along).max(0.).sqrt();
                    let upper = Quat::from_rotation_arc(leg.bend.normalize(), apex.normalize());
                    let lower = Quat::from_rotation_arc(
                        leg.foot.normalize(),
                        (axis * distance - apex).normalize(),
                    );
                    (upper, upper.inverse() * lower)
                };
                if air {
                    upper = upper.slerp(folded.0, flight.max(fall));
                    lower = lower.slerp(folded.1, flight.max(fall));
                }
                p.r(hip, upper * Quat::from_rotation_z(-side * 0.73 * fall));
                p.r(knee, lower * Quat::from_rotation_z(-side * 0.62 * fall));
            }
            if air {
                let lag = (time * 4. - 1.3).sin() * live;
                p.r(
                    J::Tail,
                    bow(-0.27 - 0.12 * lag + 0.31 * travel - 0.27 * hit)
                        * Quat::from_rotation_y(0.113 * sway),
                );
                p.o(
                    J::Body,
                    Vec3::Y
                        * ((0.075 * (time * 4.).sin() * flight - 0.82 * (1. - flight)) * live
                            - 0.985 * fall
                            + 0.12 * gather * flight
                            - 0.143 * hit * flight)
                        + Vec3::Z * 0.27 * hit * flight,
                );
                p.r(
                    J::Body,
                    bow((0.14 * walk - 0.27 * a.climb * live) * flight - 0.18 * hit * flight)
                        * Quat::from_rotation_z(PI * fall),
                );
            } else if m != Drider {
                p.o(J::Body, Vec3::new(0., -0.102 * fall, 0.));
                p.r(J::Body, Quat::from_rotation_z(PI * fall));
            }
            p.r(
                J::Head,
                Quat::from_rotation_y(0.16 * (time * 1.7).sin() * live)
                    * bow(0.08 * (time * 2.3).sin() * live + 0.36 * hit),
            );
        }
        MagicEye => {
            // Settle the eye near the surface and stream its feelers during lift.
            p.o(
                J::Core,
                Vec3::Y * (-0.39 * (1. - flight) + 0.055 * flare) * live,
            );
            p.r(J::Core, fwd(0.26 * a.climb * flight * live));
            p.r(
                J::Head,
                Quat::from_rotation_y(0.187 * (time * 1.32).sin() * live)
                    * bow(0.115 * (time * 1.9).cos() * live),
            );
            for (i, &(j, _)) in dungeon::LEGS.iter().enumerate() {
                let phase = time * 2.67 + i as f32 * 2.38;
                p.r(
                    j,
                    Quat::from_rotation_z(0.23 * phase.sin() * live)
                        * bow(0.31 * phase.cos() * live + 0.36 * fall),
                );
            }
        }
        Tentacle => {
            // Opposed bends give a standing S. Wind up from the root and
            // straighten through the tip on contact, then follow through.
            let rest = [-0.48, 0.53, 0.94, 0.94];
            let wind = [-0.92, 0.24, 1.26, 1.27];
            let strike = [0.56, 0.61, 0.31, -0.41];
            let collapsed = [1.07, 0.56, 0.08, -0.73];
            for (i, j) in [J::Neck, J::Torso, J::Head, J::Tail]
                .into_iter()
                .enumerate()
            {
                let phase = time * 2.07 - i as f32 * 0.89;
                let idle = live * (1. - (gather + hit).min(1.));
                let bend = rest[i] * live
                    + collapsed[i] * fall
                    + (wind[i] - rest[i]) * gather
                    + (strike[i] - rest[i]) * hit
                    + 0.122 * phase.sin() * idle;
                p.r(
                    j,
                    bow(bend) * Quat::from_rotation_z(0.134 * phase.cos() * idle + 0.23 * fall),
                );
            }
        }
        BileDemon => {
            if a.dead.is_none() && a.fallen == 0. {
                // The belly slides along the floor. Opposing shoulder turns
                // transfer weight from one knuckle to the other. Keep the
                // supporting palm flat while the free hand reaches forward.
                let roll = travel * a.walk.sin();
                let twist = 0.11 * roll - 0.12 * gather + 0.19 * hit;
                p.o(
                    J::Hips,
                    Vec3::new(0.029 * roll, 0., 0.088 * hit - 0.045 * gather),
                );
                p.r(J::Torso, Quat::from_rotation_y(twist));
                p.r(
                    J::Head,
                    Quat::from_rotation_y(-0.61 * twist)
                        * bow(0.041 * sway - 0.18 * gather + 0.21 * hit),
                );
                for (arm, fore, hand, side) in [
                    (J::ArmL, J::ForeL, J::HandL, 1.),
                    (J::ArmR, J::ForeR, J::HandR, -1.),
                ] {
                    if side > 0. && rig.shield.is_some() {
                        continue;
                    }
                    let swing = travel * (a.walk.cos() * side).max(0.).powi(2);
                    let punch = if side < 0. {
                        0.55 * gather + 0.94 * hit
                    } else {
                        0.
                    };
                    let upper = -0.17 * side * roll - 0.17 * swing - 0.65 * punch;
                    let lower = -0.35 * swing - 0.73 * punch;
                    p.r(arm, bow(upper));
                    p.r(fore, bow(lower));
                    p.r(hand, bow(-upper - lower - 0.16 * punch));
                    // Correct the vertical arc at the shoulder, where the
                    // thick deltoid overlaps the body throughout the stroke.
                    let elbow = rig.rest[fore as usize];
                    let wrist = rig.rest[hand as usize];
                    let shift = bow(upper) * elbow + bow(upper + lower) * wrist - elbow - wrist;
                    p.o(arm, Vec3::Y * (0.071 * swing - shift.y) * (1. - punch));
                }
            }
            for (j, side) in [(J::FlailL, 1.), (J::FlailR, -1.)] {
                let lag = 0.43 * side;
                let pitch = 0.119 * (time * 3.56 + lag).sin() * live
                    + 0.34 * travel * (a.walk - 0.67 + lag).sin()
                    - 0.41 * gather
                    + 0.49 * hit;
                p.r(
                    j,
                    bow(pitch) * Quat::from_rotation_z(side * (0.18 + 0.093 * sway + 0.33 * fall)),
                );
            }
        }
        Giant | MagicColossus => {
            // Keep the lower body on the shared foot solver. The weight of
            // the shoulders follows each footfall rather than leading it.
            let weight = if m == Giant { 0.074 } else { 0.104 };
            let bank = weight * travel * (a.walk - 0.46).sin();
            p.r(
                J::Torso,
                Quat::from_rotation_z(bank)
                    * bow(weight * (0.23 * sway + 0.58 * travel * (2. * a.walk).sin())),
            );
            p.r(J::Head, Quat::from_rotation_z(-0.74 * bank));
        }
        Goblin | Imp => {
            let glance = 0.23 * (time * 1.84).sin().powi(5) * live * (1. - travel) * (1. - hit);
            p.r(
                J::Head,
                Quat::from_rotation_y(glance)
                    * bow(0.061 * travel * (a.walk * 2. - 0.72).cos() - 0.04 * sway),
            );
            p.r(J::Torso, bow(0.097 * travel + 0.042 * sway));
        }
        DragonWhelp => {
            let flutter = (time * 5.17).sin().powi(3) * live * (1. - hit);
            for (j, side) in [(J::WingTipL, 1.), (J::WingTipR, -1.)] {
                p.r(j, Quat::from_rotation_z(side * 0.13 * flutter));
            }
            p.r(J::Head, Quat::from_rotation_z(sway * 0.109 * (1. - travel)));
        }
        Unicorn => {
            p.r(
                J::Tail,
                Quat::from_rotation_y(0.32 * (time * 2.14).sin().powi(5) * live),
            );
            p.r(J::Snout, bow(-0.071 * sway * (1. - hit)));
        }
        Hellhound => {
            p.r(
                J::SecondHead,
                Quat::from_rotation_y(-0.16 - 0.21 * (time * 1.87).sin() * live)
                    * bow(0.081 * (time * 2.2).cos() * live + 0.32 * hit + 0.71 * fall),
            );
            p.r(
                J::SecondJaw,
                bow(0.11 + 0.065 * (time * 4.9).sin() * live + 0.49 * hit),
            );
            let scent = (time * 1.37).sin() * live;
            p.r(
                J::Head,
                Quat::from_rotation_y(0.158 * live + 0.117 * scent)
                    * bow(-0.12 * scent + 0.15 * hit),
            );
            p.r(
                J::Jaw,
                bow(0.084 * live + 0.063 * (time * 5.73).sin() * live + 0.21 * gather),
            );
            p.o(J::SecondHead, Vec3::Z * (0.071 * hit - 0.044 * gather));
        }
        Salamander => {
            if rig.joint(J::Neck).is_some() {
                salamander::animate(p, rig, a, gather, hit);
            }
            let wave = |lag: f32| {
                0.197 * (time * 1.91 - lag).sin() * live
                    + 0.26 * travel * (a.walk - lag).sin()
                    + 0.34 * gather
                    - 0.29 * hit
            };
            p.r(J::Tail, Quat::from_rotation_y(wave(0.)));
            p.r(
                J::TailTip,
                Quat::from_rotation_y(wave(1.04)) * bow(0.104 * sway + 0.11 * travel),
            );
        }
        _ => {}
    }
    if matches!(m, Fairy | DarkAngel | Firefly | Fly) {
        let (freq, amp) = match m {
            DarkAngel => (2.36, 0.168),
            Fairy => (12.9, 0.388),
            Firefly => (26.4, 0.67),
            _ => (37.2, 0.81),
        };
        let phase = time * freq;
        for (s, j, tip) in [(1., J::WingL, J::WingTipL), (-1., J::WingR, J::WingTipR)] {
            let flap = amp * phase.sin() * live;
            let lag = amp * (phase - 0.85).sin() * live;
            if dungeon::airborne(m) {
                // Rotate the leading edge into the stroke on every reversal.
                let stroke = |beat: f32, pitch: f32| {
                    Quat::from_rotation_z(
                        s * (0.38 + beat * (0.08 + 0.92 * flight + 0.21 * flare) - 0.48 * fall),
                    ) * bow(pitch.cos() * 0.36 * live * (0.08 + 0.92 * flight))
                };
                p.r(j, stroke(flap, phase));
                if m == Firefly {
                    p.r(tip, stroke(lag, phase - 0.85));
                }
            } else {
                let sweep = (if m == Fairy { 0.27 } else { 0.30 }) + flap + 0.71 * fall
                    - 0.37 * hit
                    + 0.16 * gather;
                p.r(
                    j,
                    Quat::from_rotation_y(s * sweep)
                        * Quat::from_rotation_z(s * (0.32 * flap + 0.33 * hit)),
                );
                if m == DarkAngel {
                    p.r(
                        tip,
                        Quat::from_rotation_y(s * (0.095 + lag * 0.82 + 0.26 * fall))
                            * Quat::from_rotation_z(s * (0.27 * lag + 0.14 * hit)),
                    );
                } else {
                    p.r(
                        tip,
                        Quat::from_rotation_y(s * (sweep - flap + lag))
                            * Quat::from_rotation_z(s * (0.28 * lag - 0.19 * hit)),
                    );
                }
            }
        }
    }
    let recover = a
        .action
        .filter(|(mv, _)| mv.offensive())
        .map_or(0., |(mv, t)| {
            let impact = mv.impact();
            envelope(t, impact, impact + 0.15, impact + 0.21, 1.)
        })
        * live;
    let idle = if a.quiet || a.dead.is_some() {
        0.
    } else {
        (1. - ease(travel))
            * live
            * (1. - a.trick.map_or(0., AnticFrame::weight))
            * a.action
                .map_or(1., |(_, t)| 1. - envelope(t, 0., 0.22, 0.77, 1.))
    };
    let c = Beats {
        time,
        idle,
        wind: gather,
        hit,
        recover,
        dying: 4. * fall * live,
        fall,
    };
    // Footfalls follow distance. Airborne poses persist at rest and through attacks.
    let moving = if a.dead.is_some() || a.quiet {
        0.
    } else {
        ease(a.speed * 5.0)
            * live
            * (1. - a.trick.map_or(0., AnticFrame::weight))
            * a.action
                .map_or(1., |(_, t)| 1. - envelope(t, 0., 0.22, 0.77, 1.))
    };
    let gait_weight = if matches!(m, Fairy | DarkAngel) {
        flight * live
    } else {
        moving
    };
    if gait_weight > 0. {
        gait::animate(p, rig, a, gait_weight);
    }
    if moving > 0. {
        wild_gait::animate(p, rig, a, moving);
        swarm_gait::animate(
            p,
            rig,
            a,
            if dungeon::airborne(m) {
                moving * flight
            } else {
                moving
            },
        );
    }
    warriors::animate(p, rig, a, c);
    swarm::animate(p, rig, a, c);
    wild::animate(p, rig, a, c);
    if rig.joint(J::Lids).is_some() {
        let blink = envelope(time.rem_euclid(3.71), 0.85, 0.92, 0.96, 1.08) * idle;
        p.o(
            J::Lids,
            Vec3::Z * (-0.055 * (1. - blink.max(ease(fall * 1.45)))),
        );
    }
    if rig.joint(J::BrowL).is_some() {
        // Match the attention beat of the head rather than lifting both
        // brows in unison. Predators narrow their eyes even at rest.
        let (rate, curiosity, resting) = match m {
            Goblin => (4.1, 0.91, 0.04),
            Imp => (5.5, 0.76, -0.13),
            Fairy => (3.2, 0.65, -0.28),
            DarkAngel => (1.83, 0.33, 0.34),
            HornedReaper => (1.35, 0.28, 0.58),
            DarkElf => (1.44, 0.81, 0.15),
            Drider => (2.2, 0.36, 0.45),
            Giant => (1.2, 0.69, 0.13),
            BileDemon => (1.03, 0.61, 0.31),
            _ => (2.6, 0.69, 0.12),
        };
        let query = (time * rate).sin() * idle * curiosity;
        let scowl = gather + hit * 0.72 + resting * idle;
        for (joint, side) in [(J::BrowL, 1.), (J::BrowR, -1.)] {
            let lift = 0.009 * (side * query - scowl + 0.91 * c.dying);
            p.o(joint, Vec3::Y * lift);
            p.r(
                joint,
                Quat::from_rotation_z(
                    side * (0.19 * scowl - 0.16 * c.dying - 0.1 * fall) + 0.09 * query,
                ),
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn dungeon_signature_weapons_clear_the_body_and_release_on_strike() {
        for m in [CreatureModel::HornedReaper, CreatureModel::DarkAngel] {
            let (_, rig, _, _) = crate::creatures::rogue_tests::spawn_one(&Look::of(m, 7));
            let mut a = Anim::new(7, Vec3::ZERO);
            let sample = |a: &Anim| {
                let mut p = Pose::new();
                carry_weapon(&mut p, &rig, a, 0.);
                p.rot[J::ArmR as usize]
                    * p.rot[J::ForeR as usize]
                    * p.rot[J::HandR as usize]
                    * Vec3::Z
            };
            assert_eq!(sample(&a), Vec3::Z);
            a.signature_grips[GripSide::Right.index()] = true;
            let direction = sample(&a);
            if m == CreatureModel::HornedReaper {
                assert!(direction.y > 0.82)
            } else {
                assert!(direction.y < -0.81)
            }
            a.action = Some((Move::Strike, 0.5));
            assert!(sample(&a).distance(Vec3::Z) < 0.001);
        }
    }

    #[test]
    fn dungeon_poise_preserves_occupied_grips_and_planted_body() {
        use CreatureModel::*;
        for model in [Giant, DarkAngel, HornedReaper, Fairy, DarkElf, Drider] {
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
    fn dungeon_secondary_motion_stops_at_death() {
        use CreatureModel::*;
        for (model, joint) in [
            (Drider, J::Crawl2),
            (Spider, J::Knee1),
            (Fly, J::WingL),
            (Fairy, J::WingR),
            (MagicEye, J::Crawl0),
            (Tentacle, J::Tail),
            (Hellhound, J::SecondHead),
            (Salamander, J::Tail),
        ] {
            let (_, rig, _, _) = crate::creatures::rogue_tests::spawn_one(&Look::of(model, 4));
            let sample = |time, fallen| {
                let mut a = Anim::new(2, Vec3::ZERO);
                a.time = time;
                a.walk = time;
                a.speed = 0.5;
                a.fallen = fallen;
                let mut p = Pose::new();
                dungeon_motion(&mut p, &rig, &a);
                p.rot[joint as usize]
            };
            assert_ne!(sample(0., 0.), sample(1., 0.), "{model:?}");
            assert_eq!(sample(0., 1.), sample(1., 1.), "{model:?}");
        }
    }

    #[test]
    fn dungeon_joint_chains_are_attached_and_animate_across_the_stroke() {
        use CreatureModel::*;
        for (model, child, parent) in [
            (DarkAngel, J::WingTipL, J::WingL),
            (Fairy, J::WingTipR, J::Torso),
            (Firefly, J::WingTipR, J::Body),
            (Fly, J::Tail, J::Body),
            (Beetle, J::MandibleR, J::Head),
            (Spider, J::MandibleL, J::Head),
            (BileDemon, J::FlailL, J::Head),
            (Salamander, J::TailTip, J::Tail),
            (DragonWhelp, J::WingTipR, J::WingR),
            (Hellhound, J::SecondJaw, J::SecondHead),
        ] {
            let (world, rig, _, _) = crate::creatures::rogue_tests::spawn_one(&Look::of(model, 4));
            let entity = rig
                .joint(child)
                .unwrap_or_else(|| panic!("{model:?} missing secondary joint"));
            assert_eq!(
                world.get::<ChildOf>(entity).unwrap().parent(),
                rig.joint(parent).unwrap(),
                "{model:?}"
            );
            let mut a = Anim::new(2, Vec3::ZERO);
            let mut previous = Quat::IDENTITY;
            let mut excursion = 0_f32;
            for i in 0..=90 {
                a.time = i as f32 / 90.;
                a.action = Some((Move::Strike, a.time));
                let p = pose(&rig, &mut a, 0., 1. / 90., false, false);
                let q = p.rot[child as usize];
                assert!(q.is_finite() && q.is_normalized(), "{model:?}");
                if i > 0 {
                    let angle = previous.angle_between(q);
                    assert!(angle < 0.68, "{model:?} discontinuity {angle}");
                    excursion += angle;
                }
                previous = q;
            }
            assert!(excursion > 0.063, "{model:?} motion {excursion}");
        }
    }

    #[test]
    fn dungeon_heavy_stance_preserves_ankle_height() {
        for model in [
            CreatureModel::Giant,
            CreatureModel::HornedReaper,
            CreatureModel::DarkAngel,
            CreatureModel::MagicColossus,
        ] {
            let (_, rig, _, _) = crate::creatures::rogue_tests::spawn_one(&Look::of(model, 7));
            let mut p = Pose::new();
            dungeon_motion(&mut p, &rig, &Anim::new(7, Vec3::ZERO));
            let offset = p.off[J::Hips as usize] + p.rot[J::LegL as usize] * (-Vec3::Y * 0.84);
            assert!((offset.y + 0.84).abs() < 0.0001 && offset.x > 0.09);
        }
    }
    #[test]
    fn dungeon_crawler_palms_stay_above_the_floor() {
        let (_, rig, _, _) =
            crate::creatures::rogue_tests::spawn_one(&Look::of(CreatureModel::BileDemon, 7));
        for tick in 0..72 {
            let mut a = Anim::new(7, Vec3::ZERO);
            a.time = tick as f32 / 24.;
            a.walk = a.time * TAU;
            a.speed = if tick < 24 { 0. } else { 0.6 };
            if tick >= 48 {
                a.speed = 0.;
                a.action = Some((Move::Strike, (tick - 48) as f32 / 23.));
            }
            let p = pose(&rig, &mut a, 0., 1. / 24., false, false);
            let mut support = false;
            for (arm, fore, hand) in [(J::ArmL, J::ForeL, J::HandL), (J::ArmR, J::ForeR, J::HandR)]
            {
                let mut point = Vec3::new(0., -0.117, 0.294);
                for j in [hand, fore, arm, J::Torso, J::Hips, J::Lift] {
                    let i = j as usize;
                    point = rig.rest[i] + p.off[i] + p.rot[i] * point;
                }
                assert!(point.y >= -0.004, "tick {tick}: {point:?}");
                support |= point.y < 0.012;
            }
            assert!(support, "no planted hand on tick {tick}");
        }
    }
    #[test]
    fn dungeon_coil_reaches_forward_at_impact_and_releases() {
        let (_, rig, _, _) =
            crate::creatures::rogue_tests::spawn_one(&Look::of(CreatureModel::Tentacle, 4));
        let tip = |phase| {
            let mut a = Anim::new(3, Vec3::ZERO);
            a.action = Some((Move::Strike, phase));
            let p = pose(&rig, &mut a, 0., 1. / 60., false, false);
            let mut point = Vec3::new(0., 0.414, 0.278);
            for j in [J::Tail, J::Head, J::Torso, J::Neck] {
                point = rig.rest[j as usize] + p.rot[j as usize] * point;
            }
            point
        };
        let impact = Move::Strike.impact();
        let contact = tip(impact);
        assert!(
            contact.z > tip(impact * 0.5).z + 0.7 && contact.y > 0.36,
            "{contact:?}"
        );
        assert!(tip(0.).distance(tip(1.)) < 1e-4);
    }

    #[test]
    fn dungeon_planted_legs_counter_body_sway() {
        use CreatureModel::*;
        for model in [Drider, Spider, Beetle] {
            let (_, rig, _, _) = crate::creatures::rogue_tests::spawn_one(&Look::of(model, 4));
            for step in 0..48 {
                let mut a = Anim::new(2, Vec3::ZERO);
                a.speed = 0.5;
                a.walk = TAU * step as f32 / 48.;
                let p = pose(&rig, &mut a, 0., 1. / 60., false, false);
                for (i, hip, knee, leg) in dungeon::legs(model) {
                    let phase = (a.walk / TAU + 0.5 * ((i / 2 + i % 2) % 2) as f32).fract();
                    if phase > 0.58 {
                        continue;
                    }
                    let mut foot = leg.foot;
                    for joint in [knee, hip, J::Body, J::Hips, J::Lift] {
                        if rig.joint(joint).is_some() {
                            let j = joint as usize;
                            foot = rig.rest[j] + p.off[j] + p.rot[j] * foot;
                        }
                    }
                    assert!(
                        (foot.y - 0.006).abs() < 0.01,
                        "{model:?} foot {i} step {step}: {foot:?}"
                    );
                }
            }
        }
    }
}
