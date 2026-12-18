# Item generation, definitions and instances

**Dedicated refactoring milestone · in progress.** See the
[proposed model and upgrade sequence](item-refactor-review.md) and
[roadmap](README.md#roadmap). Compatibility changes are authorized.
The maintainer approved choices A, B and C. Work began with the arrow regression and deterministic generation tests.
[Current items](../reference/items.md), [observer knowledge](../reference/item-knowledge.md)
and [current compatibility](../status.md#current-compatibility) remain authoritative
until the corresponding changes ship.

## Outcome

Two recipes can produce interchangeable units. Once created, an item must be
usable, inspectable, transferable and restorable without looking up how to roll
another one. Preserve the ability to generate future items on demand. Keep
existing loot probabilities, starting gear, action costs and discovery rules.
Changing the starting bow, adding manual stack commands, balancing loot,
crafting and redesigning the inventory UI are separate work.

The [reported arrow pickup](../development/server-bugs.md#starting-and-found-arrows-stay-separate)
is the first acceptance case. A character carries 26 mundane arrows. Found
stacks of 11 and 14 combine. After identification, dropping and picking up
the 25 should produce one carried stack of 51 when all ordinary merge
conditions hold. The same rule must work for unfamiliar content without
branching on Rogue IDs.

## Ownership and boundaries

Use the [item ontology](item-ontology.md) to distinguish display class,
canonical identity, garment or object form, material, supported actions,
equipment fit and observer-visible appearance. Review the wardrobe examples
and future scenario cases before freezing the definition or save layout.

| Owner | Stores | Lifetime and consumers |
| --- | --- | --- |
| Generation definition (recipe) | Recipe key, reference to a definition, fixed or sampled initial condition, initial charge distribution and any explicit initial resource overrides | Scenario compiler, pending population plans and privileged creation. Retain enough to generate future items after restore. |
| Item definition | Immutable gameplay and presentation data, including canonical identity, class, capabilities, effects, intrinsic limits, asset or resolved form, properties and stackability | Shared across equivalent items. Runtime rules compare resolved values, independent of allocation address, catalog order and recipe spelling. |
| Item instance | Item ID, shared definition, quantity, current condition and resources, time counters, location, motion, orientation, holds, recovery claims, wards and individual provenance | One object or a homogeneous stack. Transfers operate on existing state. Splits copy only applicable state and partition claims. |
| External state | Placement weights, depth and slot constraints, quantity selection, actor knowledge, run appearance assignments, unique objective ownership and draw streams | Keep existing owners. A placement selects a recipe and count. Knowledge belongs to each observer. |

Keep the separation inside the existing [crate boundaries](../architecture/overview.md).
The server parses and resolves scenario data. The simulation validates the
resolved inputs, owns draws and commits creation. Clients continue to consume
authorized observations. Avoid a mandatory global catalog lookup for every
attack or render. Start with the existing shared immutable values and checkpoint
deduplication. Use value equality even if interning is unavailable.

### Identity and provenance

- **Recipe key** selects creation instructions. Keep exact wizard selection,
  catalog pagination and ambiguity errors for recipes that roll differently.
- **Definition** describes interchangeable behavior. A public identity can
  cover several resolved definitions. Compare effective capabilities, assets,
  forms, properties and names, including explicit overrides. Reject conflicting
  declarations. Never collapse two definitions solely because a label matches.
- **Item ID** remains the target for commands, reservations and remembered
  facts. A reference to a unique quest item must survive movement and restore.
- **Origin** is diagnostic unless an explicit rule makes a fact consequential.
  Proposed wizard output retains the originating recipe for a single origin,
  reports mixed origins after unlike recipes merge, and distinguishes direct
  creation. Copy that bounded tag on split. Keep exact creation receipts where
  already recorded. Exclude diagnostic origin from stack equality and ordinary
  observations. Confirm this inspection change before replacing the current
  single-recipe output. Per-unit lineage is outside scope.

## Implementation sequence

These are review checkpoints. Group coupled changes into one buildable
cutover when an intermediate commit would publish a broken format. At each
checkpoint run the affected contracts described below and record results.

### 1. Establish the baseline and failing witness

Include the [ontology deliverables](item-ontology.md#what-the-refactor-must-deliver)
in the contract inventory. Record the owner, disclosure and transfer rules
of every field. Carry the supported fixtures into steps 2–4 and the future
scenario walkthrough into the step 5 compatibility review.

1. Pin the implementation base, package hashes and representative seeds.
   Inventory every constructor, serialized copy and equality use of
   `ItemSpec`, `Item`, `DeviceSpec` and `ItemStackKey`. Include floor plans,
   suspended regions, wizard and script paths, checkpoint sharing and tests.
   Recheck branch-specific work such as faction liveries against the chosen base.
2. Extend [stack tests](../../crates/simulation/src/item_stack_tests.rs) with
   equal realized arrows produced through distinct recipes. Prove the inputs
   agree on condition, knowledge and admissibility. Capture the first failure
   at merge selection. Build the same case through ordinary pickup in a
   minimal scenario and a real client/server process. No private save dependency.
3. Record independent expectations for actor and region draws, IDs, quantities,
   seeded appearances, initial resources and the next unrelated draw. Include
   a rejected placement followed by a successful retry. Compare unchanged
   trajectories up to the first intentionally different merge. Thereafter
   compare the new expected IDs and replay against the new rules.

**Exit** — The reproduction fails because the definition contains recipe
differences. Existing unequal-condition and knowledge protections pass.

### 2. Split the model and compiler

- In [simulation items](../../crates/simulation/src/items.rs) retain the
  immutable part of `ItemSpec`. Move recipe name and `equipment_generation`
  to a creation input. Keep condition validation against the capabilities
  on the definition. Validate sampling ranges and permissible combinations
  separately before any draws.
- Split device starting ranges from runtime charge capacity. Preserve the
  current upper bound as capacity for existing content. Validate initial
  minimum ≤ maximum ≤ capacity. Check both current charges and remembered
  charges against capacity. Keep light fuel capacity intrinsic and initialize
  full fuel by default. Preserve elapsed timers and partial fuel on restore.
- In [scenario compilation](../../crates/server/src/scenario_compiler.rs)
  resolve each recipe to exactly one definition. Resolve seeded names, forms,
  concealment, appearance pools and permitted overrides at their existing
  scope. Keep per-run assignments consistent across regions. Keep issued
  colors stable across ownership changes where supported.
- First lower existing archetypes into the split model internally. For the
  proposed authoring change, allow a plain definition to supply a default
  recipe and named recipes to reference a definition directly. Specify one
  lookup rule for each reference position. Reject unknown references,
  cross-kind collisions, recursive recipes, illegal overrides, incompatible
  projectile or equipment policies and invalid resource bounds at their
  source locations. Preserve bounded decoding and deterministic ordering.

**Exit** — Two recipes with different birth rules resolve to the same
definition where appropriate. Wizard requests that omit a required recipe
remain ambiguous. Invalid inputs fail before runtime creation.

### 3. Route creation through one initialization contract

Use [placement](../../crates/simulation/src/items.rs) and
[prepared spawning](../../crates/simulation/src/prepared_spawn.rs) as the
common boundary. Preserve setup and runtime ID namespaces. Validate placement,
owner, count, stackability and capabilities. Resolve the selected definition,
sample condition then charges in existing order, initialize fuel and counters,
and commit the item, allocator changes and draw state atomically. Preserve the
actor stream for carried creation and region stream for ground creation.
Sample once per homogeneous stack. Fixed inputs must preserve existing draw
consumption. Failures leave IDs, draws, inventory and world state unchanged.

| Creation path | Required witness |
| --- | --- |
| Authored region items, starting gear and creature loadouts | Preserve explicit IDs, slot selection, quantities and fixed starting bonuses. |
| Floor stock, treasure, carried loot, wandering spawns and delayed activation | Store creation inputs until placement. Loading an unvisited floor after restore produces the same items as uninterrupted play. Revisiting a floor creates no duplicates. |
| Trap ammunition and projectile recovery | Validate the trap's allowed ammunition at compilation. Create a trap shot once. Recover an existing fired unit with its condition and claims intact. |
| Wizard, scripts and ordinary direct placement | Respect exact recipe choice and existing privileges. Keep simple identity/name placement deterministic without introducing random loot or new script authority. |
| Death and unique retrieval | Construct corpses from actual death state. Reserve the unique definition and identity across recipes, reject aliases that bypass exclusivity, and relocate the existing item by ID. |

**Exit** — All creation paths are inventoried and tested. Drop, transfer,
split, recovery, reload, rewind and relocation never resample an existing unit.

### 4. Change equivalence and transfer behavior

Build the physical stack key from the resolved definition and exact merge-
relevant per-unit state. Remove recipe and diagnostic origin from comparisons.
Retain the existing exclusions for corpses, armed wards and nonstackable
objects. Preserve independent actor eligibility and capacity checks.

- Exercise pickup, automatic pickup, drop, theft, owned transfers, projectile
  landing and recovery. Use the same comparison for candidate search, grouped
  selection and final commit. Revalidate stale plans before mutation.
- Preserve deterministic destination selection, carried ID and quiver,
  fresh IDs on conditioned ground merges, source remainder, held units,
  equipped exclusions, claim ownership and quantity overflow rejection.
- Require matching remembered fields on sensitive pickups. On ground merges
  retain only each observer's own common facts. Test two observers, unknown
  versus known, unequal partial knowledge, concealed labels and stale targets.
- Check a split followed by recombination conserves units, condition, claims
  and effective appearance. A failed merge must leave the original stacks
  usable under the existing transfer rules.

**Exit** — The 51-arrow test passes. Changing one real gameplay property still
prevents merging. No observer learns a hidden effect through a label or receipt.

### 5. Convert content and persistence together

Apply the reviewed design to the implementation base. Record the exact
schema, inspection behavior, version changes and affected fixtures together.
Keep runtime shape and public wire shape separate in that review.

1. Replace duplicated Rogue arrow, mace and ring-mail definitions with three
   shared definitions and distinct starter and loot recipes. Keep recipe keys
   wherever referenced by loadouts, population tables, traps, wizard selectors
   and survey tooling. Audit every bundled package and inline test scenario.
   Verify weights, eligibility, appearance mappings and roll distributions.
2. Update strict saved scenario records, pinned package data, future creation
   plans, item instances, shared checkpoint tables, suspended state and
   retrieval records. Restore existing items from their realized state.
   Validate unknown definitions, bad references, illegal capabilities,
   excessive charges or fuel, conflicting unique instances and malformed
   provenance. Check equality and sharing after restore.
3. Review save and ruleset changes for the new layout and merge semantics.
   Review scenario format and validator changes for new authoring syntax.
   Keep the protocol unchanged if the public contract is unchanged. Follow
   [formats and fixtures](../development/testing.md#formats-and-fixtures)
   for affected versions, real-writer golden files, strict rejection and
   preserved historical bytes. Follow current-only support policy.
4. Regenerate affected scenario certificates and run
   `python scripts/test_scenario_references.py` on the checked-out text.
   Update status, owning references, wizard help, examples and architecture
   at cutover. Keep old saves paired with their original build. Roll back a
   failed cutover as a coherent code, package and fixture set.

**Exit** — Uninterrupted and restored runs agree across creation, merge,
unload, reactivation and replay. Unsupported formats fail explicitly.

## Coverage by item class

This matrix covers today's public classes. The [wardrobe and scenario
crosswalk](item-ontology.md) covers additional item families and combinations
of capabilities. New public groups require a separate disclosure and client
review.

Use at least one ordinary positive example for each class and reject invalid
capability combinations. Test cross-class capabilities wherever allowed.

| Class | Acceptance example |
| --- | --- |
| Weapon | Starter and loot ammunition combine. Different damage profiles or enchantments stay separate. Equipping one stackable melee unit preserves the remainder. |
| Armor | Fixed and rolled armor retain their actual bonuses, corrosion, protection and slot constraints. |
| Ring | Signed potency, curse and equipped effects survive removal and restore. |
| Wand | Different starting distributions can share a capacity. Charges, wand or staff form, melee capability and observer memories survive use. |
| Scroll | Preserve assigned titles, discovery, readable effects and special ground wards. |
| Potion | Preserve appearance and knowledge through pickup, split, drinking and identification. |
| Food | Equal nutrition and effects permit ordinary stacking. Different edible effects remain distinct. |
| Tool | Preserve held-light policy, remaining fuel and active state where applicable. |
| Amulet | A reserved artifact cannot be duplicated through an alternate recipe. Ordinary amulets gain no quest behavior. |
| Corpse | Store actor, death time and appearance as individual facts. Preserve existing consumers of corpse properties and prevent merging. |
| Coin | Preserve denomination, quantity limits, theft and scoring. Different currencies stay separate. |
| Gem | Preserve distinct properties even when display names match. |
| Spellbook | Preserve authored abilities and restrictions where present. The class alone grants no new action. |
| Miscellaneous | Direct script items and supply items retain explicit identity, properties, uses and reservations. |

## Qualification and closeout

| Layer | Required evidence |
| --- | --- |
| Simulation | Extend stack, equipment generation, knowledge, device, fuel, theft and projectile tests. Include deterministic draws, failed transactions, split/merge conservation and negative single-field differences. |
| Compiler and Service | Extend [scenario package tests](../../crates/server/src/scenario_package_tests.rs) for exact and ambiguous recipes, valid and invalid packages, ordinary commands, inspector output, identification and disclosure. |
| Persistence | Restore mid-run with an equipped unit, partial resources, two observers and pending floor generation. Compare subsequent events, IDs and state with continuous execution. Reject deliberately corrupted copies of a valid fixture. |
| Real processes | Extend [item](../../scripts/test_items_process.py), [magic item](../../scripts/test_magic_items_process.py), [projectile](../../scripts/test_projectile_process.py) and [wizard](../../scripts/test_wizard_process.py) coverage where each owns the changed behavior. Verify ordinary Text and ASCII inventory counts, labels, selection and quiver after pickup and restart. Exercise other clients through their existing observation contracts. |
| Cost | Compare definition counts, serialized size and materialization on a repeated-item fixture. Use the [performance methodology](../development/performance.md) for matched release comparisons if runtime or restore cost changes. Record regressions and tradeoffs. |

Follow the [testing policy](../development/testing.md) at each checkpoint.
Keep a mapping from changed contracts to assertions and actual process
witnesses. Record the tested revision, failures and deferred coverage. Require
the repository's automatic CI plan and both platform aggregates for merge.
Close the [roadmap](README.md#roadmap) entry and update the server report only
after the reproduction, class matrix, format evidence and owning guides agree.
Desktop deployment and any new gameplay milestone remain separately scoped.
