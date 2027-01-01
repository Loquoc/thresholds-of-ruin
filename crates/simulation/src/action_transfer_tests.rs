//! Transaction witnesses for ordered inventory transfers.
use super::*;
use crate::{ItemLocation, ItemSpec};
use std::num::NonZeroU64;
use tor_world::{Location, Position, RegionId};

fn stock(item: ItemId, quantity: Option<u64>) -> TransferStock {
    TransferStock {
        item,
        quantity,
        recovery_only: false,
    }
}

fn fixture() -> (Game, ActorId, Location, ItemSpec) {
    let mut game = Game::region_corridor(42, 1, crate::test_creatures::content());
    let at = Location {
        region: RegionId(1),
        position: Position { x: 1, y: 1, z: 0 },
    };
    let actor = game.spawn_actor(at, NonZeroU64::new(100).unwrap()).unwrap();
    let mut spec = ItemSpec::ordinary(
        "item.test.batch-token".parse().unwrap(),
        "batch token".into(),
    );
    spec.stackable = true;
    (game, actor, at, spec)
}

#[test]
fn batch_pickup_merges_both_sources_and_charges_once() {
    let (mut game, actor, at, spec) = fixture();
    let carried = game
        .place_item_stack(100, at, Some(actor), 2, spec.clone())
        .unwrap();
    let first = game
        .place_item_stack(101, at, None, 3, spec.clone())
        .unwrap();
    let second = game.place_item_stack(102, at, None, 4, spec).unwrap();
    let mut frozen = game.clone();
    let first_row = frozen
        .prepare_transfer(actor, first, Some(2), true)
        .unwrap();
    let stale_row = frozen.prepare_transfer(actor, second, None, true).unwrap();
    frozen.apply_prepared_transfer(&first_row).unwrap();
    assert_eq!(
        frozen.apply_prepared_transfer(&stale_row),
        Err(GameError::ItemUnavailable)
    );
    let initial = Action::Take {
        item: first,
        quantity: Some(2),
    };
    let mut single = game.clone();
    let single_outcome = single.act(actor, initial.clone()).unwrap();
    let plan = game
        .prepare_action(actor, initial, None, ActionEntry::Fresh)
        .unwrap();
    let (outcome, rest) = game
        .commit_action_with_transfers(plan, None, false, &[stock(second, None)])
        .unwrap();

    assert_eq!(outcome, single_outcome);
    assert_eq!(game.actors[&actor].ready_at, single.actors[&actor].ready_at);
    assert_eq!(outcome.next_tick - outcome.at_tick, 50);
    assert_eq!(
        rest,
        [OutcomeKind::Taken {
            item: second,
            result: carried,
            quantity: 4
        }]
    );
    assert_eq!(game.items[&first].quantity, 1);
    assert!(!game.items.contains_key(&second));
    assert_eq!(game.items[&carried].quantity, 8);
}

#[test]
fn invalid_later_pickup_preserves_entire_state() {
    let (mut game, actor, at, spec) = fixture();
    let first = game
        .place_item_stack(100, at, None, 3, spec.clone())
        .unwrap();
    let elsewhere = Location {
        position: Position {
            x: 2,
            ..at.position
        },
        ..at
    };
    let second = game
        .place_item_stack(101, elsewhere, None, 4, spec)
        .unwrap();
    let before = game.clone();
    for (additional, error) in [
        (vec![stock(second, None)], GameError::ItemUnavailable),
        (vec![stock(first, Some(1))], GameError::ItemUnavailable),
        (vec![stock(second, Some(0))], GameError::InvalidQuantity),
        (
            vec![stock(second, None); MAX_TRANSFER_ITEMS],
            GameError::InvalidQuantity,
        ),
    ] {
        let plan = game
            .prepare_action(
                actor,
                Action::Take {
                    item: first,
                    quantity: Some(1),
                },
                None,
                ActionEntry::Fresh,
            )
            .unwrap();
        assert_eq!(
            game.commit_action_with_transfers(plan, None, false, &additional),
            Err(error)
        );
        assert_eq!(
            game, before,
            "a failed selection cannot change any action state"
        );
    }
}

