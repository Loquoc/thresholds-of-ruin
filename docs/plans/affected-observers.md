# Affected-observer index: design note

Status: **Stages A, B and C implemented.** It targets the 5 Hz
goal of an active-mob player cycle under 200 ms, about 255 ms p50 on `88aea98`.
See [Measured results](#measured-results).

## Problem and evidence

Every AI action repeats several passes over every actor or every AI listener,
even though an action usually changes only a few actors in one region. The
evidence comes from `active_mob_bench` (100 AI in 20 portal-connected regions):
a callgrind run of 16 steps on `88aea98`, collecting only
`Engine::advance_ai_profiled` (12.63 billion instructions over 3,152 AI actions).

| Per-action pass | Visits per action | Share of AI-loop instructions |
| --- | ---: | ---: |
| Observer commit cohort in `Engine::resolve_action_transition`: old-scene reads, `capture_commit_event_facts`, receipt recording, `validate_observer_projection` on both games, locomotion comparison | 101 observers | about 10.0% |
| `Game::reconcile_awareness`, recomputing contacts for every eligible AI | about 31 listeners | 7.7% |
| `Game::map_actor_changed_since`, map-disclosure change detection; it builds a full `ActorSceneWitness` (with a body clone) for each actor on both games | about 400 witness builds | 7.4% |
| `Game::capture_attack_awareness_with_impact`, attack-sound and reference checks for every AI listener on each strike | 100 listeners per strike | 7.1% |
| Total for the passes this note addresses | | about 32% |

Other large per-action costs are out of scope here (see [Out of scope](#out-of-scope)):
- region pin settling (`settle_pins`, 8.9%)
- preparation re-validation (6.4%, plus about 3% witness checks)
- `Game` clone and drop (about 7%)

**Measured cohort.** A temporary instrumentation build (not committed) classified
each observer in the commit cohort across 1,989 perception-changing actions in an
8-step run. An observer was counted as *needed* if any of these held:
- its own actor payload changed;
- `capture_commit_event_facts` produced a receipt;
- its scene differed from the previous one.

| Measure | Mean per action |
| --- | ---: |
| Observers visited today | 101.0 |
| Observers needed | 2.8 |
| Observers predicted by region intersection (below) | 6.9 |
| Needed observers that the prediction missed | 0 |

About 97% of actions predicted 5 or 6 observers. The other 34 actions (1.7%) were
wide: 60–81 actors' own state changed, so all 101 observers were predicted, and
that full cohort is needed. In this workload the world perception snapshot, the
emitter signature and the item store never changed during the cohort.

## Concept

An observer's projection depends on four things:
- its own actor state;
- the world's perception inputs;
- light emitters;
- the actors, items and events inside the cells its projection can reach.

Skipping an observer is sound when none of these changed. Two derived values make
that decision without visiting every actor:

1. **Change footprint**, computed once per candidate from the before and candidate
   games:
   - the set of changed actors;
   - the set of regions where something perceptible changed;
   - a `global` flag for changes that this first version does not localize.
2. **Observer footprint index**, a derived cache. For each observer it holds the
   set of regions its projection can read, and the inverted map from region to
   observers.

The affected set is the union of:
- the changed actors;
- the observers whose projections vary with time (below);
- the observers indexed under any changed region;
- every observer with no valid index entry.

A `global` change makes every observer affected. Today's passes then iterate the
affected set in `ActorId` order instead of every actor.

Filtering is by dependency, never by client connection. The
[server performance review](../development/server-performance-review.md) requires
that unconnected actors keep knowledge, event privacy, navigation and replay. An
affected unconnected actor is still processed.

## Invariants

1. **Soundness.** An observer outside the affected set has, in both games:
   - the same scene witness, and therefore the same cached scene and navigation
     inputs;
   - no new event receipts;
   - the same projection-validation result;
   - the same awareness outcome.

   Skipping it is therefore observationally equivalent to processing it.
2. **Conservative fallback.** Anything not proven unaffected is included:
   - an observer with no index entry or a stale entry;
   - an observer that was just loaded or restored;
   - any change source that is not classified below.

   The index can only remove work.
3. **Derived only.** The index is not persisted, not compared by `Game::eq`, never
   ordered as gameplay and never consumes RNG. Like the scene cache, it is shared
   between clones, and each entry is guarded by a witness. After a restore the
   index starts empty, so the first action processes every observer, as today.
4. **Order and determinism.** Affected observers keep their current relative
   order. Any pass that can consume `rules_rng` or mutate actors must show that a
   skipped observer would have done neither. Each stage's debug shadow check
   enforces this (see [Verification](#verification)).

## Change footprint sources

| Source | Footprint |
| --- | --- |
| Actor payload changed, inserted or removed, found through the `ActorStore` mutation ledger since the candidate's clone | Actor added to the changed set. Regions of every body cell before and after, not only the reference location's region |
| Item changed, through the `ItemStore` mutation ledger | Regions of the before and after ground locations, or of the carrier's body |
| New events in the candidate's event extension | Regions of each event's source and target bodies. A spatial effect adds the regions of its segments |
| World perception snapshot changed (doors, terrain), or emitter signature changed (lit lights) | `global` in the first version |
| Hostility table, content, rules or run policy changed | `global` |
| Whole-scope monster detection active | `global` (keeps today's rule in `resolve_action_transition`) |
| Region load, detach or activation (the `observations.clear()` path) | `global` (keeps today's full recomputation) |

**Time-varying observers.** These observers are always affected. The known case is
a hallucinating actor: `projected_hallucination` reads `actor_clock`, so its
projection changes with time while its payload stays the same.
`map_actor_changed_since` already compares this case explicitly. Any newly found
case belongs in this set. Each would be caught first by the shadow check.

## Observer footprint

An observer's footprint is the set of regions covered by all of these:
- its scene's disclosed and eye cells;
- its contact locations (`CachedScene::contact_locations`);
- for AI listeners, its hearing scene (`CachedScene::hearing_locations`: a radius-6
  eye scene from the reference cell);
- its own body cells.

The footprint is computed alongside the scene and cached with the same witness.

An index entry is valid only while all of these hold:
- the observer's `ActorStore` mutation stamp is unchanged;
- the world perception snapshot is unchanged;
- the emitter signature is unchanged.

**Portals and overlapping regions.** The footprint records the regions the scene
actually reached. A linked region is included exactly when sight, hearing or
contact crosses the link. Classification asks whether a subject's body cells are
among the observer's projection cells. On the change side, the footprint therefore
uses the regions of all of a subject's body cells. That covers large bodies that
span a link and coexisting planes, where cells of different regions coincide. Two
sets of regions that do not intersect cannot share a location, so region-level
intersection is a sound over-approximation of cell membership.

## Consumers and staging

Each stage is measured separately with `scripts/perf_compare.py`. A stage is kept
only if it wins. Instruction counts are not wall time: the rejected dense cell
index cut instructions by 2.6% but ran slower.

1. **Stage A: map-disclosure detection.** Payload sharing (the existing
   `ActorStore::shares_actor_payload`) and the change footprint can prove an actor
   unchanged before `map_actor_changed_since` builds two witnesses. The
   hallucination and `combat.selected` comparisons stay. This is independent of
   the index and is the smallest step. Upper bound: about 7% of AI-loop
   instructions.
2. **Stage B: observer commit cohort.** Phases 3b and 4 of
   `resolve_action_transition` iterate the affected set. The stationary
   capability phase, 3a, already iterates only changed observers. In debug and
   test builds, every skipped observer is still processed in full and asserted
   to produce:
   - no receipts;
   - an equal scene;
   - the same validation result;
   - no navigation refresh.

   Upper bound: about 9% of AI-loop instructions.
3. **Stage C: awareness.** `reconcile_awareness` recomputes contacts only for
   affected AI listeners. The current all-observer witness stays as the fast
   path. `capture_attack_awareness_with_impact` considers only listeners indexed
   under the source or impact regions. Both shadow checks also compare
   `rules_rng` and actor payloads. Upper bound: about 14% of AI-loop
   instructions.

If the passes shrink to about 7 of 101 observers, AI-loop instructions fall by
roughly 30%. Turning that into a player cycle under 200 ms is plausible but not
yet shown.

### Measured results

Each stage was compared with `scripts/perf_compare.py --case active-mobs
--rounds 5 --order balanced` on the same machine (2.1 GHz Xeon, 15.7 GiB).
Gameplay activity was identical between base and head in every round.

| Stage | Base | AI command p50 | Player cycle p50 | Workload p50 | Other evidence |
| --- | --- | --- | --- | --- | --- |
| A | `6476ab2e` | −0.4% | +1.4% (noise) | −0.8% | AI-loop instructions −2.3%; witness builds 801K → 11K |
| B | `5877eb91` | −5.6% | 266.7 → 257.2 ms (−3.5%) | −3.8% | Observer commit duties 1.29M → 0.26M; 1.03M skipped (80%) |
| A + B + C | `5877eb91` | −9.2% | 279.0 → 258.0 ms (−7.5%) | −5.8% | Awareness subject candidates −75% (268K observers skipped); 510K attack listeners skipped |

Base timings drift between runs on this machine (player cycle p50 260–279 ms),
so compare each row's relative change rather than absolute times across rows.
Stage A is kept for its instruction reduction although its wall time is within
noise. Stage B skips 80% of commit-cohort observers rather than the 93%
predicted, because footprints include hearing and the regions linked from it.

Stage C first measured only −4.8% player cycle with 12K awareness skips:
applying attack awareness reset the whole reconciliation witness, so the base
was lost after every attack. Keeping the base and clearing only the global
settled proof raised reconciliation skips to 268K. Mutation checks also showed
that two Stage C conditions were implied by others, and that planes need their
own guard: a glimpse changes perception without publishing any actor.

The 5 Hz goal is not yet met. The remaining large AI-loop costs from the
evidence table — region pin settlement, preparation witnesses and Game clone and
drop — are outside this index.

## Verification

- **Debug shadow checks** for each consumer, as above, following the
  witness-keyed preparation cache pattern.
- **Focused tests.** Each one asserts that an observer is affected, or correctly
  skipped:
  - sight across a portal into another region;
  - coexisting or overlapping planes;
  - a large body spanning a link;
  - a teleport into view;
  - a death out of sight (no receipt) and in sight;
  - a projectile effect that crosses regions;
  - a door opening (`global`);
  - a hallucinating observer whose state did not change;
  - a restored game (empty index);
  - a region load or unload transition;
  - a torch carrier moving (`global` through the emitter signature).
- **Mutation evidence.** Removing each footprint source in turn must make a test
  fail.
- **Retained witnesses.** Retain
  `mixed_trace_schedules_actors_changes_los_and_replays_identical_disclosure` and
  the replay equality that `active_mob_bench` checks.
  `frozen_presentation_survives_actions_without_durable_display_counters` asserts
  one completed duty per observer on a move. It must change to count affected
  observers. That is an explicit contract change to the
  [action-transition phase contract](../architecture/simulation-cycle.md#action-transition-phase-contract).

## Risks and open questions

- **Awareness RNG.** Contact contests roll `rules_rng`. Stage C must prove that an
  unaffected listener's reconciliation neither rolls nor mutates; otherwise the
  RNG stream and replay would diverge. The shadow check makes any violation fail.
- **Lights.** A carried lit torch changes the emitter signature whenever its
  carrier moves. Torch-heavy scenarios would see `global` on most moves and gain
  little until emitter changes are localized to the light's reach.
- **Unknown inputs.** The scene witness already lists actor inputs for sensed
  perception. A projection input outside the witness would be a defect in today's
  caches too, but the index relies on that list more heavily. The shadow checks
  and the time-varying set are the guard.
- **Phase counters** change meaning, as noted above, and the documentation must
  change with them.

## Out of scope

These are the next candidates after this work, each needing its own evidence:
- region pin settling in `Game::settle`, 12% inclusive (`settle_pins` 8.9%);
- preparation re-validation after witness misses, 6.4%;
- `Game` clone and drop per candidate, about 7%;
- boundary retention drops, 3.5%.
