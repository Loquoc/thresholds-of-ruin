use super::surface::pigment_edge;
use super::*;
use crate::creatures::animation::ease;

/// A banded snake: a smooth tapering body laid along a travelling wave, a
/// wedge-shaped head with a jaw, and a tongue that flickers.
pub(super) fn serpent(kit: &mut Kit, lift: Entity, look: &Look) {
    let l = look.clone();
    let rattler = l.style == Style::Rattlesnake;
    let rest = snake_rest_pose(l.style);
    let trunk_count = if rattler { SNAKE - 3 } else { SNAKE };
    let radii: Vec<_> = (0..trunk_count)
        .map(|i| {
            let r = snake_segment_radius(i);
            Vec2::new(r, r * 0.75)
        })
        .collect();
    for (i, transform) in rest.into_iter().enumerate() {
        let e = kit.commands.spawn((transform, Visibility::default())).id();
        if i == 0 || i >= trunk_count {
            let model = kit.part(&format!("seg{i}"), |p| {
                if i == 0 {
                    serpent_skull(p, &l);
                } else {
                    // The warning rattle retains its own rigid articulated
                    // rings rather than distorting with the body skin.
                    let k = (i - trunk_count) as f32;
                    let tone = Vec3::new(0.86, 0.74, 0.5) * (1.0 - 0.06 * k);
                    for ring in 0..3 {
                        let z = (ring as f32 - 1.0) * 0.022;
                        p.satin.blob(
                            Vec3::new(0.0, 0.0, z),
                            Vec3::new(0.034 - k * 0.004, 0.026 - k * 0.003, 0.016),
                            ring,
                            0.0,
                            tone * (0.9 + 0.05 * ring as f32),
                        );
                    }
                }
            });
            kit.commands.entity(e).with_children(|p| model.attach(p));
        } else {
            // Local picking still follows the actual presented bands; the
            // combined deforming mesh has deliberately loose culling bounds.
            let r = radii[i];
            let depth = if i + 1 == trunk_count {
                SNAKE_LINK_LENGTH
            } else {
                SNAKE_LINK_LENGTH * 0.60
            };
            kit.commands.entity(e).insert((
                bevy::camera::primitives::Aabb {
                    center: Vec3::ZERO.into(),
                    half_extents: Vec3::new(r.x, r.y, depth).into(),
                },
                crate::picking::AuthoredPickBounds,
            ));
        }
        kit.commands.entity(lift).add_child(e);
        kit.rig.segments.push(e);
    }
    // The same neutral path and taper that define the animated bone chain
    // generate one closed, smoothly skinned surface and continuous pigment.
    let tail = if rattler {
        Vec2::new(0.020, 0.015)
    } else {
        Vec2::splat(0.0025)
    };
    let skin = super::chain_skin::ChainSkin::new(
        &rest[..trunk_count],
        &radii,
        if rattler { 0.050 } else { 0.042 },
        tail,
        |spine, radial| snake_hide(&l, spine, radial.x, radial.y),
    );
    let model = kit.part_prepared(
        "continuous-trunk",
        |p| skin.emit(&mut p.satin),
        |mesh| skin.bind(mesh),
    );
    let joints = kit.rig.segments[..trunk_count].to_vec();
    let reach = 0.95 + SNAKE as f32 * SNAKE_LINK_LENGTH;
    skin.attach(kit, lift, &joints, model, reach);
    // The tongue rides on the head and flicks out now and then.
    let head = kit.rig.segments[0];
    let dimensions = super::anatomy::SerpentHead::resolve(l.style);
    let jaw = kit.joint(J::Jaw, head, dimensions.hinge(), "jaw", |p| {
        serpent_jaw(p, &l);
    });
    let fangs = kit.joint(J::Fangs, head, dimensions.fangs(), "fangs", |p| {
        p.set_transform(Affine3A::from_scale(dimensions.scale));
        beast_parts::FangArc {
            frame: Transform::from_xyz(0.0, 0.0, -1.3f32.cos() * 0.11)
                .with_rotation(Quat::from_rotation_x(FRAC_PI_2)),
            half_width: 0.059,
            rise: 0.11,
            depth: 0.0,
            growth: Vec3::Z,
            length: if l.style == Style::Rattlesnake {
                0.08
            } else {
                0.058
            },
            radius: 0.008,
            count: 2,
        }
        .emit(&mut p.matte, BONE);
    });
    kit.commands.entity(fangs).insert(
        Transform::from_translation(dimensions.fangs()).with_rotation(snake_fang_rotation(0.02)),
    );
    let tongue = kit.part("tongue", |p| {
        let red = Vec3::new(0.7, 0.12, 0.12);
        p.matte.prism(
            Vec3::ZERO,
            Vec3::new(0.0, 0.0, 0.08),
            0.006,
            0.005,
            4,
            red,
            0.0,
        );
        for side in [-1.0f32, 1.0] {
            p.matte.prism(
                Vec3::new(0.0, 0.0, 0.08),
                Vec3::new(side * 0.015, 0.0, 0.11),
                0.004,
                0.0,
                3,
                red,
                0.0,
            );
        }
    });
    let e = kit
        .commands
        .spawn((
            Transform::from_translation(dimensions.tongue()).with_scale(Vec3::new(1.0, 1.0, 0.01)),
            Visibility::default(),
        ))
        .id();
    kit.commands.entity(e).with_children(|p| tongue.attach(p));
    kit.commands.entity(jaw).add_child(e);
    kit.rig.joints[J::Snout as usize] = Some(e);
    kit.rig.rest[J::Snout as usize] = dimensions.tongue();
}