#[test]
fn batch_stack_overflow_is_distinct_and_does_not_commit_any_row() {
    let (mut game, actor, at, spec) = fixture();
    let carried = game
        .place_item_stack(100, at, Some(actor), u64::MAX - 1, spec.clone())
        .unwrap();
    let first = game
        .place_item_stack(101, at, None, 1, spec.clone())
        .unwrap();
    let second = game.place_item_stack(102, at, None, 1, spec).unwrap();
    let before = game.clone();
    let take = |item| Action::Take {
        item,
        quantity: None,
    };
    game.prepare_action(actor, take(second), None, ActionEntry::Fresh)
        .unwrap();
    let first = game
        .prepare_action(actor, take(first), None, ActionEntry::Fresh)
        .unwrap();
    assert_eq!(
        game.commit_action_with_transfers(first, None, false, &[stock(second, None)]),
        Err(GameError::StackQuantityOverflow)
    );
    assert_eq!(game, before);
    game.act(actor, take(second)).unwrap();
    assert_eq!(game.items[&carried].quantity, u64::MAX);
}

#[test]
fn partial_drops_allocate_consecutive_result_ids() {
    let (mut game, actor, at, first_spec) = fixture();
    let mut second_spec =
        ItemSpec::ordinary("item.test.batch-seal".parse().unwrap(), "batch seal".into());
    second_spec.stackable = true;
    let first = game
        .place_item_stack(100, at, Some(actor), 3, first_spec)
        .unwrap();
    let second = game
        .place_item_stack(101, at, Some(actor), 4, second_spec)
        .unwrap();
    let next = game.next_runtime_item_id(1);
    let plan = game
        .prepare_action(
            actor,
            Action::Drop {
                item: first,
                quantity: Some(1),
            },
            None,
            ActionEntry::Fresh,
        )
        .unwrap();
    let (action, rest) = game
        .commit_action_with_transfers(plan, None, false, &[stock(second, Some(2))])
        .unwrap();

    assert_eq!(
        action.kind,
        OutcomeKind::Dropped {
            item: first,
            result: ItemId(next),
            quantity: 1
        }
    );
    assert_eq!(
        rest,
        [OutcomeKind::Dropped {
            item: second,
            result: ItemId(next + 1),
            quantity: 2
        }]
    );
    assert_eq!(game.next_runtime_item_id(1), next + 2);
    assert_eq!(game.items[&first].quantity, 2);
    assert_eq!(game.items[&second].quantity, 2);
    assert_eq!(game.items[&ItemId(next)].location, ItemLocation::Ground(at));
    assert_eq!(
        game.items[&ItemId(next + 1)].location,
        ItemLocation::Ground(at)
    );
}

