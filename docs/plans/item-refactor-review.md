# Item refactor design review

**For maintainer review before implementation.** The milestone has started
with design review. Compatibility changes are authorized. No schema, version
number or gameplay change has been adopted. This proposal refines the
[implementation plan](item-generation.md) and [future requirements](item-ontology.md).

## Recommendation

Keep the runtime item self-contained. Compile an item recipe into a shared
immutable definition plus creation instructions. Apply the instructions once
per new stack. Retain the instructions only where another creation can happen.
Keep one small diagnostic origin on a live stack for wizard inspection.
Preserve the current public classes, identity hierarchy and interaction model.

For the reported pickup, two recipes resolve to the same arrow definition.
The simulation checks actual per-unit state and the player's knowledge.
When both match, the carried 26 and found 25 become 51 under the carried ID.
When only one stack is identified, they stay separate. This distinction is
the acceptance test for the design.

## Findings that change the implementation

Review baseline is `b435696a` on the planning branch. The reported desktop
build is `81efdad74443`. It also applies faction colors at placement. Reconcile
that path with the implementation base before editing. Do not transplant the
desktop branch wholesale or lose its issue-time color behavior.

| Evidence in this tree | Consequence |
| --- | --- |
| [Scenario source](../../crates/server/src/scenario_source.rs) already has an authoring type named `ItemDefinition`. [The compiler](../../crates/server/src/scenario_compiler.rs) resolves forms, inherited properties, seed names and public appearances. | Keep authoring records in the server. Use `ItemSpec` for the resolved simulation definition to avoid two meanings for the same name within a layer. |
| [Stack comparison and placement](../../crates/simulation/src/items.rs) share one spec containing the archetype and generation policy. [Stack tests](../../crates/simulation/src/item_stack_tests.rs) enforce exact per-unit differences. | Split the input at creation. Keep structural equality on the smaller definition so a future behavior field participates by default. An equality exception just for arrows would miss other recipes and grouped theft. |
| [Floor choices](../../crates/simulation/src/floor_activation.rs) retain complete creation inputs. [Checkpoints](../../crates/simulation/src/checkpoint.rs) deduplicate live definitions on restore. | Separate saved future choices from saved objects. Reuse value sharing. A global catalog ID as the only reference would also require catalog entries for direct script objects, overrides and dynamically created corpses. |
| [Charge memory](../../crates/simulation/src/magic_items.rs) and checkpoint validation both consult the initial maximum. [Lights](../../crates/simulation/src/portable_light.rs) already start full. | Add a device capacity independent of initial charge range. Keep the current full-fuel rule. No initial-fuel override until content needs one. |
| [Death handling](../../crates/simulation/src/lifecycle.rs) writes actor and death tick into a properties map. The live corpse already carries actor-specific appearance. | Move death tick to typed corpse state and reuse its actor ID. Audit property readers and project any required labels at the boundary. A clock on a definition would prevent safe sharing. |
| [Retrieval](../../crates/simulation/src/unique_retrieval.rs) reserves an archetype or canonical identity and checks the realized spec on relocation. | Reserve recipe keys during compilation and the canonical identity at runtime. Check the exact expected resolved definition and tracked item ID on relocation. Test alternate recipes and direct creation for bypasses. |

## Proposed creation and runtime model

The following names describe internal responsibilities. They are open to
review before coding.

| Record | Contents and constraints |
| --- | --- |
| `ItemRecipe` | Bounded source key, resolved shared `ItemSpec` and `ItemInitialization`. Used by the compiler, deferred placement and wizard creation. No mutable state. |
| `ItemInitialization` | Optional fixed or rolled equipment policy and an initial range for a charge-bearing device. Validate every possible result against the resolved definition before drawing. |
| `ItemSpec` | Canonical identity, class, effective names and appearances, asset, concealment, stackability, properties, intrinsic limits and the current typed gameplay capabilities. No recipe key, starting distribution or per-object history. |
| `Item` | Existing ID in the item store, shared spec, quantity, condition, remaining resources, timers, motion, location, holds, claims, wards, individual corpse data and diagnostic origin. |
| Placement | Location or carrier, ID allocation mode, quantity expression and choice policy. Keep depth, weights, count and placement constraints with population or loadout owners. |
| Observer and world records | Keep personal knowledge, remembered charges, run appearance assignments and unique objective tracking in their existing owners. |

