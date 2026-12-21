//! Witnessed ordered availability: reuse only under a complete unchanged witness.
use super::PreparationAvailability;
use crate::{ActorId, Game};
use tor_world::{Location, Position, RegionId};

const OWNER: ActorId = ActorId(1);
const TARGET: ActorId = ActorId(2);

type Change = Box<dyn Fn(&mut Game)>;

fn game() -> Game {
    super::strike_tests::sequence_game_custom(&[0, 10, 20], |_| {}, |_, _| {}).0
}

/// One ordered-resolution check: its result, whether it reused a stored
/// result, and the independent canonical answer for the same state.
fn check(game: &Game) -> (bool, bool, bool) {
    let before = crate::diagnostics::work_counts().preparation_validation_reuses;
    let preparation = game.preparation(OWNER).expect("pending work");
    let witnessed = game.witnessed_preparation_availability(OWNER, preparation)
        == PreparationAvailability::Available;
    let reused = crate::diagnostics::work_counts().preparation_validation_reuses > before;
    let canonical = game.preparation_still_available(preparation, None);
    (witnessed, reused, canonical)
}

fn cell(x: i32, y: i32) -> Location {
    Location {
        region: RegionId(1),
        position: Position { x, y, z: 0 },
    }
}

fn walkable_away_from(game: &Game, from: Location) -> Location {
    (0..12)
        .flat_map(|x| (0..12).map(move |y| cell(x, y)))
        .filter(|at| game.world.walkable(*at))
        .find(|at| {
            (at.position.x - from.position.x).abs() + (at.position.y - from.position.y).abs() > 3
        })
        .expect("a distant walkable cell")
}

fn wall(game: &Game) -> Location {
    (0..12)
        .flat_map(|x| (0..12).map(move |y| cell(x, y)))
        .find(|at| game.world.is_wall(*at))
        .expect("a wall cell")
}

#[test]
fn ordinary_melee_work_reuses_an_unchanged_witness() {
    let game = game();
    assert_eq!(
        check(&game),
        (true, false, true),
        "first check is canonical"
    );
    assert_eq!(check(&game), (true, true, true), "unchanged inputs reuse");
}

#[test]
fn each_witness_component_alone_forces_a_canonical_check() {
    let warmed = game();
    check(&warmed);
    let far = walkable_away_from(&warmed, warmed.actors[&OWNER].location);
    let wall = wall(&warmed);
    let changes: Vec<(&str, Change)> = vec![
        (
            "owner publication",
            Box::new(|game| drop(game.actors.get_mut(&OWNER))),
        ),
        (
            "target publication",
            Box::new(|game| drop(game.actors.get_mut(&TARGET))),
        ),
        (
            "owner value restored (ABA)",
            Box::new(|game| {
                let ready = game.actors[&OWNER].ready_at;
                game.actors.get_mut(&OWNER).unwrap().ready_at = ready + 1;
                game.actors.get_mut(&OWNER).unwrap().ready_at = ready;
            }),
        ),
        (
            "awareness written through an ordinary publication",
            Box::new(|game| {
                let location = game.actors[&OWNER].location;
                game.actors.get_mut(&OWNER).unwrap().awareness.alert =
                    Some(crate::awareness::LocationAlert {
                        location,
                        expires: 1,
                    });
            }),
        ),
        ("owner creature", Box::new(|game| injure(game, OWNER))),
        ("target creature", Box::new(|game| injure(game, TARGET))),
        (
            "World allocation",
            Box::new(move |game| game.world.set_wall(wall, true).unwrap()),
        ),
        (
            "visibility epoch",
            Box::new(move |game| {
                game.spawn_actor(far, std::num::NonZeroU64::new(100).unwrap())
                    .unwrap();
            }),
        ),
        (
            "selected combat actor",
            Box::new(|game| game.combat.selected = Some(TARGET)),
        ),
        (
            "rules content allocation",
            Box::new(|game| game.content = std::sync::Arc::new((*game.content).clone())),
        ),
        (
            "region freeze",
            Box::new(|game| {
                game.freeze_region_for_body_return_test(RegionId(1))
                    .unwrap()
            }),
        ),
        (
            "target leaves reach",
            Box::new(move |game| game.actors.get_mut(&TARGET).unwrap().location = far),
        ),
    ];
    for (name, change) in changes {
        let mut game = warmed.clone();
        assert!(
            check(&game).1,
            "{name}: the clone inherits the warmed entry"
        );
        change(&mut game);
        let (witnessed, reused, canonical) = check(&game);
        assert!(!reused, "{name}: changed witness must not reuse");
        assert_eq!(witnessed, canonical, "{name}");
        // Unavailable work is interrupted, so only available results are kept.
        assert_eq!(
            check(&game),
            (canonical, canonical, canonical),
            "{name}: re-recorded"
        );
    }
}

/// Publish one point of health loss, which schedules health recovery.
fn injure(game: &mut Game, id: ActorId) {
    let mut injury = game.actor_outcome(id).unwrap();
    injury
        .state
        .combat
        .as_mut()
        .unwrap()
        .with_recovery_context(None, |creature| {
            creature.damage(1);
            Ok::<(), crate::GameError>(())
        })
        .unwrap();
    game.apply_outcome(injury).unwrap();
}

/// An awareness-only publication, as listeners make on most commands.
fn alert(game: &mut Game, id: ActorId) {
    let location = game.actors[&id].location;
    let expires = game.tick + 1_000;
    game.actors.awareness_mut(&id).unwrap().alert =
        Some(crate::awareness::LocationAlert { location, expires });
}

