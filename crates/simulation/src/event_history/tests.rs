use super::*;
use crate::abilities::{AttemptedParticipation, Outcome, OutcomeStatus, ResolvedEffect};
use crate::content_ids::{AbilityId, TemplateId};
use crate::perception::{ActorDisclosure, PerceptionValue};
use crate::rules::{Modifier, ModifierOp, Scope};
use tor_world::{Location, Position, RegionId};

fn at(x: i32, y: i32) -> Location {
    Location {
        region: RegionId(1),
        position: Position { x, y, z: 0 },
    }
}
fn fixture() -> Game {
    fixture_with_abilities(|_| {})
}

fn fixture_with_abilities(configure: impl FnOnce(&mut Vec<crate::rules::AbilityDef>)) -> Game {
    let species = crate::test_creatures::species();
    let species_id = species.id.clone();
    let mut invisible =
        crate::creatures::Template::new(TemplateId::new("event_invisible").unwrap(), 0);
    invisible.modifiers.push(Modifier {
        cancellable: false,
        scope: Scope::Always,
        op: ModifierOp::Perception {
            value: PerceptionValue::Invisible { enabled: true },
        },
    });
    let mut blind = crate::creatures::Template::new(TemplateId::new("event_blind").unwrap(), 0);
    blind.modifiers.push(Modifier {
        cancellable: false,
        scope: Scope::Always,
        op: ModifierOp::Perception {
            value: PerceptionValue::Sight { enabled: false },
        },
    });
    let mut detecting =
        crate::creatures::Template::new(TemplateId::new("event_detecting").unwrap(), 0);
    detecting.modifiers.push(Modifier {
        cancellable: false,
        scope: Scope::Always,
        op: ModifierOp::Perception {
            value: PerceptionValue::SeeInvisible { enabled: true },
        },
    });
    let mut guised = crate::creatures::Template::new(TemplateId::new("event_guised").unwrap(), 0);
    guised.modifiers.push(Modifier {
        cancellable: false,
        scope: Scope::Always,
        op: ModifierOp::Perception {
            value: PerceptionValue::ObjectGuise {
                skill: crate::attributes::Skill::Stealth,
                edge: 0,
                appearance: Some(crate::perception::GuiseAppearance {
                    name: "closed chest".into(),
                    description: "An ordinary chest.".into(),
                    class: crate::ItemClass::Tool,
                    asset: None,
                }),
            },
        },
    });
    let mut caster = crate::creatures::Template::new(TemplateId::new("event_caster").unwrap(), 0);
    caster.modifiers.push(Modifier {
        cancellable: false,
        scope: Scope::Always,
        op: ModifierOp::GrantAbility {
            ability: AbilityId::new("spark_lance_fire").unwrap(),
        },
    });
    let mut rules = crate::test_creatures::ruleset().document().clone();
    // History disclosure probes need an explicitly visible target effect.
    let mut flash = rules
        .abilities
        .iter()
        .find(|ability| ability.basic_attack)
        .unwrap()
        .clone();
    flash.id = AbilityId::new("event_flash").unwrap();
    flash.name = "Event flash".into();
    flash.basic_attack = false;
    rules.constants.default_abilities.push(flash.id.clone());
    rules.abilities.push(flash);
    configure(&mut rules.abilities);
    rules.conditions.push(serde_json::from_value(serde_json::json!({
        "id":"event_detecting", "family":"event_detecting", "name":"Detecting",
        "lifecycle":"timed", "timing":{"kind":"actor_active","on_expiry":{"kind":"remove"}},
        "restrictions":[], "preparation":"preserve", "modifiers":[{
            "scope":"always", "op":{"kind":"perception","value":{"kind":"see_invisible","enabled":true}}
        }], "stacking":{"kind":"longest"}, "source_scoped":false,
        "descriptors":[], "capacity":"reject"
    })).unwrap());
    let content = crate::creatures::Content::new(
        crate::rules::Ruleset::validate(rules).unwrap(),
        crate::creatures::ScenarioCatalog {
            species: [(species_id.clone(), species)].into(),
            templates: [
                (invisible.id.clone(), invisible),
                (blind.id.clone(), blind),
                (detecting.id.clone(), detecting),
                (guised.id.clone(), guised),
                (caster.id.clone(), caster),
            ]
            .into(),
        },
    )
    .unwrap();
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
    for location in [at(1, 1), at(2, 1), at(2, 2)] {
        let id = game
            .spawn_actor(location, std::num::NonZeroU64::new(100).unwrap())
            .unwrap();
        game.configure_creature(
            id,
            crate::CreatureIdentity {
                corpse_identity: format!("item.corpse.test.actor-{}", id.0).parse().unwrap(),
                name: format!("actor {}", id.0),
                faction: "neutral".into(),
            },
            build.clone(),
        )
        .unwrap();
    }
    game
}
fn template(game: &mut Game, actor: ActorId, name: Option<&str>) {
    let mut build = game.creature(actor).unwrap().build().clone();
    build
        .set_templates(
            name.map(|name| vec![TemplateId::new(name).unwrap()])
                .unwrap_or_default(),
        )
        .unwrap();
    game.rebuild_creature(actor, build).unwrap();
}
fn damage(actor: ActorId, target: ActorId, amount: u32) -> Outcome {
    Outcome {
        resistance: None,
        actor,
        target,
        ability: Some(AbilityId::new("event_flash").unwrap()),
        intention: None,
        result: OutcomeStatus::Applied,
        check: None,
        participation: AttemptedParticipation::target(),
        target_rider_participated: false,
        effects: vec![ResolvedEffect::Damage { amount }],
    }
}
fn events(game: &Game, actor: ActorId) -> Vec<DisclosedCombatEvent> {
    game.observe(actor).unwrap().combat.unwrap().events
}
#[test]
fn rattling_blow_projects_only_a_real_status_change_to_its_recipient() {
    let caster = ActorId(1);
    let target = ActorId(2);
    let witness = ActorId(3);
    let rattled = crate::content_ids::ConditionId::new("rattled").unwrap();
    for (invisible, blind, already_rattled, miss) in [
        (false, false, false, false),
        (true, false, false, false),
        (false, true, false, false),
        (false, true, true, false),
        (false, false, true, false),
        (false, false, false, true),
    ] {
        let mut game = fixture();
        if invisible {
            template(&mut game, caster, Some("event_invisible"));
        }
        if blind {
            template(&mut game, target, Some("event_blind"));
        }
        if already_rattled {
            game.apply_condition(target, &rattled, caster, 600).unwrap();
        }
        let hp = game.health(target).unwrap().0;
        let mut outcome = damage(caster, target, 1);
        outcome.ability = Some(AbilityId::new("rattling_blow").unwrap());
        if miss {
            outcome.result = OutcomeStatus::Miss;
            outcome.check = Some(crate::abilities::ResolvedCheck {
                actor: crate::rules::CheckActor::User,
                success: false,
                opposed: false,
            });
            outcome.participation = crate::abilities::AttemptedParticipation {
                check: crate::abilities::CheckParticipation::TargetInvolved,
                payload: crate::abilities::PayloadParticipation::Empty,
            };
            outcome.effects.clear();
        } else {
            outcome.effects.push(ResolvedEffect::ApplyCondition {
                id: rattled.clone(),
                duration: 200,
            });
        }
        game.apply(outcome).unwrap();
        assert_eq!(
            game.health(target).unwrap().0,
            hp - u64::from(!miss),
            "the recipient experiences the real health change even when blind"
        );
        let received = events(&game, target);
        assert!(!received
            .iter()
            .any(|event| matches!(event, DisclosedCombatEvent::Effect { .. })));
        let expected = if miss {
            OutcomeStatus::Miss
        } else {
            OutcomeStatus::Applied
        };
        if invisible || blind {
            assert!(received.iter().any(|event| matches!(
                event, DisclosedCombatEvent::UnseenAbility { target: actor, outcome, .. }
                    if *actor == target && *outcome == expected
            )));
            assert!(!received
                .iter()
                .any(|event| matches!(event, DisclosedCombatEvent::Ability { .. })));
        } else {
            assert!(received.iter().any(|event| matches!(
                event, DisclosedCombatEvent::Ability { id, outcome, .. }
                    if id.as_str() == "rattling_blow" && *outcome == expected
            )));
        }
        assert_eq!(
            received
                .iter()
                .filter(|event| matches!(
                    event, DisclosedCombatEvent::Condition { id, .. } if *id == rattled
                ))
                .count(),
            usize::from(!already_rattled && !miss),
        );
        assert!(!game.event_log.iter().any(|event| matches!(event,
            CombatEvent::Effect { effect } if matches!(&effect.source, crate::combat::SpatialEffectSource::Ability(id) if id.as_str() == "rattling_blow")
        )));
        for bystander in [caster, witness] {
            assert!(!events(&game, bystander).iter().any(|event| matches!(
                event,
                DisclosedCombatEvent::Effect { .. } | DisclosedCombatEvent::Condition { .. }
            )));
        }
    }
}

fn restored(game: &Game) -> Game {
    let mut shared = crate::checkpoint::SharedState::default();
    let snapshot = game.checkpoint(&mut shared);
    let snapshot = serde_json::from_slice(&serde_json::to_vec(&snapshot).unwrap()).unwrap();
    Game::restore_checkpoint(snapshot, &shared, game.content().clone()).unwrap()
}
fn host_damage(game: &mut Game, amount: u32) {
    game.host_region_continuation = true;
    game.begin_event_batch().unwrap();
    game.apply_outcome(damage(ActorId(1), ActorId(2), amount))
        .unwrap();
    game.seal_participant_events().unwrap();
    game.host_region_continuation = false;
}
fn capture(game: &mut Game, actor: ActorId, witness: &EventObservationWitness) -> Observation {
    let (mut view, _, proof) = game.observe_event_scene(actor).unwrap();
    game.record_event_observation(witness, &proof, &mut view)
        .unwrap();
    view
}

#[test]
fn receipts_are_read_and_written_by_observer() {
    let mut game = fixture();
    let before = game.clone();
    host_damage(&mut game, 1);
    assert_eq!(
        game.receipts_written_since(&before),
        BTreeSet::from([ActorId(1), ActorId(2)]),
        "the event's participants receive receipts"
    );
    assert!(game.receipts_written_since(&game.clone()).is_empty());

    let sealed = game.clone();
    let witness = game.event_observation_witness();
    capture(&mut game, ActorId(3), &witness);
    assert_eq!(
        game.receipts_written_since(&sealed),
        BTreeSet::from([ActorId(3)]),
        "a witness's observation writes only its own receipts"
    );

    let recording = crate::read_set::Recording::start();
    let _ = game.owns_event_receipt(ActorId(1), 0);
    let _ = events(&game, ActorId(2));
    assert_eq!(
        recording.finish().receipts,
        BTreeSet::from([ActorId(1), ActorId(2)])
    );
}

#[test]
fn observing_a_host_event_suffix_before_final_sealing_preserves_participant_receipts() {
    let mut game = fixture();
    game.host_region_continuation = true;
    game.begin_event_batch().unwrap();
    game.apply_outcome(damage(ActorId(1), ActorId(2), 1))
        .unwrap();
    game.host_region_continuation = false;
    assert!(game.event_receipts.sealed < game.event_log.len());

    // A continuation may append events after the last participant seal.
    // Both host publication orders must preserve each actor's original evidence.
    let mut control = game.clone();
    control.seal_participant_events().unwrap();
    for candidate in [&mut control, &mut game] {
        let witness = candidate.event_observation_witness();
        for observer in [ActorId(1), ActorId(2), ActorId(3)] {
            capture(candidate, observer, &witness);
        }
        candidate.seal_event_observations().unwrap();
    }
    let reopened = restored(&game);
    for observer in [ActorId(1), ActorId(2), ActorId(3)] {
        let expected = events(&control, observer);
        assert_eq!(events(&game, observer), expected);
        assert_eq!(events(&reopened, observer), expected);
    }
    assert!(!events(&game, ActorId(1)).is_empty());
    assert!(!events(&game, ActorId(2)).is_empty());
}

#[test]
fn unchanged_unbound_origins_reuse_work_but_changed_senses_and_bindings_do_not() {
    let mut game = fixture();
    let origin = game.capture_event_origin(ActorId(1), ActorId(2));
    let before = crate::diagnostics::work_counts();
    let reused = game.reuse_event_origin(ActorId(1), ActorId(2), Some(&origin));
    let after = crate::diagnostics::work_counts();
    assert_eq!(after.scenes, before.scenes);
    assert_eq!(after.body_cells, before.body_cells);
    assert_eq!(after.actor_disclosures, before.actor_disclosures);
    assert_eq!(reused.source_target, Some(ActorReferenceKind::Creature));
    template(&mut game, ActorId(2), Some("event_invisible"));
    let refreshed = game.reuse_event_origin(ActorId(1), ActorId(2), Some(&reused));
    assert_eq!(refreshed.source_target, Some(ActorReferenceKind::Contact));
    assert_eq!(origin.source_target, Some(ActorReferenceKind::Creature));
    let mut bound = refreshed;
    bound.event = Some(EventKey::capture(&CombatEvent::Died {
        actor: ActorId(2),
        cause: crate::combat::DeathCause::Injury,
    }));
    let before = crate::diagnostics::work_counts();
    let unbound = game.reuse_event_origin(ActorId(1), ActorId(2), Some(&bound));
    assert!(unbound.event.is_none());
    assert!(crate::diagnostics::work_counts().actor_disclosures > before.actor_disclosures);
}

