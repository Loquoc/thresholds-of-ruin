use super::*;
#[test]
fn inactive_floor_preserves_remaining_and_restarts_without_catchup() {
    let mut clock = FloorClock {
        remaining: 7000,
        settled_at: 10,
        active: true,
    };
    clock.settle(1010);
    assert_eq!(clock.remaining, 6000);
    clock.active = false;
    clock.settle(1_000_010);
    assert_eq!(clock.remaining, 6000);
    assert_eq!(clock.deadline(), None);
    clock.active = true;
    assert_eq!(clock.deadline(), Some(1_006_010));
}
#[test]
fn clock_roundtrip_retains_fractional_progress_and_queries_do_not_mutate() {
    let clock = FloorClock {
        remaining: 237,
        settled_at: 500,
        active: false,
    };
    let encoded = serde_json::to_value(&clock).unwrap();
    let restored: FloorClock = serde_json::from_value(encoded.clone()).unwrap();
    assert_eq!(restored, clock);
    assert_eq!(restored.deadline(), None);
    assert_eq!(serde_json::to_value(restored).unwrap(), encoded);
    let mut missing = encoded.clone();
    missing.as_object_mut().unwrap().remove("active");
    assert!(serde_json::from_value::<FloorClock>(missing).is_err());
    let mut extra = encoded;
    extra["unknown"] = serde_json::json!(0);
    assert!(serde_json::from_value::<FloorClock>(extra).is_err());
}
#[test]
fn policy_rejects_zero_unbounded_and_inverted_intervals() {
    let policy = WanderingPolicy {
        stage_id: "rogue.foes".into(),
        excluded_wandering_content: BTreeSet::new(),
        initial_delay: [6700, 7300],
        retry_ticks: 400,
        chance: CarryChance {
            numerator: 1,
            denominator: 6,
        },
        living_cap: Some(8),
    };
    assert!(policy.valid());
    let mut bad = policy.clone();
    bad.initial_delay = [7300, 6700];
    assert!(!bad.valid());
    let mut bad = policy.clone();
    bad.retry_ticks = 0;
    assert!(!bad.valid());
    let mut bad = policy.clone();
    bad.chance.denominator = 0;
    assert!(!bad.valid());
    let mut bad = policy;
    bad.living_cap = Some(0);
    assert!(!bad.valid());
}
fn at(x: i32, y: i32) -> Location {
    Location {
        region: RegionId(1),
        position: tor_world::Position { x, y, z: 0 },
    }
}
fn configured() -> Game {
    configured_regions(false)
}
fn configured_regions(multiple: bool) -> Game {
    configured_with_content(multiple, crate::test_creatures::content())
}

fn configured_with_content(
    multiple: bool,
    content: std::sync::Arc<crate::creatures::Content>,
) -> Game {
    let mut game = prepared_with_actor(multiple, content, 42, [0, 0], None);
    game.activate_initial_floor().unwrap();
    assert!(game.activation_state_valid());
    game
}

