//! Scenario hook contracts with a fake host. Luau-specific behavior is owned
//! by `tor-scripting`; these tests pin the language-independent boundary.

use super::*;
use crate::checkpoint::{SharedState, Snapshot};
use crate::{Action, Game};
use std::collections::{BTreeMap, BTreeSet};
use std::num::NonZeroU64;
use std::sync::{Arc, Mutex};
use tor_world::{Direction, Location, Position, RegionId};

fn at(x: i32) -> Location {
    Location {
        region: RegionId(1),
        position: Position { x, y: 1, z: 0 },
    }
}

type Reply =
    dyn Fn(ScriptView<'_>, &HookCall<'_>) -> Result<Vec<ScriptEffect>, FailureReason> + Send + Sync;

/// One recorded call: handler, tick, facts and boundary.
type Call = (HandlerId, u64, Vec<HookFact>, u8);

/// Records every call; answers with a closure.
struct FakeHost {
    reply: Box<Reply>,
    calls: Mutex<Vec<Call>>,
}

impl HookHost for FakeHost {
    fn dispatch(
        &self,
        view: ScriptView<'_>,
        call: HookCall<'_>,
        budget: &mut WorkBudget,
    ) -> Result<HookOutput, FailureReason> {
        self.calls.lock().unwrap().push((
            call.handler,
            view.tick(),
            call.facts.to_vec(),
            call.depth,
        ));
        if !budget.charge(10) {
            return Err(FailureReason::Budget);
        }
        let effects = (self.reply)(view, &call)?;
        Ok(HookOutput {
            effects,
            rng: view.state().rng(),
        })
    }
}

fn host(
    reply: impl Fn(ScriptView<'_>, &HookCall<'_>) -> Result<Vec<ScriptEffect>, FailureReason>
        + Send
        + Sync
        + 'static,
) -> Arc<FakeHost> {
    Arc::new(FakeHost {
        reply: Box::new(reply),
        calls: Mutex::new(Vec::new()),
    })
}

fn schema() -> VariableSchema {
    VariableSchema {
        variables: BTreeMap::from([
            ("seen".into(), (ScopeKind::Scenario, ValueType::Bool)),
            ("count".into(), (ScopeKind::Scenario, ValueType::Int)),
        ]),
    }
}

fn bind(kind: HookKind, key: FilterKey, handler: u32) -> Binding {
    Binding {
        kind,
        key,
        actors: ActorClass::Character,
        handler: HandlerId(handler),
        owner: None,
        once: false,
    }
}

/// A character in the two-room fixture at x = 1, scripted with `bindings`.
fn scripted(bindings: Vec<Binding>, host: Option<Arc<FakeHost>>) -> (Game, ActorId) {
    let mut game = Game::two_room(42, crate::test_creatures::content());
    let actor = game
        .spawn_actor(at(1), NonZeroU64::new(100).unwrap())
        .unwrap();
    game.configure_run(actor, BTreeSet::from([actor]), BTreeMap::new())
        .unwrap();
    game.install_scripts(ScriptSetup {
        handlers: 4,
        schema: schema(),
        bindings,
        defaults: vec![("count".into(), Value::Int(0))],
    })
    .unwrap();
    if let Some(host) = host {
        game.set_hook_host(HookPort::new(host));
    }
    (game, actor)
}

fn message(text: &str) -> ScriptEffect {
    ScriptEffect::Message {
        audience: Audience::Characters,
        style: MessageStyle::Tutorial,
        segments: vec![MessageSegment::Text(text.into())],
    }
}

fn set_count(value: i64) -> ScriptEffect {
    ScriptEffect::SetVar {
        scope: VarScope::Scenario,
        name: "count".into(),
        value: Value::Int(value),
    }
}

#[test]
fn unscripted_games_never_build_facts_or_call_a_host() {
    let mut game = Game::two_room(42, crate::test_creatures::content());
    let actor = game
        .spawn_actor(at(1), NonZeroU64::new(100).unwrap())
        .unwrap();
    let before = crate::diagnostics::work_counts();
    game.act(actor, Action::Move(Direction::East)).unwrap();
    game.act(actor, Action::Wait).unwrap();
    let after = crate::diagnostics::work_counts();
    // An unscripted site is one mask test: no lookup, fact or call.
    assert_eq!(after.hook_lookups, before.hook_lookups);
    assert_eq!(after.hook_facts_noted, before.hook_facts_noted);
    assert_eq!(after.hook_handler_calls, before.hook_handler_calls);
    assert_eq!(game.hook_mask, 0);
    let snapshot = game.checkpoint(&mut SharedState::default());
    let json = serde_json::to_value(&snapshot).unwrap();
    assert!(
        json.get("script").is_none(),
        "unscripted saves are unchanged"
    );
}

#[test]
fn a_cell_binding_hears_only_its_cell_at_the_exact_tick() {
    let fake = host(|_, _| Ok(vec![message("You found the spot.")]));
    let (mut game, actor) = scripted(
        vec![bind(HookKind::Moved, FilterKey::Cell(at(3)), 1)],
        Some(fake.clone()),
    );
    game.act(actor, Action::Move(Direction::East)).unwrap();
    assert!(fake.calls.lock().unwrap().is_empty(), "x = 2 is not bound");
    assert!(game.take_script_report().is_empty());
    let tick = game.tick();
    game.act(actor, Action::Move(Direction::East)).unwrap();
    let calls = fake.calls.lock().unwrap().clone();
    assert_eq!(calls.len(), 1);
    let (handler, call_tick, facts, depth) = &calls[0];
    assert_eq!((*handler, *depth), (HandlerId(1), 0));
    assert_eq!(*call_tick, tick, "handlers run at the action's boundary");
    assert_eq!(
        facts[0].subject,
        FactSubject::Moved {
            from: at(2),
            to: at(3)
        }
    );
    let report = game.take_script_report();
    assert_eq!(report.messages.len(), 1);
    assert_eq!(report.dispatches.len(), 1);
}