#[test]
fn awareness_only_publications_and_later_stable_clocks_reuse() {
    let warmed = game();
    check(&warmed);
    let changes: Vec<(&str, Change)> = vec![
        ("later clock", Box::new(|game| game.tick += 1_000)),
        ("owner awareness", Box::new(|game| alert(game, OWNER))),
        ("target awareness", Box::new(|game| alert(game, TARGET))),
        (
            "both awareness records and a later clock",
            Box::new(|game| {
                alert(game, OWNER);
                alert(game, TARGET);
                game.tick += 1_000;
            }),
        ),
    ];
    for (name, change) in changes {
        let mut game = warmed.clone();
        assert!(!game.creature(OWNER).unwrap().needs_active_time());
        change(&mut game);
        let stamps =
            |game: &Game| [OWNER, TARGET].map(|id| game.actors.mutation_stamp(&id).unwrap());
        assert!(
            stamps(&game) != stamps(&warmed) || game.tick != warmed.tick,
            "{name}: a publication or clock changed"
        );
        assert_eq!(check(&game), (true, true, true), "{name}");
    }
}

#[test]
fn a_later_clock_reuses_only_before_the_next_creature_change() {
    let mut warmed = game();
    injure(&mut warmed, OWNER);
    let owner = &warmed.actors[&OWNER];
    let creature = owner.combat.as_ref().unwrap().creature();
    assert!(creature.needs_active_time());
    let change = owner.active_since + creature.next_change_in().expect("scheduled recovery");
    assert!(change > warmed.tick + 1);
    assert_eq!(check(&warmed), (true, false, true));
    let mut before = warmed.clone();
    before.tick = change - 1;
    assert_eq!(
        check(&before),
        (true, true, true),
        "within the stable interval"
    );
    let mut at = warmed.clone();
    at.tick = change;
    let (witnessed, reused, canonical) = check(&at);
    assert!(!reused, "the next change ends the interval");
    assert!(witnessed && canonical);
    // A relaxed match renews its entry at the current clock and stamps.
    alert(&mut before, OWNER);
    assert_eq!(check(&before), (true, true, true));
    before.tick = change;
    assert!(
        !check(&before).1,
        "the renewed entry keeps the same interval"
    );
}

/// An awareness record for `observer` with a detected contact on `subject`,
/// an alert at the subject and pending aggravation: everything awareness can
/// hold, unlike the default.
fn rich_awareness(game: &Game, observer: ActorId, subject: ActorId) -> crate::awareness::Awareness {
    let at = |id: ActorId| serde_json::to_value(game.actors[&id].location).unwrap();
    serde_json::from_value(serde_json::json!({
        "contacts": [{
            "subject": subject,
            "observer_at": at(observer),
            "source_at": at(subject),
            "detected": true,
            "lair_adjacent": true,
        }],
        "alert": {"location": at(subject), "expires": game.tick + 1_000},
        "period": 7,
        "elapsed": 3,
        "pending": 2,
    }))
    .unwrap()
}

/// Reuse across awareness-only publications is sound only while the
/// eligible check never reads awareness. Empty or rich awareness on either
/// party must leave every canonical answer unchanged.
#[test]
fn the_eligible_check_never_reads_awareness() {
    let available = game();
    let mut out_of_reach = available.clone();
    let far = walkable_away_from(&out_of_reach, out_of_reach.actors[&OWNER].location);
    out_of_reach.actors.get_mut(&TARGET).unwrap().location = far;
    let mut projected = available.clone();
    injure(&mut projected, OWNER);
    injure(&mut projected, TARGET);
    projected.tick += 1;
    let mut unfunded = available.clone();
    unfunded.actors.get_mut(&OWNER).unwrap().combat = None;
    let states = [
        ("available", available),
        ("out of reach", out_of_reach),
        ("projected creatures", projected),
        ("owner without a creature", unfunded),
    ];
    let mut answers = std::collections::BTreeSet::new();
    for (name, state) in states {
        let canonical = |game: &Game| {
            let preparation = game.preparation(OWNER).expect("pending work");
            game.preparation_availability(preparation, None)
        };
        let expected = canonical(&state);
        answers.insert(format!("{expected:?}"));
        for party in [OWNER, TARGET] {
            let other = if party == OWNER { TARGET } else { OWNER };
            for rich in [false, true] {
                let mut game = state.clone();
                let awareness = if rich {
                    rich_awareness(&game, party, other)
                } else {
                    Default::default()
                };
                *game.actors.awareness_mut(&party).unwrap() = awareness;
                assert_eq!(canonical(&game), expected, "{name}: {party:?} rich {rich}");
            }
        }
    }
    assert_eq!(
        answers.len(),
        3,
        "available, out of reach and unavailable: {answers:?}"
    );
}

