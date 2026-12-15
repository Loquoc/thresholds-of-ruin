# Held equipment and animation audit

Reviewed the Windows 3D client at `4c739f7e`. Start with pose continuity and
the centaur attachment hierarchy. Both defects are visible in native captures
and repairable without changing item meshes, networking or gameplay timing.

## Reproduce the visual findings

Use the [capture instructions](review-scripts/README.md) with the scenes
below. Use a fresh output directory per run. Left to right follows actor order.
These are animation probes. The script can pair an item with any action,
including combinations the server might never select.

### 1. Interrupted actions visibly snap (fixed for the captured cases)

[Interruption scene](review-scripts/held-interrupt.json) plays the same
animation on three identical humans at 50 Hz. Compare t18 and t19. The left
figure continues, the middle starts Heavy and the right cancels. In the original build the latter
two suddenly straighten and the prop drops across the image.

| Transition | HandR travel in world units | HandR rotation in 20 ms |
| --- | ---: | ---: |
| Continue | 0.206 | 37.7° |
| Replace | 0.298 | 113.0° |
| Cancel | 0.298 | 113.0° |

Measured from consecutive manifest world transforms. Use the distance between
translations and the shortest angle between scale-normalized rotations.
The three rotations on the preceding step were all 45.5°. This is a pose
discontinuity even with consecutive samples. It says nothing about GPU frame
times or the frequency of interruption in live play.

