use super::*;

fn condition() -> ConditionId {
    ConditionId::new("fixture.confused").unwrap()
}

#[test]
fn control_specs_reject_invalid_duration_radius_and_extra_fields() {
    let valid = serde_json::json!({"kind":"hold_nearby","condition":"fixture.confused","duration":1000,"radius":2});
    assert!(serde_json::from_value::<ControlSpec>(valid.clone()).is_ok());
    for (field, value) in [("duration", 0), ("radius", 0), ("radius", 9)] {
        let mut bad = valid.clone();
        bad[field] = value.into();
        assert!(serde_json::from_value::<ControlSpec>(bad).is_err());
    }
    let mut bad = valid;
    bad["resist_scare"] = true.into();
    assert!(serde_json::from_value::<ControlSpec>(bad).is_err());
}

#[test]
fn confusion_charge_replaces_instead_of_banking_and_miss_retains_it() {
    let mut state = ControlState::default();
    let payload = ConditionPayload {
        condition: condition(),
        duration: 2000,
    };
    state.arm_confusion(payload.clone());
    state.arm_confusion(payload.clone());
    assert_eq!(state.take_confusion(false), None);
    assert_eq!(state.take_confusion(true), Some(payload));
    assert_eq!(state.take_confusion(true), None);
}

#[test]
fn scare_approach_receipt_survives_serialization_and_only_departure_rearms() {
    let mut state = ControlState::default();
    assert_eq!(
        state.enter_scared(&[ItemId(7)], &[ItemId(7)]).unwrap(),
        vec![ItemId(7)]
    );
    assert!(state
        .enter_scared(&[ItemId(7)], &[ItemId(7)])
        .unwrap()
        .is_empty());
    let encoded = serde_json::to_value(&state).unwrap();
    let mut restored: ControlState = serde_json::from_value(encoded).unwrap();
    assert!(restored
        .enter_scared(&[ItemId(7)], &[ItemId(7)])
        .unwrap()
        .is_empty());
    assert!(restored.enter_scared(&[], &[]).unwrap().is_empty());
    assert_eq!(
        restored.enter_scared(&[ItemId(7)], &[ItemId(7)]).unwrap(),
        vec![ItemId(7)]
    );
}

#[test]
fn control_state_is_strict_and_contact_ids_are_sorted_unique_bounded() {
    let positive = serde_json::to_value(ControlState::default()).unwrap();
    assert!(serde_json::from_value::<ControlState>(positive.clone()).is_ok());
    for field in ["confusion", "held", "flee", "scare_contacts"] {
        let mut value = positive.clone();
        value.as_object_mut().unwrap().remove(field);
        assert!(serde_json::from_value::<ControlState>(value).is_err());
    }
    for ids in [vec![7, 7], vec![7, 6], vec![0], vec![u64::MAX], vec![1; 65]] {
        let mut value = positive.clone();
        value["scare_contacts"] = serde_json::json!(ids
            .into_iter()
            .map(|item| serde_json::json!({"item":item,"attempted":true}))
            .collect::<Vec<_>>());
        assert!(serde_json::from_value::<ControlState>(value).is_err());
    }
}

fn at(x: i32) -> Location {
    Location {
        region: tor_world::RegionId(1),
        position: tor_world::Position { x, y: 1, z: 0 },
    }
}
fn game() -> Game {
    let mut document = crate::test_creatures::ruleset().document().clone();
    for (id, restrictions, preparation) in [
        ("fixture.scared", vec![], "preserve"),
        ("fixture.held", vec!["voluntary_actions"], "pause"),
        ("fixture.sleep", vec!["voluntary_actions"], "pause"),
        ("fixture.frozen", vec!["voluntary_actions"], "pause"),
        ("fixture.medusa_confusion", vec![], "preserve"),
        ("fixture.potion_confusion", vec![], "preserve"),
        ("fixture.hallucination", vec![], "preserve"),
        ("fixture.blindness", vec![], "preserve"),
        ("fixture.invisibility", vec![], "preserve"),
        ("fixture.confused", vec![], "preserve"),
        ("fixture.scoped", vec![], "preserve"),
        ("fixture.permanent", vec![], "preserve"),
    ] {
        document.conditions.push(
            serde_json::from_value(serde_json::json!({
                "id":id,"family":id,"name":id,"lifecycle":"timed",
                "modifiers":[],"stacking":{"kind":"keep"},"source_scoped":false,
                "descriptors":[],"capacity":"reject",
                "timing":{"kind":"actor_active","on_expiry":{"kind":"remove"}},
                "restrictions":restrictions,"preparation":preparation
            }))
            .unwrap(),
        );
    }
    for condition in &mut document.conditions {
        match condition.id.as_str() {
            "fixture.medusa_confusion" | "fixture.potion_confusion" => {
                condition.modifiers.push(
                    serde_json::from_value(serde_json::json!({
                        "scope": "always",
                        "op": {"kind": "locomotion", "value": {"kind": "confused",
                            "chance": {"numerator": 4, "denominator": 5}}},
                    }))
                    .unwrap(),
                );
            }
            "fixture.blindness" => {
                condition.modifiers.push(
                    serde_json::from_value(serde_json::json!({
                        "scope": "always",
                        "op": {"kind": "perception", "value": {"kind": "sight", "enabled": false}},
                    }))
                    .unwrap(),
                );
            }
            "fixture.invisibility" => {
                condition.modifiers.push(
                    serde_json::from_value(serde_json::json!({
                        "scope": "always",
                        "op": {"kind": "perception", "value": {"kind": "invisible", "enabled": true}},
                    }))
                    .unwrap(),
                );
            }
            "fixture.hallucination" => {
                condition.hallucinating = true;
                condition.stacking = crate::rules::Stacking::Extend;
            }
            _ => {}
        }
        if condition.id.as_str() == "fixture.scoped" {
            condition.source_scoped = true;
        }
        if condition.id.as_str() == "fixture.permanent" {
            condition.timing = crate::rules::ConditionTiming::UntilRemoved;
        }
    }
    let species = crate::test_creatures::species();
    let species_id = species.id.clone();
    let content = crate::creatures::Content::new(
        crate::rules::Ruleset::validate(document).unwrap(),
        crate::creatures::ScenarioCatalog {
            species: [(species_id.clone(), species)].into(),
            templates: Default::default(),
        },
    )
    .unwrap();
    let content = crate::creatures::Content::with_presentation_catalog(
        &content,
        crate::appearance_catalog::PresentationCatalog::new(
            vec![crate::appearance_catalog::CreatureAppearance {
                name: "clockwork teapot".into(),
                asset: None,
            }],
            vec![],
        )
        .unwrap(),
    );
    let build = crate::creatures::CreatureBuild::new(
        content.clone(),
        species_id,
        crate::progression::HdLedger::seeded(vec![crate::progression::HdSource::Racial], 42)
            .unwrap(),
        crate::attributes::ManaBinding::Intellect,
        [
            crate::attributes::Skill::Deception,
            crate::attributes::Skill::Persuasion,
        ],
    )
    .unwrap();
    let mut game = Game::two_room_in_stone(42, content);
    for x in [1, 4] {
        let id = game
            .spawn_actor(at(x), std::num::NonZeroU64::new(100).unwrap())
            .unwrap();
        game.configure_creature(
            id,
            crate::CreatureIdentity {
                corpse_identity: format!("item.corpse.test.subject{x}").parse().unwrap(),
                name: format!("subject{x}"),
                faction: format!("side{x}"),
            },
            build.clone(),
        )
        .unwrap();
    }
    game.combat
        .hostility
        .insert("side1".into(), ["side4".into()].into());
    game.combat
        .hostility
        .insert("side4".into(), ["side1".into()].into());
    game.configure_ai(
        ActorId(2),
        crate::ai::AiProfile {
            idle: crate::behavior::IdleBehavior::Wait,
            ..Default::default()
        },
    )
    .unwrap();
    game
}
fn scare(game: &mut Game) -> ItemId {
    let mut spec = crate::ItemSpec::ordinary(
        "item.test.unread-page".parse().unwrap(),
        "unread page".into(),
    );
    spec.class = crate::ItemClass::Scroll;
    spec.stackable = true;
    spec.ground_scare = Some(ConditionPayload {
        condition: ConditionId::new("fixture.scared").unwrap(),
        duration: 1000,
    });
    spec.readable = Some(crate::ReadableSpec {
        control: Some(ControlSpec::Nothing {}),
        descriptors: vec![],
        effects: vec![],
        identify: None,
        discovery: crate::ItemDiscovery::Never,
    });
    game.place_item_stack(80, at(1), None, 1, spec).unwrap()
}

