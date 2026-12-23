use super::*;
#[test]
fn dungeon_review_uses_real_recipes_and_grips() {
    let script = Script::parse(include_bytes!("../../review-scripts/dungeon-hall.json")).unwrap();
    assert_eq!(script.actors.len(), 21);
    assert_eq!(script.captures.len(), 15);
}
fn fixture() -> Value {
    json!({"version":1,"hz":50,"viewport":[640,480],
        "actors":[{"id":"woman","model":"Human","seed":7,"body":{"woman":true},
        "outfit":"royal-princess","equipment":[],"position":[0,0,0],"yaw":0}],
        "cameras":[{"id":"front","position":[0,1.5,4],"target":[0,0.5,0],"fov_degrees":40}],
        "events":[],"captures":[{"tick":0,"name":"front","camera":"front"}]})
}
fn parse(value: Value) -> Result<Script, String> {
    Script::parse(&serde_json::to_vec(&value).unwrap())
}
#[test]
fn livery_review_rejects_unknown_finishes_and_mixed_lighting_modes() {
    let source = include_bytes!("../../review-scripts/faction-liveries.json");
    let mut script: Value = serde_json::from_slice(source).unwrap();
    for light in ["daylight", "torch", "shade"] {
        script["lighting"] = json!(light);
        assert_eq!(parse(script.clone()).unwrap().actors.len(), 10);
    }
    let mut bad = script.clone();
    bad["dungeon"] = json!(true);
    assert!(parse(bad).is_err());
    for (field, value) in [
        ("livery", json!("unknown")),
        ("equipment", json!(["shield:unknown"])),
        ("equipment", json!(["shield:solar", "shield:royal"])),
    ] {
        let mut bad = script.clone();
        bad["actors"][0][field] = value;
        assert!(parse(bad).is_err());
    }
}
#[test]
fn faction_wardrobe_resolves_body_and_captured_finishes_separately() {
    use tor_protocol::livery::Livery;
    let script =
        Script::parse(include_bytes!("../../review-scripts/faction-wardrobe.json")).unwrap();
    let wearer = script.actors.iter().find(|a| a.id == "issued-0").unwrap();
    let look = wearer.look().unwrap();
    let gear = look.equipment();
    assert_eq!(gear.finishes.head, Some(Livery::CRIMSON));
    assert_eq!(gear.finishes.body, Some(Livery::CRIMSON));
    assert_eq!(gear.finishes.feet, Some(Livery::CRIMSON));
    assert_eq!(gear.finishes.hands, Some(Livery::CRIMSON));
    let sword = item_finish(
        item_model("LongSword").unwrap(),
        None,
        wearer.held_livery.as_deref(),
    )
    .unwrap();
    assert_eq!(sword.finish(), Some(Livery::ROYAL));
    let mut other = wearer.clone();
    other.equipment[0] = "plate-mail:royal".into();
    assert_ne!(look.key, other.look().unwrap().key);
    other.equipment[0] = "plate-mail:unknown".into();
    assert!(other.look().is_err());
    for model in ["Yeti", "Guardian", "Unicorn", "Snake", "Flytrap", "Wisp"] {
        let mut v = fixture();
        v["actors"][0]["outfit"] = json!("native");
        v["actors"][0]["model"] = json!(model);
        v["actors"][0]["livery"] = json!("royal");
        assert!(parse(v).is_err(), "{model}");
    }
}

#[test]
fn reactions_require_a_prior_pose_and_keep_the_action_running() {
    for name in ["hit", "dodge"] {
        let mut v = fixture();
        v["captures"][0]["tick"] = json!(3);
        v["events"] = json!([{"actor":"woman","tick":0,"operation":{"type":name}}]);
        assert!(parse(v.clone()).is_err());
        v["events"][0]["tick"] = json!(2);
        let script = parse(v).unwrap();
        let mut spec = script.actors[0].clone();
        let mut anim = spec.animation(Vec3::ZERO, 0.);
        anim.act(creatures::Move::Strike);
        assert!(!apply_operation(
            &mut spec,
            &mut Vec3::default(),
            &mut anim,
            &mut Transform::default(),
            &script.events[0].operation
        ));
        assert!(matches!(anim.action, Some((creatures::Move::Strike, _))));
        assert_eq!(anim.dodge_pending(), name == "dodge");
    }
}

#[test]
fn spell_target_is_limited_to_explicit_cast_and_hex_captures() {
    let mut v = fixture();
    v["captures"][0]["tick"] = json!(30);
    v["events"] = json!([{"actor":"woman","tick":1,"operation":{"type":"action","name":"falter","spell_target":[0,1,3]}}]);
    assert!(parse(v.clone()).is_ok());
    assert!(Script::parse_live(&serde_json::to_vec(&v).unwrap()).is_err());
    v["events"][0]["operation"]["name"] = json!("jump");
    assert!(parse(v.clone()).is_err());
    v["events"][0]["operation"]["name"] = json!("spark_lance_cold");
    v["events"][0]["operation"]["spell_target"] = json!([0, 1, 1001]);
    assert!(parse(v).is_err());
}

