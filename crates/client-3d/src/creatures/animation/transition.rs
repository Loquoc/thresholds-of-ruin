//! Short transfers between interrupted clips. Read back the displayed
//! local pose, reusing short-lived scratch for procedural mobile paths.
use super::*;

#[derive(Default)]
pub(in super::super) struct Transition {
    anchor: Option<Entity>,
    /// Facing of the last actual published Lift, including zero-time refreshes.
    published_yaw: f32,
    remaining: f32,
    duration: f32,
    death: bool,
    /// Scratch storage is only populated during a free-support handoff.
    /// Reuse the allocation across its short sequence of displayed frames.
    mobile: Vec<(Entity, Transform)>,
}

impl Transition {
    pub(in super::super) fn begin(&mut self, next: Option<Move>) {
        const WINDOW: f32 = 0.14;
        self.death = false;
        self.duration = next.map_or(WINDOW, |m| WINDOW.min(m.impact() * m.duration()));
        self.remaining = self.duration;
    }

    pub(in super::super) fn begin_death(&mut self, interrupted: bool) {
        // A newly discovered corpse or a death from rest keeps the
        // ordinary authored pose. Transfer only a cancelled live action.
        self.death = interrupted;
        self.duration = 0.24;
        self.remaining = if interrupted { self.duration } else { 0.0 };
    }

    fn advance(&mut self, elapsed: f32) -> f32 {
        let previous = self.remaining;
        self.remaining = (previous - elapsed).max(0.0);
        if self.remaining == 0.0 {
            return 1.0;
        }
        // Apply only the fraction of the remaining distance due this frame.
        // For a stationary destination this exactly follows smoothstep at any Hz.
        1.0 - ease(self.remaining / self.duration) / ease(previous / self.duration)
    }
}

pub(super) fn apply(
    anim: &mut Anim,
    moving: bool,
    rig: &Rig,
    pose: &mut Pose,
    elapsed: f32,
    joints: &Query<&mut Transform, Without<Rig>>,
) -> Option<f32> {
    let state = &mut anim.transition;
    let previous_yaw = state.published_yaw;
    state.published_yaw = anim.yaw;
    // Lift identifies the published rig even for a bird or quadruped that
    // has no humanoid torso. A replacement rig cannot inherit this transfer.
    let anchor = rig.joint(J::Lift);
    if state.anchor != anchor {
        state.anchor = anchor;
        state.remaining = 0.0;
    }
    if state.remaining == 0.0 || anchor.is_none() {
        return None;
    }
    let death = state.death;
    if death && pose.death_entry_authored {
        // An authored contact owns the whole handoff, including joints
        // which intentionally stay on the ordinary fall. Retire this
        // fallback for the rest of the entry, even after that contact
        // completes, so it cannot re-capture any joints on the last frame.
        state.remaining = 0.0;
        return None;
    }
    let weight = state.advance(elapsed);
    if weight >= 1.0 {
        return None;
    }
    if death {
        if anim.dead.is_some() {
            blend_published_pose(rig, previous_yaw, pose, weight, joints);
        }
        return None;
    }
    // These articulated poses have no planted foot support while flying.
    // Unlike procedural free-support paths below, their complete joint pose
    // is evaluated before fitted cloth and other attached surfaces consume
    // those landmarks. Transfer that pose here, not through a ground solve.
    let winged = rig.joint(J::WingL).is_some() && rig.joint(J::WingR).is_some();
    let airborne_pose = matches!(rig.plan, Plan::Biped | Plan::Quadruped)
        && winged
        && (anim.airborne || anim.flight > 0.0);
    if airborne_pose || (rig.plan == Plan::Biped && rig.style.trailing_ghost()) {
        blend_published_pose(rig, previous_yaw, pose, weight, joints);
        return None;
    }
    // These plans do not own planted biped/quadruped contacts. Their
    // procedural paths may publish joints, segments and scale after the
    // ordinary Pose, so transfer the complete actual display only after
    // those paths have supplied the next pose.
    let free_support = match rig.plan {
        Plan::Bird => rig.style.flies(),
        Plan::Arthropod | Plan::Serpent | Plan::Floater => true,
        _ => false,
    };
    if free_support {
        state.mobile.clear();
        let facing_delta = Quat::from_rotation_y(anim.yaw - previous_yaw);
        state.mobile.extend(
            rig.joints
                .iter()
                .flatten()
                .chain(rig.segments.iter())
                .chain(rig.wisp_flames.iter().flat_map(|flames| flames.iter()))
                .filter_map(|&id| {
                    let mut previous = *joints.get(id).ok()?;
                    if Some(id) == anchor {
                        previous.translation = facing_delta * previous.translation;
                        previous.rotation = facing_delta * previous.rotation;
                    }
                    Some((id, previous))
                }),
        );
        return Some(weight);
    }
    if !moving
        && anim.contacts.rig.is_none()
        && matches!(
            strike_entry_support(rig),
            Some(StrikeEntrySupport::Bird | StrikeEntrySupport::FourFoot)
        )
    {
        release_beast_step(rig, anim, pose, weight, joints);
    }
    // Secondary articulation belongs to the action, not the planted
    // support solve. Every available independent head, wing, tail and
    // ornament joint uses the same release, even without a torso socket.
    for joint in [
        J::Head,
        J::Neck,
        J::Snout,
        J::Jaw,
        J::SecondHead,
        J::SecondJaw,
        J::Fangs,
        J::MandibleL,
        J::MandibleR,
        J::BrowL,
        J::BrowR,
        J::Lids,
        J::Tail,
        J::TailTip,
        J::FlailL,
        J::FlailR,
        J::CentaurSpear,
        J::WingL,
        J::WingR,
        J::WingTipL,
        J::WingTipR,
    ] {
        blend_published_local_joint(rig, pose, joint, weight, joints);
    }
    rig.joint(J::Torso)?;
    if rig.plan == Plan::Biped
        && !moving
        && anim.contacts.rig.is_none()
        && !rig.style.trailing_ghost()
    {
        release_step(rig, anim, pose, weight, joints);
    }
    for joint in [
        J::Torso,
        J::ArmL,
        J::ForeL,
        J::HandL,
        J::ArmR,
        J::ForeR,
        J::HandR,
    ] {
        blend_published_local_joint(rig, pose, joint, weight, joints);
    }
    None
}