#[test]
fn unsubscribed_kinds_and_unmatched_keys_cost_no_fact_and_no_call() {
    let fake = host(|_, _| Ok(vec![]));
    let (mut game, actor) = scripted(
        vec![bind(HookKind::Moved, FilterKey::Cell(at(4)), 0)],
        Some(fake.clone()),
    );
    // Waiting is not subscribed: the mask test alone rejects it.
    let before = crate::diagnostics::work_counts();
    game.act(actor, Action::Wait).unwrap();
    let after = crate::diagnostics::work_counts();
    assert_eq!(after.hook_lookups, before.hook_lookups);
    // Moving is subscribed, but only the bound cell's class is looked up and
    // nothing matches x = 2: one lookup, no fact, no call.
    game.act(actor, Action::Move(Direction::East)).unwrap();
    let moved = crate::diagnostics::work_counts();
    assert_eq!(moved.hook_lookups, after.hook_lookups + 1);
    assert_eq!(moved.hook_facts_noted, after.hook_facts_noted);
    assert_eq!(moved.hook_handler_calls, after.hook_handler_calls);
    assert!(fake.calls.lock().unwrap().is_empty());
}

#[test]
fn roots_without_world_effects_never_clone_the_game() {
    let fake = host(|_, _| Ok(vec![message("noted"), set_count(1)]));
    let (mut game, actor) = scripted(
        vec![bind(HookKind::Moved, FilterKey::Any, 0)],
        Some(fake.clone()),
    );
    let before = crate::diagnostics::work_counts();
    game.note_moved(actor, at(1), at(2));
    game.settle_script_hooks().unwrap();
    let after = crate::diagnostics::work_counts();
    assert_eq!(fake.calls.lock().unwrap().len(), 1);
    assert_eq!(
        after.game_clones, before.game_clones,
        "messages and variables need no checkpoint"
    );
    assert_eq!(
        game.script_state()
            .unwrap()
            .var(VarScope::Scenario, "count"),
        Some(&Value::Int(1))
    );
}

#[test]
fn a_world_effect_checkpoints_once_and_a_rejected_root_restores_it() {
    let mut game = Game::two_room_with_doorway(42, crate::test_creatures::content());
    let actor = game
        .spawn_actor(at(1), NonZeroU64::new(100).unwrap())
        .unwrap();
    game.install_scripts(ScriptSetup {
        handlers: 1,
        schema: schema(),
        bindings: vec![Binding {
            actors: ActorClass::Any,
            ..bind(HookKind::Moved, FilterKey::Any, 0)
        }],
        defaults: vec![],
    })
    .unwrap();
    let door = at(5);
    // Two world effects, then an invariant violation: one checkpoint, and the
    // door and variable are both restored.
    let fake = host(move |_, _| {
        Ok(vec![
            set_count(3),
            ScriptEffect::SetDoor {
                at: door,
                open: false,
            },
            ScriptEffect::SetDoor {
                at: door,
                open: true,
            },
            ScriptEffect::Teleport {
                actor: ActorId(999),
                to: at(1),
            },
        ])
    });
    game.set_hook_host(HookPort::new(fake));
    let open = game.world.door(door).unwrap().open;
    let before = crate::diagnostics::work_counts();
    game.note_moved(actor, at(1), at(2));
    game.settle_script_hooks().unwrap();
    let after = crate::diagnostics::work_counts();
    assert_eq!(after.game_clones - before.game_clones, 1);
    assert_eq!(game.world.door(door).unwrap().open, open);
    assert_eq!(
        game.script_state()
            .unwrap()
            .var(VarScope::Scenario, "count"),
        None
    );
    let report = game.take_script_report();
    assert_eq!(report.failures.len(), 1);
    assert!(report.messages.is_empty() && report.dispatches.is_empty());
}

#[test]
fn actor_class_filters_characters_from_creatures() {
    let fake = host(|_, _| Ok(vec![]));
    let mut creatures = bind(HookKind::Moved, FilterKey::Any, 0);
    creatures.actors = ActorClass::Creature;
    let (mut game, actor) = scripted(vec![creatures], Some(fake.clone()));
    game.act(actor, Action::Move(Direction::East)).unwrap();
    assert!(fake.calls.lock().unwrap().is_empty());
}

#[test]
fn a_failed_root_changes_nothing_and_its_siblings_still_apply() {
    let fake = host(|_, call| match call.handler.0 {
        0 => Ok(vec![set_count(7), message("never shown")]),
        _ => Err(FailureReason::Error("boom".into())),
    });
    let mut failing = bind(HookKind::Moved, FilterKey::Any, 1);
    failing.once = true;
    let (mut game, actor) = scripted(
        vec![bind(HookKind::Moved, FilterKey::Any, 0), failing],
        Some(fake),
    );
    game.act(actor, Action::Move(Direction::East)).unwrap();
    let state = game.script_state().unwrap();
    assert_eq!(state.var(VarScope::Scenario, "count"), Some(&Value::Int(7)));
    assert!(
        state.binding(BindingId(2)).is_some(),
        "a once binding is retired only by a successful root"
    );
    let report = game.take_script_report();
    assert_eq!(report.messages.len(), 1);
    assert_eq!(report.failures.len(), 1);
    assert_eq!(report.failures[0].handler, HandlerId(1));
    assert_eq!(
        report.failures[0].reason,
        FailureReason::Error("boom".into())
    );
}

#[test]
fn an_invariant_violation_rejects_every_effect_of_its_root() {
    let fake = host(|_, _| {
        Ok(vec![
            set_count(3),
            ScriptEffect::Teleport {
                actor: ActorId(1),
                to: Location {
                    region: RegionId(1),
                    position: Position { x: 99, y: 99, z: 0 },
                },
            },
        ])
    });
    let (mut game, actor) = scripted(vec![bind(HookKind::Moved, FilterKey::Any, 0)], Some(fake));
    game.act(actor, Action::Move(Direction::East)).unwrap();
    assert_eq!(
        game.script_state()
            .unwrap()
            .var(VarScope::Scenario, "count"),
        Some(&Value::Int(0))
    );
    let report = game.take_script_report();
    assert!(matches!(
        report.failures[0].reason,
        FailureReason::Invariant { effect: 1, .. }
    ));
    assert!(report.dispatches.is_empty());
}

