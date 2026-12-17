# Biome & Atmospherics Redesign Plan (Post-PR #163)

This accepted plan defines the redesign of the biome and atmospherics pipeline
starting from `main` after PR #163 (`feat/biome-transitions-organic-geometry`).
[Current status](../status.md) and the [scenario packages reference](../reference/scenario-packages.md)
own currently implemented behavior; each milestone below requires explicit
maintainer authorization before starting. Names in this design record are
historical: see the shipped [`dress_region` hook](../reference/scripting.md#build-time-region-dressing)
and [runtime style and face effects](../reference/scripting.md#effects).

## 1. Architectural Decisions

| Area | Decision |
| --- | --- |
| **Wire Protocol** | Strictly semantic tokens over `tor-protocol` (`AtmosphereView` / `FaceOverrideView`). Keep the protocol client-agnostic; make every semantic axis orthogonal and honored by clients. |
| **Vocabulary Validation** | Shared canonical token registry in `tor-protocol`: known tokens validated strictly (typos fail `tor-scenario validate`), unknown dotted child sub-tokens require a valid known parent and emit a validation warning. |
| **TOML Schema** | Expressive, low-friction TOML: (1) biome inheritance (`extends = "..."`) and compact inline decoration syntax (retiring fragile `decoration_overrides.<id>`), (2) ordered/layered `[[areas]]` (later or higher-priority area wins on overlap), (3) `[biomes]` allowed in `modules = [...]` catalogs, (4) sparse `[[face_overrides]]` authorable directly in region TOML. |
| **Built-in Presets** | Generalize `chapel.*` into reusable presets (`hall.archway`, `hall.stone`, `room.timber`, `hall.misty`) and add 3 general-purpose built-ins: `mine.timber`, `catacomb.stone`, and `warren.rough`. |
| **Luau Scripting** | Support both phases: (1) deterministic region-build Luau dressing (`on_region_build`, running after floor population so it can inspect rooms, corridors, stairs, darkness, doors/traps, cross-depth continuity, and optional monster ecology), and (2) coarse-grained runtime effects (`set_area_style`, `set_cell_biome`, `set_face_override`, `clear_face_override`). |
| **3D Client & Readability** | Single data-driven `BiomeVisualDef` table + 4-family parameterized `cave.wgsl` shader; wire all orthogonal semantic axes (`finish`, `effect`, `exposure`, `tone`, `FaceOverrideView`); enforce calm floor-vs-wall hierarchy, minimum luminance floor for dark biomes, per-cell occlusion height, procedural-material secret doors, minimap biome tinting, and PR #163 seam/grounding/stair fixes. |
| **Cross-Client & Scenarios** | Unify `client-text` so `observation.atmosphere` supersedes the legacy `Fabric`/`Theme` generator on styled regions; migrate `understone-passage` and `haunted-chapel`; add a biome showcase mode to `client-3d` gallery; author a rational multi-biome Luau script for `rogue`. |

## 2. Orthogonal Semantic Axes & TOML Schema

Every semantic axis has a clear, non-overlapping role across Text, ASCII, and 3D:

- **`form`**: Structural geometry & masonry (`shell.sculpted`, `shell.coursed`, `shell.planked`, `shell.cut`, `shell.packed`).
- **`surface`**: Base material palette & procedural pattern family (`stone.*`, `earth.*`, `wood.*`, `metal.iron`, `ice.glacial`, `plaster`).
- **`finish`**: Micro-roughness & weathering (`finish.matte`, `finish.damp`, `finish.worn`, `finish.painted`, `finish.frosted`), wired into `cave.wgsl`.
- **`tone`**: Calibrated color & lighting mood tint (`pale`, `charcoal`, `slate`, `ochre`, `moss`, `rust`, `frost`, `iron`, `violet`, `warm`, `grey`).
- **`exposure`**: Ambient/sky fill (`exposure.enclosed`, `exposure.sheltered`, `exposure.open`).
- **`effect`**: Orthogonal environmental overlay (`effect.haze`, `effect.dust`, `effect.embers`, `effect.chill`)—never replaces `surface`.
- **`sound`, `scent`, `air`**: Sensory atmosphere for Text/ASCII.
- **`decorations`**: Deterministic procedural rules (`pattern`, `on`, `coverage`, optional `tone`), honored faithfully across clients.

## 3. Authoritative World State & Protocol Stability

1. Store deduplicated per-region style tables and compact per-cell style indices in `tor_world::Region` alongside sparse `face_overrides` (`O(1)` lookup, save-persisted).
2. Sort active `Observation::cell_styles` canonically before assigning `u8` indices so FOV changes do not thrash protocol deltas, and raise/prioritize `MAX_CELL_STYLES`.

## 4. Luau Scripting Integration

1. **Build-time dressing (`on_region_build`)**: Invoked once per region after generation and initial population under a dedicated deterministic build budget. Exposes read-only topology (`rooms`, `corridors`, `doors`, `traps`, `is_wall`, `exposed_faces`), `parent_stair_biome` for cross-depth continuity, and `room_creatures` for subtle environmental storytelling. Returns batched `default_style`, ordered `areas`, and sparse `face_overrides`.
2. **Runtime effects**: Transactional, save-persisted `ScriptEffect`s (`set_area_style`, `set_cell_biome`, `set_face_override`, `clear_face_override`).

## 5. 3D Client & Readability Overhaul

1. Replace the 15+ `CaveSurface` match tables with a single `BiomeVisualDef` data table shared across terrain, boundary feathering, architectural props (4 parameterized builders), and minimap.
2. Refactor `cave.wgsl` into 4 parameterized pattern families (`Rock`, `Masonry`, `Timber`, `CrystalMetal`) with orthogonal `finish` and `effect` overlays, distance-gated bump taps, and per-cell floor height occlusion.
3. Enforce calm floor-vs-wall value hierarchy, minimum luminance floor for dark biomes in shadow and remembered map, procedural-material secret doors, minimap biome tinting, and a `gallery.rs` biome showcase.

## 6. Rogue Multi-Biome Luau Progression (`scenarios/rogue/scripts/biomes.luau`)

Strictly visual/sensory presentation leaving all Rogue mechanics untouched:

- **L1–L5**: `dungeon.stone`, `cave.limestone`, `cave.sandstone` (L3+ Rattlesnake), `mine.timber` (L4+ Orc), `catacomb.stone` (L5+ Zombie), rare cold pockets of `cave.glacier` (L2+ Ice Monster).
- **L6–L13**: `warren.rough` (Goblin/Orc/Troll warrens, maze rooms), damp/overgrown `catacomb.stone` & `crypt.granite` (L9+ Aquator, L12+ Venus Flytrap), `cave.glacier` wings (L11+ Yeti), transitioning into sunken `dungeon.ancient_blocks`.
- **L14–L21**: `dungeon.ancient_blocks` (ancient city — Medusa L18), `crypt.granite` with `effect.haze` (lost crypt — Wraith/Phantom/Vampire), `tube.volcanic`.
- **L22–L29**: `tube.volcanic` (L22+ Dragon, subtle scorch/ash marks), and `dungeon.threshold_ruin` emerging around **L26** (Amulet depth).
- **L30+**: `forge.ironworks` as a rare deep easter egg.
- Each floor selects a primary biome (with cross-depth stair continuity) plus 0–2 compatible secondary biomes anchored to rooms/wings/maze-rooms, with subtle `FaceOverride` environmental cues.

## 7. Phased Milestones

1. **Milestone 1 — PR #163 Bugfixes & `CaveWorld` Performance:** Fix marked-face `edge_tint` seam drop, `floor_y_offset` face-style grounding, corridor-width-aware boundary quoins, `stair_orientation` blocked-cell checks, dead `FaceStyle::incised_faces`, server `SetWall` `location_atmosphere`, `resolve_face` allocation, plus `CaveWorld` chunk-indexed rebuild, `displacement` pruning, precomputed `floor_undulation_scale`, and lazy `Builder` allocation.
2. **Milestone 2 — Canonical Vocabulary, Redesigned TOML & Authoritative World State:** Shared token registry in `tor-protocol`, redesigned TOML (`extends`, ordered `[[areas]]`, `[[face_overrides]]`, module `[biomes]`), generalized `chapel.*` + `mine.timber`/`catacomb.stone`/`warren.rough`, `tor_world::Region` style ownership + canonical `cell_styles`, scenario migrations, and `client-text` unification.
3. **Milestone 3 — Data-Driven 3D Client, 4-Family Shader & Readability:** `BiomeVisualDef`, 4-family `cave.wgsl`, orthogonal `finish`/`effect`, biome-aware lighting/fog, remembered-map luminance floor, per-cell occlusion height, procedural-material secret doors, minimap tinting, and `gallery.rs` showcase.
4. **Milestone 4 — Luau `on_region_build`, Runtime Hooks & Rogue Biomes:** Deterministic build-time Luau dressing hook, runtime atmosphere `ScriptEffect`s, and `scenarios/rogue/scripts/biomes.luau`.
