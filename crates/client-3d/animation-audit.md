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

### Follow-up on biped attacks

The original Heavy lost its backward windup in 27 ms. At 50 Hz the hands
swept through the back of the body to the thighs between ticks 20 and 22.
[The revised pose](src/creatures/animation.rs) lifts both hands forward and
overhead, then brings them down into the crouch at 55% of the clip. In the
Windows side view the silhouette rises 14 pixels above rest at 384 × 432
and drops 41 pixels below rest at contact.

Heavy, Thrust, Combo, Bash, Shove and Cast now blend from the loaded pose
directly to the contact pose at `Move::impact()`. The durations and event
times are unchanged. Cast previously finished extending 42.5 ms after
launch. Thrust's largest root step at 60 Hz fell from 0.255 to 0.130 units.

| Revised Human peak in degrees | 30 Hz | 60 Hz | 120 Hz | Peak joint at 60 Hz |
| --- | ---: | ---: | ---: | --- |
| Heavy | 39.5 | 20.5 | 11.3 | Left shin |
| Combo, either side | 50.5 | 25.8 | 13.1 | Upper arm |
| Thrust | 48.5 | 26.3 | 14.3 | Right upper arm |
| Bash | 27.1 | 19.3 | 12.3 | Left shin |
| Shove | 39.0 | 24.6 | 13.1 | Right shin |
| Cast, Ember | 21.7 | 10.9 | 5.6 | Right hand |

Against `8ae5b70a`, 528 of 4,833 sequence summaries changed. All changes
were in the six edited moves and no peak joint angle increased.

### Lead foot recovery

A second pass moved the return step earlier in Heavy, Thrust, Bash and
Shove. The lead boot now lands before leg support fades at 92% of each
clip. The rear ankle stays planted during the step. The 50 Hz Windows
Thrust capture shows the boot moving 22 pixels back by 76% of the clip,
where it previously stayed at full reach.

Compared with `3e6ed8cc`, the Human peak at 60 Hz fell from 20.5° to
14.1° for Heavy and from 19.3° to 17.1° for Bash. No sequence peak rose
in the 4,833-case sweep. Shove still peaks at 24.6° in the rear shin
during the forward drive, before the changed recovery.

### Quick biped gestures

Touch now unfolds the elbow as the shoulder advances. Hook keeps part of
the crouch during the sweep. Fear opens both arms from the gathered pose.
All three reach the existing cue and hold it. The lead foot in Hook and
Touch finishes its return before support fades.

Maximum displacement of the right wrist in model units between successive
60 Hz samples, including the planted-leg correction. The fixture uses a
Human with seed 7 at rest and samples four offsets within each frame.

| Motion | Before | Revised |
| --- | ---: | ---: |
| Touch | 0.330 | 0.114 |
| Hook | 0.208 | 0.108 |
| Fear | 0.201 | 0.085 |

The 50 Hz Windows capture with seed 17 also checks the projected reach
at gameplay scale. At tick 17 the wrist previously dropped to the thigh.
The hand now stays forward, though the commoner still has a closed fist.
These changes affect biped poses. Ice and Aquator keep their own animations.

### Filch

In the [Nymph and Leprechaun scene](review-scripts/fey-filch.json), the
shoulder and elbow now move together from contact to the waist. The right
hand used to dip and push forward a second time. Across ticks 22–37 at
50 Hz, the largest single-frame displacement of that hand fell from 0.094
to 0.051 world units for the Nymph and from 0.074 to 0.040 for the
Leprechaun. The contact position at tick 22 and the paths of both feet
matched the original Windows captures. No item appears in the hand.

### Cast and Hex

The [spell release scene](review-scripts/spell-release.json) compares a
Mage's right hand with the midpoint between a Leprechaun's hands. The
fallback origin used to miss those points by 0.317 and 0.080 world units
respectively. In the 50 Hz Windows captures both errors fell below 0.000001.
At launch the client samples the posed hierarchy once. A missing rig or
hand keeps the old estimate. Server-supplied paths remain authoritative.
The origin is the start of the flight. The first visible frame can show
the bolt farther along if the frame spans the release time.

