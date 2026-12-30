//! One host composition: cache residency cannot change a paid theft commitment.
//! Supplemental frozen-plan closure is owned by simulation's focused theft tests.
//! The same distant floor member must also not decide whether a paid random
//! teleport works.
use super::*;
use tor_simulation::{content_ids::AbilityId, RegionState, RegionTransition};

// Beyond both sight-activated regions and their ordinary neighbor load pins.
const DISTANT_MEMBER: u64 = 5;
// Wizard spawns take the identities of the regions they appear in.
const SENTINEL: u64 = (DISTANT_MEMBER << 32) | (tor_simulation::identity::GENERATED + 1);
const THIEF: u64 = (1 << 32) | (tor_simulation::identity::GENERATED + 1);
const BLOCKER: u64 = THIEF + 1;

fn scenario() -> Scenario {
    scenario_carrying("rogue.restore_strength", false)
}

fn scenario_carrying(archetype: &str, teleport_loads_floor: bool) -> Scenario {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../scenarios/rogue-exploration");
    let production = crate::scenario_package::resolve_source(&root).unwrap();
    let mut rules = std::fs::read_to_string(root.join(&production.manifest.ruleset)).unwrap();
    if teleport_loads_floor {
        rules.push_str(
            "\n[[overrides]]\nop = \"add\"\n\
             path = [\"constants\", \"random_teleport_loads_floor\"]\nvalue = true\n",
        );
    }
    let mut source = serde_json::to_value(&production.manifest).unwrap();
    source["id"] = json!("theft-residency");
    source["characters"].as_array_mut().unwrap().truncate(1);
    source["characters"][0]["known_identities"] = json!([]);
    source["characters"][0]["loadout"] = json!([{"archetype":archetype,"quantity":1}]);
    source["characters"][0]["creature"]["nutrition"] = json!({"kind":"exempt"});
    source["characters"][0]["creature"]["future_growth"] = json!({"kind":"disabled"});
    // Both real checks still roll. An explicitly vulnerable fixture target
    // makes contact and the separate Cognitive rider deterministic, retaining
    // N's complete natural strike, TR2/TR3 purchases and relocation rules.
    source["creatures"]["species"]["rogue.human"]["modifiers"]
        .as_array_mut()
        .unwrap()
        .extend([
            json!({"scope":"always","op":{"kind":"set",
                "stat":{"kind":"defense","defense":"physical"},"value":0}}),
            json!({"scope":"always","op":{"kind":"set",
                "stat":{"kind":"defense","defense":"cognitive"},"value":0}}),
            // No creature can dodge this wand user.
            json!({"scope":"always","op":{"kind":"add",
                "stat":{"kind":"attribute","attribute":"intellect"},"value":100}}),
        ]);
    // from_parts consumes a resolved Manifest; lower the authoring preset with
    // the production conversion before serializing the immutable recipe.
    let room = crate::generation_recipe::GridRoomsPreset {
        version: 1,
        room_width: [7, 7],
        room_height: [5, 5],
        extra_connections: [0, 0],
        room_omissions: None,
        maze_rooms: None,
        lighting: None,
        secret_entrances: None,
        hidden_traps: None,
    }
    .to_recipe()
    .unwrap();
    source["generation_recipes"] = json!({"room": room});
    source["procedural_worlds"] = json!({"dungeon":{
        "kind":"grid_chain","version":1,"grid":[5,1],
        "size":[9,7,2],"recipe":"room","domain":{"kind":"open","max_depth":100}
    }});
    source["archetypes"]["marker"] =
        json!({"name":"residency marker","identity":"item.misc.marker"});
    source["floor_activation"] = json!({"version":1,"protagonist":"selected_character",
    "families":{"dungeon":"baseline"},"profiles":{"baseline":{"version":1,"stages":[
        {"kind":"items","id":"marker","version":1,"count":[1,1],"quantity":1,
         "bands":[{"depth":{"kind":"open","minimum":1},
            "choices":[{"archetype":"marker","weight":1}]}]}
    ]}}});
    let package = Package::from_parts_at(
        &root,
        serde_json::from_value(source).unwrap(),
        vec![],
        &rules,
    )
    .unwrap();
    Scenario {
        seed: 42,
        actors: vec![],
        regions: 0,
        workload_version: None,
        package: Some(Arc::new(package)),
        streaming: Some(crate::regions::Streaming {
            active_radius: 0,
            load_radius: 0,
            release_every: 0,
        }),
    }
}

fn position(region: u64, x: i32) -> Position {
    Position {
        region,
        x,
        y: 3,
        z: 0,
    }
}

