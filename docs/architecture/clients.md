# Disclosed-state clients and narrative presentation

`tor-client-common` owns the shared connection and validated disclosed state.
Text, native ASCII and headless clients depend on that boundary, not world or
simulation crates. The backend owns rules, perception, actor knowledge and
semantic events; clients turn those facts into commands and presentation.
They do not simulate hidden outcomes or reconstruct private topology.

Player syntax belongs to [text](../play/text.md) and [ASCII](../play/ascii.md).
Wire ordering, limits, target references and delta formats belong to
[protocol](../reference/protocol.md). This page describes client responsibilities
and the presentation invariants needed when extending them.

## Gameplay input and display versions

Clients construct `Act`, `ResumeIntention` and `CancelIntention` with the current
branch and `InputContext`, without `expected_revision`. Observation revisions
still identify displayed state and delta bases; they are not gameplay admission
versions. A display-only update must not cause a local rejection or a retry of an
otherwise unchanged request. Queries, previews, inspection, travel and wizard
operations keep their applicable display-revision checks.

The public input-context shape remains stream, epoch and `readiness_revision`.
The server folds private registered-actor operand, disclosed-intention and control
generations into that readiness counter. An origin change followed by a return,
or loss followed by reacquisition of control, cannot make an old input current
again. Clients capture the context once when constructing the request and never
restamp queued input or retries. An authorized exact retry resolves its original
receipt before fresh-input checks; it does not admit the action twice.

The server still validates the current target, cost, permissions and execution
conditions. Already admitted work was not automatically cancelled by display
updates and remains subject to its existing lifecycle safeguards. Its frozen
operands prevent silent substitution of a different target or interaction.
Display progress used to settle a turn is distinct from authority to submit the
next command: consume the ordered readiness boundary before building that command.

## Private advancement page lifecycle

The shared `AdvancementPages` reducer separates a pending query from a displayed
page. A pending query remains valid if actor, branch, input context (including
stream/reset/readiness), picture snapshot and picture revision are unchanged,
and the reply cursor either matches exactly or has a strictly larger sequence
with a nondecreasing tick. An ordered outcome can therefore precede the reply
without replacing the query's picture. Request ID, query, revision, page basis,
section totals and frame bounds still have to match.

This does not relax `Connection`'s requirement that the reply describe its complete
**current** context. Nor does it keep an already displayed page fresh after cursor
progress: displayed-page freshness still requires exact `ReplyContext` equality
and no explicit invalidation. A valid correlated reply installs the page at the
new current context. Losing control clears private pages; changed picture or
input authority cancels incompatible pending work. A current page is not itself
permission to admit a paid action.

