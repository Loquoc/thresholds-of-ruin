use super::*;
use crate::mapping_chart::prepare_scope_mapping;
use crate::spatial_scope::mapping::tests::{
    box_cells, certify, chamber_world, frame, source_scope,
};
use tor_world::Direction;

pub(super) fn root() -> Shared<HistoricalChart> {
    let root = mapped_floor(chamber_world(1, [2, 2, 2]), 1, [1, 1, 1], 12);
    assert_eq!(root.chart().rows().len(), 16);
    root
}
fn mapped_floor(
    world: World,
    region: u64,
    last_cell: [i32; 3],
    acquired_at: u64,
) -> Shared<HistoricalChart> {
    let mut scope = source_scope(
        &world,
        &[(1, box_cells(region, [0, 0, 0], last_cell))],
        &[],
        &[],
    );
    scope.id = format!("saved-floor-{region}");
    certify(&world, &mut scope, &[frame(1, region, Direction::Up)], &[]);
    let prepared =
        prepare_scope_mapping(&world, &scope, crate::detection::CensusBudget::canonical());
    let chart = prepared
        .candidate
        .shared_chart()
        .expect("complete certified mapping")
        .clone();
    let mut registry = Registry::default();
    registry.register_archive_checked(scope.clone()).unwrap();
    Shared::new(
        HistoricalChart::checked_mapping(
            acquired_at,
            scope.id,
            Shared::new(AcquisitionAuthority {
                world: Shared::new(world),
                registry: Shared::new(registry),
            }),
            chart,
            prepared.source_rows,
            archive_budget(),
        )
        .unwrap(),
    )
}
fn owners(root: Shared<HistoricalChart>) -> BTreeMap<ActorId, Owner> {
    let mut owner = Owner::default();
    owner
        .record_attempt(
            Kind::Mapping,
            Attempt {
                attempted_at: 12,
                status: AttemptStatus::Positive,
            },
            Some(root),
        )
        .unwrap();
    BTreeMap::from([(ActorId(1), owner)])
}
#[test]
fn mapping_history_roundtrip_retains_exact_acquisition_and_empty_unavailable_do_not_erase() {
    let root = root();
    let mut owners = owners(root.clone());
    let owner = owners.get_mut(&ActorId(1)).unwrap();
    for (tick, status) in [
        (13, AttemptStatus::Empty),
        (
            14,
            AttemptStatus::Unavailable(UnavailableReason::Projection),
        ),
    ] {
        owner
            .record_attempt(
                Kind::Mapping,
                Attempt {
                    attempted_at: tick,
                    status,
                },
                None,
            )
            .unwrap();
        assert!(owner
            .get(Kind::Mapping)
            .latest()
            .unwrap()
            .shares_storage(&root));
    }
    owner
        .record_attempt(
            Kind::Food,
            Attempt {
                attempted_at: 14,
                status: AttemptStatus::Empty,
            },
            None,
        )
        .unwrap();
    owner
        .record_attempt(
            Kind::Magic,
            Attempt {
                attempted_at: 14,
                status: AttemptStatus::Unavailable(UnavailableReason::Budget),
            },
            None,
        )
        .unwrap();
    let bytes = serde_json::to_vec(&codec::LocalHistory::capture(&owners)).unwrap();
    let decoded: codec::LocalHistory = serde_json::from_slice(&bytes).unwrap();
    let decoded = decoded.restore().unwrap();
    assert_eq!(*decoded, owners);
    assert_eq!(
        decoded[&ActorId(1)]
            .get(Kind::Mapping)
            .latest()
            .unwrap()
            .acquired_tick(),
        12
    );
}
#[test]
fn mapping_history_rejects_changed_wall_proof_normal_missing_occurrence_and_kind() {
    let original = serde_json::to_value(codec::LocalHistory::capture(&owners(root()))).unwrap();
    let positive: codec::LocalHistory = serde_json::from_value(original.clone()).unwrap();
    assert!(positive.restore().is_ok());
    for mutation in 0..7 {
        let mut forged = original.clone();
        let point = &mut forged["history"]["roots"][0]["points"][0];
        match mutation {
            0 => point["mapping"]["room"] = serde_json::json!(999),
            1 => point["mapping"]["normal"] = serde_json::json!([0, 0, 1]),
            2 => point["mapping"]["toward"] = serde_json::json!("Up"),
            3 => point["mapping"] = serde_json::Value::Null,
            4 => {
                forged["history"]["roots"][0]["points"]
                    .as_array_mut()
                    .unwrap()
                    .pop();
            }
            5 => forged["history"]["roots"][0]["kind"] = serde_json::json!("food"),
            6 => {
                point["mapping"].as_object_mut().unwrap().remove("normal");
            }
            _ => unreachable!(),
        }
        let accepted = serde_json::from_value::<codec::LocalHistory>(forged)
            .ok()
            .and_then(|v| v.restore().ok());
        assert!(accepted.is_none(), "accepted mutation {mutation}");
    }
}
#[test]
fn mapping_history_uses_captured_world_not_later_geometry() {
    let root = root();
    let before = root.chart.clone();
    let mut later = root.authority.world.clone();
    later
        .set_gravity(tor_world::RegionId(1), [0, 0, -1])
        .unwrap();
    assert!(!later.shares_storage(&root.authority.world));
    assert!(later.historical_checkpoint_valid());
    root.validate_geometry(archive_budget()).unwrap();
    let restored = codec::LocalHistory::capture(&owners(root))
        .restore()
        .unwrap();
    assert_eq!(
        restored[&ActorId(1)]
            .get(Kind::Mapping)
            .latest()
            .unwrap()
            .chart(),
        before.as_ref()
    );
}