/// One floor whose only foe is `actor`, ready for its first activation.
fn prepared_with_actor(
    multiple: bool,
    content: std::sync::Arc<crate::creatures::Content>,
    seed: u64,
    count: [u16; 2],
    actor: Option<PreparedActor>,
) -> Game {
    let mut world = tor_world::World::new(vec![], vec![]).unwrap();
    world
        .add_region(tor_world::Region {
            id: RegionId(1),
            name: "population".into(),
            bounds: tor_world::Extent::new(64, 3, 3).unwrap(),
        })
        .unwrap();
    if multiple {
        for region in [2, 3] {
            world
                .add_region(tor_world::Region {
                    id: RegionId(region),
                    name: format!("room {region}"),
                    bounds: tor_world::Extent::new(64, 3, 3).unwrap(),
                })
                .unwrap();
        }
    }
    let mut game = Game::new(world, seed, content);
    game.configure_scenario_policy(ScenarioCapabilities::default(), Some(ActorId(1)))
        .unwrap();
    game.spawn_actor(at(1, 1), NonZeroU64::new(100).unwrap())
        .unwrap();
    let choice = PreparedActorChoice {
        carried_loot: None,
        depth_growth: DepthGrowth::Fixed {},
        advancement: vec![],
        content: "ordinary".into(),
        weight: 1,
        turn_ticks: 100,
        actor: actor.unwrap_or(PreparedActor {
            build: None,
            nutrition: crate::nutrition::NutritionRequirement::Exempt,
            identity: None,
            anatomy: None,
            body: None,
            ai: None,
            known_identities: vec![],
            velocity: None,
            asset: None,
        }),
    };
    game.configure_population(PopulationPlan {
        protagonist: ActorId(1),
        carried_item_pools: BTreeMap::new(),
        profiles: BTreeMap::from([(
            "baseline".into(),
            PopulationProfile {
                naturally_resting: Vec::new(),
                version: 1,
                stages: vec![PopulationStage {
                    id: "foes".into(),
                    version: 1,
                    count,
                    population: PopulationContent::Actors {
                        room_chance: None,
                        bands: vec![DepthBand {
                            depth: DepthInterval::Open { minimum: 1 },
                            choices: vec![choice],
                        }],
                        avoid_protagonist_sight: false,
                    },
                }],
            },
        )]),
    })
    .unwrap();
    game.configure_wandering_population(WanderingPolicy {
        stage_id: "foes".into(),
        excluded_wandering_content: BTreeSet::new(),
        initial_delay: [6700, 7300],
        retry_ticks: 400,
        chance: CarryChance {
            numerator: 1,
            denominator: 1,
        },
        living_cap: Some(8),
    })
    .unwrap();
    let mut cells = (0..64)
        .flat_map(|x| (0..3).map(move |y| at(x, y)))
        .collect::<Vec<_>>();
    if multiple {
        cells.extend((0..64).flat_map(|x| {
            (0..3).map(move |y| Location {
                region: RegionId(2),
                ..at(x, y)
            })
        }));
    }
    cells.sort();
    let scope = PreparedScope {
        scope: "floor/1".into(),
        depth: 1,
        profile: "baseline".into(),
        members: if multiple {
            BTreeSet::from([RegionId(1), RegionId(2)])
        } else {
            BTreeSet::from([RegionId(1)])
        },
        cells,
        protected: BTreeSet::new(),
        rooms: vec![],
    };
    // Production scopes encode their depth in the final path component.
    // Validate this positive fixture before any behavioral mutation.
    assert!(scope.valid());
    game.register_activation_scope(scope).unwrap();
    game
}
#[test]
fn created_birth_is_adjacent_without_stock_and_has_distinct_origin() {
    let mut game = configured();
    let before_items = game.item_ids.clone();
    let id = game.create_population_monster(ActorId(1)).unwrap().unwrap();
    let location = game.actors[&id].location;
    assert!((location.position.x - 1).abs() <= 1 && (location.position.y - 1).abs() <= 1);
    assert_ne!(location, at(1, 1));
    assert_eq!(game.item_ids, before_items);
    let population = game
        .floor_activation
        .as_ref()
        .unwrap()
        .wandering
        .as_ref()
        .unwrap();
    assert_eq!(population.births[&id].origin, BirthOrigin::Created);
    assert!(game.activation_state_valid());
}
#[test]
fn blocked_creation_allocates_nothing_and_winning_trial_rearms_without_debt() {
    let mut game = configured();
    for x in 0..=2 {
        for y in 0..=2 {
            if (x, y) != (1, 1) {
                game.spawn_actor(at(x, y), NonZeroU64::new(100).unwrap())
                    .unwrap();
            }
        }
    }
    let next = game.actor_ids.clone();
    assert_eq!(game.create_population_monster(ActorId(1)).unwrap(), None);
    assert_eq!(game.actor_ids, next);
    // Excluding the only recipe is a bounded failed trial, not a debt.
    game.floor_activation
        .as_mut()
        .unwrap()
        .wandering
        .as_mut()
        .unwrap()
        .policy
        .excluded_wandering_content
        .insert("ordinary".into());
    game.tick = game.next_wandering_event_tick().unwrap();
    game.settle_wandering_population().unwrap();
    assert_eq!(game.actor_ids, next);
    let remaining = game.next_wandering_event_tick().unwrap() - game.tick;
    assert!((6700..=7300).contains(&remaining));
    let rng = game.draws.clone();
    game.settle_wandering_population().unwrap();
    assert_eq!(game.draws.clone(), rng);
    assert!(game.activation_state_valid());
}
#[test]
fn required_population_state_survives_checkpoint_and_rejects_missing_clock_field() {
    let game = configured();
    let mut shared = crate::checkpoint::SharedState::default();
    let snapshot = game.checkpoint(&mut shared);
    let mut context = crate::checkpoint::RestoreContext::new(&shared, game.content.clone());
    context.bind_spatial_roots(&[&snapshot]).unwrap();
    assert_eq!(context.restore(snapshot).unwrap(), game);
    let encoded = serde_json::to_value(game.floor_activation.as_ref().unwrap()).unwrap();
    let restored: ActivationState = serde_json::from_value(encoded.clone()).unwrap();
    assert_eq!(&restored, game.floor_activation.as_ref().unwrap());
    let mut malformed = encoded;
    malformed["wandering"]["clocks"]["floor/1"]
        .as_object_mut()
        .unwrap()
        .remove("remaining");
    assert!(serde_json::from_value::<ActivationState>(malformed).is_err());
}
#[test]
fn uncapped_wandering_allows_a_ninth_living_monster() {
    let mut game = configured();
    game.floor_activation
        .as_mut()
        .unwrap()
        .wandering
        .as_mut()
        .unwrap()
        .policy
        .living_cap = None;
    for _ in 0..9 {
        assert!(game
            .spawn_living_population("floor/1", BirthOrigin::Wandering, None)
            .unwrap()
            .is_some());
    }
    assert!(game.activation_state_valid());
}

