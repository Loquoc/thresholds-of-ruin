//! Shared motion for the ghost's free linen and vapor. The fitted cloth
//! keeps its existing attachment; two soft links carry the free end.
use super::*;
use bevy::mesh::VertexAttributeValues;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Flow {
    Train,
    Veil,
}

impl Flow {
    pub(super) fn pivots(self) -> [Vec3; 2] {
        match self {
            Self::Train => [Vec3::new(0.0, -0.13, -0.06), Vec3::new(0.0, -0.43, -0.20)],
            Self::Veil => [Vec3::new(0.0, 0.16, -0.20), Vec3::new(0.0, -0.07, -0.24)],
        }
    }

    fn weights(self, y: f32) -> [f32; 4] {
        let [first, last] = self.pivots();
        let (hold_above, free_below) = match self {
            Self::Train => (0.015, -0.70),
            Self::Veil => (0.26, -0.25),
        };
        let near = animation::ease((hold_above - y) / (hold_above - last.y));
        let far = animation::ease((first.y - y) / (first.y - free_below));
        [(1.0 - near) * (1.0 - far), near * (1.0 - far), far, 0.0]
    }

    pub(super) fn bind(self, mesh: &mut Mesh) {
        let Some(VertexAttributeValues::Float32x3(points)) =
            mesh.attribute(Mesh::ATTRIBUTE_POSITION)
        else {
            return;
        };
        let weights: Vec<_> = points.iter().map(|p| self.weights(p[1])).collect();
        let indices = vec![[0u16, 1, 2, 0]; weights.len()];
        mesh.insert_attribute(
            Mesh::ATTRIBUTE_JOINT_INDEX,
            VertexAttributeValues::Uint16x4(indices),
        );
        mesh.insert_attribute(Mesh::ATTRIBUTE_JOINT_WEIGHT, weights);
    }
}

pub(super) struct Cloth {
    pub(super) links: [Entity; 3],
    pub(super) flow: Flow,
}