`Anim::act` in [creatures.rs](src/creatures.rs#L1773) discards entry transfer
when another action is active and starts the next clip at zero. The standard
[rest wrist angle](src/creatures/animation.rs#L2944) also returns as the new
action begins. Preserve the outgoing upper-body pose and decay its local
rotation and translation offsets across a short transition, including cancel.
Keep the incoming cue clock, foot contacts and authoritative events intact.
Exclude teleports and rig replacement from stale pose reuse. Test repeated
interruptions at several phases and frame rates. Compare maximum angular
steps to the uninterrupted motion and check the new cue still arrives on time.

**Windows follow-up.** The [transition](src/creatures/animation/transition.rs)
reads the displayed local transforms during interruptions. It eases toward
the incoming clip over at most 140 ms, finishing by the new cue. Stationary
bipeds also transfer their pelvis and ankle targets through the leg solver.
Walking retains its existing contact logic.

The native regression extends the scene through t30. Across both replacement
and cancellation, the largest 20 ms hand rotation from t18 through t30 was
37.7°, matching the control. The maximum hip step fell from 0.144 to 0.049
world units and the returning foot's largest step fell from 0.163 to 0.035.
The supporting foot remained within 0.003 units of its t18 position. Action
names and phases matched the original at every common sample. The scalar
transition was also checked at 30, 50, 60 and 120 Hz. These measurements cover
pose continuity, not display frame pacing or Android performance.

### 2. Centaur replacement loses part of the animation (fixed)

Run [rig comparison](review-scripts/held-rigs.json) twice, removing
`held_item` from every actor in a temporary copy for the second run.
The centaur still has its authored cosmetic in that control. Before the fix, at t17 the
disclosed replacement projected upward across the face while the original
projected below the hand. The two right-hand matrices match exactly at **24
of 24** samples. A hand-only regression would pass.

[The authored child](src/creatures/geometry/quadruped.rs#L456) has its own
[animated joint](src/creatures/animation.rs#L3546).
[Visibility reconciliation](src/scene.rs#L2279) now applies the animated
joint's local motion to the matching replacement before world transforms
propagate. It recomputes from the asset's rest transform whenever the joint
or attachment changes. Other items retain their own placement.

The native test compares the replacement's world orientation with the
animated reference at all 24 samples. On Windows the t17 difference fell
from 65.7° to below 0.001°. The largest discrepancy in the full sequence
also stayed below 0.001°. The original reference for the replacement uses
its former fixed attachment relative to the recorded hand. Every previously
recorded body joint and action phase matched across all four figures.

The same paired runs gave identical right-hand transforms at all 24 samples
for Human and Troll. Ghost changed at seven Strike samples, consistent with
[its unoccupied variant](src/creatures.rs#L1495). Retain that distinction.

### 3. The second hand often gestures at empty space

[Lineup](review-scripts/held-lineup.json) compares Greatsword, Shortbow,
Staff, Mace and empty hands with matching bodies. Check t0 for resting
silhouettes, t17 for a moving pose, t89 for Heavy, t140 for Thrust and t205
for Jump. At t89 the free fist is visibly beside the prop, especially on the
first and third figures. The first figure's hand origins are 0.160 world
units apart. That distance describes the pose, not the actual mesh gap.

[Heavy](src/creatures/animation.rs#L3000) drives both arms symmetrically.
[Action selection](src/creatures.rs#L1466) has very little information about
the visible model. Odd follow-ups animate the [left side](src/creatures/animation.rs#L3087)
even when only the right carries anything. Decide explicitly when a free-hand
accent is intended. For poses that imply contact, give the visual asset an
optional second contact marker. Blend toward it only for relevant poses and
unoccupied hands. Start with authored offsets. Reserve a bounded two-bone
solve for close figures if body variation still leaves obvious separation.

## Other findings from source inspection

These are coverage gaps or risks. The offline scenes bypass inventory
selection, live model loading, network effects and prolonged-idle scheduling.

| Priority | Finding | Change and acceptance check |
| --- | --- | --- |
| High | [Appearance](model/src/appearance.rs#L421) preserves two slots and both surfaces. [Live display](src/scene.rs#L2181) chooses the first equipped weapon or wand in inventory order for self and only slot zero for others. [Animation](src/scene.rs#L1608) counts either slot. | Resolve one visual loadout per actor. Preserve structured slot identity [before conversion to text](model/src/observation.rs#L428). Test reversed inventory, slot one alone, both slots, surface-only swaps and aliases with an empty primary. Verify current scenario reachability separately. |
| High | [Biped hands](src/creatures/geometry/biped.rs#L2127) enlarge all child geometry by 1.22. Centaurs have a separate pivot. The sampled hand-to-torso scale ratios were 1.22 for Human, Ghost and Troll and 1.00 for Centaur. | Separate hand mesh styling from prop scale. Keep intentional actor scale. Check the same asset on several builds before changing existing proportions. |
| High | Hand shape depends on style and gloves at construction. A bare trailing ghost can display an open right hand while occupied. [Item transforms](src/props.rs#L1210) use fixed rotation and one shared palm target. Mace still uses the generic fallback. | Cache open and closed hand variants independently of the torso. Switch on occupancy without rebuilding the figure. Check visible mesh contact in front and side views, including gloves and redress. |
| Fixed | [Worker completion](src/creatures/loading.rs#L689) used to clone the entire view and reconcile every hand. | [Install just the ready hand](src/scene.rs#L2204) using current primary appearance or borrowed player inventory. A loader-only regression covers late surface changes and empty primaries with conflicting aliases. Frame-time savings remain unmeasured. |
| Fixed | [Death handling](src/scene.rs#L1106) could expose a hidden cosmetic when a centaur finished loading after death. | Preserve suppression through [late installation](src/scene.rs#L2204). Regression tests cover both empty and occupied cases without registering a live hand on the fallen body. |
| Medium | [Cosmetic effects](src/creatures/effects.rs#L343) approximate a hand from height and direction using [goal positions](src/scene.rs#L1610). | Check a moving, turning actor at effect launch. For local effects sample the current posed marker and preserve disclosed flight paths and arrival times. |
| Medium | [Idle occupancy](src/creatures/animation.rs#L277) checks the right hand only. Some antics rotate the wrist repeatedly. Shield-themed gestures exist, but no dedicated consumer of the disclosed shield field surfaced in the 3D renderer. | Exercise prolonged idle with each occupied side, swaps during antics and empty hands. Require the intended visible accessory or select a neutral variant. Verify actual shield disclosures before adding geometry. |
| Lower | [Unresolved worn assets](model/src/appearance.rs#L436) fall back to RingMail for every class except Weapon. | Check whether unknown wand appearances can reach a hand slot. Use a neutral class-appropriate fallback and avoid implying undisclosed information. |

## Live inventory follow-up

The Windows equipment process test now opens the unified inventory with
**I**. F6 requests control transfer. At 1766 × 928, the old vertical stack
allocated a 715 × 180 texture to the model. Placing the twelve slots beside
the preview gave it 318 × 468 pixels. The portrait remains attached to the
live character through rotation, removal and re-equipping. Smaller panes
retain the stacked layout. Tablet layout and GPU cost still need device checks.

## Implementation and verification order

1. Continuity and visible-child regressions now cover the two measured
   defects. Keep [the shared live and review attachment path](src/review_script.rs#L508).
2. Separate slot identity, visual sockets and hand geometry. Keep attachment
   descriptors small, reuse meshes across wardrobes and avoid per-frame
   vertex queries or full-body regeneration. Exercise the live process with
   two observers, equipment changes, late model installation and death.
3. Add pose variants and optional secondary contact. Check silhouettes at
   normal gameplay distance and close up, including long sleeves, cloaks,
   varied builds, locomotion, landing and interrupted recovery. Prioritize
   floating hands and large discontinuities over slight cloth intersections.
4. Profile crowd entry separately from steady animation on Windows and an
   Android tablet. Compare frame-time tails, animation CPU time, attachment
   churn and draw counts. Keep distant poses cheap and check for visible
   changes at detail transitions. No performance gain is established here.

The three saved scripts produced 58 frames on Windows. A second run reproduced
all recorded joint matrices. The additional control contributed 24 frames.
The original focused Rust and native tests passed, including the centaur,
held-item bestiary and humanoid animation checks. The new native comparison also
checks visible prop motion on the centaur. Android, live multi-observer play and
exhaustive mesh intersection testing remain unverified.