#[test]
fn eight_live_wanderers_exclude_initial_and_created_and_death_releases_a_slot() {
    let mut game = configured();
    // This ordinary preexisting actor has no wandering origin.
    game.spawn_actor(at(60, 2), NonZeroU64::new(100).unwrap())
        .unwrap();
    let sight: BTreeSet<_> = game
        .scene(ActorId(1))
        .unwrap()
        .into_iter()
        .map(|cell| cell.location)
        .collect();
    let mut wanderers = Vec::new();
    for _ in 0..8 {
        let id = game
            .spawn_living_population("floor/1", BirthOrigin::Wandering, None)
            .unwrap()
            .unwrap();
        assert!(!sight.contains(&game.actors[&id].location));
        wanderers.push(id);
    }
    let rng = game.draws.clone();
    assert_eq!(
        game.spawn_living_population("floor/1", BirthOrigin::Wandering, None)
            .unwrap(),
        None
    );
    assert_eq!(game.draws.clone(), rng);
    let created = game.create_population_monster(ActorId(1)).unwrap().unwrap();
    assert!(game.alive(created));
    assert_eq!(
        game.spawn_living_population("floor/1", BirthOrigin::Wandering, None)
            .unwrap(),
        None
    );
    crate::test_creatures::configure(
        &mut game,
        wanderers[0],
        "hostile",
        crate::test_creatures::species(),
    );
    crate::test_creatures::injure(&mut game, wanderers[0], 1000).unwrap();
    assert!(!game.alive(wanderers[0]));
    assert!(game
        .spawn_living_population("floor/1", BirthOrigin::Wandering, None)
        .unwrap()
        .is_some());
    assert!(game.activation_state_valid());
}
#[test]
fn wandering_exclusions_and_current_room_are_not_create_exclusions() {
    let mut game = configured();
    // A room can extend beyond sight. It must still be excluded in full.
    let state = game.floor_activation.as_mut().unwrap();
    let mut scope = (**state.scopes.get("floor/1").unwrap()).clone();
    scope.rooms = vec![PreparedRoomGroup {
        id: 1,
        cells: scope.cells.clone(),
    }];
    state.scopes.insert("floor/1".into(), Shared::new(scope));
    assert_eq!(
        game.spawn_living_population("floor/1", BirthOrigin::Wandering, None)
            .unwrap(),
        None
    );
    game.floor_activation
        .as_mut()
        .unwrap()
        .wandering
        .as_mut()
        .unwrap()
        .policy
        .excluded_wandering_content
        .insert("ordinary".into());
    assert!(game
        .create_population_monster(ActorId(1))
        .unwrap()
        .is_some());
}
#[test]
fn tall_wanderer_uses_ground_anchor_and_keeps_only_finite_spawn_location_lead() {
    let mut game = configured();
    let state = game.floor_activation.as_mut().unwrap();
    let mut plan = (*state.plan).clone();
    let profile = plan.profiles.get_mut("baseline").unwrap();
    let PopulationContent::Actors { bands, .. } = &mut profile.stages[0].population else {
        unreachable!()
    };
    let choice = &mut bands[0].choices[0];
    profile.naturally_resting.push(choice.content.clone());
    let definition = &mut choice.actor;
    definition.build = Some(crate::creatures::record::BuildRecord::capture(
        &crate::test_creatures::build(crate::test_creatures::species()),
    ));
    definition.identity = Some(crate::CreatureIdentity {
        corpse_identity: "item.corpse.test.wanderer".parse().unwrap(),
        name: "wanderer".into(),
        faction: "hostile".into(),
    });
    definition.body = Some(crate::BodySpec {
        cells: vec![[0, 0, 0], [0, 0, 1]],
        eye: [0, 0, 1],
        mass: 80,
    });
    state.plan = Shared::new(plan);
    assert!(game.activation_state_valid());
    let id = game
        .spawn_living_population("floor/1", BirthOrigin::Wandering, None)
        .unwrap()
        .unwrap();
    assert_eq!(game.actors[&id].location.position.z, 0);
    assert!(
        game.actors[&id].natural_rest.is_none(),
        "the same enrolled recipe must spawn awake when chosen by the wandering clock"
    );
    let alert = game.actors[&id].awareness.alert.unwrap();
    assert_eq!(alert.location, at(1, 1));
    assert_eq!(alert.expires, 1000);
    game.teleport(ActorId(1), at(3, 1)).unwrap();
    assert_eq!(game.actors[&id].awareness.alert.unwrap().location, at(1, 1));
    assert_eq!(game.actors[&id].awareness.alert_at(1000), None);
    let created = game.create_population_monster(ActorId(1)).unwrap().unwrap();
    assert!(game.actors[&created].awareness.alert.is_none());
    assert!(
        game.actors[&created].natural_rest.is_none(),
        "a spell-created copy of an enrolled recipe must spawn awake"
    );
}
fn wanderer_fixture(
    disposition: crate::behavior::Disposition,
    erratic: bool,
    origin: Option<BirthOrigin>,
) -> (Game, ActorId) {
    use crate::behavior::{Disposition, IdleBehavior};
    use crate::locomotion::{LocomotionValue, MovementChance};
    use crate::rules::{Modifier, ModifierOp, Scope};

    let mut species = crate::test_creatures::species();
    species.id = crate::content_ids::SpeciesId::new(match (erratic, disposition) {
        (true, _) => "test_bat",
        (_, Disposition::Greedy) => "test_orc",
        _ => "test_yeti",
    })
    .unwrap();
    species.behavior.disposition = disposition;
    species.behavior.idle = IdleBehavior::Wait;
    species.behavior.memory_ticks = 1000;
    if erratic {
        species.modifiers.extend([
            Modifier {
                cancellable: false,
                scope: Scope::Always,
                op: ModifierOp::Locomotion {
                    value: LocomotionValue::Flying { enabled: true },
                },
            },
            Modifier {
                cancellable: false,
                scope: Scope::Always,
                op: ModifierOp::Locomotion {
                    value: LocomotionValue::Erratic {
                        chance: Some(MovementChance {
                            numerator: 1,
                            denominator: 2,
                        }),
                    },
                },
            },
        ]);
    }
    let content = crate::test_creatures::content_with(species.clone(), vec![]);
    let mut game = configured_with_content(false, content);
    let pc = ActorId(1);
    crate::test_creatures::configure(&mut game, pc, "hero", species.clone());
    game.configure_run(
        pc,
        BTreeSet::from([pc]),
        BTreeMap::from([("foe".into(), BTreeSet::from(["hero".into()]))]),
    )
    .unwrap();
    let state = game.floor_activation.as_mut().unwrap();
    let mut plan = (*state.plan).clone();
    let PopulationContent::Actors { bands, .. } =
        &mut plan.profiles.get_mut("baseline").unwrap().stages[0].population
    else {
        unreachable!()
    };
    let recipe = &mut bands[0].choices[0].actor;
    let build = crate::test_creatures::build(species);
    recipe.build = Some(crate::creatures::record::BuildRecord::capture(&build));
    recipe.identity = Some(crate::CreatureIdentity {
        corpse_identity: "item.corpse.test.wanderer".parse().unwrap(),
        name: "passive foe".into(),
        faction: "foe".into(),
    });
    recipe.ai = Some(crate::ai::AiProfile {
        idle: IdleBehavior::Wait,
        flee_percent: 0,
        gold: disposition == Disposition::Greedy,
        ..Default::default()
    });
    let definition = recipe.clone();
    state.plan = Shared::new(plan);
    let foe = if let Some(origin) = origin {
        let foe = game
            .spawn_living_population("floor/1", origin, None)
            .unwrap()
            .unwrap();
        game.teleport(foe, at(5, 1)).unwrap();
        foe
    } else {
        game.spawn_prepared_actor_in_candidate(
            &definition,
            at(5, 1),
            NonZeroU64::new(100).unwrap(),
            Some(build),
            None,
        )
        .unwrap()
        .0
    };
    game.teleport(pc, at(8, 1)).unwrap();
    // Fixture relocations bypass observed travel. Teach the current
    // disclosed cells exactly as ordinary in-world movement does.
    game.refresh_navigation();
    assert!(game.travel_route(foe, at(8, 1)).is_ok());
    assert!(game
        .observe(foe)
        .unwrap()
        .visible_actors
        .iter()
        .any(|v| v.id == pc));
    assert!(!game.attack_available(foe, pc));
    let sight = game.decision_snapshot(foe).unwrap().sight;
    assert!(game.actor_visible_in_sight(foe, pc, &sight));
    assert_eq!(game.actors[&foe].behavior.engagement, None);
    (game, foe)
}

