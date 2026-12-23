# Scripted model review

Run the built 3D client with a script and a **new** output directory:

```powershell
.local/target-3d/release/tor-client-3d.exe --scene-script crates/client-3d/review-scripts/wardrobe-motion.json --capture .local/reviews/wardrobe-001
```

This offline mode uses the real procedural generator, renderer and animation
systems. It does not connect to a game server. Other client/review arguments
cannot be combined with `--scene-script`, except `--capture` and the optional
`--offscreen` switch described below. Existing output directories are
rejected so review evidence is not overwritten.

Scripts are strict JSON with `version: 1`. Unknown fields fail validation.
The included example shows multiple compositions, three camera angles, a jump,
walking and a mid-animation equipment change. Each actor has an exact model name
(e.g. `Human`, `Mage`, `RedMage`), an explicit seed and a body object. Omitted body
fields use the documented `Variant` defaults; they are not randomly sampled.
Body values and resolved composition identities are expanded in the manifest.

Actors may independently select `"carriage": "native"`, `"grounded"`, or
`"poised"`. Omission means `native`, preserving existing animation exactly.
The explicit profiles adjust walking stance and modest pelvis/torso/head roll;
they do not change body geometry, outfit, action timing, or gameplay. They work
across ordinary humanoid wardrobes and bodies, not just one sex or outfit.
Non-bipeds and the specialized Guardian, Yeti, and Zombie locomotion reject
explicit profiles. Teleports retain the selection. This is a review/animation
presentation control, not a class or a new mesh-cache identity.
`walking-carriage.json` compares Native, Grounded, and Poised left-to-right,
with matched bodies/outfits at rest, walking, turning, and settling. Change all
three actors to another supported outfit to review that outfit without changing
the motion comparison.

[Hobgoblin strike recovery](hobgoblin-strike-recovery.json) compares the same
grounded model in four lanes, left to right: restart from idle, restart during
strike recovery, restart just after the strike, and strike without moving
again. Compare the supporting foot in `recovery-before` and `recovery-after`;
use the idle and stationary lanes to distinguish an intentional change of
stance from a foot snapping as walking resumes. This is a visual review scene,
not a combat simulation.

[Hobgoblin ear fit](hobgoblin-ear-fit.json) compares bare ears, an open
fedora, and a closed helm at rest and through a strike. The uncovered
pinnae have a physical cup and warm lining; the swept centerline
accommodates the open brim while preserving the folded-ear fit inside
closed headwear.

[Pointed ears and equipment](pointed-ears-equipment.json) compares
Orc, Troll, Leprechaun and Nymph at rest, then equips open and closed
headwear and restores the native looks. The compact cupped ears reuse
the same closed skin and lining as the larger pinnae. Check that the
original covered silhouette stays intact and the exposed ears return
when the headwear is removed.

[Face pigments](face-pigments.json) compares native and skull-cap portraits
of a male and female Leprechaun, Medusa and a Nymph control. The rosy
cheeks and staggered temple scales are pigment on the emitted skin rather
than raised cosmetic pieces; compare front and oblique views for continuity
across the face and the retained headwear fit.

[Braid fit](braid-fit.json) compares the shared tapered plait on a native
Human, Leprechaun and Valkyrie. Equip skull caps on the first two and
compare rear and oblique views at rest and through a strike; the braid
retains its scalp/rim insertion and lower tuft, including the Valkyrie's
winged helm. Inspect the visible strands against the cloak rather than
assuming a rigid hair surface solves every cloth contact.

[Gathered hair fit](gathered-hair-fit.json) compares retained ponytails,
bun, braid and tied-back hair with a loose-hair control under a skull cap
and crested helm. Follow the exposed rear scalp from the actual rim to
the same gathered insertion used by the hairstyle. [Braid and cloak
cycle](braid-cloak-cycle.json) equips and removes a skull cap while
retaining the same equipped cloak; the native braid returns without
losing the cloak.

[Vampire hairline](vampire-hairline.json) compares two native faces with
different hair pigments, then equips a closed helm and a hood and restores
the native hair. The widow's peak is part of the fitted scalp hair rather
than a separate dark cone; the covered forehead must not retain it. The
short canines follow the resolved lip and remain visible from the oblique
view. [Vampire drain](vampire-drain.json) and
[Vampire walk](vampire-walk.json) show the same action, stride, turn and cloak
carriage at play scale.
[Vampire held drain](vampire-held-drain.json) and
[Wraith held drain](wraith-held-drain.json) compare an empty grip, a right
weapon or shielded guard, and two held weapons. The open palm reaches and
draws as before, but a closed left hand takes a low, outward gesture
instead of lifting the prop toward the face. Compare the oblique contact
and draw views and verify that all lanes recover their original stance.
These are staged motion reviews, not live combat effects.

[Troll held scratch](troll-held-scratch.json) captures the same idle beat
with a free left palm, a second weapon and a shield. The free palm
reaches the uncovered scalp, but the occupied grips stay in their
ordinary equipment poses. Compare the front and oblique scratch frames.