### Remaining checks

- **Strike** needs a second pass at small projected sizes. Check the hand
  and equipment trajectory in world space during the turn. Keep Strike's
  existing cloak clearance and the planted rear foot. Check free-hand
  expression during Touch separately from the reach.
- **Gesture, SpectralTouch, Focus, Drain, Guard, Step, Mend,
  Breath, Gaze and Bite** need role-specific checks rather than a blanket
  speed change. Verify the ghost's open-palm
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
- **Hurt and dodge** now share the [standing support](src/creatures/animation/stance.rs)
  with ordinary idle poses. Compare the Hero and Sentinel in
  [standing reactions](review-scripts/standing-reactions.json). Both ankles
  hold through recoil. One foot lifts, steps out and replants during a
  dodge while the other stays put. At 50 Hz the supporting foot previously
  shifted over 0.21 world units on each actor. It now moves less than 0.001.
  Attacks and travel retain their own leg motion.
- **Death and revival** have readable distinct endings in
  [death variants](review-scripts/death-variants.json). The largest sampled
  60 Hz changes inside Collapse, Stagger and Dramatic were 6.7°, 9.4° and
  11.8°. Entry is the risk. Ordinary attacks are cleared as soon as death
  is scheduled. Flier release freezes the wing clock and fades over 240 ms
  even when impact is pending. Retain the last displayed pose until impact,
  land airborne victims and check revival from each partially completed fall.
  Keep the shared settled corpse and the existing signature releases.

## 3. Separate idle gestures, antics and secondary motion

- **Standing balance**. Heroes, Sentinels, Scouts, casters, commoners,
  Orcs, Nymphs and Vampires shift their weight over soft knees. The hips
  counter the rib cage, the elbows follow the breath and the head steadies.
  The first 240 ms ease from straight legs into the supported stance.
  The independent foot contacts leave the existing gestures free to play.

- **Leprechaun wrist**. At 1.317 seconds in forced antic 3, the right hand
  turned 158.9° in one 60 Hz frame and 156.5° at 120 Hz. The other 19
  eligible recipes peaked around 10.1° at 60 Hz. The [coin idle](src/creatures/animation/rogue.rs)
  rotates the wrist twice and the [dance](src/creatures/animation/macarena.rs)
  interpolates from that changing pose. A follow-up replaced the wrist
  spins with a short cock and flick. The new peak across all joints in
  this sequence was 20.0°, 10.1° and 5.0° at 30, 60 and 120 Hz. The native
  capture confirmed that the fingers stay outside the cuff. The transition
  test also covers three additional seeds.
- **Antic interruption**. Interrupting the Quagga at quarter lap used to
  move its root 1.164 units in one frame. [Antic playback](src/creatures/animation/antic_frame.rs)
  now releases the last gesture over 0.25 seconds while the next action or
  gait starts. Loops scale with the gesture weight. Spins settle along the
  shortest arc. Serpents, Medusa's crown and Aquator tendrils use the same
  gesture weight as the body. The separate two-handed dance retains its
  immediate input cancellation.
  At 30, 60 and 120 Hz the quarter and three-quarter lap interruptions
  stayed below 9 units/s and 15 radians/s and settled within a third of a
  second. A brief stop no longer restarts the lap. At 10 Hz the Leprechaun
  completes all eight turns without reversing despite the 50 ms solver limit.
  Across 4,833 uninterrupted sequences the recorded peak joint displacements
  were unchanged and peak angle differences stayed below 0.02 degrees.
  These are pose measurements, not frame-time measurements.