#[test]
fn passive_wanderers_acquire_the_visible_player_with_or_without_a_lead() {
    use crate::{behavior::Disposition, Action, Direction};
    let pc = ActorId(1);
    for (erratic, stale_lead) in [(true, true), (true, false), (false, false)] {
        let (mut game, foe) =
            wanderer_fixture(Disposition::Passive, erratic, Some(BirthOrigin::Wandering));
        // Ordinary location alerts are limited by disposition. Install
        // the requested stale-lead witness after positioning the actors;
        // the no-lead case uses the actual passive birth defaults.
        let expires = game.actor_clock(foe) + 1000;
        game.actors.get_mut(&foe).unwrap().awareness.alert =
            stale_lead.then_some(crate::awareness::LocationAlert {
                location: at(1, 1),
                expires,
            });
        // SplitMix state's first draw at zero is odd: decline the erratic turn.
        game.actors.get_mut(&foe).unwrap().behavior.rng = 0;
        let chosen = game.choose_ai(foe).unwrap();
        assert_eq!(
            chosen.behavior.engagement.map(|e| (e.target, e.location)),
            Some((pc, at(8, 1))),
            "visible player should supersede search, erratic={erratic} stale={stale_lead}"
        );
        assert_eq!(chosen.action, Action::Move(Direction::East));

        game.teleport(pc, at(6, 1)).unwrap();
        assert!(game.attack_available(foe, pc));
        let chosen = game.choose_ai(foe).unwrap();
        assert!(
            matches!(
                chosen.action,
                Action::UseAbility { id, invocation: crate::abilities::AbilityInvocation {
                    aim: crate::abilities::AbilityAim::ActorTarget { target }, ..
                }, .. } if id.as_str() == "basic_melee" && target == pc
            ),
            "in reach the wanderer must attempt a melee attack"
        );
    }

    for origin in [None, Some(BirthOrigin::Created)] {
        let (mut game, ordinary) = wanderer_fixture(Disposition::Passive, true, origin);
        game.actors.get_mut(&ordinary).unwrap().behavior.rng = 0;
        game.teleport(pc, at(6, 1)).unwrap();
        assert!(game.attack_available(ordinary, pc));
        let decision = game.choose_ai(ordinary).unwrap();
        assert_eq!(decision.action, Action::Wait);
        assert!(decision.behavior.engagement.is_none());
    }
}