#[test]
fn active_recipient_retains_visible_or_unseen_feedback_from_a_frozen_source() {
    for invisible in [false, true] {
        let mut game = fixture();
        game.teleport(
            ActorId(1),
            Location {
                region: RegionId(2),
                position: Position { x: 4, y: 1, z: 0 },
            },
        )
        .unwrap();
        game.teleport(ActorId(2), at(0, 1)).unwrap();
        game.teleport(ActorId(3), at(0, 0)).unwrap();
        if invisible {
            template(&mut game, ActorId(1), Some("event_invisible"));
        }
        game.transition_regions(
            &crate::RegionTransition {
                active: [RegionId(1)].into(),
                loaded: [RegionId(1), RegionId(2)].into(),
            },
            &mut crate::MemoryRecords::default(),
        )
        .unwrap();
        assert!(game.actor_frozen(ActorId(1)));
        assert!(!game.actor_frozen(ActorId(2)));
        let origin = game.capture_event_origin(ActorId(1), ActorId(2));
        assert_eq!(origin.source_target, None);
        assert_eq!(
            origin.target_source,
            (!invisible).then_some(ActorReferenceKind::Creature)
        );
        game.apply(damage(ActorId(1), ActorId(2), 1)).unwrap();
        let received = events(&game, ActorId(2));
        if invisible {
            assert!(received.iter().any(|event| matches!(
                event,
                DisclosedCombatEvent::UnseenAbility {
                    caster: None,
                    target: ActorId(2),
                    ..
                }
            )));
        } else {
            assert!(received.iter().any(|event| matches!(
                event,
                DisclosedCombatEvent::Ability {
                    caster: Some(ActorId(1)),
                    caster_reference: Some(ActorReferenceKind::Creature),
                    ..
                }
            )));
        }
        assert!(events(&game, ActorId(1)).iter().any(|event| matches!(
            event,
            DisclosedCombatEvent::Ability {
                caster: Some(ActorId(1)),
                target: None,
                ..
            }
        )));
    }
}

#[test]
fn rider_refreshes_after_primary_reveal_without_upgrading_primary_or_contact_plan() {
    for contact in [false, true] {
        let mut game = fixture();
        let plan = game
            .ability_plan(
                ActorId(1),
                &AbilityId::new("basic_melee").unwrap(),
                ActorId(2),
            )
            .unwrap();
        let mut ability = plan.as_ability().unwrap().clone();
        ability.strikes.truncate(1);
        ability.strikes[0].check = None;
        ability.strikes[0].on_success = vec![crate::abilities::PlannedEffect::Heal {
            amount: crate::abilities::PlannedAmount::Fixed { amount: 1 },
        }];
        ability.strikes[0].on_failure.clear();
        ability.strikes[0].riders = vec![crate::abilities::FrozenRider {
            trigger: crate::rules::RiderTrigger::Success,
            condition: None,
            check: None,
            effects: vec![crate::abilities::PlannedEffect::Damage {
                damage: crate::damage::DamageSpec::new(
                    vec![crate::damage::DamageComponent::fixed(
                        crate::combat::DamageType::Impact,
                        None,
                        1_000_000,
                    )],
                    None,
                )
                .unwrap(),
            }],
            descriptors: vec![],
        }];
        if contact {
            ability.invocation = crate::abilities::AbilityInvocation::contact_target(ActorId(2));
        }
        template(&mut game, ActorId(2), Some("event_guised"));
        assert!(game.actors[&ActorId(2)].guise.appearance().is_some());
        game.resolve_strike(
            &ability,
            0,
            None,
            &mut crate::combat::PreparationProgress::Ability {
                next_strike: 1,
                successful_primaries: 0,
                attempted_riders: [0; 2],
                linked_hold: None,
            },
        )
        .unwrap();
        assert!(game.actors[&ActorId(2)].guise.appearance().is_none());
        let history = events(&game, ActorId(1));
        let references: Vec<_> = game.event_receipts.observers[&ActorId(1)]
            .entries
            .iter()
            .filter_map(|entry| match entry.key.kind {
                EventKind::Resolved => Some(entry.target),
                _ => None,
            })
            .collect();
        let expected = if contact {
            ActorReferenceKind::Contact
        } else {
            ActorReferenceKind::Creature
        };
        assert_eq!(references, vec![None, Some(expected)]);
        assert!(history.iter().any(|event| matches!(
            event,
            DisclosedCombatEvent::Ability {
                target: None,
                target_reference: None,
                ..
            }
        )));
        assert!(
            history.iter().any(|event| matches!(event,
            DisclosedCombatEvent::Died { actor: ActorId(2), reference, .. } if *reference == expected))
        );
    }
}

#[test]
fn target_detection_between_primary_and_rider_refreshes_only_the_rider_source() {
    let mut game = fixture();
    template(&mut game, ActorId(1), Some("event_invisible"));
    let plan = game
        .ability_plan(
            ActorId(1),
            &AbilityId::new("basic_melee").unwrap(),
            ActorId(2),
        )
        .unwrap();
    let mut ability = plan.as_ability().unwrap().clone();
    ability.strikes.truncate(1);
    ability.strikes[0].check = None;
    ability.strikes[0].on_success = vec![crate::abilities::PlannedEffect::ApplyCondition {
        id: crate::content_ids::ConditionId::new("event_detecting").unwrap(),
        duration: 100,
    }];
    ability.strikes[0].on_failure.clear();
    ability.strikes[0].riders = vec![crate::abilities::FrozenRider {
        trigger: crate::rules::RiderTrigger::Success,
        condition: None,
        check: None,
        effects: vec![crate::abilities::PlannedEffect::Heal {
            amount: crate::abilities::PlannedAmount::Fixed { amount: 1 },
        }],
        descriptors: vec![],
    }];
    game.resolve_strike(
        &ability,
        0,
        None,
        &mut crate::combat::PreparationProgress::Ability {
            next_strike: 1,
            successful_primaries: 0,
            attempted_riders: [0; 2],
            linked_hold: None,
        },
    )
    .unwrap();
    let references: Vec<_> = game.event_receipts.observers[&ActorId(2)]
        .entries
        .iter()
        .filter_map(|entry| (entry.key.kind == EventKind::Resolved).then_some(entry.source))
        .collect();
    assert_eq!(
        references,
        vec![
            Some(ActorReferenceKind::Contact),
            Some(ActorReferenceKind::Creature)
        ]
    );
    assert!(events(&game, ActorId(2)).iter().any(|event| matches!(
        event,
        DisclosedCombatEvent::UnseenAbility {
            caster: Some(ActorId(1)),
            ..
        }
    )));
}

#[test]
fn missing_receipts_never_reclassify_on_free_reads_or_later_commit() {
    let mut game = fixture();
    host_damage(&mut game, 1);
    let cold = game.clone();
    for _ in 0..3 {
        assert!(events(&game, ActorId(3)).is_empty());
    }
    assert_eq!(game, cold);
    let witness = game.event_observation_witness();
    assert!(!capture(&mut game, ActorId(3), &witness)
        .combat
        .unwrap()
        .events
        .is_empty());
    game.seal_event_observations().unwrap();
    let saved = events(&game, ActorId(3));
    template(&mut game, ActorId(1), Some("event_invisible"));
    assert_eq!(events(&game, ActorId(3)), saved);
    assert_eq!(events(&restored(&game), ActorId(3)), saved);
}

#[test]
fn same_generation_append_keeps_the_hidden_prefix_frozen() {
    let mut game = fixture();
    template(&mut game, ActorId(2), Some("event_invisible"));
    game.apply(damage(ActorId(1), ActorId(2), 1)).unwrap();
    let first = events(&game, ActorId(1));
    assert!(matches!(
        first[0],
        DisclosedCombatEvent::Ability {
            target_reference: Some(ActorReferenceKind::Contact),
            ..
        }
    ));
    let generation = game.event_receipts.generation;
    template(&mut game, ActorId(1), Some("event_detecting"));
    game.apply(damage(ActorId(1), ActorId(2), 1)).unwrap();
    let after = events(&game, ActorId(1));
    assert_eq!(game.event_receipts.generation, generation);
    assert_eq!(after[0], first[0]);
    assert!(matches!(
        after
            .iter()
            .find(|event| matches!(event, DisclosedCombatEvent::Effect { .. })),
        Some(DisclosedCombatEvent::Effect { .. })
    ));
    assert!(matches!(
        after.last().unwrap(),
        DisclosedCombatEvent::Ability {
            target_reference: Some(ActorReferenceKind::Creature),
            ..
        }
    ));
    assert_eq!(events(&restored(&game), ActorId(1)), after);
}

#[test]
fn anonymous_lethal_hit_and_death_stay_anonymous_beside_visible_corpse() {
    let mut game = fixture();
    template(&mut game, ActorId(2), Some("event_invisible"));
    game.apply(damage(ActorId(1), ActorId(2), 1_000_000))
        .unwrap();
    let view = game.observe(ActorId(1)).unwrap();
    let history = &view.combat.as_ref().unwrap().events;
    assert!(history.iter().any(|event| matches!(
        event,
        DisclosedCombatEvent::Ability {
            target: Some(ActorId(2)),
            target_reference: Some(ActorReferenceKind::Contact),
            ..
        }
    )));
    assert!(history.iter().any(|event| matches!(
        event,
        DisclosedCombatEvent::Died {
            actor: ActorId(2),
            reference: ActorReferenceKind::Contact,
            ..
        }
    )));
    assert!(view.ground_items.iter().any(|item| {
        item.corpse
            .as_ref()
            .is_some_and(|corpse| corpse.actor == ActorId(2))
    }));
    assert_eq!(events(&restored(&game), ActorId(1)), *history);
}

#[test]
fn public_act_and_apply_seal_before_snapshot_and_keep_queries_pure() {
    let mut game = fixture();
    game.act(ActorId(1), crate::Action::Wait).unwrap();
    game.apply(damage(ActorId(2), ActorId(1), 1)).unwrap();
    let before = game.clone();
    let rng = game.draws.clone();
    let tick = game.tick();
    let expected = events(&game, ActorId(1));
    for _ in 0..3 {
        assert_eq!(events(&game, ActorId(1)), expected);
    }
    assert_eq!(game, before);
    assert_eq!((game.draws.clone(), game.tick()), (rng, tick));
    assert_eq!(events(&restored(&game), ActorId(1)), expected);
    assert!(game.event_origins.entries.is_empty());
}

#[test]
fn host_event_identity_requires_the_disclosed_reference_cell() {
    for anchor_lit in [false, true] {
        let mut game = fixture();
        game.teleport(ActorId(2), at(4, 1)).unwrap();
        game.teleport(ActorId(3), at(4, 2)).unwrap();
        game.set_body(
            ActorId(1),
            crate::BodySpec {
                cells: vec![[0, 0, 0], [1, 0, 0], [2, 0, 0]],
                eye: [0, 0, 0],
                mass: 100,
            },
        )
        .unwrap();
        game.set_cell_light(at(1, 1), anchor_lit).unwrap();
        host_damage(&mut game, 1);
        let witness = game.event_observation_witness();
        let (mut view, scene, proof) = game.observe_event_scene(ActorId(3)).unwrap();
        assert!(view.visible_actors.iter().any(|actor| {
            actor.id == ActorId(1) && actor.disclosure == ActorDisclosure::Creature
        }));
        assert_eq!(
            scene.iter().any(|cell| cell.location == at(1, 1)),
            anchor_lit
        );
        let before = crate::diagnostics::work_counts();
        game.record_event_observation(&witness, &proof, &mut view)
            .unwrap();
        assert_eq!(crate::diagnostics::work_counts().scenes, before.scenes);
        let third_party = view.combat.unwrap().events;
        if anchor_lit {
            assert!(third_party.iter().any(|event| matches!(
                event,
                DisclosedCombatEvent::Ability {
                    caster: Some(ActorId(1)),
                    target: Some(ActorId(2)),
                    ..
                }
            )));
        } else {
            assert!(
                matches!(third_party.as_slice(), [DisclosedCombatEvent::Effect {
                caster: None, caster_reference: None, ability: None,
                cue: crate::combat::EffectCue::Neutral, delivery: crate::combat::EffectDelivery::Target,
                appearance: crate::combat::EffectAppearance::Flash, object: None, segments, ..
            }] if *segments == vec![vec![Position { x: 0, y: -1, z: 0 }]]),
                "only the visible target flash is licensed: {third_party:?}"
            );
            assert!(events(&game, ActorId(2)).iter().any(|event| matches!(
                event,
                DisclosedCombatEvent::UnseenAbility {
                    caster: None,
                    target: ActorId(2),
                    ..
                }
            )));
        }
        game.seal_event_observations().unwrap();
        let reopened = restored(&game);
        for observer in [ActorId(2), ActorId(3)] {
            assert_eq!(events(&reopened, observer), events(&game, observer));
        }
    }
}

