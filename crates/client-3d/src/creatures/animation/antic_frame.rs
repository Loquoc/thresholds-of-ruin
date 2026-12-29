use super::*;

/// Replay the last sample during a short release without storing a pose per mob.
/// Each trick has at most one spinning axis, including the Aquator's combined yaw.
#[derive(Clone, Copy, Default)]
pub(in super::super) struct AnticFrame {
    pub(super) time: f32,
    pub(super) gag: u32,
    pub(super) progress: f32,
    weight: f32,
    root: Option<Entity>,
    release: f32,
    angle: f32,
    max_step: f32,
}

impl AnticFrame {
    pub(super) fn new(time: f32, gag: u32, progress: f32, weight: f32) -> Self {
        Self {
            time,
            gag,
            progress,
            weight,
            max_step: f32::INFINITY,
            ..Self::default()
        }
    }

    pub(super) fn weight(self) -> f32 {
        self.weight * (1.0 - ease(self.release))
    }

    /// Never scale an accumulated turn count. During entry, approach the
    /// current phase at a bounded speed. On exit, unwind only the residual arc.
    pub(super) fn spin(&mut self, turns: f32) -> f32 {
        if self.release == 0.0 {
            let target = spins(self.progress, turns);
            let delta = wrap(target - self.angle);
            self.angle = if delta.abs() <= self.max_step {
                wrap(target)
            } else {
                wrap(self.angle + self.max_step.copysign(delta))
            };
        }
        self.angle * (1.0 - ease(self.release))
    }
}

fn wrap(angle: f32) -> f32 {
    (angle + PI).rem_euclid(TAU) - PI
}

pub(super) fn apply(
    p: &mut Pose,
    rig: &Rig,
    a: &mut Anim,
    fun: f32,
    calm: f32,
    moving: bool,
    dt: f32,
) -> Option<(f32, f32)> {
    if fun == 0.0 && a.trick.is_none() {
        return None;
    }
    let root = rig.joint(J::Lift);
    let previous = a.trick.take().filter(|frame| frame.root == root);
    if a.quiet || a.dead.is_some() || rig.style.trailing_ghost() {
        return None;
    }
    let (w, gag, progress) = antic(a, rig);
    let strength = calm * fun;
    let weight = w * strength;
    if weight > 0.0 && gag == macarena::ID && macarena::eligible(rig, a) {
        return Some((progress, weight));
    }
    // Once interrupted, sit out the rest of this trick. Otherwise a brief
    // stop may replace a half-released lap with a different point on it.
    let prior = previous.filter(|old| old.gag == gag);
    let mut frame = if weight > 0.0
        && !moving
        && a.action.is_none()
        && prior.is_none_or(|old| old.release == 0.0)
    {
        let mut frame = AnticFrame::new(a.time, gag, progress, weight);
        frame.root = root;
        // Full-strength studies can start on any frame. A live client
        // may become bored halfway through a lap, with almost zero weight.
        if strength < 1.0 || prior.is_some() {
            frame.angle = prior.map_or(0.0, |old| old.angle);
            // The solver caps dt at 50 ms, but turns follow the clip clock.
            let elapsed = prior.map_or(dt, |old| (a.time - old.time).max(0.0));
            frame.max_step = 16.0 * elapsed * strength;
        }
        frame
    } else {
        let mut frame = previous?;
        frame.max_step = 0.0;
        frame.release = (frame.release + dt / 0.25).max((a.time - frame.time) / 0.25);
        if frame.release >= 1.0 {
            if fun > 0.0 && w > 0.0 && frame.gag == gag {
                frame.release = 1.0;
                a.trick = Some(frame);
            }
            return None;
        }
        frame
    };
    p.with_gesture_leg_support(rig, |p| {
        if frame.gag == 2
            && rig.plan == Plan::Biped
            && rig.humanoid.is_some_and(|body| body.bust.is_some())
            && rig.style != Style::Zombie
        {
            flirt(p, rig, a, &frame);
        } else if !rogue::antics(p, rig, &mut frame) {
            antics(p, rig, &mut frame);
        }
    });
    a.trick = Some(frame);
    None
}