#[test]
fn occupied_scroll_applies_no_roll_flee_snapshot_and_queries_do_not_refresh() {
    let mut game = game();
    scare(&mut game);
    let rng = game.draws.clone();
    game.teleport(ActorId(2), at(2)).unwrap();
    game.reconcile_control_contacts().unwrap();
    assert_eq!(game.forced_flee_location(ActorId(2)), Some(at(1)));
    assert_eq!(
        game.draws.clone(),
        rng,
        "Scare has no resistance or activation roll"
    );
    let stored = serde_json::to_value(&game.actors[&ActorId(2)].control).unwrap();
    assert!(stored["flee"].get("target").is_none());
    assert!(
        stored["flee"].get("actor").is_none(),
        "the forced objective stores location, not occupant identity"
    );
    game.advance_physics(600).unwrap();
    for _ in 0..3 {
        game.observe(ActorId(2)).unwrap();
        game.reconcile_control_contacts().unwrap();
    }
    game.advance_physics(1000).unwrap();
    assert_eq!(
        game.forced_flee_location(ActorId(2)),
        None,
        "standing in range does not refresh the timer"
    );
    game.teleport(ActorId(2), at(4)).unwrap();
    game.teleport(ActorId(2), at(2)).unwrap();
    assert_eq!(
        game.forced_flee_location(ActorId(2)),
        Some(at(1)),
        "a genuine return is a new approach"
    );
}

#[test]
fn ward_recoil_is_seen_once_and_uses_the_observers_apparent_creature() {
    for (blind, hallucinating) in [(false, false), (false, true), (true, false), (true, true)] {
        let mut game = game();
        let reader = ActorId(1);
        let target = ActorId(2);
        scare(&mut game);
        for (active, id) in [
            (blind, "fixture.blindness"),
            (hallucinating, "fixture.hallucination"),
        ] {
            if active {
                game.apply_condition(reader, &ConditionId::new(id).unwrap(), reader, 1_000)
                    .unwrap();
            }
        }
        game.take_script_report();
        game.teleport(target, at(2)).unwrap();
        game.reconcile_control_contacts().unwrap();
        assert_eq!(
            game.forced_flee_location(target),
            Some(at(1)),
            "sight cannot change the ward"
        );
        let report = game.take_script_report();
        if blind {
            assert!(
                report.gameplay_narration.is_empty(),
                "no visual ward cue while blind"
            );
        } else {
            let view = game.observe(reader).unwrap();
            let mob = view
                .visible_actors
                .iter()
                .find(|actor| actor.id == target)
                .unwrap();
            assert_eq!(
                mob.name.as_str(),
                if hallucinating {
                    "clockwork teapot"
                } else {
                    "subject4"
                },
            );
            assert_eq!(
                report.gameplay_narration.len(),
                1,
                "one cue when flight begins"
            );
            assert_eq!(
                report.gameplay_narration[0].audience,
                crate::scripting::Audience::Actor(reader)
            );
            assert_eq!(
                report.gameplay_narration[0].segments,
                [crate::scripting::MessageSegment::Text(format!(
                    "The {} recoils and flees.",
                    mob.name
                ))]
            );
        }
        for _ in 0..3 {
            game.reconcile_control_contacts().unwrap();
        }
        assert!(
            game.take_script_report().gameplay_narration.is_empty(),
            "no repeats while still near"
        );
    }
}

#[test]
fn removing_ground_scroll_does_not_cancel_earned_flee_or_track_occupant() {
    let mut game = game();
    let item = scare(&mut game);
    game.teleport(ActorId(2), at(2)).unwrap();
    game.reconcile_control_contacts().unwrap();
    game.items.remove(&item);
    game.teleport(ActorId(1), at(3)).unwrap();
    game.reconcile_control_contacts().unwrap();
    assert_eq!(game.forced_flee_location(ActorId(2)), Some(at(1)));
    game.advance_physics(1000).unwrap();
    assert_eq!(game.forced_flee_location(ActorId(2)), None);
}

