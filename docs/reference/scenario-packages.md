# Authored scenario packages

A scenario package is ordinary TOML content checked by an explicit offline validator.
Packages work in normal games and with `--wizard`; authoring does not execute
wizard commands. Packages target the current ruleset, and older prerelease saves
are rejected without migration.
Rules documents, ability definitions and item archetypes use named records,
including their public tool-facing DTOs; positional arrays are not aliases.
Documented optional authoring fields retain their omission defaults.

## Author and run

The default game is `scenarios/first-dungeon`; `scenarios/two-room` is a minimal
example, `scenarios/mob-arena` is a three-HD two-team creature arena, and
`scenarios/tests/` holds the test fixtures. A package directory contains
`scenario.toml`, its rules import/override TOML file (normally `rules.toml`), one file
per authored region in `regions/` (named `<region id>.toml`), optional catalog
modules and procedural descriptors. A purely procedural package needs no region
files. Validation generates `index.json`, `validation.json` and immutable compiled
inputs under `.compiled/`.
Paths must stay inside that directory, including symlink resolution. The
manifest and rules file are each bounded to 8 MiB, each region file to 1 MiB,
and a package to 65,536 authored regions and 64 MiB of authored region source.
Module source, compiled metadata, procedural address spaces and validation work
have separate bounded contracts; the region-file count is not a procedural world
size limit.

Run from the repository root after completing [development setup](../development/setup.md),
and use a fresh save path for a new scenario or seed:

```sh
cargo run -p tor-server --bin tor-scenario -- validate scenarios/two-room
cargo run -p tor-server --bin tor-server -- --scenario scenarios/two-room --seed 42 --save saves/new.db
```

Set the usual server authentication token first. Omitting `--scenario` selects
`scenarios/first-dungeon`. `--character <numeric-id>` selects a starting character;
omitting it uses `default_character`. Connect the client using `--actor <id>`.
`--regions` retains the independently versioned diagnostic workload and conflicts
with `--scenario`. Existing saves own their inputs; scenario and seed arguments
don't replace them. See [saves and the package](#saves-and-the-package) for when
resuming needs the package directory.