[Maiden skirt motion](maiden-skirt-motion.json) reviews the fitted upper
panel and split hem on slender and sturdy bodies at rest, through a step,
on stopping, and during the dramatic death pose.
[Long-skirt contact](long-skirt-contact.json) checks the Juliet, Pirate,
Sarong and Tavern wardrobes at rest and during walking on matched bodies.
[Long-skirt equipment](long-skirt-equipment.json) repeats contact review on
sturdy wearers with plate mail and after a live apron swap. Check the retained
cloth against the armor, the intentional openings and the independent
apron attachment; these are visual inspections, not image-golden assertions.
[Apron warm stop](apron-warm-stop.json) follows one sturdy wearer from
plate mail into an apron, walking and stopping. Inspect the front and side
for inner-skirt contact, an anchored apron waist and settling when stopped.

[Ground-bird deaths](ground-bird-deaths.json) compares the three Emu
death performances against flying Kestrel controls. The rare dramatic
flightless performance braces on its feet before the shared fall.
[Ground-bird death handoff](ground-bird-death-handoff.json) isolates the
side view of the planted-to-falling transition and settled pose.

[Orc held idle](orc-held-idle.json) compares a two-handed idle fidget with
empty hands, a primary weapon, two weapons, and a shield.
[One-hand idle](one-hand-idle.json) compares a Wraith's reaching palm and
Leprechaun's coin-flip gesture with and without a weapon in the gesturing
hand. The ordinary breathing, stance and other free-hand motions should
remain while equipment keeps its normal carriage.
[Orc knuckle fit](orc-knuckles-fit.json) and
[Orc armored knuckle fit](orc-knuckles-geared.json) compare unarmed
slender, average and sturdy wearers, including the plate and gloves
loadout. At the idle peak the rendered hands should approach one
another just ahead of the chest, then return to rest. The shared arm
reach uses the fitted hand bounds rather than fixed elbow angles.

[Held flirt](held-flirt.json) independently selects the prolonged-idle
gesture for three matching actors beside an ordinary-idle control. The
primary sword retains its ordinary arm carriage while the free left
palm twirls and blows a kiss; the left mace keeps its ordinary grip while
the free right hand and body keep the rest of the gesture. The bounded views cover rest,
hair-twirl, kiss and release without changing the global boredom clock.

[Jabberwock rake](jabberwock-rake.json) shows the windup, the late warning
from two angles, claw contact, and recovery. The mouth should still read as
open just before the rake, then close as both claws turn down at contact. The
dorsal crest should remain seated in the actual curved torso, as on the
Dragon, without floating spines behind the shoulders.

[Emu combat peck](emu-peck.json) compares the beak's direction at windup,
contact, and recovery. The side view shows the forward reach and the front
view shows the face still aimed at the opponent rather than at the floor.

[Bat bite](bat-bite.json) shows the same bat in steady flight, gathering,
biting, braking, and returning to flight. The front comparison shows both
wings swept back for a narrow silhouette at the bite, then spread for braking;
the oblique view shows the head still leading the dive. At the front brake,
look for an unbroken membrane between the body, the forearm and the wrist;
both Bat and Dragon now use one articulated skin instead of separate rigid
sheets at the joint. The ears have a broad cupped inner surface instead of
a separate pink insert.

[Dragon breath](dragon-breath.json) shows the late inhale, release, and
sustained open jaw from matched side and oblique views. Watch the skull tip
from looking up during the inhale to facing forward while the neck extends.
This plays the Dragon's motion, not a live breath effect.

[Flytrap strike](flytrap-strike.json) shows the rooted warning, wide-open
trap, snap and recovery. [Flytrap hinge](flytrap-hinge.json) inspects the
open lobes from side, oblique and back: the upper lobe provides more of the
opening so the lower bowl stays forward of its supporting stalk. The
relative gape and closed strike pose are unchanged. [Flytrap deaths](flytrap-deaths.json)
compares the three planted wilt performances and settled corpses.
[Wing membrane falls](wing-membrane-death.json) interrupts a Bat bite with
collapse and a Dragon breath with a dramatic fall, showing how both skins
remain connected as the wings fold and the bodies settle.

[Faction liveries](faction-liveries.json) compares the ten founding
presets on one native Sentinel recipe. The actor's optional `livery` names
the uniform. Each `shield:crimson` or other shield carries its own preset.
[Crimson guard](crimson-guard.json) shows the female Sentinel from the
front, rear and gameplay cameras. Inspect the fitted visor, split skirt
and pointed tabard through a hit, dodge and shield removal. Set
`body.woman` to `true` on the ten lineup actors to compare all finishes.

[Faction wardrobe](faction-wardrobe.json) compares native clothing,
wardrobe presets and independently marked equipment. Set an actor's
`livery` to a preset such as `"royal"` to dye the outfit. A separate piece
takes its own optional suffix, for example `"plate-mail:crimson"`,
`"t-shirt:verdant"`, `"plumed-helmet:solar"` or `"robe:imperial"`.
An unmarked piece keeps its authored appearance. Use `held_livery` alongside
`held_item` and `livery` on a ground item for the same comparison. Avoid
supplying two finishes for one prop through both its asset and its preset.

