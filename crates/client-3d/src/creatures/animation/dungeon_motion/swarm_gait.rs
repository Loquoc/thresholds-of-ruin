//! Distance-driven walkers share the contact solve. Airborne insects bank
//! on longer time cycles independently of their much faster wing strokes.
use super::*;

/// Stagger toe-off down each side, leaving touchdown and planted speed
/// unchanged. Beetles haul the front pair up high, spiders skim the ground
/// and driders carry the high abdomen with a measured rear-to-front ripple.
pub(super) fn swing(model: CreatureModel, i: usize, phase: f32, stride: f32) -> Vec3 {
    let pair = (i / 2) as f32;
    let (stance, height, splay) = match model {
        CreatureModel::Beetle => (0.59 + pair * 0.012, 0.159 - pair * 0.021, 0.36),
        CreatureModel::Spider => (0.59 + pair * 0.019, 0.074, 0.96),
        _ => (0.69 - pair * 0.028, 0.126, 0.51),
    };
    let (along, lift) = beast_step(phase, stance, stance / (0.9 * stride), height);
    let side = if i.is_multiple_of(2) { 1. } else { -1. };
    Vec3::new(side * splay * lift, lift, along)
}

pub(super) fn animate(p: &mut Pose, rig: &Rig, a: &Anim, weight: f32) {
    use CreatureModel::*;
    if weight <= 0. {
        return;
    }
    let yaw = Quat::from_rotation_y;
    let roll = Quat::from_rotation_z;
    let walk = a.walk;
    let shift = walk.sin() * weight;
    let bounce = (walk * 2.).cos() * weight;
    match rig.model {
        Drider => {
            // Ride above the platform, keeping the gaze level while the
            // open arms trail the alternating transfer of weight.
            p.r(
                J::Torso,
                roll(-0.103 * shift) * yaw(0.148 * shift) * bow(0.066 * weight),
            );
            p.r(
                J::Head,
                roll(0.076 * shift) * yaw(-0.13 * shift) * fwd(0.059 * weight),
            );
            for (side, arm, fore, s) in [
                (GripSide::Left, J::ArmL, J::ForeL, 1.),
                (GripSide::Right, J::ArmR, J::ForeR, -1.),
            ] {
                if a.free_grip(rig, side) {
                    p.r(
                        arm,
                        roll(s * (0.29 * weight - 0.063 * bounce)) * bow(0.17 * weight),
                    );
                    p.r(fore, fwd((0.35 + 0.11 * s * (walk - 0.64).sin()) * weight));
                }
            }
        }
        Beetle | Spider => {
            let beetle = rig.model == Beetle;
            if beetle {
                // A heavy nod on each tripod plant.
                p.r(J::Head, bow(0.15 * bounce) * roll(-0.11 * shift));
            } else {
                // Low profile, with short glances between successive plants.
                p.r(
                    J::Head,
                    bow(0.12 * weight) * yaw(0.19 * weight * (3. * walk.sin()).tanh()),
                );
            }
            for (jaw, s) in [(J::MandibleL, 1.), (J::MandibleR, -1.)] {
                p.r(
                    jaw,
                    yaw(s * if beetle {
                        0.13 * (weight - bounce)
                    } else {
                        0.085 * (weight + s * shift)
                    }),
                );
            }
        }
        Fly | Firefly => {
            let fly = rig.model == Fly;
            let beat = a.time * if fly { 6.2 } else { 2.83 } + a.seed;
            let bank = if fly {
                (2.6 * beat.sin()).tanh()
            } else {
                beat.sin()
            } * weight;
            let stroke = (2. * beat - 0.34).sin() * weight;
            let pitch = if fly {
                0.23 * weight + 0.065 * stroke
            } else {
                -0.18 * weight + 0.118 * stroke
            };
            // A fly darts on sharp banks, the firefly floats in broad arcs
            // with the lantern swinging behind the rising thorax.
            p.o(
                J::Body,
                Vec3::new(
                    if fly { 0.087 } else { 0.117 } * bank,
                    if fly { 0.04 } else { 0.104 } * stroke,
                    if fly { 0.105 } else { 0.038 } * stroke,
                ),
            );
            p.r(
                J::Body,
                roll(if fly { -0.39 } else { -0.22 } * bank) * bow(pitch),
            );
            p.r(J::Head, roll(0.16 * bank) * fwd(0.76 * pitch));
            p.r(
                J::Tail,
                yaw(0.28 * bank)
                    * bow(if fly {
                        -0.17 * weight
                    } else {
                        (0.32 + 0.27 * (beat * 2. - 1.4).sin()) * weight
                    }),
            );
            for (wing, s) in [(J::WingL, 1.), (J::WingR, -1.)] {
                p.r(wing, yaw(s * (0.22 * weight + 0.084 * s * bank)));
            }
            for (i, hip, knee, leg) in dungeon::legs(rig.model) {
                let trail = if fly {
                    0.69
                } else {
                    0.32 + 0.14 * (beat - i as f32 * 0.5).sin()
                };
                p.r(hip, bow(trail * weight) * roll(-leg.side * 0.14 * weight));
                p.r(knee, bow(0.21 * weight + 0.072 * stroke));
            }
        }
        _ => {}
    }
}

#[test]
fn dungeon_swarm_gaits_move_without_disturbing_planted_toes() {
    use CreatureModel::*;
    for model in [Beetle, Spider, Drider, Fly, Firefly] {
        let (_, rig, _, _) = crate::creatures::rogue_tests::spawn_one(&Look::of(model, 7));
        let sample = |t, weight| {
            let mut p = Pose::new();
            let mut a = Anim::new(7, Vec3::ZERO);
            a.walk = t;
            a.time = t;
            animate(&mut p, &rig, &a, weight);
            p
        };
        let rest = sample(0.3, 0.);
        assert_eq!(rest.rot, Pose::new().rot);
        assert_eq!(rest.off, Pose::new().off);
        let gait = sample(0.3, 1.);
        assert_ne!(gait.rot, sample(1.21, 1.).rot);
        if dungeon::airborne(model) {
            assert_ne!(gait.off[J::Body as usize], Vec3::ZERO);
        } else {
            for (i, hip, knee, _) in dungeon::legs(model) {
                for j in [hip, knee, J::Body, J::Hips, J::Lift] {
                    assert_eq!(gait.rot[j as usize], Quat::IDENTITY);
                    assert_eq!(gait.off[j as usize], Vec3::ZERO);
                }
                let step = swing(model, i, 0.46, rig.stride) - swing(model, i, 0.21, rig.stride);
                assert!(step.distance(Vec3::NEG_Z * 0.25 / (0.9 * rig.stride)) < 1e-5);
                assert!(swing(model, i, 0.83, rig.stride).y > 0.045);
            }
        }
    }
}
