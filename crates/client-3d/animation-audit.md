# 3D animation audit

Reviewed the client from **PR #227** at `f42d7484`. The main priorities are
a readable attack arc, reliable timing between bodies and effects, and smooth
transitions into and out of locomotion. Some jerks are authored into the poses.
Improving frame rate alone cannot remove those.

## Evidence and limits

- Sampled the Rust pose evaluator at 30, 60 and 120 Hz with seed 7. All 43
  `CreatureModel` recipes were included, even the placeholder and fallback
  recipes. Each rate covered 1,611 sequences, for 4,833 total. Each sequence
  started with an independent animation state.
- Tested the 23 `Move` variants as 27 cases. These included both Combo sides,
  Ember and Travel casting, Travel and Amber touches, Gold and Teal guards,
  Ember breath and Teal bite. Also sampled a constant-speed stride, 18 seconds
  of idle, each available numbered antic, hurt, dodge and three death motions.
  Action sampling disabled ordinary idle layers. The pose sweep deliberately
  forced combinations that live gameplay may never request.
- Compared consecutive local joint rotations and offsets for joints present on
  each rig. No nonfinite results were detected. The largest angle is a screening
  metric. A large deliberate snap can work, and a small angle at the shoulder
  can still move a hand a long distance. Offsets are in model units.
- This measures one time grid per rate. It excludes world-path corrections,
  separate segment placement, mesh deformation, camera motion, input latency,
  frame presentation and the handoff between clips. Those need separate checks.
  The sweep does not establish coverage of every costume, seed, sex, direction,
  ability combination or interrupt.
- Inspected a grounded 50 Hz Human sequence for Heavy, Thrust, fire casting and
  Jump. Ran 15 additional [review scripts](review-scripts/README.md) in the
  native Windows renderer, comparing selected stages. Also measured an
  interactive lineup. Android evidence is compile-only.
- The ordinary [bestiary](src/bestiary.rs) group cycle only runs 20 moves.
  It omits Gesture, Filch, SpectralTouch, the other Combo side and several
  accent variants. The 12-second idle view cannot show a full 36- or
  48-second rotation. Use forced antics for shape and natural playback for
  entry, interruption and eligibility.

## 1. Fix the motion within attacks first

Peak change between successive poses in degrees, Human, using the strongest
local joint for each sequence. The joint producing the peak may change with rate.

| Motion | 30 Hz | 60 Hz | 120 Hz | Peak joint at 60 Hz |
| --- | ---: | ---: | ---: | --- |
| Heavy | 166.1 | 102.4 | 71.3 | Upper arm |
| Combo, either side | 85.1 | 77.7 | 50.7 | Upper arm |
| Thrust | 79.0 | 69.0 | 40.9 | Right forearm |
| Bash | 60.4 | 52.4 | 35.8 | Left forearm |
| Shove | 75.1 | 44.3 | 40.2 | Right forearm |
| Touch | 50.5 | 44.4 | 23.9 | Right forearm |
| Strike | 63.8 | 33.2 | 16.7 | Right upper arm |
| Jump | 26.3 | 14.4 | 7.5 | Left shin |
| Macarena | 20.0 | 10.1 | 5.0 | Left forearm |

[The biped pose code](src/creatures/animation.rs) builds several strikes from
overlapping envelopes. In Heavy, both arms rotate backwards behind the head,
then lose the 2.7-radian windup in 27 ms. In the side view the hands sweep
through the back of the body and down to the thighs between ticks 20 and 22.
The apparent missing motion is present even with fixed simulation steps.

- **Heavy** should lift the hands forward and overhead, lead down with the
  torso and elbows, then settle into the knees. Preserve the impact at 55%
  and retain a brief low follow-through so the weight reads.
- **Thrust, Combo, Bash and Shove** should interpolate directly from the
  loaded pose through contact. Their 16.5–20 ms releases leave too little time
  to see the direction change. Start the acceleration earlier. Keep the
  existing contact deadlines and give the point, backhand, shield and body
  distinct paths. Thrust moved the root 0.255 units in one 60 Hz step.
