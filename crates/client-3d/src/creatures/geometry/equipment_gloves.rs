//! Hand-local glove recipes and separate hollow forearm cuffs. Appearance is
//! cosmetic: these shapes do not encode protection or magical identification.
use super::*;
mod recipe;
use tor_protocol::livery::Livery;

#[derive(Clone, Copy)]
pub(in crate::creatures) struct Finish(GloveAppearance, Option<Livery>);

impl From<GloveAppearance> for Finish {
    fn from(appearance: GloveAppearance) -> Self {
        Self(appearance, None)
    }
}

impl From<(GloveAppearance, Option<Livery>)> for Finish {
    fn from((appearance, dye): (GloveAppearance, Option<Livery>)) -> Self {
        Self(appearance, dye)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum GloveAppearance {
    Old,
    Padded,
    Riding,
    Fencing,
}

impl GloveAppearance {
    pub(crate) const ALL: [Self; 4] = [Self::Old, Self::Padded, Self::Riding, Self::Fencing];
    pub(crate) const NAMES: [&'static str; 4] = [
        "old-gloves",
        "padded-gloves",
        "riding-gloves",
        "fencing-gloves",
    ];

    pub(crate) fn parse(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|kind| kind.name() == name)
    }

    pub(crate) const fn name(self) -> &'static str {
        Self::NAMES[self as usize]
    }

    pub(in crate::creatures) fn dyed_color(self, finish: Option<Livery>) -> Vec3 {
        self.dyed_color_or(finish.unwrap_or_default(), self.color())
    }

    pub(crate) fn dyed_color_or(self, dye: Livery, unmarked: Vec3) -> Vec3 {
        let pigment = match self {
            Self::Old | Self::Riding => dye.leather.or(dye.primary),
            Self::Padded => dye.primary.or(dye.leather),
            Self::Fencing => dye.secondary.or(dye.primary),
        };
        pigment.map_or(unmarked, insignia::rgb)
    }

    pub(crate) const fn color(self) -> Vec3 {
        recipe::resolve(self).color
    }
}

const THREAD: Vec3 = Vec3::new(0.67, 0.46, 0.23);
const GOLD: Vec3 = Vec3::new(0.76, 0.57, 0.25);

fn seam(b: &mut Builder, points: &[Vec3], width: f32, color: Vec3) {
    tube(b, points, &vec![(width, width); points.len()], color);
}

/// Replace the bare hand, rather than overlaying a second set of fingers.
/// Uses the existing palm, thumb and finger paths, preserving the grip socket
/// and free-hand articulation on bipeds and compatible non-humanoid hands.
/// `build` is the resolved anatomical hand scale, not a sex-specific recipe.
pub(in crate::creatures) fn emit_hand(
    p: &mut Parts,
    finish: impl Into<Finish>,
    at: Vec3,
    side: f32,
    build: f32,
    open: bool,
    clawed: bool,
) {
    let Finish(appearance, dye) = finish.into();
    let color = appearance.dyed_color(dye);
    let thread = dye.and_then(|f| f.trim).map_or(THREAD, insignia::rgb);
    let piping = dye.and_then(|f| f.primary).map_or(GOLD, insignia::rgb);
    if open {
        open_hand(p, at, side, build, color, clawed);
    } else {
        fist(p, at, side, build, color);
    }
    let point = |x: f32, y: f32, z: f32| at + Vec3::new(side * x, y, z) * build;
    match appearance {
        GloveAppearance::Old => {
            // Project every repair path onto the original palm before emitting
            // any trim, so crossing stitches do not fit to each other.
            let fitted = |yz: Vec2, relief: f32| {
                let direction = Vec3::X * side;
                let origin = at + Vec3::new(0.0, yz.x, yz.y) * build;
                p.matte
                    .outer_surface(origin, direction)
                    .expect("repair stitches stay over the glove palm")
                    + direction * (relief * build)
            };
            let repair: Vec<_> = (0..=16)
                .map(|i| {
                    let t = i as f32 / 8.0;
                    let yz = if t <= 1.0 {
                        Vec2::new(0.018, -0.025).lerp(Vec2::new(-0.003, 0.0), t)
                    } else {
                        Vec2::new(-0.003, 0.0).lerp(Vec2::new(-0.019, 0.026), t - 1.0)
                    };
                    fitted(yz, 0.0004)
                })
                .collect();
            let stitches: Vec<Vec<_>> = (0..6)
                .map(|i| {
                    let t = i as f32 / 5.0;
                    let center = Vec2::new(0.018 - t * 0.037, -0.025 + t * 0.051);
                    (0..=4)
                        .map(|j| {
                            fitted(
                                center + Vec2::new(0.004, 0.002) * (j as f32 / 2.0 - 1.0),
                                0.001,
                            )
                        })
                        .collect()
                })
                .collect();
            seam(&mut p.matte, &repair, 0.0015 * build, color * 0.63);
            for stitch in stitches {
                seam(&mut p.matte, &stitch, 0.0012 * build, thread);
            }
        }
        GloveAppearance::Padded => {
            // Fit palm and knuckle cells against the complete undecorated hand.
            // Finger surfaces, not the palm alone, support the outer knuckles;
            // no decoration may become another cell's support.
            let mut pads = Vec::with_capacity(13);
            for row in 0..3 {
                for col in 0..3 {
                    pads.push((
                        point(0.0, 0.022 - row as f32 * 0.022, (col as f32 - 1.0) * 0.023),
                        Vec3::new(0.009, 0.012, 0.012) * build,
                        color * (0.94 + row as f32 * 0.04),
                    ));
                }
            }
            for finger in 0..4 {
                pads.push((
                    point(0.0, -0.038, (1.5 - finger as f32) * 0.019),
                    Vec3::new(0.009, 0.014, 0.010) * build,
                    color * 0.84,
                ));
            }
            let direction = Vec3::X * side;
            for (center, radii, _) in &mut pads {
                *center = p
                    .matte
                    .outer_surface(*center - direction * (0.15 * build), direction)
                    .unwrap_or_else(|| panic!("padding lacks support at {center:?}, open={open} side={side} build={build}"))
                    - direction * (radii.x * 0.65);
            }
            for (center, radii, color) in pads {
                p.matte.blob(center, radii, 1, 0.0, color);
            }
        }
        GloveAppearance::Riding => {
            // A separate palm reinforcement remains inside the grip, and the
            // back has two long inset seams like the riding study.
            p.matte.blob(
                point(-0.026, 0.0, 0.0),
                Vec3::new(0.006, 0.033, 0.029) * build,
                2,
                0.0,
                color * 0.70,
            );
            for z in [-0.019, 0.019] {
                let path: Vec<_> = (0..=16)
                    .map(|i| {
                        let t = i as f32 / 8.0;
                        let yz = if t <= 1.0 {
                            Vec2::new(0.029, z * 0.7).lerp(Vec2::new(0.0, z), t)
                        } else {
                            Vec2::new(0.0, z).lerp(Vec2::new(-0.029, z), t - 1.0)
                        };
                        let direction = Vec3::X * side;
                        let origin = at + Vec3::new(0.0, yz.x, yz.y) * build;
                        p.matte
                            .outer_surface(origin, direction)
                            .expect("riding stitches stay over the glove palm")
                            + direction * (0.0005 * build)
                    })
                    .collect();
                seam(&mut p.matte, &path, 0.0014 * build, thread * 0.8);
            }
        }
        GloveAppearance::Fencing => {
            // Fine dorsal piping and a small gold stitch ornament. The hand
            // stays slim; the dramatic silhouette belongs to the flared cuff.
            for z in [-0.021, 0.021] {
                // Follow the actual open/closed palm, not nominal offsets that
                // float several millimetres above its curved dorsal surface.
                // Fine stations also keep the connecting chords seated.
                let path: Vec<_> = (0..=16)
                    .map(|i| {
                        let t = i as f32 / 8.0;
                        let yz = if t <= 1.0 {
                            Vec2::new(0.028, z * 0.7).lerp(Vec2::new(0.0, z), t)
                        } else {
                            Vec2::new(0.0, z).lerp(Vec2::new(-0.027, z), t - 1.0)
                        };
                        let direction = Vec3::X * side;
                        let origin = at + Vec3::new(0.0, yz.x, yz.y) * build;
                        p.matte
                            .outer_surface(origin, direction)
                            .expect("dorsal piping stays over the glove palm")
                            + direction * (0.0005 * build)
                    })
                    .collect();
                seam(&mut p.satin, &path, 0.001 * build, piping * 0.65);
            }
        }
    }
}

