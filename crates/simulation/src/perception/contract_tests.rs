//! Behavior contracts at the shared simulation perception and lifecycle seams.
use super::*;
use crate::{
    abilities::{AbilityInvocation, OutcomeStatus, RuleError},
    combat::CombatEvent,
    Action, IntentionOrigin,
};
use tor_world::Direction;

use crate::perception::contract_fixtures::*;

fn invisible() -> PerceptionValue {
    PerceptionValue::Invisible { enabled: true }
}

fn disclosure(game: &Game, observer: ActorId, subject: ActorId) -> ActorDisclosure {
    game.classified_actors(observer)
        .unwrap()
        .get(&subject)
        .map_or(ActorDisclosure::Hidden, |row| row.disclosure)
}

/// Contact contracts start after genuine failed passive contests, not before
/// scenario publication. Find those outcomes without fabricating knowledge or
/// changing the authored contest, then measure only the action's RNG ownership.
fn initialize_unrecognized(game: &mut Game, pairs: &[(ActorId, ActorId)]) {
    let baseline = game.clone();
    for seed in 1..10_000 {
        let mut candidate = baseline.clone();
        candidate.draws = crate::draws::Draws::new(seed);
        candidate.initialize_discovery().unwrap();
        if pairs.iter().all(|(observer, subject)| {
            !candidate.guise_known(*observer, *subject)
                && candidate.actors[observer]
                    .discovery
                    .guise_subjects()
                    .any(|id| id == *subject)
        }) {
            for (observer, subject) in pairs {
                assert_eq!(
                    disclosure(&candidate, *observer, *subject),
                    ActorDisclosure::ApparentObject
                );
            }
            let rng = candidate.draws.clone();
            for (observer, _) in pairs {
                candidate
                    .reconcile_passive_discovery_for(*observer)
                    .unwrap();
            }
            assert_eq!(
                candidate.draws.clone(),
                rng,
                "failed passive receipts must suppress retries"
            );
            *game = candidate;
            return;
        }
    }
    panic!("fixture must permit the required genuine failed passive contests");
}

#[test]
fn see_invisible_identifies_a_neighbor_without_light_but_does_not_license_sight() {
    let mut game = fixture(
        &[PerceptionValue::SeeInvisible { enabled: true }],
        &[invisible()],
    );
    assert_eq!(disclosure(&game, OWNER, SUBJECT), ActorDisclosure::Creature);
    assert!(game.genuinely_sees_actor(OWNER, SUBJECT, 6));

    game.set_cell_light(at(1, 3, 2), false).unwrap();
    assert_eq!(disclosure(&game, OWNER, SUBJECT), ActorDisclosure::Creature);
    assert!(!game.genuinely_sees_actor(OWNER, SUBJECT, 6));
    assert!(game
        .ability_plan(OWNER, &id("fixture_sight"), SUBJECT)
        .is_err());
    assert!(game
        .ability_plan(OWNER, &id("basic_melee"), SUBJECT)
        .is_ok());

    game.set_cell_light(at(1, 3, 2), true).unwrap();
    apply(&mut game, OWNER, "fixture_blind", 1000);
    assert_eq!(disclosure(&game, OWNER, SUBJECT), ActorDisclosure::Creature);
    assert!(!game.genuinely_sees_actor(OWNER, SUBJECT, 6));

    // Without the capability a neighbor stays an unnamed body, lit or not.
    let mut unaware = fixture(&[], &[invisible()]);
    for lit in [true, false] {
        unaware.set_cell_light(at(1, 3, 2), lit).unwrap();
        assert_eq!(
            disclosure(&unaware, OWNER, SUBJECT),
            ActorDisclosure::AnonymousContact
        );
    }
}

#[test]
fn see_invisible_perceives_exactly_where_an_ordinary_creature_would_be() {
    let mut detected = Vec::new();
    for lit in [true, false] {
        for x in 3..=8 {
            let place = |owner: &[PerceptionValue], subject: &[PerceptionValue]| {
                let mut game = fixture(owner, subject);
                game.teleport(SUBJECT, at(1, x, 2)).unwrap();
                game.set_cell_light(at(1, x, 2), lit).unwrap();
                disclosure(&game, OWNER, SUBJECT)
            };
            let ordinary = place(&[], &[]);
            assert_eq!(
                place(
                    &[PerceptionValue::SeeInvisible { enabled: true }],
                    &[invisible()]
                ),
                ordinary,
                "x {x}, lit {lit}"
            );
            detected.push(ordinary == ActorDisclosure::Creature);
        }
    }
    // Light reaches the whole row. In the dark only nearby cells are perceived.
    assert!(detected[..6].iter().all(|seen| *seen));
    assert!(detected[6] && !detected[11]);
}

#[test]
fn a_stair_landing_never_becomes_an_eye_witness_or_physical_contact() {
    let mut game = fixture(
        &[PerceptionValue::SeeInvisible { enabled: true }],
        &[invisible()],
    );
    let landing = at(2, 2, 2);
    game.teleport(SUBJECT, landing).unwrap();
    game.register_named_anchors(
        landing.region,
        std::collections::BTreeMap::from([("landing".into(), landing.position)]),
    )
    .unwrap();
    game.connect_named_stair(
        at(1, 2, 2),
        Direction::Up,
        tor_world::NamedAnchor {
            region: landing.region,
            name: "landing".into(),
        },
    )
    .unwrap();
    assert!(game
        .scene(OWNER)
        .unwrap()
        .iter()
        .any(|cell| cell.location == landing && !cell.physical));
    assert_eq!(disclosure(&game, OWNER, SUBJECT), ActorDisclosure::Hidden);
    assert!(!game.genuinely_sees_actor(OWNER, SUBJECT, 6));
    let before = game.clone();
    assert!(game
        .admit_intention(OWNER, contact(SUBJECT), IntentionOrigin::Human)
        .is_err());
    assert_eq!(game, before);
}

#[test]
fn observing_invisibility_and_guises_is_rng_clock_and_lifecycle_pure() {
    let game = fixture(&[], &[invisible(), guise(), ambush()]);
    let before = game.clone();
    let first = game.observe(OWNER).unwrap();
    for _ in 0..8 {
        assert_eq!(game.observe(OWNER).unwrap(), first);
        game.classified_actors(OWNER).unwrap();
        game.scene(OWNER).unwrap();
        assert!(!game.genuinely_sees_actor(OWNER, SUBJECT, 6));
        assert!(game
            .capture_public_plan_observation(OWNER, SUBJECT)
            .is_none());
    }
    assert_eq!(game.draws.clone(), before.draws.clone());
    assert_eq!(game.tick(), before.tick());
    assert_eq!(game, before);
    assert!(game.actors[&SUBJECT].guise.ambush_available());
}