- **Strike, Hook and Touch** need a second pass at small projected sizes.
  Check the hand and equipment trajectory in world space during the turn.
  Keep Strike's existing cloak clearance and the planted rear foot.
- **Cast and Hex** need distinct releases. A fire or cold Cast is only 32%
  through release when its cue fires at 45%. Its hand finishes extending
  42.5 ms later. Match the hand to the launch point and let the wrist continue.
  Hex's symmetrical sustained gesture can remain quieter.
- **Gesture, Filch, SpectralTouch, Focus, Fear, Drain, Guard, Step, Mend,
  Breath, Gaze and Bite** need role-specific checks rather than a blanket
  speed change. Verify Filch's empty-hand withdrawal, the ghost's open-palm
  reach, the guard silhouette, the kneeling support in Mend and the direction
  of gaze and breath against an actual target. An accent alone will not make
  identical silhouettes distinguishable from the normal game camera.

## 2. Preserve the pose at transitions

- [Anim::act](src/creatures.rs) clears walk contacts. The existing entry
  transfer covers Hero and Hobgoblin Strike, Emu Strike and Aquator Touch.
  The base arm swing also changes formula as soon as an action exists. At
  phase zero and full speed a male Hero loses about 16° before the attack
  contributes. Preserve the last foot targets and gait phase until the new
  pose takes over. Extend the [Hobgoblin comparison](review-scripts/hobgoblin-strike-recovery.json)
  to starts, braking, turning, repeated attacks and interrupted recovery.
- **Jump** has a clear reach, tuck and absorption. Its parabolic lift starts
  and ends at about 2.61 units/s in magnitude while the adjacent supported
  pose eases to rest. Carry velocity through the ankle push and knee catch.
  Test moving takeoff and 16/33/50 ms frame intervals. The forced lineup
  jump does not produce the same lift for non-bipeds. Judge displacement
  of feet and hips rather than the action timer.
- **Hurt and dodge** add root motion after support. A dodge can move the
  whole actor sideways 0.28 units with a 0.25-radian roll. Recoil through
  the upper body first and use an explicit side step and replant for dodge.
- **Death and revival** have readable distinct endings in
  [death variants](review-scripts/death-variants.json). The largest sampled
  60 Hz changes inside Collapse, Stagger and Dramatic were 6.7°, 9.4° and
  11.8°. Entry is the risk. Ordinary attacks are cleared as soon as death
  is scheduled. Flier release freezes the wing clock and fades over 240 ms
  even when impact is pending. Retain the last displayed pose until impact,
  land airborne victims and check revival from each partially completed fall.
  Keep the shared settled corpse and the existing signature releases.

## 3. Separate idle gestures, antics and secondary motion

- **Leprechaun wrist**. At 1.317 seconds in forced antic 3, the right hand
  turned 158.9° in one 60 Hz frame and 156.5° at 120 Hz. The other 19
  eligible recipes peaked around 10.1° at 60 Hz. The [coin idle](src/creatures/animation/rogue.rs)
  rotates the wrist twice and the [dance](src/creatures/animation/macarena.rs)
  interpolates from that changing pose. A follow-up replaced the wrist
  spins with a short cock and flick. The new peak across all joints in
  this sequence was 20.0°, 10.1° and 5.0° at 30, 60 and 120 Hz. The native
  capture confirmed that the fingers stay outside the cuff. The transition
  test also covers three additional seeds.
- **Antic interruption**. Zoomies and several aerial or spinning antics
  apply root translation or yaw at full strength even at tiny blend weights.
  At quarter progress a 0.7-radius circular run already moves about 1.16
  units. Blend position, retain the outgoing orientation on interruption
  and settle along a short arc. Multiplying an accumulated multi-turn angle
  by the fade would visibly rewind it. Use the same rest and quiet gates
  for independent Medusa and Aquator segments.
- **Idle character**. Keep the deliberate Guardian robot stops, but check
  the 46° head step at 60 Hz. The Emu and Jabberwock use rounded neck angles.
  A quick eased dart with a hold can keep the alert character without a
  single-frame jump. Check the Troll scratch against other arm gestures.
