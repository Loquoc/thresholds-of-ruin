# Scenario atmospherics

Original rollout design for scenario authors and the server, Text, ASCII,
headless and 3D maintainers. Use the [current package reference](../reference/scenario-packages.md)
and [script interface](../reference/scripting.md#build-time-region-dressing) for shipped syntax.
The proposed fragments below are design material, not current authoring instructions. A biome supplies reusable atmospheric defaults.
The server decides which shared details exist and which an actor perceives.
Clients choose their words, glyphs, meshes and emphasis. The design target is
a player who can switch clients halfway through exploring a place and still
recognize it. This proposal refines the place portion of the
[shared presentation plan](presentation.md). Format decisions and starting
implementation require maintainer approval.

## What an author writes

These are proposed TOML fragments. The first two recipes use the same relief
operation from the common vocabulary. An author of a scenario that uses the
built-in presets would only need the zone assignments at the end.

```toml
[biomes."cave.limestone"]
form = "shell.sculpted"
surface = "stone.limestone"
finish = "finish.damp"
sound = "ambient.drip.occasional"

[[biomes."cave.limestone".decorations]]
id = "wall_folds"
pattern = "relief.ribs"
on = "lateral"
coverage = "sparse"

[biomes."tube.volcanic"]
form = "shell.sculpted"
surface = "stone.basalt"
finish = "finish.matte"
sound = "ambient.quiet"

[[biomes."tube.volcanic".decorations]]
id = "floor_folds"
pattern = "relief.ribs"
on = "support"
coverage = "sparse"

[zones.lower_gallery]
biome = "cave.limestone"
atmosphere.sound = "ambient.quiet"

[zones.old_lava_tube]
biome = "tube.volcanic"

[zones.smooth_cave]
biome = "cave.limestone"
decoration_overrides.wall_folds.enabled = false
```

Give the author one precedence order. The world selects a default recipe.
A zone or named, authored/generated area may select another. The most local
selection supplies the recipe. Field overrides then apply from world to zone
to area to face, within the fields each scope can own. A face can select its
finish or surface, while air and sound belong to an area. A named decoration
rule can be replaced or disabled locally. Reject duplicate assignments at
equal precedence. Rule IDs are local to the selected recipe. An override of
an unknown rule fails validation. Resolve overlaps to one surface and dominant finish per face plus a
bounded list of distinct marks. A physical change such as a door opening
removes marks with their supporting face.

Reconcile biomes explicitly with existing `zones.*.terrain` (`TerrainAssets`)
and `CellView.asset` assignments. Today `adapt.rs` attaches `terrain.floor` to
open cells and `terrain.wall` to solid cells, and `scenario_package.rs`
validates every terrain asset against the region's `themes` for structural
palette forecasting. A package or zone with no biome declaration keeps its
established `terrain` assets and presentation defaults unchanged. When a zone
declares a biome, its recipe supplies the styled surface/form presentation and
participates in the same theme-based palette forecast without reading region
contents; explicit `zones.*.terrain` entries remain a fallback for clients or
fields that only read legacy terrain assets. Because `tor_world::Material`
currently defines only `Stone`, substrate compatibility validates against
`Stone` now and expands as additional physical `Material` variants land.

Use `on` only for generated placement on exposed solid faces (faces bordering
open space through a physical adjacency). Regions have no global up axis,
portals apply any of the 24 proper cube rotations, and gravity is authored per
region or per cell ([geometry](../architecture/geometry.md)). Therefore `on`
must not hardcode `+Z` as a floor:

- **Gravity-relative selectors** (`support`, `overhead`, `lateral`, `any`)
  resolve against the local cell's gravity vector (falling back to the region's
  gravity). Under ordinary `[0, 0, -1]` gravity, `support` matches `+Z`,
  `overhead` matches `−Z`, and `lateral` matches `±X/±Y`. Under rotated gravity
  such as `[1, 0, 0]`, `support` follows the actual supporting face (`−X`). In
  explicit zero gravity (`[0, 0, 0]`) or regions with no gravity, `support`,
  `overhead` and `lateral` match nothing; use `any` or an explicit local-axis
  selector instead.