The exact-supply chooser overlays a retained page rather than replacing it.
`shows_supplies` distinguishes that display mode so a renderer cannot accidentally
expose the underlying catalog as the active supply choices. See the
[wire integration sequence](../reference/protocol-lifecycle.md#in-flight-advancement-replies),
[shared reducer](../../crates/client-common/src/advancement.rs) and
[advancement controls](../play/advancement.md).

## Sprite client

The [sprite client](../../crates/client-sprite/README.md) uses the
renderer-independent model in `tor-client-3d-model`. Its workspace compiles
the same graphical network worker, scenario installer and local host as the
3D application. The worker identifies the connecting client by its Cargo
package name without the common prefix. The application renders in software
using Winit and Softbuffer on desktop and Android.

Both graphical clients wait for a durable save when the player leaves.
A save can get a final `save_behind` reply while the writer still has its
work queued. Only that matching reply lets the worker request a fresh save
barrier. The original 30-second deadline still applies. A later acknowledgement
covers the earlier play. Silence, transport errors and failed writes never
cause an automatic retry. Spectators disconnect without requesting a save.

An unsolicited storage warning has its own presentation event. It can
appear between turns or while choosing ammunition. For an action or a
journey, only a matching rejection on the current attachment lets the
compositor identify a turn that saving prevented from starting. Sprites
clears follow-up actions on refusal and preserves the quiver. Neither the
warning nor its wording can release input or retry a command. If the
server asks the player to act with the same admission still queued, the
worker can distinguish a deferred turn from a warning. In 3D an active
pursuit records background warnings in the log. A refusal stops the pursuit.

Each hit target belongs to a presented frame. The window discards pending
presses on a state change and sends selections with the context of the
displayed picture. The shared worker checks that context again before
submission. Inspection, camera motion and zoom consume no game time.
Tile selection starts from the disclosed column at the observer's feet
and uses a visible supporting surface when available. The art layer resolves
exposed faces, mixtures, palette-approved bodies and item finishes. A
remembered floor can be a journey destination but carries no live handles.

The action compositor supplies tick ranges and new strike markers. The
sprite renderer plays a bounded group of simultaneous actions, holding the
next picture during each group. A step can arrive before its picture.
The renderer samples each leg against the retained picture and records
the distance already shown for each visible actor. The same sample
moves the figure, scrolling field, focal light and small map. When a
later observation arrives, the renderer subtracts the displacement it
already covers. This keeps a corner in the path even if several steps
arrive together. Unseen endpoints never establish a path. When light
changes, only the amount of shade can carry over between aligned columns.
The field, map and inspection also drop a creature as soon as a disclosed
step takes it out of sight, even if the retained picture still contains it.

The sprite client's private host requests an ordinary observation for the
controller after each committed travel step, before publishing its travel
status. During active travel the paired connection waits for that picture.
A second automatic query could otherwise replace the context of a pickup
at arrival. Explicit requests and the final check for a current picture
still work. The server can use the picture it just sent for the immediate
hazard check. It checks again after processing other requests, before
admitting another step. The normal server and spectators keep their
existing cadence.

On an existing server, several steps may arrive between pictures. When
the sight windows are disjoint, the renderer can align a new live landmark
with the previous map in the same stream, branch and character. Repeated
keys cannot anchor the walk and conflicting translations reset it. Light
follows the camera over known terrain while waiting for new sight. This
does not disclose a new cell, a live item or an interaction target. The
last stride is held until its landing has actually been drawn.

On the field and map, loading more terrain can preserve controls from
the presented frame if the selected character, turn, permissions and
live picture are unchanged. New remembered squares become targets only
after drawing. A release must still match the original press. A background
training or detection update only resets the panel it belongs to.

For a plain walk, the game remembers the chosen destination and the
preceding journey. When input returns it can explain a new stop at the
matching destination, even if the last line of narration describes
something else. An old report, a different character or a previous
branch cannot explain the current walk. Explicit pickups keep their own
cancellation and arrival checks.

A later revision may add a blow without repeating the previous ones. Input can suggest a stance, but the animation starts only on observed
work or results. Both arrow targeting modes wait for the turn to settle.
The worker translates older missile points into each new frame by unique
disclosed keys. Missing, ambiguous and rotated points split segments and
leave gaps in the flight. A reset, branch change or loss of map alignment
clears the old motion. A delayed reply leaves the original action pending.
The controls show readiness. Both graphical clients exclude pacing by its
narration topic, which keeps the action result visible.

When a creature stands over equipment, the creature is the primary target.
A body with several cells occupies one sprite in each drawn column. For the
top sprite, inspection starts at its disclosed cell nearest the player's
floor. Items under it are visible in a read-only detail page. The player
can also inspect another height. When more than one hostile body is
nearby, the attack button offers directions and injuries. A selection
retains the target identity and position until dispatch. For aimed actions
on a crowded square, the player chooses a height from the eligible bodies.
The choice preserves the weapon and ammunition or selected skill. Actor
targets use their identity. Projectiles use the offset to the selected cell.

A hostile tap with an equipped launcher uses Launch. The sprite client
follows the accepted source and ammunition pages, keeping an explicit
quiver by carried item identity. A unique stack needs no prompt. A shot
requires the original hostile at the selected cell and current range.
Cancelling the picker or losing the target never advances toward it.
A separate weapon choice rotates only after a fresh picture confirms
the result. Both preferences are local to the controlled character.

A distant pickup remembers one item and one destination. The worker
checks for danger before combining updates. Only a clean arrival for that
journey can initiate a pickup, after a fresh picture confirms the item is
still reachable underfoot. A late picture keeps that one plan pending
within the existing query deadline. A delayed view after an ordinary step
also keeps movement locked. The worker waits for the original observation
so a repeated tap cannot move the character again from an unseen location.
Map travel never queues a follow-up pickup.

The controller's optional auto-pickup settings can collect items on landing.
The client recognizes that result even when a stack merges. Only a matching
reply confirms the live settings. Changing controller clears them.

Echoes from other planes are a separate read-only layer. They supply no
map cells, collisions, aim targets or journeys. Cursor movement in the
field keeps the selected tile clear of the controls. Confirmation requires
a visible tile on the last presented screen.

The map distinguishes known drops, low ceilings and ledges. A goal marker
requires a unique disclosed key and location on the current floor. Shortcuts
resolve current item or skill identities each time. A short rest sends one
wait at a time and rechecks the latest picture before another. A weapon change
uses the graphical model's pending swap and waits for a new ready view before
equipping the replacement. The two actions spend game time independently.

A pile selection preserves order and quantities across pages. A changed
picture discards the selection. Supply choices and training previews are
also local until explicitly confirmed. A journal draft keeps its opening
snapshot, so a note can still refer to the moment the player chose to
record. The editor produces private notes. Place names follow the game's
shared visibility rules.

The optional character choice is stored in the local launch sidecar.
Older sidecars that omit it keep the default. It is not part of the save
database. The native roster test checks both selectable characters against
the bundled adventure manifests.

The graphical clients share chart validation and transport. Each projects
the validated data for its own display. Sprites group marks by component
and elevation on separate journal pages, with no board actions. Wall
orientations share one legend entry within each layer. The 3D
client retains its numbered text choices.

## Independently maintained 3D prototype

The optional [3D client](../../crates/client-3d/README.md) also consumes
`tor-client-common` and `tor-protocol`. Its separate Cargo workspace and lockfile
keep Bevy outside the core workspace. The renderer-free `tor-client-3d-model`
crate projects disclosed state and validates input policy; the window crate owns
procedural meshes, animation, camera, UI and process/connection lifetime.

The client retains prototype gameplay scope, but already has a framed status HUD,
filtered inventory, anatomy-driven equipment view, shared live portrait,
character/advancement choices, and a combined map/journal with places and notes.
It does not promise the Text or ASCII clients' complete screen/action set or a
finished interface redesign. The [3D controls and limits](../../crates/client-3d/README.md#controls)
remain canonical rather than duplicating their bindings here.

A private launch owns one server,
uses fresh independent owner/spectator credentials and reserves a new save
directory. External connections retain external server ownership. Clean exit
waits for the shared connection's save barrier, and failures remain observable.

Inputs retain the reply context of the displayed view. Bounded ordered queues
admit one command at a time, while stream/branch changes clear local intentions
and transient scene state. An aligned render chart derives only from disclosed
cell keys; it resets when those keys cannot establish a consistent translation.
The network worker sends a typed `AdvancementView` containing bounded pages,
confirmation and supply-display mode. Graphical options derive from those records,
not parsed prose. Choosing a card requests a preview; a separate confirmation
rechecks exact page/proposal and current action readiness through the shared
reducer. Stale, unowned or unsynchronized pages cannot dispatch choices.
Inventory filtering, equipment comparison and portrait rotation remain local.
Map selection likewise remains local until explicit confirmation sends the exact
disclosed destination key under its unchanged context; the server still owns
routing and interruption policy.

Live startup uses a separate software-rendered splash before private-server launch
and graphics initialization, handing off after the first prepared scene frames. Progress
counts completed milestones, not estimated time or every unfinished model.
Live creature and found-corpse geometry prepares asynchronously with one active
job at a time. A selectable egg-shaped stand-in keeps the scene interactive;
completed rigs replace only the matching current stand-in without waiting for
another observation. Results for disappeared/replaced appearances are discarded.
Failures retain the stand-in and report an error. Offline review/model workloads
retain synchronous construction for deterministic evidence. Frame timing waits
for finished models and settling; pending or failed models do not qualify a
finished-model crowd measurement. None of these mechanisms establishes a frame-rate
target by itself.

The live portrait shares the current actor's rig/mesh handles, including model
replacement, through a bounded offscreen target. Its camera is inactive when
closed and separate from exploration picking, follow/cutaway and frame-count
camera authority. See [3D implementation](../../crates/client-3d/README.md#how-it-works),
[model loading](../../crates/client-3d/src/creatures/loading.rs),
[typed advancement](../../crates/client-3d/model/src/advancement.rs) and
[map dispatch](../../crates/client-3d/model/src/map.rs).

Mesh recipes resolve palette-approved dotted assets through supported parents.
Unknown creatures use a visible neutral marker; items fall back to their disclosed
class, with a neutral marker for miscellaneous objects. Display text never
selects anatomy. Shared opaque appearance seeds drive per-individual variation,
and typed corpse metadata preserves the creature's recipe and seed. The live
observer uses the same rule; bestiary appearance controls are offline previews.

The server discloses a required `lit` boolean for every current cell. Visibility
alone never supplies lighting: dark body awareness is rendered as muted unlit
geometry, with decorative point lights and emissive materials suppressed.
Remembered cells stay dim. Shared automatic map hydration restores only read-only
terrain appearances; it never creates live actor, item or door targets. Map pages
refresh the scene even when the live observation revision is unchanged.
Lit cells retain artistic fill, palette tinting and procedural decoration.

The [independent verification procedure](../development/testing.md#independent-3d-client)
covers this workspace explicitly. Core development does not build it, run its
checks or require a matching 3D update. A backend change can therefore require a
later 3D maintenance update before this optional client works with it again.

## Validated state and four kinds of memory

Shared state validates ordering, stream context, exact delta bases, disclosure
and history consistency before mutation. Invalid updates change neither state
nor narration. Shared immutable current views can be retained without later
updates mutating their bases. Connection resynchronization uses explicit snapshot
boundaries; it is not permission to skip an intermediate update and continue with
an invented base.

Keep these memories distinct:

1. **Authoritative character knowledge:** backend navigation, item knowledge,
   learned place names and last-seen map appearances. These survive disconnect
   and restart and rewind with the selected game boundary.
2. **Received appearance cache:** bounded value-only cells keyed by opaque
   identity. Hidden changes never refresh them. Local sighting diagnostics are
   optional when a fresh client receives older persisted knowledge.
3. **Aligned presentation chart:** bounded coordinate occurrences referencing
   those appearances. One physical key may have several witnessed offsets.
4. **Text conversation/presentation state:** pronouns, clarification, pending
   command chains, unhinted place identity and visited-description detail. It
   remains local to the client rather than durable game state.

### Aligning and hydrating map memory

[`map_memory.rs`](../../crates/client-common/src/map_memory.rs) aligns successive
views only when unique shared keys imply one translation. Without that proof,
[`map_hydration.rs`](../../crates/client-common/src/map_hydration.rs) obtains a
bounded server projection of saved witnessed geometry. Neither owner invents
hidden topology. Repeated physical keys share an appearance while retaining
separate projected occurrences; conflicting payloads for one key are rejected.

All six normal height planes fit the 63-by-33 footprint (12,474 positions).
Appearance storage and a single staging transfer also have independent byte
limits. Pages bind actor, branch, stream, observation and window; no partial or
stale assembly replaces the chart. A new observation cancels pending assembly,
while current disclosure and ordinary input remain usable. New clients and
unaligned or uncovered windows hydrate automatically, without a redraw loop.

Certified coverage is one exact rectangle, translated and clipped with the
viewport only when shared unique anchors include two independent vectors and
all agree on the translation. Sparse, collinear or conflicting anchors require
a full refresh; they cannot certify an unchanged orientation. The existing
appearance alignment remains conservative where full coverage cannot be proved.
After a trusted move, hydration expands coverage one entire adjacent face at a
time, in x/y/z order. Later faces include already filled corners. Each completed
region replaces only that region's appearances, preserving the rest of the chart;
empty certified regions remove old placements there. Unfinished, cancelled or
limited regions never extend coverage. Complete ambiguous projections retain
their certified cells and their ambiguity indicator.

Page, cell and response-byte limits apply cumulatively across regions of one
observation base, including completed regions before an interrupted transfer.
Before each request, the client reserves maximum reply-byte headroom and the
possible remaining page cells. Exhaustion stops optional acquisition without
disconnecting live gameplay or discarding committed regions. Repeated physical
keys across completed regions at the same base must agree on appearance;
conflicts cannot rewrite a previously committed region.
New observations cancel staging and begin a new bounded acquisition budget;
this is not a lifetime traffic cap. Initial or unalignable views still request
the full viewport and can be interrupted by movement. Failed regions do not
retry in a redraw loop. Native presentation handoffs contain the full committed
positioned chart and its exact partial coverage, even before the whole viewport
is complete; transfer staging is never a presentation snapshot. These native
handoffs occur on terminal map replies. A local pre-request budget refusal can
therefore leave the presentation model's diagnostic failure flag unchanged;
its partial coverage remains accurate, and ASCII neither displays nor uses that
flag. The transport/headless model reports the refusal directly.

Current cells win over stale appearances, including observed empty item lists.
Creatures never persist as map ghosts. Remembered doors and items contain
appearance values only, so Text and ASCII cannot turn old targets into actions.
Branch changes clear client knowledge before the new boundary is hydrated;
normal saves retain the server-owned knowledge rather than the client cache.

## Text parsing and resolution

The deterministic pipeline is:

`line → parse → resolve → plan → execute → chronicle → compose → prompt`

- [`parser/token.rs`](../../crates/client-text/src/parser/token.rs) tokenizes
  words, numbers, punctuation and quoted literals. Directions are parsed from
  words; there is no separate direction token variant. Words are normalized to
  lowercase while quoted literals retain their content; an apostrophe inside a
  word belongs to it. Sentence boundaries include `.`, `;`, `!`, `?`, `then` and
  `and then`. The engine also splits at a comma or `and` where a new command
  begins, so `take the token and the tablet` stays one command.
- [`parser/idiom.rs`](../../crates/client-text/src/parser/idiom.rs) runs first on
  each sentence. `normalize` expands contractions, drops possessive endings and
  politeness, and sets aside trailing modifiers, recording `again` and
  `until it dies` as modifiers. `read` matches a table of word patterns (literals,
  alternatives, optional words, one slot) and turns idioms into commands the
  grammar knows or into questions about the game (`exits`, `where am i`,
  `what now`, yes and no). The longest literal match wins; new phrasings are
  table rows. Granted abilities are matched before idioms, also by a unique
  first-words prefix; a technique not learned or a form not known is a refusal.
- `parser::lexicon` and `parser::grammar` recognize verb aliases and intransitive,
  directional, transitive, prepositional and multi-object syntax. Multiword verbs
  take precedence. Recognition is broader than implemented effects.
- [`parser/noun_phrase.rs`](../../crates/client-text/src/parser/noun_phrase.rs)
  retains head/adjectives, determiner, quantity, ordinal, pronoun, `all` and
  exclusions. Parsing stops before binding these phrases to game objects.
- `engine::scene` builds referents from the current disclosed view.
  `engine::resolve` binds noun phrases; `engine::verbs` gives supported verbs
  meanings; `engine::turn` executes their goals.

Bearings use the observer frame, with diagonal sectors spanning ratios from
1:2 to 2:1. The scene has item, figure, door, surface, place and way referents. Equivalent
items with the same disclosed identity/appearance and holder form countable
groups. A multi-cell actor is one figure, and the observer is the `me` referent,
never a second person in the room. Repeated door/body occurrences do not create
extra objects. Surfaces use seen material cells only.

Every meaningful word must match. Head nouns also answer to ordinary English
synonyms, to the head of a compound word (`sword` in greatsword) and to nouns for
the item's disclosed class; the client holds no scenario's vocabulary. The scene
also has feature referents for the place's ways, the disclosed exit and the dark it
fades into.
Verb domains narrow before ambiguity: take prefers ground items, drop carried
items, attack figures and open doors. Indistinguishable items in the same
situation do not force clarification; objects in different locations can remain
distinct choices. `all` and exclusions expand within the verb's domain.
Pronouns update from both player references and narration. A plain `all` for
pickup is limited to the place and its edge and skips the classes the player's
client setting names (corpses by default); what it skips is told, and naming a
thing always reaches it.

A clarification saves the command and the remainder of its chain. A number,
ordinal or identifying phrase selects a candidate; a new command abandons the
question. The same pending-question state holds a command missing its object
(answered by naming something in view, which completes `before answer after`),
a thing named alone (answered by a verb), and yes-or-no confirmations. The
engine remembers the last acting sentence, so a bare verb with `again` repeats
it on the same target, and keeps a breadcrumb trail of places entered for
`back` and `flee`. Clarification, examination and refusals do not consume simulation time.
A recognized unsupported verb resolves its object before refusing the operation;
it never narrates an effect that the backend lacks.

### Goals, admission and turn completion

Verbs are not backend actions. `take` may approach then pick up; `open` may
approach then manipulate; ordinary `attack` may approach then use basic melee.
`fight` runs ordinary attack goals in turn, reading the server's updates between
rounds as the prompt does, and stops when the target falls or leaves, someone new
appears, the character falls to a quarter of their HP, or the target can't be
caught. Caution checks every disclosed transition before another round, including
inter-round updates. Waiting for another actor, replacement snapshots and control
loss stop the current plan immediately; a bounded drain cannot turn silence into
input permission. A current scoped execution refusal is shown with its server
reason and stops the chain while preserving the disclosed queued intention and
its cancellation permissions; it is not a completed or cancelled lifecycle.
`follow` repeats approach goals and stops its remaining chain
if its bounded pursuit ends without reaching the figure. A newcomer or any
observed wound also stops following before another approach, even when a later
queued observation hides the newcomer or restores the HP. Wearing, wielding, drinking or eating
something on the ground of the class the verb is for takes it first, then reads
the sentence again against the new view.
Equipment/removal/drinking use the common item action builder. Granted techniques
use the disclosed ability builder and act from the current position, without an
implicit approach. `wait` can continue saved recovery rather than create a new
wait action. Diagnostic `--script` bypasses adventure planning and retains
immediate one-cell/interaction semantics.

`engine::turn` decides each step from the view then in hand. It rechecks target
presence, reach, state, control and readiness before submitting. Travel is never
asked to attack. Arrival does not authorize a follow-up if a previously unseen
actor appeared, including on the destination step. An approach blocked because
the target stepped into valid melee reach may still proceed to the attack after
current validation.

The async `Link` boundary wraps the real common connection; tests provide scripted
links whose observations pass through the real client state. Acknowledgement
means admission, not execution. The turn reader associates the receipt with
intention failures/cancellations and consumes readiness permissions as well as
observations. An ordinary action settles after acknowledgement, character
readiness, its stopped execution lifecycle and that lifecycle's later permission
envelope (or terminal run). It does not require a newer picture revision: ordered
outcomes carry current owner status, and a same-tick action can complete without
another picture. Permissions allowing admission during timed preparation do not
by themselves settle the still-running intention.
The settled execution boundary remains valid if recovery becomes ready afterward
without changing permissions. A journey also requires its own terminal travel phase. This
prevents a prompt from authorizing the next request between an observation and
its later readiness update. Advancement confirmations and other admitted tool
requests in both text modes wait for their exact intention to leave the queue
and for the following permission update before returning a prompt. Timed work
may still be preparing then; in the adventure interface an explicit server wait
for another player can return control with the intention still queued.
Immediate query/session replies
keep their acknowledgement boundary.

A refusal, failed recheck, interruption, clarification, control loss, terminal
run or replacement snapshot stops the chain. A server `waiting` response for
someone other than this player ends the current passage and stops remaining goal
steps and chained commands. Only observed effects are narrated; retained paid work
is not described as completed. An already disclosed journey ending still supplies
its interruption or arrival-caution narrative, but cannot authorize another leg,
pickup, door action or attack while play waits for someone else.
If no effects were observed, the passage explains
whether another character must act, needs a controller, or play has stopped.
Subsequent activity is narrated between turns. A ten-second silent-answer guard is a
fallback, not a scheduling clock. Before acknowledgement, while an admitted
action or tool request still lacks its execution/permission boundary, or when
an ended journey lacks its final permissions, it reports an uncertain outcome and tells the player to inspect history after reconnecting.
A known failed action with missing permissions reports that failure and requires
reconnection instead of offering stale input authority. It never retries a request
automatically. Other acknowledged turn waits can
end on silence without inventing completion effects.

Between-turn observations are gathered after 150 ms of quiet and composed above
a fresh prompt. Presentation pacing changes when already committed activity is
shown, not when the simulation acts. Neither pending text chains nor approach
follow-ups resume after client restart.

The settlement rules above are shared. `tor_client_common::compositor::SettleBoundary`
is a synchronous decision over messages the connection has already applied;
the text turn loop only sends, waits, records and asks it whether the request
has settled.

### Shared beat composition

[`compositor`](../../crates/client-common/src/compositor/mod.rs) distinguishes a
*settle* (one server input wait for one request) from a *beat*: what a client
presents as one unit. A beat can span many settles, including actions the
client supplies itself.

- **Timeline:** `Timeline` records each disclosed actor span in ticks: steps,
  wind-ups, follow-throughs, item handling, and the observer's own steps and
  work. It also records strike marks, effect flights (segments are never
  joined) and hit, miss and death reactions linked to a same-tick flight. Each
  record keeps the observation frame of the update that disclosed it.
- **Span ends:** another actor's span ends where its next disclosed activity
  starts, or at its death, and is otherwise open; a renderer caps an open span
  from what it has watched, never the timeline. The observer's own span ends at
  the recovery its status facts report.
- **Beat ends:** `Compositor` ends a beat when the client's plan ends, when the
  client's `BeatPolicy` interrupts on authoritative facts (`Caution` stops for
  a newcomer or a wound), or when a decision is required: another player's
  turn, lost control, a decision travel phase or a replacement snapshot, which
  also flushes the timeline.

The [3D client](../../crates/client-3d/README.md#how-it-works) is the first
consumer. Its timeline ends beats only at the server's own boundaries; the
scene decides interruptions from the player's settings. Its playback times
spans and happenings on one tick clock: steps walk continuously, blows land on
their strike ticks, and missiles fly straight runs of disclosed cells. A pace
governor slows all presentation, at most twofold, while the server supplies
the timeline more slowly than it plays or discloses steps late. Input waits
for playback, and click-to-travel errands step within a bounded lead of what
is presented. The text client keeps its goal engine as its own beat
rules.

### Chronicle and composition

`engine::chronicle` compares consecutive validated views plus explicit disclosed
events to produce structured beats: movement, travel outcomes, item operations,
doors, attacks, injuries, deaths, discoveries and run outcomes. Beats retain
referent identities instead of prose. `engine::narrate` combines them with the
turn's goals; `engine::prose` supplies articles, plurals, lists and agreement.

Journeys collapse into destination/direction clauses; successful approach and
interaction join into one sentence. Interruptions retain the original purpose.
Combat preserves event order. [`engine::rhetoric`](../../crates/client-text/src/engine/rhetoric.rs)
words each blow from disclosed facts only: the source-owned basic-attack flag
for the character's own ability, the outcome, and a per-session counter that
varies the wording. The basic selector and current inventory do not identify
the frozen strike source, so neither readiness nor resolution attributes a
weapon or its damage category without an event-bound disclosure. A content name or ID never
substitutes for that flag, and another actor's ability remains a named technique
when its semantics are not disclosed. An Unaffected primary stays neutral because
riders or other effects may still apply. Ability names likewise never imply a
restorative mechanic or justify a special full-HP warning. Injury-band changes become
beats of their own. Changed HP follows the narration once, before any arrival
description, with warnings past half and a quarter. The end of a run is told
once, with an explicitly client-session account of attempted goals, places visited,
and observed HP loss and deaths. It is not an authoritative whole-run action count
and does not survive restarting this client. Arrival can
append a new place description. Repeated references use names/pronouns, and
narrated discoveries become usable pronouns. None of this infers an unseen cause
or treats leaving sight as death.

## Places, ways and atmosphere

`engine::place` surveys current and aligned remembered disclosed cells through
`engine::seen`. Remembered geometry can keep a doorway usable in language when
a new angle hides its floor; things and figures come from current perception.
This is an explicitly client-side heuristic, not backend room membership.

At the actor's level, an open column requires known open foot space, no doorway
and no seen wall above. A place floods through open columns without crossing a
door or narrow gap. A gap is at most two columns wide with closed or unknown
columns on opposite sides along an axis. Standing in gaps describes their
passage. With no seen walls, diagnostic/open ground uses nearby hint identity
instead of claiming enclosure from unknown cells.

Touching boundary openings group into doors, passages or archways. Their primary
names use the side of the place, with the actor-relative bearing as a fallback.
Destinations can extend up to three seen steps beyond an opening. Stairs underfoot
are vertical ways. When no opening matches, an authored hint visible in another
place is a fallback; otherwise an open frontier can use the farthest seen floor
in that direction. Hints are optional naming/navigation aids, never prerequisites
for recognizing physical exits.

Current form heuristics classify no-wall space as open ground; gaps or narrow
elongated places as passages; up to six columns as alcoves; up to forty as
chambers (small up to fifteen); larger areas as halls. These are presentation
choices, not world rules or durable discovered room extents. Unknown perimeter
columns can mean the place continues out of sight; they never become fabricated
walls.

A directional walk may issue several travel legs through empty ground or follow
a two-way corridor around bends. It stops for newly seen creatures, objects or
doors, a new room/hint, a junction, a door/opening ahead, lack of further route,
or its twelve-leg safety bound. The whole walk is composed as one intention.
The server's travel hazards are independently enforced.

Descriptions combine perceived proportions, materials, enclosure and ways with
current contents. Equivalent creatures/items group in prose; the observer never
appears as an external figure. `look` always describes fully. Arrival verbosity
and already-described places belong to the current engine instance only.

`engine::atmosphere` chooses material-linked mood, air, smell and sound by separate
hashes of a place key. It is cosmetic, deterministic and never evidence of a
hidden actor, mechanism or authored inscription. Hinted places use their opaque
anchor key. Unhinted places inherit a key from previously associated cells, or
initially the lowest open-cell key, so partial exploration can keep them stable
within a connection. This does **not** create a backend hint, durable renameable
anchor or cross-client identity. Authored/player names title places; backend
invented mnemonics are left unsaid by text. Scenario themes/zones are not used as
an unrestricted source of narrative facts.

These boundaries preserve four lessons from earlier spatial design work: one
actor is one narrative presence; exits must not require hints; prose follows
disclosed geometry; and deterministic flavor does not make a presentation cache
authoritative. Client-local caches are legitimate when their lifetime is explicit.

## Durable place knowledge

A place hint is a boolean on an authored cell, independent of region/portal
membership. It carries no extent, room membership or implicit explored area.
Authors/generators choose anchors explicitly; the basic room generator does not
infer them. Separate authored public names can label hints. These public names
are intentionally disclosed; private backend region labels and topology are not.

Only perceived cells reveal their hint, under the existing opaque cell key and
relative occurrence positions. Repeated occurrences identify one anchor.
Last-seen hint memory stays stale until revisited; refresh to `false` clears the
current fact. Making a hinted cell solid retains authoring but suppresses hint
disclosure; carving it can reveal it again. Editing terrain does not infer new
anchors. Authorized wizard place edits and package authoring use the same
validation boundary; public wizard summaries omit private coordinates.

The simulation learns places from authoritative perception. Names are owned by
the character, not shared between characters. First discovery uses an authored
name or a deterministic mnemonic based on seed/discovery order. The mnemonic
vocabulary has 256 combinations, then numeric suffixes. It asserts no physical
property. Name origin is `authored`, `invented` or `player`.

Rename accepts 1–80 UTF-8 bytes, no controls or surrounding whitespace. Duplicate
names are allowed: UI list numbers resolve to the exact opaque key, not a name
match. List numbers are local, not durable IDs. A current floor occurrence with
the same key establishes `in sight`; remembered entries have no live bearing or
reachability guarantee. Text displays/travels by authored and player names;
ASCII displays every name.

Renaming requires control, checks revision, journals without advancing time and
cancels active travel at the command boundary. Spectators can read but cannot
rename. Exact retries retain the receipt. Learned locations/names survive
snapshots, restart and checkpoint/replay, including later removal or concealment
of the hint. Rewind restores the chosen boundary; abandoned discoveries disappear.
This is historical character knowledge, not persistent frontend map memory.

Backend maps share source-region ownership with navigation; refresh inspects only
perception and does not detach unchanged storage. Checkpoints deduplicate learned
maps across boundaries. Observations disclose names and actor-specific opaque
keys, never private region coordinates. See
[persistence](persistence.md) and [known-cell travel](../reference/movement.md#travel).

## Narration and stream recovery

Shared narration consumes the server's ordered causal outcome facts, not diffs
between independently requested pictures. The server captures authorized
before/after semantic and event-time evidence and sends facts rather than
sentences. That includes what a character
[perceives](../reference/protocol.md#perceptions) without a picture, such as a
sound, a scroll's glow or a trap giving way; history records the same facts.
[`perceived.rs`](../../crates/client-common/src/perceived.rs) gives them their
shared English, and a client may use other words, pictures or sounds. The only
sentences the server sends are those a scenario's author wrote, and error text. Outcomes also carry current nullable owner status. Repeated portal
views count once; self-sight is not discovery. A figure leaving perception is not
assumed dead/moved. Door-change facts never name an unseen cause. Hidden-only
boundaries can be suppressed; repeated or skipped pictures must neither repeat
narration nor erase issued outcomes. Snapshot/reset establishes a new state base
without replaying old notices. The live narration queue is ephemeral. Live
narration and authorized History can use the same committed facts, such as a
queued action’s perceptible failure or an item label the character knew at
the time. History does not recompute those facts from current knowledge;
clients may present the shared facts differently. Character-private feedback
(including automatic transfer refusal) follows the character; a manual transfer
refusal is private to its submitter or resumer. Spectator attachments receive
neither. See the [wire disclosure rules](../reference/protocol.md#connection-and-control).

Ordered-strike presentation uses only the attached actor's disclosed `sequence`
progress and each perceived ability event's actual primary ordinal. It describes
active inter-strike gaps, paused prefixes, next-strike timing and cancellation debt;
it never infers an opponent's future strikes. The first primary strike retains the
ordinary wording, while later hits, unaffected results and misses identify the
later strike. An intermediate result does not terminate the intention or free a
client to submit another action without current readiness permission.

Plain cancellation keeps the ordinary queued-first selection and sends a null
step. Escape-aware movement requires an own completed prefix and exact cancellation
permission, selects the active/paused preparation ahead of unrelated queued work,
and sends one cancel-with-direction request. ASCII handles that before bump-attack
conversion; Text exposes explicit escape/cancel-direction syntax. Clients do not
predict movement success, spend recovery, or rebuild frozen strike sources. Private
inspection renders typed authored source rows separately from ordinary observations.
Its main report contains the target revision and lightweight natural, selected-melee
and granted-ability source summaries. Authored counts include locked strikes.
Selecting a source sends a read-only typed query through the current command
context; it requires wizard authority, but no actor control or action receipt.
Only one bounded detail page is rendered at a time, preserving authored primary
branches, checks, each rider’s explicit primary-success/failure trigger,
descriptors and unlocks without reconstructing rules.
The navigation contract retains at most two rendered pages and a bounded history
of typed cursor starts; it never concatenates an entire source. A selected-melee
ability is a marker linking to a separate selected-source query. Reset, changed
context, refusal and reconnect require reopening stale inspection state.
Unrelated main-report modifier/source-row expansion remains a separate limit;
strike paging does not make every private report component constant-sized.

ASCII filters and merges raw shared narration: it suppresses readiness, own
steps/waits and other facts already shown by map/status, combines a lethal hit
with the kill, reports underfoot objects and retains messages until the next
command. Its `narration` diagnostic array remains raw; `messages` records what was
actually displayed. `--More--` pages long turns without consuming a game command;
spectators show latest rows without blocking on paging. Text composes its own
passages from the same facts; diagnostic text retains detailed framing.

Bounded queues preserve observation order. A slow connection can pause progress
while nearing capacity; persistent pressure or overflow causes explicit closure,
not dropped truth. A slow spectator may delay a journey but cannot retain the
session indefinitely. Clients reject gaps, and a replacement connection gets a
fresh committed snapshot. Automatic reconnect and retained-stream resume are
not implemented. ASCII retains its final disconnected view; text exits. Uncertain
requests are never automatically replayed. Exact transport policy belongs to
[protocol](../reference/protocol.md) and server execution to
[simulation architecture](simulation.md).

## Native presentation and diagnostics

ASCII uses Winit for the native event loop and softbuffer for software pixel
presentation, with font8x8 bitmap glyphs. Rendering dependencies stay out of
simulation/protocol. Native close requests and the save key go through one
confirmation dialog, which waits for a durable server acknowledgement before
exiting. Spectator close does not request a save. A connection worker
feeds ordered disclosed updates through a 64-event channel, without copying full
historical memory into each event. Pressure blocks the worker rather than dropping
updates. The native loop targets 60 Hz, repaints on change, handles at most 16
network events per turn and stops starting another after four milliseconds.
A single update/draw/native call/OS stall can exceed that budget: it is not a
hard real-time deadline.

Every intermediate observation is applied even if several are combined into one
presented frame. Changed observations invalidate pending selections. Tile
preparation indexes cells/occupants once, preserves first-occurrence precedence
and stale coloring, and shares map layout with perceived/remembered foot-cell
hit testing. Window resize, cursor movement and redraw never advance time.
Only one request is in flight; gameplay input while pending is discarded rather
than silently queued into extra turns.

Input reduction is a fixed precedence list in
[`model/input.rs`](../../crates/client-ascii/src/model/input.rs): a pending
weapon swap or screenshot, then the open full screen, then message paging, open
selections, cancellation, editors, cursors and finally ordinary play keys. The
first stage that owns an input consumes it. Add a new mode as a stage in the
list rather than as a check inside another stage. The renderer draws the same
screens as one method per overlay, in stacking order.

Diagnostic frames are emitted after successful native presentation and optional
PPM capture. `profile.version=1` reports update application, drawing, native
presentation/pacing, capture, prior report duration, turn interval and consumed
network events. Native time includes the library frame limiter. `presented_unix_ns`
is sampled just after presentation returns; `previous_report_encode_ms` and
`previous_report_write_ms` separate encoding and stdout/flushing for the previous
report. `previous_report_ms` also includes capture/JSON/report work. Scheduling
inside these intervals is included. Reporting is synchronous and can delay input;
it is not physical keyboard-to-photon latency. Deferring a harness's disk logs
does not disable the application's synchronous stdout work.

With native input and `--report-frames`, an acknowledged input frame also carries
`native_input_sequence`. Once that physical key is observed released across a
subsequent native pump, one separate `native_release` record identifies the same
sequence. This lets process tests distinguish a posted key-up from the
window's observed release before pressing the same key again. Release
records are not presented frames, do not trigger redraw/capture, and contain no
game state. Tracking is bounded to one pending sequence per physical key and
does no key sampling or output when reporting is disabled; automation does not
generate native sequences. These are local process diagnostics, not network,
save or ruleset formats.

## Extension and verification map

When adding an interaction, update grammar if needed, verb-to-goal semantics,
current-view step validation, disclosed-event chronicling and narration together.
Do not widen scope to hidden properties or mistake recognized grammar for rules.
A new persistent fact belongs in the backend/protocol, not an authoritative
client sidecar. A purely cosmetic cache should instead have explicit reset and
identity behavior.

Tests include parser pipeline, scene grouping/resolution, place geometry,
chronicle/prose and scripted whole-turn links in
[`client-text/tests/it`](../../crates/client-text/tests/it). Common-state and map
memory tests cover atomic rejection, repeated occurrences, snapshots, rewind,
translation conflict, bounded capacity, item refresh and actor exclusion. Native
model tests cover keys, modal screens, memory, running and message paging.

Actual-process coverage includes
[`test_adventure_process.py`](../../scripts/test_adventure_process.py),
[`test_ascii_memory_process.py`](../../scripts/test_ascii_memory_process.py),
[`test_stream_recovery_process.py`](../../scripts/test_stream_recovery_process.py),
and [`test_client_responsiveness_process.py`](../../scripts/test_client_responsiveness_process.py).
The recovery relay tests delayed delivery, omitted updates and fresh snapshots;
responsiveness tests native input while saving is blocked and during action
bursts, with exact final state/history/checkpoints. These complement native
controls and disclosure assertions, not replace them.

Older timing summaries remain in the
[original narration record](https://github.com/KCall360/thresholds-of-ruin/blob/59f48988f562d89ac9a4130f4df43a2dc2819912/docs/narration-and-recovery.md#verification)
and [place-knowledge evidence](https://github.com/KCall360/thresholds-of-ruin/blob/docs-history-2026-09/docs/place-knowledge-findings.md).
They are historical workload measurements; consult
[performance methodology](../development/performance.md) for current comparisons.

### Hallucinated disguise persistence

Each visible creature or object rerolls its observer-specific disguise after
`(2d10) × 100` active game ticks: 200–2,000 ticks, mean 1,100. Timing is independent
of actor speed and does not change the hallucination condition's lifetime.
A reroll can choose the same catalog row, so the visible disguise can last longer.

The simulation derives a private deterministic duration stream from the world
seed, observer, subject, presentation channel and condition generation. Queries
consume no rules RNG or saved per-entity state. Existing cadence fields retain
exact elapsed age, including partial base turns; publication checks include
100-tick boundaries even with different base-turn periods. Reconnect and repeated
queries cannot reset a disguise. Frozen-region downtime retains the existing
condition-time semantics.

A 1,024-duration ring bounds random access at extreme ages. Ordinary reads stop
at the requested interval; the duration pattern repeats only after at least
204,800 active ticks. Selection epochs keep increasing across rings, so pictures
do not loop with the duration ring. Exceptionally extended conditions can reuse
this duration pattern. Historical projectile fields remain final selection
indices, not new tick ages; already captured appearances remain unchanged.

### Public effect presentation

Instant combat effects and observed sustained effects carry the same cosmetic
`presentation` description: `form`, explicitly authored `visual`, a nullable
bounded `style` key, and a nullable public `object` appearance. Style keys are
lowercase dotted identifiers, not paths, URLs, scripts, model commands, or
mechanical ability identifiers. Authors must treat them as public information.
The material category is authored independently of damage and resistance cues;
clients must not infer a flame appearance from otherwise undisclosed mechanics.

A flying object's description contains its observer-safe name, class and optional
asset key, not an item ID, statistics, charges, or true unidentified identity.
The server freezes the physical appearance and each observer's hallucination
phase at release, so consumption or stack splitting cannot turn a later lookup
into a different projectile. Visible flight can be disclosed without identifying
its source. Source/ability identity and hidden path cells retain their own
visibility checks. A stationary Wait that resolves a delayed release still binds
observer receipts before publishing its outcome.

Clients interpret the description within their capabilities: Text narrates the
visible travel without enumerating every cell; ASCII resolves admitted object
glyphs and otherwise uses a generic projectile; 3D selects admitted object models
or a generic form/material recipe. Unknown styles and missing assets must remain
safe generic presentations, not guesses from names or private gameplay state.
Outcome-only effects participate in palette discovery even when the last map
picture is unchanged. Authoritative observed geometry and sustained lifetimes
remain separate from cosmetic interpolation, mesh detail, and playback styling.