#[test]
fn observation_classifies_once_then_reuses_only_unchanged_visibility() {
    let mut game = fixture(&[], &[invisible()]);
    spawn(&mut game, "fixture_perception_owner", at(1, 2, 3));
    let before = crate::diagnostics::work_counts();
    let first = game.observe(OWNER).unwrap();
    let cold = crate::diagnostics::work_counts();
    assert_eq!(first.visible_actors.len(), 2);
    assert_eq!(cold.observations - before.observations, 1);
    assert_eq!(cold.actor_candidates - before.actor_candidates, 3);
    assert_eq!(
        cold.perception_projections - before.perception_projections,
        1
    );
    assert_eq!(cold.actor_disclosures - before.actor_disclosures, 3);

    let repeated = game.observe(OWNER).unwrap();
    let warm = crate::diagnostics::work_counts();
    assert_eq!(repeated, first);
    assert_eq!(warm.observations - cold.observations, 1);
    assert_eq!(warm.actor_candidates, cold.actor_candidates);
    assert_eq!(warm.perception_projections, cold.perception_projections);
    assert_eq!(warm.actor_disclosures, cold.actor_disclosures);

    // A new actor invalidates the classification witness. The newcomer is
    // classified, and so is the invisible subject's anonymous contact, whose
    // body depends on the observer's reach; the observer and the other
    // creature, with unchanged visibility inputs, keep their classification.
    spawn(&mut game, "fixture_perception_owner", at(1, 3, 3));
    let before = crate::diagnostics::work_counts();
    let changed = game.observe(OWNER).unwrap();
    let after = crate::diagnostics::work_counts();
    assert_eq!(changed.visible_actors.len(), 3);
    assert_eq!(after.observations - before.observations, 1);
    assert_eq!(after.actor_candidates - before.actor_candidates, 4);
    assert_eq!(
        after.perception_projections - before.perception_projections,
        1
    );
    assert_eq!(after.actor_disclosures - before.actor_disclosures, 2);
    assert_eq!(
        after.actor_disclosures_reused - before.actor_disclosures_reused,
        2
    );
}

#[test]
fn anonymous_contact_discloses_only_individually_reachable_body_cells() {
    for (extension, blocked_corner) in [([1, 0, 0], false), ([0, 1, 0], true)] {
        let mut game = fixture(&[], &[invisible()]);
        game.set_body(
            SUBJECT,
            crate::BodySpec {
                cells: vec![[0, 0, 0], extension],
                ..Default::default()
            },
        )
        .unwrap();
        if blocked_corner {
            game.set_wall(at(1, 2, 3), true).unwrap();
        }
        let projected = |game: &Game| {
            game.observe(OWNER)
                .unwrap()
                .visible_actors
                .into_iter()
                .filter(|actor| actor.id == SUBJECT)
                .map(|actor| actor.location)
                .collect::<BTreeSet<_>>()
        };
        assert_eq!(projected(&game), BTreeSet::from([at(1, 3, 2)]));
        assert!(game
            .ability_plan_with_supplies(
                OWNER,
                &id("basic_melee"),
                AbilityInvocation::contact_target(SUBJECT),
                Default::default()
            )
            .is_ok());
        apply(&mut game, OWNER, "fixture_detection", 1000);
        assert_eq!(disclosure(&game, OWNER, SUBJECT), ActorDisclosure::Creature);
        assert_eq!(projected(&game).len(), 2);
    }
}

#[test]
fn anonymous_contact_allows_only_ordinary_basic_melee_in_its_own_domain() {
    let mut game = fixture(&[], &[invisible()]);
    assert_eq!(
        disclosure(&game, OWNER, SUBJECT),
        ActorDisclosure::AnonymousContact
    );
    for rejected in [
        attack(SUBJECT),
        action(
            "fixture_paid_melee",
            AbilityInvocation::contact_target(SUBJECT),
        ),
        action("fixture_sight", AbilityInvocation::contact_target(SUBJECT)),
        action("fixture_ally", AbilityInvocation::contact_target(SUBJECT)),
        action(
            "fixture_read_plan",
            AbilityInvocation::contact_target(SUBJECT),
        ),
        action("fixture_sight", AbilityInvocation::actor_target(SUBJECT)),
        action("fixture_ally", AbilityInvocation::actor_target(SUBJECT)),
        action(
            "fixture_read_plan",
            AbilityInvocation::actor_target(SUBJECT),
        ),
    ] {
        let before = game.clone();
        assert_eq!(
            game.admit_intention(OWNER, rejected, IntentionOrigin::Human),
            Err(GameError::Rule(RuleError::OutOfReach)),
        );
        assert_eq!(game, before);
    }
    assert!(game
        .capture_public_plan_observation(OWNER, SUBJECT)
        .is_none());
    let intention = start(&mut game, OWNER, contact(SUBJECT));
    let pending = game.preparation(OWNER).unwrap();
    assert_eq!(pending.origin_intention(), Some(intention));
    assert_eq!(
        pending.plan.as_ability().unwrap().invocation,
        AbilityInvocation::contact_target(SUBJECT)
    );
}

#[test]
fn anonymous_contacts_disclose_no_name_asset_affiliation_injury_or_private_plan() {
    let mut game = fixture(&[], &[invisible()]);
    let baseline = game.observe(OWNER).unwrap();
    let contact = baseline
        .visible_actors
        .iter()
        .find(|actor| actor.id == SUBJECT)
        .unwrap();
    assert_eq!(contact.disclosure, ActorDisclosure::AnonymousContact);
    assert!(contact.name.is_empty());
    assert_eq!(contact.asset, None);
    assert!(baseline.combat.as_ref().unwrap().actors.is_empty());

    crate::test_creatures::injure(&mut game, SUBJECT, 10).unwrap();
    {
        let mut actor = game.actors.get_mut(&SUBJECT).unwrap();
        let identity = &mut actor.combat.as_mut().unwrap().identity;
        identity.name = "a different secret name".into();
        identity.faction = "a different secret faction".into();
    }
    game.set_actor_asset(SUBJECT, Some("a_different_secret_asset".into()))
        .unwrap();
    assert_eq!(game.observe(OWNER).unwrap(), baseline);

    game.act(OWNER, Action::Wait).unwrap();
    game.actors.get_mut(&OWNER).unwrap().ready_at = 50;
    start(&mut game, SUBJECT, attack(OWNER));
    assert!(game.preparation(SUBJECT).is_some());
    assert!(game
        .capture_public_plan_observation(OWNER, SUBJECT)
        .is_none());
    assert!(game
        .observe(OWNER)
        .unwrap()
        .combat
        .unwrap()
        .actors
        .is_empty());
}

#[test]
fn apparent_objects_disclose_only_the_authored_object_appearance() {
    let mut game = fixture(&[], &[guise(), ambush()]);
    let baseline = game.observe(OWNER).unwrap();
    assert!(baseline.visible_actors.is_empty());
    assert_eq!(baseline.apparent_objects.len(), 1);
    assert_eq!(baseline.apparent_objects[0].appearance, appearance());
    assert!(baseline.combat.as_ref().unwrap().actors.is_empty());
    assert!(game
        .capture_public_plan_observation(OWNER, SUBJECT)
        .is_none());
    crate::test_creatures::injure(&mut game, SUBJECT, 10).unwrap();
    game.set_actor_asset(SUBJECT, Some("unrelated_private_asset".into()))
        .unwrap();
    assert_eq!(game.observe(OWNER).unwrap(), baseline);
}

