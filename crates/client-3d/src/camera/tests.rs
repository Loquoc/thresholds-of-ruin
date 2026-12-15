use super::*;
use bevy::asset::{AssetEvent, AssetPlugin};

#[test]
fn middle_drag_keeps_motion_across_frames_and_resets_between_drags() {
    for frames in [1, 4, 30, 60, 120] {
        let (net, _commands) = crate::net::test_channel();
        let mut app = App::new();
        app.insert_resource(net)
            .init_resource::<Game>()
            .init_resource::<CameraRig>()
            .init_resource::<crate::interact::Panel>()
            .init_resource::<ButtonInput<KeyCode>>()
            .init_resource::<ButtonInput<MouseButton>>()
            .init_resource::<Time>()
            .add_message::<MouseMotion>()
            .add_message::<MouseWheel>()
            .add_systems(Update, input);
        let mut drag = |held: bool, dx| {
            let mut mouse = app.world_mut().resource_mut::<ButtonInput<MouseButton>>();
            mouse.clear();
            if held {
                mouse.press(MouseButton::Middle);
            } else {
                mouse.release(MouseButton::Middle);
            }
            app.world_mut().write_message(MouseMotion {
                delta: Vec2::new(dx, 0.),
            });
            app.update();
            app.world().resource::<CameraRig>().facing
        };
        for _ in 0..frames {
            drag(true, 60. / frames as f32);
        }
        assert_eq!(drag(true, 0.), 4, "{frames} frames");
        assert_eq!(drag(true, 11.), 5);
        assert_eq!(drag(true, -30.), 3);
        assert_eq!(drag(false, -50.), 3);
        assert_eq!(drag(true, -13.), 3);
        assert_eq!(drag(true, -2.), 2);
    }
}

#[test]
fn delayed_hurt_flash_follows_presentation_time_across_a_hitch() {
    use crate::playback::Pace;
    let mut app = App::new();
    app.init_resource::<Time>()
        .init_resource::<Game>()
        .insert_resource(Pace(0.5))
        .add_systems(Update, torch_flicker);
    let mut game = app.world_mut().resource_mut::<Game>();
    game.schedule_hurt(0.5);
    game.schedule_hurt(0.55);
    let mut step = |ms, rate| {
        app.world_mut().resource_mut::<Pace>().0 = rate;
        app.world_mut()
            .resource_mut::<Time>()
            .advance_by(std::time::Duration::from_millis(ms));
        app.update();
        app.world().resource::<Game>().hurt
    };
    for _ in 0..4 {
        assert_eq!(step(200, 0.5), 0.0);
    }
    assert_eq!(step(200, 0.0), 0.0);
    // Both contacts occur during one update. The later flash is 50 ms old.
    assert!((step(200, 1.0) - 0.30).abs() < 1e-6);
    assert!((step(100, 0.0) - 0.30).abs() < 1e-6);
    assert!((step(200, 0.5) - 0.20).abs() < 1e-6);
    assert_eq!(step(250, 1.0), 0.0);
}

#[test]
fn dark_torch_leaves_light_visibility_and_recovers_without_changing_shadow_policy() {
    for shadow_maps_enabled in [true, false] {
        let mut app = App::new();
        app.init_resource::<Time>()
            .init_resource::<Game>()
            .add_systems(Update, torch_flicker);
        let torch = app
            .world_mut()
            .spawn((
                Torch,
                PointLight {
                    shadow_maps_enabled,
                    ..default()
                },
            ))
            .id();
        for lit in [true, false, true] {
            let mut view = crate::test_support::view(1);
            view.visible.push(tor_protocol::CellView {
                key: "foot".into(),
                position: view.feet,
                wall: false,
                lit,
                door: None,
                trap: None,
                stairs_up: false,
                stairs_down: false,
                material: String::new(),
                asset: None,
                object_presentation: None,
                place_hint: false,
                style: None,
                visible_faces: 0,
                face_overrides: vec![],
            });
            app.world_mut().resource_mut::<Game>().view = Some(view);
            app.update();
            let light = app.world().get::<PointLight>(torch).unwrap();
            assert_eq!(light.shadow_maps_enabled, shadow_maps_enabled);
            assert_eq!(light.intensity > 0.0, lit);
            let expected = if lit {
                Visibility::Inherited
            } else {
                Visibility::Hidden
            };
            assert_eq!(app.world().get::<Visibility>(torch), Some(&expected));
        }
    }
}