#[test]
fn undeclared_or_mistyped_variables_are_invariant_violations() {
    for effect in [
        ScriptEffect::SetVar {
            scope: VarScope::Scenario,
            name: "missing".into(),
            value: Value::Int(1),
        },
        ScriptEffect::SetVar {
            scope: VarScope::Scenario,
            name: "seen".into(),
            value: Value::Int(1),
        },
    ] {
        let fake = host(move |_, _| Ok(vec![effect.clone()]));
        let (mut game, actor) =
            scripted(vec![bind(HookKind::Moved, FilterKey::Any, 0)], Some(fake));
        game.act(actor, Action::Move(Direction::East)).unwrap();
        assert_eq!(game.take_script_report().failures.len(), 1);
    }
}

#[test]
fn scripts_bind_at_runtime_and_once_bindings_retire_themselves() {
    // Handler 0 binds handler 1 to the next cell, once.
    let fake = host(|view, call| match call.handler.0 {
        0 => {
            let mut next = bind(HookKind::Moved, FilterKey::Cell(at(3)), 1);
            next.once = true;
            Ok(vec![ScriptEffect::Bind {
                id: view.state().next_binding(),
                binding: next,
            }])
        }
        _ => Ok(vec![message("next lesson")]),
    });
    let mut first = bind(HookKind::Moved, FilterKey::Cell(at(2)), 0);
    first.once = true;
    let (mut game, actor) = scripted(vec![first], Some(fake.clone()));
    game.act(actor, Action::Move(Direction::East)).unwrap();
    assert!(game.script_state().unwrap().binding(BindingId(1)).is_none());
    assert!(game.script_state().unwrap().binding(BindingId(2)).is_some());
    game.act(actor, Action::Move(Direction::East)).unwrap();
    assert!(game.script_state().unwrap().binding(BindingId(2)).is_none());
    game.act(actor, Action::Move(Direction::West)).unwrap();
    game.act(actor, Action::Move(Direction::East)).unwrap();
    let handlers: Vec<u32> = fake.calls.lock().unwrap().iter().map(|c| c.0 .0).collect();
    assert_eq!(handlers, vec![0, 1], "retired bindings never fire again");
    assert_eq!(
        game.hook_mask, 0,
        "no live bindings leave every site one branch"
    );
}

#[test]
fn a_mispredicted_identity_is_rejected() {
    let fake = host(|_, _| {
        Ok(vec![ScriptEffect::Bind {
            id: BindingId(99),
            binding: bind(HookKind::Waited, FilterKey::Any, 0),
        }])
    });
    let (mut game, actor) = scripted(vec![bind(HookKind::Moved, FilterKey::Any, 0)], Some(fake));
    game.act(actor, Action::Move(Direction::East)).unwrap();
    assert_eq!(game.take_script_report().failures.len(), 1);
    assert!(game
        .script_state()
        .unwrap()
        .binding(BindingId(99))
        .is_none());
}

#[test]
fn cascades_are_bounded_and_a_runaway_cascade_changes_nothing() {
    // Every move teleports back and forth, which is itself a move.
    let fake = host(|view, _| {
        let actor = ActorId(1);
        let here = view.actor_location(actor).unwrap();
        let to = if here == at(2) { at(3) } else { at(2) };
        Ok(vec![ScriptEffect::Teleport { actor, to }, set_count(1)])
    });
    let (mut game, actor) = scripted(
        vec![bind(HookKind::Moved, FilterKey::Any, 0)],
        Some(fake.clone()),
    );
    game.act(actor, Action::Move(Direction::East)).unwrap();
    let report = game.take_script_report();
    assert_eq!(report.failures[0].reason, FailureReason::Cascade);
    assert_eq!(
        fake.calls.lock().unwrap().len(),
        usize::from(MAX_CASCADE_DEPTH) + 1
    );
    assert_eq!(game.actors[&actor].location, at(2), "no teleport survives");
    assert_eq!(
        game.script_state()
            .unwrap()
            .var(VarScope::Scenario, "count"),
        Some(&Value::Int(0))
    );
}

#[test]
fn a_bounded_cascade_applies_with_its_root() {
    // A move to x = 2 teleports to x = 3; that move is heard once more.
    let fake = host(|view, call| {
        let here = view.actor_location(ActorId(1)).unwrap();
        if call.depth == 0 && here == at(2) {
            Ok(vec![ScriptEffect::Teleport {
                actor: ActorId(1),
                to: at(3),
            }])
        } else {
            Ok(vec![set_count(i64::from(call.depth))])
        }
    });
    let (mut game, actor) = scripted(vec![bind(HookKind::Moved, FilterKey::Any, 0)], Some(fake));
    game.act(actor, Action::Move(Direction::East)).unwrap();
    assert_eq!(game.actors[&actor].location, at(3));
    assert_eq!(
        game.script_state()
            .unwrap()
            .var(VarScope::Scenario, "count"),
        Some(&Value::Int(1))
    );
    let depths: Vec<u8> = game
        .take_script_report()
        .dispatches
        .iter()
        .map(|d| d.depth)
        .collect();
    assert_eq!(depths, vec![0, 1]);
}

#[test]
fn exhausting_the_budget_rejects_the_root() {
    let fake = host(|_, _| Err(FailureReason::Budget));
    let (mut game, actor) = scripted(vec![bind(HookKind::Moved, FilterKey::Any, 0)], Some(fake));
    game.act(actor, Action::Move(Direction::East)).unwrap();
    assert_eq!(
        game.take_script_report().failures[0].reason,
        FailureReason::Budget
    );
}

#[test]
fn a_bound_game_without_a_host_reports_instead_of_guessing() {
    let (mut game, actor) = scripted(vec![bind(HookKind::Moved, FilterKey::Any, 0)], None);
    game.act(actor, Action::Move(Direction::East)).unwrap();
    assert_eq!(
        game.take_script_report().failures[0].reason,
        FailureReason::NoHost
    );
}