#[test]
fn natural_strike_prose_for_a_third_pc_requires_both_event_time_references() {
    use crate::combat::StrikeProse;
    let source = ActorId(1);
    let target = ActorId(2);
    let witness_actor = ActorId(3);
    let ability = AbilityId::new("rending_pair").unwrap();
    let mut witnessed = Vec::new();

    for anchor_lit in [false, true] {
        for miss in [false, true] {
            let mut game = fixture();
            assert!(game
                .content
                .rules
                .ability(&ability)
                .unwrap()
                .is_unstyled_hostile_natural_melee());
            game.teleport(target, at(4, 1)).unwrap();
            game.teleport(witness_actor, at(4, 2)).unwrap();
            game.set_body(
                source,
                crate::BodySpec {
                    cells: vec![[0, 0, 0], [1, 0, 0], [2, 0, 0]],
                    eye: [0, 0, 0],
                    mass: 100,
                },
            )
            .unwrap();
            game.set_cell_light(at(1, 1), anchor_lit).unwrap();

            let mut outcome = damage(source, target, 1);
            outcome.ability = Some(ability.clone());
            if miss {
                outcome.result = OutcomeStatus::Miss;
                outcome.check = Some(crate::abilities::ResolvedCheck {
                    actor: crate::rules::CheckActor::User,
                    success: false,
                    opposed: false,
                });
                outcome.participation = AttemptedParticipation {
                    check: crate::abilities::CheckParticipation::TargetInvolved,
                    payload: crate::abilities::PayloadParticipation::Empty,
                };
                outcome.effects.clear();
            }
            let expected_outcome = outcome.result;
            game.host_region_continuation = true;
            game.begin_event_batch().unwrap();
            game.apply_outcome(outcome).unwrap();
            game.seal_participant_events().unwrap();
            game.host_region_continuation = false;

            let witness = game.event_observation_witness();
            let (mut view, scene, proof) = game.observe_event_scene(witness_actor).unwrap();
            assert!(view.visible_actors.iter().any(|actor| {
                actor.id == source && actor.disclosure == ActorDisclosure::Creature
            }));
            assert_eq!(
                scene.iter().any(|cell| cell.location == at(1, 1)),
                anchor_lit
            );
            game.record_event_observation(&witness, &proof, &mut view)
                .unwrap();
            let third_party = view.combat.unwrap().events;
            assert!(!third_party.iter().any(|event| matches!(
                event,
                DisclosedCombatEvent::Condition { .. }
                    | DisclosedCombatEvent::UnseenAbility { .. }
                    | DisclosedCombatEvent::AnonymousAbility { .. }
            )));
            let allowed: Vec<_> = third_party
                .iter()
                .filter_map(|event| match event {
                    DisclosedCombatEvent::Ability {
                        caster,
                        target: affected,
                        id,
                        outcome,
                        prose,
                        ..
                    } if *id == ability => Some((*caster, *affected, *outcome, *prose)),
                    _ => None,
                })
                .collect();
            if anchor_lit {
                let [(caster, affected, outcome, prose)] = allowed.as_slice() else {
                    panic!("licensed nonparticipant must receive one primary: {third_party:?}");
                };
                assert_eq!(
                    (*caster, *affected, *outcome),
                    (Some(source), Some(target), expected_outcome)
                );
                witnessed.push(*prose);
            } else {
                assert!(
                    allowed.is_empty(),
                    "a visible body cell must not license its hidden reference"
                );
            }

            game.seal_event_observations().unwrap();
            let reopened = restored(&game);
            assert_eq!(
                events(&reopened, witness_actor),
                events(&game, witness_actor)
            );
        }
    }
    assert_eq!(witnessed, [Some(StrikeProse::NaturalAttack); 2]);
}

#[test]
fn event_observer_proof_binds_owner_generation_and_visibility() {
    let mut game = fixture();
    host_damage(&mut game, 1);
    let witness = game.event_observation_witness();
    let (view, _, proof) = game.observe_event_scene(ActorId(3)).unwrap();
    let mut wrong_owner = view.clone();
    wrong_owner.actor = ActorId(1);
    assert!(game
        .record_event_observation(&witness, &proof, &mut wrong_owner)
        .is_err());
    let before = game.clone();
    template(&mut game, ActorId(3), Some("event_detecting"));
    assert!(game
        .record_event_observation(&witness, &proof, &mut view.clone())
        .is_err());
    assert_eq!(game.event_receipts, before.event_receipts);
}

#[test]
fn observer_capture_rollback_and_unchanged_reads_preserve_shared_receipts() {
    let mut game = fixture();
    host_damage(&mut game, 1);
    let committed = game.clone();
    let rows = game.event_receipts.observers.clone();
    assert!(game.event_receipts.observers.shares_storage(&rows));
    let mut candidate = game.clone();
    let witness = candidate.event_observation_witness();
    capture(&mut candidate, ActorId(3), &witness);
    assert!(!candidate.event_receipts.observers.shares_storage(&rows));
    assert!(game.event_receipts.observers.shares_storage(&rows));
    drop(candidate); // A rejected host/storage candidate has no publication.
    assert_eq!(game, committed);
    let _ = game.observe(ActorId(3)).unwrap();
    assert!(game.event_receipts.observers.shares_storage(&rows));
}

#[test]
fn known_ability_and_death_only_batches_capture_without_extra_scenes() {
    let mut game = fixture();
    host_damage(&mut game, 1);
    let witness = game.event_observation_witness();
    let (mut view, _, proof) = game.observe_event_scene(ActorId(3)).unwrap();
    let counts = crate::diagnostics::work_counts();
    game.record_event_observation(&witness, &proof, &mut view)
        .unwrap();
    assert_eq!(
        crate::diagnostics::work_counts().ordinary_scenes,
        counts.ordinary_scenes
    );
    assert!(!view.combat.unwrap().events.is_empty());
    game.seal_event_observations().unwrap();
    game.host_region_continuation = true;
    game.begin_event_batch().unwrap();
    let origin = game.capture_event_origin(ActorId(1), ActorId(2));
    game.push_event(
        CombatEvent::Died {
            actor: ActorId(2),
            cause: crate::combat::DeathCause::Injury,
        },
        Some(origin),
    )
    .unwrap();
    game.seal_participant_events().unwrap();
    game.host_region_continuation = false;
    assert!(game.observation_knowledge_candidates().unwrap().is_empty());
    let witness = game.event_observation_witness();
    let (mut view, _, proof) = game.observe_event_scene(ActorId(3)).unwrap();
    let counts = crate::diagnostics::work_counts();
    game.record_event_observation(&witness, &proof, &mut view)
        .unwrap();
    assert_eq!(
        crate::diagnostics::work_counts().ordinary_scenes,
        counts.ordinary_scenes
    );
    assert!(matches!(
        view.combat.unwrap().events.as_slice(),
        [DisclosedCombatEvent::Died { .. }]
    ));
}

#[test]
fn restored_receipts_reject_stale_generation_kind_owner_and_watermark() {
    let mut game = fixture();
    game.apply(damage(ActorId(1), ActorId(2), 1)).unwrap();
    let baseline = serde_json::to_value(&game.event_receipts).unwrap();
    let mut alternative_kind = baseline.clone();
    alternative_kind["observers"]["1"]["entries"][0]["key"]["kind"] =
        serde_json::json!({"resolved": null});
    assert!(
        serde_json::from_value::<EventReceipts>(alternative_kind).is_err(),
        "event kind must use its canonical string operand, never an externally tagged object"
    );
    for field in [
        "generation",
        "through",
        "kind",
        "actor",
        "participant",
        "source",
    ] {
        let mut value = baseline.clone();
        let row = &mut value["observers"]["1"];
        match field {
            "generation" => row["generation"] = serde_json::json!(99),
            "through" => row["through"] = serde_json::json!(99),
            "kind" => row["entries"][0]["key"]["kind"] = serde_json::json!("died"),
            "actor" => row["entries"][0]["key"]["actor"] = serde_json::json!(3),
            "participant" => row["entries"][0]["participant"] = serde_json::json!(false),
            "source" => row["entries"][0]["source"] = serde_json::json!("contact"),
            _ => unreachable!(),
        }
        let mut corrupt = game.clone();
        corrupt.event_receipts = serde_json::from_value(value).unwrap();
        assert!(!corrupt.event_receipts_valid(), "{field}");
        let mut shared = crate::checkpoint::SharedState::default();
        assert!(Game::restore_checkpoint(
            corrupt.checkpoint(&mut shared),
            &shared,
            corrupt.content().clone()
        )
        .is_err());
    }
}

#[test]
fn short_or_missing_receipt_does_not_fall_back_to_current_visibility() {
    let mut game = fixture();
    game.apply(damage(ActorId(1), ActorId(2), 1)).unwrap();
    assert_eq!(
        game.actor_disclosure(ActorId(1), ActorId(2)).unwrap(),
        ActorDisclosure::Creature
    );
    game.event_receipts
        .observers
        .get_mut(&ActorId(1))
        .unwrap()
        .through = 0;
    assert!(events(&game, ActorId(1)).is_empty());
    game.event_receipts.observers.remove(&ActorId(1));
    assert!(events(&game, ActorId(1)).is_empty());
}

#[test]
fn changed_visibility_omits_third_party_death_but_keeps_causal_participant() {
    let mut game = fixture();
    host_damage(&mut game, 1_000_000);
    let witness = game.event_observation_witness();
    let third = capture(&mut game, ActorId(3), &witness);
    let third_events = third.combat.unwrap().events;
    assert!(
        matches!(
            third_events.as_slice(),
            [DisclosedCombatEvent::Effect { .. }]
        ),
        "the pre-resolution visible flash may survive, but not the now-undisclosed death or result"
    );
    assert!(events(&game, ActorId(1)).iter().any(|event| matches!(
        event,
        DisclosedCombatEvent::Died {
            actor: ActorId(2),
            ..
        }
    )));
    game.seal_event_observations().unwrap();
    assert_eq!(events(&restored(&game), ActorId(3)), third_events);
}

#[test]
fn frozen_prefix_cannot_be_removed_and_failed_receipt_capacity_is_atomic() {
    let mut game = fixture();
    game.apply(damage(ActorId(1), ActorId(2), 1)).unwrap();
    let before = game.clone();
    assert!(game.take_event_suffix(0).is_err());
    assert_eq!(game, before);
    game.event_receipts.bindings = crate::limits::EVENT_RECEIPTS;
    let full = game.clone();
    assert!(game.apply(damage(ActorId(1), ActorId(2), 1)).is_err());
    assert_eq!(game, full);
}

#[test]
fn ordinary_actor_visibility_epoch_ignores_receipt_and_knowledge_writes() {
    let mut game = fixture();
    assert!(game.actors.contextual_recovery_owners().next().is_none());
    let before = game.actors.visibility_epoch();
    game.actors
        .get_mut(&ActorId(3))
        .unwrap()
        .knowledge
        .insert("item.test.fixture-fact".parse().unwrap());
    assert_eq!(game.actors.visibility_epoch(), before);
    template(&mut game, ActorId(3), Some("event_detecting"));
    assert_ne!(game.actors.visibility_epoch(), before);
    host_damage(&mut game, 1);
    let witness = game.event_observation_witness();
    let before = game.actors.visibility_epoch();
    capture(&mut game, ActorId(3), &witness);
    assert_eq!(game.actors.visibility_epoch(), before);
}

#[test]
fn cold_and_warm_free_queries_produce_identical_host_receipts() {
    let base = fixture();
    let mut cold = base.clone();
    let mut warm = base;
    for id in [ActorId(1), ActorId(2), ActorId(3)] {
        warm.observe(id).unwrap();
    }
    for game in [&mut cold, &mut warm] {
        host_damage(game, 1);
        let witness = game.event_observation_witness();
        for id in [ActorId(1), ActorId(2), ActorId(3)] {
            capture(game, id, &witness);
        }
        game.seal_event_observations().unwrap();
    }
    assert_eq!(cold.event_receipts, warm.event_receipts);
    assert_eq!(cold, warm);
}

#[test]
fn own_condition_interruption_and_escape_feedback_need_no_counterpart_identity() {
    let mut game = fixture();
    template(&mut game, ActorId(2), Some("event_invisible"));
    game.apply_effects(
        ActorId(1),
        &[crate::rules::Effect::ApplyCondition {
            condition: crate::content_ids::ConditionId::new("readied").unwrap(),
            duration: 100,
        }],
    )
    .unwrap();
    assert!(events(&game, ActorId(1))
        .iter()
        .any(|event| matches!(event, DisclosedCombatEvent::Condition { .. })));
    game.push_event(
        CombatEvent::Interrupted {
            actor: ActorId(1),
            intention: None,
        },
        None,
    )
    .unwrap();
    game.push_event(
        CombatEvent::EscapeResolved {
            actor: ActorId(1),
            hold: crate::linked_hold::HoldId(1),
            success: true,
            intention: None,
        },
        None,
    )
    .unwrap();
    game.seal_participant_events().unwrap();
    let history = events(&game, ActorId(1));
    assert!(history.iter().any(|event| matches!(
        event,
        DisclosedCombatEvent::Interrupted { actor: ActorId(1) }
    )));
    assert!(history.iter().any(|event| matches!(
        event,
        DisclosedCombatEvent::EscapeResolved { success: true, .. }
    )));
    assert!(events(&game, ActorId(3)).is_empty());
}

#[test]
fn participant_suffix_cost_does_not_rescan_or_copy_a_unique_retained_prefix() {
    let mut game = fixture();
    // Internal suffix publication avoids the deliberate public transaction COW.
    // The completed prefix is immutable while the same generation grows.
    for _ in 0..32 {
        game.push_event(
            CombatEvent::Interrupted {
                actor: ActorId(1),
                intention: None,
            },
            None,
        )
        .unwrap();
        game.seal_participant_events().unwrap();
    }
    let counts = crate::diagnostics::work_counts();
    game.push_event(
        CombatEvent::Interrupted {
            actor: ActorId(1),
            intention: None,
        },
        None,
    )
    .unwrap();
    game.seal_participant_events().unwrap();
    let after = crate::diagnostics::work_counts();
    assert_eq!(
        after.event_receipt_cow_bindings,
        counts.event_receipt_cow_bindings
    );
    assert!(
        after.event_receipt_binding_inspections - counts.event_receipt_binding_inspections < 16
    );
    assert_eq!(game.event_receipts.observers[&ActorId(1)].entries.len(), 33);
}

/// Publish through the real primary/rider/seal/provocation path while keeping
/// both participants alive. A real check (hit or miss) witnesses participation;
/// no damage or secondary rider can obscure the source-domain boundary.
fn provoke_with_zero_damage_primary(game: &mut Game) {
    let plan = game
        .ability_plan(
            ActorId(1),
            &AbilityId::new("event_flash").unwrap(),
            ActorId(2),
        )
        .unwrap();
    let mut ability = plan.as_ability().unwrap().clone();
    ability.strikes.truncate(1);
    assert!(ability.strikes[0].check.is_some());
    ability.strikes[0].on_success.clear();
    ability.strikes[0].on_failure.clear();
    ability.strikes[0].riders.clear();
    game.resolve_strike(
        &ability,
        0,
        None,
        &mut crate::combat::PreparationProgress::Ability {
            next_strike: 1,
            successful_primaries: 0,
            attempted_riders: [0; 2],
            linked_hold: None,
        },
    )
    .unwrap();
}

