# Server bug register

Record what the client observed, what the server was expected to do, and the
build, seed, tick or saved position needed to reproduce it. Keep the smallest
available trace or save on the development machine. Link a related issue or
fix when available. A workaround belongs in the same entry. Keep the entry
open until a server-side explanation or fix has been checked against the
reproduction. If the cause proves to be elsewhere, record that finding here.

## Open investigations

### Seed 4104 stops with no activity and admission open

**Reproduced on main revision `7b71fad1`. Cause unknown.** In the bundled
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

The campaign comparison excluded this timed-out pair and used a replacement
seed. Trace the scheduler’s next actor or event at the stopped
tick and identify what prevents the queued Wait from starting. The save-lag
warning alone does not identify the cause. [Campaign evidence](https://github.com/Loquoc/thresholds-of-ruin/pull/178)

### Seed 49 queues an ordinary move on the amulet return

**Reproduced on a historical save. Cause unknown.** On reported floor 6,
the eastward move was still queued at tick 1,168,384 with the actor ready,
admission closed and no preparation running. Cancelling and immediately
resubmitting the move reproduced the stall. On a save copy, cancelling,
waiting, and then moving east changed the player’s cell. The bot can use
that recovery. A matching engine trace for the walking stall is still
missing. [Campaign observations](rogue-o-matic-findings.md#current-main-reconciliation)

### Client close reports a save durability deadline under load

**Observed on seed 43. Cause unknown.** Dislocating Strike resolved during
a concurrent Windows build, but close reported zero of six journal entries
durable. A repeat with a 45-second server save deadline reached the native
client’s close deadline. Capture the requested sequence, writer batch and
commit times, then reopen the save and compare its durable sequence. Whether
the entries became durable later remains unknown. [Save-lag investigation](rogue-o-matic-findings.md#save-lag-at-close)

## Verified historical fixes

### Duplicate event receipts stalled a wand, descent and scroll read

**Fix verified on matching format-37 saves.** Replays for seeds 47
(teleport-away wand), 49 (floor-11 descent) and 42 (scroll read) traced
three superficially different stalls to the same event-history check.
Sealing participant receipts before recording the observer event allowed
the original actions to resolve. Reopening the scroll save confirmed a
single execution of the original admission. These replays cover those three
positions. The floor-6 walking stall above still needs its own engine trace.
[Replay evidence and regression coverage](rogue-o-matic-findings.md#replaying-the-stalled-campaigns)
