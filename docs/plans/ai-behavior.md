# Creature AI: senses, teamwork, judgment and life

**Status: approved for implementation, December 21, 2026.** The maintainer
approved implementing every area and decided that **the new behaviors are the
defaults**, Rogue included; content can switch a behavior off. Each step lands as
its own pull request with tests and measurements. The
[AI reference](../reference/ai.md) owns current behavior.

This plan covers six areas, in the order the maintainer asked for them:

1. [Sound and alarms](#1-sound-and-alarms)
2. [Group tactics](#2-group-tactics)
3. [Judgment inside the existing stages](#3-judgment-inside-the-existing-stages)
4. [Life in the dungeon](#4-life-in-the-dungeon)
5. [Authoring and scripting controls](#5-authoring-and-scripting-controls)
6. [Measuring behavior and keeping it fast](#6-measuring-behavior-and-keeping-it-fast)

A suggested [delivery order](#delivery-order-and-gates) follows the six areas,
then the [decisions taken](#decisions-taken) when implementation was approved.

## Principles every area keeps

- **Knowledge limits.** A creature acts on what it perceives, remembers or is
  told. Sound and shouts convey locations, never identities or attack handles.
  Nothing reads a hidden position, inventory, defense or future occupancy.
- **One priority pipeline.** The coordinator in
  [ai.rs](../../crates/simulation/src/ai.rs) stays a first-applicable stage
  list. New judgment lives inside a stage as a bounded, deterministic score. It
  is not a global utility contest or a behavior tree.
- **Proposals, not effects.** A stage proposes an ordinary action. Execution,
  costs, random draws and saved state commit through the existing candidate.
- **Determinism.** Every new draw comes from the deciding actor's own stream.
  Ties break by stable identity. Replays and checkpoints reproduce every choice.
- **On by default.** New behavior applies to every creature unless content
  switches it off through species defaults, AI profiles or scripts. Rogue's
  existing package choices (for example, monsters that never flee) remain
  authored settings. When a step changes Rogue monsters, its pull request reruns
  the Rogue roster study and reports the bands.
- **Measured cost.** Each step reports `active-mobs` timings and work counts
  against its base, as the recent optimizations did.

## 1. Sound and alarms

### Today

- Only a hostile attack makes a sound. It is heard at the attacker's cell and,
  if the strike reaches, the impact cell.
- Hearing is the set of physical cells in an eye scene of radius 6 around the
  listener (`HEARING_RANGE` in
  [observation.rs](../../crates/simulation/src/observation.rs)). That scene uses
  the same occlusion as sight, so a fight around a corner or behind a closed door
  is silent.
- A heard sound installs a location alert only for **mean** creatures with
  positive memory (`install_location_alert` in
  [awareness.rs](../../crates/simulation/src/awareness.rs)). Passive and greedy
  creatures ignore it.
- A sleeping creature that hears an attack rolls a natural wake check, and an
  actual attack recipient wakes unconditionally.
- A floor-wide pulse (aggravation) gives every eligible listener the source's
  location.
- An alert is a location with an expiry. The investigation stage routes there,
  and arrival completes it.

### Proposal

**Sound events.** Introduce a sound event: a source cell, a loudness in cells
and a kind. Initial kinds and default loudness:

| Kind | Default loudness | Notes |
| --- | ---: | --- |
| Attack | 6 | Today's value, now propagated |
| Footsteps | 2–4 | By body size and locomotion; reduced by Stealth rank; flying and stationary actors are silent |
| Door opened or closed | 5 | Any actor, including scripts' `set_door` |
| Item shattered, potion broken | 6 | Uses existing item outcome events |
| Shout | 10 | See alarms below |
| Ability | authored | An optional `sound` field on abilities; rays and spells can be loud |

**Propagation.** Replace the eye-scene test with a bounded flood from the source
over physical adjacency, carrying loudness down by one per step:

- Walls and missing geometry block. An open door passes freely; a closed door
  costs three extra steps.
- Portals and rotated links carry sound through their frames, as movement does.
  Abstract stairs do not, matching nonvisual perception today.
- The flood stops when loudness runs out, so its size is bounded by the loudest
  kind (at most a few hundred cells).

A listener hears a sound when its reference cell is reached with loudness left
at least its hearing threshold. Higher effective Awareness lowers the threshold
by one step per Awareness band, capped so it never exceeds the source's
loudness.

**What a listener learns.** The source cell, as today. A listener that hears
around a corner still has to route there through its own remembered navigation.
An unknown route leaves the alert unreachable, exactly as an unreachable alert
behaves now. (Decision A below offers a vaguer alternative.)

**Who reacts.**

- Mean creatures install an alert, as today.
- Sleeping creatures roll the existing natural wake check for any heard sound
  above a wake loudness (default 5), so footsteps don't wake a lair but a door or
  fight can.
- A new `investigate` permission (area 5) lets passive creatures install an
  alert too. They walk over to look but do not acquire a target unless their
  disposition already allows it.

**Alarms.** A new optional action, Shout, with an authored duration. A creature
with the `alarm` permission may shout once when it first acquires an engagement,
before attacking, and again only after a cooldown. Allies who hear it (see the
faction change in area 2) install an alert at the shouter's location and wake
from natural sleep. A shout conveys a location, not the foe's identity. It lets
one guard wake a barracks, not give every guard a target.

**Player experience.** Characters hear the same events through the same
propagation. Text and ASCII report them as coarse messages: "You hear a door
open to the north", "You hear fighting nearby", "A shout echoes from the east".
Direction is the coarse bearing of the first propagated step, not a coordinate.
Stealth gains real value: quiet movement and closed doors keep sleepers asleep.

### Fairness and determinism

The flood reads geometry, door state and listener positions only. Footstep
Stealth uses a fixed reduction by rank, not a contested roll, so it draws
nothing. Wake checks keep their existing actor-owned draws. A listener never
learns who made a sound.

### Compatibility

Ruleset bump. A shout cooldown and an optional ability `sound` field need save
and scenario format bumps. Player sound messages likely need a protocol bump
unless they fit the existing message channel.

### Performance

Footsteps are the cost risk: most actions are moves, so every move would start a
flood and a listener search.

- Cache a per-region **sound graph** keyed by the geometry version, with door
  state applied at query time, the way sight caches work.
- Find listeners through the existing per-region occupancy rather than a scan.
- Skip footsteps when no awake or sleeping listener could be within the source's
  loudness (a cheap bound by region and distance).
- The parallel-regions footprint grows to the regions a flood reaches. The
  existing attack-listener footprint already does this for body regions.

Acceptance: AI command p50 within +5% on `active-mobs`, or an accepted trade-off.

### Tests

- Propagation: around a corner, through an open door, attenuated by a closed one,
  through a rotated portal, blocked by stairs.
- Stealth reduces footstep range; flying and stationary actors are silent.
- A passive creature without `investigate` ignores a sound; with it, it
  investigates without attacking.
- Shout: allies wake and investigate the shouter's location; nonallies do not;
  the cooldown holds; no identity reaches the listener.
- Save, replay and checkpoint reproduce alerts and wake draws.
- A process test: a fight in the next room draws a mean creature that cannot see
  it.

### Rogue

Rogue has no propagated sound. Keep Rogue on today's hearing unless the
maintainer opts in (Decision B).

### Decisions

- **A.** Alert location: the exact source cell (simple, proposed), or the cell
  where the sound entered the listener's known space (vaguer, more realistic).
- **B.** Whether Rogue adopts door and fight sounds, footsteps, or neither.

## 2. Group tactics

### Today

- Each creature decides alone; nothing is shared between allies.
- Pursuit routes to the target's last seen cell. If an occupant blocks the first
  step, a bounded remembered detour runs, otherwise the creature waits
  (`choose_ai_engagement` in
  [ai_encounter.rs](../../crates/simulation/src/ai_encounter.rs)). In a corridor
  the rear creatures simply queue.
- Factions are a map from a faction to the factions it is hostile to
  (`factions` in the scenario manifest). Directed edges are allowed. There is no
  explicit alliance: allies are simply not hostile.
- Ray and projectile choices already refuse a bearing through a disclosed
  nonhostile body, and look for an alternative target cell.

### Proposal

**2a. Approach a free side.** While pursuing a sensed target, aim at the set of
cells from which the creature's chosen attack can reach the target (for melee,
the free cells adjacent to its body) instead of the target's own cell. One
route search with several goals stops at the cheapest. Cells holding disclosed
bodies are excluded.

**2b. Share the sides without communicating.** Two allies should not head for
the same cell. Each creature computes the same assignment from what it sees:
pair visible allies (including itself) with free attack cells in order of route
length, ties by actor identity, and take its own assigned cell. Allies that see
the same scene agree; allies that see different scenes can still collide, and
the existing occupied-step fallback handles that. Nothing new is saved or
shared.

**2c. Hold back instead of clogging.** If every attack cell is taken, the creature
waits at a cell off the route the others are using, rather than in the doorway
or corridor behind them. When a side frees up, 2a takes it.

**2d. Clear lines for ranged allies.** When a ranged creature's every bearing is
vetoed by a disclosed ally, it may take one legal sidestep that gives a clear
line, extending the existing conservative ranged positioning.

**2e. Retreat toward allies.** Among equally good retreat steps, prefer the one
that moves toward visible allies.

**2f. Packs.** Optional pack membership assigned at spawn, with one leader. An
idle member keeps within a few cells of its leader and uses the leader's
position as its exploration anchor. If the leader dies, members choose a new
leader by identity order, or fall back to ordinary behavior.

**Faction change.** Add an explicit `allies` relation beside hostility. Alarms
(area 1), assignment (2b) and packs (2f) use allies only, so neutral creatures
don't cooperate by accident.

### Fairness and determinism

Assignment uses disclosed positions and the creature's own remembered routes.
No intentions are shared. Sorting by route length and identity draws nothing.

### Compatibility

Ruleset bump for 2a–2e. Packs (a saved leader per member) and the `allies`
relation need save and scenario format bumps.

### Performance

A multi-goal search costs about the same as today's single-goal pursuit. The
assignment is small: at most 8 sides per body cell and a capped number of
visible allies (16 is proposed). Route search is about 7% of a monster turn now,
so the multi-goal search must not add a second search per turn.

### Tests

- Three creatures entering a room from one corridor take three different sides.
- Two allies with the same view never pick the same cell.
- With every side taken, a creature waits off the corridor line.
- A ranged ally sidesteps to clear its line, and never through hidden geometry.
- A pack follows its leader and re-forms when the leader dies.
- No assignment reads an undisclosed body or position.

### Rogue

In the pinned edition's `chase.c`, a monster steps to the free adjacent square
closest to its destination, so it already goes around its fellows; 2a–2c make
that less wasteful without adding knowledge. Proposed for Rogue, subject
to Decision C. Packs and alarms stay off in Rogue.

### Decisions

- **C.** Whether Rogue adopts 2a–2c.
- **D.** The visible-ally cap for assignment (16 proposed).

## 3. Judgment inside the existing stages

### Today

- **Target choice.** The nearest disclosed hostile by remembered route length,
  then actor identity (`refresh_ai_encounter` in
  [ai_encounter.rs](../../crates/simulation/src/ai_encounter.rs)).
  An engagement then holds one target until memory expires.
- **Fleeing.** Health at or below `flee_percent`, or a forced-flee effect. The
  Rogue package disables the threshold because its monsters never flee.
- **Retreat.** Compare remembered route hops from up to ten candidate steps, with a
  two-step plateau fallback under a 512-node budget.
- **Ranged positioning.** At most one step out of melee before attacking.
- **Memory of foes.** None beyond the engagement's target and last seen cell.
- **Doors.** Creatures open doors (`search_door`). Closing exists as an ordinary
  action (`SetDoor`) but the AI never chooses it.
- **Disclosed facts available.** Observations already disclose each visible
  actor's coarse injury (`healthy`, `wounded`, `badly_wounded`, `near_death`)
  and hostility.

### Proposal

**3a. Threat-aware target choice.** Score each disclosed hostile from facts the
creature perceives:

- it struck me recently (from resolved strike provenance);
- it is adjacent;
- remembered route length;
- disclosed injury band (prefer the weaker foe);
- a visible ranged weapon, if appearance discloses one.

Switch targets only when a candidate beats the current one by a margin, so a
creature doesn't dither between two foes. Weights are content-authored with
defaults.

**3b. Morale instead of a fixed threshold.** Keep `flee_percent` as the base.
Raise the effective threshold when the creature:

- sees an ally die (a witnessed death event);
- is outnumbered among visible creatures;
- loses a large share of its health in a short time;
- sees its pack leader die or flee.

Lower it near its lair or pack. Morale decays back over actor-active time.
A `bravery` field (area 5) scales all of this; zero bravery effects means
today's behavior.

**3c. Remembering dangerous foes.** When a foe deals more than an authored share
of the creature's maximum health within its engagement, remember that foe's
reference as dangerous for a while. A creature facing a remembered dangerous foe
prefers ranged attacks, raises its morale threshold and is more likely to shout.
The memory is a small bounded list with expiry.

**3d. Using the ground.**

- **Close the door when fleeing.** A fleeing creature with door permission that
  has just passed a door may close it behind it, breaking line of sight.
- **Hold a chokepoint.** When outnumbered, prefer to fight from a doorway or
  corridor cell where only one disclosed foe can reach it.
- **Ambush.** A creature with the `ambush` trait that hears an alert but sees no
  one waits beside the nearest door on the sound's side instead of walking into
  the open.
- **Keep range.** A creature whose `ranged_style` is `keep_distance` repeats the
  one-step reposition while its target approaches and a legal farther cell keeps
  it in range, instead of stopping after one step.

**3e. A small lookahead in combat.** Inside the combat stage only, compare a
capped set of options (attack now, step to a better attack cell, step back) by
expected damage from the creature's own authored attacks against assumed default
defenses, plus the positional scores above. It never reads the target's real
defenses or inventory.

### Fairness and determinism

Every input is a disclosed fact, the creature's own state, or an event it
witnessed. Scores use integer arithmetic with stable tie-breaks and draw
nothing.

### Compatibility

Ruleset bump. Morale and dangerous-foe memory are saved per actor, so save
format bump. New behavior fields need a scenario format bump.

### Performance

Target scoring is linear in visible hostiles, already gathered. Morale updates
ride on witnessed death events, which already have an observer set. The
lookahead is capped (three options, no recursion).

### Tests

- A creature switches to the foe that struck it, and doesn't switch back and
  forth.
- Morale: an ally's death makes a moderately brave creature flee; bravery 100
  never flees from morale; Rogue's settings never flee.
- A fleeing creature closes a door behind it, and only with door permission.
- An outnumbered creature holds a doorway.
- An ambusher waits beside a door.
- Every score has a test proving it ignores an undisclosed fact.

### Rogue

Rogue keeps today's targeting and never-flee policy unless the maintainer opts
in. 3a's "struck me" rule is closest to the pinned edition's behavior and is the
only candidate (Decision E).

### Decisions

- **E.** Whether Rogue adopts any of area 3.
- **F.** Whether morale may make a creature surrender or offer terms later, or
  only flee.

## 4. Life in the dungeon

### Today

- Natural sleep with seeded timers and persistent lairs for ordinary Rogue
  species; an awake lair resident returns to its lair room to sleep
  ([natural_rest.rs](../../crates/simulation/src/natural_rest.rs) and the lair
  branch in [ai.rs](../../crates/simulation/src/ai.rs)).
- Idle exploration picks short remembered destinations (3–12 steps) favoring
  little-visited cells. The AI reference says explicitly that this is not a
  guard post or patrol.
- Greedy creatures collect known Gold.
- Every Rogue monster is in one faction, `dungeon_foes`. Monsters are
  nutrition-exempt.

### Proposal

**4a. Home range.** Give each creature a home anchor (its lair, spawn room or
an authored anchor). Idle destinations prefer cells within an authored range of
home. After a chase ends by memory expiry, the creature walks home instead of
exploring onward.

**4b. Patrols.** An authored or script-assigned loop of anchors. The idle stage
follows it, pausing at each point; combat, care and alerts suspend it.

**4c. Ecology.** With the `allies` relation from area 2, add a `wary` relation:
a creature that sees a wary-of faction keeps its distance or flees, using the
flee machinery without the health threshold. Content can then express predator
and prey, or rival tribes that fight on sight using today's directed hostility.

**4d. Needs (later).** Optional hunger for monsters through the existing
nutrition rules: a hungry predator hunts prey or eats food it knows of. This is
the largest item and should follow evidence that 4a–4c read well in play.

**4e. Hoarding.** Greedy creatures carry collected Gold back to their lair and
defend it there.

### Fairness and determinism

Home and patrol anchors are authored or script-set facts about the creature
itself. Wary reactions use disclosed creatures only.

### Compatibility

Home anchors and patrol progress are saved: save format bump. Patrols, `wary`
and range fields: scenario format bump. Ruleset bump.

### Performance

Home range shortens wandering. Patrol following is one route per arrival.
Wary checks reuse the visible-hostile pass.

### Tests

- A creature returns home after losing its target, and resumes its range.
- A patrol loops, is suspended by combat, and resumes at the nearest point.
- Prey keeps away from a visible predator; rivals fight on sight.
- Save and replay preserve home anchors and patrol position.

### Rogue

Rogue keeps its wandering monsters and single faction. These are for other
packages (first dungeon, haunted chapel, arenas) unless the maintainer decides
otherwise.

### Decisions

- **G.** Which package gets ecology first, and whether a new showcase scenario is
  wanted.

## 5. Authoring and scripting controls

### Today

- A behavior record ([behavior.rs](../../crates/simulation/src/behavior.rs))
  holds `disposition`, `idle`, `memory_ticks`, `doors`, `care`, `equipment`,
  `loot`, `gold` and `flee_percent`. AI profiles override a subset; see
  [behavior authoring](../reference/scenario-packages.md#behavior-defaults-and-ai-overrides).
- Scripts react to hooks and apply effects (messages, variables, timers, doors,
  items, teleports, plane shifts, outcomes); see the
  [scripting reference](../reference/scripting.md). The
  [scripting plan](scripting.md) proposes AI inputs ("set a target, switch an AI
  profile, make a creature flee or become calm"); none exist yet.

### Proposal

**5a. New behavior fields,** each bounded, compiled to the concrete policy and
saved explicitly, added with the area that needs it:

| Field | Area | Meaning |
| --- | --- | --- |
| `investigate` | 1 | React to heard sounds even when passive |
| `alarm` | 1 | May shout on first engagement |
| `pack` | 2 | Follows a pack leader when idle |
| `bravery` | 3 | 0–100; scales morale effects |
| `ambush` | 3 | Waits beside doors on hearing an alert |
| `ranged_style` | 3 | `default` or `keep_distance` |
| `home_range` | 4 | Idle range around the home anchor, in cells |

**5b. Script AI inputs.** Effects that change what the AI knows or wants, never
which action it takes:

| Call | Effect |
| --- | --- |
| `ctx:alert(actor, cell)` | Install a location alert |
| `ctx:engage(actor, target)` | Start an engagement; the target must be currently disclosed to the actor |
| `ctx:calm(actor)` | Clear engagement and alert |
| `ctx:frighten(actor, duration)` | Apply forced flee |
| `ctx:set_profile(actor, profile)` | Switch the AI profile |
| `ctx:set_home(actor, cell)`, `ctx:set_patrol(actor, cells)` | Home anchor and patrol loop |

Matching queries: `ctx:engagement(actor)` and `ctx:ai_state(actor)`.

**5c. New hooks** for narrative scripting: `alerted`, `engaged`, `fled`,
`lost_target` and `heard` (a sound above a threshold at a bound anchor). For
example, a guard's shout can make a script close a portcullis.

### Compatibility

Each field and effect changes the scenario format; saved policies change the
save format. Script effects follow the existing transaction, validation and
budget rules.

### Tests

Field bounds and rejection, profile override inheritance, each effect's
validation and replay, and that no effect chooses an action.

### Decisions

- **H.** Whether `ctx:engage` may name a target the actor cannot currently
  perceive (authorial power versus the knowledge principle). Proposed: no.

## 6. Measuring behavior and keeping it fast

### Today

- The [arena](../development/arena.md) runs paired batches, curated matrices and
  the Rogue roster study, judged against ±35% bands in
  [Rogue tuning](rogue-tuning.md).
- `active_mob_bench` reports AI timings and work counts. A monster turn costs
  about 0.25 ms; choosing an action is about 16% of it, route search 7% and
  sight scenes 10% (see
  [performance](../development/performance.md#route-search-with-numbered-cells-december-20-2026)).
- No metric says whether behavior looks smart: queueing, stuck creatures and
  failed escapes are invisible.

### Proposal

**6a. Behavior metrics, before any behavior change.** Count per creature, in
arena reports and the bench:

- turns spent waiting while engaged because an ally blocked the way;
- turns engaged without changing position or attacking;
- time from first sound or sight to engagement;
- escapes: flee attempts that broke contact;
- attacks per engaged turn, and damage dealt per encounter.

This gives every later step a baseline. It changes reports only, not gameplay.

**6b. Tactical fixtures.** Small authored maps with expected properties: the
corridor queue, the doorway hold, the fight behind a door, the ally's death.
Each asserts outcomes and metric bounds over several seeds, not exact moves.

**6c. Difficulty checks.** Rerun the Rogue roster study whenever a change touches
Rogue, keeping its bands. Report encounter damage for other packages.

**6d. Cost budget.** Each step reports `scripts/perf_compare.py` against its base.
Proposed default budget: AI command p50 within +5% per step. Larger costs need an
explicit trade-off.

**6e. Shared maps.** Several proposals (sound floods, multi-goal approach, home
ranges) want per-region distance fields shared by many creatures. Sound graphs
depend only on geometry and can be shared freely. Approach fields can't, because
each creature navigates by its own memory. A `native` option, where a creature
born on a floor knows that floor's layout, would make sharing possible and is
plausible for residents (Decision I).

### Decisions

- **I.** Whether residents may know their home floor's layout.
- **J.** The per-step cost budget.

## Delivery order and gates

Each step is a separate milestone with its own approval, pull request and
measurements.

| Step | Content | Gameplay change | Identity changes |
| --- | --- | --- | --- |
| 0 | 6a metrics and 6b fixtures with today's behavior as baseline | No | Arena report version |
| 1 | Area 1: propagated sound, wake loudness, `investigate`; then alarms | Yes | Ruleset; save, scenario, probably protocol |
| 2 | Area 2a–2e: free sides, shared assignment, ranged sidestep | Yes | Ruleset |
| 3 | Area 3a–3d: targeting, morale, foe memory, ground use | Yes | Ruleset, save, scenario |
| 4 | Area 5b–5c: script AI inputs and hooks | Opt-in | Scenario, save |
| 5 | Area 2f packs, area 4a–4c home, patrols, ecology | Yes | Ruleset, save, scenario |
| 6 | Area 3e lookahead, area 4d–4e needs and hoarding | Yes | As needed |

Fields from area 5a arrive with the step that uses them. Step 0 comes first so
that every later step can show its effect on behavior as well as on timing.

## Decisions taken

When approving implementation, the maintainer made the new behaviors the
defaults. The remaining open decisions take the proposed values:

| Decision | Value |
| --- | --- |
| A. Alert location | The exact source cell |
| B, C, E. Rogue adoption | Rogue gets the new defaults; its authored settings, such as never fleeing, still apply |
| D. Visible-ally cap | 16 |
| F. Surrender | Flee only for now |
| G. First ecology package | Decided with step 5 |
| H. `ctx:engage` | Only a target the actor currently perceives |
| I. Home-floor knowledge | Not adopted; creatures keep personal navigation |
| J. Cost budget | AI command p50 within +5% per step |

## Progress

- **Step 0, behavior metrics and tactical fixtures:** implemented. Arena reports
  (`tor-arena-run-v7`) and `active_mob_bench` carry the behavior counts described
  in the [AI reference](../reference/ai.md#behavior-counts). The first tactical
  fixture runs three foes in a one-cell corridor against a hero in a room.
- **Step 1, sound and alarms:** implemented and on by default
  ([sound](../reference/ai.md#sound)). Attacks, doors, footsteps and shouts
  propagate as proposed. Passive creatures investigate, and a creature with
  `alarm` shouts to wake and alert its allies. Its `active-mobs` AI command
  median is 4.9% faster than step 0
  ([performance](../development/performance.md#propagated-sound-december-21-2026)).
  The Rogue encounter study over seeds 0–15 judged 130 ratios on both step 0
  and step 1, with 109 within ±35% on each. Only the eight naturally resting
  species measured differently. Two wraith ratios crossed the band edge in
  opposite directions: damage per action moved in (0.735 to 0.747) and level
  drain per action moved out (1.347 to 1.523). The step 0 base already falls
  short of the 128 in-band ratios that [Rogue tuning](rogue-tuning.md)
  recorded, so that gap predates this step.
  Departures from the proposal:
  - Fliers, hovering, stationary and continually stealthy creatures make no
    footsteps. Loudness was a fixed 3 until the
    [follow-up](#follow-ups-to-the-delivered-steps) below.
  - A shout is a free event at the moment a decision first installs an
    engagement, not a timed action. It sounds once per engagement, which
    replaces the cooldown. No ability `sound` field and no item-breaking sound
    exist yet. Script door effects are silent.
  - Hearing an ally's shout requires the same nonempty faction, standing in for
    area 2's ally relation.
  - Characters got no hearing messages until the
    [follow-up](#follow-ups-to-the-delivered-steps) below.
  - Flood results are cached by the world like sight scenes rather than in a
    per-region sound graph.
  - Compatibility: the save and ContentPackage formats gained the new
    behavior fields ([history](../compatibility-history.md)).
- **Step 2, group tactics (2a–2e):** implemented and on by default
  ([group tactics](../reference/ai.md#group-tactics)), Rogue included per
  Decision C, with the proposed 16-ally cap (Decision D). Content switches it
  off with the species `group_tactics` field. On `active-mobs` the AI command
  median is 1.2% slower than step 1, with identical work counts and one route
  search a turn
  ([performance](../development/performance.md#group-tactics-december-22-2026)).
  The Rogue encounter study over seeds 0–15 again judged 130 ratios with 109
  within ±35%. Only the bat measured differently, by one attack check, and no
  ratio crossed a band edge: the study fights one monster at a time, so the
  tactics seldom apply.
  Departures from the proposal:
  - Assignment orders pairs by king moves, then squared straight-line
    distance, between disclosed positions, not by route length. Route lengths
    from each ally's position would need a search per ally.
  - The creature routes to its single assigned side rather than running a
    multi-goal search; that search replaces the one toward the target. A side
    with no known route falls back to ordinary pursuit.
  - Holding back applies within four king moves of the target. A creature
    steps aside only from a passage cell (disclosed walls on opposite sides) or
    the cell at its mouth, and only to a cell with a disclosed line to the
    target, so it does not walk out of sight and back.
  - Allies that are rooted or visibly asleep claim no side.
  - Melee sides use physical touch around the target's disclosed body cells;
    sides for ranged reach are not assigned.
  - The ranged sidestep proves its new line through the existing disclosed
    flight chart and takes the first qualifying step in direction order.
  - Allies are the same nonempty faction, as in step 1, until step 5's
    `allies` relation.
  - Compatibility: the save and ContentPackage formats record
    `group_tactics`; the scenario format and ruleset are unchanged, as in
    step 1. The scenario format stays 39, because its strict parser
    already refuses the fields in older builds, and the ruleset is unchanged.
- **Step 3, judgment (3a–3d):** implemented
  ([judgment](../reference/ai.md#judgment)). Threat targeting, morale, foe
  memory and ground use are on by default; ambush is a trait, off by default.
  Rogue keeps never fleeing (Decision E), and its monsters get threat
  targeting, foe memory, ground use and keeping range. On `active-mobs` the AI
  command median is 1.2% faster than step 2, within the round spread, with
  identical work counts and no judgment tactic firing
  ([performance](../development/performance.md#judgment-december-22-2026)).
  The Rogue encounter study over seeds 0–15 again judged 130 ratios with 109
  within ±35%, and no species measured differently: Rogue disables flight,
  and each study fight is one monster against one hero in the open.
  Departures from the proposal:
  - Target scores weigh route steps, a strike in the current bout, a visibly
    held weapon that shoots and the injury band, with fixed weights rather
    than authored ones. Adjacency is the one-step case of route length. The
    worn row gained a `ranged` mark for the weapon term, which clients also
    use to draw an unfamiliar ranged weapon as a bow; that bumped the protocol.
  - A strike makes the striker the creature's foe, as before, unless the
    creature is fighting a visible foe that struck it in this bout.
  - Morale has no pack-leader term until step 5's packs. The lair stands in
    for the pack. A `flee_percent` of 0, `bravery` 100, or a scenario without
    low-Health flight leaves the authored threshold and gathers no fear, and
    morale moves only a hurt creature.
  - A dangerous foe makes a creature keep its distance rather than prefer
    ranged attacks in general, adds to its morale threshold and makes it shout
    once, when the foe first proves dangerous.
  - Door closing applies only to an open door beside the fleeing creature,
    nearer the threat; a chokepoint is a doorway or corridor cell, using step
    2's passage test.
  - Ambush defaults off. As a default it would undo step 1's investigation.
  - The lookahead (3e) stays in step 6, as the delivery order has it.
  - Compatibility: the save and ContentPackage formats record the six new
    species fields and the per-creature morale and foe memory, and the
    protocol carries the `ranged` mark. The scenario format and ruleset are
    unchanged, as in steps 1 and 2.
- **Step 4, script AI inputs and hooks (5b–5c):** implemented
  ([script inputs](../reference/ai.md#script-inputs-and-hooks),
  [scripting reference](../reference/scripting.md#hook-kinds)). Scripts can
  alert, engage, calm, frighten and switch the profile of a creature, read its
  engagement and state, and bind the `alerted`, `engaged`, `fled`,
  `lost_target` and `heard` hooks. Each is opt-in: content without scripts
  plays as before. On `active-mobs` the AI command median is 3.0% faster than
  step 3, within the round spread, with identical work counts
  ([performance](../development/performance.md#script-ai-hooks-december-22-2026)).
  The Rogue encounter study over seeds 0–15 again judged 130 ratios with 109
  within ±35%, and no species measured differently. That run also covers step
  3's later change to score visible archers, which the step 3 study preceded.
  Departures from the proposal:
  - `ctx:engage` accepts only a target the creature perceives right now
    (Decision H, as proposed).
  - `ctx:calm` also clears remembered foes, fear, fright and provocation, so a
    calmed creature is not drawn straight back by its own memory. It notes no
    `lost_target`.
  - `ctx:frighten` takes an optional `from` cell and saves its own fright,
    bounded to 100,000 of the creature's ticks, rather than reusing a control
    scroll's forced flight, so the two never overwrite each other.
  - `heard` has no threshold: the fact carries the sound's `volume` at the
    bound cell, and the script compares it. A binding listens at an anchor
    only. Characters' shouts do not exist, so `shout` is heard only from
    creatures.
  - The creature hooks name the creature as `actor`, so a binding needs
    `actors = "creature"` or `"any"`; their place filters match where the
    creature stands.
  - `ctx:set_home` and `ctx:set_patrol` wait for step 5, which adds homes and
    patrols.
  - Compatibility: the save format records a fright, and the ContentPackage
    format carries the package's AI profiles for `ctx:set_profile`. The scenario
    format stays 39: older builds' strict parsers already refuse the new hook
    names. The ruleset and protocol are unchanged.
- **Step 5, packs, home range, patrols and ecology (2f, 4a–4c):** implemented
  and on by default ([home, packs and patrols](../reference/ai.md#home-packs-and-patrols),
  [ecology](../reference/ai.md#ecology)). Every creature keeps within 12 king
  moves of where it was spawned while idle and walks back after a chase;
  authored packs follow their leader; patrols loop through authored or
  script-set cells; and `relations` declare allied and wary factions. On
  `active-mobs` the AI command median is 1.3% slower than step 4, within the
  round spread, with identical work counts; its creatures stay engaged, so only
  the new per-decision checks run there
  ([performance](../development/performance.md#homes-packs-and-patrols-december-23-2026)).
  The Rogue encounter study over seeds 0–15 again judged 130 ratios with 109
  within ±35%, and no species measured differently: its arena encounters begin
  in contact, where home range has no say. Rogue's fixed-population process
  walkthrough moved from seed 1 to seed 2, because seed 1's fourth foe now keeps
  to a room behind an undiscovered secret entrance. The seed scan also found two
  older server defects, now fixed (see the
  [server bug register](../development/server-bugs.md)).
  Departures from the proposal:
  - Home range applies to Rogue too, since the maintainer made the new
    behaviors the defaults; Rogue keeps its single faction, so packs and
    relations change nothing there until content uses them.
  - Home is the spawn cell, which is also an ordinary lair's anchor, unless a
    region actor or script names another. Ranges are king moves on home's
    region and level, and remembered route steps beyond a portal or stairs,
    so a home range does not shut a creature in a one-room region. A creature
    that cannot route home wanders as before rather than standing still.
  - No leader is saved. A member follows the lowest-numbered pack-mate it can
    see that is numbered below it, so a pack re-forms whenever its leader dies
    or is lost from sight, and a straggler leads until it rejoins.
  - Morale gains the two pack terms step 3 left: seeing a pack-mate it would
    follow die adds 20 fear to the 40 of any witnessed death, and standing
    within 3 of its leader takes away 10, like its lair. A leader's flight
    added nothing until the [follow-up](#follow-ups-to-the-delivered-steps)
    below.
  - Patrol points are cells, not anchors, so region actors write them as
    coordinates like `at`. A patrol runs whatever the idle setting, pauses one
    turn per point, and resumes at the nearest point after any other
    decision.
  - Wariness is a 200-tick fright from a living, visible member of a wary-of
    faction within 4 king moves, so it reuses the fright flight and is not
    counted as morale flight. It needs no hostility.
  - Alliance is declared one way, like hostility.
  - Compatibility: the save and ContentPackage formats record the species'
    `home_range` and `pack`, each creature's home, pack and patrol, and the
    run's relations; RegionInput records the region actor fields. The scenario
    format stays 39 and the ruleset is unchanged, as in the earlier steps:
    older builds' strict parsers already refuse the new fields.
- **Step 6, combat lookahead and hoarding (3e, 4e):** implemented and on by
  default ([combat lookahead](../reference/ai.md#combat-lookahead),
  [hoarding](../reference/ai.md#hoarding)). An engaged creature weighs its
  attack now against stepping to a better attack cell by its own attacks'
  expected damage, and a greedy creature carries the Gold it collects home,
  leaves it there and fights a foe near it. On `active-mobs` the AI command
  median rose 2.7%, within the 5% budget and not separated from noise, with
  every count unchanged
  ([performance](../development/performance.md#combat-lookahead-and-hoarding-december-23-2026)).
  The Rogue study is unchanged: 109 of 130 ratios within ±35%, the same
  results as step 5. Rogue's ranged monster attacks are a gaze that confuses
  and a breath the target dodges, neither of which the estimate values, and
  the study's arena holds no Gold to hoard.
  Needs (4d) wait, as the proposal advises, until homes, patrols and packs
  have been seen in play. Departures from the proposal:
  - The lookahead compares two options, not three. In melee it weighs the
    attack now against the existing step out to a ranged attack; out of melee
    it weighs a sight-range attack now against closing in to melee. Stepping
    back stays the `keep_distance` style's and the dangerous-foe rule's call,
    which come first, since the estimate values nothing about the foe.
  - Assumed defenses are the ruleset's `base_defense`, and an opposed roll an
    unmodified 3d6; edges are ignored. Only attacks made wholly of damage,
    with no riders, are valued. Any other attack (a fright, a check the target
    rolls, a projectile or a device) leaves the earlier choice unchanged: a
    first version valued a fright's damage as nothing and dropped it to close
    in, which existing arena tests caught.
  - A melee attack that is not yet in reach is valued from a plan compiled
    without the reach check, used only for the estimate and never admitted.
  - The hoard is the creature's home cell, so hoarding saves nothing new.
    Defending it means fighting a visible foe within 4 king moves of the
    hoard even while other Gold is in view; walking back after a chase is home
    range's work from step 5.
  - Compatibility: the save and ContentPackage formats record the species'
    `lookahead` and `hoard`. The scenario format stays 39 and the ruleset is
    unchanged, as in the earlier steps.

### Follow-ups to the delivered steps

- **Footstep loudness (area 1) and a leader's flight (3b):** implemented and on
  by default. Footsteps now carry 1 to 4 steps by body size and Stealth rank
  ([sound](../reference/ai.md#sound)), and a follower that sees a pack-mate it
  would follow take flight gains 20 fear ([judgment](../reference/ai.md#judgment)).
  A leader that goes on fleeing adds no more; one that recovers and flees again
  does. Both read saved facts that already exist, so no format or protocol
  changes, and the ruleset stays as in the earlier steps. Rogue has no packs and
  its monsters never flee, so there only footsteps change.
- **Hearing messages (area 1):** implemented and on by default. A player's
  character is told the kind of sound and the way it came
  ([what characters hear](../reference/ai.md#what-characters-hear)). Unlike the
  proposal, a message gives no distance, and footsteps and fighting are reported
  once per quiet spell rather than at every step or blow. The server sends a
  typed fact rather than a sentence, and every other built-in line became one
  with it ([perceptions](../reference/protocol.md#perceptions)),
  which changed the protocol and save format. The scenario format and ruleset
  stay.
  [AI commands cost 1.4% more](../development/performance.md#footstep-loudness-hearing-messages-and-typed-perceptions-december-30-2026)
  at the median, within the 5% budget.
- **Script doors, ability sounds and breaking items (area 1):** implemented.
  Doors that scripts move are heard like any other; nobody is to blame for them,
  so every eligible listener heeds them. An ability may author a `sound` of 1 to
  10 steps, heard once a use besides any attack's noise. No shipped ability has
  one yet. Nothing in the engine shatters a potion, and an arrow or dart breaks
  only on a hit that is already heard from the same cell, so the one break that
  was silent is a cursed Scare Monster scroll crumbling. It carries 2 steps, not
  the proposed 6, since dust is not as loud as a fight. Players get a message for
  each. Protocol 99 and save format 117; the scenario format and ruleset stay.
