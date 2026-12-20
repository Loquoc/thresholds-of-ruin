# Persistence and recovery

Ordinary acknowledgements mean that the server accepted an action in memory.
They do not wait for disk. A crash or forced termination can lose recent actions,
notes, branches, and their receipts together. Restart restores the last committed
batch as one consistent prefix. A receipt that survives still prevents duplicate
execution; a request lost with the unsaved tail may execute again after restart.

## Player advancement transactions

Player purchase and timed replacement commands persist independent named numeric
operands and the original actor/branch/stream/reset/build-epoch basis. Receipt lookup
keeps its existing authenticated duplicate precedence, while original admission
and lifecycle ancestry validate accepted queued or paused work. Saved state has
one permanent point ledger and one physical item-owned finite-hold authority.

Replacement completion validates the current candidate and live safety, spends
the held ration, then finalizes and publishes the actor through the shared death
boundary. The ordinary Store transaction admits all of these effects together;
a late Store refusal publishes no build change, epoch, ration deletion, corpse,
event or receipt. Retrying a successful persisted request returns its receipt
without another replacement or ration. A deleted last ration cannot reappear in
the corpse inventory. Fresh saved fields are required; old logical formats do not
acquire invented default epochs or advancement policy.


## Inventory theft transactions

Theft uses ordinary item state and the enclosing action's atomic candidate.
Transfers, split/merge identities, optional same-floor relocation, random state,
reservations and lifecycle cleanup publish together. An unsuccessful Store
admission cannot expose a partial transfer, move the actor or consume random
state. Death drops the resulting finite inventory through the ordinary path;
there is no saved purse or stolen-loot reconstruction ledger.

Current item definitions explicitly retain magical status and nullable currency
capability. Concrete AI policies retain their Gold-interest boolean. Frozen
checked-rider plans preserve the resolved positive quantity range and captured
relocation decision rather than deriving either from a later depth, talent fold
or source checkout. Strict independent adapters require current fields and reject
invalid ranges and illegal theft payload placement. Journal/checkpoint restoration
retains exact ordinary item identities, knowledge, held units and objective
binding. The unique Amulet entry-relocation helper is unchanged; theft merely
changes that same ordinary item's owner. See [items](../reference/items.md#theft-and-gold)
for selection and disclosure, and [status](../status.md) for outstanding batch
validation. None of these logical changes alters physical storage framing.

## Admission, durability and save policy

The [CLI reference](../reference/cli.md) owns save-policy flags and defaults. The
policy combines oldest-record age, quiet time and queue pressure. Once the
oldest unsaved record reaches the target age, a write waits for a quiet moment,
but only until halfway to the maximum age. Continuous play, such as a bot or
autonomous monsters, never leaves a quiet moment; that write still starts with
half the window left, so the maximum age marks storage that cannot keep up
rather than the scheduled start of an ordinary write. Queue accounting
includes encoded journal records, attachment payloads, copied region sources and
the batch being written.
It is not a strict bound on total pending memory: when the queue is empty, copied
region sources may exceed `--save-queue-bytes`, provided the journal record and
its attachment payload fit together. This permits first acquisition of a large source without permanently blocking
play; the worker is prompted to drain the admitted prefix. Checkpoint and other
runtime allocations have separate bounds.

Saving also starts at 75% queue capacity. This uses activity and queue pressure as
cheap resource-availability signals; it does not sample OS-wide CPU or disk load.
One worker owns background journal/checkpoint writes. Lazy reads of detached
regions and saved compiled inputs use separate connections on the caller's thread,
including the preloader when enabled. Those reads can wait for SQLite; they do
not acquire the worker's shared status lock while performing I/O. Maximum age is
a backpressure threshold, not a promise that slow or failed storage will finish on time.
The server broadcasts a warning when saving is overdue or fails. While saving is
overdue, autonomous play pauses and fresh commands that would journal a change
receive a correlated `save_behind` rejection. The same rule applies to
attachment commits. Existing receipts are available and read-only queries
continue. A rejected write has no pending work on the server. Once storage
catches up, the client can refresh its observation and submit a fresh request.
A transport interruption can still leave admission uncertain. Reconnect and
resolve the original request ID before issuing another action.

Explicit saves have different completion semantics. A save that misses its
reply deadline (five seconds by default, set by `--save-reply-ms`) receives
`save_behind` and its write remains queued.