#[test]
fn explicit_antic_selection_is_bounded_and_capture_only() {
    let mut v = fixture();
    let ordinary = parse(v.clone()).unwrap();
    assert!(ordinary.actors[0]
        .animation(Vec3::ZERO, 0.0)
        .antic
        .is_none());
    assert!(Script::parse_live(&serde_json::to_vec(&v).unwrap()).is_ok());
    for id in 0..=3 {
        v["actors"][0]["antic"] = json!(id);
        let script = parse(v.clone()).unwrap();
        assert_eq!(script.actors[0].animation(Vec3::ZERO, 0.0).antic, Some(id));
        assert!(Script::parse_live(&serde_json::to_vec(&v).unwrap())
            .unwrap_err()
            .contains("capture-only"));
    }
    v["actors"][0]["antic"] = json!(4);
    assert!(parse(v).unwrap_err().contains("0..3"));
}

#[test]
fn script_resolves_exact_compositions_and_rejects_fallbacks() {
    let script = parse(fixture()).unwrap();
    assert!(script.actors[0].look().unwrap().woman());
    for (field, value) in [
        ("model", json!("unknown")),
        ("outfit", json!("unknown")),
        ("equipment", json!(["shield"])),
        ("model", json!("Dragon")),
        ("body", json!({"woman":false})),
    ] {
        let mut v = fixture();
        v["actors"][0][field] = value;
        assert!(parse(v).is_err(), "{field}");
    }
}
#[test]
fn script_rejects_unknown_fields_duplicates_references_and_paths() {
    let mut v = fixture();
    v["typo"] = json!(1);
    assert!(parse(v).is_err());
    let mut v = fixture();
    v["actors"][0]["body"]["typo"] = json!(1);
    assert!(parse(v).is_err());
    let mut v = fixture();
    let a = v["actors"][0].clone();
    v["actors"].as_array_mut().unwrap().push(a);
    assert!(parse(v).is_err());
    for name in ["../escape", "a/b", "a\\b", "", "C:evil"] {
        let mut v = fixture();
        v["captures"][0]["name"] = json!(name);
        assert!(parse(v).is_err());
    }
    let mut v = fixture();
    v["captures"][0]["camera"] = json!("missing");
    assert!(parse(v).is_err());
    let mut v = fixture();
    v["cameras"][0]["position"] = v["cameras"][0]["target"].clone();
    assert!(parse(v).is_err());
}
#[test]
fn events_validate_order_and_compositions_in_sequence() {
    let mut v = fixture();
    v["captures"][0]["tick"] = json!(10);
    v["events"] = json!([
        {"tick":1,"actor":"woman","operation":{"type":"dress","outfit":"leotard"}},
        {"tick":1,"actor":"woman","operation":{"type":"equipment","items":["breastplate"]}},
        {"tick":2,"actor":"woman","operation":{"type":"action","name":"jump"}}]);
    let script = parse(v.clone()).unwrap();
    assert_eq!(script.events.len(), 3);
    v["events"][2]["tick"] = json!(0);
    assert!(parse(v).is_err());
    let mut v = fixture();
    v["events"] =
        json!([{"tick":0,"actor":"missing","operation":{"type":"velocity","value":[0,0,1]}}]);
    assert!(parse(v).is_err());
}
#[test]
fn script_clock_holds_all_capture_phases_and_advances_once() {
    let script = parse(fixture()).unwrap();
    let mut app = App::new();
    app.add_plugins(bevy::time::TimePlugin);
    app.insert_resource(Run {
        offscreen: false,
        script,
        output: PathBuf::new(),
        tick: 0,
        next_capture: 0,
        phase: Phase::Pose,
        clock: Time::default(),
        deadline: Instant::now() + Duration::from_secs(60),
        manifest: json!({}),
        error: None,
    });
    app.add_systems(First, clock.after(TimeSystems));
    for phase in [Phase::Pose, Phase::Camera, Phase::Pending] {
        app.world_mut().resource_mut::<Run>().phase = phase;
        for _ in 0..5 {
            app.update();
            assert_eq!(app.world().resource::<Time>().delta(), Duration::ZERO);
        }
        assert_eq!(app.world().resource::<Run>().tick, 0);
    }
    app.world_mut().resource_mut::<Run>().phase = Phase::Advance;
    app.update();
    assert_eq!(app.world().resource::<Run>().tick, 1);
    assert_eq!(
        app.world().resource::<Time>().delta(),
        Duration::from_millis(20)
    );
    app.update();
    assert_eq!(app.world().resource::<Run>().tick, 1);
    assert_eq!(app.world().resource::<Time>().delta(), Duration::ZERO);
}

