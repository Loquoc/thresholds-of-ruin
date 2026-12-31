//! The message area, the single map and the NetHack-style commands.
use std::sync::Arc;
use tor_client_ascii::messages::Messages;
use tor_client_ascii::{map, render, App, Effect, Input, Key};
use tor_client_common::narration::{Line, Topic};
use tor_client_common::ClientState;
use tor_protocol::*;

fn line(topic: Topic, text: &str) -> Line {
    Line {
        topic,
        text: text.into(),
        basic_attack: None,
    }
}

/// A 7x3 room at the player's feet with a floor below and a ceiling above,
/// a scout to the east and the player's own head disclosed as an actor.
fn snapshot() -> Snapshot {
    let mut cells = Vec::new();
    for x in -3..=3 {
        for y in -1..=1 {
            for (z, wall) in [(-1, true), (0, false), (1, false), (2, true)] {
                cells.push(serde_json::json!({
                    "key":format!("{x}:{y}:{z}"),"position":{"x":x,"y":y,"z":z},"wall":wall,
                    "trap":null,"object_presentation":null,"stairs_up":false,"stairs_down":x == -3 && y == 0 && z == 0,"lit":true,"place_hint":false
                }));
            }
        }
    }
    serde_json::from_value(serde_json::json!({
        "readiness":{"revision":"0","admission":true,"resume":[],"cancel":[]},"context":{"stream":"fixture-attachment","epoch":"0"},"actor":"1","branch":"turns","cursor":{"sequence":"0","tick":"100"},"has_control":true,"intentions":[],
        "history":{"entries":[],"older_before":null},
        "state":{"snapshot":"fixture-snapshot","wizard_game":false,"revision":"5","observation":{"charts":[],"linked_holds":[],"public_effects":[],
            "actor":"1","self_target":super::actor_target(1),"tick":"100","position":{"x":0,"y":0,"z":0},
            "places":[],"visible_cells":cells,
            "ground_items":[{"presentation":null,"supply_reachable":false,"reachable":true,"item":{"known_currency":null,"known_supply":null,"quantity":"1","class":"weapon","appearance":"sword","identified":true,"identity":"item.weapon.fixture","knowledge":tor_protocol::ItemKnowledge::default(),"id":super::item_target(7),"name":"sword"},"position":{"x":-1,"y":0,"z":0}}],
            "inventory":[
                {"known_currency":null,"known_supply":null,"quantity":"1","class":"potion","appearance":"red potion","identified":false,"identity":"item.potion.unknown","knowledge":tor_protocol::ItemKnowledge::default(),"id":super::item_target(1),"name":"red potion"},
                {"known_currency":null,"known_supply":null,"quantity":"1","class":"armor","appearance":"mail","identified":true,"identity":"item.armor.fixture","knowledge":tor_protocol::ItemKnowledge::default(),"id":super::item_target(2),"name":"mail"}
            ],
            "visible_actors":[
                {"id":super::actor_target(1),"name":"delver","position":{"x":0,"y":0,"z":1}},
                {"id":super::actor_target(2),"name":"ruin scout","position":{"x":2,"y":0,"z":0}}
            ],
            "combat":{"public_plan":null,"hp":"40","max_hp":"50","sequence":null,"preparation_remaining":null,"preparation_active":false,"recovery_remaining":"0",
                "actors":[{"actor":super::actor_target(2),"hostile":true,"allied":false,"injury":"wounded"}],"events":[],
                "goal":{"segments":[{"text":"Retrieve the idol."}],"cell":null},
                "victory":false,"dead":false,"terminal":false},
            "ready":true
        }}
    }))
    .unwrap()
}

fn app() -> App {
    let mut app = App::new();
    app.role = AccessRole::Player;
    app.set_state(ClientState::from_snapshot(snapshot()).unwrap());
    app.ready();
    app
}

#[test]
fn rollback_displays_the_owner_reason_on_the_failed_turn() {
    let mut app = app();
    let initial = snapshot();
    let mut status = IntentionStatus {
        actor: initial.actor,
        branch: initial.branch.clone(),
        intention: IntentionId("read".into()),
        entry_id: EntryId("read".into()),
        phase: IntentionPhase::Queued,
    };
    for (sequence, failure) in [
        (1, None),
        (2, Some(IntentionFailure::RolledBack(RollbackAction::Read))),
    ] {
        if failure.is_some() {
            status.phase = IntentionPhase::Failed;
        }
        app.update(StreamUpdate {
            context: initial.context.clone(),
            actor: initial.actor,
            branch: initial.branch.clone(),
            cursor: StreamCursor {
                sequence,
                tick: initial.cursor.tick,
            },
            body: UpdateBody::Intention {
                status: status.clone(),
                failure,
            },
        })
        .unwrap();
    }
    assert_eq!(app.messages.text(), app.status);
    assert_eq!(app.status, "Reading the scroll failed. This attempt used no turn or item. You can choose another action.");
}

fn view() -> Observation {
    snapshot().state.observation.clone()
}

fn update(app: &mut App, sequence: u64, change: impl FnOnce(&mut Observation)) {
    let initial = snapshot();
    let mut state = app.state.as_ref().unwrap().state().clone();
    state.revision += 1;
    state.snapshot = tor_protocol::SnapshotId(format!("fixture-display-{}", state.revision));
    state.observation.tick += 100;
    change(&mut state.observation);
    let tick = state.observation.tick;
    app.update(StreamUpdate {
        context: StreamContext {
            stream: StreamId("fixture-attachment".into()),
            epoch: 0,
        },
        actor: initial.actor,
        branch: initial.branch,
        cursor: StreamCursor { sequence, tick },
        body: UpdateBody::Observation {
            state: state.into(),
            event: None,
        },
    })
    .unwrap();
}

/// Causal narration/status is delivered before the independently requested picture.
fn outcome(app: &mut App, sequence: u64, after: &Observation, event: Option<HistoryEntry>) {
    let state = app.state.as_ref().unwrap();
    let before = &state.state().observation;
    let action_event = event.as_ref().and_then(|entry| match &entry.content {
        HistoryContent::Action { event, .. } => Some(event.as_ref()),
        _ => None,
    });
    let facts = OutcomeFacts::capture(before, after, action_event);
    let update = StreamUpdate {
        context: state.context().clone(),
        actor: after.actor,
        branch: state.branch().clone(),
        cursor: StreamCursor {
            sequence,
            tick: after.tick,
        },
        body: UpdateBody::Outcome {
            facts,
            event: event.map(Box::new),
            visual_changed: OutcomeFacts::picture_changed(before, after),
        },
    };
    app.update(update).unwrap();
}

fn basic_attack_view() -> Observation {
    let mut view = view();
    let mut stats = tor_client_common::test_support::stats();
    let mut attack = tor_client_common::test_support::ability("custom.strike");
    attack.name = "Ordinary attack".into();
    attack.basic_attack = true;
    attack.reach = AbilityReach::Melee;
    attack.weapon_selection = true;
    stats.abilities = vec![attack];
    view.combat.as_mut().unwrap().own_stats = Some(stats);
    view
}

fn own_strike(view: &Observation, outcome: AbilityOutcome) -> CombatEventView {
    CombatEventView::Ability {
        caster: Some(view.self_target),
        target: Some(super::actor_target(2)),
        ability: ContentRef {
            id: "custom.strike".into(),
            name: "Ordinary attack".into(),
        },
        outcome,
        strike: None,
        prose: None,
    }
}

#[test]
fn basic_attack_messages_show_only_hit_or_miss_and_keep_full_narration() {
    use tor_client_common::narration::observation_lines;

    for (outcome, expected, full) in [
        (
            AbilityOutcome::Applied,
            "You hit the ruin scout.",
            "You used Ordinary attack on the ruin scout.",
        ),
        (
            AbilityOutcome::Miss,
            "You miss the ruin scout.",
            "You used Ordinary attack on the ruin scout, but missed.",
        ),
    ] {
        let before = basic_attack_view();
        let mut preparing = before.clone();
        preparing.tick += 1;
        let start = Event::AbilityStarted {
            ability: ContentRef {
                id: "custom.strike".into(),
                name: "Ordinary attack".into(),
            },
            target: super::actor_target(2),
        };
        let started = observation_lines(&before, &preparing, Some(&start));
        assert_eq!(started[0].text, "You prepare to use Ordinary attack.");
        assert_eq!(started[0].topic, Topic::Own(start));
        let mut messages = Messages::default();
        messages.absorb(&started, &preparing);
        assert_eq!(messages.text(), "", "routine preparation should be quiet");

        let mut after = preparing.clone();
        after.tick += 1;
        let hit = own_strike(&after, outcome);
        after.combat.as_mut().unwrap().events = vec![hit.clone()];
        let resolved = observation_lines(&preparing, &after, None);
        assert_eq!(resolved.len(), 1);
        assert_eq!(resolved[0].text, full);
        assert_eq!(resolved[0].topic, Topic::Combat(hit.clone()));
        messages.absorb(&resolved, &after);
        assert_eq!(messages.text(), expected);
        assert_eq!(after.combat.as_ref().unwrap().events, [hit]);
        messages.begin_turn();
        assert_eq!(messages.log().collect::<Vec<_>>(), [expected]);
    }
}

#[test]
fn streamed_basic_attack_keeps_history_and_stays_quiet_until_its_result() {
    let mut initial = snapshot();
    Arc::make_mut(&mut initial.state).observation = basic_attack_view();
    let mut app = App::new();
    app.role = AccessRole::Player;
    app.set_state(ClientState::from_snapshot(initial.clone()).unwrap());
    let mut preparing = Arc::unwrap_or_clone(initial.state.clone());
    preparing.revision += 1;
    preparing.snapshot =
        tor_protocol::SnapshotId(format!("fixture-display-{}", preparing.revision));
    preparing.observation.tick += 1;
    preparing.observation.ready = false;
    let combat = preparing.observation.combat.as_mut().unwrap();
    combat.preparation_remaining = Some(10);
    combat.preparation_active = true;
    let target = super::actor_target(2);
    let started = HistoryEntry {
        facts: vec![],
        id: EntryId("basic-attack-start".into()),
        branch: initial.branch.clone(),
        actor: initial.actor,
        tick: preparing.observation.tick,
        author: Author::User {
            user: "test".into(),
        },
        audience: Audience::Actor,
        content: HistoryContent::Action {
            action: Action::UseAbility {
                id: "custom.strike".into(),
                invocation: AbilityInvocation {
                    aim: AbilityAim::ActorTarget { target },
                    weapon: WeaponSelection::Default,
                },
                supplies: Default::default(),
            },
            event: Box::new(Event::AbilityStarted {
                ability: ContentRef {
                    id: "custom.strike".into(),
                    name: "Ordinary attack".into(),
                },
                target,
            }),
        },
    };
    outcome(&mut app, 1, &preparing.observation, Some(started.clone()));
    assert_eq!(app.messages.text(), "");
    assert!(app
        .state
        .as_ref()
        .unwrap()
        .narration()
        .iter()
        .any(|line| line == "You prepare to use Ordinary attack."));

    update(&mut app, 2, |view| *view = preparing.observation.clone());
    let mut completed = preparing.observation.clone();
    completed.tick += 100;
    completed.ready = true;
    let strike = own_strike(&completed, AbilityOutcome::Applied);
    let combat = completed.combat.as_mut().unwrap();
    combat.preparation_remaining = None;
    combat.preparation_active = false;
    combat.events = vec![strike];
    outcome(&mut app, 3, &completed, None);
    assert_eq!(app.messages.text(), "You hit the ruin scout.");
    let state = app.state.as_ref().unwrap();
    assert_eq!(state.history(), [started]);
    assert!(state
        .narration()
        .iter()
        .any(|line| line == "You used Ordinary attack on the ruin scout."));
    completed.combat.as_mut().unwrap().events.clear();
    update(&mut app, 4, |view| *view = completed);
    assert_eq!(app.messages.text(), "You hit the ruin scout.");
    assert!(
        app.state.as_ref().unwrap().narration().is_empty(),
        "a picture neither replays nor owns the ordered result"
    );
}

#[test]
fn basic_attack_messages_keep_each_strike_and_the_disclosed_departed_target() {
    let mut before = basic_attack_view();
    before.visible_actors[1].name = "ruin\n scout".into();
    let mut after = before.clone();
    after.tick += 1;
    after
        .visible_actors
        .retain(|actor| actor.id == after.self_target);
    // A last strike can remove the granted ability together with the target.
    after.combat.as_mut().unwrap().own_stats = None;
    let mut first = own_strike(&before, AbilityOutcome::Applied);
    let mut second = first.clone();
    if let CombatEventView::Ability { strike, .. } = &mut first {
        *strike = Some(0);
    }
    if let CombatEventView::Ability { strike, .. } = &mut second {
        *strike = Some(1);
    }
    after.combat.as_mut().unwrap().events = vec![
        first.clone(),
        second.clone(),
        CombatEventView::Died {
            actor: super::actor_target(2),
            cause: tor_protocol::DeathCause::Injury,
        },
    ];
    let lines = tor_client_common::narration::observation_lines(&before, &after, None);
    let mut messages = Messages::default();
    messages.absorb(&lines, &after);
    assert_eq!(
        messages.text(),
        "You hit the ruin scout. (x2)  The ruin scout died."
    );
    assert!(lines.iter().any(|line| {
        line.topic == Topic::Combat(second.clone())
            && line.text == "You used Ordinary attack (strike 2) on the ruin scout."
    }));
    assert_eq!(after.combat.as_ref().unwrap().events[0], first);
}