- **Idle character**. The Guardian, ground birds and Jabberwock now ease
  between held poses. The robot swivels at the torso so both feet remain
  planted. Its largest joint change fell from 46.1°, 46.0° and 45.9° to
  17.3°, 8.8° and 4.4° at 30, 60 and 120 Hz. The largest remaining change
  is in a forearm. In a 60 Hz Windows close-up, the Emu's beak crossed the
  same 17 pixels in steps of at most 4 pixels. The Jabberwock's jaw now
  moves faster than its neck at all three rates. None of the 4,833 sampled
  sequences had a larger peak rotation than in the lead-foot sweep.
  The Troll scratch still needs review against other arm gestures.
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

### Hair fitting during motion

Against `1a7390d4`, the [control solver](src/creatures/hair_contact/chain.rs)
uses two over-relaxed length sweeps per intermediate motion pass and
ordinary sweeps on the last pass. Construction still uses the original
full solve. On the swinging shoulder fixture, queries fell from 17,723 to
13,889 and worst distance from the full solve fell from 0.00224 to 0.00107
model units. A uniform cut to three ordinary sweeps exceeded the original
0.003 limit. Also checked a 16-control lock at 15, 30 and 60 Hz.

Windows optimized development builds, same host, no concurrent builds.
Times are in milliseconds. The crowd used the same 101-creature save,
seed 7, full profile and 10-second frame statistics window. Hair reports
mean control work per frame on workers and can overlap rendering.

| Distance and run | Frames before / after | Hair before / after | Frame p50 before / after | p95 | Max |
| --- | ---: | ---: | ---: | ---: | ---: |
| 9 A | 597 / 596 | 8.42 / 6.94 | 16.50 / 16.59 | 18.89 / 18.87 | 35.95 / 33.67 |
| 9 B | 555 / 565 | 9.77 / 7.61 | 17.75 / 17.42 | 21.48 / 20.50 | 28.60 / 29.67 |
| 34 | 546 / 557 | 5.35 / 4.55 | 17.57 / 17.40 | 23.27 / 21.67 | 30.73 / 27.54 |

The jumping lineup used `TOR_LINEUP_TIMING=1` with `--women --family nymph
--jump --capture-every 1 --capture-warmup 1 --review-step-hz 50` and an
existing capture directory. Each run produced seven images. Count a gap
only between consecutive unheld five-actor frames when a jump is active
and the current clock advances. This excludes initial model creation
(4.6–4.9 seconds) and readback holds. These are renderer completion gaps,
with full hair fits on the animation path.

| Run | Samples per build | Median hair before / after | Gap p50 before / after | p95 | Max |
| --- | ---: | ---: | ---: | ---: | ---: |
| A | 246 | 47.61 / 44.03 | 51.09 / 47.46 | 57.17 / 58.82 | 108.55 / 110.27 |
| B | 246 | 47.63 / 44.13 | 50.84 / 47.21 | 61.00 / 56.42 | 109.65 / 109.83 |

The five-character lineup still misses its 20 ms step budget. Tail latency
varies across runs. Profile full surface contact and per-lock field sampling
next. Side views of the Human jump and Heavy swing and the five Nymphs
retained the shoulder silhouette. Android verification remains compile-only.

### Same-frame hair fitting across wearers

In synchronous previews, independent wearers now fit their locks on
Bevy's compute pool after posing. The client joins all jobs before updating
mesh assets and drawing. One wearer still runs directly. Gameplay retains
the separate background scheduler. Per-stage counters add work across
wearers, while the lineup's hair timer measures elapsed wall time.

Compared with `2a123dcb` on the same idle Windows host in optimized
development builds. The live runs used `TOR_RENDER_PROFILE=full`,
`TOR_LINEUP_TIMING=1` and `--women --family nymph --jump --capture-warmup 2`
without capture or a forced clock. The fixed runs repeated the preceding
50 Hz capture procedure. Each row compares the same five actors, with run
order reversed for B. Samples use the same active-frame rule as above.