#[test]
fn ordinary_actor_has_no_forced_ai_lock_and_nothing_read_still_owns_one_paid_unit() {
    let mut game = game();
    let item = scare(&mut game);
    let ordinary = game
        .spawn_actor(at(3), std::num::NonZeroU64::new(100).unwrap())
        .unwrap();
    game.reconcile_control_contacts().unwrap();
    assert_eq!(game.forced_flee_location(ordinary), None);
    // A readable's frozen control mode is checked against the exact held item.
    game.items
        .edit(item, |item| {
            item.location = ItemLocation::Carried(ActorId(1))
        })
        .unwrap();
    let plan = game
        .plan_work(ActorId(1), crate::Work::Read { item })
        .unwrap();
    assert!(plan.preparation() > 0);
    assert!(game.item_allocation(&plan).is_ok());
    let mut forged = plan;
    if let crate::abilities::Plan::Read { control, .. } = &mut forged {
        *control = Some(ControlSpec::Aggravate {});
    }
    assert!(
        game.item_allocation(&forged).is_err(),
        "a read cannot substitute a different control payload"
    );
}

#[test]
fn scare_timer_and_approach_survive_checkpoint_and_inactive_floor_time() {
    let mut game = game();
    scare(&mut game);
    game.teleport(ActorId(2), at(2)).unwrap();
    game.reconcile_control_contacts().unwrap();
    // This timer fixture advances physics without executing scheduler actions;
    // establish the matching authored ready boundary before saving it.
    for actor in [ActorId(1), ActorId(2)] {
        game.actors.get_mut(&actor).unwrap().ready_at = 300;
    }
    game.advance_physics(300).unwrap();
    let mut shared = crate::checkpoint::SharedState::default();
    let checkpoint = game.checkpoint(&mut shared);
    let mut game = Game::restore_checkpoint(checkpoint, &shared, game.content().clone()).unwrap();
    game.reconcile_control_contacts().unwrap();
    let mut records = crate::streaming::MemoryRecords::default();
    let regions = [tor_world::RegionId(1), tor_world::RegionId(2)].into();
    game.apply_region_transition(
        &crate::streaming::RegionTransition {
            active: Default::default(),
            loaded: regions,
        },
        &mut records,
    )
    .unwrap();
    game.advance_physics(3000).unwrap();
    assert_eq!(game.forced_flee_location(ActorId(2)), Some(at(1)));
    game.apply_region_transition(
        &crate::streaming::RegionTransition {
            active: [tor_world::RegionId(1)].into(),
            loaded: [tor_world::RegionId(1), tor_world::RegionId(2)].into(),
        },
        &mut records,
    )
    .unwrap();
    game.advance_physics(3699).unwrap();
    assert_eq!(game.forced_flee_location(ActorId(2)), Some(at(1)));
    game.advance_physics(3700).unwrap();
    game.reconcile_control_contacts().unwrap();
    assert_eq!(
        game.forced_flee_location(ActorId(2)),
        None,
        "restore or reactivation cannot rearm an unbroken approach"
    );
}

#[test]
fn hold_release_uses_the_shared_condition_and_preserves_unrelated_conditions() {
    let mut game = game();
    let held = ConditionPayload {
        condition: ConditionId::new("fixture.held").unwrap(),
        duration: 1000,
    };
    assert!(game
        .apply_control_condition(ActorId(1), ActorId(2), &held)
        .unwrap());
    let owned = game.owned_control_condition(ActorId(2), &held.condition);
    game.actors.get_mut(&ActorId(2)).unwrap().control.held = owned;
    game.apply_control_condition(
        ActorId(1),
        ActorId(2),
        &ConditionPayload {
            condition: condition(),
            duration: 2000,
        },
    )
    .unwrap();
    assert!(!game.condition_allows_voluntary_input(ActorId(2)));
    game.release_control_hold(ActorId(2)).unwrap();
    assert!(game.condition_allows_voluntary_input(ActorId(2)));
    assert!(game
        .creature(ActorId(2))
        .unwrap()
        .conditions()
        .has_active(&condition()));
    let before = game.clone();
    game.release_control_hold(ActorId(2)).unwrap();
    assert_eq!(game, before, "a later rider or hook cannot release twice");
}

#[test]
fn paid_read_of_a_nothing_payload_still_spends_one_unit() {
    let mut game = game();
    let item = scare(&mut game);
    game.items
        .edit(item, |item| {
            item.location = ItemLocation::Carried(ActorId(1));
            item.quantity = 2;
        })
        .unwrap();
    game.combat.ai.clear();
    game.actors.get_mut(&ActorId(2)).unwrap().ready_at = 10_000;
    let issued = game
        .admit_intention(
            ActorId(1),
            crate::Action::Read { item },
            crate::IntentionOrigin::Human,
        )
        .unwrap();
    let done = game.execute_next_intention().unwrap();
    assert_eq!(done.intention.id, issued);
    done.outcome.unwrap();
    assert_eq!(
        game.items[&item].quantity, 1,
        "the wasted read still pays one scroll"
    );
    assert!(game.tick > 0, "the wasted read is not a free command");
    assert_eq!(game.actors[&ActorId(1)].control, ControlState::default());
}

fn read_last_scare(game: &mut Game, item: ItemId, cursed: bool) {
    let reader = ActorId(1);
    game.items
        .edit(item, |item| {
            let fear = item.spec.ground_scare.clone().unwrap();
            item.spec.readable.as_mut().unwrap().control = Some(ControlSpec::ScareVisible {
                fear,
                wake_conditions: ["fixture.sleep", "fixture.frozen"]
                    .map(|id| ConditionId::new(id).unwrap()),
            });
            item.location = ItemLocation::Carried(reader);
            item.condition.cursed = cursed;
        })
        .unwrap();
    game.combat.ai.clear();
    game.actors.get_mut(&ActorId(2)).unwrap().ready_at = 10_000;
    let issued = game
        .admit_intention(
            reader,
            crate::Action::Read { item },
            crate::IntentionOrigin::Human,
        )
        .unwrap();
    let done = game.execute_next_intention().unwrap();
    assert_eq!(done.intention.id, issued);
    done.outcome.unwrap();
    assert!(
        !game.items.contains_key(&item),
        "the exact last unit was consumed"
    );
}