#[test]
fn timers_fire_at_their_due_tick_and_wake_the_scheduler() {
    let fake = host(|view, call| match call.facts[0].subject {
        FactSubject::None => Ok(vec![ScriptEffect::StartTimer {
            id: view.state().next_timer(),
            handler: HandlerId(2),
            owner: None,
            after: 250,
            arg: 5,
        }]),
        FactSubject::Timer { arg, .. } => Ok(vec![set_count(arg)]),
        _ => Ok(vec![]),
    });
    let (mut game, actor) = scripted(
        vec![bind(HookKind::RunStarted, FilterKey::Any, 0)],
        Some(fake.clone()),
    );
    game.start_scripts().unwrap();
    assert_eq!(game.next_script_timer_tick(), Some(250));
    while game.tick() < 250 {
        game.act(actor, Action::Wait).unwrap();
    }
    let calls = fake.calls.lock().unwrap().clone();
    let timer = calls.iter().find(|c| c.0 == HandlerId(2)).expect("fired");
    assert_eq!(timer.1, 250, "a timer fires at exactly its due tick");
    assert_eq!(
        game.script_state()
            .unwrap()
            .var(VarScope::Scenario, "count"),
        Some(&Value::Int(5))
    );
    assert_eq!(game.next_script_timer_tick(), None);
}

#[test]
fn timers_freeze_with_their_owner_region_and_resume_without_catch_up() {
    let (mut game, actor) = scripted(vec![], None);
    let state = game.script.as_mut().unwrap();
    state
        .start_timer(
            TimerId(1),
            state::Timer {
                handler: HandlerId(0),
                owner: Some(Owner::Region(RegionId(1))),
                arg: 0,
                clock: state::TimerClock::Due(300),
            },
        )
        .unwrap();
    game.tick = 100;
    game.shift_script_timers(RegionId(1), true);
    assert_eq!(game.next_script_timer_tick(), None);
    assert_eq!(
        game.script_state()
            .unwrap()
            .timer(TimerId(1))
            .unwrap()
            .clock,
        state::TimerClock::Frozen { remaining: 200 }
    );
    game.tick = 1_000;
    game.shift_script_timers(RegionId(1), false);
    assert_eq!(game.next_script_timer_tick(), Some(1_200));
    let _ = actor;
}

#[test]
fn scenario_authority_opens_doors_no_actor_can_reach() {
    let mut game = Game::two_room_with_doorway(42, crate::test_creatures::content());
    let actor = game
        .spawn_actor(at(1), NonZeroU64::new(100).unwrap())
        .unwrap();
    game.configure_run(actor, BTreeSet::from([actor]), BTreeMap::new())
        .unwrap();
    game.install_scripts(ScriptSetup {
        handlers: 2,
        schema: schema(),
        bindings: vec![
            bind(HookKind::Waited, FilterKey::Any, 0),
            bind(HookKind::DoorChanged, FilterKey::Any, 1),
        ],
        defaults: vec![],
    })
    .unwrap();
    let door = at(5);
    let fake = host(move |view, call| match call.handler.0 {
        0 => Ok(vec![ScriptEffect::SetDoor {
            at: door,
            open: !view.door_open(door).unwrap(),
        }]),
        _ => Ok(vec![]),
    });
    game.set_hook_host(HookPort::new(fake.clone()));
    let before = game.world.door(door).unwrap().open;
    game.act(actor, Action::Wait).unwrap();
    assert_ne!(game.world.door(door).unwrap().open, before);
    let calls = fake.calls.lock().unwrap();
    assert_eq!(calls.len(), 2, "the script's own door change is a fact too");
    assert_eq!(calls[1].3, 1);
    assert_eq!(calls[1].2[0].actor, None);
}

#[test]
fn end_run_sets_a_terminal_victory() {
    let fake = host(|_, _| {
        Ok(vec![ScriptEffect::EndRun {
            end: RunEnd::Victory,
            actor: Some(ActorId(1)),
            terminal: true,
        }])
    });
    let (mut game, actor) = scripted(
        vec![bind(HookKind::Moved, FilterKey::Cell(at(2)), 0)],
        Some(fake),
    );
    game.act(actor, Action::Move(Direction::East)).unwrap();
    assert!(game.run_outcome().terminal);
    assert_eq!(game.run_outcome().victor, Some(actor));
}

#[test]
fn script_state_survives_checkpoint_and_rebuilds_its_index() {
    let fake = host(|view, _| {
        Ok(vec![
            set_count(9),
            ScriptEffect::Bind {
                id: view.state().next_binding(),
                binding: bind(HookKind::Waited, FilterKey::Any, 3),
            },
            ScriptEffect::StartTimer {
                id: view.state().next_timer(),
                handler: HandlerId(2),
                owner: None,
                after: 10_000,
                arg: 0,
            },
        ])
    });
    let (mut game, actor) = scripted(
        vec![bind(HookKind::Moved, FilterKey::Any, 0)],
        Some(fake.clone()),
    );
    game.act(actor, Action::Move(Direction::East)).unwrap();
    game.take_script_report();
    let mut shared = SharedState::default();
    let snapshot = game.checkpoint(&mut shared);
    let bytes = serde_json::to_vec(&(snapshot, &shared)).unwrap();
    let (snapshot, shared): (Snapshot, SharedState) = serde_json::from_slice(&bytes).unwrap();
    let mut restored =
        Game::restore_checkpoint(snapshot, &shared, crate::test_creatures::content()).unwrap();
    assert_eq!(restored, game);
    assert_eq!(restored.hook_mask, game.hook_mask);
    assert_eq!(
        restored.next_script_timer_tick(),
        game.next_script_timer_tick()
    );
    // The restored game needs its host again; then it behaves identically.
    restored.set_hook_host(HookPort::new(fake));
    game.act(actor, Action::Wait).unwrap();
    restored.act(actor, Action::Wait).unwrap();
    assert_eq!(restored, game);
    assert_eq!(restored.take_script_report(), game.take_script_report());
}