#[test]
fn script_rejects_record_bounds_and_unsupported_operations() {
    for (key, value) in [
        ("version", json!(2)),
        ("hz", json!(0)),
        ("hz", json!(241)),
        ("viewport", json!([319, 480])),
        ("viewport", json!([640, 2049])),
        ("actors", json!([])),
        ("cameras", json!([])),
        ("captures", json!([])),
    ] {
        let mut v = fixture();
        v[key] = value;
        assert!(parse(v).is_err(), "{key}");
    }
    for name in ["CON", "nul", "LPT1", "COM9"] {
        let mut v = fixture();
        v["captures"][0]["name"] = json!(name);
        assert!(parse(v).is_err());
    }
    for op in [
        json!({"type":"action","name":"jump"}),
        json!({"type":"action","name":"unknown"}),
        json!({"type":"velocity","value":[100,0,0]}),
        json!({"type":"teleport","position":[0,0,0],"yaw":361}),
        json!({"type":"unknown"}),
    ] {
        let mut v = fixture();
        v["events"] = json!([{"tick":0,"actor":"woman","operation":op}]);
        assert!(parse(v).is_err());
    }
    let mut v = fixture();
    let capture = v["captures"][0].clone();
    v["captures"].as_array_mut().unwrap().push(capture);
    assert!(parse(v).is_err());
    let mut v = fixture();
    v["captures"][0]["tick"] = json!(6001);
    assert!(parse(v).is_err());
    let mut v = fixture();
    v["actors"][0]["equipment"] = json!(["helm", "helm"]);
    assert!(parse(v).is_err());
    let mut v = fixture();
    v["actors"][0]["body"]["bust"] = json!(5);
    assert!(parse(v).is_err());
    assert!(Script::parse(&vec![b' '; 1_048_577]).is_err());
}
#[test]
fn director_timeout_records_failure_without_advancing_or_claiming_captures() {
    let output = std::env::temp_dir().join(format!("tor-review-{}", uuid::Uuid::new_v4()));
    std::fs::create_dir(&output).unwrap();
    let mut app = App::new();
    app.add_message::<AppExit>();
    app.init_resource::<Assets<Mesh>>();
    app.insert_resource(Readiness::default());
    app.insert_resource(Run {
        offscreen: false,
        script: parse(fixture()).unwrap(),
        output: output.clone(),
        tick: 0,
        next_capture: 0,
        phase: Phase::Pending,
        clock: Time::default(),
        deadline: Instant::now() - Duration::from_secs(1),
        manifest: json!({"status":"running","captures":[]}),
        error: None,
    });
    app.add_systems(Update, capture);
    app.update();
    let state = app.world().resource::<Run>();
    assert_eq!(state.phase, Phase::Finished);
    assert_eq!(state.tick, 0);
    assert_eq!(state.next_capture, 0);
    let report: Value =
        serde_json::from_slice(&std::fs::read(output.join("manifest.json")).unwrap()).unwrap();
    assert_eq!(report["status"], "failed");
    assert_eq!(report["captures"], json!([]));
    std::fs::remove_file(output.join("manifest.json")).unwrap();
    std::fs::remove_dir(output).unwrap();
}

#[test]
fn composition_events_preserve_motion_and_skip_identical_requests() {
    let mut spec = parse(fixture()).unwrap().actors.remove(0);
    let mut velocity = Vec3::X;
    let mut transform = Transform::from_xyz(2.0, 0.0, 3.0);
    let mut anim = Anim::new(spec.seed, transform.translation);
    anim.action = Some((creatures::Move::Jump, 0.3));
    let dress = Operation::Dress {
        outfit: "leotard".into(),
    };
    assert!(apply_operation(
        &mut spec,
        &mut velocity,
        &mut anim,
        &mut transform,
        &dress
    ));
    assert!(!apply_operation(
        &mut spec,
        &mut velocity,
        &mut anim,
        &mut transform,
        &dress
    ));
    let gear = Operation::Equipment {
        items: vec!["breastplate".into()],
    };
    assert!(apply_operation(
        &mut spec,
        &mut velocity,
        &mut anim,
        &mut transform,
        &gear
    ));
    assert!(!apply_operation(
        &mut spec,
        &mut velocity,
        &mut anim,
        &mut transform,
        &gear
    ));
    assert_eq!(spec.outfit, "leotard");
    assert_eq!(spec.equipment, ["breastplate"]);
    assert_eq!(velocity, Vec3::X);
    assert_eq!(transform.translation, Vec3::new(2.0, 0.0, 3.0));
    assert!(matches!(anim.action, Some((creatures::Move::Jump, age)) if age == 0.3));
}

#[test]
fn motion_events_change_boundary_state_without_integrating_time() {
    let mut spec = parse(fixture()).unwrap().actors.remove(0);
    let mut velocity = Vec3::ZERO;
    let mut transform = Transform::default();
    let mut anim = Anim::new(spec.seed, Vec3::ZERO);
    anim.action = Some((creatures::Move::Jump, 0.3));
    for operation in [
        Operation::Velocity {
            value: [3.0, 0.0, 0.0],
        },
        Operation::Teleport {
            position: [2.0, 0.0, 4.0],
            yaw: 90.0,
        },
        Operation::Velocity {
            value: [1.0, 0.0, 0.0],
        },
    ] {
        assert!(!apply_operation(
            &mut spec,
            &mut velocity,
            &mut anim,
            &mut transform,
            &operation
        ));
    }
    assert_eq!(velocity, Vec3::X);
    assert_eq!(transform.translation, Vec3::new(2.0, 0.0, 4.0));
    assert!(anim.action.is_none());
    assert_eq!(anim.yaw, 90_f32.to_radians());
    assert_eq!(anim.target_yaw, Some(anim.yaw));
}

#[test]
fn action_events_restart_and_cancel_without_changing_composition_or_motion() {
    let mut spec = parse(fixture()).unwrap().actors.remove(0);
    let mut velocity = Vec3::X;
    let mut transform = Transform::default();
    let mut anim = Anim::new(spec.seed, Vec3::ZERO);
    anim.action = Some((creatures::Move::Jump, 0.3));
    for name in ["jump", "cancel"] {
        assert!(!apply_operation(
            &mut spec,
            &mut velocity,
            &mut anim,
            &mut transform,
            &Operation::Action {
                name: name.into(),
                spell_target: None
            }
        ));
        if name == "jump" {
            assert!(matches!(anim.action, Some((creatures::Move::Jump, 0.0))));
        } else {
            assert!(anim.action.is_none());
        }
    }
    assert_eq!(spec.outfit, "royal-princess");
    assert!(spec.equipment.is_empty());
    assert_eq!(velocity, Vec3::X);
    assert_eq!(transform.translation, Vec3::ZERO);
}

