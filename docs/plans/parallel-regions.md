# Parallel regions

**Status:** foundations and part of serial-commit/read-write-set work have shipped; speculative workers have not. See the [roadmap](README.md#roadmap) for sequencing. The maintainer authorized phases 1 to 5 on December
13, 2026, for a target host with 4 cores. Keyed rules draws (phase 1) are
implemented, followed by region-keyed identities; together they were the
format change to save version 101. A release comparison of keyed draws against `dfe2eaf`
found no cost beyond this container's noise of about 5%: combat commands were
1% to 4% faster at the median, and a latency case was 4% slower, as were
its wire-encoding and projection steps, which draws don't touch.

## Goal

Keep several parts of the world simulated at once without one part slowing
another. Examples are a second observer elsewhere, NPC settlements or mobs
that keep living away from the player, and large scenarios whose busy areas
rarely meet.

Reference points already keep several separate areas active (see
[region streaming](../architecture/streaming.md#reference-points)). The cost
is that every active area runs on one thread, so their action costs add up.

## Decisions so far

The maintainer made these decisions on December 13, 2026:

- **One time order.** Every action still commits in today's scheduler order:
  earliest readiness first, ties broken by actor ID. Regions don't keep
  separate clocks, and there are no island merges or splits. Parallelism comes
  only from running work ahead and keeping it when it proves valid.
- **Rework on invalidation.** Work run ahead that turns out to have read
  something an earlier action changed is redone from that point.
- **Keyed random draws and identities.** Each draw derives from its own key
  instead of one shared stream (see [determinism](#determinism)). This changes
  every random outcome once, so existing saves are rejected. The maintainer
  accepted that compatibility break for this work.
- **Nothing in the simulation core is off-limits.** The refactor may remove,
  merge or replace any subsystem when the result is simpler, faster or easier
  to maintain.
- **Four cores.** Plan and measure for a 4-core host. The model's gain at 4
  workers is the target; more workers matter only after the serial commit
  shrinks.
- **One meaning for "nothing changed".** Phase 3's read and write sets replace
  the separate proofs that an action left something unchanged, rather than
  adding another one.

## Design

The design follows the shape of
[Block-STM](https://arxiv.org/abs/2203.06871): a fixed commit order,
optimistic execution, validation of each result's reads, and re-execution on
conflict. Results are therefore identical for any number of threads, by
construction.

- **Commit thread.** It owns the scheduler order. It alone appends journal
  entries, publishes to clients, runs region transitions and wizard operations,
  and saves.
- **Region workers.** Each worker owns a set of active regions. For each region
  it runs that region's next actions in commit order, against a private copy of
  the state it needs, and records each action's reads and writes.
- **Validation.** When the commit thread reaches an action that was run ahead,
  it checks whether anything committed since that run wrote something the
  action read.
  - If nothing did, it applies the recorded writes.
  - If something did, it runs the action again. It then discards the later
    results run ahead in that region, and that region resumes from the new
    state.
- **Read and write sets.** These are recorded per region at first. The
  [evidence](#evidence-december-13-2026) shows which regions they must contain:
  the regions whose *changing* state an action perceives or changes.
  - Static geometry, and the region set the streaming planner keeps loaded for
    sight, must not be counted as reads. With those counted, every action
    conflicts with the one before it.
  - World-wide changes count as writes to every region. Door and geometry
    changes, hostility and content changes are examples. They were 0.4% of
    actions in the evidence run.
- **Enforcement.** A worker sees game state only through a view limited to its
  declared regions, and reading outside them is an error. Debug builds also run
  every action serially and compare the results, as the
  [preparation witnesses](../architecture/simulation.md#witnessed-preparation-availability)
  already do.

### Determinism

Today these serialize every action against every other:

- `rules_rng`, one `u64` stream drawn from about 50 production sites in about
  25 functions. Awareness contests are the most frequent of them.
- The script runtime's own `rng`.
- The `next_actor_id`, `next_item_id`, `next_door_id` and `next_hold_id`
  counters, and the script's binding and timer counters.

Draws are keyed by owner: each actor, region and the world has its own stream,
started from the seed and the owner (see
[keyed rules draws](../architecture/simulation.md#keyed-rules-draws)). This is
implemented. A per-draw key of tick, action ordinal and purpose was considered
and rejected: it needs a purpose name at each site and adds nothing, because one
owner's draws already commit in order. A region's stream is a region write, so
two actions that place loose items in one region conflict as they should.
Identities are keyed by the creating region (introduced with save version 101, see
[structured identities](../architecture/simulation.md#structured-identities)):
an identity is `(namespace << 32) | sequence`, namespace 0 is scenario setup and
region `r` owns namespace `r`, so creating an entity is a write to that region
alone. Content generated with a region takes the first 1024 sequences of its
namespace, so building a region no longer reserves anything in another one.
Random identities were considered and rejected: they need a global collision
set, and "was this issued" becomes a set lookup instead of one comparison. One
`IdentitySpace` type now answers whether an identity was issued, replacing about
60 comparisons with a game-wide next value. Mutation stamps are
process-local and never saved. They only need to stay distinct across threads.

## Evidence, December 13, 2026

The `active_mob_bench` workload was traced: 64 steps, 100 AI in 20 active
portal-connected regions, and 12,764 committed transitions on `main` `dfe2eaf`.
A local-only patch recorded, for each transition:

- the cost of candidate capture, AI choice and execution, which can run ahead;
- the remaining commit cost, which today is serial;
- the regions and cells that every changed actor could perceive or occupy
  before the transition (its read set);
- the regions and cells that changed actors and ground items occupied before
  and after it (its write set).

An offline model then replayed the sequence under the design above. It treats a
transition as depending on an earlier one only when the earlier one wrote
something the later one read.

| Measure | Result |
| --- | ---: |
| Cost that can run ahead | 62.6% |
| Cost of the serial commit | 37.4% |
| Transitions with a world-wide write | 50 (0.4%) |
| Upper bound with today's serial commit | 2.67× |

How the result depends on what counts as a read:

| What counts as a read | Reads more than one region | Nearest earlier conflict, p50 | 4 workers |
| --- | ---: | ---: | ---: |
| Regions loaded for sight (streaming pins) | 100% | 1 back (99.5% adjacent) | 1.60× |
| Regions actually seen or occupied | 2.2% | 12 back | 2.66× |
| Cells actually seen or occupied | — | 12 back | 2.67× |

The fixture's regions are eight cells wide, and sight reaches 16 cells, so
every actor's sight *could* load two regions on each side. Its chambers are
walled off, though, so actors almost always see only their own region. With
the streaming region set, the only gain is overlapping each commit with the
next action's execution, which gives 1.60×. Region granularity is enough once
reads mean what an action actually perceives.

With one worker per group of regions, the model gives:

| Workers | Speedup | Actions run again |
| ---: | ---: | ---: |
| 2 | 2.45× | 3.5% |
| 4 | 2.66× | 6.9% |
| 8 | 2.66× | 14.5% |

If the serial commit were half as costly, the same model gives 3.59× with 4
workers and 4.02× with 8.

Caveats:

- The model ignores the cost of thread wake-up, private copies and validation.
  The December 12
  [per-observer prototype](../development/performance.md#parallel-per-observer-reads-december-12-2026)
  lost to wake-up cost with tasks of a few microseconds. Batches here are a
  region's run of actions, at about 0.3 ms per action (p50).
- The recorded reads are approximations: perceived cells, body cells and
  changed actors. Route search, script hooks and the intention queue were not
  traced.
- This is one synthetic fixture. A Rogue floor with one player concentrates its
  activity near that player, and gains little from parallel regions until a
  scenario keeps distant areas active.

### Where the serial commit goes

Two untraced runs of the same workload gave these phase totals:

| Phase | Run 1 (ms) | Run 2 (ms) | Share |
| --- | ---: | ---: | ---: |
| Simulation (choice and execution) | 4,331 | 4,885 | 58% |
| Region transition (pin closure after every action) | 916 | 1,038 | 12% |
| Journal serialization | 498 | 563 | 7% |
| Client publication | 242 | 278 | 3% |
| Observer perception | 236 | 276 | 3% |
| Candidate capture | 74 | 80 | 1% |
| Rewind snapshot | 61 | 70 | 1% |

Run totals were 7,484 ms and 8,462 ms; the container was noisy. The serial
commit can shrink independently of parallel work:

- **Region transitions.** These recompute pin closure after every action.
  Changes to it could be tracked from the write sets instead.
- **Journal serialization** can run off the commit thread, because only the
  order of appends must be serial.
- **Client publication** is independent for each client.

### Chunked per-actor tables, December 14, 2026

Phase 1's partitioned indexes are in place for the tables that cost the most.
These are the actors, AI, mutation stamps, region contributions, and
preparation validity and facts. Each was a `Shared<BTreeMap>` copied whole by
a command's first write. A chunked map now shares each block of 32
neighbouring identities separately. A write copies the chunk directory and one
chunk. With region-keyed identities, a chunk holds actors created by the same
region, so writes in different regions touch different chunks. The map
serializes as the equivalent `BTreeMap`, so saves are unchanged. Preparation
validity entries are shared too, because one is a large witness that is never
edited after it is stored.

On `active_mob_bench --steps 64`, actor-table entries copied fell from 1.29
million to 0.46 million. Over 12 interleaved runs against `e6314ea`, median
simulation time fell from 3,638 to 3,449 ms (5%), and the median total of the
measured phases fell from 4,479 to 4,236 ms. With 4,096 actors, damaging one
copies 160 table entries instead of 4,096. The deadline-ordered timer set,
whose order follows time rather than identity, is still copied whole.

### Phase 2 progress, December 14, 2026

The first measurements showed that the serial cost of journal serialization
and publication was mostly not the work itself. On `active_mob_bench --steps
64`, encoding the journal took about 100 to 165 ms of its roughly 500 ms.
Each append also woke the storage writer, at about 24 µs per record in this
container, and each publication woke the reclaim thread to free the game it
replaced. Two changes removed most of those wake-ups:

- An append wakes the storage writer only when the writer's schedule changes:
  the first record of an empty queue, or the record that makes the batch due.
  Other records are written when the writer's timed wait ends. Flush callers
  wait on a signal of their own.
- The reclaim thread receives replaced games in batches of eight instead of
  one at a time.

The writer change alone halved journal serialization but raised publication
from about 265 to 400 ms. Without the busy writer, the reclaim thread now woke
cold on every publication. Batching fixed that. Over 4 interleaved runs
against `9606747`:

| Phase | Before (ms) | After (ms) |
| --- | ---: | ---: |
| Simulation | 4,228–4,655 | 3,963–4,438 |
| Region transition | 601–665 | 556–625 |
| Journal serialization | 489–531 | 216–252 |
| Client publication | 244–268 | 145–157 |
| Sum of these phases | 5,563–6,119 | 4,881–5,472 |

In the durable latency cases `r8-a8-h100-durable` and `r64-a8-h100-durable`,
command time fell about 16% at the median, with p95 unchanged and identical
counts, over 3 interleaved rounds each.

Serializing the journal on another thread is no longer worth its complexity.
Encoding is about 2% of the commit.

The "client publication" phase above turned out not to be client work. It is
the engine replacing its game and handing the old one to the reclaim thread.
Client work happens on demand. After a visual change, each client fetches a
picture, and the session thread projects and encodes it. In the latency
benchmark that costs about 0.06 ms for projection and 0.12 ms for encoding at
the median, more than the 0.13 ms command itself. Moving it off the session
thread needs immutable game snapshots that a worker can project from. It gains
nothing for a single client, which waits for its own picture. That work waits
for phase 5's scenarios with a second observer, where its gain can be
measured.

### Phase 3: write sets, December 14, 2026

`Game::write_set_since` (`crates/simulation/src/write_set.rs`) names what a
candidate changed since the game it was copied from: a set of regions and a
set of world-wide state groups. It compares the candidate with its base. Parts
that still share storage are skipped without comparing values, and the rest
are compared by value. A region is written when anything it owns changes:

- an actor or item that was there before or is there after;
- a per-actor table entry of such an actor;
- an actor or region draw stream;
- the region's identity namespace.

Everything else is world-wide. Derived caches and host outputs are not state.
`Game` is destructured without a rest pattern, so a new field doesn't compile
until it is classified. Tests check each attribution and run real
transitions, checking that a write set is empty exactly when the games are
equal. Mutants that ignore actor changes or the clock both fail them.

A local probe recorded the write set of every commit of
`active_mob_bench --steps 64` (13,240 commits):

| Write | Commits | Share |
| --- | ---: | ---: |
| One region | 12,987 | 98.1% |
| Two or three regions | 9 | 0.1% |
| All 20 regions | 244 | 1.8% |
| Event history | 13,240 | 100% |
| Intention queue | 13,174 | 99.5% |
| Clock | 507 | 3.8% |
| Actor perception and visibility revisions | 146 | 1.1% |
| Any other world-wide state | 0 | 0% |

Three findings change the phase 4 design:

- **Clock advances batch every region's due work.** All 244 commits that
  write every region advance the clock. Advancing it resolves every
  preparation that falls due, in every region, inside the commit that
  happened to need the new time. The fixture's mobs share 100-tick turns, so
  40 to 80 actors' melee preparations complete together. Each such commit
  would invalidate all work run ahead. Due preparations must instead resolve
  as region work, in commit order. The December 13 model counted only 0.4%
  world-wide writes, because it didn't trace this path.
- **The intention queue is written by almost every commit**, so it must be
  partitioned by actor or region before anything runs ahead, as the
  [shared state table](#shared-world-wide-state) proposes.
- **The event history and the clock are commit-ordered.** Only the commit
  thread appends to them. They conflict only with actions that read them,
  which read sets will show.

The two world-wide perception revisions on `ActorStore` are counters that
invalidate caches. They are written in about 1% of commits. Revisions per
region would remove that conflict.

### Phase 3: read sets, December 14, 2026

`crates/simulation/src/read_set.rs` records which regions a transition reads.
The actor and item stores report each read to a recorder on the current
thread:

- reading an actor or a ground item reads its region;
- reading a carried item reads its carrier's region, in the base or the
  result;
- a lookup by location reads that location's region;
- looking up an identity that doesn't exist reads the region whose namespace
  would create it, so a later creation there is a conflict. Setup identities
  are never created during play.

Iterating every actor or item, or a world-wide index such as the timer
schedule, is a *scan*. Scans are counted by call site, so the code that reads
the whole world can be found. Recording compiles only in tests and with the
simulation crate's `read-sets` feature; elsewhere the hooks are empty. Unit
tests cover each attribution and the recording lifecycle. Mutants that
record setup lookups, lose the scan's call site or resolve carriers in one
game only each fail them.

A local probe recorded `active_mob_bench --steps 64` (12,764 commits) and
removed itself afterwards. Recorded around a whole transaction, every commit
scans and reads all 20 regions. The scans come from passes that run after
every action, whatever it did:

| Pass | What it reads |
| --- | --- |
| Settling: aggravation, periodic searches and relocations, wandering population | world-wide owner indexes |
| Reconciling: awareness, control contacts, passive discovery, recovery contexts | every loaded actor or item |
| Resolving preparations | every loaded actor, with the validity proof to skip unchanged ones |
| Finding the next decision and next attack tick | the whole schedule |
| Portable light emitters | every item, about 154 times per commit |
| Host intention changes, suspensions and ends | every preparation and loaded actor |
| Host observer selection and observation knowledge | every loaded actor |

Recorded around only the simulation's execution of each AI intention, with
those passes excluded:

| Measure | Commits | Share |
| --- | ---: | ---: |
| AI turns | 12,700 | 99.5% |
| AI turns reading exactly one region | 12,700 | 100% of AI turns |
| AI turns that also scan, all through `has_wards` | 80 | 0.6% |
| AI turns writing all 20 regions (clock advances) | 219 | 1.7% |

The 64 player commands were recorded whole and read every region through the
host's observer passes.

With region read and write sets, independence is a property of the commit
sequence. Counting every multi-region commit as a barrier leaves 361 barriers
and runs of 39 commits on average between them. Inside a run, a later commit
depends on an earlier one only if one writes the region the other reads. If
every commit cost the same and workers could run ahead in commit order, the
critical path gives:

| Workers | Commits per step |
| ---: | ---: |
| 2 | 1.90 |
| 4 | 3.57 |
| 8 | 6.07 |

Running only consecutive commits together does much worse, 2.48 per step with
four workers. Same-tick turns are ordered by identity, and identities are
grouped by the region that created them, so consecutive commits are often in
the same region. Phase 4 has to look ahead past them.

The findings for the remaining phase 3 work:

- **An action itself is region-local.** Everything world-wide is in the passes
  above, not in the rules for acting. Those passes have to become region work
  that runs for the regions a commit wrote. They can't stay in every
  transaction.
- **Most passes already have region-shaped indexes.** Owner indexes, timer
  schedules and ward counts are world-wide only because one map holds them.
  Splitting them by region turns each scan into a read of the commit's
  regions.
- **The host's observer passes belong to the commit thread.** They decide
  what to publish, not what happens. They can read the write set instead of
  every observer.
- **Light emitters were a separate performance defect.** They iterated every
  item about 154 times per commit. The emitter signature now walks only the
  fuel index, since only a fuelled item can emit.

Next in phase 3:

1. **Region work for due preparations and the settle passes.** Partition
   their indexes by region and run each pass for the regions a commit wrote.
   This removes the 219 all-region clock-advance writes and every scan in
   the table above. The [design](#settled-boundaries-and-audiences) follows.
2. **Partition the intention queue** by actor or region.
3. **Replace bespoke proofs.** Use read and write sets for the
   affected-observer exclusion, preparation validity and region-contribution
   checks where the measured gain holds.

### Phase 3 close-out measurement, December 18, 2026

After the drained queues, touched-actor passes, event-driven residency and
region-local light, `active_mob_bench --steps 64` with `read-sets` recorded
12,764 commits. The access log now splits an AI turn's reads at the end of
the simulation's execution. What the host reads afterwards (transitions,
intention changes, observations) runs on the commit thread in commit order.
It adds serial cost but never invalidates work run ahead, so the estimate
doesn't count it as a conflict. Player commands are not split.

| Measure | Commits | Share |
| --- | ---: | ---: |
| AI turns, split at the execution | 12,700 | 99.5% |
| Commits whose simulation reads scan every region | 12,764 | 100% |
| Writing one region | 12,521 | 98.1% |
| Writing all 20 regions (clock advances) | 235 | 1.8% |
| Intention queue written | 12,700 | 99.5% |

Every commit is still a barrier, so running ahead gains nothing yet (1.0
commits per step with 2, 4 or 8 workers). The writes are as region-shaped as
before. The reads are not: five call sites inside the simulation's
execution scan on every commit.

| Site | What it reads |
| --- | --- |
| `has_discovery_cues` | whether any actor anywhere has a guise |
| emitter signature | every fuelled item, to detect a changed light |
| recovery contexts | whether any actor anywhere recovers by context |
| preparation pass | every loaded actor, to skip the unchanged ones |
| footprint exclusion | every candidate observer's stamp, and the candidates are every AI actor |

The first three ask whether a world-wide owner index is empty or unchanged.
Reading an index conflicts only with a commit that writes it, so each index
becomes a read and write key of its own, not a scan. The last two need the
inverted query: start from the regions and actors a commit wrote, and visit
only the preparations and observers that can see them. The footprint index
already answers which observers touch a set of regions.

The host's commit-thread passes scan too: preparations, emitters, loaded
actors, footprints and map disclosure candidates. They cost serial time on
the commit thread, which phase 4's estimate must charge, but they don't
block lookahead.

The close-out order:

1. **Intention queue.** Key intention identities by the region that issues
   them, as actor and item identities are, and chunk the queue by actor, so
   a commit writes the entries of its own actors only.
2. **Owner indexes as keys.** Guise, contextual-recovery and fuel owners
   become read and write keys.
3. **Inverted preparation and observer passes.** Visit what the commit's
   writes can reach, not every candidate.
4. **Clock advances.** Resolve due preparations as region work. (Done
   differently: advances read every loaded region; see below.)
5. **Re-measure and decide.** Phase 4 goes ahead only if the estimate,
   charging the commit thread's serial cost, still clears two commits per
   step with four workers. (Done: it does not; see
   [the decision](#serial-cost-and-the-phase-4-decision-december-19-2026).)

**Intention queue, done.** An intention's identity now comes from the
namespace of the region its actor is in when it is issued, as actor and item
identities do, and the queue is chunked by actor. A commit writes the queue
entries of its own actors and its region's counter, both region writes. Its
occupancy, which bounds admission, is a world-wide key: admission records it
as a read, and only a commit that changes the number of entries writes it.
An AI turn admits and resolves its decision in one commit, so it leaves the
count as it was. Identity order is admission order only within one region,
so checkpoint validation compares a preparation's origin and latest
intention only when one region issued both. Unavailable actors' queued work
resolves in identity order. Save format 107 records the per-region
counters.

**Owner indexes, done.** The guise, contextual-recovery, hallucination-clock,
fuel and ground-scare indexes are world-wide keys. Asking whether one is empty reads its
key alone. Listing its members reads the key and each member where it is,
so a lit torch read in region 3 reads region 3. A commit writes the key only
when the index's membership changes, which also writes the member's region.
The same 64-step run now shows no intention-queue writes at all. The
discovery, emitter and recovery scans are gone. The preparation pass and the
footprint exclusion still scan on every commit, so every commit is still a
barrier.

**Preparation pass, done.** The actor store keeps an index of actors with
recorded work, a world-wide key, and the pass visits only its members: a
visit to any other actor changed nothing. A pass at the same tick as a
*settled* one doesn't read the index either. A settled pass noted every
owner with work, changed nothing and didn't stop early, and nothing changed
after it. The next pass then visits the owners that changed since, with work,
and the noted owners its skip proof doesn't cover. Each noted owner keeps
its target and its record's stamp, so a skip reads neither actor and
consults only the derived footprint index, never the stamp table. Whether
the current record is settled is a key of its own, `PreparationSettlement`.
A pass that measures from a record reads it. A commit writes it when it
leaves the record unsettled or changes whether it is settled. A commit that
settles its own work therefore orders no later pass.

The same 64-step run: commits that scan fell from 12,764 to 3,794. The only
site left is the awareness pass's footprint exclusion, in 3,559 commits.
The owner index changed in 11,098 commits and the settlement in 3,589, but
only passes without a settled record read them. Lookahead is still 1.0,
because every commit, scanning or not, still reads all 20 regions.

A sampled trace of where the simulation phase first reads each region
(every 50th recording, 5,260 first reads) names those readers:

| Reader | Share of first reads |
| --- | ---: |
| awareness pass: every AI actor's eligibility (`reconcile_awareness` and its footprint candidates) | 67% |
| preparation visits, in passes without a settled record | 20% |
| intention identity issue (the actor's region) | 5% |
| portable light reference witnesses | 5% |
| polymorph physics | 3% |

**Awareness pass, done.** It now takes the preparation pass's shape. Its
record at a tick keeps each reconciled observer's engagement and the stamp
its footprint was noted at, the AI actors it passed over as frozen, and the
AI directory. A later pass at the same tick considers only these observers:

- AI actors that changed since, or whose AI entry changed;
- observers that were frozen then;
- observers the record holds no footprint for;
- observers whose recorded footprint the changes touch.

Eligibility and engagement follow an observer's record and the clock, so an
unchanged observer stays as it was; only the frozen bit is checked live.
An attack's listeners use the same proof with the regions the attack
reaches. `AwarenessSettlement` is the record's key, written by the same
rule as the preparation settlement. The pre-check that asked whether any
actor of an enemy faction existed anywhere is gone. Only perceivable
subjects become hostile contacts, and the projection finds those.

The same 64-step run, with the access log now naming what each waiting
commit waited for:

| Measure | Preparation pass done | Awareness pass done |
| --- | ---: | ---: |
| Commits that scan (barriers) | 3,794 | 820 |
| Commits reading all 20 regions | 12,764 | 1,283 |
| Commits reading 4 or 5 regions | 0 | 9,243 |

The remaining barriers are clock advances (488), each scanning physics,
creature time and the clock, plus a few hundred scans in scroll control,
creature time and items. Lookahead is still 1.0. With four workers, 11,243
commits wait for a region the commit before them wrote, 819 are barriers
and 701 wait for the latest barrier. Scans no longer serialize the run.
Where its writes land does.

**Why region reads chained every commit.** The workload runs its AI in actor
order, and its actors are numbered region by region, so each cycle runs
regions 1 to 20 in turn. Every commit read the regions on either side of its
own, and usually region 1, so every commit depended on the one before it:
12,763 of 12,763 consecutive pairs. Removing every barrier from the estimate
still gave 1.0. If each commit read only its own region and region 1, four
workers would reach 2.46. The neighbour reads came from four proofs that were
coarser than the checks they stand for:

- **Hearing in the footprint.** An observer's footprint includes the regions
  its hearing scene reaches, and the scene builder's read set takes in whole
  linked regions. But only attack-sound alerts read hearing, and they test
  single cells. The preparation skip and awareness reconciliation now test
  the regions the observer sees or senses by local awareness. An attack
  listener is unreached when its seen regions miss the attacker's body and
  its recorded heard cells miss the attack's source and impact cells.
- **Preparations across ticks.** A preparation pass measured from a record
  only at the same tick, and a visit that changed something discarded the
  record. A noted owner's proof now lasts until its work is due or either
  party's creature projection may change. A pass whose own visits changed
  something still leaves a record, carrying the owners its changes reached.
- **The scheduler.** Settling read the next actor's readiness into the
  transaction. The next actor, which is in the next region, is scheduler
  state, answered in commit order like the next actor's identity.
- **Light references.** Every residency check read each reference point's
  target, the player in region 1, even with no light burning, when the
  references are never compared.

The same 64-step run after each step. The preparation change alone left
lookahead at 1.0, since the hearing footprint still reached the neighbours:

| Measure | Preparations across ticks | Seen footprints | Scheduler, light | Heard cells |
| --- | ---: | ---: | ---: | ---: |
| Commits reading only regions they write | 235 | 397 | 9,209 | 10,590 |
| Consecutive commits that depend | 12,763 | 7,194 | 6,848 | 5,448 |
| Lookahead, 2 / 4 / 8 workers | 1.0 / 1.0 / 1.0 | 1.47 / 1.80 / 2.17 | 1.50 / 1.85 / 2.25 | 1.63 / 2.16 / 2.82 |
| The same, clock advances not barriers | 1.0 / 1.0 / 1.0 | 1.49 / 1.89 / 2.39 | 1.53 / 1.94 / 2.48 | 1.67 / 2.27 / 3.10 |

Gameplay was identical in every run: the same moves, strikes and saved
bytes. Five actors share each region, so consecutive turns in one region
still depend; that alone bounds four workers near 2.6. The remaining
neighbour reads are attack listeners whose hearing reaches the attack, which
is a real dependency, and due preparations at clock advances. The estimate
does not yet charge the commit thread's serial cost (step 5).

**Clock advances, done.** A clock advance was a barrier: it recorded a scan,
and so did the passes it runs, which visit every loaded actor or item. Those
are fall retirement, physics integration under gravity, due creature timers,
and, before the first commit or after the clock moved, the scare-contact and
carried-hunger sweeps. Each now reads every loaded region instead
(`read_set::loaded`), and the store accessors it uses take the proof that it
did. Loading or unloading a region changes geometry, which conflicts with
every transition, so the set of regions read can't change unseen. An advance
then waits only for the regions' latest writers, not for every earlier
commit.

Resolving due preparations as separate region work was estimated first and
set aside. The estimate replayed each clock advance that wrote every region as
a clock unit and one unit per region, each reading and writing its own
region. At one step per commit, even free region units gained four workers
about 0.05 commits per step: each region's later turns depend on its own
strikes however the work is split. Measured time reverses this (see the
[serial-cost measurement](#serial-cost-and-the-phase-4-decision-december-19-2026)):
an advance costs several turns.

The same 64-step run, with gameplay and saved bytes unchanged:

| Measure | Heard cells | Clock advances |
| --- | ---: | ---: |
| Barriers | 835 | 283 |
| Lookahead, 2 / 4 / 8 workers | 1.63 / 2.16 / 2.82 | 1.68 / 2.32 / 3.26 |

Removing every remaining barrier would give 2.35 with four workers. They are
the footprint exclusion's stamp table, scans in items, combat, streaming and
theft, and the 488 advances still read every loaded region, since a world
with gravity integrates every actor each tick. A rest index, visiting only
actors that may move, would let an advance read just the regions with due
work; the estimate, keeping the other barriers, puts that at 2.37.

### Serial cost and the phase 4 decision, December 19, 2026

The estimates above give every commit one step. The access log now times each
commit on the engine thread and splits the time in two. The execution, from
capturing the candidate to the end of the simulation's execution, is what a
worker would run. Everything else is serial: the host's work afterwards,
publication, and the time between commits (scheduling, saving and the
bench's driver). `charged_speedup` replays the log with one commit thread and
N workers besides it, so two workers can exceed twice one thread. An execution starts when a worker is free and every commit it
depends on has committed. A commit's serial part runs after its execution
and after the previous commit, in commit order. The speedup is the
single-thread time divided by the replay's.

On the same 64-step run (one run; three more agreed within 6%):

| Measure | Value |
| --- | ---: |
| Execution time | 3,738 ms |
| Serial time, recording included | 2,175 ms (37%) |
| Serial time without the `read-sets` recording | about 1,745 ms (32%) |
| Clock advances' share of execution | 860 ms in 488 commits (23%) |
| Mean execution, AI turn / clock advance | 0.23 ms / 1.76 ms |

Recording barely changes the execution (3,650 ms of simulation without it,
3,710 ms with it), but adds about 350 ms of serial time, mostly the write set
computed at each commit. The estimates below scale serial time
down to the unrecorded run. About 970 ms of that serial time is in no named
engine phase.

| Model, 2 / 4 / 8 workers | Speedup |
| --- | ---: |
| Commits wait for their dependencies' commits (as measured) | 1.38 / 1.39 / 1.39 |
| No dependencies: serial time alone bounds it | 2.93 / 3.14 / 3.14 |
| No serial time: dependencies alone | 1.38 / 1.56 / 1.64 |
| Same-region successors wait only for the predecessor's execution | 1.61 / 1.61 / 1.61 |
| That, with clock advances split into region units | 1.79 / 1.82 / 1.82 |
| That, with half the serial time | 2.14 / 2.14 / 2.16 |

The fourth row models the planned region workers: a worker runs its region's
actions in order on its own copy, so it need not wait for the commit thread
between them. The last two rows are what-ifs, not measurements: each clock
advance's execution split evenly into one unit per region it wrote, and serial
time halved.

**Phase 4 does not go ahead now.** Charging the commit thread's serial cost,
four workers reach 1.4 to 1.6 times one thread, short of the 2.0 the plan
requires. Two costs, not read sets, now bound it:

- **The serial commit thread**, a third of the engine's time. Even with no
  dependencies at all, it caps the speedup near 3. Publication (370 ms),
  observer perception (270 ms), region transitions (200 ms), journal
  serialization (140 ms) and the unattributed 970 ms are the targets.
- **Clock advances**, a quarter of the execution. Each settles every region's
  due strikes and integrates every actor in one commit, and every later
  commit waits for it. Splitting that work into region units, the plan's
  original step 4, matters once time is charged.

Only both together clear 2.0 with four workers, and only in the region-worker
model. A tie order that doesn't run one region's turns back to back would help
further; region-keyed identities make same-region actors adjacent at equal
readiness. It changes which turn runs first, so it is a gameplay decision.
Shrinking the serial commit pays off without phase 4, since it is a third of
single-thread time. It is the proposed next milestone, with region work for
clock advances after it, and a new measurement before any speculation
runtime.

### Serial commit, first cuts, December 19, 2026

Throwaway timers on the engine thread attributed the 64-step run's serial time
(12,700 AI turns, a build without recording):

| Serial part of an AI turn | ms |
| --- | ---: |
| Resolving the action for observers: scenes, event receipts, projection checks, navigation, new actors | 641 |
| Publishing: intention changes, explored and observation knowledge, rollback boundary, journal admission, publication | 475 |
| Region residency after the action | 179 |
| Capture, admission and other steps | 83 |
| The bench's own checks between engine calls | 314 |

The last row isn't engine work. The bench now calls
`access_log::engine_entered` before each engine call, so the time since the
previous commit no longer includes its checks. That accounts for most of the
"about 970 ms in no named phase" reported above. The rest was observer
resolution, which the engine profile only partly names.

Observer resolution handles about 19 of the roughly 101 loaded actors per
turn. Its per-observer work (a scene from before, the commit's event facts,
two projection checks) is about 8,000 instructions. The count follows from
lit sight: an observer sees 16 cells, two regions either way, so a change in
one region reaches about four regions' worth of actors. Excluding observers
by seen regions instead of their whole footprint, which adds hearing, would
not help this bench, since sight already covers hearing everywhere it's lit.
It may help on dark Rogue floors; that isn't measured or implemented.

The one change with a measured gain: the engine found the actors a
transaction added and removed by looking up every loaded actor in the other
game, twice per AI turn. `Game::actor_membership_since` now compares only the
actor chunks the candidate no longer shares with its base. It records no read,
since against its own base the answer is what the transaction wrote. Debug
builds compare it with the full scan.

Four interleaved runs each of the previous and new binaries, on one machine
(timings vary about 10% from run to run, so ratios to each run's own
simulation time are compared):

| Measure | Before | After |
| --- | ---: | ---: |
| Engine time outside the simulation, without recording (median) | 1,446 ms | 1,318 ms |
| Same, as a share of simulation time | 0.404 | 0.374 |
| Serial time / execution time, recorded | 0.59 | 0.40 |
| Speedup charging serial cost, recorded, 2 / 4 / 8 workers | 1.35 / 1.35 / 1.35 | 1.39 / 1.41 / 1.41 |

Gameplay, work counts, saved bytes and replay are identical. Most of the drop
in recorded serial time is the bench's checks leaving the measure; with
recording, each skipped lookup also skipped a recorded read, so the change
saves more there (about 200 ms) than without it (about 130 ms).

The speedup barely moves because dependencies, not serial time, now bound it
(the "dependencies alone" row above). Three more findings limit what further
serial cuts can buy:

- **The host phase reads every region.** In every recorded AI turn, the host's
  reads cover all 20 regions. They come from the observer list over every
  loaded actor, the footprint stamp table, and the list of every actor's
  preparation. Host work can't move to the workers until those reads are
  narrow.
- **The journal is serialized at its position.** Journal entries refer to
  recent entries by their offset from the record's own position, so encoding
  (about 130 ms) needs the commit order. Moving it off the commit thread
  means encoding references after the order is fixed.
- **Checks that were considered and not changed:** re-validating each
  observer's projection on the game before the action (about 0.7% of a turn;
  dropping it would rest on an invariant no check enforces), and journal
  entry identifiers (the profiler counts their hashing as 1.7% of
  instructions, but with the CPU's hashing instructions it's about 15 ms).

So the serial commit can't be halved with local cuts like this one. Halving
it needs either the host phase moved into the workers, which first needs its
reads narrowed to the regions it touches, or journal references encoded after
the commit order is fixed. Both are larger changes. Meanwhile dependencies
bound the speedup at least as much, so splitting clock advances into region
units, the other half of the decision above, is the next step either way; see
[units within a transaction](#units-within-a-transaction-december-19-2026).

### Units within a transaction, December 19, 2026

A recorded transaction is now divided into units at the boundaries the
simulation already has (`read_set::unit`):

- **Framing:** opening a host transaction, with whatever the host did in the
  candidate before it, such as admitting the AI's intention, and closing it.
- **Transition:** the action itself.
- **Clock:** each clock advance, with physics, due timers and the sweeps that
  follow.
- **Visit:** each owner's preparation visit, in the pass's identity order.

Gameplay order doesn't change. Each unit keeps its reads, its time and a
snapshot of the game where it began. The access log takes each unit's writes
from consecutive snapshots, and `charged_speedup_in_units` schedules units as
commits of their own. The rules:

- A unit waits for the earlier commits whose final writes it read, and for
  the earlier units of its own commit that wrote what it read, but only until
  they have executed.
- Other commits see only what a commit wrote in the end. When one unit takes
  an intention and a later unit queues one, the count doesn't order the next
  commit.
- Transaction-scoped state (`WorldState::Continuations`: host continuation,
  region boundaries, the light settlement) is a barrier within its commit
  only. Commits never write it, since each transaction leaves it as it found
  it.

The five copies of the host transaction's framing are now one helper,
`Game::host_transaction`, which also marks the framing units.

In the 64-step run, the 12,764 commits have 25,528 framing units, 12,764
action units, 488 clock units and 108,353 visits, about 8.5 per commit. Three
recorded runs (the units' snapshots add about 10% to recorded execution and
serial time, alike, so ratios are compared within each run):

| Measure | Whole commits | Units |
| --- | ---: | ---: |
| Speedup charging serial cost, 2 / 4 / 8 workers | 1.38 / 1.40 / 1.40 | 1.36 / 1.63 / 1.81 |

Execution by kind, of about 5,100 ms: visits 2,900, actions 1,940, clock
advances 200, framing 140. The clock units are small: each reads every loaded
region, but together they wait only about 40 ms. Narrowing their reads, the
step this work was meant to lead to, buys nothing measurable here.

At 4 workers, units wait for (ms):

| Cause | ms |
| --- | ---: |
| Visits, for a commit-local unit of their commit | 8,200 |
| Closing framing, for the commit's other units | 1,640 |
| Visits, for the latest barrier | 560 |
| Opening framing, for an earlier commit's region | 500 |
| Actions, for the opening framing | 480 |
| Visits, for an earlier commit's region | 400 |
| Actions, for the preparation settlement | 340 |

Visits wait mostly on their own commit's action. The action writes
transaction-scoped state (it refreshes the light settlement), and visits that
change actors refresh it again. A throwaway variant that let visits and clock
advances write it without ordering the commit's later units raised the
estimate only to 1.65 / 1.86 at 4 / 8 workers. Visits then waited on the
action's region instead, which they read anyway. Making the light settlement
region-keyed would buy little, so it isn't done.

What bounds the units estimate now:

- **Each commit's work is mostly a chain.** The action runs first, the visits
  depend on it, and the closing waits for all of them. Units let visits of one
  commit run beside each other and beside other commits' units, and that is
  where the gain at 8 workers comes from.
- **Serial time** is about 28% of the recorded total, a ceiling of about 3.5
  at any worker count.
- **Barriers:** 144 actions write the actors' world-wide revisions, and about
  1,060 visits and 130 framing units scan. The host phase, which scans, still
  runs on the commit thread.

So splitting transactions into units is worth about 0.24 at 4 workers and 0.41
at 8 on this bench. That is more than any other change measured here, but the
estimate stays well under 2. Raising it further needs the action's own work to
depend less on whole regions (the visits read the action's region), or the
serial part cut further, as the section above describes. Neither is a local
change. Phase 4 remains unauthorized.

### The host phase, and when writes become visible, December 19, 2026

The host-phase milestone set out to index the host's three all-region scans
(the observer list over every loaded actor, the footprint stamp table and the
list of every preparation). The idea was that its reads would narrow, its
serial time would shrink, and its work could later move to the workers.
Measuring first changed the plan, and no index was built.

**The scans cost almost nothing.** A 16-step instruction profile puts the
host's serial work per AI turn at about 340,000 instructions, spread over
many parts:

| Part | Share |
| --- | ---: |
| Event facts for each affected observer | about 21% |
| Region residency after the action | about 19% |
| Journal encoding and queueing | about 15% |
| Choosing affected observers | about 12% |
| Reconciling actors | about 9% |
| Projection checks | about 8% |
| Map disclosure, intention changes, scene capture | about 15% |

The scans sit inside the cheaper rows. Deriving intention changes, which
lists every preparation, costs about 14,500 instructions per turn in all
(about 4%). The stamp table and the observer list are a part of the
affected-observer and reconciliation rows. Indexing the scans would narrow
the recorded reads, but save at most a small part of those rows.

**Host work isn't what bounds the estimate.** The access log now times the
host's part of each commit (`timing.host`): about 2,000 of the roughly
2,050 ms of recorded serial time. Two more estimates measure what moving it
would buy:

- `charged_speedup_with_host_on_workers` runs the host's work as part of each
  commit's last unit, on the workers. The unit then also reads the host's
  regions and keyed state, but without its scans, as if they were indexed.
- A throwaway variant also dropped the host's reads entirely, the most that
  any narrowing could give.

**Writes become visible too late.** The estimates so far let an execution read
an earlier commit's write only once that commit has committed, and commits
happen in order. So depending on any recent commit means waiting for every
earlier one. `charged_speedup_forwarding` instead lets an execution read an
earlier commit's result as soon as that commit's execution ends: a runtime
that forwards uncommitted results in commit order and validates them at
commit, like multi-version designs such as Block-STM. It assumes no
execution is redone, so it's an upper bound for such a runtime.

Three recorded 64-step runs, 2 / 4 / 8 workers:

| Estimate | Wait for the writer's commit | Forwarding |
| --- | ---: | ---: |
| Whole commits | 1.38 / 1.40 / 1.40 | 1.82 / 2.08 / 2.21 |
| Units | 1.36 / 1.63 / 1.81 | 1.44 / 1.79 / 2.19 |
| Units, host work on workers without scans | 1.35 / 1.61 / 1.75 | not measured |
| Same, with no host reads at all (throwaway) | 1.36 / 1.63 / 1.78 | not measured |

Moving the host's work to the workers makes the estimate slightly worse even
without its scans. The host reads the regions around each commit (4 or 5 in
most commits, all 20 in about 3,500), so as worker work it adds dependencies
that the commit thread never had. Dropping its reads entirely only matches
the units estimate. Taking about 2 s of serial work off the commit thread
changes nothing, because the executions themselves form a chain.

Forwarding is the only change measured here that crosses the plan's
two-commits-per-step gate, and only for whole commits at 4 or more workers.
Units do worse than whole commits with forwarding at 2 and 4 workers, since a
unit's commit-local waits then dominate. So:

- **The host phase stays on the commit thread.** Indexing its scans can
  wait until host work has a reason to move.
- **Serial cuts help a single-threaded server directly,** but they don't
  raise the parallel estimate. Each of the parts above is a separate,
  modest change.
- **A parallel runtime would need forwarding to reach 2 on this bench,**
  before charging for validation, redone executions and its own bookkeeping.
  That is the phase 4 question, which remains unauthorized.

### A forwarding runtime, measured offline, December 19, 2026

`charged_speedup_forwarding` above assumed nothing is ever redone and that
every turn is known in advance. It also left out three costs:
- redoing work that read something stale;
- not knowing whose turn comes next;
- building each execution's view from uncommitted results.

`speculate` in `crates/server/src/access_log.rs` schedules whole commits the
way such a runtime would. Each execution starts as soon as a worker is free,
reads the latest forwarded writes, and is started again when an earlier
execution replaces something it read. Only useful work counts towards the
speedup: the commits' own execution and serial time, not reruns or views.
A design was worth writing up only if this still cleared about 1.6 at 4
workers after every cost.

**Event receipts were not recorded reads.** Execution reads the event log in
two ways:
- By position within its own transaction, from a length taken at the start of
  a step. Absolute positions are assigned at commit, so this orders nothing.
- Through the acting observer's receipts, which earlier commits write. This
  does order turns.

Read sets now record which observers' receipts a transaction reads, and each
commit records which observers' receipts it changed. Of 12,764 recorded
commits:
- 9,321 read one observer's receipts, 3,160 read two, and a few read up to
  101.
- 9,135 change no receipts; the rest change 2 to 60 observers' receipts.

A transaction's participants receive their receipts during the execution.
Other witnesses' receipts are recorded afterwards, by the host on the commit
thread, so the realistic case is that a reader sees receipts only once their
writer commits.

**Turns are predictable eight ahead most of the time.** Each commit records
whose turn it was and the 16 turns the scheduler expects next, assuming
nothing changes anyone's readiness (`Game::predicted_turns`). The scheduler
is always right one turn ahead. How often it named the right actor `k`
turns ahead:

| k | 1 | 2 | 3 | 4 | 5 | 6 | 7 | 8 |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| Named correctly | 1.000 | 0.982 | 0.963 | 0.945 | 0.926 | 0.908 | 0.889 | 0.871 |

For 11,111 turns (87%), the schedule eight turns earlier already named the
actor. For each lead from 1 to 7, there were 236 turns. A 16-step diagnostic
run found 55 such breaks, and every one followed a turn of 29 units or more:
a clock advance whose preparation visits re-planned other actors.

**Building a view costs about as much as finding a commit's writes.**
`diff_ms` times `write_set_since` for each commit: 14–15 µs at the median,
43–46 µs at p95, and 250–266 ms over a run. An execution's view is charged
the diff of every earlier commit still uncommitted when it starts. That is
about 105 µs per execution at 4 workers, because the commit thread trails
the workers by about seven commits. This is an estimate: finding the
changes is not copying them. The receipts map and the event log would also
need merges that the diff doesn't time.

Three recorded 64-step runs, 2 / 4 / 8 workers. Each row adds to the one
before, except the lazy rows, which change only how stale work is found:

| Assumption | Speedup | Reruns at 4 | Wasted worker ms at 4 |
| --- | ---: | ---: | ---: |
| Eager: redone as soon as a write it read is replaced | 1.83 / 2.07–2.09 / 2.21–2.22 | 6,790–6,810 | 4,260–4,510 |
| Lazy: found stale only when it ends | 1.51 / 1.76–1.77 / 1.90–1.91 | 5,820–5,830 | 6,730–7,150 |
| Eager, receipts visible at execution end | 1.83 / 2.07–2.09 / 2.21–2.22 | 6,870–6,890 | 4,260–4,510 |
| Eager, receipts visible at commit | 1.76–1.77 / 1.99–2.01 / 2.10–2.11 | 7,830–7,860 | 4,830–5,100 |
| Plus turns known only when predicted, at most 8 ahead | 1.76–1.77 / 1.99–2.01 / 2.10–2.11 | 7,470–7,500 | 3,120–3,280 |
| Plus building views | 1.64–1.65 / 1.85 / 1.94–1.96 | 7,560–7,570 | 3,500–3,690 |
| Same, lazy | 1.36 / 1.56 / 1.67–1.68 | 6,600–6,630 | 4,860–5,160 |

Execution totalled 5,010–5,350 ms and serial work 2,020–2,140 ms. Views
cost 1,330–1,420 ms of worker time at 4 workers.

Three things stand out:
- **Eager speculation is exactly the forwarding estimate.** A worker that
  restarts each time a write it read is replaced is busy until its last
  dependency is visible, just as if it had waited.
- **Receipts and turn prediction cost little.** Receipts visible only at
  commit cost about 0.08 at 4 workers. Gating turns on prediction costs
  nothing measurable, because forwarded dependencies already hold turns back
  further than the scheduler's horizon. It even cuts wasted work, since turns
  start later.
- **Views cost about 0.15.**

**Result against the bar.** With every measured cost, eager speculation
reaches 1.85 at 4 workers, which clears 1.6. A runtime that finds stale work
only when it finishes reaches 1.56, which does not. So a design is worth
writing up only if it invalidates dependents as soon as a replaced version is
published, and builds views at about the cost of a diff.

These estimates still leave out several costs:
- recording and validating read sets in a production build;
- the version store's bookkeeping and memory;
- executions of wrongly predicted turns, which cost only worker time;
- every bench other than this one.

Worker time rises to about twice the serial execution: useful work, plus
3.5–3.7 s redone, plus views. Earlier estimates in this plan that don't
treat receipts as reads overstate forwarding by about 0.08. Implementing
phase 4 remains unauthorized.

The [forwarding runtime note](forwarding-runtime.md) records how such a
runtime would work, why it is probably not worth building, and the gates
before any implementation.

### Settled boundaries and audiences

The post-action passes rest on one invariant: a committed game is *settled*.
Every queue of pending work is empty, and every reconciliation is at its fixed
point. A transaction disturbs only what it wrote, so its passes need to
revisit only what can see that. Two kinds of pass follow from this.

**Drained queues.** Pending aggravation trials, periodic searches and
periodic relocations are queued during a transaction and drained before it
commits. At a commit boundary they are empty, so a transaction that reads
them reads only what it queued itself. `Game::debug_assert_settled` checks
this in debug builds where the simulation commits an action and where the
host publishes a transaction, and the queues no longer count as scans. The
simulation and server suites pass with the check.

**Scheduler queries.** Every action ends by asking when anything happens
next: the next decision, attack, creature timer, fuel expiry and periodic
clock. These queries run on the commit thread, between transactions, so the
recorder doesn't count them (`read_set::schedule`). They only borrow the game.
When the answer moves the clock, the advance reads every loaded region: it
settles due work and integrates physics in each of them. It is counted, so
measurements can tell advances apart, but it is not a barrier.

**Touched actors.** A commit (`Game::commit_settled`) records the actor and
item mutation ledgers' positions. A pass in the next transaction asks for the
actors touched since: those changed, created or removed, and the carriers,
before and after, of changed items. Changes made between transactions, such
as scenario setup, count as touched. Carried-hunger reconciliation now visits
only touched actors. Debug builds compare it with a sweep of every actor, and
every commit checks that the sweep finds nothing unsettled.

**Commit facts.** A commit also records the clock, weak identities of the
geometry and faction-hostility tables, and the frozen regions. Weak
identities keep nothing alive, so writes after a commit stay in place; a first
version that kept the whole committed game made them copy shared tables. The
item ledger records whether each changed item was an active ground scare, and
configuring a new AI touches the actor. Scare-scroll contacts use these. After
a commit they visit the touched actors, and AI actors beside a cell where an
actor or ground item changed, if a ground scare lies there now or one left it.
With no active ground scare anywhere, which the ground-scare index answers as
one key, a candidate's contacts can only clear, so its contact cells are not
inspected. They sweep every actor before the first commit, or when any commit fact
changed. Debug builds check after each candidate pass that a sweep of every
actor changes nothing.

**Residency on events, release on a schedule.** Region residency is no
longer planned after every command. Inside a transaction it only grows:
loading or activating a region depends on a pin that needs it, which only a
moved observer, changed geometry or a changed pin can create. Regions nothing
pins any more are frozen and detached only when a command's clock crosses a
multiple of `Streaming::release_every` (1000 ticks by default, about ten
player turns). A period of 0 releases after every command. Save format 102
records the period with the scenario, so replay makes the same transitions.

The per-command question, `Game::residency_may_grow`, narrows to writes that
can change a pin rather than recomputing every pin and comparing. It reads
what changed since residency was last settled, a mark the host sets after
each transition, not since the commit: a command can still write after its
transition and before it commits. No region pin reads the clock, so time
passing alone needs nothing. The actor
ledger records, at each write, whether a field other than placement that pins
regions changed: being alive, how far its nonvisual sense reaches, the fall
an actor rides, its preparation's target, launch cells, step destination and
paid items, and condition reservations. An actor whose placement and pinned fields are as committed is
skipped unread. One that moved or changed a pin has only its own row built.
The index of who reads whom is consulted only when something now stands
outside the active regions, since a pin on it can ask no more than active. A
reference-point target that enters another region moves its horizon, so it
settles; one that moves within its region has the points' requirements
checked. Kept regions join a settlement as supplemental regions do: their
pins hold, but they never become floor-expansion roots. The transition that
applies a growing plan keeps them the same way; settling the horizon alone
would release them. Settlements inside a command, a wizard operation's
preload and a host handoff, only grow too, unless the period is 0. With
settling this rare, the planning memo that reused the previous command's
settlement no longer paid for its witness and was removed. Changed
geometry, frozen regions, reference points, floor activation, a pending
boundary and a changed item hold still settle in full. An actor that holds,
or has a relocation footprint, is read whenever it changed, even in place,
since neither is a pin input the ledger compares: a hold needs each side's
region loaded, or active, when the other's is, and a footprint needs what it
loads resident. A new hold joins actors in contact, whose reach already pins
each other's regions, and a preparation that needs a region raises its own
boundary, so these checks mostly clear moves. A light that
changed, or whose carrier did, needs only the regions it shines into to be
resident and the observers' requirements to hold. Debug builds check that a
transaction cleared by the question would settle to the resident regions.

Lights are region-local too. Inside a command, the light boundary stops time
for the host to settle only when light needs a region that isn't resident. It
remembers the geometry, burning lights and reference points it last settled
against, with the actor ledger at that moment. On each refresh it reads only
what changed since: the regions changed lights shine into, the pins of actors
that moved or changed a pin, and, when a light, a reference point or a followed
actor changed, what observers see. A change that needs nothing new becomes the
settled state, so the next refresh starts from it. Changed geometry, and the
first light lit or the last put out, which changes every actor's view, still
stop time. Holds and relocation footprints still settle whenever an owner
changes.

**Audiences.** Perception crosses region borders. An observer near a border
sees, hears and is lit from the next region. A change in region A can change
an observer in region B, so "run the passes for the regions a commit wrote"
must include every observer that perceives those regions: their *audience*.

- An observer's *reach* is the set of regions its perception reads: its eye
  scene, hearing and nonvisual senses, and the regions whose light reaches
  them. The simulation already computes these regions for streaming and for
  observer footprints. Debug builds check, with the read-set recorder, that
  perceiving reads nothing outside the declared reach.
- A region's audience is every observer whose reach includes it. It is
  derived from observers' locations, bodies, senses, emitters and geometry,
  and kept as a region-keyed index.
- A commit's passes revisit its changed actors and the audiences of the
  regions it wrote. They read those observers' regions and the audience index
  entries, not the world.
- Changing an observer's reach writes the audience entries of the regions it
  entered and left, so a concurrent commit that read them is re-executed.
  Read and write sets therefore gain a second key kind: a region's audience,
  separate from its state. Geometry changes are world-wide writes and
  rebuild every reach.
- Light is a second kind of reach. An emitter lights the regions its radius
  reaches, so a changed emitter changes every region it lights, and an
  observer's view reads the emitters that light its reach.

The audience index replaces the observer footprint cache, which records the
same regions as a cache that can only remove work. Awareness, recovery
contexts, passive discovery, control contacts and the host's observer passes
are its users.

## Shared world-wide state

Speculation must partition, key, or move to the commit thread every field
below:

| State | Today | Proposed |
| --- | --- | --- |
| `rules_rng` (now keyed per owner), the script runtime's `rng` | One stream | Keyed draws (rules done; script runtime later) |
| ID counters | World-wide | One conflict key; assigned at commit only if measured to matter |
| `tick` and the scheduler | World-wide | Commit thread (unchanged order) |
| `ActorStore` entries and indexes (timer deadlines, suspended timers, falls, hunger, searches, relocations, aggravation, guises) | One `Shared` map or set each, copied whole on write | Region-partitioned |
| `ItemStore`, `spatial_registry` | World-wide | Region-partitioned |
| `intentions` queue | Entries chunked by actor and identities per region; occupancy is a world-wide read key (done) | Per region, merged by the commit thread |
| `event_log`, `event_receipts`, `event_origins` | Appended in commit order | Commit thread |
| `navigation`, `explored_maps`, `chart_history` | Per actor, in world-wide maps | Owned by the actor's region |
| Combat `selected`, `hostility`, `characters`, `input_boundaries` | World-wide | Read-mostly; a change is world-wide |
| Script `vars`, `goals`, `timers`, `bindings` and hooks | One script state | Hooks run on the commit thread unless they declare regions |
| `lifecycle` (streaming), `floor_activation`, population boundaries | World-wide | Commit thread |
| `preparation_facts`, `preparation_validity`, `map_validation`, `map_scenes` | Derived caches | Per region, or replaced (below) |
| Actor scene cache | Behind one mutex | Per region |

## Critical review, first pass

This pass covered the per-action path and the machinery that proves nothing
changed. The rest of the core gets the same question during each
implementation phase: what is this for, does it earn its cost, and where should
it live?

- **Several separate proofs of "nothing changed".** Mutation ledgers and stamps,
  affected-observer footprints, witnessed preparation availability, the
  substance stamp, awareness reconciliation skips, and the owner-skip pass each
  prove locally that some input didn't change. Each has its own invariants,
  debug replay and TLA+ or mutation evidence. The read/write sets this design
  needs are a general form of the same proof. Once they exist, each bespoke
  mechanism should be removed, or rebuilt on top of them, wherever that keeps
  the measured gain. The bespoke mechanisms total about 1,650 lines in
  `mutation.rs`, `affected_observers.rs`, `preparation_validity.rs` and
  `preparation_facts.rs`, plus their tests and specifications. About 19
  witness types in 11 files record what such a proof read. The mutation frame
  in `mutation_frame.rs` is already a shared form of this, but only the
  region contribution index uses it.
- **World-wide copy-on-write collections.** `Shared<BTreeMap<…>>` and
  `Shared<BTreeSet<…>>` indexes copy the whole collection on the first write
  after each candidate capture. Partitioning by region fixes both a
  speculation conflict and a copying cost.
- **The candidate model already fits.** Every action runs on a captured copy of
  `Game` and is committed or discarded. Speculation extends that model; it
  doesn't replace it.
- **Pin closure after every action.** Pin closure runs after every committed
  action and cost 12% of the workload. Write sets could show which pins an
  action can have changed, so only those are rechecked.
- **Two meanings of "region an actor reads".** Streaming pins need the
  regions to *load* for exact sight. Conflict tracking needs the regions whose
  *changing* state was perceived. Keep them as two named concepts.
- **The largest files mix unrelated responsibilities.** Examples are
  `rules.rs` (about 5,000 lines), `floor_activation.rs`, `checkpoint.rs`, and
  the server's `engine.rs` (about 8,000 lines) and `save_scenario.rs` (about
  9,100 lines). Split them along the region/commit boundary as they are
  touched, not in a separate pass.

## Phases

Each phase leaves `main` working, keeps or replaces its tests, and is measured
before the next starts.

1. **Determinism foundations.** Keyed random draws and identity assignment.
   Region-partitioned actor and item indexes. This is the agreed save break.
   Measured to cost nothing in serial execution.
2. **Shrink the serial commit.** Track region-transition changes instead of
   recomputing pins. Serialize the journal off the commit thread. Publish to
   each client independently. These help even without parallel regions.
3. **Read and write sets.** Region-limited state views and recorded sets
   during ordinary serial execution, verified in debug builds and by
   first-red mutants. Replace the bespoke change proofs with them where the
   measured gain holds.
4. **Speculation runtime.** Region workers, validation, rework and fallback to
   serial execution. Results must be identical to serial execution for any
   number of threads. Concurrency tests and a TLA+ model of commit,
   validation and rework.
5. **Measure real scenarios.** Several active clusters, a second observer,
   and Rogue floors. A scenario has to show the gain before
   speculation is enabled by default.

## Open questions

- Which script hooks can declare their regions, and which must stay world-wide
  barriers?
- Should spectators, which don't keep regions alive today, be able to request
  an active area once regions run in parallel?
