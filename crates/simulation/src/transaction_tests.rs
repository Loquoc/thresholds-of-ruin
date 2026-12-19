use super::*;
use crate::read_set::Recording;
use std::num::NonZeroU64;
use tor_world::{Location, Position, RegionId};

fn at(region: u64, x: i32) -> Location {
    Location {
        region: RegionId(region),
        position: Position { x, y: 1, z: 0 },
    }
}

/// Rules with nutrition enabled, so creatures can need food.
fn nutrition_content() -> std::sync::Arc<crate::creatures::Content> {
    let mut document = crate::test_creatures::ruleset().document().clone();
    document.nutrition = crate::nutrition::NutritionPolicy::Enabled {
        initial: 5,
        maximum: 10,
        hungry_below: 4,
        weak_below: 2,
        starve_at: -3,
        unit_ticks: 1000,
        hungry_recovery: crate::health_recovery::RecoveryNutrition::Normal,
        weak_recovery: crate::health_recovery::RecoveryNutrition::Normal,
        empty_recovery: crate::health_recovery::RecoveryNutrition::Normal,
        regeneration_cost: crate::nutrition::RegenerationCost {
            denominator: 1,
            health: 0,
            stamina: 0,
            focus: 0,
            mana: 0,
        },
    };
    let species = crate::test_creatures::species();
    crate::creatures::Content::new(
        crate::rules::Ruleset::validate(document).unwrap(),
        crate::creatures::ScenarioCatalog {
            species: std::collections::BTreeMap::from([(species.id.clone(), species)]),
            templates: Default::default(),
        },
    )
    .unwrap()
}

/// A five-region corridor with neutral actors at `(region, x)`.
fn corridor(places: &[(u64, i32)]) -> (Game, Vec<ActorId>) {
    let content = nutrition_content();
    let mut game = Game::region_corridor(42, 5, content.clone());
    let mut actors = Vec::new();
    for &(region, x) in places {
        let actor = game
            .spawn_actor(at(region, x), NonZeroU64::new(100).unwrap())
            .unwrap();
        let build = crate::creatures::CreatureBuild::new(
            content.clone(),
            crate::test_creatures::species().id,
            crate::progression::HdLedger::new(vec![crate::progression::HitDie::new(
                crate::progression::HdSource::Racial,
                42,
            )])
            .unwrap(),
            crate::attributes::ManaBinding::Intellect,
            [
                crate::attributes::Skill::Deception,
                crate::attributes::Skill::Persuasion,
            ],
        )
        .unwrap();
        game.configure_creature(
            actor,
            crate::CreatureIdentity {
                corpse_identity: "item.corpse.test.figure".parse().unwrap(),
                name: "figure".into(),
                faction: "neutral".into(),
            },
            build,
        )
        .unwrap();
        actors.push(actor);
    }
    (game, actors)
}

fn charm() -> crate::ItemSpec {
    let mut spec = crate::ItemSpec::ordinary("item.test.charm".parse().unwrap(), "charm".into());
    spec.suspends_baseline_hunger = true;
    spec
}