/// A body material coordinate measured along the animated chain. Local +Z
/// points toward the head, opposite increasing segment indices.
#[cfg(test)]
fn snake_skin_coordinate(index: usize, local_z: f32) -> f32 {
    index as f32 * SNAKE_LINK_LENGTH - local_z
}

fn diamond_distance(spine: f32, across: f32, period: f32) -> f32 {
    let center = (spine + period * 0.5).rem_euclid(period) - period * 0.5;
    across.abs() / 0.85 + center.abs() / (period * 0.45)
}

fn snake_hide(l: &Look, spine: f32, across: f32, up: f32) -> Vec3 {
    let dorsal = if l.style == Style::Rattlesnake {
        let diamond = diamond_distance(spine, across, 3.0 * SNAKE_LINK_LENGTH);
        let mask = pigment_edge(up, -0.05, 0.14);
        l.skin
            .lerp(l.cloth, mask * (1.0 - pigment_edge(diamond, 0.95, 0.10)))
            .lerp(
                Vec3::new(0.24, 0.17, 0.1),
                mask * (1.0 - pigment_edge(diamond, 0.75, 0.10)),
            )
    } else {
        let phase = (spine / SNAKE_LINK_LENGTH - 0.5) * TAU / 4.0;
        let band = pigment_edge(-phase.cos(), 0.0, 0.22);
        let diamond = diamond_distance(spine, across, 2.0 * SNAKE_LINK_LENGTH);
        l.skin.lerp(l.cloth, band).lerp(
            l.skin * 0.68,
            pigment_edge(up, 0.35, 0.12) * (1.0 - pigment_edge(diamond, 1.0, 0.15)),
        )
    };
    snake_underside(l, dorsal, up)
}

/// Continue the pale ventral strip across independently hinged pieces.
/// Side-facing scales retain their dorsal pigment rather than forming a lip.
fn snake_underside(l: &Look, dorsal: Vec3, up: f32) -> Vec3 {
    dorsal.lerp(l.trim, pigment_edge(-up, 0.25, 0.12))
}

#[cfg(test)]
mod skin_tests {
    use super::*;