fn setup(engine: &mut Engine) {
    wizard(
        engine,
        WizardOperation::Teleport {
            actor: ActorId(1),
            position: position(1, 4),
        },
    );
    let sentinel = wizard(
        engine,
        WizardOperation::SpawnActor {
            position: position(DISTANT_MEMBER, 4),
            turn_ticks: 100,
        },
    );
    assert!(matches!(
        sentinel.entry.content,
        JournalContent::Wizard {
            result: WizardResult::ActorSpawned {
                actor: ActorId(SENTINEL)
            },
            ..
        }
    ));
    let thief = wizard(
        engine,
        WizardOperation::SpawnCreature {
            selector: "archetype:rogue.nymph".into(),
            position: position(1, 5),
            depth: None,
        },
    );
    assert!(matches!(
        thief.entry.content,
        JournalContent::Wizard {
            result: WizardResult::CreatureSpawned {
                actor: ActorId(THIEF),
                ..
            },
            ..
        }
    ));
    let blocker = wizard(
        engine,
        WizardOperation::SpawnActor {
            position: position(1, 3),
            turn_ticks: 100,
        },
    );
    assert!(matches!(
        blocker.entry.content,
        JournalContent::Wizard {
            result: WizardResult::ActorSpawned {
                actor: ActorId(BLOCKER)
            },
            ..
        }
    ));
    act(engine, 1, "yield-to-thief", Action::Wait);
    assert_eq!(engine.next_actor(), Some(ActorId(THIEF)));
    assert_eq!(
        engine.game.region_state(RegionId(DISTANT_MEMBER)),
        Some(RegionState::Detached)
    );
    assert!(!engine
        .game
        .loaded_actor_ids()
        .any(|actor| actor == SimActor(SENTINEL)));
}

fn act(engine: &mut Engine, actor: u64, request: &str, action: Action) {
    engine
        .command(
            "player",
            "theft-residency",
            ActorId(actor),
            request,
            &engine.branch().clone(),
            Command::Act {
                expected_boundary: engine.causal_boundary(ActorId(actor)).unwrap(),
                action,
            },
        )
        .unwrap();
}

/// Test-only cache setup/readback: attach already-published records frozen. It
/// creates no action, active region, population entry, RNG roll or elapsed time.
/// Only the distant member is added to the existing ordinary load closure.
/// The cold arm does not call this before ordinary theft admission.
fn attach_frozen_member(engine: &mut Engine) {
    let before = engine.game.tick();
    let proposed = RegionTransition {
        active: BTreeSet::from([RegionId(1)]),
        loaded: engine
            .game
            .loaded_regions()
            .chain(std::iter::once(RegionId(DISTANT_MEMBER)))
            .collect(),
    };
    engine
        .game
        .transition_regions(&proposed, engine.regions.as_mut().unwrap())
        .unwrap();
    assert_eq!(engine.game.tick(), before);
    assert_eq!(
        engine.game.region_state(RegionId(DISTANT_MEMBER)),
        Some(RegionState::Frozen)
    );
}

fn actor_state(engine: &Engine, actor: u64) -> Value {
    let saved = authority(engine);
    let pool = saved["game"]["actors"].as_u64().unwrap() as usize;
    let state =
        crate::checkpoint_fixture::actor(&saved["shared"], pool, &actor.to_string()).clone();
    assert!(state.is_object(), "positive control: actor is loaded");
    let lifecycle = saved["game"]["lifecycle"].as_u64().unwrap() as usize;
    let stamp = &saved["shared"]["lifecycles"][lifecycle]["stamps"][actor.to_string()];
    assert!(
        stamp.is_u64(),
        "positive control: unrelated actor is frozen"
    );
    json!({"actor":state, "freeze_stamp":stamp,
        "preparation":engine.game.preparation(SimActor(actor))})
}

fn entry_receipts(engine: &Engine) -> Value {
    json!({"population":decisions(engine), "retrieval":engine.game.unique_retrieval_state()})
}

fn start_theft(engine: &mut Engine) -> Value {
    let tick = engine.game.tick();
    let receipts = entry_receipts(engine);
    let rng = authority(engine)["game"]["draws"].clone();
    act(
        engine,
        THIEF,
        "paid-theft",
        Action::UseAbility {
            id: AbilityId::new("filch_charm").unwrap(),
            invocation: crate::actions::AbilityInvocation {
                aim: crate::actions::AbilityAim::ActorTarget {
                    target: SimActor(1),
                },
                weapon: crate::actions::WeaponSelection::Default,
            },
            supplies: Default::default(),
        },
    );
    assert_eq!(
        engine.game.tick(),
        tick,
        "host admission only loads missing members"
    );
    assert_eq!(
        entry_receipts(engine),
        receipts,
        "residency is not a floor entry"
    );
    assert_eq!(
        authority(engine)["game"]["draws"],
        rng,
        "admission does not resolve checks"
    );
    assert_eq!(
        engine.game.region_state(RegionId(DISTANT_MEMBER)),
        Some(RegionState::Frozen)
    );
    assert_eq!(engine.next_actor(), Some(ActorId(BLOCKER)));
    assert!(engine
        .game
        .observe(SimActor(THIEF))
        .unwrap()
        .inventory
        .is_empty());
    let preparation = engine.game.preparation(SimActor(THIEF)).unwrap();
    assert!(preparation.active && preparation.remaining > 0);
    serde_json::to_value(preparation).unwrap()
}

