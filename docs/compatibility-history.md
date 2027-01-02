# Earlier compatibility cutovers

This record preserves earlier save-format changes and recovery links. See
[current compatibility](status.md#current-compatibility) for supported formats.
Finish an older game with a build that wrote its format.

Save format 116 records what characters perceived as typed facts instead of
sentences. Finish existing format-115 games with the
[format-115 build](https://github.com/Loquoc/thresholds-of-ruin/blob/61165f6140505baa8434db3fce3cb78a3b200f95/README.md#play-from-source).

Save format 115 records generated regions' creature `groups`. Finish
existing format-114 games with the [format-114 build](https://github.com/Loquoc/thresholds-of-ruin/blob/8f214739c9c16d593d811bbb7385f865543b74f8/README.md#play-from-source).

Save format 114 records each species' `lookahead` and `hoard` behavior. Finish
existing format-113 games with the [format-113 build](https://github.com/Loquoc/thresholds-of-ruin/blob/6523ac8509d51c81b2581078d1b1e1a1abb7b837/README.md#play-from-source).

Save format 113 records each species' `home_range` and `pack` behavior, each
creature's home, pack and patrol, and the run's faction relations. Finish
existing format-112 games with the [format-112 build](https://github.com/Loquoc/thresholds-of-ruin/blob/b028c31e1136c1fd9df47a44cc0ac7f651d911ac/README.md#play-from-source).

Save format 112 records a fright that a script gave a creature. Finish
existing format-111 games with the [format-111 build](https://github.com/Loquoc/thresholds-of-ruin/blob/4b1ba7913ddbde18941b4474fe6a8c3746ba6977/README.md#play-from-source).

Save format 111 records each species' `threat_targeting`, `bravery`,
`danger_percent`, `use_ground`, `ambush` and `ranged_style` behavior, and each
creature's morale and memory of foes that struck it. Finish existing
format-110 games with the [format-110 build](https://github.com/Loquoc/thresholds-of-ruin/blob/f1320f949a2b6b426eec56aba7a520761d1c17f8/README.md#play-from-source).

Save format 110 records each species' `group_tactics` behavior. Finish
existing format-109 games with the [format-109 build](https://github.com/Loquoc/thresholds-of-ruin/blob/9b7713c51ff2fdf1fa8e6c0b8ed1de11c93ea3e9/README.md#play-from-source).

Save format 109 records each species' `investigate` and `alarm` behavior.
Finish existing format-108 games with the [format-108 build](https://github.com/Loquoc/thresholds-of-ruin/blob/ae6dcecc814d405e8212f5dbe302e5648dee2548/README.md#play-from-source).

Save format 108 separates future item recipes from realized stacks. Finish
existing format-107 games with the [format-107 build](https://github.com/Loquoc/thresholds-of-ruin/blob/1aa48cbf9b380bbf47eccf8d6d5eb0b588e5b8b1/README.md#play-from-source).

Save format 107 issues queued-intention identities from the region of
the actor that queued them and records each region's counter. Finish existing
format-106 games with the [format-106 build](https://github.com/Loquoc/thresholds-of-ruin/blob/2e2f6004150dcb0c4f2ee97de4aaff825ad5cd3d/README.md#play-from-source).

Save format 106
retains scenario livery recipes and assignments. The protocol of that build
carries the visible finishes through ordinary asset names. Finish existing format-105 games with the
[format-105 build](https://github.com/Loquoc/thresholds-of-ruin/blob/422d6253/README.md#play-from-source).

Save format 105
persists the reasons characters could perceive when queued actions failed.
The protocol was unchanged. Finish existing format-104 games with the
[format-104 build](https://github.com/Loquoc/thresholds-of-ruin/blob/b6412da92997d47d27339dd530814d7fea3d49e2/README.md#play-from-source).

Save format 104
retains perceptible follow-up strike reasons, sanitized manual transfer
refusals, and item facts from a character’s last view of remembered floor items.
The protocol of that build carries the strike reason in authorized outcomes and the remembered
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
Witnesses who could perceive both combatants receive plain combat wording, without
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
change with a deterministic rules correction. That rules change admitted hostile first-body devices with identified type and
known positive charges. It does not change granted-ray behavior or establish
natural NPC acquisition of identified devices. It adds no serialized state
and did not itself change the archive format. See [AI](reference/ai.md). Current private
creature records include explicit Health-roll policy, stable HD/purchase ownership,
body snapshots and pending-return state; authored content can register body forms.