#[test]
fn seeing_invisibility_neither_pierces_an_object_guise_nor_removes_invisibility_on_touch() {
    let mut game = fixture(
        &[PerceptionValue::SeeInvisible { enabled: true }],
        &[invisible(), guise(), ambush()],
    );
    initialize_unrecognized(&mut game, &[(OWNER, SUBJECT)]);
    assert_eq!(
        disclosure(&game, OWNER, SUBJECT),
        ActorDisclosure::ApparentObject
    );
    assert!(game
        .ability_plan(OWNER, &id("basic_melee"), SUBJECT)
        .is_err());
    assert!(game
        .capture_public_plan_observation(OWNER, SUBJECT)
        .is_none());
    game.act(
        OWNER,
        Action::TouchApparentObject {
            subject: SUBJECT,
            quantity: None,
        },
    )
    .unwrap();
    assert!(game.actor_perception(SUBJECT).unwrap().invisible);
    assert_eq!(
        disclosure(&game, OWNER, SUBJECT),
        ActorDisclosure::ApparentObject
    );
    assert_eq!(game.actors[&SUBJECT].guise.ambush, AmbushState::Available);
}

#[test]
fn a_paid_touch_without_readied_policy_keeps_guise_and_grants_no_loot() {
    for quantity in [None, Some(1)] {
        let mut game = fixture(&[], &[guise(), ambush()]);
        let witness = spawn(&mut game, "fixture_perception_owner", at(1, 2, 3));
        initialize_unrecognized(&mut game, &[(OWNER, SUBJECT), (witness, SUBJECT)]);
        assert_eq!(
            disclosure(&game, witness, SUBJECT),
            ActorDisclosure::ApparentObject
        );
        let rng = game.draws.clone();
        let items = game.items.clone();
        game.act(
            OWNER,
            Action::TouchApparentObject {
                subject: SUBJECT,
                quantity,
            },
        )
        .unwrap();
        assert_eq!(game.actors[&OWNER].ready_at, 50);
        assert_eq!(game.draws.clone(), rng);
        assert_eq!(
            game.items, items,
            "fake object cannot create or transfer loot"
        );
        for observer in [OWNER, witness] {
            let view = game.observe(observer).unwrap();
            assert!(view
                .apparent_objects
                .iter()
                .any(|object| object.subject == SUBJECT));
            assert!(!view
                .visible_actors
                .iter()
                .any(|actor| actor.id == SUBJECT && actor.disclosure == ActorDisclosure::Creature));
        }
        assert_eq!(game.actors[&SUBJECT].guise.ambush, AmbushState::Available);
    }
}

#[test]
fn zero_or_multiple_apparent_objects_are_rejected_without_time_or_reveal() {
    for quantity in [0, 2] {
        let mut game = fixture(&[], &[guise(), ambush()]);
        let before = game.clone();
        assert_eq!(
            game.admit_intention(
                OWNER,
                Action::TouchApparentObject {
                    subject: SUBJECT,
                    quantity: Some(quantity)
                },
                IntentionOrigin::Human,
            ),
            Err(GameError::InvalidQuantity),
        );
        assert_eq!(game, before);
    }
}

#[test]
fn ordinary_movement_into_a_guise_pays_for_contact_without_entering_or_attacking() {
    let mut game = fixture(&[], &[guise(), ambush()]);
    initialize_unrecognized(&mut game, &[(OWNER, SUBJECT)]);
    let health = game.health(SUBJECT);
    let rng = game.draws.clone();
    let outcome = game.act(OWNER, Action::Move(Direction::East)).unwrap();
    assert_eq!(outcome.kind, crate::OutcomeKind::Waited);
    assert_eq!(game.actors[&OWNER].location, at(1, 2, 2));
    assert_eq!(game.actors[&OWNER].ready_at, 125);
    assert_eq!(game.health(SUBJECT), health);
    assert_eq!(game.draws.clone(), rng);
    assert!(game.actors[&SUBJECT].guise.appearance().is_some());
    assert_eq!(game.actors[&SUBJECT].guise.ambush, AmbushState::Available);
    assert!(game.preparation(OWNER).is_none());
}

#[test]
fn queued_movement_contact_retains_its_destination_and_executes_after_restore() {
    let mut game = fixture(&[], &[guise(), ambush()]);
    initialize_unrecognized(&mut game, &[(OWNER, SUBJECT)]);
    let rng = game.draws.clone();
    let intention = game
        .admit_intention(OWNER, Action::Move(Direction::East), IntentionOrigin::Human)
        .unwrap();
    assert_eq!(
        game.pending_intention(OWNER)
            .unwrap()
            .movement_context
            .unwrap()
            .destination(),
        at(1, 3, 2)
    );
    assert_eq!(game.tick(), 0);
    assert!(game.actors[&SUBJECT].guise.appearance().is_some());
    let mut restored = restore(&game);
    let execution = restored.execute_next_intention().unwrap();
    assert_eq!(execution.intention.id, intention);
    assert_eq!(execution.outcome.unwrap().kind, crate::OutcomeKind::Waited);
    assert_eq!(restored.actors[&OWNER].location, at(1, 2, 2));
    assert_eq!(restored.actors[&OWNER].ready_at, 125);
    assert_eq!(restored.draws.clone(), rng);
    assert!(restored.actors[&SUBJECT].guise.appearance().is_some());
}

fn configure_guise_ai(game: &mut Game, known_foe: bool) {
    use std::collections::{BTreeMap, BTreeSet};
    game.configure_run(
        OWNER,
        BTreeSet::from([OWNER]),
        if known_foe {
            BTreeMap::from([(
                "private affiliation".into(),
                BTreeSet::from(["private affiliation".into()]),
            )])
        } else {
            BTreeMap::new()
        },
    )
    .unwrap();
    game.configure_ai(SUBJECT, crate::ai::AiProfile::default())
        .unwrap();
}

#[test]
fn intact_guise_ai_stays_stationary_without_an_adjacent_known_foe() {
    for (has_ambush, invisible_foe, known_foe, distant) in [
        (false, false, true, false),
        (true, false, false, false),
        (true, true, true, false),
        (true, false, true, true),
    ] {
        let mut values = vec![
            guise(),
            PerceptionValue::ReadiedTouchAmbush { enabled: true },
        ];
        if has_ambush {
            values.push(ambush());
        }
        let owner_values = if invisible_foe {
            vec![invisible()]
        } else {
            vec![]
        };
        let mut game = fixture(&owner_values, &values);
        if distant {
            game.teleport(OWNER, at(1, 7, 2)).unwrap();
        }
        configure_guise_ai(&mut game, known_foe);
        let before = game.clone();
        let decision = game.choose_ai(SUBJECT).unwrap();
        assert_eq!(decision.action, Action::Wait);
        assert!(decision.plan.is_none());
        assert_eq!(game, before);
        game.act(OWNER, Action::Wait).unwrap();
        let intention = game.admit_ai_intention(SUBJECT).unwrap();
        let execution = game.execute_next_intention().unwrap();
        assert_eq!(execution.intention.id, intention);
        assert_eq!(execution.action, Some(Action::Wait));
        execution.outcome.unwrap();
        assert_eq!(game.actors[&SUBJECT].location, at(1, 3, 2));
        assert!(game.actors[&SUBJECT].guise.appearance().is_some());
    }
}