#[test]
fn concise_combat_never_infers_anonymous_names_or_unknown_ability_semantics() {
    let before = basic_attack_view();
    let mut after = before.clone();
    after.tick += 1;
    for (caster, target, id, name, outcome, expected) in [
        (
            Some(before.self_target),
            None,
            "custom.strike",
            "Ordinary attack",
            AbilityOutcome::Applied,
            "You hit something.",
        ),
        (
            Some(before.self_target),
            Some(super::actor_target(99)),
            "custom.strike",
            "Ordinary attack",
            AbilityOutcome::Miss,
            "You miss the figure.",
        ),
        (
            Some(before.self_target),
            Some(before.self_target),
            "custom.strike",
            "Ordinary attack",
            AbilityOutcome::Applied,
            "You hit yourself.",
        ),
        (
            None,
            Some(before.self_target),
            "custom.strike",
            "Ordinary attack",
            AbilityOutcome::Applied,
            "Something used Ordinary attack on you.",
        ),
        (
            Some(super::actor_target(2)),
            Some(before.self_target),
            "custom.strike",
            "Ordinary attack",
            AbilityOutcome::Applied,
            "The ruin scout used Ordinary attack on you.",
        ),
        (
            Some(before.self_target),
            Some(super::actor_target(2)),
            "unknown.technique",
            "Basic Melee",
            AbilityOutcome::Applied,
            "You used Basic Melee on the ruin scout.",
        ),
        (
            Some(before.self_target),
            Some(super::actor_target(2)),
            "custom.strike",
            "Ordinary attack",
            AbilityOutcome::Unaffected,
            "You used Ordinary attack on the ruin scout.",
        ),
    ] {
        after.combat.as_mut().unwrap().events = vec![CombatEventView::Ability {
            caster,
            target,
            ability: ContentRef {
                id: id.into(),
                name: name.into(),
            },
            outcome,
            strike: None,
            prose: None,
        }];
        let lines = tor_client_common::narration::observation_lines(&before, &after, None);
        let mut messages = Messages::default();
        messages.absorb(&lines, &after);
        assert_eq!(messages.text(), expected);
    }
    for caster in [None, Some(super::actor_target(2))] {
        after.combat.as_mut().unwrap().events = vec![CombatEventView::UnseenAbility {
            caster,
            target: after.self_target,
            outcome: AbilityOutcome::Applied,
            prose: None,
        }];
        let lines = tor_client_common::narration::observation_lines(&before, &after, None);
        let mut messages = Messages::default();
        messages.absorb(&lines, &after);
        assert_eq!(messages.text(), "Something attacks you.");
    }
}

#[test]
fn concise_combat_keeps_special_effects_interruptions_and_actionable_feedback() {
    let before = basic_attack_view();
    let mut after = before.clone();
    after.tick += 1;
    after.combat.as_mut().unwrap().events = vec![
        CombatEventView::Ability {
            caster: Some(after.self_target),
            target: Some(super::actor_target(2)),
            ability: tor_client_common::test_support::content("fear"),
            outcome: AbilityOutcome::Applied,
            strike: None,
            prose: None,
        },
        CombatEventView::Condition {
            condition: tor_client_common::test_support::content("poisoned"),
            bear_trap: false,
        },
        CombatEventView::Interrupted {
            actor: after.self_target,
        },
        CombatEventView::Died {
            actor: after.self_target,
            cause: tor_protocol::DeathCause::Injury,
        },
    ];
    let start = Event::AbilityStarted {
        ability: tor_client_common::test_support::content("fear"),
        target: super::actor_target(2),
    };
    let lines = tor_client_common::narration::observation_lines(&before, &after, Some(&start));
    let mut messages = Messages::default();
    messages.absorb(&lines, &after);
    messages.absorb(
        &[line(
            Topic::Own(Event::PreparationPaused),
            "Your preparation is paused until you act again.",
        )],
        &after,
    );
    messages.push("The target is out of reach.");
    assert_eq!(
        messages.text(),
        "You prepare to use Fear.  You used Fear on the ruin scout.  You are affected by Poisoned.  Your attack was interrupted.  You died.  Your preparation is paused until you act again.  The target is out of reach."
    );
}

#[test]
fn a_disclosed_bear_trap_snaps_shut_whatever_its_condition_is_called() {
    let before = basic_attack_view();
    for (id, bear_trap, expected) in [
        ("fixture.jaws", true, "A bear trap snaps shut on your leg."),
        (
            "rogue.bear_trap",
            false,
            "You recognize a bear trap.  You are affected by Held.",
        ),
    ] {
        let mut after = before.clone();
        after.tick += 1;
        after.combat.as_mut().unwrap().events = vec![CombatEventView::Condition {
            condition: tor_protocol::ContentRef {
                id: id.into(),
                name: "Held".into(),
            },
            bear_trap,
        }];
        let mut lines = vec![line(
            Topic::TrapDiscovered(Some(tor_protocol::TrapFamily::BearTrap)),
            "You recognize a bear trap.",
        )];
        lines.extend(tor_client_common::narration::observation_lines(
            &before, &after, None,
        ));
        let mut messages = Messages::default();
        messages.absorb_outcome(&lines, after.tick, None);
        assert_eq!(messages.text(), expected, "{id}");
    }
}

#[test]
fn routine_lines_are_left_out_and_kills_read_as_one_sentence() {
    let me = super::actor_target(1);
    let scout = super::actor_target(2);
    let hit = CombatEventView::Ability {
        strike: None,
        ability: tor_client_common::test_support::content("basic_melee"),
        caster: Some(me),
        target: Some(scout),
        outcome: AbilityOutcome::Applied,
        prose: None,
    };
    let mut messages = Messages::default();
    let mut view = view();
    view.ground_items.clear();
    messages.absorb(
        &[
            line(
                Topic::Own(Event::Moved {
                    direction: Direction::East,
                }),
                "You move east.",
            ),
            line(Topic::Pacing, "You can act again."),
            line(
                Topic::LostSight(scout),
                "You can no longer see the ruin scout.",
            ),
            line(Topic::Combat(hit), "You struck the ruin scout."),
            line(
                Topic::Combat(CombatEventView::Died {
                    actor: scout,
                    cause: tor_protocol::DeathCause::Injury,
                }),
                "The ruin scout died.",
            ),
            line(Topic::Status, "HP 40/50 - Recovering: 16 ticks."),
        ],
        &view,
    );
    assert_eq!(
        messages.text(),
        "You struck the ruin scout.  The ruin scout died."
    );
}

#[test]
fn item_work_reads_as_one_action_and_repeats_are_counted() {
    let mut messages = Messages::default();
    let view = view();
    messages.absorb(&[line(Topic::Own(Event::Waited), "Time passes.")], &view);
    messages.push("You begin to drink the red potion.");
    messages.absorb(
        &[line(Topic::Finished, "You finish drinking the red potion.")],
        &view,
    );
    let miss = CombatEventView::Ability {
        strike: None,
        ability: tor_client_common::test_support::content("basic_melee"),
        caster: Some(super::actor_target(2)),
        target: Some(super::actor_target(1)),
        outcome: AbilityOutcome::Miss,
        prose: None,
    };
    for _ in 0..3 {
        messages.absorb(
            &[line(
                Topic::Combat(miss.clone()),
                "The ruin scout missed you.",
            )],
            &view,
        );
    }
    assert_eq!(
        messages.text(),
        "You finish drinking the red potion.  The ruin scout missed you. (x3)"
    );
    // A detailed start and a bare completion are not evidence of discovery.
    messages.begin_turn();
    messages.absorb(
        &[line(
            Topic::Own(Event::ItemStarted {
                action: Action::Drink {
                    item: super::item_target(1),
                },
            }),
            "You begin to drink the uncursed red potion.",
        )],
        &view,
    );
    messages.absorb(
        &[line(Topic::Finished, "You finish drinking the red potion.")],
        &view,
    );
    assert_eq!(messages.text(), "You finish drinking the red potion.");
    messages.absorb(
        &[line(
            Topic::Perceived(tor_protocol::Perceived::Recognized {
                name: "potion of poison".into(),
            }),
            "You recognize the potion of poison.",
        )],
        &view,
    );
    assert_eq!(
        messages.text(),
        "You finish drinking the red potion.  You recognize the potion of poison."
    );
}

#[test]
fn moving_onto_things_says_what_is_here() {
    let mut messages = Messages::default();
    let mut view = view();
    let moved = line(
        Topic::Own(Event::Moved {
            direction: Direction::West,
        }),
        "You move west.",
    );
    view.ground_items[0].position = view.position;
    messages.absorb(std::slice::from_ref(&moved), &view);
    assert_eq!(messages.text(), "You see here a sword.");
    messages.begin_turn();
    view.ground_items.clear();
    view.position = Position { x: -3, y: 0, z: 0 };
    messages.absorb(&[moved], &view);
    assert_eq!(messages.text(), "There is a staircase down here.");
}

#[test]
fn coalesced_moves_keep_event_time_underfoot_names_quantities_and_order() {
    let mut app = app();
    let original = app.state.as_ref().unwrap().state().clone();
    let mut destination = original.observation.clone();
    destination.ground_items.truncate(1);
    destination.ground_items[0].position = destination.position;
    destination.ground_items[0].presentation = None;
    let device = super::item_target(7);
    destination.ground_items[0].item.id = device;
    destination.ground_items[0].item.class = ItemClass::Wand;
    destination.ground_items[0].item.identity = "item.wand.light".parse().unwrap();
    destination.ground_items[0].item.name = "wand of light".into();
    let branch = app.state.as_ref().unwrap().branch().clone();
    for (sequence, name, quantity, charges) in
        [(1, "wand of light", 1, Some(0)), (2, "arrow", 7, None)]
    {
        destination.ground_items[0].item.name = name.into();
        destination.tick += 100;
        destination.ground_items[0].item.quantity = quantity;
        destination.ground_items[0].item.knowledge = if sequence == 1 {
            ItemKnowledge {
                buc: BucStatus::Cursed,
                ..ItemKnowledge::default()
            }
        } else {
            ItemKnowledge::default()
        };
        destination.remembered_charge_facts = charges
            .map(|charges| RememberedChargeFact {
                item: device,
                charges,
            })
            .into_iter()
            .collect();
        let event = HistoryEntry {
            facts: vec![],
            id: EntryId(format!("underfoot-move-{sequence}")),
            branch: branch.clone(),
            actor: destination.actor,
            tick: destination.tick,
            author: Author::User {
                user: "test".into(),
            },
            audience: Audience::Actor,
            content: HistoryContent::Action {
                action: Action::Move {
                    direction: Direction::East,
                },
                event: Box::new(Event::Moved {
                    direction: Direction::East,
                }),
            },
        };
        outcome(&mut app, sequence, &destination, Some(event));
        // No picture has been published for either committed move.
        assert_eq!(app.state.as_ref().unwrap().state(), &original);
    }
    assert_eq!(
        app.messages.text(),
        "You see here a cursed wand of light [last known charges: 0].  You see here 7 x arrow."
    );
    let narrated = app.messages.text();
    destination.ground_items[0].item.name = "later picture only".into();
    destination.ground_items[0].item.quantity = 99;
    destination.remembered_charge_facts = vec![RememberedChargeFact {
        item: device,
        charges: 9,
    }];
    update(&mut app, 3, |view| *view = destination);
    assert_eq!(
        app.messages.text(),
        narrated,
        "picture must not add or replay underfoot prose"
    );
    assert_eq!(app.state.as_ref().unwrap().history().len(), 2);
}

#[test]
fn underfoot_capture_uses_only_local_authorized_appearance_and_feature_priority() {
    let mut destination = view();
    destination.ground_items.truncate(1);
    destination.ground_items[0].position = destination.position;
    destination.ground_items[0].item.quantity = 4;
    destination.ground_items[0].item.name = "undisclosed original".into();
    destination.ground_items[0].presentation = Some(ObjectPresentation {
        name: "apparent coins".into(),
        asset: None,
        kind: ObjectPresentationKind::Stairs,
    });
    let floor = destination
        .visible_cells
        .iter_mut()
        .find(|cell| cell.position == destination.position)
        .unwrap();
    floor.stairs_down = true;
    floor.stairs_up = true;
    floor.object_presentation = Some(ObjectPresentation {
        name: String::new(),
        asset: None,
        kind: ObjectPresentationKind::Stairs,
    });
    let mut remote = destination.ground_items[0].clone();
    remote.position.x += 1;
    remote.item.name = "remote secret".into();
    destination.ground_items.push(remote);
    let contents = OutcomeUnderfoot::from(&destination);
    assert_eq!(contents.items.len(), 1);
    assert_eq!(contents.items[0].quantity, 4);
    let mut messages = Messages::default();
    let moved = line(
        Topic::Own(Event::Moved {
            direction: Direction::East,
        }),
        "You move east.",
    );
    messages.absorb_outcome_with_underfoot(&[moved], destination.tick, None, Some(&contents));
    let mut legacy = Messages::default();
    legacy.here(&destination);
    assert_eq!(messages.text(), legacy.text());
    assert!(!messages.text().contains("remote secret"));
    assert!(!messages.text().contains("undisclosed original"));
    assert_eq!(
        messages.text(),
        "You see here 4 x apparent coins.  You see here a stairs."
    );
}

#[test]
fn a_creature_is_announced_again_only_after_a_long_absence() {
    let scout = super::actor_target(2);
    let mut messages = Messages::default();
    let mut view = view();
    let noticed = [line(Topic::Noticed(scout), "You notice a ruin scout.")];
    messages.absorb(&noticed, &view);
    assert_eq!(messages.text(), "You notice a ruin scout.");
    messages.begin_turn();
    view.tick += tor_client_ascii::messages::SIGHTING_TICKS - 1;
    messages.absorb(&noticed, &view);
    assert_eq!(messages.text(), "");
    view.tick += tor_client_ascii::messages::SIGHTING_TICKS;
    messages.absorb(&noticed, &view);
    assert_eq!(messages.text(), "You notice a ruin scout.");
    assert_eq!(
        messages.log().collect::<Vec<_>>(),
        ["You notice a ruin scout."]
    );
}