fn cuff_profile(appearance: GloveAppearance) -> [(f32, f32); 3] {
    recipe::resolve(appearance).cuff.profile
}

/// A support-relative opening transition. The anchor and everything below it
/// retain authored dimensions; only the open lip approaches the underlying layer.
#[derive(Clone, Copy)]
struct LayeredOpening {
    anchor: f32,
    lip: f32,
    ease: f32,
}

impl LayeredOpening {
    fn radius(self, authored: f32, support: Option<f32>, height: f32) -> f32 {
        let Some(support) = support else {
            return authored;
        };
        let t = ((height - self.anchor) / (self.lip - self.anchor)).clamp(0.0, 1.0);
        let blend = t * t * (3.0 - 2.0 * t);
        (authored + (support + self.ease - authored) * blend).max(support)
    }
}

fn opening_policy(appearance: GloveAppearance, build: f32) -> LayeredOpening {
    let cuff = recipe::resolve(appearance).cuff;
    LayeredOpening {
        anchor: cuff.profile[1].0,
        lip: cuff.profile[2].0,
        ease: cuff.opening_ease * build,
    }
}

/// Emit in the lower-arm frame, with `wrist` at the hand socket. The open cuff
/// extends toward +Y (elbow). Separate attachment avoids the hand's 1.22 grip
/// scale enlarging a cuff or moving its forearm fit. Radial build and axial arm
/// length are independent; both adult body sizes share the same recipe. Call
/// after the selected support layers in the lower-arm attachment. The resolved
/// plan may place an outer cloth bell later, without making it glove support.
pub(in crate::creatures) fn emit_cuff(
    p: &mut Parts,
    finish: impl Into<Finish>,
    wrist: Vec3,
    build: f32,
    length: f32,
) {
    let finish = finish.into();
    emit_cuff_with_opening(
        p,
        finish,
        wrist,
        build,
        length,
        Some(opening_policy(finish.0, build)),
    );
}

/// Fit and emit the ordinary cuff in the wrist-local frame of an angled
/// forearm. Builder queries already account for the recipe transform, so the
/// existing retained mesh is the support without copying or deforming it.
/// Call from the untransformed lower-arm attachment.
pub(in crate::creatures) fn emit_cuff_along(
    p: &mut Parts,
    finish: impl Into<Finish>,
    wrist: Vec3,
    toward_elbow: Vec3,
    build: f32,
    length: f32,
) {
    let Some(axis) = toward_elbow.try_normalize() else {
        return;
    };
    let frame = Quat::from_rotation_arc(Vec3::Y, axis);
    p.set_transform(Affine3A::from_rotation_translation(frame, wrist));
    emit_cuff(p, finish, Vec3::ZERO, build, length);
    p.set_transform(Affine3A::IDENTITY);
}