#[test]
fn adjacent_known_foe_does_not_trigger_disguised_ai_or_spend_ambush() {
    let mut game = fixture(
        &[],
        &[
            guise(),
            ambush(),
            PerceptionValue::ReadiedTouchAmbush { enabled: true },
        ],
    );
    configure_guise_ai(&mut game, true);
    let before = game.clone();
    let decision = game.choose_ai(SUBJECT).unwrap();
    assert_eq!(decision.action, Action::Wait);
    assert!(decision.plan.is_none());
    assert_eq!(game, before, "preview cannot consume the lifetime claim");
    game.act(OWNER, Action::Wait).unwrap();
    game.actors.get_mut(&OWNER).unwrap().ready_at = 50;
    game.admit_ai_intention(SUBJECT).unwrap();
    game.execute_next_intention().unwrap().outcome.unwrap();
    assert!(game.preparation(SUBJECT).is_none());
    assert!(game.actors[&SUBJECT].guise.appearance().is_some());
    assert_eq!(game.actors[&SUBJECT].guise.ambush, AmbushState::Available);
}

#[test]
fn search_pays_one_hundred_ticks_and_privately_checks_only_physical_guises() {
    let mut game = fixture(&[], &[guise(), ambush()]);
    let diagonal = spawn(&mut game, "fixture_perception_subject", at(1, 3, 3));
    let distant = spawn(&mut game, "fixture_perception_subject", at(1, 6, 2));
    let landing = at(2, 2, 2);
    let stair = spawn(&mut game, "fixture_perception_subject", landing);
    game.register_named_anchors(
        landing.region,
        std::collections::BTreeMap::from([("landing".into(), landing.position)]),
    )
    .unwrap();
    game.connect_named_stair(
        at(1, 2, 2),
        Direction::Up,
        tor_world::NamedAnchor {
            region: landing.region,
            name: "landing".into(),
        },
    )
    .unwrap();
    initialize_unrecognized(
        &mut game,
        &[(OWNER, SUBJECT), (OWNER, diagonal), (OWNER, distant)],
    );
    let plan = game
        .ability_plan(OWNER, &id("fixture_search"), OWNER)
        .unwrap();
    assert_eq!((plan.preparation(), plan.recovery()), (50, 50));
    assert!(plan.as_ability().unwrap().strikes[0].check.is_none());
    let mut rng = game.draw_stream(ActorId(1));
    let crate::abilities::PlannedEffect::SearchAdjacentGuises { check } =
        plan.as_ability().unwrap().strikes[0].on_success[0]
    else {
        panic!("search effect")
    };
    let sampled = check.sample(&mut rng);
    start(
        &mut game,
        OWNER,
        action("fixture_search", AbilityInvocation::actor_target(OWNER)),
    );
    assert!(game.actors[&SUBJECT].guise.appearance().is_some());
    game.tick = 50;
    game.resolve_preparations().unwrap();
    assert_eq!(game.actors[&OWNER].ready_at, 100);
    assert_eq!(
        game.draw_stream(ActorId(1)),
        rng,
        "one paid discovery sample covers every candidate distance"
    );
    for (actor, distance) in [(SUBJECT, 1), (diagonal, 1), (distant, 4)] {
        assert!(game.actors[&actor].guise.appearance().is_some());
        assert!(game.actors[&actor].guise.ambush_available());
        assert_eq!(
            game.guise_known(OWNER, actor),
            sampled.at(distance) >= game.actors[&actor].guise.concealment_total().unwrap()
        );
    }
    assert!(
        !game.guise_known(OWNER, stair),
        "abstract landing cannot grant eye discovery"
    );
    assert!(game.actors[&stair].guise.appearance().is_some());
}

#[test]
fn a_prearmed_ambush_enters_on_the_first_legitimate_guise_acquisition() {
    let mut game = fixture(&[ambush()], &[]);
    assert!(!game.actors[&OWNER].guise.ambush_available());
    assert!(game.actors[&OWNER].guise.appearance().is_none());
    apply(&mut game, OWNER, "fixture_guise", 1000);
    assert_eq!(game.actors[&OWNER].guise.appearance(), Some(&appearance()));
    assert!(game.actors[&OWNER].guise.ambush_available());
    assert!(game
        .ability_plan(OWNER, &id("basic_melee"), SUBJECT)
        .unwrap()
        .as_ability()
        .unwrap()
        .ambush
        .is_some());
    let restored = restore(&game);
    assert_eq!(restored, game);
    assert!(restored.actors[&OWNER].guise.ambush_available());
}

#[test]
fn ambush_adds_exactly_one_edge_to_the_first_outgoing_primary_and_nothing_else() {
    let game = fixture_with(&[guise(), ambush()], &[], |_, owner, _| {
        let mut first = owner.melee.strikes()[0].clone();
        first.riders.push(crate::rules::RiderDef {
            cancellable: false,
            trigger: crate::rules::RiderTrigger::Success,
            condition: None,
            check: Some(crate::rules::RiderCheckDef {
                skill: crate::rules::SkillSelector::SelectedWeapon,
                defense: crate::rules::DefenseKind::Physical,
            }),
            effects: vec![],
            descriptors: vec![],
        });
        let mut second = first.clone();
        second.offset = 20;
        owner.melee = crate::attacks::NaturalAttack::new(
            owner.melee.skill(),
            owner.melee.bonus(),
            owner.melee.wind_up(),
            owner.melee.recovery(),
            vec![first, second],
        )
        .unwrap();
    });
    let before = game.clone();
    let plan = game
        .ability_plan(OWNER, &id("basic_melee"), SUBJECT)
        .unwrap();
    assert_eq!(game, before, "preview cannot reserve an ambush");
    let mut revealed = game;
    revealed.reveal_guise(OWNER).unwrap();
    let ordinary = revealed
        .ability_plan(OWNER, &id("basic_melee"), SUBJECT)
        .unwrap();
    let mut strikes = plan.as_ability().unwrap().strikes.clone();
    assert_eq!(strikes.len(), 2);
    strikes[0].check.as_mut().unwrap().edge -= 1;
    assert_eq!(strikes, ordinary.as_ability().unwrap().strikes);
    assert!(plan.as_ability().unwrap().ambush.is_some());
    assert!(ordinary.as_ability().unwrap().ambush.is_none());
}

#[test]
fn ambush_preparation_requires_an_issued_queue_owner_and_rejects_direct_action_atomically() {
    let mut game = fixture(&[guise(), ambush()], &[]);
    let before = game.clone();
    assert_eq!(
        game.act(OWNER, attack(SUBJECT)),
        Err(GameError::Schedule(crate::ScheduleError::InvalidIntention)),
    );
    assert_eq!(game, before);
    let origin = start(&mut game, OWNER, attack(SUBJECT));
    assert_eq!(
        game.actors[&OWNER].guise.ambush,
        AmbushState::Reserved { origin }
    );
    assert_eq!(
        game.preparation(OWNER).unwrap().origin_intention(),
        Some(origin)
    );
}

