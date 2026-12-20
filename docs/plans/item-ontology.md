# Item ontology for clothing, equipment and future scenarios

**Proposed design for the [item refactoring milestone](item-generation.md).**
Use the wardrobe and a future NetHack-style scenario to test the design.
The milestone should settle how to describe and distinguish items. Each new
gameplay system below needs its own approved scope. Keep existing scenarios
playable with their present actions, disclosure and balance.

## What kind of thing is this?

A ranger's leather jerkin is a garment, might protect the torso, can be worn
over a tunic, and can have dyed trim. A potion can be drunk or thrown. A
staff can deliver a spell and make a melee attack. One category cannot answer
all the questions the engine asks about these objects.

Keep the [current physical classes](../reference/items.md) for display,
selection and existing auto-pickup preferences during the refactor. Expand
the vocabulary **underneath** those classes with independent, validated facts.
The same item gets one true identity, one resolved definition and one ID per
object or homogeneous stack. It may support many uses.

| Question | Proposed owner | Example |
| --- | --- | --- |
| What is it? | Stable canonical identity and definition | A particular type of cloak. Two recipes can issue it. |
| What general forms does it have? | Definition with a primary physical form and optional typed roles | A cloak is outerwear. A hooded cloak has an integrated hood. |
| What is it made of? | Material profile on the resolved definition | Wool shell, metal clasp. Declare which component governs each material interaction. |
| What can someone do with it? | Typed capabilities plus action rules | Wear, wield, throw, open, apply, light, eat, read or zap. Each action validates its own requirements. |
| Where does it fit? | Equipment profile evaluated against anatomy | A robe covers several regions. A pair of gloves can require two compatible hands. |
| How was it made? | Recipe, run assignments and placement policy | Generate a dyed cloak, roll enchantment, issue it to an actor. |
| What has happened to it? | Instance state and explicit relationships | Wet, worn, half full, inside a pack, attached to another object. |
| What can this observer tell? | Authorized projection and personal memory | A gray cloak, an unknown magical effect, a private nickname. |
| What should a client show? | Public class, form, appearance and disclosed state | Text noun, inventory group, ASCII glyph or fitted model. None determines permission. |

Use [existing hierarchical identities](../reference/item-knowledge.md) for
stable meaning. Illustrative new leaves include `item.clothing.tunic`,
`item.accessory.baldric` and `item.container.pouch`. Preserve existing keys.
A cloak with a known magical identity can still have the cloak form. Avoid
encoding material, owner, livery, enchantment, curse, quality or slot occurrence
into the identity path. An alternate recipe spelling never defines a new kind.

Use namespaced, bounded content keys for descriptive families, cuts and
motifs. Use typed records for facts that drive rules, validation, saves,
stacking or disclosure. Keep a closed set of supported actions with validated
operands. A free-form tag, a script label or a model filename cannot grant an
action. Reject unknown mechanical fields. Allow an unfamiliar public visual
variant to fall back to its disclosed parent without revealing its true type.

## Wardrobe audit and proposed item families

The [wardrobe audit](../../crates/client-3d/wardrobe-audit.md),
[34 costume choices](../../crates/client-3d/src/creatures/outfit.rs) and
[visual construction sites](../../crates/client-3d/src/creatures/outfit/slots.rs)
provide examples of shapes and combinations. Use this test for independent
items. Can a character meaningfully acquire, lose, exchange, remove, damage or
use this piece separately? If so, model an object. Otherwise keep it as a
component of a parent, a visual variant or the creature's base appearance.
A scenario may supply a real uniform as a loadout. Selecting a preview costume
alone creates zero inventory, armor, money or loot.

| Proposed family | Examples grounded in costume studies | Gameplay boundary |
| --- | --- | --- |
| Base garments | Commoner tunic, Adventurer shirt and trousers, Tavern chemise, underdress, stockings | Independently wearable pieces can share coverage with outer layers. Ordinary cloth grants no implicit armor. |
| Tailored clothing | Ranger jerkin, Pirate bodice, corset, vest, coat, skirt, sarong, apron | Fit and fastening decide conflicts. A waist tie or integrated cuff usually belongs to the garment. |
| Full garments | Courtier gown, mage robe, chiton, ceremonial coat, one-piece suit | One ID can cover upper and lower body and both arms. Detached sleeves become separate only when independently handled. |
| Outerwear and insignia | Cloak, cape, mantle, shawl, tabard, surcoat, scarf | Distinguish a worn tabard from a painted crest. A reversible or raised hood can be state on one item. |
| Head and face | Tricorn, witch hat, helm, crown, circlet, headband, wreath, veil, hood, mask, lenses | Head support, face coverage and vision effects are independent. A veil may attach to a cap or be worn alone. |
| Protection | Knight mail and plate, cuirass, pauldrons, bracers, gauntlets, greaves, shield | A suit may own articulated parts. Only separately equipped pieces reserve their own resources. Specify protected regions independently of visible metal. |
| Extremities | Gloves, mitts, shoes, tall boots, sandals, calf wraps | Treat pairs as a single wearable by default where authored that way. Require compatible anatomy and distinguish pairs from stacks of two singles. |
| Jewelry and regalia | Earrings, armlets, bracelets, rings, necklace, choker, amulet, brooch, royal diadem | A visible jewel can be decoration, an independent accessory or part of a magical device. A coin belt creates no spendable currency by appearance. |
| Supports and storage | Belt, sash, baldric, garter, pouch, scabbard, quiver, backpack | Distinguish a strap from a carrier and a carrier from its contents. A readied ammunition selection can exist without a physical quiver. |
| Finish and construction | Embroidery, fringe, lining, buckles, heraldry, livery, trim, sleeve and hem cuts | Keep as appearance data by default. A removable badge needs a separate declaration. Colors alone confer no faction rights. |