/// The span is taken beside the projection it describes.
#[test]
fn the_projection_span_follows_the_creature_and_its_engagement() {
    let mut game = game();
    // Late enough that an engagement deadline can fall before the change.
    game.tick += game
        .creature(OWNER)
        .unwrap()
        .derived()
        .behavior
        .memory_ticks;
    for id in [OWNER, TARGET] {
        game.settle_actor_time(id).unwrap();
    }
    assert_eq!(
        game.creature_projection_span(TARGET),
        crate::actor_creatures::ProjectionSpan::Always,
        "an uninjured creature needs no active time"
    );
    injure(&mut game, OWNER);
    let owner = &game.actors[&OWNER];
    let since = owner.active_since;
    let change = since
        + owner
            .combat
            .as_ref()
            .unwrap()
            .creature()
            .next_change_in()
            .unwrap();
    assert_eq!(
        game.creature_projection_span(OWNER),
        crate::actor_creatures::ProjectionSpan::Within { since, end: change }
    );
    let deadline = change - 1;
    let memory = owner
        .combat
        .as_ref()
        .unwrap()
        .creature()
        .derived()
        .behavior
        .memory_ticks;
    let location = owner.location;
    game.actors.get_mut(&OWNER).unwrap().behavior.engagement = Some(crate::behavior::Engagement {
        reference: crate::perception::ActorReferenceKind::Creature,
        target: TARGET,
        location,
        last_seen: deadline - memory,
    });
    assert_eq!(game.actors[&OWNER].engagement_deadline(), Some(deadline));
    assert_eq!(
        game.creature_projection_span(OWNER),
        crate::actor_creatures::ProjectionSpan::Within {
            since,
            end: deadline
        }
    );
    game.tick = deadline;
    assert_eq!(
        game.creature_projection_span(OWNER),
        crate::actor_creatures::ProjectionSpan::AtClock,
        "a clock past the span proves only itself"
    );
}

/// An entry checked after an unsettled change point proves only that clock:
/// the same record at an earlier clock still projects the old creature.
#[test]
fn an_entry_checked_past_the_change_proves_no_earlier_clock() {
    let mut warmed = game();
    injure(&mut warmed, OWNER);
    let owner = &warmed.actors[&OWNER];
    let change = owner.active_since
        + owner
            .combat
            .as_ref()
            .unwrap()
            .creature()
            .next_change_in()
            .unwrap();
    let mut earlier = warmed.clone();
    earlier.tick = change - 1;
    warmed.tick = change;
    assert_eq!(check(&warmed), (true, false, true));
    // A copy of that table, as a shared table would offer a rewound branch.
    earlier.preparation_validity = warmed.preparation_validity.clone();
    let (witnessed, reused, canonical) = check(&earlier);
    assert!(!reused, "the recorded clock lies outside the settled span");
    assert!(witnessed && canonical);
}

/// The settled span starts at the record's settlement.
#[test]
fn a_clock_before_the_settlement_proves_nothing() {
    let mut warmed = game();
    warmed.tick += 100;
    for id in [OWNER, TARGET] {
        warmed.settle_actor_time(id).unwrap();
    }
    injure(&mut warmed, OWNER);
    let since = warmed.actors[&OWNER].active_since;
    assert!(since > 0);
    let mut earlier = warmed.clone();
    earlier.tick = since - 1;
    warmed.tick = since;
    assert_eq!(check(&warmed), (true, false, true));
    earlier.preparation_validity = warmed.preparation_validity.clone();
    let (witnessed, reused, _) = check(&earlier);
    assert!(!reused, "before the settlement");
    assert!(witnessed);
}

#[test]
fn an_engagement_expiry_also_ends_the_interval() {
    let mut warmed = game();
    // Late enough that an engagement can expire before the next change.
    warmed.tick += warmed
        .creature(OWNER)
        .unwrap()
        .derived()
        .behavior
        .memory_ticks;
    for id in [OWNER, TARGET] {
        warmed.settle_actor_time(id).unwrap();
    }
    injure(&mut warmed, OWNER);
    let owner = &warmed.actors[&OWNER];
    let creature = owner.combat.as_ref().unwrap().creature();
    let change = owner.active_since + creature.next_change_in().unwrap();
    let memory = creature.derived().behavior.memory_ticks;
    let expiry = warmed.tick + (change - warmed.tick) / 2;
    assert!(
        warmed.tick + 1 < expiry && expiry + 1 < change,
        "the expiry falls first"
    );
    let last_seen = expiry.checked_sub(memory).expect("an expiry this soon");
    let location = owner.location;
    warmed.actors.get_mut(&OWNER).unwrap().behavior.engagement =
        Some(crate::behavior::Engagement {
            reference: crate::perception::ActorReferenceKind::Creature,
            target: TARGET,
            location,
            last_seen,
        });
    assert_eq!(check(&warmed), (true, false, true));
    let mut before = warmed.clone();
    before.tick = expiry - 1;
    assert_eq!(check(&before), (true, true, true), "before the expiry");
    let mut after = warmed.clone();
    after.tick = expiry;
    assert!(!check(&after).1, "the expiry splits the projection");
}

#[test]
fn contextual_recovery_matches_only_exact_stamps_and_clocks() {
    use crate::rules::{Modifier, ModifierOp, Scope, Stat};
    let (warmed, _) = super::strike_tests::sequence_game_custom(
        &[0, 10, 20],
        |_| {},
        |_, species| {
            species.modifiers.push(Modifier {
                cancellable: false,
                scope: Scope::WhileNoSensedHostile,
                op: ModifierOp::Add {
                    stat: Stat::HealthRecoveryPeriodPercent,
                    value: -25,
                },
            });
        },
    );
    assert_eq!(check(&warmed), (true, false, true));
    assert_eq!(check(&warmed), (true, true, true));
    let changes: Vec<(&str, Change)> = vec![
        ("later clock", Box::new(|game| game.tick += 1)),
        ("owner awareness", Box::new(|game| alert(game, OWNER))),
        ("target awareness", Box::new(|game| alert(game, TARGET))),
    ];
    for (name, change) in changes {
        let mut game = warmed.clone();
        change(&mut game);
        let (witnessed, reused, canonical) = check(&game);
        assert!(!reused, "{name}: contextual work is exact");
        assert_eq!(witnessed, canonical, "{name}");
    }
}

