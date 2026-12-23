use super::*;

pub(in crate::creatures) const FLOATER_HOVER: f32 = 1.1;

/// Shared aura layout for the generated neutral pose and the moving core.
pub(in crate::creatures) fn floater_mote(
    ice: bool,
    live_core: Vec3,
    phase: f32,
    flare: f32,
    f: f32,
    count: f32,
) -> (Vec3, f32) {
    let angle = phase * if ice { 0.55 } else { 0.9 } + f * TAU / count;
    if ice {
        let radius = 0.32 + 0.14 * flare;
        (
            live_core
                + Vec3::new(
                    angle.cos() * radius,
                    angle.sin() * 0.13,
                    angle.sin() * radius,
                ),
            0.8,
        )
    } else {
        // Embers rise in a loose column and fade at both ends of
        // their life, so recycling has no visible positional pop.
        let life = (phase * 0.28 + f / count).rem_euclid(1.0);
        let radius = 0.13 + life * 0.16 + flare * 0.1;
        (
            live_core
                + Vec3::new(
                    angle.cos() * radius,
                    -0.1 + life * 0.65,
                    angle.sin() * radius,
                ),
            (PI * life).sin().powi(2),
        )
    }
}

/// Each tongue is an instance of one curled flame mesh. Its root stays on
/// the heart; independent bounded phases change the tip silhouette without
/// deforming or reallocating mesh data at runtime.
pub(in crate::creatures) fn wisp_flame_pose(
    phase: f32,
    index: usize,
    alive: f32,
    flare: f32,
) -> Transform {
    let f = index as f32;
    let wave = phase * (5.2 + 0.75 * f) + f * 2.4;
    let stretch = 1.0 + alive * (0.15 * wave.sin() + 0.06 * (wave * 1.73 + f).sin() + 0.06 * flare);
    let width = 1.0 - (stretch - 1.0) * 0.28;
    let base_height = [0.52, 0.36, 0.40][index] / 0.40;
    let lean = Quat::from_rotation_x(0.14 * alive * (wave * 0.77 + f).sin())
        * Quat::from_rotation_z(0.17 * alive * (wave + 0.65).cos());
    Transform::from_scale(Vec3::new(width, base_height * stretch, width))
        .with_rotation(lean * Quat::from_rotation_y(-f * 2.2))
}