#[test]
fn paid_scare_reversal_requires_real_sight_and_uses_curse_or_either_confusion() {
    let reader = ActorId(1);
    let target = ActorId(2);
    for (cursed, special_condition, reversed) in [
        (true, None, true),
        (false, Some("fixture.medusa_confusion"), true),
        (false, Some("fixture.potion_confusion"), true),
        (false, Some("fixture.hallucination"), false),
        (true, Some("fixture.blindness"), false),
    ] {
        let mut game = game();
        let item = scare(&mut game);
        game.teleport(target, at(2)).unwrap();
        game.reconcile_control_contacts().unwrap();
        assert_eq!(game.forced_flee_location(target), Some(at(1)));
        if let Some(id) = special_condition {
            game.apply_condition(reader, &ConditionId::new(id).unwrap(), reader, 1_000)
                .unwrap();
        }
        assert_eq!(
            game.genuinely_sees_actor(reader, target, 8),
            special_condition != Some("fixture.blindness"),
            "certify the sight/near-field distinction before the read"
        );
        let [sleep, frozen, held] = ["fixture.sleep", "fixture.frozen", "fixture.held"]
            .map(|id| ConditionId::new(id).unwrap());
        for condition in [&sleep, &frozen, &held] {
            game.apply_condition(target, condition, reader, 1_000)
                .unwrap();
        }
        game.take_script_report(); // discard the separate, earlier ward cue
        read_last_scare(&mut game, item, cursed);
        assert_eq!(
            game.forced_flee_location(target),
            (!reversed).then_some(at(1)),
            "cursed={cursed}, condition={special_condition:?}"
        );
        let mob = game.creature(target).unwrap();
        assert_eq!(mob.conditions().has_active(&sleep), !reversed);
        assert_eq!(mob.conditions().has_active(&frozen), !reversed);
        assert!(
            mob.conditions().has_active(&held),
            "unrelated action denial must remain"
        );
        let cue = match special_condition {
            Some("fixture.blindness") => "You hear a drawn-out wail in the distance.",
            Some("fixture.hallucination") => "You hear teapots cackling nearby.",
            _ => "You hear a drawn-out wail nearby.",
        };
        let report = game.take_script_report();
        assert_eq!(report.gameplay_narration.len(), 1);
        assert_eq!(
            report.gameplay_narration[0].segments,
            [crate::scripting::MessageSegment::Text(cue.into())]
        );
    }
}

#[test]
fn arming_confusion_uses_the_readers_actual_senses_not_a_creature_reaction() {
    for (blind, hallucinating, cue) in [
        (false, false, "Your hands begin to glow red."),
        (true, false, "Your hands begin to tingle."),
        (false, true, "Your hands glow a color you can't quite name."),
        (
            true,
            true,
            "Your hands tingle as if they were full of tiny bells.",
        ),
    ] {
        let mut game = game();
        let reader = ActorId(1);
        for (active, id) in [
            (blind, "fixture.blindness"),
            (hallucinating, "fixture.hallucination"),
        ] {
            if active {
                game.apply_condition(reader, &ConditionId::new(id).unwrap(), reader, 1_000)
                    .unwrap();
            }
        }
        let condition = condition();
        let read = ControlSpec::ArmConfusion {
            condition: condition.clone(),
            duration: 200,
        };
        assert!(game.resolve_control_read(reader, &read, false).unwrap());
        assert!(game.actors[&reader].control.confusion.is_some());
        assert!(!game
            .creature(ActorId(2))
            .unwrap()
            .conditions()
            .has_active(&condition));
        let report = game.take_script_report();
        assert_eq!(report.gameplay_narration.len(), 1);
        assert_eq!(
            report.gameplay_narration[0].segments,
            [crate::scripting::MessageSegment::Text(cue.into())]
        );
    }
}

#[test]
fn ordinary_paid_scare_distinguishes_resistance_from_the_audible_distance() {
    for landed in [true, false] {
        let mut game = game();
        let reader = ActorId(1);
        let target = ActorId(2);
        let item = scare(&mut game);
        assert!(game.genuinely_sees_actor(reader, target, 8));
        assert_eq!(game.forced_flee_location(target), None);
        // Check the independent resistance kernel once per seed. The actual
        // paid read must agree without a second roll or a hidden cue change.
        let seed = (0..128)
            .find(|&seed| {
                let mut trial = game.clone();
                trial.pin_draws(reader, seed);
                trial.control_lore_check(reader, target).unwrap() == landed
            })
            .expect("the ordinary fixture exercises each resistance result");
        game.pin_draws(reader, seed);
        read_last_scare(&mut game, item, false);
        assert_eq!(game.forced_flee_location(target), landed.then_some(at(1)));
        let report = game.take_script_report();
        let cue = &report.gameplay_narration;
        assert_eq!(cue.len(), 1, "the reader hears one cue even when resisted");
        assert_eq!(cue[0].audience, crate::scripting::Audience::Actor(reader));
        assert_eq!(
            cue[0].segments,
            [crate::scripting::MessageSegment::Text(
                "You hear a burst of laughter nearby.".into()
            )]
        );
    }
}

#[test]
fn scare_laughter_signals_nearby_unseen_life_on_a_visible_square() {
    let mut game = game();
    let reader = ActorId(1);
    let target = ActorId(2);
    let item = scare(&mut game);
    game.apply_condition(
        target,
        &ConditionId::new("fixture.invisibility").unwrap(),
        target,
        1_000,
    )
    .unwrap();
    assert!(game
        .scene_snapshot(reader)
        .unwrap()
        .1
        .iter()
        .any(|cell| { cell.physical && !cell.wall && cell.location == at(4) }));
    assert!(!game.genuinely_sees_actor(reader, target, 8));
    read_last_scare(&mut game, item, false);
    let report = game.take_script_report();
    let cue = &report.gameplay_narration;
    assert_eq!(cue.len(), 1);
    assert_eq!(
        cue[0].segments,
        [crate::scripting::MessageSegment::Text(
            "You hear a burst of laughter nearby.".into(),
        )],
        "the sound discloses proximity, not the creature or its position",
    );
}

