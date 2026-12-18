use crate::{ActorId, Game, RegionTransition};
use std::num::NonZeroU64;
use tor_world::{Location, Position, RegionId};

fn at(region: u64, x: i32) -> Location {
    Location {
        region: RegionId(region),
        position: Position { x, y: 1, z: 0 },
    }
}

/// A five-region corridor with region 4 frozen and a neutral actor in
/// region 3, far from its edges, with residency settled.
fn settled() -> (Game, ActorId) {
    let mut game = Game::region_corridor(42, 5, crate::test_creatures::content());
    let actor = game
        .spawn_actor(at(3, 4), NonZeroU64::new(100).unwrap())
        .unwrap();
    crate::test_creatures::configure(
        &mut game,
        actor,
        "neutral",
        crate::test_creatures::species(),
    );
    game.freeze_region_for_body_return_test(RegionId(4))
        .unwrap();
    assert!(game.residency_holds(&RegionTransition::default()));
    game.mark_residency_settled();
    (game, actor)
}

#[test]
fn residency_may_grow_until_it_is_first_settled() {
    let game = Game::region_corridor(42, 5, crate::test_creatures::content());
    assert!(game.residency_may_grow());
}

#[test]
fn a_transaction_that_moves_no_pin_out_needs_no_region() {
    let (mut game, actor) = settled();
    assert!(!game.residency_may_grow(), "nothing changed");
    game.teleport(actor, at(3, 6)).unwrap();
    assert!(!game.residency_may_grow(), "its reach stays in region 3");
    assert!(game.residency_holds(&RegionTransition::default()));
}

#[test]
fn a_pin_reaching_a_frozen_region_may_grow_residency() {
    let (mut game, actor) = settled();
    game.teleport(actor, at(3, 10)).unwrap();
    assert!(
        !game.residency_holds(&RegionTransition::default()),
        "its reach needs frozen region 4 active"
    );
    assert!(game.residency_may_grow());
}

#[test]
fn a_clock_advance_needs_no_region_but_a_moved_reference_point_may() {
    let (mut game, actor) = settled();
    let tick = game.tick();
    game.advance_physics(tick + 50).unwrap();
    assert!(!game.residency_may_grow(), "no region pin reads the clock");

    let (mut game, actor_b) = settled();
    assert_eq!(actor, actor_b);
    game.add_reference_point(crate::ReferencePoint {
        target: crate::ReferenceTarget::Actor(actor),
        active_radius: Some(0),
        load_radius: Some(0),
        observes: false,
    })
    .unwrap();
    assert!(game.residency_may_grow(), "the reference points changed");
    game.mark_residency_settled();
    assert!(!game.residency_may_grow());
    game.teleport(actor, at(3, 6)).unwrap();
    assert!(
        !game.residency_may_grow(),
        "a reference point's target moved within its active region"
    );
    game.mark_residency_settled();
    // Only the point pins this: the actor's own pins hold in frozen region 4.
    game.actors.get_mut(&actor).unwrap().location = at(4, 6);
    assert!(game.actor_pins_resident(actor, &game.current_regions()));
    assert!(
        game.residency_may_grow(),
        "a reference point's target entered a frozen region"
    );
}

/// Pin checks the residency question ran: actor rows built and actor
/// geometry read.
fn pin_reads(check: impl FnOnce() -> bool) -> (bool, usize, usize) {
    let before = crate::diagnostics::work_counts();
    let answer = check();
    let after = crate::diagnostics::work_counts();
    (
        answer,
        after.region_contribution_actor_rebuilds - before.region_contribution_actor_rebuilds,
        after.streaming_actor_region_queries - before.streaming_actor_region_queries,
    )
}

