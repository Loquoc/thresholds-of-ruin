//! Shared motion for the ghost's free linen and vapor. The fitted cloth
//! keeps its existing attachment; two soft links carry the free end.
use super::*;
use bevy::render::mesh::VertexAttributeValues;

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
    let turn = a.target_yaw.map_or(0.0, |goal| {
        ((goal - a.yaw + PI).rem_euclid(TAU) - PI).clamp(-1.0, 1.0)
    }) * live;
    for piece in cloth {
        let [_, middle, tip] = piece.links;
        let (travel, lateral, ripple, rates) = match piece.flow {
            Flow::Train => ([0.23, 0.29], [0.32, 0.50], [0.034, 0.088], [9.0, 4.5]),
            Flow::Veil => ([0.19, 0.17], [0.17, 0.22], [0.019, 0.043], [10.0, 6.0]),
        };
        for (i, bone) in [middle, tip].into_iter().enumerate() {
            let sway = (a.time * 2.55 + a.seed - i as f32 * 0.86).sin() * live;
            let pitch = forward * travel[i] + sway * ripple[i] * 0.48;
            let roll = turn * lateral[i] + sway * ripple[i];
            let target = Quat::from_rotation_x(pitch) * Quat::from_rotation_z(roll);
            if let Ok(mut joint) = joints.get_mut(bone) {
                let following = joint.rotation.slerp(target, 1.0 - (-dt * rates[i]).exp());
                super::animation::publication::rotation(&mut joint, following);
            }
        }
    }
}