    #[test]
    fn serpent_pigment_agrees_where_neighbouring_bands_overlap() {
        for model in [CreatureModel::Snake, CreatureModel::Rattlesnake] {
            let look = Look::of(model, 42);
            for i in 1..SNAKE - 4 {
                for offset in [-0.04, -0.034, -0.028] {
                    let a = snake_skin_coordinate(i, offset);
                    let b = snake_skin_coordinate(i + 1, offset + SNAKE_LINK_LENGTH);
                    for across in [0.0, 0.35, 0.75] {
                        for up in [-1.0, -0.25, 0.0, 0.5, 1.0] {
                            assert!(
                                snake_hide(&look, a, across, up)
                                    .distance(snake_hide(&look, b, across, up))
                                    < 0.00001
                            );
                        }
                    }
                }
            }
            // The palette still includes the pale underside and distinctive
            // back markings, with no abrupt switch at the belly edge.
            assert_eq!(snake_hide(&look, 0.0, 0.0, -1.0), look.trim);
            let dorsal = snake_hide(&look, 0.0, 0.0, 1.0);
            assert!(dorsal.distance(look.skin) > 0.05);
            assert!(
                snake_hide(&look, 0.0, 0.2, -0.249).distance(snake_hide(&look, 0.0, 0.2, -0.251))
                    < 0.05
            );
        }
    }
}

/// Both snakes share a broad sculpted skull, seated eyes and a separate jaw.
/// The pit viper adds broad rear cheek masses; ornamental size cannot stand in
/// for the head itself. Teeth reuse the same mouth-frame rows as other beasts.
pub(super) fn serpent_skull(p: &mut Parts, l: &Look) {
    use crate::sdf::{Sculpt, Shape::*};
    let dimensions = super::anatomy::SerpentHead::resolve(l.style);
    p.set_transform(Affine3A::from_scale(dimensions.scale));
    let mut skull = Sculpt::default();
    skull
        .add(
            Ellipsoid(Vec3::new(0.0, 0.02, 0.005), Vec3::new(0.095, 0.07, 0.115)),
            0.0,
        )
        .add(
            Ellipsoid(Vec3::new(0.0, 0.005, 0.13), Vec3::new(0.074, 0.043, 0.09)),
            0.025,
        );
    for side in [-1.0f32, 1.0] {
        if l.style == Style::Rattlesnake {
            skull.add(
                Ellipsoid(
                    Vec3::new(side * 0.055, 0.002, -0.025),
                    Vec3::new(0.05, 0.052, 0.075),
                ),
                0.015,
            );
        }
        skull.add(
            Ellipsoid(
                Vec3::new(side * 0.06, 0.052, 0.075),
                Vec3::new(0.03, 0.025, 0.045),
            ),
            0.018,
        );
    }
    skull.carve(Beyond(Vec3::NEG_Y, 0.018), 0.0);
    let eyes = animal_eye_sockets(
        &mut skull,
        Vec3::new(0.0, 0.036, 0.09),
        0.078,
        0.022,
        Vec3::new(0.84, 0.10, 0.54),
    );
    let nostrils = super::muzzle_parts::PairedRecess::seat(
        &mut skull,
        Vec3::new(0.0, 0.014, 0.26),
        0.032,
        Vec3::new(0.009, 0.0075, 0.012),
    );
    skull.mesh(
        &mut p.chitin,
        Vec3::new(-0.13, -0.022, -0.13),
        Vec3::new(0.13, 0.125, 0.23),
        0.005,
        &|at, normal| {
            if at.y < -0.014 && normal.y < -0.35 && at.z > 0.025 {
                return Vec3::new(0.42, 0.085, 0.11);
            }
            // Carry the eye line back across the cheek. Restrict the mouth
            // pigment to the palate so it cannot bleed into the eye socket.
            let x = at.x.abs();
            let taper = ease((0.13 - at.z) / 0.05);
            let stripe = (at.y - 0.014 - 0.22 * at.z).abs();
            let mask = ease((x - 0.045) / 0.024) * taper;
            let dark = l.skin * Vec3::new(0.34, 0.26, 0.24);
            let edge = l.skin.lerp(l.trim, mask * ease((0.032 - stripe) / 0.009));
            let cheek = edge
                .lerp(dark, mask * ease((0.019 - stripe) / 0.008))
                .lerp(DARK, nostrils.coverage(at));
            if l.style != Style::Rattlesnake || at.y <= 0.035 {
                return cheek;
            }
            // Repeat the dorsal diamonds on the broad crown, where the
            // elevated camera still sees them during a strike.
            let diamond = x / 0.053 + (at.z - 0.006).abs() / 0.088;
            let rim = cheek.lerp(l.cloth, ease((1.1 - diamond) / 0.19));
            rim.lerp(Vec3::new(0.24, 0.17, 0.1), ease((0.84 - diamond) / 0.18))
        },
    );
    animal_eyes(p, eyes, 0.022, Vec3::new(0.86, 0.57, 0.1), l.skin, None);
    let frame =
        Transform::from_xyz(0.0, -0.016, 0.055).with_rotation(Quat::from_rotation_x(FRAC_PI_2));
    beast_parts::FangArc {
        frame,
        half_width: 0.068,
        rise: 0.11,
        depth: 0.0,
        growth: Vec3::Z,
        length: 0.027,
        radius: 0.004,
        count: 7,
    }
    .emit(&mut p.stone, BONE);
}

