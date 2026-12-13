use std::collections::BTreeSet;

use tor_world::RegionId;

use super::{PlanMemo, CAPACITY};
use crate::region_streaming::{linked_catalog_for_tests, RegionCatalog};

/// 1 → 2 → 3 → 4, with 2 also leading to 5.
fn catalog() -> RegionCatalog {
    linked_catalog_for_tests(&[
        (1, &[2]),
        (2, &[1, 3, 5]),
        (3, &[2, 4]),
        (4, &[3]),
        (5, &[2]),
    ])
}

fn set(ids: &[u64]) -> BTreeSet<RegionId> {
    ids.iter().copied().map(RegionId).collect()
}

#[test]
fn every_input_gets_the_plan_a_fresh_walk_gives() {
    let catalog = catalog();
    let memo = PlanMemo::default();
    // Inputs that share roots differ only in hops or the active set, so a
    // memo that dropped either from its key would return a wrong plan.
    let inputs = [
        (set(&[1]), 1, set(&[])),
        (set(&[1]), 2, set(&[])),
        (set(&[1]), 3, set(&[])),
        (set(&[1]), 2, set(&[1, 2])),
        (set(&[1]), 2, set(&[4])),
        (set(&[1, 2]), 1, set(&[1, 2])),
        (set(&[3]), 1, set(&[])),
        (set(&[1, 2]), 1, set(&[1, 2, 3])),
    ];
    for round in 0..2 {
        for (roots, hops, active) in &inputs {
            let kept = memo.plan(&catalog, roots, *hops, active).expect("plan");
            let fresh = catalog.plan(roots, *hops, active).expect("fresh plan");
            assert_eq!(*kept, fresh, "round {round}: {roots:?} {hops} {active:?}");
        }
    }
    assert_eq!(
        memo.walked(),
        inputs.len() as u64,
        "the second round reuses every plan"
    );
}

#[test]
fn a_repeated_input_reuses_its_plan_and_work_counts() {
    let catalog = catalog();
    let memo = PlanMemo::default();
    let loaded = set(&[1, 2]);
    let first = memo.plan(&catalog, &loaded, 1, &loaded).expect("plan");
    let again = memo.plan(&catalog, &loaded, 1, &loaded).expect("plan");
    assert!(std::sync::Arc::ptr_eq(&first, &again));
    assert_eq!(memo.walked(), 1);
    assert_eq!(first.activate, set(&[3, 5]));
    assert!(first.expanded_regions > 0 && first.examined_links > 0);
}

#[test]
fn failures_are_not_kept() {
    let catalog = catalog();
    let memo = PlanMemo::default();
    let unknown = set(&[99]);
    assert!(memo.plan(&catalog, &unknown, 1, &set(&[])).is_err());
    assert!(memo.plan(&catalog, &unknown, 1, &set(&[])).is_err());
    assert_eq!((memo.walked(), memo.len()), (0, 0));
}

#[test]
fn the_memo_starts_over_at_capacity_and_stays_exact() {
    let catalog = catalog();
    let memo = PlanMemo::default();
    let roots = set(&[1]);
    // Distinct hop counts give distinct inputs past the graph's diameter.
    for hops in 0..CAPACITY {
        memo.plan(&catalog, &roots, hops, &set(&[])).expect("plan");
    }
    assert_eq!(memo.len(), CAPACITY);
    let next = memo
        .plan(&catalog, &roots, CAPACITY, &set(&[]))
        .expect("plan");
    assert_eq!(memo.len(), 1);
    assert_eq!(
        *next,
        catalog.plan(&roots, CAPACITY, &set(&[])).expect("fresh")
    );
    // A plan dropped when the memo started over is walked again, unchanged.
    let walked = memo.walked();
    let again = memo.plan(&catalog, &roots, 2, &set(&[])).expect("plan");
    assert_eq!(memo.walked(), walked + 1);
    assert_eq!(*again, catalog.plan(&roots, 2, &set(&[])).expect("fresh"));
}

#[test]
fn a_clone_starts_empty() {
    let catalog = catalog();
    let memo = PlanMemo::default();
    memo.plan(&catalog, &set(&[1]), 1, &set(&[])).expect("plan");
    let copy = memo.clone();
    assert_eq!((copy.len(), copy.walked()), (0, 0));
}