#[test]
fn script_state_rejects_tampered_saves() {
    let (game, _) = scripted(vec![bind(HookKind::Moved, FilterKey::Any, 0)], None);
    let mut json = serde_json::to_value(game.script_state().unwrap()).unwrap();
    json["bindings"][0][1]["handler"] = serde_json::json!(99);
    assert!(serde_json::from_value::<ScriptState>(json).is_err());
    let mut json = serde_json::to_value(game.script_state().unwrap()).unwrap();
    json["vars"][0][1] = serde_json::json!({"text": "zero"});
    assert!(serde_json::from_value::<ScriptState>(json).is_err());
}

#[test]
fn script_random_is_exact_and_rejects_a_zero_bound() {
    let mut a = 7;
    let mut b = 7;
    let draws: Vec<u64> = (0..32).map(|_| script_random(&mut a, 6).unwrap()).collect();
    assert!(draws.iter().all(|&d| d < 6));
    assert_eq!(
        draws,
        (0..32)
            .map(|_| script_random(&mut b, 6).unwrap())
            .collect::<Vec<_>>()
    );
    assert_eq!(script_random(&mut a, 0), None);
}

fn end_run(end: RunEnd, terminal: bool) -> ScriptEffect {
    ScriptEffect::EndRun {
        end,
        actor: Some(ActorId(1)),
        terminal,
    }
}

#[test]
fn a_continuing_victory_keeps_playing_until_a_terminal_end() {
    let replies = std::sync::Mutex::new(vec![
        vec![end_run(RunEnd::Victory, false)],
        vec![end_run(RunEnd::Defeat, true)],
    ]);
    let fake = host(move |_, _| Ok(replies.lock().unwrap().remove(0)));
    let (mut game, actor) = scripted(vec![bind(HookKind::Moved, FilterKey::Any, 0)], Some(fake));
    game.act(actor, Action::Move(Direction::East)).unwrap();
    assert_eq!(game.run_outcome().victor, Some(actor));
    assert!(!game.run_outcome().terminal);
    game.act(actor, Action::Move(Direction::East)).unwrap();
    assert_eq!(
        game.run_outcome().victor,
        Some(actor),
        "the first victor stays"
    );
    assert!(game.run_outcome().terminal);
}

#[test]
fn goals_reach_their_audience_persist_and_clear() {
    let replies = std::sync::Mutex::new(vec![
        vec![ScriptEffect::SetGoal {
            audience: Audience::Characters,
            segments: vec![MessageSegment::Text("Find the exit.".into())],
            cell: Some(at(3)),
        }],
        vec![ScriptEffect::ClearGoal {
            audience: Audience::Actor(ActorId(1)),
        }],
    ]);
    let fake = host(move |_, _| Ok(replies.lock().unwrap().remove(0)));
    let (mut game, actor) = scripted(vec![bind(HookKind::Moved, FilterKey::Any, 0)], Some(fake));
    game.act(actor, Action::Move(Direction::East)).unwrap();
    let goal = game.script_state().unwrap().goal(actor).cloned().unwrap();
    assert_eq!(goal.cell, Some(at(3)));
    let mut shared = SharedState::default();
    let snapshot = game.checkpoint(&mut shared);
    let restored = Game::restore_checkpoint(snapshot, &shared, game.content().clone()).unwrap();
    assert_eq!(restored.script_state().unwrap().goal(actor), Some(&goal));
    game.act(actor, Action::Move(Direction::East)).unwrap();
    assert!(game.script_state().unwrap().goal(actor).is_none());
}

#[test]
fn an_invalid_goal_rejects_its_root() {
    let fake = host(|_, _| {
        Ok(vec![ScriptEffect::SetGoal {
            audience: Audience::Actor(ActorId(404)),
            segments: vec![MessageSegment::Text("Nobody".into())],
            cell: None,
        }])
    });
    let (mut game, actor) = scripted(vec![bind(HookKind::Moved, FilterKey::Any, 0)], Some(fake));
    game.act(actor, Action::Move(Direction::East)).unwrap();
    assert!(game.script_state().unwrap().goal(actor).is_none());
    assert_eq!(game.take_script_report().failures.len(), 1);
}

#[test]
fn taking_the_exit_is_a_fact_scripts_hear() {
    let fake = host(|_, _| Ok(vec![]));
    let (mut game, actor) = scripted(
        vec![bind(HookKind::Escaped, FilterKey::Any, 0)],
        Some(fake.clone()),
    );
    game.note_action_hooks(actor, &crate::OutcomeKind::Escaped);
    game.settle_script_hooks().unwrap();
    let calls = fake.calls.lock().unwrap();
    assert_eq!(calls.len(), 1);
    assert_eq!(calls[0].2[0].subject, FactSubject::Escaped { at: at(1) });
}

fn arena_game() -> (Game, ActorId, ActorId) {
    let mut game = Game::two_room(42, crate::test_creatures::content());
    let left = game
        .spawn_actor(at(1), NonZeroU64::new(100).unwrap())
        .unwrap();
    let right = game
        .spawn_actor(at(3), NonZeroU64::new(100).unwrap())
        .unwrap();
    for (actor, faction) in [(left, "left"), (right, "right")] {
        crate::test_creatures::configure(
            &mut game,
            actor,
            faction,
            crate::test_creatures::species(),
        );
    }
    game.configure_arena_run(left, BTreeSet::from([left, right]), BTreeMap::new())
        .unwrap();
    game.install_scripts(ScriptSetup {
        handlers: 1,
        schema: schema(),
        bindings: vec![Binding {
            actors: ActorClass::Any,
            ..bind(HookKind::Moved, FilterKey::Any, 0)
        }],
        defaults: vec![],
    })
    .unwrap();
    (game, left, right)
}

