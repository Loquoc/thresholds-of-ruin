# Server bug register

Record what the client observed, what the server was expected to do, and the
build, seed, tick or saved position needed to reproduce it. Keep the smallest
available trace or save on the development machine. Link a related issue or
fix when available. A workaround belongs in the same entry. Keep the entry
open until a server-side explanation or fix has been checked against the
reproduction. If the cause proves to be elsewhere, record that finding here.

## Server fixes

### Attribute and skill rank never reached damage

An attack added its governing attribute and skill rank to the check but not to the
damage, although the design follows the Cosmere RPG in using the same bonus for
both. A strong or well-trained creature hit more often but no harder. The
maintainer identified it while the Rogue monsters were being retuned, when
matching Rogue's damage seemed to need a flat bonus on their dice.

**Fixed in ruleset `interactions-v75`** for every creature and scenario; the
[combat rules](../reference/combat.md) state exactly what receives the bonus. The
regressions `a_landed_attack_adds_the_attackers_attribute_and_rank_to_one_damage_roll`
and `a_dodged_ray_rolls_damage_with_the_sources_attribute_and_rank` cover both kinds
of contest. Only the Rogue scenario was retuned for the new damage. Fights in the
other scenarios are more lethal on both sides.

### Regions built on demand lost the draws their build made

PR #243 exposed a difference in the seed-0 authored tutorial between an eager
build and loading all six regions individually. The placed Room Light devices in
region 3 advanced its draw stream in the eager build, but the lazy result lacked
that advanced stream. The Sunken Wilds hit the same difference in five regions:
weapons, armor and a wand rolled their condition and charges, and the xeroc
drew its guise. The revealing assertion was
`every_package_selected_regions_match_their_reference_in_any_order`.

Each region loaded on demand is built in a scratch game and handed over as a
record, and the record held no draw streams. The streams advanced by the build
were dropped, so the region's next draw repeated numbers already used. A built
record now carries those streams, for its region and its actors only, in its
stored form too. The game takes them over when it first attaches the record,
and refuses streams from another root or for an owner it has already advanced.
Ownership of gameplay draws is unchanged. No procedural Rogue floor build
advances a stream, so Rogue's generated floors play as before. An authored
xeroc keeps the stream its guise roll advanced, so its first strike no longer
repeats that roll's numbers; the tuned xeroc process fixture moved from seed 42
to seed 321 to keep a missed ambush. The regressions
`streaming::tests::a_built_region_hands_its_build_draws_to_the_game` and
`streaming::tests::build_draws_never_replace_a_games_own_streams` failed before
the fix. The tutorial still uses its fixed initial count, which it no longer
needs.

### Continuous play fell behind on every background save

Watching the Rogue bot, the server warned "Saving is behind schedule"
about once a minute, even with a fast disk and small saves. Campaign runs
had also logged delayed saves (see seed 4108 below and the
[Rogue tuning notes](../plans/rogue-tuning.md)). The writer was not the
cause. With the default policy a background write waited for a 750-ms pause
after the 30-second target age, or else for the 60-second maximum age. A bot,
or autonomous monsters, never pauses that long. Every write therefore started
exactly when saving counted as overdue, and the session held play until the
batch committed.

The writer-level regression `continuous_play_is_saved_before_its_records_become_overdue`
appends a record every 5 ms against a 6-second maximum age and a quiet
interval that never elapses. On the old policy, its records became overdue at
6 seconds.

