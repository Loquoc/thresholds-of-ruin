# Generation recipes and groups

Use this reference when authoring deterministic generated terrain.
[Scenario packages](scenario-packages.md) owns validation, source integrity and
recovery; [region lifecycle](../architecture/streaming.md) owns residency and active time.
There are two generators: independent `rooms` regions and recipe-backed `group`
regions. The examples below are package fragments; the linked fixtures provide
the surrounding manifest, region declarations and validation artifacts.

Generation has three authoring forms: independent `rooms` regions, explicit
bounded generation groups, and compact `grid_chain` families. The family form
stores a descriptor rather than a region document, group entry or index row per
possible address. It currently generates rectangular two-dimensional room grids
with two-cell body clearance. Authored maps retain arbitrary supported 3D geometry
and irregular portal/stair graphs. Neither form is a runtime scripting system.

A generation group owns independently streamed regions. Preparation builds one
complete bounded group; publication installs its ordinary region records in stable
member order. Geometry-only group membership does not extend active/loading
horizons or retain members in memory. A declared first-entry population profile
adds a load-ready requirement for its complete bounded, unactivated scope before
an actor can enter; it adds no active pins. Revisited terrain comes from mutable
saved records, never a fresh generation pass.

## Compact grid-chain families

This manifest fragment defines a hundred groups with four slots each, without
writing four hundred region files. The starting character can use
`expedition/1/start`.

```toml
[generation_recipes.caves]
kind = "grid_rooms"
version = 1
room_width = [4, 10]
room_height = [3, 5]
extra_connections = [0, 2]

[procedural_worlds.expedition]
kind = "grid_chain"
version = 1
grid = [2, 2]
size = [12, 7, 2]
recipe = "caves"
domain = { kind = "finite", count = 100 }
```

`kind` and `version` are explicit contracts. The supported family algorithm is
`grid_chain`, version 1. `grid` gives columns and rows, each from 1 through 8;
slots use row-major order. `size` bounds each region, with width/height 5–32 and
exactly two vertical cells. Room maximum ranges must fit the one-cell slot margin.
An optional `zone` supplies the ordinary region theme/terrain policy. Family IDs
are nonempty, at most 40 bytes, and contain no slash or control characters.

The three domain variants are:

- `finite`: `count` is an explicit positive group count.
- `seeded_finite`: `min` and `max` are positive ordered bounds; a dedicated
  deterministic stream selects a count once for the world's seed.
- `open`: `max_depth` is an explicit operational materialization budget, not a
  generated final floor or a victory condition. The structural address domain
  continues beyond this budget. An operation requiring generation outside the
  budget fails without committing a partial group or silently creating an endpoint.

### Identity blocks