#[test]
fn only_awareness_edits_keep_the_substance_stamp() {
    let mut game = game();
    let key = |game: &Game| game.actors.substance_stamp(&OWNER).unwrap();
    let stamp = |game: &Game| game.actors.mutation_stamp(&OWNER).unwrap();
    let published = stamp(&game);
    assert_eq!(key(&game), published, "a fresh publication names itself");
    alert(&mut game, OWNER);
    alert(&mut game, OWNER);
    assert_ne!(stamp(&game), published);
    assert_eq!(key(&game), published, "awareness edits keep the key");
    let aware = game.clone();
    drop(game.actors.get_mut(&OWNER));
    assert_eq!(key(&game), stamp(&game), "any other publication renews it");
    assert_ne!(key(&game), published);
    // A reinserted copy carries the stale key; insertion must renew it.
    let mut stale = aware.clone();
    let copy = stale.actors[&OWNER].clone();
    assert_eq!(*copy.substance, Some(published));
    stale.actors.insert(OWNER, copy);
    assert_eq!(key(&stale), stamp(&stale));
    assert_ne!(key(&stale), published);
}

#[test]
fn preparation_reach_failure_retains_the_admitted_aim_without_reusing_success() {
    let mut game = game();
    assert_eq!(check(&game), (true, false, true));
    assert_eq!(check(&game), (true, true, true));
    let far = walkable_away_from(&game, game.actors[&OWNER].location);
    game.actors.get_mut(&TARGET).unwrap().location = far;
    let preparation = game.preparation(OWNER).unwrap();
    let aim = preparation.plan.as_ability().unwrap().invocation.aim;
    let before = crate::diagnostics::work_counts().preparation_validation_reuses;
    for _ in 0..2 {
        assert_eq!(
            game.witnessed_preparation_availability(OWNER, preparation),
            PreparationAvailability::TargetUnavailable {
                aim,
                requirement: super::TargetRequirement::MeleeReach,
            },
        );
    }
    assert_eq!(
        crate::diagnostics::work_counts().preparation_validation_reuses,
        before
    );
}

#[test]
fn unrelated_hostility_does_not_enter_a_noncontextual_witness() {
    let mut game = game();
    check(&game);
    game.combat
        .hostility
        .entry("neutral".into())
        .or_default()
        .insert("other".into());
    assert_eq!(check(&game), (true, true, true));
}

#[test]
fn clones_rewinds_and_discarded_candidates_keep_their_own_results() {
    let mut game = game();
    check(&game);
    let snapshot = game.clone();
    let far = walkable_away_from(&game, game.actors[&OWNER].location);

    let mut candidate = game.clone();
    candidate.actors.get_mut(&TARGET).unwrap().location = far;
    assert_eq!(check(&candidate), (false, false, false));
    assert_eq!(check(&candidate), (false, false, false), "never recorded");
    drop(candidate);
    assert_eq!(check(&game), (true, true, true), "discarded candidate");

    game.actors.get_mut(&TARGET).unwrap().location = far;
    assert_eq!(check(&game), (false, false, false));
    game = snapshot.clone();
    assert_eq!(
        check(&game),
        (true, true, true),
        "rewind restores its own entry"
    );
    assert_eq!(check(&snapshot), (true, true, true));
}

#[test]
fn ineligible_work_always_runs_the_canonical_check() {
    let (game, _) = super::strike_tests::sequence_game_custom(
        &[0, 10],
        |ability| ability.reach = crate::rules::Reach::Sight { range: 8 },
        |_, _| {},
    );
    for _ in 0..2 {
        let (witnessed, reused, canonical) = check(&game);
        assert!(!reused, "sight reach keeps its canonical path");
        assert_eq!(witnessed, canonical);
    }
}

#[test]
fn ordered_resolution_interrupts_at_the_canonical_boundary() {
    let mut witnessed = game();
    let mut canonical = witnessed.clone();
    let far = walkable_away_from(&witnessed, witnessed.actors[&OWNER].location);
    let start = witnessed.tick;
    let mut reuses = 0;
    for step in 0..40 {
        for game in [&mut witnessed, &mut canonical] {
            game.tick = start + step;
            if step == 13 {
                // Between strike boundaries: the next boundary must interrupt.
                game.actors.get_mut(&TARGET).unwrap().location = far;
            }
        }
        // Several ordered passes share one tick, as later actions do.
        for pass in 0..2 {
            canonical.preparation_validity = Default::default();
            let before = crate::diagnostics::work_counts().preparation_validation_reuses;
            witnessed.resolve_preparations().unwrap();
            reuses += crate::diagnostics::work_counts().preparation_validation_reuses - before;
            canonical.resolve_preparations().unwrap();
            assert_eq!(witnessed, canonical, "step {step} pass {pass}");
            assert_eq!(
                witnessed.event_log, canonical.event_log,
                "step {step} pass {pass}"
            );
        }
    }
    assert!(reuses > 0, "the witnessed run reused unchanged boundaries");
    assert!(
        witnessed.preparation(OWNER).is_none(),
        "the moved target interrupts the work"
    );
}

/// Owner visits and skipped owners in the next ordered pass. A copy without
/// the pass record visits every owner; both must end in the same game.
fn pass(game: &mut Game) -> (usize, usize) {
    let mut canonical = game.clone();
    canonical.lifecycle.preparation_passes = Default::default();
    let before = crate::diagnostics::work_counts();
    game.resolve_preparations().unwrap();
    let after = crate::diagnostics::work_counts();
    canonical.resolve_preparations().unwrap();
    assert_eq!(*game, canonical);
    assert_eq!(game.event_log, canonical.event_log);
    (
        after.preparation_owner_visits - before.preparation_owner_visits,
        after.preparation_owners_unaffected - before.preparation_owners_unaffected,
    )
}