#[test]
fn same_batch_reused_strike_ordinal_provokes_only_its_own_reference_domain() {
    use crate::perception::ActorReferenceKind::{Contact, Creature};
    // Both transitions need independent event identity. Same-domain cases are
    // positive controls, including two anonymous events with no public ordinal.
    for (first, second) in [
        (Contact, Creature),
        (Creature, Contact),
        (Contact, Contact),
        (Creature, Creature),
    ] {
        let mut game = fixture();
        let conceal = |game: &mut Game, reference| {
            template(
                game,
                ActorId(1),
                (reference == Contact).then_some("event_invisible"),
            );
        };
        conceal(&mut game, first);
        provoke_with_zero_damage_primary(&mut game);
        assert_eq!(
            game.actors[&ActorId(2)]
                .behavior
                .engagement
                .unwrap()
                .reference,
            first
        );
        let generation = game.event_receipts.generation;
        let prefix = game.event_log.clone();
        conceal(&mut game, second);
        // A subsequent receipt must independently license a new engagement; an
        // old Contact may neither suppress a Creature nor license the reverse.
        game.actors
            .get_mut(&ActorId(2))
            .unwrap()
            .behavior
            .engagement = None;
        provoke_with_zero_damage_primary(&mut game);
        assert_eq!(game.event_receipts.generation, generation);
        assert_eq!(&game.event_log[..prefix.len()], prefix.as_slice());
        let suffix = &game.event_log[prefix.len()..];
        assert_eq!(
            suffix
                .iter()
                .filter(|event| matches!(event, CombatEvent::Resolved { .. }))
                .count(),
            1
        );
        assert_eq!(
            suffix
                .iter()
                .filter(|event| matches!(event, CombatEvent::Effect { .. }))
                .count(),
            1
        );
        assert_eq!(
            game.actors[&ActorId(2)]
                .behavior
                .engagement
                .map(|entry| entry.reference),
            Some(second),
            "{first:?} -> {second:?} must use the current published event, not a matching earlier strike"
        );
        assert_eq!(
            game.event_log
                .iter()
                .filter(|event| matches!(
                    event,
                    CombatEvent::Resolved {
                        strike: Some(0),
                        ..
                    }
                ))
                .count(),
            2,
            "separate primary publications intentionally reuse ordinal zero"
        );
    }
}

fn host_source_activity(game: &mut Game, ceiling: SourceAbilityDisclosure) {
    game.host_region_continuation = true;
    game.begin_event_batch().unwrap();
    let origin = game
        .capture_event_origin(ActorId(1), ActorId(2))
        .with_ability_disclosure(ceiling);
    game.apply_resolved_with_disclosure(
        damage(ActorId(1), ActorId(2), 1),
        crate::lifecycle::ResolutionPublication::Primary { strike: 0 },
        &mut crate::lifecycle::DamageActivityGuard::default(),
        origin,
    )
    .unwrap();
    game.seal_participant_events().unwrap();
    game.host_region_continuation = false;
}

#[test]
fn source_disclosure_raw_records_require_exact_current_named_fields() {
    use serde_json::json;
    for (ceiling, spelling) in [
        (SourceAbilityDisclosure::Public, "public"),
        (SourceAbilityDisclosure::InitiatorOnly, "initiator_only"),
        (SourceAbilityDisclosure::Concealed, "concealed"),
    ] {
        let event = CombatEvent::Resolved {
            outcome: damage(ActorId(1), ActorId(2), 1),
            strike: Some(0),
            source_disclosure: ceiling,
            contact_cue: None,
            unavailable_reason: None,
        };
        let value = serde_json::to_value(&event).unwrap();
        assert_eq!(value["Resolved"].as_object().unwrap().len(), 3);
        assert_eq!(value["Resolved"]["source_disclosure"], spelling);
        assert_eq!(
            serde_json::from_value::<CombatEvent>(value.clone()).unwrap(),
            event
        );
        for field in ["outcome", "strike", "source_disclosure"] {
            let mut missing = value.clone();
            missing["Resolved"].as_object_mut().unwrap().remove(field);
            assert!(
                serde_json::from_value::<CombatEvent>(missing).is_err(),
                "{field}"
            );
        }
        for malformed in [
            json!(null),
            json!({(spelling):null}),
            json!([spelling]),
            json!("known"),
            json!(true),
            json!(1),
        ] {
            let mut invalid = value.clone();
            invalid["Resolved"]["source_disclosure"] = malformed;
            assert!(serde_json::from_value::<CombatEvent>(invalid).is_err());
        }
        let mut positional = value.clone();
        positional["Resolved"] = json!([
            value["Resolved"]["outcome"],
            value["Resolved"]["strike"],
            spelling
        ]);
        assert!(serde_json::from_value::<CombatEvent>(positional).is_err());
        let mut extra = value.clone();
        extra["Resolved"]["item"] = json!(1);
        assert!(serde_json::from_value::<CombatEvent>(extra).is_err());
        let text = serde_json::to_string(&value).unwrap();
        let old = format!("\"source_disclosure\":\"{spelling}\"");
        let duplicate = text.replacen(&old, &format!("{old},{old}"), 1);
        assert_ne!(duplicate, text);
        assert!(serde_json::from_str::<CombatEvent>(&duplicate).is_err());
        if ceiling != SourceAbilityDisclosure::Public {
            let mut no_ability = value;
            no_ability["Resolved"]["outcome"]["ability"] = json!(null);
            assert!(serde_json::from_value::<CombatEvent>(no_ability).is_err());
        }
    }
}

#[test]
fn source_disclosure_ceiling_names_only_licensed_historical_observers() {
    for ceiling in [
        SourceAbilityDisclosure::Public,
        SourceAbilityDisclosure::InitiatorOnly,
        SourceAbilityDisclosure::Concealed,
    ] {
        let mut game = fixture();
        host_source_activity(&mut game, ceiling);
        let witness = game.event_observation_witness();
        capture(&mut game, ActorId(2), &witness);
        capture(&mut game, ActorId(3), &witness);
        game.seal_event_observations().unwrap();
        for observer in [ActorId(1), ActorId(2), ActorId(3)] {
            let all = events(&game, observer);
            let spatial: Vec<_> = all
                .iter()
                .filter(|event| matches!(event, DisclosedCombatEvent::Effect { .. }))
                .collect();
            assert_eq!(
                spatial.len(),
                1,
                "visible geometry survives source-name restrictions"
            );
            assert!(
                matches!(spatial[0], DisclosedCombatEvent::Effect { ability, cue, .. }
                if ability.is_some() == ceiling.permits(observer, ActorId(1))
                && (ceiling.permits(observer, ActorId(1)) || *cue == crate::combat::EffectCue::Neutral))
            );
            let disclosed: Vec<_> = all
                .iter()
                .filter(|event| !matches!(event, DisclosedCombatEvent::Effect { .. }))
                .collect();
            assert_eq!(disclosed.len(), 1);
            if ceiling.permits(observer, ActorId(1)) {
                assert!(
                    matches!(&disclosed[0], DisclosedCombatEvent::Ability { id, .. }
                    if id.as_str() == "event_flash")
                );
            } else {
                assert!(matches!(
                    &disclosed[0],
                    DisclosedCombatEvent::AnonymousAbility {
                        caster: Some(ActorId(1)),
                        caster_reference: Some(ActorReferenceKind::Creature),
                        target: Some(ActorId(2)),
                        target_reference: Some(ActorReferenceKind::Creature),
                        outcome: OutcomeStatus::Applied,
                        ..
                    }
                ));
            }
            assert_eq!(events(&restored(&game), observer), all);
        }
    }
}

#[test]
fn restricted_unseen_source_keeps_neutral_personal_feedback_without_hidden_caster_hit() {
    let mut hidden_source = fixture();
    template(&mut hidden_source, ActorId(1), Some("event_invisible"));
    host_source_activity(&mut hidden_source, SourceAbilityDisclosure::Concealed);
    let received = events(&hidden_source, ActorId(2));
    assert!(
        matches!(received.as_slice(), [DisclosedCombatEvent::AnonymousAbility {
        caster_reference, target: Some(ActorId(2)),
        target_reference: Some(ActorReferenceKind::Creature), outcome: OutcomeStatus::Applied, ..
    }] if *caster_reference != Some(ActorReferenceKind::Creature))
    );
    assert!(!received
        .iter()
        .any(|event| matches!(event, DisclosedCombatEvent::UnseenAbility { .. })));
    for ceiling in [
        SourceAbilityDisclosure::InitiatorOnly,
        SourceAbilityDisclosure::Concealed,
    ] {
        let mut hidden_target = fixture();
        template(&mut hidden_target, ActorId(2), Some("event_invisible"));
        host_source_activity(&mut hidden_target, ceiling);
        assert!(events(&hidden_target, ActorId(1)).is_empty());
        assert!(matches!(
            events(&hidden_target, ActorId(2)).as_slice(),
            [DisclosedCombatEvent::AnonymousAbility {
                target: Some(ActorId(2)),
                ..
            }]
        ));
    }
}

#[test]
fn later_identification_reads_restore_and_rollback_never_upgrade_source_history() {
    let mut game = fixture();
    host_source_activity(&mut game, SourceAbilityDisclosure::Concealed);
    let witness = game.event_observation_witness();
    capture(&mut game, ActorId(3), &witness);
    game.seal_event_observations().unwrap();
    let before = [ActorId(1), ActorId(2), ActorId(3)].map(|actor| events(&game, actor));
    for actor in [ActorId(1), ActorId(2), ActorId(3)] {
        game.learn_identity(
            actor,
            &"item.test.fixture-later-identified-source".parse().unwrap(),
        )
        .unwrap();
        let knowledge = game.actors[&actor].recognized_abilities.clone();
        let view = game.observe(actor).unwrap();
        game.record_observation_knowledge(&view).unwrap();
        assert_eq!(game.actors[&actor].recognized_abilities, knowledge);
    }
    for candidate in [&game, &restored(&game)] {
        for (index, actor) in [ActorId(1), ActorId(2), ActorId(3)].into_iter().enumerate() {
            assert_eq!(events(candidate, actor), before[index]);
        }
    }
    let committed = game.clone();
    let result = game.with_recovery_transition(true, |candidate| {
        let origin = candidate
            .capture_event_origin(ActorId(1), ActorId(2))
            .with_ability_disclosure(SourceAbilityDisclosure::InitiatorOnly);
        candidate.apply_resolved_with_disclosure(
            damage(ActorId(1), ActorId(2), 1),
            crate::lifecycle::ResolutionPublication::Primary { strike: 0 },
            &mut crate::lifecycle::DamageActivityGuard::default(),
            origin,
        )?;
        candidate.seal_participant_events()?;
        let after = events(candidate, ActorId(1));
        assert_eq!(after.len(), before[0].len() + 2);
        assert!(matches!(
            &after[before[0].len()],
            DisclosedCombatEvent::Effect { .. }
        ));
        assert!(matches!(
            after.last(),
            Some(DisclosedCombatEvent::Ability { .. })
        ));
        Err::<(), _>(GameError::IdentityExhausted)
    });
    assert_eq!(result, Err(GameError::IdentityExhausted));
    assert_eq!(game, committed);
}

#[test]
fn source_receipts_reject_missing_ids_substitution_and_ceiling_or_recipient_forgery() {
    use serde_json::json;
    for ceiling in [
        SourceAbilityDisclosure::Public,
        SourceAbilityDisclosure::InitiatorOnly,
        SourceAbilityDisclosure::Concealed,
    ] {
        let mut game = fixture();
        host_source_activity(&mut game, ceiling);
        let witness = game.event_observation_witness();
        capture(&mut game, ActorId(3), &witness);
        game.seal_event_observations().unwrap();
        let good = serde_json::to_value(&game.event_receipts).unwrap();
        for owner in ["1", "2", "3"] {
            let entry_index = good["observers"][owner]["entries"]
                .as_array()
                .unwrap()
                .iter()
                .position(|entry| entry["key"]["kind"] == "resolved")
                .unwrap();
            let entry = &good["observers"][owner]["entries"][entry_index];
            assert!(entry.get("disclosed_ability").is_some());
            assert_eq!(
                entry["key"]["source_disclosure"],
                serde_json::to_value(ceiling).unwrap()
            );
            let receipt_fields = [
                "index",
                "key",
                "source",
                "target",
                "participant",
                "disclosed_ability",
                "spatial",
            ];
            let key_fields = [
                "kind",
                "actor",
                "target",
                "participated",
                "source_disclosure",
                "effect",
            ];
            assert_eq!(entry.as_object().unwrap().len(), receipt_fields.len());
            assert_eq!(entry["key"].as_object().unwrap().len(), key_fields.len());
            for field in receipt_fields {
                let mut missing = good.clone();
                missing["observers"][owner]["entries"][entry_index]
                    .as_object_mut()
                    .unwrap()
                    .remove(field);
                assert!(
                    serde_json::from_value::<EventReceipts>(missing).is_err(),
                    "receipt {field}"
                );
            }
            for field in key_fields {
                let mut missing = good.clone();
                missing["observers"][owner]["entries"][entry_index]["key"]
                    .as_object_mut()
                    .unwrap()
                    .remove(field);
                assert!(
                    serde_json::from_value::<EventReceipts>(missing).is_err(),
                    "key {field}"
                );
            }
            for invalid in [
                json!(null),
                json!("publci"),
                json!({"public":null}),
                json!(["public"]),
                json!(7),
            ] {
                let mut malformed = good.clone();
                malformed["observers"][owner]["entries"][entry_index]["key"]["source_disclosure"] =
                    invalid;
                assert!(serde_json::from_value::<EventReceipts>(malformed).is_err());
            }
            for path in ["", "/key"] {
                let mut malformed = good.clone();
                let fields = entry.pointer(path).unwrap().as_object().unwrap();
                *malformed["observers"][owner]["entries"][entry_index]
                    .pointer_mut(path)
                    .unwrap() = json!(fields.values().collect::<Vec<_>>());
                assert!(serde_json::from_value::<EventReceipts>(malformed).is_err());
                let mut surplus = good.clone();
                surplus["observers"][owner]["entries"][entry_index]
                    .pointer_mut(path)
                    .unwrap()["extra"] = json!(true);
                assert!(serde_json::from_value::<EventReceipts>(surplus).is_err());
            }
            let text = serde_json::to_string(entry).unwrap();
            let field = format!("\"disclosed_ability\":{}", entry["disclosed_ability"]);
            let duplicate = text.replacen(&field, &format!("{field},{field}"), 1);
            assert_ne!(duplicate, text);
            assert!(serde_json::from_str::<EventReceipt>(&duplicate).is_err());
            for replacement in [
                json!("spark_lance_fire"),
                if entry["disclosed_ability"].is_null() {
                    json!("event_flash")
                } else {
                    json!(null)
                },
            ] {
                let mut invalid = good.clone();
                invalid["observers"][owner]["entries"][entry_index]["disclosed_ability"] =
                    replacement;
                let mut corrupt = game.clone();
                corrupt.event_receipts = serde_json::from_value(invalid).unwrap();
                assert!(!corrupt.event_receipts_valid());
                let mut shared = crate::checkpoint::SharedState::default();
                assert!(Game::restore_checkpoint(
                    corrupt.checkpoint(&mut shared),
                    &shared,
                    corrupt.content().clone()
                )
                .is_err());
            }
        }
        if ceiling != SourceAbilityDisclosure::Public {
            let entry_index = good["observers"]["2"]["entries"]
                .as_array()
                .unwrap()
                .iter()
                .position(|entry| entry["key"]["kind"] == "resolved")
                .unwrap();
            let mut forged = good;
            forged["observers"]["2"]["entries"][entry_index]["key"]["source_disclosure"] =
                json!("public");
            forged["observers"]["2"]["entries"][entry_index]["disclosed_ability"] =
                json!("event_flash");
            let mut corrupt = game.clone();
            corrupt.event_receipts = serde_json::from_value(forged).unwrap();
            assert!(
                !corrupt.event_receipts_valid(),
                "a forged receipt cannot relax raw event authority"
            );
        }
    }
}