The maximum age must be at least the positive target, and at most one day. Idle
time must not exceed maximum age. Queue capacity is between one byte and 1 GiB;
it must be large enough for an individual record and its attachment to be accepted.
The default 16 MiB queue accommodates a maximum 8 MiB PNG together with its
bounded journal envelope. Explicitly smaller queue policies can reject larger
captures atomically; waiting cannot make an individually oversized record fit.

`save` in the text command interface, or protocol `{"type":"save"}`, waits for
all records accepted before that request. Normal exit from all player clients
does the same before disconnecting; spectator exit has no write effect. Client
exit reports failure after a failed save or a 30-second timeout. Server Ctrl+C
stops admissions and waits for pending records. Closing a console forcibly,
killing a process, or losing power is not a graceful shutdown.

Save requests require an attached non-spectator account, but no control lease.
Saving does not cancel active travel. Cancellation is a separate command.
Other players can continue acting during a save; those later actions need not be
covered by its acknowledgement. There is at most one pending save per connection.

A full queue rejects the new command before publication and prompts the worker to
save the existing prefix. I/O and unclassified serialization failures preserve
accepted state and pending bytes, report the problem, and reject further mutations
until explicit Save retry succeeds. Reads and accepted duplicate requests remain
available; failed writes are never reported as durable.

A classified checkpoint encoder capacity failure instead defers optional
checkpointing. The oversized capture is dropped rather than repeatedly encoded,
and the worker commits the admitted journal entries, copied source inputs,
attachments and generated region rows in their ordinary atomic transaction.
The last valid checkpoint and all rows needed by its journal tail remain intact;
checkpoint sequence, checkpoint accounting and collection do not advance.
Durability and queue accounting advance only after the journal transaction commits.
Save can therefore succeed for a durable journal target while a separate warning
explains that checkpointing is deferred and restart may take longer. Subsequent
periodic captures can restore normal checkpointing; successful capture commits
clear the warning. At most the in-flight and newest queued captures are retained.
Neither format limits nor the accepted rewind window are relaxed. Reduced-limit
fault tests establish fallback correctness, not that ordinary gameplay reaches the
production capacity ceiling.

Enabling wizard authority remains a synchronous barrier: its permanent marker
must be saved before privileged commands can execute. Once queued, the lineage
remains marked even if the first flush fails; authority stays disabled until a
successful retry. Rewind cannot clear the marker.

The engine and background worker share one exclusive journal lease. Its final
owner explicitly unlocks the sidecar file after the worker finishes. A copied
file descriptor cannot extend ownership beyond shutdown; an immediate reopen
can acquire the journal while a second live owner remains excluded.

## Capture attachments

Explicit capture commands create private frontend notes whose attachment descriptor
names the media type, byte length and SHA-256 digest. Their snapshot anchor is
normalized before upload, so later visual-capability eviction cannot retarget a
capture. Capture notes do not advance simulation time or turn ordinary notes into
reports. Reads require visibility of the owning history entry.

The `attachments` table stores raw payload bytes keyed by the owning entry, not
an external filename or an encoded journal string. The payload and ordinary
annotation receipt commit in the same SQLite transaction. Exact retries reconcile
both rows; conflicting bytes cannot replace a saved capture. Queue admission
charges payload bytes with the journal frame, including when the queue is empty,
and failure publishes neither the annotation nor the attachment. The ordinary
save barrier covers both. Checkpoint rotation preserves attachment rows because
retained history still owns them.

Opening a save checks each descriptor, bounded payload, checksum and media format,
and rejects missing or orphan payload rows. A copied closed database retains its
captures without the original frontend or capture files. Current reads retain
payloads with the in-memory history. Each save is limited to 256 MiB of attachment
payloads, independently of staging and queue limits. Admission rejects captures
that would exceed that total. Restore checks the database total before reading
payloads, then accounts journal-declared lengths before allocating each payload;
initial save creation checks the same total before creating the database.

## Save file format