#[test]
fn the_ledger_marks_only_writes_that_change_a_pin_besides_placement() {
    let (mut game, actor) = settled();
    game.teleport(actor, at(3, 6)).unwrap();
    game.actors.get_mut(&actor).unwrap().ready_at += 1;
    drop(game.actors.awareness_mut(&actor).unwrap());
    assert!(
        !game.changes_since_residency().unwrap().0[&actor].pins,
        "a move and an unpinned field change no pin"
    );
    let tick = game.tick();
    game.actors.get_mut(&actor).unwrap().motion.active_fall = Some(crate::physics::ActiveFall {
        owner: actor,
        episode: NonZeroU64::new(1).unwrap(),
        started_at: tick,
    });
    assert!(
        game.changes_since_residency().unwrap().0[&actor].pins,
        "the fall an actor rides is a pin"
    );
}

#[test]
fn an_actor_written_in_place_has_no_pin_read() {
    let (mut game, actor) = settled();
    game.actors.get_mut(&actor).unwrap().ready_at += 1;
    assert_eq!(pin_reads(|| game.residency_may_grow()), (false, 0, 0));
}

#[test]
fn an_actor_moving_within_active_regions_has_only_its_own_pins_read() {
    let (mut game, actor) = settled();
    game.teleport(actor, at(3, 6)).unwrap();
    // Its own geometry, and no row built for the index of who reads whom.
    assert_eq!(pin_reads(|| game.residency_may_grow()), (false, 0, 1));
}

#[test]
fn a_pin_changed_in_place_has_the_actors_own_pins_read() {
    let (mut game, actor) = settled();
    let tick = game.tick();
    game.actors.get_mut(&actor).unwrap().motion.active_fall = Some(crate::physics::ActiveFall {
        owner: actor,
        episode: NonZeroU64::new(1).unwrap(),
        started_at: tick,
    });
    assert_eq!(pin_reads(|| game.residency_may_grow()), (false, 0, 1));
}

#[test]
fn a_move_out_of_the_active_regions_has_its_readers_pins_read() {
    let (mut game, actor) = settled();
    let item = game
        .place_item(at(3, 2), "item.test.token".parse().unwrap(), "token".into())
        .unwrap();
    let hold = crate::supplies::ItemHold {
        key: crate::supplies::ItemClaimKey {
            lineage: crate::supplies::PreparationLineage {
                actor,
                origin: crate::IntentionId(1),
            },
            cost_ordinal: 0,
        },
        quantity: 1,
    };
    game.items.edit(item, |item| item.holds.push(hold));
    assert!(game.residency_holds(&RegionTransition::default()));
    game.mark_residency_settled();
    game.actors.get_mut(&actor).unwrap().location = at(4, 6);
    // Frozen region 4 holds the holder's own pins, but the held item lies in
    // active region 3, so its row needs the holder's region active too.
    let current = game.current_regions();
    assert!(game.actor_pins_resident(actor, &current));
    let (grows, rows, _) = pin_reads(|| game.residency_may_grow());
    assert!(grows);
    assert!(rows > 0, "the index of who reads whom answered");
    assert!(!game.residency_holds(&RegionTransition::default()));
}

#[test]
fn a_change_after_residency_settled_counts_even_once_committed() {
    let (mut game, actor) = settled();
    game.teleport(actor, at(3, 10)).unwrap();
    game.commit_settled();
    assert!(
        game.residency_may_grow(),
        "the move came after residency was last settled"
    );
}

#[test]
fn an_observer_moving_within_its_region_may_need_a_newly_seen_region() {
    let mut game = Game::region_corridor(42, 5, crate::test_creatures::content());
    let actor = game
        .spawn_actor(at(3, 4), NonZeroU64::new(100).unwrap())
        .unwrap();
    crate::test_creatures::configure(
        &mut game,
        actor,
        "neutral",
        crate::test_creatures::species(),
    );
    game.add_reference_point(crate::ReferencePoint {
        target: crate::ReferenceTarget::Actor(actor),
        active_radius: Some(0),
        load_radius: Some(0),
        observes: true,
    })
    .unwrap();
    game.freeze_region_for_body_return_test(RegionId(5))
        .unwrap();
    assert!(game.residency_holds(&RegionTransition::default()));
    game.mark_residency_settled();
    assert!(!game.residency_may_grow());

    // Stepping deeper into region 3 brings frozen region 5 into view. The
    // point stays in its region and the actor's own pins stay resident, so
    // only the observer's scene asks for it.
    game.actors.get_mut(&actor).unwrap().location = at(3, 8);
    let current = game.current_regions();
    assert!(game.actor_pins_resident(actor, &current));
    assert!(
        !game.residency_holds(&RegionTransition::default()),
        "the observer now sees frozen region 5"
    );
    assert!(game.residency_may_grow());
}