/// `game` after a first pass at its tick, with current footprints for both
/// parties, so the next pass may skip owners that pass left unchanged.
fn waiting(mut game: Game) -> Game {
    assert_eq!(pass(&mut game).1, 0, "the first pass has no record");
    game.note_observer_footprints([OWNER, TARGET]).unwrap();
    game
}

#[test]
fn later_passes_at_one_tick_skip_an_unchanged_owner() {
    let mut game = waiting(game());
    assert_eq!(pass(&mut game), (0, 1));
    assert_eq!(
        pass(&mut game),
        (0, 1),
        "a skipped visit is itself unchanged"
    );
}

/// Time alone doesn't make an unchanged owner's visit needed until its work
/// comes due: the proof carries its bound from one tick to the next.
#[test]
fn a_later_tick_keeps_the_skip_until_the_work_is_due() {
    let warmed = waiting(game());
    let work = warmed.preparation(OWNER).unwrap();
    assert!(work.active);
    let due = work.started + work.remaining;
    assert!(
        due > warmed.tick + 1,
        "the fixture leaves ticks before the due one"
    );
    for tick in [warmed.tick + 1, due - 1] {
        let mut game = warmed.clone();
        game.tick = tick;
        assert_eq!(pass(&mut game), (0, 1), "tick {tick} is before {due}");
    }
    let mut game = warmed.clone();
    game.tick = due;
    assert_eq!(pass(&mut game).1, 0, "the due work is visited");
}

/// A creature projection that may change before the work comes due bounds
/// the proof at the change: from then the eligible check may read another
/// creature.
#[test]
fn a_projection_change_before_due_bounds_the_skip() {
    let mut game = super::strike_tests::sequence_game_custom(
        &[0, 10, 20],
        |ability| {
            ability.timing = crate::rules::Timing {
                source: crate::rules::TimingSource::Fixed {
                    prepare: 1_000,
                    recover: 20,
                },
                scaled_by: None,
            }
        },
        |_, _| {},
    )
    .0;
    injure(&mut game, OWNER);
    let crate::actor_creatures::ProjectionSpan::Within { end, .. } =
        game.creature_projection_span(OWNER)
    else {
        panic!("an injured owner needs active time");
    };
    let work = game.preparation(OWNER).unwrap();
    assert!(
        end < work.started + work.remaining,
        "the change comes first"
    );
    let warmed = waiting(game);
    let mut before = warmed.clone();
    before.tick = end - 1;
    assert_eq!(
        pass(&mut before),
        (0, 1),
        "the creature is unchanged before {end}"
    );
    let mut at = warmed.clone();
    at.tick = end;
    assert_eq!(pass(&mut at).1, 0, "the projection may change at {end}");
}

#[test]
fn each_read_change_alone_makes_the_next_pass_visit() {
    let warmed = waiting(game());
    let far = walkable_away_from(&warmed, warmed.actors[&OWNER].location);
    let wall = wall(&warmed);
    let changes: Vec<(&str, Change)> = vec![
        (
            "owner publication",
            Box::new(|game| drop(game.actors.get_mut(&OWNER))),
        ),
        (
            "target publication",
            Box::new(|game| drop(game.actors.get_mut(&TARGET))),
        ),
        (
            "tick reaching the work's due tick",
            Box::new(|game| {
                let work = game.preparation(OWNER).unwrap();
                game.tick = work.started + work.remaining;
            }),
        ),
        (
            "World allocation",
            Box::new(move |game| game.world.set_wall(wall, true).unwrap()),
        ),
        (
            "World allocation without a perception change",
            Box::new(|game| game.world.set_gravity(RegionId(1), [0, 0, -2]).unwrap()),
        ),
        (
            "body arriving in the owner's footprint",
            Box::new(move |game| {
                game.spawn_actor(far, std::num::NonZeroU64::new(100).unwrap())
                    .unwrap();
            }),
        ),
        (
            "selected combat actor",
            Box::new(|game| game.combat.selected = Some(TARGET)),
        ),
        (
            "faction hostility",
            Box::new(|game| {
                game.combat
                    .hostility
                    .entry("neutral".into())
                    .or_default()
                    .insert("other".into());
            }),
        ),
        (
            "rules content allocation",
            Box::new(|game| game.content = std::sync::Arc::new((*game.content).clone())),
        ),
        (
            "displaced owner",
            Box::new(|game| {
                game.physics.displaced.insert(OWNER);
            }),
        ),
        (
            "region freeze",
            Box::new(|game| {
                game.freeze_region_for_body_return_test(RegionId(1))
                    .unwrap()
            }),
        ),
    ];
    for (name, change) in changes {
        let mut game = warmed.clone();
        change(&mut game);
        assert_eq!(pass(&mut game).1, 0, "{name}: the owner is not skipped");
    }
}

#[test]
fn changes_outside_the_owner_footprint_keep_the_skip() {
    let (game, _) = super::strike_tests::sequence_game_on_world_configured(
        &[0, 10, 20],
        |_| {},
        |_, _| {},
        Some(16),
        |_| {},
    );
    let mut game = waiting(game);
    let epoch = game.actors.visibility_epoch();
    let distant = Location {
        region: RegionId(9),
        position: Position { x: 6, y: 1, z: 0 },
    };
    game.spawn_actor(distant, std::num::NonZeroU64::new(100).unwrap())
        .unwrap();
    assert_ne!(
        game.actors.visibility_epoch(),
        epoch,
        "the reuse witness alone would recheck"
    );
    assert_eq!(pass(&mut game), (0, 1));
}