#[test]
fn raw_source_ceiling_survives_originless_suffix_transfer_without_upgrade() {
    let mut game = fixture();
    game.begin_event_batch().unwrap();
    let origin = game
        .capture_event_origin(ActorId(1), ActorId(2))
        .with_ability_disclosure(SourceAbilityDisclosure::Concealed);
    game.push_event(
        CombatEvent::Resolved {
            outcome: damage(ActorId(1), ActorId(2), 1),
            strike: Some(0),
            source_disclosure: SourceAbilityDisclosure::Public,
            contact_cue: None,
            unavailable_reason: None,
        },
        Some(origin),
    )
    .unwrap();
    let (events, _) = game.take_event_suffix(0).unwrap();
    assert!(matches!(
        &events[0],
        CombatEvent::Resolved {
            source_disclosure: SourceAbilityDisclosure::Concealed,
            ..
        }
    ));
    game.append_event_suffix(events, vec![None]).unwrap();
    game.seal_event_observations().unwrap();
    assert!(matches!(
        &game.event_log[0],
        CombatEvent::Resolved {
            source_disclosure: SourceAbilityDisclosure::Concealed,
            ..
        }
    ));
    assert!(game.event_receipts.observers.values().all(|row| {
        row.entries
            .iter()
            .all(|entry| entry.disclosed_ability.is_none())
    }));
    assert!(game.event_receipts_valid());
    assert_eq!(restored(&game), game);
}

#[test]
fn typed_checkpoint_rejects_source_grant_substitution_and_initiator_to_spectator_transplant() {
    let mut game = fixture();
    host_source_activity(&mut game, SourceAbilityDisclosure::InitiatorOnly);
    let witness = game.event_observation_witness();
    capture(&mut game, ActorId(3), &witness);
    game.seal_event_observations().unwrap();
    let raw_index = game
        .event_log
        .iter()
        .position(|event| matches!(event, CombatEvent::Resolved { .. }))
        .unwrap();
    let receipt_index = |owner| {
        game.event_receipts.observers[&owner]
            .entries
            .iter()
            .position(|entry| entry.index == raw_index)
            .unwrap()
    };
    let source_receipt = receipt_index(ActorId(1));
    let spectator_receipt = receipt_index(ActorId(3));
    let grant = game.event_receipts.observers[&ActorId(1)].entries[source_receipt]
        .disclosed_ability
        .clone();
    assert!(grant.is_some());
    for mutation in [
        "different_grant",
        "different_raw_ability",
        "spectator_grant",
        "no_ability",
    ] {
        let mut corrupt = game.clone();
        match mutation {
            "different_grant" => {
                corrupt
                    .event_receipts
                    .observers
                    .get_mut(&ActorId(1))
                    .unwrap()
                    .entries[source_receipt]
                    .disclosed_ability = Some(AbilityId::new("spark_lance_fire").unwrap());
            }
            "different_raw_ability" => {
                let CombatEvent::Resolved { outcome, .. } = &mut corrupt.event_log[raw_index]
                else {
                    unreachable!()
                };
                outcome.ability = Some(AbilityId::new("spark_lance_fire").unwrap());
            }
            "spectator_grant" => {
                corrupt
                    .event_receipts
                    .observers
                    .get_mut(&ActorId(3))
                    .unwrap()
                    .entries[spectator_receipt]
                    .disclosed_ability = grant.clone();
            }
            _ => {
                let CombatEvent::Resolved { outcome, .. } = &mut corrupt.event_log[raw_index]
                else {
                    unreachable!()
                };
                outcome.ability = None;
                // Raw authority must be invalid even without any receipt to compare.
                corrupt.event_receipts.observers.clear();
                corrupt.event_receipts.bindings = 0;
            }
        }
        assert!(!corrupt.event_receipts_valid(), "{mutation}");
        let mut shared = crate::checkpoint::SharedState::default();
        assert!(
            Game::restore_checkpoint(
                corrupt.checkpoint(&mut shared),
                &shared,
                corrupt.content().clone()
            )
            .is_err(),
            "{mutation}"
        );
    }
}

#[test]
fn shared_event_geometry_preserves_exact_proof_fields_and_committed_receipts() {
    let mut game = fixture();
    host_damage(&mut game, 1);
    let observer = ActorId(3);
    let (shared_view, shared_scene, shared_proof) =
        game.observe_event_shared_scene(observer).unwrap();
    let (owned_view, owned_scene, owned_proof) = game.observe_event_scene(observer).unwrap();
    assert_eq!(shared_view, owned_view);
    assert_eq!(*shared_scene, owned_scene);
    assert!(
        !shared_proof.entries.is_empty(),
        "fixture must exercise real event authority"
    );
    assert_eq!(shared_proof.observer, owned_proof.observer);
    assert_eq!(shared_proof.witness, owned_proof.witness);
    assert_eq!(shared_proof.entries, owned_proof.entries);
    let witness = game.event_observation_witness();
    let mut shared_game = game.clone();
    let mut owned_game = game;
    let mut shared_view = shared_view;
    let mut owned_view = owned_view;
    shared_game
        .record_event_observation(&witness, &shared_proof, &mut shared_view)
        .unwrap();
    owned_game
        .record_event_observation(&witness, &owned_proof, &mut owned_view)
        .unwrap();
    assert_eq!(shared_view, owned_view);
    shared_game.seal_event_observations().unwrap();
    owned_game.seal_event_observations().unwrap();
    assert_eq!(shared_game.event_receipts, owned_game.event_receipts);
    assert_eq!(
        events(&restored(&shared_game), observer),
        events(&restored(&owned_game), observer)
    );
}

#[test]
fn commit_event_facts_match_rich_authority_without_materialization() {
    let mut game = fixture();
    host_damage(&mut game, 1);
    let observer = ActorId(3);
    let witness = game.event_observation_witness();
    let (mut rich, scene, proof) = game.observe_event_shared_scene(observer).unwrap();
    let original = game.clone();
    let before = crate::diagnostics::work_counts().observations;
    let before_vectors = crate::diagnostics::work_counts().actor_reference_vectors;
    let facts = game.capture_commit_event_facts(observer).unwrap();
    assert_eq!(
        crate::diagnostics::work_counts().actor_reference_vectors,
        before_vectors,
        "event authority must not allocate an intermediate reference row vector"
    );
    let materialized = crate::diagnostics::work_counts().observations - before;
    assert_eq!(
        game, original,
        "capturing authority must remain a pure read"
    );
    assert_eq!(facts.observer(), observer);
    assert_eq!(facts.tick(), game.tick());
    assert_eq!(facts.scene(), &scene);
    assert_eq!(facts.proof.observer, proof.observer);
    assert_eq!(facts.proof.witness, proof.witness);
    assert_eq!(facts.proof.entries, proof.entries);
    assert!(
        facts.proof.entries.iter().any(|entry| {
            entry.key.actor == ActorId(1)
                && entry.key.target == ActorId(2)
                && entry.source == Some(ActorReferenceKind::Creature)
                && entry.target == Some(ActorReferenceKind::Creature)
        }),
        "ordinary fixture must grant the known source and target identities"
    );
    let mut lightweight = game.clone();
    let mut oracle = game;
    lightweight
        .record_commit_event_facts(&witness, &facts)
        .unwrap();
    assert_ne!(
        lightweight.event_receipts, original.event_receipts,
        "the nonempty candidate must really extend the observer's historical authority"
    );
    assert!(
        events(&original, observer).is_empty(),
        "a rejected candidate cannot publish receipts"
    );
    oracle
        .record_event_observation(&witness, &proof, &mut rich)
        .unwrap();
    assert_eq!(lightweight.event_receipts, oracle.event_receipts);
    assert!(events(&lightweight, observer).iter().any(|event| matches!(
        event,
        DisclosedCombatEvent::Ability {
            caster: Some(ActorId(1)),
            target: Some(ActorId(2)),
            ..
        }
    )));
    lightweight.seal_event_observations().unwrap();
    oracle.seal_event_observations().unwrap();
    assert_eq!(
        events(&restored(&lightweight), observer),
        events(&restored(&oracle), observer)
    );
    assert_eq!(
        materialized, 0,
        "commit event authority must not materialize a rich Observation"
    );
}

#[test]
fn commit_event_facts_keep_hidden_identity_and_reject_stale_or_wrong_owner() {
    let mut hidden = fixture();
    template(&mut hidden, ActorId(1), Some("event_invisible"));
    host_damage(&mut hidden, 1);
    let observer = ActorId(3);
    let witness = hidden.event_observation_witness();
    let (mut rich, scene, proof) = hidden.observe_event_shared_scene(observer).unwrap();
    let facts = hidden.capture_commit_event_facts(observer).unwrap();
    assert_eq!(facts.scene(), &scene);
    assert_eq!(facts.proof.observer, proof.observer);
    assert_eq!(facts.proof.witness, proof.witness);
    assert_eq!(facts.proof.entries, proof.entries);
    assert!(
        matches!(facts.proof.entries.as_slice(), [entry]
        if entry.key.kind == EventKind::Effect
        && entry.source == Some(ActorReferenceKind::Contact)
        && entry.disclosed_ability.is_none()
        && entry.spatial.as_ref() == Some(&vec![vec![at(2, 1)]])),
        "only a visible target flash and tactile source reference are licensed"
    );
    let original = hidden.clone();
    let mut candidate = hidden.clone();
    candidate
        .record_commit_event_facts(&witness, &facts)
        .unwrap();
    hidden
        .record_event_observation(&witness, &proof, &mut rich)
        .unwrap();
    assert_eq!(candidate.event_receipts, hidden.event_receipts);
    assert!(matches!(
        events(&candidate, observer).as_slice(),
        [DisclosedCombatEvent::Effect {
            caster_reference: Some(ActorReferenceKind::Contact),
            ability: None,
            cue: crate::combat::EffectCue::Neutral,
            delivery: crate::combat::EffectDelivery::Target,
            ..
        }]
    ));
    let victim_sources: Vec<_> = candidate.event_receipts.observers[&ActorId(2)]
        .entries
        .iter()
        .filter(|entry| entry.key.kind == EventKind::Resolved)
        .map(|entry| entry.source)
        .collect();
    assert_eq!(
        victim_sources,
        vec![Some(ActorReferenceKind::Contact)],
        "the adjacent invisible source grants tactile Contact, not identified Creature authority"
    );
    assert!(events(&candidate, ActorId(2)).iter().any(|event| matches!(
        event,
        DisclosedCombatEvent::UnseenAbility {
            caster: Some(ActorId(1)),
            target: ActorId(2),
            ..
        }
    )));
    assert_ne!(
        candidate.event_receipts, original.event_receipts,
        "committing the visible flash must record its receipt without identifying the source"
    );
    let retained = original.event_receipts.observers.clone();
    drop(candidate);
    assert!(original.event_receipts.observers.shares_storage(&retained));
    assert!(events(&original, observer).is_empty());

    let mut game = fixture();
    host_damage(&mut game, 1);
    let witness = game.event_observation_witness();
    let facts = game.capture_commit_event_facts(observer).unwrap();
    let receipts = game.event_receipts.clone();
    let mut wrong_owner = facts.clone();
    wrong_owner.observer = ActorId(1);
    assert!(game
        .record_commit_event_facts(&witness, &wrong_owner)
        .is_err());
    assert_eq!(game.event_receipts, receipts);
    let mut elapsed = game.clone();
    elapsed.tick += 1;
    assert!(elapsed.record_commit_event_facts(&witness, &facts).is_err());
    assert_eq!(elapsed.event_receipts, receipts);
    template(&mut game, observer, Some("event_detecting"));
    let current_witness = game.event_observation_witness();
    assert!(game
        .record_commit_event_facts(&current_witness, &facts)
        .is_err());
    assert_eq!(game.event_receipts, receipts);
}

mod boundary_effects_contracts {
    use super::*;
    use crate::ObservationChange;