#[test]
fn observer_interpolates_a_neighbor_and_places_a_coalesced_or_cross_floor_move() {
    let start = stand(IVec3::ZERO);
    let neighbor = stand(IVec3::X);
    let moving = observed_position(start, neighbor, 0.04);
    assert!(start.x < moving.x && moving.x < neighbor.x);
    assert_eq!(observed_position(moving, neighbor, 0.2), neighbor);
    for cell in [IVec3::X * 7, IVec3::new(0, 0, -18)] {
        assert_eq!(observed_position(start, stand(cell), 0.01), stand(cell));
    }
}

#[test]
fn inventory_framing_centers_the_actor_in_the_uncovered_region_without_turning_the_camera() {
    let perspective = PerspectiveProjection {
        aspect_ratio: 1.6,
        ..default()
    };
    let matrix = bevy::math::proj::perspective(
        perspective.fov,
        perspective.aspect_ratio,
        perspective.near,
        perspective.far,
    );
    let projection = Projection::Perspective(perspective);
    let closed = framed_camera(Vec3::ZERO, Vec3::NEG_Z, 14., &projection, 0.);
    let open = framed_camera(Vec3::ZERO, Vec3::NEG_Z, 14., &projection, 0.54);
    let screen_x = |camera: &Transform| {
        let clip = matrix * camera.to_matrix().inverse() * Vec3::ZERO.extend(1.);
        clip.x / clip.w * 0.5 + 0.5
    };
    assert!((screen_x(&closed) - 0.5).abs() < 1e-5);
    assert!((screen_x(&open) - 0.23).abs() < 1e-5);
    assert!((closed.rotation.dot(open.rotation).abs() - 1.).abs() < 1e-5);
    assert!(
        (closed.translation - Vec3::new(0., 14. * 0.95f32.sin(), 14. * 0.95f32.cos())).length()
            < 1e-5
    );
}

#[test]
fn live_terrain_allocates_only_the_warmup_surface_before_disclosure() {
    let mut app = App::new();
    app.insert_resource(crate::render_profile::RenderProfile::full())
        .init_resource::<Assets<Mesh>>()
        .init_resource::<Assets<StandardMaterial>>()
        .init_resource::<Assets<CaveMaterial>>()
        .init_resource::<CameraRig>()
        .init_resource::<crate::Diagnostics>()
        .init_resource::<Assets<Image>>()
        .add_systems(Startup, crate::setup)
        .add_systems(Update, update_cave_params);
    app.update();
    let palette = app.world().resource::<Palette>();
    let materials = app.world().resource::<Assets<CaveMaterial>>();
    assert_eq!(materials.len(), 1);
    let rock = materials.get(&palette.cave_mat).unwrap();
    assert_eq!(rock.extension.params.light.w, 0.0);
}

fn fixture() -> (App, Handle<CaveMaterial>, Entity) {
    let mut app = App::new();
    app.add_plugins((MinimalPlugins, AssetPlugin::default()))
        .init_asset::<CaveMaterial>()
        .init_resource::<CameraRig>()
        .add_systems(Update, update_cave_params);
    let material = app
        .world_mut()
        .resource_mut::<Assets<CaveMaterial>>()
        .add(CaveMaterial {
            base: StandardMaterial::default(),
            extension: CaveExtension {
                params: crate::cave::CaveParams::default(),
                lattice: None,
                sums: None,
            },
        });
    app.insert_resource(Palette {
        ring: default(),
        cave_mat: material.clone(),
        surface_mats: HashMap::from([(cave::CaveSurface::Sculpted, material.clone())]),
        mixed_mats: default(),
        crystal_mat: default(),
        hostile_ring: default(),
    });
    let camera = app
        .world_mut()
        .spawn((Camera3d::default(), Transform::from_xyz(3.0, 10.0, 8.0)))
        .id();
    app.update();
    modifications(&mut app, &material);
    (app, material, camera)
}

