# Rogue-O-Matic findings and follow-ups

For the current policy, experimental setup, and results across fresh seeds, see the [Rogue policy study guide](rogue-policy-studies.md).

In a recorded seed 45 run the archer took 30 shots, including 18 with a
hostile in melee contact and the starter mace in inventory. Keeping the
mace ready for close encounters and drawing the bow at range cleared
floor 2 on the same seed. With nearby arrow recovery enabled, 27 arrow
pickups resolved before the run stopped on floor 3.

At tick 37,210 on that floor the server rejected an exploration move west
with `invalid_action` and the message `Intention is unavailable`. An
independent run reproduced the same rejection. The saved decision showed
16/16 Health, no visible hostile, hold, or condition, and west among the
walkable directions. The destination had no disclosed wall, door or trap.
The observation reported downward velocity. On a copy of the save, a wait
advanced the clock 100 ticks, after which walking west succeeded. A run that
waited for landing continued to floor 13 and died there.

Recovery used two different food budgets. A short rest in shelter could
spend food reserved for the return journey, while a player carrying the
Amulet still budgeted for floors it had already climbed. Short and full
rests now both reserve the estimated travel time. On the ascent this
includes the current floor and shallower floors. A live two-floor fixture
verified that the player picked up the Amulet, waited for a Health point
with food available, and climbed when the remaining travel cost consumed
the rest budget.

On the next three development runs, the wounded player reversed a food
scouting move to walk back toward the stairs for recovery. Counting consecutive
move pairs that returned to the same cell, seeds 49 and 47 had 111 and 37
such reversals respectively. Seed 42 had none. On seed 49, resting in place
when affordable and otherwise following the food scout reduced those reversals
from 111 to one. It still died of injury on floor 15 after 6,340 actions,
with reserve at −47 on its last decision. The control died on the same floor
with 216 reserve. In particular the variant spent 196 actions resting on
floor 12, compared with none in the control.

On seed 47 the same comparison eliminated all 37 scout–stair reversals.
That run died on floor 15 after 6,028 actions. Its control reached floor 16
and stopped on a stalled teleport-away action, so the improved navigation
has not yet translated into a deeper run.

Scouting sometimes pays for equipment instead of food. Across the three
budget-control runs on seeds 42, 47 and 49, there were 920 moves labeled
`scout_for_food` on 15 floor visits. From the first scouting move to the end
of each uninterrupted visit, only one visit included a food pickup. A floor
visit can include other decisions before the player leaves. Seed 42 collected
armor during its scouting visit and seed 47 collected potions. Future choices
about spending turns on undisclosed food should account for this yield and
for the earlier successful floor-26 retrieval.

The current player can also recover while advancing along a known safe
stretch of the active food route. It rests before entering an unexplored or
recently dangerous cell when the budget permits. In a live underfunded
descent it took damage after leaving the stair, followed an already visited
step even with enough reserve to rest, gained Health while walking, collected
a ration and then turned back toward the stair. In the paired seed-49
campaign this version eliminated all 111 scout–stair reversals. It spent
zero turns resting on floor 12, down from 196 with the in-place rule, but
spent 950 turns resting on floor 14. It died of injury on floor 15 after
6,543 actions with nutrition reserve at −837 on its last decision. The
remaining recovery cost is concentrated away from the floor-12 food route.

On development seed 49 at `843d00f8`, floor 15 had 31 sequences where
the player took a step toward the stairs and immediately moved back to
shelter to recover. It could afford the next point of Health even when its
food budget ruled out a full rest. A live two-floor fixture verified that
it waited in shelter, resumed travel after the danger expired, and gained
one Health at the first decision after its predicted recovery deadline.
On the same seed, changing recovery alone removed all 31 such reversals.
The bot spent 759 actions recovering on floor 15, compared with 233 before.
It died of injury there after 6,442 actions with reserve at −103 on its
last decision. Avoiding a reversal alone did not solve the food problem.

An independent seed-49 rerun reproduced the floor-15 death at tick
639,697. Three turns before death the player had 13 Health. A healthy troll
two cells away had previously caused 19 Health loss, and the player could
aim a charged polymorph staff at its visible body along a clear ray.
An adjacent aquator caused the bot to skip all devices for approaching
enemies. The troll was still a valid target after entering contact.
Replaying each of the final three decisions independently now selects the
troll for polymorph. A live encounter separately verified that the cast
resolved and reduced a lethal opponent's hit dice in contact.
In the fresh seed-49 run with both changes, the player cast polymorph on
floor 15 at tick 598,078. The activation resolved. This run died of injury
on floor 15 after 6,398 actions with zero reserve at its last decision.

Keeping the previous recovery policy and changing only contact polymorph
produced a different outcome. On seed 49 the cast resolved on floor 15 at
tick 609,723, but the combat event reported the target was unaffected.
The same target later landed all three attacks in the terminal observation
at tick 617,267. The staff still had two charges. The bot had remembered
the attempted target as soon as the server admitted the action. That
memory prevented a second attempt regardless of the observed effect.

The player now reads its own ability outcomes from the combat journal. It
permits one more polymorph attempt on the same still-dangerous target after
a disclosed unaffected result, using a staff with known remaining charges.
A real griffin resisted twice. Both casts resolved, the staff spent two
charges, the griffin kept its hit dice, and the player chose another action
with charges still available. On a matched seed-49 development run the first
cast was again resisted at tick 609,823. The retry took effect at tick 609,923.
The transformed target and another creature both landed blows in the terminal
observation at tick 609,985. The player died 66 actions earlier than the
one-cast control. Spending a second charge in this encounter did not improve
survival.

In a third matched seed-49 run, the player observed a quagga in contact
when the troll resisted. Deferring the retry let it spend two moves
retreating. At tick 610,023 only the troll was still in contact, so it
retried, and the cast took effect. This run also died on floor 15, at tick
621,825 after 5,885 actions, compared with 5,773 for an immediate retry
and 5,839 for one cast only. The player now defers the second cast while
another hostile is in contact. In a live two-opponent fixture it kept
the charge when the first cast failed to change the griffin.

The budget-only comparison with contact polymorph (before the retry change)
ended after 6,189 actions on floor 15 of seed 49. The last decision had 216
nutrition reserve. At tick 652,200 the player observed an applied polymorph.
Six ticks later the same target landed both fatal melee strikes. An applied
polymorph establishes that the effect occurred. The target's subsequent
combat behavior still matters when deciding whether the player can stay in
contact.

In the seed-49 landing recording the player climbed back upstairs at tick
70,262 with 25 of 26 Health. The only visible hostile was a rattlesnake
nine cells away. Earlier attacks had taught the player that rattlesnakes
could cause lasting injury. The bot now uses that observation to initiate
retreat when the creature is within two cells. In the paired development
run it first chose exploration over retreat at tick 63,394 and reached floor
4 after 982 actions instead of 1,953. Its reserve at that point was lower,
328 against 437. The number of retreats upstairs from floor 3 fell from
44 to 10. The new run reached floor 15 and died of injury after 6,057
actions, with 342 reserve on its last decision. The earlier run starved on
floor 8. These are outcomes for one development seed.

On development seed 47, the policy at `b2fe496b` died on floor 2 after
320 actions. Preferring exploration routes that avoided recently threatened
cells reached floor 10 on the same seed. The bot then reported
`no_disclosed_route` at tick 156,970, after visiting 15 cells and
submitting 36 searches on that floor. It still had 980 nutrition reserve at
its last decision.

An ordinary player resumed a copy of that save with fresh bot map memory.
After 36 more resolved searches it observed a closed door, opened it at tick
164,558, and eventually mapped 174 cells. Failed searches had left the
entrance looking like a wall. The bot now makes a second bounded pass over
ordinary walls when it has found only the upstairs and exhausted exploration,
its first search pass and its available fallback items. The separate limit
of six completed searches at a corridor end still applies.

With the second pass enabled from a fresh seed-47 save, the bot made 36
additional Search submissions after the former stopping point. It opened
the door at tick 162,396 with 924 reserve and reached floor 11 at tick
266,440. On seed 49, the danger-aware exploration policy reached floor 8
and starved. On floors 2 and 3 it repeatedly returned to the same guarded
landing, including eight consecutive descents immediately followed by
retreats. This is a separate cost from time spent searching.

The seed-47 second-pass run reached floor 16 and stalled after 5,949
actions. The server admitted an aimed teleport-away wand activation against
an adjacent nymph. At tick 622,870 the receipt was `started`, with 28 of 60
Health and 258 reserve. On a copy of the save, a fresh player connection
observed the same intention paused with 68 preparation ticks remaining. The
server confirmed Resume, but the next decision timed out at the same tick.
The original save journal ends with autonomous intention 16498 admitted for
actor 132 at that tick, after the player's wand activation started.
Opening a fresh copy directly with the server engine selected actor 132
next. Executing that queued intention returned `StorageFailure` with the
message “Could not commit the game journal.” The player connection had
reported a readiness timeout. Which journal operation failed remains open.
The expected outcome is either a resolved or failed activation followed by a
decision. The reason time stopped remains open. Classify this run as a
readiness timeout.

The production player picked up and identified plate mail in a live encounter.
An independent player connection confirmed which armor it wore afterward.
The clean plate replaced ring mail. A cursed plate with higher disclosed
reduction stayed in the pack. During the identification exchange the ordinary
server sometimes returned `rejected` with code `stale_context` after a prompt
had advanced. Bots can now use `Result.stale` to refresh and choose again for
both this server reply and a locally expired turn. In the resisted-polymorph
fixture, immediately after a confirmed identification selection,
`wait_for_decision()` also returned the old prompt at tick 100. The following
observation disclosed the staff's six remaining charges. The receipt was
queued, and the server had already closed admission for a second action.
The SDK now checks admission before returning a prompt as a decision.
A live test uses the next decision directly to aim the identified staff.

Bundled Rogue uses authored growth. Its scheduled skill ranks apply on earning
hit dice and the player has no purchase decision. Discretionary training tests
belong to scenarios that offer it, such as Rogue Exploration.

In the seed-47 development campaign, the player carried three recognized
armor instances and obtained exact protection for none. Recognition and
instance identification are separate. An armor trial can close that gap.
The client first observed an unmeasured plate, and after equipping it a
second connection observed six physical reduction with its curse still
undisclosed. The policy uses the public base armor values and worst published
birth penalty when it lacks an identification or remove-curse scroll.

On closer examination, the spare suits on seed 47 were leather and studded
leather. Keeping the starting ring mail was reasonable. A more consequential
choice came at 9 Health, after a centaur had dealt 16 damage. The bot moved
toward the stairs while remaining in contact. An eastward or northeastward
step would have taken it out of immediate reach. A route to a stair should
account for the hits the player can survive on the way.

Seed 49 reached floor 18 carrying three unidentified devices, three unknown
rings and five scrolls without an admitted scroll use. Counting pickups alone
hid an identification bottleneck. Test safe opportunities to read scrolls,
record what the player learns from each one, and compare the resulting
device and ring use on the same seed.

In bundled Rogue the known scroll of identify ring or wand has the historical
identity `item.scroll.identify-wand`. Inferring its target class from that
suffix caused the bot to walk past the opportunity when only a ring needed
identification. The production policy now uses the published target classes.
A live regression picked up an unknown searching ring, read the scroll,
selected the ring from the offered prompt, and equipped it. The pre-fix
player spent those turns moving. A useful future client disclosure would
show the eligible classes of a known readable scroll before it is consumed.
On a fresh seed-49 run with that fix the player died in melee on floor 15
after 6,293 submissions. It carried one unidentified ring, two unidentified
devices and five scrolls with no admitted scroll use. The fixture verifies
what the player can do with a known scroll. Finding or discovering such a
scroll early enough remains a separate campaign problem.

On seed 49 an experimental policy tried previously unread scroll appearances
from a quiet down stair while healthy, outbound, and carrying an unidentified
device, ring or potion. Five such reads included two followed by identification
choices. By floor 17 the player had recognized a staff of polymorph with three
charges. It died with the staff unused. This verifies an opportunity to learn
an effect and exposes another missing decision about when to use it. The
stair-retreat control for this comparison stopped with an unknown outcome on
floor 13, so the pair cannot establish an improvement in survival.