fn blend_published_local_joint(
    rig: &Rig,
    pose: &mut Pose,
    joint: J,
    weight: f32,
    joints: &Query<&mut Transform, Without<Rig>>,
) {
    let Some(previous) = rig.joint(joint).and_then(|id| joints.get(id).ok()) else {
        return;
    };
    let i = joint as usize;
    pose.rot[i] = previous.rotation.slerp(pose.rot[i], weight);
    pose.off[i] = (previous.translation - rig.rest[i]).lerp(pose.off[i], weight);
}

/// Blend the completed procedural display rather than an intermediate Pose.
/// The same transition weight drives every participating attachment; the
/// action, facing and travel clocks have already advanced normally.
pub(super) fn publish_mobile(
    rig: &Rig,
    anim: &mut Anim,
    weight: f32,
    joints: &mut Query<&mut Transform, Without<Rig>>,
) {
    let chain = (rig.plan == Plan::Serpent && weight > 0.0)
        .then(|| fit_mobile_chain(rig, &anim.transition.mobile, weight, joints))
        .flatten();
    for (index, (entity, previous)) in anim.transition.mobile.drain(..).enumerate() {
        if let Ok(mut transform) = joints.get_mut(entity) {
            let mut next = if weight == 0.0 {
                previous
            } else {
                Transform {
                    translation: previous.translation.lerp(transform.translation, weight),
                    rotation: previous.rotation.slerp(transform.rotation, weight),
                    scale: previous.scale.lerp(transform.scale, weight),
                }
            };
            if let Some(chain) = &chain {
                if let Some(i) = index.checked_sub(chain.start).filter(|&i| i < chain.len) {
                    next.translation = chain.points[i];
                    next.rotation = chain.correction[i] * next.rotation;
                }
            }
            transform.set_if_neq(next);
        }
    }
}

struct ChainFit {
    start: usize,
    len: usize,
    points: [Vec3; SNAKE],
    correction: [Quat; SNAKE],
}