#[test]
fn a_wandering_bat_can_deviate_and_resume_pursuit() {
    use crate::{behavior::Disposition, Action};
    let pc = ActorId(1);
    let (mut game, bat) =
        wanderer_fixture(Disposition::Passive, true, Some(BirthOrigin::Wandering));

    // Select a reproducible away move followed by a non-erratic draw.
    let preview = (0..128)
        .find_map(|seed| {
            let mut rng = seed;
            if !crate::dice::random_word(&mut rng).is_multiple_of(2) {
                return None;
            }
            crate::dice::random_word(&mut rng);
            if crate::dice::random_word(&mut rng).is_multiple_of(2) {
                return None;
            }
            game.actors.get_mut(&bat).unwrap().behavior.rng = seed;
            let Action::Move(direction) = game.choose_ai(bat)?.action else {
                return None;
            };
            (direction.delta().0 < 0).then_some(direction)
        })
        .expect("at least one disclosed erratic move steps away before an ordinary turn");
    game.act(pc, Action::Wait).unwrap();
    game.admit_ai_intention(bat).unwrap();
    let execution = game.execute_next_intention().unwrap();
    assert_eq!(execution.action, Some(Action::Move(preview)));
    execution.outcome.unwrap();
    assert!(game.actors[&bat].location.position.x < 5);
    assert_eq!(
        game.actors[&bat]
            .behavior
            .engagement
            .map(|entry| entry.target),
        Some(pc)
    );
    assert!(game.travel_route(bat, at(8, 1)).is_ok());
    let next = game.choose_ai(bat).unwrap();
    assert!(matches!(next.action, Action::Move(direction) if direction.delta().0 > 0));
    assert_eq!(next.behavior.engagement.map(|entry| entry.target), Some(pc));
}

