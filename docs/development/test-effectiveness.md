# Test-effectiveness ledger

Keep a small, evidence-backed record of what tests actually catch and what
maintenance they cost. This is not a pass-count leaderboard, a new merge gate or
a requirement to audit every run. The [testing policy](testing.md) owns coverage,
execution cadence and qualification; [test objectives](test-objectives.md) owns
coverage intent. This page retains lessons that help maintain those tests.

## Maintaining this record

At a coherent fix checkpoint, consolidate evidenced defects and stale-test
findings into reusable lessons: the violated contract, the independent witness,
the correction (or
unresolved limitation), and what the evidence does **not** prove. Update an
existing lesson rather than appending another execution narrative. Preserve
meaningful negative results, rejected approaches and known coverage gaps.

Keep routine pass totals, command transcripts, interrupted-build chronology and
per-platform reruns in the PR's verification summary or CI artifacts, not here.
A PR summary should identify the tested revision, selected/reused coverage,
failures and checks not run. Do not link machine-local logs as public evidence.
A concise finding here complements that evidence; it never replaces required
regression tests or final-head CI.

This is a curated record, not a repository-lifetime defect census or a live
qualification dashboard. Historical detailed entries remain in Git history
before this curation (the pre-effects ledger is present at main commit
`5d2099af`). Removing execution narratives from this page does not mark open
defects fixed, turn local results into hosted CI,
or qualify a previously untested platform or pose. Current unresolved work
belongs in the relevant feature guide or [roadmap](../status.md).

## Counting and classification

- **Production defect:** implementation violates the supported contract; retain
  the intended failing assertion, correction and green regression evidence.
  Say whether it was caught during development or in released/published code.
- **Documentation defect:** a correct test catches wrong documentation. Do not
  call this an outdated test merely because the repair changes prose.
- **Stale/unupdated test:** an approved contract changed but a fixture, mock,
  driver or expected value did not. Establish the intended contract before
  changing the test; never assume a red assertion is stale because code changed.
- **Harness/infrastructure:** setup, build, driver, environment or evidence
  collection prevented/invalidated the intended check. This is not proof of a
  later gameplay failure. A method may have both stale-fixture and harness
  failures; flag that overlap instead of forcing disjoint totals.
- **Unresolved:** insufficient evidence to decide. Keep it visible but outside
  confirmed defect/stale counts until diagnosed. Deliberate new-feature first-red
  work and mutation sensitivity are separate from naturally detected defects.

Count **distinct root causes**, **distinct failing test methods** (fully qualified
owner plus method), and **failed method executions** separately. One root can
break many methods; rerunning a method or running it on another OS/profile adds
executions, not bugs or distinct methods. Multiple assertions/subtests within a
method do not multiply its method count. A suite/job failure is not another test
failure. Record errors, cancellations, waivers and not-run checks separately.
Define the evidence window and deduplicate before adding totals; never extrapolate
a repository-lifetime count from a partial set of logs.

## Distinguish a perceived cue from its consequences

**Gameplay and presentation.** A secret door can conceal its identity yet
advertise its position through a lit wall. Check the view from the dark side
and compare it with the lit side. For a sleep scroll check the end of the
condition as well as its onset. For enchant weapon, start with unknown floor
stock and inspect a surviving copy. Starter inventory already knows the type,
and a correct glow alone did not establish identification under the previous
policy. Blindness, no eligible weapon and explicit never-identify content
are separate controls.

## Returning rooms need an offscreen path

**Projection defect.** A straight run and reversal can pass using retained
client placements. Reattach a fresh ASCII client across a U-shaped path and
verify the starting stair as grey memory at the far edge. Before the fix the
server reported complete coverage but omitted it. Independently compare a
single-column request and the full projection using only recorded links.
Longer detours beyond the bounded search can still be omitted.

## Wake-up and combat engagement

**Gameplay defect.** A successful wake contest and a saved detection record
did not prove that a passive resident could acquire a target. The seed 1
single-room process test reproduced an empty engagement after a quiet player
wait for all nine species. Check the committed target as well as the awake
phase and detected subject. An adjacent decision test separately checks melee
selection for mobile and stationary residents before and after the minimum
awake interval expires. Acquiring a target does not guarantee a hit or a
successful theft.

## Item creation and stacking

The same pickup defect was visible through two independent boundaries.
A simulation fixture identified the combined 11 and 14 arrows and repeated
the drop and pickup against 26 starting arrows. The old transfer returned
the ground ID. A real client instead used equally unexamined stacks and
saw 26 and 11 after the second pickup. Both isolate the recipe difference.
The second witness alone cannot establish identified pickup behavior.

An initial generation vector used the wrong seed for the expected magnitude.
Pin both the sampled state and the next random word for each owner, including
failed placement and restore. Compare the catalog tools with actual compiled
packages too. Reading only definitions lost generated aliases in the model
review and omitted authored bonuses in the utility encounter.

## Named action receipts need their own item-knowledge witness

A known wand's label could retain its charges while both Text pickup paths
omitted them. Inspect the committed singleton transfer and the rendered receipt,
not only the floor view or a compact outcome field. The same witness keeps
spectator and unknown-item output unannotated, and reopens the save after the
charge count changes to distinguish the old Identify entry from live knowledge.
The Adventure grouping check keeps quantities and known counts separate;
the crumble control ensures a failed transfer does not narrate as a pickup.

Timed work needs the same receipt check. An ordinary last-charge zap
recorded one known charge at start and zero at settlement, but the completion
dropped the original count. Check the owner's completion and the same-character
spectator's bare name together. Pair known equipment with unexamined equipment:
the first keeps its committed qualifiers, and the second must not gain facts
learned only at settlement. On pause and resume, assert the same work identity
and one completion rather than requiring a single start notice. A headless
receipt check establishes what the client receives, not what its window shows.

Two named-wand receipt tests still expected an exact count after dropping
and retaking the device. The shared fixture now distinguishes the retained
last-known count from a confirmed balance, before and after a paid use and
after reload. A separate checkpoint check proves the use really spent one
charge without revealing the balance or teaching anything about the twin.

The same custody rule initially reoffered a returned, fully known empty wand.
An ordinary process fixture exhausts the wand, drops and retakes it, and
reopens the paid Identify choice from the journal. A known zero is still
exact because charges only decrease; even direct selection must leave the
choice intact for an unexamined twin. Keep the positive-balance return
control to guard against inferring a hidden use.

A separate move witness steps off and back onto a known-empty device and its
unexamined twin. Same-actor spectator receipts keep the public noun but omit
the count. The ASCII coalesced-move test checks the count captured at commitment,
including zero, and confirms a later picture does not rewrite it. Compact/full
projection tests distinguish a real device at the feet from a remote device or
cosmetic guise while retaining the same scene iteration.

When prepared item starts gained a history label, the ordinary restoration
test still expected only the recognition and recovery lines. The exact
history assertion now expects the pre-use appearance first and both effects
in their original order, before and after reopening. It still checks the
effects independently in the live stream; knowing the new identity must not
rename the earlier start. The wire recorder found the same stale expectation in
the blind-scroll test. It now checks both action starts under their original
appearances, the tactile cue exactly once live, and identical History after
sight returns and the save reopens without its scenario source.
The full process matrix also caught four stale Text expectations: equipment
starts now include known qualifiers, and the last unit of a meal or fruit keeps
its real name. The native ASCII test found a different defect: its completion
coalescer treated a detailed start and a shorter completion as discovery even
when the character already knew the details. Keep the exact native completion
assertion and test that a separately reported discovery still appears.

The returned-wand fixture also exposed inconsistent Script selection after
reload: the prompt listed only the offered twin, but the same noun produced
an ambiguity with both wands. The test now submits the rejected handle and
then the shared noun. The first leaves the paid choice pending; the second
learns only the offered twin's charges and spends no additional turn. Parser
controls retain true ambiguity and leave ordinary Zap matching unchanged.

Equipment labels need both remembered facts and an authored channel that
can use them. Paired same-class Rogue rings distinguish a known zero in an
actual potency channel from an absent channel. A generated arrow has
projectile enchantments without a worn attack, and a ring that protects the
wearer's armor has no protection condition of its own. The ordinary Identify
fixture distinguishes all three while verifying that fully learned gear is not
offered again. Committed transfers and landings use the same projected
knowledge; journal and checkpoint recovery retain the captured label.

The recorded label belongs to the character: a successful handoff keeps the
same History row and wording for both authorized player attachments, never for
a spectator. Keep the separately private refusal witness, where the resuming
account did receive an account-specific explanation. Travel across a known
empty wand confirms the origin of a committed step does not change disclosed
character knowledge. The blind-scroll recording exposed a stale assumption
that the scroll cue was the only narrated entry: assert both exact new pickup
lines and the original cue, then compare their saved History IDs and wording
after reopening.

The full Text suite exposed two independent failures in the same candidate.
Two approach tests caught an ordinary pickup losing its single-sentence
wording; retain the pronoun when the committed description is unchanged, but
state new facts explicitly. Two stack tests exposed a stale scripted server
that moved whole stacks but always reported one transferred unit. The fixture
must move and report the same quantity, including for a partial transfer.
The client should trust the committed count, not reconstruct it from intent.

A fresh attachment and a continuously attached client with the same scope
must retain the same committed action row. Windows process tests caught the
new description in History queries but not in the original streamed entry;
compare the complete live row to the loaded row before and after restart.
The streaming save test separately compares controller and spectator rows:
only the expected character-only pebble encounters differ. The native stream
recovery tests and WebSocket lifecycle test had the same stale cross-role
expectation at delay, repair, and reattach boundaries. Assert the exact player
line and compare all fields against the expected spectator row, with only that
line absent. Item preparation and
completion keep the same ordinary noun, so the ASCII compositor does not
infer a false identification from a description change. The observer-work
test counts across commit and broadcast: capturing the committed picture
earlier must not add a second observation for that actor.

## A reachable figure is not evidence of a Travel obstruction

An ordinary second player closed a door after one Travel step in the seed-42
magic-items fixture. Adventure Text blamed the nearby door closer even
though that figure stood beside the route. The end-to-end test now checks
the actual sentence, the visible door event, and the unchanged one-step
terminal status. A separate yielded-journey test still requires the client
to stop the command chain without starting an attack. A scripted possible
obstruction also keeps its no-pickup check; generic Blocked carries no
evidence that identifies the blocker.

The same ordinary journey reproduced a second defect: the correct live
reason was missing from History. The real Text process now checks the
traveler and spectator before and after restarting. The server regression
also checks handoff and storage refusal, and rejects altered journey IDs,
step ordinals, directions, and destinations in both recovery modes.

## Duplicate natural bite prose in the two Text modes

Three fixed real-process cases failed in both scripted and Adventure Text:
visible contact repeated the ability label, a visible miss omitted the plain
attempt, and blind play with a hidden attacker repeated the generic
attack before the felt bite. The independent oracle retains one resisted
and two applied poison riders, including one applied rider without HP damage.
Assertions cover the final passage rather than filtering out other lines on
the transport. A separate shared narration test keeps an unrelated attack
when the contact is already described.

## Natural melee presentation is not effect evidence

The seed-42 Aquator encounter disclosed a neutral flash even on a miss.
Actual armor loss and wearer-only History verify corrosion independently:
a rusting contact and a zero-damage contact at the armor floor carry
identical primary results. The regression checks real Outcome frames;
authored contact visuals must remain. Preserve the private event while
removing the false public cue, and test source-free reopening separately.

Both Text modes also used the rule label for the visible attack. Reuse that
same production encounter and count real misses, contacts, and armor changes
before comparing rendered prose. A miss is an attempted strike. Contact does
not imply a change in armor: the independently disclosed rust notice appears
only when armor actually changes. The target's visible natural fallback
must not replace authored effects or let a hidden source acquire a name.

Adventure compacted distinct natural attacks when identical sentences arrived
in one passage. A grouped-passage regression preserves both misses while
still compacting repeated ambient time notices. Compare real Text output
against counted combat outcomes rather than the number of wakeups or prompts.

A third character could still see an internal ability label while the target
received plain wording. The three-character process witness compares actual
Script output for the separate observer, including a real miss and contact,
with the target's private rust or felt-bite cue. Both disclosed event-time
references are required; a visible part of a creature cannot stand in for its
hidden reference cell. The public primary does not report private riders.

## Melee interruption is not a miss

The released server gave a generic failed-action update when a visible target
left reach, both before scheduling began a strike and after the attacker
started winding up. Reproduce both with two ordinary actor controls in the
same authored corridor. Observe the started phase in the second case so a
queued-only fix cannot satisfy it. Both should explain the reach failure once
to the attacker and retain that cause through source-free journal replay, with
no strike or extra simulation time. An unrelated actor must not receive the
explanation. A dark landing keeps the failure generic; a forced in-range miss
resolves normally and emits a combat result. A journal may be incompatible
even without a schema edit when replay verifies event-time narration.

## Queued door work needs its own visible-cause witness

The existing queued-step test passed on `1fcad7da9`, but an admitted
close request failed silently if another character closed the visible
door first. A separate real-process case verifies admission and unchanged
time, then checks the same disclosed reason in live feedback, History,
and journal-only recovery. All three assertions failed on the stock
server for this one missing-feedback defect. The same-character
spectator control compares live feedback, one-row History and branch
pages, and attempts to use the private row as a cursor. It still
requires the new physical door state to be visible.

## Verify refusal ownership for both kinds of transfer admission

Reproduce the same stack-overflow refusal through a queued manual command and
an automatically admitted pickup after an ordinary move. An encoded Service
handoff proves that the manual reason belongs to the account that resumed
it, while the automatic reason follows the character to a different
controller. Both tests reject same-character spectator cursors. The
process witness requires the same automatic reason live and after
source-free journal replay, with no extra tick or changed inventory.

## Mutual-sight interruption needs directional disclosure evidence

The paid-gaze fixture on `da789edb` now distinguishes a still-disclosed
target from a target no longer disclosed, rather than treating the whole
mutual-sight check as an observation. The stock engine omitted the cue
in the first case. The regression checks the private fact's original
actor and intention and keeps its paired hidden case neutral. Neither interruption draws a check
roll, applies the target effect, or changes the existing cooldown. The
unchanged lit control still resolves normally. The real-client witness
starts a paid production gaze, blinds the target without hiding it from
the caster, and checks that only the caster's controller gets the line.
The saved typed reason belongs to the original gaze even though another
actor's transaction settled it; the same observer permissions hold
after reopening a source-free journal.

A saturated server projection adds the budget boundary independently of
gameplay: sixteen ordinary cues and two committed interruption reasons
on one row. The old presentation delivered both reasons live but kept
neither in History. The regression reserves room for both reasons in
History for a different authorized controller identity, while
the spectator's page and live cues stay identical to their baseline. It does not raise the protocol limit.

## Check target interruption across both execution phases

The two-controller dungeon-loop tests make a still-visible target retreat
before an admitted melee action starts and again during the paid wind-up.
Both cases previously sent the controller's message to a spectator attached
to the same character. The expanded tests keep the existing owner and
bystander checks, reject the same-character spectator's live reason and
History row, and reopen a journal without a checkpoint or scenario sources.
The journal identifies the acting character and original intention in both
cases, including when the defender's move settles the paid wind-up. A
retreat into darkness still gives no named reason, and an actual miss
still produces a rolled combat outcome.

## Text item labels do not by themselves pick a usable copy

The scripted Text turn fixture names a carried item with two matching labels:
one ring worn, one spare. The same choice also arises when a requested amount
fits only one stack. The previous resolver picked whichever copy appeared
first, even when it could not be dropped. Check both orders and enforce the
explicit ordinal's normal refusal rather than redirecting it to a different
item. Keep the charge-label clarification and interchangeable-twin controls.
The client's rank uses the same player-visible constraints as its refusal;
the server still decides whether the actual item and amount are available.

## ASCII carried labels stay intact outside Inventory

The projectile prompt, paused-work hint, and end-of-run pack summary used
bare names even when Inventory showed more. Drive each presenter from a
disclosed observation. Pin signed hit and damage including zero in the
projectile prompt, known curse status in the paused-work hint, and a
last-known zero for exactly one of two same-named wands in the pack summary.
All of these are current-state labels; historical narration still uses
the independently captured event-time facts.

Weapon selection checks that two same-named swords in distinct sockets stay
distinct: only the sword with known zero modifiers shows them, selecting it
carries the exact item and socket into the action, and the aim prompt uses
that same label. The secondary-weapon hint and automatic quiver cue use the
same disclosed-label lookup; the quiver control still submits exactly the
chosen launcher and ammunition. The labels do not participate in Text parsing.

The Text weapon ambiguity prompt uses the same exact-item label lookup
without treating qualifiers as matching tokens. The previously unambiguous
bare name and the explicit item ID must still select the same socket.
ASCII Inventory and Identify rows share the disclosed noun with the item
pickers: known condition and curse belong in the name, not only in the
details. Keep the unknown twin and exact last-known-zero controls.

The paged projectile picker labels only exact items from an accepted
server page. Exercise two same-named ammunition stacks on different pages:
one shows its known +0, the other shows no qualifier. Selecting the
second page still sends the exact launcher, socket, and second stack.
Checking the later aim prompt alone would miss damage to the picker.

## Sight restoration needs an effective-perception witness

A real Rogue utility-potion encounter restored sight without reporting it.
Check blindness before a paid dose, effective sight after it, and exactly one
event-time line in live output and source-free History. Exercise two distinct
cures. Retain a sighted control and a drink that clears one restriction while
another still prevents vision: condition removal alone cannot prove a cure.
The observation must still preserve an unknown potion's existing appearance.

## Waiting broadcasts after a disconnect cascade

A real WebSocket reset/shutdown test in Linux CI exposed a production panic:
a waiting notification could disconnect a controller, whose control-loss
update removed another recipient from the same broadcast. A local Service
test fills both output queues to trigger this cascade without timing. It
checks control and waiting updates for observers visited before and after
the removal, no duplicate waiting on another pass, and an unchanged tick.
This is distinct from an action-result broadcast: exercise both output
paths rather than using the outcome test as coverage for waiting status.

## Biome boundaries and disguised doors

A view across a biome boundary can contain a styled cell and an unstyled
neighbor. The observation helper used to give that neighbor the observer's
material. Keep both cells in the same test. Change only the style table in a
second test to exercise the decision to redraw a stationary picture.

A disguised closed door and an ordinary wall in the same opening must report
the same exposed faces. Comparing the two barriers from the same eye position
caught a zero face mask on the door. The world regression exercises both sight
implementations. Text and ASCII inspect the marks on currently illuminated
faces.

## Rogue birth sleep and save recovery

The first quiet turn in the real Rogue package let a selected bat roam before
hostile contact. Keep the paid wait and an awake control in the same witness so
the test cannot pass merely because no creatures were scheduled. Assert the
bat still occupies its recorded lair, and that the remaining sleep is unchanged
by a source-free reopen but decreases on a subsequent paid wait. Exercise both
Rogue variants; the styled variant also checks that biome dressing is present.

The new scenario field also changes the exact population-source contract. Pin
its current roster independently and retain the older diagnostic's exact
awake-only output rather than teaching the source matcher to ignore unknown
fields.

The seed-47 bot run also caught a freeze invariant that the short live witnesses
missed: a sleeper's ordinary turn can be overdue while its wake timer is still
valid. Freezing now stores a nonnegative ordinary readiness delay without
advancing the wake timer. Keep the far-from-lair streaming and return-after-save
checks; merely checking the client's disconnect misses the server failure.

The forced dark-maze route's first-pass sweep exhausted after wake rolls
changed the check stream. A missed Search does not prove an opaque boundary
contains nothing. The diagnostic can retry observed, reachable boundaries
within its existing action budget, without consulting secret terrain.

## Foreground walls and linked biome rooms

In the north-facing pillar fixture the player can see a creature past a pillar.
Removing the creature from the original frame changed none of the 289 sampled
torso pixels. With the intervening pillar lowered, all 289 changed. A slit
split the foreground wall on all 21 sampled columns in the original frame.
Closing the cut surface removed the slit from every sampled column. The same
fixture checks the creature from the opposite heading.

In Cinder Tube, six pieces of the Old Cistern's west wall appeared as paving
beside the stair. The same six cell keys reappeared as upright masonry after
descending. The native route checks the supporting stone in two rows of the
volcanic floor and the open headroom in the cistern. The world test also
checks that a physical vertical portal can still expose its opposite rim.

## Combat capture and release-owned effects

An ordinary ability opened a diagnostic record before its known target
resolved. Physical projectiles and directly consumed effects also used the
trace observer but never opened a record. A live fixture distinguishes a hit,
a failed attack roll, and a flight that never encounters a creature. Comparing
capture off and on uses the saved actor/item state and RNG, as well as rendered
Text action messages, rather than the unrelated opaque handles of separate
games. A separate paid self-Zap verifies there is no duplicate record for the
Identify prompt or answer. Existing multi-strike and directional-effect
witnesses still exercise their distinct resolution paths.

## ASCII inventory detail wrapping

The word-boundary regression failed when the details window split a word
that could fit on the next line. Draw and scroll now share one wrapped row
count. The last line remains reachable even when word boundaries require
more rows than counting fixed-width character chunks. After a live item
refresh shortens the text, scrolling starts at the visible clamped row.
The actual-window fixture counts original inventory as well as added keepsakes.

## Pickup batch capacity feedback

One production defect on main failed two independent methods: the encoded
Service and native ASCII window both blamed an unavailable selected quantity
when two individually valid stacks overflowed the destination by one unit.
The Service control distinguishes a genuinely excessive source amount and a
smaller batch that fits exactly. The native witness makes an ordinary move
before selecting both piles and checks the refusal on the presented frame.
Neither the movement nor any item is rolled back or transferred by the
refusal. This does not qualify automatic pickup or projectile provenance.

The same capacity fixture exposed a separate History gap: both actual-process
methods failed on the missing line after a genuine queued refusal, not on
setup or the live message. Independent controls cover pre-admission rejection,
source-free checkpoint and journal recovery, and a control handoff without
showing the explanation or its cursor to a same-account spectator.

An ordinary scripted Throw process exhausted the player's Focus, proving
admission and an unfunded execution at the same tick with no resource or
inventory change. Live delivered the typed reason, but the matching History
row was absent. The regression checks the same reason after journal replay
and excludes its row and anchors from a same-character spectator.

A server History projection fixture reproduced a separate one-line early
return on a synthetic record with multiple eligible facts. The requester
retains both reasons on one row, a successor sees only character-scoped
facts, and a same-account spectator can neither see nor anchor on the row.
The Travel variant verifies composition when both facts follow the character.
This is a projection regression, not a claim about which actions co-occur.

A separate server/client witness covers partial melee disclosure. The
attacker begins a normal strike, then hallucinates before the target moves
out of reach. The target remains trackable under the same reference, but
its name is absent at settlement. Live and reopened History keep the generic
reach explanation without exposing a name to the attacker or a private row
to the spectator. Fully disclosed, hidden and genuine miss fixtures remain
independent checks.

## Saved map height and refresh navigation

On a multi-tile chart, changing height jumped from the eastern tile to the
western tile even when the same eastern area was drawn above. Height changes
now prefer the same known tile and otherwise the closest disclosed tile in
that component. A separate client test withholds stale chart rows across an
observation change, then preserves the selected height only after freshly
validated rows reproduce the same saved drawing. An actual new survey opens
at the beginning, with no player mark inferred from either sample.

## Repeated chart selection and stale transport output

One production defect reproduced in the ASCII input reducer: selecting the
same chart again on an unchanged picture reused the same query, so a delayed
timeout from the first attempt cancelled the second. The regression selects
through native reducer inputs, proves both queries match, and distinguishes
the cancelled attempt from the current one without changing the game snapshot.
A separate worker check withholds stale terminal output during a new load.
The real socket continuation test preserves the active page cursor in the local
timeout event and verifies that no action is sent. This qualifies only existing
chart loading; it does not qualify the saved-floor catalog or a native window.

## Saved-map layouts and undisclosed portals

The historical Mapping acquisition's physical projection could place two
charted areas on one panel using a portal neither endpoint had disclosed.
The read-only display now uses matching directed observation evidence, does
not emit an empty uncharted panel, and leaves the stored acquisition and paid
terrain effects alone. The native witness reads an ordinary scroll, verifies
two wire and window panels before approaching the portal, then checks that the
same acquired marks share a panel after ordinary discovery and source-free
reopen. A Service regression checks repeat reads of an admitted first page
reuse its layout without reviving a completed cursor or bypassing a stream reset.

## Starting loadouts and unexamined found gear

### Charge memory at capacity

Two paid-Identify regressions exercise the 4,096-record limit. The reclaim
case includes a genuinely removed device, a dropped empty device, and a
device in a detached region. Choosing a new device reclaims only obsolete
records, keeps the known zero and detached balance, and yields the same
knowledge after reattachment and checkpoint restore. When all stored
devices still exist, the picker only offers the stale remembered device;
rejection of an unremembered device does not spend the paid choice.

A real first-frame fixture checks a fully known starting wand beside a later
copy. A matching type name is not evidence that its remaining charges are
known. Both states survive replay, and the Identify menu offers only the copy
with something left to learn. The equipped Rogue kit supplies a separate
witness for known armor condition and weapon enchantments. The First Dungeon
blade exercises the region-carried path with no character loadout; it was
missing full instance knowledge even after the loadout-only fix.

When loadouts gained full knowledge, two existing curse/Identify process
fixtures still used loadouts as a shortcut to unexamined items. Both now
acquire their items through ordinary pickup. Wearing armor measures its
reduction, so the removal failure compares the numbers before and after, and
checks that the failure reveals the curse but not protection. Paid Identify
then reveals protection; the spare still does not reveal instance facts.

Extending the rule to region-carried gear exposed three stale interaction
oracles: the equipped ring is now known, and initially carried test potions
are no longer unknown. The interaction fixture places its two same-looking
potion stacks on the floor. Ordinary pickup restores the original ambiguous
choice and consumption witnesses without hiding legitimate starting knowledge.
The native test measures equipment and consumption from the post-pickup tick.

Detection and Hallucination process fixtures likewise acquire unknown stock
from the floor. Keep the original paid durations, replay, hidden-identity and
exact guise assertions relative to the later play boundary. The low-level
fixtures are unchanged. Wire item samples obtain an unexamined sword through
ordinary pickup before capturing its later exact identification. The edible
affordance fixture also obtains an unexamined meal from the floor; the peer's
shorter turn preserves the original suspended paid-work and privacy checks.

## Magic Mapping and an already-hydrated viewport

A paid read already saved a historical chart, but the server did not add its
terrain to ordinary memory and the client did not requery a window it already
considered covered. The client first-red isolates the missing query. The
native fixture hydrates first, then verifies a mapped-only cell enters the
ordinary wire projection and appears as remembered terrain, without a move
or exposing the item hidden there. It survives a real save/restart. The
repeat-read check also caught unchanged-effect narration being suppressed;
the final control expects the specific no-new-terrain cue, while opening a
historical chart remains a read-only action.

## Explicit status and ordinary narration

When suppressing routine preparation and recovery feedback, keep one full text
Adventure test that exercises explicit status, self-examination, and an ordinary
room description separately. The integrated suite caught an obsolete expectation
that explicit diagnosis would never show a recovery count, although the new
contract requires it. Updating that expectation did not relax the controls that
keep timing out of ambient description and self-examination.

## Scroll identification and sensory feedback

The live Rogue ASCII read caught a committed knowledge change that reached
Discoveries but did not name the scroll in the paid result. Keep the control
scroll witness alongside the effect-dependent simulation check: require one
reader-owned event-time line for the first learning, no repeat when already
known, and the cursed scare-scroll wail without any identity disclosure.

### Trapdoor opening and fall are separate

On baseline `06525409`, the occupied-landing and already-open-lid tests
proved that the topology and gravity were correct before failing their new
narration assertions. This was one missing-feedback defect, seen by two
methods: an occupied landing should narrate the opening alone and a later
entrant should narrate the fall alone. Keep both controls; a success-only
fall cannot rule out emitting both messages at the initial contact.

### Teleport contact and relocation feedback

The authored teleport-trap Text process spent an ordinary east step and
reopened the resulting journal on baseline `f0c8360d`, but failed the
immediate relocation narration assertion. The matching simulation fixture
requires an actual same-floor relocation before checking sensory wording.
Keep the no-landing control: learning that a cell contains a trap does not
establish that it moved the player, and a failed relocation must not draw RNG.
The Text process also checks that its one live cue is recorded and restored
from the journal, with no trapdoor wording.

Teleport visuals exhausted the same raw-event and observer-receipt limits as
gameplay. The regression fills the last required slot and the last required
binding independently. The separate bounded visual allowance preserves both
required caps; exhausting the visual allowance still commits relocation and
its ordinary feedback. Checkpoint restoration verifies both visual counters.

## Projectile selection and empty ammunition

The live ASCII depletion test caught a distinction missed by the model
fixture: a fully scanned empty first ammunition page returns a server refusal,
whereas an empty terminal continuation is a valid page. Both paths now report
that no compatible ammunition is available. Keep the live exhaustion witness
and the separate paged model witnesses. The existing exact-preview model test
also needed to pump the automatic selection after the ammo reply rather than
press Enter; it still checks the full launch invocation and cancellation.

The moving-target aiming regression must spend the peer's turn after the
shot is admitted but before the shooter is ready again. Queuing the peer's
move after the shooter is already ready waits on another shooter action and
cannot test consecutive shots. Observe the moved target and the consumed
ammunition before reopening the cursor.

## Equipment shortcut and observation reconciliation

The empty-hand swap tests couple exact requests to new observed equipment
pictures before asserting the local designation. Changing equipment under the
old snapshot identity is rejected by the stream validator; fixture updates need
a new snapshot identity. Keep the live read-only admission count and the
offhand-only fixture: a later matching socket is not the socket Wield uses.

## Disclosure and observation boundaries

### Event-time sighting absence, 5 November 2026

Published baseline `5c87b5719` measured time since arrival instead of time out of
sight. Two independent ASCII witnesses caught one production root:
`event_time_sightings_measure_absence_from_latest_departure` and
`model_outcome_sightings_use_departure_time_without_refreshing_the_picture`.
The latter applies real `OutcomeFacts` without refreshing the visual snapshot.
Recording each disclosed departure tick fixes the root; repeated-cycle, reset,
identity and silence assertions prevent a first-encounter-only fix. These were
local debug witnesses, not native-process or cross-platform qualification.

### Authoritative effect disclosure and observed lifecycle

Existing magic-item privacy and unpublished-observer tests exposed two
production defects during development: non-source observers received spatial
effects before their ordinary observation commit, and restricted/unknown device
sources leaked events through anonymous geometry. Delivery now requires both
ordinary observation proof and the event-time source license. Keep those
assertions independent of rendering. A fixture that omits its observation
boundary must establish that boundary, not weaken the publication guard.

Synthetic populated public-effect snapshots exercise protocol/client lifecycle
contracts. At this checkpoint the live server emits an empty persistent-effect
list: synthetic start/update/end, cloud, cone and burst witnesses do not prove
live lingering-cloud gameplay or world expiration. Retain that distinction when
extending producers and clients. Positive headless fixtures must use protocol
position ordering and licensed appearance cues; correctly rejected unsorted
cells or anonymous elemental cues are fixture errors, not failed delivery.
Invalid anchors and timing remain deliberate negative cases.

The ASCII regression review found ambiguous repeated portal cell keys and ray
orientation retained from an old frame. Rendering now omits ambiguous keys and
uses directional glyphs only between uniquely mapped adjacent cells in the
current frame; missing or disconnected neighbors use a neutral marker. Keep
regressions for duplicate keys, ordering, rotation and lost neighbors. This is
a presentation defect family, distinct from the server-disclosure defects.

Desktop playtesting exposed generic flash narration on ordinary melee and
Search, separate staff preparation/completion messages, and a short-range ray
that disappeared before the player could recognize it. Actual-process
regressions reproduced the unwanted flash and redundant zap messages before
the fixes. Keep wording expectations current in both client suites and retain
their authority and privacy assertions. Keep model tests for ray progression
and its terminal hold. Live recordings measure how
long the glyphs remain visible after delivery; server event timing alone cannot
establish that presentation interval.
History and disclosure tests use a non-basic ability with a visible target
effect to retain their geometry and authority witnesses. The condition test
checks the remaining melee ability receipt, including actor, target and outcome.

The same review reproduced a diagonal doorway attack refused beside one wall,
plus an out-of-reach refusal that omitted repositioning guidance. Horizontal
diagonal melee now shares movement corner clearance. Keep the doorway process
witness and cached-contact tests that move a blocking body into and out of the
remaining open side. Verify both attack admission and the informative refusal,
since a correct reach predicate alone does not establish the player's feedback.

## Resource ownership and asynchronous clients

### Bounded deferred ingress

`runner::stalled_ingress_tests` reproduced one deferred-ingress ownership root
against baseline `6fab91097`: exceeding the independent 256-request bound,
retaining disconnected work, and losing real-transport query liveness under a
stalled writer. The correction caps admission, reclaims disconnected work and
preserves surviving FIFO and accepted receipts. Keep the real transport witness
alongside in-memory bounds, retry-at-overflow and save-becomes-overdue cases.
These establish bounded request ownership, not total retained bytes or an RSS
improvement. The original [first-red job](https://github.com/KCall360/thresholds-of-ruin/actions/runs/42098728533/job/127495738606)
is historical evidence, not current-head qualification.

A recovery fixture also failed while establishing its accepted receipt, before
it reached overload. Establish that receipt before locking the writer and expose
setup output on failure. That fixture repair is not another production root.

### Observe the intended completion boundary

Cross-client projectile, disconnect-picture and earned-route fixtures exposed
why acknowledgement, admission, action completion and visible-picture commit
cannot be treated as interchangeable. Wait on the boundary whose contract is
being asserted; retain earlier-boundary tests when they intentionally exercise
paused, rejected or concurrent work. Increasing a timeout or waiting until an
unrelated later frame can hide the race the test should detect. The [testing guide](testing.md) describes supported drivers and lifecycle
boundaries.

For Rogue cohort reports, exercise intermediate phases before reporting a Search
outcome. The admission-floor fixture originally went straight to resolution or
failure. Adding a started and a queued observation made both counts fall to
zero. The parser now keeps each admission floor until a terminal phase arrives.
The fixture checks trace accounting across floors. It does not measure how
often this sequence occurs in campaigns.

## Preparation witnesses and actor-copy contracts

A first design for reusing preparation witnesses across awareness edits held
each party's shared actor record in the stored entry and compared everything
but awareness. Three existing copy-count contracts in `strike_tests` caught it
during development, before publication: holding a record made later writes copy
the actor table (5 copies instead of 0 in one, 3 instead of 2 in another). That
is one root cause in three distinct methods. The accepted design compares
substance stamps instead and holds no records; the three contracts pass
unchanged. Equal gameplay counts alone would not have shown the regression.

The extended [TLA+ reuse model](../../specs/tla/preparation-validity/README.md)
then showed that a stored clock span must contain the clock it was recorded at.
A creature's change can pass unsettled, so a span taken past it would accept an
earlier clock with the old projection. Two regressions failed at their intended
assertions before the fix. That flaw was found by the model, not by an existing
test, and was never published. Mutation sensitivity is separate evidence: of 13
Rust mutants, one (treating an unproven clock as always stable) first survived
and is now caught by an inline test of party matching.

## Procedural models: independent geometry and visible quality

### Test emitted surfaces, not only recipe parameters

Equipment development exposed corner-only clearance passes that missed cell
interiors, and attachment tests that inspected a joint path bypassed by cached
hand meshes. Use emitted faces and the actual scaled attachment chain. Retain
positive shape/width checks alongside clearance: flattening or inflating cloth
can avoid collisions while destroying its intended appearance. A visor oracle
at brow height missed covered eyes; test the actual anatomy across body variants.
These are lessons about test independence, not a claim that all outfits or
continuous motion have been visually qualified.

Native foot pigment isolation caught a false skin-colored boot shaft on bare
Troll/Nymph feet. Preserve both the negative shaft witness and positive foot,
calf-binding and equipped/restored controls across body variants. Multiple
figures or sampled poses are witnesses of one root, not separate bugs.

The bat and kestrel could finish a fall balanced on a buried wingtip while
their bodies stayed suspended. The grounded-fall witness samples real emitted
mesh vertices in both mirrored falls: torso contact at rest is independent of
minimum height across all body parts during the drop. The living-flight control
still excludes planted feet. These sampled poses and manually matched native
views are not a continuous collision or gameplay-flight guarantee.

The Medusa did not turn the front of her serpent crown toward her gaze target.
The witness samples distal emitted geometry in the head's frame at rest,
contact and release, so the actor merely leaning forward cannot pass. Keep
head aim separate from scalp attachment and crown-side checks. Native views
review the silhouette across poses and angles; the reach witness does not
prove continuous separation of every pair of serpents.

The grounded Emu could hold its head above the floor while its flank sank
through it. Check the emitted head and feathered torso separately in both fall
directions: rolling the neck fixed the head but left the flank below the floor
until the torso support changed too. A settled-pose check does not certify the
rest of the fall or every feather and toe.

Dragon and griffin tails could remain raised after the flank had settled.
Measure both the distal surface near the spade or tuft and the minimum over
the whole tail on both fall sides. This catches a raised tip even when the
root is within ground reach, without passing a fix that buries part of an
asymmetric tail. Native views cover sampled poses, not continuous contact.

Vampire and wraith used their fixed equipment fists to mime a grasp even
though their open free hands were already modeled. Measure reach and recall
of the same wrist relative to the torso so a body lunge cannot pass; use
native ability frames to verify the visible hand silhouette. This does not
assert combat hit timing or target contact on the server.

The Jabberwock's shoulder swing passed even when its claws faced up at
contact. Measure palm orientation through the actual forearm and wrist,
and judge forward reach and side separation in the actor's heading rather
than a fixed world direction. The native opening strike confirms the
changed silhouette, not the follow-up strike or combat resolution.

For multiple death motions, test the selection buckets independently from the
timing and visible poses. A long animation can pass its pose tests but still
disappear under the scene's old corpse deadline; the scene witness exercises
both transient bodies and those claimed by a disclosed corpse. Drive the
actual animation and cleanup together at ordinary and low frame rates:
elapsed time can outpace the capped pose clock. Distinct family motions
converge on the same settled poses, separate from server death.

The bat and kestrel formerly shared a talon-first lunge, although the bat's
authored fangs had no moving jaw. Witness the bat's hinge opening and
returning, and compare the whole native swing with the unchanged kestrel
control. The silhouette and pose tests do not assert that an attack lands.

The Xeroc ambush shut its jaw as the body reached forward, and the resulting
shell travel slid its short pads. Sample at presentation contact, not merely
at the windup: the advancing head must still gape, the supports must stay near
their rest placements, and the jaws should clamp during follow-through.
Matched native views separate this from the unchanged ordinary bite; they
do not test gameplay disguise release or combat contact.

The Adventurer's equipment tassets hung below the fitted belt even at rest,
and their hip-frame attachment opened a larger gap when the torso bowed.
Sample actual emitted waist-edge points in several front sectors and move the
witness into the posed belt frame; measuring against the hips can miss a
detached opening. Native comparisons preserve the lower green lining and
split, while separate thigh tests still own lower-panel clearance.

The Troll's scripted scalp scratch lifted a fist only to chest height.
Compare the emitted free-hand fingertips with the posed upper scalp across
different body builds, not the arm's angle alone. A shoulder lift can test
green while the gesture remains unreadable. The geometric reach check does
not establish clearance by itself; inspect matched approach, contact and
release from the front and the moving-hand side, including glove coverage.
Keep separate controls for headwear and active strikes. The later
occupied-grip regression first failed with a closed left grip at the
scratch peak: a mace swung up and the shield obscured the Troll's face.
The scratch now requires both the composed scalp exposure and open left
palm capability. Check left-only, dual and shielded grips against their
ordinary idle poses, and keep the right-weapon-only pose identical to
the unarmed pose.

An Orc's idle knuckle crack also raised its held weapons. This requires
actual grip availability, not just a mesh shape: its native fists stay
closed even when empty. Attach real held-item roots in the native test
without a fake game-state map, and verify that removing them restores
the fidget. Isolate the authored motion from small ordinary stance
differences in the full renderer. The shared socket query also runs during
explicit pose refresh and covers studio attachments; the availability
rule also treats a mounted shield as occupied. Two-handed fidgets require
both grips; one-handed gestures require their own free grip or open palm
and leave the opposite grip and independent body motion alone. The idle
dance uses the same
availability rule. Matched studio views illustrate weapon carriage; they
do not qualify every prop or action combination.

Once the occupied-hand guard was in place, the unarmed Orc still
raised two disconnected fists (first-red slender hand gap 0.318 in
torso units). Fit the shared arm-reach solve to the cached emitted hand
bounds, including gloves, and measure the opposing mesh supports at
the contact beat in the torso frame across six native and two armored
builds. The hands must approach and separate again without the arms
crossing sides. The fitted contact layer yields to a playing antic,
action or reaction. Matched front and oblique native/armored views
confirm the pose; separate held-prop and scalp-scratch controls
preserve the ordinary equipment and Troll gesture.

The extended idle review exposed a sword drawn across the chest by the
right hip pose and a mace lifted toward the hair and mouth by the left
flirt gesture. The isolated antic regression first failed on the right
weapon at the hair-twirl beat. It samples hair-twirl, kiss and blow with
right, left and both props, a closed palm and a shield. The occupied
hand must retain its incoming pose, while the opposite free gesture and
the hip, torso and leg beats remain the same. The unarmed flirt tests
and ordinary-idle lane prevent suppressing unrelated motion.

The Flytrap's death pose kept its roots planted but put the lower lobe
through the ground. Measure both emitted lobes, including their teeth, along
the entire fall for both lean directions and all three death timings. Checking
only the head joint or the final root position misses visible penetration.
Require the settled rim to reach the floor, not merely avoid it, and keep the
living bite's reach and ordinary clearance independent of the death pose.

The Royal Bride's veil kept its crown attachment through the fall but
the terrain hid the trailing sheet. Measure weighted mesh vertices for the
cloth, border and settings in posed floor space rather than only checking
joint motion. A fixed tilt and lift cleared the ground but left too
much cloth hovering. Require some of the train to rest near the floor and
retain independent witnesses for the unchanged head anchor and shared mesh
with per-wearer skin joints. Native views are still needed to judge the drape.

### Retain failed optimization lessons

A contour-query shortcut reused the last crossing interval and found a different
support branch near an aperture. Comparison to the retained full-width reference
found a 0.754 mm displacement; the shortcut was rejected and the accepted fitter
restored. Keep the nine-profile, bilateral contour regression with its original
five-micrometre bound. This was not a requirement for pixel identity, nor evidence
of a speedup. Simpler code is not equivalent code unless the independent contract
holds across the parameter space.

Panel endpoint-row reuse reduced deterministic fitted-point evaluations while
paired timing remained inconclusive. Those counts are not SDF-query counts or
FPS. The earlier bounded panel-clearance correction incurred a measured local
construction-time tradeoff (about 9.81% median total overhead in that comparison);
subsequent query reuse did not establish that the cost disappeared. Keep exact
output, clipping, offset and supported/missing-transition witnesses, and report
construction cost separately from per-frame performance. See the
[performance policy](performance.md) for measurement provenance and comparison.

### Animation budgets during population changes

A cloak pacing review found that reducing both the scheduled slot and each wearer
ordinal modulo the previous population repeated a slot when new wearers arrived.
The first crowd frame and return from an empty scene could therefore fit every
cloak despite the one-wearer budget. Match the selected ordinal exactly instead.
Retain startup, growth, empty-return and multi-frame interval/population controls
alongside the stable-crowd fairness test. Extracted pure scheduler regressions
established the failure and corrected counts. The native Cargo owner run passed
all five scheduler tests, and the broader animation selection passed 26 tests.
These runs do not qualify visual cloth appearance or frame-time improvements.

### Background hair results across presentation resets

A deferred hair solve owns state and a separate mesh-write payload. Resetting
only its returned state left callers able to publish the pre-reset payload.
The native regression first failed on that stale payload; receipt after reset
must return the state without mesh writes, and a subsequent solve must still
succeed. Retain the normal background-versus-inline equality control. This
qualifies result invalidation, not a rendered scene transition or cloth quality.

### Hair dispatch ordering under a worker budget

The hair dispatch selector partitions to the available-worker prefix before
sorting that prefix rather than sorting every positive-wait wearer. Its oracle
retains the previous stable full sort: descending `total_cmp` priority, input
ordinal ties, unchanged eligibility and empty, partial and oversized budgets.
NaN/infinite distances and equivalent priorities remain ordering controls.
Isolated selector comparisons do not establish animation frame-time or FPS gains;
the waiting population and selection vector still use crowd-sized storage.

### Existing cloth defects and qualification limits

The recovery audit found two existing cloth failure families across nine methods:
cloak/mantle collar fit infeasibility and skirt/thigh face crossings. Exact-main
debug reruns matched the recovered-source failures. They were not recovery
regressions, but were not passing tests either; release repetition did not supply
an exact-main release comparison. The
[handoff failure inventory](../plans/procedural-model-handoff.md#known-failures-and-verification-scope-13-november-2026)
retains the named failures and bounded qualification. This historical comparison
is not a claim about later revisions.

The native verifier was blocked by display/socket setup, separately from those
geometry defects. A successful 3D smoke check did not execute the failing suite.
Keep native image review, geometric tests and CI smoke labels distinct. Sampled
rest/walk captures do not prove continuous motion; numerical clearance alone
does not establish art quality.

Other historical limitations must not disappear with the execution diary: the
padded-glove review left four knuckle pads and an oversized cuff unresolved;
panel review left Mage waist gaps and Knight neckline issues outside its scope.
The sleeve review did not establish a new hole or a continuous-joint cloth fix.
These are retained limitations of those reviews, not newly verified failures or
claims that later work has resolved them.

### Short-garment posed fit, November 18

The unchanged native short-skirt/tasset owner reproduced the existing thigh
crossing defect: all three resting layer cases cleared, but six walk/strike
cases contained 1,507 crossing triangle pairs. These are samples of the existing
root cause, not 1,507 distinct defects. A shared, instance-owned thigh-following
field reduced those sampled crossings to zero without changing joint poses.
Matched front, quarter and rear captures retained the skirt silhouette. The
first candidate lifted cloth through the belt; an upper-attachment regression
and matched rerender rejected that version before pinning the attachment band.
The authored front slit remains, rather than deleting or closing panels to hide
contact. Ordinary construction, layering, ownership, immutable-rest restoration,
scene remapping, topology and shared-material controls accompany the change.
Robes, long garments, aprons and separately fitted Orc/Troll hip decorations
retain their existing owners; the bestiary Red Arcanist stays on its fitted robe.

This is focused native geometry and sampled image evidence, not continuous
collision certification, a full native suite or hosted CI qualification. Existing
cloak and belt issues outside this slice remain unresolved. Initial OpenGL
capture failed its depth shader; software Vulkan produced one image before the
process was killed. Extending the existing software DX12 frame wait to software
Vulkan passed a first-red backend-selection regression and completed the matched
capture runs. Hardware/backend exclusion controls remain. No hardware timing or
performance improvement is claimed from that capture fix.

### Baldric stand-off from the torso

A Ranger fit witness samples emitted strap faces against the retained torso
support rather than trusting the already offset ribbon path. The old maximum
exceeded 0.017 model units against a 0.012 bound. Deriving the fit from the ribbon thickness
plus a small allowance corrects the excess while leaving the cloak's reserve
and the heraldry overlay intact. Existing loop, fold, buckle, apron, and
layer-order checks cover the adjacent contracts. Matched visual samples support
the closer fit; they do not establish universally flush contact or continuous
clearance against every piece of trim.

## Fixtures, tooling and evidence integrity

### Performance evidence locations

`EntryFormat.test_raw_location_rejects_normalized_path_escape` caught a validator
that accepted paths normalizing outside the project. Check each percent-decoded
path for dot segments, backslashes and control characters, while retaining safe
encoded names and ordinary dotted filenames. Many adversarial encodings exercise
one validation root, not many defects. This was local tooling validation, not
evidence that an asset was fetched or a published ledger was exploited.

### Schema and process fixtures

Wire/save changes need production-writer recordings, exhaustive-enum updates and
all client constructors updated together. A missing constructor field or stale
recording is setup/schema maintenance, not a gameplay regression. Preserve exact
identity, privacy, historical-memory and source-free recovery assertions when
updating expected cosmetics or approved contracts.

Server performance work encountered both a new fixture assumption and an existing
test API migration. Causal/display migration also exposed recorder-fixture errors,
a zero-test selector and disk-guard interruptions. These are not additional
production defects: fix the premise or harness, reject the zero-test result, and
rerun the registered owner. A compiler interruption with no terminal result is
neither a successful build nor a behavioral test failure. Keep such execution
details with the corresponding verification record rather than accumulating them
as new findings here.

### Engine-assigned family blocks, 28 November

Removing the authored `base_region` from procedural families (the engine now
assigns each family's identity block) left Python package generators, an
offline-authoring oracle, a stair-pair fixture and the frozen earned-route
comparator still writing or reading the field. **Stale/unupdated tests:** one
root cause, 26 distinct failing methods across 11 process-test owners, and 52
failed method executions in the PR's Linux debug and release Python
partitions. The Windows partitions failed the same methods; their executions are
not counted here.
The engine rejected each package with ``unknown field `base_region` ``, so no
gameplay assertion was reached. The generators now omit the field. The oracle
and stair fixture use the block the engine assigns. Comparator baseline v48
records the one-line source adaptation with a transition receipt, leaving v47
untouched. Rust tests had been migrated with the change, but its focused local
checkpoint left out the Python process tests that build packages. That
omission, not the contract, caused the failures.

### Save format 79 storage changes, December 4

Deriving entry IDs from per-open keys first wrote the new key while opening a
save. **Production defect, caught during development:** a save that the engine
then rejected had already been modified. One root cause failed 11 integration
test methods. The key is now written by the storage
worker, in its own transaction, before the first commit. Opening alone writes
nothing; `storage::tests::reopening_derives_stored_entry_ids_and_starts_a_fresh_key`
asserts the file is unchanged.

Checkpoint size accounting still assumed the old frame: it omitted the new
24-byte header and relied on the removed trailer. **Production defect, caught
during development** by the exact-ceiling admission tests in
`chart_paid_session_tests`, which admitted a checkpoint that should have been
refused. Admission now counts the classified raw length and the frame header.
Other failures in this change were **stale/unupdated tests**.
Schema fixtures stored a record `id`, and a corruption test
damaged a removed `checksum` column. Each was updated to the approved contract
without weakening its rejection. The first version of the back-offset test
inspected wait records, which hold no entry references. That was a fixture
premise error, not a production defect; the test now uses a rewind receipt.

Hosted CI then found three omissions that the focused local checkpoint did not
cover. `scripts/rogue_route_replay.py` accepted only UUIDv4 entry IDs: one
**stale tooling assumption** that failed one process method,
`RogueEarnedRouteProcesses.test_fixed_seed42_earned_hd_reexecutes_with_exact_source_free_restore_and_gross_flows`.
Its unit fixtures now separate UUIDv8 entry IDs from UUIDv4 request and stream
IDs, and a new test rejects a UUIDv4 entry ID. Workspace clippy (not run locally)
rejected an eight-argument storage function. The 3D client's separate
`--locked` lockfile lacked the new zstd crates. Neither is a behavioral defect.

A later debug Python shard found one **stale fixture**:
`RouteResumeHardeningTests.test_authority_audit_closes_database_on_success_and_query_failure`
built a save without the new `entry_keys` table. The fixture now writes one key
row. The same shard failed
`RogueThrowingProcesses.test_text_carried_dart_and_shuriken_preserve_exact_pending_payload_after_source_deletion`
once: Focus was 1 of 2 after its eight Text waits. A Text wait could advance a
full 100 ticks or finish a shorter action recovery, depending on timing. The
storage change did not modify gameplay recovery. The fixture now uses elapsed
simulation ticks, budgeting 300 active ticks per missing Focus point and a
command cap for a stalled client. A scripted short-wait case failed at one point
under the old eight-command cap and passes with the tick budget. Zero-progress
and elapsed-time failures remain bounded. The real Text restore test still
requires the ordinary third two-Focus throw, exact stack changes, and preserved
source-free replay, with no fixture Focus grant.

### Tooling guards and native capture budgets

CI-owner probes exposed nested no-build guard assumptions in fixture shims. Child
fixtures now use their intended environment and mocks cover both dispatch
forwarding branches; version/audit, offline metadata and forbidden-command
assertions remain. This is harness isolation, not permission to relax the
production guard or replace actual-process assertions with mocked ones.

Native capture workloads can exceed GPU/readback budgets without a geometry
failure. Batching must preserve the exact ordered capture union and each capture's
causal prefix, while rejecting future events beyond the batch. A successful
render is still not visual acceptance. Keep the batching/schema witnesses
separate from the model and image-review evidence.

### Unregistered tooling test owner, 27 November

A full local Python run on branch `claude/code-docs-refactor-ovqedk` caught a
tooling defect introduced on that branch: a new architecture-check test class,
`test_check_architecture.MirroredSourceTests`, had no reviewed planner owner, so
the CI planner reported "unreviewed owner" and required full coverage. One root
cause produced six distinct failing methods in `test_ci_test_plan.PlanTests`,
with eight failed executions counting subtests. The class is now registered in
`ci_test_contracts.py` after a usage review, and all 23 planner tests pass.
Classification: production (tooling) defect, caught during development, after
it was pushed to the branch but before any merge. The same run's four errors
in arena-search owners were harness/environment failures (the isolated `optuna`
environment was not installed), not evidence about this change; all
four passed when rerun in a venv built from the hash-pinned requirements.
A later full run on the same branch failed one long earned-route process test,
`test_fixed_seed42_earned_hd_reexecutes_with_exact_source_free_restore_and_gross_flows`,
with `OSError: No space left on device`. Local build caches had filled the
session disk, and fail-fast left 3,334 tests unstarted. Classification:
harness/infrastructure, not a product or test defect. After the caches were
cleared, the full 3,553-test run had no failures on the same commit.
A second exhaustion happened later the same day: Cargo's incremental cache grew
by about 23 GB across repeated clippy, test and binary builds and filled the disk
during a selected process-test run. That run's log was truncated, so it counts
as neither a pass nor a failure. After the cache was removed, the same selection
was rerun; later builds in the session disabled incremental compilation.
Classification: harness/infrastructure. The full run on `0472df4` had
already finished before the disk filled. It ran 3,553 tests, and its only
errors were the same four arena-search owners, which failed with
`PackageNotFoundError: optuna`. All 17 tests in those three modules passed in
the pinned environment.

A selected six-module process run after the `advance_preparation` extraction
failed one method,
`test_projectile_process.ProjectileProcesses.test_ascii_secondary_weapon_stays_designated_when_swap_is_blocked`.
The inventory key returned no `inventory_rows`. The cursed swap is refused before
equip resolves, so the extracted equip step never runs on that path. The method
then passed six isolated runs on the same binaries.

A first diagnosis was wrong. It blamed the test for opening the inventory before
the window could accept a key, and it added the ready-frame wait that its
successful-swap sibling gained on 25 November (`1ad84e0`). With that wait in
place, hosted run 230 failed the same method again on `37c7e52`, in both the
Linux release Python partition and Windows release Python shard 2.

Root cause: a production defect in the ASCII client. The server publishes a
command's updates before its receipt. The Wield shortcut learns its removal's
intention only from that receipt, so it ignores a `Resolved`, `Failed` or other
terminal update that arrives first. `note_admission` also ignored the phase the
receipt carries. The swap then never advanced or ended, and its input stage
swallowed every key except Escape. A curse refusal can resolve in the admitting
commit, so the blocked-swap test hit this race; a removal that takes time does
not.

Classification: production defect (one root cause, one distinct method, three
failing executions: one local, two hosted; the platform repeats are not further
causes). The fix applies the
receipt's phase when it first names the intention. Three model tests in
`weapon_swap_admission_tests` cover a resolved removal, every ending phase and
still-running controls. Before the fix, the resolved and ending cases failed at
their receipt-phase assertions and the running controls passed. The readiness check
stays as an ordinary precondition, not as the fix.

A later run on `cda7ce01` exposed a separate driver error in the same method.
The final ASCII frame both reported the cursed dagger and satisfied every
readiness check; the first wait consumed it, and the second timed out waiting
for another frame. Wait for the refusal and readiness together before pressing
the inventory key. Keep the inventory designation and unchanged equipment
assertions. This is one harness cause, not another Wield defect. That second wait
was added on this branch, in `afcc2f0`.

### Headless fight wait read a compact frame, 27 November

A local run of CI debug Python shard 2 errored
`test_rogue_perception_process.RoguePerceptionProcesses.test_exploration_medusa_does_not_gaze_through_opaque_partition`
with `KeyError: 'state'`. The method passed three isolated reruns. The headless
client's stdout showed the cause. In compact background mode it writes a
`waiting` message without the derived state, marked `"state_omitted": true`.
`headless_fight_completion` indexed `frame["state"]` without checking that
marker, so a waiting message during a loaded run ended the wait with an error
instead of letting it read the next full frame. Other harness waits already
skipped compact frames.

Classification: harness defect (one root cause, one distinct method, one failing
execution). The predicate now returns false for compact frames. Its new unit
test failed with the same `KeyError` before the fix. Four other process-test
modules use the predicate and share the fix.

### Pre-existing 3D library failures, 27 November

A local `cargo test --manifest-path crates/client-3d/Cargo.toml -p tor-client-3d --lib`
on Linux (rustc 1.97.0) failed 20 methods on base `68bff10`, identically in
debug and release; 1,411 others passed. Bisecting the merge history:

- **11 stale tests, now corrected:** introduced by PR #87 (procedural model
  materials). That PR deliberately moved bracelets, armlets, earrings and
  necklaces from the `metal` builder to the new `gold` builder ("Adopt gold,
  glass, wood, steel, and chitin on necklaces..."), but bracelet, bracelet
  support, forearm plan, necklace and composition tests still read `metal`.
  They now read `gold`, and the layer snapshots they compare cover every
  bucket through `Parts::all_builders`. Three further tests were passing only
  vacuously, because their no-mutation and rejection checks never saw the gold
  layer. They now check it.
- **1 unresolved, from PR #86:**
  `garment_tests::breastplate_clears_emitted_underlayers_and_cloak_clears_plate_through_swing`
  passes at `8a083b1` and fails from `4ad85fd`.
- **8 unresolved, older than PR #86:** six `cloak::tests` and two
  `mantle_head_contact_tests` methods fail already at `8a083b1`. Production
  cloak fitting reports an infeasible radial fit by small margins (for example
  a 0.00018 collar deficit).

These nine are genuine fitting failures in independently maintained art
geometry, not stale expectations, and need that geometry's owner. Their tests
were not changed. Hosted CI runs only the 3D smoke check, not this suite.

### Documentation is tested behavior too

The documentation suite caught a renamed historical anchor still linked by a
creature plan and an obsolete protocol-version phrase presented as current.
Preserve stable anchors or update all callers, and label historical contracts as
historical. A test that correctly catches inaccurate prose is a documentation
defect, not a stale test to disable. Current format identities belong in the
[roadmap](../status.md), not duplicated throughout historical findings.

### Fitted accessory mounts and sampling

Crown settings lacked metal connections to their fitted bands, and crown/waist
jewels used global axes instead of their local support frames. Emitted-metal gap
probes and independent gem centroid/depth witnesses cover those defects across
support sizes and both body variants. Shared mounted ornaments now follow their
support; existing hair occlusion is not claimed fixed.

Conservative brow height windows, shared pouch grid samples and exact fitted-band
witness reuse reduce construction queries without changing support acceptance.
Retain full-versus-filtered hit equality, mesh/closure checks, and missing,
non-finite or excess-relief rejection. These are query-count reductions, not
measured frame-rate improvements or animation qualification.

### Native consumer receipt completeness

PR #6's native smoke succeeded but its evidence receipt omitted the explicit
`TOR_3D_TEST_BINARY` input. Recording that input repairs the harness without
relaxing the gate. The regression
`test_ci_receipts.ReceiptCompleteness.test_native_consumer_receipt_binds_the_selected_client_binary`
rejects the original incomplete receipt, accepts the repaired one, and rejects
reuse for a different requested binary. This is one infrastructure root cause,
not an accessory or rendering defect.

### Shared performance fixture schema coverage

The effects observation update missed the shared test-support performance JSON
fixture. Twelve integration methods failed during decoding because the required
`public_effects` snapshot was absent, before their trace-oracle assertions ran.
This was one stale-fixture root cause, not twelve gameplay failures. The fixture
now supplies an explicit empty snapshot; its schema witness verifies round-trip
validity and rejects omission of the field. Production decoding remains strict
and all existing expected-panic oracle checks retain their intended assertions.

### Hidden-contact spatial disclosure

The actual Service wand contract caught an invisible first contact being revealed
by the new ray endpoint even though ordinary combat receipts correctly hid it.
This is a production privacy defect, not a stale assertion. Ray and projectile
receipts now retain their actual stopping actor and require event-time target
identification before disclosing that path. The shared receipt regression covers
target-local, ray and projectile deliveries, later visibility and restored state.
The original Service assertion remains unchanged.

### Headless effect fixture reply ordering

Windows execution exposed the synthetic peer stamping a map reply with an old
observation cursor after sending an Outcome that advanced the stream. The real
client correctly rejected the mismatch. The peer now tracks the disclosed stream
cursor separately from the map's observation base. The real-process regression
forces this ordering and waits for accepted map output, rather than relying on
thread timing or ending the process before a stale reply arrives.

### Presentation-aware process fixtures

The nutrition process fixture's exact condition expectation needed the newly
required appearance/cue fields. A native ability-menu fixture also assumed the
message pager was empty after every action; added effect narration exposed that
assumption. It now acknowledges ordinary More pages and verifies each
acknowledgement leaves disclosed game state unchanged before opening the menu.
No gameplay assertion or pager behavior is weakened. The nutrition process check
passes locally. Native behavior remains for hosted qualification because the local
virtual display cannot open its socket; that setup failure is not a test pass.

The new spatial-receipt restoration witness initially tried to checkpoint before
sealing event observations. It now completes the normal observation transaction
before restoring; its hidden-contact and restored-state assertions are unchanged.

### Dependency update consistency

The SQLAlchemy 2.1.8 Dependabot update changed the hash-pinned environment but
left the sampler's strict allowlist at 2.1.6. The existing allowlist/requirements
contract test reproduced the mismatch (one failing method, one root cause).
The allowlist now matches the lock; additional witnesses reject a 2.1.6 installed
environment and retained history even with valid integrity hashes. This preserves
strict reproducibility rather than accepting mixed dependency versions.

The later grouped Python update in PR #75 reproduced that same mismatch on four
pins in one failing method. The CLI witness now uses the immediately previous
environment's real package tuple and still checks that rejection preserves the
input file. The separate CI usage admission failure was the reviewed manifest
drift check working as intended; the run did not reach sampler tests.

### Many-actor checkpoint fixture synchronization

Windows debug CI exposed one stale-picture fixture failure in the many-actor
retention/restart test. The action helper legitimately returned a started picture
at tick 13160; the final saved and restored picture was tick 13200. Captured final
pre-restart and restored payloads matched exactly apart from connection-local
snapshot/revision identifiers. The fixture now waits for tick 13200, completed
work and current input permissions before the save barrier. Exact restored-state
and history assertions remain unchanged. Two deterministic stream witnesses reject
started, observation-only and stale-permission frames and retain already-completed
pictures without waiting for another publication. Local process validation with
older protected binaries hit a rules-import setup mismatch; hosted execution on
the final head remains required.

The initial standalone checkpoint regression class also exposed the CI planner's
fail-closed unregistered-owner check (four failing planner methods, one ownership
registration root cause). The same two assertions now live under the existing
reviewed `test_process_harness.ActionCompletion` owner. Planner selection and
coverage gates are unchanged; no tests were dropped.

### Effect appearance descriptor reconstruction

The instantaneous effect wire round-trip test exposed one stale-oracle root cause
when `appearance` moved into `presentation.form`: its expected JSON path and its
required-field removal probe still named the old field. Both assertions were
updated to the new contract without dropping the missing-field rejection check.
One failing method appeared in two local executions; the focused three-method
wire owner then passed. This is fixture migration evidence, not a production
regression or full protocol qualification.

### Effects reconstruction: delayed observer receipt regression

An ordinary encoded delayed projectile release failed to deliver its frozen public
arrow appearance to a stationary attached observer. The new server transport test
failed once at its intended assertion, then passed after observer selection was
extended to newly resolved spatial events. The existing ordinary stationary Wait
fast-path regression also passed, preserving zero unnecessary observer receipt
work when no effect occurs. This is one production root cause and one first-red
method, not full effects, archive-compatibility, native-rendering, or CI qualification.

### Cell-bearing plan schema witness

The reconstructed cell-targeting simulation run exposed one stale schema oracle:
the strict ray-plan test still listed `direction` after the plan acquired the
closed `aim` record. The test now requires `aim`, checks its exact directional
encoding, rejects the old top-level direction, and retains every missing-field
assertion. This is one stale-test root cause and one failing method, not a
production defect or a weakened compatibility gate.

### Authored effect source placement

The combined real-process witness first failed during strict scenario validation,
before gameplay: two visual descriptors had been attached to same-named talents
rather than abilities. The fix moves those fields to the ability overrides in
both Rogue sources, preserving strict unknown-field rejection. A compiler-backed
regression checks the seven intended ability descriptions in both packages.
This is one authored-source configuration defect; the setup failure is not
positive gameplay coverage. Its process rerun and the new Rust regression must
be reported separately when executed.

## Scale-mail tip frame, 13 November 2026

`creatures::geometry::armor_parts::tests::scale_tips_point_down_and_lift_away_from_their_support`
exposed one production geometry defect: the scale outline stores its tip at
negative local Y, but its local positive-Y frame pointed downward and outward.
The resulting tips pointed upward and inward. The retained first-red regression
failed on the upward tip before the frame correction; it checks four cardinal
support normals, two row offsets and the closed five-sided plate topology.
This is one root cause and one distinct failing method, not eight defects.
The correction keeps the existing shared surface lattice and plate dimensions;
it does not change armor fit, layers, motion or cloth simulation.

## Effect playback and late cached instances, 15 November 2026

Fixed-tick native captures exposed two distinct presentation defects:

- Repeated floating-point delay subtraction left a blank frame at the eighth
  50 Hz tick between contiguous 80 ms cell hops. The ECS regression
  `creatures::effects::authoritative_tests::contiguous_hops_never_blank_at_fixed_tick_boundaries`
  reproduced that exact boundary. Integer `Duration` playback preserves the
  remaining time and removes the gap without changing disclosed geometry.
- A flying arrow reused after a ground arrow could cast a shadow while its
  visible surface disappeared. An isolated moving arrow and an elevated static
  arrow were positive controls. The CPU mesh was already extracted because
  procedural geometry is render-world-only, so the late cached instance lacked
  finite local bounds. The regression
  `creatures::effects::authoritative_tests::cached_projectile_meshes_keep_bounds_after_cpu_extraction`
  fails after removing CPU geometry while retaining reusable cached handles.
  Retaining small local bounds with each model fixes late attachments without
  retaining CPU vertex data or disabling batching.

Both regressions failed before their respective corrections and passed after.
Identical software-Vulkan captures confirmed the arrow surface reappeared and
that the eighth-tick gap disappeared; separated disclosures stayed separated and
instantaneous effects expired. This is local rendering evidence, not hardware
GPU, Windows or hosted-CI qualification. An earlier batch-isolation hypothesis
passed its structural assertion but did not fix the image; that ineffective
code and assertion were replaced, not counted as another production defect.
The capture-track schema test is feature coverage, not a third defect.

## Integrated format qualification, 15 November 2026

The reconstructed effects/targeting boundary records wire 72 and archive 70
with the real recorder and writer. A full protocol integration run found one
stale explicit revision oracle (`current_wire_protocol_revision_is_explicitly_pinned`)
still expecting 71; the correction changes that pinned expected version to 72,
not the version rejection behavior or message assertions. This is one test
migration issue, not a production regression.

Wire recording now has an explicit server-contract owner for the real paused
attack to drink replacement Outcome. Its selector test first failed because the
new factory did not exist; the actual server/headless case then passed, including
intention identities, potion consumption, elapsed tick payment and cleanup. The
original ASCII menu/narration method is unchanged and still graphical. Its local
run could not open a display and is not credited as passed; normal CI retains
that distinct UI coverage. The fixture was not synthesized from the expected
payload, partially exported, or recorded by a special hosted job.

## Headless recorder ownership, 15 November 2026

The utility and physical-projectile recorder selector tests first failed against
the old Text selectors. Dedicated headless process witnesses now provide raw
server samples after complete cleanup. The real-process checks reject any Text
or ASCII launch, and verify utility anonymous/persistent state and projectile
source queries, payment, exact dagger/arrow appearance, durable dagger recovery
and source-free reopening. Initial new projectile driver attempts failed on a
missing advancement overview and a misspelled wire aim tag; those setup errors
were corrected and are not production defects or regression evidence.

Text projectile and native methods are unchanged. The utility server scenario
is shared through explicit before/restored boundaries; its Text test still
asserts both status strings at each boundary. Recording does not claim Text or
ASCII verification. Other existing Text-backed recorder owners remain staged
migration work, not silently relabeled headless coverage.

The second migration slice moves Polymorph and Detection/Mapping recorder
selection to dedicated headless process cases. Both selector assertions first
failed against the Text-backed selections. Actual guarded recorder-owner runs
passed while rejecting any Text/ASCII launch: Polymorph preserves payment,
source deletion, exact captured-request replay and private-ledger exclusion;
Detection preserves nonempty/empty acquisition history, real paged Mapping and
source-free spectator reconstruction. All 36 pre-existing magic-item test
methods remain byte-identical. These are additional boundary ownership checks,
not newly discovered gameplay defects or reruns of the preserved Text tests.

The saved-floor extension exposed two separate gaps in this owner. The strict
transcript checker rejected the newly documented player point as a private
field, and Headless timed out after receiving the new catalog because shared
reply correlation had not registered it. Keep exact header checks, including
its aligned component, while excluding the point from frozen survey geometry.
The real recording now waits for the correlated catalog and records a present
point on a production chart. The recorder unit fixture initially failed
because it omitted both the new catalog exchange and player-point header. It
now verifies exact publication and rejects mismatched requests, branches,
acquisition ticks, and missing continuation points without partially publishing. This checks transport and recorder behavior, not a live
ASCII window.

The final ownership slice supplies headless Amulet, self-device, weak Drain,
hallucination, torch and discovery owners. Selector expectations first failed
against the presentation-backed selections. Original client test methods and
UI assertions are preserved. Guarded real-process recording succeeds without
Text/ASCII launches, including historical/visual state, payment and recovery.
New driver qualification corrected the torch fixture's held-light socket and
used the existing terminal-aware settlement mode for a verified Amulet victory;
these are setup/driver corrections, not gameplay fixes. The unchanged victory
assertions still require terminal success and the same carried identity.
Fixture bytes are not rewritten by this ownership migration. Complete recorder
qualification against the final integrated runtime is separate from these
individual-owner results and must not be inferred from them.

Following the test-architecture clarification, all remaining wire producers were
split from their Text acceptance owners. A complete local recorder run with a
global launch guard rejected any Text, ASCII or 3D client attempt and succeeded
using 41 real server launches and 74 headless client launches. All 82 server
sample kinds were retained, with 64 maintained client schema examples and nine
captured client queries. Ordinary protocol comparison then passed all 308
integration and 88 library tests. This qualifies genuine wire samples, not local
native UI behavior; the original presentation-client test methods remain intact.

### Server-only AI control stays headless, 16 November 2026

The autonomous self-defense owner still used Text solely for wizard arena
control. Missing that unnecessary executable exposed a harness/ownership gap,
not a failed gameplay assertion. The owner now sends the same step/resume
commands through headless and rejects presentation-client launches. Reservation,
start/resolution payment, exact restored resources, completion tick and surviving
condition assertions remain unchanged. A guarded Text-backed mutation fails at
the ownership boundary; the headless process passes. This corrects one test
owner, not every historical server test or any presentation-client behavior.

### Arena step acceptance is not preparation completion

A wizard's step schedules AI work. A separate observer could take its snapshot
before that work started, failing the free-grant lifecycle test before it
exercised removal, restart or rewind. Match the committed start of the expected
ability before inspecting preparation. The ordering regression rejects an
early Ready, stale snapshot, scheduling receipt and unrelated ability start
without testing the preparation fields the live cases independently assert.

### PR #11 full-profile Python feedback (2026-11-15)

The first Linux debug Python shard exposed eight distinct failing methods
(nine failures including both natural-roll subtests), not nine production bugs.
Two exact catalog oracles omitted the newly authored visual/style fields; their
mechanical definitions remain exact. Four process methods assumed an exploring
practice target stayed in touch range. Their local fixtures now explicitly wait,
without changing generic fixture defaults or production AI. After that correction,
the Text self/ally method exposed a second fixture defect: Mend inherited hostile
interaction semantics from its bolt template even though its AI hint was friendly.
The supportive fixture now explicitly authors non-hostile interaction; all target
selection, neutral refusal, payment/completion and restart assertions remain.

The native strength-loss witness submitted another action before inspecting the
rendered turn. CI retained the correct weakness message in the preceding turn's
log. The driver now submits just the strength-loss action and checks its rendered
turn before any later action can archive it. Native presentation qualification
remains required in ordinary CI, not replaced with a headless claim.

The Rogue round-trip oracle incorrectly equated the player's visible Wait with
the entire world's durable endpoint. Retained history showed two undisclosed
actors moving afterward. The oracle retains exact branch, tick, durable tail,
public subsequence and source-free restart comparisons, and now requires the
public endpoint to be a paid Wait. Any later entries must belong to other actors,
be scheduler-authored autonomous admission/start records, and have non-public
scope. Negative unit witnesses reject own-actor tails, public tails, wrong authors,
wrong work kinds and an unpaid or non-Wait endpoint. No save bytes or gameplay
were changed by these corrections.

Focused local requalification passed 19 catalog/history tests, 20 documentation
tests, both natural-roll subcases, headless and both Text self/ally paths, and
the complete affected Rogue walkthrough. The two native methods remain CI-only
in this environment. These are focused local results, not current-head CI.

### PR #13 performance ledger identity feedback (2026-11-15)

Linux debug Python CI exposed one tooling defect in one existing test method:
the new ranged-loot comparison used its hyphenated CLI key as the ledger workload
name, violating the established lowercase/underscore identifier contract. The
canonical ledger name is now `ranged_loot`; the `ranged-loot` command selector and
strict ledger validator remain unchanged. A new actual-CLI round-trip witness
failed before the correction and now checks the independent canonical name,
written counts/percentiles, raw hash, validation and duplicate rejection. This
is a performance-report integration fix, not a gameplay, fixture or timing change.

## Model consolidation on the November 15 main

A broad client-3D library run exposed 15 failing methods after focused model
geometry tests passed. Each failure was rerun individually on the changed source
and unmodified main `5b9299c4`; all 15 reproduced with matching panic details.
This isolates observed failures from the refactor but does not make the full
suite green or rule out untested regressions. The baseline full suite was not
rerun. The unresolved groups are bounded cloak/mantle contact, centaur cuff
probes, composition/belt selection, moving skirt contact and pile input. Retain
their assertions and investigate production, fixture and driver ownership before
changing them. Passing bitwise geometry oracles cannot replace interaction and
actual-motion coverage. No known failure is waived by this comparison.

### Four stale model/input expectations corrected

Three stale-contract causes affected four methods: two centaur cuff witnesses
sampled beyond the padded glove's actual wrist-plus-0.075 lip; the Sylvan
composition witness required a cloak for the deliberately uncloaked female
recipe; and the pile guard witness rejected the legitimate active device-cell
aim command. The corrected tests retain angular/body sweeps and clearance limits,
assert both female and male cloak contracts, and require exactly the intended
`ZapCell` command while preserving no-command guards for blocked input.

All four focused methods passed in the native candidate containing these test
corrections. Two additional proposed test corrections were not included: moving
the crossing-belt fixture exposed inadequate clearance, and correcting draped
sleeve ownership exposed another unexpected-metal composition. Those failures,
actual moving-skirt crossings and cloak/mantle contacts remain unresolved. The
four passes do not establish a green full suite. Production geometry, gameplay,
fixtures and thresholds were unchanged by this correction checkpoint.

### Composition arm-metal ownership corrected

One stale composition predicate omitted metal that existing cloth/regalia emitters
own: detached drape boundaries and attachment rings, Bishop cuff edge tubes, and
regalia epaulettes. The equality assertion now names those owners alongside plate
and armlets, rather than allowing unexpected metal unconditionally. The full
focused-and-seeded composition method passed locally through the previously
failing Sylvan and RoyalBride cases. Evidence is reused only for that contract
from a binary also containing unrelated, unqualified belt-motion tests; those
belt edits are excluded. No production source or geometry threshold changed.
Belt-motion and actual skirt/cloak contacts remain unresolved, and this focused
pass does not qualify the full suite or a rebuilt exact publication tree.

### PR #16 inventory and crossing-cord feedback

Current-head Linux debug Python CI exposed one integration omission in four
planner test methods: both newly added diagnostic validator classes were absent
from the explicit reviewed-owner registry, so complete-inventory planning
correctly escalated to full even for unrelated tooling changes. Independent
source/assertion/resource review classified the six synthetic methods as tooling.
Only their exact classes were registered. Added complete-inventory regressions
for reporter/shared-import selection on both platforms and unknown-class
rejection; verification-control changes still require full CI.

The corrected waist fixture separated ordinary belt coverage from actual
crossing cords. Unique-pigment equivalence and actual emitted-face tests exposed
cord penetration hidden by the former wrong accessory selection. The bounded
repair increases stations from 16 to 31 and center clearance from 6 to 8 mm,
keeping the 5 mm radius, three bands and bow. Frozen original geometry remains
an independent negative control; dense sampling across 72 combinations passed
with minimum 1.259 mm clearance, plus actual animated ownership and bow guards.
This sampling is not a proof of the entire continuous surface. Local evidence
covers ten focused owners/diagnostics, not a green full suite. Skirt and cloak
contact failures remain unresolved. The repair changes geometry and costs more:
isolated optimized-dev cord construction rose 94.6% faceted and 38.7% smooth;
software mesh projections are not native-render, full-costume or release/FPS
qualification. Those limits are not waived by normal CI.
### Split ranged-kit purpose loop (2026-11-16)

Production-roster diagnostics at the local rules63 checkpoint exposed one shared
eligibility/movement defect: a disclosed idle bystander blocking the remembered
first step to a compatible counterpart made an underfoot bow or ammunition pile
ineligible. A sidestep made the pair useful again and drew the seeker home, where
eligibility disappeared. Both Hobgoblin and Centaur repeated this loop with either
half underfoot; unobstructed controls acquired their normal secondary kit.

The correction retains existing loot choices as the first pass. Only its failure
allows bounded ranged-pair recovery, with pairing and movement consuming the same
completed disclosed approach cache. Unit boundaries cover unknown counterparts,
occupied/disclosed cells, frames, permissions, exposure, shared-budget exhaustion,
destination deduplication and order. Real-process regressions independently require
the initial pickup, both finite acquisitions, secondary equipment, no oscillation,
an unchanged idle bystander and restart persistence. Deliberate regression
first-red executions are not additional naturally detected test failures.

Short actual-roster tactical probes also found meaningful existing distinctions:
Dragon withheld an intercepted flight while Medusa's gaze remained usable, and
Rattlesnake/Vampire selected their native effects. Those observations did not
justify changing their tactical policies. Neither the kit correction nor these
bounded probes establish complete obstacle-aware pathfinding, globally optimal
combat, new interests for every creature, or whole-scenario completion.
### Production medicine collection versus use (2026-11-16)

Local rules 64 roster diagnostics exposed a collection/use boundary mismatch:
known Rogue healing and extra-healing potions were supported by item-care use,
but ground pickup and the carried reserve recognized only simpler pure-healing
specifications. Synthetic fixed-healing pickup tests did not cover the production
per-hit-die healing plus condition-removal definitions. Full-health Hobgoblin,
Yeti, Troll and Vampire fixtures consequently ignored known medicine; unknown,
already-carried and care-disabled controls behaved as authored.

A separate reserve classifier connects collection to the supported production
medicine without broadening legacy immediate-Drink priority or changing use
thresholds. The ordinary-discovery unit witness executes an unknown Drink through
admission and scheduling, verifies consumption and actor-private learned identity,
then tests replacement pickup. Real-process witnesses deliberately seed prior
actor knowledge, require one finite pickup with the remainder preserved, no
healthy drinking, unchanged bystander knowledge and restart inventory. Unknown
medicine and care-disabled Emu remain negative controls. Seeded process knowledge
is not evidence that autonomous creatures learn by experimentation; scenario AI
cannot be taken over through ordinary client control. Deliberate first-red
regressions remain separate from naturally failing test counts.

### Remembered pursuit through temporary occupancy

Both standalone pursuit regressions first failed after acquiring a valid lead,
losing sight, and certifying a remembered route. A failed occupied step cleared
the lead before the pursuer could wait or detour. Keep separate checks for a
blocked corridor, an occupied goal, a genuine alternate first step, and expiry
without a refreshed sighting. Hidden movement must not update the destination.

### Completing anonymous investigations (2026-11-17)

A production Hobgoblin species/policy in the deterministic worn-Stealth process
fixture reached an ordinary aggravation-scroll location before expiry without
acquiring its hidden source, but retained the receipt. This left subsequent
Explore decisions liable to return to the already visited point. The new unit
and process regressions first failed specifically at retained-alert arrival,
not at package setup, disclosure or movement. Completion is owned by committed
actor-outcome reconciliation and checks both transition endpoints; it does not
add hidden target knowledge or a serialized goal field. Unit witnesses cover
preview/unpublished-outcome purity, arrival and relocation, newly received
current-point cues, remote fresh cues and unrelated transitions. The process
witness covers ordinary scroll/movement, exploration departure, fresh-cue reuse
and source-free restart. It uses a production species with a deterministic
Stealth fixture, not a generated full-roster birth or proof of general patrol,
territorial, investigation-search or coordinated tactics.

### Exploration continuation and route-interior novelty (2026-11-17)

The retained-destination checkpoint exposed two limited policy weaknesses.
Successful erratic movement could be immediately undone by the next ordinary
route toward its old idle goal; fresh destination ranking ignored how much of
its route had already been visited. Deliberate first-red tests failed at retained
versus released draft goal and at the independently verified corridor destination,
respectively. These are two policy regression witnesses, not additional naturally
failing-test counts. New boundaries cover exact erratic draws/direction, declined
chance, cancellation atomicity, pending checkpoint execution, unequal route
lengths, endpoint priority, seeded ties and saturated visit arithmetic.

The refinement releases only the draft idle goal after a selected erratic move.
For new goals only, equally visited endpoints compare mean interior visits with
exact integer arithmetic. Existing continuation, priority order and the 16-query /
512-additional-node limits remain. Comparing additional equal-tier candidates can
increase average work within those limits; no speedup or performance-neutrality
claim follows from the unchanged caps.

Eight paired actual-process probes use open/partitioned rooms, seeds 42, 46, 53
and 71, eight real Rogue species and 256 ordinary player Waits behind an opaque
wall. The original four checkpoint runs reproduce all journal fields after
corresponding generated entry/branch identifiers. Equal-weight means across four
nonerratic mobile species and eight cases are distinct cells 120.16 → 124.47,
same-direction run 2.830 → 2.838, reversals 1.094 → 1.063 and arrival-inclusive
Waits 28.53 → 29.31. Wall-band residence rises slightly, 34.1% → 35.1%.
Bat distinct cells rise 127.5 → 152.5 and reversals fall 28.13 → 20.63;
each improves in seven of eight cases, not all. Other mobile species' case-mean
coverage improves in five of eight cases, with small declines in three.

The erratic-only ablation has Bat cells 140.88 and reversals 23.63, while other
mobile coverage is 116.38. This separates the interventions without asserting
that their interaction explains every trajectory. All cases preserve inventories,
keep all actors alive, show no combat events, and leave Ice Monster, Venus Flytrap
and Xeroc at exactly 256 Waits and zero moves. Pauses break reversal/direction-run
segments; wall residence is accepted-tick-weighted anchor occupancy, not body area.
On the original four cases, nonerratic coverage remains 123.31 versus the older
pre-goal policy's 171.25. Purposeful continuation still trades coverage for pacing.
These quiet diagnostic layouts do not establish all-roster balance, full-dungeon
behavior or whole-workload performance. Process elapsed times are not a benchmark.

### Stationary acquisition and disclosed flight recovery (2026-11-17)

Two bounded production-roster scenarios exposed distinct targeting weaknesses.
A rooted Venus Flytrap repeatedly chose Wait while a nearby foe was in legal
Clutch contact, because both opponents had unavailable pursuit routes and a
farther, lower-ID opponent won acquisition. Near-low-ID and only-near controls
independently performed Clutch. Fresh acquisition now prefers disclosed melee
contact only for stationary actors; moving actors, retained fallback threats,
existing engagements, awareness and disposition gates keep their policy. The
unit and ordinary-process regressions first failed at action selection after
independent disclosure and contact positives.

A production Dragon declined its first target-body bearing because an allied
one-cell Snake intercepted it, but never considered the disclosed upper target
cell. An ordinary manual upper-cell breath harmed the Warrior without harming
the Snake; the lower-cell control harmed the Snake instead. Fresh flight choice
now reuses one disclosed canonical chart and, only after a definite primary veto,
checks at most 16 unique alternative target locations. Each needs positive clear
prefix evidence within effective range. Unknown, wall, alias and folded cases
cannot justify a new aim. The ray and ordinary-process first-reds reached the
expected choice assertion; no hidden collision or opponent-defense preview is
introduced. Launcher, exact-range, duplicate/cap and disclosure-boundary tests
exercise the shared mechanism.

Retained tests distinguish elapsed ray preparation from an earned multi-strike
prefix: rays do not have the latter. Pending and paused work preserve ordinary
queue/checkpoint authority and frozen aim; cancelling queued work leaves
authoritative AI and behavior unchanged. Independent review caught a
draft change to stationary retained-work fallback threat; its explicit guard and
assertion prevent that unintended scope expansion. That review finding is not a
third naturally observed production defect.

At seed 42, repeated corrected traces match 36 Flytrap and 6 Dragon accepted
journal entries after generated entry/branch ID correspondence only. Unchanged
Flytrap controls match 30 and 36 baseline entries; manual upper/lower Dragon
controls match 6 and 16. All other accepted fields remain exact. Both corrected
Dragon repeats reduce Warrior Health from 18 to 0 while the Snake stays at 8.
These are bounded trace witnesses, not general determinism or balance guarantees.

Probe setup errors are recorded separately: an external bystander initially
stalled scheduling, a public row used the wrong coordinate field, sequence zero
had no checkpoint, and a manual-ray driver initially overran terminal admission.
Corrected positive fixtures precede the intended failing assertions. Fixed-seed
lit rooms and one known ally do not establish whole-roster combat balance,
reflected/downstream safety, full-dungeon behavior or performance improvement.

### Known haste-device hostility hint (2026-11-17)

The generic known-device fallback correctly obeyed an incorrect authored hint:
Rogue's haste wand was eligible as hostile work although its effect benefits the
recipient. An ordinary Read/Identify unit fixture learned both type and positive
instance charges without a build grant. Independent ordinary Zap assertions proved
charge payment, Hasted, shorter target movement and checkpoint equality before
the intended first-red showed AI proposing that same Zap at its foe. Unknown
identity and unknown-balance twins preserve observational and decision equality.
The fixture uses synthetic actors and an explicit high-Intellect modifier for a
deterministic failed target dodge, not production NPC statistics or birth stock.

Only the hostile AI hint changes in Rogue and rogue-exploration. Content tests
preserve ordinary interaction, invocation, range, resistance and haste effects;
this adds neither self-buff selection nor new device reach support. Current NPC
births do not supply known charged wands, and the process protocol has no supported
external-to-AI control switch after Identify. This is a supported simulation-state
boundary, not a demonstrated normal-birth or end-to-end autonomous process case.

Engine semantics and format identities remain unchanged. Canonical rules pinning
means existing saves keep their old authored hint; the correction applies to new
content instances, not an implicit old-save repair. Existing source-free rules and
catalog process tests plus the saved-rules streaming test cover that mechanism,
not a directly observed old-haste/new-haste pair of saves. Frozen earned source
baseline 42 depends only on the unchanged bundled rules and remains valid.


### Canonical flight-box work reduction (2026-11-17)

This optimization preserves the original primary aim unless the existing full
chart proves its veto; it adds no attack policy, random draw, saved field or rules
identity. It avoids constructing that chart when all disclosed nonhostile body
rows are outside an inclusive canonical primary box. Unit tests compare the new
fast negative with the unchanged full-veto predicate, including target aliases,
non-anchor interception, region/coordinate extremes and rotated raster prefixes.
The rotated test proves geometric containment, not a full rotated-world chooser.
The synthetic disclosure-row tests are distinct from the real-content witnesses.

Four isolated production Dragon/Warrior/Snake cases verify no bystander, an
outside-box bystander, an inside-box/off-ray bystander, and a blocked primary with
a clear upper-cell alternative. Ordinary baseline/candidate process pairs match
4, 6, 6 and 6 accepted entries respectively after generated entry/branch ID
correspondence only. Aims, ordinary Wait tapes, resolution receipts, ticks and HP
outcomes match: Warrior Health is 18 to 0 and every Snake remains at 8. Wizard
observation is read-only diagnostic inspection; these are not generated births or
full-dungeon coverage. Public snapshot/record equality in the measurement probe is
not itself proof of private RNG equality; simulation purity and checkpoint tests
remain separate owners.

Six balanced-order pairs of warmed complete Engine chooser previews measure an
outside-box reduction of 42.5–48.5% (paired median 46.8%) on this local machine.
They exclude setup and execution and do not establish whole-game throughput.
The initial no-bystander control suggested a 9.3% slowdown; twelve subsequent
ABBA/BAAB groups gave a 1.6% median increase, spanning -11.7% to +10.5%, while
identical-binary repeats themselves varied substantially. This does not establish
a stable large regression or prove zero overhead. Inside-box controls span noise;
there is no broad performance or tail-latency guarantee. Timing is evidence, not
a test threshold. The three new correctness tests and existing flight, AI, weapon,
checkpoint and awareness owners remain assertion-based.


## Disclosed low-wall flight selection (rules 70)

An isolated actual exploration-package Dragon at [1,2,0] chose the
ordinary East breath in the fixed seed-42 adjacent-wall diagnostic, although its
own observation disclosed the wall at [2,2,0], both target rows at [5,2,0/1], and
the complete nominal ground prefix. The single recorded breath resolved without
hurting either actor and spent cooldown. A separately recorded ordinary lateral
move followed by a disclosed aim damaged the Warrior. This is one decision
policy defect, not a ray-physics defect or a measured population frequency.

The adjacent-wall unit regression fails before the fix at the shot-versus-move
assertion after positive disclosure and legal-move controls. An initially proposed
middle-wall unit instead failed fixture setup: the ordinary two-cell eye cannot
see the ground cell immediately beyond that wall. That failure is not a second
production defect. The matching production manual upper-cell hit demonstrates an
opportunity but does not satisfy this guard's conservative complete-prefix rule.
That case now explicitly keeps its original aim as Unknown. A separately authored
three-cell caster with higher eye supplies a genuinely complete chart; its
alternate-cell regression fails before the fix at the exact East-versus-upper-aim
assertion, not by injecting missing cells.

Boundary owners cover disclosed versus raw terrain, missing suffixes, sticky
contradictory duplicate disclosures, folded and target aliases, endpoint wall
contradictions, off-raster walls, transformed canonical charts, known-device
selection, and retained alternate preparations through checkpoint restore. These
are selection proofs, not hidden collision, ricochet, whole-game balance or
cross-platform qualification. The production Dragon process regression proves an
actual legal northeast move followed by exact source-free save reopening. A
separate bounded continuation starts its own breath at tick 142 and hits at tick
242 after one additional ordinary Wait from the preserved tick-200 save. Initial
diagnostic expectations confused the 142-tick diagonal move with a 100-tick
cardinal move and the command-entry tick with the final simulation tick; their
failed assertions were retained and corrected without changing geometry or aim.

Six balanced release chooser pairs for each existing control preserve exact aims,
public-state/profile invariants and work counts. Paired median changes relative to
0044e214 range from -4.1% to +2.0%, with individual pairs spanning approximately
-16.3% to +16.4%. These noisy controls neither establish a stable large regression
nor prove zero overhead, whole-game throughput or tail latency. The changed wall
cases intentionally choose different actions and are not timing-equivalence
controls. Rules 70 has a genuine current-writer golden, current certificates and
explicit prior-rules rejection; that change left the archive and protocol formats unchanged. All
prior fixture bytes and historical earned-route outcomes remain preserved.

## Repeated autonomous Flytrap hold coverage

The existing Clutch/Tightening Hold implementation correctly preserves an
existing hold and its escalation; the new witness closes an actual-process
coverage gap rather than fixing gameplay. The tuned Rogue recipe, modules,
character kit and rules are copied unchanged into a lit adjacent encounter.
Twelve ordinary Waits at seed 42 establish one hold, repeat Clutch without
replacement, and advance escalation from zero to three. Source-free reopening
at the fixed sixth Wait preserves disclosed state/history and saved actor
records (including pending work), RNG, items and active-clock stamps. This is
not a comparison of every field of the full Game checkpoint or a generated-run
balance claim. Private saved facts assert the fixed tape; they never select
inputs or extend it until a hit occurs.

The fixture helper now accepts an explicit source path. Its historical default
remains `rogue-exploration`; selecting tuned `rogue` does not silently replace
that default or mix either package's modules and player recipe. Missing selected
characters fail clearly. New helper-contract tests first fail at the absent
explicit-source API, then pass alongside the existing defaults. The gameplay
sequence already passed against unchanged rules 70 before becoming a permanent
regression; no behavior, format or compatibility revision is implied.

## Wall approach, ally-safe flight and pending restore

The exploration-content Dragon process witness
`test_dragon_wall_approach_and_ally_safe_ray_survive_pending_reopen` composes
previously isolated behaviors: a known low wall triggers an ordinary approach,
then the moved Dragon chooses the disclosed upper Warrior body cell around a
Snake ally. Six fixed ordinary external Waits at seed 42 produce the NE move at
0, the upper-cell breath at 142, and resolution at 242. Dragon-local disclosure
is checked both before movement and at the pre-selection tick-100 boundary.
At tick 200 the breath is pending and the Warrior remains unharmed; after source
removal, exact disclosed state/history and scoped saved actor records, RNG,
items and frozen stamps survive reopening. The remaining fixed Wait pair resolves
the captured breath: Warrior Health 18 to 0, Snake alive at 8. This is a bounded
cross-feature integration witness, not a new behavior fix, tuned-Rogue balance
claim, full-Game checkpoint equality, or generated-level qualification. No rules,
archive or wire identity changes are required by this test-only addition.

## Hostile touch continuation

The tuned-Xeroc witness
`test_tuned_xeroc_continues_hostile_touch_after_recovery_and_reopen` preserves the
actual Rogue starter and species kit. At seed 42 the player already recognizes
the disguise, but two fixed Waits leave the ambusher passive. An ordinary East
bump at tick 200 spends the initial touch strike and recovery without translating
either actor. The first ordinary continuation begins at 284, with positive
preparation, rather than granting another immediate strike. Source-free reopening
at 300 preserves disclosed state/history and scoped saved actor records, RNG,
items and frozen stamps. One final fixed Wait resolves that captured attack and
damages the player. The companion
`test_tuned_xeroc_hostile_touch_journal_replays_without_source` uses the same tape
without a latest periodic checkpoint, positively requires accepted journal work
after the archived base, then verifies source-free replay and the same resolved
continuation. The rules70 baseline instead returns to Wait at 284.

This is a deliberate continuation enhancement, not a previously promised
post-touch contract. Unit owners cover initial and deferred touch, preview purity,
actual AI draft commit, invisible contact, friendly and zero-memory exclusions,
existing engagement, retained work, and rejected-input state preservation. The
process witness covers initial-ready continuation, not the deferred path or full
Game checkpoint equality. No balance, seed-sweep, whole-level or broad timing
claim follows from this bounded tape. Historical archive bytes remain unchanged;
rules71 rejects rules70 saves rather than migrating their behavior.

Two surrounding persistence witnesses avoid incidental fixture assumptions.
`default_enrollment_and_visited_history_survive_source_free_durable_reopen_and_rewind`
accepts only Move or arrival Wait, requires committed nonzero-displacement moves within each
fixed four-round tranche, and retains visit-history change and exact replay,
reopen and rewind comparisons. The streamed-checkpoint deferral witness explicitly
pins its seven-input finite package before play: its source-preservation contract
must not depend on whether an ambient compiled cache happens to exist. It still
requires real detachment, later detachment, byte-identical saved sources and
successful durable replay and rewind; new-source admission has a separate owner.


## Autonomous Medusa variant boundaries

The three Medusa additions to `test_rogue_perception_process` preserve each
package's actual starter, species, rules and purchases. They deliberately do not
assume that tuned `rogue` and `rogue-exploration` own the same ability: tuned
Medusa approaches and chooses its authored basic attack, while exploration
Medusa selects Confusing Gaze at range and resumes ordinary movement during its
cooldown. At seed 42, three fixed player Waits cover ticks 0 through 300, with
source-free checkpoint reopen at 100. Exact public state/history and scoped
saved actor records, RNG, items and frozen stamps survive reopening. The gaze
case positively requires retained cooldown and exactly one gaze start; the tuned
case requires two approach steps followed by basic melee. A full-height opaque
partition keeps the exploration Medusa undisclosed and allows only movement or
Wait, never gaze. Every arm requires actual autonomous work and has a fixed
request/tick/transcript guard.

This is bounded autonomous-selection and checkpoint evidence, not a new combat
policy, a full cooldown-expiry test, a gaze success-rate measurement or a full
Game equality claim. Historical external-control gaze mechanics retain their
separate owner. No rules, archive or protocol identity changes are needed.


## Player and NPC demand in generated caves

The generated-cave integration witnesses separate two legitimate sources of
materialization demand. A copied player-only package changes only generated
actor counts to zero, retains authored geometry and coins, proves that only the
player exists, and keeps the exact unbuilt-region boundaries 2, then 1, then 0.
The walk must observe generated coins and replay exactly after its source is
removed. This does not claim identical realized layout or item positions to the
populated package, since population changes may change generator RNG use.

The original populated package has a separate fixed 17-move witness. It requires
an actual queued NPC movement inside the first cave to reduce the unbuilt count
from 1 to 0 while every player move remains inside the entry hall. The test then
removes the copied source and compares exact replayed states for the player and
all NPCs whose decisions ran, plus the final build count and replayed-record
count. This replaces an accidental player-only build-timing assumption, not a
runtime behavior change or a relaxed upper bound. Isolated warm-cache and
cold-cache failures of the old assertion, and the causal NPC trace, are retained
as diagnostic evidence. No rules, archive or protocol identity change is needed.


## Fixed-contact process fixtures own their idle policy

Five creature inspection, rules-provenance and Text/native ability process
methods accidentally depended on an autonomous practice target remaining in
melee reach while its authored policy said Explore. Retained process frames
showed the target moving from adjacent to nonadjacent before paid contact
resolved; the equipped-weapon narration explicitly reported lost reach. This
was a stale fixture assumption after the exploration change, not a failed
weapon or damage calculation. Idle Wait alone exposed a second assumption:
subsequent retaliation polluted the single-outcome diagnostic and interrupted
the three-ability UI tape.

These fixed-contact witnesses now explicitly author Wait with zero engagement
memory, keeping the ordinary AI controller and scheduler. The shared helper's
default Explore and positive memory remain unchanged, as do autonomous combat
witnesses. A helper contract compares all other fixture inputs byte-for-byte or
structurally. Existing damage, provenance, preparation, payment, one-outcome and
restart assertions remain intact. The separate mixed-protection defender owns
its matching policy explicitly. This bounded practice setup is not universal
reaction suppression: awareness and authored fear/control effects still run.
Native presentation retains its actual-window test and required hosted check;
a headless replay is not a substitute for that boundary.


## Scenario hooks (scripting milestone 1, 2026-11-18)

Two production defects and one class of stale pins, counted by root cause:

- **Once-binding mask (production, simulation).** A fake-host unit test of a
  `once` binding found that retiring the binding left its hook kind's mask
  bit set, so later sites kept building facts for a kind nobody heard. The
  invocation now refreshes the mask whenever it retires a binding. One method
  failed; it now owns the regression.
- **Unconfigured scripted runs (production, server).** The tutorial
  walkthrough integration test failed with only the run-start and timer
  lessons delivered. A package configured its adventure run, and so its
  character set, only for creature-built characters, an objective or a unique
  retrieval. In a scripted package without those, every actor fact failed
  the default character filter and `ctx:win` had no run to end. Scripted
  packages now always configure a run. Engine-level work counters (sites
  checked, facts noted) and the installed bindings localized it. The same
  walkthrough also showed that a character without a creature build has no
  combat view, so clients cannot see a scripted victory; that was tutorial
  content, fixed by giving its character a build. One method, one root cause.
- **Stale version pins (stale tests, expected with the format change).**
  The then-new wire revision (73), archive revision (72), scenario format 38
  and validator revision 52 failed the explicit pin and golden tests until the
  matching wire samples and the archive 72 scenario golden were
  recorded and the pins updated. These are deliberate first-red pins, not defects.

Not counted: a bulk `format = 37` replacement that also rewrote one literal
in the new v46 baseline test was an authoring slip caught by that test before
publication.

## Scripted outcomes (2026-11-18)

Moving every victory and defeat into scripts exposed two defects, counted by
root cause:

- **Goals on unentered regions (production, simulation).** The amulet process
  test, replayed by the wire recorder, found Rogue's opening goal missing: its
  root invocation was rejected because goal validation required the cell to
  be in a declared region, and the surface exit's floor is not declared while
  the hero starts on floor 26. A goal's cell is disclosed only by key until
  seen, so the check was wrong and is removed; the retrieval engine test now
  asserts the opening goal and its exit cell. One method, one root cause.
- **Run-start victory (package scripts).** `dungeon-characters`' integration
  test found the companion's start-of-run victory missing: the old objective
  was checked when the run was configured, but the first outcome script only
  checked moves and pickups. Seal and companion scripts now also check every
  character at `run_started`. One method, one root cause.

Not counted: about two hundred test fixtures that rebuilt or rewrote scripted
packages without their scripts, and tests asserting the removed built-in
outcomes, were stale fixtures for the deliberate behavior change.

The first hosted run of PR #32 found three more defects in Python package
tools, counted by root cause:

- **Silently dropped outcome scripts (tooling).** Eight package builders
  rebuild a Rogue, arena or fixture manifest without its `scripting`, so
  `copy_declared` copied nothing and their packages lost the death defeat the
  engine used to provide. The corrosion-ray process test caught it: the run
  continued past the player's death to tick 300 instead of ending at 242.
  Those generators now apply the canonical death script, and `copy_declared`
  refuses a manifest that declares no scripts. One failing method; the guard
  has its own unit test.
- **Activation candidates without scripts (tooling).** The Rogue activation
  candidate snapshot read only the manifest, ruleset and modules, so every
  candidate package failed validation for a missing `scripts/outcome.luau`.
  It now retains and writes the declared scripts. Fourteen methods across the
  activation and earned-route process tests, one root cause.
- **Stale scenario format (tooling).** The format 38 bump missed the arena
  matrix generator and one Rogue bot fixture, which still wrote format 37.
  Every curated arena, search, starter-study and evaluation package failed
  validation. About fifteen methods, one root cause.

Not counted as defects: service-contract and wizard fixtures that copied a
scripted manifest without its scripts; amulet tests whose limit tables kept a
renamed method's old name, or that asserted the removed escape item and text;
the objective validation tests; and the independent 3D lock, which lacked the
Luau crates (the same setup failure as the rusqlite update below). The
benchmark examples, which still cleared the removed objective, were caught
locally by the performance comparison's release build, before CI.

## Late movement pictures

At 50 Hz the native player body and camera both moved backward when a timed
325 ms east step ended before its picture arrived. The owning ECS regression
compares prompt and late geometry and checks that a newer relocation can still
move the player backward. A separate projection witness applies same-tick
outcome and picture-delta messages: the live cursor advances before geometry.
Keep picture sequence separate from live time and readiness. These tests
measure body and camera transforms, not the rendered pose or network latency.


## Cosmetic rebuilds during locomotion

A worn-equipment change recreated the walking body half a cell ahead of its
played position and discarded its queued step. A native scene test retains the
costume replacement while checking the root position and the remaining leg
under a shared world anchor. A new stream still starts with no inherited path.
This checks scene placement, not rig-specific foot contacts or rendered pixels.

## Named-level random teleport scrolls

Two paid-read Engine witnesses showed an authored same-level destination was
excluded whether loaded or initially unbuilt. A different level with the same
display name stayed excluded. The fix uses pinned level IDs, loads only the
bounded destination set before selection, and preserves source-free full replay,
checkpoint recovery and a repeat read after rewind. The archive-version
boundary test caught a stale schema expectation, not a separate gameplay defect.

## Independent client dependency locks

The November 18 rusqlite update changed the server manifest and root lock but
left the separate 3D workspace lock stale. The hosted 3D consumer's `--locked`
build caught this before launching a client: one build/setup root cause, not a
gameplay failure. Refreshing only rusqlite and libsqlite3-sys in the independent
lock restores resolution. Dependency updates shared through path dependencies
must account for both locks; the normal 3D build remains the boundary witness.


### Concurrent actor input-boundary refusals

The live venomous-bite learning driver observed the player before submitting a
snake action. Windows release CI exposed the resulting shared-boundary race:
the server returned `rejected/stale_context` where the driver allowed only local
`stale_observation`. This is one driver-oracle root cause, not a persistence or
combat defect. Both explicitly stale outcomes now permit a fresh observation;
other refusals and unknown outcomes still fail. The same live witness still
requires actual lasting strength loss and learned identification of the
rattlesnake, so a run with only stale refusals cannot pass.


### Redundant acknowledgement diagnostics in finite theft recovery

Windows release CI reached the orc arm's final recovery checkpoint after 35
requests and 2,468 actor ticks, but its transcript exceeded the 16 MiB arm guard
by 25,208 bytes. This was a diagnostic-volume failure before the final saved-loot
assertion, not evidence that loot recovery failed. Raw ACK response snapshots
accounted for about 2.2 MB of that arm's output without changing shared client
state. Opt-in compact-background output now omits only their repeated derived
snapshot, retaining exact raw receipts, all ready/error boundaries, and every
observation/lifecycle update. The output guard, finite action limits and all
ownership/recovery assertions remain unchanged. Owning headless projection tests
cover receipt preservation, omitted construction and retained state boundaries;
actual process qualification remains a separate witness.


The ACK projection change initially missed two downstream process owners: the
headless projection allowlist and a Bind Wounds witness that deliberately checks
stock, HP and cooldown at the queued ACK. Hosted CI exposed both fixture
mismatches. The headless owner now also requires real admitted ACK identity in
compact output. The admission-time gameplay witness explicitly requests full
derived output and retains all of its pre-spend assertions. Both owners belong
in focused validation for future projection changes, alongside raw-receipt unit
checks; unrelated streaming/theft passes do not substitute for them.

## Hallucinated disguise duration versus cadence bookkeeping

A shared base-turn phase was passed directly to the appearance selector, causing
all perceived mobs and objects to reroll on every normal turn. The native first-red
catalog witness changed its creature at phase one. The corrected contract is an
independent `(2d10) × 100` active-game-tick interval, not a longer condition lifetime
or a speed-scaled number of turns. The catalog's original selector recipe remains
unchanged, preserving historical event fields as final selector indices.

Pure witnesses retain independent literal dice-pair boundaries, exact interval
endpoints, private staggered streams, full first minimum duration, extreme-age
bounded access, and lazy ring-generation cost. Live observation checks compare
both mob and item through a base turn and checkpoint restoration. Unequal base
periods retain partial age and 100-tick publication boundaries; legacy projectile
round trips must not reinterpret old selector values. Owner/follower wire tests
retain literal initial appearances and refresh delivery without treating every
housekeeping signal as a new disguise. Existing lifetime, hidden-information,
map-acquisition and replay contracts remain separate required owners.

PR #31's first hosted selected run exposed one stale cadence-oracle root cause
across five Python methods: the Service follower witness, headless and Text
cadence/reopen, monster-detection refresh, and acquired-map/paid history. They
still expected the old phase-one bat after only 100 active ticks. The revised
witnesses preserve the initial appearance at that age and demand a changed
picture at independently derived seeded interval boundaries; detection's private
channel remains distinct, and acquired history retains its actual earlier
sample. This is test maintenance, not an additional production defect or five
separate gameplay bugs. Native focused coverage had not exercised these Python
consumer owners; their final execution remains required evidence.

A passing duration test does not guarantee a different catalog row at each reroll,
all-pose visual quality, or an unbounded nonrepeating random stream. The documented
1,024-duration ring eventually reuses durations for exceptionally long conditions.

## Authored wizard item selection

Authored item spawning has an independent encoded-Service first-red witness:
a correctly authenticated wizard's identity selector was rejected as an unknown
command before implementation. That is an intentional new-feature boundary,
not a discovered gameplay regression. Selector tests distinguish identity,
allocated appearance and their conjunction, collapse truly equivalent aliases,
and reject shared-asset or mechanically different recipe ambiguity. Engine
witnesses retain normal charges, location, unchanged knowledge, atomic rejection,
checkpoint/replay and rewind. The Service owner separately checks player and
spectator rejection, private wizard history and real potion consumption; mere
creation of a correctly named object would not satisfy its effect assertion.

Acceptance audit exposed one local feature gap: Rogue starter and generated
mace, arrow and ring mail share both identity and appearance but have different
birth policies. Rejecting ambiguity was correct, but neither dotted selector
could reach those recipes. An explicit authored `recipe` selector now closes
that gap without guessing a default or overriding allocated appearance. The
encoded first-red rejects `recipe rogue.mace` at the old parser. Resolver tests
cover all three pairs and retain mismatch/ambiguity rejection; recipe-specific
engine coverage preserves charges, knowledge, checkpoint/replay and rewind.

## Private wizard context and relative placement

Contextual wizard reports have separate bounded wire/client owners and encoded
Service witnesses. They expose backend IDs and region-local coordinates only to
an authenticated wizard, without ordinary observation fields, action admission,
journal entries or broadcasts. Nearby inspection is restricted to the attached
actor's region and an eight-cell radius with capped identity lists.

Review of the initial implementation caught two pre-publication boundary errors:
a literal `here` outside a position slot must not change absolute-command retry
semantics, and a retained presentation can remain valid for a frozen read while
being too old for a new relative mutation. Exact-slot parser and authoritative
boundary regressions cover both. Relative requests resolve to absolute journal
operations; stale contextual retries reject rather than readmit from a later
location. Native checkpoint/replay/rewind witnesses and Service no-second-spawn
assertions remain distinct from client display/correlation coverage.

The first encoded-Service run found fixture/oracle errors in two new methods,
not production failures: chamber shells include x=-1; offset syntax/range errors
are more precise than a generic usage line; and every explicit snapshot request
issues a new presentation revision. Corrected tests first prove the shell tile
and a no-query snapshot increment, then assert the outside tile and the exact
same single snapshot increment after queries. Complete observation, readiness,
cursor, history and peer-output checks remain unchanged. Reusing a mutation
receipt ID for a read query still rejects with RequestConflict.

Item catalog/instance inspection extends the same private report path. An exact
retained pre-extension Service host accepts existing location queries and rejects
the new `item list` and `item inspect` requests at the intended unsupported-command
boundary. Catalog tests retain exact seeded allocation, separate recipe aliases,
and gap-free bounded pagination without generating items. Instance tests distinguish
remaining device charges after ordinary use from the catalog's original charge
recipe, and preserve location/ownership, discovery and checkpoint state across reads.

Resource setup is intentionally a positive restoration transaction for stamina,
focus and mana, never a raw balance/health/nutrition field setter. The retained
old Service host accepts existing context queries and rejects `resource restore`
as unsupported (feature first-red). New witnesses separately cover full-capacity
clamping, positive restoration after ordinary paid work, exact held resource and
condition reservations/preparation preservation, and deterministic replay/rewind.
Dead-actor denial shares the normal loaded/alive selector and restoration guards;
missing-target atomicity is tested separately, not claimed as a direct death test.

The combined resource checkpoint exposed one fixture lifecycle error in the paid
care restoration witness: reopening a save deliberately does not retain wizard
authority. Its later wizard restore correctly rejected with Unauthorized. The
fixture now explicitly enables wizard mode on that reopened engine before the
privileged request; ordinary completion, exact spent amount, reservations and
replay assertions remain intact (one failing method, no production change).

The first combined encoded run found two additional fixture/oracle mistakes:
this seeded invisibility device is a staff, not a wand; and obtaining the ordinary
player role frame itself issues a snapshot revision. The name oracle now matches
the authored seeded staff, and role frames are obtained before the independent
revision control. All charge, identity, ownership, observation, history and denial
checks remain; neither failure required a production change (two methods).

The wizard test adoption audit found one stale protocol coverage owner: the
exhaustive `ServerMessage` taxonomy in `protocol/tests/it/samples.rs` omitted
`WizardReport`, and the current wire corpus/recorder did not cover its kind.
The test match, required-kind list and recorder now include it, with one sample
captured from the unchanged production Service encoder. Existing wire samples
remain unchanged; this was a test coverage defect, not a production wire change.

The v73/Luau integration merge was textually clean but its active corpus lacked
WizardReport. The required-kind test failed at that exact boundary. The verified
report sample now resides in v73, leaving v72 byte-identical to merged main;
existing v73 scripted-message samples remain unchanged. Independent omission
controls detect the missing WizardReport kind and missing tutorial text/control
fact, then the restored corpus passes. The AI Give fixture also inherited an
external outcome-script declaration without supplying script sources; like the
upstream catalog fixture, it now removes only that unused scripting declaration.
Its tactical rules and existing medicine/knowledge setup are unchanged. Exact
integrated Service runtime remains a hosted qualification, not a local claim.

### Package invariants and bounded rewind retention

The every-package invariant test rewound to the initial state after twelve
played turns, assuming any package's history fits the engine's retained rewind
window (the latest 128 selectable states). The 26-mob peaceful menagerie logs
about 626 rewindable entries in those turns, so the engine correctly refused the
rewind. This was a stale test premise, not a production defect: one root cause,
one method (`invariants::every_package_rejects_retries_replays_and_rewinds_exactly`),
two failed executions (hosted Linux debug and release). The test now requires an
exact rewind whenever history is within the window. Beyond it, rewinding to the
dropped start must be refused without acting or consuming a sequence, and a
one-turn game of the same package must rewind exactly.

### Identify turn's scripted outcome (2026-11-24)

The hosted Linux debug Rust lane exposed one stale Text fixture: after a paid
Read, its mocked Identify updated item knowledge but omitted the server-authored
narration. The old test had relied on the client inventing a line from the
action. The fixture now sends the existing outcome message used by the server
and requires the exact line once, while preserving its no-extra-turn, charge
and request-count checks. The live service and source-free replay separately
check that the server produces and retains the cue. No production change was
needed for this test failure.

The next hosted Linux debug Rust run found one independent current-format
assertion still pinning save archive 72. Its expected archive is now 73;
the scenario, ruleset, component and arena formats are unchanged. The
separate physical-framing and previous-save rejection witnesses remain.

### Retained main plan serialization (2026-11-25)

The Identify merge passed selected PR qualification, but its fresh main
integration was rejected before running smoke tests. The indented retained
plan was 2,153,018 bytes, above the existing 2 MiB reader limit. The aggregate’s
missing smoke receipt was downstream fallout, not an additional root cause.
The producer now writes compact JSON and declines retention if that encoding
still exceeds the reader limit, leaving fresh CI enabled. The external evidence
bounds and both smoke requirements are unchanged. The regression tests cover
the production plan writer and both post-merge plan readers at realistic lane
sizes, plus fallback when the compact encoding is still too large.

### Interpolated walking speed (2026-11-25)

The first full simulation unit run under rules identity 73 found one stale
expectation shared by 22 test methods. Their SPD 0 actors still expected
the original walking pace. Updating the independent expected ticks preserves
coverage of pursuit and retreat, committed steps, occupied destinations,
confused movement, guise contact, and Haste/Slow composition. For example,
a 100-tick base diagonal rounds to 142 before SPD scaling and costs 178 at
SPD 0. One server unit test also expected the old retreat duration when replaying a scheduled mob escape. Across those two suites, 23 distinct methods exposed the same stale timing assumption. The deliberate first-red feature test is excluded.

### Overlapping projectile reaction cues (2026-11-25)

With two disclosed bolts crossing an actor, the death animation could
wait for the later cell crossing even when the applied ability and hurt
reaction pointed to the earlier flight. In the native scene regression
the hurt cue used 0.7025 s while the death cue used 1.28 s. Both now use
the applied ability's arrival when available. A separate control with no
applied cue still uses the outstanding crossing rather than reacting
immediately. This is presentation timing only; it adds no causal claim
to the wire events.

### Flytrap projectile contact (2026-11-25)

A lethal projectile notified the 3D scene before reaching the Flytrap.
The rooted death transition used the pose from notification time and
blended toward wilt immediately. The real-scene regression compares
a lethal bolt with a nonlethal bolt using identical timing. On the old
animation, the neck already differed by about 0.37 radians one frame
before contact at four cells. The fixed transition continues the current
bite until contact, or resumes the breathing pose if the bite has finished,
and starts its existing release from that pose. The regression checks both
distances without changing the projectile speed, reaction event order or
root geometry.

### Single-cell projectile disclosure (2026-11-25)

When a bolt left view and reappeared in only one cell, the renderer
started the endpoint fade immediately. Flight timing counted the hidden
gap but did not give that cell an arrival; hit reactions
could therefore start too early. In the native scene regression the
unlinked hit started at 0 s instead of 0.64 s. Single visible cells now
have an arrival on the same flight timeline as longer fragments. That
arrival schedules both the fade and the reaction, including any cast
lead, without drawing a path through unseen cells. A separate model
regression checks that a nearby smoothed line cannot claim a cell from
another fragment. Isolated no-lead points remain immediate.

### Target flash and cast contact (2026-11-25)

A disclosed Spark Lance target flash appeared on the first 20 ms frame,
even though the caster's impact frame was 382.5 ms into the animation.
The ordered native scene regression now requires no flash through 380 ms
and a visible flash at 400 ms. Anonymous flashes stay immediate, private
status stays off the world, and no missile is invented. The fixture also
checks the agreed timing when observed harm is already part of the same
scene batch. The service sends ordered outcome facts separately from
visual observations; this change does not move hurt reactions derived
from a later picture.


### Timed walk support across a long frame (2026-11-25)

At 240 ms of the same 325 ms cardinal step, an Emu reached about 0.738
cells along the path in both frame schedules. After warming up to 60 ms,
one 180 ms frame reset ground support and added zero gait phase, while
nine 20 ms frames kept walking. The production root and animation systems
now preserve gait only when both samples still match the same timed leg.
A real placement still resets footing, and playback tests reject first
samples, mismatched positions, leg changes and skips as continuity proofs.
Numerical smoothing and contact solver step limits are unchanged. This is
a system-level timing test, not a pixel comparison.

A spectator needs a separate movement witness because an external controller
can advance while the 3D client is still playing earlier steps. In the
seven-cell corridor, the dungeon reached the final tile while the rendered
rogue trailed by more than five cells. The same seven moves produced twenty
movement lines. The native regression drives the controller over a separate
connection and checks the rendered body against the disclosed destination
and the feed against the number of successful steps.

### Wardrobe slot ownership and mixed disclosure

The wardrobe checks cover the 34 presets and 51 gear identities. A synthetic
outfit with a separate cape and robe demonstrates why mere co-occurrence
cannot determine hood ownership. The equivalent shoulder test keeps the
same decoration but varies whether the plate is its mount. The emitted
bridal witness requires all three original cloth layers and preservation of
both the hem depth and rear train reach after adding waist armor.

The mixed disclosed transition exercises live actor reconciliation with a
shirt, plate and riding boots, then removes only the plate. It checks
selection parity, real shin mesh clearance, restored shaft height, and reuse
of the rig for unchanged snapshots. It does not substitute for sampled
visual review of pose-dependent cloth.

The forearm-cloth regression first failed on the Phantom with a replacement
shirt: the old sleeve tatters were still present in the resolved outfit.
The shared slot test covers both Phantom and Wraith and distinguishes shirts
and articulated armor from torso-only armor and bracers. It keeps the separate
hip cloth as an independent witness.

Two head-mesh tests exposed the same missing anatomy gate in the plain helm
and raised hood: each added hair-pigmented faces to the female Troll. The
negative oracle checks the covered head, since the uncovered Troll rightly
has its own crest. Positive witnesses retain that uncovered crest and require
Human braid and Human/Wraith lock geometry in the appropriate regions.

A Vampire's independently emitted forehead cone survived a covered scalp and
retained a dark color even with silver hair. The broad dark-pigment oracle
also counted legitimate female eyelash faces. Isolate the former cone's
transformed tip, with the old primitive as a sensitivity control, and retain
a separate positive witness for the wearer's fitted hairline under bare and
covered appearances. Fit the scalp extension to the actual face and cap;
the native close views confirm the silhouette, not all headgear or poses.

The occupied-drain regression first failed when a Vampire's closed left
grip rose to neck height during the draw. It now covers both Vampire and
Wraith with a second prop or shield, checks the wrist remains below the
neck and the gesture returns to rest, and retains the free-hand controls.
The shared palm recipe drives the grip shape and animation capability.
An additional regression first failed when a warmed, unarmed Vampire
stand-in exposed an open palm for a requested occupied grip; the pending
rig now intersects its own palm capability with that of the requested
look until the individualized mesh arrives. The local held-drain scenes
compare the action at rest, contact, draw and recovery; they do not prove
clearance for every prop or live effect.

The headwear fit audit reproduced raised-cloak fabric clipping the Medusa's
serpent crown and the Nymph's earrings. The composition regression first
failed because the permanent crown still received a raised hood. It now
checks folded and raised states, preservation of the cloak and underlying
jewelry, and priority of a separate open hat.

A separate head-mesh witness found the Hobgoblin still emitted the mohawk
(140 sampled faces) or topknot (364) with either a steel helm or a raised
hood. The shared species coverage rule now suppresses the crest and folds
the ear tips under closed headwear. Bare heads and lowered hoods retain
the original silhouette.

The open-hat comparison exposed the inverse coverage problem for ears:
the fedora hid the crest correctly but selected the closed-helm ear
shape. A silhouette regression now requires exposed ear geometry under
each of the six open-ear equipment recipes while keeping the crest hidden.
The shared low sweep clears the fitted hats in an emitted-triangle test;
the unsupported bare sweep deliberately fails that clearance under the
fedora. Bare, uncovered and closed-headwear witnesses keep their roles.

The Hobgoblin portrait test measures the central bridge and tip in the
continuous face surface for both cuts and three builds. The old head with
a separately drawn nose failed at 95 mm of projection against the 112 mm
bridge minimum. The new sculpt has enough projection to read, with a
bounded front so it does not protrude beyond the steel helm.

### Hobgoblin idle and lookout poses

Two pose regressions reproduced one shared assumption: both the idle and rare
antic rotated the equipment arm even though a Hobgoblin does not necessarily
hold a club. The tests failed on the right-arm joint before either pose was
changed. The replacement gestures leave the grip alone, keep a readable head
motion, and do not depend on whether the head is covered.

### Hobgoblin strikes during braking

A real-client comparison replayed the same approach with no attack, a strike
at the stop, one during the settling steps, and one after a full stop. The
old early strike moved one ankle 0.122 world units between 40 ms samples,
against 0.027 for braking alone. An actual gameplay-frame test independently
reproduced the ankle jump. Hobgoblin strikes now carry the already-solved
feet into the shared short handoff. During braking, landing and remaining
on the ground are determined by the settling steps, not the last walk phase.
The matched review retained the full-stop and no-attack controls, action
phases and post-handoff pose. This is local motion evidence, not a timing
or floor-contact guarantee for all actors and speeds.

A separate restart comparison found the inverse discontinuity: returning to
walking just before a Hobgoblin strike ended made the feet jump once as action
support faded and again as world support was created. Restarting after the
strike did not reproduce it. The new gameplay-frame test preserves ordinary
and delayed restart controls. A moving Hobgoblin now establishes normal
world footing during the last support fade instead of rebuilding it after the
strike timer expires. Stationary strikes, action phases and root motion stay
unchanged in the matched review.

### Hobgoblin eye aperture

The emitted white of the old Hobgoblin eye measured 0.511 times as tall
as it was wide on the first male fixture, outside the authored squint
band. The regression checks real eye geometry on both body cuts and three
builds, requiring enough opening to stay readable.

The eye pass also reran the neck-root tests and exposed a stale idle-pose
fixture after the listening tilt changed. The six neutral Head matrices were
recaptured from the native client. The Torso and walking matrices were kept,
as were the mesh-depth oracle and all its tolerances.

### Extended model materials in darkness

A native fixed-camera probe ran the live model-shading system on a steel
helmet across a dark-to-lit transition. Before the fix, a curved interior
patch still had a visible highlight in darkness. The custom forward shader
now skips both lighting and surface detail for unlit materials, then uses
the normal fog and post-processing. The dark patch's mean-channel brightness varied by 26.45
8-bit levels before the fix and 0.27 after (standard deviation). The lit
comparison stayed unchanged. The ordinary bright-only shader smoke did not expose the defect.

### Held props in scripted model review

Two capture-only failures interrupted an armed Hobgoblin review. The script
rejected the model even though its biped rig has a right-hand attachment, and
an armor swap removed a Human's held sword with the old rig. The validation
test now distinguishes grip-capable body plans from handless ones and keeps
live playlists out of scope. The scripted scene test checks the initial prop
and the replacement grip in the same scene, including removal of the old prop
and preservation of the item's attachment transform. This does not change
gameplay equipment or require pixel-identical captures.

### Buried neck root after a wardrobe swap

A near-front Hobgoblin review showed skin through the closed bib just after
putting on a breastplate. Reprojecting the emitted head and torso triangles
with the independently captured joint frames reproduced the penetration and
separately confirmed that the exposed throat remained visible. The neck fit
now leaves more overlap only at the buried lowest ring. Native idle and
walking witnesses, already-supported roots, and open necklines keep their
existing checks. The offscreen review compares the settled, swap and strike
poses visually; it does not require matching image pixels.

### Measuring retained parts under replacement armor

The armor-and-cloak test compared a Knight's equipped breastplate against
nonmetal surfaces from the unequipped outfit, including trim on the
decorative cuirass that equipment replaces. The old check failed identically
with and without the neck-root change. The corrected witness samples metal
and retained underlayers from the same equipped torso. It still excludes
the intentionally over-armor baldric and retains the original coverage,
clearance and cloak-motion checks. No production change was needed.

### Readable dungeon darkness

A fixed-camera native capture of the old unlit shader recorded about 10% of
the lit view's central linear luminance. The first readable treatment reached
80% in the same scene and retained visible stairs, ground loot and a creature
at gameplay distance. The remembered route kept its stair and geometry but
not the creature or item; channel spread on its floor stayed below one 8-bit
level. The windowless capture uses the production cave renderer and shading
systems with authored disclosure snapshots, not a live playthrough.

The spectral material regression reproduced an emissive rim even after its
base emission was cleared. The dark material now suppresses that shader
contribution without removing the normal detail or mutating the lit recipe.

### Bridal veil floor contact before the final fall

The old floor test sampled the later stages of a fall. Extending the same
weighted-mesh witness to earlier frames reproduced a 44 mm penetration during
the stagger and measured up to 195 mm under the floor during the dramatic
wind-up. The torso can already bend while the final fall clock is zero.
The existing train support now handles the whole active death performance,
with a small allowance near its start. The check still covers cloth, trim and
gems, the settled floor and the pinned attachment. The living and
corridor-facing train poses remain unchanged. Matched native captures of all
three death variants kept body timing and joint poses while the trailing veil
cleared the floor.

### Ghost linen shading across adjacent panels

Matched rear native renders showed hard bands across the veil in both optical
modes. A mesh witness reproduced normal discontinuities at shared panel
positions before the change. Match normals and pigment along triangle edges,
walking the index buffer: a successful vertex weld removes duplicate vertex
records, not the shared edges the test needs to visit. The witness tests
shading continuity on each side without treating the torn outline, rendered
pixels, or fabric motion as part of that assertion.

The train's folded column had a related seam around each ring. An isolated
curved sample checks that indexed geometry shares one outward normal and
pigment per ring station, including around the circular seam. The production
model's native review separately covers the tapered tip and loose strips in
both optical modes; a mesh continuity assertion cannot establish how those
layers read in combination.

### ASCII projectile landing order

A live ASCII window backed by an ordinary authored encounter presented a
recoverable arrow on the floor while a flight glyph was still travelling.
Inspect the drawn tile and glyph from the same native presentation frame;
the latest observation is intentionally ahead of the map during playback.
Find the landing in the server's observed result, not at the last visible
flight point: a miss may recover on a neighbouring square. The empty and
already-occupied fixtures assert that the exact old glyph survives while the
arrow is in flight. A separate Escape case checks that fast-forward makes
the current observed result visible without admitting a player wait. An
initial version of that case waited for full simulation recovery before
pressing Escape and read the actor from the action content rather than the
journal entry; neither was evidence of a playback defect.

### ASCII projectile narration at the landing beat

An authored kestrel miss first showed the three independent preparation,
flight, and outcome messages in an actual ASCII window. The replacement
witness checks that the one composed sentence first appears on arrival and
appears once in the log. An early candidate identified the effect release
tick as the reaction's clock. The untouched wire showed release at tick
243 and both the flight and untimed miss published in the outcome at tick
272. Link the disclosed caster and ability at the outcome boundary, not
at release time. Cell-directed preparation is also a typed item-start
with a use-ability action, not necessarily an actor-target ability-start.
Unit coverage retains independent condition and concealed-source narration
across split outcomes; native Escape coverage verifies an empty shot is
announced once without an extra game action.

### Conditioned ammunition pickup identity

A real ASCII window quivered six arrows and picked up three identical
ones. The original server returned nine units under a new item ID, so
the existing quiver no longer matched. Check the actual ID before and
after pickup, then open Fire again without a new auto-quiver announcement.
Separate transfer tests distinguish equal unknown, equal partial numeric
knowledge, differing knowledge, and identical appearance with different
physical enchantment. Ground merges independently retain only each
observer's common facts, never information learned by a different actor.

### Flytrap bite direction at contact

Matched native views showed the closed flytrap pitching at the floor as
its stalk lunged. The existing test checked forward reach and floor
clearance but not where the mouth pointed. Extend that rig witness to
check the mouth's forward axis at contact and just after it. It first
failed on the downward aim while the floor witness passed. More
counter-pitch at the head keeps the bite directed ahead; the roots,
stalk movement, lobe closure and contact timing remain unchanged.

### Serpent tongue during the bite

The Rattlesnake's close-up showed a red forked tongue protruding as the
jaws came together. The shared serpent pose overrode the ordinary tasting
cycle with a second tongue extension driven by the attack itself. A rig
witness checks both Snake and Rattlesnake with the idle cycle set near
its peak. It first failed during the Snake's windup; it checks windup,
contact and recovery, then verifies that ordinary tasting resumes. A
matched capture checks the visible silhouette, not pixel identity.

### Griffin roar windup and wing fan

A matched head-lift frame showed the Griffin fully fanning its wings
while its beak was still closed. A rig witness first measured 0.746
radians of premature wing motion; it also checks both wings at contact
and in late recovery. The first timing revision passed the new witness
but failed the delayed-contact death transition: folding the wings with
the beak removed the follow-through. The final cue delays the wing fan
without shortening that follow-through. Existing beak, wing clearance
and fall-transition witnesses pass, and matched frames keep the peak
roar and rest silhouettes while the early head lift reads on its own.

### Kestrel tail during strike recovery

The contact pose already puts both talons in front of the beak, but the
tail used only its regular flight motion while the bird recovered. A
matched-clock rig witness measured no additional tail drop on the first
run. It checks light and heavy strikes against ordinary flight at
contact, mid-recovery and after the brake. The new tail cue leaves the
talon pose and wingbeat alone. Matched side and front frames show the
tail lowering only after contact and returning to its ordinary angle.

### Ice monster guard during freezing touch

The guard fan stayed in its hover pose during windup and only braced
at the reach. A rig witness compared the guard against the same idle
frame and first failed at windup with no outward motion. It now checks
a distinct outward brace before contact and a return to hover afterward.
Existing witnesses still check one reaching fan, a readable face and
all three interrupted falls. Matched views show the new windup without
changing the contact or recovery silhouettes.

### Aquator tendril recoil after corrosion

The tendril tips had no distinct follow-through after their contact
sweep. A rig witness first measured a backward axis difference of only
0.090 relative to idle instead of a visible curl. It checks both tips
during recoil and their return to rest. Existing corrosion tests check
the forward sweep and interrupted falls. Matched side and front views
show the tips drawing back after contact while the windup and idle
silhouettes remain unchanged.

### Vampire drain interrupted by death

The Vampire shared the Wraith's free-hand drain gesture but not its fall
transition. The added rig witness measured a 1.487-radian snap in the
upper arm on the first frame of collapse before the fix. It checks
continuity while reaching and drawing back across all three death variants,
with an ordinary death as the lower-body and settled-pose control.

### Nymph and Leprechaun filch interrupted by death

The two-handed filch snapped back to the neutral arms at the death cue.
The new rig witness measured a 0.766-radian first-frame shoulder jump for
a Nymph during the reach. It compares both fey rigs during the reach and
the tuck for all three falls, checking both arms, unchanged lower-body
motion, and convergence to the ordinary fall.

### Cargo-deny workflow pin

The advisory-only workflow's contract test still expected the previous
cargo-deny action pin after the reviewed update. Linux and Windows
failed the same stale assertion; the scans themselves passed. The test
now expects the reviewed pin and still checks exact scope, permissions,
bounds and blocking behavior.

### Arena sampler and packaging dependency agreement

The lock-to-allowlist assertion caught one stale dependency pin after an
automated wheel update: packaging 26.4 in the requirements versus 26.3 in
the sampler. Align both pins and keep the CLI witness for rejecting older
retained histories without writing them. The CLI now separately covers a
26.3 packaging history as well as the earlier multi-package refresh.

### ASCII item appearance palette

The existing native map test for disclosed assets still expected a scroll
to be white after #132 intentionally made scrolls parchment-colored.
Both hosted platforms observed the expected parchment value and failed
the stale assertion (one fixture defect, two executions). The native
test now checks parchment and still checks both disclosed potion colors
independently; the inventory and identified-potion witnesses are unchanged.

### ASCII condition status

One presentation omission: the compact ASCII HUD did not surface the personal
condition facts already present in the snapshot. A fitted-row regression first
failed with both active labels absent. The native witness checks simultaneous
authored status names, an undisclosed peer status, persistence and clearing.

### Save 78 and Mapping qualification follow-up

The archive cutover invalidated seven server test expectations: six
used the missing save-78 scenario corpus and one still expected format
77. The real writer emitted a byte-identical scenario corpus under the
new golden name; the save-77 corpus was not changed.

Two Detection history tests still expected paid Mapping to leave
explored terrain unchanged. They now verify that existing memory is
preserved, newly mapped terrain is non-actionable, and current sight
does not change. The native modal takes its comparison baseline after
ordinary map hydration, so delayed memory does not masquerade as a
chart-navigation action. Chart contents, history and no-action checks
remain independent.

In release CI the scroll narration witness opened its read menu while
the previous pickup still had recovery remaining. One frame exposed
the picked-up scroll and allowed queue admission, but the next settled
observation replaced the menu. The test now waits for the current,
recovered character view before reading. Its learned-identity, cursed
wail, repeat and journal checks are unchanged.

### Keep the Rogue loot survey assertions in the reviewed profile owner

PR #150's full plan discovered a new unreviewed Python test class, which
correctly blocked selected-plan self-tests rather than silently omitting it.
The three survey assertions now live beside the ordinary loot rules in the
existing Rogue profile owner. Counting placement sources, censored droughts,
and rejecting incomplete or duplicate evidence retains the same assertions;
no CI inventory rules or hosted workload controls change.

### ASCII close confirmation and native backend preflight

The existing fractional resize-click assertion exposed one regression in the
new backend: rounding the displayed cursor to an integer before inverse scaling
lost one logical pixel. The conversion now retains fractional coordinates until
after inverse scaling. The same fit is used for presentation and pointer input.

The first native trial had no active X11 window under the dummy display, so
three tests could not deliver their keyboard events. The driver now focuses the
verified window before sending those events. This was a fixture problem, not
three application defects. Native close tests separately exercise keyboard and
window-manager requests, failed storage followed by retry, and an explicit
choice to close without saving after disconnection.

### ASCII native test window targeting

Windows native fixtures counted two visible windows for the process and
returned before sending input. Match the known game caption as well as process
and visibility, preserving the uniqueness assertion. X11 native keyboard and
text tests use device events only after confirming the intended window has
focus; a lost focus is a fixture failure, not permission to send to another app.

### First-kind response ceilings and duplicate discriminators

The response decoder now reads only the first root `type` to choose a
per-kind byte ceiling, instead of scanning every root member. The ordered
strike-page owner's duplicate-kind witness then failed for envelopes whose
first kind is `error` and whose repeated kind is the page. The contract it
guards still holds: such text is rejected before its typed body is decoded,
because the tagged decoder stops at the repeated `type` key. Only the expected
error spelling changed. This is one stale oracle (one root cause, one method,
one execution), not a production defect. The widened assertion still requires
either the page ceiling or an early duplicate-field rejection.

### Lean headless frames dropped outcome receipts from transcript scans

Printing `state` only when the picture changes left outcome frames that kept
their picture without `state`. Rogue transcript scans kept only frames with
`state`, so they would silently skip those outcome receipts. A synthetic
regression with one lean outcome frame failed on the old scan (zero frames
instead of one). Scans now restore marked fields from the frames before them.
This is a harness defect introduced and caught during development; it is not
evidence about gameplay.

### Raw headless lines compared against completed frames

The lean wire protocol omits default cell fields and the headless client prints `state`
only when it changes. The process harness restores both, so a test that
compared a raw line, a relayed snapshot or a raw transcript scan with a harness
frame saw spurious differences: missing `wall`/`lit` keys, a `KeyError`, or a
scan that skipped lean frames. Four methods across the headless, intention,
projectile and theft process tests failed, from one root cause; each is a stale
oracle, not a production defect. They now restore the raw side
(`HeadlessFrames.restore`, `completed_state`, `transcript_frames`) before
comparing. A raw-line scan that reads only `message` needs no change.
The same root cause reached six Python service-contract methods that read raw
service cells (`wall`, `door`, stair flags, `object_presentation`) by subscript.
Only hosted CI ran them first: the local checkpoint had run the workspace's
Rust tests but not the service-contract suite, which `service_contract_ci.py`
runs after them. They now read a missing field as its default.

### A pickup test fired from the recovering picture

`test_ascii_pickup_merges_into_the_quivered_stack` waited for any ASCII frame
showing nine arrows, then fired. The pickup picture itself, taken while the
actor is still recovering, already shows nine arrows. The paced picture that
ends recovery then replaced the picture the projectile menu was opened from,
and the client correctly closed the menu. The race existed on main; a faster
lean harness lost it consistently (3/3). This is a stale test synchronization
(one method), not a client defect: the test now waits for the settled tick.

### A requested snapshot raced the client's own picture request

A visual outcome that arrived while the client's Snapshot request was in flight
made the client also send Observe. The snapshot already covers the outcome, and
the server's answer to the Observe published another revision, so the
headless projectile test's command, built from the snapshot's revision, was
refused as stale (2 of 4 runs; 0 of 6 on main with its slower harness). This is
a latent production defect caught during development: the client asked for a
redundant picture. A socket-level regression failed at the intended assertion
(an Observe was sent while the snapshot was in flight) before the fix; the
client now defers pictures until the snapshot reply or its refusal. 0 of 8
repeated process runs failed afterwards.

The spear recovery test also compared a transient picture against a saved
one. A failing process transcript showed the `paused` intention update while
the old picture still marked preparation active; the following observation
updated the preparation flags and readiness. Request a fresh snapshot after
observing the pause and assert the preparation is inactive before checking
the exact saved and reopened states. A lifecycle announcement alone is not
a complete picture.

The headless diagonal squeeze replay test also sampled before simulation
settled. The failing Linux run already had admission permission at tick 0,
but its snapshot caught the intervening tick 100, with the picture still not
ready. The same 100-versus-178 mismatch reproduced on unchanged main. Wait
for the ready observation as well as permission; keep the exact 178-tick
cost, move-or-wait journal event and source-free replay comparisons. This
is one harness timing failure, not a movement or save-format defect.

### A missing `lit` no longer means unknown

The bot API documented that a cell without `lit` reads as `None` (unknown), and
two tests (`test_bot_api`, `test_rogue_o_matic`) asserted it. The lean wire protocol omits
`lit` for every unlit cell, so `None` would have hidden all darkness from the
bot's light-device decision. The bot already read a missing field as `False`;
the two tests and the bot guide were stale (one root cause, two methods, one
documentation defect). They now assert that a missing field is unlit, and
`Cell.lit` is a plain `bool`.

### Native ASCII caret routing and held Backspace

The real OS-input note witness first detected that typing after Left and Up
still appended after the final character. It now asserts insertion on the
previous visually wrapped row, then holds and releases Backspace at the
native window boundary and verifies the saved text and unchanged game tick.
Separate editor tests retain manual breaks, UTF-8 boundaries and the visible
caret when the draft exceeds the panel height.

### ASCII paused action labels

The equipment-removal regression first failed because the client labeled every
paused preparation as an attack. The HUD and Help now share wording based on
the already disclosed preparation. Native witnesses check an ordinary scout
interrupting a greatsword removal and an attack, then verify that F8 continues
the original work instead of admitting a replacement.

### Save 81, starting-stock knowledge, and teleport qualification

PR #167's first full run exposed fixture assumptions the targeted playthroughs
did not exercise. Count each failure class once, not each test or repeated
platform failure:

- **Unknown stock placed in starting inventory.** A first-dose, wand,
  projectile, Identify, corrosion, or bot test that needs an unknown item now
  acquires it after character creation. Ordinary floor pickup is preferred.
  Where dark-room or cold-region admission needs tick zero, use the existing
  journaled wizard grant for the authored recipe, then exercise the device
  through the ordinary encoded Service. Keep the original knowledge, event,
  retry, and source-free replay assertions.
- **Knowledge mismatch in item comparisons.** A real headless test verifies
  that a fully examined starting stack does not merge with unexamined stock
  and reveal its facts. The equally unknown case still merges and retains its
  original carried handle. The ordinary mace used to compare against a guise
  is unexamined; the comparison still checks every other disclosed field.
  Spectator comparisons remove known-item facts only from the expected owner
  projection, never from the actual received frame.
- **Stale save fixture and test ownership.** Record the archive-81 scenario
  golden from the production writer and compare against it through the
  ordinary suite, leaving the archived archive-80 evidence untouched. A
  process fixture shared across modules lives in support rather than in a
  different test module. The replacement-rewind test takes its authored
  floor poison before drinking; it still checks the exact injury and rewind.

The qualification repair also needed the repository tooling lint to catch a
helper import below module constants and a redundant module-level wizard token
import. Only import placement and scope changed; the locally scoped wizard
helpers used by the tests remain in place.

### ASCII quiver pickup could discard its settled acknowledgement

The native quiver-pickup witness received nine arrows under the original ID
in a ready, current picture at tick 300, but the same frame acknowledged the
key press. The test consumed that frame and incorrectly waited for a duplicate.
Replaying the recorded stream reproduced the timeout. The test now accepts
the acknowledged frame if it matches the settled server state, or waits for
that state when the acknowledgement came first. The subsequent quiver and
save/reopen assertions remain required.

### Service fixtures also assumed starting stock was unknown

After the process lanes passed, both Linux Rust partitions passed their Cargo
tests but failed the separate encoded Service suite in seven methods. Potion,
wand, and hallucination fixtures now obtain unexamined stock through ordinary
pickup. The theft fixture already uses wizard setup and takes its unexamined
stock from that path. The witnesses still require concealment before first use,
after non-identifying effects, and through theft and retrieval. Hallucination
phase checks are anchored to the actual drink tick rather than fixture setup.

### ASCII batch transfer and staged picker updates

The transfer picker reuses the inventory paging controls and preserves marks by
disclosed item ID across pages. Tests distinguish invalid quantity or a changed
selection from a confirmed action, and check that cancellation does not spend
time. The native witness measures both pickup and drop against the same
actor's single-transfer cost. It checks the frame returned by the confirmation
key before waiting for another picture; a fast acknowledgement can already
contain the settled result.

The Select All witness first failed because it marked worn armor along with a
held light and a ration. It now distinguishes known ineligible equipment,
unknown curse status, and an empty eligible list without changing single-item
selection. Paired simulation checks cover an apparently identical cursed torch
that makes a batch fail without dropping the earlier ration or spending time.

Recording wire 83 first exposed one stale recorder assertion: a starting
dagger is a valid projectile choice without expertise under the shipped throw
rules. The recorder now verifies the exact disclosed dagger and equipped
socket; the ordinary throw witnesses still own timing and expertise penalties.

## Checkpointing individual biome cell styles

A runtime override on one cell made the region writer return a storage
failure. The published writer treated compound coordinates as JSON object
keys, which are unsupported. A region-record test hits the actual framed
writer and reopens a record with the override intact. The World tests cover
both attached and detached forms, reject duplicate or out-of-order coordinates,
and ensure the existing encoding for style data without cell overrides stays
byte-for-byte unchanged. This addresses one production root cause.

## Dressing procedurally carved mazes

A standard Rogue maze on seed 42, depth 11 used granite crypt styling because
the dressing adapter looked for “maze” in a generated region name. The
real-package regression checks the carved classification, then inspects the
production region record for packed clay and loose rubble. A normal room on
the same floor remains distinct. This fixes one production root cause.

### Known item facts in the paid Text Identify prompt

A real Text run read a paid Identify scroll after learning that one of two
otherwise identical suits of ring mail was cursed. Both choices were printed as
plain ring mail on the prior build. The regression now requires the cursed
label only on the item whose curse was disclosed, with both original opaque
handles intact, and continues through the original Identify and restart
checks. The paired-item Rust witness covers one known-zero wand and one
unknown charge count, with target selection unchanged.

The ordinary Text resolver exposed a separate production defect on the merged
build: `drop wand` silently selected the known-empty wand when an otherwise
identical wand had unknown charges. The scripted Text turn now requires a
free clarification, a zero-count label on only the known wand, and the
original opaque handle on selection. A pair with the same disclosed facts
still resolves without a question. This covers generic clarification, not a
change to paid Identify, saved History, or server admission.

### Disclosed item labels in finite-supply selection

The ASCII supply menu formerly printed two same-named ground bandages
identically even though the character knew one was uncursed. The picker
regression requires that distinction and checks the exact item and cost
ordinal sent on confirmation. The same display path serves respec and
shares the ground label formatter with pickup and Look. Shared tests keep
curse and known-zero annotations off cosmetic presentations and preserve
bare-name and opaque-handle selection.

### December 6 Windows release timeout contract expectations

The approved Windows release Rust budget increase in PR #175 exposed two
stale numeric expectations, not an application failure. The Linux debug Python
shard reached both assertions against the new workflow; each still expected
75 minutes for the job and 70 for the verifier. Both rejected the change in a
focused local reproduction. They now require exactly 90 and 80 while retaining
the complete profile matrix, setup and evidence headroom, and no-skip checks.

### Projectile flyby replay and corrosion cues

- An ordinary paid arrow concealed its shooter in matched lit and dark
  Rogue fixtures. The earlier build reopened both journal-only saves. The
  investigation change rejected the lit save without modifying it and
  reopened the dark control. Newly recorded games reopen with the expected
  investigation decision and no disclosure of the hidden shooter.
- A paid corrosion test reproduced a real armor condition change with no
  narration. The acceptance test now requires one delivered line and one
  History entry for each actual degradation, no line to the attacker, no
  duplicate at the wear floor, and unchanged History after source-free reopen.
  Simulation controls cover dark and unidentified armor, and no change for
  protected armor. The capture corrections concerned which History shape
  and paid transaction contained the cue, not production failures.

### Rogue scoring release test fixtures

The Linux release quit-save witness checked its first response drain only
for a premature acknowledgment, then looked for the storage error in the
second drain. The request handler itself polls saves and may deliver the
error in the first drain. The witness now retains both drains and requires
exactly one request-scoped storage error and no early acknowledgment. The
real SQLite writer lock, hidden undurable report, exact retry, and reopen
assertions remain required.

The Windows release native palette witness hit a different fixture timing
issue. Its wizard observed picture 21; a passive update issued picture 22
before the teleportation-scroll setup request and the server rejected it
before admission. The fixture refreshes and retries only that explicit
rejection when the picture advances and the command scope and origin are
unchanged. Ambiguous outcomes are not retried; the native viewport,
inventory, and identified-versus-unidentified color assertions are unchanged.

The Linux native abandon retry later failed while parsing its captured output.
Two retained JSON frames contained a timing record inside the frame at about
64 KiB because the harness combined stdout and stderr. The retry test now
captures diagnostics to a separate file. A harness regression splits a large
JSON frame around a large diagnostic write and checks both streams before the
child exits; the native test still requires the same request ID, durable
completion, and the same result after reopening.

### Remembered charges across pickup

A matched paid Take exposed one missing presentation fact: the floor's
remembered balance disappeared when the item became carried. The device
authority test still exercises a real third-party payment. The isolated
projection test contrasts unchanged and privately changed balances, requiring
the same remembered count in both floor and carried views. It asserts the
different exact interaction counts separately so a presentation change cannot
quietly change action offers. ASCII and Text cover the corresponding rendered
inventory labels, and the real process witness covers paid pickup.

Two setup failures were separate from that first-red result. The wire negative
fixture must use a valid unknown identity before it can test rejection of a
remembered fact about an unidentified item. The process fixture must not reuse
an opaque target issued to a prior attachment. Drop the known device before
ending that attachment, then verify an ordinary Text Look and Take after
reconnecting.

### Blocked Travel in the fight transcript

Selected Linux process CI caught one stale wording expectation: the fight
fixture still named the scout as the blocker. The client now keeps an
unspecified Travel failure neutral. Only that exact line changed in the
fixture; the ordinary attack, death narration, and corpse pickup checks
remain. The separate two-player door fixture still proves the off-route
door closer is not blamed.

## Debug-only helpers and release test builds

During development, a local release-profile test build of the simulation library
failed to compile. The footprint region index's inverse check existed only in
debug builds, but its unit tests also call it directly. The check now compiles
for tests and debug builds alike. With the fix, the release-profile library tests
pass and the release library still omits the check. In a related cleanup, a
whole-scene attack alert used only by tests and a debug footprint witness warned
as dead code in release builds and is gated the same way. These were caught
before publication, so they are build defects in unpublished work, not
production behavior defects. Debug-profile tests and clippy can't see either
problem. A helper that tests call directly needs `cfg(any(test, debug_assertions))`,
and changes that add debug-only code need a release-profile test build or
CI's release lane.

## Planning settlement reuse and reported work

Selected debug process CI on the optimization pull request caught a production
defect before it merged. The planning-settlement memo reused a record after an
actor left a loaded region whose bucket another actor still kept. No edge key
changed, so the reuse check passed, but the settlement's reported work counts
the actors in each settled bucket. The debug witness that compares every reuse
with a fresh settlement panicked the server: the settled regions were identical,
and the recorded work named one actor more than a fresh settlement (seed 47:
7 against 6). Release builds skip the witness and would have reported stale
pinned-actor work to the engine profile. Residency itself was unaffected.

Three process tests failed on the server panic: the bundled seed-47 bot replay,
the ordinary Rogue death after reopening (on Linux and Windows), and the Linux
dark-maze topology route. The first two reproduced locally with the same
panic, and the death test still failed without the fix. The maze test passed
with the fix; it wasn't rerun against the unfixed build. A focused unit
regression removes one of two ordinary actors from a loaded, inactive region and
requires the planned settlement, including its work, to equal a fresh one. It
failed with the same assertion before the fix. The reuse check now also compares
the actor count of every settled bucket, and the bucket comparison test
distinguishes that count from edge multiplicities, which the walk still doesn't
read.

The local checkpoint before publication ran the Rust unit and integration
tests, which never removed an actor from a shared loaded bucket, and left the
process tests to CI. That gap is what the selected process lanes are for. The
evidence doesn't show whether other reuse paths have unchecked work counters.

## Keyed rules draws and seed-dependent tests

Keying rules draws by owner changed every random outcome for a given seed, as
the maintainer approved. Nine tests failed afterwards because each one depended
on where the old shared sequence happened to land, not on a contract. These are
stale tests, not production defects:

- A payload-exposure test pinned the stream of an actor that no longer owns
  the draw; it now pins the exposed actor.
- A missed-attack test and an escape test reseeded the whole game to reach a
  known roll; they now set the rolling actor's stream.
- A wandering-population test teleported actors to fixed cells that a newly
  spawned wanderer could occupy; it now chooses free cells.
- A server test of a wraith's earned regrowth required that ring mail absorb
  all of the first landed drain's damage. That held only for the old sequence.
  The test now accepts either landed outcome and asserts each exactly. The
  absorbed case stays pinned by
  `sequence_rider_zero_post_protection_primary_damage_still_qualifies`.
- Two paid-ability tests predicted the caster's roll from the game seed; they
  now read the caster's stream.
- A nutrition-trigger test expected a second actor to continue the first
  actor's draws; both actors' streams now start at the same anchor.
- A combat-diagnostics test required every record to have trace steps. The new
  rolls led an AI to Brace for Impact, a checkless self effect that rolls
  nothing; the [arena guide](arena.md) documents such records. The test now
  allows an empty trace only for a self effect.

Process tests that predicted exact rolls from a seed whose first SplitMix word
was zero now find their anchor seed with an independent Python oracle
(`scripts/rules_draws.py`). Rust and Python check the same known stream starts.

More than twenty process tests were stale in the same way. Each one asserts a
fixed sample that only its old seed produced: a strike that lands, a scout that
lives long enough to interrupt, or a search that reveals a door in time. Each
was re-anchored without weakening the contract it checks:

- Most samples moved to a new fixed seed found by running the unchanged test
  over a range of seeds. This covers the bot policy, ASCII message, playable,
  corrosion, wraith, technique, chill, vampire, utility-potion and creature
  inspection tests. Shared helpers gained a seed argument, so sibling tests
  keep their existing seeds.
- A flytrap escalation test assumed the hold began on the first sample. It now
  measures escalation from the first sample that shows a hold.
- The restoration test required exactly two retained Strength losses from one
  rattlesnake fight. No seed from 1 to 300 also gave one resisted bite and one
  absorbed blow that still delivered venom. The test now uses seed 17, which
  retains one loss and meets every other witness, and still requires that the
  retained loss equal the unresisted payloads. Unit tests in
  `crates/simulation/src/creatures/derive.rs` witness that repeated losses
  accumulate.
- At seed 42 the player now recognizes a Xeroc's guise at birth. The two
  perception tests with Xeroc encounters now use seed 3 for the Xeroc only.
- A poison service contract moved to the seed its process test uses. Its
  extra-healing sibling computed the expected roll from the root seed instead
  of the drinker's stream; it now reads the drinker's stream. The old oracle
  still passed because that assertion only distinguishes rolls of 3 or less.

None of these failures exposed a production defect. Count them as stale tests,
one root cause.

The conversion moved each draw site to store its owner's state immediately
after drawing. No test showed that the old code repeated a roll, so this is
recorded as a hardening, not a defect. Tests that compare draw state before and
after an action still pass, which supports that the change left non-random
behavior alone; it doesn't prove that every draw kept its owner.

## Region-keyed identities and fixed identity literals

Save format 101 gives scenario setup namespace 0 and each region its own
namespace, with the first 1024 sequences of a region reserved for its generated
content. Setup and host placement keep small identities, so most fixed literals
stayed valid. Tests that read identities created during play did not. These are
stale tests, one root cause, not production defects:

- Simulation tests that predicted a birth, corpse or split identity from one
  game-wide counter now read the creating region's counter, or name region 1's
  first runtime identities. Population, carried-stock, gold, room-cluster,
  nutrition, movement, transfer, stack, scare, growth, unique-retrieval and
  floor-activation tests changed this way.
- Capacity tests that lowered the game-wide counter now leave a few identities
  in each loaded region, or exhaust one region's namespace in the saved counters.
- Saved-state tests that edited `next_item_id` and similar fields now edit the
  per-namespace counter maps.
- Perception persistence tests expected wizard-spawned creatures to receive the
  next small identities. They now expect the first runtime identities of the
  regions they were spawned in.
- Population audit tests compared population with a numeric floor after the
  authored items and starting kit. The audit now requires a recorded birth to be
  in its placement region's namespace and after the generated block. The tests
  assert that, accept a region birth, and reject authored, kit, generated and
  other regions' identities. The floor-overflow test became a test that packages
  reject authored identities at or above 2^32.
- A theft residency test spawned a host blocker after the thief and expected
  the thief to act first at equal readiness. Wizard spawns first took setup
  identities, which sort before every region birth. Wizard spawns and placement
  happen during play, so they now take their region's identities like every
  other runtime creation; the test's original order holds again, and its
  constants name region identities.
- Session tests that spawn a second player with the developer console expected
  it to be actor 2. That spawn now takes its region's first runtime identity,
  so the tests name it that way. The wizard process test, which connects a
  text client to such a spawn, changed the same way.
- A generated-regions test needed a wandering NPC to build a far hall on a
  fixed seed. Generated NPCs now have region-keyed identities, which key their
  draws and break scheduling ties, so seed 5 no longer produced that walk. The
  test now uses seed 4, the first that does, with its assertions unchanged.
- The forced dark-maze process route exhausted its Search sweep on seed 2: the
  re-keyed draws missed the hidden route within the sweep's budget. Seeds 3 to
  5 pass the unchanged test; it now uses seed 3.
- Two more process samples moved the same way: the generated jabberwock's
  signature pair (seed 0 to 1) and the seed-42 orc theft (now seed 1, which all
  three theft arms pass). Developer-console spawns in the intention process
  tests now use their region's identity through a shared harness helper.

Two vampire process tests also failed intermittently under full-suite load
after a purchase. The test driver, not the server, was at fault: its settle
helper read a settled frame while the purchase's announced picture was still
on its way. It now waits for that picture, a unit test of the helper fails
without the change, and a Service test pins the server's order. This is a
harness defect, one root cause, two failing methods; it isn't caused by the
identity change, only exposed by timing.

A first version keyed region `r` as namespace `r - 1` and kept generated content
on numeric ranges. Rogue server tests showed it could not work: an open dungeon
family numbers regions past 2^21, and its generated door identities exceeded
2^32, so they were neither in the setup namespace nor in their regions'. The
final layout replaced it before publication. Two production changes also came
from those tests:

- The starting kit was first allocated in the player's region, so the
  population audit's numeric floor no longer covered it and rejected a valid
  population item. The kit now uses the setup namespace.
- A named spawn into an absent region first reported exhausted identities
  instead of an invalid location, because the identity preview ran before the
  location check. Birth identity previews now check the location first, as the
  birth itself does.

Neither reached a published build, so neither is counted as an escaped defect.

Save format 107 issues intention identities per region too, and the saved
queue records each region's next sequence (`ids`) instead of one `next_id`.
Hosted CI found that the two first-technique restart methods in
`test_rogue_vampire_process` still read `next_id` from the checkpoint, and
failed with a missing key before any assertion. They now compare the
per-region counters, so the check is unchanged: a restore keeps the owned
intention identities and their queued prefix. This is a stale test, one root
cause, two methods. The Linux and Windows Python lanes are repeats. The local
process checkpoint for that change ran other intention modules, not this one.

## Transaction base and in-place copy counts

The first version of region-local scare contacts kept a copy of the committed
game as the next transaction's base. The copy shared every table with the live
game, so a write after a commit that had been in place now copied a chunk.
Three ordered-strike tests that pin actor-table copies and per-rider publications
caught it before any measurement:
`ordered_strikes_fixed_actor_work_counts_do_not_scale_with_uninvolved_regions`,
`ordered_strikes_maximum_plan_reuses_capture_and_never_clones_actor_tables_per_rider`
and `ordered_strikes_scheduler_counts_sparse_work_at_two_and_256_actor_density`.
This is one production defect (a performance contract), three distinct failing
methods, caught during development but after it was pushed to the working
branch. The commit now records only the clock and weak identities of the
geometry and hostility tables, plus the frozen regions. The item ledger records
whether an item was an active ground scare before each change. The three tests
pass unchanged. The scare-contact tests fail when the pass ignores actors beside
a changed scare or a scare that left a cell; that is mutation sensitivity, not
a detected defect.

## Event-driven residency

Debug builds check that a transaction the residency question clears would
settle to the resident regions. Before the change was committed, that check
fired in 15 existing server tests (package pinning, region streaming, the
authored dungeon, the package invariants, persisted inputs and the Rogue quit
record). It exposed three production defects in the new code:

- An observer that entered an already-active region moved its horizon, and the
  question checked only that its region was active. A reference point's target
  that changes region now always settles.
- The growth settlement proposed every resident region as an ordinary root, so
  regions loaded only as supplemental pins became floor-expansion roots and
  pulled in regions no release would load. Kept regions now join as supplemental
  regions do.
- The question read changes since the commit. The engine commits at publish,
  after the transition, so writes between the two were never examined. It now
  reads changes since a residency mark the host sets after each transition,
  and ignores the clock, which no region pin reads.

That is three root causes and 15 distinct failing methods, none of them
published. One new residency test was stale rather than wrong: it checked
residency before asking the question, which left the index cached, so it
measured no index work. Asking first fixed it. Breaking each narrowing guard
in turn fails a residency test; that is mutation sensitivity, not a detected
defect.

Hosted CI on the pull request then found what the local Rust suites had not:

- A production defect in carried-hunger reconciliation: a game with no floor
  population never reconciled starting hunger, so a carried amulet's digestion
  effect was missing (`test_carried_amulet_stops_base_digestion_and_keeps_ring_cost`).
  The maintainer's fix reconciles it at the initial floor either way, with a
  regression test.
- Two stale process tests: the frozen-time status test expected out-of-sight
  regions to be released at once rather than on the release schedule, and the
  dark-maze traversal needed its route re-anchored. Neither assertion was
  weakened.
- A harness gap: two new test owners were missing from the CI test registry,
  which failed two planner tests.

That is one production root cause with one failing method, two stale tests and
one harness cause with two methods, each seen once per platform and profile
that ran it.

Review for the region-local light pass then found a second production defect
in the residency question. An actor's view includes the cells its nonvisual
sense reaches, which Awareness sets, but the pin inputs the actor ledger
compares left that range out. An actor whose Awareness rose in place was
skipped, so an observer that now sensed a frozen region left it frozen. No
existing test exercised it. The new regression failed at the intended
assertion before the range joined the pin inputs.

The light pass itself had one production defect before it was published. A
host that entered continuation without a settled light baseline left a light
boundary pending in a dark game, where the old witness had read no baseline as
no light. Existing checkpoint capture assertions caught it in 26 distinct test
methods across event history, magic items, status conditions and strikes. No
baseline now reads as dark again. That is one root cause; the 26 failing
methods are distinct but share it.

Timing releases afterwards found a third production defect, from the
original residency change. A command that grew residency between scheduled
releases applied its plan by settling the horizon without the kept regions,
so it also froze and detached regions no longer needed. No test walked far
enough at the default radii to grow while a region behind was out of reach;
the existing schedule test only walks east at radius 0. The new regression
failed at the intended assertion before the fix. One root cause, one method.

Hosted CI then found one stale process test from the same fix.
`test_resource_recovery_and_fear_pause_while_frozen_or_detached` teleported
the player away and expected the subject's region to pause at once. That
held only because the teleport grew residency and so released through the
defect. Under the schedule, the region runs until the next release
crossing, about 830 ticks later in this fixture, and the 300-tick fear had
expired by then. The test now lengthens its timers past that crossing. It
checks that the subject keeps running until the release, then holds the
paused state exactly through waits and a restart, and resumes it on the
thaw. It also checks that the pause catches the subject mid-recovery and
still afraid. This is a stale test, not a production defect. One method
failed in two CI lanes (debug and release Linux Python). The lanes are
repeats, not separate failures.

A Rogue campaign on main then found a fourth production defect, also from the
growth transition ([issue #245](https://github.com/Loquoc/thresholds-of-ruin/issues/245)).
The earlier fix had the plan and the transition keep resident regions, but
the pin check after attaching still settled only the proposed horizon. An
observer in a kept region could see through the geometry just attached, and
the check never re-read its view. The debug residency assertion caught it in
the campaign, one command after the transition. No test had a kept-only
observer next to a region the same transition loaded. The new regression
failed at the intended assertion before the fix. One root cause, one method,
found in published code.

## Weighted route cost and a step allowance are independent

A published Python client route could discard a more expensive path reaching
the same cell in fewer steps. An ordinary observed map with one destination
has a cheapest eleven-step route and a feasible ten-step route; the latter
was reported unreachable before the fix. Keep all three assertions (uncapped,
ten-step and impossible nine-step) to distinguish the two constraints.
One production defect and one newly failing regression method. A separate local
seeded exact-step oracle checks constrained minimum costs. Matched campaign
replays are a compatibility control, not evidence of a higher win rate.

## A slow scene needs a device witness and a rule that can react to it

The 3D client drew `rogue` at 6 frames a second on a tablet that drew
`rogue-exploration` at 38. Every existing check passed. Three separate
published defects hid behind that:

- The styled rock shader blended two surfaces in every pixel. The shader tests
  covered the pipeline key and appearance, not the work a small GPU does. The
  new source-structure test pins one recipe per pixel under diffuse lighting;
  it cannot measure speed, so a device comparison remains the real witness.
- Adaptive resolution discarded every window over 100 ms as loading. Its test
  used one isolated stall, so a scene that was always that slow never got
  help. Keep both cases: one stall is ignored, consecutive ones count.
- Shader warm-up drew a cuboid whose vertex layout matched no real rock or
  model, so it warmed pipelines that play never used. Warm up with real meshes.

A fourth defect, in the unpublished warm-up rewrite, read a mesh after the
renderer had taken it and crashed the title screen. Unit tests and the desktop
client passed; only the tablet's frame order exposed it. The regression removes
the mesh data first. It was added after the device failure and was not
separately shown failing.

## An average frame rate hides both kinds of stutter

The desktop 3D client reported 60 frames a second while visibly skipping. Two
production defects caused it, and existing checks passed over both:

- The warm-up drew its figures without a light state, so the last system of the
  frame gave them the flat material of things out of sight. It compiled those
  shaders, and the first view and first jointed creature then stalled for over a
  second each. The regression runs the real material system on a warm-up figure.
  A second test compares the vertex layouts creatures use with those warmed.
- Movement advanced by the time since the previous frame, but a presentation
  queue accepts frames in bursts of two quick ones and a wait. Unfocused windows
  were also driven from a coarse timer. The clock test feeds that burst pattern
  and requires even steps, and `--frame-stats` now reports jitter beside the mean.

Neither regression was separately shown failing against the old code. The
defects were first observed in pipeline logs and per-frame traces of real runs.

A third defect remained after those fixes, because every desktop measurement had
been taken while another window covered the client. In view, a hunt skipped two to
four refreshes a second: a laptop lowers its clocks until frames just fit, and
only two could wait for the display. `scripts/screen_cadence.py` now counts what
the screen showed and refuses to measure a covered window. The unit test pins the
longer queue; only the screen measurement can show that it is long enough.

The same work raised a false alarm from its own harness. Diagnostic logs on a
full hard disk stalled frames for up to 0.9 seconds.

## An asynchronous shader must be warmed wherever it can be the first thing seen

Compiling pipelines on other threads removed stalls but left anything that was
not warmed invisible until its shader was ready. The existing process test
`test_ethereal_echo_retains_timber_finish_on_stone_cells` caught this in
unpublished work: stepping onto another plane showed bare mist. The old client
passed it and the new one failed every run. The warm-up now draws the blended
rock of other planes and the dissolving surfaces of the dead. Unit tests list
both, and the process test passes again.

## Propagated sound and fixtures that assumed radius hearing

Step 1 of the [AI behavior plan](../plans/ai-behavior.md) replaced radius-6
listener hearing with sound that spreads from its source around walls and through
doors, and took hearing out of observer footprints. Four simulation methods
failed on the first run:

- **Stale fixture geometry (two methods).**
  `abilities::preparation_validity_tests::changes_the_owner_only_hears_keep_the_skip`
  and
  `awareness::tests::reconciliation_skips_an_observer_that_only_hears_the_change`
  relied on a full wall that radius hearing could not cross, which the new sound
  goes around. Each now muffles the sound with a closed door and checks the
  same skip against the same independent replay.
- **Over-broad listener selection, caught in development (two methods).**
  `awareness::tests::attack_capture_skips_only_listeners_whose_footprint_misses_source_and_impact`
  and
  `awareness::tests::skipped_attack_listener_keeps_natural_rest_and_authoritative_replay_equivalent`
  showed that the first implementation read every listener whose footprint saw
  into a region the sound reached, although hearing depends only on the
  listener's own cell. Darkening their corridors made them pass, but that hid
  the defect rather than fixing it. Timing exposed it: AI command p95 grew
  21%. The fix keeps each footprint's own region and selects a listener only
  when it stands where the sound is heard or sees the bodies that made it. Both
  tests are back on their original lit corridors and pass. Lesson: when a skip
  test fails after a contract change, first ask whether the implementation
  lost precision before changing the fixture.

Four server methods expected the behavior policy without `investigate` and
`alarm`: two stored-shape tests, the Rogue species-defaults test and the legacy
gender fixture. These are stale tests; the legacy fixture now adds both
required fields, so it still isolates gender. Two documentation tests also
caught a stale ContentPackage number and a historical save-format mention:
documentation defects, not stale tests. Each failing method ran once before its
fix.

## Morale and a fight that must reach a corpse

Step 3 of the [AI behavior plan](../plans/ai-behavior.md) made morale move a
creature's flee threshold by default. One process method failed on its first
run: `test_adventure_process.AdventureProcesses.test_a_fight_is_told_blow_by_blow_and_the_corpse_can_be_taken`.
After one heavy blow the first-dungeon ruin scout now loses its nerve, flees
out of reach and never falls, so the method's later corpse pickup never
started. That is the approved contract: a single strike costing a quarter of a
creature's maximum Health frightens it. The method tests narration and pickup,
not morale, so its copied package now gives the scout `bravery = 100`, which
keeps the authored 25% threshold. It passes with that one change, which
confirms morale as the cause. This is a stale test, not a production defect;
the [judgment tests](../../crates/simulation/src/ai_judgment_tests.rs) own the
morale contract. The documentation test also caught a historical save-format
mention in the plan's step 2 notes: a documentation defect. Each failing method
ran once before its fix.

## Content that carries a package's AI profiles

Step 4 of the [AI behavior plan](../plans/ai-behavior.md) made package content
carry the manifest's `ai_profiles`, so scripts can switch a creature's profile
while playing. One method failed on its first run:
`scenario_package::tests::compiled_instances_preserve_inheritance_and_explicit_overrides`.
It deliberately compares a creature's whole build, Content included, against
one prepared from the manifest's creature catalog alone, and its manifest
declares a profile. The approved contract now puts that profile in Content, so
the expected catalog lacked it. The expected catalog now adds the manifest's
profiles as the compiler does, and the method passes with that change alone.
This is a stale test, not a production defect; the
[profile plumbing test](../../crates/server/src/script_ai_hook_tests.rs) owns
the new contract. The method ran once before its fix.

## A home range measured only within one region

Step 5 of the [AI behavior plan](../plans/ai-behavior.md) bounds idle wandering
to a range of home. The first version measured that range in king moves and
counted every cell in another region as out of range. In packages whose
regions are single rooms joined by portals, that would have shut every idle
creature in its spawn room. An existing method caught it during development,
before anything was published:
`ai::tests::explore_equal_neighbors_use_actor_rng_without_mutating_preview`
draws exploration over 26 seeds in a two-room fixture and requires at least
three different moves. With destinations beyond the portal filtered out, it
saw only one. This is a production defect caught during development. The
range is now king moves on home's own region and level, and beyond a portal or
stairs the creature's route distance home plus its route to a cell, a bound
that never admits a farther cell. The original method passes unchanged, and
`ai::judgment::haunt_tests::beyond_a_portal_the_home_range_is_measured_by_the_route`
owns the measure. The method failed once before the fix.

In the same change, three new haunt tests and one new package test failed
first because their expected values or fixtures were wrong, not the code: two
pack expectations named the wrong anchor cell, a turn helper made an AI
creature wait by hand, and a package test built from an edited manifest whose
pinned hash no longer matched. These are new-test mistakes, not stale tests or
defects, and are not counted.

### A walkthrough seed that relied on a roaming monster

After home ranges became the default, one process method failed:
`test_rogue_playable_process.RoguePlayableProcesses.test_ordinary_first_floor_foes_earn_second_hd_and_ground_supplies_are_finite`.
On seed 1 its fixed initial population put a passive bat in a room behind an
undiscovered secret entrance. Before step 5 that bat drifted across the floor
and met the walkthrough after about 55,000 ticks of searching, shortly before
hunger forced the walkthrough to eat the ration it keeps for its respec. With a
home range the bat stays in its room. Giving every species an unlimited range
in a diagnostic copy made seed 1 pass again, which confirmed the cause. This is
a stale test, not a defect: the walkthrough's sample depended on behavior the
approved plan removes. Like the keyed-draws re-anchoring above, the unchanged
method was run over seeds 2 to 11 and moved to seed 2, the lowest seed that
passed. The method failed once before the change.

### Two server defects found by re-anchoring that seed

The same seed scan exposed two production defects in published code.
Neither came from step 5's own changes, and both now have first-red
regressions; the [server bug register](server-bugs.md) has the details. On
seed 9 a save written after a monster's step on a floor being released could
not reload: the step's record had no resolution.
`immediate_start_resolves_when_its_record_detaches_the_actor` failed with no
derived end before the fix. On seed 8 the residency shortcut missed the floor
under a trapdoor in a region the player's view had just reached.
`a_view_reaching_a_loaded_only_trapdoor_region_may_grow_residency` failed
before the fix with the shortcut reporting nothing to grow. Each new method
failed once before its fix. Seeds 3, 4 and 5 failed the walkthrough's own
fixed-sample conditions (a second ration stack, the respec ration, an
exhausted search sweep). After both fixes, seeds 8 and 11 still fail one way:
a step the server executed as asked reached a different cell key than the
walkthrough's recorded floor graph expected. That is unresolved, and it is
not counted as a defect.

## A combat estimate that valued a fright as nothing

Step 6 of the [AI behavior plan](../plans/ai-behavior.md) lets an engaged
creature weigh attacking now against closing in, by its attacks' expected
damage. The first version counted effects other than damage as nothing, so a
creature whose ranged attack was a fright valued it at zero and always closed
in to melee instead. Two existing methods caught it during development, before
anything was published:
`arena_run::stopping_cancels_paid_preparation_without_refunding_its_start_charge`
in the simulation integration tests, which expects a creature at range to start
its paid fright, and
`wizard::privileged_creature_inspection_is_authorized_readonly_and_reconstructed`
in the server integration tests, which inspects a creature during that
preparation. Both saw a move instead. This is a production defect caught during
development, with one root cause behind two distinct methods. The estimate now
values only attacks made wholly of damage, with no riders, and leaves any other
attack to the earlier choice. Both methods pass unchanged, and
`ai::judgment::lookahead_tests::a_caster_keeps_a_fright_the_estimate_cannot_weigh`
owns the rule; it failed before the fix with the creature moving instead of
frightening. Each original method failed once before the fix.

In the same change, one existing server method,
`arena_evaluation::funded_ranged_positioning_reopens_exact_actor_states_and_next_decision`,
failed because its arcanist's melee attack outdoes its spark lance, so the
lookahead rightly kept it in melee. The method exists to replay a step out
and a paid cast, so its authored fixture now switches the lookahead off. Five
simulation fixtures were pinned the same way for the same reason. These are
stale tests under an approved behavior change, not defects.

## Regions built on demand and the draws their build made

A region loaded on demand is built in a scratch game and handed over as a
record. The record held no rules draw streams, so the streams its build
advanced (item condition and charges, a creature's guise) were lost, and the
region's next draw repeated numbers already used. This was a production
defect in published code, already open in the
[server bug register](server-bugs.md) after the tutorial exposed it. The
tutorial then worked around it with a fixed charge count. Authoring the
Sunken Wilds brought it back: the existing method
`scenario_package::region_lifecycle_tests::every_package_selected_regions_match_their_reference_in_any_order`
failed once, with the lazily loaded game holding four draw streams where the
whole build held seven. That is one root cause behind one distinct method.

The independent witness is the comparison with a game built whole, which the
package test already made; a print of each scratch game's streams showed
exactly the missing values. Records now carry their build's streams and the
game adopts them at first attach. The simulation regressions
`streaming::tests::a_built_region_hands_its_build_draws_to_the_game` and
`streaming::tests::build_draws_never_replace_a_games_own_streams` failed
before the fix, as deliberate first-red work rather than natural detection.
The evidence does not show any procedural Rogue floor build advancing a
stream: a probe over every package's selected regions and the Rogue roster
tests found none, so Rogue's generated floors play as before.

Two process methods,
`test_rogue_perception_process.RoguePerceptionProcesses.test_tuned_xeroc_continues_hostile_touch_after_recovery_and_reopen`
and
`test_rogue_perception_process.RoguePerceptionProcesses.test_tuned_xeroc_hostile_touch_journal_replays_without_source`,
failed once each after the fix: the authored xeroc's ambush now hit at seed 42.
Their tuned miss came from the defect itself, because the strike drew the same
numbers as the guise roll. These are stale fixtures under the corrected
behavior, not defects. A search found seed 321 with the same premise (an
ambush miss, then a hit after reopening). Only the seed changed, and every
assertion stands. Of the 18-hit-point seeds tried before it, each ambush hit.

## Home ranges and the bundled seed-47 bot campaign

`test_rogue_bot_process.RogueBotProcess.test_bundled_seed_47_replays_the_bots_decisions_and_projectile_receipts`
failed once: its 110-action campaign produced no confirmed projectile action.
A bisection over the unpublished AI steps found the first failing commit to be
step 5 (home ranges, packs and patrols); the test passes on main. The hobgoblin
the bot first sights at distance 8 now keeps to its home range, so the bot
swaps back to its melee weapon and the run's first volley comes at action 129.
This is a stale fixture under the intended behaviour, not a defect: one root
cause, one distinct method. The budget rose to 160 actions, and every assertion
about the shots, their recorded projectile choices and the fresh-memory replay
stands.

## RegionInput format literals in the compiled-input process tests

Hosted CI on the AI steps' pull request failed three process methods on every
platform's second Python shard:
`test_streaming_process.StreamingProcesses.test_saved_inputs_without_a_bundle_resume_after_sources_are_deleted`,
`test_compiled_inputs_process.CompiledInputProcesses.test_previous_saved_region_envelope_fails_closed_without_rewriting_save`
and
`test_compiled_inputs_process.CompiledInputProcesses.test_unvisited_halls_use_relocated_compiled_inputs_without_source`,
each with `12 != 10`. They pin the compiled RegionInput format, which step 5's
region actor fields moved to 11 and generated groups moved to 12. These are
stale tests, not defects: one root cause, three distinct methods, counted once
each, not per platform or profile. The local process selection for those steps
did not include these two modules, so CI was the first to run them. The pins
now read 12, and both modules pass in full.

## Python client diagonals and bot species speeds

Two production defects surfaced while reviewing recorded Rogue-O-Matic games.
No existing test caught either, so neither counts as natural detection.

The Python client required both sides of a diagonal to be clear for movement,
remembered routes and melee contact. The server needs only one. The bot walked
around corners it could cut and did not expect blows that landed across them.
Four `test_bot_api.BotApiTests` methods had pinned the client's own rule and
were stale oracles, not evidence of the server's behavior. Their maps now close
both sides where the test needs a blocked diagonal. New tests cover the
one-clear-side rule for steps, routes and contact, including a side not yet
seen. They fail against the previous client at those assertions.

The policy's species table gave seven monsters a speed that disagreed with the
catalog. `test_rogue_tactics` now compares each listed species' speed, strikes
and hit dice with `scenarios/rogue/catalog`, so a catalog change cannot leave
the table behind unnoticed.

Policy tests written for the older retreat rules assert decisions that the
footwork planner now makes first. Those tests run with the planner abstaining,
because the rules still decide whenever it does.

## A monster born without Health

One production defect stopped two development campaigns and probably a third.
[A wandering centaur whose dice rolled no Health](server-bugs.md#a-wanderer-born-without-health-froze-the-clock)
refused the turn that reached its arrival, and the server repeated that turn
without end. No existing test caught it, so it does not count as natural
detection. Roster tests build Rogue's creatures from chosen seeds, and about one
centaur seed in 2,000 is affected.

Two simulation regressions run 24 seeds of a foe that often rolls no Health,
through the wandering and floor paths. They failed at the refused birth before
the fix. They also run each seed under the historical rule and require the same
game wherever that rule accepted the birth. A session test reproduced the
endless turn before the refusal limit existed. Two tests inject the refusal,
because the known way to provoke one is now fixed.

## Bot exploration and unseen bodies

The live bot process tests caught one policy defect before it was committed: a
bot under attack from an unseen body struck at it while holding a ring or potion
that would reveal it. One root cause, two failing methods. Two more failures
were stale oracles. One expected a healthy bot to run from an unseen attacker,
which it now fights; the test keeps that expectation for an injured bot, and a
new one covers the healthy case. The other checks the food budget at a stair and
now starts after the rest of the floor has stopped attracting the player.

## Bot search order and healing on the run

Development games, not tests, exposed three policy defects: a last-resort search
that never searched, a player sealed off from known stairs that stopped searching
thoroughly, and a layout sample that ruled out one side of a room. Each now has a
unit regression that failed before its fix. None counts as natural detection.

One unit test and four live process tests were stale. They set only the older
search counters, or expected the player to walk to a wall before its first search
in a lit room. The process tests failed only when the full live class ran, after
the unit suites had passed.

`test_bot_launches_from_the_outer_half_of_a_shortbows_short_range` failed once on
a busy machine. The bot's shot was correct. The test asked only once whether the
enemy was ready to act, and if it was not, nobody advanced the clock. The test
now keeps asking. This is a harness race, not a production defect.

A new regression for the persistent search first passed with that search disabled,
because later stages reached the same answer. It now checks that the search runs
before them, and fails without it.

Two more search defects came from a stalled game and a generated floor: hidden
doors at corridor bends and beside a staircase were never offered as places to
search. Each has a unit regression that failed first. Neither was found by a test.
One live test of the older sweep then went stale. It relied on the staircase being
excluded to keep the newer ranking out of the way, and now turns that ranking off.

A game that starved on floor 2 exposed a loop between two unexplored edges. Its
unit regression failed first. No test had found it.

Two more games paced for hundreds of thousands of ticks, one between exploring
and searching and one between search sites. These are two separate defects. Their
three regressions failed first, and again only whole games had shown them.

Running `test_rogue_o_matic.py` directly executes no tests, because the file has
no entry point, and the command still succeeds. Earlier passes reported that way
during this work were empty. Run it through `unittest` and check the test count.

## Species rebuilt from Hit Dice

Rebuilding the Rogue species gave their attacks the adventurer's 72-tick tempo.
That exposed fixtures which had pinned the old one, not production defects. Six
process methods needed changes. The repeated Flytrap hold expected a strike every
200 ticks and outlived its level-one adventurer. The Medusa variant expected one
move after her gaze. The two Xeroc touches sent the same adventurer against a
level-12 mimic. The tutorial's trap search depended on a seed whose passive roll
missed the trap.

The sixth, the ASCII quiver test, had a race: it began the next aim while the
last shot was still recovering. Neither `can_admit_intention` nor
`character_ready` means that recovery is over. Another creature's turn can
publish that moment, so the test now waits for `recovery_remaining` to reach
zero. It passed 25 consecutive runs after failing about a third.

The encounter study had its own blind spot. Per-blow ratios were in band while
foes swung as rarely as a tenth as often as Rogue's, so fights were far too easy.
It now also judges attack tempo and win rate.

Merging this change into the bot branch left four policy tests stale. They relied on
a black unicorn that could not strike a walking player, a cheap troll, and a weak
unknown species. They now use species that still have those properties. The same run
caught one real merge defect: the branch still called a function that `main` no
longer imported there. Git had merged both sides without a conflict.

## Attack bonus in damage

No test had asked whether an attack's attribute and skill rank reach its damage.
The maintainer found the omission in review, so it does not count as natural
detection; see the [server bug register](server-bugs.md#attribute-and-skill-rank-never-reached-damage).
Three simulation tests pinned the old amounts and were stale: two count a missile's
dice and bonuses, and one compares a failed dodge with its frozen dice. Each keeps an
independent expected value that now includes the source's checked bonus.

Nine actual-process suites were also stale, from the same root cause. Seven had seeds
chosen for a fight whose length changed with damage, and two pinned literal damage.
The seeds were chosen again for the unchanged assertions. Two expected values now
come from the attacker's own hit check, so they no longer depend on a creature's
rolled attributes. One seed could no longer show an absorbed bite whose venom still
lands, so that assertion moved to a sample with a deliberately weakened bite.

## An impact that outlived its item

One production defect stopped a development campaign:
[an arrow merged with a pile that had just landed](server-bugs.md#an-arrow-landing-on-a-fresh-pile-froze-the-clock).
It does not count as natural detection. Existing tests already merged a landed
arrow and restored the result, but their older pile never had an impact on record.
The regression adds one and fails at the validity check that rejected the region.

## Work that fails during someone else's turn

Two production defects stopped four development campaigns:
[armor corroded while a scroll was read, and a form past the skill cap](server-bugs.md#work-that-could-not-finish-froze-the-clock).
Neither counts as natural detection. An existing test covered a changed armor
condition, but only as a refusal by the validator. No test finished the reading
during another actor's turn, where that refusal stops the clock.

The regressions failed with the errors the campaigns recorded. A first version of
the general rule copied the game whenever work came due. Existing tests
caught that before it was committed: they require a direct action to roll back
completely, and a release to make no extra copy. The rule now applies only when an
admitted turn has already been refused.

## Shots that could not reach their target

One bot policy defect surfaced while reviewing recorded Rogue-O-Matic games that
ended in hunger: [the bot shot at foes it could see but not hit](rogue-o-matic-findings.md#shooting-at-a-foe-behind-a-corner).
It does not count as natural detection. Policy fixtures offered a shot without
asking whether it could arrive, and two were stale: they put a foe where no floor
was known. They now include the floor. New process tests compare the predicted
path with what the real server's arrow does.

## A body measured without its feet

Reviewing a recorded Rogue-O-Matic game that starved at full Health exposed one
client library defect and one [open server defect](server-bugs.md#a-fall-onto-a-low-creature-leaves-the-player-stuck-in-the-shaft).
Neither counts as natural detection. Existing falling tests always landed on a bare
floor, and three places in the library already worked around the missing square
instead of correcting it. The regression reproduces the fall on the real server and
failed because the bot tried to walk away.

## Goals that undo each other

Recorded Rogue-O-Matic games exposed three bot policy defects in which
[two goals took turns moving the player](rogue-o-matic-findings.md#pacing-between-two-squares).
None counts as natural detection. Policy tests checked single decisions, and each
decision was reasonable alone. Two of the new regressions play a short sequence and
follow where the player ends up. The third counts broken-off trips across turns.

A later set of recordings exposed a fourth, in which
[weapon swaps for the bow turned back halfway](rogue-o-matic-findings.md#bow-draws-that-turned-back-halfway).
An existing test covered the memory of a stowed weapon, but set that memory by hand, so
nothing checked when it should be set. The new regression makes the swap itself.

The next recordings exposed a fifth policy defect, in which a player
[starved beside an unread teleportation scroll](rogue-o-matic-findings.md#starving-in-a-sealed-area-with-a-way-out).
The existing test of that rule covered only a well-fed player. The new one adds hunger.
Run reports could not show such cases by themselves: the list of what a player still
carried was always empty after a death, because it was read once the player was dead.
It now keeps the last inventory seen alive.

That list then exposed a sixth and a seventh policy defect, both
[escapes that came too late](rogue-o-matic-findings.md#escapes-that-came-too-late). No
policy test covered a dropped scare-monster scroll, and the policy followed a rule from
the original game that the server had replaced. The late teleport had a test, but only at
the point where one blow could kill.

Timing measured in the same recordings exposed an eighth, in which
[fast monsters were thought slower than they are](rogue-o-matic-findings.md#fast-monsters-thought-slower-than-they-are).
Tests checked each species' Speed and attack timing against the catalog, but its walking
pace only at Speeds 0 to 3. The new regressions check the pace of every species, and when a
rattlesnake's first blow lands.

A ninth had the player
[turn on a follower at the foot of the stairs](rogue-o-matic-findings.md#turning-to-fight-a-follower-at-the-foot-of-the-stairs).
Policy tests placed fights on open, fully seen floors, where the rule behaved. The new
regression repeats the decision with one and two squares seen around the player.

A tenth sent a fleeing player onto
[a diagonal that a foe could strike at, when a free step was open](rogue-o-matic-findings.md#walks-that-were-working-until-the-last-step).
Tests of the last-resort step ranked squares by contact and distance, and none checked it
against the planner's timing. The new regression does, for three species.

An eleventh let a player who was safely circling open ground
[walk back out of it into a passage](rogue-o-matic-findings.md#open-ground-where-a-pursuer-never-lands-a-blow).
Tests checked one step from a square where staying happened to be best, and a long chase in a
closed room with no way out. The new regressions add positions beside the passage and an
80-step chase in a room that has one.

A twelfth had [every foe strike until the last one fell](rogue-o-matic-findings.md#foes-that-kept-striking-after-they-fell)
when pricing a fight. Tests checked the attacks needed against one foe at a time, and none
priced a group. The new regression adds up each foe's blows until its own fall, for groups of
two and three.

A thirteenth left [better armor in the pack](rogue-o-matic-findings.md#better-armor-left-in-the-pack).
A test did cover it, but it asserted the overcautious rule: that scale mail is not worth trying
over ring mail. Its expected value was a stale oracle, corrected here from the published curse odds.

A fourteenth had the player
[wait for a closing monster with the bow still in hand](rogue-o-matic-findings.md#changing-weapons-beside-a-monster),
then change weapons under its blows. Tests checked the choice of weapon once a foe was in
contact, and none checked what the turns before contact were spent on. The new regression
covers a foe two and three squares away, with the bow in hand and with empty hands.

A fifteenth had the player
[go down onto a visible monster with the bow in hand](rogue-o-matic-findings.md#monsters-beside-the-player-on-a-new-floor).
Tests of descending used an empty landing. The new regression puts a monster on it.

A sixteenth [repeated one failing step until the action budget ran out](rogue-o-matic-findings.md#a-step-that-is-accepted-and-then-fails).
Tests covered a step refused before admission, and none covered one that was admitted and then failed. A paired
trial exposed it, not a test. The new regression checks both a failure in no time and one that took time.

A seventeenth [wrote off unidentified wands that a monster had resisted](rogue-o-matic-findings.md#wands-written-off-after-a-monster-resisted-them).
Tests covered wands that named themselves and wands that did nothing, and none covered an effect shown without
a name. The new regression checks a resisted effect, and that the wand is tried again only in desperation.

An eighteenth [walked up to xerocs disguised as maces](rogue-o-matic-findings.md#maces-that-were-really-xerocs).
No test covered a disguised item. The first regression passed while the fix did nothing, because its fixture gave
the disguise a known identity that the server never sends. A paired trial exposed that, and also that the bot
then walked into the maces while exploring. The regressions now use the item as the server shows it, and cover
both collecting and exploring.

A nineteenth [kept later copies of scrolls that never name themselves](rogue-o-matic-findings.md#further-copies-of-scrolls-that-never-name-themselves).
Tests covered the first reading of an unknown scroll, and none covered a second copy of a type already read.
A review of what dead bots carried exposed it. The new regression offers a further copy and expects it to be read.

A twentieth [traded blows beside a charged elemental wand](rogue-o-matic-findings.md#elemental-wands-that-were-never-fired).
Tests covered firing at a distant monster, and none asked what a fight in contact did with the wand. A review of what
dead bots carried exposed it. A first version of the fix passed its test and almost never fired in real games, because the
fixture had more clear squares than a dark corridor shows. The regressions now also cover a near wall, too little
Health for the risk, and immune species.

A twenty-first [kept trading blows that two exchanges could lose](rogue-o-matic-findings.md#reading-teleportation-instead-of-a-losing-blow)
with a teleportation scroll in the pack. The rule existed, but its test covered only a player whose other rules had
nothing to offer. A review of what happened before each late reading exposed it. The new regression has each of the two
earlier rules plan a blow and expects the scroll, with boundary, unreadable and nearly beaten cases.

A twenty-second and a twenty-third [kept the bot searching one floor until it starved](rogue-o-matic-findings.md#searches-that-lasted-until-the-food-ran-out).
Tests covered a nearby foe interrupting a search once, and a thorough search returning to the likeliest wall. None met
the same foe repeatedly or a run of bad luck beside a room. A review of games that ended in fainting exposed both. The new
regressions cover those cases, a bot at low Health that must still turn back, and joined corridors that only look like a room.

A twenty-fourth and a twenty-fifth [kept the bot pacing in front of a monster that never moved](rogue-o-matic-findings.md#pacing-in-front-of-a-monster-that-never-moves).
Tests covered a standing foe within two squares and a pile whose guard had left. None had a foe that blocked the only way
from farther off, or a guard that darkness hid. A count of ticks spent repeating one decision on one square exposed both. The
new regressions cover those cases, a foe seen again too soon, a way around it, a fight that would cost too much, and
different foes met on the way to one pile.

A twenty-sixth and a twenty-seventh [kept healing potions and wasted escape scrolls in planned fights](rogue-o-matic-findings.md#potions-and-scrolls-kept-while-losing-a-planned-fight).
Tests covered drinking outside a planned fight, and replaced the check for a nearly beaten foe with a fixed answer, so none
noticed that it was always false. A count of the healing potions left at death exposed the first, and the new test for it
exposed the second. The new regressions use the real check for both items.

A twenty-eighth [stopped fight planning whenever a flying monster was near](rogue-o-matic-findings.md#flying-monsters-that-stopped-fight-planning).
Every footwork fixture put its foes on the floor. Logging why no plan could be made exposed it. The new regression covers a
flyer beside the player, one directly overhead, one on another floor and one above a staircase.

A twenty-ninth [broke off fights with phantoms that were nearly won](rogue-o-matic-findings.md#finishing-a-fight-with-a-phantom).
The fixtures checked only that a wounded player stopped striking. Following every such fight to its end exposed it. The new
regression covers Health and blows landed on both sides of the limit.

A client defect [let the timing of polling change the names of cells](rogue-o-matic-findings.md#two-games-that-split-without-a-cause),
so one seed could be played two ways. The existing test gave every picture to the caller, so it never passed one over. Two
games that split where the tested change had no effect exposed it. The new regression passes over pictures between decisions.

A thirtieth [took an old floor's magic map for the current one](rogue-o-matic-findings.md#reading-a-second-magic-map).
Each chart fixture held one chart, drawn on the floor in play. Counting unread maps at the end of recorded games exposed it.
The new regressions carry an earlier floor's chart onto the next floor.

A thirty-first [left spent arrows lying near foes that were already dead](rogue-o-matic-findings.md#leaving-spent-arrows-after-the-fight).
The arrow fixtures covered guards that lived and guards that died on the way, but not warnings left over from the fight itself.
The maintainer saw it while watching the bot play. The new regressions kill the last guard beside the arrows, and check that a
death lifts only the dangers that foe caused.
The same fault in [exploration](rogue-o-matic-findings.md#exploring-past-foes-that-are-already-dead) was found by looking for
other users of those warnings.

A simulation test pinned a defect on purpose: it required [see invisible to need a lit square](server-bugs.md#see-invisible-never-revealed-a-phantom-in-rogue).
Recorded games in which the potion never revealed a phantom exposed it. Fixing it left one stale fixture,
`item_preparation_keeps_known_threat_reference_domains_separate`, which used blindness to make a revealed creature unnamed.

While fixing the scare-monster ward, two existing simulation tests caught faults in the first drafts before any
game was played. `a_pass_without_a_settled_record_reads_the_owner_index_and_every_owner` failed because the new
check read the whole item table, and `warm_contact_endpoints_reuse_source_geometry_but_resolve_live_target`
failed because it worked out the target's body twice. Both drafts gave the right gameplay answer.

A production defect [made teleport items do nothing on a partly loaded floor](server-bugs.md#a-teleport-scroll-wand-or-ring-did-nothing-when-part-of-the-floor-was-not-loaded).
Tests of teleport scrolls, wands and rings used floors that were loaded whole. A search for emergency scrolls that had not moved
the bot exposed it. The new regressions leave the far end of the floor unloaded, for all three items.

## 3D client render passes and painted rock

Two production defects reached a running client because no test looked there.
The merged render passes asked for the same data twice, which the engine reports
only when a system first runs, after the window opens. A unit test now initializes
every pass beside a world. Painted rock left unpainted texels beside narrow
or slanted triangles, so rounded timber showed dark specks. A screenshot found
it. The new test checks every texel that filtering can reach from a narrow
strip. It failed before the first fix, but it only tried upright strips, and a
second screenshot showed specks on slanted posts. It now tries both.

Two paint tests were stale after that fix. They assumed one enlarged triangle
under each exact one, and the paint now runs in strips along outer edges. They
still require all of it to go down before any exact triangle.

Merging the sprite client exposed one more production defect before release.
A refused save stops automatic retries, but a 3D tap already waiting behind the
refused action was still sent as soon as input reopened. Each side's own tests
passed. The new scene test queues a tap behind a refused action. It failed when
that tap was sent, and only a new tap may now try again.

The hosted 3D smoke test then exposed a harness fault. The client shows its
window a few frames after its first settled picture, but the driver looked for a
visible window once, as soon as a picture arrived. On a software renderer that
was too early. The driver now waits a bounded time. Its tests still reject an
ambiguous window, a client that has ended and a failing search.

## Check the item after a journey and the picture before the next tap

**Graphical input.** The maintainer saw a tap on a distant item end in a
walk without a pickup. Checking the final square alone missed that defect.
The [sprite process tests](../../crates/client-sprite/scripts/test_sprite_process.py)
tap the potion, inspect the pack and reopen the adventure. Travelling to
the same place from the map leaves the potion on the floor. A creature
appearing on arrival also stops the follow-up. An independent observer
checks the time spent and what the player actually carries.

In Sunken Wilds, collecting the food near camp left a potion partly
covered by the objective. Tapping the visible bottle opened the journal.
The process test follows that exact route with touch controls and checks
for a walk, a reach and a potion in the pack. A separate drawing test
checks mouse and touch layouts with both a creature and an item on the
square. Tapping the moved caption must still open the journal.

Delaying just the picture exposed another failure. The turn could finish
and input could reopen while the previous floor was still on screen.
Holding the actual observation past the waiting notice tests this gap.
The client now waits for that picture before resolving a pickup or accepting
the next step. Releasing the delayed reply must restore control and spend
each intended action once. This test covers a live connection. It cannot
establish the outcome of an unanswered action after a disconnect.

## Measure motion between cells

An animated walk cycle can pass a pose check while the player stays put
and the field jumps several cells. The [travel tests](../../crates/client-sprite/scripts/travel_cases.py)
track a doorway during a seven-step pickup, a kestrel moved by another
player and a pillar beside the camp. The pillar must follow the two legs
of a turn, including the diagonal. Every crossed cell needs multiple
distinct positions. The tests verify the endpoints and the actual turns.
Smaller tests cover delayed frames, simultaneous movement, the small map
and changes in lighting. The [capture suite](../../scripts/test_capture_process.py)
checks the pixels used to measure travel. It compares complete RGB rows,
including a mix of filtered and unfiltered rows, and rejects short,
overlong, truncated and trailing data. The decoder check runs without a
window alongside the ASCII test that compares a saved frame to the display.

Two 36-step returns through a corridor with two bends reproduced a full
cell jump on the final frame. One uses an independent observer. The other
resumes a local save and checks each recorded step. Compare the stair and
player positions at every presentation, including points inside the last
cell, and compare the brightness of the same two floors at a distance
and on approach. A slow or late draw must preserve the same relationship
between wall light and the distance walked.

The [host connection test](../../crates/server/tests/it/host.rs) caught
an extra query on each of five steps when the host began sending pictures
on its own. A final ordered request exposes duplicates that could replace
the pickup's input context. Resumed walks of one and seven cells also
check a single pickup and the next deliberate step in the save.
The [host tests](../../crates/server/src/run_tests.rs) compare how many
times the engine builds a full picture with and without step updates.
Building each one again for the immediate hazard check added five extra
pictures to the same five-step route. Both modes must do the same amount
of work to build those pictures.

Two more runs use the same destination in Peaceful Menagerie. The
sprite tests count the alternating strides on screen and compare them
to the observer's completed steps. In the blocked case the last line
of narration mentioned losing sight of a yeti. The missing explanation
for stopping reproduced in the running game, in the map interaction
and in the field state. The game now reports the blocked path when
control returns and keeps the other message in the journal.

## Match the appearance the player can see

In Mob Arena the two sentinels and the arcanist previously had named
models but no public artwork in the scenario. The
[ordinary character check](../../scripts/test_creature_process.py)
verifies the three public assets and their inclusion in the palette.
The sprite check examines the uniforms, hostile markers and the
inspected ally's portrait. In a second copy the palette still contains
the artwork but the actors omit their appearance. The same names and
factions must produce only the individual fallback clothing. This
keeps the original disclosure check independent of the new art.

## Verify what a tap spent

The [archery tests](../../crates/client-sprite/scripts/bow_cases.py) use an
independent observer and the saved action history. They check the exact
projectile bearing, ammunition count and unchanged position after a tap.
Choosing a quiver and backing out of a picker must cost nothing. Weapon
swaps must take the expected turns, including when a curse prevents
removal. Without arrows the hero must stay put and keep the bow.
Inspection checks include returning to a drawn bow, reading the presented
card without taking a turn and seeing the pickup confirmation when the
field has moved beneath a stationary pointer.

One range test places the only arrows at inventory row 129. The shot,
quiver and manual aim must reach them after an empty scan of 128 rows.
Cancelling an aim must leave the arrows and the turn alone.
The [Windows touch tests](../../crates/client-sprite/scripts/touch_cases.py)
use native contacts over a verified game window. A held finger must
preview the same creature that lifting it inspects, even with a keyboard
cursor on another tile. After a touch, moving the mouse and pausing
before clicking must use its new position. The observer and action
history distinguish free inspection from a shot.

The shared connection also serves the 3D client. Its [scene tests](../../crates/client-3d/src/scene/tests.rs)
delay an attack after a pursuit. The temporary message must clear when
the attack succeeds, or pursuit can send a second attack. A real refusal
must remain visible. The [native 3D checks](../../crates/client-3d/scripts/test_client_process.py)
delay a queued pickup over a live connection.

A map page can reach the window between pressing and releasing a
button. The [Windows and X11 checks](../../crates/client-sprite/scripts/test_sprite_process.py)
hold the first map page until the mouse is down. The stairs must appear
before release. A press on Map must still open the map. A press on a
zoomed map must inspect the original square without taking a turn.
The [input checks](../../crates/client-sprite/src/ui.rs) also move the
map under the press. Releasing over a different square must do nothing.
Background training and detection pages must leave a first keypress and
the player's position in an unrelated menu alone.

A player who spent twelve seconds reading the journal could open Magic
Detection and see no signs. The connection had counted that time against
a ten-second request that began only when the player chose the reading.
The [connection tests](../../crates/client-common/src/connection_tests.rs)
account for a cancelled read before a new picture or chart request.
Waiting on a request that already exists must still consume its budget.
If input interrupts a palette write, resuming it must respect that same
deadline before sending any new request.
The [sprite process test](../../crates/client-sprite/scripts/test_sprite_process.py)
keeps the journal open for twelve seconds, checks the first sign and
then reads all 1,024 marks on a separate map without spending a turn.

In Peaceful Menagerie the native checks send the player to the same
floor tile with two seeds. Seed 7 reaches the tile in twelve steps.
With seed 42 a jabberwock blocks the third step. A passive relay counts
the player's moves on the game connection and checks the destination,
step count and outcome against the server's final travel report. A second
client would ask for extra views and map pages during the timed walk.
The check requires the player to animate every move, stop on the right
tile and keep moving through consecutive steps. It checks that wandering
creatures also move without pauses between chained steps. The 3D journal check
renames a place on the map, saves a note with F5, reads both back with
Ctrl+P and opens the charts with F11 without moving the player.

## Confirm delayed saves

A refused action and a delayed save have different outcomes. The
[archery check](../../crates/client-sprite/scripts/bow_cases.py) holds
the real writer after a wait. A separate save confirms it is overdue.
The first warning comes before any shot. Keep the warning visible
without abandoning a bow choice or pending pickup. A matching
refusal after the click must explain that the shot could not start. An
observer checks the time and ammunition before release. After the
writer catches up, one new click must fire the chosen spare arrow.
The saved record must contain exactly one wait and one launch.
A refusal during a fetch also cancels the pending pickup.

A storage warning arriving between weapon removal and execution used to
interrupt an admitted swap. The relay test verifies both paid actions.
Replaying the earlier warning verbatim tested a different case. Its old
cursor required a fresh snapshot and correctly stopped the swap. A pair
of tests now checks both contexts. The observer confirms removal and the
test finishes saving it before releasing the interrupted stream. This
isolates the warning from a genuine second-turn refusal on a slow disk.
Cancelling in the same interval must leave just the admitted action. A
separate test delays the reply to manual aiming until the menu is open.
It must leave the menu in place and spend no arrow. The
[3D scene tests](../../crates/client-3d/src/scene/tests.rs) check that
a warning during a delayed attack cannot produce a second blow. A refusal
stops pursuit even when the creature remains in reach.

The Windows close check holds the real save writer after a turn and waits
for the server's queued-save reply. It then releases the writer and checks
for a later acknowledgement, a clean process exit and an unchanged turn.
The [connection checks](../../crates/client-common/tests/it/recovery.rs)
use identical error text for different outcomes. Only the matching
queued-save code permits another durability check. An ordinary close
and a storage failure keep their original behavior.

## Check that the tablet leaves the saving screen

On a Fire tablet, **Save and quit** once left a frozen saving screen even
though the next cold start restored the Amulet. A successful reload alone
would have missed the failure. The Android entry point now follows the 3D
client's exit path once the save and private host have closed. The
[child process test](../../crates/client-sprite/src/android_exit.rs)
uses buffered output to detect normal process cleanup and checks both exit
statuses. It cannot reproduce a specific graphics driver stall.

The native game test switches adventures, picks up a potion, selects **Save
and quit**, waits for process exit and reopens both saves. On a tablet,
also switch away from the map and back, then repeat the quit and relaunch
with more than one adventure in the same session. Check that the original
process disappears before reopening the app. A forced stop would mask the
failure.

To check **Continue**, load the older of two adventures and quit without
spending a turn. Reopen the client and check the time and inventory after
continuing. Save modification times alone identified the wrong game in
this case. A rendering test checks that changing the selected adventure's
name or seed also changes the Continue button.

## Fitted Fairy forearm foliage and worn-layer ownership

Local paired 3D views revealed that the native leaf cuffs were separate
unscaled joint children rather than composed forearm pieces. In a solid
equipped robe, their leaves visibly broke through the sleeve. The shared
forearm plan now owns the fitted cuff and its wrist fastening. The
[mesh witness](../../crates/client-3d/src/creatures/geometry/foliage_parts.rs)
checks all six body variants on Fairy and Human recipients, both sides,
actual retained arm contact, the complete band and clearance from the
hand pivot. The
[slot witnesses](../../crates/client-3d/src/creatures/outfit/slots.rs)
check removal by shirts, gloves, sleeves and bracers, retention under an
ordinary breastplate or cape, restoration and independent livery.

Three distinct test issues arose during this change: one existing pigment
test still referenced the former leather-only structure; the new wrist
witness looked at the palm pivot instead of the authored bracelet seat
(two failed executions); and an existing source-boundary check assumed
the independent bracelet was the only possible band owner. These were
fixture/oracle issues, not three production defects. The corrected tests
retain the independent pigment checks, the full actual bracelet witness
and the single resolved forearm emitter's layer-order checks. The paired
local robe, glove, cloak, plate and sword-grip views independently check
that apparel replacement does not erase a native cuff when it should
remain visible or let hidden leaves protrude.

## Sewn Fairy torso details retain their garment's layer

Local 3D inspection showed native gold vine scrolls drawn over an equipped
robe and apron, and the native court collar protruding through the robe's
cowl. Both are layer-ownership defects, not failures of the ribbon fitter.
The [emitted-mesh regressions](../../crates/client-3d/src/creatures/geometry/biped/fairy.rs)
first failed on the unchanged renderer: all mid-torso scroll vertices
(766–776 per wearer) moved when either the robe or apron was equipped,
across six body variants. The first male robe fixture retained all
266 sampled upper collar-rim vertices when none should remain. The open
cloak did not move the embroidery.

The transferred torso-ornament recipe now emits the scrolls against the
inner garment before unrelated outer pieces, and resolves the separate
collar against the neck layer. The same cowl predicate determines robe
emission and collar coverage when a hat displaces the hood. The original
native attachment check now reads the actual retained gold mesh instead
of reconstructing ornament positions from the completed matte surface,
which would repeat the original wrong-layer fit. Both Fairy and Human
recipients retain the collar under an open cloak or apron and yield it
to the robe; the shared Vampire collar tests include the hat combination.
The costume-transfer, slot replacement and independent dye checks
cover the recipe rather than the wearer's species.
The actual collar-root witness also checks all three builds on both
species against the recipient's retained torso support, independent of
the upper-rim ownership check.

## Front apron retains the underlying short skirt's motion

A hard dark oval on the exposed side of a Vampire's Argent tunic
persisted in the same ambient-only capture, ruling out a directional
shadow. The [actual-mesh regression](../../crates/client-3d/src/creatures/skirt_contact_tests.rs)
on unchanged production measured 87–93 mm of thigh protrusion through
the retained short Vampire skirt with an apron and 106–113 mm through
the Human tunic. Both native controls had zero measured penetration at
all three builds. The original oracle also required every sampled
Human motion ray to hit cloth; that was incorrect for its short exposed
hem, which has fewer legitimately covered rays than the closed Vampire
skirt. The revised oracle preserves the full closed-panel check and
requires actual positive leg/cloth samples on both sides.

The front-only apron used to opt the surrounding skirt out of normal
thigh motion. The inner skirt now retains its motion owner; the apron
uses its independent contact solver against actual published private
inner mesh faces selected by skirt-layer identity, not species or
motion profile. The [ownership test](../../crates/client-3d/src/creatures/skirt_motion.rs)
checks that the overlay is not a thigh-driven mesh and that missing
or self-referential layer identity supplies no support. The
[apron contact witness](../../crates/client-3d/src/creatures/apron.rs)
now also measures the native Human and Vampire in both sexes through
rest, walk and strike, checking the outer panel against retained
cloth rather than only the leg anatomy. The same upper-leg sample
counts and poses are preserved with and without the apron.

## Conservative projected cloth-contact indexing

The same projected contact calculation serves dynamic aprons and
fitted garment ribbons. Real apron requests collected from four
native Human and Vampire wearers at four motion ticks contained
1,710–1,810 cloth faces and 36,080–44,380 support faces per request.
The [candidate-selection oracle](../../crates/client-3d/src/creatures/projected_contact.rs)
compares the indexed result with exhaustive narrow-phase evaluation:
80 deterministic cases mix positive and empty contacts, negative
coordinates, shared output nodes, duplicate cell membership, both
windings, degenerate faces and supports crossing the projection
boundary.

Whole-garment rejection uses the existing conservative face bound;
cell ranges intersect before indexing, and a per-face visit stamp
prevents processing a support twice. Neither change modifies exact
triangle clipping, depth interpolation or the outward-only maximum.
All sixteen recorded workload results matched the old indexed
algorithm bit for bit. This is a contact-kernel correctness comparison,
not a requirement for camera-dependent pixel equality or a frame-rate
benchmark.

## Upper-thigh clearance of short trousered tunics

Ambient-only captures of each male Vampire build reproduced an
upper-thigh crescent even without the front apron. The
[actual-triangle walk regression](../../crates/client-3d/src/creatures/skirt_contact_tests.rs)
samples the band above the earlier apron witness, in the same 20 Hz
motion as the capture. Unchanged production protruded 16–20 mm on
Vampires and 46–66 mm on Humans; rest poses were clear. The first
candidate used the existing angular swing-ease profile but failed
retained-skirt/apron, armored layering and idle-publication contracts,
despite removing the measured penetrations. It was rejected.

The ordinary single short tunic instead uses the compact profile of
its composed thigh mesh, shared with the existing limb contact
infrastructure. The correction is limited to the upper front and
relative to the neutral envelope, leaving the pinned waist, free
hem, equipment and explicit relief recipes in their existing owners.
The same actual-triangle oracle exercises all three builds of both
models plus an equipped Vampire and the worst Human build; it also
checks the retained panel against the actual apron back face and
requires no rejected outer solves. The
[paced/full motion oracle](../../crates/client-3d/src/creatures/skirt_motion.rs)
checks that the compact profile is active and bounded reuse compares
against the last published mesh.
Repeated forward rays reuse the posed limb bounds and one transformed
ray direction per limb; the [independent forward-query
oracle](../../crates/client-3d/src/creatures/visual_contact.rs)
compares 24,600 rays across six paired leg bends with the uncropped
cylinder calculation, including positive and empty contact. This
preserves the same correction and narrow-phase arithmetic.
A separate local experiment used 32 actual native Human and Vampire
motion requests (14,864 upper-cloth queries, including 2,544 positive
contacts) and compared every result bit for bit with the uncropped
calculation. It measured the contact kernel, not renderer FPS.

## Invocation, observation and drain gestures use the occupied grip state

Local motion captures exposed a held weapon obscuring the face during
nonoffensive gestures. The animation and effect source now share the
resolved grip choice. The [effect pose witnesses](../../crates/client-3d/src/creatures/effects.rs)
exercise free, occupied and delayed equipment-swap cases, including the
effect origin at launch. The [actual attached-prop witnesses](../../crates/client-3d/src/creatures/rogue_tests.rs)
cover biped focus and hand cues, quadruped rider cues and drain actions;
they check actual head clearance, native and disclosed held grips, and
ordinary weapon strike controls. A Centaur's offensive spear is not
reassigned to a nonoffensive pose, and a missing shield mount supplies
no usable grip.

The drain witness covered 324 poses across models, body variants and
loadouts and 432 attached-prop samples, including recovery; it found
no head crossings in the accepted result. Separate rest and ordinary
strike captures guard the existing character motion.

## Shared four-foot support and fall contact

The jump preview formerly left supported quadrupeds near the floor
while lowering the torso. The shared [animation witnesses](../../crates/client-3d/src/creatures/animation.rs)
check actual four-foot support sockets, planted endpoints, apex tuck,
walk/landing continuity and dense rotation samples across nine rigs.
The accepted motion is a visual review animation, not a new gameplay
jump ability.

The [corpse witnesses](../../crates/client-3d/src/creatures/rogue_tests.rs)
measure actual geometry rather than a nominal root height. Reaching
Zombie arms now release during collapse; ordinary Human, Vampire and
Wraith controls preserve their settled carriage. Rigid arthropods had
unsettled ground contact; the shared support solve was exercised in
144 fall/revival cases. A Drider's articulated rear platform formerly
buried more than a metre of its body below the floor. The radial
support solver now settles actual core and limb geometry together;
36 fall/revival cases check floor clearance and continuity. Local
matched renders verify the fall, settled corpse and unchanged living
motion. A more complex proposed support cache did not demonstrate a
clear construction-time benefit and was not adopted.

## Permanent cranial anatomy owns its space beneath clothing

Solid issued helmets and transferred decorative crowns formerly
intersected Medusa's living serpents. The [headgear tests](../../crates/client-3d/src/creatures/geometry/rogue.rs)
check the actual crown against 144 issued and 120 wardrobe poses.
A separate [skinned veil witness](../../crates/client-3d/src/creatures/geometry/veil.rs)
exposed the bridal veil's gold trim intersecting the crown, even after
the circlet had been fitted. The accepted attachment keeps the trim
below the actual serpent crown throughout rest, gaze, movement and
collapse; it clears all 18 tested poses. Ordinary headgear and veil
controls retain their geometry.

A raised cloak hood also incorrectly removed permanent lateral horns
on Horned Reapers and Bile Demons. The shared crown-clearance decision
lowers incompatible hoods without removing the native horns or their
permitted adornments. The [actual horn witness](../../crates/client-3d/src/creatures/geometry/dungeon_parts.rs)
checks the resulting anatomy rather than assuming that a head-slot
replacement may remove permanent anatomy. Explicit head-slot owners
retain precedence.

## Wing gap follows the actual dorsal mount

The [wing and cape mesh witnesses](../../crates/client-3d/src/creatures/rogue_tests.rs)
exposed outerwear crossing wing surfaces beyond their attachment
region. The common dorsal profile uses the actual bilateral mount
spacing and height, preserving the spine band and a gradually flared
lower cape. The asymmetric cape test then reproduced a distal contact
in the tattered Dark Angel cut even when the symmetrical fit passed.
Row-width scaling fits the existing authored sweep without replacing
its folds or torn edge with a symmetric panel. The accepted cases
clear distal wing contact while retaining the near attachment region.
Tests exercise actual cloak meshes and styled back panels, with native
and ordinary armor controls; matched local captures check the
silhouette rather than imposing a pixel-based gate.

## Resolved limbs and regalia own their equipment materials

Salamander walking shoes formerly covered the hock like tall boots.
The [digitigrade footwear checks](../../crates/client-3d/src/creatures/geometry/biped/salamander/wear.rs)
exercise the actual authored coverage, both feet, planted soles and
the Goddess, Juliet and Royal Princess wardrobe recipes; bare and
re-equipped variants retain their appropriate metallic straps. The
same model's gloves and the Bile Demon's decorative forearm bracers
exposed a separate angled-arm ownership problem. The [composed arm
witnesses](../../crates/client-3d/src/creatures/rogue_tests.rs) now check
the actual forearm frame, independent glove, robe and wrapping layers,
skin/cloth/metal finish and restoration.

The [regalia cache regression](../../crates/client-3d/src/creatures/geometry/biped.rs)
reproduced an order-dependent footwear defect: plate-first construction
could leave the native model with bare-looking feet, while native-first
construction preserved its native footwear. Native shoe identity and finish are independent of body
armor; hidden decorative greaves yield to the robe or plate. The
warm replacement, reverse-load, restoration and dye paths distinguish
actual recipe keys rather than relying on one cold-render order.

## Shared fitted mesh and limb contact construction

The [fitted-corner oracle](../../crates/client-3d/src/props.rs) compares
actual corner positions, normals, pigment and shading with the old
append path, including a nonlinear map and different normals on
coincident vertices. Only mapped positions and normal transforms are
reused for covered hair; neither material attributes nor corner
normals are shared. Local construction measurements are not a frame
rate claim.

An initial ray-based robe sleeve fit was unnecessarily expensive and
could miss narrow support features between rays. The [sleeve and
winding witnesses](../../crates/client-3d/src/creatures/geometry/equipment_outerwear.rs)
check clipped triangle strip extrema and dense actual surface support.
Prepared winding rays use a shared exact intersection calculation
with conservative axial candidates. All 5,856 tested prepared rays
match the direct result within 20 micrometres. Local captures cover
Salamander, Human and Bile Demon forearm coverings; no runtime contact
query was added to these fitted material recipes.

### Fitted headwear with lateral-horn apertures

Issued hats and helmets previously removed permanent lateral horns
rather than fitting around them. Headwear now reserves two convex
envelopes derived from the actual horn and root geometry at the
wearer's mesh detail. The [issued headwear witness](../../crates/client-3d/src/creatures/geometry/equipment_headwear.rs)
checks 132 sex, build, species and gear combinations, retaining actual
horn samples and confirming each remaining headgear triangle is
outside each reserved volume. The [clipping oracle](../../crates/client-3d/src/props.rs)
independently verifies area, winding and interpolated corner
attributes after subtracting an enclosed rectangle. This is a
local, construction-time opening, with no per-frame collision or
remeshing.

Legacy helmets and wardrobe hats now use the same scoped opening,
rather than removing permanent anatomy. The [attachment-scope
witness](../../crates/client-3d/src/props.rs) verifies the original
material prefixes and the local clipping area under a rotated,
nonuniformly scaled transform. The [composed wardrobe
witness](../../crates/client-3d/src/creatures/geometry/head.rs) preserves
the actual lateral horn vertices for every eligible wardrobe and
legacy helmet, across the resolved Horned Reaper and Bile Demon body
presentations and builds. Bile Demons resolve a single authored body;
the test does not pretend that an unsupported preview is another
body. Local matched rest and strike views retain the permanent
silhouette while keeping the recognizable hat, crown or helmet.
Curved horns benefit from sectional rather than whole-horn
clearance. The [section witness](../../crates/client-3d/src/creatures/geometry/dungeon_parts.rs)
covers actual horn and root surfaces across resolved bodies, with
each section contained in the former coarse envelope. Both sleeve
support and horn clearance now use the same exact strip vertices
(original vertices and edge/plane crossings). The [strip
oracle](../../crates/client-3d/src/props.rs) checks a triangle which
has no corners inside the strip. Local comparisons show the curved
Bile Demon horn's helmet opening no longer unnecessarily exposes the
upper side of the head, and brim trim retains more of its authored
shape. Isolated construction measurements show a modest extra cost
for tighter-fitting headwear; neither path adds per-frame work.

### Physical missile release and source-picture ownership

The [tutorial network witnesses](../../crates/client-3d/src/net/projectile_tests.rs)
use the actual server and the window's ready boundary to exercise both
cell and directional shots. A shot with no combat victim still carries
its authoritative missile effect, so it owns a release cue without a
matching ability event. The visual source is bound once to the effect's
own disclosed picture, not reconstructed from a later frame. The folded
picture regression caught a newer crossbow replacing the original bow
in the first candidate. The [projection witness](../../crates/client-3d/model/tests/it/combat.rs)
checks stable origin keys, missing and reappearing cells, and the original
resolved grip identity; a surviving visible fragment cannot acquire a
source from a different picture. No server or protocol change is needed.

The [reaction witness](../../crates/client-3d/src/creatures/reaction_tests.rs)
checks one cue for paired and unpaired releases, unchanged flight timing
when equipment changes before playback, and input reservation through
flight even without a target. The [attached-prop pose witness](../../crates/client-3d/src/creatures/rogue_tests.rs)
checks six resolved bodies with either grip and both launcher models.
Local matched front and angled captures retain secondary held weapons
and the ordinary resting silhouette while adding readable release cues.
No projectile, launcher, path connection, or direction is inferred from
undisclosed geometry. The poses do not simulate a moving bowstring.

### Grounded action entry retains the solved contact

The [posed-foot witness](../../crates/client-3d/src/creatures/strike_entry_tests.rs)
measures the actual rendered ankle and sole across a walking-to-attack cue.
The first red result found 18 excessive early displacements across six
biped styles, while the previously supported Human and Hobgoblin controls
remained within the same bound. In particular, Orc's worst normalized
first-40-ms shift fell from 0.270 to 0.026 metres, Troll's from 0.221 to
0.021 and Zombie's from 0.284 to 0.027. The snapshot is the solved support
of the actual grounded rig, not a predicted pose keyed to a creature name
or preselected attack. The compatible physical action owns admission and
its ordinary authored destination; the carried support releases before
impact. Nonphysical cues, jump, projectile release and stale/replaced
rigs retain their separate lifecycles.

A residual Orc case was the swing clock crossing its phase boundary while
the real ankle remained virtually at its world anchor. The physical-anchor
witness retains support in that case; during braking the stored starting
point may be airborne, so the existing settling progress and order remain
authoritative. The original synthetic admission fixture now advances the
walk phase after seeding the contact and verifies the actual swing ankle
has left the anchor; its original support and stale-cue assertions remain.
Ground-bird and four-foot meshes use the same handoff admission, with
separate authored destinations and the actual terminal sockets. The
additional tests exercise other physical attacks and braking across five
body types rather than adding a species-specific exception.

A same-script local review compared 156 front and side frame pairs across
12 models, including existing Human, Hobgoblin, Emu and Aquator controls.
At the sampled walking-to-attack entry, Orc's previously stationary foot
moved 75.4→11.1 mm by the next 66.7 ms, Troll's two feet
176.1→25.8 and 263.5→38.7 mm, and Zombie's two feet
59.4→8.7 and 301.0→125.9 mm. The later foot positions at the sampled
post-transfer strike and resting frames were unchanged across all 12.
The local CPU pose timings for three matched scripts increased by
1.1–3.0 microseconds per rig step; these are scene-specific timings, not
frame-rate measurements. The improvement retains the original silhouette,
authored attack and later stance rather than holding the feet indefinitely.
All 483 selected native checks, including the 13 focused entry tests, and
the exact renderer build passed.

### Grounded attack recovery returns ownership to ordinary travel

The [posed-foot recovery witness](../../crates/client-3d/src/creatures/strike_entry_tests.rs)
exercises walking, a physical attack, and resumed travel before or at
expiry, including a change of travel direction. The initial regression
found 13 excessive shifts across eight actual biped rigs. Preserve the
last published ankle positions and start a complete swing from the actual
free or trailing foot, rather than resuming the pre-attack gait clock.
Ordinary travel owns support while the upper-body attack finishes; a
stationary recovery retains the authored step. First touchdown, rapid
turns, braking, cancellation and zero-time pose refresh have independent
controls. The worst normalized overlap displacement fell from 0.340 to
0.066 metres. Fast-turn speed and displacement-change bounds also compare
against matched ordinary walking, rather than demanding an attack
recovery be less mobile than the same unencumbered gait.

Local inspection of 178 matched moving frame pairs and stationary/cancel
controls found the Dark Elf turning expiry's planted foot shift fell
from 227 mm to effectively zero. Sampled pre-overlap, stationary and
cancel joint positions were unchanged. Pose CPU timings in five matched
scenes varied in both directions, not a measured frame-rate gain. All
484 selected native checks (including 11 focused recovery tests), strict
Clippy, documentation, CI registry and the exact renderer passed.

A separate layered Maiden skirt and apron comparison improved foot
continuity but exposed an existing hip/knee fabric breakthrough, confirmed
in ordinary turning without any attack on the original renderer. The
walking handoff can change the timing of this exposure. This movement
checkpoint is separable from garment fitting; it does not establish
visual acceptance of that outfit, which needs a shared fitting review.

### Combined December 31 branch

Merging main into the typed-perception branch raised no conflict for a new
server-written sentence about sliding off a creature, but it no longer compiled.
It is now a typed fact, and the slide test checks who perceives it. One process
run in 1,088 exposed a harness race, not a production defect: the
[queued transfer test](../../scripts/test_intention_process.py) sent a bystander's
wait before that client had received the picture changed by a wizard teleport.
It now asks for the current picture first; its assertions are unchanged.

### Sprite death poses and observed corpse handoff

The [fall witness](../../crates/client-sprite/src/cast/tests.rs) checks all
64 authored cast designs with both fall directions: the original integer
palette is preserved, sufficient opaque silhouette remains, and the finished
pose reaches the common ground row. Fitting uses actual opaque pixels, not
empty bounding-box corners; wide bodies and trailing forms therefore retain
their readable silhouettes. The rendered living actor supplies the fall, but
a known corpse item uses only its disclosed body appearance, not inferred
equipment.

The [board witnesses](../../crates/client-sprite/src/board/motion_tests.rs)
exercise the retained player's delayed lethal impact and a departed body
among multiple observed items. A unique new corpse with matching disclosed
body evidence can replace its own pile slot during the fall; unknown,
ambiguous, previously present, out-of-sight, and undisplayed fourth items
cannot be claimed. At settlement the ordinary item draw order resumes
without reflowing neighbouring slots. A corpse-free departure settles before
dissolving during the existing playback window.

All 296 native unit tests (45 board motion tests), 72 client integrations,
and strict all-target Clippy passed. Local inspection covered all 64 cast
designs in upright, mid-fall, and settled poses and 22 actual retained and
crowded-pile board captures. The last refinement changed only the three
captured settled-pile frames before playback expired; the retained-player
captures were unchanged. These comparisons are visual review, not a
pixel-equality CI gate. Native desktop process acceptance was not run
because a local display was unavailable.

### Sprite pickup retains exactly one visual owner

The [ground handoff witnesses](../../crates/client-sprite/src/board/motion_tests.rs)
reproduced both sides of a timing defect: a caught-up picture removed the
item before the reach, while an older picture kept drawing it after the
pickup. The board now restores the disclosed old floor icon until reach
contact, then transfers presentation ownership to the moving item. The
client retains the server's existing committed outcome sequence, exact
source/result IDs and quantity in its work cues. An outstanding transfer
only affects the visual ground layer until the picture covers that
sequence; the interaction and inventory models remain authoritative.

The focused cases exercise partial stacks, two identical-looking items,
repeated outcomes, batched transfers, a picture covering only an earlier
transfer, a later drop into the same exact floor stack, lost sight, and
an unconfirmed intention. A caught-up picture following an earlier partial
pickup retains only the known remainder until contact. The ordinary pile
ordering is preserved before contact and the exact taken rows disappear
at contact. The renderer never invents a source cell from an inventory
row or guesses that an intended pickup succeeded.

A [folded arrival witness](../../crates/client-sprite/src/board/motion_tests/travel.rs)
also reproduced the reach interrupting an ordinary stride: the handoff
occurred at 100 ms even though the observer arrived at 200 ms, and the
retained-picture prop followed the old cell. The reach now starts at the
observer's own presented arrival, with handoff at its contact; a longer
unrelated creature's walk does not delay it. The item travels to the same
presented hero anchor independently of the observer's coordinate frame.

Local review of eight stationary and 30 arrival current/retained board
frame pairs found the same single floor icon before contact, one moving
item afterward, and no floor icon at completion. The arrival samples also
include the longer bystander's route. These images are visual inspection,
not a pixel-comparison CI requirement. All 301 Sprite unit tests (50 board
motion tests), 72 client integrations, strict all-target Clippy, and 138
shared-model tests including documentation examples passed. The shared
production transport compiled in the Sprite integration build; seven
3D compositor tests passed with the same work-cue change in the local 3D
quality branch. A separate 3D build from the newer checkout exhausted local
build space, and native desktop process acceptance was not run because a
local display was unavailable. No server, wire-protocol or save-format change
is needed.

### Physical projectile presentation uses disclosed source evidence

The shared [release resolver](../../crates/client-3d/model/src/projectile_presentation.rs)
requires original pictured grips and the first disclosed flight leg. Both
graphical clients use this evidence rather than guessing a launcher from
equipment in a later picture. A thrown object uses a physical open-hand
release without a magic accent; an ambiguous or vertical release can use
a neutral brace. Hidden fragments continue their disclosed flight without
inventing a visible launch. The source must still match the presented
actor location and, for a launcher, the original grip.

The Sprite board regression covers stable launch, later-equipped bow,
throw beside a bow, swapped and moved launchers, ambiguity, and hidden
origin. Local inspection of 28 board captures found the intended physical
gestures and retained visible flight; 19 captures were unchanged by the
final removal of magical release accents. All 303 Sprite native tests
(52 board witnesses), 72 client integrations, strict all-target Clippy,
and 140 shared-model tests including documentation examples passed.
Three 3D presentation tests and five projectile projection tests passed
with the same shared resolver and adapter in the local 3D quality branch.
This is a client-only change, not a server, wire-protocol or save change.


### Sprite concept identity across motion strips

The Hobgoblin's two idle poses and five eight-frame motion strips were
revised toward its approved Bold Storybook reference and the procedural 3D
model, rather than attempting a downscaled 3D rendering. The existing
silhouette, facial features, pose timing and equipment cutouts remain.
The [cast witness](../../crates/client-sprite/src/cast/tests.rs) failed on
the original missing collar material and checks signature materials and
the removable held grip throughout the cycle. The
[board witness](../../crates/client-sprite/src/board/motion_tests.rs) checks
that movement and equipped melee remain animated; optionally set
`TOR_SPRITE_CONCEPT_CAPTURE` for local board captures. Local inspection
compared all 42 body frames at native and enlarged sizes and seven matched
board captures of idle, walk and armed melee. The revised art retains its
identity on the actual board. These comparisons are not pixel-equality
CI requirements. All non-Hobgoblin atlas cells and palettes were preserved.
All 305 Sprite unit tests and 72 integrations, strict all-target Clippy,
formatting, documentation, architecture and CI-registry checks passed.
The final lossless PNG encoding preserves the original sheet metadata and
palette and slightly reduces all six sheet sizes.

### Aquator sprite contact silhouette

The Aquator's sprite now follows the concept's low amphibian silhouette,
dark eyes, warm lower jaw, orange dorsal ridge and paired downward contact
tendrils. All 42 poses retain the established body and limb motion; melee
adds a directed visible tendril sweep rather than a projectile effect.
The cast witness fails on the original raised antenna tips and checks the
lower contact tips and cream jaw throughout the atlas. The generalized
actual-board motion witness covers the walk and melee pose transitions.
Seven local old/new board frame pairs and the subsequent contact-tip
readability refinement were inspected; all seven Hobgoblin control frames
and five Aquator non-contact frames remained identical in that refinement.
The bright connective stem retains a readable physical connection to the
orange tip against the actual floor. All six sheet sizes are slightly
smaller and all other body and equipment cutouts remain unchanged.
All 307 Sprite native tests (54 board witnesses), 72 integrations, strict
all-target Clippy, formatting, documentation, architecture and CI-registry
checks passed.

### Xeroc sprite shell and articulated maw

The Xeroc's true form now uses the concept's muted mauve rocky shell,
warm plate edges and claws, amber eyes and deep red fanged maw. The squat
body and existing foot motion remain; the angled opening visibly increases
in the attack rather than simply moving a fixed horizontal grin. The
cast witness fails on the original shell material and checks the signature
materials and changing maw throughout the 42 poses. The actual-board
motion witness covers idle, walk, windup, contact and recovery. Local
visual inspection compared all 42 atlas poses and seven old/new board
frames at gameplay scale; the contrast against the floor and adjacent
Delver remains readable. These checks do not impose pixel-equality on
artwork. Non-Xeroc atlas cells and equipment cutouts remain unchanged.
All 309 Sprite native tests (55 board witnesses), 72 integrations, strict
all-target Clippy, formatting, documentation, architecture and CI-registry
checks passed.

### Emu sprite head, crest and grounded gait

The Emu now shares the concept and procedural model's pale head and neck,
short copper crest, dark beak, orange plumage and slate legs. The sprite
keeps the prior compact body and actual stride and forward peck poses.
The cast witness fails on the missing crest of the earlier design and
checks the crest and pale neck through all 42 poses. The board witness
checks idle, walk and melee motion. Local visual comparison of the 42
atlas poses and seven actual board pairs confirmed clear head and leg
contrast against the floor and a recognizable peck motion without
altering the foot trajectory. Other atlas cells and gear remain intact.
These are visual review and semantic checks, not pixel-perfect gates.
All 311 Sprite native tests (56 board witnesses), 72 integrations, strict
all-target Clippy, formatting, documentation, architecture and CI-registry
checks passed.

### Troll sprite ochre skin and dark topknot

The Troll's warm ochre skin, dark brown topknot, russet nose, pale tusks
and dark leather now follow the approved creature design more closely.
The large-limbed silhouette and existing arm and foot motion are retained.
The cast witness fails on the original missing dark topknot and checks
these recognizable features and independently composed held grips
throughout all 42 poses. Local review of all atlas poses and seven actual
board pairs, including an armed strike, confirmed readable skin, tusks,
body silhouette and gear. Other atlas cells and gear sheets are unchanged;
this is a visual and semantic review rather than a pixel-perfect gate.
All 313 Sprite native tests (57 board witnesses), 72 integrations, strict
all-target Clippy, formatting, documentation, architecture and CI-registry
checks passed.

### Zombie sprite ragged earth-tone garments and olive skin

The Zombie now uses the reference's warm brown hair and ragged earth-tone
garments with olive skin, pale eyes and sage highlights instead of the
former saturated violet/teal palette. The existing hunched silhouette and
walking, reaching and attack poses are retained. The cast witness fails
on the older violet garment and checks the signature material and pale
eyes throughout the 42 poses. Actual board inspection of seven old/new
pairs and all enlarged/native atlas frames confirmed readable reach and
body contrast against the floor. These are visual and semantic checks,
not a pixel-perfect gate; all other atlas cells and gear remain intact.
All 315 Sprite native tests (58 board witnesses), 72 integrations, strict
all-target Clippy, formatting, documentation, architecture and CI-registry
checks passed.

### Black Unicorn sprite violet horn and mane

The Black Unicorn's horn now has the reference's violet body and pale
spiral bands, with lavender eyes and violet mane accents rather than
bright gold and cyan. The charcoal coat, existing gait, silhouette and
strike poses are retained; the white Unicorn and other atlas cells are
unchanged. The cast witness failed on the old gold horn and checks the
signature colors across all 42 poses. Local review of every atlas pose
and seven actual board pairs verified that the horn and legs remain
readable at gameplay scale. All 317 Sprite native tests (59 board
witnesses), 72 integrations, strict all-target Clippy, formatting,
documentation, architecture and CI-registry checks passed. This is a
semantic and visual check, not a pixel-perfect regression gate.

### Bat sprite russet fur and wing membranes

The Bat's warm russet fur, pale chest ruff, bronze wing spars and dark
maroon membranes now reflect the concept art and 3D model. Its existing
flight profile, wing beats, bite and visible eyes are retained. The cast
witness failed on the original violet body and verifies material
separation and eyes across all 42 poses. Every native/enlarged art pose
and seven actual board pairs were reviewed for contrast, readable flight
and attack motion; the other atlas cells and gear sheets remain intact.
All 319 Sprite native tests (60 board witnesses), 72 integrations, strict
all-target Clippy, formatting, documentation, architecture and CI-registry
checks passed. Visual inspection complements semantic checks without a
pixel-perfect gate.

### Kestrel sprite feather contrast

The Kestrel has a mottled cream breast and darker primary-feather accents
in keeping with its reference art and 3D model. The original russet
wings, slate crown, gold beak and existing flight and talon-strike poses
are retained. A cast witness failed on the original art and checks the
separation of cream breast, dark primaries, russet feathers and gold
beak across all 42 poses. All poses and seven actual board pairs were
reviewed at gameplay scale: wing edges, face and strike remain legible.
Non-target atlas cells and gear sheets remain unchanged. All 321 Sprite
native tests (61 board witnesses), 72 integrations, strict all-target
Clippy, formatting, documentation, architecture and CI-registry checks
passed; no pixel-perfect gate was added.

### Wraith sprite ashen face and charcoal mantle

The Wraith now has an ashen face framed by its hood, a charcoal-slate
mantle and teal sash and cuffs, closer to its concept and native 3D
appearance. Its luminous eyes, pale hands, ragged outline, glide and
reaching strike remain intact. A cast witness locates the moving eyes
and checks for a visible face below them throughout all 42 poses; it
failed on the original empty hood. Local visual review of every atlas
pose and seven actual board pairs verified that the face and teal accents
remain readable against dungeon terrain. Other atlas cells and gear are
unchanged. All 323 Sprite native tests (62 board witnesses), 72 integrations,
strict all-target Clippy, formatting, documentation, architecture and
CI-registry checks passed; no pixel-perfect gate was introduced.

### Griffin sprite cream ruff and teal flight feathers

The Griffin now has a warm cream eagle ruff and covert highlights,
contrasted teal flight feathers and a darker hooked bill closer to its
concept and native 3D appearance. Its tawny hindbody, recognizable
silhouette and existing gait and strike poses remain intact. A cast
witness failed on the older blue ruff and checks the distinct warm and
teal regions through all 42 poses. All poses and seven actual board pairs
were inspected for readability, including the face and wing during
strikes; the other atlas cells and gear sheets remain unchanged. All
325 Sprite native tests (63 board witnesses), 72 integrations, strict
all-target Clippy, formatting, documentation, architecture and CI-registry
checks passed. No pixel-perfect gate was introduced.

### Griffin casting and roar pose

The Griffin's open-handed casting strip previously reused its melee
lunge, including the raised forefeet. A distinct eight-frame roar now
keeps the drawn feet at their resting supports, raises and tilts the
head, opens the bill and fans the wing before returning to rest. The
normal client timing and effect playback remain unchanged; neither the
melee strip nor other atlas figures are modified. The support witness
failed on the old raised forefeet and checks the planted support and
head lift rather than exact pixels. A committed casting span and
reported fear ability exercise the real board presentation. Three
matched action frames were visually reviewed, with four unchanged
idle/walk controls. All 327 Sprite native tests (64 board witnesses),
72 integrations, strict all-target Clippy, formatting, documentation,
architecture and CI-registry checks passed.

### Medusa sprite olive skin and garnet regalia

The Medusa's warm olive face and skin, green serpent crown and
rose-garnet gown with gold filigree now have stronger material separation
consistent with the native 3D model and concept. The crown's recognizable
silhouette, eyes, garment motion and attack gestures remain intact. The
cast witness failed on the older uniform green/purple art and checks the
material families across all 42 poses. Seven actual board pairs, including
a committed casting span with the disclosed Confusing Gaze result, were
visually inspected alongside the full pose sheets. Other atlas targets
and gear sheets are unchanged. All 329 Sprite native tests (65 board
witnesses), 72 integrations, strict all-target Clippy, formatting,
documentation, architecture and CI-registry checks passed.

### Nymph sprite leaf crown and chestnut hair

Warm chestnut hair now frames the Nymph's face under the existing leafy
crown, better matching the native model while keeping the recognizable
green silhouette, flower and leaf outfit. The material witness failed on
the older green hair and checks hair and crown separation across all 42
poses. Seven matched actual board captures and the full native-size and
enlarged pose sheets were visually inspected against the native 3D
reference. The change preserves motion, gear and unrelated atlas entries.
All 331 Sprite native tests (66 board witnesses), 72 integrations, strict
all-target Clippy, formatting, documentation, architecture and CI-registry
checks passed.

### Flytrap sprite green lobes and crimson maw

The Flytrap now has green outer lobes, crimson inner lips and pale golden
teeth, as in the concept art and native 3D model. The existing rooted
silhouette, snap and recovery remain readable at gameplay scale. The
atlas witness first failed on the old red cap, then checks the foliage
and tooth-lined mouth across all 42 poses and stable roots during the
bite. Four actual board pairs use a planted creature rather than an
artificial walking span; all pose sheets and board captures were
visually reviewed. Other atlas entries are unchanged. All 333 Sprite
native tests (67 board witnesses), 72 integrations, strict all-target
Clippy, formatting, documentation, architecture and CI-registry checks
passed.

### Snake sprite gold-and-green bands

Warm gold bands now break up the Snake's green coils and neck, and its
throat is cream, resembling the native 3D model and concept without
altering the raised head, fangs, tongue or authored motion. The witness
failed on the previously green coils and now checks distinct band
groups, green tissue and pale throat through all 42 poses. Seven
matched board captures and the complete pose sheets were visually
reviewed. Other atlas entries, including Rattlesnake, are unchanged.
All 335 Sprite native tests (68 board witnesses), 72 integrations, strict
all-target Clippy, formatting, documentation, architecture and CI-registry
checks passed.

### Sprite planted and sliding motion support

The shared presentation model identifies planted, sliding and free
silhouettes from disclosed appearance, not gameplay anchoring. The
Sprite compositor now separates cosmetic pose displacement from actual
disclosed cell movement. Planted creatures bend and snap without sliding
or hopping their ground anchor; sliding creatures retain horizontal
anticipation and recoil without a whole-body hop. The same policy
covers actions, reactions and walking while preserving the falling cue.
The earlier directed-board regression reproduced whole-body motion
during every tested bite, cast, reach, hurt and miss for Flytrap and
Tentacle, plus reach/hurt hopping for all three serpents and walking bob
during disclosed relocation. Both new board witnesses pass, retaining
actual cell travel, pose animation, hurt flashes and miss feedback.
All 150 matched actor/action frames were inspected; 25 Human controls
and 75 unchanged frames across the other five actors remained
identical. No gameplay, protocol or save change is involved.
All 337 Sprite native tests (70 board witnesses), 72 integrations, 21
shared-model native tests and 116 shared-model integrations, strict
all-target Clippy, formatting, documentation, architecture and CI-registry
checks passed.

### Ice Monster floating crystal sprite

The Ice Monster's sprite now depicts a suspended faceted cluster, independently
articulating crystal hands and bright ice joints instead of a walking humanoid.
The first-red art witness caught the old legged silhouette; all 42 poses now
preserve the open space below the core, dark/light crystal material contrast
and a visible contact gesture. The seven matched actual board frames include
a directed Freezing Touch action. Full pose sheets and play-scale captures were
visually reviewed against the native 3D model and concept; the brighter
faceted version retained clearer motion and character than a further muted
study. All other atlas entries are unchanged. All 339 Sprite native tests
(71 board witnesses), 72 integrations, strict all-target Clippy, formatting,
documentation, architecture and CI-registry checks passed.

### Sprite crystal-cluster death

The floating Ice Monster now settles as three separate crystal masses instead
of tipping over as a single slab. The authored shard layout uses the shared
fall projection with independent destinations, retaining the source palette,
floor alignment, seeded corpse consistency and existing death/fade timing.
A first-red cast witness found a single connected settled component; the new
test requires three substantial components for both seeded and unseeded art.
The actual board death without a corpse item was reviewed at ten matched
ages: separated shards are readable through the fall and fade, and the
board returns to the identical empty floor. The full cast retains its
existing mass, source-color and floor contact checks. All 341 native tests,
72 integrations, strict all-target Clippy, formatting, documentation,
architecture and CI-registry checks passed.

### Jabberwock sprite silhouette and rake

The Jabberwock now shows the concept's long tail, swept orange horns,
green reptilian body, contrasting cream underside and pronounced
claw arms across its walk and action cycles. The earlier color witness
failed on the small underside; the final art preserves the chest,
tail and horn landmarks throughout all 42 authored poses. The actual
board stride and claw-rake captures were compared at play scale. A
slender profile study was superseded by the bulkier silhouette with
clearer rake claws. Only the Jabberwock atlas entries changed. All
343 Sprite native tests, 72 integrations, strict all-target Clippy,
formatting, documentation, architecture and CI-registry checks passed.

### Yeti exposed material and claws

The Yeti keeps its original fur silhouette and action timing, while
the exposed paws use the native model's dark slate material and
small ivory claw highlights instead of luminous turquoise. The
bright eyes remain on the face, with pale horn tips. The first-red
material witness identified the turquoise mitten appearance. The
revised test covers the material and eye/claw contrast across all
42 authored poses; seven matched actual stride and claw-strike
board frames were visually inspected against the original art.
Only the Yeti's atlas entries changed. All 345 Sprite native tests,
72 integrations, strict all-target Clippy, formatting, documentation,
architecture and CI-registry checks passed.

### Rattlesnake sprite markings

The Rattlesnake retains its original coiled silhouette, bite and
movement timing. Dark ochre dorsal marks and a pale segmented rattle
distinguish it from the ordinary Snake at gameplay scale. The first-red
art witness found only one pale rattle pixel; the revised witness
checks contrast and rattle landmarks across all 42 authored poses.
Seven matched actual board frames, including Venomous Bite, were
visually inspected. Only the Rattlesnake's atlas entries changed.
All 347 native tests, 72 integrations, strict all-target Clippy,
formatting, documentation, architecture and CI-registry checks passed.

### Phantom spectral material

The Phantom's ash-pale face, luminous cyan eyes and contrasting
violet robe with teal trim reflect the concept and native 3D model.
The first-red color witness caught the older yellow eyes and lack of
distinct robe trim. The revised witness checks the spectral highlights
across all 42 authored poses. Seven matched actual glide and strike
board frames were visually inspected. The silhouette and timing are
unchanged, and only Phantom atlas entries changed. All 349 native
tests, 72 integrations, strict all-target Clippy, formatting,
documentation, architecture and CI-registry checks passed.

### Quagga coat and moving stockings

The Quagga retains its original quadruped movement and silhouette while
replacing the mottled rump with a continuous chestnut coat, pale neck
bands and light stockings that follow the actual moving hooves. The
first-red witness caught the pale patches covering the rump; the
revised art witness checks neck contrast, rump color and stocking
landmarks across all 42 authored poses, including a lifted forefoot.
Seven matched actual trot and rearing-strike board frames were visually
inspected. Only the Quagga atlas entries changed. All 351 native tests,
72 integrations, strict all-target Clippy, formatting, documentation,
architecture and CI-registry checks passed.

### Centaur rider and coat contrast

The Centaur retains its original quadruped silhouette and movement,
with warm visible rider skin separated from the dark harness and
chestnut coat, golden hair accents and pale stockings. The first-red
art witness identified the rider blending into the coat. The revised
witness checks contrast and stocking landmarks across all 42 poses,
including a rearing frame where the eye highlight is hidden. Seven
matched actual unarmed board stride/strike captures were inspected;
the separate spear-equipped witness revealed that the existing
sprite equipment compositor omits Centaur grips, a separate
attachment-layout gap not claimed fixed by this art change.
All 353 native tests, 72 integrations, strict all-target Clippy,
formatting, documentation, architecture and CI-registry checks passed.

### Authored grip layouts independent of clothing

The Centaur art review exposed a visible equipped spear which the
Sprite compositor omitted. The old clothing-anchor classification made
the body appear unable to hold any item. An independent authored grip
layout now describes both wrist sockets in each resting, walking and
action pose. The existing reference cutouts are fitted into that layout
with palette-preserving nearest sampling. The resolved animation sheet
selects the corresponding reference pose; unsupported body layouts do
not acquire invented hands. Shields retain their own finish and own the
occupied grip. Clothing coverage is unchanged.

The first-red native and board tests reproduced the disappearing spear.
Coverage now exercises both wrists throughout the 42 poses, distinct
spear/mace/dual/shield appearances, the shield's independent livery,
mirroring and a body without supported grips. The actual wide board
review covers spear, two weapons, sword and shield, and bow across
idle, walking and strike playback (28 captures). Of the 165 matching
previous art-review captures, 162 were unchanged; only the three
previously invisible Centaur spear strike frames changed. The wider
capture avoids cropping the distant actor without changing game scale.
This does not establish clothing or weapon fitting for other body plans.

### Dragon wing and breast contrast

The adult Dragon concept's dark red wing membranes, warm wing ridges
and pale ventral plates remain distinct from the red scales in the
sprite. The first-red witness measured 91 dark membrane pixels against
46 warm highlights and no pale breast plates in the original idle art.
The 42 authored poses now preserve readable dark membrane, a warm
leading edge, and pale chest plates without changing the existing
silhouette or motion strips. Fourteen paired actual board frames
covered stride, melee and the disclosed Rogue breath-weapon action.
Visual review confirmed that the wing reads separately from the body
at play scale. All 193 other captured board controls were unchanged.
Only the Dragon atlas cells changed. All 361 native tests, 72
integrations, strict all-target Clippy and formatting passed.

### Leprechaun red hair and native outfit

The concept and native 3D outfit use swept red hair, a green coat,
violet waistcoat, dark trousers and gilt belt. The original Sprite
atlas used a tall green hat and purple trousers; the first-red witness
found no red hair above the eyes. The reviewed art restores the red
hairstyle and waistcoat while preserving the existing animated feet,
coat and visible hands. In particular, the raised hand that overlaps
the old brim remains visible in the casting frame. The native witness
checks hair and vest contrast throughout all 42 authored poses plus
the raised fingertips. Fourteen paired board captures covered walking,
the disclosed gold-filching action and casting, and were visually
inspected at play scale. All 207 earlier board controls remained
unchanged, as did all non-Leprechaun atlas cells. All 363 native tests,
72 integrations, strict all-target Clippy and formatting passed.

### Vampire native regalia and complexion

The Vampire concept and native model have an ashen complexion,
crimson waistcoat and red cape lining over dark trousers. The first-red
sprite witness found zero ash-colored face pixels and only five
crimson waistcoat pixels in the original idle pose. The revised
atlas uses the existing palette to distinguish the face, waistcoat
and lining while retaining the ivory fangs, eyes and action silhouette.
The native witness checks these landmarks across all 42 authored poses;
fourteen paired actual board captures covered walking, Drain Vitality
and casting. The locally inspected frames retain readable arms and
cape movement. All 221 prior board controls and all non-Vampire
atlas cells were unchanged. All 365 native tests, 72 integrations,
strict all-target Clippy and formatting passed.

### Orc olive complexion and brown topknot

The Orc's warm olive midtones and brown topknot match the native
storybook design and distinguish it from the greener Goblin. Its
green shadows and highlights, ivory tusks, red regalia and authored
stride remain intact. The first-red sprite witness found five brown
topknot pixels and zero olive face pixels; the revised witness checks
the three material landmarks across all 42 poses. Seven paired
actual board frames through walking and an equipped sword strike
were visually inspected. All 235 previous board controls and every
non-Orc atlas cell remained unchanged. All 367 native tests, 72
integrations, strict all-target Clippy and formatting passed.

### Authored body variants follow disclosed appearance

The female Hobgoblin's authored sprite variant carries the native
model's short side ponytail, teal neckline, warm gold earrings and
olive lower garment across the six existing pose cycles. A compact,
lazily decoded sheet supplies body art before the shared individual
appearance and equipment layers; it does not replace their ownership.
Only an explicitly disclosed matching model and appearance gender
select the variant. Absent gender, Neither, Male and other models
retain their original art. Retained corpse art uses the disclosed
corpse appearance rather than inferring sex or old equipment.

The first-red tests reproduced identical male and female art and
board frames. Native coverage checks all 42 poses, unaffected
disclosures and matching settled corpse art; the board test exercises
the actual witnessed death-to-retained-corpse transition. Fourteen
matched wide board captures cover idle, walking and equipped sword
strikes; seven male controls and 242 earlier board controls remain
unchanged. Seven actual female falling/settled frames were also
inspected locally. The face, readable hands, sword and action timing
remain intact. All 371 native tests, 72 integrations, strict all-target
Clippy and formatting passed.

### Connected Sprite pickup at the actual presentation boundary

The local headless integration witness drives a fresh, certified
two-room game (seed 42) via the same native-independent Sprite Session,
Game, shared network fold and Board painter used by the native window.
It opts into Miscellaneous pickup without taking an underfoot item,
walks away and returns, and witnesses exactly one carried item with
no residual ground item in the settled picture. The sampled presentation
sequence is idle, walk, reach, idle; all four arrival and eight reach
poses were captured and visually inspected at gameplay scale. The
stone remains on the floor until contact, then the pickup prop rises
once and disappears. The live loopback check is optional and uses
the existing integration target, not a separate binary or a
pixel-perfect fixture. It is independent of the existing synthetic
partial-stack, stale-picture and lost-sight witnesses.

### Disclosed Vampire body art and equipped grip controls

The female Vampire's alternate body sheet retains the pale face,
fangs, crimson waistcoat and dark cloak while adding the native
model's long dark locks, muted gold neckline and split skirt. The
first-red witness found no female distinction. The shared selection
and corpse witnesses now cover both authored body variants across
all 42 poses, including absent and neutral disclosures. Equipped
sword and Shortbow board witnesses exercise both sexes and both bow
facings, without changing the shared grip composition.

All 70 matched first-red board captures were compared locally: 28
female sword, bow and falling poses changed as intended, and 42
controls were unchanged. Fourteen additional female drain and cast
poses were inspected against the earlier native Vampire controls;
all 263 previous board captures remained unchanged. The actual
walking, strikes, mirrored bows, drain, casting and settled corpse
remain readable at gameplay scale. All 372 native tests, 72
integrations, strict all-target Clippy and formatting passed. These
local comparisons are review evidence, not a pixel-perfect CI gate.

### Disclosed Ghost body art in both optical presentations

The male and female Ghost and SolidGhost variants translate the
native linen, beard or long pale hair, crossed cloth and trailing
train into the existing sprite palette. Their original reaching
gesture and the drifting, dithered lower train remain legless.
The same lazy body-art selection uses only the resolved model and
explicit appearance gender. Neither, absent gender and all other
models retain their existing art; no plane rule or protocol change
is needed.

The first-red witnesses found identical disclosed bodies and
settled corpses. All 42 authored poses are covered by the shared
native body tests. The board witnesses exercise both bodies in
both optics through glide and reach, plus witnessed falling and
retained corpses. Of 119 matched first-red board captures, the
35 intended body/fall changes were reviewed at play scale and the
84 controls were unchanged. Seven additional solid ghost falling
and settled frames were reviewed; all 326 earlier board captures
were unchanged. All 373 native tests, 72 integrations, strict
all-target Clippy and formatting passed. These captures are local
review evidence, not a pixel-perfect CI gate.

### Magic Eye stalks and a readable central flash

The Magic Eye's rounded central iris remains the focal point throughout
the existing hovering and flash cues. Six curling magenta stalks and
small golden ocular tips translate the larger native model into
readable 32-pixel art, rather than trying to fit every native spine.
The first-red witness found no separate ocular tips or magenta stalks.
The revised witness covers all 42 authored poses and checks that the
central flash grows during the casting cue. The original PNG encoding,
palette and transparency are retained; only the 42 Magic Eye atlas
cells differ.

Fourteen matched local board frames covered idle, glide and melee or
casting cues. The same fourteen final wide board frames were inspected
without the creature being clipped at the edge. The central flash,
hovering clearance and action timing remain clear. All 368 previous
board controls were unchanged. The living model remains airborne; this
does not change corpse or death animation policy.

The existing body-art board witness also supports optional capture on
disclosed unlit terrain. Twenty-eight additional Ghost views (both
disclosed bodies and both optical presentations through glide and
reach) were compared to the same lit poses. The cool spectral and warm
solid art remain readable, without revealing hidden terrain or needing
a lighting rule change. All 375 native tests, 72 integrations, strict
all-target Clippy and formatting passed; these images are local visual
review, not a hosted or pixel-perfect gate.

### Bile Demon native terracotta and weighted horns

The broad Bile Demon now uses the native model's warm terracotta
skin, lighter orange belly, paired ivory horns with iron weights
and gold wrist braces. The rest and motion silhouettes stay
recognizable, and the moving hands and braces remain readable
against the belly. This is body art, not newly inferred equipment.

The first-red witness measured 36 warm body pixels and no lighter
belly, ivory horn or iron weight landmarks. All 42 revised poses
retain the shared warm body, belly, ivory, iron and gold landmarks.
Atlas encoding and all other cells are preserved. Seven matched
actual board frames covered idle, stride, strike and recovery;
all were inspected at play scale. All 410 previous board captures
remained unchanged. All 377 native tests, 72 integrations, strict
all-target Clippy and formatting passed.

### Drider warm chitin and heraldic platform

The Drider's copper face, warm hair and chitin, gold leg bands and
maroon heraldic front panel follow the shared native body design.
The panel replaces the misleading second glowing spider face;
the one humanoid face and the existing multiple leg silhouette
remain intact. The final palette lifts the visible leg bands for
readability during motion, without changing the animation timing.

The first-red witness measured no warm leg, face or heraldic
landmarks, and 26 lower false-eye pixels. The revised witness
covers all 42 poses and checks the face, chitin, heraldic panel
and gold leg highlights. Seven matched actual wide board frames
covered idle, stride, strike and recovery. A second local review
compared the initial warm palette against the brighter final leg
bands; all seven intended frames changed and remained readable.
All 417 previous board controls were unchanged. Atlas palettes,
encoding and all other cells are preserved. All 379 native tests,
72 integrations, strict all-target Clippy and formatting passed.

### Drider upper-body grip animation

Driders have two humanoid hands above their arachnid platform. Their
42 authored poses now define separate grip sockets in the same
coordinates as the hands, using the shared compact gear transform
already used for the Centaur rider. Equipment remains the disclosed
held grip, not an inferred accessory; the spider legs do not acquire
grips, and no incompatible delver clothing is added.

The first-red native and actual board witnesses lost the disclosed
spear entirely. The final witnesses exercise both articulated hands
through idle, walk, melee, bow, cast and reach; weapon swaps, dual
wield, shield priority, bow presence and mirrored motion; and the
unsupported Snake control. All 42 authored Drider and Centaur socket
pairs lie on their respective body art. The first fitting iteration
passed the behavioural tests but made arrows too small and covered
the face during raised weapon poses. Lower draw and strike sockets,
and the shared three-quarter gear scale, keep weapons recognizable
and preserve the facial expression.

Thirty-five matched local board frames covered spear, dual wield,
sword and shield, and both bow facings through idle, stride, contact
and recovery. Seven additional unarmed motion pairs were reviewed
to ensure the added arms do not replace the recognizable spider
silhouette. All 417 other scene captures were unchanged. The six
atlas files retain their existing palette, encoding and all other
cells. The local review is not a pixel-perfect gate.
All 382 native tests, 72 integrations (one optional live check
ignored), strict all-target Clippy, formatting, documentation,
architecture and CI registry checks passed.

### Split skirt relief follows the covered knee

The [actual turning mesh witness](../../crates/client-3d/src/creatures/skirt_contact_tests.rs)
samples the radial extent of rendered leg and skirt triangles after an
ordinary stop and 90-degree restart. The original Maiden result was
97 mm of excess leg depth, with or without an apron. The slit was
attenuating the entire hanging panel rather than only its free hem.
The shared relief profile now retains its full lower-panel gain through
the knee and eases to the authored hem gain along the actual knee-to-ankle
span. An independent unit test checks equality with the closed profile
through the knee, a free ankle hem and continuous release along the shin.
Closed garments retain their original gain; no new collision query,
mesh or per-outfit exception is involved.

Thirty actual cases cover all three builds of Maiden, Tavern and Juliet
with and without aprons, and Maiden's mirrored turn following a physical
strike. The original worst Maiden case fell to 24 mm plain and 26 mm
with apron; the expanded maximum was 29 mm near the upper hip, not the
knee. All 343 selected native tests passed. Local review of 196 matched
front and side frame pairs also covered Sarong, Pirate, the native female
Vampire and Sylvan Duelist in attack recovery. The knee breakthrough is
no longer visible in the matched Maiden views, and the split, layered
hems, trim and embroidery remain recognizable. The 56 closed-dress
control frames were unchanged. Scene-specific CPU drape timings varied
in both directions; no frame-rate claim is made. Some existing upper-hip
breakthrough remains in the fitted split outfits and is a separate
upper-band fitting problem.

### Upper skirt contact preserves the fitted layers

The [upper-band actual mesh witness](../../crates/client-3d/src/creatures/skirt_contact_tests.rs)
checks composed thigh and garment triangles at a turn out of a physical
attack. The first red case set measured isolated upper-hip breakthrough
in all 14 combinations of seven dress/skirt recipes with and without
an apron, with a maximum of 52.4 mm in Sylvan Duelist. The radial relief
now follows the change in the emitted thigh profile, subtracting the
neutral support rather than clamping every fabric layer to the same
surface. This preserves authored folds, layer thickness and waist
attachment. The actual posed thigh frames participate in the fit reuse
key, even when the ordinary knee-pressure landmarks are unchanged.
An independent fixture checks fresh versus paced publication, equal
translation of adjacent layers, neutral pose and release of contact.

Across 42 actual cases (three builds, seven recipes, plain and apron),
41 have no measured upper-band breakthrough and one Vampire case
has 2.13 mm; original-build coverage counts are unchanged. Local review
of 196 matched frame pairs retained garment silhouettes, split edges,
trim, lining and apron while eliminating the conspicuous isolated
upper-hip holes. This does not qualify the already-rejected Sylvan
apron waist contact, whose rejection count is unchanged.

A direct implementation added substantially more CPU work. The shared
projected profile now bounds finite cylinders using their projected axis
segment and perpendicular disk, with conservative numerical padding;
rays that might intersect still run the original exact narrow phase.
The same primitive serves the earlier forward-contact path. Exact
unculled oracles cover 395,280 varied radial rays, forward rays,
nonuniformly scaled and rotated frames, and near-tangent/cap cases.
The optimized renderer produced identical local capture fingerprints
to the directly evaluated candidate in all 196 views. In matched
scene-specific drape CPU measurements, ordinary garments add roughly
0.06–0.13 ms per rig step, and the Pirate case adds roughly 0.40 ms
relative to the previous garment fix (rather than the initial
0.99 ms); the Sylvan measurement varied in the opposite direction.
These are not frame-rate measurements.
All 348 selected native checks, strict Clippy, documentation, CI
registry and the exact renderer passed.

### Apron support includes the separate center insert

The [actual apron turn witness](../../crates/client-3d/src/creatures/apron.rs)
measures the rendered retained skirt against the apron back faces over
walking, striking and restarting travel at a right angle. All three
Sylvan Duelist builds initially rejected 18–21 contact fits and showed
213–214 mm of retained cloth breakthrough. Diagnostics separated body
and retained garment demands: no direct contact at the waist pins, but
the omitted center insert required over 216 mm of displacement below
the waist. That request propagated to a pinned node and the solver
correctly rejected it, reverting the entire apron to its baseline.

The static lower-layer sampler now visits the resolved shell **and**
independently emitted center insert through the same cloth geometry
path used by stacked skirt fitting. The caller still owns its own
projection, trim reserve and sample density. No change to runtime
contact constraints, pinned vertices, shape budget or per-frame work
is needed.

Eleven actual compositions cover all three builds of Sylvan Duelist,
Royal Princess and Royal Bride and Maiden/Pirate controls. All eleven
have zero rejected contacts and at least 4 mm clearance in the sampled
overlapping retained cloth; authored pin-local positions stay exact.
The three Sylvan overlap sample counts remain unchanged. Local review
of 196 matched front/side views and 40 additional close profile/front
views (including a retained-center mummy-wrapping composition) shows
the apron now remains visible outside the Sylvan skirt through turns.
Ordinary control silhouettes, royal trims, veil and wrapping tails
remain recognizable. The existing offset of the independently attached
apron waistband from the torso bib is still visible in profile and is
a separate attachment problem, not resolved by this support change.
Scene-specific CPU timings varied by outfit; no frame-rate improvement
is claimed.

All 349 selected native checks, strict Clippy, documentation, CI
registry and the exact renderer passed.

### Detached arm drapes resolve the seam once

The fitted sheet hangs each row from the same 17 upper-arm support
stations. The former construction repeated the same ray for all 289
vertices per sleeve. Resolve those stations and column terms once;
the fabric, double-sided winding, edge tubes and fitted cuff retain
the same authored points. This applies to the native sheer Fairy
shoulder drape and the opaque Sylvan duelist recipe without a species
or material-specific cache.

The original per-vertex query remains a test oracle: both arms, five
build scales, three arm lengths and two muscle factors give 60 grids
and 17,340 bit-exact position vectors. Isolated grid construction was
25.11 ms before and 1.54 ms after across those 60 grids. Whole-arm
construction logs varied with cloth and other geometry (including the
unchanged male Fairy control); no whole-model or frame-rate speedup
is claimed. All 84 selected native tests, strict Clippy, documentation,
registry and exact renderer passed. Visual review of 64 matched local
front/profile captures through walk and strike, including three builds
of each sleeve recipe, male Fairy and equipped robe controls, confirmed
unchanged silhouettes and trim. All matched captures were identical;
pixel equality is evidence here, not a CI requirement. The outward
rigid tail on the raised sleeve is a separate motion concern.

### Fitted embroidery skips provably empty ray samples

The shared planar support trace conservatively bounds the surface under
each small authored motif tile, then skips only ray samples proved empty.
Front and back projection retain the same scalar march, hit refinement,
fallback, coverage, surface normals and thread topology. The existing
cloak back trace uses the same primitive with its original bounds.

An exact reference oracle for nine actual fitted motifs (Sylvan leaf,
Cleric sun and Bard scroll across three builds) compared 176,800 triangle
position vectors bit for bit. Fitted embroidery construction took
538.53 ms before and 396.55 ms after in this isolated measurement.
A second oracle covered 240 front/back hit, miss and outside-tile rays,
with 7,151 reference versus 5,549 trace field evaluations, excluding
trace-bound construction. Local review of 64 matched front/profile
captures of ornate and Sylvan clothing, including a robe control, found
identical geometry and visible trim. Whole torso-part construction
varied by outfit: Sylvan builds were about 11–19% faster, while the robe
control was slower in the matched runs. No frame-rate claim is made.
All 144 selected native tests, strict Clippy, 20 documentation tests,
CI registry and exact renderer passed. The final renderer reproduced
all 64 local captures exactly; pixel equality is evidence, not a CI
requirement.

### Alternating ground-bird support survives attack recovery

The [ground-bird recovery witness](../../crates/client-3d/src/creatures/strike_entry_tests.rs)
measures actual presented ankle displacement, step impulse and support
relative to ordinary travel and stationary completion. Grounded Bird
and Emu reuse the shared alternating two-foot support handoff. The old
pose provides the actual supporting and swinging ankle; the authored
bird cadence determines swing phase. Completed stationary pecks simply
enter ordinary travel. Kicks and existing travel retain support when a
long update skips the overlap. Flying and four-foot rigs are not admitted.

At 60 Hz the largest ankle step at action expiry fell from 159 to 83 mm
for straight Emu recovery and 232 to 91 mm for a turn. The corresponding
step impulses fell from 256 to 72 mm and 298 to 64 mm. Heavy and bite
recoveries improved from 224 to 89 mm and 233 to 53 mm at expiry. A late
30 Hz heavy turn improved from 110 to 68 mm. Three independent stationary
peck starts retain their original motion across 20, 30 and 60 Hz, rather
than restarting an unnecessary recovery swing. These are normalized
rig-space measurements, not a claim of stationary feet throughout travel.

The new witness covers eight actual poses and travel sequences. All 59
matched local headless captures were inspected, with smoother ground
contact during 60 Hz overlap. The 32 Kestrel control observations have
identical composed joint transforms, and both 20 and 30 Hz late stationary
peck capture sequences preserve their original transforms. No pixel
comparison is a CI gate. Measured pose CPU per rig step was 13.1 to
12.6 microseconds at 60 Hz, 18.7 to 16.9 at 20 Hz and 31.4 to 33.6
at 30 Hz; these short renderer runs vary with load. No frame-rate
improvement is claimed.

All 484 selected related native checks passed, including the new
ground-bird witness. The established library/test Clippy command passed
with the existing type-complexity exception; unrestricted all-target
Clippy still reports three unchanged render-profile type-complexity
warnings. Documentation, CI registry and exact renderer checks passed.

### Shared Xeroc scute relief and earthy bevel

The seated-plate witness in
[beast parts](../../crates/client-3d/src/creatures/geometry/beast_parts.rs)
failed because the seated forehead scutes used flat pigment while free
overlapping scutes had a crown-to-rim finish. The common finish now
applies to both supported and overlapping geometry, with a restrained
warm rim and slightly deeper mauve crown than soft flesh. The artist's
palette is computed at mesh construction, not during animation. The
existing geometry and poses remain unchanged.

The [native Xeroc witnesses](../../crates/client-3d/src/creatures/geometry/xeroc_tests.rs)
identify physical connected scutes, rather than an exact pigment, to check
that the raised shell and seated brow rims remain supported with material
relief. The maw, teeth, nails and interrupted ambush fall still pass.
A broader set of 45 related native checks passed on the final candidate,
including the eight focused Xeroc checks and shared scute witness, and
the established library/test Clippy command passed with the existing
type-complexity exception. The renderer built successfully.

Local matched review of seven Xeroc ambush, interruption and fall poses
confirmed unchanged actor joint transforms and camera frames. The warmer
first study was too pale, so the final crown is muted instead. Seven
Aquator corrosion control frames were unchanged. All comparisons were
inspected visually, not installed as pixel-comparison CI gates. No
frame-rate improvement is claimed.

### Continuous painted cloth seams and salvaged linen

The shared pigment band now feathers both edges of a sewn panel at mesh
construction scale. The established vest facing, frayed mended linen and
pieced skirt use the same material transition instead of abrupt pigment
branches. The distinctive diagonal Zombie repair remains lighter than the
surrounding cloth, with a neutral linen tone derived from the native tunic
rather than a bright gold hem. No additional geometry or per-frame work
is required, and the original damage markings are unchanged.

The focused cloth witness first failed at a hard seam boundary. The final
candidate preserves the light patch, dark seam core and base cloth,
including the original native contrast criterion. Five focused checks
and all 31 selected related native checks passed, with the established
library/test Clippy command (existing type-complexity exception). The
exact renderer built successfully. Six matched Zombie poses show the
revised repair with identical actor and camera transforms; 28 Orc/Troll,
Vampire and Hobgoblin control frames were unchanged. Review was local
and visual, not a pixel-exact CI gate. Cold skirt construction remained
near the prior timings in this small sample; no frame-rate improvement
is claimed.

### Flytrap leaf finish on the actual trap exterior

The two lobe exteriors now share a normalized leaf-tissue finish with a
broad central rib and tapered paired veins. This changes construction-time
pigment alone: the red interior, teeth, lobe shape, root support and
articulation are unchanged. The native surface witness initially measured
negligible midvein contrast on the old upper lobe (-0.0002 relative to
the base green); both actual lobes now pass its band-to-blade check.
Eleven Flytrap and five shared beast-part native tests plus strict
baseline-equivalent Clippy passed. Fifteen matched local strike, death
and gameplay-distance captures were inspected, alongside six unchanged
Snake controls. Camera and complete presented actor transforms matched
through every pair. The visible veins add leaf character without
reducing the bite cue; the pigment requires no per-frame computation.
Cold model construction timings are noisy and do not imply an FPS win.

### Continuous articulated serpent skin

Snake and Rattlesnake use one closed, continuously weighted trunk instead
of overlapping rigid body bands. Geometry and pigment share the same
chain coordinates, and the sculpted head, jaw, fangs, tongue and rigid
rattle retain their independent motion. Local joint pick proxies retain
the shaped selection envelope without allowing broad dynamic skin
culling bounds to select empty space. The generated geometry, loaded
rig and reused stand-in tests verify connectivity, weights, remapped
joints and pick bounds. An initial moving floor witness found a 15.9 mm
penetration during death; the instantaneous rolling support envelope
now passes the live slither, bite and three death variants on both
recipes. Sixty-six actual matched local headless frames covering rest,
bite, movement, warning, rolling and settled corpses were reviewed at
profile, raised and play distances. The skin removes the visible ring
seams while retaining the pattern and normal animation. Cold model
part construction in the two matched strike samples went from 23 parts
to five for Snake and eight for Rattlesnake; elapsed totals were
39.4 to 33.7 ms and 42.6 to 40.3 ms respectively (single samples, not
a frame-rate measurement). The broad serpent, loading, picking and
all-model visibility checks passed, as did strict targeted Clippy,
documentation, architecture and CI-registry checks.
The broad native runs used the same production source before a test-only
Clippy iterator cleanup. The final strict Clippy run and the exact
production renderer passed. Two optional rebuilds of that focused
test were terminated by the local execution environment (SIGKILL),
rather than reporting a compiler diagnostic or test failure; the
earlier successful native runs remain the behavioral evidence.

### Directional body-coat locks

The shared body-coat generator now produces slimmer, longer tapered
locks with smoothly joined crest normals and continuous pigment, using
the final deformed frame. The closed undercoat and lock roots retain
volume, joint coverage and articulation. Previously none of the
38 representative torso locks met the slender-profile witness. The
revised actual lock tests cover torso and limb proportions, scaled
geometry, closed winding and outward continuous crest normals.
Yeti coverage, claws, all six body combinations, bounded mesh and
warm-cache reuse pass. Thirty-three matched local rest, walk and
heavy-strike renders were reviewed, including 12 unchanged Barbarian
fur-trim controls. The body's broad armor-like diamonds give way to
directional fur without adding triangles. Single sampled cold model
construction totals were 43.0 to 42.4 ms and 46.2 to 39.8 ms;
unique finished vertices fell from 30,575 to 24,254 and 31,482 to
24,835 respectively, with identical emitted triangle counts. These
are model-construction observations, not frame-rate measurements.
The nine fur-part, five Yeti, 16 broader fur and three fringe checks
passed, with strict targeted Clippy, documentation, architecture
and CI-registry checks.

### Jabberwock frill attachment

The Jabberwock's lateral shoulder frills and head crest now seat
against their own anatomical support, rather than nominal attachment
positions. The shared surface attachment query preserves the isolated
dorsal support and the head uses the existing sculpt support helper.
The first-red witness measured buried shoulder frills and floating
head roots; the revised witness checks actual mesh contact and visible
exposure. The isolated torso-support, broader limb-part and Jabberwock
tests and strict client Clippy passed. Forty-two matched local renders
across rest, walking, rake and recovery from multiple angles were
visually inspected: the shoulder fringe is visible and the facial
frill stays connected, with unchanged action, joint and actor
transforms. This is a construction-time correction, not an added
per-frame operation.

### Equine eye presentation

The horse, Quagga and unicorns use a shared equine eye profile with a
broader, flatter globe and horizontal painted pupil. The emissive
unicorn variant retains its separate luminous iris. The first-red
finished-mesh witness identified a vertically elongated horse pupil
(14.6 mm wide by 21.1 mm high); the new profile checks the pupil in its
actual tangent frame. All 15 related equine tests, both default
animal-eye tests and strict client Clippy passed. Eighteen matched
local rest and walk renders across the four equine models were
visually inspected: the painted eyes read as less protruding, and
the luminous eye remains visible. The ordinary eye profile and
geometry topology are retained for other animals.

### Equine closed-mouth crease

The equine head sculpt now owns a bounded lip-crease pigment field
from the corner of the mouth to the rounded muzzle. This gives the
Horse, Quagga and unicorns a readable mouth without adding geometry
or per-frame work. The first-red actual Horse mesh witness found
zero dark crease vertices on either side. The positive witness now
checks both sides and uses the same seated nostril evidence to
distinguish the existing cavity from stray mouth pigment. The
16 equine tests, three muzzle-part tests and strict client Clippy
passed. Eighteen matched local renders preserve all actor and joint
transforms; the mouth reads naturally in close views and the existing
silhouette remains at play scale. The final shared-head refactor
produced identical captures to the visually inspected candidate.

### Quagga coat continuity at articulated joints

The Quagga's neck root and rear head sample their parent's coat in the
same authored rest coordinate frame, easing into the rising neck and
forward face band recipes. The first-red overlap witness measured
pigment discontinuities of 0.962 and 0.973; all four bilateral pattern
choices now match across the tested root and rear-head overlaps.
Quagga neck and head cache keys include the baked pattern and coat
inputs; the warm-cache witness checks both correct reuse and exact
fresh geometry for different pattern and shade choices. Ordinary
equines retain their existing coat recipe and pose-independent cache.

Both coat tests, 16 equine tests and strict client Clippy passed.
Thirty-six matched local captures at rest and in stride, including
all four Quagga patterns and ordinary/unicorn control models, were
reviewed. The cheek bands follow the neck more naturally instead of
ending abruptly at the head joint, while the chestnut rear coat,
ventral markings, muzzle and eye remain recognizable. Eight control
views without visible Quagga were identical; the four other
horse/unicorn side views changed only in the background Quagga.
Actor and joint transforms remain unchanged. All additional pigment
sampling occurs during model construction, never animation playback.

### Prepared linear chest side scales

The two linear radius scales of each resolved chest are invariant
for that body. Resolve the volume cube roots once instead of
recomputing them on each coverage, fitting or pigment query. The
same formula and arithmetic order preserve the resolved centers,
radii and requested growth without adding per-frame work.

A direct oracle compared 7,200 queries across five models, three
builds, three side-volume choices, eight forms, five side factors
and four growth values; all were exactly equal to the previous
formula. Six focused and 98 related native tests passed, as did
strict client Clippy and the native renderer build. The optional
interleaved 500,000-query profile measured median 7.029 ms before
and 2.981 ms after (about 58% less time in that isolated query).
Three alternating cold-build samples of eight native dungeon
models showed a mixed result: median summed construction time
2,208 to 2,172 ms, with DarkAngel and DarkElf torso medians about
5–7% lower, Drider about 4% higher and substantial run-to-run
variation. This supports the inexpensive invariant query, not a
claim of a significant total construction or frame-rate gain.
Eight matched native survey images were visually inspected and
three matched profiling images were also unchanged. The earlier
visual geometry is preserved exactly; there is no pixel-perfect
CI gate.

### Consistent articulated carved-stone finish

Guardian and Magic Colossus share parts of the block-built biped
recipe, but their surface treatments communicate different histories.
The Guardian retains weathering, moss and its teal rune. The Colossus
uses the already-authored carved sandstone finish, retaining its
layered shoulders and violet keystone. Centralizing selection of the
stone finish at the resolved limb recipe keeps the arms, forearms,
digits, ankle/foot and toes consistent with the carved mantle and
girdle. This is a construction-time material choice, not a per-frame
animation rule, and does not change gameplay or disclosure.

The initial actual-mesh witness used the same sandstone pigment for
both species and all three body builds. Each Colossus arm contained
160 green vertices out of 4,011, and each foot contained 286 out of
1,329. The weathered Guardian stayed a positive control. All 21
related baseline controls passed. A local native renderer captured
15 views per model spanning rest, stride, strike, recovery, dramatic
fall and settled corpse. The baseline Colossus showed green moss at
the feet and fingers while its other slabs appeared carved.

The revised witness covers the hips as well as both articulated arm
and foot chains. All three builds passed with no unintended green
Colossus vertices. A separate narrow-slab comparison exercised 30
size/key combinations and confirmed identical support triangles.
All 23 focused tests passed, followed by 959 related native tests
(12 intentionally ignored). The exact renderer captured the same
15 views per model. In the revised Colossus, the sandstone feet and
fingers now match the carved torso and armor, including at strike
contact and on the floor after death. All 15 Guardian control views
were unchanged. Both models retain exactly the same recorded actor,
joint and held-object transforms throughout the matched captures.
These local comparisons are review evidence, not a pixel-perfect
CI gate.

### Magic Colossus carved sandstone and violet keystone

The Magic Colossus's low central cap and layered shoulders, warm
sandstone blocks and violet chest crystal follow its native 3D model.
The keystone is the only face; the old blue metal helmet, horns and
teal core are replaced. The moving torso, fist and foot silhouettes
still use their authored idle and action timing. Four restrained
sandstone shades extend the shared indexed palette; all old palette
entries, transparency, and cells outside the 42 Colossus poses are
unchanged.

The first-red landmark witness measured no sandstone, violet core or
low cap pigments, and 28 old teal pixels. The revised witness covers
all 42 authored poses. Seven matched actual wide board frames covered
idle, stride, strike and recovery. A local review kept the broad
stepped shoulders, distinct moving fists and readable violet keystone
even during contact. The remaining 459 scene captures from the same
recovered baseline were unchanged. The all-creature fall contract
continues to require original colors, nonempty silhouettes and the
settled floor anchor. Local scene comparisons are review evidence,
not pixel-perfect CI gates.

All 384 native tests passed. The cold machine restart necessitated
rebuilding the locked native dependencies; the focused test profile
used an unoptimized server, not a server performance measurement.
All 72 integrations passed (one optional live check ignored), as did
strict all-target Clippy, formatting, documentation, architecture,
the CI contract registry and CI usage review.

### Native-inspired Tentacle, Guardian and Salamander sprite surfaces

The Tentacle retains its articulated stalk, fixed support and
readable reach, with green chitin, pale segmented underside and a
golden hook. The Guardian uses weathered sandstone, moss and a teal
chest rune instead of blue metal; its coloring and central rune
distinguish it from the clean carved Magic Colossus. The Salamander
retains its original motion, bright eyes, tail and readable limbs
with copper scales and a tan throat rather than the old fiery
palette. All other atlas cells and palette entries are preserved.

Three first-red landmark witnesses failed on the original art.
The shared witness covers all 42 authored poses per model. Actual
board comparisons covered 18 matched idle, stride and strike frames
and 25 rooted Tentacle bite, cast, reach, hurt and miss frames. The
revised artwork remains readable at play scale, including underneath
hit flashes and spell cues. All 466 unrelated concept frames and
125 unrelated rooted/sliding frames were unchanged. These local
comparisons are inspection evidence, not a pixel-perfect CI gate.

All 388 native tests and 72 integrations (one optional live check
ignored), strict all-target Clippy, formatting, documentation,
architecture, CI contract registry and usage review passed.

### Native-inspired Hellhound, Beetle and Spider sprite surfaces

The Hellhound keeps its ember cues and articulated gait, with a warm
russet coat and discernible overlapping canine heads. The Beetle
has a bronze shell, segmented highlights and dark legs; the Spider
has red chitin, warm ocular highlights and muted violet outer legs.
The silhouettes and motion remain distinct at normal play scale.
Only the 42 authored poses per model change; all other atlas cells
and existing palette entries are preserved.

All three landmark witnesses failed on the original art and passed
on the revised art. Matched native board review covered 21 wide
frames and 48 small frames at 48 and 64 pixels, in both disclosed
lit and unlit tiles. Twelve actual fall samples retain clear
silhouettes and settled support. The other 484 wide frames, 32
small frames and 150 rooted/sliding frames were unchanged. The
fall contract and retained corpse handoff remain independent of
the art. Local comparisons are inspection evidence, not a
pixel-perfect CI gate.

All 393 native tests and 72 integrations (one optional live check
ignored) passed, together with strict all-target Clippy.

### Native-inspired shared Imp sprite

Both the generic devil and the explicit Imp resolve to the same
body art. Native 3D reference review informed the warm terracotta
and small warm facial highlights; the sprite keeps its stylized
silhouette, expression and existing motion. A miner-apron and
harness study was readable, but the shared body treatment was
equally readable without permanently baking particular outfit
pieces into both identities. No held tools or backpack are added.

The palette witness failed on the original (seven warm pixels)
and passed in all 42 authored poses. Matched board review covered
16 actual lit/unlit frames at 48 and 64 pixels for each of the two
studies. Seven additional wide stride and strike frames and four
32-pixel fall samples confirmed the selected body remains readable.
The shared settled-corpse identity test covers the Imp, also.
All 505 earlier wide frames, 80 earlier small frames, 12 earlier
fall samples and 150 rooted/sliding frames were unchanged. Local
art review is not a pixel-perfect CI gate.

All 394 native tests and 72 integrations (one optional live check
ignored), strict all-target Clippy, formatting, documentation,
architecture, CI contract registry and usage review passed.

### Native-inspired Dark Angel body art

The neutral body, disclosed male body and disclosed female body
share the animated wing and lower-body silhouette. The plum and
wine-red feather treatment, copper diadem, lavender skin and red
waist panel echo the native 3D regalia. A harness and a dark
cuirass with distinct hair framing differentiate the disclosed
forms. Unknown and Neither remain the neutral appearance. Held
swords and bows retain their previously authored grip paths.

First-red witnesses covered the missing wine-red wing pigment,
the missing disclosed body distinction, and the retained corpse
handoff. The initial revision left one composed pose with only
10 differing pixels between the two disclosed forms; refining
the female face and hair framing satisfied the original 12-pixel
witness without changing the equipment path. Actual local review
covered 42 matched wide stride and armed strike frames, seven
lit retained-corpse frames including the settled item, and 48
small lit/unlit frames of the three body forms. All 512 unrelated
wide, 96 small, 16 fall and 150 rooted/sliding captures were
unchanged. These are local art comparisons, not pixel-perfect CI
gates.

All 397 native tests and 72 integrations (one optional live check
ignored), strict all-target Clippy and scoped formatting passed.

### Native-inspired Fairy body art

The Fairy keeps the original bright, expressive flutter and
sparkles. Sparse pale gold veins follow the teal wing silhouette
in each authored pose, recalling the native model's gossamer
wings. The disclosed male leaf tunic and dark leggings/boots
and disclosed female auburn hair and leaf attire distinguish the
body forms without changing grips, inventing equipment, or
assigning a gender to an unknown or Neither appearance.

The original had no peripheral gold wing vein pixels, no distinct
disclosed male body, and identical male/female retained corpse
boards. All three witnesses passed after the art update. The
shared variant tests cover all 42 poses and exact settled corpse
identity. Actual local review covered 42 matched flight, melee
and casting frames, seven lit retained-corpse frames, plus 48
small lit/unlit frames of the three forms. All 561 prior wide,
144 small, 16 fall and 150 rooted/sliding control captures were
unchanged. The artwork remains readable through flight and
casting effects; local visual inspection is not a pixel-perfect
CI gate.

All 400 native tests and 72 integrations (one optional live check
ignored), strict all-target Clippy and scoped formatting passed.

### Native-inspired Horned Reaper body art

Pale ivory horns, gold-edged bronze shoulder trim, a violet jewel
and red waist panel bring the Horned Reaper closer to its native
model while retaining the original cool armor shadows and authored
silhouette. The disclosed male harness and female burgundy hair
and bodice are distinct without changing the equipment grip path;
unknown and Neither use neutral art.

First-red witnesses identified absent pale horns, a missing male
variant, and identical disclosed retained corpses. All 42 authored
poses and the retained corpse identity now pass. Local visual review
covered 42 matched wide sword/bow movement and strike frames, seven
retained fall/corpse frames and 48 small lit/unlit views of all three
forms. All 610 unrelated wide, 192 small, 16 prior fall and 150
rooted/sliding controls remained unchanged. The new trim remains
readable at gameplay scale and the moving weapon silhouette is
preserved; the appearance review is not a pixel-perfect CI gate.

All 403 native tests and 72 integrations (one optional live check
ignored), strict all-target Clippy and scoped formatting passed.

### Native-inspired Goblin ragged cloth

The Goblin's bright green skin, pointed ears and compact expressive
silhouette stay intact. Warm leather and a terracotta ragged panel
follow the existing moving belt rather than adding a separate item or
permanent hat. The brown wraps leave the green foot tips readable.

The first-red witness found only one warm pixel below the moving belt
in the old composed art; all 42 authored poses now satisfy the same
three-pixel minimum. Local visual review compared seven wide motion
frames and 16 small lit/unlit views with the baseline. All 659 prior
wide, 240 small, 16 fall and 150 rooted/sliding control frames were
unchanged. The warm lower-cloth contrast remains visible during
movement and strike recovery; these are local art checks, not a
pixel-perfect CI gate.

All 404 native tests and 72 integrations (one optional live check
ignored), strict all-target Clippy and scoped formatting passed.

### Native-inspired Giant body art

Cream pelt fringes, copper hair and a russet apron translate the
native Giant's warm leather outfit into readable 32-pixel poses.
Disclosed male and female art preserve the large silhouette while
distinguishing beard, hair, jewelry and the dark bodice; unknown and
Neither keep neutral art. Equipment stays independently composed.

First-red witnesses found only two cream fringe pixels, no distinct
male art and identical disclosed retained corpse appearances. All
42 authored poses, both armed/unarmed variant paths and the retained
corpse identity checks now pass. Local review compared 42 wide
sword/bow movement and attack frames, seven retained fall/corpse
frames and 48 smaller lit/unlit boards. The 666 prior wide, 256 small,
16 fall and 150 rooted/sliding captures remained unchanged. Visual
inspection preserves the native motion and does not impose a
pixel-perfect CI gate.

All 407 native tests and 72 integrations (one optional live check
ignored), strict all-target Clippy and scoped formatting passed.

### Native-inspired Dark Elf body art

Olive fabric, copper-brown leather and ash-lavender complexion
bring the original violet Dark Elf sprite closer to the native
model. The pointed ears, expressive eyes and dark cloak silhouette
remain distinct. Disclosed body art adapts the male's pale hair and
female's violet hair and dark, gold-trimmed bodice; unknown and
Neither keep neutral art. Held equipment remains independent.

First-red witnesses found no olive cloth, identical male and neutral
art, and indistinguishable disclosed retained corpses. All 42 authored
poses, both armed/unarmed paths and retained corpse identity now pass.
Local review compared 42 matched wide sword/bow stride and strike
frames, seven retained fall/corpse frames, and 48 smaller lit/unlit
boards. All 715 previously reviewed wide, 304 small, 16 fall and 150
rooted/sliding controls were unchanged. Local visual review is not a
pixel-perfect CI gate.

All 410 native tests and 72 integrations (one optional live check
ignored), strict all-target Clippy and scoped formatting passed.

### Native-inspired Skeleton bone art

The native 3D skull and bones are warm ivory with deep recessed
orbits. The Sprite art now uses a warm bone ramp and subdued dark
eye sockets instead of icy blue bones and a bright red eye glow.
The original rib openings, silhouettes, and authored motion remain
intact; wielded gear is still composited independently.

The palette witness failed against the original atlas (zero warm
bone pixels) and now covers all 42 authored poses. Actual local
gameplay review compared 14 sword/bow stride and attack frames
and 16 smaller lit/unlit board frames. All 764 earlier wide, 352
small, 16 fall, and 150 rooted/sliding controls remained unchanged.
These captures are visual review, not a pixel-perfect CI gate.

All 412 native tests and 72 integrations (one optional live check
ignored), strict all-target Clippy and scoped formatting passed.

### Native-inspired Firefly and Fly sprite surfaces

The native Firefly's amber wings, dark wine chitin and small red
eyes distinguish its luminous abdomen from a generic winged lantern.
The Fly retains its paired red eyes and gains pale golden wing
membranes over blue-teal chitin. The two authored wing motions and
original silhouettes remain independently readable.

The original atlas failed the respective warm-wing and pale-wing
landmark witnesses; the revised art preserves those landmarks
across all 42 poses for each insect. Actual local review covered
14 airborne stride/strike frames, 32 fall and corpse-handoff
frames, and 32 smaller lit/unlit board frames. The departed
insect settles before fading when no corpse is disclosed, while
a retained item supplies its same seeded settled body. All 778
prior wide, 368 small, 16 fall and 150 rooted/sliding captures
remain unchanged. These visuals are local review, not a new CI gate.

The resting RGBA atlas also has an explicit clear-pixel contract:
zero RGB, which the runtime reserves for clear pixels, must carry
zero alpha. This caught an intermediate encoder that produced
opaque black background pixels despite identical decoded board
art. Correcting alpha preserves every RGB sample and all unrelated
atlas pixels.

### Disclosed held wand and staff materials

The held Sprite cutout previously received only the optional livery,
losing the actual disclosed wand metal or staff wood. The shared grip
composition now retains the entire surface descriptor. It derives
bounded, cached material shade ramps through the existing floor and
inventory icon resolver, reuses the authored animated cutout, and
leaves the grip and remaining finish details intact. Invalid and
mismatched appearances retain the neutral cutout.

The first-red witness reproduced identical bronze and silver wands
in the Human's main hand. Focused checks cover both grips, ordinary,
mounted, and arachnid-upper layouts, resting, stride and casting
poses, finish details, and all fourteen materials in each family.
The atlas contract verifies every corresponding painted shade slot
against the actual finished icon. Local board images show the warm
bronze and pale silver, pale birch and red-brown mahogany in the same
seven held poses without changing the silhouettes or casting cues.

Local review also compared 64 smaller lit/unlit board frames; all
824 earlier wide, 400 small, 16 fall and 150 rooted/sliding captures
were unchanged. All 421 native tests, 72 integrations (one optional
live check ignored), strict all-target Clippy and scoped formatting
passed. These local images are not a pixel-perfect CI gate.

### Native-inspired Dragon Whelp horns and scale colors

The Whelp's existing animated head, wing, leg and tail silhouette
now carries the native copper-orange scales and paired tapered ivory
horns, rather than duplicating the mature Dragon's dark red body
palette. The original eye, mouth and underside remain readable.

The first-red palette witness found zero ivory horn pixels in the
original head. The revised art is checked across all 42 authored
poses, with actual stride, bite, breath and smaller lit/unlit board
fixtures. Only the Whelp's atlas cells are edited; its parent
Dragon and other creature art are unchanged.

Local review compared fourteen stride/bite/breath frames and sixteen
smaller lit/unlit frames. All 852 earlier wide, 464 small, 16 fall and
150 rooted/sliding controls were unchanged. All 423 native tests,
72 integrations (one optional live check ignored), strict all-target
Clippy and scoped formatting passed. The images are local visual
review, not a pixel-perfect CI gate.

### Native-inspired disclosed Orc and Troll body forms

The original neutral sprites remain available when body appearance
is unknown or explicitly Neither. Disclosed male and female Orc
art retains the olive complexion, tusks, red waist panel and
expressive face, with native scarf, hairstyle and tunic differences.
The Troll uses an ochre-gold skin palette, ragged olive clothing and
distinctive native leather harness details for its disclosed forms.

Both use the existing compact body-variant atlas and the same
independent held equipment/animation layers. The first-red tests
found identical disclosed Orc and Troll living and retained corpse
presentations. The revised body art is checked across all authored
poses, armed and unarmed, and matching disclosed corpse identity.
The shared board fixture exercises stride, sword/bow actions,
retained fall and smaller lit/unlit views without interpreting an
undisclosed form as either body.

Local review compared 84 armed stride/strike frames, fourteen retained
fall frames and 96 smaller lit/unlit views. Neutral controls and all
866 prior wide, 480 small, 16 fall and 150 rooted/sliding controls
remained unchanged. All 427 native tests, 72 integrations (one
optional live check ignored), strict all-target Clippy and scoped
formatting passed. Local visual review remains separate from CI.

### Motion-anchored headwear and native head replacement

The Sprite compositor distinguishes an equipped head slot from a
decorative native cap or helm. Sentinel livery variants share an
authored underlying head layer, and the Scout has its own compatible
underlying head. These sparse per-pose layers remove the replaced
decorations while preserving the face, limbs and wardrobe colors.
Unknown and unequipped presentations retain their original art.
The iron skullcap and visored helmet now have distinct directional
silhouettes drawn with the existing authored equipment motion anchor;
the other styles keep their generic cutouts.

First-red tests found identical skullcap and visor art and surviving
decorative crest pixels on an equipped Sentinel. Focused coverage
checks the distinct forms, all directional motion anchors (including
mirrors and aimed bow motion), replacement of native head layers,
and actual controlled-character stride. Local review inspected 84
NPC board frames across three Sentinel liveries and Scout, and 30
controlled-character frames across five directions. The previous 964
wide, 576 small, 16 fall and 150 rooted/sliding captures were unchanged.
All 432 native tests, 72 integrations (one optional live check
ignored), strict all-target Clippy and scoped formatting passed.
Captures are local visual review, not a pixel-perfect CI gate.

### Equipped torso ownership replaces the native uniform breastplate

The three Sentinel designs shared a decorative breastplate and
shoulders that remained visible around an equipped shirt. A native
uniform now supplies one authored underlying cloth torso, selected
only when an actual shirt or armor is disclosed. The separate
native head layer remains when no real head slot replaces it;
the trousers, footwear, head materials, and real shirt fabric
keep independent color ownership. A real worn armor still takes
precedence over the shirt. The original unequipped uniform, other
body eligibility, and held equipment remain intact.

Both first-red witnesses failed: decorative steel still occupied
the shirt shoulders, and its own finish never reached the sleeves.
The revised tests check the actual shoulder artwork, real armor
priority, original crest colors, independent shirt dye and native
head/boot controls, and motion through equipped silhouettes.
The shared sparse slot patch decoder uses the same authored pose
clock as the body and headwear atlas; there is no runtime pixel
region guess or model-specific collision workaround.

Local review inspected 168 actual board captures across the three
Sentinel variants with an explicit Royal livery, four wardrobe
combinations and melee/casting. Another 48 smaller lit/unlit
captures show the distinct native crests with a separately
finished green shirt, at both gameplay sizes. The previous 1,078
wide, 576 small, 16 fall and 150 rooted/sliding captures were
unchanged. All 436 native tests, 72 integrations (one optional
live check ignored), and strict all-target Clippy passed. Local
captures support visual review, not a pixel-perfect CI gate.

### Authored hat silhouette and native head fit

The Fedora previously used the generic leather hat cutout. Its
distinct pinched crown, dark band, and swept brim now share the
actual hat motion anchor in five directions, independently of the
helmet anchor. A disclosed narrow hat may replace the Delver's
ornamental hood with an authored underlying head. The two legacy
idle cells are independent of the 210 directional poses; no native
head layer changes when the authored form is unavailable or the
headwear is removed. The high-crown native head profile gives the
Dark Elf a slightly higher, rearward seat while retaining lateral
ears and the whole brim at the tile edge. The same layer and fit
selection is independent of gear eligibility and held props.

The first-red witness showed the Fedora still had the generic hat
shape. The replacement tests exercise all authored motion anchors,
the high crown with no lost pixels, and the separate legacy idle
cells. Sparse slot patches use a 16-bit tile pixel index and an
exact-length boxed slice per decoded frame. Their entries are
bounded, ordered, and unique; the index is sufficient for a
32-by-32 tile. This reduces cached entry storage on a 64-bit host,
not a claim about rendering throughput.

Local review inspected 36 actual small Delver views through idle,
stride, mirrored reach, contact, recovery, and headwear removal,
and 112 actual native actor board captures across ordinary hat and
Fedora, including the three disclosed/neutral Dark Elf bodies.
The previous 1,246 wide, 660 small, 16 fall, and 150 rooted/sliding
captures were unchanged by the final shared fit refinement.
All 441 native tests passed.
All 72 integration checks (one optional live check ignored),
strict all-target Clippy, and the documentation and architecture
checks passed. These matched captures are local visual witnesses,
not a pixel-perfect CI gate.

### Conical hat silhouette, hidden crown and finish ownership

The conical hat had the generic leather hat silhouette. A separate
blue cloth form uses the existing authored motion anchor and a
gold trim band. The narrow cone must not reveal a second flattened
native crown around its sides: its form retains the source hat
slot's cover above the new fitted brim, using the actual
motion cutout rather than matching skin/hair colors. The Delver's
independent hood underlay still follows the actual directional
body; the high-crown profile retains the Dark Elf's lateral
ears. On removing the worn head slot, the original body returns.

The conical form's blue fabric and gold trim are independent
primary and trim channels. Both are evaluated from the original
source pixel once, so a primary dye equal to an original trim
color cannot be recolored by a later pass. The existing Fedora,
helm and generic fallback material paths are unchanged.

The first-red witness failed when the conical form fell back to
the generic hat. Structural tests exercise the authored anchors,
coverage bounded by the actual original cutout above the brim,
and independent finish colors. The native actor and Delver board
review share the existing hat-motion fixtures. Local inspection
covers 112 actual native-actor views (eight body/appearance
variants, default and Crimson finish) and 54 small Delver views
across six directions, stride, floor pickup, reach/contact and
headwear removal. Prior 1,358 wide, 660 small, 16 fall and 150
rooted/sliding captures were unchanged, and all new captures
matched the final full native run. All 445 native tests passed.
All 72 integration checks (one optional live check ignored),
strict all-target Clippy, and documentation, architecture and
CI contract checks passed. These captures are local witnesses,
not a pixel-perfect CI gate.

### Authored Fedora fabric and band finish

The 3D Fedora uses independent primary fabric and secondary band
colors, while the Sprite Fedora initially used the generic
leather paint. Its authored band now has a distinct source ramp
without changing the silhouette or animation anchors. A shared
fabric finish descriptor selects the primary ramp, accent ramp,
and accent channel. The Fedora uses secondary; the conical hat
uses trim. Both channels map the original pixel once, even if a
target dye equals the other source ramp. Generic fallback and
ordinary helmets keep their prior paint.

The first-red tests showed primary and secondary were ignored
and leather affected the Fedora. The final witness checks each
source pixel's channel, the neutral and leather-only controls,
and the crossed source-color alias. Local review examined 168
native-actor board views (neutral, Crimson and Royal; eight
body/appearance variants) and 36 small Delver frames. Only 56
prior wide and 16 prior small views with actual worn Fedora
art changed (the intended band); other 1,414 wide, 698 small,
16 fall and 150 rooted/sliding views were unchanged. All newly
captured candidate frames matched the final full native run.
All 447 native tests passed.
All 72 integrations passed (one optional ignored), as did strict
all-target Clippy, documentation, architecture, CI registry and
usage checks. The visual comparisons are local review evidence,
not a new pixel-perfect CI gate.

### Authored dented-pot headwear

The generic helmet silhouette did not distinguish the native
dented pot. Its Sprite form now has a shallow rounded iron
crown, visible rim, small handles and a dent/tarnish detail.
The existing direction/motion helmet anchors, covered-crown
mask and Delver underlay fit it without obscuring the face,
ears or scarf. The material descriptor now maps each of two
authored source ramps to a selected finish channel exactly
once: the pot uses metal and leather, the Fedora uses
primary and secondary, and the conical hat uses primary and
trim. Ordinary equipment retains its prior fallback.

The first-red test failed on the absent form. The final tests
check all authored motion anchors, the independent form, material
color assignment (including an input that aliases another
source ramp), crown ownership, and the Delver head underlay.
Local visual review compared 168 actual native actor pairs
(eight body/appearance variants, three finishes, seven poses)
and 54 Delver board pairs (six directions, walk, reach, pickup,
and removal) against the ordinary helmet. All 1,582 previous
wide, 714 small, 16 fall and 150 rooted/sliding captures
remained identical; all 222 initial candidate captures also
matched the final full native run. The comparisons are local
inspection evidence rather than pixel-perfect CI requirements.
All 450 native tests passed.
All 72 integrations passed (one optional ignored). Strict
all-target Clippy, documentation, architecture, CI registry
and usage passed.

### Authored hard-hat headwear

The native hard hat's iron dome, annular brim, central ridge,
brass fittings and front lamp now have an independent Sprite
form in five authored directions. The fitted helmet anchors,
covered crown and existing Delver underlay keep the face, ears
and scarf visible. Metal and trim use their declared finish
channels; the lamp's warm lens is not recolored by either.
The rear art keeps the ridge but does not show the front lamp.

A first-red test witnessed the missing form. The final checks
cover every motion anchor and native, high-crown and Delver
head bases, directional lamp visibility, and exact single-pass
material assignment. Local visual review compared 168 matched
native actor views (eight apparent bodies, three finishes,
seven poses) and 54 matched small Delver views through
directional walking, reaching, pickup and removal. All previous
1,918 wide, 822 small, 16 fall and 150 rooted/sliding captures
remained identical (54 renamed ordinary helmet controls now
use the still-generic CrestedHelmet). All 222 focused candidate
captures match the final full native run. These are local
inspection evidence, not an image equality CI gate.
All 453 native tests passed.
All 72 integration tests passed (one optional ignored), as
did strict all-target Clippy, documentation, architecture,
CI registry and usage checks.

### Shared Sprite material channel ownership

Ordinary equipment and native uniform paint previously classified
already recolored pixels again in subsequent material passes.
A custom primary equal to an original steel ink could therefore
be repainted as bronze. The same problem affected trim/leather
and replacement-shirt sleeves. A shared single traversal now
classifies each original nontransparent pixel once against the
declared active channels, preserving historical first-enabled
precedence where legacy indexed palettes share an ink. Authored
headwear, ordinary gear, uniform cloth and its independent
replacement torso use that path; the separately applied shield
emblem and held focus material remain independent.

First-red tests on actual ordinary equipment and native uniform
body art reproduced the crossed-color error. Final tests cover
five representative gear forms in all five views, native and
replacement-shirt material ownership, and all ten built-in
presets across 24 gear forms and five views (1,200 comparisons
against the previous sequential paint). Local actual board
inspection covered 21 custom finish views through idle, travel
and armed motion. An isolated optimized paint-loop comparison
using 240 actual gear cutouts, ten standard finishes and five
alternating passes of 50 repeats preserved every output and
checksum. Median time was 1.167 s previously and 0.198 s for the
new copied-tile paint/checksum workload (about 83% less); this is
not a whole-client FPS measurement.

All prior 2,086 wide, 876 small, 16 fall and 150 rooted/sliding
board captures stayed identical; the 21 focused crossed-material
views match the final full native run. All 457 native tests and
72 integration tests passed (one optional ignored), with strict
all-target Clippy, documentation, architecture, CI registry and
usage checks.

### Authored etched helmet

The native patinated green helmet and brass ornament now have
one independent Sprite form in each of the five authored views.
The helmet follows the existing full-cover headwear seat, with
disjoint metal and ornament ramps and the shared single-pass
material finish. It retains the original face opening and cheek
coverage rather than merely changing the generic gold stripe.

A first-red test reproduced the missing form and now verifies its
material ownership on every motion anchor, including crossed
custom tint inputs and the native, high-crown and Delver heads.
Local review compared 168 matched native body/finish/pose frames
and 54 small Delver board frames through travel, reaching,
pickup and removal. All prior 2,107 wide, 876 small, 16 fall and
150 rooted/sliding board captures remained identical; the 222
focused renders match the full native run. These comparisons
are local review evidence, not an image equality CI gate.
All 460 native and 72 integration tests passed (one optional
ignored), plus strict all-target Clippy, documentation,
architecture, CI registry and usage checks.

### Authored crested helmet and declared finish channels

The crested helmet now keeps its narrow directional brush above
the iron shell, with independent brush, metal and trim ramps.
Headwear forms declare the channels they actually use and
resolve them into the existing allocation-free single-pass
paint. Forms with two channels retain their output; the third
channel permits the native brush color without recoloring the
shell or ornaments.

The first candidate reproduced a real one-pixel upward anchor
overflow in the second idle pose and selected walk, bow and
spell frames. The final authored fringe fits the existing
headwear seat rather than moving the helmet, and the regression
verifies it on all motion anchors with crossed custom finishes
and the native, high-crown and Delver heads. Reviewed 168
matched native actor/finish/pose views and 54 small Delver
frames through travel, reach, pickup and removal. All previous
2,275 wide, 930 small, 16 fall and 150 rooted/sliding views stay
identical (54 generic helmet control filenames now identify
the still-generic PlumedHelmet). All 222 focused frames match
the full native run; local visual review is not a CI pixel gate.
All 463 native and 72 integration tests passed (one optional
ignored), plus strict all-target Clippy, documentation,
architecture, CI registry and usage checks.

### Authored plumed helmet and explicit generic control

The plumed helmet uses broad directional feather art, with the
red upper plume, cream coverts, iron shell and trim assigned to
four independent material channels. The compact authored
silhouette fits all motion anchors without changing the helmet's
face opening or the wearer's body pose. The generic helmet
review now explicitly supplies no appearance look instead of
using a named look that happens not to have authored art yet.

The first-red test witnessed the absent form. The final test
checks all four source ramps, including crossed primary,
secondary, metal and trim finishes, on every motion anchor
and native, high-crown and Delver bases. Reviewed 168 matched
native body/finish/pose frames and 54 small board frames through
directional movement, reaching, pickup and removal. All previous
2,443 wide, 984 small, 16 fall and 150 rooted/sliding views
remain identical (54 generic control filenames now say
GenericHelm); all 222 focused views equal the full native
run. These are local review evidence, not a CI pixel gate.
All 466 native and 72 integration tests passed (one optional
ignored), plus strict all-target Clippy, documentation,
architecture, CI registry and usage checks.

### Native robed headwear ownership

Mage and Red Mage share an authored head replacement and seat,
independent of their native robe. Equipping headwear removes the
decorative pointed hat, exposes the fitted crown beneath it and
uses the same finished headwear forms as other supported bodies.
The beard, face, hands and robe remain native; removal restores
the original hat. Unsupported head layouts still do not acquire
a generic helmet.

The first-red test found missing headwear differences on both
native mages across 240 motion/appearance comparisons. Reviewed
168 actual directional casting and melee views and 10 small
board movement/removal views. All previous 2,611 wide, 1,038
small, 16 fall and 150 rooted/sliding captures remain identical;
all 178 new views match the full native run. Local visual
inspection is not a CI pixel gate. All 469 native and 72
integration tests passed (one optional ignored), plus strict
all-target Clippy, documentation, architecture, CI registry
and usage checks.

### Fitted robed torso ownership

Mage and Red Mage share four authored, pose-specific torso
layers rather than the ordinary Delver cutout. Leather, mail,
plate and shirt use the same real torso-slot precedence and
material finishing as other supported outfits. They preserve the
native beard, hands, robe hem and independent head and grip
layers. The robe pigments differ, but each active pose has the
same authored equipment footprint; no runtime color guess
decides which body pixels to cover.

The first-red test found 19,320 absent or indistinguishable
slot comparisons. It now verifies the two native pigments,
equipped headwear, custom shirt material and plate precedence
in motion. Reviewed 196 actual board casting/melee/travel
views and 14 small movement/removal views. Removal exposes the
shirt underneath actual armor, then restores the native robe.
All previous 2,779 wide, 1,048 small, 16 fall and 150 rooted
views remain identical. This is local visual evidence, not
a CI pixel gate. All 472 native and 72 integration tests
passed (one optional ignored), plus strict all-target Clippy,
documentation, architecture, CI registry and usage checks.

### Fitted robed footwear ownership

The clothing layout declares ordered independent slots for ordinary
clothes, uniforms and robes. Mage and Red Mage now use one authored
visible-foot layer that follows each native pose. The robe covers
boot shafts and may conceal the whole foot during reach; concealed
poses do not acquire a floating or displaced shoe. Both robes use
ordinary footwear material finishing and preserve their separate
head, torso and grip slots. Removing footwear restores native art.

The first-red test found 1,224 ignored visible footwear and finish
comparisons. Across both mages, all eight directions and actual
motion cycles it now verifies the visible native toes, hidden reach
poses and independent equipment. Reviewed 84 new wide gameplay
views and 72 small movement/pickup/removal views locally. All
previous 2,975 wide, 1,062 small, 16 fall and 150 rooted captures
remain identical; local visual inspection is not a CI pixel gate.
All 475 native and 72 integration tests passed (one optional
ignored), plus strict all-target Clippy, documentation, architecture,
CI registry and usage checks.

### Disclosed named footwear forms and finishes

Walking shoes and riding boots select fit-specific authored forms
within the existing footwear slot. The low brown leather shoe and
dark riding cuff follow the same directional pose clock as the
wearer. Leather color belongs to the leather, and the riding cuff
can receive its separate trim; a metal finish no longer recolors
these leather forms. Robes reveal only the visible named toe
material, preserving the covered hem and concealed reach poses.
All unauthored footwear looks retain the existing generic fit.

The first-red test found 1,032 identical shoe and riding form
comparisons for the same disclosed finish. Native checks cover
actual motion, mirroring, material owners, independent head/body
layers, and removal across supported bodies. Reviewed 210 local
wide and 72 small board views, including actual delver travel,
pickup and removal. All prior 3,059 wide, 1,134 small, 16 fall and
150 rooted captures are unchanged; the 282 additional final views
match the inspected candidate. All 480 native and 72 integration
tests passed (one optional ignored), strict all-target Clippy,
documentation, architecture, CI registry and usage checks. Local
visual inspection is not a pixel-perfect CI gate.

### Hobgoblin disclosed headwear fit

Hobgoblins now use the shared headwear slot, independently of
torso and grip capabilities. The authored per-pose crown masks
preserve each native head and face outside the occupied crown.
Compact fitted headwear retains the common form and material
owners; an open face stays readable and a closed visor covers
it deliberately. Removing the hat restores the native hair.

First-red tests found 1,296 ignored headwear form and finish
comparisons. The focused checks cover both sexes, all directions,
moving and attacking poses, dye, material ownership, and removal.
All 485 native and 72 integration tests passed (one optional
ignored), strict all-target Clippy, documentation, architecture,
CI registry and usage checks. Reviewed 210 wide and 108 small
additional local captures; all prior 3,269 wide, 1,206 small,
16 fall and 150 rooted views remain identical. The new captures
show the crown, ears, face, visible grip and headwear replacement
at gameplay scale. Local visual review is not a CI pixel gate.

### Hobgoblin disclosed torso armor and shirts

The Hobgoblin's visible torso is an independent fitted slot with
the same form and finish selection as the robed bodies. Both
authored silhouettes share four compact pose overlays, including
actual bow movement; forearms and held props stay in front, the
lower outfit and native face remain independent, and removing
outer armor reveals the real shirt before the native vest.
Uniform livery alone still does not recolor the native body.

The first-red check found 4,920 missing or indistinguishable
torso comparisons. Native tests check both sexes, actual grip
and directional pose selection, finish/armor priority, and
the exact torso ownership boundary. The earlier head isolation
check now compares against the independently equipped torso,
not against an intentionally unsupported armor slot. Reviewed
294 wide and 14 small actual board captures; all 3,479 wide,
1,314 small, 16 fall and 150 rooted prior views remain unchanged,
and final native captures match the inspected candidate. All
489 native and 72 integration tests passed (one optional ignored).
Local visual inspection is not a CI pixel gate.
Strict all-target Clippy, documentation, architecture, CI registry
and usage checks passed.

### Orc fitted torso and declared slot ownership

The equipment-enabled Rogue Orc now renders disclosed armor and
shirts against its authored torso seat, using the same four-form
fitting and finish path as the Hobgoblin and mage. The legacy
undisclosed presentation and both authored body variants share the
same visible torso geometry. Foreground arms and real grips remain
independent; the native lower garment returns when clothing is
removed, without changing the face or lower outfit.

First-red tests found 7,380 missing or indistinguishable comparisons.
Six mail/plate comparisons at one walking phase were further proven
to be legitimate: the visible bow overwrites every distinguishing
pixel, while that same unarmed pose shows distinct garments.
A separate first-red test exposed crown erasure from preparing an
unfitted head slot. Preparation now uses the declared layer
capabilities, so equipment can neither erase nor paint an unrelated
body region. The shared Board fixtures exercise actual mace, bow and
staff motion, dye/metal, armor-over-shirt and removal in all three
disclosure states. All 494 native and 72 integration tests passed
(one optional ignored), strict all-target Clippy, documentation,
architecture, CI registry and usage checks. Reviewed 441 wide and
21 small local Board views; all prior 3,773 wide, 1,328 small,
16 fall and 150 rooted views are unchanged. Local visual
inspection is not a CI pixel gate.

### Troll fitted torso gear

The equipment-enabled Rogue Troll now has a tapered, broad fitted
torso seat in the shared animated slot path. The three disclosed
body presentations retain their native face, skin, forearms and
lower garments. Leather, mail, plate and shirts (including dyed
and bronze finishes) use the same declared slot ownership and
foreground grip compositing as the Orc. Equipping and removing
armor reveals the independently worn shirt, then the native outfit.

The first-red survey found 7,380 ignored or indistinguishable
torso comparisons across the real held poses. The corrected
shared fixture distinguishes visible materials without treating
a genuinely occluding held prop as a failure. All 498 native
and 72 integration tests passed (one optional ignored), including
actual mace, bow and staff motion and corpse controls. Strict
all-target Clippy, documentation, architecture, CI registry and
usage checks passed. Reviewed 441 wide and 21 small local Board
views; all previous 4,214 wide, 1,349 small, 16 fall and 150 rooted
views remained unchanged. Local visual inspection is not a CI
pixel gate.

### Dorsal pigment on the native Spider abdomen

The smooth Spider abdomen previously contributed only its original
pigment. A shared branching dorsal motif now uses the Spider's
wine-red palette while retaining its own ellipsoid and the
Drider's existing shell geometry and palette. The ventral surface
remains unmarked; no geometry or per-frame work is added.

The emitted-mesh witness samples the actual storybook-scaled body
in its normalized recipe coordinates. All six sex/build variants
initially had zero painted and 30 plain dorsal samples; the
revision has 18 painted, 12 plain, and the same 45 unmarked
ventral samples in every variant. Exact original triangles are
preserved at both abdomen sizes and four blob resolutions,
including the actual 9-by-16 creature resolution.

Both focused tests and the broader 988 related native tests
(12 intentionally ignored) passed, along with strict Clippy.
Fourteen matched local front/elevated views of resting, walking,
attacking, falling and settled Hellhound, Beetle and Spider
showed the altered area confined to the Spider's abdomen. Ten
Drider control views were unchanged, as were the recorded actor,
joint and held-object transforms in all 24 matched views. The
subtle dorsal marking remains visible without changing the
leg support or body silhouette. Local comparisons are review
evidence, not pixel-perfect CI gates.

### Skeleton orbits use actual recessed bone

The original skull placed separate dark oval meshes in front of
the cranium. They projected beyond the brow and even through the
ordinary helmet slit. The geometry witness measures the actual
emitted orbital wall and brow on both sides, and rejects a separate
projecting matte eye. The shared paired-recess sculpt now carves
the bone and darkens the cavity from the same field; reptile and
other muzzle nostrils keep their existing recess and pigment.

The first recessed mesh at 6 mm resolution improved the art but
made cached head construction substantially more expensive. A
10 mm grid preserves roughly 26 mm of cavity depth, compared to
the first version's 27 mm, with no separate eye mesh. Local
matched captures at rest, strike contact and recovery, including
iron skull cap, visored helmet and ordinary helm, retain the bone
bridge, expression and gear fit. One cold bare-head sample was
3.1 ms originally, 35.5 ms for the first sculpt and 11.9 ms for
the coarser sculpt. The change trades one-time cached mesh
construction for better anatomy; these samples do not measure
frame rate or guarantee performance on every device.

### Actual pose handoff for interrupted ordinary actions on death

An ordinary strike formerly snapped the head, arms or root
into the new fall pose as soon as the action was cancelled.
The existing transition now carries the last published transforms
into the authored death over a short eased interval, using the
actual previous yaw for the root. The death clock, delayed impact,
corridor-facing pre-roll, and settled corpse are unchanged.
An explicit signature handoff owns its complete choreography:
the generic fallback is retired as soon as an authored handoff
claims the entry, so it cannot change planted support or recapture
the last few frames of that release.

The first-red test reproduced the snap in all 54 actual joint
cases over six creature rigs, three death variants and ordinary,
pre-roll and delayed-impact entries. The worst entry angle and
displacement went from 1.510 radians and 0.183 m to 0.019 radians
and 0.002 m. A separate live delayed-impact witness checks the
death clock and corridor facing, and twelve actual mesh-floor
and settled-pose cases cover quadruped, bird and biped support.
The broad death replay initially caught four existing signature
release regressions with partial ownership; all four pass with
the final exclusive authored-versus-generic handoff.

Local review compared 30 matched frames across Quagga, Black
Unicorn, Jabberwock, Yeti, Emu and Kestrel. Twelve entry/early
samples changed to retain the previous strike, while eighteen
pre-entry, later fall and settled samples were unchanged. Eight
additional Medusa gaze and Vampire drain samples show the authored
upper-body release and final corpse positions. The local captures
are visual review, not pixel-perfect CI gates.

The final 154 related death/transition tests and 467 additional
support, contact, garment and motion tests passed (one optional
CPU diagnostic ignored), with strict Clippy and the exact native
renderer build. These results assess the motion and support
contracts; they do not claim a frame-rate improvement.

### Preserve the displayed walk pose when a cue releases support

A full-body cue could clear the incoming world-walk contacts before
the ordinary action's first displayed pose. The existing shared
interruption transfer only started when another action was active,
so the new cue snapped a visible foot while its own clock was
still at zero. Preserve the incoming support for stride-compatible
upper-body cues and jump entry, or admit the authored physical
attack handoff. Otherwise a retiring world-walk owner enters the
same short displayed-pose transfer used for interrupted actions.
The shared stride contract also defines support admission and
untargeted steering; no separate per-cue pose or timer is needed.

The regression uses two actual rigs through successive real
walking, cue, zero-time refresh and cancellation cycles. Fourteen
cue classes exercise both planted stances, including targeted
and untargeted cues, stride-preserving controls and the authored
strike entry. Repeating the refresh does not advance clocks or
change the incoming foot positions. The earlier first-red
fixture measured up to 39.1 normalized mm of discontinuity;
the final 56-case fixture measures zero. All 340 selected native
motion, support, death, recovery and presentation checks passed.

Local 60 Hz renderer captures compare the same walking Human and
Sentinel changing into a cast. The elapsed frame before the cue
moves the swinging ankle by 87.7 and 63.7 normalized mm, instead
of the earlier 199.6 and 138.4; the planted ankles no longer
move. A separate stop-only control has the same foot positions
to within 0.001 mm, confirming that the remaining motion belongs
to the elapsed walk frame, not the zero-time cue. The final
action expiry and resumed gait match the original support
coordinates. Sixteen actual matched views and four stop-only
views were reviewed locally. Strict Clippy, documentation,
architecture and CI contract checks passed. These are visual
witnesses, not pixel-perfect CI gates.

### Retiring ground support when beasts perform noncombat actions

The displayed-pose handoff now follows the actual admitted walking
support role rather than the creature model or action name. Birds and
four-foot rigs release their anatomical support chains when a cue
retires walking. The ordinary destination remains authoritative;
a short transfer uses the actual previously displayed joints,
interpolated sole orientations and the same withdrawal arc used
by bipeds. Shared Lift/body joints blend once. Authored strike and
death handoffs retain their independent ownership.

A first-red actual-rig test used Dragon, Griffin, Centaur and Emu,
three gait witnesses each and two refreshes without elapsed time.
The baseline displaced support by up to 100 normalized mm; the
revised direct test held every ankle at 0.000 mm displacement.
In actual offscreen native scenes, stop-plus-cue versus stop-only
at tick 36 differed by 12.594, 18.275, 39.832 and 3.697 normalized
mm respectively; all four are now 0.000 mm. Subsequent real time
withdraws the step progressively, and later authored poses return
to the original support coordinates. Both stop-only sequences and
the Human/Sentinel cast/resume controls retained their exact support
coordinates. The 52 matched local scene views cover both cameras,
four beast rigs and both biped controls through entry, action,
release/rest and return to walking. All 341 selected native tests
passed. The local images are inspection evidence, not pixel gates.
Strict native Clippy, documentation, architecture, CI registry
and usage checks passed. All 28 stop-only and biped control images
also matched their previous output.

### Resuming travel while compatible grounded cues finish

When travel resumed during a stationary non-melee bird or
four-foot cue, the remaining clip previously continued to own
the feet and untargeted facing. The root moved without its
ordinary planted support until the cue expired. Live compatible
cue recipes now release the physical support roles to travel;
the authored stationary clip remains unchanged. The shared
recovery handoff captures the actual presented ankles, uses the
rig's real cadence and leg phase offsets, and restarts a complete
swing with the other grounded contacts retained. A stopped
resumed step and a zero-time refresh keep contact memory.
Targeted cues retain aim ownership, while untargeted resumed
turning eases with the ordinary locomotion blend.

First-red tests cover Dragon ember breath, Griffin fear, Centaur
gesture and Emu gesture, including resumption, floor support,
zero-time refresh, cue clock, directed and undirected movement.
In actual local headless captures the straight first resumed
step previously moved every foot, with maximum individual
normalized movements of 69.93, 70.00, 125.04 and 104.32 mm.
The new first step preserves ground contacts (at least two
for four-foot actors and one for the Emu), with maximum shifts
43.04, 0, 0 and 0.99 mm respectively. A right-angle resumed
step now turns toward travel rather than holding the stale
facing; the Dragon's free forefoot moves 101.11 mm instead of
143.59 mm in the initial full-rate steering experiment, and
the retained rear contacts remain planted. This is not a claim
that all free swing movement is identical to ordinary walking.

All 84 affected matched views were inspected locally from both
cameras. The 136 ordinary-resume/turn, stationary, previous
cue-entry and biped control views remained identical. These are
review evidence, not a hosted visual regression gate. All 343
selected native tests passed, along with strict Clippy,
documentation, architecture, CI registry and usage checks.

### Compatible cue facing on mobile body plans

The previous upper-body cue steering branch admitted bipeds,
and the separate physical contact handoff admitted grounded
animals. Free-flight, floating, arthropod and sliding bodies
therefore moved sideways with a stale facing during an
untargeted gesture, focus or projectile presentation. The
shared cue contract now allows travel-facing for mobile body
plans, rather than identifying a biped or listing species.
Rooted and marker presentations, physical attacks, gaze and
explicitly targeted cues retain their separate facing rules.
The existing grounded contact and eased-turn rules stay intact.

The first-red native test exposed 21 untargeted failures:
Bat, Kestrel, Magic Eye, Fly, Firefly, Rattlesnake and Spider,
each with gesture, focus and projectile toss; Phantom was the
positive control. All 48 directed/undirected cases now retain
the active cue clock and use the intended travel or explicit
aim heading. Additional native checks protect the rooted Flytrap,
Magic Eye gaze, Rattlesnake strike and Kestrel strike. Actual
local rendered lateral travel corroborated the initial issue:
yaw remained zero through tick 70 even as the actor moved;
the corrected cue uses the ordinary travel convergence
(0.285 rad at tick 48 and 1.555 rad at tick 70).

All 48 affected front/angle local captures were inspected; 48
ordinary travel controls and 76 previously qualified grounded
and biped controls stayed identical. These are local review
evidence, not a pixel equality CI gate. All 345 distinct
selected native tests passed, along with strict Clippy,
documentation, architecture, CI registry and usage checks.

### Actual free-support action interruptions

The existing short interruption window now also transfers the
last displayed pose for free-support flying, floating, sliding
and arthropod body plans. Their procedural paths publish the
whole pose, including segments and scale, before the transfer.
The action, travel, aim and effect clocks remain independent.
A segmented path preserves its native link length and blended
height, rather than shortening the body by blending separate
centers. Grounded biped contacts and authored death releases
retain their existing ownership.

The first-red test found repeatable zero-time pose snaps in six
of eight sampled bodies. Expanded actual tests cover eleven
models, including procedural attachments and repeated refreshes,
both cancel and replacement, and the first timed release.
A separate actual snake/rattlesnake test caught up to 6.4 mm
of link shortening over twelve interrupted strike cases; the
length-preserving path now stays within 1 mm. All 426 selected
native checks passed, followed by ten focused checks on the
final source, strict Clippy and governance checks.

Reviewed 110 matched scene frames across five paired model
groups and 32 further unobscured support/hover views. All
30 uninterrupted controls and 20 pre-interruption views match
the prior renderer. Actual first-frame joint displacement
decreased substantially on the affected models; for example
the bat's maximum movement was 367 to 22 mm and the Kestrel's
424 to 40 mm in the review scene. The Phantom remains an
unchanged grounded biped control. This is local visual review
and timing evidence, not a CI pixel gate or an FPS claim.

### Trailing humanoid action interruption

Ghost and SolidGhost are biped pose plans with a hovering root and
no planted lower-body support. They now reuse the actual published
joint-pose transfer before the fitted linen consumes those landmarks,
rather than applying the grounded contact release. This shares the
existing transition clock and actual-pose blend, without changing
action, travel, effect, or death timing.

The first-red stationary survey found 203–285 mm normalized
first-frame movement at interrupted impact/recovery in the two
trailing ghost styles. The expanded native check covers physical
strike and spectral touch, cancellation and replacement, repeated
zero-time refreshes within 5 mm, first timed release within 120 mm,
and five ordinary biped controls. All 378 related native tests,
strict Clippy, documentation, architecture, CI registry and usage
checks passed. Reviewed 60 matched local male, female and armed
spectral/solid views at native scale; six pre-interruption views,
12 Human/Phantom interrupted controls and six uninterrupted ghost
views match the prior renderer. Local software-render readback
required a split control capture; all twelve requested control
frames were recovered. The art remains legless and trailing in both
optical styles. Local review is not a pixel-perfect CI gate.

### Winged action release and signature articulation

Winged biped and quadruped pose plans use the actual last published
pose during airborne action interruption. Grounded wing articulation
and secondary head, neck, snout and jaw release reuse the same
transition clock without disturbing grounded contact support or
procedural bird motion. This also prevents a grounded signature
cue from snapping its head or jaw closed on cancellation.

First-red tests reproduced 428 discontinuities across Fairy,
Dark Angel, Griffin and Dragon Whelp, plus 12 grounded Griffin
Fear and Dragon Whelp Breath head/jaw discontinuities. Expanded
tests cover repeated zero-time refresh, cancellation, replacement,
ordinary grounded and airborne movement, landing and Kestrel
controls. All 478 selected native tests passed, plus strict Clippy,
documentation, architecture, CI registry and usage checks. Reviewed
48 matched local views, including all eight pre-interruption and
four uninterrupted controls that remain identical. A split local
capture recovered the final grounded view after software rendering
timed out. This is local visual qualification, not a CI pixel gate.

### Secondary articulation during interrupted ground actions

The same published-pose release now covers independent tails,
second heads/jaws, facial articulation and hanging ornaments
without requiring a humanoid torso socket. These local joints
do not own planted support; the existing contact solve and
action/travel clocks remain independent of secondary motion.

First-red native checks found 78 jumps on stationary Unicorn,
Hellhound, Salamander and Bile Demon strike cancellations or
replacements (including up to 0.764 radians at the Salamander
tail tip and 0.838 radians at a Bile Demon ornament). The final
check verifies repeated zero-time refreshes and a bounded
first timed release, including Griffin, Dragon Whelp and
Centaur controls. Reviewed 36 paired local captures: six
pre-interruption and six uninterrupted views remain identical;
six of ten Griffin/Centaur control views are identical, and
the four timed release views retain support and show only
minor secondary motion. In the Salamander's rear view, the
tail now keeps its interrupted lash and eases toward rest
instead of immediately snapping to the neutral arc. Local
visual inspection is not a CI pixel gate.
All 547 selected native tests, strict Clippy, documentation,
architecture, CI registry and usage checks passed.

### Release the actual stride into death

A native pose-continuity survey found 449 abrupt first-frame
joint changes when moving grounded bipeds, birds and quadrupeds
entered a death animation, including immediate, delayed and
corridor starts of all three death variants. The largest observed
joint change exceeded 1.3 radians. The same release from the
actual presentation used for an interrupted action now also
applies when physical walking or settling support is active.
It preserves the current lower-chain and secondary articulation
until the existing death pose takes over, without changing the
authoritative death timing or its completed corpse pose.

The focused regression and 579 selected native animation,
geometry and support tests passed; strict Clippy, documentation,
architecture, registry and usage checks passed. Reviewed 36
matched local renderer views covering Human, Orc, Emu, Centaur,
Quagga, Hellhound and stationary controls. All eight pre-entry
and eight late comparison views, and the stationary entry
controls, remained identical. The moving first-frame views now
retain the actual stride rather than snapping into straight legs.
Local inspection is not a pixel-perfect CI gate.
