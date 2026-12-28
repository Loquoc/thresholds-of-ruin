use super::*;
use bevy::time::TimeUpdateStrategy;
use std::time::Duration;

#[test]
fn lineup_keeps_the_stage_fill_and_uses_only_the_key_for_shadows() {
    for lineup in [false, true] {
        let mut world = World::new();
        stage_lights(&mut world.commands(), lineup);
        crate::scene::studio_lights_with_cascades(&mut world.commands(), 3);
        world.flush();
        let mut lamps = world.query::<&PointLight>();
        assert_eq!(lamps.iter(&world).count(), 12);
        assert_eq!(
            lamps
                .iter(&world)
                .filter(|light| light.shadow_maps_enabled)
                .count(),
            if lineup { 0 } else { 3 }
        );
        assert_eq!(
            world
                .query::<&DirectionalLight>()
                .iter(&world)
                .filter(|light| light.shadow_maps_enabled)
                .count(),
            1
        );
    }
}

fn lineup_app() -> App {
    let mut app = lineup_resources();
    app.add_systems(Update, lineup);
    app
}

fn lineup_resources() -> App {
    let mut app = App::new();
    let mut materials = Assets::<StandardMaterial>::default();
    let library = PropLibrary::new(PropMaterials::new(&mut materials));
    app.add_plugins((MinimalPlugins, crate::review_clock::ReviewClockPlugin))
        .add_message::<AppExit>()
        .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs(10)))
        .insert_resource(Diagnostics {
            lineups: true,
            capture: Some(std::env::temp_dir().join("unused-lineup-capture")),
            capture_warmup: 2.0,
            ..default()
        })
        .insert_resource(library)
        .init_resource::<Assets<Mesh>>()
        .init_resource::<Assets<CaveMaterial>>()
        .init_resource::<Lineup>();
    app
}

#[test]
fn lighting_warmup_spends_no_preview_or_review_time() {
    for hz in [None, Some(50)] {
        let mut app = lineup_resources();
        let frames = crate::startup::Presented::default();
        app.insert_resource(frames.clone())
            .add_systems(PreUpdate, prepare_lineup_view)
            .add_systems(Update, lineup.run_if(stage_ready));
        app.world_mut().spawn((
            Camera3d::default(),
            Camera {
                is_active: false,
                ..default()
            },
        ));
        if let Some(rate) = hz {
            app.world_mut().resource_mut::<Diagnostics>().review_step_hz = hz;
            app.insert_resource(crate::review_clock::ReviewStep::new(rate).unwrap());
        }
        for _ in 0..2 {
            app.update();
            assert!(app.world().resource::<Lineup>().shown.is_none());
            assert_eq!(app.world().resource::<Time>().elapsed(), Duration::ZERO);
        }
        frames.record();
        app.update();
        let state = app.world().resource::<Lineup>();
        assert_eq!(state.shown, Some(0));
        let elapsed = if hz.is_some() { 0.02 } else { 0.0 };
        assert_eq!(state.elapsed, elapsed);
        assert_eq!(app.world().resource::<Time>().elapsed_secs(), elapsed);
    }
}

#[test]
fn jump_start_waits_for_stable_intervals_once_and_caps_the_wait() {
    for slow in [false, true] {
        let mut app = lineup_resources();
        let frames = crate::startup::Presented::default();
        app.insert_resource(frames.clone())
            .add_systems(Startup, configure_jump_clock)
            .add_systems(PreUpdate, prepare_lineup_view);
        app.world_mut().resource_mut::<Diagnostics>().jump = true;
        app.world_mut().spawn((
            Camera3d::default(),
            Camera {
                is_active: false,
                ..default()
            },
        ));
        app.update();
        for i in 0..=14 {
            let ms = if !slow && (4..=8).contains(&i) && i != 5 {
                16
            } else {
                120
            };
            app.insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_millis(
                ms,
            )));
            frames.record();
            app.update();
            let advancing = i >= if slow { 12 } else { 8 };
            assert_eq!(
                !app.world().resource::<Time>().delta().is_zero(),
                advancing,
                "frame {i}"
            );
            assert_eq!(
                !app.world().resource::<Time<Virtual>>().elapsed().is_zero(),
                advancing
            );
        }
    }
}