#[test]
fn an_observer_whose_senses_grow_in_place_may_need_a_newly_sensed_region() {
    use crate::attributes::{Attribute, Attributes};
    use crate::rules::{AmountExpr, Effect};
    let mut species = crate::test_creatures::species();
    let mut values = species.default_attributes.values();
    values.awareness = 5;
    species.default_attributes = Attributes::new(values).unwrap();
    let content = crate::test_creatures::content_with(species.clone(), vec![]);
    let mut game = Game::region_corridor(42, 5, content);
    for region in 1..=5 {
        game.set_region_light(RegionId(region), false).unwrap();
    }
    let actor = game
        .spawn_actor(at(3, 4), NonZeroU64::new(100).unwrap())
        .unwrap();
    crate::test_creatures::configure(&mut game, actor, "neutral", species);
    let awareness = |amount| AmountExpr::Fixed { amount };
    game.apply_effects(
        actor,
        &[Effect::LoseAttribute {
            attribute: Attribute::Awareness,
            amount: awareness(2),
        }],
    )
    .unwrap();
    game.add_reference_point(crate::ReferencePoint {
        target: crate::ReferenceTarget::Actor(actor),
        active_radius: Some(0),
        load_radius: Some(0),
        observes: true,
    })
    .unwrap();
    game.freeze_region_for_body_return_test(RegionId(4))
        .unwrap();
    assert!(game.residency_holds(&RegionTransition::default()));
    game.mark_residency_settled();
    assert!(!game.residency_may_grow());

    // In the dark only its nonvisual sense reaches past its own region.
    // Restoring Awareness widens that sense to frozen region 4 without
    // moving the actor.
    let location = game.actors[&actor].location;
    game.apply_effects(
        actor,
        &[Effect::RestoreAttribute {
            attribute: Attribute::Awareness,
            amount: awareness(2),
        }],
    )
    .unwrap();
    assert_eq!(game.actors[&actor].location, location);
    assert!(
        !game.residency_holds(&RegionTransition::default()),
        "the observer now senses frozen region 4"
    );
    assert!(game.residency_may_grow());
}

/// A dark corridor with region 4 frozen, an observer at the start of region
/// 3, and a neutral actor in region 3 that carries an unlit torch of radius
/// 8, or leaves it on the ground when `carried` is false. Residency settled.
fn dark_torch(carried: bool) -> (Game, ActorId, crate::ItemId) {
    let mut game = Game::region_corridor(42, 5, crate::test_creatures::content());
    for region in 1..=5 {
        game.set_region_light(RegionId(region), false).unwrap();
    }
    let spawn = |game: &mut Game, x| {
        let id = game
            .spawn_actor(at(3, x), NonZeroU64::new(100).unwrap())
            .unwrap();
        crate::test_creatures::configure(game, id, "neutral", crate::test_creatures::species());
        id
    };
    let observer = spawn(&mut game, 0);
    let bearer = spawn(&mut game, 1);
    let mut spec = crate::ItemSpec::ordinary(
        "item.test.ordinary-torch".parse().unwrap(),
        "ordinary torch".into(),
    );
    spec.class = crate::ItemClass::Tool;
    spec.held_light = Some(crate::HeldLightSpec {
        radius: 8,
        fuel_ticks: 1000,
    });
    spec.equipment = Some(crate::EquipmentSpec {
        slot: crate::content_ids::EquipmentSlot::new("held_light").unwrap(),
        periodic_relocation: None,
        armor: None,
        attack: None,
        weapon_profile: None,
        modifiers: vec![],
        potency_modifiers: vec![],
    });
    let (place, owner) = if carried {
        (at(3, 1), Some(bearer))
    } else {
        (at(3, 6), None)
    };
    let torch = game.place_item_stack(30, place, owner, 1, spec).unwrap();
    if carried {
        let slot = game
            .anatomy(bearer)
            .unwrap()
            .slots
            .iter()
            .position(|slot| slot.as_str() == "held_light")
            .unwrap();
        game.equip_authored(bearer, torch, crate::EquipmentSlotId(slot as u16))
            .unwrap();
        game.set_item_light(torch, true).unwrap();
    }
    game.add_reference_point(crate::ReferencePoint {
        target: crate::ReferenceTarget::Actor(observer),
        active_radius: Some(0),
        load_radius: Some(0),
        observes: true,
    })
    .unwrap();
    game.freeze_region_for_body_return_test(RegionId(4))
        .unwrap();
    assert!(game.residency_holds(&RegionTransition::default()));
    game.mark_residency_settled();
    assert!(!game.residency_may_grow());
    (game, bearer, torch)
}