#[test]
fn newly_disclosed_surfaces_share_handles_and_receive_the_current_camera() {
    use cave::CaveSurface::{GreyMist, Sculpted, Stone};

    let (mut app, warm, camera) = fixture();
    let (key, _) =
        cave::MixKey::canonical(Stone, default(), GreyMist, default(), 0.5, default()).unwrap();
    let (stone, mix) = app
        .world_mut()
        .resource_scope(|world, mut palette: Mut<Palette>| {
            let mut materials = world.resource_mut::<Assets<CaveMaterial>>();
            assert_eq!(palette.surface_mat(Sculpted, &mut materials), warm);
            let stone = palette.surface_mat(Stone, &mut materials);
            let mix = palette.mixed_mat(key, &mut materials);
            assert_eq!(palette.surface_mat(Stone, &mut materials), stone);
            assert_eq!(palette.mixed_mat(key, &mut materials), mix);
            assert_eq!(materials.len(), 3);
            (stone, mix)
        });
    let eye = Vec3::new(4.0, 5.0, 6.0);
    app.world_mut()
        .get_mut::<Transform>(camera)
        .unwrap()
        .translation = eye;
    app.update();
    let materials = app.world().resource::<Assets<CaveMaterial>>();
    let stone = materials.get(&stone).unwrap();
    let mix = materials.get(&mix).unwrap();
    assert_eq!(stone.base.perceptual_roughness, Stone.roughness());
    assert_eq!(
        stone.extension.params.light.w,
        Stone.visual_def().shader_mode
    );
    assert_eq!(stone.extension.params.camera, eye.extend(1.55));
    assert_eq!(stone.extension.params.wall_a.w, Stone.visual_def().wall_a.w);
    assert_eq!(mix.extension.params.camera, eye.extend(1.55));
    assert_eq!(
        mix.extension.params.wall_a.w,
        GreyMist.visual_def().wall_a.w
    );
    assert_eq!(mix.extension.params.mix_meta, key.cave_params().mix_meta);
}

fn modifications(app: &mut App, material: &Handle<CaveMaterial>) -> usize {
    app.world_mut()
        .resource_mut::<Messages<AssetEvent<CaveMaterial>>>()
        .drain()
        .filter(|event| matches!(event, AssetEvent::Modified { id } if *id == material.id()))
        .count()
}

#[test]
fn portrait_camera_never_drives_the_cave_cutaway() {
    let (mut app, material, world_camera) = fixture();
    let pose = Transform::from_xyz(-100., -50., -80.);
    let portrait = app
        .world_mut()
        .spawn((Camera3d::default(), crate::portrait::PortraitCamera, pose))
        .id();
    app.world_mut()
        .entity_mut(world_camera)
        .get_mut::<Transform>()
        .unwrap()
        .translation = Vec3::new(5., 12., 4.);
    app.update();
    let params = &app
        .world()
        .resource::<Assets<CaveMaterial>>()
        .get(&material)
        .unwrap()
        .extension
        .params;
    assert_eq!(params.camera, Vec3::new(5., 12., 4.).extend(1.55));
    assert_eq!(*app.world().get::<Transform>(portrait).unwrap(), pose);
}

#[test]
fn overlapping_names_prefer_hover_then_hostility_and_release_space_each_frame() {
    let mut world = World::new();
    let [neutral, hostile, remote, separate] = std::array::from_fn(|_| world.spawn_empty().id());
    let mut layout = Nameplates::default();
    for (hovered, expected) in [(true, neutral), (false, hostile)] {
        for reverse in [false, true] {
            for label in [neutral, hostile, remote, separate] {
                let top_left = if label == separate {
                    Vec2::X * 140.0
                } else {
                    Vec2::ZERO
                };
                layout.candidates.push(Nameplate {
                    label,
                    top_left,
                    reserved: Rect::from_corners(top_left, top_left + Vec2::new(130., 25.)),
                    hovered: hovered && label == neutral,
                    hostile: label == hostile || label == remote,
                    distance: if label == remote { 14.0 } else { 3.0 },
                });
            }
            if reverse {
                layout.candidates.reverse();
            }
            let mut shown = Vec::new();
            let mut hidden = Vec::new();
            layout.place([], |id, at| {
                if at.is_some() {
                    shown.push(id)
                } else {
                    hidden.push(id)
                }
            });
            assert_eq!(shown.len(), 2);
            assert!(shown.contains(&expected) && shown.contains(&separate));
            assert_eq!(hidden.len(), 2);
            assert!(hidden.contains(&remote));
            assert!(layout.candidates.is_empty());

            let dock = Rect::from_corners(Vec2::new(20., 5.), Vec2::new(90., 30.));
            layout.candidates.push(Nameplate {
                label: neutral,
                top_left: Vec2::ZERO,
                reserved: Rect::from_corners(Vec2::ZERO, Vec2::new(130., 25.)),
                hovered: true,
                hostile: true,
                distance: 1.0,
            });
            let mut result = Vec::new();
            layout.place([dock], |id, pos| result.push((id, pos)));
            assert_eq!(result, [(neutral, None)]);
        }
    }
}