**Fixed in the save policy.** A target-age write waits for a pause only until
halfway to the maximum age, 45 seconds by default. In paired release bot games
on seeds 1 and 2, main warned 1 and 2 times; the fixed server never did
([measurements](performance.md#saving-under-continuous-play-december-20-2026)).

### A lit room gives away a closed secret entrance in darkness

Ambient lighting on the room side was attached to the entire door. From
the corridor, the hidden entrance appeared as an isolated lit stone wall.
The discovery process witness looks from two squares away, then moves
adjacent. Room light now follows the visible side of the door. Local sensing
and portable lighting remain available.

### The starter shortbow can roll a curse

Seed 42 in the December 18 ASCII run started with a cursed −2 shortbow.
The kit used the random loot recipe. The Rogue starter now references its
own fixed recipe using the same weapon definition. The initial inventory
test checks the known uncursed state, +1 hit and +0 damage.

### No feedback when magical sleep ends

On December 18 the player read a sleep scroll at tick 337472 and next moved
at tick 338372. The player received a drowsiness cue but no wake message.
The sleep-scroll process test checks one wake message across expiry and the
following wait. Condition removal on a living actor supplies the cue.

### Remembered rooms disappear in vertical strips

The December 18 ASCII run reported gaps on floors 3–6. On floor 5 at tick
156984 the player had visited the northern hall, then returned east along the
southern hall. The connecting bend lay beyond the projection's one-cell margin
when the northern hall first re-entered view. The server returned empty columns
that the client treated as complete.

`AsciiMemoryProcesses.test_reopen_projects_known_room_through_offscreen_corridor`
starts a fresh client after walking a U-shaped corridor. Its remembered stair
depends on a bend eight rows offscreen. The server now follows saved links up
to 16 cells beyond each horizontal edge, keeping output and work limits intact.

### Awake lair residents ignore detected hostiles

The December 18 ASCII save from the wardrobe build contained two awake
centaurs in regions 67 and 79. Each detected the adjacent player and had no
engagement even after the minimum awake interval expired. The passive
disposition still required provocation during fresh AI target selection.

Reproduce with the single-room seed 1 cases in
`FloorActivationProcess.test_awake_lair_foes_engage_without_provocation`.
Wait once without attacking. Each of the nine enrolled species should acquire
the detected player. The fix checks the resident’s awake phase during ordinary
target selection, preserving the perception, hostility and memory checks.

### Natural bite narration repeats the same contact

[Issue #127](https://github.com/Loquoc/thresholds-of-ruin/issues/127). In the
ordinary seed-7 restoration encounter on `d86377c8`, both Text modes show the
ability label and a separate bite sentence for the same landed strike. A
blind player who cannot identify the snake sees a generic attack line before
the felt bite. A visible miss uses the label instead of describing the attempt.

The committed primary marks whether it emitted a contact message. The target
sees that message once; another attack in the same update still receives its
own description. Only visible, disclosed misses name the bite attempt. Venom
feedback still requires committed Strength loss and is independent of HP loss.

### A felt bite does not say when a payload was resisted

[Issue #127](https://github.com/Loquoc/thresholds-of-ruin/issues/127). In the
ordinary seed-7 restoration encounter on `6b0eeb4c`, a visible bite at tick
72 and a blind character's bite at tick 288 each have a successful target
resistance check, but neither Text mode reports it. A rolled miss has no
felt contact and must not produce this message.

The felt-contact path collects feedback from the committed primary and its
riders. A successful target resistance check yields a neutral line for the
character who felt the bite; actual Strength loss still gets a separate
line. The cue does not identify the effect or a hidden attacker, and another
character does not receive it in live output or History. The cue is part of
deterministic journal replay, so changing it requires a save-format cutover,
not a protocol change.

### Unstyled natural attacks show a false flash

[Issue #127](https://github.com/Loquoc/thresholds-of-ruin/issues/127). On
`28773dc0`, the ordinary seed-42 Aquator encounter shows a flash even on a
miss. The strike has no authored flash. The wearer independently receives a
rust notice only when corrosion changes the armor.

Suppress the default neutral target flash for unstyled hostile natural melee
when presenting the event, not when recording it. Keep authored visuals and
committed effects. The paid regression checks a real miss, actual rust,
and a later contact at the corrosion floor. The last two have the same
primary result; neither proves a resisted rider. Plain-language attack
wording is separate.

### Retired device records blocked otherwise useful Identify choices

A full private charge ledger kept records for permanently removed devices.
A paid tool Identify could offer an unremembered device and then refuse it
even though the ledger held reclaimable records. Use the same eligibility
rule for the offer and selection. At capacity, a successful new observation
reclaims records only for IDs absent from both loaded items and the detached
region directory. Viewing the picker does not modify memory, and a full
ledger of existing devices still permits updates to remembered counts.

### Prepared item messages lose or rename the operand

A paid action can spend a known charge, consume its last item, or teach an
identity before the next picture is built. Using that picture to name the start
can omit the item or attribute knowledge the character had not learned yet.
The same post-action lookup left a visible witness without a name for a
consumed scroll.

The transaction now retains the character's disclosed operand at the first
start. Continuation and completion resolve that record on the active branch,
including a start inherited from before a rewind. Visible handling keeps the
observer's own name from before execution and still requires a current
sighting. The [magic-item process tests](../../scripts/test_magic_items_process.py)
cover last-copy and surviving reads, observed charges, a separate witness's
knowledge, and the once-paid completion after reopening a paused action.

### A queued pickup refusal does not appear in History

[Issue #119](https://github.com/Loquoc/thresholds-of-ruin/issues/119). On
`d86377c8`, the pickup-capacity fixture (seed 42) gives the player a two-unit
stack and two matching piles of 2⁶³ − 1 units each. Walk east, then attempt
to pick up both entire piles. The accepted batch fails atomically and the
live client says the destination stack cannot hold the amount. History only
shows the walk, including after a save and source-free restart.

Record the typed capacity refusal at execution and project the same wording
in private History for the executing account. If the batch was explicitly
resumed after a control handoff, the resumer receives the explanation.
The test checks both recovery modes, a same-account spectator, another
controller, and paging and annotation anchors. A command rejected before
admission still creates no History entry.

### An admitted automatic pickup loses its failure in History

[Issue #119](https://github.com/Loquoc/thresholds-of-ruin/issues/119). The
stack-capacity fixture can overflow after a valid walk when automatic pickup
is enabled. The live client receives the capacity refusal and the walk remains
committed, but the admitted pickup previously retained no reason in History.

Retain the same checked transfer reason for manual and automatic admissions.
Live output and History use the committed reason and the same visibility rule.
Manual refusals belong to the submitter or resumer; the committed automatic
failure follows the character, not the account. A spectator cannot read or
anchor on either private refusal. There is no extra turn or partial pickup.

### An unfunded queued ability loses its explanation in History

[Issue #119](https://github.com/Loquoc/thresholds-of-ruin/issues/119). An
ordinary player can throw until a new Throw is admitted but cannot pay
its Focus cost when dispatched. The controlling client receives the
typed failure; History previously omitted it. Neither the throw nor
its cost was committed on that attempt.

Record the typed affordability refusal in the same execution record and
requester scope used for other admitted refusals. Keep the existing live
intention status for clients and use its wording in History. A spectator
sees neither the private cause nor its History cursor. This regression
covers fresh execution and source-free replay, not an already paid
continuation or a cooldown refusal before admission.

### A private History reason can hide other authorized feedback

[Issue #119](https://github.com/Loquoc/thresholds-of-ruin/issues/119). A
projection fixture puts a requester-only refusal and same-character feedback
on one record. The submitter could read both facts, but the first reason
returned a one-line row and hid the second. Combine independently authorized
facts under the existing narration limit without creating another cursor.
The Travel-stop projection uses the same rule. This fixture tests composition,
not that these facts occur together in normal play.

### A closed door stops Travel without leaving its reason in History

[Issue #119](https://github.com/Loquoc/thresholds-of-ruin/issues/119). On
`8c47dad9`, let a second player close the next door after the first step of
an ordinary seed-42 Travel journey. The traveler receives the correct live
reason, but History omits it, including after a source-free restart.

Commit the verified stop without creating or charging a move. Live status
and History read the same reason. Both recovery modes retain it for the
character, including after control changes, without disclosing it to other
characters or spectators. The fix added archive version 97 and uses the
existing wire message.

### Visible melee interruptions do not explain why the attack failed

[Issue #119](https://github.com/Loquoc/thresholds-of-ruin/issues/119). On
`3461c52d`, use the authored dungeon-loop test package with the guard controlled
externally. While the actors are adjacent, have one use basic melee and the
other take one ordinary step away while remaining visible. Reproduce both a
queued strike and a strike whose wind-up has already started. Both retire the
work without an actual strike, but the attacker only receives the generic
failure and History lacks a reason.

Retain the authoritative reach failure and check the same disclosure domain
at the time of interruption. Name a still-perceived target only when the
existing disclosure permits it. A move into darkness keeps generic feedback,
and a completed miss still resolves as a combat outcome. The actor-scoped
reason is verified both live and after reopening a journal without scenario
sources or checkpoints. The earlier narration used an ordinary actor line, so spectators attached
to the attacking character could also read it. The [merged follow-up](https://github.com/Loquoc/thresholds-of-ruin/pull/235)
uses the same private, typed target-interruption record for melee and
mutual sight, both before work starts and during its wind-up. The original
intention and event-time target name remain available to the controller in
live output and History, not to the same-character spectator. The format-105 build introduced
this journal report without a protocol bump.

### A queued door command omits the visible reason it could not act

[Issue #119](https://github.com/Loquoc/thresholds-of-ruin/issues/119). On
`1fcad7da9`, queue a close request while both controlled characters can
reach the same visible open door. Have the earlier character close it
before the queued request executes. The later character spends no turn
and can see the closed door, but gets no explanation in live feedback
or History. The ordinary step into a newly closed door already gives an
explanation; it does not cover an explicit door action. Record an explicit
door refusal as private committed-action feedback, separate from the
public change to the door itself.

### A prepared gaze can end without explaining lost eye contact

[Issue #119](https://github.com/Loquoc/thresholds-of-ruin/issues/119). On
`da789edb`, start the ordinary human gaze in the simulation's two-room
fixture while both participants are lit. Darken the acting character's
cell before completion. The target remains disclosed from the acting
character's perspective, but the required mutual sight no longer holds.
The preparation is interrupted without a roll or target effect, yet
the acting character receives no specific cue. Darkening the target
instead removes its disclosure and must not add an informative cue.
Carry the disclosed interruption on the original intention, not on the
actor whose transaction happens to settle it. The live message and
History share the same presentation of that fact.

### An unattempted follow-up is shown as a miss

[Issue #119](https://github.com/Loquoc/thresholds-of-ruin/issues/119). On
`6b0eeb4c`, land the first hit of Triple Strike in the two-controller
sequence fixture, then let the target take one step east. The two later
strikes have no roll or damage, but are both projected as misses. The
striker's History does not explain the interruption.

Keep the distinction in live combat output and record the original character,
intention, and ordinal on the transaction that actually settled each
unavailable strike. The striking character's History gets both messages on
one row, without giving spectators an extra row or revealing the other
character's action. The defender still sees their own movement normally.
The checks cover source-free journal replay and checkpoint recovery. Actual
rolled misses keep their existing presentation and strike costs do not change.

### Sight can return after a potion without a message

[Issue #134](https://github.com/Loquoc/thresholds-of-ruin/issues/134). On
`3461c52d`, the Rogue utility potion encounter gives the player blindness.
Extra healing or see-invisible can remove it and restore usable sight, but
neither live feedback nor History explains that sight returned.

Report only a committed self-effect that actually restores effective sight.
Do not announce a cure when the player was already sighted or a different
restriction still blocks vision. The message does not change identification:
an unknown see-invisible potion keeps its randomized appearance. The message
is retained after source-free
journal replay and needs a save-format cutover for affected existing saves.
This covers sight recovery, not the full range of potion and zap feedback.

### Waiting broadcast can crash after multiple clients disconnect

Linux CI reproduced a simulation-thread panic at WebSocket shutdown in
`websocket::attachment_contexts_are_distinct_and_snapshot_resets_do_not_change_game_state`.
The server attempted to send waiting status to a client already removed by
a control-loss broadcast. Main and the tested merge tree contained the same
waiting loop.

To reproduce without depending on shutdown timing, attach a controller and
observers to the same player, then fill the controller's and one observer's
output queues. A rejected waiting send disconnects the controller; its
control-loss broadcast disconnects the second client. The waiting pass must
restart with the remaining clients and current control state. Surviving
observers receive the control-loss update and unclaimed status without
advancing the simulation or receiving duplicate waiting messages.

### Seed 4104 stops with no activity and admission open

**Fixed a trapdoor-entry livelock reproduced on revision `7b71fad1`.** In the bundled
Rogue scenario on the Windows release server, the last westward move resolved.
After 9,996 actions the bot was alive on reported floor 24 with 79/79 HP.
Its next decision never arrived. The baseline and two weapon-choice trials
stopped at tick 1,064,861.

To reproduce, run `scripts/rogue_o_matic_cohort.py` with seed 4104 on that
revision, the bundled scenario, a fresh output directory and a budget above
9,996. Alternatively, reopen a private copy of the stalled campaign save.
The restored observation showed `ready=False`, admission open, no activity,
and no resume or cancel offer. On a second copy the server confirmed a Wait.
Three subsequent observations one second apart still showed it queued at
the same tick. The expected next observation is a later decision, a terminal
state, or a disclosed reason the simulation is waiting.

A direct engine replay from durable sequence 48,656 selected autonomous
actor 205. Each of six successive scheduler turns admitted a fresh AI
decision and recorded `IntentionFailed { cause: Simulation }`. Their
intention IDs ran from 24,296 to 24,301. All six left the clock at
1,064,861 and actor 205 next in line. The engine therefore keeps recording
failed work while the player waits. This also happens without a queued
player Wait or a connected client.

An instrumented replay located the refusal. Actor 205 chooses Move South
from (17, 5, 0) to (17, 6, 0) in region 227. Move preparation succeeds.
During commit, the protagonist enters a scope governed by the Amulet
retrieval policy. The placement search returns no candidates and
`retrieval_entry` returns `GameError::InvalidLocation`. That search starts
at the protagonist's arrival cell and returns an empty list if the cell is
outside the set of supported ground at z = 0. The AI move is rolled back,
and the scheduler selects the same actor again.

The original save has the player falling through an open trapdoor from
region 228 into region 237 at (18, 3, 1). The destination is one cell above
ground. Retrieval now follows the open downward path within the arrival
region before searching its connected, supported ground. A wall in that
column still blocks placement. Ground-level entries keep the same candidate
set and seeded choice.

The saved journal contains 264 failed moves after its last checkpoint.
Both checkpoint validation and journal replay use the historical entry
rule when verifying a recorded failure. Live actions use the new rule.

With the fix applied to the matching format-83 server, the original save
reopened. A queued Wait returned a decision at tick 1,065,001. Three more
Wait actions reached 1,065,301. The ten new durable journal records include
the relocation of item 224 to (11, 2, 0) in region 237 at tick 1,064,892.
A [fresh seed 4104 campaign](rogue-o-matic-findings.md#tracking-the-dungeon-floor-after-a-trapdoor-fall)
subsequently escaped with the Amulet.

[Placement code at the reproduced revision](https://github.com/Loquoc/thresholds-of-ruin/blob/7b71fad1/crates/simulation/src/unique_retrieval.rs#L290-L294)
[Campaign evidence](https://github.com/Loquoc/thresholds-of-ruin/pull/178)

### A fall onto a low creature leaves the player stuck in the shaft

A trapdoor drops a player into a room two squares
high. If a creature one square tall, such as an aquator or snake, is on the landing
square, the player comes to rest on it with their feet in the room and their head in
the shaft. The server then refuses every horizontal step with "Intention is
unavailable", because head and feet would arrive on different floors. Creatures
below can still strike. Moving up is accepted, but the player falls straight back
and can take fall damage.

In a campaign on seed 96073 the player hung over floor 15 for 470,000 ticks at full
Health, until it starved. On seed 92039 it was killed while stuck above floor 6. The process test
`test_bot_fights_its_way_down_when_a_low_creature_stops_its_fall` reproduces it on
the release server.

**Fixed for new Rogue and tutorial games.** The maintainer asked for a general rule instead of a special case for
trapdoors. With the ruleset constant `creatures_slide_off_creatures`, a creature that gravity rests on another slides
to the nearest free floor. This covers trapdoors, ledges and lost levitation, for players and monsters alike. The
[geometry guide](../architecture/geometry.md#support-motion-and-impact) describes it. If no floor is free, the refusal now
says that a creature is holding the player up. The regressions are in `creature_slide_tests.rs`.

Existing saves and other scenarios keep the old support. There the player can strike the creature underfoot and falls
when it dies, which the bot still does.

### An arrow landing on a fresh pile froze the clock

**Fixed a Rogue-O-Matic campaign that stopped while shooting at a bat.** On an
earlier build, seed 90016 stopped at tick 56,510. A creature's turn failed with a
storage error, so autonomy paused, and Continue failed the same way.

Merging an arrow into a pile replaces the pile with a new item. The older pile had
struck the floor at tick 56,515, earlier in the same turn, and its impact stayed
on record after the merge. Loading a region checks the whole game, and an impact
of an item that no longer exists is invalid. The turn needed region 7, so it was
rejected each time. A save written at that moment would not have opened either.

An item removed for good now takes its impacts with it, whether it was merged,
spent or removed by a script. A copy of the save opened on its own revision with
this fix finished the turn and played on. The regression
`a_pile_that_landed_and_then_merged_leaves_no_impact_behind` failed at the same
check before the fix.

### Work that could not finish froze the clock

**Fixed four Rogue-O-Matic campaigns that stopped during another creature's
turn.** The server already had the 32-refusal limit described
[below](#a-wanderer-born-without-health-froze-the-clock), so each paused autonomy
and said so. Continue tried again and failed the same way, so the game was lost.
Any player could meet either cause.

Seeds 94043, 92079 and 92015 were reading a scroll that improves armor beside an
aquator, at ticks 455,321, 546,965 and 619,133. A reading captured its target's
exact condition when it began. The aquator corroded that armor before the
reading ended, and finishing it returned `ItemUnavailable`. Seed 89005 stopped in
the same situation on an earlier build.

Seed 92053 had polymorphed a medusa, at tick 856,660. A changed creature keeps its
own trained skills. A jabberwock's body trains Discipline and Survival to the cap
of 5, so a medusa's Discipline would have reached 6 and the change returned
`RankCap`. Nine species of Rogue's roster cannot become a jabberwock for this
reason. Every other pairing stays within the cap.

Both errors refused whichever creature's turn reached them. The work stayed due,
so every later turn was refused as well. Three changes keep that from happening:

- A scroll still alters only the items chosen when the reading began, but in the
  condition they have when it ends. An item no longer worn or carried is left out,
  and nothing takes its place.
- A form whose skills would pass the cap does not fit. The change is blocked and
  stays paid, like one without room.
- If a turn is refused while another actor has work under way, the turn is taken
  again. Any of that work which cannot finish is interrupted, and its item is not
  spent. This covers causes not yet known. It does not cover work that fails while
  a turn waits for regions to load.

Verifying a recorded failure keeps the rules it was recorded under. The fixed
server opened copies of all four saves, finished the stuck turn, played on and
opened each again. Two of those characters then died in the fights they were in.
The regressions are
`armor_corroded_during_a_reading_is_still_enchanted_as_it_now_stands`,
`armor_lost_during_a_reading_is_not_replaced_by_another_target`,
`a_form_whose_skills_exceed_the_rank_cap_blocks_the_change` and
`work_that_cannot_finish_is_interrupted_without_refusing_another_actors_turn`.

### A wanderer born without Health froze the clock

**Fixed two Rogue-O-Matic campaigns that stopped with no activity and no
notice.** On revision `7759d323`, seed 82008 stopped at tick 655,508 and seed
82026 at tick 878,902, each during a decision the player never received.
Replaying each trace's recorded actions on a fresh server stopped at the same
tick, so timing and load play no part. As with seed 4104, the server refused one
monster's turn, recorded `IntentionFailed { cause: Simulation }`, left the clock
alone and chose the same monster again.

The monster's own action was sound. Its turn also carried the clock to the next
wandering arrival, a centaur. A centaur rolls five Hit Dice, the first at its
maximum, and its species takes 15 Health away. The other four dice came up so
low that nothing was left. Configuring a dead creature returns
`BuildError::InvalidDefinition`, which rolled back the whole turn, with the
arrival still due. About one centaur in 2,000 rolls this way. Vampires, dragons
and phantoms can too, but more rarely. When the player's own action reaches such
an arrival, every action that spends time is refused instead. Floor population
used the same construction, so an unlucky roll there would refuse a staircase
for good.

Four changes keep a refusal from holding the clock:

- A population birth that rolls no Health is rolled again from its own stream.
  A first roll with any Health is unchanged.
- A wandering arrival that still cannot be created is skipped, and the next one
  is scheduled as usual. It no longer refuses the turn that reached it.
- An AI action that the simulation refuses becomes a Wait within the same turn.
  A refusal changes nothing, so the same choice would otherwise repeat.
- If one actor's turns are still refused 32 times at one tick, the server pauses
  autonomy and sends "Autonomous action failed; simulation paused." The player's
  next action or Continue tries again. Before this, only a turn that could not
  be recorded paused autonomy.

Checkpoint validation and journal replay verify a recorded failure under the
rules it was recorded under. On copies of both saves the fixed server opened
the journal, resolved the stuck turn and played 25 player waits. Each save was
then opened again and played 25 more, with no refused turn. The regressions are
`a_wanderer_whose_rolls_leave_no_health_is_rolled_again`,
`a_floor_foe_whose_rolls_leave_no_health_is_rolled_again`,
`a_wanderer_that_can_never_live_is_skipped_without_refusing_the_turn`,
`a_refused_ai_action_becomes_a_wait_so_the_clock_moves_on`,
`a_wanderer_that_cannot_be_born_does_not_stop_the_clock` and
`an_ai_turn_refused_repeatedly_pauses_autonomy_and_tells_the_player`.

A human action that reaches some other broken world event is still refused each
time, with an ordinary failed-action status. Only wandering arrivals are
isolated from the turn that reaches them.

### Seed 4105 times out observing the floor after a confirmed ascent

On the format-83 Windows debug server built from the merged main at
`6cac6c02`, two independent restores of the same player-ready save
reproduced a client error. The player stood on the floor 21 upstairs
at tick 1,022,391, at 50/54 HP with a troll adjacent. The server
confirmed one upward move. The Python bot's next observation reported
`Could not refresh observation: UnknownOutcome`. A close attempt also
reported a visual observation timeout. The expected result is a
player-ready observation on floor 20 or a disclosed action failure.

On separate copies of the same save, striking the troll or dropping
a scroll first allowed 35 decisions, including a later ascent in each
branch. The uninterrupted campaign crossed these stairs many times
before a similar client error at a different tick. A third restore measured a 0.02-second admission and a
10.02-second observation timeout. Reading the subsequently saved journal
confirmed that the player crossed from region 186 to region 174 at tick
1,022,426. The simulation continued through tick 1,022,491. A fourth
restore with transport timing showed no server update for 13.56 seconds
after the observation request. The bot had already expired its 10-second
deadline. Retrying an observation on that session immediately requested a
reconnect.

The timed-out binary was built with development optimization disabled
for the workspace and dependencies. A diagnostic build from the same
merge using the repository's normal development optimization completed
the ascent. The first floor 20 observation returned after 0.84 seconds
and the player was ready after 1.05 seconds. Region-residency planning
accounted for 775 ms across 21 calls in the 835 ms simulation step.
This localizes the bulk of that step. It does not measure exactly how the
unoptimized binary spent its 13.56 seconds.

An ordinary northward portal crossing on seed 4105 entered the same
destination region (174) from region 177 at tick 909,411. Using the same
unoptimized binary, the client saw the destination after 0.34 seconds
and was ready after 0.56 seconds. The stair replay entered region 174
from 186 at another tick. Both movements were revisits. These samples
control for the destination, but the surrounding active regions and
actors differ.

The synchronous dependency-planning call exists before the October 28
commit `f28a0502`, which introduced the region contribution index.
Holding the optimized diagnostic build and stair save fixed, using the
older scanning path in place of the index reduced time to the first
destination observation from 0.88 seconds to 0.47 seconds. In the indexed
run, computing actors' sight-region dependencies took 670 ms across 230
calls. This identifies a cost of the indexed path on that save. The
original measurement predates [PR #183](https://github.com/Loquoc/thresholds-of-ruin/pull/183),
which removes two causes of cold index rebuilds. Applying just those two
changes to the instrumented build reduced sight-region calculations
from 230 to 181 on the identical ascent. The older scanning path needed
29. All three runs called the residency planner 21 times. The expensive
difference was the work inside those calls. The simulation thread settles
these dependencies before checking whether residency already matches
the requested regions. The asynchronous preloader prepares region data
separately.

On current main at `fc77f1c3` (PR #183), the normal development build
completed both saved crossings. From command submission, the client first
observed floor 20 after 1.17 seconds on the ascent and could act after
1.38 seconds. On the ordinary portal replay it observed region 174 and
could act after 0.20 seconds. These are single real-client runs with a
0.20-second polling interval. The latency difference remains open. The
two saves cannot identify a cost specific to stair movement.

Instrumenting the index on the same main revision exposed the difference.
After submission, the ascent invalidated an existing index four times at
tick 1,022,391. Each mutation frame marked both world and residency changed.
The rebuilds visited all 27, 51, 55 and 53 actor rows respectively, for 186
row refreshes across those four rebuilds. The ordinary portal invalidated
the index twice, refreshing 31 actor rows each time (62 total). One frame
marked only residency changed. The other marked both world and residency
changed. These counts exclude server startup and incremental updates.
They measure repeated planning work, not disk latency.

**Fixed by computing sight and reach when a source region becomes active.**
The contribution index groups live actors by source region. Each actor's
geometry is computed on first use and reused for the certified lifetime of
its row. Cold rebuilds still reconstruct the inexpensive dependency edges,
including the load-only edges for falls. A loaded but inactive actor needs
no sight calculation. The reference planner remains available to check
active and loaded region sets.

Replaying the two saved positions with the same 20-ms client polling
interval, the first destination observation on the stairs took 1.50 seconds
on `fc77f1c3` and 0.49 seconds with the fix. The next decision took 1.55
and 0.53 seconds respectively. On the ordinary portal it took 0.11 and
0.09 seconds to reach the next decision. Both builds reached the same
destination cells and decision ticks (1,022,491 and 909,511). These are
single Windows development-build comparisons, not release benchmarks.

### Seed 4108 returned unknown outcomes on ordinary moves

Three native campaign runs against the format-83 development server
reported an unknown outcome when submitting a move. The candidate's
first run was retreating east on floor 6 at tick 420,045. Its repeat was
exploring northeast on floor 1 at tick 35,432. The control was heading
northeast toward stairs on floor 4 at tick 255,737. All three commands
were horizontal. No move was resubmitted. The three servers logged delayed saves. The durable journals stopped at
ticks 420,045, 35,090 and 255,737, respectively, before recording the
player's final command. This leaves admission in the original sessions
unknown. All three original request IDs had no receipt after a cold restore.
Replaying each exact decision on both the historical server and main at
`fc77f1c3` confirmed all six moves within 16 ms. For the second run, three
previously confirmed movements reconstructed the missing 342 ticks. The
player's tick and cell matched the original trace before each submission.

The server's save gate can reproduce the failure at tick 35,432. On a copy
of that save, arm the test writer barrier, set the save target to 1 ms,
maximum lag to 1,000 ms and idle delay to zero, and leave the client's
ordinary ten-second deadline in place. While the writer was blocked but
within the maximum lag, the northeast move returned promptly and the player
was ready at tick 35,574 within 0.11 seconds. Once saving was overdue, the
same request timed out twice. Releasing the barrier with the peer connected
produced a confirmed receipt and advanced the player to tick 35,574.
Disconnecting the peer before release left the player at 35,432 with no
receipt. A read-only journal check found exactly one admission in the first
case and none in the second. The original runs
logged save lag but lack the timing needed to attribute each timeout to it.
The silent hold dates to `9cf02c32`. The later change `bc5b08ae` bounded
the queue and discarded held requests when their peers disconnected.

**Fixed at command and attachment admission.** The session still answers
existing receipts and read-only queries. Before a fresh write can commit,
it checks the writer's existing overdue status. An overdue write receives
a correlated `SaveBehind` rejection and cannot execute later. The runner
continues pausing autonomous simulation while saving is overdue. There is
no separate queue of commands to manage on recovery or disconnection.

On the saved floor-1 position at tick 35,432 the old server returned an
unknown outcome after ten seconds. The fixed server returned `save_behind`
within 31 ms in both overdue trials. Keeping the writer blocked beyond the
client deadline and then waiting for durability left the player at the
original cell and tick. One fresh northeast move reached tick 35,574. Its
journal contained exactly one admission and one start for that move.
Under normal storage conditions all three original seed-4108 moves
reached their expected next decision on the fixed server.

### A growing command released regions between scheduled releases

Found while timing releases for the asynchronous release design. In a
256-hall streaming corridor at the default radii, with a release period so
long that no release came due, the walk still froze and detached the halls
behind the character on the commands that loaded halls ahead. Residency
planning kept every resident region, but the server applied that plan by
settling the horizon again without them. Rules stayed correct and replay
stayed deterministic, but the lazy release schedule only held for commands
that needed no region, and release work ran on the hot crossing commands.

The transition now settles with the same kept regions as the plan, so a
growing command only adds regions. Settlements inside a command, a wizard
operation's preload and a host handoff, follow the same schedule: they only
grow unless the period is 0, where every settlement releases as before. A
wizard preload test relied on that release, which froze a due actor and so
advanced time before a teleport; under period 0 it still does.
`growing_between_scheduled_releases_keeps_every_resident_region` walks the
corridor out and back under a schedule that never comes due. It failed at
step 0-37 before the fix, when region 1 froze as region 5 loaded.

### A growing transition checked kept regions' pins before their geometry loaded

[Issue #245](https://github.com/Loquoc/thresholds-of-ruin/issues/245). A
Rogue o-matic campaign on seed 71009 stopped at floor 5, tick 136,367, on
its 1,342nd submission, an ordinary southeast move. The debug server's
residency check panicked: the shortcut found no changed pin, but settling
would load regions 28, 30, 34 and 36. Only the player had changed since the
last settlement, moving within region 41. The missing regions were the view
of three monsters in region 32, which was active only because the
transaction kept every resident region.

A growing transition plans with the kept regions, then attaches what the
plan asks for and checks every pin again in the game it leaves. That check
settled only the proposed horizon. An observer in a kept region sees through
the geometry the transition attaches, so its view can grow past what the
plan computed. The check never asked, and residency was marked settled one
step short of every pin holding. The next command that changed no pin then
took the shortcut. Release builds would have left those regions unloaded
until something else made residency grow.

The check now settles the same kept regions as the plan. With that fix the
same campaign ran to its 1,450-action budget without the assertion.
`a_kept_observer_seeing_through_newly_loaded_geometry_settles_what_it_now_sees`
loads the region next to a kept observer whose sight crosses it. It failed
before the fix, which loaded only regions 1 and 2. Proposing the observer's
region loads region 3 as well. A control step that changes no pin still
takes the shortcut, and the shortcut agrees with the full plan.

### A save could not reload after a step whose record detached its actor

Found on the AI step 5 branch while re-anchoring the Rogue fixed-population
walkthrough. On seed 9 the server restarted at a transport checkpoint and
refused its own save with `InvalidArchive` ("Unsupported or inconsistent
game journal") during replay. The rejected record was an AI monster's
ordinary one-step move on floor 2 at tick 15,992, written while the player
revisited floor 1. The same record released floor 2, so the monster was
detached by the time the record was finished.

Recovery requires every immediate (unprepared) start to carry a `Resolved`
end. The live derivation skipped ends for an actor that the record left
detached, because a detached actor's held work resumes when its region
returns. That skip also covered work that had already finished: the
immediate step that started and resolved in the same record. The record was
written without its end, and recovery rejected it. Step 5 didn't change this
code; its home ranges and patrols only made such a step more likely. The
rule dates to the region-keyed intentions of #241.

The derivation, and the independent test oracle that mirrors it, now exempt
an immediate start from the detached skip. Only held work waits for its
region. `immediate_start_resolves_when_its_record_detaches_the_actor` moves an
actor and detaches its region in one record. Before the fix it derived no
end, as the live server wrote. The seed-9 walkthrough then passes its
checkpoint restarts.

### The residency shortcut missed a trapdoor's floor in a newly seen region

Found in the same re-anchoring scan. On seed 8 the debug server's residency
check panicked 12 seconds into the first floor: the shortcut found no
changed pin, but settling would load floor 2 (regions 10 to 18). A teleport
trap kept all of floor 1 loaded but unpinned. When the player's view moved
onto a floor-1 region holding an unopened trapdoor, that region became
pinned, and a pinned region roots its traps' destinations. The shortcut
accepted the pin because the region was already loaded, so it never asked
for the trapdoor's floor. Release builds would have left floor 2 unloaded
until something else made residency grow. This is the same class as
[issue #245](https://github.com/Loquoc/thresholds-of-ruin/issues/245):
the shortcut trusted a region's residency without the regions it implies.

The shortcut now counts a pinned region as resident only when every region
its traps need is loaded too. The rule is shared with the closure through
one `trap_destination` helper.
`a_view_reaching_a_loaded_only_trapdoor_region_may_grow_residency` keeps an
observer's next regions active and loaded, then moves it so that its view
reaches the trapdoor's region. Before the fix the full settle needed the
trapdoor's region 13 while the shortcut reported nothing to grow. The seed-8
walkthrough then runs without the assertion.

### Two trapdoors that share a landing cannot both open

**Fixed.** Seed 110052 of the `rogue` scenario, floor 25: a step east from the corner of a dark room was accepted
and then failed, every time, at the same tick. The player was shown an open square, no obstacle, no message and no
failure reason. A bot that kept choosing the step spent 30,337 actions there. Two of 9,791 recorded games stopped
this way, both on this floor.

The square, `(11, 1)` in region 218, holds a closed, undiscovered trapdoor. A second trapdoor in the same region,
at `(10, 2)`, had already opened. Both name `trapdoor_landing_0` in region 227.
`place_hidden_traps` in `crates/server/src/generation_features.rs` numbers a region's traps with
`ordinal % landing_slots`. The scenario allows ten traps and sets `landing_slots = 2`, so the third trap in a room
reuses the first one's landing. Opening the first trapdoor joins the landing's ceiling to it.
`World::open_trapdoor` then refuses the second with `DuplicateExit`, the trap contact turns that into
`InvalidLocation`, and the whole step is undone. The square acts as an invisible wall for the rest of the game.

A ceiling square joins one opening to one floor above, so the two openings really did overlap. A trapdoor whose
landing is taken now opens over the nearest free square of the same room, away from doorways, stairs and traps.
Both openings stay ordinary two-way ones. The choice draws no random numbers, and generated floors are unchanged.
A recorded failure of the old step still fails when it is replayed.

On a copy of a save made by the old server just after the failed step, the old server refused the step again at the
same tick. The new server opened the save, dropped the player to the floor below, saved, and reopened there. The
regressions are `a_second_trapdoor_lands_beside_a_landing_that_is_taken`,
`an_alternative_landing_stays_in_the_room_and_off_traps`, `a_trapdoor_stays_shut_when_no_landing_is_left` and
`two_trapdoors_naming_one_landing_both_drop_the_player`.

**Bot workaround, kept for other causes:** the bot treats a step that was admitted and then failed in no time as a refused step, and goes
round the square. The same game then retrieves the Amulet and wins. The regression is
`test_an_admitted_step_that_fails_in_no_time_is_not_repeated_forever`.

### A teleport scroll, wand or ring did nothing when part of the floor was not loaded

On a generated floor a finished teleportation scroll could be spent without moving
the reader or saying why. In 480 Rogue-o-matic games (seeds 108001 to 108120, 109001 to 109120, 110001 to 110120
and 111001 to 111120) this happened to 10 of the 48 emergency readings that were completed. Three of those ten players
died within 2,000 ticks, against one of the 38 who were moved. Seed 110061 shows it on floor 10 at tick 429,527. In
Rogue 5.4 the scroll always moves the reader.

`random_relocation_candidates_in` offers no landing at all unless every region of the floor is loaded. A teleport trap
and a stealing nymph load the whole floor first. A scroll did so only on an authored level, and a wand of teleport away
never did. Large floors keep only the regions near the player loaded, so the effect found no landing. The ring of
teleportation had the same defect.

**Fixed for new Rogue and tutorial games.** The ruleset constant `random_teleport_loads_floor` makes a scroll or wand load
the affected floor while the action is prepared, and keeps the floor loaded around anyone wearing the ring. The
[item reference](../reference/magic-items.md) describes it. Existing saves pin their rules, so they replay as before and
still have the defect. The other scenarios leave it off. The regressions in `theft_residency_tests.rs` use a five-region
floor whose last region is not loaded. Each of the three items moves someone with the constant and nobody without it.

### See invisible never revealed a phantom in Rogue

**Fixed for every scenario, as the maintainer decided.** A potion or ring of see invisible revealed an invisible creature
only on a lit square. In the dark, a neighbor stayed an unnamed body, while an ordinary monster there was named. A test
fixed this rule on purpose.

Rogue's phantoms live on floors 15 to 24. The scenario's `darkness_roll = 10` makes every room dark from floor 11, so unless
the player lit the room, the potion and ring did nothing against the only monster that is naturally invisible. In 960
recorded bot games, players drank the potion against an unseen attacker five times and at least two met one with the ring
on. None saw a phantom.

Someone who can see invisible now perceives an invisible creature wherever they would perceive an ordinary one, by any sense:
light, awareness of the next square, or their Awareness range in the dark or while blind. Abilities that need sight still
need light, and a staircase's far landing still reveals nothing. `see_invisible_identifies_a_neighbor_without_light_but_does_not_license_sight`
and `see_invisible_perceives_exactly_where_an_ordinary_creature_would_be` cover the rule, and a live test puts the ring on in
a dark room beside a phantom. See [perception](../architecture/perception.md#ambient-illumination-and-local-awareness).

The save format and ruleset name are unchanged, so existing saves still load. A save whose last moves put a player with see
invisible beside an unseen creature in the dark could replay differently and be refused.

## Investigated reports

### Starting and found arrows stay separate

**Fixed on the item refactoring branch.** On desktop ASCII build `81efdad74443`, Rogue seed 42, the player
carried 26 starting arrows. The 11 and 14 found arrows combined. After
identification at entry 5814, dropping and taking the 25 at entries 5820
and 5822 kept them separate from the 26. The report is at tick 212210.
Both stacks were uncursed with zero hit and damage bonuses. The saved
equipment facts match. The two specifications differ in archetype and
equipment generation policy, both included in that build’s physical stack key.

The [item refactoring milestone](../plans/item-generation.md) separates
creation inputs from the resolved stack key. The simulation regression
repeats identification, drop and pickup and gets 51 under the carried ID.
The process regression exercises three equally unexamined stacks through
the real client and server. Matching units merge without revealing bonuses,
while mismatched knowledge keeps the stacks separate. The original desktop
save remains tied to its original build.

### A purchase's resolution seemed to precede its changed observation

In two loaded full process runs on the structured identity branch, a vampire
process test read a settled frame after a first Warrior or Mage purchase and
found the purchased ability missing from `own_stats`. Seen in
`test_actual_warrior_and_mage_start_with_exact_vampire_owned_signature`
(Mage, seed 42) and
`test_signature_miss_and_drain_keep_exact_deficit_and_injury_after_source_free_restart`
(Warrior, seed 2). Each passed when rerun alone.

The server follows the [protocol](../reference/protocol.md): every recorded
purchase sent an `outcome` update with `visual_changed` before its `resolved`
intention update, and the client then fetched the new picture as an
`observation_delta`. A Service test now pins that order. The test's settle
helper accepted the first ready frame without intentions and ignored the
pending visual work, so it read the old picture when it ran between the
outcome and its picture. The helper now waits for that picture. No server
change was needed.

### A held adventurer's melee failed after a flytrap Clutch

The Rogue tuning notes recorded that an adventurer's AI basic melee against
an adjacent venus flytrap failed execution with `InvalidPlan` when the
flytrap's Clutch resolved first in the same turn, and that the rollback made
the same choice repeat. The encounter study's arena counts such a failure as
a lost turn, so that defect never rejected a study encounter.

**This no longer reproduces.** On December 13, 2026, the study's own flytrap
packages ran under `tor-arena --all-ai --timeline`, forward and mirrored:

- seeds 0–999 on `2f3e4536`, which journals each AI turn as one record:
  2,000 encounters, no failed AI turn;
- seeds 0–39 on `2e852ea`, before that change: 80 encounters, none.

Seeds 0–49 gave identical counts on both builds. Across those 100 encounters,
the adventurer took 194 turns in which a Clutch resolved before its own
action. 118 of those Clutches applied a hold, and every one of the 194 turns
went on to start the basic melee. The fix predates the repository's imported
history, so its commit cannot be identified.
`test_rogue_encounter_study.EncounterProcess.test_a_held_adventurer_attacks_after_the_clutch_resolves_first`
pins this boundary: over seeds 0–3 in both orientations, it requires a turn
in which a held adventurer attacks after the Clutch and no failed AI turn.
The arena's lost-turn rule remains as general protection.

### Concurrent Rogue campaigns lost their local connections

On Windows on December 7, 2026, local bot clients on several independent
seeds reported `UnknownOutcome` while refreshing an observation. Subsequent
server starts exceeded the cohort runner's 15-second listener deadline.
One new process began loading its scenario at 08:40:10 local time and
finished that stage 905 seconds later. Windows recorded entry into Modern
Standby at 08:40:11 and exit at 08:55:12, followed immediately by another
standby interval lasting an hour. The first interval accounts for the
startup timing gap. The client errors alone cannot identify the state of
each interrupted campaign.

These runs are excluded from victory and defeat counts. On the same host
after waking, a fresh seed 5101 server reached its listener in 13.8 seconds
and accepted ordinary actions. For the repeat study, the campaigns run
serially with a temporary Windows system-awake request scoped to the jobs.
An endpoint that still stalls while the host is awake needs its own trace.

### Seed 43 close deadline with six entries pending

**The requested entries reached disk in both original seed-43 runs.** A
read-only reopen of the default-deadline database found contiguous journal
sequences 0 through 6. The 45-second server-deadline trial contained 0
through 8. Both databases passed SQLite integrity checking. The historical
server reopened a private copy of each.

On the retained historical binary and stair-blocker fixture, stop the
seed-43 run after checking that Dislocating Strike moved the opponent.
A fresh run closed successfully with sequence 6 visible by 0.19 seconds.
Arming the server's test writer barrier before the first action reproduced
the original close error (saved through 0, needs 6). Holding the barrier
for 12 seconds, then releasing it, made sequence 6 visible in a new SQLite
connection within 80 ms. These are single-run timings.

The server's default explicit-save reply budget is five seconds. Expiry
reports the backlog and leaves the save queued. The native bot client
allows ten seconds for close, explaining why a 45-second server budget can
surface a client timeout first. The historical databases settle the
durability question. The original runs lack writer-stage timings, so the
specific reason for their delay under build load remains unknown.
[Original close observations](rogue-o-matic-findings.md#save-lag-at-close)

### A dropped scare-monster scroll does not stop melee attacks

**Fixed for new games.** The Rogue scenario's dropped scroll kept other factions from entering
its square, but an adjacent monster still attacked someone standing on it. In Rogue 5.4 the
same check that keeps a monster off the square also prevents the attack: `chase()` in `chase.c` skips
a square holding the scroll, and `do_chase()` attacks only when `chase()` has chosen the player's
square. `rndmove()` applies the check to confused monsters and bats. Dragon fire is decided before
the check, so it still reaches the player.

Two other differences come from the same item rule. The original has no time limit, where ours lapses
after 10,000 ticks, and a scroll that has never been picked up also bars its square there but not here.
The rule arrived in `8163a53d`, which meant to move the scenario closer to 5.4.4, and
[the player guide](../play/rogue-mechanics.md#monster-control-scrolls) describes it. The time limit and
the rule for found scrolls stay as they are.

An item can now set `drop_ward_bars_melee`, and Rogue's scroll does. Anyone the ward keeps out then
cannot strike whoever stands in the square. The rule is part of the item, so a game saved before the
change keeps the old rule and its recorded blows still replay. The regressions are
`a_melee_ward_protects_whoever_stands_on_it_until_it_expires` and two process tests in
`test_living_dungeon_control_process.py`, with and without the setting.

The Rogue-o-matic had been changed to drop the scroll and step past it. It now stands on it again.
[Recorded games](rogue-o-matic-findings.md#escapes-that-came-too-late)

## Verified historical fixes

### Seed 49 queues an ordinary move on the amulet return

**The eastward move reproduced the duplicate event receipt defect.**
On a copy of the floor-6 return save at revision `b28c8e90`, the engine
selected player 1 at tick 1,168,384 and durable sequence 68,873. The
simulation completed Move East. Before publication, the server tried to
seal participant receipts and found that receipt index 0 for player 1
already existed. It returned `InvalidArchive` and left the move queued.
Cancelling and immediately resubmitting reproduced the error. Waiting
before moving changed the outcome, as reported in the original campaign.

Applying the receipt-order fix to the matching historical engine allowed
the original admission (intention 34,420) to commit on a fresh save copy.
The character crossed the region boundary from (25, 3, 0) in region 52
to (0, 3, 0) in region 53. After flushing and reopening the copy,
the player observation matched and the durable sequence was 68,874 at
tick 1,168,800. Main already seals participant receipts before adding
observer receipts on this path.
[Campaign observations](rogue-o-matic-findings.md#current-main-reconciliation)

### Duplicate event receipts stalled a wand, descent and scroll read

**Fix verified on matching format-37 saves.** Replays for seeds 47
(teleport-away wand), 49 (floor-11 descent) and 42 (scroll read) traced
three superficially different stalls to the same event-history check.
Sealing participant receipts before recording the observer event allowed
the original actions to resolve. Reopening the scroll save confirmed a
single execution of the original admission. The independent floor-6 replay
above confirms the same defect on an ordinary region-crossing move.
[Replay evidence and regression coverage](rogue-o-matic-findings.md#replaying-the-stalled-campaigns)