#[test]
fn scripts_end_arenas_with_a_participant_faction_only() {
    for (winner, accepted) in [(Some("left"), true), (None, true), (Some("nobody"), false)] {
        let (mut game, left, _) = arena_game();
        let winner = winner.map(str::to_owned);
        let reply = winner.clone();
        game.set_hook_host(HookPort::new(host(move |_, _| {
            Ok(vec![ScriptEffect::StopArena {
                winner: reply.clone(),
            }])
        })));
        game.note_moved(left, at(1), at(2));
        game.settle_script_hooks().unwrap();
        let stop = game.arena_run().unwrap().stop().cloned();
        if accepted {
            assert_eq!(stop, Some(crate::arena::ArenaStop::Elimination { winner }));
            assert!(game.run_outcome().terminal);
        } else {
            assert_eq!(stop, None);
            assert_eq!(game.take_script_report().failures.len(), 1);
        }
    }
}

#[test]
fn adventure_effects_are_rejected_in_arenas_and_arena_effects_in_adventures() {
    let (mut game, left, _) = arena_game();
    game.set_hook_host(HookPort::new(host(|_, _| {
        Ok(vec![end_run(RunEnd::Victory, true)])
    })));
    game.note_moved(left, at(1), at(2));
    game.settle_script_hooks().unwrap();
    assert!(game.arena_run().unwrap().stop().is_none());
    assert_eq!(game.take_script_report().failures.len(), 1);

    let fake = host(|_, _| Ok(vec![ScriptEffect::StopArena { winner: None }]));
    let (mut game, actor) = scripted(vec![bind(HookKind::Moved, FilterKey::Any, 0)], Some(fake));
    game.act(actor, Action::Move(Direction::East)).unwrap();
    assert!(!game.run_outcome().terminal);
    assert_eq!(game.take_script_report().failures.len(), 1);
}

#[test]
fn rogue_accounting_freezes_only_the_first_accepted_terminal_victory() {
    use crate::{CurrencyKind, ItemClass, ItemSpec};
    let replies = std::sync::Mutex::new(vec![
        vec![end_run(RunEnd::Victory, false)],
        vec![
            end_run(RunEnd::Victory, true),
            // Fail the whole root after tentatively ending the run.
            set_count(4),
            ScriptEffect::RemoveItem {
                item: crate::ItemId(999),
            },
        ],
        vec![
            end_run(RunEnd::Victory, true),
            end_run(RunEnd::Defeat, true),
        ],
    ]);
    let fake = host(move |_, _| Ok(replies.lock().unwrap().remove(0)));
    let (mut game, actor) = scripted(vec![bind(HookKind::Moved, FilterKey::Any, 0)], Some(fake));
    game.configure_rogue_accounting(actor, crate::run_policy::test_dungeon_span())
        .unwrap();
    let mut coins = ItemSpec::ordinary("item.coin.gold".parse().unwrap(), "gold coin".into());
    coins.class = ItemClass::Coin;
    coins.currency = Some(CurrencyKind::Gold);
    coins.stackable = true;
    game.place_item_stack(51, at(1), Some(actor), 19, coins.clone())
        .unwrap();

    game.act(actor, Action::Move(Direction::East)).unwrap();
    assert_eq!(game.run_outcome().victor, Some(actor));
    assert!(!game.run_outcome().terminal);
    assert!(matches!(
        game.rogue_accounting().unwrap().phase,
        crate::run_policy::RogueAccountingPhase::Playing
    ));

    game.act(actor, Action::Move(Direction::East)).unwrap();
    assert!(!game.run_outcome().terminal);
    assert_eq!(game.take_script_report().failures.len(), 1);
    assert!(matches!(
        game.rogue_accounting().unwrap().phase,
        crate::run_policy::RogueAccountingPhase::Playing
    ));

    game.place_item_stack(52, at(3), Some(actor), 23, coins)
        .unwrap();
    game.act(actor, Action::Move(Direction::West)).unwrap();
    assert!(game.run_outcome().terminal);
    let crate::run_policy::RogueAccountingPhase::Finished {
        ending: crate::run_policy::RogueEnding::Victory,
        inventory: Some(frozen),
        deepest_floor,
        payout: Some(payout),
    } = &game.rogue_accounting().unwrap().phase
    else {
        panic!("expected terminal victory input")
    };
    assert_eq!(frozen.gold, 42);
    assert_eq!((payout.death_tax, payout.final_score), (0, 42));
    assert!(payout.carried_sales.is_empty());
    assert_eq!(deepest_floor.map(std::num::NonZeroU32::get), Some(1));
}

#[test]
fn rogue_accounting_is_explicit_and_unavailable_appraisal_does_not_block_victory() {
    use crate::{CurrencyKind, ItemClass, ItemSpec};
    let (mut game, actor) = scripted(
        vec![bind(HookKind::Moved, FilterKey::Any, 0)],
        Some(host(|_, _| Ok(vec![end_run(RunEnd::Victory, true)]))),
    );
    assert!(game.rogue_accounting().is_none());
    let old = serde_json::json!({"kind":"adventure","state":{"outcome":{
        "victor":null,"deceased":null,"terminal":false
    }}});
    assert_eq!(serde_json::to_value(&game.combat.run).unwrap(), old);
    assert_eq!(
        serde_json::from_value::<crate::run_policy::RunMode>(old).unwrap(),
        game.combat.run
    );
    assert!(game
        .configure_rogue_accounting(ActorId(99), crate::run_policy::test_dungeon_span())
        .is_err());
    assert!(game.rogue_accounting().is_none());
    game.configure_rogue_accounting(actor, crate::run_policy::test_dungeon_span())
        .unwrap();
    assert!(game
        .configure_rogue_accounting(actor, crate::run_policy::test_dungeon_span())
        .is_err());
    let configured = game.clone();
    assert!(game
        .configure_run(actor, BTreeSet::from([actor]), BTreeMap::new())
        .is_err());
    assert_eq!(game, configured);

    let mut coins = ItemSpec::ordinary("item.coin.gold".parse().unwrap(), "gold coin".into());
    coins.class = ItemClass::Coin;
    coins.currency = Some(CurrencyKind::Gold);
    coins.stackable = true;
    game.place_item_stack(51, at(1), Some(actor), u64::MAX, coins.clone())
        .unwrap();
    game.place_item_stack(52, at(1), Some(actor), 1, coins)
        .unwrap();
    game.act(actor, Action::Move(Direction::East)).unwrap();
    assert_eq!(game.run_outcome().victor, Some(actor));
    assert!(game.run_outcome().terminal);
    assert!(matches!(
        game.rogue_accounting().unwrap().phase,
        crate::run_policy::RogueAccountingPhase::Finished {
            ending: crate::run_policy::RogueEnding::Victory,
            inventory: None,
            payout: None,
            ..
        },
    ));

    let mut shared = SharedState::default();
    let saved = game.checkpoint(&mut shared);
    let mut json = serde_json::to_value(&saved).unwrap();
    let restored: Snapshot = serde_json::from_value(json.clone()).unwrap();
    let restored = Game::restore_checkpoint(restored, &shared, game.content().clone()).unwrap();
    assert_eq!(restored.rogue_accounting(), game.rogue_accounting());
    assert_eq!(restored.run_outcome(), game.run_outcome());

    let accounting = &mut json["combat"]["run"]["state"]["scoring"];
    assert!(accounting.is_object());
    accounting["owner"] = serde_json::json!(99);
    let forged: Snapshot = serde_json::from_value(json).unwrap();
    assert!(Game::restore_checkpoint(forged, &shared, game.content().clone()).is_err());
}