Check the mage's bindings, the centaur's harness and the ghost's pale
fabric. The issued line mixes captured equipment with each wearer's own
colors. The first character wears Crimson plate and carries a Royal sword.

Studio captures accept `"lighting": "daylight"` (the default), `"torch"`
or `"shade"`. These switch between the usual key light, four warm point
lights along the lineup and diffuse ambient illumination.
The Royal guard changes from a matching shield to a captured one, braces
against a hit and removes it without changing uniform.

[Standing reactions](standing-reactions.json) follows a Hero and a Sentinel
at rest, through a hit at tick 100 and through opposite dodges at tick 140.
Watch the hands settle behind the shoulders during breathing, the knees
soften under the recoil and one foot stay planted through the sidestep.
The raised camera shows the same reactions from above.

[Peplum fit](peplum-fit.json) compares the leather lower seam at the waist
on two differently built characters, from front, rear and side views, at
rest and during walking. The native geometry check matches the actual
torso shell triangles rather than guessing their identity from pigment.

[Centaur dramatic fall](centaur-theatre.json) and its [closer oblique
view](centaur-theatre-close.json) show an ordinary fall alongside the rare
dramatic one. The latter uses the same planted-hoof recoil and sideways
weight shift as other four-footed creatures, then settles into the same body.

[Equine ears](equine-ears.json) compares Quagga and Black Unicorn at rest and
walking, including close views of the cupped ears. The same closed skin and
inner pigment recipe is used on the Bat, with species-specific proportions.

[Beast reactions](beast-reactions.json) shows a Quagga, Griffin, Aquator
and Jabberwock taking a hit and ducking sideways. Compare the barrel with
the planted feet. The Jabberwock keeps its front claws free to grasp.
The capture manifest reports Body, Neck and the four Hoof joints where
present, including paws and claws.

[Spell release](spell-release.json) shows a Mage casting fire at tick 25
and a Leprechaun releasing Hex at tick 28. Compare each launch against the
posed right hand or the midpoint of the two hands. The gameplay camera
shows how the two gestures read as the bolts depart.

[Fey theft](fey-filch.json) shows the Nymph and Leprechaun distracting
with the left hand and stealing with the right. Watch the empty hand travel
from full reach at tick 22 to the belt at tick 33 in both views. The elbow
should fold back smoothly without another forward jab or a step.
[Held Nymph theft](fey-held-filch.json) and
[held Leprechaun theft](leprechaun-held-filch.json) compare empty grips, a
primary sword, an offhand mace or shield, and both weapons. The reaching
hand should switch sides when necessary; occupied hands retain normal
carriage. With no free hand, the head and torso still indicate the feint and
withdrawal. These are presentation choices, not changes to the server's
ability or equipment rules.

[Held Bind Wounds](bind-wounds-held.json) and the [upright Mage variation](mage-bind-wounds-held.json)
show the ordinary two-hand bandage, either free hand tending the wound,
and both weapons held low and outward. Compare the bandaging and recovery
from the front and raised cameras. The hands adapt to the actual props while
the kneeling contact path or upright robe pose stays unchanged.

[Medusa crown](medusa-crown.json) captures the scalp attachments from
front, side and rear at rest, then the serpent heads as the gaze develops
and settles. The body and gaze timing should remain unchanged while the
individual roots stay embedded in their shared scalp support.

[Bridal veil motion](bride-veil-motion.json) compares slender and sturdy
Royal Brides at rest, walking, turning, braking and settling. The crown
attachment stays pinned to each head while the free lower sheet trails in
motion and keeps its edge above the floor. [Bridal veil equipment](bride-veil-equipment.json)
adds a cloak and replaces the decorative crown with a helm mid-walk, then
removes the helm so the veil returns without losing the equipped cloak.
[Veil ornaments close](veil-ornaments-close.json) checks the tiny gold flowers
and centers at extreme close range and during ordinary movement.
[Blob detail controls](blob-scope-controls.json) checks the neighboring fur
undercoat and equine joint covers at rest and in motion.

[Ghost optical forms](ghost-optics.json) compares masculine and feminine
translucent and solid ghosts with the same seed at rest, gliding, striking,
and recovering. The spectral fringe is less dense than the coherent train;
the solid cloth retains the same geometry and its ordinary opacity. Use
`"lighting": "shade"` to review the wraithlike silhouette in low light.

[Phantom walk](phantom-walk.json) pairs a Phantom with a Wraith. Follow
the space between the Phantom's arms and waist as the hands sweep back.
The Wraith keeps its arms close under the cloak. Check the blue cuff in
profile at tick 25 when the hair covers the front binding.

[Wraith walk into a fall](wraith-walk-fall.json) pairs sturdy masculine and
feminine Wraiths. Their shrouds release just below the belt as the thighs
advance, then settle with the same attached tattered layers when a fall
interrupts the stride. Boots can remain visible below the torn hem.