A family requests an identity block and the engine assigns it; authors never
write region numbers for generated regions, and a `base_region` field is
rejected. A finite family requests its maximum possible handle interval; an
open family requests the representable positive `u32` depth interval, times its
slots. Blocks are assigned in family-name order, starting just above every
authored region and plane region, so they never overlap each other or authored
IDs. The assigned block is recorded in the package copy each save keeps, so a
save's table stays authoritative when the package is later edited; assignment
only appends above existing blocks. Reserving a block allocates no region stubs
or entity identities. A generated region's actors, items and doors take the
first identities of the region's own
[identity namespace](../architecture/simulation.md#structured-identities), so the
region block also fixes the entity identities. Integer depth and region-handle arithmetic is checked.

For depth `d` and zero-based slot `s`, the stable handle is
`base + (d - 1) * columns * rows + s`, where `base` is the block's first region. Changing the seed never renumbers a
logical address. `family/1/start` resolves a seed-selected owner and interior
room cell using independent entry streams. Its room is carved around that
reserved cell, guaranteeing a safe entry distinct from the stair endpoints.
Use the logical endpoint rather than assuming the first slot owns the start.

Within a group, reciprocal complete-face boundary joins are derived once from
the grid. A seeded spanning tree connects rooms through orthogonal neighbors;
extra connections add loops. Corridors are one cell wide and two cells high.
Carving preserves the exterior stone boundary. The chain links adjacent groups
through named up/down ports. Port-region selection samples the group's slots;
port-cell selection samples that slot's generated open room cells. Endpoint
positions are distinct from each other and reserved entry cells.

### Connecting authored maps and families

Explicit `stair_pairs` compose handcrafted maps with generated ports:

```toml
[stair_pairs.hub_entry]
upper = "1000/stair"
lower = "expedition/1/up"

[stair_pairs.chamber_exit]
upper = "expedition/last/down"
lower = "1001/stair"
```

Here regions 1000 and 1001 are authored outside the family's reserved interval.
Logical endpoint syntax is `family/depth/port`; `depth` is a positive decimal
integer, or `last` for a finite or seed-selected finite domain. `up` and `down`
resolve to the seeded slot before terrain exists. Both named ports are reserved
on every group, so an otherwise unconnected first or last port can link to an
authored map. `family/1/start` names the independently seeded initial room entry;
its owner is not necessarily the first slot. A declared character may start at
an existing `family/depth/up` or `family/depth/down` port at any materializable
depth. The compiler obtains its final stair cell from that floor's ordinary
generator; it does not create an entry platform, change the stair graph or visit
intermediate floors. `start` remains a depth-1 entry only. Selected characters
and explicitly spawned unselected AI characters determine runtime roots; omitted
alternates do not load their floors.
The default chain already occupies interior downward/upward exits; an explicit
pair cannot assign the same port direction again. There is no last-writer-wins
connection override. The `region/anchor` syntax remains available for anchors
with known ownership; logical references avoid assuming seeded port owners.

Structural connections are merged into the ordinary private streaming graph.
Only the requested group's cells are generated; coordinates of a later port are
resolved through its named anchor after that group publishes. Leaving a generated
group for an authored chamber uses the same traversal and persistence machinery.

Family-domain selection, port-slot selection, room geometry, graph connections,
corridors, stair-cell selection, optional room omissions and dark-room mazes, lighting, secret entrances
and hidden traps use separated deterministic
streams. Family/group identity, seed and relevant normalized parameters participate;
source comments, unrelated catalogs, exploration order and worker timing do not.
Changing population tables does not reroll terrain or stairs.

Structural description, address inversion, neighbors and group-input resolution
are pure bounded queries. The runtime retains the immutable descriptor and looks
up only requested neighborhoods; it never expands the potential world into an
index at startup. Procedural horizon queries have a 16,384-region and 131,072-link work budget,
including roots and shallow leaf layers. Loading horizons do not materialize past
an open family's operational budget; the downward structural connection remains
present, and trying to generate beyond it fails rather than ending the world.
Descriptors and structural topology remain backend-only and are not map disclosure.

Validation checks domain arithmetic, nonoverlapping handles, grid bounds, recipe
fit and input closures statically. It validates every authored region with bounded
initial procedural closures rooted at spawned characters (one representative
first group for families without a spawned root), then samples at most four
depths per family for seeds 0, 1 and 42, repeating generation for equality.
A 4,194,304-cell budget preflights generated-anchor resolution, repeated initial
closures and samples across selected characters and seeds before carving; it limits this work independently of the potential world size. The whole validator additionally preflights a 67,108,864-cell-work budget:
authored volumes include chamber shells, every character selection and repeated
seeded builds; generated-region checks and procedural samples are included. Each
explicit group is generated once per comparison side, not repeatedly per member.
These limits bound validation work before carving or publishing artifacts.
This is structural validation and sampled construction, not exhaustive proof of
all generated worlds or gameplay.

## Independent rooms regions

An independent region file with a `[generate]` table authors only the region's structure:
`id`, `name`, `size`, optional `zone` and `chamber`, its entry `anchors` and its
`portals`. Walls, openings, places, doors, traps, items, actors and gravity overrides
are refused there. The generator fills the region the first time it's built:

```toml
[generate]
generator = "rooms"
version = 2
salt = 0 # optional; omitted means zero
rooms = [3, 6]
stair_anchors = ["up", "down"] # optional generated named endpoints
actors = { archetypes = ["rat"], ai = "wander", count = [1, 3] }
items = { archetypes = ["coin"], count = [2, 4] }
groups = [ # optional creature groups, each placed together
  { archetypes = ["wolf", "wolf", "dire_wolf"], ai = "hunt", count = [3, 5], pack = true, patrol = 4 },
  { archetypes = ["sentry"], ai = "guard", count = [1, 1], patrol = 3 },
]
```

- `rooms` (version 2) keeps a clearing two cells wide
  around every authored anchor, places 1–16 rooms, and joins the anchors and rooms in
  turn with corridors, so every entry reaches every other. Two entries on the
  same row are joined by a straight corridor along it. Actors (up to 64, each
  an archetype from the pool, run by the named AI profile) and items (up to
  64) go on open floor away from the entries.
- Generation uses the game's seed, stable region id, generator name/version,
  explicit `salt`, and normalized semantic parameters. Comments, whitespace,
  table ordering and omitted/default-zero salt do not reroll content. Raw file
  hashes remain mandatory integrity identities for validation and pinned saves.
  Geometry and placement streams use bounds, ordered anchors and room ranges;
  population and loot each use their own pool. Changing one pool cannot reroll
  geometry or the other pool, and build order does not enter any stream.
- Generated stair anchors use an independent stream per name and are placed on
  distinct open floor cells, away from authored anchor cells. Population and
  loot settings do not change stair placement or terrain. Spawned actors/items
  avoid stair cells. Names must be unique and must not shadow authored anchors;
  insufficient floor space is a construction error. Generated names can be used
  by stair pairs and portal destinations, but character starts and objectives
  still require authored anchors. Structural inspection resolves a generated
  anchor's region, not its as-yet-unknown coordinates.
  A generated region may have only generated stair anchors, without fixed entries.
- Open floor outside entry clearings is shuffled deterministically and split
  into alternating actor/item placement lanes. These disjoint lanes keep their
  positions and capacities even when a pool is absent or its count changes.
  Counts are sampled between the authored minimum and the smaller of the
  authored maximum and that lane's capacity. A minimum above capacity is a
  contextual construction error; generation never silently drops below it.
  Validation samples seeds 0, 1 and 42 and does not prove capacity for every
  possible seed.
- Each of up to 16 `groups` places 1–64 creatures together. Its own stream,
  seeded by the geometry and the group's position and settings, picks one
  of the region's rooms, and its members take the free actor-lane cells
  nearest that room's centre (king moves, then lane order). The pool places
  first and the groups follow in order, so a group never moves the pool, the
  loot or an earlier group, and identities run on from the pool's. With
  `pack = true` the members form one [pack](ai.md#home-packs-and-patrols),
  numbered 2³¹ + region × 64 + the group's position, above every authored
  pack number. The first member, the pack's leader, is given a patrol of
  `patrol` points (0, the default, for none, or 2–16): the cell it starts on,
  then up to that many minus one other room centres in the group's stream
  order. A region with fewer rooms gives a shorter loop, and one with no other
  room gives none. The other members follow their leader as a pack does. A
  group without `pack` is several separate creatures that start together.
- Pool, group and item maximums together must fit the region's identity range.
- Its actors and items take identities from a range of 256 fixed
  by its region id, above every authored identity; generated region ids are
  at most 65,536, and a game reserves the whole space. So identities don't
  depend on build order either, and the preloader can build generated regions
  ahead of need.
- Declaring a generated region (see
  [region streaming](../architecture/streaming.md#never-built-regions-and-region-sources))
  runs its generator to learn the identities it will hold. Authored character
  starts remain declared alongside generated inhabitants, so selecting a
  character starting in a generated region works during lazy startup.
- Saves pin compiled generated-region inputs; replay regenerates from those
  immutable inputs rather than reparsing live authoring files.
- The validator checks each generated region at seeds 0, 1 and 42:
  generating it twice gives the same result, and its entries are connected.
  Building the whole package, as validation does, also checks its links.

`scenarios/tests/generated-filler` has two authored halls around two
generated caves.

## Recipe and group declarations

Use the typed `grid_rooms` preset above for ordinary authoring. Optional lighting
uses `lighting = { darkness_roll = 10, darkness_start = 1 }`; a room is dark when
a zero-based roll is below its group depth minus `darkness_start`. The roll divisor
is 1–10,000. Lighting does not change geometry or stair positions.

Explicit bounded groups remain useful for handcrafted layouts and engine fixtures:

```toml
[generation_groups.chamber]
depth = 1
recipe = "caves"
grid = [2, 2]
members = [1, 2, 3, 4]
```

The member list must have exactly `columns * rows` distinct nonzero IDs, and
members must have equal bounds. An omitted explicit-group grid uses the 3×3 preset.
This default does not constrain the generic public group model to nine members.
Explicit members have region sources; compact families do not.

A member uses `[generate]` with `generator = "group"`, `version = 1`, its `group`
name, `rooms = [1, 1]`, declared `boundary_anchors` and `stair_anchors`. The compiler
validates exact reciprocal grid faces, matching membership and recipe identity.
Group geometry is not an arbitrary graph callback.

The compiler lowers `grid_rooms` into private stable stage identities. The strict
low-level fixture representation remains available: recipe version 1 has stone
fill, grid partition, rooms, connected graph, corridors and stairs; version 2 adds
lighting. Recipe version 3 appends optional secret entrances and hidden traps after
any lighting stage. Recipe version 4 requires a room-omission stage immediately
after the six geometry stages, before optional lighting, secrets and traps. Without
that opt-in policy, the existing version 1–3 lowering is unchanged. Recipe version 5
requires one maze stage after optional omissions, then lighting before any secrets
or traps. Without maze policy, version 1–4 lowering is unchanged. Stage order is
fixed by this algorithm, not freely composable. Unique
stage IDs are bounded ASCII alphanumeric/hyphen/underscore names, each stage uses
version 1, room-range bounds are 3–30, and extra-edge ranges are ordered and at most
4. See [recipe validation](../../crates/server/src/generation_recipe.rs).

### Optional room omissions

The typed preset can opt into passage-only slots:

```toml
room_omissions = { count = [0, 3] }
```

This is an authoring example. The live Rogue package selects the more conservative
`room_omissions = { count = [0, 1] }` as provisional activation policy, not calibrated
balance. The strict policy has only `count`, with ordered bounds
`0 <= minimum <= maximum <= 63`. The independent deterministic stage samples
within the declared range and eligible capacity, retaining at least one room.
A minimum exceeding capacity rejects construction rather than silently reducing
the minimum or retrying a seed. Actual nonboundary entry/anchor and stair-owner
slots are protected; structural boundary joins do not protect every slot.

An omitted slot retains its existing corridor network and two-cell body clearance,
not a room interior. Slot/member identities, protected entry/stair coordinates and
the connected all-open route graph remain stable. Omitted rooms are absent from
present-room metadata, so room-only loot and trap placement cannot treat them as
rooms. Omissions do not themselves add mazes, alcoves or population/balance policies.

Absent policy and a realized omission count of zero preserve the exact legacy
geometry and room-only trapdoor landing candidates. With actual omissions, each
slot instead supplies clear walkable landing candidates, excluding walls and
closed secret doors. Secret placement can therefore affect landing selection and
available trap candidates, although the omission and geometry streams remain
independent. Insufficient endpoint or declared trap-minimum capacity rejects the
whole prepared group without partial publication. Prepared metadata and saved
ordinary region records remain the placement and persistence authorities; reopening
does not reroll a realized floor from live authoring sources.

### Optional dark-room mazes

The optional strict `maze_rooms` record has one required unsigned field, `one_in`,
in the range 1–10,000. It requires an explicit `lighting` policy. No value is a
default. The live Rogue package explicitly selects `maze_rooms = { one_in = 15 }`.
This provisional activation frequency follows the historical reference without
claiming calibrated balance or exact layout parity.

The existing darkness draw runs exactly once on its unchanged stream. Only present
dark rooms not reserved for ordinary trap capacity receive one independently keyed
maze trial. Before those trials, the generator reserves enough ordinary rooms for
the entire authored trap **maximum**, not merely its minimum. Each room's guaranteed
capacity is its floor cells minus distinct actual nonboundary entry/stair cells,
then minus the maximum per-slot trapdoor landing count (clamped at zero). Lit rooms
count first; a bounded independently shuffled set of dark rooms supplies any remaining
capacity. Insufficient total guaranteed capacity rejects the new policy without
rerolls or count reduction, even if favorable landing positions might have fit.

A feasible policy with no realized maze preserves the complete old output exactly,
including lighting, secrets, traps, landings and room metadata. When a maze realizes,
all possible per-slot trapdoor landing ordinals are reserved from baseline open
floor before carving or secret placement, including omitted and maze slots.
Landing capacity failure rejects the entire preparation. The original rectangles,
corridors, sampled entry/stair coordinates and reciprocal ports remain authoritative.

Each selected rectangle receives a bounded iterative depth-first lattice maze and
deterministic connectors to its mandatory corridor, entry/stair and landing cells.
Both body heights remain clear along the connected floor. Connectors may introduce
loops: this is a connected labyrinth, not a perfect-tree-maze guarantee. Mandatory
points may consume all potential maze walls in a very small room. No alcoves or
floor outside the original rectangle are added. Omitted rooms remain absent; each
present room retains its slot ID and metadata containing **every actual open cell**
inside its original rectangle, including corridor and connector cells.

Secrets remain outside room interiors and cannot close a reserved landing. Ground
traps use only retained ordinary-room floor; an independent final capacity check
requires the full authored maximum before sampling the unchanged count range.
Room-scoped loot and population use the actual walkable metadata, with their existing
minimum-capacity rejection and atomic publication rules. Physical occlusion, carried
light, observer knowledge and AI are unchanged: there is no whole-room revelation.

The shared capability has behavioral, current-writer/certificate and actual-process
coverage in the [merged maze batch](https://github.com/KCall360/thresholds-of-ruin/pull/186),
which completed Windows/Linux debug and release CI. Those are historical mechanism
results, not fresh qualification of the live activation policy. Enabling omissions
and mazes changes realized geometry and legal placement candidates; unchanged stage
streams do not promise seed-identical floors. Numerical calibration remains open.

### Secret entrances and hidden traps

These optional `grid_rooms` fields add independent feature stages:

```toml
secret_entrances = { chance_per_mille = 250, maximum = 2, dc = 12 }
hidden_traps = { count = [1, 2], dc = 12, rust_slot = "body_armor", rust_amount = 1, sleep_condition = "rogue.sleep", sleep_duration = 200 }
```

A sleeping-gas duration can be a fixed tick count or an inclusive range such as
`sleep_duration = { ticks = [400, 600] }`. Each unresisted exposure rolls a fresh duration in
individual actor-active ticks, regardless of the affected actor’s turn length.

This example uses a fixed trap-count range. For a depth-based roll, add
`depth_roll = { chance_denominator = 10, count_divisor = 4 }` to `hidden_traps`.
A floor rolls traps with probability `min(depth, chance_denominator) / chance_denominator`.
On success, add a uniform integer from zero through
`max(1, floor(depth / count_divisor)) - 1` to the lower count bound, then cap
the result at the upper bound. Optional `landing_slots` controls how many
trapdoor destination anchors each region reserves and reuses. When trapdoors
share an anchor, the first to open takes it and later ones open over the nearest
free square of the same room. `chance_per_mille` is 0–1,000, secret `maximum` and
trap count bounds are 0–64, and discovery DCs are 0–100. Rust amount is 1–100;
sleep duration is 1–1,000,000 actor-active ticks. Referenced slots and conditions
must exist in the pinned rules; sleeping-gas conditions must be timed,
block voluntary actions and pause preparation.

Secrets select one-cell-wide corridor mouths immediately outside room interiors.
Each is a real full-height, initially closed opaque barrier: undiscovered observers
see wall, not an open doorway with a hidden label. Ordinary room entrances remain
doorless. A lit room illuminates the face of a closed secret entrance facing
the room. The reverse face stays dark in an unlit corridor. Discovery is actor-owned; opening changes the one shared physical world.
The all-open required-route graph is validated against the unchanged connected
carving. There is no promise of an always-visible alternate route, and this stage
does not itself omit rooms or add mazes; those are separate optional stages.

Traps select room-interior floor cells, avoiding reserved entry/stair anchors.
They do not overlap secret mouths. Their placements and family draws are
independent of the secret stage, and neither stage changes prior geometry,
stairs, lighting rolls or population random streams. Trap count samples within
its bounds and available cells; a minimum exceeding capacity fails construction.
Each trap independently selects rust or sleeping gas. Finding presence does not
disarm it or disclose its family; examination and perceptible activation are
separate simulation rules.

Generated doors take the first identities of their region's own namespace.
Generated traps occupy checked, disjoint region ranges above all authored trap
IDs; the complete descriptor domain is reserved without materializing floors. Group publication may refine
only an untouched unbuilt region's feature identities, atomically checking all
members and rejecting aliases. Metadata travels with ordinary region records,
so replay and source-free reopening retain the same entrances and traps.

## Present-room item population

Room geometry exposes the present generated rooms to the separate once-only
entry population transaction. A `room_items` stage can make one explicit chance
decision per present room and create one ordinary finite stack with a checked
quantity expression. It does not reroll room carving or assign loot to an omitted
slot. Its decisions and births use the population ledger, not speculative
geometry preparation or a new respawn clock.

Rogue appends a 50% per-present-room Gold stage after the existing population and
supplies. Its independent stage streams preserve the ordering and random domains
of the older actor, bandage, ration and restore-strength stages. Returning to a
floor, preloading, ascending or restarting cannot replenish its Gold. Exact
schema and recovery ownership live in
[first-entry population](scenario-packages.md#first-entry-population); quantity
bounds live in [items](items.md#quantity-expressions). This addition does not
change the unique retrieval objective or claim unchanged geometry was revalidated
for every possible seed. See [status](../status.md) for current qualification.

## Preparation and publication

The ordinary preparation horizon requests a group when any member enters it.
One worker deduplicates requests and prioritizes demand. The 32-record preparation
budget charges the actual member count per group, together with a bounded cell-work
budget. Oversized groups use deterministic synchronous demand instead of exceeding
the retained preparation budget. Obsolete speculative results are dropped;
demand can displace speculation. A demand waits for its specific result. Worker
startup failure and recovery use the same deterministic synchronous generator.

Prepared output remains speculative until a member enters the actual loading
horizon at a candidate transition. All validated records in that group publish together.
Generated records and exact source dependencies persist in the journal transaction,
including transactions without a checkpoint. Ordinary lifecycle records are the
only terrain state; there is no original generated-terrain store.

The compiler, runtime catalog, persistence identity lookup and preparation costs
share a pure `FamilyCatalog` for logical endpoint parsing, address ownership,
seed-dependent bounds and structural connections. It borrows immutable descriptors
and retains no generated metadata cache.

### Operational availability and pins

The server exposes only a pure source-availability decision to the simulation's
existing record store. Ordinary stores allow preparation. A source may defer an
unresolved named-stair destination that it cannot materialize within its immutable
operational budget. The structural stair remains present, and its destination
stays declared but unbuilt. Waiting, moving around the current group and returning
to already available groups remain valid; an attempted unavailable descent cannot
partially publish terrain or advance the failed action.

This policy does not relax body, live-target, sight, reach, physical-passage,
coordinate-resolved stair or explicitly requested destination requirements. Those
remain mandatory, even when the source says it cannot prepare new content. Missing
required records fail the candidate transition. The policy contains no procedural
family logic in simulation, performs no I/O and mutates no caches or state.

## Named stair destinations

Version 1 composes authored regions and procedural families through explicit
`stair_pairs` declarations. Authored physical `portals` may connect arbitrary
authored regions, but cannot target a procedural family, including through its
numeric handles. The compiler rejects that unsupported combination and directs
authors to named stair pairs. Synthesized physical joins inside each grid group
remain part of its deterministic generator.

A group-generated stair stores its destination region and anchor name. It is
visible and contributes its structural edge before destination coordinates exist.
Preparing an explicit group reads only its own member sources. A descriptor group
uses its pinned descriptor and recipe. Neither path carves the next group.

Publication of the destination floor registers its immutable named anchor
coordinates. Movement resolves the logical reference through that structural
directory, while ordinary body clearance, occupancy, and movement timing decide
whether traversal succeeds. Undisclosed destination terrain remains private.
Coordinates survive region detachment, so resolving a destination does not require
rewriting, attaching, or retaining the source floor. The source's named link travels
with its ordinary region record.

The [Rogue starter package](../../scenarios/rogue-exploration/scenario.toml)
selects an open domain, a 3×3 grid of 26×7×2 regions, and depth-dependent room
lighting. Its single descriptor replaces per-floor groups, region stubs and
authored descent pairs. Initial entry and stair owners/cells vary with the seed;
descent continues beyond depth 26. The operational limit of 1,000,000 floors is
an execution budget, not a terminal floor or a victory condition. No unvisited
floor geometry is generated to establish that limit. This open geometry domain
does not bypass actor construction capacity. For example, J reaches 256 actual HD
at birth depth 267 and requires 257 at 268, atomically refusing the entire entry.
V can fit through birth depth 274; both recipes exceed capacity at 275. These are
recipe examples, not a safe-depth guarantee for the complete roster. Treasure
actors use effective birth depth one higher than floor depth and therefore reach
the same limits one floor earlier. No truncated build, replacement draw or partial
population is published; widening deep builds and storage remains unfinished.

These choices are scenario data, not requirements of the generic family API.
The [accepted adaptation](../plans/rogue.md#adaptation-decisions) deliberately
retains persistent floors and paired return stairs; Rogue itself regenerates
floors and chooses arrivals independently of the stair cell. The package
authors four ordinary weighted actor attempts from all 26 depth-selected species,
racial growth after depth 26 and finite carried stock, followed by finite supply
and item stages. Supplemental stock and rare treasure rooms add content after the
existing stages. These entry-time decisions are separate from geometry preparation;
see [floor activation](scenario-packages.md#first-entry-population) and the
[Rogue play guide](../play/rogue.md). Calibrated depth pressure and complete-run
survival acceptance remain unfinished. The Amulet and intentional surface escape
are implemented; depth 26 starts Amulet eligibility while it is not carried and
does not end descent.

## Verification and diagnostics

Generation validates connected carving, a solid exterior, reciprocal face mappings,
and two-cell clearance before accepting a floor. Tests cover independent region
eviction with terrain edits, journal-only and checkpoint recovery, explicit
first/interior/terminal groups and compact open-domain boundaries, generation
rewind within the ordinary retained window, and
authored entrances linked to generated anchors. Actual clients exercise headless
exploration, adventure text, native ASCII stairs, spectators, and reconnects.
Synchronous demand, settled preparation, and racing preparation produce identical
observations, lifecycle membership, and saved region rows, with journal-only and
per-command checkpoint saves. Player and spectator process responses keep
generation metadata and undisclosed floor identifiers private.

Run `cargo run -p tor-server --release --example rogue_bench -- 5` for JSONL
diagnostics. Workload `rogue-descriptor-v2` measures pure generation at sampled
depths 1 through 26 of the open `dungeon` family, independently of its operational
depth limit. These are finite benchmark samples, not a terminal floor count.
Membership, chart dimensions, and actual start/down locations come from the
seeded descriptor and generated anchors. It then measures the same
first-floor expedition with synchronous demand, settled background preparation,
and racing background preparation, each in memory and with durable storage.
Acquisition profiles separate group waiting and synchronous generation inside the
ordinary transition timing. A committed group costs its actual member count in records; the
preparation budget remains 32 record equivalents. Residency follows ordinary
horizons and pins, including both ends of a stair. Residency counters include
finite authored regions and only actually declared or
materialized family regions, without enumerating unvisited open-domain potential
or reporting it as an unbuilt count.
Timing samples are diagnostic; the report validator and process test enforce
completeness and work-count bounds.

The workload reports initial materialized groups separately from groups committed
during movement. Radius-zero horizons still honor sight, reach, and linked-landing
pins: reach three plus one loaded landing allows at most three initial groups and
four groups (36 records) over this first-floor-to-second-floor route. Each command
must conserve initial plus newly committed groups, and every expedition must show
actual detachment. The five default seeds currently materialize two groups in
total; seed 45 already needs both at startup. Those observed counts are not a
universal bound for other seeds.

Durable flush barriers include queued journal and region-row persistence and
must be reported separately from expedition commands. Short flush distributions
have not resolved the existing save-tail findings. Historical lighting/range
results and their workload boundaries are retained in
[performance evidence](../development/performance.md). They are diagnostics, not a
matched prior-version speedup or proof of an accepted performance target.

Implementation and coverage: [recipe compiler](../../crates/server/src/generation_recipe.rs),
[group integration tests](../../crates/server/tests/it/generation_groups.rs) and the
[Rogue benchmark](../../crates/server/examples/rogue_bench.rs). See
[project status](../status.md) for acceptance and remaining Rogue scope.