**Creation flow.** Resolve the chosen recipe and count through the existing
placement owner. Apply permitted appearance overrides without changing other
items that share a definition. Validate location, eligibility, capacity and
resources. Sample condition then charges using a candidate copy of the current
actor or region draw stream. Commit the item and allocator and draw changes
together. Preserve the exact draw count of fixed and ranged operations. A
failed operation must leave the next successful creation unchanged.

**Existing objects.** Transfer, equip, split, recover, relocate and restore
operate on realized state. None calls the sampler. Keep the current split and
merge ID rules. Diagnostic origin is one recipe key, direct creation or mixed.
Combine unequal origins into mixed, preserve mixed on subsequent splits and
never claim to reconstruct individual origins. Keep the origin outside the
stack key, ordinary observation and gameplay predicates. Exact wizard requests
still select recipes. Identity-only requests remain ambiguous when creation
instructions differ.

## Proposed source upgrade

Keep `items` as the authoring catalog. Add an `item_recipes` table with direct
references to definitions. Keep current placement keys so scenarios can keep
their existing loadout and loot references. A plain definition supplies a
same-key ordinary recipe unless an explicit same-key recipe targets it.
For devices require an explicit initial range, including a fixed range.
Reject implicit device creation with unspecified charges. An explicit recipe
can refer only to a definition, never through another recipe. Reject duplicate
keys across modules and collisions with actors or unrelated definitions.

Illustrative catalog fragment for review only. The existing arrow definition
retains its projectile, identity and appearance fields.

~~~toml
[item_recipes."rogue.generated_arrow"]
definition = "rogue.arrow"
equipment_generation = { kind = "weapon", curse_percent = 10, enchant_percent = 5, minimum = 1, maximum = 3 }

[item_recipes."rogue.mace"]
definition = "rogue.mace"
equipment_generation = { kind = "authored", hit_enchantment = 1, damage_enchantment = 1 }

[item_recipes."rogue.wand_fire"]
definition = "rogue.wand_fire"
initial_charges = { minimum = 3, maximum = 7 }
~~~

The starting arrow uses the implicit ordinary recipe. The authored mace
replaces its implicit default. A second generated mace recipe can share its
definition. The fire device declares capacity seven on the definition.
Creation with zero remaining charges is legal where the current rules allow
it. Reject any range above capacity and any charge policy on a nondevice.

**Seed stability matters.** Keep existing selection keys, pool membership,
weights, ordering and seeded form choices. Resolve a definition once per
applicable run assignment. Before collapsing two recipes with independently
seeded forms, prove that they yield equivalent resolved variants or retain
their distinct assignment inputs. Apply the same separation to low-level
archetypes, inline placements and typed catalog modules. Preserve the source
file and field path in diagnostics.

## Serialization proposal

| Boundary | Proposed representation and compatibility effect |
| --- | --- |
| Scenario source and validator | Change the scenario format and validator together for the catalog split. Convert bundled scenarios and test packages. Regenerate certificates. Reject legacy generation fields in definitions after cutover. |
| Pinned package and pending work | Save resolved definitions and initialization inputs for future choices, including carried loot and reserved objectives. Preserve run assignments and draw state. Never consult installed content on resume. |
| Live and suspended items | Save the resolved spec value and actual state, including bounded origin. No generation ranges or policies in live objects. Continue sharing equal specs on restore. Avoid a second on-disk dictionary or a new reference graph in this cutover. |
| Checkpoints, archives and replay | Change save and ruleset identities together. Check bounds, origin shape, actual and remembered charge capacity, uniqueness and pending recipe validity. Rewind across a merge and restore before first activation of another floor. |
| Public protocol and tools | Aim to retain the existing wire structure. Review wizard inspection text for direct and mixed origin, catalog ambiguity and client parsers. If a public contract changes, version and test that boundary explicitly. Keep recipe details private. |