[Zombie walk](zombie-walk.json) pairs two native Zombies. Compare the reach
at tick 25 with the step at tick 50 from both cameras. The left hand should
rise as the right foot drags, with a loose wrist and a trailing right arm.
Look for the ragged linen edge below the belt even when hair hides the shirt.

[Rattlesnake bite](rattlesnake-bite.json) shows the windup, contact and
recovery. Compare the raised views at ticks 27 and 34. The spine should
straighten as the head moves forward and the rattle should stay near its
starting point. In profile, look for the fangs folding as the jaws close
and the tongue staying behind the bite.
[Common snake bite](snake-bite.json) repeats the close views for the other
serpent recipe. Both lower jaws continue the skin pigment around the
side-facing scales, retain the pale ventral strip underneath, and preserve
their red palate when open; the bite and raised head poses are unchanged.
[Serpent nostrils](serpent-nostrils.json) compares the paired inset
openings on each fitted skull from the frontal, raised camera. They use
the same sculpt contact and cavity pigment as the equine noses, rather
than separate protruding dots.

[Griffin roar](griffin-roar.json) shows the head lift ahead of the call.
The wings should begin folded, fan out as the beak opens, and fold again
at the end of the display.

[Kestrel talon strike](kestrel-talon-strike.json) compares talon contact
with the recovery where the tail lowers, then returns to its flight angle.
The oblique angle shows the tail while the front angle shows both feet.

[Ice freezing touch](ice-freezing-touch.json) shows the guard fan opening
in the windup. The other fan still leads at contact, and both settle
after the reach. The script plays the motion without a live cold effect. Each
crystal keeps its faceted exterior and glowing tip, with matching rings
across the solid and emissive portions.

[Wisp motion](wisp-motion.json) compares two idle beats, attack, recovery,
and extinguishing. The three independent flame tongues reuse one cached
mesh, changing their tip silhouette while remaining rooted in the heart.
Their motion diminishes with the existing fall; the ember aura and core
path retain their original timing.

[Floater deaths](floater-deaths.json) compares ordinary and dramatic deaths
for Wisp and Ice. [Floater death surge](floater-death-surge.json) isolates
the rare final surge: the core swells and aura spreads before rejoining
the ordinary extinguished or scattered pose.

[Guardian motion](guardian-motion.json) compares slender and sturdy stone
builds at rest, in travel and in combat. The moss and mineral bands remain
part of the original blocks, with fitted fractures on broad stone surfaces
away from the glowing rune. Check the rune, shoulder joints and silhouette
from the front and oblique angles as the arms move. [Guardian face](guardian-face.json) checks the fitted stone smile from front, oblique and near-profile views.

[Aquator corrosion](aquator-corrosion.json) shows both tendrils reaching
at contact. Look at their orange tips in the recovery frame: they curl back
before returning to their resting sway. This plays the motion, not the effect.

[Xeroc ambush interrupted by a fall](xeroc-ambush-fall.json) captures the
extended muzzle from two views before and immediately after a death cue.
The fangs should stay out briefly rather than snapping back into the shell;
the ordinary fall owns the pose once the lunge has released. The mouth
pigment follows the carved interior, keeping the outer cheeks in their
original shell color through all seven views. Individual dorsal scutes
retain their raised geometry and use their own shaded rims and crowns.

The [held equipment audit](../held-equipment-audit.md) explains how to compare
[interrupted actions](held-interrupt.json), [prop silhouettes](held-lineup.json)
and [attachment motion across rigs](held-rigs.json).

[Two grips](held-two-grips.json) compares both equipped hands on a human,
centaur and ghost. The explicit held-grip array is ordered right, left,
each entry an item model with optional surface or livery, or null for an
empty hand. It cannot be mixed with the legacy single held-item fields.
The manifest records both world transforms alongside the legacy right
transform. The fixture tests attachment and pose continuity, not which
weapon a server-selected action actually uses.

For a deterministic capture, set an actor's optional `"held_item"` to a model name
such as `"LongSword"` or `"Staff"`. Biped and Centaur rigs use the same right-hand
attachment as exploration. An optional `"held_asset"` selects a visual appearance,
for example `"item.focus.wand.copper"` with `"held_item": "Wand"`. The held prop stays
in hand when a `dress` or `equipment` event rebuilds the rig. Live playlists do
not support these fields. Each captured actor's `held_transform` is the
equipped model's world matrix in column-major order, or null when absent.
For centaurs the `CentaurSpear` entry in `joints` reports the cosmetic's
animation even when the replacement hides it. The [rig comparison](held-rigs.json)
exercises both transforms during motion and recovery.

Set an actor's optional `"antic": 0` through `3` to select the
corresponding prolonged-idle study, with the actor's own animation clock
starting at zero. Explicit selection gives that actor full study strength
without advancing the boredom clock or enabling antics on other actors.
The normal start, release, movement, action and equipment eligibility
rules still apply. This is capture-only; live playback rejects the field.
Omit it for ordinary scripted idle, action and movement studies.