- **Hair and cloth**. In one live five-character lineup per family, median
  frame gaps were 16.7 ms for Warriors, Mages and Orcs, and 37.2 ms for
  Nymphs. Median hair work was 0.16, 11.44, 0 and 33.87 ms respectively.
  A build was running during the demo. The offline path waits for full
  surface fits, whereas gameplay budgets background solves. Reproduce on
  an idle host, profile the [surface solver](src/creatures/hair_contact.rs)
  by stage and compare hair lag during quick turns. Prioritize the shoulder
  silhouette and allow occasional minor intersection instead of rigid
  separation. Keep close and distant tests for attached cloaks, robe folds,
  aprons, tunics, veils, ghost trains and moving hems.

## 4. Preserve species-specific silhouettes

The [specialized poses](src/creatures/animation/rogue.rs) already give many
attacks a clear tell. Protect those landmarks while lengthening the fastest
approaches. The shared 7% strike ramp lasts only 43.4 ms on a basic Strike.

| Rig or family | What reads and what to check next |
| --- | --- |
| Emu | The head retracts before the peck and the toes stay visible. Keep the warning while smoothing the neck. |
| Bat and Kestrel | The gather, compressed dive and braking wings read well. The Kestrel leg can move 44.6° in a 60 Hz Strike frame. Lead with the talons earlier and continue wing motion through delayed hits. |
| Dragon and Griffin | The raised skull and sustained open jaw distinguish breath. Griffin wings open for the call. Check both at gameplay scale with the effect visible. |
| Jabberwock and Xeroc | Keep the late jaw warning and forward rake. Xeroc Strike peaks at 49.4° at a front hoof. Check contact release and its interrupted ambush. |
| Aquator and Ice | The tips and fan shapes are more informative than the torso. Preserve their delayed recoil. Aquator Shove reached 78.9° at a hind shin in the forced sweep. Check which actions are actually dispatched. |
| Serpents and Rattlesnake | The bite opens and closes clearly. The side capture crops the snout at extension. Widen the camera and measure jaw, tongue and segment paths separately. |
| Equines and Centaur | Prioritize hoof drift through braking, rearing and turning. Keep the Centaur's independent spear aligned to the grip. |
| Flytrap, Wisp and marker | Flytrap Bite moves the jaw 53.7° in a 60 Hz frame. Hold the warning, then accelerate into closure. Check the Wisp's independent motes and the marker's lack of anatomical gestures separately. |

## 5. Put related effects on one clock

These are code findings. Validate with live outcomes and playback pacing.

- [Camera feedback](src/camera.rs) consumes pending hurt with unscaled
  frame time. [Creature reactions](src/creatures/animation.rs) and
  [effects](src/creatures/effects.rs) use presentation pace. At half speed
  a 0.5-second flight can trigger the red flash half a second early.
- [Death scheduling](src/creatures.rs) subtracts seconds from a normalized
  pre-roll which [death timing](src/creatures/animation/death.rs) converts
  back using 1.1 seconds. A 0.5-second delay adds 50 ms too much. Keep
  pending impact time in seconds or convert once at the boundary.
- Fallback Gaze returns 250 ms for a 320 ms bolt. Breath returns 300 ms.
  Derive the arrival from the actual leading projectile. Fallback bolts
  always request an impact even when the action did not land. Preserve
  travel but suppress false contact cues. Keep authoritative paths separate.
- [Camera update order](src/lib.rs) samples the camera before actor following.
  Check labels after camera propagation. Middle-drag and [pinch](src/render_profile/pointer.rs)
  can discard small per-frame deltas. Accumulate motion and compare identical
  drags at several frame rates. Check door easing, glints, torch flicker,
  hover pulses, log fades, portrait turns and corpse fades during pause and
  speed changes. Ambient time and gameplay time can differ intentionally.

## Acceptance for the next pass

Keep ability and server timing stable. Measure adjacent joint angles, hand
arcs, planted foot drift, root displacement and impact error at several
sample offsets. Inspect side and oblique views plus the normal game camera
with held gear, long hair and layered clothing. Compare fixed-step playback
with actual frame gaps and CPU/GPU timings. Keep screenshots and raw samples
out of Git. Require a real tablet run before claiming Android smoothness.