| Jump playback | Frames before / after | Median hair ms | Gap p50 ms | p95 ms | Max ms |
| --- | ---: | ---: | ---: | ---: | ---: |
| Live A | 185 / 358 | 42.32 / 12.14 | 45.26 / 16.66 | 49.80 / 19.68 | 68.87 / 52.26 |
| Live B | 185 / 351 | 43.86 / 12.99 | 46.93 / 16.74 | 52.50 / 21.75 | 69.88 / 45.92 |
| Fixed A | 246 / 246 | 41.96 / 12.86 | 45.02 / 16.67 | 48.52 / 21.20 | 110.33 / 110.79 |
| Fixed B | 246 / 246 | 42.18 / 12.16 | 45.15 / 16.70 | 49.36 / 23.68 | 111.24 / 110.12 |

Live gaps above 33⅓ ms fell from 370 of 370 to 2 of 709. These are
renderer intervals. They cannot establish how many refreshes the monitor
displayed. The fixed captures still show a roughly 110 ms startup spike.
The grouped-fit regression compares the exact control points and mesh
positions with serial fitting. Both builds produced all seven expected
images per fixed run. The largest RGB difference in pair A was one level
per channel, also seen between baseline runs. Tablet timing is unmeasured.

## 4. Preserve species-specific silhouettes

The [specialized poses](src/creatures/animation/rogue.rs) already give many
attacks a clear tell. Protect those landmarks while lengthening the fastest
approaches. The shared 7% strike ramp lasts only 43.4 ms on a basic Strike.

| Rig or family | What reads and what to check next |
| --- | --- |
| Emu | The head retracts before the peck and the toes stay visible. The longer approach keeps the warning and reduces neck travel between frames. |
| Bat and Kestrel | The gather, compressed dive and braking wings read well. The Kestrel leads with its talons earlier. The Bat sweeps its wings through contact and brakes before returning to flight. Check wing motion through delayed hits. |
| Dragon and Griffin | The raised skull and sustained open jaw distinguish breath. Griffin wings open for the call. Check both at gameplay scale with the effect visible. |
| Jabberwock and Xeroc | The rake and ambush now extend over 100 ms. Keep the late jaw warning. The forced Xeroc Strike (49.4° at a front hoof) is a separate action. |
| Aquator and Ice | The tips and fan shapes are more informative than the torso. Corrosion uses Touch, with both tendril roots following the body's approach before delayed tip recoil. The 78.9° hind shin step was a forced Aquator Shove. |
| Serpents and Rattlesnake | The raised view shows the bends tighten and release. The profile includes the snout at extension. Watch the fangs fold against the palate as the eye line moves forward. |
| Equines and Centaur | Prioritize hoof drift through braking, rearing and turning. Keep the Centaur's independent spear aligned to the grip. |
| Flytrap, Wisp and marker | The Flytrap now closes from the displayed gape independently of stalk recoil. Check the Wisp's independent motes and the marker's lack of anatomical gestures separately. |

The [Kestrel and Flytrap](src/creatures/animation/rogue.rs) use about 100 ms
for the approach while retaining the existing impact, hold and recovery.
The shorter 90 ms trial increased peak motion in a few forced clips at
30 Hz. The final curve did not increase any sampled peak joint angle or
offset in the 4,833-sequence sweep. Only these two species changed.

| Largest joint change per frame | 30 Hz | 60 Hz | 120 Hz |
| --- | ---: | ---: | ---: |
| Kestrel Strike, leg | 56.6° → 39.3° | 44.6° → 20.5° | 23.6° → 10.3° |
| Flytrap Bite, jaw | 58.1° → 37.7° | 53.7° → 20.9° | 27.2° → 10.7° |

The Bat dive and Emu peck now share this approach timing. In a separate
Windows scene test at 50 Hz (seed 42, Strike at tick 18), the largest head
displacement over two ticks fell from 0.505 to 0.313 world units for the Bat
and from 0.569 to 0.356 for the Emu. Contact remains at tick 31.02. Sampling
16 starting wing phases and four frame offsets at 25 Hz, the largest Bat
wing step fell from 71.9° to 48.4°. These are pose changes at fixed intervals,
not measurements of render throughput.