#[test]
fn batch_transfer_hooks_observe_all_committed_rows_once_in_action_order() {
    use crate::scripting::{
        ActorClass, Binding, FactSubject, FailureReason, FilterKey, HandlerId, HookCall, HookFact,
        HookHost, HookKind, HookOutput, HookPort, ScriptSetup, ScriptView, WorkBudget,
    };
    use std::sync::{Arc, Mutex};

    #[derive(Default)]
    struct ItemHooks(Mutex<Vec<(u64, Vec<HookFact>)>>);

    impl HookHost for ItemHooks {
        fn dispatch(
            &self,
            view: ScriptView<'_>,
            call: HookCall<'_>,
            _: &mut WorkBudget,
        ) -> Result<HookOutput, FailureReason> {
            self.0
                .lock()
                .unwrap()
                .push((view.tick(), call.facts.to_vec()));
            Ok(HookOutput {
                effects: Vec::new(),
                rng: view.state().rng(),
            })
        }
    }

    for taking in [true, false] {
        let (mut game, actor, at, spec) = fixture();
        let kind = if taking {
            HookKind::ItemTaken
        } else {
            HookKind::ItemDropped
        };
        let owner = (!taking).then_some(actor);
        let first = game
            .place_item_stack(101, at, owner, 7, spec.clone())
            .unwrap();
        let second = game.place_item_stack(102, at, owner, 3, spec).unwrap();
        let host = Arc::new(ItemHooks::default());
        game.install_scripts(ScriptSetup {
            handlers: 1,
            bindings: vec![Binding {
                kind,
                key: FilterKey::Any,
                actors: ActorClass::Any,
                handler: HandlerId(0),
                owner: None,
                once: false,
            }],
            ..ScriptSetup::default()
        })
        .unwrap();
        game.set_hook_host(HookPort::new(host.clone()));
        let action = if taking {
            Action::Take {
                item: first,
                quantity: None,
            }
        } else {
            Action::Drop {
                item: first,
                quantity: None,
            }
        };

        // Invalid second row cannot dispatch the successful first row.
        let plan = game
            .prepare_action(actor, action.clone(), None, ActionEntry::Fresh)
            .unwrap();
        assert!(game
            .commit_action_with_transfers(plan, None, false, &[stock(second, Some(4))])
            .is_err());
        assert!(host.0.lock().unwrap().is_empty());
        assert!(game.take_script_report().dispatches.is_empty());

        let plan = game
            .prepare_action(actor, action, None, ActionEntry::Fresh)
            .unwrap();
        let (outcome, _) = game
            .commit_action_with_transfers(plan, None, false, &[stock(second, None)])
            .unwrap();
        let calls = host.0.lock().unwrap();
        let [(tick, facts)] = calls.as_slice() else {
            panic!("expected exactly one dispatch for both transfers: {calls:?}");
        };
        assert_eq!(*tick, outcome.at_tick);
        let rows: Vec<_> = facts
            .iter()
            .map(|fact| {
                assert_eq!(
                    (fact.kind, fact.actor, fact.tick),
                    (kind, Some(actor), *tick)
                );
                let FactSubject::Item { item, quantity, .. } = fact.subject else {
                    panic!("expected an item fact");
                };
                (item, quantity)
            })
            .collect();
        assert_eq!(
            rows,
            [(first, 7), (first, 3)],
            "both report the final merged stack"
        );
    }
}

#[test]
fn admitted_ordered_transfer_restores_and_revalidates_before_moving_stock() {
    use crate::checkpoint::{SharedState, Snapshot};
    use crate::{IntentionOrigin, TransferBatch, TransferOperand, TransferTarget};

    let (mut game, actor, at, spec) = fixture();
    let first = game
        .place_item_stack(101, at, None, 7, spec.clone())
        .unwrap();
    let second = game.place_item_stack(102, at, None, 3, spec).unwrap();
    let rows = [second, first].map(|id| TransferOperand {
        target: TransferTarget::Item(id),
        quantity: None,
    });
    let action = Action::TransferBatch(TransferBatch::new(true, rows.to_vec()).unwrap());
    let intention = game
        .admit_intention(actor, action.clone(), IntentionOrigin::Human)
        .unwrap();
    assert_eq!(game.tick(), 0);
    for id in [first, second] {
        assert_eq!(game.items[&id].location, ItemLocation::Ground(at));
    }

    let mut shared = SharedState::default();
    let snapshot = game.checkpoint(&mut shared);
    let encoded = serde_json::to_vec(&snapshot).unwrap();
    let decoded: Snapshot = serde_json::from_slice(&encoded).unwrap();
    let mut restored = Game::restore_checkpoint(decoded, &shared, game.content().clone()).unwrap();
    assert_eq!(restored, game);
    let execution = restored.execute_next_intention().unwrap();
    assert_eq!(execution, game.execute_next_intention().unwrap());
    assert_eq!(execution.action, Some(action.clone()));
    assert_eq!(execution.intention.id, intention);
    let outcome = execution.outcome.unwrap();
    assert_eq!(outcome.next_tick - outcome.at_tick, 50);
    assert_eq!(
        outcome.kind,
        OutcomeKind::Taken {
            item: second,
            result: second,
            quantity: 3
        }
    );
    assert_eq!(
        outcome.additional_transfers,
        [OutcomeKind::Taken {
            item: first,
            result: second,
            quantity: 7
        }]
    );
    assert_eq!(restored.items[&second].quantity, 10);

    let mut stale =
        Game::restore_checkpoint(snapshot, &shared, restored.content().clone()).unwrap();
    let elsewhere = Location {
        position: Position {
            x: 2,
            ..at.position
        },
        ..at
    };
    stale
        .apply_transfer(first, first, 7, ItemLocation::Ground(elsewhere))
        .unwrap();
    let before = stale.items.clone();
    let execution = stale.execute_next_intention().unwrap();
    assert_eq!(execution.intention.id, intention);
    assert_eq!(execution.outcome, Err(GameError::ItemUnavailable));
    assert_eq!(stale.items, before);
    assert_eq!(stale.tick(), 0);
    assert!(stale.execute_next_intention().is_none());
}

