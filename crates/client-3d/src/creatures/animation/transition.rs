//! Short transfers between interrupted upper-body clips. Read back the displayed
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

    pub(super) fn apply(
        &mut self,
        rig: &Rig,
        pose: &mut Pose,
        elapsed: f32,
        joints: &Query<&mut Transform, Without<Rig>>,
    ) {
        let torso = rig.joint(J::Torso);
        if self.torso != torso {
            self.torso = torso;
            self.remaining = 0.0;
        }
        if self.remaining == 0.0 || torso.is_none() {
            return;
        }
        let weight = self.advance(elapsed);
        if weight >= 1.0 {
            return;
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
        ] {
            let Some(previous) = rig.joint(joint).and_then(|id| joints.get(id).ok()) else {
                continue;
            };
            let i = joint as usize;
            pose.rot[i] = previous.rotation.slerp(pose.rot[i], weight);
            pose.off[i] = (previous.translation - rig.rest[i]).lerp(pose.off[i], weight);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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
