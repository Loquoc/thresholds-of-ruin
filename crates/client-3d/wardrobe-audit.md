# Adult humanoid clothing at gameplay distance

Audit of `6dbd63e4`, 2026-12-16. The [adult Nymph](../../docs/art/rogue-concepts/bold-storybook-2026-10-20/approved-humanoid-body-reference.png)
sets the compact proportions. The [armor study](../../docs/art/female-armor-layering-target-rev1.png)
shows how the neckline, fitted waist, belt and contrasting center panel carry
through equipment changes. Follow the [role and armor guidance](../../docs/art/3d-art-direction.md#female-figures-clothing-and-armor)
when these studies differ.

**The biggest loss happens when equipping armor.** The default adult Human
already has visible bust projection, a defined waist and a readable plunge in
Adventurer. Several layers erase the waist or replace the lower outfit. A
larger global bust would leave these defects intact and reduce body variety.

## Implementation follow-up

The findings below describe the baseline. The current renderer preserves
long and layered skirts under independent armor panels and carries the
original hem and pattern through short layers. Hero and Scout waist leather
ends at the wearer's fold. Sentinel plate and equipped armor use shaped
openings with contrasting facings. Compare the same wearer in motion as
well as from above, where the helmet or chin can still hide the top edge.

The Centaur shares fitted cloth shading and retains its own sweetheart
boundary. Medusa's open front uses the sewn facing and moves the gold band
to the waist disc. Both ghost forms mark the same diagonal fold. On the
translucent form the color is part of the existing surface to avoid a
second blended layer.

### Other native costumes at gameplay distance

In a walking comparison from the elevated camera, these are the remaining
priorities for adult female variants.

- **Hobgoblin and Zombie** now use the existing vest and shirt vertices
  for a teal yoke and a diagonal linen repair respectively. The accents
  follow the native rivets and stitches when equipment hides those details.
  In Windows and Kindle walking captures, the yoke stayed distinct from
  the leather. The patch is clear from the front, but the Zombie's hair
  and forward lean still hide much of it from above. A torn linen edge
  now follows the moving shirt tatters below the belt. It stays visible
  from above on both variants without adding a second garment layer.
- **Phantom and Leprechaun** now have contrasting facings on the existing
  surfaces. The Phantom's blue binding follows the wrap to the waist. The
  Leprechaun's gold trim follows the green coat opening around the plum
  waistcoat. Both read in elevated walking captures on Windows and Kindle.
  Peaceful Menagerie seed 6 includes both female variants. At distance 12
  on the tablet, the coat still shows gold but the Phantom's pale hair
  obscures much of the wrap in profile. Both Phantom variants now carry
  the same blue on their existing cuffs. During travel the arms sweep
  away from the waist, exposing the cuffs even from the side. Compare
  that outline with the Wraith's close sleeves in the
  [walking scene](review-scripts/phantom-walk.json).
- **Orc and Troll** now use a dark harness with a red belt and a tan
  harness with a charcoal belt respectively. The Troll's rust apron reaches
  the lower belt and has a worn, asymmetric hem. A fine line of kilt can
  still show from above during a step. Both outfits remain distinct in
  front and walking views on Windows and Kindle. Peaceful Menagerie seeds
  2 and 3 include both female variants. At distance 16 the Troll's side
  view hides most of the apron.
- **Wraith, Nymph and Vampire** read well through the dark hood and teal
  sash, leaf shapes and contrasting red coat respectively. Keep these as
  comparison cases when changing the shared fit.

### What was exercised

Two disposable Windows server fixtures used wandering actors with selected
female appearances. With the low profile and a 0.5 detail scale, the client
reported distant meshes at multiple visible positions for all 12 role and
armor examples and 12 of the 13 creature variants. The translucent ghost
initially stayed at full detail. [Mesh reduction](src/creatures/detail.rs)
now treats shadow casting independently. The ghost keeps its materials
and shadow policy, and the separate animated train and veil stay intact.
In a follow-up Windows scene all eight translucent ghosts switched detail.
Their eligible visible parts used 131,836 of 652,781 triangles with a mix
of intermediate and far meshes. This excludes unreduced parts and the
player. On the Kindle test build the same eight-ghost fixture at camera
distance 8.5 with the default low profile used 87,924 of 703,013 eligible
triangles. The reduced meshes occupied about 5.8 MiB. These are geometry
counts, independent of frame time. The solid ghost already switched detail
normally. These fixtures exercise presentation independently of
species behavior and normal spawn frequencies.

On a Kindle test build, five scripted groups each rendered a front view and
four elevated walking poses. The pale ghost's diagonal binding still has low
contrast under light hair from above. The Sentinel helmet can hide part of
the opening. Frame pacing was outside this visual check.

## Baseline findings in priority order

1. **Preserve the outfit below the belt.** On the same woman, equip leather,
   then plate over Pharaoh, Maiden and Courtier. All three long skirts become
   short. Pharaoh loses its gold front panel. Royal Princess keeps the split
   gown under both items. In [equipment.rs](src/creatures/outfit/equipment.rs)
   (`Composition::resolve`, `tassets`), a skirt with child layers gets separate
   armor panels. A single skirt is reconstructed as a partial petticoat.
   Pharaoh's 0.82 length becomes 0.19 + 0.205 = 0.395. Preserve the original
   garment and use the independent panel path for long or decorated skirts.
   Keep compact tunic tails cheap. Test panel, length, flare, hem, trim and
   split retention, then check bent knees and turning with plated thighs.
2. **Define the waist and frame the bust across armor tiers.** Leather
   and studded leather merge in the small view. Ring mail gains a darker
   field. Chain mail's open shoulders read well. Scale, splint, banded and
   plate share a bright flared hip shape. Splint's vertical strips read up
   close. Banded and plate are especially hard to tell apart overhead.
   The separate breastplate leaves the green sleeves and tails visible.
   [Armor construction](src/creatures/geometry/armor_parts.rs) uses the same
   contoured shell and 0.65 × 0.16 plunge on all nine selections. A green
   underlayer can define the actual visible opening. A 0.008 edge tint
   spans less than one pixel at tablet scale. Give leather a dark curved
   underbust facing, mail a continuous bound edge and plate a broad gilt
   V with a tapered center ridge. Preserve a distinct belt and colored split
   tabard. Shape the steel hip panels to fall downward with the leg instead
   of flaring equally on every heavy set. Reuse the existing shell and
   vertex colors first. Avoid extra mesh layers for small trim.
3. **Bring native costumes up to wardrobe quality.** Sentinel, RedSentinel
   and BlueSentinel wear a closed chest under a visor. The plume and faction
   color dominate. Use Knight's outlined V, taper and tabard treatment on
   their own cuirass. Human's scarf, lacing and diagonal strap crowd the V.
   Scout adds a hood. Lower the center of the scarf, route straps outside
   the opening and end the leather bodice below the bust. Keep the fitted
   waist visible beneath the arm. See [native cuts](src/creatures/outfit/native.rs),
   [presets](src/creatures/outfit/presets.rs) and [torso assembly](src/creatures/geometry/biped.rs).
   Test actual Native looks separately from Knight on a Sentinel body.
4. **Keep distinct bodies and improve the view from behind.** The slender,
   medium and sturdy samples still differ in profile. Full plate with
   helmet and cloak hides hair, the neck and much of the waist. From behind,
   a short fitted shoulder span, a taper before the cloak spreads, exposed
   side panels, asymmetric hems and tall boot cuffs do more work than a
   neckline. Preserve the wearer's roll and species-specific proportions.
   Compare the same body with short and long hair before moving geometry.

## Wardrobe review

The [34-entry catalog](src/creatures/outfit.rs) includes Native. Among the 33
named alternatives, 24 use a V or wrap, seven use other open silhouettes,
Pharaoh has a keyhole and Royal Groom has closed regalia. A cut in the recipe
does not guarantee a visible opening.

| Recipes | Read in the capture and recommended treatment |
| --- | --- |
| Native, Commoner, Ranger, Adventurer | Adventurer is the clearest everyday reference. Commoner lacing blends into tan. Ranger's brown vest needs separation from the belt. See native findings above. |
| Knight, Courtier, Leotard, Tavern | Strong tabard, uninterrupted V, simple fitted form and contrasting corset respectively. Preserve these four comparison cases. |
| Sarong, Jungle, Genie, Maiden | Split hems and bare shoulder lines distinguish the cuts. Jungle's tan fabric merges with light skin. Increase the value difference at the diagonal edge. |
| Queen, Pharaoh, Juliet | The red inset, gold panel and blue skirt carry the roles. Queen's narrow opening and Juliet's cords compress. Enlarge the facing and simplify the center crossing. |
| Princess, Royal Princess, Royal Bride, Royal Groom | Sweetheart shapes and split skirts survive well. Ivory trim blends with pale skin. Give the closed groom variant a shaped lapel and stronger belt. |
| Sylvan Duelist, Pirate, Witch | Duelist's green and gold framing is strong. Pirate and Witch hats obscure the face and upper chest. Lift the front brim and retain their wide side profiles. |
| Elven Ranger, Rogue, Paladin, Barbarian, Valkyrie, Cleric, Druid, Bard, Vampire Noble, Necromancer, Desert | All eleven start from the [court cut](src/creatures/outfit/studies.rs). Ranger and Rogue rely heavily on dye, Paladin and Valkyrie on headgear. Separate them with a diagonal wrap, a narrow dark waist, a pointed metal front and a wing-shaped upper edge respectively. Fur, leaves, sleeves and split hems already give the others useful identities. |

## Native models and all 51 wearable selections

The [appearance resolver](src/creatures.rs) yields 21 female-capable IDs
across 18 styles. Eighteen accept the ordinary wardrobe. These observations
are for adult presentations. Maintain each creature's anatomy.

- Humanoid has a plain fitted V. Human, Scout and the three Sentinels need
  the changes above. Mage and RedMage have clear long robes and sashes,
  though the high collar hides the upper opening. Lower its front only.
- Nymph and Vampire are useful positive examples of contrasting fitted
  bodies. Medusa's collar and snake crown compete with the bodice.
  Orc and Troll benefit from a wider belt contrast. Hobgoblin and Zombie
  have closed, distressed clothing. Use shaped seams while preserving damage.
  Leprechaun needs a larger single accent at its smaller scale.
- Phantom and Wraith keep a crossing wrap. Ghost and SolidGhost use custom
  shrouds. Preserve the trailing shape. Centaur has a dedicated wrap and
  accepts head and hand gear only. Its rider needs a contrast edge against
  the horse. Guardian and Yeti are outside the female generation pool.
- **Body and shirts (11).** Nine shells above plus the crew T-shirt and
  knotted Hawaiian shirt. The knot and crop are clear. Keep the casual
  crew cut and give it a stronger waist seam.
- **Outerwear (13).** Faded pall, coarse mantelet, hooded cloak, slippery
  cloak, leather cloak, tattered cape, opera cloak, ornamental cope, piece
  of cloth and generic cloak leave useful space around the bodice. The
  hood competes with the chin. Mummy wrapping and apron intentionally
  cross the torso. Robe is the largest loss of contour, with a high cowl,
  broad sleeves and little belt contrast. Recut the wrap and lower the cowl.
- **Head (12).** Leather hat, iron skull cap, hard hat, fedora, conical hat,
  dented pot, crystal, plumed, etched, crested and visored helmets and
  generic helm. Conical and closed helmets cause the most occlusion. Keep
  the crest and visor identity and recover contrast at the collar.
- **Feet (11) and hands (4).** Walking and hard shoes, jackboots, combat,
  jungle, hiking, mud, buckled, riding and snow boots and generic boots.
  Cuff height and shaft color survive better than laces. Old, padded,
  riding and fencing gloves mostly disappear beside the waist at rest.
  Favor a clear cuff and keep the elbow clear of the belt in key poses.

## Evidence and limits

Windows used the real client with 12 scripted lineups and six captures each.
The attached Kindle test build produced six additional offscreen captures
of Adventurer, leather, chain and plate, then Sentinel, Scout, Human and
Nymph. The test app used the local graphics workaround. All 78 PNGs and
their capture counts were checked. The assessment is visual, with no
claim of timing or recognition rates.

To repeat, use the [scene script interface](README.md) with seed 18, adult
female Human, build 1, figure 1, bust 2 and hair 2. Place actors 0.89 apart
along X facing +Z. Use the [startup distance](src/lib.rs) of 8.5, target
(0, 0.65, 0), [pitch](src/camera.rs) 0.95 radians and 45° vertical field
of view. For a 320-high review strip use vertical FOV
`2 atan(320 tan(π/8) / H)` for H = 1080 or 600. This preserves center
pixel scale. Off-axis figures have different perspective. Capture front,
45° and rear at gameplay pitch and front and profile at 0.12 radians.
Use the two lower views for diagnosis. The build stress lineup combined
build, figure, volume, hair and skin extremes, so individual effects
cannot be inferred from that row.

These are neutral studio scenes. [Scripted spawning](src/review_script.rs)
bypasses the live non-player [detail selection](src/creatures/loading.rs).
The [catalog test](src/creatures/outfit/slots.rs) checks resolution and
restoration. The renders covered each selection individually and selected
stacks, not every combination. Before accepting changes, check the same
wearer in a live dungeon beside a reduced-detail mob at both tablet scales,
including rear travel, turning, crouching and long hair. Compare with the
same camera and lighting. Require a continuous opening or facing, a readable
belt and an identifiable hem wherever the layer should expose them.
