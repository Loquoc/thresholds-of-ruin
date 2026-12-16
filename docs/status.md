# Current capabilities and next work

This page owns current scope, sequencing and supported format identities.
References own exact mechanics; [plans](plans/README.md) distinguish unfinished
work from implemented design records. “Implemented” does not mean balanced,
fully optimized or qualified for every workload. Follow the
[testing policy](development/testing.md).

Hosted Actions are enabled on the public repository. The CI plan declares
composed application-test ownership and prerequisites, admits
expensive PR work only after readiness, groups minor/patch dependency updates,
and bounds native-client log retention. Advisory checks run with core CI or by
manual dispatch. The first manual advisory scan passed. The
[usage review](development/ci-usage.md) covers hosted workloads.
Exhaustive hosted qualification remains explicit, release-driven or required by
change risk. See the
[CI reduction review](plans/hosted-ci-reduction.md) for implemented controls,
the completed 53-class ownership review and the Linux debug 3D smoke check.
Hosted main runs have reused both selected and full exact-tree PR proof while
running fresh integration and requiring both platform gates. See the
[observed CI cost sample](development/ci-cost-baseline.md#november-25-hosted-reuse-sample)
for measured run time, not projected savings. Narrower domain-specific test
selection remains future work.

**Current formats:** protocol **96**, save format **105**, scenario format **38**,
ruleset **`interactions-v73`**, scenario validator **`tor-scenario-52`**.
Unsupported identities are rejected rather than migrated. Save format 105
persists the reasons characters could perceive when queued actions failed.
Protocol 96 is unchanged. Finish existing format-104 games with the
[format-104 build](https://github.com/Loquoc/thresholds-of-ruin/blob/b6412da92997d47d27339dd530814d7fea3d49e2/README.md#play-from-source).

Save format 104
retains perceptible follow-up strike reasons, sanitized manual transfer
refusals, and item facts from a character’s last view of remembered floor items.
Protocol 96 carries the strike reason in authorized outcomes and the remembered
item qualifiers in authorized map pages. Update clients with the server and
finish format-103 games with the
[format-103 build](https://github.com/Loquoc/thresholds-of-ruin/blob/428aff8c09fc9902cd4e594ebe766d9b48cd1dae/README.md#play-from-source).

Save format 103 preserves
server-assigned birth and polymorph appearances. Its companion protocol carries the
disclosed appearance for visible figures and identified remains. Update clients
with the server. Finish existing format-102 games with the
[previous build](https://github.com/Loquoc/thresholds-of-ruin/blob/17f1f6763755a7b3756cb0f050e313e0f7705ff6/README.md#play-from-source).
Save format 102 adds
the scenario's region release period (`streaming.release_every`). Format 101 keyed
rules randomness by owner and allocates actor, item, door and hold identities
from the creating region (see
[structured identities](architecture/simulation.md#structured-identities)).
For randomness, each actor, region and the world draws from its own
stream derived from the game seed, so one actor's rolls no longer depend on
how many other actors rolled first. The same seed therefore produces different
rolls than in format 99. Finish existing format-99 games with the
[previous build](https://github.com/Loquoc/thresholds-of-ruin/blob/dfe2eaf1a3191e8297f72c4a3bca74154b3dd97d/README.md#play-from-source).
Save format 99 retains
unattempted follow-up strikes, perceptible resistance, and the item label known
by the character when use began. Finish existing format-98 games with the
[previous build](https://github.com/Loquoc/thresholds-of-ruin/blob/3d32bd48b36c2285b36c2fa5ca92ff66ced40e3e/README.md#play-from-source).
Save format 98 journals
each AI turn as one record that admits and executes its decision, rather than a
separate admission record before the execution. Finish existing format-97 games
with the
[previous build](https://github.com/Loquoc/thresholds-of-ruin/blob/6b0eeb4c00485c7fd4cfa4de0f0716ea8f98d95b/README.md#play-from-source).
Witnesses receive
plain combat wording for witnesses who could perceive both combatants, without
exposing private contact effects. Visual effects remain independent. Save format
97 retains the private History reason when a closed door stops an accepted
Travel journey before its next step. Finish existing format-96 games with the
[previous build](https://github.com/Loquoc/thresholds-of-ruin/blob/8c47dad9ddb27638f833d51020e6163a7b2dd371/README.md#play-from-source).
Format 96 keeps only applicable, character-known facts in committed item labels.
Finish existing format-95 games with the
[previous build](https://github.com/Loquoc/thresholds-of-ruin/blob/81722d78b48e4e4d66b9fe5465707860e54dc33d/README.md#play-from-source).
Format 95 introduced character-owned charge certainty and committed bite
feedback. Finish existing format-94 games with the
[previous build](https://github.com/Loquoc/thresholds-of-ruin/blob/33767e1b4320dfaa42cdfb22d36251a0dcc7a2f9/README.md#play-from-source).
Committed messages still carry the character's known item details, and History
retains them through a restart or change of controller. Finish existing
format-93 games with the
[previous build](https://github.com/Loquoc/thresholds-of-ruin/blob/d69fbb924ed8585502fb67680af1f730f6be973e/README.md#play-from-source).
The prior charge-label update added last-known counts when stepping onto a
single device, in addition to labels in pickup and drop messages. Save format 93
retains the private reason a queued manual pickup failed because the inventory
stack could not hold it. Finish existing format-92 saves with the
[previous build](https://github.com/Loquoc/thresholds-of-ruin/blob/d86377c80b720fe2125b75026f03d7a15d0e97ec/README.md#play-from-source).
Save format 92 recorded queued
auto-pickup batches and ownership of recoverable shots and throws.
Finish existing format-91 saves with the
[previous build](https://github.com/Loquoc/thresholds-of-ruin/blob/28773dc0010487866dcbf7f3db3911dcfdc20c19/README.md#play-from-source).
Save format 91 began retaining earlier floor maps across save and reopen.
The saved floor map list shows a player marker when your character can
orient by visible landmarks.
Save format 90 reclaims charge knowledge for devices that no longer exist when
Identify needs space, and records when the caster sees a staff of Light brighten
the room. Save format 89 records when a visible target leaves melee reach before
or during a strike and when a potion restores sight. Save format 88 retains
the player's Identify details as they were at the time of identification,
without exposing them to spectators, and records felt bite and Strength loss
feedback. Save format 87 introduced pairwise biome mixing (`AtmosphereMixView` / `StyleMix`) with
integer percentage weights (`1..=99`) and interaction styles (`auto`, `ruined`,
`encrusted`, `veined`, `layered`), canonical 5-family biome lineages and five
new biomes (including City Sewer, Fungal Grotto, and Obsidian Sanctum), rich
mixed-biome prose in the Text client, height-masked 3D compositing, and
environmental-storytelling gradients in the Rogue dungeon's `biomes.luau`. Save
format 86 retains queued wall and door feedback, plus observable Strength
restoration and polymorph feedback in History. It does not change the network
protocol. Save format 85 records Rogue scoring and confirmed abandon. The prior protocol
added the owner-only Rogue report and abandon command; update the client and
server together. Save format 84
replays visible projectile investigation and retains equipment corrosion cues
in History. Its predecessor added naturally sleeping Rogue creatures, their
lair anchors, and their rest state. Frame Format 8 is unchanged. Save format 82
records ordered batch pickup and drop as single replayable actions. Save format 81
preserves starting inventory knowledge during replay and records independent
teleport trap cues alongside private relocation narration. Save format 80
records the new throw technique and timing traits in frozen weapon sources.
It also records diagonal squeeze outcomes: a clear side is preferred, non-hostile
squeezes need no roll, and a failed hostile squeeze still costs the move.
Finish older saves with the build that wrote them. This cutover leaves the ruleset
identity and Frame Format 8 unchanged. Version 79 adopted
Frame Format 8 (zstd instead of zlib, with the checkpoint in its own `TORC`
frame), derives journal entry IDs from per-open keys and record positions instead
of storing them, and stores references to the 64 preceding records as offsets; see
[persistence](architecture/persistence.md). Version 78 records
newly recognized scroll names in action history. Version 77 keeps the
existing carried ID when pickup stacks and revealed facts match. Version 76 adopted
Frame Format 7 (bounded zlib framing across `TORB`/`TORR`/`TORH`/`TORP`/`TORS`,
`save_id`-bound CRC32C without per-row JSON wrappers, and compressed rotated
`TORH` history segments), pools duplicate population actors and item specs,
encodes world geometry and region navigation maps as strictly ordered tuples,
and omits empty default archive and record fields.
Identification results remain available in the turn and History. Ordered batch
pickup/drop requests have a corresponding History event. The revision before
batched transfers added optional `FaceOverrideView.style` so shared dividing walls carry each
enclosed room's or sub-region area's biome on its own face, while omitting
default cell fields and unchanged observation-delta sections. The protocol
includes optional area `atmosphere` and solid-cell `visible_faces` / `face_overrides`
for [scenario atmospherics](plans/scenario-atmospherics.md), alongside
[read-only command receipt lookup](reference/protocol.md#connection-and-control)
for an attached player’s own accepted requests. The protocol also exposes the
`return_plane` action and `plane_returned` event for
[coexisting planes](reference/planes.md), and delivers the rollback reason in
the owner's failed-action update. Rules-identity
changes invalidate all saves pinned to the previous identity,
not only saves containing affected AI. Wire and physical save formats need not
change with a deterministic rules correction. The current rules change admits hostile first-body devices with identified type and
known positive charges. It does not change granted-ray behavior or establish
natural NPC acquisition of identified devices. It adds no serialized state
and did not itself change the archive format. See [AI](reference/ai.md). Current private
creature records include explicit Health-roll policy, stable HD/purchase ownership,
body snapshots and pending-return state; authored content can register body forms.

Independent compiled inputs are RulesInput **27**, ContentPackage **35** and
RegionInput **10**. Physical TORB/TORJ/TORR/TORH/TORP/TORS framing is **7**, TORC **1**; rooms **2**,
grid-rooms **1** and world-family **1** are unchanged. The arena run report is
**`tor-arena-run-v6`**. Other guides link here instead of duplicating version lists.

## Implemented scope

| Area | Current capability | Exact owner |
| --- | --- | --- |
| Biomes | Understone Passage connects a limestone gallery, a cooled basalt tube and an ancient ashlar cistern, with face details shared by Text, ASCII and 3D. | [Play and author the biomes](reference/scenario-packages.md#understone-passage) |
| Default adventure | Five-chamber retrieval/escape dungeon, persistent death, shared Text/ASCII play | [Gameplay](play/gameplay.md) |
| Clients | Text parsing/clarification, graphical ASCII with NetHack-shaped controls, headless JSON-lines automation, private save-owned image/text captures, an ASCII screenshot key available in menus, playtest report notes, spectators and explicit control transfer | [Clients](architecture/clients.md), [Text](play/text.md), [ASCII](play/ascii.md), [headless](reference/headless.md) |
| Simulation | One mutation owner, admitted intentions, deterministic scheduling, private candidates, paid immutable plans, pause/resume/cancel and partial-sequence debt | [Cycle](architecture/simulation-cycle.md), [actions](architecture/simulation.md) |
| Combat | Shared 3d6/edge, source/modifier folds, ordered primary/rider effects, finite supplies/resources, cooldowns, protection, death and causal fall credit | [Combat](reference/combat.md), [creature rules](reference/creature-rules.md) |
| Effect presentation | Authoritative ray/projectile paths and target-local events, instantaneous timing and semantic appearance, frozen observer permissions, keyed ordered-outcome rendering, and private actor-active status snapshots; public sustained-area lifecycle remains future work | [Protocol](reference/protocol.md) |
| Advancement | Ordinary purchases/respec, fixed choices, expertise and retained Intellect learning, earned XP, body/personal ownership, drain/restoration | [Progression](reference/progression.md), [player controls](play/advancement.md) |
| World | Region-local 3D geometry, 24 portal rotations, finite volumes, multi-cell bodies, gravity, cardinal/diagonal movement, doors and paired stairs | [Geometry](architecture/geometry.md), [movement](reference/movement.md) |
| Planes | Coexisting planes: overlaps and overlap ranges, authored, derived and generated-family plane regions, overlap-group residency, shifting with stays and returns, the `plane_shift` effect, plane movement modes, perception channels, plane knowledge, cross-plane strikes and glimpses, and engine-assigned family identity blocks | [Planes](reference/planes.md), [plan](plans/planes.md) |
| Perception and AI | Illuminated eye-based sight, awareness/contact, checked private discovery/guise recognition, remembered navigation and bounded knowledge-limited tactics | [Perception](architecture/perception.md), [AI](reference/ai.md) |
| Regions | Lazy authored/generated content, active/frozen/detached state, no frozen-time catch-up, load-only spatial preparation and first-entry activation | [Streaming](architecture/streaming.md), [spatial registry](architecture/spatial-registry.md) |
| Sessions and storage | Authenticated loopback WebSockets, save-aware command admission, ordered causal outcomes separate from demand-driven pictures, journaling, durability barriers, checkpoints/replay and bounded wizard rewind | [Wire lifecycle](reference/protocol-lifecycle.md), [protocol](reference/protocol.md), [persistence](architecture/persistence.md) |
| Authoring and generation | Strict modular TOML, canonical compiled bundles, shared rules imports/overrides, deterministic independent stages and compact lazy world families | [Packages](reference/scenario-packages.md), [generation](reference/generation.md) |
| Rogue | Warrior/Mage presets, 26-species depth selector, nutrition/fainting/starvation, finite care, persistent floors, unique Amulet relocation and intentional surface escape | [Quickstart](play/rogue.md), [mechanics](play/rogue-mechanics.md) |
| Current Rogue stock | Supplemental completed catalog items, rare treasure rooms, room omissions and dark-room maze trials, without replacing starter kits or original stage weights | [Live policy](reference/scenario-packages.md#live-rogue-content-policy) |
| Equipment and magic | Explicit primary attack socket, grip capacity, armor/corrosion, curses/enchantment, identification, thrown/projectile/ray attacks, control effects, sensing/mapping and finite portable lights | [Items](reference/items.md), [equipment](reference/equipment.md), [magic](reference/magic-items.md), [effect details](reference/consumable-effects.md) |
| Forms | Baleful Polymorph, retained personal progression, compatible carried gear, cancellation and pending return | [Polymorph](reference/polymorph.md) |
| Diagnostics | Privileged inspection/setup/rewind, exact bounded pages, shared-kernel arenas, matrices and search | [Wizard](development/wizard.md), [arena](development/arena.md) |
| Optional 3D | Independent procedural client with responsive startup, asynchronous model stand-ins, inventory/equipment/portrait, advancement preview/confirmation and combined map/journal; render profiles for hardware of different strength; a standalone menu that hosts the server in-process, with scenario, seed and save selection; an experimental Android build that plays on the device alone; a peaceful hall showing all 26 Rogue mob archetypes (`scenarios/peaceful-menagerie`); separately qualified from the core workspace | [3D guide](../crates/client-3d/README.md), [art continuation](plans/3d-art-continuation.md) |

Gameplay submissions bind to attachment input authority, not picture revision.
Changed control/origin/operands can invalidate input; a redraw cannot restore it.
Queries, travel and wizard operations retain their own exact context rules.
Acknowledgement, execution, visual freshness and durability are separate facts.

## Important limitations

- A working mechanism or successful seed is not a balanced run. Food pressure,
  XP/recovery economics, later-depth curves and useful earned builds need separate
  acceptance. The frozen earned-route comparator is not expanded by later loot.
- The **256 actual-HD** admission/detailed-record guard remains. Wide counts,
  aggregate Health/XP and analytical funding do not bypass exact row storage.
  Lossless paged HD storage/inspection is deferred; refusal must be atomic.
- The live dungeon has an operational **1,000,000-floor** materialization limit,
  not a designed terminal floor. Unique retrieval separately has **4,096 eligible
  entry receipts**, even while the Amulet is carried. These independent limits
  can refuse an entry; they do not grant victory or imply deep-run qualification.
- Shared grip handling is implemented; general inventory carrying/containers and
  richer item presentation remain separate work. Portable torches are supported
  catalog content but not default live stock.
- Only baleful Polymorph and the explicit emu/snake/troll destinations are current.
  Temporary forms, expiry, broader form eligibility and cooperative consent are
  future decisions, not implied by body enrollment.
- Automatic travel stops for its current actor/Health/displacement hazards; a
  complete newly discovered trap/dangerous-terrain classifier remains deferred.
- Clients require relaunch to reconnect. Travel does not silently resume after a
  restart; retained preparation requires fresh authorized input.
- Server networking is loopback-only. Installer/distribution, automatic core
  client server launch, remote authentication/encryption and multiplayer input
  policy are not implemented merely because alternate clients exist.
- Wizard rewind retains a 128-boundary window, is unavailable in normal play, and
  permanently marks the game lineage. This is not ordinary save scumming support.
- Saves retain canonical content and procedural sources, but uncopied unvisited
  authored inputs may still require their exact immutable compiled bundle.
  Portable export/import and historical-format migration are not implemented.
- [Scenario scripting](reference/scripting.md) is in its first milestone: Luau
  handlers react to run start, movement, doors, items, waiting, attacks, deaths,
  first region visits, scenario exits and timers, with messages, goals,
  variables, bindings, doors, ground items, teleports, run ends and arena
  results as effects. The engine decides no outcome: every victory, defeat and
  arena winner comes from a package's outcome script; only arena tick and
  action limits stop runs on their own. Creature spawning, locks,
  wizard-operation hooks and actor commands are not implemented. The cascade
  depth (4) is provisional.
- Performance closure remains open. Sharing and lower operation counts do not
  prove constant-world latency; history/actor scaling, persistence tails and
  presentation-held state need measured acceptance. Preserve negative evidence.
- Optional 3D/model capabilities and native visual qualification have their own
  owner. Responsive startup and nonblocking model preparation are implemented;
  the 100+ visible-creature 60 FPS target is not yet qualified. Its current
  guide/art record defines exact controls, unfinished fitting/animation,
  accessibility and richer HUD polish, and visual-review limitations.

## Next work

### Performance and scalable persistence

Measure unresolved save/restore/client tails, long histories, actor-density and
multi-client behavior against [performance targets](development/performance.md).
The [server review](development/server-performance-review.md) preserves existing
measurements; [documentation review findings](development/documentation-review.md#recommended-engineering-work)
separate source-supported questions from demonstrated runtime defects.

The proposed [parallel regions](plans/parallel-regions.md) plan runs regions'
actions ahead on worker threads while keeping one commit order. It records the
evidence, shared world-wide state and phases; implementation awaits milestone
authorization.

### Ordered strike acceptance boundary

The shared sequence kernel, adapters, ordinary controls and natural-melee riders
are implemented. Immutable captures and correct replay do not establish cheap
world-independent scheduling or complete native/content acceptance. Retain
separate ordinary-combat and sequence workloads and their actual executed rows.

### Rogue adaptation and shared mechanics

The separate Rogue-only [`rogue` package](play/rogue.md#rogue-only-scenario) implements
the [tuning plan](plans/rogue-tuning.md): scenario capability switches (owner
advancement, corpses, NPC stairs, low-Health flight), a locked authored build,
Rogue's item table, treasure rooms and food-drought guarantee, greedy orcs, and
value tuning of all 26 species against Rogue's encounter ratios and signature
effects (all 128 judged ratios within ±35%). Seeded campaigns pass levels, food and
depth-4 share; the starvation share is waived as a limit of the campaign bot.
`died` events name their cause, arenas can stand on a floor and report a per-step
timeline, and explicit saves answer `save_behind` while play waits for a lagging
writer. Broader HD storage, deep-run balance and pressured earned routes remain
separate increments. Topology/recovery witnesses are not survival evidence;
graphical waivers are never passes.

The [monster birth inventory and capable item use](plans/rogue.md#monster-birth-inventory-and-capable-item-use)
milestone replaces ration-only carrier stock with the reference distribution,
retains leprechaun birth Gold, and uses ordinary equip-one and known-safe care
without granting hidden knowledge. Unsupported utility items remain carried;
this is not a claim that AI can use every item. Other floor-loot laws remain
unchanged except the approved dagger quantities and generated-arrow conditions.
Earlier numerical campaign receipts are historical, not new balance qualification.

### Action compositor

The accepted [action compositor plan](plans/action-compositor.md) adds a past-tense
`activity` outcome fact (the next protocol version) with category-only wind-up, follow-through
and item-handling disclosure, a shared client beat/timeline compositor, and 3D
playback of continuous moves, phase-mapped attacks and straight per-segment
missiles. All three phases are implemented on `main`: the activity
fact, the shared compositor (with the text goal engine as its own beat
policy), and 3D playback. Sequence follow-through is defined but not yet
emitted, because the last strike of another actor's sequence is not disclosed
to observers.

### Other scoped extensions

- Explore shared inventory encumbrance. Decide how carried gear and stacks
  count toward a creature's load, and how persistent floor stashes affect the
  choice between carrying supplies now and returning for them later.
- Authored language/description/places and optional disclosed-view bots, without
  giving clients hidden world authority.
- Portable export, recovery/distribution and future remote/multiplayer policy.
- Further [scripting](plans/scripting.md) hooks and effects, [presentation](plans/presentation.md), optional
  3D/art work and temporary form decisions, each with explicit scope and approval.

Planning approval does not authorize a new implementation milestone or a breaking
format decision. Follow [development practices](../CONTRIBUTING.md).

## Updating status

Keep this page a current scope/format/next-work map. Exact mechanisms belong to
references and architecture; proposals to plans; measurements to their evidence
owners. The prior implementation/checkpoint chronology remains in the
[post-206 tree](https://github.com/KCall360/thresholds-of-ruin/blob/dacbc215e12aaa13ef3cf89900836a296127f074/docs/status.md)
and [merged 3D integration tree](https://github.com/KCall360/thresholds-of-ruin/blob/b758868a6c790788d2ad46597a8932eac1f954d4/docs/status.md),
not reusable qualification of changed code.