Run validation after **every source edit**, including comments. Validation
writes the region index and binds SHA-256 hashes of the manifest, authored rules
source, shared import dependencies and index (which holds each region file's hash), the normalized model,
exact ruleset and
validator identity, and recorded coverage. Versions are
author-controlled `major.minor`; changing a hash does not require a version bump.
Manifest, rules and region source hashes normalize CRLF to LF automatically, so
validation on Windows survives an LF checkout and vice versa. Other source edits,
including comments, still require validation. Generated TOML uses LF; source byte
limits apply before normalization, and validation does not rewrite authored text.
Validator failures produce a nonzero exit status and JSON diagnostics on stderr.
Reference errors identify their authored declaration and, when its original
source still matches, the exact line and column of the failing value. This
includes numeric carrier/item references and individual generator/identity array
entries. Comments, repeated values and escaped strings do not redirect a
location. Missing, changed or ambiguous source retains the semantic error and
declaration context without guessed coordinates. Validation does not rewrite a
rejected package.
Stale/missing validation is refused by default: an edited manifest when the
package loads, and an edited region file when its region is first built, since
a validated game reads a region file only then. `--allow-unvalidated` reads and
indexes every region file afresh instead. It prints a
warning and permits structurally valid development input. It does not enable
wizard access or permit unavailable mechanics. Invalid geometry is always rejected.

### Understone Passage

In the 3D **New game** menu choose `understone-passage`, or pass
`--scenario scenarios/understone-passage` to the server. From Spring Gallery,
walk east through the open gate into Cinder Tube. The staircase farther east
leads down to the Old Cistern. Text's `look` and ASCII's terrain inspection
describe details on illuminated faces. The same disclosed marks shape the 3D
surface.

Set `biome` on a zone — or on a sub-region `[[areas]]` box inside a region file — to reuse one of the built-in recipes.

| Recipe | Visible character |
| --- | --- |
| `cave.glacier` | Glacial blue ice curtains, rime frost, hanging icicles and cyan ice spires |
| `cave.limestone` | Pale flowstone curtains, mineral bands and tapered calcite deposits on the floor and overhead |
| `cave.sandstone` | Layered red sandstone ledges, ochre mineral bands and wind-rippled sand drifts |
| `crypt.granite` | Speckled granite stonework with creeping roots, clinging moss mats, panels and coffers |
| `dungeon.ancient_blocks` | Worn ashlar in broad courses, occasional carved spirals and panels, incised slabs and coffers |
| `dungeon.threshold_ruin` | Weathered slate ashlar with carved star lozenges, recessed sentinel niches, fractured slabs, coffers and violet amethyst clusters |
| `forge.ironworks` | Riveted dark iron wall plates, rust and verdigris streaks, recessed floor grating and beam coffers |
| `tube.volcanic` | Fractured basalt columns, frozen drips, ropy floor ridges, ash and iron stains on cooled stone |

A region file may also declare non-overlapping `[[areas]]` entries (`id`, `min`, `max`, and optional `biome`, `atmosphere`, `decoration_overrides`) to give individual rooms or alcoves within a single region their own biome or atmosphere. Resolution follows `world -> zone -> area` precedence, and an exposed wall face bordering an open cell with a different resolved style inherits that facing style via `FaceOverrideView.style` unless an explicit or carved surface override already covers that face.

Face decorations use a cell's disclosed identity, the face and its recipe.
They leave the traversable cells, door state and stair connection in the
scenario's control. See the [package](../../scenarios/understone-passage/scenario.toml)
for the zone declarations and paired stair.

### Rogue geology and material contacts

Rogue chooses a floor material from depth-weighted tables in its
[region dressing script](../../scenarios/rogue/scripts/biomes.luau). These built-in
presets are also available to authored zones and areas.

| Preset | Character | Distinctive contact |
| --- | --- | --- |
| `cavern.watercourse` | Scoured limestone shelves, shingle and a polished bed | A sewer outfall exposes broken brick lips above the gravel |
| `civic.root_choked` | Roots descend across split courses and spread through leaf litter | Roots pry apart the joints of civic stone |
| `cavern.geode` | Chalcedony rings surround pockets of quartz and violet crystal | Pick marks in a mine expose the banded lining |
| `workings.collapse` | Sheared shale beds and fans of angular scree | Fractured plates bury worked mine ledges |
| `cavern.geothermal` | Sulfur rims and mineral terraces enclose dark vents | Scalloped ice thins around warm sinter |
| `ruin.megalith` | Weathered grey uprights carry long capstones above broad paving slabs | Red sandstone shelves and drifts gather around the standing stones |

Megalith halls can surface at depths 3–6 and recur at depths 12–24. Their
wings meet sandstone, ancient ashlar, or catacombs. Glacier, clay warrens,
and root-choked ruins can also meet megalith halls from either side. Fractured
ice rides over the flags, clay banks against their edges, and roots fork across
the joints. At the far side of a wing transition the lightest blend tapers
into patches of the room’s original material.

Rogue places a geode in a single small pocket of mine rock, limestone, or basalt.
A pocket spans nine to eleven floor cells including its rind. Two adjoining
cells hold the richest crystal exposure. The surrounding host separates the
pocket from neighboring biomes.

A secondary watercourse winds through three region slots. Its wet bed and
lighter banks follow a common floor-space curve across the boundaries.
The stream and vents are dressing for traversable terrain. Creature encounters,
movement costs and damage continue to use the scenario's gameplay rules.

## Source resolution and catalog modules

`tor-scenario inspect <directory>` resolves the authoring source closure and
prints the merged manifest, declaration provenance, and raw source hashes as
JSON. `tor-scenario check <directory>` runs the same proof as validation without
writing certificates or changing any package files. `validate` additionally
publishes the certified output. All three use the server's Rust compiler.
`tor-scenario resolve-rules` reads bounded rules TOML from standard input and
returns the effective TOML, parsed document and dependency hashes as JSON; arena
Python tools call this interface rather than implementing a second resolver.

A manifest may declare `modules = ["catalog/creatures.toml", "catalog/items.toml"]`.
Each module is a strict TOML document with a `namespace`, and any of `creatures`
(species/templates), typed `actors` and `items` catalogs, `archetypes`, `ai_profiles`, `appearance_pools`, or
`generation_recipes`, `generation_groups`, `stair_pairs` and `procedural_worlds`.
Topology modules use the same explicit namespaces and duplicate rejection as
content modules; they retain compact descriptors rather than expanding regions.
Other keys, nested imports, scripts and network
resolution are rejected. For example:

```toml
namespace = "expedition"

[items."expedition.token"]
name = "copper token"
```

Use the complete ID (`expedition.token`) in references. Module IDs must begin
with their namespace and a dot; qualification never rewrites references or
implicitly opts content into a generator. Dotted namespace components use
lowercase ASCII letters, digits, underscores and hyphens. Namespaces may be
shared by multiple files, but duplicate IDs within a catalog are errors, including
collisions with root-manifest declarations. There is no last-writer-wins merge
or inheritance. Authored ordering of independent module includes does not change
the resolved catalogs, which have deterministic key ordering.

Includes must name distinct package-local TOML files, cannot traverse parent
paths or use symlinks, and cannot refer to the root manifest or region files.
A source closure allows at most 64 module files, 8 MiB per file and 32 MiB total
including the manifest. Item recipe expansion has a separate 32 MiB allowance
shared by the manifest and every module. Each recipe counts one serialized
copy of its referenced definition, even when several recipes share it.
Resolved rules and manifest metadata must also fit the
compiled snapshot metadata budget (960 KiB); raw source limits do not override
that checked save-frame budget. Every module is part of the raw integrity closure, so a
comment edit requires recertification. Resolved manifests contain their merged
catalogs and no live include directives; saved content does not reread modules.
Parser errors name the actual module. Inspection identifies each declaration's
source; semantic errors retain their declaration without inventing coordinates
in the generated merged text.

Ordinary generated maps should use the versioned named preset:

```toml
[generation_recipes.floor]
kind = "grid_rooms"
version = 1
room_width = [5, 10]
room_height = [3, 5]
extra_connections = [0, 2]
```

The compiler lowers this preset to private, stable stage identities. The explicit
low-level recipe form remains available for advanced engine fixtures; its stage
order is fixed by the algorithm contract. It is not a freely composable pipeline.
See [generation](generation.md) for capabilities and constraints.

Arena parameter targets use stable catalog IDs (for example
`["resources", "mana", "recovery_period"]`) and numeric actor/character IDs,
not positions in those arrays. Positional indexing remains only inside
non-identity arrays such as ordered effects. See the
[arena guide](../development/arena.md) for the versioned edit contract.

Use `actors` for reusable actor definitions and `items` for reusable item
definitions. These root/module tables are catalogs, distinct from region files'
concrete `actors` and `items` arrays. Both compile to the existing shared
archetype identities; region instances still reference them through `archetype`.
An actor definition accepts `creature`, `anatomy`, `body`, `turn_ticks` and
`asset`. Actor names belong to `creature.name`; a standalone actor `name` field
is rejected because the current engine has no anatomy-only naming mechanism. An item definition accepts `name`, `class`, `equipment`,
`consumable`, `readable`, `device`, `edible`, `supply`, `magical`, `currency`,
`identity`, `appearance_pool`, `forms`, `stackable`, `properties` and `asset`.
A supply names a rules-defined finite-cost capability; declaring it alone does
not grant an eating or drinking action.
Irrelevant fields are rejected: an actor cannot declare item stacking or
consumable effects, and an item cannot declare actor anatomy or turn duration.
Reading and device use are explicit capabilities independent of physical class.
A readable authors exactly one of a nonempty immediate `effects` list or an
`identify` physical class, such as `potion`, `scroll` or `wand`. A device authors
an `ability` reference and `initial_charges = { minimum = 3, maximum = 7 }`;
its range is bounded to `u16`, permits zero for empty fixtures, and must be ordered.
Devices are single non-stackable instances. Their ability must be a strict
single-strike directional ray or checkless non-hostile self ability, with no
resource, finite-supply or cooldown cost;
item ownership supplies invocation authority without permanently granting it.
Initial charges are sampled once when each instance is created, while remaining
charges are mutable state and never part of the archetype or appearance mapping.
Consumable and readable capabilities cannot be combined with equipment or devices.
The narrow exception is a nonstackable charged device with ordinary weapon-slot
melee equipment: it has no projectile, launcher, thrown profile, light, edible,
supply or currency capability. Zap and melee retain separate payments and effects.

An item may declare `forms`, a list of 2–16 distinct named physical alternatives.
Each has exactly `name`, `appearance_pool` and `equipment`; identity and all other
capabilities remain on the common archetype. Every alternative is validated,
including pool existence, uniform public affordances and enough distinct labels.
The saved run seed and stable identity choose one form, independently of gameplay
RNG and instance creation order. All instances/aliases of that identity use it;
aliases must declare the same form policy. Appearance labels are then shuffled
among only the identities assigned each pool. Catalog cosmetics include all
possible pools without disclosing which form an actual hidden identity received.
Retained content stores the full policy explicitly; lazy population and source-free
restoration reconstruct the same chosen physical definition. Empty authoring forms
mean no alternatives; saved records always contain the explicit list.

Consumables and effect-bearing readables author `discovery = "self_effect"`,
`"on_use"` or `"never"`; author omission defaults to `self_effect`. Identification
readables require `on_use`. Devices allow `on_use` or `never`. Source
conveniences do not weaken the canonical content/save schema, which records all
capability fields and discovery policies explicitly. A readable may omit its
unused `effects` or `identify` source field. Canonical content requires the exact
empty list and nullable identify field. Appearance pools must agree on physical
class and exposed Drink/Read/Zap/Eat affordances, never on hidden effect identity.
`apply_condition_for_turns` uses a bounded fixed/rolled duration measured in the
user's actor turns, frozen once at effect preparation; `remove_condition` cures
one named active condition. `heal_per_hit_die` rolls one declared-sided die per
current Hit Die, plus its declared bonus. It requires an explicit `overflow`
policy: `none`, `improve_earliest_hit_die` or `improve_earliest_hit_dice_by_excess`.
The single-credit policy improves the earliest
eligible active owned Hit Die by one only when rolled healing strictly exceeds
current injury, bounded by that row's original acquisition-time die maximum.
The excess-based policy allows a second unit only when excess exceeds the
captured HD count plus one, retaining an exact prefix of at most two eligible
unit improvements. See [shared effect rules](creature-rules.md#abilities-and-effects).
These are shared effects, not item-name branches.

Duplicate IDs across `actors`, `items` and the low-level `archetypes` catalog
are errors. The broad low-level catalog remains available for advanced fixtures.

Semantic errors identify the owning module and declaration. Reference spans use
the original field/table shape, including typed catalogs, only after the source
hash matches the resolved closure. If source has changed or disappeared, errors
retain filename and declaration without guessed coordinates. Inspection exposes
both source-view and compiled declaration provenance.

### Species appearance

A species' `gender_choices` is a nonempty list of distinct `"male"`, `"female"`,
and/or `"neither"` values. The server chooses from it using a separate seeded
draw at creation; the order in the list is immaterial. A singleton fixes the
choice, as with female Rogue nymphs and medusae or genderless flytraps. The
choice is not inferred from the model, species name, or combat attributes.
An omitted field in older content means no authored choice, distinct from
`["neither"]`. Validate the package again after editing a species.

### Mixed authored and procedural example

The [first dungeon](../../scenarios/first-dungeon/scenario.toml) demonstrates
separate strict [actor](../../scenarios/first-dungeon/catalog/actors.toml) and
[item](../../scenarios/first-dungeon/catalog/items.toml) catalogs. The
[mob arena](../../scenarios/mob-arena/scenario.toml) keeps scenario-specific
species and character choices in its root and imports reusable actor definitions.
Modules do not implicitly qualify references: those actors explicitly reference
the root species IDs.

An authored entrance and a generated chain can share one package. Add a topology
module to the root's explicit module list. For an authored region `1` with a
traversable anchor named `descent`, a `worlds/caves.toml` fragment can contain:

```toml
namespace = "caves"

[generation_recipes."caves.rooms"]
kind = "grid_rooms"
version = 1
room_width = [4, 6]
room_height = [3, 5]
extra_connections = [0, 1]

[procedural_worlds."caves.depths"]
kind = "grid_chain"
version = 1
grid = [1, 1]
size = [12, 10, 2]
recipe = "caves.rooms"
domain = { kind = "seeded_finite", min = 2, max = 6 }

[stair_pairs."caves.entry"]
upper = "1/descent"
lower = "caves.depths/1/up"
```

This declares two to six seed-selected floors without region stub files. The
engine assigns the family's identity block (see
[generation](generation.md#identity-blocks)); authored references to generated
regions use logical addresses such as `caves.depths/1/up`, never numbers. The ordinary typed stair pair joins the authored anchor to a named
generated port; coordinates are selected when its generation unit materializes.
The finite domain is a world-generation choice, not an implicit objective.
Run `check` for the complete package before publishing its validation output.

## Format

The read-only `tor-scenario horizon <directory> <region-id> <portal-hops>` command
inspects a structural preload neighborhood without constructing gameplay state.
See [region streaming foundations](../architecture/streaming.md) for its output and limits.

The manifest declares the [current `format`](../status.md), `id`, `version`, `ruleset`,
`default_character`, and `characters`. Older formats are refused at the shared
admission boundary for authored, compiled and saved package metadata. Current
semantic hashes or validator evidence cannot bypass header validation.
The optional fields include `themes`, `zones`, `archetypes`, `appearance_pools`,
`creatures`, `factions`, `relations`, `liveries`, `ai_profiles`, `arena`, `scripting`, `assets`, `terrain`,
`generation_recipes`, `generation_groups`, `procedural_worlds`, `stair_pairs`,
`capabilities`, `floor_activation` and `spatial_scopes`. These organize content,
run policy and structural generation; unknown fields are rejected. This is a
navigation guide rather than a duplicate schema: [Manifest](../../crates/server/src/scenario_package.rs)
and the complete [first-dungeon](../../scenarios/first-dungeon/scenario.toml) and
[rogue-exploration](../../scenarios/rogue-exploration/scenario.toml) packages define
working examples. Zone theme pools replace world defaults;
omitting a zone pool inherits the world pool. An empty pool deliberately replaces
it with no themes. These are content identifiers, not client asset disclosures.

Each region file holds one region's fields at its top level. Regions have stable positive numeric `id`,
`name`, `size = [width, depth, height]`, and optional `chamber`, `zone`,
`anchors`, `walls`, `openings`, `places`, `portals`, `doors`, `traps`, `items`, and `actors`.
All positions are region-local integer `[x, y, z]` triples. Chambers add a finite
stone shell. Walls/openings explicitly alter cells. Named anchors are single-cell
authoring references such as `1/start`; they are separate from disclosed place
hints. A place hint is a position, or a position with the name the character
learns on seeing it: `places = [[3,2,0], { at = [5,1,0], name = "Threshold" }]`.
Names follow the [place name](movement.md) rules. A hint has no extent,
room membership or prescribed presentation. It is independent of storage regions
and may coexist with objects and actors. Making a cell solid retains its authored
hint but suppresses disclosure until the cell becomes visible again. Terrain edits
do not automatically infer new hints. Clients can derive places without hints;
a visible hint is never proof that the surrounding area has been explored.

Outgoing portals specify `at`, cardinal/vertical `direction`, destination anchor
`to`, and optional `turns`, `width`, `height` (defaults 0, 1, 1). Reverse portals
are explicit. Physical portal declarations connect authored regions; targeting a
procedural family is rejected in version 1. Use `stair_pairs` for authored/generated
composition. Validation constructs authored geometry and bounded procedural samples
before checking their supported connections.

### Canonical room and passage metadata

An optional root `spatial_scopes` map describes authored room membership independently
of storage regions, population and lighting. Omission is legal; `null`, duplicate
keys, unknown fields and positional object encodings are rejected. Each scope has
all four fields: `members`, `rooms`, `passages`, and `doorways`. For an otherwise
valid open 7×5×2 chamber in region 1:

```toml
[spatial_scopes.study]
members = [1]
rooms = { "1" = [{ region = 1, min = [0, 0, 0], max = [6, 4, 1] }] }
passages = []
doorways = []
```

Room keys are numeric IDs local to the scope; each value is a union of inclusive
3D boxes `{ region, min, max }`. Passage rows are inclusive x-runs
`{ region, z, y, first_x, last_x }`. Doorway rows have those same fields plus
`room`. Members are unique authored region IDs, canonicalized into sorted order. A declared member region has one primary
scope, and every traversable member cell needs exactly one primary room or passage
assignment. Same-room boxes may overlap; conflicting owners may not. Exterior
doorways need a unique physically adjacent ordinary-room owner: several adjacent
cells of that room are valid, but two different room owners are not.

Authors do not supply passage IDs, illumination surfaces or a second portal graph.
The compiler uses actual walls/openings and World portal transforms to derive
passage components and room surfaces: room interiors, their six-axis solid faces,
and source-owned door closure faces. Diagonal shell corners and arbitrary open
neighbors are not room surfaces. A real solid face across a physical portal may
be a surface-only dependency in another region; this grants neither primary
membership nor actor activation. Door state and initial light do not repartition
the immutable room topology. Generated scopes derive from the actual generation
pass, preserving omitted-room and maze decisions rather than guessing rectangles.

Reachable `room_light` effects require canonical metadata for authored regions;
merely importing an unused Light definition does not enable the requirement or
add loot. Validation follows actual item/grant sources and conservatively includes
available future purchases, not just currently active modifiers. Source expansion
and terrain work are bounded before allocation; encoded retained registries share
the existing archive budget, with no special 64-member scope limit.

A scope is installed when its first primary member is prepared, without waking
other members. Surface dependencies load only as needed. Current and every
retained historical root are checked against the saved canonical source and their
own prepared members on restore, including whole-scope omissions. Saved spatial
fields are required in the current format; reopening does not reread source files.

### Selected-character starting loadout

A character can declare a `loadout` array of ordinary item archetypes:

```toml
loadout = [
  { archetype = "rogue.mace", quantity = 1, equipped_slot = 0 },
  { archetype = "rogue.ring_mail", quantity = 1, equipped_slot = 2 },
  { archetype = "rogue.clean_bandage", quantity = 3 },
  { archetype = "rogue.ration", quantity = 1 },
]
```

These rows belong inside the selected character declaration, not inside its
`creature` table. The compiler resolves the same ordinary item definitions used
by region items. The selected character receives the items once before its first
playable view. A starting stack can use an inclusive uniform quantity such as
`quantity = { kind = "uniform", minimum = 25, maximum = 39 }`. The world seed
and selected character determine the roll. Equipped rows always have one item.
Quantities and equipped slots must satisfy ordinary stacking,
anatomy and equipment validation; numeric slots are specific to that anatomy.
The selected character starts with full knowledge of their initial inventory,
including items assigned to them by a starting region's `carried_by` field.
Ground items and other actors' inventory do not receive those facts.
Use `known_identities` to teach other item types without granting knowledge of
an individual item's charges or equipment condition.
Unselected omitted characters receive no inventory. The saved base preserves
ordinary item identities and ownership; recovery never reapplies the kit on top
of saved inventory. These rows are independent of floor stock.

### First-entry population

Geometry preparation and gameplay population are separate. A manifest can bind
one typed initial-entry profile to a compact procedural family. This minimal
emu/bandage schema example is not the bundled Rogue population; the
[Rogue play guide](../play/rogue.md#floors-keep-their-history) describes that profile:

```toml
[capabilities]
npc_stair_traversal = false

[floor_activation]
version = 1
protagonist = "selected_character"
families = { dungeon = "rogue.low_depth" }

[floor_activation.profiles."rogue.low_depth"]
version = 1

[[floor_activation.profiles."rogue.low_depth".stages]]
id = "rogue.emus"
version = 1
kind = "actors"
count = [2, 2]
bands = [{ depth = { kind = "open", minimum = 1 }, choices = [{ archetype = "rogue.emu", weight = 1 }] }]
ai = "rogue_hostile"
avoid_protagonist_sight = true

[[floor_activation.profiles."rogue.low_depth".stages]]
id = "rogue.bandages"
version = 1
kind = "items"
count = [1, 1]
bands = [{ depth = { kind = "open", minimum = 1 }, choices = [{ archetype = "rogue.clean_bandage", weight = 1 }] }]
quantity = 2
```

A population profile may list its ordinary actor recipe IDs in
`naturally_resting`. A listed actor can be placed only in a generated room,
which becomes its lair. Natural rest does not apply to wizard births or periodic
wanderers, and is separate from magical sleep. Both Rogue variants enroll bats,
centaurs, ice monsters, jabberwocks, leprechauns, nymphs, phantoms, wraiths, and
yetis. Orc behavior and the xeroc's hidden ambush are unchanged.

A naturally sleeping creature wakes on expiry, a successful perception check
against a hostile, a successful check on hearing a loud sound such as combat or
a door, an allied alarm shout, or a direct attack even if it misses. Each sleep lasts 4,500–9,000 ticks; each wake starts a minimum
awake interval of 1,200–2,400 ticks. While awake, even a passive resident can
engage a perceived hostile on its ordinary turn without being attacked first.
After that interval, an idle creature may
return to its original room and sleep again. Saves retain its lair, state, and
remaining time.

The selected-character selector resolves to the concrete declared character for
the saved run, including an alternate preset. A numeric protagonist is available
for fixtures but must agree with that selection. `families` maps existing
procedural family IDs to declared profile IDs. Each ordered stage has a stable
ID and version and 1–32 ordered depth bands. Ordinary actor/item stages also
declare an inclusive bounded attempt-count range; room-item stages use present
room membership instead. A band has an explicit `finite` inclusive minimum/maximum or `open` minimum;
minimums are positive, bands cannot overlap, and an open band must be last. Gaps
and retired content produce a saved `no_eligible_content` stage skip. Every band
has 1–64 distinct archetypes with positive integer weights whose sum fits u32.
A profile has at most 32 stages and 256 total maximum attempts, counting each
present room for a room-item stage at contextual admission; the package
supports at most 32 profiles. No implicit terminal depth or HD clamp is added.
Actor stages reference ordinary actor archetypes and may select an AI profile;
omitting `ai` leaves population actors externally controlled. Supplying a profile
enrolls them in AI with that species' defaults plus the profile's partial
overrides. Item stages reference ordinary item archetypes and a
[quantity expression](items.md#quantity-expressions), with an integer accepted as
fixed-quantity source shorthand. The tagged forms are strict: ordinary item stages carry `quantity`, ordinary
actor stages carry `ai`, `avoid_protagonist_sight` and `depth_growth`, and the
explicit mixed-room form below owns both roles without accepting unrelated fields. Archetypes
referenced by these stages do not create entities merely by existing in a catalog.

A `kind = "room_items"` stage instead makes one finite chance decision per
present generated room. It declares `id`, `version`, depth `bands`, `quantity`
and an explicit `chance = { numerator = 1, denominator = 2 }`; it has no
attempt `count`. Omitted room slots are not present rooms and do not receive a
roll. The selected content and quantity use the existing ordinary item adapter
and checked quantity domain. Rogue uses this stage for a 50% Gold chance per present room. An actor stage
can reference a preceding room-item stage with `room_chance.item_stage` and
set separate `with_item` and `without_item` probabilities. Each present room
gets one roll based on successful item placement. A successful actor roll
attempts placement in that same room. The actor count range must cover all
possible selected-room counts. If the item stage has no eligible content at
that depth, it evaluates no rooms and the dependent stage makes no attempts. The stage has
independent stable streams and records chance misses and placement decisions in
the same once-only entry ledger. No legal placement cell produces a saved skip;
it does not trigger a later retry or refill. It neither reorders earlier stages nor replaces geometry preparation,
room topology or the unique retrieval objective.

A `kind = "chance_items"` stage declares `attempts` (at least one) and a
rational `chance` instead of a count range. Each attempt independently succeeds
with that chance from the stage's count stream; the successes become the saved
request, and each places one weighted choice exactly like an ordinary item
stage. Rogue's nine 36% item attempts use this form.

A `kind = "food_drought"` stage declares a `threshold` and a list of distinct
`food` item archetypes, and places one weighted choice on a first entry only
when more than `threshold` consecutive earlier first-entry floors, and this
floor's earlier stages, placed no listed food item. The count is derived from
the retained entry records in first-entry order, so revisits, queries,
preparation and rollback never change it, and the receipt audit recomputes it.
Its saved request is 0 or 1. A floor with no legal cell keeps the drought
running into the next floor.

Item band choices may carry their own `quantity` expression, overriding the
stage quantity for that choice, such as grouped arrows.

A `kind = "room_cluster"` stage makes one explicit rational chance decision and,
on success, selects one canonical present room shared by its item and actor
attempts. It declares `item_count` and `actor_count` inclusive positive ranges,
`item_bands`, `actor_bands`, item `quantity`, and `actor_depth_offset` (0 or 1).
Ordinary `ai`, `depth_growth` and `avoid_protagonist_sight` apply to its actors.
By default, the two counts roll independently. Setting `guards_above_loot = N`
rolls twice from the item range, limiting its upper bound to one less than
room area while preserving its lower bound. The first roll requests loot. The
guard request takes the larger of the second roll and the loot roll plus N,
clamped to the actor range. Both roles' attempts are limited by room area and
the combined authored maxima must fit the 256-attempt budget. Setting
`aggressive_guards = true` gives normally passive guards mean acquisition. Item selection and
quantity use real floor depth; actor selection, construction and carried stock
use checked effective birth depth. Overflow or a missing band records
`no_eligible_content`, without changing actual floor identity or objectives.

The ledger distinguishes chance miss, no present room and a selected stable room,
retaining requested counts, room area, effective actor depth and ordinary nested
item/actor/stock outcomes. Every body's complete horizontal footprint must fit
inside that room's floor columns; ordinary 3D world body-fit still constrains its
height. Protected cells and living bodies remain excluded, while actors may stand
on loot. Mixed retained-decision capacity is preflighted before birth. Preparation,
queries and NPC entry do not activate it; first protagonist entry, rollback,
source-free recovery and revisits keep the ordinary once-only policy.

The [inert treasure stage example](../../scenarios/rogue-exploration/examples/treasure-stage.toml)
is a standalone authoring example with illustrative Hobgoblin and Orc bands.
Its actual-process fixture composes the fragment with a copied production catalog
and sets the chance and counts to make the outcome deterministic.

The Rogue Exploration magic-item catalog appends finite potion, scroll and device
stages after the original actor, bandage, ration, restore-Strength and room-Gold
stages. Each of these three magic-item stages makes one item-placement attempt per
first entered floor; failed placement is recorded, and revisits never refill it.
Equal subtype weights are provisional TOR tuning, not the source game's full item
probability table. Existing carried-supply pools and their source policies are unchanged.

#### Live Rogue content policy

| Stage | Policy |
| --- | --- |
| `rogue.items` | Nine attempts, each with a 36% chance to draw from the 79 weighted choices in `scenarios/rogue/scenario.toml` |
| `rogue.food_drought` | An additional ration or fruit when the floor sequence has gone too long without food |
| `rogue.treasure_room` | 1 in 20 floors, 2–9 item attempts from its own weighted table and 4–11 actor attempts at floor depth + 1 |

Treasure actor counts and item counts are independent. Treasure actors use the
ordinary depth bands with `rogue_hostile` AI and `racial_after` growth at depth 26.
They may spawn in sight where body fit and protected-cell rules allow placement.
Failed placements are recorded. Revisits and reloads preserve the outcome.

Ordinary replacement arrows have a separate draw weight. Treasure-room loot,
creature-carried loot, trap arrows, and starting supplies use separate policies.
Ordinary stacks remain 8–15 arrows. The starting stack remains a seeded uniform
25–39 arrows (32 on average).

To reproduce a paired balance check, validate both packages, then sample the
same seeds with the local-only placement survey. The baseline should have the
same population rules and the old arrow weight. Only the ordinary arrow weight
should differ. The paired measurement below used the same temporary two-Health
centaur correction in both local comparison packages so that three previously
failing seeds could complete. This arrow-weight update does not change creature
tuning.

```sh
cargo build --locked -p tor-server --features rogue-loot-survey --example rogue_loot_survey
target/debug/examples/rogue_loot_survey BASELINE_PACKAGE 0 2048 > before.jsonl
target/debug/examples/rogue_loot_survey CANDIDATE_PACKAGE 0 2048 > after.jsonl
python3 scripts/rogue_loot_report.py --before before.jsonl --after after.jsonl
```

The example reads committed production floor-population receipts for first
entry to floors 1–15, including skipped placement attempts. It uses controlled
stair landings and does not simulate ordinary gameplay between floors. Generated
arrow traps are potential sources, not recovered arrows. The report accepts
multiple files per arm, so large runs can be split into disjoint seed ranges.

Measured on 2,048 paired seeds (0–2047) across 30,720 actual first entries
per arm. `>15` means the percentile lies beyond the sampled floors. Food in
this table is from ordinary loot only; it does not include the food-drought
guarantee. The report also breaks down all ordinary archetypes and skipped
attempts by recipe.

| Outcome | Original arrow weight (84) | Tuned arrow weight (633) |
| --- | ---: | ---: |
| Ordinary arrow stacks per floor | 0.028 | 0.200 |
| Seeds with a stack by floor 10 | 25.1% | 87.8% |
| Seeds with a stack by floor 15 | 34.8% | 95.0% |
| First-stack floor, median | >15 | 4 |
| First-stack floor, 90th percentile | >15 | 12 |
| Seeds with any ten-floor ordinary-arrow drought | 86.2% | 25.6% |
| Ordinary shortbows per floor | 0.028 | 0.026 |
| Other ordinary stacks per floor, excluding arrows and shortbows | 3.185 | 3.016 |
| Ordinary food stacks per floor | 0.520 | 0.491 |
| Unplaced ordinary attempts, all items | 0 | 0 |
| Unplaced ordinary arrow attempts | 0 | 0 |
| Treasure-room arrow stacks | 81 | 81 |
| Creature-carried arrow stacks | 83 | 83 |
| Generated arrow traps | 4204 | 4204 |

#### Existing magic-item behavior

Identify scrolls target items by category. The `rogue.identify_wand` scroll
permits either a ring or a wand/staff through one paid owner-only choice. See
[identification](items.md#reading-identification-and-charged-devices).
Sleep applies four to
eight actor turns of forced inaction. Potion confusion lasts nineteen to twenty
actor turns and blindness lasts 808 to 892; repeated doses extend their active
duration, and ordinary expiry grants no gaze-style protection. These source
ranges use TOR actor-active timing rather than claiming identical source cycles.
Elemental devices use six-cell fire/cold/lightning rays dealing 6d6 Energy damage
with the corresponding descriptor. Activating a charged device has no separate
success check: its one frozen Intellect + Lore attack roll is opposed by each
recipient's Speed + Agility. Rank-zero Lore remains usable. There is no Mana,
supply or cooldown cost, and item ownership never grants an ability. These TOR
checks replace source magic saves. Each new device independently starts with
three to seven charges; charged launches discover their type even when no target
is damaged, while remaining charges require knowledge of the exact instance.
An empty use spends its ordinary action without damage, charge loss or discovery.

Ordinary healing potions roll one independent d4 per active owned Hit Die, cure
ordinary blindness, and identify on use even when no injury or blindness changes.
The strict-overflow trigger follows the source's ordinary-healing rule: matching
injury exactly gives no permanent improvement. The accepted TOR adaptation gives
+1 to the earliest eligible active owned Hit Die's acquisition roll, capped at
that row's original die maximum; the first Hit Die starts at maximum. If every
active row is already at maximum, overflow adds nothing. An improvement survives
drain only on restoration of that same Hit Die row and cannot transfer to a
replacement from another source. This owned-row cap differs from the source's
unbounded maximum-HP increase. Extra healing uses the same owned-row cap with
one or two credits according to frozen excess; poison, see-invisible and persistent
utility devices are also in the current catalog. Their source operands and TOR
adaptations are specified in [magic items](items.md#reading-identification-and-charged-devices).

Restore Strength retains its existing deficit-only restoration and
observed-change discovery policy. Source behavior is pinned to Rogue 5.4.4
revision `c7c119f893bd2f8255f2ad78d58a32664ddb9a97`: see
[potions](https://github.com/phs/rogue/blob/c7c119f893bd2f8255f2ad78d58a32664ddb9a97/potions.c#L90-L110),
[scrolls](https://github.com/phs/rogue/blob/c7c119f893bd2f8255f2ad78d58a32664ddb9a97/scrolls.c#L103-L164)
and [elemental devices](https://github.com/phs/rogue/blob/c7c119f893bd2f8255f2ad78d58a32664ddb9a97/sticks.c#L222-L243).

Actor stages may author `depth_growth = { kind = "racial_after", depth = 26 }`.
The default `{ kind = "fixed" }` keeps the base recipe. Racial growth appends
`max(0, floor_depth - depth)` actual racial HD to the authored base, preserving
all original class/racial rows, choices and ordinal Health seeds. New rows have
empty choices by default and retain their ordinary unspent grants. An authored
restoration recipe grows by those same racial ordinals; choose-again and
future-source policies retain their meanings. A drained prototype whose retained
authored restoration recipe extends beyond its present base is rejected, rather
than overwriting its pending source or purchase choices.

Each actor choice may additionally author a bounded `advancement` schedule. Each
row names a strictly increasing future one-based `ordinal`, ordinary `purchases`
and an optional `attribute`. The ordinal must be after the prototype's existing
HD rows and at most 256. The schedule requires racial-after depth growth; fixed
recipes cannot carry unreachable purchases. Source preparation validates the
complete bounded schedule using ordinary purchase validation at each acquisition
ordinal, including point-pool, prerequisite and rank rules. An attribute choice
for that ordinal is applied before its declaration-ordered purchases. Existing
dormant ownership is preserved, but a new ineligible talent is rejected even if
a later scheduled HD would supply its prerequisite. A birth applies only the rows actually reached, recording both the owned
choices and authored restoration plan. Omitted ordinals retain their ordinary
unspent grants. The same immutable recipe is used for normal population and
explicit-depth developer placement. Live sheet queries and earned progression
never consult this birth-only schedule, and no skill grows beyond its ordinary
rank cap merely because depth increases.

Empty-schedule construction makes bounded per-birth passes over the complete owned
rows instead of rebuilding every growing prefix. Nonempty schedules additionally
validate only their reached authored ordinals through ordinary purchase previews. Prototype restoration, build validation and
actor installation retain separate derivation/compilation boundaries. The narrow
helper counter does not measure all of that work; end-to-end costs still need
separate measurement.

This is a checked intermediate implementation with the existing 256-HD and
ordinary derived-sheet limits. A selected birth exceeding capacity refuses the
entire entry with a recoverable resource-limit error: no time or movement, RNG,
identities, stock prefix, partial destination or completed receipt is published.
It is not a terminal floor, a silent HD clamp or completed deep scaling. Wide
counts and lossless chunked persistence remain separate work. The policy does
not add haste or change XP coefficients; species selection belongs to the
authored population bands.

Weighted content selection uses one random word from each attempt's independent
content stream: multiply-high maps the word into the sum of weights, then the
first containing cumulative interval selects the choice. This deterministic
fixed-work mapping is a deliberate current-format boundary for newly weighted
content; it is not an exact arbitrary-weight probability claim. Existing count
and cell-shuffle sampling is unchanged. Singleton bands retain their content,
count and placement streams. Stage ordering still affects occupancy, so changing
actor choices may change later supply placement even when supply streams agree.
The historical recovery excerpt also replaced count/cell sampling; that unrelated
change was intentionally not replayed. Independent streams, transaction rollback,
strict receipts and saved source-free replay remain mandatory.

Preparation can make geometry and placement candidates available without
choosing content, allocating entities or advancing gameplay RNG. The selected
protagonist's successful first entry commits population before later simulation
time advances. Normal body-fit, occupancy and protected arrival-cell checks
still apply. Each stage records evaluated counts, placed entities or precise
skips; a later return never rerolls a skip or replenishes consumed stock. The
ledger and ordinary entities share the action's atomic publication and recovery.
These private decisions are not client navigation or population disclosures.

Actor choices may also declare optional finite birth stock, using only a named,
source-owned item pool. For example, this declaration belongs on one actor choice
inside an actor depth band:

```toml
# Actor choice:
# { archetype = "carrier", weight = 1,
#   carried_loot = { version = 1, pool = "supplies",
#     chance = { numerator = 1, denominator = 5 } } }

[floor_activation.carried_item_pools.supplies]
version = 1
choices = [{ archetype = "ration", weight = 1, quantity = 2 }]
```

Pools and carry policies currently require version 1. There may be at most 32
named pools, each with 1–128 distinct ordinary item archetypes, positive weights
with a checked u32 sum, and checked positive
[quantity expressions](items.md#quantity-expressions). Non-stackable items
require a range fixed at one. Depth-scaled birth quantities resolve using the
birth floor before sampling; missing contextual depth is rejected, never inferred.
Every pool is validated and resolved through the ordinary item adapter, even when unused, unreachable or referenced by a zero-chance policy.
The fraction requires a positive denominator and numerator no greater than it;
zero and certainty are valid. `carried_loot` belongs only to actor choices.
Omission means no policy; compiled and saved current-format records retain an
explicit nullable policy and an explicit pool map.

The carried-pool bound is independent of the 64-choice limit on ordinary
population bands. Quantities belong to loot-table entries, so the same item may
have different ranges in different sources without an item-specific engine path.

A legally placed actor receives zero or one ordinary carried stack, with its own
item identity and exact sampled quantity, before the entry can publish. Chance
uses exact bounded fraction sampling. A separate item-content stream uses the
same multiply-high weighted mapping as ordinary population. Both use a separate
birth-stock domain keyed by seed, scope, profile/stage identities and versions,
attempt ordinal, actor content key and policy version; only item-content includes
the pool identity/version. Quantity sampling uses its own birth-quantity domain
keyed by the selected pool and item. Selection does not consume the combat RNG
or perturb actor placement/build streams. Materializing the selected item uses
the ordinary item allocator, including its existing condition/charge draws; more
real item births can therefore change later shared RNG outcomes and item IDs.
Preserved floor-loot laws do not promise identical seeded worlds. A placement
skip does not evaluate a carry policy.

The actor's existing placement receipt retains a nullable nested result: no
policy, an explicit chance miss, or the chosen content/quantity and ordinary item
ID. Audits recompute this result from pinned inputs and include nested births in
identity reservations, all-branch uniqueness and bounded decision counts. Birth
receipts describe historical provenance, not current ownership: ordinary taking,
splitting, merging, consumption and death drops remain authoritative. Carrying
stock does not equip it, identify it or change the actor's resolved
care/equipment/loot policy.
When a profile has one unambiguous `food_drought` policy, carrier generation also
uses its named food set. Its transient counter is reconstructed from immutable
committed food births (ground or carried), not current inventory. Initial actor
stages precede the first-entry increment; the increment occurs before the first
non-actor stage (or at the end of an actor-only floor). The carrier limit is the
policy's prior-floor threshold plus one. Above that limit, a successful carry roll
chooses conditionally among food entries already present in its pool; it does not
grant a missed carry roll or alter pools without food. A committed food birth
resets the clock, even if that item is later consumed or dropped. Failed placement
does not reset it. Room-cluster items precede their actors in both evaluation and
receipt audit. Conflicting independent food policies leave normal carrier selection.
The existing **ground-only** food safety stage and its placement/count semantics
are unchanged: this is a bounded persistent-floor adaptation, not exact source
floor-order or global-counter parity. Explicit named wizard births do not advance
this first-entry history; wandering/create-monster births remain without stock.
No new counter or inventory field is stored.

A creature is always born alive. When its Hit Dice roll no more than its Health
penalties take away, the roll is replaced by the next one from the birth's own
stream. An author can still write penalties that no roll outweighs. Such a
creature is refused at floor entry and never arrives as a wanderer.

No death roll, replacement stock, species switch or extra inventory ledger exists.
Initial and later entries both discard the whole candidate on construction,
identity, decision-capacity or Store failure; legal-cell exhaustion alone remains
a placement skip. Query, preload, revisit, ascent and restart never grant stock.

Scenario capabilities switch shared mechanics on or off for one scenario; no
mechanic is removed from the engine. `npc_stair_traversal` is required inside a
`[capabilities]` table. `owner_advancement`, `corpses` and `low_health_flight` may
be omitted and then keep the engine default, enabled. With `owner_advancement = false` the server
refuses owner purchases, future-source and Intellect choices and respec, before
any preview work; growth then follows only authored rows. With `corpses = false`
an ordinary death leaves no corpse item and allocates no item identity, while
carried items still drop at the death location. With `low_health_flight = false`
AI actors never flee because their Health fell below their species'
`flee_percent`; forced flight, such as from a scare effect, still applies. The
compiled and saved policy records every switch explicitly. Unknown switches
reject compilation.

The optional `npc_stair_traversal` capability defaults to allowing NPC stairs.
When false, only the selected declared player character can voluntarily traverse
an abstract stair; this role does not change with connections, control transfer
or AI toggles. The restriction applies to remembered route edges and final
movement execution. It does not suppress visible stair cells, horizontal moves
from them, physical portals, forced displacement or falling. This fixed scenario
policy is independent of whether a population profile is declared.

Profiles are finite entry-time content, not a scripting API, wandering clock,
refill rule, food-pressure mechanism or Amulet objective. The
[Rogue package](../../scenarios/rogue-exploration/scenario.toml) is the complete
source example; its provisional content is described in the
[Rogue guide](../play/rogue.md).

### Unique retrieval

`unique_retrieval` declares a small typed entry rule separately from the
once-only `floor_activation` population. The Rogue package uses:

```toml
[unique_retrieval]
version = 1
protagonist = "selected_character"
family = "dungeon"
minimum_depth = 26
archetype = "rogue.amulet_of_yendor"
exit_anchor = "dungeon/1/up"
```

The family and surface endpoint must resolve through the declared procedural
world. The retrieval binds the selected character, not its current controller.
Its item must be one ordinary nonstackable identity, excluded from authored
births, starting loadouts and population stock. The initial eligible entry
creates it once; every actual selected-player entry at or below the threshold
then relocates the same identity unless that player carries it. Eligible revisits
still run this rule after the independent once-only population decision.
Ground piles, the entrant's cell and same-cell reselection remain legal.

Destination candidates use current supported, reachable geometry. A remote
source is loaded only for ordinary ownership reconciliation; that dependency
cannot generate or activate another floor, thaw its actors or become a streaming
reference point. Movement, population, relocation, identity allocation and RNG
publish together, or the whole entry is rejected. No candidate means a recoverable
entry refusal, not a missing item or duplicate creation. Queries, preparation,
NPC travel and restore do not trigger relocation.

The surface stair is a terminal endpoint with no invented exterior landing.
When the configured player deliberately executes ordinary `up` there, the turn
is an `escaped` [script fact](scripting.md#outcomes-and-goals); occupancy,
forced movement and teleportation are not. The engine decides nothing about
it: the Rogue package's outcome script wins when the hero carries the Amulet
and otherwise tells the player it is needed. Dungeon-to-dungeon stairs keep
their usual semantics.

### Paired stairs

The manifest can declare named stair pairs once:

```toml
[stair_pairs.main]
upper = "1/down"
lower = "2/up"
```

Pair names are stable connection identities, independent of coordinates. Each
endpoint names either an authored anchor or a generated stair anchor. A pair
creates a down link at `upper` and an up link at `lower`, both with identity
rotation. Regions may be the same, and one cell may have both an up and a down
link. Duplicate exits in the same direction are rejected, including conflicts
with existing authored links. Backtracking is allowed; scenario gates are not
implemented by this declaration.

A grid-chain family can set `distinct_stair_rooms = true` to reserve separate
room slots for its up and down endpoints. This requires at least two grid slots.
The same seeded choice determines the addresses used by portals and by the
room carver. Both stair rooms are protected from omission.

Using stairs arrives exactly at the matching anchor, preserves facing and the
existing movement velocity behavior, and uses ordinary movement recovery time.
The actor's entire body must fit. A blocked arrival consumes no time and does
not move the actor, displace occupants, or choose a nearby cell. Stairs remain
transport links, separate from falling and physical see-through portals.

Structural pair destinations are available to horizon planning before generation
chooses their positions. Each endpoint is generated from its own region's pinned
inputs, independently of destination coordinates and load order. Resolved links
and terrain persist in region records; the saved manifest retains pair identities
and the pinned region sources support deterministic replay. Revisits do not
reroll positions. `scenarios/tests/paired-stairs` demonstrates generated endpoints,
same-region traversal, and a cell with stairs in both directions.

Generation groups can retain a named destination until its floor publishes its
anchors. The current group does not read the destination source or generate its
room early. See [generation recipes and groups](generation.md) for the
preparation, publication, and independent streaming contracts.

Actors, items, doors and traps have positive numeric IDs, unique within their entity
kind. Actor, item and door IDs must stay below 2^32, the setup namespace;
generated and runtime entities take
[region-keyed identities](../architecture/simulation.md#structured-identities)
above that. Array order does not assign identities. Doors specify `at`, `open`, and `height` (default 1). Validation rejects a door
that doesn't fit, or that leaves its walled doorway open above it; see
[doors](movement.md). An optional `concealment = { dc = 12 }` makes the physical
door a secret entrance. It remains an ordinary shared opaque/colliding closure;
discovery never creates observer-specific geometry.

A trap specifies `id`, `at`, `dc` and a typed `kind` payload, for example:

```toml
[[traps]]
id = 1
at = [2, 2, 0]
dc = 12
kind = { kind = "rust", slot = "body_armor", amount = 1 }

[[traps]]
id = 2
at = [4, 2, 0]
dc = 12
kind = { kind = "sleeping_gas", condition = "rogue.sleep", duration = 200 }
```

A covered trap location must be a nonsolid cell supported by a real solid local
downward face. An open `trap_door` instead requires its exact reciprocal physical
portal to the named lower-floor ceiling aperture; it is never an abstract stair
or an actor teleport. The destination must be materialized before opening, and
the permanent open state and portal persist together. Horizontal and rotated traversal into the trap remains valid. Trap references are checked against the
pinned content during compilation and loaded/detached save restoration. Presence
and family knowledge belong to each observer; the definition itself never crosses
the ordinary client boundary. See [feature generation](generation.md#secret-entrances-and-hidden-traps)
for bounds, independent streams and provisional Rogue defaults.

Additional typed trap payloads are `trap_door` (`destination` named anchor and
`open`), `arrow` (authored `attack_bonus` and `ammunition` catalog key),
`bear_trap` (`condition`, `duration`), `bear_trap_escape` (`condition`, `escape_dc`),
`teleport`, `poison_dart` (independent
`attack_bonus` and `poison_bonus`) and `mysterious`. These are shared mechanisms,
not item/species name switches. Ammunition references resolve to ordinary pinned
item definitions; missed arrow shots leave recoverable arrows. Traps are reusable.
A timed bear trap uses an actor-active condition. An escape-check trap uses an
until-removed condition with keep stacking. A movement attempt checks the higher
skill bonus of Athletics and Thievery; success ends the restraint without moving.
Both kinds release the creature if its body leaves the trap, not if it merely
hovers. Generated hazards specify exactly one of `bear_duration` or `bear_escape_dc`.

Items specify `at`, `name` or an `archetype`, and optional `carried_by`. A carried
item is authored in the region file where its carrier starts, so building a
region reads only that region's file and its neighbours'. Archetype
names and actor `turn_ticks` are overridden by instance fields. `seed_names` is
an explicit deterministic name pool selected by `seed % length`, used to preserve
the original fixture's three material variants. It is not world generation.

### Level names

An authored region can belong to one named level. A random teleport scroll
uses the reader's level ID, not its display name, to find legal landings across
its authored rooms. The server loads the entire bounded destination group
before drawing, without making those rooms active. A group whose storage bounds
exceed 65,536 cells is not sampled; as with a group with no legal landing, the
scroll is spent without movement. Unassigned rooms keep
their existing teleport rules, and [generated floors](magic-items.md) follow the
ruleset's `random_teleport_loads_floor` setting. Labels do not otherwise affect streaming scope,
encounters, or geography.

```toml
[levels.names]
old-mine = "The Old Mine"

[levels.regions]
12 = "old-mine"
13 = "old-mine"

[levels.procedural]
dungeon = "Dungeon Level {depth}"
```

Region memberships reference actual authored region IDs and names defined under
`levels.names`. A template refers to a declared procedural family and contains
exactly one `{depth}`. Every generated region on that depth has the same name.
The current level name, not the region or family ID, reaches the player's ASCII
status line. The same package data supplies it after loading.

Characters specify `id`, starting `anchor`, and optional `turn_ticks` (100).
Procedural starts may use an existing `family/depth/up` or `family/depth/down`
port within the seeded domain and operational limit; see
[logical endpoints](generation.md#compact-grid-chain-families).
Only the declared starting groups and their streaming neighborhood are needed,
regardless of the depth number. `family/1/start` remains the first-floor room entry.
Unselected characters default to omission, including their inventory. Region
actors specify `id`, `at`, optional archetype/duration, and `controller`.
`external` supports the existing actor-control/test-driver interface. Optional
AI assignments use `controller = "ai"`, or character `unselected = "ai"`.
An optional `ai` identifier resolves to manifest `ai_profiles` and overrides only
its supplied fields. Without a named profile, an explicitly enrolled actor uses
its species' defaults. A profile does not silently enroll an external actor;
population-stage enrollment is the separate `ai` rule described above. See
[behavior defaults and AI overrides](#behavior-defaults-and-ai-overrides).
An AI region actor may also name a `pack` number, a `home` cell and a `patrol`
of up to 16 cells, all cells of its own region, as
[home, packs and patrols](ai.md#home-packs-and-patrols) describes:

```toml
actors = [{ id = 3, at = [4,2,0], archetype = "dungeon.scout", controller = "ai", pack = 1, patrol = [[4,2,0], [1,2,0]] }]
```

Without a `home`, its home is where it starts. A cell outside the region, a
`home`, `pack` or `patrol` on an actor without AI, or a `pack` of 2³¹ or more
(the numbers of [generated groups](generation.md#independent-rooms-regions)),
is rejected when the package is built. Generated regions declare packs and
patrols through their `groups`.

Region gravity vectors/sparse overrides, body declarations, initial velocity,
and full portal rotations are implemented; see [physics](../architecture/geometry.md).
Packages declare no built-in objective; victory, defeat and goals come from
[outcome scripts](scripting.md#outcomes-and-goals). Regions
can be generated; see [generated regions](#generated-regions). Dependency
registries are not supported. Rules imports use the explicit built-in general
rules identity; arbitrary filesystem paths and network imports are rejected.
External content/generator dependency fields are rejected rather than silently
ignored. Equipment uses modifier sources and may supply a weapon attack.

## Shared rules, scenario overrides and content identities

The manifest’s `ruleset = "rules.toml"` names a relative TOML file inside the
package. Ordinary scenarios import the general rules rather than copy them:

```toml
import = "interactions-v75"

[[overrides]]
op = "set"
path = ["resources", "mana", "recovery_period"]
value = 800
```

The import resolves the shared source at
`crates/simulation/data/default-ruleset.toml`. It is embedded in the executable,
so package loading has no working-directory dependency or network access. A
canonical edit therefore applies to every importing scenario after rebuild and
revalidation. An unknown import is an error, never a fallback.

Overrides are explicit structural operations: `set` replaces an existing field
or definition, `add` creates a missing field or definition, and `remove` deletes
an existing one. Catalog path segments select stable `id` values (`resource` for resource
definitions, `pool` for point grants), never array positions. For example,
`["classes", "warrior", "point_grants", "advancement", "points"]` tunes a
class grant without changing its pool identity. Added/replaced definitions
must retain the selected ID. Other arrays are replaced as whole values. Duplicate
or overlapping paths, unknown fields, missing targets and an override of the
ruleset ID are rejected. Operations are applied in authored order, then the
complete result passes the same strict schema, reference, cycle and numeric
validation as a standalone rules document. No creature is constructed from a
partially validated ruleset.

Standalone full rules documents remain supported for detached experiments and
explicit custom rulesets with the current format ID. The resolved catalogs cover
abilities, ability tags, talents, point pools, conditions, types, subtypes, classes,
descriptors, flags, resources and equipment slots.

Definitions use stable string IDs. Changing declaration order cannot change a
saved choice. Adding a talent using existing requirements and modifier operations
requires only data edits and revalidation. Species and templates remain in the
scenario’s `creatures` catalog and refer to the resolved rules’ IDs.

Condition definitions require a typed `family` ID and `lifecycle` (`timed`,
`next_check` or `next_check_against`). A one-use family has one definition, is
not source-scoped and cannot stack. Its modifiers are signed unit outgoing or
incoming check-only edge matching its lifecycle. Global `check_edge` supports
unconditional or `versus_source` scope; `edge` remains a shared check/effect
budget. `incoming_edge` can select a defense for
timed conditions; `ability`/`ability_tag` modifiers support `check_edge`.
Talent and condition sources reject flat `check_bonus` and reject `set` for
all edge stat forms, including through flags; capped edge grants use `add`.
Uncapped species/equipment sources retain typed-stat `set` behavior.
Stat objects reject unknown fields in rules and scenario authoring, including
payload-free `health`, `edge` and `check_edge` forms; these contain only `kind`.
See [condition and edge contracts](creature-rules.md#conditions-and-active-time).

Condition timing also accepts `{ kind = "until_removed" }`, restricted to
`lifecycle = "timed"` and `stacking = { kind = "keep" }`. Apply it with
`{ kind = "apply_persistent_condition", condition = "..." }`; an optional
`cancels = "..."` removes an active opposite persistent condition instead of
applying the new one. TOML omission lowers to the required canonical null
`cancels` field. Finite application effects reject persistent definitions;
zero finite durations do not mean permanent.

Species, templates and equipment expose `modifiers`, each with an explicit scope
and operation. For example, a physical-defense source is:

```toml
modifiers = [{ scope = "always", op = { kind = "add", stat = { kind = "defense", defense = "physical" }, value = 2 } }]
```

The actor-wide timing operation is
`{ scope = "always", op = { kind = "action_duration", value = "haste" } }`.
Its exact value vocabulary is `normal`, `haste`, `slow`; other scopes and enum
object/array spellings reject. [Source folding](creature-rules.md#derivation-and-sources)
defines cancellation and rounding without modifying Speed.

Ability definitions may author `effect_visual` (`neutral`, `flame`, `frost`,
`sparks`, `vapor`, or `radiance`) and nullable `effect_style`. Omitted authoring
fields use neutral styling; stored rules retain their explicit values. Style keys
have at most 80 ASCII bytes and nonempty dot-separated lowercase letter/digit/
hyphen components. These are public appearance hints, not damage categories or
asset URLs. Put them on the ability definition, not a same-named talent or feat.
Physical missile appearance is captured from the actual released item separately.
An optional [`sound`](creature-rules.md#shared-ability-rules) says how far the
ability is heard.

Abilities may select `invocation = "directional_contact_ray"` for non-bouncing
first-creature delivery. Existing bounded Sight rays retain one target-owned
opposed named-skill check and empty success branch, permitting component damage
and condition application/removal on failure. UntilObstruction reach instead
follows physical geometry to the first body or obstruction; it supports the
opposed Missile profile or the checkless Cancellation profile. A dodge or
immunity still stops delivery. [Ray contracts](creature-rules.md#shared-ability-rules)
define exact source restrictions, frozen operands and live physical traversal.
Device capabilities retain their existing cost limits.

Cancellation metadata is explicit and defaults false in authored source. The
Rogue package marks its special ability definitions and individual special
contributors; it does not modify the shared base rules or blanket-tag physical
traits. Package-local theft ability overrides leave the independent
`theft_vanish` contributor and owned talent intact.

When Cancellation is reachable from enabled scenario sources, validation rejects
reachable conditions that combine invisibility with unrelated behavior, including
invisibility implied by flags. This lets cancellation remove a current pure
invisibility condition without erasing an unrelated modifier or restriction.
Unused imported definitions do not enable this policy, and Cancellation alone
does not require room/passage spatial metadata. Existing current/future grants,
items, creatures, traps and rider effects participate in the source closure;
retained packages are revalidated on source-free restoration.

Consumables use the same effect vocabulary as abilities. Fixed healing is
`{ kind = "heal", amount = { kind = "fixed", amount = 5 } }`. Damage uses a
`components` expression whose entries name a category, optional descriptor and
fixed or rolled amount. Conditions name a condition ID and duration; resource
restoration names a resource and amount. Equipment defense and damage reduction
are modifiers, not separate protection fields.

## Scripts

An optional `[scripting]` table lists package `.luau` scripts, declares their
typed variables and binds handlers to hooks. Script text is pinned into the
certificate, saves and compiled artifacts, so editing a script requires
revalidation. See [scenario scripting](scripting.md) for hooks, effects,
budgets and determinism, and [`scenarios/tutorial`](../../scenarios/tutorial)
for an example.

## Faction liveries

The [ten presets](../plans/faction-liveries.md) use lowercase names.
Assign a preset to a declared faction or request a generated choice.
An absent assignment leaves existing art intact. The example assumes
three declared factions.

```toml
[liveries.assignments]
coast = "port"
fleet = "admiralty"
watch = "generate"

[liveries.presets.harbor]
parent = "royal"
primary = [12, 145, 187]

[liveries.presets.port]
parent = "harbor"
secondary = [90, 104, 134]
emblem = "oak-leaf"

[liveries.presets.admiralty]
parent = "harbor"
trim = [227, 154, 87]
```

A preset may omit its parent. Unspecified slots then keep the model defaults.
Use sRGB byte triples for `primary`, `secondary`, `leather` and `trim`.
Metal finishes and emblems use the table names in lowercase with hyphens,
including `polished-steel`, `oak-leaf` and `fleur-de-lis`. Every assigned
faction needs a distinct emblem. Up to 64 extra recipes can share parents.
Set `liveries.pool` to an ordered list of preset names to customize generated
choices. The default pool contains all ten. Explicit marks are reserved
first. A seeded rotation assigns the remaining marks in sorted faction
order without consuming gameplay randomness. The saved scenario and seed
reproduce this choice on reload.

The native clothing of humanoids, goblins, trolls, centaurs, medusae,
leprechauns, nymphs and clothed undead takes the assigned colors. Wildlife
keeps its natural appearance. Use `creature.humanoid.human.sentinel` for a guard,
`creature.humanoid.human.scout` for an outrider or `creature.humanoid.human.mage` for
a caster. Give equipment its ordinary public asset, such as
`item.armor.plate`, `item.armor.cloak.robe` or `item.weapon.sword.long`.

Unconcealed equipment created in a character's inventory takes that
character's faction colors once. An existing finish is preserved. A base
asset too long for the decorated identifier to fit within 80 bytes keeps
its authored appearance. Floor items start plain. Taking, equipping or dropping an item preserves
its finish and physical properties. The asset palette includes every
eligible public choice independent of current ownership or sight. A mark
describes visible artwork and carries no allegiance or ownership claim.

## Assets

See [mob visual names](mob-visuals.md) for the full model list and Rogue aliases.

Use `creature.<type>.<family>.<archetype>[.<variant>]` for creature models.
The type follows the D&D 3.5 creature categories. Use lowercase segments
with hyphens inside multiword names. For example,
`creature.magical-beast.equine.unicorn.black` selects the black variant
of the unicorn. A client missing a variant can fall back to the archetype,
then the family, type and generic creature.

Rogue's 26 monsters also have aliases of the form `creature.rogue.<name>`.
For example, the species `rogue.black_unicorn` uses
`creature.rogue.black-unicorn`. Use the same public identifier in the actor,
its detection appearance and the theme palette. Creature species, factions
and item identities keep their own identifiers.

Assets are optional. A manifest may give:

- `[assets]`: for each theme, the asset identifiers a client near a region
  with that theme may need (`caves = ["terrain.floor.cave", "creature.animal.rodent.rat"]`).
  Identifiers are dotted lowercase names.
- `terrain = { floor, wall, door }` for the world, and per zone
  (`zones.<name>.terrain`), naming the assets of a region's cells and doors.
- `asset` on an archetype (its actors and items), on a character, and on an
  appearance pool. A concealed item shows its pool's asset, never its
  archetype's, so the asset can't disclose its identity.

The validator requires everything a region shows (its terrain, and its
actors' and items' assets, including a generated region's pools) to be among
the assets of that region's effective themes. Activation families likewise
forecast every actor/item depth-band choice and every referenced carried-loot
pool through the family's zone themes (or world themes), including zero-chance
and currently unreachable choices. Concealed item checks use only the pool asset.

Every declared character and canonical archetype's item appearance is also
forecast globally, covering starting kits, picked-up objects, carried stock and
retrieval artifacts across theme boundaries. Canonical archetypes can be used
for actors or items, so this intentionally overforecasts some actor assets; it
never examines generated contents, selected character, live inventory or lazy
region files. Global coverage does not excuse missing local theme declarations.
The all-theme union must fit the existing response budget with a conservative
4096-byte reserve for reply context, request ID, revisions and Full/Delta body
serialization overhead. A delta's disjoint added/removed sets cannot exceed the
same union. Unknown runtime/wizard assets still use client fallbacks. See
[asset palettes](protocol.md#asset-palettes).

## Generated regions

Use [generation](generation.md) for independent `rooms` regions, explicit bounded
groups and compact `procedural_worlds` grid-chain descriptors. A descriptor-only
package needs no `regions/` directory and its authored `index.json` is empty;
possible procedural regions are not pre-enumerated in either source or artifact.
Descriptors require an explicit algorithm kind/version and finite, seed-selected
finite or open operational domain. They support general bounded rectangular grids,
not a fixed nine-member public contract.

Structural address/neighbor/port resolution happens before geometry and remains
backend-private. Logical family ports compose with authored maps through ordinary
stair pairs. Generation publishes a bounded group once; its members then use
ordinary independent residency, mutable records and save/rewind behavior. See
[generation domains and limits](generation.md#compact-grid-chain-families) and
[authored connections](generation.md#connecting-authored-maps-and-families) for
schema, deterministic identity, work budgets and validation coverage.

## Validation, persistence, and tests

Validation exhaustively constructs the bounded authored regions (up to 65,536,
up to 32×32×8 interior cells each), checking IDs, geometry, references, anchors,
placements, inventory, and all character selections. It repeats construction at
seeds 0, 1, and 42 to check determinism. Procedural families are validated
structurally and through bounded, budgeted group samples rather than expanded in
full. The certificate records this distinction;
it is neither a gameplay/winnability proof nor a cryptographic trust signature.
Before constructing geometry, aggregate cell-work is capped at 67,108,864, including
chamber shells, repeated seeds and character selections. Procedural sample work has
an additional 4,194,304-cell cap. See [generation](generation.md) for accounting;
small-region scalability fixtures are judged by their bounded volume rather than
region count alone.

### Saves and the package

Source integrity and simulation identity are separate. `content_hash` pins the
raw normalized source closure, index and import dependencies. `model_hash` pins
resolved definitions, effective rules, generator contracts and semantic region
metadata/compiled inputs, excluding source filenames, comments and release
labels. Random generation uses its own named, versioned streams rather than
either package hash. Changing a comment requires revalidation, not a new world.

Validation publishes a complete immutable directory under `.compiled/` before
replacing frontend index/certificate files. The directory contains a versioned
`package.json` and canonical compiled JSON inputs for authored regions. A
procedural family stays one descriptor: compilation/export does not enumerate
its potential members or create their terrain. Derived artifact directories are
build outputs, not hand-edited sources. Output symlinks and nonregular targets
are rejected; interrupted frontend metadata replacement fails closed through
certificate checks. These checks assume a trusted, nonconcurrently modified
package directory, not an adversarial filesystem sandbox.

A save pins the resolved manifest/catalog, a versioned canonical rules document,
dependency provenance and the compiled region index. It does not store authored
rules TOML or re-import current general rules. The `region_sources` table retains
its database name, but its values are now versioned compiled JSON inputs, not
source text. Inputs actually read by a published build are copied in the same
transaction as the journal admission. A corrupt saved input fails closed; the
loader never substitutes an external copy to hide corruption.

Unvisited authored regions can be read lazily from the exact immutable compiled
artifact. Editing or removing original TOML/modules does not alter it. A save
retains a location hint; if it still needs uncopied authored inputs and no matching
bundle is available, resume refuses and requests `--scenario` pointing at matching
compiled content. Individual region chunks are checked when read, not eagerly at
resume; a missing or corrupt chunk rejects the attempted load without publishing
partial world changes. For a new development/in-memory save with no published
artifact, the server captures all authored compiled inputs once, with a 128 MiB aggregate
bound. That fallback has an upfront authored-input cost; ordinary artifact-backed
saves retain lazy growth. Neither route eagerly generates procedural geometry.

Use `tor-scenario export <source-package> <new-destination>` to create a portable
compiled package. The destination must not already exist. It contains no required
authoring files and can be passed directly to `--scenario`; its ordinary streaming
policy is unchanged. Keep that exported content with a save that still needs its
unvisited authored inputs. The export is a content bundle, not a saved game or a
promise to support historical generator implementations.

Package metadata embedded in the initial save is bounded to 960 KiB, preserving
headroom in the existing 1 MiB journal-frame limit. Region indexes are chunked
separately. The compiler reports over-capacity metadata before publishing a
certificate; large catalog source files are not a guarantee their compiled form
fits a runnable saved package.

A creature recipe may declare `future_growth = { kind = "selected", source =
{ kind = "racial" } }`, or use a class source such as `{ kind = "class", class =
"warrior" }`. The other policies are `{ kind = "disabled" }` and `{ kind =
"authored" }`. Omitted authoring defaults to disabled; persisted recipes require
the policy explicitly. Controller identity never selects a future source.
NPCs grow only when their recipe explicitly enables a future source. Invalid
class references reject package compilation.

A recipe with `restoration = "authored"` and `future_growth = { kind =
"authored" }` may add `growth_schedule`, a list of Hit Die rows in the same shape
as `hit_dice`. Each earned threshold grows the next scheduled row with its
purchases and attribute choice; when the schedule is exhausted, earned XP is
held. A drained scheduled row regrows with the same choices. The complete
schedule is checked at compilation as if every row were owned, so an unfunded,
over-cap or ineligible row rejects the package. `hit_dice` plus the schedule
must fit the 256-HD limit. Body-package characters keep the scheduled rows as
future personal Hit Dice; see [the Rogue tuning plan](../plans/rogue-tuning.md). Changing the selected future source
does not replace an authored lost-HD restoration source or choices.

Actor records keep species/template IDs, owned advancement choices and mutable
state. Restore resolves those IDs against the pinned catalog and rebuilds derived
values; checkpoints and detached records do not repeat immutable definitions.
Restoration validates modifiers, effects, attack descriptors, actor clocks and
ownership before publishing a restored game. Procedural publication, terrain
mutations, knowledge, timers and active/frozen time remain ordinary journaled
simulation state. Revisiting a generated region never rerolls it.

### Runtime changes

Saved inputs are immutable snapshots with exact identities and hashes. Runtime
wizard mutations remain journaled, and each wizard entry records resulting
scenario validation status. World mutation APIs enforce structural consistency;
blocking an authored anchor or portal endpoint breaks scenario validation. Ordinary play, enabling
wizard access, and structurally valid edits do not. Rewind restores the target
structure and validation result, but never removes permanent wizard lineage.
Runtime edits never rewrite or automatically revalidate the source package.

Converted initial setups live under `scenarios/tests`. Test actions and assertions
remain in Python/Rust, with explicit stable fixture references. Memory-building
journeys, hidden changes, and wizard authorization/rewind operations stay in the
test harness. Rewind now returns to the package start, retaining its geometry;
tests assert restoration of runtime mutations and clearing of later knowledge.

## Named item recipes

A typed catalog can give an item additional creation policies in the same
source file. The following recipe references an existing arrow definition.

```toml
[item_recipes."rogue.generated_arrow"]
definition = "rogue.arrow"
equipment_generation = { kind = "weapon", curse_percent = 10, enchant_percent = 5, minimum = 1, maximum = 3 }
```

The base key remains available for ordinary creation. An explicit recipe
under the base key can replace that default. A recipe references a definition
directly and cannot chain through another recipe or replace physical fields.
For devices, set `capacity` on the device and `initial_charges` on a recipe.
Typed item definitions reject inline roll policies. Low-level archetypes
retain their combined authoring syntax and infer capacity from the upper
charge bound when unspecified.
The recipe range must fit the device even when a particular draw would fit.

## Item quantities and knowledge

See [items and character knowledge](items.md) for quantity-aware pickup/drop,
stack identity, randomized appearances, disclosed protocol fields, scenario
authoring, compatibility, and the versioned item profiling workload.

## Creature builds and arenas

Species, templates, owned advancement and natural/equipped attack declarations
are documented in [creature rules](creature-rules.md#authoring-creature-builds-and-attacks).
Use [arena evaluation](../development/arena.md) for the `mob-arena` example, bounded unattended
runs, pause/step controls, search and diagnostic workflows. Privileged advancement
and template commands are in [wizard tools](../development/wizard.md). Every edited package
needs revalidation, and an existing save retains its original content.

## Combat authoring

The default dungeon declares a four-HD human Warrior with explicit starting ranks,
shared-pool purchases and attribute advancement. Its paid choices are Rattling
Blow, Brace for Impact, another Heavy Weaponry rank and Measured Cut; its starting
ranks are Heavy Weaponry and Discipline.
Its iron greatsword is a separate equipped item; the species' natural attack is
an Impact strike. The scout uses a Light Weaponry racial build, the guardian
uses a two-HD Construct build with source-granted Impact protection, and the
wisp uses a Fire Elemental build with no equipment slots. Their health, skills,
defenses, protection and phases derive through the same creature rules used by
the arena. These actors have no separate flat combat path.


The manifest declares `factions` as faction names mapped to hostile faction names.
Optional `relations` declare `allies` and `wary` the same way, from a faction
to other declared factions; see [ecology](ai.md#ecology):

```toml
factions = { delvers = ["wolves"], wolves = ["delvers"], deer = [] }
relations = { allies = { wolves = ["ravens"] }, wary = { deer = ["wolves"] } }
```

A relation naming an undeclared faction, or a faction itself, is rejected.
[Behavior defaults and AI overrides](#behavior-defaults-and-ai-overrides) select
autonomous policy independently of those relationships.
Characters and actors declare combat through owned `creature` builds; an actor
archetype can provide the recipe, and an instance recipe replaces it as a whole.
A flat `combat` field is rejected at all three authoring boundaries.
Species, advancement and templates provide health, defenses, natural attacks and
protection; equipped weapons supply their independent attack definitions.
The default dungeon and bundled combat fixtures use these shared definitions.

AI actors require an owned creature build; a named profile, when supplied, must
exist. Unselected AI starting characters retain their authored inventory. The
selected character begins at an explicit input boundary even when its numeric ID follows an AI
actor. Ordinary actor decisions otherwise retain stable time/identity ordering.

Scripts do not create creature builds or infer combat attributes. A package
whose scripts end runs should give its starting characters builds, so combat
status and the outcome remain observable to clients. Exploration actors may
omit a build.

## Behavior defaults and AI overrides

The [AI reference](ai.md) owns runtime decision priority and remembered tactics;
these fields configure permissions, not a separate combat engine.

A species may author a `behavior` record. Its resolved policy contains
`disposition`, `idle`, `memory_ticks`, `doors`, `care`, `equipment`, `loot`,
`gold`, `flee_percent`, `investigate`, `alarm`, `group_tactics`,
`threat_targeting`, `bravery`, `danger_percent`, `use_ground`, `ambush`,
`ranged_style`, `home_range`, `pack`, `lookahead` and `hoard`. Omitting behavior gives conservative passive acquisition with
exploration, a 1,000-tick memory, no door use, care, equipment, looting or Gold
interest, a 25% Health flee threshold, and investigation of heard sounds, alarm
shouts, group tactics, threat targeting and ground use left on, bravery 50,
dangerous foes at 30%, keep-distance ranged positioning, a home range of 12,
packs followed, and the combat lookahead and hoarding on. Omitted
`investigate`, `alarm`, `group_tactics`, `threat_targeting`, `use_ground`,
`lookahead` and `hoard` fields default to on, and an omitted `ambush` to off. Disposition and the actor-active memory bound remain species-owned
through controller changes; see
[behavior and provocation](creature-rules.md#creature-behavior-and-provocation).

Manifest `ai_profiles` are partial overrides. They may supply any subset of
`idle`, `doors`, `care`, `equipment`, `loot`, `gold` and `flee_percent`; omitted fields
inherit the species' resolved defaults. Compilation resolves that combination
once to a concrete runtime policy. For example,
`rogue_hostile = { flee_percent = 0 }` disables low-Health fleeing without replacing any
species' idle or tool choices. A profile cannot replace disposition or memory.
Unknown names and invalid values are rejected. Scripts can switch a creature to
any of the package's profiles while playing with
[`ctx:set_profile`](scripting.md#effects), resolved against its species in the
same way.

| Field | Meaning |
| --- | --- |
| `disposition` | `passive` normally requires hostile provocation, with direct acquisition for awake lair residents; `mean` directly acquires an eligible visible foe; `greedy` collects known Gold it can safely reach and otherwise acquires as `mean` does; continual-Stealth awareness can gate eligibility |
| `idle` | `explore` permits autonomous exploration and useful-item detours; `wait` forbids all idle movement |
| `memory_ticks` | Actor-active engagement memory, from 0 through 1000000 inclusive |
| `doors` | Permit opening reachable known doors; anatomy or creature kind never infers this permission |
| `care` | Permit useful ordinary self-care with owned abilities and known finite consumables |
| `equipment` | Permit useful known equipment changes through ordinary equipment actions |
| `loot` | Permit bounded pickup of personally known, useful equipment and supplies |
| `gold` | Permit pursuit and pickup of personally known reachable Gold after self-preservation and retaliation, before idle exploration |
| `flee_percent` | Low-Health flee threshold from 0 through 100 inclusive; 0 disables that threshold |
| `investigate` | Heed heard sounds by installing an alert even when not `mean`; default on. See [sound](ai.md#sound) |
| `alarm` | Shout to allies on first engaging a foe, waking them; default on |
| `group_tactics` | Coordinate with visible allies: approach free sides of a target, hold back when allies have them all, step clear of an ally blocking a ray, retreat toward allies; default on. See [group tactics](ai.md#group-tactics) |
| `threat_targeting` | Choose among visible foes by threat and switch only for a clearly better one; default on. See [judgment](ai.md#judgment) |
| `bravery` | 0 through 100; scales how much fear moves the flee threshold, and 100 is fearless; default 50 |
| `danger_percent` | 0 through 100; a foe taking this share of maximum Health in one bout is remembered as dangerous, and 0 remembers none; default 30 |
| `use_ground` | Close a door behind it when fleeing, if `doors` allows, and hold a doorway or corridor cell when outnumbered; default on |
| `ambush` | On an alert with no foe in view, wait beside a door on the sound's side instead of investigating; default off |
| `home_range` | 0 through 256; idle wandering keeps within this many king moves of home, and a creature farther away walks back; 0 wanders anywhere; default 12. See [home, packs and patrols](ai.md#home-packs-and-patrols) |
| `pack` | While idle, follow the pack's leader if the creature belongs to a pack; default on |
| `lookahead` | In combat, weigh attacking now against stepping to a cell with a better attack, by its own attacks' expected damage; default on. See [combat lookahead](ai.md#combat-lookahead) |
| `hoard` | A greedy creature that collects Gold carries it home, leaves it there and fights a foe near it; default on. See [hoarding](ai.md#hoarding) |
| `ranged_style` | `keep_distance` steps back from a target closing in while a ray keeps it in range; `default` steps out of melee once; default `keep_distance` |

`wait` still permits useful care, equipment changes, pickup underfoot and
opening reachable doors when the corresponding policies allow them. It does not suppress hostile acquisition,
remembered pursuit or combat. Exploration uses the actor's own current senses,
known routes and deterministic visit history; unseen players, terrain and item
identities cannot supply goals. Door and stair permissions still constrain routes.

Loot is need-based rather than indiscriminate. An actor may seek known useful
equipment, one healing consumable reserve, and known supplies sufficient for one
payable use of a safe owned healing ability. An actor with required nutrition may
also keep one food reserve. Already held stock counts toward these limits;
unidentified effects, unusable gear and excess supplies do not become loot goals.
Eating requires known food and current personal hunger; visible danger or an
active engagement takes priority over opportunistic eating. Existing food and
ordinary consumption rules apply. Useful-item looting adds no identification or
food economy. The independent `gold` policy selects ordinary currency stacks,
using only the actor's own disclosed surroundings and known routes; it does not
inspect hidden purses, infer magical identities or create a separate hoard ledger.
Species defaults and partial overrides compile to one concrete boolean; saved
policies require the field explicitly. Carrying gold does not grant this policy.

The [Rogue policy matrix](../play/rogue.md#species-idle-policy) owns that package's
provisional species choices. The first dungeon enables all four tool policies for
humans and ruin scavengers, leaves the stone construct waiting without tools, and
lets the fire wisp explore without tools. Its shared `tactical` profile overrides
only the 25% flee threshold. Arena humans also have explicit tool-using defaults;
`sparring` keeps its explicit tool permissions and zero flee threshold. The
build-free `two-room` exploration package has no species policy to author.

## Cell illumination

Regions accept `lit = true` (the default), or `lit = false`, plus sparse overrides:
`lighting = [{ at = [4, 2, 1], lit = true }]`. Coordinates must lie within the
region's stored bounds (including a chamber's shell). Duplicate cell overrides
are rejected. Illumination is independent of terrain and survives region eviction,
resume, replay and rewind. See [three-dimensional sight](../architecture/perception.md#ambient-illumination-and-local-awareness)
for how lighting controls perception and [generation recipes](generation.md)
for generated room lighting.

## Verification and performance boundaries

The unique-retrieval ledger independently admits at most 4,096 eligible entry
receipts, including entries while the Amulet is already carried. Exhaustion
refuses an entry atomically; it is not a terminal floor or victory. See
[unique retrieval](../../crates/simulation/src/unique_retrieval.rs).

The [scenario integration suite](../../crates/server/tests/it/scenario_packages.rs),
[package reference check](../../scripts/test_scenario_references.py) and actual-process
package tests cover strict loading, source normalization, replay, restart and
rewind. Package invariants also exercise atomic rejection and retry receipts.
Validation deliberately distinguishes sampled generated worlds from proof over
all seeds. Performance workloads distinguish source parsing, construction,
authoritative play, explicit durable flush and restart; neither a disconnected
large package nor a fast command call establishes exploration or disk latency.
See [performance measurement](../development/performance.md) for workloads, historical
evidence and unresolved persistence tails.