#[test]
fn capture_names_are_unique_on_case_insensitive_filesystems() {
    let mut value = fixture();
    value["captures"]
        .as_array_mut()
        .unwrap()
        .push(json!({"tick":0,"name":"FRONT","camera":"front"}));
    assert!(
        parse(value.clone()).is_err(),
        "front.png and FRONT.png collide on Windows"
    );
    value["captures"][1]["name"] = json!("SIDE");
    assert!(
        parse(value).is_ok(),
        "uppercase names remain valid when distinct"
    );
}

#[test]
fn live_timeline_does_not_depend_on_capture_requests() {
    let mut value = fixture();
    value.as_object_mut().unwrap().remove("captures");
    value["events"] =
        json!([{"tick":7500,"actor":"woman","operation":{"type":"action","name":"jump"}}]);
    let bytes = serde_json::to_vec(&value).unwrap();
    assert!(
        Script::parse_live(&bytes).is_ok(),
        "150-second live event needs no screenshot"
    );
    assert!(
        Script::parse(&bytes).is_err(),
        "capture still requires captures"
    );
    value["captures"] = json!([{"tick":0,"name":"unused","camera":"front"}]);
    let bytes = serde_json::to_vec(&value).unwrap();
    assert!(
        Script::parse_live(&bytes).is_ok(),
        "ignored screenshot cannot truncate live events"
    );
    assert!(
        Script::parse(&bytes).is_err(),
        "capture events must precede its last image"
    );
    value["events"][0]["tick"] = json!(30001);
    assert!(Script::parse_live(&serde_json::to_vec(&value).unwrap()).is_err());
}

#[test]
fn offscreen_cli_is_explicit_bounded_capture_only() {
    let args = |values: &[&str]| {
        values
            .iter()
            .map(|value| (*value).to_owned())
            .collect::<Vec<_>>()
    };
    let ordinary = parse_cli(&args(&[
        "--scene-script",
        "scene.json",
        "--capture",
        "new-dir",
    ]))
    .unwrap();
    assert_eq!(
        ordinary,
        CaptureOptions {
            script: "scene.json".into(),
            output: "new-dir".into(),
            offscreen: false,
        }
    );
    let offscreen = parse_cli(&args(&[
        "--offscreen",
        "--capture",
        "new-dir",
        "--scene-script",
        "scene.json",
    ]))
    .unwrap();
    assert!(offscreen.offscreen);
    assert_eq!(offscreen.script, ordinary.script);
    assert_eq!(offscreen.output, ordinary.output);
    for values in [
        vec!["--offscreen"],
        vec!["--offscreen", "--scene-script", "scene.json"],
        vec![
            "--offscreen",
            "--scene-script",
            "scene.json",
            "--capture",
            "new-dir",
            "--offscreen",
        ],
        vec!["--scene-script", "--offscreen", "--capture", "new-dir"],
        vec!["--scene-script", "scene.json", "--capture", "--offscreen"],
        vec![
            "--scene-script",
            "scene.json",
            "--capture",
            "new-dir",
            "--connect",
            "localhost:1",
        ],
        vec![
            "--scene-script",
            "scene.json",
            "--capture",
            "new-dir",
            "--scene-script",
            "other.json",
        ],
    ] {
        assert!(parse_cli(&args(&values)).is_err(), "{values:?}");
    }
}

#[test]
fn offscreen_target_has_exact_requested_extent_and_render_readback_usage() {
    for viewport in [[640, 480], [641, 479], [320, 320]] {
        let image = offscreen_image(viewport);
        let descriptor = &image.texture_descriptor;
        assert_eq!(
            descriptor.size,
            Extent3d {
                width: viewport[0],
                height: viewport[1],
                depth_or_array_layers: 1
            }
        );
        assert_eq!(descriptor.format, TextureFormat::Rgba8UnormSrgb);
        assert_eq!(descriptor.sample_count, 1);
        assert!(descriptor.usage.contains(
            TextureUsages::RENDER_ATTACHMENT
                | TextureUsages::COPY_SRC
                | TextureUsages::TEXTURE_BINDING
        ));
        assert_eq!(
            image.data.as_ref().unwrap().len(),
            viewport[0] as usize * viewport[1] as usize * 4
        );
    }
}

#[test]
fn offscreen_has_no_window_and_waits_for_director_exit() {
    let offscreen = review_window([640, 480], true);
    assert!(offscreen.primary_window.is_none());
    assert!(matches!(offscreen.exit_condition, ExitCondition::DontExit));
    let windowed = review_window([640, 480], false);
    let window = windowed.primary_window.unwrap();
    assert_eq!(window.resolution.physical_width(), 640);
    assert_eq!(window.resolution.physical_height(), 480);
    assert!(matches!(
        windowed.exit_condition,
        ExitCondition::OnAllClosed
    ));
}