Each camera specifies position, target and perspective field of view in degrees.
World Y is up. Actor yaw is in degrees. The default flat stage has a neutral
floor at world Y = -0.5 and directional/ambient lighting. The renderer uses the
authored actor position without snapping it to the floor. For foot, root, or
cloth contact checks on the flat stage, start grounded actors at Y = -0.5, as in
[walking-carriage.json](walking-carriage.json), and confirm contact in a side
view. Leave intentional elevation and custom stage surfaces as authored.
Camera projection customization and scene lighting controls remain planned.

Events must be ordered by integer `tick`. Operations for an actor at the same
tick run in source order. Movement reaches that timestamp using the previous
velocity; boundary events affect the following interval. A teleport is visible at
its exact requested position at that timestamp, with no extra movement step.
Tick-zero actor events set up the first rest pose before its rig is built. An
outfit or loadout set at tick zero therefore looks the same as one set directly
on the actor.

- `action`: `name` can be `jump`, `strike`, `thrust`, `heavy`, `focus`, `gesture`,
  `cancel`, or an exact ability ID with an authored animation recipe. For
  example, `{"type":"action","name":"rogue.corrode"}` plays the Aquator's
  corrosion motion. By default only the motion plays. An offline capture
  can give Cast or Hex a `spell_target` point in world coordinates, such as
  `[0, 1, 3]`, to preview the client's fallback flight without a hit flash.
  Set the actor's yaw separately. The manifest includes `spell_origins`
  for launched fallback bolts still in flight, sorted by world X.
  Live playback rejects this field. Unknown names are rejected. A named action
  starts/restarts at phase zero at its timestamp; the following interval advances
  it. Action starts require tick 1 or later; tick zero holds the generated
  rest pose, with the actor facing its authored `yaw`.
- `hit` and `dodge` start a reaction at tick 1 or later. Both accept just
  the type, such as `{"type":"dodge"}`. They preserve the current action
  and velocity in both capture and live playback.
- `death`: optionally set `motion` to `collapse`, `stagger`, or `dramatic`.
  It stops the actor and starts the selected animation at that tick (tick 1
  or later). Omission keeps the original deterministic `collapse` for existing
  scenes. Regular motions take 1.10 s or 1.52 s, and the staged dramatic fall
  takes 3.18 s. Live deaths choose once on the client, with a 5% dramatic
  chance, and may first turn to fit the corridor. This does not affect
  gameplay death or corpse placement. `death-variants.json` compares all
  three motions from left to right with the same body and outfit.
- `airborne` takes a boolean `value` matching the flight state disclosed by
  the server. Set it on departure and clear it on approach. The root still
  follows the specified velocity, so a stationary actor can hover over a gap.
  See `dungeon-flight.json` for takeoff, crossing, hover and landing poses.
- `velocity`: `value` is a world-space vector in units per second. It persists
  until changed; use `[0, 0, 0]` to stop. Root displacement drives the usual gait.
- `teleport`: `position` and `yaw` place the actor and reset animation state.
  Existing velocity is retained.
- `dress`: `outfit` selects a wardrobe while retaining explicit equipment.
  A capture after a `dress` or `equipment` change waits only until every mesh the
  scene now draws has reached the renderer; meshes the old outfit owned, such as
  a cloak, are released and not awaited.