#[test]
fn actor_following_uses_the_world_camera_even_with_an_offscreen_camera() {
    let mut app = App::new();
    let mut time = Time::<()>::default();
    time.advance_by(std::time::Duration::from_secs_f32(1. / 60.));
    app.insert_resource(time).add_systems(Update, follow_actors);
    app.world_mut()
        .spawn((Camera3d::default(), Transform::from_xyz(0., 10., 8.)));
    let portrait_pose = Transform::from_xyz(-99., -99., -99.);
    let portrait = app
        .world_mut()
        .spawn((
            Camera3d::default(),
            crate::portrait::PortraitCamera,
            portrait_pose,
        ))
        .id();
    let label = app
        .world_mut()
        .spawn((Label, Node::default(), Visibility::Hidden))
        .id();
    let ring = app.world_mut().spawn_empty().id();
    let body = app
        .world_mut()
        .spawn((
            ActorBody {
                appearance: crate::creatures::BodyAppearance::new(
                    CreatureModel::Placeholder,
                    None,
                    None,
                ),
                appearance_key: "fixture".into(),
                wearing: default(),
                hostile: false,
                goal: Vec3::new(2., 0., 3.),
                walk: default(),
                own: false,
                label,
                ring,
                name: "Actor".into(),
                height: 1.8,
            },
            Transform::default(),
        ))
        .id();
    app.update();
    assert!(
        app.world()
            .get::<Transform>(body)
            .unwrap()
            .translation
            .length()
            > 0.
    );
    assert_eq!(
        *app.world().get::<Transform>(portrait).unwrap(),
        portrait_pose
    );
}

#[test]
fn the_camera_follows_the_walking_body_not_the_cell_ahead_of_it() {
    // Travel discloses cells ahead of playback; the view must stay with the
    // body as it walks, then return to the authoritative cell once it stops.
    let mut app = App::new();
    let mut time = Time::<()>::default();
    time.advance_by(std::time::Duration::from_secs_f32(1. / 60.));
    let game = Game {
        feet_world: IVec3::new(9, 0, 0),
        snap_camera: true,
        ..default()
    };
    app.insert_resource(time)
        .insert_resource(game)
        .insert_resource(CameraRig::default())
        .insert_resource(interact::Panel::default())
        .add_systems(Update, rig_camera);
    app.world_mut().spawn((
        Camera3d::default(),
        Projection::default(),
        Transform::default(),
    ));
    let label = app.world_mut().spawn_empty().id();
    let ring = app.world_mut().spawn_empty().id();
    let mut walk = crate::playback::Walk::default();
    walk.push(crate::playback::Path {
        from: Vec3::X,
        to: Vec3::X * 2.0,
        start: 100.0,
        end: 101.0,
        span: (0, 0),
        skips: 0,
        own_frame: None,
    });
    let presented = Vec3::new(1.5, -0.5, 0.0);
    let body = app
        .world_mut()
        .spawn((
            ActorBody {
                appearance: crate::creatures::BodyAppearance::new(
                    CreatureModel::Placeholder,
                    None,
                    None,
                ),
                appearance_key: "fixture".into(),
                wearing: default(),
                hostile: false,
                goal: stand(IVec3::new(9, 0, 0)),
                walk,
                own: true,
                label,
                ring,
                name: String::new(),
                height: 1.8,
            },
            Transform::from_translation(presented),
        ))
        .id();
    app.update();
    let focus = app.world().resource::<CameraRig>().focus;
    assert!(
        focus.distance(presented + Vec3::Y * 0.65) < 1e-5,
        "focus {focus} must be on the walking body"
    );
    app.world_mut().get_mut::<ActorBody>(body).unwrap().walk = default();
    app.world_mut().resource_mut::<Game>().snap_camera = true;
    app.update();
    let focus = app.world().resource::<CameraRig>().focus;
    assert!(
        focus.distance(stand(IVec3::new(9, 0, 0)) + Vec3::Y * 0.65) < 1e-5,
        "a body that stopped walking gives the view back to its cell, got {focus}"
    );
}

#[test]
fn stationary_view_does_not_emit_cave_material_modifications() {
    let (mut app, material, _) = fixture();
    let mut count = 0;
    for _ in 0..64 {
        app.update();
        count += modifications(&mut app, &material);
    }
    assert_eq!(
        count, 0,
        "An unchanged view must not reprepare GPU material bindings"
    );
}

#[test]
fn moving_focus_and_camera_publish_current_cutaway_then_settle() {
    let (mut app, material, camera) = fixture();
    let focus = Vec3::new(2.0, 3.0, 4.0);
    app.world_mut().resource_mut::<CameraRig>().focus = focus;
    app.update();
    assert_eq!(modifications(&mut app, &material), 1);
    let params = &app
        .world()
        .resource::<Assets<CaveMaterial>>()
        .get(&material)
        .unwrap()
        .extension
        .params;
    assert_eq!(
        params.player,
        (focus + Vec3::Y * 0.1).extend(focus.y - 0.65)
    );
    let eye = Vec3::new(7.0, 11.0, 9.0);
    app.world_mut()
        .entity_mut(camera)
        .get_mut::<Transform>()
        .unwrap()
        .translation = eye;
    app.update();
    assert_eq!(modifications(&mut app, &material), 1);
    let params = &app
        .world()
        .resource::<Assets<CaveMaterial>>()
        .get(&material)
        .unwrap()
        .extension
        .params;
    assert_eq!(params.camera, eye.extend(1.55));
    app.update();
    assert_eq!(modifications(&mut app, &material), 0);
}