#[test]
fn a_greedy_wanderer_switches_from_safe_gold_only_after_sight() {
    use crate::{behavior::Disposition, Action, Direction, ItemClass, ItemId, ItemSpec};
    let pc = ActorId(1);
    let (mut game, orc) =
        wanderer_fixture(Disposition::Greedy, false, Some(BirthOrigin::Wandering));
    game.actors.get_mut(&orc).unwrap().awareness.alert = None;
    game.teleport(pc, at(40, 1)).unwrap();
    let sight = game.decision_snapshot(orc).unwrap().sight;
    assert!(!game.actor_visible_in_sight(orc, pc, &sight));
    let mut gold = ItemSpec::ordinary("item.test.gold-coin".parse().unwrap(), "gold coin".into());
    gold.class = ItemClass::Coin;
    gold.stackable = true;
    gold.currency = Some(crate::CurrencyKind::Gold);
    game.place_item_stack(20, at(5, 1), None, 7, gold).unwrap();
    let before = game.choose_ai(orc).unwrap();
    assert_eq!(
        before.action,
        Action::Take {
            item: ItemId(20),
            quantity: Some(7)
        }
    );
    assert!(before.behavior.engagement.is_none());

    game.teleport(pc, at(8, 1)).unwrap();
    let after = game.choose_ai(orc).unwrap();
    assert!(game
        .observe(orc)
        .unwrap()
        .visible_actors
        .iter()
        .any(|other| other.id == pc));
    assert!(!game.attack_available(pc, orc));
    assert_eq!(
        after.behavior.engagement.map(|entry| entry.target),
        Some(pc)
    );
    assert_eq!(after.action, Action::Move(Direction::East));
}

fn partial_transition(
    game: &mut Game,
    active: &[u64],
    loaded: &[u64],
    records: &mut crate::MemoryRecords,
) {
    let (_, _, _) = game
        .transition_regions_counted_deferred(
            &crate::RegionTransition {
                active: active.iter().copied().map(RegionId).collect(),
                loaded: loaded.iter().copied().map(RegionId).collect(),
            },
            records,
        )
        .unwrap();
}

#[test]
fn revisited_partial_floor_allows_adjacent_creation_and_resident_wandering_without_preload() {
    let mut game = configured_regions(true);
    let mut records = crate::MemoryRecords::default();
    partial_transition(&mut game, &[1], &[1, 3], &mut records);
    assert!(game.world.region(RegionId(2)).is_none());
    assert!(game
        .floor_activation
        .as_ref()
        .unwrap()
        .floors
        .contains_key("floor/1"));
    let created = game.create_population_monster(ActorId(1)).unwrap().unwrap();
    assert_eq!(game.actors[&created].location.region, RegionId(1));
    let mut misses = 0;
    let mut births = 0;
    for _ in 0..64 {
        match game
            .spawn_living_population("floor/1", BirthOrigin::Wandering, None)
            .unwrap()
        {
            Some(id) => {
                births += 1;
                assert_eq!(game.actors[&id].location.region, RegionId(1));
            }
            None => misses += 1,
        }
    }
    assert!(
        births > 0,
        "partial residency must not categorically suppress wanderers"
    );
    assert!(
        misses > 0,
        "unavailable candidates/cap remain bounded misses"
    );
    assert!(
        game.world.region(RegionId(2)).is_none(),
        "spawning never preloads remote geometry"
    );
    assert!(game.activation_state_valid());
}

#[test]
fn detached_live_wanderers_keep_capacity_and_a_dead_detached_body_does_not() {
    let mut game = configured_regions(true);
    let mut ids = Vec::new();
    for _ in 0..8 {
        ids.push(
            game.spawn_living_population("floor/1", BirthOrigin::Wandering, None)
                .unwrap()
                .unwrap(),
        );
    }
    // Move every wanderer into region 2, on whichever free cells remain:
    // the births themselves may already stand there.
    let mut x = 20;
    for id in &ids {
        while game
            .teleport(
                *id,
                Location {
                    region: RegionId(2),
                    ..at(x, 1)
                },
            )
            .is_err()
        {
            x += 1;
        }
        x += 1;
    }
    let mut records = crate::MemoryRecords::default();
    partial_transition(&mut game, &[1], &[1, 3], &mut records);
    assert!(ids.iter().all(|id| !game.actors.contains_key(id)));
    assert_eq!(
        game.spawn_living_population("floor/1", BirthOrigin::Wandering, None)
            .unwrap(),
        None
    );
    assert!(game
        .create_population_monster(ActorId(1))
        .unwrap()
        .is_some());
    partial_transition(&mut game, &[1, 2], &[1, 2, 3], &mut records);
    crate::test_creatures::configure(
        &mut game,
        ids[0],
        "hostile",
        crate::test_creatures::species(),
    );
    crate::test_creatures::injure(&mut game, ids[0], 1000).unwrap();
    assert!(!game.alive(ids[0]));
    partial_transition(&mut game, &[1], &[1, 3], &mut records);
    assert!(!game
        .floor_activation
        .as_ref()
        .unwrap()
        .wandering
        .as_ref()
        .unwrap()
        .births
        .contains_key(&ids[0]));
    let mut born = None;
    for _ in 0..64 {
        born = game
            .spawn_living_population("floor/1", BirthOrigin::Wandering, None)
            .unwrap();
        if born.is_some() {
            break;
        }
    }
    assert!(
        born.is_some(),
        "one death releases one slot even after its corpse detaches"
    );
    assert_eq!(
        game.spawn_living_population("floor/1", BirthOrigin::Wandering, None)
            .unwrap(),
        None
    );
}