/// A segmented path has the same link-length contract during transfer as
/// ordinary movement. Interpolating each position independently shortens
/// bent links. Keep the linearly interpolated height (and hence support),
/// blend each horizontal heading, and rebuild the native-length path.
fn fit_mobile_chain(
    rig: &Rig,
    previous: &[(Entity, Transform)],
    weight: f32,
    joints: &Query<&mut Transform, Without<Rig>>,
) -> Option<ChainFit> {
    let len = rig.segments.len();
    if !(2..=SNAKE).contains(&len) {
        return None;
    }
    let start = previous.iter().position(|(id, _)| *id == rig.segments[0])?;
    let source = previous.get(start..start + len)?;
    if !source
        .iter()
        .zip(&rig.segments)
        .all(|((id, _), expected)| id == expected)
    {
        return None;
    }
    let mut target = [Vec3::ZERO; SNAKE];
    let mut linear = [Vec3::ZERO; SNAKE];
    let mut points = [Vec3::ZERO; SNAKE];
    for (i, &(id, old)) in source.iter().enumerate() {
        target[i] = joints.get(id).ok()?.translation;
        linear[i] = old.translation.lerp(target[i], weight);
        points[i] = if i == 0 {
            linear[i]
        } else {
            let old_link = old.translation - source[i - 1].1.translation;
            let target_link = target[i] - target[i - 1];
            let old_yaw = (-old_link.x).atan2(-old_link.z);
            let target_yaw = (-target_link.x).atan2(-target_link.z);
            let turn = (target_yaw - old_yaw + PI).rem_euclid(TAU) - PI;
            let dy = linear[i].y - linear[i - 1].y;
            let mut point = points[i - 1] + snake_link(dy, old_yaw + turn * weight);
            point.y = linear[i].y;
            point
        };
    }
    // Preserve the blended authored local twist (e.g. a warning rattle),
    // but align it with the corrected path rather than its shortened chord.
    let tangent = |path: &[Vec3; SNAKE], i: usize| {
        let direction = path[i.saturating_sub(1)] - path[(i + 1).min(len - 1)];
        if i == 0 {
            direction.with_y(0.0).normalize_or(Vec3::Z)
        } else {
            direction.normalize_or(Vec3::Z)
        }
    };
    let mut correction = [Quat::IDENTITY; SNAKE];
    for (i, rotation) in correction.iter_mut().enumerate().take(len) {
        *rotation = Quat::from_rotation_arc(tangent(&linear, i), tangent(&points, i));
    }
    Some(ChainFit {
        start,
        len,
        points,
        correction,
    })
}

/// Carry the last actual joint pose into a compatible destination when
/// no authored ground contact owns the handoff. Used by the death fallback
/// and by flying humanoid poses whose fitted cloth consumes these landmarks.
/// No animation action is restored and no clock is delayed.
fn blend_published_pose(
    rig: &Rig,
    previous_yaw: f32,
    pose: &mut Pose,
    weight: f32,
    joints: &Query<&mut Transform, Without<Rig>>,
) {
    // Decode the last actual Lift with its own facing; publishing the
    // current pose then applies the current corridor-facing yaw exactly once.
    let inverse = Quat::from_rotation_y(-previous_yaw);
    for (i, id) in rig.joints.iter().enumerate() {
        let Some(previous) = id.and_then(|id| joints.get(id).ok()) else {
            continue;
        };
        let (rotation, off) = if i == J::Lift as usize {
            (
                inverse * previous.rotation,
                inverse * previous.translation / rig.scale,
            )
        } else {
            (previous.rotation, previous.translation - rig.rest[i])
        };
        pose.rot[i] = rotation.slerp(pose.rot[i], weight);
        pose.off[i] = off.lerp(pose.off[i], weight);
    }
    // The fitted garments follow the transferred joint landmarks.
    pose.posed_leg_support |= rig.plan == Plan::Biped && rig.joint(J::LegL).is_some();
}

const LOWER: [J; 8] = [
    J::Lift,
    J::Hips,
    J::LegL,
    J::ShinL,
    J::FootL,
    J::LegR,
    J::ShinR,
    J::FootR,
];

/// Read the actual published lower-body pose, in its previous facing frame.
pub(super) fn presented_biped_pose(
    rig: &Rig,
    yaw: f32,
    joints: &Query<&mut Transform, Without<Rig>>,
) -> Option<Pose> {
    presented_pose(rig, yaw, joints, LOWER)
}