#[test]
fn paused_ambush_keeps_the_original_owner_and_frozen_check_through_reveal_and_restore() {
    let mut game = fixture(&[guise(), ambush()], &[]);
    game.actors.get_mut(&SUBJECT).unwrap().ready_at = 50;
    let origin = start(&mut game, OWNER, attack(SUBJECT));
    let frozen = game.preparation(OWNER).unwrap().plan.clone();
    game.pause_preparation(OWNER).unwrap();
    let remaining = game.preparation(OWNER).unwrap().remaining;
    assert!(remaining > 0 && remaining < frozen.preparation());
    game.reveal_guise(OWNER).unwrap();
    assert_eq!(game.preparation(OWNER).unwrap().plan, frozen);
    assert_eq!(
        game.actors[&OWNER].guise.ambush,
        AmbushState::Reserved { origin }
    );
    let mut restored = restore(&game);
    assert_eq!(restored, game);
    restored.resume_intention(OWNER, origin).unwrap();
    let queued = restore(&restored);
    assert_eq!(queued.pending_intention(OWNER).unwrap().id, origin);
    assert_eq!(queued.preparation(OWNER).unwrap().plan, frozen);
    assert_eq!(queued.preparation(OWNER).unwrap().remaining, remaining);
    restored.execute_next_intention().unwrap().outcome.unwrap();
    if let Some(pending) = restored.preparation(OWNER) {
        assert_eq!(pending.origin_intention(), Some(origin));
        assert_eq!(pending.plan, frozen);
    } else {
        assert!(restored.combat_events().iter().any(|event| matches!(event,
            CombatEvent::Resolved { outcome, .. } if outcome.intention == Some(origin))));
    }
}

#[test]
fn losing_the_source_during_preparation_preserves_only_the_already_owned_ambush() {
    let mut game = fixture(&[guise(), ambush()], &[]);
    let origin = start(&mut game, OWNER, attack(SUBJECT));
    let frozen = game.preparation(OWNER).unwrap().plan.clone();
    apply(&mut game, OWNER, "fixture_suppression", 1000);
    assert!(!game.actor_perception(OWNER).unwrap().ambush_from_guise);
    assert!(game.actor_perception(OWNER).unwrap().object_guise.is_none());
    assert_eq!(game.preparation(OWNER).unwrap().plan, frozen);
    assert_eq!(
        game.actors[&OWNER].guise.ambush,
        AmbushState::Reserved { origin }
    );
    let mut restored = restore(&game);
    assert_eq!(restored, game);
    let due = {
        let pending = restored.preparation(OWNER).unwrap();
        pending.started + pending.remaining
    };
    restored.tick = due;
    restored.resolve_preparations().unwrap();
    assert_eq!(restored.actors[&OWNER].guise.ambush, AmbushState::Spent);
    assert!(restored.combat_events().iter().any(|event| matches!(event,
        CombatEvent::Resolved { outcome, .. } if outcome.intention == Some(origin))));
}

#[test]
fn ambush_respects_the_three_die_check_cap_without_spilling_into_damage() {
    let mut ambushed = fixture_with(&[guise(), ambush()], &[], |_, owner, _| {
        owner
            .modifiers
            .push(crate::test_creatures::add(crate::rules::Stat::CheckEdge, 3));
        let component = crate::damage::DamageComponent::rolled(
            crate::combat::DamageType::Impact,
            None,
            crate::dice::DicePool::new(1, 4, 0).unwrap(),
        );
        let primary = component.key();
        owner.melee = crate::attacks::NaturalAttack::from_melee(
            crate::attacks::MeleeAttack::new(
                crate::attributes::Skill::HeavyWeaponry,
                100,
                60,
                40,
                crate::damage::DamageSpec::new(vec![component], Some(primary)).unwrap(),
            )
            .unwrap(),
        )
        .unwrap();
    });
    // Both sides own identical initial passive work before one loses its guise.
    ambushed.initialize_discovery().unwrap();
    let health_before = ambushed.health(SUBJECT).unwrap().0;
    let mut ordinary = ambushed.clone();
    ordinary.reveal_guise(OWNER).unwrap();
    for (game, edge) in [(&mut ordinary, 3), (&mut ambushed, 4)] {
        start(game, OWNER, attack(SUBJECT));
        let pending = game.preparation(OWNER).unwrap();
        assert_eq!(
            pending.plan.as_ability().unwrap().strikes[0]
                .check
                .as_ref()
                .unwrap()
                .edge,
            edge
        );
        game.tick = pending.started + pending.remaining;
        game.resolve_preparations().unwrap();
    }
    assert_eq!(ambushed.draws.clone(), ordinary.draws.clone());
    assert_eq!(ambushed.health(SUBJECT), ordinary.health(SUBJECT));
    assert!(ambushed.health(SUBJECT).unwrap().0 < health_before);
    assert_eq!(ambushed.combat_events(), ordinary.combat_events());
    assert_eq!(ambushed.actors[&OWNER].guise.ambush, AmbushState::Spent);
}

#[test]
fn cancelling_a_reserved_ambush_spends_it_permanently() {
    let mut game = fixture(&[guise(), ambush()], &[]);
    let origin = start(&mut game, OWNER, attack(SUBJECT));
    game.cancel_intention(OWNER, origin).unwrap();
    assert!(game.preparation(OWNER).is_none());
    assert_eq!(game.actors[&OWNER].guise.ambush, AmbushState::Spent);
    apply(&mut game, OWNER, "fixture_guise", 1000);
    apply(&mut game, OWNER, "fixture_ambush", 1000);
    assert!(game.actors[&OWNER].guise.appearance().is_none());
    assert!(!game.actors[&OWNER].guise.ambush_available());
}

#[test]
fn a_missed_first_strike_spends_the_ambush_without_rearming() {
    let mut game = fixture_with(&[guise(), ambush()], &[], |_, owner, _| {
        owner.melee =
            crate::test_creatures::natural_melee(-100, 60, crate::combat::DamageType::Impact, 4);
    });
    let origin = start(&mut game, OWNER, attack(SUBJECT));
    let due = {
        let pending = game.preparation(OWNER).unwrap();
        pending.started + pending.remaining
    };
    game.tick = due;
    game.resolve_preparations().unwrap();
    assert!(game.combat_events().iter().any(|event| matches!(event,
        CombatEvent::Resolved { outcome, .. } if outcome.intention == Some(origin) && outcome.result == OutcomeStatus::Miss)));
    assert_eq!(game.actors[&OWNER].guise.ambush, AmbushState::Spent);
    assert!(!game.actors[&OWNER].guise.ambush_available());
    assert!(game
        .ability_plan(OWNER, &id("basic_melee"), SUBJECT)
        .unwrap()
        .as_ability()
        .unwrap()
        .ambush
        .is_none());
}

#[test]
fn source_loss_and_regrant_cannot_reenter_the_original_guise_or_rearm_ambush() {
    let mut game = fixture(&[guise(), ambush()], &[]);
    apply(&mut game, OWNER, "fixture_suppression", 1);
    assert!(game.actors[&OWNER].guise.appearance().is_none());
    assert_eq!(game.actors[&OWNER].guise.ambush, AmbushState::Spent);
    game.act(OWNER, Action::Wait).unwrap();
    game.act(SUBJECT, Action::Wait).unwrap();
    assert!(game.actor_perception(OWNER).unwrap().object_guise.is_some());
    assert!(game.actor_perception(OWNER).unwrap().ambush_from_guise);
    assert!(game.actors[&OWNER].guise.appearance().is_none());
    assert!(!game.actors[&OWNER].guise.ambush_available());
    assert_eq!(restore(&game), game);
}