#[test]
fn jumping_lineup_keeps_cues_and_pose_steps_together_after_a_stall() {
    let mut app = lineup_app();
    {
        let mut diagnostics = app.world_mut().resource_mut::<Diagnostics>();
        diagnostics.jump = true;
        diagnostics.capture = None;
    }
    app.add_systems(Startup, configure_jump_clock);
    app.add_systems(
        Update,
        (lineup_jumps, creatures::refresh_pose, creatures::animate)
            .chain()
            .after(lineup),
    );
    let mut seen = [false; 5];
    for _ in 0..44 {
        app.update();
        let world = app.world();
        let state = world.resource::<Lineup>();
        let clock = world.resource::<Time<Virtual>>();
        assert!(clock.delta_secs() <= 0.033334);
        assert!((state.elapsed - clock.elapsed_secs()).abs() < 1e-5);
        if clock.elapsed().is_zero() {
            let lead = state.group[0];
            let lift = world
                .get::<creatures::Rig>(lead)
                .unwrap()
                .joint(creatures::J::Lift)
                .unwrap();
            let yaw = world
                .get::<Transform>(lift)
                .unwrap()
                .rotation
                .to_euler(EulerRot::YXZ)
                .0;
            assert!((yaw - world.get::<Anim>(lead).unwrap().yaw).abs() < 0.02);
            assert!(world.get::<creatures::PoseRefresh>(lead).is_none());
        }
        for (index, actor) in state.group.iter().enumerate() {
            if let Some((Move::Jump, phase)) = world.get::<Anim>(*actor).unwrap().action {
                if !seen[index] {
                    assert!(phase < 0.03, "actor {index} entered at {phase}");
                }
                seen[index] = true;
            }
        }
    }
    assert_eq!(seen, [true; 5]);
}

#[test]
fn antic_motion_capture_keeps_the_family_after_the_last_named_shot() {
    let mut app = lineup_app();
    {
        let mut diagnostics = app.world_mut().resource_mut::<Diagnostics>();
        diagnostics.antic = Some(3);
        diagnostics.capture_every = Some(0.2);
    }
    app.update();
    let first = app.world().resource::<Lineup>().group.clone();
    {
        let mut state = app.world_mut().resource_mut::<Lineup>();
        state.shot = LINEUP_SHOTS.len();
        state.elapsed = 5.8;
        state.next_motion = 6.0;
    }
    app.update();
    let state = app.world().resource::<Lineup>();
    assert_eq!(state.group, first);
    assert_eq!(state.shown, Some(0));
    assert_eq!(state.elapsed, 6.0);
    assert!(state.next_motion > 6.0);
}

#[test]
fn slow_lineup_frames_request_the_first_view_without_waiting_on_clamped_animation_time() {
    let mut app = lineup_app();
    for _ in 0..3 {
        app.update();
    }
    let state = app.world().resource::<Lineup>();
    assert_eq!(
        state.shown,
        Some(0),
        "slow startup must not skip the first family"
    );
    assert_eq!(state.group.len(), 5);
    assert_eq!(
        state.shot, 1,
        "slow frames must reach the first full-line capture"
    );
    assert_eq!(
        app.world_mut()
            .query_filtered::<Entity, With<Screenshot>>()
            .iter(app.world())
            .count(),
        1
    );
}

fn screenshot(app: &mut App) -> Entity {
    let world = app.world_mut();
    world
        .query_filtered::<Entity, With<Screenshot>>()
        .single(world)
        .unwrap()
}

fn camera_x(app: &mut App) -> f32 {
    let world = app.world_mut();
    world
        .query_filtered::<&Transform, With<Camera3d>>()
        .single(world)
        .unwrap()
        .translation
        .x
}