/// Read the published support joints in their previous facing frame.
pub(super) fn presented_pose(
    rig: &Rig,
    yaw: f32,
    joints: &Query<&mut Transform, Without<Rig>>,
    support: impl IntoIterator<Item = J>,
) -> Option<Pose> {
    let mut old = Pose::new();
    for joint in support {
        let transform = rig.joint(joint).and_then(|id| joints.get(id).ok())?;
        let i = joint as usize;
        if joint == J::Lift {
            // Undo the facing and scale applied by present_pose.
            let inverse = Quat::from_rotation_y(-yaw);
            old.rot[i] = inverse * transform.rotation;
            old.off[i] = inverse * transform.translation / rig.scale;
        } else {
            old.rot[i] = transform.rotation;
            old.off[i] = transform.translation - rig.rest[i];
        }
    }
    Some(old)
}

/// The free foot makes a short withdrawal arc. A stationary ankle has
/// no extra lift, and the correction vanishes at both transfer boundaries.
fn withdrawn_contact(from: Vec3, to: Vec3, weight: f32) -> Vec3 {
    let travel = (to - from).with_y(0.0).length();
    from.lerp(to, weight) + Vec3::Y * (0.22 * travel * weight * (1.0 - weight))
}

/// A grounded interruption may withdraw a full step. Blend the pelvis and
/// ankle targets together so the stationary foot stays planted. Walking keeps
/// ownership of its world-space contacts.
fn release_step(
    rig: &Rig,
    anim: &Anim,
    pose: &mut Pose,
    weight: f32,
    joints: &Query<&mut Transform, Without<Rig>>,
) {
    let [Some(left), Some(right), ..] = walk_legs(rig, anim) else {
        return;
    };
    let Some(old) = presented_biped_pose(rig, anim.yaw, joints) else {
        return;
    };
    let contacts = [left, right].map(|leg| {
        let from = posed_ankle(&old, rig, leg);
        let to = posed_ankle(pose, rig, leg);
        withdrawn_contact(from, to, weight)
    });
    for joint in LOWER {
        let i = joint as usize;
        pose.rot[i] = old.rot[i].slerp(pose.rot[i], weight);
        pose.off[i] = old.off[i].lerp(pose.off[i], weight);
    }
    if weight > 0.0 {
        solve_biped_contacts(pose, rig, &contacts, 1.0);
    }
}