#[test]
fn death_retires_the_reserved_claim_and_new_incarnations_get_their_own_lifetime() {
    let mut game = fixture(&[guise(), ambush()], &[]);
    start(&mut game, OWNER, attack(SUBJECT));
    crate::test_creatures::injure(&mut game, OWNER, 10000).unwrap();
    assert!(game.preparation(OWNER).is_none());
    assert_eq!(game.actors[&OWNER].guise.ambush, AmbushState::Spent);
    let replacement = spawn(&mut game, "fixture_perception_owner", at(1, 2, 2));
    assert!(replacement.0 > SUBJECT.0);
    assert_ne!(replacement, OWNER);
    assert!(game.actors[&replacement].guise.ambush_available());
    assert_eq!(restore(&game), game);
}

#[test]
fn incoming_and_outgoing_contact_attacks_never_remove_invisibility() {
    let mut game = fixture(&[], &[invisible()]);
    start(&mut game, OWNER, contact(SUBJECT));
    game.tick = 60;
    game.resolve_preparations().unwrap();
    assert!(game.actor_perception(SUBJECT).unwrap().invisible);
    assert_eq!(
        disclosure(&game, OWNER, SUBJECT),
        ActorDisclosure::AnonymousContact
    );
    start(&mut game, SUBJECT, attack(OWNER));
    let due = {
        let pending = game.preparation(SUBJECT).unwrap();
        pending.started + pending.remaining
    };
    game.tick = due;
    game.resolve_preparations().unwrap();
    assert!(game.actor_perception(SUBJECT).unwrap().invisible);
    assert_eq!(
        disclosure(&game, OWNER, SUBJECT),
        ActorDisclosure::AnonymousContact
    );
}

#[test]
fn invisible_contact_does_not_allow_attacks_or_movement_through_a_wall() {
    let mut game = fixture(&[], &[invisible()]);
    game.teleport(SUBJECT, at(1, 4, 2)).unwrap();
    game.set_wall(at(1, 3, 2), true).unwrap();
    let before = game.clone();
    assert!(game
        .admit_intention(OWNER, contact(SUBJECT), IntentionOrigin::Human)
        .is_err());
    assert!(game.act(OWNER, Action::Move(Direction::East)).is_err());
    assert_eq!(game, before);
    assert_eq!(game.actors[&OWNER].location, at(1, 2, 2));
    assert!(game.actor_perception(SUBJECT).unwrap().invisible);
}

fn corpse_fixture(lit: bool) -> (Game, crate::ItemId) {
    let mut game = fixture(&[], &[invisible()]);
    game.set_cell_light(at(1, 3, 2), lit).unwrap();
    assert_eq!(
        disclosure(&game, OWNER, SUBJECT),
        ActorDisclosure::AnonymousContact
    );
    crate::test_creatures::injure(&mut game, SUBJECT, 10000).unwrap();
    let corpse = game
        .items
        .iter()
        .find_map(|(id, item)| {
            item.corpse
                .as_ref()
                .is_some_and(|appearance| appearance.actor == SUBJECT)
                .then_some(*id)
        })
        .unwrap();
    (game, corpse)
}

#[test]
fn an_invisible_living_creature_leaves_an_identified_corpse_in_current_light() {
    let (game, corpse) = corpse_fixture(true);
    let view = game.observe(OWNER).unwrap();
    assert!(view.visible_actors.iter().all(|actor| actor.id != SUBJECT));
    let item = view
        .ground_items
        .iter()
        .find(|item| item.id == corpse)
        .unwrap();
    assert!(item.identified);
    assert_eq!(item.name, "private creature 2 corpse");
    assert_eq!(item.appearance, "private creature 2 corpse");
    let source = item.corpse.as_ref().unwrap();
    assert_eq!(source.actor, SUBJECT);
    assert_eq!(source.asset.as_deref(), Some("private_creature_asset"));
}

#[test]
fn a_dark_tactile_corpse_discloses_no_name_appearance_asset_or_source_identity() {
    let (game, corpse) = corpse_fixture(false);
    let view = game.observe(OWNER).unwrap();
    let item = view
        .ground_items
        .iter()
        .find(|item| item.id == corpse)
        .unwrap();
    assert_eq!(item.class, crate::ItemClass::Corpse);
    assert!(!item.identified);
    assert_eq!(item.identity.as_str(), "item.corpse.unknown");
    assert!(!item.name.is_empty() && !item.appearance.is_empty());
    assert!(!item.name.contains("private"));
    assert!(!item.appearance.contains("private"));
    assert!(!item.description.contains("private"));
    assert_eq!(item.asset, None);
    assert_eq!(
        item.corpse, None,
        "no incarnation or visual seed source through touch"
    );
}

#[test]
fn taking_a_dark_corpse_allows_ordinary_carried_identification() {
    let (mut game, corpse) = corpse_fixture(false);
    game.act(OWNER, Action::Move(Direction::East)).unwrap();
    game.act(
        OWNER,
        Action::Take {
            item: corpse,
            quantity: None,
        },
    )
    .unwrap();
    let view = game.observe(OWNER).unwrap();
    let item = view
        .inventory
        .iter()
        .find(|item| item.id == corpse)
        .unwrap();
    assert!(item.identified);
    assert_eq!(item.name, "private creature 2 corpse");
    assert_eq!(item.appearance, "private creature 2 corpse");
    assert_eq!(item.corpse.as_ref().unwrap().actor, SUBJECT);
    assert_eq!(
        item.corpse.as_ref().unwrap().asset.as_deref(),
        Some("private_creature_asset")
    );
    assert!(view.ground_items.iter().all(|item| item.id != corpse));
    assert_eq!(restore(&game), game);
}

#[test]
fn rewind_restores_the_original_guise_boundary_without_resetting_the_later_boundary() {
    let mut game = fixture(&[], &[guise(), ambush()]);
    let mut shared = crate::checkpoint::SharedState::default();
    let before = game.checkpoint(&mut shared);
    game.teleport(SUBJECT, at(1, 4, 2)).unwrap();
    let after = game.checkpoint(&mut shared);
    let shared = serde_json::from_slice(&serde_json::to_vec(&shared).unwrap()).unwrap();
    let mut restore = crate::checkpoint::RestoreContext::new(&shared, game.content().clone());
    restore.bind_spatial_roots(&[&before, &after]).unwrap();
    let earlier = restore.restore(before).unwrap();
    let later = restore.restore(after).unwrap();
    assert_eq!(
        disclosure(&earlier, OWNER, SUBJECT),
        ActorDisclosure::ApparentObject
    );
    assert!(earlier.actors[&SUBJECT].guise.ambush_available());
    assert_eq!(
        disclosure(&later, OWNER, SUBJECT),
        ActorDisclosure::Creature
    );
    assert_eq!(later.actors[&SUBJECT].guise.ambush, AmbushState::Spent);
    assert_eq!(later, game);
}

