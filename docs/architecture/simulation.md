# Simulation, actions and scheduling

`tor-simulation` owns authoritative in-memory rules. It performs no I/O,
rendering, wall-clock reads or implicit random sampling. This page explains action
atomicity, saved preparations, scheduling and review principles. For exact
request-to-publication order, timer/physics phases and failure boundaries, use the
[end-to-end simulation cycle](simulation-cycle.md). Use
[creature rules](../reference/creature-rules.md) for mechanics,
[protocol](../reference/protocol.md) for client envelopes and
[architecture](overview.md) for crate ownership.

## Actors and deterministic time

Every actor has an explicit stable identity and positive base action duration.
There is no global player or player-only inventory. Backend setup creates actors;
ordinary player commands cannot call setup methods. Authorized
[wizard operations](../development/wizard.md) use separate validated, journaled authority.

The ordinary scheduler selects the earliest readiness time and breaks actor ties
by ID. Ready explicit input boundaries take priority; the full selection rules
are in the [simulation cycle](simulation-cycle.md#4-select-work-respecting-session-stop-conditions).
The direct action API rejects an actor that is not due. Several actors can act at
the same tick. Integer time advances because of simulated actions and deadlines,
never frames, mailbox delays or save timers. Positive durations prevent zero-cost
action loops; time and identity exhaustion reject instead of wrapping.

For immediate actions, effects occur at execution and recovery follows:

| Action | Recovery | Preconditions |
| --- | --- | --- |
| Cardinal/vertical movement | Actor base duration | Valid geometry and body fit; no blocking actor |
| Diagonal movement | Integer `ceil(base × √2)` | Destination clear and at least one side clear |
| Pickup/drop | Half base duration, rounded up | Reachable ground item or owned carried stack; valid quantity |
| Open/close door | Actor base duration | Visible reachable door, changed state, no closing obstruction |
| Wait | Actor base duration | Actor due to act |

A lone actor with base 100 taking an item at tick 0 is ready at 50. If another
actor is ready at 0, that actor acts next at 0 instead. Movement and door geometry
are specified in [movement](../reference/movement.md). Timed abilities, equipment and
consumables use preparation and resolution, not the immediate-action timing row.
Observation reads, unresolved noun ambiguity and rejected actions consume no
simulation time. Rejected actions leave authoritative state unchanged; a future
in-world failed attempt needs an explicit rule if it is to charge time.

The table gives ordinary timings before the source-folded
[`action_duration` rate](../reference/creature-rules.md#derivation-and-sources).
It applies after distance and attribute scaling to immediate-action recovery and
to newly captured preparation, strike offsets and recovery, including equipment,
consumption and replacement work. Positive fractions round upward; overflow or
an exceeded prepared-work bound rejects atomically. An admitted request captures
the rate only when execution starts. A paid plan keeps its captured timings
through pause, cancellation, source changes and reopen; existing readiness or
recovery debt is never rescaled retroactively.

This rate does not scale elapsed actor-active time. Condition durations, cooldowns,
nutrition and Health/resource regeneration retain their ordinary clocks, as do
base-turn operands in effects. Faster actions may therefore fit within the same
elapsed interval without accelerating those clocks. Until-removed conditions
have no timer to advance and create no expiry deadline; they use the ordinary
condition book and removal/reconciliation boundary.

### Keyed rules draws

Rules randomness is keyed by owner, not drawn from one game-wide sequence. Each
actor, each region and the world has its own SplitMix64 stream whose first state
derives from the game seed and the owner alone. A draw belongs to the actor whose
check, roll or clock it is. An item placed without a carrier draws from the
region it lands in, and wandering population draws from the world. One actor's
rolls therefore do not depend on how many other actors rolled earlier, which is
what lets regions be simulated speculatively in parallel and still commit
identical results (see the [parallel-regions plan](../plans/parallel-regions.md)).

Saves record the seed and only the streams that have advanced; a stream back at
its first state is omitted, so equal games have equal saves. A save that lists an
owner twice or stores an unadvanced stream is rejected. Each owner's state is
stored as soon as it is drawn, so two draws for one owner in the same action
continue one stream rather than repeating a roll. `scripts/rules_draws.py` is an
independent oracle for process tests. Script runtime randomness is separate and
not yet keyed.

### Structured identities

Actor, item, door and hold identities are `(namespace << 32) | sequence`, and
sequence 0 is never issued. Namespace 0 belongs to scenario setup: authored
identities, setup placement (`spawn_actor`, `place_item`, `place_door`) and a
selected character's starting kit. Region `r` owns namespace `r`. Each kind
keeps one counter per namespace (`identity::IdentitySpace`), so creating an
entity in one region never moves another region's counter. An identity was
issued exactly when its sequence is below its namespace's counter; validation
asks that question instead of comparing with one game-wide next value.

The first 1024 sequences of a region's namespace belong to content generated
with the region: generated actors, items and doors take them in order. They
count as issued before the region is built, so unbuilt regions need no
reservations. Creation during play starts after them, in the region where the
new entity starts: a birth's region, a dying actor's region for its remains,
the source or destination for a split stack, the holder's region for a hold,
and the target cell's region for trap ammunition, wizard spawns and placement,
and script `ctx:place_item`.
An audit can therefore check a recorded population birth, named spawn or
retrieval item by its identity and placement alone: it must be in the
placement region's namespace and after the generated block.

Queued intentions take identities the same way, from the namespace of the
region their actor is in when the work is issued: admission, and a readied
reaction. Their generated block is never used. Identity order is therefore
admission order only within one region. Checkpoint validation compares a
preparation's origin and latest intention only when one region issued both,
and work left by unavailable actors resolves in identity order.

The scheduler still breaks readiness ties by actor identity. Setup actors
therefore come first, then each region's actors in creation order, lowest
region first. Creation in one region never reorders another region's actors.

Packages author identities only in the setup namespace, below 2^32, so one
ceiling per kind reserves them all. Regions numbered 2^32 or above have no
namespace and cannot create entities. Saves store each kind's counters for the
namespaces that have moved; rewind keeps the highest counter of each namespace
from the abandoned future. Script identities are strings such as `actor:12`, so
they keep all 64 bits.

## Actions and atomicity

Human, autonomous and travel requests admit bounded intentions to a simulation-owned
queue. Admission stores the requested action, not a frozen timed-preparation
plan. It is free of simulated effects and does not imply completion. The scheduler
executes due intentions against current state. Server candidates
must pass persistence admission before acceptance or effects become public;
see [publication boundaries](overview.md#authority-intentions-and-publication).

The low-level `Game::act` and backend journal `Command::Act` do not manufacture
intention ownership. Resource-paid abilities and finite-item work, including
Drink, reject atomically through these direct APIs. Callers admit an intention
and execute it instead. Public wire `Command::Act` is already translated to
backend `AdmitIntention`, so ordinary clients and AI keep the same owned execution
path; no alternate item-claim allocator exists.

Inside an uninterrupted action execution, the private `PreparedAction` checks
readiness, preconditions and timing overflow without mutation. It is consumed in
the same call; no callback, yield or external mutation can intervene, and no
caller can save it as a promise about future state.

Commit clones a private candidate, applies the policy hook and effects, synchronizes
actor lifecycle and advances scheduling. Those operations can fail. Only after
all succeed does it replace the authoritative game. The guarantee is atomic
publication/rollback, not an infallible effect tail. `ActionOutcome` is backend
fact, not a wire message: the server filters it for each observer.
See [actions.rs](../../crates/simulation/src/actions.rs).

Saved timed preparations are a different kind of state. `Plan` distinguishes
abilities from equip, unequip and drink work. An ability owns one immutable,
value-serialized shared `AbilityPlan`: up to 16 ordered strikes, each with up to
8 nonrecursive riders. Mutable `PreparationProgress` owns the cursor, a bounded
successful-primary mask and once-attempt receipts outside that immutable plan.
Execution captures selected sources, check operands, independent shared edge,
costs, scaled timing, reach, effects and token sites once. Cursor advancement,
suspension, revalidation and replay never rebuild these operands.

`sequence_execution.rs` schedules each due strike, breaking ties by actor ID and
then authored ordinal. Equal offsets use a bounded same-tick loop. Each scheduler
invocation currently enumerates the loaded actor table once, including idle actors;
this pre-existing scan is not an actor-density-independent index. Riders never
restart that actor scan. The first strike settles the resolution hold once; a saved prefix has no unpaid hold.
Recovery starts after the last strike. `abilities/execution.rs` resolves primary
then eligible riders through the same observer-generic check/effect kernel, using
fresh target snapshots and one remaining damage-edge budget. Each publication
uses the existing actor-local lifecycle boundary, without a Game clone per rider.
The primary reports its roller-relative success/failure branch, or no branch for
whole-payload immunity. Frozen rider triggers explicitly select one branch; they
are not inferred from the roller's identity or applied damage. A checkless primary
cannot have a failure trigger. Structural shared-check ownership and token claims
remain reserved even when their rider's branch is not selected.
A transient two-participant damage-activity guard spans the primary and riders:
each affected actor resets Health quiet at its first positive applied damage only.
The first-damage policy wins, self-damage deduplicates, and later strikes reset anew.
Per-strike `Resolved` events carry actual ordinals; only `SequenceEnded` is terminal
ability evidence. Item completion remains separate.

The optional `sequence_successful_hits` rider condition requires 2–16 successful
initiating primary checks involving the same captured target. The current primary
must qualify; misses, checkless effects, personal difficulty checks, defending saves
and rider checks cannot satisfy it. Protection reducing damage to zero still counts.
The first eligible ordinary rider attempt consumes its preparation-local receipt,
including failed checks and immune payloads. Lethal earlier payloads skip the attempt.
Appended natural-melee riders share their source occurrence across rows; row-local
riders remain distinct even when natural rider counts differ. Scheduler publication
updates only matching live preparation history, preserving suspension and never
recreating a tail discarded by lifecycle effects. Frozen check defenses and live
damage protection retain their existing boundaries.

Life and reach are checked at each strike. Before any strike has resolved, lost
validity retains the existing early-discard behavior. After a prefix, an unavailable
target skips that strike without RNG or mutation, retaining the timeline. Positive
HP loss suspends unfinished work, and waiting preserves it. An unrelated action
cannot replace a committed prefix. Resume preserves all prior strikes and reanchors
only the remaining active work. Suspended attack work does not stop an actor's
Health clock when the world continues advancing actor-active time; input/wall-clock
waiting alone advances neither clock.

One checked `Preparation::abandon_delay` charges the unfinished timeline and
recovery after a resolved prefix, including when suspended. In-place cancellation
is still available. Atomic cancellation with one step uses ordinary movement
admission, collision, effects and observations, and adds its normal cost to that
debt. Rejection leaves queue identity, plan, cursor, tokens, RNG and state unchanged.
The operation is shared by human and AI actors. Item preparation has no explicit
cancellation action. Recovery is not resumable work.

Next-check tokens are claimed at preparation, never queue admission. Each claim
binds only the first qualifying site in strike zero; if none exists it stays
unclaimed for a future preparation, never transfers to strike one. A skipped,
missed or cancelled bound site spends its token. Suspension and freeze preserve
the same binding. See [creature rules](../reference/creature-rules.md#abilities-and-effects)
for the source-fold and edge-allocation contracts.

Effect publication is actor-local. Each primary success/failure payload and each
rider payload has one application recipient: ordinary damage, healing and
conditions use Target; public-plan observation and its qualified Readied use
Source. Mixed-recipient payloads reject explicitly, even when the two actor IDs
alias. Separate riders can alternate recipients using fresh actor-local state,
and equal roles mutate the same actor once. This is not arbitrary joint-recipient
effect support. Selected-target reach, checks and whole-batch descriptor
protection remain separate from the actual recipient's condition immunity.

Ordinary personal-sensation disclosure uses bounded attempted-role evidence,
not merely the selected target ID. A required frozen check fact preserves
whether the target owns the roll or contributes a defense/opposed roll; a user's
personal difficulty does not involve an incidental selected subject. The outcome
retains that check role and only the actually selected payload's recipient,
including when immunity or a zero result removes effects. Early checked immunity
leaves the payload explicitly unselected. An unavailable target retains the
existing uniform Miss without inventing an attempted check or payload. Neither
these internal reasons nor frozen participation fields enter ordinary wire views.
Ordinary granted abilities retain source feedback, and genuinely visible participants remain visible.
Only actually published riders can add target participation to their own primary's
single public event. Private publication receipts bind the exact primary, strike
ordinal and actor/target/intention tuple. This changes no primary check, result,
effects or event ordering; untriggered and skipped riders contribute nothing.
An early-blocked primary creates no rider receipt. Executed immune attempts can
still carry a genuine target check or selected payload.

Current-batch observer receipts freeze disclosure at publication. Anonymous
contact references never gain identity retrospectively, including after death or
gaining See Invisible. Missing receipts disclose nothing; free observations do
not reconstruct them from current senses. Pre-mutation participant references
and unchanged visibility witnesses license bounded publication, while ordinary
condition, damage, interruption and death feedback remains available to its owner.

Item-supplied rays freeze a separate source-identity ceiling at their paid release.
The raw resolved event retains `public`, `initiator_only` or `concealed`; each
existing observer receipt also retains a required nullable exact ability ID.
Only an identified source or a committed `on_use` launch licenses its initiator;
other observers never inherit that private knowledge. Restore binds the receipt's
ID to the raw ability, source ceiling, observer and frozen source reference.
Later identification, reveal, transfer or reopen cannot rename old activity.
A restricted ray's hidden/contact interception gives its initiator no event.
Otherwise anonymous feedback carries only permitted participant references and
outcome, without ability/item identity, strike ordinal or private operands.
The authoritative Outcome and wizard-only diagnostics retain their original data.

Successful public event-producing mutations finalize participant receipts before
returning or writing detached records. Existing candidate transactions share this
boundary; nested effect, rider and birth helpers remain unpublished until their
owner finishes. Finalized actor outcomes identify eventless setup paths that need
no additional Game clone. Host-only deferred transitions retain their observer
extension until the enclosing host publication seals it.

Named current plan/outcome readers reject missing, duplicate, unknown and
positional fields. Pending-plan validation checks the frozen check fact against its source;
publication and restoration reject internally contradictory outcome evidence.
An immune outcome alone cannot authenticate discarded original operands.
Ordinary checkpoint restoration does not replay every gameplay resolution; it
checks required bounded facts and all available structural/semantic consistency.
Coherent user-edited alternative histories, such as changing an erased payload's
Source role to Target, remain outside the existing save-authenticity guarantee.
No duplicate plans, full history reconstruction or signatures are introduced.
Saved status is canonical: Applied means at least one retained effect changed;
an empty selected branch with a failed User roll is Miss; other unchanged selected
payloads are Unaffected. Trusted direct effect publication retains normalization
of non-Miss status hints before storing the actual applied result.

Bounded execution facts enter the same pure resolver through `ResolutionContext`.
Source application previews and lifecycle publication use the same effect
kernel, without cloning Game per effect. An immutable captured public aim does
not follow a moving target. A retained paid observation is shared across actor,
application and outcome snapshots; replacement leaves old snapshots intact.
Historical disclosed aim addresses must be known in loaded or detached region
metadata, with no loading or pinning and no dependence on current walls, light
or occupancy. Actor records and retained resolved-event copies share this check;
historical observation time cannot exceed its restored checkpoint boundary.
Recognition is assimilated only from the final committed observer views, after
region transition and before persistence admission. Opaque backend event IDs are
only a work prefilter, never disclosure authority. Cached queries remain pure,
and failed admission discards the candidate's knowledge with its other changes.

Finite supplies use one item-owned hold store. Preparations name exact item and
cost-ordinal references under their original issued intention, never duplicate
held quantities. Ordinary admission changes no item or cooldown. Successful new
preparation atomically reserves supplies, pays start resources, binds tokens and
starts the frozen actor-active cooldown. Resume reuses the original lineage and
never restarts the countdown, even after its natural expiry. Cancellation or grant
changes cannot erase a retained cooldown.

First resolution validates the entire claim set, spends exact physical units,
marks payment settled, then publishes the preparation cursor and ordinary effect
outcome. This includes Drink: identity is captured before a last-unit source is
deleted, and frozen effects do not reread that deleted item. Later strikes do not
require historical supply IDs to remain live. Retirement distinguishes explicit
spend from release by lineage and payment state. Forced source movement retires
the whole unpaid lineage, while ordinary transfer can move only free units.

AI candidate construction sees the same known physical supplies as its observer
view. Execution-only allocation preflight can select a normal Wait on finite-item
contention without exposing holds through previews. Recorded-action validation
repeats that deterministic choice; fallback has ordinary timing and no separate
scheduler, private availability hint or failed-command resource charge.

Control loss/restart preserve valid work while requiring fresh human input;
backend suspension commands are not wire commands. Restored travel steps instead
settle terminally before control acquisition: a saved step must not restart a
session-local journey. Exact retry and lifecycle proof semantics are in the
[protocol](../reference/protocol.md) and [persistence](persistence.md) references.

## One-cell ability translation

The simulation uses a closed `AbilityInvocation`: actor selection or a voluntary
self-step direction. Definitions declare the accepted kind. Both use the same
admission, frozen `AbilityPlan`, primary/rider resolver and actor publication
pipeline; no ability ID chooses a scheduler or nests another action.

A self-step freezes its source/destination frames and ordinary movement duration.
The ability's captured preparation and recovery scaling stay fixed, and ordinary
step time is added to recovery once. Resolution rechecks ordinary walking,
support, stair and full-body clearance against that exact context. A newly blocked
destination prevents translation but keeps the accompanying condition and paid
timing. Queued movement cannot be reinterpreted after relocation. Captured
destinations and their live body footprints remain streaming references while
the preparation is paused or its source region is frozen.

A push freezes the `AwayFromSource` operation. Its primary captures one canonical
[contact witness](geometry.md#canonical-melee-contact), shared by associated
riders. Eligibility and physical full-body clearance remain live. Blocked,
ineligible, ambiguous or stale displacement neither adds damage nor draws extra
dice. A missed or wholly immune primary does not run its success riders; zero
actual primary damage can still be followed by a push. Later primaries capture
their own witness rather than reuse an earlier contact.

One bounded spatial fact feeds the shared effect mutation kernel. Successful
forced movement immediately discards remaining work with its original identity,
preserving paid-prefix debt and releasing claims before another rider or actor
can use them. Actor-store publication updates occupancy, visited regions and
active clocks. Existing motion is retained; subsequent gravity and impacts use
ordinary physics. Natural attack and consumable authoring cannot import spatial
effects without the corresponding invocation/contact authority.

Autonomous retreat may select a nonhostile self-step technique using authored
priority and ordinary affordability, only after the existing policy chooses a
disclosed legal retreat direction. It retains an exact paused selection's paid
plan, never replaces a committed prefix, and otherwise falls back to ordinary
movement. This is provisional behavior, not a measured balance result.

Internal displacement reasons and placements are execution facts, not ordinary
disclosure. Ordinary Unaffected narration is uniformly neutral, including when
riders are absent, blocked or concealed. Visible movement follows ordinary
observations. Private primary diagnostics use the frozen plan recipient, including
self aliases. Typed client/save adapters and the named Warrior starter techniques
use this same boundary. Directly lethal push/fall episodes retain bounded
[fatal-effect ownership](../reference/creature-rules.md#earned-xp-and-future-hit-dice)
through ordinary physics and recovery. Complete playable HD-band escape and
balance acceptance remain in the
[progression plan](../plans/progression.md#phase-6-warrior-and-mage-slice).

## Running until input is needed

A dedicated simulation thread owns the service on its own current-thread Tokio
runtime. Network tasks cannot be starved by a long run, and no session mutex
spreads mutation across tasks. Connects, requests, disconnects and shutdown use one
mailbox. `SimulationHandle::with` runs test/tool closures between actions.

The loop handles a bounded FIFO mailbox pass, executes at most one due action,
and repeats. Each pass is capped at mailbox capacity (256 server messages), so
replacement arrivals cannot extend it indefinitely. Overdue saves pause simulation steps. The session replies to fresh writes
with the pre-admission rejection defined in [persistence](persistence.md).
A waking request is handled
before the next pass. A closed empty mailbox ends the run before another action,
even if its last message filled the pass. A request waits behind at most one
action, not a whole autonomous run; no action is split by an interruption.

Current step ordering is important:

1. Apply pending preparation pauses and travel cancellations.
2. Respect attached-client output headroom and arena execution policy.
3. Execute a due queued intention, if one exists, with origin-specific authority.
4. Otherwise find the next actor. Advance its journey if one is running.
5. Otherwise run an eligible AI turn, which admits and executes its decision as
   one record, or announce waiting.

Human queued work requires its controller while alive. AI work requires autonomy
and a driver. Adventures require a living controlled actor; bounded arenas can
run unattended and continue after the selected actor dies. Arena pause/step/stop
policy still applies. A travel intention must match its accepted journey and pass
current travel readiness. Thus “next actor is human” alone is not the stopping
rule: that actor may already have a due intention or journey.

Autonomy is enabled by an action or `continue`, and suspended at release,
disconnect or wizard boundaries as specified by session control. Waiting is
announced once per input stop. A long adventure run has no arbitrary total action
cap, but mailbox fairness remains; arena runs have explicit policy bounds.
See [session execution](../../crates/server/src/session.rs) and
[arena operation](../development/arena.md).

## Travel, requests and backpressure

A journey takes ordinary steps whenever its actor is due and waits for other
actors between them. Before every step, session checks control, HP loss and newly
seen actors; changes while waiting can end the journey. Arrival, a blocked move,
displacement or damage can stop it after execution. Only the server ends travel;
client playback skip does not cancel it. See [travel](../reference/movement.md).

A verified closed door can also stop an accepted journey before its next step
is admitted. The server commits the perceived obstruction as the terminal
result for that journey, without creating a move, spending a turn, or advancing
the route. The live Travel message and the character's History use that
committed reason. A different authorized controller of the same character can
read it in History; spectators and other characters cannot. Save recovery
retains the reason, not the active journey.

Action or travel requests during an active journey reject with `actor_busy`.
Queries and other eligible metadata commands run at the next boundary. Wizard
changes stop journeys with `world_changed`; release/disconnect stop them with
`control_lost`. `save` is a durability barrier and does not stop travel.
Snapshot, history, branch-history and palette queries run on the simulation
thread; off-thread reads remain a measurement-driven future option.

Play pauses when an attached client's bounded output lacks required headroom,
but the mailbox continues to be serviced. Sustained stalls disconnect that stream,
which must reconnect and resynchronize rather than miss updates. A slow spectator
can delay but cannot indefinitely stop a journey. Queue slots, encoded-byte
budgets, in-flight leases, aggregate admission, socket resets and deadlines are
specified in [protocol](../reference/protocol.md#output-ownership-and-backpressure);
they measure payload retention, not total
resident memory, and do not promise fair allocation of the shared pool.

Save completion and behind-schedule warnings are checked every 50 ms between
actions or by a timer while blocked. That timer never advances the game. If idle,
the thread waits for messages, output capacity or save work.

Clients coalesce visual demand through `Observe`; pacing delays picture
presentation, not authoritative execution or ordered outcome/status handling.
The first picture update after a pause appears immediately; other message kinds
apply on arrival. The connection holds a cancel-safe pending update until due,
so reading slowly backpressures the server. Skip displays received progress
without waiting until the next request. Defaults and player controls belong in
[text](../play/text.md) and [ASCII](../play/ascii.md) guides; suitable playback
delays remain a playtesting decision.

## Perception, ownership and fixtures

Gameplay observations use illuminated eye-based three-dimensional sight with a
16-cell range, merging separate local awareness and abstract-link landing
projections. This is not horizontal shadowcasting with sight through stair links.
The [perception reference](perception.md) owns ray geometry and disclosure details.
Clients get relative positions and opaque keys, never region coordinates or links.
Rotated crossings preserve observer axes. Seeing an item does not imply reach;
hidden, unknown, carried and out-of-reach pickup targets share the unavailable
boundary. Inventory is ownership, so one item cannot belong to two inventories.

`Game::two_room_in_stone(seed)` remains a diagnostic fixture: two 5×3×2 interiors
inside stone shells, a 1×1 hall with two empty height layers, an initially open
wooden door, and center hints at local (2,1,0). Region 1's extra east column stores
the hall with stone north/south; each region includes a one-cell shell. The actor
starts at region 1 (1,1,0), with a seeded copper/silver/iron token, and a tablet at
region 2 (2,1,0), seven eastward steps away. Token selection does not exercise
procedural-generation or combat RNG. Simpler `two_room` and
`two_room_with_place_hints` constructors are also fixtures. Ordinary games start
from [scenario packages](../reference/scenario-packages.md).

World validation covers unique regions, bounded endpoints, legal boundary exits
and unique source-cell/direction connections. Portal loops need no global spatial
embedding. Visited-region knowledge changes on entry, not on observation queries;
looking through a portal does not mark entry. This is distinct from seeing a
place hint and learning its name.

## Rules design and review

These principles apply at the creature/rules boundary, not as blanket prohibitions
on every tuple or wildcard match anywhere in the repository.

1. **Content is data; code implements general mechanisms.** Abilities, talents,
   conditions, slots and tuning belong in validated rules. Adding content using
   existing mechanisms should not change Rust. New mechanics must be reusable.
2. **One implementation per concept.** Damage, protection, attacks and effects
   have one production path. Delete replaced models and tests with the migration;
   do not retain compatibility views or test-only alternate resolvers.
3. **One ordered derivation fold.** Species, type, subtype, class, template,
   talent, equipment and condition sources feed the same cached result. Inspection
   explains recorded sources, not an independent re-derivation. Compile permanent
   build records once into shared unmodified inputs and exact sampled Health
   provenance/sum. Keep own-species natural operands independently of the
   equipment-selected attack, and refold both from current attributes and skills.
   Refold dynamic sources without replaying HD/choice history;
   ordinary observations share compiled source counts instead of copying HD
   rows, while explicitly requested detailed inspection retains the exact ledger;
   permanent statistical edits replace the compilation. Never persist either
   cache as authority; see [derivation](../reference/creature-rules.md#derivation-and-sources).
4. **Validation produces owned typed evidence.** Carry validated rules, builds and
   plans across boundaries. Validate frozen shape and source-owned interaction
   without recalculating its operands; recheck only explicit live conditions. Avoid
   cross-module `expect("validated …")` assumptions and repeated expensive queries;
   AI uses one perception snapshot per decision and shares route work.
5. **Pure resolution, explicit application.** A plan, snapshots and explicit RNG
   produce an outcome through one observer-generic resolver. The creature lifecycle
   boundary applies injury, pools, conditions, death and events. Preview and commit
   share the effect-state kernel; diagnostics must not change outcomes or RNG.
6. **Types encode meaningful alternatives.** Use tagged variants for action and
   run states, named records for domain facts and typed attribute/resource maps.
   `ModifierOp` is a sum type: Add/Set carry a stat, while immunity/reduction carry
   a selector, preventing nonsensical Health-plus-immunity pairs. Rules variants
   are matched exhaustively. See [rules.rs](../../crates/simulation/src/rules.rs).
7. **Reachable failure has a specific meaning.** Rule, build, scheduling and
   persistence errors are typed. Capacity exhaustion follows declared rejection,
   refresh or eviction policy, never a panic. Condition expiry cannot leave invalid
   stale derived state; the validated condition-free baseline bounds reconciliation.
8. **Content IDs are stable and declared once.** String IDs identify catalogs;
   display names are separate. Rust enums represent mechanisms, not a mirrored
   enum of each talent in the protocol and clients. Reordering declarations cannot
   change a saved choice.
9. **Persist shared definitions once, actor choices and mutable state separately.**
   Pin resolved content and dependency hashes at game level. Actor records hold IDs,
   owned advancement, injury, pools, holds, conditions and identity. Strict restore
   validates through runtime constructors and rebuilds derived caches. The
   current-format-only policy does not permit a hidden historical reader.
10. **Tests follow production architecture.** Test pure kernels with tables and
    properties; exercise prepare/interrupt/resume/death/restart/rewind lifecycles;
    use actual-process acceptance for user-visible behavior. Fixtures use shared
    builders and rules data. No obsolete production field survives solely to keep
    an old test compiling.
11. **Documentation describes current contracts.** Replace superseded behavior;
    put status in [project status](../status.md), future choices in plans and
    measurements in the [performance guide](../development/performance.md).

Before reviewing a new feature, ask whether it adds data or a mechanism, whether
another path now duplicates it, whether each number has source provenance,
whether typed validation survives to its consumer, whether publication is atomic,
and whether save/disclosure boundaries and every affected test layer stay intact.

## Verification and measured limits

Action tests exercise immediate effect/recovery for both actor orders, diagonal
movement, pickup, doors and overflow with unchanged state on failure. Queue and
server tests cover human/AI/travel admission, original-identity retry, preparation
suspension and recovery, arena bounds, output pressure and mailbox fairness.
Actual processes exercise control transfer, clients, save/restart and slow
spectators. The pressure test exceeds the combined host-buffer, queue and in-flight
budget, separates server socket release from draining unread bytes, and retains
an EOF delivery test so compact deltas cannot weaken its purpose.

[Simulation integration tests](../../crates/simulation/tests/it),
[run process tests](../../scripts/test_run_until_blocked_process.py) and
[the verification policy](../development/testing.md) define the maintained checks.
`server_handled.lock_ms` measures mailbox waiting, not a session mutex hold.
An acknowledgement benchmark is not completed queued-action latency; neither is
native presentation. Historical direct-action measurements do not close long-run,
dense-physics or persistence tails. See [performance](../development/performance.md).


### Empty-depletion timer authority

Authored nutrition triggers use the existing actor-active deadline index. Pure
creature settlement, queries and previews remain arithmetic; only authoritative
settlement at an eligible depletion boundary draws from the persisted rules RNG.
Periodic Health/resource gains pay their explicit shared nutrition rates inside
the same candidate. Exact fractional costs remain actor-owned. Existing next-point
recovery deadlines bound cost-driven band/death changes; bulk arithmetic locates
crossings without looping through every regenerated point. Faint checks remain
time-drain events, including when regeneration shares their tick.
Due indexed timers settle expiry, nutrition and death before same-tick moving
physics and preparation completion. The later timer pass handles physical
consequences, not another draw for the already-settled boundary. A condition pause
retains the original paid plan and holds; no automatic resumption occurs on expiry.
The ordinary candidate transaction covers all time, draws, lifecycle changes and
events. See the [policy bounds and Rogue mapping](../reference/creature-rules.md#authored-empty-depletion-conditions).

## Typed mutation evidence and dependent work

Actor/item stores publish private process-local mutation stamps and bounded
chronological change facts at edit completion, insertion and removal. A captured
cursor certifies ancestry within a branch; unknown, pruned or unrelated ancestry
falls back to canonical work. Ancestry is pruned after 256 shared publications
(about one per committed command), so every consumer goes cold together only
that rarely. These identities do not enter checkpoints, protocol,
semantic equality, ordering or RNG. Candidate clones keep independent publications;
ABA edits never recover a prior stamp. Global dependencies use non-owning identity
witnesses rather than retaining authoritative payloads.

Four consumers share those publications:

- An exhaustive effect classification skips only provably empty supplemental
  preparation-residency scans. A matching actor stamp proves ownership of the
  frozen plan classification.
- Ordered preparation resolution reuses a "still available" answer under a
  complete witness (see [witnessed preparation availability](#witnessed-preparation-availability)).
- Region contribution rows own counted edges and reverse dependencies. Changed
  owners and their affected dependents refresh before the existing ordered
  fixed-point computation; unknown/global changes rebuild. No row reads the
  clock, so time alone keeps every row, and test builds compare each reused
  index with a cold rebuild. Active versus loaded
  edges, policy-dependent points/links, and transition behavior remain unchanged.
- A command's region-residency plan reuses the previous settled sets when a
  frame since that settle changes neither the world nor a hold endpoint, and
  the same proposed sets, preparation answers, floor-activation identity,
  index bucket reads, reference points and supplemental closure come back
  (see [streaming performance](streaming.md#performance)).

Actor deltas retain touched keys only, not body snapshots. Ordinary observation
classification retains its exact visibility-epoch path; it does not use generic
mutation-frame proofs. Neither subsystem changes synchronous event-time knowledge,
disclosure, validation or actor scheduling.

Diagnostic counters distinguish logical actor/validation coverage from actual
row rebuilds and bucket queries. A lower work counter alone does not establish
a throughput improvement. An earlier broader proof experiment reduced work
counts without improving matched throughput and was simplified rather than
retained solely for those counts.

Map acquisition consumes canonical appearance facts (cells, exits and ground
items), sharing item disclosure, raw terrain projection and hallucinated samples
with the full observation. It reuses a rich view when one already exists but does
not construct inventory, actor presentation or chart payloads solely to learn a
map. Learning remains synchronous in the final candidate, before recognition;
failed publication discards it. Skipped payload construction retains the former
validation failures, including an exact fallback for an oversized event-proof
candidate. Later cold rich views describe the same committed boundary.

The previous side of an observer transition needs geometry, not another event
proof. A sealed boundary supplies its canonical shared scene directly; an open
batch retains the full event-fact fallback. Current-side historical authority is
still captured and recorded synchronously. Neither projection split changes
revision numbering, event disclosure, or query purity.

### Write sets

`Game::write_set_since` derives what a candidate changed since its base game. It
compares the two part by part, skipping parts that still share storage and
comparing the rest by value. It does not use the mutation ledgers, so it is an
independent check of them. A changed actor or item writes the regions it was in
before and is in after. Per-actor table entries, actor and region draw streams,
and a region's identity namespace are writes to that region. Every other part
of `Game` is a named world-wide `WorldState` group. Derived caches and host
outputs are never writes. `Game` is destructured without a rest pattern, so a
new field must be classified before it compiles. The
[parallel-regions plan](../plans/parallel-regions.md#phase-3-write-sets-december-14-2026)
uses write sets to decide which actions conflict.

### Read sets

`read_set::Recording` records the regions a transition reads on the current
thread. The actor and item stores report each read: an actor or ground item
reads its region, a carried item its carrier's region, and a location lookup
that location's region. Looking up a missing identity reads the region whose
namespace would create it. Iterating every actor or item, or a world-wide
index, is a scan, counted by call site. A pass that must visit every loaded
actor or item, as a clock advance does, reads each loaded region instead
(`read_set::loaded`): loading or unloading a region changes geometry, so the
set can't change unseen. A recording is divided into units at the
transaction's own boundaries (`read_set::unit`): the host transaction's
opening and closing, the action, each clock advance and each preparation
visit. Each unit keeps its reads, its time and a snapshot of where it began,
so its writes can be told apart. Recording exists only in tests and
with the simulation crate's `read-sets` feature; otherwise the hooks compile
to nothing. Reads of state outside the two stores, such as geometry, content
and scripts, aren't recorded: that state is world-wide, and a write to it
conflicts with every transition. The
[parallel-regions plan](../plans/parallel-regions.md#phase-3-read-sets-december-14-2026)
records what the sets show about the current simulation.

### Derived caches

Caches and witnesses that travel with `Game`, its region lifecycle or the World
are declared as `tor_world::Derived<T>` fields. Every two values compare equal,
`Debug` prints only the type, and the owner skips the field when saving, so a
cache can never distinguish two otherwise equal states. Each cache type keeps its
own clone behaviour: shared (`Arc`), copy-on-write (`Shared`) or copied. A cache
filled through a shared reference and private to each clone uses
`tor_world::CacheCell<T>`. A panic during an update resets that cell to its
default on the next access instead of trusting a half-written value. A missing or
reset cache only costs recomputation.

### Boundary intention and event-reference derivation

The server derives implicit suspension and terminal intention facts together from
one ordered candidate table per committed boundary. Suspension and ending owners
remain distinct within a candidate so their original insertion/overwrite rules
also hold during archive validation. Loaded membership is queried directly;
there is no second all-actor membership set or persistent lifecycle cache.
Live publication and recovery use the same derivation. Test builds retain the
independent original rules as differential oracles, including detached queued
cancellation, interruption, explicit completion and branch restoration.

Event authority queries the ordinary projected-row predicate directly against
one classified scene rather than constructing an intermediate reference-row
vector. The predicate still requires a live subject, reference disclosure, a
body cell in the scene, and exclusion of the observer's own anchor. Rich and
reference-only views share that predicate. This does not change event-time
knowledge, row ordering, save identities or protocol semantics. Diagnostic
counts distinguish remaining reference vectors/rows from full observations;
server profiles attribute intention derivation separately, including actor,
candidate and terminal-event visits. Fewer visits are not by themselves evidence
of higher end-to-end throughput.


Preparation validation owns one lazy creature projection for its immutable
owner read segment. Funding and owner eligibility share that projection.
Progress, item shape, funding and eligibility keep their original short-circuit
order, and self-target reach continues using its canonical independent query.

### Witnessed preparation availability

Ordered resolution validates every owner's work at every boundary so that it
interrupts at the first unavailable boundary, in actor order. In a busy melee
most of those checks see unchanged inputs. `preparation_validity.rs` records
that an owner's work was available, together with a witness of everything the
check reads, and reuses that answer only while the whole witness still matches.
Unavailable answers are not recorded: they interrupt the work and republish the
owner, so their witness could never match again.

Only ordinary melee ability work without held item payment outside plane play
is eligible, and only when the checked work is the owner's own record (not a
due-settlement snapshot). The scope match is exhaustive, so a new plan or reach
kind must choose explicitly. Everything else runs the canonical check. The
witness is:

| Input the check reads | Witness component |
|---|---|
| Owner and target records: frozen plan, progress, holds, equipment, body, location, combat and creature state | Actor mutation stamps, or substance stamps across awareness-only edits |
| Time projection of either creature, frozen-region reach gates | Actor clocks within each creature's stable interval, and frozen bits |
| Selected weapon's location and presence | Item mutation stamp |
| Owner's eye scene (World perception, emitters, owner disclosure) | Owner `SceneWitness` |
| Target body, location and disclosure | Target actor scene witness and selected actor |
| Contact frames, body cells, walkability, plane membership | World allocation identity |
| Contact endpoints and diagonal occupancy by other living bodies | Actor visibility epoch |
| Sensed-hostile time projection, when either party has contextual recovery | Perception revision and faction hostility |
| Rules content (equipment slots, ability definitions) | Content allocation identity |

The scene, contact and recovery components are the same witnesses those
existing caches already rely on. Stamps and revisions are never reused, and
identities are held without owning the payload, so a removed or replaced input
cannot pass for a retained one. The table is bounded, copied with each clone,
restored with each rewind, ignored by equality and never saved. Debug builds
recompute every reused answer and assert that it is still available, so every
debug test run is also a differential test. A bounded
[TLA+ model](../../specs/tla/preparation-validity/README.md) checks the reuse
protocol across clones, commits, rewinds, detaching, freezing and World
reallocation; it assumes the read set itself is complete.

Two relaxations keep a witness matching when neither party has contextual
health recovery. Listeners republish their awareness on most commands, and the
check never reads awareness. `ActorStore::awareness_mut` edits only an actor's
awareness and leaves its *substance stamp*, the stamp of the last publication
that may have changed anything else, in place. Every other edit or insert
clears it, so the ledger stamp stands in. A party matches when either stamp is
unchanged. The check reads clocks only through the time projection of each
creature: liveness, build epoch, derived abilities and a held cost's funding.
Those change only at the creature's next scheduled change or when an
engagement expires. When an entry is recorded, it stores the span from the
record's settlement until the earlier of the two, provided its own clock lies
inside: a change can pass unsettled. A clock inside the span matches; a
creature that needs no active time matches at any clock, and one that does but
schedules no change only at the recorded clock. Contextual recovery reads sensed hostility at the
projection's endpoint, so it matches only exact stamps and clocks. A relaxed
match renews its entry with the current stamps and the stored spans.
`Game::creature_projection_span` takes the span beside `Game::creature`, the
projection it describes, and settlement splits time at the same engagement
deadline, so a new time input meets both. A test replaces either party's
awareness, empty or populated, and requires every canonical answer to stay the
same; it fails if the check starts reading awareness.

Passes run at every boundary, and most owners are waiting on work that nothing
has touched since the previous pass. At the end of a pass the game records the
tick, the World allocation, a mutation-cursor change base and the owners whose
visits changed nothing, each with the tick its proof lasts until: when its work
comes due or either party's creature projection may change. An owner noted
before a later visit in the same pass changed something keeps its note when that
pass's changes leave its proof intact; otherwise the next pass visits it. The
next pass in the same World, at that tick or later, skips a noted owner before
its bound when neither party changed, no change lies in a region the owner's
footprint sees or senses by local awareness (hearing, which the check never
reads, is left out), neither party has contextual health recovery, the owner is
not displaced and the target is not frozen. The record holds cursors only, never
the actor table, and is dropped at the next pass start, so it never makes a
later write copy actors. Debug builds
replay every skipped visit on a copy and assert that it changes nothing. In the
`active-mobs` benchmark this skips 69% of owner visits and cuts the preparation
pass's instructions by 16%.

The owners a pass considers form one ordered merge of the record's noted,
frozen and carried owners with the changed owners that have work. The skip
proofs run in that order, so each steps forward through the changed owners and
the footprint index instead of searching them, and checks each distinct target
once. A skipped owner keeps the note it was skipped by, and a pass that
restarts after a change starts after that owner. Debug builds compare each list
with the owner-by-owner rule.

Awareness stages compact, identity-ordered subjects rather than body-cell rows.
It retains a copied previous contact per subject, then performs live hostility,
location, stealth, capacity and contest checks in their original order. This
still allocates a compact subject vector; it does not skip awareness decisions.
No read context crosses preparation settlement, awareness publication, later
search/relocation or server observation boundaries.

Preparation timing separately attributes residency, due settlement, live
validation and due completion. The outer preparation span includes strike
execution and is not a proxy for availability-check cost. Clock-free simulation
notifications remain disabled unless a host installs a diagnostic observer;
counts distinguish due, not-due and paused validation evaluations.

Growth retry decides through a borrowed creature before requesting mutable
copy-on-write ownership. The canonical fallible predicate keeps pending-context
short-circuiting and growth validation order; a successful no-op does not detach
a shared creature payload. Positive retries still use the existing transactional
mutation path. Diagnostics count actual strong-shared no-op decisions separately
from actor-table copies and do not influence rules.

### Observer projection validation

When an action's commit changes perception, the server validates every
observer's rich-projection inputs on both the committed game and the
candidate, so a fast path rejects exactly the states the full projection would
reject. Those checks now read only what can actually fail: the observer and its
region, each carried item's equipment slot, and hallucination time arithmetic.

An actor's anatomy is no longer one of them. `Anatomy` pairs the authored
`AnatomySpec` with each socket's position in the game's rules, and only
`Anatomy::resolve` builds one, from a specification that is valid against those
rules. Configuration, species derivation, body replacement and actor restore
all resolve, so an actor cannot hold an undefined slot, and socket lookups index
the rules directly instead of searching by name. A position is used only after
confirming that the rules define the same slot there; under other rules (only
tests replace a game's rules) the slot is looked up by name. Saves keep the
specification and resolve it again on restore.

Rules index their definitions by identity in unkeyed, deterministic hash maps
(`IdMap`). The tables are only probed, never iterated into output, so lookup
order cannot affect game state.