/// Read and release the actual anatomical support chain for grounded
/// birds and four-foot rigs. The ordinary destination remains authoritative;
/// only the retiring displayed pose contributes to this short handoff.
fn release_beast_step(
    rig: &Rig,
    anim: &Anim,
    pose: &mut Pose,
    weight: f32,
    joints: &Query<&mut Transform, Without<Rig>>,
) {
    let legs = walk_legs(rig, anim);
    let support = || {
        std::iter::once(J::Lift).chain(
            legs.into_iter()
                .flatten()
                .flat_map(|leg| [leg.body, leg.thigh, leg.shin, leg.foot]),
        )
    };
    let Some(old) = presented_pose(rig, anim.yaw, joints, support()) else {
        return;
    };
    let targets = legs.map(|leg| {
        leg.map(|leg| {
            let from = posed_ankle(&old, rig, leg);
            let to = posed_ankle(pose, rig, leg);
            let contact = withdrawn_contact(from, to, weight);
            let sole =
                |p: &Pose| sole_parent(p, leg.body, leg.thigh, leg.shin) * p.rot[leg.foot as usize];
            (contact, sole(&old).slerp(sole(pose), weight))
        })
    });
    // A shared body or Lift must be blended only once.
    let mut seen = [false; JOINTS];
    for joint in support() {
        let i = joint as usize;
        if std::mem::replace(&mut seen[i], true) {
            continue;
        }
        pose.rot[i] = old.rot[i].slerp(pose.rot[i], weight);
        pose.off[i] = old.off[i].lerp(pose.off[i], weight);
    }
    if weight == 0.0 {
        return;
    }
    for (leg, target) in legs.into_iter().zip(targets) {
        let (Some(leg), Some((contact, sole))) = (leg, target) else {
            continue;
        };
        beast_limb(
            pose,
            leg.thigh,
            leg.shin,
            leg.foot,
            rig.rest[leg.body as usize],
            rig.rest[leg.thigh as usize],
            rig.rest[leg.shin as usize],
            rig.rest[leg.foot as usize],
            contact,
            leg.bend,
            1.0,
        );
        let parent = sole_parent(pose, leg.body, leg.thigh, leg.shin);
        pose.rot[leg.foot as usize] = parent.inverse() * sole;
    }
}
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn interruption_carries_live_displacement_and_expires_on_time() {
        use crate::creatures::rogue_tests::animate_look;

        let (mut app, root) = animate_look(Look::of(CreatureModel::Human, 7), 2, |_| Vec3::ZERO);
        let lift = app
            .world()
            .get::<Rig>(root)
            .unwrap()
            .joint(J::Lift)
            .unwrap();
        let at = |app: &App| app.world().get::<Transform>(lift).unwrap().translation;
        app.world_mut()
            .get_mut::<Anim>(root)
            .unwrap()
            .act(Move::Strike);
        for _ in 0..18 {
            app.update();
        }
        let before = at(&app);
        assert!(before.length() > 0.1);
        app.world_mut()
            .get_mut::<Anim>(root)
            .unwrap()
            .act(Move::Heavy);
        app.update();
        assert!(before.distance(at(&app)) < 0.04);
        // Interrupt a second time before the first transfer has released.
        let during = at(&app);
        app.world_mut()
            .get_mut::<Anim>(root)
            .unwrap()
            .cancel_action();
        app.update();
        assert!(during.distance(at(&app)) < 0.04);
        for _ in 0..9 {
            app.update();
        }
        assert_eq!(
            app.world().get::<Anim>(root).unwrap().transition.remaining,
            0.0
        );
        assert!(at(&app).length() < 0.04);
    }

    #[test]
    fn interruption_follows_elapsed_time_and_releases_by_the_cue() {
        for hz in [30, 50, 60, 120] {
            let mut blend = Transition::default();
            blend.begin(None);
            let mut value = 0.0;
            for tick in 1..=hz {
                let step = blend.advance(1.0 / hz as f32);
                value += (1.0 - value) * step;
                let expected = ease(tick as f32 / hz as f32 / 0.14);
                assert!((value - expected).abs() < 1e-5);
            }
            assert_eq!(value, 1.0);
        }
        let mut blend = Transition::default();
        blend.begin(Some(Move::Heavy));
        assert!(blend.advance(0.04) > 0.0);
        blend.begin(Some(Move::Jump));
        assert_eq!(blend.advance(0.0), 0.0);
        assert_eq!(
            blend.advance(Move::Jump.duration() * Move::Jump.impact()),
            1.0
        );
    }

    #[test]
    fn death_entry_releases_the_actually_presented_joint_pose_without_a_snap() {
        use crate::creatures::rogue_tests::animate_look;

        let mut violations = Vec::new();
        let mut peak_angle = 0.0_f32;
        let mut peak_offset = 0.0_f32;
        for model in [
            CreatureModel::Quagga,
            CreatureModel::BlackUnicorn,
            CreatureModel::Emu,
            CreatureModel::Jabberwock,
            CreatureModel::Yeti,
            CreatureModel::Human,
        ] {
            for motion in [
                DeathMotion::Collapse,
                DeathMotion::Stagger,
                DeathMotion::Dramatic,
            ] {
                for (preroll, impact_delay) in [(false, 0.0), (true, 0.0), (false, 0.12)] {
                    let (mut app, root) = animate_look(Look::of(model, 42), 8, |_| Vec3::ZERO);
                    let action = Move::Strike;
                    app.world_mut().get_mut::<Anim>(root).unwrap().act(action);
                    // Let the actual published pose settle into the attack,
                    // then freeze its last frame at contact, not at rest.
                    for _ in 0..12 {
                        app.update();
                    }
                    app.world_mut().get_mut::<Anim>(root).unwrap().action =
                        Some((action, action.impact() - 0.016 / action.duration()));
                    app.update();
                    let sample = |app: &App| {
                        let rig = app.world().get::<Rig>(root).unwrap();
                        rig.joints.map(|entity| {
                            entity.and_then(|id| app.world().get::<Transform>(id).copied())
                        })
                    };
                    let before = sample(&app);
                    {
                        let mut anim = app.world_mut().get_mut::<Anim>(root).unwrap();
                        anim.start_death(motion, preroll);
                        anim.death_entry.as_mut().unwrap().impact_delay = impact_delay;
                        anim.dead = anim
                            .dead
                            .map(|phase| phase - impact_delay / DeathMotion::Collapse.duration());
                    }
                    app.update();
                    let after = sample(&app);
                    let (angle, joint) = before
                        .iter()
                        .zip(after)
                        .enumerate()
                        .filter_map(|(joint, (a, b))| {
                            Some((a.as_ref()?.rotation.angle_between(b?.rotation), joint))
                        })
                        .max_by(|a, b| a.0.total_cmp(&b.0))
                        .unwrap();
                    let offset = before
                        .iter()
                        .zip(after)
                        .filter_map(|(a, b)| Some(a.as_ref()?.translation.distance(b?.translation)))
                        .fold(0.0_f32, f32::max);
                    // A single 16 ms frame must not retract the last
                    // attack pose or jump the body into its resting stance.
                    // Bound the visible local joint angle and displacement,
                    // not the eventual corpse orientation.
                    peak_angle = peak_angle.max(angle);
                    peak_offset = peak_offset.max(offset);
                    if angle > 0.25 || offset > 0.065 {
                        violations.push(format!("{model:?}/{motion:?} preroll={preroll} delay={impact_delay}: joint {joint} {angle:.3} rad, offset {offset:.3} m"));
                    }
                    assert!(app.world().get::<Anim>(root).unwrap().action.is_none());
                }
            }
        }
        eprintln!("entry peak {peak_angle:.3} rad, {peak_offset:.3} m across 54 actual cases");
        assert!(
            violations.is_empty(),
            "death entry snapped:\n{}",
            violations.join("\n")
        );
    }

    #[test]
    fn interrupted_death_preserves_delayed_impact_clock_and_corridor_facing() {
        use crate::creatures::rogue_tests::animate_look;

        for model in [
            CreatureModel::Quagga,
            CreatureModel::Emu,
            CreatureModel::Human,
        ] {
            let (mut app, root) = animate_look(Look::of(model, 42), 8, |_| Vec3::ZERO);
            let action = Move::Strike;
            app.world_mut().get_mut::<Anim>(root).unwrap().act(action);
            for _ in 0..12 {
                app.update();
            }
            app.world_mut().get_mut::<Anim>(root).unwrap().action =
                Some((action, action.impact() - 0.016 / action.duration()));
            app.update();
            let local_lift = |app: &App| {
                let anim = app.world().get::<Anim>(root).unwrap();
                let rig = app.world().get::<Rig>(root).unwrap();
                let lift = app
                    .world()
                    .get::<Transform>(rig.joint(J::Lift).unwrap())
                    .unwrap();
                let inverse = Quat::from_rotation_y(-anim.yaw);
                (
                    inverse * lift.rotation,
                    inverse * lift.translation,
                    anim.yaw,
                )
            };
            let (mut previous_rotation, mut previous_offset, initial_yaw) = local_lift(&app);
            let target = initial_yaw + 1.2;
            let after = 0.36;
            {
                let mut anim = app.world_mut().get_mut::<Anim>(root).unwrap();
                assert!(anim.die(true, after));
                anim.target_yaw = Some(target);
            }
            let mut reached_impact = false;
            let mut started_fall = false;
            let mut previous = app.world().get::<Anim>(root).unwrap().dead.unwrap();
            let mut elapsed = 0.0f32;
            for _ in 0..60 {
                app.update();
                elapsed += 0.016;
                let (rotation, offset, yaw) = local_lift(&app);
                let anim = app.world().get::<Anim>(root).unwrap();
                let phase = anim.dead.unwrap();
                let expect = anim.death_motion.advance(previous, 0.016);
                assert!((phase - expect).abs() < 0.0001, "{model:?} death clock");
                assert!(anim.action.is_none(), "death cannot restore the action");
                if !reached_impact && elapsed >= after {
                    reached_impact = true;
                    assert!(phase < 0.0, "corridor pre-roll still follows hit");
                }
                if !started_fall && phase >= 0.0 {
                    started_fall = true;
                    assert!(reached_impact);
                    assert!((yaw - target).abs() < 0.03, "{model:?} corridor facing");
                }
                // Separate visual facing from the local pose. The first
                // blended frame must not inherit the old world yaw as a bend.
                if elapsed <= 0.0161 {
                    assert!((yaw - initial_yaw).abs() > 0.1);
                    assert!(
                        previous_rotation.angle_between(rotation) < 0.10,
                        "{model:?} local lift snapped during corridor turn"
                    );
                }
                if phase <= 0.05 {
                    assert!(previous_rotation.angle_between(rotation) < 0.25);
                    assert!(previous_offset.distance(offset) < 0.065);
                }
                previous_rotation = rotation;
                previous_offset = offset;
                previous = phase;
            }
            let anim = app.world().get::<Anim>(root).unwrap();
            assert!(reached_impact && started_fall);
            assert_eq!(anim.transition.remaining, 0.0);
            assert!(anim.target_yaw.is_none());
        }
    }

    #[test]
    fn shared_death_entry_does_not_sink_into_floor_or_change_the_settled_pose() {
        use crate::creatures::rogue_tests::{animate_look, points_under};

        for model in [
            CreatureModel::Quagga,
            CreatureModel::Emu,
            CreatureModel::Human,
            CreatureModel::Jabberwock,
        ] {
            for motion in [
                DeathMotion::Collapse,
                DeathMotion::Stagger,
                DeathMotion::Dramatic,
            ] {
                let look = Look::of(model, 42);
                let (mut app, root) = animate_look(look.clone(), 8, |_| Vec3::ZERO);
                let (mut plain, plain_root) = animate_look(look, 8, |_| Vec3::ZERO);
                let action = Move::Strike;
                app.world_mut().get_mut::<Anim>(root).unwrap().act(action);
                for _ in 0..12 {
                    app.update();
                    plain.update();
                }
                app.world_mut().get_mut::<Anim>(root).unwrap().action =
                    Some((action, action.impact() - 0.016 / action.duration()));
                app.update();
                plain.update();

                let floor = |app: &App, root| {
                    let world = app.world();
                    let rig = world.get::<Rig>(root).unwrap();
                    let lift = rig.joint(J::Lift).unwrap();
                    let frame = world.get::<Transform>(lift).unwrap().compute_affine();
                    points_under(world, world.resource::<Assets<Mesh>>(), lift)
                        .into_iter()
                        .map(|point| frame.transform_point3(point).y / rig.scale)
                        .fold(f32::INFINITY, f32::min)
                };
                let live_floor = floor(&app, root);
                let resting_floor = floor(&plain, plain_root);
                assert!(live_floor.is_finite() && resting_floor.is_finite());
                app.world_mut()
                    .get_mut::<Anim>(root)
                    .unwrap()
                    .preview_death(motion);
                plain
                    .world_mut()
                    .get_mut::<Anim>(plain_root)
                    .unwrap()
                    .preview_death(motion);
                for frame in 1..=16 {
                    app.update();
                    plain.update();
                    if [1, 4, 8, 12, 16].contains(&frame) {
                        let actual = floor(&app, root);
                        let authored = floor(&plain, plain_root);
                        // Both real endpoints can have a small existing
                        // artistic floor overlap. Only reject an additional
                        // burial introduced by the transition itself.
                        assert!(
                            actual >= live_floor.min(authored) - 0.045,
                            "{model:?}/{motion:?} frame {frame}: transfer {actual:.3}, live {live_floor:.3}, authored {authored:.3}"
                        );
                    }
                }
                assert_eq!(
                    app.world().get::<Anim>(root).unwrap().transition.remaining,
                    0.0
                );
                for (app, root) in [(&mut app, root), (&mut plain, plain_root)] {
                    app.world_mut().get_mut::<Anim>(root).unwrap().dead = Some(1.0);
                    app.update();
                }
                let sample = |app: &App, root| {
                    let world = app.world();
                    world
                        .get::<Rig>(root)
                        .unwrap()
                        .joints
                        .map(|entity| entity.and_then(|id| world.get::<Transform>(id).copied()))
                };
                for (index, (a, b)) in sample(&app, root)
                    .into_iter()
                    .zip(sample(&plain, plain_root))
                    .enumerate()
                {
                    if let (Some(a), Some(b)) = (a, b) {
                        assert!(
                            a.translation.distance(b.translation) < 0.001
                                && (a.rotation.abs_diff_eq(b.rotation, 1e-5)
                                    || a.rotation.abs_diff_eq(-b.rotation, 1e-5)),
                            "{model:?}/{motion:?}: settled joint {index} changed: {a:?} vs {b:?}"
                        );
                    }
                }
            }
        }
    }
}