#[test]
fn event_time_sightings_measure_absence_from_latest_departure() {
    let scout = super::actor_target(2);
    let other = super::actor_target(3);
    let notice = line(Topic::Noticed(scout), "You notice a ruin scout.");
    let lost = line(Topic::LostSight(scout), "The ruin scout leaves sight.");
    let mut messages = Messages::default();
    messages.absorb_outcome(std::slice::from_ref(&notice), 1, None);
    assert_eq!(messages.text(), notice.text);
    messages.begin_turn();
    messages.absorb_outcome(std::slice::from_ref(&lost), 2001, None);
    assert_eq!(messages.text(), "", "departure remains silent");
    messages.absorb_outcome(std::slice::from_ref(&notice), 2002, None);
    assert_eq!(messages.text(), "", "long visibility is not long absence");

    // Each cycle is measured from its own departure, including the exact boundary.
    for (departure, absence, expected) in [
        (4000, 999, ""),
        (6000, 1000, notice.text.as_str()),
        (8000, 1001, notice.text.as_str()),
    ] {
        messages.begin_turn();
        messages.absorb_outcome(std::slice::from_ref(&lost), departure, None);
        assert_eq!(messages.text(), "");
        messages.absorb_outcome(std::slice::from_ref(&notice), departure + absence, None);
        assert_eq!(messages.text(), expected, "absence {absence}");
    }

    messages.begin_turn();
    messages.absorb_outcome(
        &[
            line(Topic::LostSight(other), "Other leaves sight."),
            notice.clone(),
        ],
        10001,
        None,
    );
    assert_eq!(
        messages.text(),
        notice.text,
        "another actor cannot suppress this one"
    );
    messages.begin_turn();
    messages.absorb_outcome(&[lost.clone(), notice.clone()], 11001, None);
    assert_eq!(
        messages.text(),
        "",
        "same-tick ordered departure suppresses arrival"
    );
    messages.absorb_outcome(std::slice::from_ref(&lost), 12001, None);
    messages.reset_sightings();
    messages.absorb_outcome(std::slice::from_ref(&notice), 1, None);
    assert_eq!(
        messages.text(),
        notice.text,
        "timeline reset forgets old sightings"
    );
}

#[test]
fn model_outcome_sightings_use_departure_time_without_refreshing_the_picture() {
    let scout = super::actor_target(2);
    let mut initial = snapshot();
    let scout_view = initial
        .state
        .observation
        .visible_actors
        .iter()
        .find(|actor| actor.id == scout)
        .unwrap()
        .clone();
    Arc::make_mut(&mut initial.state)
        .observation
        .visible_actors
        .retain(|actor| actor.id != scout);
    let mut before = initial.state.observation.clone();
    let mut app = App::new();
    app.set_state(ClientState::from_snapshot(initial).unwrap());
    for (index, (tick, visible, expected)) in [
        (101, true, "You notice a ruin scout."),
        (2101, true, ""),
        (2102, false, ""),
        (2103, true, ""),
        (4103, false, ""),
        (5103, true, "You notice a ruin scout."),
    ]
    .into_iter()
    .enumerate()
    {
        let mut after = before.clone();
        after.tick = tick;
        after.visible_actors.retain(|actor| actor.id != scout);
        if visible {
            after.visible_actors.push(scout_view.clone());
        }
        let state = app.state.as_ref().unwrap();
        let update = StreamUpdate {
            context: state.context().clone(),
            actor: after.actor,
            branch: state.branch().clone(),
            cursor: StreamCursor {
                sequence: index as u64 + 1,
                tick,
            },
            body: UpdateBody::Outcome {
                facts: OutcomeFacts::capture(&before, &after, None),
                event: None,
                visual_changed: OutcomeFacts::picture_changed(&before, &after),
            },
        };
        app.messages.begin_turn();
        app.update(update).unwrap();
        assert_eq!(app.messages.text(), expected, "event tick {tick}");
        assert_eq!(
            app.state.as_ref().unwrap().state().observation.tick,
            100,
            "event-time narration must not require a refreshed picture"
        );
        before = after;
    }
}

#[test]
fn messages_stay_until_the_next_command_and_then_move_to_the_log() {
    let mut app = app();
    let mut struck = app.state.as_ref().unwrap().state().observation.clone();
    struck.tick += 100;
    struck.combat.as_mut().unwrap().events = vec![CombatEventView::Ability {
        strike: None,
        ability: tor_client_common::test_support::content("basic_melee"),
        caster: Some(super::actor_target(2)),
        target: Some(super::actor_target(1)),
        outcome: AbilityOutcome::Applied,
        prose: None,
    }];
    outcome(&mut app, 1, &struck, None);
    // Later updates with nothing to say don't clear what was said.
    update(&mut app, 2, |o| o.combat.as_mut().unwrap().events.clear());
    assert_eq!(app.messages.text(), "The ruin scout attacks you.");
    assert!(matches!(
        app.input(Input::Key { key: Key::Up }),
        Effect::Request(_)
    ));
    assert_eq!(app.messages.text(), "");
    assert_eq!(
        app.messages.log().collect::<Vec<_>>(),
        ["The ruin scout attacks you."]
    );
    app.ready();
    assert_eq!(
        app.input(Input::Key {
            key: Key::MessageLog
        }),
        Effect::None
    );
    assert_eq!(app.message_log, Some(0));
    assert_eq!(app.input(Input::Key { key: Key::Up }), Effect::None);
    assert_eq!(app.input(Input::Key { key: Key::Escape }), Effect::None);
    assert_eq!(app.message_log, None);
    render::Canvas::default().draw(&app);
}

#[test]
fn more_holds_keys_until_every_message_is_shown() {
    let mut app = app();
    for i in 0..12 {
        app.messages.push(format!(
            "Message number {i} is long enough to fill much of a row."
        ));
    }
    assert!(app.messages.more());
    let shown = app.messages.shown(true);
    assert_eq!(shown.len(), tor_client_ascii::messages::ROWS);
    assert!(shown.last().unwrap().ends_with("--More--"));
    // A movement key pages instead of moving.
    assert_eq!(app.input(Input::Key { key: Key::Right }), Effect::None);
    assert!(app.messages.shown(true)[0] != shown[0]);
    assert_eq!(app.input(Input::Key { key: Key::Escape }), Effect::None);
    assert!(!app.messages.more());
    assert!(matches!(
        app.input(Input::Key { key: Key::Right }),
        Effect::Request(_)
    ));
    // A spectator can't page, so sees the newest rows and is never held.
    let mut messages = Messages::default();
    for i in 0..12 {
        messages.push(format!(
            "Message number {i} is long enough to fill much of a row."
        ));
    }
    assert!(messages.shown(false).last().unwrap().contains("11"));
}

#[test]
fn the_single_map_merges_heights_and_never_draws_the_player_as_a_creature() {
    let mut snapshot = snapshot();
    let o = &mut Arc::make_mut(&mut snapshot.state).observation;
    let cell = |x: i32, z: i32, wall: bool| {
        serde_json::from_value::<CellView>(serde_json::json!({
            "key":format!("extra:{x}:{z}"),"position":{"x":x,"y":-1,"z":z},"wall":wall,
            "trap":null,"object_presentation":null,"stairs_up":false,"stairs_down":false,"lit":true,"place_hint":false
        }))
        .unwrap()
    };
    // Column -2,-1: solid at the feet, open above: a low wall.
    o.visible_cells.retain(|c| {
        (c.position.x, c.position.y) != (-2, -1) && (c.position.x, c.position.y) != (2, -1)
    });
    o.visible_cells.push(cell(-2, 0, true));
    o.visible_cells.push(cell(-2, 1, false));
    // Column 2,-1: open at the feet and below: a drop.
    o.visible_cells.push(cell(2, 0, false));
    o.visible_cells.push(cell(2, -1, false));
    // A stair's far landing in the player's own column is left out.
    let mut landing = cell(0, -17, false);
    landing.position.y = 0;
    o.visible_cells.push(landing);
    let state = ClientState::from_snapshot(snapshot).unwrap();
    let tiles = render::map_tiles(&state, &Default::default());
    let at = |x: i32, y: i32| {
        tiles
            .iter()
            .find(|t| (t.position.x, t.position.y) == (x, y))
            .unwrap()
    };
    assert_eq!((at(0, 0).glyph, at(0, 0).kind), ('@', map::Kind::Player));
    assert_eq!(tiles.iter().filter(|t| t.glyph == '@').count(), 1);
    assert!(!tiles.iter().any(|t| t.position.z == -17));
    assert_eq!((at(2, 0).glyph, at(2, 0).kind), ('&', map::Kind::Creature));
    assert_eq!(
        at(2, 0).color,
        map::creature(&Default::default(), None).color
    );
    assert_eq!((at(-1, 0).glyph, at(-1, 0).kind), (')', map::Kind::Item));
    assert_eq!(
        (at(-3, 0).glyph, at(-3, 0).kind),
        ('>', map::Kind::StairsDown)
    );
    assert_eq!(
        (at(-2, -1).glyph, at(-2, -1).kind),
        ('#', map::Kind::LowWall)
    );
    assert_eq!((at(2, -1).glyph, at(2, -1).kind), ('^', map::Kind::Drop));
    assert_eq!((at(1, 1).glyph, at(1, 1).kind), ('.', map::Kind::Floor));
    let columns: std::collections::BTreeSet<_> =
        tiles.iter().map(|t| (t.position.x, t.position.y)).collect();
    assert_eq!(columns.len(), tiles.len());
}

#[test]
fn letters_stay_with_items_and_choose_from_menus() {
    let mut app = app();
    let o = view();
    let entries = tor_client_ascii::inventory_entries(&app, &o);
    assert_eq!(
        entries.iter().map(|e| e.short()).collect::<Vec<_>>(),
        ["a - a red potion", "b - a mail"]
    );
    // Dropping the potion frees a; the mail keeps b.
    update(&mut app, 1, |o| {
        o.inventory.remove(0);
    });
    assert_eq!(app.letters.values().copied().collect::<Vec<_>>(), ['b']);
    // Drop always asks, and a letter answers.
    assert_eq!(app.input(Input::Key { key: Key::Drop }), Effect::None);
    assert_eq!(app.choice_letter(0), 'b');
    assert!(matches!(
        super::request(app.input(Input::Text { text: "b".into() })),
        Some(Request::Command {
            command: Command::Act {
                action: Action::Drop { item, quantity: None },
                ..
            },
            ..
        }) if item == super::item_target(2)
    ));
    app.ready();
    assert_eq!(
        app.input(Input::Key {
            key: Key::Inventory
        }),
        Effect::None
    );
    assert!(app.inventory_open);
    render::Canvas::default().draw(&app);
    assert_eq!(app.input(Input::Key { key: Key::Right }), Effect::None);
    assert!(!app.inventory_open);
}

#[test]
fn look_names_what_a_creature_visibly_wears_and_holds() {
    let mut app = app();
    update(&mut app, 1, |o| {
        let piece = |slot: &str, class, appearance: &str| WornView {
            slot: slot.into(),
            occurrence: 0,
            class,
            appearance: appearance.into(),
            asset: None,
            ranged: false,
        };
        for actor in &mut o.visible_actors {
            if actor.name == "ruin scout" {
                actor.worn = vec![
                    piece("body_armor", ItemClass::Armor, "ring mail"),
                    piece("weapon", ItemClass::Weapon, "axe"),
                ];
            }
        }
    });
    app.input(Input::Key { key: Key::Look });
    app.input(Input::Key { key: Key::Right });
    app.input(Input::Key { key: Key::Right });
    app.input(Input::Key { key: Key::Look });
    assert_eq!(
        app.messages.text(),
        "& - a ruin scout (hostile, wounded), wearing ring mail, holding an axe."
    );
}

#[test]
fn look_names_a_creature_and_travel_jumps_to_stairs_without_time() {
    let mut app = app();
    assert_eq!(app.input(Input::Key { key: Key::Look }), Effect::None);
    app.input(Input::Key { key: Key::Right });
    app.input(Input::Key { key: Key::Right });
    assert_eq!(app.input(Input::Key { key: Key::Look }), Effect::None);
    assert_eq!(app.messages.text(), "& - a ruin scout (hostile, wounded).");
    assert_eq!(app.input(Input::Key { key: Key::Travel }), Effect::None);
    assert_eq!(app.input(Input::Key { key: Key::Descend }), Effect::None);
    assert_eq!(app.travel_cursor.map(|c| (c.x, c.y)), Some((-3, 0)));
    assert!(matches!(
        super::request(app.input(Input::Key { key: Key::Enter })),
        Some(Request::Command {
            command: Command::Travel { destination, .. },
            ..
        }) if destination == "-3:0:0"
    ));
}

#[test]
fn running_refuses_with_a_creature_in_view_and_stops_at_walls() {
    let mut app = app();
    assert_eq!(app.input(Input::Key { key: Key::RunLeft }), Effect::None);
    assert_eq!(app.status, "You can't run with a creature in view.");
    update(&mut app, 1, |o| {
        o.visible_actors.retain(|a| a.id == o.self_target);
        o.ground_items.clear();
    });
    assert!(matches!(
        app.input(Input::Key { key: Key::RunUp }),
        Effect::Request(_)
    ));
    assert_eq!(app.running, Some(Direction::North));
    app.ready();
    // North of the player is floor, so the run continues once settled...
    assert!(matches!(app.continue_run(), Effect::Request(_)));
    app.ready();
    // ...and stops when the way ahead isn't open.
    update(&mut app, 2, |o| {
        o.position = Position { x: 0, y: -1, z: 0 };
    });
    assert_eq!(app.continue_run(), Effect::None);
    assert_eq!(app.running, None);
    // Starting a run into the unknown is refused locally.
    assert_eq!(app.input(Input::Key { key: Key::RunUp }), Effect::None);
    assert_eq!(app.status, "You can't run that way.");
}