#[test]
fn ground_capture_defaults_preserve_old_scripts_and_require_explicit_label_names() {
    let old = parse(fixture()).unwrap();
    assert!(!old.ground_labels && old.ground_items.is_empty());
    let mut value = fixture();
    value["ground_items"] = json!([{"model":"Coins","position":[0,-0.5,0],"yaw":0}]);
    let no_labels = parse(value.clone()).unwrap();
    assert_eq!(no_labels.ground_items[0].quantity, 1);
    assert!(no_labels.ground_items[0].disclosed_name.is_none());
    value["ground_labels"] = json!(true);
    assert!(parse(value.clone())
        .unwrap_err()
        .contains("explicit disclosed names"));
    value["ground_items"][0]["disclosed_name"] = json!("gold pieces");
    value["ground_items"][0]["quantity"] = json!(u64::MAX);
    let labels = parse(value).unwrap();
    assert!(labels.ground_labels);
    assert_eq!(labels.ground_items[0].quantity, u64::MAX);
}

#[test]
fn ground_capture_rejects_bad_names_quantities_and_live_ignored_fields() {
    let mut value = fixture();
    value["ground_items"] = json!([{"model":"Ring","position":[0,-0.5,0],"yaw":0,
        "disclosed_name":"copper ring","quantity":2}]);
    value["ground_labels"] = json!(true);
    assert!(parse(value.clone()).is_ok());
    for name in [
        String::new(),
        " ".to_owned(),
        "ring\nsecret".to_owned(),
        "r".repeat(121),
    ] {
        let mut invalid = value.clone();
        invalid["ground_items"][0]["disclosed_name"] = json!(name);
        assert!(parse(invalid)
            .unwrap_err()
            .contains("disclosed ground name"));
    }
    let mut invalid = value.clone();
    invalid["ground_items"][0]["quantity"] = json!(0);
    assert!(parse(invalid).unwrap_err().contains("quantity"));
    assert!(Script::parse_live(&serde_json::to_vec(&value).unwrap())
        .unwrap_err()
        .contains("capture-only"));
    value["ground_labels"] = json!(false);
    assert!(Script::parse_live(&serde_json::to_vec(&value).unwrap())
        .unwrap_err()
        .contains("capture-only"));
    value["ground_items"] = json!([]);
    value["ground_labels"] = json!(true);
    assert!(Script::parse_live(&serde_json::to_vec(&value).unwrap())
        .unwrap_err()
        .contains("capture-only"));
    value["ground_labels"] = json!(false);
    assert!(Script::parse_live(&serde_json::to_vec(&value).unwrap()).is_ok());
}

#[test]
fn ground_capture_grouping_uses_the_same_observer_cell_convention() {
    let cell = ground_cell([2.16, -0.5, -1.12]);
    assert_eq!(cell, tor_protocol::Position { x: 2, y: -1, z: 0 });
    assert_eq!(crate::stand(crate::ivec(cell)), Vec3::new(2.0, -0.5, -1.0));
    let groups = crate::loot_labels::disclosed_groups((0..7).map(|_| (cell, "copper ring", 2)));
    assert_eq!(crate::loot_labels::pile_counts(groups)[0].text, "7 stacks");
}

#[test]
fn dungeon_fixture_is_explicit_and_capture_only() {
    let mut v = fixture();
    assert!(!parse(v.clone()).unwrap().dungeon);
    v["dungeon"] = json!(true);
    assert!(parse(v.clone()).unwrap().dungeon);
    assert!(Script::parse_live(&serde_json::to_vec(&v).unwrap()).is_err());
    v["dungeon"] = json!("yes");
    assert!(parse(v).is_err());
}

#[test]
fn picker_fixture_requires_an_explicit_named_pile() {
    let mut v = fixture();
    v["pile_picker"] = json!(true);
    assert!(parse(v.clone()).is_err());
    v["ground_items"] = json!((0..5).map(|_| json!({"model":"Coins", "position":[0,-0.5,0], "yaw":0, "quantity":27, "disclosed_name":"gold pieces"})).collect::<Vec<_>>());
    assert!(parse(v.clone()).unwrap().pile_picker);
    assert!(Script::parse_live(&serde_json::to_vec(&v).unwrap()).is_err());
    v["ground_items"][0]["disclosed_name"] = json!(null);
    assert!(parse(v).is_err());
}

#[test]
fn committed_dungeon_fixture_small_group_matches_production_slots() {
    let script = Script::parse(include_bytes!(
        "../../review-scripts/dungeon-ground-loot.json"
    ))
    .unwrap();
    let cell = tor_protocol::Position { x: -1, y: 1, z: 0 };
    let small: Vec<_> = script
        .ground_items
        .iter()
        .filter(|item| ground_cell(item.position) == cell)
        .collect();
    assert_eq!(small.len(), 4);
    for (index, item) in small.iter().enumerate() {
        let expected =
            crate::stand(crate::ivec(cell)) + crate::scene::ground_item_spread(index as u32, 4);
        assert!(Vec3::from_array(item.position).distance(expected) < 0.00001);
    }
    assert!(
        Script::parse(include_bytes!(
            "../../review-scripts/dungeon-ground-loot-labels.json"
        ))
        .unwrap()
        .ground_labels
    );
    assert!(
        Script::parse(include_bytes!(
            "../../review-scripts/dungeon-ground-loot-picker.json"
        ))
        .unwrap()
        .pile_picker
    );
}
#[test]
fn live_review_rejects_ignored_floor_customization_but_accepts_default_stage() {
    let mut v = fixture();
    assert!(Script::parse_live(&serde_json::to_vec(&v).unwrap()).is_ok());
    v["floor_color"] = json!([0.2, 0.21, 0.23]);
    assert!(Script::parse_live(&serde_json::to_vec(&v).unwrap()).is_ok());
    v["floor_color"] = json!([0.8, 0.7, 0.6]);
    assert!(
        parse(v.clone()).is_ok(),
        "capture runner implements authored floor color"
    );
    assert!(
        Script::parse_live(&serde_json::to_vec(&v).unwrap()).is_err(),
        "live runner must not silently ignore authored floor color"
    );
}