#[test]
fn touched_actors_are_measured_from_the_last_commit() {
    let (mut game, actors) = corridor(&[(1, 2), (3, 4), (5, 6)]);
    assert_eq!(game.touched_actors(), None, "nothing to measure from");
    game.commit_settled();
    assert_eq!(game.touched_actors(), Some(BTreeSet::new()));

    game.actors.get_mut(&actors[1]).unwrap().ready_at += 1;
    assert_eq!(game.touched_actors(), Some(BTreeSet::from([actors[1]])));

    // A carried item touches its carriers before and after.
    let item = game
        .place_item_stack(9_000, at(1, 2), Some(actors[0]), 1, charm())
        .unwrap();
    assert_eq!(
        game.touched_actors(),
        Some(BTreeSet::from([actors[0], actors[1]]))
    );
    game.commit_settled();
    game.items
        .edit(item, |item| {
            item.location = ItemLocation::Carried(actors[2])
        })
        .unwrap();
    assert_eq!(
        game.touched_actors(),
        Some(BTreeSet::from([actors[0], actors[2]]))
    );
    // Changes compose: an item created and handed on since the commit
    // touches only where it ended up.
    let passed = game
        .place_item_stack(9_001, at(1, 2), Some(actors[0]), 1, charm())
        .unwrap();
    game.commit_settled();
    let created = game
        .place_item_stack(9_002, at(1, 2), Some(actors[0]), 1, charm())
        .unwrap();
    game.items
        .edit(created, |item| {
            item.location = ItemLocation::Carried(actors[1])
        })
        .unwrap();
    assert_eq!(game.touched_actors(), Some(BTreeSet::from([actors[1]])));
    assert!(game.items.get(&passed).is_some());

    // A copy measures from the same commit; a new commit starts afresh.
    let copy = game.clone();
    assert_eq!(copy.touched_actors(), game.touched_actors());
    game.commit_settled();
    assert_eq!(game.touched_actors(), Some(BTreeSet::new()));

    // Ground items touch no actor.
    let ground = game
        .place_item(at(3, 2), "item.test.token".parse().unwrap(), "token".into())
        .unwrap();
    assert!(game.items.get(&ground).is_some());
    assert_eq!(game.touched_actors(), Some(BTreeSet::new()));
}

#[test]
fn initial_inventory_settles_hunger_even_without_floor_population() {
    let (mut game, actors) = corridor(&[(1, 2)]);
    let actor = actors[0];
    game.configure_nutrition(actor, crate::nutrition::NutritionRequirement::Required)
        .unwrap();
    game.place_item_stack(9_000, at(1, 2), Some(actor), 1, charm())
        .unwrap();
    assert_eq!(game.unsettled_carried_hunger(), [(actor, true)]);
    let tick = game.tick();
    game.activate_initial_floor().unwrap();
    assert_eq!(game.tick(), tick);
    assert!(game.actors.hunger_suspended(&actor));
    game.commit_settled();
}

#[test]
fn carried_hunger_is_reconciled_for_touched_actors_only() {
    let (mut game, actors) = corridor(&[(1, 2), (3, 4), (5, 6)]);
    for actor in &actors {
        game.configure_nutrition(*actor, crate::nutrition::NutritionRequirement::Required)
            .unwrap();
    }
    game.commit_settled();

    game.place_item_stack(9_000, at(3, 4), Some(actors[1]), 1, charm())
        .unwrap();
    assert_eq!(game.unsettled_carried_hunger(), [(actors[1], true)]);
    let recording = Recording::start();
    game.reconcile_carried_hunger().unwrap();
    let reads = recording.finish().resolve(&[&game]);
    assert!(game.actors.hunger_suspended(&actors[1]));
    assert_eq!(game.unsettled_carried_hunger(), []);
    assert!(!reads.scanned(), "{reads:?}");
    assert_eq!(reads.regions, BTreeSet::from([RegionId(3)]), "{reads:?}");
    game.commit_settled();
}

#[test]
fn without_a_commit_the_hunger_pass_reads_every_loaded_region() {
    let (mut game, actors) = corridor(&[(1, 2), (3, 4)]);
    game.configure_nutrition(actors[1], crate::nutrition::NutritionRequirement::Required)
        .unwrap();
    game.place_item_stack(9_000, at(3, 4), Some(actors[1]), 1, charm())
        .unwrap();
    let recording = Recording::start();
    game.reconcile_carried_hunger().unwrap();
    let reads = recording.finish();
    assert!(game.actors.hunger_suspended(&actors[1]));
    let loaded: BTreeSet<_> = game.loaded_regions().collect();
    assert!(!reads.scanned(), "{reads:?}");
    assert_eq!(reads.regions, loaded, "every loaded region: {reads:?}");
}

#[test]
#[cfg(debug_assertions)]
#[should_panic(expected = "a transaction committed with unsettled carried hunger")]
fn committing_unsettled_hunger_is_refused() {
    let (mut game, actors) = corridor(&[(3, 4)]);
    game.configure_nutrition(actors[0], crate::nutrition::NutritionRequirement::Required)
        .unwrap();
    game.place_item_stack(9_000, at(3, 4), Some(actors[0]), 1, charm())
        .unwrap();
    game.commit_settled();
}