/// Things that float: a burning wisp, a drifting knot of ice.
pub(super) fn floater(kit: &mut Kit, lift: Entity, look: &Look) {
    let l = look.clone();
    let aura = l.aura.unwrap_or(Accent::Ember);
    let core = kit.joint(J::Core, lift, Vec3::Y * FLOATER_HOVER, "core", |p| {
        p.accent = Some(aura);
        if l.style == Style::Ice {
            // Dark blue recesses and pale cyan planes keep the cluster
            // readable in daylight as well as against the dark dungeon.
            p.satin.smooth = false;
            p.satin.sides_mul = 1;
            p.satin.res = (5, 8);
            p.glow.smooth = false;
            p.glow.sides_mul = 1;
            p.satin.blob(
                Vec3::ZERO,
                Vec3::new(0.17, 0.205, 0.15),
                4,
                0.13,
                Vec3::new(0.12, 0.27, 0.4),
            );
            for k in 0..9 {
                let a = k as f32 * TAU / 9.0;
                let dir = Vec3::new(a.cos(), (k as f32 * 1.3).sin() * 0.8, a.sin()).normalize();
                let color = Vec3::new(0.16, 0.43, 0.61).lerp(l.skin, 0.15 + 0.5 * rand(17, k));
                ice_shard(
                    p,
                    dir * 0.06,
                    dir * (0.3 + rand(k as u64, 3) * 0.15),
                    0.055 + 0.025 * rand(19, k),
                    color,
                );
            }
            eyes(
                p,
                Some(Accent::White),
                Vec3::new(0.0, 0.04, 0.15),
                0.06,
                0.02,
            );
            p.accent = Some(aura);
        } else {
            // Overlapping outer tongues converge below the glowing heart
            // and climb past it at staggered heights. Their flat profiles
            // follow the core's circumference, not a fixed world axis;
            // the rising pigment ramp reads as flame rather than petals.
            for (k, height) in [0.16, 0.30, 0.20, 0.35, 0.17, 0.28].into_iter().enumerate() {
                let a = k as f32 * TAU / 6.0 + 0.3;
                let out = Vec3::new(a.cos(), 0.0, a.sin());
                let across = Vec3::Y.cross(out);
                let curl = across * if k.is_multiple_of(2) { 0.055 } else { -0.04 };
                p.matte.tube_framed_gradient(
                    &[
                        out * 0.025 - Vec3::Y * 0.12,
                        out * 0.125 - Vec3::Y * 0.025,
                        out * 0.12 + Vec3::Y * height * 0.45 + curl * 0.35,
                        out * 0.07 + Vec3::Y * height + curl,
                    ],
                    &[
                        Vec2::new(0.045, 0.036),
                        Vec2::new(0.074, 0.048),
                        Vec2::new(0.044, 0.031),
                        Vec2::splat(0.003),
                    ],
                    10,
                    [Vec3::new(0.70, 0.11, 0.025), Vec3::new(1.0, 0.47, 0.07)],
                    across,
                );
            }
        }
    });
    if l.style == Style::Wisp {
        // Share one underlying mesh across differently stretched and rotated
        // tongues, rather than duplicating their curved geometry.
        let tongue = kit.part("flame_tongue", |p| {
            p.accent = Some(aura);
            let h = 0.40;
            let out = Vec3::X * 0.04;
            let curl = Vec3::Z * 0.06;
            tube(
                &mut p.glow,
                &[
                    out,
                    out * 1.4 + Vec3::Y * h * 0.4 + curl * 0.5,
                    out + Vec3::Y * h * 0.75 - curl * 0.3,
                    Vec3::Y * h + curl,
                ],
                &[(0.075, 0.05), (0.06, 0.04), (0.03, 0.02), (0.003, 0.003)],
                Vec3::ONE,
            );
        });
        kit.rig.wisp_flames = Some(Box::new(std::array::from_fn(|index| {
            let flame = kit
                .commands
                .spawn((wisp_flame_pose(0.0, index, 0.0, 0.0), Visibility::default()))
                .id();
            kit.commands
                .entity(flame)
                .with_children(|p| tongue.attach(p));
            kit.commands.entity(core).add_child(flame);
            flame
        })));
        // A brighter golden heart inside the flames.
        kit.attach(core, Transform::IDENTITY, "heart", |p| {
            p.accent = Some(Accent::Amber);
            p.glow
                .blob(Vec3::Y * 0.02, Vec3::splat(0.085), 1, 0.0, Vec3::ONE);
        });
    }
    if l.style == Style::Ice {
        for (side, arm) in [(1.0f32, J::ArmL), (-1.0, J::ArmR)] {
            kit.joint(
                arm,
                core,
                Vec3::new(side * 0.42, -0.1, 0.0),
                &format!("shard{side}"),
                |p| {
                    p.accent = Some(aura);
                    p.satin.smooth = false;
                    p.satin.sides_mul = 1;
                    p.glow.smooth = false;
                    p.glow.sides_mul = 1;
                    for k in 0..4 {
                        let dir = Vec3::new(side * 0.3, -1.0, 0.2 * (k as f32 - 1.5)).normalize();
                        ice_shard(
                            p,
                            Vec3::new(0.0, 0.0, (k as f32 - 1.5) * 0.022),
                            dir * (0.32 + k as f32 * 0.04),
                            0.045 + k as f32 * 0.004,
                            Vec3::new(0.22, 0.5, 0.69).lerp(l.skin, k as f32 * 0.18),
                        );
                    }
                },
            );
        }
    }
    let mote = kit.part("mote", |p| {
        p.accent = Some(aura);
        p.glow
            .blob(Vec3::ZERO, Vec3::splat(0.035), 0, 0.0, Vec3::ONE);
    });
    let count = 6;
    for index in 0..count {
        let (at, size) = floater_mote(
            l.style == Style::Ice,
            Vec3::Y * FLOATER_HOVER,
            0.0,
            0.0,
            index as f32,
            count as f32,
        );
        let e = kit
            .commands
            .spawn((
                Transform::from_translation(at).with_scale(Vec3::splat(size)),
                Visibility::default(),
            ))
            .id();
        kit.commands.entity(e).with_children(|p| mote.attach(p));
        kit.commands.entity(lift).add_child(e);
        kit.rig.segments.push(e);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::creatures::rogue_tests::spawn_one;

    #[test]
    fn wisp_outer_flames_carry_a_rising_pigment_ramp_around_the_heart() {
        use bevy::mesh::VertexAttributeValues;
        let (world, rig, _, meshes) = spawn_one(&Look::of(CreatureModel::Wisp, 42));
        let core = rig.joint(J::Core).unwrap();
        let mut base = false;
        let mut tip = false;
        let mut widest = 0.0f32;
        // The authored palette uses sRGB, but emitted vertex colors are
        // decoded to linear light before rendering.
        let warm_base = Color::srgb(0.0, 0.22, 0.0).to_linear().green;
        let warm_tip = Color::srgb(0.0, 0.34, 0.0).to_linear().green;
        // The outer flame belongs directly to the core. Exclude its
        // independently instanced luminous tongues and heart attachment.
        for child in world.get::<Children>(core).unwrap().iter() {
            let Some(mesh) = world.get::<Mesh3d>(child).and_then(|m| meshes.get(&m.0)) else {
                continue;
            };
            let Some(VertexAttributeValues::Float32x3(positions)) =
                mesh.attribute(Mesh::ATTRIBUTE_POSITION)
            else {
                panic!("outer flame positions");
            };
            let Some(VertexAttributeValues::Float32x4(colors)) =
                mesh.attribute(Mesh::ATTRIBUTE_COLOR)
            else {
                panic!("outer flame pigments");
            };
            for (&p, &color) in positions.iter().zip(colors) {
                let p = Vec3::from(p);
                assert!(p.is_finite());
                widest = widest.max(p.with_y(0.0).length());
                base |= p.y < -0.075 && color[1] < warm_base;
                tip |= p.y > 0.31 && color[1] > warm_tip;
            }
        }
        assert!(
            base && tip,
            "the outer flame must rise and warm toward its tips"
        );
        assert!(
            (0.14..0.24).contains(&widest),
            "the outer flame must frame its luminous heart: {widest:.3}"
        );
    }

    #[test]
    fn wisp_tongues_share_one_mesh_and_stay_rooted_to_the_heart() {
        let (world, rig, _, _) = spawn_one(&Look::of(CreatureModel::Wisp, 42));
        let core = rig.joint(J::Core).unwrap();
        let flames = rig.wisp_flames.as_ref().unwrap();
        let handles = flames.map(|flame| {
            assert_eq!(world.get::<ChildOf>(flame).unwrap().parent(), core);
            assert_eq!(
                world.get::<Transform>(flame).unwrap().translation,
                Vec3::ZERO
            );
            let children = world.get::<Children>(flame).unwrap();
            let mesh = children
                .iter()
                .find(|&e| world.get::<Mesh3d>(e).is_some())
                .expect("each tongue is rendered");
            assert!(world.get::<BodySurface>(mesh).is_some());
            world.get::<Mesh3d>(mesh).unwrap().0.id()
        });
        assert!(handles.iter().all(|&id| id == handles[0]));
        assert_eq!(rig.segments.len(), 6, "motes remain a separate aura layout");
        let (_, ice, _, _) = spawn_one(&Look::of(CreatureModel::Ice, 42));
        assert!(ice.wisp_flames.is_none());
    }

    #[test]
    fn wisp_tongues_flicker_independently_and_quiet_on_death() {
        use crate::creatures::animation::DeathMotion;
        use crate::creatures::rogue_tests::animate_look;
        let (mut app, root) = animate_look(Look::of(CreatureModel::Wisp, 42), 12, |_| Vec3::ZERO);
        let flames = **app
            .world()
            .get::<Rig>(root)
            .unwrap()
            .wisp_flames
            .as_ref()
            .unwrap();
        let mut low = [f32::INFINITY; 3];
        let mut high = [f32::NEG_INFINITY; 3];
        let mut first = [Quat::IDENTITY; 3];
        let mut change = [0.0f32; 3];
        let mut independent = 0.0f32;
        for frame in 0..80 {
            app.update();
            let scales = flames.map(|flame| app.world().get::<Transform>(flame).unwrap().scale.y);
            independent = independent.max((scales[0] / 1.3 - scales[1] / 0.9).abs());
            for (i, flame) in flames.into_iter().enumerate() {
                let transform = app.world().get::<Transform>(flame).unwrap();
                assert_eq!(transform.translation, Vec3::ZERO);
                assert!(transform.scale.is_finite() && transform.scale.min_element() > 0.65);
                low[i] = low[i].min(transform.scale.y);
                high[i] = high[i].max(transform.scale.y);
                if frame == 0 {
                    first[i] = transform.rotation;
                }
                change[i] = change[i].max(transform.rotation.angle_between(first[i]));
            }
        }
        assert!(low.into_iter().zip(high).all(|(a, b)| b - a > 0.12));
        assert!(change.into_iter().all(|angle| angle > 0.12));
        assert!(
            independent > 0.08,
            "the tongues must not breathe as one rigid scale"
        );
        let mut anim = app.world_mut().get_mut::<Anim>(root).unwrap();
        anim.preview_death(DeathMotion::Collapse);
        anim.dead = Some(1.0);
        app.update();
        for (i, flame) in flames.into_iter().enumerate() {
            let transform = app.world().get::<Transform>(flame).unwrap();
            let still = wisp_flame_pose(0.0, i, 0.0, 0.0);
            assert_eq!(transform.translation, still.translation);
            assert!(transform.scale.abs_diff_eq(still.scale, 1e-5));
            assert!(transform.rotation.abs_diff_eq(still.rotation, 1e-5));
        }
    }

    #[test]
    fn dramatic_floaters_surge_then_rejoin_the_shared_settled_pose() {
        use crate::creatures::animation::DeathMotion;
        use crate::creatures::rogue_tests::animate_look;

        for model in [CreatureModel::Ice, CreatureModel::Wisp] {
            let (mut app, root) = animate_look(Look::of(model, 42), 12, |_| Vec3::ZERO);
            let rig = app.world().get::<Rig>(root).unwrap();
            let core = rig.joint(J::Core).unwrap();
            let motes = rig.segments.clone();
            let mut parts = vec![core];
            parts.extend(motes.iter().copied());
            if let Some(flames) = &rig.wisp_flames {
                parts.extend(flames.iter().copied());
            }
            for arm in [J::ArmL, J::ArmR] {
                parts.extend(rig.joint(arm));
            }
            let sample = |app: &App| {
                let center = app.world().get::<Transform>(core).unwrap();
                let radius = motes
                    .iter()
                    .map(|m| {
                        let offset = app.world().get::<Transform>(*m).unwrap().translation
                            - center.translation;
                        offset.with_y(0.0).length()
                    })
                    .sum::<f32>()
                    / motes.len() as f32;
                (center.scale, radius)
            };
            let snapshot = |app: &App| {
                parts
                    .iter()
                    .map(|part| *app.world().get::<Transform>(*part).unwrap())
                    .collect::<Vec<_>>()
            };
            let live = sample(&app);
            {
                let mut anim = app.world_mut().get_mut::<Anim>(root).unwrap();
                anim.preview_death(DeathMotion::Dramatic);
                anim.dead = Some(0.37);
            }
            app.update();
            let surge = sample(&app);
            assert!(
                surge.0.min_element() > live.0.min_element() * 1.10,
                "{model:?}: the core should swell"
            );
            assert!(
                surge.1 > live.1 + 0.14,
                "{model:?}: the aura should fan outward"
            );
            app.world_mut().get_mut::<Anim>(root).unwrap().dead = Some(1.0);
            app.update();
            let settled = snapshot(&app);
            {
                let mut anim = app.world_mut().get_mut::<Anim>(root).unwrap();
                anim.preview_death(DeathMotion::Collapse);
                anim.dead = Some(1.0);
            }
            app.update();
            for (actual, expected) in snapshot(&app).iter().zip(&settled) {
                assert!(
                    actual.translation.abs_diff_eq(expected.translation, 1e-5)
                        && actual.scale.abs_diff_eq(expected.scale, 1e-5)
                        && actual.rotation.abs_diff_eq(expected.rotation, 1e-5),
                    "{model:?}: dramatic energy must fully dissipate"
                );
            }
        }
    }

    #[test]
    fn floater_motes_form_an_aura_before_the_first_update() {
        for model in [CreatureModel::Ice, CreatureModel::Wisp] {
            let (world, rig, _, _) = spawn_one(&Look::of(model, 42));
            let local = |joint| world.get::<Transform>(joint).unwrap();
            let center = local(rig.joint(J::Core).unwrap()).translation;
            let motes: Vec<_> = rig.segments.iter().copied().map(local).collect();
            assert_eq!(motes.len(), 6);
            for mote in &motes {
                let offset = mote.translation - center;
                let radius = offset.with_y(0.0).length();
                assert!(
                    mote.translation.y > 0.9 && (0.12..0.37).contains(&radius),
                    "{model:?}: mote at {:?} is outside the core aura",
                    mote.translation
                );
                assert!(mote.scale.is_finite() && mote.scale.x >= 0.0 && mote.scale.x <= 1.0);
            }
            for (i, a) in motes.iter().enumerate() {
                for b in &motes[i + 1..] {
                    assert!(
                        a.translation.distance(b.translation) > 0.10,
                        "{model:?}: overlapping motes at spawn"
                    );
                }
            }
            if model == CreatureModel::Wisp {
                let smallest = motes.iter().map(|m| m.scale.x).fold(1.0, f32::min);
                let largest = motes.iter().map(|m| m.scale.x).fold(0.0, f32::max);
                assert!(
                    largest - smallest > 0.7,
                    "embers must start at staggered ages"
                );
            }
        }
    }
}