- **Explicit local-axis selectors** (`+x`, `-x`, `+y`, `-y`, `+z`, `-z`) select
  a face in the region's authored cell frame when a zero-gravity or
  gravity-less space intentionally wants coordinate-aligned dressing.

A single solid cell can contribute more than one eligible face. Carry the
chosen face normal through portal transforms when projecting it to an observer,
so clients (including 3D cave builders, which currently inspect observer
`IVec3::Y`) never infer orientation from observer axes. When an author places a
mark on an exact face, that face already specifies the attachment and needs no
selector.

Split procedural cosmetics from server-stored face state. Purely procedural
biome decorations (such as sparse `relief.ribs`) are derived deterministically
in `client-common` from `(cell_key, face_normal, recipe)` once the server
discloses the cell, its visible-face mask and its area recipe. The server does
not store, clip or stream procedural patch geometry. Only **explicitly authored
face marks** and **runtime-mutated faces** (such as excavation cuts) live as
sparse server face overrides, which supersede procedural biome decorations on
those faces.

The shared facts for these ribs are their pattern and the faces they cover.
The 3D client can continue the grain across those faces. Text can describe
low folds underfoot. Neither needs to know which way lava once flowed.
An arrow pointing to an exit would require an authored, perceivable bearing
with gameplay-facing inspection. The first version has no generic direction field.

## A small working vocabulary