#[test]
fn batch_action_checkpoint_shape_preserves_order_and_rejects_invalid_operands() {
    let action = r#"{"type":"transfer_batch","value":{"taking":true,"rows":[{"target":{"item":2},"quantity":null},{"target":{"apparent_object":3},"quantity":1}]}}"#;
    let value: serde_json::Value = serde_json::from_str(action).unwrap();
    let decoded: Action = serde_json::from_str(action).unwrap();
    assert_eq!(serde_json::to_value(decoded).unwrap(), value);
    for invalid in [
        action.replace("\"taking\":true", "\"taking\":false"),
        action.replace("\"item\":2", "\"item\":0"),
        action.replace("\"apparent_object\":3", "\"item\":2"),
        action.replace("\"quantity\":1", "\"quantity\":2"),
        action.replace(",\"quantity\":null", ""),
    ] {
        assert!(
            serde_json::from_str::<Action>(&invalid).is_err(),
            "accepted {invalid}"
        );
    }
}

#[test]
fn batch_pickup_keeps_examined_ammunition_separate_and_merges_unknown_rows_in_order() {
    use crate::{IntentionOrigin, TransferBatch, TransferOperand, TransferTarget};

    let (mut game, actor, at, mut spec) = fixture();
    spec.class = crate::ItemClass::Weapon;
    let component = crate::damage::DamageComponent::fixed(crate::combat::DamageType::Keen, None, 3);
    let primary = component.key();
    spec.projectile = Some(crate::projectile_profiles::ProjectileSpec {
        family: crate::content_ids::LauncherFamilyId::new("arrow").unwrap(),
        damage: crate::damage::DamageSpec::new(vec![component], Some(primary)).unwrap(),
        recovery: crate::projectile_profiles::HitRecovery::ConsumedOnHit,
    });
    let carried = game
        .place_item_stack(100, at, Some(actor), 6, spec.clone())
        .unwrap();
    let smaller = game
        .place_item_stack(101, at, None, 2, spec.clone())
        .unwrap();
    let larger = game.place_item_stack(102, at, None, 3, spec).unwrap();
    game.identify_item(actor, carried).unwrap();
    let known = game.known_projectile_bonus_view(actor, carried);
    assert!(known.is_some());
    assert_eq!(game.known_projectile_bonus_view(actor, smaller), None);
    assert_eq!(game.known_projectile_bonus_view(actor, larger), None);

    // Select in reverse allocation order so the returned handle demonstrates
    // submission order rather than merely the order of the stock index.
    let rows = [larger, smaller].map(|id| TransferOperand {
        target: TransferTarget::Item(id),
        quantity: None,
    });
    let action = Action::TransferBatch(TransferBatch::new(true, rows.to_vec()).unwrap());
    game.admit_intention(actor, action.clone(), IntentionOrigin::Human)
        .unwrap();
    assert_eq!(game.tick(), 0);
    let executed = game.execute_next_intention().unwrap();
    assert_eq!(executed.action, Some(action));
    let outcome = executed.outcome.unwrap();
    assert_eq!(outcome.next_tick - outcome.at_tick, 50);
    assert_eq!(
        outcome.kind,
        OutcomeKind::Taken {
            item: larger,
            result: larger,
            quantity: 3
        }
    );
    assert_eq!(
        outcome.additional_transfers,
        [OutcomeKind::Taken {
            item: smaller,
            result: larger,
            quantity: 2
        }]
    );
    assert_eq!(game.items[&carried].quantity, 6);
    assert_eq!(game.items[&larger].quantity, 5);
    assert_eq!(game.items[&larger].location, ItemLocation::Carried(actor));
    assert!(!game.items.contains_key(&smaller));
    assert_eq!(game.known_projectile_bonus_view(actor, carried), known);
    assert_eq!(game.known_projectile_bonus_view(actor, larger), None);
    assert!(game.execute_next_intention().is_none());
}

