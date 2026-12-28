# Ghost models

The 3D client has two appearances for the same legless ghost rig:

| Asset disclosed by the scenario | Appearance |
| --- | --- |
| `creature.undead.incorporeal.ghost` | Translucent linen and vapor, with a fading train |
| `creature.undead.incorporeal.ghost.solid` | Opaque linen and train |

Both appearances resolve the same body variant for a given individual. The
bearded pilgrim wears loose, staggered wraps; the woman's crossed linen and
torn veil use the same tail construction. The veil sits within the crown
rather than hovering above the hair. It uses continuous lighting and pigment
across the cloth while keeping its ragged hem. Both outfits use softly lit
sleeves with uneven, torn edges. The renderer keeps faces and hair readable
in both modes. Only the solid body casts a shadow; a translucent ghost does
not leave an opaque silhouette on the floor.
There are no leg or foot meshes under the train. Its folded vapor column
shares lighting and pigment around the rounded surface. The peeled strips
keep their separate edges but shade smoothly toward each taper. Short,
uneven pieces frame the front of the waist, while the longer ribbons trail
behind so they do not read as legs mid-turn.

At rest the figure drifts with relaxed arms, without shifting onto a leg;
travel is a glide, not a walk. The chest banks into a moving turn while the
head counterbalances, then both level as the ghost slows. The waist and
crown stay anchored while the vapor train and veil follow starts, turns, and
stops with progressively freer hems. In vertical glides, the linen draws in
on the way up and streams farther back on the way down. Both optics share
the same motion. An
unarmed ghost reaches out with an open palm
on the normal melee cue instead of miming a weapon swing. The train and veil
trail the reach and settle without pulling their anchors loose. The train
still trails the reach during a descent, but the two motions add less bend
together so the tip does not flip as high.

On death, the ghost releases its last glide or gesture into one of three
falls: a backward recoil, a sideways veer, or the rare dramatic rise before
descending. Each ends in the same settled body as a discovered corpse. This
does not change death timings, corpse fade, occupied cells, combat,
perception, or any plane rules.

In the native review script, use `Ghost` or `SolidGhost` as the model and set
`body.woman` explicitly to compare the two bodies. For a four-way comparison
through idle, glide, turn and recovery to idle, run:

```sh
tor-client-3d --scene-script crates/client-3d/scripts/fixtures/ghost-study.json \
  --capture NEW_CAPTURE_DIR --offscreen
```

Compare `056-front` and `056-rear` at the same instant of the turn. Look for
short, torn linen over one curved train from the front, and long, free
ribbons from the rear in both optical modes. Check the shapes visually
rather than matching pixels.

For a matching four-way combat study, use a new capture directory and run:

```sh
tor-client-3d --scene-script crates/client-3d/scripts/fixtures/ghost-actions.json \
  --capture NEW_ACTION_CAPTURE_DIR --offscreen
```

The action study starts each death from the same open-palm attack. The
numbered shots show the three falls and their settled poses. Compare the
reach hand, crown and waist attachments, and the trail as each body settles.
The scene resets the figures between takes; the chosen deaths are fixed
for review, not sampled from the game's probabilities.

To see how those motions combine, run the descent study:

```sh
tor-client-3d --scene-script crates/client-3d/scripts/fixtures/ghost-descent-touch.json \
  --capture NEW_DESCENT_CAPTURE_DIR --offscreen
```

The ghosts rise, turn downward into an open-palm attack, and then stagger
and fall without a scene reset. In `04-reach-front` and `05-reach-rear`,
compare the same instant from two sides: the hands should match across
optics, the hem should trail rather than flip sharply up, and the waist
and crown should stay attached. Compare the held reach to `06-death-entry`
and `08-settled` for the release into the fall.

The two model names use fixed optics. The haunted chapel instead declares
`creature.undead.incorporeal.ghost.chapel`: the 3D client draws a disclosed ghost
translucent from the Material Plane and solid from the chapel's Ethereal Plane,
even before the pilgrim learns the latter's name. Both looks preserve the same
appearance seed. The rule does not create an actor from an echo or reveal a
ghost that the server has not disclosed.