The [beast attacks](src/creatures/animation/rogue.rs) now share the same
approach across torso, grasping forelimbs and segmented tendrils. This applies
to the Xeroc ambush, Aquator corrosion and Jabberwock rake. In 50 Hz scene
captures (seed 42, action at tick 18), the largest world-space head movement
over two ticks fell as follows. Both possible 25 Hz offsets are included.

| Action | Before | After | Impact tick |
| --- | ---: | ---: | ---: |
| Xeroc ambush | 0.224 | 0.158 | 31.65 |
| Aquator corrosion | 0.155 | 0.112 | 33.75 |
| Jabberwock rake | 0.383 | 0.236 | 31.02 |

The jaw still snaps closed late in the rake. The Aquator still curls the
tips after contact and uses the same approach when a fall interrupts it.
Sampling the local rotations at 25 Hz with offsets every 5 ms, the peak
Jabberwock forearm step fell from 74.7° to 44.8° and the peak Aquator
tendril root step from 57.5° to 37.1°.

The [rattlesnake bite](review-scripts/rattlesnake-bite.json) now separates
the 100 ms neck extension from the final jaw snap. The snake and rattler
straighten opposing bends to reach forward while keeping the links the
same length. The cheek stripe frames the eye, and the rattler repeats
its dorsal pattern on the crown for the elevated camera.

In 760 × 600 Windows low-profile captures at 60 Hz, the largest horizontal
snout step in the same widened profile fell from 86 to 43 pixels. In the
raised view, between ticks 27 and 34, the head advanced 80 pixels in both
versions while horizontal rattle drift fell from 63 to 16 pixels. These
are projected silhouette measurements from the scripted seed 42 bite.
The separate pose tests sample both species at 25, 30 and 60 Hz.

## 5. Put related effects on one clock

- [Hit feedback](src/camera.rs) counts down and fades on the same
  presentation clock as creature reactions and flights. A frame spanning
  multiple arrivals uses the age of the most recent one. A half-speed
  scene test advances Gaze in 50 ms presentation steps. The torch stays
  neutral through 800 ms and flashes at the first sample after the
  820 ms arrival. Ambient flicker keeps its local clock.
- [Death scheduling](src/creatures.rs) converts flight seconds to
  [pre-roll phase](src/creatures/animation/death.rs) once. A 500 ms flight
  previously added 550 ms. All three variants now preserve the ordinary
  corridor-facing interval with or without a long frame crossing contact.
- [Fallback effects](src/creatures/effects.rs) share the leading bolt's
  320 ms flight duration. Drain starts at the victim, so it still reacts
  at launch. Misses retain travel without an impact flash. Live Breath
  continues to require disclosed geometry. Delayed effects and their lights
  stay hidden until launch. Dark and extinguished lamps also leave the
  visible set and recover their previous visibility on relighting.
- [Camera update order](src/lib.rs) samples the camera before actor following.
  Check labels after camera propagation. Middle-drag and [two-finger
  orbit](src/render_profile/pointer.rs) now retain partial compass steps.
  Pinch measures from the starting distance until it clears the initial
  jitter threshold. Identical gestures sampled over 1, 4, 30, 60 and 120
  updates reach the same heading and zoom. Check door easing, glints, torch flicker,
  hover pulses, log fades, portrait turns and corpse fades during pause and
  speed changes. Ambient time and gameplay time can differ intentionally.

## Acceptance for the next pass

Keep ability and server timing stable. Measure adjacent joint angles, hand
arcs, planted foot drift, root displacement and impact error at several
sample offsets. Inspect side and oblique views plus the normal game camera
with held gear, long hair and layered clothing. Compare fixed-step playback
with actual frame gaps and CPU/GPU timings. Keep screenshots and raw samples
out of Git. Require a real tablet run before claiming Android smoothness.