- `equipment`: `items` replaces the explicit loadout while retaining wardrobe.
  Supported pieces are `helm`, `boots`, `cloak`, and one body armour:
  `leather`, `studded-leather`, `ring-mail`, `scale-mail`, `chain-mail`,
  `splint-mail`, `banded-mail` or `breastplate` (plate mail's torso). An empty list
  restores the wardrobe's own pieces. Unsupported anatomy is rejected.

Capture records name a tick and camera. Names contain only ASCII letters,
numbers, underscores or hyphens and must be unique ignoring ASCII case (so
`front` and `FRONT` cannot overwrite the same file on Windows). Authored spelling
is preserved in filenames and manifests. Records are ordered by tick;
multiple cameras at one tick hold exactly the same actor state. The timeline
advances only between ticks, never while changing cameras or waiting for capture
readback. One step is `1 / hz` seconds, with rates from 20 through 240. Rates that
do not divide a second exactly use a duration rounded to nanoseconds.

Successful runs write the original `script.json`, named PNG images, and a
`manifest.json` with status `complete`. Capture records include the tick, clock,
expanded composition, root and selected joint transforms, action phase, camera,
renderer details, image dimensions and labeled FNV-1a fingerprints. These hashes
are consistency checks, not cryptographic provenance. Source revision, dirty
input hash and executable digest are not yet recorded. A failed or interrupted
run must not be treated as complete. An overall 180-second watchdog bounds scene
preparation and capture work; it may reject long runs on slow renderers.

Replay guarantees currently target resolved state on the same executable;
cross-driver pixel identity is not promised. Full joint/cloth diagnostics,
orthographic cameras, action-at-zero initialization, richer motion tracks and
automatic seeded fixture generation remain unfinished. See the implementation
and future contracts in [the art continuation guide](../../../docs/plans/3d-art-continuation.md).

## Windowless capture

Use `landmarks.json` for a wall-height comparison. Set `biome_mix_study` to
`landmarks_0` through `landmarks_5` to walk through the renderer's surface
catalog in groups of four. At the back wall each material has an uncommon
feature on the left and a rare feature on the right. The fixture selects seeds
that trigger the normal mesh generator. In play, each eligible wall-foot cell
has a 14.5% chance of an uncommon feature and a 3.5% chance of a rare one.
One-cell throats and blocked floor cells do not receive these landmarks.
The `variants_0` strip compares natural granite with the granite crypt, and ancient
masonry with the damp sunken vault.

For a whole room at player scale, copy `mine-geode.json` and set
`biome_mix_study` to `surface_0` through `surface_23` in
`CaveSurface::ALL` order. Each room uses one surface throughout, the same
camera and lighting, and ordinary placement seeds. For example, `surface_8`
shows glacial ice, `surface_10` shows coursed granite, and `surface_11`
shows the iron deck. Use `surface_23` for the Megalith room and
`landmarks_5` to inspect its standing stones and lintels.

With the same camera, `contacts_0` through `contacts_4` show these pairs in
left-to-right order. Each pair is sampled at 36% and 64% secondary material.

| Study | Pairs |
| --- | --- |
| `contacts_0` | Stone/earth, basalt/ice, wood/earth, ancient masonry/sandstone |
| `contacts_1` | Limestone/basalt, metal/ice, sewer/earth, stone/sewer |
| `contacts_2` | Stone/fungus, obsidian/ice, sewer/watercourse, stone/roots |
| `contacts_3` | Mine/geode, mine/collapse, ice/geothermal, wood/granite |
| `contacts_4` | Limestone/earth, granite/geode, stone/metal |

The last four pairs use automatic material roles. On walls look for broken
blocks, crusts, forked veins and overhanging layers. On floors look for slab
fragments, clustered nodules, thin mineral ribs and stacked lips.

Use `mine-geode.json` to inspect a mined wall opening into a crystal pocket.
The floor and exposed faces span the primary material, their contact and the
secondary material in one shot. On a copy of the scene, set `biome_mix_study`
to `sewer_outfall`, `rooted_stone`, `mine_fall`, `thaw_vent`, `megalith_glacier`,
`megalith_dirt` or `megalith_roots` to inspect the
other contacts with the same lighting and camera. Use `watercourse_room`,
`rootwork_room`, `geode_room`, `talus_room` or `sinter_room` to fill the entire
room with one of the five materials and inspect its wall and floor deposits.

For a generated-floor comparison at the normal player camera, Rogue depth 1
seed 7 shows crystal pockets beside mine rails, seed 13 shows sewer seepage
in coursed masonry, seed 31 shows basalt dikes in limestone, seed 33 shows
the outfall, and seed 43 shows fungal brackets against limestone. Depth 4
seed 19 exposes buried ashlar, seed 41 shows a mine collapse in a lit room,
and seed 42 places roots along the joints of stone pavers. Compare the same
player position on the same running server to keep terrain, lighting and props
fixed. Deep stair views can expose very little floor. The gradient studies
show the full contact in those cases.

Add `--offscreen` to render the same scene into an image without opening a window
or startup splash. This option is only valid with `--scene-script` and `--capture`;
it is not a headless live-game client or a live-playlist mode. Omitting it retains
the existing windowed review behavior.

Build from the repository root, then run with a new output directory:

```sh
cargo build --manifest-path crates/client-3d/Cargo.toml --bin tor-client-3d --locked
crates/client-3d/target/debug/tor-client-3d --scene-script crates/client-3d/review-scripts/showcase/02-adventurers.json --capture .local/reviews/offscreen-001 --offscreen
```

The executable path above assumes the default target directory; use your configured
`CARGO_TARGET_DIR` instead if set. On Windows, add `.exe` to the executable name.
No display server is needed, but a working graphics adapter and the normal native
build dependencies still are. On Linux, Mesa's Vulkan software driver (Debian's
`mesa-vulkan-drivers`) can provide a CPU adapter when no hardware GPU is available.
`WGPU_BACKEND=vulkan` selects Vulkan explicitly; `vulkaninfo --summary` (from
`vulkan-tools`) can inspect its available adapters. Install packages through your
platform's normal package manager; this mode does not install drivers itself.

The camera and PNG readback share an offscreen target at the script's exact
viewport dimensions, including widths that are not aligned to GPU row padding.
The existing readiness checks, deterministic timeline and capture watchdog apply.
The manifest's `capture_mode` is `offscreen` (or `window` for windowed runs), and
its renderer details identify the actual adapter. A successful process must exit
zero and leave `manifest.json` with status `complete`; partial output is not proof
of a successful run. The in-app 180-second watchdog runs once the application is
updating, so an automated caller should also impose an outer process timeout
(for example 240 seconds) to cover graphics-driver initialization hangs.