fn finish_theft(engine: &mut Engine) -> Value {
    act(engine, BLOCKER, "release-paid-theft", Action::Wait);
    assert!(engine.game.preparation(SimActor(THIEF)).is_none());
    attach_frozen_member(engine);
    let source = engine.game.observe(SimActor(THIEF)).unwrap();
    let victim = engine.game.observe(SimActor(1)).unwrap();
    assert_eq!(
        source.inventory.len(),
        1,
        "one real magical unit was transferred"
    );
    assert!(victim.inventory.is_empty());
    assert!(!source.inventory[0].identified);
    assert_ne!(
        source.location,
        Location {
            region: RegionId(1),
            position: WorldPosition { x: 5, y: 3, z: 0 }
        }
    );
    let saved = authority(engine);
    let pool = saved["game"]["items"].as_u64().unwrap() as usize;
    let item = &saved["shared"]["items"][pool][source.inventory[0].id.0.to_string()];
    assert!(item.is_object());
    json!({"landing":source.location, "loot":item, "item_id":source.inventory[0].id.0,
        "draws":saved["game"]["draws"], "tick":engine.game.tick()})
}

#[test]
fn paid_theft_matches_warm_and_evicted_floor_after_source_free_checkpoint_reopen() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("theft.db");
    let policy = crate::SavePolicy {
        checkpoint_interval: 1,
        ..Default::default()
    };
    let mut warm = Engine::memory(scenario()).unwrap();
    let mut cold = Engine::open_with_policy(&path, scenario(), policy.clone()).unwrap();
    setup(&mut warm);
    setup(&mut cold);
    let receipts = entry_receipts(&cold);
    assert_eq!(entry_receipts(&warm), receipts);
    attach_frozen_member(&mut warm);
    let sentinel = actor_state(&warm, SENTINEL);
    assert!(
        !cold
            .game
            .loaded_regions()
            .any(|region| region == RegionId(DISTANT_MEMBER)),
        "ordinary neighbor residency must not prewarm the distant cold member"
    );
    assert_eq!(
        start_theft(&mut warm),
        start_theft(&mut cold),
        "immutable paid plan and progress are independent of cache residency"
    );
    assert!(
        cold.game
            .loaded_regions()
            .any(|region| region == RegionId(DISTANT_MEMBER)),
        "ordinary paid admission must newly load the distant member"
    );
    assert_eq!(actor_state(&warm, SENTINEL), sentinel);
    assert_eq!(
        actor_state(&cold, SENTINEL),
        sentinel,
        "ordinary load-only admission does not thaw unrelated work or clocks"
    );
    let before_reopen = authority(&cold);
    let plan = serde_json::to_value(cold.game.preparation(SimActor(THIEF)).unwrap()).unwrap();
    cold.flush().unwrap();
    drop(cold);
    // Package::from_parts has no source directory. The unrelated fallback must
    // not supply geometry, rules, room metadata or theft operands on recovery.
    let mut reopened = Engine::open_with_policy(&path, Scenario::two_room(0), policy).unwrap();
    assert!(reopened.recovery_profile().checkpoint_sequence > 0);
    assert_eq!(authority(&reopened), before_reopen);
    assert_eq!(
        serde_json::to_value(reopened.game.preparation(SimActor(THIEF)).unwrap()).unwrap(),
        plan
    );
    assert_eq!(
        finish_theft(&mut warm),
        finish_theft(&mut reopened),
        "landing, transferred item, quantity, RNG and scheduler time must match"
    );
    assert_eq!(actor_state(&warm, SENTINEL), sentinel);
    assert_eq!(actor_state(&reopened, SENTINEL), sentinel);
    assert_eq!(entry_receipts(&warm), receipts);
    assert_eq!(entry_receipts(&reopened), receipts);
}