#[test]
fn mapping_completion_captures_foreign_wall_and_history_survives_unavailable_attempt() {
    let mut game = crate::mapping_chart::tests::foreign_game_fixture();
    let actor = ActorId(1);
    let completion = game
        .complete_mapping_chart_with_budget(actor, crate::detection::CensusBudget::canonical())
        .unwrap();
    assert!(completion.admitted_nonempty() && completion.history_changed);
    let saved = game
        .chart_history(actor)
        .unwrap()
        .get(Kind::Mapping)
        .latest()
        .unwrap()
        .clone();
    assert!(saved
        .chart()
        .rows()
        .iter()
        .any(|row| row.position == Some([2, 0, 0])
            && matches!(
                row.mark,
                chart::Mark::Mapping(chart::MappingMark::WallFace {
                    normal: Some([-1, 0, 0])
                })
            )));
    let mut budget = crate::detection::CensusBudget::canonical();
    budget.work = 0;
    let completion = game
        .complete_mapping_chart_with_budget(actor, budget)
        .unwrap();
    assert_eq!(
        completion.candidate.unavailable_reason(),
        Some(chart::Unavailable::Budget)
    );
    assert!(game
        .chart_history(actor)
        .unwrap()
        .get(Kind::Mapping)
        .latest()
        .unwrap()
        .shares_storage(&saved));
    assert_eq!(
        game.chart_history(actor)
            .unwrap()
            .get(Kind::Mapping)
            .attempt()
            .unwrap()
            .status,
        AttemptStatus::Unavailable(UnavailableReason::Budget)
    );
    let restored = crate::hallucination_clock::integration_tests::roundtrip(&game);
    assert_eq!(restored, game);
    assert_eq!(
        restored.mapping_chart(actor).unwrap().acquired_at,
        Some(saved.acquired_tick())
    );
}