#[test]
fn first_occupancy_can_trigger_but_swaps_and_reoccupancy_cannot_repeat_approach() {
    let mut state = ControlState::default();
    assert!(state.enter_scared(&[ItemId(7)], &[]).unwrap().is_empty());
    assert_eq!(
        state.enter_scared(&[ItemId(7)], &[ItemId(7)]).unwrap(),
        vec![ItemId(7)]
    );
    assert!(state.enter_scared(&[ItemId(7)], &[]).unwrap().is_empty());
    assert!(state
        .enter_scared(&[ItemId(7)], &[ItemId(7)])
        .unwrap()
        .is_empty());
    state.enter_scared(&[], &[]).unwrap();
    assert_eq!(
        state.enter_scared(&[ItemId(7)], &[ItemId(7)]).unwrap(),
        vec![ItemId(7)]
    );
}

#[test]
fn old_control_ownership_cannot_reanimate_after_condition_removal_or_expiry() {
    let mut game = game();
    scare(&mut game);
    game.teleport(ActorId(2), at(2)).unwrap();
    game.reconcile_control_contacts().unwrap();
    let scared = ConditionId::new("fixture.scared").unwrap();
    let stale = game.actors[&ActorId(2)].control.clone();
    game.apply_effects(
        ActorId(2),
        &[crate::rules::Effect::RemoveCondition {
            condition: scared.clone(),
        }],
    )
    .unwrap();
    game.apply_control_condition(
        ActorId(1),
        ActorId(2),
        &ConditionPayload {
            condition: scared,
            duration: 1000,
        },
    )
    .unwrap();
    assert_eq!(
        game.forced_flee_location(ActorId(2)),
        None,
        "unrelated new generation cannot inherit an old location"
    );
    // Even a stale in-memory copy cannot mistake the later condition generation.
    game.actors.get_mut(&ActorId(2)).unwrap().control = stale;
    assert_eq!(game.forced_flee_location(ActorId(2)), None);
    let mut settled = game.actor_outcome(ActorId(2)).unwrap();
    settled.state.control.reconcile_conditions(
        settled
            .state
            .combat
            .as_ref()
            .map(|combat| combat.creature().conditions()),
    );
    game.apply_outcome(settled).unwrap();
    let held = ConditionPayload {
        condition: ConditionId::new("fixture.held").unwrap(),
        duration: 1000,
    };
    game.apply_control_condition(ActorId(1), ActorId(2), &held)
        .unwrap();
    let owned = game.owned_control_condition(ActorId(2), &held.condition);
    game.actors.get_mut(&ActorId(2)).unwrap().control.held = owned;
    game.advance_physics(1000).unwrap();
    game.apply_control_condition(ActorId(1), ActorId(2), &held)
        .unwrap();
    game.release_control_hold(ActorId(2)).unwrap();
    assert!(
        !game.condition_allows_voluntary_input(ActorId(2)),
        "later unrelated Hold survives the old release hook"
    );
}

#[test]
fn control_payload_rejects_source_scoped_condition_ownership() {
    let fixture = game();
    let mut document = fixture.content.rules().document().clone();
    let payload = ConditionPayload {
        condition: ConditionId::new("fixture.scared").unwrap(),
        duration: 1000,
    };
    assert!(payload.valid(fixture.content.rules()));
    document
        .conditions
        .iter_mut()
        .find(|condition| condition.id == payload.condition)
        .unwrap()
        .source_scoped = true;
    let rules = crate::rules::Ruleset::validate(document).unwrap();
    assert!(!payload.valid(&rules));
}

#[test]
fn first_control_condition_generation_zero_survives_json_and_checkpoint_bytes() {
    for held in [false, true] {
        let mut game = game();
        let payload = ConditionPayload {
            condition: ConditionId::new(if held {
                "fixture.held"
            } else {
                "fixture.scared"
            })
            .unwrap(),
            duration: 1000,
        };
        assert!(game
            .apply_control_condition(ActorId(1), ActorId(2), &payload)
            .unwrap());
        let owned = game
            .owned_control_condition(ActorId(2), &payload.condition)
            .unwrap();
        assert_eq!(owned.generation, 0, "first ordinary condition lifetime");
        assert_eq!(
            game.creature(ActorId(2))
                .unwrap()
                .conditions()
                .next_generation(),
            1
        );
        let mut actor = game.actors.get_mut(&ActorId(2)).unwrap();
        if held {
            actor.control.held = Some(owned);
        } else {
            actor.control.flee = Some(FleeSource {
                owned,
                location: at(1),
            });
        }
        drop(actor);
        let control = game.actors[&ActorId(2)].control.clone();
        let encoded = serde_json::to_value(&control).unwrap();
        assert_eq!(
            serde_json::from_value::<ControlState>(encoded.clone()).unwrap(),
            control
        );
        let mut shared = crate::checkpoint::SharedState::default();
        let snapshot =
            serde_json::from_slice(&serde_json::to_vec(&game.checkpoint(&mut shared)).unwrap())
                .unwrap();
        let shared = serde_json::from_slice(&serde_json::to_vec(&shared).unwrap()).unwrap();
        let restored = Game::restore_checkpoint(snapshot, &shared, game.content().clone()).unwrap();
        assert_eq!(restored, game);
        assert_eq!(restored.actors[&ActorId(2)].control, control);

        let mut exhausted = encoded.clone();
        let owned = if held {
            &mut exhausted["held"]
        } else {
            &mut exhausted["flee"]["owned"]
        };
        owned["generation"] = serde_json::json!(u64::MAX);
        assert!(serde_json::from_value::<ControlState>(exhausted).is_err());

        let mut forged = encoded;
        let owned = if held {
            &mut forged["held"]
        } else {
            &mut forged["flee"]["owned"]
        };
        owned["generation"] = serde_json::json!(1);
        game.actors.get_mut(&ActorId(2)).unwrap().control = serde_json::from_value(forged).unwrap();
        let mut shared = crate::checkpoint::SharedState::default();
        let snapshot =
            serde_json::from_slice(&serde_json::to_vec(&game.checkpoint(&mut shared)).unwrap())
                .unwrap();
        let shared = serde_json::from_slice(&serde_json::to_vec(&shared).unwrap()).unwrap();
        assert!(
            Game::restore_checkpoint(snapshot, &shared, game.content().clone()).is_err(),
            "an unallocated generation cannot claim the existing condition"
        );
    }
}