Set version numbers from the integration base at cutover. Use the repository's
[current-only policy](../../CONTRIBUTING.md#formats-and-compatibility).
Older saves remain usable with their original builds. Preserve historical
goldens and generate new affected fixtures with the real writer. A player
must never silently resume an older game under changed merge rules.

## Future requirements reviewed

These cases test whether the model leaves room for later upgrades. Each row
states the first additional contract needed before that mechanic can ship.

| Walkthrough | Supported boundary to preserve now | Later upgrade and failure to guard against |
| --- | --- | --- |
| Shirt, plate, tabard, cloak and a hidden ring | Independent definitions and IDs, existing anatomy, effects and authorized appearance. An outfit preset grants no gear. | Add per-region layers, occupancy and removal order. A covered ring can still work. Inspecting the outfit must not reveal a hidden slot or identity. |
| Belt with a pouch holding coins | Separate a wearable support, a potential container and the currency. Preserve existing ground and carried locations. | Add one bounded parent relation, capacity and an attachment relation. Reject cycles. Moving a belt must never duplicate contents or sum their weight twice. |
| Egg moved into and out of preservation | Per-object time belongs on the instance. Ordinary transfer never initializes it again. | Define clock and suspension rules. Restore midway and verify one eventual hatch at the same tick as uninterrupted play. Distinct timers block ordinary stacking. |
| Split unpaid ammunition | Preserve the distinction between a physical stack, holds and external claims. | Add bill records and legal ownership independent of custody. Refuse a merge that cannot conserve debt. Returning ten of twenty units must leave exactly ten billed. |
| Ball, chain and an actor crossing a region boundary | Stable object handles and atomic transfers. Keep world relationships outside shared specs. | Validate both endpoints, reach, unload, breakage and death. A stale link must fail without moving one endpoint alone. |
| Two otherwise equal arrows, one poisoned or blessed | Structural definition equality and exact per-unit condition. Knowledge remains observer-specific. | Add a typed coating or blessing domain with transfer and disclosure rules. Unknown is knowledge, never a fourth physical blessing state. |
| Wand and staff sharing a magical identity | Keep combat capability, device capacity and disclosed appearance on resolved definitions. | Preserve the distinction when a form changes what can be wielded. A shared identity alone cannot make two forms interchangeable. |

Do not add placeholder fields for future mechanics. For every new mechanical
field require an owner, validation bounds, visibility, transfer policy,
serialization and a negative test. Revisit the [ontology](item-ontology.md)
when the first real scenario needs a new action, public class or relationship.

## Proposed review and delivery order

1. **First implementation checkpoint after review.** Add a failing simulation
   and ordinary process reproduction for the 26 plus 25 pickup. Include the
   mismatch control and an independent draw and restore baseline. Keep the
   first-red evidence with the fix. No private save in tests.
2. **Internal separation.** Extract initialization and validate it against
   a resolved definition. Compare old and new outcomes on unchanged fixtures
   before switching callers. Cover ordinary scripts, equipment, trap shots,
   devices, carried loot, corpses, exact wizard recipes and unique relocation.
3. **Coordinated cutover.** Convert catalogs, transfer comparison and saved
   records together with affected versions and fixtures. Do not ship an
   intermediate build that writes a changed layout under an old identity.
   Verify the [class matrix and qualification plan](item-generation.md#coverage-by-item-class).
4. **Subsequent proposals.** Review wardrobe fitting and access, material and
   blessing rules, storage, timed objects, world links and commerce as separate
   gameplay upgrades. The arrow fix does not depend on those implementations.

The immediate review choices are the same-key default recipe rule, retention
of a bounded diagnostic origin, and use of inline resolved definitions in
saves. If approved, start with the reproduction. This review provides no
runtime or performance qualification.
