# Current capabilities and next work

This page owns current scope and supported format identities.
The [roadmap](plans/README.md) owns sequencing and remaining decisions;
references own exact mechanics. “Implemented” does not mean balanced,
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
for measured run time, not projected savings. The reviewed selected lanes are
live; additional narrowing needs evidence that the affected contracts stay covered.

## Current compatibility

**Current formats:** protocol **98**, save format **116**, scenario format **39**,
ruleset **`interactions-v75`**, scenario validator **`tor-scenario-53`**.
Unsupported identities are rejected rather than migrated. Save format 116
records what characters perceived as typed facts instead of sentences; finish
existing format-115 games with the
[format-115 build](https://github.com/Loquoc/thresholds-of-ruin/blob/61165f6140505baa8434db3fce3cb78a3b200f95/README.md#play-from-source). Scenario format 39
supports named item recipes, accepts the `investigate`, `alarm`,
`group_tactics`, judgment, home, `lookahead` and `hoard` behavior fields, each
with a default, the creature script hooks, faction `relations` and region
actors' `pack`, `home` and `patrol`, generated creature `groups` and the
`ctx:set_pack` effect. Protocol 98 sends
[perceptions](reference/protocol.md#perceptions) as typed facts that clients put
into words, including the sounds a character hears. It also marks the condition a
[bear trap holds a character with](reference/protocol.md#personal-condition-disclosure).
The current ruleset adds an attack's attribute and skill rank to its
[damage roll](reference/combat.md); finish format-115 games of
the previous ruleset with its
[last build](https://github.com/Loquoc/thresholds-of-ruin/blob/c46725ea6ddc483cfd5e1511e072c62e4faa1086/README.md#play-from-source).
Finish existing format-114 games with the
[format-114 build](https://github.com/Loquoc/thresholds-of-ruin/blob/8f214739c9c16d593d811bbb7385f865543b74f8/README.md#play-from-source).

For other older saves, see [earlier compatibility cutovers](compatibility-history.md).

Independent compiled inputs are RulesInput **28**, ContentPackage **44** and
RegionInput **12**. Physical TORB/TORJ/TORR/TORH/TORP/TORS/TORC framing is **8**; rooms **2**,
grid-rooms **1** and world-family **1** are unchanged. The arena run report is
**`tor-arena-run-v7`**. Other guides link here instead of duplicating version lists.

## Implemented scope

The optional [sprite client](../crates/client-sprite/README.md) runs the same
adventure with mouse and keyboard on Windows or touch on an Android tablet.
It bundles the shipped adventures for standalone play and draws mixed surfaces
and animated creatures. The private host provides a view on each travel step.
Existing loopback servers work on desktop. The map follows one floor at a
time and some specialist Text, ASCII and 3D controls remain client-specific.
The sprite client has its own native checks.

| Area | Current capability | Exact owner |
| --- | --- | --- |
| Biomes | Understone Passage connects a limestone gallery, a cooled basalt tube and an ancient ashlar cistern, with face details shared by Text, ASCII and 3D. | [Play and author the biomes](reference/scenario-packages.md#understone-passage) |
| Default adventure | Five-chamber retrieval/escape dungeon, persistent death, shared Text/ASCII play | [Gameplay](play/gameplay.md) |
| Clients | Text parsing/clarification, graphical ASCII with NetHack-shaped controls, headless JSON-lines automation, private save-owned image/text captures, an ASCII screenshot key available in menus, playtest report notes, spectators and explicit control transfer | [Clients](architecture/clients.md), [Text](play/text.md), [ASCII](play/ascii.md), [headless](reference/headless.md) |
| Simulation | One mutation owner, admitted intentions, deterministic scheduling, private candidates, paid immutable plans, pause/resume/cancel and partial-sequence debt | [Cycle](architecture/simulation-cycle.md), [actions](architecture/simulation.md) |
| Combat | Shared 3d6/edge, source/modifier folds, ordered primary/rider effects, finite supplies/resources, cooldowns, protection, death and causal fall credit | [Combat](reference/combat.md), [creature rules](reference/creature-rules.md) |
| Effect presentation | Authoritative ray/projectile paths and target-local events, instantaneous timing and semantic appearance, frozen observer permissions, keyed ordered-outcome rendering, and private actor-active status snapshots; public sustained-area lifecycle remains future work | [Protocol](reference/protocol.md) |
| Action compositor | Shared activity facts and beat ordering with sprite and 3D movement, attack and projectile playback. Public sequence follow-through is defined but not emitted | [Design record](plans/action-compositor.md), [client architecture](architecture/clients.md) |
| Advancement | Ordinary purchases/respec, fixed choices, expertise and retained Intellect learning, earned XP, body/personal ownership, drain/restoration | [Progression](reference/progression.md), [player controls](play/advancement.md) |
| World | Region-local 3D geometry, 24 portal rotations, finite volumes, multi-cell bodies, gravity, cardinal/diagonal movement, doors and paired stairs | [Geometry](architecture/geometry.md), [movement](reference/movement.md) |
| Planes | Coexisting planes: overlaps and overlap ranges, authored, derived and generated-family plane regions, overlap-group residency, shifting with stays and returns, the `plane_shift` effect, plane movement modes, perception channels, plane knowledge, cross-plane strikes and glimpses, and engine-assigned family identity blocks | [Planes](reference/planes.md), [plan](plans/planes.md) |
| Perception and AI | Remembered rooms across offscreen bends, illuminated eye-based sight, awareness/contact, combat engagement for awake lair residents, checked private discovery/guise recognition, remembered navigation and bounded knowledge-limited tactics | [Perception](architecture/perception.md), [AI](reference/ai.md) |
| Regions | Lazy authored/generated content, active/frozen/detached state, no frozen-time catch-up, load-only spatial preparation and first-entry activation | [Streaming](architecture/streaming.md), [spatial registry](architecture/spatial-registry.md) |
| Sessions and storage | Authenticated loopback WebSockets, save-aware command admission, ordered causal outcomes separate from demand-driven pictures, journaling, durability barriers, checkpoints/replay and bounded wizard rewind | [Wire lifecycle](reference/protocol-lifecycle.md), [protocol](reference/protocol.md), [persistence](architecture/persistence.md) |
| Authoring and generation | Strict modular TOML, canonical compiled bundles, shared rules imports/overrides, deterministic independent stages and compact lazy world families | [Packages](reference/scenario-packages.md), [generation](reference/generation.md) |
| Rogue | Warrior/Mage presets, 26-species depth selector, nutrition/fainting/starvation, finite care, persistent floors, unique Amulet relocation, intentional surface escape and local end-of-run reports | [Quickstart](play/rogue.md), [mechanics](play/rogue-mechanics.md), [run reports](reference/protocol.md#rogue-end-of-run-report) |
| Sunken Wilds | A stairless ecology scenario: seven generated wilds and four authored set pieces joined side by side, all 30 current creature archetypes in eleven factions, generated packs and patrols, and Luau hooks for rallies, hunts, fey thieves, a chapel haunting and a dragon's hoard | [Play guide](play/sunken-wilds.md) |
| Python bot | Disclosed-state Python bindings, Rogue-o-matic campaign tooling, exact receipt recovery and bounded wait/re-observe after a definitive save-backlog rejection | [Bot API](reference/bot-client.md), [save recovery PR](https://github.com/Loquoc/thresholds-of-ruin/pull/236) |
| Scripting | Bounded Luau gameplay hooks and effects, outcomes authored by packages, and deterministic build-time region styling | [Scripting](reference/scripting.md) |
| Current Rogue stock | Supplemental completed catalog items, rare treasure rooms, room omissions and dark-room maze trials, without replacing starter kits or original stage weights | [Live policy](reference/scenario-packages.md#live-rogue-content-policy) |
| Rogue-only species | All 26 built from Hit Dice, attributes and Hit Die purchases alone, with no Health, defense or accuracy modifiers; arena duels against the reference adventurer win within 0.15 of Rogue's rate, with listed misses at 1 HD | [Species builds](plans/rogue-tuning.md#species-builds-24-december-2026) |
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
  first region visits, scenario exits, timers and what creatures hear, notice,
  take up, give up and flee, with messages, goals, variables, bindings, doors,
  ground items, teleports, run ends, arena results and creature alerts, foes,
  calm, fright and AI profiles as effects. The engine decides no outcome: every victory, defeat and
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

Use the [roadmap](plans/README.md#roadmap) for sequencing, prerequisites and
paused work. Use the [repository issue tracker](https://github.com/Loquoc/thresholds-of-ruin/issues)
for live issue status. This page does not maintain a second backlog.

## Updating status

Keep this page a current scope and format map. Exact mechanisms belong to
references and architecture; proposals to plans; measurements to their evidence
owners. The prior implementation/checkpoint chronology remains in the
[post-206 tree](https://github.com/KCall360/thresholds-of-ruin/blob/dacbc215e12aaa13ef3cf89900836a296127f074/docs/status.md)
and [merged 3D integration tree](https://github.com/KCall360/thresholds-of-ruin/blob/b758868a6c790788d2ad46597a8932eac1f954d4/docs/status.md),
not reusable qualification of changed code.