#[test]
fn slow_lineup_readbacks_preserve_each_view_and_render_new_families_before_capture() {
    for warmup in [2.0, 0.1] {
        let mut app = lineup_app();
        app.world_mut().resource_mut::<Diagnostics>().capture_warmup = warmup;
        app.world_mut().spawn((
            Camera3d::default(),
            Projection::default(),
            Transform::default(),
        ));
        app.update();
        app.update();
        let first = screenshot(&mut app);
        assert_eq!(app.world().resource::<Lineup>().shot, 1);
        assert_eq!(camera_x(&mut app), 6.6);
        // An incomplete GPU readback must retain both the view and the family,
        // even when another 200 seconds of real frame time passes.
        for _ in 0..20 {
            app.update();
        }
        assert_eq!(screenshot(&mut app), first);
        assert_eq!(app.world().resource::<Lineup>().shown, Some(0));
        assert_eq!(app.world().resource::<Lineup>().shot, 1);
        assert_eq!(camera_x(&mut app), 6.6);
        for (shot, x) in [(2, 3.4), (3, 5.0)] {
            let pending = screenshot(&mut app);
            app.world_mut().despawn(pending);
            app.update();
            assert_eq!(app.world().resource::<Lineup>().shot, shot);
            assert_eq!(app.world().resource::<Lineup>().shown, Some(0));
            assert_eq!(camera_x(&mut app), x);
            screenshot(&mut app);
        }
        let pending = screenshot(&mut app);
        app.world_mut().despawn(pending);
        app.update();
        assert_eq!(app.world().resource::<Lineup>().shown, Some(1));
        assert_eq!(app.world().resource::<Lineup>().shot, 3);
        let world = app.world_mut();
        assert_eq!(
            world
                .query_filtered::<Entity, With<Screenshot>>()
                .iter(world)
                .count(),
            0,
            "the new family needs a rendered frame before its first capture"
        );
        app.update();
        assert_eq!(app.world().resource::<Lineup>().shown, Some(1));
        assert_eq!(app.world().resource::<Lineup>().shot, 4);
        assert_eq!(camera_x(&mut app), 6.6);
        screenshot(&mut app);
    }
}

#[test]
fn every_bestiary_creature_has_a_model_and_families_filter_the_line_ups() {
    let names = everyone();
    assert_eq!(
        names.len(),
        55,
        "original roster plus all 21 Dungeon Hall forms"
    );
    assert_eq!(
        names.iter().collect::<std::collections::HashSet<_>>().len(),
        names.len()
    );
    for name in &names {
        assert_ne!(
            crate::showcase::creature(name),
            tor_client_3d_model::CreatureModel::Placeholder,
            "{name}"
        );
    }
    for (index, name) in names.iter().enumerate() {
        let (row, i) = row_of(index);
        assert_eq!(ROWS[row][i], *name);
        assert_eq!(row_start(row) + i, index);
    }
    let diagnostics = Diagnostics {
        families: parse_families(" Venus Flytrap, DRAGON, dragon ").unwrap(),
        ..default()
    };
    assert_eq!(roster(&diagnostics), vec!["dragon", "venus flytrap"]);
    assert_eq!(roster(&Diagnostics::default()), names);
    assert_eq!(
        parse_families("warrior, Nymph").unwrap(),
        ["Warrior", "nymph"]
    );
    for invalid in ["", " ", "nymph,", "Mage, ,dragon", "Warrior,unknown"] {
        assert!(parse_families(invalid).is_err(), "{invalid:?}");
    }
}

#[test]
fn lineup_capture_deadlines_preserve_motion_frames_on_slow_updates() {
    assert_eq!(lineup_capture_deadline(3.9, 2.0, 0.0, Some(0.5)), 2.5);
    assert_eq!(lineup_capture_deadline(4.8, 2.0, 3.0, Some(0.5)), 3.0);
    // A coincident named shot leaves the same motion deadline for the next
    // free update rather than issuing two readbacks for one render target.
    assert_eq!(lineup_capture_deadline(5.8, 2.0, 4.8, Some(0.5)), 4.8);
    assert_eq!(lineup_capture_deadline(3.9, 2.0, 0.0, None), 3.9);
    assert_eq!(lineup_capture_deadline(3.9, 2.0, 0.0, Some(f32::NAN)), 3.9);
}