### Layering and attachment

Build on [anatomy and shared capacity](../reference/equipment.md) and the
[appearance planning matrix](appearance-composition-contract.md#equipment-capability-planning-matrix).
Separate four relations in the proposed equipment profile.

1. **Support and occupancy.** Select compatible body occurrences, attachment
   points and resources. A two-handed weapon demands grips. A shield might
   use a grip or a forearm mount. A saddle fits its wearer, independently of
   who owns it. Validate an entire multi-site fit atomically.
2. **Coverage and order.** Give each covered region its own layer and explicit
   overlap rules. Example order for a torso is shirt, protection, tabard,
   cloak. Legs and head can have different orders. Reject conflicting cycles.
   Do not create a gameplay socket for every visual construction site.
3. **Access.** An outer layer can block removal of an inner one. Gloves may
   block changing a ring. A cursed outer garment may prevent access. Define
   whether the action refuses or schedules explicit, interruptible steps.
   Preflight time, hands and locks. Revalidate before each committed step.
4. **Visibility and effect.** A hidden ring can still grant an effect.
   A visible sleeve need not reveal its parent identity. Damage protection,
   concealment and graphical occlusion are separate decisions. Changes to fit,
   posture or anatomy must release, retain or displace gear deterministically.

For example, removing a Knight's tabard leaves the mail, plate and baldric
unchanged. If that tabard is merely a texture on a suit, no removal action
exists. A boot on an unsupported hoof fails before consuming a turn under
ordinary eligibility rules. Test asymmetric bodies and more than two arms.

## Future scenario requirements

Use NetHack 3.6.7 as a fixed comparison point, consistent with the
[existing equipment research](3d-art-continuation.md#nethack-reference-boundary).
Its [object classes and materials](https://github.com/NetHack/NetHack/blob/NetHack-3.6.7_Released/include/objclass.h),
[object catalog](https://github.com/NetHack/NetHack/blob/NetHack-3.6.7_Released/src/objects.c)
and [worn roles](https://github.com/NetHack/NetHack/blob/NetHack-3.6.7_Released/include/prop.h)
illustrate why display groups, equipment and use need independent descriptions.
The following are proposed engine requirements for original scenario content.
They make no claim of rules parity.

| Family or interaction | What a future scenario must be able to express | Where it belongs |
| --- | --- | --- |
| Weapons and ammunition | Launch, throw, wield, apply a tool as a weapon, ready a secondary weapon or select ammunition | Independent attack, projectile and utility profiles. Readiness references existing items. |
| Armor, garments and accessories | Shirt, suit, cloak, gloves, boots, headwear, shield, two rings, amulet and eyewear | Layer and anatomy rules above. A blindfold and lenses can compete for the same support while having different effects. |
| Tools | Keys, lock picks, lamps, mirrors, whistles, markers, instruments, digging tools and repair supplies | An application specifies target kind, skill, resource cost and effect. A lamp has fuel. A key has lock compatibility. Neither needs a universal numeric field. |
| Containers | Bags, belt pouches, chests, locked boxes, preservation and weight-changing storage | Explicit contents, access and capacity. Container effects apply at a defined boundary. |
| Food and biological objects | Rations, partially eaten food, eggs, tins and corpses with species, age, spoilage, revival or hatching | Typed nutrition, biological origin and timers. Edibility depends on the eater and rules. Preserve existing corpse identity. |
| Liquid and written matter | Drink, throw, dip, dilute, write, erase, study or read | Model contents, medium, inscription, remaining uses and target separately. A blank scroll can be writable without a readable effect. |
| Devices and magic | Charged tools, wands, spellbooks, reusable effects, artifacts, named objects and unique objectives | Capacity and actions on definition, remaining resources on instance, uniqueness in world state. A nickname cannot create an artifact. |
| Money, gems and stones | Coins, valuable gems, imitation gems, sling stones and touchstones | Currency, worth, appraisal, material and projectile ability vary independently. Color never establishes value. |
| Large world objects | Boulder, statue or heavy chest that can block, move, break or hold something | Spatial footprint, mass and movement policy. Some objects may be pushed without fitting in inventory. Distinguish a loose stone from blocking terrain. |
| Linked objects | Heavy ball and chain, leash and pet, saddle and mount | Persistent typed links with endpoints, reach and release rules. Neither inventory ownership nor visual proximity establishes a link. |
| Transient substances | Venom, thrown liquid, poison coating, residue and spent projectiles | An attack payload can resolve without minting an item. Create a persistent object only when the residue has independent interactions. |
| Shops and custody | Merchandise, unpaid quantities, bills, theft and returns | Keep custody, legal ownership and per-unit debt separate from physical location. A merge must preserve liability or refuse. |

The existing fourteen classes already cover many of these groups. NetHack's
separate rock, ball, chain and venom groups are good tests of representation.
They do not each require a new public enum variant. Evaluate clothing,
accessory and container as potential public inventory groups first. Promote
a group only when players need a distinct filter, glyph, pickup preference or
disclosed noun across scenarios. Require a mapping for unknown identity,
confounding pools, remembered views, spectators, Text, ASCII, 3D, headless,
bots, protocol, save and scenario adapters before changing a public class.
An identified container and a disguised container may present differently.
A filter must never reveal hidden contents or capabilities.

### Instance state and relationships

The reference [object state](https://github.com/NetHack/NetHack/blob/NetHack-3.6.7_Released/include/obj.h)
and [inventory merge rules](https://github.com/NetHack/NetHack/blob/NetHack-3.6.7_Released/src/invent.c)
show how state, knowledge and obligations interact. Use explicit domains in
this engine, each with a validator and transfer policy.

- **Material and condition.** Separate base material and susceptibility from
  actual rust, corrosion, rot, burning, grease, poison, wetness and proofing.
  A future blessing system needs mutually exclusive blessed, ordinary and
  cursed states. Unknown belongs to observer knowledge. Audit existing curse
  checks and disclosure before extending the current two-state representation.
- **Location.** Current items are on the ground or carried. Future containment
  needs one authoritative parent per item, such as ground, actor or container.
  Resolve ultimate location through bounded ancestry. Reject self-containment,
  cycles, duplicate parents, inaccessible moves and arithmetic overflow.
  Derive reverse indexes. Moving a pack moves its contents once. Reconcile
  [carrying capacity](requirements.md#survival-inventory-and-identification),
  nested weight effects, open state, locks, traps and access time before shipping.
- **Attachment and custody.** Keep wearing, stowing, tethering, shop ownership
  and control distinct from that parent relation. Specify behavior on death,
  theft, breakage, teleportation, region unload and restoration. Validate
  link endpoints and reject stale handles before charging costs.
- **Time and transformation.** Specify clock, suspension, expiry and ordering
  for fuel, freshness, incubation and revival. A preservation container must
  stop or scale a timer exactly once. Transformations define which ID,
  condition, ownership, knowledge and claims survive. An explicit transformation
  may replace a definition. Ordinary transfers never reroll a recipe.

### A required rule for every new field

Before accepting a new property, specify its owner, bounds, default for new
content, visibility, equality, split and merge policy, persistence, and cleanup
on transformation or destruction. Use four explicit outcomes for stacking.

| Policy | Example | Required behavior |
| --- | --- | --- |
| Equal values required | Effective material, charges, blessing, poison, erosion or dye where visibly distinct | Compare realized values. Keep unequal units apart. |
| Conserved quantity | Arrow count, currency or divisible claims | Partition exactly and recombine with checked arithmetic. |
| Separate record | Recipe origin, private knowledge or a bill | Apply its own reconciliation rule. Refuse if it cannot be preserved. |
| No ordinary merge | Occupied container, unique artifact, active tether, individual corpse or independently timed egg | Keep an individual ID. Require explicit proof before allowing aggregation. |

Preserve current observer-specific pickup and ground-merge rules. Test that
stacking, grouping and command availability cannot distinguish two objects
whose public appearances and permitted interactions are meant to agree.

## What the refactor must deliver

1. **Before freezing the model**, map every existing class and capability to
   the ownership table. Classify every costume family above as a possible
   object, a component or a variant. Record ambiguous cases and the scenario
   rule that would make them independent. Keep mechanical classification
   separate from the renderer. Avoid speculative empty fields in saved items.
2. **During compiler and transfer work**, use supported fixtures for an
   enchanted projectile, a staff with melee and device uses, ordinary cloth
   with no protection, a disguised item, two equivalent recipes, and two
   items with the same identity but materially different behavior. Verify
   round trips, aliases, unknown keys, disclosure and deterministic merges.
3. **Before format approval**, walk through a layered outfit, a full pouch
   attached to a belt, a preserved egg, an unpaid split stack and a linked
   world object. Document which future contracts they require. Unsupported
   mechanics must fail validation or remain design examples. They cannot
   silently reduce to decorative properties.
4. **Separate follow-ups**, in dependency order where required, are fitting
   and access, material and blessing rules, containment and carrying,
   timed objects and transformations, then world links and commerce. Each
   needs a dedicated gameplay decision, a real process witness and save,
   replay and observer tests. A future scenario can select only the systems
   it needs. Neither a full scenario nor these mechanics are prerequisites
   for correcting the original arrow merge.