#[test]
fn the_material_opens_a_pillar_only_while_the_floor_behind_it_is_in_sight() {
    assert_disclosed_floor_opens_pillar(Position { x: 4, y: -3, z: 0 }, true, 15, 1 << 4);
}

#[test]
fn a_current_unlit_floor_opens_its_pillar_but_a_remembered_floor_does_not() {
    // From the lighting hall's start at (2, 3), the adjacent floor at (3, 2)
    // is sensed past the pillar at (3, 3) even with no light or other actors.
    assert_disclosed_floor_opens_pillar(Position { x: 1, y: -1, z: 0 }, false, 16, 1 << 1);
}

fn assert_disclosed_floor_opens_pillar(position: Position, lit: bool, row: usize, mask: u32) {
    let (mut app, material, camera) = fixture();
    let eye = Transform::from_xyz(0.0, 11.5, 8.1).looking_at(Vec3::ZERO, Vec3::Y);
    *app.world_mut().get_mut::<Transform>(camera).unwrap() = eye;
    // Use the gameplay viewport aspect so the off-axis floor is on screen.
    *app.world_mut().get_mut::<Projection>(camera).unwrap() =
        Projection::Perspective(PerspectiveProjection {
            aspect_ratio: 1.6,
            ..default()
        });
    let mut view = crate::test_support::view(1);
    view.visible.push(tor_protocol::CellView {
        position,
        key: "visible-floor".into(),
        wall: false,
        lit,
        material: String::new(),
        object_presentation: None,
        asset: None,
        door: None,
        stairs_up: false,
        stairs_down: false,
        trap: None,
        place_hint: false,
        visible_faces: 0,
        face_overrides: Vec::new(),
        style: None,
    });
    let mut game = Game {
        view: Some(view),
        ..default()
    };
    let floor = IVec3::new(position.x, position.z, position.y);
    game.cave
        .open
        .insert(floor, crate::lighting::Appearance::terrain(true, lit));
    let pillar = floor + IVec3::Z;
    for at in [floor - IVec3::Y, pillar, pillar + IVec3::Y] {
        game.cave.solids.insert(
            at,
            crate::cave::Solid {
                seen: true,
                lit,
                key: 1,
            },
        );
    }
    app.insert_resource(game);
    app.update();
    let words = |app: &App| {
        app.world()
            .resource::<Assets<CaveMaterial>>()
            .get(&material)
            .unwrap()
            .extension
            .params
            .cut_columns
    };
    let mut cut = [UVec4::ZERO; 32];
    cut[row][1] = mask;
    assert_eq!(words(&app), cut);
    {
        let mut game = app.world_mut().resource_mut::<Game>();
        let view = game.view.as_mut().unwrap();
        let cell = view.visible.pop().unwrap();
        view.memory.push(tor_protocol::RememberedMapCell {
            key: cell.key,
            position,
            wall: false,
            material: cell.material,
            asset: None,
            object_presentation: None,
            place_hint: false,
            stairs_up: false,
            stairs_down: false,
            door: None,
            trap: None,
            ground_items: Vec::new(),
        });
        game.cave
            .open
            .insert(floor, crate::lighting::Appearance::Remembered);
        game.view_serial += 1;
    }
    app.update();
    assert_eq!(
        words(&app),
        [UVec4::ZERO; 32],
        "memory of the floor cannot open a wall"
    );
    app.update();
    modifications(&mut app, &material);
    app.update();
    assert_eq!(modifications(&mut app, &material), 0);
}

#[test]
fn suspended_mist_requires_disclosed_haze_and_zero_gravity() {
    let mut atmo = tor_protocol::AtmosphereView {
        effect: Some("effect.haze".into()),
        ..Default::default()
    };
    assert!(!suspended_mist(None));
    assert!(!suspended_mist(Some(&atmo)));
    atmo.gravity = Some([0, 0, -1]);
    assert!(!suspended_mist(Some(&atmo)));
    atmo.gravity = Some([0; 3]);
    assert!(suspended_mist(Some(&atmo)));
    atmo.effect = None;
    assert!(!suspended_mist(Some(&atmo)));
}