#[test]
fn changes_the_owner_only_hears_keep_the_skip() {
    // The parties stand at the east end of corridor region 1, behind a wall
    // with a closed door across its link: sound reaches region 2 through
    // the door, sight does not.
    let at = |region, x, y| Location {
        region: RegionId(region),
        position: Position { x, y, z: 0 },
    };
    let (game, _) = super::strike_tests::sequence_game_on_world_configured(
        &[0, 10, 20],
        |_| {},
        |_, _| {},
        Some(3),
        |game| {
            // A closed door between walls: sound passes, sight does not.
            for y in [0, 2] {
                game.world.set_wall(at(1, 11, y), true).unwrap();
            }
            game.world.place_door(at(1, 11, 1), 5, false, 1).unwrap();
            game.actors.get_mut(&OWNER).unwrap().location = at(1, 9, 1);
            game.actors.get_mut(&TARGET).unwrap().location = at(1, 10, 1);
        },
    );
    let mut game = waiting(game);
    let scene = game.scene_snapshot_shared(OWNER).unwrap();
    let heard = game
        .sound_field(game.actors[&OWNER].location, crate::sound::ATTACK_LOUDNESS)
        .regions()
        .clone();
    let seen = scene.seen_regions(&game);
    assert!(heard.contains(&RegionId(2)), "the owner hears region 2");
    assert!(
        !seen.contains(&RegionId(2)),
        "the owner cannot see region 2"
    );
    let region = std::collections::BTreeSet::from([RegionId(2)]);
    let stamp = game.actors.mutation_stamp(&OWNER).unwrap();
    assert!(game.footprint_view().unreached(OWNER, stamp, &region));
    game.spawn_actor(at(2, 2, 1), std::num::NonZeroU64::new(100).unwrap())
        .unwrap();
    assert_eq!(pass(&mut game), (0, 1));
    // A body the owner can see still makes the next pass visit.
    game.spawn_actor(at(1, 6, 1), std::num::NonZeroU64::new(100).unwrap())
        .unwrap();
    assert_eq!(pass(&mut game).1, 0, "a seen arrival is visited");
}

/// The fixture with the target attacking the owner in return.
fn mutual(mut game: Game) -> Game {
    use crate::{abilities::AbilityInvocation, Action, IntentionOrigin};
    let ability = game
        .preparation(OWNER)
        .unwrap()
        .plan
        .as_ability()
        .unwrap()
        .ability
        .clone();
    game.actors.get_mut(&TARGET).unwrap().ready_at = game.tick;
    game.admit_intention(
        TARGET,
        Action::UseAbility {
            id: ability,
            invocation: AbilityInvocation::actor_target(OWNER),
            supplies: Default::default(),
        },
        IntentionOrigin::Human,
    )
    .unwrap();
    game.execute_next_intention().unwrap().outcome.unwrap();
    game
}

#[test]
fn a_later_change_in_a_pass_withdraws_earlier_skips() {
    let mut game = waiting(mutual(game()));
    // The target's own work is interrupted after the owner was skipped,
    // changing the owner's target: the owner is unchanged no longer.
    game.physics.displaced.insert(TARGET);
    assert_eq!(pass(&mut game), (1, 1));
    assert!(game.preparation(TARGET).is_none());
    assert_eq!(pass(&mut game), (1, 0));
    assert_eq!(pass(&mut game), (0, 1));
}

#[test]
fn work_with_contextual_health_recovery_is_always_visited() {
    use crate::rules::{Modifier, ModifierOp, Scope, Stat};
    let (game, _) = super::strike_tests::sequence_game_custom(
        &[0, 10, 20],
        |_| {},
        |_, species| {
            species.modifiers.push(Modifier {
                cancellable: false,
                scope: Scope::WhileNoSensedHostile,
                op: ModifierOp::Add {
                    stat: Stat::HealthRecoveryPeriodPercent,
                    value: -25,
                },
            });
        },
    );
    let mut game = waiting(game);
    assert_eq!(pass(&mut game), (1, 0));
}

#[test]
fn a_visit_that_strikes_is_not_unchanged() {
    let mut game = game();
    game.tick = 20;
    let health = game.health(TARGET).unwrap().0;
    let mut game = waiting(game);
    assert!(
        game.health(TARGET).unwrap().0 < health,
        "the first strike resolved"
    );
    // The strike changed the game after its owner's first boundary.
    assert_eq!(pass(&mut game), (1, 0));
    assert_eq!(pass(&mut game), (0, 1));
}

#[test]
fn a_target_frozen_without_a_publication_is_visited() {
    let at = |region, x| Location {
        region: RegionId(region),
        position: Position { x, y: 1, z: 0 },
    };
    // Melee across a region seam, so the target's region freezes alone.
    let (game, _) = super::strike_tests::sequence_game_on_world_configured(
        &[0, 10, 20],
        |_| {},
        |_, _| {},
        Some(16),
        |game| {
            game.actors.get_mut(&OWNER).unwrap().location = at(1, 11);
            game.actors.get_mut(&TARGET).unwrap().location = at(2, 0);
        },
    );
    let mut game = waiting(game);
    let stamp = game.actors.mutation_stamp(&TARGET);
    game.freeze_region_for_body_return_test(RegionId(2))
        .unwrap();
    assert_eq!(game.actors.mutation_stamp(&TARGET), stamp, "no publication");
    assert_eq!(pass(&mut game).1, 0);
    assert!(
        game.preparation(OWNER).is_none(),
        "a frozen target interrupts"
    );
}