fn route_door(name: &str, open: bool) -> DoorView {
    DoorView {
        id: DoorTarget::from_digest([17; 32]),
        name: name.into(),
        description: String::new(),
        open,
        reachable: true,
        approaches: vec![],
        asset: None,
    }
}

#[test]
fn shift_and_run_prefix_start_through_open_doors_and_stop_at_blockers() {
    for prefix in [false, true] {
        for name in ["wooden door", "secret entrance"] {
            let mut app = app();
            update(&mut app, 1, |o| {
                o.visible_actors.retain(|a| a.id == o.self_target);
                for cell in &mut o.visible_cells {
                    if cell.position.y == 0 && cell.position.z == 0 && cell.position.x < 0 {
                        cell.door = Some(route_door(name, cell.position.x != -3));
                    }
                }
            });
            let key = if prefix {
                assert_eq!(
                    app.input(Input::Key {
                        key: Key::RunPrefix
                    }),
                    Effect::None
                );
                Key::Left
            } else {
                Key::RunLeft
            };
            let assert_west = |effect| {
                assert!(matches!(
                    super::request(effect),
                    Some(Request::Command {
                        command: Command::Act {
                            action: Action::Move {
                                direction: Direction::West
                            },
                            ..
                        },
                        ..
                    })
                ))
            };
            assert_west(app.input(Input::Key { key }));
            assert_eq!(app.running, Some(Direction::West));

            app.ready();
            update(&mut app, 2, |o| o.position.x = -1);
            assert_west(app.continue_run());

            app.ready();
            update(&mut app, 3, |o| o.position.x = -2);
            assert_eq!(app.continue_run(), Effect::None);
            assert_eq!(app.running, None);

            update(&mut app, 4, |o| {
                let next = o
                    .visible_cells
                    .iter_mut()
                    .find(|c| c.position == Position { x: -3, y: 0, z: 0 })
                    .unwrap();
                next.door = None;
                next.wall = true;
            });
            assert_eq!(app.input(Input::Key { key: Key::RunLeft }), Effect::None);
        }
    }
}

#[test]
fn a_remembered_item_is_not_a_run_permission_without_live_terrain() {
    let mut app = app();
    update(&mut app, 1, |o| {
        o.visible_actors.retain(|a| a.id == o.self_target)
    });
    update(&mut app, 2, |o| {
        o.visible_cells
            .retain(|c| c.position != Position { x: -1, y: 0, z: 0 });
        o.ground_items.clear();
    });
    assert!(render::map_tiles(app.state.as_ref().unwrap(), &app.palette)
        .iter()
        .any(|tile| (tile.position.x, tile.position.y) == (-1, 0) && tile.kind == map::Kind::Item));
    assert_eq!(app.input(Input::Key { key: Key::RunLeft }), Effect::None);
}

#[test]
fn automatic_run_waits_for_character_readiness_after_acknowledgement_and_execution() {
    fn apply(app: &mut App, body: UpdateBody) {
        let state = app.state.as_ref().unwrap();
        app.update(StreamUpdate {
            context: state.context().clone(),
            actor: state.state().observation.actor,
            branch: state.branch().clone(),
            cursor: StreamCursor {
                sequence: state.cursor().sequence + 1,
                tick: state.state().observation.tick,
            },
            body,
        })
        .unwrap();
    }

    for ready_before_permissions in [false, true] {
        let mut initial = snapshot();
        let view = &mut Arc::make_mut(&mut initial.state).observation;
        view.visible_actors
            .retain(|actor| actor.id == view.self_target);
        view.ground_items.clear();
        let mut app = App::new();
        app.role = AccessRole::Player;
        app.set_state(ClientState::from_snapshot(initial).unwrap());
        app.ready();
        assert!(matches!(
            app.input(Input::Key { key: Key::RunRight }),
            Effect::Request(_)
        ));
        assert_eq!(app.continue_run(), Effect::None, "request is in flight");

        let status = IntentionStatus {
            actor: ActorId(1),
            branch: BranchId("turns".into()),
            intention: IntentionId("run-step".into()),
            entry_id: EntryId("run-step-entry".into()),
            phase: IntentionPhase::Queued,
        };
        apply(
            &mut app,
            UpdateBody::Intention {
                failure: None,
                status: status.clone(),
            },
        );
        apply(
            &mut app,
            UpdateBody::Readiness {
                readiness: Readiness {
                    revision: 1,
                    admission: false,
                    resume: vec![],
                    cancel: vec![status.intention.clone()],
                },
            },
        );
        // The request acknowledgement releases transport busy, not gameplay.
        app.ready();
        assert_eq!(app.continue_run(), Effect::None, "move is still queued");
        let mut pacing = app.state.as_ref().unwrap().state().observation.clone();
        pacing.ready = ready_before_permissions;
        outcome(&mut app, 3, &pacing, None);
        update(&mut app, 4, |view| *view = pacing);
        assert_eq!(
            app.continue_run(),
            Effect::None,
            "execution is not yet disclosed"
        );
        apply(
            &mut app,
            UpdateBody::Intention {
                failure: None,
                status: IntentionStatus {
                    phase: IntentionPhase::Resolved,
                    ..status
                },
            },
        );
        assert_eq!(
            app.continue_run(),
            Effect::None,
            "permissions must follow execution"
        );
        apply(
            &mut app,
            UpdateBody::Readiness {
                readiness: Readiness {
                    revision: 2,
                    admission: true,
                    resume: vec![],
                    cancel: vec![],
                },
            },
        );
        if !ready_before_permissions {
            // An empty intention slot permits explicit queued input while other
            // actors still advance. Automatic running must await their results.
            assert!(app.state.as_ref().unwrap().can_admit_intention());
            assert_eq!(
                app.continue_run(),
                Effect::None,
                "admission is not character readiness"
            );
            assert_eq!(app.running, Some(Direction::East));
            let mut pacing = app.state.as_ref().unwrap().state().observation.clone();
            pacing.ready = true;
            let sequence = app.state.as_ref().unwrap().cursor().sequence + 1;
            outcome(&mut app, sequence, &pacing, None);
            update(&mut app, sequence + 1, |view| *view = pacing);
        }
        assert!(matches!(
            super::request(app.continue_run()),
            Some(Request::Command {
                context: InputContext {
                    readiness_revision: 2,
                    ..
                },
                command: Command::Act {
                    action: Action::Move {
                        direction: Direction::East
                    },
                },
                ..
            })
        ));
        assert_eq!(
            app.continue_run(),
            Effect::None,
            "only one next step is submitted"
        );
    }
}

#[test]
fn an_explicit_step_can_still_use_an_available_queue_slot_before_character_readiness() {
    let mut initial = snapshot();
    let view = &mut Arc::make_mut(&mut initial.state).observation;
    view.visible_actors
        .retain(|actor| actor.id == view.self_target);
    view.ground_items.clear();
    view.ready = false;
    let mut app = App::new();
    app.role = AccessRole::Player;
    app.set_state(ClientState::from_snapshot(initial).unwrap());
    app.ready();
    assert!(matches!(
        super::request(app.input(Input::Key { key: Key::Right })),
        Some(Request::Command {
            command: Command::Act {
                action: Action::Move {
                    direction: Direction::East
                },
                ..
            },
            ..
        })
    ));
}

#[test]
fn running_ignores_own_body_occurrences_but_keeps_current_creature_stops() {
    for hostile in [false, true] {
        let mut app = app();
        update(&mut app, 1, |o| {
            o.visible_actors.retain(|actor| actor.id == o.self_target);
            o.ground_items.clear();
            // A second view of our own body is still us, even in a different
            // map column. The fixture already includes our head at z = 1.
            let mut own = o.visible_actors[0].clone();
            own.position = Position { x: 2, y: 0, z: 1 };
            o.visible_actors.push(own);
        });
        assert!(!app.creature_in_view());
        assert!(matches!(
            app.input(Input::Key { key: Key::RunRight }),
            Effect::Request(_)
        ));
        app.ready();
        assert!(matches!(app.continue_run(), Effect::Request(_)));
        app.ready();
        update(&mut app, 2, |o| {
            let mut creature = o.visible_actors[0].clone();
            creature.id = super::actor_target(2);
            creature.name = "nearby creature".into();
            creature.position = Position { x: 2, y: 0, z: 1 };
            o.visible_actors.push(creature);
            o.combat.as_mut().unwrap().actors[0].hostile = hostile;
        });
        // Clear the discovery message to prove the creature itself is a stop.
        app.messages.begin_turn();
        assert_eq!(app.continue_run(), Effect::None);
        assert_eq!(app.running, None);
        assert_eq!(app.input(Input::Key { key: Key::RunRight }), Effect::None);
        assert_eq!(app.status, "You can't run with a creature in view.");
        update(&mut app, 3, |o| {
            o.visible_actors.retain(|actor| actor.id == o.self_target);
        });
        // A remembered sighting does not keep blocking a later run.
        assert!(!app.creature_in_view());
        assert!(matches!(
            app.input(Input::Key { key: Key::RunRight }),
            Effect::Request(_)
        ));
    }
}

#[test]
fn running_stops_for_messages_and_a_fresh_key_without_an_extra_action() {
    for stop_with_key in [false, true] {
        let mut app = app();
        update(&mut app, 1, |o| {
            o.visible_actors.retain(|actor| actor.id == o.self_target);
            o.ground_items.clear();
        });
        assert!(matches!(
            app.input(Input::Key { key: Key::RunRight }),
            Effect::Request(_)
        ));
        app.ready();
        let before = app.state.as_ref().unwrap().session().clone();
        if stop_with_key {
            assert_eq!(app.input(Input::Key { key: Key::Right }), Effect::None);
        } else {
            app.messages.push("Something happens.");
            assert_eq!(app.continue_run(), Effect::None);
        }
        assert_eq!(app.running, None);
        assert_eq!(app.state.as_ref().unwrap().session().clone(), before);
    }
}

#[test]
fn horizontal_bumps_select_disclosed_flying_body_occurrences() {
    for (key, x, y) in [
        (Key::Up, 0, -1),
        (Key::Down, 0, 1),
        (Key::Left, -1, 0),
        (Key::Right, 1, 0),
        (Key::NorthWest, -1, -1),
        (Key::NorthEast, 1, -1),
        (Key::SouthWest, -1, 1),
        (Key::SouthEast, 1, 1),
    ] {
        for z in [1, 2] {
            let mut snapshot = snapshot();
            let view = &mut Arc::make_mut(&mut snapshot.state).observation;
            view.ground_items.clear();
            for cell in &mut view.visible_cells {
                if cell.position.z == 2 {
                    cell.wall = false;
                }
            }
            view.visible_actors[1].position = Position { x, y, z };
            view.combat.as_mut().unwrap().own_stats =
                Some(tor_client_common::test_support::stats());
            let target = view.visible_actors[1].id;
            let mut app = App::new();
            app.role = AccessRole::Player;
            app.set_state(ClientState::from_snapshot(snapshot).unwrap());
            app.ready();
            let Some(Request::Command {
                command: Command::Act { action, .. },
                ..
            }) = super::request(app.input(Input::Key { key }))
            else {
                panic!("expected one bump command")
            };
            assert!(
                matches!(action, Action::UseAbility { ref id, ref invocation, .. }
                if id == "basic_melee"
                    && invocation.aim == (AbilityAim::ActorTarget { target })),
                "{key:?} must select the adjacent flying creature at z = {z}: {action:?}"
            );
        }
    }
}

fn bump_app(change: impl FnOnce(&mut Observation)) -> App {
    let mut snapshot = snapshot();
    let view = &mut Arc::make_mut(&mut snapshot.state).observation;
    view.ground_items.clear();
    view.visible_actors
        .retain(|actor| actor.id == view.self_target);
    for cell in &mut view.visible_cells {
        if cell.position.z == 2 {
            cell.wall = false;
        }
    }
    let combat = view.combat.as_mut().unwrap();
    combat.actors.clear();
    combat.own_stats = Some(tor_client_common::test_support::stats());
    change(view);
    let mut app = App::new();
    app.role = AccessRole::Player;
    app.set_state(ClientState::from_snapshot(snapshot).unwrap());
    app.palette.apply(&PaletteUpdate {
        revision: 1,
        body: PaletteBody::Full {
            assets: [
                "creature.animal.bird.kestrel".into(),
                "creature.magical-beast.avian.griffin".into(),
            ]
            .into(),
        },
    });
    app.ready();
    app
}

fn bump_actor(view: &mut Observation, id: u64, z: i32, hostile: bool) {
    let kestrel = id == 2;
    view.visible_actors.push(ActorView {
        airborne: false,
        gender: None,
        appearance_seed: None,
        worn: Vec::new(),
        asset: Some(
            if kestrel {
                "creature.animal.bird.kestrel"
            } else {
                "creature.magical-beast.avian.griffin"
            }
            .into(),
        ),
        id: super::actor_target(id),
        name: if kestrel { "kestrel" } else { "griffin" }.into(),
        description: String::new(),
        position: Position { x: 1, y: 0, z },
    });
    if !view
        .combat
        .as_ref()
        .unwrap()
        .actors
        .iter()
        .any(|actor| actor.actor == super::actor_target(id))
    {
        view.combat.as_mut().unwrap().actors.push(CombatActorView {
            actor: super::actor_target(id),
            hostile,
            allied: false,
            injury: Injury::Healthy,
        });
    }
}

fn bump_action(app: &mut App, key: Key) -> Action {
    let Some(Request::Command {
        command: Command::Act { action, .. },
        ..
    }) = super::request(app.input(Input::Key { key }))
    else {
        panic!("expected a gameplay action")
    };
    action
}