fn emit_cuff_with_opening(
    p: &mut Parts,
    finish: impl Into<Finish>,
    wrist: Vec3,
    build: f32,
    length: f32,
    opening: Option<LayeredOpening>,
) {
    let Finish(appearance, dye) = finish.into();
    let authored = cuff_profile(appearance);
    // Fit against the actual emitted forearm and every clothing material before
    // adding ourselves. Intermediate stations follow sleeve folds and flares.
    let profile: Vec<_> = (0..=8)
        .map(|i| {
            let segment = (i / 4).min(1);
            let t = (i - segment * 4) as f32 / 4.0;
            let a = authored[segment];
            let b = authored[segment + 1];
            (a.0 + (b.0 - a.0) * t, a.1 + (b.1 - a.1) * t)
        })
        .collect();
    let fitted: Vec<Vec<Option<f32>>> = profile
        .iter()
        .map(|&(y, _)| {
            (0..=96)
                .map(|col| {
                    let a = col as f32 * TAU / 96.0;
                    let direction = Vec3::new(a.cos(), 0.0, a.sin());
                    let origin = wrist + Vec3::Y * (y * length);
                    radial_parts::outermost_layer_radius(
                        &[&p.matte, &p.metal, &p.satin, &p.sheer, &p.ghost, &p.skin],
                        origin,
                        direction,
                    )
                    .map(|radius| radius + 0.007 * build)
                })
                .collect()
        })
        .collect();
    let point = |row: usize, angle: f32, inner: bool| {
        let (y, radius) = profile[row];
        let wear = if appearance == GloveAppearance::Old && row == 8 {
            (angle * 5.0).sin() * 0.003
        } else {
            0.0
        };
        let sample = angle.rem_euclid(TAU) / TAU * 96.0;
        let index = (sample.floor() as usize).min(95);
        // The larger neighboring radius is conservative between support rays.
        // Adjacent axial stations bound a bulging sleeve between cuff rings;
        // the polygon inradius must also clear the supporting round surface.
        let support = (row.saturating_sub(1)..=(row + 1).min(8))
            .flat_map(|r| [fitted[r][index], fitted[r][index + 1]])
            .flatten()
            .reduce(f32::max);
        // Only actual sleeve clearance propagates between stations. Spreading
        // the authored flare as well makes the narrow wrist into a bowl.
        let authored_radius = radius * build;
        let fitted_radius = opening.map_or_else(
            || support.unwrap_or(0.0).max(authored_radius),
            |policy| policy.radius(authored_radius, support, y),
        );
        let r = fitted_radius / (PI / 24.0).cos() - if inner { 0.003 * build } else { 0.0 };
        wrist + Vec3::new(angle.cos() * r, (y + wear) * length, angle.sin() * r)
    };
    let color = appearance.dyed_color(dye);
    let dye = dye.unwrap_or_default();
    let gold = dye.trim.map_or(GOLD, insignia::rgb);
    let piping = dye.primary.map_or(THREAD * 0.65, insignia::rgb);
    for row in 0..8 {
        for col in 0..24 {
            let a = col as f32 * TAU / 24.0;
            let b = (col + 1) as f32 * TAU / 24.0;
            for inner in [false, true] {
                let q = [
                    point(row, a, inner),
                    point(row, b, inner),
                    point(row + 1, b, inner),
                    point(row + 1, a, inner),
                ];
                let mid = (q[0] + q[2]) * 0.5;
                let axis = Vec3::new(wrist.x, mid.y, wrist.z);
                p.matte.quad_out(
                    q,
                    if inner { mid * 2.0 - axis } else { axis },
                    color * if inner { 0.65 } else { 1.0 },
                );
            }
        }
    }
    // Resolve fine quilting against the actual faceted cloth before adding
    // rings or straps: those decorations must not become stitch support.
    let mut padded_stitches = Vec::new();
    if appearance == GloveAppearance::Padded {
        for col in 0..12 {
            for direction in [-1.0, 1.0] {
                let path: Vec<_> = (0..=8)
                    .map(|row| {
                        let angle = (col as f32 + direction * row as f32 / 4.0) * TAU / 12.0;
                        let ray = Vec3::new(angle.cos(), 0.0, angle.sin());
                        let y = profile[row].0 * length;
                        let origin =
                            wrist + Vec3::Y * y.clamp(0.000001, profile[8].0 * length - 0.000001);
                        let mut at = p
                            .matte
                            .outer_surface(origin, ray)
                            .expect("quilt rests on cuff");
                        at.y = wrist.y + y;
                        at + ray * (0.0004 * build)
                    })
                    .collect();
                padded_stitches.push(path);
            }
        }
    }
    for row in [0, 8] {
        let path: Vec<_> = (0..=24)
            .map(|i| point(row, i as f32 * TAU / 24.0, false))
            .collect();
        closed_ring(
            &mut p.satin,
            &path,
            0.002 * build,
            if appearance == GloveAppearance::Fencing {
                gold
            } else {
                piping
            },
        );
    }
    if appearance == GloveAppearance::Fencing {
        for col in 0..8 {
            let angle = col as f32 * TAU / 8.0;
            // Project each leg onto the emitted, sleeve-fitted cuff. A single
            // lip-to-wrist chord cuts through any intermediate sleeve bulge,
            // making the gold disappear halfway down the side of the cuff.
            for side in [-1.0, 1.0] {
                let path: Vec<_> = (0..=16)
                    .map(|step| {
                        let t = step as f32 / 16.0;
                        let a = angle + side * 0.14 * t;
                        let direction = Vec3::new(a.cos(), 0.0, a.sin());
                        let low = profile[4].0 * length;
                        let high = profile[8].0 * length;
                        // Sample just inside the open lip to avoid an edge-ray
                        // miss from floating point rounding at its exact plane.
                        let y = (low + (high - low) * t).clamp(low + 0.000001, high - 0.000001);
                        let origin = wrist + Vec3::Y * y;
                        let fallback = point(4 + step / 4, a, false);
                        p.matte.outer_surface(origin, direction).unwrap_or(fallback)
                            + direction * (0.0015 * build)
                    })
                    .collect();
                seam(&mut p.satin, &path, 0.0013 * build, gold);
            }
        }
    } else {
        // Narrow circumferential strap and a framed brass buckle.
        let path: Vec<_> = (0..=32)
            .map(|i| point(4, i as f32 * TAU / 32.0, false))
            .collect();
        closed_ring(
            &mut p.matte,
            &path,
            0.006 * build,
            dye.leather
                .map_or(Vec3::new(0.21, 0.12, 0.055), insignia::rgb),
        );
        let center = point(4, 0.0, false) + Vec3::X * (0.006 * build);
        let corners = [
            Vec3::new(0.0, -0.008, -0.010),
            Vec3::new(0.0, 0.008, -0.010),
            Vec3::new(0.0, 0.008, 0.010),
            Vec3::new(0.0, -0.008, 0.010),
            Vec3::new(0.0, -0.008, -0.010),
        ]
        .map(|v| center + v * build);
        seam(&mut p.gold, &corners, 0.0018 * build, gold);
        for path in padded_stitches {
            // Fine fabric stitches, not thick decorative cords.
            seam(&mut p.matte, &path, 0.00075 * build, color * 1.15);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn assembled_padded_back_of_hand_quilting_remains_visible_below_cuff() {
        use crate::creatures::{rogue_tests, Equipment, Look, Variant, Wardrobe, J};
        use bevy::mesh::VertexAttributeValues;
        fn surface(
            world: &World,
            meshes: &Assets<Mesh>,
            entity: Entity,
            inverse: Affine3A,
            skip: Option<Entity>,
        ) -> Builder {
            let mut result = Builder::default();
            let mut pending = vec![entity];
            while let Some(child) = pending.pop() {
                if Some(child) == skip {
                    continue;
                }
                if let Some(children) = world.get::<Children>(child) {
                    pending.extend(children.iter());
                }

                let Some(mesh) = world.get::<Mesh3d>(child).and_then(|h| meshes.get(&h.0)) else {
                    continue;
                };
                let Some(VertexAttributeValues::Float32x3(points)) =
                    mesh.attribute(Mesh::ATTRIBUTE_POSITION)
                else {
                    panic!("positions");
                };
                let transform = inverse * world.get::<GlobalTransform>(child).unwrap().affine();
                let indices: Vec<_> = mesh.indices().unwrap().iter().collect();
                for face in indices.as_chunks::<3>().0 {
                    result.tri(
                        face.map(|i| transform.transform_point3(Vec3::from_array(points[i]))),
                        Vec3::ONE,
                    );
                }
            }
            result
        }
        let base = Look::preview_adjusted(CreatureModel::Human, 22, |v| {
            *v = Variant {
                woman: true,
                build: 0,
                bust: 2,
                figure: 2,
                ..default()
            }
        });
        let mut forearms = Vec::new();
        let mut padded_hand = None;
        let mut wearer = None;
        for padded in [false, true] {
            let mut equipment = Equipment::default();
            if padded {
                equipment.select("padded-gloves").unwrap();
            }
            let look = base
                .clone()
                .composed(Wardrobe::Commoner, equipment)
                .unwrap();
            let body = HumanoidBody::resolve(&look);
            let (mut world, rig, _, meshes) = rogue_tests::spawn_one(&look);
            let mut propagation = Schedule::default();
            propagation.add_systems(
                (
                    bevy::transform::systems::mark_dirty_trees,
                    bevy::transform::systems::sync_simple_transforms,
                    bevy::transform::systems::propagate_parent_transforms,
                )
                    .chain(),
            );
            propagation.run(&mut world);
            let hand = rig.joint(J::HandR).unwrap();
            let inverse = world
                .get::<GlobalTransform>(hand)
                .unwrap()
                .affine()
                .inverse();
            forearms.push(surface(
                &world,
                &meshes,
                rig.joint(J::ForeR).unwrap(),
                inverse,
                Some(hand),
            ));
            if padded {
                padded_hand = Some(surface(&world, &meshes, hand, inverse, None));
                wearer = Some(body);
            }
        }
        let hand = padded_hand.unwrap();
        let body = wearer.unwrap();
        let mut visible = [0; 2];
        let mut evidence = Vec::new();
        for row in 0..3 {
            for col in 0..3 {
                // Independent authored quilting stations, in the actual grip frame.
                let origin = Vec3::new(
                    0.0,
                    0.01 * body.arm_length + (0.022 - row as f32 * 0.022) * body.build,
                    (col as f32 - 1.0) * 0.023 * body.build,
                );
                let hand_depth = -hand
                    .outer_surface(origin, Vec3::NEG_X)
                    .expect("positive padded hand witness")
                    .x;
                let depths: Vec<_> = forearms
                    .iter()
                    .map(|arm| arm.outer_surface(origin, Vec3::NEG_X).map(|p| -p.x))
                    .collect();
                for (i, depth) in depths.iter().enumerate() {
                    if depth.is_none_or(|d| hand_depth > d + 0.0001) {
                        visible[i] += 1;
                    }
                }
                evidence.push((row, col, hand_depth, depths));
            }
        }
        println!(
            "visible quilting stations: no cuff={}, padded cuff={}, rays={evidence:?}",
            visible[0], visible[1]
        );
        assert!(visible[0] >= 6, "ordinary forearm must expose the quilted back of the hand before testing cuff ownership");
        assert!(
            visible[1] >= 6,
            "assembled padded cuff obscures most back-of-hand quilting"
        );
    }

    #[test]
    fn cuff_rings_have_no_internal_cap_centers() {
        for (radius, width, ripple) in [
            (0.045, 0.002, 0.0),
            (0.064, 0.002, 0.003),
            (0.048, 0.006, 0.0),
        ] {
            let path: Vec<_> = (0..=32)
                .map(|i| {
                    let a = i as f32 * TAU / 32.0;
                    Vec3::new(
                        radius * a.cos(),
                        0.12 + ripple * (5.0 * a).sin(),
                        radius * a.sin(),
                    )
                })
                .collect();
            let mut parts = Parts::default();
            closed_ring(&mut parts.satin, &path, width, Vec3::ONE);
            let mut meshes = Assets::<Mesh>::default();
            let mut materials = Assets::<StandardMaterial>::default();
            let model = parts.finish(
                &mut meshes,
                &crate::props::PropMaterials::new(&mut materials),
            );
            let mut count = 0;
            for part in &model.parts {
                let mesh = meshes.get(&part.mesh).unwrap();
                let bevy::mesh::VertexAttributeValues::Float32x3(vertices) =
                    mesh.attribute(Mesh::ATTRIBUTE_POSITION).unwrap()
                else {
                    panic!("trim positions")
                };
                let bevy::mesh::VertexAttributeValues::Float32x3(normals) =
                    mesh.attribute(Mesh::ATTRIBUTE_NORMAL).unwrap()
                else {
                    panic!("trim normals")
                };
                let indices: Vec<_> = mesh.indices().unwrap().iter().collect();
                for face in indices.as_chunks::<3>().0 {
                    let q: Vec<_> = face
                        .iter()
                        .map(|&i| Vec3::from_array(vertices[i]))
                        .collect();
                    let n: Vec3 = face.iter().map(|&i| Vec3::from_array(normals[i])).sum();
                    assert!(
                        (q[1] - q[0]).cross(q[2] - q[0]).dot(n) > 0.0,
                        "outward noncollapsed periodic wall"
                    );
                }
                for vertex in vertices {
                    let v = Vec3::from_array(*vertex);
                    let nearest = path
                        .iter()
                        .map(|p| v.distance(*p))
                        .fold(f32::INFINITY, f32::min);
                    assert!((nearest-width).abs()<0.00001,"closed trim must contain only periodic wall, not cap centers: {v:?} distance={nearest}");
                    count += 1;
                }
            }
            assert!(count >= 320, "whole periodic ring inspected");
        }
    }

    #[test]
    fn exact_names_round_trip_without_power_aliases() {
        for (appearance, name) in GloveAppearance::ALL.into_iter().zip(GloveAppearance::NAMES) {
            assert_eq!(appearance.name(), name);
            assert_eq!(GloveAppearance::parse(name), Some(appearance));
        }
        for name in ["gloves", "gauntlets-of-power", "Old Gloves", ""] {
            assert_eq!(GloveAppearance::parse(name), None);
        }
    }

    #[test]
    fn padded_palm_cells_overlap_support_and_preserve_knuckle_footprints() {
        for smooth in [false, true] {
            for (open, clawed) in [(false, false), (true, false), (true, true)] {
                for side in [-1.0, 1.0] {
                    for build in [0.7, 1.0, 1.4] {
                        let at = Vec3::new(0.013, -0.021, 0.017);
                        let mut bare = Parts::default();
                        let mut dressed = Parts::default();
                        let mut probe = Parts::default();
                        if smooth {
                            bare.soften();
                            dressed.soften();
                            probe.soften();
                        }
                        if open {
                            open_hand(&mut bare, at, side, build, Vec3::ONE, clawed);
                        } else {
                            fist(&mut bare, at, side, build, Vec3::ONE);
                        }
                        let prefix = bare.matte.surface_triangles().count();
                        emit_hand(
                            &mut dressed,
                            GloveAppearance::Padded,
                            at,
                            side,
                            build,
                            open,
                            clawed,
                        );
                        probe.matte.blob(Vec3::ZERO, Vec3::ONE, 1, 0.0, Vec3::ONE);
                        let count = probe.matte.surface_triangles().count();
                        let triangles: Vec<_> =
                            dressed.matte.surface_triangles().skip(prefix).collect();
                        assert_eq!(
                            triangles.len(),
                            13 * count,
                            "all thirteen authored pads retained"
                        );
                        let mut knuckles = Parts::default();
                        if smooth {
                            knuckles.soften();
                        }
                        for finger in 0..4 {
                            knuckles.matte.blob(
                                at + Vec3::new(side * 0.013, -0.038, (1.5 - finger as f32) * 0.019)
                                    * build,
                                Vec3::new(0.013, 0.014, 0.010) * build,
                                1,
                                0.0,
                                GloveAppearance::Padded.color() * 0.84,
                            );
                        }
                        // Only the pad's radial profile/support placement changes.
                        // Preserve every authored axial/lateral vertex and triangle.
                        for (actual, expected) in triangles[9 * count..]
                            .iter()
                            .zip(knuckles.matte.surface_triangles())
                        {
                            for (a, b) in actual.iter().zip(expected) {
                                assert_eq!(
                                    [a.y.to_bits(), a.z.to_bits()],
                                    [b.y.to_bits(), b.z.to_bits()]
                                );
                            }
                        }
                        for (index, chunk) in triangles.chunks_exact(count).take(9).enumerate() {
                            let mut pad = Parts::default();
                            for triangle in chunk {
                                pad.matte.tri(*triangle, Vec3::ONE);
                            }
                            let (lo, hi) = pad.matte.bounds();
                            let center = (lo + hi) * 0.5;
                            let radii = (hi - lo) * 0.5;
                            let dir = Vec3::X * side;
                            for (y, z) in
                                [(0.0, 0.0), (-0.4, 0.0), (0.4, 0.0), (0.0, -0.4), (0.0, 0.4)]
                            {
                                let origin =
                                    Vec3::new(at.x, center.y + radii.y * y, center.z + radii.z * z)
                                        - dir * (0.15 * build);
                                let support = bare
                                    .matte
                                    .outer_surface(origin, dir)
                                    .expect("sampled pad footprint has hand support");
                                let inner =
                                    pad.matte.inner_surface(origin, dir).expect("pad underside");
                                let overlap = (support - inner).dot(dir) / build;
                                assert!(overlap > 0.0005,
                                    "pad {index} open {open} claw {clawed} smooth {smooth} side {side} build {build} footprint ({y},{z}) overlap {overlap}");
                                if y == 0.0 && z == 0.0 {
                                    let outer = pad.matte.outer_surface(origin, dir).unwrap();
                                    let relief = (outer - support).dot(dir) / build;
                                    assert!(
                                        relief > 0.001 && relief < 0.006,
                                        "seated pad crown remains visible rather than buried"
                                    );
                                }
                            }
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn padded_hand_cells_have_surface_relative_relief() {
        for smooth in [false, true] {
            for open in [false, true] {
                for side in [-1.0, 1.0] {
                    for build in [0.7, 1.0, 1.4] {
                        let at = Vec3::new(0.013, -0.021, 0.017);
                        let mut bare = Parts::default();
                        let mut dressed = Parts::default();
                        if smooth {
                            bare.soften();
                            dressed.soften();
                        }
                        if open {
                            open_hand(&mut bare, at, side, build, Vec3::ONE, false);
                        } else {
                            fist(&mut bare, at, side, build, Vec3::ONE);
                        }
                        emit_hand(
                            &mut dressed,
                            GloveAppearance::Padded,
                            at,
                            side,
                            build,
                            open,
                            false,
                        );
                        for row in 0..3 {
                            for col in 0..3 {
                                let origin = at
                                    + Vec3::new(
                                        0.0,
                                        0.022 - row as f32 * 0.022,
                                        (col as f32 - 1.0) * 0.023,
                                    ) * build;
                                let dir = Vec3::X * side;
                                let support =
                                    bare.matte.outer_surface(origin, dir).expect("hand support");
                                let crown =
                                    dressed.matte.outer_surface(origin, dir).expect("pad crown");
                                let relief = (crown - support).dot(dir) / build;
                                assert!(relief > 0.001 && relief < 0.006,
                                    "padded cell relief {relief}, open {open}, row {row}, col {col}, smooth {smooth}");
                            }
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn every_glove_preserves_open_fingers_and_closed_grip_at_both_sizes() {
        for appearance in GloveAppearance::ALL {
            for build in [0.83, 1.08] {
                for side in [-1.0, 1.0] {
                    let mut open = Parts::default();
                    let mut closed = Parts::default();
                    emit_hand(&mut open, appearance, Vec3::ZERO, side, build, true, false);
                    emit_hand(
                        &mut closed,
                        appearance,
                        Vec3::ZERO,
                        side,
                        build,
                        false,
                        false,
                    );
                    let (lo, hi) = open.matte.bounds();
                    assert!(lo.is_finite() && hi.is_finite());
                    assert!(
                        lo.y < closed.matte.bounds().0.y - 0.025 * build,
                        "{appearance:?}: fingers must open"
                    );
                    // Finger tips and palm remain on the authored hand frame.
                    assert!(hi.y < 0.06 * build && lo.y > -0.14 * build);
                    assert!(hi.z > 0.065 * build, "separate thumb retained");
                }
            }
        }
    }

    #[test]
    fn old_hand_repair_stitches_are_seated_on_open_and_closed_gloves() {
        let at = Vec3::new(0.013, -0.021, 0.017);
        for smooth in [false, true] {
            for open in [false, true] {
                for build in [0.83, 1.08] {
                    for side in [-1.0, 1.0] {
                        let mut bare = Parts::default();
                        let mut dressed = Parts::default();
                        if smooth {
                            bare.soften();
                            dressed.soften();
                        }
                        if open {
                            open_hand(
                                &mut bare,
                                at,
                                side,
                                build,
                                GloveAppearance::Old.color(),
                                false,
                            );
                        } else {
                            fist(&mut bare, at, side, build, GloveAppearance::Old.color());
                        }
                        emit_hand(
                            &mut dressed,
                            GloveAppearance::Old,
                            at,
                            side,
                            build,
                            open,
                            false,
                        );
                        for offset in [-1.0, 0.0, 1.0] {
                            for (y, z) in [
                                (0.018, -0.025),
                                (0.0106, -0.0148),
                                (0.0032, -0.0046),
                                (-0.0042, 0.0056),
                                (-0.0116, 0.0158),
                                (-0.019, 0.026),
                            ] {
                                let origin = at
                                    + Vec3::new(0.0, y + 0.004 * offset, z + 0.002 * offset)
                                        * build;
                                let direction = Vec3::X * side;
                                let body = bare
                                    .matte
                                    .outer_surface(origin, direction)
                                    .expect("bare palm");
                                let trim = dressed
                                    .matte
                                    .outer_surface(origin, direction)
                                    .expect("stitched palm");
                                let gap = (trim - body).dot(direction);
                                assert!(
                                    gap > 0.0003 * build && gap < 0.0032 * build,
                                    "repair stitch must be seated: open={open} smooth={smooth} build={build} side={side} y={y} z={z} gap={gap}"
                                );
                            }
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn riding_hand_stitches_are_seated_on_open_and_closed_gloves() {
        let at = Vec3::new(0.013, -0.021, 0.017);
        for smooth in [false, true] {
            for open in [false, true] {
                for build in [0.83, 1.08] {
                    for side in [-1.0, 1.0] {
                        let mut bare = Parts::default();
                        let mut dressed = Parts::default();
                        if smooth {
                            bare.soften();
                            dressed.soften();
                        }
                        if open {
                            open_hand(
                                &mut bare,
                                at,
                                side,
                                build,
                                GloveAppearance::Riding.color(),
                                false,
                            );
                        } else {
                            fist(&mut bare, at, side, build, GloveAppearance::Riding.color());
                        }
                        emit_hand(
                            &mut dressed,
                            GloveAppearance::Riding,
                            at,
                            side,
                            build,
                            open,
                            false,
                        );
                        for seam_side in [-1.0, 1.0] {
                            for (y, z) in [
                                (0.029, 0.0133),
                                (0.0145, 0.01615),
                                (0.0, 0.019),
                                (-0.0145, 0.019),
                                (-0.029, 0.019),
                            ] {
                                let origin = at + Vec3::new(0.0, y, seam_side * z) * build;
                                let direction = Vec3::X * side;
                                let body = bare
                                    .matte
                                    .outer_surface(origin, direction)
                                    .expect("bare palm");
                                let trim = dressed
                                    .matte
                                    .outer_surface(origin, direction)
                                    .expect("stitched palm");
                                let gap = (trim - body).dot(direction);
                                assert!(
                                    gap > 0.0003 * build && gap < 0.0025 * build,
                                    "riding stitch must be seated: open={open} smooth={smooth} build={build} side={side} y={y} z={z} gap={gap}"
                                );
                            }
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn fencing_hand_piping_is_seated_on_open_and_closed_gloves() {
        let at = Vec3::new(0.013, -0.021, 0.017);
        for smooth in [false, true] {
            for open in [false, true] {
                for build in [0.83, 1.08] {
                    for side in [-1.0, 1.0] {
                        let mut p = Parts::default();
                        if smooth {
                            p.soften();
                        }
                        emit_hand(
                            &mut p,
                            GloveAppearance::Fencing,
                            at,
                            side,
                            build,
                            open,
                            false,
                        );
                        for seam_side in [-1.0, 1.0] {
                            for (y, z) in [
                                (0.028, 0.0147),
                                (0.014, 0.01785),
                                (0.0, 0.021),
                                (-0.0135, 0.021),
                                (-0.027, 0.021),
                            ] {
                                let origin = at + Vec3::new(0.0, y, seam_side * z) * build;
                                let direction = Vec3::X * side;
                                let body = p
                                    .matte
                                    .outer_surface(origin, direction)
                                    .expect("glove back");
                                let piping = p
                                    .satin
                                    .outer_surface(origin, direction)
                                    .expect("continuous dorsal piping");
                                let gap = (piping - body).dot(direction);
                                assert!(
                                    gap > 0.0003 * build && gap < 0.002 * build,
                                    "piping must be seated, not floating or buried: open={open} smooth={smooth} build={build} side={side} y={y} z={z} gap={gap}"
                                );
                            }
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn layered_cuff_preserves_wrist_and_unsupported_shape_without_more_triangles() {
        for appearance in GloveAppearance::ALL {
            for (build, length) in [(0.83, 0.94), (1.08, 1.03)] {
                for supported in [false, true] {
                    let fixture = || {
                        let mut p = Parts::default();
                        if supported {
                            p.satin.prism(
                                Vec3::ZERO,
                                Vec3::Y * (0.15 * length),
                                0.03 * build,
                                0.045 * build,
                                24,
                                Vec3::ONE,
                                0.0,
                            );
                        }
                        p
                    };
                    let mut legacy = fixture();
                    let mut candidate = fixture();
                    emit_cuff_with_opening(
                        &mut legacy,
                        appearance,
                        Vec3::ZERO,
                        build,
                        length,
                        None,
                    );
                    emit_cuff(&mut candidate, appearance, Vec3::ZERO, build, length);
                    let old: Vec<_> = legacy.matte.surface_triangles().collect();
                    let new: Vec<_> = candidate.matte.surface_triangles().collect();
                    assert_eq!(old.len(), new.len(), "same cuff mesh budget");
                    assert_eq!(
                        &old[..384],
                        &new[..384],
                        "wrist half remains authored and fitted identically"
                    );
                    if !supported {
                        assert_eq!(old, new, "no support retains full authored shape");
                    }
                }
            }
        }
    }

    #[test]
    fn layered_opening_is_continuous_and_preserves_style_allowance() {
        let policy = LayeredOpening {
            anchor: 0.035,
            lip: 0.12,
            ease: 0.002,
        };
        assert_eq!(policy.radius(0.05, None, 0.12), 0.05);
        assert_eq!(policy.radius(0.05, Some(0.04), 0.02), 0.05);
        assert!((policy.radius(0.05, Some(0.04), 0.12) - 0.042).abs() < 1e-6);
        assert!((policy.radius(0.05, Some(0.04), 0.035001) - 0.05).abs() < 1e-6);
        for build in [0.83, 1.08] {
            let ride = opening_policy(GloveAppearance::Riding, build);
            let fence = opening_policy(GloveAppearance::Fencing, build);
            assert!(
                fence.radius(0.072 * build, Some(0.045 * build), fence.lip)
                    > ride.radius(0.063 * build, Some(0.045 * build), ride.lip) + 0.003 * build
            );
        }
    }

    #[test]
    fn cuff_is_open_and_fits_independent_radial_and_axial_scales() {
        for appearance in GloveAppearance::ALL {
            for (build, length) in [(0.83, 0.94), (1.08, 1.03)] {
                let wrist = Vec3::new(0.2, -0.3 * length, 0.1);
                let mut p = Parts::default();
                emit_cuff(&mut p, appearance, wrist, build, length);
                assert!(
                    p.matte
                        .outer_surface(wrist - Vec3::Y * 0.02, Vec3::Y)
                        .is_none(),
                    "cuff must have an open axial bore"
                );
                let sample = if appearance == GloveAppearance::Padded {
                    0.03
                } else {
                    0.02
                };
                let wall = p
                    .matte
                    .outer_surface(wrist + Vec3::Y * (sample * length), Vec3::X)
                    .expect("wrist wall");
                assert!(wall.x - wrist.x > 0.037 * build, "clearance around forearm");
                let (lo, hi) = p.matte.bounds();
                assert!(lo.is_finite() && hi.is_finite());
                let minimum_height = if appearance == GloveAppearance::Padded {
                    0.074 // Short wrist cuff, including its retained quilt stitching.
                } else {
                    0.1
                };
                assert!(hi.y > wrist.y + minimum_height * length);
            }
        }
    }

    #[test]
    fn cuff_clears_existing_wide_sleeve_instead_of_nominal_forearm() {
        let mut cuff = Parts::default();
        cuff.matte.blob(
            Vec3::Y * 0.065,
            Vec3::new(0.095, 0.1, 0.088),
            2,
            0.0,
            Vec3::ONE,
        );
        emit_cuff(&mut cuff, GloveAppearance::Riding, Vec3::ZERO, 1.0, 1.0);
        let hit = cuff.matte.outer_surface(Vec3::Y * 0.065, Vec3::X).unwrap();
        assert!(hit.x > 0.098, "cuff clears actual broad sleeve: {hit:?}");
    }

    #[test]
    fn fencing_embroidery_stays_outside_a_bulging_fitted_cuff() {
        for build in [0.83, 1.08] {
            let mut cuff = Parts::default();
            cuff.matte.blob(
                Vec3::Y * 0.085,
                Vec3::new(0.085 * build, 0.065, 0.080 * build),
                2,
                0.0,
                Vec3::ONE,
            );
            emit_cuff(&mut cuff, GloveAppearance::Fencing, Vec3::ZERO, build, 1.0);
            for column in 0..8 {
                for side in [-1.0, 1.0] {
                    // Witness between path vertices, not merely its endpoints.
                    for step in 0..16 {
                        let t = (step as f32 + 0.5) / 16.0;
                        let origin = Vec3::Y * (0.030 + 0.110 * t);
                        let angle = column as f32 * TAU / 8.0 + side * 0.14 * t;
                        let direction = Vec3::new(angle.cos(), 0.0, angle.sin());
                        let wall = cuff.matte.outer_surface(origin, direction).unwrap();
                        let thread = cuff
                            .satin
                            .outer_surface(origin, direction)
                            .expect("continuous gold thread between cuff rings");
                        let relief = (thread - wall).dot(direction);
                        assert!(
                            relief > 0.0003 * build,
                            "gold embroidery sinks into fitted cuff: build={build} t={t} relief={relief}"
                        );
                        assert!(
                            relief < 0.004 * build,
                            "embroidery must not float above cuff: {relief}"
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn fencing_flare_does_not_spread_into_the_wrist() {
        for build in [0.83, 1.08] {
            let mut cuff = Parts::default();
            emit_cuff(&mut cuff, GloveAppearance::Fencing, Vec3::ZERO, build, 1.0);
            // This interval lies between authored stations y=.030 and .0575.
            // Neighbor sampling used to drag a radius above .052 down here.
            let wrist = cuff.matte.outer_surface(Vec3::Y * 0.031, Vec3::X).unwrap();
            let lip = cuff.matte.outer_surface(Vec3::Y * 0.139, Vec3::X).unwrap();
            assert!(
                wrist.x < 0.045 * build,
                "authored taper inflated: {wrist:?}"
            );
            assert!(lip.x > 0.070 * build && lip.x < 0.074 * build);
        }
    }

    #[test]
    fn padded_cuff_is_shorter_than_a_gauntlet_with_a_bounded_wrist_width() {
        for build in [0.83, 1.08] {
            for length in [0.8, 1.0, 1.2] {
                let mut cuff = Parts::default();
                emit_cuff(
                    &mut cuff,
                    GloveAppearance::Padded,
                    Vec3::ZERO,
                    build,
                    length,
                );
                let top = cuff.matte.bounds().1.y;
                assert!(top >= 0.075 * length - 0.00001);
                assert!(top <= 0.075 * length + 0.002 * build);
                assert!(
                    cuff.matte.bounds().0.y >= 0.025 * length - 0.002 * build,
                    "cuff must not cover the middle palm quilting row"
                );
                assert!(
                    cuff.matte
                        .outer_surface(Vec3::Y * (0.012 * length), Vec3::X)
                        .is_none(),
                    "distal handback stays exposed"
                );
                let wrist = cuff
                    .matte
                    .outer_surface(Vec3::Y * (0.03 * length), Vec3::X)
                    .unwrap();
                assert!(wrist.x > 0.047 * build && wrist.x < 0.049 * build);
            }
        }
    }

    #[test]
    fn fine_quilting_overlaps_actual_cuff_wall_between_samples() {
        let mut probe = Builder::default();
        seam(
            &mut probe,
            &(0..9).map(|i| Vec3::Y * i as f32).collect::<Vec<_>>(),
            0.001,
            Vec3::ONE,
        );
        let quilt_count = 24 * probe.surface_triangles().count();
        for build in [0.83, 1.08] {
            for supported in [false, true] {
                let mut cuff = Parts::default();
                if supported {
                    cuff.matte.blob(
                        Vec3::Y * 0.04,
                        Vec3::new(0.075, 0.08, 0.065) * build,
                        2,
                        0.0,
                        Vec3::ONE,
                    );
                }
                emit_cuff(&mut cuff, GloveAppearance::Padded, Vec3::ZERO, build, 1.0);
                let triangles: Vec<_> = cuff.matte.surface_triangles().collect();
                // Quilting is emitted last, after the body and strap. Retain
                // actual emitted triangles, not an idealized radial profile.
                let split = triangles.len() - quilt_count;
                let mut wall = Builder::default();
                let mut threads = Builder::default();
                for (i, triangle) in triangles.into_iter().enumerate() {
                    if i < split {
                        wall.tri(triangle, Vec3::ONE);
                    } else {
                        threads.tri(triangle, Vec3::ONE);
                    }
                }
                for row in [5.5f32, 6.5, 7.5] {
                    let origin = Vec3::Y * (0.045 + (row - 4.0) * 0.030 / 4.0);
                    for direction in [-1.0, 1.0] {
                        let angle = direction * row / 4.0 * TAU / 12.0;
                        let ray = Vec3::new(angle.cos(), 0.0, angle.sin());
                        let cloth = wall
                            .outer_surface(origin, ray)
                            .expect("cloth witness")
                            .dot(ray);
                        let inner = threads
                            .inner_surface(origin, ray)
                            .expect("thread witness")
                            .dot(ray);
                        let outer = threads.outer_surface(origin, ray).unwrap().dot(ray);
                        assert!(
                            inner <= cloth + 0.00001,
                            "floating stitch: {inner} > {cloth}, supported={supported}"
                        );
                        assert!(outer > cloth + 0.0001 * build, "buried stitch");
                    }
                }
            }
        }
    }

    #[test]
    fn quilt_stitches_follow_cuff_between_rings() {
        for build in [0.83, 1.08] {
            let mut cuff = Parts::default();
            emit_cuff(&mut cuff, GloveAppearance::Padded, Vec3::ZERO, build, 1.0);
            // Above the strap, between stitch intersections and away from rims.
            // The two families must remain visible on both faces of each diamond.
            for row in [5.5f32, 6.5, 7.5] {
                let y = 0.045 + (row - 4.0) * (0.075 - 0.045) / 4.0;
                let authored_radius = (0.048 + (row - 4.0) * (0.058 - 0.048) / 4.0) * build;
                for direction in [-1.0, 1.0] {
                    let angle = direction * row / 4.0 * TAU / 12.0;
                    let ray = Vec3::new(angle.cos(), 0.0, angle.sin());
                    let origin = Vec3::Y * y;
                    let stitch = cuff.matte.outer_surface(origin, ray).unwrap();
                    let radius = (stitch - origin).dot(ray);
                    assert!(
                        radius > authored_radius + 0.001 * build,
                        "quilt chord buried between rings: {stitch:?}"
                    );
                    assert!(
                        radius < authored_radius + 0.0028 * build,
                        "fine quilting must not become raised cords: {stitch:?}"
                    );
                }
            }
        }
    }

    #[test]
    fn styles_change_geometry_not_only_pigment() {
        let mut padded = Parts::default();
        let mut riding = Parts::default();
        emit_hand(
            &mut padded,
            GloveAppearance::Padded,
            Vec3::ZERO,
            1.0,
            1.0,
            false,
            false,
        );
        emit_hand(
            &mut riding,
            GloveAppearance::Riding,
            Vec3::ZERO,
            1.0,
            1.0,
            false,
            false,
        );
        // Padding differs at its supported cell crowns, not by floating far
        // enough beyond the whole hand's bounding box to inflate its width.
        for (y, z) in [(0.0, 0.0), (0.022, -0.023), (0.022, 0.023)] {
            let origin = Vec3::new(-0.15, y, z);
            let cell = padded.matte.outer_surface(origin, Vec3::X).unwrap();
            let leather = riding.matte.outer_surface(origin, Vec3::X).unwrap();
            assert!(
                cell.x > leather.x + 0.002,
                "padded cells remain visibly raised geometry"
            );
        }
        let mut fencing = Parts::default();
        let mut old = Parts::default();
        emit_cuff(&mut fencing, GloveAppearance::Fencing, Vec3::ZERO, 1.0, 1.0);
        emit_cuff(&mut old, GloveAppearance::Old, Vec3::ZERO, 1.0, 1.0);
        // Fencing retains its distinguishing flare without the old bowl width.
        assert!(fencing.matte.bounds().1.x > old.matte.bounds().1.x + 0.006);
        assert!(fencing.matte.bounds().1.x < 0.074);
        assert!(fencing.matte.bounds().1.y > old.matte.bounds().1.y + 0.025);
        assert!(fencing.gold.is_empty());
        assert!(!old.gold.is_empty());
    }
    #[test]
    fn padded_knuckle_centers_have_bounded_surface_relative_relief() {
        let mut failures = Vec::new();
        for smooth in [false, true] {
            for (open, clawed) in [(false, false), (true, false), (true, true)] {
                for side in [-1.0, 1.0] {
                    for build in [0.7, 1.0, 1.4] {
                        let at = Vec3::new(0.013, -0.021, 0.017);
                        let mut bare = Parts::default();
                        let mut dressed = Parts::default();
                        if smooth {
                            bare.soften();
                            dressed.soften();
                        }
                        if open {
                            open_hand(&mut bare, at, side, build, Vec3::ONE, clawed);
                        } else {
                            fist(&mut bare, at, side, build, Vec3::ONE);
                        }
                        let prefix = bare.matte.surface_triangles().count();
                        emit_hand(
                            &mut dressed,
                            GloveAppearance::Padded,
                            at,
                            side,
                            build,
                            open,
                            clawed,
                        );
                        let mut probe = Parts::default();
                        if smooth {
                            probe.soften();
                        }
                        probe.matte.blob(Vec3::ZERO, Vec3::ONE, 1, 0.0, Vec3::ONE);
                        let count = probe.matte.surface_triangles().count();
                        let triangles: Vec<_> = dressed
                            .matte
                            .surface_triangles()
                            .skip(prefix + 9 * count)
                            .collect();
                        assert_eq!(triangles.len(), 4 * count);
                        for (finger, chunk) in triangles.chunks_exact(count).enumerate() {
                            let mut pad = Builder::default();
                            for triangle in chunk {
                                pad.tri(*triangle, Vec3::ONE);
                            }
                            let dir = Vec3::X * side;
                            let origin = at
                                + Vec3::new(-side * 0.15, -0.038, (1.5 - finger as f32) * 0.019)
                                    * build;
                            let support = bare
                                .matte
                                .outer_surface(origin, dir)
                                .expect("knuckle center has real hand support");
                            let crown = pad
                                .outer_surface(origin, dir)
                                .expect("knuckle center has emitted padding");
                            let inner = pad
                                .outer_surface(origin + dir * (0.3 * build), -dir)
                                .expect("knuckle pad has an inner surface");
                            assert!(
                                (inner - support).dot(dir) <= 0.0,
                                "knuckle center must overlap actual hand support"
                            );
                            let relief = (crown - support).dot(dir) / build;
                            if !(0.0005..=0.0055).contains(&relief) {
                                failures.push(format!("smooth={smooth} open={open} clawed={clawed} side={side} build={build} finger={finger} relief={relief}"));
                            }
                        }
                    }
                }
            }
        }
        assert!(
            failures.is_empty(),
            "knuckle crown relief outside 0.5–5.5 mm: {failures:#?}"
        );
    }
}