fn forged_checkpoint(
    game: &Game,
    actor: ActorId,
    edit: impl FnOnce(&mut serde_json::Value),
) -> Result<Game, crate::checkpoint::PersistError> {
    let mut shared = crate::checkpoint::SharedState::default();
    let snapshot = game.checkpoint(&mut shared);
    let snapshot_json = serde_json::to_value(&snapshot).unwrap();
    let pool = snapshot_json["actors"].as_u64().unwrap() as usize;
    let mut shared_json = serde_json::to_value(&shared).unwrap();
    edit(crate::checkpoint_fixture::actor_mut(
        &mut shared_json,
        pool,
        &actor.0.to_string(),
    ));
    let shared = serde_json::from_value(shared_json).unwrap();
    Game::restore_checkpoint(snapshot, &shared, game.content().clone())
}

#[test]
fn restore_rejects_a_reserved_ambush_claim_owned_by_another_issued_intention() {
    let mut game = fixture(&[guise(), ambush()], &[]);
    let owner = start(&mut game, OWNER, attack(SUBJECT));
    let unrelated = game
        .admit_intention(SUBJECT, Action::Wait, IntentionOrigin::Human)
        .unwrap();
    assert_ne!(owner, unrelated);
    let result = forged_checkpoint(&game, OWNER, |actor| {
        actor["guise"]["ambush"]["origin"] = serde_json::json!(unrelated);
    });
    assert!(
        result.is_err(),
        "a reserved claim must have its exact original owner"
    );
}

#[test]
fn restore_rejects_a_live_guise_or_available_ambush_without_its_authored_source() {
    let game = fixture(&[], &[]);
    let result = forged_checkpoint(&game, SUBJECT, |actor| {
        actor["guise"] = serde_json::json!({
            "entered":true,"concealment_total":10,"appearance":appearance(),"ambush":{"state":"available"}
        });
    });
    assert!(
        result.is_err(),
        "restore must not invent current guise or ambush grants"
    );
}

#[test]
fn saved_guise_and_ambush_records_reject_noncanonical_shapes_and_invalid_owners() {
    for invalid in [
        serde_json::json!([true, null, {"state":"spent"}]),
        serde_json::json!({"entered":true,"concealment_total":10,"ambush":{"state":"spent"}}),
        serde_json::json!({"entered":false,"concealment_total":null,"appearance":appearance(),"ambush":{"state":"unacquired"}}),
        serde_json::json!({"entered":true,"concealment_total":10,"appearance":null,"ambush":{"state":"available"}}),
        serde_json::json!({"entered":true,"concealment_total":10,"appearance":null,"ambush":{"state":"reserved","origin":0}}),
        serde_json::json!({"entered":true,"concealment_total":10,"appearance":null,"ambush":{"state":"reserved","origin":u64::MAX}}),
        serde_json::json!({"entered":true,"concealment_total":10,"appearance":null,"ambush":{"state":"spent","origin":1}}),
        serde_json::json!({"entered":true,"concealment_total":10,"appearance":null,"ambush":{"state":"spent"},"reset":true}),
    ] {
        assert!(serde_json::from_value::<GuiseState>(invalid).is_err());
    }
    for state in [
        GuiseState::default(),
        GuiseState {
            entered: true,
            concealment_total: Some(10),
            appearance: None,
            ambush: AmbushState::Reserved {
                origin: crate::IntentionId(1),
            },
        },
    ] {
        let restored: GuiseState =
            serde_json::from_slice(&serde_json::to_vec(&state).unwrap()).unwrap();
        assert_eq!(restored, state);
    }
}

#[test]
fn item_preparation_keeps_known_threat_reference_domains_separate() {
    for initially_detected in [false, true] {
        let mut game = fixture(&[], &[invisible()]);
        game.configure_run(
            OWNER,
            [OWNER].into(),
            [(
                "private affiliation".into(),
                ["private affiliation".into()].into(),
            )]
            .into(),
        )
        .unwrap();
        if initially_detected {
            apply(&mut game, OWNER, "fixture_detection", 1000);
        }
        // This fixture supplies a personally established contact hostility. The
        // event/provocation contract separately owns acquiring that knowledge.
        game.actors.get_mut(&OWNER).unwrap().behavior.engagement =
            Some(crate::behavior::Engagement {
                target: SUBJECT,
                reference: if initially_detected {
                    ActorReferenceKind::Creature
                } else {
                    ActorReferenceKind::Contact
                },
                location: at(1, 3, 2),
                last_seen: 0,
            });
        let mut potion = crate::ItemSpec::ordinary(
            "item.test.ordinary-potion".parse().unwrap(),
            "ordinary potion".into(),
        );
        potion.class = crate::ItemClass::Potion;
        potion.consumable = Some(crate::ConsumableSpec {
            descriptors: vec![],
            discovery: crate::ItemDiscovery::SelfEffect,
            effects: vec![crate::rules::Effect::Heal {
                amount: crate::rules::AmountExpr::Fixed { amount: 1 },
            }],
        });
        game.place_item_stack(50, at(1, 2, 2), Some(OWNER), 1, potion)
            .unwrap();
        start(
            &mut game,
            OWNER,
            Action::Drink {
                item: crate::ItemId(50),
            },
        );
        assert!(game.preparation(OWNER).unwrap().active);
        let mut same_domain = restore(&game);
        same_domain.resolve_preparations().unwrap();
        assert!(
            same_domain.preparation(OWNER).unwrap().active,
            "same-domain known threat must not interrupt again"
        );
        if initially_detected {
            // Losing the capability, unlike losing the light, makes it unnamed again.
            assert!(game
                .remove_condition(
                    OWNER,
                    &crate::content_ids::ConditionId::new("fixture_detection").unwrap()
                )
                .unwrap());
            game.actors
                .get_mut(&OWNER)
                .unwrap()
                .behavior
                .engagement
                .as_mut()
                .unwrap()
                .reference = ActorReferenceKind::Contact;
        } else {
            apply(&mut game, OWNER, "fixture_detection", 1000);
        }
        game.resolve_preparations().unwrap();
        // This internal resolution fixture owns the same final publication step
        // as the public action transaction before checkpointing the interruption.
        game.seal_participant_events().unwrap();
        assert!(
            !game.preparation(OWNER).unwrap().active,
            "a new disclosure domain is not the prior known threat"
        );
        assert_eq!(
            restore(&game),
            game,
            "historical domain remains valid after current senses change"
        );
    }
}

#[path = "contact_tests.rs"]
mod contact_topology_contracts;

#[test]
fn one_observation_builds_each_projection_location_index_once() {
    let game = fixture(&[], &[invisible()]);
    // This is the cold-index contract; warm reuse has an independent owner.
    game.scene(OWNER).unwrap();
    let (scene, sight) = game.scene_snapshot(OWNER).unwrap();
    assert!(!scene.is_empty());
    assert!(!sight.is_empty());
    let original = game.clone();
    let before = crate::diagnostics::work_counts();
    let view = game.observe(OWNER).unwrap();
    let after = crate::diagnostics::work_counts();
    assert_eq!(after.observations - before.observations, 1);
    assert_eq!(
        after.perception_projections - before.perception_projections,
        1
    );
    assert_eq!(
        after.projection_location_indexes - before.projection_location_indexes,
        2,
        "one disclosed-location index and one distinct eye-location index"
    );
    assert_eq!(
        after.projection_location_cells - before.projection_location_cells,
        scene.len() + sight.len()
    );
    let contact = view
        .visible_actors
        .iter()
        .find(|actor| actor.id == SUBJECT)
        .unwrap();
    assert_eq!(contact.disclosure, ActorDisclosure::AnonymousContact);
    assert!(contact.name.is_empty());
    assert_eq!(contact.asset, None);
    assert!(view.combat.unwrap().actors.is_empty());
    assert_eq!(game, original);
}