#[test]
fn rogue_scoring_depth_freezes_actual_player_visits_after_returning_to_floor_one() {
    use tor_world::{Extent, Passage, ProceduralRegionSpan, Region, World};

    let at = |region, y| Location {
        region: RegionId(region),
        position: Position { x: 0, y, z: 0 },
    };
    let rooms = [1, 2, 3, 4, 5, 6, 99].map(|id| Region {
        id: RegionId(id),
        name: format!("Room {id}"),
        bounds: Extent::new(1, 3, 1).unwrap(),
    });
    let mut world = World::new(rooms.into(), vec![]).unwrap();
    for (left, right) in [(99, 1), (1, 2), (2, 3), (3, 4)] {
        for (from, to, direction) in [
            (left, right, Direction::East),
            (right, left, Direction::West),
        ] {
            world
                .connect(
                    Passage {
                        from: at(from, 1),
                        direction,
                        to: at(to, 1),
                    },
                    0,
                )
                .unwrap();
        }
    }
    let mut game = Game::new(world, 42, crate::test_creatures::content());
    let owner = game
        .spawn_actor(at(1, 1), NonZeroU64::new(100).unwrap())
        .unwrap();
    let other = game
        .spawn_actor(at(5, 1), NonZeroU64::new(100).unwrap())
        .unwrap();
    game.actors.get_mut(&other).unwrap().ready_at = 10_000;
    game.configure_run(owner, BTreeSet::from([owner]), BTreeMap::new())
        .unwrap();
    let dungeon = ProceduralRegionSpan::new(RegionId(1), 2, 3).unwrap();
    game.configure_rogue_accounting(owner, dungeon).unwrap();
    game.install_scripts(ScriptSetup {
        handlers: 1,
        schema: schema(),
        bindings: vec![bind(HookKind::Moved, FilterKey::Cell(at(1, 2)), 0)],
        defaults: vec![],
    })
    .unwrap();
    let hook = host(|_, _| Ok(vec![end_run(RunEnd::Victory, true)]));
    game.set_hook_host(HookPort::new(hook.clone()));

    for (direction, expected) in [
        (Direction::West, 99),
        (Direction::East, 1),
        (Direction::East, 2),
        (Direction::East, 3),
        (Direction::East, 4),
    ] {
        game.act(owner, Action::Move(direction)).unwrap();
        assert_eq!(game.actors[&owner].location.region, RegionId(expected));
    }
    let roundtrip = |game: &Game| {
        let mut shared = SharedState::default();
        let bytes = serde_json::to_vec(&(game.checkpoint(&mut shared), shared)).unwrap();
        let (snapshot, shared) = serde_json::from_slice(&bytes).unwrap();
        Game::restore_checkpoint(snapshot, &shared, game.content().clone()).unwrap()
    };
    let mut game = roundtrip(&game);
    assert_eq!(
        game.actors[&owner].visited,
        [1, 2, 3, 4, 99].map(RegionId).into()
    );
    assert_eq!(game.actors[&other].visited, BTreeSet::from([RegionId(5)]));
    game.set_hook_host(HookPort::new(hook));
    for expected in [3, 2, 1] {
        game.act(owner, Action::Move(Direction::West)).unwrap();
        assert_eq!(game.actors[&owner].location.region, RegionId(expected));
    }
    game.act(owner, Action::Move(Direction::South)).unwrap();
    let restored = roundtrip(&game);
    for state in [&game, &restored] {
        assert!(state.run_outcome().terminal);
        assert!(matches!(
            &state.rogue_accounting().unwrap().phase,
            crate::run_policy::RogueAccountingPhase::Finished { deepest_floor: Some(depth), .. }
                if depth.get() == 2
        ));
    }
}