#[test]
fn held_item_capture_supports_explicit_grips_and_is_never_ignored_live() {
    let mut value = fixture();
    value["actors"][0]["held_item"] = json!("Staff");
    for kind in ["Human", "Centaur", "Hobgoblin", "Orc"] {
        value["actors"][0]["model"] = json!(kind);
        value["actors"][0]["outfit"] = json!("native");
        assert!(parse(value.clone()).is_ok(), "{kind}");
        assert!(Script::parse_live(&serde_json::to_vec(&value).unwrap()).is_err());
    }
    value["actors"][0]["model"] = json!("Dragon");
    assert!(parse(value.clone()).is_err(), "no claimed item grip");
    value["actors"][0]["model"] = json!("Human");
    value["actors"][0]["held_item"] = json!("SecretTrueIdentity");
    assert!(parse(value).is_err());
}

#[test]
fn structured_held_grips_are_explicit_and_cannot_conflict() {
    let mut value = fixture();
    value["actors"][0]["held_grips"] = json!([
        {"model":"Mace"},
        {"model":"Wand", "asset":"item.focus.wand.copper"}
    ]);
    let script = parse(value.clone()).unwrap();
    let grips = script.actors[0].resolved_held_grips().unwrap();
    assert_eq!(grips[0].unwrap().0, tor_client_3d_model::ItemModel::Mace);
    assert_eq!(grips[1].unwrap().0, tor_client_3d_model::ItemModel::Wand);
    assert!(Script::parse_live(&serde_json::to_vec(&value).unwrap()).is_err());
    value["actors"][0]["held_item"] = json!("Staff");
    assert!(parse(value.clone()).is_err());
    value["actors"][0]
        .as_object_mut()
        .unwrap()
        .remove("held_item");
    value["actors"][0]["equipment"] = json!(["shield"]);
    assert!(parse(value).is_err());
}

#[test]
fn held_item_reattaches_to_the_new_hand_after_equipment_change() {
    let mut value = fixture();
    value["actors"][0]["outfit"] = json!("native");
    value["actors"][0]["held_item"] = json!("LongSword");
    value["captures"][0]["tick"] = json!(1);
    value["events"] = json!([
        {"tick":1,"actor":"woman","operation":{"type":"equipment","items":["breastplate"]}}
    ]);

    let mut app = App::new();
    app.init_resource::<Assets<Mesh>>()
        .init_resource::<Assets<StandardMaterial>>()
        .init_resource::<Assets<Image>>()
        .init_resource::<Assets<crate::cave::CaveMaterial>>()
        .init_resource::<Readiness>()
        .insert_resource(Run {
            script: parse(value).unwrap(),
            offscreen: false,
            output: PathBuf::new(),
            tick: 0,
            next_capture: 0,
            phase: Phase::Apply,
            clock: Time::default(),
            deadline: Instant::now() + Duration::from_secs(60),
            manifest: json!({}),
            error: None,
        })
        .add_systems(Startup, setup)
        .add_systems(Update, apply);

    fn prop_and_hand(world: &mut World) -> (Entity, Entity) {
        let hand = world
            .query::<&Rig>()
            .single(world)
            .unwrap()
            .joint(J::HandR)
            .unwrap();
        let (held, parent) = world
            .query_filtered::<(Entity, &ChildOf), With<crate::scene::HeldItemProp>>()
            .single(world)
            .expect("exactly one held prop");
        assert_eq!(
            parent.parent(),
            hand,
            "held prop must be parented to current grip"
        );
        assert_eq!(
            world.get::<Transform>(held).unwrap(),
            &crate::props::held_transform(tor_client_3d_model::ItemModel::LongSword)
        );
        (held, hand)
    }

    app.update();
    let (old_prop, old_hand) = prop_and_hand(app.world_mut());
    {
        let mut run = app.world_mut().resource_mut::<Run>();
        run.tick = 1;
        run.phase = Phase::Apply;
    }
    app.update();
    let (prop, hand) = prop_and_hand(app.world_mut());
    assert_ne!(hand, old_hand);
    assert_ne!(prop, old_prop);
    assert!(!app.world().entities().contains(old_prop));
    assert!(!app.world().entities().contains(old_hand));
}

#[test]
fn appearance_assets_are_bounded_capture_inputs_not_display_names() {
    let mut v = fixture();
    v["ground_items"] = json!([{"model":"Potion", "asset":"item.consumable.potion.amber", "position":[0,0,0], "yaw":0}]);
    assert!(parse(v.clone()).is_ok());
    for invalid in ["potion of healing", "item..potion", "Item.Potion", ""] {
        v["ground_items"][0]["asset"] = json!(invalid);
        assert!(parse(v.clone()).is_err());
    }
    let mut v = fixture();
    v["actors"][0]["held_asset"] = json!("item.focus.wand.copper");
    assert!(
        parse(v.clone()).is_err(),
        "appearance cannot silently imply a held item"
    );
    v["actors"][0]["held_item"] = json!("Wand");
    assert!(parse(v).is_ok());
}