pub(super) fn serpent_jaw(p: &mut Parts, l: &Look) {
    use crate::sdf::{Sculpt, Shape::*};
    let dimensions = super::anatomy::SerpentHead::resolve(l.style);
    p.set_transform(
        Affine3A::from_translation(-dimensions.hinge()) * Affine3A::from_scale(dimensions.scale),
    );
    let mut jaw = Sculpt::default();
    // Give the jaw a flat bite surface that meets the palate instead
    // of leaving a wedge of exposed red and folded fang at rest.
    jaw.add(
        Ellipsoid(
            Vec3::new(0.0, -0.028, 0.085),
            Vec3::new(0.076, 0.031, 0.132),
        ),
        0.0,
    )
    .carve(Beyond(Vec3::Y, -0.016), 0.0);
    jaw.mesh(
        &mut p.chitin,
        Vec3::new(-0.083, -0.066, -0.055),
        Vec3::new(0.083, -0.01, 0.225),
        0.005,
        &|at, normal| {
            let inner = ease((at.y + 0.024) / 0.008) * ease((normal.y - 0.3) / 0.6);
            snake_underside(l, l.skin, normal.y).lerp(Vec3::new(0.48, 0.10, 0.14), inner)
        },
    );
}

/// Segments in a snake's body.
pub(in crate::creatures) const SNAKE: usize = 20;
pub(in crate::creatures) const SNAKE_WARNING_LIFT: f32 = 0.16;
const SNAKE_LINK_LENGTH: f32 = 0.068;

/// Horizontal radius shared by the tapered mesh and its floor placement.
/// Body sections are three quarters as high as they are wide; the separately
/// sculpted head has its own low jaw profile.
pub(in crate::creatures) fn snake_segment_radius(index: usize) -> f32 {
    if index == 0 {
        0.08
    } else {
        let fraction = index as f32 / SNAKE as f32;
        0.093 * (1.0 - fraction).powf(0.72) + 0.005
    }
}

/// Clearance under a body band follows the same taper as its geometry.
/// The separate sculpted skull has a deeper jaw than a body band's ellipse.
pub(in crate::creatures) fn snake_ground_height(index: usize, roll: f32, style: Style) -> f32 {
    if index == 0 {
        super::anatomy::SerpentHead::resolve(style).ground(roll)
    } else {
        let radius = snake_segment_radius(index);
        radius * (roll.sin().powi(2) + (0.75 * roll.cos()).powi(2)).sqrt() + 0.003
    }
}

