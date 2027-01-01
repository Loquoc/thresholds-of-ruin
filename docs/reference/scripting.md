# Scenario scripting

A scenario package can carry [Luau](https://luau.org) scripts that react to
what happens in play. Scripts are the scenario's own authority: they can show
players messages and goals, open doors, place and remove items, move actors,
and decide how a run ends. The [tutorial package](../../scenarios/tutorial) is
a complete example.

**The engine decides no outcome.** There is no built-in victory, defeat or
arena winner. A character's death, reaching a cell or leaving the dungeon are
facts; a package's scripts turn them into a win or a loss (see
[Outcomes](#outcomes-and-goals)). Arena tick and action limits still stop an
arena, because they bound unattended runs rather than decide who won.

Scripts are optional. A package without a `[scripting]` table behaves exactly
as before and pays one bit test per possible hook site (see
[Performance](#performance)).

## Declaring scripts and hooks

```toml
[scripting]
scripts = ["scripts/lessons.luau"]

[scripting.variables]
lessons = { scope = "scenario", type = "int", default = 0 }

[[scripting.hooks]]
on = "moved"
anchor = "1/door"
handler = "lessons.at_door"
once = true
```

- `scripts` lists package-relative `.luau` files. Each file's stem is its
  module name. A module returns a table of functions, and each function is a
  handler named `module.function`. Module and function names are lowercase
  letters, digits and underscores.
- `variables` declares every value a script may keep, with its `scope`
  (`scenario`, `region`, `actor` or `item`) and `type` (`bool`, `int` or
  `text`). Only scenario variables take a `default`.
- `hooks` are the initial bindings. Each names one kind (`on`), one handler and
  at most one filter. A filter is one of `anchor` (a `region/name` anchor),
  `region`, `actor` (an id, or `"selected"` for the run's selected character),
  `item` or `identity` (an item identity). `actors` chooses
  whose facts are heard: `character` (the default), `creature` or `any`.
  `once = true` retires the binding after the first invocation that hears it
  succeeds.

The validator compiles every script, runs each module's top level once under
a small work budget, and checks that every handler exists, every filter fits
its kind and every anchor resolves. Script bytes join the certificate's files,
so an edited script makes the certificate stale.

## Build-time region dressing

Set `dress_region = "biomes.dress_region"` in `[scripting]` and include
`scripts/biomes.luau` in that section’s `scripts` list. See the
[Rogue manifest](../../scenarios/rogue/scenario.toml) and
[handler](../../scenarios/rogue/scripts/biomes.luau).

This hook runs during construction after geometry and initial population.
It receives a context with region identity, depth, optional family, size and
room summaries with bounds, light, stairs and creature archetypes, not gameplay
facts. Room kind uses generator metadata when available. The server does not
currently supply a parent biome. Deterministic `random(min, max)` and
`floor_roll(depth, tag, min, max)` are independent of gameplay randomness.

Return optional `default_biome` and `default_style`, up to 64 ordered
`areas` and up to 512 sparse `face_overrides`. An area takes inclusive local
`min` and `max` triples; an override takes a local `at` triple and `face`:
`-x`, `+x`, `-y`, `+y`, `-z` or `+z`. The server validates style tokens
and bounds before installing the output. This hook does not expose gameplay
effects or alter topology. See the [context and result parser](../../crates/scripting/src/dress.rs).

## Gameplay hooks

### Hook kinds

| Kind | Fact fields | Filters |
| --- | --- | --- |
| `run_started` | none | none |
| `moved` | `actor`, `from`, `to` | `anchor`, `region`, `actor` |
| `door_changed` | `actor`, `at`, `open` | `anchor`, `region`, `actor` |
| `item_taken`, `item_dropped` | `actor`, `item`, `identity`, `quantity`, `at` | any |
| `waited` | `actor`, `at` | `anchor`, `region`, `actor` |
| `attack_resolved` | `actor`, `target` | `actor` |
| `died` | `actor`, `at` | `anchor`, `region`, `actor` |
| `region_first_visit` | `actor`, `region` | `anchor`, `region`, `actor` |
| `escaped` | `actor`, `at` | `anchor`, `region`, `actor` |
| `plane_shifted` | `actor`, `from`, `to`, `from_plane`, `plane` | `anchor`, `region`, `actor` |
| `plane_shift_blocked` | `actor`, `at`, `plane` | `anchor`, `region`, `actor` |
| `cross_plane_struck` | `actor`, `target` | `actor` |
| `alerted` | `actor`, `at` (where it will look) | `anchor`, `region`, `actor` |
| `engaged` | `actor`, `target` | `anchor`, `region`, `actor` |
| `fled` | `actor`, `at` | `anchor`, `region`, `actor` |
| `lost_target` | `actor`, `target` | `anchor`, `region`, `actor` |
| `heard` | `actor` (who made the sound, absent for a door a script moved), `at`, `from`, `sound`, `volume` | `anchor` only |
| `timer` | `timer`, `arg` | not bindable; a timer calls its own handler |

The creature hooks report what a creature's AI did, and their `actor` is the
creature, so bind them with `actors = "creature"` or `"any"`. Their place
filters match where the creature stands.

- `alerted`: the creature took an alert to go and look at `at`, from a sound,
  a seen fight or `ctx:alert`. Renewing an alert it already had is not noted.
- `engaged`: it took `target` as its foe, or switched to it.
- `fled`: it began to flee. `at` is where it stands after that turn.
- `lost_target`: it gave up on `target` while the target still lives,
  usually because its memory of it ran out. `ctx:calm` notes nothing.
- `heard`: a sound reached the bound cell `at` from `from`. `sound` is
  `attack`, `footsteps`, `door`, `shout`, `ability` or `crumbling`, and `volume` is how many steps
  short of its full reach it was there, at least 0. An attack is heard from
  both the attacker's and the target's cells, and a bound cell hears it once,
  from the nearer. Sound goes around walls as it does for creatures, and a
  closed door muffles it.

Every fact also carries `kind` and `tick`. Cells are read-only tables
`{ region = "region:1", x = 3, y = 1, z = 0 }`. Identities are strings such
as `actor:12`, so they keep all 64 bits and compare with `==`.

## Handlers

```lua
local lessons = {}

function lessons.at_door(ctx, facts)
    ctx:message("Open it with {control:open_door}.", { to = facts[1].actor })
end

return lessons
```

A handler receives a context and an array of every fact its bindings heard
since the last settlement, in order. Facts are noted as they happen, including
during an action. Handlers run when the simulation settles them: after each
action finishes (so possibly several times within one tick), whenever
simulation time advances (including physics quanta while bodies move), and when
a timer falls due. A handler never runs in the middle of an action and cannot
decide how one resolves: it reacts after the fact, and its effects apply after
the action that produced its facts. It runs only when one of its bindings
heard something or its timer is due, never merely because a tick passed.

### Queries

`ctx:tick()`, `ctx:anchor(name)`, `ctx:location(actor)`, `ctx:alive(actor)`,
`ctx:is_character(actor)`, `ctx:characters()`, `ctx:selected()`,
`ctx:plane(actor)` (the plane's name; the material plane is `"material"`),
`ctx:knows_plane(actor, plane)`, `ctx:check(actor, skill, dc)` (a skill check
with the rules of environmental checks, drawn from the scenario's stream; it
spends no next-check sources),
`ctx:faction(actor)`, `ctx:actors_at(cell)`,
`ctx:health(actor)`, `ctx:carried(actor)`, `ctx:items_at(cell)`,
`ctx:item_identity(item)`, `ctx:door_open(cell)`, `ctx:var(name, scope?)`,
`ctx:timer_remaining(timer)`, `ctx:random(n)` (a uniform draw from 1 to
`n` from the scenario's own seeded stream), `ctx:engagement(actor)` (the foe
a creature is fighting and where it last perceived it, `{ target, at }`, or
nil), `ctx:ai_state(actor)` (`"search"`, `"attack"`, `"flee"`, or nil for
an actor with no AI) and `ctx:pack(actor)` (its pack number, or nil).

Queries read the state at the start of the call. Effects take place after the
handler returns.

### Effects

| Call | Effect |
| --- | --- |
| `ctx:message(text, { style?, to? })` | A user message. `style` is `tutorial` (default), `hint` or `narration`; `to` is an actor, otherwise every character |
| `ctx:set_var(name, value, scope?)`, `ctx:clear_var(name, scope?)` | Persistent typed variables |
| `ctx:start_timer(handler, after, { arg?, owner? })`, `ctx:cancel_timer(timer)` | Call `handler` after `after` ticks |
| `ctx:bind{ on, handler, ...filter, actors?, once?, owner? }`, `ctx:unbind(binding)` | Add or remove a binding while playing |
| `ctx:set_door(cell, open)` | Open or close a door, with no actor needed. It is [heard](ai.md#sound) like any other door, by everyone near it |
| `ctx:place_item(identity, name, cell)`, `ctx:remove_item(item)` | Items on the ground |
| `ctx:teleport(actor, cell)` | Move an actor |
| `ctx:shift(actor, plane, { returns?, duration?, reveals? })` | Move an actor to its counterpart on another [plane](planes.md); `returns` is `action` (default), `expiry_only` or `none`; `reveals = true` teaches the plane on arrival. A blocked shift moves nothing and notes `plane_shift_blocked` |
| `ctx:reveal_plane(actor, plane)` | Teach an actor what a plane is |
| `ctx:open_channel(observer, target)` | Let `observer` perceive and strike `target` across the planes until `target` next acts |
| `ctx:win(actor?, { continue? })`, `ctx:lose(actor?)` | Win or lose an adventure run; `continue = true` records the victory and keeps playing |
| `ctx:set_region_style(region, style, { area?, min?, max? }?)` | Set the region’s default style, a named area (new areas need inclusive bounds), or one cell (equal min and max without an area ID) |
| `ctx:set_face_override(cell, face, override)`, `ctx:clear_face_override(cell, face)` | Set or clear one face’s style override using the same six directions as region dressing |
| `ctx:end_arena(faction?)` | End an arena with a participant faction as winner, or nobody |
| `ctx:set_goal(text, { cell?, to? })`, `ctx:clear_goal({ to? })` | The goal clients show; `to` is an actor, otherwise every character |
| `ctx:alert(actor, cell)` | Send a creature to look at a cell for as long as it remembers, even one that would not heed a sound there |
| `ctx:engage(actor, target)` | Make a creature fight `target`, which it must perceive right now |
| `ctx:calm(actor)` | A creature forgets its foes, fear, fright, provocation and alert |
| `ctx:frighten(actor, duration, { from? })` | A creature flees from `from`, or from where it stands, for `duration` ticks of its own time (1 to 100,000), whatever its health or settings |
| `ctx:set_profile(actor, profile)` | Switch a creature to one of the package's [AI profiles](scenario-packages.md#behavior-defaults-and-ai-overrides), resolved against its species |
| `ctx:set_home(actor, cell)` | Move a creature's [home](ai.md#home-packs-and-patrols), the cell its idle wandering keeps about |
| `ctx:set_patrol(actor, cells)` | Give a creature a patrol of up to 16 cells, walked in a loop from the first; an empty list or `nil` ends it |
| `ctx:set_pack(actor, number)` | Put a creature in a [pack](ai.md#home-packs-and-patrols), a whole number from 0 to 2³² − 1; `nil` takes it out |

`{control:<id>}` in a message names a control by meaning. Each client shows
its own key or command for it. The ids are `move`, `wait`, `search`,
`pick_up`, `inventory`, `equip`, `drink`, `read`, `zap`, `throw`, `travel`,
`look`, `open_door`, `rest`, `save` and `help`.

The creature effects change what a creature knows or wants, never which
action it takes: its next turn decides through the ordinary stages. They
apply only to a living creature with an AI. A creature that remembers
nothing (`memory_ticks = 0`) cannot be alerted or engaged. A creature that is
hostile by nature and still sees a foe takes it up again after `ctx:calm`; a
sleeping creature stays asleep until something wakes it.

Effects are not actions: reach, timing and costs do not apply. Each one is
checked only against world invariants. The target must exist, a destination
must be passable and unoccupied, a variable must match its declared type, and
the stated limits hold.

An owned binding or timer (`owner = actor:…`, `item:…` or `region:…`) goes
away with its owner. A timer owned by a frozen region keeps its remaining time
and resumes when the region thaws; it never catches up.

## Outcomes and goals

Runs end only through scripts:

- **Death.** A character's death is recorded, and its `died` fact reaches
  scripts. A package whose run should end on death binds
  `died, actor = "selected"` and calls `ctx:lose`. Without such a script the
  hero's death leaves the run waiting with nobody to act.
- **Victory.** `ctx:win` ends the run, or with `continue = true` records the
  victory and lets play go on until a later terminal end.
- **Arenas.** `ctx:end_arena` names the winning faction. The shipped
  elimination script ends an arena when at most one faction still has a
  living participant. An elimination found at a limit stop still wins over
  the limit.
- **Exits.** Taking a scenario exit, such as Rogue's level-1 up-stairs, is an
  ordinary turn noted as an `escaped` fact. Rogue's script wins when the hero
  carries the Amulet and otherwise only says what is missing.

A **goal** is what clients show as the current task, with controls named in
each client's own words. Its optional cell is disclosed by identity only;
clients see the cell itself when the character does. A goal is persisted
script state, so it survives saves and rewinds.

Small outcome scripts for common cases live in each package. For example,
`scenarios/first-dungeon/scripts/outcome.luau` wins by bringing an item back
to the exit; `scripts/outcome_scripts/` holds the canonical death and
elimination scripts that generated test packages copy.

## Rejection

A root invocation is one handler call for facts from play, together with every
call its effects caused. Effects can cause further facts, which are dispatched
again up to a provisional depth of 4. A root invocation is rejected as a
whole, and the game continues as if it had not run, when any of these happen:

- it exhausts its work budget (counted at Luau calls and loop back-edges plus
  a fixed charge per query and effect);
- it exceeds the 16 MiB memory limit or the cascade depth;
- it raises an error;
- it proposes an effect that breaks an invariant.

A rejection is an authoring defect, not a game event. It is recorded with the
handler and reason in the save's journal and never reaches players. Other
root invocations at the same boundary are unaffected.

## Determinism and the sandbox

- Only `string`, `table`, `math` (without `random`), `bit32`, `utf8` and
  `buffer` are available. There is no I/O, clock, `require`, `load`, `debug`
  or garbage-collector access, and globals are read-only.
- Every call instantiates its module afresh, so module-level locals cannot
  carry state between calls. Use variables or a timer's `arg`.
- Script state (variables, bindings, timers and the script random stream) is
  part of the game. Saves, rewind and replay keep it. Replay calls the same
  handlers and requires identical calls, work, effects and rejections.
- Runtimes are never saved. A restored game gets a fresh runtime built from
  the pinned script text.

Wizard operations do not fire hooks.

## Performance

- Every hook site tests one bit of a per-kind mask before doing any work,
  and an unscripted game's mask is zero. A fact is built only for a kind
  some binding listens to.
- A subscribed fact is matched through a per-kind index keyed by its filter
  (anchor cell, region, actor, item, identity), so the cost does not depend
  on how many bindings or regions exist.
- Facts are batched per handler and boundary, and timers are scheduled like
  creature events. An idle script costs nothing.
- A root invocation snapshots copy-on-write script state; it copies the game
  only before its first effect that changes the world. A handler that only
  sends messages or sets variables never copies the game.
- Outcome scripts bind narrowly: death on the selected character, objectives
  on their exit cell and item. Luau runs only on the events that can change
  the outcome, which is less work than the built-in objective check it
  replaced, which ran at every action and tick.
- Work counters `hook_lookups`, `hook_facts_noted` and `hook_handler_calls`
  make this measurable; an unscripted game records none of them.
