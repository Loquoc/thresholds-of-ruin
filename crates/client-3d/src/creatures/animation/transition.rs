//! Short transfers between interrupted clips. Read back the displayed
//! local pose so repeated interruptions need no pose cache or per-actor allocation.
use super::*;

#[derive(Default)]
pub(in super::super) struct Transition {
    torso: Option<Entity>,
    remaining: f32,
    duration: f32,
}

impl Transition {
    pub(in super::super) fn begin(&mut self, next: Option<Move>) {
        const WINDOW: f32 = 0.14;
        self.duration = next.map_or(WINDOW, |m| WINDOW.min(m.impact() * m.duration()));
        self.remaining = self.duration;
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
) {
    let state = &mut anim.transition;
    let torso = rig.joint(J::Torso);
    if state.torso != torso {
        state.torso = torso;
        state.remaining = 0.0;
    }
    if state.remaining == 0.0 || torso.is_none() {
        return;
    }
    let weight = state.advance(elapsed);
    if weight >= 1.0 {
        return;
    }
    if rig.plan == Plan::Biped
        && !moving
        && anim.contacts.rig.is_none()
        && !rig.style.trailing_ghost()
    {
        release_step(rig, anim, pose, weight, joints);
    }
    for joint in [
        J::Torso,
        J::Head,
        J::ArmL,
        J::ForeL,
        J::HandL,
        J::ArmR,
        J::ForeR,
        J::HandR,
        J::BrowL,
        J::BrowR,
        J::Lids,
        J::CentaurSpear,
    ] {
        let Some(previous) = rig.joint(joint).and_then(|id| joints.get(id).ok()) else {
            continue;
        };
        let i = joint as usize;
        pose.rot[i] = previous.rotation.slerp(pose.rot[i], weight);
        pose.off[i] = (previous.translation - rig.rest[i]).lerp(pose.off[i], weight);
    }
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
        let travel = (to - from).with_y(0.0).length();
        // Lift a withdrawing foot slightly. The correction vanishes for a
        // planted ankle and at both ends of the transfer.
        from.lerp(to, weight) + Vec3::Y * (0.22 * travel * weight * (1.0 - weight))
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
}