    fn rich(
        game: &Game,
        observer: ActorId,
    ) -> (
        crate::Observation,
        std::sync::Arc<Vec<tor_world::SightCell>>,
        Vec<crate::detection::DetectionView>,
    ) {
        let (observation, scene) = game.observe_shared_scene(observer).unwrap();
        let charts = [
            crate::chart::Kind::Monsters,
            crate::chart::Kind::Food,
            crate::chart::Kind::Magic,
            crate::chart::Kind::Mapping,
        ]
        .into_iter()
        .map(|kind| game.detection_chart(observer, kind).unwrap())
        .collect();
        (observation, scene, charts)
    }
    fn with_remote() -> (Game, ActorId) {
        let mut game = fixture();
        game.world
            .add_region(tor_world::Region {
                id: RegionId(3),
                name: "isolated".into(),
                bounds: tor_world::Extent::new(6, 3, 1).unwrap(),
            })
            .unwrap();
        let remote = game
            .spawn_actor(
                Location {
                    region: RegionId(3),
                    position: Position { x: 1, y: 1, z: 0 },
                },
                std::num::NonZeroU64::new(100).unwrap(),
            )
            .unwrap();
        (game, remote)
    }
    #[test]
    fn remote_actor_change_certifies_equal_without_rich_projection() {
        let (before, remote) = with_remote();
        let observer = ActorId(1);
        let mut after = before.clone();
        after.actors.get_mut(&remote).unwrap().location.position.x += 1;
        assert_eq!(
            rich(&before, observer),
            rich(&after, observer),
            "positive cold full-view oracle"
        );
        assert_ne!(
            before.actors[&remote].location,
            after.actors[&remote].location
        );
        let count = crate::diagnostics::work_counts().observations;
        let effects = after.boundary_effects_since(&before);
        assert_eq!(effects.changed_actors().collect::<Vec<_>>(), vec![remote]);
        assert_eq!(
            effects.observation_change(observer).unwrap(),
            ObservationChange::Unchanged
        );
        assert_eq!(
            crate::diagnostics::work_counts().observations - count,
            0,
            "authority must not materialize rich views"
        );
    }
    #[test]
    fn adjacent_and_apparent_subject_changes_take_cold_path() {
        let before = fixture();
        let observer = ActorId(1);
        let subject = ActorId(2);
        assert!(before
            .observe(observer)
            .unwrap()
            .visible_actors
            .iter()
            .any(|row| row.id == subject));
        let mut after = before.clone();
        after.actors.get_mut(&subject).unwrap().asset = Some("changed".into());
        assert_ne!(rich(&before, observer), rich(&after, observer));
        assert_eq!(
            after
                .boundary_effects_since(&before)
                .observation_change(observer)
                .unwrap(),
            ObservationChange::NeedsProjection
        );
        let mut before = fixture();
        template(&mut before, subject, Some("event_guised"));
        assert!(
            before
                .observe(observer)
                .unwrap()
                .apparent_objects
                .iter()
                .any(|row| row.subject == subject),
            "positive apparent-object authority"
        );
        let mut after = before.clone();
        after.actors.get_mut(&subject).unwrap().location.position.x += 1;
        assert_ne!(rich(&before, observer), rich(&after, observer));
        assert_eq!(
            after
                .boundary_effects_since(&before)
                .observation_change(observer)
                .unwrap(),
            ObservationChange::NeedsProjection
        );
    }
    #[test]
    fn lighting_and_chart_roots_remain_conservative() {
        let before = fixture();
        let observer = ActorId(1);
        let mut after = before.clone();
        after.set_region_light(RegionId(1), false).unwrap();
        assert_ne!(rich(&before, observer), rich(&after, observer));
        assert_eq!(
            after
                .boundary_effects_since(&before)
                .observation_change(observer)
                .unwrap(),
            ObservationChange::NeedsProjection
        );
        let mut after = before.clone();
        after
            .chart_history
            .entry(observer)
            .or_default()
            .record_attempt(
                crate::chart_history::Kind::Food,
                crate::chart_history::Attempt {
                    attempted_at: after.tick,
                    status: crate::chart_history::AttemptStatus::Empty,
                },
                None,
            )
            .unwrap();
        assert_ne!(rich(&before, observer), rich(&after, observer));
        assert_eq!(
            after
                .boundary_effects_since(&before)
                .observation_change(observer)
                .unwrap(),
            ObservationChange::NeedsProjection
        );
    }
    #[test]
    fn tick_origin_and_local_physics_have_exact_or_conservative_witnesses() {
        let before = fixture();
        let observer = ActorId(1);
        let mut after = before.clone();
        after.tick += 1;
        assert_ne!(rich(&before, observer), rich(&after, observer));
        assert_eq!(
            after
                .boundary_effects_since(&before)
                .observation_change(observer)
                .unwrap(),
            ObservationChange::Changed
        );
        let mut after = before.clone();
        after.actors.get_mut(&observer).unwrap().location.position.x = 0;
        assert_ne!(rich(&before, observer), rich(&after, observer));
        assert_eq!(
            after
                .boundary_effects_since(&before)
                .observation_change(observer)
                .unwrap(),
            ObservationChange::Changed
        );
        let mut after = before.clone();
        after.physics.displaced.insert(observer);
        assert_ne!(rich(&before, observer), rich(&after, observer));
        assert_eq!(
            after
                .boundary_effects_since(&before)
                .observation_change(observer)
                .unwrap(),
            ObservationChange::NeedsProjection
        );
        let mut after = before.clone();
        after.physics.displaced.insert(ActorId(2));
        assert_eq!(rich(&before, observer), rich(&after, observer));
        assert_eq!(
            after
                .boundary_effects_since(&before)
                .observation_change(observer)
                .unwrap(),
            ObservationChange::Unchanged
        );
    }
    #[test]
    fn linked_hold_and_expired_receipt_views_cannot_be_certified_unchanged() {
        let mut species = crate::test_creatures::species();
        let flag = crate::content_ids::FlagId::new("magical").unwrap();
        species.modifiers.push(Modifier {
            cancellable: false,
            scope: Scope::Always,
            op: ModifierOp::Flag { flag: flag.clone() },
        });
        let build = crate::test_creatures::build(species);
        let mut before = Game::two_room_in_stone(42, build.content().clone());
        for x in [1, 2] {
            let id = before
                .spawn_actor(at(x, 1), std::num::NonZeroU64::new(100).unwrap())
                .unwrap();
            before
                .configure_creature(
                    id,
                    crate::CreatureIdentity {
                        corpse_identity: format!("item.corpse.test.holder-{x}").parse().unwrap(),
                        name: format!("holder {x}"),
                        faction: "neutral".into(),
                    },
                    build.clone(),
                )
                .unwrap();
        }
        let mut after = before.clone();
        let id = after
            .apply_linked_hold(
                ActorId(1),
                ActorId(2),
                crate::linked_hold::HoldPolicy {
                    sustaining: flag,
                    preparation: 100,
                    recovery: 100,
                    protection: 400,
                },
            )
            .unwrap()
            .expect("positive sustaining hold fixture");
        assert_eq!(after.linked_holds(ActorId(2))[0].id, id);
        assert_ne!(rich(&before, ActorId(2)), rich(&after, ActorId(2)));
        assert_eq!(
            after
                .boundary_effects_since(&before)
                .observation_change(ActorId(2))
                .unwrap(),
            ObservationChange::NeedsProjection
        );
        let mut before = fixture();
        host_damage(&mut before, 1);
        let witness = before.event_observation_witness();
        let previous = capture(&mut before, ActorId(3), &witness);
        assert!(
            !previous.combat.unwrap().events.is_empty(),
            "positive third-party receipt"
        );
        let mut after = before.clone();
        after.begin_event_batch().unwrap();
        assert!(after
            .observe(ActorId(3))
            .unwrap()
            .combat
            .unwrap()
            .events
            .is_empty());
        assert_ne!(rich(&before, ActorId(3)), rich(&after, ActorId(3)));
        assert_eq!(
            after
                .boundary_effects_since(&before)
                .observation_change(ActorId(3))
                .unwrap(),
            ObservationChange::NeedsProjection
        );
    }
    #[test]
    fn tick_fast_path_preserves_malformed_projection_rejection() {
        // An actor's anatomy cannot be malformed (it is resolved when built);
        // a carried item's definition is the remaining fallible input.
        let mut before = fixture();
        let observer = ActorId(1);
        let item = crate::test_support::place_carried_cloak(&mut before, observer, 900);
        assert!(before.observe(observer).is_ok(), "valid positive baseline");
        let mut after = before.clone();
        crate::test_support::rename_equipment_slot(&mut after, item, "missing_fixture_slot");
        after.tick += 1;
        assert!(after.observe(observer).is_err());
        assert!(after
            .boundary_effects_since(&before)
            .observation_change(observer)
            .is_err());
    }
    #[test]
    fn frozen_lifecycle_keeps_historical_charts_but_not_display_tick() {
        let mut frozen = fixture();
        let observer = ActorId(1);
        frozen
            .chart_history
            .entry(observer)
            .or_default()
            .record_attempt(
                crate::chart_history::Kind::Food,
                crate::chart_history::Attempt {
                    attempted_at: 0,
                    status: crate::chart_history::AttemptStatus::Empty,
                },
                None,
            )
            .unwrap();
        let mut records = crate::MemoryRecords::default();
        frozen
            .apply_region_transition(
                &crate::RegionTransition {
                    active: [RegionId(2)].into(),
                    loaded: [RegionId(1), RegionId(2)].into(),
                },
                &mut records,
            )
            .unwrap();
        assert!(
            frozen.actor_frozen(observer),
            "positive frozen observer fixture"
        );
        let mut later = frozen.clone();
        later.tick = 50;
        let old = rich(&frozen, observer);
        let current = rich(&later, observer);
        assert_eq!(
            old.2, current.2,
            "historical chart content does not advance with world tick"
        );
        assert_ne!(old.0.tick, current.0.tick);
        assert_eq!(later.actor_clock(observer), frozen.actor_clock(observer));
        assert_eq!(
            later
                .boundary_effects_since(&frozen)
                .observation_change(observer)
                .unwrap(),
            ObservationChange::Changed
        );
        let mut thawed = later.clone();
        thawed
            .apply_region_transition(
                &crate::RegionTransition {
                    active: [RegionId(1), RegionId(2)].into(),
                    loaded: [RegionId(1), RegionId(2)].into(),
                },
                &mut records,
            )
            .unwrap();
        assert!(!thawed.actor_frozen(observer));
        assert_ne!(later.actor_clock(observer), thawed.actor_clock(observer));
        assert_eq!(later.tick, thawed.tick);
        assert_eq!(
            thawed
                .boundary_effects_since(&later)
                .observation_change(observer)
                .unwrap(),
            ObservationChange::NeedsProjection
        );
    }
}

#[test]
fn committed_event_knowledge_matches_rich_commit_without_materialization() {
    let mut game = fixture();
    let observer = ActorId(3);
    let ability = AbilityId::new("spark_lance_fire").unwrap();
    template(&mut game, ActorId(1), Some("event_caster"));
    assert!(!game.actors[&observer]
        .recognized_abilities
        .contains(&ability));
    game.host_region_continuation = true;
    game.begin_event_batch().unwrap();
    let mut outcome = damage(ActorId(1), ActorId(2), 1);
    outcome.ability = Some(ability.clone());
    game.apply_outcome(outcome).unwrap();
    game.seal_participant_events().unwrap();
    game.host_region_continuation = false;
    let witness = game.event_observation_witness();
    let (mut rich, _, proof) = game.observe_event_shared_scene(observer).unwrap();
    let facts = game.capture_commit_event_facts(observer).unwrap();
    game.record_committed_event_knowledge(observer).unwrap();
    assert!(
        !game.actors[&observer]
            .recognized_abilities
            .contains(&ability),
        "pure capture and uncommitted event identity cannot teach an observer"
    );
    let mut rejected = game.clone();
    rejected.tick += 1;
    assert!(rejected
        .record_commit_event_facts(&witness, &facts)
        .and_then(|()| rejected.record_committed_event_knowledge(observer))
        .is_err());
    assert!(!rejected.actors[&observer]
        .recognized_abilities
        .contains(&ability));
    assert_eq!(rejected.event_receipts, game.event_receipts);
    let mut oracle = game.clone();
    oracle
        .record_event_observation(&witness, &proof, &mut rich)
        .unwrap();
    oracle.record_observation_knowledge(&rich).unwrap();
    let before = crate::diagnostics::work_counts().observations;
    game.record_commit_event_facts(&witness, &facts).unwrap();
    game.record_committed_event_knowledge(observer).unwrap();
    assert!(game.actors[&observer]
        .recognized_abilities
        .contains(&ability));
    assert_eq!(game, oracle);
    assert_eq!(
        crate::diagnostics::work_counts().observations,
        before,
        "committing historical knowledge must not construct an Observation"
    );
    let known = game.actors[&observer].recognized_abilities.clone();
    game.record_committed_event_knowledge(observer).unwrap();
    assert!(game.actors[&observer]
        .recognized_abilities
        .shares_storage(&known));
    game.seal_event_observations().unwrap();
    assert!(restored(&game).actors[&observer]
        .recognized_abilities
        .contains(&ability));
}

#[test]
fn committed_event_knowledge_ignores_noncombat_owners_like_ordinary_views() {
    let mut game = fixture();
    let observer = game
        .spawn_actor(at(3, 2), std::num::NonZeroU64::new(100).unwrap())
        .unwrap();
    let ability = AbilityId::new("spark_lance_fire").unwrap();
    template(&mut game, ActorId(1), Some("event_caster"));
    assert!(!game.actors[&observer]
        .recognized_abilities
        .contains(&ability));
    game.host_region_continuation = true;
    game.begin_event_batch().unwrap();
    let mut outcome = damage(ActorId(1), ActorId(2), 1);
    outcome.ability = Some(ability.clone());
    game.apply_outcome(outcome).unwrap();
    game.seal_participant_events().unwrap();
    game.host_region_continuation = false;
    let witness = game.event_observation_witness();
    let facts = game.capture_commit_event_facts(observer).unwrap();
    game.record_commit_event_facts(&witness, &facts).unwrap();
    assert!(
        game.disclosed_event_history(observer)
            .iter()
            .any(|event| matches!(event,
                DisclosedCombatEvent::Ability { id, .. } if id == &ability
            )),
        "fixture must retain a real licensed ability receipt for the plain observer"
    );
    let view = game.observe(observer).unwrap();
    assert!(view.combat.is_none());
    let mut oracle = game.clone();
    oracle.record_observation_knowledge(&view).unwrap();
    game.record_committed_event_knowledge(observer).unwrap();
    assert_eq!(game, oracle);
    assert!(!game.actors[&observer]
        .recognized_abilities
        .contains(&ability));
    assert!(matches!(
        game.record_committed_event_knowledge(ActorId(999)),
        Err(GameError::UnknownActor)
    ));
}