Only the current save format is supported; older saves are rejected without an
importer. The filename extension is immaterial. The database uses bundled SQLite
through `rusqlite`, confined to the server crate. The `journal` table holds the
immutable replay base at sequence zero and the active tail; `history` holds compressed
segments of records covered by the selected checkpoint (`first_seq..=last_seq`).
Global sequence numbers remain contiguous across both tables. `regions` holds the
records of detached regions that a checkpoint refers to; see
[region streaming](streaming.md#persistence). The `package` table stores the
single framed compiled region index at slot 1. `region_sources` contains framed,
versioned compiled region inputs, despite its historical table name; it never
requires the authoring TOML parser. The initial metadata pins canonical resolved
rules and catalogs, and procedural descriptors remain compact. The
[compiled-content contract](../reference/scenario-packages.md#saves-and-the-package)
describes immutable external chunks, portable export and bounded development
fallback capture. Source provenance hashes are distinct from semantic identity.

SQLite transactions commit complete batches. The database uses
`journal_mode=DELETE`, `synchronous=EXTRA`, `auto_vacuum=FULL`, application ID
`0x544f524a`, and a `user_version` equal to the [current save format](../status.md).
SQLite's temporary rollback journal is part of transaction recovery and must not
be manually deleted after a crash.

Every framed SQLite row (`journal`, `history`, `checkpoint`, `regions`, `package`,
`region_sources`) shares one 24-byte little-endian header (Frame Format 8):

`magic[4] | frame_format:u16=8 | kind:u8 | encoding:u8 | sequence:u64 | raw_len:u32 | crc32c:u32`

The frame layout has its own version (8), independent of the save format.
`encoding=0` stores raw bytes; `encoding=1` stores exactly one zstd frame whose
decoded length must equal `raw_len`. A frame is compressed only when that is
smaller, starting at 512 bytes for bulk frames and at 4 KiB for active `TORJ`
tail rows. Checkpoints and history segments, written once by the background
worker and read on every open, use zstd level 9; frames encoded on the
simulation thread (`TORJ`, `TORR`, `TORP`, `TORS`) use level 3. Decoding caps
the zstd window at 32 MiB and rejects trailing bytes and second frames. An
unchanged outer frame never grants permission to decode an obsolete logical
payload.

- `TORB` (kind 0, sequence 0): immutable base archive + save UUID.
- `TORJ` (kind 1 = `Record`, kind 2 = permanent wizard marker `true`, sequence > 0): active journal tail.
- `TORR` (kind 3, sequence = region record id): detached region records.
- `TORH` (kind 4, sequence = `first_seq`): compressed rotated history segment packing `[kind:u8 | len:u32_le | json...]` for contiguous `first_seq..=last_seq`.
- `TORP` (kind 5, sequence 0): single-row compiled package index.
- `TORS` (kind 6, sequence = region id): compiled region source input.
- `TORC` (kind 7, sequence = covered journal sequence): the selected checkpoint.

Castagnoli CRC32C covers an optional binding context (`save_id` for `TORJ` and
`TORC`, `save_id || last_seq_le` for `TORH`, empty for `TORB`/`TORR`/`TORP`/`TORS`),
followed by header bytes 4–19 and the encoded body. Binding `save_id` in the
checksum eliminates per-row JSON wrapper envelopes and obsolete `generation`
fields while rejecting cross-save splicing. Uncompressed payloads are bounded to
1 MiB for journal records, 16 MiB for region records, and 64 MiB for checkpoints,
history segments, and package indices. Loading bounds the row length before
allocating its frame.

### Entry identities

Records do not store their entry ID. The ID of the record at position *p* in the
archive (0 for the first record) is a version 8 UUID holding the first 122 bits
of HMAC-SHA256(key, `"tor-journal-entry-id-v1\0"` || *p* as `u64` little-endian).
The `entry_keys(first_record, key)` table holds random 16-byte keys; each covers
records from its `first_record` up to the next key's. Every open of an existing
save starts a fresh key at the next position and writes it, replacing any later
unused key, in its own transaction before the first commit that needs it. So a
save that fails to open is never modified, IDs that a crashed run acknowledged
before they became durable are never reissued for different records, and IDs
reveal neither record counts nor hidden activity. The keys stay secret to the
save file, like the view salt.

A stored reference to one of the 64 records before the referring record (an
intention's admission, a journey, a rewind target or an anchor) is written as
`"^N"`, *N* records back, and expanded on load; references further back keep the
full ID. An AI turn is its own admission and stores it as `"^0"`. Strict canonical
decoding rejects a full ID where `"^N"` applies.
Checkpoint boundary IDs are stored in full.

Compact canonical JSON payloads omit empty default collections and `None`
optional fields on archive, record, world, plane, and detached region types,
pool duplicate `PreparedActor` and `ItemSpec` definitions in `PopulationPlan`,
pool equal `PlaneState` and `ScriptState` values in checkpoint `SharedState`,
and encode world geometry, plane topology, lighting, region slices, and region
navigation maps as strictly ordered compact tuples.
Unknown/missing required fields, duplicate keys, unsorted or unreferenced pool
entries, wrong versions, kinds, gaps, identity mismatches, bad checksums, and
inconsistent deterministic replay fail closed. Committed corruption is not
silently truncated. An uncertain commit is retried using exact sequence/payload
reconciliation (including against already-rotated `TORH` segments), never by
executing gameplay again.

Entry population retains private exact receipts alongside ordinary journal data.
The archive base carries initial-entry decisions even with no journal records;
forward records carry only the appended authoritative ledger range. Strict replay
compares those ranges, and checkpoint-only restore audits the branch-aware ledger
against the base and journal. Historical placement identities remain valid after
entities move, die, merge or disappear. Rewind restores decisions with entities;
control-only restoration is not a new entry. These receipts are never part of a
client journal or observation.

Recovery also compares immutable population profiles, selected-character policy,
seed and prepared scope geometry against pinned compiled package inputs. Original
scope geometry is checked independently of later mutable terrain changes and
reused across retained boundary validation. Every historical population origin
must be in its placement region's
[identity namespace](simulation.md#structured-identities), after the region's
generated block, so it can't alias an authored, starting-kit or generated
identity. This structural check complements the retained allocation high-water
marks without requiring a historical entity to remain alive or owned.
The audit also rejects population identities that alias explicit actor/item
births in retained wizard results, including across abandoned branches. Transfer
results can describe a merge rather than a new allocation, and death events do
not record the corpse's item identity, so neither is treated as independent birth
evidence. These checks validate retained structural and semantic facts; they do
not authenticate a save or reconstruct origins for which no evidence remains.
Nested actor birth-stock receipts retain the chosen ordinary item identity,
content and quantity, or an explicit chance miss. The complete pool map, resolved
item specs and nullable actor policy remain pinned in the population plan and
independent compiled/save adapters. Replay compares exact nested outcomes;
checkpoint audits recompute them and include their item origins in reservations,
all-branch uniqueness and high-water bounds, including expired abandoned receipts.
Consumed or merged origin identities need not remain live. Rewinding before a
birth removes its entities and receipt; re-entry preserves deterministic choices
but allocates new identities above abandoned-future ceilings.
Initial selected-character loadouts
are ordinary carried/equipped items created once during base construction; loading
saved item state does not grant another kit. Store rejection discards entry,
population, allocation and revision changes together with the candidate.


Active-floor wandering clocks and living-birth ownership are retained at each
checkpoint boundary separately from pooled population plans, prepared scopes and
once-only entry receipts. The current save-59 snapshot uses a strict named
`floor_activation` reference containing `state` and required nullable `wandering`;
its pooled base has canonical null `wandering`, never a second clock authority.
Restoration reconstructs the complete activation state before validating that
boundary's clocks, including when its immutable plan was already validated.
Clock changes therefore do not duplicate large plans or require pruning rewind
history or increasing the 64 MiB checkpoint bound. This is the current-only
save-59 shape, not a fallback reader for earlier checkpoint representations.

Unique retrieval keeps its small mutable identity/counter state separate from
pooled immutable population data. Each accepted transaction carries its exact
private retrieval batch and required before/after summary; initial creation is
also retained when there are no forward records. Replay compares actual outcomes.
Checkpoint history checks both the receipt fold and independent boundary summaries,
including abandoned histories, rather than treating the absence of a receipt as
proof that no creation occurred. Ordinary item ownership is the location authority;
the objective does not retain a second inventory or a depth-sized lost-item ledger.
Shared origin audits include objective, population and explicit authored births.

Every private record has required before/after simulation clocks. Branch-aware
audits bind entry ticks to that interval before discarding abandoned futures;
retained checkpoint boundaries, rewind targets and the final game tick agree.
Annotations cannot advance the clock. Public history keeps its existing event
clock semantics. Rewinding before Amulet creation may create a new identity in
the new branch, above the allocation high-water mark, but never restores abandoned
ownership or creates duplicate active Amulets. Restore itself is not floor entry.

SQLite performs transaction recovery before frame validation. Its
[atomic commit design](https://www.sqlite.org/atomiccommit.html) and
[EXTRA synchronization](https://www.sqlite.org/pragma.html#pragma_synchronous)
provide the platform storage barriers, including rollback-journal directory
synchronization where supported. This depends on a local filesystem and device
that honor locking and flush requests. Process-kill tests do not prove hardware
power-loss behavior; newly created parent directories have no additional
application-level durability barrier. Do not claim stronger bootstrap guarantees.

The application never rewrites prior records during normal saves. Database page
and rollback-journal writes are SQLite's responsibility and are not equal to
encoded frame bytes. Periodic [checkpoints and logical compaction](persistence.md)
move covered records unchanged into retained history and replace the current
snapshot atomically. Startup restores the checkpoint and simulates only its tail;
all history remains readable and retryable. Command transactions retain history in
place and publish only their new record and decision state after queue admission.

## Save verification

Storage tests cover frame corruption, strict decoding, queue admission, durable
save barriers, retry after a database lock failure, and wizard marking. Existing
history tests cover private annotations, retained branches, conflicting receipts,
and deterministic replay. Actual-process tests cover acknowledged-tail loss,
deadline saves, nonblocking gameplay during a locked writer, normal client exit,
and process termination before/after a SQLite commit. Server shutdown is tested
while the service still owns the engine, so an implicit destructor cannot mask
a missing shutdown barrier.

See the [performance plan](../development/performance.md) and
[harness guide](../development/performance.md) for performance boundaries.

## Capture and scheduling

`--checkpoint-interval 1024` requests a snapshot after that many accepted journal
entries since the last periodic capture. Zero disables periodic captures for diagnostic comparisons;
the maximum is 1,000,000. Captures do not trigger disk writes: the ordinary save
policy still chooses batch timing. A durable save covers its journal target; an oversized optional checkpoint
may be deferred while the journal commits. An unsaved snapshot may disappear with an unsaved tail after a crash.

Appending a journal record wakes the storage worker only when its schedule
changes: for the first pending record, or for a record that makes the batch due
(a forced save, three quarters of the byte budget, the target age after the
idle interval, or halfway from the target age to the maximum age). Otherwise
the worker sleeps until the batch falls due by its own deadline, and the commit thread pays no wake-up per record.
Flush callers wait on a separate signal that the worker raises after each
written or failed batch.

Capture copies the current game and shares the existing immutable rewind
boundaries. Attachment display revisions, picture bases and presentation caches
are not checkpoint state. It does not clone the complete history or receipt index. One
snapshot may be encoding and one newer snapshot may be pending; newer pending
captures replace older ones. The storage worker performs their encoding, checksum
calculation, world/navigation deduplication and database writes outside the
simulation-owner thread.
Snapshots can still consume CPU and storage bandwidth while gameplay proceeds;
profiling tracks their effect rather than assuming background work is free.

Chart-history growth has an additional synchronous admission check. Before
publishing that candidate, the producer captures its complete retained checkpoint,
deduplicates and runs the real bounded raw/compressed encoder into a sink, and
checks its unwritten detached records. This prevents new history from publishing
when its saved representation would exceed the current limits. The producer gate
preserves sequence ordering, but the worker's shared status lock is not held
during encoding. Admission rechecks worker failure and queue state afterward.
This check still runs when periodic captures are disabled; it neither enqueues
an extra periodic checkpoint nor changes the periodic capture cadence. It proves
capacity at admission, not successful I/O or durability.

The snapshot contains the current simulation and scheduler state, navigation
knowledge, identities, current branch, permanent wizard flag and all retained
boundaries. Reopened clients establish new presentation streams; they do not
restore a saved observation revision map. The server keeps the union of the latest 128 selectable
gameplay states and the latest 128 raw transaction states, at most 256 shared
boundaries. Private admission and queue-control records cannot shorten the
selectable rewind window. Selectability is derived from journal content on
restore; it is not trusted from a saved flag. Restore checks the exact retention
set and replays private queue transitions across gaps between retained states,
including their recorded timing and terminal facts. The two windows are derived
in one pass through the archive. Identical worlds and item maps across those boundaries are encoded once.
Navigation cells and edges are pooled independently by source region, and so are
remembered place names. Their checkpoint codec is unchanged by the separate
explored-map compaction.
Explored appearances and bounded witnessed geometry are likewise actor-owned,
region-shared checkpoint data. Changed sightings update their owning region;
identical sightings do not create history entries. Acquisition is part of the
ordinary candidate transaction before rewind capture and storage admission.
Read-only snapshots, spectators and hydration never add knowledge. Saved map
values contain last-seen appearance rather than current entity handles, and
restoration never refreshes them from unseen terrain or items.

The private explored-map codec stores exact appearances in one sorted, unique
palette. Each cell bucket names its region once; ordered x/y columns contain
explicit z/appearance-reference pairs, with one pair per remembered cell. Plain
same-region, zero-rotation neighbors use explicit z/mask pairs in the same column
shape. Masks from 1 through 63 encode only the six witnessed axial neighbors;
checked coordinate addition reconstructs their targets. Exceptional links and
ambiguous evidence retain their full explicit records. Memory uses the same
shape: one neighbor row per source cell holds its plain mask and its exceptional
links ordered by direction, so the codec copies rows instead of expanding or
regrouping individual links. Witness and child tables
remain explicit and cross-validated. No run, inferred cell or current-world lookup
fills missing knowledge. Equal actor-to-map-instance owner directories are pooled
across snapshots without merging differing owners or historical map values.
The reader rejects malformed columns, invalid or noncanonical palette references,
zero/out-of-range masks, coordinate overflow and overlapping plain/exceptional
evidence. See the [capacity evidence](../development/performance.md#explored-map-checkpoint-capacity)
for passing bounded production size/reopen checks and their single-run timing
limits; these do not establish general responsiveness.

Each navigation instance holds ordered table references; equal region contents are
stored once even when ownership differs. Reference decoding shares the maps
without expanding repeated cell/edge payloads. Empty or mixed-region table
entries, invalid/duplicate/out-of-order references and malformed fields fail closed.
This preserves historical changes and deletions rather than merging knowledge
from different rewind boundaries. Item specs, quantities, character identity
knowledge, and allocation counters are included. Rewind restores entity state
while retaining the highest actor, item, door, record and intention counters
from the abandoned future; actor, item, door and hold counters are kept per
[identity namespace](simulation.md#structured-identities). Existing entities keep their identities; new entities
and work cannot reuse them. Checkpoints preserve these counters through restart.
World geometry is shared independently of door state, so opening
a door does not duplicate the entire dungeon. Runtime control leases, client-held map memory and active travel
jobs retain their existing restart behavior and are not restored from this snapshot.
Backend snapshot types never cross the client protocol boundary.

## Atomic selection and compaction

The checkpoint transaction uses `journal`, `history`, `checkpoint` and `regions`.
Package-index and copied-source tables separately retain scenario inputs. The initial base
remains at journal sequence zero. One transaction performs these steps:

1. Append the admitted records, reconciling exact bytes for any uncertain retry.
2. Write the region record rows the checkpoint refers to that aren't stored
   yet, reconciling exact bytes likewise.
3. Replace the selected checkpoint at slot 1.
4. Pack covered nonzero journal rows into one compressed `TORH` segment in retained `history`.
5. Delete those covered rows from the active journal.
6. Delete region record rows the new checkpoint doesn't refer to, and commit.

Until commit, SQLite rollback recovery preserves the previous selection and rows.
After commit, the new snapshot and its history are selected together. There is no
separate manifest rename, generation file deletion, or interval where the only
recoverable copy of a receipt has been removed. Journal/I/O failures preserve the
pending batch and any valid capture and block further mutation until retry.
A proven encoder capacity failure uses the journal-only transaction described
above: it does not select a checkpoint, rotate history or collect region rows.

Compaction is logical: only one selected checkpoint and the active replay tail
remain. New saves enable SQLite `auto_vacuum=FULL` so obsolete pages from
checkpoint rotation and region collection are reclaimed on commit without a
blocking `VACUUM`, while older saves reuse obsolete pages in place. All
chronological history, private annotations, retry payloads and abandoned futures
remain retained. The database therefore still grows with retained history;
checkpointing does not delete history or run a blocking `VACUUM` to shrink the
file.

## Stored scenario ownership

The archive's scenario and the separate package-index table use save-owned
schemas with explicit mappings to runtime values. These schemas cover fixture
actors and coordinates, streaming settings, package metadata, nested manifest
definitions, certificates and indexed regions. Encoding borrows definitions;
decoding moves fields into the runtime and builds each container once. Authoring
and runtime serde changes therefore cannot silently redefine the stored fields.

The package index and copied compiled region inputs remain separate from base metadata.
Metadata decoding initializes no runtime cache, acquires no region file and
stores no diagnostic source text. Storage attaches the bounded index and lazy
compiled-input reader before the engine validates and exposes the recovered scenario.
The stored index uses the same strict JSON checks as other save payloads,
including duplicate keys and canonical field presence, then requires unique
increasing region identities. The generated-region flag retains its existing
omission when false. Rules use a versioned, canonical resolved-document envelope rather than source
TOML or derived runtime caches. Its document vocabulary is an explicit save
contract: changing that vocabulary requires version and golden-fixture review.
Procedural descriptors remain compact; geometry and mutable region records are
materialized only when needed. These mappings add no old-format importer.

## Portable saved-game export remains a proposal

The implemented `tor-scenario export` command exports immutable compiled content,
not a played game. A self-contained saved-game export/import operation is not implemented. Its required durable
boundary, content manifest, validation and atomic-destination guarantees belong to
[future requirements](../plans/requirements.md#portable-save-export-unimplemented-design), not the live save contract.

## Recovery and limits

Loading checks the format, SQLite integrity of the journal, history and
checkpoint tables, contiguous frame sequence, row
placement on the correct side of the checkpoint boundary, checksums, save identity,
checkpoint record count, current ruleset and snapshot structure. The checkpoint
is a `TORC` frame whose header names the journal sequence it covers and whose
checksum binds the save identity. Its JSON is streamed into the zstd encoder
through a fixed 64 KiB input buffer; no second JSON payload is allocated.
Draining the buffer propagates write errors. Both stored bytes and decoded JSON
retain the 64 MiB cap. A retry of the same sequence compares the stored frame
exactly; installing a newer checkpoint never reads the previous one back.
The checkpoint's logical snapshot schema remains independent of this envelope.
Unknown/missing
fields and duplicate keys are rejected. A corrupt selected checkpoint fails
closed; silently falling back could discard a saved prefix.

Retained records rebuild the existing history and receipt index without executing
the commands again. Only the suffix after the checkpoint runs through strict
deterministic replay. This bounds **simulation replay** by the capture interval
for ordinary continued play once a checkpoint is committed. Startup is not constant
in total history: frame validation, history loading and receipt rebuilding remain
linear in retained records. Suffix replay uses the same bounded transaction candidates and shared state
as ordinary actions. Disabling captures, increasing the interval, or waiting to persist a new
capture changes the effective replay bound.

Checkpoint-local actor directories reference complete actor records; combat AI
directories reference complete AI records, including visit maps. Equal payloads
are written once across the current and retained states. Equality includes body,
combat, timing and motion; actor identity alone never permits sharing distinct
states. Restore binds every directory to the full pool, rejecting missing,
duplicate or unused records, and rebuilds derived topology indexes. Restored
mutable state retains independent rewind behavior through copy-on-write isolation.
Each snapshot also charges every actor/AI reference against a 64 MiB expanded-record
budget before restoration; writer checks use the same budget so compact aliases
cannot produce an unreadable checkpoint. Cross-snapshot sharing is not charged
repeatedly against one shared expansion budget. The retained window and original
64 MiB encoded/decoded limits are unchanged. Unsupported
save identities are rejected rather than imported; [status](../status.md) owns
the current format identity.

Required nutrition retains independent digestion and cross-resource regeneration
fractions. Immutable pinned rules store explicit per-resource numerators and their
shared denominator through save-owned adapters. Restore validates both fractions;
dead actors retain neither. Recovery gains and nutrition expenditure share the
ordinary candidate transaction, so checkpoints, replay, reconnect and rollback
cannot repeat an already settled charge. Transient gross-regeneration diagnostics
are neither accumulated save totals nor public protocol fields.

The checkpoint writer interns complete equal population states: each snapshot's
optional `floor_activation` is an index into the shared `floor_activations` table.
Equality includes plans, prepared placement scopes, member indexes, floor
receipts, receipt order and decision counts. Changed population state gets a
distinct entry; sharing does not merge decisions from different boundaries.
Prepared actor recipes include their required explicit nutrition enrollment.
Required and exempt recipes never share a pooled value merely because their
other fields match. Recipes contain no live reserve; each birth starts nutrition
through ordinary actor construction at its own activation boundary.
Games without population omit both the reference and the empty table. The
current reader expects pooled references.

Restored population states share the decoded immutable stores with copy-on-write
isolation. A restore context validates the immutable population plan once per
referenced decoded pool entry against its fixed content catalog. Only successful
validation is reused, and no validation cache survives the context or enters the
save. The same numeric index in another decoded pool establishes no trust.
Every boundary still validates receipts against its own tick and actor
and item identity ceilings; shared storage does not cache those checks across
boundaries. Invalid references and malformed referenced states fail closed.
Decoding does not require unique or referenced-only pool rows; semantic audits
apply to the restored states, and the codec size bound applies to the whole pool.
The host's pinned-package and branch-ledger audits above also remain required.
The [bounded population regression](../development/performance.md#population-checkpoint-size-regression)
records size and exact-restore evidence, not a recovery-latency claim.

Queue snapshots retain their identity counter and ordered references to complete
intention values in a shared pool. Queued and suspended states, movement guards,
origins and continuation targets participate in equality. The native identity
only narrows lookup candidates; it never substitutes for complete-value equality.
Restore rejects missing, repeated or unordered references and oversized queues,
then applies the ordinary game invariants. Identical restored queues share
copy-on-write storage. A regression exercises 256 boundaries at the full 4,096
intention capacity; production save/reopen coverage checks both retained windows,
original admission retries and execution/cancellation after restore.

A snapshot exceeding the size limit fails saving rather than publishing an
unrecoverable checkpoint. The limit bounds encoded bytes, not all in-memory
snapshot allocations. The complete explored 256-region diagnostic fixture must fit below 16 MiB,
with the production 64 MiB cap unchanged. This is a measured fixture bound, not
an arbitrary-world guarantee. Historical pooling and restore-memory evidence is
in the [performance guide](../development/performance.md#persistence-evidence).
SQLite/process tests establish transaction recovery, not hardware power-loss
guarantees; the filesystem/device limitations above still apply.

## Ordered ability preparation records

An ability checkpoint stores one immutable value-serialized shared plan, bounded
frozen strikes/riders and primary-branch triggers, authored origins, structural check ownership and explicit
token-site claims. Required `PreparationProgress` stores the next enabled strike,
a 16-bit successful-primary prefix and two 64-bit source-qualified rider-attempt
masks outside that plan. A paid prefix must have no cost reservation; pre-first-strike
resource costs retain their original valid hold and intention lineage. Restore rejects
wrong item/ability tags, out-of-range cursors, impossible current-gap progress,
invalid source shapes or changed rider triggers, duplicate claims, bad check-site ownership and overflowing
remaining commitments. Admission does not re-derive captured numbers from today's
stats, conditions or equipment. Natural provenance names the captured source in
the pinned catalog; it is not replaced or compared with a later same-anatomy
transformation's current species. Checkpoint admission validates captured structure
and values. Unlock eligibility controls new capture, not admission of a previously
captured row: an owned talent may become dormant after preparation without
changing that immutable list, while loss of the whole ability remains a live
lifecycle invalidation. Exact historical capture is a deterministic replay invariant.

Progress admission rejects future or structurally impossible hits, noncanonical or
nonexistent rider slots, and receipts without a completed eligible occurrence.
Missing eligible receipts are invalid when a later hit proves target survival or
the loaded committed target is alive. A dead or unmaterialized target can retain a
missing receipt at its last qualifying hit: the primary or an earlier rider may
have killed it. Checkpoints cannot reconstruct that discarded history; strict replay
remains authoritative. Region attachment rechecks the live-target invariant before
publishing detached state. The current decoder requires every progress field and
every nullable frozen rider condition explicitly, without compatibility defaults.
Independent compiled source/rules riders also require the explicit nullable gate
and named fields; positional aliases, repeated fields and unknown predicates reject.

Per-strike events are distinct from sequence termination. Journal-only replay and
checkpoint tails must preserve completed prefixes without rerolling or repaying
them. Cancel-and-step is one recorded intention transition using independent stored
direction DTOs and normal command context/receipt identity. A rejected step records
no partial movement, cancellation or queue retirement. Current-format readers do
not default missing cursor, strike, check-evidence or nullable-step fields.

## Verification and profiling

`checkpoints.rs` covers bounded replay, preserved history and duplicate/conflicting
requests, private annotations, retained branches, expired and retained rewind
targets, and fail-closed corruption. Storage tests inject errors and terminate
real child processes after append, checkpoint installation, history retention,
rotation, before commit and after commit. They verify recovery and uncertain-commit
retry. A one-page SQLite cache forces dirty-page spill in the crash tests; one case
truncates an uncommitted extension to verify that hot-journal recovery runs before
database page-alignment validation.

`scripts/test_checkpoint_process.py` runs real headless, text and native ASCII
clients across checkpoint saves and restart, including loss of an acknowledged
unsaved tail. The performance harness exposes `checkpoint_capture` separately from
record encoding, worker checkpoint size/encoding time, selected sequence and
startup loaded/replayed counts; see the [performance harness](../development/performance.md).

Paid public-plan records and resolved participation evidence use the current save
schema. Restoring a checkpoint validates their bounded shapes, historical address
bounds and checkable result/recipient consistency. It does not replay every
historical resolution or authenticate a coherently edited alternative history.
Pending plans still validate against their frozen source contract. See
[simulation disclosure](simulation.md) for attempted participation and the
single-event summary of actually published riders.
