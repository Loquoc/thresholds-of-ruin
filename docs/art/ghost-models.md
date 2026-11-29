# Ghost models

The 3D client has two appearances for the same legless ghost rig:

| Asset disclosed by the scenario | Appearance |
| --- | --- |
| `creature.undead.ghost` | Translucent linen and vapor, with a fading train |
| `creature.undead.ghost-solid` | Opaque linen and train |

Both appearances resolve the same body variant for a given individual. The
bearded pilgrim wears loose, staggered wraps; the woman's crossed linen and
torn veil use the same tail construction. The renderer keeps faces and hair
readable in both modes. Only the solid body casts a shadow; a translucent ghost
does not leave an opaque silhouette on the floor. There are no leg or foot
meshes under the train, and travel is animated as a glide, not a walk. The waist
and crown stay anchored
while the vapor train and veil follow starts, turns, and stops with progressively
freer hems. Both optics share the same motion. On death, the ghost releases its
last glide or gesture into one of three falls: a backward recoil, a sideways
veer, or the rare dramatic rise before descending. Each ends in the same
settled body as a discovered corpse. This does not change the standard death
timings, corpse fade, occupied cells, combat, perception, or any plane rules.

In the native review script, use `Ghost` or `SolidGhost` as the model and set
`body.woman` explicitly to compare the two bodies. For a four-way comparison
through idle, glide, turn and recovery to idle, run:

```sh
tor-client-3d --scene-script crates/client-3d/scripts/fixtures/ghost-study.json \
  --capture NEW_CAPTURE_DIR --offscreen
```

These two asset choices use fixed optics. The haunted chapel instead declares
`creature.undead.ghost.haunted-chapel`: the 3D client draws a disclosed ghost
translucent from the Material Plane and solid from the chapel's Ethereal Plane,
even before the pilgrim learns the latter's name. Both looks preserve the same
appearance seed. The rule does not create an actor from an echo or reveal a
ghost that the server has not disclosed.