/// A fixed-length band step shared by the live and settling paths.
/// Approach support heights gradually enough to retain a horizontal heading.
pub(in crate::creatures) fn snake_link(dy: f32, yaw: f32) -> Vec3 {
    let dy = dy.clamp(-0.06, 0.06);
    let horizontal = (SNAKE_LINK_LENGTH.powi(2) - dy * dy).max(0.0).sqrt();
    Vec3::new(-yaw.sin() * horizontal, dy, -yaw.cos() * horizontal)
}

pub(in crate::creatures) fn snake_fang_rotation(gape: f32) -> Quat {
    Quat::from_rotation_x(-FRAC_PI_2 * (1.0 - (gape / 0.72).clamp(0.0, 1.0)))
}

/// Present the same spine path in the generated rest pose and during animation.
#[derive(Default)]
pub(in crate::creatures) struct SnakeLivePath {
    pub wave: f32,
    pub speed: f32,
    pub neck_lift: f32,
    pub warning: f32,
    pub calm: f32,
    pub idle_phase: f32,
    pub gather: f32,
    pub strike: f32,
}

impl SnakeLivePath {
    pub fn points(self, style: Style, n: usize) -> impl Iterator<Item = Vec3> {
        let wave = self.wave;
        let raised = self.neck_lift;
        let travelling = ease(self.speed * 3.0);
        // Store the strike's reach in two opposing bends. Tightening the S
        // draws the head back, then straightening it leaves the tail braced.
        let bend = 0.74 + 0.20 * self.gather - 0.54 * self.strike;
        let mirror = if style == Style::Rattlesnake {
            1.0
        } else {
            -1.0
        };
        let head = Vec3::new(
            0.018 * wave.sin() * self.speed,
            snake_ground_height(0, 0.0, style) + raised,
            0.6 - 0.09 * self.gather + 0.24 * self.strike,
        );
        (0..n).scan(head, move |at, i| {
            if i > 0 {
                let f = i as f32;
                let front = (1.0 - f / 7.0).max(0.0);
                let idle = (self.idle_phase - f * 0.24).sin() * 0.003 * self.calm;
                let tail_lift = (f + 4.0 - n as f32).max(0.0) * 0.04 * self.warning;
                let y =
                    snake_ground_height(i, 0.0, style) + raised * ease(front) + idle + tail_lift;
                let dy = y - at.y;
                // Keep the first link aimed forward and ease the ends of the
                // bend into the neck and tail. The travelling wave takes over
                // continuously as the animal starts moving.
                let braced = match i {
                    1 => 0.0,
                    _ if i == 2 || i + 1 == SNAKE => 0.5,
                    _ => ((f - 2.0) * std::f32::consts::TAU / (SNAKE - 3) as f32).cos(),
                } * bend
                    * mirror;
                let slither = (wave - f * 0.42).sin() * 0.58 * (0.75 + 0.25 * f / n as f32);
                let yaw = braced + (slither - braced) * travelling;
                *at += snake_link(dy, yaw);
            }
            Some(*at)
        })
    }
}

/// Segment nodes are independent children of the lift. Assemble a neutral
/// body immediately instead of leaving every band at the origin until posing.
fn snake_rest_pose(style: Style) -> [Transform; SNAKE] {
    let warning = f32::from(u8::from(style == Style::Rattlesnake));
    let path = SnakeLivePath {
        warning,
        neck_lift: SNAKE_WARNING_LIFT * warning,
        ..Default::default()
    };
    let mut points = [Vec3::ZERO; SNAKE];
    for (point, at) in points.iter_mut().zip(path.points(style, SNAKE)) {
        *point = at;
    }
    std::array::from_fn(|i| {
        // Like the live pose, keep a forward-looking skull on the raised neck.
        let tangent = points[i.saturating_sub(1)] - points[(i + 1).min(SNAKE - 1)];
        let direction = if i == 0 { tangent.with_y(0.0) } else { tangent }.normalize_or(Vec3::Z);
        Transform::from_translation(points[i])
            .with_rotation(Quat::from_rotation_arc(Vec3::Z, direction))
    })
}