#[test]
fn reused_projection_indexes_preserve_independent_disclosure_boundaries() {
    let cases = [
        (vec![], vec![], ActorDisclosure::Creature),
        (vec![], vec![invisible()], ActorDisclosure::AnonymousContact),
        (
            vec![PerceptionValue::SeeInvisible { enabled: true }],
            vec![invisible()],
            ActorDisclosure::Creature,
        ),
        (
            vec![
                PerceptionValue::SeeInvisible { enabled: true },
                PerceptionValue::Sight { enabled: false },
            ],
            vec![invisible()],
            ActorDisclosure::Creature,
        ),
        (vec![], vec![guise()], ActorDisclosure::ApparentObject),
    ];
    for (owner, subject, expected) in cases {
        let mut game = fixture(&owner, &subject);
        let (scene, _) = game.scene_snapshot(OWNER).unwrap();
        // This independently enumerates the subject's body and scans the scene,
        // rather than using the entity-projection location index under test.
        assert_eq!(
            game.actor_disclosure_in_scene(OWNER, SUBJECT, &scene)
                .unwrap(),
            expected
        );
        let original = game.clone();
        let view = game.observe(OWNER).unwrap();
        let actors: Vec<_> = view
            .visible_actors
            .iter()
            .filter(|row| row.id == SUBJECT)
            .collect();
        match expected {
            ActorDisclosure::Creature => {
                assert_eq!(actors.len(), 1);
                assert_eq!(actors[0].disclosure, expected);
                assert_eq!(actors[0].name, "private creature 2");
                assert_eq!(actors[0].asset.as_deref(), Some("private_creature_asset"));
            }
            ActorDisclosure::AnonymousContact => {
                assert_eq!(actors.len(), 1);
                assert_eq!(actors[0].disclosure, expected);
                assert!(actors[0].name.is_empty());
                assert_eq!(actors[0].asset, None);
                assert!(view.combat.as_ref().unwrap().actors.is_empty());
            }
            ActorDisclosure::ApparentObject => {
                assert!(actors.is_empty());
                assert_eq!(view.apparent_objects.len(), 1);
                assert_eq!(view.apparent_objects[0].appearance, appearance());
                assert!(view.combat.as_ref().unwrap().actors.is_empty());
            }
            ActorDisclosure::Hidden => unreachable!("hidden contrast follows"),
        }
        assert_eq!(game, original);
        game.teleport(SUBJECT, at(2, 3, 2)).unwrap();
        let hidden = game.observe(OWNER).unwrap();
        assert!(hidden.visible_actors.iter().all(|row| row.id != SUBJECT));
        assert!(hidden.apparent_objects.is_empty());
        assert!(hidden.combat.unwrap().actors.is_empty());
    }
}

#[test]
fn reused_projection_indexes_keep_rotated_portal_sight_distinct_from_stair_disclosure() {
    let mut game = fixture(
        &[PerceptionValue::SeeInvisible { enabled: true }],
        &[invisible()],
    );
    let landing = at(2, 2, 2);
    game.teleport(SUBJECT, landing).unwrap();
    game.register_named_anchors(
        landing.region,
        BTreeMap::from([("landing".into(), landing.position)]),
    )
    .unwrap();
    game.connect_named_stair(
        at(1, 2, 2),
        Direction::Up,
        tor_world::NamedAnchor {
            region: landing.region,
            name: "landing".into(),
        },
    )
    .unwrap();
    let (scene, sight) = game.scene_snapshot(OWNER).unwrap();
    assert!(scene
        .iter()
        .any(|cell| cell.location == landing && !cell.physical));
    assert!(!sight.iter().any(|cell| cell.location == landing));
    let view = game.observe(OWNER).unwrap();
    assert!(view.visible_actors.iter().all(|row| row.id != SUBJECT));
    assert!(view.combat.unwrap().actors.is_empty());
    assert_eq!(
        game.actor_disclosure_in_scene(OWNER, SUBJECT, &scene)
            .unwrap(),
        ActorDisclosure::Hidden
    );

    // Unlike the abstract stair, a physical portal must leave a region boundary.
    let portal = at(1, 8, 2);
    game.teleport(OWNER, portal).unwrap();
    game.connect(
        tor_world::Passage {
            from: portal,
            to: landing,
            direction: Direction::East,
        },
        1,
    )
    .unwrap();
    let (scene, sight) = game.scene_snapshot(OWNER).unwrap();
    assert!(sight
        .iter()
        .any(|cell| cell.location == landing && cell.rotation == 1));
    assert_eq!(
        game.actor_disclosure_in_scene(OWNER, SUBJECT, &scene)
            .unwrap(),
        ActorDisclosure::Creature
    );
    let original = game.clone();
    let view = game.observe(OWNER).unwrap();
    let subject = view
        .visible_actors
        .iter()
        .find(|row| row.id == SUBJECT)
        .unwrap();
    assert_eq!(subject.disclosure, ActorDisclosure::Creature);
    assert_eq!(subject.name, "private creature 2");
    assert_eq!(subject.asset.as_deref(), Some("private_creature_asset"));
    assert_eq!(game, original);
}

#[test]
fn corpse_knowledge_is_persona_scoped_and_persists_without_cross_group_disclosure() {
    let (mut game, first) = corpse_fixture(false);
    let original = game.items[&first].clone();
    let at = match original.location {
        crate::ItemLocation::Ground(at) => at,
        _ => unreachable!(),
    };
    let same = game
        .spawn_item_stack(at, None, 1, (*original.spec).clone())
        .unwrap();
    let mut distinct_spec = (*original.spec).clone();
    distinct_spec.identity = "item.corpse.test.unrelated-persona".parse().unwrap();
    distinct_spec.name = "unrelated secret persona corpse".into();
    distinct_spec.appearance = distinct_spec.name.clone();
    let distinct = game.spawn_item_stack(at, None, 1, distinct_spec).unwrap();
    for id in [same, distinct] {
        game.items
            .edit(id, |item| item.corpse = original.corpse.clone());
    }
    game.identify_item(OWNER, first).unwrap();
    for candidate in [game.clone(), restore(&game)] {
        let view = candidate.observe(OWNER).unwrap();
        for id in [first, same] {
            let row = view.ground_items.iter().find(|item| item.id == id).unwrap();
            assert!(row.identified);
            assert_eq!(row.identity, original.spec.identity);
        }
        let row = view
            .ground_items
            .iter()
            .find(|item| item.id == distinct)
            .unwrap();
        assert!(!row.identified);
        assert_eq!(row.identity.as_str(), "item.corpse.unknown");
        assert_eq!(row.name, "corpse");
        assert_eq!(row.corpse, None);
    }
}