#[test]
fn a_pending_region_transition_is_visited_and_stops_the_pass() {
    let mut game = waiting(game());
    let preparation = game.preparation(OWNER).unwrap();
    game.preparation_region_boundary = Some(crate::theft::PreparationRegionBoundary {
        actor: OWNER,
        origin: preparation.origin,
        intention: preparation.intention,
        started: preparation.started,
        members: Default::default(),
    });
    // The owner is visited, not skipped, and the pass stops there.
    assert_eq!(pass(&mut game), (1, 0));
    game.preparation_region_boundary = None;
    assert_eq!(pass(&mut game), (1, 0), "a stopped pass leaves no skips");
}

/// `game`'s next ordered pass, and what it read.
fn recorded_pass(game: &mut Game) -> crate::read_set::ReadSet {
    let recording = crate::read_set::Recording::start();
    game.resolve_preparations().unwrap();
    recording.finish()
}

#[test]
fn a_settled_pass_reads_only_what_later_changes_reach() {
    let (game, _) = super::strike_tests::sequence_game_on_world_configured(
        &[0, 10, 20],
        |_| {},
        |_, _| {},
        Some(16),
        |_| {},
    );
    let mut game = waiting(game);
    assert_eq!(game.preparations_settled(), Some(true));
    let owner_region = game.actors[&OWNER].location.region;
    let distant = Location {
        region: RegionId(9),
        position: Position { x: 6, y: 1, z: 0 },
    };
    assert_ne!(owner_region, distant.region);
    game.spawn_actor(distant, std::num::NonZeroU64::new(100).unwrap())
        .unwrap();
    assert_eq!(
        game.preparations_settled(),
        Some(false),
        "a change after the pass leaves it unsettled until the next"
    );
    let mut canonical = game.clone();
    canonical.lifecycle.preparation_passes = Default::default();
    let reads = recorded_pass(&mut game);
    // No actor table, owner index or stamp table: the settlement, the
    // emitters a footprint depends on, and the changed actor where it stands.
    assert!(!reads.scanned(), "{:?}", reads.scans);
    assert_eq!(
        reads.world,
        std::collections::BTreeSet::from([
            crate::WorldState::FuelledItems,
            crate::WorldState::PreparationSettlement,
        ])
    );
    assert_eq!(
        reads.regions,
        std::collections::BTreeSet::from([distant.region]),
        "the skipped owner's region is not read"
    );
    canonical.resolve_preparations().unwrap();
    assert_eq!(game, canonical);
    assert_eq!(game.preparations_settled(), Some(true));
}

#[test]
fn a_pass_without_a_settled_record_reads_the_owner_index_and_every_owner() {
    let mut first = game();
    first.lifecycle.preparation_passes = Default::default();
    let reads = recorded_pass(&mut first);
    assert!(!reads.scanned(), "{:?}", reads.scans);
    // The visit reads the emitters too; with no record at this tick there
    // is no settlement to rely on.
    assert_eq!(
        reads.world,
        std::collections::BTreeSet::from([
            crate::WorldState::FuelledItems,
            crate::WorldState::PreparationOwners,
        ])
    );
    assert!(reads
        .regions
        .contains(&first.actors[&OWNER].location.region));

    // A stopped pass is unsettled: the next one reads the index again.
    let mut game = waiting(game());
    let preparation = game.preparation(OWNER).unwrap();
    game.preparation_region_boundary = Some(crate::theft::PreparationRegionBoundary {
        actor: OWNER,
        origin: preparation.origin,
        intention: preparation.intention,
        started: preparation.started,
        members: Default::default(),
    });
    game.resolve_preparations().unwrap();
    game.preparation_region_boundary = None;
    assert_eq!(game.preparations_settled(), Some(false));
    let reads = recorded_pass(&mut game);
    assert_eq!(
        reads.world,
        std::collections::BTreeSet::from([
            crate::WorldState::FuelledItems,
            crate::WorldState::PreparationOwners,
            crate::WorldState::PreparationSettlement,
        ])
    );
    assert!(reads.regions.contains(&game.actors[&OWNER].location.region));
}

#[test]
fn only_transitions_that_unsettle_a_current_record_write_its_settlement() {
    use crate::WorldState::PreparationSettlement;
    let written = |after: &Game, before: &Game| {
        after
            .write_set_since(before)
            .world
            .contains(&PreparationSettlement)
    };
    let mut settled = game();
    settled.resolve_preparations().unwrap();
    assert_eq!(settled.preparations_settled(), Some(true));

    // An edit after the pass unsettles it.
    let mut edited = settled.clone();
    edited.actors.get_mut(&TARGET).unwrap().ready_at += 1;
    assert_eq!(edited.preparations_settled(), Some(false));
    assert!(written(&edited, &settled));
    // A further edit while it is unsettled is written too.
    let mut further = edited.clone();
    further.actors.get_mut(&TARGET).unwrap().ready_at += 1;
    assert!(written(&further, &edited));
    // The next pass settles it again, which is a change.
    let mut resettled = further.clone();
    resettled.resolve_preparations().unwrap();
    assert_eq!(resettled.preparations_settled(), Some(true));
    assert!(written(&resettled, &further));
    // A pass between settled games changes no settlement.
    let mut again = resettled.clone();
    again.resolve_preparations().unwrap();
    assert!(!written(&again, &resettled));

    // Time alone doesn't unsettle a record: a later pass still measures
    // from it, so an edit at a later tick is written.
    let mut later = settled.clone();
    later.tick += 1;
    assert_eq!(later.preparations_settled(), Some(true));
    let base = later.clone();
    later.actors.get_mut(&TARGET).unwrap().ready_at += 1;
    assert!(written(&later, &base));
    // A record from a later tick, as a rewind leaves, is not measured from.
    let mut rewound = later_record(&settled);
    let base = rewound.clone();
    assert_eq!(rewound.preparations_settled(), None);
    rewound.actors.get_mut(&TARGET).unwrap().ready_at += 1;
    assert!(!written(&rewound, &base));
}

