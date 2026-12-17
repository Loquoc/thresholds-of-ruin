# Faction liveries

The first implementation covers native Sentinel uniforms and removable
heater shields. See [scenario authoring](../reference/scenario-packages.md#faction-liveries)
and the [3D comparison](../../crates/client-3d/review-scripts/faction-liveries.json).
The broader craft, rank and environment examples below remain design goals.

## Ten starting liveries

![The same guard wearing ten liveries with matching shields, banners and swatches](../art/faction-liveries.png)

Read the swatches from left to right in table order. Use the table for
material choices where the concept art differs, especially leather.
Names are working labels. The emblems illustrate possible faction choices.

| Livery | Primary | Secondary | Metal finish | Trim | Leather | Example emblem |
|---|---|---|---|---|---|---|
| Crimson | Crimson | Black | Dark steel | Gold | Black | Lion |
| Royal | Royal blue | White | Polished steel | Silver | Chestnut | Fleur-de-lis |
| Verdant | Forest green | Cream | Bronze | Brass | Brown | Oak leaf |
| Imperial | Deep purple | Ivory | Polished steel | Gold | Burgundy | Crown |
| Solar | Golden yellow | Black | Iron | Brass | Dark brown | Sun |
| Argent | White | Pale blue | Silvered steel | Silver | Gray | Star |
| Obsidian | Black | Deep red | Blackened steel | Copper | Black | Raven |
| Ember | Burnt orange | Charcoal | Weathered iron | Copper | Russet | Anvil |
| Earthen | Ochre | Olive | Aged bronze | Bone | Tan | Antlers |
| Glacial | Turquoise | White | Frosted steel | Silver | Navy | Snowflake |

## Assignment and variation

Scenario authors can add presets beyond these ten, assign them explicitly
or let world generation choose them. Preserve generated assignments across
reloads. Give each faction distinctive heraldry so color alone never carries
identity. Related houses or military branches can share a parent livery
and vary secondary color, trim or insignia.

Cultures can express the same colors and emblem through different crafts,
such as dyed cloth and polished plate or painted hide and hammered iron.
Rank controls how prominently the livery appears, from a recruit's armband
to a commander's embroidered cloak. Wear and damage vary independently.

## Applying a livery

Mark only participating surfaces on a shared model, outfit or item. Use
`primary` for broad fields, `secondary` for borders and linings, `metal`
for armor finishes, `trim` for ornament, `leather` for straps and boots,
and `emblem` for heraldry. Preserve `natural` surfaces such as skin, fur
and exposed wood. Fixed surfaces such as a sword blade keep their authored
appearance. Reuse these roles on banners, tents, saddles, wagons, crates,
gates and fortifications.

An issued Crimson shield keeps its lion and colors when a Royal guard
loots it. The guard's tabard stays blue. Equipping the shield changes
neither allegiance nor the shield's underlying material. Item definitions
govern physical properties, including weight and durability. A gold finish
alone adds no gold content or intrinsic value.

## Implementation handoff

Start with one guard, an outfit and a removable shield. Each model owns
its default appearance. Apply an optional livery only to slots that the
model exposes and the livery supplies. Keep defaults for every other slot.
Assign issued items their own livery at creation so the wearer's colors
cannot overwrite captured gear.

Use the [model handoff](procedural-model-handoff.md) to review the taxonomy.
Consolidate variants that differ only in finish. Keep meaningful differences
in shape, fit and animation independent of the palette.

Trace generated assignments and issued gear through save and reload. Check
the [appearance contract](appearance-composition-contract.md) for how to
disclose visible finishes and emblems without sending private faction IDs.
Consider save and protocol revisions separately. If either serialized
contract changes, follow the [compatibility policy](../../CONTRIBUTING.md)
and update the affected versions, fixtures and rejection tests together.

## Acceptance examples for implementation

- Compare an unstyled model with its existing appearance. Apply a partial
  livery and verify that unspecified slots and fixed surfaces stay unchanged.

- Render one guard in all ten presets with shared geometry and animations.
  Check emblem and color recognition at distance, in daylight, torchlight
  and shadow, and with color cues removed.
- Describe visible markings in text, pair ASCII colors with distinct symbols,
  and use surface texture, roughness and reflectivity in 3D. A visible
  emblem alone must never reveal hidden affiliation.
- Test a custom eleventh preset and two branches sharing a parent. Verify
  that changing one branch leaves the other unchanged.
- Exercise loot, equip, drop and reload through real clients. Verify mixed
  liveries, unchanged item statistics and stable generated assignments.
