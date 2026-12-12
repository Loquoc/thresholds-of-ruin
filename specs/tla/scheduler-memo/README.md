# Witnessed scheduler reuse

A small, local design check for reusing the scheduler's next actor. It is not a
CI gate and does not depend on the server binaries.

## Run

Use Python 3, Java, and the upstream
[TLC 2.19 jar from TLA+ tools v1.7.4](https://github.com/tlaplus/tlaplus/releases/tag/v1.7.4).
Check the jar against the release checksum; do not commit it.

```sh
python3 specs/tla/scheduler-memo/check.py /path/to/tla2tools.jar --sanity
```

## Question

Can a reused next actor ever differ from a fresh scheduler scan once actor
publications, equal-value republications, freezing and thawing, input-boundary
changes, time, candidate clones, commits, discards and rewinds interleave?

## Model

Two actors, each with a record value. A branch is the live game, one candidate
clone, or one retained snapshot. The scheduler reads both records, the clock,
which actors are frozen and which wait at an input boundary. The model's
canonical answer is those inputs themselves, so any stale input changes it.

Every actor publication, including one that restores an earlier value, takes a
fresh head from one process-wide allocator. An exhausted allocator leaves no
head, which is never recorded or matched. Freezing, thawing, boundary changes
and time publish no actor; in the game, freezing a settled actor at the current
tick publishes nothing either. The witness is the head, the clock, the frozen
actors and the boundary actors.

The game copies its single entry with each clone and restores it with a rewind.
The model is deliberately harsher: every branch reads and writes one shared set
of entries, so an entry recorded on any branch is offered to every other branch.

Baseline bounds: record values `{0, 1}`, four heads, ticks `0..1`, and every
behavior of up to seven actions. The invariant `ReuseIsCanonical` requires
every entry any present branch would reuse to equal that branch's canonical
answer. Deadlock checking is off because the action bound is an intended
terminal state. The model makes no liveness claim, and says nothing about
whether the Rust scheduler scan itself is correct.

## Results

TLC checked 5,287,834 distinct states with no violations. Each deliberately
broken variant violates `ReuseIsCanonical`:

- a witness without the clock;
- a witness without the frozen actors;
- a witness without the input-boundary actors;
- heads counted per branch instead of by one process-wide allocator, so two
  forks that publish different values share a head;
- a rewind that restores the allocator;
- trusting an exhausted (absent) head.

Separate witness checks confirm the model reaches reuse after a rewind, after a
commit and inside a candidate, a recheck after a freeze that published nothing,
a recheck when only time changed, and an exhausted allocator.

The Rust regressions are in `crates/simulation/src/scheduler_memo_tests.rs`
(clock, boundaries, a freeze that keeps the head, copies and rewinds) and the
mutation ledger's `heads_name_each_publication_and_follow_copies`.