/// Stand in the first member of a floor whose last member was never loaded.
fn beside_an_unloaded_member(archetype: &str, teleport_loads_floor: bool) -> (Engine, u64) {
    let mut engine = Engine::memory(scenario_carrying(archetype, teleport_loads_floor)).unwrap();
    wizard(
        &mut engine,
        WizardOperation::Teleport {
            actor: ActorId(1),
            position: position(1, 4),
        },
    );
    let carried = engine.game.observe(SimActor(1)).unwrap().inventory;
    assert_eq!(carried.len(), 1);
    let item = carried[0].id.0;
    assert!(!far_member_loaded(&engine));
    (engine, item)
}

fn far_member_loaded(engine: &Engine) -> bool {
    engine
        .game
        .loaded_regions()
        .any(|region| region == RegionId(DISTANT_MEMBER))
}

/// Admit the player's paid use of an item and begin it.
fn begin(engine: &mut Engine, action: Action) {
    engine
        .command(
            "player",
            "theft-residency",
            ActorId(1),
            "begin",
            &engine.branch().clone(),
            Command::AdmitIntention {
                expected_boundary: engine.causal_boundary(ActorId(1)).unwrap(),
                action,
            },
        )
        .unwrap();
    engine.execute_next_intention().unwrap().unwrap();
}

/// Pass time until the player's paid use of an item has finished.
fn finish_preparation(engine: &mut Engine) {
    for turn in 0..8 {
        if engine.game.preparation(SimActor(1)).is_none() {
            return;
        }
        let actor = engine.next_actor().unwrap();
        act(engine, actor.0, &format!("pass-{turn}"), Action::Wait);
    }
    panic!("the action must finish");
}

/// Without the rule a spent scroll does nothing here. Saved games pin their
/// rules, so that outcome has to replay unchanged.
#[test]
fn a_teleport_scroll_crosses_a_partly_loaded_floor_only_under_the_rule() {
    for loads_floor in [true, false] {
        let (mut engine, scroll) = beside_an_unloaded_member("rogue.teleportation", loads_floor);
        let before = engine.game.observe(SimActor(1)).unwrap().location;
        begin(&mut engine, Action::Read { item: scroll });
        finish_preparation(&mut engine);
        let after = engine.game.observe(SimActor(1)).unwrap();
        assert!(after.inventory.is_empty(), "the scroll is spent");
        assert_eq!(after.location != before, loads_floor);
        assert!((1..=DISTANT_MEMBER).contains(&after.location.region.0));
    }
}

#[test]
fn a_teleport_wand_moves_its_target_on_a_partly_loaded_floor_only_under_the_rule() {
    for loads_floor in [true, false] {
        let (mut engine, wand) = beside_an_unloaded_member("rogue.wand_teleport_away", loads_floor);
        let spawned = wizard(
            &mut engine,
            WizardOperation::SpawnCreature {
                selector: "archetype:rogue.nymph".into(),
                position: position(1, 5),
                depth: None,
            },
        );
        let JournalContent::Wizard {
            result: WizardResult::CreatureSpawned { actor: target, .. },
            ..
        } = spawned.entry.content
        else {
            panic!("the wizard must place a target");
        };
        let before = engine.game.observe(SimActor(target.0)).unwrap().location;
        assert!(!far_member_loaded(&engine));
        begin(
            &mut engine,
            Action::Zap {
                item: wand,
                aim: crate::actions::DeviceAim::Direction {
                    direction: Direction::East,
                },
            },
        );
        finish_preparation(&mut engine);
        // A target sent beyond the loaded part of the floor can no longer be observed.
        let after = engine
            .game
            .observe(SimActor(target.0))
            .ok()
            .map(|target| target.location);
        assert_eq!(after != Some(before), loads_floor);
    }
}

#[test]
fn a_worn_teleport_ring_moves_its_wearer_on_a_partly_loaded_floor_only_under_the_rule() {
    // The ring tries once every 100 ticks at one chance in fifty.
    const TRIALS: usize = 400;
    for loads_floor in [true, false] {
        let (mut engine, ring) = beside_an_unloaded_member("rogue.ring_teleportation", loads_floor);
        let slot = engine
            .game
            .anatomy(SimActor(1))
            .unwrap()
            .slots
            .iter()
            .position(|slot| slot.as_str() == "ring")
            .unwrap() as u16;
        begin(&mut engine, Action::Equip { item: ring, slot });
        finish_preparation(&mut engine);
        let before = engine.game.observe(SimActor(1)).unwrap().location;
        let moved = (0..TRIALS).any(|turn| {
            act(&mut engine, 1, &format!("wait-{turn}"), Action::Wait);
            assert_eq!(far_member_loaded(&engine), loads_floor);
            engine.game.observe(SimActor(1)).unwrap().location != before
        });
        assert_eq!(moved, loads_floor);
    }
}
