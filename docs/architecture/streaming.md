# Region streaming

Package games use four cooperating mechanisms:

- a backend structural catalog and preload-horizon planner (below);
- the [region lifecycle](#region-lifecycle-contract) in `tor-simulation`:
  reference points, frozen time, pins, and detaching regions into
  self-contained records kept in a record store;
- [never-built regions](#never-built-regions-and-region-sources): a game can
  start with no region built, and a scenario package builds each region when
  it's first loaded;
- [engine streaming](#engine-streaming): package games start with only the
  regions their characters need, load or activate regions as soon as a pin
  needs one, release regions out of sight on a coarse schedule of game time,
  and keep detached regions on disk.

The current per-region generator and asset-palette delivery are also implemented;
see [generated regions](../reference/scenario-packages.md#generated-regions) and
[asset palettes](../reference/protocol.md#asset-palettes). General procedural recipes and
multi-region generation groups are described in [generation recipes](../reference/generation.md).

## Inspect a horizon

```powershell
cargo run -p tor-server --bin tor-scenario -- horizon scenarios/first-dungeon 1 2
```

The read-only authoring command requires a current validation certificate. It
prints JSON containing sorted `required`, `activate`, and `deactivate` region IDs,
plus `expanded_regions` and `examined_links` operation counts. It uses an empty
initial active set, so `activate` equals `required` and `deactivate` is empty.
Errors use the utility's existing JSON error envelope and nonzero exit status.
Package parsing and integrity checks still read the complete bounded authored
package; the command does not claim bounded startup for a streamed world.

## Structural contract

`RegionCatalog::from_package` indexes bounds, named anchors, zone/theme metadata,
and directed outgoing region links. It does not create a world, inspect actors
or items, consume RNG, or mutate the package. Anchor resolution works without
loading the destination region. Unknown zones, duplicate/zero region IDs, invalid
bounds/anchors, and missing portal destinations fail catalog construction.
Full portal geometry and entity validation remain the scenario validator's job.
Paired stairs add outgoing links in both directions, including same-region
links. Generated stair anchor names identify their regions before positions are
chosen. `anchor_region` resolves that structural identity without generation;
`resolve_anchor` continues to resolve only fixed authored coordinates.

`RegionCatalog::plan` takes a nonempty set of root regions, a portal-hop radius,
and the previous active set. Radius zero includes only the roots; higher radii
include the union of directed neighborhoods. Reverse links must be authored;
closed doors and runtime occupants do not change structural preloading. Multiple
links to one region are deduplicated. Cycles terminate, outputs are stable across
source ordering, and unknown root/active IDs reject the entire query.

The result describes transition candidates, not mutations. Runtime streaming
includes body/action dependencies through reference points and pins before
applying transitions at committed simulation boundaries. A region outside this
graph neighborhood is not automatically safe to freeze. No fixed runtime radius
has been selected by this authoring interface.

Catalog construction scales with structural metadata. Subsequent queries expand
only reached regions below the radius, with ordered-map lookup costs. Computing
transition sets also costs work proportional to the supplied active/required
sets. The catalog is backend-only; sending it to clients would disclose unseen
topology and is forbidden. Theme metadata does not constitute an asset palette
or reveal item appearance mappings.

## Verification and performance

The `region_horizon` Rust integration suite exercises all checked-in scenario
catalogs, directed cycles, multiple roots, anchor resolution, zone replacement
and inheritance, invalid inputs, and the actual authoring executable. A stable
operation-count regression adds unrelated regions up to 8,192 and checks that a
one-hop query still expands one region and examines one link.

```powershell
cargo test -p tor-server --test it --locked -- region_horizon::
cargo test -p tor-server --test it --release --locked -- region_horizon::
cargo run -p tor-server --example horizon-profile --release --locked
```

The `structural-horizon-v1` workload reports 10,000 queries after 100 warmups for
5, 256, and 8,192 structural regions. Each case preserves the same five-region
dungeon neighborhood and adds disconnected metadata. It reports catalog-build
time separately from query p50/p95/maximum and operation counts; file parsing,
JSON reporting, and correctness assertions are outside query timing. This is a
synthetic catalog scalability check; its original fixture sizes do not set the
current package limit of 65,536 regions. There is no earlier query implementation for a
before/after comparison; the small/large cases establish the initial baseline.

Historical timings are recorded in the [performance evidence](../development/performance.md#streaming-evidence).
The operation-count regression is the stable scaling gate.

The planner is read-only. Runtime streaming uses horizon planning through the
reference-point and pin contracts below; the authoring command does not itself
load, freeze or persist regions.

A plan depends only on the catalog, which never changes once built, and on its
roots, hop count and active set. The engine keeps the plans it has walked and
returns a kept plan, with its work counts, for equal inputs.

## Region lifecycle contract

This is the contract that disk streaming is built on. The code is in
`crates/simulation/src/streaming.rs` and `crates/world/src/region_slice.rs`.
The engine applies this lifecycle to package games after committed commands.
Loaded, active and detached state is persisted; frozen regions do not advance.

### Region states

A known region is in one of four states:

- **Unbuilt:** known from its metadata only, because nothing has needed it
  yet. See [never-built regions](#never-built-regions-and-region-sources).
- **Active:** simulated.
- **Frozen:** loaded in memory, with time stopped.
- **Detached:** held as a self-contained region record, with time stopped.
  The game keeps only the record's identity; the record itself is in a
  [record store](#region-records-and-identity): on disk in a save, and in
  memory until it's written.

The existing planner computes a *load* horizon. The active set is smaller:
what the reference points and pins below require. Activation only ever uses
loaded regions, so a slow disk read can delay the next step but can never
change its result.

### Reference points

What stays active and loaded comes from **reference points** in game state.
Players aren't special.

- Each point follows a target: an actor, an item (which follows its carrier),
  or a fixed location. It has optional active and load radii in portal hops,
  where `None` means the game's default, and an `observes` flag.
- `Game::add_default_reference_points` gives each run character an observing
  point. That's a default, not a rule; later features such as scrying or
  autonomous machines add their own points.
- Points are created and removed only by game rules between actions, so replay
  reproduces them. They're saved with the game.
- `Game::region_roots` resolves every point to its region and radii, for the
  planner. The simulation never reads the catalog.
- Spectators are connections, not points, and never keep regions alive.

### Transitions

`Game::apply_region_transition` takes the region sets that should be active
and loaded. `active` must be a subset of `loaded`; loaded regions outside
`active` freeze, and known regions outside `loaded` detach.

- A transition runs at a settled action boundary or an explicit private host
  continuation, and depends on game state alone.
- It attaches, freezes, thaws and detaches in region order, then checks every
  pin. On any error the game is unchanged.
- If the actor due next froze, time advances to the next decision, exactly as
  after an action.
- `Game::settle_region_transition` grows proposed sets until the pins that
  loaded state reveals hold. `Game::transition_regions` settles, applies, and
  grows again when attaching a region reveals further pins. Each retry adds
  the complete newly discovered active and loaded sets together, avoiding
  repeated attachment and perception work for individual pins. Tentative
  games and detached records remain unpublished until every pin holds; the
  public atomic application still reports the first unsatisfied pin.

### Pins

A transition is rejected unless all of these hold:

- **Reference points:** every point's region is active. Everything an
  observing point sees is active, and every region its view reads is loaded,
  so a player, spectator or scrying view never sees frozen time.
- **Controllers:** every actor waiting for controller input is active.
- **Live references stay active:** for every active actor, the regions holding
  its body, its pending attack target, and everything within three axis steps
  of its body (movement, melee and physics reach) are active.
- **Live references stay loaded:** for every frozen loaded actor, the regions
  holding its body and its attack target are loaded. A transition that would
  split regions tied this way is rejected, and `transition_regions` keeps
  them loaded together.
- **Border:** every region linked from an active region is loaded, and every
  region an active actor's view reads is loaded. Active code therefore never
  looks up a detached region.

Pinning an active actor's reach can grow the active set in a chain when
several actors stand near region edges. That was chosen over freezing
individual entities, because whole regions are the unit that gets stored.
Transitions report what they changed; measure how far pin closures grow in real
dungeons rather than treating the configured radii as hard residency ceilings.

An active actor that isn't an observing point (an AI creature, say) may see a
frozen actor standing still at the edge of its view. Streaming must be
deterministic; it isn't required to match an unstreamed game exactly.

Finite item claims add reciprocal pins: a held preparation references each
selected item region, and each held item references its claimant region. An
active endpoint requires the partner active; a merely loaded endpoint requires
it loaded. The item-owned hold index is derived and contains no second quantity
ledger. Settled payment has no live item references, even if the immutable plan
still names a spent last-unit source.

Actor-first and item-first attachment may defer only directory-known partners
until the batch is complete. Final attachment and complete checkpoint restore
require exact reciprocal claims and globally unique issued preparation origins.
Both partners may be frozen or detached together. Structural record validation
must therefore not reuse an execution-only active-actor targeting check.

### Frozen time

- When a region freezes, each actor in it is stamped with the current tick.
  Frozen actors aren't scheduled, don't resolve attacks, don't make AI
  decisions, and aren't moved by physics. Items in frozen regions don't move
  either.
- On thaw, every absolute tick an actor holds moves forward by the time it was
  frozen: its ready time, the start of any attack preparation, and when the actor
  last saw its engaged target. Nothing catches up: remaining recovery, wind-up and actor-owned
  memory are exactly what they were. Motion and displacement are kept as they
  were, so a falling body resumes mid-fall.
- An actor that falls into a frozen region between transitions freezes at the
  tick it enters, with its own stamp. Pins guarantee that happens only where
  no observer can see it.
- Checkpoint validation measures a frozen actor against its stamp rather than
  the current tick.

### Never-built regions and region sources

A game can start without building any region, and without even knowing
most of them. An unbuilt region the game knows has metadata (name and
bounds) and the identities it will hold, and nothing else. Loading it for
the first time builds it:

- `Game::add_unbuilt_region` declares a region with the actors, items and
  doors it will hold. Those identities go into the identity directory, so
  references to them (the objective's item, a character) are checkable, and
  the id allocators move past them.
- A game declares a region only when it's needed: when a transition is
  asked to load a region the game doesn't know, and when a region is built
  whose links lead to regions the game doesn't know. The declaration comes
  from the record store's source (`RecordStore::unbuilt`). A store without
  one fails the transition with `UnknownRegion`, changing nothing. So game
  state, checkpoints and saves hold the regions played and those next to
  them, however large the source.
- `Game::reserve_identities` starts new identities above everything the
  source authored, so identities allocated later (a wizard's, say) never
  collide with those in regions the game hasn't declared.
- A transition that loads an unbuilt region asks its record store to build
  the region's starting record (`RecordStore::build`), then attaches it like
  a detached record, frozen. Attaching checks that the record holds exactly
  the declared identities. `TransitionReport::built` lists the regions built.
- A starting record's actors carry freeze stamps of zero, so a region's time
  starts when it's first active; nothing catches up.
- After building regions, a transition checks the objective, since a
  character may start where it's met, as it would if everything had been
  built at once.
- Run characters and actors awaiting input may be unbuilt or detached; pins
  make an actor awaiting input active before it acts.

For scenario packages, `Package::start` reserves the authored identities,
declares only the regions where the run's characters and client-controlled
actors start and where its objective is, and configures the run; `Package::build_region` builds one region's record. It
builds the region in a scratch game that holds the region and its
neighbours' geometry, so links and entities are checked exactly as building
the whole package checks them, then takes the record with
`Game::into_region_record`. It reads only that region's definition and its
neighbours' walls, so the result doesn't depend on which regions were built
before. Authored identities are fixed by the package, so building lazily
doesn't renumber anything.

A server test builds every checked-in package region by region, for two
seeds and three build orders, and checks that the result equals building
the whole package at once. Another checks that a game's checkpoints encode
exactly the same bytes, at the start and after the same walk, whether the
corridor has 16, 256 or 4,096 halls. The engine parks a client's revision for
an actor only once that actor has left the loaded world; an actor never
loaded is at revision zero.

### Region records and identity

A detached region's record owns everything located in it:

- its share of the world: region metadata, terrain, doors, outgoing links
  with their rotations, physical portals, gravity, chamber extent and place
  hints; links *into* it stay with their source regions;
- the actors anchored there, with their stamps, AI state and navigation;
- its ground items, and the items its actors carry;
- the physics impacts and displacement of those entities.

The world keeps a detached region's metadata, so references into it stay
checkable. Every piece of `World` state is destructured exhaustively when a
region detaches, so new world state can't be added without deciding whether
a record owns it.

World tables sort by region first, so detaching or attaching visits only that
region's entries. Only sight scenes that list the region are invalidated. Each
scene lists every region it entered and every region linked from them, making
that dependency witness exact. See [historical measurements](../development/performance.md#streaming-evidence).

An **identity directory** maps every detached actor, item and door to its
region. Id allocators stay game-wide, so identities are never reused.
Every directory entry names a detached region, and that check needs no record
contents. Attaching a record checks the record itself, and that its actors,
items and doors are exactly the directory's entries for its region, because
a record may come from storage that restoring the game never read.

The **record store** holds records outside the game:

- Detaching allocates a **record identity** from a game-wide counter and
  gives the record to the store. Records never change after they're made, so
  the identity also names the content. Replay reproduces identities because
  the counter is game state.
- A transition reads records only through the store (`RecordStore`), and puts
  new ones there only once the whole transition has succeeded. A store that
  can't provide a record fails the transition with the game unchanged.
- A rewind restores an earlier game whose counter is behind records the
  abandoned future made, and retained boundaries may still refer to them. The
  rewound game must continue the counter (`Game::continue_record_ids`) so
  identities stay unique. The engine preserves this high-water mark across rewind.
- `MemoryRecords` keeps records in memory, for tests and until records are
  stored on disk.

References come in two kinds:

- **Live references** (bodies, pending attacks, carriers, reach) must stay
  inside active or loaded regions, as the pins require.
- **Knowledge references** may point anywhere the world knows about: AI
  memory and visit counts, navigation memory, the objective's anchor and item,
  visited regions, and run characters. These are checked against the
  directory and the detached regions' bounds, not against loaded state.

### Engine streaming

Package games stream; the diagnostic fixtures (the two-room game and the
performance fixture) don't, so their measurements stay comparable.

- **Radii.** A scenario's `streaming` setting gives the portal hops kept
  active and loaded around each reference point that doesn't set its own.
  Packages default to 1 active and 2 loaded. The setting is saved with the
  scenario, so replay applies the same transitions. Pins still add whatever
  the points see and reach, and keep linked regions loaded.
- **Start.** A new game starts with every region unbuilt, gives each run
  character an observing point (or, in a package without combat, the
  selected character), gives one to every actor the package leaves to a
  client (`controller = "external"`), and runs one transition. Only the regions this requires
  are built, so creating a save and replaying it from the start scale with
  the horizon, not the world.
- **Every command** ends with a transition on the candidate game, before its
  rewind boundary and journal record, so replay, checkpoints and rewind all
  see it. Records the transition makes stay with the candidate until the
  command publishes, so a rejected command leaves nothing behind.
- **Growth and release.** A command's transition only adds regions, and
  settles nothing unless `Game::residency_may_grow` says a write may have
  changed a pin: a moved observer or pinned actor, changed geometry or
  reference points, a pending region boundary, a changed hold or relocation
  footprint, or a light that now shines into, or shows an observer, a region
  that isn't resident. Within a command, a light stops time for the host only
  in that last case. Most commands settle nothing. Regions nothing pins
  any more are frozen or detached only when a command's clock crosses a
  multiple of the scenario's `streaming.release_every` (1000 ticks by
  default), which settles every pin from the reference points. A period of 0
  releases after every command. The period is saved with the scenario, so replay
  makes the same transitions.
- **Revisions.** When a transition changes anything, each loaded actor's
  view is compared before and after, and only actors whose view changed get
  a new revision. So an update never discloses a change nobody could see,
  such as a region detaching out of sight. Loaded actors' revisions are
  copied with every command; the rest are parked in a shared map, and move
  across (with a new revision) when their region attaches or detaches.
- **Clients.** A client attached to an actor whose region leaves the loaded
  world (a spectator watching an AI actor, say) gets an unsolicited
  `not_attached` error and is disconnected, as after a rewind removes its
  actor; the command that caused it still succeeds. Actors that clients
  control keep reference points, so this doesn't happen to them.
- **Rewind** continues the record counter (`Game::continue_record_ids`).
- **Wizard operations** load and activate the regions they act on first, so
  a wizard can reach a place nobody has needed yet. A region a wizard adds
  isn't in the package's catalog, so a reference point there keeps just
  that region; pins still follow its links.
- **Validation** of an edited package game checks anchors in loaded regions
  only; regions that aren't loaded can't have been edited.

### Background preloading

The server builds regions and reads region rows on a `region-preload`
thread, one portal hop beyond the loaded regions, so the command that loads
them usually finds them ready:

- After each command publishes, the engine asks for every region one hop
  beyond the loaded ones (including those pins keep loaded) that isn't
  loaded: a build for an unbuilt region, a row read for a detached one whose
  record isn't in memory. Choosing them costs work bounded by the loaded
  regions; the scaling contract counts it.
- A transition takes a prepared result instead of building or reading
  itself. Nothing else changes: a region builds the same way on any thread,
  and records never change once made, so the result is exactly what the
  command would have produced. Attaching still checks the record in full.
- Independent single-region builds and record reads never wait for speculative
  preparation: a command synchronously acquires anything not ready or failed.
  Generation groups are the exception. Demand is prioritized and waits for that
  specific group's prepared result, avoiding duplicate partial group generation.
  Worker startup failure and recovery use the same deterministic synchronous
  generator. See [group preparation and publication](../reference/generation.md#preparation-and-publication).
- Asking again drops prepared results and queued work nobody wants any more,
  so a rewind or a change of direction drops obsolete speculation. The shared
  preparation budget is 32 record equivalents; a nine-region generated floor
  charges nine, and group demand may displace speculative output.
- The preloader reads rows on its own connection, so a read that waits for
  the save worker's commit no longer waits on the command's thread.
- The server turns it on once the game has loaded; replay and recovery run
  without it. Tests check that games play identically with it on, off and
  racing commands, and that every build and read in a walk was prepared.

`CommandProfile.regions_prepared` counts the builds and reads taken ready.
It depends on timing; `regions_built` and `region_records_read` still count
every build and read, whichever thread did it, so they don't.

### Persistence

Lifecycle state (points, frozen regions, stamps, record identities, the
record counter and the directory) is saved as an optional `lifecycle` field
of the checkpoint, and region metadata that isn't loaded as an optional
`absent` field of the world. Both are omitted while empty. Identical
lifecycle states across rewind boundaries are encoded once, the way worlds
are.

- **Record rows.** Each detached region's record is its own row in the
  `regions` table, keyed by its record identity. A row uses the journal's
  frame layout with magic `TORR`, kind 3 and the identity in the sequence
  field, and is capped at 16 MiB. Rows are written once: identities come
  from game state, so a retried checkpoint write produces the same rows
  byte for byte, and a different row under an existing identity fails the
  save closed.
- **Loaded regions** stay inside the checkpoint. The residency set is the
  reference-point horizons plus the full dependency-pin closure. Chains of body,
  action, visibility and border dependencies can expand that closure; configured
  radii are not hard residency ceilings.
- **Writing.** A checkpoint capture carries the records it refers to that
  aren't on disk yet. Its transaction writes them before the checkpoint,
  then deletes every row the new checkpoint doesn't refer to. That's safe
  because identities are never reused: anything the engine refers to is
  either in the latest checkpoint (with its boundaries) or newer than it.
  Crash rollback is unchanged, and the process-death tests cover the new
  `after_regions` and `after_gc` stages.
- **Memory.** Records stay in memory until a committed checkpoint has
  written them; then only a few durable ones stay cached, and records made
  before that capture that it doesn't refer to are dropped.
- **Loading** reads the game-wide state only, and the integrity check covers
  the journal, history and checkpoint tables. Records are read when their
  regions attach, on a separate connection. A row read while the save
  worker is writing pages waits for that commit (rollback-journal mode);
  that only happens when a record has left memory, and the preloader
  usually reads it first, off the command's thread.
- **Checks.** An attached record gets the checks restoring a checkpoint gives
  loaded state: its checksum, its own consistency and its identities against
  the directory, then each actor and item (identities, combat, orientation,
  readiness, motion, navigation), bodies against every loaded body, and the
  game-wide combat and physics checks. A record that can't be read or fails
  them fails that command with a storage error and changes nothing.
- **Package.** Saves pin compiled content and copy each authored compiled input
  they use; see [saves and the package](../reference/scenario-packages.md#saves-and-the-package).
  Artifact-backed saves read unvisited inputs lazily from the immutable compiled
  bundle, never from the original TOML. Development packages without an artifact
  capture all authored compiled inputs once under an aggregate size bound.
  Procedural descriptors are retained compactly, without enumerating their regions.

Per-region in-memory tables, with loaded regions also stored as rows, are
deferred until measurements show the global tables or re-encoding the loaded
horizon per boundary matter.

### Performance

Each command's transition costs work bounded by the loaded actors and
regions, never the whole world:

- the pins computed for a state are reused while settling grows the sets,
  and a transition that changes nothing isn't applied, copied or checked
  again;
- a command's planning settle returns the previous command's settled sets
  when nothing it reads has changed. The witness is the mutation frame since
  that settle (an unchanged world, whose links and overlaps are not reread,
  and no changed actor that held, was held or now holds), the proposed sets,
  every recorded preparation answer, the floor-activation closure's identity,
  and index buckets that read the same: the same regions in each edge map and,
  where an active region reads it, the same actor geometry. A settled
  region's bucket must also keep its actor count, because the settle reports
  that count as work. Edge multiplicities the walk never reads may differ. Reference points and the supplemental relocation,
  trap, light and retrieval closure read clocks and other bodies, so they are
  recomputed and compared each time. Other global changes reach the settle
  only through those or through the index, which rebuilds on any of them.
  Debug builds compare every reuse with a fresh settle;
- within one settle, the requirement walk visits each source region's bucket
  once per role (loaded, then active), and later passes add only the sources
  the sets gained. A pass whose sets shrink starts over;
- each region's required and optional linked regions are built once per
  world, shared by every copy of the game and rebuilt when the world's
  identity changes. The preparation policy filters the optional links at each
  use;
- the supplemental relocation closure visits only actors whose own state can
  add a region: a pending polymorph return, a timed monster-detection
  condition (its expiry is still checked live) or an active preparation whose
  plan is a ray or carries an effect that needs regions. The actor store keeps
  that set as each actor changes. Debug builds compare it with a scan of every
  actor, and assert that a plan outside it requires no region;
- which regions an observer sees comes from the scene cache without copying
  the scene;
- an actor's reach (every region within three steps) comes from its
  region's **exit field**: for each cell near an exit, the steps to the
  nearest cell whose next step leaves the region. It's built once per region
  with the search's own steps, so it's exact however links, rims and walls
  lie, and it's cached under the scene cache's region version tokens. A body
  at least three steps from every exit reaches only its region, which costs
  a lookup per body cell even while it moves. Near exits, the search runs,
  and its result is cached by position;
- lifecycle state, the identity directory (indexed by region, so attaching
  touches only that region's identities) and unloaded actors' revisions are
  shared copy-on-write, so every command's copy of the game stays small;
- building a region reads only it and its neighbours: the package's
  whole-package facts are indexed once per game.

`region_streaming::transition_work_does_not_grow_with_the_world` enforces
this in CI with operation counts: the same walk through 16 and 256 halls
does identical horizon planning, pin, reach, record and build work.

The `streaming-v1` workload compares 16- and 256-hall memory/durable walks.
See the [performance guide](../development/performance.md#streaming-evidence) for its
recipe, historical timings and remaining acquisition costs. Palette support is
owned by the [protocol reference](../reference/protocol.md#palettes-in-the-clients).

### Authoritative first-entry population

A scenario may pin an explicit selected-character role, a bounded population
profile and immutable prepared scope geometry. The role is independent of
connection control and AI ownership. Geometry workers register normalized inputs
only. Registering, preloading, seeing or entering with another actor never rolls
population or consumes actor/item identities. The load closure includes every
member of a reachable unactivated scope without promoting those members to active.

Successful relocation publishes the character's actual entry before evaluating
population. A spatial effect publishes that prefix before applying later effects
in the same resolved batch, so later death cannot allocate a corpse before entry
stock. The batch still owns one ordered resolution event and one transaction.
The initial admitted start is also an entry. Scope/profile/stage
versions and stable identities separate count, content, placement and build
streams from the immutable run seed; mutable rules RNG, worker order and load
time are not inputs. Ordinary item and creature constructors allocate the placed
entities. The sparse ledger records every placed or skipped attempt exactly once,
so returning to an entered floor never restocks or catches up missed spawns.
Protected arrival anchors and the whole actor footprint constrain placement.
Optional actor-choice birth stock is installed as an ordinary carried item in the
same unpublished entry candidate. Its independent policy streams allocate no
identities during preparation, and nested item births join the same birth-tick
physics exclusion as loose population stock. Carried ownership freezes, detaches
and reloads with its carrier through the existing region item records. Public
initial activation also has one outer whole-entry transaction; a failure cannot
leave an earlier stage or actor-plus-pack prefix published.

Forced motion can enter a frozen member while the scheduler advances another
actor's action. Private host execution therefore yields a typed continuation at
that entry tick, after all original entities finish that physics tick, including
when a later collision at that tick is terminal. New actors, loose population
items and collision corpses receive no retroactive birth-tick integration. The
host settles normal horizons at the same tick and resumes the existing scheduler
inside the same candidate. Revisits use the same boundary. Standalone simulation
operations remain settled under their supplied region sets. No partial action,
extra external receipt or pending continuation may reach admission or a checkpoint.

Newborn actor clocks and individual freeze stamps begin at the entry tick, even
when their region was speculatively loaded much earlier. Initial setup attaches
its complete scope, grants the selected character's prepared kit and activates
before normal scheduling. Scenario capabilities can disable voluntary abstract
stairs for non-selected actors while preserving physical portal motion.

Immutable plans, scope values and receipt values use shared copy-on-write
ownership. Ordinary candidate cloning and scope lookup do not traverse the open
domain or past activation decisions. Explicit caps bound prepared geometry,
per-profile attempts, sparse scope retention and retained decisions. These are
operational admission limits, not a last floor or victory condition. Private
journal deltas come directly from the ledger; pinned-source and checkpoint audits
validate their original provenance without requiring origin entities to remain
alive or unmerged. See [persistence](persistence.md) for admission and replay.

### Lifecycle verification

- `crates/simulation/tests/it/region_lifecycle.rs` covers:
  - default and added reference points, and points following carriers and
    detached actors;
  - every pin kind, with rejected transitions leaving the game unchanged;
  - frozen actors not acting, then resuming with their remaining recovery and
    wind-up;
  - a body falling into a frozen region, freezing mid-fall and resuming;
  - detaching, playing on, and reattaching, which gives exactly the same game
    as only freezing, including through a save round trip while detached;
  - checkpoint round trips while frozen and detached, and ordinary saves
    without lifecycle fields.
- Unit tests in `streaming.rs` check that AI memory can't expire while
  frozen; that attaching a record that disagrees with the directory, or a
  record the store can't provide, is rejected with the game unchanged; that
  records reach the store only when a transition succeeds; that record
  identities stay unique across a rewind; and that unbuilt regions build
  from their source, reject a source that loses a declared identity, and
  can't declare an identity already in use.
- `crates/world/tests/it/sight_cache.rs` detaches and reattaches random regions
  of world clones between random views and edits, and checks every cached
  scene against an uncached one. Another test checks which scenes a detach or
  attach invalidates.
- `crates/server/tests/it/region_streaming.rs` plays the checked-in
  `streaming-corridor` package (seven halls) with radii of zero. It checks the regions built at the start,
  detaches regions behind the character, restarts from a checkpoint without
  reading a row, reattaches regions from their rows, and replays the whole
  history from the start. A wizard rewind past a detach, followed by a
  different future, checks that new records never reuse an identity, and a
  wizard teleport reaches a region that was never built. Using
  `streaming-controlled`, an actor a client controls keeps its region in
  play, and a transition leaves an unseeing observer's revision alone.
- `crates/server/tests/it/streaming_websocket.rs` detaches a spectator whose
  actor leaves the loaded world, over real connections, while the player's
  commands keep succeeding.
- `scripts/test_streaming_process.py` plays across detached halls with real
  headless and native ASCII clients: spectators, a crash and restart, a
  reconnect, and a wizard rewind past a detach through the headless client.
- Storage tests kill a real process at every stage of a checkpoint that
  writes region rows, and fail closed, atomically, on a damaged or missing
  row. A save attached to a game that started in memory reads evicted
  records back.
- Storage tests write, retry, reject and collect rows in the checkpoint
  transaction, with failures injected at every stage.
- A server unit test shrinks every checked-in scenario package to what its
  characters' points require, round-trips the checkpoint, and restores
  everything to an identical game. This covers real joins, rotations, physical
  portals, doors and multi-cell bodies.