#[test]
fn walking_carriage_is_explicit_strict_and_separate_from_composition() {
    use creatures::WalkingCarriage;
    let native = parse(fixture()).unwrap();
    assert_eq!(native.actors[0].carriage, WalkingCarriage::Native);
    for (name, expected) in [
        ("grounded", WalkingCarriage::Grounded),
        ("poised", WalkingCarriage::Poised),
    ] {
        let mut value = fixture();
        value["actors"][0]["carriage"] = json!(name);
        let script = parse(value).unwrap();
        let actor = &script.actors[0];
        assert_eq!(actor.body, native.actors[0].body);
        assert_eq!(actor.outfit, native.actors[0].outfit);
        assert_eq!(actor.animation(Vec3::ZERO, 90.0).carriage, expected);
        let mut spec = actor.clone();
        let mut anim = spec.animation(Vec3::ZERO, 0.0);
        let mut velocity = Vec3::Z;
        let mut transform = Transform::default();
        assert!(!apply_operation(
            &mut spec,
            &mut velocity,
            &mut anim,
            &mut transform,
            &Operation::Teleport {
                position: [1.0, 0.0, 0.0],
                yaw: 45.0
            }
        ));
        assert_eq!(
            anim.carriage, expected,
            "teleport/reset must retain explicit motion choice"
        );
    }
    let mut unknown = fixture();
    unknown["actors"][0]["carriage"] = json!("exaggerated");
    assert!(parse(unknown).is_err());
    for model in ["Dragon", "Emu", "Centaur", "Guardian", "Yeti", "Zombie"] {
        let mut unsupported = fixture();
        unsupported["actors"][0]["outfit"] = json!("native");
        unsupported["actors"][0]["model"] = json!(model);
        unsupported["actors"][0]["carriage"] = json!("poised");
        assert!(
            parse(unsupported).is_err(),
            "{model} must retain specialized locomotion"
        );
    }
}

#[test]
fn walking_carriage_supports_every_adult_female_wardrobe_without_remapping() {
    for wardrobe in creatures::Wardrobe::ALL {
        for carriage in ["native", "grounded", "poised"] {
            let mut value = fixture();
            value["actors"][0]["outfit"] = json!(format!("{wardrobe:?}"));
            value["actors"][0]["carriage"] = json!(carriage);
            let script = parse(value).unwrap();
            assert_eq!(script.actors[0].outfit, format!("{wardrobe:?}"));
        }
    }
}

#[test]
fn modular_worn_equipment_review_fixtures_resolve_all_studies_and_layers() {
    let fixtures = [
        include_str!("../../scripts/fixtures/worn-equipment-review/appearances-01.json"),
        include_str!("../../scripts/fixtures/worn-equipment-review/appearances-02.json"),
        include_str!("../../scripts/fixtures/worn-equipment-review/appearances-03.json"),
        include_str!("../../scripts/fixtures/worn-equipment-review/appearances-04.json"),
        include_str!("../../scripts/fixtures/worn-equipment-review/appearances-05.json"),
        include_str!("../../scripts/fixtures/worn-equipment-review/layering.json"),
    ];
    let mut appearances = std::collections::HashSet::new();
    for (index, fixture) in fixtures.into_iter().enumerate() {
        let script = Script::parse(fixture.as_bytes()).unwrap();
        assert!(script.actors.len() <= 8);
        assert_eq!(script.captures.len(), 5 + script.actors.len());
        let source: serde_json::Value = serde_json::from_str(fixture).unwrap();
        for captures in source["captures"].as_array().unwrap().chunks(5) {
            let mut batch = source.clone();
            batch["captures"] = json!(captures);
            let end = captures
                .iter()
                .map(|c| c["tick"].as_u64().unwrap())
                .max()
                .unwrap();
            if end == 0 {
                assert!(
                    Script::parse(&serde_json::to_vec(&batch).unwrap()).is_err(),
                    "future events must be removed from static capture batches"
                );
            }
            batch["events"]
                .as_array_mut()
                .unwrap()
                .retain(|e| e["tick"].as_u64().unwrap() <= end);
            Script::parse(&serde_json::to_vec(&batch).unwrap()).unwrap();
        }
        for actor in script.actors {
            actor.look().unwrap();
            if index < 5 {
                appearances.extend(actor.equipment);
            }
        }
    }
    assert_eq!(
        appearances.len(),
        tor_client_3d_model::WearableLook::ALL.len()
    );
    for appearance in tor_client_3d_model::WearableLook::ALL {
        assert!(appearances.contains(appearance.name()));
    }
}

#[test]
fn death_event_starts_real_fall_without_rebuilding_outfit() {
    let mut v = fixture();
    v["captures"][0]["tick"] = json!(10);
    v["events"] = json!([{"tick":1,"actor":"woman","operation":{"type":"death"}}]);
    assert!(parse(v.clone()).is_ok());
    v["events"][0]["tick"] = json!(0);
    assert!(parse(v.clone()).is_err());
    v["events"][0]["tick"] = json!(1);
    v["events"][0]["operation"]["phase"] = json!(1.0);
    assert!(parse(v).is_err());
    let mut spec = parse(fixture()).unwrap().actors.remove(0);
    let mut velocity = Vec3::X;
    let mut transform = Transform::from_xyz(2.0, 0.0, 4.0);
    let mut anim = spec.animation(transform.translation, 90.0);
    anim.act(creatures::Move::Jump);
    assert!(!apply_operation(
        &mut spec,
        &mut velocity,
        &mut anim,
        &mut transform,
        &Operation::Death { motion: None }
    ));
    assert_eq!(anim.dead, Some(0.0));
    assert!(anim.action.is_none());
    assert_eq!(velocity, Vec3::ZERO);
    assert_eq!(transform.translation, Vec3::new(2.0, 0.0, 4.0));
    assert_eq!(anim.yaw, 90_f32.to_radians());
    assert_eq!(spec.outfit, "royal-princess");
    assert!(spec.equipment.is_empty());
}