On Android, offscreen capture waits for each GPU submission to finish before
rendering another frame. This bounds queued work when there is no window to
pace rendering. The directional shadow map uses 1024 pixels per side and the
unused point shadow cube uses four pixels per side. Fine shadow edges may
differ from desktop captures. These settings apply only to offscreen review.
Allow time for shader assets and imports to load during startup. The renderer
retries these while the watchdog runs and still reports compilation failures.

Software-rendered captures can validate scene construction and image output, not
hardware GPU performance, native window presentation, mouse/keyboard input, audio,
or cross-driver pixel identity. Native client tests remain separate. Linux VM
validation produced inspected 960×540 and odd-sized 641×479 PNGs on Mesa llvmpipe,
with identical repeated same-state captures; this is not a full platform matrix
or a performance measurement.

## Looping showcase

From the isolated checkout, run:

```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File crates/client-3d/review-scripts/showcase-loop.ps1
```

Use `-Cycles 1` for one pass. The default repeats internally in one persistent
window until Escape or window close. Each of the four chapters lasts 40 seconds,
with 8–10 second camera holds and four-second eased transitions. Actors switch
at chapter boundaries; the camera continues smoothly. Compositions preload once
and are reused on each loop. Startup can therefore take longer than one scene.

The cast includes both princess outfits, adventurers, arcane characters and a
creature finale. Walking, gestures, strikes, thrusts, heavy attacks, focusing and
jumps run on wall-clock time. The live inputs are in `live-showcase/`, selected by
`live-showcase.json`. The original `showcase/` capture scripts remain available.

Direct invocation:

```powershell
.local/target-3d/release/tor-client-3d.exe --live-playlist crates/client-3d/review-scripts/live-showcase.json --cycles 1 --diagnostics .local/live-timing.json
```

The diagnostics path must be new and its parent must exist. The wrapper creates
unique run directories under `.local/reviews/showcase/`, preserving previous
results. Close normally to write the final report; forcibly terminating the
process can leave only its initial status. Optional `--proof-frame NEW.png` takes
one asynchronous screenshot without stopping the timeline.

A playlist has `version: 1` and `scenes`, each containing a relative `script` path
and ordered `shots`. Every shot names a scene camera and supplies positive
`hold_seconds` and `transition_seconds`. The last shot transitions to the next
chapter's first camera, including at the loop boundary. All chapters share one
viewport. Scene events retain their tick/hz timestamps and must occur before the
chapter ends (at most 600 seconds). Live scene files may omit `captures`; supplied
capture entries are ignored and do not limit the live timeline. Deterministic
capture still requires ordered captures within its 120-second bound, with events
no later than the final capture.

The title shows average main-frame time and frames exceeding 50 ms. The final
JSON includes main-update and render-cleanup interval distributions, animation
work, long frames, discarded stall time, scene entries, final actor positions/outfits
and composition counts.
These are CPU measurements, not GPU timings or confirmed display drops.
Animation substeps are capped at 50 ms; wall stalls over 250 ms are bounded and
the discarded time is reported. Timing excludes initial renderer warmup.

Deterministic testing still uses `--scene-script PATH --capture NEW_DIRECTORY`.
It advances fixed simulation ticks and holds the pose for screenshot readback;
use live playback when judging animation pacing.


## Yeti surface coat

`yeti-coat.json` captures front, side and rear views at refreshed rest, walking
and a heavy action. It reviews body-coat overlap and silhouette through the
same posed sequence. Native acceptance checks presented bodies and held-camera
poses; emitted-mesh tests own closed topology, embedded roots, surface flow,
mesh budgets and warm-cache reuse. Visual review remains necessary for art quality.

## Centaur rider builds

`centaur-builds.json` captures both sexes across slender, average and sturdy
builds at refreshed rest and during walking. It reviews the shared organic arm
surfaces, moving shoulder caps and spear grip with fixed cameras. Native
acceptance checks presentation, motion, build-dependent shoulder spacing and
preserved reach; mesh tests own arm volume and bent-joint coverage.

## Shared uniform tube surfaces

[Uniform tube outfits](uniform-tube-outfits.json) and [uniform tube creatures](uniform-tube-creatures.json)
review the common constant-pigment tube sampler across garment trim, claws,
horns, hair and different body plans. Authored knots, curvature tolerance,
carried frames and animation are retained; only paint-only spacing is omitted.
Fitted embroidery and other mapped-color paths use their separate sampler.

## Equipment conflicts and bounded sampling

[Head slot body cache](head-slot-body-cache.json) swaps headwear on a Hobgoblin, Orc and a Human with a hooded cloak. Unchanged rigid body recipes reuse their meshes, while the Human's hood collar still changes with the head slot. Check restoration from front and oblique views.

`equipment-conflicts.json` reviews four fixed conflicts in one native process:
long hair with a breastplate, a princess crown under a helm, a mage robe with a
cloak, and a red mage robe with boots. It captures each model while equipped,
after removing the items during a jump, and after restoring them. Run it with a
new output directory:

```powershell
.local/target-3d/release/tor-client-3d.exe --scene-script crates/client-3d/review-scripts/equipment-conflicts.json --capture .local/reviews/equipment-001
```