#[test]
fn full_game_floor_clock_freezes_through_checkpoint_and_resumes_same_fraction() {
    let mut game = configured_regions(true);
    let mut records = crate::MemoryRecords::default();
    let initial_deadline = game.next_wandering_event_tick().unwrap();
    game.act(ActorId(1), crate::Action::Wait).unwrap();
    assert!(game.tick > 0 && game.tick < initial_deadline);
    partial_transition(&mut game, &[1], &[1, 3], &mut records);
    game.teleport(
        ActorId(1),
        Location {
            region: RegionId(3),
            ..at(1, 1)
        },
    )
    .unwrap();
    partial_transition(&mut game, &[3], &[1, 3], &mut records);
    let frozen_at = game.tick;
    let remaining = initial_deadline - frozen_at;
    assert_eq!(game.next_wandering_event_tick(), None);
    for _ in 0..5 {
        game.act(ActorId(1), crate::Action::Wait).unwrap();
    }
    assert!(game.tick > frozen_at);
    let rng = game.draws.clone();
    let mut shared = crate::checkpoint::SharedState::default();
    let snapshot = game.checkpoint(&mut shared);
    let mut context = crate::checkpoint::RestoreContext::new(&shared, game.content.clone());
    context.bind_spatial_roots(&[&snapshot]).unwrap();
    let mut resumed = context.restore(snapshot).unwrap();
    assert_eq!(resumed, game);
    assert_eq!(resumed.draws.clone(), rng);
    assert_eq!(resumed.next_wandering_event_tick(), None);
    partial_transition(&mut resumed, &[1, 3], &[1, 3], &mut records);
    assert_eq!(
        resumed.next_wandering_event_tick(),
        Some(resumed.tick + remaining)
    );
    assert!(resumed.world.region(RegionId(2)).is_none());
    assert!(resumed.activation_state_valid());
}

#[test]
fn mixed_species_birth_uses_the_full_region_identity_after_restore() {
    use crate::creatures::Gender;
    let mut species = crate::test_creatures::species();
    species.gender_choices =
        Some(serde_json::from_value(serde_json::json!(["male", "female"])).unwrap());
    let mut game = configured_with_content(
        true,
        crate::test_creatures::content_with(species.clone(), vec![]),
    );
    let build = crate::test_creatures::build(species);
    let definition = PreparedActor {
        build: Some(crate::creatures::record::BuildRecord::capture(&build)),
        nutrition: crate::nutrition::NutritionRequirement::Exempt,
        identity: Some(crate::CreatureIdentity {
            corpse_identity: "item.corpse.test.wanderer".parse().unwrap(),
            name: "wanderer".into(),
            faction: "neutral".into(),
        }),
        anatomy: None,
        body: None,
        ai: None,
        known_identities: vec![],
        velocity: None,
        asset: None,
    };
    let mut births = Vec::new();
    for (region, expected_id, gender) in [
        (1, 4_294_968_321, Gender::Male),
        (3, 12_884_902_913, Gender::Female),
    ] {
        let location = Location {
            region: RegionId(region),
            ..at(4, 1)
        };
        let actor = game
            .spawn_standalone_creature(
                &definition,
                location,
                NonZeroU64::new(100).unwrap(),
                |s, _| s,
            )
            .unwrap();
        assert_eq!(actor, ActorId(expected_id));
        assert_eq!(game.actors[&actor].birth_gender, Some(gender));
        births.push((actor, gender));
    }
    let mut shared = crate::checkpoint::SharedState::default();
    let snapshot = game.checkpoint(&mut shared);
    let mut context = crate::checkpoint::RestoreContext::new(&shared, game.content.clone());
    context.bind_spatial_roots(&[&snapshot]).unwrap();
    let restored = context.restore(snapshot).unwrap();
    for (actor, gender) in births {
        assert_eq!(restored.actors[&actor].birth_gender, Some(gender));
    }
}

/// A foe with a full first Hit Die, one rolled Hit Die and a Health penalty
/// that outweighs its lower rolls.
fn frail_foe() -> (std::sync::Arc<crate::creatures::Content>, PreparedActor) {
    foe_with_health_penalty(4)
}

