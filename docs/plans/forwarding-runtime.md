# Forwarding runtime: design note

Status: **not planned, and probably not worth building.** This note records
how a parallel runtime for AI turns would work, so that the idea doesn't have
to be worked out again. Nothing here is authorized for implementation. The
[gates](#gates-before-any-implementation) must pass first, starting with a
performance target that single-threaded work can't meet.

## Why it is probably not worth it

The [offline measurement](parallel-regions.md#a-forwarding-runtime-measured-offline-december-19-2026)
estimates 1.85 times the single-threaded speed at 4 workers on
`active_mob_bench`, after every cost it could charge. Several things count
against building it:

- **The gain is modest and fragile.** The bar was 1.6, so the margin is
  0.25. Costs the estimate leaves out could take most of it:
  - always-on read recording;
  - validating reads at commit;
  - the version store;
  - copying changes into views, not just finding them.
- **The ceiling is low.** About 30% of the time is serial commit work, so
  even unlimited workers stay under about 3.5 times.
- **Correctness would depend on complete read sets.** A missed read now
  skews a measurement. Under this runtime, a missed read silently produces a
  result a serial run would not, and replay diverges. The measurement itself
  found one such gap: event receipts.
- **Every later feature pays.** Each new read of shared state would need
  recording, and each new world-wide field would need a merge rule.
- **It uses about twice the CPU** of a serial run's execution, through
  redone work and view building.
- **No current target needs it.** The bench runs about 70 ms of simulation
  per step for 100 AI on one thread. Single-threaded cuts to preparation
  visits and to the serial commit help every server without these risks.

## Goals and limits

If it were ever built, it would have to:
- give exactly the results of serial execution in commit order, with the same
  saves, journal and replay;
- keep a serial mode, selected at startup, that is the reference for tests;
- run only AI turns ahead. Commands, region transitions and every barrier
  run as they do now.

It would not change:
- the host phase after each execution: observations, receipts, intention
  changes and region transitions stay on the commit thread;
- any game rule, timing or save format.

## How it would work

### Order and turns

The commit thread owns the order. It keeps a short window of upcoming turns,
up to about 8, predicted by `Game::predicted_turns` on the latest forwarded
state. A worker takes the next unstarted turn in the window and runs its
execution on a view. Turn `k` may start once an earlier execution's result
has named its actor in its place. If the actual schedule at commit names a
different actor, the turn's execution is discarded unused.

### Versions and views

State is versioned at the same granularity as read sets:
- each region;
- each keyed world-wide state (`WorldState::reads_recorded`);
- each observer's event receipts.

A finished execution publishes a delta, not a whole `Game`: the changed
chunks of each per-actor table, the changed world-wide fields, and its write
set. Turn `k`'s view starts from the committed `Game`. Then each uncommitted
earlier delta is applied in order, which is cheap with chunked copy-on-write
tables because unchanged chunks are shared. World-wide fields that aren't
keyed, such as the event log and the receipts map, need their own merge
rules:
- the event log appends;
- receipts merge observer by observer.

Execution only appends to the event log and reads it by position within its
own transaction, so the commit thread can assign absolute positions.

### Reads and invalidation

Every execution records its read set, as the `read-sets` feature does today,
but in every build. For each key it read, a turn notes the version it saw.
When an execution publishes a delta, every later in-flight execution that read
one of its keys at an older version is stopped and restarted at once.

Restarting immediately is required. A runtime that finds stale work only when
the execution ends measured 1.56, below the bar. A turn whose execution read
everything at the newest version below it is valid. At commit, the commit
thread checks that again, cheaply, from the recorded versions.

### Commit

The commit thread takes turns in order:
1. It waits for the turn's valid execution.
2. It applies the delta to the committed `Game`.
3. It runs the host phase, assigns event positions, records receipts and
   writes the journal, exactly as now.

Receipts recorded on the commit thread become visible to later executions
only from that point; their readers wait for it. A barrier waits for every
earlier commit, and nothing after it starts until it commits. Barriers are:
- an execution that scans;
- a commit that isn't recorded;
- a write to world-wide state that isn't keyed.

### Determinism

Phase 1 already removed the main sources of order dependence:
- rules draws are keyed by owner;
- identities are issued per creator and region.

A valid execution read exactly what the serial run would have read, so it
draws and allocates exactly what the serial run would have. Test and debug
builds would run each workload twice, serially and in parallel, and compare
saves and journals. A missed read shows up as a mismatch there, not in play.

## Gates before any implementation

All of these must hold, in order:

1. **A target.** A named workload, actor count and step time that the
   single-threaded server misses after the cheaper cuts, such as preparation
   visits and the serial-commit parts in the profile.
2. **Read recording is cheap.** Always-on read-set recording costs at most a
   few percent in a normal release build.
3. **Read sets are complete.** An audit and a differential test show no
   unrecorded reads of shared state. Receipt reads, now recorded, are
   dependencies in every estimate and check.
4. **Views are cheap.** A prototype merge of uncommitted deltas, the event
   log and receipts costs no more than about twice the diff estimate.
5. **The estimate still clears the bar.** With the measured costs of 2 and 4,
   `speculate` still gives at least 1.6 at 4 workers, on this bench and on
   one with several active clusters and clients.

## If the gates pass

Stage the work so that each step stands on its own:
1. Always-on read recording and the differential test, with workers still
   off.
2. Deltas and views, used by one worker that runs only the next turn. This
   gives no speedup, but it exercises the merge.
3. Several workers with eager invalidation behind the startup setting,
   measured against the estimate.
4. Make workers the default only after serial-equivalent results, replay, and
   measured wins with several active clusters and clients, as the
   [roadmap](README.md) requires.