#[test]
fn stored_control_ownership_rejects_permanent_or_source_scoped_conditions() {
    let mut canonical = game();
    scare(&mut canonical);
    canonical.teleport(ActorId(2), at(2)).unwrap();
    canonical.reconcile_control_contacts().unwrap();
    let mut shared = crate::checkpoint::SharedState::default();
    let snapshot = canonical.checkpoint(&mut shared);
    assert!(Game::restore_checkpoint(snapshot, &shared, canonical.content().clone()).is_ok());
    for name in ["fixture.permanent", "fixture.scoped"] {
        for held in [false, true] {
            let mut invalid = game();
            let condition = ConditionId::new(name).unwrap();
            if name.ends_with("permanent") {
                invalid
                    .apply_persistent_condition(ActorId(2), &condition, ActorId(1))
                    .unwrap();
            } else {
                invalid
                    .apply_condition(ActorId(2), &condition, ActorId(1), 1000)
                    .unwrap();
            }
            let instance = invalid
                .creature(ActorId(2))
                .unwrap()
                .conditions()
                .instances()
                .find(|entry| entry.condition == condition)
                .unwrap()
                .clone();
            let owned = OwnedCondition {
                condition,
                generation: instance.generation,
            };
            if held {
                invalid.actors.get_mut(&ActorId(2)).unwrap().control.held = Some(owned);
            } else {
                invalid.actors.get_mut(&ActorId(2)).unwrap().control.flee = Some(FleeSource {
                    owned,
                    location: at(1),
                });
            }
            let mut shared = crate::checkpoint::SharedState::default();
            let snapshot = invalid.checkpoint(&mut shared);
            assert!(
                Game::restore_checkpoint(snapshot, &shared, invalid.content().clone()).is_err(),
                "{name}/{held}"
            );
        }
    }
}

#[test]
fn horizontal_body_receives_one_hold_check_and_one_token_consumption() {
    let mut base = game();
    base.teleport(ActorId(2), at(3)).unwrap();
    base.set_body(
        ActorId(2),
        crate::BodySpec {
            cells: vec![[0, 0, 0], [0, 1, 0]],
            eye: [0, 0, 0],
            mass: 80,
        },
    )
    .unwrap();
    assert_eq!(
        base.observe(ActorId(1))
            .unwrap()
            .visible_actors
            .iter()
            .filter(|actor| actor.id == ActorId(2))
            .count(),
        2,
        "both horizontal body cells must qualify for the old duplicate path"
    );
    let token = ConditionId::new("distracted").unwrap();
    base.apply_condition(ActorId(1), &token, ActorId(1), 1000)
        .unwrap();
    assert_eq!(
        base.creature(ActorId(1))
            .unwrap()
            .conditions()
            .qualifying_tokens(base.content.rules(), ActorId(1), false)
            .len(),
        1
    );
    base.actors
        .get_mut(&ActorId(2))
        .unwrap()
        .behavior
        .engagement = Some(crate::behavior::Engagement {
        target: ActorId(1),
        reference: crate::perception::ActorReferenceKind::Creature,
        location: at(1),
        last_seen: base.tick,
    });
    let spec = ControlSpec::HoldNearby {
        condition: ConditionId::new("fixture.held").unwrap(),
        duration: 1000,
        radius: 2,
    };
    let mut outcomes = std::collections::BTreeSet::new();
    for seed in 0..128 {
        // The independent target-cardinality oracle invokes the shared check
        // kernel exactly once, without the area/visible-occurrence collector.
        let mut expected = base.clone();
        expected.pin_draws(ActorId(1), seed);
        let landed = expected.control_lore_check(ActorId(1), ActorId(2)).unwrap();
        assert_ne!(expected.draw_stream(ActorId(1)), seed);
        assert!(!expected
            .creature(ActorId(1))
            .unwrap()
            .conditions()
            .has_active(&token));
        let mut actual = base.clone();
        actual.pin_draws(ActorId(1), seed);
        assert_eq!(
            actual
                .resolve_control_read(ActorId(1), &spec, false)
                .unwrap(),
            landed
        );
        assert_eq!(
            actual.draws.clone(),
            expected.draws.clone(),
            "one Lore roll per creature"
        );
        assert_eq!(
            actual.creature(ActorId(1)).unwrap().conditions(),
            expected.creature(ActorId(1)).unwrap().conditions(),
            "the one paid check consumes the captured next-check source"
        );
        assert_eq!(!actual.condition_allows_voluntary_input(ActorId(2)), landed);
        outcomes.insert(landed);
    }
    assert_eq!(
        outcomes,
        [false, true].into(),
        "resistance cannot retry another body cell"
    );
}

#[test]
fn tall_eye_hold_uses_body_plane_and_has_landed_and_resisted_outcomes() {
    let mut base = game();
    base.teleport(ActorId(2), at(3)).unwrap();
    for actor in [ActorId(1), ActorId(2)] {
        base.set_body(
            actor,
            crate::BodySpec {
                cells: vec![[0, 0, 0], [0, 0, 1]],
                eye: [0, 0, 1],
                mass: 80,
            },
        )
        .unwrap();
    }
    base.actors
        .get_mut(&ActorId(2))
        .unwrap()
        .behavior
        .engagement = Some(crate::behavior::Engagement {
        target: ActorId(1),
        reference: crate::perception::ActorReferenceKind::Creature,
        location: at(1),
        last_seen: 0,
    });
    let spec = ControlSpec::HoldNearby {
        condition: ConditionId::new("fixture.held").unwrap(),
        duration: 1000,
        radius: 2,
    };
    let mut outcomes = std::collections::BTreeSet::new();
    for seed in 0..128 {
        let mut trial = base.clone();
        trial.pin_draws(ActorId(1), seed);
        let before = trial.draws.clone();
        let landed = trial
            .resolve_control_read(ActorId(1), &spec, false)
            .unwrap();
        assert_ne!(
            trial.draws.clone(),
            before,
            "the ordinary tall target must actually receive the Lore test"
        );
        assert_eq!(!trial.condition_allows_voluntary_input(ActorId(2)), landed);
        outcomes.insert(landed);
    }
    assert_eq!(outcomes, [false, true].into());
}