fn assert_bump_target(action: Action, target: u64) {
    assert!(
        matches!(action, Action::UseAbility { ref id, ref invocation, .. }
        if id == "basic_melee"
            && invocation.aim == (AbilityAim::ActorTarget { target: super::actor_target(target) })),
        "expected basic melee against {target}, got {action:?}"
    );
}

#[test]
fn bump_map_and_look_choose_the_nearby_actor_over_a_high_column_occupant() {
    for low_height in [0, 1, 2] {
        for high_first in [false, true] {
            let mut app = bump_app(|view| {
                if high_first {
                    bump_actor(view, 3, 3, true);
                }
                bump_actor(view, 2, low_height, true);
                if !high_first {
                    bump_actor(view, 3, 3, true);
                }
            });
            let state = app.state.as_ref().unwrap();
            let tile = render::map_tiles(state, &app.palette)
                .into_iter()
                .find(|tile| (tile.position.x, tile.position.y) == (1, 0))
                .unwrap();
            assert_eq!(tile.glyph, 'K');
            assert!(
                tor_client_ascii::describe(state, &app.palette, 1, 0).starts_with("K - a kestrel")
            );
            assert_bump_target(bump_action(&mut app, Key::Right), 2);
        }
    }
}

#[test]
fn bump_column_priority_prefers_the_exact_destination_and_deduplicates_a_body() {
    let mut app = bump_app(|view| {
        bump_actor(view, 3, 1, true);
        bump_actor(view, 3, 2, true);
        bump_actor(view, 2, 0, true);
    });
    assert_bump_target(bump_action(&mut app, Key::Right), 2);
    let mut app = bump_app(|view| {
        bump_actor(view, 2, 2, true);
        bump_actor(view, 2, 1, true);
    });
    assert_bump_target(bump_action(&mut app, Key::Right), 2);
    assert_eq!(
        app.input(Input::Key { key: Key::Right }),
        Effect::None,
        "one body produces one request while it is outstanding"
    );
}

#[test]
fn bump_height_envelope_uses_only_the_origin_connected_disclosed_body() {
    for connected in [false, true] {
        let mut app = bump_app(|view| {
            let mut own = view.visible_actors[0].clone();
            own.position = if connected {
                Position { x: 0, y: 0, z: 2 }
            } else {
                Position { x: 6, y: 0, z: 2 }
            };
            view.visible_actors.push(own);
            bump_actor(view, 2, 3, true);
        });
        let action = bump_action(&mut app, Key::Right);
        if connected {
            assert_bump_target(action, 2);
        } else {
            assert_eq!(
                action,
                Action::Move {
                    direction: Direction::East
                },
                "a high flyer and a remote self occurrence do not block a legal step"
            );
        }
    }
}

#[test]
fn elevated_bumps_preserve_modes_disclosure_and_server_refusal() {
    use tor_client_ascii::BumpAttacks;
    for (mode, hostile, attack) in [
        (BumpAttacks::Hostile, true, true),
        (BumpAttacks::Hostile, false, false),
        (BumpAttacks::Any, false, true),
        (BumpAttacks::Off, true, false),
    ] {
        let mut app = bump_app(|view| bump_actor(view, 2, 1, hostile));
        app.bump_attacks = mode;
        let action = bump_action(&mut app, Key::Right);
        if attack {
            assert_bump_target(action, 2);
            app.ready();
            app.refused("You can't do that now.".into());
            assert_eq!(app.status, "You can't do that now.");
            assert_eq!(
                app.continue_run(),
                Effect::None,
                "refusal does not retry or silently substitute a move"
            );
        } else {
            assert_eq!(
                action,
                Action::Move {
                    direction: Direction::East
                }
            );
        }
    }
    let mut app = bump_app(|view| {
        bump_actor(view, 2, 1, true);
        view.visible_actors
            .retain(|actor| actor.id == view.self_target);
    });
    assert_eq!(
        bump_action(&mut app, Key::Right),
        Action::Move {
            direction: Direction::East
        },
        "a combat relationship alone never supplies a hidden target"
    );
    let mut app = bump_app(|view| bump_actor(view, 2, 4, true));
    assert_eq!(
        bump_action(&mut app, Key::Right),
        Action::Move {
            direction: Direction::East
        },
        "an occurrence outside the rendered height band is not a bump target"
    );
}

#[test]
fn hostile_bumps_do_not_skip_a_rendered_neutral_actor_for_another_column_occupant() {
    for hostile_first in [false, true] {
        let mut app = bump_app(|view| {
            if hostile_first {
                bump_actor(view, 3, 1, true);
            }
            bump_actor(view, 2, 0, false);
            if !hostile_first {
                bump_actor(view, 3, 1, true);
            }
        });
        let state = app.state.as_ref().unwrap();
        assert!(tor_client_ascii::describe(state, &app.palette, 1, 0)
            .starts_with("K - a kestrel (peaceful"));
        assert_eq!(
            bump_action(&mut app, Key::Right),
            Action::Move {
                direction: Direction::East
            }
        );
        app.ready();
        app.bump_attacks = tor_client_ascii::BumpAttacks::Any;
        assert_bump_target(bump_action(&mut app, Key::Right), 2);
    }
}

#[test]
fn a_connected_horizontal_self_body_extension_can_supply_a_local_bump_candidate() {
    for connected in [false, true] {
        let mut app = bump_app(|view| {
            let own = view.visible_actors[0].clone();
            if connected {
                view.visible_actors.push(ActorView {
                    airborne: false,
                    position: Position { x: 1, y: 0, z: 1 },
                    ..own.clone()
                });
            }
            view.visible_actors.push(ActorView {
                airborne: false,
                position: Position { x: 1, y: 0, z: 2 },
                ..own
            });
            bump_actor(view, 2, 3, true);
        });
        let action = bump_action(&mut app, Key::Right);
        if connected {
            assert_bump_target(action, 2);
        } else {
            assert_eq!(
                action,
                Action::Move {
                    direction: Direction::East
                }
            );
        }
    }
}

#[test]
fn vertical_bumps_keep_exact_occurrence_selection() {
    for (key, z) in [(Key::Ascend, 1), (Key::Descend, -1)] {
        let mut app = bump_app(|view| {
            view.visible_actors.clear();
            bump_actor(view, 2, z, true);
            view.visible_actors[0].position.x = 0;
            bump_actor(view, 3, z, true);
        });
        assert_bump_target(bump_action(&mut app, key), 2);
    }
}

#[test]
fn bump_columns_use_the_observation_origin_and_checked_neighbor_coordinates() {
    let mut app = bump_app(|view| {
        bump_actor(view, 2, 1, true);
        let translate = |position: &mut Position| {
            position.x += 12;
            position.y -= 9;
            position.z += 4;
        };
        translate(&mut view.position);
        for cell in &mut view.visible_cells {
            translate(&mut cell.position);
        }
        for actor in &mut view.visible_actors {
            translate(&mut actor.position);
        }
    });
    let state = app.state.as_ref().unwrap();
    assert!(tor_client_ascii::describe(state, &app.palette, 13, -9).starts_with("K - a kestrel"));
    assert_bump_target(bump_action(&mut app, Key::Right), 2);

    let mut app = bump_app(|view| {
        view.position.x = i32::MAX;
        view.visible_actors.clear();
    });
    assert_eq!(bump_action(&mut app, Key::Right), Action::Move { direction: Direction::East },
        "an overflowing client coordinate does not fabricate a target or replace server movement authority");
}

#[test]
fn a_refused_move_says_the_way_is_blocked() {
    let mut app = app();
    assert!(matches!(
        app.input(Input::Key { key: Key::Up }),
        Effect::Request(_)
    ));
    app.ready();
    app.refused("You can't do that now.".into());
    assert_eq!(app.status, "You can't go that way.");
    assert!(matches!(
        app.input(Input::Key { key: Key::Wait }),
        Effect::Request(_)
    ));
    app.ready();
    app.refused("You can't do that now.".into());
    assert_eq!(app.status, "You can't do that now.");
}

#[test]
fn refusals_status_lines_and_the_end_screen_use_plain_words() {
    assert_eq!(
        tor_client_ascii::plain_error(ErrorCode::InvalidAction, "Intention is unavailable"),
        "You can't do that now."
    );
    assert_eq!(
        tor_client_ascii::plain_error(ErrorCode::InvalidRequest, "Odd request"),
        "Odd request."
    );
    assert_eq!(
        tor_client_ascii::plain_error(ErrorCode::ControlTaken, "taken"),
        "Another player has control; you can watch until they release it."
    );
    let mut app = app();
    let [first, second] = tor_client_ascii::status_lines(&app, app.state.as_ref().unwrap());
    assert!(first.contains("Retrieve the idol."));
    assert_eq!(second, "HP:40(50)  Gold:0  T:100");
    let mut won = app.state.as_ref().unwrap().state().observation.clone();
    won.tick += 100;
    let combat = won.combat.as_mut().unwrap();
    combat.victory = true;
    combat.terminal = true;
    outcome(&mut app, 1, &won, None);
    // Terminal facts forbid another action even before picture/readiness delivery.
    assert!(app.state.as_ref().unwrap().can_admit_intention());
    assert_eq!(app.input(Input::Key { key: Key::Left }), Effect::None);
    assert_eq!(app.status, "This run has ended.");
    update(&mut app, 2, |view| *view = won);
    assert!(app.messages.text().contains("Victory! This run has ended."));
    // A run in progress ends with the game, and moves say why they're refused.
    app.running = Some(Direction::East);
    assert_eq!(app.continue_run(), Effect::None);
    assert_eq!(app.running, None);
    assert!(!app.end_dismissed);
    render::Canvas::default().draw(&app);
    assert_eq!(app.input(Input::Key { key: Key::Enter }), Effect::None);
    assert!(app.end_dismissed);
    assert_eq!(app.input(Input::Key { key: Key::Left }), Effect::None);
    assert_eq!(app.status, "This run has ended.");
}

#[test]
fn livery_is_visible_on_guards_and_captured_shields_without_overwriting_the_guard() {
    use tor_protocol::livery::{Livery, GUARD, SHIELD};
    let guard = Livery::ROYAL.asset(GUARD).unwrap();
    let shield = Livery::CRIMSON.asset(SHIELD).unwrap();
    let mut snapshot = snapshot();
    let o = &mut Arc::make_mut(&mut snapshot.state).observation;
    o.visible_actors[1].asset = Some(guard.clone());
    o.visible_actors[1].worn.push(WornView {
        class: ItemClass::Armor,
        slot: "shield".into(),
        occurrence: 0,
        appearance: "shield".into(),
        asset: Some(shield.clone()),
        ranged: false,
    });
    let item = &mut o.ground_items[0].item;
    item.asset = Some(shield.clone());
    item.name = "shield".into();
    item.class = ItemClass::Armor;
    item.identity = "item.armor.fixture".parse().unwrap();
    let mut app = App::new();
    app.set_state(ClientState::from_snapshot(snapshot).unwrap());
    let state = app.state.as_ref().unwrap();
    let unapproved = tor_client_ascii::describe(state, &app.palette, 2, 0);
    assert!(!unapproved.contains("lion") && !unapproved.contains("fleur-de-lis"));
    app.palette.apply(&PaletteUpdate {
        revision: 1,
        body: PaletteBody::Full {
            assets: [guard, shield].into(),
        },
    });
    let wearer = tor_client_ascii::describe(state, &app.palette, 2, 0);
    assert!(wearer.starts_with("F - a ruin scout"), "{wearer}");
    assert!(
        wearer.contains("royal blue with a fleur-de-lis"),
        "{wearer}"
    );
    assert!(
        wearer.contains("holding a shield (crimson with a lion)"),
        "{wearer}"
    );
    assert_eq!(
        tor_client_ascii::describe(state, &app.palette, -1, 0),
        "L - a shield (crimson with a lion)."
    );
}

#[test]
fn map_look_and_inventory_share_assets_without_renaming_disclosed_things() {
    let mut snapshot = snapshot();
    let o = &mut std::sync::Arc::make_mut(&mut snapshot.state).observation;
    o.visible_actors[1].asset = Some("creature.animal.equine.quagga.unfamiliar".into());
    // A deliberate name/class mismatch proves presentation does not infer an
    // identity from either the name or a hidden item archetype.
    o.ground_items[0].item.asset = Some("item.jewelry.amulet".into());
    o.inventory[0].asset = Some("item.jewelry.amulet".into());
    let mut app = App::new();
    app.set_state(ClientState::from_snapshot(snapshot).unwrap());
    app.palette.apply(&PaletteUpdate {
        revision: 1,
        body: PaletteBody::Full {
            assets: [
                "creature.animal.equine.quagga.unfamiliar".into(),
                "item.jewelry.amulet".into(),
            ]
            .into(),
        },
    });
    let state = app.state.as_ref().unwrap();
    let unchanged = state.session().clone();
    let tiles = render::map_tiles(state, &app.palette);
    let actor = tiles
        .iter()
        .find(|tile| tile.kind == map::Kind::Creature)
        .unwrap();
    assert_eq!(actor.glyph, 'Q');
    assert_eq!(
        tor_client_ascii::describe(state, &app.palette, 2, 0),
        "Q - a ruin scout (hostile, wounded)."
    );
    let item = tiles
        .iter()
        .find(|tile| tile.kind == map::Kind::Item)
        .unwrap();
    let carried = tor_client_ascii::inventory_entries(&app, &state.state().observation);
    assert_eq!(
        (item.glyph, item.color),
        (carried[0].glyph, carried[0].color)
    );
    assert_eq!(carried[0].glyph, '"');
    assert_eq!(carried[0].name, "red potion");
    assert_eq!(
        tor_client_ascii::describe(state, &app.palette, -1, 0),
        "\" - a sword."
    );
    assert_eq!(state.session().clone(), unchanged);

    // A palette-only loss and recovery changes appearance without changing
    // observation, inventory handles, commands, memory or authored names.
    app.palette.apply(&PaletteUpdate {
        revision: 3,
        body: PaletteBody::Delta {
            base: 2,
            added: Default::default(),
            removed: Default::default(),
        },
    });
    assert_eq!(
        render::map_tiles(state, &app.palette)
            .iter()
            .find(|tile| tile.kind == map::Kind::Creature)
            .unwrap()
            .glyph,
        '&'
    );
    assert_eq!(
        tor_client_ascii::inventory_entries(&app, &state.state().observation)[0].glyph,
        '!'
    );
    app.palette.apply(&PaletteUpdate {
        revision: 4,
        body: PaletteBody::Full {
            assets: [
                "creature.animal.equine.quagga.unfamiliar".into(),
                "item.jewelry.amulet".into(),
            ]
            .into(),
        },
    });
    assert_eq!(render::map_tiles(state, &app.palette), tiles);
    assert_eq!(state.session().clone(), unchanged);
}