#[test]
fn chart_catalog_witness_same_named_floors_are_independent_acquisitions() {
    use tor_world::{Extent, Region, RegionId};

    let floor = |region, width, tick| {
        let mut world = World::new(vec![], vec![]).unwrap();
        world
            .add_chamber(Region {
                id: RegionId(region),
                name: "Lower Halls".into(),
                bounds: Extent::new(width, 2, 2).unwrap(),
            })
            .unwrap();
        mapped_floor(world, region, [width - 1, 1, 1], tick)
    };
    let first = floor(1, 2, 12);
    let second = floor(2, 4, 24);
    assert_ne!(first.scope, second.scope);
    assert_ne!(first.chart().rows().len(), second.chart().rows().len());
    let mut histories = owners(first.clone());
    let roundtrip = |histories: &BTreeMap<ActorId, Owner>| {
        let bytes = serde_json::to_vec(&codec::LocalHistory::capture(histories)).unwrap();
        serde_json::from_slice::<codec::LocalHistory>(&bytes)
            .unwrap()
            .restore()
            .unwrap()
    };
    let mapping = |history: &BTreeMap<ActorId, Owner>| {
        history[&ActorId(1)]
            .get(Kind::Mapping)
            .latest()
            .unwrap()
            .clone()
    };

    let legacy_json = serde_json::to_value(codec::LocalHistory::capture(&histories)).unwrap();
    let slots = "/history/owners/0/0/slots";
    assert!(legacy_json
        .pointer(slots)
        .unwrap()
        .get("earlier_mappings")
        .is_none());
    assert_eq!(*mapping(&roundtrip(&histories)), *first);
    histories
        .get_mut(&ActorId(1))
        .unwrap()
        .record_attempt(
            Kind::Mapping,
            Attempt {
                attempted_at: 24,
                status: AttemptStatus::Positive,
            },
            Some(second.clone()),
        )
        .unwrap();
    let saved = serde_json::to_value(codec::LocalHistory::capture(&histories)).unwrap();
    let mut saved_ticks: Vec<_> = saved["history"]["roots"]
        .as_array()
        .unwrap()
        .iter()
        .map(|record| record["acquired_tick"].as_u64().unwrap())
        .collect();
    saved_ticks.sort_unstable();
    let reopened = roundtrip(&histories);
    assert_eq!(*mapping(&reopened), *second);
    // This is the legacy single-selection projection, not a floor catalogue.
    // Preserve its newest-map meaning when the catalogue retains both roots.
    assert_eq!(mapping(&reopened).acquired_tick(), 24);
    // First-red witness for #129: neither a UI cache nor another query can
    // recover the first map if its root never reaches this checkpoint.
    assert_eq!(saved_ticks, [12, 24], "both acquired floors must survive");
    let owner = ActorId(1);
    let catalogue: Vec<_> = reopened[&owner].saved_mappings().collect();
    assert_eq!(catalogue, [&*second, &*first]);

    let latest_index = saved.pointer(slots).unwrap()["mapping"]["latest"].clone();
    let old_index = saved.pointer(slots).unwrap()["earlier_mappings"][0].clone();
    for bad_indices in [
        serde_json::json!([999]),
        serde_json::json!([latest_index]),
        serde_json::json!([old_index.clone(), old_index.clone()]),
        serde_json::json!(vec![old_index.clone(); MAX_MAPPING_SCOPES]),
        serde_json::json!([]), // Reject an orphaned second root, not just bad IDs.
    ] {
        let mut forged = saved.clone();
        forged.pointer_mut(slots).unwrap()["earlier_mappings"] = bad_indices;
        let admitted = serde_json::from_value::<codec::LocalHistory>(forged)
            .ok()
            .and_then(|local| local.restore().ok());
        assert!(admitted.is_none());
    }

    let revisit = floor(1, 2, 30);
    let saved_owner = histories.get_mut(&owner).unwrap();
    positive(saved_owner, revisit.clone()).unwrap();
    assert_eq!(
        roundtrip(&histories)[&owner]
            .saved_mappings()
            .collect::<Vec<_>>(),
        [&*revisit, &*second],
    );
}
fn positive(owner: &mut Owner, root: Shared<HistoricalChart>) -> Result<bool, Error> {
    owner.record_attempt(
        Kind::Mapping,
        Attempt {
            attempted_at: root.acquired_tick(),
            status: AttemptStatus::Positive,
        },
        Some(root),
    )
}

#[test]
fn mapping_catalog_at_capacity_rejects_new_scope_without_evicting_and_allows_refresh() {
    let mut owner = Owner::default();
    let world = chamber_world(MAX_MAPPING_SCOPES as u64 + 1, [2, 2, 2]);
    let floor = |region, tick| mapped_floor(world.clone(), region, [1, 1, 1], tick);
    for region in 1..=MAX_MAPPING_SCOPES as u64 {
        assert_eq!(positive(&mut owner, floor(region, region)), Ok(true));
    }
    let full = owner.clone();
    let next = MAX_MAPPING_SCOPES as u64 + 1;
    assert_eq!(
        positive(&mut owner, floor(next, next)),
        Err(Error::Capacity)
    );
    assert_eq!(owner, full);
    assert_eq!(positive(&mut owner, floor(1, next)), Ok(true));
    assert_eq!(owner.saved_mappings().count(), MAX_MAPPING_SCOPES);
    assert_eq!(owner.saved_mappings().next().unwrap().acquired_tick(), next);
    assert!(owner.saved_mappings().all(|root| root.acquired_tick() != 1));
}