#[test]
fn effect_track_is_bounded_capture_only_and_preserves_disclosure_segments() {
    let mut value = fixture();
    value["effects"] = json!([{"tick":0,"delivery":"projectile",
        "presentation":{"form":"missile","visual":"neutral","style":null,
            "object":{"kind":{"type":"item","class":"weapon"},"name":"arrow","asset":"item.weapon.arrow"}},
        "admitted_assets":["item.weapon.arrow"],
        "segments":[[[0,1,0],[1,1,0]],[[4,1,0],[5,1,0]]]}]);
    // Use the public protocol serializer, not a hand-guessed tagged object shape.
    value["effects"][0]["presentation"]["object"] =
        serde_json::to_value(tor_protocol::ObjectPresentation {
            name: "arrow".into(),
            asset: Some("item.weapon.arrow".into()),
            kind: tor_protocol::ObjectPresentationKind::Item {
                class: tor_protocol::ItemClass::Weapon,
            },
        })
        .unwrap();
    let script = parse(value.clone()).unwrap();
    assert_eq!(
        script.effects[0].object_model(),
        Some(tor_client_3d_model::ItemModel::Arrow)
    );
    let mut unadmitted = script.effects[0].clone();
    unadmitted.admitted_assets.clear();
    assert_eq!(unadmitted.object_model(), None);
    assert_eq!(
        serde_json::to_value(script).unwrap()["effects"][0]["segments"]
            .as_array()
            .unwrap()
            .len(),
        2
    );
    assert!(Script::parse_live(&serde_json::to_vec(&value).unwrap()).is_err());
    for (key, invalid) in [
        ("segments", json!([])),
        ("segments", json!([[]])),
        ("segments", json!([[[1000000, 0, 0]]])),
        ("tick", json!(1)),
        ("admitted_assets", json!(["https://example.com/asset"])),
    ] {
        let mut bad = value.clone();
        bad["effects"][0][key] = invalid;
        assert!(parse(bad).is_err(), "{key}");
    }
    let mut bad = value;
    bad["effects"][0]["secret_actor"] = json!(123);
    assert!(parse(bad).is_err());
}

#[test]
fn scripted_abilities_replay_the_gameplay_move_without_caption_fallback() {
    use crate::{creatures::Move, props::Accent};
    for (id, expected) in [
        ("rogue.corrode", Move::Touch(Accent::Amber)),
        ("rogue.breath_weapon", Move::Breath(Accent::Ember)),
        ("rogue.confusing_gaze", Move::Gaze),
        ("rogue.venomous_bite", Move::Bite(Accent::Teal)),
        ("basic_melee", Move::Strike),
        ("read_the_rhythm", Move::Focus),
        ("filch_charm", Move::Filch),
        ("filch_gold", Move::Filch),
    ] {
        let mut v = fixture();
        v["captures"][0]["tick"] = json!(10);
        v["events"] = json!([
            {"tick":1, "actor":"woman", "operation":{"type":"action", "name":id}}
        ]);
        let script = parse(v).unwrap_or_else(|error| panic!("{id}: {error}"));
        let mut spec = script.actors[0].clone();
        let mut anim = spec.animation(Vec3::ZERO, 0.0);
        let mut velocity = Vec3::ZERO;
        let mut transform = Transform::default();
        assert!(!apply_operation(
            &mut spec,
            &mut velocity,
            &mut anim,
            &mut transform,
            &script.events[0].operation
        ));
        assert_eq!(anim.action, Some((expected, 0.0)), "{id}");
        assert_eq!(Move::for_ability(id, None), expected, "{id}");
    }

    // Live views keep their neutral fallback for unknown server abilities; a
    // scripted review must reject a typo instead of capturing the wrong move.
    for name in ["rogue.corode", "Corrode", "unknown_ability"] {
        let mut v = fixture();
        v["captures"][0]["tick"] = json!(10);
        v["events"] = json!([
            {"tick":1, "actor":"woman", "operation":{"type":"action", "name":name}}
        ]);
        assert_eq!(parse(v).err(), Some(format!("unsupported action {name}")));
        assert_eq!(Move::for_ability(name, None), Move::Gesture);
    }
}

#[test]
fn death_review_accepts_three_explicit_reproducible_choices() {
    let mut v = fixture();
    v["captures"][0]["tick"] = json!(200);
    for name in ["collapse", "stagger", "dramatic"] {
        v["events"] = json!([{
            "tick": 1, "actor": "woman", "operation": {"type": "death", "motion": name}
        }]);
        assert!(parse(v.clone()).is_ok(), "death review lacks {name}");
    }
    v["events"][0]["operation"]["motion"] = json!("unknown");
    assert!(parse(v).is_err());
}