#[test]
fn sealed_observation_scene_preserves_geometry_without_actor_classification() {
    let mut game = fixture();
    game.seal_event_observations().unwrap();
    *game.lifecycle.scenes = crate::observation::ActorScenes::default();
    let observer = ActorId(3);
    let retained = game.clone();
    let before = crate::diagnostics::work_counts();
    let scene = game.capture_observation_scene_shared(observer).unwrap();
    let after = crate::diagnostics::work_counts();
    assert_eq!(after.perception_projections, before.perception_projections);
    assert_eq!(after.observations, before.observations);
    assert_eq!(
        scene,
        *game.capture_commit_event_facts(observer).unwrap().scene()
    );
    assert_eq!(game, retained);
    let missing = ActorId(u64::MAX);
    assert_eq!(
        game.capture_observation_scene_shared(missing).unwrap_err(),
        game.capture_commit_event_facts(missing).unwrap_err()
    );
    host_damage(&mut game, 1);
    assert!(game.event_origins.open, "positive unexpected-open fixture");
    assert_eq!(
        game.capture_observation_scene_shared(observer).unwrap(),
        *game.capture_commit_event_facts(observer).unwrap().scene()
    );
}

#[test]
fn contact_flash_filter_keeps_frozen_evidence_and_specific_effects() {
    let mut game = fixture_with_abilities(|abilities| {
        let base = abilities
            .iter()
            .find(|definition| definition.basic_attack)
            .unwrap()
            .clone();
        for (name, style) in [
            ("plain_contact", None),
            ("styled_contact", Some("fixture.cold")),
        ] {
            let mut definition = base.clone();
            definition.id = AbilityId::new(name).unwrap();
            definition.basic_attack = false;
            definition.interaction = crate::rules::Interaction::HostileToTarget;
            definition.reach = crate::rules::Reach::Melee;
            definition.strikes = crate::rules::StrikeSource::NaturalMelee {
                additional_riders: Vec::new(),
            };
            definition.effect_style = style.map(str::to_owned);
            definition.effect_visual = crate::rules::EffectVisual::Neutral;
            abilities.push(definition);
        }
    });

    for (name, cue, delivery, visible) in [
        (
            "plain_contact",
            EffectCue::Neutral,
            EffectDelivery::Target,
            false,
        ),
        (
            "plain_contact",
            EffectCue::Status,
            EffectDelivery::Target,
            true,
        ),
        (
            "plain_contact",
            EffectCue::Neutral,
            EffectDelivery::Ray,
            true,
        ),
        (
            "styled_contact",
            EffectCue::Neutral,
            EffectDelivery::Target,
            true,
        ),
        (
            "event_flash",
            EffectCue::Neutral,
            EffectDelivery::Target,
            true,
        ),
    ] {
        game.host_region_continuation = true;
        game.begin_event_batch().unwrap();
        let origin = game.capture_spatial_effect_origin(ActorId(1)).unwrap();
        game.publish_spatial_effect(
            SpatialEffect {
                actor: ActorId(1),
                target: Some(ActorId(2)),
                source: SpatialEffectSource::Ability(AbilityId::new(name).unwrap()),
                source_disclosure: SourceAbilityDisclosure::Public,
                tick: game.tick,
                timing: EffectTiming::Instant,
                appearance: EffectAppearance::Flash,
                object_origin: None,
                delivery,
                cue,
                segments: vec![vec![at(2, 1)]],
            },
            origin,
        )
        .unwrap();
        game.seal_participant_events().unwrap();
        game.host_region_continuation = false;
        let witness = game.event_observation_witness();
        capture(&mut game, ActorId(2), &witness);
        game.seal_event_observations().unwrap();
        assert!(game.event_receipts_valid());
        assert!(matches!(
            game.event_log.last(),
            Some(CombatEvent::Effect { .. })
        ));
        let row = &game.event_receipts.observers[&ActorId(2)];
        assert!(row
            .entries
            .iter()
            .any(|receipt| receipt.index + 1 == game.event_log.len()));
        let disclosed = events(&game, ActorId(2));
        assert_eq!(
            disclosed
                .iter()
                .any(|event| matches!(event, DisclosedCombatEvent::Effect { .. })),
            visible,
            "{name} {cue:?} {delivery:?}"
        );
        let reopened = restored(&game);
        assert_eq!(reopened.event_log, game.event_log);
        assert_eq!(reopened.event_receipts, game.event_receipts);
        assert_eq!(events(&reopened, ActorId(2)), disclosed);
    }
}

#[test]
fn spatial_effects_freeze_identity_and_geometry_before_resolution() {
    use crate::combat::{EffectCue, EffectDelivery, SpatialEffect};
    let mut game = fixture();
    template(&mut game, ActorId(1), Some("event_invisible"));
    game.begin_event_batch().unwrap();
    let origin = game.capture_spatial_effect_origin(ActorId(1)).unwrap();
    assert_ne!(
        origin.origin.spatial.as_ref().unwrap()[&ActorId(2)].source,
        Some(ActorReferenceKind::Creature)
    );
    template(&mut game, ActorId(1), None);
    game.publish_spatial_effect(
        SpatialEffect {
            actor: ActorId(1),
            target: Some(ActorId(2)),
            source: crate::combat::SpatialEffectSource::Ability(
                AbilityId::new("basic_melee").unwrap(),
            ),
            source_disclosure: SourceAbilityDisclosure::Public,
            tick: game.tick,
            timing: crate::combat::EffectTiming::Instant,
            appearance: crate::combat::EffectAppearance::Flash,
            object_origin: None,
            delivery: EffectDelivery::Target,
            cue: EffectCue::Fire,
            segments: vec![vec![at(1, 1), at(2, 1)]],
        },
        origin,
    )
    .unwrap();
    game.seal_participant_events().unwrap();
    assert!(events(&game, ActorId(2)).is_empty());
    let witness = game.event_observation_witness();
    capture(&mut game, ActorId(2), &witness);
    let visible = events(&game, ActorId(2));
    assert!(
        visible.is_empty(),
        "later visibility must not reveal an old invisible source's path"
    );
    assert!(
        !events(&game, ActorId(1)).is_empty(),
        "source sees its own effect"
    );
    assert_eq!(events(&restored(&game), ActorId(2)), visible);
}

#[test]
fn spatial_effect_segments_do_not_bridge_hidden_or_rotated_cells() {
    let path = vec![vec![at(1, 1), at(2, 1), at(3, 1), at(4, 1)]];
    let frozen = clip_segments(&path, |p| *p != at(2, 1));
    assert_eq!(frozen, vec![vec![at(1, 1)], vec![at(3, 1), at(4, 1)]]);
    let cells = BTreeMap::from([
        (at(1, 1), (Position { x: 0, y: 0, z: 0 }, 0)),
        (at(2, 1), (Position { x: 1, y: 0, z: 0 }, 0)),
        (at(3, 1), (Position { x: 2, y: 0, z: 0 }, 0)),
        (at(4, 1), (Position { x: 3, y: 0, z: 0 }, 1)),
    ]);
    let result = project_segments(&frozen, &cells);
    assert_eq!(result.len(), 3);
    assert!(result.iter().all(|s| s.len() == 1));
    assert!(
        result.iter().flatten().all(|p| p.x != 1),
        "new current sight cannot restore hidden history"
    );
}

#[test]
fn spatial_effect_positions_follow_current_observer_frame_not_old_offsets() {
    use crate::combat::{EffectCue, EffectDelivery, SpatialEffect};
    let mut game = fixture();
    game.host_region_continuation = true;
    game.begin_event_batch().unwrap();
    let origin = game.capture_spatial_effect_origin(ActorId(1)).unwrap();
    game.publish_spatial_effect(
        SpatialEffect {
            actor: ActorId(1),
            target: Some(ActorId(2)),
            source: crate::combat::SpatialEffectSource::Ability(
                AbilityId::new("basic_melee").unwrap(),
            ),
            source_disclosure: SourceAbilityDisclosure::Public,
            tick: game.tick,
            timing: crate::combat::EffectTiming::Instant,
            appearance: crate::combat::EffectAppearance::Flash,
            object_origin: None,
            delivery: EffectDelivery::Target,
            cue: EffectCue::Physical,
            segments: vec![vec![at(2, 1)]],
        },
        origin,
    )
    .unwrap();
    game.seal_participant_events().unwrap();
    game.host_region_continuation = false;
    assert!(
        events(&game, ActorId(3)).is_empty(),
        "unpublished observer has no effect receipt"
    );
    let witness = game.event_observation_witness();
    capture(&mut game, ActorId(3), &witness);
    let before = events(&game, ActorId(3));
    assert!(matches!(
        before.first(),
        Some(DisclosedCombatEvent::Effect { .. })
    ));
    game.teleport(ActorId(3), at(3, 2)).unwrap();
    let expected = game
        .scene_snapshot_shared(ActorId(3))
        .unwrap()
        .shared_cells()
        .iter()
        .find(|cell| cell.location == at(2, 1))
        .unwrap()
        .offset;
    let after = events(&game, ActorId(3));
    let DisclosedCombatEvent::Effect { segments, .. } = after.first().unwrap() else {
        panic!("missing effect");
    };
    assert_eq!(segments, &vec![vec![expected]]);
    assert_ne!(before, after);
}

#[test]
fn spatial_target_effect_does_not_locate_an_invisible_target() {
    use crate::combat::{EffectCue, EffectDelivery, SpatialEffect};
    for delivery in [
        EffectDelivery::Target,
        EffectDelivery::Ray,
        EffectDelivery::Projectile,
    ] {
        let mut game = fixture();
        template(&mut game, ActorId(2), Some("event_invisible"));
        game.host_region_continuation = true;
        game.begin_event_batch().unwrap();
        let origin = game.capture_spatial_effect_origin(ActorId(1)).unwrap();
        template(&mut game, ActorId(2), None);
        game.publish_spatial_effect(
            SpatialEffect {
                actor: ActorId(1),
                target: Some(ActorId(2)),
                source: crate::combat::SpatialEffectSource::Ability(
                    AbilityId::new("basic_melee").unwrap(),
                ),
                source_disclosure: SourceAbilityDisclosure::Public,
                tick: game.tick,
                timing: crate::combat::EffectTiming::Instant,
                appearance: crate::combat::EffectAppearance::Flash,
                object_origin: None,
                delivery,
                cue: EffectCue::Physical,
                segments: vec![vec![at(2, 1)]],
            },
            origin,
        )
        .unwrap();
        game.seal_participant_events().unwrap();
        game.host_region_continuation = false;
        assert!(
            events(&game, ActorId(2)).is_empty(),
            "target does not auto-publish a spatial receipt"
        );
        let witness = game.event_observation_witness();
        capture(&mut game, ActorId(2), &witness);
        capture(&mut game, ActorId(3), &witness);
        assert!(events(&game, ActorId(1)).is_empty());
        assert!(events(&game, ActorId(3)).is_empty());
        assert!(matches!(
            events(&game, ActorId(2)).first(),
            Some(DisclosedCombatEvent::Effect { .. })
        ));
        assert!(game.event_receipts_valid());
        game.seal_event_observations().unwrap();
        assert!(events(&restored(&game), ActorId(1)).is_empty());
    }
}

#[test]
fn spatial_saved_segments_reject_invented_points_edges_and_order() {
    let raw = vec![vec![at(1, 1), at(2, 1), at(3, 1)], vec![at(4, 1)]];
    assert!(segments_are_subpaths(
        &[vec![at(1, 1)], vec![at(3, 1)]],
        &raw
    ));
    assert!(!segments_are_subpaths(&[vec![at(1, 1), at(3, 1)]], &raw));
    assert!(!segments_are_subpaths(&[vec![at(3, 1), at(4, 1)]], &raw));
    assert!(!segments_are_subpaths(
        &[vec![at(3, 1)], vec![at(1, 1)]],
        &raw
    ));
    assert!(!segments_are_subpaths(&[vec![at(9, 9)]], &raw));
}

#[test]
fn spatial_receipt_key_binds_timing_appearance_and_semantics() {
    use crate::combat::{EffectAppearance, EffectCue, EffectDelivery, EffectTiming, SpatialEffect};
    let event = CombatEvent::Effect {
        effect: SpatialEffect {
            actor: ActorId(1),
            target: None,
            source: crate::combat::SpatialEffectSource::Ability(
                AbilityId::new("basic_melee").unwrap(),
            ),
            source_disclosure: SourceAbilityDisclosure::Public,
            tick: 7,
            timing: EffectTiming::Instant,
            appearance: EffectAppearance::Bolt,
            object_origin: None,
            delivery: EffectDelivery::Ray,
            cue: EffectCue::Fire,
            segments: vec![vec![at(1, 1)]],
        },
    };
    let key = EventKey::capture(&event);
    for field in ["tick", "appearance", "delivery", "cue"] {
        let mut changed = event.clone();
        let CombatEvent::Effect { effect } = &mut changed else {
            unreachable!()
        };
        match field {
            "tick" => effect.tick += 1,
            "appearance" => effect.appearance = EffectAppearance::Halo,
            "delivery" => effect.delivery = EffectDelivery::Area,
            "cue" => effect.cue = EffectCue::Cold,
            _ => unreachable!(),
        }
        assert_ne!(EventKey::capture(&changed), key, "{field}");
    }
}