pub(crate) fn game_with_two_mapped_scopes() -> (crate::Game, ActorId) {
    use crate::abilities::Placement;
    use crate::spatial_scope::mapping::tests::at;
    use tor_world::{Extent, Region, RegionId};

    let mut world = World::new(vec![], vec![]).unwrap();
    let floors = [(1, 2), (2, 4)];
    for (region, width) in floors {
        world
            .add_chamber(Region {
                id: RegionId(region),
                name: "Lower Halls".into(),
                bounds: Extent::new(width, 2, 2).unwrap(),
            })
            .unwrap();
    }
    let scopes = floors.map(|(region, width)| {
        let mut scope = source_scope(
            &world,
            &[(1, box_cells(region, [0, 0, 0], [width - 1, 1, 1]))],
            &[],
            &[],
        );
        scope.id = format!("test-floor-{region}");
        certify(&world, &mut scope, &[frame(1, region, Direction::Up)], &[]);
        scope
    });
    let mut game = crate::Game::new(world, 42, crate::test_creatures::content());
    let owner = game
        .spawn_actor(at(1, 0, 0, 0), std::num::NonZeroU64::new(100).unwrap())
        .unwrap();
    for scope in scopes {
        game.register_spatial_scope(
            scope,
            &crate::spatial_scope::codec::archive_structural_budget().unwrap(),
        )
        .unwrap();
    }
    let budget = crate::detection::CensusBudget::canonical();
    assert!(game
        .complete_mapping_chart_with_budget(owner, budget)
        .unwrap()
        .admitted_nonempty());
    let destination = Placement {
        location: at(2, 0, 0, 0),
        orientation: game.actors[&owner].orientation,
    };
    assert!(game
        .relocate_exact_in_transaction(owner, destination, false)
        .unwrap());
    assert!(game
        .complete_mapping_chart_with_budget(owner, budget)
        .unwrap()
        .admitted_nonempty());

    (game, owner)
}

#[test]
fn live_mapping_twice_across_certified_scopes_preserves_both_checkpoint_roots() {
    let (game, owner) = game_with_two_mapped_scopes();
    let restored = crate::hallucination_clock::integration_tests::roundtrip(&game);
    assert_eq!(restored, game);
    let history = restored
        .chart_history(owner)
        .unwrap()
        .saved_mappings()
        .collect::<Vec<_>>();
    assert_eq!(history.len(), 2);
    assert_eq!(history[0].scope, "test-floor-2");
    assert_eq!(history[1].scope, "test-floor-1");
    assert_ne!(
        history[0].chart().rows().len(),
        history[1].chart().rows().len()
    );
    assert_eq!(restored.historical_chart_authorities().count(), 2);
}

#[test]
fn recovered_saved_mapping_selection_is_owner_scoped_and_read_only() {
    use crate::spatial_scope::mapping::tests::at;

    let (mut game, owner) = game_with_two_mapped_scopes();
    let another = game
        .spawn_actor(at(1, 0, 0, 0), std::num::NonZeroU64::new(100).unwrap())
        .unwrap();
    let restored = crate::hallucination_clock::integration_tests::roundtrip(&game);
    let mut roots = restored.chart_history(owner).unwrap().saved_mappings();
    let latest = roots.next().unwrap();
    let earlier = roots.next().unwrap();
    assert!(roots.next().is_none());
    let latest_key = latest.saved_mapping_key().unwrap();
    let earlier_key = earlier.saved_mapping_key().unwrap();
    assert_ne!(latest_key, earlier_key);
    let latest_display = restored.mapping_chart_for_display(owner).unwrap().unwrap();
    assert_eq!(
        restored
            .saved_mapping_chart_for_display(owner, &latest_key)
            .unwrap()
            .unwrap(),
        latest_display,
    );
    let earlier_display = restored
        .saved_mapping_chart_for_display(owner, &earlier_key)
        .unwrap()
        .unwrap();
    assert_ne!(earlier_display.rows().len(), latest_display.rows().len());
    assert_eq!(earlier_display.rows().len(), earlier.chart().rows().len());
    assert!(restored
        .saved_mapping_chart_for_display(another, &earlier_key)
        .unwrap()
        .is_none());
    let stale = SavedMappingKey {
        tick: earlier_key.tick + 1,
        ..earlier_key
    };
    assert!(restored
        .saved_mapping_chart_for_display(owner, &stale)
        .unwrap()
        .is_none());
    assert_eq!(restored, game);
}