#[test]
fn queued_projectile_recovery_revalidates_both_batch_positions_after_restore() {
    use crate::checkpoint::SharedState;
    use crate::projectile_recovery::ProjectileClaims;
    use crate::{IntentionOrigin, TransferBatch, TransferOperand, TransferTarget};

    for recovery_first in [false, true] {
        let (mut game, actor, at, spec) = fixture();
        let peer = game
            .spawn_actor(
                Location {
                    position: Position {
                        x: 2,
                        ..at.position
                    },
                    ..at
                },
                NonZeroU64::new(100).unwrap(),
            )
            .unwrap();
        let other_firer = game
            .spawn_actor(
                Location {
                    position: Position {
                        x: 3,
                        ..at.position
                    },
                    ..at
                },
                NonZeroU64::new(100).unwrap(),
            )
            .unwrap();
        let pile = game
            .place_item_stack(101, at, None, 2, spec.clone())
            .unwrap();
        let regular = game.place_item_stack(102, at, None, 3, spec).unwrap();
        game.items
            .edit(pile, |item| {
                item.projectile_claims = ProjectileClaims::merged(
                    &ProjectileClaims::landed(actor),
                    ProjectileClaims::landed(other_firer),
                )
                .unwrap();
            })
            .unwrap();
        let own = TransferOperand {
            target: TransferTarget::Item(pile),
            quantity: Some(1),
        };
        let normal = TransferOperand {
            target: TransferTarget::Item(regular),
            quantity: None,
        };
        let (rows, bit) = if recovery_first {
            ([own, normal], 1)
        } else {
            ([normal, own], 2)
        };
        let batch = TransferBatch::new(true, rows.to_vec())
            .unwrap()
            .with_projectile_recovery_rows(NonZeroU64::new(bit))
            .unwrap();
        let action = Action::TransferBatch(batch);
        let intention = game
            .admit_intention(actor, action.clone(), IntentionOrigin::Human)
            .unwrap();

        let mut shared = SharedState::default();
        let snapshot = serde_json::to_vec(&game.checkpoint(&mut shared)).unwrap();
        let shared = serde_json::from_slice(&serde_json::to_vec(&shared).unwrap()).unwrap();
        let restore = || {
            Game::restore_checkpoint(
                serde_json::from_slice(&snapshot).unwrap(),
                &shared,
                game.content().clone(),
            )
            .unwrap()
        };

        let mut current = restore();
        assert_eq!(game, current);
        let executed = current.execute_next_intention().unwrap();
        assert_eq!(executed.intention.id, intention);
        assert_eq!(executed.action.as_ref(), Some(&action));
        let outcome = executed.outcome.unwrap();
        // A peer is also due now, so the scheduler clock need not advance to
        // our next turn. The pickup charges this actor's own readiness once.
        assert_eq!(current.actors[&actor].ready_at - outcome.at_tick, 50);
        assert_eq!(outcome.additional_transfers.len(), 1);
        assert_eq!(current.items[&pile].quantity, 1);
        assert_eq!(
            ProjectileClaims::quantity(&current.items[&pile].projectile_claims, other_firer),
            1
        );
        assert_ne!(
            current.items.get(&regular).map(|row| row.location),
            Some(ItemLocation::Ground(at))
        );

        let mut stale = restore();
        // Controlled interleaving: a normal split consumes the former owner's
        // eligible arrow while preserving the same physical source identity.
        let result = stale.next_item_at(ItemLocation::Carried(peer)).unwrap();
        stale
            .apply_transfer(pile, result, 1, ItemLocation::Carried(peer))
            .unwrap();
        assert_eq!(stale.items[&pile].quantity, 1);
        assert_eq!(
            ProjectileClaims::quantity(&stale.items[&pile].projectile_claims, actor),
            0
        );
        assert_eq!(
            ProjectileClaims::quantity(&stale.items[&pile].projectile_claims, other_firer),
            1
        );
        let before_items = stale.items.clone();
        let before_tick = stale.tick();
        let before_ready = stale.actors[&actor].ready_at;
        let executed = stale.execute_next_intention().unwrap();
        assert_eq!(executed.intention.id, intention);
        assert_eq!(executed.action.as_ref(), Some(&action));
        assert_eq!(executed.outcome, Err(GameError::ItemUnavailable));
        assert_eq!(stale.items, before_items);
        assert_eq!(stale.tick(), before_tick);
        assert_eq!(stale.actors[&actor].ready_at, before_ready);
        assert!(stale.execute_next_intention().is_none());

        // If the private constraint is stripped, those unchanged operands
        // are still a valid paid ordinary batch and take both ground sources.
        let ordinary = Action::TransferBatch(TransferBatch::new(true, rows.to_vec()).unwrap());
        stale
            .admit_intention(actor, ordinary, IntentionOrigin::Human)
            .unwrap();
        let unguarded = stale.execute_next_intention().unwrap().outcome.unwrap();
        assert_eq!(unguarded.additional_transfers.len(), 1);
        assert!(stale
            .items
            .get(&pile)
            .is_none_or(|row| row.location != ItemLocation::Ground(at)));
    }
}