The proposed assets are semantic names, English descriptions and shared
procedural operations. A name does not require an image, audio file, model or
glyph. The current dotted resolver already lets clients use progressively
broader parents. Use that lookup within each typed field. A new scenario name
needs a known, compatible fallback and may supply original singular/plural
wording. An ASCII client can express a cosmetic through inspection or omit it
from its map. This refines the earlier proposal that every trait needs a map
glyph and colour. [Existing palette and vocabulary](../reference/protocol.md#asset-palettes)

| Ingredient | Proposed starting values | What a client can describe or construct |
| --- | --- | --- |
| Surface | `stone` with `limestone`, `basalt` and `granite` children, `earth` with `clay` and `sand`, `wood`, `metal`, `plaster`, `ice` | Pale layered limestone, charcoal basalt, gritty earth, boards with visible grain, dull metal, flaking plaster or a frosted surface. The physical substrate must admit the selected appearance. |
| Form | `shell.sculpted`, `shell.cut`, `shell.coursed`, `shell.planked`, `shell.packed` | Continuous natural rock, hewn rock faces, laid courses or paving, joined boards, compacted ground. Vary joint size or width using the same construction. |
| Finish and tone | `finish.matte`, `finish.damp`, `finish.worn`, `finish.painted`, `finish.frosted`, plus a small named tone set such as pale, charcoal, rust, green, grey and white | Damp highlights, polished wear along a route, white-painted boards, dull frost or rust stains. Tone is a parameter and can be omitted. The actual light and thermal state stay authoritative. |
| Attached marks | `relief.ribs`, `relief.incised`, `mark.band`, `mark.stain`, `mark.wear`, `cover.scatter`, `cover.growth` | Folds or flutes, shallow carved lines, a waterline or border, seepage or soot, exposed substrate, embedded grit/leaf litter, clinging roots/moss. Select a tint and connected extent as needed. A repeated geometric carving can use the same incised operation throughout a wall run. |
| Attached formations | `formation.crystal`, `formation.spire`, `formation.rubble` | A crystal cluster bedded in rock, a tapering stone formation, accumulated rocky fragments. Reuse the 3D cave builders. The parent surface supplies material unless the formation specifies one. Decoration carries no pickup target. |
| Area sensations | `ambient.quiet`, `ambient.drip`, `ambient.wind`, `ambient.leaves`, `ambient.water`, `ambient.echo`. Optional scents `scent.earth`, `scent.wood`, `scent.stale`, `scent.wax`. Air can feel cool, still, breezy or close | Water ticks against stone, a soft rustle overhead, a general wash of moving water, a lingering wax smell. Intensity and recurrence can vary. Hearing a source, identifying a poison, or locating a creature requires a disclosed gameplay cue. |
| Exposure and diffuse effects | `exposure.enclosed`, `exposure.sheltered`, `exposure.open`, `effect.haze` | Distinguish a cellar, a sheltered woodland path and open sky even in a place without visible walls. Optional haze can soften the distant colour. Cloud, canopy, heat shimmer and grey mist can specialize these values when a fixture uses them. Sky or haze appearance grants no daylight, obscuration, flight or weather effect. |

Each new built-in value needs a named scene that exercises it, a short
description, and a fallback a client can render today. Scenario-specific prose
and names can live in the package. Add a new procedural operation only when
the existing operations cannot express the witnessed difference. Most presets
below are data combinations. Build a preset when its scenario or coverage
fixture lands. Asset forecasting must not eagerly construct every mesh or load
an audio pack.

For a weathered white house, start with wood, a planked form and a painted
white finish. Place a `mark.wear` along the threshold to expose the underlying
grain, and a damp `mark.stain` at the foot of the siding. Apply the finish
first, then reveal the substrate through wear, then apply deposits and stains.
The text client can describe all three if asked about that face. Add
`mark.wear` with this fixture. Other fixtures can reuse it on paving or metal.

## Presets and scene coverage

The descriptions below are proposed, original player-facing examples. For the
three rock presets, the first test is whether a player standing in the same
corridor can tell them apart. Cave air, enclosure and relief follow the surface
that was actually observed. A room's name comes from authorized place knowledge.

| Preset or combination | Ingredients and description | First use |
| --- | --- | --- |
| **Sculpted crystal cave** (`cave.sculpted`) | A continuous faceted rock shell. Crystals cluster and short stone spires rise at the wall foot, with occasional rubble on the floor. Teal and violet distinguish clusters where visible. | Vocabulary for the **current 3D cave structure**. Use its familiar silhouette as the baseline. |
| **Natural limestone caves** (`cave.limestone`) | Pale damp limestone, thin mineral bands and shallow flowstone ribs on walls. “The pale wall is ribbed in folds of wet stone.” | Cave gallery, natural passages and a mine breaking through to older rock. |
| **Cooled volcanic tubes** (`tube.volcanic`) | Matte charcoal basalt, broad shallow floor folds, sparse rust-coloured stains. “Low folds wrinkle the dark stone underfoot.” | Cooled tubes in a volcanic branch or the approach to a volcanic setting. |
| Dungeon and maze | Cut or coursed stone with worn floor edges and little decoration. “Square-cut blocks border the passage. The floor is smooth underfoot.” | Rogue rooms, corridors and maze levels. NetHack's ordinary dungeon, mazes, Sokoban and retro rooms can reuse it. |
| Mine and settlement | Cut rock and darkened wood. Parallel tool cuts at a workface give way to planking and packed earth where inhabited. | NetHack's Gnomish Mines and Minetown, Zork's coal mine. Barricades, props and passage widths come from the view. |
| Fortress, worship and burial | Coursed stone. Vary joint scale, incised borders, soot and local wear. “A line of chevrons crosses two courses of stone.” | NetHack castles, temples, tombs, sanctums and representative quest interiors. Altars, shops, thrones, fountains, graves and drawbridges use ordinary features or entities. |
| Forest, clearing and exposed heights | Packed earth and leaf scatter, rustling canopy, open or sheltered exposure. The same path becomes brighter only where the view supplies light. Bare stone, wind and open sky serve a canyon rim. | Zork's surface forest, clearing and canyon overlook. Trees, visible cliffs and climbable branches use scenery with actual topology or authored landmarks. |
| House and cellar | White-painted planks over a wood exterior, worn boards in the living spaces, cut stone and stale air in the cellar. “The white paint has worn through along the grain.” | Zork's white house and its transition underground. Mailbox, boarded window, rug and trapdoor use disclosed objects or scenery according to their actual interactions. |
| Waterworks, riverbank and marsh | Worn masonry and a band at a former water level for a dam. Use damp earth, dark growth and exposed water sound at a bank or marsh. “A pale line crosses the old brickwork.” | Zork's dam, reservoir and river. NetHack's swamps, pools and Medusa setting. Water level, boats, current, bridges and swimming use real state. |
| Elemental regions and open planes | Earth reuses cut stone and grit. Fire reuses volcanic stone and charcoal tones. Air uses open exposure with wind or haze. Water uses the disclosed water environment and moving-water sounds as appropriate. Broad pale paving and incised borders serve Astral temples. | NetHack's Gehennom and endgame. These are separate recipes for a hot, icy, flooded or open location. A cooled basalt preset cannot create lava. Air/Water/Astral scenes must work when no ground face is perceived. |
| Other occupied and unusual rooms | Tiled or boarded settlement surfaces, stains, growth and waxy deposits cover shops, hives, courts and deserted rooms. An ice cavern can reuse the sculpted shell with a frosted finish. Reuse carved stone, wood or exposed terrain across quest branches. | NetHack special rooms and quests. Monster species, shop ownership, boulders, ice traction, traps and active sounds come from their respective systems. |
| Chapel threshold, nave and vestry | Weathered stone and wood at the Lychgate. Worn stone with an incised floor border in the Nave. Wood and wax in the Vestry. “The stone is smoother between the worn lines of the border.” | The three material locations in the shipped Haunted Chapel. The Vestry's dagger and veil incense remain perceivable, usable items. |
| Grey nave | Compose ordinary atmosphere values to suit the author's vision of the Ethereal Plane. One treatment uses pale tones and quiet. Another adds a diffuse effect, so “The outlines nearby fade to grey.” Only apply surface finishes where actual terrain is disclosed. | The chapel's fourth region. Receiving a glimpse of the ghost, learning a plane name and shifting into the Grey nave are three different observations. |

Rogue coverage is tied to the project's 5.4.4 reference. Require unchanged
seeded layouts, monster and item placement, dark-room visibility and disguised
secret doors. Bare patches cannot betray concealed doors. Test an ordinary room,
a maze, a dark corridor and a round trip between levels. Bundled targets are
[the Rogue package](../../scenarios/rogue/scenario.toml) and
[exploration-only Rogue](../../scenarios/rogue-exploration/scenario.toml).
[Original room generation](https://github.com/phs/rogue/blob/c7c119f893bd2f8255f2ad78d58a32664ddb9a97/rooms.c)

For NetHack use the 3.6.7 branch and special-level families as design witnesses.
Exercise Minetown built into a mine, Sokoban using ordinary dungeon dressing,
a temple on the Astral Plane, air with no supporting floor, and cooled basalt
beside an actual lava hazard. A hive's occupants and a vault's contents can
affect sounds in the reference game. A biome ID sent early would spoil that
information. Use the server's sensory event when such a sound matters.
[Dungeon branches](https://github.com/NetHack/NetHack/blob/NetHack-3.6.7_Released/dat/dungeon.def) · [Mines](https://github.com/NetHack/NetHack/blob/NetHack-3.6.7_Released/dat/mines.des) · [Terrain](https://github.com/NetHack/NetHack/blob/NetHack-3.6.7_Released/include/rm.h) · [Conditional sounds](https://github.com/NetHack/NetHack/blob/NetHack-3.6.7_Released/src/sounds.c)

Use Zork I for the house, forest path, clearing, canyon vista, underground maze,
mine, temple, dam and river. Walk the route from clearing to house to cellar in
both directions. A visible board, an operable window and a path toward a
particular tree must be distinguishable across clients. Provide an authorized,
inspectable description when a distant vista matters beyond ordinary cell
range. The dam can change the sound in the Loud Room and the mine can give a
directional warning. Test the same rooms before and after their relevant state
changes. A permanent sound bed cannot stand in for that clue. The original
mainframe Zork's volcanic ledges, views at balloon heights and bank supply
additional witnesses for layered surfaces, vistas and readable signs. Coverage
here concerns atmosphere. Other systems own room actions and puzzles.
[Zork I rooms](https://github.com/historicalsource/zork1/blob/master/1dungeon.zil) · [Zork I room actions](https://github.com/historicalsource/zork1/blob/master/1actions.zil) · [Mainframe rooms](https://github.com/historicalsource/zork/blob/master/dung.mud)

For the Haunted Chapel, exercise the actual Lychgate, Nave, Vestry and Grey
nave. The existing first-entry chill is a one-shot script beat. A returning
player can notice the worn border without replaying it. Preserve separate
material-side, glimpse, shifted and Lore-informed views. The present 3D ghost
optic recognizes public descriptive wording. Migrate that lookup to an explicitly
disclosed composition at the same knowledge boundary, with the same outcome
for a player and a spectator authorized to watch that actor.

Treat a plane as another place an author can describe with the common
vocabulary. The author can combine tone, sound, air and optional visual
effects. A plane requires no particular effect. A player who fails the
Lore check and one who succeeds can receive the same perceptible atmosphere
and different place descriptions or names. A glimpse restricted to one
attacker supplies only that attacker's appearance. Test a plane treatment
without haze and a material location reusing one of its cues. Clients take the plane name and its
gameplay properties only from the corresponding authorized facts.
[Chapel package](../../scenarios/haunted-chapel/scenario.toml) · [Haunting script](../../scenarios/haunted-chapel/scripts/haunting.luau) · [Planes](../reference/planes.md)

## Implementation sequence and acceptance

### When players change the scenery

The compiled recipe is immutable. The scenery a player encounters is mutable
world state. A future pickaxe is a useful acceptance case. Begin with a
damp limestone wall bearing old flowstone. Excavation removes a solid cell.
The hole opens into fresh stone. Later the player breaks through into an older
cave. The two excavations change the world and the descriptions players receive.

| After the action | What should be true in play |
| --- | --- |
| First cut | The old wall patch ends at the opening. Newly exposed stone faces inherit the actual substrate and the treatment for the operation, such as `shell.cut` with shallow `mark.tool` nicks. Text can say “A short cut opens into the limestone. The pale faces are scored.” ASCII shows the actual opening and offers the face description in inspection. 3D removes the old face and dresses the new shell. |
| Extend the passage | The next cut continues the excavation. Describing or revisiting its length should not produce a new room name or repeat an entry event for every cell. A player inspecting the surviving original wall can still find the old flowstone there. |
| Break into the old cave | Fresh cuts meet the cave's existing rounded surfaces at the breach. The cave's previous finishes and identity survive. Its sights, sounds and objects become available only through their normal perception rules. |

Integrate at the committed terrain-change boundary. Compare the old and new
solid/open adjacencies around the edit, through physical links where applicable.
Drop any sparse face overrides whose supporting faces disappeared, clip any
explicitly authored multi-face marks where they were cut, and preserve
unrelated overrides. Apply the scenario's treatment for excavation as sparse
face overrides on the newly exposed surfaces only; those overrides supersede
procedural biome decoration on the new faces without requiring the server to
store or clip procedural patches. Scope an optional passage-level cue to the
changed passage as well as its faces, so a scenario can describe what the place
has become. Default to the substrate's newly exposed appearance when no
treatment is authored. It would be surprising to find ancient flowstone or a
painted frieze already covering the inside of a freshly opened wall.

Use the same persisted face override when an action changes an appearance
without changing topology, for example when a player carves a mark into a
surviving wall. Give the `mark.tool` family its first fixture in the excavation
case. A shallow tool mark can use the incised-line renderer. The appearance
can identify a worked face without naming who worked it. A player's excavation
does not by itself reassign an authored room, a portal or a navigation target.

Keep a compact record of the changed passage and its exceptional faces against
the compiled defaults. Commit or abort the geometry and appearance change
together. A failed strike leaves both alone. Filling a passage and digging
it out again creates new surfaces at those coordinates. Reuse the existing
world revision, region persistence and observation invalidation paths.
Describe the resulting surface to an arriving observer. The identity of
the digger, the tool used and the time of the action require independent evidence.
Last-seen map knowledge stays stale for an absent observer until normal
perception refreshes it. Recheck memory, reconnect, eviction, save/reopen,
replay and rewind across the cut.

Treat excavation as one producer of this general surface update. Later
construction or destruction can use the same boundary. The atmospherics slice
can exercise removal and new exposure through the existing wizard
`SetWall(false)` path. A generic wizard edit supplies the bare-exposure
default. Test tool dressing separately with an explicitly identified operation.
When a playable
digging action is introduced, add a full pickaxe-to-observation process test
for the same sequence. [World terrain edit](../../crates/world/src/topology.rs) ·
[Region streaming](../../crates/simulation/src/streaming.rs) · [Geometry](../architecture/geometry.md) ·
[Persistence](../architecture/persistence.md)

### Delivery order

Split delivery into two phases so area styling and the three-cave checkpoint
land without blocking on mutable face storage, per-face sight changes or save
schema churn.

#### Phase 1 — Area atmospherics, rock presets and cross-client styling

1. **Catalog, authoring and `zones.*.terrain` reconciliation.** Extend the
   single Rust scenario compiler (`scenario_package.rs`, `save_scenario.rs`)
   and its bounded immutable content bundle. Keep existing `zones.*.terrain`
   (`TerrainAssets`) assignments meaningful as the unstyled/legacy fallback,
   and forecast biome vocabulary IDs through the same structural theme palette
   channel without reading region contents. Validate substrate compatibility
   against `tor_world::Material` (currently `Stone`, expanding as new backend
   materials land). Resolve dotted fallback and same-field overrides once,
   intern names, validate references and gravity/axis `on` selectors, and bound
   rules, values and description bytes before allocation. Give declarations
   stable identities and canonical ordering. Deliver the three rock recipes
   (`cave.sculpted`, `cave.limestone`, `tube.volcanic`), the authoring examples
   above and focused rejection tests for invalid parents, incompatible fields,
   duplicate rules and excessive sizes. Verify equivalent authored and
   generated inputs.
   [Scenario compilation](../architecture/scenario-compilation.md)

2. **Shared lookup, deterministic placement and area transport.** Expose typed
   descriptors with safe parent and unknown-value fallbacks through
   `client-common`, along with a pure deterministic cosmetic placement rule
   keyed by `(cell_key, face_normal, recipe)` so Text, ASCII, headless and 3D
   agree on procedural biome decorations without server-stored patch geometry.
   Send area recipes and area cues (sound, scent, air, exposure) with existing
   full observations and atomic deltas; IDs, forecast contents and ordering
   must not reveal hidden areas or true plane identities. Cosmetic sound in a
   dark area is possible when the observer can hear it; never restore a current
   smell, actionable target or sound from map memory. Text selects a few
   visible facts on entry, groups contiguous marks, recalls stable descriptions
   on return, and serves `look`, `listen` and `smell` through existing
   interaction paths. ASCII keeps its ordinary terrain glyph, tactical colour,
   hit target and overlay priorities, surfacing cosmetics in inspection. Give
   authorized spectators the same observed scenery as the followed actor.
   [Clients](../architecture/clients.md) · [Protocol](../reference/protocol.md#asset-palettes)

3. **Adapt the 3D cave before adding another terrain renderer.** Wrap the
   existing continuous noise-displaced, faceted rock surface as `shell.sculpted`.
   Retain shared edge coordinates across chunks, current/light/memory masks,
   camera cutaway and depth/shadow behavior. Map the present cell-seeded crystal
   clusters, stalagmites and rubble to the three formation values, migrating
   face-orientation checks away from hardcoded observer `IVec3::Y` to projected
   face normals. Use a single placement owner per area to avoid double dressing
   existing caves, and keep the existing presentation for unstyled areas.
   Crystal highlights obey current physical lighting and never grant visibility.
   Render limestone ribs and basalt folds with one relief operation attached to
   the parent face. Cover a camera cutaway, seam between chunks, sparse and
   dense patches, remembered rock, dark adjacent terrain and a real stair
   landing. Inspect connected frames on both sides of the change.
   [Cave implementation](../../crates/client-3d/src/cave.rs) · [3D art direction](../art/3d-art-direction.md)

   **Phase 1 checkpoint:** one generated passage rendered as the existing
   sculpted cave, natural limestone and cooled basalt, with identical gameplay
   geometry in each run. A player can distinguish them in Text and 3D, inspect
   the same mark in ASCII, and play all three with decoration hidden.

#### Phase 2 — Visible-face projection, sparse face overrides and mutable scenery

4. **Per-face sight mask and sparse override transport.** Extend
   `sight3d` / `sight3d_fast` to emit a 6-bit visible-face mask on visible
   solid `SightCell`s. Today `sight3d_fast` already computes `exposed_faces(o)`
   and tests `scene.sees(point)` per face, short-circuiting with `(0..6).any(...)`;
   accumulating all visible exposed faces on `WALL` cells produces the exact
   observer-frame mask (and `SightCell.rotation` maps cleanly between local and
   observer frames). Current helpers in `client-common/src/surfaces.rs` derive
   surface roles only from disclosed neighbors; visibility of a cell alone does
   not authorize all six visual treatments. Project sparse authored or mutated
   face overrides only for faces set in that mask, transform normals into the
   actor's observation frame, and prevent visual stains from appearing through
   body awareness alone. Distinguish current observations from authorized
   last-seen map appearances, and exercise client switching, stream
   replacement, spectator redaction, rotated portals, opposite-face walls and
   dark-room cases. Review protocol, compiled and save format effects
   separately and obtain approval before a breaking decision.
   [Perception](../architecture/perception.md)

5. **Mutable scenery and authored face overrides.** Store sparse exceptional
   faces keyed by `(supporting_solid_cell, local_outward_normal)` as part of
   the region/save lifecycle. Explicit authored marks and runtime mutations
   (starting with wizard `SetWall(false)` bare exposure and an identified
   excavation treatment with `shell.cut` / `mark.tool`) write to this same
   bounded representation, superseding procedural biome decoration on affected
   faces. Account for rotated portals, shared walls, multiple floors, zero
   gravity, non-standard gravity vectors and areas without registered rooms.
   Prevent decoration from narrowing real openings, blocking stairs or exposing
   an undiscovered feature through a change in density. Exercise unloaded
   regions, restart, replay and rewind.
   [Spatial ownership](../architecture/spatial-registry.md)

6. **Prove coverage and cost before expanding the library.** Apply recipes to
   Rogue and the shipped Chapel in independent authoring changes. For NetHack
   and Zork, use small original scenario fixtures covering the matrix above.
   Pair each new reusable operation with a fixture and an expected observer
   description. Register an explicit feature dependency for any future vista,
   legible inscription or dynamic source whose required interaction/perception
   does not yet exist. In one real-process run, drive the same seed and route
   with Text, ASCII and a headless observer, then verify the independent 3D
   client on that route. Compare topology, actions, timing, AI and loot with
   atmosphere enabled and omitted. Check selected faces, unknown dotted values,
   stale palettes, transitions, scripted clues and disclosure equality in
   paired worlds differing only in hidden facts. Regenerate affected
   certificates and versioned goldens through their normal writers.

   Use release comparisons for an unstyled Rogue floor, a dense decorated
   cave, a long marked wall visible in pieces, and a connected 3D walk across
   a chunk seam. Record `sight3d_fast` visible-face mask overhead, server
   observation time and encoded snapshot/delta bytes, save bytes, override
   counts, client frame time and rebuilt chunks. Report p50/p95/max, sample
   count, machine fingerprint and failures. Require zero new override records
   for an unstyled area, zero scenery changes on an unchanged view, no
   six-record allocation per ordinary cell, and invalidation confined to
   affected chunks and seam neighbors. Record the baseline and agree timing and
   byte regression thresholds before accepting the rollout. Run affected layer
   and real-process tests and the independent native-client checks under the
   project's testing policy.
   [Testing](../development/testing.md) · [Performance harness](../development/performance.md)

Expand the catalog when a later fixture demonstrates a missing distinction.