#[test]
fn unknown_missing_and_unforecast_assets_have_name_independent_safe_fallbacks() {
    let mut snapshot = snapshot();
    let o = &mut std::sync::Arc::make_mut(&mut snapshot.state).observation;
    o.visible_actors[1].asset = Some("unknown.actor".into());
    let mut palette = tor_client_common::Palette::default();
    palette.apply(&PaletteUpdate {
        revision: 1,
        body: PaletteBody::Full {
            assets: ["unknown.actor".into()].into(),
        },
    });
    let before = ClientState::from_snapshot(snapshot.clone()).unwrap();
    let o = &mut std::sync::Arc::make_mut(&mut snapshot.state).observation;
    o.visible_actors[1].name = "an entirely different proper name".into();
    let after = ClientState::from_snapshot(snapshot).unwrap();
    assert_eq!(
        render::map_tiles(&before, &palette),
        render::map_tiles(&after, &palette)
    );
    for asset in [
        None,
        Some("unknown.actor"),
        Some("creature.animal.equine.quagga"),
    ] {
        assert_eq!(map::creature(&palette, asset).glyph, '&');
    }
}

#[test]
fn unnamed_actor_look_uses_the_shared_english_indefinite_form() {
    for (asset, phrase) in [
        ("creature.magical-beast.equine.unicorn", "u - a unicorn"),
        ("creature.animal.bird.emu", "E - an emu"),
        ("creature.humanoid.goblinoid.hobgoblin", "H - a hobgoblin"),
        ("creature.humanoid.orc.common", "O - an orc"),
        ("creature.animal.serpent.rattlesnake", "R - a rattlesnake"),
    ] {
        let mut snapshot = snapshot();
        let actor = &mut Arc::make_mut(&mut snapshot.state)
            .observation
            .visible_actors[1];
        actor.name.clear();
        actor.asset = Some(asset.into());
        let state = ClientState::from_snapshot(snapshot).unwrap();
        let mut palette = tor_client_common::Palette::default();
        palette.apply(&PaletteUpdate {
            revision: 1,
            body: PaletteBody::Full {
                assets: [asset.into()].into(),
            },
        });
        assert_eq!(
            tor_client_ascii::describe(&state, &palette, 2, 0),
            format!("{phrase} (hostile, wounded).")
        );
    }
}

#[test]
fn potion_color_comes_from_disclosed_appearance_and_scrolls_use_white() {
    let mut potion = snapshot().state.observation.inventory[0].clone();
    potion.class = ItemClass::Potion;
    potion.asset = Some("item.consumable.potion.amber".into());
    let mut palette = tor_client_common::Palette::default();
    palette.apply(&PaletteUpdate {
        revision: 1,
        body: PaletteBody::Full {
            assets: [
                "item.consumable.potion.amber".into(),
                "item.consumable.potion.smoky".into(),
            ]
            .into(),
        },
    });
    let amber = map::item(&palette, &potion);
    assert_eq!((amber.glyph, amber.color), ('!', 0xffbf3f));
    assert_ne!(
        map::item(&tor_client_common::Palette::default(), &potion).color,
        amber.color
    );

    let remembered = map::object(
        &palette,
        &ObjectPresentation {
            name: "smoky potion".into(),
            asset: Some("item.consumable.potion.smoky".into()),
            kind: ObjectPresentationKind::Item {
                class: ItemClass::Potion,
            },
        },
    );
    assert_eq!((remembered.glyph, remembered.color), ('!', 0xa6a3ae));

    potion.class = ItemClass::Scroll;
    potion.asset = None;
    let scroll = map::item(&palette, &potion);
    assert_eq!((scroll.glyph, scroll.color), ('?', 0xffffff));
}

#[test]
fn cosmetic_items_and_unknown_stairs_change_art_not_map_authority() {
    let mut o = view();
    let real = o.ground_items[0].item.clone();
    o.ground_items[0].item.name = "object".into();
    o.ground_items[0].item.appearance = "object".into();
    o.ground_items[0].item.description.clear();
    o.ground_items[0].item.asset = None;
    o.ground_items[0].item.identity = ItemClass::Misc.unknown_identity();
    o.ground_items[0].item.knowledge = ItemKnowledge::default();
    o.ground_items[0].presentation = Some(ObjectPresentation {
        name: "stairs".into(),
        asset: None,
        kind: ObjectPresentationKind::Stairs,
    });
    let palette = tor_client_common::Palette::default();
    let tiles = map::tiles(&o, &palette, &|_| true);
    let fake = tiles
        .iter()
        .find(|tile| tile.position.x == -1 && tile.position.y == 0)
        .unwrap();
    assert_eq!(fake.glyph, '>');
    assert_eq!(fake.kind, map::Kind::Item);
    assert_eq!(o.ground_items[0].item.id, real.id);
    assert_eq!(o.ground_items[0].item.class, real.class);
    assert_eq!(o.ground_items[0].item.quantity, real.quantity);
    let known = tiles
        .iter()
        .find(|tile| tile.position.x == -3 && tile.position.y == 0)
        .unwrap();
    assert_eq!(known.glyph, '>');
    assert_eq!(known.kind, map::Kind::StairsDown);
    let stairs = o
        .visible_cells
        .iter_mut()
        .find(|cell| cell.stairs_down)
        .unwrap();
    stairs.object_presentation = Some(ObjectPresentation {
        name: "silver flask".into(),
        asset: None,
        kind: ObjectPresentationKind::Item {
            class: ItemClass::Potion,
        },
    });
    let tiles = map::tiles(&o, &palette, &|_| true);
    let altered = tiles
        .iter()
        .find(|tile| tile.position.x == -3 && tile.position.y == 0)
        .unwrap();
    assert_eq!(altered.glyph, '!');
    assert_eq!(altered.kind, map::Kind::StairsDown);
    assert!(o.visible_cells.iter().any(|cell| cell.stairs_down));
}

#[test]
fn cosmetic_look_picker_and_take_use_display_name_but_original_opaque_item() {
    let mut snap = snapshot();
    let o = &mut Arc::make_mut(&mut snap.state).observation;
    o.ground_items[0].item.identity = ItemClass::Misc.unknown_identity();
    o.ground_items[0].item.knowledge = ItemKnowledge::default();
    o.ground_items[0].item.name = "object".into();
    o.ground_items[0].item.appearance = "object".into();
    o.ground_items[0].item.description.clear();
    o.ground_items[0].item.asset = None;
    o.ground_items[0].presentation = Some(ObjectPresentation {
        name: "silver flask".into(),
        asset: None,
        kind: ObjectPresentationKind::Item {
            class: ItemClass::Potion,
        },
    });
    let mut other = o.ground_items[0].clone();
    other.item.id = super::item_target(88);
    other.presentation.as_mut().unwrap().name = "stairs".into();
    other.presentation.as_mut().unwrap().kind = ObjectPresentationKind::Stairs;
    o.ground_items.push(other);
    let state = ClientState::from_snapshot(snap).unwrap();
    let look = tor_client_ascii::describe(&state, &tor_client_common::Palette::default(), -1, 0);
    assert!(look.contains("silver flask"), "{look}");
    assert!(!look.contains("sword"), "{look}");
    let mut app = App::new();
    app.role = AccessRole::Player;
    app.set_state(state);
    app.ready();
    assert_eq!(app.input(Input::Key { key: Key::Pickup }), Effect::None);
    let rows = app.item_rows().join("\n");
    assert!(
        rows.contains("silver flask") && rows.contains("stairs"),
        "{rows}"
    );
    assert!(!rows.contains("sword"), "{rows}");
    assert!(
        matches!(super::request(app.input(Input::Key { key: Key::Enter })),
        Some(Request::Command { command: Command::Act { action: Action::Take { item, .. }, .. }, .. })
        if item == super::item_target(7))
    );
}

fn visual_event(delivery: EffectDelivery, segments: Vec<Vec<Position>>) -> CombatEventView {
    let points: std::collections::BTreeSet<_> = segments.iter().flatten().copied().collect();
    CombatEventView::Effect {
        caster: None,
        ability: None,
        tick: 100,
        timing: EffectTiming::Instant,
        presentation: EffectPresentation::neutral(if delivery == EffectDelivery::Projectile {
            EffectAppearance::Missile
        } else {
            EffectAppearance::Bolt
        }),
        cue: EffectCue::Neutral,
        delivery,
        anchors: points
            .into_iter()
            .map(|p| EffectAnchor {
                key: format!("{}:{}:{}", p.x, p.y, p.z),
                position: p,
            })
            .collect(),
        segments,
    }
}
fn path(xs: &[i32]) -> Vec<Position> {
    xs.iter().map(|&x| Position { x, y: 0, z: 0 }).collect()
}

fn show_effect(app: &mut App, event: CombatEventView) {
    let state = app.state.as_ref().unwrap();
    let mut timeline = tor_client_common::compositor::Timeline::default();
    timeline.push(&StreamUpdate {
        context: state.context().clone(),
        actor: state.actor(),
        branch: state.branch().clone(),
        cursor: state.cursor(),
        body: UpdateBody::Outcome {
            facts: OutcomeFacts {
                self_target: state.state().observation.self_target,
                status: None,
                actor_names: vec![],
                facts: vec![OutcomeFact::Combat {
                    event,
                    basic_attack: false,
                }],
            },
            event: None,
            visual_changed: false,
        },
    });
    app.playback.record(&timeline, state, &app.palette);
}

fn push_effect(
    animations: &mut tor_client_ascii::effects::EffectAnimations,
    event: CombatEventView,
) {
    let CombatEventView::Effect {
        anchors,
        delivery,
        presentation,
        segments,
        ..
    } = event
    else {
        panic!("expected effect")
    };
    animations.push_disclosed(&anchors, delivery, &presentation, &segments);
}

#[test]
fn ascii_zap_trail_and_missile_advance_without_changing_the_map() {
    use std::time::Duration;
    let mut a = app();
    let original = a.state.as_ref().unwrap().state().clone();
    let mut canvas = render::Canvas::default();
    canvas.draw(&a);
    let baseline = canvas.pixels.clone();
    show_effect(
        &mut a,
        visual_event(EffectDelivery::Ray, vec![path(&[-2, -1, 0, 1])]),
    );
    let o = &a.state.as_ref().unwrap().state().observation;
    assert_eq!(a.playback.glyphs(o, &a.palette).len(), 1);
    assert!(a.playback.advance(Duration::from_millis(109)));
    assert_eq!(a.playback.glyphs(o, &a.palette).len(), 1);
    assert!(a.playback.advance(Duration::from_millis(1)));
    assert_eq!(
        a.playback
            .glyphs(o, &a.palette)
            .iter()
            .map(|g| g.glyph)
            .collect::<Vec<_>>(),
        vec!['-', '-']
    );
    canvas.draw(&a);
    assert!(canvas.pixels != baseline, "zap must be painted on map");
    a.playback.advance(Duration::from_millis(330));
    assert_eq!(
        a.playback.glyphs(o, &a.palette).len(),
        4,
        "hold the completed trail beyond the last travel step"
    );
    a.playback.advance(Duration::from_millis(249));
    assert_eq!(a.playback.glyphs(o, &a.palette).len(), 4);
    a.playback.advance(Duration::from_millis(1));
    canvas.draw(&a);
    assert!(
        canvas.pixels == baseline,
        "complete redraw restores underlying map"
    );
    assert_eq!(*a.state.as_ref().unwrap().state(), original);
    show_effect(
        &mut a,
        visual_event(EffectDelivery::Projectile, vec![path(&[-2, -1, 0])]),
    );
    a.playback.advance(Duration::from_millis(60));
    let g = a.playback.glyphs(&original.observation, &a.palette);
    assert_eq!(g.len(), 1);
    assert_eq!(g[0].position, path(&[-1])[0]);
    assert_eq!(g[0].glyph, '*');
}

#[test]
fn projectile_beat_leaves_a_blank_step_between_disclosed_runs_and_can_be_skipped() {
    use std::time::Duration;
    let mut a = app();
    show_effect(
        &mut a,
        visual_event(
            EffectDelivery::Projectile,
            vec![path(&[-2, -1]), path(&[2, 3])],
        ),
    );
    let xs = |app: &App| {
        let (view, _) = render::presented_map(app, app.state.as_ref().unwrap());
        render::effect_glyphs(app, view)
            .map(|glyph| glyph.position.x)
            .collect::<Vec<_>>()
    };
    assert_eq!(xs(&a), [-2]);
    assert!(a.playback.advance(Duration::from_millis(60)));
    assert_eq!(xs(&a), [-1]);
    assert!(a.playback.advance(Duration::from_millis(60)));
    assert!(
        xs(&a).is_empty(),
        "no interpolation across an undisclosed run"
    );
    assert!(
        a.playback.current().is_some(),
        "a blank frame is not the landing"
    );
    assert!(a.playback.advance(Duration::from_millis(60)));
    assert_eq!(xs(&a), [2]);
    assert_eq!(a.input(Input::Key { key: Key::Escape }), Effect::None);
    assert!(a.playback.current().is_none());
    assert!(xs(&a).is_empty());
    assert!(!a.playback.advance(Duration::from_millis(60)));
}

