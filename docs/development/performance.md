# Performance engineering

Use this guide to choose a workload, collect comparable release measurements,
validate complete runs, and retain evidence. [Setup](setup.md) supplies
Rust, pinned Python and native-display prerequisites; [testing policy](testing.md#performance-testing)
defines when measurements are required. Arena capture, paired experiments and
optimization live in the [arena guide](arena.md).

Read [targets](#targets-and-guiding-criteria) and [measurement boundaries](#measurement-boundaries-and-reproduction)
before interpreting timings. Start with [before-and-after comparisons](#before-and-after-comparisons),
then choose an unchanged versioned workload below. Build real client binaries
explicitly for native drivers; example binaries alone are insufficient. Do not
run measurements concurrently with builds or test suites. Raw output belongs in
gitignored local directories, with stdout/stderr and exit status retained.

Performance closure remains open; completed journal/checkpoint/state-sharing and
streaming work does not relax targets. Historical measurements below are evidence
for specific workloads, not fresh verification of the current commit. The
[status page](../status.md) owns project-wide implementation and acceptance status.

## Choose a workload

| Question | Procedure |
| --- | --- |
| Did this change regress ordinary action cost? | [Interleaved release comparison](#before-and-after-comparisons) |
| Does retained history or discovered knowledge grow cost? | [Deterministic matrix](#measurement-boundaries-and-reproduction), [growing discovery](#focused-phase-d-and-growing-discovery), [saved discovery](#saved-discovery-measurement) |
| Does checkpointing preserve a responsive native client? | [Explored-save acceptance](#explored-save-native-acceptance) |
| Are stream application/rendering or diagnostics slow? | [Client workloads](#client-workloads), [correlation](#opt-in-timing-correlation) |
| Does region-count growth add local command work? | [Streaming evidence and recipe](#streaming-evidence) |
| Can 100 active AI across 20 regions coexist with 5Hz headless movement? | [Active-mob profiling and real-client acceptance](#active-mob-workload) |
| Are content or wire projections costly? | [Places](#durable-place-workload-v1), [packages](#scenario-package-workload), [combat](#combat-workload-v1), [decoder](#wire-decoder-diagnostic), [collection edits](#individual-observation-collection-diagnostic) |
| How does sight range affect geometry work? | [Lighting/range diagnostics](#lighting-and-range-diagnostics) |

Workload names such as Phase B/C/D are supported immutable selectors, not claims
that their implementation phase is still pending. Use each workload's validator;
JSON syntax alone does not establish complete or comparable coverage.

## Targets and guiding criteria

These product decisions govern performance work:

1. **Ordinary acknowledgements are asynchronous.** An action is acknowledged
   once it's admitted to a bounded in-memory queue and published. Recent
   acknowledged play can be lost in a crash. Explicit save, normal client exit,
   graceful server shutdown, and wizard enablement wait for storage. See
   [background saving](../architecture/persistence.md).
2. **Old saves are unsupported.** Format changes reject older saves; there's no
   importer.
3. **Latency targets are provisional:** for an ordinary locally saved action in a
   release build, **p95 below 8 ms and maximum below 33 ms**, with no meaningful
   upward trend between 100 and 10,000 retained actions. Measurements may justify
   tightening or adjusting them. Meeting them isn't a license to leave a clearly
   wasteful path in place.

Optimize for being **scalable, then fast**. Prefer work proportional to newly
committed data over work proportional to total history, dungeon size, or retained
branches. Within that constraint, minimize absolute and tail latency while
preserving determinism, disclosure, and consistent recovery. CI enforces
operation counts and scale ratios, not machine-specific wall-clock numbers.

## Measurement model

The harness:

- keeps mean, p50, p95, and maximum rather than aggregate averages;
- covers 1, 8, 64, and 256 connected regions (portals, obstacles, doors,
  elevations, and repeated boundary crossings), 1 and 8 actors, and histories of
  0, 100, 1,000, and 10,000 actions;
- times exclusive phases: candidate capture, checkpoint capture, simulation,
  navigation, perception, revision comparison, rewind snapshot, encoding, I/O,
  publication, client update application, and rendering;
- records save size, bytes per action, and restart/replay time; and
- grows remembered map knowledge in a separate full-traversal (discovery) trace,
  because stationary local loops can't reveal costs that grow with exploration.

Allocation instrumentation is deferred: no low-overhead approach has been
established under the workspace's `unsafe` prohibition.

### Atomic body replacement work counts

Body transitions reuse one owned validation result (build, permanent inputs and
pure selection sheet) across equipment selection and runtime reconciliation.
Original-body reward/learning projection and actual equipment/loss/cancellation
and condition folds remain separate; see [Polymorph](../reference/polymorph.md#atomic-transition-and-disclosure).

A matched Linux Rust 1.99.1 local-feedback comparison against the first v57
refactor baseline (`fcda0503`) exercised 16 unchanged fixture cases. These are
**deterministic operation counts**, collected in the optimized test profile
(opt-level 1), not release timings or a demonstrated end-to-end speedup.

| Case | Initial HD | Permanent compiles | Dynamic folds | Raw HD visits |
| --- | ---: | ---: | ---: | ---: |
| Paid changed form | 2 | 4 → 2 | 3 → 2 | 38 → 18 |
| Direct change, plain / live condition + cursed gear | 2 | 4 → 2 | 3 → 2 / 4 → 3 | 50 → 22 |
| Same direct variants | 16 | 4 → 2 | 3 → 2 / 4 → 3 | 316 → 148 |
| Same direct variants | 64 | 4 → 2 | 3 → 2 / 4 → 3 | 1,228 → 580 |
| Immediate Cancellation return | 3 | 3 → 1 | 5 → 4 | 24 → 8 |
| Pending return after legal movement | 2 | 3 → 1 | 3 → 2 | 24 → 8 |
| Blocked Cancellation return | 2 | 0 → 0 | 4 → 4 | 0 → 0 |
| Same form, rejected definition, blocked geometry/retry, paid resistance/blocked fit | 2 each | 0 → 0 | 0 → 0 | 0 → 0 |

The independent semantic assertions retain personal HD/Health rolls, injury,
conditions, cursed-item carry state, payment, identification and combat RNG.
Additional full-state comparisons cover fresh compilation versus owned-result
reuse with retained compatible gear, restorable losses and staged Cancellation.
The workload tests now bound changed-form compilation at two, base-form return
at one, and no-change paths at zero; semantic assertions remain independent.
Only duplicate active-build compiles and one duplicate pure fold were removed;
there is no global cache or serialized derived authority.

The direct and paid rows use different replacement packages and scopes; do not
subtract them to estimate wrapper overhead. The scaled personal rows have empty
choices, not deep purchased-talent histories. No allocation-byte/RSS, live-game
frequency or release latency result was collected. Reproduce the counter trace
with `body_compile_work_` in the simulation library tests (set
`RUST_TEST_NOCAPTURE=1` when using the local feedback helper); retain the exact
16 `body_work_v1` rows and compare matched case/HD/scope keys. Run
`creatures::body_tests::validated_body_replacement_` for the fresh-rebuild and
atomic-rejection witnesses, alongside the existing body/Polymorph owner tests.

### Coexisting-planes workload v1

`python scripts/perf_compare.py BASE --case planes --rounds 3 --order balanced`
(or `cargo run --release -p tor-server --example plane_bench -- [--smoke] [--case NAME]`,
validated by `scripts/plane_performance_report.py`) measures five dedicated
coexisting-plane families at fixed seed `42` with durable SQLite storage,
wire delta encoding, and exact `Engine::open` reopen checks:

- `empty-r16` and `empty-r64`: streaming traversal along 16- and 64-hall
  corridors with empty derived Ethereal shadows and background preloading;
  verifies `O(1)` co-activation and preload hit rate across corridor length.
- `dense-a8` and `dense-a32`: 8 and 32 active flying Ethereal ghosts with
  `cross_plane_reach` plus Material bystanders, shifting onto Ethereal with a
  range-16 `mirror` channel; isolates `plane_channel_cells`,
  `plane_channel_actor_scans`, disclosure projection, and wire echo deltas.
- `shift-h100` and `shift-h1000`: repeated `plane_shift`, `ether_glide`, and
  `return_plane` churn across 100 and 1,000 turns with periodic checkpoints;
  verifies `PlaneState`/`ScriptState` pooling, save size, and recovery replay.
- `topology-r16-p4` and `topology-r64-p4`: 16- and 64-hall corridors across
  4 coexisting planes (two derived, one unlinked 90-degree rotated overlap
  plane) with 8 actors; verifies `O(1)` local overlap scaling and surfaces
  preload build efficiency under multi-plane fanout.
- `detach-r32`: populated 32-hall two-plane corridor walking beyond the
  in-memory resident record cache (`32` records), flushing detached overlap
  groups to SQLite `TORR` rows, and returning to exercise disk prefetch and
  re-attachment (`prepared_reads` / `fallback_reads`).

Pass `--smoke` to run the 5-case subset (one case per family).

### Equipment-decision workload v1

`python scripts/perf_compare.py BASE --case equipment --rounds 3 --order balanced`
compares complete public AI decisions with 1, 4, 16 and 64 eligible carried
armor choices. The deterministic seed is 42; armor improves monotonically, so
the independent expected action equips the last item. Each case warms up three
decisions, then records twenty samples. Setup, reporting, expected-action and
unchanged-Game assertions are outside the measured interval.

The measured interval includes ordinary observation, eligibility, ranking and
choice, not ranking alone or action execution. Actual equipment projections,
whole-Game clones and dynamic creature folds are distinct counters. Eligibility
and baseline folds are included and must not be credited as ranking savings.
Use the existing ranking unit witnesses for isolated once-per-choice bounds.
The validator requires every case/sample, the correct chosen item, valid timings
and positive counts. This synthetic monotonic matrix is not a workload-frequency
or general gameplay-speedup estimate.

#### CH-016 controlled ranking comparison (2026-11-05)

A local Rust 1.99.1 release comparison used the workload above on Linux,
AMD EPYC 9V74, 9.7 GiB RAM (machine fingerprint `e2e20dc3f0e0`). Three balanced
interleaved rounds supplied **60 valid samples per side per case**, with no
failed or incomplete runs and no concurrent project builds/tests. Both sides
used identical fixture/counter code and current production inputs; the baseline
restored the repeated-score ranking algorithm preceding
[PR 256](https://github.com/KCall360/thresholds-of-ruin/pull/256). This is a
controlled algorithm comparison, not a replay of the complete historical tree.

| Choices | Base p50 / p95 / max (ms) | Cached p50 / p95 / max (ms) |
| --- | --- | --- |
| 1 | 0.070 / 0.192 / 0.299 | 0.055 / 0.171 / 0.194 |
| 4 | 0.447 / 0.705 / 0.919 | 0.176 / 0.369 / 1.313 |
| 16 | 3.399 / 5.865 / 16.594 | 0.878 / 1.568 / 3.045 |
| 64 | 47.365 / 55.526 / 68.935 | 5.097 / 6.811 / 8.504 |

Actual counts **per complete decision**, including eligibility/baseline work:

| Choices | Projections (base → cached) | Game clones | Dynamic folds |
| --- | --- | --- | --- |
| 1 | 3 → 2 | 4 → 3 | 3 → 2 |
| 4 | 21 → 8 | 25 → 12 | 21 → 8 |
| 16 | 183 → 32 | 199 → 48 | 183 → 32 |
| 64 | 2271 → 128 | 2335 → 192 | 2271 → 128 |

Every sample selected the independently expected highest armor item and left
the authoritative Game unchanged. The cached path reduces measured cost for
this synthetic monotonic inventory; it does not make the entire decision linear,
establish allocation savings, or predict actual inventory frequencies. The
four-choice maximum increased despite lower median and p95, and small-case
round-to-round variation is material. Counters are enabled equally on both sides;
these are instrumented diagnostic timings, not a general gameplay-speedup claim.
No fresh full-workspace behavior qualification is implied.

Raw release-asset publication requires maintainer approval and has not occurred;
there is consequently no accepted headline performance-ledger entry yet. Preserve
this evidence limitation rather than presenting the local summary as a published
raw-data audit trail.

### Regeneration and nutrition baseline

Recovery periods, per-point nutrition costs, maximum pools, action costs,
time-drain rate, injury/reset behavior and meal availability are coupled tuning
parameters. Rogue's current all-one regeneration prices and the existing recovery
intervals are provisional baselines, not compatibility or balance contracts.
Keep mechanical correctness separate from a claim that a complete run is balanced.

A bounded next comparison should use one fixed seed and initial build, then replay
the same short resource-spending/rest sequence with explicit zero regeneration
prices and the provisional prices. Cover full pools, a one-point deficit, a mixed
Health/Stamina/Focus/Mana deficit, a hunger crossing and the same mixed sequence
across save/restart. Change one rate or period family at a time; do not start a
broad parameter search before this baseline is understood. Include a fractional
price variant to establish partition/restart equivalence.

`CreatureState::advance_active` returns transient `ActiveTimeOutcome.regenerated`
(gross actual Health and per-resource gains) and `nutrition_spent` (the total
reserve decrease from time plus recovery, clipped at starvation). Gross gains
are measured before a simultaneous maximum reduction, so a negative net pool
change cannot conceal regeneration. Record elapsed active ticks, those totals,
starting/ending reserve and both saved remainders, action count, surviving state
and the exact authored rates. These diagnostics do not persist redundant totals
or disclose other actors' hidden rules through normal observations. Direct
restoration is outside the periodic-gain total. At death no subsequent gain or
charge is counted.

The bulk-settlement bound is four hunger/death crossings plus finite condition
expiries, each using at most 64 monotone-search probes and constant-size resource
arithmetic. An enabled fainting policy retains its existing separately bounded
random deadlines. Compare a short and maximum-tick pure settlement for operation
bounds, then use the ordinary representative release latency cases for overhead.
No performance or balance result is implied by this proposed comparison.

### Private committed survival flows

Set `TOR_SURVIVAL_DIAGNOSTICS_LOG` to a private JSONL output path before
starting the server to opt into observational gross flows. It is off by default.
The simulation collects bounded transaction-local observations; the server emits
one commit only after journal admission and authoritative live publication.
Queries, projections, rejected candidates, duplicate requests and restore replay
add no gross flows. Collection is excluded from save and protocol schemas.

Version 2 records contain a process-segment begin anchor, contiguous committed
history entries and save barriers. Each anchor identifies the initial lineage,
current branch, history sequence, last entry and tick. Live publication is distinct
from asynchronous durable saving. A save barrier does not flush the diagnostic
queue, and this log is not crash-safe exactly-once storage.
Version 2 requires the bounded `projectile_numeric_budget_refusals` counter,
which counts only committed AI Wait fallbacks after a numeric-budget refusal;
it exposes no hidden attack operands. The current reader rejects version 1
evidence rather than supplying a missing counter or relabeling historical logs.

Use `scripts/survival_diagnostics.py` to validate the output. Pass its
`expected_final_anchor` argument from an independently read final durable save
or history boundary. A clean file alone establishes only its represented prefix:
a failed writer might leave an earlier valid barrier and omit the later tail.
For whole-run totals, also verify that the first begin anchor matches the known
measurement start; a nonzero begin legitimately measures only a later suffix.
Missing/malformed rows, sequence gaps, duplicate entries, divergent restart
anchors, counter overflow, queue loss and incomplete batches invalidate a sample.
The bounded best-effort writer never blocks or rejects gameplay on diagnostic
failure. Wait for the matching final diagnostic barrier before reading a sample.
Its worker coalesces JSON fragments in a fixed 8 KiB buffer and flushes each
complete record, avoiding one file write per fragment. The 16-record survival
queue remains bounded and nonblocking; slow or failed I/O can still invalidate
evidence. A write or flush failure discards the remaining buffer without retry.

Per-actor fields aggregate every settled segment within one committed entry,
retaining exact total active ticks and the first/last nutrition fractions. They
retain gross actual periodic Health/Stamina/Focus/Mana gains,
living active ticks, total nutrition spend, separate unclamped time and regeneration
demands, combined clipped amount, and before/after nutrition reserve, elapsed
remainder and regeneration remainder. At death the combined clamp has no defined
allocation between the two demands; no component spend is invented. Paid start
and resolution costs, acquired and released unpaid holds, exact consumed item
identities/quantities, direct healing/restoration, nourishment gain and cleared
negative reserve are separate. Cancellation releases unpaid holds and refunds no
paid costs. Food offered/wasted values observe the existing sampled operand once;
other direct Nourish effects may contribute gains without a food offer.

Acquisition, drops, transfers, complete stock ledgers and per-actor action choices
are unavailable in this minimal adapter. Net inventory or resource changes cannot
stand in for those missing gross flows. This instrumentation by itself makes no
claim about Rogue balance, successful earned-HD routes or release latency.

## Current design

- **Append journal.** Each accepted action encodes only its new record and is
  admitted to a bounded queue before publication. One storage worker writes
  atomic SQLite batches outside the engine lock. See
  [background saving](../architecture/persistence.md).
- **Checkpoints.** Periodic snapshots and logical compaction bound the replay
  needed at startup, while all history stays retained. Navigation knowledge is
  pooled by source region. Explored-map storage has separate
  [capacity checks](#explored-map-checkpoint-capacity); pooling alone does not
  establish a size or latency bound. See [checkpoints](../architecture/persistence.md).
- **State sharing.** Command candidates own only decision state, revisions, the
  current branch, and the union of 128 selectable rewind states and 128 raw audit
  states (at most 256 shared boundaries). World collections,
  items, and navigation use copy-on-write ownership. The per-actor tables (AI
  state, navigation and explored maps) and faction hostility are shared whole as
  well as per entry, so copying a game does not visit every actor. The actor,
  AI, mutation-stamp, contribution and preparation tables are split into chunks
  of 32 neighbouring identities, so a write copies the table's chunk handles
  and one chunk rather than every entry. Waits construct no scenes;
  other actions build one scene per observation and reuse it. Region-keyed maps
  split each region into 16-column chunks, so editing a shared map copies one
  chunk and the region's chunk handles rather than the whole region.
- **Explored-map recording.** A creature's map records only what its ordinary
  projection changed. Cells its last projection recorded are neither converted
  nor compared again while the map, World, ground items, the creature's item
  and feature knowledge, the content catalog and the retrieval exit are the same
  allocations as then. Hallucination and cells holding ground items always
  project again. Debug builds check every omitted cell against a full
  projection. In the peaceful-menagerie travel journey this cut server CPU by
  about 13% (median 5.50 s to 4.76 s over nine interleaved runs).
- **Per-observer action work.** Each observer's semantic observation facts
  are shared with the memo rather than copied after every action. Finding the
  actors in an observer's view seeks from one visible region to the next
  instead of stepping through every visible cell. Together these cut server
  CPU in the same journey by about 7% (median 4.04 s to 3.76 s over 21
  interleaved runs); per-action fact capture for every observer remains
  about 14% of server samples, mostly scene and actor classification that the
  per-observer scene caches already skip when an observer's inputs are
  unchanged.
- **Background queries.** The client writes queued Observe, chart and map
  requests before reading arrived messages; both are non-blocking polls. A
  burst of ready outcomes previously kept a queued Observe unsent until its
  deadline expired fatally. Clients now receive the pictures and map pages
  they ask for during travel (about 100 pictures and 110 map pages per
  journey rather than 80 and 45). Serving them raised server CPU in that
  journey by about 14% (median 3.53 s to 4.04 s over 12 interleaved runs with
  the same server binary), since the headless client asks after every visual
  change; the 3D client's picture interval coalesces those requests.
- **Client delivery.** Client updates are validated before mutation without
  copying remembered map memory. ASCII delivers ordered updates through a bounded
  channel, limits event work per frame, and indexes rendering lookups.

Rollback stays inside the authoritative server. There's no speculative client
simulation or long-lived observation cache.

### Data structures and caching

Ordered collections are kept for deterministic behavior and aren't replaced
wholesale. Optimize individual access patterns only after profiling shows
they matter. Cache scenes or observations by authoritative revision only if
construction remains a measured cost. Invalidate caches from explicit change
sets, and test cached results against uncached ones. Speculative presentation
is a possible later experiment, only once durable local p95 meets the target
and remote latency dominates.

## Historical baseline results

The maintainer's Windows baseline (i7-9750H, 16 GiB RAM, NTFS HDD) established
why the engine uses asynchronous append, checkpoints and shared state: synchronous
saving dominated action cost; replay and copied navigation grew with retained
history/discovery. Later changes reduced those costs without weakening recovery.
These are completed design decisions, not pending implementation phases.

Accepted headline cohorts and raw hashes belong in the [ledger](#performance-ledger).
The [original summary](https://github.com/KCall360/thresholds-of-ruin/blob/59f48988f562d89ac9a4130f4df43a2dc2819912/docs/performance-persistence.md#what-each-phase-achieved)
and [September raw archive](https://github.com/KCall360/thresholds-of-ruin/tree/docs-history-2026-09/docs)
preserve figures, workload identities and missing-provenance caveats. Do not
interpret historical fixture improvements as current-build acceptance.

## Health and advancement diagnostic comparison

A Linux release comparison measured the Health/point-ledger implementation
against merged `51ab5f687ab3490f21836d0e329256ebec95c23f`, using the same
combat workload (version 1). Two separate four-round balanced ABBA cohorts used
identical binary hashes and a clean candidate tree
`66aa04bd9d5765b9b008a099acdf23455b6b436f`, before documentation-only reporting.
The VM fingerprint was `c14b64955bd2` (AMD EPYC 9V74, 9 logical CPUs, 9.7 GiB,
Debian 13, kernel 6.18.44); saves used overlay storage with unknown physical
backing. No competing build/test workload was recorded. All 16 benchmark runs
completed and passed their own report validators.

Every timing cell is p50 / p95 / max in milliseconds; n is per side, per cohort.
The second cohort repeats the first rather than replacing it.

| Case / metric | n | First base | First candidate | Repeat base | Repeat candidate |
| --- | ---: | ---: | ---: | ---: | ---: |
| a2-h0 client_apply | 768 | 0.607 / 0.805 / 2.947 | 0.598 / 0.794 / 2.618 | 0.601 / 0.794 / 2.652 | 0.598 / 0.811 / 1.862 |
| a2-h0 client_draw | 768 | 0.364 / 0.499 / 2.001 | 0.360 / 0.513 / 0.920 | 0.360 / 0.514 / 2.963 | 0.357 / 0.482 / 1.489 |
| a2-h0 command | 768 | 0.410 / 0.573 / 2.549 | 0.402 / 0.559 / 0.779 | 0.393 / 0.548 / 2.421 | 0.400 / 0.523 / 1.055 |
| a2-h0 decision | 768 | 0.001 / 0.641 / 2.707 | 0.001 / 0.666 / 1.573 | 0.001 / 0.673 / 1.681 | 0.001 / 0.642 / 1.127 |
| a2-h0 resume | 12 | 27.303 / 33.267 / 33.267 | 25.770 / 34.741 / 34.741 | 26.462 / 36.228 / 36.228 | 25.771 / 31.041 / 31.041 |
| a2-h0 save | 12 | 1.215 / 1.437 / 1.437 | 1.162 / 1.255 / 1.255 | 1.218 / 1.507 / 1.507 | 1.210 / 1.788 / 1.788 |
| a8-h1000 client_apply | 660 | 0.736 / 0.995 / 4.221 | 0.715 / 0.986 / 2.980 | 0.744 / 1.091 / 4.041 | 0.715 / 0.915 / 5.939 |
| a8-h1000 client_draw | 660 | 0.675 / 0.929 / 3.352 | 0.650 / 0.888 / 2.177 | 0.690 / 0.973 / 3.580 | 0.646 / 0.844 / 2.149 |
| a8-h1000 command | 768 | 1.118 / 1.639 / 7.072 | 1.093 / 1.551 / 5.107 | 1.125 / 1.791 / 3.710 | 1.106 / 1.509 / 2.781 |
| a8-h1000 decision | 768 | 0.001 / 0.591 / 1.784 | 0.001 / 0.591 / 0.806 | 0.001 / 0.608 / 1.193 | 0.001 / 0.594 / 0.974 |
| a8-h1000 resume | 12 | 192.799 / 219.753 / 219.753 | 202.773 / 226.991 / 226.991 | 202.088 / 220.081 / 220.081 | 200.916 / 233.263 / 233.263 |
| a8-h1000 save | 12 | 34.526 / 36.308 / 36.308 | 35.657 / 47.717 / 47.717 | 35.681 / 41.962 / 41.962 | 35.064 / 39.943 / 39.943 |

Per-round count sums were unchanged for body cells, scenes and navigation
refreshes: respectively 7119 / 762 / 0 for `a2-h0`, and 408129 / 32028 / 36
for `a8-h1000`. Disclosed bytes increased by 297 in both cases (294969 to
295266; 299607 to 299904). Small-history saved bytes remained 380928.
Large-history saved bytes increased from 7753728 to a varying
7778304–7786496; the page-sized variation is retained in both cohorts.

The first large-history save tail increased 31.4%, from 36.308 to 47.717 ms,
but the repeat decreased 4.8%, from 41.962 to 39.943 ms. Its median moved
+3.3% and −1.7%. Large-history resume p95 increased 3.3% and 6.0%; its
median moved +5.2% and −0.6%. Twelve save/resume observations per side per
cohort do not establish a stable tail regression, an improvement, or neutrality.
The retained first tail and size increases are costs to watch. These combat
fixtures do not close the separate exploration-replay or native-client tail
problems below, and do not measure maximum diagnostic-ledger projection.

Reproduce each cohort with `python scripts/perf_compare.py 51ab5f6
--case combat:a2-h0 --case combat:a8-h1000 --rounds 4 --order balanced`,
using a fresh output directory and matching release sources. Both complete
comparison bundles are retained locally; they have not been uploaded as
accepted performance-ledger headlines. Do not compare this VM with historical
Windows timings as though they shared a machine/storage fingerprint.

## Public-plan observation regression checkpoint

A provisional October 13, 2026 release comparison used owner-advancement tree
`070ca39e3b65a63a7501ca16df32bee0560e2e7f` and public-plan tree
`a6f9d55c0defccbd3978f5ecec83b2ee3598af8c` on the same cloud VM described above
(fingerprint `c14b64955bd2`, Rust 1.99.0, overlay storage). Three balanced rounds
and five latency cycles produced 18 successful, validated invocations, with no
competing build or test runtime. Values below are p50/p95/maximum milliseconds;
`n` is per side.

| Case / metric | n | Baseline | Public-plan head |
|---|---:|---:|---:|
| r8-a1-h100-memory authoritative | 915 | 0.566/0.820/2.731 | 0.564/0.855/2.350 |
| r64-a8-h100-memory authoritative | 7500 | 0.032/2.150/15.875 | 0.031/2.121/12.621 |
| r8-a1-h100-memory restart | 3 | 144.841/145.310/145.310 | 141.847/174.225/174.225 |
| r64-a8-h100-memory restart | 3 | 1191.900/1224.949/1224.949 | 1154.364/1253.496/1253.496 |
| combat a8-h0 command | 576 | 1.262/1.920/4.781 | 1.111/1.539/3.637 |
| combat a8-h1000 command | 576 | 1.156/1.744/3.303 | 1.139/1.732/7.804 |
| combat a8-h1000 save | 9 | 39.821/48.189/48.189 | 39.156/45.693/45.693 |
| combat a8-h1000 resume | 9 | 225.744/282.163/282.163 | 224.715/244.769/244.769 |

Latency operation and byte counts were unchanged. Combat body-cell, scene and
navigation counts were unchanged; disclosed bytes increased by 57 per displayed
case (302310 to 302367 and 301359 to 301416). Small-history saves remained
393216 bytes. Large-history save sizes varied within each side: baseline
8146944–8151040 and head 8187904–8192000 bytes. Retain that footprint increase,
the small-workload restart tail and the large-history command maximum; this
small cohort establishes neither a stable speedup nor performance neutrality.

The latency fixtures use plain actors and exercise no-event observation, wire
and replay paths. Combat exercises real, already-known basic-attack disclosure,
not newly learned identities or paid public-plan capture. These measurements do
not establish the latency of paid capture, retained-record replacement, Readied
consumption or unknown-ability assimilation. Their functional and bounded-work
checks remain separate. All combat dimensions execute even when only these two
case summaries are selected.

Reproduce with `python scripts/perf_compare.py b4fe95b0b9b0 --case
r8-a1-h100-memory --case r64-a8-h100-memory --case combat:a8-h0 --case
combat:a8-h1000 --rounds 3 --cycles 5 --order balanced` on the matching sources.
Raw samples remain local; there is no accepted performance-ledger headline or
public raw-evidence URL, and these results do not close the outstanding targets.

## Earned-growth regression checkpoint

A provisional October 14, 2026 release comparison used public-plan tree
`a96d8df9384100c83309cf66e4e294340198926e` and earned-growth tree
`a6519527f7d8c11fa05c2946940b80c4acd34a68` on the same cloud VM described above
(fingerprint `c14b64955bd2`, Rust 1.99.0, overlay storage). Three balanced rounds
and five latency cycles produced 18 successful, validated invocations, with no
competing build or test runtime. Values below are p50/p95/maximum milliseconds;
`n` is per side. Latency uses `command_call`; combat uses `command_ms`.

| Case / metric | n | Public-plan baseline | Earned-growth head |
|---|---:|---:|---:|
| r8-a1-h100-memory / command | 945 | 0.551/0.862/2.762 | 0.559/0.888/2.723 |
| r64-a8-h100-memory / command | 7530 | 0.032/2.100/17.135 | 0.032/2.068/15.304 |
| a8-h0 / command | 576 | 1.121/1.576/6.492 | 1.092/1.509/3.469 |
| a8-h1000 / command | 576 | 1.128/1.660/4.778 | 1.136/1.762/4.603 |

All reported operation and byte counts were unchanged except physical save size
in combat a8-h1000: baseline files ranged from 8,183,808 to 8,192,000 bytes,
while head files were 8,269,824 bytes. Retain that footprint increase and the
mixed timing changes; this small cohort establishes neither a stable speedup
nor performance neutrality. All combat dimensions execute even when only these
two case summaries are selected.

The latency fixtures use plain actors, and the combat fixture uses high-Health,
nonfatal basic attacks. These measurements exercise no-growth scheduling,
observation, transport and recovery paths. They do not measure fatal XP awards,
automatic HD growth, drain/restoration, poison or pushed-fall attribution, and do
not establish leveling pace or gameplay balance. Focused functional coverage of
those implemented paths remains separate.

Reproduce with `python scripts/perf_compare.py 359092785ccf --case
r8-a1-h100-memory --case r64-a8-h100-memory --case combat:a8-h0 --case
combat:a8-h1000 --rounds 3 --cycles 5 --order balanced` on the matching sources.
Raw samples remain local; there is no accepted performance-ledger headline or
public raw-evidence URL, and these results do not close the outstanding targets.

## Open work

Remaining performance closure requires evidence for:

- **Pre-checkpoint exploration recovery.** During the compact Rogue migration,
  one debug VM diagnostic replayed 493 ordinary moves (986 post-initial journal
  entries) with no checkpoint. Recovery reproduced the exact saved state but
  took 16.2 s, including 16.0 s in replay, exceeding the ordinary process test's
  15 s startup bound. The default checkpoint request interval is 1,024 entries,
  followed by asynchronous persistence; it bounds entry cadence, not recovery
  wall time. A later debug marker-floor acceptance trace had 990 post-initial
  entries (991 journal rows, 719,733 frame bytes), entered replay 169.7 ms after
  startup, and did not complete within the same 15 s deadline. That timeout is
  not a measurement of completed recovery. Neither diagnostic is a release
  comparison or a resolved performance result. Long floor-activation and Rogue
  play acceptance uses checkpoint interval 64; short cases still exercise
  journal-only recovery, and source-free entry also exercises a journal tail
  after a real checkpoint. This is test workload policy, not a production-default
  change or a timeout fix; the deadlines are unchanged.
- **Client timing tails.** Rare end-to-end delays up to 2.9 s were recorded in
  native-client runs. Investigation located some of them in diagnostic calls:
  a 633 ms request-diagnostic write and a 442 ms stdout write, while server
  handlers stayed short. One 197 ms stall is inside the native presentation and
  pacing call itself. Next step: capture thread-scheduling and blocked-write
  evidence around these stalls. (A Windows Performance Recorder kernel trace was
  refused by system policy, `0xc5585011`, so a different method or machine is
  needed.)
- **Longer eight-client workload.** Two three-cycle attempts failed: one hit the
  diagnostic log cap, the other a snapshot-readiness timeout with a 27 s headless
  ready-report call. They stand as failures until that workload passes; shorter
  successes don't replace them.
- **Historical acknowledgement and presentation tails** (182–772 ms, recorded
  during Phases D and E) didn't recur in later runs, but not reproducing them
  doesn't make them fixed.
- **Historical eight-actor combat** p95 was about 11.7 ms, above the 8 ms target.
  In that measurement, building before-and-after observations cost about 5 ms per
  command. See [original combat evidence](https://github.com/KCall360/thresholds-of-ruin/blob/59f48988f562d89ac9a4130f4df43a2dc2819912/docs/dungeon.md#performance).
- **Historical dense falling physics** (8 actors, 128 moving items) p95 was about
  22.5 ms. Later lighting-era measurements below improved dense-falling action
  latency, but those distinct cohorts do not erase unexplained storage tails.
  See [original physics evidence](https://github.com/KCall360/thresholds-of-ruin/blob/59f48988f562d89ac9a4130f4df43a2dc2819912/docs/physics.md#performance).
- **Isolated save tails in the 3s physics comparison.** Two static cases each
  had one slow save among nine samples (p95 0.72 and 0.76 s). Their cause remains
  unexplained; scene caches are not persisted. Keep these as unresolved evidence,
  not a claim of a reproducible sight regression or a fixed storage problem. See
  the [recorded sight comparison](https://github.com/KCall360/thresholds-of-ruin/blob/59f48988f562d89ac9a4130f4df43a2dc2819912/docs/sight-3d.md#reference-implementation-findings).

Remaining scaling work (still measured, never an excuse for regression in the
historical diagnostic 8–256-region, 100–10,000-action envelope; authored packages
and streamed worlds have their own limits):

- startup cost that is linear in retained history (frame validation, history
  loading, receipt rebuilding);
- actor-count scaling of non-wait observations; item, place, and history query
  indexes; large travel searches;
- connection-lifetime client map memory and moving-chart work;
- synchronous optional diagnostic I/O;
- hardware power-loss qualification and allocation profiling.

## Completion criteria

Performance closure requires:

- ordinary acknowledgements follow queue admission, and explicit-save
  acknowledgements follow a committed batch covering the captured prefix;
- interrupted writes recover the last valid committed boundary without duplicate
  execution or disclosure inconsistency;
- append and checkpoint growth are bounded and restart replay is measured;
- latency doesn't materially grow across the history and dungeon-size matrix;
- rewind, retained branches, annotations, request retry, save locking, and wizard
  marking keep their behavior;
- the historical and current timing tails are explained and resolved;
- Windows and Linux pass unit, integration, protocol, release, and actual-client
  process tests; and
- actual text and ASCII clients stay responsive during saving and checkpointing.

Process-restart tests don't establish hardware power-loss durability; that
remains outside these criteria.

## Before-and-after comparisons

Use `scripts/perf_compare.py` for the targeted release comparison each
latency-sensitive change needs:

```sh
python scripts/perf_compare.py main --case r8-a1-h100-memory --case r64-a8-h100-memory
python scripts/perf_compare.py main --case combat:a8-h1000 --rounds 4
python scripts/perf_compare.py main --case r8-a8-h100-durable --temp-dir F:/tor-perf-tmp -- --save-target-ms 10
```

The script checks out the base ref in a Git worktree, builds the release
benchmark examples there and in the working tree, and copies both binaries
into a new run directory, recording their SHA-256 hashes. It then runs them
interleaved on this machine: base, head, base, head, for `--rounds` pairs
(default three). Each run is validated by the report validator from its own
tree. Failed or rejected runs are kept, excluded from the tables, and make the
script exit nonzero.

Use `--order balanced` to reverse each pair on even rounds, or
`--order head-first` for every pair, when investigating order-dependent disk or
warm-up effects. These options preserve workload and sample coverage; the
comparison records the selected order. Keep failed comparisons as evidence.
Use an even number of balanced rounds to give both binaries equal coverage in
each position.

The baseline always builds into its own worktree's `target` directory. The head
uses `CARGO_TARGET_DIR` when set, resolved relative to the head worktree, or its
local `target` directory otherwise. Both directories are passed explicitly to
Cargo, checked for overlap, and recorded in the comparison. Binary snapshots
come from these same directories; the baseline cannot inherit the head's cache.

Workload definitions may select a Cargo manifest relative to each compared tree;
the default remains `Cargo.toml`. This supports isolated workspaces such as the 3D
client without moving their dependencies into the core workspace. Build groups
include both manifest and package, and comparison metadata records the manifest.
Example executable names must have one build owner across the selected workloads,
including `--no-build` runs, so snapshots cannot silently refer to an overwritten
binary. The `models` workload uses `crates/client-3d/Cargo.toml` and the `model_bench`
example, validated by `scripts/model_performance_report.py`. It measures cold and
cached CPU construction for three fixed compositions (Human/Sylvan/plate,
Nymph/Royal Princess/cloak, Mage/native/boots), three samples each. Counts cover
entities and CPU mesh-buffer storage, including additional instance-owned meshes.
The current workload additionally records a 30-frame jump at 50 Hz after two untimed
initialization updates. Each timing runs the review renderer's shared pose,
transform-propagation and soft-body schedule; hair/cloth fitting is included in
pose advancement. The validator requires actual pose changes and a complete,
finite timing sequence. These are CPU schedule durations, not total application
frame time, total process memory, GPU work or displayed frames.
The optional latest-frame profile separates pose/joints, robe fitting, drape
updates and hair/contact fitting. These phases are contained within each update;
scheduling, transform propagation and soft-body work remain outside those phase
totals. Ordinary rendering does not enable these timers or retain profile history.
Both compared revisions must contain the same versioned workload and validator;
a missing baseline producer is not permission to compare different workloads.

### Local targeted model diagnostics

The existing `model_bench` workload remains unchanged. Two separate examples
make narrower authoring and construction investigations reproducible:

- `model_bench_targeted`, validated by `scripts/model_targeted_report.py`, uses
  explicit build and motion recipes rather than changing the legacy matrix.
- `model_bench_equipment`, validated by `scripts/model_equipment_report.py`,
  measures complete human compositions with helmet, gloves or footwear. Each
  recipe emits three samples of cold/warm construction and pose updates.
- `model_profile_equipment` instruments the equipment workload for attribution.
  Profiling markers bound cached component builds and SDF stages; these timings
  are diagnostic and must not be mixed with uninstrumented comparisons.

These are local CPU diagnostics, not hosted benchmark jobs, GPU/frame-time
measurements or isolated accessory rankings (the underlying bodies differ).
Keep counts and recipe identities identical across comparisons. Current model
parameter modules centralize footwear, glove, crown, feather and shirt-neckline
settings without adding a player-facing customization interface.

Lazy SDF uniform-cell classification preserves the original `> 0` / `<= 0`
predicate, including signed zero and NaN behavior. Local optimized-development
paired equipment samples suggested lower cold construction cost; this is not a
release, Android, GPU or representative-world performance claim. Warm timings
were inconclusive. No rendering or collision tolerance is reduced.

A case is either a `latency_bench` case name (`--cycles` sets its cycle count,
default five) or `WORKLOAD[:GROUP]` for `active-mobs`, `combat`, `physics`, `items`,
`client`, `places`, or `models`. The `latency_bench` region streaming cases, `stream-r16-memory`,
`stream-r16-durable`, `stream-r256-memory` and `stream-r256-durable` (workload
`streaming-v1`), run only when selected by name; see
[region streaming performance](../architecture/streaming.md#performance). Matrix workloads always run their complete matrix, because their
validators require it; the group only selects what's displayed. Arguments after
`--` go to every benchmark invocation, and validator flags such as `--phase-d`
or `--narration` are passed through to the validators.

The output shows, for each case, pooled n/p50/p95/max per timing metric, the
range of per-round p95 values (a quick read on run-to-run noise), and the
operation and byte counts side by side. Counts should be identical across
rounds; any that vary are marked. A warning is printed if the base and head
workload versions differ, since their timings aren't comparable.

- Saves go to a temporary directory inside the run directory unless
  `--temp-dir` selects a volume. Choose it deliberately; the machine
  fingerprint records the storage type of that volume. The selected directory
  is a parent: each comparison creates and cleans only its own child, including
  after failure or interruption. Existing files in the parent remain untouched.
- The script refuses to start measuring while `cargo` or `rustc` processes are
  running. `--allow-competing` overrides this and is recorded.
- `--no-build` reuses binaries from those selected targets. Use it only after
  building the matching source revisions. Don't edit Rust inputs while a build
  is running.
- Run directories and base worktrees live in the gitignored `.local` directory.
  Remove old worktrees with `git worktree remove`.

Each run directory holds `comparison.json` (machine fingerprint, commits,
binary hashes, commands, every run's exit and validation status, and the pooled
results) and a `.tar.gz` bundle of it with the compressed raw samples and logs.
Record the cases, sample counts, percentiles, counts, and limitations with the
change, as the [testing policy](testing.md#targeted-checks-for-each-change)
requires.

## Performance ledger

[`perf/ledger.jsonl`](../../perf/ledger.jsonl) is a small committed history of
accepted headline measurements, one JSON line per case and metric. Each line
records the date, commit and dirty flag, workload name and version, case,
metric, a machine fingerprint (CPU, logical CPUs, RAM, OS build, and the
storage type, filesystem, model, and bus of the save volume, plus a short hash
of those fields), the build profile, n, p50/p95/max, key operation and byte
counts, and the URL and SHA-256 of the raw data.

Compare timings only between lines with the same machine fingerprint, build
profile, and workload version. Counts are deterministic and comparable across
machines. `python scripts/perf_ledger.py fingerprint --path DIR` prints this
machine's record for the volume holding `DIR`.

On Linux, storage metadata uses `lsblk` JSON output (util-linux 2.27 or newer)
to preserve missing transport fields and multiword device models. Older versions
without JSON support, unavailable commands, or invalid device output produce
`unknown` storage metadata rather than guessing column boundaries. This fallback
or a correction to previously misparsed metadata can change future fingerprints.
Keep historical records intact and do not combine timing series with different
fingerprints. Windows storage probing and the machine-record schema are unchanged.

The ledger is seeded with the headline cases whose raw samples are preserved in
the [`docs-history-2026-09` archive](https://github.com/KCall360/thresholds-of-ruin/tree/docs-history-2026-09/docs/measurements):
Phase B, C, and D at 256 regions, 8 actors, and 10,000 actions; the Phase E
client workload; the journal-only saved 256-region discovery; and the action
foundation refactor. Their notes say which machine details the archive
didn't record. The item, place, and scenario sets aren't seeded, because
their archived data doesn't identify the measured commit or their raw samples
weren't kept.

Add a line only for an accepted headline result, in the same change as the
finding it supports:

```sh
python scripts/perf_ledger.py add --comparison RUN/comparison.json --unit latency:r64-a8-h100-memory \
  --group r64-a8-h100-memory --metric authoritative_total \
  --raw-url https://github.com/KCall360/thresholds-of-ruin/releases/download/TAG/BUNDLE
```

`add` takes the head side by default (`--side base` for the reference), omits
counts that varied between rounds, and refuses entries that fail the format
check. `python scripts/perf_ledger.py check` validates the file, and the Python
suite runs the same check. The check covers format only; it never applies
timing thresholds.

## Publishing raw measurements

Raw samples don't go in Git. Each measurement set is published as the bundle
from its run directory, attached to its own GitHub release, and the ledger
links to it. **Ask the maintainer before creating a release or uploading
anything.** Once approved:

1. Make sure the measured head commit has been pushed. The release tag points
   at it.
2. Create one release per measurement set, named
   `perf-YYYY-MM-DD-<short-description>`, marked as a pre-release so it's never
   shown as the latest game release. The notes list the cases, commands,
   machine fingerprint, whether the tree was dirty, and limitations.

   ```sh
   gh release create perf-2026-10-01-combat-observations --target COMMIT --prerelease \
     --title "Performance: combat observations" --notes-file NOTES.md RUN/BUNDLE.tar.gz
   ```

3. Download the asset again and check that its SHA-256 matches the local
   bundle.
4. Add ledger lines with `perf_ledger.py add --raw-url` pointing at the release
   asset, and commit them with the change.

## Shared deterministic fixture and trace

The versioned specification is
[`performance-v2.json`](../../crates/server/fixtures/performance-v2.json). Version 2
adds explicit item identity keys to the five diagnostic markers; geometry, actions,
counts and timing remain identical to the retained version 1 fixture. The actual
server constructor, Rust benchmark/test orchestration, and Python headless driver
consume this file. Simulation remains free of clocks, filesystem and client code.
No wizard setup or hidden-state client access is needed for this fixture.

`tor-server --regions 1..=256 --actors 1..=8` selects the diagnostic fixture.
Without `--regions`, new games use an authored scenario package. Existing
saves retain their scenario. One requested region is exactly one region; invalid
counts and unsupported fixture versions fail. Every room has comparable 9x9x2
local geometry, an occluder, a wall with a closed door, explicit up/down links,
ordinary joins, and a rotated upper-level join. Every door placement is checked.

The primary trace returns actor 1 to its starting cell with the door closed.
Other actors take scheduled turns; actor 2 moves into and out of LOS while the
remaining actors wait. The live demo advances into another region between
cycles. A separate benchmark traversal discovers every region, so stationary
local cycles are not evidence of flat scaling with accumulated map knowledge.

| Label | Verified behavior |
| --- | --- |
| `wait_same_region` | Accepted wait, unchanged geometry, scheduler/tick progression |
| `move_same_region` | Cardinal and diagonal displacement to the disclosed destination; 100/142 tick costs |
| `cross_region_boundary` | Forward and reverse crossings, authoritative region change, disclosed offsets |
| `cross_boundary_with_los_change` | Rotated crossing reveals/hides named entities and specified cells; reverse traversal restores the scene |
| `move_near_obstacle` | Routing around the occluder reveals a named marker |
| `open_or_close_door` | Both transitions affect disclosure; actor passes through the opened door |
| `change_elevation` | Explicit up/down passages change the observed scene |
| `multi_actor_visibility_change` | Scheduled movement enters/leaves actor 1's LOS and changes its revision |
| `blocked_obstacle`, `blocked_door` | Deliberate rejection, unchanged state/tick/history; excluded from successful mixed totals |

The shared assertions reject unexpected blocked actions. Client driving resolves
door IDs and destination cell keys from current observations and respects
readiness, branch and revision. The Phase A tests exposed and corrected missing
readiness revision changes during same-tick multi-actor handoffs. Readiness is now
part of revision comparison; these handoffs are delivered to real clients.

## Measurement boundaries and reproduction

Run the full release matrix and validate exact ordered coverage:

```sh
cargo run --release -p tor-server --example latency_bench --locked -- --cycles 5 > samples.jsonl
python scripts/performance_report.py samples.jsonl --summary summaries.jsonl
```

Select the intended local save volume explicitly when collecting a baseline.
The example uses the process's temporary directory; on Windows set `TMP` and
`TEMP` for that invocation to a directory on the selected drive. Record the
volume, filesystem, device and free space with the run. A nearly full unrelated
system volume is not representative of a project saved on another drive.

The matrix combines 1/8/64/256 regions, 1/8 actors, 0/100/1,000/10,000 retained
starting actions, and memory/durable modes: 64 cases. `--quick --cycles 1` selects
16 small cases plus short discovery traces; validate with `--quick`. Boundary
workloads are explicitly inapplicable at one region, and multi-actor workloads
at one actor. Exact actor/action ordering follows the fixture and scheduler;
the independent report validator checks counts, history growth and byte totals.

Each command retains individual phase samples. Output includes mean, nearest-rank
p50/p95, maximum and sample count for every label and the successful mixed trace.
The raw records contain the ordered action, actor, expected result, phase timings,
operation counts, start/end history length, rewind count and client memory size.
Case metadata records seed, trace version, commit, dirty working-tree flag,
platform, architecture, build profile, storage mode, cycles and warmup (currently
zero). Small per-label sample counts remain visible and limit tail conclusions.

Observation diagnostics declare `wire_profile_version: 2` independently of the
engine profile and action trace versions. `wire_encoding` times the shared server
response encoder: candidate construction, complete-envelope size counting and
serialization of the selected response. `wire_decoding` times shared bounded
typed decoding of that response. Client application and rendering retain separate
intervals. These measurements occur after the authoritative command interval and
exclude socket transmission, session scheduling and semantic validation.

Each command sample includes `observation_wire`, either null when no observation
was sent or the full/selected complete response byte counts and selection kind.
The wire summary includes the `ServerMessage` envelope and is checked against
those samples, including exact totals and nearest-rank percentiles. Earlier
unversioned diagnostics timed candidate construction as `delta_encoding` and
counted full state/selected update DTOs without their response envelopes. The
comparison tool keeps those historical byte metrics under distinct legacy names;
they cannot establish a like-for-like change in complete-message sizes or CPU cost.

The latency diagnostic also reports `command_call`, covering the complete trusted
driver call including fresh wire-target resolution, and `disclosure_projection`,
covering the subsequent `Engine::state` call including opaque-reference derivation.
These are separate boundaries: projection is outside command execution, and
`command_call` overlaps its internal engine phases. Do not sum overlapping timers
or interpret these trusted-driver measurements as end-to-end queued client latency.
The comparator retains these fields when present; older reports are not treated
as having measured them. Comparisons need identical timer boundaries on both sides.

Top-level measured command phases are exclusive: candidate capture, checkpoint capture, simulation,
navigation refresh, revision-view perception, revision comparison, rewind
snapshot, serialization, underlying write/flush, file sync, replacement, and
publication and region transition. Simulation's internal door perception belongs to simulation;
navigation's scene work belongs to navigation. These nested calls are counted
at their actual simulation call sites, without adding their time twice.
`unattributed` accounts for the rest of total authoritative command latency.

Profiled commands also report a nested `region_acquisition` object. Its
`fallback_reads` and `fallback_builds` count successful synchronous acquisitions;
`prepared_reads` and `prepared_builds` count acquisitions already completed by
the preloader. Resident record-cache hits are excluded. The two read counts sum
to `region_records_read`, the two build counts sum to `regions_built`, and the
prepared counts sum to `regions_prepared`. Prepared counts depend on thread
timing; the complete read/build counts retain their deterministic work contracts.

`fallback_read` and `fallback_build` durations measure synchronous acquisition,
including decoding or package construction, within region-transition time. The
benchmark emits corresponding `region_fallback_read` and `region_fallback_build`
timing summaries. These are nested diagnostics, so adding them to the top-level
phase sum would count time twice. Zero-work commands have zero fallback time;
failed commands do not return a successful command profile. Ordinary unprofiled
commands do not enable the additional acquisition clocks. Streaming metadata
declares `region_acquisition_version`; its validator rejects missing, inconsistent
or negative counts, invalid durations and nested times exceeding transition time.

Command timing measures record encoding and queue admission in
`serialization`. Command-path write/flush, sync, and replacement counts are zero;
those phases remain in the schema from the original synchronous writer. Worker `save_status` reports accepted/durable sequences, pending
bytes/age, batches, application bytes committed, and last batch duration.
Checkpoint diagnostics add the selected sequence, count, encoded size and encoding
time. Restart diagnostics separate loaded history records from simulated tail
records. `--checkpoint-interval` selects the capture interval; zero supplies a
matched full-replay baseline. These
bytes are not SQLite physical I/O. Final flush is outside action timing and
reported separately. Candidate capture now copies decision state with shared
world/item/navigation ownership, without copying history or receipts.
Allocation counts are omitted because no low-impact allocator instrumentation
is established under the workspace's unsafe-code prohibition.

Client application uses a persistent actor-1 observer, sequential updates, and
growing remembered cells. Harness update construction is outside the timer;
there is no harness-owned client clone inside it. Rendering measures the real
ASCII canvas. Updates are applied only when the production server would publish
a changed revision. Client and rendering timings are separate from authoritative
command latency and must not be summed as if they were server phases.

Fixture history setup is outside timing. It is restricted to detached engines;
ordinary wait records, receipts, scheduler state, navigation, and every retained
rewind boundary are checked against normal execution. Setup may omit redundant
wait perception and snapshots that would immediately be evicted. Attaching a
fixture acquires the save lock and persists it before timed commands. Diagnostic
saves also acquire the lock, including attempts to overwrite an active save.

Every matrix case records final save size and normal restart/replay time, which
includes strict frame validation and checkpoint-tail replay; startup does not rewrite the archive. Replay is not replaced with the
fixture seeding shortcut. The report validates disclosed state after restart.
Raw samples must be retained with the source/build that produced them; see
[publishing raw measurements](#publishing-raw-measurements).

## Observable 256-region run

```sh
cargo build --workspace --bins --locked
python scripts/performance_driver.py --regions 256 --cycles 3 --pace-ms 250
```

Use `--bin-dir target/release` after explicitly building the release binaries for
optimized actual-client measurements. `--output` selects a new directory and
refuses reuse. `--stay-open` leaves the spectator window open after completion;
closing it or a startup failure cleans up owned server/headless processes.
Prior saves are retained. Logs, samples, a final presented framebuffer and result
metadata are kept alongside each fresh save. Failures remain visible in logs and
the desktop wrapper surfaces launch errors.

The driver confirms a presented, server-enforced spectator frame before starting
player actions. Each headless admission response and error is checked, followed
by the matching intention execution update before checking effects. It awaits the
matching spectator state after accepted actor-1 actions. Paced runs publish
actor-visible progress annotations outside action timing; their additional saves
make the demonstration distinct from throughput measurements. Spectator and
player credentials remain separate, ephemeral, and out of version control.

`request_to_ack_ms` and `request_to_presentation_ms` are observed at the driver:
they include transport, native client processing and diagnostic JSON reporting
(and framebuffer capture on the presentation path). They are not wire-only or
GPU timestamps. For queued gameplay, acknowledgement measures admission rather
than simulation execution, so acknowledgement timings across that protocol change
do not measure the same endpoint. The historical `request_to_ready_ms` name now
measures receipt of the matching execution update; immediate operations still
finish at their ready response. It does not include a later attack impact after
wind-up has begun. Spectator presentation follows the state checked after execution.
Pacing, snapshot requests and progress annotations are outside these intervals.

For a workload that can advance without another driver command, use
`JsonProcess.send(..., wait_for_completion=True)` to wait through a multi-stage
intention. The driver's `action_timing` record has its own `version: 1` and the
admitted intention, actor, and branch. Its reader-arrival timestamps distinguish
admission, first execution, the matching `resolved`, `failed`, `cancelled`, or
`suspended` outcome, and the subsequent fresh readiness context. Report successful
and unsuccessful outcomes separately; an action still at `started` has no outcome
sample. Immediate requests have no intention timing record. Copy the record before
sending another request, which replaces it.

The default `send` endpoint and historical `request_to_ready_ms` stay unchanged.
Completion waiting is opt-in: a workload with several controlled actors must keep
driving the other actors instead of blocking their turns while waiting for one
actor. The actual-process timing regression covers an attack through its final
authoritative effect and proves that the returned context accepts the next command.


## Stable tests and verification

Rust tests cover exact world sizes, ordinary and rotated joins, LOS, stairs,
door passage, blocked attempts, multi-actor handoff/disclosure, mixed replay,
seed equivalence, save-lock ownership, phase exclusivity, actual bytes and
bounded rewind. Python tests exercise the real headless/ASCII trace and eight
scheduled clients, and check the independent scheduler/report oracle. Ordinary
CI uses an eight-region process case; set `TOR_PERFORMANCE_REGIONS=256` and
`TOR_PERFORMANCE_CYCLES=3` for the complete large demonstration.

Run the workspace checks in [development practices](../../CONTRIBUTING.md), in debug
and release. Windows native mouse tests require an interactive desktop; sandbox
API denial is an environment failure and must be reported or rerun with desktop
access, never silently skipped. Windows/Linux CI is required before merging.

The [background-saving guide](../architecture/persistence.md) describes current storage
and recovery tests. Process tests do not prove hardware power-loss behavior. Checkpoints and logical compaction are covered by the current recovery tests.

## Focused Phase B run

```powershell
cargo run --release --locked -p tor-server --example latency_bench -- --phase-b --cycles 5 --save-target-ms 10 --save-max-ms 50 --save-idle-ms 1 > phase-b.jsonl
```

This selects eight-region cases at 100/10,000 actions and one/eight actors,
matched memory cases, and one 256-region/eight-actor/10,000-action saved case.
The short policy deliberately exercises saves during the mixed workload.
Production defaults remain configurable and are listed in
[background saving](../architecture/persistence.md). Use the current raw schema when
interpreting asynchronous worker metrics; the Phase A report's physical I/O
counts are not interchangeable with application journal bytes.

## Focused checkpoint run

```sh
cargo run --release --locked -p tor-server --example latency_bench -- --phase-c --cycles 3 --save-target-ms 10 --save-max-ms 50 --save-idle-ms 1 --checkpoint-interval 1024 > phase-c.jsonl
python scripts/performance_report.py phase-c.jsonl --phase-c
```

This runs the four saved eight-region cases (one/eight actors, 100/10,000
retained actions) and the 256-region, eight-actor, 10,000-action case. Run it with
`--checkpoint-interval 0` as well, using identical workloads and save timing, to
compare against full replay. The report covers capture cost, worker encoding size
and time, command p50/p95/maximum, and restart loaded/replayed record counts. Add
`--case NAME` to either command for a single case.

## Focused Phase D and growing discovery

```sh
cargo run --release --locked -p tor-server --example latency_bench -- --phase-d --cycles 3 --save-target-ms 10 --save-max-ms 50 --save-idle-ms 1 > phase-d.jsonl
python scripts/performance_report.py phase-d.jsonl --phase-d
```

This runs the nine Phase B scale cases and complete traversal of eight and 256
regions. `--discovery-only` runs just those two traversals; pass the same flag to
the report. `--case NAME` still selects one mixed case. Discovery keeps every
received cell in the same client observer and grows authoritative navigation.
The original fixture version 1 and action ordering are unchanged. Profiling schema
version 2 adds contracts for zero observation/scene work on waits and separate
bounds on fresh observations and scene computations on other actions. Cached
scene projections can support fresh disclosure without another scene computation.
Retained version-1 profiling remains valid.
Do not interpret a mixed median dominated by scheduled waits as movement latency;
retain per-label distributions and individual tails.

## Client workloads

```sh
cargo run --release --locked -p tor-client-ascii --example client_bench > client.jsonl
python scripts/client_performance_report.py client.jsonl
python scripts/performance_driver.py --bin-dir target/release --output target/client-capture --regions 256 --actors 8 --cycles 1 --pace-ms 0
python scripts/performance_driver.py --bin-dir target/release --output target/client-no-capture --regions 256 --actors 8 --cycles 1 --pace-ms 0 --no-capture
```

The current separate client workload version 3 presents 64/20,956 disclosed
cells and retains at most 12,474 appearance records. Its fixed 49-by-25 plane
geometry populates z=0 upward, so the normal -2..3 viewport contains exactly
64/4,900 chart cells. The fixture keeps 64 current cells, bursts of 1/64 updates
and 20 samples per combination (80 total), applying each burst before one draw.
Setup and count inspection are outside timing; update cloning and validation are
included. This stationary synthetic workload does not measure authoritative
exploration or reconnect cost. Historical versions 1/2 retain their original
connection-cache counts in the validator and are not relabeled as current results.

For semantic narration, run `cargo run --release --locked -p tor-client-ascii
--example client_bench -- --narration` and validate with
`python scripts/client_performance_report.py FILE --narration`. This selects
version 4 with actor and door sight changes; omitting the flag selects version 3.
Version identity remains part of matched comparisons. See
[narration and stream recovery](../architecture/clients.md).

For immutable observation ownership, run `cargo run --release --locked -p
tor-client-ascii --example client_bench -- --ownership` and validate with
`python scripts/client_performance_report.py FILE --ownership`. This diagnostic
pairs deep state copies with shared handles for 64/4,096/20,956 disclosed cells
and 1/8/32 readers, alternating method order over 100 samples per combination
(1,800 rows). Setup, serialization, equality checks and pointer inspection stay
outside timing; reader-vector allocation is included. The validator checks
complete paired samples, payload consistency, distinct retained object counts
and finite timings. Distinct serialized content measures logical duplication,
not heap allocation or resident memory. These isolated clone timings do not
measure server publication, transport, rendering or historical map retention.
The ownership and narration modes are mutually exclusive.

Compare against a reference with `perf_compare.py BASE --case client` (see
[before-and-after comparisons](#before-and-after-comparisons)), which builds
and runs matched binaries and keeps raw samples, sample counts, percentiles,
binary hashes and the machine fingerprint. The validator enforces exact ordering, version, memory/chart
counts and finite nonnegative phase timings, not machine-specific latency gates.
The allocation-retention and glyph-oracle Rust tests provide stable regressions.

**Placement reconciliation (2026-11-27).** Applying one update used to re-check
every remembered placement against the record map, even when nothing was
evicted. That made each update cost grow with retained memory rather than with
the update. Reconciliation now runs only after an eviction or a bulk snapshot or
region install; [map memory unit tests](../../crates/client-common/src/map_memory.rs)
witness both paths. A local `perf_compare.py 1461e6b4 --case client` run (three
balanced rounds, 60 samples per side and case, machine fingerprint
`2fc32b1e6ef5`, 4-CPU Linux VM, no failed runs) measured:

| Case | apply p50 base → head | apply p95 base → head |
| --- | --- | --- |
| 20,956 cells, burst 1 | 1.129 → 0.126 ms | 1.975 → 0.189 ms |
| 20,956 cells, burst 64 | 68.801 → 4.981 ms | 85.894 → 6.318 ms |
| 64 cells, burst 1 | 0.105 → 0.080 ms | 0.149 → 0.112 ms |
| 64 cells, burst 64 | 4.823 → 4.530 ms | 7.170 → 7.407 ms |

Memory and chart counts were identical on both sides. Render time did not
change materially. This is the synthetic stationary workload, not a whole-client
or exploration measurement. Raw samples are retained locally and have not been
uploaded, so there is no ledger entry yet.

Actual-client samples now retain native frame phase diagnostics when available.
`--no-capture` isolates PPM writing while preserving native presentation and JSON
reporting. Default capture behavior is unchanged for existing workloads and the
desktop demonstration. The driver timestamp includes transport, scheduling and
diagnostic work; it is not interchangeable with pure update/draw timing. See the
[ASCII diagnostics](../play/ascii.md#diagnostics-and-acceptance).

`request_to_ack_ms` retains its historical driver-consumption timestamp. New runs
also include `request_to_ack_line_ms`, stamped when the reader receives the JSON
acknowledgement line, before diagnostic log writing/flushing and queue delivery.
Their difference isolates delay inside the driver; neither is a server-only time.
Existing retained reports without the new field remain valid.

## Saved-discovery measurement

```sh
cargo build --release --locked -p tor-server --example latency_bench
# Complete journal-only comparison; does not meet the checkpoint gate:
target/release/examples/latency_bench --saved-discovery --checkpoint-interval 0 --save-target-ms 10 --save-max-ms 50 --save-idle-ms 1 > saved.jsonl
python scripts/performance_report.py saved.jsonl --saved-discovery
# Checkpoint-enabled full traversal:
target/release/examples/latency_bench --saved-discovery --checkpoint-interval 1024 --save-target-ms 10 --save-max-ms 50 --save-idle-ms 1 > checkpoint.jsonl
```

Use `.exe` on Windows and explicitly select the save volume with TMP/TEMP.
`--saved-discovery` implies `--discovery-only`: the unchanged full eight/256-region
traces now attach a real save before any exploration. Successful completion flushes
and reloads the ordinary save and compares final state. Each completion includes
save size, flush/restart timing, saved-prefix/replay counts, and an offline count
of the current logical checkpoint JSON. The counting writer does not allocate a
payload or write a save. Its duration includes capture and deduplication, outside
action/flush timings. Scale comparisons and JSON headroom budgets use this logical
count, independent of compression. A separate compressed counting diagnostic uses
the same streaming encoder and 64 MiB limit as storage. It uses the durable save
identity when attached, or a dummy UUID for an unattached estimate, and the ordinary
workload's record count as sequence; attached counts match stored payload bytes.
Save status reports the actual compressed checkpoint bytes.

Interval 64 supplies a stress comparison and a successful eight-region checkpoint.
An incomplete traversal emits failure records, which the report validator
rejects; both enabled intervals must complete. Never report an accepted prefix as
a complete benchmark pass. Background timing affects where a failing run stops.
Existing detached modes, workload ordering and report interpretation are
unchanged.

## Explored-save native acceptance

```sh
python scripts/saved_exploration_driver.py --bin-dir target/release --regions 256 --checkpoint-interval 64 --output target/explored-native
```

This opt-in driver uses ordinary native ASCII input events to execute every
version-1 traversal action, from a newly attached save. It checks each presented
movement/door result, counts the union of disclosed cells, flushes, restarts,
compares state/branch/history, and continues through ASCII and text inputs.
It retains presentation phase samples and exact action order. Its validator
requires complete coverage, a checkpoint under 16 MiB and a tail shorter than
the configured interval. UI-event-to-reader timing includes native presentation
and diagnostic I/O; it is not physical keyboard-to-photon latency.

The process suite runs eight regions and native OS keyboard input during a
blocked checkpoint on that genuinely explored save. Set
`TOR_SAVED_EXPLORATION_REGIONS=256` for the complete large acceptance case.
The restarted client hydrates its bounded nearby map from persisted actor
knowledge. The traversal driver separately retains every disclosed observation
throughout exploration for its coverage audit.

## Opt-in timing correlation

Pass `--correlate` to either actual-client driver to enable
`TOR_TIMING_DIAGNOSTICS` only in its child processes. Diagnostic stderr records
request UUIDs, client request/send/ack boundaries, headless output durations,
server mailbox-wait/handler durations (`lock_ms` is how long a request waited in
the simulation's mailbox) and acknowledgement send completion. It omits tokens,
request bodies, private world state and protocol changes. Server timestamps are
captured at the producing boundary; a separate worker writes stderr. Its queue
holds at most 256 records, each with at most 16 KiB of variable detail. Save
warnings use the same worker; client warnings and durability barriers are
independent of diagnostic delivery. Direct `Service` use has no implicit console
writer; `Simulation::start` installs the host sink.

Delivery is best effort. Queue overflow, oversized detail and writer failure
count lost records; when writing resumes, `server_diagnostics_dropped` reports
coalesced loss. Timing correlation rejects such captures rather than using a
possibly biased subset. Writer failure stops delivery without blocking play.
Server shutdown does not join a blocked diagnostic writer or guarantee a log
flush; an in-process worker may outlive its server until the write returns.
Client and driver diagnostic I/O can still stall and remains included in their
measured boundaries.

```sh
python scripts/performance_driver.py --bin-dir target/release --output target/correlated --regions 256 --actors 8 --cycles 3 --pace-ms 0 --no-capture --correlate
python scripts/timing_correlation.py target/correlated --output target/correlated-timings.json
```

The report joins accepted actions by request identity and retains the original
acknowledgement and line-receipt metrics.

Outbound frames are encoded once by the service before queue admission.
`server_handled` therefore includes encoding, while `server_ack_sent` measures
the socket send/flush of the prepared frame. Preserve that distinction when
comparing captures from earlier builds that encoded in the socket task.

Native exploration additionally retains all intervening frame profiles and
reader work/queue delay. Cross-process timestamps
use the same host wall clock; the Python reader calibrates its monotonic clock
once and timestamps the exact recorded boundaries through that offset. Phase
durations use monotonic clocks. Clock drift or adjustments can limit cross-process
attribution, and a receiver can observe bytes before the sender returns. Signed
cross-process deltas are retained rather than clamped. Headless report maxima
use the client log's request-to-matching-acknowledgement-report order, including
intervening reports and excluding reports outside that causal window; wall-clock
alignment never determines which reports belong. These are diagnostic boundaries, not wire-only
or physical keyboard-to-photon measurements. Ordinary play leaves this option off.

The client timing records additionally carry `previous_timing_write_ms`: the
complete preceding client diagnostic call, including construction, synchronous
stderr writing and any scheduling within that call. Join it to the preceding
client event, not the current event. In particular, `client_send_ms` still includes
the request-start diagnostic; a following sent-record write can delay reading an
acknowledgement already available from the server. Missing final write costs stay
unknown. Historical files without the field remain valid.

Native frames additionally include `presented_unix_ns`, sampled after the native
presentation call returns and before capture/report construction. The following
frame's `previous_report_encode_ms` and `previous_report_write_ms` separate JSON
construction/encoding from stdout writing/flushing. The original total report,
turn, reader and driver boundaries remain unchanged. These are wall durations:
a long write can contain pipe backpressure or descheduling, and a short native
call does not establish photon delivery. Cross-process clock caveats still apply.

Both drivers accept `--defer-logs` for a targeted diagnostic-I/O comparison.
Decoded stdout/stderr lines are retained until each child stops, then written to
their usual files. UTF-8 content is capped at 512 MiB stdout and 16 MiB stderr per
child; Python string/container overhead is additional. Overflow fails the run,
preserves the retained prefix and partial samples, and attempts cleanup of every
owned child. This opt-in experiment does not change runtime transport/event queues
or suppress frame reporting. It moves diagnostic disk writes outside measured
actions; JSON work, pipe I/O, Python parsing/retention and scheduling remain inside.
The default synchronous stdout logging and historical workload meanings remain.
Use fresh directories and retain failed runs; never interpret a rejected prefix
as full traversal. Current timing findings are in the
[performance plan](performance.md#open-work).

## Durable place workload v1

The independent [place-knowledge-v1 specification](../../crates/server/fixtures/place-knowledge-v1.json)
adds 0/64 isolated rooms with four perceived anchors per added room, producing
2/258 learned places. It leaves `performance-v1` unchanged. Setup uses authorized
wizard edits as defined by this immutable workload version. Samples alternate
50 free renames and 50 ordinary waits per case, with periodic durable checkpoints.

```sh
cargo run --release -p tor-server --example place_bench --locked > places.jsonl
python scripts/place_performance_report.py places.jsonl > places-summary.jsonl
python scripts/place_performance_driver.py --bin-dir target/release --output target/places-native-run
```

The engine harness times discovery/navigation, command processing, observation
construction, wire encoding, shared client application, and ASCII place-list
rendering separately. Update construction is outside client application; rendering
does not include native presentation. Raw records include sample/operation counts,
wire bytes, checkpoint/save bytes and exact durable restart validation. The validator
rejects missing/duplicate samples, incorrect scale, nonfinite timing, extra navigation
refreshes on free renames/waits, and missing recovery. Timing is diagnostic.

The real-client driver uses the same specification, actual headless and native ASCII
processes, and an open spectator place list. Request-to-ack/ready/presentation include
transport, scheduling and stdout diagnostics; native draw/apply timings stay separate.
It uses capped deferred diagnostics, preserves failures and fresh saves, and cleans
up only owned processes. Diagnostic output remains outside timed samples where
possible; native/headless stdout costs and the outstanding 3p timing limitations
still apply. Do not compare these end-to-end intervals directly to engine phases.

Run matching ordinary `latency_bench --case` cases before and after feature edits,
and these small/large feature cases on the same release build and machine. No
latency target or historical 3p finding is relaxed by this workload.

Use `place_performance_driver.py --fresh-player` with a different output directory
for a distinct attachment case: durable names and last-seen map knowledge remain,
while local history retention resets and the bounded map cache hydrates. The
driver also records ack
line arrival, ready reader/queue work, cell counts and the size of ready JSON
re-encoded by Python (not network byte counts). Keep both cases; see the
[archived place-knowledge findings](https://github.com/KCall360/thresholds-of-ruin/blob/docs-history-2026-09/docs/place-knowledge-findings.md).

## Scenario package workload

`cargo run --release -p tor-server --example scenario_bench --locked` reports
20 samples each for 2 and 256 authored regions. It measures source integrity
checks, initial game construction, one ordinary wait, durable creation, explicit
saving, and checkpoint restart, plus one offline validation interval and source/save
bytes. Every restart must match the saved actor state and validation status. The 2-region case also measures the
original in-code fixture constructor on the same build. The 256-region fixture
adds disconnected authored chambers to measure input scaling, not exploration.
Timing ends before JSON reporting. Keep p50/p95/max and raw samples; these are
diagnostics, not machine-independent test thresholds. Pair this feature workload
with unchanged small/large `latency_bench --case` comparisons.

## Item quantities and knowledge

See [items and character knowledge](../reference/items.md) for quantity-aware pickup/drop,
stack identity, randomized appearances, disclosed protocol fields, scenario
authoring, compatibility, and the versioned item profiling workload.

## Active-mob workload

`active-mobs-v1` is a separate all-active stress workload, not a replacement for
ordinary latency cases. Its seed is 42: 20 portal-connected regions, five hostile
AI per region (100 total), and one neutral controlled actor. Ordinary authored
high but finite Health sustains combat. Each AI chamber contains a navigation
obstacle; a full-height wall separates it from the player's unobstructed corridor.
The player moves east through the portal ring. This avoids confusing blocked
movement with server responsiveness; it does **not** test AI pursuit through
portals or combat against the controlled actor. Streaming remains enabled with
active/load radii 20, so the population is not parked in unloaded regions.

### Direct Engine profiling

Build before measuring, with no competing builds or tests. These POSIX examples
use the default target directory; resolve Cargo's actual emitted paths when
using `CARGO_TARGET_DIR`, and include `.exe` on Windows. Retain build commands,
exit status, source/toolchain identity and executable hashes with the raw output.

```sh
: "${OUTPUT_DIR:?Set OUTPUT_DIR to an untracked evidence directory}"
mkdir -p "$OUTPUT_DIR"
cargo build --release --locked -p tor-server --example active_mob_bench
target/release/examples/active_mob_bench --steps 64 > "$OUTPUT_DIR/direct.jsonl"
python scripts/active_mob_performance_report.py "$OUTPUT_DIR/direct.jsonl" > "$OUTPUT_DIR/direct-summary.json"
```

The default is 64 player moves; `--smoke` selects 16. `--steps 8` is the smallest
complete producer cohort. Shorter positive step counts are diagnostic probes,
which the report validator rejects as acceptance evidence. The validator requires
one complete report, the exact actor/region inventory, repeated AI execution over
multiple ticks, at least one move or combat start by every AI, movement and combat
in every region, actual pathfinding and resolved-strike work, exact completed
player moves and portal crossings, a durable save barrier, and strict restart
equality. Region counters must reconcile with their five physically isolated AI.
A loaded population count or wait-only journal is not an activity proof.

The direct report separates player and AI command samples, player cycles,
projection and serialization, with p50/p95/p99/max in its summary. An AI command
includes the real decision and engine transition. A player cycle includes the
player move, AI work until the next player turn, and diagnostic assertions; it is
not transport latency or a fixed simulation-tick duration. Engine phase totals
cover capture, simulation, navigation, perception, revision comparison, journal
serialization and publication/storage paths. Work counts identify scene,
projection, route-search and combat costs. Pending journal bytes, explicit flush,
save size and restart/recovery are separate storage evidence: an asynchronous
command acknowledgement is not a durable save. StateView JSON serialization is
not a complete transport envelope. Package construction and initial activation
are outside timed commands; traversed regions are already active.

Use the normal comparison workflow when both revisions contain the unchanged
producer and validator:

```sh
python scripts/perf_compare.py BASE --case active-mobs --rounds 4 --order balanced
```

The default group is `r20-ai100-s64`. An explicit `-- --steps 8` selects the same
smaller cohort on both sides; a `:GROUP` suffix only filters displayed results.
Do not pass workload-specific step arguments to unrelated cases in the same
invocation. Preserve the existing separate-target comparison policy and pair
this stress diagnosis with relevant ordinary action cases; a direct-engine
improvement alone does not prove real-client responsiveness.

### Stock-server/headless acceptance

Build the ordinary applications explicitly as well as the example:

```sh
cargo build --release --locked -p tor-server -p tor-client-headless --bins
python scripts/active_mob_driver.py --bin-dir target/release \
  --benchmark target/release/examples/active_mob_bench \
  --build-manifest "$OUTPUT_DIR/build-manifest.json" \
  --output "$OUTPUT_DIR/headless-01" --duration 60 --rate 5 --burst 20
```

Create the manifest from the qualified build receipt, not executable filenames
or a later unverified checkout. It contains `source_commit` and `source_tree`
(40-hex Git identities), boolean `dirty`, `profile: "release"`, nonempty
`toolchain`, and `binaries`: SHA-256 values keyed by `tor-server`,
`tor-client-headless` and `active_mob_bench`. Each binary value may instead be an
object containing `sha256`. Keep frozen-input/build provenance alongside it;
the driver verifies those exact executable bytes but cannot reconstruct their
build history. The driver performs no builds and requires a new output directory.

The driver bootstraps a fresh pinned save, retains the generated package under a
different path, then launches stock `tor-server` and `tor-client-headless` without
the original package path. It sends 300 east moves on fixed-origin 5Hz deadlines,
never resetting the schedule after a slow response. Each sample requires a
resolved action, the exact previously disclosed destination cell, a newer
revision, and both authoritative actor readiness and admission for the next move.
Command admission, execution start, terminal outcome, resulting context and next
ready each have separate request-to-response p50/p95/p99/max. Engine action costs
and cooldown/scheduling rules are not replaced with wall-clock speed settings.

Report actual completed Hz, deadline lateness, late-minus-early lateness and
maximum unsent driver deadline slots. The latter is **not** server mailbox depth;
the client drives sequentially rather than accumulating unlimited admitted input.
After the paced phase, explicit save and private closed-save inspection prove the
100-AI/20-region activity and exact portal count before any burst can add activity.
A source-free process restart must preserve disclosed state, branch and history.
Twenty unpaced moves then measure catch-up capacity separately, followed by a
second save/inspection. The headroom ratio is burst completed Hz divided by the
commanded rate. The private inspector does not expand normal client disclosure.

The provisional stress target requires a complete non-smoke release run lasting
at least 60 seconds at at least 5Hz, all moves finished within the scheduled
window, next-ready p95 below 100ms and p99 below 200ms, late-minus-early median
lateness below 100ms, zero unsent whole deadline slots, and burst headroom above
1. These are **additional stress metrics**, not a relaxation of ordinary locally
saved action targets (p95 below 8ms, maximum below 33ms). Inspect
`provisional_load_target_met`: a completed run can exit successfully yet miss the
target. The full paced phase retains its duration-plus-30s failure cap and every
individual protocol-wait deadline. Failures retain an incomplete prefix and the
original error plus cleanup outcomes in `failure.json`; they are not a completed
cohort. `result.json` is written only after successful owned-process cleanup.

`--smoke --duration 3.2 --rate 5 --burst 4` exercises 16 paced and four burst moves
for correctness. Only explicit smoke permits qualified debug binaries. It keeps
the offered schedule as a diagnostic but uses a finite aggregate liveness cap of
`duration + 30s * planned_moves`, without changing individual response deadlines.
Smoke always reports `provisional_load_target_met: false`; neither debug smoke
nor a short release run satisfies the sustained-load target.

### Evidence boundaries

Keep the same release profile, source/workload versions, seed, hardware/storage,
duration and diagnostics for before/after comparisons. The driver retains machine
and manifest provenance, raw samples, startup/restart intervals and per-process
RSS samples. RSS is best-effort Linux resident memory, not allocation/live-heap
accounting or proof of a leak; other hosts report unavailable values. Endpoint
RSS growth over one short run is not a long-duration memory bound. The headless
client uses `--omit-memory --compact-background` and deferred diagnostic logs;
these reduce diagnostic output, not its retained gameplay state. Do not compare
against a differently instrumented capture without disclosing the difference.

Cold package/activation timing comes from bootstrap; headless startup/restart
includes process and connection readiness. Warm portal traversal does not prove
cold region activation latency. Direct phase breakdowns are matching-workload
diagnostics, not per-request attribution within the stock-server process.
`state_sha256` and direct replay equality cover all 101 actor disclosures under
the strict production reader, not an independent complete private-state oracle.
For offline comparisons, `active_mob_bench --inspect CLOSED_SAVE` also emits a
semantic committed-execution trace hash. `--trace-executions N` selects an exact
positive prefix while still auditing the tail; unsupported execution shapes,
failed intentions or an unavailable prefix reject. Compare equal execution counts
and disclose the selection; equal prefix hashes do not qualify an incomplete
load run. Preserve replay evidence separately from latency acceptance.

Built with `--features read-sets`, the direct report adds `access_sets`: each
measured commit's read and write regions, the call sites that scanned every
region, world-wide writes, and an estimate of how many commits could run per
step if workers ran ahead in commit order. An AI turn's reads are split at the
end of the simulation's execution: `host_scans_by_site` and
`host_read_regions` report what the host read afterwards on the commit thread,
which the estimate doesn't count as conflicts. `units` divides each recorded
execution into framing, the action, clock advances and preparation visits;
`speedup_in_units` schedules those units as commits of their own, and
`unit_waits_ms_4_workers` names what held them. `speedup_forwarding` and
`speedup_in_units_forwarding` let an execution read an earlier commit's
writes once that commit has executed, not committed, and
`speedup_in_units_host_on_workers` moves the host's work, timed as
`timing_ms.host`, onto the workers. `speculation` schedules whole commits as
a runtime that forwards writes and redoes stale executions would: eagerly or
lazily, with each observer's event receipts as keyed state, starting a turn
only once an earlier schedule named its actor (`turn_prediction`), and
charging the merge of uncommitted predecessors into each view, estimated from
`diff_ms`, the time each commit's write set took to find. Recording slows the run, so these
builds are for the parallel-regions measurements only, never for latency.
The [parallel-regions plan](../plans/parallel-regions.md) records the results.

### Bounded sustained activity proof

Offline save inspection additionally verifies player movement at ticks 0, 100, …
and all 100 AI beginning meaningful movement/combat at tick 0. No gap between
meaningful actions, or from the final meaningful action to the last player move,
may exceed 200 ticks (two player turns; diagonal movement costs 142). Waits do
not satisfy this proof. This audits existing journal records without changing AI
pacing or timed execution. The direct report remains an aggregate activity/replay
witness; it does not independently prove the absence of intermediate stalls.


## Combat workload v1

`combat_bench` adds a separate workload without changing `performance-v1`.
It derives ordinary validated packages from `scenarios/tests/dungeon-loop`, scales
to 2/8 combat actors and 0/1,000 preceding commands, and runs three samples per
combination. High HP keeps combat active for 64 measured commands per sample.

```sh
cargo run --release -p tor-server --example combat_bench --locked > combat.jsonl
python scripts/combat_performance_report.py combat.jsonl > combat-summary.json
```

External `decision_ms` and profiled engine work are separate. For AI turns the
external interval selects the next actor; `advance_ai_profiled` computes the AI
decision once inside the engine interval. For the controlled actor it includes
observation-based target/action selection and decoding. It is not evidence of a
duplicate AI decision. Phase totals over measured commands identify
simulation, perception, navigation, revision comparison, and checkpoint-capture
cost; reported phase means divide measured totals by the 192-command case size.
Navigation-refresh counts cover only those measured commands. Disclosed updates are constructed outside the
client-application interval; ASCII canvas drawing excludes native presentation.
Save barriers and exact checkpoint restart are measured separately. Scene/body
work counts include setup-history commands as well as the measured 64-command
window; disclosed bytes describe the final actor state. Save bytes describe the
closed durable database. The validator rejects incomplete scale/sample matrices,
wrong command counts, and nonfinite intervals. Native correctness is covered by
`scripts/test_dungeon_process.py`; this benchmark does not claim transport or
input-to-display latency.

For a same-machine comparison, run the combat workload together with matching
ordinary cases:

```sh
python scripts/perf_compare.py BASE --case combat --case r8-a1-h100-memory --case r64-a8-h100-memory
```

Keep raw samples, p50/p95/max and operation counts with the feature findings in
[dungeon gameplay](../play/gameplay.md). Do not mix results collected during builds or
process-test runs. Existing provisional targets and deferred 3p work still apply.

**Whole-branch latency check (2026-11-27).** A local `perf_compare.py 68bff10
--case r8-a1-h100-memory --case r64-a8-h100-memory --case r8-a8-h100-durable`
run (three balanced rounds, machine fingerprint `2fc32b1e6ef5`) compared the
review branch head `fe2526cd` with its base. Counts were identical in every
case.

| Case | authoritative_total p50 base → head | restart_replay p50 base → head |
| --- | --- | --- |
| r8-a1-h100-memory | 0.885 → 0.869 ms | 246.2 → 241.6 ms |
| r64-a8-h100-memory | 0.092 → 0.092 ms | 1,211.5 → 1,208.5 ms |
| r8-a8-h100-durable | 0.117 → 0.116 ms | 216.5 → 226.6 ms |

The branch's measured gains are in the client and combat-restart workloads
above, not in these ordinary command paths, which stay within noise.
`wire_encoding` p50 was 1.7–3.0% higher on the head side in all three cases.
No change on the branch touches wire encoding. The A/A runs below show that a
shift this size is within the spread between two builds of identical code.
Restart replay with n=3 per side is within its run-to-run spread.

**Ruleset reference cache (2026-11-27).** A callgrind profile of engine open
attributed about 21% of its instructions to `Ruleset::validate_condition_modifiers`.
Each call rebuilt a dozen identifier sets from every definition in the ruleset,
once per condition source in every creature derivation. The
[ruleset](../../crates/simulation/src/rules.rs) now derives those sets once at
validation; the three per-call builders share them. Two local `perf_compare.py
995508ed --case combat` runs (balanced, 3 then 4 rounds, machine fingerprint
`2fc32b1e6ef5`, no failed runs) measured restart (`resume_ms`) p50:

| Case | Run 1 base → head (n=9) | Run 2 base → head (n=12) |
| --- | --- | --- |
| 2 actors, 0 history | 27.4 → 26.3 ms | 26.8 → 26.2 ms |
| 2 actors, 1,000 history | 158.0 → 136.3 ms | 150.0 → 135.4 ms |
| 8 actors, 0 history | 90.0 → 86.2 ms | 85.7 → 85.3 ms |
| 8 actors, 1,000 history | 338.9 → 277.5 ms | 323.4 → 269.3 ms |

Command and decision timings were unchanged. One run's 8-actor, 1,000-history
save p50 rose 37% but fell 5.5% in the repeat; saves include disk I/O on a VM,
so this is treated as noise. `client_apply_ms` p50 was 8–11% higher on the
head side in every case of both runs, although the client application code is
identical on both sides. The A/A runs below put that within the spread between
two builds of identical code, so it is not a client regression. Raw samples are local
and not uploaded; there is no ledger entry.



**A/A spread between separately built binaries (2026-11-27).** Two `perf_compare.py`
runs compared identical code with itself, on machine fingerprint
`2e1674e8be77`: a later VM than the runs above, so its timings are not
comparable with them. Each run used three balanced rounds, had no failed runs,
and every count matched.

| Run | Metric | Head p50 change, identical code |
| --- | --- | --- |
| `combat` (`HEAD` against itself) | `client_apply_ms` | −4.3% to +9.0% pooled by case; per round −9.5% to +49.6% |
| `combat` | `client_draw_ms` | per round −21.5% to +56.5% |
| `combat` | `command_ms` | per round −16.4% to +55.8% |
| `r8-a1-h100-memory` (docs-only difference) | `wire_encoding` | −4.0% |
| `r8-a1-h100-memory` | `authoritative_total` | −5.5% |
| `r8-a1-h100-memory` | `restart_replay_ms` | +12.3% (n=3) |

Both earlier "unexplained" shifts, `wire_encoding` +1.7–3.0% and
`client_apply_ms` +8–11%, are inside this spread.

**Why identical code times differently.** `perf_compare.py` builds the base in
a Git worktree and the head in place. The A/A `combat_bench` binaries had
different SHA-256 digests and sizes (61,722,976 and 61,722,664 bytes), and
almost every byte after the first difference had shifted. Embedded source and
target paths change string sizes, so every function after them moves. Building
both sides with `--remap-path-prefix` for the tree and the target directory
narrowed the size difference to 56 bytes but did not remove it. LLVM's local
symbol suffixes (`.llvm.<hash>`) still hash the build directory, and those
decimal hashes differ in length. Matching binaries would need both sides built
at the same absolute path.

**How to read comparisons until then.** Treat sub-millisecond p50 shifts below
roughly ±10% (client apply, draw, command and wire metrics) as within A/A noise
on this hardware unless they repeat across runs and exceed a same-session A/A.
Counts are deterministic and stay exact. A future change to `perf_compare.py`
could build each side in turn at one shared path and record whether the
binaries then match. Raw samples are local and not uploaded; there is no ledger
entry.

## Ordered-strike workload v1

`strike_bench` is a head-only repeatability workload for the ordered sequence
engine. It does not emulate these mechanics on a revision without them or claim
an A/B improvement. Keep ordinary unchanged `combat` workload version 1 and latency comparisons
separate. The `strikes` registry entry uses this example and its own validator;
a future matched-revision comparison requires the same workload on both sides.

Run with no other builds, tests or measurements active:

```sh
cargo run --release -p tor-server --example strike_bench --locked > strikes.jsonl
python scripts/strike_performance_report.py strikes.jsonl > strikes-summary.json
```

Repeat that complete invocation into a separate raw file on the same machine
and build. Retain both raw samples and summaries with source/binary hashes,
machine/storage identity and toolchain. Each run has 72 rows: strike/rider pairs
(1, 0), (3, 2) and (16, 8), crossed with 2/256 loaded actors, 16/256 loaded regions,
checkpoint/tail modes and seeds 42, 43 and 44. Every row is one complete sequence,
not a batch mean. Summaries retain n/p50/p95/maximum; three sequence-level samples
make p95 the maximum, not a reliable tail estimate. For a correctness smoke run,
pass `-- --smoke` to the example and `--smoke` to the validator. This is the complete
three-seed, two-mode (3, 2, 2, 16) subset; the default validator rejects it.

The example builds ordinary validated packages through `Package::from_parts`.
Streaming is disabled, so construction loads all authored, disconnected bounded
chambers. The attacker and adjacent target share chamber one; other creatures
are distributed without overlap among the remaining rooms. Every actor waits
once during setup, parking background actors at distant deadlines. These are
loaded-creature and catalog scaling cases, not exploration or a densely packed
combat crowd. Preparation and recovery are each 100 ticks, strike offsets are
100 times the ordinal, and the externally controlled defender waits 150 ticks.
Primary and success-triggered rider checks use real seeded 3d6 rolls; high Health
prevents lethal skips. Primary hits and actually reached rider resolutions are
recorded rather than assuming all riders run. The maximum authored strike/rider-
count layout is sixteen strikes with eight one-effect riders each; it is not
worst-case executed rider work, the aggregate effect/component source-size
maximum, or the separate equal-offset case.

This fixture has one attacker check per resolved primary and per reached rider,
with no immunity, movement or death to bypass those checks. Its actual primary
and rider check counts therefore correspond to `strike_resolutions` and
`rider_resolutions`. Skipped rider slots are `strikes * riders - rider_resolutions`.
These are source-supported derivations for this fixed workload, not an independent
generic check counter. Separate forced-all-rows core counter tests cover the
structural execution bound; rolled misses remain part of every timing case.

`admission_start_ms` is the first direct `command_profiled(Command::Act)` call,
including frozen-plan capture. It is not a wire acknowledgement or asynchronous
intention-admission latency. `command_ms` retains each start/wait interval;
`sequence_ms` sums those intervals and `advancement_ms` sums only the waits.
Simulation, perception, navigation, revision comparison and checkpoint capture
phase totals retain their own names. Operation counters are differences taken
immediately around each measured command, excluding setup, diagnostic reads and
replay. They include normal Engine candidate cloning, live creature derivation
and observation/revision work; they are not a claim of zero Engine clones or a
heap-allocation count.

Plan JSON bytes are counted by a narrow read-only Engine diagnostic directly
from the retained frozen Plan, with no encoded-payload allocation or operand
recapture. Only its byte count and serialization duration enter the report.
Logical checkpoint bytes and encoding time, closed-save bytes, setup work,
projection/equality work, durable barriers and both reopen intervals are separate
measurements. No private frozen operands or full state are written to JSONL.

Both persistence modes first create and flush a real setup checkpoint with
interval 1, then reopen outside the sequence timing. The selected measured policy
uses interval 1 for checkpoint recovery and 4,096 for a bounded journal tail.
A one-strike sample saves pending work; longer samples save after the first
completed strike. `RecoveryProfile` counters must prove the selected nonzero
checkpoint and exactly zero or the expected bounded number of replayed commands.
After that reopen, the sample continues normally to completion and flushes/reopens
again. Each reopen compares every actor's exact disclosed state and paginated
disclosed journal, including entry identities; final own Health, sequence progress
and recovery debt are therefore included. This is disclosed-state/journal equality,
not an assertion that the workload compared every private authoritative field.
Strict production replay checks and the sequence persistence tests independently
cover authoritative save integrity. These intervals exclude transport and native
client presentation and do not close existing performance targets or disk tails.

### October 2026 measurement checkpoint

An isolated release run compared merged Health commit
`7e91f9024f1ba0a147fc11adfdb0cfcaa86845b8` with measured strike tree
`4e45f46e331259e34dad15cddc78be4d2f73d547`, then ran two complete head-only cohorts
on the same binary. The tree identifies the measured contents independently of
any later publication commit mapping or documentation-only follow-up.
The machine fingerprint was `c14b64955bd2`: AMD EPYC 9V74, 9 reported logical
CPUs, 9.7 GiB RAM, Debian 13 / Linux 6.18.44, Rust 1.99.0. Saves used an overlay
filesystem; the physical storage type/model was unknown. Raw evidence remains
local, these findings are provisional, and no headline ledger entry is accepted.
Any future raw publication requires separate approval; it is not a prerequisite
for this feature's code publication. No public raw-evidence URL is claimed.

Ordinary `combat` version 1 used four balanced ABBA rounds with three seeded
samples per case and 64 measured commands per sample. Each side has 768 command
intervals per case. The table is p50/p95/maximum in milliseconds:

| Actors / history | Health baseline | Strike head | Command p95 change |
|---|---:|---:|---:|
| 2 / 0 | 0.414/0.626/2.307 | 0.426/0.710/6.986 | +13.4% |
| 2 / 1000 | 0.456/0.704/2.571 | 0.466/0.685/3.134 | -2.7% |
| 8 / 0 | 1.191/1.720/3.358 | 1.186/1.712/3.645 | -0.4% |
| 8 / 1000 | 1.185/1.771/4.418 | 1.171/1.854/6.375 | +4.7% |

Scene/body-cell counts were unchanged. Disclosed bytes increased by 48, 81, 114
and 48 respectively. History-zero saves had unchanged sizes; history-1,000 saves
grew by 12,288 bytes with two actors, and their across-run size range grew from
7,782,400–7,786,496 to 7,815,168–7,819,264 bytes with eight actors. Timing changes
were mixed, not a uniform improvement. Save/reopen each had only 12 samples per
case, making p95 the maximum. Eight-actor save maxima increased from 1.491 to
3.701 ms at history zero and from 44.479 to 69.550 ms at history 1,000; these
outliers were retained.

Both 72-row strike cohorts passed the complete-matrix validator and both
release example tests passed. Each exact case has three seeds per cohort, so
its p95 is just its maximum. Frozen plan JSON sizes were 608, 3,405 and 47,998
bytes for the 1/0, 3/2 and 16/8 layouts. Every sample captured one plan and
resolved all its primaries. The 16/8 rows reached 88–104 riders from 11–13 primary
hits; they do not time an all-success or maximum-payload-size source.

Two-actor sequence samples stayed below 2.3 ms, while 256-actor samples reached
106.096 ms. Preparation candidates were 8/14/68 for two actors and
1,024/1,792/8,704 for 256 actors across the three layouts. Engine clones remained
four per measured command in checkpoint mode and three in tail mode; no
per-rider clone or plan recapture was observed. The actor scan and normal Engine
comparison/projection work are still present. Changing region count also changes
the background actors’ room distribution, so these rows do not establish
constant-world scaling or isolate region count from geometry.

At 256 actors, logical checkpoint JSON reached 42,646,516 bytes, distinct from
the frozen plan size. Prefix/final reopen samples peaked at 2,695.810/2,576.852 ms,
and disclosed-state/journal comparison at 1,042.162 ms. These intervals remain
separate from sequence timing. Checkpoint rows replayed no measured commands;
journal-tail rows replayed exactly 1/2 prefix commands and 2/3/12 final commands
after a real nonzero setup checkpoint. The workload does not identify whether
any density or recovery cost was introduced by this stage.

#### Logical repeatability and physical footprint

The original cross-cohort check requiring equality of every non-timing field
**failed**. Its complete difference set was `saved_bytes` in 25 rows and
`final_saved_bytes` in 27 rows: 30 distinct seed-matched pairs, all at 256 actors.
Deltas ranged from −16,384 to +12,288 bytes and were multiples of 4,096. The cause
was not isolated; this is not evidence for a particular allocation or compression
explanation. The failed comparison was retained without changing its criterion
or rerunning the cohorts.

All other 47 non-timing fields matched exactly for each case/seed, including
logical plan/checkpoint/disclosed byte counts, operation/recovery counts,
hits/Health and reopen equality flags. Physical SQLite file length is a separate
footprint measurement here, not an exact logical-determinism invariant. These
are its exact per-case ranges in bytes across the three seeds in both cohorts;
variation across different seeds is included as well as repeated-seed variance:

| Strikes/riders | Actors | Regions | Recovery | Prefix save bytes | Final save bytes |
|---|---:|---:|---|---:|---:|
| 1/0 | 2 | 16 | checkpoint | 65,536 | 65,536 |
| 1/0 | 2 | 16 | tail | 65,536 | 65,536 |
| 1/0 | 2 | 256 | checkpoint | 229,376 | 229,376 |
| 1/0 | 2 | 256 | tail | 225,280 | 225,280 |
| 1/0 | 256 | 16 | checkpoint | 4,145,152–4,177,920 | 4,149,248–4,177,920 |
| 1/0 | 256 | 16 | tail | 2,441,216–2,453,504 | 2,441,216–2,453,504 |
| 1/0 | 256 | 256 | checkpoint | 4,313,088–4,321,280 | 4,313,088–4,329,472 |
| 1/0 | 256 | 256 | tail | 2,605,056–2,613,248 | 2,605,056–2,613,248 |
| 3/2 | 2 | 16 | checkpoint | 69,632–73,728 | 73,728–77,824 |
| 3/2 | 2 | 16 | tail | 69,632 | 69,632 |
| 3/2 | 2 | 256 | checkpoint | 233,472–237,568 | 237,568–241,664 |
| 3/2 | 2 | 256 | tail | 229,376 | 229,376 |
| 3/2 | 256 | 16 | checkpoint | 4,153,344–4,173,824 | 4,165,632–4,186,112 |
| 3/2 | 256 | 16 | tail | 2,437,120–2,457,600 | 2,437,120–2,457,600 |
| 3/2 | 256 | 256 | checkpoint | 4,313,088–4,325,376 | 4,317,184–4,337,664 |
| 3/2 | 256 | 256 | tail | 2,600,960–2,613,248 | 2,600,960–2,613,248 |
| 16/8 | 2 | 16 | checkpoint | 118,784 | 159,744 |
| 16/8 | 2 | 16 | tail | 114,688 | 126,976 |
| 16/8 | 2 | 256 | checkpoint | 282,624 | 319,488 |
| 16/8 | 2 | 256 | tail | 274,432 | 286,720 |
| 16/8 | 256 | 16 | checkpoint | 4,202,496–4,222,976 | 4,247,552–4,263,936 |
| 16/8 | 256 | 16 | tail | 2,490,368–2,502,656 | 2,490,368–2,502,656 |
| 16/8 | 256 | 256 | checkpoint | 4,358,144–4,378,624 | 4,399,104–4,427,776 |
| 16/8 | 256 | 256 | tail | 2,650,112–2,654,208 | 2,650,112–2,654,208 |

Small sample sizes, uncharacterized storage and the stated workload boundaries
limit these results. They do not close native input latency, worst-case rider
execution or large-world recovery goals, or establish public raw-evidence
availability.

## Wire decoder diagnostic

Run `cargo run --release -p tor-protocol --example wire_decode_bench --locked -- 200`
to compare ordinary typed Serde parsing with the bounded decoder in the same
executable. It uses identical complete JSON messages, alternates method order,
and checks every result outside timing. Cases cover a small hello, the request
byte ceiling, and synthetic disclosed snapshots with 8, 256 and 4,096 cells.
The large hello measures codec construction rather than account authorization;
the snapshots measure DTO parsing rather than world geometry or topology.

The version-1 JSON-lines report contains a header, one sample per case/method,
and an end record with the expected sample count. `decode_ms` includes the
bounded preflight when selected and typed DTO construction. Equality checks,
DTO destruction, semantic validation, networking and presentation are outside
the interval. Keep n, p50/p95/max, method order and encoded bytes; retain raw
samples locally until publication is authorized. This is a same-build method
comparison, not a historical commit comparison or an end-to-end latency claim.
Pair it with the existing targeted release comparisons when publishing a
protocol checkpoint; engine timings do not measure native JSON decoding.


## Individual observation collection diagnostic

Run `cargo run --release -p tor-protocol --example observation_wire_bench --locked -- 100`
with no other local builds or tests running. It compares full and selected complete
responses in the same executable, alternating order for identical observations.
Each case contains four disclosed collections of 16, 256 or 4,096 entries, with
unchanged contents, separated sparse edits, projected movement or reordered values.
It records complete bytes, inserted candidate values and separate encoding,
bounded decoding and reconstruction/validation timings. Every sample must reproduce
the validated next full state through the shared codec and delta application.

This synthetic diagnostic varies individual observations; the ordinary region-count
benchmark can expose the same observation size at both region counts. It excludes
transport, client context tracking, memory retention, rendering and engine work.
Inserted values count encoded candidate contents, not all allocations or client
copying. Full versus selected is a method comparison, not a prior-version latency
claim. Keep raw samples local until publication is authorized, and retain the
ordinary interleaved release engine comparison for scheduling and persistence tails.

## Lighting and range diagnostics

For lighting diagnostics, `fov_bench` reports fresh sight at ranges 8, 12 and 16
in open space, pillars, rotated joins, portal cycles, long rooms and dark
corridors, with one and eight observers. `rogue_bench` adds the same ranges for
generated floors at depths 1, 6 and 11. Its geometry-only `tests/rogue-geometry` fixture preserves the original workload;
these results do not measure the populated Rogue package. Its `rogue-descriptor-v2` workload samples
depths 1 through 26 from the open dungeon descriptor, not a 26-floor world.
The workload identity differs from the historical version-1 authored-floor
benchmark because geometry and random streams changed; retain older ledger
results under their original identity rather than treating them as matched runs.
These isolated geometry samples flatten
chunk coordinates, while its ordinary action/acquisition rows retain actual
chunk streaming and observation byte counts. Keep n/p50/p95/max for each row.
`physics_bench --profile` additionally retains per-command production phase
profiles and perception work counts, plus checkpoint encoding size/time and
completed save status outside measured action and barrier intervals. The default workload and matched baseline
comparisons remain unprofiled; use the optional instrumented run to locate costs,
not to replace those timing comparisons.
The completed status reports `last_commit_ms`, the SQLite commit-call portion of
`last_batch_ms`, and `last_write_ms`, the statement time before that commit in the
same transaction; checkpoint encoding remains separately reported. The physics
process acceptance test validates these metrics against the completed durable
prefix, and the report validator rejects malformed or inconsistent durations.

For an explicitly selected correctness smoke, run:

```sh
python scripts/test_runner.py physics_smoke_process.PhysicsCorrectnessSmoke.test_all_shapes_preserve_actions_draw_flush_and_resume
```

Select `TOR_TEST_PROFILE=debug` or `release` in the environment as usual. This
invokes `physics_bench --profile --smoke`: all eight population/footprint/falling
shapes run once, with the same commands, client application/drawing, durable
flush, completed-status assertions and exact reopened-state check in every
sample. The ordinary discovered physics process test still runs all eight
shapes three times; the smoke module is outside default `test_*` discovery and
does not replace a required CI check. Raw smoke output requires the report
validator's explicit `--smoke` option. The default producer, default validator
and `perf_compare.py` retain the complete three-sample matrix. One-sample
correctness smoke is not release timing or tail-performance evidence.
The example and the existing server unit-test target share the private argument
parser. Its three argument-contract tests run with the ordinary server tests in
every CI profile, without building a separate example test executable.



## Streaming evidence

The `streaming-v1` cases `stream-r16-memory`, `stream-r16-durable`,
`stream-r256-memory` and `stream-r256-durable` run a 70-step east-and-back walk
at default radii, detaching and rebuilding halls each cycle. Select them with
`perf_compare.py --case` and validate with `scripts/performance_report.py`.
The stable gate compares horizon, pin, reach, record and build work between the
same walk in 16 and 256 halls; it must not grow with disconnected world size.

The original five-cycle, 700-command Windows release cohort had similar command
and transition distributions across those sizes. Region-first tables also reduced
detach work relative to scanning the world. The original notes did not fingerprint
the host, so these results cannot establish cross-host latency comparisons.
The [immutable streaming record](https://github.com/KCall360/thresholds-of-ruin/blob/59f48988f562d89ac9a4130f4df43a2dc2819912/docs/region-streaming.md#L442-L507)
preserves the measured before/after figures, including added pin/body lookups,
replay overhead and save timings too noisy to compare.

The separate `structural-horizon-v1` diagnostic runs 10,000 queries after 100
warmups against 5, 256 and 8,192 catalog regions. Those synthetic sizes do not
set package limits. Its [September 27 Windows baseline](https://github.com/KCall360/thresholds-of-ruin/blob/59f48988f562d89ac9a4130f4df43a2dc2819912/docs/region-streaming.md#L68-L106)
records build time separately; sub-microsecond query timing includes timer and
scheduling noise. Operation counts, not those timings, establish scaling.

## Persistence evidence

### Retained presentation and history ownership

[CH-003](code-health.md#ch-003-retained-presentation-and-history-cost) separates
three kinds of retention rather than treating every presentation as another full
Game:

- The engine retains the union of its latest 128 selectable and latest 128 raw
  boundaries, at most 256 immutable boundary roots. Wait-only workloads have 128
  once the window fills. The current mutable Game is a separate owner of shared
  state, not another presentation capability.
- Each attached client retains at most 32 issued presentation capabilities and
  one latest complete picture. Capabilities for the same committed boundary
  share its `Arc`; old complete pictures are not retained by that history.
  Quiet attachments can intentionally keep roots beyond the rewind window for
  their already-issued pages and annotations. With C attachments the union is
  at most 256 + 32C boundary roots, often much smaller. This is a bound in C, not
  a server-wide memory limit or a bound on world/discovery size.
- Journal records, accepted receipts and derived history indexes retain the
  complete chronology, including abandoned futures. Their memory and validated
  startup work grow with history independently of checkpoint and presentation
  windows. Dropping these records would change replay, retry and history behavior.

The [ownership matrix](../../crates/server/src/retention_tests.rs) exercises
0/100/1,000/10,000 starting records and one/eight modeled attachment owners. Each
owner holds 32 distinct, staggered boundaries, then 128 later waits expire their
engine rewind ownership. It counts unique live `Arc<Boundary>` allocations,
checks that each old root has exactly its presentation owner, and proves every
old root is gone through `Weak::upgrade` after those owners are dropped. The
[Service witness](../../crates/server/src/presentation_history.rs) separately
checks that eight actual attachments with 32 stationary pictures each share one
Game root, and that reset/disconnect remove their own capabilities. Existing
stale-token and old-full-picture-release witnesses remain unchanged.

The matrix also counts snapshot JSON using the existing shared-state codec in
independent batches of at most 257 roots, respecting the production checkpoint
limit. `snapshot_batch_json_bytes` sums those encodings; `snapshot_batches` and
`snapshot_batch_root_limit` make the grouping explicit. The eight-owner retained
stage needs two batches. Sharing is deduplicated within each batch, not across
batches, so this is not a globally pooled encoding or an actual save size. Linux
process RSS is sampled before those temporary capture allocations.
Snapshot batch bytes are a reproducible state-size proxy, **not allocated heap
bytes**: the codec deduplicates values, allocator overhead is absent, and the
archive/indexes/current Game/client views are outside that byte count. Inline
boundary bytes count only the root structs. RSS includes the entire process and
allocator reuse; lack of an immediate RSS fall is not a failed ownership release.
The multi-owner matrix models capability ownership only, not Service/socket CPU,
output queues or complete per-client state.

Each case then persists the ordinary history, captures a checkpoint, opens it
normally, and compares the complete disclosed state. Recovery must load every
retained record and replay zero tail records. Restart timing includes normal
validation and index construction, after a freshly written save has warmed the
filesystem cache; it is not cold-storage startup or a latency gate.

For isolated release samples, build the opt-in `retention_bench` example once,
then run each of the eight history/owner pairs in a separate process. This avoids
linking the complete server unit-test owner on memory-constrained development
hosts. The feature-gated hidden runner and the eight unit tests use the same
[workload implementation](../../crates/server/src/retention_profile.rs), including
exact root ownership/reclamation and normal checkpoint recovery assertions. It
accepts only the documented history sizes and one/eight modeled owners, creates
its own engine, and is absent from ordinary library and server CLI builds. Its
caller supplies an unused save path; the example owns a temporary directory.
For example:

```sh
cargo build -p tor-server --example retention_bench --features retention-profile --release --locked
target/release/examples/retention_bench 10000 8
```

The local-only [`retention_measure.py`](../../scripts/retention_measure.py)
runs 24 independent normal-release processes (eight cases, three repeats). Run it
on the development host, replacing `OUTPUT_DIRECTORY` with an unused directory
inside the ignored local workspace area:

```sh
python scripts/retention_measure.py --output OUTPUT_DIRECTORY
```

It builds and runs
argument tests before sampling, records exact tested merge/head identity, source
manifests, executable hash, toolchain, build configuration, machine/save-volume
fingerprint, every log and exit receipt, and rejects incomplete results. Sampling
starts after all builds finish; do not overlap it with other builds or suites.
Results are head-only diagnostics, not a speedup or universal latency claim.
The driver, benchmark and validator remain available, but there is no hosted
Actions entry point. Keep raw output local; permanent raw publication remains a
separate authorized decision. Canonical correctness qualification is still required.

Local preparation passed the feature-enabled release compilation preflight,
formatting, architecture and documentation checks. Full test-owner builds and
the smaller normal-release server library build were killed by the local host;
a final server-only `codegen-units=256` attempt also failed. No local behavioral
or memory/timing result is claimed from these builds. The local driver requires
normal release settings, not that failed override.

Keep each `retention-sample` JSON record, the source and executable hashes,
exit receipt, toolchain and save-volume machine fingerprint. Repeat complete
cases on the same otherwise-idle host. Ordinary combined CI runs validate the
ownership/recovery assertions; their parallel timings and RSS are not comparable
isolated measurements. No timing or RSS threshold changes gameplay or test success.


#### CH-003 isolated ownership diagnostic (2026-11-05)

[Hosted run 42117066862](https://github.com/KCall360/thresholds-of-ruin/actions/runs/42117066862)
completed all 24 separate-process samples, argument tests and exact ownership /
recovery assertions with no failed samples. Rust 1.99.1 used normal release,
one build job and no incremental compilation, with no release-profile overrides.
The clean tested merge commit was `bbcca7d1081db1d3956ace35c474a6422acb7105`,
tree `6866dcf0fb5912a7ddbeb8df61c352a4fec16584`, for PR head `9def54cf`.
The host was Ubuntu 26.04.1, AMD EPYC 9V45, four reported logical CPUs,
15.6 GiB RAM and ext4/NVMe (fingerprint `513c51c692dd`). Executable SHA-256:
`7a8fc4c722101f34d3d4d68ddda435891e32b299e6262bf12b394145bc7729fa`.

Each case has **n=3**, so nearest-rank p95 equals maximum. RSS columns are
whole-process medians sampled after rewind expiry and after releasing modeled
capability owners. They are not attributable heap-byte counts or peak RSS.

| Starting records | Owners | Retained RSS (MiB) | Released RSS (MiB) | Warm checkpoint reopen p50 / p95 / max (ms) |
| --- | --- | --- | --- | --- |
| 0 | 1 | 21.42 | 22.57 | 10.230 / 10.239 / 10.239 |
| 100 | 1 | 22.29 | 22.73 | 11.332 / 11.742 / 11.742 |
| 1,000 | 1 | 23.60 | 24.02 | 22.214 / 23.438 / 23.438 |
| 10,000 | 1 | 35.56 | 35.96 | 142.919 / 150.680 / 150.680 |
| 0 | 8 | 23.21 | 25.29 | 12.376 / 12.799 / 12.799 |
| 100 | 8 | 23.29 | 25.12 | 14.179 / 14.422 / 14.422 |
| 1,000 | 8 | 25.20 | 26.70 | 24.966 / 25.376 / 25.376 |
| 10,000 | 8 | 36.35 | 37.84 | 146.083 / 146.556 / 146.556 |

For every history size, one owner retained 160 unique boundary roots and eight
owners retained 384 after rewind expiry (128 rewind roots plus 32 per owner).
Dropping those owners reclaimed every expired root, proven by `Weak::upgrade`,
and left exactly 128 roots. Inline root structs fell from 320,000 / 768,000 to
256,000 bytes; these exclude referenced allocations. RSS did not immediately
fall and sometimes rose: temporary codec allocations and allocator reuse remain
part of this staged process, so RSS alone cannot refute the exact reclamation.

At 10,000 starting records, the two-batch eight-owner snapshot-size proxy was
767,718 bytes, falling to 271,347 in one batch after release. Actual checkpoint
JSON was 279,007 bytes; SQLite files were 16,744,448 / 17,113,088 bytes for one /
eight owners. Archive length still increased RSS and reopen cost while the rewind
root count stayed bounded. Reopen loaded all 10,161 / 10,385 retained records
and replayed zero tail records. These are fixture-specific costs, not a leak,
an arbitrary-world memory bound, cold-storage startup or an improvement claim.

The [diagnostic artifact](https://github.com/KCall360/thresholds-of-ruin/actions/runs/42117066862/artifacts/13457368201)
contains raw samples, recomputable summaries, all exit/log receipts and unchanged
source manifests. Its ZIP SHA-256 is
`773719b78698908428efc83d52b13cf421110c9b8ad89dbd1e1e3dec0547080e`.
It has ordinary 14-day CI retention; no permanent raw publication or accepted
headline ledger entry is claimed. The bounded ownership/measurement question is
answered for this workload; full final-head CI remains a separate merge gate.

### Explored-map checkpoint capacity

The existing
[`checkpoint_preserves_queued_admissions_across_both_full_retained_windows` test](../../crates/server/tests/it/checkpoints.rs)
keeps 64 actors, range-16 sight, and both complete retained windows (256 boundaries).
Its logical JSON budget is now 2 MiB; its compressed checkpoint budget remains
1 MiB. The
[`explored_saved_fixture_checkpoint_matches_counting_diagnostic_and_reloads` test](../../crates/server/tests/it/performance_workloads.rs)
keeps the complete eight/256-region traversal, periodic captures and three-record
replay tail, with the unchanged 16 MiB logical budget. No actors, exploration,
retained states, exact recovery comparisons, duplicate retries or queued-work
assertions were removed to meet these limits. Both budgets are bounded regression
contracts, separate from the production codec's unchanged 64 MiB limits.

Both exact tests passed on October 17, 2026 at unchanged source
`899c1e3794953e3d609c4ffc32ba5756c5d439c0`, tree
`c177bbf0cb409a862161c8ede28835b2af6ff5ad`. Their shared server integration-test
executable had SHA-256
`9cbaf38cfa3644a6accf44ebd7f5ae9b303129a9ec6e9b0ef55b69e4b4aefc31`.
It used Rust 1.99.0, the dev profile at opt-level 1 with debug assertions and
overflow checks enabled, and the `service-contract-host` feature. Each test ran
once; these are correctness-run diagnostics, not a release benchmark or matched
before/after timing comparison. The corrected production writer measured:

| Workload | Logical JSON bytes | Compressed checkpoint bytes |
| --- | ---: | ---: |
| 64 actors, both retained windows | 1,541,092 | 188,735 |
| Eight explored regions | 666,872 | 70,319 |
| 256 explored regions | 5,247,096 | 394,708 |

Compressed counting matched actual stored payloads. The existing disclosed-state,
retained-window, duplicate-retry and queued-work recovery assertions passed; the
exploration test replayed exactly three tail records after each reopen.

The first production Rust map representation failed the logical assertions at
20,427,808 bytes for the queue case and 49,987,572 bytes for 256 explored regions.
A read-only Python palette/columns/masks and owner-directory model of those
captures produced 1,541,092 and 5,244,253 logical bytes respectively, round-tripping
all four original map tables: cells, neighbors, witnesses and children. Those
model results remain distinct from the corrected Rust measurements above.

Removing only the queue capture's shared and per-snapshot explored-map fields
left 1,003,010 bytes, only 45,566 bytes below the former 1 MiB logical limit.
That counterfactual retained every other captured value and is not a map-free
baseline execution. The approved 2 MiB queue limit accommodates durable map
knowledge within the unchanged workload; the correction does not change the
navigation codec to recover the old envelope.

The production representation uses a sorted unique appearance palette, explicit
region-local columns, six-neighbor masks, full exceptional/ambiguous evidence and
shared owner directories. Model numbering and Python compression estimates are
not measurements of the Rust serializer's output.

The same correctness runs reported these server-only durations in milliseconds,
rounded to three decimal places:

| Workload | JSON capture/encode | Compressed capture/encode | Checkpoint flush wait | Tail flush wait | Reopen |
| --- | ---: | ---: | ---: | ---: | ---: |
| 64 actors, both retained windows | 68.580 | 76.598 | 89.762 | — | 210.839 |
| Eight explored regions | 10.476 | 18.270 | 19.519 | 0.161 | 109.880 |
| 256 explored regions | 122.057 | 159.352 | 190.742 | 0.174 | 3,059.407 |

The two server tests emit diagnostic `checkpoint_capacity` JSON records when run
with `--nocapture`. `json_capture_encode_ms` and
`compressed_capture_encode_ms` include offline capture, pooling and counting
serialization, without allocating a second encoded payload.
`checkpoint_save_barrier_wait_ms` measures the existing flush call after any
background progress; it is not total checkpoint I/O or total save cost. The
exploration case separately reports `tail_save_barrier_wait_ms`. `reopen_ms`
covers production open/validation and, for exploration, the three-record replay
tail, excluding the subsequent equality assertions. The 256-region reopen took
3.06 seconds including that three-record replay. These wall-clock diagnostics
have no pass/fail timing threshold and do not measure client latency. One run
per case establishes neither a general responsiveness guarantee, performance
parity nor an arbitrary-world capacity bound; matched release measurements and
broader verification remain separate requirements.

### Explored-map neighbor rows

Explored maps once kept every link as its own tree entry keyed by cell and
direction. A representative save holds about 5.5 links per remembered cell, all
of them plain. Each map now keeps one row per source cell: the six-direction
plain mask and any exceptional links, the shape the checkpoint codec already
stored. The save format is unchanged.

Measured on December 5, 2026 in a Linux cloud container with release builds of
`main` (`e851541`) and the change. The save was peaceful-menagerie, seed 7,
checkpoint interval 256, 1,500 waits: 27 maps, 132,001 cells and 726,462 links.

| Measure | `main` | change |
| --- | ---: | ---: |
| Server resident memory after reopen (3 runs each) | 292.6–293.0 MB | 218.8–220.6 MB |
| Reopen to listening, p50 / p95 (n=15, interleaved) | 1,462 / 1,621 ms | 1,293 / 1,370 ms |

`scripts/perf_compare.py origin/main --case r8-a1-h100-durable --case
r8-a8-h100-durable --order balanced --rounds 4` left every deterministic count
unchanged. Command latency p50 changed by −5.9% (a1) and −2.6% (a8), and p95 by
−3.9% and −3.1%. Restart replay p50 changed by −14.5% and −19.7%, but with four
samples per side its spread does not establish a direction.

Short 300-wait saves generated by both builds wrote byte-identical explored-map
checkpoint sections: 38 maps and 177,515 cells. Exceptional links did not occur
in these saves; unit tests cover them against a one-entry-per-link model.

### Witnessed preparation availability

Ordered resolution validates every pending owner's work after every action. In
the active-mob workload most of those checks see unchanged inputs: a probe on
`main` found the owner and target records, their clocks and the scene unchanged
between successive checks of the same owner in 91% of 240,000 checks, and the
answer unchanged in 99.96%. The check itself was 13% of profiled time, mostly
creature time projection and melee contact. Ordinary melee work now reuses an
available answer under a complete witness; see
[witnessed preparation availability](../architecture/simulation.md#witnessed-preparation-availability).

Measured on December 5, 2026 in a Linux cloud container with
`scripts/perf_compare.py origin/main --case active-mobs --rounds 3 --order balanced`
(`main` `85dc433`, 3 ABBA rounds, `r20-ai100-s64`):

| Metric | n | `main` p50 / p95 | change p50 / p95 |
| --- | ---: | ---: | ---: |
| Player cycle | 192 | 272.3 / 316.5 ms | 251.4 / 291.0 ms (−7.7% / −8.1%) |
| AI command | 38,100 | 1.149 / 1.791 ms | 1.037 / 1.675 ms (−9.7% / −6.5%) |
| Workload | 3 | 17,357 / 17,568 ms | 16,037 / 16,170 ms (−7.6% / −8.0%) |

Every deterministic count matched except the intended ones: 955,656 of
1,037,800 ordered checks (92.1%) reused an answer, owner projections fell from
1,042,500 to 86,844 and body-cell resolutions from 2,777,745 to 1,822,089.
Save time (n=3 per side) read +13.7% p50; the change does not touch saving, and
three samples do not establish a direction.

### Resolved anatomy and projection validation

Per-action observer projection validation looked up every anatomy socket by
name in the rules, for every observer, on both the committed game and the
candidate. A callgrind profile of 16 active-mob steps on `main` attributed 11.7%
of all instructions to that validation, 9.4% to the B-tree slot searches alone
(12 per call, about 311 instructions each). Actors now hold a resolved
`Anatomy`, so the check is a type invariant; rules index definitions in hash
maps. See
[observer projection validation](../architecture/simulation.md#observer-projection-validation).

Measured on December 5, 2026 in a Linux cloud container with
`scripts/perf_compare.py origin/main --case active-mobs --rounds 3 --order balanced`
(`main` `c2e7b3f`, 3 ABBA rounds, `r20-ai100-s64`):

| Metric | n | `main` p50 / p95 | change p50 / p95 |
| --- | ---: | ---: | ---: |
| Player cycle | 192 | 288.1 / 354.9 ms | 270.1 / 327.4 ms (−6.2% / −7.7%) |
| AI command | 38,100 | 1.174 / 2.072 ms | 1.076 / 1.916 ms (−8.3% / −7.5%) |
| Workload | 3 | 18,297 / 19,135 ms | 17,186 / 17,540 ms (−6.1% / −8.3%) |

Every deterministic count matched. Both sides ran slower than the
[previous comparison](#witnessed-preparation-availability) on the same machine
fingerprint, so compare only within one run. The player cycle remains above
the 200 ms a 5Hz move allows.

### Dense cell summaries (rejected) and melee component orders

A derived per-region array of cell summaries answered `contains`, `terrain`,
door, passage, named-stair and physical-join lookups without the world's
location-keyed B-trees. In callgrind it cut active-mob AI-loop instructions by
only 2.6%: the world's own lookups were about 7% of the loop, and most remaining
location-keyed searches belong to simulation maps such as travel's known edges.
Wall time got worse, likely from allocating and touching fresh summary arrays,
including one set per restored rewind world. It was removed. Measured with
`scripts/perf_compare.py origin/main --case active-mobs --rounds 5 --order balanced`
(`main` `2c9b76b`, `r20-ai100-s64`, December 6, 2026, Linux cloud container):

| Change | Metric | `main` p50 / p95 | change p50 / p95 |
| --- | --- | ---: | ---: |
| Cell summaries | AI command | 1.029 / 1.755 ms | 1.038 / 1.878 ms (+0.9% / +7.0%) |
| Cell summaries | Player cycle | 252.3 / 307.1 ms | 259.6 / 319.6 ms (+2.9% / +4.1%) |
| Cell summaries | Resume | 1,133.6 ms | 1,326.4 ms (+17.0%) |
| Melee orders only | AI command | 1.023 / 1.758 ms | 1.029 / 1.770 ms (+0.6% / +0.7%) |
| Melee orders only | Player cycle | 254.2 / 302.8 ms | 255.6 / 303.6 ms (+0.6% / +0.3%) |
| Melee orders only | Resume | 1,124.3 ms | 1,093.9 ms (−2.7%) |

`melee_neighbor_frame` now walks each distinct order of a delta's nonzero
components once instead of all six orders; its results match the six-order walk
(see [canonical melee contact](../architecture/geometry.md#canonical-melee-contact)).
That change is within noise on this workload. Every deterministic count matched
in both comparisons.

### Change-driven detection, preparation skips and shared tables

Three follow-ups to the
[affected-observer index](../plans/affected-observers.md#follow-up-change-driven-detection-preparation-skips-and-shared-tables)
together were compared with
`scripts/perf_compare.py 7ea3bfea --case active-mobs --rounds 5 --order balanced`
on December 7, 2026 in a Linux cloud container (head `21027705`, `r20-ai100-s64`):

| Metric | n | base p50 / p95 | change p50 / p95 |
| --- | ---: | ---: | ---: |
| Player cycle | 320 | 218.1 / 265.1 ms | 179.4 / 226.7 ms (−17.7% / −14.5%) |
| AI command | 63,500 | 0.898 / 1.502 ms | 0.714 / 1.328 ms (−20.6% / −11.6%) |
| Workload | 5 | 14,115 / 14,349 ms | 11,475 / 12,735 ms (−18.7% / −11.2%) |

Gameplay outcome counts (moves, strikes, saved bytes) matched; the work counters
that changed are the ones the follow-ups skip. The median player cycle is now
under the 200 ms a 5 Hz move allows; the p95 is not. These results are not in
the [ledger](../../perf/ledger.jsonl): a ledger line needs an uploaded raw bundle.

### Planning settle reuse, linked-region cache and incremental walks

Three follow-ups to the
[pin settling findings](../plans/affected-observers.md#pin-settling-findings)
were compared with
`scripts/perf_compare.py db263dc --case active-mobs --rounds 5 --order balanced`
on December 11, 2026 in a Linux cloud container (`r20-ai100-s64`):

| Metric | n | base p50 / p95 | change p50 / p95 |
| --- | ---: | ---: | ---: |
| Player cycle | 320 | 207.6 / 240.1 ms | 194.1 / 225.5 ms (−6.5% / −6.1%) |
| AI command | 63,500 | 0.840 / 1.326 ms | 0.768 / 1.240 ms (−8.6% / −6.5%) |
| Workload | 5 | 13,310 / 13,651 ms | 12,333 / 12,683 ms (−7.3% / −7.1%) |

Gameplay outcome counts (moves, strikes, saved bytes) matched. Of 12,764
planning settles whose proposed sets matched the previous ones, 12,674 reused
its result; contribution bucket visits fell from 765,840 to 1,800. Each such
check takes a mutation frame, so `mutation_frames` doubled. In this measured window every linked-region lookup
hit the per-world cache.

On the 16-step bench under callgrind (3,156 planning settles), the run fell
from 18.22B to 17.28B instructions, and planning from 1.92B to 0.92B. Only 27
planning settles ran. The reuse checks cost about 290K instructions each,
against about 610K for a settle. Recomputing the supplemental closure was
0.33B of that, the mutation frame 0.19B, refreshing the contribution index
0.17B, comparing buckets 0.10B and reference points 0.04B. These results are not in the
[ledger](../../perf/ledger.jsonl): a ledger line needs an uploaded raw bundle.

The settle reuse measured here was later removed: with event-driven residency
a command settles only when it may need a region or a release is due, so
there is rarely a previous settlement to reuse. The linked-region cache and
incremental walks remain.

### Contact endpoint reuse, relocation index and borrowed perception

Three follow-ups to the
[remaining per-command costs](../plans/affected-observers.md#pin-settling-findings)
were compared with
`scripts/perf_compare.py d50860a --case active-mobs --rounds 5 --order balanced`
on December 12, 2026 in a Linux cloud container (`r20-ai100-s64`):

| Metric | n | base p50 / p95 | change p50 / p95 |
| --- | ---: | ---: | ---: |
| AI command | 63,500 | 0.769 / 1.235 ms | 0.733 / 1.244 ms (−4.6% / +0.7%) |
| Player command | 320 | 2.416 / 10.165 ms | 2.076 / 7.304 ms (−14.1% / −28.1%) |
| Player cycle | 320 | 194.7 / 220.5 ms | 188.7 / 218.5 ms (−3.1% / −0.9%) |
| Workload | 5 | 12,447 / 12,503 ms | 12,003 / 12,303 ms (−3.6% / −1.6%) |

Every gameplay and work count matched except contact endpoints: of 6,937
recomputations, 6,817 now reuse the cached result because the source and the
bodies beside it are unchanged (`contact_neighborhood_reuses`). The changes are:

- **Contact endpoints.** An observer's cached endpoints are keyed by the source's
  visibility version and the occupants of the cells beside its body, rather
  than the global visibility epoch (see
  [geometry](../architecture/geometry.md)). Each recomputation cost about 200K
  instructions.
- **Relocation index.** The supplemental relocation closure visits only actors
  the actor store indexes as able to add a region, instead of every actor (see
  [streaming performance](../architecture/streaming.md#performance)).
- **Borrowed perception.** `Actor::perception` returns a reference, so
  awareness and disclosure no longer clone perception capabilities per call.

Under callgrind on the 16-step bench with only the per-command AI loop
collected, the loop fell from 8.08B to 7.31B instructions (−9.5%). Before,
contact endpoints cost 0.33B, the relocation closure 0.21B and perception
clones 0.14B. Afterwards, the closure and the clones each fall below
callgrind's 0.1% listing threshold. The two profiles come from builds with
different debug information, so per-function attribution is approximate.
These results are not in the [ledger](../../perf/ledger.jsonl): a ledger line
needs an uploaded raw bundle.

### Route rows and scheduler reuse

Two follow-ups were compared with
`scripts/perf_compare.py eaf727e --case active-mobs --rounds 5 --order balanced`
on December 12, 2026 in a Linux cloud container (`r20-ai100-s64`):

| Metric | n | base p50 / p95 | change p50 / p95 |
| --- | ---: | ---: | ---: |
| AI command | 63,500 | 0.757 / 1.387 ms | 0.736 / 1.296 ms (−2.8% / −6.5%) |
| Player command | 320 | 2.130 / 8.088 ms | 2.064 / 7.241 ms (−3.1% / −10.5%) |
| Player cycle | 320 | 193.9 / 242.7 ms | 187.3 / 221.6 ms (−3.4% / −8.7%) |
| Workload | 5 | 12,709 / 12,838 ms | 11,992 / 12,459 ms (−5.6% / −2.9%) |

The base side's round-to-round spread was wide (workload 11,861 to 12,838 ms),
so treat the timing deltas as approximate. Every gameplay and work count
matched. The changes are:

- **Route rows.** A route search reads each cell's six remembered edges, and
  whether each lands on a known open cell, once per search (see
  [remembered routing](../architecture/perception.md)). Before, every step
  re-read them; a diagonal took up to four edge and two cell lookups.
- **Scheduler reuse.** Each copy of the game keeps its last next-actor answer
  and reuses it while the actor store's publication head, the clock, the
  frozen actors and the input-boundary actors match (see the
  [simulation cycle](../architecture/simulation-cycle.md) and the
  [TLA+ model](../../specs/tla/scheduler-memo/README.md)). Of 127,320 queries,
  113,833 reused an answer and 13,487 scanned.

Under callgrind on the 16-step bench with only the per-command AI loop
collected, the loop fell from 7.31B to 6.86B instructions (−6.1%). Route search
fell from 0.92B to 0.74B: knowledge-map edge lookups from 0.40B to 0.17B. The
remaining step cost is mostly the per-search row map itself, about 200
instructions per lookup over 1.06M lookups. The scheduler fell from 0.33B to
below callgrind's 0.1% listing threshold. These results are not in the
[ledger](../../perf/ledger.jsonl): a ledger line needs an uploaded raw bundle.

### Footprint region index and batched exclusion

The awareness and preparation skip checks were compared with
`scripts/perf_compare.py d31466e --case active-mobs --rounds 5 --order balanced`
on December 12, 2026 in a Linux cloud container (`r20-ai100-s64`):

| Metric | n | base p50 / p95 | change p50 / p95 |
| --- | ---: | ---: | ---: |
| AI command | 63,500 | 0.713 / 1.198 ms | 0.692 / 1.181 ms (−3.0% / −1.4%) |
| Player command | 320 | 2.006 / 7.219 ms | 1.999 / 6.942 ms (−0.3% / −3.8%) |
| Player cycle | 320 | 182.1 / 211.3 ms | 175.3 / 204.8 ms (−3.7% / −3.1%) |
| Workload | 5 | 11,536 / 11,898 ms | 11,193 / 11,647 ms (−3.0% / −2.1%) |

Every gameplay and work count matched, including the unaffected preparation
owners (736,291), attack listeners (510,325) and awareness observers (277,021). The shared footprint index now
also maps each region to the observers whose footprint touches it, and a caller
asks once for every candidate's skip decision instead of once per candidate
(see the [simulation cycle](../architecture/simulation-cycle.md)). The batched
check walks the sorted candidates alongside the observers touching the changed
regions, the index entries and the actor store's mutation stamps. Observers that
are hallucinating no longer get an index entry, so a matching stamp alone shows
the observer is unchanged and the check needs no actor lookup. Debug builds
compare each batched answer with the per-observer check and verify the region
map against the entries.

Under callgrind on the 16-step bench with only the per-command AI loop
collected, the loop fell from 6.86B to 6.67B instructions (−2.7%). The
per-observer check had cost 0.28B over 640K calls, mostly in three map lookups;
the region overlap test itself was about 0.045B, so a region map alone would
have saved little. Attack awareness fell from 0.44B to 0.37B, the affected
observer query from 0.18B to 0.12B and awareness reconciliation from 0.67B to
0.65B; preparation availability stayed at 0.29B. A first version that dropped
the callers' cheaper filters checked 594K more candidates and was slower, and
refreshing an entry whose regions had not changed now leaves the region map
alone. No TLA+ model was added: the skip rule and its soundness across game
copies are unchanged, and the region map changes only together with the
entries, under the same lock. These results are not in the
[ledger](../../perf/ledger.jsonl): a ledger line needs an uploaded raw bundle.

### Real-server session costs and the allocator

The direct `active_mob_bench` does not run the session layer. To see the stock
server's own costs, the release `tor-server` from `5fb1efa` ran under callgrind
for 12 real headless moves on the active-mobs workload (a diagnostic driver,
not the acceptance driver, because callgrind exceeds its 30-second waits).
`Service::step` took 6.33B instructions: 5.0B in the engine's intention
execution, matching the direct bench's profile, and 0.96B (15%) in
`action_result_update`, the per-action client update. Every AI turn commits
twice, once to admit its decision and once to execute it, and each commit
rebuilds the connected player's semantic observation (0.41B) and captures
outcome facts (0.20B). Software SHA-256 also appears prominently, but the
measurement host has SHA-NI and `sha2` detects it at run time; callgrind hides
the feature, so that cost is not representative.

Two exact changes reduce the per-action update:

- **Door discovery.** Outcome capture compared each newly visible door with the
  cell's earlier state through a sorted map of every earlier visible cell,
  built on every action. It now indexes only the keys of cells that are doors
  now, keeping the last earlier cell with each key as before. A test pins the
  previous behavior for known doors, unseen cells, open floor, shared doors and
  repeated earlier keys.
- **Cell key memo hashing.** The per-observer memo of opaque cell keys used the
  keyed default hasher. It now uses an unkeyed multiply-rotate hasher: its keys
  are the observer's own visible cells, and the memo is only probed and pruned,
  never iterated into output.

On the same 12 moves `Service::step` fell from 6.33B to 6.08B (−3.9%):
`action_update` from 0.86B to 0.61B, the semantic observation from 0.41B to
0.35B and cell keys from 0.15B to 0.08B, while engine execution was unchanged.

The engine's remaining per-command cost is diffuse but allocation-heavy. With
the release bench binary from `5fb1efa` run alternately under glibc and with
jemalloc preloaded (`LD_PRELOAD`, no code change; three to four rounds each on
the same container):

| Variant | AI command p50 | Player cycle p50 | Workload p50 |
| --- | ---: | ---: | ---: |
| jemalloc | −12.2% | −10.4% | −11.5% |
| glibc `tcache_count=4096` | −2.9% | −2.4% | −3.5% |
| glibc larger mmap/trim thresholds | +0.2% | +1.9% | −0.9% |

Freeing replaced history on a background thread was also tried: each
publication handed its old rewind history and game to a reclaim thread. Under
glibc it was slower (AI command p50 +10.9%, player cycle +9.3%, projection
roughly doubled), because frees from another thread return memory to the
arena the command thread then cannot reuse locally. With jemalloc the same
change gave −18.4% AI command and −16.3% player cycle against glibc without it.
jemalloc does not support the MSVC Windows target, so mimalloc (`0.1.52`,
default features off, installed as the server library's `#[global_allocator]`)
was measured as the portable candidate. A later four-round run alternated all
five arms in each round against the same glibc base:

| Variant | AI command p50 / p95 | Player cycle p50 / p95 | Workload p50 |
| --- | ---: | ---: | ---: |
| jemalloc | −13.6% / −13.1% | −15.4% / −7.6% | −13.6% |
| mimalloc | −12.8% / −16.6% | −14.1% / −19.0% | −14.3% |
| mimalloc and reclaim thread | −18.9% / −15.6% | −17.7% / −21.3% | −19.1% |
| jemalloc and reclaim thread | −21.4% / −25.4% | −21.7% / −24.1% | −24.2% |

mimalloc also cut projection p50 by 21%, against 5% for jemalloc. Neither
allocator nor the reclaim thread is adopted: a different global allocator is a
new runtime dependency, which needs the maintainer's authorization, and the
reclaim thread only pays with such an allocator.

### Control contacts and changed-actor frames

Two exact engine changes were compared with
`scripts/perf_compare.py 17939c6 --case active-mobs --rounds 5 --order balanced`
on December 12, 2026 in a Linux cloud container (`r20-ai100-s64`):

| Metric | n | base p50 / p95 | change p50 / p95 |
| --- | ---: | ---: | ---: |
| AI command | 63,500 | 0.739 / 1.450 ms | 0.718 / 1.388 ms (−2.9% / −4.3%) |
| Player cycle | 320 | 188.0 / 246.1 ms | 185.0 / 231.3 ms (−1.6% / −6.0%) |
| Workload | 5 | 12,254 / 12,854 ms | 12,067 / 12,145 ms (−1.5% / −5.5%) |

Every gameplay and work count matched except body-cell resolutions, which fell
from 1,892,567 to 567,367. The changes are:

- **Control contacts without a ground scare.** After every action the engine
  reconciled scare-scroll contacts for every actor. With no ground scare loaded
  it only clears obsolete receipts, but it still resolved each actor's body
  into a cell list to keep reporting an unresolvable body. That pass now visits
  only AI actors, in the same id order, and checks whether a body resolves
  without building the list; a single-cell body always resolves.
- **Changed actors only.** The settle memo and the contribution index read a
  mutation frame's changed actor ids, never their composed placements. The
  frame now carries the sorted ids from the publication ledger, without merging
  each change along the chain. Item changes, whose locations the contribution
  index reads, are still composed.

Under callgrind on the 16-step bench with only the per-command AI loop
collected, the loop fell from 6.67B to 6.46B instructions (−3.2%): control
contacts from 0.24B to 0.14B, the mutation frame from 0.19B to 0.12B and the
settle step from 0.56B to 0.46B. These results are not in the
[ledger](../../perf/ledger.jsonl): a ledger line needs an uploaded raw bundle.

### Attack listeners and route rows

Two further exact changes were compared with
`scripts/perf_compare.py f01377c --case active-mobs --rounds 5 --order balanced`
on December 12, 2026 in a Linux cloud container (`r20-ai100-s64`):

| Metric | n | base p50 / p95 | change p50 / p95 |
| --- | ---: | ---: | ---: |
| AI command | 63,500 | 0.667 / 1.149 ms | 0.655 / 1.137 ms (−1.8% / −1.1%) |
| Player cycle | 320 | 171.4 / 198.5 ms | 167.8 / 195.7 ms (−2.1% / −1.4%) |
| Workload | 5 | 10,848 / 11,235 ms | 10,714 / 10,941 ms (−1.2% / −2.6%) |

Actor reference vectors fell from 283,575 to 36,220 and their rows from
596,957 to 80,280. Every other work count was equal. The changes are:

- **Attack listeners.** Each strike asks every listener its footprint does not
  exclude whether it heard the attack or sees the attacker. That needed only
  the attacker's own reference, but each listener built its whole reference
  view first. The attacker's reference is now read on its own from the same
  scene and classification, and only a listener that heard or saw the attack
  builds the full view for its other cues.
- **Route rows.** A route search reads each visited cell's six edges once. A
  cell's edges are adjacent in the edge map's key order, so one ordered range
  over the cell's region bucket now replaces six lookups through the region
  and chunk directories.

### Route search tables and repeated lookups

Three more exact changes were compared with
`scripts/perf_compare.py f7b949d --case active-mobs --rounds 5 --order balanced`
on December 12, 2026 in a Linux cloud container (`r20-ai100-s64`):

| Metric | n | base p50 / p95 | change p50 / p95 |
| --- | ---: | ---: | ---: |
| AI command | 63,500 | 0.666 / 1.175 ms | 0.635 / 1.186 ms (−4.6% / +1.0%) |
| Player cycle | 320 | 169.1 / 206.7 ms | 163.5 / 201.7 ms (−3.3% / −2.4%) |
| Workload | 5 | 10,735 / 11,307 ms | 10,500 / 11,329 ms (−2.2% / +0.2%) |

Every work count was equal. The tails moved within their round-to-round
ranges, so the instruction count is the steadier figure: under callgrind on
the 16-step bench, with only the per-command AI loop collected, the same two
binaries ran 6.21B and 5.93B instructions (−4.5%). Route search alone fell
from 0.63B to 0.45B. The changes are:

- **Route search tables.** A search's row, distance, predecessor and settled
  tables are only probed by key; the ordered queue alone decides the search.
  They are now hash maps with the unkeyed identity hasher, which also hashes
  fixed-width integers directly. A regression test keeps nearby route nodes
  apart and spread across a table's low bits.
- **One scene per attack listener.** The sound check and the attacker's
  reference now share the listener's scene instead of validating it twice.
- **One actor lookup per eligibility check.** Awareness eligibility reads the
  voluntary-input restriction from the actor it has already looked up.

A fourth change, in the same commit and not in that comparison, finds a
waiting preparation's owner once rather than three times when deciding which
owners a pass may skip. With it the loop ran 5.87B instructions, a further
−1.0%. A route search's expansion now also reads the expanded node's row once
for all ten steps rather than once per step and side, which took route search
from 0.450B to 0.424B and the loop from 5.870B to 5.845B (−0.4%).

Merging each ledger node's sorted keys with the standard library's stable
sort, which detects sorted runs, was also tried. It raised the changed-actor
list from 0.115B to 0.138B instructions and was reverted: these runs are
short, and the stable sort pays for a scratch buffer.

### Single-subject disclosure without scene copies

A single-subject disclosure, used by event-origin capture for each strike and
by `actor_disclosure`, copied the observer's cached scene and eye sight into
fresh vectors, then built an ordered set of the eye-sight locations to test the
subject's few body cells against it. Both callers now read the shared cached
scene, and the eye test scans the eye-sight cells directly; a full projection
still shares its index. Under callgrind on the 16-step bench the per-command
AI loop fell from 5.845B to 5.705B instructions (−2.4%). The single-subject
disclosure path had cost about 0.15B inclusive and now falls below the
profile's reporting threshold. The scene copy counter falls with it.

### Cumulative comparison from `main`

The December 11–12 work from settle reuse onward was compared as a whole with
`scripts/perf_compare.py db263dc --case active-mobs --rounds 5 --order balanced`
(head `b38ae0b`, `r20-ai100-s64`, Linux cloud container):

| Metric | n | `main` p50 / p95 | head p50 / p95 |
| --- | ---: | ---: | ---: |
| AI command | 63,500 | 0.896 / 1.520 ms | 0.617 / 1.124 ms (−31.1% / −26.0%) |
| Player cycle | 320 | 223.2 / 268.0 ms | 159.4 / 191.0 ms (−28.6% / −28.7%) |
| Workload | 5 | 14,236 / 14,717 ms | 10,177 / 10,557 ms (−28.5% / −28.3%) |

Gameplay counts (moves, strikes, saved bytes) matched. The counters that
changed are the work the changes skip, such as body cell resolutions (1,906,081
to 567,367), contact route probes (180,362 to 3,120) and copied scene cells
(7,662,056 to 1,199,816). Mutation frames doubled (12,764 to 25,528) and
unknown frames rose from 50 to 100. The bench's
player cycle p95 is now under the 200 ms a 5 Hz move allows, but the real-client
driver's paced next-ready time, which also includes the network client and
journal, is not; see the
[real-client results](#real-client-acceptance-december-12-2026).

### Remaining AI-loop costs

At `b38ae0b`, callgrind on the 16-step bench put the per-command AI loop at
5.71B instructions. These are the largest remaining parts, with what was
learned about each:

| Part | Instructions | Notes |
| --- | ---: | --- |
| Preparation passes | 1.32B | Two passes per action each visit about 48 owners. Strikes are 0.49B of it, and the availability check is 0.26B, a third of which projects the target's whole actor to its clock to test death. An exact cheaper death test would need a second copy of the actor-clock rules. |
| Awareness reconciliation | 0.59B | Mostly scene validation (321,148 witnesses, 0.12B) and fresh illuminated scenes; eligibility is now one actor lookup. |
| Region settle | 0.46B | Region contributions 0.16B, the changed-actor frame 0.12B and contribution reads 0.09B. |
| Route search | 0.42B | The row table hits and fresh rows' cell lookups remain. |
| History drops | 0.30B | Retired games free their own dirty-actor sets and contribution caches. Under glibc, freeing them on another thread was slower; see the allocator results above. |
| Journal admission | 0.24B | Encoding is 0.16B, and admission needs the encoded size synchronously. |
| AI ability choice | 0.25B | Its strike plan makes the same reach check (0.08B). Across both callers, projecting a target's actor to its clock costs 0.13B over 38,262 calls, half of it cloning the actor. A memo would also have to depend on sensed hostility, which the projection reads when an engagement expires. |

On the real-server path, the per-client action update was 0.72B of the 5.36B
`Service::step` in the 12-move run. Its semantic observation was 0.35B, mostly
the keyed outcome observation (0.25B over 2,313 builds). Each build keys about
94 cells, and each key is returned as a cloned string (0.07B in all). The
protocol's outcome cell owns its key, so removing that clone would mean a
shared-string field in the protocol type, which wasn't worth 1% of the step.
The observation's SHA-256 target digests look larger under callgrind than they are, because callgrind
cannot see the SHA instructions the release build uses.

Allocation is spread across all of these. A different global allocator (about
13–14% on its own, and about 19% with background reclamation) was the largest
single measured option; it was later adopted (see
[allocator on merged `main`](#allocator-on-merged-main-december-12-2026)).


### Real-client acceptance, December 12, 2026

The [real-client driver](#active-mob-workload) ran 60-second paced and burst
phases at 5 Hz against release builds of `main` (`db263dc`) and `5e35f0f`,
alternated as main, head, head, main in one Linux cloud container:

| Build | Paced completed Hz | Request to next ready p50 / p95 | Burst headroom |
| --- | ---: | ---: | ---: |
| `main` | 3.64, 3.41 | 275 / 318 ms, 287 / 353 ms | 0.71, 0.76 |
| `5e35f0f` | 4.47, 4.60 | 220 / 276 ms, 216 / 256 ms | 0.95, 0.90 |

Neither meets the provisional load target. Sustained 5 Hz needs a burst
headroom above 1 and a next-ready time under the 200 ms each move allows, so
the head is 5–10% short of the rate. The target's latency bounds (p95 under
100 ms, p99 under 200 ms) remain about 2.5 times away.

Two later runs at `1c4f4d5`, whose simulation work matches `b38ae0b`, completed
4.52 and 4.53 Hz paced, with next-ready p50 / p95 of 220 / 265 ms and
218 / 266 ms and burst headroom of 1.01 and 0.93. They weren't alternated with
`main`, so they show only that the later hot-path changes left the real-client
rate within this run-to-run spread. The target's latency bounds still fail.

The same 12-move real-server callgrind run as in
[real-server session costs](#real-server-session-costs-and-the-allocator),
with 2,312 executed intentions each time, put `Service::step` at 6.33B
instructions at `5fb1efa`, 6.08B after `17939c6`, and 5.36B at `b38ae0b`. Of
the last, simulation execution is 2.60B and per-client action updates are
0.72B.

The rest is engine work around each intention. Committing each player
candidate was 0.57B. That covers about 0.17B dropping retired boundary
snapshots, 0.16B admission and 0.15B region preloading. Resolving each action's
transition was another 0.53B, and staging region transitions 0.51B, mostly
per-intention settling (0.35B) and horizon planning (0.08B). Admitting the 2,300 AI
intentions was 0.40B. Callgrind attributes shared callees to every caller, so
only these top-level figures add up: 2.60B, 0.57B, 0.53B and 0.51B make up the
4.28B of intention execution. Freeing the retired snapshots is the work the
background reclamation prototype moved off the step.

### Allocator on merged `main`, December 12, 2026

At `main` `6f06b91`, the prototype's mimalloc global allocator, alone and with
background reclamation of replaced boundaries and games, was rebuilt from the
uncommitted patch and compared with the system allocator. Four balanced rounds
of the `r20-ai100-s64` benchmark gave:

| Build | Workload p50 | Player cycle p50 / p95 | AI command p50 / p95 |
| --- | ---: | ---: | ---: |
| System allocator | 8,658 ms | 133.3 / 156.9 ms | 0.516 / 0.924 ms |
| mimalloc | −12.4% | −12.2% / −11.8% | −12.8% / −10.2% |
| mimalloc and reclamation | −19.2% | −18.9% / −18.7% | −21.6% / −16.0% |

Every gameplay count matched. The state digest and checkpoint size differ
between any two runs, including two runs of one build, so they don't compare
allocators. Peak process memory in one benchmark run was 196 MiB with the
system allocator, 262 MiB with mimalloc and 247 MiB with reclamation.

The real-client driver alternated system-allocator and mimalloc-with-reclamation
servers, two runs each, with a headless client freshly built from the same
`main`:

| Server | Paced Hz | Next ready p50 / p95 / p99 | Burst headroom | Server RSS peak / end |
| --- | ---: | ---: | ---: | ---: |
| System allocator | 5.00, 5.00 | 169–170 / 195–199 / 202–209 ms | 1.27, 1.26 | 315 / 315 MiB |
| mimalloc and reclamation | 5.00, 5.00 | 142–144 / 162–163 / 171 ms | 1.46, 1.50 | 358 / 325–328 MiB |

Both sustain 5 Hz. Neither meets the provisional target, whose next-ready p95
bound is 100 ms; with the allocator, the p99 bound of 200 ms is met. Server
memory grew by about 255 MiB over each run with either allocator.

The two runs at `1c4f4d5` above used a headless client built at the start of
that day's work: the build that refreshed their server didn't rebuild the
client. The provenance of the client in the `main` / `5e35f0f` pair wasn't
recorded. Each pair shared one client, but absolute rates from those runs don't
compare with these. The
`r20-ai100-s64` benchmark itself was unchanged from `b38ae0b`: every gameplay
count matched, and its timings differed by about 2%. Which later `main` change
moved the real-client rate hasn't been isolated.

The maintainer then approved the dependency. The `tor-server` binary and the
`active_mob_bench` example declare mimalloc as their global allocator and opt
in to background reclamation; tests and other tools keep the system allocator
and free inline. Both crates are MIT licensed, which the dependency policy
allows. Results measured from `active_mob_bench` from here on include the
allocator, so compare them only with other measurements that do.

### AI admission and region plan reuse, December 12, 2026

The 12-move real-server callgrind run was repeated on `main` `52133ed`, which
includes the allocator and background reclamation. `Service::step` was 4.85B
instructions for 2,312 executed intentions and 2,300 AI admissions. The largest
parts were AI choice (0.59B), awareness reconciliation (0.59B) and the
per-client action updates after both of each AI turn's commits (0.64B).

Admitting the AI intentions was 0.35B, about 7% of the step:

| Part | Instructions | Notes |
| --- | ---: | --- |
| Admission commit | 0.20B | Region preload planning 0.07B, journal admission 0.03B and map disclosure 0.02B. |
| Client update | 0.09B | Rebuilds each attached observer's semantic view after the commit. |
| Entry identity | 0.03B | |
| Candidate capture | 0.02B | |

An admission changes only the intention queue, yet it repeated the region
planning of the commit before it. Every commit asks for the same few horizon
plans: one per reference point at each radius, and the loaded set's one-hop
preload. A plan depends only on the region catalog, which never changes once
built, and on its roots, hop count and active set. The engine now keeps up to
256 walked plans by those inputs and returns a kept plan, with its work counts,
for equal inputs. Tests compare every kept plan with a fresh walk, including
inputs that differ only in hops or the active set, and check that the memo
starts over when full.

On the same 12 moves `Service::step` fell from 4.85B to 4.68B (−3.5%).
Admission fell from 0.35B to 0.30B, preload planning from 0.14B to 0.05B and
horizon planning from 0.08B to 0.02B; plan walks themselves fell from 0.18B
to almost nothing. Four balanced rounds of the `r20-ai100-s64` benchmark
against `52133ed` gave:

| Metric | p50 | p95 |
| --- | ---: | ---: |
| Workload | −3.3% | −3.1% |
| Player cycle | −4.6% | −2.3% |
| AI command | −3.8% | −3.5% |

Every gameplay and work count matched. The benchmark doesn't start the
preloader, so its gain is horizon planning alone.

Most of the rest of admission is a second commit for each AI turn: one admits
the decision and one executes it, each with its own journal entry, rewind
boundary and client update. Merging them would change the journal format, so it
needs the maintainer's decision. The maintainer approved that change, described
[next](#one-record-per-ai-turn-december-13-2026).

### One record per AI turn, December 13, 2026

Save format 98 journals each AI turn as one record. The engine admits the AI's
decision and executes it in the same candidate. It commits one start or failure
record that names itself as its admission, stored as `"^0"`. Replay and
checkpoint recovery admit the decision again before executing it. No AI
decision is queued between steps any more, so a turn that fails is discarded
whole. The session then pauses autonomy instead of retrying the same queued
choice. Human, travel and pickup admissions keep their separate records.

On the 12 real moves, `Service::step` fell from 4.68B to 4.36B instructions
(−6.9%), and the per-client updates after each commit from 0.64B to 0.55B. Four
balanced rounds of the `r20-ai100-s64` benchmark against `2e852ea` gave:

| Metric | p50 | p95 |
| --- | ---: | ---: |
| Workload | −9.4% | −11.7% |
| Player cycle | −10.9% | −8.1% |
| AI command | −10.7% | −8.9% |

Every gameplay count matched. The changed counts are the expected ones:

| Count | Before | After |
| --- | ---: | ---: |
| Journal records | 25,464 | 12,764 |
| Journal bytes | 11.6 MB | 8.0 MB |
| Game clones | 63,716 | 38,304 |
| Map disclosure examinations | 66,664 | 53,964 |
| Records replayed on recovery | 888 | 476 |

Recovery of the benchmark save took 438 ms instead of 557 ms in the compared
run.

### Parallel per-observer reads, December 12, 2026

With diagnostic spans, one `r20-ai100-s64` run at `c6ab99d` took 6.9 s. The
per-actor read loops were awareness reconciliation (375 ms over 13,252 calls,
about 28 µs each), preparation availability checks (546 ms over 301,509 owner
checks, about 1.8 µs each), control contacts (161 ms) and affected-observer
checks (82 ms).

A prototype ran awareness reconciliation's read-only part on worker threads.
Before the sequential pass, it found every due observer's subjects (its scene
and the actors it classifies) together. The pass then used each result only
while the world's perception snapshot, the light emitters and every actor's
visibility and perception revisions were unchanged, and no earlier observer
had woken. Contests, random draws and actor writes stayed in their original
order. Work counts made ahead were set aside and added back when a result was
used. `Game` is already `Send` and `Sync`, and the scene cache is behind a
mutex. The workspace forbids `unsafe` code, so a persistent pool over borrowed
game state needs a library; the prototype used `rayon`.

The prototype was exact on the benchmark: every count matched, and all 84,799
results computed ahead, in 3,719 batches of about 23 observers, were used.
It was slower, though. Computed one by one inside the same code, the batches
took 286 ms, about 77 µs each, and the workload only 0.8% longer than without
the prototype. With 2, 3 or 4 worker threads, the batches took 391–483 ms, and
four balanced rounds with 4 threads put the workload p50 8.2% higher.

The batches are too small for the cost of waking threads in this 4-core
container. Batches arrive about 1.8 ms apart, so the workers are asleep when
each one starts. In a synthetic test of 23 tasks of 3.4 µs each, a batch took
78 µs on one thread and 110–143 µs through `rayon`. Workers that spin instead
of sleeping finished 23 tasks of 1.8 µs in 12 µs instead of 40 µs. Spinning would
save at most about 3% of this workload, while keeping three more cores busy
throughout simulation. Preparation availability checks have the same shape,
with smaller tasks.

Parallel per-observer reads are therefore not adopted. They would be worth
another look only if several phases' reads could be found ahead in one batch,
or on a host whose thread wakes are much cheaper. The prototype patch is kept
outside Git.

### Preparation witnesses across awareness edits and stable clocks, December 13, 2026

[Witnessed preparation availability](#witnessed-preparation-availability)
reused an owner's answer only while every stamp and clock in its witness was
unchanged. In 64 steps of `r20-ai100-s64`, 78,837 of 301,509 checks still ran
the canonical check. A miss breakdown over 16 steps found 17,370 misses: 6,280
changed only a clock, always inside the creatures' stable time projection, and
the largest stamp cause was an awareness-only republication of the owner or
target. Listeners republish their awareness on most commands, and the check
never reads it.

Awareness-only edits now keep a separate substance stamp, and an entry stores
each party's stable clock span when it is recorded; see
[witnessed preparation availability](../architecture/simulation.md#witnessed-preparation-availability).
A first version held each party's shared actor record in the entry and compared
everything but awareness. The existing copy-count contracts rejected it: later
writes then copied the actor table. The stored span must also contain the clock
it was recorded at, which the extended
[TLA+ model](../../specs/tla/preparation-validity/README.md) showed.

Measured on December 13, 2026 in a Linux cloud container with
`scripts/perf_compare.py origin/main --case active-mobs --rounds 3 --order balanced`
(`main` `3d32bd4`, 3 ABBA rounds, `r20-ai100-s64`):

| Metric | n | `main` p50 / p95 | change p50 / p95 |
| --- | ---: | ---: | ---: |
| AI command | 38,100 | 0.300 / 0.584 ms | 0.302 / 0.509 ms (+0.7% / −12.9%) |
| Player cycle | 192 | 80.6 / 94.9 ms | 80.3 / 93.7 ms (−0.4% / −1.2%) |
| Workload | 3 | 5,144 / 5,210 ms | 5,066 / 5,164 ms (−1.5% / −0.9%) |

Every gameplay count matched. Reused answers rose from 222,672 to 264,252, so
canonical checks fell from 78,837 to 37,257 (−53%). Owner projections fell from
83,537 to 41,957 and body-cell resolutions from 567,367 to 525,787. The p50
changes are within noise; the AI-command p95 improved in every round.
In callgrind over 16 steps, total instructions fell 0.8% (12.73B to 12.63B), the
preparation pass 6.5% (1.565B to 1.463B) and canonical availability checks 30%
(0.516B to 0.364B).

The remaining misses are the target's own pending or combat republications,
the owner's pending changes and the actor visibility epoch. Owner skipping
across ticks would cover little: 119 passes and 9,700 owner visits followed a
pass at an earlier tick, against 3,158 passes and 62,145 visits at the same
tick.

Letting awareness-only publications keep the same-tick owner skip was tried and
not adopted. Each actor change in the mutation ledger recorded whether all its
edits were awareness-only. The skip then ignored those actors and matched the
owner's footprint by substance stamp. It was correct: every debug test replays
each skipped visit, and six mutants of it were caught. But it skipped only 106
more of 301,509 owner visits. Body-cell resolutions fell from 525,787 to
509,787 and timings were within noise (workload p50 +0.8%). Awareness edits
mostly land at command commits, where the tick changes, so the same-tick skip
rarely meets them. A ledger flag, a second footprint stamp and parallel
awareness-ignoring APIs were not worth that. The attempt is commit `88c725e`,
reverted.

### Scare contacts and eye-scene storage, December 19, 2026

A callgrind profile of the 16-step bench on `3c0bf61` named two small, exact
savings. Both keep every result unchanged:

- **Scare contacts with no ground scare.** After a commit, the contact pass
  visited each candidate actor's contact cells, eight neighbours per body cell,
  even with no ground scare anywhere. The item store now keeps an index of
  active ground scares, a keyed world read like the fuel index (see the
  [parallel regions plan](../plans/parallel-regions.md)). When it is empty, a
  candidate's contacts can only clear, so the pass clears them and checks that
  the body resolves, without its cells. Candidates beside a vacated scare are
  still chosen by their cells. The full sweep consults the index before
  scanning loaded items.
- **Eye-scene storage.** Each eye scene allocated and zeroed four arrays the
  size of its reach cube, about 350 KB at radius 16. The scene's cells now
  share one array of per-cell entries that a thread reuses across scenes. A
  generation stamp marks earlier scenes' entries stale, so a new scene starts
  without clearing it (see [perception](../architecture/perception.md)).

Under callgrind with only the per-command AI loop collected, the loop fell from
5.41B to 5.19B instructions (−4.1%). Scare contacts fell from 0.20B to 0.04B
and eye scenes from 0.50B to 0.42B, of which zeroing had been 0.08B.

`scripts/perf_compare.py 3c0bf617 --case active-mobs --rounds 5 --order balanced`
on December 19, 2026 in a Linux cloud container (`r20-ai100-s64`):

| Metric | n | base p50 / p95 | change p50 / p95 |
| --- | ---: | ---: | ---: |
| AI command | 63,500 | 0.348 / 0.768 ms | 0.332 / 0.732 ms (−4.4% / −4.7%) |
| Player command | 320 | 1.425 / 6.338 ms | 1.182 / 5.971 ms (−17.1% / −5.8%) |
| Player cycle | 320 | 102.9 / 115.7 ms | 98.3 / 110.2 ms (−4.4% / −4.8%) |
| Workload | 5 | 6,521 / 6,581 ms | 6,218 / 6,357 ms (−4.6% / −3.4%) |

Every gameplay and work count matched except two. Contact-cell probes fell from
143,968 to none, and body-cell resolutions from 1,067,164 to 1,049,168. These
results are not in the [ledger](../../perf/ledger.jsonl): a ledger line needs
an uploaded raw bundle.

### Awareness candidates as one merge, December 20, 2026

After the scare-contact change, choosing awareness candidates was the AI loop's
largest single function: 0.50B of 5.19B instructions on the 16-step bench, over
4,691 calls. Each call collected the actors to read into a B-tree map. Then, for
every observer the record held as eligible, it searched that map, the AI
directory and the footprint index, and intersected two region sets. The
answers stay the same; the work is now:

- **One merge.** The actors to read form a sorted list. It is merged with the
  record's eligible observers, which are already in identity order, so each
  observer is visited once, without a map or a search.
- **Stepped footprints.** The footprint proofs step through the index entries
  in that order instead of searching for each observer. A small-set
  disjointness test probes the larger set with the smaller one: the changed
  regions are usually one or two.
- **One directory diff.** A reconciliation compared the AI directory with its
  record twice, once to skip a settled pass and once to choose candidates. It
  now compares once. That diff, and every write-set key diff, steps through
  both maps together rather than collecting their keys into a set and
  searching each map for each key.

Debug builds compare every merged answer with the per-observer definition. A
test with a doctored record gives the engagement clause a witness of its own:
it cannot differ while an observer's record stamp and the tick match.

Under callgrind with only the per-command AI loop collected, the loop fell from
5.19B to 4.89B instructions (−5.8%). Candidate choice fell from 0.50B to 0.20B,
and the AI directory diff from 0.064B to 0.025B.

`scripts/perf_compare.py 1aa48cbf --case active-mobs --rounds 5 --order balanced`
on December 20, 2026 in a Linux cloud container (`r20-ai100-s64`):

| Metric | n | base p50 / p95 | change p50 / p95 |
| --- | ---: | ---: | ---: |
| AI command | 63,500 | 0.343 / 0.764 ms | 0.309 / 0.716 ms (−9.8% / −6.2%) |
| Player command | 320 | 1.222 / 6.185 ms | 1.181 / 5.838 ms (−3.3% / −5.6%) |
| Player cycle | 320 | 101.5 / 115.0 ms | 92.2 / 105.5 ms (−9.1% / −8.3%) |
| Workload | 5 | 6,426 / 6,495 ms | 5,880 / 5,934 ms (−8.5% / −8.6%) |

Every gameplay and work count matched. The time saved is larger than the
instruction count suggests, which fits removing pointer-chasing searches. The
bench's `state_sha256` differs between two runs of the same binary, so it is
not a determinism check; the counts are. These results are not in the
[ledger](../../perf/ledger.jsonl): a ledger line needs an uploaded raw bundle.

### Saving under continuous play, December 20, 2026

Watching the Rogue bot, "Saving is behind schedule" appeared about once a
minute. The writer was not slow. With the default policy, a background write
waited for a 750-ms pause in admissions after the 30-second target age, or
else for the 60-second maximum age. A bot, or monsters acting between its
moves, never pauses that long. Every write therefore started at the maximum
age, the same moment the session counts saving as overdue. Play was held, and
fresh commands were refused with `save_behind`, until the batch committed.

A target-age write now waits for a pause only until halfway to the maximum age
(45 seconds by default). Under continuous play the write starts with half the
window left, so "behind schedule" now means storage really cannot keep up. The
policy, flags and save format are unchanged.

The release Rogue bot played the default scenario against each server with the
default save policy until its game ended. Both servers were built from
`8a0cdb31`, one of them with this change. The table counts the server's
behind-schedule warnings, which are written to its standard error.

| Seed | Decisions | Main: warnings | Main: seconds | Change: warnings | Change: seconds |
| ---: | ---: | ---: | ---: | ---: | ---: |
| 1 | 4,464 | 1 | 91.5 | 0 | 92.9 |
| 2 | 7,125 | 2 | 154.6 | 0 | 148.9 |
| 3 | 2,859 | 0 | 54.5 | 0 | 53.1 |

Seed 3 ended before its first minute, so neither server reached a deadline. An
earlier pair, with the change on the previous main, matched it: 1 and 2 warnings
on main, none with the change. At these save sizes (1–3 MB) in a release build,
each hold was short. Wall-clock differences stayed within run-to-run noise,
which was 14 seconds between two runs of main on seed 1. Larger saves and debug
builds write more slowly; those holds would last longer. Batch and checkpoint
timings were not separately measured here.

### Preparation candidates as one merge, December 20, 2026

A clean profile of the 16-step bench's AI turns put choosing preparation
candidates at 0.32B of 4.44B instructions, over 5,179 calls and about 320,000
owners. Each call collected the owners into a B-tree map. Then, for every owner
the previous pass had noted, it searched that pass's notes, the changed owners
(twice: owner and target), the displaced set and the footprint index. A skipped
owner's note was then searched for again. The answers stay the same; the work is
now:

- **One merge.** The record's noted, frozen and carried owners are already in
  identity order. They are merged with the few changed owners that have work,
  without a map. A pass that restarts after a change starts after that owner by
  a binary search, rather than filtering the whole record.
- **Stepped proofs.** The skip proofs run in that order, so membership among
  the changed owners and footprint entries are found by stepping forward. Each
  distinct target is checked once; most noted work aims at one.
- **One lookup per skip.** A candidate carries the note its skip proof used, so
  recording the skip searches nothing.

Debug builds compare every list with the owner-by-owner rule, and every proof
with the canonical one. Two tests start work for three owners with three
targets, and check that an owner after a change keeps its skip and that a
changed owner between two others is visited alone.

Under callgrind with only the per-command AI loop collected, the loop fell from
4.44B to 4.27B instructions (−3.9%). Candidate choice fell from 0.32B to 0.18B.
What remains there is measuring the changes since the previous pass (0.07B) and
the footprint entry lookups the proofs need for their stamp check.

`scripts/perf_compare.py 1e80620b --case active-mobs --rounds 5 --order balanced`
on December 20, 2026 in a Linux cloud container (`r20-ai100-s64`):

| Metric | n | base p50 / p95 | change p50 / p95 |
| --- | ---: | ---: | ---: |
| AI command | 63,500 | 0.292 / 0.752 ms | 0.286 / 0.711 ms (−1.9% / −5.4%) |
| Player command | 320 | 1.119 / 5.371 ms | 1.153 / 5.602 ms (+3.0% / +4.3%) |
| Player cycle | 320 | 86.2 / 104.4 ms | 83.5 / 112.4 ms (−3.2% / +7.7%) |
| Workload | 5 | 5,509 / 5,999 ms | 5,456 / 6,036 ms (−1.0% / +0.6%) |

Every gameplay and work count matched. The AI command gain is small, and the
player and workload differences are within this container's round-to-round
spread (workload p50 ranged over 5.07–6.04 s). These results are not in the
[ledger](../../perf/ledger.jsonl): a ledger line needs an uploaded raw bundle.

### Route search with numbered cells, December 20, 2026

After the preparation merge, bounded route search was the largest remaining
part of the AI loop, at 0.42B of 4.27B instructions. Each settled node cost
several hash lookups keyed by `(Location, orientation)`: one each for its
distance, its predecessor and whether it was settled, and one for each edge's
end. A diagonal step also looked up both side rows. The frontier was a B-tree
set. The search returns the same routes; the work is now:

- **Numbered cells.** The first time the search reaches a location, it numbers
  the location and stores the location's openness, its cached row of edges and
  the frame it settled in beside the number. Edges name their end cells by
  number, so following an edge or reading a diagonal's side rows is an index,
  not a hash lookup.
- **One entry per node.** A node's best cost and predecessor share one entry.
- **A heap frontier.** Entries order by cost, then by insertion, and no two
  share that pair. A binary heap therefore pops exactly the sequence the B-tree
  set did, and a budget shared by several searches is spent node for node the
  same.

A new test searches an 8 × 8 grid with closed cells from one actor to every
destination. It checks each result and settled count against the test-only
reference search, and that a budget one node short of that count finds no
route. Every work count in the bench matched.

Under callgrind with only the per-command AI loop collected, the loop fell from
4.27B to 4.14B instructions (−3.0%). Bounded route search fell from 0.42B to
0.29B (−30%). Of what remains, stepping along edges is 0.22B and building and reading
rows 0.15B, of which numbering locations is 0.06B.

`scripts/perf_compare.py e055bcaa --case active-mobs --rounds 5 --order balanced`
on December 20, 2026 in a Linux cloud container (`r20-ai100-s64`):

| Metric | n | base p50 / p95 | change p50 / p95 |
| --- | ---: | ---: | ---: |
| AI command | 63,500 | 0.266 / 0.635 ms | 0.252 / 0.608 ms (−5.3% / −4.3%) |
| Player command | 320 | 1.076 / 5.112 ms | 1.073 / 5.011 ms (−0.3% / −2.0%) |
| Player cycle | 320 | 79.2 / 91.3 ms | 75.9 / 88.1 ms (−4.1% / −3.6%) |
| Workload | 5 | 5,104 / 5,269 ms | 4,785 / 5,145 ms (−6.2% / −2.4%) |

Every gameplay and work count matched. The AI command and workload medians both
improved, though the workload rounds still overlap (base 4.90–5.27 s, change
4.75–5.14 s). These results are not in the
[ledger](../../perf/ledger.jsonl): a ledger line needs an uploaded raw bundle.

### Propagated sound, December 21, 2026

Step 1 of the [AI behavior plan](../plans/ai-behavior.md) floods each attack's
sound from the attacker's cell and the impact cell, and each door, footstep and
shout from its cell (see [sound](../reference/ai.md#sound)). Its acceptance
budget was AI command p50 within +5% of the step 0 head.

The first version failed that budget in its tail. AI command p95 rose 21.5%,
the player cycle 23.5% and the workload 19.4%. In this workload every attack
floods two sound fields of about 95 cells, about 16,000 floods a run. Before,
listener-side hearing built 324 scenes a run. Two changes followed:

- **Flood reuse.** The world caches a sound field by source cell and reach
  beside its sight scenes. A cached field is valid while the topology and every
  region the flood read (cells, walls and doors) keep their versions, so reuse
  never changes a result. Monsters attacking from the same cell reuse one flood.
- **Listener reach.** A footprint keeps its observer's own region. A sound
  reaches a listener only where it stands or through the attacker's body
  regions it sees, not because it sees into a region where the sound is heard.
  In this workload this selects the same listeners. It matters where lit
  regions overlook a fight's neighbors, which two awareness tests cover.

`scripts/perf_compare.py e85eb3e4 --case active-mobs --rounds 5 --order balanced`
on December 21, 2026 in a Linux cloud container (`r20-ai100-s64`):

| Metric | n | base p50 / p95 | change p50 / p95 |
| --- | ---: | ---: | ---: |
| AI command | 63,500 | 0.269 / 0.672 ms | 0.256 / 0.658 ms (−4.9% / −2.0%) |
| Player command | 320 | 1.113 / 5.299 ms | 1.026 / 5.807 ms (−7.8% / +9.6%) |
| Player cycle | 320 | 82.1 / 98.6 ms | 79.5 / 101.9 ms (−3.1% / +3.4%) |
| Workload | 5 | 5,236 / 5,504 ms | 5,150 / 5,523 ms (−1.6% / +0.3%) |

Behavior changed, so the work counts differ. Sound produced 244 emitted sounds
and 240 heeded alerts, and the attack and engagement counts matched. Smaller
footprints without hearing cut recorded observer event receipts from 246,664
to 111,331. Attack listeners proven unaffected fell from 575,460 to 538,270,
because propagated sound reaches listeners that radius hearing missed. Those
listeners now read actor references (91,260 rows, up from 80,280). The AI
command median is within budget and faster; the workload rounds overlap (base
5.05–5.50 s, change 4.78–5.52 s). Not in the ledger, for the same reason.

### Group tactics, December 22, 2026

Step 2 of the [AI behavior plan](../plans/ai-behavior.md) has a pursuer head for
its own free side of a target it sees, assigned among visible allies, and adds
holding back, clear-line sidesteps and retreat toward allies (see
[group tactics](../reference/ai.md#group-tactics)). The assignment is computed
from the creature's observation, and the route search toward the assigned side
replaces the search toward the target, so there is still one search a turn.

`scripts/perf_compare.py 9b7713c5 --case active-mobs --rounds 5 --order balanced`
on December 22, 2026 in a Linux cloud container (`r20-ai100-s64`):

| Metric | n | base p50 / p95 | change p50 / p95 |
| --- | ---: | ---: | ---: |
| AI command | 63,500 | 0.215 / 0.539 ms | 0.218 / 0.546 ms (+1.2% / +1.4%) |
| Player command | 320 | 0.884 / 4.896 ms | 0.878 / 4.855 ms (−0.7% / −0.8%) |
| Player cycle | 320 | 68.1 / 77.3 ms | 69.5 / 78.7 ms (+2.1% / +1.9%) |
| Workload | 5 | 4,359 / 4,429 ms | 4,373 / 4,549 ms (+0.3% / +2.7%) |

Every work count matched the base, including 12,700 route searches, except the
new tactic counts. All 80 Attack-state moves were side approaches, which here
took the same steps the base took toward the target; no creature held back,
sidestepped or retreated toward an ally in this workload. The added cost is the
assignment's scan of the observation, about 1% of an AI command. The machine
ran faster than for step 1, so compare only within one table. Not in the
ledger, since it is a behavior change rather than an optimization.

### Judgment, December 22, 2026

Step 3 of the [AI behavior plan](../plans/ai-behavior.md) adds threat-scored
target choice, morale, memory of dangerous foes, door closing, chokepoints,
ambush and keeping range (see [judgment](../reference/ai.md#judgment)). Target
scoring reuses the visible hostiles the decision already gathers. Morale and
foe memory change only on a strike or a witnessed death.

`scripts/perf_compare.py f1320f94 --case active-mobs --rounds 5 --order balanced`
on December 22, 2026 in a Linux cloud container (`r20-ai100-s64`):

| Metric | n | base p50 / p95 | change p50 / p95 |
| --- | ---: | ---: | ---: |
| AI command | 63,500 | 0.280 / 0.709 ms | 0.276 / 0.679 ms (−1.2% / −4.3%) |
| Player command | 320 | 1.079 / 6.127 ms | 1.074 / 5.945 ms (−0.5% / −3.0%) |
| Player cycle | 320 | 87.5 / 106.8 ms | 86.9 / 102.2 ms (−0.7% / −4.3%) |
| Workload | 5 | 5,611 / 5,749 ms | 5,616 / 5,737 ms (+0.1% / −0.2%) |

Every behavior and work count matched the base, including 12,700 route
searches, apart from the new counts, which were all zero: these monsters fight
at full odds without fleeing, beside no door. Body cells computed rose by 1,520
(0.1%), consideration work for judgment that changed no decision. Saved bytes
grew by at most 4 KiB with the new fields. The five-sample save,
resume and cold-activation timings spread widely in both builds (save p95 is
one 218 ms round). The AI command change is within the round-to-round spread.
Not in the ledger, since it is a behavior change rather than an optimization.

### Script AI hooks, December 22, 2026

Step 4 of the [AI behavior plan](../plans/ai-behavior.md) lets scripts steer
creatures and hear what they do (see
[script inputs](../reference/ai.md#script-inputs-and-hooks)). Without a binding,
each new hook costs one bit test where it would be noted, and a fright costs
one empty check per decision.

`scripts/perf_compare.py 4b1ba791 --case active-mobs --rounds 5 --order balanced`
on December 22, 2026 in a Linux cloud container (`r20-ai100-s64`). The container
was slower than for step 3, so compare only within this table:

| Metric | n | base p50 / p95 | change p50 / p95 |
| --- | ---: | ---: | ---: |
| AI command | 63,500 | 0.408 / 0.984 ms | 0.396 / 0.996 ms (−3.0% / +1.2%) |
| Player command | 320 | 1.546 / 8.975 ms | 1.520 / 8.885 ms (−1.7% / −1.0%) |
| Player cycle | 320 | 123.9 / 149.0 ms | 121.2 / 150.3 ms (−2.2% / +0.9%) |
| Workload | 5 | 7,992 / 8,619 ms | 7,853 / 8,091 ms (−1.7% / −6.1%) |

All 114 behavior and work counts matched the base. The AI command change is
within the round-to-round spread. Saved bytes were 577,536 in every round but
one, which had one more 4 KiB SQLite page. The checkpoint's size
varies by tens of bytes between rounds in every build back to step 2, while
the work counts stay identical, so its file occasionally crosses a page
boundary. Step 3's head showed the same extra page in one round.
Not in the ledger, since it is a behavior change rather than an optimization.

### Homes, packs and patrols, December 23, 2026

Step 5 of the [AI behavior plan](../plans/ai-behavior.md) keeps idle creatures
near home, lets packs follow a leader, walks patrols and adds wary relations
(see [home, packs and patrols](../reference/ai.md#home-packs-and-patrols)). The
haunt stage runs only for an idle, unthreatened creature. `active-mobs` keeps
every creature engaged, so it never reaches that stage there. What the
benchmark does pay for is each decision's wariness and pack-morale checks. The
same change made the residency shortcut check a pinned region's traps, which
this benchmark, having no traps, only touches through empty lookups.

`scripts/perf_compare.py b028c31e --case active-mobs --rounds 5 --order balanced`
on December 23, 2026 in a Linux cloud container (`r20-ai100-s64`). The container
was faster than for step 4, so compare only within this table:

| Metric | n | base p50 / p95 | change p50 / p95 |
| --- | ---: | ---: | ---: |
| AI command | 63,500 | 0.241 / 0.598 ms | 0.244 / 0.613 ms (+1.3% / +2.5%) |
| Player command | 320 | 0.970 / 5.347 ms | 0.979 / 5.463 ms (+0.9% / +2.2%) |
| Player cycle | 320 | 76.1 / 88.1 ms | 78.2 / 89.8 ms (+2.8% / +2.0%) |
| Workload | 5 | 4,858 / 5,044 ms | 4,972 / 5,131 ms (+2.3% / +1.7%) |

All 114 behavior and work counts matched the base, so these creatures made
the same decisions. The rounds' AI command p95 ranges overlap (base
0.582–0.664 ms, change 0.593–0.685 ms). A cost of about 1% per AI command is
plausible from the added checks but is not separated from round-to-round
noise. Saved bytes again varied by one 4 KiB page between rounds, as at step 4.
Not in the ledger, since it is a behavior change rather than an optimization.

### Combat lookahead and hoarding, December 23, 2026

Step 6 of the [AI behavior plan](../plans/ai-behavior.md) lets an engaged
creature weigh attacking now against stepping to a better attack, and lets a
greedy creature hoard Gold (see [combat lookahead](../reference/ai.md#combat-lookahead)
and [hoarding](../reference/ai.md#hoarding)). In `active-mobs` every creature
fights hand to hand, so the lookahead's options never arise: each attack
decision pays only for the checks that rule them out. Hoarding runs only for
an idle greedy creature, which this benchmark has none of.

`scripts/perf_compare.py 6523ac85 --case active-mobs --rounds 5 --order balanced`
on December 23, 2026 in a Linux cloud container (`r20-ai100-s64`). The container
was faster than for step 5, so compare only within this table:

| Metric | n | base p50 / p95 | change p50 / p95 |
| --- | ---: | ---: | ---: |
| AI command | 63,500 | 0.228 / 0.564 ms | 0.235 / 0.568 ms (+2.7% / +0.6%) |
| Player command | 320 | 0.925 / 5.102 ms | 0.934 / 5.069 ms (+0.9% / -0.6%) |
| Player cycle | 320 | 72.6 / 82.9 ms | 73.6 / 84.5 ms (+1.3% / +2.0%) |
| Workload | 5 | 4,669 / 4,705 ms | 4,694 / 4,874 ms (+0.5% / +3.6%) |

All 114 behavior and work counts matched the base, and the new
`ai_lookahead_holds`, `ai_lookahead_closes` and `ai_hoard_drops` stayed at 0,
so these creatures made the same decisions. The rounds' AI command p95 ranges
overlap (base 0.549–0.571 ms, change 0.561–0.587 ms). The p50 rise is within
the plan's 5% budget but is not separated from round-to-round noise. One slow
save round raised save p95 by 20% (n = 5; p50 +3.9%), and saved bytes again
varied by one 4 KiB page between rounds on both sides. Not in the ledger,
since it is a behavior change rather than an optimization.

### Footstep loudness, hearing messages and typed perceptions, December 30, 2026

The [follow-ups](../plans/ai-behavior.md#follow-ups-to-the-delivered-steps) to
the AI behavior plan size footsteps by the walker, let a pack leader's flight
frighten its pack, and tell player characters what they hear. The server now
sends every built-in perception as a [typed fact](../reference/protocol.md#perceptions).

`scripts/perf_compare.py 61165f61 --case active-mobs --rounds 4 --order balanced`
on December 30, 2026 in a Linux cloud container (`r20-ai100-s64`):

| Metric | n | base p50 / p95 | change p50 / p95 |
| --- | ---: | ---: | ---: |
| AI command | 50,800 | 0.251 / 0.575 ms | 0.255 / 0.574 ms (+1.4% / -0.2%) |
| Player command | 256 | 0.909 / 5.530 ms | 0.933 / 5.578 ms (+2.6% / +0.9%) |
| Player cycle | 256 | 77.5 / 87.8 ms | 77.9 / 91.6 ms (+0.5% / +4.4%) |
| Workload | 4 | 4,882 / 5,090 ms | 4,902 / 5,179 ms (+0.4% / +1.8%) |

The AI command p50 is within the plan's 5% budget. Every behavior count
matched except sound fields, which doubled from 15,964 to 31,864 (3.03 million
cells instead of 1.52 million): the check of what player characters hear floods
from each sound again instead of sharing the creatures' field. The two could
share one if hearing ever shows in a profile. Projection p95 rose 10% (0.152 to
0.168 ms, with an unchanged p50), but the rounds' ranges overlap (base
0.150–0.156 ms, change 0.145–0.181 ms). Not in the ledger, since it is a
behavior change rather than an optimization.

### Play in shipped scenarios, January 2, 2027

The `r20-ai100-s64` case is a standing fight: after its opening moves, few
creatures see from anywhere new. Creatures in shipped scenarios walk, and a
Sunken Wilds turn cost about nine times one of that case's turns, mostly in
work the case hardly does. `scenario_play_bench` measures ordinary play: a
seeded player wanders a package while every creature takes its turns.

```bash
cargo build --release --locked -p tor-server --example scenario_play_bench
target/release/examples/scenario_play_bench scenarios/sunken-wilds 4 60
```

It prints one JSON row with timings, counts and `play_sha256`, a digest of the
AI turns' order and times and of every loaded actor's state at the end of each
seed. Two builds that play identically print the same digest. It is a direct
Engine run, so it leaves out saving and the client.

Instruction profiles of those turns led to these changes. None changes a rule,
a saved byte or a random draw:

- **Hidden things.** Passive search measured the distance to every visible cell,
  and looked each one up, whenever a view changed. With a guise anywhere, it did
  so for every observer whenever any actor moved. It now finds the traps, secret
  doors and guises in view first, and measures only to those.
- **Who is in view.** Any actor's move made every observer's list of perceived
  actors stale, about 55 lists per commit in the Wilds. The actor store now
  remembers whose visibility changed most recently, so an observer keeps its
  list when none of them was or is in its scene.
- **Sight routes.** A route to a cell walked every step. It now jumps to the
  first step that topology could redirect, and a scene looks up each redirected
  step, and each region's doorway transforms, once. See
  [perception](../architecture/perception.md#exact-implementations-and-derived-caches).
- **Repeated lookups.** World facts read each cell's terrain once instead of
  three times, and its horizontal passages in one query instead of four.
  Explored maps and navigation use the unkeyed hasher already used for content.

Base `8582dfdc` against the change, on January 2, 2027 in a Linux cloud
container. Each figure is the median of three interleaved runs of four seeds:

| Package, steps per seed | Metric | n | p50 | p95 | Total |
| --- | --- | ---: | ---: | ---: | ---: |
| `sunken-wilds`, 60 | AI turn | 5,867 | 2.224 → 1.367 ms | 3.771 → 2.257 ms | -33% |
| | Player command | 240 | 1.963 → 1.308 ms | 3.393 → 1.976 ms | -32% |
| | Player cycle | 240 | 64.5 → 41.5 ms | 126.2 → 86.8 ms | -33% |
| `rogue`, 300 | AI turn | 974 | 0.869 → 0.781 ms | 3.649 → 2.236 ms | -35% |
| | Player command | 747 | 1.281 → 1.044 ms | 3.712 → 2.325 ms | -31% |
| | Player cycle | 747 | 3.58 → 2.46 ms | 8.51 → 5.25 ms | -33% |
| `rogue-exploration`, 300 | AI turn | 1,350 | 1.691 → 1.452 ms | 4.758 → 2.729 ms | -36% |
| | Player cycle | 1,200 | 3.02 → 2.00 ms | 14.87 → 9.49 ms | -34% |
| `first-dungeon`, 200 | AI turn | 303 | 0.949 → 0.887 ms | 2.563 → 1.806 ms | -23% |
| | Player cycle | 108 | 3.55 → 2.87 ms | 8.42 → 6.05 ms | -22% |

Every run of a package printed the same digest on both sides. A player cycle is
the player's command and every creature's turn until the next one.

Four interleaved rounds of `r20-ai100-s64` show no gain in AI commands, as
expected, and no loss: p50 0.247 ms on both sides, p95 0.597 → 0.602 ms
(n = 50,800). Player commands went from 0.963 to 0.815 ms at p50 (n = 256).
Of its 118 counts, perception projections fell from 7,343 to 480 and actor
candidates from 21,965 to 1,366, saved bytes varied by one 4 KiB page as
before, and the other 115 matched. Not in the ledger, which needs an uploaded
raw bundle.

What remains in a Wilds turn is spread out: building new sight scenes is a
quarter of it, recording the explored map about a tenth, region transitions
about a tenth, and navigation knowledge 7%.

### Not yet investigated

These follow-ups remain open after the December 12 and 13 work. None has a
measurement or prototype yet. AI admission is broken down
[above](#ai-admission-and-region-plan-reuse-december-12-2026) and now shares
[one record](#one-record-per-ai-turn-december-13-2026) with its execution.
Parallel per-observer reads were
[prototyped and not adopted](#parallel-per-observer-reads-december-12-2026).

- **Speculative AI choices.** Choose the next few AI actions on other threads
  against the current state, and keep a choice only if the actions committed in
  between left everything it read unchanged. AI choice was about 18% of each
  action, plus its route searches. The footprint and change-tracking records
  could decide whether a choice still holds. Open questions are whether the game
  state can be read safely from several threads, whether work counters and
  random draws stay identical for saves and replays, whether a kept choice
  matches the sequential one exactly, and what 4 shared cores actually gain.
- **Parallel regions.** Investigated on December 13 without a prototype; see
  the [parallel regions plan](../plans/parallel-regions.md). Keeping one commit
  order and running regions' actions ahead, the traced `r20-ai100-s64` workload
  models at up to 2.67×, limited by the serial commit. That holds only when
  reads count the regions actually perceived; with the streaming pin sets,
  every action conflicts with the one before it.

The allocator change is measured and adopted above.

### Population checkpoint size regression

The deterministic
[`unchanged_population_with_128_ordinary_boundaries_fits_checkpoint_codec` regression](../../crates/server/src/floor_activation_checkpoint_tests.rs)
uses an admitted generated floor with sixteen 32×32×2 regions, 30×30 rooms and
one marker item. It retains 128 ordinary wait boundaries without adding or
changing population decisions. This is a bounded synthetic fixture, not the
production Rogue combat/population workload.

Before complete population-state pooling, its retained checkpoint JSON was
87,318,673 bytes, exceeding the unchanged 67,108,864-byte codec limit. With
pooling, initial JSON was 2,000,504 bytes and the 128-boundary JSON was 2,140,969
bytes. The production checkpoint codec encoded and decoded the latter, and
restore reproduced the exact engine state. These are logical JSON sizes, not
compressed checkpoint sizes, database sizes, memory peaks or latency measurements.
The [pool contract](../architecture/persistence.md#recovery-and-limits) retains
complete-value equality and per-boundary validation. This regression does not
resolve the pre-checkpoint restart timeout in [open work](#open-work), establish
an arbitrary-world bound or support a performance headline.

### Actor and intention pooling

Actor and intention pooling made a 768-actor/256-boundary stress fixture fit the
checkpoint limit, with exact production reopen/retry/cancellation coverage. Restore
memory remained substantial: the complete pooled setup/install/reopen diagnostic
sampled about 759 MB peak private memory. A prior isolated restore exceeded its
1 GiB diagnostic guard and was stopped; it was never a successful restore or a
final peak. This stationary admission/marker fixture is not representative gameplay
or an arbitrary-world bound. The [immutable pooling evidence](https://github.com/KCall360/thresholds-of-ruin/blob/59f48988f562d89ac9a4130f4df43a2dc2819912/docs/checkpoints.md#L168-L186)
retains precise encoded/stored sizes, boundary counts and the incomplete-run caveat;
the original note does not identify a machine fingerprint.

### Provisional disk-tail cohort

The October 9 lighting-era comparison used Windows fingerprint `6a1878811f37`
(Core i7-9750H, Windows 11, NTFS HDD), balanced ABBA order and 72 successful runs.
Action workloads met the provisional targets, including improved dense-falling
physics, but a six-round recheck retained longer save/flush tails despite smaller
databases. Optional profiling localized long intervals to SQLite synchronization;
the underlying OS cause remains unresolved. Production durability remains DELETE
journal mode and EXTRA synchronization.

Both sides used F: for saves/journals/builds. Reported system stalls and C: failures
could distort timings even with workload files on F:. Repeat persistence acceptance
under stable conditions; these provisional cohorts do not close prior findings.
The [immutable comparison](https://github.com/KCall360/thresholds-of-ruin/blob/59f48988f562d89ac9a4130f4df43a2dc2819912/docs/performance-harness.md#L781-L815)
retains baseline identity, n/p50/p95/max, save sizes and limitations. Raw cohorts
were local pending separate publication authorization when that record was written;
this guide does not claim later publication or fresh verification.

## Historical lighting diagnostics

[October range/lighting evidence](https://github.com/KCall360/thresholds-of-ruin/blob/59f48988f562d89ac9a4130f4df43a2dc2819912/docs/performance-harness.md#L753-L779)
uses fingerprint `6a1878811f37`, ranges 8/12/16, eight-observer fresh geometry
batches and generated floors at depths 1/6/11. Adaptive sample sizes differ, and
isolated geometry excludes body-local awareness, transport and whole-action work.
A completely dark floor therefore has no nonlocal geometry disclosure while actual
gameplay still discloses occupied/adjacent cells. Keep those boundaries when using
the linked n/p50/p95/max tables; they are not a matched prior-version comparison.

## Other retained measurement sources

These immutable records retain detailed workload results and limitations removed
from current rule/authoring references. They are historical evidence, not alternate
current contracts or proof that the same results hold today:

- [Simulation diagnostic](https://github.com/KCall360/thresholds-of-ruin/blob/59f48988f562d89ac9a4130f4df43a2dc2819912/docs/simulation-slice.md): seeded scaling/work counts and original latency boundaries.
- [Item workload](https://github.com/KCall360/thresholds-of-ruin/blob/59f48988f562d89ac9a4130f4df43a2dc2819912/docs/items.md): inventory/stack evidence; disclosed counts are not heap allocation.
- [Package workload](https://github.com/KCall360/thresholds-of-ruin/blob/59f48988f562d89ac9a4130f4df43a2dc2819912/docs/scenario-packages.md#performance): disconnected-region input scaling, not exploration.
- [Generation diagnostic](https://github.com/KCall360/thresholds-of-ruin/blob/59f48988f562d89ac9a4130f4df43a2dc2819912/docs/generation-recipes.md#verification-and-diagnostics): streamed floor actions, residency, traffic and durable barriers.
- [Interaction adaptation](https://github.com/KCall360/thresholds-of-ruin/blob/59f48988f562d89ac9a4130f4df43a2dc2819912/docs/interaction-adaptation.md): source/build-specific comparison and raw asset links.

Do not reconstruct missing sample/host identities from prose or replace failed
measurements with shorter successes. The ledger owns accepted headlines and hashes.

## Finite-claim workload v1

[`finite_claim_bench`](../../crates/server/examples/finite_claim_bench.rs) measures
ordinary admitted finite-item actions through reservation, settlement and saved
reopen. It is a head-only diagnostic, not a before/after performance claim or an
accepted performance ledger result. Run its five explicit example tests and the
independent report-validator tests before measuring; a workspace gate that only
compiles examples does not execute their test cases:

```sh
cargo test -p tor-server --example finite_claim_bench --locked
python scripts/test_runner.py test_finite_claim_report -v
cargo run -p tor-server --release --example finite_claim_bench --locked > OUTPUT.jsonl
python scripts/finite_claim_report.py OUTPUT.jsonl
```

Choose an untracked output path in place of `OUTPUT.jsonl`. Use the worktree's
private target directory and an isolated runtime window.
`--smoke` selects twelve rows; the full matrix has 132 rows across three fixed
seeds, checkpoint versus replay-tail recovery and zero versus 64 background
actors. Carried and exact disclosed-ground cases span one/eight costs and up to
32 fragments. Contention includes a genuine two-actor last unit, 27 neighboring
owners of one stack, and 64 total owners across eight separate stacks. The last
case does not exercise the 64-record per-item safety ceiling.

Admission, start and settlement timings exclude setup and offline diagnostics.
Report scene construction, membership-index cells and copied scene cells as
different counters; none alone is an end-to-end latency measure. Plan/checkpoint
JSON sizes are logical bytes, separate from physical SQLite file lengths.
Reopen compares disclosed states/history and exact physical stock, while each
`claims_equal` flag compares only a scalar profile of holds, references, owners
and held units. The stronger exact checkpoint and late Store-failure tests remain
the authority-conservation evidence. Three samples per case make p95 the maximum;
retain failed rows and physical-file variation rather than treating either as a
balanced-game or full-private-state proof.

### Bounded explored-map projection reuse

The simulation retains one derived projection entry shared by clones of a Game.
Its key includes the actor, a non-owning identity of that actor's explored-map
root, the exact output window and domain, and the ordered physical scene anchors
inside the projection halo. Changed knowledge or anchors use the original
projector. Oversized keys are not cached. The entry is not serialized and does
not retain the explored-map root or wire-salted output. Hits return independent
result containers and report zero traversal work rather than replaying the cold
projection's counters; this does not imply zero lookup or output-copy cost.

Historical complete-game comparisons used base a2c08563 and a pinned pre-PR #27
Rogue-O-Matic bot. Each seed used ABBA order with two baseline and two candidate
runs. Pooled candidate means versus baseline means were: seed 47, server CPU
−8.73% and elapsed wall time −1.82%; seed 48, CPU −9.30% and wall time −1.97%.
These are descriptive n=2-per-variant results, not a statistical significance
claim or a measurement of the current player-level Python bot API.

The compared runs matched the checked deterministic gameplay projections of
their complete-game traces. The comparison deliberately excluded opaque random
identifiers and did not establish byte-for-byte event-stream or complete hidden
state equality. Focused map, history, checkpoint, release and persistent-process
contracts supply separate correctness evidence. The historical timing results
must not be relabeled as measurements of current main or the current bot;
current-main integration is qualified separately without further performance
experiments.