#[test]
fn rogue_victory_keeps_frozen_inventory_when_appraisal_is_unavailable() {
    use crate::{CurrencyKind, ItemClass, ItemSpec};

    for (gold_on_hand, identity) in [
        (u64::MAX, "item.amulet.amulet-of-yendor"),
        (19, "item.test.unpriced-custom-item"),
    ] {
        let (mut game, actor) = scripted(
            vec![bind(HookKind::Moved, FilterKey::Any, 0)],
            Some(host(|_, _| Ok(vec![end_run(RunEnd::Victory, true)]))),
        );
        game.configure_rogue_accounting(actor, crate::run_policy::test_dungeon_span())
            .unwrap();
        let mut coins = ItemSpec::ordinary("item.coin.gold".parse().unwrap(), "gold coin".into());
        coins.class = ItemClass::Coin;
        coins.currency = Some(CurrencyKind::Gold);
        coins.stackable = true;
        game.place_item_stack(51, at(1), Some(actor), gold_on_hand, coins)
            .unwrap();
        let loot = ItemSpec::ordinary(identity.parse().unwrap(), "loot".into());
        game.place_item_stack(52, at(1), Some(actor), 1, loot)
            .unwrap();

        game.act(actor, Action::Move(Direction::East)).unwrap();
        assert!(game.run_outcome().terminal);
        let crate::run_policy::RogueAccountingPhase::Finished {
            ending: crate::run_policy::RogueEnding::Victory,
            inventory: Some(input),
            payout: None,
            ..
        } = &game.rogue_accounting().unwrap().phase
        else {
            panic!("victory should retain report facts without fabricating a score");
        };
        assert_eq!(input.gold, gold_on_hand);
        assert_eq!(input.items[0].identity.as_str(), identity);
        let report = game.rogue_run_report(actor).unwrap();
        assert_eq!(report.gold(), Some(gold_on_hand));
        assert_eq!(report.final_score(), None);
        assert_eq!(report.items().unwrap().next().unwrap().sale_value, None);

        let mut shared = SharedState::default();
        let bytes = serde_json::to_vec(&game.checkpoint(&mut shared)).unwrap();
        let reopened = Game::restore_checkpoint(
            serde_json::from_slice(&bytes).unwrap(),
            &shared,
            game.content().clone(),
        )
        .unwrap();
        assert_eq!(reopened.rogue_accounting(), game.rogue_accounting());
    }
}

#[test]
fn rogue_confirmed_quit_is_an_owner_only_terminal_result_not_a_save() {
    use crate::run_policy::{RogueAccountingPhase, RogueEnding, RunError};
    use crate::{CurrencyKind, GameError, IntentionOrigin, ItemClass, ItemSpec};

    for authored in [RunEnd::Victory, RunEnd::Defeat] {
        assert_eq!(
            serde_json::to_value(RogueEnding::from(authored)).unwrap(),
            serde_json::to_value(authored).unwrap()
        );
    }
    assert!(serde_json::from_value::<RunEnd>(serde_json::json!("quit")).is_err());

    let (mut game, player) = scripted(vec![], None);
    let not_enabled = game.clone();
    assert_eq!(
        game.confirm_rogue_quit(player),
        Err(GameError::Run(RunError::InvalidControl))
    );
    assert_eq!(game, not_enabled);
    game.configure_rogue_accounting(player, crate::run_policy::test_dungeon_span())
        .unwrap();
    let mut coins = ItemSpec::ordinary("item.coin.gold".parse().unwrap(), "gold coin".into());
    coins.class = ItemClass::Coin;
    coins.currency = Some(CurrencyKind::Gold);
    coins.stackable = true;
    game.place_item_stack(51, at(1), Some(player), 19, coins)
        .unwrap();
    let amulet = ItemSpec::ordinary(
        "item.amulet.amulet-of-yendor".parse().unwrap(),
        "Amulet of Yendor".into(),
    );
    let amulet = game
        .place_item_stack(52, at(1), Some(player), 1, amulet)
        .unwrap();

    let reopen = |game: &Game| {
        let mut shared = SharedState::default();
        let saved = serde_json::to_vec(&game.checkpoint(&mut shared)).unwrap();
        Game::restore_checkpoint(
            serde_json::from_slice(&saved).unwrap(),
            &shared,
            game.content().clone(),
        )
        .unwrap()
    };
    game = reopen(&game);
    assert!(!game.run_outcome().terminal);
    assert!(matches!(
        game.rogue_accounting().unwrap().phase,
        RogueAccountingPhase::Playing
    ));

    let before = game.clone();
    assert_eq!(
        game.confirm_rogue_quit(ActorId(99)),
        Err(GameError::Run(RunError::InvalidControl))
    );
    assert_eq!(game, before);

    game.admit_intention(player, Action::Wait, IntentionOrigin::Human)
        .unwrap();
    let queued = game.clone();
    assert_eq!(
        game.confirm_rogue_quit(player),
        Err(GameError::Run(RunError::InvalidControl))
    );
    assert_eq!(game, queued);
    game.execute_next_intention().unwrap().outcome.unwrap();
    let before_quit = game.clone();

    game.confirm_rogue_quit(player).unwrap();
    assert!(game.run_outcome().terminal);
    assert_eq!(game.run_outcome().deceased, None);
    assert_eq!(game.run_outcome().victor, None);
    assert_eq!(game.next_actor(), None);
    assert!(game.execute_next_intention().is_none());
    let report = game.rogue_run_report(player).unwrap();
    assert_eq!(report.ending, RogueEnding::Quit);
    assert_eq!(report.final_score(), Some(19));
    assert_eq!(report.items().unwrap().next().unwrap().sale_value, None);

    let RogueAccountingPhase::Finished {
        ending: RogueEnding::Quit,
        inventory: Some(input),
        payout: Some(paid),
        deepest_floor: Some(depth),
    } = &game.rogue_accounting().unwrap().phase
    else {
        panic!("expected a terminal quit with payout");
    };
    assert_eq!(depth.get(), 1);
    assert_eq!(input.gold, 19);
    assert_eq!(input.items[0].item, amulet);
    assert_eq!((paid.death_tax, paid.final_score), (0, 19));
    assert!(paid.carried_sales.is_empty());
    let mut without_terminal = game.clone();
    without_terminal.combat.run = before_quit.combat.run.clone();
    assert_eq!(
        without_terminal, before_quit,
        "only terminal accounting may change"
    );

    let mut reopened = reopen(&game);
    assert_eq!(reopened.rogue_accounting(), game.rogue_accounting());
    assert_eq!(reopened.run_outcome(), game.run_outcome());
    assert_eq!(
        reopened.confirm_rogue_quit(player),
        Err(GameError::Run(RunError::Finished))
    );
    assert_eq!(
        reopened.admit_intention(player, Action::Wait, IntentionOrigin::Human),
        Err(GameError::Run(RunError::Finished))
    );
    assert_eq!(
        reopened.act(player, Action::Wait),
        Err(GameError::NotActorsTurn)
    );
    assert_eq!(reopened, reopen(&game));
}