#[test]
fn private_projectile_recovery_rows_require_explicit_quantity_and_physical_pickup() {
    use crate::{TransferBatch, TransferOperand, TransferTarget};
    let mask = NonZeroU64::new(1);
    let exact = TransferOperand {
        target: TransferTarget::Item(ItemId(1)),
        quantity: Some(1),
    };
    let all = TransferOperand {
        quantity: None,
        ..exact
    };
    let touch = TransferOperand {
        target: TransferTarget::ApparentObject(ActorId(2)),
        quantity: Some(1),
    };
    assert!(TransferBatch::new(false, vec![exact])
        .unwrap()
        .with_projectile_recovery_rows(mask)
        .is_none());
    assert!(TransferBatch::new(true, vec![all])
        .unwrap()
        .with_projectile_recovery_rows(mask)
        .is_none());
    assert!(TransferBatch::new(true, vec![exact, touch])
        .unwrap()
        .with_projectile_recovery_rows(mask)
        .is_none());
    assert!(TransferBatch::new(true, vec![exact])
        .unwrap()
        .with_projectile_recovery_rows(NonZeroU64::new(2))
        .is_none());
    let full = (1..=64)
        .map(|id| TransferOperand {
            target: TransferTarget::Item(ItemId(id)),
            ..exact
        })
        .collect();
    let full = TransferBatch::new(true, full)
        .unwrap()
        .with_projectile_recovery_rows(NonZeroU64::new(1u64 << 63))
        .unwrap();
    assert!(full.requires_projectile_claim(63));
    assert!(!full.requires_projectile_claim(0));

    let accepted = serde_json::to_value(TransferBatch::new(true, vec![exact]).unwrap()).unwrap();
    assert!(accepted.get("projectile_recovery_rows").is_none());
    let mut invalid = accepted;
    invalid["projectile_recovery_rows"] = serde_json::json!(2);
    assert!(serde_json::from_value::<TransferBatch>(invalid).is_err());
}

#[test]
fn an_item_that_crumbles_behind_an_ordinary_first_pickup_is_heard_once() {
    let (mut game, owner, scroll) = crate::items::scare_tests::fixture();
    game.items
        .edit(scroll, |item| item.condition.cursed = true)
        .unwrap();
    let at = game.actors[&owner].location;
    let token = ItemSpec::ordinary("item.test.token".parse().unwrap(), "token".into());
    let first = game.place_item_stack(101, at, None, 1, token).unwrap();
    let ear = crate::sound::tests::Ear::at(&mut game, at);
    let take = Action::Take {
        item: first,
        quantity: None,
    };
    let plan = game
        .prepare_action(owner, take, None, ActionEntry::Fresh)
        .unwrap();
    let (_, rest) = game
        .commit_action_with_transfers(plan, None, false, &[stock(scroll, None)])
        .unwrap();
    assert!(matches!(rest[..], [OutcomeKind::Crumbled { .. }]));
    assert_eq!(
        ear.heard(&mut game, crate::scripting::HeardSound::Crumbling),
        [(at, crate::sound::CRUMBLE_LOUDNESS)]
    );
}