#[test]
fn committed_unavailable_attack_releases_hold_but_retains_confusion_charge() {
    let mut game = game();
    let held = ConditionPayload {
        condition: ConditionId::new("fixture.held").unwrap(),
        duration: 1000,
    };
    game.apply_control_condition(ActorId(1), ActorId(2), &held)
        .unwrap();
    let owned = game.owned_control_condition(ActorId(2), &held.condition);
    game.actors.get_mut(&ActorId(2)).unwrap().control.held = owned;
    let charge = ConditionPayload {
        condition: condition(),
        duration: 2000,
    };
    game.actors
        .get_mut(&ActorId(1))
        .unwrap()
        .control
        .arm_confusion(charge.clone());
    let outcome = crate::abilities::Outcome {
        actor: ActorId(1),
        target: ActorId(2),
        ability: Some(crate::content_ids::AbilityId::new("basic_melee").unwrap()),
        intention: None,
        result: crate::abilities::OutcomeStatus::Miss,
        check: None,
        resistance: None,
        participation: crate::abilities::AttemptedParticipation::blocked(
            None,
            crate::abilities::UnselectedReason::UnavailableTarget,
        ),
        target_rider_participated: false,
        effects: vec![],
    };
    game.control_on_attack(&outcome).unwrap();
    assert!(game.condition_allows_voluntary_input(ActorId(2)));
    assert!(game.actors[&ActorId(2)].control.held.is_none());
    assert_eq!(game.actors[&ActorId(1)].control.confusion, Some(charge));
}

#[test]
fn no_ground_scare_avoids_neighborhood_work_and_shared_actor_writes() {
    // A nonempty store is not sufficient: carried scare scrolls and ordinary
    // ground items do not supply ground-scare contacts.
    for fixture in 0..3 {
        let mut game = game();
        match fixture {
            0 => {} // Ordinary starting gear remains; absence is checked below.
            1 => {
                let item = scare(&mut game);
                game.items
                    .edit(item, |item| {
                        item.location = ItemLocation::Carried(ActorId(1));
                    })
                    .unwrap();
                assert!(game.items[&item].spec.ground_scare.is_some());
            }
            2 => {
                game.place_item_stack(
                    81,
                    at(1),
                    None,
                    1,
                    crate::ItemSpec::ordinary(
                        "item.test.ordinary-stone".parse().unwrap(),
                        "ordinary stone".into(),
                    ),
                )
                .unwrap();
            }
            _ => unreachable!(),
        }
        assert!(game.alive(ActorId(2)));
        assert!(!game.actor_frozen(ActorId(2)));
        assert!(game.combat.ai.contains_key(&ActorId(2)));
        assert!(game.actors[&ActorId(2)].control.scare_contacts.is_empty());
        assert!(!game
            .items
            .values()
            .any(|item| matches!(item.location, ItemLocation::Ground(_))
                && item.spec.ground_scare.is_some()));
        let expected = game.clone(); // Deliberately retain a shared actor table.
        let rng = game.draws.clone();
        let before = crate::diagnostics::work_counts();
        game.reconcile_control_contacts().unwrap();
        let after = crate::diagnostics::work_counts();
        assert_eq!(
            game, expected,
            "absent-feature reconciliation changes no authoritative state"
        );
        assert_eq!(game.draws.clone(), rng);
        assert_eq!(
            after.control_contact_neighbor_probes - before.control_contact_neighbor_probes,
            0
        );
        assert_eq!(after.actor_table_copies - before.actor_table_copies, 0);
    }
}

#[test]
fn absent_ground_scare_clears_only_eligible_receipts_and_preserves_earned_flee() {
    let mut game = game();
    let item = scare(&mut game);
    game.teleport(ActorId(2), at(2)).unwrap();
    game.reconcile_control_contacts().unwrap();
    assert_eq!(game.forced_flee_location(ActorId(2)), Some(at(1)));
    assert_eq!(game.actors[&ActorId(2)].control.scare_contacts.len(), 1);
    assert!(game.actors[&ActorId(2)].control.scare_contacts[0].attempted);
    // Ordinary actors are excluded by the existing eligibility gate; their
    // historical receipts must not be silently cleared by the absent path.
    game.actors
        .get_mut(&ActorId(1))
        .unwrap()
        .control
        .enter_scared(&[item], &[])
        .unwrap();
    game.items.remove(&item).unwrap();
    let mut expected = game.clone();
    expected
        .actors
        .get_mut(&ActorId(2))
        .unwrap()
        .control
        .scare_contacts
        .clear();
    let rng = game.draws.clone();
    let before = crate::diagnostics::work_counts();
    game.reconcile_control_contacts().unwrap();
    let after = crate::diagnostics::work_counts();
    assert_eq!(game, expected);
    assert_eq!(game.draws.clone(), rng);
    assert_eq!(game.forced_flee_location(ActorId(2)), Some(at(1)));
    assert_eq!(
        after.control_contact_neighbor_probes - before.control_contact_neighbor_probes,
        0
    );
}

#[test]
fn absent_ground_scare_leaves_a_frozen_recipients_receipts_until_it_thaws() {
    let mut game = game();
    let item = scare(&mut game);
    game.teleport(ActorId(2), at(2)).unwrap();
    game.reconcile_control_contacts().unwrap();
    assert_eq!(game.actors[&ActorId(2)].control.scare_contacts.len(), 1);
    let region = game.actors[&ActorId(2)].location.region;
    game.freeze_region_for_body_return_test(region).unwrap();
    assert!(game.actor_frozen(ActorId(2)));
    game.items.remove(&item).unwrap();
    let frozen = game.clone();
    game.reconcile_control_contacts().unwrap();
    assert_eq!(game, frozen, "a frozen recipient's receipts wait for it");
    game.thaw_region_for_test(region).unwrap();
    assert!(!game.actor_frozen(ActorId(2)));
    game.reconcile_control_contacts().unwrap();
    assert!(game.actors[&ActorId(2)].control.scare_contacts.is_empty());
}