#[test]
fn spatial_capture_uses_reference_only_observations() {
    let game = fixture();
    let before = crate::diagnostics::work_counts();
    let origin = game.capture_spatial_effect_origin(ActorId(1)).unwrap();
    let after = crate::diagnostics::work_counts();
    assert_eq!(
        after.observations, before.observations,
        "spatial capture must not materialize rich actor observations"
    );
    assert!(after.actor_reference_vectors > before.actor_reference_vectors);
    assert!(origin
        .origin
        .spatial
        .as_ref()
        .unwrap()
        .contains_key(&ActorId(3)));
    assert_eq!(
        origin.origin.spatial.as_ref().unwrap()[&ActorId(3)].source,
        Some(ActorReferenceKind::Creature)
    );
}

#[test]
fn frozen_projectile_appearance_is_observer_specific_without_live_item_lookup() {
    use crate::appearance_catalog::{ObjectPresentation, ObjectPresentationKind};
    let game = fixture();
    let ordinary = ObjectPresentation {
        name: std::sync::Arc::from("arrow"),
        asset: Some(std::sync::Arc::from("weapon.arrow")),
        kind: ObjectPresentationKind::Item {
            class: crate::ItemClass::Weapon,
        },
    };
    let object = crate::combat::EffectObjectOrigin {
        subject: crate::ItemId(999),
        ordinary: ordinary.clone(),
        observers: BTreeMap::from([(ActorId(1), None), (ActorId(2), Some(4))]),
    };
    // Projection itself uses immutable provenance, not a still-live item record.
    assert!(game.items.get(&object.subject).is_none());
    assert_eq!(
        game.effect_object_presentation(ActorId(1), &object),
        Some(ordinary)
    );
    assert_eq!(game.effect_object_presentation(ActorId(3), &object), None);
    assert_eq!(
        game.effect_object_presentation(ActorId(2), &object),
        Some(game.cosmetic_object(
            ActorId(2),
            999,
            crate::appearance_state::AppearanceChannel::Item,
            4
        ))
    );
    // Serialization cannot silently overwrite one observer's captured phase.
    let encoded = serde_json::to_string(&object).unwrap();
    let restored: crate::combat::EffectObjectOrigin = serde_json::from_str(&encoded).unwrap();
    assert_eq!(restored.observers[&ActorId(2)], Some(4));
    assert_eq!(
        game.effect_object_presentation(ActorId(2), &restored),
        Some(
            game.content
                .presentation_catalog()
                .object(crate::appearance_state::AppearanceKey {
                    seed: game.seed,
                    observer: 2,
                    subject: 999,
                    channel: crate::appearance_state::AppearanceChannel::Item,
                    phase: 4,
                },)
        )
    );
    let duplicate = encoded.replace("\"2\":4", "\"2\":4,\"2\":5");
    assert_ne!(duplicate, encoded);
    assert!(serde_json::from_str::<crate::combat::EffectObjectOrigin>(&duplicate).is_err());
}

#[test]
fn visible_flight_does_not_require_identifying_its_hidden_source() {
    use crate::combat::{EffectAppearance, EffectCue, EffectDelivery, EffectTiming, SpatialEffect};
    let mut game = fixture();
    template(&mut game, ActorId(1), Some("event_invisible"));
    game.teleport(ActorId(3), at(4, 2)).unwrap();
    game.host_region_continuation = true;
    game.begin_event_batch().unwrap();
    let origin = game.capture_spatial_effect_origin(ActorId(1)).unwrap();
    assert_eq!(
        origin.origin.spatial.as_ref().unwrap()[&ActorId(3)].source,
        None
    );
    assert!(origin.origin.spatial.as_ref().unwrap()[&ActorId(3)]
        .visible
        .contains(&at(4, 1)));
    game.publish_spatial_effect(
        SpatialEffect {
            actor: ActorId(1),
            target: None,
            source: crate::combat::SpatialEffectSource::Ability(
                AbilityId::new("basic_melee").unwrap(),
            ),
            source_disclosure: SourceAbilityDisclosure::Concealed,
            tick: game.tick,
            timing: EffectTiming::Instant,
            appearance: EffectAppearance::Missile,
            object_origin: None,
            delivery: EffectDelivery::Projectile,
            cue: EffectCue::Physical,
            segments: vec![vec![at(4, 1)]],
        },
        origin,
    )
    .unwrap();
    game.seal_participant_events().unwrap();
    game.host_region_continuation = false;
    let witness = game.event_observation_witness();
    capture(&mut game, ActorId(3), &witness);
    let disclosed = events(&game, ActorId(3));
    assert!(
        matches!(
            disclosed.first(),
            Some(DisclosedCombatEvent::Effect {
                caster: None,
                ability: None,
                cue: EffectCue::Neutral,
                ..
            })
        ),
        "actual visible-flight events: {disclosed:?}"
    );
    assert!(game.event_receipts_valid());
}

#[test]
fn teleport_points_freeze_each_witness_without_naming_the_actor() {
    use crate::combat::{
        EffectAppearance,
        TeleportEndpoint::{Arrival, Departure},
    };
    let mut game = fixture();
    let actor = ActorId(1);
    let destination_witness = ActorId(2);
    let blind = ActorId(3);
    template(&mut game, blind, Some("event_blind"));
    let region = RegionId(3);
    game.add_chamber(tor_world::Region {
        id: region,
        name: "isolated destination".into(),
        bounds: tor_world::Extent::new(6, 4, 2).unwrap(),
    })
    .unwrap();
    game.set_region_light(RegionId(1), true).unwrap();
    game.set_region_light(region, true).unwrap();
    let from = at(1, 1);
    let to = Location { region, ..at(1, 1) };
    let destination_station = Location { region, ..at(2, 1) };
    game.actors.get_mut(&destination_witness).unwrap().location = destination_station;
    let origin_witness = game
        .spawn_actor(at(0, 1), std::num::NonZeroU64::new(100).unwrap())
        .unwrap();

    game.host_region_continuation = true;
    game.begin_event_batch().unwrap();
    let departure = game.capture_teleport_point(actor, from);
    game.actors.get_mut(&actor).unwrap().location = to;
    let arrival = game.capture_teleport_point(actor, to);
    game.publish_teleport_point(actor, from, Departure, departure)
        .unwrap();
    game.publish_teleport_point(actor, to, Arrival, arrival)
        .unwrap();
    game.seal_participant_events().unwrap();

    // The former blind observer now sees the origin, but did not at the event.
    template(&mut game, blind, None);
    let witness = game.event_observation_witness();
    for observer in [origin_witness, destination_witness, blind] {
        capture(&mut game, observer, &witness);
    }
    let assert_endpoint = |game: &Game, viewer, endpoint: TeleportEndpoint, where_at| {
        let visible = game.disclosed_event_history(viewer);
        let [DisclosedCombatEvent::Effect {
            caster: None,
            caster_reference: None,
            ability: None,
            object: None,
            style: Some(style),
            appearance,
            segments,
            ..
        }] = visible.as_slice()
        else {
            panic!("one independent unattributed endpoint expected: {visible:?}");
        };
        let cell = game.scene_snapshot_shared(viewer).unwrap().shared_cells();
        let position = cell
            .iter()
            .find(|c| c.location == where_at && c.physical)
            .unwrap()
            .offset;
        assert_eq!(style, endpoint.style());
        assert_eq!(
            *appearance,
            match endpoint {
                Departure => EffectAppearance::Flash,
                Arrival => EffectAppearance::Halo,
            }
        );
        assert!(matches!(segments.as_slice(), [segment] if segment.as_slice() == [position]));
    };
    assert_endpoint(&game, origin_witness, Departure, from);
    assert_endpoint(&game, destination_witness, Arrival, to);
    assert!(game.disclosed_event_history(blind).is_empty());

    game.host_region_continuation = false;
    game.seal_event_observations().unwrap();
    let mut reopened = restored(&game);
    assert_endpoint(&reopened, origin_witness, Departure, from);
    assert_endpoint(&reopened, destination_witness, Arrival, to);
    // An authenticated old receipt is still clipped after the observer departs.
    reopened
        .actors
        .get_mut(&destination_witness)
        .unwrap()
        .location = at(2, 1);
    assert!(reopened
        .disclosed_event_history(destination_witness)
        .is_empty());
}

#[test]
fn teleport_visual_never_takes_the_last_required_event_slot() {
    let mut game = fixture();
    let actor = ActorId(1);
    let origin = game.actors[&actor].location;
    game.set_region_light(origin.region, true).unwrap();
    game.host_region_continuation = true;
    game.begin_event_batch().unwrap();
    let required = CombatEvent::Interrupted {
        actor,
        intention: None,
    };
    for _ in 1..crate::limits::EVENTS_PER_BATCH {
        game.push_event(required.clone(), None).unwrap();
    }
    let visual = game.capture_teleport_point(actor, origin).unwrap();
    game.publish_teleport_point(actor, origin, TeleportEndpoint::Departure, Some(visual))
        .unwrap();
    game.push_event(required.clone(), None)
        .expect("a cosmetic effect must not consume the final required slot");
    assert!(
        game.push_event(required, None).is_err(),
        "the required cap is still strict"
    );
    game.host_region_continuation = false;
    game.seal_event_observations().unwrap();
    assert_eq!(
        restored(&game),
        game,
        "bounded decoder must admit the separate visual slot"
    );
}

#[test]
fn teleport_visual_receipts_do_not_consume_required_bindings() {
    let mut game = fixture();
    let actor = ActorId(1);
    let observer = ActorId(2);
    let origin = game.actors[&actor].location;
    game.set_region_light(origin.region, true).unwrap();
    game.host_region_continuation = true;
    game.begin_event_batch().unwrap();
    // Sentinels exercise the allocator boundary without building 262,144
    // unrelated receipts. Actual restored bookkeeping is checked below.
    game.event_receipts.bindings = crate::limits::EVENT_RECEIPTS;
    let visual = game.capture_teleport_point(actor, origin).unwrap();
    game.publish_teleport_point(actor, origin, TeleportEndpoint::Departure, Some(visual))
        .unwrap();
    game.seal_participant_events()
        .expect("the actor's visual receipt must not consume required capacity");
    assert!(game.owns_event_receipt(actor, 0));

    let witness = game.event_observation_witness();
    let facts = game.capture_commit_event_facts(observer).unwrap();
    assert!(game.event_observation_pending(facts.proof()));
    game.record_commit_event_facts(&witness, &facts)
        .expect("the witness's visual receipt must not consume required capacity");
    assert!(game.event_receipts.observers[&observer]
        .entries
        .iter()
        .any(|entry| entry.index == 0));
    assert_eq!(game.event_receipts.bindings, crate::limits::EVENT_RECEIPTS);
    game.event_receipts.bindings = 0;
    game.host_region_continuation = false;
    game.seal_event_observations().unwrap();
    assert!(game.event_receipts_valid());
    assert_eq!(restored(&game), game);
}

#[test]
fn teleport_visual_caps_leave_relocation_and_required_feedback_intact() {
    let mut game = fixture();
    let actor = ActorId(1);
    let from = game.actors[&actor].location;
    game.set_region_light(from.region, true).unwrap();
    game.host_region_continuation = true;
    game.begin_event_batch().unwrap();
    let witness = game.capture_teleport_point(actor, from).unwrap();
    for _ in 0..=crate::limits::TELEPORT_VISUAL_EVENTS {
        game.publish_teleport_point(
            actor,
            from,
            TeleportEndpoint::Departure,
            Some(witness.clone()),
        )
        .unwrap();
    }
    let limit = crate::limits::TELEPORT_VISUAL_EVENTS;
    assert_eq!(game.event_log.len(), limit);
    assert_eq!(game.event_receipts.teleport_events, limit);
    let (tail, origins) = game.take_event_suffix(limit - 1).unwrap();
    assert_eq!(game.event_receipts.teleport_events, limit - 1);
    game.append_event_suffix(tail, origins).unwrap();
    assert_eq!(game.event_receipts.teleport_events, limit);

    // Only one more optional receipt fits. Other ordinary receipts must
    // still bind, including feedback after a real relocation.
    game.event_receipts.teleport_bindings = crate::limits::TELEPORT_VISUAL_RECEIPTS - 1;
    let mut rng = game.draw_stream(ActorId(1));
    let landed = game
        .with_effect_publication(|next| {
            let landed = next.relocate_teleport_trap(actor, &mut rng)?.unwrap();
            next.push_event(
                CombatEvent::Interrupted {
                    actor,
                    intention: None,
                },
                None,
            )?;
            Ok(landed)
        })
        .unwrap();
    assert_ne!(landed.location, from);
    assert_eq!(game.actors[&actor].location, landed.location);
    assert_eq!(game.event_log.len(), limit + 1);
    assert_eq!(game.event_receipts.teleport_events, limit);
    assert_eq!(
        game.event_receipts.teleport_bindings,
        crate::limits::TELEPORT_VISUAL_RECEIPTS
    );
    assert_eq!(game.event_receipts.bindings, 1);
    assert!(game.owns_event_receipt(actor, limit));
    let peer = ActorId(2);
    let proof = game.capture_commit_event_facts(peer).unwrap();
    assert!(!game.event_observation_pending(proof.proof()));
    game.record_commit_event_facts(&game.event_observation_witness(), &proof)
        .unwrap();
    assert!(!game.event_receipts.observers.contains_key(&peer));

    game.event_receipts.teleport_bindings = 1;
    game.host_region_continuation = false;
    game.seal_event_observations().unwrap();
    assert_eq!(restored(&game), game);
    for field in ["teleport_events", "teleport_bindings"] {
        let mut corrupt = game.clone();
        let mut encoded = serde_json::to_value(&game.event_receipts).unwrap();
        encoded[field] = serde_json::json!(0);
        corrupt.event_receipts = serde_json::from_value(encoded).unwrap();
        let mut shared = crate::checkpoint::SharedState::default();
        assert!(
            Game::restore_checkpoint(
                corrupt.checkpoint(&mut shared),
                &shared,
                corrupt.content().clone()
            )
            .is_err(),
            "{field} must agree with actual events and receipts"
        );
    }
}