#[test]
fn a_carried_light_moving_into_an_observers_view_of_a_frozen_region_may_grow_residency() {
    let (mut game, bearer, _) = dark_torch(true);
    game.actors.get_mut(&bearer).unwrap().location = at(3, 6);
    assert!(
        game.actor_pins_resident(bearer, &game.current_regions()),
        "the bearer's own reach and view stay resident"
    );
    assert!(
        !game.residency_holds(&RegionTransition::default()),
        "the observer now sees the torch light frozen region 4"
    );
    assert!(game.residency_may_grow());
}

#[test]
fn a_light_lit_where_it_lies_may_grow_residency() {
    let (mut game, _, torch) = dark_torch(false);
    game.set_item_light(torch, true).unwrap();
    assert!(
        !game.residency_holds(&RegionTransition::default()),
        "the observer now sees the torch light frozen region 4"
    );
    assert!(game.residency_may_grow());
}

/// Once monster detection runs, its owner's floor scope is a load-only pin.
/// The owner moving within active regions needs no region: its footprint is
/// read alone, and the scope is resident.
#[test]
fn an_actor_with_a_resident_footprint_moving_within_its_region_needs_no_region() {
    use crate::detection_lifecycle::tests::{dose, finish, fixture, potion, start};
    use crate::perception::contract_fixtures::OWNER;
    use crate::spatial_scope::registry::{Budget, Scope};
    let mut game = fixture();
    let item = potion(&mut game, crate::ItemDiscovery::SelfEffect, dose());
    game.register_spatial_scope(
        Scope {
            id: "fixture.chart.scope".into(),
            members: vec![RegionId(1), RegionId(2)],
            primary: vec![],
            rooms: vec![],
            mapping: crate::spatial_scope::mapping::MappingCertification::Uncertified,
        },
        &Budget {
            scopes: 1,
            members: 2,
            rooms: 0,
            passages: 0,
            runs: 0,
            expanded_refs: 0,
            label_bytes: 64,
        },
    )
    .unwrap();
    let due = start(&mut game, item);
    finish(&mut game, due);
    assert!(game.monster_detection_active(OWNER), "positive capability");
    let only = RegionTransition {
        active: [RegionId(1)].into(),
        loaded: [RegionId(1)].into(),
    };
    game.transition_regions_counted_deferred(
        &only,
        &mut crate::streaming::MemoryRecords::default(),
    )
    .unwrap();
    let current = game.current_regions();
    assert!(
        current.loaded.contains(&RegionId(2)),
        "the scope stays loaded"
    );
    assert!(!current.active.contains(&RegionId(2)), "but only loaded");
    game.mark_residency_settled();
    game.actors.get_mut(&OWNER).unwrap().location.position.x += 1;
    assert!(game.residency_holds(&RegionTransition::default()));
    assert!(!game.residency_may_grow());
}