#[test]
fn projectile_picture_queue_is_bounded_and_snapshot_clears_it() {
    use std::time::Duration;
    let mut a = app();
    for _ in 0..5 {
        show_effect(
            &mut a,
            visual_event(EffectDelivery::Projectile, vec![path(&[-1, 0])]),
        );
    }
    assert!(a.playback.advance(Duration::from_millis(120)));
    assert!(
        a.playback.current().is_none(),
        "overflow fast-forwards earlier beats"
    );
    show_effect(
        &mut a,
        visual_event(EffectDelivery::Projectile, vec![path(&[0, 1])]),
    );
    let mut replacement = snapshot();
    replacement.context.epoch = 1;
    a.replace_snapshot(replacement).unwrap();
    assert!(a.playback.current().is_none());
    assert!(!a.playback.advance(Duration::from_millis(10)));
}

#[test]
fn ascii_effects_preserve_bounces_break_gaps_and_follow_only_visible_anchor_keys() {
    use std::time::Duration;
    let mut fx = tor_client_ascii::effects::EffectAnimations::default();
    let mut o = view();
    push_effect(
        &mut fx,
        visual_event(
            EffectDelivery::Ray,
            vec![path(&[-2, -1, -2]), path(&[2, 3])],
        ),
    );
    fx.advance(Duration::from_millis(220));
    assert_eq!(
        fx.glyphs(&o)
            .iter()
            .map(|g| g.position.x)
            .collect::<Vec<_>>(),
        vec![-2, -1, -2]
    );
    fx.advance(Duration::from_millis(110));
    assert_eq!(
        fx.glyphs(&o)
            .iter()
            .map(|g| g.position.x)
            .collect::<Vec<_>>(),
        vec![2]
    );
    // Observer's frame changed: use cell keys, not historical coordinates.
    for cell in &mut o.visible_cells {
        cell.position.x += 10;
    }
    assert_eq!(fx.glyphs(&o)[0].position.x, 12);
    o.visible_cells.retain(|cell| cell.key != "2:0:0");
    assert!(
        fx.glyphs(&o).is_empty(),
        "never paint remembered or newly hidden cells"
    );
    fx.clear();
    assert!(fx.glyphs(&view()).is_empty());
}

#[test]
fn ascii_effect_clock_is_frame_rate_independent_and_bounded() {
    use std::time::Duration;
    let e = visual_event(EffectDelivery::Ray, vec![path(&[-2, -1, 0, 1, 2])]);
    let mut a = tor_client_ascii::effects::EffectAnimations::default();
    let mut b = tor_client_ascii::effects::EffectAnimations::default();
    push_effect(&mut a, e.clone());
    push_effect(&mut b, e.clone());
    for _ in 0..22 {
        a.advance(Duration::from_millis(10));
    }
    b.advance(Duration::from_millis(220));
    assert_eq!(a.glyphs(&view()), b.glyphs(&view()));
    for _ in 0..1000 {
        push_effect(&mut a, e.clone());
    }
    assert!(a.glyphs(&view()).len() <= 64 * 5);
    a.advance(Duration::from_secs(3));
    assert!(a.glyphs(&view()).is_empty());
    assert!(!a.advance(Duration::from_millis(1)));
}

#[test]
fn ascii_directional_zap_glyphs_and_snapshot_reset() {
    let mut a = app();
    for (end, glyph) in [
        (Position { x: 0, y: 1, z: 0 }, '|'),
        (Position { x: 1, y: 1, z: 0 }, '\\'),
        (Position { x: 1, y: -1, z: 0 }, '/'),
    ] {
        a.playback.clear();
        show_effect(
            &mut a,
            visual_event(
                EffectDelivery::Ray,
                vec![vec![Position { x: 0, y: 0, z: 0 }, end]],
            ),
        );
        assert_eq!(a.playback.glyphs(&view(), &a.palette)[0].glyph, glyph);
    }
    let mut reset = snapshot();
    reset.context.epoch = 1;
    a.replace_snapshot(reset).unwrap();
    assert!(a.playback.glyphs(&view(), &a.palette).is_empty());
}

#[test]
fn ascii_animation_consumes_ordered_outcome_once_not_retained_picture_and_keeps_input_live() {
    let mut a = app();
    let mut after = view();
    after.combat.as_mut().unwrap().events = vec![visual_event(
        EffectDelivery::Projectile,
        vec![path(&[-2, -1, 0])],
    )];
    // Real effect anchors use opaque 40-hex keys, unlike this older map fixture.
    let mut initial = snapshot();
    for (i, c) in Arc::make_mut(&mut initial.state)
        .observation
        .visible_cells
        .iter_mut()
        .enumerate()
    {
        c.key = format!("{i:040x}");
    }
    let visible = initial.state.observation.clone();
    if let CombatEventView::Effect { anchors, .. } = &mut after.combat.as_mut().unwrap().events[0] {
        for anchor in anchors {
            anchor.key = visible
                .visible_cells
                .iter()
                .find(|c| c.position == anchor.position)
                .unwrap()
                .key
                .clone();
        }
    }
    a.set_state(ClientState::from_snapshot(initial).unwrap());
    outcome(&mut a, 1, &after, None);
    assert_eq!(
        a.playback.glyphs(&visible, &a.palette).len(),
        1,
        "outcome without new picture must animate"
    );
    a.playback.advance(std::time::Duration::from_secs(3));
    update(&mut a, 2, |o| {
        o.combat.as_mut().unwrap().events = after.combat.as_ref().unwrap().events.clone()
    });
    assert!(
        a.playback.glyphs(&view(), &a.palette).is_empty(),
        "picture must not replay effects"
    );
    show_effect(
        &mut a,
        visual_event(EffectDelivery::Ray, vec![path(&[-2, -1, 0])]),
    );
    a.input(Input::Key {
        key: Key::Inventory,
    });
    assert!(a.inventory_open, "cosmetic playback must not block input");
}

#[test]
fn ascii_animation_long_paths_expire_and_areas_are_not_fake_projectiles() {
    use std::time::Duration;
    let mut a = tor_client_ascii::effects::EffectAnimations::default();
    push_effect(
        &mut a,
        visual_event(
            EffectDelivery::Ray,
            vec![vec![path(&[0])[0]; MAX_EFFECT_POINTS]],
        ),
    );
    assert!(!a.glyphs(&view()).is_empty());
    a.advance(Duration::from_millis(1800));
    assert!(a.glyphs(&view()).is_empty());
    push_effect(
        &mut a,
        visual_event(EffectDelivery::Area, vec![path(&[-1, 0, 1])]),
    );
    assert!(a.glyphs(&view()).is_empty());
}

fn teleport_area(form: EffectAppearance, style: &str, xs: &[i32]) -> CombatEventView {
    let mut event = visual_event(EffectDelivery::Area, vec![path(xs)]);
    let CombatEventView::Effect { presentation, .. } = &mut event else {
        unreachable!()
    };
    presentation.form = form;
    presentation.style = Some(style.into());
    event
}

#[test]
fn ascii_teleport_points_are_visible_cosmetics_only() {
    use std::time::Duration;

    for (form, style, glyph) in [
        (EffectAppearance::Flash, "teleport.departure", '*'),
        (EffectAppearance::Halo, "teleport.arrival", 'o'),
    ] {
        let mut a = app();
        let original = a.state.as_ref().unwrap().state().clone();
        let mut canvas = render::Canvas::default();
        canvas.draw(&a);
        let baseline = canvas.pixels.clone();
        show_effect(&mut a, teleport_area(form, style, &[-1]));
        let o = &original.observation;
        let glyphs = a.playback.glyphs(o, &a.palette);
        assert_eq!(glyphs.len(), 1, "{style} should paint one endpoint");
        assert_eq!(
            (glyphs[0].position, glyphs[0].glyph),
            (path(&[-1])[0], glyph)
        );
        canvas.draw(&a);
        assert!(canvas.pixels != baseline);
        let mut hidden = o.clone();
        hidden
            .visible_cells
            .retain(|cell| cell.position != path(&[-1])[0]);
        assert!(a.playback.glyphs(&hidden, &a.palette).is_empty());
        a.playback.advance(Duration::from_millis(179));
        assert_eq!(a.playback.glyphs(o, &a.palette).len(), 1);
        a.playback.advance(Duration::from_millis(1));
        canvas.draw(&a);
        assert!(canvas.pixels == baseline);
        assert_eq!(*a.state.as_ref().unwrap().state(), original);
    }
}

#[test]
fn ascii_teleport_point_rejects_other_areas() {
    let mut a = tor_client_ascii::effects::EffectAnimations::default();
    for (form, style, xs) in [
        (EffectAppearance::Halo, "teleport.departure", &[-1][..]),
        (EffectAppearance::Flash, "other.departure", &[-1][..]),
        (EffectAppearance::Flash, "teleport.departure", &[-1, 0][..]),
    ] {
        push_effect(&mut a, teleport_area(form, style, xs));
        assert!(a.glyphs(&view()).is_empty(), "{style} should not paint");
    }

    let mut mismatch = teleport_area(EffectAppearance::Halo, "teleport.arrival", &[-1]);
    let CombatEventView::Effect { anchors, .. } = &mut mismatch else {
        unreachable!()
    };
    anchors[0].position = path(&[0])[0];
    push_effect(&mut a, mismatch);
    assert!(a.glyphs(&view()).is_empty(), "anchor must match point");
}

#[test]
fn ascii_effects_reject_ambiguous_portal_anchors_and_use_current_frame_direction() {
    let mut a = tor_client_ascii::effects::EffectAnimations::default();
    push_effect(
        &mut a,
        visual_event(EffectDelivery::Ray, vec![path(&[-2, -1])]),
    );
    let mut o = view();
    let mut duplicate = o
        .visible_cells
        .iter()
        .find(|c| c.key == "-2:0:0")
        .unwrap()
        .clone();
    duplicate.position = Position { x: 8, y: 8, z: 0 };
    o.visible_cells.push(duplicate);
    assert!(
        a.glyphs(&o).is_empty(),
        "an ambiguous physical key must not select an arbitrary portal image"
    );
    o.visible_cells.reverse();
    assert!(
        a.glyphs(&o).is_empty(),
        "ambiguity handling must be order independent"
    );
    o = view();
    for c in &mut o.visible_cells {
        let p = c.position;
        c.position = Position {
            x: -p.y,
            y: p.x,
            z: p.z,
        };
    }
    assert_eq!(
        a.glyphs(&o)[0].glyph,
        '|',
        "glyph direction follows the observer's current frame"
    );
    o.visible_cells.retain(|c| c.key != "-1:0:0");
    assert_eq!(
        a.glyphs(&o)[0].glyph,
        '*',
        "missing neighbor must not imply direction"
    );
    o = view();
    o.visible_cells
        .iter_mut()
        .find(|c| c.key == "-1:0:0")
        .unwrap()
        .position
        .x = 9;
    assert_eq!(
        a.glyphs(&o)[0].glyph,
        '*',
        "disconnected current images must not imply a continuous ray"
    );
}

#[test]
fn ascii_effects_ambiguous_neighbor_uses_generic_glyph() {
    let mut a = tor_client_ascii::effects::EffectAnimations::default();
    push_effect(
        &mut a,
        visual_event(EffectDelivery::Ray, vec![path(&[-2, -1])]),
    );
    let mut o = view();
    let mut duplicate = o
        .visible_cells
        .iter()
        .find(|c| c.key == "-1:0:0")
        .unwrap()
        .clone();
    duplicate.position = Position { x: 8, y: 8, z: 0 };
    o.visible_cells.push(duplicate);
    assert_eq!(a.glyphs(&o)[0].glyph, '*');
}

#[test]
fn flying_object_glyph_rechecks_the_current_palette() {
    let mut event = visual_event(EffectDelivery::Projectile, vec![path(&[0, 1])]);
    let CombatEventView::Effect { presentation, .. } = &mut event else {
        unreachable!()
    };
    presentation.object = Some(ObjectPresentation {
        name: "arrow".into(),
        asset: Some("item.weapon.arrow".into()),
        kind: ObjectPresentationKind::Item {
            class: ItemClass::Weapon,
        },
    });
    let mut fx = tor_client_ascii::effects::EffectAnimations::default();
    push_effect(&mut fx, event.clone());
    let o = view();
    let mut palette = tor_client_common::Palette::default();
    assert_eq!(fx.glyphs_with_palette(&o, &palette)[0].glyph, '*');
    palette.apply(&PaletteUpdate {
        revision: 1,
        body: PaletteBody::Full {
            assets: ["item.weapon.arrow".into()].into_iter().collect(),
        },
    });
    let expected = tor_client_common::presentation::resolve(&palette, Some("item.weapon.arrow"))
        .unwrap()
        .ascii
        .glyph;
    assert_eq!(fx.glyphs_with_palette(&o, &palette)[0].glyph, expected);
    palette.apply(&PaletteUpdate {
        revision: 2,
        body: PaletteBody::Full {
            assets: Default::default(),
        },
    });
    assert_eq!(fx.glyphs_with_palette(&o, &palette)[0].glyph, '*');
}