The last twelve rows of this floor-17 run also showed five Fainted condition
events. Nutrition reserve was already −89 before the first of the final two
bow shots and reached −138 before the final melee attack. The bot spent 1,146
moves scouting for food over the run. Of 2,161 submissions labelled search,
1,337 invoked the Search ability and 824 moved toward search sites. On floor
8 alone, searching and moving between search sites accounted for 1,056
submissions. Compare food spent on overlapping visual searches with fresh
coverage on the same rooms. Each paid check can cover several illuminated
surfaces, with different advantages by distance. [Discovery rules](../architecture/perception.md#concealed-physical-features)

An isolated production rerun at `0610efef` reproduced the stair-scroll experiment
on seed 49. Across all 8,430 trace rows, the two runs agreed on decision tick,
floor, reason, action type, movement direction, nutrition reserve and terminal
status. Both ended in death on floor 17 after 8,429 submissions. This supplies a
matched baseline for search and provisioning changes on this seed.

Giving unsearched walls priority produced 650 search submissions from 446
positions on seed 49. Repeat searches fell from 883 to 204, while movement
toward search sites rose from 824 to 958. The bot left floor 16 at tick
816,320 with 1,069 reserve, compared with tick 842,678 and 419 reserve in
the control. It died on floor 18 after 10,449 actions and 49 Fainted events.
The control died on floor 17 after 13 Fainted events. Neither retrieved the
Amulet. Search order deserves a second development seed before adoption.

The floor-18 run recorded six distinct food handles on the ground, three
distinct food handles carried and three used. At least three ground handles
never appeared in the pack. Ground sightings include distant items, and
carried totals include starting inventory. Those counts cannot establish
that the bot walked past three reachable rations. Its last decision had a
reserve of −595, making the missed food worth tracing on a fresh run.

In that baseline the largest observed decreases in nutrition reserve between
successive decisions followed exploration (3,616 units), searching and travel
to search positions (2,247), and scouting unknown territory for food (1,322).
These totals sum decreases and exclude gains after meals. On floors 6, 8, 12
and 16 the bot spent a combined 197 reserve on scout moves and collected no
item between the first scout decision and leaving that floor. Other floors
did yield pickups. The old trace contains opaque item handles, so an arbitrary
pickup during a scouting trip cannot be counted as a meal found.

New action traces include `reachable_pickups` from the player's picture at
each decision. Match the opaque item handle against a later resolved pickup
to see if an earlier trip passed within reach of the same ration. The row also
gives its last observed cell, category, quantity and any disclosed identity.
A live pickup followed by eating verifies that the reachable item disappears
from the next decision. Resuming an activity can leave reachable food in place.

The seed-49 known-food-only experiment stopped on floor 4. The projectile
choice query reported an interruption. Closing the same session then reported
that the save writer had reached revision 5,209 against a requested 8,936.
The run ended with a client error and a server cleanup timeout. The paired
seed-47 control subsequently timed out before announcing an address. Neither
run gives a terminal gameplay comparison. Preserve both query and shutdown
errors when diagnosing future interrupted runs.

A fresh retry of the pinned known-food-only policy completed on development
seed 49. It starved on floor 8 after 5,168 actions.

The completed seed-47 repeat used the same frozen player and bindings for
both search orders. The control starved on floor 17 after 8,719 actions.
Searching fresh walls first ended in a melee death on floor 10 after 2,946
actions. Each run picked up every distinct food item observed within reach
(five and three respectively), with no observed departure followed by a
return trip for the same ration. These runs predate the six-search hallway
rule and the broader pickup policy.

The first difference was action 1,368 on floor 7. Both players had just
searched, had charted 502 cells and had 1,136 nutrition reserve. The control
searched the same spot a second time, opened a door on its next action and
left floor 7 with 1,010 reserve. The experimental player stepped east to
search a fresh site. Across that floor it spent 259 actions searching and
374 moving toward search sites, then left with 419 reserve. The control
spent two actions searching and made no search travel moves on that floor.

Retreats exposed another cost on floor 15 of the control. After 75 exploration
moves back into cells the player had retreated from within the previous
1,200 ticks, its next decision was to retreat toward the stairs again.
The same trace also contains 96 reentries followed by further exploration.
Compare choosing a different mapped frontier while the danger memory lasts.
Keep the original route available when every known path crosses such a cell.

The control also reversed a floor-15 stair retreat on the very next action
and retreated up it again 100 ticks later. A live refuge fixture reproduced
immediate reentry when the pursuer started two cells away. The player now
remembers why it crossed the stair even when it escaped before contact.
The existing danger expiry still allows a later return.

Repeated crossings also changed the food forecast. Floor 13's first descent
took 81,698 ticks. A revisit took 1,242. Floor 14's first descent took
10,996 ticks, and one repeat took 100. The player had been replacing the
exploration estimate with each revisit. A live stair round trip reproduced
the overwrite (300 ticks became 100). The food forecast now keeps each
floor's first outbound duration when estimating the cost of unfamiliar floors.

Of the 1,337 Search submissions, 454 were the first at their cell, 448 the
second and 435 the third. Three searches were immediately followed by opening
a door, on floors 4, 8 and 17. Each was the first search at its cell. The trace
does not reveal what an earlier attempt at another cell could have discovered.
Compare an initial sweep of unsearched boundaries against immediate retries,
counting both searches and the moves needed to reach the next site.

The subsequent clear-ray development cohort ended with a readiness timeout
on seed 49 and unknown action outcomes on seeds 47 and 42. Seed 47's server
logged that saving was behind schedule. In a separate small scroll fixture,
disconnect reported that the save writer had reached sequence 0 and needed
sequence 6. The fixture passed on retry. Treat these attempts as infrastructure
or unresolved outcomes when comparing strategies. The messages alone do not
establish why a particular action failed to return a receipt.

Seed 42 twice escaped an adjacent rattlesnake upstairs and promptly returned
to its floor. The bot now remembers the return direction for a short time
after observing arrival at the refuge. A two-floor live encounter verifies
that its next action resolves without taking it back to the guarded stair.
In the paired seed-42 runs that change advanced the deepest floor from 8 to
9 (4,322 and 4,193 submissions respectively). On the later run, the bot fled
a quagga on floor 9 and arrived back on floor 8 at 6 Health with five visible
foes. Venomous Bite ended both runs. Choosing between exits also requires
remembering what was last seen on the far side.

Two exploratory policies produced ordinary action traces but no verified
terminal result. A seed-47 retreat that preferred breaking dangerous contact
reached floor 15 (4,738 submissions). A seed-49 policy that sampled unknown
scrolls at safe stairs read three, reached floor 8, and stopped after 4,604
submissions. Both reported `unknown_outcome`. Neither counts as a death or a
win. An interrupted seed-47 control exposed a separate diagnostics problem:
the native observation refresh raised `UnknownOutcome`, then closing the
session raised a visual observation timeout. Preserve the original failure
when reporting cleanup errors. The traces do not establish a server cause.

A fresh repeat of the seed-47 contact-breaking experiment completed normally:
death by basic melee after 6,269 submissions, deepest floor 15. The
corresponding earlier production run reached floor 13. This gives a reason
to test the maneuver on other maps, particularly where stepping aside can
take the player away from an immediately usable exit.

The entries name the scenario and revision used where available. Earlier
experiments on `rogue-exploration` need fresh verification against bundled `rogue`.
Use this page to retain observations that may warrant separate work. Campaign
acceptance and reproduction commands are in the [capability and acceptance
checks](rogue-o-matic-parity.md).

## A resolved stair move can change the picture at the same tick

The occupied paired-stair process fixture on the `496de9a8` server returned
a queued receipt at tick zero. A subsequent observation, also at tick zero,
showed the matching receipt resolved, a different origin cell and the
previously observed stair endpoint one cardinal step away. The blocker remained
on the endpoint. The Python client now compares the scene and receipt without
requiring the simulation clock to advance. This case illustrates a client
assumption about time and does not establish a server defect.

## Seed 49 produced different search choices in fresh games

Two runs with the same arrow-recovery policy, baseline server and bundled seed
49 agreed through 1,228 submissions on floor, tick, action reason, movement
direction, admission and previous phase. At decision 1,229 both chose a search
approach at tick 120480. One moved south and one moved west. One exhausted
its routes on floor 4; the other reached floor 8. A policy regression
independently reproduced a cause of variation: exchanging the opaque keys of
two otherwise equivalent search sites reversed the preferred direction.
Search now breaks ties using map traversal order. The remaining variation is
explained under [Paired games that were not paired](#paired-games-that-were-not-paired).

## Save backlog and an unknown movement outcome

The second seed-49 run above, under concurrent host build load, reported an
unknown movement outcome on floor 8 at tick 338078. Closing the ordinary
session then raised a save-backlog error: 15,539 entries were saved and this
save required 16,954. The runner timed out waiting ten seconds for server
shutdown. Treat this run as an infrastructure failure. The trace does not
establish whether the movement resolved or whether the backlog caused the
unknown receipt. A focused server/common-client follow-up should reproduce
backpressure, check which close errors reach the caller after an unknown
receipt, and verify durable completion and clean shutdown.

The cohort runner now retains the observed game result if server shutdown
times out. It records `server_cleanup: "timeout"` on the seed, continues the
remaining seeds and exits with an infrastructure error.

## An admitted throw can fail on the same tick

On bundled development seed 47, server SHA-256 prefix `864f9811b114`, the
ordinary player saw a hostile body cell at offset `(-3, 0, 1)` and an offered
throw source. At tick 8674 the server admitted Throw. The next ready picture
at tick 8674 showed the same intention in the failed phase. The retained
phase gives the outcome, but supplies no reason for execution failure.
A real-client test matches the admission to the failure by intention and
replays the subsequent decision. A server follow-up should establish which
execution check failed and whether its reason can be disclosed to the player.

## Queued descent with cancellation available

Three runs of the development seed-49 stair case reached floor 11. At tick
597000 a floor descent was admitted, and the clock then stopped. The last
ordinary player picture from the diagnostic run showed 55/57 Health,
nutrition reserve −759, active hallucination, a ready actor, closed admission
and one queued intention. The cancel offer named the admitted stair intention.
The server warned that saving was behind schedule. The run ended in a
readiness timeout. The role of the save backlog remains unresolved.

Reopening a copy of the save showed the same intention suspended at the same
tick. Cancellation was confirmed, a wait advanced the clock to 598400 and
a fresh descent was admitted. The next ready picture was at tick 598500.
Investigate why the live clock stopped while a ready actor had a queued move.

A fresh diagnostic followed the original policy up to the live stall, then
used the updated recovery policy. At tick 597000 it matched its admitted
descent to the queued activity, cancelled it and waited once. The next
descent at 598400 resolved on floor 12 at 598500. This diagnostic ended at
the crossing. The bot limits recovery to one cancellation at the same
stair origin until a crossing is established.

## Teleport-away preparation stalled on floor 16

On development seed 47, the server admitted a teleport-away wand action at
tick 622,838. At tick 622,870 the player received no further decision before
the readiness deadline. The last observed activity phase was started. The
server was still running when the harness cleaned up.

A server reopened on a SQLite backup showed the same tick, 28 Health, an
adjacent nymph, a paused action with 68 preparation ticks remaining, and a
resume choice. On a second independent backup the server confirmed resume
but still failed to advance beyond tick 622,870 within three seconds.
Investigate which actor or scheduler event prevents preparation from
advancing. A charged device and an admitted action alone do not establish
that the displacement took effect.

### Replaying the stalled campaigns

On fresh SQLite backups, the seed-47 wand stall, seed-49 descent stall, and
seed-42 scroll-read stall reached the same event-history check.
An observer recorded an event while its participant receipts were still
unsealed. Recording the participant receipt then encountered a duplicate.
The server reported a journal commit failure for seeds 47 and 42 and an
inconsistent archive for seed 49.

With participant receipts sealed first, actor 132 started its original Filch
Charm intention (16498), advancing the durable sequence from 33049 to 33050.
An ordinary client resumed the player's wand, received its resolved phase at
tick 622938 and reopened at the same cell. On seed 49 the original descent
(15110) advanced the durable sequence from 30251 to 30252 and crossed from
region 94 to 102. The client resumed without cancellation, received the
resolved phase at tick 598000 and reopened at the landing. The floor-6
eastward walking report still lacks a matching engine trace.

On floor 17 of seed 42, the final queued Read matched actor 1's admission
at sequence 31349 and tick 573075. On the original engine, attempting that
work rejected an event receipt during a region transition at tick 573175.
On the candidate, an ordinary client resumed the same Read and saw it resolve
at tick 573175. Reopening preserved the resulting decision and cell. The
journal contained one execution of that admission at sequence 31352.

These three historical replays used the receipt fix on the format-37
scenario revision that produced the saves. On the integrated format-38
revision, startup rejected the seed-42 archive with the bundled scenario.
Its scenario validator also rejected a separate copy of the original
format-37 package. The historical replays establish the receipt fix on
matching inputs. Current-format coverage comes from the event-history and
actual-process regressions.

### Checkpoint size and restore time on retained campaigns

Each row measures one fresh Windows debug server restoring a SQLite backup.
Replay time comes from the server's restore trace. Ready time runs from
process launch to publication of the listening address. The operating-system
file cache was uncontrolled.

| Floor and seed | Uncompressed checkpoint bytes | Bytes in shared floor activations | Journal entries after checkpoint | Replay seconds | Ready seconds |
|---|---:|---:|---:|---:|---:|
| 11, seed 49 | 10,550,450 | 4,589,011 | 555 | 7.51 | 19.94 |
| 16, seed 47 | 19,403,317 | 9,786,821 | 281 | 9.31 | 11.83 |
| 23, seed 49 | 21,699,898 | 10,443,761 | 848 | 16.82 | 21.02 |

Shared floor activations accounted for 43–50% of these checkpoints. Across
143 retained campaign checkpoints the longest durable tail was 992 entries,
within the normal 1,024-entry capture interval. Measuring replay after
consecutive capacity deferrals still requires a save exhibiting that condition.

### Save lag at close

In a seed-43 run during a concurrent Windows build, Dislocating Strike
resolved and the opponent left the exit. Closing the client then reported
zero of six journal entries durable. A repeat with a 45-second server save
deadline reached the native client's close deadline. Six entries suffice
to reproduce the symptom under load. The observed counts do not establish
where the writer spent its time or whether the entries became durable later.

To distinguish those cases, record the requested sequence, the writer's
batch start and commit times, and the durable sequence after reopening.
Keep any earlier action error and receipt with the report. The Python
session preserves that error when closing during exception unwinding.
The [seed-43 follow-up](server-bugs.md#seed-43-close-deadline-with-six-entries-pending)
records the durable sequences recovered from both original databases.

## A visible stair can be unusable while hovering

On development seed 49 the actor sampled an unidentified potion, reached
the down stair at tick 3492, and submitted a descent. The server returned
`invalid_action` and the message `Intention is unavailable`. The recorded
picture showed the active levitation condition with 1,958 ticks remaining.
The bundled rules suspend ground pickup and stair use while hovering. The
policy now waits at its intended stair and checks ground contact before
attempting a pickup or a vertical escape. On the same seed it waited twenty
turns and the server admitted descent at tick 5492. A small paired-stair
fixture verifies arrival on the lower floor after the sampled potion expires.

The terrain flag describes the stair correctly. A player-visible explanation
of the locomotion restriction on refusal would help clients distinguish it
from an obstructed landing. This is a response-design follow-up.

## One door can have different reachability on different body cells

In a bundled seed-42 campaign on `517a7812`, the observer saw one closed
secret entrance on two cells immediately west, at heights zero and one.
Both records had the same door ID. The lower record offered a reachable
approach from the player's cell. The upper record had no approaches and
reported unreachable. The observer's own visible body record was at height
one. Checking only that record made the bot walk back and forth beside a door
it could open. The Python client now presents one door and combines its
disclosed approaches for reachability. Per-cell approach information is valid
geometry. Clarifying its scope in the server field documentation would help
other clients avoid the same interpretation error.

## A free weapon socket can still be unusable

On the bundled Rogue scenario at `517a7812`, seeds 42 and 47 both reproduced
this at tick zero. Actor 1 had the mace in weapon socket 0, ring mail in socket
2, an empty weapon socket 10, and a shortbow in inventory. The inventory view
listed the shortbow's slot kind as `weapon`. Equipping it in socket 10
returned `Intention is unavailable`; the actor remained at tick zero.

The [equipment rules](../reference/equipment.md) give the shortbow a two-grip
requirement. The socket category and an unoccupied socket alone cannot
establish that the actor has sufficient grips. Consider returning the
player-known reason for an inadmissible equipment choice, or disclosing the
feasible socket choices directly. The ordinary common-client item selector
also chooses a free socket by matching category.

## Projectile reach during selection

On the API refactor baseline `517a7812`, the server offers an exact launcher
and compatible ammunition. It describes the ability's reach as `Projectile`.
The source and ammunition rows identify items and sockets, but neither row
gives the reach of the chosen delivery. A client can tell that an arrow fits
the bow and that a creature lies along a visible ray. It still has to submit
the shot or apply a scenario-specific distance estimate to decide whether the
creature is within range.

This is a response-design finding from the
[choice schema](../../crates/protocol/src/projectile_choices.rs) and
[ability reach schema](../../crates/protocol/src/creature.rs). Consider
disclosing the player-known effective range for the selected delivery,
including how vertical distance counts. A follow-up fixture should compare
two deliveries with different ranges and verify the boundary against actual
resolution while preserving any intentionally undisclosed modifiers.

On bundled seed 47 at `5192b143`, 14 of 18 throw submissions were followed
by a failed activity at the next decision. Three were resolved and one was
paused. Near the end of the run, the actor could submit melee at the same
tick as a failed adjacent throw. The turn trace establishes the admission
and subsequent phase. It does not establish why the throws failed. A
focused follow-up should compare the offered projectile and target with
the failure reason exposed to the player at resolution.

## Current main reconciliation

Main at `5b9299c4` includes `7d5e33ef`, which pools checkpoint records and
preserves journal durability when a capture exceeds the encoder limit. It
has focused regressions for committing and replaying after a deferred
checkpoint. The earlier workaround does not need to be carried forward.
The long-run replay cost remains relevant.

The earlier occupied-stair patch does not apply directly to the current
action and floor-activation code. A live reproduction on `5b9299c4` used
two ordinary player connections and a paired stair with an occupied anchor
and open adjacent tiles. The server returned `invalid_action` with the
message `Intention is unavailable`. Both actors stayed in their original
cells and the tick stayed at zero. The port keeps the paired endpoint as the admitted movement context and
samples an open destination at execution. A recorded historical failure
still replays under the occupied-endpoint rule. On the rebuilt server at `b28c8e90` plus the port, the same ordinary-client
fixture confirmed that the player arrived one cardinal tile from the
endpoint and the blocker stayed in place.

The first current `rogue` seed-42 run died to Venomous Bite on floor 8.
An intervening intention interruption originally hid the cause in the cohort
summary. The reported event itself identified the injury. The summary now
uses the player death event and checks the preceding ability across the
player's interruption.

In that run, the bot was clear of hostiles at 13 of 22 Health after the
first rattlesnake fight. The shallow-floor policy continued exploring and
ran into more enemies before recovering. Recovery now applies the same
health and food checks at every depth. A live replay of the exact post-fight
observation confirmed that the server accepted its recovery wait.

The next two seed-42 runs reached floor 8 and died to a hobgoblin's
Rattling Blow after 827 actions with 477 nutrition reserve. In the final
sequence the bot went from 9 to 2 Health, canceled its attack, tried five
retreat moves, and returned to melee without recovering. The later policy
also learned threats from increases in disclosed restorable losses when it
could attribute them to one hostile attack. A live two-client fixture checked
this using the strength loss from Venomous Bite. The two campaign traces
ended at the same tick, so the venom regression has no demonstrated effect
on this seed's hobgoblin encounter.

Seed 45 died fighting trolls on floor 13 after 7,753 actions with 701
nutrition reserve. More than 1,800 admitted search-related actions on
floor 5 preceded arrival on floor 6. The searches spread across many cells.
The bot also spent 799 actions recovering on floor 12. The raw trace
shows that long recovery sequences came from repeated injuries, with
uninterrupted healing advancing one Health per 900 ticks. An ordinary
client on a copy of that save confirmed the disclosed 900-tick clock
and saw it advance during a wait. The campaign trace now records the
clock so future runs can separate the recovery rate from interruptions.
The bot now moves out of a recently threatened cell before waiting when
its map offers a route to a previously visited cell outside the threat
area. A live injury fixture confirmed the move and the subsequent wait.
The seed-47 rerun never selected the new recovery move and ended at
the same tick. A seed-45 comparison is running.
Seed 46 died on floor 9 after 1,829 actions. On the rebuilt server,
seed 47 died to a hobgoblin on floor 6 after 868 actions. Floor 6
contained 162 confirmed retreat actions, and its last basic melee
attacks missed. The bot now considers a clear diagonal alongside
cardinal steps that increase distance from the nearest threat. A live
wraith fixture confirmed both the diagonal choice and actual movement.
In the seed-47 rerun, ten diagonal retreats were confirmed on floor 6.
The bot then resumed exploration at 24 Health and tick 96,572. The
earlier run died at tick 87,836. The rerun used the new recovery move
twice on floor 7 and died on floor 15 after 7,225 actions. The last
centaur hit dropped the player from 22 to 10 Health. The player
retreated and encountered a healthy troll, whose three-strike attack
killed it. Nutrition reserve was 463.

The two-step escape initially used species recognition, disclosure of
a lasting injury, or the critical-Health threshold. It now uses the
same observed-damage margin as the rest of the retreat policy. A live
fixture confirmed that knowledge of a hobgoblin's damage can trigger
the first escape step above the critical-Health threshold.

When an observed hit from an adjacent enemy could kill the player
and no escape route is available, the bot can now use a known
healing potion above its usual half-Health threshold. The live
fixture confirmed consumption and increased Health.

Known healing, haste, Hold Monster, and teleportation consumables
are matched by their canonical item identities. Their actions still
require the server's current Drink or Read offer. The live cornered
healing fixture renamed the potion and confirmed it still restored
Health.

The earlier seed-45 recovery run eventually died on floor 17. A
medusa remained at cardinal or diagonal contact through eight
retreat-to-stairs decisions, and the player's Health fell from 44 to
zero during that sequence. Nutrition reserve was 1,038. The pinned
seed-48 run reached floor 18 and died to a black unicorn after 5,706
actions. The stair route now yields to a step that creates a larger
disclosed gap while the enemy is still in reach. A live fixture with
paired stairs confirmed the choice and movement. The next pinned
seed-47 run died on floor 6 after 764 actions. It used several policy
changes made after the floor-15 run, so the result cannot isolate the
change to stair routing.

The corridor-search seed-45 run died on floor 5 while waiting to
recover. The visible hostile list was empty, but the same location
received repeated `unseen_ability` events and the terminal event
identified an applied unseen attack. Health fell from 8 to 5 to 2
while the bot kept waiting there. The policy now treats an unseen miss,
an unseen event from a disclosed hostile, or an applied unseen event
with Health loss as evidence that the current cell is exposed. It
prefers a known route away from that cell before waiting and carries
the risk forward briefly across observations. An ordinary two-player
fixture verified movement away from an invisible phantom. A pinned
seed-45 run took 18 evasion steps on floor 5 and still died to
an unseen attack. The final trace alternated between evasion and
rest, including a rest at one Health. A safe-looking destination
can still be in reach of an unseen pursuer.

With at least half Health in a lit cell, the policy can now use an
identified see-invisible potion if the server offers Drink and the
effect is inactive. Its choice uses the item's canonical identity.
An ordinary fixture verified that the potion revealed a phantom.
The same fixture also verifies the movement fallback when the
player has no such potion.

Following an unseen attack, the bot continues evading for up to 400
ticks after the last evidence while it has an available route. It
avoids immediately reversing the last evasion step. The two-client
fixture confirmed a second move with no new attack in the intervening
observation. The next pinned seed-45 run had taken 89 evasion steps
on floor 5 and was alive at 23 Health at tick 206,063. It eventually
died on the same floor at tick 238,174, after 112 evasion steps. The
preceding run died on that floor at tick 188,417.

Cohort summaries now classify a preceding applied
`unseen_ability` event targeting the player as the cause of death. They preserve the redaction of the attacker and ability. A live
ordinary-player fixture and two saved seed-45 death traces agree.
The fixture also saw `stale_context` when the phantom changed the
player's command context before a Wait reached admission. The bot
already retries that response after reading a fresh observation.

Health recovery proceeds during ordinary movement. The policy now
uses that time to approach known stairs when moderately injured and
the route's intermediate cells have been visited and are clear of
known hazards. It keeps the existing rest goal at the landing. A live
fixture showed elapsed recovery increasing while the bot walked and
confirmed its choice to wait on the stair. A pinned seed-48 run is
testing this change in bundled Rogue. The run died on floor 19
after 7,115 actions while cornered by two vampires. The terminal
observation attributed the injury to Drain Vitality. The run did
not select the recovery-while-moving action.

Against a dangerous enemy at range, the policy now considers a
projectile before falling back to retreat. It requires a clear
disclosed line, at least three grid steps to the target, and a
launcher or throwable source the server offers. Critical Health
or a learned lethal margin still favors escape. The live fixture
confirmed the launcher and ammunition query and the arrow leaving
the player's inventory. The seed-50 run reached floor 11 without
selecting a projectile. The bundled starting mace, shortbow, and
arrow stack already meet the generic weapon-stock limit. The policy
now accepts one dart stack beyond that limit when the actor knows
Throw. The live fixture verified pickup and a server-offered
carried throw source while the mace remained equipped. A pinned
seed-50 replay is testing the inventory change.

The historical Rog-O-Matic's secret-door search evaluates how many
eligible boundaries a search can cover from one cell. The Python policy
now uses boundary coverage to choose among sites of the same priority
and route cost. A live fixture confirmed travel to the site with two
eligible walls, followed by an admitted Search. The bundled seed-45
run used 1,965 admitted Searches and 731 search-route moves on floor 5
before descending. The earlier run used 275 admitted Searches and
80 search-route moves there. This run also included diagonal retreat,
so it does not isolate the search ranking change. The latest policy now gives a disclosed corridor end a second
check before sweeping ordinary room walls. A live fixture confirmed
the route and a completed Search. A fresh pinned seed-45 run is
measuring the campaign effect.

The Python example and independent victory check now recognize the
configured retrieval item by its disclosed canonical identity. A
custom fixture presented two identically named seals with distinct
identities. The bot acquired the configured seal using an ordinary
player session. The bundled scenario keeps the Amulet identity.

The example previously looked only for the `ration` supply tag in
carried food. An ordinary nutrition fixture disclosed an Eat offer for
an untagged meal and withheld the offer from another item in the food
class. The bot now eats the offered meal and applies the same
affordance when deciding whether it can afford to wait and recover.
The live fixture increased nutrition reserve from 2 to 8.
The policy also now records and collects ground items disclosed
as food even when they lack the Rogue ration tag. The ground
view does not disclose an Eat offer. The policy waits for the
server to offer Eat after pickup. A non-Rogue nutrition fixture
verified both actions.

Earlier cohorts launched each seed from the working tree. If the
policy changed between seeds, the cohort's initial hash could describe
only the earlier runs. New cohorts archive the Python policy and its
local imports under the output directory, run that copy for every
seed, and record the hash of each archived file.

The first seed-50 ranged-opening campaign ended with
`readiness_timeout` on floor 11 at tick 265,800. The server admitted
a down-stair intention, then admitted its cancellation and a new
down-stair intention. The replacement stayed queued with the actor
ready and no active preparation. SQLite contained both admissions
and the cancellation, with the replacement admission as the final
durable entry and no execution entry. The server also logged
save-behind warnings. The evidence establishes a durable queued
action that was not executed during the observation window. The
reason it stayed queued is open.

A second seed-50 run with the dart pickup policy timed out at the
same depth and tick. A copy of the first save reopened with the
same intention suspended and an ordinary Resume offer. The server
confirmed Resume and returned the intention to queued. Repeated
ordinary observations stayed at tick 265,800 for 34 seconds with
the actor ready and no preparation running. The cohort command now
returns a failing exit status for this timeout and keeps the trace
and summary.

A fresh ordinary headless connection also acknowledged Resume and
received `waiting on you` afterward with admission false and no
Resume offer. The accompanying state still showed the stair
intention queued. There was no server error in the next 12 seconds
of headless output. This rules out an execution error lost by the
Python binding during that capture. Scheduler selection and the
reason for the contradictory waiting state remain open.

A second ordinary-client experiment on a fresh copy canceled the
suspended stair, submitted Wait, and submitted Down once admission
returned. Wait advanced the clock to 265,854. The new Down
intention cleared and the player's cell changed at tick 266,000.
The bot now uses a one-turn stair backoff after canceling its own
stalled stair intention. In a separate run on a fresh copy, the bot
submitted Down and reproduced the stall at tick 265,800, canceled it
after the timeout, and waited. Wait advanced the clock to 265,900.
The retried Down moved the player to floor 12 at tick 266,000.
A fresh bundled seed-50 campaign then reproduced the timeout at the
same tick and passed into floor 12 using the same automatic sequence.
A pinned seed-49 run reproduced the same queue symptoms on an
ordinary eastward move on floor 6 during the return with the Amulet.
At tick 1,168,384 the bot canceled the move and resubmitted it.
The replacement was still queued with the actor ready, admission
closed, and no preparation running when the second timeout expired.
A manual replay on a copy of that save reproduced the eastward
stall. After cancellation, Wait advanced the clock from 1,168,384
to 1,168,800. A fresh eastward move changed the player cell at
1,170,000. Another pinned seed-49 run timed out in the same way on
the ascent from floor 7 at tick 1,156,344.

The bot now applies the same recovery to walking and stair movement.
After a confirmed cancellation, it waits once if it would retry
that same move at the stalled tick and no hostile is disclosed.
A new decision or a changed tick can proceed immediately. A bot
runner replay on a separate copy of the floor-6 save reproduced
Cancel, Wait, and East and reached the same cell at tick 1,170,000.
The player was hungry enough to be empty. A separate replay captured
no active conditions before the East admission or while it remained
queued, with the actor ready and no preparation running. Wait
advanced the clock and disclosed a Fainted event, with no condition
still active at the resulting ready boundary. This rules out an
already active, disclosed Fainted condition as the explanation for
that queued stall. A later [engine replay](server-bugs.md#seed-49-queues-an-ordinary-move-on-the-amulet-return)
traced the walking failure to a duplicate event receipt during publication.

On base `b28c8e90`, the pinned seed-49 policy retrieved the Amulet on
floor 26 and returned to floor 2 in bundled `rogue`. It died of
starvation at tick 1,247,200 after 11,183 actions, with reserve at
the server's -852 threshold. Floor 4 was the largest bottleneck on
the return. The bot entered with 263 reserve and left with -495
after 459 attempts, including 216 exploration and 136 search
decisions. The archived policy's SHA-256 begins `d3c8ad9a07ef`.
A new pinned seed-49 run uses the current working policy.

The return-to-stairs planner now retains previously disclosed diagonal
steps for use later in a route. The first step still requires the
current view and its corner checks. A policy regression covers a
route that needs an earlier diagonal, and the latest full-depth
fixture still verified retrieval and surface escape. The original
floor-4 trace shows a gap in the route recorded on descent. On floor 4,
the player changed cells immediately after reading an unidentified
scroll, at ticks 80,036 to 80,136, with no intervening move or hostile.
The independently pinned diagonal policy has the same type of jump at
the same point on descent. A teleportation scroll fits the observation.
The trace does not include the consumed item's disclosed identity.
The bot now walks reachable unexplored routes before trying unknown
scrolls in safety, and can still test a scroll when exploration stalls
or in an emergency. A live regression with the concealed production
teleportation scroll verified the priority. A fresh seed-49 campaign
uses the revised policy. On floor 4 it walked more of the map but
still changed cells after reading an unknown scroll when useful
frontier travel ran out. The movement trace still has no continuous
walked route between its floor-4 entry and exit. The priority
change alone did not preserve a return route on this layout.

The next policy prioritizes both travel and the existing bounded
search sweeps over safely experimenting with unidentified scrolls.
A live corridor fixture with a concealed teleportation scroll
verified that the bot walks to a known search site and searches
there. A fresh seed-49 run tests whether the extra search time is
worth a continuous return route on the bundled layout. Before finding
the down stair, that campaign performed 517 Search invocations on
floor 4 and was down to 315 reserve. The policy now tries an available
unknown scroll ahead of low-priority repeat searches when hungry and
without carried food. It still checks mapped entrances, plausible
connections, corridor ends, and previously unchecked sites first.
A live corridor test verifies both priorities in one run.

The search-first campaign eventually left floor 4 with its entrance
and exit connected by ordinary moves. It read no scroll there.
It logged 1,846 floor-4 actions, including 517 Search invocations,
across two visits. Reserve was 710 on first arrival and 1,373 on
departure after finding food. The earlier policy logged 697 floor-4
actions and left with 1,304 reserve, with its walked route disconnected.
The search-first run later starved on floor 8. The food-aware variant
logged the same floor-4 search count and died in melee on floor 8
with negative reserve. Neither run reached the ascent.

The current policy checks mapped entrances, plausible connections,
corridor ends, and an unchecked boundary at the current site before
testing an unknown scroll. It then tries the scroll before starting
a broad sweep of weak leads. Once the scroll options are exhausted,
the broad search remains available. A paired seed-49 comparison is
underway. The live corridor test verifies that a promising site still
wins and a low-priority repeat search yields to the scroll.
The floor-4 descent used 682 actions, including three Search
invocations, and left 1,326 reserve. The third unidentified scroll
changed the player's cell. The walked route still does not connect
entry and exit, so the earlier route gap remains possible.

The bot now estimates return travel from each completed descent's
known upstairs route and its observed stair traversal time. The
estimate uses the same route planner as ascent and includes the move
count from remembered diagonal links. A regression covers a route
that needs a previously disclosed diagonal beyond the first move.
When carrying the Amulet with at least half Health and no edible food,
optional rest must leave enough reserve for that estimated travel
if the bot knows a stair route it can take. The estimate omits
unknown routes and uses stair timing as a proxy for walking.
The live full-depth fixture confirmed the recorded estimate and
independent victory verification. Bundled seed 49 is running with
the new policy.

The recovery policy can equip a known slow-digestion ring first
when the actor needs food and has an empty ring slot. The live
fixture confirmed both the equipment decision and lower nutrition
consumption over equal periods of resting.

While carrying the Amulet, the policy no longer spends moves closing
with enemies outside melee range when the upstairs route is unknown.
It can defend against close enemies and use ranged options. A live
fixture confirmed that it explored an available route away from the
enemy instead of walking toward it.

## Open follow-ups

| Finding | Evidence | Possible follow-up |
| --- | --- | --- |
| Oversized automatic checkpoints leave a growing replay tail | Two floor-23 saves produced checkpoints of 79,751,935 and 72,131,357 bytes against the 64 MiB limit. Journal commits now survive a skipped snapshot. | Profile which checkpoint sections grow during long campaigns and measure reopen time when several snapshots are skipped. |
| Movement refusals can be hard to interpret | A stationary-locomotion fixture returned `actor_busy` for a move and accepted a wait. In separate cases the player view already disclosed a live bear-trap condition or downward motion while nearby movement still looked possible. | Review how readiness and rejection codes communicate the specific reason a proposed move cannot execute. Keep trap, fall, and stationary cases distinct. |
| Long search sweeps can exhaust rations | Seed 45 survived the earlier lightning encounter and starved on floor 16. Reopening the terminal save confirmed reserve and the starvation threshold were both -852. The final stretch contained repeated Search actions. A fresh run with food planning passed floor 16 and died in combat on floor 18 while nourished. The policy now prioritizes visible known food before taking safe stairs even when already stocked and routes back to last-seen food on the current floor when hungry. | Compare search order and food planning on the same layout. Measure paid searches, travel steps, and reserve at floor transitions. |
| A stair retreat can immediately re-enter the same fight | In the food-planning seed-45 run the bot escaped a black unicorn by going upstairs at 22 HP, then went right back down and died. Both decisions are in the ordinary turn trace. | The policy now preserves recovery if the visible pursuer is on the far side of the projected stair gap while the bot is upstairs. Verify the change across a fresh campaign. |
| A retreat can end in a worse encounter | A seed-42 two-step retreat broke contact with a black unicorn before the route led into a troll. A later seed-42 run retreated west repeatedly before dying to two griffins on floor 23. The replay before the griffin fight showed 29 HP, an equipped two-handed sword, a depleted staff of slow monster, and unidentified instance stats on carried banded mail. | Reconstruct retreat choices from ordinary observations. The policy now compares up to six disclosed retreat steps and checks whether an exit reconnects to another safe exit. Compare this with the older route ranking on fixed seeds, and examine control devices and equipment preparation before deep floors. |

## Verified fixes in the earlier checkout

| Finding | Resolution and verification |
| --- | --- |
| An occupied paired stair landing could reject the traversal | The server randomly selects among the nearest unoccupied landing cells. Simulation tests cover selection and replay of historical outcomes. The paired-stair process test verifies the alternate placement survives reopening the save. |
| An oversized automatic checkpoint failed the journal batch | The save worker keeps the previous checkpoint and commits the journal. The regression verifies reopening, and a copy of an affected save reproduced the failure on the old server and advanced its durable sequence on the fixed server. [Storage regression](../../crates/server/src/storage.rs) |
| The policy could retry blocked movement instead of recovering | The bot checks disclosed bear traps and falls, and replans after movement refusals. Live fixtures cover waiting out a bear trap, settling after a fall, and taking a fresh action after `actor_busy`. |
| An elemental ray could reflect back into the bot | Seed 45 died at full health on floor 6 after its own lightning shot. The policy now checks the disclosed clearance before firing a bouncing ray or testing an unknown device. A fresh run passed the same encounter. [Policy tests](../../scripts/test_rogue_o_matic.py) |
| The weapon stock limit could make the bot pass up a stronger known sword | A live player with three maces walked past a long sword before the change. The policy now allows the pickup and evaluates actual equipment stats separately. |
| A cohort could credit the wrong death cause or trust a self-reported win | Death reports carry final nutrition details. The runner distinguishes starvation from self-targeted Search and verifies a reported win and carried Amulet over a fresh player connection. [Cohort tests](../../scripts/test_rogue_o_matic_cohort.py) |
| Python could see chart summaries but could not fetch chart rows | The binding now assembles validated chart pages through client-common. The live Mapping fixture retrieved 1,024 rows and verified the read-only query preserved the game tick. [Bot API](../reference/bot-client.md) |

A later seed-49 policy reached floor 24 and retreated to floor 23
with 11 of 66 HP. When a jabberwock appeared above, the bot immediately
took the same stairs down and then retreated back up. The same pattern
repeated with a griffin and black unicorn. The descent shortcut under
threat bypassed the existing recovery threshold. The policy now checks
that threshold before choosing a descent during recovery. A paired-stair
process regression sends the recovering bot upstairs, where a new
hostile is present, and verifies that its next move stays on the upper
floor. Without the safeguard, the same fixture chooses Down. On a
quiet landing, the food budget can still favor descending over resting.
A separate live fixture confirms this choice with a low reserve and
no carried food.
An earlier sequence of stair reversals occurred at full health and
remains a separate routing problem.

In the seed-42 acceptance run the recovering bot pursued a rattlesnake
on floor 8 at 17 of 38 HP and took a hit that reduced it to 10 HP.
It retreated toward the stairs and was later killed in combat with the
rattlesnake and quagga. Recovery now favors breaking contact before
pursuing, using the same escape choices even without a learned damage
estimate for the visible hostile. A separate live fixture checks the
decision after a stair retreat.

The next seed-42 acceptance run passed the floor-8 rattlesnake
encounter and died in melee on floor 9 at tick 430,743. It had
2 of 38 HP while retreating from two quaggas and an orc before
its last melee attempts. The run remained nourished.

A seed-49 campaign that read unknown scrolls before general searches
died in melee on floor 18. While pinned by a black unicorn and a
medusa, it canceled a damaged attack and immediately chose the same
attack. It repeated this cycle as Health fell from 50 to 13.
The bot now allows the identical immediate retry to resume if
interrupted again. A different attack remains eligible for
replanning. A runner regression reproduced the cancellation loop.

The fresh seed-42 run with attack retry handling also died in melee
on floor 9. It ended at tick 460,409 after retreating from a quagga
and a centaur. Held-out seed 45 starved on floor 14, and seed 46
died in melee on floor 2. None retrieved the Amulet.

Identification scrolls now match disclosed item identities when
choosing a readable scroll. A live fixture renamed the known
potion-identification scroll while keeping its identity and effect.
The old policy drank the unidentified potion. The revised policy
read the scroll and selected the potion from the server's prompt.

The bot also uses disclosed item identities to rank known rings,
avoid equivalent duplicates, and choose armor and weapon upgrade
scrolls. A live fixture with a renamed searching ring verified that
the bot equipped the ring in an ordinary empty slot. The ring's
display name has no effect on the ranking.

Bundled seed 47 exposed an admission/execution mismatch for
`rogue.throw` on floor 1 at tick 2,920. The ordinary bot repeatedly
received confirmed queued receipts for the same westward weapon
throw while the game clock stayed fixed. Read-only inspection of
the campaign journal found alternating `intention_admitted` and
`intention_failed` entries for the attempts. This differs from the
stair and walking stalls, where the queued move never retired.
The protocol supports a Failed intention phase. Client-common
removes terminal phases from its active list, and the Python
snapshot currently exposes that active list. The bot therefore
sees the receipt and the ensuing ready state without the terminal
phase needed to distinguish a failed throw from a resolved one.
The runner now defers projectile selection for the rest of the
current tick if a queued throw or launch returns directly to a
settled, same-tick observation. This uses only the bot's ordinary
observations. It allows projectiles again once time advances. The
bundled seed-47 process regression used to stay at tick 2,920 for
the entire 60-action budget. The revised bot attempted the throw
once at that tick and advanced past it. Why the offered throw
fails at execution is still open.

The bot client now retains a bounded window of validated terminal
intention updates in a separate Python observation field. The
seed-47 regression matches the failed throw to its admission receipt.
The runner can defer projectiles based on the reported Failed phase,
while still using the same-tick check when the phase is unavailable.

The bot worktree was brought forward from `b28c8e90` to
`e10b9a23`, using the bundled Rogue rules at that commit.
Its scenario manifest is unchanged. Cohort summaries now record
the hashes of the server binary, rules source, and validation
certificate so this change is visible in future comparisons.

On the earlier baseline, seed 48 stopped at `no_disclosed_route`
on floor 9 at tick 394,859, with 1,442 reserve at its last action.
It attempted Search 1,210 times across 193 cells on that floor.
Almost all of its last 300 decisions were Search or moves to search
sites.
This records that the policy ran out of routes. Whether a reachable
route was undisclosed, ruled out by the policy, or missed during
search remains open.

The food budget also applies while the stairs are unknown. If a
quiet actor has at least half Health and can't afford to rest,
the bot now uses a disclosed route to an unvisited cell, avoiding
known danger and traps. A live nutrition fixture verified that
moving advanced the recovery clock when there was no stair offer.

A live paired-stair fixture showed the retreat planner missing an
alternate route when the first move of its unconstrained shortest
path approached a griffin. The policy now searches for the shortest
stair route among safe first steps. The fixture verified that the
bot moved north toward the stair, away from the griffin, instead
of taking an unrelated retreat step.

The stair planner also considers a disclosed diagonal first step
when it increases separation from the visible threat. A paired
live fixture previously chose the first of two cardinal steps.
The bot now reaches the stair cell with one diagonal step, while
the cardinal-only escape case still takes its safe north route.

On `e10b9a23`, the safer cardinal retreat policy took acceptance
seed 42 to floor 21 before it died in melee at tick 668,473.
Several earlier melee intentions failed while enemies repositioned;
the bot selected a different action at each observed failure.

The live venom fixture exposed a gap between the ordered outcome
stream and the refreshed picture. The picture showed increased
restorable Strength loss but had an empty combat event list. The
native bot binding now exposes a bounded, cursor-ordered history
of recent semantic combat events. The policy consumes each batch
once and can learn which foe caused the injury from the retained
venomous bite. Effects that represent visual geometry are omitted
from the retained history.

The next seed-42 run died on floor 8 after using three unidentified
scrolls while cornered. It began the sequence at 21 Health and
finished it at 7. The policy now tries one blind consumable before
returning to the normal combat choices while a hostile remains
disclosed. Known healing and escape items keep their earlier
priority. A live fixture with two unidentified scrolls verified that
the second decision was a melee attack.

On `e10b9a23`, seed 49 retrieved the Amulet on floor 26 and
died in melee on floor 25 on the way out. It took the Amulet
at reserve -300 and ascended from the retrieval floor at -372.
This is a verified retrieval but not a victory.

The bot now forages for last-seen food before taking a stair
when the estimated ascent exceeds its reserve and it has no
edible supplies. A live paired-stair fixture verified that a
nourished bot left the stair to follow its remembered food route
when the estimated travel changed from affordable to unaffordable.

The same return budget is now used before the bot enters the
retrieval floor. If the forecast exceeds the actor's reserve,
there is no edible food, and a safe route to remembered food
exists, the bot can provision for escape before picking up the
objective. A paired live fixture verified both the ready descent
with sufficient reserve and the detour after the forecast rises.

The bundled weapon pickup and spear training decisions now use
disclosed item identities. The live pickup fixture renamed the
spear and verified that the bot added it to the full starter
loadout. The server still requires spear expertise before it
offers the spear as a throwable source.

The bot can now use a known teleportation scroll as a last resort
when carrying the Amulet, with a remembered up stair and no
available walking or search option. A live fixture verified the
decision and the resulting relocation. Whether this can reconnect
a particular bundled floor remains unverified.

A repeat of bundled seed 49 with ascent-only provisioning entered
floor 26 with 21 reserve, acquired the Amulet, and returned to
floor 25 with -373 reserve. It died at the same tick (1,107,692)
as the earlier melee death. This run reproduces the low-reserve
entry to the retrieval floor that the pre-retrieval policy targets.

The pinned pre-retrieval provisioning run also finished after
9,912 actions, with the same stair reserves and terminal tick.
On floor 25 it made no remembered-food detour despite entering
floor 26 with 21 reserve. The policy requires a route to known food
on the current floor, so this result leaves open whether starting
the food search on earlier floors would change the outcome.

The bot now compares its food reserve against the mapped portion
of the return trip on every floor. A live fixture three floors
before retrieval verified that the bot followed a remembered food
route when the estimate exceeded its reserve and took the stairs
when it had enough. The estimate only covers mapped return legs.
In the previous bundled seed-49 trace, the first floor where the
observed reserve fell below that floor's known return cost was
floor 9 (298 reserve against 322 needed). Floor 23 ended with
745 reserve against 857 needed, and floor 24 ended with 515
against 923. A shortfall can change the route when the bot has
no edible supplies and can reach remembered food.
The bundled seed-49 run with this change finished without a
remembered-food detour. Compared with the previous attempt, all
9,912 action rows had the same floors, ticks, reasons, reserves,
action types, directions, and ability IDs. It again acquired the
Amulet and died on floor 25 at tick 1,107,692.

The pre-retrieval seed-49 trace spent 122 reserve on recovery
waits on floor 25 before descending with 22 reserve. The bot now
includes its mapped return legs when deciding whether it can
afford to wait for recovery during descent while at least half
healthy. A live test verified that the bot took a safe stair
when the return estimate changed an affordable rest into a
shortfall. In bundled seed 49, the first change was on floor 23
at tick 851,230, at 33/66 Health and 872 reserve. The bot explored
east while recovering. The earlier policy waited there. The
recovery-budget variant subsequently encountered a dragon and a
wraith and died at tick 858,286, before retrieving the Amulet.
This distinguishes interrupting a rest to take a known stair
from interrupting it to explore undisclosed terrain.

During descent, if a rest fits the current reserve but would
cut into the mapped return budget, the bot may take a stair it
already stands on or recover along the previously visited route
to a stair. With no such route, it rests before exploring.
The live no-stair regression verified the rest resolved without
moving the player. The companion fixture still takes a stair
when the return budget makes a stationary rest too expensive.

The revised bundled seed-49 run rested at tick 851,230, where
the previous recovery-budget run left to explore. It survived
floor 23. Its first changed decision relative to the original
provisioning run was at tick 970,235, when it took the down stair
at 33/66 Health and 885 reserve. The original run rested there
and later left floor 23 with 745 reserve.

That run retrieved the Amulet, then died on floor 25 at tick
1,141,088. It entered floor 26 at -92 reserve and left it at
-545. The ordered events recorded two Fainted disclosures
during the final retreat. The first accompanied a 1,200-tick
gap between decisions and a drop from 76 to 41 Health. The
second preceded the medusa's fatal melee sequence. The server
reported injury at -823 reserve, above the -852 starvation
threshold. This confirms fainting during this run's melee
retreat. The cause of the player action gap in the earlier
griffin run remains unverified.

The finished seed-49 save shows two rations placed on floor 24.
The bot took and ate one while at -71 reserve. The journal has
no take or eat action for the other ration. Floors 25 and 26
placed neither rations nor fruit. A policy that only detours to
food it has already seen can therefore pass up available food
before entering a drought. The save was inspected after the run.
The bot received only ordinary player disclosures.
The same save shows an uncollected ration on floor 22.
The bot descended from that floor with 571 reserve against
about 800 for the mapped portion of the return route.
The baseline journal also shows that it carried a ration from
floor 20 through the floor-22 descent and ate it after retreating
to floor 21. The scout policy checks for the absence of carried
food, so this floor is a test of the forward food budget as
well as whether a frontier reaches the extra ration.

A healthy bot at a down stair can now scout an ordinary mapped
frontier when it lacks edible supplies and the known cost of
return exceeds its current food reserve. The scout gets a
one-time window on that floor of one quarter of the positive
reserve measured in ticks. A live fixture verified that this
detour brought a previously unseen ration into view and collected
it. A fresh bundled seed-49 run is testing the change.

The bounded-scout seed-49 run made 43 scout moves on floor 23
and 22 on floor 25. It entered floor 26 with 153 reserve,
retrieved the Amulet, and reached floor 24 on the return.
It fainted at empty reserve and died to a medusa at tick
1,087,472, with -351 reserve.

The next policy uses recent observed descent and return times
to estimate the cost of the remaining trip. It credits carried
servings using the reserve gain observed after eating the same
item identity. A carried ration can now be insufficient to
cancel a scout. The live fixture verified collection of a second
ration when the round-trip estimate exceeded the combined supply.

On bundled seed 49, the round-trip estimate first changed a
decision on floor 4. The scout found no food and the bot
descended at 1,184 reserve, down from 1,326 at the first scout
decision. On floor 5 the scout found a ration, confirmed by
the activation journal and the corresponding take action.
The floor-7 scout also found a ration. The bot ate twice on
floor 8, where it made more than 1,000 admitted Search actions.
The full run was still active at that point.

On floor 8, the earlier seed-49 policy opened a concealed door
immediately after searching from its adjacent cell, then took
the down stair. The round-trip variant searched from the same
cell at tick 419,906 and saw no opening. Its journal shows it
searched from other sites repeatedly without returning to the
successful adjacent cell through tick 668,597. This points to
search order after an unsuccessful attempt. The earlier route
does not establish that the door is the only way to the stairs.

The round-trip run eventually opened that door at tick 721,575
after 1,975 floor-8 Search actions had been admitted and resolved.
It reached floor 11, fainted at empty reserve, and died to Venomous
Bite. The policy now permits one retry at a disclosed local wall
after one Search when the nearest untried site takes more than
one move. A live fixture verified two real Search admissions at
the current site before traveling to the farther untried wall.
In the fresh bundled comparison, the first changed action came
on floor 8 at tick 402,992. The bot searched its current wall
instead of moving west to continue the sweep. Both runs had
54 Health and 1,183 food reserve at that decision.
The retry variant opened the concealed door at tick 475,968,
over 245,000 ticks earlier than the round-trip baseline. It
descended with 397 reserve after 205 confirmed Search actions
on floor 8. The baseline descended with 290 reserve after
1,975 resolved searches. Both runs were live campaigns with
different action sequences after the first retry.
The variant entered floor 11 with 904 reserve and survived
past the previous run's death there. It left floor 11 with
412 reserve and ate again on floor 12. The earlier
run entered floor 11 at -136 reserve.
The retry variant ultimately entered floor 16 at 54 reserve.
It fainted as its reserve became empty and died to a troll
at -5 reserve, before reaching the Amulet. The finished save
shows no generated food on floors 14 and 15 and one ration on
floor 16. The journal shows no pickup for that ration.

The same policy on bundled seed 42 repeated the earlier death
on floor 8 at tick 158,330 after 1,592 actions. It made no food
scouts. The ordered terminal trace identifies the final attack
as a quagga's melee strike.

The seed-49 save journal confirms that the last eastward move
before the sudden Health drop on floor 25 resolved at tick
1,105,642. The griffin then started seven melee attacks targeting
the player before the next player action at tick 1,106,700, when
the trace shows Health had fallen from 67 to 20. The bot had an
empty food reserve throughout that interval. Bundled rules allow
an empty actor to faint for 400 to 1,100 ticks. The journal shows
the repeated attacks and gap in player actions. The cause of the
gap remains unverified.

The next bundled seed-49 run recorded ordered condition events
between decisions, including Bear-trapped on floor 4 and Asleep
on floor 6. These disclosures are now available alongside the
action ticks when investigating later gaps in player readiness.

On the same pinned policy, held-out bundled seed 45 died on
floor 8 after 4,373 actions. The bot was nourished with 450
reserve, but was retreating from a rattlesnake and a hobgoblin
at 3 Health. The ordered terminal events attribute the death
to the hobgoblin's Rattling Blow at tick 455,655.

While carrying the Amulet, the bot ranks possible wall connections
by whether the disclosed far side joins the remembered upstairs
component. This gives a specific reason to search a wall before
repeat searches elsewhere. The live fixture verified that the bot
walked to the favored boundary and completed Search. The fixture
does not establish that a secret door exists in a particular wall
or in seed 49's disconnected return route.

### An admitted scroll read remains queued on floor 17

With bot revision `4f40aca5`, development seed 42 stopped after 5,465
actions. The player had 62/62 Health and 807 food reserve. Search resolved,
then Read on the unidentified scroll titled MIR VEL was admitted at tick
573075. On a copy of the save, cancelling preserved the item and a Wait
advanced time to 573175. A fresh Read on the same item remained queued at
that tick for the eight-second observation window. Investigate the server
scheduler and the read resolution path. The cause remains open.

The bot now cancels its own queued experimental read when readiness times
out and the player is offered cancellation. It remembers the affected
item on that floor. On a copy with fresh bot map memory it kept the scroll
and took four exploration steps to tick 573743. Session close reported a
save lag of 14 journal entries. Verify the steps in the live observation
stream when reproducing. Retire the workaround once the server reliably
resolves the read or reports a recoverable failure.

## A diagonal search can leave a concealed descent undiscovered

Bundled seeds 57 and 58 stopped on floors 12 and 14 at bot revision
`752e9865`. A cardinal floor traversal with the remaining doors closed reached
278 and 174 walkable squares, respectively, matching the two visit counts.
A postmortem compared the saved floor geometry with the public movement trace. On both floors a path to the down stair passed
through a closed concealed door. The player visited the square directly in
front of that door and never searched from it. Seed 57 searched 12 times from
the two diagonals, and seed 58 searched six times from those diagonals.

The policy credits multiple visible walls when a Search resolves. That
coverage can exhaust the wall budget without testing the directly adjacent
square. When a quiet outbound floor has a known upstairs and the ordinary
and extended sweeps find no descent, the bot now visits reachable boundary
squares with fewer than three direct attempts. It uses the observed map and
the existing search receipts. The postmortem's door locations are diagnostic
evidence only.

On seed 57, the third direct Search at tick 464,636 was followed by opening
the door. The bot descended with 117 nutrition reserve and died from injury
on floor 13. On seed 58 a centaur was still visible at distance two at the
original stopping point, so the quiet-floor fallback did not apply.

In matched campaigns on seeds 57 and 58, two changes tested the cost of
revisiting search sites. On seed 57, using the extended search allowance
before leaving an eligible square cut floor-12 search travel and waiting
from 66,736 to 30,018 ticks. The player exhausted its routes on that floor.
The reference found the descent after 601 searches and died on floor 13.
A second trial favored walls adjoining unknown or unvisited terrain during
the extended sweep. It spent 68,704 ticks on search travel and waiting,
made 626 searches on floor 12, and died on floor 15. All three policies
stopped on floor 14 of seed 58 after 223 searches there.

## Rest-site interruptions in full Rogue campaigns

Seeds 52, 53, 54, 56, 57, 58, and 59 spent 468,800 game ticks on stationary
health recovery in the `752e9865` cohort. The elapsed recovery clock advanced
as expected during every measured wait. Of 217 sequences of consecutive
recovery waits, 128 ended with retreat, movement toward retreat stairs, or
breaking contact as the next decision. On seed 56 that happened 57 times at
28 distinct floor cells. Two cells accounted for six interruptions each.

Two experimental policies based on `f55601aa` limited additional actions
to moderately injured or resting players. The search variant used an
affordable stationary wait to search an adjacent wall when the sought stairs
were unknown. It required a quiet square and capped direct searches there at
three. The movement variant required at least half health and allowed a step
toward exploration only onto a visited square clear of known traps and recent
danger. Each trial ran from a fresh campaign to death.

| Seed | Reference depth | Search during recovery | Walk during recovery |
| --- | ---: | ---: | ---: |
| 52 | 3 | 3 | 2 |
| 53 | 12 | 10 | — |
| 54 | 1 | 1 | 1 |
| 56 | 2 | 1 | 2 |
| 57 | 13 | 11 | — |

The seed-57 reference includes the direct wall-face fallback. The other
reference depths come from the earlier full cohort. The recovery clock
advanced through all 137 experimental searches and 451 experimental moves.
Neither trial improved depth in these runs. Future shelter comparisons should
measure progress before a pursuer interrupts rest, repeated retreats from the
same square, survival, and depth reached. A lower count of stationary waits
alone can also result from an earlier death.

### Tracking interruptions by resting square

A seed-56 rerun recorded current and maximum Health at each decision and
reproduced the reference death on floor 2 after 3,191 actions. Of the 57
recovery episodes followed immediately by a retreat, 45 ended with zero net
Health gain. In 37 episodes a hostile seen at the interruption had also been
visible at the most recent hostile sighting on that floor before rest began.
The median interval between those sightings was 600 ticks. The median
interrupted rest lasted 400 ticks, while the median time remaining to the next
recovery point at the beginning of those rests was 1,048 ticks.

Excluding a square from shelter choices after one interrupted rest removed
repeat interruptions on seeds 56 and 58. Seed 56 died on floor 1 after 677
actions. Seed 58 still exhausted its routes on floor 14. Seeds 52 and 54
died on their original floors. A second rule waited for two interruptions
and forgot them once the player reached its recovery target. Seed 56 still
died on floor 1, after 929 actions, and seed 58 reproduced the original
navigation stop. Both rules remained local experiments. The timing and
opponent evidence makes loss and reacquisition of sight a better subject for
a pursuit trial than the resting square alone.

### Pursuit and search routes in matched campaigns

On seed 56, 34 of the 57 interrupted rests began before the player knew
the first descent. Another 14 began after it knew that descent. The other
nine began on floor 2 with a known upstairs. A trial continued an upstairs
retreat after the pursuer left sight, while the player still needed health
and could take a familiar, trap-free step outside recent danger. Seed 52
made ten upward crossings and died on floor 3 after 2,585 actions. The
reference died on floor 3 after 1,344 actions. Seed 56 died on floor 2
after 3,195 actions, compared with 3,191 in the reference. An earlier
version cleared its retreat marker on loss of sight and never exercised
the proposed behavior.

Seed 58 stopped on floor 14 with full health, a centaur two squares away,
and 58 reachable boundary squares with fewer than three direct searches.
A trial routed to that entire set while excluding first steps that closed
the distance to the centaur, required opening a door, or entered a trap.
It also excluded recent danger along the route. The trial made two such
moves and completed three more searches during the extra eight actions.
It stopped with the same 58 candidate squares and 143 nutrition reserve,
down from 151 in the reference. Floor-14 time spent executing Search rose
from 22,300 to 22,600 ticks. Time spent approaching sites or waiting for
search results rose from 25,862 to 26,362 ticks. Changing the approach
alone did not resolve this stall.

Trying direct wall faces before the extended wall sweep also reproduced
the earlier search-order trial. Seed 57 exhausted all direct candidates
on floor 12 after 508 searches there. The existing order found the door
and reached floor 13. Seed 58 stopped on floor 14 after 237 searches
with 33 direct candidates left. Fewer remaining candidates did not
translate into a revealed descent on either seed.

### When to commit to melee

On seed 60, two quaggas had the player boxed in at 3 Health. The bot
estimated 10 damage to the south and 20 to the north, its only two moves.
Rejecting the southern stair approach still led to the same southern
move under the ordinary retreat policy. The player died at tick 237,124.

Two trials on the debug server built from main `4ad85fdb` changed an
earlier decision. An injured player facing a single healthy melee
opponent could disengage onto a trap-free square outside melee reach
if three rounds of observed damage could kill the player. The first trial
considered disengaging before ranged combat. The second kept ranged combat
first and reconsidered a melee attack only after an observed miss with
the same ability against the same target.

On seed 60 the first trial broke from a centaur at 19 of 38 Health. Over
the next twelve decisions its minimum Health was 19, compared with 12
in the reference. On seed 52 the same rule interrupted an available bow
shot at a bat. On seed 53 the reference reached floor 12 and the first
trial died on floor 4. Waiting for a miss restored floor 12 on seed 53
but increased stationary recovery from 35,600 ticks to 112,900. These
outcomes motivate judging a proposed fight by the player's chance of
finishing it as well as the opponent's observed damage.

All 18 campaigns ended in death. The table gives the deepest floor reached.

| Seed | Reference floor | Early retreat | Retreat after a miss |
| --- | ---: | ---: | ---: |
| 52 | 3 | 3 | 3 |
| 53 | 12 | 4 | 12 |
| 54 | 1 | 1 | 1 |
| 56 | 2 | 2 | 2 |
| 60 | 8 | 18 | 16 |
| 61 | 18 | 19 | 16 |

### Melee accuracy with a locked shortbow

In the six reference campaigns above, 23 of 72 melee attacks on opponents
visibly near death landed. All 23 landed attacks finished the target.
Against healthy opponents, 105 of 656 attacks landed and 44 finished the
target. Counts match a submitted melee attack to its disclosed outcome
through any immediate resumes. Fourteen submissions without a matching
strike were excluded across all wound levels.

Loadout traces for seeds 52, 54, and 56 show the player fighting with a
shortbow whose removal was blocked, while a mace remained in the pack.
Only 20 of 686 observed melee attacks with the locked bow landed. The bot
can now use a recognized enchant-weapon scroll to release a locked attack
weapon when switching to an upgrade. A live scenario verified the entire
sequence with a cursed shortbow, an enchant-weapon scroll, and a sword on
the ground. The bot collected the sword, read the scroll and equipped the
sword. It still prefers a remove-curse scroll when both are usable.

In full reruns on seeds 52, 54, and 56, the new remedy never triggered.
All three reproduced the reference decisions and terminal depth.

### Weapon choice between encounters

On seed 4102 the bot repeatedly put away its mace when a distant foe appeared,
then equipped the same mace when it lost sight of the foe. Each change used
a turn. During quiet exploration the bot now keeps its current weapon type
when it has arrows, and favors the shortbow when its weapon slot is empty.
Without arrows it prepares for melee. Visible enemies still trigger the
existing range-based choices.

Paired full Rogue campaigns used the Windows release server from `7b71fad1`,
fresh saves, and a 40,000-action budget. The table shows the deepest floor
reported by the bot. Both arms reached a gameplay outcome on these eight
seeds. The new policy went deeper on 5 and less far on 3.

| Seed | Main | Revised |
| ---: | ---: | ---: |
| 4102 | 3 | 19 |
| 4103 | 19 | 9 |
| 4105 | 13 | 18 |
| 4106 | 15 | 17 |
| 4107 | 21 | 9 |
| 5101 | 14 | 9 |
| 5102 | 8 | 24 |
| 5103 | 10 | 11 |

Across these runs the number of weapon-change commands per 1,000 actions
fell from 8.14 to 5.05. The revised bot picked up the amulet on
seed 5102 and ascended once before dying. Neither policy escaped. Main
exhausted its routes on 5103. The other completed runs ended in death.

An additional pair on seed 4104 stopped at the same readiness timeout on
floor 24 after 9,996 actions. A restored save reproduced the stopped tick.
Seed 4107 supplied the replacement pair. Seeds 5101–5103 were held out
from development of the quiet-room rule.

## Recovering arrows after losing sight of a hostile

On seed 64, an archer allowed to follow distant arrows encountered hostiles
190 times immediately after an arrow-recovery action. In 170 of those
observations a visible hostile stood next to a remembered arrow pile. The
route looked clear again when the hostile left view, and the archer kept
starting another trip. It spent 306,682 ticks recovering arrows and died
on floor 4.

The archer now remembers the destination of the admitted trip. Another pile
can still be worth collecting. The original pile becomes eligible again
after a quiet sighting within three squares or after the archer witnesses
the deaths of all the hostiles that interrupted the trip. Routes still avoid
known traps and recent threats, and nearby supplies can take priority.

With that change, seed 64 spent 15,308 ticks recovering arrows and died on
floor 18. Seed 56 still died on floor 1, one floor earlier than with the
six-step limit. On seed 65, both the six-step policy and the new policy
exhausted their routes on floor 5 at action 2,901. The new policy spent
105,674 ticks searching or walking to search sites, 24,800 waiting for
health, and 10,088 recovering arrows.

## Searching an apparent wall from its face

On seed 63 the bot exhausted its routes on floor 7 after 213 searches. On
seed 65 it stopped on floor 5 after 459 searches there. Matching the submitted
searches to the saved dungeon after each game showed that the bot had searched
diagonally beside a concealed door in an unlit room on each floor. It had never
searched from the square directly in front of either door. The game checks
whether a tactile search can reach around a corner. The bot had given the wall
credit for searches made from as far as three squares away.

An ordinary site beside an apparent wall now gets one direct attempt even
when other sites have used the wall's search allowance. The bot still favors
sites with several uncovered walls. It uses only the player's observations.

| Seed | Previous outcome | With one direct attempt |
| --- | --- | --- |
| 56 | Died in melee on 1 | Died in melee on 1 |
| 63 | No disclosed route on 7 | Died in melee on 15 |
| 64 | Died in melee on 18 | Died in melee on 18 |
| 65 | No disclosed route on 5 | No disclosed route on 6 |
| 66 (held out) | No disclosed route on 2 | Starved on 7 |

A separate trial restricted credit for unlit walls to nearby reachable
faces. Seed 63 died on floor 16 but used 772 searches on floor 7. Seed 65
died from a venomous bite on floor 6. The simpler direct-attempt rule
used 224 searches on floor 7 of seed 63. Seed 65 took a different
route from floor 1 and needed no search on floor 5. On floor 6 it made 518
searches, including four and two attempts directly beside the two
concealed door locations recorded on that floor. A direct attempt creates an opportunity but cannot guarantee
discovery.

Seed 63 spent 102,300 ticks waiting for health, 54,230 searching or walking
to search sites, and 2,584 recovering arrows. Of 37 stationary recovery
episodes, 10 ended without a net health gain and accounted for 2,100 ticks.
Floor 13 alone accounted for 54,300 recovery ticks. Across decisions on that floor the player lost 163 net
health points on turns where health fell. Of these, 157 were lost after
choosing melee. The player made 73 melee attacks, threw 14 projectiles,
and fired no bow shots on that floor. The last bow shot and the last
disclosed reachable arrow pile were both on floor 9. Comparing the available ranged and
retreat options before those engagements is a concrete recovery follow-up.

## Comparing decisions from the same position

`scripts/rogue_position_study.py` compares first actions in independent real
server processes. In `pairs` mode it takes the first eligible stationary
recovery wait per seed. The alternative requires a disclosed readable scroll
that identifies potions and at least one unidentified potion. The normal
identification prompt and subsequent policy decide what to identify and
whether to drink it. Each branch gets a durable SQLite backup of the same
game and a private copy of the player's memory after observing that turn.
The study checks the complete player observation before submitting either
action. It follows both branches under the normal policy for the chosen
number of actions. Identification and recovery times are measured in game
ticks because answering a prompt can cost fewer ticks than waiting.

With the ordinary bot bindings on `PYTHONPATH` and `TOR_TEST_BINARIES` set
to the matching server and headless client directory, the following commands
use a supplied scenario and closed opening save. Set $seed, $scenario, and
$opening to that campaign. Omit the scenario and opening options to survey
ordinary Rogue campaigns. Each invocation
needs a fresh output directory. Revisit only seeds with a captured position.

```powershell
$runRoot = (New-Item -ItemType Directory -Force .local).FullName
python scripts/rogue_position_study.py pairs $seed --scenario $scenario --opening $opening --server target/debug/tor-server.exe --output "$runRoot/potion-pairs" --horizon 100
python scripts/rogue_position_study.py revisit $seed --scenario $scenario --server target/debug/tor-server.exe --positions "$runRoot/potion-pairs" --output "$runRoot/potion-revisit" --horizon 500
```

A captured seed retains its opening save, decision save, and a manifest.
Revisiting verifies both database hashes and reconstructs bot memory from
the opening save. The policy file hashes, action history digest, decision
tick, and restored observation must agree. The ordinary campaign continues
after branches finish. Modes `rest` and `identify` run whole campaigns
under each policy. An optional `--opening` starts a new bot with empty
memory at a supplied closed save. `SavedPosition.run` accepts another
first-action function for experiments beyond potion identification.

The process test `RogueBotProcess.test_early_identification_changes_recovery_only_when_the_dose_helps`
builds an injured opening, exercises both branches, repeats the control,
revisits the captured position, and checks rejection of a modified
manifest. The production bot keeps its existing policy. The action override
is confined to the study runner.

### Rest versus potion identification

Four controlled positions used the same scroll opportunity with different
injuries and unidentified potions. In each case the identify branch learned
the potion's identity after 100 ticks. The ordinary policy identified it 100
ticks after reaching its recovery target.

| Starting HP | Unidentified potion | Ticks to recovery after resting first | Ticks to recovery after identifying first |
| --- | --- | ---: | ---: |
| 10/15 | Extra healing | 2,400 | 2,400 |
| 14/19 | Blindness | 2,400 | 2,400 |
| 5/13 | Extra healing | 7,000 | 200 |
| 4/12 | Poison | 7,000 | 7,000 |

In the 5/13 position, the bot drank the newly identified extra healing.
The other three positions recovered at the same time under both choices.

On ordinary development seeds 56, 63, 65, and 66 the opportunity never
occurred. Three fresh ordinary seeds tested the rule in complete paired
campaigns. Both policies died on floor 9 after 2,816 actions on seed 71001,
floor 10 after 3,920 actions on 71002, and floor 4 after 2,779 actions on
71003. Seed 71001 had 147 stationary recovery waits. None of the three
seeds offered a usable identification opportunity during a recovery wait.
These runs establish the rarity in this sample but cannot estimate an
effect on survival when the rule fires.

Two additional held-out seeds used generated Rogue dungeons with a deliberately
supplied opening. The usual starting gear was supplemented with a recognized
identify-potion scroll, one unidentified potion, and a setup consumable with a
fixed 8-point injury. The setup consumed the injury item once, saved the game,
and started each policy from a private copy of that save. Both characters
were alone when the first decision was captured. This tests the effect when
the opportunity exists, independently of its frequency in ordinary games.

Reopening the same captured positions and extending the comparison from 100 to
300 actions gave the following time to the original recovery target.

| Seed | Opening | Rest first | Identify first |
| --- | --- | ---: | ---: |
| 71101 | 7/15 HP, unknown extra healing | 10,500 ticks | 200 ticks |
| 71102 | 8/16 HP, unknown poison | 10,500 ticks | 10,500 ticks |

In full campaigns on 71101, the rest-first player died on floor 25 after
11,313 actions and the identify-first player died on floor 23 after 11,058.
On 71102, the rest-first player died of injury on floor 2 after 1,534
actions and the identify-first player starved on floor 9 after 2,678.
Each identify-first campaign used the override exactly once. Early knowledge
accelerated immediate recovery when healing was available at low health.
The mixed depths and lack of exposure in the ordinary cohort do not
establish a survival gain, so the default policy was retained.

### What the bot carried while resting

Three more fresh ordinary seeds ran the default policy until death or
route exhaustion. An observer checked the player-visible inventory before
each quiet stationary recovery wait.

| Seed | Outcome | Recovery waits | Stretches of consecutive waits | Waits with an unknown potion | Waits with a disclosed potion-identifying scroll |
| --- | --- | ---: | ---: | ---: | ---: |
| 71014 | Died on floor 24 | 254 | 8 | 0 | 0 |
| 71015 | Exhausted disclosed routes on floor 14 | 769 | 27 | 0 | 0 |
| 71016 | Died on floor 1 | 360 | 28 | 0 | 0 |

On 589 of the 1,383 waits the bot could read an unrecognized scroll.
None of those waits offered an unknown potion to identify. Moving
potion identification ahead of recovery would therefore have changed
zero decisions in these games. The counts describe three games, with
many consecutive waits sharing the same inventory.

Potion studies now include `recovery_wait_inventory` in their summaries.
It counts quiet recovery waits in the observed campaign with both
ingredients (`eligible`), only an unidentified potion (`missing_scroll`),
only a usable potion-identifying scroll (`missing_potion`), or neither
(`missing_both`). Restored branches do not contribute to these counts.

### Drinking unknown potions during a recovery wait

Three new seed pairs used policy `a45c4e6b` and the same debug server
(SHA-256 `e5b2b776d46b679d1290d0254b3e853b4d6b58711913a17901589915054ca8e9`).
The ordinary bot samples a new drinkable appearance after reaching its
recovery target. The variant moved the same potion selection to the
quiet stationary recovery wait in `Adventurer.prepare`. It kept the
existing exclusion for carrying the objective. Known healing, reading a
usable identification scroll, and remembering sampled appearances kept
their usual behavior. Neither policy knew the dose's identity before
drinking. All six games ran from ordinary openings to death.

| Seed | Ordinary depth / actions | Deferred depth / actions | Unknown drinks, ordinary / deferred | Stationary recovery waits, ordinary / deferred |
| --- | ---: | ---: | ---: | ---: |
| 71017 | 19 / 4,631 | 19 / 5,333 | 4 / 4 | 170 / 702 |
| 71018 | 9 / 6,437 | 19 / 9,820 | 2 / 7 | 929 / 763 |
| 71019 | 14 / 12,554 | 18 / 5,993 | 2 / 2 | 211 / 716 |

The first recorded action differences were decisions 1,664, 1,470, and
410 respectively. In each case the ordinary player drank while the
variant continued exploring. Afterwards, the seed-specific appearance
mapping was reconstructed from the scenario catalog and checked against
potion instances in the completed saves.

All three deferred players sampled a healing potion while injured.
Their HP before drinking and at the next decision were 3 to 14, 17 to
39, and 25 to 46 respectively. On 71017 the ordinary player sampled
the same healing appearance at full health (36 to 37 HP). On 71018 the
deferred player also sampled confusion at 39/49 HP and blindness at
20/56 HP. The timing change affects every unknown drink.

Two deferred players reached deeper floors. The three pairs give a
reason to repeat this comparison on independent seeds before changing
the default. The depth differences include later combat, loot and route
choices. On 71019 alone, the ordinary player repeated a 12-move pattern
of exploration and retreat toward the stairs for 1,266 consecutive
actions on floor 14, at 60/60 HP throughout. That sequence provides a
separate case for testing whether the bot can recognize an unproductive
retreat and choose a different route.

Three further seed pairs used the same policies and server. All six
campaigns reached a gameplay terminal outcome or exhausted known routes.

| New seed | Ordinary outcome / actions | Deferred outcome / actions | Unknown drinks, ordinary / deferred |
| --- | --- | --- | ---: |
| 71020 | Died on floor 5 / 3,079 | Died on floor 5 / 3,003 | 2 / 0 |
| 71021 | Died on floor 7 / 788 | No disclosed route on floor 16 / 5,072 | 1 / 6 |
| 71022 | Died on floor 7 / 3,473 | No disclosed route on floor 7 / 3,248 | 4 / 0 |

On 71021 the deferred player drank haste at 10/27 HP on floor 6. It later
drank a healing potion at 20/37 HP on floor 10 and reached 38 HP at the
next decision. The ordinary player had already died by that depth, so
the healing dose cannot explain the earlier divergence. On 71020 and
71022 every stationary recovery wait occurred before the ordinary
player first sampled a potion. The deferred player never sampled one.

Across the six seeds, deferral reached deeper floors three times and
tied three times. Four of six deferred players sampled healing while
injured. None completed the game. The default still samples once the
player has recovered. Reproduce both policies with the study runner
using identical seeds, scenario, and server build:

```powershell
$runRoot = (New-Item -ItemType Directory -Force .local).FullName
python scripts/rogue_position_study.py rest 71020 71021 71022 --server target/debug/tor-server.exe --output "$runRoot/ordinary-sampling"
python scripts/rogue_position_study.py defer-sampling 71020 71021 71022 --server target/debug/tor-server.exe --output "$runRoot/deferred-sampling"
```

The `counts.test_unknown_potion` value in each seed summary counts
samples under either policy. A missing entry means zero samples.
Both commands reproduced seed 71021's experimental outcomes, final ticks,
HP, nutrition reserve, and counts for every decision reason.

### Losing sight of a wraith during retreat

Seed 71019's ordinary player last fought in melee on floor 14 at tick
423,584. Each of its remaining 8,610 decisions showed 60/60 HP: 5,004
exploration moves, 3,599 moves toward the stairs, and seven meals. Reopening
the terminal save confirmed starvation at tick 1,520,200, with nutrition
reserve and starvation threshold both −852.

A real-process replay matched the first 3,993 recorded decisions on
floor, tick, HP, decision reason, action type, direction and ability ID.
Across the 24 observations immediately before and including decision
3,994, the player knew 973 cells and four frontier cells, with a known
up stair and no known down stair. In the last 12 of those observations it
retreated when it saw a wraith one or two cells away and explored when
it lost sight of the wraith. At tick 429,522, after two westward retreat
moves, the wraith was out of sight.

Four private copies of that decision used different first actions and
then resumed the ordinary policy. All reached the 240-action horizon
on floor 14 at 60/60 HP.

| First action | Subsequent moves to explore / retreat to stairs | Ending food reserve |
| --- | ---: | ---: |
| Explore northeast (ordinary) | 139 / 100 | 803 |
| Wait | 140 / 99 | 803 |
| Continue west toward the up stair | 140 / 99 | 804 |
| Take the southeast step on a trap-free frontier route excluding the northeast square | 139 / 100 | 804 |

A single different step did not settle which goal the bot should pursue
after losing sight of a dangerous opponent. This position can distinguish
a persistent change of destination from another brief movement detour.

### Following the retreat to the up stair

The trial remembered the floor when the bot retreated toward stairs in
sight of a hostile, with a known up stair and no known down stair. When
the bot was ready to explore again and the hostile was out of sight, it
followed a trap-free route to a safe up stair and climbed it. Combat,
food and other higher-priority actions retained their normal order.
On 71019 the experiment started at the last retreat move before the
captured decision. The first 3,993 decisions matched the archived
ordinary campaign. On fresh seed 71023 the rule was active from the
opening, alongside a full ordinary control.

On 71019 the variant climbed the stair 80 times after losing sight of the
threat. On 79 occasions its next choice was to go straight back down.
It starved with a maximum depth of 14 after 13,728 actions. The ordinary
player reached the same depth and starved after 12,554 actions. On
71023 the variant climbed 43 times this way, immediately descending
40 times. It died in melee after 6,293 actions with maximum depth 8.
The ordinary player died in melee after 4,058 actions with maximum
depth 9. The production bot retained its original retreat policy.

For comparison, archived traces can now be scanned for consecutive
decisions that include *both* exploration and retreat while the number
of known map cells stays fixed:

```powershell
python scripts/rogue_decision_streak.py $trace --require-reason explore --require-reason retreat_to_stairs --stable-cell-count
```

Among seven earlier campaigns (71007–71013), the longest match was 259
decisions from 24 distinct origins on floor 6 of 71008. The longer run
of 270 exploration and retreat decisions on that floor added 38 mapped
cells and ended in melee. This makes an extended mixed sequence a useful
place to inspect a route; on its own it does not establish a permanent
stall.

### Exploring away from a remembered wraith

The `wraith-memory` study records the last player-visible square of each
hostile wraith separately by floor. When the area is quiet and the bot is
exploring outbound, it prefers the frontier farthest by mapped walking
distance from the nearest sighting. It excludes the two steps around
each remembered square, recent danger squares, and routes with known
traps. Where there is no reachable safe frontier it considers other
unvisited terrain; if that yields no step it resumes ordinary exploration.
A fresh sighting of the same wraith updates its position. The experiment
keeps the last sighting on that floor even after the creature disappears.

Both branches restored copies of the original seed-71019 save at tick
429,522. To reconstruct the bot's in-memory map, a private copy of that
archive replayed its original opening and matched all 3,993 recorded
decisions before the fork. The replay also matched the recorded player
cell keys for the last 24 observations. Each restored observation was
verified against the capture before submitting the first action.

| First 600 actions from the saved position | Ordinary policy | Wraith memory |
| --- | ---: | ---: |
| New cells mapped on the starting floor | 0 | 12 |
| Moves to retreat toward stairs | 250 | 18 |
| Actions exploring away from the last sighting | 0 | 351 |
| Final HP | 60/60 | 30/60 |
| Final nutrition reserve | 367 | 473 |
| Deepest floor | 14 | 14 |

The ordinary player went northeast; the experimental player went west.
The latter also spent 186 actions recovering and used a healing item.
Changing the exploration destination produced some new information but
exposed the bot to more danger on this branch.

With the usual bot bindings and `TOR_TEST_BINARIES` configured, run a
fresh ordinary campaign with `rest` and the experimental policy with
`wraith-memory`:

```powershell
$runRoot = (New-Item -ItemType Directory -Force .local).FullName
python scripts/rogue_position_study.py rest 71029 --server target/debug/tor-server.exe --output "$runRoot/wraith-control"
python scripts/rogue_position_study.py wraith-memory 71029 --server target/debug/tor-server.exe --output "$runRoot/wraith-trial"
```

The experimental summary includes the number of distinct wraiths seen per
floor and the count of `explore_away_from_wraith` decisions.

Extending the memory branch from the same save to death produced 8,584
actions and 20 new cells on the starting floor. It starved on floor 14 at
tick 1,496,100. The archived ordinary campaign also starved on floor 14
(tick 1,520,200). After the initial improvement the variant accumulated
4,479 ordinary exploration decisions and 3,238 retreats toward stairs
over the whole branch.

Twelve fresh seeds (71024–71035) ran from their ordinary openings until
death or route exhaustion under each policy. Nine pairs saw no wraith
and matched on terminal outcome, depth and number of actions. The three
pairs in which the policy selected a different exploration route were:

| Seed | Ordinary maximum depth / cause of death | Wraith-memory maximum depth / cause of death | Decisions exploring away |
| --- | --- | ---: | ---: |
| 71029 | 14 / starvation | 14 / melee | 151 |
| 71032 | 25 / drain vitality | 22 / melee | 289 |
| 71033 | 17 / melee | 15 / melee | 17 |

On 71029 the decision histories agreed until decision 4,729. Both bots
knew 200 cells on floor 14 at that point. The ordinary player eventually
knew 647 and the experimental player 541. The study command reproduced
the experimental outcome, terminal tick and action count on that seed.
The rule opened new terrain in the original stalled position but did
not improve depth on any fresh seed. It remains an opt-in study.

A follow-up replayed the three exposed seeds to test whether the bot kept
avoiding a square after it could verify that the wraith had left. One
variant retained each sighting, and the other cleared it when the wraith
was absent and the bot either occupied its last square or could see it
lit while neither blind nor hallucinating. No sighting met that condition
on any of the three seeds. The variants matched on terminal tick, depth,
cause of death and action count (4,905, 8,254 and 5,716 respectively).
At the original fork all 44 visible terrain cells were unlit. These
replays leave open how long a sighting remains informative in darkness.

Separately, the study now considers safe unvisited interior cells when a
known trap cuts off the frontier. A real-server corridor test verifies
that the bot reaches the interior square. Replaying 71029 after this fix
reproduced the same action counts and terminal tick. The other two stale-
sighting comparisons above used the earlier routing code.

After the routing fix, all three unrestricted-memory replays reproduced
both the earlier action counts and terminal ticks. For each alternate
exploration decision, count the actions since the most recently observed
wraith on that floor. The original saved fork had an age of one action.

| Seed | Alternate exploration decisions | Median sighting age (actions) | Oldest (actions) |
| --- | ---: | ---: | ---: |
| 71029 | 151 | 72 | 147 |
| 71032 | 289 | 151 | 313 |
| 71033 | 17 | 15 | 23 |

A second policy forgot each wraith 1,200 game ticks after its last
sighting, reusing the ordinary bot’s recent-danger interval. From the
same tick-429522 save, both variants went west. After 600 actions the
timed variant still had 60/60 HP and had discovered zero new cells. Its
actions comprised 275 moves exploring away, 300 ordinary exploration
actions and 25 retreats toward stairs. Unlimited memory found 12 cells
and finished at 30/60 HP.

The server movement history accounts for all 600 actions in each looping
branch. The ordinary bot repeated the same 12 directed moves 50 times,
occupying nine distinct squares. Timed memory changed this into a straight
corridor shuttle over 13 squares: the bot took 11 steps west, turned east
when the sighting expired, and repeated the same 24 moves 25 times.
Unlimited memory continued west at the first reversal point. Its 407 moves
reached 276 distinct squares, including previously mapped terrain. Saved-
position comparisons now also report `distinct_occupied_cells`, counting
the opening square and subsequent disclosed player positions. Read it
alongside `new_cells_on_starting_floor` to distinguish travel through
mapped terrain from discovery.

| Seed | Ordinary depth | Unlimited depth | Timed depth / death | Timed alternate decisions |
| --- | ---: | ---: | --- | ---: |
| 71029 | 14 | 14 | 14 / starvation | 19 |
| 71032 | 25 | 22 | 21 / melee | 91 |
| 71033 | 17 | 15 | 22 / drain vitality | 137 |

These seeds were selected because unrestricted wraith memory had changed
their routes. On 71033, the timed bot lasted 17,221 actions, so it had
more opportunities for later sightings and detours. Expiration helped
that run, cost a floor on 71032 and failed to open new terrain at the
saved fork. The selected sample does not establish a general improvement.

A further trial kept the destination of the chosen trap-free route after
its initiating sighting expired. The bot recalculated each step toward
that square while it remained unvisited and reachable, avoiding known
traps and current danger. A visible hostile or change of floor cleared
the destination. Other priorities such as recovery still took precedence
over exploration.

From the same floor-14 fork, this bot occupied 101 distinct squares in
600 actions, discovered no new cells and finished at 60/60 HP. A separate
instrumented replay reproduced the entire branch summary. All seven
detour selections targeted the same square. A yeti interrupted two
approaches and a troll interrupted four. The seventh approach was still
underway at the cutoff. The bot escaped the corridor shuttle but never
reached the destination. On the previously exposed seed 71029, it again
starved on floor 14 (4,989 actions).

Twelve consecutive fresh seeds (71036–71047) ran under both the ordinary
and committed-destination policies. Nine pairs never selected a wraith
detour and matched on terminal reason, cause of death where applicable,
depth, tick and action count. Two of those pairs exhausted their disclosed
routes (71039 and 71043). On the remaining three seeds, the trial selected
12, four and four detours respectively.

| Seed | Ordinary maximum depth / ending | Committed maximum depth / ending |
| --- | --- | --- |
| 71041 | 20 / melee | 16 / melee |
| 71042 | 18 / melee | 17 / melee |
| 71047 | 24 / drain vitality | 24 / starvation |

The first differing player commands were moves at ticks 425405, 540225
and 716948 respectively. Committing to a destination improved local
mobility but produced no depth gain in this cohort. A follow-up can use
the saved fork to test choosing another destination after a hostile
repeatedly interrupts the same approach.

The next trial deferred a destination after two hostile interruptions on
that floor. Deferred squares stayed traversable. If no other destination
had a safe route, the bot could retry the original one. At the same
saved fork, the seven detours now selected four distinct destinations.
Despite that change, all 597 player intention starts in the server
journal matched the original committed detour in tick and action. Both
600-action summaries were identical: 101 distinct squares occupied,
zero new cells, 60/60 HP. Different endpoints can send the bot down
exactly the same approach until combat interrupts it.

An alternative remembered the player’s square at each interruption. After
two interruptions to the same destination it excluded both approach
squares from subsequent wraith detours on that floor. Ordinary exploration
and combat remained available. At tick 469278 the new route finally
diverged, moving northwest where the previous route went west. Within
600 actions the bot reached five destinations, uncovered one new cell
and finished at 60/60 HP. It used 77 retreats toward stairs, compared
with six in the endpoint-only trial, and ended with 459 nutrition reserve
instead of 494. The study route selector exposes the chosen destination
and accepts separate exclusions for destinations and traversal.

On the three previously exposed seeds, deferring endpoints produced the
same terminal tick and depth as commitment alone on 71041 and 71047. On
71042 it selected an alternative once and died in melee on floor 16,
one floor earlier than the committed policy. Excluding approach squares
on 71042 reproduced the committed policy’s terminal tick, action count
and depth (17). A second run from the saved fork using the route selector
directly reproduced both the 600-action summary and all destination events.

Four consecutive fresh seeds ran to death under ordinary play and each
interruption policy. Three seeds used wraith detours, but none selected
a deferred destination’s alternative or recorded a blocked approach.
The two interruption policies matched in depth, terminal tick, cause and
action count on each seed. These runs measure the broader detour policy;
they provide no fresh-seed evidence of a benefit from either interruption
rule.

| Seed | Ordinary depth / death | Detour depth / death |
| --- | --- | --- |
| 71048 | 24 / melee | 9 / starvation |
| 71049 | 18 / melee | 21 / melee |
| 71050 | 3 / melee | 3 / melee |
| 71051 | 17 / melee | 17 / melee |

### Where seed 71048 lost its food reserve

Full replays reproduced both terminal ticks, depths, causes and action
counts. The first 595 player intention starts matched. At tick 58178 on
floor 5 the ordinary bot went north and the detour bot went west. All 38
wraith-detour decisions occurred on floors 5 and 6. By floor 9 the latter
bot still had 939 nutrition reserve, compared with 566 when the ordinary
bot arrived there. The detour bot later spent 277,608 ticks on floor 9
with its map fixed at 1,091 cells. Among the 2,346 decision observations
in that interval, 1,775 were ordinary exploration and 505 were retreats
toward stairs. None were recovery waits or searches. The ordinary bot
spent 870 decisions on floor 9 before descending. Its longest interval
of unchanged coverage anywhere in the campaign was 19,056 ticks.

The cohort report now records `longest_unchanged_map` with the start and
end ticks, floor and mapped-cell count. Consecutive observations must
agree on floor and coverage. Missing coverage, a trace gap or a clock
reset breaks the interval. This measure also includes purposeful travel
and recovery. Use the decision reasons within the interval to interpret it.

At tick 374318 the detour bot had full health, 1,510 nutrition reserve,
no visible hostile and no mapped downstairs. Of 445 reachable boundary
walls, 439 had no recorded search coverage. Two branches played 300
submissions from this save. The control made 300 moves and occupied 48
squares. The other branch prioritized the ordinary ranked search sites
over frontier exploration while the map remained unchanged. It made 129
actual searches and 171 moves, occupying 86 squares. Both remained on
floor 9 at 53/53 HP and discovered zero new cells. Their final nutrition
reserves were 1,200 and 1,209 respectively. More searching at those sites
did not resolve this stall within the measured horizon.

### The corridor the floor-9 search missed

Movement journals from the same scenario package show that ordinary play
found the exit behind a corridor end. It searched twice from the same
square, opened a door on the next action and reached the downstairs five
moves later. The later 300-action search branch never entered that region.
Earlier on the floor, the detour bot had walked to the square immediately
before the search site. At tick 196668 its exploration policy sent it
back the way it had come. The adjacent end was already mapped, unvisited,
walkable and free of known traps. No hostile was visible.

Branching at that decision isolates the cost of the reversal. Going west
as usual left the bot on floor 9 after 200 actions. Stepping east once
and resuming ordinary decisions let it search and descend to floor 10.
The branches discovered 371 and 43 cells on floor 9 respectively. Total
terrain discovered alone would have ranked the branch that missed the
exit higher.

The opt-in `corridor-pairs` study compares the original reversal with a
single trap-free step into an adjacent unvisited dead end. Eligibility
requires an ordinary exploration move back to its previous origin, a
ready search ability, no visible hostile and searches remaining at the
site. The step also avoids recently dangerous squares. `corridor-ends`
applies the alternative at every eligible decision throughout a campaign.
The study selected the eastern square from the saved fork using disclosed
information and reproduced both 200-action outcomes. On fresh seed 71053,
the following capture and replay produced byte-identical paired results.

```powershell
$runRoot = (New-Item -ItemType Directory -Force .local).FullName
python scripts/rogue_position_study.py corridor-pairs 71053 --server target/debug/tor-server.exe --budget 120 --horizon 200 --output "$runRoot/corridor-pair"
python scripts/rogue_position_study.py revisit 71053 --positions "$runRoot/corridor-pair" --server target/debug/tor-server.exe --budget 120 --horizon 200 --output "$runRoot/corridor-replay"
```

Four consecutive fresh seeds ran to death with and without the rule. All
four triggered it. Depth improved on three, including a trip to floor 26
on 71052. The ordinary bot on that seed starved on floor 5. The variant
acquired the amulet and starved on the return trip after 21,379 actions.
A full run through the study CLI reproduced the 15 changed decisions,
terminal tick, depth and action count. Reopening the final save confirmed
death at tick 2329900.

| Seed | Ordinary depth / death | Corridor-end depth / death | Changed decisions |
| --- | --- | --- | ---: |
| 71052 | 5 / starvation | 26 / starvation | 15 |
| 71053 | 3 / melee | 5 / venomous bite | 1 |
| 71054 | 14 / melee | 19 / melee | 4 |
| 71055 | 16 / melee | 13 / melee | 2 |

A second cohort used the next four fresh seeds and the same rule. All
pairs ran through death or route exhaustion.

| Seed | Ordinary depth / ending | Corridor-end depth / ending | Changed decisions |
| --- | --- | --- | ---: |
| 71056 | 11 / melee | 8 / venomous bite | 5 |
| 71057 | 18 / no disclosed route | 18 / melee | 5 |
| 71058 | 19 / melee | 16 / starvation | 6 |
| 71059 | 12 / melee | 16 / melee | 4 |

Across all eight seeds the rule gained depth four times, lost depth three
times and tied once. Only the corridor-end run on 71052 acquired the
amulet. Neither policy won a campaign. The rule remains opt-in.

### The amulet return on seed 71052

On the way back, the bot spent 530,840 ticks between arriving on floor
16 and taking the upstairs. The journal records 4,946 horizontal moves
there. Edges actually walked before that return connected the two stair
squares in 31 moves, ignoring current occupants and hazards. One rectangle
accounted for 4,376 consecutive moves: 95 laps of 46 steps and another
six steps. The only intervening player actions were three meals. One
pursuer started Drain Vitality against the player 572 times during that
stretch.

The replay matched all 16,747 player action starts and ticks before the
fork at tick 1,813,900. The bot had 82/82 HP and 664 nutrition reserve,
with a single vampire adjacent. It knew the upstairs, but the stair
planner offered no route on that turn. From independent copies of the
save, ordinary play and giving the stair planner priority both spent the
next 200 decisions on the same floor: 180 retreats and 20 attempts to
break contact. Both ended at full HP with 464 nutrition reserve.

Attacking from that same save killed the vampire with three resolved
melee attacks in 216 ticks. One drain landed and the bot finished the
encounter at 79/82 HP. A second, historically selected save on floor 19
of seed 71009 matched the archived tick, square, health and nutrition
before the intervention. Its already-cancelled vampire died in 288 ticks
and the bot went from 79/79 to 77/79 HP. Both fights began at full HP.

Replaying 71052 from the opening and replacing only three retreats
against that one vampire with melee attacks changed the terminal outcome
from starvation to victory. After the three attacks the bot resumed the
same corridor-end policy. It escaped with the amulet at tick 2,174,304
after 19,981 actions, at 88/88 HP. The control starved at tick 2,329,900
after 21,379 actions. Reopening the intervention save confirmed victory,
possession of the amulet, and 669 remaining nutrition reserve. The first full intervention run lost its client connection late
in the return; the completed replay flushed pending saves every 400
decisions. These campaigns used the existing debug server (SHA-256
`e5b2b776d46b679d1290d0254b3e853b4d6b58711913a17901589915054ca8e9`).
Its journal storage differs from the current Rust source. No fresh-seed
cohort tested a general rule to fight vampires.

Campaign and saved-position reports include the bot's final `floor`
estimate alongside `max_depth`. Both use observed stair crossings.
During the return the estimate reached 1 on the reverse of the third
outbound floor's stairs and later went negative. Use matched stair
landings or the server's victory observation to verify return progress.

### Recognizing the vampire pursuit without a scripted turn

The `pursued-vampire` study starts with the `corridor-ends` policy. When
the ordinary combat planner would retreat for the third time against the
same lone adjacent vampire, the study attacks if the player has full
health. It can keep attacking while health is at least 90% of maximum.
Losing contact, seeing a second hostile, or choosing another action on
a ready turn resets the encounter. The study uses the normal melee
selector and records each replacement in `counts.attack_pursuing_vampire`.

From the original save at tick 1,813,900 the trial took the two recorded
retreat steps and attacked on the third decision. It resumed an
interrupted action after taking a drain. The vampire died at tick
1,814,316 and the player finished at 79/82 HP. The two preparatory moves
cost 200 ticks relative to immediately choosing melee.

Starting from the opening of 71052 changed the result. The first 15,774
player action starts matched the baseline. At tick 1,707,586 the player
attacked instead of moving west, in an earlier encounter than the one
selected for the winning intervention. Six retreats became attacks in
each of two encounters on the return. The bot reached dungeon floor 3
with the amulet, then starved after 21,191 actions at tick 2,372,500.
An independent run through the study CLI reproduced all 12 replacements,
the action count, the terminal tick, and the final starvation threshold.

The journal shows 24 ascents of the same stairs from region 29 to 25.
The saved world maps these regions to floors 4 and 3 respectively. An
open trapdoor at (1, 1) in region 20 leads back to region 29. Movement
events confirm the player returned through that hole once outbound and
24 more times on the way back. Its final floor estimate was −23. This
gives a concrete navigation test: after a witnessed fall, can the bot
recognize the landing and avoid the same hole on its next approach?

In 12 consecutive fresh pairs (71060–71071), the rule replaced zero
retreats. Both policies matched on maximum depth, action count, ending
tick, and outcome in all 12. Six pairs died to melee, three to venomous
bite, and three stopped alive with no disclosed route. Neither policy
acquired the amulet. These runs measure how rarely the rule applied;
they leave its effect on fresh qualifying encounters unresolved.

To run the prospective comparison on another seed with the bot bindings
configured, use the same server and seed in both commands.

```powershell
$runRoot = (New-Item -ItemType Directory -Force .local).FullName
python scripts/rogue_position_study.py corridor-ends 71060 --server target/debug/tor-server.exe --output "$runRoot/pursuit-control"
python scripts/rogue_position_study.py pursued-vampire 71060 --server target/debug/tor-server.exe --output "$runRoot/pursuit-trial"
```

### Remembering the square that caused a fall

The `remember-falls` study uses the same pursuit and corridor choices as
`pursued-vampire`. It remembers the destination of the last admitted
horizontal step when the next observation shows downward velocity. On
71052 the first such step went northwest at tick 145,352. The
destination displayed no trap. At tick 145,494 the bot was already
falling at a different cell key. The landing therefore cannot identify
the square to avoid.

When carrying the amulet, the trial checks a proposed move against the
remembered fall sites. If the move would enter one, it looks for a
route to a safe upstairs, then a frontier, then unvisited terrain.
These routes exclude fall sites, disclosed traps and recent danger.
The ordinary decision stands when no such route exists. The study
records the number of distinct sites and the number of changed moves.

An archived return decision at tick 2,137,881 held the amulet with
91/91 HP and 1,495 nutrition reserve. Independent copies restored the
same tick, square, health and reserve. All eight horizontal moves were
available. Northwest was the only move that produced a falling
observation. None of the eight destinations displayed a trap.

The initial one-step detour on 71052 matched the control's first 19,560 player action
starts. At the saved decision it chose east instead of northwest. The
journal records only the initial outbound fall through this hole and no
return falls. All 1,780 subsequent moves were between the same two
squares. Each of 890 detours east was followed by an ordinary move west.
The bot starved at tick 2,372,500, the same tick as the control.
Reopening the terminal save confirmed zero HP and a reserve of −852.

From another copy of that decision, a diagnostic graph built solely
from horizontal movements actually taken before the fork connected the
bot to the upstairs in 24 steps without the hole. Submitting those
steps to the server reached the stairs and an ascent to floor 2 at
tick 2,140,633, with 91/91 HP and 1,467 reserve. This was a route
reconstructed from the journal. The autonomous trial did not select it.

The first full study attempt ended at a client readiness timeout.
Draining queued world writes every 500 submissions allowed the rerun
to reach its terminal observation. Opening the late save also exceeded
the previous 15-second listener deadline; one successful restore took
29.6 seconds. The study runner now allows 120 seconds for startup.

Four consecutive fresh seeds (71072–71075) ran under both policies.
The trial remembered a fall on 71072, 71073 and 71075. Neither bot
retrieved the amulet on any seed, so there were zero return detours.
Each pair matched on depth, action count, ending tick and cause. Three
pairs died and one exhausted its disclosed routes alive.

With the bot bindings configured, compare `pursued-vampire` and
`remember-falls` with the same seed, scenario and server.

```powershell
$runRoot = (New-Item -ItemType Directory -Force .local).FullName
python scripts/rogue_position_study.py remember-falls 71052 --server target/debug/tor-server.exe --output "$runRoot/fall-return-study"
```

### Following a remembered staircase around the hole

At the return fork on 71052, the bot estimated floor 0. An independent
replay of the opening through decision 1,450 reconstructed its outbound
floor-3 map, including the square it now occupied and the original fall
site. The bot's route planner found a route on that map using only
player-visible observations. Submitting its chosen steps to the server
reached the upstairs in 21 moves. The ascent to floor 2 ended at tick
2,140,291 with 91/91 HP and 1,471 nutrition reserve.

The updated `remember-falls` study checks earlier maps that contain the
current visited square. When it finds a trap-free route to an upstairs,
it remembers the map and staircase and replans toward the same staircase
on later exploration or search moves. Combat, recovery and guarded
stairs retain their normal handling.

Two copies of the saved return decision began with the same 1,450-action
outbound memory, the recorded floor estimate and the control's original
proposed northwest step. The one-step detour escaped with the amulet
in 448 actions and 1,030 remaining reserve. The persistent route escaped
in 192 actions with 1,298 reserve. Both finished at 91/91 HP. Rebuilding
only the opening also changed the control's outcome relative to its
full run, so this pair measures the route change with truncated memory.

Starting a new campaign from the opening of 71052 with the updated
policy produced a victory in 19,816 actions at tick 2,157,527. Reopening
the terminal save independently confirmed victory, the amulet, 91/91 HP
and 1,298 nutrition reserve. No decision was supplied from the journal
or the saved fork. The first 19,561 player action starts matched the
one-step policy, including the initial detour east. At tick 2,137,981
the new bot moved southeast instead of reversing west. It climbed from
floor 3 to 2 after 21 moves and reached floor 1 a further 22 action
starts later. It never reentered the fall site. Seven proposed moves
changed over the campaign. Its internal floor estimate still reached −2;
the character's terminal observation verifies the escape.

Two consecutive fresh pairs, 71076 and 71077, never selected a detour.
Both policies exhausted their disclosed routes alive on floor 12 of
71076 and died on floor 1 of 71077. Terminal ticks and action counts
matched within each pair.

### Searching while a visible enemy is outside melee reach

On 71076 the bot stopped at tick 384,784 on estimated floor 12. It
had 50/50 HP, knew an upstairs, and had 120 boundary sites left for
its final search pass. A yeti two squares away disabled that pass.
In three copies of the save, searching or waiting kept the yeti two
squares away on the next decision. Stepping toward it brought it into
contact immediately. All three arms still had 50 HP eight actions later.
These short trials used the same follow-up actions whenever possible.

The revised policy allows the final search pass while visible enemies
are outside melee reach. On 71073 a centaur two squares away had
previously ended exploration with 123 boundary sites left. In the full
replay the bot exhausted those sites and still had 42/42 HP. It found
no downstairs. Both runs visited 579 cells on estimated floor 6.

On 71076 the replay reached floor 17 and died in melee after 9,087
actions. The control had stopped after 3,645 actions. Inspection of
the control's save confirmed it had never entered the region containing
the downstairs on floor 12.

| Fresh seed | Outcome for both policies | Actions for each | Terminal tick |
| --- | --- | ---: | ---: |
| 71078 | Died on floor 21 | 4,249 | 460,724 |
| 71079 | Died on floor 5 | 2,806 | 284,824 |

These paired runs used the same debug server and the same
`remember-falls` study settings. They establish one recovered stall.
Neither fresh pair showed a change in outcome.

## First sightings and melee injuries in darkness

Full decision recordings on floor 13 of seed 63 clarify why the archer
stopped firing. It carried a shortbow and arrows on all 73 melee decisions.
At the first troll contact it had eight arrows, a mace in hand, and a
shortbow known to be uncursed. All 14 distinct hostiles first appeared
within two squares. All three centaurs and both trolls first appeared
adjacent, on turns with no lit cells visible. None of the 149 recorded
hostile decisions on the floor met the five-square threshold for switching
to the bow.

Melee choices against centaurs were followed by 71 points of net health
loss on damage-taking turns and choices against trolls by 57. For 63 of
the 73 melee choices, the retreat selector could step onto a square clear
of known traps and outside contact with every currently visible hostile.
Those choices accounted for 140 of the 157 health points lost after melee.
A move can still let a pursuer close on its own turn.

Ordinary action traces now include each hostile's first observed distance
on each floor, its name and target, lighting at the player's square, and
the player's carried bow and arrow count. Repeated sightings on one floor
do not duplicate the data. These fields use the visible player observation
and work with full recording disabled.

At tick 539,498, the first adjacent troll found the bot at 68/68 HP.
From that saved position, one branch attacked and the other stepped east
onto a disclosed square outside every visible hostile's reach. Both then
followed the ordinary policy. At 25 actions both had made eight melee
attacks, drunk one healing potion, fired no arrows, and retained 755 food
reserve. The fight-first bot had 59 HP and the retreat-first bot had 58 HP.
The full control reproduced death on floor 15 at tick 797,679. Retreat
first reached floor 16 before death at tick 850,400. Neither branch fired
the bow again. The later floor difference alone does not show that one
step created a useful ranged engagement.

| Fresh seed | Terminal outcome | First sightings per floor | At most two squares | At least five squares | Bow shots over campaign |
| --- | --- | ---: | ---: | ---: | ---: |
| 71004 | Melee death on 18 | 85 | 37 | 41 | 166 |
| 71005 | Melee death on 8 | 34 | 15 | 16 | 146 |

The first-sighting counts sum distinct hostiles within each floor. A
hostile that crosses floors can contribute once on each. Both fresh
campaigns had long-range opportunities elsewhere in the dungeon. For
close encounters, the next comparison should test whether a retreat
destination that the bot can defend or see from buys time for a ranged
action before the pursuer closes again.

A follow-up checked whether that comparison was possible from the archived
floor-13 observations. None of the 149 hostile decision pictures disclosed
a lit, non-wall cell on the player's plane. Four pictures showed a door,
but all came after the first melee exchanges with the five trolls and
centaurs. At each of those five encounters, a map reconstructed from the
hostile pictures alone had seen no doorway. Quiet exploration turns were
not recorded. A trial based on remembered lighting or doors needs those
earlier observations before it can establish which destinations the bot
actually knew about.

A matched seed-63 run then tracked the latest disclosed lighting and doors
on every floor-13 decision, including quiet exploration, using the original
server build. Before the first troll contact it had observed 26 quiet turns
on that floor. It had seen no lit walkable square and no doorway. The same
was true at the next two centaur encounters. By the fourth and fifth
encounters it remembered two doors and still no lit walkable square.
The map distance to the door selected by trap-free routing was eight and
four steps, respectively. In neither case did the selected first action move
the player outside every visible foe's reach. A general instruction to head
toward light would therefore have had no destination at any of the five
encounters.

## Fainting between the last decision and death

Cohort summaries now count the distinct condition events disclosed between
the last submitted action and death, once per condition per death. They
also report how many deaths supplied this event history. A condition event
establishes timing; the ordinary death-cause field retains the final attack
or other disclosed cause.

Across ordinary seeds 71001 through 71005, all five deaths had event
coverage and four included fainting. Seed 71005 first saw its eventual
attacker, a snake, nine squares away with 13 arrows and the bow in its pack
or equipped. The bot fired seven shots at that snake. Its last decision was
to remove its weapon at 45/45 HP. Two faint events and 1,594 ticks elapsed
before the terminal observation, which named a melee attack as the cause.

On the four runs with a final faint event the bot saw just three distinct
ground food items in total and took all three. Two runs had spent zero ticks
on stationary health recovery before reaching empty reserve. Food discovery
and the travel time to find it warrant a paired trial before changing the
health-recovery rule on the strength of those deaths alone.

## Scouting versus descending from the same staircase

Run `scripts/rogue_position_study.py food-pairs` with a seed, server and
output directory to branch on the first quiet, safe down stair where the
bot chooses a horizontal food-scouting step. Only the first action differs.
Both branches then follow the ordinary policy, including later food scouting.
The study records inventory gains before departure and food reserve on arrival
at the next floor. Existing captures can be reopened with `revisit`.
Chart comparisons read the disclosed pages because reopening a save can
change a chart handle while preserving its contents.

| Seed | Starting floor | Reserve on next floor, scout / descend | Maximum depth, scout / descend |
| --- | ---: | ---: | ---: |
| 71001 | 8 | 97 / 202 | 9 / 17 |
| 71002 | 4 | 1,570 / 1,643 | 10 / 18 |
| 71003 | 3 | 1,297 / 1,305 | 4 / 9 |
| 71005 | 7 | 1,539 / 1,331 | 8 / 8 |
| 71006 (fresh) | 11 | 600 / 622 | 20 / 24 |

The first four seeds were selected from deaths with a faint event. On fresh
seed 71006, scouting took 2,222 ticks before departure and gained no food
portions. Descending took 100 ticks. Seed 71005 was the exception on reserve:
scouting arrived with more reserve, and both branches died on floor 8.
All branches ran to death except the immediate-descent branch on seed 71003,
which exhausted its routes on floor 9. These trials support testing a change
to when scouting begins. They did not test disabling it throughout a campaign.
The matched runs used the existing pre-rebase server build.

### Following known food routes throughout a campaign

The experimental policy keeps the ordinary inventory and nutrition checks
and follows a route to known food when one exists. When no such route
exists, it gives control back to the ordinary policy. This removes the
`scout_for_food` frontier choice in `Adventurer.provision`. Ordinary
exploration can still discover and collect food. In the four previously
observed stair detours (71001, 71002, 71003, 71005), no food came within
pickup range before departure. On 71005 the scout ate food already in
inventory, explaining the higher reserve on arrival.

The following comparisons start from ordinary new games. The development
seeds were selected from previous deaths and use archived control runs
with the same server, scenario, and decision policy. The control runner
predates the addition of first-sighting telemetry and optional study hooks.

| Seed | Ordinary policy | Follow known food routes only |
| --- | --- | --- |
| 71001 | Died, depth 9, 2,816 actions | Died, depth 18, 5,883 actions |
| 71003 | Died, depth 4, 2,779 actions | Died carrying the amulet, depth 25, 8,574 actions |
| 71009 (fresh) | Died, depth 20, 12,906 actions | Died, depth 13, 3,939 actions |

On 71009, the first differing choice came on floor 11 at tick 352,216
with reserve 640. The scout picked up 71 gold and arrived on floor 12
with reserve 530 after 11,056 ticks. Immediate descent took 100 ticks
and left reserve 639. The short-term reserve advantage did not predict
which policy would get farther. The default retains food scouting.

Two further fresh seeds have incomplete comparisons. Both policies on
71007 acquired the amulet and reached depth 26, then lost their client
connections on the return trip. On 71008 the control exhausted its
disclosed routes on floor 14. The candidate lost confirmation of a move
on floor 8, then failed to refresh its observation on floor 14 in a new
run. Neither seed supplies paired survival outcomes.

To evaluate another policy directory, run
`python scripts/rogue_o_matic_cohort.py --server SERVER --policy-dir DIRECTORY --output NEW_DIRECTORY SEED`.
Use the same scenario, server binary, bindings, and seed for the control.
The cohort snapshots the supplied modules and records their hashes.
A lost client confirmation ends a trial with an unknown outcome. Its
observed progress remains available for diagnosis.

### Repeated retreats on the same floor

On seed 71009 the ordinary bot first saw the vampire adjacent on floor 20.
It spent 728 consecutive decisions retreating or breaking contact, ate,
then spent another 1,188 decisions retreating through 20 distinct cells.
In the second sequence every one of the 1,168 origins with a 20-decision
predecessor matched that predecessor exactly. The first sequence began
and ended at 76/76 HP. At the start of the second
the bot still had 76/76 HP and a nutrition reserve of 1,386. By its last
decision it had 11/66 HP and a reserve of −113. It still had 76/76 HP
at zero reserve. Its next decision followed two faint events and multiple
successful drains, with HP down to 52/71. The final events included
fainting and two successful vampire drains. At its last inventory reading
the bot carried a recognized cancellation wand with five charges and a slow
wand with three. The trace records an offered activation for both. It does
not record whether the vampire was in a clear firing lane at that decision.

Repeated retreat can also buy recovery. In the known-food policy run on
seed 71003, 161 consecutive evasive decisions on floor 23 covered 48
distinct origins. HP rose from 69/71 to 71/71 before the bot ate.
The five ordinary controls on seeds 71001–71005 each had at most 14
consecutive evasive decisions.

To find these sequences in other campaign traces, run
`python scripts/rogue_decision_streak.py --reason retreat --reason break_contact TRACE`.
The command accepts multiple traces and reports the longest matching
sequence in each. It counts decision origins and reports the first and
last decision ticks. A floor change, missing observation, or different
decision ends a sequence. Equal lengths select the earlier occurrence.

### Cancelling a learned draining attack

The policy now tries a recognized cancellation wand against a creature
within three cells when the bot has observed lasting injury from that
individual or its kind. It requires a usable charge and a clear aim.
An admitted cast records the target, including when the cast later misses,
so a single opponent cannot consume the wand's remaining charges.

Matched full campaigns used the same pre-rebase server binary as the food
trials. The experimental snapshot used the same targeting and charge rules
as the integrated policy.

| Seed | Ordinary policy | With cancellation |
| --- | --- | --- |
| 71009 (selected from a vampire death) | Killed by drain vitality on floor 20 without the amulet, 12,906 actions | Reached depth 23, acquired the amulet, killed by melee on floor 19 of the return, 13,799 actions |
| 71010 (fresh) | Starved on floor 16, 5,350 actions | Same outcome, with matching reasons, ticks, floors and HP throughout |

On 71009 all five casts applied, against four vampires and one wraith.
All 134 subsequent ability events recorded from those five creatures were
basic melee. On 71010 the rule had no opportunity to fire. The live
encounter test independently verifies a cancellation against an adjacent
vampire after its draining threat is known. These runs establish use of
the wand and an improved retrieval outcome on the selected seed. The
fresh pair provides no estimate of the benefit when a cast is available.

The fatal attacker on 71009 was a vampire the bot had already cancelled.
The bot still chose 1,391 consecutive evasive moves on the return through
28 distinct cells. At its final decision its food reserve was −198.
A further paired experiment could test whether a confirmed cancellation
should change how the bot assesses that individual while preserving its
memory of other vampires.

### Reassessing the target of a successful cancellation

The experimental policy reads the observed outgoing ability result. An applied
cancellation removes the individual from future drain-risk decisions. The
bot retains its estimate of that creature's melee damage and its knowledge
that other creatures of the same kind can drain. A missed or unaffected
cast leaves the threat assessment in place.

On seed 71009 the revised policy and the previous cancellation policy first
chose different actions on decision 9,031. Both were on floor 20 at tick
974,879 with 68/78 HP, facing the same newly cancelled vampire. The control
stepped toward the stairs. The revised bot attacked and observed the
vampire die on its fifth decision counting the initial attack. It still had
68 HP. Across those first 50 decisions the control retreated 12 times and
fell as low as 61 HP. The revised bot never retreated and remained at or
above 68 HP.

Two small authored encounters compared fighting and evading from private
copies of the same post-cancellation position. The bot had a mace, a
cancellation wand, prior knowledge of vampire drain, and an intellect
bonus to make the cast reliable. Both branches resumed the revised policy
after the first action. On seed 71111, starting at 13/17 HP, both finished
five decisions at 13/17. After the forced attack, the bot retreated four
times. On seed 71112, starting at 18/18, both finished at 16/18. After
the forced evasion, the bot attacked four times. The manual choice made
no five-decision HP difference in these positions. A longer attempt on
71111 ended in readiness timeouts for both branches and supplies no
verified survival comparison.

| Seed | Retain drainer classification | Reassess after the observed effect |
| --- | --- | --- |
| 71009 (selected) | Acquired the amulet at a maximum depth of 23, died on the return at floor 19 after 13,799 decisions | Died on floor 20 without the amulet after 11,779 decisions |
| 71011 (fresh) | Exhausted disclosed routes on floor 10 after 5,492 decisions | Same |
| 71012 (fresh) | Died at a maximum depth of 13 after 3,812 decisions | Same |

On 71009 the experimental bot met a different vampire adjacent at 15 HP
and a reserve of −89. It chose cancellation, fainted, and died from drain
vitality before recording an applied cast against that vampire. The two
fresh pairs never used cancellation and matched throughout on decision
reason, action type and movement direction, tick, floor and HP.

A third run on 71009 stored observed cancellations throughout but acted
on them only while carrying the amulet. It matched the control through
decision 12,109. On decision 12,110, on floor 21 at 76/79 HP, it attacked
where the control retreated. Both obtained the amulet at maximum depth
23. The altered return reached floor 16, three floors closer to the exit,
before dying from melee after 13,811 decisions. Its final pre-death
reserve was −317. Its longest sequence of retreat and break-contact moves
was 82 decisions, compared with 1,391 for the control. This isolates a
return-trip improvement on the selected seed. Neither fresh pair exercised
the rule, so the regular policy retains its existing response.

### Time spent reaching search sites

Cohort reports retain the elapsed ticks by decision reason and now also
give the action type within each reason (`elapsed_ticks_by_reason_and_action`).
Both totals charge the interval until the next valid consecutive observation
to the earlier decision. This includes delays incurred during the interval.

On seed 71011 the `search` reason accounted for 149,006 ticks. Moving
toward search sites took 81,806 and using the Search ability took 67,200.
On floor 10 alone, 589 positioning moves took 60,412 ticks, and 492 Search
actions at 266 distinct cells took 49,200 ticks. All 492 searches resolved.
The bot stopped at 55/55 HP with a food reserve of 836. Its navigation
report still listed 180 overlooked boundary sites and one centaur at
distance two. The fallback for searching overlooked sites requires an
empty hostile list. A restored observation at the same tick showed a
shortbow, no arrows and no offered projectile attack.

Four private copies of the terminal position tested one action each.
Waiting, searching, moving toward the centaur and stepping away all
resolved in 100 ticks at 55/55 HP and reserve 835. Waiting and searching
left the centaur at distance two. Approaching brought it into contact.
After stepping east, away from the centaur, the bot had no visible
hostiles. In a full replay, a one-time evasion at that stop also chose
east. The bot then moved toward a search site and made one melee attack.
It again reported no route at 55/55 HP, with the centaur two cells away
and the same 180 overlooked sites. The intervention bought three more
decisions without completing another Search. The default keeps its
existing stopping behavior.

### Approaching a lone opponent when search stops

Two matched campaign trials gave the full-health bot one extra decision
when its ordinary policy reported no route. If a single visible opponent
was out of contact but a legal step across a trap-free cell brought it into
contact, the bot took the step. The ordinary policy handled the fight and
the rest of the campaign. Both seeds were selected from known stalls.
Each comparison used the control's archived policy sources and the same
server binary.

| Seed | Control | After one approach |
| --- | --- | --- |
| 71011 | Stopped on floor 10 at 55/55 HP after 5,492 decisions | Killed the centaur at 55/55 HP. Completed 395 more searches, then stopped on floor 10 after 6,557 decisions with a rattlesnake two cells away. |
| 71008 | Stopped on floor 14 at 57/57 HP after 9,097 decisions | Killed the troll, fell to 42 HP during the opening fight, and reached floor 15 after 9,520 more ticks. Died in melee on floor 17 after 11,156 decisions. |

A separate copy of the stopped game on 71011 reproduced the westward
approach and three melee attacks. In the full replay the centaur died
at tick 575,257. After the ensuing searches, the count of overlooked sites
fell from 180 to 11. The bot still knew the same 807 cells on floor 10.

A post-game audit located all 887 floor-10 search admissions between
matching arrival and departure positions in the saved movement history.
The saved geometry listed two locations originally generated as concealed
doors. The player's map and action history distinguish their states. The
bot opened one at tick 463,574, before the ordinary policy stopped at tick
574,941. Across the entire run it searched once from a cardinal neighbor
of the still-hidden door and three times beside the other location. Both
additional face searches after the approach were beside the already-open
passage. None of the 395 additional searches was directly beside the
still-hidden door. The player never entered the
region containing the down stair. This diagnostic used saved world geometry
only after the campaign; the experimental decisions used the player view.

Approaching can reopen a stopped campaign, with an observed combat cost
against the troll. This one-time intervention remains experimental.

### What the player could see at the missed door

In the archived player maps, an unknown square, an apparent wall, and an
open square were treated as three distinct observations. For each apparent
wall beside a known open cell, the audit compared its local neighborhood
with the missed door's neighborhood, allowing rotations and reflections.
The cells were compared within each region. Geometry from the save was
used only to label the actual door after the run.

| Seed and floor | Apparent wall cells beside known open terrain | Matching 3×3 neighborhood, including the door | Matching 5×5 neighborhood, including the door |
| --- | ---: | ---: | ---: |
| 71011, floor 10 | 353 | 223 | 28 |
| 71008, floor 14 | 349 | 232 | 125 |

Both missed doors appeared as part of a straight wall with unexplored
terrain behind it. Shape alone leaves many plausible search sites.
When a campaign exhausts its routes, its navigation report now includes
`boundary_walls_by_direct_searches`. For each count it gives the number
of reachable wall cells that the bot saw from a cardinal neighbor during
that many completed searches. The existing nearby-wall counter also
credits diagonal and more distant observations. Both use the original
search position when the receipt resolves.

### Revisiting a wall after one search

The trial changed a single decision in the outbound policy. When ordinary
search choices ran out, the up stair was known, the down stair was unknown,
and no hostile was visible, the bot could revisit a reachable square it
had searched exactly once. A candidate square had to border an apparent
wall with at least one unmapped cardinal neighbor. Each pair used the same
server build and starting seed.

| Seed | Control outcome | Trial outcome | Extra rule selections (searches / moves) |
| --- | --- | --- | ---: |
| 71011 | No disclosed route, floor 10, 5,492 actions | No disclosed route, floor 10, 5,467 actions | 17 / 27 |
| 71008 | No disclosed route, floor 14, 9,097 actions | No disclosed route, floor 14, 8,865 actions | 48 / 133 |
| 71013 (fresh) | Died on floor 18, 6,982 actions | No disclosed route, floor 14, 6,770 actions | 16 / 27 |

The rule changed where the bot spent actions on both stalled seeds. Neither
found the descent. On 71008 the action history shows two direct attempts
beside the missed door in each arm. A second attempt at a *standing square*
can still leave the same wall under-searched, since multiple squares can
border one wall. The new per-wall counts make that distinction measurable.

On the fresh seed the first 6,672 decisions matched on tick, floor, reason,
action type, direction, and health. At decision 6,673 the control moved
north to search while the trial searched in place. The control resumed
exploring and descended. The trial spent the rest of the campaign moving
to search sites and searching. This rule produced a worse outcome on the
only fresh seed tested, so the production policy keeps its original search
order. A future saved-position trial can replay this specific fork to test
whether a different choice of wall preserves the route to the stairs.

### The fourth search on floor 14

Before decision 6,673 on seed 71013, the bot had just searched its current
square. It had also searched the square immediately north three times, at
ticks 702,369, 702,469 and 702,569. The control returned north, searched
there a fourth time, and immediately issued its first open command for the
door. The trial never returned to that square. Its extra-search rule had
priority over the existing fallback that could revisit it.

The saved-position experiment reproduced this fork at tick 707,895 after
checking all 6,672 preceding decisions against the archived control on
tick, floor, health, reason, action type, direction and action ID where
present. Three private copies of the same position used the same server,
policy memory and player observation. Only their first action differed.
All branches ended before the 1,000-action horizon.

| First action | Outcome after resuming the ordinary policy | Actions from the saved position |
| --- | --- | ---: |
| Move north | Descended four times and died on floor 18 | 310 |
| Search in place | Exhausted routes on floor 14 with 444 nutrition reserve | 113 |
| Move north again (repeat control) | Same reported outcome, action counts and terminal tick as the first control | 310 |

Changing that one action sufficed to reproduce the lost descent on this
seed. Subsequent searches depend on what the bot observes and on the
game rolls after that action. The comparison does not distinguish those
mechanisms.

Seven archived campaigns (one per seed, 71007–71013) show how often a
resolved search was immediately followed by the first admitted open
command for a door from the same square. The audit matched the search
receipt to the next decision and counted prior resolved searches by floor
and standing square. The traces come from successive policy versions.

| Completed search number at the square | Searches | Immediately followed by first door opening command |
| ---: | ---: | ---: |
| 1 | 1,197 | 16 |
| 2 | 521 | 5 |
| 3 | 317 | 2 |
| 4 | 103 | 3 |
| 5 | 7 | 1 |

Four of the 27 openings followed a fourth or fifth search. The table
counts only immediate openings and the bot chose the sites itself, so it
cannot estimate the chance that another search at an arbitrary wall will
reveal a door.

The `search-pairs` study mode accepts an exact game tick from a decision
trace. It captures a quiet search move and compares taking that step with
searching in place once. Both branches then use the ordinary policy.
The same `--at-tick` option selects a later potion or food decision in
those studies. An ineligible tick produces an empty pair list. The
`revisit` mode reads the selected tick from the saved manifest.

```powershell
$runRoot = (New-Item -ItemType Directory -Force .local).FullName
python scripts/rogue_position_study.py search-pairs 71013 --at-tick 707895 --budget 7000 --horizon 1000 --server target/debug/tor-server.exe --output "$runRoot/search-71013"
```

## Tracking the dungeon floor after a trapdoor fall

The bundled Rogue scenario discloses the current floor as `Dungeon Level N`.
Counting only stair crossings lost a floor on every trapdoor fall. That put
observations from different floors into the same map and could hide a
remembered route on the way back. The bot now reads the displayed number
before updating its map. Scenarios with other level names keep the existing
stair-based estimate.

Fresh Windows campaigns used a 50,000-action budget, the same server with
the airborne Amulet placement fix, and the same native bot binding. Both
policies took the Amulet on seed 4104 on action 10,012. At tick 1,149,535,
the original policy explored west and fell through a trapdoor. The revised
policy recognized its map of floor 26 and moved north toward the upstairs.
It escaped on action 12,532 at tick 1,333,485. A fresh player connection
confirmed victory with the Amulet in inventory.
The original bot kept climbing the same stair and falling back to the same
landing. The comparison stopped on its twentieth visit to that landing,
after 13,858 actions. It still held the Amulet and estimated its floor as −5.

On seed 4105 the first missed floor change was on action 2,640. On seed
5101 it was on action 3,841. Both policies died in melee on each seed, at
the same tick (423,502 and 791,193 respectively). The corrected deepest
floors were 14 and 17. Both policies followed the same path on those two seeds.

## Searching a deep floor with no known stairs

On seed 5101 an experimental recovery policy stopped at tick 703,189 on
floor 17 with 65 of 67 HP, 867 nutrition reserve, and no visible hostiles.
It knew neither stair. It had searched 94 times across the floor, but
32 of the 72 reachable boundary walls had received just one direct search.
A failed search leaves a concealed door looking like an ordinary wall.

The bot already retried wall searches after exhausting other routes on a
landing with known upstairs. It now does the same on deeper floors reached
without discovering a stair. The ordinary search budget still applies to
a starting floor with no stairs. In a sealed four-wall process fixture on
floor 17, the bot increased its search attempts from three to six and then
stopped. The fixture checks that retries stay bounded even when no exit exists.

A separate server fixture puts a concealed door in one of the four walls.
On fixture seed 50, the original bot stopped after three searches. With the
deep-floor retry it revealed the door on search four, then spent six more
turns searching because three walls and a doorway looked like a corridor
end. Dead-end searches now yield to an unexplored closed doorway. The bot
opened the door on its next action and left the landing. A door it has
already passed through still permits the usual corridor-end search.

The return leg had a separate early stop. An Amulet carrier on the same
sealed landing gave up after three failed searches while its upstairs was
still hidden. The retry now checks for the staircase needed for the current
leg. With the upstairs behind the door, the carrier found it and ascended.

## Keeping distance while exploring under pursuit

At tick 791,061 on floor 17 of seed 5101, the bot had 14 of 67 HP. A troll
was two squares away and neither staircase was known. The bot moved southeast
to explore beyond a corner. South was also open and kept the troll two squares
away. Its previous attacks had already shown it could deal lethal damage.

A replay restored the journal immediately before the southeast move and
matched the original player observation, including disclosed charts. Each
branch changed just that first action and then followed the same policy with
memory initialized at the restored turn. Each had a 60-action budget.

| First action | Outcome | Final tick | HP |
| --- | --- | ---: | ---: |
| Southeast | Died after one action | 791,193 | 0 |
| South | Survived 60 actions | 797,103 | 22 |
| Wait | Survived 60 actions | 797,145 | 9 |

The southeast branch reproduced the original death tick. The comparison
measures the immediate encounter. The alternatives still need full campaigns
to measure their effect on reaching the Amulet and escaping.

Two fresh seed 5101 campaigns used the same updated server and the same
stair-retreat rule. On action 4,342 the bot without the exploration change
moved northeast on floor 14, then died there on action 4,361. The revised
bot moved west on that turn, reached floor 19, and died back on floor 18
after 6,154 actions at tick 645,866. It never acquired the Amulet or used
a confusion scroll. This is a depth gain on one seed.

At tick 645,655 its only legal move was south, out of contact with a black
unicorn. That move exposed a troll. At the following decision the bot had
16 of 59 HP. Four matched branches tested equipping a mace, striking,
reading an unknown scroll, and stepping north. All four died within five
actions. The equipment and strike branches reproduced the campaign death
tick. These outcomes shifted the investigation to the approach to the corner.

## Preparing an identified scroll of monster confusion

In a seed 4105 stair-retreat trial, the bot carried an identified scroll of
monster confusion throughout its final encounter with a black unicorn on
floor 19. A replay compared three actions at tick 591,357, while the bot
still had 55 of 55 HP and no visible hostile. Each branch restored the
same public observation and used the same policy initialized at that turn.

| First action | Outcome within 40 actions | Final tick | HP |
| --- | --- | ---: | ---: |
| Move northeast as in the campaign | Died after 10 actions | 592,169 | 0 |
| Wait | Died after 12 actions | 592,201 | 0 |
| Read the known scroll | Survived 40 actions | 594,917 | 8 |

The original full campaign died at tick 592,483. Its bot remembered a
route to the upstairs. In a separate replay from later in the fight,
cancelling the interrupted attack at 12 HP and resuming it both ended
in death within 12 actions. These comparisons motivated preparing a known
scroll during quiet turns. A second read would replace the first charge.

## Bow range during exploration

The bundled shortbow discloses a short range of 16 cells. The bot limited
its projectile queries to eight cells even with that bow equipped and arrows
in inventory. In a clear 12-cell server encounter it moved toward a wraith
with its bow already drawn. Using the equipped launcher's disclosed short
range let it fire from its starting square. The server admitted the shot
and consumed one arrow. The policy retains its existing query limit when
there is no disclosed launcher range and its four-cell limit for throws.

A distant sighting can also trigger a weapon change. On seed 5101 at tick
624,413 the bot put away a mace after seeing a troll below the landing
at a reported distance of 19. Replaying that decision with a wait instead
of a weapon change gave the same death tick in both branches with newly
initialized map memory. That comparison provides no survival advantage
for suppressing the switch.

### A visible body can block a route to supplies

On seed 4105, the bot repeatedly walked between two adjacent squares on
floor 15 for 3,300 ticks. Restoring the public observations at ticks
694,086, 694,186 and 694,286 reproduced the west, east, west supply
decisions. Each observation placed an unnamed body on the scroll of
identify scroll. The simulation discloses an invisible creature as an
anonymous contact when the observer senses its position. The router
checked bodies on its first step but then searched through the occupied
square when considering a longer route.

The route search now uses disclosed bodies throughout the current route,
including diagonal corners. Replaying those three observations switched
all three decisions to exploration. A live two-client check moved a guard
off a pile, then verified that the bot could immediately route to the pile
and step onto it. The floor map retains no occupancy after the current turn.

The original campaign reached floor 21 and stopped after 10,608 actions
with a client observation error. Its final trace includes a retreat upstairs
at tick 1,107,793. This run provides no terminal gameplay outcome.

A paired native replay started both bots at tick 694,286 with the same
save and fresh policy memory. Across the next 40 actions the prior router
visited 8 distinct squares and spent 34 actions seeking supplies. The
revised router visited 36 distinct squares and spent 3 actions seeking
supplies. Both made two pickups and ended at 54/54 HP.

### Searching for the floor 15 exit on seed 4106

A fresh campaign reached floor 17 in 5,784 actions and died of starvation
at tick 655,888. Floor 15 alone took 2,562 decisions. The bot mapped 816
cells by tick 415,039 and saw no additional cell until tick 616,688.
It submitted 445 searches before searching the square that disclosed the
door at tick 616,088. It had visited that square three times during early
exploration. It opened the door on the next decision, found the exit and
arrived on floor 16 with a nutrition reserve of -510. This run used the
earlier frozen policy. It provides a case for comparing how different
search policies distribute their attempts before food runs out.

Restoring the first visit at tick 350,870 showed three open corridor
branches and a wall to the east, with walls in all four diagonal cells.
Three searches revealed the same door at tick 351,170. The exploring bot
now spends up to the ordinary wall-search allowance at this geometry when
it lacks the desired stair. After opening a door to explore, it gives the
unvisited doorway priority on its next exploration decision if the step
is clear of known traps, danger and visible hostiles.

A second native replay compared three policies at tick 350,970, after the
first search. Each started with the same save, one recorded search and
fresh map memory. The old policy stayed on floor 15 for all 100 actions.
Searching the junction revealed and opened the door, but the bot walked
west and also stayed on floor 15 for 100 actions. Searching and following
through the doorway led to the descent on action 19, at tick 352,937.

### Griffin encounter on the seed 4104 rerun

A fresh run with the frozen stair-retreat and exploration policy reached
floor 25 and died after 10,214 actions at tick 1,085,449. The earlier
12,532-action victory used a different server build. At tick 1,084,949
the only walkable directions were east and west, each toward a griffin
two cells away. In separate restores, the original west move, going east,
waiting and drinking the unidentified potion all led to death within
six ordinary turns. At the earlier quiet recovery turn at tick 1,082,949,
trying the carried chain mail also produced the same death tick as keeping
the leather armor. Neither experiment supports changing armor selection or
making a last-turn potion gamble on this evidence.

On held-out seed 4107, the remote-main control died on floor 2 after 298
actions, and the committed candidate reached floor 9 and died after 4,475
actions. Both used the same server. The candidate spent 350 first-floor
actions moving toward remembered arrows and collected none on that floor.

### Recovering spent arrows after a guard interrupts

On seed 4107 a shortbow user with no ammunition walked toward three
different remembered piles. The same bat came back into view at ticks
15,560, 17,560 and 20,460. Each encounter interrupted a trip. Remembering
only the last guarded pile allowed another long trip to the same fight.
While a guarded arrow pile is still remembered on the floor, ordinary
arrow recovery now considers alternatives within six route steps. A
quiet close sighting of the pile or the guard's death can clear the warning.

In a 1,200-action replay of the original format-83 campaign and frozen
policy, changing the recovery rule took first-floor recovery moves from
350 to 29 and food reserve on departure from 408 to 1,008. At the action
limit the original policy was on floor 3 and the revised policy on floor 6.
A separate pair of checks used the later bot policy (`0155b6c6`) on
server main `fc77f1c3`. At 1,200 actions, both arms were on floor 5 on
4107 and floor 6 on independent seed 4110. On those starts the change
gave no measurable advantage. Victory rate remains unmeasured.

### Searching for an exit after a stairless arrival

A paired navigation study used seeds 1–24, a 20-action budget, and the
production discovery rules. The fixture starts the player in a pocket with
one concealed door (DC 15) and places the downstairs beyond it. The
baseline at `7ea3bfea` descended on 19 seeds. Allowing the bounded wall
retry without a known entrance stair and exploring a newly disclosed
doorway before searching again raised that count to 21. On the 19 shared
successes, the median number of actions through descent fell from 11 to 5.

On seeds 17 and 20 the baseline stopped after three unsuccessful searches.
The revised policy descended in eight actions on both. The process
regression plays seed 20 from a fresh start through the normal bot CLI.

### General-solver refinement and held-out 71001–71020 qualification

Several validated behaviors and Python binding disclosures were folded into the
production player and `tor_client_bot` client on branch
`rogue-o-matic-general-solver` (branched from `70cfbf2a`), without modifying
`tor-server`, `tor-protocol`, or `scenarios/rogue/`:

- **Bindings:** Added `Result.save_behind`, `Item.nutrition_rate_delta`,
  `Item.equipment_bonus`, `Turn.supported_charts`, `RememberedCell.lit`, and
  adaptive decision polling in `Session.wait_for_decision` (complementing
  `SaveBackoff` in `scripts/rogue_runner.py`).
- **Navigation, search & fall handling:** Folded `FallExplorer` hole tracking
  and `MappingChart` secret-door alignment into `Adventurer` / `SearchHistory`;
  ranked search sites on trap-avoiding graph distances to prevent trap-detour
  oscillation; prioritized charted entrances, dead ends, under-searched walls,
  and room walls over corridor sides; and added bounded search escalation
  (`wall_limit` 9, 12, 16 plus `teleportation`) when food remains and an exit
  is missing.
- **Equipment, loot & food:** Added quiet high-tier melee weapon trials
  (`long-sword`, `two-handed-sword`) with `pending_melee_upgrade` to prevent
  shortbow swap traps; expanded non-downstairs pickup ranges (`nearby: 6`,
  `supplies: 10`) and shuriken/sword supply routing; added food-buffer gating
  with hysteresis for high-drain rings (`ring-regeneration`, 2x and 1.33x
  drain rings) and rejected non-positive `equipment_bonus` rings; added
  `food_guards` and `ChartKind.FOOD` (`food-detection`) provisioning.
- **Combat, retreat & survival:** Added `hostile_cells_until` avoidance across
  search/recovery/stairs/exploration, `stair_bounces` and relaxed
  `should_fight_blocking_threat` to break guarded-landing bounce loops,
  `continue_retreat_to_stairs` across brief sight breaks, cardinal-first and
  dead-end-avoiding retreat steps, lethal `break_contact` sidestep filtering
  (falling through to `try_desperate_wand` / scrolls / potions / melee),
  concrete non-melee checks in `should_cancel_paused`, and tactical use of
  `hold-monster`, `scare-monster`, `wand-drain-life`, and broader `haste`.

All automated suites pass on the frozen candidate: `test_bot_api.py` (60/60),
`test_rogue_o_matic*.py` (639/639, including 12 new tests in `RogueOMaticPolicyTests`),
`test_rogue_bot_process.py` (167/167 live process tests), `test_documentation.py`
(20/20), and `ruff check`.

On the 12-seed development baseline (`42, 47, 49, 4104–4107, 5101–5102, 71052,
71053, 71073`) against the same release server (`server_sha256`
`4e9f1c1d5db7`, `scenario_manifest_sha256` `7483a1c2e2c2`,
`scenario_rules_sha256` `94f7329f136e`), `main` achieved 1/12 victories
(`71052`; 10 deaths, 1 `no_disclosed_route` on `4104` floor 5). During
development iteration the revised policy achieved victories on `71052`, `4106`,
and `4104`, Amulet retrieval on `5101`, and deeper runs across the cohort.

Running the frozen candidate once across all 20 held-out qualification seeds
`71001–71020` (20,000-action budget, 900s timeout per seed, release server
`4e9f1c1d5db7`) produced zero timeouts, zero `save_behind` aborts, and zero
client errors:

| Metric | Held-out 71001–71020 |
| --- | --- |
| Completed runs | 20 / 20 |
| Independently verified victories | 3 / 20 (`71001`, `71007`, `71015`) |
| Amulets acquired | 3 / 20 (3/3 converted to full ascents) |
| Max depth (min / median / mean / max) | 3 / 18.0 / 16.4 / 26 |
| Reached floor 14+ / 18+ / 20+ | 13 / 12 / 8 of 20 |
| Terminal outcomes | 3 `victory`, 16 `death`, 1 `no_disclosed_route` (`71005` F9) |
| Death causes | 13 `basic_melee`, 1 `rogue.drain_vitality`, 1 `measured_cut`, 1 `rogue.venomous_bite` |

All three victories finished at full Health (`71001`: 89/89 HP in 15,659
actions; `71007`: 99/99 HP in 10,800 actions; `71015`: 95/95 HP in 10,533
actions). Nine of the 16 deaths occurred on floors 18–23 with 561–1,557 food
reserve remaining against multi-strike melee opponents or Vitality drain, and
three floor 7–10 deaths (`71009`, `71016`, `71018`) included `rogue.faint` in
final combat events after extended secret-door searches. Reaching the 16/20
parity target remains open and points to deep-floor melee lethality (earlier
armor/weapon upgrades and proactive disengagement before lethal multi-strike
contact) and lower search food cost on stubborn mid-dungeon secret doors.


## V2 solver changes (development seeds 71001–71020)

This revision changes the Python bot and bindings only; `tor-server`,
`tor-protocol` and `scenarios/rogue` are untouched. Seeds 81001–81020 were not
run, so **fresh qualification is still pending** and nothing here is a
qualified result.

Changes:

- Bindings: `Drop(item, quantity)`, relative 2D `FloorMap.coordinates`,
  `wall_faces_unmapped`, public `passages`, and tick-weighted Dijkstra routing
  (10 cardinal, 14 diagonal).
- Search: `SearchCoverage` now matches the simulation (`search_adjacent_guises`):
  dark searches reach cardinal-adjacent walls, plus diagonals only when both
  cardinal neighbours are open; lit walls are credited to distance 3. This cut
  seed 71001 floor 4 from 653 searches to 39. Sites no longer get a free first
  search of an over-budget wall, and perimeter walls with no direct search are
  swept first.
- Retreat: a Voronoi escape planner (enemy arrival times versus ours), cardinal
  steps preferred when a pursuer is within three cells, and unseen attackers
  are escaped via safe stairs first.
- Combat: species threat priors, Aquator rust threat handling (protect-armor,
  cancellation, avoidance), ranged teleport-away, no melee magic-missile zaps,
  and unknown-item gambles only when injured or at 25 HP or less.
- Gear and wands: curse-curing armor reads, armor trial gambles when naked or in
  poor armor, wand charge trials, and identification that favours worn gear.

Development-seed results (best revision per seed; some seeds have not been run
on the final code): victories remain 3 / 20 (`71001`, `71007`, `71015`). Most
non-winners now die about five floors deeper than the earlier baseline
(for example 71005 F9 to F17, 71008 F4 to F10, 71018 F9 to F17), though some
regressed (71009 F10 to F4, 71011 F23 to F17-F20). Seeds 71006 and 71020 were
not rerun.

Findings:

- Every victory reached level 11 or higher (89–99 max HP, 150-tick recovery
  period). Every floor 17–23 death had 44–77 max HP and slower recovery,
  usually with food to spare. Growth is XP-only, so survival to depth is the
  lever.
- Deliberate XP farming (full-floor farming, and a hit-dice pacing curve)
  caused starvation or walked into Phantoms and was removed.
- Aquators strip worn armor and left several bots naked by floor 15.
- Open issues: Rattlesnake bursts on floor 4, deaths to two three-strike foes
  on deep floors, and level-drain handling.

## Footwork, floor plans and the corner rule (fresh seeds 82001–82040)

This revision changes the Python policy and client only. The previous policy and
client from `7759d323` and the revised pair played the same 40 seeds against the
same release server. None of these seeds was used during development. Seeds
81001–81020 remain unplayed.

| | Previous | Revised |
| --- | --- | --- |
| Victories | 1 | 6 |
| Reached the Amulet | 2 | 6 |
| Mean deepest floor | 15.5 | 20.4 |
| Median deepest floor | 17 | 20 |
| Ticks per floor | 44,800 | 34,000 |

The paired difference in deepest floor averages 4.9 with a standard error of
1.1. The revised bot went deeper on 26 seeds and less deep on six. Its lead in
victories is less certain: no seed was won by both, so the split is six to one.
One revised game (82030) ended with a readiness timeout on floor 15 while the
player had full Health. The clock advanced 12 ticks into a started swing and
stopped. A second game on that seed did not repeat it. This resembles the
earlier readiness timeouts recorded above, whose cause is still open. It counts
as floor 15 in the table.

What changed:

- **Corner rule.** The client required both sides of a diagonal to be clear. The
  server requires one, for steps and for level melee. The old client missed
  shortcuts and expected safety behind corners that gave none.
- **Footwork.** [The planner](../../scripts/rogue_tactics.py) searches short
  sequences of steps, waits and swings against foes near contact. Every melee
  weapon has the same base timing, so at Speed 2 the player swings in 72 ticks
  and steps in 100. A foe that has to follow must step before it can swing.
  Retreating one square and striking on its arrival lets the player hit
  Speed 0 and 1 monsters almost for free. Against Speed 2 the two blows tie, and
  recorded games showed the foe winning about two thirds of those ties. At
  Speed 3 the foe strikes first. The ring of dexterity adds Speed and breaks the
  Speed 2 tie, so it now ranks first.
- **Floor plan.** [The layout model](../../scripts/rogue_layout.py) uses the
  published three-by-three grid of rooms to find which slots can still hold the
  missing staircase. Exploration prefers frontiers near them, and searches start
  with walls that face them. In recorded games all 33 hidden doors found in room
  walls lay in the walls this predicts.
- **Species table.** Seven monsters had the wrong Speed: bat, kestrel,
  rattlesnake, quagga, black unicorn, nymph and leprechaun.
- **Refused steps.** An unseen body can make the server refuse a step. The bot
  now avoids that square for a while and replans. Previously the run ended.
- **Food scouting is off by default.** It found about one portion per 161,000
  ticks, against 114,000 for ordinary exploration.

The step-and-strike result is also a balance observation about the scenario. A
player who always gives ground takes almost no damage from slow monsters.

Still open: fights with several foes below floor 20, damage from invisible
phantoms, healing while in contact with a heavy hitter, and choosing a melee
weapon before a pursuer arrives.

## Whole floors, unseen bodies and a server freeze (fresh seeds 83001–83020)

The bot now finishes mapping floors 1–14 before descending. Footwork makes the
monsters there cheap to fight, and the levels gained help against later ones. It
stops when Health is below 70%, when fewer than 700 units of nutrition remain,
or after 12,000 ticks without a new square. Each other change below came from a
recorded game in which the bot was stuck:

- **Unseen bodies.** The server discloses a body felt in the next square but not
  seen, with neither name nor attitude, so the bot never counted it as hostile.
  In one game such a body held the only exit for about 370,000 ticks. A player
  with at least 60% Health now strikes it. It first uses a ring or potion that
  would reveal it.
- **Pacing after supplies.** An item that drops out of view at each turn could
  draw the player back and forth until food ran out. The bot now leaves supplies
  alone for 5,000 ticks once it paces.
- **Refused steps.** Right after an impact the server can refuse every
  direction. The bot now waits after two refusals and carries on.

The committed bot and this revision played the same 20 new seeds against the
same release server, which included the freeze fix below. Neither set was used
during development.

| | Committed | Revised |
| --- | --- | --- |
| Victories | 3 | 7 |
| Reached the Amulet | 4 | 9 |
| Mean deepest floor | 19.7 | 22.1 |
| Median deepest floor | 20 | 25 |
| Ticks per floor | 34,200 | 50,200 |

This supports the change without settling it. The paired difference in deepest
floor averages 2.4 with a standard error of 1.9. The revised bot went deeper on
11 seeds and less deep on four. The development seeds 82001–82040 pointed the
same way. After these games the bot learned to reveal an attacker before
striking it, so the table describes the revision without that step. No game in
either set ended in a timeout or a refused step.

The earlier readiness timeouts on seeds 82008 and 82026 were a server defect. A
[wanderer born without Health](server-bugs.md#a-wanderer-born-without-health-froze-the-clock)
froze the clock, and the fixed server plays on from both saves. The stop on
82030 was not saved. It looks the same from the outside, but its cause is not
confirmed.

Still open: black unicorns and griffins on floors 15–25, and long flights from
foes the player cannot outrun.

## Healing on the run and choosing where to search (seeds 84001–84020)

Two larger changes came from the 13 deaths on seeds 83001–83020. Three fixes
came from recorded games in which the bot was stuck.

- **Healing on the run.** A pursuer about as fast as the player rarely lands a
  blow while the player keeps walking. A badly hurt player now circles until it
  is back to 90% Health. It does so only while food lasts, and only on a loop
  that costs little Health.
- **Choosing where to search.** In a lit room one search covers every wall in
  view, with better odds for nearer walls. In the dark it covers only the walls
  beside the player. The bot now [scores each square](../../scripts/rogue_search.py)
  by its chance of finding a door for the time needed to reach it, and lowers the
  odds of walls that earlier searches covered.
- **Sealed off from known stairs.** A teleport scroll can move the player behind
  a hidden door after it has found the stairs. The bot treated the stairs as
  found and gave up its thorough searches. It now checks that it can reach them.
- **Pacing without searching.** The last-resort search walked back and forth
  across the known floor without ever searching. It now searches after each walk.
- **Uneven sampling of floor positions.** The layout model checks about a dozen
  of the positions the floor could have, taken at a fixed step. For a
  full-height room those could all share one row, which ruled out doors on one side. Two
  recorded games searched 103 and 197 times before finding such a door.

The merged bot (`c46725ea`) and this revision, without the sampling fix, played
the same 20 seeds. None had been used during development.

| | Merged | Revised |
| --- | --- | --- |
| Victories | 8 | 10 |
| Reached the Amulet | 8 | 11 |
| Mean deepest floor | 21.9 | 22.4 |
| Median deepest floor | 23.5 | 26 |
| Search ticks per floor | 5,200 | 4,700 |
| Games ended by giving up | 1 | 0 |

This does not show that the revision wins more often. The paired difference in
deepest floor averages 0.5 with a standard error of 1.0. Replays of one seed also
diverge from the first action, so pairing removes little of the variation. The
stuck games are the firmer evidence, because each has a known cause and a test.

With the sampling fix the bot played the same seeds again. It also won 10 and
averaged floor 22.4, with search down to 3,900 ticks per floor. Two games
starved instead of four. These seeds had been examined by then, so this run
checks for harm and is not a fresh comparison.

Still open: starvation, which ended four of the ten losing games in the table.
Two of those had spent more than 260,000 ticks searching a single floor. Even
with the sampling fix one floor took 237,000. Black unicorns also remain deadly
on floors 17 and below.

## Cheaper exploration and a persistent search

Exploration is the largest use of food. On floors 1–14 it takes about 64% of all
ticks, and 44% of those ticks revealed no new square. Real games vary too much to
judge small changes to it, so these were measured on generated floors without
monsters. A local simulator copied the shipped room, corridor, lighting and
hidden-door rules, and its exploration cost at depth 10 (53,000 ticks) was close
to recorded games (about 50,000). It has no monsters, items, traps or mazes.

- **Hidden doors lie on middle lines.** The generator joins the centres of
  neighbouring rooms, so a doorway lies on a room's own middle row or column, or
  on its neighbour's where the corridor turns inside the room. The bot now
  weights walls that way. On 124 recorded hidden doors the true one ranked in
  the top six 90 times, up from 72.
- **Rooms the player cannot reach** count as new places for a door to lead.
- **Unreachable search sites are set aside.** A site that takes over 120 steps
  to approach without a search is skipped for a while.
- **Leftovers first once the stairs are known.** The bot chose edges near rooms
  that might hold the stairs even after it had found them. It now takes the
  closest edges, preferring wide views and small remnants that would be costly
  to come back for.
- **Persistent search.** After the likely walls failed, the bot fell back on
  sweeps that ignored what it knew. It now keeps the same ranking and gives every
  other wall a small chance, so bad luck at the right wall sends it back there.

| Generated floors | Before | After |
| --- | --- | --- |
| Exploration, depth 5 (80 floors) | 39,600 | 37,100 |
| Exploration, depth 12 (80 floors) | 53,000 | 49,400 |
| Search, depth 12 (80 floors) | 9,400 | 4,200 |
| Search, depth 18 (160 floors) | 2,500 | 2,500 |

Values are mean ticks per floor. The search gain at depth 12 comes from one floor
that fell from 550,000 ticks to 136,000. The other floors did not change, so it
says little about the average. The exploration floors were not used for tuning.

This revision and the merged bot (`c46725ea`) then played seeds 86001–86020,
which had not been used before.

| | Merged | Revised |
| --- | --- | --- |
| Victories | 6 | 9 |
| Reached the Amulet | 7 | 11 |
| Mean deepest floor | 21.9 | 23.3 |
| Median deepest floor | 24 | 26 |
| Search ticks per floor | 6,100 | 3,500 |
| Exploration ticks per floor, floors 1–14 | 35,900 | 34,000 |
| Floors with over 40,000 search ticks | 12 | 5 |
| Games starved | 5 | 3 |

Long searches are clearly rarer. The other differences are not conclusive: the
paired gain in deepest floor averages 1.5 with a standard error of 1.1. On seeds
85001–85020 the version with the middle-line model won 7 games and the version
before it won 9, which is just as compatible with no change.

- **Doors at corridor bends.** Both bots starved on floor 8 of seed 86017 after
  about 300,000 ticks of searching. A replay recorded the map. The stairs were in
  a room whose only door was hidden at a corridor bend. Two corridors meet there
  on the way in, and with the door hidden the bend looks like the junction an
  omitted room leaves. The model gave bends no chance at all. A bend in a slot
  with no known room now counts as a place to search. About 3% of generated
  floors hide the stairs this way.
- **Doors beside a staircase.** In the dark a hidden door can be felt only from
  the square next to it. The site ranking never offered staircase squares, so a
  door beside the stairs could not be found by it. One generated floor went
  unsolved for 567,000 ticks for this reason. Staircase squares now count.

On 400 generated floors with the stairs behind a hidden door, these two fixes
changed mean search time from 9,500 to 9,100 ticks. That is a small gain on
average. Their purpose is to remove floors that could never be solved. The games
in the table above were played before both fixes.

### Food reserve and black unicorns (seeds 87001–87020)

The bot stops mapping whole floors once its food falls below 700. Raising that to
1,000 did not help. On 20 new seeds it won 9 games instead of 10, starved in 3
instead of 2, and averaged floor 21.6 instead of 22.8. The paired difference is
1.1 floors with a standard error of 0.9. The limit stays at 700.

The unchanged setting is the current bot with both search fixes, so its 10
victories in 20 games are also its result on seeds it had not seen.

Black unicorns appear in about half of the late deaths, but rarely kill alone. In
80 recorded games the bot met one 334 times. It died in 3 of 231 encounters with
no other monster in view, and in 13 of 103 with company. The open problem is a
fight against two strong monsters, often after a long run has drawn in the second.

### Two strong monsters (seeds 88001–88020)

- **Pinned between two foes.** With a strong monster on each side in a corridor
  the planner refuses the fight and no route leads out. A later rule then struck
  back and kept unknown wands and scrolls until Health was nearly gone. The bot
  now uses them, and any known teleport scroll, while it is still healthy. This
  position was reproduced in a test. Recorded games do not store positions, so
  how many deaths it explains is unknown.

On 20 new seeds the version with this change won 8 games and the one before it
won 6, which is no evidence either way. The bot used magic nine times above half
Health with two foes in contact and lived each time, against once before. Deaths
in fights with two strong monsters did not fall: 8 in 104, against 8 in 111.

- **Turning on a lone pursuer: tried and removed.** Those deaths often began as a
  run from one black unicorn at full Health. In 120 games the bot met a lone one
  386 times while healthy. It died in none of the 250 meetings without a run, and
  in 14 of the 51 with more than 20 steps of running. A trial made the bot turn
  after 8 steps instead of 40. On seeds 89001–89020 the long runs disappeared, but
  it died in 4 of 56 such meetings against 5 of 66, won 6 games against 7, and
  averaged 2.2 floors less with a standard error of 1.8. Long runs seem to mark
  hard fights more than they cause deaths.

### Turning back from unexplored ground

One game on seed 89013 starved on floor 2. It had two unexplored edges left, one
beside an ice monster. On seeing the monster the bot set off for the other edge.
The warning lapsed after 1,200 ticks, before it arrived, and the nearer edge drew
it back. It repeated this for 250,000 ticks. The bot now remembers dangerous
squares until its map grows. A replay of that seed finished floor 2 in 59,000
ticks and went on to win, though replays of one seed do not repeat exactly.

### Planning whole visits to search sites

Most search time went to walking between likely sites, not to the fallback. The
ranking divided the chance of one search by the time to walk there and search
once, which undervalued distant sites and sent the player back and forth. It now
scores the best visit of one to three searches.

| Generated floors with hidden-door stairs | Before | After |
| --- | --- | --- |
| Depth 18 (300 floors), mean search ticks | 11,700 | 8,300 |
| Depth 18, floors over 40,000 ticks | 25 | 14 |
| Depth 8 (150 floors), mean search ticks | 11,200 | 10,600 |
| Depth 8, floors over 40,000 ticks | 11 | 12 |

These floors were not used to choose the setting. The gain is clear at depth 18
and absent at depth 8. Allowing six searches did no better than three. Lowering
the small chance given to every other wall made no useful difference.

### Trial on seeds 90001–90020, and pacing without progress

The branch bot, before the changes below, won 11 of 20 games against 6 for the
bot on `main`. It reached the Amulet 11 times against 8, and averaged 20.6 floors
against 19.1. Four games starved in each arm. Twenty games cannot rule out chance.

Two of the branch bot's losses were pacing loops:

- On floor 8 one unexplored edge lay past a sleeping ice monster and a crowded
  room. Exploring stepped into view of them, searching stepped back out, and this
  repeated for 760,000 ticks.
- On floor 2 a snake 14 squares away turned the player back from a search site.
  The warning lapsed after 1,200 ticks and drew it back again, for 380,000 ticks.

The bot now does three things differently:

- A foe eight or more squares away does not interrupt a walk to a search site.
- Search sites near a recent danger wait until another place has been searched,
  if there is one.
- After setting out across a danger five times from one square without finding new
  ground, exploration leaves that edge alone for 20,000 ticks.

Replays of both seeds passed those floors without a long loop. Replays of one seed
do not repeat exactly.

### Trial on seeds 91001–91020, and lasting warnings

With the pacing changes the branch bot won 8 games against 5 for `main`, reached
the Amulet 9 times against 8, and starved 4 times against 9. The average floor was
20.4 against 20.7. Over seeds 86001–86020, 90001–90020 and 91001–91020 the branch
won 28 of 60 games against 17 of 60. All of these games used the monsters from
before the Hit Dice rebuild.

One game still paced for 212,000 ticks, between an arrow pile and an ice monster
beside it. Another starved on floor 1 because each glimpse of a distant bat or
snake changed which search site looked best. Two further changes address them:

- A warning about a square doubles in length, from 1,200 ticks up to 38,400, each
  time the same square earns it again.
- The player keeps to a chosen search site until it has searched there, unless a
  foe comes within eight squares or the map grows.

### Monsters rebuilt from Hit Dice

`main` then rebuilt every species, and the branch now includes that change. All
win rates above predate it and do not carry over. Under the planner's model with
three points of armor:

- Species no longer attack more slowly than the player. Stepping away between
  blows gains nothing, and a fight costs about one foe attack per swing.
- Beating a black unicorn from full Health costs about 66 Health, a vampire 70, a
  griffin 103 and a dragon 126.
- Trolls, vampires, medusas, griffins and dragons still cannot strike a player who
  keeps walking. Unicorns, phantoms, wraiths, xerocs, yetis, centaurs and
  jabberwocks can.

The first trials on these monsters were far worse than before. On seeds
92001–92020 neither the branch bot nor the one on `main` won a game or reached the
Amulet, and both averaged 4.8 floors. Most games ended by floor 6. Half the Health
lost on floors 1–5 went on ordinary exchanges of blows. Much of the rest was
avoidable, and two changes came from it:

- **Standing against a faster foe.** Kestrels, rattlesnakes and bats outpace the
  player and strike it as it runs. By a simple exact model, a new character with 5
  Health still beats an unhurt kestrel 60% of the time. The bot now fights on when
  a foe strikes a walking player anyway, no exit is close, and the expected cost of
  winning is under 1.5 times its Health. It no longer cancels its own blow there.
- **Swapping weapons sooner.** All the Health lost while changing weapons was lost
  to foes one or two squares away when the change began. The bot now puts its bow
  away when a closing foe is four squares off, and draws it only at eight.

| Forty games, seeds 92001–92040 | Mean floor | Reached floor 12 | Dead by floor 3 |
| --- | --- | --- | --- |
| Standing only | 5.7 ± 0.7 | 4 | 18 |
| Standing and earlier swaps | 7.5 ± 1.0 | 10 | 15 |
| Both, and riskier fights at low level | 5.7 ± 0.7 | 6 | 19 |

The last idea accepted fights costing up to 0.9 of Health instead of 0.5 while
recovery is slow. It did not help and was dropped. No game reached the Amulet.

### Ideas that did not beat the committed policy

Each idea below was tried on seeds 92001–92080 against the same 80 seeds played
by the committed policy.

| Eighty games each | Mean floor | Dead by floor 3 | Reached floor 12 | Wins |
| --- | --- | --- | --- | --- |
| Committed policy | 8.0 | 22 | 20 | 0 |
| Keep a mace in hand on every floor, not the bow | 7.8 | 25 | 17 | 3 |
| Mace in hand, and exact odds for both sides | 7.0 ± 0.7 | 32 | 16 | 1 |
| Exact odds, no charge for a drain with no Strength left, and run from a faster foe only for reachable stairs | 7.2 ± 0.6 | 25 | 14 | 0 |
| Wait at the stairs of floors 1–3 for wandering monsters, to gain Hit Dice | 7.1 ± 0.6 | 24 | 13 | 1 |

| Go down from floors 3–12 as soon as stairs are known | 6.5 ± 0.6 | 32 | 14 | 1 |
| Go down from floors 3–25 as soon as stairs are known | 8.0 ± 0.6 | 27 | 21 | 0 |

None is clearly better, so none was kept. The mace in hand had three wins and four
Amulets against none, so it met the committed policy again on fresh seeds
94002–94081. It would be kept only if it reached the Amulet more often again
without losing depth. It did not:

| Eighty games each, fresh seeds | Mean floor | Dead by floor 3 | Amulets | Wins |
| --- | --- | --- | --- | --- |
| Committed policy | 6.7 ± 0.7 | 34 | 2 | 1 |
| Keep a mace in hand on every floor | 7.4 ± 0.6 | 23 | 1 | 0 |

The committed policy's 8.0 above was partly luck. Over all 160 games it averages
7.4 floors, with two Amulets and one win.

Two limits already in the policy, and the early descent again, were later tried
on seeds 105001–105120 against the policy with both pursuit fixes. The change is
the mean of the paired differences:

| 120 games each | Mean floor | Change | Dead by floor 3 | Reached floor 12 | Amulets | Wins |
| --- | --- | --- | --- | --- | --- | --- |
| Committed policy | 8.9 | | 25 | 30 | 0 | 0 |
| Go down as soon as stairs are known, from floor 3 | 8.8 | −0.15 ± 0.46 | 25 | 32 | 0 | 0 |
| Explore fully down to floor 20, not 14 | 8.8 | −0.06 ± 0.08 | 25 | 30 | 0 | 0 |
| Stand against a faster foe at odds of 4, not 1.5 | 8.9 | −0.02 ± 0.31 | 23 | 30 | 2 | 1 |

None was kept. The two Amulets and the win are too few to count: the mace above
had more and did not repeat them. How much is explored and when the
bot turns to fight both seem to sit on a flat stretch, where changing the number
moves individual games but not their average.

What the trials showed about the monsters:

- **The odds can be computed.** A blow lands when 3d6 plus an attribute, a skill
  rank and the weapon's bonus reaches 10 + Strength + Speed, plus 2 for Tough
  Hide. The server shows a player its own attributes, ranks and defenses. The
  bot still assumes a 50% chance above floor 8. On floors 4–7 it measured 55%
  against a hobgoblin, 40% against a kestrel and 25% against a rattlesnake.
- **Rattlesnakes cost the most.** On floors 1–7 the bot lost 9.5 Health per
  rattlesnake killed, against 3.1 for a kestrel or hobgoblin.
- **Every bite that lands also takes a point of Strength**, and the player starts
  with 2. In 90 of 160 games it took four bites or more. With no bites taken it
  hit snakes, hobgoblins, emus and orcs 56% of the time on floors 1–8. After four
  or more, 43%, even though it had usually gained levels by then. Some of those
  games had Strength restored by an unidentified potion, which the logs do not show.
- **They are hard to avoid.** The bot met 264 in 80 games, and first saw 138 of
  them within two squares.
- **Most early deaths are single fights.** In 33 of 54 deaths by floor 8, only one
  monster struck the player in the last 4,000 ticks.
- **Running from a faster foe roughly breaks even.** It lost 0.09 Health a step,
  against 0.6 for a blow traded, but it never ends the fight.

**Holding potions back for a losing fight** also failed. The committed policy drank
223 of 224 untried potions at 80% Health or more in 80 games, where one that heals
is mostly wasted. A trial held back two, and drank them below a third of Health
when a close fight was going badly. It tried them at once when Strength had been
drained. The trial had to go clearly deeper with fewer deaths by floor 3 over both
seed sets, and it did not:

| 160 games each | Mean floor | Dead by floor 3 | Amulets | Wins |
| --- | --- | --- | --- | --- |
| Committed policy | 7.4 | 56 | 2 | 1 |
| Potions held back | 7.1 | 54 | 3 | 1 |

The potions worked as expected. Of 115 drunk in such a fight, 21 healed, and in 40
cases the player was alive 5,000 ticks later. That did not carry it any deeper.

### What the rattlesnake's Strength drain costs

To see how far one rule holds the bot back, the committed policy also played a
private copy of the package in which a venomous bite takes no Strength. Nothing
else differed, and the package in the repository is unchanged. On the same 144 seeds:

| 144 games each | Mean floor | Dead by floor 3 | Reached floor 12 | Amulets | Wins |
| --- | --- | --- | --- | --- | --- |
| Current package | 7.5 | 49 | 30 | 2 | 1 |
| Bites take no Strength | 10.0 | 41 | 50 | 3 | 3 |

The bot went 2.5 ± 0.7 floors deeper without the drain. No policy change tried on
the rebuilt monsters did as much. The run was stopped before its last 16 games,
and four games still in progress count at the floor they had reached.

The tuning study matches how often a bite poisons, at 0.25 a foe action against
Rogue's 0.20. It does not judge what a point is worth. A Rogue character starts
with 16 Strength, and this one with 2, where each point changes the player's hit
chance, damage and defense.

Later records show how a long rattlesnake fight defeats itself. Over 17,809 attacks on a lone
rattlesnake, the bot hit 41% of the time before its first bite, 26% after two, 19% after
three or four and 16% after six or more. Standing still therefore looked much worse than stepping
away between attacks, at 11 to 15 Health lost per kill against 4 to 5. With the number of bites held
equal the two hit about as often, so the difference came from who was already weakened. Changing
weapon is no way round it: the shortbow uses Speed, which the bite spares, but at four squares or
more it hit a rattlesnake only 17% of the time. Fleeing instead made no visible difference to survival.

Rattlesnakes were the main foe in 73 of 92 deaths on floors 4 to 6, by far the largest single cause
of death there. Centaurs lead on floors 7 to 9, with 43 of 78, and trolls and centaurs share floors 10 to 14,
with 22 and 21 of 90. A rattlesnake cannot open a door, and the bot has never closed one, but there is
little to gain. Ordinary room entrances have no door, and the bot opened only 622 over 1,074 floors.

### Fights the bot could have declined

Bats, centaurs, ice monsters, jabberwocks, leprechauns, nymphs, phantoms, wraiths and yetis are born asleep.
The server does not tell the player that one is asleep, though it can be guessed from a lair species that stays
put. The bot treats a sleeper like any other foe, and strikes or shoots first in most of these fights: 304 of
455 centaurs in one count of 360 games.

Over 600 games it started 3,764 such fights, and 54 ended in its death there. Of 497 against centaurs, 28 did.
The plainly bad bets were the 26 centaur fights begun below 80% Health, of which 8 were fatal. That is about
1% of games, too little for a trial to detect, and leaving sleepers alone would also give up their experience.
No rule was added.

### Shooting at a foe behind a corner

The bot could see a foe and shoot at it without checking the arrow's path, which
differs from the line of sight. A corner can stop an arrow short of a visible foe.
In one game it spent about 240,000 ticks on floor 2, mostly shooting at an ice
monster it could not hit. In eight games replayed for their poor shooting, 1,351
of 1,362 shots with a blocked path reached nothing.

`Turn.flight_reaches` and `Turn.clear_aim` now repeat the server's path on the
cells the player can see. The bot aims beside or beyond a foe when that gets past
the corner, and does not shoot when no aim does. It draws the bow only for a foe
that is closing in or that it has a clear aim at. Two process tests check the
predicted path against the real server.

On the same 120 new seeds:

| 120 games each | Shots | Reached the foe | No result after 3 or more in a row | Mean floor | Dead by floor 3 | Reached floor 12 |
| --- | --- | --- | --- | --- | --- | --- |
| Before | 11,482 | 65% | 866 | 8.2 | 35 | 28 |
| With the path check | 10,456 | 77% | 96 | 8.0 | 40 | 30 |

"Reached" counts misses as well as hits. "In a row" means from the same cell at the
same foe. Shooting improved but the bot went no deeper: the paired difference is
−0.2 ± 0.6 floors. All games ended in death without the Amulet, and five in each
group ended out of food. The change is kept because it corrects a false assumption
and stops the long standoffs, not because it wins more games.

### Stuck on a creature under a trapdoor

The trial above also held one game that stood still for 470,000 ticks and starved at
full Health. It had fallen through a trapdoor onto an aquator, where the server
[refuses every step](server-bugs.md#a-fall-onto-a-low-creature-leaves-the-player-stuck-in-the-shaft).
Of about 1,460 recorded games, two ended while stuck like this.

The bot did not strike the aquator because the client library thought it was out of
reach. The server's picture left out the player's feet, and the library measured
distance from the head. It now always counts the square the player stands on, and
the bot strikes a low creature underfoot when it would otherwise try to step away.
Two process tests cover a low creature, which holds the player in the shaft, and a
tall one, which leaves them free to walk away on the floor above.

### Using wands before running from a losing fight

In 64 of the 240 games above the bot died holding a wand it had never tried. When a
fight cannot be won cheaply it starts to run before it reaches its rules for wands.
A trial fired a known attack wand, or tried an unknown one, once Health was below
half and a foe that can wound was within two squares. On the same 120 new seeds:

| 120 games each | Mean floor | Dead by floor 3 | Reached floor 12 | Amulets | Wins |
| --- | --- | --- | --- | --- | --- |
| Committed policy | 8.6 | 31 | 26 | 3 | 2 |
| Wands before running | 8.2 | 31 | 29 | 1 | 1 |

The paired difference is −0.5 ± 0.5 floors, so the change was reverted. It fired a
wand below half Health 36 times, against 9 before. In 10 of the 36 cases the player
was alive 5,000 ticks later. In 30 games it still died with an untried wand, against
37 before, so holding a wand at death mostly marks a fight that was already lost.

### Pacing between two squares

The recordings above showed a player stepping between two squares with no foe in
sight, once for 195,000 ticks. An item can be in view from one square only. The
player stepped towards it, lost sight of it, turned back for another goal, and saw
it again. A guard against this covered only one kind of loot trip. It now covers
weapons, food and spent arrows too.

On the same 120 seeds, the mean floor went from 8.6 to 9.8 (+1.2 ± 0.6), and 41
games reached floor 12 against 26. Ten games had lost more than 5,000 ticks to
pacing before, and three did afterwards. These seeds include the games in which the
fault was found, so they favour the fix.

Two more loops turned up in the new games:

- **A drainer that does not follow.** The player stepped back from a rattlesnake at
  full Health, came forward again, and repeated this for 220,000 ticks until it
  starved. A dodge only counted once every foe was out of sight. A player with at
  least three quarters of its Health now stops backing away once it is pacing.
- **Broken-off food trips.** One player set out for the same food 102 times and
  turned back each time a snake came into view. Other floors had at most three such
  trips. After four, the food now waits until the player is hungry.

On 120 seeds that had not been played before, all of these fixes together made no
measurable difference: the mean floor was 8.9 before and after (0.0 ± 0.5), 35 games
of each reached floor 12, and Amulets went from 0 to 3. The gain above therefore came
from the choice of seeds, or from luck. The loops themselves are rarer: four games
had lost more than 5,000 ticks to pacing, and two did afterwards. They are real
faults, but too few games meet them to move the average.

### Bow draws that turned back halfway

The fresh games showed one more loop. An orc 15 squares away kept slipping in and out
of view. The player put its sword away to draw the bow, lost sight of the orc, and
drew the sword again, 443 times on one floor and for 77,000 ticks.

The player remembers when it has stowed a weapon for a better one, so that it does not
pick up the bow by mistake. That memory was also set when the weapon was stowed for
the bow. It is now set only when a better melee weapon is waiting. The fault was not
confined to the long loops. About a quarter of all bow draws against distant foes ended
with the sword back in hand, in some 95 of every 120 games.

On 120 more seeds that had not been played before, such reversals fell from 407 to 23.
The mean floor went from 8.0 to 8.8 (+0.8 ± 0.5), deaths by floor 3 from 36 to 28, and
games reaching floor 12 from 30 to 37. Each version found two Amulets, and wins went
from one to two. That favours the fix but is not conclusive, being one and a half
standard errors.

A second trial, on another 120 unplayed seeds, went the other way: 8.8 floors before the
fix and 8.4 after (−0.4 ± 0.7), with deaths by floor 3 going from 40 to 38 and games
reaching floor 12 from 39 to 35. Over both trials the difference is +0.2 ± 0.4 floors.
The first gain was mostly luck. The fix is kept because the reversals were a real fault.

### Starving in a sealed area with a way out

One of those games ended with the player giving up. It was starving in a small sealed
area, looking for a hidden door, and carried an identified scroll of teleportation. Both
rules that read the scroll there required some food to be left, and the search before
them had used it up. A starving player now reads the scroll before searching. This was
one game among 240.

Deaths while resuming an interrupted action were also checked, 29 in 360 games. Nearly
all were last attempts by a player already losing the fight, so nothing was changed.

### Escapes that came too late

Run reports now list what the player carried when it died, which led to two faults.

**Standing on a scare-monster scroll.** The player dropped the scroll and stayed on it,
as in the original game, where monsters will not attack someone standing there. Here the
scroll only stops foes from entering its square, and their attacks still land. While on
it the player also ruled out fleeing, footwork and teleporting. In 840 recorded games it
did this 15 times and died within 600 ticks 8 times. It now drops the scroll only where
the known map gives pursuers no other way through, then steps past it. In three uses in
check games the pursuer was held back, and the player took no damage from it after
stepping past the scroll. Reading the scroll is no alternative, because picking it up
curses it and a cursed copy ends fear. The guide to [Rogue
mechanics](../play/rogue-mechanics.md#monster-control-scrolls) described the old rule
and has been corrected.

The missing protection was then [fixed on the server](server-bugs.md#a-dropped-scare-monster-scroll-does-not-stop-melee-attacks).
In new games a melee attack no longer reaches a player on the scroll, so the bot stands on it again. In a dangerous fight it
drops the scroll underfoot, strikes whatever comes into reach and rests while anything waits nearby. It does not
rely on the scroll against a dragon, after 10,000 ticks, or once the scroll is gone. The chance is rare: of 480
recorded games, 9 held an identified scare-monster scroll and 4 dropped one.

Four recorded games were replayed on the new server, each identical up to the first drop. The bot dropped six scrolls
at 10 to 52 Health and lost none while standing on them. The deepest floors went from 8, 20, 18 and 22 to 14, 21, 19
and 23. That is too few games, chosen because they used the scroll, to measure a gain.

**Reading teleportation too late.** A known scroll was read only when a single exchange
of blows could kill, but reading takes about as long as one exchange. Of 23 readings
begun below 10 Health, 12 ended in death; of 15 begun at 20 or more, 1 did. The player
already stopped its own attack to escape once two exchanges could kill, but could then
attack or step away again without reading. It now reads the scroll at that point if it
cannot outrun the foe and is not about to finish it.

Together the two changes made no measurable difference to depth. On seeds 101001–101120
the mean went from 8.6 to 8.5 floors (−0.1 ± 0.5). Both escapes are rare. The barrier came
up in 3 of 120 games; it held the pursuer back each time and no one died near it. The
teleportation scroll was read 8 times, with 3 deaths, against 13 times with 3 deaths
before, which is too few to compare.

### Reading unknown scrolls on the first floors

The player reads an unknown scroll calmly only at a safe exit, from floor 3 down. In 120
recorded games 38 players died with unread scrolls, many of them on floors 1–5. A trial
version also read them on floors 1–4 wherever nothing hostile had been seen lately.

It was no better, so it was dropped. On seeds 101001–101120 the mean went from 8.5 to 8.0
floors (−0.5 ± 0.5), with 30 and 29 deaths by floor 3 and 33 and 26 games reaching floor
12. The early readings did no direct harm: 135 on floors 1 and 2 were followed by no death
within 600 ticks. What the scrolls gave so early just did not save the player later.

### Fast monsters thought slower than they are

The footwork planner's table of walking paces stopped at Speed 4 and used that pace for
anything faster. Bats, kestrels and rattlesnakes have Speed 5 and walk a step in 72 ticks,
not 84, by the [published walking rule](../reference/combat.md). Recorded games gave it
away. When the player stepped straight back and then attacked, the planner expected a
rattlesnake's or kestrel's blow 27 ticks into the attack. Most of those that hurt landed at
15: 707 for rattlesnakes and 327 for kestrels, with none at 27 among the five commonest
times. The table now covers Speed 5, and a test checks every species against the published
pace.

### Turning to fight a follower at the foot of the stairs

A hurt player could walk away from a hobgoblin for dozens of steps, regaining Health, take
the stairs, and then turn and attack it on arrival with 5 Health left. The planner treats
the edge of the map as a wall. On a new floor only a few squares are known, so it expected
the player to be cornered, and the rule for faster foes, which strike a walking player
anyway, made it stand and fight a foe that was no faster.

In 360 recorded games a lone foe no faster than the player followed it by the stairs while
it was below 60% Health 32 times. Of the 4 players that attacked at once, 3 died within
1,500 ticks. The 13 that walked on toward new ground lost no Health. The player now makes
that stand against such a foe only if no way past the known map is open.

The planner also assumed that a follower had been ready to strike since the player arrived.
It needs a step to come through, so its first blow is now expected that much later.

As first written, both changes reached further than this evidence. The first applied to any
hurt player near unexplored ground, with no follower present. The second also counted a foe
standing on a dark square of the same floor as having come by the stairs. They changed play
in 47 of the first 60 pairs of a replayable trial, without a clear effect on depth
(−0.9 ± 0.9 floors in those 47). Both now apply only to a foe last seen on another level.

### Retreat steps that avoid diagonals

In 360 recorded games a foe struck on 0.1% of the steps that carried straight on, and 38%
of those that turned a corner. Beside a rattlesnake, a diagonal step was attacked nearly
every time. A trial version swapped such retreat steps for safer ones, and also weighed
longer routes without diagonals. It was dropped. On seeds 101001–101120 the mean went from
8.5 to 8.3 floors (−0.1 ± 0.6). The diagonal steps themselves hardly became rarer, at 143
against 170, probably because most are taken where there is no other way out.

### Walks that were working until the last step

Of 360 recorded games, 169 ended within 20 decisions of a walk that had kept a pursuer from
striking for eight steps or more, at half Health or less. The pursuer was most often a
rattlesnake (54), a centaur (22) or a kestrel (21). In 78 of them a blow ended the walk. In
most of the rest the bot stopped by choice, to fight (35) or to read an unknown scroll (25).

Twenty-eight of these games were set to replay with the planner's forecast logged at each
step, and the parts that finished give 36 blows struck at a walking player. In 11 the planner knew a step that no foe could strike
at, and the bot took another. The most common case was the last-resort `retreat` step.
It was struck 7 times out of 9 when it took a diagonal instead of that free step. A diagonal takes 142
ticks, which gives a follower time to catch up and strike. A straight step takes 100 and
does not.

The cause was the order of preferences. A square not crossed recently ranked above
everything that says whether a step can be struck at, so a player going back over old
ground was sent onto the diagonal. The bot now takes the planner's free step when
the chosen one would let a foe strike. It still prefers a stair, and never steps beside
another foe to do so. Other steps are unchanged, unlike the trial described above, which
rerouted walks to the stairs as well.

On seeds 106001–106120 it changed 16 of 120 games. Diagonal `retreat` steps beside a foe
that cost Health fell from 47 to 34, and the mean floor stayed at 8.0 (−0.06 ± 0.04). It is
kept as a correction, not as a gain.

### Open ground where a pursuer never lands a blow

In 360 recorded games, a player at half Health or less with a foe within three squares was
back above 80% Health in only 32 of 1,008 cases, and 340 of the cases ended in death. Yet a
foe that walks no faster than the player and winds up slowly can be led in a circle for
nothing. Turning a corner costs the player 142 ticks. Such a foe needs at least 100 to
follow and 43 more to strike.

How much room that takes was simulated with the planner's own pursuit rules, over 150 steps:

| Clear floor | Blows from a foe with a step of 100 and a wind-up of 43 |
| --- | --- |
| 3 × 3 | 208 |
| 4 × 4 | 98 |
| 8 × 4 | 42 |
| 5 × 5 | 0 |
| 12 × 5 | 0 |

From every starting position in a 5 × 5 room, blows stop within 12 steps. Getting into the circle
costs half a blow on average. Quicker walkers and quick strikers do land blows, about one at
every turn. The species that can be circled include hobgoblins, orcs, zombies, quaggas and
trolls, but not centaurs, rattlesnakes or kestrels.

The bot already circled to heal when it happened to stand in a good place. Three things
kept it from doing so more often:

- It never went to such a place.
- While circling, it left by any stairs it could reach, with the foe following.
- The rule compared Health with the worst blow seen, which is 0 for a hobgoblin, orc or
  zombie that has not yet hit the player.

A hurt player now makes for known open ground when every pursuer can be circled there, and
walks around it until 90% Health. It starts at half Health, or as soon as one blow could
kill. The food reserve still limits it. Known floor is needed: in a dark room or a first
passage the old rules apply.

In eight replayed games that had ended on floors 1 or 2, two players went on to floors 15
and 17. The others still died on floors 1 or 2. Those games were chosen because the change
might help them, so they say nothing about the average.

Two sets of 120 paired games do, given as mean deepest floor and paired difference with its
standard error:

| | Seeds 106001 to 106120 | Seeds 107001 to 107120 |
| --- | --- | --- |
| Before | 8.0 | 8.1 |
| With open-ground circling | 8.4 | 8.3 |
| Paired difference | +0.42 ± 0.24 | +0.24 ± 0.18 |
| Games that changed | 26 | 32 |

Over all 240 pairs the difference is +0.33 ± 0.15. The gain is small, a little over two
standard errors, and positive in both sets. Games ending by floor 3 fell from 74 to 69, and
games reaching floor 12 rose from 60 to 64. Amulets (4) and wins (3) were the same.

Fifty-one of the 240 games with the change still ended beside foes that can all be circled.
Replaying them with the planner's reasoning logged showed players who reached open ground and
then left it. In one game the player led a troll about 20 squares down a passage and met an
aquator; in another, a quagga landed a 14-point blow on the way. The planner looks only a
few steps ahead, and a free step into a passage looked as good to it as a free step inside
the room. In a simulated chase, 8 of 80 steps left the room.

Steps outside the open ground now cost a tenth of a blow each. The player leaves it only to
avoid being struck, and the simulated chase stays inside without a blow.

A second idea was tried with it. In 17 of the 51 games open ground was known but not used,
often because the way in would cost about one blow, just over the limit of 40% of current
Health, while fighting on was expected to cost several times more. The candidate accepted a
dearer way in when the fight would cost at least twice as much, and set off while one more
hard blow could still be survived.

Neither raised the average. Paired differences in mean deepest floor, with standard errors:

| Against circling without either change | Seeds 108001 to 108120 | Seeds 109001 to 109120 | All 240 |
| --- | --- | --- | --- |
| Staying on open ground | +0.10 ± 0.15 | -0.17 ± 0.22 | -0.04 ± 0.13 |
| Staying, dearer way in, earlier start | +0.14 ± 0.24 | -0.23 ± 0.27 | -0.04 ± 0.18 |

Staying is kept as a correction that costs nothing measurable. The other two rules were
dropped. In the first set, 96 of 105 longer circling stretches took no blow, and 11 were
followed by death within 60 decisions. That leaves little for a better circle to save.

### Running from a second monster, and running onto new ground

Most deaths involve company. In 480 recorded games, fights with one foe within three squares
ended in death 1.4% of the time, with two 11%, and with three or more 24%. Fights with two
or more foes account for 252 of 463 deaths, and in 187 of those the second foe arrived later.

Health when the second foe arrives matters most. At half Health or less 66% died; above
that, 10%. Between 50% and 85% Health, players who mostly ran died in 25% of cases and those
who mostly fought in 13%. The bot tends to run from the harder fights, so this does not
show that fighting is safer.

Runs at half Health or less onto unexplored ground ended in death within 30 decisions 48% of
the time, against 29% on known ground. New ground is often the last option left, so this
comparison is confounded too. Two variants of the flight planner tested it. One charged more
for ending a run at unexplored ground the more Health the player had. The other let a player at
half Health or less use it only when nothing else worked.

| Paired difference in mean deepest floor | Seeds 108001 to 108120 | Seeds 109001 to 109120 | All 240 |
| --- | --- | --- | --- |
| Dearer unexplored ground | +0.33 ± 0.25 | +0.06 ± 0.29 | +0.20 ± 0.19 |
| Unexplored ground last when hurt | -0.12 ± 0.05 | +0.30 ± 0.22 | +0.09 ± 0.11 |

Neither gain held on both sets, so neither was adopted.

Dearer unexplored ground was tried once more on new games, against the bot with the corrected
fight price described below. On seeds 110001 to 110120 it lost 0.24 ± 0.33 floors, and games
reaching floor 12 fell from 28 to 21. The rule was set beforehand to require a gain on two new
sets, so the idea was dropped after the first.

### Foes that kept striking after they fell

The price of a fight was the number of attacks needed to kill every foe, multiplied by the
harm of all of them together. That has the first foe strike until the last one falls. Two equal
foes were overpriced by a third and three by half, which made running look better than it was.

Each attack is now weighted by the harm of the foes still standing, with the nearest falling
first. The price of a single fight is unchanged.

| | Seeds 108001 to 108120 | Seeds 109001 to 109120 | All 240 |
| --- | --- | --- | --- |
| Paired difference in mean deepest floor | +0.12 ± 0.31 | +0.28 ± 0.31 | +0.20 ± 0.22 |
| Games ending by floor 3 | 35 to 31 | 42 to 42 | 77 to 73 |
| Games reaching floor 12 | 27 to 29 | 24 to 24 | 51 to 53 |
| Wins | 1 to 0 | 0 to 2 | 1 to 2 |

The difference is within its error, so this is kept as a correction and not as a proven gain.

### Playing without the bow, or with the mace in hand

Changing weapon beside a foe takes two actions, and it happened about four times a game. Fights
with a rattlesnake in which the bot changed weapon in contact ended in death 22% of the time,
against 11% where it was already striking. Shooting at the adjacent foe instead is no answer. On
floors 1 to 7 an arrow hit 29% to 30% of the time and killed with 12% of shots, before the penalty
for shooting in contact. A mace swing hit 48% and killed with 36%.

Two variants avoided the change. One never shot, which also saved the 8% of game time on those
floors spent collecting arrows. The other kept the mace in hand on every floor and drew the bow
only for distant foes, repeating an earlier trial after many other fixes.

| Paired difference in mean deepest floor | Seeds 110001 to 110120 | Seeds 111001 to 111120 | All 240 |
| --- | --- | --- | --- |
| No bow | -0.37 ± 0.68 | -0.52 ± 0.53 | -0.44 ± 0.43 |
| Mace in hand | +0.57 ± 0.74 | -0.56 ± 0.58 | +0.01 ± 0.47 |

Neither gained on both sets, so neither was adopted. This is the third time the mace in hand has
shown no lasting difference.

### Better armor left in the pack

In 93 of 475 recorded deaths the player carried armor listed as better than the suit it wore,
often chain or scale mail against the starting ring mail. Without a way to lift a curse, the bot
tried unmeasured chain mail only from floor 6, and scale mail only when it wore nothing.

One suit in five is generated cursed, losing one to three points of protection, and one in
twelve gains some. Heavier armor has no other cost here. On average unmeasured chain mail
therefore gives about 1.7 points more than plain ring mail. The risk is a cursed suit that
cannot be taken off again without a scroll.

The bot now tries any unmeasured suit that is listed as better than the one it wears, on any
floor. Of 480 paired games, 252 never offered such a suit and kept their earlier result. Eight
replays of such games checked this: seven matched decision for decision, and one parted at
an even choice between two exploration squares.

| Seeds | Paired difference in mean deepest floor | Games ending by floor 3 | Games reaching floor 12 |
| --- | --- | --- | --- |
| 108001 to 108120 | +0.40 ± 0.17 | 31 to 30 | 29 to 34 |
| 109001 to 109120 | -0.33 ± 0.19 | 42 to 41 | 24 to 21 |
| 110001 to 110120 | +0.11 ± 0.33 | 37 to 35 | 28 to 31 |
| 111001 to 111120 | +0.86 ± 0.32 | 39 to 37 | 27 to 35 |
| All 480 | +0.26 ± 0.13 | 149 to 143 | 108 to 121 |

Amulets went from 6 to 4 and wins from 5 to 3, too few to compare. In the 72 games where the
new rule first acted before floor 6 the difference was +2.14 ± 0.75 floors. In the 51 where it
first acted later it was -0.37 ± 0.50. That split was made after seeing the results, so the rule
does not depend on it.

### Pricing an untried sword at its average

The same caution applies to swords. Without a way to lift a curse, an untried sword is priced as
if it had the worst curse, three points of damage, though one weapon in ten is cursed. The
starting mace averages 6 points of damage with its bonus and a long sword 7.5, so the bot never
tried a long sword over it. In 40 of 60 recorded games that offered one, the player died with it unused.

A trial priced untried swords at their average, on top of the armor change above. Long swords in
hand at the end rose from 19 to 43 games. Over the same 480 seeds the paired difference was
-0.07 ± 0.09 floors, and no set of 120 gained. Games reaching floor 12 went from 121 to 116.
The rule was left alone. The records do not show why the extra damage made no difference.

### Pacing beside a monster that will not move

In four of 480 recorded games the bot spent hundreds of decisions going back and forth on one
floor. The worst was game 109007, with 2,294 changes of mind on floor 18. A xeroc that waits on
its square stood on the way to the stairs. The bot saw it and turned back, lost sight of it, and
set out for the stairs again.

Two trials set the goal aside once the bot kept returning to the same square. Both also read a
known magic mapping scroll before exploring from floor 15 down.

| Rule | Paired difference over 480 games | Games reaching floor 12 |
| --- | --- | --- |
| Compare with the last 12 steps | +0.01 ± 0.10 | 121 to 113 |
| Count visits since the map last grew | -0.05 ± 0.05 | 121 to 119 |

The first missed a loop 13 squares long. The second replaced the walk to the stairs in 109007
with a walk to a search site on the same side, and paced as often as before. The early reading
rule acted once under the first trial. All of it was dropped.

The pacing is a symptom. The bot already has a rule for closing with a monster that holds its
square, and it declined this one because the fight would have cost more Health than it had.

### Distant monsters that drop out of view

The bot does not treat a monster more than three squares away as a fight while it can see it. Once that
monster drops out of view, though, the bot counts it as a pursuer for a few steps and may run from it.
This accounts for about 9,000 decisions in 362 of 480 recorded games. In game 108096 the bot switched
between exploring and running 256 times near an ice monster.

A trial applied the same three-square limit to monsters out of view:

| Seeds | Paired difference over 120 games | Games reaching floor 12 |
| --- | --- | --- |
| 108001 to 108120 | +0.53 ± 0.47 | 34 to 36 |
| 109001 to 109120 | +0.64 ± 0.48 | 21 to 26 |
| 110001 to 110120 | -0.27 ± 0.53 | 31 to 24 |
| 111001 to 111120 | -0.13 ± 0.53 | 35 to 28 |
| All four | +0.19 ± 0.25 | 121 to 114 |

The sets disagree and fewer games went deep, so the change was not adopted. It also ignored monsters that
were coming closer when they dropped out of view.

A narrower rule ignored only distant monsters that had stayed on one square for two of their own steps. It
ended the switching between exploring and running, which fell from 559 changes to 25, but 500 of the 559 were
in game 108096. Depth changed by -0.10 ± 0.13 over all 480 games, with no gain in any set, and games reaching
floor 12 went from 121 to 120. Curing one game in 480 does not justify a rule that may cost a little, so it was
dropped too.

### Checking the pursuit rules against recorded steps

The planner expects a lone rattlesnake or kestrel to land no blow on a player who walks straight on, and
about one when the player turns a corner. In 480 recorded games with the foe already in contact:

| Player's step | Rattlesnake, blows per step | Kestrel, blows per step |
| --- | --- | --- |
| Third straight step in a row | 0.005 (4,227 steps) | 0.003 (660 steps) |
| Right-angle turn after two straight steps | 1.08 (60 steps) | too few |
| Onto a diagonal after two straight steps | 0.92 (213 steps) | too few |

Blows include misses. The rules hold, so these foes are still not worth circling on the first floors. A new
character recovers one Health in about 21 steps, too slowly to pay for the corners.

### Changing weapons beside a monster

The player shoots a closing monster and then changes to its mace, which takes two actions. Beside the
monster each action gives it a free blow; at two squares or more they cost almost nothing. The bot
often stepped back or waited with the bow still in hand, and began the change once the monster had arrived.

It now uses that time to ready the melee weapon. Over 480 paired games, on floors 1 to 5:

| Weapon-change actions | Before | After |
| --- | --- | --- |
| Taken beside a monster | 3,957 | 2,475 |
| Taken two or three squares away | 1,529 | 3,588 |
| Health lost during those beside a monster | 2,699 | 1,656 |

| Seeds | Paired difference in mean deepest floor | Games ending by floor 3 | Games reaching floor 12 |
| --- | --- | --- | --- |
| 108001 to 108120 | +1.66 ± 0.56 | 30 to 23 | 34 to 44 |
| 109001 to 109120 | +1.26 ± 0.54 | 41 to 31 | 21 to 28 |
| 110001 to 110120 | +0.54 ± 0.66 | 35 to 32 | 31 to 34 |
| 111001 to 111120 | -0.45 ± 0.50 | 37 to 37 | 35 to 23 |
| All 480 | +0.75 ± 0.29 | 143 to 123 | 121 to 129 |

Wins went from 3 to 5 and amulets from 4 to 6, too few to compare. One set of four lost ground, and
these seeds have judged several other ideas, so the true gain may be smaller than the average shown.

### Monsters beside the player on a new floor

In about a quarter of first arrivals on floors 2 to 11 (718 of 2,822), the first picture already showed a
monster beside the player. Three explanations were checked:

- **Followers:** mostly not. In 60 games where the bot waited two turns on the stairs before going down, the
  share did not fall. A monster came up beside it in 9 of 705 waiting turns.
- **Placement:** this is the intended cause of most of them. The `rogue` scenario sets
  `avoid_protagonist_sight = false` for ordinary monsters, so some are placed in the arrival room.
  `rogue-exploration` keeps them out of sight.
- **A monster on the landing:** it shows before descending as a monster 18 squares away, straight down the stairs.
  In 100 of 110 such descents it was beside the player on arrival. It holds the landing, so the player arrives next to
  the stairs and cannot step straight back up. In 13 of 17 cases it was still there after two turns of waiting.

Carrying the mace down every stair was not tried. The bot shot within three turns of 196 arrivals, and
178 arrivals with the bow in hand had a monster beside them, so the saving looked no larger than the cost.

The bot often went down onto such a monster with its bow in hand and changed weapons beside it. It now readies its
melee weapon at the top, where nothing can strike it. Over the 480 games of seeds 108001 to 111120 the mean deepest
floor changed by +0.06 (standard error 0.04), which is no proven gain. Health lost in the 60 turns after these
descents did not change measurably either (7.2 against 7.1). It was kept as a harmless correction.

### A step that is accepted and then fails

In the trial above, one winning game became a run that spent 30,337 actions on one step. The bot already avoided a
step that the server refuses outright. This step was accepted and then failed without any time passing, so the view
never changed and the bot chose it again. The cause is a
[server defect in trapdoors that share a landing](server-bugs.md#two-trapdoors-that-share-a-landing-cannot-both-open).
The bot now treats both kinds of failure alike: it avoids the square for a while, and waits if it would repeat the
step. The stuck game then wins. No other game of the 480 contains such a step.

### Climbing away from a rattlesnake at the stairs

Once bitten, the bot keeps away from every rattlesnake. If one stood beside it as it arrived on a floor,
it climbed straight back up. The snake is faster, and it followed in all 32 climbs on record made
at 70% Health or more. Seven of those ended in death soon after, against 6 of 61 where the bot stayed.

A trial fought a lone faster foe on the up stairs at 75% Health or more. Over 480 games, 148 of them replayed
and the rest unable to differ, the mean floor changed by +0.01 ± 0.04. Thirteen of these arrivals ended
in death with either policy. The trial turned nine safe climbs by strong players into fights, but all seven
climbs that ended in death were still made, because other rules sent those players up. The rule was not kept.

Going down while wounded is not a cause either. Of 37 descents below 70% Health with nothing in sight,
3 were followed by death on the new floor.

### Paying more to win single fights on deep floors

The chance of dying on a floor is about 11% down to floor 17, and mostly 20–33% from floor 18. The bot
refuses a fight expected to cost more than half its Health, and there running looked worse than fighting. With
at least 50 Health and one monster in contact, 11 of 53 players who left a medusa died soon after, against
4 of 53 who fought. For vampires it was 5 of 40 against 0 of 29.

A trial raised the limit to three quarters against a lone foe from floor 15 down. Over 480 games, 94 of them
replayed and the rest too shallow to differ, the mean floor changed by −0.05 ± 0.05. It won 3 games against 4
and took 7 Amulets against 5. Runs from a medusa or jabberwock ended in death about as often as before. The rule was not kept.
As with [the climbs from rattlesnakes](#climbing-away-from-a-rattlesnake-at-the-stairs), the players who
ran were mostly the ones for whom the fight already looked worse.

### Testing unknown wands in easy fights

The bot tests an unknown wand when a monster stands a few squares off in a clear line, or when it is nearly
dead. Many wands were carried past dozens of healthy fights first. Of 59 tests made below half Health in 480
games, 54 were followed by death within 60 actions.

A trial also tested an unknown wand beside a lone monster, given at least three quarters Health and a fight
expected to cost at most 30% of it. Over 480 games, 138 of them replayed because the rule could act there, the
tests below half Health fell to 46. The mean floor changed by −0.01 ± 0.06, and both versions won 5 games. The rule was not
kept. Knowing the wand sooner was not what those players lacked.

### Taking armor off for aquators

An aquator does no damage, but each hit takes a point of protection from metal armor for good. Aquators landed
about 3,000 hits on worn armor in 480 games. A trial took metal armor off when aquators were the only monsters
in view and at least two points could be lost, or read a protect-armor scroll. The suit went back on once the
aquator was dead or 1,000 ticks had passed since the last sighting.

The rule did its job: hits on worn armor fell to 1,247, and the suit went back on after 393 of 402 attempts.
It did not take players deeper. Over 480 games, 196 of them replayed because an aquator appeared, the mean
floor changed by +0.03 ± 0.09, with 4 wins before and 3 after. The four sets of seeds gave −0.16, +0.22,
+0.03 and +0.02. The rule was not kept.

Nor were players better armored at the end. Of those that died on floor 8 or deeper, 67 of 216 carried a suit
with a higher listed protection than the one they wore, and 75 of 218 did with the rule. Replaying
those 67 games with each suit's protection in the report explained the count: in 55 of them every such spare
had been measured and gave no more than the worn suit, and only 8 held one never tried on. The bot was
right to leave most of them in the pack.

### Wands written off after a monster resisted them

Several wands never name themselves when zapped. The player still sees the zap reach its target, and whether
the target was affected. The bot ignored such an unnamed effect, took the wand to be empty and never used it
again. More than half of the unnamed effects seen in 480 games were resisted, so many of those wands may
still have held charges.

An unnamed effect now proves that the wand held a charge. If the target resisted, the bot may zap the same
wand again, but only when a blow could be fatal and it has no untried wand.

This corrects a mistake and is not a proven gain. Over 480 games, 96 of them replayed because an unnamed
effect was seen, the mean floor changed by +0.01 ± 0.02. Play changed in 35 games: 7 went deeper, 3 less deep
and 25 ended on the same floor. Of 51 repeated zaps, 3 affected the target, 7 were resisted and 41 showed no
effect. By the time the rule acts, one more zap rarely saves the player.

### Maces that were really xerocs

A xeroc on floors 16 to 25 lies still, looks like an ordinary mace and strikes whoever touches it. The bot
collects spare weapons, so it walked up to them. In 480 games it touched 81 disguised xerocs, 72 of them while
fetching supplies, and picked up only 5 real maces on those floors.

On those floors the bot now leaves anything called a mace where it lies and walks around the square unless
there is no other way. It goes by the name the player sees. The observation gives the disguised item an unknown
identity and a real mace a known one, and the bot does not use that difference.

Two earlier versions fell short. The first compared the item's identity and changed almost nothing, because its
test gave the disguise the identity of a real mace. The second only stopped collecting them, and the bot then
walked into 32 of them while exploring.

This corrects a mistake and is not a proven gain. Of 480 games, the 82 that reached floor 16 were replayed.
Contacts fell from 81 to 8. The mean floor over all 480 changed by +0.04 ± 0.05: 13 games went deeper, 14 less
deep and 55 ended on the same floor. Ten games instead of six took the Amulet, and four instead of five won.

### Further copies of scrolls that never name themselves

Reading enchant armor, protect armor, remove curse or scare monster never identifies it. The bot tested one copy of
each unknown scroll at a safe stair and never calmly read another, so later enchant-armor scrolls stayed in the
pack. Every harmful scroll does name itself, so a type that was read and is still unknown is safe. The bot now reads
such copies whenever it is wearing armor and nothing is near.

Over seeds 108001 to 108120, 109001 to 109120, 110001 to 110120 and 111001 to 111120 it made no difference to depth:
the paired change was -0.02 ± 0.09 floors, with 121 games over by floor 3 in both arms. The bot read 163 spare copies in
95 games. A monster was in view just after 4 of them, and none was followed by a death within 600 ticks. The
rule stays because it corrects a real mistake at no measured cost, not because it helps the bot go deeper.

### Reading the first copy of an unknown scroll sooner

The bot reads a first copy only on a safe staircase, and only when it has something else to identify. Of 476 dead
players, 133 had reached floor 4 or deeper with a scroll unread. A trial read them anywhere quiet from floor 3 down.
Over 218 finished pairs on seeds 108001 to 108120 and 109001 to 109118 the mean floor went from 9.1 to 8.7, a change
of -0.44 ± 0.34. The rule was dropped there and the trial was not finished. Early reading did no direct harm: no
death followed one within 600 ticks. It added almost no readings, because most scrolls soon reach a staircase anyway.

### Elemental wands that were never fired

A fire, cold or lightning wand deals 6d6 damage, worth several blows. The bot fired one only at a distance, while
healthy, and with four clear cells in view so that no reflection could reach it. Once a fight began the footwork
planner chose blows without looking at the wand. In 480 games 20 players recognized such a wand, and 10 of them never
knowingly fired it. One landed 251 blows beside a full wand of cold. In the four games replayed with extra logging
all 122 costly exchanges were refused for lack of clearance, 106 of them only because a square was unlit.

The clearance rule was stricter than the risk. By the [published ray rules](../reference/creature-rules.md) a ray
ends at the first body it hurts, so it comes back only when the foe dodges it both ways. The bot now fires in place
of a blow when the rest of the fight should cost at least a quarter of its Health. Above 25 Health it accepts a
possible reflection. It also no longer shoots cold at ice monsters and yetis or fire at dragons, which are immune.

Only those 20 games could change, and they were replayed. They fired 67 rays against 29 before, with one reflected
hit on the player. Together they went 4 floors deeper, with one more victory. That is far too few games to call a
gain. The rule stays because it uses something the bot was carrying to its grave.

Trying an unidentified wand in the same costly fights, above 25 Health, did not help. Over 480 pairs on the same seeds
the mean depth changed by -0.04 ± 0.08, with six victories either way, so that rule was not added.

Of the wands dead players still carried, magic missile was the most common, in 37 games. The bot is right to leave it
alone in a fight. Its bolt does only 1d4+1 damage, and foes resisted 62 of the 106 fired.

### Reading teleportation instead of a losing blow

The bot was meant to read a known teleportation scroll once two more exchanges of blows could kill it. Two rules that
plan blows came first in its decision order, so in a fight the escape was rarely considered. A bot facing a troll went
from 36 Health to 23 to 5, started to read, and died. Both rules now give way to the scroll at that point, unless the
foe is nearly beaten.

The 49 games that had read a known scroll to get away, or ended holding one, were replayed from the 480 on seeds
108001 to 108120, 109001 to 109120, 110001 to 110120 and 111001 to 111120. Death within 1,000 ticks of an escape reading
fell from 11 of 41 to 6 of 50. Depth over the 480 pairs did not change (-0.00 ± 0.03, seven victories against six). The
scroll is too rare to matter more, and the change stays because it makes an existing rule work.

### Running straight along unexplored ground

A chased bot heads for the edge of known ground, often zigzagging diagonally. A diagonal step takes 142 ticks against
100, which gives the pursuer a head start on its next blow, and some runs end against a wall. In three recorded games
a medusa the bot had been outrunning then took 32 to 37 Health in one step. A trial followed the pursuer a little past
each edge and charged a quarter of the cost of being turned back there, or all of it where the way was plainly shut.

It was not kept. Over 480 pairs on the seeds above the mean depth changed by +0.07 ± 0.13, with six victories either
way. It also missed its own aim. In steps taken beside a foe after at least three steps of running, the bot lost 0.081
Health a step against 0.087, and losses of 40% of its Health or more numbered 14 against 12.

### Steps away that give a free blow

A retreating bot sometimes steps diagonally beside a lone foe and takes a full blow for it. Beside a rattlesnake 48% of
those steps were hit, against 33% of attacks, and 53 of 84 at 8 Health or less ended in death within 2,000 ticks. A trial
skipped a step that costs as much as standing still. Almost nothing changed over 439 pairs on the seeds above. Refusing
the swap on the way to a staircase as well mostly led to the same step, because the planner finds it the least bad one.
These steps come from being cornered at low Health. They do not cause it, so neither rule was kept.

### Searches that lasted until the food ran out

In 38 of the 480 games on seeds 108001 to 108120, 109001 to 109120, 110001 to 110120 and 111001 to 111120 the bot
starved until it fainted, and 32 of those died soon after. Most had found too little food for the floors they explored.
A few had spent up to 360,000 ticks on one floor, while a meal lasts about 130,000. Two faults caused the worst cases:

- **A creature that never leaves.** A foe within seven squares made the bot drop its search site. Two hobgoblins
  standing in a doorway turned back a bot at full Health for 160,000 ticks: too near to walk past and too far to
  fight. A bot with at least 70% of its Health now walks on once a site has been given up twice for this reason.
- **A dead end beside a room.** Two hidden doors can stand back to back, so finding the first shows only a
  dead end. One bot searched there six times without luck, which ranked the place below ordinary walls. A
  thorough search now keeps returning to a dead end that touches a room of at least 12 squares. Without the size limit
  the rule also fired where corridors run together, and one replay wasted 21 searches there.

All 480 games were compared with the policy before both changes. The mean deepest floor rose by 0.03 ± 0.04, which is
no measurable gain, with eight victories against seven. Few games changed. The two that showed the faults went from
floor 5 to 11 and from floor 3 to 10, and one that had found its door on an early lucky search went from
floor 13 to 3. The changes stay because they correct mistakes and show no sign of harm.

### Pacing in front of a monster that never moves

In 19 of the same 480 games the bot lost more than 3,000 ticks repeating one decision on one square. The two worst
cases were faults in the policy:

- **A monster in the only corridor.** A bot at full Health turned away whenever it saw an ice monster on the way to
  the stairs, forgot it once it was out of sight and came back. This took 160,000 ticks, more than a meal lasts. A
  bot with at least 70% of its Health now walks up to a lone foe found on the same square 5,000 ticks later, if it
  closes every known way on and the fight is affordable. The older rule applied only to foes it had come within two
  squares of.
- **Arrows beside a hidden guard.** Coming near a pile with no foe in view used to mean that its guard had left. A
  snake hidden by darkness sent one bot back from the same arrows again and again for 85,000 ticks. A guard that has
  interrupted the same trip three times now keeps the pile until it dies.

The two floors then took 60,000 ticks instead of 271,000, and 73,000 instead of 197,000. Eight of the 480 games changed:
four ended deeper, three ended higher and one on the same floor. The mean deepest floor changed by -0.03 ± 0.04, with
seven victories against eight. That is no measurable gain or loss, and one long game that ended on floor 9 instead of
24 accounts for most of it. Only the 308 games in which either rule seemed able to act were replayed, so a rare effect
elsewhere could be missed. A first version gave up a pile after three interruptions by any foes. It changed four more
games without stopping any further loop, so interruptions are counted for each foe.

Most of the remaining repeated steps are a hurt bot pacing while it recovers Health, which costs no more than resting.

### Potions and scrolls kept while losing a planned fight

Each run already lists what the bot carried at its last decision. Of 474 deaths, 12 left a healing potion in the
pack. In some of those the bot was at half Health or less and kept striking. Its fight plan weighs average damage
and was followed before the check for a drink. A bot in such a fight already read a teleportation scroll once two
more exchanges of blows could kill it. It now drinks a known healing potion at the same point.

Both are skipped when one more blow should win. That exception had never applied. It allowed 1.5 swings including
misses, while its estimate never fell below 1.54. It now counts only the blows that land.

About a quarter of games ever hold one of these items by name, so a trial has to replay only those.

Over the four seed sets from 108001 to 111120, 121 of 480 games could be affected and 13 changed. The mean deepest
floor was 8.8 both ways (paired difference +0.01 ± 0.02), with 8 victories against 6. That shows no measurable gain in depth
and no harm. The change was kept because it corrects a real mistake.

### Waiting for a monster that has just appeared

A monster first seen two squares away usually closes in and strikes a bot that goes on exploring. A trial had the
bot wait one turn instead. Over seeds 108001 to 108120 and 109001 to 109120 the mean floor fell by 0.65 ± 0.22, so
the rule was dropped and the other two sets were not played. In the 158 games that changed, waiting cost no more
Health in the next 1,500 ticks. It led to more fights: 131 of the games had one soon after, against 104.

### Changing weapons between blows

A weapon change takes 100 ticks and the footwork planner treats it like a 72-tick blow. A third of the changes made
just after stepping clear were still hit. Planning them at their true length would rarely help. After a step clear
the next blow lands about 72 ticks later, so a full change almost never fits. The planner agreed at nearly every
timing tried, and no change was made.

### Paired games that were not paired

A trial compared the policy before and after the pace and follower fixes above, on seeds 102001 to 102120.
The mean deepest floor fell from 9.2 to 8.0 (a paired difference of -1.1, standard error 0.6), with 38 and 27
games reaching floor 12 and one Amulet against none.

The records were then searched for the first decision where each pair differed. In 73 of the 120 pairs it was
an exploration step taken from the same state, which neither fix can alter. The server names cells at random
for each game, and the bot settled ties between equally good routes by comparing names. After that step the two
games were unrelated. Most of the noise in every earlier paired trial had this source, so pairing gave
those trials little.

The bot now asks for repeatable cell names, and the cohort runner fixes Python's hash seed. Eight seeds played
twice gave the same game decision for decision, 28,516 decisions in all. The earlier trials are not
invalid, but their standard errors of about half a floor are those of nearly independent games.

With replayable games, the pace correction for Speed 5 monsters looked like a gain on one set of seeds and
not on the next. Each row is 120 pairs, given as mean deepest floor and paired difference with its
standard error:

| Change | Seeds 103001 to 103120 | Seeds 104001 to 104120 |
| --- | --- | --- |
| Pace correction | 8.0 to 8.9, +0.9 ± 0.4 | 9.2 to 8.6, -0.6 ± 0.5 |
| Follower changes, first and wider form | 8.9 to 8.4, -0.5 ± 0.4 | not run |
| Follower changes, narrowed | not run | 8.6 to 8.9, +0.3 ± 0.3 |

Over both sets the pace correction is worth +0.2 ± 0.3, so it has no measurable effect on depth. It stays
because the old table was wrong. The narrowed follower changes show no sign of harm and stay for the same
reason. A difference of two standard errors on one set of seeds did not survive a second set, so a gain
needs a repeat on fresh seeds before it is reported.

Games do not end at any one floor. Over 600 games from these trials, 6% to 13% of the players that reached
each of floors 1 to 9 died there, then mostly 10% to 20% down to floor 20.

### Fighting a faster foe instead of stepping away

At 8 Health or less beside a lone rattlesnake, bots that stepped away survived 21% of the time and bots that struck
back 53%. A trial made the bot fight whenever a lone faster foe would get a blow at every step it could take. The two
groups were not in equal positions, and the gap did not carry over. Over 480 pairs on seeds 108001 to 108120, 109001 to
109120, 110001 to 110120 and 111001 to 111120 the mean deepest floor changed by +0.05 ± 0.03, with seven victories either
way, and one of the four seed sets came out slightly lower. The rule was not kept.

A known wand of drain life looked unused as well: five players died with one in the pack. At most seven of the 480
games ever held one by name, so no rule was tried.

### Drinking when one more blow should win

A drink is held back while the foe looks one blow from death, and in two of the 480 games the bot then missed several
times and died with the potion in its pack. A trial drank anyway. Eight games changed, the mean deepest floor changed
by -0.00 ± 0.02 and seven games were won either way, so the exception stays.

### Moving to a corridor when a group closes in

About a third of the 473 deaths in the current 480-game baseline came with two or more monsters in contact, so a trial
let the bot walk to a corridor or doorway where fewer could reach it. The rule applied once in the first 11 games, so
the trial was stopped and 32 games were logged to see why. The turns with two or more monsters in contact divided as
follows:

| Situation | Turns |
| --- | --- |
| No narrower square in range | 74 |
| No fight plan could be made | 71 |
| A narrower square that was not clearly cheaper | 99 |
| A fight already judged cheap | 34 |
| Already standing in a narrow square | 15 |
| Worth moving | 8 |

The rule was not kept. Many of the turns with no fight plan came from [flying monsters](#flying-monsters-that-stopped-fight-planning).

### Flying monsters that stopped fight planning

The footwork planner needs the floor square of every monster near the player. It looked only at floor level, so a bat,
kestrel or griffin in the air had none, and one of them was enough to abandon the plan for the whole fight, including
monsters on the ground. The older rules then often ran from monsters much faster than the player. Flyers were the last
foe in 66 of the 473 baseline deaths.

A flyer at most two levels up now counts as standing on the open floor beneath it, or on a square beside the player when it
is directly overhead. A creature above a staircase is on another floor and is still left out. The same 480 seeds gave:

| Measure | Before | After |
| --- | --- | --- |
| Mean deepest floor (paired difference -0.16 ± 0.28) | 8.7 | 8.5 |
| Victories | 7 | 2 |
| Deaths by floor 3 | 123 | 125 |
| Games reaching floor 12 | 131 | 134 |
| Deaths with a flyer as the last foe | 66 | 51 |
| Kestrel encounters that ended in death | 56 of 2,788 | 47 of 2,766 |
| Bat encounters that ended in death | 22 of 3,621 | 19 of 3,632 |
| Griffin encounters that ended in death | 15 of 257 | 15 of 266 |

There is no measurable effect on depth. The fall in victories is within chance for counts this small, but it is not
evidence of a gain either. Nothing in the encounters with flyers got worse, so the change stays as a correction of a plain fault.

### Finishing a fight with a phantom

A phantom cannot be seen, so the bot strikes at the square it was felt in. It used to break off below 60% Health, however
close the phantom was to dying. The phantom follows and keeps hitting, so breaking off gave away a nearly won fight.

A phantom usually falls to four or five blows, and each strike costs the player about 3.5 Health on average. Below 60%
Health the bot now keeps striking if it has already landed a blow and has 6 Health for each blow still expected. On the
same 480 seeds, 70 games reached such a decision and were played again:

| Measure | Before | After |
| --- | --- | --- |
| Mean deepest floor (paired difference +0.05 ± 0.04) | 8.5 | 8.6 |
| Unseen monsters killed on floors 15–19 | 95 of 141 | 138 of 166 |
| Player deaths soon after such a fight on floors 15–19 | 14 | 8 |

Fourteen games changed: six went deeper, five less deep and three ended on the same floor. The effect on depth is too small
to be sure of, but the fights themselves clearly go better.

### Two games that split without a cause

In two of those 14 games the first different decision was an exploration step that the change could not have affected.
The [repeatable cell names](../reference/bot-client.md) that settle ties were counted over every picture the
client received, including those it passed over while waiting for the player's turn. How many of those arrive depends on
timing, so a cell glimpsed between two turns could shift every later name. Only pictures given to the policy count now.

Each game was then played twice more with the corrected client. Both repeats matched in every action, tick and cell name
for more than 10,000 decisions. The old client had also named cells differently in runs that happened to play out the same.

### Reading a second magic map

The bot could use only one magic mapping scroll per game. The chart from the first scroll stays in the player's list of
known charts, and the bot took any such chart as a map of the floor it was on. So it never read another, and it could lay
an old floor's hidden doors over a new one.

A chart now counts only if it was drawn after the player arrived on the floor. The bot places it over the remembered map
once a single position fits, then walks toward the stairs it shows. It reads a known map first on floors it does not mean to
explore fully (15 and deeper), on the way back up, or when food runs short.

| Measure, same 480 seeds | Before | After |
| --- | --- | --- |
| Known maps read | 3 | 33 |
| Games ending with a known map unread | 29 | 4 |
| Mean deepest floor (paired difference +0.04 ± 0.05) | 8.6 | 8.6 |
| Victories | 4 | 4 |

The bot left the floor alive after 32 of the 33 reads. The change altered 25 games: 11 went deeper, eight less deep
and six ended on the same floor. That is too few to move the mean. It stays because it corrects a mistake at no
measurable cost.

The first comparison showed 99 changed games. Its baseline came from the old client, whose
[shifting cell names](#two-games-that-split-without-a-cause) also change routes. Played again on the corrected client,
74 of those 99 matched the new version exactly.

### Circling whenever one attack could kill

Many early deaths came from trading blows with a hobgoblin at 4–8 Health, although its strongest hit takes 8. Leading such
a foe around open ground cost about 0.01 Health a step in the recorded games, against 0.69 for a blow. The bot starts
circling below half Health. A trial also started it whenever the nearby foes' strongest attacks could kill at once.

| Measure, same 480 seeds | Before | Trial |
| --- | --- | --- |
| Mean deepest floor (paired difference −0.02 ± 0.05) | 8.6 | 8.6 |
| Dead by floor 3 | 125 | 127 |
| Reached floor 12 | 129 | 127 |
| Victories | 4 | 4 |

None of the four seed sets showed a gain, so the change was dropped. Circling postpones a fight that the bot still has to
win, and few games reached a position where the two rules differed.

### Preferring edges with more unknown sides

While looking for the stairs, the bot weighs the walk to each unexplored edge against the distance from there to the
rooms that may hold them. It ignored how much an edge could show. An open square at the end of a hall reveals more than a
corner with two known walls. Each known side now counts as one extra step.

A floor simulator played the same 1,200 generated floors with each version, without monsters. Exploration took
715 ± 91 fewer ticks on floor 6 and 713 ± 396 fewer on floor 16.

| Measure, same 480 seeds | Before | After |
| --- | --- | --- |
| Mean deepest floor (paired difference +0.45 ± 0.28) | 8.6 | 9.0 |
| Exploration ticks per floor, floors 1–5 | 22,960 | 22,289 |
| Floors 6–10 | 32,401 | 30,457 |
| Floors 11–15 | 34,498 | 31,822 |
| Floors 16 and deeper | 21,737 | 17,944 |
| Dead by floor 3 | 125 | 119 |
| Reached floor 12 | 129 | 143 |
| Amulets | 4 | 9 |
| Victories | 4 | 5 |

The four seed sets gave −0.10, −0.12, +1.78 and +0.23 floors, so most of the gain in depth comes from one set and may be
luck. The time saved is the firmer result, and the change stays for that.

The simulator also rejected another idea. Weighting the nearest likely room more heavily than the average looked better
on the floors used to choose the setting and gained nothing on new ones.

### Leaving spent arrows after the fight

The bot often won a fight, walked away from the arrows on the floor, and came back for them later. Squares near a foe
carry a warning for a while, and arrows inside one wait until it expires. The warning outlived the foe. It now ends as
soon as every foe behind it is seen to die. A warning about an attacker the bot never saw still runs its full time.

A second change was tried on top. A foe met once on the way to the arrows counts as their guard, which sends the bot
elsewhere. The trial required two meetings.

| Measure, seeds 108001 to 108120 | Before | Dead foes forgotten | Both changes |
| --- | --- | --- | --- |
| Arrow pickups after a shot | 1,306 | 1,368 | 1,430 |
| Went straight to the arrows | 44% | 69% | 70% |
| Mean steps spent exploring or searching first | 7.4 | 3.4 | 3.5 |
| After 15 or more such steps | 167 | 79 | 87 |
| Mean deepest floor | 9.6 | 9.4 | 9.4 |

Neither change moved the results of whole games. Both together gave −0.01 ± 0.31 floors over all 480 seeds, with four
victories each way. Forgetting dead foes stays because it corrects a visible mistake at no measurable cost. The second
change was dropped because it made the bot no more direct.

### Exploring past foes that are already dead

Exploration had the same fault as [arrow recovery](#leaving-spent-arrows-after-the-fight). It avoids every square that
carried a warning since the map last grew, and it kept doing so after the foe was dead. A death now lifts those squares too.

| Measure, same 480 seeds | Before | After |
| --- | --- | --- |
| Mean deepest floor (paired difference +0.28 ± 0.26) | 8.9 | 9.1 |
| Dead by floor 3 | 110 | 112 |
| Reached floor 12 | 130 | 139 |
| Amulets | 8 | 10 |
| Victories | 4 | 5 |

The four seed sets gave +0.68, +0.21, −0.40 and +0.64 floors. Time spent searching for hidden doors fell by 6% to 14% a
floor, while time spent exploring barely changed. The gain in depth may be luck. The change stays because it corrects a
mistake at no measurable cost.

The "before" column is the bot with the two previous changes. Against the version without them it gained
+0.28 ± 0.31 floors on the same seeds.

### Finishing a floor from the far side back to the stairs

Once the stairs are known, the bot clears nearby leftover areas first, then walks back to the stairs from wherever it
ends up. The trial sent it to the areas farthest from the stairs first, so that it would finish close to them. Each step
between an area and the stairs counted for 0.7 of a step of walking.

On 800 new simulated floors each, without monsters, this saved 1.8% of the time on floor 2, 2.8% on floor 6 and 3.3% on
floor 12. Planning the whole route through the leftovers saved less than the simple rule.

Real games kept little of that. The table covers the 2,964 floors that both versions finished in 480 pairs of games.

| Mean ticks per floor, of 44,803 | Change |
| --- | --- |
| Walking to the stairs | −420 ± 66 |
| Exploring | +124 ± 188 |
| Searching | +222 ± 129 |
| Resting | −243 ± 159 |
| Total | −428 ± 373 |

The mean deepest floor changed by +0.06 ± 0.28. The four seed sets gave +0.17, −0.44, +1.00 and −0.48. Victories went
from five to seven and amulets from 10 to 13, while deaths by floor 3 went from 112 to 118. The rule was dropped: a saving
of about 1%, itself uncertain, does not justify another rule.

### Staying on a floor for food that is probably there

When food runs short the bot stops exploring and takes the stairs. Yet the dungeon always places food on the fourth new
floor in a row without any, so some floors are much likelier than others to hold it. In the 480 games of the current bot,
fully explored floors gave food 41% of the time, but 80% after three floors without. About 140 floors were left early
with at least a 40% chance of unseen food.

The trial estimated that chance from the floors seen so far. A bot short of food kept exploring while the chance was at
least 35% and 150 units of food remained. The estimate itself was sound: floors rated at 70% or more gave food 62–89% of
the time.

| 480 pairs of games | Before | After |
| --- | --- | --- |
| Mean deepest floor (paired difference +0.01 ± 0.06) | 9.1 | 9.2 |
| Games that ended with 150 units of food or less | 28 | 25 |
| Victories | 5 | 5 |
| Amulets | 10 | 10 |
| Dead by floor 3 | 112 | 112 |

Few games changed, and most of those that starved before still did. They typically reached the likely floor with too little
food left to search it, or explored it almost fully and found nothing. The rule was dropped.

### Known scrolls and wands left unused at death

In dozens of the 480 games the bot died with a known scroll, potion or wand that might have helped. Two rules were tried on
12 such games, so these replays show how the rules act but cannot measure their value.

The first used a known slow or polymorph wand before trading another losing blow, and a teleportation or hold-monster
scroll before a healing potion. It acted in four games and came too late: reading takes about as long as the strongest
monsters need for one burst, and their next burst killed the player.

The second escaped as soon as two full bursts from a centaur or anything stronger could kill. One game then went deeper,
nine ended less deep and two on the same floor. Both rules were dropped without a full trial.

Hold-monster helps less than its name suggests. Each monster gets a resistance roll, and hitting a held monster frees it.
Both are intended server behavior.

### Armor, forgotten items and long searches

Inventory and floor records from replays of the current bot were checked for four suspected losses. None justified a rule.

- **Trying unknown armor pays.** In 204 games the bot changed armor 195 times. Twelve suits (6%) turned out to be cursed
  and averaged a third of a point less protection than the suit they replaced. The other 183 averaged two points more.
  Most armor is lost later: on floors 9–12 it loses almost a point per floor to rust.
- **Little is left behind.** The bot returns for food and arrows it remembers, but not for other items. In 64 descents it
  left no armor and eight scrolls, potions or rings, six of them with a monster in view.
- **Arrows do not waste the last food.** In the 28 games that ended with 150 units of food or less, recovering arrows took
  1% of the time after food fell to 300 units. Exploring took 62% and searching 15%.
- **Long searches are rare.** Searching takes 5% of all time. Only 36 of 4,363 floors needed more than 40,000 ticks of it,
  and the player got off 33 of those.

### Fresh games and repeated early deaths

Recent rules were all judged on the same 480 games, so the bot was also run on 120 dungeons never used before. Its
results held:

| | 480 tuning games | 120 fresh games |
| --- | --- | --- |
| Mean deepest floor | 9.1 | 9.2 |
| Victories | 5 | 2 |
| Amulets | 10 | 2 |
| Dead by floor 3 | 112 (23%) | 33 (28%) |

Early deaths depend partly on the dungeon. Earlier trials replayed the 480 dungeons with small differences in play. Counting
only replays that ended at different times, 30% died by floor 4. Where one replay did, another of the same dungeon did so 57%
of the time. Some of this is overstated, because two replays can share most of their play before they part.

The repeated deaths were not mainly ambushes at the stairs. Of about 2,300 arrivals on floors 2–6, 28 met four or more
monsters within eight squares, and 12 of those ended in death within 12,000 ticks. In 150 of the 195 deaths by floor 4, no
more than two monsters were within eight squares at any time in the last 6,000 ticks. In the eight repeated deaths read in
full, a rattlesnake was adjacent in six. Earlier trials of ways to fight or avoid rattlesnakes did not help, so no new rule
follows from this.

### Diving after floor 8

The bot explores floors 1–14 fully and then takes the first stairs it finds. Floors 9–14 cost about as many deaths per
visit as the floors below them, so a trial explored only floors 1–8. It ran on all four sets of 120 games:

| 480 games | Explore 1–14 | Explore 1–8 |
| --- | --- | --- |
| Mean deepest floor | 9.1 | 9.3 |
| Reached floor 12 | 139 | 160 |
| Reached floor 20 | 43 | 43 |
| Reached floor 26 | 11 | 5 |
| Amulets | 10 | 5 |
| Victories | 5 | 3 |

The paired change in depth was +0.15±0.12. The first two sets gained a third of a floor or more and the last two lost a
little. Diving carried more games past floor 12, but that lead was gone by floor 20. Amulets and victories are too few to
show a loss, and none of the results show a gain, so the change was dropped. With the earlier trials that dove from
floor 3 and explored to floor 20, no tested cutoff has beaten floor 14.

No group of games suggested a conditional version either. Splitting the 218 games that reached floor 9 into thirds by
maximum Health, food, current Health or arrival time gave no third a change larger than two standard errors.

### Interrupted rests, phantoms and fainting

Replays of the current bot (600 games) were searched for losses on the deeper floors. None pointed to a new rule.

- **Interrupted rests.** On floors 8 and below, 790 rests were interrupted and 128 were followed by death within 6,000
  ticks. Neither the resting place nor the warning explains it. Deaths followed 20% of interruptions on stairs and 15%
  elsewhere. A monster first seen six or more squares away was about as deadly as one first seen adjacent. Low Health
  matters most, and resting is the cure for that.
- **Phantoms.** On floors 12 and below, 15 of 281 fights with an unseen body ended in death. Twelve of those began with
  30–49 Health. Breaking off such fights was the older rule and did worse.
- **Fainting.** A starving player loses about half its time to fainting, so a floor that looks stuck is often only slow.
  One game showed no new squares for 16,000 ticks while it walked an ordinary 30-square route between faints.