The generated-model test uses 52 permanent witnesses and 32 seeded samples rather
than multiplying every body, outfit and item combination. It includes independent
equipment selection, valid sex-specific outfits, and an all-slot conflict. The
samples check generated parts, finite geometry and selected coverage rules; they
are not exhaustive collision or animation qualification.

Each failure log records the batch seed, case index and complete composition.
Replay one case against the same source revision (the plan can change across
revisions):

```powershell
$env:TOR_COMPOSITION_SEED = "1592642302"
$env:TOR_COMPOSITION_CASE = "47"
cargo test --manifest-path crates/client-3d/Cargo.toml --release --lib focused_and_seeded_compositions_generate_their_declared_parts -- --nocapture
Remove-Item Env:TOR_COMPOSITION_CASE
Remove-Item Env:TOR_COMPOSITION_SEED
```

Omit `TOR_COMPOSITION_CASE` for the entire bounded plan; change only the seed to
rotate the random tail while preserving the fixed conflicts. Invalid case indices
fail instead of silently running no cases. Use the standard Windows build settings
from the development guide and retain the command output with the tested revision.
The native process acceptance test also checks camera-independent state,
equip/unequip/re-equip identities, animated joints and complete PNG output.

## Ground-loot readability fixtures

`dungeon-ground-loot.json`, `dungeon-ground-loot-labels.json`, and
`dungeon-ground-loot-picker.json` show the same normal-play camera (distance 8.5,
pitch 0.95), a Human scale reference, single loot categories, four individually
arranged stacks, and a seven-stack aggregate. Run any with a new capture output
and `--offscreen` for a no-display render. These are **read-only rendering
fixtures**, not live gameplay or proof of network disclosure, input, or picking.
They share the production ground-item/pile geometry, label/picker widgets,
sculpted cave meshes/materials, and studio lights. The room is deliberately
bounded and deterministic; it does not generate or simulate a dungeon.

Optional capture-only fields:

- `ground_items`: up to 128 exact supported item model names, world `position`,
  and `yaw` in degrees. `disclosed_name` is explicit fixture text, never inferred
  from a model; positive `quantity` defaults to 1. At least one actor or ground
  item is required. Groups larger than four use the shared pile renderer.
- `ground_labels`: show the disclosed names and exact quantities. Every item
  must have a bounded nonempty disclosed name. Otherwise only large-pile stack
  counts appear. Labels are pass-through, not clickable badges.
- `pile_picker`: show the shared picker for the first cell with more than four
  stacks. Requires explicit disclosed names. This static capture has no input or
  gameplay actions; live interaction has separate tests.
- `dungeon`: use the fixed sculpted room and production studio lights instead of
  the flat stage. `floor_color` is three finite values in 0..1; it controls the
  flat stage color or the cave floor palette. A dark variation can use
  `[0.17, 0.14, 0.12]` instead of the included light palette.

Ground items, labels, picker, custom floor colors and dungeon fixtures are rejected by live showcase
scripts rather than silently ignored. Change only the desired presentation field
when comparing captures; keep camera, viewport, placements and lighting matched.

## Authoritative effect appearance review

`effects-appearance.json` is a capture-only presentation fixture for flame/frost
rays, admitted arrow/dagger appearances and a ray with a gap between disclosed
segments. It renders through the ordinary native authoritative-effect staging
function, not an alternative art implementation. Capture ticks are deterministic
at 50 Hz. The final frame checks that instantaneous art has expired without an
invented impact.

The optional `effects` track contains ordered `tick`, `delivery`, `presentation`,
`admitted_assets` and `segments` entries. `presentation` is the public protocol
appearance descriptor. The palette list is explicit: an object name alone never
selects a mesh, and an unadmitted asset keeps the generic fallback. Coordinates
are already-disclosed world points; separated segments remain separated. The
track is bounded and rejected by live playback. It is not a game action or a way
to discover undisclosed entities.

These captures qualify local appearance and playback only. They do not prove
server visibility admission, transport ordering, sustained-effect lifecycle,
Windows rendering or hosted CI; use their separate contract tests for those.

### Touring a running scenario

Run the waypoint helper from the repository root with a built server and headless client in
`TOR_TEST_BINARIES`. It starts a fresh wizard-enabled server and keeps one native 3D client
attached to actor 1 for the whole route. Each stop saves a gameplay PNG and the matching
server observation. The route index records the surface and mix at the player's feet.

```sh
python crates/client-3d/scripts/review_live_route.py --seed 32 --renderer path/to/tor-client-3d --output .local/seed32-tour --stop mixed-hall here -2 0 0 --stop paving here 10 0 0 --stop depth-four 32 6 4 0
```

Numeric destinations use a region ID and region-local X, Y, Z. In this seed, the last stop
lands on Dungeon Level 4. A `here` stop offsets the preceding position in its current region.
For authored rooms, pass `--scenario scenarios/haunted-chapel` and, for example,
`--stop nave 2 2 1 0 --stop vestry 3 1 1 0`. Use a fresh output directory for each run.