/// Damp a small joint chain; the hem has more response and more inertia
/// than its root. Vertices stay on the shared GPU-skinned mesh, with no
/// per-frame heap allocations, CPU mesh mutation or material changes.
pub(super) fn swing(
    cloth: &[Cloth],
    a: &Anim,
    dt: f32,
    joints: &mut Query<&mut Transform, Without<Rig>>,
) {
    let live = 1.0 - animation::ease(a.death_fall());
    let forward = animation::ease(a.speed * 3.5) * live;
    // Rising draws the linen closer to the body; sinking lets it stream
    // further back. The fixed roots do not follow this pitch.
    let altitude = -a.ghost_climb * live * if a.ghost_climb > 0.0 { 0.65 } else { 1.0 };
    // The reach moves the visual lift, not the actor's world position.
    // Give the fabric that same beat before damping the free links.
    let reach = a.action.map_or(0.0, |(motion, phase)| {
        if motion == Move::SpectralTouch {
            animation::spectral_reach(phase) * live
        } else {
            0.0
        }
    });
    // Follow the body's damped locomotion bank. A target-facing adjustment
    // alone should not throw the train sideways during a stationary reach.
    let turn = a.ghost_bank * live;
    for piece in cloth {
        let [_, middle, tip] = piece.links;
        let (travel, touch, vertical, lateral, ripple, rates) = match piece.flow {
            Flow::Train => (
                [0.23, 0.29],
                [0.18, 0.32],
                [0.13, 0.22],
                [0.32, 0.50],
                [0.034, 0.088],
                [9.0, 4.5],
            ),
            Flow::Veil => (
                [0.19, 0.17],
                [0.05, 0.08],
                [0.045, 0.075],
                [0.17, 0.22],
                [0.019, 0.043],
                [10.0, 6.0],
            ),
        };
        for (i, bone) in [middle, tip].into_iter().enumerate() {
            let sway = (a.time * 2.55 + a.seed - i as f32 * 0.86).sin() * live;
            let travel_pitch = forward * travel[i];
            let touch_pitch = reach * touch[i];
            let vertical_pitch = altitude * vertical[i];
            let bend = travel_pitch + touch_pitch + vertical_pitch;
            let bend = if piece.flow == Flow::Train {
                // Several cues can bend the long train back at once. Keep the
                // strongest cue intact and let the others add follow-through
                // without folding the tip over. Rising still releases the bend.
                let leading = travel_pitch.max(touch_pitch).max(vertical_pitch);
                let rising = vertical_pitch.min(0.0);
                let overlap = bend - rising - leading;
                leading + overlap * 0.48 + rising
            } else {
                bend
            };
            let pitch = bend + sway * ripple[i] * 0.48;
            let roll = turn * lateral[i] + sway * ripple[i];
            let target = Quat::from_rotation_x(pitch) * Quat::from_rotation_z(roll);
            if let Ok(mut joint) = joints.get_mut(bone) {
                let following = joint.rotation.slerp(target, 1.0 - (-dt * rates[i]).exp());
                super::animation::publication::rotation(&mut joint, following);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy::ecs::system::SystemState;

    #[test]
    fn ghost_cloth_follows_glide_bank_but_not_a_stationary_aim() {
        for (flow, minimum_follow) in [(Flow::Train, 0.25), (Flow::Veil, 0.12)] {
            let mut world = World::new();
            let cloth = Cloth {
                links: [Vec3::ZERO, flow.pivots()[0], flow.pivots()[1]]
                    .map(|at| world.spawn(Transform::from_translation(at)).id()),
                flow,
            };
            let mut query = SystemState::<Query<&mut Transform, Without<Rig>>>::new(&mut world);
            let mut anim = Anim::new(42, Vec3::ZERO);
            let mut tip = |anim: &Anim| {
                for _ in 0..120 {
                    let mut joints = query.get_mut(&mut world).unwrap();
                    swing(std::slice::from_ref(&cloth), anim, 1.0 / 60.0, &mut joints);
                }
                world.get::<Transform>(cloth.links[2]).unwrap().rotation * Vec3::NEG_Y
            };

            let idle = tip(&anim);
            anim.target_yaw = Some(anim.yaw + 1.0);
            assert!(tip(&anim).abs_diff_eq(idle, 0.002));
            anim.target_yaw = None;
            anim.speed = 1.0;
            anim.ghost_bank = 0.8;
            assert!(tip(&anim).x > idle.x + minimum_follow);
            anim.ghost_bank = -0.8;
            assert!(tip(&anim).x < idle.x - minimum_follow);
            anim.speed = 0.0;
            anim.ghost_bank = 0.0;
            assert!(tip(&anim).abs_diff_eq(idle, 0.002));
        }
    }

    #[test]
    fn ghost_train_layers_reach_and_descent_without_a_sharp_fold() {
        let mut world = World::new();
        let beat = |travel: bool, reach: bool, descent: bool| {
            let mut anim = Anim::new(42, Vec3::ZERO);
            anim.speed = if travel { 1.0 } else { 0.0 };
            anim.ghost_climb = if descent { -1.0 } else { 0.0 };
            anim.action = reach.then_some((Move::SpectralTouch, Move::Strike.impact()));
            anim
        };
        let cases = [
            beat(false, false, false),
            beat(false, true, false),
            beat(true, true, false),
            beat(true, true, true),
        ];
        let cloth = cases.each_ref().map(|_| Cloth {
            links: [Vec3::ZERO, Flow::Train.pivots()[0], Flow::Train.pivots()[1]]
                .map(|at| world.spawn(Transform::from_translation(at)).id()),
            flow: Flow::Train,
        });
        let mut query = SystemState::<Query<&mut Transform, Without<Rig>>>::new(&mut world);
        for _ in 0..48 {
            let mut joints = query.get_mut(&mut world).unwrap();
            for (piece, anim) in cloth.iter().zip(&cases) {
                swing(std::slice::from_ref(piece), anim, 1.0 / 60.0, &mut joints);
            }
        }
        let pitch = cloth.each_ref().map(|p| {
            let direction = world.get::<Transform>(p.links[2]).unwrap().rotation * Vec3::NEG_Y;
            (-direction.z).atan2(-direction.y)
        });
        assert!(pitch[1] > pitch[0] + 0.25, "loses the reach: {pitch:?}");
        assert!(pitch[2] > pitch[1] + 0.08, "loses the travel: {pitch:?}");
        assert!(pitch[3] > pitch[2] + 0.06, "loses the descent: {pitch:?}");
        assert!(
            pitch[3] - pitch[0] < 0.65,
            "overlapping beats overfold the trailing link: {pitch:?}"
        );
    }

    #[test]
    fn spectral_touch_draws_the_train_back_without_moving_its_attachment() {
        let mut world = World::new();
        let mut chain = || {
            [Flow::Train, Flow::Veil].map(|flow| Cloth {
                links: [Vec3::ZERO, flow.pivots()[0], flow.pivots()[1]]
                    .map(|at| world.spawn(Transform::from_translation(at)).id()),
                flow,
            })
        };
        let resting = chain();
        let reaching = chain();
        let anchors = reaching
            .each_ref()
            .map(|piece| *world.get::<Transform>(piece.links[0]).unwrap());
        let mut query = SystemState::<Query<&mut Transform, Without<Rig>>>::new(&mut world);
        let mut control = Anim::new(42, Vec3::ZERO);
        let mut action = Anim::new(42, Vec3::ZERO);
        let mut step = |world: &mut World, frame: u32| {
            let dt = 1.0 / 60.0;
            let time = frame as f32 * dt;
            control.time = time;
            action.time = time;
            let progress = time / Move::SpectralTouch.duration();
            action.action = (progress < 1.0).then_some((Move::SpectralTouch, progress));
            let mut joints = query.get_mut(world).unwrap();
            swing(&resting, &control, dt, &mut joints);
            swing(&reaching, &action, dt, &mut joints);
        };
        let direction =
            |world: &World, entity| world.get::<Transform>(entity).unwrap().rotation * Vec3::NEG_Y;
        for frame in 0..25 {
            step(&mut world, frame);
        }
        let delta = [0, 1].map(|i| {
            direction(&world, reaching[i].links[2]).z - direction(&world, resting[i].links[2]).z
        });
        assert!(
            delta[0] < -0.065,
            "free hem did not trail the touch: {delta:?}"
        );
        assert!(
            delta[1] < -0.02 && delta[1] > delta[0],
            "veil follows more gently"
        );
        for frame in 25..135 {
            step(&mut world, frame);
        }
        for ((control, touched), attachment) in resting.iter().zip(&reaching).zip(anchors) {
            assert_eq!(
                *world.get::<Transform>(touched.links[0]).unwrap(),
                attachment
            );
            assert!(
                direction(&world, control.links[2]).distance(direction(&world, touched.links[2]))
                    < 0.012,
                "cloth did not settle to its idle sway"
            );
        }
    }
}