/// `settled` with its pass record from the tick after its own.
fn later_record(settled: &Game) -> Game {
    let mut ahead = settled.clone();
    ahead.tick += 1;
    ahead.resolve_preparations().unwrap();
    let mut rewound = settled.clone();
    rewound.lifecycle.preparation_passes = ahead.lifecycle.preparation_passes.clone();
    rewound
}

/// The corridor fixture with the target attacking the owner in return, and
/// a third actor far down the corridor, outside both footprints, attacking
/// a fourth: owners 1, 2 and 3 aimed at 2, 1 and 4, with every party's
/// footprint noted after a first pass.
fn three_owners() -> (Game, ActorId) {
    let mut far = None;
    let (game, _) = super::strike_tests::sequence_game_on_world_configured(
        &[0, 10, 20],
        |_| {},
        |_, _| {},
        Some(16),
        |game| far = Some(far_attack(game)),
    );
    let [far, far_target] = far.unwrap();
    let mut game = mutual(game);
    assert_eq!(pass(&mut game).1, 0, "the first pass has no record");
    game.note_observer_footprints([OWNER, TARGET, far, far_target])
        .unwrap();
    assert_eq!(
        game.actors.preparation_owners().collect::<Vec<_>>(),
        [OWNER, TARGET, far]
    );
    (game, far)
}

/// Spawns two actors far down the corridor, before the fixture's own work,
/// and starts the first one's attack on the second.
fn far_attack(game: &mut Game) -> [ActorId; 2] {
    use crate::{abilities::AbilityInvocation, Action, IntentionOrigin};
    let build = game.creature(OWNER).unwrap().build().clone();
    let ability = game
        .content
        .rules()
        .document()
        .abilities
        .iter()
        .find(|ability| ability.basic_attack)
        .unwrap()
        .id
        .clone();
    let far: Vec<ActorId> = [6, 7]
        .into_iter()
        .map(|x| {
            let at = Location {
                region: RegionId(9),
                position: Position { x, y: 1, z: 0 },
            };
            let actor = game
                .spawn_actor(at, std::num::NonZeroU64::new(100).unwrap())
                .unwrap();
            game.configure_creature(
                actor,
                crate::CreatureIdentity {
                    corpse_identity: format!("item.corpse.test.far-{x}").parse().unwrap(),
                    name: format!("far {x}"),
                    faction: "neutral".into(),
                },
                build.clone(),
            )
            .unwrap();
            actor
        })
        .collect();
    // The far attacker acts first and the fixture's pair follow. The far
    // target stays due without work of its own, so no turn advances time.
    let ready: Vec<(ActorId, u64)> = [OWNER, TARGET]
        .map(|id| (id, game.actors[&id].ready_at))
        .into();
    for (id, _) in &ready {
        game.actors.get_mut(id).unwrap().ready_at = 1000;
    }
    for actor in &far {
        game.actors.get_mut(actor).unwrap().ready_at = game.tick;
    }
    game.admit_intention(
        far[0],
        Action::UseAbility {
            id: ability,
            invocation: AbilityInvocation::actor_target(far[1]),
            supplies: Default::default(),
        },
        IntentionOrigin::Human,
    )
    .unwrap();
    game.execute_next_intention().unwrap().outcome.unwrap();
    for (id, at) in ready {
        game.actors.get_mut(&id).unwrap().ready_at = at;
    }
    [far[0], far[1]]
}

/// After a visit changes something, the rest of the pass is chosen again
/// from the settled record, starting after that owner: a later owner keeps
/// its skip when the change is outside its footprint.
#[test]
fn owners_after_a_change_keep_skips_the_change_cannot_reach() {
    let (mut game, far) = three_owners();
    assert_eq!(pass(&mut game), (0, 3), "each target checked on its own");
    // Displacement interrupts the owner's work without a publication. The
    // target's work, aimed at the changed owner, is visited; the far
    // owner's is skipped.
    game.physics.displaced.insert(OWNER);
    assert_eq!(pass(&mut game), (2, 1));
    assert!(game.preparation(OWNER).is_none());
    assert!(game.preparation(far).is_some());
    assert_eq!(pass(&mut game), (0, 2));
}

/// An owner changed in the middle of the ordered list is visited alone: the
/// owner before it was skipped, and the one after it still is.
#[test]
fn a_changed_owner_between_skipped_owners_is_visited_alone() {
    let (mut game, far) = three_owners();
    assert_eq!(pass(&mut game), (0, 3));
    // Displacement interrupts the target's work without a publication.
    game.physics.displaced.insert(TARGET);
    assert_eq!(pass(&mut game), (1, 2));
    assert!(game.preparation(TARGET).is_none());
    // The owner, aimed at the changed target, is carried.
    assert_eq!(pass(&mut game), (1, 1));
    assert_eq!(pass(&mut game), (0, 2));
    assert!(game.preparation(far).is_some());
}