#[test]
fn automatic_redressing_waits_for_the_presented_lineup_clock() {
    let mut app = App::new();
    let mut materials = Assets::<StandardMaterial>::default();
    app.add_plugins(MinimalPlugins)
        .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs(10)))
        .insert_resource(Diagnostics {
            lineups: true,
            wardrobe_cycle: Some(1.5),
            ..default()
        })
        .insert_resource(PropLibrary::new(PropMaterials::new(&mut materials)))
        .init_resource::<Assets<Mesh>>()
        .init_resource::<Lineup>()
        .insert_resource(Dress {
            wardrobe: creatures::Wardrobe::Ranger,
            since: 0.0,
        })
        .add_systems(Update, redress);
    app.update();
    app.update();
    assert_eq!(
        app.world().resource::<Dress>().wardrobe,
        creatures::Wardrobe::Ranger,
        "GPU readback stalls must not cycle outfits on unpresented frames"
    );
    app.world_mut().resource_mut::<Lineup>().elapsed = 1.5;
    app.update();
    assert_eq!(
        app.world().resource::<Dress>().wardrobe,
        creatures::Wardrobe::Knight
    );
    app.update();
    assert_eq!(
        app.world().resource::<Dress>().wardrobe,
        creatures::Wardrobe::Knight,
        "one presented deadline triggers only one wardrobe change"
    );
    app.world_mut().resource_mut::<Lineup>().elapsed = 3.0;
    app.update();
    assert_eq!(
        app.world().resource::<Dress>().wardrobe,
        creatures::Wardrobe::Courtier
    );
}

#[test]
fn pending_lineup_capture_holds_the_actual_action_pose_and_resumes_after_readback() {
    let mut app = lineup_app();
    app.add_systems(Update, creatures::animate.after(lineup));
    app.update();
    let actor = app.world().resource::<Lineup>().group[0];
    app.world_mut()
        .get_mut::<Anim>(actor)
        .unwrap()
        .act(Move::Jump);
    app.update();
    screenshot(&mut app);
    let phase = app.world().get::<Anim>(actor).unwrap().action.unwrap().1;
    let transforms = |app: &mut App| {
        app.world_mut()
            .query::<(Entity, &Transform)>()
            .iter(app.world())
            .map(|(id, transform)| (id, *transform))
            .collect::<Vec<_>>()
    };
    let held = transforms(&mut app);
    for _ in 0..8 {
        app.update();
    }
    assert_eq!(
        app.world().get::<Anim>(actor).unwrap().action.unwrap().1,
        phase,
        "GPU readback latency must not age the captured action"
    );
    assert_eq!(
        transforms(&mut app),
        held,
        "all posed joints and hanging cloth stay frozen"
    );
    let pending = screenshot(&mut app);
    app.world_mut().despawn(pending);
    app.update();
    assert!(
        app.world().get::<Anim>(actor).unwrap().action.unwrap().1 > phase,
        "animation resumes once readback completes"
    );
}

#[test]
fn beast_antic_framing_contains_the_lap_at_different_aspects_and_angles() {
    for aspect_ratio in [0.75, 1.6, 2.0] {
        let lens = PerspectiveProjection {
            aspect_ratio,
            ..default()
        };
        let tan_y = (lens.fov * 0.5).tan();
        let projection = Projection::Perspective(lens);
        for angle in [0.0, 0.8, 1.57] {
            let diagnostics = Diagnostics {
                azimuth: Some(angle),
                ..default()
            };
            let (focus, offset) = beast_antic_camera(3.4, 1.7, &projection, &diagnostics);
            let eye = focus + Quat::from_rotation_y(angle) * offset;
            let view = Transform::from_translation(eye).looking_at(focus, Vec3::Y);
            for step in 0..=32 {
                let phase = std::f32::consts::TAU * step as f32 / 32.0;
                let at = Vec3::new(3.4, -0.5, 1.2)
                    + Quat::from_rotation_y(-0.45)
                        * Vec3::new(1.0 - phase.cos(), 0.0, phase.sin())
                        * 0.7;
                for point in [at, at + Vec3::Y * 1.7] {
                    let local = view.rotation.inverse() * (point - eye);
                    assert!(local.y.abs() < -local.z * tan_y);
                    assert!(local.x.abs() < -local.z * tan_y * aspect_ratio);
                }
            }
        }
    }
}