#[test]
fn unchanged_present_scare_contact_does_not_copy_shared_actors() {
    let mut game = game();
    scare(&mut game);
    game.teleport(ActorId(2), at(2)).unwrap();
    game.reconcile_control_contacts().unwrap();
    assert_eq!(game.forced_flee_location(ActorId(2)), Some(at(1)));
    assert_eq!(game.actors[&ActorId(2)].control.scare_contacts.len(), 1);
    let expected = game.clone();
    let rng = game.draws.clone();
    let before = crate::diagnostics::work_counts();
    game.reconcile_control_contacts().unwrap();
    let after = crate::diagnostics::work_counts();
    assert_eq!(game, expected);
    assert_eq!(game.draws.clone(), rng);
    assert!(
        after.control_contact_neighbor_probes > before.control_contact_neighbor_probes,
        "present-feature path must still inspect current contacts"
    );
    assert_eq!(after.actor_table_copies - before.actor_table_copies, 0);
}

#[test]
fn absent_ground_scare_still_rejects_unresolvable_recipient_body() {
    let mut game = game();
    let actor = &game.actors[&ActorId(2)];
    assert!(game
        .body_cells(actor.location, actor.orientation, &actor.body)
        .is_some());
    // Fault injection after a valid positive fixture: a multi-cell body in an
    // absent region cannot resolve its neighboring component.
    {
        let mut actor = game.actors.get_mut(&ActorId(2)).unwrap();
        actor.location.region = tor_world::RegionId(999);
        actor.body.cells = vec![[0, 0, 0], [1, 0, 0]];
    }
    let actor = &game.actors[&ActorId(2)];
    assert!(game
        .body_cells(actor.location, actor.orientation, &actor.body)
        .is_none());
    assert!(!game.body_resolves(actor.location, actor.orientation, &actor.body));
    // A single-cell body resolves to its anchor even where no region is loaded.
    let single = crate::BodySpec::default();
    assert!(game
        .body_cells(actor.location, actor.orientation, &single)
        .is_some());
    assert!(game.body_resolves(actor.location, actor.orientation, &single));
    assert!(!game
        .items
        .values()
        .any(|item| matches!(item.location, ItemLocation::Ground(_))
            && item.spec.ground_scare.is_some()));
    let expected = game.clone();
    assert_eq!(
        game.reconcile_control_contacts(),
        Err(GameError::InvalidLocation)
    );
    assert_eq!(game, expected);
}

/// Settle contacts and commit, as a host does after each transaction.
fn committed(mut game: Game) -> Game {
    game.reconcile_control_contacts().unwrap();
    game.commit_settled();
    game
}

fn untouched(game: &Game, actor: ActorId) -> bool {
    !game.touched_actors().unwrap().contains(&actor)
}

#[test]
fn after_a_commit_a_beneficiary_arriving_on_a_scare_scares_its_untouched_neighbour() {
    let mut game = game();
    scare(&mut game);
    game.teleport(ActorId(1), at(3)).unwrap();
    game.teleport(ActorId(2), at(2)).unwrap();
    let mut game = committed(game);
    assert_eq!(game.actors[&ActorId(2)].control.scare_contacts.len(), 1);
    assert_eq!(game.forced_flee_location(ActorId(2)), None);
    // Move actor 1 alone: a teleport would also refresh actor 2's awareness.
    let mut outcome = game.settled_actor_outcome(ActorId(1)).unwrap();
    outcome.state.location = at(1);
    game.apply_outcome(outcome).unwrap();
    assert!(untouched(&game, ActorId(2)));
    game.reconcile_control_contacts().unwrap();
    assert_eq!(game.forced_flee_location(ActorId(2)), Some(at(1)));
}

#[test]
fn after_a_commit_removing_a_scare_clears_its_untouched_neighbours_receipt() {
    let mut game = game();
    let item = scare(&mut game);
    game.teleport(ActorId(2), at(2)).unwrap();
    let mut game = committed(game);
    assert_eq!(game.forced_flee_location(ActorId(2)), Some(at(1)));
    assert_eq!(game.actors[&ActorId(2)].control.scare_contacts.len(), 1);
    game.items.remove(&item).unwrap();
    assert!(untouched(&game, ActorId(2)));
    game.reconcile_control_contacts().unwrap();
    assert!(game.actors[&ActorId(2)].control.scare_contacts.is_empty());
    assert_eq!(game.forced_flee_location(ActorId(2)), Some(at(1)));
}

#[test]
fn after_a_commit_with_no_ground_scare_a_touched_actor_reads_no_contact_cells() {
    let mut game = committed(game());
    assert!(!game.items.has_ground_scares());
    game.teleport(ActorId(2), at(3)).unwrap();
    assert!(!untouched(&game, ActorId(2)));
    let expected = game.clone();
    let before = crate::diagnostics::work_counts();
    let recording = crate::read_set::Recording::start();
    game.reconcile_control_contacts().unwrap();
    let reads = recording.finish();
    let after = crate::diagnostics::work_counts();
    assert_eq!(game, expected);
    assert_eq!(
        after.control_contact_neighbor_probes - before.control_contact_neighbor_probes,
        0
    );
    assert!(!reads.scanned(), "{reads:?}");
    assert!(
        reads.world.contains(&crate::WorldState::GroundScares),
        "{reads:?}"
    );
}

#[test]
fn after_a_commit_with_no_ground_scare_a_touched_body_must_still_resolve() {
    let mut game = committed(game());
    {
        let mut actor = game.actors.get_mut(&ActorId(2)).unwrap();
        actor.location.region = tor_world::RegionId(999);
        actor.body.cells = vec![[0, 0, 0], [1, 0, 0]];
    }
    assert!(!untouched(&game, ActorId(2)));
    assert!(!game.items.has_ground_scares());
    assert_eq!(
        game.reconcile_control_contacts(),
        Err(GameError::InvalidLocation)
    );
}

#[test]
fn after_a_commit_contacts_read_only_the_touched_actors_places() {
    let mut game = game();
    scare(&mut game);
    let reconcile = |game: &mut Game| {
        let recording = crate::read_set::Recording::start();
        game.reconcile_control_contacts().unwrap();
        recording.finish()
    };
    let loaded: BTreeSet<_> = game.loaded_regions().collect();
    let swept = reconcile(&mut game);
    assert!(
        !swept.scanned() && swept.regions == loaded,
        "without a commit it sweeps every loaded region: {swept:?}"
    );
    let mut game = committed(game);
    game.teleport(ActorId(2), at(3)).unwrap();
    let reads = reconcile(&mut game);
    assert!(!reads.scanned(), "{reads:?}");
    assert_eq!(
        reads.regions,
        BTreeSet::from([tor_world::RegionId(1)]),
        "{reads:?}"
    );
}