#[test]
fn server_user_messages_reach_the_top_rows_with_this_clients_keys() {
    let mut app = app();
    let state = app.state.as_ref().unwrap();
    let observation = &state.state().observation;
    let facts = OutcomeFacts {
        self_target: observation.self_target,
        status: None,
        actor_names: vec![],
        facts: vec![
            OutcomeFact::UserMessage {
                style: UserMessageStyle::Tutorial,
                segments: vec![
                    UserMessageSegment::Text("Press ".into()),
                    UserMessageSegment::Control(ControlHint::PickUp),
                    UserMessageSegment::Text(" to pick it up.".into()),
                ],
            },
            OutcomeFact::UserMessage {
                style: UserMessageStyle::Hint,
                segments: vec![
                    UserMessageSegment::Control(ControlHint::Travel),
                    UserMessageSegment::Text(" travels; ".into()),
                    UserMessageSegment::Control(ControlHint::Help),
                    UserMessageSegment::Text(" lists keys.".into()),
                ],
            },
            OutcomeFact::UserMessage {
                style: UserMessageStyle::Narration,
                segments: vec![UserMessageSegment::Text("The torches gutter.".into())],
            },
        ],
    };
    let update = StreamUpdate {
        context: state.context().clone(),
        actor: observation.actor,
        branch: state.branch().clone(),
        cursor: StreamCursor {
            sequence: 1,
            tick: observation.tick,
        },
        body: UpdateBody::Outcome {
            facts,
            event: None,
            visual_changed: false,
        },
    };
    app.update(update).unwrap();
    // Sentences are separated by two spaces, as in every other message.
    assert_eq!(
        app.messages.text(),
        "Tutorial: Press ',' to pick it up.  Hint: '_' travels; '?' lists keys.  \
         The torches gutter."
    );
    let shown = app.messages.shown(true);
    assert!(
        shown[0].starts_with("Tutorial: Press ',' to pick it up."),
        "{shown:?}"
    );
    assert!(shown.join(" ").contains("The torches gutter."), "{shown:?}");
    for &control in ControlHint::ALL {
        let key = tor_client_ascii::messages::control_key(control);
        assert!(
            key.contains('\'') || control == ControlHint::Move,
            "{control:?} names a quoted key: {key}"
        );
    }
    render::Canvas::default().draw(&app);
}

#[test]
fn inventory_and_drop_picker_page_without_spending_time() {
    let mut snapshot = snapshot();
    let o = &mut Arc::make_mut(&mut snapshot.state).observation;
    let potion = o.inventory[0].clone();
    let armor = o.inventory[1].clone();
    for i in 10..40 {
        o.inventory.push(ItemView {
            id: super::item_target(i),
            name: format!("very long fixture potion {i} {}", "x".repeat(160)),
            ..potion.clone()
        });
    }
    let mut app = App::new();
    app.role = AccessRole::Player;
    app.set_state(ClientState::from_snapshot(snapshot.clone()).unwrap());
    app.ready();
    let press = |app: &mut App, key| app.input(Input::Key { key });
    assert_eq!(press(&mut app, Key::Inventory), Effect::None);
    let (page, _, first) = app.inventory_list();
    assert_eq!(page, "Page 1/2");
    assert_eq!(first.len(), 25);
    assert_eq!(first[0].id, armor.id);

    assert_eq!(press(&mut app, Key::Descend), Effect::None);
    let (page, highlighted, second) = app.inventory_list();
    assert_eq!(page, "Page 2/2");
    let selected = second[highlighted.unwrap()].clone();
    assert_eq!(press(&mut app, Key::Enter), Effect::None);
    let details = app.inventory_detail_lines().unwrap();
    assert!(details.len() > 1);
    assert!(details.iter().all(|line| line.chars().count() <= 64));
    let without_spaces = |text: &str| {
        text.chars()
            .filter(|c| !c.is_whitespace())
            .collect::<String>()
    };
    assert_eq!(
        without_spaces(&details.concat()),
        without_spaces(&selected.long())
    );

    Arc::make_mut(&mut snapshot.state)
        .observation
        .inventory
        .push(ItemView {
            id: super::item_target(40),
            ..armor
        });
    app.set_state(ClientState::from_snapshot(snapshot.clone()).unwrap());
    let (_, highlighted, refreshed) = app.inventory_list();
    assert_eq!(refreshed[highlighted.unwrap()].id, selected.id);
    assert_eq!(
        without_spaces(&app.inventory_detail_lines().unwrap().concat()),
        without_spaces(&selected.long())
    );
    Arc::make_mut(&mut snapshot.state)
        .observation
        .inventory
        .retain(|entry| entry.id != selected.id);
    app.set_state(ClientState::from_snapshot(snapshot).unwrap());
    assert!(
        app.inventory_detail_lines().is_none(),
        "a removed item must not retarget details to another"
    );
    assert_eq!(press(&mut app, Key::Escape), Effect::None);
    assert!(!app.inventory_open);

    assert_eq!(press(&mut app, Key::Drop), Effect::None);
    assert_eq!(app.item_picker_page(), ("Page 1/3".into(), 0..11));
    assert_eq!(press(&mut app, Key::Descend), Effect::None);
    assert_eq!(app.item_picker_page(), ("Page 2/3".into(), 11..22));
    assert_eq!(app.selected, 11);
    assert_eq!(press(&mut app, Key::Ascend), Effect::None);
    assert_eq!(app.selected, 0);
    assert_eq!(app.state.as_ref().unwrap().state().observation.tick, 100);
}

#[test]
fn ordinary_transfer_picker_refresh_keeps_the_same_item_across_pages() {
    let mut start = snapshot();
    let inventory = &mut Arc::make_mut(&mut start.state).observation.inventory;
    let potion = inventory[0].clone();
    for i in 10..35 {
        inventory.push(ItemView {
            id: super::item_target(i),
            name: format!("potion {i}"),
            quantity: 4,
            ..potion.clone()
        });
    }
    let mut app = App::new();
    app.role = AccessRole::Player;
    app.set_state(ClientState::from_snapshot(start).unwrap());
    app.ready();
    let press = |app: &mut App, key| app.input(Input::Key { key });
    assert_eq!(press(&mut app, Key::Drop), Effect::None);
    assert_eq!(press(&mut app, Key::Descend), Effect::None);
    assert_eq!(app.item_picker_page().0, "Page 2/3");
    let chosen = app.pickup[app.selected].id;
    assert_eq!(app.input(Input::Text { text: "2".into() }), Effect::None);

    update(&mut app, 1, |o| o.inventory.reverse());
    assert_eq!(app.item_picker_page().0, "Page 2/3");
    assert_eq!(app.pickup[app.selected].id, chosen);
    assert_eq!(app.quantity, "2");

    update(&mut app, 2, |o| {
        let index = o
            .inventory
            .iter()
            .position(|item| item.id == chosen)
            .unwrap();
        let entry = o.inventory.remove(index);
        o.inventory.insert(0, entry);
    });
    assert_eq!(app.item_picker_page().0, "Page 1/3");
    assert_eq!(app.pickup[app.selected].id, chosen);
    assert_eq!(app.quantity, "2");

    update(&mut app, 3, |o| {
        o.inventory.retain(|entry| entry.id != chosen)
    });
    assert!(
        app.pickup.is_empty(),
        "do not silently retarget an armed transfer"
    );
    assert_eq!(press(&mut app, Key::Enter), Effect::None);
}

#[test]
fn ordinary_transfer_picker_does_not_follow_a_new_cell_or_unreachable_item() {
    let mut drop = app();
    assert_eq!(drop.input(Input::Key { key: Key::Drop }), Effect::None);
    update(&mut drop, 1, |o| {
        let cell = o
            .visible_cells
            .iter_mut()
            .find(|c| c.position == o.position)
            .unwrap();
        cell.key = "different-physical-cell-same-relative-coordinate".into();
    });
    assert!(
        drop.pickup.is_empty(),
        "do not carry a drop into another cell"
    );

    let mut start = snapshot();
    let ground = &mut Arc::make_mut(&mut start.state).observation.ground_items;
    let mut second = ground[0].clone();
    second.item.id = super::item_target(8);
    ground.push(second);
    let mut pickup = App::new();
    pickup.role = AccessRole::Player;
    pickup.set_state(ClientState::from_snapshot(start).unwrap());
    pickup.ready();
    assert_eq!(pickup.input(Input::Key { key: Key::Pickup }), Effect::None);
    assert_eq!(pickup.pickup.len(), 2);
    let chosen = pickup.pickup[pickup.selected].id;
    update(&mut pickup, 1, |o| o.ground_items.reverse());
    assert_eq!(
        pickup.pickup.get(pickup.selected).map(|row| row.id),
        Some(chosen)
    );
    update(&mut pickup, 2, |o| {
        o.ground_items
            .iter_mut()
            .find(|row| row.item.id == chosen)
            .unwrap()
            .reachable = false;
    });
    assert!(
        pickup.pickup.is_empty(),
        "do not substitute a reachable stack"
    );
}

#[test]
fn a_refreshed_drop_submits_the_displayed_item_and_explicit_count() {
    let mut drop = app();
    update(&mut drop, 1, |o| o.inventory[1].quantity = 3);
    assert_eq!(drop.input(Input::Key { key: Key::Drop }), Effect::None);
    assert_eq!(drop.input(Input::Key { key: Key::Down }), Effect::None);
    let chosen = drop.pickup[drop.selected].id;
    assert_eq!(drop.input(Input::Text { text: "2".into() }), Effect::None);
    update(&mut drop, 2, |o| o.inventory.swap(0, 1));
    assert!(matches!(
        super::request(drop.input(Input::Key { key: Key::Enter })),
        Some(Request::Command {
            command: Command::Act { action: Action::Drop { item, quantity: Some(2) }, .. },
            ..
        }) if item == chosen
    ));
}

#[test]
fn inventory_details_wrap_whole_words_and_scroll_to_the_last_line() {
    let mut snapshot = snapshot();
    let view = &mut Arc::make_mut(&mut snapshot.state).observation;
    let armor = view.inventory[1].clone();
    let first_word = "x".repeat(54);
    let words = (0..31)
        .map(|i| format!("label{i:02}{}", "y".repeat(26)))
        .collect::<Vec<_>>();
    view.inventory = vec![ItemView {
        name: format!("{first_word} {}", words.join(" ")),
        ..armor
    }];
    let mut app = App::new();
    app.role = AccessRole::Player;
    app.set_state(ClientState::from_snapshot(snapshot.clone()).unwrap());
    app.ready();
    let key = |app: &mut App, key| app.input(Input::Key { key });
    assert_eq!(key(&mut app, Key::Inventory), Effect::None);
    assert_eq!(key(&mut app, Key::Enter), Effect::None);
    let top = app.inventory_detail_lines().unwrap();
    assert!(
        top[0].ends_with(&first_word),
        "a fitting word should not split"
    );
    assert_eq!(top[1], words[0]);
    assert_eq!(top.len(), 25);
    for _ in 0..50 {
        assert_eq!(key(&mut app, Key::Down), Effect::None);
    }
    let bottom = app.inventory_detail_lines().unwrap();
    assert!(bottom.iter().any(|row| row.contains(&words[30])));
    assert_eq!(key(&mut app, Key::OlderHistory), Effect::None);
    assert_eq!(app.inventory_detail_lines().unwrap(), top);
    assert_eq!(key(&mut app, Key::RecentHistory), Effect::None);
    assert_eq!(app.inventory_detail_lines().unwrap(), bottom);

    // A refresh of the same item can replace a long set of disclosed details.
    // Scroll from the effective displayed row, not the old out-of-range offset.
    Arc::make_mut(&mut snapshot.state).observation.inventory[0].name =
        format!("{first_word} {}", words[..25].join(" "));
    app.set_state(ClientState::from_snapshot(snapshot).unwrap());
    assert_eq!(app.inventory_detail_lines().unwrap()[0], words[0]);
    assert_eq!(key(&mut app, Key::Up), Effect::None);
    assert!(app.inventory_detail_lines().unwrap()[0].ends_with(&first_word));
    assert_eq!(app.state.as_ref().unwrap().state().observation.tick, 100);
    render::Canvas::default().draw(&app);
}

#[test]
fn disclosed_inventory_and_pickup_names_do_not_change_the_selected_instance() {
    let mut snap = snapshot();
    let view = &mut Arc::make_mut(&mut snap.state).observation;
    let item = &mut view.ground_items[0].item;
    let picked_up = item.id;
    item.knowledge.buc = BucStatus::Uncursed;
    item.knowledge.enchantments.hit = Some(0);
    item.knowledge.enchantments.damage = Some(0);
    let mut other = view.ground_items[0].clone();
    other.item.id = super::item_target(88);
    other.item.knowledge = ItemKnowledge::default();
    view.ground_items.push(other);
    let carried = &mut view.inventory[1];
    carried.knowledge.condition.corrosion = Some(2);
    let state = ClientState::from_snapshot(snap).unwrap();
    let look = tor_client_ascii::describe(&state, &tor_client_common::Palette::default(), -1, 0);
    assert!(look.contains("uncursed +0 sword"), "{look}");
    let mut app = App::new();
    app.role = AccessRole::Player;
    app.set_state(state);
    app.ready();
    let entries =
        tor_client_ascii::inventory_entries(&app, &app.state.as_ref().unwrap().state().observation);
    assert_eq!(entries[1].short(), "b - a rusted mail");
    assert!(entries[1].long().contains("rusted"));
    assert_eq!(app.input(Input::Key { key: Key::Pickup }), Effect::None);
    assert!(app
        .item_rows()
        .iter()
        .any(|row| row.contains("uncursed +0 sword")));
    assert!(
        matches!(super::request(app.input(Input::Key { key: Key::Enter })),
        Some(Request::Command { command: Command::Act { action: Action::Take { item, .. }, .. }, .. })
        if item == picked_up)
    );
}