/// A foe whose second Hit Die must roll above `penalty` for it to have Health.
fn foe_with_health_penalty(
    penalty: i64,
) -> (std::sync::Arc<crate::creatures::Content>, PreparedActor) {
    use crate::progression::HdSource;
    use crate::rules::{Modifier, ModifierOp, Scope, Stat};
    let mut species = crate::test_creatures::species();
    species.modifiers.retain(|modifier| {
        !matches!(
            &modifier.op,
            ModifierOp::Add {
                stat: Stat::Health,
                ..
            }
        )
    });
    let sources = [HdSource::Racial, HdSource::Racial];
    let unmodified =
        crate::test_creatures::build_with(species.clone(), vec![], &[HdSource::Racial])
            .derive()
            .unwrap()
            .maximum_health;
    species.modifiers.push(Modifier {
        cancellable: false,
        scope: Scope::Always,
        op: ModifierOp::Add {
            stat: Stat::Health,
            value: -(unmodified as i64) - penalty,
        },
    });
    let build = crate::test_creatures::build_with(species.clone(), vec![], &sources);
    let actor = PreparedActor {
        build: Some(crate::creatures::record::BuildRecord::capture(&build)),
        nutrition: crate::nutrition::NutritionRequirement::Exempt,
        identity: Some(crate::CreatureIdentity {
            corpse_identity: "item.corpse.test.frail".parse().unwrap(),
            name: "frail foe".into(),
            faction: "foe".into(),
        }),
        anatomy: None,
        body: None,
        ai: None,
        known_identities: vec![],
        velocity: None,
        asset: None,
    };
    (crate::test_creatures::content_with(species, vec![]), actor)
}

/// Run a birth under the current rule and under the rule used to verify a
/// recorded failure. Every current birth must succeed with a living foe. A
/// birth that the old rule accepted must be unchanged.
fn births_live(mut games: Vec<Game>, birth: impl Fn(&mut Game) -> Result<(), GameError>) {
    let mut refused = 0;
    let total = games.len();
    for game in &mut games {
        let mut recorded = game.clone();
        recorded.replaying_intention_failure = true;
        let old = birth(&mut recorded);
        recorded.replaying_intention_failure = false;
        birth(game).unwrap();
        let foes: Vec<_> = game
            .actors
            .iter()
            .filter(|(id, _)| **id != ActorId(1))
            .collect();
        assert_eq!(foes.len(), 1);
        assert!(foes[0].1.alive());
        assert!(game.creature(*foes[0].0).unwrap().health().maximum() > 0);
        assert!(game.activation_state_valid());
        match old {
            Ok(()) => assert!(*game == recorded, "a living birth keeps its rolls"),
            Err(error) => {
                assert_eq!(
                    error,
                    GameError::Build(crate::creatures::BuildError::InvalidDefinition)
                );
                refused += 1;
            }
        }
    }
    assert!(
        refused > 0 && refused < total,
        "both kinds of roll must occur: {refused} of {total}"
    );
}

#[test]
fn a_wanderer_whose_rolls_leave_no_health_is_rolled_again() {
    let (content, foe) = frail_foe();
    let games = (0..24)
        .map(|seed| {
            let mut game =
                prepared_with_actor(false, content.clone(), seed, [0, 0], Some(foe.clone()));
            game.activate_initial_floor().unwrap();
            let state = game.floor_activation.as_mut().unwrap();
            let clock = state
                .wandering
                .as_mut()
                .unwrap()
                .clocks
                .get_mut("floor/1")
                .unwrap();
            clock.remaining = 0;
            game
        })
        .collect();
    births_live(games, Game::settle_wandering_population);
}

#[test]
fn a_floor_foe_whose_rolls_leave_no_health_is_rolled_again() {
    let (content, foe) = frail_foe();
    let games = (0..24)
        .map(|seed| prepared_with_actor(false, content.clone(), seed, [1, 1], Some(foe.clone())))
        .collect();
    births_live(games, Game::activate_initial_floor);
}

#[test]
fn a_wanderer_that_can_never_live_is_skipped_without_refusing_the_turn() {
    let (content, foe) = foe_with_health_penalty(1000);
    let mut game = prepared_with_actor(false, content, 42, [0, 0], Some(foe));
    game.activate_initial_floor().unwrap();
    game.floor_activation
        .as_mut()
        .unwrap()
        .wandering
        .as_mut()
        .unwrap()
        .clocks
        .get_mut("floor/1")
        .unwrap()
        .remaining = 0;
    let mut recorded = game.clone();
    recorded.replaying_intention_failure = true;
    assert!(recorded.settle_wandering_population().is_err());

    game.settle_wandering_population().unwrap();
    assert_eq!(game.actors.len(), 1, "nobody arrived");
    let wandering = game
        .floor_activation
        .as_ref()
        .unwrap()
        .wandering
        .as_ref()
        .unwrap();
    assert!(wandering.births.is_empty());
    assert!(
        wandering.clocks["floor/1"].remaining >= 6700,
        "the next arrival is scheduled as usual"
    );
    assert!(game.activation_state_valid());
}
