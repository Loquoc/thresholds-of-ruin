# Witnessed preparation availability

A small, local design check for reusing ordered preparation availability
results. It is not a CI gate and does not depend on the server binaries.

## Run

Use Python 3, Java, and the upstream
[TLC 2.19 jar from TLA+ tools v1.7.4](https://github.com/tlaplus/tlaplus/releases/tag/v1.7.4).
Check the jar against the release checksum; do not commit it.

```sh
python3 specs/tla/preparation-validity/check.py /path/to/tla2tools.jar --sanity
```

## Question

Can a reused "still available" answer ever differ from the canonical check,
once candidate clones, commits, discards, rewinds, record republication with
equal values, awareness-only republication, unsettled clocks, detach/reattach,
freezing and World reallocation interleave?

## Model

Two actors each hold melee work against the other. A branch is the live game,
one candidate clone, or one retained snapshot. The canonical answer reads both
actor records (never their awareness), both creatures' time projections and
frozen bits, and the World; the model uses a parity of those inputs, so any
stale input can change the answer. A projection is the settled creature from
the record's settlement until its next change, and something else outside that
span. A creature may be republished without settling, so its change can pass
unsettled. Either actor may have contextual recovery, which makes the answer
read the raw clock.

A witness is each actor's stamp, substance stamp, clock and frozen bit, both
recovery flags and the World allocation identity. An awareness edit
republishes a record and keeps its substance stamp; every other edit clears
it. An entry also stores each party's span: every clock for a creature without
active time, the settled span when the recorded clock lies inside it, and
otherwise none. Without recovery, a party matches when its stamp or substance
stamp is unchanged and its clock is unchanged or inside the stored span. With
recovery, stamps and clocks must match exactly. A check reuses a matching
entry, otherwise it evaluates the canonical answer. A relaxed reuse renews the
entry with the current witness and keeps its spans. An unavailable answer
interrupts the work and republishes the owner in the same step, and is never
recorded.

The game copies its table with each clone and restores it with a rewind. The
model is deliberately harsher: every branch reads and writes one shared table,
so an entry recorded on any branch is offered to every other branch.

Baseline bounds: actor values `{0, 1}`, four fresh stamps, ticks `0..1`, change
points `1..2` (2 meaning no active time), three World allocation identities,
and every behavior of up to six actions. Actor 1 starts settled at tick 0 with
a change at tick 1, so its change can pass unsettled. The
invariant `ReuseIsCanonical` requires every entry any present branch would
reuse to equal that branch's canonical answer. Because each decision is then
canonical, interruptions happen at the same boundary and in the same actor
order as without the table. Deadlock checking is off because the action bound
is an intended terminal state. The model makes no liveness claim.

## Results

TLC checked 22,206,116 distinct states with no violations (about 8 minutes on
one worker). Each deliberately broken variant violates `ReuseIsCanonical`:

- a rewind that restores the stamp allocator (stamps reused after a rewind);
- a witness without the actor clocks;
- a witness without the target's stamps;
- a witness without the frozen bits (freezing without republication);
- an entry that does not hold its World allocation, so a freed identity is
  reused for a different World;
- relaxed matching despite contextual recovery;
- any clock matching, not only those inside the stored span;
- a stored span that need not contain the clock it was recorded at;
- an ordinary edit, or a settlement, that keeps the substance stamp.

Separate witness checks confirm the model reaches reuse after a rewind, after
a commit and inside a candidate, a canonical recheck in an otherwise initial
state after an equal-value republication, relaxed reuse across an awareness
edit, relaxed reuse at a later clock, and an interruption at a frozen
boundary.

## Findings and their tests

- **Unavailable answers are never reusable.** Their interruption republishes
  the owner, so their witness can never match. The implementation records
  only available answers; `clones_rewinds_and_discarded_candidates_keep_their_own_results`
  checks that an unavailable answer is never recorded.
- **Clocks and frozen bits belong in the witness.** Freezing need not
  republish a record, and in the game it does not: freezing a region at an
  unchanged tick leaves both actor stamps as they were.
  `each_witness_component_alone_forces_a_canonical_check` changes the tick
  alone and freezes the region, and must recheck each time; with clocks and
  frozen bits removed from the Rust witness, the freeze case fails through
  the debug recomputation.
- **Allocation identities must outlive their entries.** The implementation
  holds a non-owning `SharedIdentity` (a weak reference keeps the allocation
  from reuse); `weak_identity_does_not_retain_payload_or_match_cow_and_new_allocations`
  in `tor-world` covers that primitive.
- **Stamps are process-wide.** Stamp allocation is never part of game state
  and never restored. The mutation ledger's own tests cover fork independence
  and ABA republication; the rewind case above covers restored branches.

- **A stored span must contain its own clock.** A creature's change can pass
  without settlement, so an entry recorded after it would accept an earlier
  clock that still projects the old creature. The table is shared here, so a
  rewound branch reaches that clock; in the game, the table is restored with
  the rewind. The span is kept only when it holds the recorded clock, and it
  starts at the record's settlement.
  `an_entry_checked_past_the_change_proves_no_earlier_clock` and
  `a_clock_before_the_settlement_proves_nothing` fail without those bounds;
  `each_stability_proves_its_own_clocks` covers each kind of span directly.
- **Awareness edits keep only the substance stamp.**
  `only_awareness_edits_keep_the_substance_stamp` checks that ordinary edits
  and inserts clear it, including a stale reinserted copy.

## What corresponds to the game

`crates/simulation/src/preparation_validity.rs` implements the table and its
witness; `Game::advance_preparation` is the only caller. The Rust witness has
more components than the model (weapon item stamp, eye scene witness, target
scene witness, selected actor, visibility epoch, contextual-recovery
perception revision and hostility, rules content identity). The model treats
them like the World identity: inputs that must be unchanged for reuse.

The model assumes the read set itself is complete. It cannot establish that:
the implementation's eligibility is limited to ordinary melee ability work
without held item payment outside plane play, its witness reuses the
dependency witnesses of the scene, contact and recovery caches, and debug
builds recompute every reused answer. Keep the Rust tests and that debug
check as the source of implementation assurance.
